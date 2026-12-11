//! Native code generation: a baseline JIT for numeric GOON functions.
//!
//! [`compile`] reads a function's bytecode and emits x86-64 machine code when
//! it only uses numeric parameters, numeric constants and `+ - * / %` plus
//! comparisons and control flow. Anything else is rejected, so the interpreter
//! remains the reference for the whole language.
//!
//! The code is written into an executable page and called through a plain
//! function pointer. Returns an f64 (GOON booleans are 1.0 / 0.0).

use crate::value::{format_value, GoonFunction, JitValue, Value};
use crate::vm::{Chunk, Op};

// ----------------------------- x86-64 emitter ------------------------------
//
// Only SSE2 scalar-double instructions are emitted:
//   movsd  xmmD, xmmS        F2 0F 10 /r
//   addsd  xmmD, xmmS        F2 0F 58 /r
//   mulsd  xmmD, xmmS        F2 0F 59 /r
//   subsd  xmmD, xmmS        F2 0F 5C /r
//   divsd  xmmD, xmmS        F2 0F 5E /r
//   ucomisd xmmD, xmmS       66 0F 2E /r   (compare, set flags)
//   movq   xmmD, rax         66 48 0F 6E /r
//   jmp rel32                E9
//   je rel32                 74 / 0F 84
//   jne rel32                75 / 0F 85
//   jb rel32                 72 / 0F 82
//   jbe rel32                76 / 0F 86
//   ja rel32                 77 / 0F 87
//   jae rel32                73 / 0F 83
//   ret                     C3
// and `mov rax, imm64` (48 B8) to materialize constants.

struct Emitter {
    bytes: Vec<u8>,
    /// Pending forward jumps: (position_in_bytes, jump_kind, target_label)
    pending: Vec<(usize, JumpKind, usize)>,
    /// Resolved label addresses: label -> byte offset
    labels: Vec<Option<usize>>,
    /// Stack depth seen for each label, to reject inconsistent bytecode.
    label_depths: Vec<Option<usize>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum JumpKind {
    Jmp,
    Je,
    Jne,
    Jb,
    Jbe,
    Ja,
    Jae,
}

impl Emitter {
    fn new() -> Self {
        Emitter {
            bytes: Vec::new(),
            pending: Vec::new(),
            labels: Vec::new(),
            label_depths: Vec::new(),
        }
    }

    fn byte(&mut self, value: u8) {
        self.bytes.push(value);
    }

    fn extend(&mut self, values: &[u8]) {
        self.bytes.extend_from_slice(values);
    }

    fn current_offset(&self) -> usize {
        self.bytes.len()
    }

    /// Declare a label and return its id. The label is resolved when `bind`
    /// is called at that position.
    fn declare_label(&mut self) -> usize {
        self.labels.push(None);
        self.label_depths.push(None);
        self.labels.len() - 1
    }

    /// Bind the most recent position to `label`, checking that every path
    /// reaches it with the same stack depth.
    fn bind_label(&mut self, label: usize, depth: usize) -> Result<(), String> {
        match self.label_depths[label] {
            None => self.label_depths[label] = Some(depth),
            Some(expected) if expected == depth => {}
            Some(expected) => {
                return Err(format!(
                    "inconsistent stack depth at a jump target ({} vs {})",
                    expected, depth
                ))
            }
        }
        self.labels[label] = Some(self.current_offset());
        Ok(())
    }

    /// Emit a jump to `label` with `kind`, recording the stack depth the
    /// target expects. Returns an error when another path disagrees.
    fn emit_jump(&mut self, kind: JumpKind, label: usize, depth: usize) -> Result<(), String> {
        match self.label_depths[label] {
            None => self.label_depths[label] = Some(depth),
            Some(expected) if expected == depth => {}
            Some(expected) => {
                return Err(format!(
                    "inconsistent stack depth at a jump target ({} vs {})",
                    expected, depth
                ))
            }
        }
        let pos = self.current_offset();
        match kind {
            JumpKind::Jmp => self.extend(&[0xE9, 0, 0, 0, 0]),
            JumpKind::Je => self.extend(&[0x0F, 0x84, 0, 0, 0, 0]),
            JumpKind::Jne => self.extend(&[0x0F, 0x85, 0, 0, 0, 0]),
            JumpKind::Jb => self.extend(&[0x0F, 0x82, 0, 0, 0, 0]),
            JumpKind::Jbe => self.extend(&[0x0F, 0x86, 0, 0, 0, 0]),
            JumpKind::Ja => self.extend(&[0x0F, 0x87, 0, 0, 0, 0]),
            JumpKind::Jae => self.extend(&[0x0F, 0x83, 0, 0, 0, 0]),
        }
        self.pending.push((pos, kind, label));
        Ok(())
    }

    /// Resolve all pending jumps now that all labels are bound.
    fn resolve_jumps(&mut self) {
        for (pos, kind, label) in self.pending.iter() {
            let target = self.labels[*label].expect("unbound label");
            let offset = target as isize - (*pos as isize) - match kind {
                JumpKind::Jmp => 5,
                _ => 6,
            } as isize;
            let bytes = offset.to_le_bytes();
            match kind {
                JumpKind::Jmp => {
                    self.bytes[*pos + 1] = bytes[0];
                    self.bytes[*pos + 2] = bytes[1];
                    self.bytes[*pos + 3] = bytes[2];
                    self.bytes[*pos + 4] = bytes[3];
                }
                _ => {
                    self.bytes[*pos + 2] = bytes[0];
                    self.bytes[*pos + 3] = bytes[1];
                    self.bytes[*pos + 4] = bytes[2];
                    self.bytes[*pos + 5] = bytes[3];
                }
            }
        }
    }

    fn movsd(&mut self, destination: u8, source: u8) {
        self.extend(&[0xF2, 0x0F, 0x10, 0xC0 | (destination << 3) | source]);
    }

    fn operation(&mut self, opcode: u8, destination: u8, source: u8) {
        self.extend(&[0xF2, 0x0F, opcode, 0xC0 | (destination << 3) | source]);
    }

    fn ucomisd(&mut self, destination: u8, source: u8) {
        self.extend(&[0x66, 0x0F, 0x2E, 0xC0 | (destination << 3) | source]);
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

// xmm0-2 are the expression temporaries, xmm3 is the for-range loop variable,
// and xmm4-7 hold parameters and locals. Keeping everything below xmm8 avoids
// REX prefixes in the emitter.
const PARAMETER_BASE: u8 = 4;
const TEMPORARY_COUNT: usize = 3;

fn temporary(depth: usize) -> Result<u8, String> {
    if depth >= TEMPORARY_COUNT {
        return Err("the expression is too deep for the JIT (4 temporaries)".to_string());
    }
    Ok(depth as u8)
}

// Resolves a frame slot to its xmm register: parameters live in xmm4+, and
// locals in the free registers right after them.
fn slot_register(slot: u32, offset: usize, arity: usize, locals: &[u8]) -> Result<u8, String> {
    if (slot as usize) < offset {
        return Err("the function refers to its own name".to_string());
    }
    let index = slot as usize - offset;
    if index < arity {
        return Ok(PARAMETER_BASE + index as u8);
    }
    let local = index - arity;
    if local >= locals.len() {
        return Err(format!("local slot {} is not defined yet", slot));
    }
    Ok(locals[local])
}

fn number_constant(chunk: &Chunk, index: u32) -> Result<f64, String> {
    match &chunk.constants[index as usize] {
        Value::Number(value) => Ok(*value),
        other => Err(format!("non-numeric constant {}", format_value(other))),
    }
}

fn jump_targets(op: Op) -> Vec<usize> {
    match op {
        Op::Jump(target)
        | Op::JumpIfFalse(target)
        | Op::JumpIfFalseKeep(target)
        | Op::JumpIfTrueKeep(target)
        | Op::IterNext(target) => vec![target as usize],
        Op::CompareConstJump { target, .. } | Op::CompareLocalJump { target, .. } => {
            vec![target as usize]
        }
        Op::ForRangeInit { body, .. } => vec![body as usize],
        Op::ForRangeNext {
            body, end_target, ..
        } => vec![body as usize, end_target as usize],
        _ => Vec::new(),
    }
}

/// Register dedicated to the `for range` loop variable in the JIT.
const LOOP_VAR_REG: u8 = 3; // xmm3

pub(crate) fn arithmetic(opcode: u8) -> Result<u8, String> {
    match opcode {
        0 => Ok(0x58), // add
        1 => Ok(0x5C), // sub
        2 => Ok(0x59), // mul
        3 => Ok(0x5E), // div
        _ => Err("only + - * / are supported".to_string()),
    }
}

/// Compiles a resolved function into x86-64 machine code.
pub fn compile(function: &GoonFunction) -> Result<JitValue, String> {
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
    // Declare a label for every instruction that is a jump target, so forward
    // jumps can be resolved after the whole function is emitted.
    let mut targets: Vec<Option<usize>> = vec![None; chunk.code.len()];
    for op in chunk.code.iter() {
        for target in jump_targets(*op) {
            if target >= chunk.code.len() {
                return Err(format!("jump target {} is out of range", target));
            }
            if targets[target].is_none() {
                targets[target] = Some(emitter.declare_label());
            }
        }
    }

    // Keep the parameters in xmm4+ so expression temporaries can use xmm0-3
    // without clobbering an argument that is read later.
    for i in 0..arity {
        emitter.movsd(PARAMETER_BASE + i as u8, i as u8);
    }

    let mut depth = 0usize;
    let mut returned = false;
    let mut locals: Vec<u8> = Vec::new();
    for (ip, op) in chunk.code.iter().enumerate() {
        // Bind the label for this instruction if it is a jump target.
        if let Some(label) = targets[ip] {
            emitter.bind_label(label, depth)?;
        }

        match *op {
            Op::GetLocal {
                depth: 0, slot, ..
            } => {
                let source = slot_register(slot, offset, arity, &locals)?;
                let register = temporary(depth)?;
                emitter.movsd(register, source);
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
                let source = slot_register(slot, offset, arity, &locals)?;
                let register = temporary(depth)?;
                emitter.movsd(register, source);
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
            Op::Mod => {
                if depth < 2 {
                    return Err("the stack underflows".to_string());
                }
                // xmm[depth-2] = xmm[depth-2] % xmm[depth-1]
                // Compute via: quotient = trunc(dividend / divisor);
                //              remainder = dividend - quotient * divisor
                let reg_dividend = depth as u8 - 2;
                let reg_divisor = depth as u8 - 1;
                let reg_quotient = temporary(depth)?;
                emitter.movsd(reg_quotient, reg_dividend);
                emitter.operation(0x5E, reg_quotient, reg_divisor); // divsd
                emitter.extend(&[0x66, 0x0F, 0x3A, 0x0B, 0xC0 | (reg_quotient << 3) | reg_quotient, 0x00]); // roundsd xmm, xmm, 0 (truncate)
                emitter.operation(0x59, reg_quotient, reg_divisor); // mulsd
                emitter.operation(0x5C, reg_dividend, reg_quotient); // subsd
                depth -= 1;
            }
            Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge => {
                if depth < 2 {
                    return Err("the stack underflows".to_string());
                }
                // Compare xmm[depth-2] vs xmm[depth-1], set xmm[depth-2] = 1.0 or 0.0
                let reg_left = depth as u8 - 2;
                let reg_right = depth as u8 - 1;
                emitter.ucomisd(reg_left, reg_right);
                // Emit a conditional jump: if condition is false, skip the "set 1.0"
                let skip_label = emitter.declare_label();
                let kind = match op {
                    Op::Eq => JumpKind::Jne,
                    Op::Ne => JumpKind::Je,
                    Op::Lt => JumpKind::Jae,   // not (left < right) => left >= right
                    Op::Le => JumpKind::Ja,    // not (left <= right) => left > right
                    Op::Gt => JumpKind::Jbe,   // not (left > right) => left <= right
                    Op::Ge => JumpKind::Jb,    // not (left >= right) => left < right
                    _ => unreachable!(),
                };
                emitter.emit_jump(kind, skip_label, depth)?;
                // Condition true: xmm[left] = 1.0
                emitter.constant(reg_left, 1.0);
                let end_label = emitter.declare_label();
                emitter.emit_jump(JumpKind::Jmp, end_label, depth)?;
                // Condition false: xmm[left] = 0.0
                emitter.bind_label(skip_label, depth)?;
                emitter.constant(reg_left, 0.0);
                emitter.bind_label(end_label, depth)?;
                depth -= 1;
            }
            Op::Not => {
                if depth == 0 {
                    return Err("the stack underflows".to_string());
                }
                let reg = depth as u8 - 1;
                let zero_reg = temporary(depth)?;
                emitter.constant(zero_reg, 0.0);
                emitter.ucomisd(reg, zero_reg);
                let skip_label = emitter.declare_label();
                emitter.emit_jump(JumpKind::Jne, skip_label, depth)?; // if reg != 0, skip setting 1
                emitter.constant(reg, 1.0);
                let end_label = emitter.declare_label();
                emitter.emit_jump(JumpKind::Jmp, end_label, depth)?;
                emitter.bind_label(skip_label, depth)?;
                emitter.constant(reg, 0.0);
                emitter.bind_label(end_label, depth)?;
            }
            Op::Negate => {
                if depth == 0 {
                    return Err("the stack underflows".to_string());
                }
                let register = temporary(depth)?;
                emitter.constant(register, -1.0);
                emitter.operation(0x59, depth as u8 - 1, register);
            }
            Op::Jump(target) => {
                emitter.emit_jump(JumpKind::Jmp, targets[target as usize].unwrap(), depth)?;
            }
            Op::JumpIfFalse(target) => {
                if depth == 0 {
                    return Err("the stack underflows".to_string());
                }
                // Compare xmm[depth-1] with 0.0; jump if equal (value == 0.0 = false)
                let zero_reg = temporary(depth)?;
                emitter.constant(zero_reg, 0.0);
                emitter.ucomisd(depth as u8 - 1, zero_reg);
                emitter.emit_jump(
                    JumpKind::Je,
                    targets[target as usize].unwrap(),
                    depth - 1,
                )?;
                depth -= 1;
            }
            Op::JumpIfFalseKeep(target) => {
                // Keep value on stack: compare top with 0.0, jump if zero
                let zero_reg = temporary(depth)?;
                emitter.constant(zero_reg, 0.0);
                emitter.ucomisd(depth as u8 - 1, zero_reg);
                emitter.emit_jump(JumpKind::Je, targets[target as usize].unwrap(), depth)?;
            }
            Op::JumpIfTrueKeep(target) => {
                let zero_reg = temporary(depth)?;
                emitter.constant(zero_reg, 0.0);
                emitter.ucomisd(depth as u8 - 1, zero_reg);
                emitter.emit_jump(JumpKind::Jne, targets[target as usize].unwrap(), depth)?;
            }
            Op::ForRangeInit {
                depth: _,
                slot: _,
                name: _,
                start: _,
                end,
                step: _,
                body,
            } => {
                if depth == 0 {
                    return Err("for range: stack underflow".to_string());
                }
                // start is at the top of the expression stack; copy it to the loop var register.
                emitter.movsd(LOOP_VAR_REG, depth as u8 - 1);
                depth -= 1; // consume start from the expression stack
                // Load end constant and compare: loop_var < end ?
                let end_val = number_constant(&chunk, end)?;
                let end_reg = temporary(depth)?;
                emitter.constant(end_reg, end_val);
                emitter.ucomisd(LOOP_VAR_REG, end_reg);
                emitter.emit_jump(JumpKind::Jb, targets[body as usize].unwrap(), depth)?;
                // If not less, fall through (ForRangeNext follows and jumps to end_target).
            }
            Op::ForRangeNext {
                depth: _,
                slot: _,
                name: _,
                end,
                step,
                body,
                end_target,
            } => {
                // Load step constant and add to loop var.
                let step_val = number_constant(&chunk, step)?;
                let step_reg = temporary(depth)?;
                emitter.constant(step_reg, step_val);
                emitter.operation(0x58, LOOP_VAR_REG, step_reg); // addsd loop_var += step
                // Load end constant and compare: loop_var < end ?
                let end_val = number_constant(&chunk, end)?;
                let end_reg = temporary(depth)?;
                emitter.constant(end_reg, end_val);
                emitter.ucomisd(LOOP_VAR_REG, end_reg);
                emitter.emit_jump(JumpKind::Jb, targets[body as usize].unwrap(), depth)?;
                emitter.emit_jump(
                    JumpKind::Jmp,
                    targets[end_target as usize].unwrap(),
                    depth,
                )?;
            }
            Op::Return => {
                if depth != 1 {
                    return Err("unexpected value stack at return".to_string());
                }
                emitter.ret();
                returned = true;
                depth = 0;
            }
            Op::DefineLocal { .. } => {
                if depth == 0 {
                    return Err("define local: stack underflow".to_string());
                }
                let register = PARAMETER_BASE + arity as u8 + locals.len() as u8;
                if register > 7 {
                    return Err("too many parameters and locals for the JIT".to_string());
                }
                emitter.movsd(register, depth as u8 - 1);
                locals.push(register);
                depth -= 1;
            }
            Op::SetLocal { depth: 0, slot, .. } => {
                if depth == 0 {
                    return Err("set local: stack underflow".to_string());
                }
                let register = slot_register(slot, offset, arity, &locals)?;
                emitter.movsd(register, depth as u8 - 1);
                depth -= 1;
            }
            Op::Call(_)
            | Op::Closure(_)
            | Op::BuildList(_)
            | Op::BuildMap(_)
            | Op::GetIndex
            | Op::SetIndex
            | Op::IterInit
            | Op::IterNext(_)
            | Op::EnterScope
            | Op::ExitScope
            | Op::SetGlobal(_)
            | Op::GetGlobal(_)
            | Op::Pop
            | Op::Dup2 => {
                return Err(format!("unsupported bytecode for JIT: {:?}", op));
            }
            other => {
                return Err(format!("unsupported bytecode for JIT: {:?}", other));
            }
        }
    }
    if !returned {
        return Err("the function does not end with a return".to_string());
    }

    emitter.resolve_jumps();

    let size = emitter.bytes.len();
    let pointer = memory::allocate(size)?;
    unsafe {
        std::ptr::copy_nonoverlapping(emitter.bytes.as_ptr(), pointer, size);
    }
    Ok(JitValue {
        name: function
            .name
            .clone()
            .unwrap_or_else(|| "anonymous".to_string()),
        arity,
        pointer,
        size,
    })
}

// -------------------------------- calling ----------------------------------

pub(crate) fn call(pointer: *mut u8, arguments: &[f64]) -> f64 {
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
                let function: extern "C" fn(f64, f64, f64) -> f64 =
                    std::mem::transmute(pointer);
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
        #[allow(dead_code)]
        fn VirtualFree(address: *mut c_void, size: usize, free_type: u32) -> i32;
    }

    const COMMIT_AND_RESERVE: u32 = 0x3000;
    const EXECUTE_READ_WRITE: u32 = 0x40;
    #[allow(dead_code)]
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

    #[allow(dead_code)]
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
        fn munmap(address: *mut c_void, size: usize) -> i32;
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

    #[allow(dead_code)]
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
        assert_eq!(call(jit.pointer, &[3.0]), 4.5);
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
        assert_eq!(call(jit.pointer, &[7.0]), 3.5);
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
        assert_eq!(call(jit.pointer, &[1.0, 2.0, 5.0, 9.0]), 4.0);
    }

    #[test]
    fn skips_the_function_name_slot() {
        let target = function(Some("f"), &["x"], vec![local(1), Op::Return], Vec::new());
        let jit = compile(&target).expect("compiles");
        assert_eq!(call(jit.pointer, &[5.0]), 5.0);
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

    #[test]
    fn compiles_a_loop_with_jumps() {
        // function(x) { let i = 0; while (i < x) { i = i + 1; }; return i; }
        // Slot 0 is the parameter x; slot 1 is the first local, i.
        let mut code = Vec::new();
        let mut constants = Vec::new();
        code.push(Op::Constant(constants.len() as u32)); // 0.0
        constants.push(Value::Number(0.0));
        code.push(Op::DefineLocal { name: 0, mutable: true });
        let loop_label = code.len();
        code.push(local(1)); // i
        code.push(local(0)); // x
        code.push(Op::Lt);
        let exit_label = code.len();
        code.push(Op::JumpIfFalse(0)); // patched below
        code.push(local(1)); // i
        code.push(Op::Constant(constants.len() as u32)); // 1.0
        constants.push(Value::Number(1.0));
        code.push(Op::Add);
        code.push(Op::SetLocal { depth: 0, slot: 1, name: 0 });
        let back_label = code.len();
        code.push(Op::Jump(0)); // patched below
        let exit_position = code.len();
        code.push(local(1)); // exit: i
        code.push(Op::Return);
        code[exit_label] = Op::JumpIfFalse(exit_position as u32);
        code[back_label] = Op::Jump(loop_label as u32);
        let target = function(None, &["x"], code, constants);
        let jit = compile(&target).expect("compiles");
        assert_eq!(call(jit.pointer, &[5.0]), 5.0);
        assert_eq!(call(jit.pointer, &[0.0]), 0.0);
        assert_eq!(call(jit.pointer, &[3.0]), 3.0);
    }

    #[test]
    fn returns_before_the_end_of_the_code() {
        // function(x) { if (x > 0) { return 1; } return 0; }
        let mut code = Vec::new();
        code.push(local(0));
        code.push(Op::Constant(0));
        code.push(Op::Gt);
        code.push(Op::JumpIfFalse(0)); // patched below
        code.push(Op::Constant(1));
        code.push(Op::Return);
        let exit = code.len();
        code.push(Op::Constant(2));
        code.push(Op::Return);
        code[3] = Op::JumpIfFalse(exit as u32);
        let target = function(
            None,
            &["x"],
            code,
            vec![Value::Number(0.0), Value::Number(1.0), Value::Number(0.0)],
        );
        let jit = compile(&target).expect("compiles");
        assert_eq!(call(jit.pointer, &[5.0]), 1.0);
        assert_eq!(call(jit.pointer, &[-1.0]), 0.0);
    }
}
