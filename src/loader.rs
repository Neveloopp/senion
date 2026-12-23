//! Source loader and textual module expansion.
//!
//! `use "./file.sen"` inserts the statements of another file at the point of
//! the `use`. Imports are resolved relative to the importing file, then inside
//! `sen_modules/` directories (Senion packages installed from GitHub).
//!
//! The loader records every source file in a [`SourceMap`] so diagnostics and
//! runtime traces can point at the original file and line.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::ast::*;
use crate::diag::{Diagnostic, Pos, SourceMap};
use crate::lexer::Lexer;
use crate::parser;

pub struct Loaded {
    pub program: Program,
    pub sources: SourceMap,
}

pub struct LoadFailure {
    pub diagnostic: Diagnostic,
    pub sources: SourceMap,
}

impl LoadFailure {
    pub fn render(&self) -> String {
        self.sources.render(&self.diagnostic)
    }

    pub fn render_colored(&self) -> String {
        self.sources.render_colored(&self.diagnostic)
    }
}

struct Context {
    sources: SourceMap,
    loaded: BTreeSet<PathBuf>,
}

/// Load a program from a `.sen` file, expanding all textual imports.
pub fn load_program(entry: &Path) -> Result<Loaded, LoadFailure> {
    let mut context = Context {
        sources: SourceMap::default(),
        loaded: BTreeSet::new(),
    };
    let mut stack = Vec::new();
    let entry = if entry.exists() {
        entry.to_path_buf()
    } else {
        return Err(context.failure(Diagnostic::error(
            format!("source file `{}` does not exist", entry.display()),
            None,
        )));
    };
    match load_file(&entry, None, &mut context, &mut stack) {
        Ok(program) => Ok(Loaded {
            program,
            sources: context.sources,
        }),
        Err(diagnostic) => Err(LoadFailure {
            diagnostic,
            sources: context.sources,
        }),
    }
}

/// Load source provided directly (used by the REPL and `sen check -`).
pub fn load_source(name: &str, text: &str, base_dir: &Path) -> Result<Loaded, LoadFailure> {
    let mut context = Context {
        sources: SourceMap::default(),
        loaded: BTreeSet::new(),
    };
    let mut stack = Vec::new();
    match load_text(name, text, base_dir, &mut context, &mut stack) {
        Ok(program) => Ok(Loaded {
            program,
            sources: context.sources,
        }),
        Err(diagnostic) => Err(LoadFailure {
            diagnostic,
            sources: context.sources,
        }),
    }
}

impl Context {
    fn failure(&self, diagnostic: Diagnostic) -> LoadFailure {
        LoadFailure {
            diagnostic,
            sources: self.sources.clone(),
        }
    }
}

fn load_file(
    path: &Path,
    origin: Option<Pos>,
    context: &mut Context,
    stack: &mut Vec<PathBuf>,
) -> Result<Program, Diagnostic> {
    load_file_inner(path, origin, context, stack, false)
}

/// Load a module for a namespaced import. It is evaluated at its import site,
/// so it does not collapse into the "already included" empty program.
fn load_file_fresh(
    path: &Path,
    origin: Option<Pos>,
    context: &mut Context,
    stack: &mut Vec<PathBuf>,
) -> Result<Program, Diagnostic> {
    load_file_inner(path, origin, context, stack, true)
}

fn load_file_inner(
    path: &Path,
    origin: Option<Pos>,
    context: &mut Context,
    stack: &mut Vec<PathBuf>,
    fresh: bool,
) -> Result<Program, Diagnostic> {
    let canonical = path.canonicalize().map_err(|error| {
        Diagnostic::error(
            format!("could not open module `{}`: {error}", path.display()),
            origin,
        )
    })?;
    if stack.contains(&canonical) {
        let mut chain: Vec<String> = stack
            .iter()
            .map(|path| path.display().to_string())
            .collect();
        chain.push(canonical.display().to_string());
        return Err(Diagnostic::error(
            format!("circular import: {}", chain.join(" -> ")),
            origin,
        ));
    }
    if !fresh && context.loaded.contains(&canonical) {
        return Ok(Program { stmts: Vec::new() });
    }
    let text = std::fs::read_to_string(&canonical).map_err(|error| {
        Diagnostic::error(
            format!("could not read module `{}`: {error}", canonical.display()),
            origin,
        )
    })?;
    if !fresh {
        context.loaded.insert(canonical.clone());
    }
    stack.push(canonical.clone());
    let base_dir = canonical.parent().unwrap_or_else(|| Path::new("."));
    let result = load_parsed_text(
        &canonical.display().to_string(),
        &text,
        base_dir,
        context,
        stack,
    );
    stack.pop();
    result
}

fn load_text(
    name: &str,
    text: &str,
    base_dir: &Path,
    context: &mut Context,
    stack: &mut Vec<PathBuf>,
) -> Result<Program, Diagnostic> {
    load_parsed_text(name, text, base_dir, context, stack)
}

fn load_parsed_text(
    name: &str,
    text: &str,
    base_dir: &Path,
    context: &mut Context,
    stack: &mut Vec<PathBuf>,
) -> Result<Program, Diagnostic> {
    let file = context.sources.add(name, text);
    let tokens = Lexer::new(text, file, 1).tokenize()?;
    let program = parser::parse(tokens, file)?;
    let stmts = expand_stmts(program.stmts, base_dir, context, stack)?;
    Ok(Program { stmts })
}

/// Build `alias := (fn() ...module... return {exports} end)()` for
/// `use "module.sen" as alias`. The wrapper isolates module globals in a
/// closure and only the exported names cross the boundary.
fn namespaced_module(alias: String, mut body: Vec<Stmt>, pos: Pos) -> Vec<Stmt> {
    let exports = module_exports(&body);
    let entries = exports
        .into_iter()
        .map(|name| {
            let ident = Expr::new(ExprKind::Ident(name.clone()), pos);
            (name, ident)
        })
        .collect();
    body.push(Stmt {
        kind: StmtKind::Return(Some(Expr::new(ExprKind::Map(entries), pos))),
        pos,
    });
    let lambda = Expr::new(
        ExprKind::Lambda {
            params: Vec::new(),
            body,
        },
        pos,
    );
    let call = Expr::new(
        ExprKind::Call {
            callee: Box::new(lambda),
            args: Vec::new(),
        },
        pos,
    );
    vec![Stmt {
        kind: StmtKind::Define {
            target: Pattern::new(PatternKind::Bind(alias), pos),
            value: call,
        },
        pos,
    }]
}

fn declared_name(stmt: &Stmt) -> Option<String> {
    match &stmt.kind {
        StmtKind::Fn { name, .. } => Some(name.clone()),
        StmtKind::Define { target, .. } => match &target.kind {
            PatternKind::Bind(name) => Some(name.clone()),
            _ => None,
        },
        _ => None,
    }
}

fn module_exports(stmts: &[Stmt]) -> Vec<String> {
    let explicit: Vec<String> = stmts
        .iter()
        .filter_map(|stmt| match &stmt.kind {
            StmtKind::Export(inner) => declared_name(inner),
            _ => None,
        })
        .collect();
    if !explicit.is_empty() {
        return explicit;
    }
    // Modules without `export` expose their top-level functions and values,
    // except the conventional `_private` names.
    stmts
        .iter()
        .filter_map(declared_name)
        .filter(|name| !name.starts_with('_'))
        .collect()
}

fn expand_stmts(
    stmts: Vec<Stmt>,
    base_dir: &Path,
    context: &mut Context,
    stack: &mut Vec<PathBuf>,
) -> Result<Vec<Stmt>, Diagnostic> {
    let mut out = Vec::new();
    for stmt in stmts {
        out.extend(expand_stmt(stmt, base_dir, context, stack)?);
    }
    Ok(out)
}

fn expand_stmt(
    stmt: Stmt,
    base_dir: &Path,
    context: &mut Context,
    stack: &mut Vec<PathBuf>,
) -> Result<Vec<Stmt>, Diagnostic> {
    let pos = stmt.pos;
    match stmt.kind {
        StmtKind::Use { path, alias } => {
            let resolved = resolve_module(&path, base_dir);
            if let Some(alias) = &alias {
                if resolved.is_none() && is_native_module_name(&path) {
                    return Ok(vec![Stmt {
                        kind: StmtKind::Define {
                            target: Pattern::new(PatternKind::Bind(alias.clone()), pos),
                            value: Expr::new(ExprKind::Ident(path), pos),
                        },
                        pos,
                    }]);
                }
            }
            let target = resolved.ok_or_else(|| {
                let mut message = format!("module `{path}` was not found");
                if !path.starts_with('.') && !path.starts_with('/') {
                    message
                        .push_str("; install it with `sen add owner/repo` or use a relative path");
                }
                Diagnostic::error(message, pos).with_hint(format!(
                    "searched relative to {} and in sen_modules/ directories",
                    base_dir.display()
                ))
            })?;
            if let Some(alias) = alias {
                let loaded = load_file_fresh(&target, Some(pos), context, stack)?;
                return Ok(namespaced_module(alias, loaded.stmts, pos));
            }
            let loaded = load_file(&target, Some(pos), context, stack)?;
            Ok(loaded.stmts)
        }
        StmtKind::Export(inner) => {
            let inner = *inner;
            let expanded = expand_stmt(inner, base_dir, context, stack)?;
            Ok(expanded
                .into_iter()
                .map(|stmt| Stmt {
                    kind: StmtKind::Export(Box::new(stmt)),
                    pos,
                })
                .collect())
        }
        StmtKind::Fn { name, params, body } => {
            let body = expand_stmts(body, base_dir, context, stack)?;
            Ok(vec![Stmt {
                kind: StmtKind::Fn { name, params, body },
                pos,
            }])
        }
        StmtKind::While { cond, body } => {
            let cond = expand_expr(cond, base_dir, context, stack)?;
            let body = expand_stmts(body, base_dir, context, stack)?;
            Ok(vec![Stmt {
                kind: StmtKind::While { cond, body },
                pos,
            }])
        }
        StmtKind::For {
            pattern,
            iter,
            body,
        } => {
            let iter = expand_expr(iter, base_dir, context, stack)?;
            let body = expand_stmts(body, base_dir, context, stack)?;
            Ok(vec![Stmt {
                kind: StmtKind::For {
                    pattern,
                    iter,
                    body,
                },
                pos,
            }])
        }
        StmtKind::Define { target, value } => {
            let value = expand_expr(value, base_dir, context, stack)?;
            Ok(vec![Stmt {
                kind: StmtKind::Define { target, value },
                pos,
            }])
        }
        StmtKind::Assign { target, op, value } => {
            let target = expand_expr(target, base_dir, context, stack)?;
            let value = expand_expr(value, base_dir, context, stack)?;
            Ok(vec![Stmt {
                kind: StmtKind::Assign { target, op, value },
                pos,
            }])
        }
        StmtKind::Expr(expr) => Ok(vec![Stmt {
            kind: StmtKind::Expr(expand_expr(expr, base_dir, context, stack)?),
            pos,
        }]),
        StmtKind::Return(Some(expr)) => Ok(vec![Stmt {
            kind: StmtKind::Return(Some(expand_expr(expr, base_dir, context, stack)?)),
            pos,
        }]),
        other => Ok(vec![Stmt { kind: other, pos }]),
    }
}

fn expand_expr(
    expr: Expr,
    base_dir: &Path,
    context: &mut Context,
    stack: &mut Vec<PathBuf>,
) -> Result<Expr, Diagnostic> {
    let pos = expr.pos;
    let kind = match expr.kind {
        ExprKind::Interp(parts) => ExprKind::Interp(
            parts
                .into_iter()
                .map(|part| match part {
                    InterpPart::Text(text) => Ok(InterpPart::Text(text)),
                    InterpPart::Expr(expr) => Ok(InterpPart::Expr(expand_expr(
                        expr, base_dir, context, stack,
                    )?)),
                })
                .collect::<Result<Vec<_>, Diagnostic>>()?,
        ),
        ExprKind::List(items) => ExprKind::List(
            items
                .into_iter()
                .map(|item| expand_expr(item, base_dir, context, stack))
                .collect::<Result<Vec<_>, _>>()?,
        ),
        ExprKind::Map(entries) => ExprKind::Map(
            entries
                .into_iter()
                .map(|(key, value)| Ok((key, expand_expr(value, base_dir, context, stack)?)))
                .collect::<Result<Vec<_>, Diagnostic>>()?,
        ),
        ExprKind::Lambda { params, body } => ExprKind::Lambda {
            params,
            body: expand_stmts(body, base_dir, context, stack)?,
        },
        ExprKind::Call { callee, args } => ExprKind::Call {
            callee: Box::new(expand_expr(*callee, base_dir, context, stack)?),
            args: args
                .into_iter()
                .map(|arg| expand_expr(arg, base_dir, context, stack))
                .collect::<Result<Vec<_>, _>>()?,
        },
        ExprKind::Index { obj, index } => ExprKind::Index {
            obj: Box::new(expand_expr(*obj, base_dir, context, stack)?),
            index: Box::new(expand_expr(*index, base_dir, context, stack)?),
        },
        ExprKind::OptionalIndex { obj, index } => ExprKind::OptionalIndex {
            obj: Box::new(expand_expr(*obj, base_dir, context, stack)?),
            index: Box::new(expand_expr(*index, base_dir, context, stack)?),
        },
        ExprKind::Field { obj, name } => ExprKind::Field {
            obj: Box::new(expand_expr(*obj, base_dir, context, stack)?),
            name,
        },
        ExprKind::OptionalField { obj, name } => ExprKind::OptionalField {
            obj: Box::new(expand_expr(*obj, base_dir, context, stack)?),
            name,
        },
        ExprKind::Unary { op, expr } => ExprKind::Unary {
            op,
            expr: Box::new(expand_expr(*expr, base_dir, context, stack)?),
        },
        ExprKind::Binary { op, lhs, rhs } => ExprKind::Binary {
            op,
            lhs: Box::new(expand_expr(*lhs, base_dir, context, stack)?),
            rhs: Box::new(expand_expr(*rhs, base_dir, context, stack)?),
        },
        ExprKind::When {
            branches,
            otherwise,
        } => ExprKind::When {
            branches: branches
                .into_iter()
                .map(|branch| {
                    Ok(WhenBranch {
                        cond: expand_expr(branch.cond, base_dir, context, stack)?,
                        body: expand_stmts(branch.body, base_dir, context, stack)?,
                    })
                })
                .collect::<Result<Vec<_>, Diagnostic>>()?,
            otherwise: match otherwise {
                Some(body) => Some(expand_stmts(body, base_dir, context, stack)?),
                None => None,
            },
        },
        ExprKind::Match {
            subject,
            cases,
            otherwise,
        } => ExprKind::Match {
            subject: Box::new(expand_expr(*subject, base_dir, context, stack)?),
            cases: cases
                .into_iter()
                .map(|case| {
                    Ok(MatchCase {
                        pattern: case.pattern,
                        guard: match case.guard {
                            Some(guard) => Some(expand_expr(guard, base_dir, context, stack)?),
                            None => None,
                        },
                        body: expand_stmts(case.body, base_dir, context, stack)?,
                    })
                })
                .collect::<Result<Vec<_>, Diagnostic>>()?,
            otherwise: match otherwise {
                Some(body) => Some(expand_stmts(body, base_dir, context, stack)?),
                None => None,
            },
        },
        other => other,
    };
    Ok(Expr { kind, pos })
}

/// Resolve a module path using the same rules as the runtime loader.
/// True when `path` looks like a built-in namespace rather than a file.
fn is_native_module_name(path: &str) -> bool {
    let mut chars = path.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

pub fn resolve_module(spec: &str, base_dir: &Path) -> Option<PathBuf> {
    let raw = PathBuf::from(spec);
    let mut candidates: Vec<PathBuf> = Vec::new();
    let has_extension = raw
        .extension()
        .map(|ext| ext.eq_ignore_ascii_case("sen"))
        .unwrap_or(false);

    let push_candidates = |candidates: &mut Vec<PathBuf>, root: PathBuf| {
        candidates.push(root.clone());
        if !has_extension {
            let mut with_ext = root.clone();
            with_ext.set_extension("sen");
            candidates.push(with_ext);
        }
        candidates.push(root.join("index.sen"));
        if root.is_dir() {
            // Packages may declare their entry point in senion.json, or simply
            // use main.sen as created by `sen init`.
            if let Ok(text) = std::fs::read_to_string(root.join("senion.json")) {
                if let Ok(crate::value::Value::Map(map)) = crate::json::decode(&text) {
                    if let Some(crate::value::Value::Text(entry)) = map.borrow().get("entry") {
                        candidates.push(root.join(entry.as_ref()));
                    }
                }
            }
            candidates.push(root.join("main.sen"));
        }
    };

    if raw.is_absolute() {
        push_candidates(&mut candidates, raw);
    } else if spec.starts_with("./") || spec.starts_with("../") {
        push_candidates(&mut candidates, base_dir.join(&raw));
    } else {
        // A relative path is tried first, then package directories.
        push_candidates(&mut candidates, base_dir.join(&raw));
        let mut current = Some(base_dir);
        while let Some(directory) = current {
            let modules = directory.join("sen_modules");
            if modules.is_dir() {
                push_candidates(&mut candidates, modules.join(&raw));
            }
            current = directory.parent();
        }
        if let Some(paths) = std::env::var_os("SENION_PATH") {
            for directory in std::env::split_paths(&paths) {
                push_candidates(&mut candidates, directory.join(&raw));
            }
        }
    }

    candidates.into_iter().find(|candidate| candidate.is_file())
}
