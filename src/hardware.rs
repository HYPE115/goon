//! Hardware inventory behind the `hardware()` builtin.
//!
//! The map it returns is plain GOON data:
//!
//!   {
//!     platform: "windows",
//!     cpu: {name, vendor, architecture, logical, cores, pageSize},
//!     memory: {total, available, load},
//!     gpu: [{name, device}],
//!     displays: [{name, adapter, device, width, height, refreshRate,
//!                 bitsPerPixel, primary}],
//!     input: {mouse, buttons, wheel, keyboardType, keyboardKeys, monitors},
//!     audio: {output: [...], input: [...]},
//!     battery: {ac, percent, charging} or nil
//!   }
//!
//! Audio devices carry their direction, role ("decoder" for playback,
//! "encoder" for capture), kind ("headset", "speaker" or "microphone"),
//! channels and the wave formats they can play or record.
//!
//! Windows reads the values straight from Win32 (no WMI, no PowerShell);
//! other systems use /proc and /sys on a best-effort basis.

use crate::value::{MapData, Value};

fn number(value: f64) -> Value {
    Value::Number(value)
}

fn text(value: &str) -> Value {
    Value::string(value.to_string())
}

fn list(values: Vec<Value>) -> Value {
    Value::list(values)
}

fn record(entries: Vec<(&str, Value)>) -> Value {
    let mut map = MapData::new();
    for (key, value) in entries {
        map.set(key.to_string(), value);
    }
    Value::map(map)
}

pub fn info() -> Value {
    platform::info()
}

/// Capture (microphone) devices, shared with the desktop recording builtins.
pub fn input_audio_devices() -> Value {
    platform::input_audio_devices()
}

/// Names of the standard wave formats in a WAVEOUTCAPS/WAVEINCAPS bitmask.
#[cfg(windows)]
pub fn wave_format_names(mask: u32) -> Vec<String> {
    const GROUPS: [(u32, &str); 5] = [
        (0x0000_000F, "11.025 kHz"),
        (0x0000_00F0, "22.05 kHz"),
        (0x0000_0F00, "44.1 kHz"),
        (0x0000_F000, "48 kHz"),
        (0x000F_0000, "96 kHz"),
    ];
    const SHAPES: [&str; 4] = ["mono 8-bit", "stereo 8-bit", "mono 16-bit", "stereo 16-bit"];
    let mut names = Vec::new();
    for (group, rate) in GROUPS {
        let first = group.trailing_zeros();
        for (shape, label) in SHAPES.iter().enumerate() {
            if mask & (1 << (first + shape as u32)) != 0 {
                names.push(format!("{} {}", rate, label));
            }
        }
    }
    names
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;
    use std::ptr;

    use super::{list, number, record, text, wave_format_names, Value};

    #[repr(C)]
    struct SystemInfo {
        processor_architecture: u16,
        reserved: u16,
        page_size: u32,
        minimum_application_address: *mut c_void,
        maximum_application_address: *mut c_void,
        active_processor_mask: usize,
        number_of_processors: u32,
        processor_type: u32,
        allocation_granularity: u32,
        processor_level: u16,
        processor_revision: u16,
    }

    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        memory_load: u32,
        total_physical: u64,
        available_physical: u64,
        total_page_file: u64,
        available_page_file: u64,
        total_virtual: u64,
        available_virtual: u64,
        available_extended_virtual: u64,
    }

    #[repr(C)]
    struct DisplayDeviceW {
        cb: u32,
        device_name: [u16; 32],
        device_string: [u16; 128],
        state_flags: u32,
        device_id: [u16; 128],
        device_key: [u16; 128],
    }

    // DEVMODEW up to dmDisplayFrequency; the fields before dmPelsWidth must
    // keep the exact Win32 layout.
    #[repr(C)]
    struct DevModeW {
        device_name: [u16; 32],
        spec_version: u16,
        driver_version: u16,
        size: u16,
        driver_extra: u16,
        fields: u32,
        position_x: i32,
        position_y: i32,
        display_orientation: u32,
        display_fixed_output: u32,
        color: i16,
        duplex: i16,
        y_resolution: i16,
        tt_option: i16,
        collate: i16,
        form_name: [u16; 32],
        log_pixels: u16,
        bits_per_pel: u32,
        pels_width: u32,
        pels_height: u32,
        display_flags: u32,
        display_frequency: u32,
        icm_method: u32,
        icm_intent: u32,
        media_type: u32,
        dither_type: u32,
        reserved1: u32,
        reserved2: u32,
        panning_width: u32,
        panning_height: u32,
    }

    #[repr(C)]
    struct SystemPowerStatus {
        ac_line_status: u8,
        battery_flag: u8,
        battery_life_percent: u8,
        system_status_flag: u8,
        battery_life_time: u32,
        battery_full_life_time: u32,
    }

    #[repr(C)]
    struct WaveOutCapsW {
        manufacturer: u16,
        product: u16,
        driver_version: u32,
        name: [u16; 32],
        formats: u32,
        channels: u16,
        reserved: u16,
        support: u32,
    }

    #[repr(C)]
    struct WaveInCapsW {
        manufacturer: u16,
        product: u16,
        driver_version: u32,
        name: [u16; 32],
        formats: u32,
        channels: u16,
        reserved: u16,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetSystemInfo(info: *mut SystemInfo);
        fn GlobalMemoryStatusEx(status: *mut MemoryStatusEx) -> i32;
        fn GetLogicalProcessorInformation(buffer: *mut u8, length: *mut u32) -> i32;
        fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
    }

    #[link(name = "winmm")]
    extern "system" {
        fn waveOutGetNumDevs() -> u32;
        fn waveOutGetDevCapsW(device: usize, caps: *mut WaveOutCapsW, size: u32) -> u32;
        fn waveInGetNumDevs() -> u32;
        fn waveInGetDevCapsW(device: usize, caps: *mut WaveInCapsW, size: u32) -> u32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetSystemMetrics(index: i32) -> i32;
        fn GetKeyboardType(kind: i32) -> i32;
        fn EnumDisplayDevicesW(
            device: *const u16,
            index: u32,
            display: *mut DisplayDeviceW,
            flags: u32,
        ) -> i32;
        fn EnumDisplaySettingsW(device: *const u16, mode: u32, settings: *mut DevModeW) -> i32;
    }

    const ENUM_CURRENT_SETTINGS: u32 = u32::MAX;

    fn wide_string(buffer: &[u16]) -> String {
        let end = buffer.iter().position(|&unit| unit == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..end]).trim().to_string()
    }

    #[cfg(target_arch = "x86_64")]
    fn cpu_identity() -> (String, String) {
        use std::arch::x86_64::__cpuid;
        let leaf = __cpuid(0);
        let mut vendor = Vec::with_capacity(12);
        for word in [leaf.ebx, leaf.edx, leaf.ecx] {
            vendor.extend_from_slice(&word.to_le_bytes());
        }
        let maximum = __cpuid(0x8000_0000).eax;
        let mut brand = Vec::with_capacity(48);
        if maximum >= 0x8000_0004 {
            for i in 0..3 {
                let part = __cpuid(0x8000_0002 + i);
                for word in [part.eax, part.ebx, part.ecx, part.edx] {
                    brand.extend_from_slice(&word.to_le_bytes());
                }
            }
        }
        let brand = String::from_utf8_lossy(&brand)
            .replace('\0', " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        (brand, String::from_utf8_lossy(&vendor).into_owned())
    }

    #[cfg(not(target_arch = "x86_64"))]
    fn cpu_identity() -> (String, String) {
        (String::new(), String::new())
    }

    // Physical cores: one SYSTEM_LOGICAL_PROCESSOR_INFORMATION entry per core.
    fn physical_cores() -> f64 {
        let stride = if cfg!(target_pointer_width = "64") { 32 } else { 24 };
        unsafe {
            let mut length = 0u32;
            GetLogicalProcessorInformation(ptr::null_mut(), &mut length);
            if length == 0 {
                return 0.0;
            }
            let mut buffer = vec![0u8; length as usize];
            if GetLogicalProcessorInformation(buffer.as_mut_ptr(), &mut length) == 0 {
                return 0.0;
            }
            let mut cores = 0u32;
            let mut offset = 0usize;
            while offset + stride <= length as usize {
                let relationship = u32::from_ne_bytes([
                    buffer[offset + 8],
                    buffer[offset + 9],
                    buffer[offset + 10],
                    buffer[offset + 11],
                ]);
                if relationship == 0 {
                    cores += 1;
                }
                offset += stride;
            }
            cores as f64
        }
    }

    fn memory() -> Value {
        let mut status: MemoryStatusEx = unsafe { std::mem::zeroed() };
        status.length = std::mem::size_of::<MemoryStatusEx>() as u32;
        if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
            return record(vec![
                ("total", number(0.0)),
                ("available", number(0.0)),
                ("load", number(0.0)),
            ]);
        }
        record(vec![
            ("total", number(status.total_physical as f64)),
            ("available", number(status.available_physical as f64)),
            ("load", number(status.memory_load as f64)),
        ])
    }

    fn adapters() -> (Value, Value) {
        let mut gpus = Vec::new();
        let mut gpu_names: Vec<String> = Vec::new();
        let mut displays = Vec::new();
        let mut index = 0u32;
        loop {
            let mut device: DisplayDeviceW = unsafe { std::mem::zeroed() };
            device.cb = std::mem::size_of::<DisplayDeviceW>() as u32;
            if unsafe { EnumDisplayDevicesW(ptr::null(), index, &mut device, 0) } == 0 {
                break;
            }
            let adapter = wide_string(&device.device_string);
            // One entry per graphics adapter, not per output.
            if !gpu_names.contains(&adapter) {
                gpu_names.push(adapter.clone());
                gpus.push(record(vec![
                    ("name", text(&adapter)),
                    ("device", text(&wide_string(&device.device_name))),
                ]));
            }

            let mut monitor: DisplayDeviceW = unsafe { std::mem::zeroed() };
            monitor.cb = std::mem::size_of::<DisplayDeviceW>() as u32;
            let mut monitor_name = String::new();
            if unsafe { EnumDisplayDevicesW(device.device_name.as_ptr(), 0, &mut monitor, 0) } != 0
            {
                monitor_name = wide_string(&monitor.device_string);
            }

            let mut settings: DevModeW = unsafe { std::mem::zeroed() };
            settings.size = std::mem::size_of::<DevModeW>() as u16;
            let mut width = 0u32;
            let mut height = 0u32;
            let mut refresh = 0u32;
            let mut bits = 0u32;
            let mut primary = false;
            if unsafe {
                EnumDisplaySettingsW(device.device_name.as_ptr(), ENUM_CURRENT_SETTINGS, &mut settings)
            } != 0
            {
                width = settings.pels_width;
                height = settings.pels_height;
                refresh = settings.display_frequency;
                bits = settings.bits_per_pel;
                primary = settings.position_x == 0 && settings.position_y == 0;
            }
            // Adapters without an active monitor report no mode; skip them.
            if width > 0 && height > 0 {
                displays.push(record(vec![
                    ("name", text(&monitor_name)),
                    ("adapter", text(&adapter)),
                    ("device", text(&wide_string(&device.device_name))),
                    ("width", number(width as f64)),
                    ("height", number(height as f64)),
                    ("refreshRate", number(refresh as f64)),
                    ("bitsPerPixel", number(bits as f64)),
                    ("primary", Value::Bool(primary)),
                ]));
            }
            index += 1;
        }
        (list(gpus), list(displays))
    }

    fn input() -> Value {
        let mouse = unsafe { GetSystemMetrics(19) } != 0;
        let buttons = unsafe { GetSystemMetrics(43) };
        let wheel = unsafe { GetSystemMetrics(75) } != 0;
        record(vec![
            ("mouse", Value::Bool(mouse)),
            ("buttons", number(buttons.max(0) as f64)),
            ("wheel", Value::Bool(wheel)),
            ("keyboardType", number(unsafe { GetKeyboardType(0) } as f64)),
            ("keyboardKeys", number(unsafe { GetKeyboardType(2) } as f64)),
            ("monitors", number(unsafe { GetSystemMetrics(80) } as f64)),
        ])
    }

    fn battery() -> Value {
        let mut status: SystemPowerStatus = unsafe { std::mem::zeroed() };
        if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
            return Value::Nil;
        }
        if status.battery_flag == 128 || status.battery_flag == 255 {
            return Value::Nil;
        }
        let percent = if status.battery_life_percent == 255 {
            -1.0
        } else {
            status.battery_life_percent as f64
        };
        record(vec![
            ("ac", Value::Bool(status.ac_line_status == 1)),
            ("percent", number(percent)),
            ("charging", Value::Bool(status.battery_flag % 16 >= 8)),
        ])
    }

    const WAVE_MAPPER: usize = usize::MAX;
    const WAVECAPS_PITCH: u32 = 0x0001;
    const WAVECAPS_PLAYBACKRATE: u32 = 0x0002;
    const WAVECAPS_VOLUME: u32 = 0x0004;
    const WAVECAPS_LRVOLUME: u32 = 0x0008;

    fn looks_like_headset(name: &str) -> bool {
        let lower = name.to_lowercase();
        [
            "head",
            "casque",
            "earphone",
            "earbud",
            "écouteur",
            "ecouteur",
        ]
        .iter()
        .any(|word| lower.contains(word))
    }

    fn formats(mask: u32) -> Value {
        list(
            wave_format_names(mask)
                .iter()
                .map(|name| text(name))
                .collect(),
        )
    }

    fn output_default_name() -> String {
        let mut caps: WaveOutCapsW = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<WaveOutCapsW>() as u32;
        if unsafe { waveOutGetDevCapsW(WAVE_MAPPER, &mut caps, size) } == 0 {
            wide_string(&caps.name)
        } else {
            String::new()
        }
    }

    fn input_default_name() -> String {
        let mut caps: WaveInCapsW = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<WaveInCapsW>() as u32;
        if unsafe { waveInGetDevCapsW(WAVE_MAPPER, &mut caps, size) } == 0 {
            wide_string(&caps.name)
        } else {
            String::new()
        }
    }

    fn audio_output() -> Value {
        let default = output_default_name();
        let mut seen_default = false;
        let mut devices = Vec::new();
        let count = unsafe { waveOutGetNumDevs() };
        for index in 0..count {
            let mut caps: WaveOutCapsW = unsafe { std::mem::zeroed() };
            let size = std::mem::size_of::<WaveOutCapsW>() as u32;
            if unsafe { waveOutGetDevCapsW(index as usize, &mut caps, size) } != 0 {
                continue;
            }
            let name = wide_string(&caps.name);
            let mut controls = Vec::new();
            if caps.support & WAVECAPS_VOLUME != 0 {
                controls.push(text("volume"));
            }
            if caps.support & WAVECAPS_LRVOLUME != 0 {
                controls.push(text("balance"));
            }
            if caps.support & WAVECAPS_PITCH != 0 {
                controls.push(text("pitch"));
            }
            if caps.support & WAVECAPS_PLAYBACKRATE != 0 {
                controls.push(text("playbackRate"));
            }
            let is_default = if default.is_empty() {
                index == 0
            } else if !seen_default && name == default {
                seen_default = true;
                true
            } else {
                false
            };
            devices.push(record(vec![
                ("id", number(index as f64)),
                ("name", text(&name)),
                ("direction", text("output")),
                ("role", text("decoder")),
                (
                    "kind",
                    text(if looks_like_headset(&name) {
                        "headset"
                    } else {
                        "speaker"
                    }),
                ),
                ("channels", number(caps.channels as f64)),
                ("formats", formats(caps.formats)),
                ("manufacturer", number(caps.manufacturer as f64)),
                ("product", number(caps.product as f64)),
                ("version", number(caps.driver_version as f64)),
                ("default", Value::Bool(is_default)),
                ("controls", list(controls)),
            ]));
        }
        list(devices)
    }

    fn audio_input() -> Value {
        let default = input_default_name();
        let mut seen_default = false;
        let mut devices = Vec::new();
        let count = unsafe { waveInGetNumDevs() };
        for index in 0..count {
            let mut caps: WaveInCapsW = unsafe { std::mem::zeroed() };
            let size = std::mem::size_of::<WaveInCapsW>() as u32;
            if unsafe { waveInGetDevCapsW(index as usize, &mut caps, size) } != 0 {
                continue;
            }
            let name = wide_string(&caps.name);
            let is_default = if default.is_empty() {
                index == 0
            } else if !seen_default && name == default {
                seen_default = true;
                true
            } else {
                false
            };
            devices.push(record(vec![
                ("id", number(index as f64)),
                ("name", text(&name)),
                ("direction", text("input")),
                ("role", text("encoder")),
                (
                    "kind",
                    text(if looks_like_headset(&name) {
                        "headset"
                    } else {
                        "microphone"
                    }),
                ),
                ("channels", number(caps.channels as f64)),
                ("formats", formats(caps.formats)),
                ("manufacturer", number(caps.manufacturer as f64)),
                ("product", number(caps.product as f64)),
                ("version", number(caps.driver_version as f64)),
                ("default", Value::Bool(is_default)),
            ]));
        }
        list(devices)
    }

    fn audio() -> Value {
        record(vec![("output", audio_output()), ("input", audio_input())])
    }

    pub fn input_audio_devices() -> Value {
        audio_input()
    }

    pub fn info() -> Value {
        let mut system: SystemInfo = unsafe { std::mem::zeroed() };
        unsafe { GetSystemInfo(&mut system) };
        let architecture = match system.processor_architecture {
            0 => "x86",
            5 => "arm",
            9 => "x86_64",
            12 => "arm64",
            _ => "unknown",
        };
        let (brand, vendor) = cpu_identity();
        let logical = system.number_of_processors as f64;
        let mut cores = physical_cores();
        if cores == 0.0 {
            cores = logical;
        }
        let cpu = record(vec![
            (
                "name",
                text(if brand.is_empty() { "unknown" } else { &brand }),
            ),
            ("vendor", text(&vendor)),
            ("architecture", text(architecture)),
            ("logical", number(logical)),
            ("cores", number(cores)),
            ("pageSize", number(system.page_size as f64)),
        ]);
        let (gpu, displays) = adapters();
        record(vec![
            ("platform", text("windows")),
            ("cpu", cpu),
            ("memory", memory()),
            ("gpu", gpu),
            ("displays", displays),
            ("input", input()),
            ("audio", audio()),
            ("battery", battery()),
        ])
    }
}

#[cfg(not(windows))]
mod platform {
    use super::{list, number, record, text, Value};

    fn cpu_model() -> String {
        if let Ok(contents) = std::fs::read_to_string("/proc/cpuinfo") {
            for line in contents.lines() {
                if let Some(rest) = line.strip_prefix("model name") {
                    if let Some(value) = rest.split(':').nth(1) {
                        return value.trim().to_string();
                    }
                }
            }
        }
        String::new()
    }

    fn memory() -> Value {
        let mut total = 0.0;
        let mut available = 0.0;
        if let Ok(contents) = std::fs::read_to_string("/proc/meminfo") {
            for line in contents.lines() {
                if let Some(rest) = line.strip_prefix("MemTotal:") {
                    total = rest
                        .trim()
                        .trim_end_matches("kB")
                        .trim()
                        .parse::<f64>()
                        .unwrap_or(0.0)
                        * 1024.0;
                }
                if let Some(rest) = line.strip_prefix("MemAvailable:") {
                    available = rest
                        .trim()
                        .trim_end_matches("kB")
                        .trim()
                        .parse::<f64>()
                        .unwrap_or(0.0)
                        * 1024.0;
                }
            }
        }
        let load = if total > 0.0 {
            (total - available) / total * 100.0
        } else {
            0.0
        };
        record(vec![
            ("total", number(total)),
            ("available", number(available)),
            ("load", number(load)),
        ])
    }

    fn battery() -> Value {
        if let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.join("capacity").exists() {
                    continue;
                }
                let percent = std::fs::read_to_string(path.join("capacity"))
                    .ok()
                    .and_then(|value| value.trim().parse::<f64>().ok())
                    .unwrap_or(-1.0);
                let status = std::fs::read_to_string(path.join("status")).unwrap_or_default();
                let status = status.trim().to_string();
                return record(vec![
                    ("ac", Value::Bool(status != "Discharging")),
                    ("percent", number(percent)),
                    ("charging", Value::Bool(status == "Charging")),
                ]);
            }
        }
        Value::Nil
    }

    pub fn info() -> Value {
        let logical = std::thread::available_parallelism()
            .map(|count| count.get())
            .unwrap_or(1) as f64;
        let cpu = record(vec![
            ("name", text(&cpu_model())),
            ("vendor", text("")),
            ("architecture", text(std::env::consts::ARCH)),
            ("logical", number(logical)),
            ("cores", number(logical)),
            ("pageSize", number(4096.0)),
        ]);
        record(vec![
            ("platform", text(std::env::consts::OS)),
            ("cpu", cpu),
            ("memory", memory()),
            ("gpu", list(Vec::new())),
            ("displays", list(Vec::new())),
            (
                "input",
                record(vec![
                    ("mouse", Value::Bool(false)),
                    ("buttons", number(0.0)),
                    ("wheel", Value::Bool(false)),
                    ("keyboardType", number(0.0)),
                    ("keyboardKeys", number(0.0)),
                    ("monitors", number(0.0)),
                ]),
            ),
            (
                "audio",
                record(vec![
                    ("output", list(Vec::new())),
                    ("input", list(Vec::new())),
                ]),
            ),
            ("battery", battery()),
        ])
    }

    pub fn input_audio_devices() -> Value {
        list(Vec::new())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::wave_format_names;

    #[test]
    fn decodes_wave_format_bits() {
        assert_eq!(wave_format_names(0), Vec::<String>::new());
        assert_eq!(
            wave_format_names(0x0004 | 0x0008 | 0x8000),
            vec![
                "11.025 kHz mono 16-bit".to_string(),
                "11.025 kHz stereo 16-bit".to_string(),
                "48 kHz stereo 16-bit".to_string(),
            ]
        );
    }
}
