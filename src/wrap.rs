//! Packaging GOON programs into standalone artifacts.
//!
//! A wrapped executable is the GOON runtime itself with a payload appended:
//!
//! ```text
//! [goon.exe bytes][payload][payload length: u64 LE][magic: GOONWRAP]
//! ```
//!
//! On startup the runtime looks for the magic at the end of its own file. When
//! it finds one, it runs the embedded program instead of the command line.
//!
//! The same payload can also be distributed inside an ISO 9660 data image or a
//! ZIP archive, together with the original source.

use std::fs;
use std::path::Path;
use std::sync::OnceLock;

/// Footer magic marking an executable that carries an embedded program.
pub const MAGIC: &[u8; 8] = b"GOONWRAP";
const VERSION: u8 = 2;
const FOOTER_SIZE: usize = 16; // payload length (u64) + magic (8)
const HEADER_SIZE: usize = 20;

/// A GOON module bundled with an embedded program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleFile {
    /// Path relative to the project root, with forward slashes.
    pub path: String,
    pub source: String,
}

/// A GOON program embedded in an executable, with its default policy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Payload {
    /// Display name of the program (usually the original file name).
    pub name: String,
    /// Program source.
    pub source: String,
    /// Modules bundled with the program (empty for a single-file build).
    pub modules: Vec<ModuleFile>,
    /// Starting privilege ring.
    pub ring: u8,
    /// Extra permission bits granted at startup.
    pub allow: u32,
    /// Permission bits revoked at startup.
    pub deny: u32,
}

impl Payload {
    pub fn encode(&self) -> Vec<u8> {
        let name = self.name.as_bytes();
        let source = self.source.as_bytes();
        let mut bytes =
            Vec::with_capacity(HEADER_SIZE + name.len() + source.len() + 4);
        bytes.push(VERSION);
        bytes.push(self.ring);
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&self.allow.to_le_bytes());
        bytes.extend_from_slice(&self.deny.to_le_bytes());
        bytes.extend_from_slice(&(name.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&(source.len() as u32).to_le_bytes());
        bytes.extend_from_slice(name);
        bytes.extend_from_slice(source);
        bytes.extend_from_slice(&(self.modules.len() as u32).to_le_bytes());
        for module in &self.modules {
            let path = module.path.as_bytes();
            let source = module.source.as_bytes();
            bytes.extend_from_slice(&(path.len() as u32).to_le_bytes());
            bytes.extend_from_slice(&(source.len() as u32).to_le_bytes());
            bytes.extend_from_slice(path);
            bytes.extend_from_slice(source);
        }
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Option<Payload> {
        if bytes.len() < HEADER_SIZE || bytes[0] == 0 || bytes[0] > VERSION {
            return None;
        }
        let version = bytes[0];
        let ring = bytes[1];
        let allow = u32::from_le_bytes(bytes[4..8].try_into().ok()?);
        let deny = u32::from_le_bytes(bytes[8..12].try_into().ok()?);
        let name_len = u32::from_le_bytes(bytes[12..16].try_into().ok()?) as usize;
        let source_len = u32::from_le_bytes(bytes[16..20].try_into().ok()?) as usize;
        let name_start = HEADER_SIZE;
        let source_start = name_start.checked_add(name_len)?;
        let mut position = source_start.checked_add(source_len)?;
        if position > bytes.len() {
            return None;
        }
        let name = String::from_utf8(bytes[name_start..source_start].to_vec()).ok()?;
        let source = String::from_utf8(bytes[source_start..position].to_vec()).ok()?;
        let mut modules = Vec::new();
        if version >= 2 {
            if position + 4 > bytes.len() {
                return None;
            }
            let count = u32::from_le_bytes(bytes[position..position + 4].try_into().ok()?) as usize;
            position += 4;
            for _ in 0..count {
                if position + 8 > bytes.len() {
                    return None;
                }
                let path_len =
                    u32::from_le_bytes(bytes[position..position + 4].try_into().ok()?) as usize;
                let module_len =
                    u32::from_le_bytes(bytes[position + 4..position + 8].try_into().ok()?) as usize;
                position += 8;
                let path_end = position.checked_add(path_len)?;
                let source_end = path_end.checked_add(module_len)?;
                if source_end > bytes.len() {
                    return None;
                }
                modules.push(ModuleFile {
                    path: String::from_utf8(bytes[position..path_end].to_vec()).ok()?,
                    source: String::from_utf8(bytes[path_end..source_end].to_vec()).ok()?,
                });
                position = source_end;
            }
        }
        if position != bytes.len() {
            return None;
        }
        Some(Payload {
            name,
            source,
            modules,
            ring,
            allow,
            deny,
        })
    }
}

/// Length of the embedded payload, when `bytes` ends with a wrapper footer.
fn embedded_len(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < FOOTER_SIZE || &bytes[bytes.len() - 8..] != MAGIC {
        return None;
    }
    let len = u64::from_le_bytes(bytes[bytes.len() - 16..bytes.len() - 8].try_into().ok()?);
    let len = usize::try_from(len).ok()?;
    bytes.len().checked_sub(FOOTER_SIZE + len)?;
    Some(len)
}

/// Read the payload embedded in the running executable, if any.
pub fn read_embedded() -> Option<Payload> {
    let exe = std::env::current_exe().ok()?;
    let bytes = fs::read(exe).ok()?;
    read_embedded_from(&bytes)
}

static EMBEDDED: OnceLock<Option<Payload>> = OnceLock::new();

/// The payload of the running executable, read once and cached.
pub fn embedded() -> Option<&'static Payload> {
    EMBEDDED.get_or_init(read_embedded).as_ref()
}

/// The modules bundled with the running executable, if it is a project build.
pub fn embedded_modules() -> Option<&'static [ModuleFile]> {
    embedded()
        .map(|payload| payload.modules.as_slice())
        .filter(|modules| !modules.is_empty())
}

/// Read the payload embedded at the end of `bytes`.
pub fn read_embedded_from(bytes: &[u8]) -> Option<Payload> {
    let len = embedded_len(bytes)?;
    let start = bytes.len() - FOOTER_SIZE - len;
    Payload::decode(&bytes[start..start + len])
}

/// Remove a previously embedded payload from a runtime executable.
pub fn strip_embedded(mut bytes: Vec<u8>) -> Vec<u8> {
    if let Some(len) = embedded_len(&bytes) {
        bytes.truncate(bytes.len() - FOOTER_SIZE - len);
    }
    bytes
}

/// Build the bytes of a standalone executable from the GOON runtime.
pub fn executable(base: &[u8], payload: &Payload, gui: bool) -> Result<Vec<u8>, String> {
    let mut bytes = strip_embedded(base.to_vec());
    if gui {
        set_gui_subsystem(&mut bytes)?;
    }
    let encoded = payload.encode();
    bytes.extend_from_slice(&encoded);
    bytes.extend_from_slice(&(encoded.len() as u64).to_le_bytes());
    bytes.extend_from_slice(MAGIC);
    Ok(bytes)
}

/// Switch the PE subsystem from console to GUI so no console window opens.
fn set_gui_subsystem(bytes: &mut [u8]) -> Result<(), String> {
    const SUBSYSTEM_OFFSET: usize = 68;
    if bytes.len() < 0x40 || &bytes[0..2] != b"MZ" {
        return Err("the running executable is not a Windows PE file".to_string());
    }
    let pe = u32::from_le_bytes(bytes[0x3C..0x40].try_into().unwrap()) as usize;
    let subsystem = pe + 4 + 20 + SUBSYSTEM_OFFSET;
    if subsystem + 2 > bytes.len() || &bytes[pe..pe + 4] != b"PE\0\0" {
        return Err("cannot find the PE subsystem field".to_string());
    }
    bytes[subsystem..subsystem + 2].copy_from_slice(&2u16.to_le_bytes());
    Ok(())
}

/// A file stored in a package.
#[derive(Clone, Debug)]
pub struct PackageFile {
    pub name: String,
    pub data: Vec<u8>,
}

/// Build a minimal ISO 9660 data image containing `files`.
///
/// The image is a plain data disc (not bootable): mount it to find the
/// executable, the source, and the readme.
pub fn iso_image(volume_id: &str, files: &[PackageFile]) -> Vec<u8> {
    const SECTOR: usize = 2048;
    const PVD_SECTOR: u32 = 16;
    const TERMINATOR_SECTOR: u32 = 17;
    const L_PATH_SECTOR: u32 = 18;
    const M_PATH_SECTOR: u32 = 19;
    const ROOT_SECTOR: u32 = 20;
    const FIRST_FILE_SECTOR: u32 = 21;

    // Assign a sector to every file, each starting on a sector boundary.
    let mut extents = Vec::with_capacity(files.len());
    let mut sector = FIRST_FILE_SECTOR;
    for file in files {
        extents.push(sector);
        let sectors = file.data.len().div_ceil(SECTOR).max(1) as u32;
        sector += sectors;
    }
    let volume_space_size = sector;

    let mut image = vec![0u8; volume_space_size as usize * SECTOR];

    // Primary volume descriptor.
    let path_table_size = 10u32; // one record for the root directory
    let mut pvd = vec![0u8; SECTOR];
    pvd[0] = 1;
    pvd[1..6].copy_from_slice(b"CD001");
    pvd[6] = 1;
    pvd[8..40].fill(b' ');
    let id = iso_volume_id(volume_id);
    pvd[40..40 + id.len()].copy_from_slice(id.as_bytes());
    pvd[40 + id.len()..72].fill(b' ');
    both_endian_u32(&mut pvd, 80, volume_space_size);
    both_endian_u16(&mut pvd, 120, 1);
    both_endian_u16(&mut pvd, 124, 1);
    both_endian_u16(&mut pvd, 128, SECTOR as u16);
    both_endian_u32(&mut pvd, 132, path_table_size);
    pvd[140..144].copy_from_slice(&L_PATH_SECTOR.to_le_bytes());
    pvd[148..152].copy_from_slice(&M_PATH_SECTOR.to_be_bytes());
    let root_record = directory_record(&[0], ROOT_SECTOR, SECTOR as u32, true);
    pvd[156..156 + root_record.len()].copy_from_slice(&root_record);
    image[PVD_SECTOR as usize * SECTOR..(PVD_SECTOR as usize + 1) * SECTOR].copy_from_slice(&pvd);

    // Volume descriptor set terminator.
    let mut terminator = vec![0u8; SECTOR];
    terminator[0] = 255;
    terminator[1..6].copy_from_slice(b"CD001");
    terminator[6] = 1;
    image[TERMINATOR_SECTOR as usize * SECTOR..(TERMINATOR_SECTOR as usize + 1) * SECTOR]
        .copy_from_slice(&terminator);

    // Path tables (little and big endian), root directory only.
    let mut path = Vec::with_capacity(10);
    path.push(1u8);
    path.push(0u8);
    path.extend_from_slice(&ROOT_SECTOR.to_le_bytes());
    path.extend_from_slice(&1u16.to_le_bytes());
    path.push(0);
    path.push(0);
    image[L_PATH_SECTOR as usize * SECTOR..L_PATH_SECTOR as usize * SECTOR + path.len()]
        .copy_from_slice(&path);
    let mut path_be = Vec::with_capacity(10);
    path_be.push(1u8);
    path_be.push(0u8);
    path_be.extend_from_slice(&ROOT_SECTOR.to_be_bytes());
    path_be.extend_from_slice(&1u16.to_be_bytes());
    path_be.push(0);
    path_be.push(0);
    image[M_PATH_SECTOR as usize * SECTOR..M_PATH_SECTOR as usize * SECTOR + path_be.len()]
        .copy_from_slice(&path_be);

    // Root directory: ".", ".." and one record per file.
    let mut directory = Vec::new();
    directory.extend_from_slice(&directory_record(&[0], ROOT_SECTOR, SECTOR as u32, true));
    directory.extend_from_slice(&directory_record(&[1], ROOT_SECTOR, SECTOR as u32, true));
    for (file, extent) in files.iter().zip(&extents) {
        let name = iso_file_name(&file.name);
        directory.extend_from_slice(&directory_record(
            name.as_bytes(),
            *extent,
            file.data.len() as u32,
            false,
        ));
    }
    if directory.len() > SECTOR {
        // Only reachable with a very large file list; truncating would make an
        // invalid image, so fall back to a single-record root is not an option.
        directory.truncate(SECTOR);
    }
    image[ROOT_SECTOR as usize * SECTOR..ROOT_SECTOR as usize * SECTOR + directory.len()]
        .copy_from_slice(&directory);

    // File contents.
    for (file, extent) in files.iter().zip(&extents) {
        let start = *extent as usize * SECTOR;
        image[start..start + file.data.len()].copy_from_slice(&file.data);
    }

    image
}

fn iso_volume_id(volume_id: &str) -> String {
    let mut id: String = volume_id
        .chars()
        .map(|ch| {
            let upper = ch.to_ascii_uppercase();
            if upper.is_ascii_alphanumeric() || upper == '_' {
                upper
            } else {
                '_'
            }
        })
        .collect();
    id.truncate(32);
    if id.is_empty() {
        id.push_str("GOON_PACKAGE");
    }
    id
}

/// Convert a file name to an ISO 9660 level 1 identifier (`NAME.EXT;1`).
fn iso_file_name(name: &str) -> String {
    let upper = name.to_ascii_uppercase();
    let (stem, extension) = match upper.rsplit_once('.') {
        Some((stem, extension)) => (stem, extension),
        None => (upper.as_str(), ""),
    };
    let clean = |text: &str, limit: usize| {
        text.chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() || ch == '_' {
                    ch
                } else {
                    '_'
                }
            })
            .take(limit)
            .collect::<String>()
    };
    let stem = clean(stem, 8);
    let extension = clean(extension, 3);
    if extension.is_empty() {
        format!("{};1", stem)
    } else {
        format!("{}.{};1", stem, extension)
    }
}

fn both_endian_u16(buffer: &mut [u8], offset: usize, value: u16) {
    buffer[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    buffer[offset + 2..offset + 4].copy_from_slice(&value.to_be_bytes());
}

fn both_endian_u32(buffer: &mut [u8], offset: usize, value: u32) {
    buffer[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    buffer[offset + 4..offset + 8].copy_from_slice(&value.to_be_bytes());
}

fn directory_record(name: &[u8], extent: u32, length: u32, is_dir: bool) -> Vec<u8> {
    let mut record = Vec::with_capacity(34 + name.len());
    record.push(0); // length, patched below
    record.push(0); // extended attribute length
    record.extend_from_slice(&extent.to_le_bytes());
    record.extend_from_slice(&extent.to_be_bytes());
    record.extend_from_slice(&length.to_le_bytes());
    record.extend_from_slice(&length.to_be_bytes());
    // Recording date: 2026-01-01 00:00:00, no timezone offset.
    record.extend_from_slice(&[126, 1, 1, 0, 0, 0, 0]);
    record.push(if is_dir { 2 } else { 0 });
    record.push(0); // file unit size
    record.push(0); // interleave gap
    record.extend_from_slice(&1u16.to_le_bytes());
    record.extend_from_slice(&1u16.to_be_bytes());
    record.push(name.len() as u8);
    record.extend_from_slice(name);
    // `is_multiple_of` needs a newer Rust than the project's minimum version.
    #[allow(clippy::manual_is_multiple_of)]
    if name.len() % 2 == 0 {
        record.push(0);
    }
    let length = record.len();
    record[0] = length as u8;
    record
}

/// Build a ZIP archive (stored entries, no compression).
pub fn zip_archive(files: &[PackageFile]) -> Vec<u8> {
    // 2026-01-01 00:00:00 in DOS format.
    const DOS_DATE: u16 = ((2026 - 1980) << 9) | (1 << 5) | 1;
    const DOS_TIME: u16 = 0;

    let mut out = Vec::new();
    let mut central = Vec::new();
    for file in files {
        let name = file.name.as_bytes();
        let crc = crc32(&file.data);
        let size = file.data.len() as u32;
        let offset = out.len() as u32;

        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&DOS_TIME.to_le_bytes());
        out.extend_from_slice(&DOS_DATE.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name);
        out.extend_from_slice(&file.data);

        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&DOS_TIME.to_le_bytes());
        central.extend_from_slice(&DOS_DATE.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra
        central.extend_from_slice(&0u16.to_le_bytes()); // comment
        central.extend_from_slice(&0u16.to_le_bytes()); // disk
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attributes
        central.extend_from_slice(&0u32.to_le_bytes()); // external attributes
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name);
    }

    let central_offset = out.len() as u32;
    let central_size = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&central_size.to_le_bytes());
    out.extend_from_slice(&central_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

/// Read the GOON runtime executable that is currently running.
pub fn runtime_bytes() -> Result<Vec<u8>, String> {
    let exe = std::env::current_exe()
        .map_err(|problem| format!("cannot locate the running executable: {}", problem))?;
    fs::read(&exe).map_err(|problem| format!("cannot read '{}': {}", exe.display(), problem))
}

/// Write a package to `destination`, creating parent directories if needed.
pub fn write_package(destination: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = destination.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|problem| format!("cannot create '{}': {}", parent.display(), problem))?;
        }
    }
    fs::write(destination, bytes)
        .map_err(|problem| format!("cannot write '{}': {}", destination.display(), problem))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(modules: Vec<ModuleFile>) -> Payload {
        Payload {
            name: "main.goon".to_string(),
            source: "print(1);".to_string(),
            modules,
            ring: 1,
            allow: 4,
            deny: 2,
        }
    }

    #[test]
    fn payload_round_trip_keeps_modules() {
        let payload = sample(vec![
            ModuleFile {
                path: "ui/button.goon".to_string(),
                source: "function render() { return 1; }".to_string(),
            },
            ModuleFile {
                path: "models/user.goon".to_string(),
                source: "let name = \"goon\";".to_string(),
            },
        ]);
        let decoded = Payload::decode(&payload.encode()).expect("decode payload");
        assert_eq!(decoded, payload);
    }

    #[test]
    fn version_one_payloads_still_decode() {
        let name = b"program.goon";
        let source = b"print(2);";
        let mut bytes = vec![1u8, 1, 0, 0];
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&(name.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&(source.len() as u32).to_le_bytes());
        bytes.extend_from_slice(name);
        bytes.extend_from_slice(source);
        let decoded = Payload::decode(&bytes).expect("decode v1 payload");
        assert_eq!(decoded.name, "program.goon");
        assert_eq!(decoded.source, "print(2);");
        assert!(decoded.modules.is_empty());
    }

    #[test]
    fn truncated_payloads_are_rejected() {
        let payload = sample(vec![ModuleFile {
            path: "a.goon".to_string(),
            source: "let a = 1;".to_string(),
        }]);
        let bytes = payload.encode();
        assert!(Payload::decode(&bytes[..bytes.len() - 1]).is_none());
    }
}
