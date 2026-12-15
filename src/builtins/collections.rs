//! Collection helpers (`lists` namespace and convenient globals).
//!
//! All functions accept any iterable where that makes sense, so ranges, maps,
//! and text can be used without an explicit conversion.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use num_traits::ToPrimitive;

use crate::diag::{RuntimeError, VResult};
use crate::value::{Map, Value};
use crate::vm::Vm;

use super::helpers::{
    arity, call_fn, call_indexed, function_arg, iter_values, map_arg, namespace, native,
    optional_int, text_arg,
};
use super::Globals;

pub fn install(env: &mut Globals) {
    let lists = namespace(&[
        ("map", b_map),
        ("filter", b_filter),
        ("reject", b_reject),
        ("each", b_each),
        ("reduce", b_reduce),
        ("fold", b_reduce),
        ("find", b_find),
        ("find_index", b_find_index),
        ("any", b_any),
        ("all", b_all),
        ("count", b_count),
        ("sum", b_sum),
        ("min", b_min),
        ("max", b_max),
        ("sort", b_sort),
        ("sort_by", b_sort_by),
        ("reverse", b_reverse),
        ("take", b_take),
        ("drop", b_drop),
        ("take_while", b_take_while),
        ("drop_while", b_drop_while),
        ("zip", b_zip),
        ("enumerate", b_enumerate),
        ("flatten", b_flatten),
        ("flat_map", b_flat_map),
        ("unique", b_unique),
        ("group_by", b_group_by),
        ("chunk", b_chunk),
        ("partition", b_partition),
        ("first", b_first),
        ("last", b_last),
        ("push", b_push),
        ("pop", b_pop),
        ("shift", b_shift),
        ("unshift", b_unshift),
        ("contains", b_contains),
        ("to_map", b_to_map),
        ("from_pairs", b_to_map),
        ("keys", b_keys),
        ("values", b_values),
        ("items", b_items),
        ("entries", b_items),
        ("get", b_get),
        ("set", b_set),
        ("has", b_has),
        ("delete", b_delete),
        ("merge", b_merge),
        ("pick", b_pick),
        ("omit", b_omit),
    ]);
    let dicts = namespace(&[
        ("keys", b_keys),
        ("values", b_values),
        ("items", b_items),
        ("entries", b_items),
        ("get", b_get),
        ("set", b_set),
        ("has", b_has),
        ("delete", b_delete),
        ("merge", b_merge),
        ("pick", b_pick),
        ("omit", b_omit),
        ("from_pairs", b_to_map),
        ("to_pairs", b_items),
    ]);
    let globals: &[(&'static str, super::Native)] = &[
        ("map", b_map),
        ("filter", b_filter),
        ("reject", b_reject),
        ("each", b_each),
        ("reduce", b_reduce),
        ("find", b_find),
        ("find_index", b_find_index),
        ("any", b_any),
        ("all", b_all),
        ("count", b_count),
        ("sum", b_sum),
        ("min", b_min),
        ("max", b_max),
        ("take_while", b_take_while),
        ("drop_while", b_drop_while),
        ("sort", b_sort),
        ("sort_by", b_sort_by),
        ("reverse", b_reverse),
        ("take", b_take),
        ("drop", b_drop),
        ("zip", b_zip),
        ("enumerate", b_enumerate),
        ("flatten", b_flatten),
        ("flat_map", b_flat_map),
        ("unique", b_unique),
        ("group_by", b_group_by),
        ("chunk", b_chunk),
        ("partition", b_partition),
        ("first", b_first),
        ("last", b_last),
        ("push", b_push),
        ("pop", b_pop),
        ("shift", b_shift),
        ("unshift", b_unshift),
        ("keys", b_keys),
        ("values", b_values),
        ("items", b_items),
        ("get", b_get),
        ("set", b_set),
        ("has", b_has),
        ("delete", b_delete),
        ("merge", b_merge),
        ("pick", b_pick),
        ("omit", b_omit),
    ];
    env.insert("lists".to_string(), lists);
    env.insert("dicts".to_string(), dicts);
    for (name, func) in globals {
        env.insert((*name).to_string(), native(name, *func));
    }
}

fn items_arg(args: &[Value], index: usize, name: &str) -> VResult<Vec<Value>> {
    let value = args
        .get(index)
        .ok_or_else(|| RuntimeError::new(format!("{name}: missing argument {}", index + 1)))?;
    iter_values(value).map_err(|error| RuntimeError::new(format!("{name}: {}", error.message)))
}

fn callback_arg(args: &[Value], index: usize, name: &str) -> VResult<Value> {
    function_arg(args, index, name)
}

fn compare_values(a: &Value, b: &Value) -> VResult<Ordering> {
    a.compare(b).map_err(RuntimeError::new)
}

fn sorted(mut values: Vec<Value>) -> VResult<Vec<Value>> {
    let mut error: Option<String> = None;
    values.sort_by(|a, b| match a.compare(b) {
        Ok(ordering) => ordering,
        Err(message) => {
            if error.is_none() {
                error = Some(message);
            }
            Ordering::Equal
        }
    });
    match error {
        Some(message) => Err(RuntimeError::new(message)),
        None => Ok(values),
    }
}

fn callback_arity(function: &Value) -> usize {
    match function {
        Value::Closure(closure) => closure.proto.required,
        _ => 1,
    }
}

// ---------------------------------------------------------------------------
// Transformation
// ---------------------------------------------------------------------------

fn b_map(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "lists.map")?;
    let items = items_arg(args, 0, "lists.map")?;
    let function = callback_arg(args, 1, "lists.map")?;
    let mut out = Vec::with_capacity(items.len());
    for (i, item) in items.into_iter().enumerate() {
        out.push(call_indexed(vm, &function, item, i)?);
    }
    Ok(Value::list(out))
}

fn b_filter(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "lists.filter")?;
    let items = items_arg(args, 0, "lists.filter")?;
    let function = callback_arg(args, 1, "lists.filter")?;
    let mut out = Vec::new();
    for (i, item) in items.into_iter().enumerate() {
        if call_indexed(vm, &function, item.clone(), i)?.truthy() {
            out.push(item);
        }
    }
    Ok(Value::list(out))
}

fn b_reject(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "lists.reject")?;
    let items = items_arg(args, 0, "lists.reject")?;
    let function = callback_arg(args, 1, "lists.reject")?;
    let mut out = Vec::new();
    for (i, item) in items.into_iter().enumerate() {
        if !call_indexed(vm, &function, item.clone(), i)?.truthy() {
            out.push(item);
        }
    }
    Ok(Value::list(out))
}

fn b_each(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "lists.each")?;
    let original = args[0].clone();
    let items = items_arg(args, 0, "lists.each")?;
    let function = callback_arg(args, 1, "lists.each")?;
    for (i, item) in items.into_iter().enumerate() {
        call_indexed(vm, &function, item, i)?;
    }
    Ok(original)
}

fn b_reduce(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "lists.reduce")?;
    let items = items_arg(args, 0, "lists.reduce")?;
    let (mut acc, function, remaining, start) = if args.len() == 2 {
        let function = callback_arg(args, 1, "lists.reduce")?;
        let mut iter = items.into_iter();
        let first = iter.next().ok_or_else(|| {
            RuntimeError::new(
                "lists.reduce: cannot reduce an empty collection without an initial value",
            )
        })?;
        (first, function, iter.collect::<Vec<_>>(), 1usize)
    } else {
        let function = callback_arg(args, 2, "lists.reduce")?;
        (args[1].clone(), function, items, 0usize)
    };
    let wants_index = callback_arity(&function) >= 3;
    for (i, item) in remaining.into_iter().enumerate() {
        let index = start + i;
        let result = if wants_index {
            call_fn(vm, &function, vec![acc, item, Value::Int(index as i64)])?
        } else {
            call_fn(vm, &function, vec![acc, item])?
        };
        acc = result;
    }
    Ok(acc)
}

fn b_find(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "lists.find")?;
    let items = items_arg(args, 0, "lists.find")?;
    let function = callback_arg(args, 1, "lists.find")?;
    for (i, item) in items.into_iter().enumerate() {
        if call_indexed(vm, &function, item.clone(), i)?.truthy() {
            return Ok(item);
        }
    }
    Ok(Value::Nil)
}

fn b_find_index(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "lists.find_index")?;
    let items = items_arg(args, 0, "lists.find_index")?;
    let function = callback_arg(args, 1, "lists.find_index")?;
    for (i, item) in items.into_iter().enumerate() {
        if call_indexed(vm, &function, item, i)?.truthy() {
            return Ok(Value::Int(i as i64));
        }
    }
    Ok(Value::Int(-1))
}

fn b_any(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "lists.any")?;
    let items = items_arg(args, 0, "lists.any")?;
    let function = args.get(1).cloned();
    for (i, item) in items.into_iter().enumerate() {
        let passed = match &function {
            Some(function) => call_indexed(vm, function, item, i)?.truthy(),
            None => item.truthy(),
        };
        if passed {
            return Ok(Value::Bool(true));
        }
    }
    Ok(Value::Bool(false))
}

fn b_all(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "lists.all")?;
    let items = items_arg(args, 0, "lists.all")?;
    let function = args.get(1).cloned();
    for (i, item) in items.into_iter().enumerate() {
        let passed = match &function {
            Some(function) => call_indexed(vm, function, item, i)?.truthy(),
            None => item.truthy(),
        };
        if !passed {
            return Ok(Value::Bool(false));
        }
    }
    Ok(Value::Bool(true))
}

fn b_count(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "lists.count")?;
    let items = items_arg(args, 0, "lists.count")?;
    let count = match args.get(1) {
        None => items.len(),
        Some(needle @ (Value::Closure(_) | Value::Native(_) | Value::NativeClosure(_))) => {
            let mut count = 0usize;
            for (i, item) in items.into_iter().enumerate() {
                if call_indexed(vm, needle, item, i)?.truthy() {
                    count += 1;
                }
            }
            count
        }
        Some(needle) => items.iter().filter(|item| item.equals(needle)).count(),
    };
    Ok(Value::Int(count as i64))
}

fn b_sum(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "lists.sum")?;
    let items = items_arg(args, 0, "lists.sum")?;
    let mut int_sum: i128 = 0;
    let mut float_sum = 0.0f64;
    let mut is_float = false;
    let mut big_sum: Option<num_bigint::BigInt> = None;
    for item in items {
        match item {
            Value::Int(n) => {
                if is_float {
                    float_sum += n as f64;
                } else if let Some(sum) = &mut big_sum {
                    *sum += num_bigint::BigInt::from(n);
                } else {
                    int_sum += n as i128;
                }
            }
            Value::BigInt(n) => {
                if is_float {
                    float_sum += n
                        .to_f64()
                        .ok_or_else(|| RuntimeError::new("lists.sum: number is too large"))?;
                } else {
                    let sum = big_sum.get_or_insert_with(|| num_bigint::BigInt::from(int_sum));
                    *sum += n.as_ref();
                }
            }
            Value::Float(f) => {
                if !is_float {
                    float_sum = match &big_sum {
                        Some(sum) => sum
                            .to_f64()
                            .ok_or_else(|| RuntimeError::new("lists.sum: number is too large"))?,
                        None => int_sum as f64,
                    };
                    is_float = true;
                }
                float_sum += f;
            }
            other => {
                return Err(RuntimeError::new(format!(
                    "lists.sum: expected numbers, got {}",
                    other.type_name()
                )))
            }
        }
    }
    if is_float {
        Ok(Value::Float(float_sum))
    } else if let Some(sum) = big_sum {
        if !crate::value::bigint_within_limit(&sum) {
            return Err(RuntimeError::new("lists.sum: result is too large"));
        }
        Ok(crate::value::bigint_value(sum))
    } else {
        Ok(crate::value::bigint_value(num_bigint::BigInt::from(
            int_sum,
        )))
    }
}

fn gather_numbers_or_values(args: &[Value], name: &str) -> VResult<Vec<Value>> {
    if args.len() == 1 {
        let values = items_arg(args, 0, name)?;
        Ok(values)
    } else {
        Ok(args.to_vec())
    }
}

fn b_min(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, usize::MAX, "lists.min")?;
    let values = gather_numbers_or_values(args, "lists.min")?;
    let mut values = values.into_iter();
    let mut best = values
        .next()
        .ok_or_else(|| RuntimeError::new("lists.min: empty collection"))?;
    for value in values {
        if compare_values(&value, &best)? == Ordering::Less {
            best = value;
        }
    }
    Ok(best)
}

fn b_max(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, usize::MAX, "lists.max")?;
    let values = gather_numbers_or_values(args, "lists.max")?;
    let mut values = values.into_iter();
    let mut best = values
        .next()
        .ok_or_else(|| RuntimeError::new("lists.max: empty collection"))?;
    for value in values {
        if compare_values(&value, &best)? == Ordering::Greater {
            best = value;
        }
    }
    Ok(best)
}

fn b_sort(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "lists.sort")?;
    let values = items_arg(args, 0, "lists.sort")?;
    let mut values = sorted(values)?;
    if args.get(1).map(Value::truthy).unwrap_or(false) {
        values.reverse();
    }
    Ok(Value::list(values))
}

fn b_sort_by(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "lists.sort_by")?;
    let items = items_arg(args, 0, "lists.sort_by")?;
    let function = callback_arg(args, 1, "lists.sort_by")?;
    let descending = args.get(2).map(Value::truthy).unwrap_or(false);
    let mut pairs = Vec::with_capacity(items.len());
    for (i, item) in items.into_iter().enumerate() {
        let key = call_indexed(vm, &function, item.clone(), i)?;
        pairs.push((key, item));
    }
    let mut error: Option<String> = None;
    pairs.sort_by(|(a, _), (b, _)| match a.compare(b) {
        Ok(ordering) => ordering,
        Err(message) => {
            if error.is_none() {
                error = Some(message);
            }
            Ordering::Equal
        }
    });
    if let Some(message) = error {
        return Err(RuntimeError::new(message));
    }
    if descending {
        pairs.reverse();
    }
    Ok(Value::list(
        pairs.into_iter().map(|(_, item)| item).collect(),
    ))
}

fn b_reverse(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "lists.reverse")?;
    if let Value::Text(text) = &args[0] {
        return Ok(Value::text(text.chars().rev().collect::<String>()));
    }
    let mut values = items_arg(args, 0, "lists.reverse")?;
    values.reverse();
    Ok(Value::list(values))
}

fn b_take(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "lists.take")?;
    let mut values = items_arg(args, 0, "lists.take")?;
    let n = optional_int(args, 1)
        .ok_or_else(|| RuntimeError::new("lists.take: expected an integer"))?;
    if n < 0 {
        return Err(RuntimeError::new("lists.take: count must be non-negative"));
    }
    values.truncate(n as usize);
    Ok(Value::list(values))
}

fn b_drop(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "lists.drop")?;
    let values = items_arg(args, 0, "lists.drop")?;
    let n = optional_int(args, 1)
        .ok_or_else(|| RuntimeError::new("lists.drop: expected an integer"))?;
    if n < 0 {
        return Err(RuntimeError::new("lists.drop: count must be non-negative"));
    }
    Ok(Value::list(values.into_iter().skip(n as usize).collect()))
}

fn b_take_while(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "lists.take_while")?;
    let items = items_arg(args, 0, "lists.take_while")?;
    let function = callback_arg(args, 1, "lists.take_while")?;
    let mut out = Vec::new();
    for (i, item) in items.into_iter().enumerate() {
        if !call_indexed(vm, &function, item.clone(), i)?.truthy() {
            break;
        }
        out.push(item);
    }
    Ok(Value::list(out))
}

fn b_drop_while(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "lists.drop_while")?;
    let items = items_arg(args, 0, "lists.drop_while")?;
    let function = callback_arg(args, 1, "lists.drop_while")?;
    let mut dropping = true;
    let mut out = Vec::new();
    for (i, item) in items.into_iter().enumerate() {
        if dropping && call_indexed(vm, &function, item.clone(), i)?.truthy() {
            continue;
        }
        dropping = false;
        out.push(item);
    }
    Ok(Value::list(out))
}

fn b_zip(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "lists.zip")?;
    let left = items_arg(args, 0, "lists.zip")?;
    let right = items_arg(args, 1, "lists.zip")?;
    let function = args.get(2).cloned();
    let mut out = Vec::with_capacity(left.len().min(right.len()));
    for (i, (a, b)) in left.into_iter().zip(right).enumerate() {
        let pair = match &function {
            Some(function) => call_fn(vm, function, vec![a, b])?,
            None => Value::list(vec![a, b]),
        };
        let _ = i;
        out.push(pair);
    }
    Ok(Value::list(out))
}

fn b_enumerate(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "lists.enumerate")?;
    let items = items_arg(args, 0, "lists.enumerate")?;
    let start = optional_int(args, 1).unwrap_or(0);
    Ok(Value::list(
        items
            .into_iter()
            .enumerate()
            .map(|(i, item)| Value::list(vec![Value::Int(start + i as i64), item]))
            .collect(),
    ))
}

fn flatten_into(values: Vec<Value>, depth: usize, out: &mut Vec<Value>) {
    for value in values {
        match value {
            Value::List(items) if depth > 0 => {
                flatten_into(items.borrow().clone(), depth - 1, out);
            }
            other => out.push(other),
        }
    }
}

fn b_flatten(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "lists.flatten")?;
    let items = items_arg(args, 0, "lists.flatten")?;
    let depth = optional_int(args, 1).unwrap_or(1).max(0) as usize;
    let mut out = Vec::new();
    flatten_into(items, depth, &mut out);
    Ok(Value::list(out))
}

fn b_flat_map(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "lists.flat_map")?;
    let items = items_arg(args, 0, "lists.flat_map")?;
    let function = callback_arg(args, 1, "lists.flat_map")?;
    let mut out = Vec::new();
    for (i, item) in items.into_iter().enumerate() {
        let mapped = call_indexed(vm, &function, item, i)?;
        match mapped {
            Value::List(values) => out.extend(values.borrow().iter().cloned()),
            other => out.push(other),
        }
    }
    Ok(Value::list(out))
}

fn b_unique(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "lists.unique")?;
    let items = items_arg(args, 0, "lists.unique")?;
    let function = args.get(1).cloned();
    let mut keys: Vec<Value> = Vec::new();
    let mut out = Vec::new();
    for (i, item) in items.into_iter().enumerate() {
        let key = match &function {
            Some(function) => call_indexed(vm, function, item.clone(), i)?,
            None => item.clone(),
        };
        if !keys.iter().any(|seen| seen.equals(&key)) {
            keys.push(key);
            out.push(item);
        }
    }
    Ok(Value::list(out))
}

fn b_group_by(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "lists.group_by")?;
    let items = items_arg(args, 0, "lists.group_by")?;
    let function = callback_arg(args, 1, "lists.group_by")?;
    let mut groups: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for (i, item) in items.into_iter().enumerate() {
        let key = call_indexed(vm, &function, item.clone(), i)?.to_text();
        groups.entry(key).or_default().push(item);
    }
    Ok(Value::map(
        groups
            .into_iter()
            .map(|(key, values)| (key, Value::list(values)))
            .collect::<Map>(),
    ))
}

fn b_chunk(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "lists.chunk")?;
    let items = items_arg(args, 0, "lists.chunk")?;
    let size = optional_int(args, 1)
        .ok_or_else(|| RuntimeError::new("lists.chunk: expected an integer size"))?;
    if size <= 0 {
        return Err(RuntimeError::new(
            "lists.chunk: size must be greater than zero",
        ));
    }
    let size = size as usize;
    Ok(Value::list(
        items
            .chunks(size)
            .map(|chunk| Value::list(chunk.to_vec()))
            .collect(),
    ))
}

fn b_partition(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "lists.partition")?;
    let items = items_arg(args, 0, "lists.partition")?;
    let function = callback_arg(args, 1, "lists.partition")?;
    let mut yes = Vec::new();
    let mut no = Vec::new();
    for (i, item) in items.into_iter().enumerate() {
        if call_indexed(vm, &function, item.clone(), i)?.truthy() {
            yes.push(item);
        } else {
            no.push(item);
        }
    }
    Ok(Value::list(vec![Value::list(yes), Value::list(no)]))
}

fn b_first(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "lists.first")?;
    let mut values = items_arg(args, 0, "lists.first")?;
    match optional_int(args, 1) {
        Some(n) => {
            if n < 0 {
                return Err(RuntimeError::new("lists.first: count must be non-negative"));
            }
            values.truncate(n as usize);
            Ok(Value::list(values))
        }
        None => Ok(values.into_iter().next().unwrap_or(Value::Nil)),
    }
}

fn b_last(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "lists.last")?;
    let values = items_arg(args, 0, "lists.last")?;
    match optional_int(args, 1) {
        Some(n) => {
            if n < 0 {
                return Err(RuntimeError::new("lists.last: count must be non-negative"));
            }
            let skip = values.len().saturating_sub(n as usize);
            Ok(Value::list(values.into_iter().skip(skip).collect()))
        }
        None => Ok(values.into_iter().last().unwrap_or(Value::Nil)),
    }
}

// ---------------------------------------------------------------------------
// Mutation helpers
// ---------------------------------------------------------------------------

fn b_push(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, usize::MAX, "lists.push")?;
    let list = match &args[0] {
        Value::List(items) => items.clone(),
        _ => {
            return Err(RuntimeError::new(
                "lists.push: first argument must be a list",
            ))
        }
    };
    list.borrow_mut().extend(args[1..].iter().cloned());
    Ok(args[0].clone())
}

fn b_pop(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "lists.pop")?;
    let list = match &args[0] {
        Value::List(items) => items.clone(),
        _ => {
            return Err(RuntimeError::new(
                "lists.pop: first argument must be a list",
            ))
        }
    };
    let mut items = list.borrow_mut();
    if items.is_empty() {
        return Ok(Value::Nil);
    }
    let index = match optional_int(args, 1) {
        Some(index) => {
            let index = if index < 0 {
                items.len() as i64 + index
            } else {
                index
            };
            if index < 0 || index as usize >= items.len() {
                return Err(RuntimeError::new("lists.pop: index out of range"));
            }
            index as usize
        }
        None => items.len() - 1,
    };
    Ok(items.remove(index))
}

fn b_shift(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "lists.shift")?;
    match &args[0] {
        Value::List(items) => {
            let mut items = items.borrow_mut();
            if items.is_empty() {
                Ok(Value::Nil)
            } else {
                Ok(items.remove(0))
            }
        }
        _ => Err(RuntimeError::new("lists.shift: expected a list")),
    }
}

fn b_unshift(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, usize::MAX, "lists.unshift")?;
    let list = match &args[0] {
        Value::List(items) => items.clone(),
        _ => {
            return Err(RuntimeError::new(
                "lists.unshift: first argument must be a list",
            ))
        }
    };
    let mut items = list.borrow_mut();
    for (offset, value) in args[1..].iter().cloned().enumerate() {
        items.insert(offset, value);
    }
    Ok(args[0].clone())
}

fn b_contains(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "lists.contains")?;
    let contains = match &args[0] {
        Value::List(items) => items.borrow().iter().any(|item| item.equals(&args[1])),
        Value::Map(map) => args[1]
            .as_text()
            .map(|key| map.borrow().contains_key(key))
            .unwrap_or(false),
        Value::Text(text) => args[1]
            .as_text()
            .map(|needle| text.contains(needle))
            .unwrap_or(false),
        other => {
            return Err(RuntimeError::new(format!(
                "lists.contains: {} is not a collection",
                other.type_name()
            )))
        }
    };
    Ok(Value::Bool(contains))
}

fn b_to_map(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "lists.to_map")?;
    let items = items_arg(args, 0, "lists.to_map")?;
    let mut map = BTreeMap::new();
    for (i, item) in items.into_iter().enumerate() {
        match item {
            Value::List(pair) => {
                let pair = pair.borrow();
                if pair.len() != 2 {
                    return Err(RuntimeError::new(format!(
                        "lists.to_map: pair {} must have exactly two items",
                        i
                    )));
                }
                map.insert(pair[0].to_text(), pair[1].clone());
            }
            other => {
                return Err(RuntimeError::new(format!(
                    "lists.to_map: item {} is {}, expected a [key, value] pair",
                    i,
                    other.type_name()
                )))
            }
        }
    }
    Ok(Value::map(map))
}

fn b_keys(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "dicts.keys")?;
    let map = map_arg(args, 0, "dicts.keys")?;
    let keys: Vec<Value> = map.borrow().keys().cloned().map(Value::text).collect();
    Ok(Value::list(keys))
}

fn b_values(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "dicts.values")?;
    let map = map_arg(args, 0, "dicts.values")?;
    let values: Vec<Value> = map.borrow().values().cloned().collect();
    Ok(Value::list(values))
}

fn b_items(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "dicts.items")?;
    let map = map_arg(args, 0, "dicts.items")?;
    let items: Vec<Value> = map
        .borrow()
        .iter()
        .map(|(key, value)| Value::list(vec![Value::text(key.clone()), value.clone()]))
        .collect();
    Ok(Value::list(items))
}

fn b_get(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "get")?;
    let default = args.get(2).cloned().unwrap_or(Value::Nil);
    match &args[0] {
        Value::Map(map) => {
            let key = text_arg(args, 1, "get")?;
            Ok(map.borrow().get(&key).cloned().unwrap_or(default))
        }
        Value::List(items) => {
            let index = optional_int(args, 1)
                .ok_or_else(|| RuntimeError::new("get: list indexes must be integers"))?;
            let items = items.borrow();
            let index = if index < 0 {
                items.len() as i64 + index
            } else {
                index
            };
            if index < 0 || index as usize >= items.len() {
                Ok(default)
            } else {
                Ok(items[index as usize].clone())
            }
        }
        Value::Text(text) => {
            let index = optional_int(args, 1)
                .ok_or_else(|| RuntimeError::new("get: text indexes must be integers"))?;
            let chars: Vec<char> = text.chars().collect();
            let index = if index < 0 {
                chars.len() as i64 + index
            } else {
                index
            };
            if index < 0 || index as usize >= chars.len() {
                Ok(default)
            } else {
                Ok(Value::text(chars[index as usize].to_string()))
            }
        }
        other => Err(RuntimeError::new(format!(
            "get: cannot read from {}",
            other.type_name()
        ))),
    }
}

fn b_set(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 3, 3, "set")?;
    match &args[0] {
        Value::Map(map) => {
            let key = text_arg(args, 1, "set")?;
            map.borrow_mut().insert(key, args[2].clone());
        }
        Value::List(items) => {
            let index = optional_int(args, 1)
                .ok_or_else(|| RuntimeError::new("set: list indexes must be integers"))?;
            let mut items = items.borrow_mut();
            let index = if index < 0 {
                items.len() as i64 + index
            } else {
                index
            };
            if index < 0 || index as usize >= items.len() {
                return Err(RuntimeError::new("set: index out of range"));
            }
            items[index as usize] = args[2].clone();
        }
        other => {
            return Err(RuntimeError::new(format!(
                "set: cannot assign into {}",
                other.type_name()
            )))
        }
    }
    Ok(args[0].clone())
}

fn b_has(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "has")?;
    let has = match &args[0] {
        Value::Map(map) => args[1]
            .as_text()
            .map(|key| map.borrow().contains_key(key))
            .unwrap_or(false),
        Value::List(items) => {
            let length = items.borrow().len() as i64;
            args[1]
                .as_int()
                .map(|index| {
                    let index = if index < 0 { length + index } else { index };
                    index >= 0 && index < length
                })
                .unwrap_or(false)
        }
        Value::Text(text) => args[1]
            .as_text()
            .map(|needle| text.contains(needle))
            .unwrap_or(false),
        other => {
            return Err(RuntimeError::new(format!(
                "has: {} is not a collection",
                other.type_name()
            )))
        }
    };
    Ok(Value::Bool(has))
}

fn b_delete(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "delete")?;
    match &args[0] {
        Value::Map(map) => {
            let key = text_arg(args, 1, "delete")?;
            Ok(map.borrow_mut().remove(&key).unwrap_or(Value::Nil))
        }
        Value::List(items) => {
            let index = optional_int(args, 1)
                .ok_or_else(|| RuntimeError::new("delete: list indexes must be integers"))?;
            let mut items = items.borrow_mut();
            let index = if index < 0 {
                items.len() as i64 + index
            } else {
                index
            };
            if index < 0 || index as usize >= items.len() {
                return Ok(Value::Nil);
            }
            Ok(items.remove(index as usize))
        }
        other => Err(RuntimeError::new(format!(
            "delete: cannot delete from {}",
            other.type_name()
        ))),
    }
}

fn b_merge(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, usize::MAX, "merge")?;
    let mut merged = BTreeMap::new();
    for (i, arg) in args.iter().enumerate() {
        let Value::Map(map) = arg else {
            return Err(RuntimeError::new(format!(
                "merge: argument {} must be a map",
                i + 1
            )));
        };
        for (key, value) in map.borrow().iter() {
            merged.insert(key.clone(), value.clone());
        }
    }
    Ok(Value::map(merged))
}

fn key_list(args: &[Value], index: usize, name: &str) -> VResult<Vec<String>> {
    let values = items_arg(args, index, name)?;
    Ok(values.iter().map(Value::to_text).collect())
}

fn b_pick(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "pick")?;
    let map = map_arg(args, 0, "pick")?;
    let keys = key_list(args, 1, "pick")?;
    let map = map.borrow();
    let mut out = BTreeMap::new();
    for key in keys {
        if let Some(value) = map.get(&key) {
            out.insert(key, value.clone());
        }
    }
    Ok(Value::map(out))
}

fn b_omit(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "omit")?;
    let map = map_arg(args, 0, "omit")?;
    let keys: Vec<String> = key_list(args, 1, "omit")?;
    let map = map.borrow();
    let mut out = BTreeMap::new();
    for (key, value) in map.iter() {
        if !keys.iter().any(|skip| skip == key) {
            out.insert(key.clone(), value.clone());
        }
    }
    Ok(Value::map(out))
}
