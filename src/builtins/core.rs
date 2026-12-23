use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};

use num_traits::ToPrimitive;

use crate::diag::{RuntimeError, VResult};
use crate::value::{RangeValue, Value};
use crate::vm::Vm;

use super::helpers::{arity, native, optional_text, text_arg};
use super::Globals;

pub fn install(env: &mut Globals) {
    let globals: &[(&'static str, super::Native)] = &[
        ("echo", b_echo),
        ("print", b_print),
        ("show", b_show),
        ("inspect", b_inspect),
        ("type_of", b_type_of),
        ("typeof", b_type_of),
        ("str", b_str),
        ("int", b_int),
        ("float", b_float),
        ("bool", b_bool),
        ("bytes", b_bytes),
        ("len", b_len),
        ("range", b_range),
        ("args", b_args),
        ("env", b_env),
        ("cwd", b_cwd),
        ("exit", b_exit),
        ("assert", b_assert),
        ("panic", b_panic),
        ("attempt", b_attempt),
        ("input", b_input),
        ("sleep", b_sleep),
        ("test", b_test),
        ("now_ms", b_now_ms),
    ];
    for (name, func) in globals {
        env.insert((*name).to_string(), native(name, *func));
    }
}

fn b_echo(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    let text = args.iter().map(Value::show).collect::<Vec<_>>().join(" ");
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{text}");
    Ok(Value::Nil)
}

fn b_print(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    let text = args.iter().map(Value::show).collect::<Vec<_>>().join(" ");
    let mut out = io::stdout().lock();
    let _ = write!(out, "{text}");
    let _ = out.flush();
    Ok(Value::Nil)
}

fn b_show(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "show")?;
    Ok(Value::text(args[0].show()))
}

fn b_inspect(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "inspect")?;
    Ok(Value::text(args[0].inspect()))
}

fn b_type_of(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "type_of")?;
    Ok(Value::text(args[0].type_name()))
}

fn b_str(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "str")?;
    Ok(Value::text(args[0].to_text()))
}

fn b_int(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "int")?;
    let value = match &args[0] {
        Value::Int(n) => Value::Int(*n),
        Value::BigInt(n) => Value::BigInt(n.clone()),
        Value::Float(f) => {
            if !f.is_finite() {
                return Err(RuntimeError::new("int: cannot convert NaN or infinity"));
            }
            let truncated = f.trunc();
            if truncated < i64::MIN as f64 || truncated > i64::MAX as f64 {
                return Err(RuntimeError::new("int: number is out of range"));
            }
            Value::Int(truncated as i64)
        }
        Value::Bool(b) => Value::Int(*b as i64),
        Value::Text(text) => {
            let trimmed = text.trim().replace('_', "");
            if trimmed.len() > 10_000 {
                return Err(RuntimeError::new("int: text is too long"));
            }
            match trimmed.parse::<i64>() {
                Ok(value) => Value::Int(value),
                Err(_) => match trimmed.parse::<num_bigint::BigInt>() {
                    Ok(value) => crate::value::bigint_value(value),
                    Err(_) => {
                        return Err(RuntimeError::new(format!(
                            "int: cannot parse {:?} as an integer",
                            text
                        )))
                    }
                },
            }
        }
        other => {
            return Err(RuntimeError::new(format!(
                "int: cannot convert {} to an integer",
                other.type_name()
            )))
        }
    };
    Ok(value)
}

fn b_float(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "float")?;
    let value = match &args[0] {
        Value::Int(n) => *n as f64,
        Value::BigInt(n) => n
            .to_f64()
            .ok_or_else(|| RuntimeError::new("float: number is too large"))?,
        Value::Float(f) => *f,
        Value::Bool(b) => *b as i64 as f64,
        Value::Text(text) => text.trim().replace('_', "").parse::<f64>().map_err(|_| {
            RuntimeError::new(format!("float: cannot parse {:?} as a number", text))
        })?,
        other => {
            return Err(RuntimeError::new(format!(
                "float: cannot convert {} to a number",
                other.type_name()
            )))
        }
    };
    Ok(Value::Float(value))
}

fn b_bool(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "bool")?;
    Ok(Value::Bool(args[0].truthy()))
}

fn b_bytes(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 1, "bytes")?;
    let Some(value) = args.first() else {
        return Ok(Value::bytes(Vec::new()));
    };
    match value {
        Value::Bytes(data) => Ok(Value::Bytes(data.clone())),
        Value::Text(text) => Ok(Value::bytes(text.as_bytes().to_vec())),
        Value::List(items) => {
            let items = items.borrow();
            let mut out = Vec::with_capacity(items.len());
            for item in items.iter() {
                let byte = item.as_int().ok_or_else(|| {
                    RuntimeError::new("bytes: every list item must be an integer")
                })?;
                if !(0..=255).contains(&byte) {
                    return Err(RuntimeError::new(
                        "bytes: every list item must be between 0 and 255",
                    ));
                }
                out.push(byte as u8);
            }
            Ok(Value::bytes(out))
        }
        other => Err(RuntimeError::new(format!(
            "bytes: cannot convert {} to bytes",
            other.type_name()
        ))),
    }
}

fn b_len(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "len")?;
    let len = match &args[0] {
        Value::Text(text) => text.chars().count(),
        Value::Bytes(data) => data.len(),
        Value::List(items) => items.borrow().len(),
        Value::Map(map) => map.borrow().len(),
        Value::Range(range) => range.len(),
        other => {
            return Err(RuntimeError::new(format!(
                "len: {} has no length",
                other.type_name()
            )))
        }
    };
    Ok(Value::Int(len as i64))
}

fn b_range(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 3, "range")?;
    let values: Vec<i64> = args
        .iter()
        .map(|v| {
            v.as_int()
                .ok_or_else(|| RuntimeError::new("range: bounds and step must be integers"))
        })
        .collect::<VResult<_>>()?;
    let (start, end, step) = match values.as_slice() {
        [end] => (0, *end, 1),
        [start, end] => (*start, *end, 1),
        [start, end, step] => (*start, *end, *step),
        _ => unreachable!(),
    };
    RangeValue::new(start, end, false, step)
        .map(Value::range)
        .map_err(RuntimeError::new)
}

fn b_args(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "args")?;
    Ok(Value::list(
        vm.args.iter().cloned().map(Value::text).collect(),
    ))
}

fn b_env(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "env")?;
    let name = text_arg(args, 0, "env")?;
    match std::env::var(&name) {
        Ok(value) => Ok(Value::text(value)),
        Err(_) => Ok(args.get(1).cloned().unwrap_or(Value::Nil)),
    }
}

fn b_cwd(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "cwd")?;
    std::env::current_dir()
        .map(|path| Value::text(path.to_string_lossy().into_owned()))
        .map_err(|e| RuntimeError::new(format!("cwd: {e}")))
}

fn b_exit(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 1, "exit")?;
    let code = args.first().and_then(Value::as_int).unwrap_or(0) as i32;
    let _ = io::stdout().flush();
    let _ = io::stderr().flush();
    std::process::exit(code);
}

fn b_assert(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "assert")?;
    if args[0].truthy() {
        return Ok(Value::Nil);
    }
    let message = args
        .get(1)
        .map(Value::to_text)
        .unwrap_or_else(|| "assertion failed".into());
    Err(RuntimeError::new(message))
}

fn b_panic(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "panic")?;
    Err(RuntimeError::new(args[0].to_text()))
}

fn b_attempt(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "attempt")?;
    let function = if matches!(
        args[0],
        Value::Closure(_) | Value::Native(_) | Value::NativeClosure(_)
    ) {
        args[0].clone()
    } else {
        return Err(RuntimeError::new(
            "attempt expects a zero-argument function",
        ));
    };
    let mut map = BTreeMap::new();
    match vm.call_value(function, Vec::new()) {
        Ok(value) => {
            map.insert("ok".into(), Value::Bool(true));
            map.insert("value".into(), value);
        }
        Err(error) => {
            map.insert("ok".into(), Value::Bool(false));
            map.insert("error".into(), Value::text(error.message.clone()));
            map.insert("error_info".into(), error_value(vm, &error));
        }
    }
    Ok(Value::map(map))
}

/// Structured form of a runtime error for `attempt` and `error_info`.
fn error_value(vm: &Vm, error: &RuntimeError) -> Value {
    let mut info = BTreeMap::new();
    info.insert("kind".into(), Value::text("runtime"));
    info.insert("message".into(), Value::text(error.message.clone()));
    if let Some(pos) = error.pos {
        info.insert(
            "file".into(),
            Value::text(
                vm.sources
                    .file(pos)
                    .map(|file| file.name.clone())
                    .unwrap_or_default(),
            ),
        );
        info.insert("line".into(), Value::Int(pos.line as i64));
    }
    let mut trace = Vec::with_capacity(error.frames.len());
    for frame in &error.frames {
        let mut entry = BTreeMap::new();
        entry.insert("function".into(), Value::text(frame.function.clone()));
        if let Some(pos) = frame.pos {
            if let Some(file) = vm.sources.file(pos) {
                entry.insert("file".into(), Value::text(file.name.clone()));
            }
            entry.insert("line".into(), Value::Int(pos.line as i64));
        }
        trace.push(Value::map(entry));
    }
    info.insert("trace".into(), Value::list(trace));
    Value::map(info)
}

fn b_input(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 1, "input")?;
    if let Some(prompt) = optional_text(args, 0) {
        let mut out = io::stdout().lock();
        let _ = write!(out, "{prompt}");
        let _ = out.flush();
    }
    let mut line = String::new();
    let read = io::stdin().lock().read_line(&mut line);
    match read {
        Ok(0) => Ok(Value::Nil),
        Ok(_) => {
            while line.ends_with('\n') || line.ends_with('\r') {
                line.pop();
            }
            Ok(Value::text(line))
        }
        Err(error) => Err(RuntimeError::new(format!("input: {error}"))),
    }
}

fn b_sleep(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "sleep")?;
    let millis = args[0]
        .as_int()
        .ok_or_else(|| RuntimeError::new("sleep expects milliseconds as an integer"))?;
    if millis < 0 {
        return Err(RuntimeError::new("sleep expects a non-negative duration"));
    }
    std::thread::sleep(std::time::Duration::from_millis(millis as u64));
    Ok(Value::Nil)
}

fn b_test(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "test")?;
    let name = text_arg(args, 0, "test")?;
    let function = if matches!(
        args[1],
        Value::Closure(_) | Value::Native(_) | Value::NativeClosure(_)
    ) {
        args[1].clone()
    } else {
        return Err(RuntimeError::new(
            "test expects a function as its second argument",
        ));
    };
    let result = vm.call_value(function, Vec::new());
    if vm.test_mode {
        match result {
            Ok(_) => {
                vm.tests.passed += 1;
                println!("  ok   {name}");
            }
            Err(error) => {
                vm.tests.failed += 1;
                println!("  FAIL {name}");
                println!(
                    "{}",
                    indent(
                        &error.render_styled(&vm.sources, crate::style::stdout_enabled()),
                        "       "
                    )
                );
                vm.tests.failures.push((name, error.into_message()));
            }
        }
        Ok(Value::Nil)
    } else {
        result?;
        Ok(Value::Nil)
    }
}

fn indent(text: &str, prefix: &str) -> String {
    text.lines()
        .map(|line| format!("{prefix}{line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn b_now_ms(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "now_ms")?;
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    Ok(Value::Int(millis))
}
