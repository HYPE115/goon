# GOON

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

| Format | Contents |
| --- | --- |
| `exe` | Standalone executable (default) |
| `iso` | ISO 9660 data image with the executable, the source, and a readme |
| `zip` | ZIP archive with the same contents |

`--gui` switches the PE subsystem to Windows GUI so no console window opens
(useful with the `ui*` builtins). The ISO image is a data disc, not a bootable
operating system. Imported modules are not bundled: ship the `.goon` files (or a
`lib/` folder) next to the wrapped executable if the program uses `import`.

## Installing

`goon-setup.exe` is a self-contained bootstrapper that embeds the compiler, the
examples, and the self-hosted sources. Running it without options opens the
graphical installer, which is written in GOON (`installer/install.goon`).

```text
goon-setup.exe                         graphical installer (GOON)
goon-setup.exe --gui                   same, explicitly
goon-setup.exe --all --silent          install with PATH + Start Menu + Desktop
goon-setup.exe --machine --all         install for all users (asks for UAC elevation)
goon-setup.exe --dir C:\Goon --path    custom directory
goon-setup.exe --no-associate          leave .goon files unassociated
goon-setup.exe --no-update-check       skip the daily GitHub update check
goon-setup.exe --uninstall --silent    uninstall
```

The graphical installer lets you pick the folder, toggle PATH / Start Menu /
Desktop shortcuts, associate `.goon` files, install for all users, and enable the
daily update check. It is ordinary GOON code: after installing, it is copied next
to `goon.exe` as `install.goon`, so you can read, modify, and rerun it with:

```text
goon install.goon
```

Default locations:

- User install: `%LOCALAPPDATA%\Goon`, user `PATH`, current user's Start Menu and Desktop.
- `--machine` install: `%ProgramFiles%\Goon`, system `PATH` (`HKLM`), common Start Menu
  and Public Desktop. This mode needs administrator rights; the installer requests
  UAC elevation automatically. Only the installer needs elevation, not `goon` itself.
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

Use `--no-associate`, or uncheck **Associate .goon files with GOON** in the
graphical installer, to skip it. Uninstalling removes the registration only when
its shell command still points at the install being removed, so another GOON
copy is left alone.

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
| Process / Net | `exec`/`runCommand`, `httpRequest`/`fetch` |
| Graphics (2D) | `gfxCreate`/`canvas`, `gfxWidth`, `gfxHeight`, `gfxClear`, `gfxSet`, `gfxGet`, `gfxLine`, `gfxRect`, `gfxFillRect`, `gfxCircle`, `gfxFillCircle`, `gfxSave` |
| GUI (Win32) | `uiWindow`, `uiWindowStyled`/`uiWindowEx`, `uiTheme`, `uiLabel`, `uiInput`, `uiText`/`uiLog`, `uiCheckbox`, `uiButton`, `uiPanel`, `uiCanvas`, `uiProgress`, `uiStyle`, `uiSetText`, `uiGetText`, `uiSetChecked`, `uiChecked`, `uiSetProgress`, `uiSetEnabled`, `uiSetFocus`, `uiSetFont`, `uiClick`, `uiMove`, `uiSetVisible`, `uiSetCursor`, `uiInvalidate`, `uiSetTimer`, `uiStopTimer`, `uiMinimize`, `uiMaximize`, `uiRestore`, `uiContentSize`, `uiScreenSize`, `uiDpi`, `uiClose`, `uiRun`, `uiMessage`, `uiError`, `uiAsk`, `uiChooseFolder`, `uiChooseFile`, `uiSaveFile`, `uiOpenUrl`, `uiSetClipboard`, `uiGetClipboard` |
| UI drawing | `uiDrawClear`, `uiFillRect`, `uiDrawRect`, `uiFillRoundRect`, `uiDrawRoundRect`, `uiDrawLine`, `uiDrawCircle`, `uiFillCircle`, `uiDrawEllipse`, `uiFillEllipse`, `uiDrawText`, `uiTextSize`, `uiDrawGradient`, `uiDrawImage` |
| Modules | `import`/`require` |
| Permissions | `perm`/`permission`, `permissions`, `ring`, `setRing`, `grant`/`grantPerm`, `revoke`/`revokePerm`, `sandbox`/`dropPrivileges`, `isAdmin`, `requirePerm`/`needPerm` |
| Diagnostics | `error`, `assert`, `try` |

Math constants: `PI`, `E`, `TAU`, `INFINITY`, `NAN`. Ring constants:
`RING_KERNEL` (0), `RING_SYSTEM` (1), `RING_USER` (2), `RING_SANDBOX` (3).

`exec(command, [args...])` returns `{ok, status, stdout, stderr}`. `httpRequest(url)` or `httpRequest({url, method, headers, body, timeout})` performs an HTTP/1.1 request and returns `{ok, status, body, headers}` (HTTPS is not built in; use `exec("curl", ...)` for HTTPS). `jsonParse`/`jsonStringify` map JSON objects to GOON maps and arrays to GOON lists.

Graphics: `gfxCreate(width,height,color?)` returns a canvas (`color` = `[r,g,b]`, `[r,g,b,a]`, `"#RRGGBB"`, or number). Drawing primitives: `gfxSet/Get`, `gfxLine`, `gfxRect/gfxFillRect`, `gfxCircle/gfxFillCircle`, `gfxClear`. `gfxSave(canvas, "out.bmp" | "out.ppm")` writes the image.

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
`uiDrawEllipse`, `uiFillEllipse`, `uiDrawGradient`, and `uiDrawImage` (BMP
files). `uiDrawText(canvas, text, x, y, color, options?)` accepts `font`, `size`,
`bold`, `italic`, `align`, `valign`, `width`, `height`, and `wrap`; it returns
`{width, height}`. `uiTextSize(text, options?)` measures text without drawing.
Colors and fonts are cached, and the toolkit has no external Rust
dependencies. It is Windows-only.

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
`import(name)`, which returns a map of the module's public definitions:

```goon
let c = import("collections");
let s = import("strings");

print(c.map([1, 2, 3], function(n) { return n * 2; }));
print(s.padLeft("7", 3));
```

Names starting with `_` stay private to the module. A module runs once and is
cached, so its state is shared by every later `import`. Modules are searched
next to the running script, in the current directory, and in `lib/`; an
explicit path such as `import("lib/csv.goon")` also works. Importing needs the
`fs.read` permission.

| Module | Contents |
| --- | --- |
| `collections` | `map`, `filter`, `reject`, `each`, `reduce`, `flatMap`, `flatten`, `unique`, `chunk`, `zip`, `enumerate`, `sum`, `average`, `groupBy`, `partition`, `find`, `findIndex`, `take`, `drop`, `windows`, `count`, `all`, `any`, `minBy`, `maxBy`, `sortBy` |
| `strings` | `repeat`, `padLeft`, `padRight`, `capitalize`, `title`, `words`, `lines`, `camelCase`, `snakeCase`, `kebabCase`, `stripPrefix`, `stripSuffix`, `truncate`, `escapeHtml`, `charAt`, `countOf`, `reverseString` |
| `math` | `gcd`, `lcm`, `factorial`, `fibonacci`, `isPrime`, `primes`, `divisors`, `lerp`, `mean`, `median`, `variance`, `stddev`, `distance`, `degToRad`, `radToDeg`, `roundTo`, `percent` |
| `maps` | `merge`, `entries`, `fromEntries`, `pick`, `omit`, `invert`, `mapValues`, `filterKeys`, `getOr`, `deepGet` |
| `sets` | `set`, `toList`, `add`, `remove`, `hasValue`, `size`, `union`, `intersection`, `difference`, `isSubset` |
| `paths` | `joinPath`, `dirname`, `basename`, `extension`, `stem`, `isAbsolute`, `splitPath`, `normalize` |
| `base64` | `base64Encode`, `base64Decode`, `hexEncode`, `hexDecode` |
| `csv` | `parseCsv`, `toCsv` |
| `random` | `randomInt`, `shuffle`, `choice`, `sample`, `weightedChoice`, `uuid4` |
| `datetime` | `dateParts`, `formatDate`, `formatTime`, `formatDateTime`, `isLeapYear`, `daysInMonth`, `formatDuration` |
| `cli` | `parseArgs`, `usage` |
| `colors` | `hexToRgb`, `rgbToHex`, `mix`, `lighten`, `darken`, `luminance` |
| `url` | `encode`, `decode`, `parseQuery`, `buildQuery`, `parseUrl`, `joinUrl` |
| `semver` | `parse`, `compare`, `format`, `bumpMajor`, `bumpMinor`, `bumpPatch`, `isStable`, `sortVersions` |
| `text` | `normalizeSpace`, `wrap`, `indent`, `dedent`, `slugify`, `levenshtein`, `similarity`, `initials`, `center`, `truncateMiddle`, `pluralize` |
| `table` | `render`, `renderWith`, `markdown`, `markdownWith` |
| `ansi` | `style`, `background`, `rgb`, `bold`, `dim`, `italic`, `underline`, `inverse`, `black`, `red`, `green`, `yellow`, `blue`, `magenta`, `cyan`, `white`, `gray`, `strip` |
| `validation` | `isBlank`, `isInteger`, `isNumber`, `isHex`, `isEmail`, `isUrl`, `isIdentifier`, `minLength`, `maxLength`, `oneOf`, `missing`, `hasAll` |
| `svg` | `document`, `escape`, `attrs`, `empty`, `container`, `rect`, `circle`, `ellipse`, `line`, `path`, `polygon`, `polyline`, `text`, `group`, `defs`, `styleSheet`, `linearGradient`, `verticalGradient`, `points` |
| `ascii` | `bar`, `sparkline`, `progress`, `rule`, `box` |
| `geometry` | `point`, `add`, `subtract`, `scale`, `magnitude`, `normalize`, `dot`, `distance`, `manhattan`, `midpoint`, `lerp`, `angle`, `rotate`, `rotateAround`, `radians`, `degrees`, `rect`, `center`, `containsPoint`, `intersects`, `union`, `circle`, `circleContains`, `polygonArea`, `boundingBox` |
| `image` | `create`, `blank`, `get`, `set`, `fill`, `fillRect`, `drawRect`, `line`, `circle`, `fillCircle`, `gradient`, `toPpm`, `savePpm` |
| `testing` | `test`, `assertEquals`, `assertTrue`, `assertFalse`, `assertNotNil`, `summary`, `exitWithSummary` |

`goon lib/selftest.goon` runs the library self-test on both engines.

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

Bootstrap progress:

1. **Native interpreter in Rust** — complete.
2. **Interpreter written in GOON** — complete; it runs itself under the Rust
   engine and matches the native engine on the test suite.
3. **Self-hosted interpreter running itself** — the next milestone.
4. **Native compiler and full bootstrap** — planned.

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
  value.rs        runtime values and environments
  builtins.rs     native functions
tests/
  cli.rs          end-to-end CLI and self-host tests
examples/
  hello.goon  fizzbuzz.goon  fibonacci.goon
  collections.goon  closures.goon  strings.goon
  robust.goon  showcase.goon  mini_os.goon
  ui_gallery.goon  ui_dashboard.goon
selfhost/
  goon.goon       interpreter written in GOON
lib/
  collections.goon  strings.goon  math.goon  maps.goon  sets.goon
  paths.goon  base64.goon  csv.goon  random.goon  datetime.goon
  cli.goon  colors.goon  url.goon  semver.goon  text.goon
  table.goon  ansi.goon  validation.goon  svg.goon  ascii.goon
  geometry.goon  image.goon
  testing.goon  selftest.goon
```

## Design notes

- Tree-walking interpreter, not a bytecode VM or native code generator (yet).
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
