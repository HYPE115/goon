use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.bin"));
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Notifies running processes that environment variables changed.
const BROADCAST_ENV: &str = r#"
$sig='[DllImport("user32.dll", SetLastError=true, CharSet=CharSet.Auto)] public static extern IntPtr SendMessageTimeout(IntPtr hWnd, uint Msg, UIntPtr wParam, string lParam, uint fuFlags, uint uTimeout, out UIntPtr lpdwResult);';
Add-Type -MemberDefinition $sig -Name Win32Env -Namespace GoonSetup | Out-Null;
$res=[UIntPtr]::Zero;
#[GoonSetup.Win32Env]::SendMessageTimeout([IntPtr]0xffff,0x1A,[UIntPtr]::Zero,'Environment',2,5000,[ref]$res) | Out-Null;
"#;

/// Tells Explorer that file associations changed.
const SHELL_NOTIFY: &str = r#"
Add-Type -MemberDefinition '[DllImport("shell32.dll")] public static extern void SHChangeNotify(int eventId, uint flags, IntPtr item1, IntPtr item2);' -Name ShellNotify -Namespace GoonSetup | Out-Null;
[GoonSetup.ShellNotify]::SHChangeNotify(0x08000000,0,[IntPtr]::Zero,[IntPtr]::Zero);
"#;

fn main() {
    let silent = env::args().any(|a| a == "--silent" || a == "/S");
    match run() {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("\n[goon-setup] Error: {e}");
            if !silent {
                pause();
            }
            std::process::exit(1);
        }
    }
}

struct Config {
    add_path: bool,
    start_menu: bool,
    desktop: bool,
    silent: bool,
    uninstall: bool,
    machine: bool,
    gui: bool,
    associate: bool,
    no_update_check: bool,
    schedule_update: Option<PathBuf>,
    remove_update: bool,
    associate_dir: Option<PathBuf>,
    unassociate_dir: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            add_path: false,
            start_menu: false,
            desktop: false,
            silent: false,
            uninstall: false,
            machine: false,
            gui: false,
            associate: true,
            no_update_check: false,
            schedule_update: None,
            remove_update: false,
            associate_dir: None,
            unassociate_dir: None,
        }
    }
}

fn run() -> Result<i32, String> {
    let raw_args: Vec<String> = env::args().skip(1).collect();
    let mut cfg = Config::default();
    let mut dir: Option<PathBuf> = None;

    let mut i = 0;
    while i < raw_args.len() {
        let a = raw_args[i].as_str();
        match a {
            "--gui" => cfg.gui = true,
            "--silent" | "/S" => cfg.silent = true,
            "--path" => cfg.add_path = true,
            "--startmenu" => cfg.start_menu = true,
            "--desktop" => cfg.desktop = true,
            "--all" => {
                cfg.add_path = true;
                cfg.start_menu = true;
                cfg.desktop = true;
            }
            "--machine" | "/M" => cfg.machine = true,
            "--uninstall" => cfg.uninstall = true,
            "--associate" => cfg.associate = true,
            "--no-associate" => cfg.associate = false,
            "--no-update-check" => cfg.no_update_check = true,
            "--update-check" => cfg.no_update_check = false,
            "--remove-update" => cfg.remove_update = true,
            "--associate-dir" => {
                i += 1;
                let value = raw_args
                    .get(i)
                    .ok_or("--associate-dir requires a value")?
                    .clone();
                cfg.associate_dir = Some(PathBuf::from(value));
            }
            _ if a.starts_with("--associate-dir=") => {
                cfg.associate_dir = Some(PathBuf::from(&a[16..]))
            }
            "--unassociate-dir" => {
                i += 1;
                let value = raw_args
                    .get(i)
                    .ok_or("--unassociate-dir requires a value")?
                    .clone();
                cfg.unassociate_dir = Some(PathBuf::from(value));
            }
            _ if a.starts_with("--unassociate-dir=") => {
                cfg.unassociate_dir = Some(PathBuf::from(&a[18..]))
            }
            "--schedule-update" => {
                i += 1;
                let value = raw_args
                    .get(i)
                    .ok_or("--schedule-update requires a value")?
                    .clone();
                cfg.schedule_update = Some(PathBuf::from(value));
            }
            _ if a.starts_with("--schedule-update=") => {
                cfg.schedule_update = Some(PathBuf::from(&a[18..]))
            }
            "--dir" | "/D" => {
                i += 1;
                let value = raw_args.get(i).ok_or("--dir requires a value")?.clone();
                dir = Some(PathBuf::from(value));
            }
            _ if a.starts_with("--dir=") => dir = Some(PathBuf::from(&a[6..])),
            _ if a.starts_with("/D=") => dir = Some(PathBuf::from(&a[3..])),
            "--help" | "-h" | "/?" => {
                print_help();
                return Ok(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
        i += 1;
    }

    if cfg.remove_update {
        remove_update_check()?;
        remove_update_state();
        println!("  [ok] Removed the daily update check");
        return Ok(0);
    }

    if let Some(target) = cfg.schedule_update.clone() {
        let target = absolute(&target);
        schedule_update_check(&target)?;
        println!(
            "  [ok] Daily update check scheduled for {}",
            target.display()
        );
        return Ok(0);
    }

    if let Some(target) = cfg.associate_dir.clone() {
        let target = absolute(&target);
        apply_file_association(&target, cfg.machine)?;
        println!("  [ok] Associated .goon files with {}", target.display());
        return Ok(0);
    }

    if let Some(target) = cfg.unassociate_dir.clone() {
        let target = absolute(&target);
        remove_file_association(&target, cfg.machine)?;
        println!("  [ok] Removed the .goon association");
        return Ok(0);
    }

    if cfg.gui || raw_args.is_empty() {
        if cfg.uninstall {
            return Err("--gui cannot be combined with --uninstall".into());
        }
        return launch_gui_installer(cfg.no_update_check, cfg.associate);
    }

    let mut install_dir = match dir {
        Some(d) => absolute(&d),
        None if cfg.uninstall => detect_install_dir(cfg.machine),
        None => default_install_dir(cfg.machine),
    };

    println!();
    println!("  ╔══════════════════════════════════════╗");
    println!("  ║{:^38}║", format!("GOON Setup  v{VERSION}"));
    println!("  ╚══════════════════════════════════════╝");
    println!();

    if cfg.uninstall {
        if !is_elevated() && (cfg.machine || !is_writable_dir(&install_dir)) {
            println!(
                "  Administrator rights are required to uninstall from {}.",
                install_dir.display()
            );
            println!("  Requesting elevation (UAC)...");
            return relaunch_elevated(effective_args(&cfg, &install_dir));
        }
        return do_uninstall(&install_dir, cfg.silent, cfg.machine);
    }

    if !is_elevated() && (cfg.machine || !is_writable_dir(&install_dir)) {
        println!("  Administrator rights are required for this installation.");
        println!("  Requesting elevation (UAC)...");
        return relaunch_elevated(effective_args(&cfg, &install_dir));
    }

    if !cfg.silent && !(cfg.add_path || cfg.start_menu || cfg.desktop) {
        println!("  Install directory:");
        println!("    {}", install_dir.display());
        println!();
        print!("  Change install directory? [y/N]: ");
        flush();
        let ans = read_line();
        if ans.eq_ignore_ascii_case("y") || ans.eq_ignore_ascii_case("yes") {
            print!("  New path: ");
            flush();
            let p = read_line();
            if !p.is_empty() {
                let chosen = absolute(Path::new(&p));
                if !cfg.machine && !is_elevated() && !is_writable_dir(&chosen) {
                    println!();
                    println!(
                        "  Administrator rights are required to write to {}.",
                        chosen.display()
                    );
                    println!("  Requesting elevation (UAC)...");
                    let mut elevated = cfg;
                    elevated.silent = true;
                    return relaunch_elevated(effective_args(&elevated, &chosen));
                }
                install_dir = chosen;
            }
        }
        println!();
        let scope = if cfg.machine { "system" } else { "user" };
        cfg.add_path = ask(&format!("  Add GOON to {scope} PATH? [Y/n]: "), true);
        cfg.start_menu = ask("  Create Start Menu shortcuts? [Y/n]: ", true);
        cfg.desktop = ask("  Create Desktop shortcut? [Y/n]: ", true);
        cfg.associate = ask("  Open .goon files with GOON (Open with)? [Y/n]: ", true);
        println!();
    }

    install_goon(&install_dir, cfg)
}

fn install_goon(install_dir: &Path, cfg: Config) -> Result<i32, String> {
    install_payload(install_dir)?;
    println!("  [ok] Installed files to {}", install_dir.display());

    if cfg.add_path {
        if cfg.machine {
            add_to_machine_path(install_dir)?;
            println!("  [ok] Added to system PATH (all users)");
        } else {
            add_to_path(install_dir)?;
            println!("  [ok] Added to user PATH");
        }
    }
    if cfg.start_menu {
        create_start_menu(install_dir, cfg.machine)?;
        println!("  [ok] Created Start Menu shortcuts");
    }
    if cfg.desktop {
        create_desktop_shortcut(install_dir, cfg.machine)?;
        println!("  [ok] Created Desktop shortcut");
    }
    if cfg.associate {
        match apply_file_association(install_dir, cfg.machine) {
            Ok(()) => println!("  [ok] .goon files open with GOON (Open with)"),
            Err(e) => println!("  [warn] could not register the .goon association: {e}"),
        }
    }

    // Keep the installer next to the app so it can uninstall itself later.
    let setup_dst = install_dir.join("goon-setup.exe");
    if let Ok(self_path) = env::current_exe() {
        let _ = fs::copy(&self_path, &setup_dst);
    }

    let _ = fs::write(install_dir.join("VERSION"), format!("{VERSION}\n"));

    if !cfg.no_update_check {
        match schedule_update_check(install_dir) {
            Ok(()) => println!("  [ok] Daily GitHub update check scheduled"),
            Err(e) => println!("  [warn] could not schedule the daily update check: {e}"),
        }
    }

    println!();
    if cfg.machine {
        println!("  GOON is ready (installed for all users).");
    } else {
        println!("  GOON is ready.");
    }
    if cfg.add_path {
        println!("  Open a NEW terminal and run:  goon main.goon");
    } else {
        println!("  Run: \"{}\\goon.exe\" main.goon", install_dir.display());
    }
    println!("  REPL:                         goon");
    println!();
    if !cfg.silent {
        pause();
    }
    Ok(0)
}

fn default_install_dir(machine: bool) -> PathBuf {
    if machine {
        if let Ok(pf) = env::var("ProgramFiles") {
            return PathBuf::from(pf).join("Goon");
        }
        return PathBuf::from(r"C:\Program Files\Goon");
    }
    if let Ok(local) = env::var("LOCALAPPDATA") {
        PathBuf::from(local).join("Goon")
    } else {
        PathBuf::from(r"C:\Goon")
    }
}

fn detect_install_dir(machine: bool) -> PathBuf {
    if let Ok(exe) = env::current_exe() {
        if let Some(parent) = exe.parent() {
            if parent.join("goon.exe").exists() || parent.join("goon-setup.exe").exists() {
                return parent.to_path_buf();
            }
        }
    }
    default_install_dir(machine)
}

fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    }
}

fn is_writable_dir(dir: &Path) -> bool {
    let mut probe = dir.to_path_buf();
    loop {
        if probe.exists() {
            if !probe.is_dir() {
                return false;
            }
            let test = probe.join(format!(".goon-write-test-{}", std::process::id()));
            match fs::write(&test, b"") {
                Ok(_) => {
                    let _ = fs::remove_file(&test);
                    return true;
                }
                Err(_) => return false,
            }
        }
        match probe.parent() {
            Some(parent) if parent != probe => probe = parent.to_path_buf(),
            _ => return false,
        }
    }
}

fn is_elevated() -> bool {
    Command::new("net")
        .arg("session")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn win_quote(value: &str) -> String {
    if value.is_empty() {
        return "\"\"".to_string();
    }
    if value.contains(' ') || value.contains('\t') || value.contains('"') {
        format!("\"{}\"", value.replace('"', "\\\""))
    } else {
        value.to_string()
    }
}

fn effective_args(cfg: &Config, dir: &Path) -> Vec<String> {
    let mut args = vec!["--dir".to_string(), dir.to_string_lossy().to_string()];
    if cfg.silent {
        args.push("--silent".to_string());
    }
    if cfg.machine {
        args.push("--machine".to_string());
    }
    if cfg.uninstall {
        args.push("--uninstall".to_string());
    }
    if cfg.add_path {
        args.push("--path".to_string());
    }
    if cfg.start_menu {
        args.push("--startmenu".to_string());
    }
    if cfg.desktop {
        args.push("--desktop".to_string());
    }
    if cfg.no_update_check {
        args.push("--no-update-check".to_string());
    }
    if !cfg.associate {
        args.push("--no-associate".to_string());
    }
    args
}

fn relaunch_elevated(args: Vec<String>) -> Result<i32, String> {
    let exe = env::current_exe().map_err(|e| format!("cannot locate this installer: {e}"))?;
    let joined = args
        .iter()
        .map(|a| win_quote(a))
        .collect::<Vec<_>>()
        .join(" ");
    let script = format!(
        "$ErrorActionPreference='Stop'; \
         $exe={exe}; \
         $arg={arg}; \
         try {{ $p=Start-Process -Verb RunAs -Wait -PassThru -FilePath $exe -ArgumentList $arg; exit $p.ExitCode }} \
         catch {{ Write-Error $_; exit 1 }}",
        exe = ps_quote(exe.to_string_lossy().as_ref()),
        arg = ps_quote(&joined)
    );
    let status = Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .status()
        .map_err(|e| format!("failed to request administrator rights: {e}"))?;
    if status.success() {
        Ok(0)
    } else {
        Err("installation was cancelled or the elevated process failed".to_string())
    }
}

fn read_line() -> String {
    let mut s = String::new();
    let _ = io::stdin().read_line(&mut s);
    s.trim().to_string()
}

fn flush() {
    let _ = io::stdout().flush();
}

fn ask(prompt: &str, default_yes: bool) -> bool {
    print!("{prompt}");
    flush();
    let ans = read_line().to_lowercase();
    if ans.is_empty() {
        return default_yes;
    }
    !matches!(ans.as_str(), "n" | "no")
}

fn pause() {
    print!("Press Enter to exit...");
    flush();
    let _ = read_line();
}

fn print_help() {
    println!("GOON Setup");
    println!("  goon-setup.exe [options]");
    println!("  --gui            Open the graphical installer written in GOON (default)");
    println!("  --dir <path>     Install directory");
    println!(
        "                   default: %LOCALAPPDATA%\\Goon, or %ProgramFiles%\\Goon with --machine"
    );
    println!("  --path           Add GOON to PATH (system PATH with --machine)");
    println!("  --startmenu      Create Start Menu shortcuts");
    println!("  --desktop        Create Desktop shortcut");
    println!("  --all            Enable path + startmenu + desktop");
    println!("  --associate      Open .goon files with GOON (default)");
    println!("  --no-associate   Leave the .goon association alone");
    println!("  --machine        Install for all users: %ProgramFiles%\\Goon, system PATH (HKLM),");
    println!("                   common Start Menu and Public Desktop; requests UAC elevation");
    println!("  --no-update-check  Do not schedule the daily GitHub update check");
    println!("  --silent         No prompts");
    println!("  --uninstall      Uninstall (add --machine to also remove the system PATH entry)");
}

fn launch_gui_installer(no_update_check: bool, associate: bool) -> Result<i32, String> {
    let temp = env::temp_dir().join(format!("goon-setup-gui-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp);
    install_payload(&temp)?;

    let goon = temp.join("goon.exe");
    let script = temp.join("install.goon");
    if !goon.exists() || !script.exists() {
        let _ = fs::remove_dir_all(&temp);
        return Err("the embedded graphical installer is missing".to_string());
    }

    let setup = env::current_exe().map_err(|e| format!("cannot locate this installer: {e}"))?;
    let mut command = Command::new(&goon);
    command
        .arg(&script)
        .current_dir(&temp)
        .env("GOON_SETUP", &setup)
        .env("GOON_VERSION", VERSION);
    if no_update_check {
        command.env("GOON_NO_UPDATE_CHECK", "1");
    }
    if !associate {
        command.env("GOON_NO_ASSOCIATE", "1");
    }
    let status = command
        .status()
        .map_err(|e| format!("cannot start the graphical installer: {e}"))?;

    let _ = fs::remove_dir_all(&temp);
    Ok(status.code().unwrap_or(0))
}

fn install_payload(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("create dir {}: {e}", dir.display()))?;
    let mut i = 0usize;
    let count = read_u32(PAYLOAD, &mut i)? as usize;
    for _ in 0..count {
        let name_len = read_u32(PAYLOAD, &mut i)? as usize;
        let name = read_str(PAYLOAD, &mut i, name_len)?;
        let data_len = read_u64(PAYLOAD, &mut i)? as usize;
        let data = read_bytes(PAYLOAD, &mut i, data_len)?;
        let out = dir.join(name.replace('/', "\\"));
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&out, data).map_err(|e| format!("write {}: {e}", out.display()))?;
    }
    Ok(())
}

fn read_u32(buf: &[u8], i: &mut usize) -> Result<u32, String> {
    if *i + 4 > buf.len() {
        return Err("corrupt payload".into());
    }
    let v = u32::from_le_bytes(buf[*i..*i + 4].try_into().unwrap());
    *i += 4;
    Ok(v)
}

fn read_u64(buf: &[u8], i: &mut usize) -> Result<u64, String> {
    if *i + 8 > buf.len() {
        return Err("corrupt payload".into());
    }
    let v = u64::from_le_bytes(buf[*i..*i + 8].try_into().unwrap());
    *i += 8;
    Ok(v)
}

fn read_str(buf: &[u8], i: &mut usize, len: usize) -> Result<String, String> {
    let bytes = read_bytes(buf, i, len)?;
    String::from_utf8(bytes.to_vec()).map_err(|_| "corrupt payload name".into())
}

fn read_bytes<'a>(buf: &'a [u8], i: &mut usize, len: usize) -> Result<&'a [u8], String> {
    if *i + len > buf.len() {
        return Err("corrupt payload".into());
    }
    let v = &buf[*i..*i + len];
    *i += len;
    Ok(v)
}

fn add_to_path(dir: &Path) -> Result<(), String> {
    let dir_s = dir.to_string_lossy().to_string();
    let ps = format!(
        "$d='{}'; $p=[Environment]::GetEnvironmentVariable('Path','User'); if(-not $p){{$p=''}}; $parts=$p.Split(';') | Where-Object {{$_}}; if($parts -notcontains $d){{ [Environment]::SetEnvironmentVariable('Path',(($parts + $d) -join ';'),'User'); 'ok' }} else {{ 'ok' }}",
        dir_s.replace("'", "''")
    );
    run_powershell(&ps)
}

fn remove_from_path(dir: &Path) -> Result<(), String> {
    let dir_s = dir.to_string_lossy().to_string();
    let ps = format!(
        "$d='{}'; $p=[Environment]::GetEnvironmentVariable('Path','User'); if($p){{ $parts=$p.Split(';') | Where-Object {{$_ -and $_ -ne $d}}; [Environment]::SetEnvironmentVariable('Path',($parts -join ';'),'User') }}; 'ok'",
        dir_s.replace("'", "''")
    );
    run_powershell(&ps)
}

fn add_to_machine_path(dir: &Path) -> Result<(), String> {
    let d = ps_quote(dir.to_string_lossy().as_ref());
    let ps = format!(
        r#"
$d={d};
$key=$null;
try {{ $key=[Microsoft.Win32.Registry]::LocalMachine.OpenSubKey('SYSTEM\CurrentControlSet\Control\Session Manager\Environment',$true) }}
catch {{ throw 'cannot open the system environment registry key (administrator rights required)' }}
if(-not $key){{ throw 'cannot open the system environment registry key (administrator rights required)' }}
$cur=$key.GetValue('Path','',[Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames);
if($null -eq $cur){{ $cur='' }}
$parts=@($cur.Split(';') | Where-Object {{ $_ }});
if($parts -notcontains $d){{
  $new=(($parts + $d) -join ';');
  $key.SetValue('Path',$new,[Microsoft.Win32.RegistryValueKind]::ExpandString);
  {broadcast}
}}
$key.Close();
'ok'
"#,
        d = d,
        broadcast = BROADCAST_ENV
    );
    run_powershell(&ps)
}

fn remove_from_machine_path(dir: &Path) -> Result<(), String> {
    let d = ps_quote(dir.to_string_lossy().as_ref());
    let ps = format!(
        r#"
$d={d};
$key=[Microsoft.Win32.Registry]::LocalMachine.OpenSubKey('SYSTEM\CurrentControlSet\Control\Session Manager\Environment',$true);
if($key){{
  $cur=$key.GetValue('Path','',[Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames);
  if($null -eq $cur){{ $cur='' }}
  $parts=@($cur.Split(';') | Where-Object {{ $_ -and $_ -ne $d }});
  $new=($parts -join ';');
  $key.SetValue('Path',$new,[Microsoft.Win32.RegistryValueKind]::ExpandString);
  $key.Close();
  {broadcast}
}}
'ok'
"#,
        d = d,
        broadcast = BROADCAST_ENV
    );
    run_powershell(&ps)
}

fn create_start_menu(dir: &Path, machine: bool) -> Result<(), String> {
    let dir_s = dir.to_string_lossy().replace("'", "''");
    let folder = if machine {
        "Join-Path $env:ProgramData 'Microsoft\\Windows\\Start Menu\\Programs\\Goon'"
    } else {
        "Join-Path $env:APPDATA 'Microsoft\\Windows\\Start Menu\\Programs\\Goon'"
    };
    let scope = if machine { " --machine" } else { "" };
    let ps = format!(
        r#"
$dir='{dir}'; $folder={folder};
New-Item -ItemType Directory -Force -Path $folder | Out-Null;
$w=New-Object -ComObject WScript.Shell;
$s=$w.CreateShortcut((Join-Path $folder 'Goon (REPL).lnk')); $s.TargetPath=(Join-Path $dir 'goon.exe'); $s.WorkingDirectory=$dir; $s.Description='GOON REPL'; $s.Save();
$s2=$w.CreateShortcut((Join-Path $folder 'Goon Folder.lnk')); $s2.TargetPath=$dir; $s2.Description='Open GOON folder'; $s2.Save();
$s3=$w.CreateShortcut((Join-Path $folder 'Uninstall Goon.lnk')); $s3.TargetPath=(Join-Path $dir 'goon-setup.exe'); $s3.Arguments='--uninstall{scope} --dir "'+$dir+'"'; $s3.WorkingDirectory=$dir; $s3.Description='Uninstall GOON'; $s3.Save();
'ok'
"#,
        dir = dir_s,
        folder = folder,
        scope = scope
    );
    run_powershell(&ps)
}

fn create_desktop_shortcut(dir: &Path, machine: bool) -> Result<(), String> {
    let dir_s = dir.to_string_lossy().replace("'", "''");
    let desktop = if machine {
        "Join-Path $env:PUBLIC 'Desktop'"
    } else {
        "[Environment]::GetFolderPath('Desktop')"
    };
    let ps = format!(
        r#"
$dir='{dir}'; $desktop={desktop};
$w=New-Object -ComObject WScript.Shell;
$s=$w.CreateShortcut((Join-Path $desktop 'Goon.lnk')); $s.TargetPath=(Join-Path $dir 'goon.exe'); $s.WorkingDirectory=$dir; $s.Description='GOON language'; $s.Save();
'ok'
"#,
        dir = dir_s,
        desktop = desktop
    );
    run_powershell(&ps)
}

fn association_install_script(dir: &Path, machine: bool) -> String {
    let key = if machine {
        r"HKLM:\Software\Classes"
    } else {
        r"HKCU:\Software\Classes"
    };
    let exe = dir.join("goon.exe").to_string_lossy().to_string();
    format!(
        r#"
$ErrorActionPreference='Stop'
$key={key}
$exe={exe}
$progid='Goon.Script'
$cmd='"' + $exe + '" "%1"'
New-Item -Force -Path "$key\.goon\OpenWithProgids" | Out-Null
Set-Item -Path "$key\.goon" -Value $progid
New-ItemProperty -Force -Path "$key\.goon\OpenWithProgids" -Name $progid -Value ([byte[]]@()) -PropertyType None | Out-Null
New-Item -Force -Path "$key\$progid" | Out-Null
New-ItemProperty -Force -Path "$key\$progid" -Name 'FriendlyTypeName' -Value 'GOON Script' | Out-Null
New-Item -Force -Path "$key\$progid\DefaultIcon" | Out-Null
Set-Item -Path "$key\$progid\DefaultIcon" -Value ($exe + ',0')
New-Item -Force -Path "$key\$progid\shell\open\command" | Out-Null
Set-Item -Path "$key\$progid\shell\open\command" -Value $cmd
New-Item -Force -Path "$key\Applications\goon.exe\SupportedTypes\.goon" | Out-Null
Set-ItemProperty -Path "$key\Applications\goon.exe\SupportedTypes\.goon" -Name '(default)' -Value ''
New-ItemProperty -Force -Path "$key\Applications\goon.exe" -Name 'FriendlyAppName' -Value 'GOON' | Out-Null
New-Item -Force -Path "$key\Applications\goon.exe\shell\open\command" | Out-Null
Set-Item -Path "$key\Applications\goon.exe\shell\open\command" -Value $cmd
{notify}
'ok'
"#,
        key = ps_quote(key),
        exe = ps_quote(&exe),
        notify = SHELL_NOTIFY
    )
}

fn association_remove_script(dir: &Path, machine: bool) -> String {
    let (hive, base) = if machine {
        ("LocalMachine", r"Software\Classes")
    } else {
        ("CurrentUser", r"Software\Classes")
    };
    let key = if machine {
        r"HKLM:\Software\Classes"
    } else {
        r"HKCU:\Software\Classes"
    };
    let exe = dir.join("goon.exe").to_string_lossy().to_string();
    format!(
        r#"
$ErrorActionPreference='SilentlyContinue'
$key={key}
$hive=[Microsoft.Win32.Registry]::{hive}
$base={base}
$exe={exe}
$progid='Goon.Script'
$cmd='"' + $exe + '" "%1"'
$ours=(Get-ItemProperty -Path "$key\$progid\shell\open\command" -Name '(default)').'(default)'
if($ours -and ($ours.Trim() -ieq $cmd)){{
  Remove-Item -Recurse -Force "$key\$progid"
  Remove-ItemProperty -Path "$key\.goon\OpenWithProgids" -Name $progid
  $ext=(Get-ItemProperty -Path "$key\.goon" -Name '(default)').'(default)'
  if($ext -ieq $progid){{
    $sk=$hive.OpenSubKey("$base\.goon",$true)
    if($sk){{ $sk.DeleteValue('',$false); $sk.Close() }}
  }}
  $owp=$hive.OpenSubKey("$base\.goon\OpenWithProgids",$true)
  if($owp){{
    if($owp.ValueCount -eq 0 -and $owp.SubKeyCount -eq 0){{
      $owp.Close()
      Remove-Item -Recurse -Force "$key\.goon\OpenWithProgids"
    }} else {{ $owp.Close() }}
  }}
  $extkey=$hive.OpenSubKey("$base\.goon",$true)
  if($extkey){{
    if($extkey.ValueCount -eq 0 -and $extkey.SubKeyCount -eq 0){{
      $extkey.Close()
      Remove-Item -Recurse -Force "$key\.goon"
    }} else {{ $extkey.Close() }}
  }}
}}
$app=(Get-ItemProperty -Path "$key\Applications\goon.exe\shell\open\command" -Name '(default)').'(default)'
if($app -and ($app.Trim() -ieq $cmd)){{
  Remove-Item -Recurse -Force "$key\Applications\goon.exe"
}}
{notify}
'ok'
"#,
        key = ps_quote(key),
        hive = hive,
        base = ps_quote(base),
        exe = ps_quote(&exe),
        notify = SHELL_NOTIFY
    )
}

fn apply_file_association(dir: &Path, machine: bool) -> Result<(), String> {
    run_powershell(&association_install_script(dir, machine))
}

fn remove_file_association(dir: &Path, machine: bool) -> Result<(), String> {
    run_powershell(&association_remove_script(dir, machine))
}

fn schedule_update_check(dir: &Path) -> Result<(), String> {
    let goon = dir.join("goon.exe");
    let script = dir.join("update.goon");
    if !goon.exists() {
        return Err(format!("{} is missing", goon.display()));
    }
    if !script.exists() {
        return Err(format!("{} is missing", script.display()));
    }

    // Run through PowerShell with a hidden window so the daily task does not
    // flash a console on the user's desktop.
    let command_line = format!(
        "-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -Command \"& '{}' '{}' --quiet\"",
        goon.display(),
        script.display()
    );
    let ps = format!(
        r#"
$ErrorActionPreference='Stop'
$action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument {argument}
$trigger = New-ScheduledTaskTrigger -Daily -At 9am
$settings = New-ScheduledTaskSettingsSet -StartWhenAvailable -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Minutes 10)
Register-ScheduledTask -TaskName 'Goon Update Check' -Action $action -Trigger $trigger -Settings $settings -Description 'Checks GitHub for a new GOON release every day.' -Force | Out-Null
'ok'
"#,
        argument = ps_quote(&command_line)
    );

    if run_powershell(&ps).is_ok() {
        return Ok(());
    }

    // Fallback for systems without the ScheduledTasks module (Windows 7/8).
    let task_cmd = format!(
        "powershell.exe -NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -Command \"& '{}' '{}' --quiet\"",
        goon.display(),
        script.display()
    );
    let fallback = format!(
        "schtasks /Create /F /TN 'Goon Update Check' /TR {} /SC DAILY /ST 09:00 | Out-Null; 'ok'",
        ps_quote(&task_cmd)
    );
    run_powershell(&fallback)
}

fn remove_update_check() -> Result<(), String> {
    let ps = r#"
$ErrorActionPreference='SilentlyContinue'
Unregister-ScheduledTask -TaskName 'Goon Update Check' -Confirm:$false | Out-Null
schtasks /Delete /TN "Goon Update Check" /F 2>$null | Out-Null
'ok'
"#;
    run_powershell(ps)
}

fn remove_update_state() {
    if let Ok(local) = env::var("LOCALAPPDATA") {
        let _ = fs::remove_file(PathBuf::from(local).join("Goon").join("update-state.json"));
    }
}

fn remove_shortcuts() -> Result<(), String> {
    let ps = r#"
$folders=@(
  (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Goon'),
  (Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs\Goon')
);
foreach($folder in $folders){ if(Test-Path $folder){ try { Remove-Item -Recurse -Force $folder -ErrorAction Stop } catch {} } }
$desktops=@([Environment]::GetFolderPath('Desktop'), (Join-Path $env:PUBLIC 'Desktop'));
foreach($desktop in $desktops){ if($desktop){ $lnk=Join-Path $desktop 'Goon.lnk'; if(Test-Path $lnk){ try { Remove-Item -Force $lnk -ErrorAction Stop } catch {} } } }
'ok'
"#;
    run_powershell(ps)
}

fn remove_command_shim() {
    if let Ok(local) = env::var("LOCALAPPDATA") {
        let shim = PathBuf::from(local)
            .join("Microsoft")
            .join("WindowsApps")
            .join("goon.cmd");
        if let Ok(content) = fs::read_to_string(&shim) {
            if content.contains(r"Goon\goon.exe") || content.contains("Goon/goon.exe") {
                let _ = fs::remove_file(&shim);
            }
        }
    }
}

fn run_powershell(script: &str) -> Result<(), String> {
    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .output()
        .map_err(|e| format!("failed to run powershell: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let mut msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if msg.is_empty() {
        msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
    }
    if msg.is_empty() {
        msg = format!("powershell exited with {}", out.status);
    }
    Err(msg)
}

fn do_uninstall(dir: &Path, silent: bool, machine: bool) -> Result<i32, String> {
    println!("  Uninstalling from {}", dir.display());
    remove_from_path(dir)?;
    println!("  [ok] Removed user PATH entry (if present)");

    if is_elevated() {
        match remove_from_machine_path(dir) {
            Ok(()) => println!("  [ok] Removed system PATH entry (if present)"),
            Err(e) => println!("  [warn] could not update the system PATH: {e}"),
        }
    } else if machine {
        println!("  [warn] system PATH was not modified (administrator rights required)");
    }

    let _ = remove_shortcuts();
    remove_command_shim();
    match remove_file_association(dir, false) {
        Ok(()) => println!("  [ok] Removed the .goon association (user)"),
        Err(e) => println!("  [warn] could not remove the .goon association: {e}"),
    }
    if is_elevated() || machine {
        match remove_file_association(dir, true) {
            Ok(()) => println!("  [ok] Removed the .goon association (all users)"),
            Err(e) => println!("  [warn] could not remove the all-users .goon association: {e}"),
        }
    }
    match remove_update_check() {
        Ok(()) => println!("  [ok] Removed the daily update check"),
        Err(e) => println!("  [warn] could not remove the daily update check: {e}"),
    }
    remove_update_state();

    if dir.exists() {
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue,
            };
            let p = entry.path();
            if p.is_dir() {
                let _ = fs::remove_dir_all(&p);
            } else {
                let _ = fs::remove_file(&p);
            }
        }
        let _ = fs::remove_dir(dir);
    }

    if dir.exists() {
        schedule_self_delete(dir);
        println!("  [ok] Uninstalled (the remaining files are removed in a moment).");
    } else {
        println!("  [ok] Uninstalled.");
    }
    if !silent {
        pause();
    }
    Ok(0)
}

fn schedule_self_delete(dir: &Path) {
    let script = format!(
        "Start-Sleep -Seconds 2; Remove-Item -LiteralPath {} -Recurse -Force -ErrorAction SilentlyContinue",
        ps_quote(dir.to_string_lossy().as_ref())
    );
    let _ = Command::new("powershell")
        .args([
            "-NoProfile",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn association_script_registers_the_progid() {
        let script = association_install_script(Path::new(r"C:\Program Files\Goon"), true);
        assert!(script.contains(r"HKLM:\Software\Classes"));
        assert!(script.contains(r"$exe='C:\Program Files\Goon\goon.exe'"));
        assert!(script.contains(r"$progid='Goon.Script'"));
        assert!(script.contains(r"OpenWithProgids"));
        assert!(script.contains(r"Applications\goon.exe\SupportedTypes\.goon"));
        assert!(script.contains("$cmd='\"' + $exe + '\" \"%1\"'"));
        assert!(script.contains("SHChangeNotify"));
    }

    #[test]
    fn association_script_uses_the_user_hive_by_default() {
        let script = association_install_script(Path::new(r"C:\Goon"), false);
        assert!(script.contains(r"HKCU:\Software\Classes"));
        assert!(!script.contains("HKLM"));
    }

    #[test]
    fn association_removal_only_touches_our_command() {
        let script = association_remove_script(Path::new(r"C:\Goon"), false);
        assert!(script.contains(r"$exe='C:\Goon\goon.exe'"));
        assert!(script.contains("-ieq $cmd"));
        assert!(script.contains(r"$ext -ieq $progid"));
        assert!(script.contains("DeleteValue"));
        assert!(script.contains("Get-ItemProperty"));
    }
}
