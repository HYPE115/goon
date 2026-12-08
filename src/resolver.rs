//! Static variable resolution.
//!
//! The parser leaves every identifier unresolved. This pass walks the AST
//! with the same scope structure the interpreter builds at runtime and
//! annotates identifiers that provably refer to one environment slot.
//! Anything that cannot be proven stays unresolved and keeps the dynamic
//! lookup, so resolution is purely an optimization and never changes
//! behavior.
//!
//! A binding is only resolved when no scope between the use and the binding
//! can still declare the same name later: a closure may run after a `let`
//! that follows it in an enclosing block, and then the dynamic lookup would
//! find the newer binding first. Those cases stay unresolved.

use crate::ast::{Block, Expr, Local, Stmt};

struct Scope {
    /// Names declared so far, in slot order (matching the runtime env).
    names: Vec<String>,
    /// Every name this scope may ever declare.
    future: Vec<String>,
}

impl Scope {
    fn with_future(future: Vec<String>) -> Self {
        Scope {
            names: Vec::new(),
            future,
        }
    }

    fn from_names(names: Vec<String>) -> Self {
        Scope {
            future: names.clone(),
            names,
        }
    }

    fn may_declare(&self, name: &str) -> bool {
        self.future.iter().any(|candidate| candidate == name)
    }
}

pub struct Resolver {
    scopes: Vec<Scope>,
}

fn push_unique(list: &mut Vec<String>, name: &str) {
    if !list.iter().any(|candidate| candidate == name) {
        list.push(name.to_string());
    }
}

/// Names declared directly by a block, in source order.
fn declared_names(stmts: &[Stmt]) -> Vec<String> {
    let mut names = Vec::new();
    for stmt in stmts {
        match stmt {
            Stmt::Let { name, .. } | Stmt::FunctionDecl { name, .. } => {
                push_unique(&mut names, name);
            }
            _ => {}
        }
    }
    names
}

fn has_declarations(stmts: &[Stmt]) -> bool {
    stmts
        .iter()
        .any(|stmt| matches!(stmt, Stmt::Let { .. } | Stmt::FunctionDecl { .. }))
}

fn declared_by_stmt(stmt: &Stmt) -> Vec<String> {
    let mut names = Vec::new();
    match stmt {
        Stmt::Let { name, .. } | Stmt::FunctionDecl { name, .. } => push_unique(&mut names, name),
        _ => {}
    }
    names
}

impl Resolver {
    fn new(globals: Vec<String>) -> Self {
        Resolver {
            scopes: vec![Scope::from_names(globals)],
        }
    }

    /// Resolves a top-level program: its statements run directly in the
    /// globals environment.
    pub fn resolve_program(program: &mut [Stmt], globals: Vec<String>) {
        let mut resolver = Resolver::new(globals);
        for name in declared_names(program) {
            push_unique(&mut resolver.scopes[0].future, &name);
        }
        resolver.resolve_stmts(program);
    }

    /// Resolves an imported module: it runs in a child of the globals
    /// environment.
    pub fn resolve_module(program: &mut [Stmt], globals: Vec<String>) {
        let mut resolver = Resolver::new(globals);
        resolver.push_scope(declared_names(program));
        resolver.resolve_stmts(program);
        resolver.pop_scope();
    }

    fn push_scope(&mut self, future: Vec<String>) {
        self.scopes.push(Scope::with_future(future));
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn declare(&mut self, name: &str) {
        let scope = self.scopes.last_mut().expect("a scope is always open");
        push_unique(&mut scope.names, name);
    }

    fn lookup(&self, name: &str) -> Option<Local> {
        for depth in 0..self.scopes.len() {
            let scope = &self.scopes[self.scopes.len() - 1 - depth];
            if let Some(slot) = scope.names.iter().position(|candidate| candidate == name) {
                return Some(Local {
                    depth: depth as u32,
                    slot: slot as u32,
                });
            }
            if scope.may_declare(name) {
                // A later declaration in this scope could shadow the outer
                // binding before a closure runs.
                return None;
            }
        }
        None
    }

    // ------------------------------ statements -----------------------------

    fn resolve_stmts(&mut self, stmts: &mut [Stmt]) {
        // Function declarations are hoisted into the scope before anything
        // else runs.
        for stmt in stmts.iter() {
            if let Stmt::FunctionDecl { name, .. } = stmt {
                self.declare(name);
            }
        }
        for stmt in stmts.iter_mut() {
            self.resolve_stmt(stmt);
        }
    }

    /// A block whose runtime environment is a child only when it declares
    /// names.
    fn resolve_branch(&mut self, block: &mut Block) {
        if has_declarations(&block.stmts) {
            self.push_scope(declared_names(&block.stmts));
            self.resolve_stmts(&mut block.stmts);
            self.pop_scope();
        } else {
            self.resolve_stmts(&mut block.stmts);
        }
    }

    fn resolve_else(&mut self, statement: &mut Stmt) {
        match statement {
            Stmt::If { .. } => self.resolve_stmt(statement),
            Stmt::Block(block) => self.resolve_branch(block),
            other => {
                // The interpreter always opens a child environment here.
                self.push_scope(declared_by_stmt(other));
                self.resolve_stmt(other);
                self.pop_scope();
            }
        }
    }

    fn resolve_function(&mut self, name: Option<&str>, params: &[String], body: &mut Block) {
        // The call environment holds the function's own name, then the
        // parameters, then the body's declarations.
        let mut future = Vec::new();
        if let Some(name) = name {
            push_unique(&mut future, name);
        }
        for param in params {
            push_unique(&mut future, param);
        }
        for declared in declared_names(&body.stmts) {
            push_unique(&mut future, &declared);
        }
        self.push_scope(future);
        if let Some(name) = name {
            self.declare(name);
        }
        for param in params {
            self.declare(param);
        }
        self.resolve_stmts(&mut body.stmts);
        self.pop_scope();
    }

    fn resolve_stmt(&mut self, statement: &mut Stmt) {
        match statement {
            Stmt::Let { name, value, .. } => {
                self.resolve_expr(value);
                self.declare(name);
            }
            Stmt::FunctionDecl {
                name, params, body, ..
            } => {
                // `name` is already in the enclosing scope (hoisting), but the
                // call environment also binds it for recursive calls.
                self.resolve_function(Some(name), params, body);
            }
            Stmt::If {
                condition,
                then_branch,
                else_branch,
                ..
            } => {
                self.resolve_expr(condition);
                self.resolve_branch(then_branch);
                if let Some(alternative) = else_branch {
                    self.resolve_else(alternative);
                }
            }
            Stmt::While {
                condition, body, ..
            } => {
                self.resolve_expr(condition);
                self.resolve_branch(body);
            }
            Stmt::ForC {
                init,
                test,
                update,
                body,
                ..
            } => {
                let mut future = Vec::new();
                if let Some(init) = init {
                    for name in declared_by_stmt(init) {
                        push_unique(&mut future, &name);
                    }
                }
                for name in declared_names(&body.stmts) {
                    push_unique(&mut future, &name);
                }
                // The loop header env also holds the init declaration.
                self.push_scope(future);
                if let Some(init) = init {
                    self.resolve_stmt(init);
                }
                if let Some(test) = test {
                    self.resolve_expr(test);
                }
                self.resolve_branch(body);
                if let Some(update) = update {
                    self.resolve_stmt(update);
                }
                self.pop_scope();
            }
            Stmt::ForIn {
                name,
                iterable,
                body,
                ..
            } => {
                self.resolve_expr(iterable);
                // A fresh iteration environment holds the loop variable and
                // the body's declarations.
                let mut future = vec![name.clone()];
                for declared in declared_names(&body.stmts) {
                    push_unique(&mut future, &declared);
                }
                self.push_scope(future);
                self.declare(name);
                self.resolve_stmts(&mut body.stmts);
                self.pop_scope();
            }
            Stmt::Return { value, .. } => {
                if let Some(value) = value {
                    self.resolve_expr(value);
                }
            }
            Stmt::Break(_) | Stmt::Continue(_) => {}
            Stmt::Block(block) => self.resolve_branch(block),
            Stmt::Expr(expr) => self.resolve_expr(expr),
            Stmt::Assign { target, value, .. } => {
                self.resolve_expr(target);
                self.resolve_expr(value);
            }
        }
    }

    // ------------------------------ expressions ----------------------------

    fn resolve_expr(&mut self, expr: &mut Expr) {
        match expr {
            Expr::Ident { name, local, .. } => {
                *local = self.lookup(name);
            }
            Expr::List(items, _) => {
                for item in items {
                    self.resolve_expr(item);
                }
            }
            Expr::Map(entries, _) => {
                for (_, value) in entries {
                    self.resolve_expr(value);
                }
            }
            Expr::Function {
                name, params, body, ..
            } => self.resolve_function(name.as_deref(), params, body),
            Expr::Unary { operand, .. } => self.resolve_expr(operand),
            Expr::Binary { left, right, .. } | Expr::Logical { left, right, .. } => {
                self.resolve_expr(left);
                self.resolve_expr(right);
            }
            Expr::Call { callee, args, .. } => {
                self.resolve_expr(callee);
                for arg in args {
                    self.resolve_expr(arg);
                }
            }
            Expr::Index { object, index, .. } => {
                self.resolve_expr(object);
                self.resolve_expr(index);
            }
            Expr::Number(..) | Expr::String(..) | Expr::Bool(..) | Expr::Nil(..) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{Block, Expr, Local, Stmt};
    use crate::parser::parse_source;

    fn collect_expr(expr: &Expr, out: &mut Vec<Option<Local>>) {
        match expr {
            Expr::Ident { local, .. } => out.push(*local),
            Expr::List(items, _) => {
                for item in items {
                    collect_expr(item, out);
                }
            }
            Expr::Map(entries, _) => {
                for (_, value) in entries {
                    collect_expr(value, out);
                }
            }
            Expr::Function { body, .. } => collect_block(body, out),
            Expr::Unary { operand, .. } => collect_expr(operand, out),
            Expr::Binary { left, right, .. } | Expr::Logical { left, right, .. } => {
                collect_expr(left, out);
                collect_expr(right, out);
            }
            Expr::Call { callee, args, .. } => {
                collect_expr(callee, out);
                for arg in args {
                    collect_expr(arg, out);
                }
            }
            Expr::Index { object, index, .. } => {
                collect_expr(object, out);
                collect_expr(index, out);
            }
            _ => {}
        }
    }

    fn collect_block(block: &Block, out: &mut Vec<Option<Local>>) {
        for stmt in &block.stmts {
            collect_stmt(stmt, out);
        }
    }

    fn collect_stmt(stmt: &Stmt, out: &mut Vec<Option<Local>>) {
        match stmt {
            Stmt::Let { value, .. } => collect_expr(value, out),
            Stmt::FunctionDecl { body, .. } => collect_block(body, out),
            Stmt::If {
                condition,
                then_branch,
                else_branch,
                ..
            } => {
                collect_expr(condition, out);
                collect_block(then_branch, out);
                if let Some(other) = else_branch {
                    collect_stmt(other, out);
                }
            }
            Stmt::While { condition, body, .. } => {
                collect_expr(condition, out);
                collect_block(body, out);
            }
            Stmt::ForC {
                init,
                test,
                update,
                body,
                ..
            } => {
                if let Some(init) = init {
                    collect_stmt(init, out);
                }
                if let Some(test) = test {
                    collect_expr(test, out);
                }
                collect_block(body, out);
                if let Some(update) = update {
                    collect_stmt(update, out);
                }
            }
            Stmt::ForIn { iterable, body, .. } => {
                collect_expr(iterable, out);
                collect_block(body, out);
            }
            Stmt::Return { value, .. } => {
                if let Some(value) = value {
                    collect_expr(value, out);
                }
            }
            Stmt::Block(block) => collect_block(block, out),
            Stmt::Expr(expr) => collect_expr(expr, out),
            Stmt::Assign { target, value, .. } => {
                collect_expr(target, out);
                collect_expr(value, out);
            }
            _ => {}
        }
    }

    fn resolved(source: &str) -> Vec<Option<Local>> {
        let mut program = parse_source(source).expect("valid source");
        Resolver::resolve_program(&mut program, Vec::new());
        let mut out = Vec::new();
        for stmt in &program {
            collect_stmt(stmt, &mut out);
        }
        out
    }

    #[test]
    fn resolves_a_top_level_local() {
        let locals = resolved("let x = 1; print(x);");
        // `print` is unresolved (no globals were passed), `x` is the global.
        assert_eq!(
            locals,
            vec![None, Some(Local { depth: 0, slot: 0 })]
        );
    }

    #[test]
    fn resolves_parameters_after_the_function_name() {
        let locals = resolved("function f(a) { return a; }");
        assert_eq!(locals, vec![Some(Local { depth: 0, slot: 1 })]);
    }

    #[test]
    fn resolves_through_a_closure_when_safe() {
        let locals = resolved("let x = 1; let g = function() { return x; };");
        // x inside the closure: one call environment, then the outer scope.
        assert_eq!(locals, vec![Some(Local { depth: 1, slot: 0 })]);
    }

    #[test]
    fn leaves_a_shadowed_later_declaration_unresolved() {
        let locals = resolved(
            "if (true) { let g = function() { return x; }; let x = 2; print(g()); }",
        );
        // The closure may run after `let x`, so x must stay dynamic.
        assert_eq!(locals[0], None);
    }

    #[test]
    fn prefers_the_innermost_shadowing_binding() {
        let locals = resolved("let x = 1; function f() { let x = 2; return x; }");
        // return x points into the call environment, not the global x.
        assert_eq!(locals[0], Some(Local { depth: 0, slot: 1 }));
    }
}
