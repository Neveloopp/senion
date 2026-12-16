use num_bigint::BigInt;
use num_traits::ToPrimitive;

use std::cell::{Cell, RefCell};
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
/// order. Small maps (the common case) are a flat sorted `Vec`, which is much
/// smaller and faster for a handful of keys; once a map grows past
/// [`SMALL_MAP`] entries it switches to a `BTreeMap` so insertions stay
/// `O(log n)` instead of shifting the whole vector.
const SMALL_MAP: usize = 16;

#[derive(Clone, Debug)]
enum MapRepr {
    Small(Vec<(String, Value)>),
    Large(BTreeMap<String, Value>),
}

impl Default for MapRepr {
    fn default() -> Self {
        MapRepr::Small(Vec::new())
    }
}

#[derive(Clone, Debug, Default)]
pub struct Map {
    repr: MapRepr,
}

/// Sorted iterator over a map's entries, over either representation.
pub enum MapIter<'a> {
    Small(std::slice::Iter<'a, (String, Value)>),
    Large(std::collections::btree_map::Iter<'a, String, Value>),
}

impl<'a> Iterator for MapIter<'a> {
    type Item = (&'a String, &'a Value);

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            MapIter::Small(iter) => iter.next().map(|(key, value)| (key, value)),
            MapIter::Large(iter) => iter.next(),
        }
    }
}

/// Mutable iterator over a map's values, over either representation.
pub enum MapValuesMut<'a> {
    Small(std::slice::IterMut<'a, (String, Value)>),
    Large(std::collections::btree_map::ValuesMut<'a, String, Value>),
}

impl<'a> Iterator for MapValuesMut<'a> {
    type Item = &'a mut Value;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            MapValuesMut::Small(iter) => iter.next().map(|(_, value)| value),
            MapValuesMut::Large(iter) => iter.next(),
        }
    }
}

/// Owning sorted iterator over a map's entries.
pub enum MapIntoIter {
    Small(std::vec::IntoIter<(String, Value)>),
    Large(std::collections::btree_map::IntoIter<String, Value>),
}

impl Iterator for MapIntoIter {
    type Item = (String, Value);

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            MapIntoIter::Small(iter) => iter.next(),
            MapIntoIter::Large(iter) => iter.next(),
        }
    }
}

impl Map {
    pub fn new() -> Map {
        Map {
            repr: MapRepr::default(),
        }
    }

    pub fn with_capacity(capacity: usize) -> Map {
        if capacity > SMALL_MAP {
            Map {
                repr: MapRepr::Large(BTreeMap::new()),
            }
        } else {
            Map {
                repr: MapRepr::Small(Vec::with_capacity(capacity)),
            }
        }
    }

    fn small_position(entries: &[(String, Value)], key: &str) -> Result<usize, usize> {
        entries.binary_search_by(|(existing, _)| existing.as_str().cmp(key))
    }

    pub fn len(&self) -> usize {
        match &self.repr {
            MapRepr::Small(entries) => entries.len(),
            MapRepr::Large(map) => map.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        match &self.repr {
            MapRepr::Small(entries) => Self::small_position(entries, key)
                .ok()
                .map(|index| &entries[index].1),
            MapRepr::Large(map) => map.get(key),
        }
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        match &mut self.repr {
            MapRepr::Small(entries) => match Self::small_position(entries, key) {
                Ok(index) => Some(&mut entries[index].1),
                Err(_) => None,
            },
            MapRepr::Large(map) => map.get_mut(key),
        }
    }

    pub fn contains_key(&self, key: &str) -> bool {
        match &self.repr {
            MapRepr::Small(entries) => Self::small_position(entries, key).is_ok(),
            MapRepr::Large(map) => map.contains_key(key),
        }
    }

    pub fn insert(&mut self, key: String, value: Value) -> Option<Value> {
        if let MapRepr::Large(map) = &mut self.repr {
            return map.insert(key, value);
        }
        let convert = if let MapRepr::Small(entries) = &mut self.repr {
            match Self::small_position(entries, &key) {
                Ok(index) => return Some(std::mem::replace(&mut entries[index].1, value)),
                Err(_) if entries.len() >= SMALL_MAP => true,
                Err(index) => {
                    entries.insert(index, (key, value));
                    return None;
                }
            }
        } else {
            false
        };
        if convert {
            let old = match std::mem::replace(&mut self.repr, MapRepr::Small(Vec::new())) {
                MapRepr::Small(entries) => entries,
                other => {
                    self.repr = other;
                    return None;
                }
            };
            let mut large: BTreeMap<String, Value> = old.into_iter().collect();
            large.insert(key, value);
            self.repr = MapRepr::Large(large);
        }
        None
    }

    pub fn remove(&mut self, key: &str) -> Option<Value> {
        match &mut self.repr {
            MapRepr::Small(entries) => Self::small_position(entries, key)
                .ok()
                .map(|index| entries.remove(index).1),
            MapRepr::Large(map) => map.remove(key),
        }
    }

    pub fn clear(&mut self) {
        self.repr = MapRepr::Small(Vec::new());
    }

    pub fn iter(&self) -> MapIter<'_> {
        match &self.repr {
            MapRepr::Small(entries) => MapIter::Small(entries.iter()),
            MapRepr::Large(map) => MapIter::Large(map.iter()),
        }
    }

    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.iter().map(|(key, _)| key)
    }

    pub fn values(&self) -> impl Iterator<Item = &Value> {
        self.iter().map(|(_, value)| value)
    }

    pub fn values_mut(&mut self) -> MapValuesMut<'_> {
        match &mut self.repr {
            MapRepr::Small(entries) => MapValuesMut::Small(entries.iter_mut()),
            MapRepr::Large(map) => MapValuesMut::Large(map.values_mut()),
        }
    }
}

impl From<BTreeMap<String, Value>> for Map {
    fn from(map: BTreeMap<String, Value>) -> Map {
        if map.len() <= SMALL_MAP {
            Map {
                repr: MapRepr::Small(map.into_iter().collect()),
            }
        } else {
            Map {
                repr: MapRepr::Large(map),
            }
        }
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
    type IntoIter = MapIntoIter;

    fn into_iter(self) -> Self::IntoIter {
        match self.repr {
            MapRepr::Small(entries) => MapIntoIter::Small(entries.into_iter()),
            MapRepr::Large(map) => MapIntoIter::Large(map.into_iter()),
        }
    }
}

impl<'a> IntoIterator for &'a Map {
    type Item = (&'a String, &'a Value);
    type IntoIter = MapIter<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// Insertion-ordered variable table. Call frames are usually tiny, so a flat
/// vector beats a tree or hash map for lookup; names are reference counted so
/// defining a parameter does not allocate a fresh string on every call.
#[derive(Clone, Debug, Default)]
pub struct Vars {
    entries: Vec<(Rc<str>, Value)>,
}

impl Vars {
    pub fn new() -> Vars {
        Vars::default()
    }

    pub fn with_capacity(capacity: usize) -> Vars {
        Vars {
            entries: Vec::with_capacity(capacity),
        }
    }

    pub fn reserve(&mut self, additional: usize) {
        self.entries.reserve(additional);
    }

    /// Append a binding to a frame that is known to be fresh.
    pub fn push(&mut self, name: Rc<str>, value: Value) {
        self.entries.push((name, value));
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn index_of(&self, key: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|(existing, _)| &**existing == key)
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.index_of(key).map(|index| &self.entries[index].1)
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        self.index_of(key)
            .map(move |index| &mut self.entries[index].1)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.index_of(key).is_some()
    }

    pub fn insert(&mut self, key: impl Into<Rc<str>>, value: Value) -> Option<Value> {
        let key = key.into();
        match self.index_of(&key) {
            Some(index) => Some(std::mem::replace(&mut self.entries[index].1, value)),
            None => {
                self.entries.push((key, value));
                None
            }
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<Value> {
        self.index_of(key).map(|index| self.entries.remove(index).1)
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn iter(&self) -> impl Iterator<Item = (&Rc<str>, &Value)> {
        self.entries.iter().map(|(key, value)| (key, value))
    }

    pub fn keys(&self) -> impl Iterator<Item = &Rc<str>> {
        self.entries.iter().map(|(key, _)| key)
    }

    pub fn values(&self) -> impl Iterator<Item = &Value> {
        self.entries.iter().map(|(_, value)| value)
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut Value> {
        self.entries.iter_mut().map(|(_, value)| value)
    }
}

pub const NO_CACHE: u64 = u64::MAX;

fn cache_parts(cached: u64) -> Option<(usize, usize)> {
    if cached == NO_CACHE {
        None
    } else {
        Some(((cached >> 32) as usize, cached as u32 as usize))
    }
}

fn env_at(env: &EnvRef, depth: usize) -> Option<EnvRef> {
    let mut cur = env.clone();
    for _ in 0..depth {
        let parent = cur.borrow().parent.clone()?;
        cur = parent;
    }
    Some(cur)
}

#[inline]
fn lookup_cached(
    env: &EnvRef,
    name: &str,
    cache: &Cell<u64>,
    count: Option<&Cell<u64>>,
) -> Option<Value> {
    if let Some((depth, index)) = cache_parts(cache.get()) {
        if depth == 0 {
            // Local caches are validated in place; new bindings are appended,
            // so an index never changes meaning.
            let borrowed = env.borrow();
            if let Some((key, value)) = borrowed.vars.entries.get(index) {
                if &**key == name {
                    return Some(value.clone());
                }
            }
        } else if depth == 1 {
            // Global functions and top-level values are one parent away from
            // every call frame; keep that path inline while it is warm.
            let borrowed = env.borrow();
            if count.is_some_and(|count| count.get() == borrowed.vars.len() as u64) {
                if let Some(parent) = borrowed.parent.as_ref() {
                    let parent = parent.borrow();
                    if let Some((key, value)) = parent.vars.entries.get(index) {
                        if &**key == name {
                            return Some(value.clone());
                        }
                    }
                }
            } else {
                return lookup_outer(env, name, cache, count, depth, index);
            }
        } else {
            return lookup_outer(env, name, cache, count, depth, index);
        }
    }
    lookup_uncached(env, name, cache, count)
}

/// Outer-cache validation (depth >= 1). Kept out of line so the local fast
/// path inlines into every variable-reading instruction.
fn lookup_outer(
    env: &EnvRef,
    name: &str,
    cache: &Cell<u64>,
    count: Option<&Cell<u64>>,
    depth: usize,
    index: usize,
) -> Option<Value> {
    // An outer lookup must yield to a local binding that appeared after the
    // cache was filled. Bindings are only appended to a frame while it runs,
    // so an unchanged length means nothing new can shadow the cached name and
    // the local scan can be skipped.
    let borrowed = env.borrow();
    let len = borrowed.vars.len() as u64;
    if count.is_none_or(|count| count.get() != len) {
        if let Some(local) = borrowed.vars.index_of(name) {
            let value = borrowed.vars.entries[local].1.clone();
            cache.set(local as u64);
            return Some(value);
        }
        if let Some(count) = count {
            count.set(len);
        }
    }
    // The parent chain is read through the immutable borrow for the common
    // depths; cloning `Rc`s here shows up in recursive calls.
    if depth == 1 {
        if let Some(parent) = borrowed.parent.as_ref() {
            let parent = parent.borrow();
            if let Some((key, value)) = parent.vars.entries.get(index) {
                if &**key == name {
                    return Some(value.clone());
                }
            }
        }
    } else if depth == 2 {
        if let Some(parent) = borrowed.parent.as_ref() {
            let parent = parent.borrow();
            if let Some(grandparent) = parent.parent.as_ref() {
                let grandparent = grandparent.borrow();
                if let Some((key, value)) = grandparent.vars.entries.get(index) {
                    if &**key == name {
                        return Some(value.clone());
                    }
                }
            }
        }
    } else if let Some(target) = env_at(env, depth) {
        let target = target.borrow();
        if let Some((key, value)) = target.vars.entries.get(index) {
            if &**key == name {
                return Some(value.clone());
            }
        }
    }
    lookup_uncached(env, name, cache, count)
}

fn lookup_uncached(
    env: &EnvRef,
    name: &str,
    cache: &Cell<u64>,
    count: Option<&Cell<u64>>,
) -> Option<Value> {
    let mut depth = 0usize;
    let mut cur = env.clone();
    loop {
        let (found, parent) = {
            let borrowed = cur.borrow();
            (borrowed.vars.index_of(name), borrowed.parent.clone())
        };
        if let Some(index) = found {
            let value = cur.borrow().vars.entries[index].1.clone();
            cache.set(((depth as u64) << 32) | (index as u64 & 0xffff_ffff));
            if let Some(count) = count {
                if depth > 0 {
                    count.set(env.borrow().vars.len() as u64);
                }
            }
            return Some(value);
        }
        cur = parent?;
        depth += 1;
    }
}

fn assign_cached(
    env: &EnvRef,
    name: &str,
    value: Value,
    cache: &Cell<u64>,
    count: Option<&Cell<u64>>,
) -> bool {
    if let Some((depth, index)) = cache_parts(cache.get()) {
        if depth == 0 {
            let mut borrowed = env.borrow_mut();
            if let Some((key, slot)) = borrowed.vars.entries.get_mut(index) {
                if &**key == name {
                    *slot = value;
                    return true;
                }
            }
        } else {
            // A newly created local binding shadows the cached outer one; the
            // length check skips the scan when the frame has not changed.
            let len = env.borrow().vars.len() as u64;
            if count.is_none_or(|count| count.get() != len) {
                let local = env.borrow().vars.index_of(name);
                if let Some(index) = local {
                    env.borrow_mut().vars.entries[index].1 = value;
                    cache.set(index as u64);
                    return true;
                }
                if let Some(count) = count {
                    count.set(len);
                }
            }
            if let Some(target) = env_at(env, depth) {
                let mut borrowed = target.borrow_mut();
                if let Some((key, slot)) = borrowed.vars.entries.get_mut(index) {
                    if &**key == name {
                        *slot = value;
                        return true;
                    }
                }
            }
        }
    }
    let mut depth = 0usize;
    let mut cur = env.clone();
    loop {
        let (found, parent) = {
            let borrowed = cur.borrow();
            (borrowed.vars.index_of(name), borrowed.parent.clone())
        };
        if let Some(index) = found {
            cur.borrow_mut().vars.entries[index].1 = value;
            cache.set(((depth as u64) << 32) | (index as u64 & 0xffff_ffff));
            if let Some(count) = count {
                if depth > 0 {
                    count.set(env.borrow().vars.len() as u64);
                }
            }
            return true;
        }
        match parent {
            Some(parent) => {
                cur = parent;
                depth += 1;
            }
            None => return false,
        }
    }
}

/// A lexical environment. Every call frame gets its own environment whose
/// parent is the closure's captured environment. Blocks do not introduce new
/// scopes (bindings are function-scoped), but loop iterations do.
#[derive(Debug)]
pub struct Env {
    pub vars: Vars,
    pub parent: Option<EnvRef>,
    /// Set when a closure captures this environment. Frames without captured
    /// closures can be dropped normally; captured frames need a cycle check
    /// before being released.
    pub captured: bool,
    /// Whether this environment is present in the VM cycle registry. Only
    /// captured environments can take part in a cycle, so registration is
    /// deferred until a closure actually captures the frame.
    pub registered: bool,
}

impl Env {
    pub fn new(parent: Option<EnvRef>) -> EnvRef {
        Self::with_capacity(parent, 0)
    }

    pub fn with_capacity(parent: Option<EnvRef>, capacity: usize) -> EnvRef {
        Rc::new(RefCell::new(Env {
            vars: Vars::with_capacity(capacity),
            parent,
            captured: false,
            registered: false,
        }))
    }

    pub fn child(parent: &EnvRef) -> EnvRef {
        Env::new(Some(parent.clone()))
    }

    pub fn get(env: &EnvRef, name: &str) -> Option<Value> {
        lookup_cached(env, name, &Cell::new(NO_CACHE), None)
    }

    #[inline]
    pub fn get_cached(env: &EnvRef, name: &str, cache: &Cell<u64>) -> Option<Value> {
        lookup_cached(env, name, cache, None)
    }

    /// Like [`Env::get_cached`], but also remembers how many local bindings the
    /// frame had when the outer cache was filled, so later lookups can skip the
    /// shadow-scan while the frame keeps its bindings stable.
    #[inline]
    pub fn get_cached2(
        env: &EnvRef,
        name: &str,
        cache: &Cell<u64>,
        count: &Cell<u64>,
    ) -> Option<Value> {
        lookup_cached(env, name, cache, Some(count))
    }

    pub fn define(env: &EnvRef, name: impl Into<Rc<str>>, value: Value) {
        let name = name.into();
        let mut env = env.borrow_mut();
        if let Some(index) = env.vars.index_of(&name) {
            env.vars.entries[index].1 = value;
        } else {
            env.vars.entries.push((name, value));
        }
    }

    /// Define or replace a binding without allocating a new `Rc<str>` when
    /// the name is already present. Loop patterns reuse the same name on every
    /// iteration and would otherwise allocate just to update the value.
    pub fn define_str(env: &EnvRef, name: &str, value: Value) {
        let mut env = env.borrow_mut();
        if let Some(index) = env.vars.index_of(name) {
            env.vars.entries[index].1 = value;
        } else {
            env.vars.entries.push((Rc::from(name), value));
        }
    }

    /// Assign to the nearest existing binding. Returns false if there is none.
    pub fn set_existing(env: &EnvRef, name: &str, value: Value) -> bool {
        assign_cached(env, name, value, &Cell::new(NO_CACHE), None)
    }

    pub fn set_cached(env: &EnvRef, name: &str, value: Value, cache: &Cell<u64>) -> bool {
        assign_cached(env, name, value, cache, None)
    }

    /// Counting variant of [`Env::set_cached`], see [`Env::get_cached2`].
    pub fn set_cached2(
        env: &EnvRef,
        name: &str,
        value: Value,
        cache: &Cell<u64>,
        count: &Cell<u64>,
    ) -> bool {
        assign_cached(env, name, value, cache, Some(count))
    }
}

#[derive(Clone)]
pub enum Value {
    Nil,
    Bool(bool),
    Int(i64),
    /// Arbitrary-precision integer. Values always fit in i64 when promoted
    /// with `bigint_value`, so `Int` remains the fast path.
    BigInt(Rc<BigInt>),
    Float(f64),
    Text(Rc<str>),
    Bytes(Rc<[u8]>),
    List(Rc<RefCell<Vec<Value>>>),
    Map(Rc<RefCell<Map>>),
    Range(Rc<RangeValue>),
    Closure(Rc<Closure>),
    Native(Rc<NativeFn>),
    /// A native function with captured state, such as `web.static(root)`.
    NativeClosure(Rc<NativeClosure>),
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

/// Upper bound for arbitrary-precision integer results. It keeps a single
/// operation from allocating gigabytes; normal programs stay far below it.
pub const MAX_BIGINT_BITS: u64 = 1_000_000;

pub fn bigint_within_limit(value: &BigInt) -> bool {
    value.bits() <= MAX_BIGINT_BITS
}

/// Normalize an arbitrary-precision integer back to the small representation
/// whenever it fits, so normal programs never pay for BigInt allocation.
pub fn bigint_value(value: BigInt) -> Value {
    match i64::try_from(&value) {
        Ok(n) => Value::Int(n),
        Err(_) => Value::BigInt(Rc::new(value)),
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

/// Native function with a captured value. Unlike a plain `NativeFn`, this can
/// carry configuration (a static root, a prefix, ...) without global state.
pub struct NativeClosure {
    pub name: &'static str,
    pub func: fn(&mut crate::vm::Vm, &[Value], &Value) -> VResult<Value>,
    pub state: Value,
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
    Bytes {
        data: Rc<[u8]>,
        index: usize,
    },
    Map {
        entries: Vec<(String, Value)>,
        index: usize,
    },
    Range {
        current: i128,
        step: i128,
        remaining: usize,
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
            Value::Bytes(data) => Ok(IterState::Bytes {
                data: data.clone(),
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
                current: r.start as i128,
                step: r.step as i128,
                remaining: r.len(),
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
            IterState::Bytes { data, index } => {
                let byte = *data.get(*index)?;
                *index += 1;
                Some(Value::Int(byte as i64))
            }
            IterState::Map { entries, index } => {
                let (k, v) = entries.get(*index)?.clone();
                *index += 1;
                Some(Value::list(vec![Value::text(k), v]))
            }
            IterState::Range {
                current,
                step,
                remaining,
            } => {
                if *remaining == 0 {
                    return None;
                }
                let value = i64::try_from(*current).ok()?;
                *current += *step;
                *remaining -= 1;
                Some(Value::Int(value))
            }
        }
    }
}

impl Value {
    pub fn text(s: impl Into<String>) -> Value {
        Value::Text(Rc::from(s.into()))
    }

    pub fn bytes(data: impl Into<Vec<u8>>) -> Value {
        Value::Bytes(Rc::from(data.into()))
    }

    pub fn bytes_from_slice(data: &[u8]) -> Value {
        Value::Bytes(Rc::from(data))
    }

    pub fn range(range: RangeValue) -> Value {
        Value::Range(Rc::new(range))
    }

    pub fn native(
        name: &'static str,
        func: fn(&mut crate::vm::Vm, &[Value]) -> VResult<Value>,
    ) -> Value {
        Value::Native(Rc::new(NativeFn { name, func }))
    }

    pub fn native_closure(
        name: &'static str,
        func: fn(&mut crate::vm::Vm, &[Value], &Value) -> VResult<Value>,
        state: Value,
    ) -> Value {
        Value::NativeClosure(Rc::new(NativeClosure { name, func, state }))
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

    /// Values that cannot contain environments or containers with closures.
    /// A caller operand stack made only of these needs no cycle-collector pin.
    #[inline]
    pub fn is_immediate(&self) -> bool {
        matches!(
            self,
            Value::Nil
                | Value::Bool(_)
                | Value::Int(_)
                | Value::BigInt(_)
                | Value::Float(_)
                | Value::Text(_)
                | Value::Bytes(_)
                | Value::Range(_)
        )
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Nil => "nil",
            Value::Bool(_) => "bool",
            Value::Int(_) | Value::BigInt(_) => "int",
            Value::Float(_) => "float",
            Value::Text(_) => "text",
            Value::Bytes(_) => "bytes",
            Value::List(_) => "list",
            Value::Map(_) => "map",
            Value::Range(_) => "range",
            Value::Closure(_) | Value::Native(_) | Value::NativeClosure(_) => "fn",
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

    /// Exact integer value for both `Int` and `BigInt`.
    pub fn as_bigint(&self) -> Option<BigInt> {
        match self {
            Value::Int(n) => Some(BigInt::from(*n)),
            Value::BigInt(n) => Some((**n).clone()),
            _ => None,
        }
    }

    /// Whether this value is an integer (small or arbitrary precision).
    pub fn is_integer(&self) -> bool {
        matches!(self, Value::Int(_) | Value::BigInt(_))
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Int(n) => Some(*n as f64),
            Value::BigInt(n) => n.to_f64(),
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

    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Value::Bytes(data) => Some(data),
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
            Value::BigInt(n) => n.to_string(),
            Value::Float(f) => format_float(*f),
            Value::Text(t) => {
                if top {
                    t.to_string()
                } else {
                    quote_text(t)
                }
            }
            Value::Bytes(data) => format!("<bytes {}>", data.len()),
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
            Value::NativeClosure(n) => format!("<native {}>", n.name),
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
            (Value::BigInt(a), Value::BigInt(b)) => a == b,
            (Value::Int(a), Value::BigInt(b)) => BigInt::from(*a) == **b,
            (Value::BigInt(a), Value::Int(b)) => **a == BigInt::from(*b),
            (Value::Float(a), Value::Float(b)) => a == b,
            (Value::Int(a), Value::Float(b)) | (Value::Float(b), Value::Int(a)) => {
                (*a as f64) == *b && b.fract() == 0.0
            }
            (Value::BigInt(a), Value::Float(b)) | (Value::Float(b), Value::BigInt(a)) => {
                b.is_finite() && b.fract() == 0.0 && a.to_f64() == Some(*b)
            }
            (Value::Text(a), Value::Text(b)) => a == b,
            (Value::Bytes(a), Value::Bytes(b)) => a.as_ref() == b.as_ref(),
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
            (Value::NativeClosure(a), Value::NativeClosure(b)) => Rc::ptr_eq(a, b),
            (Value::Iter(a), Value::Iter(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }

    pub fn compare(&self, other: &Value) -> Result<Ordering, String> {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => Ok(a.cmp(b)),
            (Value::BigInt(a), Value::BigInt(b)) => Ok(a.cmp(b)),
            (Value::Int(a), Value::BigInt(b)) => Ok(BigInt::from(*a).cmp(b)),
            (Value::BigInt(a), Value::Int(b)) => Ok(a.as_ref().cmp(&BigInt::from(*b))),
            (Value::BigInt(a), Value::Float(b)) => a
                .to_f64()
                .and_then(|a| a.partial_cmp(b))
                .ok_or_else(|| "cannot order NaN".to_string()),
            (Value::Float(a), Value::BigInt(b)) => a
                .partial_cmp(&b.to_f64().ok_or_else(|| "cannot order NaN".to_string())?)
                .ok_or_else(|| "cannot order NaN".to_string()),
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
            (Value::Bytes(a), Value::Bytes(b)) => Ok(a.as_ref().cmp(b.as_ref())),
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
            Value::Bytes(data) => String::from_utf8_lossy(data).into_owned(),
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
            Value::BigInt(n) => Ok(n.to_string()),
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
            Value::BigInt(n) => Ok(n.to_string()),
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
