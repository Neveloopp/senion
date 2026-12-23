//! ANSI styling shared by diagnostics, the `color`/`ansi` library and `log`.
//!
//! Colour is decided per stream so redirected output stays plain. The same
//! environment switches are honoured everywhere:
//!
//! - `SENION_COLOR=always|never|auto` has the final word.
//! - `CLICOLOR_FORCE` (any value except `0`) forces colour.
//! - `NO_COLOR` (non-empty) and `CLICOLOR=0` disable colour.
//! - `TERM=dumb` disables colour in `auto` mode.

use std::env;
use std::io::IsTerminal;

pub const RESET: &str = "\x1b[0m";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    Stdout,
    Stderr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorMode {
    Auto,
    Always,
    Never,
}

impl ColorMode {
    /// Parse an explicit mode. Unknown values fall back to `auto`.
    pub fn parse(value: &str) -> ColorMode {
        match value.trim().to_ascii_lowercase().as_str() {
            "always" | "force" | "yes" | "true" | "on" | "1" => ColorMode::Always,
            "never" | "no" | "false" | "off" | "0" => ColorMode::Never,
            _ => ColorMode::Auto,
        }
    }
}

/// Resolve colour for a stream, reading the environment and the real TTY.
pub fn enabled(stream: Stream) -> bool {
    let tty = match stream {
        Stream::Stdout => std::io::stdout().is_terminal(),
        Stream::Stderr => std::io::stderr().is_terminal(),
    };
    let senion = env::var("SENION_COLOR").ok();
    let clicolor = env::var("CLICOLOR").ok();
    let force = env::var("CLICOLOR_FORCE").ok();
    let no_color = env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty());
    let term = env::var("TERM").ok();
    decide(
        tty,
        senion.as_deref(),
        no_color,
        clicolor.as_deref(),
        force.as_deref(),
        term.as_deref(),
    )
}

pub fn stdout_enabled() -> bool {
    enabled(Stream::Stdout)
}

pub fn stderr_enabled() -> bool {
    enabled(Stream::Stderr)
}

/// Pure decision table, split out so it can be tested without touching the
/// process environment.
fn decide(
    tty: bool,
    senion: Option<&str>,
    no_color: bool,
    clicolor: Option<&str>,
    force: Option<&str>,
    term: Option<&str>,
) -> bool {
    if let Some(value) = senion {
        match ColorMode::parse(value) {
            ColorMode::Always => return true,
            ColorMode::Never => return false,
            ColorMode::Auto => {}
        }
    }
    if force.is_some_and(|value| value != "0" && !value.is_empty()) {
        return true;
    }
    if no_color || clicolor == Some("0") {
        return false;
    }
    tty && term != Some("dumb")
}

/// Wrap `text` in an SGR sequence. Empty styles and disabled colour return the
/// original text untouched.
pub fn paint(text: &str, code: &str, color: bool) -> String {
    if !color || code.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + code.len() + 7);
    out.push_str("\x1b[");
    out.push_str(code);
    out.push('m');
    out.push_str(text);
    out.push_str(RESET);
    out
}

/// Remove CSI/OSC escape sequences. Useful for measuring or reusing styled
/// text in plain contexts.
pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            out.push(c);
            continue;
        }
        match chars.peek() {
            Some('[') => {
                chars.next();
                while let Some(c) = chars.next() {
                    if ('\x40'..='\x7e').contains(&c) {
                        break;
                    }
                }
            }
            Some(']') => {
                chars.next();
                while let Some(c) = chars.next() {
                    if c == '\x07' {
                        break;
                    }
                    if c == '\x1b' && chars.peek() == Some(&'\\') {
                        chars.next();
                        break;
                    }
                }
            }
            Some(_) => {
                chars.next();
            }
            None => {}
        }
    }
    out
}

/// Visible character count after removing ANSI escapes. This is a character
/// count, not a terminal-cell width (wide glyphs still count as one).
pub fn visible_width(text: &str) -> usize {
    strip_ansi(text).chars().count()
}

/// A parsed SGR style, e.g. `bold red` or `#ff8800 bg:#101010`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Style {
    codes: Vec<String>,
}

impl Style {
    pub fn parse(spec: &str) -> Result<Style, String> {
        let mut codes = Vec::new();
        for token in tokenize(spec) {
            let code = parse_token(&token)?;
            if !codes.contains(&code) {
                codes.push(code);
            }
        }
        Ok(Style { codes })
    }

    pub fn is_empty(&self) -> bool {
        self.codes.is_empty()
    }

    pub fn sgr(&self) -> String {
        self.codes.join(";")
    }

    pub fn apply(&self, text: &str, color: bool) -> String {
        paint(text, &self.sgr(), color)
    }
}

/// Split a style list on whitespace and commas, but keep commas inside
/// `rgb(...)` intact.
fn tokenize(spec: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    for c in spec.chars() {
        match c {
            '(' => {
                depth += 1;
                current.push(c);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                current.push(c);
            }
            c if depth == 0 && (c.is_whitespace() || c == ',') => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(c),
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn parse_token(token: &str) -> Result<String, String> {
    let lower = token.to_ascii_lowercase();
    if let Some(code) = attribute(&lower) {
        return Ok(code.to_string());
    }
    if let Some(rest) = lower
        .strip_prefix("fg:")
        .or_else(|| lower.strip_prefix("foreground:"))
    {
        return parse_color(rest, false, token);
    }
    if let Some(rest) = lower
        .strip_prefix("bg:")
        .or_else(|| lower.strip_prefix("background:"))
    {
        return parse_color(rest, true, token);
    }
    if let Some(rest) = lower
        .strip_prefix("bg_")
        .or_else(|| lower.strip_prefix("on_"))
    {
        return parse_color(rest, true, token);
    }
    parse_color(&lower, false, token)
}

fn attribute(token: &str) -> Option<&'static str> {
    Some(match token {
        "reset" => "0",
        "bold" | "bright" => "1",
        "dim" | "faint" => "2",
        "italic" => "3",
        "underline" | "underlined" => "4",
        "blink" => "5",
        "reverse" | "inverse" | "invert" => "7",
        "hidden" | "conceal" => "8",
        "strike" | "strikethrough" | "crossed" => "9",
        _ => return None,
    })
}

fn named_color(name: &str) -> Option<(u8, bool)> {
    Some((
        match name {
            "black" => 0,
            "red" => 1,
            "green" => 2,
            "yellow" => 3,
            "blue" => 4,
            "magenta" | "purple" => 5,
            "cyan" => 6,
            "white" => 7,
            "gray" | "grey" => 0,
            "bright_black" | "brightblack" => 0,
            "bright_red" | "brightred" => 1,
            "bright_green" | "brightgreen" => 2,
            "bright_yellow" | "brightyellow" => 3,
            "bright_blue" | "brightblue" => 4,
            "bright_magenta" | "brightmagenta" | "bright_purple" => 5,
            "bright_cyan" | "brightcyan" => 6,
            "bright_white" | "brightwhite" => 7,
            _ => return None,
        },
        matches!(
            name,
            "gray"
                | "grey"
                | "bright_black"
                | "brightblack"
                | "bright_red"
                | "brightred"
                | "bright_green"
                | "brightgreen"
                | "bright_yellow"
                | "brightyellow"
                | "bright_blue"
                | "brightblue"
                | "bright_magenta"
                | "brightmagenta"
                | "bright_purple"
                | "bright_cyan"
                | "brightcyan"
                | "bright_white"
                | "brightwhite"
        ),
    ))
}

fn parse_color(value: &str, background: bool, original: &str) -> Result<String, String> {
    if value == "default" {
        return Ok(if background { "49" } else { "39" }.to_string());
    }
    if let Some((name, bright)) = named_color(value) {
        let code = match (background, bright) {
            (false, false) => 30 + name,
            (false, true) => 90 + name,
            (true, false) => 40 + name,
            (true, true) => 100 + name,
        };
        return Ok(code.to_string());
    }
    if let Some(hex) = value.strip_prefix('#') {
        let (r, g, b) = parse_hex(hex)?;
        return Ok(if background {
            format!("48;2;{r};{g};{b}")
        } else {
            format!("38;2;{r};{g};{b}")
        });
    }
    if let Some(inner) = value
        .strip_prefix("rgb(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let (r, g, b) = parse_rgb(inner)?;
        return Ok(if background {
            format!("48;2;{r};{g};{b}")
        } else {
            format!("38;2;{r};{g};{b}")
        });
    }
    if let Ok(index) = value.parse::<u8>() {
        return Ok(if background {
            format!("48;5;{index}")
        } else {
            format!("38;5;{index}")
        });
    }
    Err(format!("unknown style `{original}`"))
}

fn parse_hex(hex: &str) -> Result<(u8, u8, u8), String> {
    let expanded;
    let hex = if hex.len() == 3 {
        expanded = hex.chars().flat_map(|c| [c, c]).collect::<String>();
        expanded.as_str()
    } else {
        hex
    };
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("invalid hex colour `#{hex}`"));
    }
    let r = u8::from_str_radix(&hex[0..2], 16).expect("validated hex");
    let g = u8::from_str_radix(&hex[2..4], 16).expect("validated hex");
    let b = u8::from_str_radix(&hex[4..6], 16).expect("validated hex");
    Ok((r, g, b))
}

fn parse_rgb(inner: &str) -> Result<(u8, u8, u8), String> {
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    if parts.len() != 3 {
        return Err("rgb() needs three components".into());
    }
    let mut values = [0u8; 3];
    for (index, part) in parts.iter().enumerate() {
        values[index] = part
            .parse::<u8>()
            .map_err(|_| format!("invalid rgb component `{part}`"))?;
    }
    Ok((values[0], values[1], values[2]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_removes_csi_and_osc() {
        assert_eq!(strip_ansi("\x1b[1;31mhola\x1b[0m"), "hola");
        assert_eq!(strip_ansi("\x1b]8;;url\x07link\x1b]8;;\x07"), "link");
        assert_eq!(strip_ansi("plain"), "plain");
    }

    #[test]
    fn styles_parse_and_apply() {
        let style = Style::parse("bold red").unwrap();
        assert_eq!(style.sgr(), "1;31");
        assert_eq!(style.apply("x", true), "\x1b[1;31mx\x1b[0m");
        assert_eq!(style.apply("x", false), "x");
        assert_eq!(Style::parse("").unwrap().sgr(), "");
    }

    #[test]
    fn styles_support_colors() {
        assert_eq!(Style::parse("bright_red").unwrap().sgr(), "91");
        assert_eq!(Style::parse("bg:blue").unwrap().sgr(), "44");
        assert_eq!(Style::parse("#f80").unwrap().sgr(), "38;2;255;136;0");
        assert_eq!(Style::parse("rgb(1, 2, 3)").unwrap().sgr(), "38;2;1;2;3");
        assert_eq!(Style::parse("bg:#000000").unwrap().sgr(), "48;2;0;0;0");
        assert_eq!(Style::parse("fg:123").unwrap().sgr(), "38;5;123");
        assert!(Style::parse("nope").is_err());
    }

    #[test]
    fn visible_width_ignores_ansi() {
        assert_eq!(visible_width("\x1b[32mhola\x1b[0m"), 4);
    }

    #[test]
    fn decision_table() {
        assert!(decide(true, None, false, None, None, None));
        assert!(!decide(false, None, false, None, None, None));
        assert!(!decide(true, None, false, None, None, Some("dumb")));
        assert!(!decide(true, None, true, None, None, None));
        assert!(!decide(true, None, false, Some("0"), None, None));
        assert!(decide(false, Some("always"), true, Some("0"), None, None));
        assert!(!decide(true, Some("never"), false, None, Some("1"), None));
        assert!(decide(false, None, false, None, Some("1"), None));
    }
}
