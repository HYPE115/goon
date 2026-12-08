//! Native code generation: a baseline JIT for straight-line numeric functions.
//!
//! [`compile`] reads a function's bytecode and emits x86-64 machine code when
//! it only uses numeric parameters, numeric constants and `+ - * /`.
//! Anything else is rejected, so the interpreter remains the reference for
//! the whole language. The code is written into an executable page and
//! called through a plain function pointer.
//!
//! This is the first slice of the native-compiler milestone: f64 values
//! only, no calls and no control flow.

use crate::value::{format_value, GoonFunction, Value};
use crate::vm::{Chunk, Op};

pub struct JitFunction {
    pub name: String,
    pub arity: usize,
    code: JitCode,
}

impl JitFunction {
    /// Calls the machine code. The caller checks the arity and that every
    /// argument is a number.
    pub fn invoke(&self, arguments: &[f64]) -> f64 {
        call(self.code.pointer, arguments)
    }
}

struct JitCode {
    pointer: *mut u8,
    size: usize,
}

impl Drop for JitCode {
    fn drop(&mut self) {
        memory::release(self.pointer, self.size);
    }
}

// ----------------------------- x86-64 emitter ------------------------------
//
// Only SSE2 scalar-double instructions are emitted:
//   movsd  xmmD, xmmS        F2 0F 10 /r
//   addsd  xmmD, xmmS        F2 0F 58 /r
//   mulsd  xmmD, xmmS        F2 0F 59 /r
//   subsd  xmmD, xmmS        F2 0F 5C /r
//   divsd  xmmD, xmmS        F2 0F 5E /r
//   movq   xmmD, rax         66 48 0F 6E /r
//   ret                     C3
// and `mov rax, imm64` (48 B8) to materialize constants.

struct Emitter {
    bytes: Vec<u8>,
}

impl Emitter {
    fn new() -> Self {
        Emitter { bytes: Vec::new() }
    }

    fn byte(&mut self, value: u8) {
        self.bytes.push(value);
    }

    fn extend(&mut self, values: &[u8]) {
        self.bytes.extend_from_slice(values);
    }

    fn movsd(&mut self, destination: u8, source: u8) {
        self.extend(&[0xF2, 0x0F, 0x10, 0xC0 | (destination << 3) | source]);
    }

    fn operation(&mut self, opcode: u8, destination: u8, source: u8) {
        self.extend(&[0xF2, 0x0F, opcode, 0xC0 | (destination << 3) | source]);
    }

    fn constant(&mut self, register: u8, value: f64) {
        let bits = value.to_bits();
        self.extend(&[0x48, 0xB8]); // mov rax, imm64
        for i in 0..8 {
            self.byte(((bits >> (i * 8)) & 0xFF) as u8);
        }
        self.extend(&[0x66, 0x48, 0x0F, 0x6E, 0xC0 | (register << 3)]); // movq xmm, rax
    }

    fn ret(&mut self) {
        self.byte(0xC3);
    }
}

// ------------------------------ compilation --------------------------------

// xmm0-3 are the expression temporaries, xmm4-7 hold the parameters. Keeping
// everything below xmm8 avoids REX prefixes in the emitter.
const PARAMETER_BASE: u8 = 4;
const TEMPORARY_COUNT: usize = 4;

fn temporary(depth: usize) -> Result<u8, String> {
    if depth >= TEMPORARY_COUNT {
        return Err("the expression is too deep for the JIT (4 temporaries)".to_string());
    }
    Ok(depth as u8)
}

fn parameter(slot: u32, offset: usize, arity: usize) -> Result<usize, String> {
    if (slot as usize) < offset {
        return Err("the function refers to its own name".to_string());
    }
    let index = slot as usize - offset;
    if index >= arity {
        return Err(format!("local slot {} is not a parameter", slot));
    }
    Ok(index)
}

fn number_constant(chunk: &Chunk, index: u32) -> Result<f64, String> {
    match &chunk.constants[index as usize] {
        Value::Number(value) => Ok(*value),
        other => Err(format!("non-numeric constant {}", format_value(other))),
    }
}

fn arithmetic(opcode: u8) -> Result<u8, String> {
    match opcode {
        0 => Ok(0x58), // add
        1 => Ok(0x5C), // sub
        2 => Ok(0x59), // mul
        3 => Ok(0x5E), // div
        _ => Err("only + - * / are supported".to_string()),
    }
}

pub fn compile(function: &GoonFunction) -> Result<JitFunction, String> {
    let chunk = match &function.chunk {
        Some(chunk) => chunk.clone(),
        None => {
            return Err(
                "the function has no bytecode (the REPL uses the tree-walker)".to_string(),
            )
        }
    };
    let arity = function.params.len();
    if arity > 4 {
        return Err("at most 4 parameters are supported".to_string());
    }
    let offset = if function.name.is_some() { 1 } else { 0 };

    let mut emitter = Emitter::new();
    // Keep the parameters in xmm4+ so expression temporaries can use xmm0-3
    // without clobbering an argument that is read later.
    for i in 0..arity {
        emitter.movsd(PARAMETER_BASE + i as u8, i as u8);
    }

    let mut depth = 0usize;
    let mut returned = false;
    for op in &chunk.code {
        match *op {
            Op::GetLocal {
                depth: 0, slot, ..
            } => {
                let index = parameter(slot, offset, arity)?;
                let register = temporary(depth)?;
                emitter.movsd(register, PARAMETER_BASE + index as u8);
                depth += 1;
            }
            Op::Constant(index) => {
                let value = number_constant(&chunk, index)?;
                let register = temporary(depth)?;
                emitter.constant(register, value);
                depth += 1;
            }
            Op::BinaryConst { op, constant } => {
                if depth == 0 {
                    return Err("the stack underflows".to_string());
                }
                let value = number_constant(&chunk, constant)?;
                let register = temporary(depth)?;
                emitter.constant(register, value);
                emitter.operation(arithmetic(op)?, depth as u8 - 1, register);
            }
            Op::BinaryLocal {
                op,
                depth: 0,
                slot,
                ..
            } => {
                if depth == 0 {
                    return Err("the stack underflows".to_string());
                }
                let index = parameter(slot, offset, arity)?;
                let register = temporary(depth)?;
                emitter.movsd(register, PARAMETER_BASE + index as u8);
                emitter.operation(arithmetic(op)?, depth as u8 - 1, register);
            }
            Op::Add | Op::Sub | Op::Mul | Op::Div => {
                if depth < 2 {
                    return Err("the stack underflows".to_string());
                }
                let opcode = match op {
                    Op::Add => 0x58,
                    Op::Sub => 0x5C,
                    Op::Mul => 0x59,
                    _ => 0x5E,
                };
                emitter.operation(opcode, depth as u8 - 2, depth as u8 - 1);
                depth -= 1;
            }
            Op::Negate => {
                if depth == 0 {
                    return Err("the stack underflows".to_string());
                }
                let register = temporary(depth)?;
                emitter.constant(register, -1.0);
                emitter.operation(0x59, depth as u8 - 1, register);
            }
            Op::Return => {
                if depth != 1 {
                    return Err("unexpected value stack at return".to_string());
                }
                emitter.movsd(0, 0);
                emitter.ret();
                returned = true;
                break;
            }
            other => {
                return Err(format!("unsupported bytecode: {:?}", other));
            }
        }
    }
    if !returned {
        return Err("the function does not end with a return".to_string());
    }

    let size = emitter.bytes.len();
    let pointer = memory::allocate(size)?;
    unsafe {
        std::ptr::copy_nonoverlapping(emitter.bytes.as_ptr(), pointer, size);
    }
    Ok(JitFunction {
        name: function
            .name
            .clone()
            .unwrap_or_else(|| "anonymous".to_string()),
        arity,
        code: JitCode { pointer, size },
    })
}

// -------------------------------- calling ----------------------------------

fn call(pointer: *mut u8, arguments: &[f64]) -> f64 {
    unsafe {
        match arguments.len() {
            0 => {
                let function: extern "C" fn() -> f64 = std::mem::transmute(pointer);
                function()
            }
            1 => {
                let function: extern "C" fn(f64) -> f64 = std::mem::transmute(pointer);
                function(arguments[0])
            }
            2 => {
                let function: extern "C" fn(f64, f64) -> f64 = std::mem::transmute(pointer);
                function(arguments[0], arguments[1])
            }
            3 => {
                let function: extern "C" fn(f64, f64, f64) -> f64 = std::mem::transmute(pointer);
                function(arguments[0], arguments[1], arguments[2])
            }
            _ => {
                let function: extern "C" fn(f64, f64, f64, f64) -> f64 =
                    std::mem::transmute(pointer);
                function(arguments[0], arguments[1], arguments[2], arguments[3])
            }
        }
    }
}

// ---------------------------- executable memory ----------------------------

#[cfg(windows)]
mod memory {
    use std::ffi::c_void;

    extern "system" {
        fn VirtualAlloc(
            address: *mut c_void,
            size: usize,
            allocation_type: u32,
            protect: u32,
        ) -> *mut c_void;
        fn VirtualFree(address: *mut c_void, size: usize, free_type: u32) -> i32;
    }

    const COMMIT_AND_RESERVE: u32 = 0x3000;
    const EXECUTE_READ_WRITE: u32 = 0x40;
    const RELEASE: u32 = 0x8000;

    pub fn allocate(size: usize) -> Result<*mut u8, String> {
        let pointer = unsafe {
            VirtualAlloc(
                std::ptr::null_mut(),
                size,
                COMMIT_AND_RESERVE,
                EXECUTE_READ_WRITE,
            )
        };
        if pointer.is_null() {
            return Err("cannot allocate executable memory".to_string());
        }
        Ok(pointer as *mut u8)
    }

    pub fn release(pointer: *mut u8, _size: usize) {
        unsafe {
            VirtualFree(pointer as *mut c_void, 0, RELEASE);
        }
    }
}

#[cfg(not(windows))]
mod memory {
    use std::ffi::c_void;

    extern "C" {
        fn mmap(
            address: *mut c_void,
            length: usize,
            protection: i32,
            flags: i32,
            descriptor: i32,
            offset: i64,
        ) -> *mut c_void;
        fn munmap(address: *mut c_void, length: usize) -> i32;
    }

    #[cfg(target_os = "macos")]
    const ANONYMOUS: i32 = 0x1000;
    #[cfg(not(target_os = "macos"))]
    const ANONYMOUS: i32 = 0x20;

    const READ_WRITE_EXECUTE: i32 = 7;
    const PRIVATE: i32 = 2;

    pub fn allocate(size: usize) -> Result<*mut u8, String> {
        let pointer = unsafe {
            mmap(
                std::ptr::null_mut(),
                size,
                READ_WRITE_EXECUTE,
                PRIVATE | ANONYMOUS,
                -1,
                0,
            )
        };
        if pointer as isize == -1 {
            return Err("cannot allocate executable memory".to_string());
        }
        Ok(pointer as *mut u8)
    }

    pub fn release(pointer: *mut u8, size: usize) {
        unsafe {
            munmap(pointer as *mut c_void, size);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    use crate::ast::Block;
    use crate::span::Span;
    use crate::value::Env;
    use crate::vm::{Chunk, Op};

    fn function(
        name: Option<&str>,
        params: &[&str],
        code: Vec<Op>,
        constants: Vec<Value>,
    ) -> GoonFunction {
        let spans = vec![Span::new(1, 1); code.len()];
        GoonFunction {
            name: name.map(|value| value.to_string()),
            params: params.iter().map(|value| value.to_string()).collect(),
            body: Block {
                stmts: Vec::new(),
                span: Span::new(1, 1),
            },
            closure: Env::new_root(),
            has_function_decl: false,
            chunk: Some(Rc::new(Chunk {
                code,
                spans,
                constants,
                functions: Vec::new(),
            })),
        }
    }

    fn local(slot: u32) -> Op {
        Op::GetLocal {
            depth: 0,
            slot,
            name: 0,
        }
    }

    #[test]
    fn adds_a_constant() {
        let target = function(
            None,
            &["x"],
            vec![local(0), Op::Constant(0), Op::Add, Op::Return],
            vec![Value::Number(1.5)],
        );
        let jit = compile(&target).expect("compiles");
        assert_eq!(jit.invoke(&[3.0]), 4.5);
    }

    #[test]
    fn divides_numbers() {
        let target = function(
            None,
            &["x"],
            vec![local(0), Op::Constant(0), Op::Div, Op::Return],
            vec![Value::Number(2.0)],
        );
        let jit = compile(&target).expect("compiles");
        assert_eq!(jit.invoke(&[7.0]), 3.5);
    }

    #[test]
    fn reads_four_parameters() {
        let target = function(
            None,
            &["a", "b", "c", "d"],
            vec![local(3), local(2), Op::Sub, Op::Return],
            Vec::new(),
        );
        let jit = compile(&target).expect("compiles");
        assert_eq!(jit.invoke(&[1.0, 2.0, 5.0, 9.0]), 4.0);
    }

    #[test]
    fn skips_the_function_name_slot() {
        let target = function(
            Some("f"),
            &["x"],
            vec![local(1), Op::Return],
            Vec::new(),
        );
        let jit = compile(&target).expect("compiles");
        assert_eq!(jit.invoke(&[5.0]), 5.0);
    }

    #[test]
    fn rejects_a_reference_to_the_function_name() {
        let target = function(Some("f"), &["x"], vec![local(0), Op::Return], Vec::new());
        assert!(compile(&target).is_err());
    }

    #[test]
    fn rejects_too_many_parameters() {
        let target = function(
            None,
            &["a", "b", "c", "d", "e"],
            vec![local(0), Op::Return],
            Vec::new(),
        );
        assert!(compile(&target).is_err());
    }

    #[test]
    fn rejects_expressions_that_are_too_deep() {
        let target = function(
            None,
            &["a", "b", "c", "d"],
            vec![
                local(0),
                local(1),
                local(2),
                local(3),
                local(0),
                Op::Add,
                Op::Add,
                Op::Add,
                Op::Add,
                Op::Return,
            ],
            Vec::new(),
        );
        assert!(compile(&target).is_err());
    }

    #[test]
    fn rejects_unsupported_instructions() {
        let mutable = function(
            None,
            &["x"],
            vec![
                Op::Constant(0),
                Op::DefineLocal {
                    name: 0,
                    mutable: true,
                },
                Op::Return,
            ],
            vec![Value::Number(1.0)],
        );
        assert!(compile(&mutable).is_err());

        let comparison = function(
            None,
            &["x"],
            vec![
                local(0),
                Op::BinaryConst {
                    op: 7, // <
                    constant: 0,
                },
                Op::Return,
            ],
            vec![Value::Number(1.0)],
        );
        assert!(compile(&comparison).is_err());

        let jump = function(
            None,
            &["x"],
            vec![Op::Jump(2), local(0), Op::Return],
            Vec::new(),
        );
        assert!(compile(&jump).is_err());
    }

    #[test]
    fn rejects_non_numeric_constants() {
        let target = function(
            None,
            &["x"],
            vec![Op::Constant(0), Op::Return],
            vec![Value::string("text")],
        );
        assert!(compile(&target).is_err());
    }

    #[test]
    fn rejects_functions_without_bytecode() {
        let mut target = function(None, &["x"], vec![local(0), Op::Return], Vec::new());
        target.chunk = None;
        assert!(compile(&target).is_err());
    }
}
