use crate::span::Span;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    Lex,
    Syntax,
    Runtime,
    /// `exit(code)` unwinds the interpreter and becomes the process exit code.
    Exit(i32),
}

#[derive(Clone, Debug)]
pub struct TraceFrame {
    pub name: String,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct GoonError {
    pub kind: ErrorKind,
    pub message: String,
    pub span: Option<Span>,
    pub hint: Option<String>,
    pub trace: Vec<TraceFrame>,
}

impl GoonError {
    pub fn lex(message: impl Into<String>, span: Span) -> Self {
        Self {
            kind: ErrorKind::Lex,
            message: message.into(),
            span: Some(span),
            hint: None,
            trace: Vec::new(),
        }
    }

    pub fn syntax(message: impl Into<String>, span: Span) -> Self {
        Self {
            kind: ErrorKind::Syntax,
            message: message.into(),
            span: Some(span),
            hint: None,
            trace: Vec::new(),
        }
    }

    pub fn runtime(message: impl Into<String>, span: Option<Span>) -> Self {
        Self {
            kind: ErrorKind::Runtime,
            message: message.into(),
            span,
            hint: None,
            trace: Vec::new(),
        }
    }

    pub fn exit(code: i32) -> Self {
        Self {
            kind: ErrorKind::Exit(code),
            message: String::new(),
            span: None,
            hint: None,
            trace: Vec::new(),
        }
    }

    pub fn with_span(mut self, span: Span) -> Self {
        if self.span.is_none() && !matches!(self.kind, ErrorKind::Exit(_)) {
            self.span = Some(span);
        }
        self
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        if self.hint.is_none() {
            self.hint = Some(hint.into());
        }
        self
    }

    pub fn push_frame(mut self, name: impl Into<String>, span: Span) -> Self {
        if self.trace.len() < 32 {
            self.trace.push(TraceFrame {
                name: name.into(),
                span,
            });
        }
        self
    }
}

/// Renders an error with a source excerpt and a caret.
pub fn render_error(error: &GoonError, filename: &str, source: &str) -> String {
    let label = match error.kind {
        ErrorKind::Lex => "Lexical error",
        ErrorKind::Syntax => "Syntax error",
        ErrorKind::Runtime => "Runtime error",
        ErrorKind::Exit(_) => "Exit",
    };

    let mut out = String::new();
    match error.span {
        Some(span) => {
            out.push_str(&format!(
                "{} in {} (line {}, column {})\n",
                label, filename, span.line, span.col
            ));
            if let Some(line) = source.lines().nth(span.line.saturating_sub(1)) {
                out.push_str("  ");
                out.push_str(line);
                out.push('\n');
                out.push_str("  ");
                for ch in line.chars().take(span.col.saturating_sub(1)) {
                    out.push(if ch == '\t' { '\t' } else { ' ' });
                }
                out.push_str("^\n");
            }
        }
        None => {
            out.push_str(&format!("{} in {}\n", label, filename));
        }
    }
    out.push_str("  ");
    out.push_str(&error.message);
    out.push('\n');
    if let Some(hint) = &error.hint {
        out.push_str("  hint: ");
        out.push_str(hint);
        out.push('\n');
    }
    for frame in &error.trace {
        out.push_str(&format!(
            "  in {} (line {}, column {})\n",
            frame.name, frame.span.line, frame.span.col
        ));
    }
    out
}
