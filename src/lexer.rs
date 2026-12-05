use crate::error::GoonError;
use crate::span::Span;
use crate::token::{Token, TokenKind};

pub struct Lexer {
    chars: Vec<char>,
    pos: usize,
    line: usize,
    col: usize,
    tokens: Vec<Token>,
}

impl Lexer {
    pub fn new(source: &str) -> Self {
        let chars: Vec<char> = source.chars().collect();
        let mut lexer = Self {
            chars,
            pos: 0,
            line: 1,
            col: 1,
            tokens: Vec::new(),
        };
        if lexer.chars.first() == Some(&'\u{feff}') {
            lexer.pos = 1;
            lexer.col = 2;
        }
        lexer
    }

    /// Tokenizes a whole source file.
    pub fn tokenize(source: &str) -> Result<Vec<Token>, GoonError> {
        let mut lexer = Lexer::new(source);
        lexer.run()?;
        Ok(lexer.tokens)
    }

    fn run(&mut self) -> Result<(), GoonError> {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.advance();
                continue;
            }

            if c == '#' {
                self.skip_line_comment();
                continue;
            }

            if c == '/' && self.peek_at(1) == Some('/') {
                self.skip_line_comment();
                continue;
            }

            if c == '/' && self.peek_at(1) == Some('*') {
                self.skip_block_comment()?;
                continue;
            }

            if c.is_ascii_digit()
                || (c == '.' && self.peek_at(1).map(|n| n.is_ascii_digit()) == Some(true))
            {
                self.number()?;
                continue;
            }

            if c == '"' || c == '\'' {
                self.string(c)?;
                continue;
            }

            if c.is_alphabetic() || c == '_' {
                self.identifier();
                continue;
            }

            if self.operator() {
                continue;
            }

            let mut err = GoonError::lex(format!("unexpected character '{}'", c), self.span());
            if c == '`' {
                err = err.with_hint("GOON strings use double quotes (\") or single quotes (')");
            } else if c == '?' || c == '@' || c == '$' {
                err = err.with_hint("this character is not part of GOON syntax");
            }
            return Err(err);
        }

        self.tokens.push(Token {
            kind: TokenKind::Eof,
            span: self.span(),
        });
        Ok(())
    }

    fn span(&self) -> Span {
        Span::new(self.line, self.col)
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn advance(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += 1;
        if c == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(c)
    }

    fn push(&mut self, kind: TokenKind, span: Span) {
        self.tokens.push(Token { kind, span });
    }

    fn skip_line_comment(&mut self) {
        while let Some(c) = self.peek() {
            if c == '\n' {
                break;
            }
            self.advance();
        }
    }

    fn skip_block_comment(&mut self) -> Result<(), GoonError> {
        let start = self.span();
        self.advance();
        self.advance();
        while let Some(c) = self.peek() {
            if c == '*' && self.peek_at(1) == Some('/') {
                self.advance();
                self.advance();
                return Ok(());
            }
            self.advance();
        }
        Err(GoonError::lex("unterminated /* ... */ comment", start)
            .with_hint("add a closing '*/' to end the block comment"))
    }

    fn number(&mut self) -> Result<(), GoonError> {
        let start = self.span();
        let begin = self.pos;

        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || c == '_' {
                self.advance();
            } else {
                break;
            }
        }

        if self.peek() == Some('.') && self.peek_at(1).map(|c| c.is_ascii_digit()).unwrap_or(false)
        {
            self.advance();
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() || c == '_' {
                    self.advance();
                } else {
                    break;
                }
            }
        }

        if matches!(self.peek(), Some('e') | Some('E')) {
            let mut look = 1;
            if matches!(self.peek_at(look), Some('+') | Some('-')) {
                look += 1;
            }
            if self
                .peek_at(look)
                .map(|c| c.is_ascii_digit())
                .unwrap_or(false)
            {
                self.advance();
                if matches!(self.peek(), Some('+') | Some('-')) {
                    self.advance();
                }
                while let Some(c) = self.peek() {
                    if c.is_ascii_digit() {
                        self.advance();
                    } else {
                        break;
                    }
                }
            }
        }

        let raw: String = self.chars[begin..self.pos].iter().collect();
        let mut clean = raw.replace('_', "");
        if clean.starts_with('.') {
            clean.insert(0, '0');
        }
        let value = clean
            .parse::<f64>()
            .map_err(|_| GoonError::lex(format!("invalid number literal '{}'", raw), start))?;
        self.push(TokenKind::Number(value), start);
        Ok(())
    }

    fn string(&mut self, quote: char) -> Result<(), GoonError> {
        let start = self.span();
        self.advance();
        let mut value = String::new();

        loop {
            let c = match self.peek() {
                Some(c) => c,
                None => {
                    return Err(GoonError::lex("unterminated string literal", start)
                        .with_hint("add a matching closing quote to end the string"))
                }
            };

            if c == quote {
                self.advance();
                break;
            }
            if c == '\n' {
                return Err(
                    GoonError::lex("unterminated string literal", start).with_hint(
                        "strings cannot span lines; add a closing quote or use \\n for a newline",
                    ),
                );
            }

            if c == '\\' {
                self.advance();
                let escaped = match self.advance() {
                    Some(c) => c,
                    None => {
                        return Err(GoonError::lex("unterminated string literal", start)
                            .with_hint("add a matching closing quote to end the string"))
                    }
                };
                match escaped {
                    'n' => value.push('\n'),
                    't' => value.push('\t'),
                    'r' => value.push('\r'),
                    '0' => value.push('\0'),
                    'b' => value.push('\u{0008}'),
                    'f' => value.push('\u{000c}'),
                    '\\' => value.push('\\'),
                    '"' => value.push('"'),
                    '\'' => value.push('\''),
                    'u' => {
                        let first = self.read_hex4(start)?;
                        let code = if (0xD800..=0xDBFF).contains(&first) {
                            if self.peek() == Some('\\') && self.peek_at(1) == Some('u') {
                                self.advance();
                                self.advance();
                                let second = self.read_hex4(start)?;
                                if !(0xDC00..=0xDFFF).contains(&second) {
                                    return Err(GoonError::lex(
                                        "invalid \\u surrogate pair",
                                        start,
                                    ));
                                }
                                0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00)
                            } else {
                                return Err(GoonError::lex(
                                    "lone high surrogate in \\u escape",
                                    start,
                                ));
                            }
                        } else if (0xDC00..=0xDFFF).contains(&first) {
                            return Err(GoonError::lex("lone low surrogate in \\u escape", start));
                        } else {
                            first
                        };
                        match char::from_u32(code) {
                            Some(ch) => value.push(ch),
                            None => {
                                return Err(GoonError::lex(
                                    "invalid Unicode code point in \\u escape",
                                    start,
                                ))
                            }
                        }
                    }
                    other => value.push(other),
                }
            } else {
                value.push(c);
                self.advance();
            }
        }

        self.push(TokenKind::String(value), start);
        Ok(())
    }

    fn read_hex4(&mut self, start: Span) -> Result<u32, GoonError> {
        let mut value = 0u32;
        for _ in 0..4 {
            let c = self
                .peek()
                .ok_or_else(|| GoonError::lex("incomplete \\u escape", start))?;
            let digit = c
                .to_digit(16)
                .ok_or_else(|| GoonError::lex("invalid \\u escape", start))?;
            value = value * 16 + digit;
            self.advance();
        }
        Ok(value)
    }

    fn identifier(&mut self) {
        let start = self.span();
        let begin = self.pos;
        while let Some(c) = self.peek() {
            if c.is_alphanumeric() || c == '_' {
                self.advance();
            } else {
                break;
            }
        }
        let name: String = self.chars[begin..self.pos].iter().collect();
        let kind = match name.as_str() {
            "let" => TokenKind::Let,
            "const" => TokenKind::Const,
            "function" | "fn" | "func" => TokenKind::Function,
            "if" => TokenKind::If,
            "else" => TokenKind::Else,
            "while" => TokenKind::While,
            "for" => TokenKind::For,
            "in" => TokenKind::In,
            "return" => TokenKind::Return,
            "break" => TokenKind::Break,
            "continue" => TokenKind::Continue,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            "nil" | "null" => TokenKind::Nil,
            "and" => TokenKind::And,
            "or" => TokenKind::Or,
            "not" => TokenKind::Not,
            _ => TokenKind::Ident(name),
        };
        self.push(kind, start);
    }

    /// Consumes one operator if possible. Returns false when the current
    /// character does not begin an operator.
    fn operator(&mut self) -> bool {
        let start = self.span();

        if let (Some(a), Some(b)) = (self.peek(), self.peek_at(1)) {
            let kind = match (a, b) {
                ('=', '=') => Some(TokenKind::EqEq),
                ('!', '=') => Some(TokenKind::BangEq),
                ('<', '=') => Some(TokenKind::LtEq),
                ('>', '=') => Some(TokenKind::GtEq),
                ('&', '&') => Some(TokenKind::AndAnd),
                ('|', '|') => Some(TokenKind::OrOr),
                ('+', '=') => Some(TokenKind::PlusEq),
                ('-', '=') => Some(TokenKind::MinusEq),
                ('*', '=') => Some(TokenKind::StarEq),
                ('/', '=') => Some(TokenKind::SlashEq),
                ('%', '=') => Some(TokenKind::PercentEq),
                _ => None,
            };
            if let Some(kind) = kind {
                self.pos += 2;
                self.col += 2;
                self.push(kind, start);
                return true;
            }
        }

        let kind = match self.peek() {
            Some('(') => TokenKind::LParen,
            Some(')') => TokenKind::RParen,
            Some('{') => TokenKind::LBrace,
            Some('}') => TokenKind::RBrace,
            Some('[') => TokenKind::LBracket,
            Some(']') => TokenKind::RBracket,
            Some(',') => TokenKind::Comma,
            Some('.') => TokenKind::Dot,
            Some(':') => TokenKind::Colon,
            Some(';') => TokenKind::Semicolon,
            Some('+') => TokenKind::Plus,
            Some('-') => TokenKind::Minus,
            Some('*') => TokenKind::Star,
            Some('/') => TokenKind::Slash,
            Some('%') => TokenKind::Percent,
            Some('=') => TokenKind::Eq,
            Some('!') => TokenKind::Bang,
            Some('<') => TokenKind::Lt,
            Some('>') => TokenKind::Gt,
            _ => return false,
        };
        self.advance();
        self.push(kind, start);
        true
    }
}
