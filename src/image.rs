//! Native image decoding through GDI+.
//!
//! The standard library decoders (`png`, `jpeg`, `gif`) are written in pure
//! GOON and work everywhere, but a full-size PNG takes seconds to inflate.
//! GDI+ ships with Windows and decodes PNG, JPEG, GIF, BMP and TIFF in native
//! code, so it powers the fast path used by `imageDecode` and by
//! `uiDrawImage`. No `.bmp` file or temporary file is involved.

#![allow(non_snake_case)]

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::OnceLock;

#[repr(C)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C)]
struct GdiplusStartupInput {
    version: u32,
    debug_callback: *mut c_void,
    debug_callback_data: *mut c_void,
    suppress_background_thread: i32,
    suppress_external_codecs: i32,
}

#[repr(C)]
struct GpRect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

#[repr(C)]
struct BitmapData {
    width: u32,
    height: u32,
    stride: i32,
    pixel_format: i32,
    scan0: *mut u8,
    reserved: *mut u8,
}

#[link(name = "gdiplus")]
extern "system" {
    fn GdiplusStartup(
        token: *mut usize,
        input: *const GdiplusStartupInput,
        output: *mut c_void,
    ) -> i32;
    fn GdipCreateBitmapFromFile(filename: *const u16, bitmap: *mut *mut c_void) -> i32;
    fn GdipCreateBitmapFromStream(stream: *mut c_void, bitmap: *mut *mut c_void) -> i32;
    fn GdipGetImageWidth(image: *mut c_void, width: *mut u32) -> i32;
    fn GdipGetImageHeight(image: *mut c_void, height: *mut u32) -> i32;
    fn GdipImageGetFrameCount(image: *mut c_void, dimension: *const Guid, count: *mut u32) -> i32;
    fn GdipBitmapLockBits(
        bitmap: *mut c_void,
        rect: *const GpRect,
        flags: u32,
        format: i32,
        data: *mut BitmapData,
    ) -> i32;
    fn GdipBitmapUnlockBits(bitmap: *mut c_void, data: *mut BitmapData) -> i32;
    fn GdipDisposeImage(image: *mut c_void) -> i32;
    fn GdipCreateFromHDC(hdc: isize, graphics: *mut *mut c_void) -> i32;
    fn GdipDeleteGraphics(graphics: *mut c_void) -> i32;
    fn GdipSetInterpolationMode(graphics: *mut c_void, mode: i32) -> i32;
    fn GdipSetPixelOffsetMode(graphics: *mut c_void, mode: i32) -> i32;
    fn GdipDrawImageRectI(
        graphics: *mut c_void,
        image: *mut c_void,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> i32;
}

#[link(name = "shlwapi")]
extern "system" {
    fn SHCreateMemStream(init: *const u8, size: u32) -> *mut c_void;
}

/// GDI+ time frame dimension, used to count GIF frames.
const TIME_DIMENSION: Guid = Guid {
    data1: 0x6AED_BD6D,
    data2: 0x3FB5,
    data3: 0x418A,
    data4: [0x83, 0xA6, 0x7F, 0x45, 0x22, 0x9D, 0xC8, 0x72],
};

const IMAGE_LOCK_READ: u32 = 1;
const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0026_200A;
const INTERPOLATION_HIGH_QUALITY_BICUBIC: i32 = 7;
const PIXEL_OFFSET_HIGH_QUALITY: i32 = 2;

static STARTUP: OnceLock<Result<usize, String>> = OnceLock::new();

fn startup() -> Result<usize, String> {
    STARTUP
        .get_or_init(|| {
            let input = GdiplusStartupInput {
                version: 1,
                debug_callback: null_mut(),
                debug_callback_data: null_mut(),
                suppress_background_thread: 1,
                suppress_external_codecs: 0,
            };
            let mut token = 0usize;
            let status = unsafe { GdiplusStartup(&mut token, &input, null_mut()) };
            if status != 0 {
                Err(format!("cannot start GDI+ (status {})", status))
            } else {
                Ok(token)
            }
        })
        .clone()
}

fn wide(path: &str) -> Vec<u16> {
    path.encode_utf16().chain(std::iter::once(0)).collect()
}

fn release_stream(stream: *mut c_void) {
    unsafe {
        // IUnknown::Release is the third entry of the COM vtable.
        let object = stream as *mut *mut *const usize;
        let vtable = *object;
        let release: unsafe extern "system" fn(*mut c_void) -> u32 =
            std::mem::transmute(*vtable.add(2));
        release(stream);
    }
}

/// An image decoded by the platform codec, as top-down RGBA bytes.
pub struct Decoded {
    pub width: usize,
    pub height: usize,
    pub frames: usize,
    pub pixels: Vec<u8>,
}

fn frame_count(bitmap: *mut c_void) -> usize {
    let mut count = 1u32;
    let status = unsafe { GdipImageGetFrameCount(bitmap, &TIME_DIMENSION, &mut count) };
    if status != 0 || count == 0 {
        1
    } else {
        count as usize
    }
}

fn read_pixels(bitmap: *mut c_void) -> Result<(usize, usize, Vec<u8>), String> {
    let mut width = 0u32;
    let mut height = 0u32;
    unsafe {
        GdipGetImageWidth(bitmap, &mut width);
        GdipGetImageHeight(bitmap, &mut height);
    }
    if width == 0 || height == 0 {
        return Err("the image has no pixels".to_string());
    }
    let rect = GpRect {
        x: 0,
        y: 0,
        width: width as i32,
        height: height as i32,
    };
    let mut data = BitmapData {
        width: 0,
        height: 0,
        stride: 0,
        pixel_format: 0,
        scan0: null_mut(),
        reserved: null_mut(),
    };
    let status = unsafe {
        GdipBitmapLockBits(
            bitmap,
            &rect,
            IMAGE_LOCK_READ,
            PIXEL_FORMAT_32BPP_ARGB,
            &mut data,
        )
    };
    if status != 0 || data.scan0.is_null() {
        return Err(format!("cannot read image pixels (status {})", status));
    }
    let stride = data.stride as isize;
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height as usize {
        let row = if stride >= 0 {
            unsafe { data.scan0.offset(y as isize * stride) }
        } else {
            unsafe { data.scan0.offset((height as isize - 1 - y as isize) * -stride) }
        };
        for x in 0..width as usize {
            let pixel = unsafe { row.add(x * 4) };
            let (b, g, r, a) = unsafe { (*pixel, *pixel.add(1), *pixel.add(2), *pixel.add(3)) };
            pixels.push(r);
            pixels.push(g);
            pixels.push(b);
            pixels.push(a);
        }
    }
    unsafe {
        GdipBitmapUnlockBits(bitmap, &mut data);
    }
    Ok((width as usize, height as usize, pixels))
}

/// Decodes PNG, JPEG, GIF, BMP or TIFF bytes. Returns the first frame.
pub fn decode(bytes: &[u8]) -> Result<Decoded, String> {
    startup()?;
    if bytes.len() < 8 {
        return Err("not enough data for an image".to_string());
    }
    unsafe {
        let stream = SHCreateMemStream(bytes.as_ptr(), bytes.len() as u32);
        if stream.is_null() {
            return Err("cannot buffer the image".to_string());
        }
        let mut bitmap: *mut c_void = null_mut();
        let status = GdipCreateBitmapFromStream(stream, &mut bitmap);
        release_stream(stream);
        if status != 0 || bitmap.is_null() {
            return Err(format!("unknown or corrupt image format (status {})", status));
        }
        let result = read_pixels(bitmap).map(|(width, height, pixels)| Decoded {
            width,
            height,
            frames: frame_count(bitmap),
            pixels,
        });
        GdipDisposeImage(bitmap);
        result
    }
}

/// Draws an image file (PNG, JPEG, GIF, BMP, TIFF) into a device context.
pub fn draw_file(
    hdc: isize,
    path: &str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<(), String> {
    startup()?;
    let name = wide(path);
    let mut bitmap: *mut c_void = null_mut();
    let status = unsafe { GdipCreateBitmapFromFile(name.as_ptr(), &mut bitmap) };
    if status != 0 || bitmap.is_null() {
        return Err(format!("cannot load '{}' (status {})", path, status));
    }
    let mut source_width = 0u32;
    let mut source_height = 0u32;
    unsafe {
        GdipGetImageWidth(bitmap, &mut source_width);
        GdipGetImageHeight(bitmap, &mut source_height);
    }
    let width = if width > 0 { width } else { source_width as i32 };
    let height = if height > 0 { height } else { source_height as i32 };
    let mut graphics: *mut c_void = null_mut();
    let status = unsafe { GdipCreateFromHDC(hdc, &mut graphics) };
    if status != 0 || graphics.is_null() {
        unsafe {
            GdipDisposeImage(bitmap);
        }
        return Err(format!("cannot draw on this canvas (status {})", status));
    }
    unsafe {
        GdipSetInterpolationMode(graphics, INTERPOLATION_HIGH_QUALITY_BICUBIC);
        GdipSetPixelOffsetMode(graphics, PIXEL_OFFSET_HIGH_QUALITY);
        GdipDrawImageRectI(graphics, bitmap, x, y, width, height);
        GdipDeleteGraphics(graphics);
        GdipDisposeImage(bitmap);
    }
    Ok(())
}
