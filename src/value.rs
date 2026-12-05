use std::cell::RefCell;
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
        Value::Function(_) => "function",
        Value::Native(_) => "native",
        Value::Canvas(_) => "canvas",
    }
}

pub fn truthy(value: &Value) -> bool {
    !matches!(value, Value::Bool(false) | Value::Nil)
}

#[derive(Clone, Default)]
pub struct MapData {
    entries: Vec<(String, Value)>,
}

impl MapData {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.entries
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    pub fn set(&mut self, key: String, value: Value) -> Option<Value> {
        if let Some((_, slot)) = self.entries.iter_mut().find(|(name, _)| *name == key) {
            let old = std::mem::replace(slot, value);
            Some(old)
        } else {
            self.entries.push((key, value));
            None
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<Value> {
        if let Some(index) = self.entries.iter().position(|(name, _)| name == key) {
            Some(self.entries.remove(index).1)
        } else {
            None
        }
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.entries.iter().any(|(name, _)| name == key)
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
}

#[derive(Clone)]
pub struct NativeFunction {
    pub name: String,
    pub kind: NativeKind,
}

#[derive(Clone)]
pub struct Env(Rc<RefCell<EnvData>>);

struct EnvData {
    vars: Vec<(String, Slot)>,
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
        Env(Rc::new(RefCell::new(EnvData {
            vars: Vec::new(),
            parent: None,
        })))
    }

    pub fn child(parent: &Env) -> Self {
        Env(Rc::new(RefCell::new(EnvData {
            vars: Vec::new(),
            parent: Some(parent.clone()),
        })))
    }

    pub fn define(&self, name: impl Into<String>, value: Value, mutable: bool) {
        let name = name.into();
        let mut data = self.0.borrow_mut();
        if let Some((_, slot)) = data.vars.iter_mut().find(|(n, _)| *n == name) {
            *slot = Slot { value, mutable };
        } else {
            data.vars.push((name, Slot { value, mutable }));
        }
    }

    pub fn get(&self, name: &str) -> Option<Value> {
        self.get_slot(name).map(|(value, _)| value)
    }

    pub fn get_slot(&self, name: &str) -> Option<(Value, bool)> {
        let mut current = Some(self.clone());
        while let Some(env) = current {
            let found = {
                let data = env.0.borrow();
                data.vars
                    .iter()
                    .find(|(n, _)| n == name)
                    .map(|(_, slot)| (slot.value.clone(), slot.mutable))
            };
            if let Some(slot) = found {
                return Some(slot);
            }
            current = env.0.borrow().parent.clone();
        }
        None
    }

    pub fn set(&self, name: &str, value: Value) -> Result<(), SetError> {
        let mut current = Some(self.clone());
        let mut pending = Some(value);
        while let Some(env) = current {
            let mut data = env.0.borrow_mut();
            if let Some((_, slot)) = data.vars.iter_mut().find(|(n, _)| n == name) {
                if !slot.mutable {
                    return Err(SetError::Immutable);
                }
                slot.value = pending.take().expect("value available");
                return Ok(());
            }
            current = data.parent.clone();
        }
        Err(SetError::Undefined)
    }

    pub fn visible_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut current = Some(self.clone());
        while let Some(env) = current {
            let data = env.0.borrow();
            for (name, _) in &data.vars {
                if seen.insert(name.clone()) {
                    names.push(name.clone());
                }
            }
            current = data.parent.clone();
        }
        names
    }

    /// The bindings defined directly in this environment, ignoring parents.
    pub fn own_bindings(&self) -> Vec<(String, Value)> {
        let data = self.0.borrow();
        data.vars
            .iter()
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
        (Value::Native(a), Value::Native(b)) => Rc::ptr_eq(a, b),
        (Value::Canvas(a), Value::Canvas(b)) => Rc::ptr_eq(a, b),
        _ => false,
    }
}
