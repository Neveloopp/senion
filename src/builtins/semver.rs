//! Semantic-version parsing, ordering and range matching.
//!
//! Supports the usual npm-style requirements: exact versions, comparators,
//! caret/tilde ranges, wildcards, hyphen ranges, `||` alternatives and the
//! SemVer prerelease ordering rules. Build metadata is ignored for ordering.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::diag::{RuntimeError, VResult};
use crate::value::Value;
use crate::vm::Vm;

use super::helpers::{arity, iter_values, namespace, text_arg};
use super::Globals;

pub fn install(env: &mut Globals) {
    let semver = namespace(&[
        ("parse", b_parse),
        ("valid", b_valid),
        ("compare", b_compare),
        ("satisfies", b_satisfies),
        ("sort", b_sort),
        ("bump", b_bump),
    ]);
    env.insert("semver".to_string(), semver);
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PreId {
    text: String,
    numeric: bool,
}

impl PreId {
    fn parse(text: &str) -> Result<PreId, String> {
        if text.is_empty() || !text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(format!("invalid prerelease identifier `{text}`"));
        }
        let numeric = text.chars().all(|c| c.is_ascii_digit());
        if numeric && text.len() > 1 && text.starts_with('0') {
            return Err(format!(
                "numeric prerelease identifier `{text}` has a leading zero"
            ));
        }
        Ok(PreId {
            text: text.to_string(),
            numeric,
        })
    }
}

impl Ord for PreId {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.numeric, other.numeric) {
            (true, true) => self
                .text
                .len()
                .cmp(&other.text.len())
                .then_with(|| self.text.cmp(&other.text)),
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (false, false) => self.text.cmp(&other.text),
        }
    }
}

impl PartialOrd for PreId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Clone, Debug)]
struct Version {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Vec<PreId>,
    build: Vec<String>,
}

impl PartialEq for Version {
    fn eq(&self, other: &Self) -> bool {
        self.core() == other.core() && self.pre == other.pre
    }
}

impl Eq for Version {}

impl Version {
    fn core(&self) -> (u64, u64, u64) {
        (self.major, self.minor, self.patch)
    }

    fn text(&self) -> String {
        let mut out = format!("{}.{}.{}", self.major, self.minor, self.patch);
        if !self.pre.is_empty() {
            out.push('-');
            out.push_str(
                &self
                    .pre
                    .iter()
                    .map(|id| id.text.as_str())
                    .collect::<Vec<_>>()
                    .join("."),
            );
        }
        if !self.build.is_empty() {
            out.push('+');
            out.push_str(&self.build.join("."));
        }
        out
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.core().cmp(&other.core()).then_with(|| {
            match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.pre.cmp(&other.pre),
            }
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Clone, Debug)]
struct Partial {
    major: Option<u64>,
    minor: Option<u64>,
    patch: Option<u64>,
    pre: Vec<PreId>,
    build: Vec<String>,
}

impl Partial {
    fn fill(&self) -> Version {
        Version {
            major: self.major.unwrap_or(0),
            minor: self.minor.unwrap_or(0),
            patch: self.patch.unwrap_or(0),
            pre: self.pre.clone(),
            build: self.build.clone(),
        }
    }

    fn is_full(&self) -> bool {
        self.major.is_some() && self.minor.is_some() && self.patch.is_some()
    }

    /// First version after the wildcard range, if any.
    fn next(&self) -> Option<(u64, u64, u64)> {
        let major = self.major?;
        if self.minor.is_none() {
            return major.checked_add(1).map(|major| (major, 0, 0));
        }
        let minor = self.minor?;
        if self.patch.is_none() {
            return minor.checked_add(1).map(|minor| (major, minor, 0));
        }
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
}

#[derive(Clone, Debug)]
struct Bound {
    op: Op,
    version: Version,
}

impl Bound {
    fn matches(&self, version: &Version) -> bool {
        match self.op {
            Op::Eq => version == &self.version,
            Op::Ne => version != &self.version,
            Op::Gt => version > &self.version,
            Op::Ge => version >= &self.version,
            Op::Lt => version < &self.version,
            Op::Le => version <= &self.version,
        }
    }
}

fn parse_version(text: &str, name: &str) -> Result<Version, RuntimeError> {
    parse_full(text).map_err(|error| RuntimeError::new(format!("{name}: {error}")))
}

fn parse_full(text: &str) -> Result<Version, String> {
    let text = text.trim();
    let text = text
        .strip_prefix('v')
        .or_else(|| text.strip_prefix('V'))
        .unwrap_or(text);
    if text.is_empty() {
        return Err("version is empty".into());
    }
    let (without_build, build) = split_build(text)?;
    let (core, pre) = match without_build.split_once('-') {
        Some((core, pre)) => (core, parse_prerelease(pre)?),
        None => (without_build, Vec::new()),
    };
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 {
        return Err(format!(
            "`{text}` is not a complete MAJOR.MINOR.PATCH version"
        ));
    }
    let major = parse_core(parts[0])?;
    let minor = parse_core(parts[1])?;
    let patch = parse_core(parts[2])?;
    Ok(Version {
        major,
        minor,
        patch,
        pre,
        build,
    })
}

fn split_build(text: &str) -> Result<(&str, Vec<String>), String> {
    match text.split_once('+') {
        None => Ok((text, Vec::new())),
        Some((core, build)) => {
            if build.is_empty() {
                return Err("build metadata is empty".into());
            }
            let ids = build
                .split('.')
                .map(|id| {
                    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                        Err(format!("invalid build identifier `{id}`"))
                    } else {
                        Ok(id.to_string())
                    }
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok((core, ids))
        }
    }
}

fn parse_core(part: &str) -> Result<u64, String> {
    if part.is_empty() || !part.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!("invalid numeric component `{part}`"));
    }
    if part.len() > 1 && part.starts_with('0') {
        return Err(format!("numeric component `{part}` has a leading zero"));
    }
    let value = part
        .parse::<u64>()
        .map_err(|_| format!("numeric component `{part}` is too large"))?;
    if value > i64::MAX as u64 {
        return Err(format!("numeric component `{part}` is too large"));
    }
    Ok(value)
}

fn parse_prerelease(text: &str) -> Result<Vec<PreId>, String> {
    if text.is_empty() {
        return Err("prerelease is empty".into());
    }
    text.split('.').map(PreId::parse).collect()
}

fn parse_partial(text: &str, name: &str) -> Result<Partial, RuntimeError> {
    parse_partial_inner(text).map_err(|error| RuntimeError::new(format!("{name}: {error}")))
}

fn parse_partial_inner(text: &str) -> Result<Partial, String> {
    let text = text.trim();
    let text = text
        .strip_prefix('v')
        .or_else(|| text.strip_prefix('V'))
        .unwrap_or(text);
    if text.is_empty() {
        return Err("version is empty".into());
    }
    let (without_build, build) = split_build(text)?;
    let (core, pre) = match without_build.split_once('-') {
        Some((core, pre)) => (core, parse_prerelease(pre)?),
        None => (without_build, Vec::new()),
    };
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() > 3 {
        return Err(format!("`{text}` has more than three components"));
    }
    let mut values: [Option<u64>; 3] = [None, None, None];
    let mut wildcard = false;
    for (index, part) in parts.iter().enumerate() {
        let value = if matches!(*part, "*" | "x" | "X") {
            None
        } else if wildcard {
            return Err(format!("`{text}` has a number after a wildcard component"));
        } else {
            Some(parse_core(part)?)
        };
        if value.is_none() {
            wildcard = true;
        }
        values[index] = value;
    }
    if !pre.is_empty() && values.iter().any(Option::is_none) {
        return Err("prerelease requires a complete MAJOR.MINOR.PATCH version".into());
    }
    Ok(Partial {
        major: values[0],
        minor: values[1],
        patch: values[2],
        pre,
        build,
    })
}

fn b_parse(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "semver.parse")?;
    let text = text_arg(args, 0, "semver.parse")?;
    let version = parse_version(&text, "semver.parse")?;
    let mut map = BTreeMap::new();
    map.insert("major".into(), Value::Int(version.major as i64));
    map.insert("minor".into(), Value::Int(version.minor as i64));
    map.insert("patch".into(), Value::Int(version.patch as i64));
    map.insert(
        "prerelease".into(),
        Value::text(
            version
                .pre
                .iter()
                .map(|id| id.text.as_str())
                .collect::<Vec<_>>()
                .join("."),
        ),
    );
    map.insert("build".into(), Value::text(version.build.join(".")));
    map.insert("text".into(), Value::text(version.text()));
    Ok(Value::map(map))
}

fn b_valid(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "semver.valid")?;
    let text = text_arg(args, 0, "semver.valid")?;
    Ok(Value::Bool(parse_full(&text).is_ok()))
}

fn b_compare(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "semver.compare")?;
    let left = text_arg(args, 0, "semver.compare")?;
    let right = text_arg(args, 1, "semver.compare")?;
    let left = parse_version(&left, "semver.compare")?;
    let right = parse_version(&right, "semver.compare")?;
    let ordering = match left.cmp(&right) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    };
    Ok(Value::Int(ordering))
}

fn b_satisfies(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "semver.satisfies")?;
    let version = text_arg(args, 0, "semver.satisfies")?;
    let requirement = text_arg(args, 1, "semver.satisfies")?;
    let version = parse_version(&version, "semver.satisfies")?;
    let matches = requirement_matches(&version, &requirement)?;
    Ok(Value::Bool(matches))
}

fn requirement_matches(version: &Version, requirement: &str) -> Result<bool, RuntimeError> {
    for alternative in requirement.split("||") {
        let bounds = parse_alternative(alternative, "semver.satisfies")?;
        if bounds.iter().all(|bound| bound.matches(version)) {
            if version.pre.is_empty()
                || bounds.iter().any(|bound| {
                    bound.version.core() == version.core() && !bound.version.pre.is_empty()
                })
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn parse_alternative(text: &str, name: &str) -> Result<Vec<Bound>, RuntimeError> {
    let normalized = text.replace(',', " ");
    let tokens: Vec<&str> = normalized.split_whitespace().collect();
    let mut bounds = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        if index + 2 < tokens.len() && tokens[index + 1] == "-" {
            let low = parse_partial(tokens[index], name)?;
            let high = parse_partial(tokens[index + 2], name)?;
            bounds.push(Bound {
                op: Op::Ge,
                version: low.fill(),
            });
            if high.is_full() {
                bounds.push(Bound {
                    op: Op::Le,
                    version: high.fill(),
                });
            } else if let Some((major, minor, patch)) = high.next() {
                bounds.push(Bound {
                    op: Op::Lt,
                    version: Version {
                        major,
                        minor,
                        patch,
                        pre: Vec::new(),
                        build: Vec::new(),
                    },
                });
            }
            index += 3;
        } else if is_bare_operator(tokens[index]) && index + 1 < tokens.len() {
            let joined = format!("{}{}", tokens[index], tokens[index + 1]);
            parse_comparator(&joined, name, &mut bounds)?;
            index += 2;
        } else {
            parse_comparator(tokens[index], name, &mut bounds)?;
            index += 1;
        }
    }
    Ok(bounds)
}

fn is_bare_operator(token: &str) -> bool {
    matches!(
        token,
        ">=" | "<=" | ">" | "<" | "=" | "==" | "!=" | "^" | "~" | "~>"
    )
}

fn parse_comparator(text: &str, name: &str, bounds: &mut Vec<Bound>) -> Result<(), RuntimeError> {
    let (op, rest) = if let Some(rest) = text.strip_prefix(">=") {
        (Some(Op::Ge), rest)
    } else if let Some(rest) = text.strip_prefix("<=") {
        (Some(Op::Le), rest)
    } else if let Some(rest) = text.strip_prefix("==") {
        (Some(Op::Eq), rest)
    } else if let Some(rest) = text.strip_prefix("!=") {
        (Some(Op::Ne), rest)
    } else if let Some(rest) = text.strip_prefix('>') {
        (Some(Op::Gt), rest)
    } else if let Some(rest) = text.strip_prefix('<') {
        (Some(Op::Lt), rest)
    } else if let Some(rest) = text.strip_prefix('=') {
        (Some(Op::Eq), rest)
    } else if let Some(rest) = text.strip_prefix('^') {
        return caret_range(rest, name, bounds);
    } else if let Some(rest) = text.strip_prefix("~>") {
        return tilde_range(rest, name, bounds);
    } else if let Some(rest) = text.strip_prefix('~') {
        return tilde_range(rest, name, bounds);
    } else {
        (None, text)
    };
    let partial = parse_partial(rest, name)?;
    match op {
        None | Some(Op::Eq) => {
            if partial.major.is_none() {
                return Ok(());
            }
            if partial.is_full() {
                bounds.push(Bound {
                    op: Op::Eq,
                    version: partial.fill(),
                });
            } else {
                bounds.push(Bound {
                    op: Op::Ge,
                    version: partial.fill(),
                });
                if let Some((major, minor, patch)) = partial.next() {
                    bounds.push(Bound {
                        op: Op::Lt,
                        version: Version {
                            major,
                            minor,
                            patch,
                            pre: Vec::new(),
                            build: Vec::new(),
                        },
                    });
                }
            }
        }
        Some(Op::Ne) => {
            if !partial.is_full() {
                return Err(RuntimeError::new(format!(
                    "{name}: `!=` needs a complete MAJOR.MINOR.PATCH version"
                )));
            }
            bounds.push(Bound {
                op: Op::Ne,
                version: partial.fill(),
            });
        }
        Some(Op::Ge) => {
            if partial.major.is_some() {
                bounds.push(Bound {
                    op: Op::Ge,
                    version: partial.fill(),
                });
            }
        }
        Some(Op::Gt) => {
            if let Some((major, minor, patch)) = partial.next() {
                bounds.push(Bound {
                    op: Op::Ge,
                    version: Version {
                        major,
                        minor,
                        patch,
                        pre: Vec::new(),
                        build: Vec::new(),
                    },
                });
            } else if partial.major.is_some() {
                bounds.push(Bound {
                    op: Op::Gt,
                    version: partial.fill(),
                });
            }
        }
        Some(Op::Lt) => {
            if partial.major.is_some() {
                bounds.push(Bound {
                    op: Op::Lt,
                    version: partial.fill(),
                });
            }
        }
        Some(Op::Le) => {
            if partial.is_full() {
                bounds.push(Bound {
                    op: Op::Le,
                    version: partial.fill(),
                });
            } else if let Some((major, minor, patch)) = partial.next() {
                bounds.push(Bound {
                    op: Op::Lt,
                    version: Version {
                        major,
                        minor,
                        patch,
                        pre: Vec::new(),
                        build: Vec::new(),
                    },
                });
            }
        }
    }
    Ok(())
}

fn caret_range(text: &str, name: &str, bounds: &mut Vec<Bound>) -> Result<(), RuntimeError> {
    let partial = parse_partial(text, name)?;
    let Some(major) = partial.major else {
        return Ok(());
    };
    let base = partial.fill();
    let upper = if major > 0 {
        (major + 1, 0, 0)
    } else if partial.minor.is_none() {
        (1, 0, 0)
    } else if base.minor > 0 {
        (0, base.minor + 1, 0)
    } else if partial.patch.is_none() {
        (0, 1, 0)
    } else {
        (0, 0, base.patch + 1)
    };
    bounds.push(Bound {
        op: Op::Ge,
        version: base,
    });
    bounds.push(Bound {
        op: Op::Lt,
        version: Version {
            major: upper.0,
            minor: upper.1,
            patch: upper.2,
            pre: Vec::new(),
            build: Vec::new(),
        },
    });
    Ok(())
}

fn tilde_range(text: &str, name: &str, bounds: &mut Vec<Bound>) -> Result<(), RuntimeError> {
    let partial = parse_partial(text, name)?;
    let Some(major) = partial.major else {
        return Ok(());
    };
    let base = partial.fill();
    let upper = if partial.minor.is_none() {
        (major + 1, 0, 0)
    } else {
        (major, base.minor + 1, 0)
    };
    bounds.push(Bound {
        op: Op::Ge,
        version: base,
    });
    bounds.push(Bound {
        op: Op::Lt,
        version: Version {
            major: upper.0,
            minor: upper.1,
            patch: upper.2,
            pre: Vec::new(),
            build: Vec::new(),
        },
    });
    Ok(())
}

fn b_sort(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "semver.sort")?;
    let values = iter_values(&args[0])
        .map_err(|error| RuntimeError::new(format!("semver.sort: {}", error.message)))?;
    let mut parsed = Vec::with_capacity(values.len());
    for value in values {
        let Some(text) = value.as_text() else {
            return Err(RuntimeError::new(format!(
                "semver.sort: every item must be text, got {}",
                value.type_name()
            )));
        };
        parsed.push((parse_version(text, "semver.sort")?, value));
    }
    parsed.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(Value::list(
        parsed.into_iter().map(|(_, value)| value).collect(),
    ))
}

fn b_bump(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "semver.bump")?;
    let text = text_arg(args, 0, "semver.bump")?;
    let part = text_arg(args, 1, "semver.bump")?.to_ascii_lowercase();
    let version = parse_version(&text, "semver.bump")?;
    let bumped = match part.as_str() {
        "major" => Version {
            major: version
                .major
                .checked_add(1)
                .ok_or_else(|| RuntimeError::new("semver.bump: major is too large"))?,
            minor: 0,
            patch: 0,
            pre: Vec::new(),
            build: Vec::new(),
        },
        "minor" => Version {
            major: version.major,
            minor: version
                .minor
                .checked_add(1)
                .ok_or_else(|| RuntimeError::new("semver.bump: minor is too large"))?,
            patch: 0,
            pre: Vec::new(),
            build: Vec::new(),
        },
        "patch" => Version {
            major: version.major,
            minor: version.minor,
            patch: if version.pre.is_empty() {
                version
                    .patch
                    .checked_add(1)
                    .ok_or_else(|| RuntimeError::new("semver.bump: patch is too large"))?
            } else {
                version.patch
            },
            pre: Vec::new(),
            build: Vec::new(),
        },
        "release" | "stable" => Version {
            pre: Vec::new(),
            build: Vec::new(),
            ..version
        },
        other => {
            return Err(RuntimeError::new(format!(
                "semver.bump: unknown part `{other}` (use major, minor, patch or release)"
            )))
        }
    };
    Ok(Value::text(bumped.text()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        parse_full(text).unwrap()
    }

    #[test]
    fn parses_and_orders() {
        assert_eq!(v("1.2.3").text(), "1.2.3");
        assert_eq!(v("v1.2.3-beta.1+build.7").text(), "1.2.3-beta.1+build.7");
        assert!(v("1.2.3-alpha") < v("1.2.3"));
        assert!(v("1.2.3-alpha.2") < v("1.2.3-alpha.10"));
        assert!(v("1.2.3-alpha") < v("1.2.3-beta"));
        assert!(v("1.2.3") < v("1.3.0"));
        assert_eq!(v("1.2.3+one"), v("1.2.3+two"));
        assert!(parse_full("1.2").is_err());
        assert!(parse_full("01.2.3").is_err());
    }

    #[test]
    fn ranges_match_npm_style() {
        let cases = [
            ("1.2.3", "^1.2.0", true),
            ("2.0.0", "^1.2.0", false),
            ("0.2.9", "^0.2.3", true),
            ("0.3.0", "^0.2.3", false),
            ("0.0.3", "^0.0.3", true),
            ("0.0.4", "^0.0.3", false),
            ("1.2.9", "~1.2.3", true),
            ("1.3.0", "~1.2.3", false),
            ("1.9.0", "1.x", true),
            ("2.0.0", "1.x", false),
            ("1.2.7", ">=1.2.0 <2.0.0", true),
            ("2.0.0", ">=1.2.0 <2.0.0", false),
            ("1.2.7", ">= 1.2.0 < 2.0.0", true),
            ("2.0.0", ">= 1.2.0 < 2.0.0", false),
            ("1.2.3", "1.2.3 || 2.0.0", true),
            ("1.2.3-beta.1", ">=1.2.3-beta.1 <2.0.0", true),
            ("1.2.3-beta.1", ">=1.2.3 <2.0.0", false),
            ("1.2.3", "1.2 - 1.4", true),
            ("1.5.0", "1.2 - 1.4", false),
            ("1.2.3", "*", true),
        ];
        for (version, requirement, expected) in cases {
            assert_eq!(
                requirement_matches(&v(version), requirement).unwrap(),
                expected,
                "{version} against {requirement}"
            );
        }
    }

    #[test]
    fn bumps_versions() {
        assert_eq!(bump_text("1.2.3", "major"), "2.0.0");
        assert_eq!(bump_text("1.2.3", "minor"), "1.3.0");
        assert_eq!(bump_text("1.2.3", "patch"), "1.2.4");
        assert_eq!(bump_text("1.2.3-beta.2+abc", "release"), "1.2.3");
    }

    fn bump_text(text: &str, part: &str) -> String {
        let version = v(text);
        match part {
            "major" => Version {
                major: version.major + 1,
                minor: 0,
                patch: 0,
                pre: Vec::new(),
                build: Vec::new(),
            }
            .text(),
            "minor" => Version {
                major: version.major,
                minor: version.minor + 1,
                patch: 0,
                pre: Vec::new(),
                build: Vec::new(),
            }
            .text(),
            "patch" => Version {
                major: version.major,
                minor: version.minor,
                patch: version.patch + 1,
                pre: Vec::new(),
                build: Vec::new(),
            }
            .text(),
            _ => Version {
                pre: Vec::new(),
                build: Vec::new(),
                ..version
            }
            .text(),
        }
    }
}
