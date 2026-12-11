use std::cell::RefCell;
use std::collections::HashMap;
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
    ReadBytes,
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
    NativeCompile,
    RunBytecode,
    Hardware,
    HttpRequest,
    HttpListen,
    HttpAccept,
    HttpRespond,
    HttpClose,
    HttpUpgrade,
    WsConnect,
    WsSend,
    WsReceive,
    WsClose,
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
    Pid,
    Platform,
    MemoryUsage,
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
    UiWebview,
    UiWebviewNavigate,
    UiWebviewHtml,
    UiWebviewEval,
    UiWebviewUrl,
    UiWebviewTitle,
    UiWebviewReady,
    UiWebviewReload,
    UiWebviewBack,
    UiWebviewForward,
    UiWebviewStop,
    UiWebviewFocus,
    UiWebviewMessages,
    MicDevices,
    MicStart,
    MicStop,
    MicLevel,
    MicTime,
    MicState,
    MicCancel,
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
    ImageDecode,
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
    define(&["readBytes"], NativeKind::ReadBytes);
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
    define(&["nativeCompile", "jit"], NativeKind::NativeCompile);
    define(&["runBytecode"], NativeKind::RunBytecode);
    define(&["hardware", "systemInfo"], NativeKind::Hardware);
    define(&["httpRequest", "fetch"], NativeKind::HttpRequest);
    define(&["httpListen"], NativeKind::HttpListen);
    define(&["httpAccept"], NativeKind::HttpAccept);
    define(&["httpRespond"], NativeKind::HttpRespond);
    define(&["httpClose"], NativeKind::HttpClose);
    define(&["httpUpgrade"], NativeKind::HttpUpgrade);
    define(&["wsConnect"], NativeKind::WsConnect);
    define(&["wsSend"], NativeKind::WsSend);
    define(&["wsReceive"], NativeKind::WsReceive);
    define(&["wsClose"], NativeKind::WsClose);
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
    define(&["imageDecode", "decodeImage"], NativeKind::ImageDecode);

    define(&["copyFile", "cp"], NativeKind::CopyFile);
    define(&["exePath", "executablePath"], NativeKind::ExePath);
    define(&["scriptPath", "sourcePath"], NativeKind::ScriptPath);
    define(&["pid"], NativeKind::Pid);
    define(&["platform"], NativeKind::Platform);
    define(&["memoryUsage"], NativeKind::MemoryUsage);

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
    define(&["uiWebview"], NativeKind::UiWebview);
    define(&["uiWebviewNavigate"], NativeKind::UiWebviewNavigate);
    define(&["uiWebviewHtml"], NativeKind::UiWebviewHtml);
    define(&["uiWebviewEval"], NativeKind::UiWebviewEval);
    define(&["uiWebviewUrl"], NativeKind::UiWebviewUrl);
    define(&["uiWebviewTitle"], NativeKind::UiWebviewTitle);
    define(&["uiWebviewReady"], NativeKind::UiWebviewReady);
    define(&["uiWebviewReload"], NativeKind::UiWebviewReload);
    define(&["uiWebviewBack"], NativeKind::UiWebviewBack);
    define(&["uiWebviewForward"], NativeKind::UiWebviewForward);
    define(&["uiWebviewStop"], NativeKind::UiWebviewStop);
    define(&["uiWebviewFocus"], NativeKind::UiWebviewFocus);
    define(&["uiWebviewMessages"], NativeKind::UiWebviewMessages);
    define(&["micDevices", "microphoneDevices"], NativeKind::MicDevices);
    define(&["micStart"], NativeKind::MicStart);
    define(&["micStop"], NativeKind::MicStop);
    define(&["micLevel"], NativeKind::MicLevel);
    define(&["micTime"], NativeKind::MicTime);
    define(&["micState"], NativeKind::MicState);
    define(&["micCancel"], NativeKind::MicCancel);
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
                Value::String(text) => {
                    if text.is_ascii() {
                        Ok(Value::Number(text.len() as f64))
                    } else {
                        Ok(Value::Number(text.chars().count() as f64))
                    }
                }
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
                if !matches!(comparator, Value::Function(_) | Value::Native(_) | Value::Jit(_)) {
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
                    // ASCII strings (the common case) can be sliced by byte.
                    if text.is_ascii() {
                        let (start, end) = slice_bounds(text.len(), start, end);
                        return Ok(Value::string(text[start..end].to_string()));
                    }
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
            if !matches!(callee, Value::Function(_) | Value::Native(_) | Value::Jit(_)) {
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
        ReadBytes => {
            exact(name, &args, 1)?;
            let path = string_arg(name, &args, 0)?;
            let bytes = fs::read(&path)
                .map_err(|problem| error(format!("cannot read '{}': {}", path, problem)))?;
            Ok(Value::list(
                bytes.into_iter().map(|byte| Value::Number(byte as f64)).collect(),
            ))
        }
        WriteFile => {
            exact(name, &args, 2)?;
            let path = string_arg(name, &args, 0)?;
            // A list of numbers 0-255 writes raw bytes (binary files); a
            // string is written as UTF-8 text.
            let bytes: Vec<u8> = match &args[1] {
                Value::String(text) => text.as_bytes().to_vec(),
                Value::List(list) => {
                    let list = list.borrow();
                    let mut bytes = Vec::with_capacity(list.len());
                    for (index, value) in list.iter().enumerate() {
                        match value {
                            Value::Number(number)
                                if number.is_finite()
                                    && number.fract() == 0.0
                                    && (0.0..=255.0).contains(number) =>
                            {
                                bytes.push(*number as u8)
                            }
                            other => {
                                return Err(error(format!(
                                    "'{}' expects byte {} to be an integer from 0 to 255, got {}",
                                    name,
                                    index,
                                    format_value(other)
                                )))
                            }
                        }
                    }
                    bytes
                }
                other => format_value(other).into_bytes(),
            };
            fs::write(&path, bytes)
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
            let mut child = std::process::Command::new(&command);
            child.args(&cmd_args);
            #[cfg(windows)]
            {
                // stdout/stderr are piped, so the child never needs a console
                // window; without this, GUI apps flash a cmd window per call.
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                child.creation_flags(CREATE_NO_WINDOW);
            }
            let output = child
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
        NativeCompile => {
            exact(name, &args, 1)?;
            match &args[0] {
                Value::Function(function) => {
                    let compiled = crate::native::compile(function)
                        .map_err(|message| error(format!("'{}': {}", name, message)))?;
                    Ok(Value::Jit(compiled))
                }
                other => Err(expected(name, "a function", other)),
            }
        }
        Hardware => {
            exact(name, &args, 0)?;
            Ok(crate::hardware::info())
        }
        RunBytecode => {
            if args.is_empty() || args.len() > 2 {
                return Err(error(format!(
                    "'{}' expects 1 or 2 arguments (chunk, options?), got {}",
                    name,
                    args.len()
                )));
            }
            let chunk = crate::vm::chunk_from_value(&args[0])
                .map_err(|message| error(format!("'{}': {}", name, message)))?;
            // The options map lets a compiler give the compiled program its
            // own script path (for import) and arguments (for args()).
            let saved_script = interp.script.clone();
            let saved_args = interp.args.clone();
            if let Some(options) = args.get(1) {
                match options {
                    Value::Map(map) => {
                        let map = map.borrow();
                        if let Some(Value::String(script)) = map.get("script") {
                            interp.script = Some((**script).clone());
                        }
                        if let Some(value) = map.get("args") {
                            let items = match value {
                                Value::List(items) => items.borrow().clone(),
                                other => {
                                    return Err(expected(name, "a list of argument strings", other))
                                }
                            };
                            let mut arguments = Vec::new();
                            for item in &items {
                                match item {
                                    Value::String(text) => arguments.push((**text).clone()),
                                    other => {
                                        return Err(expected(
                                            name,
                                            "a list of argument strings",
                                            other,
                                        ))
                                    }
                                }
                            }
                            interp.args = arguments;
                        }
                    }
                    other => return Err(expected(name, "an options map", other)),
                }
            }
            // A fresh child of the globals keeps the compiled program's
            // top-level declarations away from the compiler's own globals.
            let env = Env::child(&interp.globals);
            let result = crate::vm::run(interp, chunk, env, true);
            let script = interp.script.clone();
            interp.script = saved_script;
            interp.args = saved_args;
            match result {
                Ok(value) => Ok(value),
                Err(error) => match error.kind {
                    crate::error::ErrorKind::Exit(_) => Err(error),
                    _ => {
                        // Report the compiled program's error against its own
                        // source, not the compiler that is running it.
                        if let Some(path) = &script {
                            if let Ok(source) = std::fs::read_to_string(path) {
                                eprint!(
                                    "{}",
                                    crate::error::render_error(&error, path, &source)
                                );
                                return Err(crate::error::GoonError::exit(1));
                            }
                        }
                        Err(error)
                    }
                },
            }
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
        HttpListen => http_listen(name, &args),
        HttpAccept => http_accept(name, &args),
        HttpRespond => http_respond(name, &args),
        HttpClose => http_close(name, &args),
        HttpUpgrade => http_upgrade(name, &args),
        WsConnect => ws_connect(interp, name, &args),
        WsSend => ws_send(interp, name, &args),
        WsReceive => ws_receive(interp, name, &args),
        WsClose => ws_close(interp, name, &args),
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
        ImageDecode => {
            exact(name, &args, 1)?;
            let bytes = bytes_arg(name, &args, 0)?;
            // No native codec (other platforms) or unrecognised data: nil lets
            // the pure GOON decoders take over.
            let Ok(decoded) = crate::image::decode(&bytes) else {
                return Ok(Value::Nil);
            };
            let mut pixels = Vec::with_capacity(decoded.width * decoded.height);
            for pixel in decoded.pixels.chunks_exact(4) {
                pixels.push(Value::list(vec![
                    Value::Number(pixel[0] as f64),
                    Value::Number(pixel[1] as f64),
                    Value::Number(pixel[2] as f64),
                    Value::Number(pixel[3] as f64),
                ]));
            }
            let mut result = crate::value::MapData::new();
            result.set("width".to_string(), Value::Number(decoded.width as f64));
            result.set("height".to_string(), Value::Number(decoded.height as f64));
            result.set("frames".to_string(), Value::Number(decoded.frames as f64));
            result.set("pixels".to_string(), Value::list(pixels));
            Ok(Value::map(result))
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
        Pid => {
            exact(name, &args, 0)?;
            Ok(Value::Number(std::process::id() as f64))
        }
        Platform => {
            exact(name, &args, 0)?;
            Ok(Value::string(std::env::consts::OS))
        }
        MemoryUsage => {
            exact(name, &args, 0)?;
            let (rss, private, peak) = process_memory();
            let mut map = crate::value::MapData::new();
            let entry = |value: Option<f64>| match value {
                Some(number) => Value::Number(number),
                None => Value::Nil,
            };
            map.set("rss".to_string(), entry(rss));
            map.set("private".to_string(), entry(private));
            map.set("peak".to_string(), entry(peak));
            Ok(Value::map(map))
        }
        UiWindow => {
            exact(name, &args, 3)?;
            let title = string_arg(name, &args, 0)?;
            let width = coordinate_arg(name, &args, 1)?;
            let height = coordinate_arg(name, &args, 2)?;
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
            let x = coordinate_arg(name, &args, 3)?;
            let y = coordinate_arg(name, &args, 4)?;
            let w = coordinate_arg(name, &args, 5)?;
            let h = coordinate_arg(name, &args, 6)?;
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
            if !matches!(callback, Value::Function(_) | Value::Native(_) | Value::Jit(_)) {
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
            let resolved = resolve_module(&requested, interp)?;
            let key = resolved.key.clone();
            if let Some((_, exports)) = interp.loaded_modules.iter().find(|(k, _)| *k == key) {
                return Ok(exports.clone());
            }
            if interp.loading_modules.contains(&key) {
                return Err(error(format!("circular import detected: '{}'", key)));
            }
            let source = resolved.source;
            let mut program = crate::parser::parse_source(&source).map_err(|error| {
                error.with_hint(format!("while importing '{}'", key))
            })?;
            crate::resolver::Resolver::resolve_module(&mut program, interp.globals.visible_names());
            interp.loading_modules.push(key.clone());
            let module_env = Env::child(&interp.globals);
            let saved_script = interp.script.clone();
            interp.script = Some(resolved.origin.display());
            MODULE_STACK.with(|stack| stack.borrow_mut().push(resolved.origin));
            let result = interp.run_in_vm(&program, &module_env);
            MODULE_STACK.with(|stack| stack.borrow_mut().pop());
            interp.script = saved_script;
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
            let width = coordinate_arg(name, &args, 1)?;
            let height = coordinate_arg(name, &args, 2)?;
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
        UiWebview => {
            if args.len() < 5 || args.len() > 6 {
                return Err(error(format!(
                    "'{}' expects 5 or 6 arguments (parent, x, y, width, height, background?)",
                    name
                )));
            }
            let parent = ui_handle(name, &args, 0)?;
            let x = coordinate_arg(name, &args, 1)?;
            let y = coordinate_arg(name, &args, 2)?;
            let width = coordinate_arg(name, &args, 3)?;
            let height = coordinate_arg(name, &args, 4)?;
            let background = match args.get(5) {
                None | Some(Value::Nil) => 0x00FF_FFFF,
                Some(value) => {
                    let (r, g, b, _) = parse_color(name, value)?;
                    ((r as u32) << 16) | ((g as u32) << 8) | b as u32
                }
            };
            let handle = crate::ui::webview(parent, x, y, width, height, background)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Number(handle as f64))
        }
        UiWebviewNavigate => {
            exact(name, &args, 2)?;
            let handle = ui_handle(name, &args, 0)?;
            let target = string_arg(name, &args, 1)?;
            crate::ui::webview_navigate(handle, &target)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiWebviewHtml => {
            if args.len() < 2 || args.len() > 3 {
                return Err(error(format!(
                    "'{}' expects 2 or 3 arguments (view, html, base?)",
                    name
                )));
            }
            let handle = ui_handle(name, &args, 0)?;
            let html = string_arg(name, &args, 1)?;
            let base = match args.get(2) {
                None | Some(Value::Nil) => None,
                Some(Value::String(text)) => Some((**text).clone()),
                Some(other) => return Err(expected(name, "a string or nil", other)),
            };
            crate::ui::webview_html(handle, &html, base.as_deref())
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiWebviewEval => {
            exact(name, &args, 2)?;
            let handle = ui_handle(name, &args, 0)?;
            let script = string_arg(name, &args, 1)?;
            Ok(match crate::ui::webview_eval(handle, &script) {
                Some(text) => Value::string(text),
                None => Value::Nil,
            })
        }
        UiWebviewUrl => {
            exact(name, &args, 1)?;
            let handle = ui_handle(name, &args, 0)?;
            Ok(match crate::ui::webview_url(handle) {
                Some(text) => Value::string(text),
                None => Value::Nil,
            })
        }
        UiWebviewTitle => {
            exact(name, &args, 1)?;
            let handle = ui_handle(name, &args, 0)?;
            Ok(match crate::ui::webview_title(handle) {
                Some(text) => Value::string(text),
                None => Value::Nil,
            })
        }
        UiWebviewReady => {
            exact(name, &args, 1)?;
            let handle = ui_handle(name, &args, 0)?;
            Ok(Value::Bool(crate::ui::webview_ready(handle)))
        }
        UiWebviewReload => {
            exact(name, &args, 1)?;
            let handle = ui_handle(name, &args, 0)?;
            crate::ui::webview_reload(handle)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiWebviewBack => {
            exact(name, &args, 1)?;
            let handle = ui_handle(name, &args, 0)?;
            crate::ui::webview_back(handle).map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiWebviewForward => {
            exact(name, &args, 1)?;
            let handle = ui_handle(name, &args, 0)?;
            crate::ui::webview_forward(handle)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiWebviewStop => {
            exact(name, &args, 1)?;
            let handle = ui_handle(name, &args, 0)?;
            crate::ui::webview_stop(handle).map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
        }
        UiWebviewFocus => {
            exact(name, &args, 1)?;
            let handle = ui_handle(name, &args, 0)?;
            crate::ui::webview_focus(handle);
            Ok(Value::Nil)
        }
        UiWebviewMessages => {
            exact(name, &args, 1)?;
            let handle = ui_handle(name, &args, 0)?;
            match crate::ui::webview_messages(handle) {
                Some(messages) => Ok(Value::list(
                    messages.into_iter().map(Value::string).collect(),
                )),
                None => Ok(Value::Nil),
            }
        }
        MicDevices => {
            exact(name, &args, 0)?;
            Ok(crate::hardware::input_audio_devices())
        }
        MicStart => {
            if args.len() > 1 {
                return Err(error(format!(
                    "'{}' expects 0 or 1 argument (options?), got {}",
                    name,
                    args.len()
                )));
            }
            let mut device = None;
            let mut sample_rate = 44100u32;
            let mut channels = 1u16;
            let mut seconds = 10.0f64;
            match args.first() {
                None | Some(Value::Nil) => {}
                Some(Value::Map(map)) => {
                    let map = map.borrow();
                    if let Some(value) = map_get(&map, &["device"]) {
                        let index = integer_value(name, value)?;
                        if index < 0 || index > u32::MAX as i64 {
                            return Err(error(format!(
                                "'{}': device must be an index from 0, got {}",
                                name, index
                            )));
                        }
                        device = Some(index as u32);
                    }
                    if let Some(value) = map_get(&map, &["sampleRate", "sample_rate"]) {
                        let rate = integer_value(name, value)?;
                        if !(8000..=192000).contains(&rate) {
                            return Err(error(format!(
                                "'{}': sampleRate must be between 8000 and 192000, got {}",
                                name, rate
                            )));
                        }
                        sample_rate = rate as u32;
                    }
                    if let Some(value) = map_get(&map, &["channels"]) {
                        let count = integer_value(name, value)?;
                        if !(1..=8).contains(&count) {
                            return Err(error(format!(
                                "'{}': channels must be between 1 and 8, got {}",
                                name, count
                            )));
                        }
                        channels = count as u16;
                    }
                    if let Some(value) = map_get(&map, &["seconds", "duration"]) {
                        seconds = number_value(name, value)?;
                    }
                }
                Some(other) => return Err(expected(name, "an options map or nil", other)),
            }
            let handle = crate::microphone::start(device, sample_rate, channels, seconds)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Number(handle as f64))
        }
        MicStop => {
            exact(name, &args, 1)?;
            let handle = recorder_handle(name, &args, 0)?;
            crate::microphone::stop(handle).map_err(|e| error(format!("'{}': {}", name, e)))
        }
        MicLevel => {
            exact(name, &args, 1)?;
            let handle = recorder_handle(name, &args, 0)?;
            let level = crate::microphone::level(handle)
                .map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Number(level))
        }
        MicTime => {
            exact(name, &args, 1)?;
            let handle = recorder_handle(name, &args, 0)?;
            let seconds =
                crate::microphone::time(handle).map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Number(seconds))
        }
        MicState => {
            exact(name, &args, 1)?;
            let handle = recorder_handle(name, &args, 0)?;
            crate::microphone::state(handle).map_err(|e| error(format!("'{}': {}", name, e)))
        }
        MicCancel => {
            exact(name, &args, 1)?;
            let handle = recorder_handle(name, &args, 0)?;
            crate::microphone::cancel(handle).map_err(|e| error(format!("'{}': {}", name, e)))?;
            Ok(Value::Nil)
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
            let x = coordinate_arg(name, &args, 1)?;
            let y = coordinate_arg(name, &args, 2)?;
            let width = coordinate_arg(name, &args, 3)?;
            let height = coordinate_arg(name, &args, 4)?;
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
            let x = coordinate_arg(name, &args, 1)?;
            let y = coordinate_arg(name, &args, 2)?;
            let width = coordinate_arg(name, &args, 3)?;
            let height = coordinate_arg(name, &args, 4)?;
            let color = color_value(name, &args[5])?;
            let line_width = if args.len() > 6 {
                coordinate_arg(name, &args, 6)?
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
            let x = coordinate_arg(name, &args, 1)?;
            let y = coordinate_arg(name, &args, 2)?;
            let width = coordinate_arg(name, &args, 3)?;
            let height = coordinate_arg(name, &args, 4)?;
            let radius = coordinate_arg(name, &args, 5)?;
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
            let x = coordinate_arg(name, &args, 1)?;
            let y = coordinate_arg(name, &args, 2)?;
            let width = coordinate_arg(name, &args, 3)?;
            let height = coordinate_arg(name, &args, 4)?;
            let radius = coordinate_arg(name, &args, 5)?;
            let color = color_value(name, &args[6])?;
            let line_width = if args.len() > 7 {
                coordinate_arg(name, &args, 7)?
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
            let x1 = coordinate_arg(name, &args, 1)?;
            let y1 = coordinate_arg(name, &args, 2)?;
            let x2 = coordinate_arg(name, &args, 3)?;
            let y2 = coordinate_arg(name, &args, 4)?;
            let color = color_value(name, &args[5])?;
            let line_width = if args.len() > 6 {
                coordinate_arg(name, &args, 6)?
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
            let center_x = coordinate_arg(name, &args, 1)?;
            let center_y = coordinate_arg(name, &args, 2)?;
            let radius = coordinate_arg(name, &args, 3)?;
            let color = color_value(name, &args[4])?;
            let line_width = if args.len() > 5 {
                coordinate_arg(name, &args, 5)?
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
            let center_x = coordinate_arg(name, &args, 1)?;
            let center_y = coordinate_arg(name, &args, 2)?;
            let radius = coordinate_arg(name, &args, 3)?;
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
            let x = coordinate_arg(name, &args, 1)?;
            let y = coordinate_arg(name, &args, 2)?;
            let width = coordinate_arg(name, &args, 3)?;
            let height = coordinate_arg(name, &args, 4)?;
            let color = color_value(name, &args[5])?;
            let line_width = if args.len() > 6 {
                coordinate_arg(name, &args, 6)?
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
            let x = coordinate_arg(name, &args, 1)?;
            let y = coordinate_arg(name, &args, 2)?;
            let width = coordinate_arg(name, &args, 3)?;
            let height = coordinate_arg(name, &args, 4)?;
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
            let x = coordinate_arg(name, &args, 2)?;
            let y = coordinate_arg(name, &args, 3)?;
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
            let x = coordinate_arg(name, &args, 1)?;
            let y = coordinate_arg(name, &args, 2)?;
            let width = coordinate_arg(name, &args, 3)?;
            let height = coordinate_arg(name, &args, 4)?;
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
            let x = coordinate_arg(name, &args, 2)?;
            let y = coordinate_arg(name, &args, 3)?;
            let width = if args.len() > 4 {
                coordinate_arg(name, &args, 4)?
            } else {
                0
            };
            let height = if args.len() > 5 {
                coordinate_arg(name, &args, 5)?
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
        ReadFile | ReadBytes | FileExists | ReadDir | Cwd | Chdir | Import => FS_READ,
        WriteFile | Mkdir | MkdirAll | RemoveFile | RemoveDir | Rename => FS_WRITE,
        CopyFile => FS_READ | FS_WRITE,
        Exec => PROCESS,
        HttpRequest | HttpListen | HttpAccept | HttpRespond | HttpClose | HttpUpgrade | WsConnect
        | WsSend | WsReceive | WsClose => NET,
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
        | UiDrawEllipse | UiFillEllipse | UiDrawText | UiTextSize | UiDrawGradient | UiWebview
        | UiWebviewNavigate | UiWebviewHtml | UiWebviewEval | UiWebviewUrl | UiWebviewTitle
        | UiWebviewReady | UiWebviewReload | UiWebviewBack | UiWebviewForward | UiWebviewStop
        | UiWebviewFocus | UiWebviewMessages | MicDevices | MicStart | MicStop | MicLevel
        | MicTime | MicState | MicCancel => UI,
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
/// Where a module came from: a file on disk or the executable's bundle.
#[derive(Clone)]
enum ModuleOrigin {
    File(PathBuf),
    Bundle(String),
}

impl ModuleOrigin {
    fn display(&self) -> String {
        match self {
            ModuleOrigin::File(path) => path.to_string_lossy().into_owned(),
            ModuleOrigin::Bundle(path) => path.clone(),
        }
    }
}

struct ResolvedModule {
    key: String,
    source: String,
    origin: ModuleOrigin,
}

thread_local! {
    /// Modules currently executing, innermost last. Relative imports resolve
    /// against the innermost module.
    static MODULE_STACK: RefCell<Vec<ModuleOrigin>> = RefCell::new(Vec::new());
}

/// Normalizes a module path to forward slashes without `.` or `..` parts.
fn normalize_module_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn module_names(requested: &str) -> Vec<String> {
    let mut names = vec![requested.to_string()];
    if !requested.ends_with(".goon") {
        names.push(format!("{}.goon", requested));
        names.push(format!("{}/index.goon", requested.trim_end_matches('/')));
    }
    if !requested.starts_with("lib/") && !requested.starts_with("lib\\") {
        names.push(format!("lib/{}.goon", requested));
        names.push(format!("lib/{}", requested));
    }
    names
}

fn bundle_module(path: &str) -> Option<String> {
    let modules = crate::wrap::embedded_modules()?;
    let path = normalize_module_path(path);
    modules
        .iter()
        .find(|module| normalize_module_path(&module.path) == path)
        .map(|module| module.source.clone())
}

fn resolve_module(requested: &str, interp: &Interpreter) -> Result<ResolvedModule, GoonError> {
    let names = module_names(requested);

    // Modules bundled into the executable win, so a built project behaves
    // the same wherever it runs.
    if crate::wrap::embedded_modules().is_some() {
        let base = MODULE_STACK.with(|stack| match stack.borrow().last() {
            Some(ModuleOrigin::Bundle(path)) => Path::new(path)
                .parent()
                .map(|parent| parent.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default(),
            _ => String::new(),
        });
        for name in &names {
            let candidate = normalize_module_path(&format!("{}/{}", base, name));
            if let Some(source) = bundle_module(&candidate) {
                return Ok(ResolvedModule {
                    key: format!("bundle:{}", candidate),
                    source,
                    origin: ModuleOrigin::Bundle(candidate),
                });
            }
        }
    }

    let direct = Path::new(requested);
    let mut candidates: Vec<PathBuf> = Vec::new();
    if direct.is_absolute() {
        candidates.push(direct.to_path_buf());
    } else {
        let mut bases: Vec<PathBuf> = Vec::new();
        // The module doing the import comes first.
        let bundled = MODULE_STACK.with(|stack| {
            let stack = stack.borrow();
            match stack.last() {
                Some(ModuleOrigin::File(path)) => {
                    if let Some(parent) = path.parent() {
                        bases.push(parent.to_path_buf());
                    }
                    false
                }
                Some(ModuleOrigin::Bundle(_)) => true,
                None => false,
            }
        });
        if !bundled {
            if let Some(script) = &interp.script {
                if let Some(parent) = Path::new(script).parent() {
                    if !parent.as_os_str().is_empty() {
                        bases.push(parent.to_path_buf());
                    }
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
        for base in bases {
            for name in &names {
                candidates.push(base.join(name));
            }
        }
    }

    for candidate in &candidates {
        let file = if candidate.is_file() {
            Some(candidate.clone())
        } else if candidate.is_dir() {
            let index = candidate.join("index.goon");
            if index.is_file() {
                Some(index)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(file) = file {
            let source = fs::read_to_string(&file).map_err(|problem| {
                error(format!(
                    "cannot read module '{}': {}",
                    file.display(),
                    problem
                ))
            })?;
            let path = fs::canonicalize(&file).unwrap_or(file);
            return Ok(ResolvedModule {
                key: path.to_string_lossy().into_owned(),
                source,
                origin: ModuleOrigin::File(path),
            });
        }
    }
    Err(
        error(format!("module not found: '{}'", requested)).with_hint(
            "modules are searched next to the importing module and the script, in the current directory, in lib/, and in the executable bundle",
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

fn bytes_arg(name: &str, args: &[Value], index: usize) -> Result<Vec<u8>, GoonError> {
    match args.get(index) {
        Some(Value::String(text)) => Ok(text.as_bytes().to_vec()),
        Some(Value::List(list)) => {
            let list = list.borrow();
            let mut bytes = Vec::with_capacity(list.len());
            for (position, value) in list.iter().enumerate() {
                match value {
                    Value::Number(number)
                        if number.is_finite()
                            && number.fract() == 0.0
                            && (0.0..=255.0).contains(number) =>
                    {
                        bytes.push(*number as u8)
                    }
                    other => {
                        return Err(error(format!(
                            "'{}' expects byte {} to be an integer from 0 to 255, got {}",
                            name,
                            position,
                            format_value(other)
                        )))
                    }
                }
            }
            Ok(bytes)
        }
        Some(other) => Err(expected(name, "a string or a byte list", other)),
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

fn recorder_handle(name: &str, args: &[Value], index: usize) -> Result<usize, GoonError> {
    let value = integer_arg(name, args, index)?;
    if value <= 0 || value as u64 > usize::MAX as u64 {
        return Err(error(format!(
            "'{}' expects a valid recorder handle, got {}",
            name, value
        )));
    }
    Ok(value as usize)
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

// ------------------------------ Memory info --------------------------------

#[cfg(windows)]
fn process_memory() -> (Option<f64>, Option<f64>, Option<f64>) {
    #[repr(C)]
    #[derive(Default)]
    struct CountersEx {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
        private_usage: usize,
    }
    #[link(name = "psapi")]
    extern "system" {
        fn GetProcessMemoryInfo(process: isize, counters: *mut CountersEx, size: u32) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
    }
    let mut counters = CountersEx::default();
    counters.cb = std::mem::size_of::<CountersEx>() as u32;
    let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
    if ok == 0 {
        return (None, None, None);
    }
    (
        Some(counters.working_set_size as f64),
        Some(counters.private_usage as f64),
        Some(counters.peak_working_set_size as f64),
    )
}

#[cfg(target_os = "linux")]
fn process_memory() -> (Option<f64>, Option<f64>, Option<f64>) {
    let rss = fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|text| {
            text.split_whitespace()
                .nth(1)
                .and_then(|value| value.parse::<f64>().ok())
        })
        .map(|pages| pages * 4096.0);
    let peak = fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|text| {
            text.lines()
                .find(|line| line.starts_with("VmHWM:"))
                .and_then(|line| line.split_whitespace().nth(1))
                .and_then(|value| value.parse::<f64>().ok())
        })
        .map(|kilobytes| kilobytes * 1024.0);
    (rss, None, peak)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn process_memory() -> (Option<f64>, Option<f64>, Option<f64>) {
    (None, None, None)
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
        Value::Jit(f) => write_json_string(&format!("<jit {}>", f.name), out),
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

// ------------------------------ HTTP server --------------------------------
//
// The native side only handles sockets and HTTP framing. The server loop and
// routing live in Goon (lib/server.goon), so the self-hosted engine can serve
// requests too by forwarding these four builtins.

#[derive(Default)]
struct HttpState {
    next_id: u64,
    listeners: HashMap<u64, std::net::TcpListener>,
    connections: HashMap<u64, std::net::TcpStream>,
}

thread_local! {
    static HTTP_STATE: RefCell<HttpState> = RefCell::new(HttpState::default());
}

const HTTP_MAX_HEADER_BYTES: usize = 64 * 1024;
const HTTP_MAX_BODY_BYTES: usize = 16 * 1024 * 1024;

struct HttpRequestData {
    method: String,
    target: String,
    path: String,
    query: String,
    version: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

fn http_next_id() -> u64 {
    HTTP_STATE.with(|state| {
        let mut state = state.borrow_mut();
        state.next_id += 1;
        state.next_id
    })
}

fn http_handle_id(name: &str, value: &Value) -> Result<u64, GoonError> {
    match value {
        Value::Number(number) => {
            if number.is_finite() && number.fract() == 0.0 && *number > 0.0 {
                Ok(*number as u64)
            } else {
                Err(error(format!("'{}' expects a valid server handle", name)))
            }
        }
        Value::Map(map) => match map.borrow().get("_id") {
            Some(Value::Number(number)) if *number > 0.0 => Ok(*number as u64),
            _ => Err(error(format!(
                "'{}' expects a handle created by httpListen or httpAccept",
                name
            ))),
        },
        other => Err(expected(name, "a server handle", other)),
    }
}

fn http_port(name: &str, number: f64) -> Result<u16, GoonError> {
    if !number.is_finite() || number.fract() != 0.0 || !(0.0..=65535.0).contains(&number) {
        return Err(error(format!(
            "'{}' expects a port between 0 and 65535, got {}",
            name, number
        )));
    }
    Ok(number as u16)
}

fn http_listen(name: &str, args: &[Value]) -> Result<Value, GoonError> {
    if args.len() > 1 {
        return Err(error(format!(
            "'{}' expects 0 or 1 arguments, got {}",
            name,
            args.len()
        )));
    }
    let mut host = "127.0.0.1".to_string();
    let mut port: u16 = 8080;
    match args.first() {
        None | Some(Value::Nil) => {}
        Some(Value::Number(number)) => port = http_port(name, *number)?,
        Some(Value::Map(map)) => {
            let map = map.borrow();
            if let Some(value) = map.get("host") {
                match value {
                    Value::String(text) => host = (**text).clone(),
                    other => return Err(expected(name, "a host string", other)),
                }
            }
            if let Some(value) = map.get("port") {
                match value {
                    Value::Number(number) => port = http_port(name, *number)?,
                    other => return Err(expected(name, "a port number", other)),
                }
            }
        }
        Some(other) => return Err(expected(name, "a port number or options map", other)),
    }

    let listener = std::net::TcpListener::bind((host.as_str(), port))
        .map_err(|e| error(format!("'{}': cannot listen on {}:{}: {}", name, host, port, e)))?;
    let address = listener
        .local_addr()
        .map_err(|e| error(format!("'{}': {}", name, e)))?;
    let id = http_next_id();
    HTTP_STATE.with(|state| state.borrow_mut().listeners.insert(id, listener));

    let url_host = if address.ip().is_unspecified() {
        "localhost".to_string()
    } else {
        match address.ip() {
            std::net::IpAddr::V6(ip) => format!("[{}]", ip),
            std::net::IpAddr::V4(ip) => ip.to_string(),
        }
    };
    let mut result = crate::value::MapData::new();
    result.set("_id".to_string(), Value::Number(id as f64));
    result.set("host".to_string(), Value::string(address.ip().to_string()));
    result.set("port".to_string(), Value::Number(address.port() as f64));
    result.set(
        "url".to_string(),
        Value::string(format!("http://{}:{}/", url_host, address.port())),
    );
    Ok(Value::map(result))
}

fn http_accept(name: &str, args: &[Value]) -> Result<Value, GoonError> {
    exact(name, args, 1)?;
    let listener_id = http_handle_id(name, &args[0])?;
    let listener = HTTP_STATE.with(|state| {
        state
            .borrow()
            .listeners
            .get(&listener_id)
            .and_then(|listener| listener.try_clone().ok())
    });
    let listener = listener
        .ok_or_else(|| error(format!("'{}': unknown or closed server handle", name)))?;

    let (stream, remote) = match listener.accept() {
        Ok(pair) => pair,
        Err(_) => return Ok(Value::Nil),
    };
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(30)));
    let remote = remote.to_string();

    let mut reader = std::io::BufReader::new(stream);
    let parsed = read_http_request(&mut reader);
    let stream = reader.into_inner();
    let connection_id = http_next_id();
    HTTP_STATE.with(|state| state.borrow_mut().connections.insert(connection_id, stream));

    let mut result = crate::value::MapData::new();
    result.set("_id".to_string(), Value::Number(connection_id as f64));
    match parsed {
        Ok(Some(request)) => {
            result.set("method".to_string(), Value::string(request.method));
            result.set("path".to_string(), Value::string(request.path));
            result.set("target".to_string(), Value::string(request.target));
            result.set("queryString".to_string(), Value::string(request.query));
            result.set("version".to_string(), Value::string(request.version));
            // body is lossy text; when the payload is not valid UTF-8 the
            // exact bytes are also exposed as a list of numbers.
            if std::str::from_utf8(&request.body).is_err() {
                let bytes = request
                    .body
                    .iter()
                    .map(|byte| Value::Number(*byte as f64))
                    .collect();
                result.set("bodyBytes".to_string(), Value::list(bytes));
            }
            result.set(
                "body".to_string(),
                Value::string(String::from_utf8_lossy(&request.body).into_owned()),
            );
            result.set("remoteAddr".to_string(), Value::string(remote));
            let mut headers = crate::value::MapData::new();
            for (key, value) in request.headers {
                headers.set(key, Value::string(value));
            }
            result.set("headers".to_string(), Value::map(headers));
        }
        Ok(None) => {
            HTTP_STATE.with(|state| state.borrow_mut().connections.remove(&connection_id));
            return Ok(Value::Nil);
        }
        Err(message) => {
            result.set("method".to_string(), Value::string(""));
            result.set("path".to_string(), Value::string("/"));
            result.set("error".to_string(), Value::string(message));
        }
    }
    Ok(Value::map(result))
}

fn read_http_request(
    reader: &mut std::io::BufReader<std::net::TcpStream>,
) -> Result<Option<HttpRequestData>, String> {
    use std::io::{BufRead, Read};

    let mut request_line = String::new();
    loop {
        request_line.clear();
        let read = reader
            .read_line(&mut request_line)
            .map_err(|e| format!("cannot read the request: {}", e))?;
        if read == 0 {
            return Ok(None);
        }
        if !request_line.trim().is_empty() {
            break;
        }
    }

    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_uppercase();
    let target = parts.next().unwrap_or("").to_string();
    let version = parts.next().unwrap_or("HTTP/1.0").to_string();
    if method.is_empty() || target.is_empty() {
        return Err("malformed request line".to_string());
    }

    let mut headers: Vec<(String, String)> = Vec::new();
    let mut header_bytes = request_line.len();
    loop {
        let mut line = String::new();
        let read = reader
            .read_line(&mut line)
            .map_err(|e| format!("cannot read headers: {}", e))?;
        if read == 0 {
            return Err("connection closed while reading headers".to_string());
        }
        header_bytes += read;
        if header_bytes > HTTP_MAX_HEADER_BYTES {
            return Err("request headers are too large".to_string());
        }
        if line.trim().is_empty() {
            break;
        }
        if let Some((key, value)) = line.split_once(':') {
            headers.push((key.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }

    let header = |wanted: &str| {
        headers
            .iter()
            .find(|(key, _)| key == wanted)
            .map(|(_, value)| value.clone())
    };

    let chunked = header("transfer-encoding")
        .map(|value| value.to_ascii_lowercase().contains("chunked"))
        .unwrap_or(false);

    let mut body: Vec<u8> = Vec::new();
    if chunked {
        loop {
            let mut line = String::new();
            reader
                .read_line(&mut line)
                .map_err(|e| format!("cannot read a chunk: {}", e))?;
            let size_text = line.trim().split(';').next().unwrap_or("0");
            let size =
                usize::from_str_radix(size_text, 16).map_err(|_| "invalid chunk size".to_string())?;
            if size == 0 {
                loop {
                    let mut trailer = String::new();
                    let read = reader
                        .read_line(&mut trailer)
                        .map_err(|e| format!("cannot read trailers: {}", e))?;
                    if read == 0 || trailer.trim().is_empty() {
                        break;
                    }
                }
                break;
            }
            if size > HTTP_MAX_BODY_BYTES || body.len() + size > HTTP_MAX_BODY_BYTES {
                return Err("request body is too large".to_string());
            }
            let mut chunk = vec![0u8; size];
            reader
                .read_exact(&mut chunk)
                .map_err(|e| format!("cannot read the body: {}", e))?;
            body.extend_from_slice(&chunk);
            let mut crlf = [0u8; 2];
            reader
                .read_exact(&mut crlf)
                .map_err(|e| format!("cannot read the body: {}", e))?;
        }
    } else if let Some(length) = header("content-length") {
        let length: usize = length
            .trim()
            .parse()
            .map_err(|_| "invalid Content-Length".to_string())?;
        if length > HTTP_MAX_BODY_BYTES {
            return Err("request body is too large".to_string());
        }
        body.resize(length, 0);
        reader
            .read_exact(&mut body)
            .map_err(|e| format!("cannot read the body: {}", e))?;
    }

    // Absolute-form targets ("GET http://host/path") only keep the path.
    let mut full_target = target.clone();
    if let Some(scheme) = full_target.find("://") {
        let after = full_target[scheme + 3..].to_string();
        full_target = match after.find('/') {
            Some(index) => after[index..].to_string(),
            None => "/".to_string(),
        };
    }
    let (path, query) = match full_target.split_once('?') {
        Some((path, query)) => (path.to_string(), query.to_string()),
        None => (full_target, String::new()),
    };

    Ok(Some(HttpRequestData {
        method,
        target,
        path,
        query,
        version,
        headers,
        body,
    }))
}

fn http_status_text(code: u16) -> &'static str {
    match code {
        100 => "Continue",
        101 => "Switching Protocols",
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        206 => "Partial Content",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        304 => "Not Modified",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        406 => "Not Acceptable",
        408 => "Request Timeout",
        409 => "Conflict",
        410 => "Gone",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        418 => "I'm a teapot",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "Unknown",
    }
}

fn http_respond(name: &str, args: &[Value]) -> Result<Value, GoonError> {
    use std::io::Write as IoWrite;

    exact(name, args, 2)?;
    let connection_id = http_handle_id(name, &args[0])?;
    let method = match &args[0] {
        Value::Map(map) => match map.borrow().get("method") {
            Some(Value::String(text)) => text.to_uppercase(),
            _ => "GET".to_string(),
        },
        _ => "GET".to_string(),
    };
    let stream = HTTP_STATE.with(|state| state.borrow_mut().connections.remove(&connection_id));
    let mut stream = stream.ok_or_else(|| {
        error(format!(
            "'{}': unknown request handle (was it already answered?)",
            name
        ))
    })?;

    let mut status = 200i64;
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut body = String::new();
    let mut body_bytes: Option<Vec<u8>> = None;
    match &args[1] {
        Value::Nil => {
            status = 404;
            body = "Not Found".to_string();
        }
        Value::String(text) => body = (**text).clone(),
        Value::List(_) => body_bytes = Some(http_body_bytes(name, &args[1])?),
        Value::Map(map) => {
            let map = map.borrow();
            if let Some(value) = map.get("status") {
                let code = number_value(name, value)?;
                if !code.is_finite() {
                    return Err(error(format!("'{}' expects a finite status", name)));
                }
                status = code.round() as i64;
            }
            if let Some(Value::Map(extra)) = map.get("headers") {
                for (key, value) in extra.borrow().entries() {
                    headers.push((key.clone(), format_value(value)));
                }
            }
            if let Some(value) = map.get("body") {
                body = match value {
                    Value::String(text) => (**text).clone(),
                    Value::Nil => String::new(),
                    Value::List(_) => {
                        body_bytes = Some(http_body_bytes(name, value)?);
                        String::new()
                    }
                    other => json_stringify(other, false),
                };
            }
        }
        other => body = format_value(other),
    }
    let code = status.clamp(100, 599) as u16;
    let body_length = match &body_bytes {
        Some(bytes) => bytes.len(),
        None => body.len(),
    };

    let has_header = |wanted: &str| {
        headers
            .iter()
            .any(|(key, _)| key.eq_ignore_ascii_case(wanted))
    };
    let no_body = method == "HEAD" || code == 204 || code == 304;
    let mut head = format!("HTTP/1.1 {} {}\r\n", code, http_status_text(code));
    if !has_header("content-type") && body_length > 0 {
        if body_bytes.is_some() {
            head.push_str("Content-Type: application/octet-stream\r\n");
        } else {
            head.push_str("Content-Type: text/plain; charset=utf-8\r\n");
        }
    }
    for (key, value) in &headers {
        if key.eq_ignore_ascii_case("content-length")
            || key.eq_ignore_ascii_case("connection")
            || key.eq_ignore_ascii_case("transfer-encoding")
        {
            continue;
        }
        let clean_key = key.replace('\r', " ").replace('\n', " ");
        let clean_value = value.replace('\r', " ").replace('\n', " ");
        head.push_str(&format!("{}: {}\r\n", clean_key, clean_value));
    }
    if code != 204 && code != 304 {
        head.push_str(&format!("Content-Length: {}\r\n", body_length));
    }
    head.push_str("Connection: close\r\n\r\n");

    stream
        .write_all(head.as_bytes())
        .and_then(|_| {
            if no_body {
                Ok(())
            } else if let Some(bytes) = &body_bytes {
                stream.write_all(bytes)
            } else {
                stream.write_all(body.as_bytes())
            }
        })
        .and_then(|_| stream.flush())
        .map_err(|e| error(format!("'{}': cannot write the response: {}", name, e)))?;
    Ok(Value::Nil)
}

// Converts a GOON list of numbers to raw response bytes.
fn http_body_bytes(name: &str, value: &Value) -> Result<Vec<u8>, GoonError> {
    let list = match value {
        Value::List(list) => list.borrow(),
        other => {
            return Err(error(format!(
                "'{}' expects a byte list body, got {}",
                name,
                format_value(other)
            )))
        }
    };
    let mut bytes = Vec::with_capacity(list.len());
    for item in list.iter() {
        match item {
            Value::Number(number)
                if number.is_finite()
                    && number.fract() == 0.0
                    && (0.0..=255.0).contains(number) =>
            {
                bytes.push(*number as u8)
            }
            other => {
                return Err(error(format!(
                    "'{}' expects bytes 0-255 in the body, got {}",
                    name,
                    format_value(other)
                )))
            }
        }
    }
    Ok(bytes)
}

fn http_close(name: &str, args: &[Value]) -> Result<Value, GoonError> {
    exact(name, args, 1)?;
    let listener_id = http_handle_id(name, &args[0])?;
    HTTP_STATE.with(|state| state.borrow_mut().listeners.remove(&listener_id));
    Ok(Value::Nil)
}

// ------------------------------ WebSockets ---------------------------------
//
// RFC 6455 client and server upgrades, without dependencies: the handshake
// uses a small SHA-1 and base64, and frames are masked as the spec requires.

struct WsConnection {
    stream: std::net::TcpStream,
    // Clients mask the frames they send, servers do not.
    mask_frames: bool,
}

#[derive(Default)]
struct WsState {
    next_id: u64,
    connections: HashMap<u64, WsConnection>,
}

thread_local! {
    static WS_STATE: RefCell<WsState> = RefCell::new(WsState::default());
}

const WS_MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

fn ws_next_id() -> u64 {
    WS_STATE.with(|state| {
        let mut state = state.borrow_mut();
        state.next_id += 1;
        state.next_id
    })
}

fn ws_handle_id(name: &str, value: &Value) -> Result<u64, GoonError> {
    match value {
        Value::Number(number)
            if number.is_finite() && number.fract() == 0.0 && *number > 0.0 =>
        {
            Ok(*number as u64)
        }
        Value::Map(map) => match map.borrow().get("_id") {
            Some(Value::Number(number)) if *number > 0.0 => Ok(*number as u64),
            _ => Err(error(format!(
                "'{}' expects a handle created by wsConnect or httpUpgrade",
                name
            ))),
        },
        other => Err(expected(name, "a websocket handle", other)),
    }
}

fn ws_random_bytes(interp: &mut Interpreter, count: usize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(count);
    for _ in 0..count {
        bytes.push((interp.next_random() * 256.0).floor() as u8);
    }
    bytes
}

fn ws_mask(interp: &mut Interpreter) -> [u8; 4] {
    let bytes = ws_random_bytes(interp, 4);
    [bytes[0], bytes[1], bytes[2], bytes[3]]
}

fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::new();
    for chunk in data.chunks(3) {
        let first = chunk[0] as u32;
        let second = chunk.get(1).copied().unwrap_or(0) as u32;
        let third = chunk.get(2).copied().unwrap_or(0) as u32;
        let bits = (first << 16) | (second << 8) | third;
        result.push(TABLE[(bits >> 18) as usize & 63] as char);
        result.push(TABLE[(bits >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            result.push(TABLE[(bits >> 6) as usize & 63] as char);
        } else {
            result.push('=');
        }
        if chunk.len() > 2 {
            result.push(TABLE[bits as usize & 63] as char);
        } else {
            result.push('=');
        }
    }
    result
}

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut state: [u32; 5] = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
    let bit_len = (data.len() as u64) * 8;
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in message.chunks_exact(64) {
        let mut words = [0u32; 80];
        for index in 0..16 {
            words[index] = u32::from_be_bytes([
                chunk[index * 4],
                chunk[index * 4 + 1],
                chunk[index * 4 + 2],
                chunk[index * 4 + 3],
            ]);
        }
        for index in 16..80 {
            words[index] = (words[index - 3]
                ^ words[index - 8]
                ^ words[index - 14]
                ^ words[index - 16])
                .rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) =
            (state[0], state[1], state[2], state[3], state[4]);
        for index in 0..80 {
            let (f, k) = match index {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(words[index]);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
    }
    let mut digest = [0u8; 20];
    for (index, word) in state.iter().enumerate() {
        digest[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

fn ws_write_frame(
    stream: &mut std::net::TcpStream,
    opcode: u8,
    payload: &[u8],
    mask: Option<[u8; 4]>,
) -> std::io::Result<()> {
    use std::io::Write as IoWrite;
    let mut frame = Vec::with_capacity(payload.len() + 14);
    frame.push(0x80 | opcode);
    let length = payload.len();
    let mask_bit = if mask.is_some() { 0x80 } else { 0 };
    if length < 126 {
        frame.push(mask_bit | length as u8);
    } else if length <= u16::MAX as usize {
        frame.push(mask_bit | 126);
        frame.extend_from_slice(&(length as u16).to_be_bytes());
    } else {
        frame.push(mask_bit | 127);
        frame.extend_from_slice(&(length as u64).to_be_bytes());
    }
    match mask {
        Some(mask) => {
            frame.extend_from_slice(&mask);
            for (index, byte) in payload.iter().enumerate() {
                frame.push(byte ^ mask[index % 4]);
            }
        }
        None => frame.extend_from_slice(payload),
    }
    stream.write_all(&frame)?;
    stream.flush()
}

struct WsFrame {
    fin: bool,
    opcode: u8,
    payload: Vec<u8>,
}

fn ws_read_frame(stream: &mut std::net::TcpStream) -> std::io::Result<Option<WsFrame>> {
    use std::io::Read;
    let mut head = [0u8; 2];
    match stream.read_exact(&mut head) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let fin = head[0] & 0x80 != 0;
    let opcode = head[0] & 0x0f;
    let masked = head[1] & 0x80 != 0;
    let mut length = (head[1] & 0x7f) as usize;
    if length == 126 {
        let mut extended = [0u8; 2];
        stream.read_exact(&mut extended)?;
        length = u16::from_be_bytes(extended) as usize;
    } else if length == 127 {
        let mut extended = [0u8; 8];
        stream.read_exact(&mut extended)?;
        let value = u64::from_be_bytes(extended);
        if value > WS_MAX_FRAME_BYTES as u64 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "websocket frame is too large",
            ));
        }
        length = value as usize;
    }
    if length > WS_MAX_FRAME_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "websocket frame is too large",
        ));
    }
    let mut mask = [0u8; 4];
    if masked {
        stream.read_exact(&mut mask)?;
    }
    let mut payload = vec![0u8; length];
    stream.read_exact(&mut payload)?;
    if masked {
        for (index, byte) in payload.iter_mut().enumerate() {
            *byte ^= mask[index % 4];
        }
    }
    Ok(Some(WsFrame {
        fin,
        opcode,
        payload,
    }))
}

fn ws_message_value(opcode: u8, payload: Vec<u8>) -> Value {
    let mut result = crate::value::MapData::new();
    result.set(
        "type".to_string(),
        Value::string(if opcode == 0x2 { "binary" } else { "text" }),
    );
    result.set(
        "text".to_string(),
        Value::string(String::from_utf8_lossy(&payload).into_owned()),
    );
    result.set("bytes".to_string(), Value::Number(payload.len() as f64));
    Value::map(result)
}

fn read_until_headers(stream: &mut std::net::TcpStream) -> std::io::Result<String> {
    use std::io::Read;
    let mut data = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        stream.read_exact(&mut byte)?;
        data.push(byte[0]);
        if data.len() > 64 * 1024 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "handshake response is too large",
            ));
        }
        if data.len() >= 4 && &data[data.len() - 4..] == b"\r\n\r\n" {
            break;
        }
    }
    Ok(String::from_utf8_lossy(&data).into_owned())
}

fn ws_connect(
    interp: &mut Interpreter,
    name: &str,
    args: &[Value],
) -> Result<Value, GoonError> {
    if args.is_empty() || args.len() > 2 {
        return Err(error(format!(
            "'{}' expects 1 or 2 arguments, got {}",
            name,
            args.len()
        )));
    }
    let url = string_arg(name, args, 0)?;
    let mut extra_headers: Vec<(String, String)> = Vec::new();
    let mut timeout_ms = 30000u64;
    if args.len() == 2 {
        match &args[1] {
            Value::Nil => {}
            Value::Map(map) => {
                let map = map.borrow();
                if let Some(Value::Map(extra)) = map.get("headers") {
                    for (key, value) in extra.borrow().entries() {
                        extra_headers.push((key.clone(), format_value(value)));
                    }
                }
                if let Some(value) = map.get("timeout") {
                    timeout_ms = number_value(name, value)?.max(0.0) as u64;
                }
            }
            other => return Err(expected(name, "an options map", other)),
        }
    }

    let lower_url = url.to_ascii_lowercase();
    if lower_url.starts_with("wss://") {
        return Err(error(format!("'{}': wss:// is not supported", name))
            .with_hint("the runtime has no TLS; use ws:// or a local proxy"));
    }
    if !lower_url.starts_with("ws://") {
        return Err(error(format!("'{}': URL must start with ws://", name)));
    }
    let rest = &url[5..];
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return Err(error(format!("'{}': the URL has no host", name)));
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port_text)) => match port_text.parse::<u16>() {
            Ok(port) => (host.to_string(), port),
            Err(_) => (authority.to_string(), 80),
        },
        None => (authority.to_string(), 80),
    };
    let connect_host = if host.starts_with('[') && host.ends_with(']') {
        host[1..host.len() - 1].to_string()
    } else {
        host.clone()
    };

    let mut stream = std::net::TcpStream::connect((connect_host.as_str(), port))
        .map_err(|e| error(format!("'{}': cannot connect to {}:{}: {}", name, host, port, e)))?;
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(timeout_ms)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_millis(timeout_ms)));

    let key = base64_encode(&ws_random_bytes(interp, 16));
    let mut request = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\n",
        path, authority, key
    );
    for (header_name, value) in &extra_headers {
        request.push_str(&format!("{}: {}\r\n", header_name, value));
    }
    request.push_str("\r\n");
    use std::io::Write as IoWrite;
    stream
        .write_all(request.as_bytes())
        .and_then(|_| stream.flush())
        .map_err(|e| error(format!("'{}': cannot send the handshake: {}", name, e)))?;

    let response = read_until_headers(&mut stream)
        .map_err(|e| error(format!("'{}': cannot read the handshake: {}", name, e)))?;
    let mut lines = response.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    if !status_line.contains(" 101") {
        return Err(error(format!(
            "'{}': the server refused the upgrade: {}",
            name,
            status_line.trim()
        )));
    }
    let mut accept = String::new();
    for line in lines {
        if let Some((header_name, value)) = line.split_once(':') {
            if header_name.trim().eq_ignore_ascii_case("sec-websocket-accept") {
                accept = value.trim().to_string();
            }
        }
    }
    let expected_accept = base64_encode(&sha1(format!("{}{}", key, WS_GUID).as_bytes()));
    if accept != expected_accept {
        return Err(error(format!(
            "'{}': invalid Sec-WebSocket-Accept in the handshake",
            name
        )));
    }

    let _ = stream.set_read_timeout(None);
    let id = ws_next_id();
    WS_STATE.with(|state| {
        state.borrow_mut().connections.insert(
            id,
            WsConnection {
                stream,
                mask_frames: true,
            },
        );
    });

    let mut result = crate::value::MapData::new();
    result.set("_id".to_string(), Value::Number(id as f64));
    result.set("url".to_string(), Value::string(url));
    Ok(Value::map(result))
}

fn http_upgrade(name: &str, args: &[Value]) -> Result<Value, GoonError> {
    exact(name, args, 1)?;
    let map = map_arg(name, args, 0)?;
    let connection_id = http_handle_id(name, &args[0])?;
    let header = |wanted: &str| -> Option<String> {
        match map.borrow().get("headers") {
            Some(Value::Map(headers)) => match headers.borrow().get(wanted) {
                Some(Value::String(text)) => Some((**text).clone()),
                _ => None,
            },
            _ => None,
        }
    };
    let upgrade = header("upgrade").unwrap_or_default();
    if !upgrade.to_ascii_lowercase().contains("websocket") {
        return Err(error(format!(
            "'{}': the request is not a websocket upgrade",
            name
        )));
    }
    let connection = header("connection").unwrap_or_default();
    if !connection.to_ascii_lowercase().contains("upgrade") {
        return Err(error(format!(
            "'{}': the request is missing 'Connection: Upgrade'",
            name
        )));
    }
    let key = header("sec-websocket-key")
        .ok_or_else(|| error(format!("'{}': missing Sec-WebSocket-Key", name)))?;
    let accept = base64_encode(&sha1(format!("{}{}", key.trim(), WS_GUID).as_bytes()));

    let mut stream = HTTP_STATE
        .with(|state| state.borrow_mut().connections.remove(&connection_id))
        .ok_or_else(|| error(format!("'{}': unknown or already answered request", name)))?;
    use std::io::Write as IoWrite;
    let response = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
        accept
    );
    stream
        .write_all(response.as_bytes())
        .and_then(|_| stream.flush())
        .map_err(|e| error(format!("'{}': cannot complete the upgrade: {}", name, e)))?;
    let _ = stream.set_read_timeout(None);

    let id = ws_next_id();
    WS_STATE.with(|state| {
        state.borrow_mut().connections.insert(
            id,
            WsConnection {
                stream,
                mask_frames: false,
            },
        );
    });
    map.borrow_mut()
        .set("upgraded".to_string(), Value::Bool(true));

    let mut result = crate::value::MapData::new();
    result.set("_id".to_string(), Value::Number(id as f64));
    result.set("url".to_string(), Value::string(""));
    Ok(Value::map(result))
}

fn ws_send(
    interp: &mut Interpreter,
    name: &str,
    args: &[Value],
) -> Result<Value, GoonError> {
    exact(name, args, 2)?;
    let id = ws_handle_id(name, &args[0])?;
    let payload = match &args[1] {
        Value::String(text) => (**text).clone(),
        other => json_stringify(other, false),
    };
    let mask_frames = WS_STATE
        .with(|state| state.borrow().connections.get(&id).map(|conn| conn.mask_frames))
        .ok_or_else(|| error(format!("'{}': unknown or closed websocket", name)))?;
    let mask = if mask_frames {
        Some(ws_mask(interp))
    } else {
        None
    };
    WS_STATE.with(|state| {
        let mut state = state.borrow_mut();
        let conn = state
            .connections
            .get_mut(&id)
            .ok_or_else(|| error(format!("'{}': unknown or closed websocket", name)))?;
        ws_write_frame(&mut conn.stream, 0x1, payload.as_bytes(), mask)
            .map_err(|e| error(format!("'{}': cannot send: {}", name, e)))
    })?;
    Ok(Value::Nil)
}

fn ws_receive(
    interp: &mut Interpreter,
    name: &str,
    args: &[Value],
) -> Result<Value, GoonError> {
    exact(name, args, 1)?;
    let id = ws_handle_id(name, &args[0])?;
    let mask_frames = WS_STATE
        .with(|state| state.borrow().connections.get(&id).map(|conn| conn.mask_frames))
        .ok_or_else(|| error(format!("'{}': unknown or closed websocket", name)))?;
    let mut fragments: Vec<u8> = Vec::new();
    let mut fragment_opcode = 0u8;
    loop {
        let frame = WS_STATE.with(|state| {
            let mut state = state.borrow_mut();
            let conn = state
                .connections
                .get_mut(&id)
                .ok_or_else(|| error(format!("'{}': unknown or closed websocket", name)))?;
            ws_read_frame(&mut conn.stream)
                .map_err(|e| error(format!("'{}': cannot receive: {}", name, e)))
        })?;
        let frame = match frame {
            Some(frame) => frame,
            None => {
                WS_STATE.with(|state| state.borrow_mut().connections.remove(&id));
                let mut result = crate::value::MapData::new();
                result.set("type".to_string(), Value::string("close"));
                result.set("code".to_string(), Value::Number(1006.0));
                result.set("reason".to_string(), Value::string(""));
                return Ok(Value::map(result));
            }
        };
        match frame.opcode {
            0x9 => {
                let mask = if mask_frames {
                    Some(ws_mask(interp))
                } else {
                    None
                };
                let payload = frame.payload;
                WS_STATE.with(|state| {
                    let mut state = state.borrow_mut();
                    if let Some(conn) = state.connections.get_mut(&id) {
                        let _ = ws_write_frame(&mut conn.stream, 0xA, &payload, mask);
                    }
                });
            }
            0xA => {}
            0x8 => {
                let code = if frame.payload.len() >= 2 {
                    u16::from_be_bytes([frame.payload[0], frame.payload[1]])
                } else {
                    1005
                };
                let reason = if frame.payload.len() > 2 {
                    String::from_utf8_lossy(&frame.payload[2..]).into_owned()
                } else {
                    String::new()
                };
                // Echo a valid code only: 1005/1006/1015 are reserved and must
                // never appear in a frame on the wire.
                let echo: Vec<u8> = if matches!(code, 1000..=1003 | 1007..=1011 | 3000..=4999) {
                    code.to_be_bytes().to_vec()
                } else {
                    Vec::new()
                };
                let mask = if mask_frames {
                    Some(ws_mask(interp))
                } else {
                    None
                };
                WS_STATE.with(|state| {
                    let mut state = state.borrow_mut();
                    if let Some(conn) = state.connections.get_mut(&id) {
                        let _ = ws_write_frame(&mut conn.stream, 0x8, &echo, mask);
                    }
                    state.connections.remove(&id);
                });
                let mut result = crate::value::MapData::new();
                result.set("type".to_string(), Value::string("close"));
                result.set("code".to_string(), Value::Number(code as f64));
                result.set("reason".to_string(), Value::string(reason));
                return Ok(Value::map(result));
            }
            0x1 | 0x2 => {
                if frame.fin {
                    return Ok(ws_message_value(frame.opcode, frame.payload));
                }
                fragments = frame.payload;
                fragment_opcode = frame.opcode;
            }
            0x0 => {
                fragments.extend_from_slice(&frame.payload);
                if frame.fin {
                    return Ok(ws_message_value(fragment_opcode, fragments));
                }
            }
            _ => {}
        }
    }
}

fn ws_close(
    interp: &mut Interpreter,
    name: &str,
    args: &[Value],
) -> Result<Value, GoonError> {
    exact(name, args, 1)?;
    let id = ws_handle_id(name, &args[0])?;
    let mask_frames = WS_STATE
        .with(|state| state.borrow().connections.get(&id).map(|conn| conn.mask_frames))
        .unwrap_or(false);
    let mask = if mask_frames {
        Some(ws_mask(interp))
    } else {
        None
    };
    WS_STATE.with(|state| {
        let mut state = state.borrow_mut();
        if let Some(mut conn) = state.connections.remove(&id) {
            let _ = ws_write_frame(&mut conn.stream, 0x8, &1000u16.to_be_bytes(), mask);
            let _ = conn.stream.shutdown(std::net::Shutdown::Both);
        }
    });
    Ok(Value::Nil)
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
