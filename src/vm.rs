use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashSet};
use std::rc::{Rc, Weak};
use std::time::Instant;

use num_bigint::BigInt;
use num_traits::{Signed, ToPrimitive, Zero};

use crate::bytecode::{BinCode, Const, FunctionProto, Op, Pat, ProgramImage, TypeTag, UnCode};
use crate::diag::{RuntimeError, SourceMap, TraceFrame, VResult};
use crate::value::{Closure, Env, EnvRef, IterState, RangeValue, Value, Vars};

#[derive(Default, Debug, Clone)]
pub struct TestStats {
    pub passed: usize,
    pub failed: usize,
    pub failures: Vec<(String, String)>,
}

pub struct Vm {
    pub root: EnvRef,
    pub sources: SourceMap,
    pub args: Vec<String>,
    pub test_mode: bool,
    pub tests: TestStats,
    pub program_path: Option<String>,
    pub max_call_depth: usize,
    /// Minimum severity emitted by the native `log` namespace.
    pub log_level: u8,
    call_depth: usize,
    current_protos: Rc<Vec<Rc<FunctionProto>>>,
    /// Environments of the active call frames. Used to decide whether a
    /// closing frame is still reachable from outside before breaking closure
    /// cycles.
    active_envs: Vec<EnvRef>,
    /// Weak registry of captured environments. It lets the collector find
    /// cycles that are no longer reachable from any root. Frames that never
    /// capture a closure cannot form a cycle and are not registered.
    env_registry: Vec<Weak<RefCell<Env>>>,
    /// Next registry length at which dead weak entries are pruned. Doubling
    /// the threshold keeps registration amortized O(1) even while many live
    /// closures are created inside a native (where the collector is paused).
    env_registry_next_prune: usize,
    /// Arguments of the active closure-bearing frames. A scope can only escape
    /// through the frame's result, a global, a caller argument container or a
    /// native side effect, so pinning the arguments closes the only hole the
    /// operand stacks would otherwise leave in the root set.
    pinned: Vec<Value>,
    /// When false, cycle collection is disabled (used for measuring and as an
    /// escape hatch). Transient closure cycles then leak until exit.
    cycle_collector: bool,
    /// Number of native functions currently running. Natives can hold values
    /// in Rust locals (a partially built `map` result, for example) that the
    /// mark roots cannot see, so neither the collector nor the eager scope
    /// release may run while one is active.
    native_depth: usize,
    /// Reusable argument and operand-stack buffers. Recursive calls would
    /// otherwise allocate a `Vec` for every frame and every argument list.
    stack_pool: Vec<Vec<Value>>,
    env_pool: Vec<EnvRef>,
    /// Approximate amount of allocation work since the last cycle collection.
    cycle_work: usize,
    rng_state: u64,
    /// Optional instruction budget. `None` means unlimited; fuzzing and
    /// untrusted automation can set it to bound runaway programs.
    step_limit: Option<u64>,
    pub started: Instant,
}

impl Default for Vm {
    fn default() -> Self {
        Self::new()
    }
}

impl Vm {
    pub fn new() -> Vm {
        let root = Env::new(None);
        root.borrow_mut().registered = true;
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9e3779b97f4a7c15)
            ^ (std::process::id() as u64).wrapping_mul(0x2545F4914F6CDD1D);
        let env_registry = vec![Rc::downgrade(&root)];
        let cycle_collector = std::env::var_os("SENION_NO_CYCLE_COLLECT").is_none();
        let mut vm = Vm {
            root,
            sources: SourceMap::default(),
            args: Vec::new(),
            test_mode: false,
            tests: TestStats::default(),
            program_path: None,
            max_call_depth: 2000,
            log_level: crate::builtins::logging::DEFAULT_LEVEL,
            call_depth: 0,
            current_protos: Rc::new(Vec::new()),
            active_envs: Vec::new(),
            env_registry,
            env_registry_next_prune: 8192,
            pinned: Vec::new(),
            cycle_collector,
            native_depth: 0,
            stack_pool: Vec::new(),
            env_pool: Vec::new(),
            cycle_work: 0,
            rng_state: if seed == 0 { 0x9e3779b97f4a7c15 } else { seed },
            step_limit: None,
            started: Instant::now(),
        };
        crate::builtins::install(&mut vm);
        vm
    }

    /// Bound the number of bytecode instructions this VM may execute.
    /// `None` restores unlimited execution (the default).
    pub fn set_step_limit(&mut self, steps: Option<u64>) {
        self.step_limit = steps;
    }

    /// Drop global bindings so top-level closures no longer form a cycle with
    /// the root environment. Long-lived processes do not need this; embedders
    /// that create and release VMs in a loop do.
    pub fn clear_globals(&mut self) {
        self.active_envs.clear();
        self.pinned.clear();
        self.root.borrow_mut().vars.clear();
    }

    pub fn run_image(&mut self, image: ProgramImage) -> VResult<Value> {
        let root_index = image.root;
        let Some(proto) = image.protos.get(root_index).cloned() else {
            return Err(RuntimeError::new("program has no root function"));
        };
        self.sources = image.sources.clone();
        let protos = Rc::new(image.protos);
        let previous = self.current_protos.clone();
        self.current_protos = protos;
        if self.call_depth >= self.max_call_depth {
            self.current_protos = previous;
            return Err(RuntimeError::new("call stack overflow"));
        }
        self.call_depth += 1;
        let env_mark = self.active_envs.len();
        let mut stack = self.take_stack();
        let result = self.exec(&proto, self.root.clone(), 0, &mut stack);
        self.return_stack(stack);
        self.active_envs.truncate(env_mark);
        self.call_depth -= 1;
        self.current_protos = previous;
        self.cycle_work = 0;
        match &result {
            Ok(value) => self.collect_env_cycles(std::slice::from_ref(value)),
            Err(_) => self.collect_env_cycles(&[]),
        }
        result
    }

    /// Run a program and then call a zero-argument `main` function when one is
    /// defined. Returns the value of `main` when it ran, otherwise the value of
    /// the top-level chunk.
    pub fn run_image_with_main(&mut self, image: ProgramImage) -> VResult<Option<Value>> {
        let top = self.run_image(image)?;
        if self.test_mode {
            return Ok(Some(top));
        }
        if let Some(main) = Env::get(&self.root, "main") {
            match &main {
                Value::Closure(closure) => {
                    if closure.proto.required > 0 {
                        return Err(RuntimeError::new(format!(
                            "`main` takes {} required argument(s); Senion calls main with no arguments (use `args()` inside it)",
                            closure.proto.required
                        )));
                    }
                    return self.call_value(main, Vec::new()).map(Some);
                }
                Value::Native(_) | Value::NativeClosure(_) => {
                    return self.call_value(main, Vec::new()).map(Some);
                }
                _ => {}
            }
        }
        Ok(Some(top))
    }

    pub fn call_value(&mut self, callee: Value, args: Vec<Value>) -> VResult<Value> {
        self.call_with_args(callee, &args)
    }

    #[inline]
    fn call_with_args(&mut self, callee: Value, args: &[Value]) -> VResult<Value> {
        match callee {
            Value::Closure(closure) => self.call_closure_slice(&closure, args),
            Value::Native(native) => self.call_native(&native, args),
            Value::NativeClosure(native) => self.call_native_closure(&native, args),
            other => Err(not_callable(&other)),
        }
    }

    #[inline(never)]
    fn call_native(&mut self, native: &crate::value::NativeFn, args: &[Value]) -> VResult<Value> {
        if self.call_depth >= self.max_call_depth {
            return Err(RuntimeError::new("call stack overflow"));
        }
        self.call_depth += 1;
        self.native_depth += 1;
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (native.func)(self, args)));
        self.native_depth -= 1;
        self.call_depth -= 1;
        match result {
            Ok(result) => match result {
                Ok(value) => Ok(value),
                Err(mut e) => {
                    if e.frames.len() < 48 {
                        e.frames.push(TraceFrame {
                            function: native.name.to_string(),
                            pos: None,
                        });
                    }
                    Err(e)
                }
            },
            Err(_) => Err(RuntimeError::new(format!(
                "native function `{}` panicked",
                native.name
            ))),
        }
    }

    #[inline(never)]
    fn call_native_closure(
        &mut self,
        native: &crate::value::NativeClosure,
        args: &[Value],
    ) -> VResult<Value> {
        if self.call_depth >= self.max_call_depth {
            return Err(RuntimeError::new("call stack overflow"));
        }
        self.call_depth += 1;
        self.native_depth += 1;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            (native.func)(self, args, &native.state)
        }));
        self.native_depth -= 1;
        self.call_depth -= 1;
        match result {
            Ok(result) => match result {
                Ok(value) => Ok(value),
                Err(mut e) => {
                    if e.frames.len() < 48 {
                        e.frames.push(TraceFrame {
                            function: native.name.to_string(),
                            pos: None,
                        });
                    }
                    Err(e)
                }
            },
            Err(_) => Err(RuntimeError::new(format!(
                "native function `{}` panicked",
                native.name
            ))),
        }
    }

    fn take_stack(&mut self) -> Vec<Value> {
        self.stack_pool.pop().unwrap_or_default()
    }

    fn return_stack(&mut self, mut stack: Vec<Value>) {
        stack.clear();
        if self.stack_pool.len() < 256 && stack.capacity() <= 65_536 {
            self.stack_pool.push(stack);
        }
    }

    /// Take a pooled or fresh environment and bind the call's parameters in a
    /// single borrow. Recursive calls run this on every frame, so avoiding a
    /// second `RefCell` borrow and reusing the pooled bindings matters.
    fn take_call_env(
        &mut self,
        parent: &EnvRef,
        params: &[Rc<str>],
        args: &[Value],
        consumed: usize,
        variadic: bool,
    ) -> EnvRef {
        let env = match self.env_pool.pop() {
            Some(env) => env,
            None => Rc::new(RefCell::new(Env {
                vars: Vars::with_capacity(params.len()),
                parent: None,
                captured: false,
                registered: false,
            })),
        };
        {
            let mut frame = env.borrow_mut();
            frame.parent = Some(parent.clone());
            frame.vars.clear();
            for (name, value) in params.iter().take(consumed).zip(args) {
                frame.vars.push(name.clone(), value.clone());
            }
            if variadic {
                let rest: Vec<Value> = args[consumed..].to_vec();
                if let Some(name) = params.last() {
                    frame.vars.push(name.clone(), Value::list(rest));
                }
            }
        }
        env
    }

    fn finish_env(&mut self, env: EnvRef, escaped: Option<&Value>) {
        let _ = escaped;
        {
            let mut frame = env.borrow_mut();
            if frame.captured {
                // Deciding reachability here is both expensive (it walks the
                // whole global environment for every frame) and incomplete (a
                // native can hold a closure the roots cannot see). Leave the
                // scope to the periodic collector instead.
                drop(frame);
                self.note_cycle_work(4);
                return;
            }
            if self.env_pool.len() >= 1024 || Rc::strong_count(&env) != 1 {
                return;
            }
            frame.vars.clear();
            frame.parent = None;
        }
        self.env_pool.push(env);
    }

    #[inline(never)]
    fn call_closure_slice(&mut self, closure: &Closure, args: &[Value]) -> VResult<Value> {
        if self.call_depth >= self.max_call_depth {
            return Err(stack_overflow_error(&closure.proto.name));
        }
        let proto = &closure.proto;
        let argc = args.len();
        let fixed = proto.fixed_params();
        if argc < proto.required || (!proto.variadic && argc > fixed) {
            return Err(arity_error(proto, argc));
        }
        let consumed = fixed.min(argc);
        let frame_env =
            self.take_call_env(&closure.env, &proto.params, args, consumed, proto.variadic);
        // Every active frame is a mark root: even frames without closure
        // literals can hold values (lists, maps, closures) in their locals.
        // `frame_env` owns the frame and is cloned for the active list and for
        // `exec`, so a fresh frame can still be pooled after it finishes.
        let previous = if proto.has_closures {
            Some(self.current_protos.clone())
        } else {
            None
        };
        if previous.is_some() {
            self.current_protos = closure.protos.clone();
        }
        // Pin the arguments of closure-bearing frames: a closure created here
        // can escape into an argument container, and those containers live on
        // the caller operand stacks, which are not part of the mark roots.
        let pin_mark = if proto.has_closures {
            let mark = self.pinned.len();
            self.pinned.extend_from_slice(args);
            mark
        } else {
            usize::MAX
        };
        self.call_depth += 1;
        let env_mark = self.active_envs.len();
        self.active_envs.push(frame_env.clone());
        let mut stack = self.take_stack();
        let result = self.exec(proto, frame_env.clone(), argc, &mut stack);
        self.return_stack(stack);
        self.active_envs.truncate(env_mark);
        self.call_depth -= 1;
        if let Some(previous) = previous {
            self.current_protos = previous;
        }
        self.finish_env(frame_env, result.as_ref().ok());
        if pin_mark != usize::MAX {
            self.pinned.truncate(pin_mark);
        }
        result
    }

    fn call_from_stack(
        &mut self,
        callee: Value,
        stack: &mut Vec<Value>,
        count: usize,
    ) -> VResult<Value> {
        if stack.len() < count {
            return Err(RuntimeError::new("internal stack underflow while calling"));
        }
        let base = stack.len() - count;
        // A Senion callee can trigger the cycle collector before returning.
        // Keep the caller's partially built list/map/call operands alive while
        // that happens. Native calls are excluded: `native_depth` already
        // suspends collection for their whole duration.
        let pin_mark = if matches!(callee, Value::Closure(_))
            && stack[..base].iter().any(|value| !value.is_immediate())
        {
            let mark = self.pinned.len();
            self.pinned.extend_from_slice(&stack[..base]);
            mark
        } else {
            usize::MAX
        };
        let result = self.call_with_args(callee, &stack[base..]);
        if pin_mark != usize::MAX {
            self.pinned.truncate(pin_mark);
        }
        stack.truncate(base);
        result
    }

    fn register_env(&mut self, env: &EnvRef) {
        if self.env_registry.len() >= self.env_registry_next_prune {
            self.env_registry.retain(|weak| weak.strong_count() > 0);
            self.env_registry_next_prune = self.env_registry.len().max(4096).saturating_mul(2);
        }
        self.env_registry.push(Rc::downgrade(env));
    }

    fn note_cycle_work(&mut self, units: usize) {
        self.cycle_work = self.cycle_work.saturating_add(units);
    }

    /// Run the cycle collector after enough closure or frame work. `extra`
    /// contains values that are live in the current stack but not yet stored
    /// in any environment. Native calls that never touch a closure leave the
    /// counter unchanged, so large data loops do not pay for a heap scan.
    fn maybe_collect_cycles(&mut self, extra: &[Value]) {
        if !self.cycle_collector || self.native_depth > 0 || self.cycle_work < 4096 {
            return;
        }
        self.cycle_work = 0;
        self.collect_env_cycles(extra);
    }

    /// Reclaim environments that are only kept alive by cycles of closures.
    /// Marking starts at the global environment, the active frames and the
    /// values supplied by the caller. Every unmarked registered environment is
    /// cleared, which removes its outgoing references and lets `Rc` free the
    /// whole cycle.
    fn collect_env_cycles(&mut self, extra: &[Value]) {
        if !self.cycle_collector || self.native_depth > 0 {
            return;
        }
        let mut envs = HashSet::new();
        let mut containers = HashSet::new();
        Self::mark_env(&self.root, &mut envs, &mut containers);
        for env in &self.active_envs {
            Self::mark_env(env, &mut envs, &mut containers);
        }
        for value in &self.pinned {
            Self::mark_value(value, &mut envs, &mut containers);
        }
        for value in extra {
            Self::mark_value(value, &mut envs, &mut containers);
        }

        let mut registry = std::mem::take(&mut self.env_registry);
        registry.retain(|weak| {
            let Some(env) = weak.upgrade() else {
                return false;
            };
            let ptr = Rc::as_ptr(&env) as *const () as usize;
            if envs.contains(&ptr) {
                return true;
            }
            let mut env = env.borrow_mut();
            env.vars.clear();
            env.parent = None;
            false
        });
        self.env_registry = registry;
        self.env_registry_next_prune = self.env_registry.len().max(4096).saturating_mul(2);
    }

    fn mark_env(env: &EnvRef, envs: &mut HashSet<usize>, containers: &mut HashSet<usize>) {
        let ptr = Rc::as_ptr(env) as *const () as usize;
        if !envs.insert(ptr) {
            return;
        }
        let (values, parent) = {
            let env = env.borrow();
            (
                env.vars.values().cloned().collect::<Vec<_>>(),
                env.parent.clone(),
            )
        };
        if let Some(parent) = parent {
            Self::mark_env(&parent, envs, containers);
        }
        for value in &values {
            Self::mark_value(value, envs, containers);
        }
    }

    fn mark_value(value: &Value, envs: &mut HashSet<usize>, containers: &mut HashSet<usize>) {
        match value {
            Value::Closure(closure) => Self::mark_env(&closure.env, envs, containers),
            Value::NativeClosure(native) => Self::mark_value(&native.state, envs, containers),
            Value::List(items) => {
                let ptr = Rc::as_ptr(items) as *const () as usize;
                if !containers.insert(ptr) {
                    return;
                }
                let items = items.borrow().clone();
                for item in &items {
                    Self::mark_value(item, envs, containers);
                }
            }
            Value::Map(map) => {
                let ptr = Rc::as_ptr(map) as *const () as usize;
                if !containers.insert(ptr) {
                    return;
                }
                let values: Vec<Value> = map.borrow().values().cloned().collect();
                for item in &values {
                    Self::mark_value(item, envs, containers);
                }
            }
            Value::Iter(iterator) => {
                let ptr = Rc::as_ptr(iterator) as *const () as usize;
                if !containers.insert(ptr) {
                    return;
                }
                let values: Vec<Value> = {
                    let iterator = iterator.borrow();
                    match &*iterator {
                        IterState::List { data, .. } => data.clone(),
                        IterState::Map { entries, .. } => {
                            entries.iter().map(|(_, value)| value.clone()).collect()
                        }
                        _ => Vec::new(),
                    }
                };
                for item in &values {
                    Self::mark_value(item, envs, containers);
                }
            }
            _ => {}
        }
    }

    fn exec(
        &mut self,
        proto: &Rc<FunctionProto>,
        start_env: EnvRef,
        argc: usize,
        stack: &mut Vec<Value>,
    ) -> VResult<Value> {
        let mut env = start_env;
        let mut pc = 0usize;

        while pc < proto.code.len() {
            if let Some(remaining) = &mut self.step_limit {
                if *remaining == 0 {
                    let mut frame =
                        RuntimeError::at("execution step limit exceeded", proto.code[pc].pos);
                    frame.frames.push(TraceFrame {
                        function: proto.name.clone(),
                        pos: Some(proto.code[pc].pos),
                    });
                    return Err(frame);
                }
                *remaining -= 1;
            }
            let instr = &proto.code[pc];
            let pos = instr.pos;
            let mut jump_to: Option<usize> = None;

            macro_rules! fail {
                ($msg:expr) => {{
                    let mut frame = RuntimeError::at($msg, pos);
                    frame.frames.push(TraceFrame {
                        function: proto.name.clone(),
                        pos: Some(pos),
                    });
                    return Err(frame);
                }};
            }
            macro_rules! vtry {
                ($e:expr) => {
                    match $e {
                        Ok(value) => value,
                        Err(mut error) => {
                            if error.pos.is_none() {
                                error.pos = Some(pos);
                            }
                            if error.frames.len() < 48 {
                                error.frames.push(TraceFrame {
                                    function: proto.name.clone(),
                                    pos: Some(pos),
                                });
                            }
                            return Err(error);
                        }
                    }
                };
            }
            macro_rules! pop {
                () => {{
                    match stack.pop() {
                        Some(value) => value,
                        None => fail!("internal stack underflow"),
                    }
                }};
            }

            match &instr.op {
                Op::Lit(constant) => stack.push(const_to_value(constant)),
                Op::Get(name) => {
                    let value = vtry!(Env::get_cached2(&env, name, &instr.cache, &instr.cache2)
                        .ok_or_else(|| { RuntimeError::new(format!("undefined name `{name}`")) }));
                    stack.push(value);
                }
                Op::GetBinaryConst(name, op, constant) => {
                    let left = vtry!(Env::get_cached2(&env, name, &instr.cache, &instr.cache2)
                        .ok_or_else(|| { RuntimeError::new(format!("undefined name `{name}`")) }));
                    let result = match compare_const(*op, &left, constant) {
                        Some(ordering) => Value::Bool(ordering),
                        None => vtry!(self.binary_value(*op, left, const_to_value(constant))),
                    };
                    stack.push(result);
                }
                Op::GetBinaryVar(left_name, right_name, op) => {
                    let left = vtry!(Env::get_cached2(
                        &env,
                        left_name,
                        &instr.cache,
                        &instr.cache2
                    )
                    .ok_or_else(|| { RuntimeError::new(format!("undefined name `{left_name}`")) }));
                    let right =
                        vtry!(
                            Env::get_cached2(&env, right_name, &instr.cache3, &instr.cache4)
                                .ok_or_else(|| {
                                    RuntimeError::new(format!("undefined name `{right_name}`"))
                                })
                        );
                    let result = vtry!(self.binary_value(*op, left, right));
                    stack.push(result);
                }
                Op::BinaryConst(op, constant) => {
                    let left = pop!();
                    let result = match compare_const(*op, &left, constant) {
                        Some(ordering) => Value::Bool(ordering),
                        None => vtry!(self.binary_value(*op, left, const_to_value(constant))),
                    };
                    stack.push(result);
                }
                Op::SetBinaryConst(name, op, constant) => {
                    let left = vtry!(Env::get_cached2(&env, name, &instr.cache, &instr.cache2)
                        .ok_or_else(|| { RuntimeError::new(format!("undefined name `{name}`")) }));
                    let value = match compare_const(*op, &left, constant) {
                        Some(ordering) => Value::Bool(ordering),
                        None => vtry!(self.binary_value(*op, left, const_to_value(constant))),
                    };
                    if !Env::set_cached2(&env, name, value, &instr.cache, &instr.cache2) {
                        fail!(format!(
                            "cannot assign to `{name}` because it is not defined; use `:=` to define it"
                        ));
                    }
                }
                Op::SetBinaryVar(name, rhs_name, op) => {
                    let left = vtry!(Env::get_cached2(&env, name, &instr.cache, &instr.cache2)
                        .ok_or_else(|| { RuntimeError::new(format!("undefined name `{name}`")) }));
                    let right = vtry!(Env::get_cached2(
                        &env,
                        rhs_name,
                        &instr.cache3,
                        &instr.cache4
                    )
                    .ok_or_else(|| { RuntimeError::new(format!("undefined name `{rhs_name}`")) }));
                    let value = vtry!(self.binary_value(*op, left, right));
                    if !Env::set_cached2(&env, name, value, &instr.cache, &instr.cache2) {
                        fail!(format!(
                            "cannot assign to `{name}` because it is not defined; use `:=` to define it"
                        ));
                    }
                }
                Op::Define(name) => {
                    let value = pop!();
                    Env::define(&env, name.clone(), value);
                }
                Op::Set(name) => {
                    let value = pop!();
                    if !Env::set_cached2(&env, name, value, &instr.cache, &instr.cache2) {
                        fail!(format!(
                            "cannot assign to `{name}` because it is not defined; use `:=` to define it"
                        ));
                    }
                }
                Op::Pop => {
                    pop!();
                }
                Op::MakeList(count) => {
                    if stack.len() < *count {
                        fail!("internal stack underflow while building a list");
                    }
                    let items = stack.split_off(stack.len() - count);
                    stack.push(Value::list(items));
                }
                Op::MakeMap(keys) => {
                    if stack.len() < keys.len() {
                        fail!("internal stack underflow while building a map");
                    }
                    let values = stack.split_off(stack.len() - keys.len());
                    let mut map = BTreeMap::new();
                    for (key, value) in keys.iter().cloned().zip(values) {
                        map.insert(key, value);
                    }
                    stack.push(Value::map(map));
                }
                Op::MakeRange { inclusive } => {
                    let end = pop!();
                    let start = pop!();
                    let (Some(start), Some(end)) = (start.as_int(), end.as_int()) else {
                        fail!("range bounds must be integers");
                    };
                    let range = vtry!(
                        RangeValue::new(start, end, *inclusive, 1).map_err(RuntimeError::new)
                    );
                    stack.push(Value::range(range));
                }
                Op::Index => {
                    let index = pop!();
                    let object = pop!();
                    let value = vtry!(self.index_value(&object, &index));
                    stack.push(value);
                }
                Op::IndexOpt => {
                    let index = pop!();
                    let object = pop!();
                    let value = vtry!(self.optional_index_value(&object, &index));
                    stack.push(value);
                }
                Op::SetIndex => {
                    let value = pop!();
                    let index = pop!();
                    let object = pop!();
                    vtry!(self.set_index_value(&object, &index, value));
                }
                Op::Field(name) => {
                    let object = pop!();
                    let value = vtry!(self.field_value(&object, name));
                    stack.push(value);
                }
                Op::FieldOpt(name) => {
                    let object = pop!();
                    let value = vtry!(self.optional_field_value(&object, name));
                    stack.push(value);
                }
                Op::SetField(name) => {
                    let value = pop!();
                    let object = pop!();
                    vtry!(self.set_field_value(&object, name, value));
                }
                Op::Unary(op) => {
                    let value = pop!();
                    let result = vtry!(unary_value(*op, value));
                    stack.push(result);
                }
                Op::Binary(op) => {
                    let right = pop!();
                    let left = pop!();
                    let result = vtry!(self.binary_value(*op, left, right));
                    stack.push(result);
                }
                Op::Jump(target) => jump_to = Some(*target),
                Op::JumpIfFalse(target) => {
                    let value = pop!();
                    if !value.truthy() {
                        jump_to = Some(*target);
                    }
                }
                Op::JumpIfNotNil(target) => match stack.last() {
                    Some(Value::Nil) => {
                        stack.pop();
                    }
                    Some(_) => jump_to = Some(*target),
                    None => fail!("internal stack underflow"),
                },
                Op::Call(count) => {
                    if stack.len() < count + 1 {
                        fail!("internal stack underflow while calling");
                    }
                    let base = stack.len() - count;
                    let callee = stack.remove(base - 1);
                    let result = vtry!(self.call_from_stack(callee, stack, *count));
                    stack.push(result);
                    self.maybe_collect_cycles(stack.as_slice());
                }
                Op::CallNameBinaryConstArg(callee_name, arg_name, op, constant) => {
                    let callee =
                        vtry!(
                            Env::get_cached2(&env, callee_name, &instr.cache, &instr.cache3)
                                .ok_or_else(|| {
                                    RuntimeError::new(format!("undefined name `{callee_name}`"))
                                })
                        );
                    let left = vtry!(Env::get_cached2(
                        &env,
                        arg_name,
                        &instr.cache2,
                        &instr.cache4
                    )
                    .ok_or_else(|| { RuntimeError::new(format!("undefined name `{arg_name}`")) }));
                    let arg = match (left, *op, constant) {
                        (Value::Int(a), BinCode::Sub, Const::Int(b)) => match a.checked_sub(*b) {
                            Some(value) => Value::Int(value),
                            None => vtry!(self.binary_value(
                                BinCode::Sub,
                                Value::Int(a),
                                Value::Int(*b)
                            )),
                        },
                        (Value::Int(a), BinCode::Add, Const::Int(b)) => match a.checked_add(*b) {
                            Some(value) => Value::Int(value),
                            None => vtry!(self.binary_value(
                                BinCode::Add,
                                Value::Int(a),
                                Value::Int(*b)
                            )),
                        },
                        (Value::Int(a), BinCode::Mul, Const::Int(b)) => match a.checked_mul(*b) {
                            Some(value) => Value::Int(value),
                            None => vtry!(self.binary_value(
                                BinCode::Mul,
                                Value::Int(a),
                                Value::Int(*b)
                            )),
                        },
                        (left, op, constant) => {
                            vtry!(self.binary_value(op, left, const_to_value(constant)))
                        }
                    };
                    let pin_mark = if matches!(callee, Value::Closure(_))
                        && stack.iter().any(|value| !value.is_immediate())
                    {
                        let mark = self.pinned.len();
                        self.pinned.extend_from_slice(stack);
                        mark
                    } else {
                        usize::MAX
                    };
                    let result = self.call_with_args(callee, &[arg]);
                    if pin_mark != usize::MAX {
                        self.pinned.truncate(pin_mark);
                    }
                    let result = vtry!(result);
                    stack.push(result);
                    self.maybe_collect_cycles(stack.as_slice());
                }
                Op::ReturnIfBinaryConst(name, op, constant, ret) => {
                    let left = vtry!(Env::get_cached(&env, name, &instr.cache)
                        .ok_or_else(|| RuntimeError::new(format!("undefined name `{name}`"))));
                    let hit = match compare_const(*op, &left, constant) {
                        Some(hit) => hit,
                        None => {
                            let condition = vtry!(self.binary_value(
                                *op,
                                left.clone(),
                                const_to_value(constant),
                            ));
                            condition.truthy()
                        }
                    };
                    if hit {
                        // `when n < k then return n end` reads the same
                        // binding twice otherwise, which is the hot base case
                        // of recursive functions.
                        if ret.as_deref() == Some(name.as_ref()) {
                            return Ok(left);
                        }
                        let value = match ret {
                            Some(ret) => vtry!(Env::get_cached(&env, ret, &instr.cache2)
                                .ok_or_else(|| {
                                    RuntimeError::new(format!("undefined name `{ret}`"))
                                })),
                            None => left,
                        };
                        return Ok(value);
                    }
                }
                Op::ReturnConst(constant) => {
                    return Ok(const_to_value(constant));
                }
                Op::ReturnName(name) => {
                    let value = vtry!(Env::get_cached2(&env, name, &instr.cache, &instr.cache2)
                        .ok_or_else(|| RuntimeError::new(format!("undefined name `{name}`"))));
                    return Ok(value);
                }
                Op::ReturnBinary(op) => {
                    let right = pop!();
                    let left = pop!();
                    let value = vtry!(self.binary_value(*op, left, right));
                    return Ok(value);
                }
                Op::Return => {
                    return Ok(stack.pop().unwrap_or(Value::Nil));
                }
                Op::MakeClosure(index) => {
                    let Some(function) = self.current_protos.get(*index).cloned() else {
                        fail!("internal error: closure index out of range");
                    };
                    let register = {
                        let mut frame = env.borrow_mut();
                        frame.captured = true;
                        if frame.registered {
                            false
                        } else {
                            frame.registered = true;
                            true
                        }
                    };
                    if register {
                        self.register_env(&env);
                    }
                    stack.push(Value::Closure(Rc::new(Closure {
                        proto: function,
                        env: env.clone(),
                        protos: self.current_protos.clone(),
                    })));
                    self.note_cycle_work(1);
                    self.maybe_collect_cycles(stack.as_slice());
                }
                Op::IterInit => {
                    let value = pop!();
                    let iterator = vtry!(IterState::new(&value).map_err(RuntimeError::new));
                    stack.push(Value::Iter(Rc::new(RefCell::new(iterator))));
                }
                Op::IterNext(target) => {
                    let Some(Value::Iter(iterator)) = stack.last() else {
                        fail!("internal error: expected an iterator");
                    };
                    let next = iterator.borrow_mut().next();
                    match next {
                        Some(value) => stack.push(value),
                        None => jump_to = Some(*target),
                    }
                }
                Op::EnterScope => {
                    // Registration is deferred until a closure actually
                    // captures the scope; most loop scopes never do.
                    let child = Env::child(&env);
                    self.active_envs.push(child.clone());
                    env = child;
                }
                Op::ExitScope => {
                    let parent = env.borrow().parent.clone();
                    match parent {
                        Some(parent) => {
                            if self
                                .active_envs
                                .last()
                                .map(|active| Rc::ptr_eq(active, &env))
                                .unwrap_or(false)
                            {
                                self.active_envs.pop();
                            }
                            // Block scopes are left to the cycle collector;
                            // clearing them here is not sound while a
                            // native holds the closures that capture them.
                            self.note_cycle_work(2);
                            env = parent;
                        }
                        None => fail!("internal error: scope underflow"),
                    }
                }
                Op::HasArg(index) => stack.push(Value::Bool(*index < argc)),
                Op::IndexConst(index) => {
                    let object = pop!();
                    let value = match &object {
                        Value::List(items) => items.borrow().get(*index).cloned(),
                        Value::Text(text) => {
                            text.chars().nth(*index).map(|c| Value::text(c.to_string()))
                        }
                        Value::Bytes(data) => data.get(*index).map(|byte| Value::Int(*byte as i64)),
                        _ => None,
                    };
                    match value {
                        Some(value) => stack.push(value),
                        None => fail!("index out of range"),
                    }
                }
                Op::Len => {
                    let value = pop!();
                    let len = vtry!(value_len(&value));
                    stack.push(Value::Int(len as i64));
                }
                Op::HasKey(key) => {
                    let object = pop!();
                    match &object {
                        Value::Map(map) => stack.push(Value::Bool(map.borrow().contains_key(key))),
                        _ => stack.push(Value::Bool(false)),
                    }
                }
                Op::CheckType(tag) => {
                    let value = pop!();
                    let matches = match tag {
                        TypeTag::List => matches!(value, Value::List(_)),
                        TypeTag::Map => matches!(value, Value::Map(_)),
                    };
                    stack.push(Value::Bool(matches));
                }
                Op::ListRest(start) => {
                    let value = pop!();
                    match value {
                        Value::List(items) => {
                            let items = items.borrow();
                            let rest = items.iter().skip(*start).cloned().collect();
                            stack.push(Value::list(rest));
                        }
                        _ => fail!("rest patterns require a list"),
                    }
                }
                Op::Dup => match stack.last().cloned() {
                    Some(value) => stack.push(value),
                    None => fail!("internal stack underflow"),
                },
                Op::BindPat(pattern) => {
                    let value = pop!();
                    match pattern {
                        Pat::Wildcard => {}
                        Pat::Bind(name) => Env::define_str(&env, name, value),
                        pattern => vtry!(self.bind_pattern(&env, pattern, value)),
                    }
                }
                Op::TryPat(pattern, target) => {
                    let value = pop!();
                    let mut bindings = Vec::new();
                    if self.match_pattern(pattern, &value, &mut bindings) {
                        for (name, value) in bindings {
                            Env::define_str(&env, &name, value);
                        }
                    } else {
                        jump_to = Some(*target);
                    }
                }
                Op::Fail(message) => fail!(message.clone()),
                Op::ToText => {
                    let value = pop!();
                    stack.push(Value::text(value.to_text()));
                }
            }
            pc = jump_to.unwrap_or(pc + 1);
        }
        Ok(Value::Nil)
    }

    // ------------------------------------------------------------------
    // Runtime helpers
    // ------------------------------------------------------------------

    pub fn random_u64(&mut self) -> u64 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        x
    }

    pub fn random_f64(&mut self) -> f64 {
        (self.random_u64() >> 11) as f64 / ((1u64 << 53) as f64)
    }

    pub fn seed_random(&mut self, seed: u64) {
        self.rng_state = if seed == 0 { 0x9e3779b97f4a7c15 } else { seed };
    }

    fn index_value(&mut self, object: &Value, index: &Value) -> VResult<Value> {
        match object {
            Value::Bytes(data) => match index {
                Value::Int(n) => {
                    let idx = resolve_index(*n, data.len())?;
                    Ok(Value::Int(data[idx] as i64))
                }
                Value::Range(range) => {
                    let indices = slice_indices(range, data.len())?;
                    let out: Vec<u8> = indices.into_iter().map(|i| data[i]).collect();
                    Ok(Value::bytes(out))
                }
                other => Err(RuntimeError::new(format!(
                    "bytes indexes must be integers or ranges, not {}",
                    other.type_name()
                ))),
            },
            Value::List(items) => match index {
                Value::Int(n) => {
                    let items = items.borrow();
                    let idx = resolve_index(*n, items.len())?;
                    Ok(items[idx].clone())
                }
                Value::Range(range) => {
                    let items = items.borrow();
                    let indices = slice_indices(range, items.len())?;
                    Ok(Value::list(
                        indices.into_iter().map(|i| items[i].clone()).collect(),
                    ))
                }
                other => Err(RuntimeError::new(format!(
                    "list indexes must be integers or ranges, not {}",
                    other.type_name()
                ))),
            },
            Value::Text(text) => match index {
                Value::Int(n) => {
                    let chars: Vec<char> = text.chars().collect();
                    let idx = resolve_index(*n, chars.len())?;
                    Ok(Value::text(chars[idx].to_string()))
                }
                Value::Range(range) => {
                    let chars: Vec<char> = text.chars().collect();
                    let indices = slice_indices(range, chars.len())?;
                    let s: String = indices.into_iter().map(|i| chars[i]).collect();
                    Ok(Value::text(s))
                }
                other => Err(RuntimeError::new(format!(
                    "text indexes must be integers or ranges, not {}",
                    other.type_name()
                ))),
            },
            Value::Map(map) => {
                let key = index.as_text().ok_or_else(|| {
                    RuntimeError::new(format!("map keys must be text, not {}", index.type_name()))
                })?;
                map.borrow()
                    .get(key)
                    .cloned()
                    .ok_or_else(|| RuntimeError::new(format!("key \"{key}\" not found in map")))
            }
            Value::Range(range) => {
                let n = index.as_int().ok_or_else(|| {
                    RuntimeError::new(format!(
                        "range indexes must be integers, not {}",
                        index.type_name()
                    ))
                })?;
                let idx = resolve_index(n, range.len())?;
                range
                    .at(idx)
                    .map(Value::Int)
                    .ok_or_else(|| RuntimeError::new("index out of range"))
            }
            other => Err(RuntimeError::new(format!(
                "{} cannot be indexed",
                other.type_name()
            ))),
        }
    }

    fn set_index_value(&mut self, object: &Value, index: &Value, value: Value) -> VResult<()> {
        match object {
            Value::List(items) => {
                let n = index
                    .as_int()
                    .ok_or_else(|| RuntimeError::new("list indexes must be integers"))?;
                let mut items = items.borrow_mut();
                let idx = resolve_index(n, items.len())?;
                items[idx] = value;
                Ok(())
            }
            Value::Map(map) => {
                let key = index
                    .as_text()
                    .ok_or_else(|| RuntimeError::new("map keys must be text"))?;
                map.borrow_mut().insert(key.to_string(), value);
                Ok(())
            }
            Value::Text(_) => Err(RuntimeError::new("text values are immutable")),
            Value::Bytes(_) => Err(RuntimeError::new("bytes values are immutable")),
            other => Err(RuntimeError::new(format!(
                "cannot assign into a {}",
                other.type_name()
            ))),
        }
    }

    fn field_value(&mut self, object: &Value, name: &str) -> VResult<Value> {
        match object {
            Value::Map(map) => map
                .borrow()
                .get(name)
                .cloned()
                .ok_or_else(|| RuntimeError::new(format!("field `{name}` not found"))),
            other => Err(RuntimeError::new(format!(
                "cannot read field `{name}` from {}",
                other.type_name()
            ))),
        }
    }

    fn optional_field_value(&mut self, object: &Value, name: &str) -> VResult<Value> {
        match object {
            Value::Nil => Ok(Value::Nil),
            Value::Map(map) => Ok(map.borrow().get(name).cloned().unwrap_or(Value::Nil)),
            other => Err(RuntimeError::new(format!(
                "cannot read field `{name}` from {}",
                other.type_name()
            ))),
        }
    }

    fn optional_index_value(&mut self, object: &Value, index: &Value) -> VResult<Value> {
        match object {
            Value::Nil => Ok(Value::Nil),
            Value::Map(map) => {
                let key = index.as_text().ok_or_else(|| {
                    RuntimeError::new(format!("map keys must be text, not {}", index.type_name()))
                })?;
                Ok(map.borrow().get(key).cloned().unwrap_or(Value::Nil))
            }
            Value::List(items) => match index {
                Value::Int(n) => {
                    let items = items.borrow();
                    Ok(resolve_index(*n, items.len())
                        .map(|idx| items[idx].clone())
                        .unwrap_or(Value::Nil))
                }
                _ => self.index_value(object, index),
            },
            Value::Text(text) => match index {
                Value::Int(n) => {
                    let chars: Vec<char> = text.chars().collect();
                    Ok(resolve_index(*n, chars.len())
                        .map(|idx| Value::text(chars[idx].to_string()))
                        .unwrap_or(Value::Nil))
                }
                _ => self.index_value(object, index),
            },
            Value::Bytes(data) => match index {
                Value::Int(n) => Ok(resolve_index(*n, data.len())
                    .map(|idx| Value::Int(data[idx] as i64))
                    .unwrap_or(Value::Nil)),
                _ => self.index_value(object, index),
            },
            Value::Range(range) => match index {
                Value::Int(n) => Ok(resolve_index(*n, range.len())
                    .ok()
                    .and_then(|idx| range.at(idx))
                    .map(Value::Int)
                    .unwrap_or(Value::Nil)),
                _ => self.index_value(object, index),
            },
            _ => self.index_value(object, index),
        }
    }

    fn set_field_value(&mut self, object: &Value, name: &str, value: Value) -> VResult<()> {
        match object {
            Value::Map(map) => {
                map.borrow_mut().insert(name.to_string(), value);
                Ok(())
            }
            other => Err(RuntimeError::new(format!(
                "cannot set field `{name}` on {}",
                other.type_name()
            ))),
        }
    }

    fn bind_pattern(&mut self, env: &EnvRef, pattern: &Pat, value: Value) -> VResult<()> {
        let mut bindings = Vec::new();
        if !self.match_pattern(pattern, &value, &mut bindings) {
            return Err(RuntimeError::new(format!(
                "value does not match pattern {}",
                pat_display(pattern)
            )));
        }
        for (name, value) in bindings {
            Env::define_str(env, &name, value);
        }
        Ok(())
    }

    fn match_pattern(
        &self,
        pattern: &Pat,
        value: &Value,
        bindings: &mut Vec<(String, Value)>,
    ) -> bool {
        match pattern {
            Pat::Wildcard => true,
            Pat::Bind(name) => {
                bindings.push((name.clone(), value.clone()));
                true
            }
            Pat::Lit(constant) => const_to_value(constant).equals(value),
            Pat::List { items, rest } => {
                let Value::List(list) = value else {
                    return false;
                };
                let list = list.borrow();
                let minimum = items.len();
                if rest.is_none() {
                    if list.len() != minimum {
                        return false;
                    }
                } else if list.len() < minimum {
                    return false;
                }
                for (i, item) in items.iter().enumerate() {
                    if !self.match_pattern(item, &list[i], bindings) {
                        return false;
                    }
                }
                if let Some(rest_pattern) = rest {
                    let tail = Value::list(list.iter().skip(minimum).cloned().collect());
                    if !self.match_pattern(rest_pattern, &tail, bindings) {
                        return false;
                    }
                }
                true
            }
            Pat::Map { entries } => {
                let Value::Map(map) = value else {
                    return false;
                };
                let map = map.borrow();
                for (key, pattern) in entries {
                    let Some(field) = map.get(key) else {
                        return false;
                    };
                    if !self.match_pattern(pattern, field, bindings) {
                        return false;
                    }
                }
                true
            }
        }
    }

    #[inline]
    fn binary_value(&mut self, op: BinCode, left: Value, right: Value) -> VResult<Value> {
        // Small-integer arithmetic is by far the most common case in loops
        // and recursive code. Compute in i128 and promote to BigInt only when
        // the result no longer fits in i64.
        if let (Value::Int(a), Value::Int(b)) = (&left, &right) {
            match op {
                BinCode::Add => {
                    return match a.checked_add(*b) {
                        Some(value) => Ok(Value::Int(value)),
                        None => Ok(crate::value::bigint_value(
                            BigInt::from(*a) + BigInt::from(*b),
                        )),
                    }
                }
                BinCode::Sub => {
                    return match a.checked_sub(*b) {
                        Some(value) => Ok(Value::Int(value)),
                        None => Ok(crate::value::bigint_value(
                            BigInt::from(*a) - BigInt::from(*b),
                        )),
                    }
                }
                BinCode::Mul => {
                    return match a.checked_mul(*b) {
                        Some(value) => Ok(Value::Int(value)),
                        None => Ok(crate::value::bigint_value(
                            BigInt::from(*a) * BigInt::from(*b),
                        )),
                    }
                }
                BinCode::Eq => return Ok(Value::Bool(a == b)),
                BinCode::Ne => return Ok(Value::Bool(a != b)),
                BinCode::Lt => return Ok(Value::Bool(a < b)),
                BinCode::Le => return Ok(Value::Bool(a <= b)),
                BinCode::Gt => return Ok(Value::Bool(a > b)),
                BinCode::Ge => return Ok(Value::Bool(a >= b)),
                BinCode::BitOr => return Ok(Value::Int(a | b)),
                BinCode::BitXor => return Ok(Value::Int(a ^ b)),
                BinCode::BitAnd => return Ok(Value::Int(a & b)),
                _ => {}
            }
        }
        match op {
            BinCode::Add => add_values(left, right),
            BinCode::Sub => subtract_values(left, right),
            BinCode::Mul => multiply_values(left, right),
            BinCode::Div => {
                let (a, b) = numeric_pair(left, right, "division")?;
                if b == 0.0 {
                    return Err(RuntimeError::new("division by zero"));
                }
                Ok(Value::Float(a / b))
            }
            BinCode::FloorDiv => floor_div_values(left, right),
            BinCode::Mod => modulo_values(left, right),
            BinCode::Pow => pow_values(left, right),
            BinCode::Eq => Ok(Value::Bool(left.equals(&right))),
            BinCode::Ne => Ok(Value::Bool(!left.equals(&right))),
            BinCode::Lt => compare_test(left, right, |o| o == Ordering::Less),
            BinCode::Le => compare_test(left, right, |o| o != Ordering::Greater),
            BinCode::Gt => compare_test(left, right, |o| o == Ordering::Greater),
            BinCode::Ge => compare_test(left, right, |o| o != Ordering::Less),
            BinCode::BitOr
            | BinCode::BitXor
            | BinCode::BitAnd
            | BinCode::ShiftLeft
            | BinCode::ShiftRight => bitwise_values(left, right, op),
            BinCode::In => contains_value(right, left),
            BinCode::Range => make_range(left, right, false),
            BinCode::RangeInclusive => make_range(left, right, true),
        }
    }
}

#[cold]
#[inline(never)]
fn not_callable(value: &Value) -> RuntimeError {
    RuntimeError::new(format!("cannot call a value of type {}", value.type_name()))
}

#[cold]
#[inline(never)]
fn stack_overflow_error(name: &str) -> RuntimeError {
    RuntimeError::new(format!("call stack overflow while calling `{name}`"))
}

#[cold]
#[inline(never)]
fn arity_error(proto: &FunctionProto, argc: usize) -> RuntimeError {
    let fixed = proto.fixed_params();
    let expected = if proto.variadic {
        if proto.required == fixed {
            format!("at least {} argument(s)", proto.required)
        } else {
            format!("{} to {} argument(s)", proto.required, fixed)
        }
    } else if proto.required == fixed {
        format!("{} argument(s)", fixed)
    } else {
        format!("{} to {} argument(s)", proto.required, fixed)
    };
    RuntimeError::new(format!(
        "function `{}` expects {expected}, got {argc}",
        proto.name
    ))
}

#[inline]
fn const_to_value(constant: &Const) -> Value {
    match constant {
        Const::Nil => Value::Nil,
        Const::Bool(b) => Value::Bool(*b),
        Const::Int(n) => Value::Int(*n),
        Const::BigInt(n) => crate::value::bigint_value((**n).clone()),
        Const::Float(f) => Value::Float(*f),
        Const::Text(s) => Value::text(s.clone()),
    }
}

fn pat_display(pattern: &Pat) -> String {
    match pattern {
        Pat::Wildcard => "_".into(),
        Pat::Bind(name) => name.clone(),
        Pat::Lit(constant) => const_to_value(constant).show(),
        Pat::List { items, rest } => {
            let mut parts: Vec<String> = items.iter().map(pat_display).collect();
            if let Some(rest) = rest {
                parts.push(format!("...{}", pat_display(rest)));
            }
            format!("[{}]", parts.join(", "))
        }
        Pat::Map { entries } => {
            let parts: Vec<String> = entries
                .iter()
                .map(|(k, p)| format!("{k}: {}", pat_display(p)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

fn resolve_index(index: i64, len: usize) -> VResult<usize> {
    let resolved = if index < 0 {
        len as i128 + index as i128
    } else {
        index as i128
    };
    if resolved < 0 || resolved >= len as i128 {
        Err(RuntimeError::new(format!(
            "index {index} is out of range for length {len}"
        )))
    } else {
        Ok(resolved as usize)
    }
}

fn slice_indices(range: &RangeValue, len: usize) -> VResult<Vec<usize>> {
    if range.step <= 0 {
        return Err(RuntimeError::new(
            "slices require a positive step; write an explicit loop for reverse slices",
        ));
    }
    let fix = |n: i64| -> i128 {
        let value = n as i128;
        if value < 0 {
            value + len as i128
        } else {
            value
        }
    };
    let start = fix(range.start).clamp(0, len as i128) as usize;
    let mut end = fix(range.end);
    if range.inclusive && end < len as i128 {
        end += 1;
    }
    let end = end.clamp(0, len as i128) as usize;
    let mut out = Vec::new();
    let mut i = start;
    while i < end {
        out.push(i);
        i += range.step as usize;
    }
    Ok(out)
}

fn value_len(value: &Value) -> VResult<usize> {
    match value {
        Value::Text(text) => Ok(text.chars().count()),
        Value::Bytes(data) => Ok(data.len()),
        Value::List(items) => Ok(items.borrow().len()),
        Value::Map(map) => Ok(map.borrow().len()),
        Value::Range(range) => Ok(range.len()),
        other => Err(RuntimeError::new(format!(
            "{} has no length",
            other.type_name()
        ))),
    }
}

/// Evaluate `value op constant` when both sides are primitives. Returns `None`
/// for operators or types that need the general value machinery.
#[inline]
fn compare_const(op: BinCode, left: &Value, constant: &Const) -> Option<bool> {
    if !matches!(
        op,
        BinCode::Eq | BinCode::Ne | BinCode::Lt | BinCode::Le | BinCode::Gt | BinCode::Ge
    ) {
        return None;
    }
    let ordering = match (left, constant) {
        (Value::Int(a), Const::Int(b)) => Some(a.cmp(b)),
        (Value::BigInt(a), Const::Int(b)) => Some(a.as_ref().cmp(&BigInt::from(*b))),
        (Value::Int(a), Const::BigInt(b)) => Some(BigInt::from(*a).cmp(b.as_ref())),
        (Value::BigInt(a), Const::BigInt(b)) => Some(a.as_ref().cmp(b.as_ref())),
        (Value::Float(a), Const::Float(b)) => a.partial_cmp(b),
        (Value::Int(a), Const::Float(b)) => (*a as f64).partial_cmp(b),
        (Value::BigInt(a), Const::Float(b)) => a.to_f64().and_then(|a| a.partial_cmp(b)),
        (Value::Float(a), Const::Int(b)) => a.partial_cmp(&(*b as f64)),
        (Value::Text(a), Const::Text(b)) => Some(a.as_ref().cmp(b.as_str())),
        (Value::Bool(a), Const::Bool(b)) if matches!(op, BinCode::Eq | BinCode::Ne) => {
            return Some((a == b) == matches!(op, BinCode::Eq));
        }
        (Value::Nil, Const::Nil) if matches!(op, BinCode::Eq | BinCode::Ne) => {
            return Some(matches!(op, BinCode::Eq));
        }
        _ => return None,
    };
    match op {
        BinCode::Eq => Some(ordering == Some(Ordering::Equal)),
        BinCode::Ne => Some(ordering != Some(Ordering::Equal)),
        BinCode::Lt => ordering.map(|o| o == Ordering::Less),
        BinCode::Le => ordering.map(|o| o != Ordering::Greater),
        BinCode::Gt => ordering.map(|o| o == Ordering::Greater),
        BinCode::Ge => ordering.map(|o| o != Ordering::Less),
        _ => None,
    }
}

fn numeric_pair(a: Value, b: Value, what: &str) -> VResult<(f64, f64)> {
    match (a.as_f64(), b.as_f64()) {
        (Some(a), Some(b)) => Ok((a, b)),
        _ => Err(RuntimeError::new(format!(
            "{what} needs numbers, got {} and {}",
            a.type_name(),
            b.type_name()
        ))),
    }
}

fn int_operands(left: &Value, right: &Value) -> Option<(BigInt, BigInt)> {
    Some((left.as_bigint()?, right.as_bigint()?))
}

fn check_bigint(value: BigInt) -> VResult<Value> {
    if crate::value::bigint_within_limit(&value) {
        Ok(crate::value::bigint_value(value))
    } else {
        Err(RuntimeError::new("integer result is too large"))
    }
}

fn checked_mul(a: &BigInt, b: &BigInt) -> VResult<BigInt> {
    if a.bits().saturating_add(b.bits()) > crate::value::MAX_BIGINT_BITS {
        return Err(RuntimeError::new("integer result is too large"));
    }
    Ok(a * b)
}

fn subtract_values(left: Value, right: Value) -> VResult<Value> {
    match (left, right) {
        (Value::Int(a), Value::Int(b)) => match a.checked_sub(b) {
            Some(value) => Ok(Value::Int(value)),
            None => Ok(crate::value::bigint_value(
                BigInt::from(a) - BigInt::from(b),
            )),
        },
        (left, right) => {
            if let Some((a, b)) = int_operands(&left, &right) {
                return check_bigint(a - b);
            }
            let (a, b) = numeric_pair(left, right, "subtraction")?;
            Ok(Value::Float(a - b))
        }
    }
}

fn bitwise_values(left: Value, right: Value, op: BinCode) -> VResult<Value> {
    let Some((a, b)) = int_operands(&left, &right) else {
        return Err(RuntimeError::new(
            "bitwise and shift operators require integer operands",
        ));
    };
    let result = match op {
        BinCode::BitOr => a | b,
        BinCode::BitXor => a ^ b,
        BinCode::BitAnd => a & b,
        BinCode::ShiftLeft | BinCode::ShiftRight => {
            let shift = b
                .to_usize()
                .ok_or_else(|| RuntimeError::new("shift amount must be non-negative"))?;
            if shift > 1_000_000 {
                return Err(RuntimeError::new("shift amount is too large"));
            }
            if op == BinCode::ShiftLeft {
                if a.bits().saturating_add(shift as u64) > crate::value::MAX_BIGINT_BITS {
                    return Err(RuntimeError::new("shift result is too large"));
                }
                a << shift
            } else {
                a >> shift
            }
        }
        _ => unreachable!("bitwise_values only receives bit operators"),
    };
    Ok(crate::value::bigint_value(result))
}

fn add_values(left: Value, right: Value) -> VResult<Value> {
    match (left, right) {
        (Value::Int(a), Value::Int(b)) => match a.checked_add(b) {
            Some(value) => Ok(Value::Int(value)),
            None => Ok(crate::value::bigint_value(
                BigInt::from(a) + BigInt::from(b),
            )),
        },
        (left @ (Value::Int(_) | Value::BigInt(_)), right @ (Value::Int(_) | Value::BigInt(_))) => {
            let (a, b) = int_operands(&left, &right).expect("integer operands");
            check_bigint(a + b)
        }
        (Value::Int(a), Value::Float(b)) => Ok(Value::Float(a as f64 + b)),
        (Value::Float(a), Value::Int(b)) => Ok(Value::Float(a + b as f64)),
        (Value::Float(a), Value::Float(b)) => Ok(Value::Float(a + b)),
        (Value::Text(a), Value::Text(b)) => Ok(Value::text(format!("{a}{b}"))),
        (Value::Bytes(a), Value::Bytes(b)) => {
            let mut out = Vec::with_capacity(a.len() + b.len());
            out.extend_from_slice(&a);
            out.extend_from_slice(&b);
            Ok(Value::bytes(out))
        }
        (Value::List(a), Value::List(b)) => {
            let mut out = a.borrow().clone();
            out.extend(b.borrow().iter().cloned());
            Ok(Value::list(out))
        }
        (Value::Map(a), Value::Map(b)) => {
            let mut out = a.borrow().clone();
            for (k, v) in b.borrow().iter() {
                out.insert(k.clone(), v.clone());
            }
            Ok(Value::map(out))
        }
        (left, right) => Err(RuntimeError::new(format!(
            "cannot add {} and {}; use `str()` or interpolation to join text",
            left.type_name(),
            right.type_name()
        ))),
    }
}

fn multiply_values(left: Value, right: Value) -> VResult<Value> {
    match (left, right) {
        (Value::Int(a), Value::Int(b)) => match a.checked_mul(b) {
            Some(value) => Ok(Value::Int(value)),
            None => Ok(crate::value::bigint_value(
                BigInt::from(a) * BigInt::from(b),
            )),
        },
        (left @ (Value::Int(_) | Value::BigInt(_)), right @ (Value::Int(_) | Value::BigInt(_))) => {
            let (a, b) = int_operands(&left, &right).expect("integer operands");
            check_bigint(checked_mul(&a, &b)?)
        }
        (Value::BigInt(a), Value::Float(b)) => {
            Ok(Value::Float(a.to_f64().unwrap_or(f64::INFINITY) * b))
        }
        (Value::Float(a), Value::BigInt(b)) => {
            Ok(Value::Float(a * b.to_f64().unwrap_or(f64::INFINITY)))
        }
        (Value::Int(a), Value::Float(b)) => Ok(Value::Float(a as f64 * b)),
        (Value::Float(a), Value::Int(b)) => Ok(Value::Float(a * b as f64)),
        (Value::Float(a), Value::Float(b)) => Ok(Value::Float(a * b)),
        (Value::Text(_), Value::BigInt(_))
        | (Value::BigInt(_), Value::Text(_))
        | (Value::Bytes(_), Value::BigInt(_))
        | (Value::BigInt(_), Value::Bytes(_))
        | (Value::List(_), Value::BigInt(_))
        | (Value::BigInt(_), Value::List(_)) => {
            Err(RuntimeError::new("repetition count is too large"))
        }
        (Value::Text(text), Value::Int(n)) | (Value::Int(n), Value::Text(text)) => {
            let count = n.max(0) as usize;
            if text.len().saturating_mul(count) > 64 * 1024 * 1024 {
                return Err(RuntimeError::new("text repetition is too large"));
            }
            Ok(Value::text(text.repeat(count)))
        }
        (Value::Bytes(data), Value::Int(n)) | (Value::Int(n), Value::Bytes(data)) => {
            let count = n.max(0) as usize;
            if data.len().saturating_mul(count) > 64 * 1024 * 1024 {
                return Err(RuntimeError::new("bytes repetition is too large"));
            }
            let mut out = Vec::with_capacity(data.len().saturating_mul(count));
            for _ in 0..count {
                out.extend_from_slice(&data);
            }
            Ok(Value::bytes(out))
        }
        (Value::List(items), Value::Int(n)) | (Value::Int(n), Value::List(items)) => {
            let count = n.max(0) as usize;
            let items = items.borrow();
            if items.len().saturating_mul(count) > 10_000_000 {
                return Err(RuntimeError::new("list repetition is too large"));
            }
            let mut out = Vec::with_capacity(items.len().saturating_mul(count));
            for _ in 0..count {
                out.extend(items.iter().cloned());
            }
            Ok(Value::list(out))
        }
        (left, right) => Err(RuntimeError::new(format!(
            "cannot multiply {} by {}",
            left.type_name(),
            right.type_name()
        ))),
    }
}

fn floor_div_values(left: Value, right: Value) -> VResult<Value> {
    if let (Value::Int(a), Value::Int(b)) = (&left, &right) {
        if *b == 0 {
            return Err(RuntimeError::new("division by zero"));
        }
        let (q, _) = div_floor_i128(*a, *b);
        return match i64::try_from(q) {
            Ok(value) => Ok(Value::Int(value)),
            Err(_) => Ok(crate::value::bigint_value(BigInt::from(q))),
        };
    }
    if let Some((a, b)) = int_operands(&left, &right) {
        if b.is_zero() {
            return Err(RuntimeError::new("division by zero"));
        }
        let (q, _) = div_floor_big(&a, &b);
        return Ok(crate::value::bigint_value(q));
    }
    let (a, b) = numeric_pair(left, right, "floor division")?;
    if b == 0.0 {
        return Err(RuntimeError::new("division by zero"));
    }
    Ok(Value::Float((a / b).floor()))
}

fn modulo_values(left: Value, right: Value) -> VResult<Value> {
    if let (Value::Int(a), Value::Int(b)) = (&left, &right) {
        if *b == 0 {
            return Err(RuntimeError::new("modulo by zero"));
        }
        let (_, r) = div_floor_i128(*a, *b);
        // For two i64 operands the remainder always fits in i64.
        return Ok(Value::Int(r as i64));
    }
    if let Some((a, b)) = int_operands(&left, &right) {
        if b.is_zero() {
            return Err(RuntimeError::new("modulo by zero"));
        }
        let (_, r) = div_floor_big(&a, &b);
        return Ok(crate::value::bigint_value(r));
    }
    let (a, b) = numeric_pair(left, right, "modulo")?;
    if b == 0.0 {
        return Err(RuntimeError::new("modulo by zero"));
    }
    Ok(Value::Float(a - (a / b).floor() * b))
}

/// Fast floor division/remainder for small integers. i128 also covers the
/// overflowing `i64::MIN / -1` case, which then promotes normally.
fn div_floor_i128(a: i64, b: i64) -> (i128, i128) {
    let a = a as i128;
    let b = b as i128;
    let mut q = a / b;
    let mut r = a % b;
    if r != 0 && ((r < 0) != (b < 0)) {
        q -= 1;
        r += b;
    }
    (q, r)
}

/// Euclidean floor division for arbitrary-precision integers: the remainder
/// keeps the sign of the divisor, matching the existing `i64` semantics.
fn div_floor_big(a: &BigInt, b: &BigInt) -> (BigInt, BigInt) {
    let mut q = a / b;
    let mut r = a % b;
    if !r.is_zero() && (r.is_negative() != b.is_negative()) {
        q -= 1;
        r += b;
    }
    (q, r)
}

fn pow_values(left: Value, right: Value) -> VResult<Value> {
    if let Some((a, b)) = int_operands(&left, &right) {
        if b.is_negative() {
            let base = a
                .to_f64()
                .ok_or_else(|| RuntimeError::new("base is too large for a float exponent"))?;
            let exp = b
                .to_f64()
                .ok_or_else(|| RuntimeError::new("exponent is too large"))?;
            let result = base.powf(exp);
            return if result.is_nan() {
                Err(RuntimeError::new("exponentiation produced NaN"))
            } else {
                Ok(Value::Float(result))
            };
        }
        let exp = b
            .to_u32()
            .filter(|exp| *exp <= 1_000_000)
            .ok_or_else(|| RuntimeError::new("exponent is too large"))?;
        if a.bits().saturating_mul(exp as u64) > crate::value::MAX_BIGINT_BITS {
            return Err(RuntimeError::new("exponentiation result is too large"));
        }
        return check_bigint(a.pow(exp));
    }
    let (a, b) = numeric_pair(left, right, "exponentiation")?;
    let result = a.powf(b);
    if result.is_nan() {
        Err(RuntimeError::new("exponentiation produced NaN"))
    } else {
        Ok(Value::Float(result))
    }
}

fn compare_test(left: Value, right: Value, test: impl FnOnce(Ordering) -> bool) -> VResult<Value> {
    match left.compare(&right) {
        Ok(ordering) => Ok(Value::Bool(test(ordering))),
        Err(message) => Err(RuntimeError::new(message)),
    }
}

fn make_range(start: Value, end: Value, inclusive: bool) -> VResult<Value> {
    if !start.is_integer() || !end.is_integer() {
        return Err(RuntimeError::new("range bounds must be integers"));
    }
    let (Some(start), Some(end)) = (start.as_int(), end.as_int()) else {
        return Err(RuntimeError::new(
            "range bounds must fit in a 64-bit integer",
        ));
    };
    RangeValue::new(start, end, inclusive, 1)
        .map(Value::range)
        .map_err(RuntimeError::new)
}

fn contains_value(container: Value, needle: Value) -> VResult<Value> {
    match &container {
        Value::List(items) => Ok(Value::Bool(
            items.borrow().iter().any(|item| item.equals(&needle)),
        )),
        Value::Map(map) => {
            let key = needle
                .as_text()
                .ok_or_else(|| RuntimeError::new("map membership tests need a text key"))?;
            Ok(Value::Bool(map.borrow().contains_key(key)))
        }
        Value::Text(text) => {
            let needle = needle
                .as_text()
                .ok_or_else(|| RuntimeError::new("text membership tests need text on the left"))?;
            Ok(Value::Bool(text.contains(needle)))
        }
        Value::Bytes(data) => match &needle {
            Value::BigInt(_) => Ok(Value::Bool(false)),
            Value::Int(byte) => Ok(Value::Bool(
                (0..=255).contains(byte) && data.contains(&(*byte as u8)),
            )),
            Value::Bytes(needle) => Ok(Value::Bool(
                needle.is_empty()
                    || data
                        .windows(needle.len())
                        .any(|window| window == needle.as_ref()),
            )),
            other => Err(RuntimeError::new(format!(
                "bytes membership tests need an integer or bytes, not {}",
                other.type_name()
            ))),
        },
        Value::Range(range) => {
            if matches!(needle, Value::BigInt(_)) {
                return Ok(Value::Bool(false));
            }
            let n = needle
                .as_int()
                .ok_or_else(|| RuntimeError::new("range membership tests need an integer"))?;
            let n = n as i128;
            let start = range.start as i128;
            let end = range.end as i128;
            let step = range.step as i128;
            let in_bounds = if step > 0 {
                n >= start && if range.inclusive { n <= end } else { n < end }
            } else {
                n <= start && if range.inclusive { n >= end } else { n > end }
            };
            let aligned = if step > 0 {
                (n - start) % step == 0
            } else {
                (start - n) % (-step) == 0
            };
            Ok(Value::Bool(in_bounds && aligned))
        }
        other => Err(RuntimeError::new(format!(
            "{} does not support membership tests",
            other.type_name()
        ))),
    }
}

fn unary_value(op: UnCode, value: Value) -> VResult<Value> {
    match op {
        UnCode::Neg => match value {
            Value::Int(n) => match n.checked_neg() {
                Some(value) => Ok(Value::Int(value)),
                None => Ok(crate::value::bigint_value(-BigInt::from(n))),
            },
            Value::BigInt(n) => Ok(crate::value::bigint_value(-n.as_ref())),
            Value::Float(f) => Ok(Value::Float(-f)),
            other => Err(RuntimeError::new(format!(
                "cannot negate {}",
                other.type_name()
            ))),
        },
        UnCode::Not => Ok(Value::Bool(!value.truthy())),
        UnCode::BitNot => match value {
            Value::Int(n) => Ok(Value::Int(!n)),
            Value::BigInt(n) => Ok(crate::value::bigint_value(!n.as_ref())),
            other => Err(RuntimeError::new(format!(
                "cannot apply `~` to {}",
                other.type_name()
            ))),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bytecode::FunctionProto;
    use crate::diag::Pos;

    fn closure(name: &str, env: &EnvRef) -> Value {
        let proto = Rc::new(FunctionProto {
            name: name.to_string(),
            params: Vec::new(),
            required: 0,
            variadic: false,
            code: Vec::new(),
            has_closures: false,
            pos: Pos::new(0, 1),
        });
        Value::Closure(Rc::new(Closure {
            proto,
            env: env.clone(),
            protos: Rc::new(Vec::new()),
        }))
    }

    #[test]
    fn step_limit_stops_runaway_loops() {
        let loaded = crate::loader::load_source(
            "<test>",
            "while true do\n    x := 1\nend\n",
            std::path::Path::new("."),
        )
        .unwrap_or_else(|failure| panic!("source compiles: {}", failure.render()));
        let image =
            crate::compiler::compile_program(&loaded.program, loaded.sources, false).unwrap();
        let mut vm = Vm::new();
        vm.set_step_limit(Some(100));
        let error = vm.run_image(image).expect_err("loop must be stopped");
        assert!(error.message.contains("step limit"));
    }

    #[test]
    fn collects_temporary_self_capturing_closures() {
        let mut vm = Vm::new();
        let env = Env::new(Some(vm.root.clone()));
        env.borrow_mut().captured = true;
        vm.register_env(&env);
        Env::define(&env, "f", closure("f", &env));

        let weak = Rc::downgrade(&env);
        drop(env);
        vm.collect_env_cycles(&[]);

        assert!(
            weak.upgrade().is_none(),
            "temporary self-capturing scope was retained"
        );
    }

    #[test]
    fn keeps_reachable_self_capturing_closures() {
        let mut vm = Vm::new();
        let env = Env::new(Some(vm.root.clone()));
        env.borrow_mut().captured = true;
        vm.register_env(&env);
        Env::define(&env, "f", closure("f", &env));
        Env::define(&vm.root, "keep", Value::list(vec![closure("f", &env)]));

        vm.collect_env_cycles(&[]);

        assert_eq!(env.borrow().vars.len(), 1);
        assert!(env.borrow().parent.is_some());
    }

    #[test]
    fn collects_unreachable_mutual_closure_cycles() {
        let mut vm = Vm::new();
        let env = Env::new(Some(vm.root.clone()));
        env.borrow_mut().captured = true;
        vm.register_env(&env);
        let a = closure("a", &env);
        let b = closure("b", &env);
        Env::define(&env, "a", a.clone());
        Env::define(&env, "b", b.clone());
        Env::define(&vm.root, "keep", a.clone());

        // While the root holds one closure, the whole cycle stays alive.
        vm.collect_env_cycles(&[]);
        assert_eq!(env.borrow().vars.len(), 2);

        vm.root.borrow_mut().vars.remove("keep");
        drop(a);
        drop(b);
        let weak = Rc::downgrade(&env);
        drop(env);

        // No root reaches the pair anymore: the collector must break it.
        vm.collect_env_cycles(&[]);
        assert!(
            weak.upgrade().is_none(),
            "mutual closure cycle was retained"
        );
    }
}
