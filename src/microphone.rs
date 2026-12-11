//! Microphone capture for the desktop toolkit.
//!
//! `micStart` opens a Win32 waveIn device, records 16-bit PCM into a fixed
//! buffer, and `micStop` turns whatever was captured into an audio clip
//! (`{sampleRate, channels, bits, samples}`) that the `audio` module can
//! encode, trim or inspect:
//!
//!   let rec = micStart({seconds: 5});
//!   // ... a UI timer can poll micLevel(rec) / micTime(rec) ...
//!   let clip = micStop(rec);
//!   writeFile("voice.wav", audio.encodeWav(clip));
//!
//! The buffer is allocated when recording starts (`seconds`, 10 by default),
//! so `micState(rec).done` turns true when it fills up. Recording uses winmm
//! from the operating system; elsewhere every call reports that capture is
//! only available on Windows.

#![allow(non_snake_case, non_camel_case_types, dead_code)]

use crate::value::Value;

pub type Handle = usize;

pub fn start(
    device: Option<u32>,
    sample_rate: u32,
    channels: u16,
    seconds: f64,
) -> Result<Handle, String> {
    platform::start(device, sample_rate, channels, seconds)
}

pub fn stop(handle: Handle) -> Result<Value, String> {
    platform::stop(handle)
}

pub fn cancel(handle: Handle) -> Result<(), String> {
    platform::cancel(handle)
}

pub fn level(handle: Handle) -> Result<f64, String> {
    platform::level(handle)
}

pub fn time(handle: Handle) -> Result<f64, String> {
    platform::time(handle)
}

pub fn state(handle: Handle) -> Result<Value, String> {
    platform::state(handle)
}

#[cfg(windows)]
mod platform {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::mem::size_of;
    use std::ptr::null_mut;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::Handle;
    use crate::value::{MapData, Value};

    type Hwavein = isize;
    const WAVE_MAPPER: usize = usize::MAX;
    const CALLBACK_NULL: u32 = 0;
    const WAVE_FORMAT_PCM: u16 = 1;

    #[repr(C)]
    struct WaveFormatEx {
        format_tag: u16,
        channels: u16,
        samples_per_sec: u32,
        avg_bytes_per_sec: u32,
        block_align: u16,
        bits_per_sample: u16,
        extra_size: u16,
    }

    #[repr(C)]
    struct WaveHdr {
        data: *mut u8,
        buffer_length: u32,
        bytes_recorded: u32,
        user: usize,
        flags: u32,
        loops: u32,
        next: *mut std::ffi::c_void,
        reserved: usize,
    }

    #[link(name = "winmm")]
    extern "system" {
        fn waveInOpen(
            device: *mut Hwavein,
            id: usize,
            format: *const WaveFormatEx,
            callback: usize,
            instance: usize,
            flags: u32,
        ) -> u32;
        fn waveInPrepareHeader(device: Hwavein, header: *mut WaveHdr, size: u32) -> u32;
        fn waveInUnprepareHeader(device: Hwavein, header: *mut WaveHdr, size: u32) -> u32;
        fn waveInAddBuffer(device: Hwavein, header: *mut WaveHdr, size: u32) -> u32;
        fn waveInStart(device: Hwavein) -> u32;
        fn waveInStop(device: Hwavein) -> u32;
        fn waveInReset(device: Hwavein) -> u32;
        fn waveInClose(device: Hwavein) -> u32;
    }

    struct Recorder {
        device: Hwavein,
        header: Box<WaveHdr>,
        buffer: Box<[u8]>,
        // The format must outlive the open device, so it lives here too.
        _format: Box<WaveFormatEx>,
        sample_rate: u32,
        channels: u16,
    }

    impl Recorder {
        fn recorded(&self) -> usize {
            (self.header.bytes_recorded as usize).min(self.buffer.len())
        }

        fn bytes_per_second(&self) -> f64 {
            self.sample_rate as f64 * self.channels as f64 * 2.0
        }

        fn peak(&self) -> f64 {
            let mut peak = 0.0f64;
            for pair in self.buffer[..self.recorded()].chunks_exact(2) {
                let sample = i16::from_le_bytes([pair[0], pair[1]]) as f64 / 32768.0;
                let magnitude = sample.abs();
                if magnitude > peak {
                    peak = magnitude;
                }
            }
            peak
        }
    }

    /// Stops the device and returns the PCM bytes captured so far. It is safe
    /// to call more than once: the second call returns nothing.
    fn finish(recorder: &mut Recorder) -> Vec<u8> {
        if recorder.device == 0 {
            return Vec::new();
        }
        let device = recorder.device;
        recorder.device = 0;
        unsafe {
            waveInStop(device);
            // waveInReset returns the queued buffer, so bytes_recorded is final.
            waveInReset(device);
            let data = recorder.buffer[..recorder.recorded()].to_vec();
            waveInUnprepareHeader(device, &mut *recorder.header, size_of::<WaveHdr>() as u32);
            waveInClose(device);
            data
        }
    }

    impl Drop for Recorder {
        fn drop(&mut self) {
            finish(self);
        }
    }

    thread_local! {
        static RECORDERS: RefCell<HashMap<Handle, Recorder>> = RefCell::new(HashMap::new());
    }
    static NEXT_HANDLE: AtomicUsize = AtomicUsize::new(1);

    fn error_name(code: u32) -> String {
        match code {
            0 => "no error".to_string(),
            1 => "unspecified error".to_string(),
            2 => "invalid device id".to_string(),
            3 => "driver not enabled".to_string(),
            4 => "device already allocated".to_string(),
            5 => "invalid handle".to_string(),
            6 => "no driver".to_string(),
            7 => "out of memory".to_string(),
            8 => "unsupported function".to_string(),
            9 => "invalid error number".to_string(),
            10 => "invalid flags".to_string(),
            11 => "invalid parameter".to_string(),
            12 => "handle busy".to_string(),
            32 => "unsupported wave format".to_string(),
            33 => "still playing".to_string(),
            34 => "buffer not prepared".to_string(),
            35 => "synchronous operation".to_string(),
            other => format!("winmm error {}", other),
        }
    }

    fn number(value: f64) -> Value {
        Value::Number(value)
    }

    fn record(entries: Vec<(&str, Value)>) -> Value {
        let mut map = MapData::new();
        for (key, value) in entries {
            map.set(key.to_string(), value);
        }
        Value::map(map)
    }

    fn clip(data: &[u8], sample_rate: u32, channels: u16) -> Value {
        let mut samples = Vec::with_capacity(data.len() / 2);
        for pair in data.chunks_exact(2) {
            samples.push(Value::Number(
                i16::from_le_bytes([pair[0], pair[1]]) as f64 / 32768.0,
            ));
        }
        record(vec![
            ("sampleRate", number(sample_rate as f64)),
            ("channels", number(channels as f64)),
            ("bits", number(16.0)),
            ("samples", Value::list(samples)),
        ])
    }

    pub fn start(
        device: Option<u32>,
        sample_rate: u32,
        channels: u16,
        seconds: f64,
    ) -> Result<Handle, String> {
        if !(8000..=192000).contains(&sample_rate) {
            return Err(format!(
                "sample rate must be between 8000 and 192000 Hz, got {}",
                sample_rate
            ));
        }
        if channels < 1 || channels > 8 {
            return Err(format!(
                "channels must be between 1 and 8, got {}",
                channels
            ));
        }
        if !seconds.is_finite() || !(1.0..=600.0).contains(&seconds) {
            return Err(format!(
                "seconds must be between 1 and 600, got {}",
                seconds
            ));
        }

        let block_align = channels * 2;
        let bytes_per_second = sample_rate * block_align as u32;
        let length = (seconds * bytes_per_second as f64) as usize;
        let format = Box::new(WaveFormatEx {
            format_tag: WAVE_FORMAT_PCM,
            channels,
            samples_per_sec: sample_rate,
            avg_bytes_per_sec: bytes_per_second,
            block_align,
            bits_per_sample: 16,
            extra_size: 0,
        });

        let mut device_handle: Hwavein = 0;
        let id = device.map(|index| index as usize).unwrap_or(WAVE_MAPPER);
        let status = unsafe { waveInOpen(&mut device_handle, id, &*format, 0, 0, CALLBACK_NULL) };
        if status != 0 {
            return Err(format!(
                "cannot open the microphone: {}",
                error_name(status)
            ));
        }

        let mut buffer = vec![0u8; length].into_boxed_slice();
        let mut header = Box::new(WaveHdr {
            data: buffer.as_mut_ptr(),
            buffer_length: length as u32,
            bytes_recorded: 0,
            user: 0,
            flags: 0,
            loops: 0,
            next: null_mut(),
            reserved: 0,
        });

        unsafe {
            let status =
                waveInPrepareHeader(device_handle, &mut *header, size_of::<WaveHdr>() as u32);
            if status != 0 {
                waveInClose(device_handle);
                return Err(format!(
                    "cannot prepare the microphone buffer: {}",
                    error_name(status)
                ));
            }
            let status = waveInAddBuffer(device_handle, &mut *header, size_of::<WaveHdr>() as u32);
            if status != 0 {
                waveInUnprepareHeader(device_handle, &mut *header, size_of::<WaveHdr>() as u32);
                waveInClose(device_handle);
                return Err(format!(
                    "cannot queue the microphone buffer: {}",
                    error_name(status)
                ));
            }
            let status = waveInStart(device_handle);
            if status != 0 {
                waveInUnprepareHeader(device_handle, &mut *header, size_of::<WaveHdr>() as u32);
                waveInClose(device_handle);
                return Err(format!("cannot start recording: {}", error_name(status)));
            }
        }

        let handle = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
        RECORDERS.with(|recorders| {
            recorders.borrow_mut().insert(
                handle,
                Recorder {
                    device: device_handle,
                    header,
                    buffer,
                    _format: format,
                    sample_rate,
                    channels,
                },
            );
        });
        Ok(handle)
    }

    fn take(handle: Handle) -> Result<Recorder, String> {
        RECORDERS
            .with(|recorders| recorders.borrow_mut().remove(&handle))
            .ok_or_else(|| format!("no active recording with handle {}", handle))
    }

    pub fn stop(handle: Handle) -> Result<Value, String> {
        let mut recorder = take(handle)?;
        let data = finish(&mut recorder);
        Ok(clip(&data, recorder.sample_rate, recorder.channels))
    }

    pub fn cancel(handle: Handle) -> Result<(), String> {
        let recorder = take(handle)?;
        drop(recorder);
        Ok(())
    }

    fn with_recorder<T>(handle: Handle, action: impl FnOnce(&Recorder) -> T) -> Result<T, String> {
        RECORDERS.with(|recorders| {
            let recorders = recorders.borrow();
            let recorder = recorders
                .get(&handle)
                .ok_or_else(|| format!("no active recording with handle {}", handle))?;
            Ok(action(recorder))
        })
    }

    pub fn level(handle: Handle) -> Result<f64, String> {
        with_recorder(handle, |recorder| recorder.peak())
    }

    pub fn time(handle: Handle) -> Result<f64, String> {
        with_recorder(handle, |recorder| {
            recorder.recorded() as f64 / recorder.bytes_per_second()
        })
    }

    pub fn state(handle: Handle) -> Result<Value, String> {
        with_recorder(handle, |recorder| {
            let recorded = recorder.recorded();
            let full = recorded >= recorder.buffer.len();
            let seconds = recorded as f64 / recorder.bytes_per_second();
            record(vec![
                ("recording", Value::Bool(recorder.device != 0 && !full)),
                ("done", Value::Bool(full)),
                ("seconds", number(seconds)),
                ("level", number(recorder.peak())),
                ("sampleRate", number(recorder.sample_rate as f64)),
                ("channels", number(recorder.channels as f64)),
                (
                    "capacity",
                    number(recorder.buffer.len() as f64 / recorder.bytes_per_second()),
                ),
            ])
        })
    }
}

#[cfg(not(windows))]
mod platform {
    use super::Handle;
    use crate::value::Value;

    const UNAVAILABLE: &str = "microphone capture is only available on Windows";

    pub fn start(
        _device: Option<u32>,
        _sample_rate: u32,
        _channels: u16,
        _seconds: f64,
    ) -> Result<Handle, String> {
        Err(UNAVAILABLE.to_string())
    }

    pub fn stop(_handle: Handle) -> Result<Value, String> {
        Err(UNAVAILABLE.to_string())
    }

    pub fn cancel(_handle: Handle) -> Result<(), String> {
        Err(UNAVAILABLE.to_string())
    }

    pub fn level(_handle: Handle) -> Result<f64, String> {
        Err(UNAVAILABLE.to_string())
    }

    pub fn time(_handle: Handle) -> Result<f64, String> {
        Err(UNAVAILABLE.to_string())
    }

    pub fn state(_handle: Handle) -> Result<Value, String> {
        Err(UNAVAILABLE.to_string())
    }
}
