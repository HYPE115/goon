//! Non-Windows stand-in for the Win32 GUI toolkit.
//!
//! The real toolkit lives in `ui.rs` and is Windows-only. Elsewhere every UI
//! function reports that the interface is unavailable, so the language and the
//! rest of the standard library still build and run headless on Linux/macOS.

#![allow(dead_code)]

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
        Self {
            dark: false,
            background: 0xF4F6F8,
            surface: 0xFFFFFF,
            foreground: 0x111827,
            muted: 0x6B7280,
            accent: 0x2563EB,
            accent_text: 0xFFFFFF,
            border: 0xD8DEE9,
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
        let mut options = Self::light();
        options.dark = true;
        options.background = 0x0F1115;
        options.surface = 0x171A21;
        options.foreground = 0xF3F4F6;
        options.muted = 0x9CA3AF;
        options.accent = 0x5B8CFF;
        options.accent_text = 0x07101F;
        options.border = 0x2A2F3A;
        options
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

fn unavailable() -> String {
    "the UI is only available on Windows".to_string()
}

// ---------------------------------------------------------------- windows --

pub fn create_window(_title: &str, _width: i32, _height: i32) -> Result<Handle, String> {
    Err(unavailable())
}

pub fn create_window_styled(
    _title: &str,
    _width: i32,
    _height: i32,
    _options: &WindowOptions,
) -> Result<Handle, String> {
    Err(unavailable())
}

// --------------------------------------------------------------- controls --

pub fn add_label(
    _parent: Handle,
    _text: &str,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
) -> Result<Handle, String> {
    Err(unavailable())
}

pub fn add_input(
    _parent: Handle,
    _text: &str,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
) -> Result<Handle, String> {
    Err(unavailable())
}

pub fn add_log(
    _parent: Handle,
    _text: &str,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
) -> Result<Handle, String> {
    Err(unavailable())
}

pub fn add_checkbox(
    _parent: Handle,
    _text: &str,
    _checked: bool,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
) -> Result<Handle, String> {
    Err(unavailable())
}

pub fn add_button(
    _parent: Handle,
    _text: &str,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
) -> Result<Handle, String> {
    Err(unavailable())
}

pub fn add_progress(
    _parent: Handle,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
) -> Result<Handle, String> {
    Err(unavailable())
}

pub fn add_panel(
    _parent: Handle,
    _text: &str,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
) -> Result<Handle, String> {
    Err(unavailable())
}

pub fn add_canvas(
    _parent: Handle,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
) -> Result<Handle, String> {
    Err(unavailable())
}

// ---------------------------------------------------------------- webview --

pub fn webview(
    _parent: Handle,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
    _background: u32,
) -> Result<Handle, String> {
    Err(unavailable())
}

pub fn webview_navigate(_handle: Handle, _target: &str) -> Result<(), String> {
    Err(unavailable())
}

pub fn webview_html(_handle: Handle, _html: &str, _base: Option<&str>) -> Result<(), String> {
    Err(unavailable())
}

pub fn webview_eval(_handle: Handle, _script: &str) -> Option<String> {
    None
}

pub fn webview_url(_handle: Handle) -> Option<String> {
    None
}

pub fn webview_title(_handle: Handle) -> Option<String> {
    None
}

pub fn webview_ready(_handle: Handle) -> bool {
    false
}

pub fn webview_reload(_handle: Handle) -> Result<(), String> {
    Err(unavailable())
}

pub fn webview_back(_handle: Handle) -> Result<(), String> {
    Err(unavailable())
}

pub fn webview_forward(_handle: Handle) -> Result<(), String> {
    Err(unavailable())
}

pub fn webview_stop(_handle: Handle) -> Result<(), String> {
    Err(unavailable())
}

pub fn webview_focus(_handle: Handle) {}

pub fn webview_messages(_handle: Handle) -> Option<Vec<String>> {
    None
}

// ---------------------------------------------------------------- canvas ---

pub fn canvas_clear(_canvas: Handle, _color: u32) -> Result<(), String> {
    Err(unavailable())
}

pub fn canvas_fill_rect(
    _canvas: Handle,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
    _color: u32,
) -> Result<(), String> {
    Err(unavailable())
}

pub fn canvas_draw_rect(
    _canvas: Handle,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
    _color: u32,
    _line_width: i32,
) -> Result<(), String> {
    Err(unavailable())
}

pub fn canvas_fill_round_rect(
    _canvas: Handle,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
    _radius: i32,
    _color: u32,
) -> Result<(), String> {
    Err(unavailable())
}

pub fn canvas_draw_round_rect(
    _canvas: Handle,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
    _radius: i32,
    _color: u32,
    _line_width: i32,
) -> Result<(), String> {
    Err(unavailable())
}

pub fn canvas_draw_line(
    _canvas: Handle,
    _x1: i32,
    _y1: i32,
    _x2: i32,
    _y2: i32,
    _color: u32,
    _line_width: i32,
) -> Result<(), String> {
    Err(unavailable())
}

pub fn canvas_draw_circle(
    _canvas: Handle,
    _center_x: i32,
    _center_y: i32,
    _radius: i32,
    _color: u32,
    _line_width: i32,
) -> Result<(), String> {
    Err(unavailable())
}

pub fn canvas_fill_circle(
    _canvas: Handle,
    _center_x: i32,
    _center_y: i32,
    _radius: i32,
    _color: u32,
) -> Result<(), String> {
    Err(unavailable())
}

pub fn canvas_draw_ellipse(
    _canvas: Handle,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
    _color: u32,
    _line_width: i32,
) -> Result<(), String> {
    Err(unavailable())
}

pub fn canvas_fill_ellipse(
    _canvas: Handle,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
    _color: u32,
) -> Result<(), String> {
    Err(unavailable())
}

pub fn canvas_draw_gradient(
    _canvas: Handle,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
    _start: u32,
    _end: u32,
    _vertical: bool,
) -> Result<(), String> {
    Err(unavailable())
}

pub fn canvas_draw_image(
    _canvas: Handle,
    _path: &str,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
) -> Result<(), String> {
    Err(unavailable())
}

pub fn canvas_draw_text(
    _canvas: Handle,
    _text: &str,
    _x: i32,
    _y: i32,
    _color: u32,
    _style: &TextStyle,
) -> Result<(i32, i32), String> {
    Err(unavailable())
}

pub fn text_size(_text: &str, _style: &TextStyle) -> (i32, i32) {
    (0, 0)
}

// ---------------------------------------------------------------- styling --

pub fn set_style(_handle: Handle, _overrides: StyleOverrides) {}

pub fn apply_theme(_handle: Handle, _options: &WindowOptions) {}

pub fn set_font(_handle: Handle, _face: &str, _size: i32, _bold: bool, _italic: bool) {}

pub fn move_widget(_handle: Handle, _x: i32, _y: i32, _width: i32, _height: i32) {}

pub fn set_visible(_handle: Handle, _visible: bool) {}

pub fn cursor_value(_name: &str) -> Option<isize> {
    None
}

pub fn set_cursor(_handle: Handle, _name: &str) {}

pub fn invalidate(_handle: Handle) {}

pub fn set_timer(_handle: Handle, _id: usize, _milliseconds: u32) -> bool {
    false
}

pub fn stop_timer(_handle: Handle, _id: usize) {}

pub fn minimize_window(_handle: Handle) {}

pub fn maximize_window(_handle: Handle) {}

pub fn restore_window(_handle: Handle) {}

pub fn content_size(_handle: Handle) -> (i32, i32) {
    (0, 0)
}

pub fn screen_size() -> (i32, i32) {
    (0, 0)
}

pub fn dpi_value() -> i32 {
    96
}

pub fn get_text(_handle: Handle) -> Result<String, String> {
    Err(unavailable())
}

pub fn set_text(_handle: Handle, _text: &str) -> Result<(), String> {
    Err(unavailable())
}

pub fn set_checked(_handle: Handle, _checked: bool) {}

pub fn is_checked(_handle: Handle) -> bool {
    false
}

pub fn set_progress(_handle: Handle, _value: i64) {}

pub fn set_enabled(_handle: Handle, _enabled: bool) {}

pub fn set_focus(_handle: Handle) {}

pub fn click(_handle: Handle) {}

pub fn close_window(_handle: Handle) {}

pub fn is_window(_handle: Handle) -> bool {
    false
}

// ---------------------------------------------------------------- dialogs --

pub fn message(_title: &str, _text: &str, _error: bool) -> Result<(), String> {
    Err(unavailable())
}

pub fn ask(_title: &str, _text: &str) -> Result<bool, String> {
    Err(unavailable())
}

pub fn choose_folder(_owner: Handle, _title: &str) -> Option<String> {
    None
}

pub fn choose_file(_owner: Handle, _title: &str, _filter: &str) -> Option<String> {
    None
}

pub fn save_file(
    _owner: Handle,
    _title: &str,
    _filter: &str,
    _default_name: &str,
) -> Option<String> {
    None
}

pub fn open_url(_url: &str) -> Result<(), String> {
    Err(unavailable())
}

pub fn set_clipboard(_text: &str) -> Result<(), String> {
    Err(unavailable())
}

pub fn get_clipboard() -> Result<String, String> {
    Err(unavailable())
}

// ------------------------------------------------------------- event loop --

// There is no native event loop to run, so this returns immediately.
pub fn run_loop<E, F>(_hwnd: Handle, _callback: F) -> Result<(), E>
where
    F: FnMut(UiEvent) -> Result<bool, E>,
{
    Ok(())
}
