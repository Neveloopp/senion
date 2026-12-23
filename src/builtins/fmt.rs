//! Human-readable formatting for sizes, durations, numbers and ordinals.
//!
//! The namespace is `fmt`. It is intentionally presentation-only: it never
//! changes the underlying values and works well with `log` fields and CLI
//! output.

use crate::diag::{RuntimeError, VResult};
use crate::value::Value;
use crate::vm::Vm;

use super::helpers::{
    arity, int_arg, namespace, number_arg, optional_int, optional_text, text_arg,
};
use super::Globals;

pub fn install(env: &mut Globals) {
    let fmt = namespace(&[
        ("bytes", b_bytes),
        ("duration", b_duration),
        ("number", b_number),
        ("ordinal", b_ordinal),
        ("plural", b_plural),
        ("percent", b_percent),
    ]);
    env.insert("fmt".to_string(), fmt);
}

fn b_bytes(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "fmt.bytes")?;
    let value = number_arg(args, 0, "fmt.bytes")?;
    if !value.is_finite() {
        return Err(RuntimeError::new("fmt.bytes: expected a finite number"));
    }
    let binary = match args.get(1) {
        None => true,
        Some(Value::Bool(value)) => *value,
        Some(other) => {
            return Err(RuntimeError::new(format!(
                "fmt.bytes: argument 2 must be a bool, got {}",
                other.type_name()
            )))
        }
    };
    let base = if binary { 1024.0 } else { 1000.0 };
    let units = if binary {
        ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"]
    } else {
        ["B", "kB", "MB", "GB", "TB", "PB", "EB"]
    };
    let negative = value < 0.0;
    let mut size = value.abs();
    let mut unit = 0;
    while size >= base && unit + 1 < units.len() {
        size /= base;
        unit += 1;
    }
    let number = if unit == 0 {
        format!("{size:.0}")
    } else {
        trim_decimal(format!("{size:.1}"))
    };
    Ok(Value::text(format!(
        "{}{number} {}",
        if negative { "-" } else { "" },
        units[unit]
    )))
}

fn b_duration(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "fmt.duration")?;
    let millis = int_arg(args, 0, "fmt.duration")?;
    let negative = millis < 0;
    let mut remaining = (millis as i128).unsigned_abs() as u128;
    let sign = if negative { "-" } else { "" };
    if remaining < 1_000 {
        return Ok(Value::text(format!("{sign}{remaining} ms")));
    }
    let seconds = remaining / 1_000;
    remaining %= 1_000;
    if seconds < 60 {
        let value = seconds as f64 + remaining as f64 / 1_000.0;
        return Ok(Value::text(format!(
            "{sign}{} s",
            trim_decimal(format!("{value:.1}"))
        )));
    }
    let minutes = seconds / 60;
    let seconds = seconds % 60;
    if minutes < 60 {
        return Ok(Value::text(if seconds == 0 {
            format!("{sign}{minutes} m")
        } else {
            format!("{sign}{minutes} m {seconds} s")
        }));
    }
    let hours = minutes / 60;
    let minutes = minutes % 60;
    if hours < 24 {
        return Ok(Value::text(if minutes == 0 {
            format!("{sign}{hours} h")
        } else {
            format!("{sign}{hours} h {minutes} m")
        }));
    }
    let days = hours / 24;
    let hours = hours % 24;
    Ok(Value::text(if hours == 0 {
        format!("{sign}{days} d")
    } else {
        format!("{sign}{days} d {hours} h")
    }))
}

fn b_number(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "fmt.number")?;
    let separator = optional_text(args, 1).unwrap_or_else(|| ",".into());
    let text = match &args[0] {
        Value::Int(_) | Value::BigInt(_) | Value::Float(_) => args[0].show(),
        other => {
            return Err(RuntimeError::new(format!(
                "fmt.number: expected a number, got {}",
                other.type_name()
            )))
        }
    };
    if text.contains('e') || text.contains('E') {
        return Ok(Value::text(text));
    }
    Ok(Value::text(group_digits(&text, &separator)))
}

fn b_ordinal(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "fmt.ordinal")?;
    let value = int_arg(args, 0, "fmt.ordinal")?;
    let suffix = if (11..=13).contains(&(value.unsigned_abs() % 100)) {
        "th"
    } else {
        match value.unsigned_abs() % 10 {
            1 => "st",
            2 => "nd",
            3 => "rd",
            _ => "th",
        }
    };
    Ok(Value::text(format!("{value}{suffix}")))
}

fn b_plural(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "fmt.plural")?;
    let count = number_arg(args, 0, "fmt.plural")?;
    let singular = text_arg(args, 1, "fmt.plural")?;
    let plural = optional_text(args, 2).unwrap_or_else(|| format!("{singular}s"));
    Ok(Value::text(if count.abs() == 1.0 {
        singular
    } else {
        plural
    }))
}

fn b_percent(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "fmt.percent")?;
    let value = number_arg(args, 0, "fmt.percent")?;
    if !value.is_finite() {
        return Err(RuntimeError::new("fmt.percent: expected a finite number"));
    }
    let fixed = optional_int(args, 1);
    let digits = fixed.unwrap_or(1);
    if !(0..=10).contains(&digits) {
        return Err(RuntimeError::new(
            "fmt.percent: decimals must be between 0 and 10",
        ));
    }
    let text = format!("{:.*}", digits as usize, value * 100.0);
    let text = if fixed.is_some() {
        text
    } else {
        trim_decimal(text)
    };
    Ok(Value::text(format!("{text}%")))
}

fn trim_decimal(text: String) -> String {
    if let Some(stripped) = text.strip_suffix(".0") {
        stripped.to_string()
    } else {
        text
    }
}

fn group_digits(text: &str, separator: &str) -> String {
    let (sign, body) = match text.strip_prefix('-') {
        Some(body) => ("-", body),
        None => ("", text),
    };
    let (integer, fraction) = match body.split_once('.') {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (body, None),
    };
    let mut grouped = String::with_capacity(integer.len() + integer.len() / 3 + sign.len());
    grouped.push_str(sign);
    let offset = integer.len() % 3;
    for (index, c) in integer.chars().enumerate() {
        if index > 0 && index % 3 == offset && !separator.is_empty() {
            grouped.push_str(separator);
        }
        grouped.push(c);
    }
    if let Some(fraction) = fraction {
        grouped.push('.');
        grouped.push_str(fraction);
    }
    grouped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_numbers() {
        assert_eq!(group_digits("1234567", ","), "1,234,567");
        assert_eq!(group_digits("-1234", " "), "-1 234");
        assert_eq!(group_digits("1234.5", ","), "1,234.5");
        assert_eq!(group_digits("12", ""), "12");
    }

    #[test]
    fn trims_decimals() {
        assert_eq!(trim_decimal("1.5".into()), "1.5");
        assert_eq!(trim_decimal("2.0".into()), "2");
    }
}
