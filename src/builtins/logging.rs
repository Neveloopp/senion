//! Native `color`/`ansi` and `log` namespaces.
//!
//! Colour decisions live in [`crate::style`], so the CLI diagnostics and these
//! libraries always agree on `NO_COLOR`, `CLICOLOR*`, `SENION_COLOR` and TTY
//! detection.

use std::cell::RefCell;
use std::io::Write as _;
use std::rc::Rc;

use crate::diag::{RuntimeError, VResult};
use crate::style::{self, Style};
use crate::value::{Map, Value};
use crate::vm::Vm;

use super::helpers::{arity, int_arg, namespace, text_arg};
use super::Globals;

/// Default threshold: `info`.
pub const DEFAULT_LEVEL: u8 = 2;

const LEVEL_NAMES: [&str; 6] = ["trace", "debug", "info", "warn", "error", "fatal"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Level(u8);

impl Level {
    fn parse(value: &str) -> Option<Level> {
        let value = value.trim().to_ascii_lowercase();
        let index = match value.as_str() {
            "trace" => 0,
            "debug" => 1,
            "info" | "information" => 2,
            "warn" | "warning" => 3,
            "error" | "err" => 4,
            "fatal" | "critical" | "crit" => 5,
            _ => return None,
        };
        Some(Level(index))
    }

    fn from_rank(rank: u8) -> Option<Level> {
        (rank < LEVEL_NAMES.len() as u8).then_some(Level(rank))
    }

    fn name(self) -> &'static str {
        LEVEL_NAMES[self.0 as usize]
    }

    fn label(self) -> String {
        format!("{:<5}", self.name().to_ascii_uppercase())
    }

    fn code(self) -> &'static str {
        match self.0 {
            0 => "2",
            1 => "36",
            2 => "32",
            3 => "1;33",
            4 => "1;31",
            _ => "1;35",
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Options {
    time: bool,
    color: Option<bool>,
}

pub fn install(env: &mut Globals) {
    let color = namespace(&[
        ("enabled", b_color_enabled),
        ("is_tty", b_color_enabled),
        ("stderr_enabled", b_color_stderr_enabled),
        ("style", b_color_style),
        ("paint", b_color_style),
        ("apply", b_color_style),
        ("strip", b_color_strip),
        ("plain", b_color_strip),
        ("width", b_color_width),
        ("black", b_color_black),
        ("red", b_color_red),
        ("green", b_color_green),
        ("yellow", b_color_yellow),
        ("blue", b_color_blue),
        ("magenta", b_color_magenta),
        ("cyan", b_color_cyan),
        ("white", b_color_white),
        ("gray", b_color_gray),
        ("grey", b_color_gray),
        ("bold", b_color_bold),
        ("dim", b_color_dim),
        ("italic", b_color_italic),
        ("underline", b_color_underline),
        ("inverse", b_color_inverse),
        ("strike", b_color_strike),
        ("rgb", b_color_rgb),
    ]);
    let log = namespace(&[
        ("trace", b_log_trace),
        ("debug", b_log_debug),
        ("info", b_log_info),
        ("warn", b_log_warn),
        ("warning", b_log_warn),
        ("error", b_log_error),
        ("fatal", b_log_fatal),
        ("log", b_log_log),
        ("emit", b_log_log),
        ("format", b_log_format),
        ("set_level", b_log_set_level),
        ("level", b_log_level),
        ("enabled", b_log_enabled),
        ("levels", b_log_levels),
    ]);
    env.insert("color".to_string(), color.clone());
    env.insert("ansi".to_string(), color);
    env.insert("log".to_string(), log);
}

// ---------------------------------------------------------------------------
// color / ansi
// ---------------------------------------------------------------------------

fn b_color_enabled(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "color.enabled")?;
    Ok(Value::Bool(style::stdout_enabled()))
}

fn b_color_stderr_enabled(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "color.stderr_enabled")?;
    Ok(Value::Bool(style::stderr_enabled()))
}

fn b_color_style(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "color.style")?;
    let text = text_arg(args, 0, "color.style")?;
    let spec = style_spec(args, 1, "color.style")?;
    let style =
        Style::parse(&spec).map_err(|error| RuntimeError::new(format!("color.style: {error}")))?;
    let enabled = color_switch(args, 2, "color.style")?;
    Ok(Value::text(style.apply(&text, enabled)))
}

fn b_color_strip(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "color.strip")?;
    let text = text_arg(args, 0, "color.strip")?;
    Ok(Value::text(style::strip_ansi(&text)))
}

fn b_color_width(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "color.width")?;
    let text = text_arg(args, 0, "color.width")?;
    Ok(Value::Int(style::visible_width(&text) as i64))
}

fn style_spec(args: &[Value], index: usize, name: &str) -> VResult<String> {
    match args.get(index) {
        Some(Value::Text(text)) => Ok(text.to_string()),
        Some(Value::List(items)) => {
            let mut parts = Vec::with_capacity(items.borrow().len());
            for item in items.borrow().iter() {
                let Some(text) = item.as_text() else {
                    return Err(RuntimeError::new(format!(
                        "{name}: style list items must be text"
                    )));
                };
                parts.push(text.to_string());
            }
            Ok(parts.join(" "))
        }
        _ => Err(RuntimeError::new(format!(
            "{name}: argument {} must be text or a list of styles",
            index + 1
        ))),
    }
}

fn color_switch(args: &[Value], index: usize, name: &str) -> VResult<bool> {
    match args.get(index) {
        None => Ok(style::stdout_enabled()),
        Some(Value::Bool(value)) => Ok(*value),
        Some(other) => Err(RuntimeError::new(format!(
            "{name}: argument {} must be a bool, got {}",
            index + 1,
            other.type_name()
        ))),
    }
}

fn paint_with(args: &[Value], code: &str, name: &str) -> VResult<Value> {
    arity(args, 1, 2, name)?;
    let text = text_arg(args, 0, name)?;
    let enabled = color_switch(args, 1, name)?;
    Ok(Value::text(style::paint(&text, code, enabled)))
}

fn b_color_black(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    let _ = vm;
    paint_with(args, "30", "color.black")
}

fn b_color_red(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    let _ = vm;
    paint_with(args, "31", "color.red")
}

fn b_color_green(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    let _ = vm;
    paint_with(args, "32", "color.green")
}

fn b_color_yellow(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    let _ = vm;
    paint_with(args, "33", "color.yellow")
}

fn b_color_blue(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    let _ = vm;
    paint_with(args, "34", "color.blue")
}

fn b_color_magenta(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    let _ = vm;
    paint_with(args, "35", "color.magenta")
}

fn b_color_cyan(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    let _ = vm;
    paint_with(args, "36", "color.cyan")
}

fn b_color_white(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    let _ = vm;
    paint_with(args, "37", "color.white")
}

fn b_color_gray(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    let _ = vm;
    paint_with(args, "90", "color.gray")
}

fn b_color_bold(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    let _ = vm;
    paint_with(args, "1", "color.bold")
}

fn b_color_dim(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    let _ = vm;
    paint_with(args, "2", "color.dim")
}

fn b_color_italic(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    let _ = vm;
    paint_with(args, "3", "color.italic")
}

fn b_color_underline(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    let _ = vm;
    paint_with(args, "4", "color.underline")
}

fn b_color_inverse(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    let _ = vm;
    paint_with(args, "7", "color.inverse")
}

fn b_color_strike(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    let _ = vm;
    paint_with(args, "9", "color.strike")
}

fn b_color_rgb(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 4, 5, "color.rgb")?;
    let text = text_arg(args, 0, "color.rgb")?;
    let mut components = [0u8; 3];
    for (index, slot) in components.iter_mut().enumerate() {
        let value = int_arg(args, index + 1, "color.rgb")?;
        *slot = u8::try_from(value)
            .map_err(|_| RuntimeError::new("color.rgb: components must be between 0 and 255"))?;
    }
    let enabled = color_switch(args, 4, "color.rgb")?;
    let code = format!("38;2;{};{};{}", components[0], components[1], components[2]);
    Ok(Value::text(style::paint(&text, &code, enabled)))
}

// ---------------------------------------------------------------------------
// log
// ---------------------------------------------------------------------------

fn b_log_trace(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    emit(vm, Level(0), args, "log.trace")
}

fn b_log_debug(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    emit(vm, Level(1), args, "log.debug")
}

fn b_log_info(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    emit(vm, Level(2), args, "log.info")
}

fn b_log_warn(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    emit(vm, Level(3), args, "log.warn")
}

fn b_log_error(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    emit(vm, Level(4), args, "log.error")
}

fn b_log_fatal(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    emit(vm, Level(5), args, "log.fatal")
}

fn emit(vm: &mut Vm, level: Level, args: &[Value], name: &str) -> VResult<Value> {
    arity(args, 1, 3, name)?;
    if level.0 < vm.log_level {
        return Ok(Value::Nil);
    }
    let message = args[0].to_text();
    let fields = map_option(args, 1, name)?;
    let options = parse_options(args.get(2), name)?;
    let line = format_line(
        level,
        &message,
        fields.as_deref(),
        Options {
            time: options.time,
            color: Some(options.color.unwrap_or_else(style::stderr_enabled)),
        },
    );
    let mut stderr = std::io::stderr().lock();
    let _ = writeln!(stderr, "{line}");
    let _ = stderr.flush();
    Ok(Value::Nil)
}

fn b_log_log(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 4, "log.log")?;
    let level = level_arg(args, 0, "log.log")?;
    if level.0 < vm.log_level {
        return Ok(Value::Nil);
    }
    let message = args[1].to_text();
    let fields = map_option(args, 2, "log.log")?;
    let options = parse_options(args.get(3), "log.log")?;
    let line = format_line(
        level,
        &message,
        fields.as_deref(),
        Options {
            time: options.time,
            color: Some(options.color.unwrap_or_else(style::stderr_enabled)),
        },
    );
    let mut stderr = std::io::stderr().lock();
    let _ = writeln!(stderr, "{line}");
    let _ = stderr.flush();
    Ok(Value::Nil)
}

fn b_log_format(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 4, "log.format")?;
    let level = level_arg(args, 0, "log.format")?;
    let message = args[1].to_text();
    let fields = map_option(args, 2, "log.format")?;
    let options = parse_options(args.get(3), "log.format")?;
    let line = format_line(
        level,
        &message,
        fields.as_deref(),
        Options {
            time: options.time,
            color: Some(options.color.unwrap_or(false)),
        },
    );
    Ok(Value::text(line))
}

fn b_log_set_level(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "log.set_level")?;
    let level = level_arg(args, 0, "log.set_level")?;
    vm.log_level = level.0;
    Ok(Value::text(level.name()))
}

fn b_log_level(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "log.level")?;
    Ok(Value::text(
        Level::from_rank(vm.log_level)
            .unwrap_or(Level(DEFAULT_LEVEL))
            .name(),
    ))
}

fn b_log_enabled(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "log.enabled")?;
    let level = level_arg(args, 0, "log.enabled")?;
    Ok(Value::Bool(level.0 >= vm.log_level))
}

fn b_log_levels(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 0, 0, "log.levels")?;
    Ok(Value::list(
        LEVEL_NAMES.iter().map(|name| Value::text(*name)).collect(),
    ))
}

fn level_arg(args: &[Value], index: usize, name: &str) -> VResult<Level> {
    match args.get(index) {
        Some(Value::Text(text)) => Level::parse(text).ok_or_else(|| {
            RuntimeError::new(format!(
                "{name}: unknown level `{text}` (use trace, debug, info, warn, error or fatal)"
            ))
        }),
        Some(Value::Int(rank)) => u8::try_from(*rank)
            .ok()
            .and_then(Level::from_rank)
            .ok_or_else(|| RuntimeError::new(format!("{name}: level must be between 0 and 5"))),
        Some(other) => Err(RuntimeError::new(format!(
            "{name}: level must be text or an integer, got {}",
            other.type_name()
        ))),
        None => Err(RuntimeError::new(format!("{name}: missing level"))),
    }
}

fn map_option(args: &[Value], index: usize, name: &str) -> VResult<Option<Rc<RefCell<Map>>>> {
    match args.get(index) {
        None | Some(Value::Nil) => Ok(None),
        Some(Value::Map(map)) => Ok(Some(map.clone())),
        Some(other) => Err(RuntimeError::new(format!(
            "{name}: argument {} must be a map, got {}",
            index + 1,
            other.type_name()
        ))),
    }
}

fn parse_options(value: Option<&Value>, name: &str) -> VResult<Options> {
    let mut options = Options {
        time: true,
        color: None,
    };
    let Some(value) = value else {
        return Ok(options);
    };
    if value.is_nil() {
        return Ok(options);
    }
    let Value::Map(map) = value else {
        return Err(RuntimeError::new(format!(
            "{name}: options must be a map, got {}",
            value.type_name()
        )));
    };
    let map = map.borrow();
    if let Some(time) = map.get("time") {
        options.time = time.truthy();
    }
    if let Some(color) = map.get("color") {
        options.color = match color {
            Value::Bool(value) => Some(*value),
            Value::Text(text) if text.eq_ignore_ascii_case("auto") => None,
            Value::Text(text) if text.eq_ignore_ascii_case("always") => Some(true),
            Value::Text(text) if text.eq_ignore_ascii_case("never") => Some(false),
            other => {
                return Err(RuntimeError::new(format!(
                    "{name}: options.color must be a bool or auto/always/never, got {}",
                    other.type_name()
                )))
            }
        };
    }
    Ok(options)
}

fn format_line(
    level: Level,
    message: &str,
    fields: Option<&RefCell<Map>>,
    options: Options,
) -> String {
    let color = options.color.unwrap_or(false);
    let mut out = String::with_capacity(message.len() + 32);
    if options.time {
        let stamp = timestamp();
        if color {
            out.push_str(&style::paint(&stamp, "2", true));
        } else {
            out.push_str(&stamp);
        }
        out.push(' ');
    }
    let label = level.label();
    if color {
        out.push_str(&style::paint(&label, level.code(), true));
    } else {
        out.push_str(&label);
    }
    out.push(' ');
    out.push_str(message);
    if let Some(map) = fields {
        for (key, value) in map.borrow().iter() {
            out.push(' ');
            if color {
                out.push_str(&style::paint(key, "2", true));
            } else {
                out.push_str(key);
            }
            out.push('=');
            out.push_str(&format_field(value));
        }
    }
    out
}

fn format_field(value: &Value) -> String {
    match value {
        Value::Text(text) => {
            let quote = text.is_empty()
                || text
                    .chars()
                    .any(|c| c.is_whitespace() || matches!(c, '=' | '"' | '\\'));
            if quote {
                value.to_json().unwrap_or_else(|_| text.to_string())
            } else {
                text.to_string()
            }
        }
        _ => value.to_json().unwrap_or_else(|_| value.inspect()),
    }
}

fn timestamp() -> String {
    jiff::Timestamp::now()
        .to_zoned(jiff::tz::TimeZone::UTC)
        .strftime("%Y-%m-%dT%H:%M:%SZ")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields() -> Map {
        let mut map = Map::new();
        map.insert("user".into(), Value::text("ana"));
        map.insert("n".into(), Value::Int(2));
        map.insert("msg".into(), Value::text("dos palabras"));
        map
    }

    #[test]
    fn format_without_time_is_stable() {
        let fields = RefCell::new(fields());
        let line = format_line(
            Level(2),
            "hola",
            Some(&fields),
            Options {
                time: false,
                color: Some(false),
            },
        );
        assert_eq!(line, "INFO  hola msg=\"dos palabras\" n=2 user=ana");
    }

    #[test]
    fn format_can_color_levels() {
        let line = format_line(
            Level(4),
            "boom",
            None,
            Options {
                time: false,
                color: Some(true),
            },
        );
        assert_eq!(line, "\x1b[1;31mERROR\x1b[0m boom");
    }

    #[test]
    fn levels_parse_aliases() {
        assert_eq!(Level::parse("warning"), Some(Level(3)));
        assert_eq!(Level::parse("critical"), Some(Level(5)));
        assert_eq!(Level::parse("nope"), None);
        assert_eq!(Level(2).label(), "INFO ");
    }
}
