use std::cell::RefCell;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::GoonError;
use crate::interpreter::Interpreter;
use crate::permissions::{
    self, names_from_bits, Permissions, CLOCK, ENV, EXIT, FS_READ, FS_WRITE, GFX, MAX_RING, NET,
    PROCESS, UI,
};
use crate::span::Span;
use crate::ui::{ButtonVariant, StyleOverrides, TextAlign, TextStyle, TextVAlign, WindowOptions};
use crate::value::{
    deep_equal, format_number, format_value, truthy, type_name, Env, NativeFunction, Value,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeKind {
    Print,
    Write,
    WriteErr,
    Eprintln,
    Input,
    Len,
    Push,
    Pop,
    Insert,
    Keys,
    Values,
    Has,
    Delete,
    Contains,
    TypeOf,
    Str,
    Num,
    Int,
    Range,
    Sort,
    Reverse,
    Join,
    Split,
    IndexOf,
    Slice,
    Replace,
    Upper,
    Lower,
    Trim,
    StartsWith,
    EndsWith,
    Ord,
    Chr,
    Abs,
    Min,
    Max,
    Round,
    Floor,
    Ceil,
    Sqrt,
    Pow,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Atan2,
    Log,
    Log2,
    Log10,
    Exp,
    Clamp,
    Hypot,
    Sign,
    IsNaN,
    IsFinite,
    Random,
    Clock,
    Sleep,
    Error,
    Assert,
    Try,
    Args,
    ReadFile,
    WriteFile,
    FileExists,
    ReadDir,
    Mkdir,
    MkdirAll,
    RemoveFile,
    RemoveDir,
    Rename,
    Cwd,
    Chdir,
    GetEnv,
    EnvVars,
    Exec,
    JsonParse,
    JsonStringify,
    HttpRequest,
    GfxCreate,
    GfxWidth,
    GfxHeight,
    GfxClear,
    GfxSet,
    GfxGet,
    GfxLine,
    GfxRect,
    GfxFillRect,
    GfxCircle,
    GfxFillCircle,
    GfxSave,
    CopyFile,
    ExePath,
    ScriptPath,
    UiWindow,
    UiLabel,
    UiInput,
    UiLog,
    UiCheckbox,
    UiButton,
    UiProgress,
    UiSetText,
    UiGetText,
    UiSetChecked,
    UiChecked,
    UiSetProgress,
    UiSetEnabled,
    UiSetFocus,
    UiClick,
    UiClose,
    UiRun,
    UiMessage,
    UiError,
    UiAsk,
    UiChooseFolder,
    UiWindowStyled,
    UiTheme,
    UiPanel,
    UiCanvas,
    UiStyle,
    UiSetFont,
    UiMove,
    UiSetVisible,
    UiSetCursor,
    UiInvalidate,
    UiSetTimer,
    UiStopTimer,
    UiMinimize,
    UiMaximize,
    UiRestore,
    UiContentSize,
    UiScreenSize,
    UiDpi,
    UiChooseFile,
    UiSaveFile,
    UiOpenUrl,
    UiSetClipboard,
    UiGetClipboard,
    UiDrawClear,
    UiFillRect,
    UiDrawRect,
    UiFillRoundRect,
    UiDrawRoundRect,
    UiDrawLine,
    UiDrawCircle,
    UiFillCircle,
    UiDrawEllipse,
    UiFillEllipse,
    UiDrawText,
    UiTextSize,
    UiDrawGradient,
    UiDrawImage,
    Import,
    Perm,
    Permissions,
    Ring,
    SetRing,
    Grant,
    Revoke,
    Sandbox,
    IsAdmin,
    RequirePerm,
    Exit,
}

pub fn install(globals: &Env) {
    let define = |names: &[&str], kind: NativeKind| {
        let native = Rc::new(NativeFunction {
            name: names[0].to_string(),
            kind,
        });
        for name in names {
            globals.define(*name, Value::Native(native.clone()), false);
        }
    };

    define(&["print", "println"], NativeKind::Print);
    define(&["write"], NativeKind::Write);
    define(&["writeErr", "eprint"], NativeKind::WriteErr);
    define(&["eprintln"], NativeKind::Eprintln);
    define(&["input", "readLine"], NativeKind::Input);

    define(&["len", "size", "length"], NativeKind::Len);
    define(&["push", "append"], NativeKind::Push);
    define(&["pop"], NativeKind::Pop);
    define(&["insert"], NativeKind::Insert);
    define(&["keys"], NativeKind::Keys);
    define(&["values"], NativeKind::Values);
    define(&["has"], NativeKind::Has);
    define(&["delete"], NativeKind::Delete);
    define(&["contains", "includes"], NativeKind::Contains);

    define(&["type", "typeof"], NativeKind::TypeOf);
    define(&["str", "string"], NativeKind::Str);
    define(&["num", "number"], NativeKind::Num);
    define(&["int", "trunc"], NativeKind::Int);
    define(&["range"], NativeKind::Range);

    define(&["sort"], NativeKind::Sort);
    define(&["reverse"], NativeKind::Reverse);
    define(&["join"], NativeKind::Join);
    define(&["split"], NativeKind::Split);
    define(&["indexOf", "find"], NativeKind::IndexOf);
    define(&["slice"], NativeKind::Slice);
    define(&["replace"], NativeKind::Replace);
    define(&["upper", "uppercase"], NativeKind::Upper);
    define(&["lower", "lowercase"], NativeKind::Lower);
    define(&["trim"], NativeKind::Trim);
    define(&["startsWith"], NativeKind::StartsWith);
    define(&["endsWith"], NativeKind::EndsWith);
    define(&["ord", "charCode"], NativeKind::Ord);
    define(&["chr", "fromCharCode"], NativeKind::Chr);

    define(&["abs"], NativeKind::Abs);
    define(&["min"], NativeKind::Min);
    define(&["max"], NativeKind::Max);
    define(&["round"], NativeKind::Round);
    define(&["floor"], NativeKind::Floor);
    define(&["ceil"], NativeKind::Ceil);
    define(&["sqrt"], NativeKind::Sqrt);
    define(&["pow"], NativeKind::Pow);
    define(&["sin"], NativeKind::Sin);
    define(&["cos"], NativeKind::Cos);
    define(&["tan"], NativeKind::Tan);
    define(&["asin"], NativeKind::Asin);
    define(&["acos"], NativeKind::Acos);
    define(&["atan"], NativeKind::Atan);
    define(&["atan2"], NativeKind::Atan2);
    define(&["log"], NativeKind::Log);
    define(&["log2"], NativeKind::Log2);
    define(&["log10"], NativeKind::Log10);
    define(&["exp"], NativeKind::Exp);
    define(&["clamp"], NativeKind::Clamp);
    define(&["hypot"], NativeKind::Hypot);
    define(&["sign"], NativeKind::Sign);
    define(&["isNaN"], NativeKind::IsNaN);
    define(&["isFinite"], NativeKind::IsFinite);
    define(&["random"], NativeKind::Random);
    define(&["clock", "time"], NativeKind::Clock);
    define(&["sleep"], NativeKind::Sleep);

    define(&["error"], NativeKind::Error);
    define(&["assert"], NativeKind::Assert);
    define(&["try"], NativeKind::Try);
    define(&["args"], NativeKind::Args);
    define(&["readFile"], NativeKind::ReadFile);
    define(&["writeFile"], NativeKind::WriteFile);
    define(&["fileExists"], NativeKind::FileExists);
    define(&["readDir"], NativeKind::ReadDir);
    define(&["mkdir"], NativeKind::Mkdir);
    define(&["mkdirAll"], NativeKind::MkdirAll);
    define(&["removeFile", "rm"], NativeKind::RemoveFile);
    define(&["removeDir", "rmdir"], NativeKind::RemoveDir);
    define(&["rename", "moveFile"], NativeKind::Rename);
    define(&["cwd"], NativeKind::Cwd);
    define(&["chdir", "cd"], NativeKind::Chdir);
    define(&["getEnv"], NativeKind::GetEnv);
    define(&["envVars"], NativeKind::EnvVars);
    define(&["exec", "runCommand"], NativeKind::Exec);
    define(&["jsonParse"], NativeKind::JsonParse);
    define(&["jsonStringify"], NativeKind::JsonStringify);
    define(&["httpRequest", "fetch"], NativeKind::HttpRequest);
    define(&["gfxCreate", "canvas"], NativeKind::GfxCreate);
    define(&["gfxWidth"], NativeKind::GfxWidth);
    define(&["gfxHeight"], NativeKind::GfxHeight);
    define(&["gfxClear"], NativeKind::GfxClear);
    define(&["gfxSet"], NativeKind::GfxSet);
    define(&["gfxGet"], NativeKind::GfxGet);
    define(&["gfxLine"], NativeKind::GfxLine);
    define(&["gfxRect"], NativeKind::GfxRect);
    define(&["gfxFillRect"], NativeKind::GfxFillRect);
    define(&["gfxCircle"], NativeKind::GfxCircle);
    define(&["gfxFillCircle"], NativeKind::GfxFillCircle);
    define(&["gfxSave"], NativeKind::GfxSave);

    define(&["copyFile", "cp"], NativeKind::CopyFile);
    define(&["exePath", "executablePath"], NativeKind::ExePath);
    define(&["scriptPath", "sourcePath"], NativeKind::ScriptPath);

    define(&["uiWindow"], NativeKind::UiWindow);
    define(&["uiLabel"], NativeKind::UiLabel);
    define(&["uiInput"], NativeKind::UiInput);
    define(&["uiText", "uiLog"], NativeKind::UiLog);
    define(&["uiCheckbox"], NativeKind::UiCheckbox);
    define(&["uiButton"], NativeKind::UiButton);
    define(&["uiProgress"], NativeKind::UiProgress);
    define(&["uiSetText"], NativeKind::UiSetText);
    define(&["uiGetText"], NativeKind::UiGetText);
    define(&["uiSetChecked"], NativeKind::UiSetChecked);
    define(&["uiChecked"], NativeKind::UiChecked);
    define(&["uiSetProgress"], NativeKind::UiSetProgress);
    define(&["uiSetEnabled"], NativeKind::UiSetEnabled);
    define(&["uiSetFocus"], NativeKind::UiSetFocus);
    define(&["uiClick"], NativeKind::UiClick);
    define(&["uiClose"], NativeKind::UiClose);
    define(&["uiRun"], NativeKind::UiRun);
    define(&["uiMessage"], NativeKind::UiMessage);
    define(&["uiError"], NativeKind::UiError);
    define(&["uiAsk"], NativeKind::UiAsk);
    define(&["uiChooseFolder"], NativeKind::UiChooseFolder);

    define(
        &["uiWindowStyled", "uiWindowEx"],
        NativeKind::UiWindowStyled,
    );
    define(&["uiTheme"], NativeKind::UiTheme);
    define(&["uiPanel"], NativeKind::UiPanel);
    define(&["uiCanvas"], NativeKind::UiCanvas);
    define(&["uiStyle"], NativeKind::UiStyle);
    define(&["uiSetFont"], NativeKind::UiSetFont);
    define(&["uiMove"], NativeKind::UiMove);
    define(&["uiSetVisible"], NativeKind::UiSetVisible);
    define(&["uiSetCursor"], NativeKind::UiSetCursor);
    define(&["uiInvalidate"], NativeKind::UiInvalidate);
    define(&["uiSetTimer"], NativeKind::UiSetTimer);
    define(&["uiStopTimer"], NativeKind::UiStopTimer);
    define(&["uiMinimize"], NativeKind::UiMinimize);
    define(&["uiMaximize"], NativeKind::UiMaximize);
    define(&["uiRestore"], NativeKind::UiRestore);
    define(&["uiContentSize"], NativeKind::UiContentSize);
    define(&["uiScreenSize"], NativeKind::UiScreenSize);
    define(&["uiDpi"], NativeKind::UiDpi);
    define(&["uiChooseFile"], NativeKind::UiChooseFile);
    define(&["uiSaveFile"], NativeKind::UiSaveFile);
    define(&["uiOpenUrl"], NativeKind::UiOpenUrl);
    define(&["uiSetClipboard"], NativeKind::UiSetClipboard);
    define(&["uiGetClipboard"], NativeKind::UiGetClipboard);

    define(&["uiDrawClear"], NativeKind::UiDrawClear);
    define(&["uiFillRect"], NativeKind::UiFillRect);
    define(&["uiDrawRect"], NativeKind::UiDrawRect);
    define(&["uiFillRoundRect"], NativeKind::UiFillRoundRect);
    define(&["uiDrawRoundRect"], NativeKind::UiDrawRoundRect);
    define(&["uiDrawLine"], NativeKind::UiDrawLine);
    define(&["uiDrawCircle"], NativeKind::UiDrawCircle);
    define(&["uiFillCircle"], NativeKind::UiFillCircle);
    define(&["uiDrawEllipse"], NativeKind::UiDrawEllipse);
    define(&["uiFillEllipse"], NativeKind::UiFillEllipse);
    define(&["uiDrawText"], NativeKind::UiDrawText);
    define(&["uiTextSize"], NativeKind::UiTextSize);
    define(&["uiDrawGradient"], NativeKind::UiDrawGradient);
    define(&["uiDrawImage"], NativeKind::UiDrawImage);

    define(&["exit"], NativeKind::Exit);

    // Modules.
    define(&["import", "require"], NativeKind::Import);

    // Permissions and privilege rings.
    define(&["perm", "permission"], NativeKind::Perm);
    define(&["permissions"], NativeKind::Permissions);
    define(&["ring"], NativeKind::Ring);
    define(&["setRing"], NativeKind::SetRing);
    define(&["grant", "grantPerm"], NativeKind::Grant);
    define(&["revoke", "revokePerm"], NativeKind::Revoke);
    define(&["sandbox", "dropPrivileges"], NativeKind::Sandbox);
    define(&["isAdmin"], NativeKind::IsAdmin);
    define(&["requirePerm", "needPerm"], NativeKind::RequirePerm);

    globals.define("RING_KERNEL", Value::Number(0.0), false);
    globals.define("RING_SYSTEM", Value::Number(1.0), false);
    globals.define("RING_USER", Value::Number(2.0), false);
    globals.define("RING_SANDBOX", Value::Number(3.0), false);

    globals.define("PI", Value::Number(std::f64::consts::PI), false);
    globals.define("E", Value::Number(std::f64::consts::E), false);
    globals.define("TAU", Value::Number(std::f64::consts::TAU), false);
    globals.define("INFINITY", Value::Number(f64::INFINITY), false);
    globals.define("NAN", Value::Number(f64::NAN), false);
}

pub fn call(
    interp: &mut Interpreter,
    native: &Rc<NativeFunction>,
    args: Vec<Value>,
    span: Span,
) -> Result<Value, GoonError> {
    use NativeKind::*;

    let name = native.name.as_str();
    let required = required_permissions(native.kind);
    if required != 0 && !interp.permissions.has_all(required) {
        return Err(permission_denied(name, required, &interp.permissions));
    }
    match native.kind {
        Print => {
            let text = args.iter().map(format_value).collect::<Vec<_>>().join(" ");
            println!("{}", text);
            Ok(Value::Nil)
        }
        Write => {
            let text = args.iter().map(format_value).collect::<Vec<_>>().join("");
            write_stdout(&text);
            Ok(Value::Nil)
        }
        WriteErr => {
            let text = args.iter().map(format_value).collect::<Vec<_>>().join("");
            write_stderr(&text);
            Ok(Value::Nil)
        }
        Eprintln => {
            let text = args.iter().map(format_value).collect::<Vec<_>>().join(" ");
            write_stderr(&format!("{}\n", text));
            Ok(Value::Nil)
        }

        Len => {
            exact(name, &args, 1)?;
            match &args[0] {
                Value::String(text) => Ok(Value::Number(text.chars().count() as f64)),
                Value::List(list) => Ok(Value::Number(list.borrow().len() as f64)),
                Value::Map(map) => Ok(Value::Number(map.borrow().len() as f64)),
                other => Err(expected(name, "a string, list or map", other)),
            }
        }
        Push => {
            at_least(name, &args, 1)?;
            let list = list_arg(name, &args, 0)?;
            let mut list = list.borrow_mut();
            for value in args.iter().skip(1) {
                list.push(value.clone());
            }
            Ok(Value::Nil)
        }
        Pop => {
            exact(name, &args, 1)?;
            let list = list_arg(name, &args, 0)?;
            let value = list.borrow_mut().pop().unwrap_or(Value::Nil);
            Ok(value)
        }
        Insert => {
            exact(name, &args, 3)?;
            let list = list_arg(name, &args, 0)?;
            let index = integer_arg(name, &args, 1)?;
            let mut list = list.borrow_mut();
            let len = list.len() as i64;
            let index = if index < 0 { len + index } else { index };
            if index < 0 || index > len {
                return Err(error(format!(
                    "'{}' index {} is out of bounds for a list of length {}",
                    name, index, len
                )));
            }
            list.insert(index as usize, args[2].clone());
            Ok(Value::Nil)
        }
        Keys => {
            exact(name, &args, 1)?;
            let map = map_arg(name, &args, 0)?;
            let keys = map.borrow().keys();
            Ok(Value::list(keys.into_iter().map(Value::string).collect()))
        }
        Values => {
            exact(name, &args, 1)?;
            let map = map_arg(name, &args, 0)?;
            let values = map.borrow().values();
            Ok(Value::list(values))
        }
        Has => {
            exact(name, &args, 2)?;
            let map = map_arg(name, &args, 0)?;
            let key = string_arg(name, &args, 1)?;
            let present = map.borrow().contains_key(&key);
            Ok(Value::Bool(present))
        }
        Delete => {
            exact(name, &args, 2)?;
            let map = map_arg(name, &args, 0)?;
            let key = string_arg(name, &args, 1)?;
            let value = map.borrow_mut().remove(&key).unwrap_or(Value::Nil);
            Ok(value)
        }
        Contains => {
            exact(name, &args, 2)?;
            match &args[0] {
                Value::String(haystack) => {
                    let needle = string_arg(name, &args, 1)?;
                    Ok(Value::Bool(haystack.contains(&needle)))
                }
                Value::List(list) => {
                    let list = list.borrow();
                    Ok(Value::Bool(
                        list.iter().any(|value| deep_equal(value, &args[1])),
                    ))
                }
                Value::Map(map) => {
                    let key = string_arg(name, &args, 1)?;
                    let present = map.borrow().contains_key(&key);
                    Ok(Value::Bool(present))
                }
                other => Err(expected(name, "a string, list or map", other)),
            }
        }

        TypeOf => {
            exact(name, &args, 1)?;
            Ok(Value::string(type_name(&args[0])))
        }
        Str => {
            exact(name, &args, 1)?;
            Ok(Value::string(format_value(&args[0])))
        }
        Num => {
            exact(name, &args, 1)?;
            let value = match &args[0] {
                Value::Number(number) => *number,
                Value::Bool(value) => {
                    if *value {
                        1.0
                    } else {
                        0.0
                    }
                }
                Value::String(text) => {
                    let trimmed = text.trim();
                    if trimmed.is_empty() {
                        0.0
                    } else {
                        trimmed
                            .parse::<f64>()
                            .map_err(|_| error(format!("cannot convert '{}' to a number", text)))?
                    }
                }
                Value::Nil => 0.0,
                other => return Err(expected(name, "a number, string or boolean", other)),
            };
            Ok(Value::Number(value))
        }
        Int => {
            exact(name, &args, 1)?;
            let number = number_arg(name, &args, 0)?;
            Ok(Value::Number(number.trunc()))
        }
        Range => {
            if args.is_empty() || args.len() > 3 {
                return Err(error(format!(
                    "'{}' expects 1 to 3 arguments, got {}",
                    name,
                    args.len()
                )));
            }
            let (start, end, step) = match args.len() {
                1 => (0.0, number_value(name, &args[0])?, 1.0),
                2 => (
                    number_value(name, &args[0])?,
                    number_value(name, &args[1])?,
                    1.0,
                ),
                _ => (
                    number_value(name, &args[0])?,
                    number_value(name, &args[1])?,
                    number_value(name, &args[2])?,
                ),
            };
            if step == 0.0 {
                return Err(error(format!("'{}' step cannot be zero", name)));
            }
            let mut values = Vec::new();
            let mut current = start;
            while if step > 0.0 {
                current < end
            } else {
                current > end
            } {
                values.push(Value::Number(current));
                if values.len() > 10_000_000 {
                    return Err(error(format!("'{}' produced too many values", name)));
                }
                current += step;
            }
            Ok(Value::list(values))
        }

        Sort => {
            if args.is_empty() || args.len() > 2 {
                return Err(error(format!(
                    "'{}' expects 1 or 2 arguments, got {}",
                    name,
                    args.len()
                )));
            }
            let list = list_arg(name, &args, 0)?;
            let mut values = list.borrow().clone();
            let comparator = args.get(1).cloned();
            if let Some(comparator) = &comparator {
                if !matches!(comparator, Value::Function(_) | Value::Native(_)) {
                    return Err(expected(name, "a function as comparator", comparator));
                }
            }

            for i in 1..values.len() {
                let mut j = i;
                while j > 0 {
                    let order = match &comparator {
                        Some(comparator) => {
                            let result = interp.call_value(
                                comparator.clone(),
                                vec![values[j - 1].clone(), values[j].clone()],
                                span,
                            )?;
                            match result {
                                Value::Number(number) if number < 0.0 => -1,
                                Value::Number(number) if number > 0.0 => 1,
                                Value::Number(_) => 0,
                                other => {
                                    return Err(expected(name, "a number from comparator", &other))
                                }
                            }
                        }
                        None => compare_default(name, &values[j - 1], &values[j])?,
                    };
                    if order <= 0 {
                        break;
                    }
                    values.swap(j - 1, j);
                    j -= 1;
                }
            }
            Ok(Value::list(values))
        }
        Reverse => {
            exact(name, &args, 1)?;
            match &args[0] {
                Value::String(text) => Ok(Value::string(text.chars().rev().collect::<String>())),
                Value::List(list) => {
                    let mut values = list.borrow().clone();
                    values.reverse();
                    Ok(Value::list(values))
                }
                other => Err(expected(name, "a string or list", other)),
            }
        }
        Join => {
            if args.is_empty() || args.len() > 2 {
                return Err(error(format!(
                    "'{}' expects 1 or 2 arguments, got {}",
                    name,
                    args.len()
                )));
            }
            let list = list_arg(name, &args, 0)?;
            let separator = if args.len() == 2 {
                string_arg(name, &args, 1)?
            } else {
                ",".to_string()
            };
            let text = list
                .borrow()
                .iter()
                .map(format_value)
                .collect::<Vec<_>>()
                .join(&separator);
            Ok(Value::string(text))
        }
        Split => {
            exact(name, &args, 2)?;
            let text = string_arg(name, &args, 0)?;
            let separator = string_arg(name, &args, 1)?;
            let parts: Vec<Value> = if separator.is_empty() {
                text.chars()
                    .map(|ch| Value::string(ch.to_string()))
                    .collect()
            } else {
                text.split(&separator).map(Value::string).collect()
            };
            Ok(Value::list(parts))
        }
        IndexOf => {
            exact(name, &args, 2)?;
            match &args[0] {
                Value::String(haystack) => {
                    let needle = string_arg(name, &args, 1)?;
                    let index = if needle.is_empty() {
                        Some(0)
                    } else {
                        haystack
                            .find(&needle)
                            .map(|byte_index| haystack[..byte_index].chars().count())
                    };
                    Ok(Value::Number(index.map(|i| i as f64).unwrap_or(-1.0)))
                }
                Value::List(list) => {
                    let list = list.borrow();
                    let found = list
                        .iter()
                        .position(|value| deep_equal(value, &args[1]))
                        .map(|i| i as f64)
                        .unwrap_or(-1.0);
                    Ok(Value::Number(found))
                }
                other => Err(expected(name, "a string or list", other)),
            }
        }
        Slice => {
            if args.len() < 2 || args.len() > 3 {
                return Err(error(format!(
                    "'{}' expects 2 or 3 arguments, got {}",
                    name,
                    args.len()
                )));
            }
            let start = integer_arg(name, &args, 1)?;
            let end = if args.len() == 3 {
                Some(integer_arg(name, &args, 2)?)
            } else {
                None
            };
            match &args[0] {
                Value::String(text) => {
                    let chars: Vec<char> = text.chars().collect();
                    let (start, end) = slice_bounds(chars.len(), start, end);
                    Ok(Value::string(chars[start..end].iter().collect::<String>()))
                }
                Value::List(list) => {
                    let list = list.borrow();
                    let (start, end) = slice_bounds(list.len(), start, end);
                    Ok(Value::list(list[start..end].to_vec()))
                }
                other => Err(expected(name, "a string or list", other)),
            }
        }
        Replace => {
            exact(name, &args, 3)?;
            let text = string_arg(name, &args, 0)?;
            let from = string_arg(name, &args, 1)?;
            let to = string_arg(name, &args, 2)?;
            Ok(Value::string(text.replace(&from, &to)))
        }
        Upper => {
            exact(name, &args, 1)?;
            let text = string_arg(name, &args, 0)?;
            Ok(Value::string(text.to_uppercase()))
        }
        Lower => {
            exact(name, &args, 1)?;
            let text = string_arg(name, &args, 0)?;
            Ok(Value::string(text.to_lowercase()))
        }
        Trim => {
            exact(name, &args, 1)?;
            let text = string_arg(name, &args, 0)?;
            Ok(Value::string(text.trim().to_string()))
        }
        StartsWith => {
            exact(name, &args, 2)?;
            let text = string_arg(name, &args, 0)?;
            let prefix = string_arg(name, &args, 1)?;
            Ok(Value::Bool(text.starts_with(&prefix)))
        }
        EndsWith => {
            exact(name, &args, 2)?;
            let text = string_arg(name, &args, 0)?;
            let suffix = string_arg(name, &args, 1)?;
            Ok(Value::Bool(text.ends_with(&suffix)))
        }
        Ord => {
            if args.is_empty() || args.len() > 2 {
                return Err(error(format!(
                    "'{}' expects 1 or 2 arguments, got {}",
                    name,
                    args.len()
                )));
            }
            let text = string_arg(name, &args, 0)?;
            let chars: Vec<char> = text.chars().collect();
            if chars.is_empty() {
                return Err(error(format!("'{}' cannot read an empty string", name)));
            }
            let index = if args.len() == 2 {
                integer_arg(name, &args, 1)?
            } else {
                0
            };
            let index = if index < 0 {
                chars.len() as i64 + index
            } else {
                index
            };
            if index < 0 || index >= chars.len() as i64 {
                return Err(error(format!(
                    "'{}' index {} is out of bounds for a string of length {}",
                    name,
                    index,
                    chars.len()
                )));
            }
            Ok(Value::Number(chars[index as usize] as u32 as f64))
        }
        Chr => {
            exact(name, &args, 1)?;
            let code = integer_arg(name, &args, 0)?;
            let code = u32::try_from(code)
                .map_err(|_| error(format!("'{}' expects a valid Unicode code point", name)))?;
            match char::from_u32(code) {
                Some(ch) => Ok(Value::string(ch.to_string())),
                None => Err(error(format!(
                    "'{}' expects a valid Unicode code point, got {}",
                    name, code
                ))),
            }
        }

        Abs => {
            exact(name, &args, 1)?;
            Ok(Value::Number(number_arg(name, &args, 0)?.abs()))
        }
        Min | Max => {
            at_least(name, &args, 1)?;
            let values: Vec<Value> = if args.len() == 1 {
                match &args[0] {
                    Value::List(list) => list.borrow().clone(),
                    Value::Number(_) => vec![args[0].clone()],
                    other => return Err(expected(name, "a number or list of numbers", other)),
                }
            } else {
                args.clone()
            };
            if values.is_empty() {
                return Err(error(format!("'{}' expects at least one number", name)));
            }
            let mut best = number_value(name, &values[0])?;
            for value in &values[1..] {
                let number = number_value(name, value)?;
                if (native.kind == Min && number < best) || (native.kind == Max && number > best) {
                    best = number;
                }
            }
            Ok(Value::Number(best))
        }
        Round => {
            exact(name, &args, 1)?;
            let number = number_arg(name, &args, 0)?;
            Ok(Value::Number(if number.is_finite() {
                (number + 0.5).floor()
            } else {
                number
            }))
        }
        Floor => {
            exact(name, &args, 1)?;
            Ok(Value::Number(number_arg(name, &args, 0)?.floor()))
        }
        Ceil => {
            exact(name, &args, 1)?;
            Ok(Value::Number(number_arg(name, &args, 0)?.ceil()))
        }
        Sqrt => {
            exact(name, &args, 1)?;
            Ok(Value::Number(number_arg(name, &args, 0)?.sqrt()))
        }
        Pow => {
            exact(name, &args, 2)?;
            let base = number_arg(name, &args, 0)?;
            let exponent = number_arg(name, &args, 1)?;
            Ok(Value::Number(base.powf(exponent)))
        }
        Sin => {
            exact(name, &args, 1)?;
            Ok(Value::Number(number_arg(name, &args, 0)?.sin()))
        }
        Cos => {
            exact(name, &args, 1)?;
            Ok(Value::Number(number_arg(name, &args, 0)?.cos()))
        }
        Tan => {
            exact(name, &args, 1)?;
            Ok(Value::Number(number_arg(name, &args, 0)?.tan()))
        }
        Asin => {
            exact(name, &args, 1)?;
            Ok(Value::Number(number_arg(name, &args, 0)?.asin()))
        }
        Acos => {
            exact(name, &args, 1)?;
            Ok(Value::Number(number_arg(name, &args, 0)?.acos()))
        }
        Atan => {
            exact(name, &args, 1)?;
            Ok(Value::Number(number_arg(name, &args, 0)?.atan()))
        }
        Atan2 => {
            exact(name, &args, 2)?;
            let y = number_arg(name, &args, 0)?;
            let x = number_arg(name, &args, 1)?;
            Ok(Value::Number(y.atan2(x)))
        }
        Log => {
            exact(name, &args, 1)?;
            Ok(Value::Number(number_arg(name, &args, 0)?.ln()))
        }
        Log2 => {
            exact(name, &args, 1)?;
            Ok(Value::Number(number_arg(name, &args, 0)?.log2()))
        }
        Log10 => {
            exact(name, &args, 1)?;
            Ok(Value::Number(number_arg(name, &args, 0)?.log10()))
        }
        Exp => {
            exact(name, &args, 1)?;
            Ok(Value::Number(number_arg(name, &args, 0)?.exp()))
        }
        Clamp => {
            exact(name, &args, 3)?;
            let value = number_arg(name, &args, 0)?;
            let min_v = number_arg(name, &args, 1)?;
            let max_v = number_arg(name, &args, 2)?;
            if min_v > max_v {
                return Err(error(format!("'{}' expects min <= max", name)));
            }
            Ok(Value::Number(value.clamp(min_v, max_v)))
        }
        Hypot => {
            exact(name, &args, 2)?;
            let x = number_arg(name, &args, 0)?;
            let y = number_arg(name, &args, 1)?;
            Ok(Value::Number(x.hypot(y)))
        }
        Sign => {
            exact(name, &args, 1)?;
            let n = number_arg(name, &args, 0)?;
            let sign = if n.is_nan() {
                f64::NAN
            } else if n == 0.0 {
                0.0
            } else if n > 0.0 {
                1.0
            } else {
                -1.0
            };
            Ok(Value::Number(sign))
        }
        IsNaN => {
            exact(name, &args, 1)?;
            Ok(Value::Bool(match &args[0] {
                Value::Number(n) => n.is_nan(),
                _ => false,
            }))
        }
        IsFinite => {
            exact(name, &args, 1)?;
            Ok(Value::Bool(match &args[0] {
                Value::Number(n) => n.is_finite(),
                _ => false,
            }))
        }
        Random => {
            if args.len() > 1 {
                return Err(error(format!(
                    "'{}' expects 0 or 1 arguments, got {}",
                    name,
                    args.len()
                )));
            }
            if args.is_empty() {
                Ok(Value::Number(interp.next_random()))
            } else {
                let bound = number_arg(name, &args, 0)?;
                Ok(Value::Number(interp.random_below(bound)))
            }
        }
        Clock => {
            exact(name, &args, 0)?;
            let millis = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_millis() as f64)
                .unwrap_or(0.0);
            Ok(Value::Number(millis))
        }
        Sleep => {
            exact(name, &args, 1)?;
            let ms = number_arg(name, &args, 0)?;
            if ms < 0.0 || !ms.is_finite() {
                return Err(error(format!(
                    "'{}' expects a non-negative finite number of milliseconds",
                    name
                )));
            }
            std::thread::sleep(std::time::Duration::from_millis(ms as u64));
            Ok(Value::Nil)
        }

        Error => {
            exact(name, &args, 1)?;
            Err(error(format_value(&args[0])))
        }
        Assert => {
            if args.is_empty() || args.len() > 2 {
                return Err(error(format!(
                    "'{}' expects 1 or 2 arguments, got {}",
                    name,
                    args.len()
                )));
            }
            if truthy(&args[0]) {
                Ok(Value::Nil)
            } else {
                let message = if args.len() == 2 {
                    format_value(&args[1])
                } else {
                    "assertion failed".to_string()
                };
                Err(error(message))
            }
        }
        Try => {
            exact(name, &args, 1)?;
            let callee = args[0].clone();
            if !matches!(callee, Value::Function(_) | Value::Native(_)) {
                return Err(expected(name, "a function", &callee));
            }
            match interp.call_value(callee, Vec::new(), span) {
                Ok(value) => {
                    let mut result = crate::value::MapData::new();
                    result.set("ok".to_string(), Value::Bool(true));
                    result.set("value".to_string(), value);
                    Ok(Value::map(result))
                }
                Err(err) => match err.kind {
                    crate::error::ErrorKind::Exit(_) => Err(err),
                    _ => {
                        let mut result = crate::value::MapData::new();
                        result.set("ok".to_string(), Value::Bool(false));
                        result.set("error".to_string(), Value::string(err.message));
                        let kind = match err.kind {
                            crate::error::ErrorKind::Lex => "lex",
                            crate::error::ErrorKind::Syntax => "syntax",
                            crate::error::ErrorKind::Runtime => "runtime",
                            crate::error::ErrorKind::Exit(_) => "exit",
                        };
                        result.set("kind".to_string(), Value::string(kind));
                        Ok(Value::map(result))
                    }
                },
            }
        }
        Args => {
            exact(name, &args, 0)?;
            Ok(Value::list(
                interp.args.iter().cloned().map(Value::string).collect(),
            ))
        }
        Input => {
            if args.len() > 1 {
                return Err(error(format!(
                    "'{}' expects 0 or 1 arguments, got {}",
                    name,
                    args.len()
                )));
            }
            if args.len() == 1 {
                let prompt = format_value(&args[0]);
                write_stdout(&prompt);
            }
            use std::io::BufRead;
            let stdin = std::io::stdin();
            let mut line = String::new();
            let bytes = stdin
                .lock()
                .read_line(&mut line)
                .map_err(|e| error(format!("cannot read input: {}", e)))?;
            if bytes == 0 {
                Ok(Value::Nil)
            } else {
                while line.ends_with('\n') || line.ends_with('\r') {
                    line.pop();
                }
                Ok(Value::string(line))
            }
        }
        ReadFile => {
            exact(name, &args, 1)?;
            let path = string_arg(name, &args, 0)?;
            fs::read_to_string(&path)
                .map(Value::string)
                .map_err(|problem| error(format!("cannot read '{}': {}", path, problem)))
        }
        WriteFile => {
            exact(name, &args, 2)?;
            let path = string_arg(name, &args, 0)?;
            let content = match &args[1] {
                Value::String(text) => (**text).clone(),
                other => format_value(other),
            };
            fs::write(&path, content)
                .map(|_| Value::Nil)
                .map_err(|problem| error(format!("cannot write '{}': {}", path, problem)))
        }
        FileExists => {
            exact(name, &args, 1)?;
            let path = string_arg(name, &args, 0)?;
            Ok(Value::Bool(Path::new(&path).exists()))
        }
        ReadDir => {
            exact(name, &args, 1)?;
            let path = string_arg(name, &args, 0)?;
            let entries = fs::read_dir(&path)
                .map_err(|e| error(format!("cannot read directory '{}': {}", path, e)))?;
            let mut items = Vec::new();
            for entry in entries {
                let entry =
                    entry.map_err(|e| error(format!("cannot read directory '{}': {}", path, e)))?;
                let name = entry.file_name().to_string_lossy().into_owned();
                let meta = entry.metadata().ok();
                let mut map = crate::value::MapData::new();
                map.set("name".to_string(), Value::string(name));
                map.set(
                    "isDir".to_string(),
                    Value::Bool(meta.as_ref().map(|m| m.is_dir()).unwrap_or(false)),
                );
                map.set(
                    "isFile".to_string(),
                    Value::Bool(meta.as_ref().map(|m| m.is_file()).unwrap_or(false)),
                );
                map.set(
                    "size".to_string(),
                    Value::Number(meta.as_ref().map(|m| m.len() as f64).unwrap_or(0.0)),
                );
                items.push(Value::map(map));
            }
            Ok(Value::list(items))
        }
        Mkdir => {
            exact(name, &args, 1)?;
            let path = string_arg(name, &args, 0)?;
            fs::create_dir(&path)
                .map(|_| Value::Nil)
                .map_err(|e| error(format!("cannot create directory '{}': {}", path, e)))
        }
        MkdirAll => {
            exact(name, &args, 1)?;
            let path = string_arg(name, &args, 0)?;
            fs::create_dir_all(&path)
                .map(|_| Value::Nil)
                .map_err(|e| error(format!("cannot create directory '{}': {}", path, e)))
        }
        RemoveFile => {
            exact(name, &args, 1)?;
            let path = string_arg(name, &args, 0)?;
            fs::remove_file(&path)
                .map(|_| Value::Nil)
                .map_err(|e| error(format!("cannot remove file '{}': {}", path, e)))
        }
        RemoveDir => {
            exact(name, &args, 1)?;
            let path = string_arg(name, &args, 0)?;
            fs::remove_dir_all(&path)
                .map(|_| Value::Nil)
                .map_err(|e| error(format!("cannot remove directory '{}': {}", path, e)))
        }
        Rename => {
            exact(name, &args, 2)?;
            let from = string_arg(name, &args, 0)?;
            let to = string_arg(name, &args, 1)?;
            fs::rename(&from, &to)
                .map(|_| Value::Nil)
                .map_err(|e| error(format!("cannot rename '{}' to '{}': {}", from, to, e)))
        }
        Cwd => {
            exact(name, &args, 0)?;
            std::env::current_dir()
                .map(|p| Value::string(p.to_string_lossy().into_owned()))
                .map_err(|e| error(format!("cannot get current directory: {}", e)))
        }
        Chdir => {
            exact(name, &args, 1)?;
            let path = string_arg(name, &args, 0)?;
            std::env::set_current_dir(&path)
                .map(|_| Value::Nil)
                .map_err(|e| error(format!("cannot change directory to '{}': {}", path, e)))
        }
        GetEnv => {
            exact(name, &args, 1)?;
            let key = string_arg(name, &args, 0)?;
            match std::env::var(&key) {
                Ok(val) => Ok(Value::string(val)),
                Err(_) => Ok(Value::Nil),
            }
        }
        EnvVars => {
            exact(name, &args, 0)?;
            let mut map = crate::value::MapData::new();
            for (k, v) in std::env::vars() {
                map.set(k, Value::string(v));
            }
            Ok(Value::map(map))
        }
        Exec => {
            if args.is_empty() || args.len() > 2 {
                return Err(error(format!(
                    "'{}' expects 1 or 2 arguments, got {}",
                    name,
                    args.len()
                )));
            }
            let command = string_arg(name, &args, 0)?;
            let cmd_args: Vec<String> = if args.len() == 2 {
                match &args[1] {
                    Value::List(list) => list.borrow().iter().map(format_value).collect(),
                    other => return Err(expected(name, "a list of arguments", other)),
                }
            } else {
                Vec::new()
            };
            let output = std::process::Command::new(&command)
                .args(&cmd_args)
                .output()
                .map_err(|e| error(format!("cannot execute '{}': {}", command, e)))?;
            let mut map = crate::value::MapData::new();
            map.set("ok".to_string(), Value::Bool(output.status.success()));
            map.set(
                "status".to_string(),
                Value::Number(output.status.code().unwrap_or(-1) as f64),
            );
            map.set(
                "stdout".to_string(),
                Value::string(String::from_utf8_lossy(&output.stdout).into_owned()),
            );
            map.set(
                "stderr".to_string(),
                Value::string(String::from_utf8_lossy(&output.stderr).into_owned()),
            );
            Ok(Value::map(map))
        }
        JsonParse => {
            exact(name, &args, 1)?;
            let text = string_arg(name, &args, 0)?;
            json_parse(&text).map_err(|e| error(format!("'{}': {}", name, e)))
        }
        JsonStringify => {
            if args.is_empty() || args.len() > 2 {
                return Err(error(format!(
                    "'{}' expects 1 or 2 arguments, got {}",
                    name,
                    args.len()
                )));
            }
            let pretty = if args.len() == 2 {
                truthy(&args[1])
            } else {
                false
            };
            Ok(Value::string(json_stringify(&args[0], pretty)))
        }
        HttpRequest => {
            if args.is_empty() || args.len() > 2 {
                return Err(error(format!(
                    "'{}' expects 1 or 2 arguments, got {}",
                    name,
                    args.len()
                )));
            }
            http_request(name, &args)
        }
        GfxCreate => {
            if args.len() < 2 || args.len() > 3 {
                return Err(error(format!(
                    "'{}' expects 2 or 3 arguments (width, height, color?)",
                    name
                )));
            }
            let w = integer_arg(name, &args, 0)?;
            let h = integer_arg(name, &args, 1)?;
            if !(1..=4096).contains(&w) || !(1..=4096).contains(&h) {
                return Err(error(format!(
                    "'{}' expects width/height between 1 and 4096",
                    name
                )));
            }
            let (r, g, b, a) = if args.len() == 3 {
                parse_color(name, &args[2])?
            } else {
                (0, 0, 0, 255)
            };
            Ok(Value::Canvas(Rc::new(RefCell::new(
                crate::value::CanvasData::new(w as usize, h as usize, r, g, b, a),
            ))))
        }
        GfxWidth => {
            exact(name, &args, 1)?;
            let c = canvas_arg(name, &args, 0)?;
            let w = c.borrow().width as f64;
            Ok(Value::Number(w))
        }
        GfxHeight => {
            exact(name, &args, 1)?;
            let c = canvas_arg(name, &args, 0)?;
            let h = c.borrow().height as f64;
            Ok(Value::Number(h))
        }
        GfxClear => {
            if args.is_empty() || args.len() > 2 {
                return Err(error(format!(
                    "'{}' expects 1 or 2 arguments (canvas, color?)",
                    name
                )));
            }
            let c = canvas_arg(name, &args, 0)?;
            let (r, g, b, a) = if args.len() == 2 {
                parse_color(name, &args[1])?
            } else {
                (0, 0, 0, 255)
            };
            let mut c = c.borrow_mut();
            for px in c.pixels.as_chunks_mut::<4>().0.iter_mut() {
                px[0] = r;
                px[1] = g;
                px[2] = b;
                px[3] = a;
            }
            Ok(Value::Nil)
        }
        GfxSet => {
            exact(name, &args, 4)?;
            let c = canvas_arg(name, &args, 0)?;
            let x = integer_arg(name, &args, 1)?;
            let y = integer_arg(name, &args, 2)?;
            let (r, g, b, a) = parse_color(name, &args[3])?;
            c.borrow_mut().set_pixel(x, y, r, g, b, a);
            Ok(Value::Nil)
        }
        GfxGet => {
            exact(name, &args, 3)?;
            let c = canvas_arg(name, &args, 0)?;
            let x = integer_arg(name, &args, 1)?;
            let y = integer_arg(name, &args, 2)?;
            let p = c.borrow().get_pixel(x, y).unwrap_or((0, 0, 0, 0));
            Ok(Value::list(vec![
                Value::Number(p.0 as f64),
                Value::Number(p.1 as f64),
                Value::Number(p.2 as f64),
                Value::Number(p.3 as f64),
            ]))
        }
        GfxLine => {
            exact(name, &args, 6)?;
            let c = canvas_arg(name, &args, 0)?;
            let x0 = integer_arg(name, &args, 1)?;
            let y0 = integer_arg(name, &args, 2)?;
            let x1 = integer_arg(name, &args, 3)?;
            let y1 = integer_arg(name, &args, 4)?;
            let (r, g, b, a) = parse_color(name, &args[5])?;
            draw_line(&mut c.borrow_mut(), x0, y0, x1, y1, r, g, b, a);
            Ok(Value::Nil)
        }
        GfxRect => {
            exact(name, &args, 6)?;
            let c = canvas_arg(name, &args, 0)?;
            let x = integer_arg(name, &args, 1)?;
            let y = integer_arg(name, &args, 2)?;
            let w = integer_arg(name, &args, 3)?;
            let h = integer_arg(name, &args, 4)?;
            let (r, g, b, a) = parse_color(name, &args[5])?;
            draw_rect(&mut c.borrow_mut(), x, y, w, h, r, g, b, a, false);
            Ok(Value::Nil)
        }
        GfxFillRect => {
            exact(name, &args, 6)?;
            let c = canvas_arg(name, &args, 0)?;
            let x = integer_arg(name, &args, 1)?;
            let y = integer_arg(name, &args, 2)?;
            let w = integer_arg(name, &args, 3)?;
            let h = integer_arg(name, &args, 4)?;
            let (r, g, b, a) = parse_color(name, &args[5])?;
            draw_rect(&mut c.borrow_mut(), x, y, w, h, r, g, b, a, true);
            Ok(Value::Nil)
        }
        GfxCircle => {
            exact(name, &args, 5)?;
            let c = canvas_arg(name, &args, 0)?;
            let cx = integer_arg(name, &args, 1)?;
            let cy = integer_arg(name, &args, 2)?;
            let radius = integer_arg(name, &args, 3)?;
            let (r, g, b, a) = parse_color(name, &args[4])?;
            draw_circle(&mut c.borrow_mut(), cx, cy, radius, r, g, b, a, false);
            Ok(Value::Nil)
        }
        GfxFillCircle => {
            exact(name, &args, 5)?;
            let c = canvas_arg(name, &args, 0)?;
            let cx = integer_arg(name, &args, 1)?;
            let cy = integer_arg(name, &args, 2)?;
            let radius = integer_arg(name, &args, 3)?;
            let (r, g, b, a) = parse_color(name, &args[4])?;
            draw_circle(&mut c.borrow_mut(), cx, cy, radius, r, g, b, a, true);
            Ok(Value::Nil)
        }
        GfxSave => {
            exact(name, &args, 2)?;
            let c = canvas_arg(name, &args, 0)?;
            let path = string_arg(name, &args, 1)?;
            save_canvas(&c.borrow(), &path).map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        CopyFile => {
            exact(name, &args, 2)?;
            let source = string_arg(name, &args, 0)?;
            let destination = string_arg(name, &args, 1)?;
            fs::copy(&source, &destination)
                .map(|_| Value::Nil)
                .map_err(|e| {
                    error(format!(
                        "cannot copy '{}' to '{}': {}",
                        source, destination, e
                    ))
                })
        }
        ExePath => {
            exact(name, &args, 0)?;
            std::env::current_exe()
                .map(|path| Value::string(path.to_string_lossy().into_owned()))
                .map_err(|e| error(format!("cannot locate the running executable: {}", e)))
        }
        ScriptPath => {
            exact(name, &args, 0)?;
            Ok(interp
                .script
                .as_ref()
                .map(|path| Value::string(path.clone()))
                .unwrap_or(Value::Nil))
        }
        UiWindow => {
            exact(name, &args, 3)?;
            let title = string_arg(name, &args, 0)?;
            let width = integer_arg(name, &args, 1)? as i32;
            let height = integer_arg(name, &args, 2)? as i32;
            let hwnd = crate::ui::create_window(&title, width, height)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Number(hwnd as f64))
        }
        UiLabel => {
            let (hwnd, text, x, y, w, h) = ui_place_args(name, &args)?;
            let handle = crate::ui::add_label(hwnd, &text, x, y, w, h)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Number(handle as f64))
        }
        UiInput => {
            let (hwnd, text, x, y, w, h) = ui_place_args(name, &args)?;
            let handle = crate::ui::add_input(hwnd, &text, x, y, w, h)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Number(handle as f64))
        }
        UiLog => {
            let (hwnd, text, x, y, w, h) = ui_place_args(name, &args)?;
            let handle = crate::ui::add_log(hwnd, &text, x, y, w, h)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Number(handle as f64))
        }
        UiCheckbox => {
            exact(name, &args, 7)?;
            let hwnd = ui_handle(name, &args, 0)?;
            let text = string_arg(name, &args, 1)?;
            let checked = truthy(&args[2]);
            let x = integer_arg(name, &args, 3)? as i32;
            let y = integer_arg(name, &args, 4)? as i32;
            let w = integer_arg(name, &args, 5)? as i32;
            let h = integer_arg(name, &args, 6)? as i32;
            let handle = crate::ui::add_checkbox(hwnd, &text, checked, x, y, w, h)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Number(handle as f64))
        }
        UiButton => {
            let (hwnd, text, x, y, w, h) = ui_place_args(name, &args)?;
            let handle = crate::ui::add_button(hwnd, &text, x, y, w, h)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Number(handle as f64))
        }
        UiProgress => {
            exact(name, &args, 5)?;
            let hwnd = ui_handle(name, &args, 0)?;
            let x = coordinate_arg(name, &args, 1)?;
            let y = coordinate_arg(name, &args, 2)?;
            let w = coordinate_arg(name, &args, 3)?;
            let h = coordinate_arg(name, &args, 4)?;
            let handle = crate::ui::add_progress(hwnd, x, y, w, h)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Number(handle as f64))
        }
        UiSetText => {
            exact(name, &args, 2)?;
            let handle = ui_handle(name, &args, 0)?;
            let text = string_arg(name, &args, 1)?;
            crate::ui::set_text(handle, &text).map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiGetText => {
            exact(name, &args, 1)?;
            let handle = ui_handle(name, &args, 0)?;
            crate::ui::get_text(handle)
                .map(Value::string)
                .map_err(|e| error(format!("'{}': {}", name, e)))
        }
        UiSetChecked => {
            exact(name, &args, 2)?;
            let handle = ui_handle(name, &args, 0)?;
            crate::ui::set_checked(handle, truthy(&args[1]));
            Ok(Value::Nil)
        }
        UiChecked => {
            exact(name, &args, 1)?;
            let handle = ui_handle(name, &args, 0)?;
            Ok(Value::Bool(crate::ui::is_checked(handle)))
        }
        UiSetProgress => {
            exact(name, &args, 2)?;
            let handle = ui_handle(name, &args, 0)?;
            crate::ui::set_progress(handle, integer_arg(name, &args, 1)?);
            Ok(Value::Nil)
        }
        UiSetEnabled => {
            exact(name, &args, 2)?;
            let handle = ui_handle(name, &args, 0)?;
            crate::ui::set_enabled(handle, truthy(&args[1]));
            Ok(Value::Nil)
        }
        UiSetFocus => {
            exact(name, &args, 1)?;
            let handle = ui_handle(name, &args, 0)?;
            crate::ui::set_focus(handle);
            Ok(Value::Nil)
        }
        UiClick => {
            exact(name, &args, 1)?;
            let handle = ui_handle(name, &args, 0)?;
            crate::ui::click(handle);
            Ok(Value::Nil)
        }
        UiClose => {
            exact(name, &args, 1)?;
            let handle = ui_handle(name, &args, 0)?;
            crate::ui::close_window(handle);
            Ok(Value::Nil)
        }
        UiRun => {
            exact(name, &args, 2)?;
            let hwnd = ui_handle(name, &args, 0)?;
            let callback = args[1].clone();
            if !matches!(callback, Value::Function(_) | Value::Native(_)) {
                return Err(expected(name, "a function", &callback));
            }
            if !crate::ui::is_window(hwnd) {
                return Err(error(format!(
                    "'{}': the window handle is no longer valid",
                    name
                )));
            }
            crate::ui::run_loop(hwnd, |event| {
                let mut map = crate::value::MapData::new();
                map.set("type".to_string(), Value::string(event.kind.name()));
                map.set("control".to_string(), Value::Number(event.control as f64));
                map.set("x".to_string(), Value::Number(event.x as f64));
                map.set("y".to_string(), Value::Number(event.y as f64));
                map.set("width".to_string(), Value::Number(event.width as f64));
                map.set("height".to_string(), Value::Number(event.height as f64));
                map.set("key".to_string(), Value::Number(event.key as f64));
                map.set("delta".to_string(), Value::Number(event.delta as f64));
                map.set("shift".to_string(), Value::Bool(event.shift));
                map.set("ctrl".to_string(), Value::Bool(event.ctrl));
                map.set("alt".to_string(), Value::Bool(event.alt));
                let result = interp.call_value(callback.clone(), vec![Value::map(map)], span)?;
                Ok(truthy(&result))
            })?;
            Ok(Value::Nil)
        }
        kind @ (UiMessage | UiError) => {
            exact(name, &args, 2)?;
            let title = string_arg(name, &args, 0)?;
            let text = string_arg(name, &args, 1)?;
            crate::ui::message(&title, &text, matches!(kind, NativeKind::UiError))
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiAsk => {
            exact(name, &args, 2)?;
            let title = string_arg(name, &args, 0)?;
            let text = string_arg(name, &args, 1)?;
            crate::ui::ask(&title, &text)
                .map(Value::Bool)
                .map_err(|e| error(format!("'{}': {}", name, e)))
        }
        UiChooseFolder => {
            exact(name, &args, 2)?;
            let owner = ui_handle(name, &args, 0)?;
            let title = string_arg(name, &args, 1)?;
            Ok(crate::ui::choose_folder(owner, &title)
                .map(Value::string)
                .unwrap_or(Value::Nil))
        }
        Import => {
            exact(name, &args, 1)?;
            let requested = string_arg(name, &args, 0)?;
            let path = resolve_module_path(&requested, interp)?;
            let key = path.to_string_lossy().into_owned();
            if let Some((_, exports)) = interp.loaded_modules.iter().find(|(k, _)| *k == key) {
                return Ok(exports.clone());
            }
            if interp.loading_modules.contains(&key) {
                return Err(error(format!("circular import detected: '{}'", key)));
            }
            let source = fs::read_to_string(&path).map_err(|problem| {
                error(format!(
                    "cannot read module '{}': {}",
                    path.display(),
                    problem
                ))
            })?;
            let program = crate::parser::parse_source(&source).map_err(|error| {
                error.with_hint(format!("while importing '{}'", path.display()))
            })?;
            interp.loading_modules.push(key.clone());
            let module_env = Env::child(&interp.globals);
            let result = interp.run_in(&program, &module_env);
            interp.loading_modules.pop();
            result?;

            // Everything the module declares is exported, except names that
            // start with an underscore.
            let mut exports = crate::value::MapData::new();
            for (binding, value) in module_env.own_bindings() {
                if !binding.starts_with('_') {
                    exports.set(binding, value);
                }
            }
            let exports = Value::map(exports);
            interp.loaded_modules.push((key, exports.clone()));
            Ok(exports)
        }
        Perm => {
            if args.len() > 1 {
                return Err(error(format!(
                    "'{}' expects 0 or 1 arguments, got {}",
                    name,
                    args.len()
                )));
            }
            if args.is_empty() {
                let mut map = crate::value::MapData::new();
                map.set(
                    "ring".to_string(),
                    Value::Number(interp.permissions.ring() as f64),
                );
                map.set(
                    "level".to_string(),
                    Value::string(interp.permissions.level_name()),
                );
                map.set(
                    "admin".to_string(),
                    Value::Bool(interp.permissions.is_admin()),
                );
                map.set(
                    "permissions".to_string(),
                    Value::list(
                        interp
                            .permissions
                            .names()
                            .into_iter()
                            .map(Value::string)
                            .collect(),
                    ),
                );
                Ok(Value::map(map))
            } else {
                let bits = permission_bits_arg(name, &args, 0)?;
                Ok(Value::Bool(interp.permissions.has_all(bits)))
            }
        }
        Permissions => {
            exact(name, &args, 0)?;
            Ok(Value::list(
                interp
                    .permissions
                    .names()
                    .into_iter()
                    .map(Value::string)
                    .collect(),
            ))
        }
        Ring => {
            exact(name, &args, 0)?;
            Ok(Value::Number(interp.permissions.ring() as f64))
        }
        SetRing => {
            exact(name, &args, 1)?;
            let ring = integer_arg(name, &args, 0)?;
            if !(0..=MAX_RING as i64).contains(&ring) {
                return Err(error(format!(
                    "'{}' expects a ring between 0 and {}, got {}",
                    name, MAX_RING, ring
                )));
            }
            interp
                .permissions
                .set_ring(ring as u8)
                .map_err(|message| error(message).with_hint(ring_hint(&interp.permissions)))?;
            Ok(Value::Number(ring as f64))
        }
        Grant => {
            exact(name, &args, 1)?;
            let bits = permission_bits_arg(name, &args, 0)?;
            interp
                .permissions
                .grant(bits)
                .map_err(|message| error(message).with_hint(admin_hint()))?;
            Ok(Value::Bool(true))
        }
        Revoke => {
            exact(name, &args, 1)?;
            let bits = permission_bits_arg(name, &args, 0)?;
            interp.permissions.revoke(bits);
            Ok(Value::Bool(true))
        }
        Sandbox => {
            exact(name, &args, 0)?;
            interp.permissions.sandbox();
            Ok(Value::Number(interp.permissions.ring() as f64))
        }
        IsAdmin => {
            exact(name, &args, 0)?;
            Ok(Value::Bool(interp.permissions.is_admin()))
        }
        RequirePerm => {
            exact(name, &args, 1)?;
            let bits = permission_bits_arg(name, &args, 0)?;
            if interp.permissions.has_all(bits) {
                Ok(Value::Bool(true))
            } else {
                Err(permission_denied(name, bits, &interp.permissions))
            }
        }
        UiWindowStyled => {
            if args.len() < 3 || args.len() > 4 {
                return Err(error(format!(
                    "'{}' expects 3 or 4 arguments (title, width, height, options?)",
                    name
                )));
            }
            let title = string_arg(name, &args, 0)?;
            let width = integer_arg(name, &args, 1)? as i32;
            let height = integer_arg(name, &args, 2)? as i32;
            let options = window_options_arg(name, args.get(3))?;
            let hwnd = crate::ui::create_window_styled(&title, width, height, &options)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Number(hwnd as f64))
        }
        UiTheme => {
            exact(name, &args, 2)?;
            let hwnd = ui_handle(name, &args, 0)?;
            let options = window_options_arg(name, args.get(1))?;
            crate::ui::apply_theme(hwnd, &options);
            Ok(Value::Nil)
        }
        UiPanel => {
            let (hwnd, text, x, y, w, h) = ui_place_args(name, &args)?;
            let handle = crate::ui::add_panel(hwnd, &text, x, y, w, h)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Number(handle as f64))
        }
        UiCanvas => {
            exact(name, &args, 5)?;
            let parent = ui_handle(name, &args, 0)?;
            let x = coordinate_arg(name, &args, 1)?;
            let y = coordinate_arg(name, &args, 2)?;
            let width = coordinate_arg(name, &args, 3)?;
            let height = coordinate_arg(name, &args, 4)?;
            let handle = crate::ui::add_canvas(parent, x, y, width, height)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Number(handle as f64))
        }
        UiStyle => {
            exact(name, &args, 2)?;
            let handle = ui_handle(name, &args, 0)?;
            let overrides = style_overrides_arg(name, &args[1])?;
            crate::ui::set_style(handle, overrides);
            Ok(Value::Nil)
        }
        UiSetFont => {
            if args.len() < 3 || args.len() > 5 {
                return Err(error(format!(
                    "'{}' expects 3 to 5 arguments (handle, face, size, bold?, italic?)",
                    name
                )));
            }
            let handle = ui_handle(name, &args, 0)?;
            let face = string_arg(name, &args, 1)?;
            let size = integer_arg(name, &args, 2)? as i32;
            let bold = args.get(3).map(truthy).unwrap_or(false);
            let italic = args.get(4).map(truthy).unwrap_or(false);
            crate::ui::set_font(handle, &face, size, bold, italic);
            Ok(Value::Nil)
        }
        UiMove => {
            exact(name, &args, 5)?;
            let handle = ui_handle(name, &args, 0)?;
            let x = coordinate_arg(name, &args, 1)?;
            let y = coordinate_arg(name, &args, 2)?;
            let width = coordinate_arg(name, &args, 3)?;
            let height = coordinate_arg(name, &args, 4)?;
            crate::ui::move_widget(handle, x, y, width, height);
            Ok(Value::Nil)
        }
        UiSetVisible => {
            exact(name, &args, 2)?;
            let handle = ui_handle(name, &args, 0)?;
            crate::ui::set_visible(handle, truthy(&args[1]));
            Ok(Value::Nil)
        }
        UiSetCursor => {
            exact(name, &args, 2)?;
            let handle = ui_handle(name, &args, 0)?;
            let cursor = string_arg(name, &args, 1)?;
            crate::ui::set_cursor(handle, &cursor);
            Ok(Value::Nil)
        }
        UiInvalidate => {
            exact(name, &args, 1)?;
            let handle = ui_handle(name, &args, 0)?;
            crate::ui::invalidate(handle);
            Ok(Value::Nil)
        }
        UiSetTimer => {
            exact(name, &args, 3)?;
            let handle = ui_handle(name, &args, 0)?;
            let id = integer_arg(name, &args, 1)?;
            let milliseconds = integer_arg(name, &args, 2)?;
            if id <= 0 || milliseconds < 0 {
                return Err(error(format!(
                    "'{}' expects a positive timer id and a non-negative interval",
                    name
                )));
            }
            Ok(Value::Bool(crate::ui::set_timer(
                handle,
                id as usize,
                milliseconds as u32,
            )))
        }
        UiStopTimer => {
            exact(name, &args, 2)?;
            let handle = ui_handle(name, &args, 0)?;
            let id = integer_arg(name, &args, 1)?;
            crate::ui::stop_timer(handle, id.max(0) as usize);
            Ok(Value::Nil)
        }
        UiMinimize => {
            exact(name, &args, 1)?;
            let handle = ui_handle(name, &args, 0)?;
            crate::ui::minimize_window(handle);
            Ok(Value::Nil)
        }
        UiMaximize => {
            exact(name, &args, 1)?;
            let handle = ui_handle(name, &args, 0)?;
            crate::ui::maximize_window(handle);
            Ok(Value::Nil)
        }
        UiRestore => {
            exact(name, &args, 1)?;
            let handle = ui_handle(name, &args, 0)?;
            crate::ui::restore_window(handle);
            Ok(Value::Nil)
        }
        UiContentSize => {
            exact(name, &args, 1)?;
            let handle = ui_handle(name, &args, 0)?;
            let (width, height) = crate::ui::content_size(handle);
            let mut map = crate::value::MapData::new();
            map.set("width".to_string(), Value::Number(width as f64));
            map.set("height".to_string(), Value::Number(height as f64));
            Ok(Value::map(map))
        }
        UiScreenSize => {
            exact(name, &args, 0)?;
            let (width, height) = crate::ui::screen_size();
            let mut map = crate::value::MapData::new();
            map.set("width".to_string(), Value::Number(width as f64));
            map.set("height".to_string(), Value::Number(height as f64));
            Ok(Value::map(map))
        }
        UiDpi => {
            exact(name, &args, 0)?;
            Ok(Value::Number(crate::ui::dpi_value() as f64))
        }
        UiChooseFile => {
            if args.len() < 2 || args.len() > 3 {
                return Err(error(format!(
                    "'{}' expects 2 or 3 arguments (owner, title, filter?)",
                    name
                )));
            }
            let owner = ui_handle(name, &args, 0)?;
            let title = string_arg(name, &args, 1)?;
            let filter = if args.len() > 2 {
                string_arg(name, &args, 2)?
            } else {
                String::new()
            };
            Ok(crate::ui::choose_file(owner, &title, &filter)
                .map(Value::string)
                .unwrap_or(Value::Nil))
        }
        UiSaveFile => {
            if args.len() < 2 || args.len() > 4 {
                return Err(error(format!(
                    "'{}' expects 2 to 4 arguments (owner, title, filter?, defaultName?)",
                    name
                )));
            }
            let owner = ui_handle(name, &args, 0)?;
            let title = string_arg(name, &args, 1)?;
            let filter = if args.len() > 2 {
                string_arg(name, &args, 2)?
            } else {
                String::new()
            };
            let default_name = if args.len() > 3 {
                string_arg(name, &args, 3)?
            } else {
                String::new()
            };
            Ok(crate::ui::save_file(owner, &title, &filter, &default_name)
                .map(Value::string)
                .unwrap_or(Value::Nil))
        }
        UiOpenUrl => {
            exact(name, &args, 1)?;
            let url = string_arg(name, &args, 0)?;
            crate::ui::open_url(&url).map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiSetClipboard => {
            exact(name, &args, 1)?;
            let text = string_arg(name, &args, 0)?;
            crate::ui::set_clipboard(&text).map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiGetClipboard => {
            exact(name, &args, 0)?;
            crate::ui::get_clipboard()
                .map(Value::string)
                .map_err(|e| error(format!("'{}': {}", name, e)))
        }
        UiDrawClear => {
            exact(name, &args, 2)?;
            let canvas = ui_handle(name, &args, 0)?;
            let color = color_value(name, &args[1])?;
            crate::ui::canvas_clear(canvas, color)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiFillRect => {
            exact(name, &args, 6)?;
            let canvas = ui_handle(name, &args, 0)?;
            let x = integer_arg(name, &args, 1)? as i32;
            let y = integer_arg(name, &args, 2)? as i32;
            let width = integer_arg(name, &args, 3)? as i32;
            let height = integer_arg(name, &args, 4)? as i32;
            let color = color_value(name, &args[5])?;
            crate::ui::canvas_fill_rect(canvas, x, y, width, height, color)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiDrawRect => {
            if args.len() < 6 || args.len() > 7 {
                return Err(error(format!(
                    "'{}' expects 6 or 7 arguments (canvas, x, y, width, height, color, lineWidth?)",
                    name
                )));
            }
            let canvas = ui_handle(name, &args, 0)?;
            let x = integer_arg(name, &args, 1)? as i32;
            let y = integer_arg(name, &args, 2)? as i32;
            let width = integer_arg(name, &args, 3)? as i32;
            let height = integer_arg(name, &args, 4)? as i32;
            let color = color_value(name, &args[5])?;
            let line_width = if args.len() > 6 {
                integer_arg(name, &args, 6)? as i32
            } else {
                1
            };
            crate::ui::canvas_draw_rect(canvas, x, y, width, height, color, line_width)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiFillRoundRect => {
            exact(name, &args, 7)?;
            let canvas = ui_handle(name, &args, 0)?;
            let x = integer_arg(name, &args, 1)? as i32;
            let y = integer_arg(name, &args, 2)? as i32;
            let width = integer_arg(name, &args, 3)? as i32;
            let height = integer_arg(name, &args, 4)? as i32;
            let radius = integer_arg(name, &args, 5)? as i32;
            let color = color_value(name, &args[6])?;
            crate::ui::canvas_fill_round_rect(canvas, x, y, width, height, radius, color)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiDrawRoundRect => {
            if args.len() < 7 || args.len() > 8 {
                return Err(error(format!(
                    "'{}' expects 7 or 8 arguments (canvas, x, y, width, height, radius, color, lineWidth?)",
                    name
                )));
            }
            let canvas = ui_handle(name, &args, 0)?;
            let x = integer_arg(name, &args, 1)? as i32;
            let y = integer_arg(name, &args, 2)? as i32;
            let width = integer_arg(name, &args, 3)? as i32;
            let height = integer_arg(name, &args, 4)? as i32;
            let radius = integer_arg(name, &args, 5)? as i32;
            let color = color_value(name, &args[6])?;
            let line_width = if args.len() > 7 {
                integer_arg(name, &args, 7)? as i32
            } else {
                1
            };
            crate::ui::canvas_draw_round_rect(
                canvas, x, y, width, height, radius, color, line_width,
            )
            .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiDrawLine => {
            if args.len() < 6 || args.len() > 7 {
                return Err(error(format!(
                    "'{}' expects 6 or 7 arguments (canvas, x1, y1, x2, y2, color, lineWidth?)",
                    name
                )));
            }
            let canvas = ui_handle(name, &args, 0)?;
            let x1 = integer_arg(name, &args, 1)? as i32;
            let y1 = integer_arg(name, &args, 2)? as i32;
            let x2 = integer_arg(name, &args, 3)? as i32;
            let y2 = integer_arg(name, &args, 4)? as i32;
            let color = color_value(name, &args[5])?;
            let line_width = if args.len() > 6 {
                integer_arg(name, &args, 6)? as i32
            } else {
                1
            };
            crate::ui::canvas_draw_line(canvas, x1, y1, x2, y2, color, line_width)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiDrawCircle => {
            if args.len() < 5 || args.len() > 6 {
                return Err(error(format!(
                    "'{}' expects 5 or 6 arguments (canvas, centerX, centerY, radius, color, lineWidth?)",
                    name
                )));
            }
            let canvas = ui_handle(name, &args, 0)?;
            let center_x = integer_arg(name, &args, 1)? as i32;
            let center_y = integer_arg(name, &args, 2)? as i32;
            let radius = integer_arg(name, &args, 3)? as i32;
            let color = color_value(name, &args[4])?;
            let line_width = if args.len() > 5 {
                integer_arg(name, &args, 5)? as i32
            } else {
                1
            };
            crate::ui::canvas_draw_circle(canvas, center_x, center_y, radius, color, line_width)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiFillCircle => {
            exact(name, &args, 5)?;
            let canvas = ui_handle(name, &args, 0)?;
            let center_x = integer_arg(name, &args, 1)? as i32;
            let center_y = integer_arg(name, &args, 2)? as i32;
            let radius = integer_arg(name, &args, 3)? as i32;
            let color = color_value(name, &args[4])?;
            crate::ui::canvas_fill_circle(canvas, center_x, center_y, radius, color)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiDrawEllipse => {
            if args.len() < 6 || args.len() > 7 {
                return Err(error(format!(
                    "'{}' expects 6 or 7 arguments (canvas, x, y, width, height, color, lineWidth?)",
                    name
                )));
            }
            let canvas = ui_handle(name, &args, 0)?;
            let x = integer_arg(name, &args, 1)? as i32;
            let y = integer_arg(name, &args, 2)? as i32;
            let width = integer_arg(name, &args, 3)? as i32;
            let height = integer_arg(name, &args, 4)? as i32;
            let color = color_value(name, &args[5])?;
            let line_width = if args.len() > 6 {
                integer_arg(name, &args, 6)? as i32
            } else {
                1
            };
            crate::ui::canvas_draw_ellipse(canvas, x, y, width, height, color, line_width)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiFillEllipse => {
            exact(name, &args, 6)?;
            let canvas = ui_handle(name, &args, 0)?;
            let x = integer_arg(name, &args, 1)? as i32;
            let y = integer_arg(name, &args, 2)? as i32;
            let width = integer_arg(name, &args, 3)? as i32;
            let height = integer_arg(name, &args, 4)? as i32;
            let color = color_value(name, &args[5])?;
            crate::ui::canvas_fill_ellipse(canvas, x, y, width, height, color)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiDrawText => {
            if args.len() < 5 || args.len() > 6 {
                return Err(error(format!(
                    "'{}' expects 5 or 6 arguments (canvas, text, x, y, color, options?)",
                    name
                )));
            }
            let canvas = ui_handle(name, &args, 0)?;
            let text = string_arg(name, &args, 1)?;
            let x = integer_arg(name, &args, 2)? as i32;
            let y = integer_arg(name, &args, 3)? as i32;
            let color = color_value(name, &args[4])?;
            let style = text_style_arg(name, args.get(5))?;
            let (width, height) = crate::ui::canvas_draw_text(canvas, &text, x, y, color, &style)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            let mut map = crate::value::MapData::new();
            map.set("width".to_string(), Value::Number(width as f64));
            map.set("height".to_string(), Value::Number(height as f64));
            Ok(Value::map(map))
        }
        UiTextSize => {
            if args.is_empty() || args.len() > 2 {
                return Err(error(format!(
                    "'{}' expects 1 or 2 arguments (text, options?)",
                    name
                )));
            }
            let text = string_arg(name, &args, 0)?;
            let style = text_style_arg(name, args.get(1))?;
            let (width, height) = crate::ui::text_size(&text, &style);
            let mut map = crate::value::MapData::new();
            map.set("width".to_string(), Value::Number(width as f64));
            map.set("height".to_string(), Value::Number(height as f64));
            Ok(Value::map(map))
        }
        UiDrawGradient => {
            if args.len() < 7 || args.len() > 8 {
                return Err(error(format!(
                    "'{}' expects 7 or 8 arguments (canvas, x, y, width, height, start, end, vertical?)",
                    name
                )));
            }
            let canvas = ui_handle(name, &args, 0)?;
            let x = integer_arg(name, &args, 1)? as i32;
            let y = integer_arg(name, &args, 2)? as i32;
            let width = integer_arg(name, &args, 3)? as i32;
            let height = integer_arg(name, &args, 4)? as i32;
            let start = color_value(name, &args[5])?;
            let end = color_value(name, &args[6])?;
            let vertical = args.get(7).map(truthy).unwrap_or(true);
            crate::ui::canvas_draw_gradient(canvas, x, y, width, height, start, end, vertical)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiDrawImage => {
            if args.len() < 4 || args.len() > 6 {
                return Err(error(format!(
                    "'{}' expects 4 to 6 arguments (canvas, path, x, y, width?, height?)",
                    name
                )));
            }
            let canvas = ui_handle(name, &args, 0)?;
            let path = string_arg(name, &args, 1)?;
            let x = integer_arg(name, &args, 2)? as i32;
            let y = integer_arg(name, &args, 3)? as i32;
            let width = if args.len() > 4 {
                integer_arg(name, &args, 4)? as i32
            } else {
                0
            };
            let height = if args.len() > 5 {
                integer_arg(name, &args, 5)? as i32
            } else {
                0
            };
            crate::ui::canvas_draw_image(canvas, &path, x, y, width, height)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        Exit => {
            if args.len() > 1 {
                return Err(error(format!(
                    "'{}' expects 0 or 1 arguments, got {}",
                    name,
                    args.len()
                )));
            }
            let code = if args.is_empty() {
                0
            } else {
                integer_arg(name, &args, 0)? as i32
            };
            Err(GoonError::exit(code))
        }
    }
}

fn error(message: impl Into<String>) -> GoonError {
    GoonError::runtime(message, None)
}

/// The permission bits a native function needs before it may run.
fn required_permissions(kind: NativeKind) -> u32 {
    use NativeKind::*;
    match kind {
        ReadFile | FileExists | ReadDir | Cwd | Chdir | Import => FS_READ,
        WriteFile | Mkdir | MkdirAll | RemoveFile | RemoveDir | Rename => FS_WRITE,
        CopyFile => FS_READ | FS_WRITE,
        Exec => PROCESS,
        HttpRequest => NET,
        GetEnv | EnvVars => ENV,
        GfxSave => GFX | FS_WRITE,
        GfxCreate | GfxWidth | GfxHeight | GfxClear | GfxSet | GfxGet | GfxLine | GfxRect
        | GfxFillRect | GfxCircle | GfxFillCircle => GFX,
        UiWindow | UiLabel | UiInput | UiLog | UiCheckbox | UiButton | UiProgress | UiSetText
        | UiGetText | UiSetChecked | UiChecked | UiSetProgress | UiSetEnabled | UiSetFocus
        | UiClick | UiClose | UiRun | UiMessage | UiError | UiAsk | UiChooseFolder
        | UiWindowStyled | UiTheme | UiPanel | UiCanvas | UiStyle | UiSetFont | UiMove
        | UiSetVisible | UiSetCursor | UiInvalidate | UiSetTimer | UiStopTimer | UiMinimize
        | UiMaximize | UiRestore | UiContentSize | UiScreenSize | UiDpi | UiChooseFile
        | UiSaveFile | UiSetClipboard | UiGetClipboard | UiDrawClear | UiFillRect | UiDrawRect
        | UiFillRoundRect | UiDrawRoundRect | UiDrawLine | UiDrawCircle | UiFillCircle
        | UiDrawEllipse | UiFillEllipse | UiDrawText | UiTextSize | UiDrawGradient => UI,
        UiDrawImage => UI | FS_READ,
        UiOpenUrl => UI | PROCESS,
        Clock => CLOCK,
        Exit => EXIT,
        _ => 0,
    }
}

fn permission_denied(name: &str, required: u32, current: &Permissions) -> GoonError {
    let missing = names_from_bits(required & !current.bits());
    let missing = if missing.is_empty() {
        names_from_bits(required)
    } else {
        missing
    };
    let list = missing.join("', '");
    error(format!(
        "permission denied: '{}' requires '{}' (current ring {}: {})",
        name,
        list,
        current.ring(),
        current.level_name()
    ))
    .with_hint(format!(
        "grant it with grant(\"{}\") from an admin context, or run with --ring 0/--admin",
        missing.first().copied().unwrap_or("admin")
    ))
}

fn permission_bits_arg(name: &str, args: &[Value], index: usize) -> Result<u32, GoonError> {
    let text = string_arg(name, args, index)?;
    permissions::bits_from_name(&text).ok_or_else(|| {
        error(format!("'{}': unknown permission '{}'", name, text)).with_hint(format!(
            "known permissions: {}",
            permissions::known_permissions()
        ))
    })
}

fn admin_hint() -> String {
    "run with --ring 0/--admin, or grant \"admin\" from a host that already has it".to_string()
}

fn ring_hint(current: &Permissions) -> String {
    format!(
        "you are at ring {} ({}); changing to a more privileged ring needs --ring 0/--admin",
        current.ring(),
        current.level_name()
    )
}

/// Resolve a module name to a file.
///
/// Explicit paths are tried as given; bare names are searched next to the
/// running script, in the current directory, and in a `lib/` folder of each.
fn resolve_module_path(requested: &str, interp: &Interpreter) -> Result<PathBuf, GoonError> {
    let direct = Path::new(requested);
    let mut candidates: Vec<PathBuf> = Vec::new();

    if direct.is_absolute() {
        candidates.push(direct.to_path_buf());
    } else {
        let mut bases: Vec<PathBuf> = Vec::new();
        if let Some(script) = &interp.script {
            if let Some(parent) = Path::new(script).parent() {
                if !parent.as_os_str().is_empty() {
                    bases.push(parent.to_path_buf());
                }
            }
        }
        if let Ok(cwd) = std::env::current_dir() {
            bases.push(cwd);
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                bases.push(parent.to_path_buf());
            }
        }

        let mut names = vec![requested.to_string()];
        if !requested.ends_with(".goon") {
            names.push(format!("{}.goon", requested));
        }
        if !requested.starts_with("lib/") && !requested.starts_with("lib\\") {
            names.push(format!("lib/{}.goon", requested));
            names.push(format!("lib/{}", requested));
        }

        for base in bases {
            for name in &names {
                candidates.push(base.join(name));
            }
        }
    }

    for candidate in &candidates {
        if candidate.is_file() {
            return Ok(fs::canonicalize(candidate).unwrap_or_else(|_| candidate.clone()));
        }
    }
    Err(
        error(format!("module not found: '{}'", requested)).with_hint(
            "modules are searched next to the script, in the current directory, and in lib/",
        ),
    )
}

fn exact(name: &str, args: &[Value], expected: usize) -> Result<(), GoonError> {
    if args.len() == expected {
        Ok(())
    } else {
        Err(error(format!(
            "'{}' expects {} argument(s), got {}",
            name,
            expected,
            args.len()
        )))
    }
}

fn at_least(name: &str, args: &[Value], minimum: usize) -> Result<(), GoonError> {
    if args.len() >= minimum {
        Ok(())
    } else {
        Err(error(format!(
            "'{}' expects at least {} argument(s), got {}",
            name,
            minimum,
            args.len()
        )))
    }
}

fn expected(name: &str, wanted: &str, got: &Value) -> GoonError {
    error(format!(
        "'{}' expects {}, got {}",
        name,
        wanted,
        type_name(got)
    ))
}

fn string_arg(name: &str, args: &[Value], index: usize) -> Result<String, GoonError> {
    match args.get(index) {
        Some(Value::String(text)) => Ok((**text).clone()),
        Some(other) => Err(expected(name, "a string", other)),
        None => Err(error(format!("'{}' is missing an argument", name))),
    }
}

fn number_value(name: &str, value: &Value) -> Result<f64, GoonError> {
    match value {
        Value::Number(number) => Ok(*number),
        other => Err(expected(name, "a number", other)),
    }
}

fn number_arg(name: &str, args: &[Value], index: usize) -> Result<f64, GoonError> {
    match args.get(index) {
        Some(value) => number_value(name, value),
        None => Err(error(format!("'{}' is missing an argument", name))),
    }
}

fn integer_arg(name: &str, args: &[Value], index: usize) -> Result<i64, GoonError> {
    let number = number_arg(name, args, index)?;
    if number.is_finite()
        && number.fract() == 0.0
        && number >= i64::MIN as f64
        && number <= i64::MAX as f64
    {
        Ok(number as i64)
    } else {
        Err(error(format!(
            "'{}' expects an integer, got {}",
            name, number
        )))
    }
}

/// Pixel coordinates accept any finite number and are rounded to the nearest
/// pixel, so expressions such as `width / 2` work without explicit casts.
fn coordinate_arg(name: &str, args: &[Value], index: usize) -> Result<i32, GoonError> {
    let number = number_arg(name, args, index)?;
    if !number.is_finite() {
        return Err(error(format!(
            "'{}' expects a finite coordinate, got {}",
            name, number
        )));
    }
    Ok(number.round().clamp(i32::MIN as f64, i32::MAX as f64) as i32)
}

fn ui_handle(name: &str, args: &[Value], index: usize) -> Result<isize, GoonError> {
    let value = integer_arg(name, args, index)?;
    if value <= 0 || value > isize::MAX as i64 {
        return Err(error(format!(
            "'{}' expects a valid UI handle, got {}",
            name, value
        )));
    }
    Ok(value as isize)
}

fn ui_place_args(
    name: &str,
    args: &[Value],
) -> Result<(isize, String, i32, i32, i32, i32), GoonError> {
    exact(name, args, 6)?;
    let parent = ui_handle(name, args, 0)?;
    let text = string_arg(name, args, 1)?;
    let x = coordinate_arg(name, args, 2)?;
    let y = coordinate_arg(name, args, 3)?;
    let width = coordinate_arg(name, args, 4)?;
    let height = coordinate_arg(name, args, 5)?;
    Ok((parent, text, x, y, width, height))
}

fn list_arg(
    name: &str,
    args: &[Value],
    index: usize,
) -> Result<Rc<RefCell<Vec<Value>>>, GoonError> {
    match args.get(index) {
        Some(Value::List(list)) => Ok(list.clone()),
        Some(other) => Err(expected(name, "a list", other)),
        None => Err(error(format!("'{}' is missing an argument", name))),
    }
}

fn map_arg(
    name: &str,
    args: &[Value],
    index: usize,
) -> Result<Rc<RefCell<crate::value::MapData>>, GoonError> {
    match args.get(index) {
        Some(Value::Map(map)) => Ok(map.clone()),
        Some(other) => Err(expected(name, "a map", other)),
        None => Err(error(format!("'{}' is missing an argument", name))),
    }
}

fn compare_default(name: &str, left: &Value, right: &Value) -> Result<i32, GoonError> {
    match (left, right) {
        (Value::Number(a), Value::Number(b)) => Ok(if a < b {
            -1
        } else if a > b {
            1
        } else {
            0
        }),
        (Value::String(a), Value::String(b)) => Ok(match a.cmp(b) {
            std::cmp::Ordering::Less => -1,
            std::cmp::Ordering::Equal => 0,
            std::cmp::Ordering::Greater => 1,
        }),
        _ => Err(error(format!(
            "'{}' cannot compare {} and {}",
            name,
            type_name(left),
            type_name(right)
        ))),
    }
}

fn slice_bounds(len: usize, start: i64, end: Option<i64>) -> (usize, usize) {
    let normalize = |value: i64| -> usize {
        let position = if value < 0 { len as i64 + value } else { value };
        position.clamp(0, len as i64) as usize
    };
    let start = normalize(start);
    let end = normalize(end.unwrap_or(len as i64));
    if end < start {
        (start, start)
    } else {
        (start, end)
    }
}

fn write_stdout(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes());
    let _ = out.flush();
}

fn write_stderr(text: &str) {
    let mut err = std::io::stderr().lock();
    let _ = err.write_all(text.as_bytes());
    let _ = err.flush();
}

fn json_parse(text: &str) -> Result<Value, String> {
    let mut chars = text.chars().peekable();
    let value = parse_json_value(&mut chars)?;
    skip_ws(&mut chars);
    if chars.peek().is_some() {
        return Err("unexpected trailing characters".to_string());
    }
    Ok(value)
}

fn skip_ws(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    while matches!(chars.peek(), Some(' ' | '\n' | '\r' | '\t')) {
        chars.next();
    }
}

fn parse_json_value(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Result<Value, String> {
    skip_ws(chars);
    match chars.peek().copied() {
        Some('n') => {
            expect_json(chars, "null")?;
            Ok(Value::Nil)
        }
        Some('t') => {
            expect_json(chars, "true")?;
            Ok(Value::Bool(true))
        }
        Some('f') => {
            expect_json(chars, "false")?;
            Ok(Value::Bool(false))
        }
        Some('"') => parse_json_string(chars).map(Value::string),
        Some('[') => parse_json_array(chars),
        Some('{') => parse_json_object(chars),
        Some('-') | Some('0'..='9') => parse_json_number(chars),
        Some(c) => Err(format!("unexpected character '{}'", c)),
        None => Err("unexpected end of JSON".to_string()),
    }
}

fn expect_json(
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    literal: &str,
) -> Result<(), String> {
    for expected in literal.chars() {
        match chars.next() {
            Some(c) if c == expected => {}
            _ => return Err(format!("expected '{}'", literal)),
        }
    }
    Ok(())
}

fn parse_json_string(
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
) -> Result<String, String> {
    match chars.next() {
        Some('"') => {}
        _ => return Err("expected string".to_string()),
    }
    let mut out = String::new();
    loop {
        match chars.next() {
            Some('"') => break,
            Some('\\') => {
                let esc = chars
                    .next()
                    .ok_or_else(|| "unterminated string escape".to_string())?;
                match esc {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'b' => out.push('\u{0008}'),
                    'f' => out.push('\u{000c}'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        let mut code = 0u32;
                        for _ in 0..4 {
                            let c = chars
                                .next()
                                .ok_or_else(|| "incomplete \\u escape".to_string())?;
                            code = code * 16
                                + c.to_digit(16)
                                    .ok_or_else(|| "invalid \\u escape".to_string())?;
                        }
                        if (0xD800..=0xDBFF).contains(&code) {
                            // surrogate pair
                            if chars.next() != Some('\\') || chars.next() != Some('u') {
                                return Err("invalid unicode surrogate pair".to_string());
                            }
                            let mut low = 0u32;
                            for _ in 0..4 {
                                let c = chars
                                    .next()
                                    .ok_or_else(|| "incomplete \\u escape".to_string())?;
                                low = low * 16
                                    + c.to_digit(16)
                                        .ok_or_else(|| "invalid \\u escape".to_string())?;
                            }
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return Err("invalid unicode surrogate pair".to_string());
                            }
                            let cp = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                            out.push(
                                char::from_u32(cp)
                                    .ok_or_else(|| "invalid unicode codepoint".to_string())?,
                            );
                        } else {
                            out.push(
                                char::from_u32(code)
                                    .ok_or_else(|| "invalid unicode codepoint".to_string())?,
                            );
                        }
                    }
                    _ => return Err(format!("invalid escape '\\{}'", esc)),
                }
            }
            Some(c) => out.push(c),
            None => return Err("unterminated string".to_string()),
        }
    }
    Ok(out)
}

fn parse_json_number(
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
) -> Result<Value, String> {
    let mut s = String::new();
    if matches!(chars.peek(), Some('-')) {
        s.push(chars.next().unwrap());
    }
    while matches!(chars.peek(), Some('0'..='9')) {
        s.push(chars.next().unwrap());
    }
    if matches!(chars.peek(), Some('.')) {
        s.push(chars.next().unwrap());
        while matches!(chars.peek(), Some('0'..='9')) {
            s.push(chars.next().unwrap());
        }
    }
    if matches!(chars.peek(), Some('e' | 'E')) {
        s.push(chars.next().unwrap());
        if matches!(chars.peek(), Some('+' | '-')) {
            s.push(chars.next().unwrap());
        }
        while matches!(chars.peek(), Some('0'..='9')) {
            s.push(chars.next().unwrap());
        }
    }
    s.parse::<f64>()
        .map(Value::Number)
        .map_err(|_| format!("invalid number '{}'", s))
}

fn parse_json_array(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Result<Value, String> {
    chars.next();
    let mut items = Vec::new();
    skip_ws(chars);
    if matches!(chars.peek(), Some(']')) {
        chars.next();
        return Ok(Value::list(items));
    }
    loop {
        items.push(parse_json_value(chars)?);
        skip_ws(chars);
        match chars.next() {
            Some(',') => {}
            Some(']') => break,
            _ => return Err("expected ',' or ']' in array".to_string()),
        }
    }
    Ok(Value::list(items))
}

fn parse_json_object(
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
) -> Result<Value, String> {
    chars.next();
    let mut map = crate::value::MapData::new();
    skip_ws(chars);
    if matches!(chars.peek(), Some('}')) {
        chars.next();
        return Ok(Value::map(map));
    }
    loop {
        skip_ws(chars);
        let key = parse_json_string(chars)?;
        skip_ws(chars);
        match chars.next() {
            Some(':') => {}
            _ => return Err("expected ':' in object".to_string()),
        }
        let value = parse_json_value(chars)?;
        map.set(key, value);
        skip_ws(chars);
        match chars.next() {
            Some(',') => {}
            Some('}') => break,
            _ => return Err("expected ',' or '}' in object".to_string()),
        }
    }
    Ok(Value::map(map))
}

fn json_stringify(value: &Value, pretty: bool) -> String {
    let mut out = String::new();
    write_json(value, pretty, 0, &mut out);
    out
}

fn write_json(value: &Value, pretty: bool, depth: usize, out: &mut String) {
    match value {
        Value::Nil => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => {
            if n.is_finite() {
                out.push_str(&format_number(*n));
            } else {
                out.push_str("null");
            }
        }
        Value::String(s) => write_json_string(s, out),
        Value::List(list) => {
            let list = list.borrow();
            out.push('[');
            for (i, item) in list.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if pretty {
                    out.push('\n');
                    for _ in 0..depth + 1 {
                        out.push_str("  ");
                    }
                }
                write_json(item, pretty, depth + 1, out);
            }
            if pretty && !list.is_empty() {
                out.push('\n');
                for _ in 0..depth {
                    out.push_str("  ");
                }
            }
            out.push(']');
        }
        Value::Map(map) => {
            let map = map.borrow();
            let entries = map.entries();
            out.push('{');
            for (i, (k, v)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if pretty {
                    out.push('\n');
                    for _ in 0..depth + 1 {
                        out.push_str("  ");
                    }
                }
                write_json_string(k, out);
                out.push(':');
                if pretty {
                    out.push(' ');
                }
                write_json(v, pretty, depth + 1, out);
            }
            if pretty && !entries.is_empty() {
                out.push('\n');
                for _ in 0..depth {
                    out.push_str("  ");
                }
            }
            out.push('}');
        }
        Value::Function(f) => write_json_string(
            &format!("<function {}>", f.name.as_deref().unwrap_or("anonymous")),
            out,
        ),
        Value::Native(n) => write_json_string(&format!("<native {}>", n.name), out),
        Value::Canvas(c) => {
            let c = c.borrow();
            write_json_string(&format!("<canvas {}x{}>", c.width, c.height), out);
        }
    }
}

fn write_json_string(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn http_request(name: &str, args: &[Value]) -> Result<Value, GoonError> {
    let (method, url, headers, body, timeout_ms) = if args.len() == 1 {
        match &args[0] {
            Value::String(url) => (
                "GET".to_string(),
                (**url).clone(),
                Vec::new(),
                None,
                30000u64,
            ),
            Value::Map(map) => {
                let map = map.borrow();
                let url = match map.get("url") {
                    Some(Value::String(s)) => (**s).clone(),
                    Some(other) => {
                        return Err(error(format!(
                            "'{}' expects 'url' to be a string, got {}",
                            name,
                            type_name(other)
                        )))
                    }
                    None => return Err(error(format!("'{}' requires a 'url' field", name))),
                };
                let method = match map.get("method") {
                    Some(Value::String(s)) => (**s).to_uppercase(),
                    Some(other) => {
                        return Err(error(format!(
                            "'{}' expects 'method' to be a string, got {}",
                            name,
                            type_name(other)
                        )))
                    }
                    None => "GET".to_string(),
                };
                let body = match map.get("body") {
                    Some(Value::String(s)) => Some((**s).clone()),
                    Some(Value::Nil) | None => None,
                    Some(other) => Some(format_value(other)),
                };
                let timeout_ms = match map.get("timeout") {
                    Some(Value::Number(n)) if *n >= 0.0 => *n as u64,
                    _ => 30000u64,
                };
                let mut headers = Vec::new();
                if let Some(Value::Map(h)) = map.get("headers") {
                    for (k, v) in h.borrow().entries() {
                        headers.push((k.clone(), format_value(v)));
                    }
                }
                (method, url, headers, body, timeout_ms)
            }
            other => return Err(expected(name, "a URL string or options map", other)),
        }
    } else {
        return Err(error(format!("'{}' expects 1 argument", name)));
    };

    if url.starts_with("https://") {
        return Err(error(format!(
            "'{}': HTTPS is not supported by the built-in HTTP client",
            name
        ))
        .with_hint("use `exec(\"curl\", [\"-sS\", url])` or an external tool for HTTPS requests"));
    }
    let rest = url.strip_prefix("http://").ok_or_else(|| {
        error(format!(
            "'{}': URL must start with http:// or https://",
            name
        ))
    })?;
    let (host_port, path) = match rest.split_once('/') {
        Some((hp, p)) => (hp, format!("/{}", p)),
        None => (rest, "/".to_string()),
    };
    let (host, port): (String, u16) = if let Some((h, p)) = host_port.rsplit_once(':') {
        if let Ok(port) = p.parse::<u16>() {
            (h.to_string(), port)
        } else {
            (host_port.to_string(), 80)
        }
    } else {
        (host_port.to_string(), 80)
    };

    use std::io::{Read, Write as IoWrite};
    use std::net::TcpStream;
    let addr = format!("{}:{}", host, port);
    let mut stream = TcpStream::connect(&addr)
        .map_err(|e| error(format!("'{}': cannot connect to {}: {}", name, addr, e)))?;
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(timeout_ms)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_millis(timeout_ms)));

    let mut req = format!(
        "{} {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n",
        method, path, host_port
    );
    let has_ua = headers
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("user-agent"));
    if !has_ua {
        req.push_str("User-Agent: goon/0.1\r\n");
    }
    if let Some(b) = &body {
        let has_cl = headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("content-length"));
        if !has_cl {
            req.push_str(&format!("Content-Length: {}\r\n", b.len()));
        }
    }
    for (k, v) in &headers {
        req.push_str(&format!("{}: {}\r\n", k, v));
    }
    req.push_str("\r\n");
    if let Some(b) = &body {
        req.push_str(b);
    }
    stream
        .write_all(req.as_bytes())
        .map_err(|e| error(format!("'{}': write failed: {}", name, e)))?;

    let mut response = Vec::new();
    stream
        .read_to_end(&mut response)
        .map_err(|e| error(format!("'{}': read failed: {}", name, e)))?;
    let response = String::from_utf8_lossy(&response).into_owned();

    let (head, body_text) = match response.split_once("\r\n\r\n") {
        Some((h, b)) => (h, b.to_string()),
        None => (response.as_str(), String::new()),
    };
    let mut lines = head.lines();
    let status_line = lines.next().unwrap_or("");
    let status_code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);
    let mut resp_headers = crate::value::MapData::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            resp_headers.set(k.trim().to_string(), Value::string(v.trim().to_string()));
        }
    }
    let mut out = crate::value::MapData::new();
    out.set("status".to_string(), Value::Number(status_code));
    out.set(
        "ok".to_string(),
        Value::Bool((200.0..300.0).contains(&status_code)),
    );
    out.set("body".to_string(), Value::string(body_text));
    out.set("headers".to_string(), Value::map(resp_headers));
    Ok(Value::map(out))
}

fn canvas_arg(
    name: &str,
    args: &[Value],
    index: usize,
) -> Result<Rc<RefCell<crate::value::CanvasData>>, GoonError> {
    match args.get(index) {
        Some(Value::Canvas(c)) => Ok(c.clone()),
        Some(other) => Err(expected(name, "a canvas", other)),
        None => Err(error(format!("'{}' is missing an argument", name))),
    }
}

fn integer_value(name: &str, value: &Value) -> Result<i64, GoonError> {
    let number = number_value(name, value)?;
    if number.is_finite()
        && number.fract() == 0.0
        && number >= i64::MIN as f64
        && number <= i64::MAX as f64
    {
        Ok(number as i64)
    } else {
        Err(error(format!(
            "'{}' expects an integer, got {}",
            name, number
        )))
    }
}

fn string_value(name: &str, value: &Value) -> Result<String, GoonError> {
    match value {
        Value::String(text) => Ok((**text).clone()),
        other => Err(expected(name, "a string", other)),
    }
}

fn boolean_value(name: &str, value: &Value) -> Result<bool, GoonError> {
    match value {
        Value::Bool(flag) => Ok(*flag),
        other => Err(expected(name, "a boolean", other)),
    }
}

fn color_value(name: &str, value: &Value) -> Result<u32, GoonError> {
    let (red, green, blue, _) = parse_color(name, value)?;
    Ok(((red as u32) << 16) | ((green as u32) << 8) | blue as u32)
}

fn map_get<'a>(map: &'a crate::value::MapData, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|key| map.get(key))
}

fn window_options_arg(name: &str, value: Option<&Value>) -> Result<WindowOptions, GoonError> {
    let Some(value) = value else {
        return Ok(WindowOptions::light());
    };
    match value {
        Value::Nil => Ok(WindowOptions::light()),
        Value::String(text) => {
            if text.eq_ignore_ascii_case("dark") {
                Ok(WindowOptions::dark())
            } else if text.eq_ignore_ascii_case("light") {
                Ok(WindowOptions::light())
            } else {
                Err(error(format!(
                    "'{}': unknown theme '{}' (expected \"dark\" or \"light\")",
                    name, text
                )))
            }
        }
        Value::Map(map) => {
            let map = map.borrow();
            let dark = match map_get(&map, &["dark"]) {
                Some(value) => boolean_value(name, value)?,
                None => false,
            };
            let mut options = if dark {
                WindowOptions::dark()
            } else {
                WindowOptions::light()
            };
            if let Some(value) = map_get(&map, &["background"]) {
                options.background = color_value(name, value)?;
            }
            if let Some(value) = map_get(&map, &["surface"]) {
                options.surface = color_value(name, value)?;
            }
            if let Some(value) = map_get(&map, &["foreground"]) {
                options.foreground = color_value(name, value)?;
            }
            if let Some(value) = map_get(&map, &["muted"]) {
                options.muted = color_value(name, value)?;
            }
            if let Some(value) = map_get(&map, &["accent"]) {
                options.accent = color_value(name, value)?;
            }
            if let Some(value) = map_get(&map, &["accentText", "accent_text"]) {
                options.accent_text = color_value(name, value)?;
            }
            if let Some(value) = map_get(&map, &["border"]) {
                options.border = color_value(name, value)?;
            }
            if let Some(value) = map_get(&map, &["frameless"]) {
                options.frameless = boolean_value(name, value)?;
            }
            if let Some(value) = map_get(&map, &["titlebar"]) {
                options.titlebar = boolean_value(name, value)?;
            }
            if let Some(value) = map_get(&map, &["titlebarHeight", "titlebar_height"]) {
                options.titlebar_height = integer_value(name, value)? as i32;
            }
            if let Some(value) = map_get(&map, &["resizable"]) {
                options.resizable = boolean_value(name, value)?;
            }
            if let Some(value) = map_get(&map, &["rounded"]) {
                options.rounded = boolean_value(name, value)?;
            }
            if let Some(value) = map_get(&map, &["shadow"]) {
                options.shadow = boolean_value(name, value)?;
            }
            if let Some(value) = map_get(&map, &["center"]) {
                options.center = boolean_value(name, value)?;
            }
            if let Some(value) = map_get(&map, &["minWidth", "min_width"]) {
                options.min_width = integer_value(name, value)? as i32;
            }
            if let Some(value) = map_get(&map, &["minHeight", "min_height"]) {
                options.min_height = integer_value(name, value)? as i32;
            }
            if let Some(value) = map_get(&map, &["font"]) {
                options.font_name = string_value(name, value)?;
            }
            if let Some(value) = map_get(&map, &["fontSize", "font_size"]) {
                options.font_size = integer_value(name, value)? as i32;
            }
            Ok(options)
        }
        other => Err(expected(name, "a theme map or \"dark\"/\"light\"", other)),
    }
}

fn style_overrides_arg(name: &str, value: &Value) -> Result<StyleOverrides, GoonError> {
    let Value::Map(map) = value else {
        return Err(expected(name, "a style map", value));
    };
    let map = map.borrow();
    let mut style = StyleOverrides::default();
    if let Some(value) = map_get(&map, &["background"]) {
        style.background = Some(color_value(name, value)?);
    }
    if let Some(value) = map_get(&map, &["foreground"]) {
        style.foreground = Some(color_value(name, value)?);
    }
    if let Some(value) = map_get(&map, &["accent"]) {
        style.accent = Some(color_value(name, value)?);
    }
    if let Some(value) = map_get(&map, &["border"]) {
        style.border = Some(color_value(name, value)?);
    }
    if let Some(value) = map_get(&map, &["radius"]) {
        style.radius = Some(integer_value(name, value)? as i32);
    }
    if let Some(value) = map_get(&map, &["borderWidth", "border_width"]) {
        style.border_width = Some(integer_value(name, value)? as i32);
    }
    if let Some(value) = map_get(&map, &["variant"]) {
        let variant = string_value(name, value)?.to_ascii_lowercase();
        style.variant = Some(match variant.as_str() {
            "primary" => ButtonVariant::Primary,
            "secondary" | "default" => ButtonVariant::Secondary,
            "ghost" | "flat" => ButtonVariant::Ghost,
            "danger" | "destructive" => ButtonVariant::Danger,
            other => {
                return Err(error(format!(
                    "'{}': unknown button variant '{}'",
                    name, other
                )))
            }
        });
    }
    if let Some(value) = map_get(&map, &["align"]) {
        let align = string_value(name, value)?.to_ascii_lowercase();
        style.align = Some(match align.as_str() {
            "left" | "start" => TextAlign::Left,
            "center" => TextAlign::Center,
            "right" | "end" => TextAlign::Right,
            other => return Err(error(format!("'{}': unknown alignment '{}'", name, other))),
        });
    }
    if let Some(value) = map_get(&map, &["cursor"]) {
        let cursor = string_value(name, value)?;
        style.cursor = crate::ui::cursor_value(&cursor);
        if style.cursor.is_none() {
            return Err(error(format!("'{}': unknown cursor '{}'", name, cursor)));
        }
    }
    Ok(style)
}

fn text_style_arg(name: &str, value: Option<&Value>) -> Result<TextStyle, GoonError> {
    let mut style = TextStyle::default();
    let Some(value) = value else {
        return Ok(style);
    };
    match value {
        Value::Nil => Ok(style),
        Value::Map(map) => {
            let map = map.borrow();
            if let Some(value) = map_get(&map, &["font"]) {
                style.font = string_value(name, value)?;
            }
            if let Some(value) = map_get(&map, &["size", "fontSize", "font_size"]) {
                style.size = integer_value(name, value)? as i32;
            }
            if let Some(value) = map_get(&map, &["bold"]) {
                style.bold = boolean_value(name, value)?;
            }
            if let Some(value) = map_get(&map, &["italic"]) {
                style.italic = boolean_value(name, value)?;
            }
            if let Some(value) = map_get(&map, &["align"]) {
                let align = string_value(name, value)?.to_ascii_lowercase();
                style.align = match align.as_str() {
                    "left" | "start" => TextAlign::Left,
                    "center" => TextAlign::Center,
                    "right" | "end" => TextAlign::Right,
                    other => {
                        return Err(error(format!(
                            "'{}': unknown text alignment '{}'",
                            name, other
                        )))
                    }
                };
            }
            if let Some(value) = map_get(&map, &["valign", "verticalAlign", "vertical_align"]) {
                let align = string_value(name, value)?.to_ascii_lowercase();
                style.valign = match align.as_str() {
                    "top" | "start" => TextVAlign::Top,
                    "center" | "middle" => TextVAlign::Center,
                    "bottom" | "end" => TextVAlign::Bottom,
                    other => {
                        return Err(error(format!(
                            "'{}': unknown vertical alignment '{}'",
                            name, other
                        )))
                    }
                };
            }
            if let Some(value) = map_get(&map, &["width"]) {
                style.width = Some(integer_value(name, value)? as i32);
            }
            if let Some(value) = map_get(&map, &["height"]) {
                style.height = Some(integer_value(name, value)? as i32);
            }
            if let Some(value) = map_get(&map, &["wrap"]) {
                style.wrap = boolean_value(name, value)?;
            }
            Ok(style)
        }
        other => Err(expected(name, "a text style map", other)),
    }
}

fn parse_color(name: &str, value: &Value) -> Result<(u8, u8, u8, u8), GoonError> {
    match value {
        Value::List(list) => {
            let list = list.borrow();
            if list.len() < 3 || list.len() > 4 {
                return Err(error(format!(
                    "'{}' expects a color as [r,g,b] or [r,g,b,a]",
                    name
                )));
            }
            let r = color_channel(name, &list[0])?;
            let g = color_channel(name, &list[1])?;
            let b = color_channel(name, &list[2])?;
            let a = if list.len() == 4 {
                color_channel(name, &list[3])?
            } else {
                255
            };
            Ok((r, g, b, a))
        }
        Value::String(s) => {
            let s = s.trim().trim_start_matches('#');
            if s.len() == 6 {
                let r = u8::from_str_radix(&s[0..2], 16)
                    .map_err(|_| error(format!("'{}': invalid color '{}'", name, s)))?;
                let g = u8::from_str_radix(&s[2..4], 16)
                    .map_err(|_| error(format!("'{}': invalid color '{}'", name, s)))?;
                let b = u8::from_str_radix(&s[4..6], 16)
                    .map_err(|_| error(format!("'{}': invalid color '{}'", name, s)))?;
                Ok((r, g, b, 255))
            } else {
                Err(error(format!(
                    "'{}' expects a color string like \"#RRGGBB\"",
                    name
                )))
            }
        }
        Value::Number(n) => {
            let n = *n as u32;
            let r = ((n >> 16) & 0xFF) as u8;
            let g = ((n >> 8) & 0xFF) as u8;
            let b = (n & 0xFF) as u8;
            Ok((r, g, b, 255))
        }
        other => Err(expected(
            name,
            "a color ([r,g,b], \"#RRGGBB\", or number)",
            other,
        )),
    }
}

fn color_channel(name: &str, value: &Value) -> Result<u8, GoonError> {
    let n = number_value(name, value)?;
    if !(0.0..=255.0).contains(&n) {
        return Err(error(format!(
            "'{}' expects a color channel between 0 and 255",
            name
        )));
    }
    Ok(n as u8)
}

#[allow(clippy::too_many_arguments)]
fn draw_line(
    c: &mut crate::value::CanvasData,
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
    r: u8,
    g: u8,
    b: u8,
    a: u8,
) {
    let mut x = x0;
    let mut y = y0;
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        c.set_pixel(x, y, r, g, b, a);
        if x == x1 && y == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rect(
    c: &mut crate::value::CanvasData,
    x: i64,
    y: i64,
    w: i64,
    h: i64,
    r: u8,
    g: u8,
    b: u8,
    a: u8,
    fill: bool,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    if fill {
        for yy in y..(y + h) {
            for xx in x..(x + w) {
                c.set_pixel(xx, yy, r, g, b, a);
            }
        }
    } else {
        for xx in x..(x + w) {
            c.set_pixel(xx, y, r, g, b, a);
            c.set_pixel(xx, y + h - 1, r, g, b, a);
        }
        for yy in y..(y + h) {
            c.set_pixel(x, yy, r, g, b, a);
            c.set_pixel(x + w - 1, yy, r, g, b, a);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_circle(
    c: &mut crate::value::CanvasData,
    cx: i64,
    cy: i64,
    radius: i64,
    r: u8,
    g: u8,
    b: u8,
    a: u8,
    fill: bool,
) {
    let mut x = radius;
    let mut y = 0i64;
    let mut err = 0i64;
    while x >= y {
        if fill {
            for xx in (cx - x)..=(cx + x) {
                c.set_pixel(xx, cy + y, r, g, b, a);
                c.set_pixel(xx, cy - y, r, g, b, a);
            }
            for xx in (cx - y)..=(cx + y) {
                c.set_pixel(xx, cy + x, r, g, b, a);
                c.set_pixel(xx, cy - x, r, g, b, a);
            }
        } else {
            c.set_pixel(cx + x, cy + y, r, g, b, a);
            c.set_pixel(cx + y, cy + x, r, g, b, a);
            c.set_pixel(cx - y, cy + x, r, g, b, a);
            c.set_pixel(cx - x, cy + y, r, g, b, a);
            c.set_pixel(cx - x, cy - y, r, g, b, a);
            c.set_pixel(cx - y, cy - x, r, g, b, a);
            c.set_pixel(cx + y, cy - x, r, g, b, a);
            c.set_pixel(cx + x, cy - y, r, g, b, a);
        }
        y += 1;
        err += 1 + 2 * y;
        if 2 * (err - x) + 1 > 0 {
            x -= 1;
            err += 1 - 2 * x;
        }
    }
}

fn save_canvas(c: &crate::value::CanvasData, path: &str) -> Result<(), String> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".ppm") {
        let mut out = format!("P6\n{} {}\n255\n", c.width, c.height).into_bytes();
        for px in c.pixels.as_chunks::<4>().0 {
            out.push(px[0]);
            out.push(px[1]);
            out.push(px[2]);
        }
        fs::write(path, out).map_err(|e| e.to_string())
    } else {
        // BMP 24-bit
        let row_size = (c.width * 3).div_ceil(4) * 4;
        let pixel_data_size = row_size * c.height;
        let file_size = 54 + pixel_data_size;
        let mut out = Vec::with_capacity(file_size);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&(file_size as u32).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&(c.width as i32).to_le_bytes());
        out.extend_from_slice(&(c.height as i32).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&24u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(pixel_data_size as u32).to_le_bytes());
        out.extend_from_slice(&2835u32.to_le_bytes());
        out.extend_from_slice(&2835u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        for y in (0..c.height).rev() {
            for x in 0..c.width {
                let i = (y * c.width + x) * 4;
                out.push(c.pixels[i + 2]);
                out.push(c.pixels[i + 1]);
                out.push(c.pixels[i]);
            }
            let padding = row_size - (c.width * 3);
            if padding > 0 {
                out.extend(std::iter::repeat_n(0u8, padding));
            }
        }
        fs::write(path, out).map_err(|e| e.to_string())
    }
}
