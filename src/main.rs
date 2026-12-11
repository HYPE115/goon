mod ast;
mod builtins;
mod error;
mod hardware;
#[cfg(windows)]
mod image;
#[cfg(not(windows))]
#[path = "image_stub.rs"]
mod image;
mod interpreter;
mod lexer;
mod memory;
mod microphone;
mod native;
mod parser;
mod permissions;
mod resolver;
mod span;
mod token;
#[cfg(windows)]
mod ui;
#[cfg(not(windows))]
#[path = "ui_stub.rs"]
mod ui;
mod value;
#[cfg(windows)]
mod webview;
mod vm;
mod wrap;

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process;

use crate::ast::Stmt;
use crate::error::render_error;
use crate::interpreter::Interpreter;
use crate::lexer::Lexer;
use crate::parser::parse_source;
use crate::permissions::{Permissions, DEFAULT_RING, MAX_RING};
use crate::value::{format_value, Value};

fn main() {
    // CEF helper (renderer, GPU, ...) processes must be handled on the main
    // thread before GOON starts anything else.
    #[cfg(windows)]
    if let Some(code) = crate::webview::prepare_process() {
        process::exit(code);
    }
    // GOON programs are evaluated by a recursive tree-walking interpreter, and
    // the self-hosted interpreter nests that recursion once more. A generous
    // stack keeps deeply recursive GOON programs (for example the self-hosted
    // interpreter) far away from the platform default limit.
    let worker = std::thread::Builder::new()
        .name("goon".to_string())
        .stack_size(256 * 1024 * 1024)
        .spawn(run_cli)
        .expect("failed to start the GOON runtime thread");
    let code = worker.join().unwrap_or(1);
    process::exit(code);
}

fn run_cli() -> i32 {
    // Shuts CEF down when the CLI returns (on this same thread).
    #[cfg(windows)]
    let _webview_guard = crate::webview::shutdown_guard();
    let args: Vec<String> = env::args().skip(1).collect();

    // A wrapped executable carries its program at the end of the file. Every
    // argument is then passed to that program instead of the GOON CLI.
    if let Some(payload) = wrap::read_embedded() {
        return run_payload(&payload, args);
    }

    if args.is_empty() {
        return repl();
    }

    match args[0].as_str() {
        "version" | "--version" | "-V" => {
            println!("goon {}", env!("CARGO_PKG_VERSION"));
            0
        }
        "help" | "--help" | "-h" => {
            print_help();
            0
        }
        "run" => run_file(&args[1..]),
        "check" => check_file(&args[1..]),
        "tokens" => tokens_file(&args[1..]),
        "ast" => ast_file(&args[1..]),
        "update" | "self-update" => update_cmd(&args[1..]),
        "wrap" | "package" | "build" => wrap_cmd(&args[1..]),
        _ => run_file(&args),
    }
}

/// Options accepted before the program file.
struct RunOptions {
    ring: u8,
    allow: Vec<String>,
    deny: Vec<String>,
    max_memory: u64,
    file: Option<String>,
    program_args: Vec<String>,
    help: bool,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            ring: DEFAULT_RING,
            allow: Vec::new(),
            deny: Vec::new(),
            max_memory: memory::DEFAULT_LIMIT,
            file: None,
            program_args: Vec::new(),
            help: false,
        }
    }
}

fn parse_ring(value: &str) -> Result<u8, String> {
    let ring: u8 = value
        .parse()
        .map_err(|_| format!("invalid ring '{}'", value))?;
    if ring > MAX_RING {
        return Err(format!(
            "ring must be between 0 and {}, got {}",
            MAX_RING, ring
        ));
    }
    Ok(ring)
}

fn parse_run_args(args: &[String]) -> Result<RunOptions, String> {
    let mut options = RunOptions::default();
    let mut i = 0;
    while i < args.len() {
        if options.file.is_some() {
            options.program_args.extend_from_slice(&args[i..]);
            break;
        }
        let arg = args[i].as_str();
        match arg {
            "--" => {
                i += 1;
                if i < args.len() {
                    options.file = Some(args[i].clone());
                    options.program_args.extend_from_slice(&args[i + 1..]);
                }
                break;
            }
            "--help" | "-h" => {
                options.help = true;
                i += 1;
            }
            "--admin" | "--root" => {
                options.ring = 0;
                i += 1;
            }
            "--sandbox" => {
                options.ring = MAX_RING;
                i += 1;
            }
            "--ring" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| "--ring needs a value (0-3)".to_string())?;
                options.ring = parse_ring(value)?;
                i += 2;
            }
            "--allow" | "--grant" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| format!("{} needs a permission name", arg))?;
                options.allow.push(value.clone());
                i += 2;
            }
            "--deny" | "--revoke" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| format!("{} needs a permission name", arg))?;
                options.deny.push(value.clone());
                i += 2;
            }
            "--max-memory" | "--memory" => {
                let value = args.get(i + 1).ok_or_else(|| {
                    "--max-memory needs a size such as 2G, 512M or a number of bytes".to_string()
                })?;
                options.max_memory = memory::parse_size(value)?;
                i += 2;
            }
            _ if arg.starts_with("--max-memory=") => {
                options.max_memory = memory::parse_size(&arg["--max-memory=".len()..])?;
                i += 1;
            }
            _ if arg.starts_with("--ring=") => {
                options.ring = parse_ring(&arg["--ring=".len()..])?;
                i += 1;
            }
            _ if arg.starts_with("--allow=") || arg.starts_with("--grant=") => {
                let value = arg.split_once('=').map(|(_, value)| value).unwrap_or("");
                options.allow.push(value.to_string());
                i += 1;
            }
            _ if arg.starts_with("--deny=") || arg.starts_with("--revoke=") => {
                let value = arg.split_once('=').map(|(_, value)| value).unwrap_or("");
                options.deny.push(value.to_string());
                i += 1;
            }
            _ if arg.starts_with('-') && arg != "-" => {
                return Err(format!("unknown option '{}'", arg));
            }
            _ => {
                options.file = Some(arg.to_string());
                i += 1;
            }
        }
    }
    Ok(options)
}

fn apply_permissions(interpreter: &mut Interpreter, options: &RunOptions) -> Result<(), String> {
    let mut perms = Permissions::for_ring(options.ring);
    for name in &options.allow {
        let bits = permissions::bits_from_name(name).ok_or_else(|| {
            format!(
                "unknown permission '{}' (known: {})",
                name,
                permissions::known_permissions()
            )
        })?;
        perms.allow(bits);
    }
    for name in &options.deny {
        let bits = permissions::bits_from_name(name).ok_or_else(|| {
            format!(
                "unknown permission '{}' (known: {})",
                name,
                permissions::known_permissions()
            )
        })?;
        perms.revoke(bits);
    }
    interpreter.permissions = perms;
    Ok(())
}

/// Run a program embedded in a wrapped executable.
fn run_payload(payload: &wrap::Payload, program_args: Vec<String>) -> i32 {
    let mut interpreter = Interpreter::new(program_args);
    interpreter.script = Some(payload.name.clone());
    let mut perms = Permissions::for_ring(payload.ring);
    perms.allow(payload.allow);
    perms.revoke(payload.deny);
    interpreter.permissions = perms;

    match execute(&mut interpreter, &payload.source) {
        Ok(()) => 0,
        Err(error) => match error.kind {
            error::ErrorKind::Exit(code) => code,
            _ => {
                eprint!("{}", render_error(&error, &payload.name, &payload.source));
                1
            }
        },
    }
}

/// Options for `goon wrap`.
struct WrapOptions {
    file: Option<String>,
    output: Option<String>,
    format: String,
    ring: u8,
    allow: u32,
    deny: u32,
    gui: bool,
    help: bool,
}

impl Default for WrapOptions {
    fn default() -> Self {
        Self {
            file: None,
            output: None,
            format: "exe".to_string(),
            ring: DEFAULT_RING,
            allow: 0,
            deny: 0,
            gui: false,
            help: false,
        }
    }
}

fn parse_wrap_args(args: &[String]) -> Result<WrapOptions, String> {
    let mut options = WrapOptions::default();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--help" | "-h" => {
                options.help = true;
                i += 1;
            }
            "-o" | "--output" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| format!("{} needs a path", arg))?;
                options.output = Some(value.clone());
                i += 2;
            }
            "-f" | "--format" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| format!("{} needs exe, iso or zip", arg))?;
                options.format = value.to_ascii_lowercase();
                i += 2;
            }
            "--ring" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| "--ring needs a value (0-3)".to_string())?;
                options.ring = parse_ring(value)?;
                i += 2;
            }
            "--admin" | "--root" => {
                options.ring = 0;
                i += 1;
            }
            "--sandbox" => {
                options.ring = MAX_RING;
                i += 1;
            }
            "--allow" | "--grant" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| format!("{} needs a permission name", arg))?;
                options.allow |= parse_permission_list(value)?;
                i += 2;
            }
            "--deny" | "--revoke" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| format!("{} needs a permission name", arg))?;
                options.deny |= parse_permission_list(value)?;
                i += 2;
            }
            "--gui" | "--windows" => {
                options.gui = true;
                i += 1;
            }
            "--console" => {
                options.gui = false;
                i += 1;
            }
            _ if arg.starts_with("--format=") => {
                options.format = arg["--format=".len()..].to_ascii_lowercase();
                i += 1;
            }
            _ if arg.starts_with("--output=") => {
                options.output = Some(arg["--output=".len()..].to_string());
                i += 1;
            }
            _ if arg.starts_with("--ring=") => {
                options.ring = parse_ring(&arg["--ring=".len()..])?;
                i += 1;
            }
            _ if arg.starts_with('-') && arg != "-" => {
                return Err(format!("unknown option '{}'", arg));
            }
            _ => {
                if options.file.is_some() {
                    return Err(format!("unexpected argument '{}'", arg));
                }
                options.file = Some(arg.to_string());
                i += 1;
            }
        }
    }
    Ok(options)
}

fn parse_permission_list(value: &str) -> Result<u32, String> {
    permissions::bits_from_name(value).ok_or_else(|| {
        format!(
            "unknown permission '{}' (known: {})",
            value,
            permissions::known_permissions()
        )
    })
}

fn default_wrap_output(input: &str, format: &str) -> PathBuf {
    let path = Path::new(input);
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("program");
    let name = format!("{}.{}", stem, format);
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(name),
        _ => PathBuf::from(name),
    }
}

fn package_readme(payload: &wrap::Payload) -> String {
    let ring = permissions::ring_name(payload.ring);
    format!(
        "GOON program package\n\
         ====================\n\
         \n\
         Program: {name}\n\
         Ring: {ring} ({ring_number})\n\
         \n\
         Run the bundled .exe to execute the program. It needs no GOON\n\
         installation on the target machine.\n\
         \n\
         The .goon file is the original source, kept for reference.\n",
        name = payload.name,
        ring = ring,
        ring_number = payload.ring
    )
}

fn wrap_cmd(args: &[String]) -> i32 {
    let options = match parse_wrap_args(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("goon: {}", message);
            return 2;
        }
    };
    if options.help {
        print_wrap_help();
        return 0;
    }
    let path = match &options.file {
        Some(path) => path.clone(),
        None => {
            eprintln!("usage: goon wrap <file.goon|folder> [-o output] [--format exe|iso|zip]");
            return 2;
        }
    };
    let input = Path::new(&path);
    let original = path.clone();
    let project = if input.is_dir() {
        Some(input.to_path_buf())
    } else {
        None
    };
    let entry = match &project {
        Some(root) => {
            let main = root.join("main.goon");
            if !main.is_file() {
                eprintln!(
                    "goon: '{}' is a folder without a main.goon entry point",
                    root.display()
                );
                return 2;
            }
            main
        }
        None => input.to_path_buf(),
    };
    let path = entry.to_string_lossy().into_owned();
    let source = match fs::read_to_string(&entry) {
        Ok(source) => source,
        Err(problem) => {
            eprintln!("goon: cannot read '{}': {}", entry.display(), problem);
            return 1;
        }
    };
    if let Err(error) = parse_source(&source) {
        eprint!("{}", render_error(&error, &path, &source));
        return 1;
    }
    let modules = match &project {
        Some(root) => match collect_project_modules(root) {
            Ok(modules) => modules,
            Err(message) => {
                eprintln!("goon: {}", message);
                return 1;
            }
        },
        None => Vec::new(),
    };

    let name = entry
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("program.goon")
        .to_string();
    let payload = wrap::Payload {
        name: name.clone(),
        source,
        modules,
        ring: options.ring,
        allow: options.allow,
        deny: options.deny,
    };

    let base = match wrap::runtime_bytes() {
        Ok(bytes) => bytes,
        Err(message) => {
            eprintln!("goon: {}", message);
            return 1;
        }
    };
    let output = options
        .output
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(|| default_wrap_output(&original, &options.format));

    let result = match options.format.as_str() {
        "exe" => wrap::executable(&base, &payload, options.gui)
            .and_then(|bytes| wrap::write_package(&output, &bytes)),
        "iso" | "zip" => {
            let executable = wrap::executable(&base, &payload, options.gui);
            executable.and_then(|bytes| {
                let stem = Path::new(&path)
                    .file_stem()
                    .and_then(|value| value.to_str())
                    .unwrap_or("program")
                    .to_string();
                let files = {
                    let mut files = vec![
                        wrap::PackageFile {
                            name: format!("{}.exe", stem),
                            data: bytes,
                        },
                        wrap::PackageFile {
                            name: name.clone(),
                            data: payload.source.clone().into_bytes(),
                        },
                        wrap::PackageFile {
                            name: "README.TXT".to_string(),
                            data: package_readme(&payload).into_bytes(),
                        },
                    ];
                    // A ZIP keeps the project layout; the ISO image has a flat
                    // root directory, so the executable carries the modules.
                    if options.format == "zip" {
                        for module in &payload.modules {
                            files.push(wrap::PackageFile {
                                name: module.path.clone(),
                                data: module.source.clone().into_bytes(),
                            });
                        }
                    }
                    files
                };
                let image = if options.format == "iso" {
                    wrap::iso_image(&stem, &files)
                } else {
                    wrap::zip_archive(&files)
                };
                wrap::write_package(&output, &image)
            })
        }
        other => Err(format!("unknown format '{}' (known: exe, iso, zip)", other)),
    };

    match result {
        Ok(()) => {
            println!("wrote {}", output.display());
            0
        }
        Err(message) => {
            eprintln!("goon: {}", message);
            1
        }
    }
}

fn collect_project_modules(root: &Path) -> Result<Vec<wrap::ModuleFile>, String> {
    fn walk(
        directory: &Path,
        root: &Path,
        modules: &mut Vec<wrap::ModuleFile>,
    ) -> Result<(), String> {
        let entries = fs::read_dir(directory)
            .map_err(|problem| format!("cannot read '{}': {}", directory.display(), problem))?;
        let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        paths.sort();
        for path in paths {
            let name = path
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or("");
            if path.is_dir() {
                if name.starts_with('.') {
                    continue;
                }
                walk(&path, root, modules)?;
            } else if path.extension().and_then(|value| value.to_str()) == Some("goon") {
                let source = fs::read_to_string(&path)
                    .map_err(|problem| format!("cannot read '{}': {}", path.display(), problem))?;
                let relative = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                modules.push(wrap::ModuleFile {
                    path: relative,
                    source,
                });
            }
        }
        Ok(())
    }

    let mut modules = Vec::new();
    walk(root, root, &mut modules)?;
    Ok(modules)
}

fn run_file(args: &[String]) -> i32 {
    let options = match parse_run_args(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("goon: {}", message);
            return 2;
        }
    };
    if options.help {
        print_run_help();
        return 0;
    }
    let path = match &options.file {
        Some(path) if path == "pm" || path == "install" => {
            // `goon pm <args...>` and `goon install <folder>` delegate to the
            // package manager module. The module lives next to the source
            // tree, so look for lib/pm.goon beside the executable and then
            // walk up the directory tree.
            let mut pm = None;
            let mut dir = match env::current_exe() {
                Ok(exe) => exe.parent().unwrap_or(Path::new(".")).to_path_buf(),
                Err(_) => PathBuf::from("."),
            };
            for _ in 0..8 {
                let candidate = dir.join("lib").join("pm.goon");
                if candidate.is_file() {
                    pm = Some(candidate);
                    break;
                }
                if !dir.pop() {
                    break;
                }
            }
            // For `goon install <folder>`, pass the folder via an env var so
            // the GOON module can read it without path resolution issues.
            if path == "install" && !options.program_args.is_empty() {
                env::set_var("GOON_PM_FOLDER", &options.program_args[0]);
            }
            match pm {
                Some(p) => match p.to_str() {
                    Some(s) => s.to_string(),
                    None => {
                        eprintln!("goon: cannot resolve package manager path");
                        return 2;
                    }
                },
                None => {
                    eprintln!("goon: cannot find lib/pm.goon");
                    return 2;
                }
            }
        }
        Some(path) => path.clone(),
        None => {
            eprintln!("usage: goon [options] <file.goon> [arguments...]");
            return 2;
        }
    };
    let source = match fs::read_to_string(&path) {
        Ok(source) => source,
        Err(problem) => {
            eprintln!("goon: cannot read '{}': {}", path, problem);
            return 1;
        }
    };

    let mut interpreter = Interpreter::new(options.program_args.clone());
    interpreter.script = Some(path.clone());
    interpreter.memory_limit = options.max_memory;
    if let Err(message) = apply_permissions(&mut interpreter, &options) {
        eprintln!("goon: {}", message);
        return 2;
    }
    match execute(&mut interpreter, &source) {
        Ok(()) => 0,
        Err(error) => match error.kind {
            error::ErrorKind::Exit(code) => code,
            _ => {
                eprint!("{}", render_error(&error, &path, &source));
                1
            }
        },
    }
}

fn check_file(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("usage: goon check <file.goon>");
        return 2;
    }
    let path = &args[0];
    let source = match fs::read_to_string(path) {
        Ok(source) => source,
        Err(problem) => {
            eprintln!("goon: cannot read '{}': {}", path, problem);
            return 1;
        }
    };
    match parse_source(&source) {
        Ok(_) => {
            println!("OK: {}", path);
            0
        }
        Err(error) => {
            eprint!("{}", render_error(&error, path, &source));
            1
        }
    }
}

fn tokens_file(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("usage: goon tokens <file.goon>");
        return 2;
    }
    let path = &args[0];
    let source = match fs::read_to_string(path) {
        Ok(source) => source,
        Err(problem) => {
            eprintln!("goon: cannot read '{}': {}", path, problem);
            return 1;
        }
    };
    match Lexer::tokenize(&source) {
        Ok(tokens) => {
            for token in tokens {
                println!(
                    "{:>4}:{:<3} {:?}",
                    token.span.line, token.span.col, token.kind
                );
            }
            0
        }
        Err(error) => {
            eprint!("{}", render_error(&error, path, &source));
            1
        }
    }
}

fn ast_file(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("usage: goon ast <file.goon>");
        return 2;
    }
    let path = &args[0];
    let source = match fs::read_to_string(path) {
        Ok(source) => source,
        Err(problem) => {
            eprintln!("goon: cannot read '{}': {}", path, problem);
            return 1;
        }
    };
    match parse_source(&source) {
        Ok(program) => {
            println!("{:#?}", program);
            0
        }
        Err(error) => {
            eprint!("{}", render_error(&error, path, &source));
            1
        }
    }
}

fn execute(interpreter: &mut Interpreter, source: &str) -> Result<(), error::GoonError> {
    let mut program = parse_source(source)?;
    let globals = interpreter.globals.visible_names();
    resolver::Resolver::resolve_program(&mut program, globals);
    interpreter.run_compiled(&program)
}

fn repl() -> i32 {
    println!(
        "GOON {} — type :help for help, :quit to exit",
        env!("CARGO_PKG_VERSION")
    );
    let mut interpreter = Interpreter::new(Vec::new());
    let stdin = io::stdin();
    let mut buffer = String::new();

    loop {
        print!("{}", if buffer.is_empty() { "goon> " } else { "...> " });
        let _ = io::stdout().flush();

        let mut line = String::new();
        match stdin.read_line(&mut line) {
            Ok(0) => {
                println!();
                break;
            }
            Ok(_) => {}
            Err(problem) => {
                eprintln!("goon: cannot read input: {}", problem);
                break;
            }
        }

        if buffer.is_empty() {
            let command = line.trim();
            match command {
                "" => continue,
                ":quit" | ":q" | ":exit" => break,
                ":help" | ":h" => {
                    print_repl_help();
                    continue;
                }
                ":reset" | ":r" => {
                    interpreter = Interpreter::new(Vec::new());
                    println!("state reset");
                    continue;
                }
                _ => {}
            }
            if repl_permission_command(&mut interpreter, command) {
                continue;
            }
        }

        buffer.push_str(&line);
        if is_incomplete(&buffer) {
            continue;
        }

        let source = std::mem::take(&mut buffer);
        repl_execute(&mut interpreter, &source);
    }
    0
}

/// Handle REPL commands that manage the privilege ring and permissions.
/// Returns `true` when the command was recognised.
fn repl_permission_command(interpreter: &mut Interpreter, command: &str) -> bool {
    let mut parts = command.split_whitespace();
    let Some(name) = parts.next() else {
        return false;
    };
    match name {
        ":perm" | ":permissions" => {
            print_permissions(interpreter);
            true
        }
        ":ring" => {
            match parts.next() {
                Some(value) => match value.parse::<u8>() {
                    Ok(ring) if ring <= MAX_RING => {
                        // The REPL is the user's own console, so it may pick
                        // any ring directly; program code still needs `admin`.
                        interpreter.permissions = Permissions::for_ring(ring);
                        println!(
                            "ring {} ({})",
                            interpreter.permissions.ring(),
                            interpreter.permissions.level_name()
                        );
                    }
                    Ok(ring) => eprintln!(
                        "goon: ring must be between 0 and {}, got {}",
                        MAX_RING, ring
                    ),
                    Err(_) => eprintln!("goon: '{}' is not a ring number", value),
                },
                None => println!(
                    "ring {} ({})",
                    interpreter.permissions.ring(),
                    interpreter.permissions.level_name()
                ),
            }
            true
        }
        ":admin" => {
            interpreter.permissions = Permissions::for_ring(0);
            println!("ring 0 (kernel) — admin");
            true
        }
        ":sandbox" => {
            interpreter.permissions.sandbox();
            println!("ring {} (sandbox)", interpreter.permissions.ring());
            true
        }
        ":grant" | ":revoke" => {
            let Some(value) = parts.next() else {
                eprintln!("usage: {} <permission>", name);
                return true;
            };
            let Some(bits) = permissions::bits_from_name(value) else {
                eprintln!(
                    "goon: unknown permission '{}' (known: {})",
                    value,
                    permissions::known_permissions()
                );
                return true;
            };
            if name == ":grant" {
                // The console grants directly; GOON code still needs `admin`.
                interpreter.permissions.allow(bits);
                println!("granted {}", value);
            } else {
                interpreter.permissions.revoke(bits);
                println!("revoked {}", value);
            }
            true
        }
        _ => false,
    }
}

fn print_permissions(interpreter: &Interpreter) {
    let permissions = &interpreter.permissions;
    let admin = if permissions.is_admin() {
        " — admin"
    } else {
        ""
    };
    println!(
        "ring {} ({}){}",
        permissions.ring(),
        permissions.level_name(),
        admin
    );
    let names = permissions.names();
    if names.is_empty() {
        println!("permissions: (none)");
    } else {
        println!("permissions: {}", names.join(", "));
    }
}

fn repl_execute(interpreter: &mut Interpreter, source: &str) {
    let program = match parse_source(source) {
        Ok(program) => program,
        Err(error) => {
            eprint!("{}", render_error(&error, "<repl>", source));
            return;
        }
    };

    if program.len() == 1 {
        if let Stmt::Expr(expr) = &program[0] {
            match interpreter.eval_expression(expr) {
                Ok(value) => {
                    if !matches!(value, Value::Nil) {
                        println!("{}", format_value(&value));
                    }
                }
                Err(error) => {
                    eprint!("{}", render_error(&error, "<repl>", source));
                }
            }
            return;
        }
    }

    if let Err(error) = interpreter.run(&program) {
        eprint!("{}", render_error(&error, "<repl>", source));
    }
}

fn is_incomplete(source: &str) -> bool {
    let mut chars = source.chars().peekable();
    let mut depth = 0i32;
    let mut single = false;
    let mut double = false;
    let mut line_comment = false;
    let mut block_comment = false;
    let mut escaped = false;

    while let Some(ch) = chars.next() {
        if line_comment {
            if ch == '\n' {
                line_comment = false;
            }
            continue;
        }
        if block_comment {
            if ch == '*' && chars.peek() == Some(&'/') {
                chars.next();
                block_comment = false;
            }
            continue;
        }
        if single || double {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
                continue;
            }
            if (single && ch == '\'') || (double && ch == '"') {
                single = false;
                double = false;
            }
            continue;
        }

        match ch {
            '#' => line_comment = true,
            '/' => {
                if chars.peek() == Some(&'/') {
                    chars.next();
                    line_comment = true;
                } else if chars.peek() == Some(&'*') {
                    chars.next();
                    block_comment = true;
                }
            }
            '\'' => single = true,
            '"' => double = true,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
    }

    single || double || block_comment || depth > 0
}

fn update_cmd(args: &[String]) -> i32 {
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        println!(
            "GOON updater\n\nUsage:\n  goon update --check             ask GitHub for the latest version\n  goon update <source>            update from a local dir, goon.exe, or goon-setup.exe\n  goon update --url <url>         download goon-setup.exe from URL (uses curl)\n\nThe updater replaces goon.exe and copies selfhost/, lib/ and update.goon into the current install directory."
        );
        return 0;
    }

    let current_exe = match env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("goon: cannot locate current executable: {e}");
            return 1;
        }
    };
    let install_dir = current_exe
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .to_path_buf();

    if args[0] == "--check" {
        let script = match find_update_script(&install_dir) {
            Some(path) => path,
            None => {
                eprintln!("goon: update.goon not found in {}", install_dir.display());
                return 1;
            }
        };
        return match process::Command::new(&current_exe)
            .arg(&script)
            .arg("--check")
            .status()
        {
            Ok(status) => status.code().unwrap_or(1),
            Err(e) => {
                eprintln!("goon: cannot run the update check: {e}");
                1
            }
        };
    }

    let mut source: Option<String> = None;
    let mut url: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--url" => {
                i += 1;
                url = args.get(i).cloned();
            }
            other => source = Some(other.to_string()),
        }
        i += 1;
    }

    let source_path = if let Some(url) = url {
        println!("Downloading update from {url}...");
        let tmp = std::env::temp_dir().join("goon-update-download.exe");
        let status = std::process::Command::new("curl")
            .args(["-L", "-f", "-o"])
            .arg(&tmp)
            .arg(&url)
            .status();
        match status {
            Ok(s) if s.success() => {}
            Ok(s) => {
                eprintln!("goon: download failed (curl exit {s})");
                return 1;
            }
            Err(e) => {
                eprintln!("goon: curl not available: {e}");
                return 1;
            }
        }
        tmp
    } else if let Some(src) = source {
        std::path::PathBuf::from(src)
    } else {
        eprintln!("goon: update source missing. Use --help.");
        return 2;
    };

    if !source_path.exists() {
        eprintln!("goon: source not found: {}", source_path.display());
        return 1;
    }

    let name = source_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if name.ends_with(".exe") && name != "goon.exe" {
        println!("Running installer...");
        let status = std::process::Command::new(&source_path)
            .arg("--silent")
            .arg("--dir")
            .arg(&install_dir)
            .status();
        match status {
            Ok(s) if s.success() => {
                println!("Update complete.");
                return 0;
            }
            Ok(s) => {
                eprintln!("goon: installer failed ({s})");
                return 1;
            }
            Err(e) => {
                eprintln!("goon: failed to run installer: {e}");
                return 1;
            }
        }
    }

    let src_dir = if source_path.is_dir() {
        source_path.clone()
    } else {
        source_path
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .to_path_buf()
    };
    let src_exe = if source_path.is_file() {
        source_path.clone()
    } else {
        let candidates = [
            src_dir.join("goon.exe"),
            src_dir.join("target").join("release").join("goon.exe"),
            src_dir.join("target").join("debug").join("goon.exe"),
        ];
        candidates
            .into_iter()
            .find(|p| p.exists())
            .unwrap_or_else(|| src_dir.join("goon.exe"))
    };

    if src_exe.exists() {
        let dst = install_dir.join("goon.exe");
        let old = install_dir.join("goon.exe.old");
        let new = install_dir.join("goon.exe.new");
        fs::copy(&src_exe, &new).unwrap_or_else(|e| {
            eprintln!("goon: cannot copy exe: {e}");
            process::exit(1);
        });
        if dst.exists() {
            let _ = fs::rename(&dst, &old);
        }
        if let Err(e) = fs::rename(&new, &dst) {
            fs::copy(&src_exe, &dst).unwrap_or_else(|e2| {
                eprintln!("goon: cannot replace exe: {e} / {e2}");
                process::exit(1);
            });
        }
        let _ = fs::remove_file(&old);
        let _ = fs::write(
            install_dir.join("VERSION"),
            format!("{}\n", env!("CARGO_PKG_VERSION")),
        );
        println!("Updated goon.exe");
    } else {
        eprintln!("goon: no goon.exe found in {}", source_path.display());
        return 1;
    }

    for sub in ["selfhost", "lib"] {
        let src = src_dir.join(sub);
        if src.is_dir() {
            let dst = install_dir.join(sub);
            let _ = fs::create_dir_all(&dst);
            if let Ok(entries) = fs::read_dir(&src) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.extension().and_then(|s| s.to_str()) == Some("goon") {
                        if let Some(name) = p.file_name() {
                            let _ = fs::copy(&p, dst.join(name));
                        }
                    }
                }
            }
            println!("Updated {sub}/");
        }
    }

    for candidate in [
        src_dir.join("update.goon"),
        src_dir.join("installer").join("update.goon"),
    ] {
        if candidate.exists() {
            let _ = fs::copy(&candidate, install_dir.join("update.goon"));
            break;
        }
    }

    println!("Update complete.");
    0
}

/// Locate `update.goon` both in an installed layout and in a source checkout
/// where the binary lives under `target/release`.
fn find_update_script(install_dir: &Path) -> Option<PathBuf> {
    let mut dir = Some(install_dir);
    for _ in 0..5 {
        let current = dir?;
        for candidate in [
            current.join("update.goon"),
            current.join("installer").join("update.goon"),
        ] {
            if candidate.exists() {
                return Some(candidate);
            }
        }
        dir = current.parent();
    }
    None
}

fn print_help() {
    println!(
        "GOON {}\n\
         \n\
         Usage:\n\
         \x20 goon                     start the REPL\n\
         \x20 goon [options] <file> [args]  run a program\n\
         \x20 goon run [options] <file> [args]  run a program explicitly\n\
         \x20 goon check <file>        parse without running\n\
         \x20 goon tokens <file>       print the token stream\n\
         \x20 goon ast <file>          print the syntax tree\n\
         \x20 goon wrap <file> [opts]  package a program as .exe, .iso or .zip\n\
         \x20 goon update --check      ask GitHub for the latest version\n\
         \x20 goon update <source>     update goon.exe and .goon assets\n\
         \x20 goon version             print the version\n\
         \x20 goon help                print this message\n\
         \n\
         Permission options (before the file):\n\
         \x20 --ring <0-3>             start at a privilege ring (default 1: system)\n\
         \x20 --admin                  alias for --ring 0 (kernel, includes admin)\n\
         \x20 --sandbox                alias for --ring 3 (compute + console only)\n\
         \x20 --allow <perm[,perm]>    grant permissions (admin is required for 'admin')\n\
         \x20 --deny <perm[,perm]>     revoke permissions\n\
         \x20 --max-memory <size>      memory budget, 2G by default (0 removes it)\n\
         \n\
         Rings: 0 kernel, 1 system, 2 user, 3 sandbox.\n\
         Permissions: admin, fs.read, fs.write, process, net, env, ui, gfx, clock, exit.",
        env!("CARGO_PKG_VERSION")
    );
}

fn print_run_help() {
    println!(
        "Usage: goon run [options] <file.goon> [arguments...]\n\
         \n\
         Options:\n\
         \x20 --ring <0-3>             start at a privilege ring (default 1: system)\n\
         \x20 --admin                  alias for --ring 0 (kernel, includes admin)\n\
         \x20 --sandbox                alias for --ring 3 (compute + console only)\n\
         \x20 --allow <perm[,perm]>    grant permissions\n\
         \x20 --deny <perm[,perm]>     revoke permissions\n\
         \x20 --max-memory <size>      memory budget, 2G by default (0 removes it)\n\
         \x20 --                       stop parsing options\n\
         \n\
         Permissions: admin, fs.read, fs.write, process, net, env, ui, gfx, clock, exit."
    );
}

fn print_wrap_help() {
    println!(
        "Usage: goon wrap <file.goon|folder> [options]\n\
         \n\
         Package a GOON program so it runs without a GOON installation.\n\
         A folder is a project: main.goon is the entry point and every .goon\n\
         file under it is bundled, so imports keep working anywhere.\n\
         \n\
         Options:\n\
         \x20 -o, --output <path>       output file (default: next to the source)\n\
         \x20 -f, --format <format>     exe (default), iso, or zip\n\
         \x20 --ring <0-3>             default privilege ring of the program\n\
         \x20 --admin                  alias for --ring 0\n\
         \x20 --sandbox                alias for --ring 3\n\
         \x20 --allow <perm[,perm]>    permissions granted at startup\n\
         \x20 --deny <perm[,perm]>     permissions revoked at startup\n\
         \x20 --gui                    build a windowed executable (no console)\n\
         \x20 --console                build a console executable (default)\n\
         \n\
         Formats:\n\
         \x20 exe   standalone executable: the GOON runtime with the program embedded\n\
         \x20 iso   ISO 9660 data image containing the executable, source and a readme\n\
         \x20 zip   ZIP archive with the same contents\n\
         \n\
         Examples:\n\
         \x20 goon wrap app.goon\n\
         \x20 goon wrap myproject/ -o dist/myapp.exe\n\
         \x20 goon wrap app.goon -o dist/app.exe --ring 2 --deny net\n\
         \x20 goon wrap app.goon --format iso\n\
         \x20 goon wrap app.goon --gui -o app.exe"
    );
}

fn print_repl_help() {
    println!(
        "REPL commands:\n\
         \x20 :help, :h            show this help\n\
         \x20 :reset, :r           forget all definitions\n\
         \x20 :perm, :permissions  show the ring and granted permissions\n\
         \x20 :ring [0-3]          show or change the privilege ring\n\
         \x20 :admin               switch to ring 0 (kernel)\n\
         \x20 :sandbox             drop to ring 3 (sandbox)\n\
         \x20 :grant <perm>        grant a permission (needs admin)\n\
         \x20 :revoke <perm>       revoke a permission\n\
         \x20 :quit, :q            leave the REPL\n\
         \n\
         Statements end with ';'. Braces may span several lines."
    );
}
