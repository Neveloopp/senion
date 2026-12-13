use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::rc::Rc;

use crate::bytecode::FunctionProto;
use crate::diag::VResult;

pub type EnvRef = Rc<RefCell<Env>>;

/// Ordered string map used by Senion values.
///
/// Keys stay sorted, so iteration and JSON output match the old `BTreeMap`
/// order. A single `Vec` keeps tiny maps (the common case) much smaller than a
/// B-tree node, which matters for programs that create hundreds of thousands
/// of maps.
#[derive(Clone, Debug, Default)]
pub struct Map {
    entries: Vec<(String, Value)>,
}

impl Map {
    pub fn new() -> Map {
        Map {
            entries: Vec::new(),
        }
    }

    pub fn with_capacity(capacity: usize) -> Map {
        Map {
            entries: Vec::with_capacity(capacity),
        }
    }

    fn position(&self, key: &str) -> Result<usize, usize> {
        self.entries
            .binary_search_by(|(existing, _)| existing.as_str().cmp(key))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.position(key).ok().map(|index| &self.entries[index].1)
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        self.position(key)
            .ok()
            .map(move |index| &mut self.entries[index].1)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.position(key).is_ok()
    }

    pub fn insert(&mut self, key: String, value: Value) -> Option<Value> {
        match self.position(&key) {
            Ok(index) => Some(std::mem::replace(&mut self.entries[index].1, value)),
            Err(index) => {
                self.entries.insert(index, (key, value));
                None
            }
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<Value> {
        self.position(key)
            .ok()
            .map(|index| self.entries.remove(index).1)
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &Value)> {
        self.entries.iter().map(|(key, value)| (key, value))
    }

    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.entries.iter().map(|(key, _)| key)
    }

    pub fn values(&self) -> impl Iterator<Item = &Value> {
        self.entries.iter().map(|(_, value)| value)
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut Value> {
        self.entries.iter_mut().map(|(_, value)| value)
    }
}

impl From<BTreeMap<String, Value>> for Map {
    fn from(map: BTreeMap<String, Value>) -> Map {
        let mut out = Map::with_capacity(map.len());
        out.entries.extend(map);
        out
    }
}

impl FromIterator<(String, Value)> for Map {
    fn from_iter<T: IntoIterator<Item = (String, Value)>>(iter: T) -> Map {
        let mut out = Map::new();
        for (key, value) in iter {
            out.insert(key, value);
        }
        out
    }
}

impl Extend<(String, Value)> for Map {
    fn extend<T: IntoIterator<Item = (String, Value)>>(&mut self, iter: T) {
        for (key, value) in iter {
            self.insert(key, value);
        }
    }
}

impl IntoIterator for Map {
    type Item = (String, Value);
    type IntoIter = std::vec::IntoIter<(String, Value)>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter()
    }
}

impl<'a> IntoIterator for &'a Map {
    type Item = (&'a String, &'a Value);
    type IntoIter = std::vec::IntoIter<(&'a String, &'a Value)>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries
            .iter()
            .map(|(key, value)| (key, value))
            .collect::<Vec<_>>()
            .into_iter()
    }
}

/// A lexical environment. Every call frame gets its own environment whose
/// parent is the closure's captured environment. Blocks do not introduce new
/// scopes (bindings are function-scoped), but loop iterations do.
#[derive(Debug)]
pub struct Env {
    pub vars: BTreeMap<String, Value>,
    pub parent: Option<EnvRef>,
    /// Set when a closure captures this environment. Frames without captured
    /// closures can be dropped normally; captured frames need a cycle check
    /// before being released.
    pub captured: bool,
}

impl Env {
    pub fn new(parent: Option<EnvRef>) -> EnvRef {
        Rc::new(RefCell::new(Env {
            vars: BTreeMap::new(),
            parent,
            captured: false,
        }))
    }

    pub fn child(parent: &EnvRef) -> EnvRef {
        Env::new(Some(parent.clone()))
    }

    pub fn get(env: &EnvRef, name: &str) -> Option<Value> {
        let mut cur = Some(env.clone());
        while let Some(e) = cur {
            let borrowed = e.borrow();
            if let Some(v) = borrowed.vars.get(name) {
                return Some(v.clone());
            }
            cur = borrowed.parent.clone();
        }
        None
    }

    pub fn define(env: &EnvRef, name: impl Into<String>, value: Value) {
        env.borrow_mut().vars.insert(name.into(), value);
    }

    /// Assign to the nearest existing binding. Returns false if there is none.
    pub fn set_existing(env: &EnvRef, name: &str, value: Value) -> bool {
        let mut cur = Some(env.clone());
        while let Some(e) = cur {
            {
                let mut borrowed = e.borrow_mut();
                if borrowed.vars.contains_key(name) {
                    borrowed.vars.insert(name.to_string(), value);
                    return true;
                }
            }
            let parent = e.borrow().parent.clone();
            cur = parent;
        }
        false
    }
}

#[derive(Clone)]
pub enum Value {
    Nil,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(Rc<str>),
    List(Rc<RefCell<Vec<Value>>>),
    Map(Rc<RefCell<Map>>),
    Range(RangeValue),
    Closure(Rc<Closure>),
    Native(NativeFn),
    Iter(Rc<RefCell<IterState>>),
}

#[derive(Clone, Debug)]
pub struct RangeValue {
    pub start: i64,
    pub end: i64,
    pub inclusive: bool,
    pub step: i64,
}

impl RangeValue {
    pub fn new(start: i64, end: i64, inclusive: bool, step: i64) -> Result<Self, String> {
        if step == 0 {
            return Err("range step cannot be zero".into());
        }
        Ok(Self {
            start,
            end,
            inclusive,
            step,
        })
    }

    /// Whether the range contains no values.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Number of values in the range, computed without overflowing.
    pub fn len(&self) -> usize {
        let start = self.start as i128;
        let end = self.end as i128 + if self.inclusive { 1 } else { 0 };
        let step = self.step as i128;
        if step > 0 {
            if start >= end {
                0
            } else {
                ((end - start + step - 1) / step) as usize
            }
        } else if start <= end {
            0
        } else {
            ((start - end + (-step) - 1) / (-step)) as usize
        }
    }

    pub fn at(&self, index: usize) -> Option<i64> {
        if index >= self.len() {
            return None;
        }
        let value = self.start as i128 + index as i128 * self.step as i128;
        i64::try_from(value).ok()
    }
}

impl std::fmt::Debug for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.inspect())
    }
}

#[derive(Clone)]
pub struct Closure {
    pub proto: Rc<FunctionProto>,
    pub env: EnvRef,
    /// Function table for bytecode closures created by this function. Holding
    /// it here lets closures outlive an individual REPL snippet.
    pub protos: Rc<Vec<Rc<FunctionProto>>>,
}

#[derive(Clone, Copy)]
pub struct NativeFn {
    pub name: &'static str,
    pub func: fn(&mut crate::vm::Vm, &[Value]) -> VResult<Value>,
}

pub enum IterState {
    List {
        data: Vec<Value>,
        index: usize,
    },
    Text {
        chars: Vec<char>,
        index: usize,
    },
    Map {
        entries: Vec<(String, Value)>,
        index: usize,
    },
    Range {
        range: RangeValue,
        index: usize,
    },
}

impl IterState {
    pub fn new(value: &Value) -> Result<IterState, String> {
        match value {
            Value::List(items) => Ok(IterState::List {
                data: items.borrow().clone(),
                index: 0,
            }),
            Value::Text(text) => Ok(IterState::Text {
                chars: text.chars().collect(),
                index: 0,
            }),
            Value::Map(map) => Ok(IterState::Map {
                entries: map
                    .borrow()
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect(),
                index: 0,
            }),
            Value::Range(r) => Ok(IterState::Range {
                range: r.clone(),
                index: 0,
            }),
            other => Err(format!("{} is not iterable", other.type_name())),
        }
    }
}

impl Iterator for IterState {
    type Item = Value;

    fn next(&mut self) -> Option<Value> {
        match self {
            IterState::List { data, index } => {
                let v = data.get(*index)?.clone();
                *index += 1;
                Some(v)
            }
            IterState::Text { chars, index } => {
                let c = *chars.get(*index)?;
                *index += 1;
                Some(Value::text(c.to_string()))
            }
            IterState::Map { entries, index } => {
                let (k, v) = entries.get(*index)?.clone();
                *index += 1;
                Some(Value::list(vec![Value::text(k), v]))
            }
            IterState::Range { range, index } => {
                let n = range.at(*index)?;
                *index += 1;
                Some(Value::Int(n))
            }
        }
    }
}

impl Value {
    pub fn text(s: impl Into<String>) -> Value {
        Value::Text(Rc::from(s.into()))
    }

    pub fn list(items: Vec<Value>) -> Value {
        Value::List(Rc::new(RefCell::new(items)))
    }

    pub fn map(map: impl Into<Map>) -> Value {
        Value::Map(Rc::new(RefCell::new(map.into())))
    }

    pub fn map_from(pairs: impl IntoIterator<Item = (String, Value)>) -> Value {
        Value::map(pairs.into_iter().collect::<Map>())
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Nil => "nil",
            Value::Bool(_) => "bool",
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::Text(_) => "text",
            Value::List(_) => "list",
            Value::Map(_) => "map",
            Value::Range(_) => "range",
            Value::Closure(_) | Value::Native(_) => "fn",
            Value::Iter(_) => "iterator",
        }
    }

    pub fn truthy(&self) -> bool {
        !matches!(self, Value::Nil | Value::Bool(false))
    }

    pub fn as_int(&self) -> Option<i64> {
        match self {
            Value::Int(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Int(n) => Some(*n as f64),
            Value::Float(f) => Some(*f),
            _ => None,
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match self {
            Value::Text(t) => Some(t),
            _ => None,
        }
    }

    pub fn is_nil(&self) -> bool {
        matches!(self, Value::Nil)
    }

    /// User-facing representation. Top-level text is unquoted; nested text is
    /// quoted so structures stay unambiguous.
    pub fn show(&self) -> String {
        self.render(true, 0)
    }

    pub fn inspect(&self) -> String {
        self.render(false, 0)
    }

    fn render(&self, top: bool, depth: usize) -> String {
        if depth > 24 {
            return "...".into();
        }
        match self {
            Value::Nil => "nil".into(),
            Value::Bool(b) => b.to_string(),
            Value::Int(n) => n.to_string(),
            Value::Float(f) => format_float(*f),
            Value::Text(t) => {
                if top {
                    t.to_string()
                } else {
                    quote_text(t)
                }
            }
            Value::List(items) => {
                let items = items.borrow();
                let mut out = String::from("[");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&item.render(false, depth + 1));
                }
                out.push(']');
                out
            }
            Value::Map(map) => {
                let map = map.borrow();
                let mut out = String::from("{");
                for (i, (k, v)) in map.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    let key = if is_plain_ident(k) {
                        k.clone()
                    } else {
                        quote_text(k)
                    };
                    out.push_str(&key);
                    out.push_str(": ");
                    out.push_str(&v.render(false, depth + 1));
                }
                out.push('}');
                out
            }
            Value::Range(r) => {
                let dots = if r.inclusive { "..=" } else { ".." };
                if r.step == 1 {
                    format!("{}{}{}", r.start, dots, r.end)
                } else {
                    format!("range({}, {}, {})", r.start, r.end, r.step)
                }
            }
            Value::Closure(c) => format!("<fn {}>", c.proto.name),
            Value::Native(n) => format!("<native {}>", n.name),
            Value::Iter(_) => "<iterator>".into(),
        }
    }

    /// Equality used by `==`, list/map lookups and pattern matching.
    pub fn equals(&self, other: &Value) -> bool {
        self.equals_depth(other, 0)
    }

    fn equals_depth(&self, other: &Value, depth: usize) -> bool {
        if depth > 64 {
            return false;
        }
        match (self, other) {
            (Value::Nil, Value::Nil) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a == b,
            (Value::Int(a), Value::Float(b)) | (Value::Float(b), Value::Int(a)) => {
                (*a as f64) == *b && b.fract() == 0.0
            }
            (Value::Text(a), Value::Text(b)) => a == b,
            (Value::List(a), Value::List(b)) => {
                if Rc::ptr_eq(a, b) {
                    return true;
                }
                let a = a.borrow();
                let b = b.borrow();
                a.len() == b.len()
                    && a.iter()
                        .zip(b.iter())
                        .all(|(x, y)| x.equals_depth(y, depth + 1))
            }
            (Value::Map(a), Value::Map(b)) => {
                if Rc::ptr_eq(a, b) {
                    return true;
                }
                let a = a.borrow();
                let b = b.borrow();
                a.len() == b.len()
                    && a.iter().all(|(k, v)| {
                        b.get(k)
                            .map(|other| v.equals_depth(other, depth + 1))
                            .unwrap_or(false)
                    })
            }
            (Value::Range(a), Value::Range(b)) => {
                a.start == b.start
                    && a.end == b.end
                    && a.inclusive == b.inclusive
                    && a.step == b.step
            }
            (Value::Closure(a), Value::Closure(b)) => Rc::ptr_eq(a, b),
            (Value::Native(a), Value::Native(b)) => a.name == b.name,
            (Value::Iter(a), Value::Iter(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }

    pub fn compare(&self, other: &Value) -> Result<Ordering, String> {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => Ok(a.cmp(b)),
            (Value::Float(a), Value::Float(b)) => a
                .partial_cmp(b)
                .ok_or_else(|| "cannot order NaN".to_string()),
            (Value::Int(a), Value::Float(b)) => (*a as f64)
                .partial_cmp(b)
                .ok_or_else(|| "cannot order NaN".to_string()),
            (Value::Float(a), Value::Int(b)) => a
                .partial_cmp(&(*b as f64))
                .ok_or_else(|| "cannot order NaN".to_string()),
            (Value::Text(a), Value::Text(b)) => Ok(a.cmp(b)),
            (Value::Bool(a), Value::Bool(b)) => Ok(a.cmp(b)),
            (Value::Nil, Value::Nil) => Ok(Ordering::Equal),
            _ => Err(format!(
                "cannot compare {} with {}",
                self.type_name(),
                other.type_name()
            )),
        }
    }

    pub fn to_text(&self) -> String {
        match self {
            Value::Text(t) => t.to_string(),
            other => other.show(),
        }
    }

    /// JSON encoding for values that are representable in JSON.
    pub fn to_json(&self) -> Result<String, String> {
        self.to_json_depth(0)
    }

    fn to_json_depth(&self, depth: usize) -> Result<String, String> {
        if depth > 128 {
            return Err("value is nested too deeply to encode as JSON".into());
        }
        match self {
            Value::Nil => Ok("null".into()),
            Value::Bool(b) => Ok(b.to_string()),
            Value::Int(n) => Ok(n.to_string()),
            Value::Float(f) => {
                if f.is_finite() {
                    Ok(format_float(*f))
                } else {
                    Err("cannot encode NaN or infinity as JSON".into())
                }
            }
            Value::Text(t) => Ok(json_quote(t)),
            Value::List(items) => {
                let items = items.borrow();
                let mut out = String::from("[");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&item.to_json_depth(depth + 1)?);
                }
                out.push(']');
                Ok(out)
            }
            Value::Map(map) => {
                let map = map.borrow();
                let mut out = String::from("{");
                for (i, (k, v)) in map.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&json_quote(k));
                    out.push(':');
                    out.push_str(&v.to_json_depth(depth + 1)?);
                }
                out.push('}');
                Ok(out)
            }
            other => Err(format!("cannot encode {} as JSON", other.type_name())),
        }
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        self.to_json_pretty_depth(0)
    }

    fn to_json_pretty_depth(&self, depth: usize) -> Result<String, String> {
        if depth > 128 {
            return Err("value is nested too deeply to encode as JSON".into());
        }
        match self {
            Value::Nil => Ok("null".into()),
            Value::Bool(b) => Ok(b.to_string()),
            Value::Int(n) => Ok(n.to_string()),
            Value::Float(f) if f.is_finite() => Ok(format_float(*f)),
            Value::Float(_) => Err("cannot encode NaN or infinity as JSON".into()),
            Value::Text(t) => Ok(json_quote(t)),
            Value::List(items) => {
                let items = items.borrow();
                if items.is_empty() {
                    return Ok("[]".into());
                }
                let pad = "  ".repeat(depth + 1);
                let end = "  ".repeat(depth);
                let mut out = String::from("[\n");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(",\n");
                    }
                    out.push_str(&pad);
                    out.push_str(&item.to_json_pretty_depth(depth + 1)?);
                }
                out.push('\n');
                out.push_str(&end);
                out.push(']');
                Ok(out)
            }
            Value::Map(map) => {
                let map = map.borrow();
                if map.is_empty() {
                    return Ok("{}".into());
                }
                let pad = "  ".repeat(depth + 1);
                let end = "  ".repeat(depth);
                let mut out = String::from("{\n");
                for (i, (k, v)) in map.iter().enumerate() {
                    if i > 0 {
                        out.push_str(",\n");
                    }
                    out.push_str(&pad);
                    out.push_str(&json_quote(k));
                    out.push_str(": ");
                    out.push_str(&v.to_json_pretty_depth(depth + 1)?);
                }
                out.push('\n');
                out.push_str(&end);
                out.push('}');
                Ok(out)
            }
            other => Err(format!("cannot encode {} as JSON", other.type_name())),
        }
    }
}

pub fn format_float(f: f64) -> String {
    if f.is_nan() {
        "nan".into()
    } else if f == f64::INFINITY {
        "inf".into()
    } else if f == f64::NEG_INFINITY {
        "-inf".into()
    } else if f.fract() == 0.0 && f.abs() < 1e16 {
        format!("{f:.1}")
    } else {
        let mut s = format!("{f}");
        if s.contains('e') && !s.contains('.') {
            // Rust prints 1e20 as "100000000000000000000"; this branch is mostly
            // for completeness with unusual platforms.
            s = format!("{f:e}");
        }
        s
    }
}

pub fn quote_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{{{:x}}}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn json_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn is_plain_ident(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c == '_' || c.is_alphabetic() => {}
        _ => return false,
    }
    chars.all(|c| c == '_' || c.is_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_have_the_right_length() {
        assert_eq!(RangeValue::new(0, 4, false, 1).unwrap().len(), 4);
        assert_eq!(RangeValue::new(0, 4, true, 1).unwrap().len(), 5);
        assert_eq!(RangeValue::new(4, 0, false, -2).unwrap().len(), 2);
        assert_eq!(RangeValue::new(0, 10, false, 3).unwrap().len(), 4);
    }

    #[test]
    fn json_and_show_are_stable() {
        let v = Value::list(vec![Value::Int(1), Value::text("a\nb")]);
        assert_eq!(v.to_json().unwrap(), "[1,\"a\\nb\"]");
        assert_eq!(v.show(), "[1, \"a\\nb\"]");
    }
}
