//! Native Nothing OS Setup & Uninstall backend.
//!
//! When the binary is named `*-Setup*.exe` (or started with `--setup` /
//! `--uninstall`), UniRGB boots into a frameless Nothing OS wizard instead of
//! classic Win32 grey installer dialogs. Zero background services, zero admin
//! UAC prompt (clean per-user install in `%LOCALAPPDATA%\Programs\UniRGB`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(target_os = "windows")]
const BIN_NAME: &str = "UniRGB.exe";
#[cfg(not(target_os = "windows"))]
const BIN_NAME: &str = "unirgb";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LaunchMode {
    App,
    Setup,
    Uninstall,
}

pub fn detect_launch_mode() -> LaunchMode {
    let args: Vec<String> = std::env::args().collect();
    let exe_stem = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()));
    detect_mode_from(&args, exe_stem.as_deref())
}

pub fn detect_mode_from(args: &[String], exe_stem: Option<&str>) -> LaunchMode {
    if args.iter().any(|a| a == "--uninstall") {
        return LaunchMode::Uninstall;
    }
    if args.iter().any(|a| a == "--app" || a == "--portable" || a == "--minimized") {
        return LaunchMode::App;
    }
    if args.iter().any(|a| a == "--setup") {
        return LaunchMode::Setup;
    }
    if let Some(stem) = exe_stem {
        let lower = stem.to_ascii_lowercase();
        if lower.contains("setup") || lower.contains("install") {
            return LaunchMode::Setup;
        }
    }
    LaunchMode::App
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallDefaults {
    pub install_dir: String,
    pub exe_size_bytes: u64,
    pub existing_install: bool,
    pub version: String,
    pub platform: &'static str,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallOptions {
    pub install_dir: String,
    pub desktop_shortcut: bool,
    pub start_menu_shortcut: bool,
    pub autostart: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub exe_path: String,
}

fn default_install_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("C:\\Users\\Public"));
        base.join("Programs").join("UniRGB")
    }
    #[cfg(not(target_os = "windows"))]
    {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        home.join(".local").join("share").join("UniRGB")
    }
}

pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Wraps a script so PowerShell reports a clean result: no CLIXML progress
/// records on stderr, an explicit `exit 0` on success (otherwise the `$?` of
/// the last cmdlet — e.g. a harmless failed `Remove-ItemProperty` — leaks out
/// as exit code 1, which broke v0.4.0's installer), UTF-8 error text on failure.
pub fn wrap_ps(script: &str) -> String {
    format!(
        "$ProgressPreference = 'SilentlyContinue'\n[Console]::OutputEncoding = [Text.Encoding]::UTF8\ntry {{\n{script}\n}} catch {{\n  [Console]::Error.WriteLine($_.Exception.Message)\n  exit 1\n}}\nexit 0\n"
    )
}

#[cfg(any(target_os = "windows", test))]
pub fn encode_ps_utf16le(script: &str) -> String {
    let bytes: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    base64_encode(&bytes)
}

fn same_path(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => a == b,
    }
}

#[tauri::command]
pub fn get_install_defaults() -> InstallDefaults {
    let dir = default_install_dir();
    let exe_size_bytes = std::env::current_exe()
        .ok()
        .and_then(|p| fs::metadata(p).ok())
        .map(|m| m.len())
        .unwrap_or(3_100_000);
    let existing_install = dir.join(BIN_NAME).exists();
    InstallDefaults {
        install_dir: dir.to_string_lossy().into_owned(),
        exe_size_bytes,
        existing_install,
        version: env!("CARGO_PKG_VERSION").to_string(),
        platform: if cfg!(target_os = "windows") { "windows" } else { "linux" },
    }
}

#[tauri::command]
pub fn perform_install(opts: InstallOptions) -> Result<InstallResult, String> {
    let raw_dir = opts.install_dir.trim();
    if raw_dir.is_empty() {
        return Err("Укажите папку установки".into());
    }
    let target_dir = PathBuf::from(raw_dir);
    fs::create_dir_all(&target_dir)
        .map_err(|e| format!("Не удалось создать папку {}: {e}", target_dir.display()))?;

    let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let target_exe = target_dir.join(BIN_NAME);

    #[cfg(target_os = "windows")]
    {
        if !same_path(&current_exe, &target_exe) {
            if target_exe.exists() {
                let _ = Command::new("taskkill")
                    .args(["/F", "/IM", BIN_NAME])
                    .creation_flags(CREATE_NO_WINDOW)
                    .status();
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
            fs::copy(&current_exe, &target_exe).map_err(|e| {
                format!("Не удалось записать файл {}: {e}", target_exe.display())
            })?;
        }

        let size_kb = fs::metadata(&target_exe)
            .map(|m| (m.len() / 1024).max(1))
            .unwrap_or(3000);

        let ps_script = r#"
$ErrorActionPreference = 'Stop'
$ws = New-Object -ComObject WScript.Shell

$deskLink = Join-Path ([Environment]::GetFolderPath('Desktop')) 'UniRGB.lnk'
if ($env:UNIRGB_DESKTOP -eq '1') {
  $s = $ws.CreateShortcut($deskLink)
  $s.TargetPath = $env:UNIRGB_EXE
  $s.Arguments = '--app'
  $s.WorkingDirectory = $env:UNIRGB_DIR
  $s.IconLocation = "$($env:UNIRGB_EXE),0"
  $s.Description = 'UniRGB'
  $s.Save()
} elseif (Test-Path -LiteralPath $deskLink) {
  Remove-Item -LiteralPath $deskLink -Force
}

$progDir = Join-Path ([Environment]::GetFolderPath('Programs')) 'UniRGB'
if ($env:UNIRGB_STARTMENU -eq '1') {
  New-Item -ItemType Directory -Force -Path $progDir | Out-Null
  $s = $ws.CreateShortcut((Join-Path $progDir 'UniRGB.lnk'))
  $s.TargetPath = $env:UNIRGB_EXE
  $s.Arguments = '--app'
  $s.WorkingDirectory = $env:UNIRGB_DIR
  $s.IconLocation = "$($env:UNIRGB_EXE),0"
  $s.Description = 'UniRGB'
  $s.Save()

  $u = $ws.CreateShortcut((Join-Path $progDir 'Uninstall UniRGB.lnk'))
  $u.TargetPath = $env:UNIRGB_EXE
  $u.Arguments = '--uninstall'
  $u.WorkingDirectory = $env:UNIRGB_DIR
  $u.IconLocation = "$($env:UNIRGB_EXE),0"
  $u.Save()
}

$uninstKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\UniRGB'
New-Item -Path $uninstKey -Force | Out-Null
Set-ItemProperty -Path $uninstKey -Name 'DisplayName' -Value 'UniRGB'
Set-ItemProperty -Path $uninstKey -Name 'DisplayVersion' -Value $env:UNIRGB_VERSION
Set-ItemProperty -Path $uninstKey -Name 'Publisher' -Value 'curesadrain'
Set-ItemProperty -Path $uninstKey -Name 'DisplayIcon' -Value "$($env:UNIRGB_EXE),0"
Set-ItemProperty -Path $uninstKey -Name 'InstallLocation' -Value $env:UNIRGB_DIR
Set-ItemProperty -Path $uninstKey -Name 'UninstallString' -Value "`"$($env:UNIRGB_EXE)`" --uninstall"
Set-ItemProperty -Path $uninstKey -Name 'QuietUninstallString' -Value "`"$($env:UNIRGB_EXE)`" --uninstall"
Set-ItemProperty -Path $uninstKey -Name 'NoModify' -Type DWord -Value 1
Set-ItemProperty -Path $uninstKey -Name 'NoRepair' -Type DWord -Value 1
Set-ItemProperty -Path $uninstKey -Name 'EstimatedSize' -Type DWord -Value ([int]$env:UNIRGB_SIZE_KB)

$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
if ($env:UNIRGB_AUTOSTART -eq '1') {
  New-Item -Path $runKey -Force | Out-Null
  Set-ItemProperty -Path $runKey -Name 'UniRGB' -Value "`"$($env:UNIRGB_EXE)`" --minimized"
} else {
  Remove-ItemProperty -Path $runKey -Name 'UniRGB' -ErrorAction SilentlyContinue
}
"#;

        let out = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-EncodedCommand",
                &encode_ps_utf16le(&wrap_ps(ps_script)),
            ])
            .env("UNIRGB_DIR", &target_dir)
            .env("UNIRGB_EXE", &target_exe)
            .env("UNIRGB_DESKTOP", if opts.desktop_shortcut { "1" } else { "0" })
            .env("UNIRGB_STARTMENU", if opts.start_menu_shortcut { "1" } else { "0" })
            .env("UNIRGB_AUTOSTART", if opts.autostart { "1" } else { "0" })
            .env("UNIRGB_VERSION", env!("CARGO_PKG_VERSION"))
            .env("UNIRGB_SIZE_KB", size_kb.to_string())
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Ошибка запуска PowerShell: {e}"))?;

        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            let err = err.trim();
            return Err(if err.is_empty() {
                format!("Ошибка регистрации ярлыков/реестра (код {:?})", out.status.code())
            } else {
                format!("Ошибка регистрации ярлыков/реестра: {err}")
            });
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        if !same_path(&current_exe, &target_exe) {
            fs::copy(&current_exe, &target_exe)
                .map_err(|e| format!("Не удалось скопировать бинарник: {e}"))?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&target_exe, fs::Permissions::from_mode(0o755));
        }
        if opts.start_menu_shortcut {
            if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
                let apps = home.join(".local/share/applications");
                let _ = fs::create_dir_all(&apps);
                let desktop_entry = format!(
                    "[Desktop Entry]\nType=Application\nName=UniRGB\nComment=Управление всей RGB-подсветкой ПК\nExec=\"{}\" --app\nTerminal=false\nCategories=Utility;Settings;\n",
                    target_exe.display()
                );
                let _ = fs::write(apps.join("unirgb.desktop"), desktop_entry);
            }
        }
        let _ = (opts.desktop_shortcut, opts.autostart);
    }

    Ok(InstallResult {
        exe_path: target_exe.to_string_lossy().into_owned(),
    })
}

#[tauri::command]
pub fn finish_install(
    app: AppHandle,
    launch: bool,
    exe_path: Option<String>,
    portable: bool,
) -> Result<(), String> {
    if portable {
        let cur = std::env::current_exe().map_err(|e| e.to_string())?;
        Command::new(cur)
            .arg("--portable")
            .spawn()
            .map_err(|e| e.to_string())?;
    } else if launch {
        if let Some(p) = exe_path {
            Command::new(p)
                .arg("--app")
                .spawn()
                .map_err(|e| e.to_string())?;
        }
    }
    app.exit(0);
    Ok(())
}

#[tauri::command]
pub async fn perform_uninstall(app: AppHandle, remove_data: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || uninstall_blocking(&app, remove_data))
        .await
        .map_err(|e| e.to_string())?
}

fn uninstall_blocking(app: &AppHandle, remove_data: bool) -> Result<(), String> {
    // Close any running UniRGB (not us) so it releases its OpenRGB child.
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Get-Process UniRGB -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne [int]$env:UNIRGB_SELF } | Stop-Process -Force",
            ])
            .env("UNIRGB_SELF", std::process::id().to_string())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    // OpenRGB service + files (one UAC prompt). PawnIO is a shared driver and stays.
    let _ = crate::components::remove_all();

    if remove_data {
        if let Ok(cfg_dir) = app.path().app_config_dir() {
            let _ = fs::remove_dir_all(cfg_dir);
        }
    }

    #[cfg(target_os = "windows")]
    {
        let ps_cleanup = r#"
$ErrorActionPreference = 'SilentlyContinue'
$deskLink = Join-Path ([Environment]::GetFolderPath('Desktop')) 'UniRGB.lnk'
if (Test-Path -LiteralPath $deskLink) { Remove-Item -LiteralPath $deskLink -Force }
$progDir = Join-Path ([Environment]::GetFolderPath('Programs')) 'UniRGB'
if (Test-Path -LiteralPath $progDir) { Remove-Item -LiteralPath $progDir -Recurse -Force }
Remove-Item -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\UniRGB' -Recurse -Force
Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'UniRGB'
Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'unirgb'
"#;
        let _ = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-EncodedCommand",
                &encode_ps_utf16le(&wrap_ps(ps_cleanup)),
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status();

        if let Ok(cur_exe) = std::env::current_exe() {
            if let Some(dir) = cur_exe.parent() {
                let ps_self_del = r#"
$ErrorActionPreference = 'SilentlyContinue'
Start-Sleep -Milliseconds 1200
Remove-Item -LiteralPath $env:UNIRGB_EXE -Force
if ((Split-Path -Leaf $env:UNIRGB_DIR) -ieq 'UniRGB') {
  $rem = Get-ChildItem -LiteralPath $env:UNIRGB_DIR -Force | Measure-Object
  if ($rem.Count -eq 0) {
    Remove-Item -LiteralPath $env:UNIRGB_DIR -Force
  }
}
"#;
                let _ = Command::new("powershell.exe")
                    .args([
                        "-NoProfile",
                        "-NonInteractive",
                        "-ExecutionPolicy",
                        "Bypass",
                        "-EncodedCommand",
                        &encode_ps_utf16le(&wrap_ps(ps_self_del)),
                    ])
                    .env("UNIRGB_EXE", &cur_exe)
                    .env("UNIRGB_DIR", dir)
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn();
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            let _ = fs::remove_file(home.join(".local/share/applications/unirgb.desktop"));
        }
        if let Ok(cur_exe) = std::env::current_exe() {
            let _ = fs::remove_file(cur_exe);
        }
    }

    Ok(())
}

#[tauri::command]
pub fn close_window(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
pub fn drag_window(window: tauri::WebviewWindow) {
    let _ = window.start_dragging();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_detection() {
        assert_eq!(
            detect_mode_from(&["unirgb.exe".into()], Some("UniRGB_0.1.0_Windows_x64_Setup")),
            LaunchMode::Setup
        );
        assert_eq!(
            detect_mode_from(&["unirgb.exe".into()], Some("UniRGB_0.1.0_Windows_x64_Portable")),
            LaunchMode::App
        );
        assert_eq!(
            detect_mode_from(
                &["unirgb-setup.exe".into(), "--portable".into()],
                Some("unirgb-setup")
            ),
            LaunchMode::App
        );
        assert_eq!(
            detect_mode_from(&["UniRGB.exe".into(), "--uninstall".into()], Some("UniRGB")),
            LaunchMode::Uninstall
        );
    }

    #[test]
    fn b64_and_utf16le() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        // "Hi" in UTF-16LE is [0x48, 0x00, 0x69, 0x00] -> "SABpAA=="
        assert_eq!(encode_ps_utf16le("Hi"), "SABpAA==");
        let w = wrap_ps("Remove-ItemProperty x");
        assert!(w.contains("$ProgressPreference = 'SilentlyContinue'"));
        assert!(w.trim_end().ends_with("exit 0"));
    }
}
