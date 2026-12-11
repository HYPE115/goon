//! Chromium backend for the webview, through CEF (the Chromium Embedded
//! Framework).
//!
//! CEF is loaded at run time from `GOON_CEF_PATH` (or from a `cef` folder next
//! to the executable), so GOON still builds and runs without it: machines
//! without the runtime keep using the built-in MSHTML view. The C API is used
//! directly, with no crates and no C++ wrapper.
//!
//! Only the 64-bit Windows layout is wired here. The struct sizes and method
//! offsets below come from CEF's own C headers for API version 15800; the
//! runtime API hash is checked before anything is used, so a different CEF
//! build is rejected instead of being driven with the wrong layout.
//!
//! Deploying CEF: put `libcef.dll`, `chrome_elf.dll`, the `.pak` files,
//! `icudtl.dat`, `v8_context_snapshot.bin` and the `locales` folder in the CEF
//! directory, and point `GOON_CEF_PATH` at it. Chromium's own content is
//! BSD-licensed; a privacy-patched build (Cromite-style) comes with its own
//! license obligations.

#![allow(non_snake_case, non_camel_case_types, dead_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{c_void, CStr};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use super::Hwnd;

/// The CEF API version the layouts below were taken from.
const API_VERSION: i32 = 15800;

/// The Windows API hash of that version (`CEF_API_HASH_15800`).
const API_HASH: &str = "30117326d4dc19db39e31a890ef52c85b8680e76";

const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
const WS_TABSTOP: u32 = 0x0001_0000;

const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x0000_0008;

// ---------------------------------------------------------------- layouts --

const MAIN_ARGS_SIZE: usize = 8;
const MAIN_ARGS_INSTANCE: usize = 0;

const WINDOW_INFO_SIZE: usize = 112;
const WINDOW_INFO_EX_STYLE: usize = 8;
const WINDOW_INFO_WINDOW_NAME: usize = 16;
const WINDOW_INFO_STYLE: usize = 40;
const WINDOW_INFO_BOUNDS: usize = 44;
const WINDOW_INFO_PARENT: usize = 64;
const WINDOW_INFO_MENU: usize = 72;
const WINDOW_INFO_WINDOWLESS: usize = 80;
const WINDOW_INFO_WINDOW: usize = 96;
const WINDOW_INFO_RUNTIME_STYLE: usize = 104;

const SETTINGS_SIZE: usize = 496;
const SETTINGS_NO_SANDBOX: usize = 8;
const SETTINGS_SUBPROCESS_PATH: usize = 16;
const SETTINGS_MULTI_THREADED_LOOP: usize = 88;
const SETTINGS_EXTERNAL_PUMP: usize = 92;
const SETTINGS_WINDOWLESS: usize = 96;
const SETTINGS_ARGS_DISABLED: usize = 100;
const SETTINGS_CACHE_PATH: usize = 104;
const SETTINGS_ROOT_CACHE_PATH: usize = 128;
const SETTINGS_PERSIST_COOKIES: usize = 152;
const SETTINGS_LOG_FILE: usize = 232;
const SETTINGS_LOG_SEVERITY: usize = 256;
const SETTINGS_RESOURCES: usize = 288;
const SETTINGS_LOCALES: usize = 312;
const SETTINGS_BACKGROUND: usize = 344;

const BROWSER_SETTINGS_SIZE: usize = 264;

const STRING_SIZE: usize = 24;
const STRING_DATA: usize = 0;
const STRING_LENGTH: usize = 8;
const STRING_DTOR: usize = 16;

/// `CEF_RUNTIME_STYLE_ALLOY`: embed the browser as a child window.
const RUNTIME_STYLE_ALLOY: i32 = 2;
/// `LOGSEVERITY_DISABLE`.
const LOG_SEVERITY_DISABLE: i32 = 99;

// Vtables are arrays of pointer-sized slots. The first five slots are
// {size, add_ref, release, has_one_ref, has_at_least_one_ref}; methods follow
// in header order. Slots are `byte offset / size_of::<usize>()` from the probe
// of CEF's headers.
const BASE_SLOTS: usize = 5;

const CLIENT_SIZE: usize = 200;
const CLIENT_SLOTS: usize = CLIENT_SIZE / 8;
const CLIENT_DISPLAY: usize = 72 / 8;
const CLIENT_LIFE_SPAN: usize = 144 / 8;
const CLIENT_LOAD: usize = 152 / 8;

const LIFE_SIZE: usize = 88;
const LIFE_SLOTS: usize = LIFE_SIZE / 8;
const LIFE_ON_AFTER_CREATED: usize = 64 / 8;
const LIFE_DO_CLOSE: usize = 72 / 8;
const LIFE_ON_BEFORE_CLOSE: usize = 80 / 8;

const LOAD_SIZE: usize = 72;
const LOAD_SLOTS: usize = LOAD_SIZE / 8;
const LOAD_ON_LOADING_STATE: usize = 40 / 8;
const LOAD_ON_LOAD_ERROR: usize = 64 / 8;

const DISPLAY_SIZE: usize = 144;
const DISPLAY_SLOTS: usize = DISPLAY_SIZE / 8;
const DISPLAY_ON_ADDRESS: usize = 40 / 8;
const DISPLAY_ON_TITLE: usize = 48 / 8;
const DISPLAY_ON_CONSOLE: usize = 88 / 8;

const BROWSER_GET_HOST: usize = 48 / 8;
const BROWSER_GET_MAIN_FRAME: usize = 152 / 8;
const BROWSER_GO_BACK: usize = 64 / 8;
const BROWSER_GO_FORWARD: usize = 80 / 8;
const BROWSER_RELOAD: usize = 96 / 8;
const BROWSER_STOP_LOAD: usize = 112 / 8;

const HOST_CLOSE: usize = 48 / 8;
const HOST_SET_FOCUS: usize = 72 / 8;
const HOST_GET_WINDOW: usize = 80 / 8;

const FRAME_LOAD_URL: usize = 144 / 8;
const FRAME_EXECUTE_JS: usize = 152 / 8;

// ------------------------------------------------------------ CEF strings --

#[repr(C)]
struct CefString {
    data: *mut u16,
    length: usize,
    dtor: *mut c_void,
}

impl CefString {
    fn empty() -> Self {
        Self {
            data: null_mut(),
            length: 0,
            dtor: null_mut(),
        }
    }
}

unsafe fn string_value(value: *const CefString) -> String {
    if value.is_null() {
        return String::new();
    }
    let value = &*value;
    if value.data.is_null() || value.length == 0 {
        return String::new();
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(value.data, value.length))
}

// -------------------------------------------------------------- the API ----

type CefExecuteProcess = unsafe extern "system" fn(*const u8, *mut c_void, *mut c_void) -> i32;
type CefInitialize =
    unsafe extern "system" fn(*const u8, *const u8, *mut c_void, *mut c_void) -> i32;
type CefDoMessageLoopWork = unsafe extern "system" fn();
type CefShutdown = unsafe extern "system" fn();
type CefApiHash = unsafe extern "system" fn(i32, i32) -> *const i8;
type CefCreateBrowserSync = unsafe extern "system" fn(
    *const u8,
    *mut c_void,
    *const CefString,
    *const u8,
    *mut c_void,
    *mut c_void,
) -> *mut c_void;
type CefStringUtf8ToUtf16 = unsafe extern "system" fn(*const u8, usize, *mut CefString) -> i32;
type CefStringUtf16Clear = unsafe extern "system" fn(*mut CefString);

struct Api {
    execute_process: CefExecuteProcess,
    initialize: CefInitialize,
    do_message_loop_work: CefDoMessageLoopWork,
    shutdown: CefShutdown,
    api_hash: CefApiHash,
    create_browser_sync: CefCreateBrowserSync,
    string_utf8_to_utf16: CefStringUtf8ToUtf16,
    string_utf16_clear: CefStringUtf16Clear,
}

static API: OnceLock<Option<Api>> = OnceLock::new();
static INITIALIZED: AtomicUsize = AtomicUsize::new(0);
static INIT_ERROR: OnceLock<String> = OnceLock::new();

fn api() -> Option<&'static Api> {
    API.get_or_init(load_api).as_ref()
}

/// The CEF runtime directory: `GOON_CEF_PATH`, `cef/` next to the executable,
/// or the executable folder itself, whichever first contains `libcef.dll`.
fn cef_directory() -> Option<PathBuf> {
    if let Ok(value) = std::env::var("GOON_CEF_PATH") {
        let value = value.trim();
        if !value.is_empty() {
            let path = PathBuf::from(value);
            if path.join("libcef.dll").is_file() {
                return Some(path);
            }
            return None;
        }
    }
    let exe = std::env::current_exe().ok()?;
    let folder = exe.parent()?;
    for candidate in [folder.join("cef"), folder.to_path_buf()] {
        if candidate.join("libcef.dll").is_file() {
            return Some(candidate);
        }
    }
    None
}

fn load_api() -> Option<Api> {
    let directory = cef_directory()?;
    let library = directory.join("libcef.dll");
    let wide: Vec<u16> = wide_path(&library);
    let module = unsafe { LoadLibraryExW(wide.as_ptr(), 0, LOAD_WITH_ALTERED_SEARCH_PATH) };
    if module == 0 {
        return None;
    }

    macro_rules! symbol {
        ($name:literal, $type:ty) => {{
            let address = unsafe { GetProcAddress(module, concat!($name, "\0").as_ptr()) };
            if address.is_null() {
                return None;
            }
            unsafe { std::mem::transmute::<*mut c_void, $type>(address) }
        }};
    }

    Some(Api {
        execute_process: symbol!("cef_execute_process", CefExecuteProcess),
        initialize: symbol!("cef_initialize", CefInitialize),
        do_message_loop_work: symbol!("cef_do_message_loop_work", CefDoMessageLoopWork),
        shutdown: symbol!("cef_shutdown", CefShutdown),
        api_hash: symbol!("cef_api_hash", CefApiHash),
        create_browser_sync: symbol!("cef_browser_host_create_browser_sync", CefCreateBrowserSync),
        string_utf8_to_utf16: symbol!("cef_string_utf8_to_utf16", CefStringUtf8ToUtf16),
        string_utf16_clear: symbol!("cef_string_utf16_clear", CefStringUtf16Clear),
    })
}

fn wide_path(path: &std::path::Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: isize, flags: u32) -> isize;
    fn GetProcAddress(module: isize, name: *const u8) -> *mut c_void;
    fn GetModuleHandleW(name: *const u16) -> isize;
}

// ------------------------------------------------------------ byte helpers --

fn write_usize(bytes: &mut [u8], offset: usize, value: usize) {
    unsafe {
        (bytes.as_mut_ptr().add(offset) as *mut usize).write_unaligned(value);
    }
}

fn write_i32(bytes: &mut [u8], offset: usize, value: i32) {
    unsafe {
        (bytes.as_mut_ptr().add(offset) as *mut i32).write_unaligned(value);
    }
}

fn write_u32(bytes: &mut [u8], offset: usize, value: u32) {
    unsafe {
        (bytes.as_mut_ptr().add(offset) as *mut u32).write_unaligned(value);
    }
}

/// Allocates a CEF-owned UTF-16 copy of `text` into a byte buffer at
/// `offset`; the buffer must later be cleaned with `clear_string`.
fn write_string(bytes: &mut [u8], offset: usize, text: &str, api: &Api) {
    let mut value = CefString::empty();
    unsafe {
        (api.string_utf8_to_utf16)(text.as_ptr(), text.len(), &mut value);
        (bytes.as_mut_ptr().add(offset) as *mut CefString).write_unaligned(value);
    }
}

fn clear_string(bytes: &mut [u8], offset: usize, api: &Api) {
    unsafe {
        let string = bytes.as_mut_ptr().add(offset) as *mut CefString;
        (api.string_utf16_clear)(string);
    }
}

/// A CEF string allocated by libcef; cleared on drop.
struct OwnedString {
    value: CefString,
}

impl OwnedString {
    fn new(text: &str) -> Self {
        let mut value = CefString::empty();
        if let Some(api) = api() {
            unsafe {
                let length = text.len();
                (api.string_utf8_to_utf16)(text.as_ptr(), length, &mut value);
            }
        }
        Self { value }
    }

    fn as_ptr(&self) -> *const CefString {
        &self.value
    }
}

impl Drop for OwnedString {
    fn drop(&mut self) {
        if let Some(api) = api() {
            unsafe { (api.string_utf16_clear)(&mut self.value) };
        }
    }
}

// ----------------------------------------------------------- initializing --

pub fn enabled() -> bool {
    cef_directory().is_some()
}

/// Handles CEF helper processes before GOON does anything else. Returns the
/// exit code when this process is a CEF subprocess, `None` for the browser.
pub fn prepare_process() -> Option<i32> {
    if !enabled() {
        return None;
    }
    let api = api()?;
    unsafe {
        (api.api_hash)(API_VERSION, 0);
        let args = MainArgs {
            instance: GetModuleHandleW(null()),
        };
        let code = (api.execute_process)(
            &args as *const MainArgs as *const u8,
            null_mut(),
            null_mut(),
        );
        if code >= 0 {
            return Some(code);
        }
    }
    None
}

#[repr(C)]
struct MainArgs {
    instance: isize,
}

fn ensure_initialized() -> Result<(), String> {
    match INITIALIZED.load(Ordering::SeqCst) {
        1 => return Ok(()),
        2 => {
            return Err(INIT_ERROR
                .get()
                .cloned()
                .unwrap_or_else(|| "CEF could not be initialized".to_string()))
        }
        _ => {}
    }
    let result = initialize();
    match &result {
        Ok(()) => INITIALIZED.store(1, Ordering::SeqCst),
        Err(message) => {
            let _ = INIT_ERROR.set(message.clone());
            INITIALIZED.store(2, Ordering::SeqCst);
        }
    }
    result
}

fn initialize() -> Result<(), String> {
    let api = api().ok_or_else(|| {
        "CEF is not available: set GOON_CEF_PATH to the folder containing libcef.dll".to_string()
    })?;
    let hash = unsafe {
        let pointer = (api.api_hash)(API_VERSION, 0);
        if pointer.is_null() {
            String::new()
        } else {
            CStr::from_ptr(pointer).to_string_lossy().into_owned()
        }
    };
    if hash != API_HASH {
        return Err(format!(
            "CEF version mismatch: API hash '{}', expected '{}' (CEF {})",
            hash, API_HASH, API_VERSION
        ));
    }

    let directory = cef_directory().unwrap();
    let cache = std::env::temp_dir().join("goon-cef");
    let _ = std::fs::create_dir_all(&cache);

    let mut settings = [0u8; SETTINGS_SIZE];
    write_usize(&mut settings, 0, SETTINGS_SIZE);
    write_i32(&mut settings, SETTINGS_NO_SANDBOX, 1);
    write_i32(&mut settings, SETTINGS_MULTI_THREADED_LOOP, 0);
    write_i32(&mut settings, SETTINGS_EXTERNAL_PUMP, 0);
    write_i32(&mut settings, SETTINGS_WINDOWLESS, 0);
    write_i32(&mut settings, SETTINGS_ARGS_DISABLED, 1);
    write_i32(&mut settings, SETTINGS_PERSIST_COOKIES, 0);
    write_i32(&mut settings, SETTINGS_LOG_SEVERITY, LOG_SEVERITY_DISABLE);
    write_u32(&mut settings, SETTINGS_BACKGROUND, 0xFFFF_FFFF);
    write_string(
        &mut settings,
        SETTINGS_ROOT_CACHE_PATH,
        &cache.to_string_lossy(),
        api,
    );
    write_string(
        &mut settings,
        SETTINGS_RESOURCES,
        &directory.to_string_lossy(),
        api,
    );
    write_string(
        &mut settings,
        SETTINGS_LOCALES,
        &directory.join("locales").to_string_lossy(),
        api,
    );

    let args = MainArgs {
        instance: unsafe { GetModuleHandleW(null()) },
    };
    let ok = unsafe {
        (api.initialize)(
            &args as *const MainArgs as *const u8,
            settings.as_ptr(),
            null_mut(),
            null_mut(),
        )
    };

    clear_string(&mut settings, SETTINGS_ROOT_CACHE_PATH, api);
    clear_string(&mut settings, SETTINGS_RESOURCES, api);
    clear_string(&mut settings, SETTINGS_LOCALES, api);

    if ok == 0 {
        return Err("CEF could not be initialized (check the runtime files)".to_string());
    }
    Ok(())
}

/// Pumps CEF work from the GOON event loop.
pub fn pump() {
    if INITIALIZED.load(Ordering::SeqCst) != 1 {
        return;
    }
    if let Some(api) = api() {
        unsafe { (api.do_message_loop_work)() };
    }
}

/// True once CEF is initialized and needs regular message-loop work.
pub fn active() -> bool {
    INITIALIZED.load(Ordering::SeqCst) == 1
}

/// Shuts CEF down when no browser is left. Called when the program ends.
pub fn shutdown() {
    if INITIALIZED.load(Ordering::SeqCst) != 1 {
        return;
    }
    let open = BROWSERS.with(|browsers| browsers.borrow().len());
    if open == 0 {
        if let Some(api) = api() {
            unsafe { (api.shutdown)() };
            INITIALIZED.store(0, Ordering::SeqCst);
        }
    }
}

// ----------------------------------------------------------------- state ----

struct PageState {
    handle: Hwnd,
    parent: Hwnd,
    title: String,
    url: String,
    ready: bool,
    /// Raw JSON arrays logged by the bridge and waiting for webPoll.
    messages: Vec<String>,
}

struct BrowserEntry {
    browser: *mut c_void,
    parent: Hwnd,
    state: Rc<RefCell<PageState>>,
    document: Option<PathBuf>,
}

thread_local! {
    static BROWSERS: RefCell<HashMap<Hwnd, BrowserEntry>> = RefCell::new(HashMap::new());
}

pub fn owns(handle: Hwnd) -> bool {
    BROWSERS.with(|browsers| browsers.borrow().contains_key(&handle))
}

fn browser_of(handle: Hwnd) -> Option<*mut c_void> {
    BROWSERS.with(|browsers| browsers.borrow().get(&handle).map(|entry| entry.browser))
}

fn state_of(handle: Hwnd) -> Option<Rc<RefCell<PageState>>> {
    BROWSERS.with(|browsers| {
        browsers
            .borrow()
            .get(&handle)
            .map(|entry| entry.state.clone())
    })
}

// ------------------------------------------------------- refcounted glue ---

type BaseAddRef = unsafe extern "system" fn(*mut c_void);
type BaseRelease = unsafe extern "system" fn(*mut c_void) -> u32;

fn slot(object: *mut c_void, index: usize) -> usize {
    unsafe { *((object as *const usize).add(index)) }
}

unsafe fn add_ref(object: *mut c_void) {
    if object.is_null() {
        return;
    }
    let function: BaseAddRef = std::mem::transmute(slot(object, 1));
    function(object);
}

unsafe fn release(object: *mut c_void) {
    if object.is_null() {
        return;
    }
    let function: BaseRelease = std::mem::transmute(slot(object, 2));
    function(object);
}

// The client owns one reference to each handler and hands it to CEF (with an
// extra reference) from the getters.
#[repr(C)]
struct Client {
    vtable: [usize; CLIENT_SLOTS],
    refs: AtomicUsize,
    state: Rc<RefCell<PageState>>,
    life_span: *mut c_void,
    load: *mut c_void,
    display: *mut c_void,
}

#[repr(C)]
struct LifeSpan {
    vtable: [usize; LIFE_SLOTS],
    refs: AtomicUsize,
    state: Rc<RefCell<PageState>>,
}

#[repr(C)]
struct Load {
    vtable: [usize; LOAD_SLOTS],
    refs: AtomicUsize,
    state: Rc<RefCell<PageState>>,
}

#[repr(C)]
struct Display {
    vtable: [usize; DISPLAY_SLOTS],
    refs: AtomicUsize,
    state: Rc<RefCell<PageState>>,
}

unsafe extern "system" fn client_add_ref(base: *mut c_void) {
    let client = base as *mut Client;
    (*client).refs.fetch_add(1, Ordering::SeqCst);
}

unsafe extern "system" fn client_release(base: *mut c_void) -> u32 {
    let client = base as *mut Client;
    let refs = (*client).refs.fetch_sub(1, Ordering::SeqCst) - 1;
    if refs == 0 {
        let life = (*client).life_span;
        let load = (*client).load;
        let display = (*client).display;
        release(life);
        release(load);
        release(display);
        drop(Box::from_raw(client));
    }
    refs as u32
}

unsafe extern "system" fn client_has_one_ref(base: *mut c_void) -> i32 {
    ((*(base as *mut Client)).refs.load(Ordering::SeqCst) == 1) as i32
}

unsafe extern "system" fn client_has_at_least_one_ref(base: *mut c_void) -> i32 {
    ((*(base as *mut Client)).refs.load(Ordering::SeqCst) >= 1) as i32
}

unsafe extern "system" fn client_life_span(base: *mut c_void) -> *mut c_void {
    let client = base as *mut Client;
    let handler = (*client).life_span;
    if !handler.is_null() {
        (*(handler as *mut LifeSpan))
            .refs
            .fetch_add(1, Ordering::SeqCst);
    }
    handler
}

unsafe extern "system" fn client_load(base: *mut c_void) -> *mut c_void {
    let client = base as *mut Client;
    let handler = (*client).load;
    if !handler.is_null() {
        (*(handler as *mut Load))
            .refs
            .fetch_add(1, Ordering::SeqCst);
    }
    handler
}

unsafe extern "system" fn client_display(base: *mut c_void) -> *mut c_void {
    let client = base as *mut Client;
    let handler = (*client).display;
    if !handler.is_null() {
        (*(handler as *mut Display))
            .refs
            .fetch_add(1, Ordering::SeqCst);
    }
    handler
}

macro_rules! handler_refcount {
    ($type:ty, $add:ident, $release:ident, $has_one:ident, $has_any:ident) => {
        unsafe extern "system" fn $add(base: *mut c_void) {
            let handler = base as *mut $type;
            (*handler).refs.fetch_add(1, Ordering::SeqCst);
        }

        unsafe extern "system" fn $release(base: *mut c_void) -> u32 {
            let handler = base as *mut $type;
            let refs = (*handler).refs.fetch_sub(1, Ordering::SeqCst) - 1;
            if refs == 0 {
                drop(Box::from_raw(handler));
            }
            refs as u32
        }

        unsafe extern "system" fn $has_one(base: *mut c_void) -> i32 {
            ((*(base as *mut $type)).refs.load(Ordering::SeqCst) == 1) as i32
        }

        unsafe extern "system" fn $has_any(base: *mut c_void) -> i32 {
            ((*(base as *mut $type)).refs.load(Ordering::SeqCst) >= 1) as i32
        }
    };
}

handler_refcount!(
    LifeSpan,
    life_add_ref,
    life_release,
    life_has_one_ref,
    life_has_at_least_one_ref
);
handler_refcount!(
    Load,
    load_add_ref,
    load_release,
    load_has_one_ref,
    load_has_at_least_one_ref
);
handler_refcount!(
    Display,
    display_add_ref,
    display_release,
    display_has_one_ref,
    display_has_at_least_one_ref
);

/// Stores a callback in a vtable slot (through a pointer first, which the
/// compiler wants for function-to-integer casts).
macro_rules! address {
    ($function:ident) => {
        $function as *const () as usize
    };
}

// ------------------------------------------------------------ callbacks ----

unsafe extern "system" fn life_on_after_created(_self: *mut c_void, _browser: *mut c_void) {}

unsafe extern "system" fn life_do_close(_self: *mut c_void, _browser: *mut c_void) -> i32 {
    0
}

unsafe extern "system" fn life_on_before_close(_self: *mut c_void, browser: *mut c_void) {
    let handle = browser_window(browser);
    if handle == 0 {
        return;
    }
    let entry = BROWSERS.with(|browsers| browsers.borrow_mut().remove(&handle));
    if let Some(entry) = entry {
        // This is the reference kept by the browser entry.
        release(entry.browser);
        if let Some(document) = entry.document {
            let _ = std::fs::remove_file(document);
        }
        entry.state.borrow_mut().handle = 0;
    }
}

unsafe extern "system" fn load_on_loading_state(
    _self: *mut c_void,
    _browser: *mut c_void,
    is_loading: i32,
    _can_go_back: i32,
    _can_go_forward: i32,
) {
    let state = &*(_self as *mut Load);
    state.state.borrow_mut().ready = is_loading == 0;
}

unsafe extern "system" fn load_on_load_error(
    _self: *mut c_void,
    _browser: *mut c_void,
    _frame: *mut c_void,
    _error_code: i32,
    _error_text: *const CefString,
    _url: *const CefString,
) {
    let state = &*(_self as *mut Load);
    state.state.borrow_mut().ready = true;
}

unsafe extern "system" fn display_on_address(
    _self: *mut c_void,
    _browser: *mut c_void,
    _frame: *mut c_void,
    url: *const CefString,
) {
    let state = &*(_self as *mut Display);
    state.state.borrow_mut().url = string_value(url);
}

unsafe extern "system" fn display_on_title(
    _self: *mut c_void,
    _browser: *mut c_void,
    title: *const CefString,
) {
    let state = &*(_self as *mut Display);
    state.state.borrow_mut().title = string_value(title);
}

unsafe extern "system" fn display_on_console(
    _self: *mut c_void,
    _browser: *mut c_void,
    _level: i32,
    message: *const CefString,
    _source: *const CefString,
    _line: i32,
) -> i32 {
    let text = string_value(message);
    if let Some(payload) = text.strip_prefix("__goon_poll__") {
        let state = &*(_self as *mut Display);
        state.state.borrow_mut().messages.push(payload.to_string());
        return 1;
    }
    0
}

// ------------------------------------------------- browser/host/frame API ---

fn browser_window(browser: *mut c_void) -> Hwnd {
    unsafe {
        let get_host: extern "system" fn(*mut c_void) -> *mut c_void =
            std::mem::transmute(slot(browser, BROWSER_GET_HOST));
        let host = get_host(browser);
        if host.is_null() {
            return 0;
        }
        let get_window: extern "system" fn(*mut c_void) -> Hwnd =
            std::mem::transmute(slot(host, HOST_GET_WINDOW));
        let window = get_window(host);
        release(host);
        window
    }
}

fn main_frame(browser: *mut c_void) -> *mut c_void {
    unsafe {
        let get_frame: extern "system" fn(*mut c_void) -> *mut c_void =
            std::mem::transmute(slot(browser, BROWSER_GET_MAIN_FRAME));
        get_frame(browser)
    }
}

fn load_url(browser: *mut c_void, url: &str) {
    let url = OwnedString::new(url);
    unsafe {
        let frame = main_frame(browser);
        if frame.is_null() {
            return;
        }
        let load: extern "system" fn(*mut c_void, *const CefString) =
            std::mem::transmute(slot(frame, FRAME_LOAD_URL));
        load(frame, url.as_ptr());
        release(frame);
    }
}

fn execute_script(browser: *mut c_void, script: &str) {
    let script = OwnedString::new(script);
    unsafe {
        let frame = main_frame(browser);
        if frame.is_null() {
            return;
        }
        let execute: extern "system" fn(*mut c_void, *const CefString, *const CefString, i32) =
            std::mem::transmute(slot(frame, FRAME_EXECUTE_JS));
        execute(frame, script.as_ptr(), null(), 0);
        release(frame);
    }
}

fn call_browser(browser: *mut c_void, method: usize) {
    unsafe {
        let function: extern "system" fn(*mut c_void) = std::mem::transmute(slot(browser, method));
        function(browser);
    }
}

fn close_browser(browser: *mut c_void) {
    unsafe {
        let get_host: extern "system" fn(*mut c_void) -> *mut c_void =
            std::mem::transmute(slot(browser, BROWSER_GET_HOST));
        let host = get_host(browser);
        if host.is_null() {
            return;
        }
        let close: extern "system" fn(*mut c_void, i32) =
            std::mem::transmute(slot(host, HOST_CLOSE));
        close(host, 0);
        release(host);
    }
}

// ------------------------------------------------------------ public API ---

pub fn create(
    parent: Hwnd,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    _background: u32,
) -> Result<Hwnd, String> {
    ensure_initialized()?;
    let api = api().unwrap();

    let state = Rc::new(RefCell::new(PageState {
        handle: 0,
        parent,
        title: String::new(),
        url: String::new(),
        ready: false,
        messages: Vec::new(),
    }));

    let life_span = make_life_span(state.clone());
    let load = make_load(state.clone());
    let display = make_display(state.clone());
    let client = make_client(state.clone(), life_span, load, display);

    let mut window_info = [0u8; WINDOW_INFO_SIZE];
    write_usize(&mut window_info, 0, WINDOW_INFO_SIZE);
    write_u32(
        &mut window_info,
        WINDOW_INFO_STYLE,
        WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS | WS_TABSTOP,
    );
    write_i32(&mut window_info, WINDOW_INFO_BOUNDS, x);
    write_i32(&mut window_info, WINDOW_INFO_BOUNDS + 4, y);
    write_i32(&mut window_info, WINDOW_INFO_BOUNDS + 8, width);
    write_i32(&mut window_info, WINDOW_INFO_BOUNDS + 12, height);
    unsafe {
        (window_info.as_mut_ptr().add(WINDOW_INFO_PARENT) as *mut Hwnd).write_unaligned(parent);
    }
    write_i32(
        &mut window_info,
        WINDOW_INFO_RUNTIME_STYLE,
        RUNTIME_STYLE_ALLOY,
    );

    let mut browser_settings = [0u8; BROWSER_SETTINGS_SIZE];
    write_usize(&mut browser_settings, 0, BROWSER_SETTINGS_SIZE);

    let url = OwnedString::new("about:blank");
    let browser = unsafe {
        (api.create_browser_sync)(
            window_info.as_ptr(),
            client as *mut c_void,
            url.as_ptr(),
            browser_settings.as_ptr(),
            null_mut(),
            null_mut(),
        )
    };
    if browser.is_null() {
        return Err("CEF could not create the browser".to_string());
    }

    let handle = browser_window(browser);
    if handle == 0 {
        return Err("CEF created a browser without a window".to_string());
    }

    state.borrow_mut().handle = handle;
    BROWSERS.with(|browsers| {
        browsers.borrow_mut().insert(
            handle,
            BrowserEntry {
                browser,
                parent,
                state: state.clone(),
                document: None,
            },
        );
    });
    Ok(handle)
}

fn make_client(
    state: Rc<RefCell<PageState>>,
    life_span: *mut c_void,
    load: *mut c_void,
    display: *mut c_void,
) -> *mut Client {
    let mut client = Box::new(Client {
        vtable: [0; CLIENT_SLOTS],
        refs: AtomicUsize::new(1),
        state,
        life_span,
        load,
        display,
    });
    client.vtable[0] = CLIENT_SIZE;
    client.vtable[1] = address!(client_add_ref);
    client.vtable[2] = address!(client_release);
    client.vtable[3] = address!(client_has_one_ref);
    client.vtable[4] = address!(client_has_at_least_one_ref);
    client.vtable[CLIENT_DISPLAY] = address!(client_display);
    client.vtable[CLIENT_LIFE_SPAN] = address!(client_life_span);
    client.vtable[CLIENT_LOAD] = address!(client_load);
    Box::into_raw(client)
}

fn make_life_span(state: Rc<RefCell<PageState>>) -> *mut c_void {
    let mut handler = Box::new(LifeSpan {
        vtable: [0; LIFE_SLOTS],
        refs: AtomicUsize::new(1),
        state,
    });
    handler.vtable[0] = LIFE_SIZE;
    handler.vtable[1] = address!(life_add_ref);
    handler.vtable[2] = address!(life_release);
    handler.vtable[3] = address!(life_has_one_ref);
    handler.vtable[4] = address!(life_has_at_least_one_ref);
    handler.vtable[LIFE_ON_AFTER_CREATED] = address!(life_on_after_created);
    handler.vtable[LIFE_DO_CLOSE] = address!(life_do_close);
    handler.vtable[LIFE_ON_BEFORE_CLOSE] = address!(life_on_before_close);
    Box::into_raw(handler) as *mut c_void
}

fn make_load(state: Rc<RefCell<PageState>>) -> *mut c_void {
    let mut handler = Box::new(Load {
        vtable: [0; LOAD_SLOTS],
        refs: AtomicUsize::new(1),
        state,
    });
    handler.vtable[0] = LOAD_SIZE;
    handler.vtable[1] = address!(load_add_ref);
    handler.vtable[2] = address!(load_release);
    handler.vtable[3] = address!(load_has_one_ref);
    handler.vtable[4] = address!(load_has_at_least_one_ref);
    handler.vtable[LOAD_ON_LOADING_STATE] = address!(load_on_loading_state);
    handler.vtable[LOAD_ON_LOAD_ERROR] = address!(load_on_load_error);
    Box::into_raw(handler) as *mut c_void
}

fn make_display(state: Rc<RefCell<PageState>>) -> *mut c_void {
    let mut handler = Box::new(Display {
        vtable: [0; DISPLAY_SLOTS],
        refs: AtomicUsize::new(1),
        state,
    });
    handler.vtable[0] = DISPLAY_SIZE;
    handler.vtable[1] = address!(display_add_ref);
    handler.vtable[2] = address!(display_release);
    handler.vtable[3] = address!(display_has_one_ref);
    handler.vtable[4] = address!(display_has_at_least_one_ref);
    handler.vtable[DISPLAY_ON_ADDRESS] = address!(display_on_address);
    handler.vtable[DISPLAY_ON_TITLE] = address!(display_on_title);
    handler.vtable[DISPLAY_ON_CONSOLE] = address!(display_on_console);
    Box::into_raw(handler) as *mut c_void
}

pub fn navigate(handle: Hwnd, target: &str) -> Result<(), String> {
    let browser = browser_of(handle).ok_or("the webview is closed")?;
    if let Some(state) = state_of(handle) {
        state.borrow_mut().ready = false;
    }
    load_url(browser, &super::resolve_target(target));
    Ok(())
}

pub fn set_html(handle: Hwnd, html: &str, base: Option<&str>) -> Result<(), String> {
    let path = super::prepare_document(handle, html, base)?;
    let previous = BROWSERS.with(|browsers| {
        browsers
            .borrow_mut()
            .get_mut(&handle)
            .and_then(|entry| entry.document.replace(path.clone()))
    });
    if let Some(previous) = previous {
        let _ = std::fs::remove_file(previous);
    }
    navigate(handle, &super::file_url(&path))
}

pub fn eval(handle: Hwnd, script: &str) -> Option<String> {
    let browser = browser_of(handle)?;
    execute_script(browser, script);
    // CEF runs script asynchronously, so there is no value to return.
    None
}

pub fn url(handle: Hwnd) -> Option<String> {
    let state = state_of(handle)?;
    let url = state.borrow().url.clone();
    if url.is_empty() {
        None
    } else {
        Some(url)
    }
}

pub fn title(handle: Hwnd) -> Option<String> {
    let state = state_of(handle)?;
    let title = state.borrow().title.clone();
    if title.is_empty() {
        None
    } else {
        Some(title)
    }
}

pub fn ready(handle: Hwnd) -> bool {
    state_of(handle)
        .map(|state| state.borrow().ready)
        .unwrap_or(false)
}

pub fn reload(handle: Hwnd) -> Result<(), String> {
    let browser = browser_of(handle).ok_or("the webview is closed")?;
    call_browser(browser, BROWSER_RELOAD);
    Ok(())
}

pub fn back(handle: Hwnd) -> Result<(), String> {
    let browser = browser_of(handle).ok_or("the webview is closed")?;
    call_browser(browser, BROWSER_GO_BACK);
    Ok(())
}

pub fn forward(handle: Hwnd) -> Result<(), String> {
    let browser = browser_of(handle).ok_or("the webview is closed")?;
    call_browser(browser, BROWSER_GO_FORWARD);
    Ok(())
}

pub fn stop(handle: Hwnd) -> Result<(), String> {
    let browser = browser_of(handle).ok_or("the webview is closed")?;
    call_browser(browser, BROWSER_STOP_LOAD);
    Ok(())
}

pub fn focus(handle: Hwnd) {
    let Some(browser) = browser_of(handle) else {
        return;
    };
    unsafe {
        let get_host: extern "system" fn(*mut c_void) -> *mut c_void =
            std::mem::transmute(slot(browser, BROWSER_GET_HOST));
        let host = get_host(browser);
        if host.is_null() {
            return;
        }
        let focus: extern "system" fn(*mut c_void, i32) =
            std::mem::transmute(slot(host, HOST_SET_FOCUS));
        focus(host, 1);
        release(host);
    }
}

pub fn close(handle: Hwnd) {
    let entry = BROWSERS.with(|browsers| browsers.borrow_mut().remove(&handle));
    if let Some(entry) = entry {
        close_browser(entry.browser);
        unsafe { release(entry.browser) };
        if let Some(document) = entry.document {
            let _ = std::fs::remove_file(document);
        }
        entry.state.borrow_mut().handle = 0;
    }
}

pub fn cleanup_window(parent: Hwnd) {
    let entries: Vec<(Hwnd, BrowserEntry)> = BROWSERS.with(|browsers| {
        let mut browsers = browsers.borrow_mut();
        let handles: Vec<Hwnd> = browsers
            .iter()
            .filter(|(_, entry)| entry.parent == parent)
            .map(|(handle, _)| *handle)
            .collect();
        handles
            .into_iter()
            .filter_map(|handle| browsers.remove(&handle).map(|entry| (handle, entry)))
            .collect()
    });
    for (_, entry) in entries {
        close_browser(entry.browser);
        unsafe { release(entry.browser) };
        if let Some(document) = entry.document {
            let _ = std::fs::remove_file(document);
        }
        entry.state.borrow_mut().handle = 0;
    }
}

/// Drains the messages the page logged through the bridge. Under CEF, script
/// results cannot be read synchronously, so the bridge moves its queue to the
/// console (one tick behind); returns `None` when the handle is not a CEF view.
pub fn messages(handle: Hwnd) -> Option<Vec<String>> {
    let browser = browser_of(handle)?;
    let state = state_of(handle)?;
    execute_script(browser, "window.__goon_flush && window.__goon_flush()");
    let mut state = state.borrow_mut();
    Some(std::mem::take(&mut state.messages))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vtables_have_the_cef_sizes() {
        assert_eq!(CLIENT_SLOTS * std::mem::size_of::<usize>(), CLIENT_SIZE);
        assert_eq!(LIFE_SLOTS * std::mem::size_of::<usize>(), LIFE_SIZE);
        assert_eq!(LOAD_SLOTS * std::mem::size_of::<usize>(), LOAD_SIZE);
        assert_eq!(DISPLAY_SLOTS * std::mem::size_of::<usize>(), DISPLAY_SIZE);
        assert_eq!(std::mem::size_of::<CefString>(), STRING_SIZE);
        assert_eq!(STRING_DATA, 0);
        assert_eq!(STRING_LENGTH, 8);
        assert_eq!(STRING_DTOR, 16);
        assert_eq!(BASE_SLOTS, 5);
    }
}
