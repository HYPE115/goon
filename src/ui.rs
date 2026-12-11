//! Native Win32 GUI toolkit for GOON.
//!
//! The toolkit is intentionally dependency free. It draws its own widgets with
//! GDI, supports a themed frameless window with a custom title bar, and exposes
//! a persistent canvas that GOON can paint from a `paint` event. Handles are raw
//! `HWND` values exposed to GOON as numbers.

#![allow(
    non_snake_case,
    non_camel_case_types,
    dead_code,
    clippy::upper_case_acronyms,
    clippy::too_many_arguments,
    clippy::type_complexity
)]

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::ptr::{null, null_mut};

type HWND = isize;
type HINSTANCE = isize;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;
type HFONT = isize;
type HDC = isize;
type HBRUSH = isize;
type HPEN = isize;
type HBITMAP = isize;
type HGDIOBJ = isize;
type HANDLE = isize;

const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_ACTIVATE: u32 = 0x0006;
const WM_SETFOCUS: u32 = 0x0007;
const WM_KILLFOCUS: u32 = 0x0008;
const WM_ENABLE: u32 = 0x000A;
const WM_SETTEXT: u32 = 0x000C;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SETCURSOR: u32 = 0x0020;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_SETFONT: u32 = 0x0030;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_NCHITTEST: u32 = 0x0084;
const WM_NCPAINT: u32 = 0x0085;
const WM_NCACTIVATE: u32 = 0x0086;
const WM_KEYDOWN: u32 = 0x0100;
const WM_COMMAND: u32 = 0x0111;
const WM_TIMER: u32 = 0x0113;
/// Timer that wakes the event loop so CEF can process its work; it never
/// reaches GOON as a timer event.
const CEF_PUMP_TIMER: usize = 0xC3F;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_CTLCOLOREDIT: u32 = 0x0133;
const WM_CTLCOLORBTN: u32 = 0x0135;
const WM_CTLCOLORSTATIC: u32 = 0x0138;

const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_BORDER: u32 = 0x0080_0000;
const WS_TABSTOP: u32 = 0x0001_0000;
const WS_VSCROLL: u32 = 0x0020_0000;
const WS_CAPTION: u32 = 0x00C0_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_MINIMIZEBOX: u32 = 0x0002_0000;
const WS_MAXIMIZEBOX: u32 = 0x0001_0000;
const WS_THICKFRAME: u32 = 0x0004_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_APPWINDOW: u32 = 0x0004_0000;
const WS_OVERLAPPEDWINDOW: u32 =
    WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_THICKFRAME;

const CW_USEDEFAULT: i32 = 0x8000_0000u32 as i32;

const WINDOW_CLASS: &str = "GoonWindow";
const WIDGET_CLASS: &str = "GoonWidget";
const CANVAS_CLASS: &str = "GoonCanvas";

const ES_MULTILINE: u32 = 0x0004;
const ES_AUTOVSCROLL: u32 = 0x0040;
const ES_AUTOHSCROLL: u32 = 0x0080;
const ES_READONLY: u32 = 0x0800;
const SS_NOPREFIX: u32 = 0x0080;
const EM_SETMARGINS: u32 = 0x00D3;
const EC_LEFTMARGIN: usize = 0x0001;
const EC_RIGHTMARGIN: usize = 0x0002;

const BM_GETCHECK: u32 = 0x00F0;
const BM_SETCHECK: u32 = 0x00F1;
const BM_CLICK: u32 = 0x00F5;
const PBM_SETPOS: u32 = 0x0402;

const SW_HIDE: i32 = 0;
const SW_SHOWNORMAL: i32 = 1;
const SW_SHOW: i32 = 5;
const SW_MINIMIZE: i32 = 6;
const SW_MAXIMIZE: i32 = 3;
const SW_RESTORE: i32 = 9;
const SM_CXSCREEN: i32 = 0;
const SM_CYSCREEN: i32 = 1;
const LOGPIXELSY: i32 = 90;
const FW_NORMAL: i32 = 400;
const FW_BOLD: i32 = 700;
const DEFAULT_CHARSET: u32 = 1;
const CLEARTYPE_QUALITY: u32 = 5;

const MB_OK: u32 = 0x0000;
const MB_ICONERROR: u32 = 0x0010;
const MB_ICONINFORMATION: u32 = 0x0040;
const MB_ICONQUESTION: u32 = 0x0020;
const MB_YESNO: u32 = 0x0004;
const IDYES: i32 = 6;

const BIF_RETURNONLYFSDIRS: u32 = 0x0001;
const BIF_EDITBOX: u32 = 0x0010;
const BIF_NEWDIALOGSTYLE: u32 = 0x0040;
const COINIT_APARTMENTTHREADED: u32 = 0x2;

const CS_HREDRAW: u32 = 0x0002;
const CS_VREDRAW: u32 = 0x0001;
const CS_DBLCLKS: u32 = 0x0008;
const IDC_ARROW: usize = 32512;
const IDC_IBEAM: usize = 32513;
const IDC_HAND: usize = 32649;
const IDC_CROSS: usize = 32515;
const IDC_SIZEALL: usize = 32646;
const IDC_SIZEWE: usize = 32644;
const IDC_SIZENS: usize = 32645;
const IDC_SIZENWSE: usize = 32642;
const IDC_SIZENESW: usize = 32643;
const IDC_WAIT: usize = 32514;

const HTCAPTION: i32 = 2;
const HTCLIENT: i32 = 1;
const HTLEFT: i32 = 10;
const HTRIGHT: i32 = 11;
const HTTOP: i32 = 12;
const HTTOPLEFT: i32 = 13;
const HTTOPRIGHT: i32 = 14;
const HTBOTTOM: i32 = 15;
const HTBOTTOMLEFT: i32 = 16;
const HTBOTTOMRIGHT: i32 = 17;
const WA_INACTIVE: usize = 0;

const DT_TOP: u32 = 0x0000;
const DT_LEFT: u32 = 0x0000;
const DT_CENTER: u32 = 0x0001;
const DT_RIGHT: u32 = 0x0002;
const DT_VCENTER: u32 = 0x0004;
const DT_BOTTOM: u32 = 0x0008;
const DT_WORDBREAK: u32 = 0x0010;
const DT_SINGLELINE: u32 = 0x0020;
const DT_CALCRECT: u32 = 0x0400;
const DT_NOPREFIX: u32 = 0x0800;
const DT_END_ELLIPSIS: u32 = 0x8000;

const SRCCOPY: u32 = 0x00CC0020;
const HALFTONE: i32 = 4;
const NULL_BRUSH: i32 = 5;
const NULL_PEN: i32 = 8;
const PS_SOLID: u32 = 0;
const TRANSPARENT: i32 = 1;
const OPAQUE: i32 = 2;
const DEFAULT_GUI_FONT: i32 = 17;

const IMAGE_BITMAP: u32 = 0;
const LR_LOADFROMFILE: u32 = 0x0010;
const LR_CREATEDIBSECTION: u32 = 0x2000;

const CF_UNICODETEXT: u32 = 13;
const GMEM_MOVEABLE: u32 = 0x0002;

const VK_SHIFT: i32 = 16;
const VK_CONTROL: i32 = 17;
const VK_MENU: i32 = 18;
const VK_SPACE: i32 = 32;
const VK_RETURN: i32 = 13;

const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;

const TME_LEAVE: u32 = 2;
const MONITOR_DEFAULTTONEAREST: u32 = 2;

const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWA_BORDER_COLOR: u32 = 34;
const DWMWCP_DONOTROUND: i32 = 1;
const DWMWCP_ROUND: i32 = 2;

const OFN_READONLY: u32 = 0x0000_0001;
const OFN_OVERWRITEPROMPT: u32 = 0x0000_0002;
const OFN_HIDEREADONLY: u32 = 0x0000_0004;
const OFN_NOCHANGEDIR: u32 = 0x0000_0008;
const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
const OFN_EXPLORER: u32 = 0x0008_0000;

#[repr(C)]
struct WNDCLASSEXW {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: HINSTANCE,
    h_icon: isize,
    h_cursor: isize,
    hbr_background: isize,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: isize,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Default)]
struct MSG {
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    time: u32,
    pt: POINT,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct PAINTSTRUCT {
    hdc: HDC,
    erase: i32,
    rc_paint: RECT,
    restore: i32,
    inc_update: i32,
    reserved: [u8; 32],
}

#[repr(C)]
#[derive(Default)]
struct SIZE {
    cx: i32,
    cy: i32,
}

#[repr(C)]
struct BROWSEINFOW {
    hwnd_owner: HWND,
    pidl_root: *mut c_void,
    psz_display_name: *mut u16,
    lpsz_title: *const u16,
    ul_flags: u32,
    lpfn: Option<unsafe extern "system" fn(HWND, u32, LPARAM, LPARAM) -> i32>,
    l_param: LPARAM,
    i_image: i32,
}

#[repr(C)]
struct TRACKMOUSEEVENT {
    cb_size: u32,
    flags: u32,
    hwnd_track: HWND,
    hover_time: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct MARGINS {
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct MONITORINFO {
    cb_size: u32,
    rc_monitor: RECT,
    rc_work: RECT,
    flags: u32,
}

#[repr(C)]
struct NCCALCSIZE_PARAMS {
    rgrc: [RECT; 3],
    lppos: *mut c_void,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct MINMAXINFO {
    pt_reserved: POINT,
    pt_max_size: POINT,
    pt_max_position: POINT,
    pt_min_track_size: POINT,
    pt_max_track_size: POINT,
}

#[repr(C)]
struct TRIVERTEX {
    x: i32,
    y: i32,
    red: u16,
    green: u16,
    blue: u16,
    alpha: u16,
}

#[repr(C)]
struct GRADIENT_RECT {
    upper_left: u32,
    lower_right: u32,
}

#[repr(C)]
struct BITMAP {
    bm_type: i32,
    bm_width: i32,
    bm_height: i32,
    bm_width_bytes: i32,
    bm_planes: u16,
    bm_bits_pixel: u16,
    bm_bits: *mut c_void,
}

#[repr(C)]
struct OPENFILENAMEW {
    l_struct_size: u32,
    hwnd_owner: HWND,
    h_instance: HINSTANCE,
    lpstr_filter: *const u16,
    lpstr_custom_filter: *mut u16,
    n_max_cust_filter: u32,
    n_filter_index: u32,
    lpstr_file: *mut u16,
    n_max_file: u32,
    lpstr_file_title: *mut u16,
    n_max_file_title: u32,
    lpstr_initial_dir: *const u16,
    lpstr_title: *const u16,
    flags: u32,
    n_file_offset: u16,
    n_file_extension: u16,
    lpstr_def_ext: *const u16,
    l_cust_data: LPARAM,
    lpfn_hook: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> usize>,
    lp_template_name: *const u16,
    pv_reserved: *mut c_void,
    dw_reserved: u32,
    flags_ex: u32,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(class: *const WNDCLASSEXW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: HWND,
        menu: isize,
        instance: HINSTANCE,
        param: *mut c_void,
    ) -> HWND;
    fn DefWindowProcW(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    fn ShowWindow(hwnd: HWND, command: i32) -> i32;
    fn UpdateWindow(hwnd: HWND) -> i32;
    fn GetMessageW(message: *mut MSG, hwnd: HWND, min: u32, max: u32) -> i32;
    fn IsDialogMessageW(hwnd: HWND, message: *mut MSG) -> i32;
    fn TranslateMessage(message: *const MSG) -> i32;
    fn DispatchMessageW(message: *const MSG) -> LRESULT;
    fn PostQuitMessage(code: i32);
    fn DestroyWindow(hwnd: HWND) -> i32;
    fn SendMessageW(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    fn GetWindowTextW(hwnd: HWND, buffer: *mut u16, max: i32) -> i32;
    fn GetWindowTextLengthW(hwnd: HWND) -> i32;
    fn SetWindowTextW(hwnd: HWND, text: *const u16) -> i32;
    fn EnableWindow(hwnd: HWND, enabled: i32) -> i32;
    fn IsWindow(hwnd: HWND) -> i32;
    fn IsWindowEnabled(hwnd: HWND) -> i32;
    fn SetFocus(hwnd: HWND) -> HWND;
    fn GetFocus() -> HWND;
    fn GetSystemMetrics(index: i32) -> i32;
    fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
    fn LoadCursorW(instance: HINSTANCE, name: *const u16) -> isize;
    fn SetCursor(cursor: isize) -> isize;
    fn GetCursorPos(point: *mut POINT) -> i32;
    fn ScreenToClient(hwnd: HWND, point: *mut POINT) -> i32;
    fn AdjustWindowRectEx(rect: *mut RECT, style: u32, menu: i32, ex_style: u32) -> i32;
    fn MessageBoxW(owner: HWND, text: *const u16, title: *const u16, flags: u32) -> i32;
    fn GetClientRect(hwnd: HWND, rect: *mut RECT) -> i32;
    fn GetWindowRect(hwnd: HWND, rect: *mut RECT) -> i32;
    fn InvalidateRect(hwnd: HWND, rect: *const RECT, erase: i32) -> i32;
    fn BeginPaint(hwnd: HWND, paint: *mut PAINTSTRUCT) -> HDC;
    fn EndPaint(hwnd: HWND, paint: *const PAINTSTRUCT) -> i32;
    fn GetDC(hwnd: HWND) -> HDC;
    fn ReleaseDC(hwnd: HWND, dc: HDC) -> i32;
    fn SetTimer(
        hwnd: HWND,
        id: usize,
        elapse: u32,
        callback: Option<unsafe extern "system" fn(HWND, u32, usize, isize)>,
    ) -> usize;
    fn KillTimer(hwnd: HWND, id: usize) -> i32;
    fn GetParent(hwnd: HWND) -> HWND;
    fn SetCapture(hwnd: HWND) -> HWND;
    fn ReleaseCapture() -> i32;
    fn TrackMouseEvent(event: *mut TRACKMOUSEEVENT) -> i32;
    fn SetWindowPos(
        hwnd: HWND,
        after: HWND,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> i32;
    fn IsZoomed(hwnd: HWND) -> i32;
    fn MonitorFromWindow(hwnd: HWND, flags: u32) -> isize;
    fn GetMonitorInfoW(monitor: isize, info: *mut MONITORINFO) -> i32;
    fn SetProcessDPIAware() -> i32;
    fn GetKeyState(key: i32) -> i16;
    fn LoadImageW(
        instance: HINSTANCE,
        name: *const u16,
        kind: u32,
        cx: i32,
        cy: i32,
        load: u32,
    ) -> isize;
    fn OpenClipboard(owner: HWND) -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, data: HANDLE) -> HANDLE;
    fn GetClipboardData(format: u32) -> HANDLE;
    fn IsClipboardFormatAvailable(format: u32) -> i32;
    fn CloseClipboard() -> i32;
}

#[link(name = "uxtheme")]
extern "system" {
    fn SetWindowTheme(hwnd: HWND, app: *const u16, id: *const u16) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike_out: u32,
        charset: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_and_family: u32,
        face: *const u16,
    ) -> HFONT;
    fn GetDeviceCaps(dc: HDC, index: i32) -> i32;
    fn CreateCompatibleDC(dc: HDC) -> HDC;
    fn CreateCompatibleBitmap(dc: HDC, width: i32, height: i32) -> HBITMAP;
    fn SelectObject(dc: HDC, object: HGDIOBJ) -> HGDIOBJ;
    fn DeleteObject(object: HGDIOBJ) -> i32;
    fn DeleteDC(dc: HDC) -> i32;
    fn BitBlt(
        dst: HDC,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        src: HDC,
        sx: i32,
        sy: i32,
        rop: u32,
    ) -> i32;
    fn StretchBlt(
        dst: HDC,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        src: HDC,
        sx: i32,
        sy: i32,
        sw: i32,
        sh: i32,
        rop: u32,
    ) -> i32;
    fn SetStretchBltMode(dc: HDC, mode: i32) -> i32;
    fn CreateSolidBrush(color: u32) -> HBRUSH;
    fn CreatePen(style: u32, width: i32, color: u32) -> HPEN;
    fn GetStockObject(index: i32) -> HGDIOBJ;
    fn SetBkMode(dc: HDC, mode: i32) -> i32;
    fn SetTextColor(dc: HDC, color: u32) -> u32;
    fn SetBkColor(dc: HDC, color: u32) -> u32;
    fn DrawTextW(dc: HDC, text: *const u16, length: i32, rect: *mut RECT, format: u32) -> i32;
    fn GetTextExtentPoint32W(dc: HDC, text: *const u16, length: i32, size: *mut SIZE) -> i32;
    fn RoundRect(
        dc: HDC,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        width: i32,
        height: i32,
    ) -> i32;
    fn Rectangle(dc: HDC, left: i32, top: i32, right: i32, bottom: i32) -> i32;
    fn Ellipse(dc: HDC, left: i32, top: i32, right: i32, bottom: i32) -> i32;
    fn MoveToEx(dc: HDC, x: i32, y: i32, old: *mut POINT) -> i32;
    fn LineTo(dc: HDC, x: i32, y: i32) -> i32;
    fn FillRect(dc: HDC, rect: *const RECT, brush: HBRUSH) -> i32;
    fn GetObjectW(object: HGDIOBJ, size: i32, data: *mut c_void) -> i32;
}

#[link(name = "comdlg32")]
extern "system" {
    fn GetOpenFileNameW(info: *mut OPENFILENAMEW) -> i32;
    fn GetSaveFileNameW(info: *mut OPENFILENAMEW) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn SHBrowseForFolderW(info: *mut BROWSEINFOW) -> *mut c_void;
    fn SHGetPathFromIDListW(pidl: *const c_void, path: *mut u16) -> i32;
    fn ShellExecuteW(
        owner: HWND,
        operation: *const u16,
        file: *const u16,
        params: *const u16,
        directory: *const u16,
        show: i32,
    ) -> HINSTANCE;
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> i32;
    fn CoTaskMemFree(block: *mut c_void);
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(hwnd: HWND, attribute: u32, value: *const c_void, size: u32) -> i32;
    fn DwmExtendFrameIntoClientArea(hwnd: HWND, margins: *const MARGINS) -> i32;
}

#[link(name = "msimg32")]
extern "system" {
    fn GradientFill(
        dc: HDC,
        vertex: *const TRIVERTEX,
        vertices: u32,
        rect: *const GRADIENT_RECT,
        rects: u32,
        mode: u32,
    ) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> HANDLE;
    fn GlobalLock(memory: HANDLE) -> *mut c_void;
    fn GlobalUnlock(memory: HANDLE) -> i32;
    fn GlobalSize(memory: HANDLE) -> usize;
    fn GlobalFree(memory: HANDLE) -> HANDLE;
}

pub type Handle = isize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiEventKind {
    Click,
    DoubleClick,
    MouseDown,
    MouseUp,
    MouseMove,
    MouseLeave,
    Wheel,
    Key,
    Paint,
    Resize,
    Timer,
}

impl UiEventKind {
    pub fn name(self) -> &'static str {
        match self {
            UiEventKind::Click => "click",
            UiEventKind::DoubleClick => "doubleclick",
            UiEventKind::MouseDown => "mousedown",
            UiEventKind::MouseUp => "mouseup",
            UiEventKind::MouseMove => "mousemove",
            UiEventKind::MouseLeave => "mouseleave",
            UiEventKind::Wheel => "wheel",
            UiEventKind::Key => "key",
            UiEventKind::Paint => "paint",
            UiEventKind::Resize => "resize",
            UiEventKind::Timer => "timer",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct UiEvent {
    pub kind: UiEventKind,
    pub control: Handle,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub key: i32,
    pub delta: i32,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

impl UiEvent {
    fn new(kind: UiEventKind, control: Handle) -> Self {
        Self {
            kind,
            control,
            x: 0,
            y: 0,
            width: 0,
            height: 0,
            key: 0,
            delta: 0,
            shift: false,
            ctrl: false,
            alt: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Theme {
    dark: bool,
    background: u32,
    surface: u32,
    foreground: u32,
    muted: u32,
    accent: u32,
    accent_text: u32,
    border: u32,
    danger: u32,
    danger_text: u32,
}

impl Theme {
    fn light() -> Self {
        Self {
            dark: false,
            background: 0xF4F6F8,
            surface: 0xFFFFFF,
            foreground: 0x111827,
            muted: 0x6B7280,
            accent: 0x2563EB,
            accent_text: 0xFFFFFF,
            border: 0xD8DEE9,
            danger: 0xDC2626,
            danger_text: 0xFFFFFF,
        }
    }

    fn dark() -> Self {
        Self {
            dark: true,
            background: 0x0F1115,
            surface: 0x171A21,
            foreground: 0xF3F4F6,
            muted: 0x9CA3AF,
            accent: 0x5B8CFF,
            accent_text: 0x07101F,
            border: 0x2A2F3A,
            danger: 0xE5484D,
            danger_text: 0xFFFFFF,
        }
    }
}

#[derive(Clone, Debug)]
pub struct WindowOptions {
    pub dark: bool,
    pub background: u32,
    pub surface: u32,
    pub foreground: u32,
    pub muted: u32,
    pub accent: u32,
    pub accent_text: u32,
    pub border: u32,
    pub frameless: bool,
    pub titlebar: bool,
    pub titlebar_height: i32,
    pub resizable: bool,
    pub rounded: bool,
    pub shadow: bool,
    pub center: bool,
    pub min_width: i32,
    pub min_height: i32,
    pub font_name: String,
    pub font_size: i32,
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self::light()
    }
}

impl WindowOptions {
    pub fn light() -> Self {
        let theme = Theme::light();
        Self {
            dark: false,
            background: theme.background,
            surface: theme.surface,
            foreground: theme.foreground,
            muted: theme.muted,
            accent: theme.accent,
            accent_text: theme.accent_text,
            border: theme.border,
            frameless: false,
            titlebar: true,
            titlebar_height: 38,
            resizable: true,
            rounded: true,
            shadow: true,
            center: true,
            min_width: 160,
            min_height: 120,
            font_name: "Segoe UI".to_string(),
            font_size: 9,
        }
    }

    pub fn dark() -> Self {
        let theme = Theme::dark();
        Self {
            dark: true,
            background: theme.background,
            surface: theme.surface,
            foreground: theme.foreground,
            muted: theme.muted,
            accent: theme.accent,
            accent_text: theme.accent_text,
            border: theme.border,
            frameless: false,
            titlebar: true,
            titlebar_height: 38,
            resizable: true,
            rounded: true,
            shadow: true,
            center: true,
            min_width: 160,
            min_height: 120,
            font_name: "Segoe UI".to_string(),
            font_size: 9,
        }
    }

    fn theme(&self) -> Theme {
        Theme {
            dark: self.dark,
            background: self.background,
            surface: self.surface,
            foreground: self.foreground,
            muted: self.muted,
            accent: self.accent,
            accent_text: self.accent_text,
            border: self.border,
            danger: 0xDC2626,
            danger_text: 0xFFFFFF,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextVAlign {
    Top,
    Center,
    Bottom,
}

#[derive(Clone, Default, Debug)]
pub struct StyleOverrides {
    pub background: Option<u32>,
    pub foreground: Option<u32>,
    pub accent: Option<u32>,
    pub border: Option<u32>,
    pub radius: Option<i32>,
    pub border_width: Option<i32>,
    pub variant: Option<ButtonVariant>,
    pub align: Option<TextAlign>,
    pub cursor: Option<isize>,
}

#[derive(Clone, Debug)]
pub struct TextStyle {
    pub font: String,
    pub size: i32,
    pub bold: bool,
    pub italic: bool,
    pub align: TextAlign,
    pub valign: TextVAlign,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub wrap: bool,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            font: "Segoe UI".to_string(),
            size: 10,
            bold: false,
            italic: false,
            align: TextAlign::Left,
            valign: TextVAlign::Top,
            width: None,
            height: None,
            wrap: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ControlKind {
    Label,
    Input,
    Log,
    Button,
    Checkbox,
    Progress,
    Panel,
    Canvas,
}

impl ControlKind {
    fn custom(self) -> bool {
        matches!(
            self,
            ControlKind::Button
                | ControlKind::Checkbox
                | ControlKind::Progress
                | ControlKind::Panel
        )
    }

    fn editable(self) -> bool {
        matches!(self, ControlKind::Input | ControlKind::Log)
    }
}

#[derive(Clone)]
struct ControlState {
    kind: ControlKind,
    parent: Handle,
    overrides: StyleOverrides,
    checked: bool,
    progress: i64,
    hover: bool,
    pressed: bool,
    font: HFONT,
}

#[derive(Clone)]
struct WindowState {
    events: VecDeque<UiEvent>,
    theme: Theme,
    frameless: bool,
    custom_titlebar: bool,
    titlebar_height: i32,
    resizable: bool,
    min_width: i32,
    min_height: i32,
    hot: i32,
    pressed: i32,
    tracking_leave: bool,
    active: bool,
    font: HFONT,
    titlebar_font: HFONT,
    font_name: String,
    font_size: i32,
    controls: Vec<Handle>,
}

struct CanvasState {
    width: i32,
    height: i32,
    dc: HDC,
    bitmap: HBITMAP,
    old_bitmap: HBITMAP,
    background: u32,
    needs_paint: bool,
    paint_queued: bool,
    dirty: bool,
    cursor: isize,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct FontKey {
    face: String,
    size: i32,
    weight: i32,
    italic: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct PenKey {
    color: u32,
    width: i32,
}

thread_local! {
    static WINDOWS: RefCell<HashMap<Handle, WindowState>> = RefCell::new(HashMap::new());
    static CONTROLS: RefCell<HashMap<Handle, ControlState>> = RefCell::new(HashMap::new());
    static CANVASES: RefCell<HashMap<Handle, CanvasState>> = RefCell::new(HashMap::new());
    static BRUSHES: RefCell<HashMap<u32, HBRUSH>> = RefCell::new(HashMap::new());
    static PENS: RefCell<HashMap<PenKey, HPEN>> = RefCell::new(HashMap::new());
    static FONTS: RefCell<HashMap<FontKey, HFONT>> = RefCell::new(HashMap::new());
    static CLASS_READY: Cell<bool> = const { Cell::new(false) };
    static COM_READY: Cell<bool> = const { Cell::new(false) };
    static DPI_READY: Cell<bool> = const { Cell::new(false) };
    static DPI: Cell<i32> = const { Cell::new(0) };
}

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

fn last_error(context: &str) -> String {
    format!("{}: {}", context, std::io::Error::last_os_error())
}

fn loword(value: usize) -> i32 {
    (value & 0xFFFF) as i32
}

fn hiword(value: usize) -> i32 {
    ((value >> 16) & 0xFFFF) as i32
}

fn signed_word(value: usize) -> i32 {
    (value as u16 as i16) as i32
}

fn lparam_point(lparam: LPARAM) -> (i32, i32) {
    let value = lparam as usize;
    (signed_word(value), signed_word(value >> 16))
}

fn rgb_ref(color: u32) -> u32 {
    ((color & 0xFF) << 16) | (color & 0x00FF00) | ((color >> 16) & 0xFF)
}

fn color_parts(color: u32) -> (i32, i32, i32) {
    (
        ((color >> 16) & 0xFF) as i32,
        ((color >> 8) & 0xFF) as i32,
        (color & 0xFF) as i32,
    )
}

fn color_from_parts(r: i32, g: i32, b: i32) -> u32 {
    ((r.clamp(0, 255) as u32) << 16) | ((g.clamp(0, 255) as u32) << 8) | b.clamp(0, 255) as u32
}

fn blend_color(from: u32, to: u32, amount: i32) -> u32 {
    let amount = amount.clamp(0, 255);
    let (fr, fg, fb) = color_parts(from);
    let (tr, tg, tb) = color_parts(to);
    color_from_parts(
        (fr * (255 - amount) + tr * amount) / 255,
        (fg * (255 - amount) + tg * amount) / 255,
        (fb * (255 - amount) + tb * amount) / 255,
    )
}

fn lighten(color: u32, amount: i32) -> u32 {
    blend_color(color, 0xFFFFFF, amount)
}

fn darken(color: u32, amount: i32) -> u32 {
    blend_color(color, 0x000000, amount)
}

fn enable_dpi_awareness() {
    DPI_READY.with(|ready| {
        if !ready.get() {
            unsafe {
                SetProcessDPIAware();
            }
            ready.set(true);
        }
    });
}

fn dpi() -> i32 {
    DPI.with(|value| {
        let current = value.get();
        if current > 0 {
            return current;
        }
        let dc = unsafe { GetDC(0) };
        let detected = if dc != 0 {
            let found = unsafe { GetDeviceCaps(dc, LOGPIXELSY) };
            unsafe {
                ReleaseDC(0, dc);
            }
            found
        } else {
            96
        };
        let detected = if detected > 0 { detected } else { 96 };
        value.set(detected);
        detected
    })
}

fn font_for(face: &str, size: i32, bold: bool, italic: bool) -> HFONT {
    let key = FontKey {
        face: face.to_string(),
        size: size.clamp(6, 96),
        weight: if bold { FW_BOLD } else { FW_NORMAL },
        italic,
    };
    let cached = FONTS.with(|fonts| fonts.borrow().get(&key).copied());
    if let Some(font) = cached {
        return font;
    }
    let height = -(key.size * dpi() / 72);
    let face = to_wide(&key.face);
    let created = unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            key.weight,
            u32::from(italic),
            0,
            0,
            DEFAULT_CHARSET,
            0,
            0,
            CLEARTYPE_QUALITY,
            0,
            face.as_ptr(),
        )
    };
    if created != 0 {
        FONTS.with(|fonts| {
            fonts.borrow_mut().insert(key, created);
        });
    }
    created
}

fn brush_for(color: u32) -> HBRUSH {
    let cached = BRUSHES.with(|brushes| brushes.borrow().get(&color).copied());
    if let Some(brush) = cached {
        return brush;
    }
    let created = unsafe { CreateSolidBrush(rgb_ref(color)) };
    if created != 0 {
        BRUSHES.with(|brushes| {
            brushes.borrow_mut().insert(color, created);
        });
    }
    created
}

fn pen_for(color: u32, width: i32) -> HPEN {
    let key = PenKey {
        color,
        width: width.clamp(1, 32),
    };
    let cached = PENS.with(|pens| pens.borrow().get(&key).copied());
    if let Some(pen) = cached {
        return pen;
    }
    let created = unsafe { CreatePen(PS_SOLID, key.width, rgb_ref(key.color)) };
    if created != 0 {
        PENS.with(|pens| {
            pens.borrow_mut().insert(key, created);
        });
    }
    created
}

fn window_state(handle: Handle) -> Option<WindowState> {
    WINDOWS.with(|windows| windows.borrow().get(&handle).cloned())
}

fn control_state(handle: Handle) -> Option<ControlState> {
    CONTROLS.with(|controls| controls.borrow().get(&handle).cloned())
}

fn parent_of(handle: Handle) -> Handle {
    CONTROLS
        .with(|controls| controls.borrow().get(&handle).map(|state| state.parent))
        .unwrap_or_else(|| unsafe { GetParent(handle) })
}

fn root_window(mut handle: Handle) -> Option<Handle> {
    for _ in 0..32 {
        if WINDOWS.with(|windows| windows.borrow().contains_key(&handle)) {
            return Some(handle);
        }
        let parent =
            CONTROLS.with(|controls| controls.borrow().get(&handle).map(|state| state.parent));
        match parent {
            Some(next) if next != 0 => handle = next,
            _ => return None,
        }
    }
    None
}

fn theme_for(handle: Handle) -> Theme {
    let mut current = handle;
    for _ in 0..32 {
        let found = WINDOWS.with(|windows| windows.borrow().get(&current).map(|state| state.theme));
        if let Some(theme) = found {
            return theme;
        }
        let parent =
            CONTROLS.with(|controls| controls.borrow().get(&current).map(|state| state.parent));
        match parent {
            Some(next) if next != 0 => current = next,
            _ => break,
        }
    }
    Theme::light()
}

fn window_font(handle: Handle) -> HFONT {
    root_window(handle)
        .and_then(window_state)
        .map(|state| state.font)
        .unwrap_or_else(|| font_for("Segoe UI", 9, false, false))
}

fn content_offset(parent: Handle) -> i32 {
    WINDOWS
        .with(|windows| {
            windows.borrow().get(&parent).map(|state| {
                if state.custom_titlebar {
                    state.titlebar_height
                } else {
                    0
                }
            })
        })
        .unwrap_or(0)
}

fn container_background(handle: Handle) -> u32 {
    let theme = theme_for(handle);
    if let Some(state) = control_state(handle) {
        if state.kind == ControlKind::Panel {
            return state.overrides.background.unwrap_or(theme.surface);
        }
    }
    theme.background
}

fn cursor_for_name(name: &str) -> Option<isize> {
    let id = match name {
        "arrow" | "default" => IDC_ARROW,
        "hand" | "pointer" => IDC_HAND,
        "ibeam" | "text" => IDC_IBEAM,
        "cross" | "crosshair" => IDC_CROSS,
        "move" | "sizeall" => IDC_SIZEALL,
        "sizewe" | "horizontal" => IDC_SIZEWE,
        "sizens" | "vertical" => IDC_SIZENS,
        "sizenwse" => IDC_SIZENWSE,
        "sizenesw" => IDC_SIZENESW,
        "wait" | "busy" => IDC_WAIT,
        _ => return None,
    };
    let cursor = unsafe { LoadCursorW(0, id as *const u16) };
    Some(cursor)
}

fn is_hand_cursor(kind: ControlKind) -> bool {
    matches!(kind, ControlKind::Button | ControlKind::Checkbox)
}

fn push_event(parent: Handle, event: UiEvent) {
    WINDOWS.with(|windows| {
        if let Some(state) = windows.borrow_mut().get_mut(&parent) {
            state.events.push_back(event);
        }
    });
}

fn push_control_event(control: Handle, event: UiEvent) {
    let parent = parent_of(control);
    if parent != 0 {
        push_event(parent, event);
    }
}

fn apply_dwm_style(hwnd: Handle, options: &WindowOptions) {
    let dark: i32 = i32::from(options.dark);
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
        let corner: i32 = if options.rounded {
            DWMWCP_ROUND
        } else {
            DWMWCP_DONOTROUND
        };
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
        let border = rgb_ref(options.border);
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border as *const u32 as *const c_void,
            std::mem::size_of::<u32>() as u32,
        );
        if options.frameless && options.shadow {
            let margins = MARGINS {
                left: 1,
                right: 1,
                top: 1,
                bottom: 1,
            };
            DwmExtendFrameIntoClientArea(hwnd, &margins);
        }
    }
}

fn apply_control_theme(hwnd: Handle, dark: bool) {
    let app = to_wide(if dark {
        "DarkMode_Explorer"
    } else {
        "Explorer"
    });
    unsafe {
        SetWindowTheme(hwnd, app.as_ptr(), null());
    }
}

fn fill_rect_raw(dc: HDC, x: i32, y: i32, width: i32, height: i32, color: u32) {
    if width <= 0 || height <= 0 {
        return;
    }
    let rect = RECT {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    };
    unsafe {
        FillRect(dc, &rect, brush_for(color));
    }
}

fn fill_round_rect_raw(
    dc: HDC,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    radius: i32,
    fill: u32,
    border: u32,
    border_width: i32,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let brush = brush_for(fill);
    let old_brush = unsafe { SelectObject(dc, brush) };
    let pen = if border_width > 0 {
        pen_for(border, border_width)
    } else {
        unsafe { GetStockObject(NULL_PEN) as HPEN }
    };
    let old_pen = unsafe { SelectObject(dc, pen) };
    let radius = radius.clamp(0, width.min(height) / 2);
    if radius > 0 {
        unsafe {
            RoundRect(dc, x, y, x + width, y + height, radius * 2, radius * 2);
        }
    } else {
        unsafe {
            Rectangle(dc, x, y, x + width, y + height);
        }
    }
    unsafe {
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
    }
}

fn stroke_round_rect_raw(
    dc: HDC,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    radius: i32,
    color: u32,
    border_width: i32,
) {
    if width <= 0 || height <= 0 || border_width <= 0 {
        return;
    }
    let brush = unsafe { GetStockObject(NULL_BRUSH) as HBRUSH };
    let old_brush = unsafe { SelectObject(dc, brush) };
    let pen = pen_for(color, border_width);
    let old_pen = unsafe { SelectObject(dc, pen) };
    let radius = radius.clamp(0, width.min(height) / 2);
    if radius > 0 {
        unsafe {
            RoundRect(dc, x, y, x + width, y + height, radius * 2, radius * 2);
        }
    } else {
        unsafe {
            Rectangle(dc, x, y, x + width, y + height);
        }
    }
    unsafe {
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
    }
}

fn ellipse_raw(
    dc: HDC,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    fill: Option<u32>,
    stroke: Option<(u32, i32)>,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let brush = match fill {
        Some(color) => brush_for(color),
        None => unsafe { GetStockObject(NULL_BRUSH) as HBRUSH },
    };
    let old_brush = unsafe { SelectObject(dc, brush) };
    let pen = match stroke {
        Some((color, line_width)) => pen_for(color, line_width),
        None => unsafe { GetStockObject(NULL_PEN) as HPEN },
    };
    let old_pen = unsafe { SelectObject(dc, pen) };
    unsafe {
        Ellipse(dc, x, y, x + width, y + height);
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
    }
}

fn line_raw(dc: HDC, x1: i32, y1: i32, x2: i32, y2: i32, color: u32, width: i32) {
    let pen = pen_for(color, width);
    let old_pen = unsafe { SelectObject(dc, pen) };
    unsafe {
        MoveToEx(dc, x1, y1, null_mut());
        LineTo(dc, x2, y2);
        SelectObject(dc, old_pen);
    }
}

fn draw_text_raw(dc: HDC, text: &str, rect: &mut RECT, color: u32, font: HFONT, flags: u32) -> i32 {
    if text.is_empty() {
        return 0;
    }
    let wide = to_wide(text);
    let old_font = if font != 0 {
        unsafe { SelectObject(dc, font) }
    } else {
        0
    };
    unsafe {
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, rgb_ref(color));
    }
    let height = unsafe { DrawTextW(dc, wide.as_ptr(), -1, rect, flags | DT_NOPREFIX) };
    if old_font != 0 {
        unsafe {
            SelectObject(dc, old_font);
        }
    }
    height
}

fn measure_text_raw(
    dc: HDC,
    text: &str,
    font: HFONT,
    width: Option<i32>,
    wrap: bool,
) -> (i32, i32) {
    if text.is_empty() {
        return (0, 0);
    }
    let wide = to_wide(text);
    let old_font = if font != 0 {
        unsafe { SelectObject(dc, font) }
    } else {
        0
    };
    let result = if let Some(width) = width {
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: width.max(1),
            bottom: 0,
        };
        let flags = DT_CALCRECT | DT_NOPREFIX | if wrap { DT_WORDBREAK } else { DT_SINGLELINE };
        unsafe {
            DrawTextW(dc, wide.as_ptr(), -1, &mut rect, flags);
        }
        (rect.right - rect.left, rect.bottom - rect.top)
    } else {
        let mut size = SIZE::default();
        unsafe {
            GetTextExtentPoint32W(dc, wide.as_ptr(), (wide.len() - 1) as i32, &mut size);
        }
        (size.cx, size.cy)
    };
    if old_font != 0 {
        unsafe {
            SelectObject(dc, old_font);
        }
    }
    result
}

fn paint_buffered<F>(hwnd: Handle, background: u32, paint: F)
where
    F: FnOnce(HDC, &RECT),
{
    let mut paint_struct = PAINTSTRUCT {
        hdc: 0,
        erase: 0,
        rc_paint: RECT::default(),
        restore: 0,
        inc_update: 0,
        reserved: [0; 32],
    };
    let hdc = unsafe { BeginPaint(hwnd, &mut paint_struct) };
    if hdc == 0 {
        return;
    }
    let mut rect = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut rect);
    }
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width > 0 && height > 0 {
        let memory = unsafe { CreateCompatibleDC(hdc) };
        if memory != 0 {
            let bitmap = unsafe { CreateCompatibleBitmap(hdc, width, height) };
            if bitmap != 0 {
                let old_bitmap = unsafe { SelectObject(memory, bitmap) };
                fill_rect_raw(memory, 0, 0, width, height, background);
                paint(memory, &rect);
                unsafe {
                    BitBlt(hdc, 0, 0, width, height, memory, 0, 0, SRCCOPY);
                    SelectObject(memory, old_bitmap);
                    DeleteObject(bitmap);
                }
            }
            unsafe {
                DeleteDC(memory);
            }
        }
    }
    unsafe {
        EndPaint(hwnd, &paint_struct);
    }
}

fn text_flags(align: TextAlign) -> u32 {
    match align {
        TextAlign::Left => DT_LEFT,
        TextAlign::Center => DT_CENTER,
        TextAlign::Right => DT_RIGHT,
    }
}

fn button_colors(state: &ControlState, theme: Theme, parent_bg: u32) -> (u32, u32, u32) {
    let variant = state.overrides.variant.unwrap_or(ButtonVariant::Primary);
    let mut background = match variant {
        ButtonVariant::Primary => theme.accent,
        ButtonVariant::Secondary => theme.surface,
        ButtonVariant::Ghost => parent_bg,
        ButtonVariant::Danger => theme.danger,
    };
    let mut foreground = match variant {
        ButtonVariant::Primary => theme.accent_text,
        ButtonVariant::Secondary | ButtonVariant::Ghost => theme.foreground,
        ButtonVariant::Danger => theme.danger_text,
    };
    let mut border = match variant {
        ButtonVariant::Primary => theme.accent,
        ButtonVariant::Secondary => theme.border,
        ButtonVariant::Ghost => parent_bg,
        ButtonVariant::Danger => theme.danger,
    };
    if let Some(color) = state.overrides.background {
        background = color;
    }
    if let Some(color) = state.overrides.foreground {
        foreground = color;
    }
    if let Some(color) = state.overrides.border {
        border = color;
    }
    if let Some(color) = state.overrides.accent {
        if variant == ButtonVariant::Primary {
            background = color;
            border = color;
        }
    }
    (background, foreground, border)
}

fn paint_widget(hwnd: Handle) {
    let Some(state) = control_state(hwnd) else {
        paint_buffered(hwnd, container_background(parent_of(hwnd)), |_, _| {});
        return;
    };
    let parent = state.parent;
    let theme = theme_for(parent);
    let parent_bg = container_background(parent);
    let enabled = unsafe { IsWindowEnabled(hwnd) != 0 };
    let focused = unsafe { GetFocus() == hwnd };
    let text = get_text(hwnd).unwrap_or_default();
    let font = if state.font != 0 {
        state.font
    } else {
        window_font(parent)
    };
    let radius = state.overrides.radius.unwrap_or(match state.kind {
        ControlKind::Button => 8,
        ControlKind::Panel => 10,
        ControlKind::Progress => 7,
        _ => 4,
    });
    let border_width = state.overrides.border_width.unwrap_or(1);

    match state.kind {
        ControlKind::Button => {
            let (mut background, foreground, border) = button_colors(&state, theme, parent_bg);
            if state.hover && enabled {
                background = lighten(background, 18);
            }
            if state.pressed && enabled {
                background = darken(background, 22);
            }
            if !enabled {
                background = blend_color(background, parent_bg, 170);
            }
            let foreground = if enabled {
                foreground
            } else {
                blend_color(foreground, parent_bg, 120)
            };
            paint_buffered(hwnd, parent_bg, |dc, rect| {
                let width = rect.right - rect.left;
                let height = rect.bottom - rect.top;
                fill_round_rect_raw(
                    dc,
                    0,
                    0,
                    width,
                    height,
                    radius,
                    background,
                    border,
                    border_width,
                );
                if focused {
                    stroke_round_rect_raw(
                        dc,
                        2,
                        2,
                        width - 4,
                        height - 4,
                        (radius - 2).max(1),
                        blend_color(foreground, background, 110),
                        1,
                    );
                }
                let mut text_rect = RECT {
                    left: 8,
                    top: 0,
                    right: width - 8,
                    bottom: height,
                };
                let align = state.overrides.align.unwrap_or(TextAlign::Center);
                draw_text_raw(
                    dc,
                    &text,
                    &mut text_rect,
                    foreground,
                    font,
                    text_flags(align) | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
                );
            });
        }
        ControlKind::Checkbox => {
            let foreground = if enabled {
                state.overrides.foreground.unwrap_or(theme.foreground)
            } else {
                theme.muted
            };
            let accent = state.overrides.accent.unwrap_or(theme.accent);
            let border = state.overrides.border.unwrap_or(theme.border);
            let box_size = 18;
            paint_buffered(hwnd, parent_bg, |dc, rect| {
                let height = rect.bottom - rect.top;
                let top = (height - box_size) / 2;
                if state.checked {
                    fill_round_rect_raw(dc, 1, top, box_size, box_size, radius, accent, accent, 1);
                    if enabled {
                        line_raw(dc, 5, top + 9, 8, top + 12, theme.accent_text, 2);
                        line_raw(dc, 8, top + 12, 14, top + 5, theme.accent_text, 2);
                    }
                } else {
                    let box_bg = if state.hover && enabled {
                        blend_color(theme.surface, accent, 18)
                    } else {
                        theme.surface
                    };
                    fill_round_rect_raw(
                        dc,
                        1,
                        top,
                        box_size,
                        box_size,
                        radius,
                        box_bg,
                        if focused { accent } else { border },
                        1,
                    );
                }
                let mut text_rect = RECT {
                    left: box_size + 9,
                    top: 0,
                    right: rect.right - rect.left,
                    bottom: height,
                };
                draw_text_raw(
                    dc,
                    &text,
                    &mut text_rect,
                    foreground,
                    font,
                    DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
                );
            });
        }
        ControlKind::Progress => {
            let background = state.overrides.background.unwrap_or(theme.surface);
            let border = state.overrides.border.unwrap_or(theme.border);
            let accent = state.overrides.accent.unwrap_or(theme.accent);
            let progress = state.progress.clamp(0, 100);
            paint_buffered(hwnd, parent_bg, |dc, rect| {
                let width = rect.right - rect.left;
                let height = rect.bottom - rect.top;
                fill_round_rect_raw(dc, 0, 0, width, height, radius, background, border, 1);
                let inner = (width - 4).max(0);
                let filled = (inner * progress as i32 / 100).clamp(0, inner);
                if filled > 0 {
                    fill_round_rect_raw(
                        dc,
                        2,
                        2,
                        filled,
                        height - 4,
                        (radius - 2).max(1),
                        accent,
                        accent,
                        0,
                    );
                }
            });
        }
        ControlKind::Panel => {
            let background = state.overrides.background.unwrap_or(theme.surface);
            let border = state.overrides.border.unwrap_or(theme.border);
            paint_buffered(hwnd, parent_bg, |dc, rect| {
                let width = rect.right - rect.left;
                let height = rect.bottom - rect.top;
                fill_round_rect_raw(
                    dc,
                    0,
                    0,
                    width,
                    height,
                    radius,
                    background,
                    border,
                    border_width,
                );
                if !text.is_empty() {
                    let mut text_rect = RECT {
                        left: 12,
                        top: 8,
                        right: width - 12,
                        bottom: height - 8,
                    };
                    draw_text_raw(
                        dc,
                        &text,
                        &mut text_rect,
                        theme.muted,
                        font,
                        DT_LEFT | DT_TOP,
                    );
                }
            });
        }
        _ => {
            paint_buffered(hwnd, parent_bg, |_, _| {});
        }
    }
}

fn trigger_widget(control: Handle, x: i32, y: i32) {
    let Some(state) = control_state(control) else {
        return;
    };
    if unsafe { IsWindowEnabled(control) } == 0 {
        return;
    }
    if state.kind == ControlKind::Checkbox {
        CONTROLS.with(|controls| {
            if let Some(mutable) = controls.borrow_mut().get_mut(&control) {
                mutable.checked = !mutable.checked;
            }
        });
        unsafe {
            InvalidateRect(control, null(), 0);
        }
    }
    if matches!(state.kind, ControlKind::Button | ControlKind::Checkbox) {
        let mut event = UiEvent::new(UiEventKind::Click, control);
        event.x = x;
        event.y = y;
        push_control_event(control, event);
    }
}

unsafe extern "system" fn widget_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_PAINT => {
            paint_widget(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        WM_MOUSEMOVE => {
            CONTROLS.with(|controls| {
                if let Some(state) = controls.borrow_mut().get_mut(&hwnd) {
                    if !state.hover {
                        state.hover = true;
                        let mut track = TRACKMOUSEEVENT {
                            cb_size: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            flags: TME_LEAVE,
                            hwnd_track: hwnd,
                            hover_time: 0,
                        };
                        TrackMouseEvent(&mut track);
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
            });
            0
        }
        WM_MOUSELEAVE => {
            CONTROLS.with(|controls| {
                if let Some(state) = controls.borrow_mut().get_mut(&hwnd) {
                    state.hover = false;
                    InvalidateRect(hwnd, null(), 0);
                }
            });
            0
        }
        WM_LBUTTONDOWN => {
            let pressed = CONTROLS.with(|controls| {
                if let Some(state) = controls.borrow_mut().get_mut(&hwnd) {
                    state.pressed = true;
                    true
                } else {
                    false
                }
            });
            if pressed {
                SetCapture(hwnd);
                SetFocus(hwnd);
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = lparam_point(lparam);
            let pressed = CONTROLS.with(|controls| {
                if let Some(state) = controls.borrow_mut().get_mut(&hwnd) {
                    let was = state.pressed;
                    state.pressed = false;
                    was
                } else {
                    false
                }
            });
            ReleaseCapture();
            InvalidateRect(hwnd, null(), 0);
            if pressed {
                let mut rect = RECT::default();
                GetClientRect(hwnd, &mut rect);
                if x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom {
                    trigger_widget(hwnd, x, y);
                }
            }
            0
        }
        WM_LBUTTONDBLCLK => 0,
        WM_KEYDOWN => {
            let key = loword(wparam);
            if key == VK_SPACE || key == VK_RETURN {
                let mut rect = RECT::default();
                GetClientRect(hwnd, &mut rect);
                trigger_widget(
                    hwnd,
                    (rect.right - rect.left) / 2,
                    (rect.bottom - rect.top) / 2,
                );
                return 0;
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_SETCURSOR => {
            let state = control_state(hwnd);
            let kind = state.as_ref().map(|s| s.kind).unwrap_or(ControlKind::Panel);
            let override_cursor = state.and_then(|s| s.overrides.cursor);
            let cursor = if let Some(cursor) = override_cursor {
                cursor
            } else if is_hand_cursor(kind) && IsWindowEnabled(hwnd) != 0 {
                cursor_for_name("hand").unwrap_or(0)
            } else {
                cursor_for_name("arrow").unwrap_or(0)
            };
            if cursor != 0 {
                SetCursor(cursor);
                return 1;
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_SETFOCUS | WM_KILLFOCUS | WM_ENABLE | WM_SETTEXT | WM_SIZE => {
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_DESTROY => {
            CONTROLS.with(|controls| {
                controls.borrow_mut().remove(&hwnd);
            });
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn canvas_event(hwnd: Handle, kind: UiEventKind, x: i32, y: i32) {
    let mut event = UiEvent::new(kind, hwnd);
    event.x = x;
    event.y = y;
    push_control_event(hwnd, event);
}

unsafe extern "system" fn canvas_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_PAINT => {
            let mut paint_struct = PAINTSTRUCT {
                hdc: 0,
                erase: 0,
                rc_paint: RECT::default(),
                restore: 0,
                inc_update: 0,
                reserved: [0; 32],
            };
            let hdc = BeginPaint(hwnd, &mut paint_struct);
            if hdc != 0 {
                let mut rect = RECT::default();
                GetClientRect(hwnd, &mut rect);
                let width = rect.right - rect.left;
                let height = rect.bottom - rect.top;
                let mut queue_paint = false;
                CANVASES.with(|canvases| {
                    if let Some(state) = canvases.borrow_mut().get_mut(&hwnd) {
                        if state.needs_paint && !state.paint_queued {
                            state.paint_queued = true;
                            queue_paint = true;
                        }
                        if width > 0 && height > 0 {
                            BitBlt(hdc, 0, 0, width, height, state.dc, 0, 0, SRCCOPY);
                        }
                    }
                });
                if queue_paint {
                    let mut event = UiEvent::new(UiEventKind::Paint, hwnd);
                    event.width = width;
                    event.height = height;
                    push_control_event(hwnd, event);
                }
                EndPaint(hwnd, &paint_struct);
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            let width = loword(lparam as usize);
            let height = hiword(lparam as usize);
            if width > 0 && height > 0 {
                resize_canvas(hwnd, width, height);
                CANVASES.with(|canvases| {
                    if let Some(state) = canvases.borrow_mut().get_mut(&hwnd) {
                        state.needs_paint = true;
                        state.paint_queued = false;
                    }
                });
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_point(lparam);
            CONTROLS.with(|controls| {
                if let Some(state) = controls.borrow_mut().get_mut(&hwnd) {
                    let mut track = TRACKMOUSEEVENT {
                        cb_size: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        flags: TME_LEAVE,
                        hwnd_track: hwnd,
                        hover_time: 0,
                    };
                    TrackMouseEvent(&mut track);
                    if !state.hover {
                        state.hover = true;
                    }
                }
            });
            canvas_event(hwnd, UiEventKind::MouseMove, x, y);
            0
        }
        WM_MOUSELEAVE => {
            CONTROLS.with(|controls| {
                if let Some(state) = controls.borrow_mut().get_mut(&hwnd) {
                    state.hover = false;
                }
            });
            canvas_event(hwnd, UiEventKind::MouseLeave, 0, 0);
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_point(lparam);
            SetFocus(hwnd);
            canvas_event(hwnd, UiEventKind::MouseDown, x, y);
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = lparam_point(lparam);
            canvas_event(hwnd, UiEventKind::MouseUp, x, y);
            canvas_event(hwnd, UiEventKind::Click, x, y);
            0
        }
        WM_LBUTTONDBLCLK => {
            let (x, y) = lparam_point(lparam);
            canvas_event(hwnd, UiEventKind::DoubleClick, x, y);
            0
        }
        WM_MOUSEWHEEL => {
            let mut point = POINT {
                x: signed_word(lparam as usize),
                y: signed_word((lparam as usize) >> 16),
            };
            ScreenToClient(hwnd, &mut point);
            let mut event = UiEvent::new(UiEventKind::Wheel, hwnd);
            event.x = point.x;
            event.y = point.y;
            event.delta = (wparam >> 16) as u16 as i16 as i32;
            push_control_event(hwnd, event);
            0
        }
        WM_KEYDOWN => {
            let mut event = UiEvent::new(UiEventKind::Key, hwnd);
            event.key = loword(wparam);
            event.shift = (GetKeyState(VK_SHIFT) as u16 & 0x8000) != 0;
            event.ctrl = (GetKeyState(VK_CONTROL) as u16 & 0x8000) != 0;
            event.alt = (GetKeyState(VK_MENU) as u16 & 0x8000) != 0;
            push_control_event(hwnd, event);
            0
        }
        WM_SETCURSOR => {
            let cursor = CANVASES
                .with(|canvases| canvases.borrow().get(&hwnd).map(|state| state.cursor))
                .unwrap_or(0);
            if cursor != 0 {
                SetCursor(cursor);
                return 1;
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_DESTROY => {
            drop_canvas(hwnd);
            CONTROLS.with(|controls| {
                controls.borrow_mut().remove(&hwnd);
            });
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

const TITLEBAR_BUTTON_WIDTH: i32 = 46;

fn titlebar_hit(state: &WindowState, x: i32, y: i32, width: i32) -> i32 {
    if !state.custom_titlebar || y < 0 || y >= state.titlebar_height {
        return -1;
    }
    let close_left = width - TITLEBAR_BUTTON_WIDTH;
    if x >= close_left {
        return 2;
    }
    if state.resizable {
        let maximize_left = close_left - TITLEBAR_BUTTON_WIDTH;
        if x >= maximize_left {
            return 1;
        }
        let minimize_left = maximize_left - TITLEBAR_BUTTON_WIDTH;
        if x >= minimize_left {
            return 0;
        }
    } else {
        let minimize_left = close_left - TITLEBAR_BUTTON_WIDTH;
        if x >= minimize_left {
            return 0;
        }
    }
    -1
}

fn paint_titlebar(dc: HDC, hwnd: Handle, rect: &RECT, state: &WindowState, title: &str) {
    let width = rect.right - rect.left;
    let height = state.titlebar_height;
    let theme = state.theme;
    let title = title.to_string();
    fill_rect_raw(dc, 0, 0, width, height, theme.surface);
    let title_color = if state.active {
        theme.foreground
    } else {
        theme.muted
    };
    let mut text_rect = RECT {
        left: 15,
        top: 0,
        right: (width - TITLEBAR_BUTTON_WIDTH * 3 - 12).max(40),
        bottom: height,
    };
    draw_text_raw(
        dc,
        &title,
        &mut text_rect,
        title_color,
        state.titlebar_font,
        DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
    );
    line_raw(dc, 0, height - 1, width, height - 1, theme.border, 1);
    // Draw from right to left: close, maximize, minimize. This matches
    // titlebar_hit, so the glyph under the pointer triggers its own action.
    let order = [2, 1, 0];
    let mut slot = 0;
    let mut index = 0;
    while index < 3 {
        let button = order[index];
        index += 1;
        if button == 1 && !state.resizable {
            continue;
        }
        let left = width - TITLEBAR_BUTTON_WIDTH * (slot + 1);
        slot += 1;
        if left < 0 {
            break;
        }
        let is_hot = state.hot == button;
        let is_pressed = state.pressed == button;
        if is_hot || is_pressed {
            let fill = if button == 2 {
                if is_pressed {
                    darken(theme.danger, 14)
                } else {
                    theme.danger
                }
            } else if is_pressed {
                blend_color(theme.background, theme.foreground, 35)
            } else {
                blend_color(theme.background, theme.foreground, 18)
            };
            fill_round_rect_raw(
                dc,
                left + 5,
                5,
                TITLEBAR_BUTTON_WIDTH - 10,
                height - 10,
                7,
                fill,
                fill,
                0,
            );
        }
        let glyph = if button == 2 && is_hot {
            theme.danger_text
        } else {
            title_color
        };
        let cx = left + TITLEBAR_BUTTON_WIDTH / 2;
        let cy = height / 2;
        match button {
            0 => {
                line_raw(dc, cx - 5, cy + 4, cx + 5, cy + 4, glyph, 1);
            }
            1 => {
                if unsafe { IsZoomed(hwnd) } != 0 {
                    stroke_round_rect_raw(dc, cx - 6, cy - 4, 9, 8, 0, glyph, 1);
                    stroke_round_rect_raw(dc, cx - 3, cy - 6, 9, 8, 0, glyph, 1);
                } else {
                    stroke_round_rect_raw(dc, cx - 5, cy - 5, 11, 11, 0, glyph, 1);
                }
            }
            _ => {
                line_raw(dc, cx - 5, cy - 5, cx + 5, cy + 5, glyph, 1);
                line_raw(dc, cx + 5, cy - 5, cx - 5, cy + 5, glyph, 1);
            }
        }
    }
}

fn titlebar_action(hwnd: Handle, button: i32) {
    match button {
        0 => unsafe {
            ShowWindow(hwnd, SW_MINIMIZE);
        },
        1 => unsafe {
            if IsZoomed(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            } else {
                ShowWindow(hwnd, SW_MAXIMIZE);
            }
        },
        2 => unsafe {
            DestroyWindow(hwnd);
        },
        _ => {}
    }
}

fn color_control(dc: HDC, control: Handle) -> LRESULT {
    let state = control_state(control);
    let kind = state
        .as_ref()
        .map(|value| value.kind)
        .unwrap_or(ControlKind::Label);
    let parent = state
        .as_ref()
        .map(|value| value.parent)
        .unwrap_or_else(|| parent_of(control));
    let theme = theme_for(parent);
    let enabled = unsafe { IsWindowEnabled(control) != 0 };
    let foreground = state
        .as_ref()
        .and_then(|value| value.overrides.foreground)
        .unwrap_or(if enabled {
            theme.foreground
        } else {
            theme.muted
        });
    let background = state
        .as_ref()
        .and_then(|value| value.overrides.background)
        .unwrap_or(if kind.editable() {
            theme.surface
        } else {
            container_background(parent)
        });
    unsafe {
        SetTextColor(dc, rgb_ref(foreground));
        SetBkColor(dc, rgb_ref(background));
        SetBkMode(
            dc,
            if kind == ControlKind::Label {
                TRANSPARENT
            } else {
                OPAQUE
            },
        );
    }
    brush_for(background)
}
// ---------------------------------------------------------------------------
// Public toolkit API
//
// This section restores the small, stable surface that the GOON builtins use
// on top of the internal theme/widget/canvas machinery above.
// ---------------------------------------------------------------------------

fn ensure_classes() -> Result<(), String> {
    if CLASS_READY.with(|ready| ready.get()) {
        return Ok(());
    }
    let instance = unsafe { GetModuleHandleW(null()) };
    let cursor = unsafe { LoadCursorW(0, IDC_ARROW as *const u16) };
    let definitions: [(
        &str,
        unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
        u32,
    ); 3] = [
        (WINDOW_CLASS, window_proc, 0),
        (WIDGET_CLASS, widget_proc, CS_DBLCLKS),
        (CANVAS_CLASS, canvas_proc, CS_DBLCLKS),
    ];
    for (name, procedure, extra_style) in definitions {
        let class_name = to_wide(name);
        let class = WNDCLASSEXW {
            cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW | extra_style,
            lpfn_wnd_proc: Some(procedure),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: instance,
            h_icon: 0,
            h_cursor: cursor,
            hbr_background: 0,
            lpsz_menu_name: null(),
            lpsz_class_name: class_name.as_ptr(),
            h_icon_sm: 0,
        };
        if unsafe { RegisterClassExW(&class) } == 0 {
            return Err(last_error(&format!("register class '{}'", name)));
        }
    }
    CLASS_READY.with(|ready| ready.set(true));
    Ok(())
}

fn ensure_com() {
    COM_READY.with(|ready| {
        if !ready.get() {
            unsafe {
                CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED);
            }
            ready.set(true);
        }
    });
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_PAINT => {
            let state = window_state(hwnd);
            let background = state
                .as_ref()
                .map(|value| value.theme.background)
                .unwrap_or(0xFFFFFF);
            paint_buffered(hwnd, background, |dc, rect| {
                if let Some(state) = &state {
                    if state.custom_titlebar {
                        let title = get_text(hwnd).unwrap_or_default();
                        paint_titlebar(dc, hwnd, rect, state, &title);
                    }
                }
            });
            0
        }
        WM_ERASEBKGND => 1,
        WM_NCPAINT => {
            let frameless = WINDOWS.with(|windows| {
                windows
                    .borrow()
                    .get(&hwnd)
                    .map(|state| state.frameless)
                    .unwrap_or(false)
            });
            if frameless {
                0
            } else {
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
        }
        WM_NCCALCSIZE => {
            let frameless = WINDOWS.with(|windows| {
                windows
                    .borrow()
                    .get(&hwnd)
                    .map(|state| state.frameless)
                    .unwrap_or(false)
            });
            if frameless && wparam != 0 {
                // Keep a maximized frameless window inside the monitor work
                // area instead of letting it overflow by the frame thickness.
                if IsZoomed(hwnd) != 0 {
                    let params = lparam as *mut NCCALCSIZE_PARAMS;
                    if !params.is_null() {
                        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                        let mut info = MONITORINFO {
                            cb_size: std::mem::size_of::<MONITORINFO>() as u32,
                            ..MONITORINFO::default()
                        };
                        if GetMonitorInfoW(monitor, &mut info) != 0 {
                            (*params).rgrc[0] = info.rc_work;
                        }
                    }
                }
                0
            } else {
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
        }
        WM_GETMINMAXINFO => {
            if let Some(state) = window_state(hwnd) {
                let info = lparam as *mut MINMAXINFO;
                if !info.is_null() {
                    let scale = dpi() as f64 / 96.0;
                    (*info).pt_min_track_size = POINT {
                        x: (state.min_width.max(1) as f64 * scale) as i32,
                        y: (state.min_height.max(1) as f64 * scale) as i32,
                    };
                }
            }
            0
        }
        WM_NCHITTEST => {
            let Some(state) = window_state(hwnd) else {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            };
            if !state.custom_titlebar {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            }
            let (screen_x, screen_y) = lparam_point(lparam);
            let mut window_rect = RECT::default();
            if GetWindowRect(hwnd, &mut window_rect) == 0 {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            }
            let width = window_rect.right - window_rect.left;
            let height = window_rect.bottom - window_rect.top;
            let x = screen_x - window_rect.left;
            let y = screen_y - window_rect.top;
            if state.resizable && IsZoomed(hwnd) == 0 {
                let border = (6 * dpi() / 96).max(4);
                let left = x < border;
                let right = x >= width - border;
                let top = y < border;
                let bottom = y >= height - border;
                match (left, right, top, bottom) {
                    (true, _, true, _) => return HTTOPLEFT as LRESULT,
                    (_, true, true, _) => return HTTOPRIGHT as LRESULT,
                    (true, _, _, true) => return HTBOTTOMLEFT as LRESULT,
                    (_, true, _, true) => return HTBOTTOMRIGHT as LRESULT,
                    (true, _, _, _) => return HTLEFT as LRESULT,
                    (_, true, _, _) => return HTRIGHT as LRESULT,
                    (_, _, true, _) => return HTTOP as LRESULT,
                    (_, _, _, true) => return HTBOTTOM as LRESULT,
                    _ => {}
                }
            }
            if y < state.titlebar_height {
                if titlebar_hit(&state, x, y, width) >= 0 {
                    return HTCLIENT as LRESULT;
                }
                return HTCAPTION as LRESULT;
            }
            HTCLIENT as LRESULT
        }
        WM_ACTIVATE => {
            let active = loword(wparam) != WA_INACTIVE as i32;
            WINDOWS.with(|windows| {
                if let Some(state) = windows.borrow_mut().get_mut(&hwnd) {
                    state.active = active;
                }
            });
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_SIZE => {
            let width = loword(lparam as usize);
            let height = hiword(lparam as usize);
            let mut event = UiEvent::new(UiEventKind::Resize, hwnd);
            event.width = width;
            event.height = height;
            push_event(hwnd, event);
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_MOUSEMOVE => {
            let Some(state) = window_state(hwnd) else {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            };
            if state.custom_titlebar {
                let (x, y) = lparam_point(lparam);
                let mut window_rect = RECT::default();
                GetWindowRect(hwnd, &mut window_rect);
                let width = window_rect.right - window_rect.left;
                let hot = titlebar_hit(&state, x, y, width);
                let changed = WINDOWS.with(|windows| {
                    if let Some(state) = windows.borrow_mut().get_mut(&hwnd) {
                        let previous = state.hot;
                        state.hot = hot;
                        previous != hot
                    } else {
                        false
                    }
                });
                let should_track = WINDOWS.with(|windows| {
                    windows
                        .borrow()
                        .get(&hwnd)
                        .map(|state| !state.tracking_leave)
                        .unwrap_or(false)
                });
                if should_track {
                    let mut track = TRACKMOUSEEVENT {
                        cb_size: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        flags: TME_LEAVE,
                        hwnd_track: hwnd,
                        hover_time: 0,
                    };
                    if TrackMouseEvent(&mut track) != 0 {
                        WINDOWS.with(|windows| {
                            if let Some(state) = windows.borrow_mut().get_mut(&hwnd) {
                                state.tracking_leave = true;
                            }
                        });
                    }
                }
                if changed {
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_MOUSELEAVE => {
            WINDOWS.with(|windows| {
                if let Some(state) = windows.borrow_mut().get_mut(&hwnd) {
                    state.hot = -1;
                    state.pressed = -1;
                    state.tracking_leave = false;
                }
            });
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_LBUTTONDOWN => {
            let Some(state) = window_state(hwnd) else {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            };
            if state.custom_titlebar {
                let (x, y) = lparam_point(lparam);
                let mut window_rect = RECT::default();
                GetWindowRect(hwnd, &mut window_rect);
                let width = window_rect.right - window_rect.left;
                let hit = titlebar_hit(&state, x, y, width);
                if hit >= 0 {
                    WINDOWS.with(|windows| {
                        if let Some(state) = windows.borrow_mut().get_mut(&hwnd) {
                            state.pressed = hit;
                        }
                    });
                    SetCapture(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_LBUTTONUP => {
            let pressed = WINDOWS.with(|windows| {
                windows
                    .borrow_mut()
                    .get_mut(&hwnd)
                    .map(|state| {
                        let pressed = state.pressed;
                        state.pressed = -1;
                        pressed
                    })
                    .unwrap_or(-1)
            });
            if pressed >= 0 {
                ReleaseCapture();
                titlebar_action(hwnd, pressed);
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
            0
        }
        WM_LBUTTONDBLCLK => {
            let Some(state) = window_state(hwnd) else {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            };
            if state.custom_titlebar && state.resizable {
                let (x, y) = lparam_point(lparam);
                let mut window_rect = RECT::default();
                GetWindowRect(hwnd, &mut window_rect);
                let width = window_rect.right - window_rect.left;
                if y < state.titlebar_height
                    && x >= 0
                    && x < width
                    && titlebar_hit(&state, x, y, width) < 0
                {
                    titlebar_action(hwnd, 1);
                    return 0;
                }
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_TIMER => {
            // CEF needs cef_do_message_loop_work() several times per second;
            // this timer wakes the loop while it is running. It is not a
            // user-visible timer event.
            if loword(wparam) == CEF_PUMP_TIMER as i32 {
                crate::webview::pump();
                return 0;
            }
            let mut event = UiEvent::new(UiEventKind::Timer, hwnd);
            event.key = loword(wparam);
            push_event(hwnd, event);
            0
        }
        WM_KEYDOWN => {
            let mut event = UiEvent::new(UiEventKind::Key, hwnd);
            event.key = loword(wparam);
            event.shift = (GetKeyState(VK_SHIFT) as u16 & 0x8000) != 0;
            event.ctrl = (GetKeyState(VK_CONTROL) as u16 & 0x8000) != 0;
            event.alt = (GetKeyState(VK_MENU) as u16 & 0x8000) != 0;
            push_event(hwnd, event);
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN => {
            color_control(wparam as HDC, lparam as Handle)
        }
        WM_COMMAND => {
            if hiword(wparam) == 0 && lparam != 0 {
                trigger_widget(lparam as Handle, 0, 0);
            }
            0
        }
        WM_SETFOCUS | WM_KILLFOCUS | WM_ENABLE | WM_SETTEXT | WM_SETFONT => {
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            crate::webview::cleanup_window(hwnd);
            WINDOWS.with(|windows| {
                windows.borrow_mut().remove(&hwnd);
            });
            let empty = WINDOWS.with(|windows| windows.borrow().is_empty());
            if empty {
                PostQuitMessage(0);
            }
            0
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

/// Create a native top-level window and return its handle.
pub fn create_window(title: &str, width: i32, height: i32) -> Result<Handle, String> {
    create_window_styled(title, width, height, &WindowOptions::light())
}

/// Create a native top-level window with explicit theme and chrome options.
pub fn create_window_styled(
    title: &str,
    width: i32,
    height: i32,
    options: &WindowOptions,
) -> Result<Handle, String> {
    ensure_classes()?;
    enable_dpi_awareness();

    let class_name = to_wide(WINDOW_CLASS);
    let title = to_wide(title);
    let instance = unsafe { GetModuleHandleW(null()) };
    let style = if options.frameless {
        WS_POPUP | WS_THICKFRAME | WS_CLIPCHILDREN | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU
    } else {
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN
    };
    let mut outer = RECT {
        left: 0,
        top: 0,
        right: width.max(1),
        bottom: height.max(1),
    };
    unsafe {
        AdjustWindowRectEx(&mut outer, style, 0, 0);
    }
    let outer_width = outer.right - outer.left;
    let outer_height = outer.bottom - outer.top;
    let (x, y) = if options.center {
        let screen_width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let screen_height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        (
            ((screen_width - outer_width) / 2).max(0),
            ((screen_height - outer_height) / 2).max(0),
        )
    } else {
        (CW_USEDEFAULT, CW_USEDEFAULT)
    };
    let ex_style = if options.frameless {
        WS_EX_APPWINDOW
    } else {
        0
    };
    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            class_name.as_ptr(),
            title.as_ptr(),
            style,
            x,
            y,
            outer_width,
            outer_height,
            0,
            0,
            instance,
            null_mut(),
        )
    };
    if hwnd == 0 {
        return Err(last_error("create window"));
    }

    let font = font_for(&options.font_name, options.font_size, false, false);
    let titlebar_font = font_for(&options.font_name, options.font_size + 1, true, false);
    let custom_titlebar = options.frameless && options.titlebar;
    let titlebar_height = if custom_titlebar {
        options.titlebar_height.max(24)
    } else {
        0
    };
    let state = WindowState {
        events: VecDeque::new(),
        theme: options.theme(),
        frameless: options.frameless,
        custom_titlebar,
        titlebar_height,
        resizable: options.resizable,
        min_width: options.min_width,
        min_height: options.min_height,
        hot: -1,
        pressed: -1,
        tracking_leave: false,
        active: true,
        font,
        titlebar_font,
        font_name: options.font_name.clone(),
        font_size: options.font_size,
        controls: Vec::new(),
    };
    WINDOWS.with(|windows| {
        windows.borrow_mut().insert(hwnd, state);
    });
    apply_dwm_style(hwnd, options);
    unsafe {
        ShowWindow(hwnd, SW_SHOWNORMAL);
        UpdateWindow(hwnd);
    }
    Ok(hwnd)
}

fn add_control(
    kind: ControlKind,
    parent: Handle,
    text: &str,
    checked: bool,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<Handle, String> {
    if !is_window(parent) {
        return Err("the parent window handle is not valid".to_string());
    }
    ensure_classes()?;

    let (class, mut style) = match kind {
        ControlKind::Label => (
            "STATIC",
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | SS_NOPREFIX,
        ),
        ControlKind::Input => (
            "EDIT",
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | ES_AUTOHSCROLL,
        ),
        ControlKind::Log => (
            "EDIT",
            WS_CHILD
                | WS_VISIBLE
                | WS_CLIPSIBLINGS
                | ES_MULTILINE
                | ES_AUTOVSCROLL
                | ES_READONLY
                | WS_VSCROLL,
        ),
        ControlKind::Canvas => (CANVAS_CLASS, WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS),
        ControlKind::Panel => (
            WIDGET_CLASS,
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
        ),
        _ => (WIDGET_CLASS, WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS),
    };
    if matches!(
        kind,
        ControlKind::Button
            | ControlKind::Checkbox
            | ControlKind::Canvas
            | ControlKind::Input
            | ControlKind::Log
    ) {
        style |= WS_TABSTOP;
    }

    let class_name = to_wide(class);
    let text = to_wide(text);
    let instance = unsafe { GetModuleHandleW(null()) };
    let y = y + content_offset(parent);
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            text.as_ptr(),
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
    if hwnd == 0 {
        return Err(last_error("create control"));
    }

    // Keep creation order as stacking order: a panel created first must stay
    // behind the widgets placed on top of it.
    unsafe {
        SetWindowPos(
            hwnd,
            0,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }

    let font = window_font(parent);
    let dark = window_state(parent)
        .map(|state| state.theme.dark)
        .unwrap_or(false);
    unsafe {
        SendMessageW(hwnd, WM_SETFONT, font as WPARAM, 1);
    }
    if matches!(kind, ControlKind::Input | ControlKind::Log) {
        let margin: LPARAM = (8 | (8 << 16)) as LPARAM;
        unsafe {
            SendMessageW(hwnd, EM_SETMARGINS, EC_LEFTMARGIN | EC_RIGHTMARGIN, margin);
        }
    }
    apply_control_theme(hwnd, dark);

    CONTROLS.with(|controls| {
        controls.borrow_mut().insert(
            hwnd,
            ControlState {
                kind,
                parent,
                overrides: StyleOverrides::default(),
                checked,
                progress: 0,
                hover: false,
                pressed: false,
                font,
            },
        );
    });
    WINDOWS.with(|windows| {
        if let Some(window) = windows.borrow_mut().get_mut(&parent) {
            window.controls.push(hwnd);
        }
    });

    if kind == ControlKind::Canvas {
        let background = container_background(parent);
        let canvas = new_canvas_state(width.max(1), height.max(1), background);
        match canvas {
            Some(canvas) => {
                CANVASES.with(|canvases| {
                    canvases.borrow_mut().insert(hwnd, canvas);
                });
            }
            None => {
                unsafe {
                    DestroyWindow(hwnd);
                }
                return Err(last_error("create canvas buffer"));
            }
        }
    }

    unsafe {
        InvalidateRect(hwnd, null(), 0);
    }
    Ok(hwnd)
}

pub fn add_label(
    parent: Handle,
    text: &str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<Handle, String> {
    add_control(ControlKind::Label, parent, text, false, x, y, width, height)
}

pub fn add_input(
    parent: Handle,
    text: &str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<Handle, String> {
    add_control(ControlKind::Input, parent, text, false, x, y, width, height)
}

pub fn add_log(
    parent: Handle,
    text: &str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<Handle, String> {
    add_control(ControlKind::Log, parent, text, false, x, y, width, height)
}

pub fn add_checkbox(
    parent: Handle,
    text: &str,
    checked: bool,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<Handle, String> {
    add_control(
        ControlKind::Checkbox,
        parent,
        text,
        checked,
        x,
        y,
        width,
        height,
    )
}

pub fn add_button(
    parent: Handle,
    text: &str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<Handle, String> {
    add_control(
        ControlKind::Button,
        parent,
        text,
        false,
        x,
        y,
        width,
        height,
    )
}

pub fn add_progress(
    parent: Handle,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<Handle, String> {
    add_control(
        ControlKind::Progress,
        parent,
        "",
        false,
        x,
        y,
        width,
        height,
    )
}

pub fn add_panel(
    parent: Handle,
    text: &str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<Handle, String> {
    add_control(ControlKind::Panel, parent, text, false, x, y, width, height)
}

pub fn add_canvas(
    parent: Handle,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<Handle, String> {
    add_control(ControlKind::Canvas, parent, "", false, x, y, width, height)
}

// ---------------------------------------------------------------- webview --

pub fn webview(
    parent: Handle,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    background: u32,
) -> Result<Handle, String> {
    crate::webview::create(
        parent,
        x,
        y + content_offset(parent),
        width,
        height,
        background,
    )
}

pub fn webview_navigate(handle: Handle, target: &str) -> Result<(), String> {
    crate::webview::navigate(handle, target)
}

pub fn webview_html(handle: Handle, html: &str, base: Option<&str>) -> Result<(), String> {
    crate::webview::set_html(handle, html, base)
}

pub fn webview_eval(handle: Handle, script: &str) -> Option<String> {
    crate::webview::eval(handle, script)
}

pub fn webview_url(handle: Handle) -> Option<String> {
    crate::webview::url(handle)
}

pub fn webview_title(handle: Handle) -> Option<String> {
    crate::webview::title(handle)
}

pub fn webview_ready(handle: Handle) -> bool {
    crate::webview::ready(handle)
}

pub fn webview_reload(handle: Handle) -> Result<(), String> {
    crate::webview::reload(handle)
}

pub fn webview_back(handle: Handle) -> Result<(), String> {
    crate::webview::back(handle)
}

pub fn webview_forward(handle: Handle) -> Result<(), String> {
    crate::webview::forward(handle)
}

pub fn webview_stop(handle: Handle) -> Result<(), String> {
    crate::webview::stop(handle)
}

pub fn webview_focus(handle: Handle) {
    crate::webview::focus(handle)
}

pub fn webview_messages(handle: Handle) -> Option<Vec<String>> {
    crate::webview::messages(handle)
}

fn new_canvas_state(width: i32, height: i32, background: u32) -> Option<CanvasState> {
    let width = width.max(1);
    let height = height.max(1);
    let screen = unsafe { GetDC(0) };
    if screen == 0 {
        return None;
    }
    let dc = unsafe { CreateCompatibleDC(screen) };
    let bitmap = if dc != 0 {
        unsafe { CreateCompatibleBitmap(screen, width, height) }
    } else {
        0
    };
    unsafe {
        ReleaseDC(0, screen);
    }
    if dc == 0 || bitmap == 0 {
        if dc != 0 {
            unsafe {
                DeleteDC(dc);
            }
        }
        if bitmap != 0 {
            unsafe {
                DeleteObject(bitmap);
            }
        }
        return None;
    }
    let old_bitmap = unsafe { SelectObject(dc, bitmap) };
    fill_rect_raw(dc, 0, 0, width, height, background);
    Some(CanvasState {
        width,
        height,
        dc,
        bitmap,
        old_bitmap,
        background,
        needs_paint: true,
        paint_queued: false,
        dirty: false,
        cursor: 0,
    })
}

fn destroy_canvas_resources(state: &mut CanvasState) {
    unsafe {
        if state.dc != 0 {
            if state.old_bitmap != 0 {
                SelectObject(state.dc, state.old_bitmap);
            }
            if state.bitmap != 0 {
                DeleteObject(state.bitmap);
            }
            DeleteDC(state.dc);
        }
    }
    state.dc = 0;
    state.bitmap = 0;
    state.old_bitmap = 0;
}

fn resize_canvas(hwnd: Handle, width: i32, height: i32) {
    if width <= 0 || height <= 0 {
        return;
    }
    let current = CANVASES.with(|canvases| {
        canvases
            .borrow()
            .get(&hwnd)
            .map(|state| (state.background, state.cursor, state.width, state.height))
    });
    let Some((background, cursor, current_width, current_height)) = current else {
        return;
    };
    if current_width == width && current_height == height {
        return;
    }
    let Some(mut state) = new_canvas_state(width, height, background) else {
        return;
    };
    state.cursor = cursor;
    let mut pending = Some(state);
    CANVASES.with(|canvases| {
        let mut map = canvases.borrow_mut();
        if let Some(slot) = map.get_mut(&hwnd) {
            destroy_canvas_resources(slot);
            if let Some(state) = pending.take() {
                *slot = state;
            }
        }
    });
    if let Some(mut leftover) = pending {
        destroy_canvas_resources(&mut leftover);
    }
}

fn drop_canvas(hwnd: Handle) {
    CANVASES.with(|canvases| {
        if let Some(mut state) = canvases.borrow_mut().remove(&hwnd) {
            destroy_canvas_resources(&mut state);
        }
    });
}

fn canvas_dc(canvas: Handle) -> Result<HDC, String> {
    CANVASES
        .with(|canvases| {
            canvases
                .borrow()
                .get(&canvas)
                .map(|state| state.dc)
                .filter(|dc| *dc != 0)
        })
        .ok_or_else(|| "the handle is not a canvas".to_string())
}

fn mark_canvas_dirty(canvas: Handle) {
    CANVASES.with(|canvases| {
        if let Some(state) = canvases.borrow_mut().get_mut(&canvas) {
            state.dirty = true;
        }
    });
}

fn with_canvas<F>(canvas: Handle, draw: F) -> Result<(), String>
where
    F: FnOnce(HDC),
{
    let dc = canvas_dc(canvas)?;
    draw(dc);
    mark_canvas_dirty(canvas);
    Ok(())
}

fn flush_canvases() {
    CANVASES.with(|canvases| {
        for (hwnd, state) in canvases.borrow_mut().iter_mut() {
            if state.dirty {
                state.dirty = false;
                unsafe {
                    InvalidateRect(*hwnd, null(), 0);
                }
            }
        }
    });
}

pub fn canvas_clear(canvas: Handle, color: u32) -> Result<(), String> {
    let width = CANVASES
        .with(|canvases| canvases.borrow().get(&canvas).map(|state| state.width))
        .ok_or_else(|| "the handle is not a canvas".to_string())?;
    let height = CANVASES
        .with(|canvases| canvases.borrow().get(&canvas).map(|state| state.height))
        .ok_or_else(|| "the handle is not a canvas".to_string())?;
    with_canvas(canvas, |dc| {
        fill_rect_raw(dc, 0, 0, width, height, color);
    })
}

pub fn canvas_fill_rect(
    canvas: Handle,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    color: u32,
) -> Result<(), String> {
    with_canvas(canvas, |dc| {
        fill_rect_raw(dc, x, y, width, height, color);
    })
}

pub fn canvas_draw_rect(
    canvas: Handle,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    color: u32,
    line_width: i32,
) -> Result<(), String> {
    with_canvas(canvas, |dc| {
        stroke_round_rect_raw(dc, x, y, width, height, 0, color, line_width.max(1));
    })
}

pub fn canvas_fill_round_rect(
    canvas: Handle,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    radius: i32,
    color: u32,
) -> Result<(), String> {
    with_canvas(canvas, |dc| {
        fill_round_rect_raw(dc, x, y, width, height, radius, color, color, 0);
    })
}

pub fn canvas_draw_round_rect(
    canvas: Handle,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    radius: i32,
    color: u32,
    line_width: i32,
) -> Result<(), String> {
    with_canvas(canvas, |dc| {
        stroke_round_rect_raw(dc, x, y, width, height, radius, color, line_width.max(1));
    })
}

pub fn canvas_draw_line(
    canvas: Handle,
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
    color: u32,
    line_width: i32,
) -> Result<(), String> {
    with_canvas(canvas, |dc| {
        line_raw(dc, x1, y1, x2, y2, color, line_width.max(1));
    })
}

pub fn canvas_draw_circle(
    canvas: Handle,
    center_x: i32,
    center_y: i32,
    radius: i32,
    color: u32,
    line_width: i32,
) -> Result<(), String> {
    with_canvas(canvas, |dc| {
        ellipse_raw(
            dc,
            center_x - radius,
            center_y - radius,
            radius * 2,
            radius * 2,
            None,
            Some((color, line_width.max(1))),
        );
    })
}

pub fn canvas_fill_circle(
    canvas: Handle,
    center_x: i32,
    center_y: i32,
    radius: i32,
    color: u32,
) -> Result<(), String> {
    with_canvas(canvas, |dc| {
        ellipse_raw(
            dc,
            center_x - radius,
            center_y - radius,
            radius * 2,
            radius * 2,
            Some(color),
            None,
        );
    })
}

pub fn canvas_draw_ellipse(
    canvas: Handle,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    color: u32,
    line_width: i32,
) -> Result<(), String> {
    with_canvas(canvas, |dc| {
        ellipse_raw(
            dc,
            x,
            y,
            width,
            height,
            None,
            Some((color, line_width.max(1))),
        );
    })
}

pub fn canvas_fill_ellipse(
    canvas: Handle,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    color: u32,
) -> Result<(), String> {
    with_canvas(canvas, |dc| {
        ellipse_raw(dc, x, y, width, height, Some(color), None);
    })
}

pub fn canvas_draw_gradient(
    canvas: Handle,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    start: u32,
    end: u32,
    vertical: bool,
) -> Result<(), String> {
    if width <= 0 || height <= 0 {
        return Ok(());
    }
    let (start_r, start_g, start_b) = color_parts(start);
    let (end_r, end_g, end_b) = color_parts(end);
    let vertices = [
        TRIVERTEX {
            x,
            y,
            red: ((start_r as u16) << 8),
            green: ((start_g as u16) << 8),
            blue: ((start_b as u16) << 8),
            alpha: 0,
        },
        TRIVERTEX {
            x: x + width,
            y: y + height,
            red: ((end_r as u16) << 8),
            green: ((end_g as u16) << 8),
            blue: ((end_b as u16) << 8),
            alpha: 0,
        },
    ];
    let gradient_rect = GRADIENT_RECT {
        upper_left: 0,
        lower_right: 1,
    };
    let mode = if vertical { 1 } else { 0 };
    with_canvas(canvas, |dc| unsafe {
        GradientFill(dc, vertices.as_ptr(), 2, &gradient_rect, 1, mode);
    })
}

pub fn canvas_draw_image(
    canvas: Handle,
    path: &str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<(), String> {
    let dc = canvas_dc(canvas)?;
    // GDI+ handles every common format (PNG, JPEG, GIF, BMP, TIFF) and scales
    // with high-quality interpolation. The old LoadImageW path only reads BMP
    // and ICO, so it is kept as a fallback for those two.
    match crate::image::draw_file(dc, path, x, y, width, height) {
        Ok(()) => {
            mark_canvas_dirty(canvas);
            Ok(())
        }
        Err(image_error) => match draw_bitmap_file(dc, path, x, y, width, height) {
            Ok(()) => {
                mark_canvas_dirty(canvas);
                Ok(())
            }
            Err(_) => Err(image_error),
        },
    }
}

fn draw_bitmap_file(
    dc: HDC,
    path: &str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<(), String> {
    let path = to_wide(path);
    let bitmap = unsafe {
        LoadImageW(
            0,
            path.as_ptr(),
            IMAGE_BITMAP,
            0,
            0,
            LR_LOADFROMFILE | LR_CREATEDIBSECTION,
        )
    };
    if bitmap == 0 {
        return Err(last_error("load image"));
    }
    let mut info: BITMAP = unsafe { std::mem::zeroed() };
    let read = unsafe {
        GetObjectW(
            bitmap,
            std::mem::size_of::<BITMAP>() as i32,
            &mut info as *mut BITMAP as *mut c_void,
        )
    };
    if read == 0 {
        unsafe {
            DeleteObject(bitmap);
        }
        return Err(last_error("read image"));
    }
    let source_width = info.bm_width;
    let source_height = info.bm_height;
    if source_width <= 0 || source_height <= 0 {
        unsafe {
            DeleteObject(bitmap);
        }
        return Err("the image has no pixels".to_string());
    }
    let width = if width > 0 { width } else { source_width };
    let height = if height > 0 { height } else { source_height };
    let memory = unsafe { CreateCompatibleDC(dc) };
    if memory == 0 {
        unsafe {
            DeleteObject(bitmap);
        }
        return Err(last_error("create image buffer"));
    }
    unsafe {
        let old = SelectObject(memory, bitmap);
        SetStretchBltMode(dc, HALFTONE);
        StretchBlt(
            dc,
            x,
            y,
            width,
            height,
            memory,
            0,
            0,
            source_width,
            source_height,
            SRCCOPY,
        );
        SelectObject(memory, old);
        DeleteDC(memory);
        DeleteObject(bitmap);
    }
    Ok(())
}

pub fn canvas_draw_text(
    canvas: Handle,
    text: &str,
    x: i32,
    y: i32,
    color: u32,
    style: &TextStyle,
) -> Result<(i32, i32), String> {
    let dc = canvas_dc(canvas)?;
    let font = font_for(&style.font, style.size, style.bold, style.italic);
    let (measured_width, measured_height) =
        measure_text_raw(dc, text, font, style.width, style.wrap);
    let width = style.width.unwrap_or(measured_width.max(1));
    let height = style.height.unwrap_or(measured_height.max(1));
    let mut rect = RECT {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    };
    let mut flags = text_flags(style.align);
    if style.wrap {
        flags |= DT_WORDBREAK;
    } else {
        flags |= DT_SINGLELINE;
    }
    flags |= match style.valign {
        TextVAlign::Top => DT_TOP,
        TextVAlign::Center => DT_VCENTER,
        TextVAlign::Bottom => DT_BOTTOM,
    };
    draw_text_raw(dc, text, &mut rect, color, font, flags);
    mark_canvas_dirty(canvas);
    Ok((width, height))
}

pub fn text_size(text: &str, style: &TextStyle) -> (i32, i32) {
    let dc = unsafe { GetDC(0) };
    if dc == 0 {
        return (0, 0);
    }
    let font = font_for(&style.font, style.size, style.bold, style.italic);
    let result = measure_text_raw(dc, text, font, style.width, style.wrap);
    unsafe {
        ReleaseDC(0, dc);
    }
    result
}

pub fn set_style(handle: Handle, overrides: StyleOverrides) {
    let is_control = CONTROLS.with(|controls| controls.borrow().contains_key(&handle));
    if is_control {
        CONTROLS.with(|controls| {
            if let Some(state) = controls.borrow_mut().get_mut(&handle) {
                if let Some(value) = overrides.background {
                    state.overrides.background = Some(value);
                }
                if let Some(value) = overrides.foreground {
                    state.overrides.foreground = Some(value);
                }
                if let Some(value) = overrides.accent {
                    state.overrides.accent = Some(value);
                }
                if let Some(value) = overrides.border {
                    state.overrides.border = Some(value);
                }
                if let Some(value) = overrides.radius {
                    state.overrides.radius = Some(value);
                }
                if let Some(value) = overrides.border_width {
                    state.overrides.border_width = Some(value);
                }
                if let Some(value) = overrides.variant {
                    state.overrides.variant = Some(value);
                }
                if let Some(value) = overrides.align {
                    state.overrides.align = Some(value);
                }
                if let Some(value) = overrides.cursor {
                    state.overrides.cursor = Some(value);
                }
            }
        });
        unsafe {
            InvalidateRect(handle, null(), 0);
        }
        return;
    }

    let children = WINDOWS.with(|windows| {
        if let Some(state) = windows.borrow_mut().get_mut(&handle) {
            if let Some(value) = overrides.background {
                state.theme.background = value;
            }
            if let Some(value) = overrides.foreground {
                state.theme.foreground = value;
            }
            if let Some(value) = overrides.accent {
                state.theme.accent = value;
            }
            if let Some(value) = overrides.border {
                state.theme.border = value;
            }
            state.controls.clone()
        } else {
            Vec::new()
        }
    });
    if let Some(value) = overrides.border {
        let border = rgb_ref(value);
        unsafe {
            DwmSetWindowAttribute(
                handle,
                DWMWA_BORDER_COLOR,
                &border as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );
        }
    }
    unsafe {
        InvalidateRect(handle, null(), 0);
    }
    for child in children {
        unsafe {
            InvalidateRect(child, null(), 0);
        }
    }
}

pub fn apply_theme(handle: Handle, options: &WindowOptions) {
    let font = font_for(&options.font_name, options.font_size, false, false);
    let titlebar_font = font_for(&options.font_name, options.font_size + 1, true, false);
    let children = WINDOWS.with(|windows| {
        if let Some(state) = windows.borrow_mut().get_mut(&handle) {
            state.theme = options.theme();
            state.font = font;
            state.titlebar_font = titlebar_font;
            state.font_name = options.font_name.clone();
            state.font_size = options.font_size;
            state.min_width = options.min_width;
            state.min_height = options.min_height;
            state.controls.clone()
        } else {
            Vec::new()
        }
    });
    apply_dwm_style(handle, options);
    CONTROLS.with(|controls| {
        let mut controls = controls.borrow_mut();
        for child in &children {
            if let Some(state) = controls.get_mut(child) {
                state.font = font;
            }
        }
    });
    unsafe {
        InvalidateRect(handle, null(), 0);
    }
    for child in children {
        unsafe {
            SendMessageW(child, WM_SETFONT, font as WPARAM, 1);
            InvalidateRect(child, null(), 0);
        }
    }
}

pub fn set_font(handle: Handle, face: &str, size: i32, bold: bool, italic: bool) {
    let font = font_for(face, size, bold, italic);
    let is_control = CONTROLS.with(|controls| controls.borrow().contains_key(&handle));
    if is_control {
        CONTROLS.with(|controls| {
            if let Some(state) = controls.borrow_mut().get_mut(&handle) {
                state.font = font;
            }
        });
        unsafe {
            SendMessageW(handle, WM_SETFONT, font as WPARAM, 1);
            InvalidateRect(handle, null(), 0);
        }
        return;
    }
    let titlebar_font = font_for(face, size + 1, true, italic);
    let children = WINDOWS.with(|windows| {
        if let Some(state) = windows.borrow_mut().get_mut(&handle) {
            state.font = font;
            state.titlebar_font = titlebar_font;
            state.font_name = face.to_string();
            state.font_size = size;
            state.controls.clone()
        } else {
            Vec::new()
        }
    });
    CONTROLS.with(|controls| {
        let mut controls = controls.borrow_mut();
        for child in &children {
            if let Some(state) = controls.get_mut(child) {
                state.font = font;
            }
        }
    });
    for child in children {
        unsafe {
            SendMessageW(child, WM_SETFONT, font as WPARAM, 1);
            InvalidateRect(child, null(), 0);
        }
    }
    unsafe {
        InvalidateRect(handle, null(), 0);
    }
}

pub fn move_widget(handle: Handle, x: i32, y: i32, width: i32, height: i32) {
    let is_control = CONTROLS.with(|controls| controls.borrow().contains_key(&handle))
        || crate::webview::is_webview(handle);
    let offset = if is_control {
        content_offset(parent_of(handle))
    } else {
        0
    };
    unsafe {
        SetWindowPos(
            handle,
            0,
            x,
            y + offset,
            width.max(1),
            height.max(1),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

pub fn set_visible(handle: Handle, visible: bool) {
    unsafe {
        ShowWindow(handle, if visible { SW_SHOW } else { SW_HIDE });
    }
}

/// Resolve a cursor name to a Win32 cursor handle.
pub fn cursor_value(name: &str) -> Option<isize> {
    cursor_for_name(name)
}

pub fn set_cursor(handle: Handle, name: &str) {
    let Some(cursor) = cursor_for_name(name) else {
        return;
    };
    if CONTROLS.with(|controls| {
        if let Some(state) = controls.borrow_mut().get_mut(&handle) {
            state.overrides.cursor = Some(cursor);
            true
        } else {
            false
        }
    }) {
        return;
    }
    CANVASES.with(|canvases| {
        if let Some(state) = canvases.borrow_mut().get_mut(&handle) {
            state.cursor = cursor;
        }
    });
}

pub fn invalidate(handle: Handle) {
    CANVASES.with(|canvases| {
        if let Some(state) = canvases.borrow_mut().get_mut(&handle) {
            state.needs_paint = true;
            state.paint_queued = false;
        }
    });
    unsafe {
        InvalidateRect(handle, null(), 0);
    }
}

pub fn set_timer(handle: Handle, id: usize, milliseconds: u32) -> bool {
    if !is_window(handle) {
        return false;
    }
    unsafe { SetTimer(handle, id, milliseconds, None) != 0 }
}

pub fn stop_timer(handle: Handle, id: usize) {
    if is_window(handle) {
        unsafe {
            KillTimer(handle, id);
        }
    }
}

pub fn minimize_window(handle: Handle) {
    unsafe {
        ShowWindow(handle, SW_MINIMIZE);
    }
}

pub fn maximize_window(handle: Handle) {
    unsafe {
        ShowWindow(handle, SW_MAXIMIZE);
    }
}

pub fn restore_window(handle: Handle) {
    unsafe {
        ShowWindow(handle, SW_RESTORE);
    }
}

pub fn content_size(handle: Handle) -> (i32, i32) {
    let mut rect = RECT::default();
    if unsafe { GetClientRect(handle, &mut rect) } == 0 {
        return (0, 0);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

pub fn screen_size() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

pub fn dpi_value() -> i32 {
    dpi()
}

/// Read the text of a control.
pub fn get_text(handle: Handle) -> Result<String, String> {
    if !is_window(handle) {
        return Err("the control handle is not valid".to_string());
    }
    let length = unsafe { GetWindowTextLengthW(handle) }.max(0) as usize;
    let mut buffer = vec![0u16; length + 1];
    let read = unsafe { GetWindowTextW(handle, buffer.as_mut_ptr(), buffer.len() as i32) };
    if read <= 0 {
        return Ok(String::new());
    }
    Ok(String::from_utf16_lossy(&buffer[..read as usize]))
}

pub fn set_text(handle: Handle, text: &str) -> Result<(), String> {
    if !is_window(handle) {
        return Err("the control handle is not valid".to_string());
    }
    let text = to_wide(text);
    unsafe {
        SetWindowTextW(handle, text.as_ptr());
        InvalidateRect(handle, null(), 0);
    }
    Ok(())
}

pub fn set_checked(handle: Handle, checked: bool) {
    CONTROLS.with(|controls| {
        if let Some(state) = controls.borrow_mut().get_mut(&handle) {
            state.checked = checked;
        }
    });
    unsafe {
        InvalidateRect(handle, null(), 0);
    }
}

pub fn is_checked(handle: Handle) -> bool {
    CONTROLS.with(|controls| {
        controls
            .borrow()
            .get(&handle)
            .map(|state| state.checked)
            .unwrap_or(false)
    })
}

pub fn set_progress(handle: Handle, value: i64) {
    CONTROLS.with(|controls| {
        if let Some(state) = controls.borrow_mut().get_mut(&handle) {
            state.progress = value.clamp(0, 100);
        }
    });
    unsafe {
        InvalidateRect(handle, null(), 0);
    }
}

pub fn set_enabled(handle: Handle, enabled: bool) {
    unsafe {
        EnableWindow(handle, i32::from(enabled));
        InvalidateRect(handle, null(), 0);
    }
}

pub fn set_focus(handle: Handle) {
    unsafe {
        SetFocus(handle);
    }
}

pub fn click(handle: Handle) {
    let (width, height) = content_size(handle);
    trigger_widget(handle, width / 2, height / 2);
}

pub fn close_window(handle: Handle) {
    if crate::webview::is_webview(handle) {
        crate::webview::close(handle);
        return;
    }
    if is_window(handle) {
        unsafe {
            DestroyWindow(handle);
        }
    }
}

pub fn is_window(handle: Handle) -> bool {
    handle != 0 && unsafe { IsWindow(handle) != 0 }
}

pub fn message(title: &str, text: &str, error: bool) -> Result<(), String> {
    let title = to_wide(title);
    let text = to_wide(text);
    let icon = if error {
        MB_ICONERROR
    } else {
        MB_ICONINFORMATION
    };
    unsafe {
        MessageBoxW(0, text.as_ptr(), title.as_ptr(), MB_OK | icon);
    }
    Ok(())
}

pub fn ask(title: &str, text: &str) -> Result<bool, String> {
    let title = to_wide(title);
    let text = to_wide(text);
    let answer =
        unsafe { MessageBoxW(0, text.as_ptr(), title.as_ptr(), MB_YESNO | MB_ICONQUESTION) };
    Ok(answer == IDYES)
}

pub fn choose_folder(owner: Handle, title: &str) -> Option<String> {
    ensure_com();
    let title = to_wide(title);
    let mut info = BROWSEINFOW {
        hwnd_owner: owner,
        pidl_root: null_mut(),
        psz_display_name: null_mut(),
        lpsz_title: title.as_ptr(),
        ul_flags: BIF_RETURNONLYFSDIRS | BIF_EDITBOX | BIF_NEWDIALOGSTYLE,
        lpfn: None,
        l_param: 0,
        i_image: 0,
    };
    let pidl = unsafe { SHBrowseForFolderW(&mut info) };
    if pidl.is_null() {
        return None;
    }
    let mut buffer = vec![0u16; 260];
    let ok = unsafe { SHGetPathFromIDListW(pidl, buffer.as_mut_ptr()) };
    unsafe {
        CoTaskMemFree(pidl);
    }
    if ok == 0 {
        return None;
    }
    Some(from_wide(&buffer))
}

fn file_dialog(
    owner: Handle,
    title: &str,
    filter: &str,
    save: bool,
    default_name: &str,
) -> Option<String> {
    ensure_com();
    let title = to_wide(title);
    let mut buffer = vec![0u16; 1024];
    if !default_name.is_empty() {
        let name = to_wide(default_name);
        let length = name.len().min(buffer.len());
        buffer[..length].copy_from_slice(&name[..length]);
    }
    let filter_source = if filter.trim().is_empty() {
        "All files (*.*)|*.*"
    } else {
        filter
    };
    let mut filter_wide = Vec::new();
    for part in filter_source.split('|') {
        filter_wide.extend(part.encode_utf16());
        filter_wide.push(0);
    }
    filter_wide.push(0);

    let flags = OFN_EXPLORER
        | OFN_NOCHANGEDIR
        | OFN_PATHMUSTEXIST
        | OFN_HIDEREADONLY
        | if save {
            OFN_OVERWRITEPROMPT
        } else {
            OFN_FILEMUSTEXIST
        };
    let mut info = OPENFILENAMEW {
        l_struct_size: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwnd_owner: owner,
        h_instance: 0,
        lpstr_filter: filter_wide.as_ptr(),
        lpstr_custom_filter: null_mut(),
        n_max_cust_filter: 0,
        n_filter_index: 0,
        lpstr_file: buffer.as_mut_ptr(),
        n_max_file: buffer.len() as u32,
        lpstr_file_title: null_mut(),
        n_max_file_title: 0,
        lpstr_initial_dir: null(),
        lpstr_title: title.as_ptr(),
        flags,
        n_file_offset: 0,
        n_file_extension: 0,
        lpstr_def_ext: null(),
        l_cust_data: 0,
        lpfn_hook: None,
        lp_template_name: null(),
        pv_reserved: null_mut(),
        dw_reserved: 0,
        flags_ex: 0,
    };
    let accepted = unsafe {
        if save {
            GetSaveFileNameW(&mut info)
        } else {
            GetOpenFileNameW(&mut info)
        }
    };
    if accepted == 0 {
        return None;
    }
    Some(from_wide(&buffer))
}

pub fn choose_file(owner: Handle, title: &str, filter: &str) -> Option<String> {
    file_dialog(owner, title, filter, false, "")
}

pub fn save_file(owner: Handle, title: &str, filter: &str, default_name: &str) -> Option<String> {
    file_dialog(owner, title, filter, true, default_name)
}

pub fn open_url(url: &str) -> Result<(), String> {
    let operation = to_wide("open");
    let url = to_wide(url);
    let result = unsafe {
        ShellExecuteW(
            0,
            operation.as_ptr(),
            url.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        return Err(last_error("open url"));
    }
    Ok(())
}

pub fn set_clipboard(text: &str) -> Result<(), String> {
    let text = to_wide(text);
    let bytes = text.len() * std::mem::size_of::<u16>();
    let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) };
    if memory == 0 {
        return Err(last_error("allocate clipboard buffer"));
    }
    let pointer = unsafe { GlobalLock(memory) } as *mut u16;
    if pointer.is_null() {
        unsafe {
            GlobalFree(memory);
        }
        return Err(last_error("lock clipboard buffer"));
    }
    unsafe {
        std::ptr::copy_nonoverlapping(text.as_ptr(), pointer, text.len());
        GlobalUnlock(memory);
    }
    if unsafe { OpenClipboard(0) } == 0 {
        unsafe {
            GlobalFree(memory);
        }
        return Err(last_error("open clipboard"));
    }
    unsafe {
        EmptyClipboard();
        if SetClipboardData(CF_UNICODETEXT, memory) == 0 {
            CloseClipboard();
            GlobalFree(memory);
            return Err(last_error("set clipboard data"));
        }
        CloseClipboard();
    }
    Ok(())
}

pub fn get_clipboard() -> Result<String, String> {
    if unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT) } == 0 {
        return Ok(String::new());
    }
    if unsafe { OpenClipboard(0) } == 0 {
        return Err(last_error("open clipboard"));
    }
    let memory = unsafe { GetClipboardData(CF_UNICODETEXT) };
    if memory == 0 {
        unsafe {
            CloseClipboard();
        }
        return Ok(String::new());
    }
    let size = unsafe { GlobalSize(memory) } / std::mem::size_of::<u16>();
    let pointer = unsafe { GlobalLock(memory) } as *const u16;
    if pointer.is_null() || size == 0 {
        unsafe {
            GlobalUnlock(memory);
            CloseClipboard();
        }
        return Ok(String::new());
    }
    let mut buffer = vec![0u16; size];
    unsafe {
        std::ptr::copy_nonoverlapping(pointer, buffer.as_mut_ptr(), size);
        GlobalUnlock(memory);
        CloseClipboard();
    }
    Ok(from_wide(&buffer))
}

/// Run the message loop, delivering queued UI events to `callback` until it
/// returns `false` or the window is destroyed.
pub fn run_loop<E, F>(hwnd: Handle, mut callback: F) -> Result<(), E>
where
    F: FnMut(UiEvent) -> Result<bool, E>,
{
    if !is_window(hwnd) {
        return Ok(());
    }
    let pumping = crate::webview::active();
    if pumping {
        unsafe {
            SetTimer(hwnd, CEF_PUMP_TIMER, 10, None);
        }
    }
    loop {
        let mut keep_running = true;
        let mut had_event = false;
        loop {
            let event = WINDOWS.with(|windows| {
                windows
                    .borrow_mut()
                    .get_mut(&hwnd)
                    .and_then(|state| state.events.pop_front())
            });
            match event {
                Some(event) => {
                    had_event = true;
                    if !callback(event)? {
                        keep_running = false;
                        break;
                    }
                }
                None => break,
            }
        }

        flush_canvases();

        if !keep_running {
            if is_window(hwnd) {
                unsafe {
                    DestroyWindow(hwnd);
                }
            }
            break;
        }
        if !is_window(hwnd) {
            break;
        }
        if had_event {
            continue;
        }

        let mut message = MSG::default();
        let status = unsafe { GetMessageW(&mut message, 0, 0, 0) };
        if status <= 0 {
            break;
        }
        unsafe {
            if IsDialogMessageW(hwnd, &mut message) == 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
    if pumping {
        unsafe {
            KillTimer(hwnd, CEF_PUMP_TIMER);
        }
    }
    Ok(())
}
