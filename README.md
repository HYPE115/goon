# GOON

<p align="center">
  <img src="logo.png" alt="GOON logo" width="200">
</p>

**GOON** is a small, dynamically typed programming language with a clean English
syntax, first-class functions, and ordered collections. The reference
implementation is written in dependency-free Rust, and the language is being
bootstrapped: a complete interpreter written in GOON itself lives in
[`selfhost/goon.goon`](selfhost/goon.goon).

The long-term goal is a self-hosted GOON toolchain — a GOON interpreter and
compiler written in GOON, running on a small native core.

```goon
function greet(name) {
  return "Hello, " + name + "!";
}

let people = ["Ada", "Linus", "Grace"];
for person in people {
  print(greet(person));
}
```

## Quick start

```sh
cargo build --release
./target/release/goon examples/hello.goon
```

Run the test suite with:

```sh
cargo test
```

GOON has no external dependencies; Rust 1.70 or newer is enough to build it.

## Command line

```
goon                     start the REPL
goon [options] <file>    run a program
goon run [options] <file>  run a program explicitly
goon check <file>        parse without running
goon tokens <file>       print the token stream
goon ast <file>          print the syntax tree
goon wrap <file> [opts]  package a program as .exe, .iso or .zip
goon update --check      ask GitHub for the latest version
goon update <source>     update goon.exe and .goon assets
goon version             print the version
goon help                print this message
```

Options are read before the file name:

```
--ring <0-3>             start at a privilege ring (default 1: system)
--admin                  alias for --ring 0 (kernel, includes admin)
--sandbox                alias for --ring 3 (compute + console only)
--allow <perm[,perm]>    grant permissions at startup
--deny <perm[,perm]>     revoke permissions at startup
--max-memory <size>      memory budget (default 2G; 0 removes it)
--                       stop parsing options
```

Anything after the file name is passed to the program and is available through
the `args()` builtin.

The REPL evaluates expressions and prints their values, keeps definitions
between lines, and accepts multi-line blocks. Its commands are `:help`, `:reset`,
`:perm`, `:ring [0-3]`, `:admin`, `:sandbox`, `:grant <perm>`,
`:revoke <perm>`, and `:quit`.

## Packaging programs

`goon wrap` turns a GOON program into a standalone artifact that runs without
a GOON installation:

```sh
goon wrap app.goon                          # app.exe next to the source
goon wrap myapp/                            # whole project: main.goon + all modules
goon wrap myapp/ -o dist/myapp.exe --ring 2
goon wrap app.goon -o dist/app.exe --ring 2 --deny net
goon wrap app.goon --format iso              # ISO 9660 data image
goon wrap app.goon --format zip              # ZIP archive
goon wrap app.goon --gui -o app.exe          # windowed, no console
```

The `.exe` is the GOON runtime with the program embedded at the end of the
file. On startup the runtime detects the payload and runs it; every command
line argument is forwarded to the program through `args()`. The packaging
options (`--ring`, `--allow`, `--deny`) become the program's default
permission policy.

When the input is a folder, `main.goon` is the entry point and every `.goon`
file under it is embedded with the program. Imports then resolve from that
bundle first, so the built executable is self-contained for the project
(standard `lib/` modules still come from next to the executable unless the
project vendors them).

| Format | Contents |
| --- | --- |
| `exe` | Standalone executable (default) |
| `iso` | ISO 9660 data image with the executable, the source, and a readme |
| `zip` | ZIP archive with the same contents, plus the project files |

`--gui` switches the PE subsystem to Windows GUI so no console window opens
(useful with the `ui*` builtins). The ISO image is a data disc, not a bootable
operating system. For a single-file build, imported modules are not bundled:
ship the `.goon` files (or a `lib/` folder) next to the wrapped executable if
the program uses `import`; build the project folder instead to bundle them.

## Installing

`goon-setup.exe` is a self-contained bootstrapper that embeds the compiler, the
standard library and the self-hosted sources. Running it without options opens the
graphical installer, which is written in GOON (`installer/install.goon`).

```text
goon-setup.exe                         graphical installer (GOON)
goon-setup.exe --gui                   same, explicitly
goon-setup.exe --all --silent          install with PATH
goon-setup.exe --machine --all         install for all users (asks for UAC elevation)
goon-setup.exe --dir C:\Goon --path    custom directory
goon-setup.exe --no-update-check       skip the daily GitHub update check
goon-setup.exe --uninstall --silent    uninstall
```

The graphical installer lets you pick the folder, toggle PATH, install for all
users, and enable the daily update check. It shows
`logo.png`, the language logo, and copies it into
the install folder. It is ordinary GOON code: after installing, it is copied next
to `goon.exe` as `install.goon`, so you can read, modify, and rerun it with:

```text
goon install.goon
```

Default locations:

- User install: `%LOCALAPPDATA%\Goon`, user `PATH`.
- `--machine` install: `%ProgramFiles%\Goon`, system `PATH` (`HKLM`). This mode needs
  administrator rights; the installer requests UAC elevation automatically. Only the
  installer needs elevation, not `goon` itself.
  Selecting "Install for all users" switches the folder to `%ProgramFiles%\Goon`.

Adding to the user `PATH` does **not** require administrator rights. The installer
notifies Windows that the environment changed, but terminals that were already
open keep their old environment: open a new terminal after installing so the
updated `PATH` is picked up.

### File association

GOON registers itself as a handler for `.goon` files, so they appear in the
**Open with** menu and open in `goon.exe` when double-clicked. The installer adds
a `Goon.Script` ProgID (icon, shell command), an `Applications\goon.exe` entry
with `.goon` in its `SupportedTypes`, and an `OpenWithProgids` entry on the
extension. Everything is per-user (`HKCU`) by default and system-wide (`HKLM`)
with `--machine`, which is why the all-users mode needs elevation.

The association is registered on every install, with no option to skip it.
Uninstalling removes the registration only when its shell command still points
at the install being removed, so another GOON copy is left alone.

### Daily update check

The installer also copies `update.goon` next to `goon.exe` and registers a
Windows scheduled task named **Goon Update Check**. It runs once a day, asks the
GitHub API for the latest release (falling back to tags, then `Cargo.toml`), and
shows a notification when a newer version is available. The result is stored in
`%LOCALAPPDATA%\Goon\update-state.json`.

```text
goon update --check          ask GitHub right now
goon update.goon --quiet     the command used by the scheduled task
goon update.goon --json      machine-readable result
```

Uninstalling GOON removes the task and the state file. Use
`--no-update-check` (or uncheck the option in the graphical installer) to skip
the task. Set `GOON_UPDATE_REPO=owner/repo` to point the checker at a fork. The
GitHub repository must be public for the unauthenticated check to work; for a
private repository, set `GOON_UPDATE_TOKEN` (or `GITHUB_TOKEN`) to a token that
can read it.

## Language tour

### Comments

```goon
# Hash comments run to the end of the line.
// Double-slash comments do the same.
/* Block comments
   span several lines. */
```

### Values

GOON has seven kinds of values:

| Type | Examples |
| --- | --- |
| `nil` | `nil`, `null` |
| `boolean` | `true`, `false` |
| `number` | `42`, `3.14`, `1_000_000`, `2.5e3` |
| `string` | `"hello"`, `'world'` |
| `list` | `[1, 2, 3]`, `[]` |
| `map` | `{name: "Ada", age: 36}` |
| `function` | `function(x) { return x; }` |

Numbers are IEEE-754 doubles. Strings are Unicode text and support the escapes
`\n`, `\t`, `\r`, `\0`, `\b`, `\f`, `\\`, `\"`, `\'`, and `\uXXXX` (including
surrogate pairs).

### Variables

```goon
let count = 0;        // mutable
const limit = 10;     // immutable
count += 1;
```

Assigning to a `const` is an error. Blocks create nested scopes, and closures
capture the environment in which they were created.

### Operators

```goon
a + b   a - b   a * b   a / b   a % b
a == b  a != b  a < b   a <= b  a > b  a >= b
not a   -a      +a
a and b   a or b   a && b   a || b
```

`and`, `or`, `not` have the aliases `&&`, `||`, `!`. Logical operators
short-circuit and return one of their operands, not necessarily a boolean.

`+` adds numbers, or concatenates when either side is a string. Comparison
operators work on two numbers or two strings. Equality is structural: lists and
maps are compared element by element, functions by identity.

Only `false` and `nil` are falsy. Every other value, including `0` and `""`, is
truthy.

### Control flow

```goon
if (score >= 90) {
  print("A");
} else if (score >= 80) {
  print("B");
} else {
  print("keep going");
}

while (running) {
  step();
}

for (let i = 0; i < 10; i += 1) {
  print(i);
}

for item in [1, 2, 3] {
  print(item);
}
```

`for ... in` iterates over list elements, string characters, or map keys in
insertion order. `break` and `continue` work in both loop forms.

### Functions

```goon
function add(a, b) {
  return a + b;
}

fn square(x) { return x * x; }        // 'fn' and 'func' are aliases
let double = function(x) { return x * 2; };
```

Functions are values. They can be stored in variables, passed as arguments, and
returned from other functions. Arity is checked strictly. A function without an
explicit `return` produces `nil`. Function declarations are hoisted inside their
block, so they may be used before their textual definition.

```goon
function compose(f, g) {
  return function(x) { return f(g(x)); };
}

function makeCounter(start) {
  let value = start;
  return function() {
    value += 1;
    return value;
  };
}
```

### Lists

```goon
let numbers = [3, 1, 2];
print(numbers[0]);      // 3
print(numbers[-1]);     // 2, negative indices count from the end
numbers[0] = 30;
numbers[len(numbers)] = 4;   // appending at the length
push(numbers, 5);
print(sort(numbers));   // a sorted copy
print(pop(numbers));    // removes and returns the last element
```

Lists are mutable and are shared through references.

### Maps

```goon
let person = {name: "Ada", age: 36};
print(person.name);         // dot access
print(person["age"]);       // index access
person.city = "London";
delete(person, "age");
print(keys(person));        // insertion order is preserved
```

Map keys are strings. Reading a missing key returns `nil`; assigning to a new
key appends it.

### Errors

```goon
error("something went wrong");
assert(answer == 42, "unexpected answer");
```

Errors unwind to the top level and are reported with a file name, line, column,
a source excerpt, and a caret pointing at the problem. When GOON can, it also
adds a `hint:` with a fix or a suggestion — for example a “did you mean?”
for misspelled names, or a reminder to use `==` for comparisons. Runtime errors
inside function calls also show a call stack.

```text
Runtime error in program.goon (line 2, column 7)
  print(mesage);
        ^
  undefined variable 'mesage'
  hint: did you mean 'message'?
```

`error(...)` raises a runtime error; `assert` raises one when its condition is
falsy. Use `try(function() { ... })` to catch runtime errors and handle them as
values:

```goon
let result = try(function() { return 1 / 0; });
if (not result.ok) {
  print("caught:", result.error);
}
```

## Builtins

| Group | Functions |
| --- | --- |
| Output | `print`/`println`, `write`, `writeErr`/`eprint`, `eprintln` |
| Collections | `len`/`size`/`length`, `push`/`append`, `pop`, `insert`, `keys`, `values`, `has`, `delete`, `contains`/`includes`, `sort`, `reverse`, `join`, `indexOf`/`find`, `slice` |
| Conversion | `type`/`typeof`, `str`/`string`, `num`/`number`, `int`/`trunc`, `ord`/`charCode`, `chr`/`fromCharCode`, `jsonParse`, `jsonStringify` |
| Strings | `split`, `replace`, `upper`/`uppercase`, `lower`/`lowercase`, `trim`, `startsWith`, `endsWith` |
| Math | `range`, `abs`, `min`, `max`, `round`, `floor`, `ceil`, `sqrt`, `pow`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `log`, `log2`, `log10`, `exp`, `clamp`, `hypot`, `sign`, `isNaN`, `isFinite`, `random` |
| System / FS | `clock`/`time`, `sleep`, `args`, `exePath`, `scriptPath`, `cwd`, `chdir`/`cd`, `readFile`, `writeFile`, `copyFile`/`cp`, `fileExists`, `readDir`, `mkdir`, `mkdirAll`, `removeFile`/`rm`, `removeDir`/`rmdir`, `rename`/`moveFile`, `getEnv`, `envVars` |
| Process / Net | `exec`/`runCommand`, `httpRequest`/`fetch`, `httpListen`, `httpAccept`, `httpRespond`, `httpClose`, `httpUpgrade`, `wsConnect`, `wsSend`, `wsReceive`, `wsClose` |
| Graphics (2D) | `gfxCreate`/`canvas`, `gfxWidth`, `gfxHeight`, `gfxClear`, `gfxSet`, `gfxGet`, `gfxLine`, `gfxRect`, `gfxFillRect`, `gfxCircle`, `gfxFillCircle`, `gfxSave`, `imageDecode`/`decodeImage` |
| GUI (Win32) | `uiWindow`, `uiWindowStyled`/`uiWindowEx`, `uiTheme`, `uiLabel`, `uiInput`, `uiText`/`uiLog`, `uiCheckbox`, `uiButton`, `uiPanel`, `uiCanvas`, `uiWebview`, `uiProgress`, `uiStyle`, `uiSetText`, `uiGetText`, `uiSetChecked`, `uiChecked`, `uiSetProgress`, `uiSetEnabled`, `uiSetFocus`, `uiSetFont`, `uiClick`, `uiMove`, `uiSetVisible`, `uiSetCursor`, `uiInvalidate`, `uiSetTimer`, `uiStopTimer`, `uiMinimize`, `uiMaximize`, `uiRestore`, `uiContentSize`, `uiScreenSize`, `uiDpi`, `uiClose`, `uiRun`, `uiMessage`, `uiError`, `uiAsk`, `uiChooseFolder`, `uiChooseFile`, `uiSaveFile`, `uiOpenUrl`, `uiSetClipboard`, `uiGetClipboard`, `uiWebviewNavigate`, `uiWebviewHtml`, `uiWebviewEval`, `uiWebviewUrl`, `uiWebviewTitle`, `uiWebviewReady`, `uiWebviewReload`, `uiWebviewBack`, `uiWebviewForward`, `uiWebviewStop`, `uiWebviewFocus`, `uiWebviewMessages`, `micDevices`/`microphoneDevices`, `micStart`, `micStop`, `micLevel`, `micTime`, `micState`, `micCancel` |
| UI drawing | `uiDrawClear`, `uiFillRect`, `uiDrawRect`, `uiFillRoundRect`, `uiDrawRoundRect`, `uiDrawLine`, `uiDrawCircle`, `uiFillCircle`, `uiDrawEllipse`, `uiFillEllipse`, `uiDrawText`, `uiTextSize`, `uiDrawGradient`, `uiDrawImage` |
| Modules | `import`/`require` |
| Permissions | `perm`/`permission`, `permissions`, `ring`, `setRing`, `grant`/`grantPerm`, `revoke`/`revokePerm`, `sandbox`/`dropPrivileges`, `isAdmin`, `requirePerm`/`needPerm` |
| Diagnostics | `error`, `assert`, `try` |
| Hardware | `hardware`/`systemInfo` (CPU, memory, GPUs, displays, keyboard/mouse, audio encoders/decoders, battery) |
| Native code | `nativeCompile`/`jit` (JIT-compiles a straight-line numeric function to x86-64 machine code) |
| Bytecode | `runBytecode` (runs a chunk compiled by GOON, used by `selfhost/compiler.goon`) |

Math constants: `PI`, `E`, `TAU`, `INFINITY`, `NAN`. Ring constants:
`RING_KERNEL` (0), `RING_SYSTEM` (1), `RING_USER` (2), `RING_SANDBOX` (3).

`nativeCompile(function(x) { return x * x + 1; })` JIT-compiles a function whose body is a single numeric expression (parameters, number constants, `+ - * /`, unary minus) into x86-64 machine code and returns a callable function. Anything outside that subset is rejected, and division by zero follows IEEE-754 (`inf`/`NaN`) instead of raising.

`exec(command, [args...])` returns `{ok, status, stdout, stderr}`. `httpRequest(url)` or `httpRequest({url, method, headers, body, timeout})` performs an HTTP/1.1 request and returns `{ok, status, body, headers}` (HTTPS is not built in; use `exec("curl", ...)` for HTTPS). `jsonParse`/`jsonStringify` map JSON objects to GOON maps and arrays to GOON lists.

Graphics: `gfxCreate(width,height,color?)` returns a canvas (`color` = `[r,g,b]`, `[r,g,b,a]`, `"#RRGGBB"`, or number). Drawing primitives: `gfxSet/Get`, `gfxLine`, `gfxRect/gfxFillRect`, `gfxCircle/gfxFillCircle`, `gfxClear`. `gfxSave(canvas, "out.bmp" | "out.ppm")` writes the image.
`imageDecode(bytes)` decodes PNG, JPEG, GIF, BMP or TIFF through the platform
codec (GDI+ on Windows) and returns `{width, height, frames, pixels}` with
`[r,g,b,a]` pixels, or `nil` when no native codec is available. The `png` and
`jpeg` modules use it automatically and fall back to their pure GOON decoders
elsewhere; `gif` keeps its pure decoder, which reproduces animation, delays and
disposal exactly.

GUI: `uiWindow(title, width, height)` opens a native Win32 window and returns a
handle. Add controls with `uiLabel`, `uiInput`, `uiText` (read-only log),
`uiCheckbox`, `uiButton`, `uiPanel`, and `uiProgress`; positions and sizes are
pixels. `uiRun(window, function(event) { ... })` runs the message loop and calls
the handler for each event. The handler returns `true` to keep running and
`false` (after `uiClose`) to stop. `uiChooseFolder`, `uiChooseFile`, and
`uiSaveFile` open native dialogs; `uiMessage`, `uiError`, and `uiAsk` show
message boxes.

Use `uiWindowStyled` (alias `uiWindowEx`) for a themed, frameless window with a
custom title bar. All colors are `"#RRGGBB"` strings, `[r,g,b]` lists, or
`0xRRGGBB` numbers.

```goon
let app = uiWindowStyled("Dashboard", 720, 520, {
  dark: true,
  frameless: true,
  titlebar: true,
  titlebarHeight: 40,
  background: "#0F1115",
  surface: "#171A21",
  foreground: "#F3F4F6",
  muted: "#9CA3AF",
  accent: "#5B8CFF",
  accentText: "#07101F",
  border: "#2A2F3A",
  rounded: true,
  shadow: true,
  center: true,
  minWidth: 480,
  minHeight: 320
});

let title = uiLabel(app, "Dashboard", 24, 20, 400, 32);
uiSetFont(title, "Segoe UI", 16, true, false);

let card = uiPanel(app, "", 16, 70, 688, 180);
uiStyle(card, {background: "#14171E", border: "#262B35", radius: 12});

let run = uiButton(app, "Run", 24, 270, 120, 36);
uiStyle(run, {variant: "primary", radius: 8});

let quiet = uiButton(app, "Cancel", 152, 270, 120, 36);
uiStyle(quiet, {variant: "ghost"});
```

Window options: `dark`, `background`, `surface`, `foreground`, `muted`,
`accent`, `accentText`, `border`, `frameless`, `titlebar`, `titlebarHeight`,
`resizable`, `rounded`, `shadow`, `center`, `minWidth`, `minHeight`, `font`, and
`fontSize`. `uiTheme(window, options)` applies a new theme to an existing
window.

Widget styles: `uiStyle(handle, {background, foreground, accent, border,
radius, borderWidth, variant, align, cursor})`. `variant` is `"primary"`,
`"secondary"`, `"ghost"`, or `"danger"`; `align` is `"left"`, `"center"`, or
`"right"`. `cursor` accepts `"arrow"`, `"hand"`, `"ibeam"`, `"cross"`, `"move"`,
`"sizewe"`, `"sizens"`, `"sizenwse"`, `"sizenesw"`, or `"wait"`.

Events delivered to `uiRun` have `type`, `control`, `x`, `y`, `width`, `height`,
`key`, `delta`, `shift`, `ctrl`, and `alt` fields. Types are `"click"`,
`"doubleclick"`, `"mousedown"`, `"mouseup"`, `"mousemove"`, `"mouseleave"`,
`"wheel"`, `"key"`, `"paint"`, `"resize"`, and `"timer"`. Use `uiSetTimer` and
`uiStopTimer` for animation or polling; the timer id is reported in `event.key`.

For fully custom interfaces, create a `uiCanvas` and draw during its `"paint"`
event. The buffer persists between paints.

```goon
let app = uiWindowStyled("Canvas", 520, 340, {dark: true, frameless: true});
let view = uiCanvas(app, 18, 18, 484, 264);

uiRun(app, function(event) {
  if (event.type == "paint" and event.control == view) {
    uiDrawGradient(view, 0, 0, event.width, event.height, "#141A2E", "#0B0D10", true);
    uiFillRoundRect(view, 24, 24, 220, 96, 14, "#1E2638");
    uiDrawRoundRect(view, 24, 24, 220, 96, 14, "#5B8CFF", 2);
    uiDrawText(view, "GOON canvas", 44, 50, "#F3F4F6", {size: 16, bold: true});
    uiFillCircle(view, 390, 92, 42, "#5B8CFF");
  }
  return true;
});
```

Drawing helpers: `uiDrawClear`, `uiFillRect`, `uiDrawRect`, `uiFillRoundRect`,
`uiDrawRoundRect`, `uiDrawLine`, `uiDrawCircle`, `uiFillCircle`,
`uiDrawEllipse`, `uiFillEllipse`, `uiDrawGradient`, and `uiDrawImage`.
`uiDrawImage(canvas, path, x, y, width?, height?)` loads PNG, JPEG, GIF,
BMP and TIFF files through GDI+ and scales them with high-quality
interpolation (BMP/ICO fall back to the Win32 loader). `uiDrawText(canvas, text, x, y, color, options?)` accepts `font`, `size`,
`bold`, `italic`, `align`, `valign`, `width`, `height`, and `wrap`; it returns
`{width, height}`. `uiTextSize(text, options?)` measures text without drawing.
Colors and fonts are cached, and the toolkit has no external Rust
dependencies. It is Windows-only.

### Embedded webview

`uiWebview(parent, x, y, width, height, background?)` embeds a browser panel.
By default it hosts the MSHTML engine that ships with Windows (no runtime or
extra DLL needed) in IE11 document mode. If a Chromium Embedded Framework (CEF)
runtime is available, the panel uses Chromium instead (see below). The
`desktop` module wraps the builtins:

```goon
let desktop = import("desktop");
let view = desktop.webview(app, 20, 20, 600, 400, {
  html: "<h1>Hello</h1>",
  background: "#0B0D12",
});
desktop.webviewNavigate(view, "https://example.com"); // URL, file or host name
desktop.webviewHtml(view, "<p>New page</p>", nil);
desktop.webviewEval(view, "document.title");          // text, or nil while loading
desktop.webviewState(view);                           // {url, title, ready}
desktop.webviewReload(view);
desktop.webviewBack(view);
desktop.webviewForward(view);
desktop.webviewStop(view);
desktop.webviewFocus(view);
desktop.webviewClose(view);
```

`webviewEval` returns the value of the last expression as text (numbers,
strings and booleans); use `JSON.stringify(...)` to move structured data.
`ready` stays false while the document loads, so poll `webviewState` from a
timer (`event.key` is the timer id) before calling into the page. The view is a
native child window: move and resize it with `uiMove`, hide it with
`uiSetVisible`, and close it with `uiClose`. `base` (a folder or URL) resolves
relative links and assets inside `html`. Elsewhere the UI builtins report that
the interface is only available on Windows, like the rest of the toolkit.

### Chromium backend (CEF)

The webview can run on Chromium through CEF instead of MSHTML. CEF is loaded at
run time, so GOON builds and runs without it; put `libcef.dll`, `chrome_elf.dll`,
the `.pak` files, `icudtl.dat`, `v8_context_snapshot.bin` and `locales/` in one
folder and point to it:

```
set GOON_CEF_PATH=C:\path\to\cef
goon examples/demo_electron.goon
```

A `cef` folder next to `goon.exe` (or the executable folder itself) is also
detected. The runtime is checked against the CEF API version GOON was written
for (CEF 158, API 15800) using its API hash: a different CEF build is refused
with an explicit error instead of being driven with the wrong memory layout,
and the MSHTML view remains available by unsetting `GOON_CEF_PATH`.

Notes:

- 64-bit Windows only; the 32-bit build keeps MSHTML.
- `webviewEval` cannot return a value with CEF: Chromium runs script
  asynchronously, so it returns nil (the script still executes). `webviewState`
  (`url`, `title`, `ready`) works, and so does the Electron-style bridge:
  `webPoll` collects the page's messages through the console, one tick behind.
- CEF itself has no telemetry. To use a privacy-patched Chromium, build CEF
  from that Chromium source and point `GOON_CEF_PATH` at the result; check the
  license of the patches you use.
- The runtime is large (hundreds of MB); it is not bundled with GOON.

### Audio devices and microphone capture

`hardware()` lists the audio devices of the machine under `audio`:

```goon
let hw = import("hardware");
let info = hw.info();
for device in info.audio.output {   // headsets and speakers: decoders
  print(device.name, device.kind, device.role, device.channels);
}
for device in info.audio.input {    // microphones: encoders
  print(device.name, device.formats);
}
print(hw.audioSummary(info));       // "out ... / in ..."
```

Each device has `id`, `name`, `direction` (`"output"` or `"input"`), `role`
(`"decoder"` or `"encoder"`), `kind` (`"headset"`, `"speaker"` or
`"microphone"`), `channels`, `formats` (the wave formats it can play or
record), `manufacturer`, `product`, `version` and `default`; playback devices
also list `controls` (volume, balance, pitch, playback rate). The helpers
`hw.speakers(info)`, `hw.microphones(info)`, `hw.hasMicrophone(info)` and
`hw.hasHeadset(info)` narrow that list.

`micStart(options?)` records 16-bit PCM from a capture device and returns a
recorder handle (`micDevices()` lists the devices). Options: `sampleRate`
(8000..192000, default 44100), `channels` (1..8, default 1), `seconds`
(buffer length, 1..600, default 10) and `device` (an index). The `desktop`
module wraps it (`recordStart` requires its options argument; pass `nil` for
the defaults):

```goon
let desktop = import("desktop");
let audio = import("audio");
let rec = desktop.recordStart({seconds: 5});
let state = desktop.recordState(rec);  // {recording, done, seconds, level, ...}
desktop.recordLevel(rec);              // peak 0..1
desktop.recordTime(rec);               // seconds captured
let clip = desktop.recordStop(rec);    // {sampleRate, channels, bits, samples}
writeFile("voice.wav", audio.encodeWav(clip));
desktop.recordCancel(rec);             // stop and discard
```

`recordState(rec).done` turns true when the buffer is full, so a UI timer can
show a meter and stop automatically. Recording needs the `ui` permission and is
Windows-only; elsewhere the calls report that capture is unavailable.

### Web apps (Electron-style)

`desktop.browser(title, width, height, options)` creates a window whose whole
content is a webview, and `desktop.webRun(host, handler)` drives it with a
two-way bridge, the way Electron pairs a `BrowserWindow` with IPC:

```goon
let desktop = import("desktop");
let host = desktop.browser("App", 900, 600, {html: page});
desktop.webRun(host, function(event) {
  if (event.type == "message" and event.channel == "paste") {
    return desktop.paste();          // the reply reaches goon.invoke()
  }
  if (event.type == "tick") {
    desktop.webSend(host.view, "clock", clock());
  }
  return nil;
});
```

In the page (the bridge is injected automatically into `html`):

```js
goon.send("log", "hello");                     // fire and forget
goon.invoke("paste", null, function (text) {   // request / reply
  console.log(text);
});
goon.on("clock", function (seconds) { /* ... */ });  // from webSend()
```

The handler receives `{type: "ready", url}`, `{type: "message", id, channel,
data}` and `{type: "tick"}` (about every 60 ms); for a message with an `id`, its
return value is sent back to the page callback. `webSend(view, channel, data)`
pushes an event to `goon.on` listeners, `webPoll(view)` drains pending messages,
and `webReply(view, id, value)` answers one manually. The webview follows window
resizes. For pages loaded from a URL or a file, the bridge is installed once the
page finishes loading; `bridgeHtml(html)` and `bridgeScript()` wire up pages you
load yourself with `webview()`.

`range` accepts one to three arguments (`range(stop)`, `range(start, stop)`,
`range(start, stop, step)`). `min` and `max` accept either several numbers or a
single list of numbers. `sort` returns a sorted copy and optionally takes a
comparator function that returns a negative, zero, or positive number. `random()`
returns a number in `[0, 1)`; `random(bound)` returns an integer in `[0, bound)`.

## Permissions and rings

GOON programs run at a **privilege ring** and carry a set of named
**permissions**. Dangerous builtins check those permissions before they run, so
a program can deliberately drop its own authority before executing untrusted
code.

| Ring | Name | Default permissions |
| --- | --- | --- |
| 0 | kernel | everything, including `admin` |
| 1 | system | everything except `admin` (the default) |
| 2 | user | `fs.read`, `fs.write`, `process`, `net`, `env`, `clock`, `exit` |
| 3 | sandbox | `clock`, `exit` |

The permissions are `admin`, `fs.read`, `fs.write`, `process`, `net`, `env`,
`ui`, `gfx`, `clock`, and `exit`. `admin` is special: it is required to move to
a more privileged ring or to grant new permissions. Revoking permissions and
dropping to the sandbox never require `admin`, so a program can always reduce
its own authority.

```goon
print(ring());            // 1 (system)
print(isAdmin());         // false
print(perm("fs.read"));   // true

// Read a configuration file, then stop trusting the rest of the program.
let config = readFile("config.txt");
sandbox();
print(ring());            // 3 (sandbox)

let blocked = try(function() { return readFile("secrets.txt"); });
if (not blocked.ok) {
  print(blocked.error);   // permission denied: 'readFile' requires 'fs.read' ...
}
```

Builtins:

| Builtin | Description |
| --- | --- |
| `perm()` | map with `ring`, `level`, `admin`, and `permissions` |
| `perm(name)` | `true` when every permission in `name` is granted |
| `permissions()` | list of granted permission names |
| `ring()` | current ring number |
| `setRing(n)` | change ring and apply its defaults; climbing needs `admin`, dropping never restores revoked permissions |
| `grant(name)` / `grantPerm(name)` | grant permissions (needs `admin`) |
| `revoke(name)` / `revokePerm(name)` | revoke permissions (always allowed) |
| `sandbox()` / `dropPrivileges()` | drop to ring 3 and its default permissions |
| `isAdmin()` | `true` when `admin` is granted |
| `requirePerm(name)` / `needPerm(name)` | raise a runtime error unless the permissions are granted |

Permission names accept a few aliases (`file`, `read`, `write`, `exec`, `http`,
`gui`, `canvas`, `time`, ...), lists separated by commas, spaces, `|`, or `+`,
and `all`/`*` for everything.

Startup policy is set from the command line, which is the only context allowed
to hand out `admin` without already having it:

```sh
goon --sandbox untrusted.goon              # ring 3
goon --ring 2 --deny net script.goon       # ring 2 without network
goon --admin --allow all tool.goon         # full kernel privileges
```

The REPL exposes the same state through `:perm`, `:ring`, `:admin`, `:sandbox`,
`:grant`, and `:revoke`. The self-hosted interpreter forwards these builtins to
the host runtime, so both engines share the same permission state.

## Standard library

GOON ships a library of plain `.goon` modules in `lib/`. Load one with
`import(name)`, which returns a map of the module's public definitions, or with
an import statement that binds it for you:

```goon
import {collections};
import {padLeft} from "strings";

print(collections.map([1, 2, 3], function(n) { return n * 2; }));
print(padLeft("7", 3));
```

`import {collections};` is sugar for `let collections = import("collections");`
and `import {padLeft} from "strings";` binds one export directly. Both forms
bind a single name per statement, so write one import per line.

Names starting with `_` stay private to the module. A module runs once and is
cached, so its state is shared by every later `import`. Modules are searched
next to the importing module and the running script, in the current directory,
and in `lib/`; an explicit path such as `import("lib/csv.goon")` also works.
Importing needs the `fs.read` permission.

### Multi-file projects

A project is a folder with a `main.goon` entry point and any number of `.goon`
files:

```
myapp/
  main.goon
  ui/window.goon
  ui/button.goon
  models/user.goon
```

```goon
// main.goon
import {make} from "ui/window";
import {greet} from "models/user";

// ui/window.goon: relative imports resolve next to this file
import {render} from "./button";
function make(text) { return render(text); }
```

`import("ui")` loads `ui/index.goon` when it exists, so a folder can be a
package. Run the project with `goon myapp/main.goon`, and build the whole
folder with `goon build myapp/` (see below): every `.goon` file is bundled into
the executable, so imports keep working when it is moved elsewhere.

| Module | Contents |
| --- | --- |
| `collections` | `map`, `filter`, `reject`, `each`, `reduce`, `flatMap`, `flatten`, `unique`, `chunk`, `zip`, `enumerate`, `sum`, `average`, `groupBy`, `partition`, `find`, `findIndex`, `take`, `drop`, `windows`, `count`, `all`, `any`, `minBy`, `maxBy`, `sortBy`, `sort`, `sortWith`, `stableSort`, `includes`, `indexOf`, `slice`, `reverse`, `range`, `concat`, `shuffle`, `repeat`, `fill`, `first`, `last`, `head`, `tail`, `initial` |
| `strings` | `repeat`, `padLeft`, `padRight`, `capitalize`, `title`, `words`, `lines`, `camelCase`, `snakeCase`, `kebabCase`, `stripPrefix`, `stripSuffix`, `truncate`, `escapeHtml`, `charAt`, `countOf`, `reverseString` |
| `math` | `gcd`, `lcm`, `factorial`, `fibonacci`, `isPrime`, `primes`, `divisors`, `lerp`, `mean`, `median`, `variance`, `stddev`, `distance`, `degToRad`, `radToDeg`, `roundTo`, `percent`, `sum`, `product`, `mod`, `clamp`, `sign`, `abs`, `floor`, `ceil`, `trunc`, `sqrt`, `pow`, `exp`, `log`, `sin`, `cos`, `tan`, `atan2`, `min`, `max` |
| `maps` | `merge`, `entries`, `fromEntries`, `pick`, `omit`, `invert`, `mapValues`, `filterKeys`, `getOr`, `deepGet` |
| `sets` | `set`, `toList`, `add`, `remove`, `hasValue`, `size`, `union`, `intersection`, `difference`, `isSubset` |
| `paths` | `joinPath`, `dirname`, `basename`, `extension`, `stem`, `isAbsolute`, `splitPath`, `normalize` |
| `base64` | `base64Encode`, `base64Decode`, `hexEncode`, `hexDecode` |
| `crypto` | `sha256`, `sha1`, `md5`, `hmac`, `randomBytes`, `randomHex`, `constantTimeEqual`, `base64Url`, `unbase64Url`, `xorText`, `xorHex`, `unxorHex`, `caesar`, `rot13`, `vigenere`, `unvigenere` |
| `aes` | `encryptBlock`, `decryptBlock`, `encryptCbc`, `decryptCbc` (AES-128/192/256, CBC with PKCS#7) |
| `hash` | `sha256`, `sha256Bytes`, `sha1`, `sha1Bytes`, `md5`, `md5Bytes`, `hmac`, `hmacSha256`, `crc32`, `adler32`, `fnv1a`, `djb2` |
| `regex` | `test`, `match`, `matchAll`, `replace`, `replaceAll`, `split`, `escape` (literals, classes, groups, alternation, `* + ?`, anchors) |
| `json` | `parse`, `stringify`, `parseSafe`, `clone` |
| `log` | `debug`, `info`, `warn`, `error`, `withLevel`, `withTimestamp`, `jsonLines`, `json` |
| `format` | `sprintf`, `printf`, `pad`, `padEnd`, `currency`, `percent`, `bytes`, `number` |
| `markdown` | `parse`, `render`, `inline` (headings, paragraphs, fenced code, quotes, lists, rules, tables; strong, em, code, links, images, strike) |
| `heap` | `create`, `minHeap`, `maxHeap`, `push`, `pop`, `peek`, `size` |
| `linkedList` | `create`, `push`, `unshift`, `remove`, `each`, `size`, `toList` |
| `tree` | `node`, `insert`, `remove`, `walk`, `depth`, `leaves` |
| `csv` | `parseCsv`, `toCsv` |
| `random` | `randomInt`, `shuffle`, `choice`, `sample`, `weightedChoice`, `uuid4`, `uuid7`, `nanoid`, `nanoidWith` |
| `datetime` | `now`, `dateParts`, `fromParts`, `parse`, `fromIso`, `toIso`, `formatDate`, `formatTime`, `formatDateTime`, `timezone`, `startOf`, `endOf`, `addDays`, `addMonths`, `addYears`, `diff`, `isLeapYear`, `daysInMonth`, `formatDuration` |
| `cli` | `parseArgs`, `usage` |
| `colors` | `hexToRgb`, `rgbToHex`, `mix`, `lighten`, `darken`, `luminance` |
| `url` | `encode`, `decode`, `parseQuery`, `buildQuery`, `parseUrl`, `joinUrl` |
| `semver` | `parse`, `compare`, `format`, `bumpMajor`, `bumpMinor`, `bumpPatch`, `isStable`, `sortVersions` |
| `text` | `normalizeSpace`, `wrap`, `indent`, `dedent`, `slugify`, `levenshtein`, `similarity`, `initials`, `center`, `truncateMiddle`, `pluralize` |
| `table` | `render`, `renderWith`, `markdown`, `markdownWith` |
| `ansi` | `style`, `background`, `rgb`, `bold`, `dim`, `italic`, `underline`, `inverse`, `black`, `red`, `green`, `yellow`, `blue`, `magenta`, `cyan`, `white`, `gray`, `strip` |
| `terminal` | `init`, `deinit`, `enabled`, `setEnabled`, `setAutoreset`, `supportsColor`, `paint`, `foreground`, `background`, `rgb`, `backgroundRgb`, `color256`, `backgroundColor256`, `reset`, `strip`, `success`, `failure`, `warning`, `info`, `heading`, `muted`, `fail`, `clear`, `clearLine`, `moveTo`, `moveUp`, `moveDown`, `moveRight`, `moveLeft`, `hideCursor`, `showCursor`, `saveCursor`, `restoreCursor`, `title`, `bell`, `hyperlink`, `promptText`, `prompt`, `confirm`, `choose`, `spinner`, `spinnerLine` (colorama-style CLI colors and helpers) |
| `validation` | `isBlank`, `isInteger`, `isNumber`, `isHex`, `isEmail`, `isUrl`, `isIdentifier`, `isSlug`, `isHexColor`, `isUuid`, `isCreditCard`, `isIpv4`, `isIpv6`, `isBase64`, `isJson`, `minLength`, `maxLength`, `oneOf`, `missing`, `hasAll` |
| `email` | `parse`, `parseList`, `validate`, `normalize`, `format`, `message`, `envelope`, `smtp`, `send` (strict address checks, MIME messages, SMTP through curl) |
| `db` | `open`, `memory`, `save`, `exec`, `query`, `tables`, `schema` (single-table SQL engine persisted as JSON: CREATE/DROP/INSERT/SELECT/UPDATE/DELETE, WHERE, ORDER BY, LIMIT, aggregates) |
| `worker` | `pool`, `map`, `parallel`, `series`, `retry`, `background`, `debounce`, `throttle` (cooperative workers on the async loop; GOON has no OS threads) |
| `shell` | `exec`, `output`, `status`, `lines`, `shell`, `pipe`, `spawn`, `which`, `allowed` (command execution behind the `process` permission; cmd/sh pipelines, cooperative spawn) |
| `desktop` | `app`, `centered`, `alert`, `showError`, `ask`, `pickFile`, `pickFolder`, `saveFile`, `copy`, `paste`, `openUrl`, `screen`, `dpi`, `minimize`, `maximize`, `restore`, `close`, `center`, `run`, `timer`, `panel`, `field`, `primaryButton`, `secondaryButton`, `ghostButton`, `status`, `checkbox`, `progress`, `textArea`, `badge`, `separator`, `webview`, `webviewNavigate`, `webviewHtml`, `webviewEval`, `webviewState`, `webviewUrl`, `webviewTitle`, `webviewReady`, `webviewReload`, `webviewBack`, `webviewForward`, `webviewStop`, `webviewFocus`, `webviewClose`, `microphone`, `recordStart`, `recordStop`, `recordLevel`, `recordTime`, `recordState`, `recordCancel`, `browser`, `webRun`, `webSend`, `webPoll`, `webReply`, `bridgeScript`, `bridgeHtml`, `column`, `row`, `animator`, `slideIn`, `progressTo`, `countUp`, `typewriter`, `toast` (Win32 desktop apps, layout, embedded webviews, microphone capture, an Electron-style web bridge and timer-based effects) |
| `game` | `rectangle`, `overlap`, `containsPoint`, `distance`, `lerp`, `clamp01`, `approach`, `wrap`, `pingPong`, `smoothStep`, `angleTo`, `circleOverlap`, `hits`, `keyboard`, `run`, `fps`, `camera`, `tilemap`, `tileAt`, `tileIndexAt`, `tileRect`, `animation`, `frameAt`, `linear`, `easeInQuad`, `easeOutQuad`, `easeInOutQuad`, `easeInCubic`, `easeOutCubic`, `easeInOutCubic`, `easeOutBack`, `easeOutElastic`, `tween`, `shake`, `particles`, `particlesWith` (canvas game loop, geometry, easing and particles) |
| `3d` | `vec`, `add`, `sub`, `mul`, `dot`, `cross`, `magnitude`, `normalize`, `lerp`, `color`, `mesh`, `object`, `place`, `scene`, `box`, `cube`, `sphere`, `cylinder`, `cone`, `plane`, `torus`, `pyramid`, `camera`, `project`, `renderUi`, `renderCanvas`, `renderBmp`, `show` (software 3D: triangle meshes, perspective camera, flat-shaded painter's renderer to a window canvas, an offscreen canvas or a BMP file) |
| `grid` | `create`, `fromData`, `width`, `height`, `size`, `index`, `get`, `set`, `contains`, `sample`, `fill`, `clear`, `copyInto`, `clone`, `forEach`, `interior`, `total`, `minimum`, `maximum`, `mean`, `peak`, `addConstant`, `scale`, `addScaled` (2D scalar fields stored as flat lists, with bilinear sampling and statistics) |
| `fields` | `gradient`, `divergence`, `curl`, `laplacian`, `advect`, `boundary` (finite-difference operators and semi-Lagrangian advection for grid fields) |
| `solver` | `jacobi`, `gaussSeidel`, `poisson`, `project`, `projectInto`, `diffuse` (iterative Poisson/Laplace solves, incompressible velocity projection, diffusion) |
| `fieldview` | `viridis`, `inferno`, `magma`, `turbo`, `ice`, `lava`, `grayscale`, `ramp`, `renderCanvas`, `renderUi`, `renderBmp`, `renderChannelsCanvas`, `renderChannelsUi`, `renderChannelsBmp` (colormaps and field rendering to a canvas or BMP) |
| `fluid` | `smoke`, `reset`, `step`, `splat`, `totalDye`, `maxSpeed`, `color`, `renderCanvas`, `renderUi`, `renderBmp`, `show` (2D incompressible Navier-Stokes built from grid/fields/solver/fieldview; interactive window, offscreen canvas or BMP) |
| `pm` | `path`, `config`, `setConfig`, `registries`, `addRegistry`, `list`, `installed`, `info`, `search`, `install`, `remove`, `update`, `pathFor`, `use` (package manager; also available as `goon pm <command>`) |
| `svg` | `document`, `escape`, `attrs`, `empty`, `container`, `rect`, `circle`, `ellipse`, `line`, `path`, `polygon`, `polyline`, `text`, `group`, `defs`, `styleSheet`, `linearGradient`, `verticalGradient`, `points` |
| `ascii` | `bar`, `sparkline`, `progress`, `rule`, `box` |
| `geometry` | `point`, `add`, `subtract`, `scale`, `magnitude`, `normalize`, `dot`, `distance`, `manhattan`, `midpoint`, `lerp`, `angle`, `rotate`, `rotateAround`, `radians`, `degrees`, `rect`, `center`, `containsPoint`, `intersects`, `union`, `circle`, `circleContains`, `polygonArea`, `boundingBox` |
| `image` | `create`, `blank`, `get`, `set`, `fill`, `fillRect`, `drawRect`, `line`, `circle`, `fillCircle`, `gradient`, `resize`, `crop`, `blur`, `rotate`, `flatten`, `toBmp`, `saveBmp`, `toPpm`, `savePpm` |
| `html` | `escape`, `raw`, `text`, `render`, `tag`, `voidTag`, `document`, `documentLang`, `doctype`, `viewport`, `icon`, `link`, `image`, `list`, `table`, `tableWith`, `form`, `input`, `select`, `textarea`, `script`, `inlineScript`, `audio`, `style`, `meta`, `stylesheet`, `classes`, `attrs`, `fragment`, `div`, `span`, `p`, `section`, `header`, `footer`, `main`, `nav`, `article`, `aside`, `h1`, `h2`, `h3`, `h4`, `h5`, `h6`, `ul`, `ol`, `li`, `strong`, `em`, `code`, `pre`, `blockquote`, `label`, `button`, `figure`, `figcaption`, `br`, `hr` |
| `css` | `declarations`, `rule`, `classRule`, `media`, `keyframes`, `variables`, `stylesheet`, `important`, `fontFace`, `importRule`, `cursorImage`, `cursorImageAt`, `cursorRule`, `cursorRuleAt`, `scrollbar`, `scrollbarHidden`, `scrollBehavior`, `scrollSnap`, `minify`, `parse`, `inline`, `hover`, `focus`, `focusVisible`, `active`, `disabled`, `mediaMax`, `mediaMin`, `dark`, `light`, `container`, `supports`, `transitionValue`, `transition`, `transformValue`, `shadow`, `gradient`, `flex`, `grid`, `size`, `reset`, `srOnly`, `animationValue`, `effect`, `fadeIn`, `fadeOut`, `slideUp`, `slideDown`, `slideInLeft`, `slideInRight`, `zoomIn`, `pulse`, `float`, `bounce`, `spin`, `shake`, `glow`, `blink`, `shimmer` |
| `web` | `template`, `urlEncode`, `urlDecode`, `queryString`, `parseQuery`, `slug`, `page`, `pageWithHead`, `meta`, `viewport`, `stylesheetLink`, `script`, `nav`, `inject`, `fromFile`, `bundle`, `build`, `writeSite` |
| `site` | `collect`, `source`, `pack`, `extract`, `find`, `handler`, `serve`, `main` (compile a whole site folder, assets included, into one .goon file that serves or extracts it) |
| `router` | `new`, `match`, `matchQuery`, `params`, `query` |
| `server` | `create`, `listen`, `route`, `get`, `post`, `middleware`, `static`, `staticAt`, `json`, `html`, `text`, `status`, `cors`, `corsWith`, `mimeType` |
| `cookie` | `parse`, `get`, `set`, `setWith`, `clear`, `clearWith`, `sign`, `verify` |
| `session` | `middleware`, `middlewareWith`, `get`, `set`, `clear`, `sign`, `verify` |
| `websocket` | `connect`, `connectWith`, `accept`, `send`, `onMessage`, `listen`, `close` |
| `multipart` | `parse`, `parseBody`, `boundary`, `field`, `file`, `save` |
| `bigint` | `zero`, `fromInt`, `parse`, `toString`, `toNumber`, `compare`, `eq`, `isZero`, `abs`, `neg`, `add`, `sub`, `mul`, `divmod`, `div`, `mod`, `pow`, `gcd` |
| `decimal` | `fromInt`, `fromNumber`, `parse`, `toString`, `toNumber`, `neg`, `abs`, `normalize`, `add`, `sub`, `mul`, `divide`, `div`, `compare`, `eq`, `round`, `format` |
| `rational` | `fromInt`, `fromInts`, `fromDecimal`, `parse`, `toString`, `toNumber`, `toDecimal`, `neg`, `abs`, `inverse`, `add`, `sub`, `mul`, `divide`, `div`, `compare`, `eq` |
| `arena` | `create`, `capacity`, `used`, `remaining`, `stats`, `tryAlloc`, `alloc`, `free`, `reset`, `resetPeak` |
| `memory` | `usage`, `bytes`, `format`, `limit` |
| `scheduler` | `every`, `at`, `cron`, `cancel`, `pending`, `jobs`, `run`, `matches` |
| `js` | `indent`, `onReady`, `query`, `queryAll`, `on`, `onAll`, `delegate`, `text`, `html`, `console`, `fetchJson`, `fetchText`, `media`, `playMedia`, `pauseMedia`, `toggleMedia`, `stopMedia`, `setVolume`, `muteMedia`, `unmuteMedia`, `seekMedia`, `loopMedia`, `onMediaEnded`, `playSound`, `clickSound`, `scrollTo`, `scrollIntoView`, `onScroll`, `scrollProgress`, `style`, `setAttr`, `addClass`, `removeClass`, `toggleClass`, `toggleOnClick`, `show`, `hide`, `removeElement`, `append`, `animate`, `reveal`, `debounce`, `throttle`, `onClick`, `copyText`, `store`, `load`, `forget` |
| `android` | `packagePath`, `manifest`, `activity`, `settingsGradle`, `rootBuildGradle`, `appBuildGradle`, `gradleProperties`, `stringsXml`, `readme`, `scaffold` |
| `testing` | `test`, `describe`, `beforeEach`, `afterEach`, `expect`, `mock`, `spyOn`, `withSnapshots`, `assertEquals`, `assertTrue`, `assertFalse`, `assertNotNil`, `summary`, `exitWithSummary` |
| `algo` | `quickSort`, `mergeSort`, `heapSort`, `binarySearch`, `kmpSearch`, `bfs`, `dfs`, `components`, `dijkstra`, `aStar`, `permutations`, `combinations`, `cartesian` |
| `async` | `resolve`, `reject`, `promise`, `await`, `all`, `race`, `setTimeout`, `setInterval`, `delay`, `pending`, `run` |
| `audio` | `create`, `frames`, `duration`, `encodeWav`, `decodeWav` |
| `bits` | `bitAnd`, `bitOr`, `bitXor`, `bitNot`, `shiftLeft`, `shiftRight`, `popcount`, `toBinary`, `fromBinary` |
| `buffer` | `fromArray`, `toArray`, `fromString`, `toString`, `readU8`, `readU16`, `readU32`, `readU16BE`, `readU32BE`, `writeU8`, `writeU16`, `writeU32`, `writeU16BE`, `writeU32BE`, `slice`, `concat`, `toBase64`, `fromBase64` |
| `compression` | `inflateRaw`, `deflateRaw`, `crc32`, `gzip`, `gunzip` |
| `debug` | `inspect`, `dump`, `trace`, `timer`, `profile`, `benchmark` |
| `dotenv` | `parse`, `load`, `expand` |
| `fs` | `read`, `write`, `append`, `exists`, `list`, `stat`, `mkdir`, `remove`, `copy`, `move`, `readLines`, `tempPath` |
| `graph` | `create`, `createUndirected` |
| `http` | `client`, `withHeaders`, `withTimeout`, `get`, `post`, `request`, `download`, `upload` |
| `i18n` | `pluralCategory`, `interpolate`, `translator`, `formatNumber`, `formatDate` |
| `jpeg` | `decode`, `encode` |
| `lru` | `create` |
| `ml` | `mean`, `zeros`, `ones`, `dot`, `addVectors`, `subtractVectors`, `scaleVector`, `magnitude`, `distance`, `argmax`, `transpose`, `matMul`, `matVec`, `rng`, `shuffleSeeded`, `standardize`, `minMaxScale`, `standardizeColumns`, `oneHot`, `trainTestSplit`, `meanSquaredError`, `meanAbsoluteError`, `r2Score`, `accuracy`, `confusionMatrix`, `classificationReport`, `linearRegression`, `linearRegressionWith`, `sigmoid`, `logisticRegression`, `logisticRegressionWith`, `kNN`, `kNNRegress`, `kMeans`, `kMeansWith`, `gaussianNaiveBayes` |
| `nn` | `sigmoid`, `relu`, `leakyRelu`, `tanh`, `softmax`, `dense`, `denseSeeded`, `network`, `parameters`, `summary`, `predict`, `predictAll`, `predictClass`, `meanSquaredError`, `binaryCrossEntropy`, `categoricalCrossEntropy`, `trainSample`, `fit`, `accuracy`, `evaluate` |
| `pdf` | `create` |
| `png` | `encode`, `decode` |
| `process` | `args`, `cwd`, `exit`, `pid`, `platform`, `env`, `stdin`, `stdout`, `stderr` |
| `queue` | `create` |
| `rl` | `bandit`, `ucbBandit`, `runBandit`, `qLearning`, `sarsa`, `train`, `replayBuffer`, `dqn`, `trainDQN`, `gridWorld` |
| `stack` | `create` |
| `toml` | `parseToml`, `toToml` |
| `trie` | `create` |
| `unicode` | `codePoints`, `fromCodePoints`, `normalize`, `graphemes`, `length` |
| `xml` | `parseXml`, `element`, `toXml`, `toXmlDocument`, `toXmlPretty` |
| `yaml` | `parseYaml`, `toYaml` |

`goon lib/selftest.goon` runs the library self-test on both engines.

### Field simulation

Grid-based simulations (fluids, heat flow, waves, reaction-diffusion) are built
from four small modules instead of one big engine:

- `grid` — 2D scalar fields stored as flat lists: `create`, `get`/`set`,
  `sample` (bilinear), `clone`, iteration (`forEach`/`interior`) and statistics.
- `fields` — finite-difference `gradient`, `divergence`, `curl`, `laplacian`,
  semi-Lagrangian `advect`, and `boundary` wall conditions.
- `solver` — iterative `jacobi`/`gaussSeidel`/`poisson` solves, `project` to make
  a velocity field divergence-free, and `diffuse`.
- `fieldview` — colormaps (`viridis`, `inferno`, ...) and `renderCanvas` /
  `renderUi` / `renderBmp` for scalar fields, plus `renderChannels*` for RGB.

```goon
let grid = import("grid");
let fields = import("fields");
let solver = import("solver");
let view = import("fieldview");

let u = grid.create(64, 64, 0);   // horizontal velocity
let v = grid.create(64, 64, 0);   // vertical velocity
// fill u and v, then make the flow incompressible:
solver.project(u, v, 40);

// Visualise the speed with a colormap.
let speed = grid.create(64, 64, 0);
for y in range(0, 64) {
  for x in range(0, 64) {
    grid.set(speed, x, y,
      abs(grid.get(u, x, y)) + abs(grid.get(v, x, y)));
  }
}
view.renderBmp("speed.bmp", speed, 512, 512, {map: view.inferno});
```

The `fluid` module is a complete example assembled from these blocks (and a
starting point to copy).

### Websites and Android apps

`html`, `css`, `js` and `web` generate static sites entirely in GOON:

```goon
let h = import("html");
let css = import("css");
let web = import("web");

let home = web.pageWithHead("Home", h.tag("h1", nil, h.text("Hello")), [
  web.stylesheetLink("style.css"),
]);
web.writeSite("dir", [
  {path: "index.html", content: home},
  {path: "style.css", content: css.rule("body", {font: "16px sans-serif"})},
]);
```

Native HTML is supported too: `web.bundle` takes raw HTML with optional CSS
and JavaScript and returns the files to write, while `web.inject` adds a
`<style>` and a `<script>` block to an existing HTML document.

```goon
let web = import("web");
let js = import("js");

// HTML only, HTML + CSS, or HTML + CSS + JS.
web.build("site", {
  title: "Hello",
  html: "<button id=\"go\">Click</button><p id=\"out\">waiting</p>",
  css: "#out { font-size: 24px; }",
  js: js.onReady(js.on("#go", "click", "function() { " + js.text("#out", "clicked!") + " }")),
});

// Separate index.html, style.css and app.js instead of inline assets.
web.build("site", {html: "<p>split</p>", inline: false});

// Load an existing page, add assets, write it back.
let page = web.inject(web.fromFile("old.html"), "body { margin: 0; }", "console.log('hi');");
```

A whole site can be compiled into one `.goon` file with `site.pack`. The folder
(HTML, CSS, JS and any `assets/` such as images, sounds or fonts) is embedded as
native GOON data - text as strings, binary files as base64 - and the generated
program serves it or extracts it:

```goon
let site = import("site");
site.pack("public", "mysite.goon", {});   // 3 files -> one .goon
```

```bash
goon mysite.goon                 # serve on http://127.0.0.1:8080
goon mysite.goon --port 3000
goon mysite.goon --host 0.0.0.0
goon mysite.goon --extract out    # write the files back to disk
```

The generated file is ordinary GOON: a `files` list of `{path, encoding,
content}` maps plus `site.main(files, args())`. `site.handler(files)` returns
the request handler if you want to mount the embedded site in your own server.

`android.scaffold(dir, config)` generates a complete Android Studio project
whose UI is a WebView loading `app/src/main/assets/index.html`:

```goon
let android = import("android");
android.scaffold("my-app", {
  name: "MyApp",
  package: "com.example.myapp",
  title: "My App",
  html: "<!DOCTYPE html><h1>Hello from GOON</h1>",
});
```

GOON does not compile the APK itself: open the folder in Android Studio or run
Gradle.

### HTTP servers

`server` serves plain HTTP/1.1 (no TLS) on top of the `httpListen`,
`httpAccept`, `httpRespond` and `httpClose` builtins, one request at a time:

```goon
let server = import("server");

let app = server.create();
app.use(server.cors());
app.use(server.static("public"));
app.get("/", function(request) {
  return server.html("<h1>Hello</h1>");
});
app.get("/users/:id", function(request) {
  return server.json({id: request.params.id, page: request.query.page});
});
app.post("/echo", function(request) {
  let response = server.json({received: request.body});
  response.status = 201;
  return response;
});
app.listen(8080);
```

`listen` accepts a port or `{host, port, quiet, maxRequests}`; the host defaults
to `127.0.0.1`. Handlers return `nil` (404), a string, or a
`{status, headers, body}` map. Middleware is `function(request)` returning `nil`
to continue or a response to stop the chain. `router` exposes the matching
alone: `params("/users/:id", "/users/42")`, `query("?page=2")`, and `new()` for
method-aware dispatch.

`cookie` reads and writes cookies (`parse`, `get`, `set`, `setWith`, `clear`,
`clearWith`) and signs values with `sign`/`verify`. `session` builds on it with
an in-memory store: `app.use(session.middleware("secret"))` exposes
`request.session`, and handlers use `session.get`, `session.set` and
`session.clear`.

`multipart` parses `multipart/form-data` uploads:

```goon
app.post("/upload", function(request) {
  let form = multipart.parse(request);
  let saved = [];
  for part in form.files {
    push(saved, multipart.save(part, "uploads"));  // sanitized file name
  }
  return server.json({fields: form.fields, saved: saved});
});
```

Parts carry `name`, `filename`, `contentType`, `headers`, `size`, exact bytes
in `data`, and a lossy `text`. `save` writes `data` (a byte list) with
`writeFile`, which accepts byte lists as well as strings.

`websocket` speaks RFC 6455 over plain `ws://` (no TLS):

```goon
let ws = import("websocket");

// Client
let socket = ws.connect("ws://127.0.0.1:8080/chat");
socket.onMessage(function(message) { print(message.text); });
socket.send("hello");
socket.listen();   // blocks until the peer closes
socket.close();

// Server, inside a server handler
app.get("/ws", function(request) {
  let socket = ws.accept(request);
  socket.onMessage(function(message) {
    socket.send("echo: " + message.text);
    return true;
  });
  socket.listen();
  return nil;
});
```

### Money and exact numbers

Floats are fine for graphics, not for cents. `decimal` is fixed-point on top
of `bigint`, and `rational` keeps exact fractions:

```goon
let decimal = import("decimal");
let rational = import("rational");

let price = decimal.parse("19.99");
let subtotal = decimal.mul(price, decimal.fromInt(3));    // 59.97
let tax = decimal.mul(subtotal, decimal.parse("0.0825")); // 4.947525
let total = decimal.add(subtotal, tax);
print(decimal.format(total, 2));   // 64.92 across 3 items

print(decimal.toString(decimal.add(decimal.parse("0.1"), decimal.parse("0.2")))); // 0.3

let third = rational.fromInts(1, 3);
print(rational.toString(rational.add(third, rational.fromInts(1, 6)))); // 1/2
print(decimal.toString(rational.toDecimal(third, 4)));                  // 0.3333
```

`bigint` values are `{sign, digits}` with base 10^7 limbs, `decimal` values are
`{units, scale}` (the number is `units / 10^scale`), and `rational` values are
reduced `{num, den}`. Rounds are half away from zero.

### Memory

`memory.usage()` reports the process memory as `{rss, private, peak}` in bytes
(working set on Windows; RSS and peak on Linux; nil where unknown) and
`memory.format(bytes)` prints a size. `arena` is a cooperative byte budget with
first-fit allocation, freeing and reuse:

```goon
let memory = import("memory");
let arena = import("arena");

print(memory.format(memory.usage().rss));   // e.g. 18.4 MB

let pool = arena.create(memory.bytes(8));   // 8 MB budget
let block = arena.alloc(pool, 1024);
print(arena.stats(pool));                   // {capacity, used, remaining, peak, blocks}
arena.free(pool, block);
```

Private memory is capped at 2 GB by default (`goon --max-memory <size>`, `0`
removes it); the arena limits what a program tracks itself (buffers, uploads,
caches).

### Scheduling

`async` drives timers, and `scheduler` adds jobs on top:

```goon
let scheduler = import("scheduler");

let tick = scheduler.every(1000, function() { print("tick"); });
let later = scheduler.at(500, function() { print("later"); });
let alarm = scheduler.at("2026-12-06T18:00:00Z", function() { print("alarm"); });
let digest = scheduler.cron("0 9 * * 1", function() { print("monday 9h"); });

scheduler.run();          // an interval keeps it running
scheduler.cancel(tick);   // stop one (also from its own callback)
```

`every`, `at` and `cron` only register; `run()` drives the loop. `at` takes a
delay in milliseconds or an ISO date, and cron expressions are the usual five
fields in UTC (`*`, `n`, `a-b`, lists and `*/n`) with `matches(expression,
timestamp)` available for testing.

## Self-hosting

`selfhost/goon.goon` is a complete GOON interpreter written in GOON: lexer,
parser, evaluator, environments, and builtins. Run it with the Rust binary:

```sh
goon selfhost/goon.goon examples/fibonacci.goon
goon selfhost/goon.goon examples/collections.goon
```

It accepts the same program arguments:

```sh
goon selfhost/goon.goon my-program.goon alpha beta
```

The self-hosted interpreter passes the same language tour and all bundled
examples as the native engine. Both engines are exercised by the integration
tests.

It also runs itself: `selfhost/bootstrap.goon` executes each example with the
native engine (stage 0), the GOON interpreter (stage 1) and the GOON
interpreter running itself (stage 2), then checks that status, stdout and
stderr are identical at every stage:

```sh
goon selfhost/bootstrap.goon                 # curated examples
goon selfhost/bootstrap.goon my-program.goon # any deterministic script
```

Each stage-2 run is about 400x slower than the native engine, so the check
takes a few minutes. Graphical and interactive examples are skipped.

`selfhost/compiler.goon` is the compiler written in GOON. It reuses the same
lexer and parser, lowers the AST to the bytecode of the native stack VM and
hands the chunk to `runBytecode`, so the compiler is ordinary GOON code running
on a small native core:

```sh
goon selfhost/compiler.goon examples/fibonacci.goon
```

It compiles itself: the first stage compiles the compiler, the second stage is
that compiled compiler compiling itself again, and every stage must print what
the native engine prints:

```sh
goon selfhost/compiler.goon selfhost/compiler.goon examples/fibonacci.goon
goon selfhost/compiler.goon selfhost/compiler.goon selfhost/compiler.goon examples/fibonacci.goon
```

Bootstrap progress:

1. **Native interpreter in Rust** — complete.
2. **Interpreter written in GOON** — complete; it matches the native engine on
   the test suite.
3. **Self-hosted interpreter running itself** — works, and is checked by
   `selfhost/bootstrap.goon`.
4. **Compiler written in GOON** — `selfhost/compiler.goon` compiles the whole
   language to the native VM's bytecode, compiles itself, and runs on the VM.
   A native backend (machine code instead of bytecode) is still planned.

## Project layout

```
Cargo.toml
src/
  main.rs         CLI, REPL, error rendering
  lexer.rs        tokenizer
  parser.rs       recursive-descent parser
  ast.rs          syntax tree
  token.rs        token kinds
  span.rs         source locations
  error.rs        shared error type
  interpreter.rs  tree-walking evaluator
  resolver.rs     static variable resolution (slot annotations)
  vm.rs           bytecode compiler, peephole pass and stack VM
  native.rs       x86-64 JIT for numeric functions
  value.rs        runtime values and environments
  builtins.rs     native functions
tests/
  cli.rs          end-to-end CLI and self-host tests
examples/
  hello.goon  fizzbuzz.goon  fibonacci.goon
  collections.goon  closures.goon  strings.goon
  robust.goon  showcase.goon  mini_os.goon
  ui_gallery.goon  ui_dashboard.goon  goon_os.goon
selfhost/
  goon.goon       interpreter written in GOON
  compiler.goon   compiler written in GOON, targeting the native VM
  bootstrap.goon  stage0/stage1/stage2 comparison check
lib/
  collections.goon  strings.goon  math.goon  maps.goon  sets.goon
  paths.goon  base64.goon  csv.goon  random.goon  datetime.goon
  crypto.goon  aes.goon  hash.goon  regex.goon  json.goon  log.goon
  format.goon  markdown.goon  heap.goon  linkedList.goon  tree.goon  _bits.goon
  cli.goon  colors.goon  url.goon  semver.goon  text.goon
  table.goon  ansi.goon  terminal.goon  validation.goon  svg.goon  ascii.goon
  geometry.goon  image.goon  png.goon  jpeg.goon  gif.goon  audio.goon  kernel.goon
  hardware.goon  os.goon  vfs.goon  html.goon  css.goon
  web.goon  js.goon  android.goon  server.goon  router.goon
  db.goon  email.goon  shell.goon  worker.goon  p2p.goon
  testing.goon  selftest.goon
website/
  build.goon      generates the GOON website with the web library
  dir/            generated HTML and CSS
```

## Design notes

- Tree-walking interpreter for the REPL, plus a bytecode VM (dispatch loop,
  constant folding, superinstructions) for compiled programs, and a baseline
  x86-64 JIT (`nativeCompile`) for straight-line numeric functions. A full
  native compiler is still the last bootstrap milestone.
- Zero external crates.
- Ordered maps implemented as `Vec<(String, Value)>`.
- Lexical scoping with reference-counted environments and closures.
- Structural equality with identity comparison for functions.
- Strict arity for user functions; builtins validate their own arguments.
- Diagnostics are designed to be actionable: errors include a location, a source
  excerpt, a caret, and hints/suggestions when possible.
- The evaluator favors simple, fast paths for common cases (lexical-scope
  lookups, loop bodies without declarations, direct block execution) to keep the
  tree-walker responsive.
- The CLI runs on a large dedicated stack so that deeply recursive programs and
  the self-hosted interpreter have ample room.

## Roadmap

- Self-hosted interpreter runs itself (stage 3).
- Richer diagnostics and stack traces.
- Namespaced exports, re-exports, and package manifests for modules.
- Pattern matching and destructuring.
- A bytecode compiler and VM.
- A native backend and full compiler bootstrap.

## License

MIT.
