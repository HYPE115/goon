use crate::ast::{BinaryOp, Block, Expr, LogicalOp, Stmt, UnaryOp};
use crate::error::GoonError;
use crate::span::Span;
use crate::token::{Token, TokenKind};

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    pub fn parse(tokens: Vec<Token>) -> Result<Vec<Stmt>, GoonError> {
        Parser::new(tokens).program()
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    fn peek_at(&self, offset: usize) -> &Token {
        &self.tokens[(self.pos + offset).min(self.tokens.len() - 1)]
    }

    fn advance(&mut self) -> Token {
        let token = self.peek().clone();
        if !matches!(token.kind, TokenKind::Eof) {
            self.pos += 1;
        }
        token
    }

    fn is_at(&self, kind: &TokenKind) -> bool {
        std::mem::discriminant(&self.peek().kind) == std::mem::discriminant(kind)
    }

    fn eat(&mut self, kind: &TokenKind) -> bool {
        if self.is_at(kind) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, kind: &TokenKind, message: &str) -> Result<Token, GoonError> {
        if self.is_at(kind) {
            Ok(self.advance())
        } else {
            let found = self.peek();
            let mut err = GoonError::syntax(
                format!("{}, found {}", message, found.kind.describe()),
                found.span,
            );
            err = self.syntax_hint(err, message, &found.kind);
            Err(err)
        }
    }

    fn expect_ident(&mut self, message: &str) -> Result<Token, GoonError> {
        if matches!(self.peek().kind, TokenKind::Ident(_)) {
            Ok(self.advance())
        } else {
            let found = self.peek();
            let mut err = GoonError::syntax(
                format!("{}, found {}", message, found.kind.describe()),
                found.span,
            );
            if matches!(
                found.kind,
                TokenKind::Function
                    | TokenKind::Let
                    | TokenKind::Const
                    | TokenKind::If
                    | TokenKind::Else
                    | TokenKind::While
                    | TokenKind::For
                    | TokenKind::In
                    | TokenKind::Return
                    | TokenKind::Break
                    | TokenKind::Continue
                    | TokenKind::True
                    | TokenKind::False
                    | TokenKind::Nil
                    | TokenKind::And
                    | TokenKind::Or
                    | TokenKind::Not
            ) {
                err = err.with_hint(format!(
                    "'{}' is a keyword and cannot be used as a name",
                    found.kind.describe().trim_matches('\'')
                ));
            }
            Err(err)
        }
    }

    fn syntax_hint(&self, err: GoonError, expected_message: &str, found: &TokenKind) -> GoonError {
        if matches!(found, TokenKind::Eq) && expected_message.contains("')'") {
            return err.with_hint("use '==' to compare values; '=' assigns a value");
        }
        if expected_message.contains("';' after statement") {
            return err.with_hint("statements in GOON end with ';', for example: print(\"hi\");");
        }
        if expected_message.contains("'{' to start a block") {
            return err.with_hint("blocks in GOON are wrapped in braces: if (condition) { ... }");
        }
        if expected_message.contains("'(' after 'if'")
            || expected_message.contains("'(' after 'while'")
        {
            return err
                .with_hint("write the condition in parentheses, for example: if (x > 0) { ... }");
        }
        if expected_message.contains("'(' after 'function'")
            || expected_message.contains("'(' before parameters")
        {
            return err.with_hint(
                "function parameters go in parentheses, for example: function add(a, b) { ... }",
            );
        }
        if matches!(found, TokenKind::Eof) {
            return err
                .with_hint("check for a missing closing brace, bracket, parenthesis, or quote");
        }
        err
    }

    fn program(mut self) -> Result<Vec<Stmt>, GoonError> {
        let mut stmts = Vec::new();
        while !self.is_at(&TokenKind::Eof) {
            if let Some(stmt) = self.statement()? {
                stmts.push(stmt);
            }
        }
        Ok(stmts)
    }

    fn statement(&mut self) -> Result<Option<Stmt>, GoonError> {
        if self.eat(&TokenKind::Semicolon) {
            return Ok(None);
        }

        let kind = self.peek().kind.clone();
        match kind {
            TokenKind::Ident(name)
                if name == "import"
                    && matches!(
                        self.peek_at(1).kind,
                        TokenKind::LBrace | TokenKind::Ident(_)
                    ) =>
            {
                Ok(Some(self.import_stmt()?))
            }
            TokenKind::Let | TokenKind::Const => Ok(Some(self.var_decl(true)?)),
            TokenKind::Function if matches!(&self.peek_at(1).kind, TokenKind::Ident(_)) => {
                Ok(Some(self.function_decl()?))
            }
            TokenKind::If => Ok(Some(self.if_stmt()?)),
            TokenKind::While => Ok(Some(self.while_stmt()?)),
            TokenKind::For => Ok(Some(self.for_stmt()?)),
            TokenKind::Return => Ok(Some(self.return_stmt()?)),
            TokenKind::Break => {
                let token = self.advance();
                self.end_statement()?;
                Ok(Some(Stmt::Break(token.span)))
            }
            TokenKind::Continue => {
                let token = self.advance();
                self.end_statement()?;
                Ok(Some(Stmt::Continue(token.span)))
            }
            TokenKind::LBrace => Ok(Some(Stmt::Block(self.block()?))),
            _ => Ok(Some(self.assignment()?)),
        }
    }

    // `import paths;`, `import {paths};` and `import {joinPath} from "paths";`
    // are sugar for the equivalent `let` binding of the import() builtin.
    fn import_stmt(&mut self) -> Result<Stmt, GoonError> {
        let keyword = self.advance();
        let name;
        if self.eat(&TokenKind::LBrace) {
            name = match self.expect_ident("expected a name to import")?.kind {
                TokenKind::Ident(name) => name,
                _ => unreachable!(),
            };
            if self.eat(&TokenKind::Comma) {
                return Err(GoonError::syntax(
                    "import binds one name per statement",
                    self.peek().span,
                )
                .with_hint("write one import per line, for example: import {fs}; import {json};"));
            }
            self.expect(&TokenKind::RBrace, "expected '}' after the import name")?;
        } else {
            name = match self
                .expect_ident("expected a module name after 'import'")?
                .kind
            {
                TokenKind::Ident(name) => name,
                _ => unreachable!(),
            };
        }

        let mut from: Option<String> = None;
        if let TokenKind::Ident(word) = self.peek().kind.clone() {
            if word == "from" {
                self.advance();
                let token = self.advance();
                match token.kind {
                    TokenKind::String(module) => from = Some(module),
                    other => {
                        return Err(GoonError::syntax(
                            format!(
                                "expected a module name string after 'from', found {}",
                                other.describe()
                            ),
                            token.span,
                        ))
                    }
                }
            }
        }
        self.end_statement()?;

        let span = keyword.span;
        let module = match &from {
            Some(module) => module.clone(),
            None => name.clone(),
        };
        let call = Expr::Call {
            callee: Box::new(Expr::Ident {
                name: "import".to_string(),
                local: None,
                span,
            }),
            args: vec![Expr::String(module, span)],
            span,
        };
        let value = if from.is_some() {
            Expr::Index {
                object: Box::new(call),
                index: Box::new(Expr::String(name.clone(), span)),
                span,
            }
        } else {
            call
        };
        Ok(Stmt::Let {
            name,
            value,
            mutable: true,
            span,
        })
    }

    fn end_statement(&mut self) -> Result<(), GoonError> {
        if self.is_at(&TokenKind::RBrace) || self.is_at(&TokenKind::Eof) {
            return Ok(());
        }
        self.expect(&TokenKind::Semicolon, "expected ';' after statement")?;
        Ok(())
    }

    fn var_decl(&mut self, with_semicolon: bool) -> Result<Stmt, GoonError> {
        let keyword = self.advance();
        let mutable = matches!(keyword.kind, TokenKind::Let);
        let name = self.expect_ident("expected a variable name")?.kind;
        let name = match name {
            TokenKind::Ident(name) => name,
            _ => unreachable!(),
        };
        self.expect(&TokenKind::Eq, "expected '=' in a variable declaration")?;
        let value = self.expression()?;
        if with_semicolon {
            self.end_statement()?;
        }
        Ok(Stmt::Let {
            name,
            value,
            mutable,
            span: keyword.span,
        })
    }

    fn function_decl(&mut self) -> Result<Stmt, GoonError> {
        let keyword = self.advance();
        let name = self.expect_ident("expected a function name")?.kind;
        let name = match name {
            TokenKind::Ident(name) => name,
            _ => unreachable!(),
        };
        let params = self.params()?;
        let body = self.block()?;
        Ok(Stmt::FunctionDecl {
            name,
            params,
            body,
            span: keyword.span,
        })
    }

    fn params(&mut self) -> Result<Vec<String>, GoonError> {
        self.expect(&TokenKind::LParen, "expected '(' before parameters")?;
        let mut params: Vec<String> = Vec::new();
        if !self.is_at(&TokenKind::RParen) {
            loop {
                let token = self.expect_ident("expected a parameter name")?;
                let name = match token.kind {
                    TokenKind::Ident(name) => name,
                    _ => unreachable!(),
                };
                if params.contains(&name) {
                    return Err(GoonError::syntax(
                        format!("parameter '{}' is declared twice", name),
                        token.span,
                    ));
                }
                params.push(name);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
        }
        self.expect(&TokenKind::RParen, "expected ')' after parameters")?;
        Ok(params)
    }

    fn block(&mut self) -> Result<Block, GoonError> {
        let open = self.expect(&TokenKind::LBrace, "expected '{' to start a block")?;
        let mut stmts = Vec::new();
        while !self.is_at(&TokenKind::RBrace) && !self.is_at(&TokenKind::Eof) {
            if let Some(stmt) = self.statement()? {
                stmts.push(stmt);
            }
        }
        self.expect(&TokenKind::RBrace, "expected '}' to close the block")?;
        Ok(Block {
            stmts,
            span: open.span,
        })
    }

    fn if_stmt(&mut self) -> Result<Stmt, GoonError> {
        let keyword = self.advance();
        self.expect(&TokenKind::LParen, "expected '(' after 'if'")?;
        let condition = self.expression()?;
        self.expect(&TokenKind::RParen, "expected ')' after the condition")?;
        let then_branch = self.block()?;

        let else_branch = if self.eat(&TokenKind::Else) {
            if self.is_at(&TokenKind::If) {
                Some(Box::new(self.if_stmt()?))
            } else if self.is_at(&TokenKind::LBrace) {
                Some(Box::new(Stmt::Block(self.block()?)))
            } else {
                return Err(GoonError::syntax(
                    "expected 'if' or '{' after 'else'",
                    self.peek().span,
                ));
            }
        } else {
            None
        };

        Ok(Stmt::If {
            condition,
            then_branch,
            else_branch,
            span: keyword.span,
        })
    }

    fn while_stmt(&mut self) -> Result<Stmt, GoonError> {
        let keyword = self.advance();
        self.expect(&TokenKind::LParen, "expected '(' after 'while'")?;
        let condition = self.expression()?;
        self.expect(&TokenKind::RParen, "expected ')' after the condition")?;
        let body = self.block()?;
        Ok(Stmt::While {
            condition,
            body,
            span: keyword.span,
        })
    }

    fn for_stmt(&mut self) -> Result<Stmt, GoonError> {
        let keyword = self.advance();
        if self.eat(&TokenKind::LParen) {
            let init = if self.is_at(&TokenKind::Semicolon) {
                None
            } else if self.is_at(&TokenKind::Let) || self.is_at(&TokenKind::Const) {
                Some(Box::new(self.var_decl(false)?))
            } else {
                Some(Box::new(self.assignment()?))
            };
            self.expect(
                &TokenKind::Semicolon,
                "expected ';' after the initializer in 'for'",
            )?;

            let test = if self.is_at(&TokenKind::Semicolon) {
                None
            } else {
                Some(self.expression()?)
            };
            self.expect(
                &TokenKind::Semicolon,
                "expected ';' after the condition in 'for'",
            )?;

            let update = if self.is_at(&TokenKind::RParen) {
                None
            } else {
                Some(Box::new(self.assignment()?))
            };
            self.expect(&TokenKind::RParen, "expected ')' to close the 'for' header")?;

            let body = self.block()?;
            return Ok(Stmt::ForC {
                init,
                test,
                update,
                body,
                span: keyword.span,
            });
        }

        let name = self.expect_ident("expected a loop variable after 'for'")?;
        let name = match name.kind {
            TokenKind::Ident(name) => name,
            _ => unreachable!(),
        };
        self.expect(&TokenKind::In, "expected 'in' in a 'for' loop")?;
        let iterable = self.expression()?;
        let body = self.block()?;
        Ok(Stmt::ForIn {
            name,
            iterable,
            body,
            span: keyword.span,
        })
    }

    fn return_stmt(&mut self) -> Result<Stmt, GoonError> {
        let keyword = self.advance();
        let value = if self.is_at(&TokenKind::Semicolon)
            || self.is_at(&TokenKind::RBrace)
            || self.is_at(&TokenKind::Eof)
        {
            None
        } else {
            Some(self.expression()?)
        };
        self.end_statement()?;
        Ok(Stmt::Return {
            value,
            span: keyword.span,
        })
    }

    fn assignment(&mut self) -> Result<Stmt, GoonError> {
        let target = self.expression()?;
        let kind = self.peek().kind.clone();
        let op = match kind {
            TokenKind::Eq => Some(None),
            TokenKind::PlusEq => Some(Some(BinaryOp::Add)),
            TokenKind::MinusEq => Some(Some(BinaryOp::Sub)),
            TokenKind::StarEq => Some(Some(BinaryOp::Mul)),
            TokenKind::SlashEq => Some(Some(BinaryOp::Div)),
            TokenKind::PercentEq => Some(Some(BinaryOp::Mod)),
            _ => None,
        };

        if let Some(op) = op {
            let token = self.advance();
            if !matches!(&target, Expr::Ident { .. } | Expr::Index { .. }) {
                return Err(GoonError::syntax(
                    "the target of an assignment must be a variable or an index",
                    target.span(),
                )
                .with_hint("assign to a variable (`name = value`) or an indexed element (`list[i] = value`, `map.key = value`)"));
            }
            let value = self.expression()?;
            Ok(Stmt::Assign {
                target,
                op,
                value,
                span: token.span,
            })
        } else {
            Ok(Stmt::Expr(target))
        }
    }

    fn expression(&mut self) -> Result<Expr, GoonError> {
        self.or_expr()
    }

    fn or_expr(&mut self) -> Result<Expr, GoonError> {
        let mut left = self.and_expr()?;
        while self.is_at(&TokenKind::Or) || self.is_at(&TokenKind::OrOr) {
            let op = self.advance();
            let right = self.and_expr()?;
            left = Expr::Logical {
                op: LogicalOp::Or,
                left: Box::new(left),
                right: Box::new(right),
                span: op.span,
            };
        }
        Ok(left)
    }

    fn and_expr(&mut self) -> Result<Expr, GoonError> {
        let mut left = self.equality()?;
        while self.is_at(&TokenKind::And) || self.is_at(&TokenKind::AndAnd) {
            let op = self.advance();
            let right = self.equality()?;
            left = Expr::Logical {
                op: LogicalOp::And,
                left: Box::new(left),
                right: Box::new(right),
                span: op.span,
            };
        }
        Ok(left)
    }

    fn equality(&mut self) -> Result<Expr, GoonError> {
        let mut left = self.comparison()?;
        while self.is_at(&TokenKind::EqEq) || self.is_at(&TokenKind::BangEq) {
            let op = self.advance();
            let bin = if matches!(op.kind, TokenKind::EqEq) {
                BinaryOp::Eq
            } else {
                BinaryOp::Ne
            };
            let right = self.comparison()?;
            left = Expr::Binary {
                op: bin,
                left: Box::new(left),
                right: Box::new(right),
                span: op.span,
            };
        }
        Ok(left)
    }

    fn comparison(&mut self) -> Result<Expr, GoonError> {
        let mut left = self.additive()?;
        loop {
            let bin = match &self.peek().kind {
                TokenKind::Lt => BinaryOp::Lt,
                TokenKind::LtEq => BinaryOp::Le,
                TokenKind::Gt => BinaryOp::Gt,
                TokenKind::GtEq => BinaryOp::Ge,
                _ => break,
            };
            let op = self.advance();
            let right = self.additive()?;
            left = Expr::Binary {
                op: bin,
                left: Box::new(left),
                right: Box::new(right),
                span: op.span,
            };
        }
        Ok(left)
    }

    fn additive(&mut self) -> Result<Expr, GoonError> {
        let mut left = self.multiplicative()?;
        loop {
            let bin = match &self.peek().kind {
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Sub,
                _ => break,
            };
            let op = self.advance();
            let right = self.multiplicative()?;
            left = Expr::Binary {
                op: bin,
                left: Box::new(left),
                right: Box::new(right),
                span: op.span,
            };
        }
        Ok(left)
    }

    fn multiplicative(&mut self) -> Result<Expr, GoonError> {
        let mut left = self.unary()?;
        loop {
            let bin = match &self.peek().kind {
                TokenKind::Star => BinaryOp::Mul,
                TokenKind::Slash => BinaryOp::Div,
                TokenKind::Percent => BinaryOp::Mod,
                _ => break,
            };
            let op = self.advance();
            let right = self.unary()?;
            left = Expr::Binary {
                op: bin,
                left: Box::new(left),
                right: Box::new(right),
                span: op.span,
            };
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Expr, GoonError> {
        let op = match self.peek().kind {
            TokenKind::Bang | TokenKind::Not => Some(UnaryOp::Not),
            TokenKind::Minus => Some(UnaryOp::Neg),
            TokenKind::Plus => Some(UnaryOp::Pos),
            _ => None,
        };
        if let Some(op) = op {
            let token = self.advance();
            let operand = self.unary()?;
            return Ok(Expr::Unary {
                op,
                operand: Box::new(operand),
                span: token.span,
            });
        }
        self.postfix()
    }

    fn postfix(&mut self) -> Result<Expr, GoonError> {
        let mut expr = self.primary()?;
        loop {
            if self.eat(&TokenKind::LParen) {
                let mut args = Vec::new();
                if !self.is_at(&TokenKind::RParen) {
                    loop {
                        if self.is_at(&TokenKind::RParen) {
                            break;
                        }
                        args.push(self.expression()?);
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                }
                self.expect(&TokenKind::RParen, "expected ')' after arguments")?;
                let span = expr.span();
                expr = Expr::Call {
                    callee: Box::new(expr),
                    args,
                    span,
                };
            } else if self.eat(&TokenKind::LBracket) {
                let index = self.expression()?;
                self.expect(&TokenKind::RBracket, "expected ']' after the index")?;
                let span = expr.span();
                expr = Expr::Index {
                    object: Box::new(expr),
                    index: Box::new(index),
                    span,
                };
            } else if self.eat(&TokenKind::Dot) {
                let name = self.expect_ident("expected a field name after '.'")?;
                let field = match name.kind {
                    TokenKind::Ident(name) => name,
                    _ => unreachable!(),
                };
                let span = expr.span();
                expr = Expr::Index {
                    object: Box::new(expr),
                    index: Box::new(Expr::String(field, name.span)),
                    span,
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn primary(&mut self) -> Result<Expr, GoonError> {
        let token = self.advance();
        match token.kind {
            TokenKind::Number(value) => Ok(Expr::Number(value, token.span)),
            TokenKind::String(value) => Ok(Expr::String(value, token.span)),
            TokenKind::True => Ok(Expr::Bool(true, token.span)),
            TokenKind::False => Ok(Expr::Bool(false, token.span)),
            TokenKind::Nil => Ok(Expr::Nil(token.span)),
            TokenKind::Ident(name) => Ok(Expr::Ident {
                name,
                local: None,
                span: token.span,
            }),
            TokenKind::LParen => {
                let expr = self.expression()?;
                self.expect(&TokenKind::RParen, "expected ')' after the expression")?;
                Ok(expr)
            }
            TokenKind::LBracket => {
                let mut elements = Vec::new();
                while !self.is_at(&TokenKind::RBracket) && !self.is_at(&TokenKind::Eof) {
                    elements.push(self.expression()?);
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::RBracket, "expected ']' to close the list")?;
                Ok(Expr::List(elements, token.span))
            }
            TokenKind::LBrace => {
                let mut entries = Vec::new();
                while !self.is_at(&TokenKind::RBrace) && !self.is_at(&TokenKind::Eof) {
                    let key_token = self.advance();
                    let key = match key_token.kind {
                        TokenKind::Ident(name) => name,
                        TokenKind::String(name) => name,
                        _ => {
                            return Err(GoonError::syntax(
                                "expected a map key (identifier or string)",
                                key_token.span,
                            ))
                        }
                    };
                    self.expect(&TokenKind::Colon, "expected ':' after the map key")?;
                    let value = self.expression()?;
                    entries.push((key, value));
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::RBrace, "expected '}' to close the map")?;
                Ok(Expr::Map(entries, token.span))
            }
            TokenKind::Function => {
                let name = if matches!(self.peek().kind, TokenKind::Ident(_)) {
                    let name_token = self.advance();
                    match name_token.kind {
                        TokenKind::Ident(name) => Some(name),
                        _ => unreachable!(),
                    }
                } else {
                    None
                };
                let params = self.params()?;
                let body = self.block()?;
                Ok(Expr::Function {
                    name,
                    params,
                    body,
                    span: token.span,
                })
            }
            other => {
                let mut err = GoonError::syntax(
                    format!("expected an expression, found {}", other.describe()),
                    token.span,
                );
                if matches!(
                    other,
                    TokenKind::RBrace | TokenKind::RParen | TokenKind::RBracket
                ) {
                    err = err.with_hint(
                        "check for an extra closing delimiter or a missing expression before it",
                    );
                }
                if matches!(other, TokenKind::Semicolon) {
                    err = err.with_hint("remove the extra ';' or add an expression before it");
                }
                Err(err)
            }
        }
    }
}

/// Convenience helper for the REPL and tests.
pub fn parse_source(source: &str) -> Result<Vec<Stmt>, GoonError> {
    let tokens = crate::lexer::Lexer::tokenize(source)?;
    Parser::parse(tokens)
}

#[allow(dead_code)]
pub fn span_of(stmt: &Stmt) -> Span {
    stmt.span()
}
