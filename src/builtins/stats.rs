//! Descriptive statistics over numeric iterables.

use std::collections::BTreeMap;

use crate::diag::{RuntimeError, VResult};
use crate::value::Value;
use crate::vm::Vm;

use super::helpers::{arity, iter_values, namespace, number_arg};
use super::Globals;

pub fn install(env: &mut Globals) {
    let stats = namespace(&[
        ("mean", b_mean),
        ("average", b_mean),
        ("median", b_median),
        ("variance", b_variance),
        ("stddev", b_stddev),
        ("percentile", b_percentile),
        ("range", b_range),
        ("summary", b_summary),
    ]);
    env.insert("stats".to_string(), stats);
}

fn numbers(value: &Value, name: &str) -> VResult<Vec<f64>> {
    let values = iter_values(value)
        .map_err(|error| RuntimeError::new(format!("{name}: {}", error.message)))?;
    let mut out = Vec::with_capacity(values.len());
    for value in values {
        let Some(number) = value.as_f64() else {
            return Err(RuntimeError::new(format!(
                "{name}: expected numbers, got {}",
                value.type_name()
            )));
        };
        if !number.is_finite() {
            return Err(RuntimeError::new(format!(
                "{name}: NaN and infinity are not supported"
            )));
        }
        out.push(number);
    }
    Ok(out)
}

fn non_empty(value: &Value, name: &str) -> VResult<Vec<f64>> {
    let values = numbers(value, name)?;
    if values.is_empty() {
        return Err(RuntimeError::new(format!(
            "{name}: needs at least one value"
        )));
    }
    Ok(values)
}

fn b_mean(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "stats.mean")?;
    let values = non_empty(&args[0], "stats.mean")?;
    Ok(Value::Float(
        values.iter().sum::<f64>() / values.len() as f64,
    ))
}

fn sorted(value: &Value, name: &str) -> VResult<Vec<f64>> {
    let mut values = non_empty(value, name)?;
    values.sort_by(|a, b| a.total_cmp(b));
    Ok(values)
}

fn b_median(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "stats.median")?;
    let values = sorted(&args[0], "stats.median")?;
    let middle = values.len() / 2;
    let median = if values.len() % 2 == 0 {
        (values[middle - 1] + values[middle]) / 2.0
    } else {
        values[middle]
    };
    Ok(Value::Float(median))
}

fn b_variance(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "stats.variance")?;
    let values = non_empty(&args[0], "stats.variance")?;
    let sample = match args.get(1) {
        None => false,
        Some(Value::Bool(value)) => *value,
        Some(other) => {
            return Err(RuntimeError::new(format!(
                "stats.variance: argument 2 must be a bool, got {}",
                other.type_name()
            )))
        }
    };
    let variance = variance(&values, sample, "stats.variance")?;
    Ok(Value::Float(variance))
}

fn variance(values: &[f64], sample: bool, name: &str) -> VResult<f64> {
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let sum = values
        .iter()
        .map(|value| {
            let delta = value - mean;
            delta * delta
        })
        .sum::<f64>();
    let divisor = if sample {
        if values.len() < 2 {
            return Err(RuntimeError::new(format!(
                "{name}: sample variance needs at least two values"
            )));
        }
        (values.len() - 1) as f64
    } else {
        values.len() as f64
    };
    Ok(sum / divisor)
}

fn b_stddev(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "stats.stddev")?;
    let values = non_empty(&args[0], "stats.stddev")?;
    let sample = match args.get(1) {
        None => false,
        Some(Value::Bool(value)) => *value,
        Some(other) => {
            return Err(RuntimeError::new(format!(
                "stats.stddev: argument 2 must be a bool, got {}",
                other.type_name()
            )))
        }
    };
    let variance = variance(&values, sample, "stats.stddev")?;
    Ok(Value::Float(variance.sqrt()))
}

fn b_percentile(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "stats.percentile")?;
    let values = sorted(&args[0], "stats.percentile")?;
    let percentile = number_arg(args, 1, "stats.percentile")?;
    if !(0.0..=100.0).contains(&percentile) {
        return Err(RuntimeError::new(
            "stats.percentile: percentile must be between 0 and 100",
        ));
    }
    Ok(Value::Float(percentile_of(&values, percentile)))
}

fn percentile_of(values: &[f64], percentile: f64) -> f64 {
    if values.len() == 1 {
        return values[0];
    }
    let rank = percentile / 100.0 * (values.len() - 1) as f64;
    let lower = rank.floor() as usize;
    let upper = rank.ceil() as usize;
    if lower == upper {
        values[lower]
    } else {
        let weight = rank - lower as f64;
        values[lower] * (1.0 - weight) + values[upper] * weight
    }
}

fn b_range(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "stats.range")?;
    let values = non_empty(&args[0], "stats.range")?;
    let min = values.iter().copied().fold(f64::INFINITY, f64::min);
    let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Ok(Value::Float(max - min))
}

fn b_summary(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "stats.summary")?;
    let values = non_empty(&args[0], "stats.summary")?;
    let mut sorted_values = values.clone();
    sorted_values.sort_by(|a, b| a.total_cmp(b));
    let count = values.len();
    let sum = values.iter().sum::<f64>();
    let mean = sum / count as f64;
    let median = if count % 2 == 0 {
        (sorted_values[count / 2 - 1] + sorted_values[count / 2]) / 2.0
    } else {
        sorted_values[count / 2]
    };
    let variance = variance(&values, false, "stats.summary")?;
    let mut map = BTreeMap::new();
    map.insert("count".into(), Value::Int(count as i64));
    map.insert("min".into(), Value::Float(sorted_values[0]));
    map.insert("max".into(), Value::Float(sorted_values[count - 1]));
    map.insert("sum".into(), Value::Float(sum));
    map.insert("mean".into(), Value::Float(mean));
    map.insert("median".into(), Value::Float(median));
    map.insert("variance".into(), Value::Float(variance));
    map.insert("stddev".into(), Value::Float(variance.sqrt()));
    Ok(Value::map(map))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentile_interpolates() {
        let values = [1.0, 2.0, 3.0, 4.0];
        assert_eq!(percentile_of(&values, 0.0), 1.0);
        assert_eq!(percentile_of(&values, 50.0), 2.5);
        assert_eq!(percentile_of(&values, 100.0), 4.0);
    }
}
