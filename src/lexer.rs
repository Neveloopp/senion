use std::rc::Rc;

use num_bigint::BigInt;
use num_traits::Num;

use crate::diag::{Diagnostic, PResult, Pos};

#[derive(Clone, Debug)]
pub struct Token {
    pub kind: TokenKind,
    pub pos: Pos,
}

#[derive(Clone, Debug)]
pub enum TokenKind {
    Int(i64),
    /// An integer literal that does not fit in i64, kept as an arbitrary
    /// precision value instead of failing to compile.
    BigInt(Rc<BigInt>),
    Float(f64),
    /// A double-quoted string; holes are parsed by the parser.
    Text(Vec<RawPart>),
    /// A single-quoted or triple-quoted text without interpolation.
    RawText(String),
    Ident(String),
    Fn,
    Shape,
    When,
    Elsewhen,
    Otherwise,
    Then,
    End,
    While,
    Do,
    For,
    In,
    Match,
    Case,
    Return,
    Break,
    Continue,
    Use,
    Export,
    True,
    False,
    Nil,
    And,
    Or,
    Not,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Comma,
    Colon,
    Dot,
    QuestionDot,
    DotDot,
    DotDotEq,
    Ellipsis,
    Arrow,
    Pipe,
    PipeOr,
    PipeEq,
    Ampersand,
    AmpEq,
    Caret,
    CaretEq,
    Tilde,
    ShiftLeft,
    ShiftLeftEq,
    ShiftRight,
    ShiftRightEq,
    Coalesce,
    Semi,
    Assign,
    Define,
    Plus,
    Minus,
    Star,
    Slash,
    SlashSlash,
    Percent,
    StarStar,
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    SlashSlashEq,
    PercentEq,
    StarStarEq,
    Newline,
    Eof,
}

#[derive(Clone, Debug)]
pub enum RawPart {
    Text(String),
    Expr { src: String, line: u32 },
}

impl TokenKind {
    pub fn describe(&self) -> String {
        match self {
            TokenKind::Int(_) | TokenKind::BigInt(_) => "a number".into(),
            TokenKind::Float(_) => "a number".into(),
            TokenKind::Text(_) | TokenKind::RawText(_) => "a text literal".into(),
            TokenKind::Ident(name) => format!("identifier `{name}`"),
            TokenKind::Fn => "`fn`".into(),
            TokenKind::Shape => "`shape`".into(),
            TokenKind::When => "`when`".into(),
            TokenKind::Elsewhen => "`elsewhen`".into(),
            TokenKind::Otherwise => "`otherwise`".into(),
            TokenKind::Then => "`then`".into(),
            TokenKind::End => "`end`".into(),
            TokenKind::While => "`while`".into(),
            TokenKind::Do => "`do`".into(),
            TokenKind::For => "`for`".into(),
            TokenKind::In => "`in`".into(),
            TokenKind::Match => "`match`".into(),
            TokenKind::Case => "`case`".into(),
            TokenKind::Return => "`return`".into(),
            TokenKind::Break => "`break`".into(),
            TokenKind::Continue => "`continue`".into(),
            TokenKind::Use => "`use`".into(),
            TokenKind::Export => "`export`".into(),
            TokenKind::True => "`true`".into(),
            TokenKind::False => "`false`".into(),
            TokenKind::Nil => "`nil`".into(),
            TokenKind::And => "`and`".into(),
            TokenKind::Or => "`or`".into(),
            TokenKind::Not => "`not`".into(),
            TokenKind::LParen => "`(`".into(),
            TokenKind::RParen => "`)`".into(),
            TokenKind::LBracket => "`[`".into(),
            TokenKind::RBracket => "`]`".into(),
            TokenKind::LBrace => "`{`".into(),
            TokenKind::RBrace => "`}`".into(),
            TokenKind::Comma => "`,`".into(),
            TokenKind::Colon => "`:`".into(),
            TokenKind::Dot => "`.`".into(),
            TokenKind::QuestionDot => "`?.`".into(),
            TokenKind::DotDot => "`..`".into(),
            TokenKind::DotDotEq => "`..=`".into(),
            TokenKind::Ellipsis => "`...`".into(),
            TokenKind::Arrow => "`->`".into(),
            TokenKind::Pipe => "`|>`".into(),
            TokenKind::PipeOr => "`|`".into(),
            TokenKind::PipeEq => "`|=`".into(),
            TokenKind::Ampersand => "`&`".into(),
            TokenKind::AmpEq => "`&=`".into(),
            TokenKind::Caret => "`^`".into(),
            TokenKind::CaretEq => "`^=`".into(),
            TokenKind::Tilde => "`~`".into(),
            TokenKind::ShiftLeft => "`<<`".into(),
            TokenKind::ShiftLeftEq => "`<<=`".into(),
            TokenKind::ShiftRight => "`>>`".into(),
            TokenKind::ShiftRightEq => "`>>=`".into(),
            TokenKind::Coalesce => "`??`".into(),
            TokenKind::Semi => "`;`".into(),
            TokenKind::Assign => "`=`".into(),
            TokenKind::Define => "`:=`".into(),
            TokenKind::Plus => "`+`".into(),
            TokenKind::Minus => "`-`".into(),
            TokenKind::Star => "`*`".into(),
            TokenKind::Slash => "`/`".into(),
            TokenKind::SlashSlash => "`//`".into(),
            TokenKind::Percent => "`%`".into(),
            TokenKind::StarStar => "`**`".into(),
            TokenKind::EqEq => "`==`".into(),
            TokenKind::NotEq => "`!=`".into(),
            TokenKind::Lt => "`<`".into(),
            TokenKind::Le => "`<=`".into(),
            TokenKind::Gt => "`>`".into(),
            TokenKind::Ge => "`>=`".into(),
            TokenKind::PlusEq => "`+=`".into(),
            TokenKind::MinusEq => "`-=`".into(),
            TokenKind::StarEq => "`*=`".into(),
            TokenKind::SlashEq => "`/=`".into(),
            TokenKind::SlashSlashEq => "`//=`".into(),
            TokenKind::PercentEq => "`%=`".into(),
            TokenKind::StarStarEq => "`**=`".into(),
            TokenKind::Newline => "a new line".into(),
            TokenKind::Eof => "end of input".into(),
        }
    }
}

pub struct Lexer {
    chars: Vec<char>,
    i: usize,
    line: u32,
    file: u16,
    pending_newline: bool,
}

impl Lexer {
    pub fn new(src: &str, file: u16, line: u32) -> Self {
        Self {
            chars: src.chars().collect(),
            i: 0,
            line,
            file,
            pending_newline: false,
        }
    }

    pub fn tokenize(mut self) -> PResult<Vec<Token>> {
        // Ignore a leading UTF-8 byte order mark (Notepad and other Windows
        // editors add one).
        if matches!(self.chars.first(), Some('\u{feff}')) {
            self.i = 1;
        }
        let mut out = Vec::new();
        loop {
            let tok = self.next_token()?;
            let eof = matches!(tok.kind, TokenKind::Eof);
            out.push(tok);
            if eof {
                break;
            }
        }
        Ok(out)
    }

    fn pos(&self) -> Pos {
        Pos::new(self.file, self.line)
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.i).copied()
    }

    fn peek2(&self) -> Option<char> {
        self.chars.get(self.i + 1).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.i += 1;
        if c == '\n' {
            self.line += 1;
        }
        Some(c)
    }

    fn newline_token(&mut self) -> Token {
        self.pending_newline = false;
        Token {
            kind: TokenKind::Newline,
            pos: self.pos(),
        }
    }

    fn next_token(&mut self) -> PResult<Token> {
        loop {
            match self.peek() {
                Some(' ') | Some('\t') | Some('\r') => {
                    self.bump();
                }
                Some('\n') => {
                    self.bump();
                    self.pending_newline = true;
                }
                Some('#') => {
                    while let Some(c) = self.peek() {
                        if c == '\n' {
                            break;
                        }
                        self.bump();
                    }
                }
                Some(';') => {
                    self.bump();
                    self.pending_newline = true;
                }
                None => {
                    if self.pending_newline {
                        return Ok(self.newline_token());
                    }
                    return Ok(Token {
                        kind: TokenKind::Eof,
                        pos: self.pos(),
                    });
                }
                _ => break,
            }
        }

        if self.pending_newline {
            return Ok(self.newline_token());
        }

        let start = self.pos();
        let c = self.peek().unwrap();
        let kind = match c {
            '"' => self.lex_string('"')?,
            '\'' => self.lex_string('\'')?,
            '0'..='9' => self.lex_number()?,
            _ if is_ident_start(c) => {
                self.bump();
                let mut s = String::new();
                s.push(c);
                while let Some(c) = self.peek() {
                    if is_ident_continue(c) {
                        s.push(c);
                        self.bump();
                    } else {
                        break;
                    }
                }
                match s.as_str() {
                    "fn" => TokenKind::Fn,
                    "shape" => TokenKind::Shape,
                    "when" => TokenKind::When,
                    "elsewhen" => TokenKind::Elsewhen,
                    "otherwise" => TokenKind::Otherwise,
                    "then" => TokenKind::Then,
                    "end" => TokenKind::End,
                    "while" => TokenKind::While,
                    "do" => TokenKind::Do,
                    "for" => TokenKind::For,
                    "in" => TokenKind::In,
                    "match" => TokenKind::Match,
                    "case" => TokenKind::Case,
                    "return" => TokenKind::Return,
                    "break" => TokenKind::Break,
                    "continue" => TokenKind::Continue,
                    "use" => TokenKind::Use,
                    "export" => TokenKind::Export,
                    "true" => TokenKind::True,
                    "false" => TokenKind::False,
                    "nil" => TokenKind::Nil,
                    "and" => TokenKind::And,
                    "or" => TokenKind::Or,
                    "not" => TokenKind::Not,
                    _ => TokenKind::Ident(s),
                }
            }
            _ => {
                self.bump();
                match c {
                    '(' => TokenKind::LParen,
                    ')' => TokenKind::RParen,
                    '[' => TokenKind::LBracket,
                    ']' => TokenKind::RBracket,
                    '{' => TokenKind::LBrace,
                    '}' => TokenKind::RBrace,
                    ',' => TokenKind::Comma,
                    ':' => {
                        if self.peek() == Some('=') {
                            self.bump();
                            TokenKind::Define
                        } else {
                            TokenKind::Colon
                        }
                    }
                    '.' => {
                        if self.peek() == Some('.') {
                            self.bump();
                            if self.peek() == Some('.') {
                                self.bump();
                                TokenKind::Ellipsis
                            } else if self.peek() == Some('=') {
                                self.bump();
                                TokenKind::DotDotEq
                            } else {
                                TokenKind::DotDot
                            }
                        } else {
                            TokenKind::Dot
                        }
                    }
                    '-' => {
                        if self.peek() == Some('>') {
                            self.bump();
                            TokenKind::Arrow
                        } else if self.peek() == Some('=') {
                            self.bump();
                            TokenKind::MinusEq
                        } else {
                            TokenKind::Minus
                        }
                    }
                    '+' => {
                        if self.peek() == Some('=') {
                            self.bump();
                            TokenKind::PlusEq
                        } else {
                            TokenKind::Plus
                        }
                    }
                    '*' => {
                        if self.peek() == Some('*') {
                            self.bump();
                            if self.peek() == Some('=') {
                                self.bump();
                                TokenKind::StarStarEq
                            } else {
                                TokenKind::StarStar
                            }
                        } else if self.peek() == Some('=') {
                            self.bump();
                            TokenKind::StarEq
                        } else {
                            TokenKind::Star
                        }
                    }
                    '/' => {
                        if self.peek() == Some('/') {
                            self.bump();
                            if self.peek() == Some('=') {
                                self.bump();
                                TokenKind::SlashSlashEq
                            } else {
                                TokenKind::SlashSlash
                            }
                        } else if self.peek() == Some('=') {
                            self.bump();
                            TokenKind::SlashEq
                        } else {
                            TokenKind::Slash
                        }
                    }
                    '%' => {
                        if self.peek() == Some('=') {
                            self.bump();
                            TokenKind::PercentEq
                        } else {
                            TokenKind::Percent
                        }
                    }
                    '=' => {
                        if self.peek() == Some('=') {
                            self.bump();
                            TokenKind::EqEq
                        } else {
                            TokenKind::Assign
                        }
                    }
                    '!' => {
                        if self.peek() == Some('=') {
                            self.bump();
                            TokenKind::NotEq
                        } else {
                            return Err(Diagnostic::error("unexpected `!`", start)
                                .with_hint("use `not` for logical negation"));
                        }
                    }
                    '<' => {
                        if self.peek() == Some('<') {
                            self.bump();
                            if self.peek() == Some('=') {
                                self.bump();
                                TokenKind::ShiftLeftEq
                            } else {
                                TokenKind::ShiftLeft
                            }
                        } else if self.peek() == Some('=') {
                            self.bump();
                            TokenKind::Le
                        } else {
                            TokenKind::Lt
                        }
                    }
                    '>' => {
                        if self.peek() == Some('>') {
                            self.bump();
                            if self.peek() == Some('=') {
                                self.bump();
                                TokenKind::ShiftRightEq
                            } else {
                                TokenKind::ShiftRight
                            }
                        } else if self.peek() == Some('=') {
                            self.bump();
                            TokenKind::Ge
                        } else {
                            TokenKind::Gt
                        }
                    }
                    '|' => {
                        if self.peek() == Some('>') {
                            self.bump();
                            TokenKind::Pipe
                        } else if self.peek() == Some('=') {
                            self.bump();
                            TokenKind::PipeEq
                        } else {
                            TokenKind::PipeOr
                        }
                    }
                    '&' => {
                        if self.peek() == Some('=') {
                            self.bump();
                            TokenKind::AmpEq
                        } else {
                            TokenKind::Ampersand
                        }
                    }
                    '^' => {
                        if self.peek() == Some('=') {
                            self.bump();
                            TokenKind::CaretEq
                        } else {
                            TokenKind::Caret
                        }
                    }
                    '~' => TokenKind::Tilde,
                    '?' => {
                        if self.peek() == Some('?') {
                            self.bump();
                            TokenKind::Coalesce
                        } else if self.peek() == Some('.') {
                            self.bump();
                            TokenKind::QuestionDot
                        } else {
                            return Err(Diagnostic::error("unexpected `?`", start));
                        }
                    }
                    other => {
                        return Err(Diagnostic::error(
                            format!("unexpected character `{other}`"),
                            start,
                        ))
                    }
                }
            }
        };
        Ok(Token { kind, pos: start })
    }

    fn lex_number(&mut self) -> PResult<TokenKind> {
        let start = self.pos();
        let begin = self.i;
        if self.peek() == Some('0') {
            if let Some(c) = self.peek2() {
                if matches!(c, 'x' | 'X' | 'b' | 'B' | 'o' | 'O') {
                    self.bump();
                    self.bump();
                    let radix = match c {
                        'x' | 'X' => 16,
                        'b' | 'B' => 2,
                        _ => 8,
                    };
                    let digits_start = self.i;
                    while let Some(c) = self.peek() {
                        if c == '_' || c.is_digit(radix) {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                    let digits: String = self.chars[digits_start..self.i]
                        .iter()
                        .filter(|c| **c != '_')
                        .collect();
                    if digits.is_empty() {
                        return Err(Diagnostic::error(
                            "missing digits after radix prefix",
                            start,
                        ));
                    }
                    if digits.len() > 100_000 {
                        return Err(Diagnostic::error("integer literal is too long", start));
                    }
                    return match i64::from_str_radix(&digits, radix) {
                        Ok(value) => Ok(TokenKind::Int(value)),
                        Err(_) => BigInt::from_str_radix(&digits, radix)
                            .map(|value| TokenKind::BigInt(Rc::new(value)))
                            .map_err(|_| Diagnostic::error("invalid integer literal", start)),
                    };
                }
            }
        }

        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || c == '_' {
                self.bump();
            } else {
                break;
            }
        }

        let mut is_float = false;
        if self.peek() == Some('.') && self.peek2().map(|c| c.is_ascii_digit()).unwrap_or(false) {
            is_float = true;
            self.bump();
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() || c == '_' {
                    self.bump();
                } else {
                    break;
                }
            }
        }
        if matches!(self.peek(), Some('e') | Some('E')) {
            let save_i = self.i;
            let save_line = self.line;
            self.bump();
            if matches!(self.peek(), Some('+') | Some('-')) {
                self.bump();
            }
            let exp_start = self.i;
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() {
                    self.bump();
                } else {
                    break;
                }
            }
            if self.i == exp_start {
                self.i = save_i;
                self.line = save_line;
            } else {
                is_float = true;
            }
        }

        let raw: String = self.chars[begin..self.i]
            .iter()
            .filter(|c| **c != '_')
            .collect();
        if is_float {
            raw.parse::<f64>()
                .map(TokenKind::Float)
                .map_err(|_| Diagnostic::error("invalid float literal", start))
        } else if raw.len() > 100_000 {
            Err(Diagnostic::error("integer literal is too long", start))
        } else {
            match raw.parse::<i64>() {
                Ok(value) => Ok(TokenKind::Int(value)),
                Err(_) => raw
                    .parse::<BigInt>()
                    .map(|value| TokenKind::BigInt(Rc::new(value)))
                    .map_err(|_| Diagnostic::error("invalid integer literal", start)),
            }
        }
    }

    fn lex_string(&mut self, quote: char) -> PResult<TokenKind> {
        let start = self.pos();
        let triple = self.peek2() == Some(quote) && self.chars.get(self.i + 2) == Some(&quote);
        self.bump();
        if triple {
            self.bump();
            self.bump();
        }
        let interpolate = quote == '"';
        let mut parts: Vec<RawPart> = Vec::new();
        let mut buf = String::new();
        if triple && self.peek() == Some('\n') {
            self.bump();
        }
        loop {
            match self.peek() {
                None => {
                    return Err(Diagnostic::incomplete(
                        if triple {
                            "unterminated triple-quoted text"
                        } else {
                            "unterminated text literal"
                        },
                        start,
                    ))
                }
                Some(c) if c == quote => {
                    if triple {
                        if self.peek2() == Some(quote) && self.chars.get(self.i + 2) == Some(&quote)
                        {
                            self.bump();
                            self.bump();
                            self.bump();
                            break;
                        }
                        buf.push(c);
                        self.bump();
                    } else {
                        self.bump();
                        break;
                    }
                }
                Some('\\') => {
                    self.bump();
                    let esc = self.bump().ok_or_else(|| {
                        Diagnostic::incomplete("unterminated escape sequence", self.pos())
                    })?;
                    match esc {
                        'n' => buf.push('\n'),
                        't' => buf.push('\t'),
                        'r' => buf.push('\r'),
                        '0' => buf.push('\0'),
                        '\\' => buf.push('\\'),
                        '"' => buf.push('"'),
                        '\'' => buf.push('\''),
                        '{' => buf.push('{'),
                        '}' => buf.push('}'),
                        'u' => {
                            if self.bump() != Some('{') {
                                return Err(Diagnostic::error(
                                    "unicode escapes look like `\\u{1F600}`",
                                    self.pos(),
                                ));
                            }
                            let mut hex = String::new();
                            while let Some(c) = self.peek() {
                                if c == '}' {
                                    break;
                                }
                                if c.is_ascii_hexdigit() {
                                    hex.push(c);
                                    self.bump();
                                } else {
                                    return Err(Diagnostic::error(
                                        "invalid hexadecimal digit in unicode escape",
                                        self.pos(),
                                    ));
                                }
                            }
                            if self.bump() != Some('}') {
                                return Err(Diagnostic::incomplete(
                                    "unterminated unicode escape",
                                    self.pos(),
                                ));
                            }
                            let n = u32::from_str_radix(&hex, 16).map_err(|_| {
                                Diagnostic::error("invalid unicode escape", self.pos())
                            })?;
                            let ch = char::from_u32(n).ok_or_else(|| {
                                Diagnostic::error(
                                    "unicode escape is not a scalar value",
                                    self.pos(),
                                )
                            })?;
                            buf.push(ch);
                        }
                        other => {
                            // Keep unknown escapes verbatim (useful for regex-like text).
                            buf.push('\\');
                            buf.push(other);
                        }
                    }
                }
                Some('{') if interpolate => {
                    let hole_line = self.line;
                    self.bump();
                    let mut inner = String::new();
                    let mut depth = 1usize;
                    while let Some(c) = self.peek() {
                        if c == '{' {
                            depth += 1;
                            inner.push(c);
                            self.bump();
                        } else if c == '}' {
                            depth -= 1;
                            if depth == 0 {
                                self.bump();
                                break;
                            }
                            inner.push(c);
                            self.bump();
                        } else if c == '"' || c == '\'' {
                            let q = c;
                            inner.push(c);
                            self.bump();
                            while let Some(d) = self.peek() {
                                inner.push(d);
                                self.bump();
                                if d == '\\' {
                                    if let Some(e) = self.peek() {
                                        inner.push(e);
                                        self.bump();
                                    }
                                } else if d == q {
                                    break;
                                }
                            }
                        } else {
                            inner.push(c);
                            self.bump();
                        }
                    }
                    if depth != 0 {
                        return Err(Diagnostic::incomplete(
                            "unterminated interpolation hole; missing `}`",
                            start,
                        ));
                    }
                    if !buf.is_empty() {
                        parts.push(RawPart::Text(std::mem::take(&mut buf)));
                    }
                    parts.push(RawPart::Expr {
                        src: inner,
                        line: hole_line,
                    });
                }
                Some(c) => {
                    buf.push(c);
                    self.bump();
                }
            }
        }
        if !buf.is_empty() {
            parts.push(RawPart::Text(buf));
        }
        if !interpolate {
            let mut s = String::new();
            for p in parts {
                match p {
                    RawPart::Text(t) => s.push_str(&t),
                    RawPart::Expr { .. } => unreachable!("single-quoted text cannot have holes"),
                }
            }
            return Ok(TokenKind::RawText(s));
        }
        if parts.is_empty() {
            return Ok(TokenKind::Text(Vec::new()));
        }
        // A single literal part is still returned as Text for speed; the parser
        // handles both representations uniformly.
        Ok(TokenKind::Text(parts))
    }
}

fn is_ident_start(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}

fn is_ident_continue(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

/// Convenience used by the REPL to tell whether a source fragment is empty.
pub fn is_blank(src: &str) -> bool {
    src.chars().all(|c| c.is_whitespace() || c == '#')
        || src.lines().all(|l| {
            let t = l.trim_start();
            t.is_empty() || t.starts_with('#')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<TokenKind> {
        Lexer::new(src, 0, 1)
            .tokenize()
            .unwrap()
            .into_iter()
            .map(|t| t.kind)
            .collect()
    }

    #[test]
    fn ignores_a_leading_utf8_bom() {
        let k = kinds("\u{feff}x := 1");
        assert!(matches!(k[0], TokenKind::Ident(ref name) if name == "x"));
        assert!(k.iter().any(|t| matches!(t, TokenKind::Define)));
    }

    #[test]
    fn lexes_keywords_and_ops() {
        let k = kinds("x := 1 |> add(2)\nwhen x > 2 then end");
        assert!(k.iter().any(|t| matches!(t, TokenKind::Define)));
        assert!(k.iter().any(|t| matches!(t, TokenKind::Pipe)));
        assert!(k.iter().any(|t| matches!(t, TokenKind::Newline)));
        assert!(k.iter().any(|t| matches!(t, TokenKind::When)));
        assert!(k.iter().any(|t| matches!(t, TokenKind::Then)));
        assert!(k.iter().any(|t| matches!(t, TokenKind::End)));
    }

    #[test]
    fn strings_interpolate() {
        let k = kinds(r#""hello {name}""#);
        match &k[0] {
            TokenKind::Text(parts) => {
                assert_eq!(parts.len(), 2);
                assert!(matches!(&parts[0], RawPart::Text(s) if s == "hello "));
                assert!(matches!(&parts[1], RawPart::Expr { src, .. } if src == "name"));
            }
            other => panic!("not text: {other:?}"),
        }
    }

    #[test]
    fn newlines_inside_brackets_are_separators() {
        let k = kinds("[\n1,\n2\n]\nx");
        let newlines = k.iter().filter(|t| matches!(t, TokenKind::Newline)).count();
        assert_eq!(newlines, 4);
        let first_newline = k
            .iter()
            .position(|t| matches!(t, TokenKind::Newline))
            .unwrap();
        assert!(matches!(k[first_newline + 1], TokenKind::Int(1)));
    }
}
