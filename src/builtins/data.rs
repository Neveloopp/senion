//! JSON, CSV and small map helpers.

use std::collections::{BTreeMap, BTreeSet};

use crate::diag::{RuntimeError, VResult};
use crate::value::{IterState, Value};
use crate::vm::Vm;

use super::helpers::{arity, native, namespace, optional_text, text_arg};
use super::Globals;

pub fn install(env: &mut Globals) {
    let json = namespace(&[
        ("parse", b_json_parse),
        ("decode", b_json_parse),
        ("encode", b_json_encode),
        ("stringify", b_json_encode),
        ("pretty", b_json_pretty),
        ("read", b_json_read),
        ("write", b_json_write),
    ]);
    let csv = namespace(&[
        ("parse", b_csv_parse),
        ("decode", b_csv_parse),
        ("encode", b_csv_encode),
        ("records", b_csv_records),
        ("parse_records", b_csv_records),
        ("encode_records", b_csv_encode_records),
        ("read", b_csv_read),
        ("write", b_csv_write),
    ]);
    let maps = namespace(&[
        ("new", b_map_new),
        ("from_pairs", b_map_new),
        ("to_pairs", b_map_to_pairs),
        ("copy", b_map_copy),
    ]);
    let globals: &[(&'static str, super::Native)] = &[
        ("json_parse", b_json_parse),
        ("json_encode", b_json_encode),
        ("csv_parse", b_csv_parse),
        ("csv_encode", b_csv_encode),
    ];
    env.insert("json".into(), json);
    env.insert("csv".into(), csv);
    env.insert("maps".into(), maps);
    for (name, func) in globals {
        env.insert((*name).to_string(), native(name, *func));
    }
}

// ---------------------------------------------------------------------------
// JSON
// ---------------------------------------------------------------------------

fn b_json_parse(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "json.parse")?;
    let text = text_arg(args, 0, "json.parse")?;
    crate::json::decode(&text)
        .map_err(|error| RuntimeError::new(format!("json.parse: {error}")))
}

fn b_json_encode(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "json.encode")?;
    let pretty = args.get(1).map(Value::truthy).unwrap_or(false);
    let encoded = if pretty {
        args[0].to_json_pretty()
    } else {
        args[0].to_json()
    }
    .map_err(|error| RuntimeError::new(format!("json.encode: {error}")))?;
    Ok(Value::text(encoded))
}

fn b_json_pretty(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "json.pretty")?;
    args[0]
        .to_json_pretty()
        .map(Value::text)
        .map_err(|error| RuntimeError::new(format!("json.pretty: {error}")))
}

fn b_json_read(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "json.read")?;
    let path = text_arg(args, 0, "json.read")?;
    let text = std::fs::read_to_string(&path)
        .map_err(|error| RuntimeError::new(format!("json.read: could not read {path}: {error}")))?;
    crate::json::decode(&text)
        .map_err(|error| RuntimeError::new(format!("json.read: {path}: {error}")))
}

fn b_json_write(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "json.write")?;
    let path = text_arg(args, 0, "json.write")?;
    let pretty = args.get(2).map(Value::truthy).unwrap_or(true);
    let encoded = if pretty {
        args[1].to_json_pretty()
    } else {
        args[1].to_json()
    }
    .map_err(|error| RuntimeError::new(format!("json.write: {error}")))?;
    std::fs::write(&path, format!("{encoded}\n"))
        .map_err(|error| RuntimeError::new(format!("json.write: could not write {path}: {error}")))?;
    Ok(Value::text(path))
}

// ---------------------------------------------------------------------------
// CSV
// ---------------------------------------------------------------------------

fn delimiter(args: &[Value], index: usize, name: &str) -> VResult<char> {
    match optional_text(args, index) {
        None => Ok(','),
        Some(text) => {
            let mut chars = text.chars();
            let Some(c) = chars.next() else {
                return Err(RuntimeError::new(format!("{name}: delimiter cannot be empty")));
            };
            if chars.next().is_some() {
                return Err(RuntimeError::new(format!(
                    "{name}: delimiter must be a single character"
                )));
            }
            if c == '"' || c == '\r' || c == '\n' {
                return Err(RuntimeError::new(format!(
                    "{name}: delimiter cannot be a quote or newline"
                )));
            }
            Ok(c)
        }
    }
}

fn parse_csv(text: &str, delimiter: char) -> Result<Vec<Vec<String>>, String> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        if c == '"' && field.is_empty() {
            in_quotes = true;
        } else if c == delimiter {
            row.push(std::mem::take(&mut field));
        } else if c == '\n' {
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
        } else if c == '\r' {
            if chars.peek() != Some(&'\n') {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
        } else {
            field.push(c);
        }
    }
    if in_quotes {
        return Err("unterminated quoted field".into());
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    Ok(rows)
}

fn csv_rows(value: &Value, name: &str) -> VResult<Vec<Vec<Value>>> {
    let mut records = IterState::new(value)
        .map_err(|error| RuntimeError::new(format!("{name}: {error}")))?;
    let mut rows = Vec::new();
    while let Some(record) = records.next() {
        let mut fields = IterState::new(&record)
            .map_err(|error| RuntimeError::new(format!("{name}: row is not iterable: {error}")))?;
        let mut row = Vec::new();
        while let Some(field) = fields.next() {
            row.push(field);
        }
        rows.push(row);
    }
    Ok(rows)
}

fn csv_field(value: &Value) -> String {
    match value {
        Value::Nil => String::new(),
        other => other.to_text(),
    }
}

fn encode_csv(rows: &[Vec<Value>], delimiter: char) -> String {
    let mut out = String::new();
    for (row_index, row) in rows.iter().enumerate() {
        if row_index > 0 {
            out.push('\n');
        }
        for (field_index, value) in row.iter().enumerate() {
            if field_index > 0 {
                out.push(delimiter);
            }
            let field = csv_field(value);
            if field.contains(delimiter)
                || field.contains('"')
                || field.contains('\n')
                || field.contains('\r')
            {
                out.push('"');
                out.push_str(&field.replace('"', "\"\""));
                out.push('"');
            } else {
                out.push_str(&field);
            }
        }
    }
    out
}

fn b_csv_parse(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "csv.parse")?;
    let text = text_arg(args, 0, "csv.parse")?;
    let delimiter = delimiter(args, 1, "csv.parse")?;
    let rows = parse_csv(&text, delimiter)
        .map_err(|error| RuntimeError::new(format!("csv.parse: {error}")))?;
    Ok(Value::list(
        rows.into_iter()
            .map(|row| {
                Value::list(
                    row.into_iter()
                        .map(Value::text)
                        .collect::<Vec<Value>>(),
                )
            })
            .collect(),
    ))
}

fn b_csv_encode(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "csv.encode")?;
    let delimiter = delimiter(args, 1, "csv.encode")?;
    let rows = csv_rows(&args[0], "csv.encode")?;
    Ok(Value::text(encode_csv(&rows, delimiter)))
}

fn b_csv_records(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "csv.records")?;
    let text = text_arg(args, 0, "csv.records")?;
    let delimiter = delimiter(args, 1, "csv.records")?;
    let rows = parse_csv(&text, delimiter)
        .map_err(|error| RuntimeError::new(format!("csv.records: {error}")))?;
    let mut rows = rows.into_iter();
    let Some(headers) = rows.next() else {
        return Ok(Value::list(Vec::new()));
    };
    let mut out = Vec::new();
    for row in rows {
        let mut map = BTreeMap::new();
        for (index, header) in headers.iter().enumerate() {
            map.insert(
                header.clone(),
                row.get(index)
                    .map(|field| Value::text(field.clone()))
                    .unwrap_or(Value::Nil),
            );
        }
        out.push(Value::map(map));
    }
    Ok(Value::list(out))
}

fn b_csv_encode_records(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "csv.encode_records")?;
    let delimiter = delimiter(args, 1, "csv.encode_records")?;
    let mut records = IterState::new(&args[0])
        .map_err(|error| RuntimeError::new(format!("csv.encode_records: {error}")))?;
    let mut rows: Vec<BTreeMap<String, Value>> = Vec::new();
    let mut headers: BTreeSet<String> = BTreeSet::new();
    while let Some(record) = records.next() {
        let Value::Map(map) = record else {
            return Err(RuntimeError::new(
                "csv.encode_records: every record must be a map",
            ));
        };
        let map = map.borrow().clone();
        headers.extend(map.keys().cloned());
        rows.push(map);
    }
    let headers: Vec<String> = headers.into_iter().collect();
    let mut out_rows: Vec<Vec<Value>> = Vec::new();
    out_rows.push(headers.iter().cloned().map(Value::text).collect());
    for row in rows {
        out_rows.push(
            headers
                .iter()
                .map(|header| row.get(header).cloned().unwrap_or(Value::Nil))
                .collect(),
        );
    }
    Ok(Value::text(encode_csv(&out_rows, delimiter)))
}

fn b_csv_read(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "csv.read")?;
    let path = text_arg(args, 0, "csv.read")?;
    let text = std::fs::read_to_string(&path)
        .map_err(|error| RuntimeError::new(format!("csv.read: could not read {path}: {error}")))?;
    let delimiter = delimiter(args, 1, "csv.read")?;
    let rows = parse_csv(&text, delimiter)
        .map_err(|error| RuntimeError::new(format!("csv.read: {error}")))?;
    Ok(Value::list(
        rows.into_iter()
            .map(|row| {
                Value::list(
                    row.into_iter()
                        .map(Value::text)
                        .collect::<Vec<Value>>(),
                )
            })
            .collect(),
    ))
}

fn b_csv_write(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "csv.write")?;
    let path = text_arg(args, 0, "csv.write")?;
    let delimiter = delimiter(args, 2, "csv.write")?;
    let rows = csv_rows(&args[1], "csv.write")?;
    let encoded = encode_csv(&rows, delimiter);
    std::fs::write(&path, encoded)
        .map_err(|error| RuntimeError::new(format!("csv.write: could not write {path}: {error}")))?;
    Ok(Value::text(path))
}

// ---------------------------------------------------------------------------
// Maps
// ---------------------------------------------------------------------------

fn b_map_new(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 1, "maps.new")?;
    let Some(pairs) = args.first() else {
        return Ok(Value::map(BTreeMap::new()));
    };
    let mut iterator = IterState::new(pairs)
        .map_err(|error| RuntimeError::new(format!("maps.new: {error}")))?;
    let mut map = BTreeMap::new();
    while let Some(pair) = iterator.next() {
        let Value::List(pair) = pair else {
            return Err(RuntimeError::new("maps.new: every item must be a [key, value] pair"));
        };
        let pair = pair.borrow();
        if pair.len() != 2 {
            return Err(RuntimeError::new("maps.new: every pair must have two items"));
        }
        map.insert(pair[0].to_text(), pair[1].clone());
    }
    Ok(Value::map(map))
}

fn b_map_to_pairs(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "maps.to_pairs")?;
    let Value::Map(map) = &args[0] else {
        return Err(RuntimeError::new("maps.to_pairs: expected a map"));
    };
    Ok(Value::list(
        map.borrow()
            .iter()
            .map(|(key, value)| Value::list(vec![Value::text(key.clone()), value.clone()]))
            .collect(),
    ))
}

fn b_map_copy(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "maps.copy")?;
    let Value::Map(map) = &args[0] else {
        return Err(RuntimeError::new("maps.copy: expected a map"));
    };
    Ok(Value::map(map.borrow().clone()))
}
