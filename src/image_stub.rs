//! Non-Windows stand-in for the GDI+ image decoder.
//!
//! Image decoding is native only on Windows. The pure GOON decoders in
//! `lib/png.goon`, `lib/jpeg.goon` and `lib/gif.goon` still work everywhere;
//! `imageDecode` simply reports that no native codec is available.

#![allow(dead_code)]

pub struct Decoded {
    pub width: usize,
    pub height: usize,
    pub frames: usize,
    pub pixels: Vec<u8>,
}

pub fn decode(_bytes: &[u8]) -> Result<Decoded, String> {
    Err("no native image decoder on this platform".to_string())
}

pub fn draw_file(
    _hdc: isize,
    _path: &str,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
) -> Result<(), String> {
    Err("no native image decoder on this platform".to_string())
}
