//! Math, filesystem, paths, time, randomness, processes and OS helpers.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::str::FromStr;

use chrono::{DateTime, LocalResult, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use num_traits::Signed;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::diag::{RuntimeError, VResult};
use crate::value::{IterState, Value};
use crate::vm::Vm;

use super::helpers::{
    arity, int_arg, namespace, native, number_arg, optional_int, optional_text, text_arg,
};
use super::Globals;

pub fn install(env: &mut Globals) {
    let math = math_namespace();
    let fs = fs_namespace();
    let path = path_namespace();
    let time = time_namespace();
    let rand = rand_namespace();
    let proc = proc_namespace();
    let os = os_namespace();
    let globals: &[(&'static str, super::Native)] = &[
        ("abs", b_abs),
        ("floor", b_floor),
        ("ceil", b_ceil),
        ("round", b_round),
        ("trunc", b_trunc),
        ("sqrt", b_sqrt),
        ("pow", b_pow),
        ("clamp", b_clamp),
        ("sign", b_sign),
        ("gcd", b_gcd),
        ("lcm", b_lcm),
        ("read_file", b_fs_read),
        ("write_file", b_fs_write),
        ("append_file", b_fs_append),
        ("file_exists", b_fs_exists),
        ("mkdir", b_fs_mkdir),
        ("mkdir_all", b_fs_mkdir_all),
        ("list_dir", b_fs_list),
        ("remove_file", b_fs_remove),
        ("now", b_time_now_s),
        ("unix_ms", b_time_now_ms),
    ];
    env.insert("math".to_string(), math);
    env.insert("fs".to_string(), fs);
    env.insert("path".to_string(), path);
    env.insert("time".to_string(), time);
    env.insert("rand".to_string(), rand);
    env.insert("proc".to_string(), proc);
    env.insert("os".to_string(), os);
    for (name, func) in globals {
        env.insert((*name).to_string(), native(name, *func));
    }
}

// ---------------------------------------------------------------------------
// Math
// ---------------------------------------------------------------------------

fn math_namespace() -> Value {
    let namespace = namespace(&[
        ("abs", b_abs),
        ("floor", b_floor),
        ("ceil", b_ceil),
        ("round", b_round),
        ("trunc", b_trunc),
        ("sqrt", b_sqrt),
        ("pow", b_pow),
        ("min", b_math_min),
        ("max", b_math_max),
        ("clamp", b_clamp),
        ("sign", b_sign),
        ("gcd", b_gcd),
        ("lcm", b_lcm),
        ("factorial", b_factorial),
        ("hypot", b_hypot),
        ("sin", b_sin),
        ("cos", b_cos),
        ("tan", b_tan),
        ("asin", b_asin),
        ("acos", b_acos),
        ("atan", b_atan),
        ("atan2", b_atan2),
        ("ln", b_ln),
        ("log", b_log),
        ("log10", b_log10),
        ("exp", b_exp),
        ("is_nan", b_is_nan),
        ("is_inf", b_is_inf),
        ("is_finite", b_is_finite),
    ]);
    if let Value::Map(map) = &namespace {
        let mut map = map.borrow_mut();
        map.insert("pi".into(), Value::Float(std::f64::consts::PI));
        map.insert("e".into(), Value::Float(std::f64::consts::E));
        map.insert("tau".into(), Value::Float(std::f64::consts::TAU));
        map.insert("inf".into(), Value::Float(f64::INFINITY));
    }
    namespace
}

fn b_abs(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "math.abs")?;
    match &args[0] {
        Value::Int(n) => Ok(crate::value::bigint_value(num_bigint::BigInt::from(
            n.unsigned_abs(),
        ))),
        Value::BigInt(n) => Ok(crate::value::bigint_value(n.abs())),
        Value::Float(f) => Ok(Value::Float(f.abs())),
        other => Err(RuntimeError::new(format!(
            "math.abs: expected a number, got {}",
            other.type_name()
        ))),
    }
}

fn float_to_int(value: f64, name: &str) -> VResult<Value> {
    if !value.is_finite() || value < i64::MIN as f64 || value > i64::MAX as f64 {
        return Err(RuntimeError::new(format!(
            "{name}: result is outside the integer range"
        )));
    }
    Ok(Value::Int(value as i64))
}

fn b_floor(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "math.floor")?;
    match &args[0] {
        Value::Int(n) => Ok(Value::Int(*n)),
        Value::Float(f) => float_to_int(f.floor(), "math.floor"),
        other => Err(RuntimeError::new(format!(
            "math.floor: expected a number, got {}",
            other.type_name()
        ))),
    }
}

fn b_ceil(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "math.ceil")?;
    match &args[0] {
        Value::Int(n) => Ok(Value::Int(*n)),
        Value::Float(f) => float_to_int(f.ceil(), "math.ceil"),
        other => Err(RuntimeError::new(format!(
            "math.ceil: expected a number, got {}",
            other.type_name()
        ))),
    }
}

fn b_round(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "math.round")?;
    let digits = optional_int(args, 1).unwrap_or(0);
    match &args[0] {
        Value::Int(n) if digits >= 0 => Ok(Value::Int(*n)),
        value => {
            let number = value
                .as_f64()
                .ok_or_else(|| RuntimeError::new("math.round: expected a number"))?;
            if digits <= 0 {
                let shift = (-digits).clamp(0, 308) as i32;
                let factor = 10f64.powi(shift);
                let result = (number * factor).round() / factor;
                float_to_int(result, "math.round")
            } else {
                let factor = 10f64.powi(digits.clamp(0, 308) as i32);
                Ok(Value::Float((number * factor).round() / factor))
            }
        }
    }
}

fn b_trunc(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "math.trunc")?;
    match &args[0] {
        Value::Int(n) => Ok(Value::Int(*n)),
        Value::Float(f) => float_to_int(f.trunc(), "math.trunc"),
        other => Err(RuntimeError::new(format!(
            "math.trunc: expected a number, got {}",
            other.type_name()
        ))),
    }
}

fn b_sqrt(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "math.sqrt")?;
    let value = number_arg(args, 0, "math.sqrt")?;
    if value < 0.0 {
        return Err(RuntimeError::new(
            "math.sqrt: cannot take the square root of a negative number",
        ));
    }
    Ok(Value::Float(value.sqrt()))
}

fn b_pow(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "math.pow")?;
    if let (Some(base), Some(exp)) = (args[0].as_bigint(), args[1].as_bigint()) {
        if !exp.is_negative() {
            let exp = u32::try_from(exp)
                .ok()
                .filter(|exp| *exp <= 1_000_000)
                .ok_or_else(|| RuntimeError::new("math.pow: exponent is too large"))?;
            if base.bits().saturating_mul(exp as u64) > crate::value::MAX_BIGINT_BITS {
                return Err(RuntimeError::new("math.pow: result is too large"));
            }
            return Ok(crate::value::bigint_value(base.pow(exp)));
        }
    }
    let base = number_arg(args, 0, "math.pow")?;
    let exp = number_arg(args, 1, "math.pow")?;
    let result = base.powf(exp);
    if result.is_nan() {
        Err(RuntimeError::new("math.pow: result is not a real number"))
    } else {
        Ok(Value::Float(result))
    }
}

fn math_values(args: &[Value], name: &str) -> VResult<Vec<f64>> {
    let values: Vec<Value> = if args.len() == 1 && args[0].as_f64().is_none() {
        let iterator = IterState::new(&args[0])
            .map_err(|error| RuntimeError::new(format!("{name}: {error}")))?;
        let mut out = Vec::new();
        for value in iterator {
            out.push(value);
        }
        out
    } else {
        args.to_vec()
    };
    if values.is_empty() {
        return Err(RuntimeError::new(format!(
            "{name}: expected at least one number"
        )));
    }
    values
        .iter()
        .map(|value| {
            value
                .as_f64()
                .ok_or_else(|| RuntimeError::new(format!("{name}: expected numbers")))
        })
        .collect()
}

fn b_math_min(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, usize::MAX, "math.min")?;
    let values = math_values(args, "math.min")?;
    let mut best = values[0];
    for value in &values[1..] {
        if *value < best {
            best = *value;
        }
    }
    Ok(Value::Float(best))
}

fn b_math_max(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, usize::MAX, "math.max")?;
    let values = math_values(args, "math.max")?;
    let mut best = values[0];
    for value in &values[1..] {
        if *value > best {
            best = *value;
        }
    }
    Ok(Value::Float(best))
}

fn b_clamp(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 3, 3, "math.clamp")?;
    let value = number_arg(args, 0, "math.clamp")?;
    let low = number_arg(args, 1, "math.clamp")?;
    let high = number_arg(args, 2, "math.clamp")?;
    if low > high {
        return Err(RuntimeError::new(
            "math.clamp: low bound is greater than high bound",
        ));
    }
    Ok(Value::Float(value.clamp(low, high)))
}

fn b_sign(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "math.sign")?;
    match &args[0] {
        Value::Int(n) => Ok(Value::Int(n.signum())),
        Value::Float(f) => Ok(Value::Int(if *f > 0.0 {
            1
        } else if *f < 0.0 {
            -1
        } else {
            0
        })),
        other => Err(RuntimeError::new(format!(
            "math.sign: expected a number, got {}",
            other.type_name()
        ))),
    }
}

fn b_gcd(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "math.gcd")?;
    let mut a = int_arg(args, 0, "math.gcd")?.unsigned_abs();
    let mut b = int_arg(args, 1, "math.gcd")?.unsigned_abs();
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    i64::try_from(a)
        .map(Value::Int)
        .map_err(|_| RuntimeError::new("math.gcd: result is too large"))
}

fn b_lcm(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "math.lcm")?;
    let a = int_arg(args, 0, "math.lcm")?.unsigned_abs();
    let b = int_arg(args, 1, "math.lcm")?.unsigned_abs();
    if a == 0 || b == 0 {
        return Ok(Value::Int(0));
    }
    let mut x = a;
    let mut y = b;
    while y != 0 {
        let r = x % y;
        x = y;
        y = r;
    }
    let lcm = a / x * b;
    i64::try_from(lcm)
        .map(Value::Int)
        .map_err(|_| RuntimeError::new("math.lcm: result is too large"))
}

fn b_factorial(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "math.factorial")?;
    let mut n = int_arg(args, 0, "math.factorial")?;
    if n < 0 {
        return Err(RuntimeError::new(
            "math.factorial: expected a non-negative integer",
        ));
    }
    if n > 20_000 {
        return Err(RuntimeError::new("math.factorial: argument is too large"));
    }
    let mut result = num_bigint::BigInt::from(1);
    while n > 1 {
        result *= num_bigint::BigInt::from(n);
        if !crate::value::bigint_within_limit(&result) {
            return Err(RuntimeError::new("math.factorial: result is too large"));
        }
        n -= 1;
    }
    Ok(crate::value::bigint_value(result))
}

fn b_hypot(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "math.hypot")?;
    let a = number_arg(args, 0, "math.hypot")?;
    let b = number_arg(args, 1, "math.hypot")?;
    Ok(Value::Float(a.hypot(b)))
}

fn unary_math(name: &str, args: &[Value], func: fn(f64) -> f64) -> VResult<Value> {
    arity(args, 1, 1, name)?;
    let value = number_arg(args, 0, name)?;
    let result = func(value);
    if result.is_nan() {
        Err(RuntimeError::new(format!(
            "{name}: result is not a real number"
        )))
    } else {
        Ok(Value::Float(result))
    }
}

fn b_sin(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    unary_math("math.sin", args, f64::sin)
}

fn b_cos(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    unary_math("math.cos", args, f64::cos)
}

fn b_tan(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    unary_math("math.tan", args, f64::tan)
}

fn b_asin(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    unary_math("math.asin", args, f64::asin)
}

fn b_acos(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    unary_math("math.acos", args, f64::acos)
}

fn b_atan(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    unary_math("math.atan", args, f64::atan)
}

fn b_atan2(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "math.atan2")?;
    let y = number_arg(args, 0, "math.atan2")?;
    let x = number_arg(args, 1, "math.atan2")?;
    Ok(Value::Float(y.atan2(x)))
}

fn b_ln(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "math.ln")?;
    let value = number_arg(args, 0, "math.ln")?;
    if value <= 0.0 {
        return Err(RuntimeError::new("math.ln: expected a positive number"));
    }
    Ok(Value::Float(value.ln()))
}

fn b_log(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "math.log")?;
    let value = number_arg(args, 0, "math.log")?;
    let base = number_arg(args, 1, "math.log")?;
    if value <= 0.0 || base <= 0.0 || base == 1.0 {
        return Err(RuntimeError::new(
            "math.log: expected a positive value and a positive base different from 1",
        ));
    }
    Ok(Value::Float(value.log(base)))
}

fn b_log10(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "math.log10")?;
    let value = number_arg(args, 0, "math.log10")?;
    if value <= 0.0 {
        return Err(RuntimeError::new("math.log10: expected a positive number"));
    }
    Ok(Value::Float(value.log10()))
}

fn b_exp(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    unary_math("math.exp", args, f64::exp)
}

fn b_is_nan(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "math.is_nan")?;
    Ok(Value::Bool(
        matches!(&args[0], Value::Float(f) if f.is_nan()),
    ))
}

fn b_is_inf(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "math.is_inf")?;
    Ok(Value::Bool(
        matches!(&args[0], Value::Float(f) if f.is_infinite()),
    ))
}

fn b_is_finite(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "math.is_finite")?;
    let finite = match &args[0] {
        Value::Int(_) => true,
        Value::Float(f) => f.is_finite(),
        _ => false,
    };
    Ok(Value::Bool(finite))
}

// ---------------------------------------------------------------------------
// Filesystem
// ---------------------------------------------------------------------------

fn fs_namespace() -> Value {
    namespace(&[
        ("read", b_fs_read),
        ("read_text", b_fs_read),
        ("read_or", b_fs_read_or),
        ("read_lines", b_fs_read_lines),
        ("write", b_fs_write),
        ("write_text", b_fs_write),
        ("write_lines", b_fs_write_lines),
        ("append", b_fs_append),
        ("exists", b_fs_exists),
        ("is_file", b_fs_is_file),
        ("is_dir", b_fs_is_dir),
        ("remove", b_fs_remove),
        ("remove_all", b_fs_remove_all),
        ("mkdir", b_fs_mkdir),
        ("mkdir_all", b_fs_mkdir_all),
        ("list", b_fs_list),
        ("walk", b_fs_walk),
        ("copy", b_fs_copy),
        ("rename", b_fs_rename),
        ("size", b_fs_size),
        ("modified_ms", b_fs_modified_ms),
        ("read_bytes", b_fs_read_bytes),
        ("write_bytes", b_fs_write_bytes),
        ("temp_dir", b_fs_temp_dir),
        ("home", b_fs_home),
        ("cwd", b_fs_cwd),
    ])
}

fn path_buf(args: &[Value], index: usize, name: &str) -> VResult<PathBuf> {
    Ok(PathBuf::from(text_arg(args, index, name)?))
}

fn io_error(name: &str, path: &Path, error: std::io::Error) -> RuntimeError {
    RuntimeError::new(format!("{name}: {}: {error}", path.display()))
}

fn b_fs_read(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "fs.read")?;
    let path = path_buf(args, 0, "fs.read")?;
    std::fs::read_to_string(&path)
        .map(Value::text)
        .map_err(|error| io_error("fs.read", &path, error))
}

fn b_fs_read_or(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "fs.read_or")?;
    let path = path_buf(args, 0, "fs.read_or")?;
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(Value::text(text)),
        Err(_) => Ok(args[1].clone()),
    }
}

fn b_fs_read_lines(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "fs.read_lines")?;
    let path = path_buf(args, 0, "fs.read_lines")?;
    let text =
        std::fs::read_to_string(&path).map_err(|error| io_error("fs.read_lines", &path, error))?;
    Ok(Value::list(
        text.lines()
            .map(|line| Value::text(line.to_string()))
            .collect(),
    ))
}

fn b_fs_write(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "fs.write")?;
    let path = path_buf(args, 0, "fs.write")?;
    let text = text_arg(args, 1, "fs.write")?;
    std::fs::write(&path, text).map_err(|error| io_error("fs.write", &path, error))?;
    Ok(Value::text(path.to_string_lossy().into_owned()))
}

fn b_fs_write_lines(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "fs.write_lines")?;
    let path = path_buf(args, 0, "fs.write_lines")?;
    let iterator = IterState::new(&args[1])
        .map_err(|error| RuntimeError::new(format!("fs.write_lines: {error}")))?;
    let mut text = String::new();
    for value in iterator {
        text.push_str(&value.to_text());
        text.push('\n');
    }
    std::fs::write(&path, text).map_err(|error| io_error("fs.write_lines", &path, error))?;
    Ok(Value::text(path.to_string_lossy().into_owned()))
}

fn b_fs_append(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "fs.append")?;
    let path = path_buf(args, 0, "fs.append")?;
    let text = text_arg(args, 1, "fs.append")?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|error| io_error("fs.append", &path, error))?;
    file.write_all(text.as_bytes())
        .map_err(|error| io_error("fs.append", &path, error))?;
    Ok(Value::text(path.to_string_lossy().into_owned()))
}

fn b_fs_exists(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "fs.exists")?;
    Ok(Value::Bool(path_buf(args, 0, "fs.exists")?.exists()))
}

fn b_fs_is_file(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "fs.is_file")?;
    Ok(Value::Bool(path_buf(args, 0, "fs.is_file")?.is_file()))
}

fn b_fs_is_dir(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "fs.is_dir")?;
    Ok(Value::Bool(path_buf(args, 0, "fs.is_dir")?.is_dir()))
}

fn b_fs_remove(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "fs.remove")?;
    let path = path_buf(args, 0, "fs.remove")?;
    let metadata =
        std::fs::symlink_metadata(&path).map_err(|error| io_error("fs.remove", &path, error))?;
    if metadata.is_dir() {
        std::fs::remove_dir(&path).map_err(|error| io_error("fs.remove", &path, error))
    } else {
        std::fs::remove_file(&path).map_err(|error| io_error("fs.remove", &path, error))
    }?;
    Ok(Value::Nil)
}

fn b_fs_remove_all(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "fs.remove_all")?;
    let path = path_buf(args, 0, "fs.remove_all")?;
    let metadata = std::fs::symlink_metadata(&path)
        .map_err(|error| io_error("fs.remove_all", &path, error))?;
    if metadata.is_dir() {
        std::fs::remove_dir_all(&path).map_err(|error| io_error("fs.remove_all", &path, error))
    } else {
        std::fs::remove_file(&path).map_err(|error| io_error("fs.remove_all", &path, error))
    }?;
    Ok(Value::Nil)
}

fn b_fs_mkdir(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "fs.mkdir")?;
    let path = path_buf(args, 0, "fs.mkdir")?;
    std::fs::create_dir(&path).map_err(|error| io_error("fs.mkdir", &path, error))?;
    Ok(Value::text(path.to_string_lossy().into_owned()))
}

fn b_fs_mkdir_all(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "fs.mkdir_all")?;
    let path = path_buf(args, 0, "fs.mkdir_all")?;
    std::fs::create_dir_all(&path).map_err(|error| io_error("fs.mkdir_all", &path, error))?;
    Ok(Value::text(path.to_string_lossy().into_owned()))
}

fn b_fs_list(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "fs.list")?;
    let path = path_buf(args, 0, "fs.list")?;
    let full = args.get(1).map(Value::truthy).unwrap_or(false);
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&path)
        .map_err(|error| io_error("fs.list", &path, error))?
        .filter_map(|entry| entry.ok())
        .map(|entry| {
            if full {
                entry.path()
            } else {
                PathBuf::from(entry.file_name())
            }
        })
        .collect();
    entries.sort();
    Ok(Value::list(
        entries
            .into_iter()
            .map(|entry| Value::text(entry.to_string_lossy().into_owned()))
            .collect(),
    ))
}

fn walk_into(path: &Path, out: &mut Vec<PathBuf>, depth: usize) -> std::io::Result<()> {
    if depth > 64 {
        return Ok(());
    }
    let mut entries: Vec<_> = std::fs::read_dir(path)?
        .filter_map(|entry| entry.ok())
        .collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            walk_into(&entry.path(), out, depth + 1)?;
        } else if file_type.is_file() {
            out.push(entry.path());
        }
    }
    Ok(())
}

fn b_fs_walk(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "fs.walk")?;
    let path = path_buf(args, 0, "fs.walk")?;
    let mut files = Vec::new();
    walk_into(&path, &mut files, 0).map_err(|error| io_error("fs.walk", &path, error))?;
    Ok(Value::list(
        files
            .into_iter()
            .map(|file| Value::text(file.to_string_lossy().into_owned()))
            .collect(),
    ))
}

fn b_fs_copy(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "fs.copy")?;
    let from = path_buf(args, 0, "fs.copy")?;
    let to = path_buf(args, 1, "fs.copy")?;
    std::fs::copy(&from, &to).map_err(|error| io_error("fs.copy", &from, error))?;
    Ok(Value::text(to.to_string_lossy().into_owned()))
}

fn b_fs_rename(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "fs.rename")?;
    let from = path_buf(args, 0, "fs.rename")?;
    let to = path_buf(args, 1, "fs.rename")?;
    std::fs::rename(&from, &to).map_err(|error| io_error("fs.rename", &from, error))?;
    Ok(Value::text(to.to_string_lossy().into_owned()))
}

fn b_fs_size(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "fs.size")?;
    let path = path_buf(args, 0, "fs.size")?;
    let metadata = std::fs::metadata(&path).map_err(|error| io_error("fs.size", &path, error))?;
    i64::try_from(metadata.len())
        .map(Value::Int)
        .map_err(|_| RuntimeError::new("fs.size: file is too large"))
}

fn b_fs_modified_ms(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "fs.modified_ms")?;
    let path = path_buf(args, 0, "fs.modified_ms")?;
    let metadata =
        std::fs::metadata(&path).map_err(|error| io_error("fs.modified_ms", &path, error))?;
    let modified = metadata
        .modified()
        .map_err(|_| RuntimeError::new("fs.modified_ms: modification time is not available"))?;
    let millis = modified
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0);
    Ok(Value::Int(millis))
}

fn b_fs_read_bytes(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "fs.read_bytes")?;
    let path = path_buf(args, 0, "fs.read_bytes")?;
    let bytes = std::fs::read(&path).map_err(|error| io_error("fs.read_bytes", &path, error))?;
    Ok(Value::bytes(bytes))
}

fn b_fs_write_bytes(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "fs.write_bytes")?;
    let path = path_buf(args, 0, "fs.write_bytes")?;
    let iterator = IterState::new(&args[1])
        .map_err(|error| RuntimeError::new(format!("fs.write_bytes: {error}")))?;
    let mut bytes = Vec::new();
    for value in iterator {
        let byte = value
            .as_int()
            .ok_or_else(|| RuntimeError::new("fs.write_bytes: every byte must be an integer"))?;
        if !(0..=255).contains(&byte) {
            return Err(RuntimeError::new(
                "fs.write_bytes: every byte must be between 0 and 255",
            ));
        }
        bytes.push(byte as u8);
    }
    std::fs::write(&path, bytes).map_err(|error| io_error("fs.write_bytes", &path, error))?;
    Ok(Value::text(path.to_string_lossy().into_owned()))
}

fn b_fs_temp_dir(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "fs.temp_dir")?;
    Ok(Value::text(
        std::env::temp_dir().to_string_lossy().into_owned(),
    ))
}

fn b_fs_home(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "fs.home")?;
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .ok_or_else(|| RuntimeError::new("fs.home: home directory is not defined"))?;
    Ok(Value::text(home.to_string_lossy().into_owned()))
}

fn b_fs_cwd(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "fs.cwd")?;
    std::env::current_dir()
        .map(|path| Value::text(path.to_string_lossy().into_owned()))
        .map_err(|error| RuntimeError::new(format!("fs.cwd: {error}")))
}

// ---------------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------------

fn path_namespace() -> Value {
    namespace(&[
        ("join", b_path_join),
        ("dirname", b_path_dirname),
        ("basename", b_path_basename),
        ("file_name", b_path_basename),
        ("stem", b_path_stem),
        ("ext", b_path_ext),
        ("extension", b_path_ext),
        ("with_ext", b_path_with_ext),
        ("absolute", b_path_absolute),
        ("clean", b_path_clean),
        ("normalize", b_path_clean),
        ("exists", b_path_exists),
        ("is_absolute", b_path_is_absolute),
        ("separator", b_path_separator),
    ])
}

fn b_path_join(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, usize::MAX, "path.join")?;
    let mut path = PathBuf::new();
    for (index, _) in args.iter().enumerate() {
        path.push(text_arg(args, index, "path.join")?);
    }
    Ok(Value::text(path.to_string_lossy().into_owned()))
}

fn b_path_dirname(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "path.dirname")?;
    let path = path_buf(args, 0, "path.dirname")?;
    let parent = path
        .parent()
        .map(|parent| {
            if parent.as_os_str().is_empty() {
                PathBuf::from(".")
            } else {
                parent.to_path_buf()
            }
        })
        .unwrap_or_else(|| path.clone());
    Ok(Value::text(parent.to_string_lossy().into_owned()))
}

fn b_path_basename(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "path.basename")?;
    let path = path_buf(args, 0, "path.basename")?;
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(Value::text(name))
}

fn b_path_stem(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "path.stem")?;
    let path = path_buf(args, 0, "path.stem")?;
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(Value::text(stem))
}

fn b_path_ext(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "path.ext")?;
    let path = path_buf(args, 0, "path.ext")?;
    let ext = path
        .extension()
        .map(|ext| ext.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(Value::text(ext))
}

fn b_path_with_ext(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "path.with_ext")?;
    let mut path = path_buf(args, 0, "path.with_ext")?;
    let ext = text_arg(args, 1, "path.with_ext")?;
    let ext = ext.trim_start_matches('.');
    if ext.is_empty() {
        path.set_extension("");
    } else {
        path.set_extension(ext);
    }
    Ok(Value::text(path.to_string_lossy().into_owned()))
}

fn lexical_clean(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn absolute_path(path: &Path) -> PathBuf {
    if path.is_absolute() {
        lexical_clean(path)
    } else {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        lexical_clean(&cwd.join(path))
    }
}

fn b_path_absolute(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "path.absolute")?;
    let path = path_buf(args, 0, "path.absolute")?;
    Ok(Value::text(
        absolute_path(&path).to_string_lossy().into_owned(),
    ))
}

fn b_path_clean(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "path.clean")?;
    let path = path_buf(args, 0, "path.clean")?;
    let cleaned = lexical_clean(&path);
    Ok(Value::text(cleaned.to_string_lossy().into_owned()))
}

fn b_path_exists(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "path.exists")?;
    Ok(Value::Bool(path_buf(args, 0, "path.exists")?.exists()))
}

fn b_path_is_absolute(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "path.is_absolute")?;
    Ok(Value::Bool(
        path_buf(args, 0, "path.is_absolute")?.is_absolute(),
    ))
}

fn b_path_separator(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "path.separator")?;
    Ok(Value::text(std::path::MAIN_SEPARATOR.to_string()))
}

// ---------------------------------------------------------------------------
// Time
// ---------------------------------------------------------------------------

fn time_namespace() -> Value {
    namespace(&[
        ("now_ms", b_time_now_ms),
        ("millis", b_time_now_ms),
        ("now_s", b_time_now_s),
        ("seconds", b_time_now_s),
        ("monotonic_ms", b_time_monotonic_ms),
        ("sleep", b_time_sleep),
        ("iso", b_time_iso),
        ("format", b_time_format),
        ("parse", b_time_parse),
        ("date", b_time_date),
        ("parts", b_time_parts),
        ("weekday", b_time_weekday),
    ])
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

fn b_time_now_ms(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "time.now_ms")?;
    Ok(Value::Int(now_ms()))
}

fn b_time_now_s(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "time.now_s")?;
    Ok(Value::Int(now_ms() / 1000))
}

fn b_time_monotonic_ms(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "time.monotonic_ms")?;
    Ok(Value::Int(vm.started.elapsed().as_millis() as i64))
}

fn b_time_sleep(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "time.sleep")?;
    let millis = int_arg(args, 0, "time.sleep")?;
    if millis < 0 {
        return Err(RuntimeError::new(
            "time.sleep: expected a non-negative duration",
        ));
    }
    std::thread::sleep(std::time::Duration::from_millis(millis as u64));
    Ok(Value::Nil)
}

fn split_time(ms: i64) -> (i64, u32, u32, u32, u32) {
    let seconds = ms.div_euclid(1000);
    let millis = ms.rem_euclid(1000) as u32;
    let days = seconds.div_euclid(86_400);
    let seconds_of_day = seconds.rem_euclid(86_400);
    let hour = (seconds_of_day / 3600) as u32;
    let minute = ((seconds_of_day % 3600) / 60) as u32;
    let second = (seconds_of_day % 60) as u32;
    (days, hour, minute, second, millis)
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (mp + if mp < 10 { 3 } else { -9 }) as u32;
    (year + if month <= 2 { 1 } else { 0 }, month, day)
}

fn timestamp_arg(args: &[Value], index: usize) -> i64 {
    optional_int(args, index).unwrap_or_else(now_ms)
}

fn b_time_iso(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 1, "time.iso")?;
    let ms = timestamp_arg(args, 0);
    let (days, hour, minute, second, _millis) = split_time(ms);
    let (year, month, day) = civil_from_days(days);
    Ok(Value::text(format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z"
    )))
}

fn b_time_date(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 1, "time.date")?;
    let ms = timestamp_arg(args, 0);
    let (days, _, _, _, _) = split_time(ms);
    let (year, month, day) = civil_from_days(days);
    Ok(Value::text(format!("{year:04}-{month:02}-{day:02}")))
}

fn b_time_parts(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 1, "time.parts")?;
    let ms = timestamp_arg(args, 0);
    let (days, hour, minute, second, millis) = split_time(ms);
    let (year, month, day) = civil_from_days(days);
    let weekday = (days + 4).rem_euclid(7);
    let mut map = BTreeMap::new();
    map.insert("year".into(), Value::Int(year));
    map.insert("month".into(), Value::Int(month as i64));
    map.insert("day".into(), Value::Int(day as i64));
    map.insert("hour".into(), Value::Int(hour as i64));
    map.insert("minute".into(), Value::Int(minute as i64));
    map.insert("second".into(), Value::Int(second as i64));
    map.insert("millis".into(), Value::Int(millis as i64));
    map.insert("weekday".into(), Value::Int(weekday));
    map.insert("timestamp_ms".into(), Value::Int(ms));
    Ok(Value::map(map))
}

fn b_time_weekday(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 1, "time.weekday")?;
    let ms = timestamp_arg(args, 0);
    let days = ms.div_euclid(86_400_000);
    let weekday = (days + 4).rem_euclid(7);
    Ok(Value::Int(weekday))
}

/// A named IANA zone or a fixed UTC offset (`+02:00`, `-0500`, `+02`).
enum ZoneSpec {
    Named(Tz),
    Offset(chrono::FixedOffset),
}

fn utc_zone() -> ZoneSpec {
    ZoneSpec::Offset(chrono::FixedOffset::east_opt(0).expect("zero offset"))
}

fn fixed_offset(name: &str) -> Option<chrono::FixedOffset> {
    let sign = match name.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let rest = &name[1..];
    let (hours, minutes) = if let Some((h, m)) = rest.split_once(':') {
        (h, m)
    } else if rest.len() == 4 {
        rest.split_at(2)
    } else if rest.len() <= 2 {
        (rest, "0")
    } else {
        return None;
    };
    if hours.is_empty()
        || !hours.chars().all(|c| c.is_ascii_digit())
        || !minutes.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let hours: i32 = hours.parse().ok()?;
    let minutes: i32 = minutes.parse().ok()?;
    if hours > 23 || minutes > 59 {
        return None;
    }
    chrono::FixedOffset::east_opt(sign * (hours * 3600 + minutes * 60))
}

fn zone_arg(args: &[Value], index: usize) -> VResult<ZoneSpec> {
    let Some(name) = optional_text(args, index) else {
        return Ok(utc_zone());
    };
    let name = name.trim();
    if name.is_empty() || name.eq_ignore_ascii_case("utc") || name.eq_ignore_ascii_case("z") {
        return Ok(utc_zone());
    }
    if let Ok(zone) = Tz::from_str(name) {
        return Ok(ZoneSpec::Named(zone));
    }
    if let Some(offset) = fixed_offset(name) {
        return Ok(ZoneSpec::Offset(offset));
    }
    Err(RuntimeError::new(format!(
        "time: unknown time zone `{name}` (use an IANA name or +HH:MM)"
    )))
}

fn b_time_format(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 3, "time.format")?;
    let ms = timestamp_arg(args, 0);
    let zone = zone_arg(args, 2)?;
    let default = if optional_text(args, 2).is_some() {
        "%Y-%m-%dT%H:%M:%S%:z"
    } else {
        "%Y-%m-%dT%H:%M:%SZ"
    };
    let format = optional_text(args, 1).unwrap_or_else(|| default.to_string());
    let utc = Utc
        .timestamp_millis_opt(ms)
        .single()
        .ok_or_else(|| RuntimeError::new("time.format: timestamp is out of range"))?;
    let text = match &zone {
        ZoneSpec::Named(zone) => utc.with_timezone(zone).format(&format).to_string(),
        ZoneSpec::Offset(offset) => utc.with_timezone(offset).format(&format).to_string(),
    };
    Ok(Value::text(text))
}

fn local_timestamp(zone: &ZoneSpec, naive: &NaiveDateTime) -> VResult<Value> {
    let local = match zone {
        ZoneSpec::Named(zone) => match zone.from_local_datetime(naive) {
            LocalResult::Single(dt) => LocalResult::Single(dt.timestamp_millis()),
            LocalResult::Ambiguous(a, b) => {
                LocalResult::Ambiguous(a.timestamp_millis(), b.timestamp_millis())
            }
            LocalResult::None => LocalResult::None,
        },
        ZoneSpec::Offset(offset) => match offset.from_local_datetime(naive) {
            LocalResult::Single(dt) => LocalResult::Single(dt.timestamp_millis()),
            LocalResult::Ambiguous(a, b) => {
                LocalResult::Ambiguous(a.timestamp_millis(), b.timestamp_millis())
            }
            LocalResult::None => LocalResult::None,
        },
    };
    match local {
        LocalResult::Single(ms) => Ok(Value::Int(ms)),
        // A repeated local time (the hour that repeats in autumn) resolves to
        // the earlier instant, the same convention as most standard libraries.
        LocalResult::Ambiguous(a, b) => Ok(Value::Int(a.min(b))),
        LocalResult::None => Err(RuntimeError::new(
            "time.parse: that local time does not exist in the zone (DST gap)",
        )),
    }
}

fn naive_timestamp(zone: &ZoneSpec, text: &str, format: &str) -> Option<VResult<Value>> {
    if let Ok(naive) = NaiveDateTime::parse_from_str(text, format) {
        return Some(local_timestamp(zone, &naive));
    }
    if let Ok(date) = NaiveDate::parse_from_str(text, format) {
        let naive = date.and_hms_opt(0, 0, 0).expect("midnight");
        return Some(local_timestamp(zone, &naive));
    }
    None
}

fn b_time_parse(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 3, "time.parse")?;
    let text = text_arg(args, 0, "time.parse")?;
    let zone = zone_arg(args, 2)?;
    if let Some(format) = optional_text(args, 1) {
        if let Ok(dt) = DateTime::parse_from_str(&text, &format) {
            return Ok(Value::Int(dt.timestamp_millis()));
        }
        if let Some(result) = naive_timestamp(&zone, &text, &format) {
            return result;
        }
        return Err(RuntimeError::new(format!(
            "time.parse: `{text}` does not match format `{format}`"
        )));
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(&text) {
        return Ok(Value::Int(dt.timestamp_millis()));
    }
    for format in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S%.fZ",
        "%Y-%m-%d",
    ] {
        if let Some(result) = naive_timestamp(&zone, &text, format) {
            return result;
        }
    }
    Err(RuntimeError::new(format!(
        "time.parse: cannot parse `{text}` as an ISO 8601 date"
    )))
}

// ---------------------------------------------------------------------------
// Randomness
// ---------------------------------------------------------------------------

fn rand_namespace() -> Value {
    namespace(&[
        ("float", b_rand_float),
        ("int", b_rand_int),
        ("below", b_rand_below),
        ("bool", b_rand_bool),
        ("choice", b_rand_choice),
        ("shuffle", b_rand_shuffle),
        ("sample", b_rand_sample),
        ("seed", b_rand_seed),
        ("token", b_rand_token),
        ("uuid", b_rand_uuid),
    ])
}

fn b_rand_float(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 2, "rand.float")?;
    let value = match args.len() {
        0 => vm.random_f64(),
        1 => {
            let max = number_arg(args, 0, "rand.float")?;
            if max <= 0.0 {
                return Err(RuntimeError::new("rand.float: maximum must be positive"));
            }
            vm.random_f64() * max
        }
        _ => {
            let min = number_arg(args, 0, "rand.float")?;
            let max = number_arg(args, 1, "rand.float")?;
            if max <= min {
                return Err(RuntimeError::new(
                    "rand.float: maximum must be greater than minimum",
                ));
            }
            min + vm.random_f64() * (max - min)
        }
    };
    Ok(Value::Float(value))
}

fn b_rand_int(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "rand.int")?;
    let min = int_arg(args, 0, "rand.int")?;
    let max = int_arg(args, 1, "rand.int")?;
    if max < min {
        return Err(RuntimeError::new(
            "rand.int: maximum must be greater than or equal to minimum",
        ));
    }
    let span = (max as i128 - min as i128 + 1) as u128;
    let value = (vm.random_u64() as u128 % span) as i128 + min as i128;
    i64::try_from(value)
        .map(Value::Int)
        .map_err(|_| RuntimeError::new("rand.int: range is too large"))
}

fn b_rand_below(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "rand.below")?;
    let max = int_arg(args, 0, "rand.below")?;
    if max <= 0 {
        return Err(RuntimeError::new(
            "rand.below: maximum must be greater than zero",
        ));
    }
    Ok(Value::Int((vm.random_u64() % max as u64) as i64))
}

fn b_rand_bool(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "rand.bool")?;
    Ok(Value::Bool(vm.random_u64() & 1 == 1))
}

fn random_values(value: &Value, name: &str) -> VResult<Vec<Value>> {
    let iterator =
        IterState::new(value).map_err(|error| RuntimeError::new(format!("{name}: {error}")))?;
    let mut out = Vec::new();
    for item in iterator {
        out.push(item);
    }
    Ok(out)
}

fn b_rand_choice(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "rand.choice")?;
    let values = random_values(&args[0], "rand.choice")?;
    if values.is_empty() {
        return Err(RuntimeError::new(
            "rand.choice: cannot choose from an empty collection",
        ));
    }
    let index = (vm.random_u64() % values.len() as u64) as usize;
    Ok(values[index].clone())
}

fn b_rand_shuffle(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "rand.shuffle")?;
    let mut values = random_values(&args[0], "rand.shuffle")?;
    for i in (1..values.len()).rev() {
        let j = (vm.random_u64() % (i as u64 + 1)) as usize;
        values.swap(i, j);
    }
    Ok(Value::list(values))
}

fn b_rand_sample(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "rand.sample")?;
    let mut values = random_values(&args[0], "rand.sample")?;
    let n = int_arg(args, 1, "rand.sample")?;
    if n < 0 || n as usize > values.len() {
        return Err(RuntimeError::new(
            "rand.sample: sample size must be between zero and the collection length",
        ));
    }
    for i in (1..values.len()).rev() {
        let j = (vm.random_u64() % (i as u64 + 1)) as usize;
        values.swap(i, j);
    }
    values.truncate(n as usize);
    Ok(Value::list(values))
}

fn b_rand_seed(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "rand.seed")?;
    let seed = int_arg(args, 0, "rand.seed")?;
    vm.seed_random(seed as u64);
    Ok(Value::Nil)
}

fn b_rand_token(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 1, "rand.token")?;
    let bytes = optional_int(args, 0).unwrap_or(16);
    if !(0..=256).contains(&bytes) {
        return Err(RuntimeError::new(
            "rand.token: length must be between 0 and 256 bytes",
        ));
    }
    let mut out = String::with_capacity(bytes as usize * 2);
    let mut remaining = bytes as usize;
    while remaining > 0 {
        let chunk = vm.random_u64().to_be_bytes();
        for byte in chunk.iter().take(remaining) {
            out.push_str(&format!("{byte:02x}"));
        }
        remaining = remaining.saturating_sub(chunk.len());
    }
    Ok(Value::text(out))
}

fn b_rand_uuid(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "rand.uuid")?;
    let mut bytes = [0u8; 16];
    let a = vm.random_u64().to_be_bytes();
    let b = vm.random_u64().to_be_bytes();
    bytes[..8].copy_from_slice(&a);
    bytes[8..].copy_from_slice(&b);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(Value::text(format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )))
}

// ---------------------------------------------------------------------------
// Processes
// ---------------------------------------------------------------------------

fn proc_namespace() -> Value {
    namespace(&[
        ("run", b_proc_run),
        ("shell", b_proc_shell),
        ("which", b_proc_which),
    ])
}

fn command_options(opts: Option<&Value>, command: &mut Command) -> VResult<(Option<String>, bool)> {
    let Some(Value::Map(map)) = opts else {
        return Ok((None, false));
    };
    let map = map.borrow();
    if let Some(Value::Text(cwd)) = map.get("cwd") {
        command.current_dir(cwd.as_ref());
    }
    if let Some(Value::Map(env)) = map.get("env") {
        for (key, value) in env.borrow().iter() {
            command.env(key, value.to_text());
        }
    }
    if map.get("clear_env").map(Value::truthy).unwrap_or(false) {
        command.env_clear();
    }
    Ok((
        map.get("stdin").map(Value::to_text),
        map.get("quiet").map(Value::truthy).unwrap_or(false),
    ))
}

fn command_result(command: &mut Command, stdin: Option<String>, _quiet: bool) -> Value {
    command.stdin(Stdio::piped());
    command.stdout(Stdio::piped());
    command.stderr(Stdio::piped());
    let mut map = BTreeMap::new();
    match command.spawn() {
        Ok(mut child) => {
            if let Some(text) = stdin {
                if let Some(mut pipe) = child.stdin.take() {
                    let _ = pipe.write_all(text.as_bytes());
                }
            } else {
                drop(child.stdin.take());
            }
            match child.wait_with_output() {
                Ok(output) => {
                    let status = output.status.code().unwrap_or(-1);
                    map.insert("status".into(), Value::Int(status as i64));
                    map.insert("ok".into(), Value::Bool(output.status.success()));
                    map.insert(
                        "stdout".into(),
                        Value::text(String::from_utf8_lossy(&output.stdout).into_owned()),
                    );
                    map.insert(
                        "stderr".into(),
                        Value::text(String::from_utf8_lossy(&output.stderr).into_owned()),
                    );
                }
                Err(error) => {
                    map.insert("status".into(), Value::Int(-1));
                    map.insert("ok".into(), Value::Bool(false));
                    map.insert("stdout".into(), Value::text(""));
                    map.insert("stderr".into(), Value::text(format!("{error}")));
                }
            }
        }
        Err(error) => {
            map.insert("status".into(), Value::Int(-1));
            map.insert("ok".into(), Value::Bool(false));
            map.insert("stdout".into(), Value::text(""));
            map.insert("stderr".into(), Value::text(format!("{error}")));
        }
    }
    Value::map(map)
}

fn b_proc_run(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 3, "proc.run")?;
    let program = text_arg(args, 0, "proc.run")?;
    let mut command = Command::new(&program);
    let mut options_index = 1usize;
    if let Some(Value::List(list)) = args.get(1) {
        for value in list.borrow().iter() {
            command.arg(value.to_text());
        }
        options_index = 2;
    }
    let mut stdin = None;
    if let Some(Value::Map(_)) = args.get(options_index) {
        let (input, quiet) = command_options(args.get(options_index), &mut command)?;
        stdin = input;
        let _ = quiet;
    }
    Ok(command_result(&mut command, stdin, false))
}

fn b_proc_shell(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "proc.shell")?;
    let script = text_arg(args, 0, "proc.shell")?;
    #[cfg(windows)]
    let mut command = {
        let mut command = Command::new("cmd");
        command.arg("/C").arg(&script);
        command
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut command = Command::new("sh");
        command.arg("-c").arg(&script);
        command
    };
    let mut stdin = None;
    if let Some(Value::Map(_)) = args.get(1) {
        let (input, quiet) = command_options(args.get(1), &mut command)?;
        stdin = input;
        let _ = quiet;
    }
    Ok(command_result(&mut command, stdin, false))
}

fn b_proc_which(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "proc.which")?;
    let name = text_arg(args, 0, "proc.which")?;
    let candidate = Path::new(&name);
    if candidate.components().count() > 1 {
        if candidate.is_file() {
            return Ok(Value::text(candidate.to_string_lossy().into_owned()));
        }
        return Ok(Value::Nil);
    }
    let Some(paths) = std::env::var_os("PATH") else {
        return Ok(Value::Nil);
    };
    for directory in std::env::split_paths(&paths) {
        let path = directory.join(&name);
        if path.is_file() {
            return Ok(Value::text(path.to_string_lossy().into_owned()));
        }
        #[cfg(windows)]
        for extension in ["exe", "cmd", "bat", "com"] {
            let path = directory.join(format!("{name}.{extension}"));
            if path.is_file() {
                return Ok(Value::text(path.to_string_lossy().into_owned()));
            }
        }
    }
    Ok(Value::Nil)
}

// ---------------------------------------------------------------------------
// Operating system
// ---------------------------------------------------------------------------

fn os_namespace() -> Value {
    let namespace = namespace(&[
        ("args", b_os_args),
        ("env", b_os_env),
        ("environ", b_os_environ),
        ("cwd", b_os_cwd),
        ("home", b_os_home),
        ("hostname", b_os_hostname),
        ("cpu_count", b_os_cpu_count),
    ]);
    if let Value::Map(map) = &namespace {
        let mut map = map.borrow_mut();
        map.insert("platform".into(), Value::text(std::env::consts::OS));
        map.insert("arch".into(), Value::text(std::env::consts::ARCH));
        map.insert("family".into(), Value::text(std::env::consts::FAMILY));
        map.insert("pid".into(), Value::Int(std::process::id() as i64));
        map.insert("version".into(), Value::text(crate::VERSION));
        map.insert(
            "separator".into(),
            Value::text(std::path::MAIN_SEPARATOR.to_string()),
        );
    }
    namespace
}

fn b_os_args(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "os.args")?;
    Ok(Value::list(
        vm.args.iter().cloned().map(Value::text).collect(),
    ))
}

fn b_os_env(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "os.env")?;
    let name = text_arg(args, 0, "os.env")?;
    match std::env::var(&name) {
        Ok(value) => Ok(Value::text(value)),
        Err(_) => Ok(args.get(1).cloned().unwrap_or(Value::Nil)),
    }
}

fn b_os_environ(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "os.environ")?;
    let mut map = BTreeMap::new();
    for (key, value) in std::env::vars() {
        map.insert(key, Value::text(value));
    }
    Ok(Value::map(map))
}

fn b_os_cwd(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "os.cwd")?;
    std::env::current_dir()
        .map(|path| Value::text(path.to_string_lossy().into_owned()))
        .map_err(|error| RuntimeError::new(format!("os.cwd: {error}")))
}

fn b_os_home(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "os.home")?;
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .ok_or_else(|| RuntimeError::new("os.home: home directory is not defined"))?;
    Ok(Value::text(home.to_string_lossy().into_owned()))
}

fn b_os_hostname(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "os.hostname")?;
    if let Ok(name) = std::env::var("HOSTNAME") {
        if !name.is_empty() {
            return Ok(Value::text(name));
        }
    }
    for path in ["/etc/hostname", "/proc/sys/kernel/hostname"] {
        if let Ok(name) = std::fs::read_to_string(path) {
            let name = name.trim();
            if !name.is_empty() {
                return Ok(Value::text(name.to_string()));
            }
        }
    }
    Ok(Value::Nil)
}

fn b_os_cpu_count(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "os.cpu_count")?;
    let count = std::thread::available_parallelism()
        .map(|value| value.get() as i64)
        .unwrap_or(1);
    Ok(Value::Int(count))
}
