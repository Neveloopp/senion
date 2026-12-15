use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::diag::{RuntimeError, VResult};
use crate::value::{IterState, Map, Value};
use crate::vm::Vm;

pub type Native = fn(&mut Vm, &[Value]) -> VResult<Value>;

pub fn native(name: &'static str, func: Native) -> Value {
    Value::native(name, func)
}

pub fn namespace(entries: &[(&'static str, Native)]) -> Value {
    let mut map = BTreeMap::new();
    for (name, func) in entries {
        map.insert((*name).to_string(), native(name, *func));
    }
    Value::map(map)
}

pub fn arity(args: &[Value], min: usize, max: usize, name: &str) -> VResult<()> {
    if args.len() < min || args.len() > max {
        let expected = if min == max {
            min.to_string()
        } else {
            format!("{min} to {max}")
        };
        return Err(RuntimeError::new(format!(
            "{name} expects {expected} argument(s), got {}",
            args.len()
        )));
    }
    Ok(())
}

pub fn bytes_arg<'a>(args: &'a [Value], index: usize, name: &str) -> VResult<&'a [u8]> {
    args.get(index).and_then(Value::as_bytes).ok_or_else(|| {
        RuntimeError::new(format!(
            "{name}: argument {} must be bytes, got {}",
            index + 1,
            args.get(index).map(Value::type_name).unwrap_or("nothing")
        ))
    })
}

pub fn text_arg(args: &[Value], index: usize, name: &str) -> VResult<String> {
    args.get(index)
        .and_then(Value::as_text)
        .map(|s| s.to_string())
        .ok_or_else(|| {
            RuntimeError::new(format!(
                "{name}: argument {} must be text, got {}",
                index + 1,
                args.get(index).map(Value::type_name).unwrap_or("nothing")
            ))
        })
}

pub fn optional_text(args: &[Value], index: usize) -> Option<String> {
    args.get(index)
        .and_then(Value::as_text)
        .map(|s| s.to_string())
}

pub fn int_arg(args: &[Value], index: usize, name: &str) -> VResult<i64> {
    args.get(index).and_then(Value::as_int).ok_or_else(|| {
        RuntimeError::new(format!("{name}: argument {} must be an integer", index + 1))
    })
}

pub fn optional_int(args: &[Value], index: usize) -> Option<i64> {
    args.get(index).and_then(Value::as_int)
}

pub fn number_arg(args: &[Value], index: usize, name: &str) -> VResult<f64> {
    args.get(index).and_then(Value::as_f64).ok_or_else(|| {
        RuntimeError::new(format!("{name}: argument {} must be a number", index + 1))
    })
}

pub fn list_arg(args: &[Value], index: usize, name: &str) -> VResult<Rc<RefCell<Vec<Value>>>> {
    match args.get(index) {
        Some(Value::List(items)) => Ok(items.clone()),
        _ => Err(RuntimeError::new(format!(
            "{name}: argument {} must be a list",
            index + 1
        ))),
    }
}

pub fn map_arg(args: &[Value], index: usize, name: &str) -> VResult<Rc<RefCell<Map>>> {
    match args.get(index) {
        Some(Value::Map(map)) => Ok(map.clone()),
        _ => Err(RuntimeError::new(format!(
            "{name}: argument {} must be a map",
            index + 1
        ))),
    }
}

pub fn function_arg(args: &[Value], index: usize, name: &str) -> VResult<Value> {
    match args.get(index) {
        Some(value @ (Value::Closure(_) | Value::Native(_) | Value::NativeClosure(_))) => {
            Ok(value.clone())
        }
        _ => Err(RuntimeError::new(format!(
            "{name}: argument {} must be a function",
            index + 1
        ))),
    }
}

pub fn iter_values(value: &Value) -> VResult<Vec<Value>> {
    let iterator = IterState::new(value).map_err(RuntimeError::new)?;
    let mut values = Vec::new();
    for value in iterator {
        values.push(value);
    }
    Ok(values)
}

pub fn call_fn(vm: &mut Vm, function: &Value, args: Vec<Value>) -> VResult<Value> {
    vm.call_value(function.clone(), args)
}

/// Call a callback with `(item)` or `(item, index)` depending on its declared
/// arity. This makes `map(xs, (x, i) -> ...)` work without a separate API.
pub fn call_indexed(vm: &mut Vm, function: &Value, item: Value, index: usize) -> VResult<Value> {
    let wants_index = match function {
        Value::Closure(closure) => closure.proto.required >= 2,
        _ => false,
    };
    if wants_index {
        call_fn(vm, function, vec![item, Value::Int(index as i64)])
    } else {
        call_fn(vm, function, vec![item])
    }
}
