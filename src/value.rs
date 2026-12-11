use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::rc::Rc;

use crate::ast::Block;
use crate::builtins::NativeKind;

#[derive(Clone)]
pub enum Value {
    Nil,
    Bool(bool),
    Number(f64),
    String(Rc<String>),
    List(Rc<RefCell<Vec<Value>>>),
    Map(Rc<RefCell<MapData>>),
    Function(Rc<GoonFunction>),
    Native(Rc<NativeFunction>),
    Jit(JitValue),
    Canvas(Rc<RefCell<CanvasData>>),
}

#[derive(Clone, Debug)]
pub struct CanvasData {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>, // RGBA
}

impl CanvasData {
    pub fn new(width: usize, height: usize, r: u8, g: u8, b: u8, a: u8) -> Self {
        let mut pixels = vec![0u8; width.saturating_mul(height).saturating_mul(4)];
        for px in pixels.as_chunks_mut::<4>().0.iter_mut() {
            px[0] = r;
            px[1] = g;
            px[2] = b;
            px[3] = a;
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    pub fn set_pixel(&mut self, x: i64, y: i64, r: u8, g: u8, b: u8, a: u8) {
        if x < 0 || y < 0 {
            return;
        }
        let (x, y) = (x as usize, y as usize);
        if x >= self.width || y >= self.height {
            return;
        }
        let i = (y * self.width + x) * 4;
        if a == 255 {
            self.pixels[i] = r;
            self.pixels[i + 1] = g;
            self.pixels[i + 2] = b;
            self.pixels[i + 3] = a;
        } else {
            let af = a as f32 / 255.0;
            let inv = 1.0 - af;
            self.pixels[i] = (r as f32 * af + self.pixels[i] as f32 * inv) as u8;
            self.pixels[i + 1] = (g as f32 * af + self.pixels[i + 1] as f32 * inv) as u8;
            self.pixels[i + 2] = (b as f32 * af + self.pixels[i + 2] as f32 * inv) as u8;
            self.pixels[i + 3] = 255;
        }
    }

    pub fn get_pixel(&self, x: i64, y: i64) -> Option<(u8, u8, u8, u8)> {
        if x < 0 || y < 0 {
            return None;
        }
        let (x, y) = (x as usize, y as usize);
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = (y * self.width + x) * 4;
        Some((
            self.pixels[i],
            self.pixels[i + 1],
            self.pixels[i + 2],
            self.pixels[i + 3],
        ))
    }
}

/// A JIT-compiled function: a pointer to executable x86-64 machine code plus
/// its arity. The memory is allocated with VirtualAlloc/mmap (executable) and
/// is never freed for the lifetime of the process (hot JIT compilation only
/// compiles a handful of hot functions, so the leak is bounded).
#[derive(Clone, Debug)]
pub struct JitValue {
    pub name: String,
    pub arity: usize,
    pub pointer: *mut u8,
    #[allow(dead_code)]
    pub size: usize,
}

impl Value {
    pub fn string(value: impl Into<String>) -> Self {
        Value::String(Rc::new(value.into()))
    }

    pub fn list(values: Vec<Value>) -> Self {
        Value::List(Rc::new(RefCell::new(values)))
    }

    pub fn map(entries: MapData) -> Self {
        Value::Map(Rc::new(RefCell::new(entries)))
    }
}

pub fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Nil => "nil",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::List(_) => "list",
        Value::Map(_) => "map",
        Value::Function(_) | Value::Jit(_) => "function",
        Value::Native(_) => "native",
        Value::Canvas(_) => "canvas",
    }
}

pub fn truthy(value: &Value) -> bool {
    !matches!(value, Value::Bool(false) | Value::Nil)
}

// Insertion-ordered map with O(1) lookup: `entries` keeps the order shown to
// programs, `index` maps each key to its position.
#[derive(Clone, Default)]
pub struct MapData {
    entries: Vec<(String, Value)>,
    index: HashMap<String, usize>,
}

impl MapData {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            index: HashMap::new(),
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.index
            .get(key)
            .and_then(|position| self.entries.get(*position))
            .map(|(_, value)| value)
    }

    pub fn set(&mut self, key: String, value: Value) -> Option<Value> {
        if let Some(position) = self.index.get(&key) {
            let old = std::mem::replace(&mut self.entries[*position].1, value);
            Some(old)
        } else {
            self.index.insert(key.clone(), self.entries.len());
            self.entries.push((key, value));
            None
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<Value> {
        let position = self.index.remove(key)?;
        let (_, value) = self.entries.remove(position);
        // Removing shifts every later entry; reindex them.
        for i in position..self.entries.len() {
            self.index.insert(self.entries[i].0.clone(), i);
        }
        Some(value)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.index.contains_key(key)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn keys(&self) -> Vec<String> {
        self.entries.iter().map(|(name, _)| name.clone()).collect()
    }

    pub fn values(&self) -> Vec<Value> {
        self.entries
            .iter()
            .map(|(_, value)| value.clone())
            .collect()
    }

    pub fn entries(&self) -> &[(String, Value)] {
        &self.entries
    }
}

#[derive(Clone)]
pub struct GoonFunction {
    pub name: Option<String>,
    pub params: Vec<String>,
    pub body: Block,
    pub closure: Env,
    /// Whether the body declares functions that must be hoisted. Computed
    /// once when the function value is created, not on every call.
    pub has_function_decl: bool,
    /// Bytecode for this function, when the program was compiled. Functions
    /// created by the tree-walker leave it empty and run from `body`.
    pub chunk: Option<Rc<crate::vm::Chunk>>,
}

#[derive(Clone)]
pub struct NativeFunction {
    pub name: String,
    pub kind: NativeKind,
}

#[derive(Clone)]
pub struct Env(Rc<EnvData>);

struct EnvData {
    vars: RefCell<Vec<(String, Slot)>>,
    /// Set once, when the environment is created.
    parent: Option<Env>,
}

#[derive(Clone)]
struct Slot {
    value: Value,
    mutable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetError {
    Undefined,
    Immutable,
}

impl Env {
    pub fn new_root() -> Self {
        Env(Rc::new(EnvData {
            vars: RefCell::new(Vec::new()),
            parent: None,
        }))
    }

    pub fn child(parent: &Env) -> Self {
        Self::child_with_capacity(parent, 0)
    }

    /// A child environment whose binding list is pre-sized for `capacity`
    /// definitions (function calls know their parameter count upfront).
    pub fn child_with_capacity(parent: &Env, capacity: usize) -> Self {
        Env(Rc::new(EnvData {
            vars: RefCell::new(Vec::with_capacity(capacity)),
            parent: Some(parent.clone()),
        }))
    }

    pub fn define(&self, name: impl Into<String>, value: Value, mutable: bool) {
        let name = name.into();
        let mut vars = self.0.vars.borrow_mut();
        if let Some((_, slot)) = vars.iter_mut().find(|(n, _)| *n == name) {
            *slot = Slot { value, mutable };
        } else {
            vars.push((name, Slot { value, mutable }));
        }
    }

    pub fn get(&self, name: &str) -> Option<Value> {
        self.get_slot(name).map(|(value, _)| value)
    }

    pub fn get_slot(&self, name: &str) -> Option<(Value, bool)> {
        let mut current = self.clone();
        loop {
            {
                let vars = current.0.vars.borrow();
                if let Some((_, slot)) = vars.iter().find(|(n, _)| n == name) {
                    return Some((slot.value.clone(), slot.mutable));
                }
            }
            match current.0.parent.clone() {
                Some(parent) => current = parent,
                None => return None,
            }
        }
    }

    /// Walks `depth` parent links and returns that environment.
    fn ancestor(&self, depth: u32) -> Option<Env> {
        let mut current = self.clone();
        for _ in 0..depth {
            let parent = current.0.parent.clone()?;
            current = parent;
        }
        Some(current)
    }

    fn read_slot(&self, slot: u32, name: &str) -> Option<(Value, bool)> {
        let vars = self.0.vars.borrow();
        let (bound, entry) = vars.get(slot as usize)?;
        if bound == name {
            Some((entry.value.clone(), entry.mutable))
        } else {
            None
        }
    }

    fn write_slot(&self, slot: u32, name: &str, value: Value) -> Result<(), SetError> {
        let mut vars = self.0.vars.borrow_mut();
        let (bound, entry) = vars.get_mut(slot as usize).ok_or(SetError::Undefined)?;
        if bound != name {
            return Err(SetError::Undefined);
        }
        if !entry.mutable {
            return Err(SetError::Immutable);
        }
        entry.value = value;
        Ok(())
    }

    /// Reads a statically resolved binding. The name is checked so a stale
    /// resolution falls back to the dynamic lookup instead of misbehaving.
    pub fn get_local(&self, depth: u32, slot: u32, name: &str) -> Option<Value> {
        if depth == 0 {
            return self.read_slot(slot, name).map(|(value, _)| value);
        }
        self.ancestor(depth)?.read_slot(slot, name).map(|(value, _)| value)
    }

    pub fn get_slot_local(&self, depth: u32, slot: u32, name: &str) -> Option<(Value, bool)> {
        if depth == 0 {
            return self.read_slot(slot, name);
        }
        self.ancestor(depth)?.read_slot(slot, name)
    }

    pub fn set_local(&self, depth: u32, slot: u32, name: &str, value: Value) -> Result<(), SetError> {
        if depth == 0 {
            return self.write_slot(slot, name, value);
        }
        self.ancestor(depth)
            .ok_or(SetError::Undefined)?
            .write_slot(slot, name, value)
    }

    /// True when the slot still holds exactly `other` (same string buffer).
    /// Used to prove that a compound assignment can append in place.
    pub fn same_string_local(&self, depth: u32, slot: u32, name: &str, other: &Value) -> bool {
        let mut current = self.clone();
        for _ in 0..depth {
            match current.0.parent.clone() {
                Some(parent) => current = parent,
                None => return false,
            }
        }
        let vars = current.0.vars.borrow();
        let (bound, entry) = match vars.get(slot as usize) {
            Some(pair) => pair,
            None => return false,
        };
        if bound != name {
            return false;
        }
        match (&entry.value, other) {
            (Value::String(left), Value::String(right)) => Rc::ptr_eq(left, right),
            _ => return false,
        }
    }

    /// Appends to a string binding in place (copy-on-write if it is shared).
    pub fn append_string_local(
        &self,
        depth: u32,
        slot: u32,
        name: &str,
        suffix: &str,
    ) -> Result<(), SetError> {
        let mut current = self.clone();
        for _ in 0..depth {
            current = current.0.parent.clone().ok_or(SetError::Undefined)?;
        }
        let mut vars = current.0.vars.borrow_mut();
        let (bound, entry) = vars.get_mut(slot as usize).ok_or(SetError::Undefined)?;
        if bound != name {
            return Err(SetError::Undefined);
        }
        if !entry.mutable {
            return Err(SetError::Immutable);
        }
        match &mut entry.value {
            Value::String(text) => {
                Rc::make_mut(text).push_str(suffix);
                Ok(())
            }
            _ => Err(SetError::Undefined),
        }
    }

    pub fn set(&self, name: &str, value: Value) -> Result<(), SetError> {
        let mut current = self.clone();
        let mut pending = Some(value);
        loop {
            {
                let mut vars = current.0.vars.borrow_mut();
                if let Some((_, slot)) = vars.iter_mut().find(|(n, _)| n == name) {
                    if !slot.mutable {
                        return Err(SetError::Immutable);
                    }
                    slot.value = pending.take().expect("value available");
                    return Ok(());
                }
            }
            match current.0.parent.clone() {
                Some(parent) => current = parent,
                None => return Err(SetError::Undefined),
            }
        }
    }

    pub fn visible_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut current = self.clone();
        loop {
            {
                let vars = current.0.vars.borrow();
                for (name, _) in vars.iter() {
                    if seen.insert(name.clone()) {
                        names.push(name.clone());
                    }
                }
            }
            match current.0.parent.clone() {
                Some(parent) => current = parent,
                None => return names,
            }
        }
    }

    /// The bindings defined directly in this environment, ignoring parents.
    pub fn own_bindings(&self) -> Vec<(String, Value)> {
        let vars = self.0.vars.borrow();
        vars.iter()
            .map(|(name, slot)| (name.clone(), slot.value.clone()))
            .collect()
    }
}

pub fn format_number(number: f64) -> String {
    if number.is_nan() {
        "NaN".into()
    } else if number.is_infinite() {
        if number.is_sign_positive() {
            "Infinity".into()
        } else {
            "-Infinity".into()
        }
    } else if number == 0.0 {
        "0".into()
    } else {
        format!("{}", number)
    }
}

pub fn quote_string(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            ch if (ch as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", ch as u32);
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn identifier_like(text: &str) -> bool {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) if first.is_alphabetic() || first == '_' => {}
        _ => return false,
    }
    chars.all(|ch| ch.is_alphanumeric() || ch == '_')
}

pub fn format_value(value: &Value) -> String {
    format_inner(value, false)
}

fn format_inner(value: &Value, nested: bool) -> String {
    match value {
        Value::Nil => "nil".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Number(number) => format_number(*number),
        Value::String(text) => {
            if nested {
                quote_string(text)
            } else {
                (**text).clone()
            }
        }
        Value::List(list) => {
            let list = list.borrow();
            let parts: Vec<String> = list.iter().map(|item| format_inner(item, true)).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Map(map) => {
            let map = map.borrow();
            let parts: Vec<String> = map
                .entries()
                .iter()
                .map(|(key, value)| {
                    let label = if identifier_like(key) {
                        key.clone()
                    } else {
                        quote_string(key)
                    };
                    format!("{}: {}", label, format_inner(value, true))
                })
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
        Value::Function(function) => match &function.name {
            Some(name) => format!("<function {}>", name),
            None => "<function anonymous>".into(),
        },
        Value::Native(native) => format!("<native {}>", native.name),
        Value::Jit(function) => format!("<jit {}>", function.name),
        Value::Canvas(canvas) => {
            let c = canvas.borrow();
            format!("<canvas {}x{}>", c.width, c.height)
        }
    }
}

pub fn deep_equal(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Nil, Value::Nil) => true,
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::Number(a), Value::Number(b)) => a == b,
        (Value::String(a), Value::String(b)) => a == b,
        (Value::List(a), Value::List(b)) => {
            let a = a.borrow();
            let b = b.borrow();
            a.len() == b.len()
                && a.iter()
                    .zip(b.iter())
                    .all(|(left, right)| deep_equal(left, right))
        }
        (Value::Map(a), Value::Map(b)) => {
            let a = a.borrow();
            let b = b.borrow();
            a.len() == b.len()
                && a.entries().iter().all(|(key, value)| {
                    b.get(key)
                        .map(|other| deep_equal(value, other))
                        .unwrap_or(false)
                })
        }
        (Value::Function(a), Value::Function(b)) => Rc::ptr_eq(a, b),
        (Value::Jit(a), Value::Jit(b)) => a.pointer == b.pointer,
        (Value::Native(a), Value::Native(b)) => Rc::ptr_eq(a, b),
        (Value::Canvas(a), Value::Canvas(b)) => Rc::ptr_eq(a, b),
        _ => false,
    }
}
