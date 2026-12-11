use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest_dir.parent().unwrap().to_path_buf();
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("payload.bin");

    let mut files: Vec<(String, Vec<u8>)> = Vec::new();

    // The compiler embedded in this installer must be the one built for the
    // same target and profile: the x86 setup must carry 32-bit goon.exe, and
    // the Linux setup must carry the ELF binary, not a Windows build.
    let profile = env::var("PROFILE").unwrap();
    let target = env::var("TARGET").unwrap();
    let target_dir = match env::var("CARGO_TARGET_DIR") {
        Ok(directory) => root.join(directory),
        Err(_) => root.join("target"),
    };
    // Custom profiles (`release_linux`, `release_win32`) keep their directory
    // name, but Cargo reports the inherited PROFILE ("release") to build
    // scripts. OUT_DIR is the reliable source: <target>/<profile>/build/<pkg>/out.
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let profile_directory = out_dir
        .ancestors()
        .nth(4)
        .and_then(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| profile.clone());
    // Cargo separates output by target triple only when --target is passed.
    // The installer's own OUT_DIR tells us whether that happened.
    let used_target_directory = out_dir
        .components()
        .any(|component| component.as_os_str() == target.as_str());
    let mut directory = target_dir.clone();
    if used_target_directory {
        directory = directory.join(&target);
    }
    directory = directory.join(&profile_directory);
    let binary_name = if target.contains("windows") {
        "goon.exe"
    } else {
        "goon"
    };
    let exe = directory.join(binary_name);
    if !exe.exists() {
        panic!(
            "Missing {}. Build it first with the same target and profile:\n  \
             cargo build --profile {} --target {}",
            exe.display(),
            profile,
            target
        );
    }
    files.push((binary_name.to_string(), fs::read(&exe).unwrap()));

    // shim
    if target.contains("windows") {
        let cmd = "@echo off\r\n\"%~dp0goon.exe\" %*\r\n".as_bytes().to_vec();
        files.push(("goon.cmd".to_string(), cmd));
    }

    // .goon assets
    for dir in ["selfhost", "lib"] {
        let p = root.join(dir);
        if p.exists() {
            let mut entries: Vec<_> = fs::read_dir(&p).unwrap().filter_map(|e| e.ok()).collect();
            entries.sort_by_key(|e| e.path());
            for e in entries {
                let path = e.path();
                if path.extension().and_then(|s| s.to_str()) == Some("goon") {
                    let name = format!("{}/{}", dir, path.file_name().unwrap().to_string_lossy());
                    files.push((name, fs::read(&path).unwrap()));
                }
            }
        }
    }

    // GUI installer written in GOON
    let goon_installer = root.join("installer").join("install.goon");
    if goon_installer.exists() {
        files.push((
            "install.goon".to_string(),
            fs::read(&goon_installer).unwrap(),
        ));
    }

    // Daily update checker, installed next to goon.exe
    let update_checker = root.join("installer").join("update.goon");
    if update_checker.exists() {
        files.push((
            "update.goon".to_string(),
            fs::read(&update_checker).unwrap(),
        ));
    }

    // Logo shown in the graphical installer and copied next to goon.exe.
    // uiDrawImage decodes PNG natively, so no pre-rendered BMP is needed.
    let path = root.join("logo.png");
    if path.exists() {
        files.push(("logo.png".to_string(), fs::read(&path).unwrap()));
    }

    // README
    let readme = root.join("README.md");
    if readme.exists() {
        files.push(("README.md".to_string(), fs::read(&readme).unwrap()));
    }

    let mut out_bytes: Vec<u8> = Vec::new();
    out_bytes.extend_from_slice(&(files.len() as u32).to_le_bytes());
    for (name, data) in &files {
        let name_bytes = name.as_bytes();
        out_bytes.extend_from_slice(&(name_bytes.len() as u32).to_le_bytes());
        out_bytes.extend_from_slice(name_bytes);
        out_bytes.extend_from_slice(&(data.len() as u64).to_le_bytes());
        out_bytes.extend_from_slice(data);
    }

    let mut f = fs::File::create(&out).unwrap();
    f.write_all(&out_bytes).unwrap();

    println!("cargo:rerun-if-changed={}", exe.display());
    println!("cargo:rerun-if-changed={}", root.join("selfhost").display());
    println!("cargo:rerun-if-changed={}", root.join("lib").display());
    println!("cargo:rerun-if-changed={}", root.join("logo.png").display());
    println!("cargo:rerun-if-changed={}", readme.display());
    println!("cargo:rerun-if-changed={}", goon_installer.display());
    println!("cargo:rerun-if-changed={}", update_checker.display());
}
