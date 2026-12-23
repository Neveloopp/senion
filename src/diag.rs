use std::fmt;
use std::ops::{Deref, DerefMut};

/// A source position. Lines are 1-based, files index the program source map.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Pos {
    pub file: u16,
    pub line: u32,
}

impl Pos {
    pub fn new(file: u16, line: u32) -> Self {
        Self { file, line }
    }
}

#[derive(Clone, Debug)]
pub struct SourceFile {
    pub name: String,
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct SourceMap {
    pub files: Vec<SourceFile>,
}

impl SourceMap {
    pub fn add(&mut self, name: impl Into<String>, text: impl Into<String>) -> u16 {
        let name = name.into();
        if let Some(i) = self.files.iter().position(|f| f.name == name) {
            return i as u16;
        }
        self.files.push(SourceFile {
            name,
            text: text.into(),
        });
        (self.files.len() - 1) as u16
    }

    pub fn file(&self, pos: Pos) -> Option<&SourceFile> {
        self.files.get(pos.file as usize)
    }

    pub fn line_text(&self, pos: Pos) -> Option<&str> {
        let file = self.file(pos)?;
        file.text.lines().nth(pos.line.saturating_sub(1) as usize)
    }

    /// Render a position as `path:line`.
    pub fn place(&self, pos: Pos) -> String {
        let name = self
            .file(pos)
            .map(|f| f.name.as_str())
            .unwrap_or("<unknown>");
        format!("{name}:{}", pos.line)
    }

    /// Render a small diagnostic snippet with a caret, without colour.
    pub fn render(&self, d: &Diagnostic) -> String {
        self.render_styled(d, false)
    }

    /// Render a diagnostic with colour when stderr is a terminal (or colour is
    /// forced with `SENION_COLOR`/`CLICOLOR_FORCE`).
    pub fn render_colored(&self, d: &Diagnostic) -> String {
        self.render_styled(d, crate::style::stderr_enabled())
    }

    /// Render a diagnostic with an explicit colour decision.
    pub fn render_styled(&self, d: &Diagnostic, color: bool) -> String {
        let mut out = String::new();
        let (kind, code) = match d.kind {
            DiagKind::Error => ("error", "1;31"),
            DiagKind::Warning => ("warning", "1;33"),
        };
        out.push_str(&crate::style::paint(kind, code, color));
        out.push_str(": ");
        out.push_str(&crate::style::paint(&d.message, "1", color));
        out.push('\n');
        if let Some(pos) = d.pos {
            out.push_str("  ");
            out.push_str(&crate::style::paint("-->", "2", color));
            out.push(' ');
            out.push_str(&crate::style::paint(&self.place(pos), "36", color));
            out.push('\n');
            render_snippet(&mut out, self, pos, color, code);
        }
        if let Some(hint) = &d.hint {
            out.push_str("   ");
            out.push_str(&crate::style::paint("=", "2", color));
            out.push(' ');
            out.push_str(&crate::style::paint("hint:", "36", color));
            out.push(' ');
            out.push_str(hint);
            out.push('\n');
        }
        out
    }
}

/// Shared source snippet used by compile and runtime diagnostics.
fn render_snippet(out: &mut String, sources: &SourceMap, pos: Pos, color: bool, caret: &str) {
    let Some(line) = sources.line_text(pos) else {
        return;
    };
    let gutter = crate::style::paint("   |", "34", color);
    out.push_str(&gutter);
    out.push('\n');
    out.push_str(&gutter);
    out.push(' ');
    out.push_str(&line.replace('\t', "    "));
    out.push('\n');
    out.push_str(&gutter);
    out.push(' ');
    let column: usize = line
        .chars()
        .take_while(|c| c.is_whitespace())
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum();
    out.push_str(&" ".repeat(column));
    out.push_str(&crate::style::paint("^", caret, color));
    out.push('\n');
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagKind {
    Error,
    Warning,
}

#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub message: String,
    pub pos: Option<Pos>,
    pub kind: DiagKind,
    pub hint: Option<String>,
    /// True when the parser reached EOF while a construct was still open.
    pub incomplete: bool,
}

impl Diagnostic {
    pub fn error(message: impl Into<String>, pos: impl Into<Option<Pos>>) -> Self {
        Self {
            message: message.into(),
            pos: pos.into(),
            kind: DiagKind::Error,
            hint: None,
            incomplete: false,
        }
    }

    pub fn incomplete(message: impl Into<String>, pos: impl Into<Option<Pos>>) -> Self {
        Self {
            message: message.into(),
            pos: pos.into(),
            kind: DiagKind::Error,
            hint: None,
            incomplete: true,
        }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

pub type PResult<T> = Result<T, Diagnostic>;

/// A stack frame attached to a runtime failure.
#[derive(Clone, Debug)]
pub struct TraceFrame {
    pub function: String,
    pub pos: Option<Pos>,
}

/// Payload of a runtime failure. Kept behind a pointer in [`RuntimeError`] so
/// `Result<Value, RuntimeError>` stays small; the VM returns it from every
/// fallible operation and a 56-byte error payload would be copied on the hot
/// path even when nothing fails.
#[derive(Clone, Debug)]
pub struct RuntimeErrorData {
    pub message: String,
    pub pos: Option<Pos>,
    pub frames: Vec<TraceFrame>,
}

/// A runtime failure with source position and a call trace.
#[derive(Clone, Debug)]
pub struct RuntimeError {
    inner: Box<RuntimeErrorData>,
}

impl Deref for RuntimeError {
    type Target = RuntimeErrorData;

    fn deref(&self) -> &RuntimeErrorData {
        &self.inner
    }
}

impl DerefMut for RuntimeError {
    fn deref_mut(&mut self) -> &mut RuntimeErrorData {
        &mut self.inner
    }
}

impl RuntimeError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            inner: Box::new(RuntimeErrorData {
                message: message.into(),
                pos: None,
                frames: Vec::new(),
            }),
        }
    }

    pub fn at(message: impl Into<String>, pos: Pos) -> Self {
        Self {
            inner: Box::new(RuntimeErrorData {
                message: message.into(),
                pos: Some(pos),
                frames: Vec::new(),
            }),
        }
    }

    pub fn into_message(self) -> String {
        self.inner.message
    }

    pub fn render(&self, sources: &SourceMap) -> String {
        self.render_styled(sources, false)
    }

    /// Render a runtime failure with colour when stderr is a terminal.
    pub fn render_colored(&self, sources: &SourceMap) -> String {
        self.render_styled(sources, crate::style::stderr_enabled())
    }

    /// Render a runtime failure with an explicit colour decision.
    pub fn render_styled(&self, sources: &SourceMap, color: bool) -> String {
        let mut out = String::new();
        out.push_str(&crate::style::paint("error", "1;31", color));
        out.push_str(": ");
        out.push_str(&crate::style::paint(&self.message, "1", color));
        out.push('\n');
        if let Some(pos) = self.pos {
            out.push_str("  ");
            out.push_str(&crate::style::paint("-->", "2", color));
            out.push(' ');
            out.push_str(&crate::style::paint(&sources.place(pos), "36", color));
            out.push('\n');
            render_snippet(&mut out, sources, pos, color, "1;31");
        }
        if !self.frames.is_empty() {
            out.push_str("  ");
            out.push_str(&crate::style::paint("trace:", "1;35", color));
            out.push('\n');
            for frame in &self.frames {
                out.push_str("    ");
                out.push_str(&crate::style::paint("in", "2", color));
                out.push(' ');
                out.push_str(&crate::style::paint(&frame.function, "36", color));
                if let Some(pos) = frame.pos {
                    out.push_str(" at ");
                    out.push_str(&crate::style::paint(&sources.place(pos), "2", color));
                }
                out.push('\n');
            }
        }
        out
    }
}

pub type VResult<T> = Result<T, RuntimeError>;

#[cfg(test)]
mod tests {
    use super::*;

    fn sources() -> SourceMap {
        let mut sources = SourceMap::default();
        sources.add("demo.sen", "  fn main()\n    echo(1)\n  end\n");
        sources
    }

    #[test]
    fn diagnostics_are_plain_by_default() {
        let sources = sources();
        let diagnostic =
            Diagnostic::error("unexpected token", Pos::new(0, 2)).with_hint("check the expression");
        let plain = sources.render(&diagnostic);
        assert!(!plain.contains('\x1b'));
        assert!(plain.contains("error: unexpected token"));
        assert!(plain.contains("--> demo.sen:2"));
        assert!(plain.contains("= hint: check the expression"));
    }

    #[test]
    fn diagnostics_can_be_colored() {
        let sources = sources();
        let diagnostic = Diagnostic::error("unexpected token", Pos::new(0, 2));
        let colored = sources.render_styled(&diagnostic, true);
        assert!(colored.contains("\x1b[1;31merror\x1b[0m"));
        assert!(colored.contains("\x1b[36mdemo.sen:2\x1b[0m"));
        assert!(colored.contains("\x1b[1;31m^\x1b[0m"));
    }

    #[test]
    fn runtime_errors_can_be_colored() {
        let sources = sources();
        let mut error = RuntimeError::at("division by zero", Pos::new(0, 2));
        error.frames.push(TraceFrame {
            function: "main".into(),
            pos: Some(Pos::new(0, 1)),
        });
        let plain = error.render(&sources);
        assert!(!plain.contains('\x1b'));
        assert!(plain.contains("in main at demo.sen:1"));
        let colored = error.render_styled(&sources, true);
        assert!(colored.contains("\x1b[1;35mtrace:\x1b[0m"));
        assert!(colored.contains("\x1b[36mmain\x1b[0m"));
    }
}
