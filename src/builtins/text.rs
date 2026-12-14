//! Text helpers (`text` namespace and convenient globals).

use crate::diag::{RuntimeError, VResult};
use crate::value::{IterState, Value};
use crate::vm::Vm;

use super::helpers::{arity, int_arg, namespace, native, optional_int, optional_text, text_arg};
use super::Globals;

pub fn install(env: &mut Globals) {
    let text = namespace(&[
        ("split", b_split),
        ("lines", b_lines),
        ("words", b_words),
        ("join", b_join),
        ("trim", b_trim),
        ("trim_start", b_trim_start),
        ("trim_end", b_trim_end),
        ("upper", b_upper),
        ("lower", b_lower),
        ("capitalize", b_capitalize),
        ("title", b_title),
        ("replace", b_replace),
        ("replace_first", b_replace_first),
        ("starts_with", b_starts_with),
        ("ends_with", b_ends_with),
        ("contains", b_text_contains),
        ("index_of", b_index_of),
        ("last_index_of", b_last_index_of),
        ("count", b_text_count),
        ("slice", b_slice),
        ("chars", b_chars),
        ("bytes_len", b_bytes_len),
        ("repeat", b_repeat),
        ("pad_left", b_pad_left),
        ("pad_right", b_pad_right),
        ("center", b_center),
        ("ord", b_ord),
        ("chr", b_chr),
        ("escape_html", b_escape_html),
        ("unescape_html", b_unescape_html),
        ("is_blank", b_is_blank),
        ("format", b_format),
    ]);
    let globals: &[(&'static str, super::Native)] = &[
        ("split", b_split),
        ("lines", b_lines),
        ("words", b_words),
        ("join", b_join),
        ("trim", b_trim),
        ("strip", b_trim),
        ("trim_start", b_trim_start),
        ("trim_end", b_trim_end),
        ("upper", b_upper),
        ("lower", b_lower),
        ("capitalize", b_capitalize),
        ("title", b_title),
        ("replace", b_replace),
        ("starts_with", b_starts_with),
        ("ends_with", b_ends_with),
        ("contains", b_contains_generic),
        ("index_of", b_index_of),
        ("last_index_of", b_last_index_of),
        ("slice", b_slice),
        ("chars", b_chars),
        ("repeat", b_repeat),
        ("pad_left", b_pad_left),
        ("pad_right", b_pad_right),
        ("ord", b_ord),
        ("chr", b_chr),
        ("format", b_format),
    ];
    env.insert("text".to_string(), text);
    for (name, func) in globals {
        env.insert((*name).to_string(), native(name, *func));
    }
}

fn b_split(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "text.split")?;
    let text = text_arg(args, 0, "text.split")?;
    let parts: Vec<Value> = match optional_text(args, 1) {
        None => text
            .split_whitespace()
            .map(|part| Value::text(part.to_string()))
            .collect(),
        Some(sep) if sep.is_empty() => text.chars().map(|c| Value::text(c.to_string())).collect(),
        Some(sep) => text
            .split(sep.as_str())
            .map(|part| Value::text(part.to_string()))
            .collect(),
    };
    Ok(Value::list(parts))
}

fn b_lines(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "text.lines")?;
    let text = text_arg(args, 0, "text.lines")?;
    Ok(Value::list(
        text.lines()
            .map(|line| Value::text(line.to_string()))
            .collect(),
    ))
}

fn b_words(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "text.words")?;
    let text = text_arg(args, 0, "text.words")?;
    Ok(Value::list(
        text.split_whitespace()
            .map(|word| Value::text(word.to_string()))
            .collect(),
    ))
}

fn b_join(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "text.join")?;
    let separator = optional_text(args, 1).unwrap_or_default();
    let iterator = IterState::new(&args[0])
        .map_err(|error| RuntimeError::new(format!("text.join: {error}")))?;
    let mut parts = Vec::new();
    for value in iterator {
        parts.push(value.to_text());
    }
    Ok(Value::text(parts.join(&separator)))
}

fn b_trim(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "text.trim")?;
    let text = text_arg(args, 0, "text.trim")?;
    match optional_text(args, 1) {
        Some(chars) => Ok(Value::text(
            text.trim_matches(|c| chars.contains(c)).to_string(),
        )),
        None => Ok(Value::text(text.trim().to_string())),
    }
}

fn b_trim_start(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "text.trim_start")?;
    let text = text_arg(args, 0, "text.trim_start")?;
    match optional_text(args, 1) {
        Some(chars) => Ok(Value::text(
            text.trim_start_matches(|c| chars.contains(c)).to_string(),
        )),
        None => Ok(Value::text(text.trim_start().to_string())),
    }
}

fn b_trim_end(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "text.trim_end")?;
    let text = text_arg(args, 0, "text.trim_end")?;
    match optional_text(args, 1) {
        Some(chars) => Ok(Value::text(
            text.trim_end_matches(|c| chars.contains(c)).to_string(),
        )),
        None => Ok(Value::text(text.trim_end().to_string())),
    }
}

fn b_upper(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "text.upper")?;
    Ok(Value::text(text_arg(args, 0, "text.upper")?.to_uppercase()))
}

fn b_lower(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "text.lower")?;
    Ok(Value::text(text_arg(args, 0, "text.lower")?.to_lowercase()))
}

fn b_capitalize(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "text.capitalize")?;
    let text = text_arg(args, 0, "text.capitalize")?;
    let mut chars = text.chars();
    let out = match chars.next() {
        None => String::new(),
        Some(first) => {
            let mut out: String = first.to_uppercase().collect();
            out.push_str(&chars.as_str().to_lowercase());
            out
        }
    };
    Ok(Value::text(out))
}

fn b_title(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "text.title")?;
    let text = text_arg(args, 0, "text.title")?;
    let mut out = String::new();
    let mut start_of_word = true;
    for c in text.chars() {
        if c.is_alphanumeric() {
            if start_of_word {
                out.extend(c.to_uppercase());
            } else {
                out.extend(c.to_lowercase());
            }
            start_of_word = false;
        } else {
            out.push(c);
            start_of_word = true;
        }
    }
    Ok(Value::text(out))
}

fn b_replace(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 3, 3, "text.replace")?;
    let text = text_arg(args, 0, "text.replace")?;
    let from = text_arg(args, 1, "text.replace")?;
    let to = text_arg(args, 2, "text.replace")?;
    if from.is_empty() {
        return Err(RuntimeError::new(
            "text.replace: the search text cannot be empty",
        ));
    }
    Ok(Value::text(text.replace(from.as_str(), to.as_str())))
}

fn b_replace_first(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 3, 3, "text.replace_first")?;
    let text = text_arg(args, 0, "text.replace_first")?;
    let from = text_arg(args, 1, "text.replace_first")?;
    let to = text_arg(args, 2, "text.replace_first")?;
    if from.is_empty() {
        return Err(RuntimeError::new(
            "text.replace_first: the search text cannot be empty",
        ));
    }
    Ok(Value::text(text.replacen(from.as_str(), to.as_str(), 1)))
}

fn b_starts_with(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "text.starts_with")?;
    let text = text_arg(args, 0, "text.starts_with")?;
    let prefix = text_arg(args, 1, "text.starts_with")?;
    Ok(Value::Bool(text.starts_with(&prefix)))
}

fn b_ends_with(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "text.ends_with")?;
    let text = text_arg(args, 0, "text.ends_with")?;
    let suffix = text_arg(args, 1, "text.ends_with")?;
    Ok(Value::Bool(text.ends_with(&suffix)))
}

fn b_text_contains(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "text.contains")?;
    let text = text_arg(args, 0, "text.contains")?;
    let needle = text_arg(args, 1, "text.contains")?;
    Ok(Value::Bool(text.contains(&needle)))
}

fn char_start(text: &str, start: usize) -> Option<usize> {
    if start == 0 {
        return Some(0);
    }
    text.char_indices()
        .nth(start)
        .map(|(index, _)| index)
        .or_else(|| {
            if start == text.chars().count() {
                Some(text.len())
            } else {
                None
            }
        })
}

fn b_index_of(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "text.index_of")?;
    let text = text_arg(args, 0, "text.index_of")?;
    let needle = text_arg(args, 1, "text.index_of")?;
    let start_chars = optional_int(args, 2).unwrap_or(0).max(0) as usize;
    let Some(start_byte) = char_start(&text, start_chars) else {
        return Ok(Value::Int(-1));
    };
    match text[start_byte..].find(&needle) {
        Some(offset) => {
            let index = text[..start_byte + offset].chars().count() as i64;
            Ok(Value::Int(index))
        }
        None => Ok(Value::Int(-1)),
    }
}

fn b_last_index_of(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "text.last_index_of")?;
    let text = text_arg(args, 0, "text.last_index_of")?;
    let needle = text_arg(args, 1, "text.last_index_of")?;
    match text.rfind(&needle) {
        Some(offset) => Ok(Value::Int(text[..offset].chars().count() as i64)),
        None => Ok(Value::Int(-1)),
    }
}

fn b_text_count(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "text.count")?;
    let text = text_arg(args, 0, "text.count")?;
    let needle = text_arg(args, 1, "text.count")?;
    if needle.is_empty() {
        return Err(RuntimeError::new(
            "text.count: the search text cannot be empty",
        ));
    }
    Ok(Value::Int(text.matches(needle.as_str()).count() as i64))
}

fn slice_range(length: usize, start: Option<i64>, end: Option<i64>) -> (usize, usize) {
    let fix = |value: i64| -> usize {
        if value < 0 {
            (length as i64 + value).clamp(0, length as i64) as usize
        } else {
            value.clamp(0, length as i64) as usize
        }
    };
    let start = start.map(fix).unwrap_or(0);
    let end = end.map(fix).unwrap_or(length);
    (start.min(length), end.min(length).max(start.min(length)))
}

fn b_slice(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "text.slice")?;
    let start = int_arg(args, 1, "text.slice").ok();
    let end = optional_int(args, 2);
    if start.is_none() && !matches!(args[1], Value::Nil) {
        return Err(RuntimeError::new("slice: start must be an integer or nil"));
    }
    match &args[0] {
        Value::Text(text) => {
            let chars: Vec<char> = text.chars().collect();
            let (from, to) = slice_range(chars.len(), start, end);
            Ok(Value::text(chars[from..to].iter().collect::<String>()))
        }
        Value::List(items) => {
            let items = items.borrow();
            let (from, to) = slice_range(items.len(), start, end);
            Ok(Value::list(items[from..to].to_vec()))
        }
        other => Err(RuntimeError::new(format!(
            "slice: cannot slice {}",
            other.type_name()
        ))),
    }
}

fn b_chars(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "text.chars")?;
    let text = text_arg(args, 0, "text.chars")?;
    Ok(Value::list(
        text.chars().map(|c| Value::text(c.to_string())).collect(),
    ))
}

fn b_bytes_len(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "text.bytes_len")?;
    Ok(Value::Int(text_arg(args, 0, "text.bytes_len")?.len() as i64))
}

fn b_repeat(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "text.repeat")?;
    let text = text_arg(args, 0, "text.repeat")?;
    let count = optional_int(args, 1)
        .ok_or_else(|| RuntimeError::new("text.repeat: count must be an integer"))?;
    let count = count.max(0) as usize;
    if text.len().saturating_mul(count) > 64 * 1024 * 1024 {
        return Err(RuntimeError::new("text.repeat: result is too large"));
    }
    Ok(Value::text(text.repeat(count)))
}

fn fill_char(args: &[Value], index: usize, name: &str) -> VResult<char> {
    match optional_text(args, index) {
        None => Ok(' '),
        Some(fill) => {
            let mut chars = fill.chars();
            let Some(c) = chars.next() else {
                return Err(RuntimeError::new(format!(
                    "{name}: fill text cannot be empty"
                )));
            };
            if chars.next().is_some() {
                return Err(RuntimeError::new(format!(
                    "{name}: fill must be a single character"
                )));
            }
            Ok(c)
        }
    }
}

fn b_pad_left(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "text.pad_left")?;
    let text = text_arg(args, 0, "text.pad_left")?;
    let width = optional_int(args, 1)
        .ok_or_else(|| RuntimeError::new("text.pad_left: width must be an integer"))?
        .max(0) as usize;
    let fill = fill_char(args, 2, "text.pad_left")?;
    let length = text.chars().count();
    if length >= width {
        return Ok(Value::text(text));
    }
    Ok(Value::text(format!(
        "{}{}",
        fill.to_string().repeat(width - length),
        text
    )))
}

fn b_pad_right(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "text.pad_right")?;
    let text = text_arg(args, 0, "text.pad_right")?;
    let width = optional_int(args, 1)
        .ok_or_else(|| RuntimeError::new("text.pad_right: width must be an integer"))?
        .max(0) as usize;
    let fill = fill_char(args, 2, "text.pad_right")?;
    let length = text.chars().count();
    if length >= width {
        return Ok(Value::text(text));
    }
    Ok(Value::text(format!(
        "{}{}",
        text,
        fill.to_string().repeat(width - length)
    )))
}

fn b_center(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "text.center")?;
    let text = text_arg(args, 0, "text.center")?;
    let width = optional_int(args, 1)
        .ok_or_else(|| RuntimeError::new("text.center: width must be an integer"))?
        .max(0) as usize;
    let fill = fill_char(args, 2, "text.center")?;
    let length = text.chars().count();
    if length >= width {
        return Ok(Value::text(text));
    }
    let total = width - length;
    let left = total / 2;
    let right = total - left;
    Ok(Value::text(format!(
        "{}{}{}",
        fill.to_string().repeat(left),
        text,
        fill.to_string().repeat(right)
    )))
}

fn b_ord(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "text.ord")?;
    let text = text_arg(args, 0, "text.ord")?;
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Ok(Value::Int(c as i64)),
        (None, None) => Err(RuntimeError::new("text.ord: expected one character")),
        _ => Err(RuntimeError::new(
            "text.ord: expected exactly one character",
        )),
    }
}

fn b_chr(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "text.chr")?;
    let code = int_arg(args, 0, "text.chr")?;
    if !(0..=0x10FFFF).contains(&code) {
        return Err(RuntimeError::new("text.chr: code point is out of range"));
    }
    match char::from_u32(code as u32) {
        Some(c) => Ok(Value::text(c.to_string())),
        None => Err(RuntimeError::new("text.chr: invalid Unicode code point")),
    }
}

fn b_escape_html(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "text.escape_html")?;
    let text = text_arg(args, 0, "text.escape_html")?;
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    Ok(Value::text(out))
}

fn b_unescape_html(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "text.unescape_html")?;
    let text = text_arg(args, 0, "text.unescape_html")?;
    Ok(Value::text(
        text.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&amp;", "&"),
    ))
}

fn b_is_blank(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "text.is_blank")?;
    Ok(Value::Bool(
        text_arg(args, 0, "text.is_blank")?.trim().is_empty(),
    ))
}

fn b_contains_generic(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "contains")?;
    let found = match &args[0] {
        Value::Text(text) => args[1]
            .as_text()
            .map(|needle| text.contains(needle))
            .unwrap_or(false),
        Value::List(items) => items.borrow().iter().any(|item| item.equals(&args[1])),
        Value::Map(map) => args[1]
            .as_text()
            .map(|key| map.borrow().contains_key(key))
            .unwrap_or(false),
        other => {
            return Err(RuntimeError::new(format!(
                "contains: {} is not a collection",
                other.type_name()
            )))
        }
    };
    Ok(Value::Bool(found))
}

/// `format`/`text.format`: `{}`, `{0}` and `{name}` placeholders.
///
/// Values are rendered with `Value::to_text`, the same conversion used by
/// string interpolation, so both paths always produce identical text.
fn b_format(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, usize::MAX, "format")?;
    let template = text_arg(args, 0, "format")?;
    let values = &args[1..];
    let mut out = String::with_capacity(template.len());
    let mut chars = template.chars().peekable();
    let mut next = 0usize;
    while let Some(ch) = chars.next() {
        match ch {
            '{' => {
                if chars.peek() == Some(&'{') {
                    chars.next();
                    out.push('{');
                    continue;
                }
                let mut name = String::new();
                let mut closed = false;
                for ch in chars.by_ref() {
                    if ch == '}' {
                        closed = true;
                        break;
                    }
                    name.push(ch);
                }
                if !closed {
                    return Err(RuntimeError::new(
                        "format: unterminated `{` placeholder",
                    ));
                }
                let value = if name.is_empty() {
                    let value = values.get(next).cloned().ok_or_else(|| {
                        RuntimeError::new(format!(
                            "format: missing argument {} for `{{}}`",
                            next + 1
                        ))
                    })?;
                    next += 1;
                    value
                } else if name.chars().all(|c| c.is_ascii_digit()) {
                    let index: usize = name.parse().map_err(|_| {
                        RuntimeError::new("format: positional placeholder is too large")
                    })?;
                    values.get(index).cloned().ok_or_else(|| {
                        RuntimeError::new(format!(
                            "format: missing argument {} for `{{{index}}}`",
                            index + 1
                        ))
                    })?
                } else {
                    lookup_named(values, &name).ok_or_else(|| {
                        RuntimeError::new(format!("format: no value for `{{{name}}}`"))
                    })?
                };
                out.push_str(&value.to_text());
            }
            '}' => {
                if chars.peek() == Some(&'}') {
                    chars.next();
                    out.push('}');
                } else {
                    return Err(RuntimeError::new(
                        "format: `}` without a matching `{` (use `}}` for a literal)",
                    ));
                }
            }
            other => out.push(other),
        }
    }
    Ok(Value::text(out))
}

fn lookup_named(values: &[Value], name: &str) -> Option<Value> {
    for value in values.iter().rev() {
        if let Value::Map(map) = value {
            if let Some(found) = map.borrow().get(name) {
                return Some(found.clone());
            }
        }
    }
    None
}
