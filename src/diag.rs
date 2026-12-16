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

    /// Render a small diagnostic snippet with a caret.
    pub fn render(&self, d: &Diagnostic) -> String {
        let mut out = String::new();
        let kind = match d.kind {
            DiagKind::Error => "error",
            DiagKind::Warning => "warning",
        };
        out.push_str(&format!("{kind}: {}\n", d.message));
        if let Some(pos) = d.pos {
            out.push_str(&format!("  --> {}\n", self.place(pos)));
            if let Some(line) = self.line_text(pos) {
                out.push_str(&format!("   |\n   | {}\n", line.replace('\t', "    ")));
                // Column is approximate: find the first non-space character.
                let col = line.chars().take_while(|c| c.is_whitespace()).count();
                out.push_str(&format!("   | {}^\n", " ".repeat(col)));
            }
        }
        if let Some(hint) = &d.hint {
            out.push_str(&format!("   = hint: {hint}\n"));
        }
        out
    }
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
        let mut out = String::new();
        if let Some(pos) = self.pos {
            out.push_str(&format!(
                "error: {}\n  --> {}\n",
                self.message,
                sources.place(pos)
            ));
            if let Some(line) = sources.line_text(pos) {
                out.push_str(&format!("   |\n   | {}\n", line.replace('\t', "    ")));
                let col = line.chars().take_while(|c| c.is_whitespace()).count();
                out.push_str(&format!("   | {}^\n", " ".repeat(col)));
            }
        } else {
            out.push_str(&format!("error: {}\n", self.message));
        }
        if !self.frames.is_empty() {
            out.push_str("  trace:\n");
            for frame in &self.frames {
                let place = frame
                    .pos
                    .map(|p| format!(" at {}", sources.place(p)))
                    .unwrap_or_default();
                out.push_str(&format!("    in {}{}\n", frame.function, place));
            }
        }
        out
    }
}

pub type VResult<T> = Result<T, RuntimeError>;
