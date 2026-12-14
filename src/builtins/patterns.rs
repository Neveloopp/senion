//! Regular expressions (`regex` namespace).
//!
//! Backed by the `regex` crate: linear-time matching, no backtracking and no
//! catastrophic exponential cases. Patterns use the usual Rust syntax, with
//! numbered (`$1`) and named (`${name}`) references in replacements.

use std::collections::BTreeMap;

use regex::Regex;

use crate::diag::{RuntimeError, VResult};
use crate::value::Value;
use crate::vm::Vm;

use super::helpers::{arity, namespace, text_arg};
use super::Globals;

pub fn install(env: &mut Globals) {
    let regex = namespace(&[
        ("is_match", b_is_match),
        ("find", b_find),
        ("find_all", b_find_all),
        ("captures", b_captures),
        ("replace", b_replace),
        ("replace_first", b_replace_first),
        ("split", b_split),
    ]);
    env.insert("regex".to_string(), regex);
}

fn compile(pattern: &str) -> VResult<Regex> {
    regex::RegexBuilder::new(pattern)
        // Keep pathological patterns from consuming unbounded memory while
        // compiling; the automaton itself stays linear at match time.
        .size_limit(16 * 1024 * 1024)
        .dfa_size_limit(4 * 1024 * 1024)
        .build()
        .map_err(|error| RuntimeError::new(format!("regex: invalid pattern: {error}")))
}

fn char_index(text: &str, byte: usize) -> i64 {
    text[..byte].chars().count() as i64
}

fn match_value(text: &str, found: &regex::Match<'_>) -> Value {
    let mut map = BTreeMap::new();
    map.insert("text".into(), Value::text(found.as_str()));
    map.insert("start".into(), Value::Int(char_index(text, found.start())));
    map.insert("end".into(), Value::Int(char_index(text, found.end())));
    Value::map(map)
}

fn b_is_match(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "regex.is_match")?;
    let pattern = text_arg(args, 0, "regex.is_match")?;
    let text = text_arg(args, 1, "regex.is_match")?;
    Ok(Value::Bool(compile(&pattern)?.is_match(&text)))
}

fn b_find(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "regex.find")?;
    let pattern = text_arg(args, 0, "regex.find")?;
    let text = text_arg(args, 1, "regex.find")?;
    Ok(match compile(&pattern)?.find(&text) {
        Some(found) => match_value(&text, &found),
        None => Value::Nil,
    })
}

fn b_find_all(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "regex.find_all")?;
    let pattern = text_arg(args, 0, "regex.find_all")?;
    let text = text_arg(args, 1, "regex.find_all")?;
    let regex = compile(&pattern)?;
    Ok(Value::list(
        regex
            .find_iter(&text)
            .map(|found| match_value(&text, &found))
            .collect(),
    ))
}

fn b_captures(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "regex.captures")?;
    let pattern = text_arg(args, 0, "regex.captures")?;
    let text = text_arg(args, 1, "regex.captures")?;
    let regex = compile(&pattern)?;
    let Some(captures) = regex.captures(&text) else {
        return Ok(Value::Nil);
    };
    let mut map = BTreeMap::new();
    let full = captures.get(0).expect("group 0 always exists");
    map.insert("text".into(), Value::text(full.as_str()));
    map.insert("start".into(), Value::Int(char_index(&text, full.start())));
    map.insert("end".into(), Value::Int(char_index(&text, full.end())));
    let mut groups = Vec::with_capacity(captures.len());
    for index in 0..captures.len() {
        groups.push(match captures.get(index) {
            Some(group) => Value::text(group.as_str()),
            None => Value::Nil,
        });
    }
    map.insert("groups".into(), Value::list(groups));
    let mut named = BTreeMap::new();
    for name in regex.capture_names().flatten() {
        if let Some(group) = captures.name(name) {
            named.insert(name.to_string(), Value::text(group.as_str()));
        }
    }
    map.insert("named".into(), Value::map(named));
    Ok(Value::map(map))
}

fn b_replace(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 3, 3, "regex.replace")?;
    let pattern = text_arg(args, 0, "regex.replace")?;
    let text = text_arg(args, 1, "regex.replace")?;
    let replacement = text_arg(args, 2, "regex.replace")?;
    Ok(Value::text(
        compile(&pattern)?
            .replace_all(&text, replacement.as_str())
            .into_owned(),
    ))
}

fn b_replace_first(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 3, 3, "regex.replace_first")?;
    let pattern = text_arg(args, 0, "regex.replace_first")?;
    let text = text_arg(args, 1, "regex.replace_first")?;
    let replacement = text_arg(args, 2, "regex.replace_first")?;
    Ok(Value::text(
        compile(&pattern)?
            .replacen(&text, 1, replacement.as_str())
            .into_owned(),
    ))
}

fn b_split(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "regex.split")?;
    let pattern = text_arg(args, 0, "regex.split")?;
    let text = text_arg(args, 1, "regex.split")?;
    Ok(Value::list(
        compile(&pattern)?
            .split(&text)
            .map(|part| Value::text(part.to_string()))
            .collect(),
    ))
}
