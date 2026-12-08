//! Optional process memory budget.
//!
//! `goon --max-memory 2G program.goon` installs a ceiling on the process's
//! private memory. The interpreter and the bytecode VM call [`check_against`]
//! periodically while a program runs; when the ceiling is crossed they raise a
//! normal GOON runtime error instead of letting the machine swap or die with an
//! allocation failure.
//!
//! The budget is expressed in bytes and `0` means "no limit" (the default), so
//! programs that do not pass `--max-memory` pay only a predictable branch.

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;

    #[repr(C)]
    struct ProcessMemoryCountersEx {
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

    #[link(name = "kernel32")]
    extern "system" {
        fn K32GetProcessMemoryInfo(
            process: *mut c_void,
            counters: *mut ProcessMemoryCountersEx,
            cb: u32,
        ) -> i32;
        fn GetCurrentProcess() -> isize;
    }

    /// Private committed bytes for this process (heap, stacks, private images).
    pub fn usage_bytes() -> u64 {
        unsafe {
            let mut counters: ProcessMemoryCountersEx = std::mem::zeroed();
            counters.cb = std::mem::size_of::<ProcessMemoryCountersEx>() as u32;
            if K32GetProcessMemoryInfo(GetCurrentProcess() as *mut c_void, &mut counters, counters.cb)
                != 0
            {
                counters.private_usage as u64
            } else {
                0
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    /// Resident set size from `/proc/self/status`, or 0 when unavailable.
    pub fn usage_bytes() -> u64 {
        if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
            for line in status.lines() {
                if let Some(rest) = line.strip_prefix("VmRSS:") {
                    let kb = rest
                        .split_whitespace()
                        .next()
                        .and_then(|value| value.parse::<u64>().ok())
                        .unwrap_or(0);
                    return kb.saturating_mul(1024);
                }
            }
        }
        0
    }
}

/// Default ceiling for a GOON process: 2 GiB. `--max-memory` overrides it
/// (and `--max-memory 0` removes it).
pub const DEFAULT_LIMIT: u64 = 2 * 1024 * 1024 * 1024;

pub fn usage_bytes() -> u64 {
    platform::usage_bytes()
}

fn human(bytes: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = 1024 * 1024;
    const GIB: u64 = 1024 * 1024 * 1024;
    if bytes >= GIB {
        format!("{:.2} GiB", bytes as f64 / GIB as f64)
    } else if bytes >= MIB {
        format!("{:.1} MiB", bytes as f64 / MIB as f64)
    } else if bytes >= KIB {
        format!("{:.1} KiB", bytes as f64 / KIB as f64)
    } else if bytes == 1 {
        "1 byte".to_string()
    } else {
        format!("{} bytes", bytes)
    }
}

/// Returns a runtime error message when `used` exceeds `limit`, otherwise
/// `None`. `limit == 0` disables the check.
pub fn check_against(limit: u64) -> Option<String> {
    if limit == 0 {
        return None;
    }
    let used = usage_bytes();
    if used > limit {
        Some(format!(
            "memory limit exceeded: using {} of a {} budget (raise it with --max-memory)",
            human(used),
            human(limit)
        ))
    } else {
        None
    }
}

/// Parses a size such as `2G`, `512M`, `1.5G`, `2048K`, `1048576`, or `2gb`.
/// Suffixes are binary (1K = 1024 bytes) and case-insensitive.
pub fn parse_size(text: &str) -> Result<u64, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("--max-memory needs a size such as 2G, 512M or a number of bytes".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    let (number, multiplier) = if let Some(rest) = lower
        .strip_suffix("gib")
        .or_else(|| lower.strip_suffix("gb"))
        .or_else(|| lower.strip_suffix('g'))
    {
        (rest, 1024u64 * 1024 * 1024)
    } else if let Some(rest) = lower
        .strip_suffix("mib")
        .or_else(|| lower.strip_suffix("mb"))
        .or_else(|| lower.strip_suffix('m'))
    {
        (rest, 1024u64 * 1024)
    } else if let Some(rest) = lower
        .strip_suffix("kib")
        .or_else(|| lower.strip_suffix("kb"))
        .or_else(|| lower.strip_suffix('k'))
    {
        (rest, 1024u64)
    } else if let Some(rest) = lower.strip_suffix('b') {
        (rest, 1u64)
    } else {
        (lower.as_str(), 1u64)
    };
    let number = number.trim();
    if number.is_empty() {
        return Err(format!("invalid size '{}' for --max-memory", text));
    }
    let value: f64 = number
        .parse()
        .map_err(|_| format!("invalid size '{}' for --max-memory", text))?;
    if !value.is_finite() || value < 0.0 {
        return Err(format!("invalid size '{}' for --max-memory", text));
    }
    let bytes = value * multiplier as f64;
    if bytes >= u64::MAX as f64 {
        return Err(format!("size '{}' for --max-memory is too large", text));
    }
    Ok(bytes.round() as u64)
}
