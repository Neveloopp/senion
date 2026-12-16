//! Isolated OS-thread tasks and data-only channels.
//!
//! A task runs a `.sen` file in a fresh VM on its own thread. No `Value`,
//! closure or environment crosses the thread boundary: arguments are process
//! arguments and channels deep-copy plain data into a `Send` representation.
//! This keeps the single-threaded VM simple while allowing, for example, a
//! WebSocket client and an HTTP server to make progress at the same time.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use num_bigint::BigInt;

use crate::builtins::helpers::{arity, namespace, text_arg};
use crate::builtins::Globals;
use crate::diag::{RuntimeError, VResult};
use crate::value::Value;
use crate::vm::Vm;

const MAX_DEPTH: usize = 128;
const MAX_CONTAINER_ITEMS: usize = 1_000_000;
const MAX_BLOB_BYTES: usize = 64 * 1024 * 1024;
const MAX_RUNNING_TASKS: usize = 64;
const MAX_RETAINED_TASKS: usize = 1024;
const MAX_TIMEOUT_MS: i64 = 86_400_000;
const WORKER_STACK_BYTES: usize = 64 * 1024 * 1024;

/// A deep-copied, `Send` value. Functions and other VM-owned objects are
/// deliberately absent: code never crosses a task boundary.
#[derive(Clone, Debug, PartialEq)]
enum WireValue {
    Nil,
    Bool(bool),
    Int(i64),
    BigInt(String),
    Float(f64),
    Text(String),
    Bytes(Vec<u8>),
    List(Vec<WireValue>),
    Map(Vec<(String, WireValue)>),
}

fn to_wire(value: &Value, depth: usize) -> Result<WireValue, String> {
    if depth > MAX_DEPTH {
        return Err("tasks: value is too deep or cyclic to cross a task boundary".into());
    }
    let wire = match value {
        Value::Nil => WireValue::Nil,
        Value::Bool(value) => WireValue::Bool(*value),
        Value::Int(value) => WireValue::Int(*value),
        Value::BigInt(value) => WireValue::BigInt(value.to_string()),
        Value::Float(value) => WireValue::Float(*value),
        Value::Text(text) => {
            if text.len() > MAX_BLOB_BYTES {
                return Err("tasks: text is too large to send through a channel".into());
            }
            WireValue::Text(text.to_string())
        }
        Value::Bytes(bytes) => {
            if bytes.len() > MAX_BLOB_BYTES {
                return Err("tasks: bytes are too large to send through a channel".into());
            }
            WireValue::Bytes(bytes.to_vec())
        }
        Value::List(items) => {
            let items = items.borrow();
            if items.len() > MAX_CONTAINER_ITEMS {
                return Err("tasks: list has too many items to send through a channel".into());
            }
            let mut copy = Vec::with_capacity(items.len());
            for item in items.iter() {
                copy.push(to_wire(item, depth + 1)?);
            }
            WireValue::List(copy)
        }
        Value::Map(map) => {
            let map = map.borrow();
            if map.len() > MAX_CONTAINER_ITEMS {
                return Err("tasks: map has too many entries to send through a channel".into());
            }
            let mut copy = Vec::with_capacity(map.len());
            for (key, item) in map.iter() {
                copy.push((key.clone(), to_wire(item, depth + 1)?));
            }
            WireValue::Map(copy)
        }
        other => {
            return Err(format!(
                "tasks: {} values cannot cross a task boundary; send plain data instead",
                other.type_name()
            ))
        }
    };
    Ok(wire)
}

fn from_wire(value: WireValue) -> VResult<Value> {
    let value = match value {
        WireValue::Nil => Value::Nil,
        WireValue::Bool(value) => Value::Bool(value),
        WireValue::Int(value) => Value::Int(value),
        WireValue::BigInt(text) => {
            let value = BigInt::parse_bytes(text.as_bytes(), 10)
                .ok_or_else(|| RuntimeError::new("tasks: invalid big integer in channel"))?;
            crate::value::bigint_value(value)
        }
        WireValue::Float(value) => Value::Float(value),
        WireValue::Text(value) => Value::text(value),
        WireValue::Bytes(value) => Value::bytes(value),
        WireValue::List(items) => {
            let mut values = Vec::with_capacity(items.len());
            for item in items {
                values.push(from_wire(item)?);
            }
            Value::list(values)
        }
        WireValue::Map(entries) => {
            let mut values = Vec::with_capacity(entries.len());
            for (key, item) in entries {
                values.push((key, from_wire(item)?));
            }
            Value::map_from(values)
        }
    };
    Ok(value)
}

struct Channel {
    state: Mutex<ChannelState>,
    readable: Condvar,
    writable: Condvar,
}

struct ChannelState {
    queue: VecDeque<WireValue>,
    capacity: usize,
    closed: bool,
}

impl Channel {
    fn new(capacity: usize) -> Self {
        Self {
            state: Mutex::new(ChannelState {
                queue: VecDeque::new(),
                capacity,
                closed: false,
            }),
            readable: Condvar::new(),
            writable: Condvar::new(),
        }
    }

    fn close(&self) {
        let mut state = lock(&self.state);
        state.closed = true;
        self.readable.notify_all();
        self.writable.notify_all();
    }
}

struct TaskSlot {
    /// `None` while the worker is running. The result is stored even on error
    /// so `join` can never hang after a failed or panicking worker.
    result: Mutex<Option<Result<WireValue, String>>>,
    done: Condvar,
}

impl TaskSlot {
    fn new() -> Self {
        Self {
            result: Mutex::new(None),
            done: Condvar::new(),
        }
    }

    fn finish(&self, result: Result<WireValue, String>) {
        *lock(&self.result) = Some(result);
        self.done.notify_all();
    }

    fn running(&self) -> bool {
        lock(&self.result).is_none()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic in another task must not permanently poison the process-wide
    // registry. The protected data is only queued values and task results.
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

fn channels() -> &'static Mutex<HashMap<String, Arc<Channel>>> {
    static CHANNELS: OnceLock<Mutex<HashMap<String, Arc<Channel>>>> = OnceLock::new();
    CHANNELS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn task_registry() -> &'static Mutex<HashMap<u64, Arc<TaskSlot>>> {
    static TASKS: OnceLock<Mutex<HashMap<u64, Arc<TaskSlot>>>> = OnceLock::new();
    TASKS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn next_task_id() -> u64 {
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);
    NEXT_ID.fetch_add(1, AtomicOrdering::Relaxed)
}

fn channel_named(name: &str, function: &str) -> VResult<Arc<Channel>> {
    lock(channels()).get(name).cloned().ok_or_else(|| {
        RuntimeError::new(format!(
            "{function}: unknown channel `{name}`; create it with tasks.channel"
        ))
    })
}

fn timeout_arg(args: &[Value], index: usize, function: &str) -> VResult<Option<Duration>> {
    match args.get(index) {
        None | Some(Value::Nil) | Some(Value::Int(0)) => Ok(None),
        Some(Value::Int(ms)) if *ms > 0 && *ms <= MAX_TIMEOUT_MS => {
            Ok(Some(Duration::from_millis(*ms as u64)))
        }
        Some(other) => Err(RuntimeError::new(format!(
            "{function}: timeout must be 0 (forever) or milliseconds between 1 and {MAX_TIMEOUT_MS}, not {}",
            other.type_name()
        ))),
    }
}

fn task_id(value: &Value, function: &str) -> VResult<u64> {
    match value {
        Value::Int(id) if *id > 0 => Ok(*id as u64),
        other => Err(RuntimeError::new(format!(
            "{function}: task id must be a positive integer, not {}",
            other.type_name()
        ))),
    }
}

fn send_wire(channel: &Channel, value: WireValue, timeout: Option<Duration>) -> Result<(), String> {
    let deadline = timeout.map(|duration| Instant::now() + duration);
    let mut state = lock(&channel.state);
    loop {
        if state.closed {
            return Err("tasks.send: channel is closed".into());
        }
        if state.queue.len() < state.capacity {
            state.queue.push_back(value);
            channel.readable.notify_one();
            return Ok(());
        }
        if let Some(deadline) = deadline {
            let now = Instant::now();
            if now >= deadline {
                return Err("tasks.send: timeout".into());
            }
            let (guard, _) = channel
                .writable
                .wait_timeout(state, deadline - now)
                .unwrap_or_else(|error| error.into_inner());
            state = guard;
        } else {
            state = channel
                .writable
                .wait(state)
                .unwrap_or_else(|error| error.into_inner());
        }
    }
}

fn recv_wire(channel: &Channel, timeout: Option<Duration>) -> Result<WireValue, String> {
    let deadline = timeout.map(|duration| Instant::now() + duration);
    let mut state = lock(&channel.state);
    loop {
        if let Some(value) = state.queue.pop_front() {
            channel.writable.notify_one();
            return Ok(value);
        }
        if state.closed {
            return Err("tasks.recv: channel is closed and empty".into());
        }
        if let Some(deadline) = deadline {
            let now = Instant::now();
            if now >= deadline {
                return Err("tasks.recv: timeout".into());
            }
            let (guard, _) = channel
                .readable
                .wait_timeout(state, deadline - now)
                .unwrap_or_else(|error| error.into_inner());
            state = guard;
        } else {
            state = channel
                .readable
                .wait(state)
                .unwrap_or_else(|error| error.into_inner());
        }
    }
}

fn resolve_worker(vm: &Vm, raw: &str) -> PathBuf {
    let path = PathBuf::from(raw);
    if path.is_absolute() {
        return path;
    }
    let base = match vm.program_path.as_deref() {
        Some(name) if !name.starts_with('<') => Path::new(name)
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf(),
        _ => std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
    };
    base.join(path)
}

fn run_worker(path: PathBuf, args: Vec<String>) -> Result<WireValue, String> {
    let loaded = crate::loader::load_program(&path).map_err(|error| error.render())?;
    let image = crate::compiler::compile_program(&loaded.program, loaded.sources.clone(), false)
        .map_err(|diagnostic| loaded.sources.render(&diagnostic))?;
    let mut vm = Vm::new();
    vm.args = args;
    vm.program_path = Some(path.display().to_string());
    let result = vm.run_image_with_main(image);
    let wire = match result {
        Ok(Some(value)) => to_wire(&value, 0),
        Ok(None) => Ok(WireValue::Nil),
        Err(error) => Err(error.render(&vm.sources)),
    };
    // Do not retain a root/closure cycle after a short-lived worker exits,
    // regardless of whether it returned a value or failed.
    vm.clear_globals();
    wire
}

pub fn install(env: &mut Globals) {
    env.insert(
        "tasks".to_string(),
        namespace(&[
            ("spawn", b_spawn),
            ("join", b_join),
            ("alive", b_alive),
            ("channel", b_channel),
            ("send", b_send),
            ("recv", b_recv),
            ("close", b_close),
        ]),
    );
}

fn b_spawn(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "tasks.spawn")?;
    let raw_path = text_arg(args, 0, "tasks.spawn")?;
    let task_args = match args.get(1) {
        None | Some(Value::Nil) => Vec::new(),
        Some(Value::List(items)) => {
            let items = items.borrow();
            let mut result = Vec::with_capacity(items.len());
            for item in items.iter() {
                let Some(text) = item.as_text() else {
                    return Err(RuntimeError::new(
                        "tasks.spawn: every program argument must be text",
                    ));
                };
                result.push(text.to_string());
            }
            result
        }
        Some(other) => {
            return Err(RuntimeError::new(format!(
                "tasks.spawn: arguments must be a list of text, not {}",
                other.type_name()
            )))
        }
    };
    let path = resolve_worker(vm, &raw_path);
    if !path.is_file() {
        return Err(RuntimeError::new(format!(
            "tasks.spawn: worker `{}` does not exist",
            path.display()
        )));
    }

    let id = next_task_id();
    let slot = Arc::new(TaskSlot::new());
    {
        let registry = task_registry();
        let mut registry = lock(registry);
        let running = registry.values().filter(|slot| slot.running()).count();
        if running >= MAX_RUNNING_TASKS {
            return Err(RuntimeError::new(format!(
                "tasks.spawn: at most {MAX_RUNNING_TASKS} tasks may run at once"
            )));
        }
        if registry.len() >= MAX_RETAINED_TASKS {
            return Err(RuntimeError::new(
                "tasks.spawn: too many unjoined tasks; call tasks.join to release them",
            ));
        }
        registry.insert(id, slot.clone());
    }

    let worker_slot = slot.clone();
    let spawned = std::thread::Builder::new()
        .name(format!("senion-task-{id}"))
        .stack_size(WORKER_STACK_BYTES)
        .spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_worker(path, task_args)
            }))
            .unwrap_or_else(|_| Err("task panicked".into()));
            worker_slot.finish(result);
        });
    if let Err(error) = spawned {
        lock(task_registry()).remove(&id);
        return Err(RuntimeError::new(format!(
            "tasks.spawn: could not start worker thread: {error}"
        )));
    }
    Ok(Value::Int(id as i64))
}

fn b_join(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "tasks.join")?;
    let id = task_id(&args[0], "tasks.join")?;
    let timeout = timeout_arg(args, 1, "tasks.join")?;
    let slot = lock(task_registry()).get(&id).cloned().ok_or_else(|| {
        RuntimeError::new(format!("tasks.join: unknown or already joined task {id}"))
    })?;
    let deadline = timeout.map(|duration| Instant::now() + duration);
    let mut result = lock(&slot.result);
    loop {
        if let Some(result) = result.take() {
            lock(task_registry()).remove(&id);
            return match result {
                Ok(value) => from_wire(value),
                Err(error) => Err(RuntimeError::new(format!(
                    "tasks.join: task {id} failed: {error}"
                ))),
            };
        }
        if let Some(deadline) = deadline {
            let now = Instant::now();
            if now >= deadline {
                return Err(RuntimeError::new("tasks.join: timeout"));
            }
            let (guard, _) = slot
                .done
                .wait_timeout(result, deadline - now)
                .unwrap_or_else(|error| error.into_inner());
            result = guard;
        } else {
            result = slot
                .done
                .wait(result)
                .unwrap_or_else(|error| error.into_inner());
        }
    }
}

fn b_alive(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "tasks.alive")?;
    let id = task_id(&args[0], "tasks.alive")?;
    let alive = lock(task_registry())
        .get(&id)
        .map(|slot| slot.running())
        .unwrap_or(false);
    Ok(Value::Bool(alive))
}

fn b_channel(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "tasks.channel")?;
    let name = text_arg(args, 0, "tasks.channel")?;
    if name.is_empty() {
        return Err(RuntimeError::new("tasks.channel: name cannot be empty"));
    }
    let capacity = match args.get(1) {
        None | Some(Value::Nil) => 1024,
        Some(Value::Int(value)) if *value > 0 && *value <= 1_000_000 => *value as usize,
        Some(other) => {
            return Err(RuntimeError::new(format!(
                "tasks.channel: capacity must be between 1 and 1000000, not {}",
                other.type_name()
            )))
        }
    };
    let channel = Arc::new(Channel::new(capacity));
    let previous = lock(channels()).insert(name.clone(), channel);
    if let Some(previous) = previous {
        previous.close();
    }
    Ok(Value::text(name))
}

fn b_send(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "tasks.send")?;
    let name = text_arg(args, 0, "tasks.send")?;
    let timeout = timeout_arg(args, 2, "tasks.send")?;
    let value = to_wire(&args[1], 0).map_err(RuntimeError::new)?;
    let channel = channel_named(&name, "tasks.send")?;
    send_wire(&channel, value, timeout).map_err(RuntimeError::new)?;
    Ok(Value::Bool(true))
}

fn b_recv(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "tasks.recv")?;
    let name = text_arg(args, 0, "tasks.recv")?;
    let timeout = timeout_arg(args, 1, "tasks.recv")?;
    let channel = channel_named(&name, "tasks.recv")?;
    let value = recv_wire(&channel, timeout).map_err(RuntimeError::new)?;
    from_wire(value)
}

fn b_close(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "tasks.close")?;
    let name = text_arg(args, 0, "tasks.close")?;
    if let Some(channel) = lock(channels()).get(&name).cloned() {
        channel.close();
    }
    Ok(Value::Bool(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_roundtrip_preserves_plain_data() {
        let value = Value::map_from([
            ("nil".into(), Value::Nil),
            ("bool".into(), Value::Bool(true)),
            ("int".into(), Value::Int(-42)),
            (
                "big".into(),
                crate::value::bigint_value(
                    BigInt::parse_bytes(b"9223372036854775808", 10).unwrap(),
                ),
            ),
            ("float".into(), Value::Float(1.25)),
            ("text".into(), Value::text("hola")),
            ("bytes".into(), Value::bytes(vec![0, 1, 255])),
            (
                "list".into(),
                Value::list(vec![Value::Int(1), Value::text("dos")]),
            ),
        ]);
        let wire = to_wire(&value, 0).unwrap();
        let copy = from_wire(wire).unwrap();
        assert!(value.equals(&copy));
    }

    #[test]
    fn wire_rejects_vm_owned_values() {
        fn native(_vm: &mut Vm, _args: &[Value]) -> VResult<Value> {
            Ok(Value::Nil)
        }
        let error = to_wire(&Value::native("native", native), 0).unwrap_err();
        assert!(error.contains("cannot cross"));
    }

    #[test]
    fn bounded_channel_blocks_and_wakes() {
        let channel = Arc::new(Channel::new(1));
        let sender = channel.clone();
        let thread = std::thread::spawn(move || {
            send_wire(&sender, WireValue::Int(1), Some(Duration::from_secs(2))).unwrap();
            send_wire(&sender, WireValue::Int(2), Some(Duration::from_secs(2))).unwrap();
        });
        assert_eq!(
            recv_wire(&channel, Some(Duration::from_secs(2))).unwrap(),
            WireValue::Int(1)
        );
        assert_eq!(
            recv_wire(&channel, Some(Duration::from_secs(2))).unwrap(),
            WireValue::Int(2)
        );
        thread.join().unwrap();
    }

    #[test]
    fn bounded_channel_send_can_time_out() {
        let channel = Channel::new(1);
        send_wire(&channel, WireValue::Int(1), None).unwrap();
        let error =
            send_wire(&channel, WireValue::Int(2), Some(Duration::from_millis(5))).unwrap_err();
        assert_eq!(error, "tasks.send: timeout");
    }
}
