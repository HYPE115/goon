//! Permission and privilege-ring model for GOON.
//!
//! GOON programs run at a *ring* (0..=3) and carry a set of named
//! *permissions*. Dangerous builtins check the permissions before they run, so
//! a program can drop into a sandbox and no longer read files, spawn processes,
//! open windows, and so on.
//!
//! Rings follow the CPU tradition: ring 0 is the most privileged.
//!
//! | Ring | Name    | Default permissions                                            |
//! | ---- | ------- | -------------------------------------------------------------- |
//! | 0    | kernel  | every permission, including `admin`                            |
//! | 1    | system  | everything except `admin` (the default)                        |
//! | 2    | user    | `fs.read`, `fs.write`, `process`, `net`, `env`, `clock`, `exit`|
//! | 3    | sandbox | `clock`, `exit`                                                |
//!
//! Permissions can also be granted and revoked individually with the
//! `grant`/`revoke` builtins. Granting requires `admin`; revoking never does,
//! so a program can always reduce its own authority.

/// Manage permissions and rings.
pub const ADMIN: u32 = 1 << 0;
/// Read files and directories.
pub const FS_READ: u32 = 1 << 1;
/// Write, create, rename, and remove files and directories.
pub const FS_WRITE: u32 = 1 << 2;
/// Spawn host processes.
pub const PROCESS: u32 = 1 << 3;
/// Perform network requests.
pub const NET: u32 = 1 << 4;
/// Read environment variables.
pub const ENV: u32 = 1 << 5;
/// Open windows and use native controls.
pub const UI: u32 = 1 << 6;
/// Create and draw on canvases.
pub const GFX: u32 = 1 << 7;
/// Read the wall clock.
pub const CLOCK: u32 = 1 << 8;
/// Terminate the process.
pub const EXIT: u32 = 1 << 9;

/// Every permission.
pub const ALL: u32 = ADMIN | FS_READ | FS_WRITE | PROCESS | NET | ENV | UI | GFX | CLOCK | EXIT;

/// Ring used when the host does not ask for a specific one.
pub const DEFAULT_RING: u8 = 1;

/// Highest valid ring number.
pub const MAX_RING: u8 = 3;

/// The default permission set for a ring.
pub fn ring_bits(ring: u8) -> u32 {
    match ring {
        0 => ALL,
        1 => ALL & !ADMIN,
        2 => FS_READ | FS_WRITE | PROCESS | NET | ENV | CLOCK | EXIT,
        _ => CLOCK | EXIT,
    }
}

/// Human-readable ring name.
pub fn ring_name(ring: u8) -> &'static str {
    match ring {
        0 => "kernel",
        1 => "system",
        2 => "user",
        _ => "sandbox",
    }
}

/// The current privilege ring and the permissions granted to the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Permissions {
    bits: u32,
    ring: u8,
}

impl Default for Permissions {
    fn default() -> Self {
        Self::for_ring(DEFAULT_RING)
    }
}

impl Permissions {
    /// Build the default permission set for a ring. Values above 3 are clamped.
    pub fn for_ring(ring: u8) -> Self {
        let ring = ring.min(MAX_RING);
        Self {
            bits: ring_bits(ring),
            ring,
        }
    }

    pub fn ring(&self) -> u8 {
        self.ring
    }

    pub fn bits(&self) -> u32 {
        self.bits
    }

    /// True when every bit in `mask` is granted.
    pub fn has_all(&self, mask: u32) -> bool {
        mask == 0 || (self.bits & mask) == mask
    }

    pub fn is_admin(&self) -> bool {
        self.has_all(ADMIN)
    }

    pub fn level_name(&self) -> &'static str {
        ring_name(self.ring)
    }

    /// Granted permission names in canonical order.
    pub fn names(&self) -> Vec<&'static str> {
        names_from_bits(self.bits)
    }

    /// Change the ring. Moving to a more privileged ring requires `admin`.
    ///
    /// Dropping to a less privileged ring applies that ring's defaults but
    /// never restores permissions that were revoked, and setting the current
    /// ring is a no-op. Climbing (which requires `admin`) resets the permission
    /// set to the target ring's defaults.
    pub fn set_ring(&mut self, ring: u8) -> Result<(), String> {
        if ring > MAX_RING {
            return Err(format!(
                "ring must be between 0 and {}, got {}",
                MAX_RING, ring
            ));
        }
        if ring == self.ring {
            return Ok(());
        }
        if ring < self.ring && !self.is_admin() {
            return Err(format!(
                "changing from ring {} ({}) to ring {} ({}) requires the 'admin' permission",
                self.ring,
                self.level_name(),
                ring,
                ring_name(ring)
            ));
        }
        if ring < self.ring {
            self.ring = ring;
            self.bits = ring_bits(ring);
        } else {
            self.ring = ring;
            self.bits &= ring_bits(ring);
        }
        Ok(())
    }

    /// Grant bits without the `admin` check. Reserved for the host CLI, which
    /// decides what a freshly started program is allowed to do.
    pub fn allow(&mut self, bits: u32) {
        self.bits |= bits;
    }

    /// Grant permission bits. Requires `admin`.
    pub fn grant(&mut self, bits: u32) -> Result<(), String> {
        if !self.is_admin() {
            return Err("granting permissions requires the 'admin' permission".to_string());
        }
        self.bits |= bits;
        Ok(())
    }

    /// Revoke permission bits. Always allowed, so programs can drop privileges.
    pub fn revoke(&mut self, bits: u32) {
        self.bits &= !bits;
    }

    /// Drop to the sandbox ring unconditionally. Never restores permissions
    /// that were revoked earlier.
    pub fn sandbox(&mut self) {
        self.ring = MAX_RING;
        self.bits &= ring_bits(MAX_RING);
    }
}

/// Parse a permission name (or a comma/space separated list) into bits.
///
/// Returns `None` when any name is unknown.
pub fn bits_from_name(name: &str) -> Option<u32> {
    let mut total = 0u32;
    let mut seen = false;
    for part in name.split([',', ' ', '|', '+']) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        seen = true;
        total |= bits_from_one(part)?;
    }
    if seen {
        Some(total)
    } else {
        None
    }
}

fn bits_from_one(name: &str) -> Option<u32> {
    let normalized = name.trim().to_ascii_lowercase().replace(['-', '_'], ".");
    match normalized.as_str() {
        "all" | "*" | "everything" => Some(ALL),
        "admin" | "root" | "superuser" | "sudo" => Some(ADMIN),
        "fs" | "filesystem" | "file" | "io" => Some(FS_READ | FS_WRITE),
        "fs.read" | "filesystem.read" | "file.read" | "read" | "readfile" => Some(FS_READ),
        "fs.write" | "filesystem.write" | "file.write" | "write" | "writefile" => Some(FS_WRITE),
        "process" | "exec" | "run" | "runcommand" | "spawn" => Some(PROCESS),
        "net" | "network" | "http" | "fetch" | "net.http" => Some(NET),
        "env" | "environment" | "getenv" => Some(ENV),
        "ui" | "gui" | "window" => Some(UI),
        "gfx" | "graphics" | "canvas" => Some(GFX),
        "clock" | "time" | "now" => Some(CLOCK),
        "exit" | "quit" | "terminate" => Some(EXIT),
        _ => None,
    }
}

/// The canonical name of a single permission bit.
pub fn permission_name(bit: u32) -> &'static str {
    match bit {
        ADMIN => "admin",
        FS_READ => "fs.read",
        FS_WRITE => "fs.write",
        PROCESS => "process",
        NET => "net",
        ENV => "env",
        UI => "ui",
        GFX => "gfx",
        CLOCK => "clock",
        EXIT => "exit",
        _ => "unknown",
    }
}

/// Expand permission bits into canonical names.
pub fn names_from_bits(bits: u32) -> Vec<&'static str> {
    const ORDER: [u32; 10] = [
        ADMIN, FS_READ, FS_WRITE, PROCESS, NET, ENV, UI, GFX, CLOCK, EXIT,
    ];
    ORDER
        .into_iter()
        .filter(|bit| bits & bit != 0)
        .map(permission_name)
        .collect()
}

/// A human-readable list of every permission, used in hints.
pub fn known_permissions() -> String {
    names_from_bits(ALL).join(", ")
}
