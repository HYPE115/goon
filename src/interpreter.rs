use std::collections::HashMap;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::ast::{BinaryOp, Block, Expr, LogicalOp, Stmt, UnaryOp};
use crate::builtins;
use crate::error::GoonError;
use crate::permissions::Permissions;
use crate::span::Span;
use crate::value::{
    deep_equal, format_value, truthy, type_name, Env, GoonFunction, MapData, SetError, Value,
};

pub enum Flow {
    Normal,
    Return(Value, Span),
    Break(Span),
    Continue(Span),
}

pub struct Interpreter {
    pub globals: Env,
    pub args: Vec<String>,
    pub script: Option<String>,
    /// Privilege ring and granted permissions for this program.
    pub permissions: Permissions,
    /// Modules already imported, keyed by canonical path.
    pub loaded_modules: Vec<(String, Value)>,
    /// Modules currently being imported, used to detect cycles.
    pub loading_modules: Vec<String>,
    rng_state: u64,
    pub(crate) depth: usize,
    pub(crate) max_depth: usize,
    /// Byte ceiling for process memory (0 = unlimited).
    pub memory_limit: u64,
    /// Statements/instructions left before the next memory check.
    pub memory_countdown: u32,
    /// Cache for hot JIT compilation: maps a function pointer to its call count
    /// and compiled native code (if any).
    pub jit_cache: HashMap<usize, JitEntry>,
}

/// Cache for hot JIT compilation: maps a function pointer to its call count
/// and compiled native code (if any).
pub(crate) struct JitEntry {
    pub(crate) call_count: u64,
    pub(crate) jit: Option<crate::value::JitValue>,
    /// Keeps the function alive while its JIT code is cached, so the
    /// allocation address can never be reused by a different function.
    #[allow(dead_code)]
    pub(crate) keep: Option<crate::value::Value>,
}

/// Number of times a function must be called before the VM attempts to compile
/// it to native x86-64 code.
pub(crate) const JIT_THRESHOLD: u64 = 1;

impl Interpreter {
    pub fn new(args: Vec<String>) -> Self {
        let globals = Env::new_root();
        builtins::install(&globals);
        Self {
            globals,
            args,
            script: None,
            permissions: Permissions::default(),
            loaded_modules: Vec::new(),
            loading_modules: Vec::new(),
            rng_state: seed(),
            depth: 0,
            max_depth: 3000,
            memory_limit: crate::memory::DEFAULT_LIMIT,
            memory_countdown: 0,
            jit_cache: HashMap::new(),
        }
    }

    pub fn run(&mut self, program: &[Stmt]) -> Result<(), GoonError> {
        let globals = self.globals.clone();
        self.run_in(program, &globals)
    }

    /// Runs a resolved top-level program, preferring the bytecode VM.
    pub fn run_compiled(&mut self, program: &[Stmt]) -> Result<(), GoonError> {
        let globals = self.globals.clone();
        self.run_in_vm(program, &globals)
    }

    /// Runs a resolved program in `env` through the VM when it compiles, and
    /// falls back to the tree-walker otherwise.
    pub fn run_in_vm(&mut self, program: &[Stmt], env: &Env) -> Result<(), GoonError> {
        match crate::vm::compile(program) {
            Some(chunk) => {
                crate::vm::run(self, chunk, env.clone(), true)?;
                Ok(())
            }
            None => self.run_in(program, env),
        }
    }

    /// Execute a program in a specific environment. Used by `import` to run a
    /// module in its own scope.
    pub fn run_in(&mut self, program: &[Stmt], env: &Env) -> Result<(), GoonError> {
        match self.exec_block(program, env)? {
            Flow::Normal => Ok(()),
            Flow::Return(_, span) => Err(GoonError::runtime(
                "'return' used outside a function",
                Some(span),
            )),
            Flow::Break(span) => Err(GoonError::runtime(
                "'break' used outside a loop",
                Some(span),
            )),
            Flow::Continue(span) => Err(GoonError::runtime(
                "'continue' used outside a loop",
                Some(span),
            )),
        }
    }

    pub fn eval_expression(&mut self, expr: &Expr) -> Result<Value, GoonError> {
        let globals = self.globals.clone();
        self.eval(expr, &globals)
    }

    pub fn next_random(&mut self) -> f64 {
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        let value = x.wrapping_mul(0x2545_F491_4F6C_DD1D);
        (value >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn random_below(&mut self, bound: f64) -> f64 {
        if bound <= 0.0 || !bound.is_finite() {
            return 0.0;
        }
        (self.next_random() * bound).floor()
    }

    fn block_has_declarations(stmts: &[Stmt]) -> bool {
        stmts
            .iter()
            .any(|stmt| matches!(stmt, Stmt::Let { .. } | Stmt::FunctionDecl { .. }))
    }

    fn exec_block(&mut self, stmts: &[Stmt], env: &Env) -> Result<Flow, GoonError> {
        let has_function_decl = stmts
            .iter()
            .any(|stmt| matches!(stmt, Stmt::FunctionDecl { .. }));
        self.exec_block_with(stmts, env, has_function_decl)
    }

    fn exec_block_with(
        &mut self,
        stmts: &[Stmt],
        env: &Env,
        has_function_decl: bool,
    ) -> Result<Flow, GoonError> {
        if has_function_decl {
            for stmt in stmts {
                if let Stmt::FunctionDecl {
                    name, params, body, ..
                } = stmt
                {
                    let function = self.make_function(Some(name.clone()), params, body, env);
                    env.define(name.clone(), function, true);
                }
            }
        }

        for stmt in stmts {
            if has_function_decl && matches!(stmt, Stmt::FunctionDecl { .. }) {
                continue;
            }
            if self.memory_limit != 0 {
                if self.memory_countdown == 0 {
                    self.memory_countdown = 4096;
                    if let Some(message) = crate::memory::check_against(self.memory_limit) {
                        return Err(GoonError::runtime(message, Some(stmt.span())));
                    }
                } else {
                    self.memory_countdown -= 1;
                }
            }
            match self.exec_stmt(stmt, env)? {
                Flow::Normal => {}
                flow => return Ok(flow),
            }
        }
        Ok(Flow::Normal)
    }

    fn make_function(
        &self,
        name: Option<String>,
        params: &[String],
        body: &Block,
        env: &Env,
    ) -> Value {
        let has_function_decl = body
            .stmts
            .iter()
            .any(|stmt| matches!(stmt, Stmt::FunctionDecl { .. }));
        Value::Function(Rc::new(GoonFunction {
            name,
            params: params.to_vec(),
            body: body.clone(),
            closure: env.clone(),
            has_function_decl,
            chunk: None,
        }))
    }

    fn exec_stmt(&mut self, stmt: &Stmt, env: &Env) -> Result<Flow, GoonError> {
        match stmt {
            Stmt::Let {
                name,
                value,
                mutable,
                ..
            } => {
                let value = self.eval(value, env)?;
                env.define(name.clone(), value, *mutable);
                Ok(Flow::Normal)
            }
            Stmt::FunctionDecl {
                name, params, body, ..
            } => {
                let function = self.make_function(Some(name.clone()), params, body, env);
                env.define(name.clone(), function, true);
                Ok(Flow::Normal)
            }
            Stmt::If {
                condition,
                then_branch,
                else_branch,
                ..
            } => {
                if truthy(&self.eval(condition, env)?) {
                    if Self::block_has_declarations(&then_branch.stmts) {
                        let child = Env::child(env);
                        self.exec_block(&then_branch.stmts, &child)
                    } else {
                        self.exec_block(&then_branch.stmts, env)
                    }
                } else if let Some(alternative) = else_branch {
                    match &**alternative {
                        Stmt::If { .. } => self.exec_stmt(alternative, env),
                        Stmt::Block(block) => {
                            if Self::block_has_declarations(&block.stmts) {
                                let child = Env::child(env);
                                self.exec_block(&block.stmts, &child)
                            } else {
                                self.exec_block(&block.stmts, env)
                            }
                        }
                        other => {
                            let child = Env::child(env);
                            self.exec_stmt(other, &child)
                        }
                    }
                } else {
                    Ok(Flow::Normal)
                }
            }
            Stmt::While {
                condition, body, ..
            } => {
                let body_has_decls = Self::block_has_declarations(&body.stmts);
                loop {
                    if !truthy(&self.eval(condition, env)?) {
                        break;
                    }
                    let result = if body_has_decls {
                        let child = Env::child(env);
                        self.exec_block(&body.stmts, &child)?
                    } else {
                        self.exec_block(&body.stmts, env)?
                    };
                    match result {
                        Flow::Normal | Flow::Continue(_) => {}
                        Flow::Break(_) => break,
                        flow => return Ok(flow),
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::ForC {
                init,
                test,
                update,
                body,
                ..
            } => {
                let loop_env = Env::child(env);
                if let Some(init) = init {
                    self.exec_stmt(init, &loop_env)?;
                }
                let body_has_decls = Self::block_has_declarations(&body.stmts);
                loop {
                    if let Some(test) = test {
                        if !truthy(&self.eval(test, &loop_env)?) {
                            break;
                        }
                    }
                    let result = if body_has_decls {
                        let child = Env::child(&loop_env);
                        self.exec_block(&body.stmts, &child)?
                    } else {
                        self.exec_block(&body.stmts, &loop_env)?
                    };
                    match result {
                        Flow::Break(_) => break,
                        Flow::Normal | Flow::Continue(_) => {}
                        flow => return Ok(flow),
                    }
                    if let Some(update) = update {
                        self.exec_stmt(update, &loop_env)?;
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::ForIn {
                name,
                iterable,
                body,
                span,
            } => {
                let value = self.eval(iterable, env)?;
                let values: Vec<Value> = match &value {
                    Value::List(list) => list.borrow().clone(),
                    Value::String(text) => text
                        .chars()
                        .map(|ch| Value::string(ch.to_string()))
                        .collect(),
                    Value::Map(map) => map.borrow().keys().into_iter().map(Value::string).collect(),
                    other => {
                        return Err(GoonError::runtime(
                            format!("cannot iterate over {}", type_name(other)),
                            Some(*span),
                        )
                        .with_hint("for ... in works with lists, strings, and maps"))
                    }
                };

                for item in values {
                    let child = Env::child(env);
                    child.define(name.clone(), item, true);
                    match self.exec_block(&body.stmts, &child)? {
                        Flow::Break(_) => break,
                        Flow::Normal | Flow::Continue(_) => {}
                        flow => return Ok(flow),
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::Return { value, span } => {
                let value = match value {
                    Some(expr) => self.eval(expr, env)?,
                    None => Value::Nil,
                };
                Ok(Flow::Return(value, *span))
            }
            Stmt::Break(span) => Ok(Flow::Break(*span)),
            Stmt::Continue(span) => Ok(Flow::Continue(*span)),
            Stmt::Block(block) => {
                if Self::block_has_declarations(&block.stmts) {
                    let child = Env::child(env);
                    self.exec_block(&block.stmts, &child)
                } else {
                    self.exec_block(&block.stmts, env)
                }
            }
            Stmt::Expr(expr) => {
                self.eval(expr, env)?;
                Ok(Flow::Normal)
            }
            Stmt::Assign {
                target,
                op,
                value,
                span,
            } => {
                self.assign(target, *op, value, *span, env)?;
                Ok(Flow::Normal)
            }
        }
    }

    fn assign(
        &mut self,
        target: &Expr,
        op: Option<BinaryOp>,
        rhs: &Expr,
        span: Span,
        env: &Env,
    ) -> Result<(), GoonError> {
        match target {
            Expr::Ident {
                name,
                local,
                span: name_span,
            } => {
                let mut resolved = None;
                if let Some(local) = local {
                    resolved = env.get_slot_local(local.depth, local.slot, name);
                }
                let fast = resolved.is_some();
                let (old, mutable) = match resolved {
                    Some(pair) => pair,
                    None => env.get_slot(name).ok_or_else(|| {
                        let mut err = GoonError::runtime(
                            format!("undefined variable '{}'", name),
                            Some(*name_span),
                        );
                        if let Some(suggestion) = suggest_name(name, env) {
                            err = err.with_hint(format!("did you mean '{}'?", suggestion));
                        } else {
                            err = err.with_hint(
                                "define it with 'let name = ...;' before using it, or check the spelling",
                            );
                        }
                        err
                    })?,
                };
                let mut value = self.eval(rhs, env)?;
                if let Some(op) = op {
                    // `text += suffix` in a loop: when the slot still holds the
                    // value we just read, drop our clone and append inside the
                    // slot. The string is then uniquely owned and grows in
                    // place instead of being copied every iteration.
                    if op == BinaryOp::Add && fast && mutable {
                        if let (Value::String(_), Value::String(suffix)) = (&old, &value) {
                            if let Some(local) = local {
                                if env.same_string_local(local.depth, local.slot, name, &old) {
                                    let suffix_text = suffix.clone();
                                    drop(old);
                                    env.append_string_local(
                                        local.depth,
                                        local.slot,
                                        name,
                                        &suffix_text,
                                    )
                                    .map_err(|error| match error {
                                        SetError::Immutable => GoonError::runtime(
                                            format!("cannot assign to constant '{}'", name),
                                            Some(*name_span),
                                        ),
                                        SetError::Undefined => GoonError::runtime(
                                            format!("undefined variable '{}'", name),
                                            Some(*name_span),
                                        ),
                                    })?;
                                    return Ok(());
                                }
                            }
                        }
                    }
                    value = apply_binary(op, old, value, span)?;
                }
                if !mutable {
                    return Err(GoonError::runtime(
                        format!("cannot assign to constant '{}'", name),
                        Some(*name_span),
                    ));
                }
                let written = if fast {
                    match local {
                        Some(local) => env.set_local(local.depth, local.slot, name, value),
                        None => env.set(name, value),
                    }
                } else {
                    env.set(name, value)
                };
                written.map_err(|error| match error {
                    SetError::Undefined => {
                        let mut err = GoonError::runtime(
                            format!("undefined variable '{}'", name),
                            Some(*name_span),
                        );
                        if let Some(suggestion) = suggest_name(name, env) {
                            err = err.with_hint(format!("did you mean '{}'?", suggestion));
                        }
                        err
                    }
                    SetError::Immutable => GoonError::runtime(
                        format!("cannot assign to constant '{}'", name),
                        Some(*name_span),
                    )
                    .with_hint("variables declared with 'const' cannot be reassigned; use 'let' if it should change"),
                })?;
                Ok(())
            }
            Expr::Index {
                object,
                index,
                span: index_span,
            } => {
                let object = self.eval(object, env)?;
                let index = self.eval(index, env)?;
                let mut value = self.eval(rhs, env)?;
                if let Some(op) = op {
                    let old = self.read_index(&object, &index, *index_span)?;
                    value = apply_binary(op, old, value, span)?;
                }
                self.write_index(&object, &index, value, *index_span)
            }
            _ => Err(GoonError::runtime(
                "invalid assignment target",
                Some(target.span()),
            )),
        }
    }

    pub fn eval(&mut self, expr: &Expr, env: &Env) -> Result<Value, GoonError> {
        match expr {
            Expr::Number(value, _) => Ok(Value::Number(*value)),
            Expr::String(value, _) => Ok(Value::string(value.clone())),
            Expr::Bool(value, _) => Ok(Value::Bool(*value)),
            Expr::Nil(_) => Ok(Value::Nil),
            Expr::Ident { name, local, span } => {
                if let Some(local) = local {
                    if let Some(value) = env.get_local(local.depth, local.slot, name) {
                        return Ok(value);
                    }
                }
                env.get(name).ok_or_else(|| {
                    let mut err = GoonError::runtime(
                        format!("undefined variable '{}'", name),
                        Some(*span),
                    );
                    if let Some(suggestion) = suggest_name(name, env) {
                        err = err.with_hint(format!("did you mean '{}'?", suggestion));
                    } else {
                        err = err.with_hint(
                            "define it with 'let name = ...;' before using it, or check the spelling",
                        );
                    }
                    err
                })
            }
            Expr::List(elements, _) => {
                let mut values = Vec::with_capacity(elements.len());
                for element in elements {
                    values.push(self.eval(element, env)?);
                }
                Ok(Value::list(values))
            }
            Expr::Map(entries, _) => {
                let mut map = MapData::new();
                for (key, value) in entries {
                    let value = self.eval(value, env)?;
                    map.set(key.clone(), value);
                }
                Ok(Value::map(map))
            }
            Expr::Function {
                name, params, body, ..
            } => Ok(self.make_function(name.clone(), params, body, env)),
            Expr::Unary { op, operand, span } => {
                let value = self.eval(operand, env)?;
                match op {
                    UnaryOp::Not => Ok(Value::Bool(!truthy(&value))),
                    UnaryOp::Neg | UnaryOp::Pos => match value {
                        Value::Number(number) => Ok(Value::Number(if *op == UnaryOp::Neg {
                            -number
                        } else {
                            number
                        })),
                        other => Err(GoonError::runtime(
                            format!(
                                "operator '{}' expects a number, got {}",
                                if *op == UnaryOp::Neg { "-" } else { "+" },
                                type_name(&other)
                            ),
                            Some(*span),
                        )),
                    },
                }
            }
            Expr::Logical {
                op, left, right, ..
            } => {
                let left = self.eval(left, env)?;
                match op {
                    LogicalOp::Or => {
                        if truthy(&left) {
                            Ok(left)
                        } else {
                            self.eval(right, env)
                        }
                    }
                    LogicalOp::And => {
                        if truthy(&left) {
                            self.eval(right, env)
                        } else {
                            Ok(left)
                        }
                    }
                }
            }
            Expr::Binary {
                op,
                left,
                right,
                span,
            } => {
                let left = self.eval(left, env)?;
                let right = self.eval(right, env)?;
                apply_binary(*op, left, right, *span)
            }
            Expr::Call { callee, args, span } => {
                let callee = self.eval(callee, env)?;
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.eval(arg, env)?);
                }
                self.call_value(callee, values, *span)
            }
            Expr::Index {
                object,
                index,
                span,
            } => {
                let object = self.eval(object, env)?;
                let index = self.eval(index, env)?;
                self.read_index(&object, &index, *span)
            }
        }
    }

    pub fn call_value(
        &mut self,
        callee: Value,
        args: Vec<Value>,
        span: Span,
    ) -> Result<Value, GoonError> {
        match callee {
            Value::Native(native) => {
                builtins::call(self, &native, args, span).map_err(|error| error.with_span(span))
            }
            Value::Function(function) => self.call_function(&function, args, span),
            Value::Jit(function) => {
                let mut numbers = Vec::with_capacity(args.len());
                for argument in &args {
                    match argument {
                        Value::Number(number) => numbers.push(*number),
                        other => {
                            return Err(GoonError::runtime(
                                format!(
                                    "native function '{}' expects numbers, got {}",
                                    function.name,
                                    type_name(other)
                                ),
                                Some(span),
                            ))
                        }
                    }
                }
                if numbers.len() != function.arity {
                    return Err(GoonError::runtime(
                        format!(
                            "function '{}' expects {} argument(s), got {}",
                            function.name,
                            function.arity,
                            numbers.len()
                        ),
                        Some(span),
                    ));
                }
                Ok(Value::Number(crate::native::call(function.pointer, &numbers)))
            }
            other => Err(GoonError::runtime(
                format!("{} is not callable", type_name(&other)),
                Some(span),
            )
            .with_hint(
                "only functions can be called with (...); check that the value is a function",
            )),
        }
    }

    fn call_function(
        &mut self,
        function: &Rc<GoonFunction>,
        args: Vec<Value>,
        span: Span,
    ) -> Result<Value, GoonError> {
        let name = function.name.as_deref().unwrap_or("anonymous");
        if args.len() != function.params.len() {
            return Err(GoonError::runtime(
                format!(
                    "function '{}' expects {} argument(s), got {}",
                    name,
                    function.params.len(),
                    args.len()
                ),
                Some(span),
            ));
        }
        if self.depth >= self.max_depth {
            return Err(GoonError::runtime(
                "maximum call depth exceeded",
                Some(span),
            ));
        }

        self.depth += 1;
        let result = (|| {
            let env = Env::child_with_capacity(&function.closure, function.params.len() + 1);
            if let Some(name) = &function.name {
                env.define(name.clone(), Value::Function(function.clone()), false);
            }
            for (param, value) in function.params.iter().zip(args) {
                env.define(param.clone(), value, true);
            }
            if let Some(chunk) = &function.chunk {
                return crate::vm::run(self, chunk.clone(), env, false);
            }
            match self.exec_block_with(&function.body.stmts, &env, function.has_function_decl)? {
                Flow::Normal => Ok(Value::Nil),
                Flow::Return(value, _) => Ok(value),
                Flow::Break(span) => Err(GoonError::runtime(
                    "'break' used outside a loop",
                    Some(span),
                )),
                Flow::Continue(span) => Err(GoonError::runtime(
                    "'continue' used outside a loop",
                    Some(span),
                )),
            }
        })();
        self.depth -= 1;
        result.map_err(|err| err.push_frame(format!("function '{}'", name), span))
    }

    pub(crate) fn read_index(&self, object: &Value, index: &Value, span: Span) -> Result<Value, GoonError> {
        match object {
            Value::List(list) => {
                let position = integer_index(index, span, "list index")?;
                let list = list.borrow();
                match normalize_index(list.len(), position) {
                    Some(position) => Ok(list[position].clone()),
                    None => Err(GoonError::runtime(
                        format!(
                            "index {} is out of bounds for a list of length {}",
                            position,
                            list.len()
                        ),
                        Some(span),
                    )
                    .with_hint("valid list indices are 0 to len(list)-1; negative indices count from the end")),
                }
            }
            Value::String(text) => {
                let position = integer_index(index, span, "string index")?;
                // ASCII strings are the common case (HTML, CSS, JS, source
                // code): index the bytes directly instead of collecting every
                // character into a Vec on each access.
                let ascii = text.is_ascii();
                let length = if ascii {
                    text.len()
                } else {
                    text.chars().count()
                };
                match normalize_index(length, position) {
                    Some(position) => {
                        let character = if ascii {
                            text.as_bytes()[position] as char
                        } else {
                            text.chars().nth(position).unwrap_or('\0')
                        };
                        Ok(Value::string(character.to_string()))
                    }
                    None => Err(GoonError::runtime(
                        format!(
                            "index {} is out of bounds for a string of length {}",
                            position,
                            length
                        ),
                        Some(span),
                    )
                    .with_hint("valid string indices are 0 to len(string)-1; negative indices count from the end")),
                }
            }
            Value::Map(map) => {
                let key = match index {
                    Value::String(key) => key,
                    other => {
                        return Err(GoonError::runtime(
                            format!("map keys must be strings, got {}", type_name(other)),
                            Some(span),
                        ))
                    }
                };
                Ok(map.borrow().get(key).cloned().unwrap_or(Value::Nil))
            }
            other => Err(GoonError::runtime(
                format!("cannot index {}", type_name(other)),
                Some(span),
            )),
        }
    }

    pub(crate) fn write_index(
        &self,
        object: &Value,
        index: &Value,
        value: Value,
        span: Span,
    ) -> Result<(), GoonError> {
        match object {
            Value::List(list) => {
                let position = integer_index(index, span, "list index")?;
                let mut list = list.borrow_mut();
                let len = list.len();
                let position = if position < 0 {
                    len as i64 + position
                } else {
                    position
                };
                if position < 0 || position > len as i64 {
                    return Err(GoonError::runtime(
                        format!(
                            "index {} is out of bounds for a list of length {}",
                            position, len
                        ),
                        Some(span),
                    )
                    .with_hint("valid list indices are 0 to len(list)-1, or len(list) to append; negative indices count from the end"));
                }
                let position = position as usize;
                if position == len {
                    list.push(value);
                } else {
                    list[position] = value;
                }
                Ok(())
            }
            Value::Map(map) => {
                let key = match index {
                    Value::String(key) => key,
                    other => {
                        return Err(GoonError::runtime(
                            format!("map keys must be strings, got {}", type_name(other)),
                            Some(span),
                        ))
                    }
                };
                map.borrow_mut().set((**key).clone(), value);
                Ok(())
            }
            Value::String(_) => Err(GoonError::runtime("strings are immutable", Some(span))),
            other => Err(GoonError::runtime(
                format!("cannot assign to an index of {}", type_name(other)),
                Some(span),
            )),
        }
    }
}

fn integer_index(value: &Value, span: Span, what: &str) -> Result<i64, GoonError> {
    match value {
        Value::Number(number)
            if number.is_finite()
                && number.fract() == 0.0
                && *number >= i64::MIN as f64
                && *number <= i64::MAX as f64 =>
        {
            Ok(*number as i64)
        }
        other => Err(GoonError::runtime(
            format!("{} must be an integer, got {}", what, type_name(other)),
            Some(span),
        )),
    }
}

fn normalize_index(len: usize, index: i64) -> Option<usize> {
    let position = if index < 0 { len as i64 + index } else { index };
    if position < 0 || position >= len as i64 {
        None
    } else {
        Some(position as usize)
    }
}

pub fn apply_binary(
    op: BinaryOp,
    left: Value,
    right: Value,
    span: Span,
) -> Result<Value, GoonError> {
    match op {
        BinaryOp::Add => match (left, right) {
            (Value::Number(a), Value::Number(b)) => Ok(Value::Number(a + b)),
            (Value::String(mut text), Value::String(other)) => {
                // Append in place when this string is not shared, so chained
                // concatenation is amortized O(1) per piece instead of O(n).
                Rc::make_mut(&mut text).push_str(&other);
                Ok(Value::String(text))
            }
            (Value::String(mut text), other) => {
                let formatted = format_value(&other);
                Rc::make_mut(&mut text).push_str(&formatted);
                Ok(Value::String(text))
            }
            (other, Value::String(text)) => {
                let mut result = format_value(&other);
                result.push_str(&text);
                Ok(Value::string(result))
            }
            (left, right) => Err(binary_error("+", &left, &right, span)),
        },
        BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod => {
            let (a, b) = match (left, right) {
                (Value::Number(a), Value::Number(b)) => (a, b),
                (left, right) => return Err(binary_error(op_symbol(op), &left, &right, span)),
            };
            match op {
                BinaryOp::Sub => Ok(Value::Number(a - b)),
                BinaryOp::Mul => Ok(Value::Number(a * b)),
                BinaryOp::Div => {
                    if b == 0.0 {
                        Err(GoonError::runtime("division by zero", Some(span))
                            .with_hint("check that the divisor is not 0 before dividing"))
                    } else {
                        Ok(Value::Number(a / b))
                    }
                }
                BinaryOp::Mod => {
                    if b == 0.0 {
                        Err(GoonError::runtime("division by zero", Some(span))
                            .with_hint("check that the divisor is not 0 before dividing"))
                    } else {
                        Ok(Value::Number(a % b))
                    }
                }
                _ => unreachable!(),
            }
        }
        BinaryOp::Eq => Ok(Value::Bool(deep_equal(&left, &right))),
        BinaryOp::Ne => Ok(Value::Bool(!deep_equal(&left, &right))),
        BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
            let numbers = matches!((&left, &right), (Value::Number(_), Value::Number(_)));
            let strings = matches!((&left, &right), (Value::String(_), Value::String(_)));
            if !numbers && !strings {
                return Err(binary_error(op_symbol(op), &left, &right, span));
            }
            let result = match (&left, &right) {
                (Value::Number(a), Value::Number(b)) => match op {
                    BinaryOp::Lt => a < b,
                    BinaryOp::Le => a <= b,
                    BinaryOp::Gt => a > b,
                    BinaryOp::Ge => a >= b,
                    _ => unreachable!(),
                },
                (Value::String(a), Value::String(b)) => match op {
                    BinaryOp::Lt => a < b,
                    BinaryOp::Le => a <= b,
                    BinaryOp::Gt => a > b,
                    BinaryOp::Ge => a >= b,
                    _ => unreachable!(),
                },
                _ => unreachable!(),
            };
            Ok(Value::Bool(result))
        }
    }
}

fn binary_error(op: &str, left: &Value, right: &Value, span: Span) -> GoonError {
    let mut err = GoonError::runtime(
        format!(
            "operator '{}' cannot be applied to {} and {}",
            op,
            type_name(left),
            type_name(right)
        ),
        Some(span),
    );
    if op == "+" {
        err = err.with_hint(
            "use str(...) to convert values to text, or push(list, value) to add to a list",
        );
    } else if matches!(op, "-" | "*" | "/" | "%" | "<" | "<=" | ">" | ">=") {
        err = err.with_hint(
            "this operator works on numbers; use num(...) to convert a value to a number",
        );
    }
    err
}

fn op_symbol(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Add => "+",
        BinaryOp::Sub => "-",
        BinaryOp::Mul => "*",
        BinaryOp::Div => "/",
        BinaryOp::Mod => "%",
        BinaryOp::Eq => "==",
        BinaryOp::Ne => "!=",
        BinaryOp::Lt => "<",
        BinaryOp::Le => "<=",
        BinaryOp::Gt => ">",
        BinaryOp::Ge => ">=",
    }
}

pub(crate) fn suggest_name(name: &str, env: &Env) -> Option<String> {
    let needle = name.to_ascii_lowercase();
    let mut best: Option<(usize, String)> = None;
    for candidate in env.visible_names() {
        let cand = candidate.to_ascii_lowercase();
        if cand == needle {
            return Some(candidate);
        }
        let distance = levenshtein(&needle, &cand);
        let threshold = if needle.len() <= 4 { 1 } else { 2 };
        if distance <= threshold {
            let replace = match &best {
                Some((best_distance, _)) => distance < *best_distance,
                None => true,
            };
            if replace {
                best = Some((distance, candidate));
            }
        }
    }
    best.map(|(_, name)| name)
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = if ca == cb { 0 } else { 1 };
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

fn seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    let mixed = nanos ^ (std::process::id() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    if mixed == 0 {
        0x9E37_79B9_7F4A_7C15
    } else {
        mixed
    }
}
