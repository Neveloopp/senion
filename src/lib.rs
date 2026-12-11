//! Senion — a pipeline-first scripting language.
//!
//! The implementation is split into a compiler front end (`lexer`, `parser`,
//! `ast`, `diag`), a bytecode back end (`bytecode`, `compiler`), a virtual
//! machine (`vm`, `value`, `builtins`) and the command line shell (`main`).

pub mod ast;
pub mod builtins;
pub mod bytecode;
pub mod compiler;
pub mod diag;
pub mod json;
pub mod lexer;
pub mod loader;
pub mod net;
pub mod parser;
pub mod pkg;
pub mod value;
pub mod vm;

/// Version reported by the CLI and the REPL.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
