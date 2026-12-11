//! Bytecode compiler and stack virtual machine.
//!
//! The tree-walking interpreter stays as the reference implementation (and
//! runs the REPL). `compile` turns a resolved AST into a [`Chunk`]; the VM
//! executes it with one flat dispatch loop. Constant folding happens in the
//! compiler and a peephole pass fuses common sequences into
//! superinstructions.
//!
//! Variables still live in the same `Env` chain as the tree-walker, so the
//! semantics (closures, mutability, dynamic globals) are identical: the win
//! is avoiding one Rust recursion per AST node.

use std::rc::Rc;

use crate::ast::{BinaryOp, Block, Expr, LogicalOp, Stmt, UnaryOp};
use crate::error::GoonError;
use crate::interpreter::{apply_binary, Interpreter, JIT_THRESHOLD, JitEntry};
use crate::span::Span;
use crate::value::{format_value, truthy, type_name, Env, GoonFunction, MapData, Value};

// -------------------------------- bytecode --------------------------------

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub enum Op {
    Constant(u32),
    Nil,
    True,
    False,
    GetLocal { depth: u32, slot: u32, name: u32 },
    GetGlobal(u32),
    SetLocal { depth: u32, slot: u32, name: u32 },
    SetGlobal(u32),
    DefineLocal { name: u32, mutable: bool },
    Pop,
    Dup2,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Not,
    Negate,
    Jump(u32),
    JumpIfFalse(u32),
    JumpIfFalseKeep(u32),
    JumpIfTrueKeep(u32),
    Call(u32),
    Return,
    Halt,
    Closure(u32),
    BuildList(u32),
    BuildMap(u32),
    GetIndex,
    SetIndex,
    IterInit,
    IterNext(u32),
    EnterScope,
    ExitScope,
    // Superinstructions (produced by the compiler and the peephole pass).
    BinaryConst { op: u8, constant: u32 },
    BinaryLocal { op: u8, depth: u32, slot: u32, name: u32 },
    AddStoreLocal { depth: u32, slot: u32, name: u32 },
    SubStoreLocal { depth: u32, slot: u32, name: u32 },
    CompareConstJump { op: u8, constant: u32, target: u32 },
    CompareLocalJump { op: u8, depth: u32, slot: u32, name: u32, target: u32 },
    ForRangeInit { depth: u32, slot: u32, name: u32, start: u32, end: u32, step: u32, body: u32 },
    ForRangeNext { depth: u32, slot: u32, name: u32, end: u32, step: u32, body: u32, end_target: u32 },

}

pub struct FunctionProto {
    pub name: Option<String>,
    pub params: Vec<String>,
    pub chunk: Rc<Chunk>,
}

pub struct Chunk {
    pub code: Vec<Op>,
    pub spans: Vec<Span>,
    pub constants: Vec<Value>,
    pub functions: Vec<Rc<FunctionProto>>,
}

// -------------------------------- compiler --------------------------------

struct LoopContext {
    base_depth: usize,
    breaks: Vec<usize>,
    continues: Vec<usize>,
}

struct Compiler {
    code: Vec<Op>,
    spans: Vec<Span>,
    constants: Vec<Value>,
    functions: Vec<Rc<FunctionProto>>,
    scope_depth: usize,
    loops: Vec<LoopContext>,
    span: Span,
    failed: bool,
}

fn has_declarations(stmts: &[Stmt]) -> bool {
    stmts
        .iter()
        .any(|stmt| matches!(stmt, Stmt::Let { .. } | Stmt::FunctionDecl { .. }))
}

impl Compiler {
    fn new() -> Self {
        Compiler {
            code: Vec::new(),
            spans: Vec::new(),
            constants: Vec::new(),
            functions: Vec::new(),
            scope_depth: 0,
            loops: Vec::new(),
            span: Span::new(1, 1),
            failed: false,
        }
    }

    fn emit(&mut self, op: Op) {
        self.code.push(op);
        self.spans.push(self.span);
    }

    fn emit_jump(&mut self, op: Op) -> usize {
        let index = self.code.len();
        self.emit(op);
        index
    }

    fn patch(&mut self, index: usize, target: usize) {
        match &mut self.code[index] {
            Op::Jump(value)
            | Op::JumpIfFalse(value)
            | Op::JumpIfFalseKeep(value)
            | Op::JumpIfTrueKeep(value)
            | Op::IterNext(value) => *value = target as u32,
            Op::CompareConstJump { target, .. }
            | Op::CompareLocalJump { target, .. }
            | Op::ForRangeInit { body: target, .. }
            | Op::ForRangeNext { body: target, .. } => *target = *target as u32,
            _ => panic!("not a jump instruction"),
        }
    }

    fn add_constant(&mut self, value: Value) -> u32 {
        self.constants.push(value);
        (self.constants.len() - 1) as u32
    }

    fn add_name(&mut self, name: &str) -> u32 {
        self.add_constant(Value::string(name))
    }

    fn enter_scope(&mut self) {
        self.scope_depth += 1;
        self.emit(Op::EnterScope);
    }

    fn exit_scope(&mut self) {
        self.scope_depth -= 1;
        self.emit(Op::ExitScope);
    }

    fn compile_stmts(&mut self, stmts: &[Stmt]) {
        // Function declarations are hoisted into the current environment.
        for stmt in stmts {
            if let Stmt::FunctionDecl {
                name, params, body, span,
            } = stmt
            {
                self.span = *span;
                let index = self.compile_function(Some(name.clone()), params, body);
                self.emit(Op::Closure(index));
                let name_index = self.add_name(name);
                self.emit(Op::DefineLocal {
                    name: name_index,
                    mutable: true,
                });
            }
        }
        for stmt in stmts {
            if matches!(stmt, Stmt::FunctionDecl { .. }) {
                continue;
            }
            self.compile_stmt(stmt);
        }
    }

    fn compile_function(&mut self, name: Option<String>, params: &[String], body: &Block) -> u32 {
        let mut inner = Compiler::new();
        inner.compile_stmts(&body.stmts);
        inner.emit(Op::Nil);
        inner.emit(Op::Return);
        let proto = FunctionProto {
            name,
            params: params.to_vec(),
            chunk: Rc::new(inner.finish()),
        };
        let index = self.functions.len();
        self.functions.push(Rc::new(proto));
        index as u32
    }

    fn compile_block(&mut self, block: &Block) {
        let scoped = has_declarations(&block.stmts);
        if scoped {
            self.enter_scope();
        }
        self.compile_stmts(&block.stmts);
        if scoped {
            self.exit_scope();
        }
    }

    fn compile_stmt(&mut self, stmt: &Stmt) {
        self.span = stmt.span();
        match stmt {
            Stmt::Let {
                name,
                value,
                mutable,
                span,
            } => {
                self.compile_expr(value);
                self.span = *span;
                let name_index = self.add_name(name);
                self.emit(Op::DefineLocal {
                    name: name_index,
                    mutable: *mutable,
                });
            }
            Stmt::FunctionDecl { .. } => {}
            Stmt::If {
                condition,
                then_branch,
                else_branch,
                ..
            } => {
                self.compile_expr(condition);
                let else_jump = self.emit_jump(Op::JumpIfFalse(0));
                let then_scoped = has_declarations(&then_branch.stmts);
                if then_scoped {
                    self.enter_scope();
                }
                self.compile_stmts(&then_branch.stmts);
                if then_scoped {
                    self.exit_scope();
                }
                let end_jump = self.emit_jump(Op::Jump(0));
                self.patch(else_jump, self.code.len());
                if let Some(alternative) = else_branch {
                    match alternative.as_ref() {
                        Stmt::If { .. } => self.compile_stmt(alternative),
                        Stmt::Block(block) => self.compile_block(block),
                        other => {
                            self.enter_scope();
                            self.compile_stmt(other);
                            self.exit_scope();
                        }
                    }
                }
                self.patch(end_jump, self.code.len());
            }
            Stmt::While {
                condition, body, ..
            } => {
                let start = self.code.len();
                self.compile_expr(condition);
                let exit_jump = self.emit_jump(Op::JumpIfFalse(0));
                let base = self.scope_depth;
                self.loops.push(LoopContext {
                    base_depth: base,
                    breaks: Vec::new(),
                    continues: Vec::new(),
                });
                let scoped = has_declarations(&body.stmts);
                if scoped {
                    self.enter_scope();
                }
                self.compile_stmts(&body.stmts);
                if scoped {
                    self.exit_scope();
                }
                self.emit(Op::Jump(start as u32));
                let end = self.code.len();
                let context = self.loops.pop().expect("loop context");
                for index in context.continues {
                    self.patch(index, start);
                }
                for index in context.breaks {
                    self.patch(index, end);
                }
                self.patch(exit_jump, end);
            }
            Stmt::ForC {
                init,
                test,
                update,
                body,
                ..
            } => {
                self.enter_scope();
                if let Some(init) = init {
                    self.compile_stmt(init);
                }
                let test_start = self.code.len();
                let mut exit_jump = None;
                if let Some(test) = test {
                    self.compile_expr(test);
                    exit_jump = Some(self.emit_jump(Op::JumpIfFalse(0)));
                }
                let base = self.scope_depth;
                self.loops.push(LoopContext {
                    base_depth: base,
                    breaks: Vec::new(),
                    continues: Vec::new(),
                });
                let scoped = has_declarations(&body.stmts);
                if scoped {
                    self.enter_scope();
                }
                self.compile_stmts(&body.stmts);
                if scoped {
                    self.exit_scope();
                }
                let update_start = self.code.len();
                let context = self.loops.pop().expect("loop context");
                for index in context.continues {
                    self.patch(index, update_start);
                }
                if let Some(update) = update {
                    self.compile_stmt(update);
                }
                self.emit(Op::Jump(test_start as u32));
                let end = self.code.len();
                for index in context.breaks {
                    self.patch(index, end);
                }
                if let Some(index) = exit_jump {
                    self.patch(index, end);
                }
                self.exit_scope();
            }
            Stmt::ForIn {
                name,
                iterable,
                body,
                ..
            } => {
                self.compile_expr(iterable);
                self.emit(Op::IterInit);
                let start = self.code.len();
                let next = self.emit_jump(Op::IterNext(0));
                let base = self.scope_depth;
                self.loops.push(LoopContext {
                    base_depth: base,
                    breaks: Vec::new(),
                    continues: Vec::new(),
                });
                self.enter_scope();
                let name_index = self.add_name(name);
                self.emit(Op::DefineLocal {
                    name: name_index,
                    mutable: true,
                });
                self.compile_stmts(&body.stmts);
                self.exit_scope();
                self.emit(Op::Jump(start as u32));
                let end = self.code.len();
                let context = self.loops.pop().expect("loop context");
                for index in context.continues {
                    self.patch(index, start);
                }
                for index in context.breaks {
                    self.patch(index, end);
                }
                self.patch(next, end);
            }
            Stmt::Return { value, span } => {
                match value {
                    Some(value) => self.compile_expr(value),
                    None => self.emit(Op::Nil),
                }
                self.span = *span;
                self.emit(Op::Return);
            }
            Stmt::Break(span) => {
                self.span = *span;
                if self.loops.is_empty() {
                    self.failed = true;
                    return;
                }
                let last = self.loops.len() - 1;
                let base = self.loops[last].base_depth;
                for _ in 0..(self.scope_depth - base) {
                    self.emit(Op::ExitScope);
                }
                let jump = self.emit_jump(Op::Jump(0));
                self.loops[last].breaks.push(jump);
            }
            Stmt::Continue(span) => {
                self.span = *span;
                if self.loops.is_empty() {
                    self.failed = true;
                    return;
                }
                let last = self.loops.len() - 1;
                let base = self.loops[last].base_depth;
                for _ in 0..(self.scope_depth - base) {
                    self.emit(Op::ExitScope);
                }
                let jump = self.emit_jump(Op::Jump(0));
                self.loops[last].continues.push(jump);
            }
            Stmt::Block(block) => self.compile_block(block),
            Stmt::Expr(expr) => {
                self.compile_expr(expr);
                self.emit(Op::Pop);
            }
            Stmt::Assign {
                target,
                op,
                value,
                span,
            } => self.compile_assign(target, *op, value, *span),
        }
    }

    fn compile_assign(&mut self, target: &Expr, op: Option<BinaryOp>, value: &Expr, span: Span) {
        self.span = span;
        match target {
            Expr::Ident { name, local, .. } => {
                let name_index = self.add_name(name);
                let mut depth = 0;
                let mut slot = 0;
                if let Some(local) = local {
                    depth = local.depth;
                    slot = local.slot;
                }
                if op != None {
                    if local.is_some() {
                        self.emit(Op::GetLocal {
                            depth,
                            slot,
                            name: name_index,
                        });
                    } else {
                        self.emit(Op::GetGlobal(name_index));
                    }
                    self.compile_expr(value);
                    if local.is_some() && op.unwrap() == BinaryOp::Add {
                        // Fused add-and-store: appends strings in place.
                        self.emit(Op::AddStoreLocal {
                            depth,
                            slot,
                            name: name_index,
                        });
                    } else if local.is_some() && op.unwrap() == BinaryOp::Sub {
                        // Fused subtract-and-store: i -= 1 in loops.
                        self.emit(Op::SubStoreLocal {
                            depth,
                            slot,
                            name: name_index,
                        });
                    } else {
                        self.emit(binary_op(op.unwrap()));
                        if local.is_some() {
                            self.emit(Op::SetLocal {
                                depth,
                                slot,
                                name: name_index,
                            });
                        } else {
                            self.emit(Op::SetGlobal(name_index));
                        }
                    }
                } else {
                    self.compile_expr(value);
                    if local.is_some() {
                        self.emit(Op::SetLocal {
                            depth,
                            slot,
                            name: name_index,
                        });
                    } else {
                        self.emit(Op::SetGlobal(name_index));
                    }
                }
            }
            Expr::Index { object, index, .. } => {
                self.compile_expr(object);
                self.compile_expr(index);
                if op != None {
                    self.emit(Op::Dup2);
                    self.emit(Op::GetIndex);
                    self.compile_expr(value);
                    self.emit(binary_op(op.unwrap()));
                } else {
                    self.compile_expr(value);
                }
                self.emit(Op::SetIndex);
            }
            _ => self.failed = true,
        }
    }

    /// Emits a binary operation, specializing the right operand when it is a
    /// constant or a resolved local (one dispatch instead of three).
    fn compile_binary(&mut self, op: BinaryOp, left: &Expr, right: &Expr) {
        self.compile_expr(left);
        if let Some(value) = fold(right) {
            let index = self.add_constant(value);
            self.emit(Op::BinaryConst {
                op: binary_code(op),
                constant: index,
            });
            return;
        }
        if let Expr::Ident {
            name,
            local: Some(local),
            ..
        } = right
        {
            let name_index = self.add_name(name);
            self.emit(Op::BinaryLocal {
                op: binary_code(op),
                depth: local.depth,
                slot: local.slot,
                name: name_index,
            });
            return;
        }
        self.compile_expr(right);
        self.emit(binary_op(op));
    }

    fn compile_expr(&mut self, expr: &Expr) {
        self.span = expr.span();
        if let Some(value) = fold(expr) {
            let index = self.add_constant(value);
            self.emit(Op::Constant(index));
            return;
        }
        match expr {
            Expr::Number(value, _) => {
                let index = self.add_constant(Value::Number(*value));
                self.emit(Op::Constant(index));
            }
            Expr::String(value, _) => {
                let index = self.add_constant(Value::string(value.clone()));
                self.emit(Op::Constant(index));
            }
            Expr::Bool(value, _) => self.emit(if *value { Op::True } else { Op::False }),
            Expr::Nil(_) => self.emit(Op::Nil),
            Expr::Ident { name, local, .. } => {
                let name_index = self.add_name(name);
                if let Some(local) = local {
                    self.emit(Op::GetLocal {
                        depth: local.depth,
                        slot: local.slot,
                        name: name_index,
                    });
                } else {
                    self.emit(Op::GetGlobal(name_index));
                }
            }
            Expr::List(items, _) => {
                for item in items {
                    self.compile_expr(item);
                }
                self.emit(Op::BuildList(items.len() as u32));
            }
            Expr::Map(entries, _) => {
                for (key, value) in entries {
                    let key_index = self.add_name(key);
                    self.emit(Op::Constant(key_index));
                    self.compile_expr(value);
                }
                self.emit(Op::BuildMap(entries.len() as u32));
            }
            Expr::Function {
                name, params, body, ..
            } => {
                let index = self.compile_function(name.clone(), params, body);
                self.emit(Op::Closure(index));
            }
            Expr::Unary { op, operand, .. } => {
                self.compile_expr(operand);
                match op {
                    UnaryOp::Not => self.emit(Op::Not),
                    UnaryOp::Neg => self.emit(Op::Negate),
                    UnaryOp::Pos => {}
                }
            }
            Expr::Binary {
                op, left, right, ..
            } => self.compile_binary(*op, left, right),
            Expr::Logical {
                op, left, right, ..
            } => {
                self.compile_expr(left);
                let end = if *op == LogicalOp::And {
                    self.emit_jump(Op::JumpIfFalseKeep(0))
                } else {
                    self.emit_jump(Op::JumpIfTrueKeep(0))
                };
                self.emit(Op::Pop);
                self.compile_expr(right);
                self.patch(end, self.code.len());
            }
            Expr::Call { callee, args, .. } => {
                self.compile_expr(callee);
                for argument in args {
                    self.compile_expr(argument);
                }
                self.emit(Op::Call(args.len() as u32));
            }
            Expr::Index { object, index, .. } => {
                self.compile_expr(object);
                self.compile_expr(index);
                self.emit(Op::GetIndex);
            }
        }
    }

    fn finish(mut self) -> Chunk {
        self.peephole();
        Chunk {
            code: self.code,
            spans: self.spans,
            constants: self.constants,
            functions: self.functions,
        }
    }

    // ------------------------------ peephole ------------------------------

    // Marks every instruction that is the target of a jump.
    fn jump_targets(&self) -> Vec<bool> {
        let mut targets = vec![false; self.code.len() + 1];
        for op in &self.code {
            match op {
                Op::Jump(value)
                | Op::JumpIfFalse(value)
                | Op::JumpIfFalseKeep(value)
                | Op::JumpIfTrueKeep(value)
                | Op::IterNext(value) => targets[*value as usize] = true,
                Op::CompareConstJump { target, .. } | Op::CompareLocalJump { target, .. } => {
                    targets[*target as usize] = true
                }
                _ => {}
            }
        }
        targets
    }

    // Fuses only when no jump enters the middle of the pattern: a short
    // circuit may target the jump that ends a comparison, for example.
    fn pattern_at(&self, index: usize, targets: &[bool]) -> (Option<Op>, usize) {
        let (replacement, length) = self.raw_pattern_at(index);
        if length > 1 {
            for offset in 1..length {
                if targets[index + offset] {
                    return (Some(self.code[index]), 1);
                }
            }
        }
        (replacement, length)
    }

    fn raw_pattern_at(&self, index: usize) -> (Option<Op>, usize) {
        let code = &self.code;
        if index + 1 < code.len() {
            if let (
                Op::BinaryConst { op, constant },
                Op::JumpIfFalse(target),
            ) = (code[index], code[index + 1])
            {
                return (
                    Some(Op::CompareConstJump {
                        op,
                        constant,
                        target,
                    }),
                    2,
                );
            }
            if let (
                Op::BinaryLocal {
                    op,
                    depth,
                    slot,
                    name,
                },
                Op::JumpIfFalse(target),
            ) = (code[index], code[index + 1])
            {
                return (
                    Some(Op::CompareLocalJump {
                        op,
                        depth,
                        slot,
                        name,
                        target,
                    }),
                    2,
                );
            }
            if let (Op::GetLocal { .. }, Op::Pop) = (code[index], code[index + 1]) {
                return (None, 2);
            }
            if let (Op::Constant(_), Op::Pop) = (code[index], code[index + 1]) {
                return (None, 2);
            }
            if let (Op::Jump(first), Op::Jump(second)) = (code[index], code[index + 1]) {
                // Only when the first jump falls through to the second one;
                // otherwise the second is reachable from elsewhere.
                if first as usize == index + 1 {
                    return (Some(Op::Jump(second)), 2);
                }
            }
        }
        if let Op::Jump(target) = code[index] {
            if (target as usize) < code.len() {
                if let Op::Jump(second) = code[target as usize] {
                    return (Some(Op::Jump(second)), 1);
                }
            }
        }
        (Some(code[index]), 1)
    }

    fn peephole(&mut self) {
        let targets = self.jump_targets();
        let mut code: Vec<Op> = Vec::new();
        let mut spans: Vec<Span> = Vec::new();
        let mut mapping: Vec<usize> = Vec::new();
        let mut index = 0;
        while index < self.code.len() {
            let (replacement, length) = self.pattern_at(index, &targets);
            for _ in 0..length {
                mapping.push(code.len());
            }
            if let Some(op) = replacement {
                code.push(op);
                spans.push(self.spans[index]);
            }
            index += length;
        }
        mapping.push(code.len());

        for position in 0..code.len() {
            let target = match code[position] {
                Op::Jump(value)
                | Op::JumpIfFalse(value)
                | Op::JumpIfFalseKeep(value)
                | Op::JumpIfTrueKeep(value)
                | Op::IterNext(value) => Some(value),
                Op::CompareConstJump { target, .. }
                | Op::CompareLocalJump { target, .. }
                | Op::ForRangeInit { body: target, .. }
                | Op::ForRangeNext { body: target, .. } => {
                    Some(target)
                }
                _ => None,
            };
                if let Some(target) = target {
                    let target_idx = target;
                    match &mut code[position] {
                    Op::Jump(target)
                    | Op::JumpIfFalse(target)
                    | Op::JumpIfFalseKeep(target)
                    | Op::JumpIfTrueKeep(target)
                    | Op::IterNext(target)
                    | Op::CompareConstJump { target, .. }
                    | Op::CompareLocalJump { target, .. }
                    | Op::ForRangeInit { body: target, .. }
                    | Op::ForRangeNext { body: target, .. } => *target = mapping[target_idx as usize] as u32,
                    _ => {}
                }
            }
        }
        self.code = code;
        self.spans = spans;
    }
}

fn binary_code(op: BinaryOp) -> u8 {
    match op {
        BinaryOp::Add => 0,
        BinaryOp::Sub => 1,
        BinaryOp::Mul => 2,
        BinaryOp::Div => 3,
        BinaryOp::Mod => 4,
        BinaryOp::Eq => 5,
        BinaryOp::Ne => 6,
        BinaryOp::Lt => 7,
        BinaryOp::Le => 8,
        BinaryOp::Gt => 9,
        BinaryOp::Ge => 10,
    }
}

fn code_binary(code: u8) -> BinaryOp {
    match code {
        0 => BinaryOp::Add,
        1 => BinaryOp::Sub,
        2 => BinaryOp::Mul,
        3 => BinaryOp::Div,
        4 => BinaryOp::Mod,
        5 => BinaryOp::Eq,
        6 => BinaryOp::Ne,
        7 => BinaryOp::Lt,
        8 => BinaryOp::Le,
        9 => BinaryOp::Gt,
        _ => BinaryOp::Ge,
    }
}

fn binary_op(op: BinaryOp) -> Op {
    match op {
        BinaryOp::Add => Op::Add,
        BinaryOp::Sub => Op::Sub,
        BinaryOp::Mul => Op::Mul,
        BinaryOp::Div => Op::Div,
        BinaryOp::Mod => Op::Mod,
        BinaryOp::Eq => Op::Eq,
        BinaryOp::Ne => Op::Ne,
        BinaryOp::Lt => Op::Lt,
        BinaryOp::Le => Op::Le,
        BinaryOp::Gt => Op::Gt,
        BinaryOp::Ge => Op::Ge,
    }
}

// --------------------------- constant folding -----------------------------

fn fold(expr: &Expr) -> Option<Value> {
    match expr {
        Expr::Number(value, _) => Some(Value::Number(*value)),
        Expr::String(value, _) => Some(Value::string(value.clone())),
        Expr::Bool(value, _) => Some(Value::Bool(*value)),
        Expr::Nil(_) => Some(Value::Nil),
        Expr::Unary { op, operand, .. } => {
            let value = fold(operand)?;
            match op {
                UnaryOp::Not => Some(Value::Bool(!truthy(&value))),
                UnaryOp::Pos => match value {
                    Value::Number(number) => Some(Value::Number(number)),
                    _ => None,
                },
                UnaryOp::Neg => match value {
                    Value::Number(number) => Some(Value::Number(-number)),
                    _ => None,
                },
            }
        }
        Expr::Binary {
            op,
            left,
            right,
            span,
        } => {
            let left = fold(left)?;
            let right = fold(right)?;
            match apply_binary(*op, left, right, *span) {
                Ok(value) => Some(value),
                Err(_) => None,
            }
        }
        Expr::Logical {
            op, left, right, ..
        } => {
            let left = fold(left)?;
            if *op == LogicalOp::And {
                if !truthy(&left) {
                    return Some(left);
                }
            } else if truthy(&left) {
                return Some(left);
            }
            fold(right)
        }
        _ => None,
    }
}

// ------------------------------- compiler API ------------------------------

pub fn compile(program: &[Stmt]) -> Option<Rc<Chunk>> {
    let mut compiler = Compiler::new();
    compiler.compile_stmts(program);
    if compiler.failed {
        return None;
    }
    compiler.emit(Op::Halt);
    Some(Rc::new(compiler.finish()))
}

// ----------------------- loading a chunk from GOON -------------------------
//
// A GOON compiler (selfhost/compiler.goon) emits the same bytecode as this
// module, but as plain GOON data, so the native VM can run what a GOON program
// compiled. The format is a map:
//
//   {
//     code: [["constant", 0], ["call", 1], ["pop"], ["halt"]],
//     constants: ["print", "hello"],
//     functions: [{name: nil, params: ["x"], code: [...], constants: [...], functions: [...]}]
//   }
//
// Instructions are `[opName, arguments...]`; the names and argument order are
// exactly the `Op` variants below.

fn chunk_field<'a>(map: &'a MapData, key: &str) -> Result<&'a Value, String> {
    map.get(key)
        .ok_or_else(|| format!("the compiled chunk is missing '{}'", key))
}

fn chunk_list(value: &Value, what: &str) -> Result<Vec<Value>, String> {
    match value {
        Value::List(items) => Ok(items.borrow().clone()),
        other => Err(format!("'{}' must be a list, got {}", what, type_name(other))),
    }
}

fn chunk_text(value: &Value, what: &str) -> Result<String, String> {
    match value {
        Value::String(text) => Ok((**text).clone()),
        other => Err(format!("'{}' must be a string, got {}", what, type_name(other))),
    }
}

fn chunk_number(value: &Value, what: &str) -> Result<u32, String> {
    match value {
        Value::Number(number) if *number >= 0.0 && number.fract() == 0.0 => Ok(*number as u32),
        other => Err(format!(
            "'{}' must be a non-negative integer, got {}",
            what,
            format_value(other)
        )),
    }
}

fn chunk_bool(value: &Value, what: &str) -> Result<bool, String> {
    match value {
        Value::Bool(flag) => Ok(*flag),
        Value::Nil => Ok(false),
        Value::Number(number) => Ok(*number != 0.0),
        other => Err(format!("'{}' must be a boolean, got {}", what, type_name(other))),
    }
}

fn chunk_constant(chunk: &Chunk, index: u32) -> Result<Value, String> {
    chunk
        .constants
        .get(index as usize)
        .cloned()
        .ok_or_else(|| format!("constant {} does not exist", index))
}

fn decode_op(entry: &Value, chunk: &Chunk) -> Result<Op, String> {
    let items = chunk_list(entry, "instruction")?;
    if items.is_empty() {
        return Err("an instruction needs an opcode name".to_string());
    }
    let name = chunk_text(&items[0], "instruction opcode")?;
    let argument = |index: usize, what: &str| -> Result<u32, String> {
        match items.get(index + 1) {
            Some(value) => chunk_number(value, what),
            None => Err(format!("'{}' needs argument {}", name, index)),
        }
    };
    // Jump targets are validated once the whole instruction list is decoded:
    // forward jumps point past instructions that do not exist yet.
    let target = |index: usize| argument(index, "jump target");
    let op = match name.as_str() {
        "constant" => Op::Constant(argument(0, "constant index")?),
        "nil" => Op::Nil,
        "true" => Op::True,
        "false" => Op::False,
        "get_local" => Op::GetLocal {
            depth: argument(0, "depth")?,
            slot: argument(1, "slot")?,
            name: argument(2, "name")?,
        },
        "get_global" => Op::GetGlobal(argument(0, "name")?),
        "set_local" => Op::SetLocal {
            depth: argument(0, "depth")?,
            slot: argument(1, "slot")?,
            name: argument(2, "name")?,
        },
        "set_global" => Op::SetGlobal(argument(0, "name")?),
        "define_local" => Op::DefineLocal {
            name: argument(0, "name")?,
            mutable: chunk_bool(items.get(2).unwrap_or(&Value::Bool(true)), "mutable")?,
        },
        "pop" => Op::Pop,
        "dup2" => Op::Dup2,
        "add" => Op::Add,
        "sub" => Op::Sub,
        "mul" => Op::Mul,
        "div" => Op::Div,
        "mod" => Op::Mod,
        "eq" => Op::Eq,
        "ne" => Op::Ne,
        "lt" => Op::Lt,
        "le" => Op::Le,
        "gt" => Op::Gt,
        "ge" => Op::Ge,
        "not" => Op::Not,
        "negate" => Op::Negate,
        "jump" => Op::Jump(target(0)?),
        "jump_if_false" => Op::JumpIfFalse(target(0)?),
        "jump_if_false_keep" => Op::JumpIfFalseKeep(target(0)?),
        "jump_if_true_keep" => Op::JumpIfTrueKeep(target(0)?),
        "call" => Op::Call(argument(0, "argument count")?),
        "return" => Op::Return,
        "halt" => Op::Halt,
        "closure" => Op::Closure(argument(0, "function index")?),
        "build_list" => Op::BuildList(argument(0, "item count")?),
        "build_map" => Op::BuildMap(argument(0, "entry count")?),
        "get_index" => Op::GetIndex,
        "set_index" => Op::SetIndex,
        "iter_init" => Op::IterInit,
        "iter_next" => Op::IterNext(target(0)?),
        "enter_scope" => Op::EnterScope,
        "exit_scope" => Op::ExitScope,
        "binary_const" => Op::BinaryConst {
            op: argument(0, "operator")? as u8,
            constant: argument(1, "constant index")?,
        },
        "binary_local" => Op::BinaryLocal {
            op: argument(0, "operator")? as u8,
            depth: argument(1, "depth")?,
            slot: argument(2, "slot")?,
            name: argument(3, "name")?,
        },
        "add_store_local" => Op::AddStoreLocal {
            depth: argument(0, "depth")?,
            slot: argument(1, "slot")?,
            name: argument(2, "name")?,
        },
        "sub_store_local" => Op::SubStoreLocal {
            depth: argument(0, "depth")?,
            slot: argument(1, "slot")?,
            name: argument(2, "name")?,
        },
        "compare_const_jump" => Op::CompareConstJump {
            op: argument(0, "operator")? as u8,
            constant: argument(1, "constant index")?,
            target: target(2)?,
        },
        "compare_local_jump" => Op::CompareLocalJump {
            op: argument(0, "operator")? as u8,
            depth: argument(1, "depth")?,
            slot: argument(2, "slot")?,
            name: argument(3, "name")?,
            target: target(4)?,
        },
        "for_range_init" => Op::ForRangeInit {
            depth: argument(0, "depth")?,
            slot: argument(1, "slot")?,
            name: argument(2, "name")?,
            start: argument(3, "start")?,
            end: argument(4, "end")?,
            step: argument(5, "step")?,
            body: target(6)?,
        },
        "for_range_next" => Op::ForRangeNext {
            depth: argument(0, "depth")?,
            slot: argument(1, "slot")?,
            name: argument(2, "name")?,
            end: argument(3, "end")?,
            step: argument(4, "step")?,
            body: target(5)?,
            end_target: target(6)?,
        },
        other => return Err(format!("unknown bytecode '{}'", other)),
    };
    // Validate the constant references the VM will follow. Closure targets
    // are checked once the whole chunk (functions included) is decoded.
    match op {
        Op::Constant(index)
        | Op::BinaryConst { constant: index, .. }
        | Op::CompareConstJump {
            constant: index, ..
        } => {
            chunk_constant(chunk, index)?;
        }
        _ => {}
    }
    Ok(op)
}

fn chunk_from_map(map: &MapData) -> Result<Rc<Chunk>, String> {
    let code_values = chunk_list(chunk_field(map, "code")?, "code")?;
    let constants = chunk_list(chunk_field(map, "constants")?, "constants")?;
    let function_values = match map.get("functions") {
        Some(value) => chunk_list(value, "functions")?,
        None => Vec::new(),
    };
    for (index, constant) in constants.iter().enumerate() {
        if let Value::Function(_) = constant {
            return Err(format!(
                "constant {} is a function; put functions in 'functions' instead",
                index
            ));
        }
    }

    let spans = match map.get("spans") {
        Some(value) => {
            let entries = chunk_list(value, "spans")?;
            if entries.len() != code_values.len() {
                return Err(format!(
                    "'spans' has {} entr(ies) for {} instruction(s)",
                    entries.len(),
                    code_values.len()
                ));
            }
            let mut spans = Vec::with_capacity(entries.len());
            for entry in &entries {
                let pair = chunk_list(entry, "span")?;
                if pair.len() != 2 {
                    return Err("each span must be [line, column]".to_string());
                }
                spans.push(Span::new(
                    chunk_number(&pair[0], "line")? as usize,
                    chunk_number(&pair[1], "column")? as usize,
                ));
            }
            spans
        }
        None => vec![Span::new(1, 1); code_values.len()],
    };

    // Build the chunk skeleton first so jump targets can be validated against
    // the instruction count while the instructions are decoded.
    let mut chunk = Chunk {
        code: Vec::with_capacity(code_values.len()),
        spans,
        constants,
        functions: Vec::new(),
    };
    for entry in &code_values {
        let op = decode_op(entry, &chunk)?;
        chunk.code.push(op);
    }
    for entry in &function_values {
        chunk.functions.push(Rc::new(decode_proto(entry)?));
    }
    // Re-check data references now that functions and every instruction exist.
    for op in &chunk.code {
        let mut targets: Vec<u32> = Vec::new();
        match op {
            Op::Jump(target)
            | Op::JumpIfFalse(target)
            | Op::JumpIfFalseKeep(target)
            | Op::JumpIfTrueKeep(target)
            | Op::IterNext(target) => targets.push(*target),
            Op::CompareConstJump { target, .. }
            | Op::CompareLocalJump { target, .. }
            | Op::ForRangeInit { body: target, .. } => targets.push(*target),
            Op::ForRangeNext {
                body, end_target, ..
            } => {
                targets.push(*body);
                targets.push(*end_target);
            }
            _ => {}
        }
        for target in &targets {
            if *target as usize > chunk.code.len() {
                return Err(format!(
                    "jump target {} is outside the {} instruction(s)",
                    target,
                    chunk.code.len()
                ));
            }
        }
        match op {
            Op::Closure(index) if *index as usize >= chunk.functions.len() => {
                return Err(format!("function {} does not exist", index))
            }
            Op::Constant(index)
            | Op::BinaryConst { constant: index, .. }
            | Op::CompareConstJump {
                constant: index, ..
            } => {
                chunk_constant(&chunk, *index)?;
            }
            _ => {}
        }
    }
    Ok(Rc::new(chunk))
}

fn decode_proto(value: &Value) -> Result<FunctionProto, String> {
    let map = match value {
        Value::Map(map) => map.borrow(),
        other => {
            return Err(format!(
                "a function entry must be a map, got {}",
                type_name(other)
            ))
        }
    };
    let name = match map.get("name") {
        Some(Value::String(text)) => Some((**text).clone()),
        Some(Value::Nil) | None => None,
        Some(other) => {
            return Err(format!(
                "a function name must be a string, got {}",
                type_name(other)
            ))
        }
    };
    let params = match map.get("params") {
        Some(value) => chunk_list(value, "params")?
            .iter()
            .map(|param| chunk_text(param, "parameter name"))
            .collect::<Result<Vec<_>, _>>()?,
        None => Vec::new(),
    };
    let chunk = chunk_from_map(&map)?;
    Ok(FunctionProto {
        name,
        params,
        chunk,
    })
}

/// Decodes a compiled chunk produced by a GOON compiler.
pub fn chunk_from_value(value: &Value) -> Result<Rc<Chunk>, String> {
    match value {
        Value::Map(map) => chunk_from_map(&map.borrow()),
        other => Err(format!(
            "a compiled chunk must be a map, got {}",
            type_name(other)
        )),
    }
}

// ---------------------------------- VM -------------------------------------

struct Frame {
    chunk: Rc<Chunk>,
    ip: usize,
    env: Env,
    stack_base: usize,
    scope_base: usize,
    name: Option<String>,
    call_span: Span,
}

fn name_at(chunk: &Chunk, index: u32) -> &str {
    match &chunk.constants[index as usize] {
        Value::String(text) => text,
        _ => unreachable!("name constants are strings"),
    }
}

pub fn run(
    interp: &mut Interpreter,
    chunk: Rc<Chunk>,
    env: Env,
    top_level: bool,
) -> Result<Value, GoonError> {
    let base_depth = interp.depth;
    let mut frames = vec![Frame {
        chunk,
        ip: 0,
        env,
        stack_base: 0,
        scope_base: 0,
        name: None,
        call_span: Span::new(1, 1),
    }];
    let mut stack: Vec<Value> = Vec::new();
    let mut scopes: Vec<Env> = Vec::new();
    let outcome = run_loop(interp, &mut frames, &mut stack, &mut scopes, top_level);
    match outcome {
        Ok(value) => Ok(value),
        Err(mut error) => {
            interp.depth = base_depth;
            for index in (1..frames.len()).rev() {
                if let Some(name) = &frames[index].name {
                    error = error.push_frame(format!("function '{}'", name), frames[index].call_span);
                }
            }
            Err(error)
        }
    }
}

fn run_loop(
    interp: &mut Interpreter,
    frames: &mut Vec<Frame>,
    stack: &mut Vec<Value>,
    scopes: &mut Vec<Env>,
    top_level: bool,
) -> Result<Value, GoonError> {
    loop {
        let frame_index = frames.len() - 1;
        let chunk = frames[frame_index].chunk.clone();
        let ip = frames[frame_index].ip;
        let op = chunk.code[ip];
        frames[frame_index].ip += 1;
        let span = chunk.spans[ip];
        if interp.memory_limit != 0 {
            if interp.memory_countdown == 0 {
                interp.memory_countdown = 1_048_576;
                if let Some(message) = crate::memory::check_against(interp.memory_limit) {
                    return Err(GoonError::runtime(message, Some(span)));
                }
            } else {
                interp.memory_countdown -= 1;
            }
        }
        match op {
            Op::Halt => return Ok(Value::Nil),
            Op::Constant(index) => stack.push(chunk.constants[index as usize].clone()),
            Op::Nil => stack.push(Value::Nil),
            Op::True => stack.push(Value::Bool(true)),
            Op::False => stack.push(Value::Bool(false)),
            Op::Pop => {
                stack.pop();
            }
            Op::Dup2 => {
                let length = stack.len();
                let first = stack[length - 2].clone();
                let second = stack[length - 1].clone();
                stack.push(first);
                stack.push(second);
            }
            Op::GetLocal { depth, slot, name } => {
                let label = name_at(&chunk, name);
                let found = frames[frame_index].env.get_local(depth, slot, label);
                match found {
                    Some(value) => stack.push(value),
                    None => {
                        let env = &frames[frame_index].env;
                        match env.get(label) {
                            Some(value) => stack.push(value),
                            None => return Err(undefined_error(label, span, env)),
                        }
                    }
                }
            }
            Op::GetGlobal(name) => {
                let label = name_at(&chunk, name);
                let env = &frames[frame_index].env;
                match env.get(label) {
                    Some(value) => stack.push(value),
                    None => return Err(undefined_error(label, span, env)),
                }
            }
            Op::SetLocal { depth, slot, name } => {
                let label = name_at(&chunk, name);
                let value = stack.pop().unwrap_or(Value::Nil);
                frames[frame_index]
                    .env
                    .set_local(depth, slot, label, value)
                    .map_err(|error| assign_error(error, label, span))?;
            }
            Op::SetGlobal(name) => {
                let label = name_at(&chunk, name);
                let value = stack.pop().unwrap_or(Value::Nil);
                frames[frame_index]
                    .env
                    .set(label, value)
                    .map_err(|error| assign_error(error, label, span))?;
            }
            Op::DefineLocal { name, mutable } => {
                let label = name_at(&chunk, name).to_string();
                let value = stack.pop().unwrap_or(Value::Nil);
                frames[frame_index].env.define(label, value, mutable);
            }
            Op::Add
            | Op::Sub
            | Op::Mul
            | Op::Div
            | Op::Mod
            | Op::Eq
            | Op::Ne
            | Op::Lt
            | Op::Le
            | Op::Gt
            | Op::Ge => {
                let right = stack.pop().unwrap_or(Value::Nil);
                let left = stack.pop().unwrap_or(Value::Nil);
                let operation = match op {
                    Op::Add => BinaryOp::Add,
                    Op::Sub => BinaryOp::Sub,
                    Op::Mul => BinaryOp::Mul,
                    Op::Div => BinaryOp::Div,
                    Op::Mod => BinaryOp::Mod,
                    Op::Eq => BinaryOp::Eq,
                    Op::Ne => BinaryOp::Ne,
                    Op::Lt => BinaryOp::Lt,
                    Op::Le => BinaryOp::Le,
                    Op::Gt => BinaryOp::Gt,
                    _ => BinaryOp::Ge,
                };
                stack.push(apply_binary(operation, left, right, span)?);
            }
            Op::Not => {
                let value = stack.pop().unwrap_or(Value::Nil);
                stack.push(Value::Bool(!truthy(&value)));
            }
            Op::Negate => {
                let value = stack.pop().unwrap_or(Value::Nil);
                match value {
                    Value::Number(number) => stack.push(Value::Number(-number)),
                    other => {
                        return Err(GoonError::runtime(
                            format!("operator '-' expects a number, got {}", type_name(&other)),
                            Some(span),
                        ))
                    }
                }
            }
            Op::Jump(target) => frames[frame_index].ip = target as usize,
            Op::JumpIfFalse(target) => {
                let value = stack.pop().unwrap_or(Value::Nil);
                if !truthy(&value) {
                    frames[frame_index].ip = target as usize;
                }
            }
            Op::JumpIfFalseKeep(target) => {
                let value = stack.last().cloned().unwrap_or(Value::Nil);
                if !truthy(&value) {
                    frames[frame_index].ip = target as usize;
                }
            }
            Op::JumpIfTrueKeep(target) => {
                let value = stack.last().cloned().unwrap_or(Value::Nil);
                if truthy(&value) {
                    frames[frame_index].ip = target as usize;
                }
            }
            Op::EnterScope => {
                let current = frames[frame_index].env.clone();
                scopes.push(current.clone());
                frames[frame_index].env = Env::child(&current);
            }
            Op::ExitScope => {
                frames[frame_index].env = scopes.pop().expect("scope stack");
            }
            Op::BuildList(count) => {
                let values = stack.split_off(stack.len() - count as usize);
                stack.push(Value::list(values));
            }
            Op::BuildMap(count) => {
                let mut pairs = Vec::new();
                for _ in 0..count {
                    let value = stack.pop().unwrap_or(Value::Nil);
                    let key = stack.pop().unwrap_or(Value::Nil);
                    pairs.push((key, value));
                }
                pairs.reverse();
                let mut map = MapData::new();
                for (key, value) in pairs {
                    match key {
                        Value::String(text) => {
                            map.set((*text).clone(), value);
                        }
                        other => {
                            return Err(GoonError::runtime(
                                format!("map keys must be strings, got {}", type_name(&other)),
                                Some(span),
                            ))
                        }
                    }
                }
                stack.push(Value::map(map));
            }
            Op::GetIndex => {
                let index = stack.pop().unwrap_or(Value::Nil);
                let object = stack.pop().unwrap_or(Value::Nil);
                let value = interp.read_index(&object, &index, span)?;
                stack.push(value);
            }
            Op::SetIndex => {
                let value = stack.pop().unwrap_or(Value::Nil);
                let index = stack.pop().unwrap_or(Value::Nil);
                let object = stack.pop().unwrap_or(Value::Nil);
                interp.write_index(&object, &index, value, span)?;
            }
            Op::Closure(index) => {
                let proto = chunk.functions[index as usize].clone();
                let function = GoonFunction {
                    name: proto.name.clone(),
                    params: proto.params.clone(),
                    body: Block {
                        stmts: Vec::new(),
                        span: Span::new(1, 1),
                    },
                    closure: frames[frame_index].env.clone(),
                    has_function_decl: false,
                    chunk: Some(proto.chunk.clone()),
                };
                stack.push(Value::Function(Rc::new(function)));
            }
            Op::Call(count) => {
                let argc = count as usize;
                let callee_index = stack.len() - argc - 1;
                let callee = stack[callee_index].clone();
                match callee {
                    Value::Native(native) => {
                        let arguments = stack.split_off(callee_index + 1);
                        stack.pop();
                        let value = crate::builtins::call(interp, &native, arguments, span)
                            .map_err(|error| error.with_span(span))?;
                        stack.push(value);
                    }
                    Value::Function(function) => {
                        // Hot JIT: track calls and compile to native code after
                        // JIT_THRESHOLD invocations.
                        let ptr = Rc::as_ptr(&function) as usize;
                        let entry = interp
                            .jit_cache
                            .entry(ptr)
                            .or_insert_with(|| JitEntry {
                                call_count: 0,
                                jit: None,
                                keep: Some(Value::Function(function.clone())),
                            });
                        entry.call_count += 1;

                        // The baseline JIT emits x86-64 machine code, so it
                        // only runs on 64-bit x86 builds.
                        if cfg!(target_arch = "x86_64")
                            && entry.call_count == JIT_THRESHOLD
                            && entry.jit.is_none()
                        {
                            if let Ok(compiled) = crate::native::compile(&function) {
                                entry.jit = Some(compiled);
                            }
                        }

                        // If we have native code, run it directly (all arguments
                        // must be numbers and match the compiled arity; otherwise
                        // fall back to the interpreter).
                        if let Some(jit) = &entry.jit {
                            let args_start = callee_index + 1;
                            let all_numeric = stack[args_start..]
                                .iter()
                                .all(|v| matches!(v, Value::Number(_)));
                            if all_numeric && stack.len() - args_start == jit.arity {
                                let arguments = stack.split_off(args_start);
                                stack.pop(); // remove the function value
                                let f64_args: Vec<f64> = arguments
                                    .iter()
                                    .map(|v| match v {
                                        Value::Number(n) => *n,
                                        _ => unreachable!(),
                                    })
                                    .collect();
                                let result = crate::native::call(jit.pointer, &f64_args);
                                stack.push(Value::Number(result));
                                continue;
                            }
                        }

                        if function.chunk.is_some() {
                            let name = function.name.as_deref().unwrap_or("anonymous");
                            if argc != function.params.len() {
                                return Err(GoonError::runtime(
                                    format!(
                                        "function '{}' expects {} argument(s), got {}",
                                        name,
                                        function.params.len(),
                                        argc
                                    ),
                                    Some(span),
                                ));
                            }
                            if interp.depth >= interp.max_depth {
                                return Err(GoonError::runtime(
                                    "maximum call depth exceeded",
                                    Some(span),
                                ));
                            }
                            interp.depth += 1;
                            let arguments = stack.split_off(callee_index + 1);
                            stack.pop();
                            let env = Env::child_with_capacity(
                                &function.closure,
                                function.params.len() + 1,
                            );
                            if let Some(name) = &function.name {
                                env.define(name.clone(), Value::Function(function.clone()), false);
                            }
                            for (param, value) in function.params.iter().zip(arguments) {
                                env.define(param.clone(), value, true);
                            }
                            frames.push(Frame {
                                chunk: function.chunk.clone().expect("checked above"),
                                ip: 0,
                                env,
                                stack_base: stack.len(),
                                scope_base: scopes.len(),
                                name: function.name.clone(),
                                call_span: span,
                            });
                        } else {
                            let arguments = stack.split_off(callee_index + 1);
                            stack.pop();
                            let value =
                                interp.call_value(Value::Function(function), arguments, span)?;
                            stack.push(value);
                        }
                    }
                    Value::Jit(function) => {
                        let args_start = callee_index + 1;
                        // The JIT only accepts numeric arguments. Any non-number
                        // argument falls back to the interpreter.
                        let all_numeric = stack[args_start..]
                            .iter()
                            .all(|v| matches!(v, Value::Number(_)));
                        if all_numeric {
                            let arguments = stack.split_off(args_start);
                            stack.pop(); // remove the function value
                            let f64_args: Vec<f64> = arguments
                                .iter()
                                .map(|v| match v {
                                    Value::Number(n) => *n,
                                    _ => unreachable!(),
                                })
                                .collect();
                            let result = crate::native::call(function.pointer, &f64_args);
                            stack.push(Value::Number(result));
                            continue;
                        }
                        let arguments = stack.split_off(args_start);
                        stack.pop();
                        let value =
                            interp.call_value(Value::Jit(function), arguments, span)?;
                        stack.push(value);
                    }
                    other => {
                        return Err(GoonError::runtime(
                            format!("{} is not callable", type_name(&other)),
                            Some(span),
                        )
                        .with_hint(
                            "only functions can be called with (...); check that the value is a function",
                        ))
                    }
                }
            }
            Op::Return => {
                let value = stack.pop().unwrap_or(Value::Nil);
                if frames.len() == 1 {
                    if top_level {
                        return Err(GoonError::runtime(
                            "'return' used outside a function",
                            Some(span),
                        ));
                    }
                    return Ok(value);
                }
                let frame = frames.pop().expect("caller frame");
                stack.truncate(frame.stack_base);
                scopes.truncate(frame.scope_base);
                interp.depth -= 1;
                stack.push(value);
            }
            Op::IterInit => {
                let value = stack.pop().unwrap_or(Value::Nil);
                let values: Vec<Value> = match &value {
                    Value::List(list) => list.borrow().clone(),
                    Value::String(text) => text
                        .chars()
                        .map(|ch| Value::string(ch.to_string()))
                        .collect(),
                    Value::Map(map) => {
                        map.borrow().keys().into_iter().map(Value::string).collect()
                    }
                    other => {
                        return Err(GoonError::runtime(
                            format!("cannot iterate over {}", type_name(other)),
                            Some(span),
                        )
                        .with_hint("for ... in works with lists, strings, and maps"))
                    }
                };
                let mut state = MapData::new();
                state.set("values".to_string(), Value::list(values));
                state.set("position".to_string(), Value::Number(0.0));
                stack.push(Value::map(state));
            }
            Op::IterNext(target) => {
                let state = stack.last().cloned().unwrap_or(Value::Nil);
                let mut finished = false;
                let mut next = Value::Nil;
                match &state {
                    Value::Map(map) => {
                        let mut data = map.borrow_mut();
                        let position = match data.get("position") {
                            Some(Value::Number(number)) => *number,
                            _ => 0.0,
                        };
                        let values = data.get("values").cloned();
                        match values {
                            Some(Value::List(list)) => {
                                if position as usize >= list.borrow().len() {
                                    finished = true;
                                } else {
                                    next = list.borrow()[position as usize].clone();
                                    data.set(
                                        "position".to_string(),
                                        Value::Number(position + 1.0),
                                    );
                                }
                            }
                            _ => finished = true,
                        }
                    }
                    _ => finished = true,
                }
                if finished {
                    stack.pop();
                    frames[frame_index].ip = target as usize;
                } else {
                    stack.push(next);
                }
            }
            Op::BinaryConst { op, constant } => {
                let left = stack.pop().unwrap_or(Value::Nil);
                let right = chunk.constants[constant as usize].clone();
                stack.push(apply_binary(code_binary(op), left, right, span)?);
            }
            Op::BinaryLocal { op, depth, slot, name } => {
                let env = frames[frame_index].env.clone();
                let label = name_at(&chunk, name);
                let left = stack.pop().unwrap_or(Value::Nil);
                let right = match env.get_local(depth, slot, label) {
                    Some(value) => value,
                    None => env
                        .get(label)
                        .ok_or_else(|| undefined_error(label, span, &env))?,
                };
                stack.push(apply_binary(code_binary(op), left, right, span)?);
            }
            Op::AddStoreLocal { depth, slot, name } => {
                let suffix = stack.pop().unwrap_or(Value::Nil);
                let old = stack.pop().unwrap_or(Value::Nil);
                let env = frames[frame_index].env.clone();
                let label = name_at(&chunk, name).to_string();
                if let (Value::String(_), Value::String(suffix_text)) = (&old, &suffix) {
                    if env.same_string_local(depth, slot, &label, &old) {
                        let text = (*suffix_text).clone();
                        drop(old);
                        env.append_string_local(depth, slot, &label, &text)
                            .map_err(|error| assign_error(error, &label, span))?;
                        continue;
                    }
                }
                let result = apply_binary(BinaryOp::Add, old, suffix, span)?;
                env.set_local(depth, slot, &label, result)
                    .map_err(|error| assign_error(error, &label, span))?;
            }
            Op::SubStoreLocal { depth, slot, name } => {
                let suffix = stack.pop().unwrap_or(Value::Nil);
                let old = stack.pop().unwrap_or(Value::Nil);
                let env = frames[frame_index].env.clone();
                let label = name_at(&chunk, name).to_string();
                let result = apply_binary(BinaryOp::Sub, old, suffix, span)?;
                env.set_local(depth, slot, &label, result)
                    .map_err(|error| assign_error(error, &label, span))?;
            }
            Op::ForRangeInit { depth, slot, name, start: _, end: _end, step: _step, body } => {
                let start_val = stack.pop().unwrap_or(Value::Number(0.0));
                let env = frames[frame_index].env.clone();
                let label = name_at(&chunk, name).to_string();
                env.set_local(depth, slot, &label, start_val)
                    .map_err(|error| assign_error(error, &label, span))?;
                frames[frame_index].ip = body as usize;
            }
            Op::ForRangeNext { depth, slot, name, end, step, body, end_target } => {
                let env = frames[frame_index].env.clone();
                let label = name_at(&chunk, name).to_string();
                let current = match env.get_local(depth, slot, &label) {
                    Some(v) => v,
                    None => env.get(&label).unwrap_or(Value::Nil),
                };
                let step_val = chunk.constants[step as usize].clone();
                let end_val = chunk.constants[end as usize].clone();
                let new_val = apply_binary(BinaryOp::Add, current, step_val, span)?;
                env.set_local(depth, slot, &label, new_val.clone())
                    .map_err(|error| assign_error(error, &label, span))?;
                let cmp = apply_binary(BinaryOp::Lt, new_val.clone(), end_val, span)?;
                let continue_loop = truthy(&cmp);
                if continue_loop {
                    frames[frame_index].ip = body as usize;
                } else {
                    frames[frame_index].ip = end_target as usize;
                }
            }
            Op::CompareConstJump { op, constant, target } => {
                let left = stack.pop().unwrap_or(Value::Nil);
                let right = chunk.constants[constant as usize].clone();
                let result = apply_binary(code_binary(op), left, right, span)?;
                if !truthy(&result) {
                    frames[frame_index].ip = target as usize;
                }
            }
            Op::CompareLocalJump { op, depth, slot, name, target } => {
                let env = frames[frame_index].env.clone();
                let label = name_at(&chunk, name);
                let left = stack.pop().unwrap_or(Value::Nil);
                let right = match env.get_local(depth, slot, label) {
                    Some(value) => value,
                    None => env
                        .get(label)
                        .ok_or_else(|| undefined_error(label, span, &env))?,
                };
                let result = apply_binary(code_binary(op), left, right, span)?;
                if !truthy(&result) {
                    frames[frame_index].ip = target as usize;
                }
            }
        }
    }
}
fn undefined_error(name: &str, span: Span, env: &Env) -> GoonError {
    let mut err = GoonError::runtime(format!("undefined variable '{}'", name), Some(span));
    if let Some(suggestion) = crate::interpreter::suggest_name(name, env) {
        err = err.with_hint(format!("did you mean '{}'?", suggestion));
    } else {
        err = err.with_hint(
            "define it with 'let name = ...;' before using it, or check the spelling",
        );
    }
    err
}

fn assign_error(kind: crate::value::SetError, name: &str, span: Span) -> GoonError {
    use crate::value::SetError;
    match kind {
        SetError::Undefined => GoonError::runtime(
            format!("undefined variable '{}'", name),
            Some(span),
        ),
        SetError::Immutable => GoonError::runtime(
            format!("cannot assign to constant '{}'", name),
            Some(span),
        )
        .with_hint("variables declared with 'const' cannot be reassigned; use 'let' if it should change"),
    }
}
