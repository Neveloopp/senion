use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use senion::bytecode;
use senion::compiler;
use senion::diag::SourceMap;
use senion::lexer::Lexer;
use senion::loader;
use senion::parser;
use senion::pkg;
use senion::vm::Vm;
use senion::VERSION;

const HELP: &str = r#"Senion — small language, big leverage.

Usage:
  sen run <file.sen> [args...]     Run a source file
  sen build <file.sen> [-o out]    Compile to bytecode (.senc)
  sen exec <file.senc> [args...]   Run a compiled artifact
  sen check <file.sen|dir|->       Parse and compile without running
  sen test [path...]               Run *.test.sen files
  sen repl                         Interactive session

Projects and GitHub packages:
  sen new <name>                   Create a new project
  sen init [name]                  Add senion.json to this directory
  sen add <owner/repo[@ref]>       Install and record a GitHub package
  sen install [--force]            Install recorded dependencies
  sen remove <name>                Remove a dependency
  sen list                         List dependencies
  sen search <query>               Search GitHub for packages

Utilities:
  sen doctor                       Check the installation
  sen version                      Print version information
  sen help                         Show this help
"#;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        print!("{HELP}");
        return ExitCode::SUCCESS;
    }
    let command = args[0].as_str();
    let rest = &args[1..];
    let result = match command {
        "run" | "r" => cmd_run(rest),
        "build" | "b" => cmd_build(rest),
        "exec" | "x" => cmd_exec(rest),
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
        "doctor" => cmd_doctor(rest),
        "version" | "-v" | "--version" => {
            println!("sen {VERSION}");
            println!("bytecode format {}", bytecode::FORMAT_VERSION);
            Ok(0)
        }
        "help" | "-h" | "--help" => {
            print!("{HELP}");
            Ok(0)
        }
        other => {
            eprintln!("error: unknown command `{other}`\n");
            print!("{HELP}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(code) => ExitCode::from(code.clamp(0, 255) as u8),
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn usage(message: &str) -> Result<i32, String> {
    Err(format!("error: {message}\n\nRun `sen help` for usage."))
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
            eprint!("{}", error.render());
            return Ok(1);
        }
    };
    let image = match compiler::compile_program(&loaded.program, loaded.sources.clone(), false) {
        Ok(image) => image,
        Err(diagnostic) => {
            eprint!("{}", loaded.sources.render(&diagnostic));
            return Ok(1);
        }
    };
    let mut vm = Vm::new();
    vm.args = program_args;
    vm.program_path = Some(path.display().to_string());
    match vm.run_image_with_main(image) {
        Ok(_) => Ok(0),
        Err(error) => {
            eprint!("{}", error.render(&vm.sources));
            Ok(1)
        }
    }
}

fn cmd_build(args: &[String]) -> Result<i32, String> {
    let mut input: Option<&String> = None;
    let mut output: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => {
                i += 1;
                let Some(path) = args.get(i) else {
                    return usage("sen build -o needs a path");
                };
                output = Some(PathBuf::from(path));
            }
            other if other.starts_with('-') => {
                return usage(&format!("unknown build option `{other}`"));
            }
            _ => {
                if input.is_some() {
                    return usage("sen build accepts only one source file");
                }
                input = Some(&args[i]);
            }
        }
        i += 1;
    }
    let Some(input) = source_path(input) else {
        return usage("no Senion entry found; pass a .sen file or run inside a project");
    };
    let loaded = match loader::load_program(&input) {
        Ok(loaded) => loaded,
        Err(error) => {
            eprint!("{}", error.render());
            return Ok(1);
        }
    };
    let image = match compiler::compile_program(&loaded.program, loaded.sources.clone(), false) {
        Ok(image) => image,
        Err(diagnostic) => {
            eprint!("{}", loaded.sources.render(&diagnostic));
            return Ok(1);
        }
    };
    let output = output.unwrap_or_else(|| input.with_extension("senc"));
    let bytes = bytecode::encode(&image);
    std::fs::write(&output, &bytes)
        .map_err(|error| format!("error: could not write {}: {error}", output.display()))?;
    println!(
        "built {} ({} instructions, {} bytes)",
        output.display(),
        image
            .protos
            .iter()
            .map(|proto| proto.code.len())
            .sum::<usize>(),
        bytes.len()
    );
    Ok(0)
}

fn cmd_exec(args: &[String]) -> Result<i32, String> {
    let mut rest = args;
    if rest.first().map(|arg| arg == "--").unwrap_or(false) {
        rest = &rest[1..];
    }
    let Some(path) = rest.first() else {
        return usage("sen exec needs a .senc file");
    };
    let bytes = std::fs::read(path)
        .map_err(|error| format!("error: could not read {path}: {error}"))?;
    let image = bytecode::decode(&bytes).map_err(|error| format!("error: {error}"))?;
    let mut vm = Vm::new();
    vm.args = rest[1..].to_vec();
    vm.program_path = Some(path.clone());
    match vm.run_image_with_main(image) {
        Ok(_) => Ok(0),
        Err(error) => {
            eprint!("{}", error.render(&vm.sources));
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
                        eprint!("{}", error.render());
                        failed += 1;
                        continue;
                    }
                };
                match compiler::compile_program(
                    &loaded.program,
                    loaded.sources.clone(),
                    false,
                ) {
                    Ok(_) => println!("ok {}", file.display()),
                    Err(diagnostic) => {
                        eprint!("{}", loaded.sources.render(&diagnostic));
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
                eprint!("{}", error.render());
                return Ok(1);
            }
        };
        match compiler::compile_program(&loaded.program, loaded.sources.clone(), false) {
            Ok(_) => {
                println!("ok <stdin>");
                Ok(0)
            }
            Err(diagnostic) => {
                eprint!("{}", loaded.sources.render(&diagnostic));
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
                eprint!("{}", error.render());
                return Ok(1);
            }
        };
        match compiler::compile_program(&loaded.program, loaded.sources.clone(), false) {
            Ok(_) => {
                println!("ok {}", path.display());
                Ok(0)
            }
            Err(diagnostic) => {
                eprint!("{}", loaded.sources.render(&diagnostic));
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
                eprint!("{}", error.render());
                failed += 1;
                runtime_errors += 1;
                continue;
            }
        };
        let image = match compiler::compile_program(&loaded.program, loaded.sources.clone(), false) {
            Ok(image) => image,
            Err(diagnostic) => {
                eprint!("{}", loaded.sources.render(&diagnostic));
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
                eprint!("{}", error.render(&vm.sources));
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
                    let names: Vec<&String> = root.vars.keys().collect();
                    println!("{}", names.iter().map(|name| name.as_str()).collect::<Vec<_>>().join(", "));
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
                eprint!("{}", sources.render(&diagnostic));
                buffer.clear();
                continuation = false;
                continue;
            }
        };
        let image = match compiler::compile_program(&program, sources.clone(), true) {
            Ok(image) => image,
            Err(diagnostic) => {
                eprint!("{}", sources.render(&diagnostic));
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
            Err(error) => eprint!("{}", error.render(&vm.sources)),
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
    if path.exists() && path.read_dir().map(|mut dir| dir.next().is_some()).unwrap_or(false) {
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
    let Some(spec) = args.first() else {
        return usage("sen add needs a package, for example: sen add owner/repo");
    };
    if args.len() > 1 {
        return usage("sen add accepts one package at a time");
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let package = pkg::add(&cwd, spec)?;
    println!(
        "Added {} ({}). Use: use \"{}\"",
        package.name, package.repo, package.name
    );
    Ok(0)
}

fn cmd_install(args: &[String]) -> Result<i32, String> {
    let force = args.iter().any(|arg| arg == "--force");
    if args.iter().any(|arg| !matches!(arg.as_str(), "--force" | "-f")) {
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
    println!("  bytecode format  {}", bytecode::FORMAT_VERSION);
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
    println!("  curl             {}", tool_version("curl", &["--version"]));
    #[cfg(windows)]
    println!("  shell            {}", tool_version("cmd", &["/C", "ver"]));
    #[cfg(not(windows))]
    println!("  shell            {}", tool_version("sh", &["-c", "echo shell ok"]));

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
        let loaded = loader::load_source("<doctor>", "1 + 1", &cwd).map_err(|e| e.render())?;
        let image = compiler::compile_program(&loaded.program, loaded.sources, true)
            .map_err(|e| e.message)?;
        let mut vm = Vm::new();
        let value = vm
            .run_image(image)
            .map_err(|e| e.render(&vm.sources))?;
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
    if which("git").is_none() {
        println!("\nNote: install git to use GitHub packages (sen add / sen install).");
    }
    if which("curl").is_none() {
        println!("\nNote: install curl to use http.* and web search.");
    }
    Ok(0)
}
