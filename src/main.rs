use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use senion::compiler;
use senion::diag::SourceMap;
use senion::lexer::Lexer;
use senion::loader;
use senion::parser;
use senion::pkg;
use senion::release;
use senion::syntax;
use senion::vm::Vm;

// musl's general-purpose allocator dominates allocation-heavy Senion programs.
// mimalloc keeps the static release close to the glibc build without changing
// any VM semantics.
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;
use senion::VERSION;

const HELP: &str = r#"Senion — small language, big leverage.

Usage:
  sen <file.sen> [args...]         Run a source file
  sen run <file.sen> [args...]     Run a source file
  sen -e '<código>' [args...]      Run inline code
  sen - [args...]                  Run source read from stdin
  sen check <file.sen|dir|->       Parse and compile without running
  sen test [path...]               Run *.test.sen files
  sen repl                         Interactive session (default)

Projects and GitHub packages:
  sen new <name>                   Create a new project
  sen init [name]                  Add senion.json to this directory
  sen add <owner/repo[@ref]> [--update]
                                   Install and record a GitHub package
  sen install [--force]            Install recorded dependencies
  sen remove <name>                Remove a dependency
  sen list                         List dependencies
  sen search <query>               Search GitHub for packages

Utilities:
  sen syntax install [nano|vim|all]
                                   Install syntax highlighting for nano/Vim
  sen syntax status                Show syntax highlighting status
  sen doctor                       Check the installation
  sen upgrade                      Install the latest release
  sen verify-release <SHA256SUMS> [firma]
                                   Verify a release checksum signature
  sen uninstall                    Remove the binary and PATH entry
  sen version                      Print version information
  sen help                         Show this help
"#;

const PROFILE_BEGIN: &str = "# >>> senion >>>";
const PROFILE_END: &str = "# <<< senion <<<";

fn main() -> ExitCode {
    // Deeply nested values and diagnostics can use a lot of native stack. A
    // dedicated thread with a large stack keeps hostile input from killing the
    // process before the parser/JSON depth limits report a normal error.
    match std::thread::Builder::new()
        .name("senion".into())
        .stack_size(64 * 1024 * 1024)
        .spawn(run_cli)
    {
        Ok(handle) => match handle.join() {
            Ok(code) => code,
            Err(_) => ExitCode::from(70),
        },
        Err(_) => run_cli(),
    }
}

fn run_cli() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        return match cmd_repl(&[]) {
            Ok(code) => ExitCode::from(code.clamp(0, 255) as u8),
            Err(message) => {
                eprintln!("{message}");
                ExitCode::FAILURE
            }
        };
    }
    let command = args[0].as_str();
    let rest = &args[1..];
    let result = match command {
        "run" | "r" => cmd_run(rest),
        "-e" => cmd_eval(rest),
        "-" => cmd_stdin(rest),
        "check" | "c" => cmd_check(rest),
        "test" | "t" => cmd_test(rest),
        "repl" => cmd_repl(rest),
        "new" => cmd_new(rest),
        "init" => cmd_init(rest),
        "add" => cmd_add(rest),
        "install" | "i" => cmd_install(rest),
        "remove" | "rm" => cmd_remove(rest),
        "list" | "deps" => cmd_list(rest),
        "search" => cmd_search(rest),
        "syntax" => cmd_syntax(rest),
        "doctor" => cmd_doctor(rest),
        "upgrade" => cmd_upgrade(rest),
        "verify-release" => cmd_verify_release(rest),
        "uninstall" => cmd_uninstall(rest),
        "version" | "-v" | "--version" => {
            println!("sen {VERSION}");
            Ok(0)
        }
        "help" | "-h" | "--help" => {
            print!("{HELP}");
            Ok(0)
        }
        other if is_script_path(other) => cmd_run(&args),
        other => {
            eprintln!("error: unknown command `{other}`\n");
            print!("{HELP}");
            return ExitCode::from(2);
        }
    };
    let exit = match result {
        Ok(code) => ExitCode::from(code.clamp(0, 255) as u8),
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    };
    if std::env::var_os("SENION_MEMORY_REPORT").is_some() {
        report_peak_memory();
    }
    exit
}

/// Print the process high-water mark when `SENION_MEMORY_REPORT` is set.
/// Reading it from inside the process avoids inheriting the launcher's pages
/// (a real problem with `posix_spawn` and `wait4` on Linux).
fn report_peak_memory() {
    #[cfg(target_os = "linux")]
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("VmHWM:") {
                eprintln!("peak-rss:{}", rest.trim());
                return;
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    eprintln!("peak-rss: unavailable on this platform");
}

fn usage(message: &str) -> Result<i32, String> {
    Err(format!("error: {message}\n\nRun `sen help` for usage."))
}

/// `sen file.sen` and shebang execution pass a filesystem path as the first
/// argument. Everything else is a subcommand.
fn is_script_path(path: &str) -> bool {
    let candidate = Path::new(path);
    candidate.is_file() && (path.ends_with(".sen") || path.contains('/') || path.contains('\\'))
}

/// Find the entry point of a project directory: `senion.json` first, then
/// `main.sen`. This makes `sen run` work with no arguments inside a project.
fn project_entry(dir: &Path) -> Option<PathBuf> {
    if let Ok(Some(manifest)) = pkg::Manifest::load(dir) {
        let entry = dir.join(manifest.entry());
        if entry.is_file() {
            return Some(entry);
        }
    }
    let main = dir.join("main.sen");
    if main.is_file() {
        Some(main)
    } else {
        None
    }
}

/// Resolve a CLI source argument. A directory means "use its project entry";
/// no argument means "use the current project".
fn source_path(arg: Option<&String>) -> Option<PathBuf> {
    match arg {
        Some(value) => {
            let path = PathBuf::from(value);
            if path.is_dir() {
                project_entry(&path)
            } else {
                Some(path)
            }
        }
        None => project_entry(Path::new(".")),
    }
}

fn cmd_run(args: &[String]) -> Result<i32, String> {
    let mut rest = args;
    if rest.first().map(|arg| arg == "--").unwrap_or(false) {
        rest = &rest[1..];
    }
    let Some(path) = source_path(rest.first()) else {
        return usage("no Senion entry found; pass a .sen file or run inside a project");
    };
    let program_args: Vec<String> = if rest.is_empty() {
        Vec::new()
    } else {
        rest[1..].to_vec()
    };
    let loaded = match loader::load_program(&path) {
        Ok(loaded) => loaded,
        Err(error) => {
            eprint!("{}", error.render_colored());
            return Ok(1);
        }
    };
    run_loaded(loaded, Some(path.display().to_string()), program_args)
}

fn cmd_eval(args: &[String]) -> Result<i32, String> {
    let Some(code) = args.first() else {
        return usage("sen -e needs a code argument");
    };
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let loaded = match loader::load_source("<eval>", code, &cwd) {
        Ok(loaded) => loaded,
        Err(error) => {
            eprint!("{}", error.render_colored());
            return Ok(1);
        }
    };
    run_loaded(loaded, Some("<eval>".into()), args[1..].to_vec())
}

fn cmd_stdin(args: &[String]) -> Result<i32, String> {
    let mut text = String::new();
    io::stdin()
        .read_to_string(&mut text)
        .map_err(|error| format!("error: could not read stdin: {error}"))?;
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let loaded = match loader::load_source("<stdin>", &text, &cwd) {
        Ok(loaded) => loaded,
        Err(error) => {
            eprint!("{}", error.render_colored());
            return Ok(1);
        }
    };
    run_loaded(loaded, Some("<stdin>".into()), args.to_vec())
}

/// Compile an already loaded source and run it. Compilation stays in memory:
/// Senion never writes bytecode or cache files.
fn run_loaded(
    loaded: loader::Loaded,
    program_path: Option<String>,
    program_args: Vec<String>,
) -> Result<i32, String> {
    let image = match compiler::compile_program(&loaded.program, loaded.sources.clone(), false) {
        Ok(image) => image,
        Err(diagnostic) => {
            eprint!("{}", loaded.sources.render_colored(&diagnostic));
            return Ok(1);
        }
    };
    let mut vm = Vm::new();
    vm.args = program_args;
    vm.program_path = program_path;
    match vm.run_image_with_main(image) {
        Ok(_) => Ok(0),
        Err(error) => {
            eprint!("{}", error.render_colored(&vm.sources));
            Ok(1)
        }
    }
}

fn cmd_check(args: &[String]) -> Result<i32, String> {
    // A directory without a project entry is treated as a source tree: check
    // every `.sen` file so `sen check examples` works out of the box.
    if let Some(raw) = args.first() {
        let path = PathBuf::from(raw);
        if path.is_dir() && project_entry(&path).is_none() {
            let mut files = Vec::new();
            collect_sources(&path, &mut files);
            files.sort();
            files.dedup();
            if files.is_empty() {
                return usage(&format!("no .sen files found in {}", path.display()));
            }
            let mut failed = 0usize;
            for file in &files {
                let loaded = match loader::load_program(file) {
                    Ok(loaded) => loaded,
                    Err(error) => {
                        eprint!("{}", error.render_colored());
                        failed += 1;
                        continue;
                    }
                };
                match compiler::compile_program(&loaded.program, loaded.sources.clone(), false) {
                    Ok(_) => println!("ok {}", file.display()),
                    Err(diagnostic) => {
                        eprint!("{}", loaded.sources.render_colored(&diagnostic));
                        failed += 1;
                    }
                }
            }
            return Ok(if failed == 0 { 0 } else { 1 });
        }
    }
    if args.first().map(|path| path == "-").unwrap_or(false) {
        let mut text = String::new();
        io::stdin()
            .read_to_string(&mut text)
            .map_err(|error| format!("error: could not read stdin: {error}"))?;
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let loaded = match loader::load_source("<stdin>", &text, &cwd) {
            Ok(loaded) => loaded,
            Err(error) => {
                eprint!("{}", error.render_colored());
                return Ok(1);
            }
        };
        match compiler::compile_program(&loaded.program, loaded.sources.clone(), false) {
            Ok(_) => {
                println!("ok <stdin>");
                Ok(0)
            }
            Err(diagnostic) => {
                eprint!("{}", loaded.sources.render_colored(&diagnostic));
                Ok(1)
            }
        }
    } else {
        let Some(path) = source_path(args.first()) else {
            return usage("no Senion entry found; pass a .sen file or use - for stdin");
        };
        let loaded = match loader::load_program(&path) {
            Ok(loaded) => loaded,
            Err(error) => {
                eprint!("{}", error.render_colored());
                return Ok(1);
            }
        };
        match compiler::compile_program(&loaded.program, loaded.sources.clone(), false) {
            Ok(_) => {
                println!("ok {}", path.display());
                Ok(0)
            }
            Err(diagnostic) => {
                eprint!("{}", loaded.sources.render_colored(&diagnostic));
                Ok(1)
            }
        }
    }
}

fn collect_tests(root: &Path, out: &mut Vec<PathBuf>) {
    if root.is_file() {
        out.push(root.to_path_buf());
        return;
    }
    let mut entries: Vec<_> = match std::fs::read_dir(root) {
        Ok(entries) => entries.filter_map(|entry| entry.ok()).collect(),
        Err(_) => return,
    };
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if matches!(name.as_str(), "sen_modules" | "target" | ".git" | "dist") {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            collect_tests(&path, out);
        } else if file_type.is_file() && name.ends_with(".test.sen") {
            out.push(path);
        }
    }
}

fn collect_sources(root: &Path, out: &mut Vec<PathBuf>) {
    if root.is_file() {
        out.push(root.to_path_buf());
        return;
    }
    let mut entries: Vec<_> = match std::fs::read_dir(root) {
        Ok(entries) => entries.filter_map(|entry| entry.ok()).collect(),
        Err(_) => return,
    };
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if matches!(name.as_str(), "sen_modules" | "target" | ".git" | "dist") {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            collect_sources(&path, out);
        } else if file_type.is_file() && name.ends_with(".sen") {
            out.push(path);
        }
    }
}

fn cmd_test(args: &[String]) -> Result<i32, String> {
    let mut roots: Vec<PathBuf> = if args.is_empty() {
        vec![PathBuf::from(".")]
    } else {
        args.iter().map(PathBuf::from).collect()
    };
    roots.sort();
    let mut files = Vec::new();
    for root in roots {
        if !root.exists() {
            eprintln!("error: {} does not exist", root.display());
            return Ok(1);
        }
        collect_tests(&root, &mut files);
    }
    files.sort();
    files.dedup();
    if files.is_empty() {
        eprintln!("error: no *.test.sen files found");
        return Ok(1);
    }

    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut runtime_errors = 0usize;
    for file in &files {
        println!("{}", file.display());
        let loaded = match loader::load_program(file) {
            Ok(loaded) => loaded,
            Err(error) => {
                eprint!("{}", error.render_colored());
                failed += 1;
                runtime_errors += 1;
                continue;
            }
        };
        let image = match compiler::compile_program(&loaded.program, loaded.sources.clone(), false)
        {
            Ok(image) => image,
            Err(diagnostic) => {
                eprint!("{}", loaded.sources.render_colored(&diagnostic));
                failed += 1;
                runtime_errors += 1;
                continue;
            }
        };
        let mut vm = Vm::new();
        vm.test_mode = true;
        vm.program_path = Some(file.display().to_string());
        match vm.run_image_with_main(image) {
            Ok(_) => {}
            Err(error) => {
                eprint!("{}", error.render_colored(&vm.sources));
                runtime_errors += 1;
            }
        }
        passed += vm.tests.passed;
        failed += vm.tests.failed;
    }
    println!();
    if failed == 0 && runtime_errors == 0 {
        println!("{passed} test(s) passed");
        Ok(0)
    } else {
        println!(
            "{passed} passed, {failed} failed{}",
            if runtime_errors > 0 {
                format!(", {runtime_errors} file(s) with runtime errors")
            } else {
                String::new()
            }
        );
        Ok(1)
    }
}

fn cmd_repl(args: &[String]) -> Result<i32, String> {
    if args.first().map(|arg| arg == "--help").unwrap_or(false) {
        println!("Enter Senion expressions, or use :help, :clear, :quit.");
        return Ok(0);
    }
    println!("Senion {VERSION} REPL. :help for help, :quit to exit.");
    let mut vm = Vm::new();
    let mut sources = SourceMap::default();
    let stdin = io::stdin();
    let mut lines = stdin.lock().lines();
    let mut buffer = String::new();
    let mut snippet = 0u16;
    let mut continuation = false;
    loop {
        print!("{}", if continuation { "... " } else { "sen> " });
        let _ = io::stdout().flush();
        let Some(line) = lines.next() else {
            println!();
            break;
        };
        let line = line.map_err(|error| format!("error: could not read input: {error}"))?;
        let trimmed = line.trim();
        if buffer.is_empty() {
            match trimmed {
                "" => continue,
                ":quit" | ":q" | ":exit" => break,
                ":help" | ":h" => {
                    println!(
                        ":help            show this help\n:clear           clear the current input\n:vars            list global names\n:quit            exit the REPL"
                    );
                    continue;
                }
                ":clear" => {
                    buffer.clear();
                    continuation = false;
                    continue;
                }
                ":vars" => {
                    let root = vm.root.borrow();
                    let mut names: Vec<&str> = root.vars.keys().map(|name| name.as_ref()).collect();
                    names.sort_unstable();
                    println!("{}", names.join(", "));
                    continue;
                }
                _ => {}
            }
        }
        buffer.push_str(&line);
        buffer.push('\n');
        snippet = snippet.wrapping_add(1);
        let file = sources.add(format!("<repl:{snippet}>"), buffer.clone());
        let parsed = Lexer::new(&buffer, file, 1)
            .tokenize()
            .and_then(|tokens| parser::parse(tokens, file));
        let program = match parsed {
            Ok(program) => program,
            Err(diagnostic) if diagnostic.incomplete => {
                continuation = true;
                continue;
            }
            Err(diagnostic) => {
                eprint!("{}", sources.render_colored(&diagnostic));
                buffer.clear();
                continuation = false;
                continue;
            }
        };
        let image = match compiler::compile_program(&program, sources.clone(), true) {
            Ok(image) => image,
            Err(diagnostic) => {
                eprint!("{}", sources.render_colored(&diagnostic));
                buffer.clear();
                continuation = false;
                continue;
            }
        };
        match vm.run_image(image) {
            Ok(value) => {
                if !value.is_nil() {
                    println!("{}", value.inspect());
                }
            }
            Err(error) => eprint!("{}", error.render_colored(&vm.sources)),
        }
        buffer.clear();
        continuation = false;
    }
    Ok(0)
}

fn cmd_new(args: &[String]) -> Result<i32, String> {
    let Some(name) = args.first() else {
        return usage("sen new needs a project name");
    };
    let path = PathBuf::from(name);
    let project_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| name.clone());
    if path.exists()
        && path
            .read_dir()
            .map(|mut dir| dir.next().is_some())
            .unwrap_or(false)
    {
        return Err(format!(
            "error: {} already exists and is not empty",
            path.display()
        ));
    }
    let created = pkg::init(&path, Some(&project_name))?;
    println!("Created {} in {}", project_name, created.display());
    println!("\nNext steps:");
    println!("  cd {}", created.display());
    println!("  sen run main.sen");
    println!("  sen test");
    Ok(0)
}

fn cmd_init(args: &[String]) -> Result<i32, String> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let name = args.first().map(|name| name.as_str());
    let created = pkg::init(&cwd, name)?;
    println!("Initialized Senion project in {}", created.display());
    Ok(0)
}

fn cmd_add(args: &[String]) -> Result<i32, String> {
    let update = args
        .iter()
        .any(|arg| matches!(arg.as_str(), "--update" | "-u"));
    let specs: Vec<&String> = args
        .iter()
        .filter(|arg| !matches!(arg.as_str(), "--update" | "-u"))
        .collect();
    let Some(spec) = specs.first() else {
        return usage("sen add needs a package, for example: sen add owner/repo");
    };
    if specs.len() > 1 {
        return usage("sen add accepts one package at a time");
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let package = pkg::add(&cwd, spec, update)?;
    println!(
        "Added {} ({}). Use: use \"{}\"",
        package.name, package.repo, package.name
    );
    Ok(0)
}

fn cmd_install(args: &[String]) -> Result<i32, String> {
    let force = args.iter().any(|arg| arg == "--force");
    if args
        .iter()
        .any(|arg| !matches!(arg.as_str(), "--force" | "-f"))
    {
        return usage("usage: sen install [--force]");
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let failures = pkg::install(&cwd, force)?;
    if failures == 0 {
        println!("Dependencies installed.");
        Ok(0)
    } else {
        eprintln!("{failures} dependency(ies) failed to install.");
        Ok(1)
    }
}

fn cmd_remove(args: &[String]) -> Result<i32, String> {
    let Some(name) = args.first() else {
        return usage("sen remove needs a dependency name");
    };
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    pkg::remove(&cwd, name)?;
    Ok(0)
}

fn cmd_list(args: &[String]) -> Result<i32, String> {
    if !args.is_empty() {
        return usage("usage: sen list");
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    pkg::list(&cwd)?;
    Ok(0)
}

fn cmd_search(args: &[String]) -> Result<i32, String> {
    let query = args.join(" ");
    if query.trim().is_empty() {
        return usage("sen search needs a query");
    }
    pkg::search(&query)?;
    Ok(0)
}

fn syntax_home() -> Result<PathBuf, String> {
    syntax::home_dir().ok_or_else(|| "error: HOME (or USERPROFILE) is not set".to_string())
}

fn syntax_targets(args: &[String], command: &str) -> Result<(bool, bool), String> {
    let mut nano = false;
    let mut vim = false;
    let mut explicit = false;
    for arg in args {
        match arg.as_str() {
            "nano" | "--nano" => {
                nano = true;
                explicit = true;
            }
            "vim" | "nvim" | "--vim" | "--nvim" => {
                vim = true;
                explicit = true;
            }
            "all" | "--all" => {
                nano = true;
                vim = true;
                explicit = true;
            }
            other => {
                return Err(format!(
                    "error: unknown syntax target `{other}`\n\nUsage: sen syntax {command} [nano|vim|all]"
                ))
            }
        }
    }
    if !explicit {
        nano = true;
        vim = true;
    }
    Ok((nano, vim))
}

fn cmd_syntax(args: &[String]) -> Result<i32, String> {
    let Some(command) = args.first().map(String::as_str) else {
        return cmd_syntax(&["status".to_string()]);
    };
    let rest = &args[1..];
    match command {
        "status" => {
            if !rest.is_empty() {
                return usage("usage: sen syntax status");
            }
            let home = syntax_home()?;
            let status = syntax::status(&home);
            println!("syntax highlighting");
            println!(
                "  nano             {}",
                if status.nano() {
                    "installed"
                } else {
                    "not installed"
                }
            );
            println!(
                "  vim / neovim     {}",
                if status.vim() {
                    "installed"
                } else {
                    "not installed"
                }
            );
            if !status.nano() || !status.vim() {
                println!("\nRun `sen syntax install` to install the missing files.");
            }
            Ok(0)
        }
        "install" => {
            let (nano, vim) = syntax_targets(rest, "install")?;
            let home = syntax_home()?;
            let report = syntax::install(&home, nano, vim)?;
            if let Some(path) = report.nano_asset {
                println!("Installed nano syntax: {}", path.display());
            }
            if let Some(path) = report.nano_rc {
                println!("Updated nanorc: {}", path.display());
            }
            if let Some(path) = report.vim_syntax {
                println!("Installed Vim syntax: {}", path.display());
            }
            if let Some(path) = report.vim_ftdetect {
                println!("Installed Vim filetype detection: {}", path.display());
            }
            if nano && which("nano").is_none() {
                println!("Note: nano was not found on PATH; the files are ready if you install it later.");
            }
            if vim && which("vim").is_none() && which("nvim").is_none() {
                println!("Note: vim/nvim was not found on PATH; the files are ready if you install it later.");
            }
            println!("\nOpen a new nano or Vim session on a .sen file to see the highlighting.");
            Ok(0)
        }
        "show" | "print" => {
            if rest.len() != 1 {
                return usage("usage: sen syntax show <nano|vim|vim-ftdetect>");
            }
            match rest[0].as_str() {
                "nano" | "nanorc" => print!("{}", syntax::NANO),
                "vim" | "vim-syntax" => print!("{}", syntax::VIM_SYNTAX),
                "vim-ftdetect" | "ftdetect" => print!("{}", syntax::VIM_FTDETECT),
                other => return usage(&format!("unknown syntax file `{other}`")),
            }
            Ok(0)
        }
        "uninstall" | "remove" => {
            if !rest.is_empty() {
                return usage("usage: sen syntax uninstall");
            }
            let home = syntax_home()?;
            let report = syntax::uninstall(&home)?;
            if report.removed.is_empty() {
                println!("Nothing to remove.");
            } else {
                for path in report.removed {
                    println!("Removed {}", path.display());
                }
            }
            Ok(0)
        }
        other => usage(&format!(
            "unknown syntax command `{other}` (use install, status, show or uninstall)"
        )),
    }
}

fn which(program: &str) -> Option<String> {
    let path = std::env::var_os("PATH")?;
    for directory in std::env::split_paths(&path) {
        let candidate = directory.join(program);
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().into_owned());
        }
        #[cfg(windows)]
        for extension in ["exe", "cmd", "bat"] {
            let candidate = directory.join(format!("{program}.{extension}"));
            if candidate.is_file() {
                return Some(candidate.to_string_lossy().into_owned());
            }
        }
    }
    None
}

fn tool_version(program: &str, args: &[&str]) -> String {
    let Some(path) = which(program) else {
        return "not found".into();
    };
    match Command::new(&path).args(args).output() {
        Ok(output) if output.status.success() => {
            let text = String::from_utf8_lossy(&output.stdout);
            text.lines().next().unwrap_or("").trim().to_string()
        }
        _ => format!("found at {path}"),
    }
}

fn cmd_doctor(args: &[String]) -> Result<i32, String> {
    if !args.is_empty() {
        return usage("usage: sen doctor");
    }
    println!("Senion {VERSION}");
    println!(
        "  platform         {} / {} ({})",
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::env::consts::FAMILY
    );
    println!(
        "  executable       {}",
        std::env::current_exe()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|_| "<unknown>".into())
    );
    println!(
        "  working dir      {}",
        std::env::current_dir()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|_| "<unknown>".into())
    );
    println!("  git              {}", tool_version("git", &["--version"]));
    println!(
        "  curl             {}",
        tool_version("curl", &["--version"])
    );
    println!("  tls              rustls (native, no curl)");
    #[cfg(windows)]
    println!("  shell            {}", tool_version("cmd", &["/C", "ver"]));
    #[cfg(not(windows))]
    println!(
        "  shell            {}",
        tool_version("sh", &["-c", "echo shell ok"])
    );

    let temp = std::env::temp_dir().join(format!("senion-doctor-{}", std::process::id()));
    let temp_ok = std::fs::write(&temp, b"ok")
        .and_then(|_| std::fs::read(&temp))
        .map(|bytes| bytes == b"ok")
        .unwrap_or(false);
    let _ = std::fs::remove_file(&temp);
    println!(
        "  temp directory   {}",
        if temp_ok { "writable" } else { "not writable" }
    );

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let smoke = (|| -> Result<(), String> {
        let loaded =
            loader::load_source("<doctor>", "1 + 1", &cwd).map_err(|e| e.render_colored())?;
        let image = compiler::compile_program(&loaded.program, loaded.sources, true)
            .map_err(|e| e.message)?;
        let mut vm = Vm::new();
        let value = vm
            .run_image(image)
            .map_err(|e| e.render_colored(&vm.sources))?;
        if value.as_int() == Some(2) {
            Ok(())
        } else {
            Err("unexpected result".into())
        }
    })();
    match smoke {
        Ok(()) => println!("  runtime          ok"),
        Err(error) => {
            println!("  runtime          FAILED");
            eprintln!("{error}");
        }
    }
    if let Some(home) = syntax::home_dir() {
        let status = syntax::status(&home);
        println!(
            "  syntax nano      {}",
            if status.nano() {
                "installed"
            } else {
                "not installed"
            }
        );
        println!(
            "  syntax vim       {}",
            if status.vim() {
                "installed"
            } else {
                "not installed"
            }
        );
    } else {
        println!("  syntax           HOME is not set");
    }
    if which("git").is_none() {
        println!("\nNote: install git to use GitHub packages (sen add / sen install).");
    }
    if which("curl").is_none() {
        println!("\nNote: install curl to use http.*; `fetch` and `ws` work without it.");
    }
    Ok(0)
}
fn release_repo() -> Result<String, String> {
    let repo = std::env::var("SENION_REPO").unwrap_or_else(|_| "Neveloopp/senion".into());
    let valid = repo
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'));
    if !valid || !repo.contains('/') {
        return Err("error: SENION_REPO must look like owner/repository".into());
    }
    Ok(repo)
}

fn release_base() -> Result<String, String> {
    if let Ok(base) = std::env::var("SENION_BASE_URL") {
        if !base.is_empty() {
            return Ok(base.trim_end_matches('/').to_string());
        }
    }
    let repo = release_repo()?;
    Ok(format!(
        "https://github.com/{repo}/releases/latest/download"
    ))
}

fn download(url: &str, dest: &Path) -> Result<(), String> {
    let status = if which("curl").is_some() {
        Command::new("curl")
            .args([
                "-fsSL",
                "--retry",
                "3",
                "--connect-timeout",
                "15",
                url,
                "-o",
            ])
            .arg(dest)
            .status()
    } else if which("wget").is_some() {
        Command::new("wget")
            .args(["-q", url, "-O"])
            .arg(dest)
            .status()
    } else {
        return Err("error: curl or wget is required to download a release".into());
    };
    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("error: could not download {url} ({status})")),
        Err(error) => Err(format!("error: could not run the downloader: {error}")),
    }
}

fn read_limited(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let length = std::fs::metadata(path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?
        .len();
    if length > limit {
        return Err(format!("{} is unexpectedly large", path.display()));
    }
    std::fs::read(path).map_err(|error| format!("could not read {}: {error}", path.display()))
}

/// Download `install.sh`/`install.ps1` with the signed checksums and verify
/// both the signature and the script hash before it is executed.
fn verified_installer(base: &str, script: &str, dir: &Path) -> Result<PathBuf, String> {
    let script_path = dir.join(script);
    let sums_path = dir.join("SHA256SUMS");
    let signature_path = dir.join("SHA256SUMS.ed25519");
    download(&format!("{base}/{script}"), &script_path)?;
    download(&format!("{base}/SHA256SUMS"), &sums_path)?;
    download(&format!("{base}/SHA256SUMS.ed25519"), &signature_path)?;

    let checksums = read_limited(&sums_path, 1024 * 1024)?;
    let signature = read_limited(&signature_path, 4096)?;
    release::verify_signature(&checksums, &signature)?;
    let checksums = String::from_utf8_lossy(&checksums);
    release::verify_file(&checksums, script, &script_path)?;
    Ok(script_path)
}

fn cmd_verify_release(args: &[String]) -> Result<i32, String> {
    if args.is_empty() || args.len() > 2 {
        return usage("usage: sen verify-release <SHA256SUMS> [firma.ed25519]");
    }
    let sums_path = PathBuf::from(&args[0]);
    let signature_path = match args.get(1) {
        Some(path) => PathBuf::from(path),
        None => {
            let mut path = sums_path.clone().into_os_string();
            path.push(".ed25519");
            PathBuf::from(path)
        }
    };
    let checksums = read_limited(&sums_path, 1024 * 1024)?;
    let signature = read_limited(&signature_path, 4096)?;
    release::verify_signature(&checksums, &signature)?;
    println!("release signature: ok");
    Ok(0)
}

fn cmd_upgrade(args: &[String]) -> Result<i32, String> {
    if !args.is_empty() {
        return usage("usage: sen upgrade");
    }
    let base = release_base()?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("senion-upgrade-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir)
        .map_err(|error| format!("error: could not create {}: {error}", dir.display()))?;

    #[cfg(unix)]
    let result = (|| {
        let script = verified_installer(&base, "install.sh", &dir)?;
        match Command::new("sh")
            .arg(&script)
            .env("SENION_BASE_URL", &base)
            .env("SENION_VERIFIED_RELEASE", "1")
            .status()
        {
            Ok(status) if status.success() => Ok(0),
            Ok(status) => Err(format!("error: installer exited with {status}")),
            Err(error) => Err(format!("error: could not start the installer: {error}")),
        }
    })();
    #[cfg(windows)]
    let result = (|| {
        let script = verified_installer(&base, "install.ps1", &dir)?;
        match Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&script)
            .status()
        {
            Ok(status) if status.success() => Ok(0),
            Ok(status) => Err(format!("error: installer exited with {status}")),
            Err(error) => Err(format!("error: could not start the installer: {error}")),
        }
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn cmd_uninstall(args: &[String]) -> Result<i32, String> {
    if !args.is_empty() {
        return usage("usage: sen uninstall");
    }
    let executable = std::env::current_exe()
        .map_err(|error| format!("error: could not locate the sen binary: {error}"))?;
    if let Some(home) = syntax::home_dir() {
        if let Ok(report) = syntax::uninstall(&home) {
            for path in report.removed {
                println!("Removed {}", path.display());
            }
        }
    }
    #[cfg(unix)]
    {
        for profile in profile_files() {
            strip_profile_block(&profile);
        }
        match std::fs::remove_file(&executable) {
            Ok(()) => println!("Removed {}", executable.display()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                println!("{} was already removed", executable.display())
            }
            Err(error) => {
                return Err(format!(
                    "error: could not remove {}: {error}",
                    executable.display()
                ))
            }
        }
        println!("Open a new terminal to refresh PATH.");
        return Ok(0);
    }
    #[cfg(windows)]
    {
        let directory = executable
            .parent()
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        let script = format!(
            "$p=[Environment]::GetEnvironmentVariable('Path','User'); \
             if ($p) {{ $new=($p -split ';' | Where-Object {{ $_ -ne {} }}) -join ';'; \
             [Environment]::SetEnvironmentVariable('Path',$new,'User') }}",
            ps_quote(&directory)
        );
        let _ = Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .status();
        let _ = Command::new("cmd")
            .args([
                "/C",
                &format!(
                    "ping 127.0.0.1 -n 3 >NUL & del /F /Q \"{}\"",
                    executable.display()
                ),
            ])
            .spawn();
        println!("Removed {} from the user PATH.", directory);
        println!("The binary will be deleted when this process exits.");
        return Ok(0);
    }
    #[allow(unreachable_code)]
    Ok(0)
}

#[cfg(unix)]
fn profile_files() -> Vec<PathBuf> {
    let mut files = Vec::new();
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return files;
    };
    for name in [".bashrc", ".zshrc", ".profile"] {
        files.push(home.join(name));
    }
    files.push(home.join(".config/fish/config.fish"));
    files
}

#[cfg(unix)]
fn strip_profile_block(path: &Path) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    if !text.contains(PROFILE_BEGIN) {
        return;
    }
    let mut output = String::new();
    let mut inside = false;
    for line in text.lines() {
        if line.trim() == PROFILE_BEGIN {
            inside = true;
            continue;
        }
        if inside && line.trim() == PROFILE_END {
            inside = false;
            continue;
        }
        if !inside {
            output.push_str(line);
            output.push('\n');
        }
    }
    let _ = std::fs::write(path, output);
}

#[cfg(windows)]
fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}
