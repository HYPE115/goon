use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_goon")
}

fn root() -> &'static str {
    env!("CARGO_MANIFEST_DIR")
}

fn temp_program(source: &str) -> PathBuf {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("goon-test-{}-{}", std::process::id(), id));
    fs::create_dir_all(&dir).expect("create temp dir");
    let path = dir.join("program.goon");
    fs::write(&path, source).expect("write temp program");
    path
}

fn cleanup(path: &Path) {
    if let Some(dir) = path.parent() {
        let _ = fs::remove_dir_all(dir);
    }
}

fn run_program(source: &str, args: &[&str]) -> Output {
    let path = temp_program(source);
    let output = Command::new(binary())
        .arg(&path)
        .args(args)
        .output()
        .expect("run goon");
    cleanup(&path);
    output
}

fn run_with_options(source: &str, options: &[&str]) -> Output {
    let path = temp_program(source);
    let output = Command::new(binary())
        .args(options)
        .arg(&path)
        .output()
        .expect("run goon");
    cleanup(&path);
    output
}

fn run_command(command: &str, source: &str) -> Output {
    let path = temp_program(source);
    let output = Command::new(binary())
        .arg(command)
        .arg(&path)
        .output()
        .expect("run goon");
    cleanup(&path);
    output
}

fn text(output: &[u8]) -> String {
    String::from_utf8_lossy(output).into_owned()
}

fn run_selfhost(source: &str, args: &[&str]) -> Output {
    let path = temp_program(source);
    let output = Command::new(binary())
        .current_dir(root())
        .arg("selfhost/goon.goon")
        .arg(&path)
        .args(args)
        .output()
        .expect("run self-hosted goon");
    cleanup(&path);
    output
}


const TOUR: &str = r#"
// Exercise nearly the whole language.
let x = 1;
const y = 2;
print("start", x + y);

function fact(n) {
  if (n <= 1) { return 1; }
  return n * fact(n - 1);
}
print("fact(6) =", fact(6));

let a = [3, 1, 2];
print(sort(a), a, a[-1]);
a[0] = 30;
print(a);

let m = {name: "Ada", age: 36};
m.age += 1;
m["city"] = "London";
print(m, keys(m), values(m), has(m, "city"), m.missing, len(m));

function counter(start) {
  let n = start;
  return function() { n += 1; return n; };
}
let c = counter(5);
print("counter", c(), c());

let s = 0;
for (let i = 0; i < 10; i += 1) {
  if (i == 2) { continue; }
  if (i == 7) { break; }
  s += i;
}
print("sum", s);

let j = 0;
while (true) {
  j += 1;
  if (j >= 3) { break; }
}
print("j", j);

let doubled = [];
for v in [1, 2, 3] { push(doubled, v * 2); }
print(doubled);

for ch in "abc" { write(ch, "-"); }
print();
for key in {a: 1, b: 2} { write(key); }
print();

print("concat", "a" + 1 + true);
print("equality", [1, [2]] == [1, [2]], {a: 1} == {a: 1}, 1 == "1");
print("logic", nil or "fallback", 0 and "zero", false and "never");
print("types", type(nil), type(true), type(1), type("a"), type([]), type({}), type(print));

print("strings", split("a,b,c", ","), join(["a", "b"], "-"));
print("slice", slice("abcdef", 1, -1), slice([1, 2, 3, 4], 1, -1));
print("replace", replace("a-b-a", "a", "x"));
print("case", upper("GoOn"), lower("GoOn"), trim("  x  "));
print("codes", ord("A"), chr(66));

print("math", abs(-3), min(4, 2, 8), max([4, 2, 8]), round(2.5), floor(2.9), ceil(2.1));
print("power", sqrt(16), pow(2, 10));
print("range", range(4), range(1, 5, 2), range(5, 1, -2));

let loopText = "";
for k in range(3) { loopText += str(k); }
print("loop", loopText);

function compose(f, g) { return function(v) { return f(g(v)); }; }
function double(v) { return v * 2; }
function plusOne(v) { return v + 1; }
print("compose", compose(plusOne, double)(10));

let f0 = function(v) { return v; };
print("references", print == print, print == write, f0 == f0, f0 == function(v) { return v; });

print("args", args());
"#;

const TOUR_OUTPUT: &str = r#"start 3
fact(6) = 720
[1, 2, 3] [3, 1, 2] 2
[30, 1, 2]
{name: "Ada", age: 37, city: "London"} ["name", "age", "city"] ["Ada", 37, "London"] true nil 3
counter 6 7
sum 19
j 3
[2, 4, 6]
a-b-c-
ab
concat a1true
equality true true false
logic fallback zero false
types nil boolean number string list map native
strings ["a", "b", "c"] a-b
slice bcde [2, 3]
replace x-b-x
case GOON goon x
codes 65 B
math 3 2 8 3 2 3
power 4 1024
range [0, 1, 2, 3] [1, 3] [5, 3]
loop 012
compose 21
references true false true false
args ["alpha", "beta"]
"#;

#[test]
fn language_tour() {
    let output = run_program(TOUR, &["alpha", "beta"]);
    assert!(output.status.success(), "stderr: {}", text(&output.stderr));
    assert_eq!(text(&output.stdout), TOUR_OUTPUT);
}

#[test]
fn native_compile_jits_numeric_functions() {
    let output = run_program(
        r#"
let square = nativeCompile(function(x) { return x * x + 1; });
print(square(5));
let combine = nativeCompile(function(a, b) { return (a + b) * 2 - a / b; });
print(combine(4, 2));
print(jit(function(x) { return -x * 3; })(2));
print(nativeCompile(function() { return 6 * 7; })());
let rejected = try(function() { return nativeCompile(function(x) { return "text"; }); });
print(rejected.ok);
"#,
        &[],
    );
    assert!(output.status.success(), "stderr: {}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "26\n10\n-6\n42\nfalse\n");
}

#[test]
fn native_compile_covers_the_numeric_subset() {
    let output = run_program(
        r#"
let four = nativeCompile(function(a, b, c, d) { return (a + b) * (c - d); });
print(four(2, 3, 10, 4));
let divide = jit(function(x, y) { return x / y; });
print(divide(7, 2));
let deep = nativeCompile(function(x) { return ((x + 1) * (x - 1)) / (x + 1); });
print(deep(3));
let collections = import("collections");
let doubled = collections.map([1, 2, 3], nativeCompile(function(x) { return x * 2; }));
print(doubled);
print(type(doubled[0]));
let badType = try(function() { return nativeCompile(function(x) { return x + 1; })("a"); });
print(badType.ok);
let badArity = try(function() {
  let f = nativeCompile(function(x) { return x; });
  return f();
});
print(badArity.ok);
"#,
        &[],
    );
    assert!(output.status.success(), "stderr: {}", text(&output.stderr));
    assert_eq!(
        text(&output.stdout),
        "30\n3.5\n2\n[2, 4, 6]\nnumber\nfalse\nfalse\n"
    );
}

#[test]
fn native_compile_rejects_unsupported_bodies() {
    let output = run_program(
        r#"
let checks = [
  function(x) { let y = x + 1; return y; },
  function(x) { return "text"; },
  function(x) { return x < 1; },
  function(x) { if (x > 0) { return x; } return -x; },
  function(x) { return x % 2; },
  function(a, b, c, d, e) { return a; },
  function(a, b, c, d) { return a + (b + (c + (d + a))); },
];
for check in checks {
  let outcome = try(function() { return nativeCompile(check); });
  print(outcome.ok);
}
"#,
        &[],
    );
    assert!(output.status.success(), "stderr: {}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "false\nfalse\nfalse\nfalse\nfalse\nfalse\nfalse\n");
}

#[test]
fn syntax_errors_report_a_location() {
    let output = run_program("let x = ;", &[]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("Syntax error"), "stderr: {}", stderr);
    assert!(stderr.contains("line 1"), "stderr: {}", stderr);
}

#[test]
fn runtime_errors_report_a_location() {
    let output = run_program("print(1 / 0);", &[]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("Runtime error"), "stderr: {}", stderr);
    assert!(stderr.contains("division by zero"), "stderr: {}", stderr);
    assert!(stderr.contains("line 1"), "stderr: {}", stderr);
}

#[test]
fn program_arguments_are_forwarded() {
    let output = run_program("print(args());", &["alpha", "beta"]);
    assert!(output.status.success(), "stderr: {}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "[\"alpha\", \"beta\"]\n");
}

#[test]
fn check_validates_without_running() {
    let output = run_command("check", "print(\"never\");");
    assert!(output.status.success(), "stderr: {}", text(&output.stderr));
    assert!(text(&output.stdout).starts_with("OK: "));
    assert!(!text(&output.stdout).contains("never"));
}

#[test]
fn tokens_and_ast_are_available() {
    let tokens = run_command("tokens", "let x = 1;");
    assert!(tokens.status.success());
    let tokens = text(&tokens.stdout);
    assert!(tokens.contains("Let"), "tokens: {}", tokens);
    assert!(tokens.contains("Semicolon"), "tokens: {}", tokens);

    let ast = run_command("ast", "let x = 1;");
    assert!(ast.status.success());
    assert!(
        text(&ast.stdout).contains("Let"),
        "ast: {}",
        text(&ast.stdout)
    );
}

#[test]
fn exit_sets_the_process_code() {
    let output = run_program("exit(7);", &[]);
    assert_eq!(output.status.code(), Some(7));
}

#[test]
fn repl_keeps_state_and_echoes_expressions() {
    let mut child = Command::new(binary())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start repl");

    {
        let stdin = child.stdin.as_mut().expect("stdin");
        writeln!(stdin, "let x = 2;").unwrap();
        writeln!(stdin, "x * 3").unwrap();
        writeln!(stdin, ":quit").unwrap();
    }

    let output = child.wait_with_output().expect("wait for repl");
    assert!(output.status.success(), "stderr: {}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(stdout.contains("6"), "stdout: {}", stdout);
}

#[test]
fn unicode_and_escapes_work() {
    let output = run_program(
        "print(\"caf\u{00e9}\"); print(\"a\\tb\\n\"); print(chr(128512));",
        &[],
    );
    assert!(output.status.success(), "stderr: {}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "caf\u{00e9}\na\tb\n\n\u{1F600}\n");
}

#[test]
fn selfhost_matches_the_native_engine() {
    let output = run_selfhost(TOUR, &["alpha", "beta"]);
    assert!(output.status.success(), "stderr: {}", text(&output.stderr));
    assert_eq!(text(&output.stdout), TOUR_OUTPUT);
}

#[test]
fn import_statement_binds_namespaces_and_exports() {
    let source = r#"
import {paths};
import {joinPath} from "paths";
import semver;
print(paths.basename("a/b.goon"));
print(joinPath(["a", "b"]));
print(semver.parse("1.2.3").major);
"#;
    let native = run_program(source, &[]);
    assert!(native.status.success(), "stderr: {}", text(&native.stderr));
    assert_eq!(text(&native.stdout), "b.goon\na/b\n1\n");

    let selfhost = run_selfhost(source, &[]);
    assert!(selfhost.status.success(), "stderr: {}", text(&selfhost.stderr));
    assert_eq!(text(&native.stdout), text(&selfhost.stdout));

    let multiple = run_program("import {fs, json};\n", &[]);
    assert_eq!(multiple.status.code(), Some(1));
    assert!(
        text(&multiple.stderr).contains("one name per statement"),
        "stderr: {}",
        text(&multiple.stderr)
    );
}

#[test]
fn import_statement_works_when_compiled() {
    let path = temp_program(
        "import {paths};\nimport {joinPath} from \"paths\";\nprint(joinPath([\"a\", \"b\"]));\n",
    );
    let output = Command::new(binary())
        .current_dir(root())
        .arg("selfhost/compiler.goon")
        .arg(&path)
        .output()
        .expect("compile with the GOON compiler");
    cleanup(&path);
    assert!(output.status.success(), "stderr: {}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "a/b\n");
}


#[test]
fn selfhost_compiler_compiles_itself() {
    // The GOON compiler compiles its own source, and the compiled compiler
    // must then compile a program like the native engine does. (Deeper stages
    // are covered by selfhost/bootstrap.goon, which uses the release binary.)
    let prog = temp_program("print(42);\n");
    let expected = Command::new(binary())
        .current_dir(root())
        .arg(&prog)
        .output()
        .expect("run program natively");
    cleanup(&prog);
    assert!(expected.status.success());

    let once = Command::new(binary())
        .current_dir(root())
        .arg("selfhost/compiler.goon")
        .arg("selfhost/compiler.goon")
        .arg(&prog)
        .output()
        .expect("compile the compiler once");
    cleanup(&prog);
    assert!(
        once.status.success(),
        "stage 1 stderr: {}",
        text(&once.stderr)
    );
    assert_eq!(text(&expected.stdout), text(&once.stdout), "stage 1 differs");
}

#[test]
fn undefined_variable_suggests_a_name() {
    let output = run_program("let message = 1;\nprint(mesage);\n", &[]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = text(&output.stderr);
    assert!(
        stderr.contains("undefined variable 'mesage'"),
        "stderr: {}",
        stderr
    );
    assert!(
        stderr.contains("did you mean 'message'?"),
        "stderr: {}",
        stderr
    );
}

#[test]
fn syntax_errors_include_hints() {
    let output = run_program("if true { print(1); }", &[]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("Syntax error"), "stderr: {}", stderr);
    assert!(stderr.contains("hint:"), "stderr: {}", stderr);
}

#[test]
fn division_by_zero_includes_hint() {
    let output = run_program("print(1 / 0);", &[]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("division by zero"), "stderr: {}", stderr);
    assert!(stderr.contains("hint:"), "stderr: {}", stderr);
}

#[test]
fn try_catches_runtime_errors() {
    let output = run_program(
        r#"
let ok = try(function() { return 1 + 1; });
let bad = try(function() { return 1 / 0; });
print(ok.ok, ok.value);
print(bad.ok, bad.kind);
"#,
        &[],
    );
    assert!(output.status.success(), "stderr: {}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "true 2\nfalse runtime\n");
}

#[test]
fn runtime_errors_show_call_stack() {
    let output = run_program(
        r#"
function inner() { return missing; }
function outer() { return inner(); }
outer();
"#,
        &[],
    );
    assert_eq!(output.status.code(), Some(1));
    let stderr = text(&output.stderr);
    assert!(
        stderr.contains("undefined variable 'missing'"),
        "stderr: {}",
        stderr
    );
    assert!(stderr.contains("in function 'inner'"), "stderr: {}", stderr);
    assert!(stderr.contains("in function 'outer'"), "stderr: {}", stderr);
}

#[test]
fn new_builtins_work() {
    let output = run_program(
        r#"
print(floor(PI * 1000));
print(startsWith("hello", "he"), endsWith("hello", "lo"));
let j = jsonParse("{\"a\":1,\"b\":[2,3],\"c\":{\"d\":true}}");
print(j.a, j.b[1], j.c.d);
print(jsonStringify({x: 1, y: [2, 3]}));
print(clamp(5, 0, 10), clamp(-1, 0, 10), clamp(99, 0, 10));
print(isNaN(NAN), isFinite(1), isFinite(INFINITY));
let e = exec("cmd", ["/C", "echo", "hi"]);
print(trim(e.stdout));
"#,
        &[],
    );
    assert!(output.status.success(), "stderr: {}", text(&output.stderr));
    let out = text(&output.stdout);
    assert!(out.contains("3141"), "out: {}", out);
    assert!(out.contains("true true"), "out: {}", out);
    assert!(out.contains("1 3 true"), "out: {}", out);
    assert!(out.contains("{\"x\":1,\"y\":[2,3]}"), "out: {}", out);
    assert!(out.contains("5 0 10"), "out: {}", out);
    assert!(out.contains("true true false"), "out: {}", out);
    assert!(out.contains("hi"), "out: {}", out);
}

#[test]
fn gui_installer_is_valid_goon() {
    let output = Command::new(binary())
        .current_dir(root())
        .arg("check")
        .arg("installer/install.goon")
        .output()
        .expect("run goon check");
    assert!(
        output.status.success(),
        "installer does not parse: {}",
        text(&output.stderr)
    );
}

#[test]
fn update_checker_is_valid_goon() {
    let output = Command::new(binary())
        .current_dir(root())
        .arg("check")
        .arg("installer/update.goon")
        .output()
        .expect("run goon check");
    assert!(
        output.status.success(),
        "update checker does not parse: {}",
        text(&output.stderr)
    );
}

#[test]
fn update_checker_selftest_runs_on_both_engines() {
    for runner in [None, Some("selfhost/goon.goon")] {
        let mut command = Command::new(binary());
        command.current_dir(root());
        if let Some(script) = runner {
            command.arg(script);
        }
        let output = command
            .arg("installer/update.goon")
            .arg("--selftest")
            .output()
            .expect("run the update checker self-test");
        assert!(
            output.status.success(),
            "{:?} failed: {}{}",
            runner,
            text(&output.stdout),
            text(&output.stderr)
        );
        assert!(
            text(&output.stdout).contains("GOON update self-test passed."),
            "unexpected output: {}",
            text(&output.stdout)
        );
    }
}

#[test]
fn gui_installer_headless_installs() {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let target = std::env::temp_dir().join(format!("goon-install-{}-{}", std::process::id(), id));
    let _ = fs::remove_dir_all(&target);

    let output = Command::new(binary())
        .current_dir(root())
        .arg("installer/install.goon")
        .arg("--headless")
        .arg(&target)
        .output()
        .expect("run the GUI installer in headless mode");

    assert!(
        output.status.success(),
        "installer failed: {}",
        text(&output.stderr)
    );
    assert!(target.join("goon.exe").exists(), "goon.exe was not copied");
    assert!(
        !target.join("examples").exists(),
        "examples should no longer be installed"
    );
    assert!(
        target.join("selfhost").join("goon.goon").exists(),
        "selfhost was not copied"
    );
    assert!(
        target.join("lib").join("semver.goon").exists(),
        "the standard library was not copied"
    );
    assert!(
        target.join("update.goon").exists(),
        "the update checker was not copied"
    );
    assert!(
        target.join("VERSION").exists(),
        "the VERSION file was not written"
    );

    let _ = fs::remove_dir_all(&target);
}

#[test]
fn default_ring_is_system_without_admin() {
    let output = run_program(
        r#"
print(ring());
print(perm("admin"));
print(perm("fs.read"));
print(isAdmin());
print(RING_KERNEL, RING_SYSTEM, RING_USER, RING_SANDBOX);
"#,
        &[],
    );
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "1\nfalse\ntrue\nfalse\n0 1 2 3\n");
}

#[test]
fn admin_flag_starts_at_ring_zero() {
    let output = run_with_options(
        r#"
print(ring());
print(isAdmin());
print(perm("admin"));
"#,
        &["--admin"],
    );
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "0\ntrue\ntrue\n");
}

#[test]
fn sandbox_blocks_filesystem_and_processes() {
    let output = run_program(
        r#"
sandbox();
print(ring());
let attempt = try(function() { return readFile("Cargo.toml"); });
print(attempt.ok);
print(contains(attempt.error, "permission denied"));
let spawned = try(function() { return exec("echo hi"); });
print(spawned.ok);
"#,
        &[],
    );
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "3\nfalse\ntrue\nfalse\n");
}

#[test]
fn grant_requires_admin_but_revoke_is_always_allowed() {
    let denied = run_program(
        r#"
let attempt = try(function() { return grant("fs.read"); });
print(attempt.ok);
print(contains(attempt.error, "admin"));
"#,
        &[],
    );
    assert!(denied.status.success(), "{}", text(&denied.stderr));
    assert_eq!(text(&denied.stdout), "false\ntrue\n");

    let revoked = run_program(
        r#"
revoke("fs.read");
print(perm("fs.read"));
let attempt = try(function() { return readFile("Cargo.toml"); });
print(attempt.ok);
print(contains(attempt.error, "permission denied"));
"#,
        &[],
    );
    assert!(revoked.status.success(), "{}", text(&revoked.stderr));
    assert_eq!(text(&revoked.stdout), "false\nfalse\ntrue\n");
}

#[test]
fn cli_allow_and_deny_adjust_permissions() {
    let source = r#"
print(perm("admin"));
print(perm("fs.read"));
"#;
    let allowed = run_with_options(source, &["--ring", "1", "--allow", "admin"]);
    assert!(allowed.status.success(), "{}", text(&allowed.stderr));
    assert_eq!(text(&allowed.stdout), "true\ntrue\n");

    let denied = run_with_options(source, &["--deny", "fs.read"]);
    assert!(denied.status.success(), "{}", text(&denied.stderr));
    assert_eq!(text(&denied.stdout), "false\nfalse\n");
}

#[test]
fn set_ring_cannot_escalate_without_admin() {
    let output = run_program(
        r#"
let attempt = try(function() { return setRing(0); });
print(attempt.ok);
print(contains(attempt.error, "admin"));
print(ring());
"#,
        &[],
    );
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "false\ntrue\n1\n");
}

#[test]
fn selfhost_exposes_permission_builtins() {
    let output = run_selfhost(
        r#"
print(ring());
print(perm("fs.read"));
print(RING_SYSTEM);
sandbox();
print(ring());
print(permissions());
"#,
        &[],
    );
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(
        text(&output.stdout),
        "1\ntrue\n1\n3\n[\"clock\", \"exit\"]\n"
    );
}

#[test]
fn reapplying_a_ring_never_restores_revoked_permissions() {
    let output = run_program(
        r#"
revoke("fs.read");
setRing(1);
print(perm("fs.read"));
revoke("clock");
sandbox();
print(perm("clock"));
print(perm("exit"));
"#,
        &[],
    );
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "false\nfalse\ntrue\n");
}

#[test]
fn repl_manages_permissions() {
    let mut child = Command::new(binary())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start repl");

    {
        let stdin = child.stdin.as_mut().expect("stdin");
        writeln!(stdin, ":perm").unwrap();
        writeln!(stdin, ":admin").unwrap();
        writeln!(stdin, ":revoke fs.read").unwrap();
        writeln!(stdin, "print(perm(\"fs.read\"));").unwrap();
        writeln!(stdin, ":sandbox").unwrap();
        writeln!(stdin, "print(ring());").unwrap();
        writeln!(stdin, ":quit").unwrap();
    }

    let output = child.wait_with_output().expect("wait for repl");
    assert!(output.status.success(), "stderr: {}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(stdout.contains("ring 1 (system)"), "stdout: {}", stdout);
    assert!(stdout.contains("ring 0 (kernel)"), "stdout: {}", stdout);
    assert!(stdout.contains("revoked fs.read"), "stdout: {}", stdout);
    assert!(stdout.contains("false"), "stdout: {}", stdout);
    assert!(stdout.contains("ring 3 (sandbox)"), "stdout: {}", stdout);
    assert!(stdout.contains("3"), "stdout: {}", stdout);
}

#[test]
fn wrap_builds_a_standalone_executable() {
    let path = temp_program(
        r#"
print("wrapped");
print(args());
print(ring());
print(perm("admin"));
"#,
    );
    let dir = path.parent().expect("temp dir").to_path_buf();
    let exe = dir.join("wrapped.exe");

    let output = Command::new(binary())
        .arg("wrap")
        .arg(&path)
        .arg("-o")
        .arg(&exe)
        .arg("--admin")
        .output()
        .expect("wrap the program");
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(exe.exists(), "the executable was not created");

    let run = Command::new(&exe)
        .args(["alpha", "beta"])
        .output()
        .expect("run the wrapped program");
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(
        text(&run.stdout),
        "wrapped\n[\"alpha\", \"beta\"]\n0\ntrue\n"
    );

    cleanup(&path);
}

#[test]
fn wrap_builds_iso_and_zip_packages() {
    let path = temp_program("print(\"packaged\");");
    let dir = path.parent().expect("temp dir").to_path_buf();

    for format in ["iso", "zip"] {
        let output = Command::new(binary())
            .arg("wrap")
            .arg(&path)
            .arg("--format")
            .arg(format)
            .output()
            .expect("wrap the program");
        assert!(output.status.success(), "{}", text(&output.stderr));
    }

    let iso = fs::read(dir.join("program.iso")).expect("read the iso");
    assert_eq!(
        &iso[16 * 2048 + 1..16 * 2048 + 6],
        b"CD001",
        "the ISO volume descriptor is missing"
    );

    let zip = fs::read(dir.join("program.zip")).expect("read the zip");
    assert_eq!(&zip[0..4], b"PK\x03\x04", "the ZIP header is missing");

    cleanup(&path);
}

#[test]
fn wrap_gui_switches_the_pe_subsystem() {
    let path = temp_program("print(\"gui\");");
    let dir = path.parent().expect("temp dir").to_path_buf();
    let exe = dir.join("gui.exe");

    let output = Command::new(binary())
        .arg("wrap")
        .arg(&path)
        .arg("-o")
        .arg(&exe)
        .arg("--gui")
        .output()
        .expect("wrap the program");
    assert!(output.status.success(), "{}", text(&output.stderr));

    let bytes = fs::read(&exe).expect("read the executable");
    let pe = u32::from_le_bytes(bytes[0x3C..0x40].try_into().unwrap()) as usize;
    let subsystem = u16::from_le_bytes(
        bytes[pe + 4 + 20 + 68..pe + 4 + 20 + 70]
            .try_into()
            .unwrap(),
    );
    assert_eq!(subsystem, 2, "expected the Windows GUI subsystem");

    cleanup(&path);
}

#[test]
fn libraries_work_on_both_engines() {
    for runner in [None, Some("selfhost/goon.goon")] {
        let mut command = Command::new(binary());
        command.current_dir(root());
        if let Some(script) = runner {
            command.arg(script);
        }
        let output = command
            .arg("lib/selftest.goon")
            .output()
            .expect("run the library self-test");
        assert!(
            output.status.success(),
            "{:?} failed: {}{}",
            runner,
            text(&output.stdout),
            text(&output.stderr)
        );
        assert!(
            text(&output.stdout).contains(", 0 failed"),
            "unexpected output: {}",
            text(&output.stdout)
        );
    }
}

#[test]
fn import_is_namespaced_and_cached() {
    let path = temp_program(
        r#"
let first = import("counter");
let second = import("counter");
print(first.next());
print(second.next());
print(first.next());
print(keys(first));
"#,
    );
    let dir = path.parent().expect("temp dir").to_path_buf();
    fs::write(
        dir.join("counter.goon"),
        "let _count = 0;\nfunction next() { _count += 1; return _count; }\n",
    )
    .expect("write module");

    let output = Command::new(binary())
        .arg(&path)
        .output()
        .expect("run the program");
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "1\n2\n3\n[\"next\"]\n");

    cleanup(&path);
}

#[test]
fn sandbox_blocks_import() {
    let output = run_program(
        r#"
sandbox();
let attempt = try(function() { return import("collections"); });
print(attempt.ok);
print(contains(attempt.error, "permission denied"));
"#,
        &[],
    );
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "false\ntrue\n");
}

fn run_pm(args: &[&str]) -> Output {
    let mut command = Command::new(binary());
    command.arg("pm");
    for arg in args {
        command.arg(arg);
    }
    command.output().expect("run goon pm")
}

#[test]
fn pm_help_lists_commands() {
    let output = run_pm(&[]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let out = text(&output.stdout);
    assert!(out.contains("GOON package manager"), "out: {}", out);
    assert!(out.contains("install"), "out: {}", out);
    assert!(out.contains("list"), "out: {}", out);
}

#[test]
fn pm_install_from_local_folder() {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let name = format!("testpkg{}", id);
    let dir = std::env::temp_dir().join(format!("goon-pm-test-{}", id));
    fs::create_dir_all(&dir).expect("create temp dir");

    // A tiny package folder with a manifest.
    fs::write(
        dir.join("module.json"),
        &format!(
            r#"{{
  "name": "{}",
  "version": "1.0.0",
  "entry": "main.goon",
  "description": "A test package"
}}"#,
            name
        ),
    )
    .expect("write manifest");
    fs::write(
        dir.join("main.goon"),
        &format!("let name = \"{}\";\nfunction greet() {{ return \"hi\"; }}\n", name),
    )
    .expect("write package");

    // Install from the local folder (goon install <folder>).
    let output = run_pm(&[&dir.to_string_lossy()]);
    assert!(output.status.success(), "install: {}", text(&output.stderr));
    let out = text(&output.stdout);
    assert!(out.contains("installed:"), "out: {}", out);

    // Use the package from a program.
    let prog = temp_program(
        &format!(
            r#"
let pm = import("pm");
let pkg = pm.use("{}", nil, nil);
print(pkg.greet());
"#,
            name
        ),
    );
    let output = Command::new(binary())
        .arg(&prog)
        .output()
        .expect("run program using pm package");
    assert!(output.status.success(), "use: {}", text(&output.stderr));
    assert!(text(&output.stdout).contains("hi"), "out: {}", text(&output.stdout));

    // Remove the package.
    let output = run_pm(&["remove", &name]);
    assert!(output.status.success(), "remove: {}", text(&output.stderr));
    let out = text(&output.stdout);
    assert!(out.contains(&format!("removed: {}@1.0.0", name)), "out: {}", out);

    cleanup(&prog);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn max_memory_limit_reports_a_clean_error() {
    let output = run_with_options(
        "let xs = [];\nfor i in range(200000) { push(xs, i) }\nprint(len(xs));\n",
        &["--max-memory", "1"],
    );
    assert!(
        !output.status.success(),
        "expected the memory budget to stop the program"
    );
    assert!(
        text(&output.stderr).contains("memory limit exceeded"),
        "unexpected stderr: {}",
        text(&output.stderr)
    );
}

#[test]
fn max_memory_limit_accepts_suffixes() {
    let output = run_with_options("print(1 + 1);\n", &["--max-memory", "2G"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "2\n");
}

#[test]
fn max_memory_limit_rejects_bad_sizes() {
    let output = run_with_options("print(1);\n", &["--max-memory", "banana"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        text(&output.stderr).contains("invalid size"),
        "unexpected stderr: {}",
        text(&output.stderr)
    );
}

#[test]
fn multi_file_projects_run_and_build_as_a_folder() {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("goon-project-{}-{}", std::process::id(), id));
    fs::create_dir_all(dir.join("ui")).expect("create project");
    fs::write(
        dir.join("main.goon"),
        "import {make} from \"ui/window\";\nprint(make(\"hi\"));\n",
    )
    .expect("write main");
    fs::write(
        dir.join("ui/window.goon"),
        "import {render} from \"./button\";\nfunction make(text) { return render(text); }\n",
    )
    .expect("write window");
    fs::write(
        dir.join("ui/button.goon"),
        "function render(text) { return \"<\" + text + \">\"; }\n",
    )
    .expect("write button");

    let output = Command::new(binary())
        .arg(dir.join("main.goon"))
        .output()
        .expect("run project");
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout).trim(), "<hi>");

    let built = dir.with_extension("exe");
    let _ = fs::remove_file(&built);
    let output = Command::new(binary())
        .arg("build")
        .arg(&dir)
        .output()
        .expect("build project");
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(built.is_file(), "missing {}", built.display());

    // Run the executable away from the project: the modules are inside it.
    let elsewhere = std::env::temp_dir().join(format!(
        "goon-project-run-{}-{}",
        std::process::id(),
        id
    ));
    fs::create_dir_all(&elsewhere).expect("create run dir");
    let executable = elsewhere.join("app.exe");
    fs::rename(&built, &executable).expect("move executable");
    let output = Command::new(&executable)
        .current_dir(&elsewhere)
        .output()
        .expect("run built project");
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout).trim(), "<hi>");

    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&elsewhere);
}
