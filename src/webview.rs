//! Embedded webview for the Win32 desktop toolkit.
//!
//! By default the view is the WebBrowser ActiveX control (the MSHTML engine
//! that ships with Windows) hosted by the ATL window classes. When a CEF
//! runtime is configured (`GOON_CEF_PATH`), the Chromium backend in
//! `webview/cef.rs` takes over instead. Both render HTML, CSS and JavaScript,
//! load local files and URLs, and expose the same automation surface:
//! navigate, load HTML, evaluate script, read the title and URL.
//!
//! Everything comes from the operating system (atl.dll, ole32, oleaut32 and
//! ieframe; optionally libcef.dll), so the runtime stays dependency free.
//! MSHTML pages run in IE11 ("edge") document mode so modern markup renders
//! the way it does in Internet Explorer 11.

#![allow(
    non_snake_case,
    non_camel_case_types,
    dead_code,
    clippy::upper_case_acronyms
)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicUsize, Ordering};

type Hwnd = isize;
type Hinstance = isize;

const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;

const COINIT_APARTMENTTHREADED: u32 = 0x2;
const LOCALE_USER_DEFAULT: u32 = 0x0400;
const DISPATCH_METHOD: u16 = 0x1;
const DISPATCH_PROPERTYGET: u16 = 0x2;
const DISPATCH_PROPERTYPUT: u16 = 0x4;

const VT_EMPTY: u16 = 0;
const VT_I4: u16 = 0x3;
const VT_R8: u16 = 0x5;
const VT_BSTR: u16 = 0x8;
const VT_DISPATCH: u16 = 0x9;
const VT_BOOL: u16 = 0xB;

/// The DISPID of a default member (used to call a JScript function object).
const DISPID_VALUE: i32 = 0;
/// The DISPID used by IDispatch when assigning a property.
const DISPID_PROPERTYPUT: i32 = -3;

/// The two ATL class names that can host an ActiveX control, newest first.
const HOST_CLASSES: [&str; 2] = ["AtlAxWin80", "AtlAxWin"];

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const IID_NULL: Guid = Guid {
    data1: 0,
    data2: 0,
    data3: 0,
    data4: [0; 8],
};

const IID_IDISPATCH: Guid = Guid {
    data1: 0x0002_0400,
    data2: 0,
    data3: 0,
    data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46],
};

/// A VARIANT. The union is two pointer-sized words, which matches both the
/// 16-byte 32-bit layout and the 24-byte 64-bit layout; only the small scalar
/// and BSTR members this module passes are ever inspected.
#[repr(C)]
#[derive(Clone, Copy)]
struct Variant {
    vt: u16,
    reserved1: u16,
    reserved2: u16,
    reserved3: u16,
    data: [usize; 2],
}

#[cfg(target_arch = "x86_64")]
mod cef;

impl Variant {
    fn empty() -> Self {
        Self {
            vt: VT_EMPTY,
            reserved1: 0,
            reserved2: 0,
            reserved3: 0,
            data: [0; 2],
        }
    }

    fn text(value: &str) -> Result<Self, String> {
        let wide = wide(value);
        let bstr = unsafe { SysAllocString(wide.as_ptr()) };
        if bstr.is_null() {
            return Err("the webview could not allocate a string".to_string());
        }
        let mut variant = Self::empty();
        variant.vt = VT_BSTR;
        variant.data[0] = bstr as usize;
        Ok(variant)
    }

    fn string(&self) -> Option<String> {
        match self.vt {
            VT_BSTR => unsafe {
                let pointer = self.data[0] as *const u16;
                if pointer.is_null() {
                    return None;
                }
                let length = SysStringLen(pointer) as usize;
                let slice = std::slice::from_raw_parts(pointer, length);
                Some(String::from_utf16_lossy(slice))
            },
            VT_I4 => Some((self.data[0] as i32).to_string()),
            VT_R8 => {
                #[cfg(target_pointer_width = "64")]
                let bits = self.data[0] as u64;
                #[cfg(target_pointer_width = "32")]
                let bits = self.data[0] as u64 | ((self.data[1] as u64) << 32);
                let number = f64::from_bits(bits);
                if number.fract() == 0.0 && number.abs() < 1e15 {
                    Some((number as i64).to_string())
                } else {
                    Some(number.to_string())
                }
            }
            VT_BOOL => Some(if (self.data[0] as u16) != 0 { "true" } else { "false" }.to_string()),
            _ => None,
        }
    }

    fn dispatch(&self) -> Option<*mut c_void> {
        if self.vt != VT_DISPATCH {
            return None;
        }
        let pointer = self.data[0] as *mut c_void;
        if pointer.is_null() {
            None
        } else {
            Some(pointer)
        }
    }

    fn boolean(value: bool) -> Self {
        let mut variant = Self::empty();
        variant.vt = VT_BOOL;
        variant.data[0] = if value { 0xFFFF } else { 0 };
        variant
    }
}

/// Clears a VARIANT (releasing strings and interfaces) when it goes out of
/// scope, so every dispatch path frees COM memory.
struct Owned(Variant);

impl Owned {
    fn dispatch(&self) -> Option<*mut c_void> {
        self.0.dispatch()
    }

    fn string(&self) -> Option<String> {
        self.0.string()
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            VariantClear(&mut self.0);
        }
    }
}

#[repr(C)]
struct Dispparams {
    arguments: *mut Variant,
    named: *mut i32,
    argument_count: u32,
    named_count: u32,
}

#[repr(C)]
struct IDispatchVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_type_info_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32,
    get_type_info: unsafe extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> i32,
    get_ids_of_names: unsafe extern "system" fn(
        *mut c_void,
        *const Guid,
        *const *const u16,
        u32,
        u32,
        *mut i32,
    ) -> i32,
    invoke: unsafe extern "system" fn(
        *mut c_void,
        i32,
        *const Guid,
        u32,
        u16,
        *mut Dispparams,
        *mut Variant,
        *mut c_void,
        *mut u32,
    ) -> i32,
}

type AtlAxGetControl = unsafe extern "system" fn(Hwnd, *mut *mut c_void) -> i32;

struct Control {
    parent: Hwnd,
    /// The control's IUnknown, kept alive for the lifetime of the view.
    unknown: *mut c_void,
    /// IDispatch, used to call methods and properties by name.
    dispatch: *mut c_void,
    /// The temporary document written by `set_html`, removed on replacement.
    document: Option<PathBuf>,
}

thread_local! {
    static CONTROLS: RefCell<HashMap<Hwnd, Control>> = RefCell::new(HashMap::new());
    static HOST: RefCell<Option<AtlAxGetControl>> = RefCell::new(None);
}

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> Hinstance;
    fn GetProcAddress(module: Hinstance, name: *const u8) -> *mut c_void;
    fn GetModuleHandleW(name: *const u16) -> Hinstance;
}

#[link(name = "user32")]
extern "system" {
    fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Hwnd,
        menu: isize,
        instance: Hinstance,
        parameter: *mut c_void,
    ) -> Hwnd;
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn IsWindow(hwnd: Hwnd) -> i32;
    fn SetFocus(hwnd: Hwnd) -> Hwnd;
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> i32;
}

#[link(name = "oleaut32")]
extern "system" {
    fn SysAllocString(value: *const u16) -> *mut u16;
    fn SysStringLen(value: *const u16) -> u32;
    fn VariantClear(value: *mut Variant) -> i32;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn vtbl(object: *mut c_void) -> &'static IDispatchVtbl {
    &**object.cast::<*const IDispatchVtbl>()
}

unsafe fn query_interface(object: *mut c_void, iid: &Guid) -> Option<*mut c_void> {
    let mut result: *mut c_void = null_mut();
    let status = (vtbl(object).query_interface)(object, iid, &mut result);
    if status < 0 || result.is_null() {
        None
    } else {
        Some(result)
    }
}

unsafe fn release(object: *mut c_void) {
    if !object.is_null() {
        (vtbl(object).release)(object);
    }
}

unsafe fn member_id(object: *mut c_void, name: &str) -> Result<i32, String> {
    let wide_name = wide(name);
    let names = [wide_name.as_ptr()];
    let mut id: i32 = 0;
    let status = (vtbl(object).get_ids_of_names)(
        object,
        &IID_NULL,
        names.as_ptr(),
        1,
        LOCALE_USER_DEFAULT,
        &mut id,
    );
    if status < 0 {
        return Err(format!("the browser has no '{}' member", name));
    }
    Ok(id)
}

unsafe fn invoke_id(
    object: *mut c_void,
    id: i32,
    flags: u16,
    arguments: &mut Vec<Variant>,
) -> Result<Variant, String> {
    // IDispatch passes arguments in reverse order: rgvarg[0] is the last one.
    arguments.reverse();
    let mut parameters = Dispparams {
        arguments: arguments.as_mut_ptr(),
        named: null_mut(),
        argument_count: arguments.len() as u32,
        named_count: 0,
    };

    let mut result = Variant::empty();
    let status = (vtbl(object).invoke)(
        object,
        id,
        &IID_NULL,
        LOCALE_USER_DEFAULT,
        flags,
        &mut parameters,
        &mut result,
        null_mut(),
        null_mut(),
    );

    for argument in arguments.iter_mut() {
        VariantClear(argument);
    }

    if status < 0 {
        VariantClear(&mut result);
        return Err(format!("invocation failed (0x{:08X})", status as u32));
    }
    Ok(result)
}

unsafe fn invoke(
    object: *mut c_void,
    name: &str,
    flags: u16,
    arguments: &mut Vec<Variant>,
) -> Result<Variant, String> {
    let id = member_id(object, name)?;
    invoke_id(object, id, flags, arguments)
        .map_err(|error| format!("'{}': {}", name, error))
}

fn dispatch_of(handle: Hwnd) -> Option<*mut c_void> {
    CONTROLS.with(|controls| controls.borrow().get(&handle).map(|control| control.dispatch))
}

/// Assigns a property such as `Silent`.
unsafe fn put(object: *mut c_void, name: &str, mut value: Variant) -> Result<(), String> {
    let id = member_id(object, name)?;
    let mut named = [DISPID_PROPERTYPUT];
    let mut parameters = Dispparams {
        arguments: &mut value,
        named: named.as_mut_ptr(),
        argument_count: 1,
        named_count: 1,
    };
    let mut result = Variant::empty();
    let status = (vtbl(object).invoke)(
        object,
        id,
        &IID_NULL,
        LOCALE_USER_DEFAULT,
        DISPATCH_PROPERTYPUT,
        &mut parameters,
        &mut result,
        null_mut(),
        null_mut(),
    );
    VariantClear(&mut value);
    VariantClear(&mut result);
    if status < 0 {
        return Err(format!("cannot set '{}' (0x{:08X})", name, status as u32));
    }
    Ok(())
}

fn call(handle: Hwnd, name: &str, arguments: &mut Vec<Variant>) -> Result<Owned, String> {
    let object = dispatch_of(handle).ok_or_else(|| "the webview handle is not valid".to_string())?;
    unsafe { invoke(object, name, DISPATCH_METHOD, arguments).map(Owned) }
}

fn property(handle: Hwnd, name: &str) -> Result<Owned, String> {
    let object = dispatch_of(handle).ok_or_else(|| "the webview handle is not valid".to_string())?;
    unsafe { invoke(object, name, DISPATCH_PROPERTYGET, &mut Vec::new()).map(Owned) }
}

fn property_string(handle: Hwnd, name: &str) -> Option<String> {
    let value = property(handle, name).ok()?;
    value.string()
}

fn ensure_host() -> Result<AtlAxGetControl, String> {
    if let Some(function) = HOST.with(|host| *host.borrow()) {
        return Ok(function);
    }
    let atl = wide("atl.dll");
    let module = unsafe { LoadLibraryW(atl.as_ptr()) };
    if module == 0 {
        return Err("atl.dll is missing, so the webview cannot start".to_string());
    }
    let init = unsafe { GetProcAddress(module, b"AtlAxWinInit\0".as_ptr()) };
    let control = unsafe { GetProcAddress(module, b"AtlAxGetControl\0".as_ptr()) };
    if init.is_null() || control.is_null() {
        return Err("atl.dll does not expose the ATL window host".to_string());
    }
    let init: unsafe extern "system" fn() -> i32 = unsafe { std::mem::transmute(init) };
    if unsafe { init() } == 0 {
        return Err("the ATL window host could not be registered".to_string());
    }
    let control: AtlAxGetControl = unsafe { std::mem::transmute(control) };
    HOST.with(|host| *host.borrow_mut() = Some(control));
    Ok(control)
}

/// Creates a webview inside `parent`, positioned at `x`, `y`.
pub fn create(
    parent: Hwnd,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    background: u32,
) -> Result<Hwnd, String> {
    #[cfg(target_arch = "x86_64")]
    if cef::enabled() {
        return cef::create(parent, x, y, width, height, background);
    }
    if parent == 0 || unsafe { IsWindow(parent) } == 0 {
        return Err("the parent window handle is not valid".to_string());
    }
    let control = ensure_host()?;
    unsafe {
        CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED);
    }

    let program = wide("Shell.Explorer.2");
    let instance = unsafe { GetModuleHandleW(null()) };
    let style = WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN;
    let mut hwnd = 0;
    for class in HOST_CLASSES {
        let class = wide(class);
        hwnd = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                program.as_ptr(),
                style,
                x,
                y,
                width.max(1),
                height.max(1),
                parent,
                0,
                instance,
                null_mut(),
            )
        };
        if hwnd != 0 {
            break;
        }
    }
    if hwnd == 0 {
        return Err("the embedded browser window could not be created".to_string());
    }

    let mut unknown: *mut c_void = null_mut();
    let status = unsafe { control(hwnd, &mut unknown) };
    if status < 0 || unknown.is_null() {
        unsafe {
            DestroyWindow(hwnd);
        }
        return Err("the embedded browser control could not be created".to_string());
    }
    let Some(dispatch) = (unsafe { query_interface(unknown, &IID_IDISPATCH) }) else {
        unsafe {
            release(unknown);
            DestroyWindow(hwnd);
        }
        return Err("the embedded browser does not expose IDispatch".to_string());
    };

    CONTROLS.with(|controls| {
        controls.borrow_mut().insert(
            hwnd,
            Control {
                parent,
                unknown,
                dispatch,
                document: None,
            },
        );
    });
    // Do not open a modal dialog when a page raises a script error; the error
    // is the page's business and would block the application.
    unsafe {
        put(dispatch, "Silent", Variant::boolean(true)).ok();
    }

    // A blank page with no margins and the requested background, so the view
    // matches the window theme before any content is loaded.
    let page = format!(
        "<!doctype html><html><head><meta http-equiv=\"X-UA-Compatible\" content=\"IE=edge\">\
         <style>html,body{{margin:0;padding:0;height:100%;background:#{:06x};}}</style>\
         </head><body></body></html>",
        background & 0x00FF_FFFF
    );
    set_html(hwnd, &page, None)?;
    Ok(hwnd)
}

pub fn is_webview(handle: Hwnd) -> bool {
    #[cfg(target_arch = "x86_64")]
    if cef::owns(handle) {
        return true;
    }
    CONTROLS.with(|controls| controls.borrow().contains_key(&handle))
}

/// Resolves a target into a URL the control understands.
fn resolve_target(target: &str) -> String {
    let target = target.trim();
    let lower = target.to_ascii_lowercase();
    let schemes = ["about:", "file:", "mailto:", "data:", "javascript:"];
    if lower.contains("://") || schemes.iter().any(|scheme| lower.starts_with(scheme)) {
        return target.to_string();
    }
    let path = Path::new(target);
    if path.exists() {
        return file_url(path);
    }
    if lower.contains('.')
        && !lower.contains('\\')
        && !lower.contains('/')
        && !lower.contains(' ')
    {
        return format!("https://{}", target);
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|directory| directory.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    file_url(&absolute)
}

fn encode_url(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for character in text.chars() {
        if character.is_ascii_alphanumeric() || "/:-._~!$&'()*+,;=@".contains(character) {
            encoded.push(character);
        } else {
            let mut buffer = [0u8; 4];
            for byte in character.encode_utf8(&mut buffer).as_bytes() {
                encoded.push_str(&format!("%{:02X}", byte));
            }
        }
    }
    encoded
}

fn file_url(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    if let Some(share) = text.strip_prefix("//") {
        return format!("file://{}", encode_url(share));
    }
    let text = if text.starts_with('/') {
        text
    } else {
        format!("/{}", text)
    };
    format!("file://{}", encode_url(&text))
}

fn directory_url(path: &str) -> String {
    let path = Path::new(path);
    let mut url = file_url(path);
    if !url.ends_with('/') {
        url.push('/');
    }
    url
}

fn escape_attribute(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '"' => escaped.push_str("&quot;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            _ => escaped.push(character),
        }
    }
    escaped
}

fn find_ignore_case(haystack: &str, needle: &str) -> Option<usize> {
    haystack.to_ascii_lowercase().find(needle)
}

/// Makes the page render in IE11 ("edge") document mode, so modern CSS and
/// DOM APIs work instead of falling back to IE7 quirks.
fn inject_document_mode(document: &mut String) {
    if find_ignore_case(document, "x-ua-compatible").is_some() {
        return;
    }
    const META: &str = "<meta http-equiv=\"X-UA-Compatible\" content=\"IE=edge\">";
    if let Some(position) = find_ignore_case(document, "<head") {
        if let Some(end) = document[position..].find('>') {
            document.insert_str(position + end + 1, META);
            return;
        }
    }
    let mut insert_at = 0;
    for tag in ["<!doctype", "<html"] {
        if let Some(position) = find_ignore_case(document, tag) {
            if let Some(end) = document[position..].find('>') {
                insert_at = position + end + 1;
                break;
            }
        }
    }
    document.insert_str(insert_at, &format!("<head>{}</head>", META));
}

fn document_path(handle: Hwnd) -> PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let number = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "goon-webview-{}-{}-{}.html",
        std::process::id(),
        handle,
        number
    ))
}

/// Navigates to a URL, a file path, a host name or `about:blank`.
pub fn navigate(handle: Hwnd, target: &str) -> Result<(), String> {
    #[cfg(target_arch = "x86_64")]
    if cef::owns(handle) {
        return cef::navigate(handle, target);
    }
    let url = resolve_target(target);
    call(handle, "Navigate", &mut vec![Variant::text(&url)?])?;
    Ok(())
}

/// Writes an HTML page (with its optional base URL and document mode) to a
/// temporary file and returns its path.
fn prepare_document(handle: Hwnd, html: &str, base: Option<&str>) -> Result<PathBuf, String> {
    let path = document_path(handle);
    let mut document = html.to_string();
    if let Some(base) = base.filter(|base| !base.trim().is_empty()) {
        let href = if base.contains("://") {
            base.trim().to_string()
        } else {
            directory_url(base)
        };
        let tag = format!("<base href=\"{}\">", escape_attribute(&href));
        if let Some(position) = find_ignore_case(&document, "<head>") {
            document.insert_str(position + "<head>".len(), &tag);
        } else if let Some(position) = find_ignore_case(&document, "<html") {
            let end = document[position..]
                .find('>')
                .map(|offset| position + offset + 1)
                .unwrap_or(position);
            document.insert_str(end, &format!("<head>{}</head>", tag));
        } else {
            document.insert_str(0, &tag);
        }
    }
    inject_document_mode(&mut document);
    std::fs::write(&path, document.as_bytes())
        .map_err(|error| format!("cannot write the webview document: {}", error))?;
    Ok(path)
}

/// Loads an HTML string. `base` (a folder or URL) resolves relative links and
/// assets, exactly like a page loaded from that location.
pub fn set_html(handle: Hwnd, html: &str, base: Option<&str>) -> Result<(), String> {
    #[cfg(target_arch = "x86_64")]
    if cef::owns(handle) {
        return cef::set_html(handle, html, base);
    }
    let path = prepare_document(handle, html, base)?;

    let previous = CONTROLS.with(|controls| {
        controls.borrow_mut().get_mut(&handle).and_then(|control| {
            let previous = control.document.replace(path.clone());
            previous
        })
    });
    if let Some(previous) = previous {
        let _ = std::fs::remove_file(previous);
    }
    navigate(handle, &file_url(&path))
}

/// Name of the helper installed in the page to evaluate expressions: the
/// WebBrowser control's `execScript` discards its return value, while a
/// JScript function object returns it through IDispatch.
const EVAL_HELPER: &str = "__goon_webview_eval__";

/// Runs JavaScript in the page and returns its result as text, or nil when the
/// document is not ready.
pub fn eval(handle: Hwnd, script: &str) -> Option<String> {
    #[cfg(target_arch = "x86_64")]
    if cef::owns(handle) {
        return cef::eval(handle, script);
    }
    let document = property(handle, "Document").ok()?;
    let document = document.dispatch()?;
    let window = Owned(
        unsafe {
            invoke(
                document,
                "parentWindow",
                DISPATCH_PROPERTYGET,
                &mut Vec::new(),
            )
        }
        .ok()?,
    );
    let window = window.dispatch()?;

    let setup = format!(
        "if (!window.{0}) {{ window.{0} = function (code) {{ return eval(code); }}; }}",
        EVAL_HELPER
    );
    unsafe {
        invoke(
            window,
            "execScript",
            DISPATCH_METHOD,
            &mut vec![
                Variant::text(&setup).ok()?,
                Variant::text("JScript").ok()?,
            ],
        )
        .ok()?;
    }

    let function = Owned(
        unsafe { invoke(window, EVAL_HELPER, DISPATCH_PROPERTYGET, &mut Vec::new()) }.ok()?,
    );
    let function = function.dispatch()?;
    let result = Owned(
        unsafe {
            invoke_id(
                function,
                DISPID_VALUE,
                DISPATCH_METHOD,
                &mut vec![Variant::text(script).ok()?],
            )
        }
        .ok()?,
    );
    result.string()
}

pub fn url(handle: Hwnd) -> Option<String> {
    #[cfg(target_arch = "x86_64")]
    if cef::owns(handle) {
        return cef::url(handle);
    }
    property_string(handle, "LocationURL")
}

pub fn title(handle: Hwnd) -> Option<String> {
    #[cfg(target_arch = "x86_64")]
    if cef::owns(handle) {
        return cef::title(handle);
    }
    let document = property(handle, "Document").ok()?;
    let document = document.dispatch()?;
    let title = Owned(unsafe {
        invoke(document, "title", DISPATCH_PROPERTYGET, &mut Vec::new())
    }
    .ok()?);
    title.string()
}

/// True once the current document finished loading.
pub fn ready(handle: Hwnd) -> bool {
    #[cfg(target_arch = "x86_64")]
    if cef::owns(handle) {
        return cef::ready(handle);
    }
    eval(handle, "document.readyState")
        .map(|state| state.eq_ignore_ascii_case("complete"))
        .unwrap_or(false)
}

pub fn reload(handle: Hwnd) -> Result<(), String> {
    #[cfg(target_arch = "x86_64")]
    if cef::owns(handle) {
        return cef::reload(handle);
    }
    best_effort(handle, "Refresh");
    Ok(())
}

pub fn back(handle: Hwnd) -> Result<(), String> {
    #[cfg(target_arch = "x86_64")]
    if cef::owns(handle) {
        return cef::back(handle);
    }
    best_effort(handle, "GoBack");
    Ok(())
}

pub fn forward(handle: Hwnd) -> Result<(), String> {
    #[cfg(target_arch = "x86_64")]
    if cef::owns(handle) {
        return cef::forward(handle);
    }
    best_effort(handle, "GoForward");
    Ok(())
}

pub fn stop(handle: Hwnd) -> Result<(), String> {
    #[cfg(target_arch = "x86_64")]
    if cef::owns(handle) {
        return cef::stop(handle);
    }
    best_effort(handle, "Stop");
    Ok(())
}

/// Runs a navigation command that can legitimately fail (no history, nothing
/// loading) without turning that into a runtime error.
fn best_effort(handle: Hwnd, name: &str) {
    let Some(object) = dispatch_of(handle) else {
        return;
    };
    unsafe {
        invoke(object, name, DISPATCH_METHOD, &mut Vec::new()).ok();
    }
}

pub fn focus(handle: Hwnd) {
    #[cfg(target_arch = "x86_64")]
    if cef::owns(handle) {
        return cef::focus(handle);
    }
    if is_webview(handle) {
        unsafe {
            SetFocus(handle);
        }
    }
}

fn release_control(control: Control) {
    unsafe {
        release(control.dispatch);
        release(control.unknown);
    }
    if let Some(document) = control.document {
        let _ = std::fs::remove_file(document);
    }
}

/// Releases a webview and destroys its window.
pub fn close(handle: Hwnd) {
    #[cfg(target_arch = "x86_64")]
    if cef::owns(handle) {
        return cef::close(handle);
    }
    let control = CONTROLS.with(|controls| controls.borrow_mut().remove(&handle));
    let Some(control) = control else {
        return;
    };
    release_control(control);
    if unsafe { IsWindow(handle) } != 0 {
        unsafe {
            DestroyWindow(handle);
        }
    }
}

/// Releases every webview that belongs to a window being destroyed.
pub fn cleanup_window(parent: Hwnd) {
    #[cfg(target_arch = "x86_64")]
    cef::cleanup_window(parent);
    let handles: Vec<Hwnd> = CONTROLS.with(|controls| {
        controls
            .borrow()
            .iter()
            .filter(|(_, control)| control.parent == parent)
            .map(|(handle, _)| *handle)
            .collect()
    });
    for handle in handles {
        close(handle);
    }
}

/// Runs CEF work from the GOON event loop (a no-op without CEF).
pub fn pump() {
    #[cfg(target_arch = "x86_64")]
    cef::pump();
}

/// True when CEF is running and needs its message loop pumped.
pub fn active() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        return cef::active();
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        false
    }
}

/// Handles CEF helper processes before the CLI starts.
pub fn prepare_process() -> Option<i32> {
    #[cfg(target_arch = "x86_64")]
    {
        return cef::prepare_process();
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        None
    }
}

/// Drains the bridge messages logged by a CEF page; `None` for MSHTML views
/// (their messages are read with eval instead).
pub fn messages(handle: Hwnd) -> Option<Vec<String>> {
    #[cfg(target_arch = "x86_64")]
    {
        return cef::messages(handle);
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = handle;
        None
    }
}

/// Shuts CEF down at the end of the program.
pub fn shutdown() {
    #[cfg(target_arch = "x86_64")]
    cef::shutdown();
}

/// Calls `shutdown` when the CLI returns.
pub struct ShutdownGuard;

impl Drop for ShutdownGuard {
    fn drop(&mut self) {
        shutdown();
    }
}

pub fn shutdown_guard() -> ShutdownGuard {
    ShutdownGuard
}
