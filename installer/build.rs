use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest_dir.parent().unwrap().to_path_buf();
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("payload.bin");

    let mut files: Vec<(String, Vec<u8>)> = Vec::new();

    // binary
    let exe = root.join("target/release/goon.exe");
    if !exe.exists() {
        panic!(
            "Missing {}. Build goon first: cargo build --release",
            exe.display()
        );
    }
    files.push(("goon.exe".to_string(), fs::read(&exe).unwrap()));

    // shim
    let cmd = "@echo off\r\n\"%~dp0goon.exe\" %*\r\n".as_bytes().to_vec();
    files.push(("goon.cmd".to_string(), cmd));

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
    // logo.bmp is the pre-rendered version so the window opens immediately.
    for logo in ["logo.png", "logo.bmp"] {
        let path = root.join(logo);
        if path.exists() {
            files.push((logo.to_string(), fs::read(&path).unwrap()));
        }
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
    println!("cargo:rerun-if-changed={}", root.join("logo.bmp").display());
    println!("cargo:rerun-if-changed={}", readme.display());
    println!("cargo:rerun-if-changed={}", goon_installer.display());
    println!("cargo:rerun-if-changed={}", update_checker.display());
}
