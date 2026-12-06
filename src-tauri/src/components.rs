//! Bundled OpenRGB + PawnIO management.
//!
//! The Windows release embeds the OpenRGB SDK server (plus the MSVC runtime
//! it needs) and the official signed PawnIO driver installer, so UniRGB works
//! out of the box:
//!
//! * **Service mode** (recommended): one UAC prompt installs PawnIO and
//!   registers OpenRGB as the `UniRGB-OpenRGB` Windows service running from
//!   `%ProgramFiles%\UniRGB\OpenRGB`. Running as SYSTEM, OpenRGB can reach
//!   SMBus devices (RGB RAM, many motherboards) through PawnIO.
//! * **User mode** (fallback, e.g. Portable or UAC declined): UniRGB starts a
//!   hidden headless OpenRGB in the user's session. USB devices only.
//! * **External**: another OpenRGB already serves the SDK port — we just use it.
//!
//! The same binary also acts as the elevated helper
//! (`--components-install` / `--components-remove`), intercepted before
//! Tauri starts.

use std::fs;
use std::io::{Cursor, Read};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::Core;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const BUNDLED_OPENRGB: &str = env!("UNIRGB_OPENRGB_VERSION");
pub const BUNDLED_PAWNIO: &str = env!("UNIRGB_PAWNIO_VERSION");
pub const SERVICE_NAME: &str = "UniRGB-OpenRGB";
pub const FANS_SERVICE: &str = "UniRGB-Fans";
const FANS_VERSION_FILE: &str = "unirgb-fans-version.txt";
const VERSION_FILE: &str = "unirgb-openrgb-version.txt";
const CODEBERG_LATEST: &str = "https://codeberg.org/api/v1/repos/OpenRGB/OpenRGB/releases/latest";
/// Exit code used when the user declines the UAC prompt.
const EXIT_UAC_CANCELLED: i32 = 1223;

#[cfg(bundled_openrgb)]
static OPENRGB_ZIP: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/vendor/openrgb-win64.zip"));
#[cfg(bundled_fans)]
static FANS_ZIP: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/vendor/fans.zip"));
#[cfg(bundled_openrgb)]
static USBPCAP_SETUP: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/vendor/USBPcapSetup.exe"));
#[cfg(bundled_openrgb)]
static PAWNIO_SETUP: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/vendor/PawnIO_setup.exe"));

/// Whether this build can install/manage OpenRGB itself.
pub const fn supported() -> bool {
    cfg!(bundled_openrgb)
}

// ---------------------------------------------------------------------------
// State shared with the UI
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HostMode {
    /// Not managed: demo, remote host, unsupported build, or still starting.
    None,
    /// Another OpenRGB already serves the SDK port.
    External,
    /// Our Windows service (PawnIO access to RAM / motherboards).
    Service,
    /// Hidden child process in the user session (USB devices only).
    User,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum OpenRgbUpdate {
    Idle,
    Checking,
    UpToDate,
    Available {
        version: String,
        /// `None` = the newer build is the one embedded in UniRGB itself.
        url: Option<String>,
        size: u64,
    },
    Downloading {
        version: String,
        percent: u8,
    },
    Installing {
        version: String,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentsInfo {
    pub supported: bool,
    pub mode: HostMode,
    pub openrgb_version: Option<String>,
    pub bundled_openrgb: String,
    pub bundled_pawnio: String,
    pub pawnio_installed: bool,
    pub service_installed: bool,
    /// The fan-control service is part of this build.
    pub fans_supported: bool,
    pub fans_installed: bool,
    pub fans_running: bool,
    /// Installed fan service is older than the one inside this UniRGB.
    pub fans_outdated: bool,
    /// USBPcap filter driver (learning mode) is installed.
    pub usbpcap_installed: bool,
    pub busy: bool,
    pub update: OpenRgbUpdate,
    pub message: Option<String>,
}

pub struct Components {
    info: Mutex<ComponentsInfo>,
    child: Mutex<Option<Child>>,
}

impl Default for Components {
    fn default() -> Self {
        Components {
            info: Mutex::new(ComponentsInfo {
                supported: supported(),
                mode: HostMode::None,
                openrgb_version: None,
                bundled_openrgb: BUNDLED_OPENRGB.into(),
                bundled_pawnio: BUNDLED_PAWNIO.into(),
                pawnio_installed: false,
                service_installed: false,
                fans_supported: cfg!(bundled_fans),
                fans_installed: false,
                fans_running: false,
                fans_outdated: false,
                usbpcap_installed: false,
                busy: false,
                update: OpenRgbUpdate::Idle,
                message: None,
            }),
            child: Mutex::new(None),
        }
    }
}

impl Components {
    pub fn get(&self) -> ComponentsInfo {
        self.info.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn modify(&self, app: &AppHandle, f: impl FnOnce(&mut ComponentsInfo)) {
        let next = {
            let mut g = self.info.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut g);
            g.clone()
        };
        let _ = app.emit("components", &next);
    }

    fn set_update(&self, app: &AppHandle, update: OpenRgbUpdate) {
        self.modify(app, |i| i.update = update);
    }

    /// Stops the user-mode OpenRGB we spawned (called on exit).
    pub fn shutdown(&self) {
        if let Some(mut c) = self.child.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

// ---------------------------------------------------------------------------
// Versions
// ---------------------------------------------------------------------------

/// `"1.1"` → `([1,1], true)`, `"1.0rc3"` → `([1,0], false)` (pre-release).
fn version_key(v: &str) -> (Vec<u32>, bool) {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let mut nums = Vec::new();
    let mut release = true;
    for part in v.split('.') {
        let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            release = false;
            break;
        }
        nums.push(digits.parse().unwrap_or(0));
        if digits.len() != part.len() {
            release = false;
            break;
        }
    }
    while nums.last() == Some(&0) && nums.len() > 1 {
        nums.pop();
    }
    (nums, release)
}

pub fn version_newer(candidate: &str, current: &str) -> bool {
    let (a, ar) = version_key(candidate);
    let (b, br) = version_key(current);
    if a.is_empty() {
        return false;
    }
    match a.cmp(&b) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => ar && !br,
    }
}

/// Codeberg tags look like `release_1.1` / `release_candidate_1.0rc3`.
pub fn version_from_tag(tag: &str) -> String {
    tag.trim_start_matches("release_candidate_")
        .trim_start_matches("release_")
        .to_string()
}

// ---------------------------------------------------------------------------
// Paths & probes
// ---------------------------------------------------------------------------

fn env_dir(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(fallback))
}

/// Admin-only location used by the service.
pub fn service_dir() -> PathBuf {
    env_dir("ProgramFiles", "C:\\Program Files").join("UniRGB").join("OpenRGB")
}

/// Admin-only location of the fan service.
pub fn fans_dir() -> PathBuf {
    env_dir("ProgramFiles", "C:\\Program Files").join("UniRGB").join("Fans")
}

fn fans_version() -> Option<String> {
    fs::read_to_string(fans_dir().join(FANS_VERSION_FILE)).ok().map(|s| s.trim().to_string())
}

/// Per-user copy for the unelevated fallback.
pub fn user_dir() -> PathBuf {
    env_dir("LOCALAPPDATA", "C:\\Users\\Public").join("UniRGB").join("OpenRGB")
}

fn user_config_dir() -> PathBuf {
    env_dir("LOCALAPPDATA", "C:\\Users\\Public").join("UniRGB").join("OpenRGB-config")
}

fn read_version(dir: &Path) -> Option<String> {
    if !dir.join("OpenRGB.exe").exists() {
        return None;
    }
    fs::read_to_string(dir.join(VERSION_FILE)).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn is_local_host(host: &str) -> bool {
    matches!(host.trim(), "127.0.0.1" | "localhost" | "::1" | "0.0.0.0")
}

pub fn port_open(host: &str, port: u16) -> bool {
    let addrs: Vec<SocketAddr> = match (host, port).to_socket_addrs() {
        Ok(a) => a.collect(),
        Err(_) => return false,
    };
    addrs
        .iter()
        .any(|a| TcpStream::connect_timeout(a, Duration::from_millis(300)).is_ok())
}

fn wait_port(host: &str, port: u16, timeout: Duration) -> bool {
    let until = Instant::now() + timeout;
    while Instant::now() < until {
        if port_open(host, port) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(400));
    }
    false
}

#[cfg(windows)]
fn hidden(cmd: &str) -> Command {
    let mut c = Command::new(cmd);
    c.creation_flags(CREATE_NO_WINDOW);
    c
}

/// `None` = service not installed, `Some(running)` otherwise.
#[cfg(windows)]
fn service_state(name: &str) -> Option<bool> {
    let out = hidden("sc.exe").args(["query", name]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).contains("RUNNING"))
}

#[cfg(not(windows))]
fn service_state(_name: &str) -> Option<bool> {
    None
}

pub fn pawnio_installed() -> bool {
    service_state("PawnIO").is_some()
}

/// Kills OpenRGB processes started from `dir` (orphans of a killed UniRGB).
#[cfg(windows)]
fn kill_openrgb_in(dir: &Path) {
    let script = "Get-Process OpenRGB -ErrorAction SilentlyContinue | \
                  Where-Object { $_.Path -and $_.Path.StartsWith($env:UNIRGB_DIR, [StringComparison]::OrdinalIgnoreCase) } | \
                  Stop-Process -Force -ErrorAction SilentlyContinue";
    let _ = hidden("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .env("UNIRGB_DIR", dir)
        .status();
}

#[cfg(not(windows))]
fn kill_openrgb_in(_dir: &Path) {}

// ---------------------------------------------------------------------------
// Files
// ---------------------------------------------------------------------------

fn copy_dir(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("{}: {e}", dst.display()))?;
    for entry in fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|e| format!("{}: {e}", to.display()))?;
        }
    }
    Ok(())
}

fn remove_dir_retry(dir: &Path) -> Result<(), String> {
    let mut last = String::new();
    for _ in 0..20 {
        match fs::remove_dir_all(dir) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => last = e.to_string(),
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    Err(format!("Не удалось очистить {}: {last}", dir.display()))
}

/// Finds the directory holding `OpenRGB.exe` (zips wrap it in a folder).
fn locate_root(dir: &Path) -> Option<PathBuf> {
    if dir.join("OpenRGB.exe").exists() {
        return Some(dir.to_path_buf());
    }
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let p = entry.path();
        if p.is_dir() && p.join("OpenRGB.exe").exists() {
            return Some(p);
        }
    }
    None
}

/// Extracts an OpenRGB zip into `dest` (flattened) and stamps its version.
pub fn extract_openrgb(zip_bytes: &[u8], dest: &Path, version: &str) -> Result<(), String> {
    let tmp = dest.with_extension("unpack");
    remove_dir_retry(&tmp)?;
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;

    let mut archive =
        zip::ZipArchive::new(Cursor::new(zip_bytes)).map_err(|e| format!("Повреждённый архив OpenRGB: {e}"))?;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|e| format!("Архив OpenRGB: {e}"))?;
        let rel = match file.enclosed_name() {
            Some(p) => p.to_path_buf(),
            None => continue,
        };
        let out = tmp.join(rel);
        if file.is_dir() {
            fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut data = Vec::with_capacity(file.size() as usize);
        file.read_to_end(&mut data).map_err(|e| format!("Архив OpenRGB: {e}"))?;
        fs::write(&out, data).map_err(|e| format!("{}: {e}", out.display()))?;
    }

    let root = locate_root(&tmp).ok_or("В архиве нет OpenRGB.exe")?;
    remove_dir_retry(dest)?;
    copy_dir(&root, dest)?;
    let _ = fs::remove_dir_all(&tmp);
    fs::write(dest.join(VERSION_FILE), version).map_err(|e| e.to_string())
}

/// Extracts a zip as-is into `dest` (used for the fan service payload).
#[allow(dead_code)]
fn extract_flat_zip(zip_bytes: &[u8], dest: &Path) -> Result<(), String> {
    remove_dir_retry(dest)?;
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(Cursor::new(zip_bytes)).map_err(|e| format!("Повреждённый архив: {e}"))?;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|e| e.to_string())?;
        let rel = match file.enclosed_name() {
            Some(p) => p.to_path_buf(),
            None => continue,
        };
        let out = dest.join(rel);
        if file.is_dir() {
            fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut data = Vec::with_capacity(file.size() as usize);
        file.read_to_end(&mut data).map_err(|e| e.to_string())?;
        fs::write(&out, data).map_err(|e| format!("{}: {e}", out.display()))?;
    }
    Ok(())
}

/// Carries over files a fresh upstream zip lacks (MSVC runtime, notices).
fn carry_over_runtime(from: &Path, to: &Path) {
    let Ok(entries) = fs::read_dir(from) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let wanted = name.starts_with("vcruntime140")
            || name.starts_with("msvcp140")
            || name.starts_with("concrt140")
            || name.starts_with("license")
            || name.starts_with("third_party");
        let target = to.join(entry.file_name());
        if wanted && !target.exists() {
            let _ = fs::copy(entry.path(), target);
        }
    }
}

// ---------------------------------------------------------------------------
// Elevated helper (runs as administrator, no UI)
// ---------------------------------------------------------------------------

fn arg_value(args: &[String], key: &str) -> Option<PathBuf> {
    args.iter().position(|a| a == key).and_then(|i| args.get(i + 1)).map(PathBuf::from)
}

/// Handles `--components-install` / `--components-remove`. Returns the exit
/// code when this process was started as the elevated helper.
pub fn cli_entry() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(setup) = arg_value(&args, "--usbpcap-install") {
        let log = arg_value(&args, "--log");
        let result = elevated_install_usbpcap(&setup);
        if let (Some(log), Err(e)) = (&log, &result) {
            let _ = fs::write(log, e);
        }
        return Some(if result.is_ok() { 0 } else { 1 });
    }
    let install = args.iter().any(|a| a == "--components-install");
    let remove = args.iter().any(|a| a == "--components-remove");
    let conflicts = args.iter().position(|a| a == "--conflicts");
    if !install && !remove && conflicts.is_none() {
        return None;
    }
    let log = arg_value(&args, "--log");
    if let Some(i) = conflicts {
        let action = args.get(i + 1).cloned().unwrap_or_default();
        let ids = args.iter().position(|a| a == "--ids").and_then(|j| args.get(j + 1)).cloned().unwrap_or_default();
        let result = crate::conflicts::elevated(&action, &ids);
        if let (Some(log), Err(e)) = (&log, &result) {
            let _ = fs::write(log, e);
        }
        return Some(if result.is_ok() { 0 } else { 1 });
    }
    let stage = arg_value(&args, "--stage");
    let pawnio = arg_value(&args, "--pawnio");
    let fans = arg_value(&args, "--fans");
    let result = if install {
        elevated_install(stage.as_deref(), pawnio.as_deref())
            .and_then(|_| if let Some(f) = fans.as_deref() { elevated_install_fans(f) } else { Ok(()) })
    } else {
        elevated_remove()
    };
    let (code, text) = match result {
        Ok(()) => (0, "ok".to_string()),
        Err(e) => (1, e),
    };
    if let Some(log) = log {
        let _ = fs::write(log, &text);
    }
    Some(code)
}

#[cfg(windows)]
fn sc(args: &[&str]) -> Result<String, String> {
    let out = hidden("sc.exe").args(args).output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() {
        Ok(text)
    } else {
        Err(format!("sc {}: {} {}", args.join(" "), out.status.code().unwrap_or(-1), text))
    }
}

#[cfg(windows)]
fn stop_service() {
    if service_state(SERVICE_NAME).is_none() {
        return;
    }
    let _ = sc(&["stop", SERVICE_NAME]);
    let until = Instant::now() + Duration::from_secs(15);
    while Instant::now() < until && service_state(SERVICE_NAME) == Some(true) {
        std::thread::sleep(Duration::from_millis(300));
    }
    kill_openrgb_in(&service_dir());
}

#[cfg(windows)]
fn elevated_install(stage: Option<&Path>, pawnio: Option<&Path>) -> Result<(), String> {
    if let Some(setup) = pawnio {
        if !pawnio_installed() {
            let status = hidden(&setup.to_string_lossy())
                .args(["-install", "-silent"])
                .status()
                .map_err(|e| format!("Не удалось запустить установщик PawnIO: {e}"))?;
            // 183 = already installed, 3010 = reboot required.
            match status.code() {
                Some(0) | Some(183) | Some(3010) => {}
                other => return Err(format!("Установщик PawnIO завершился с кодом {other:?}")),
            }
        }
    }

    let dir = service_dir();
    if let Some(stage) = stage {
        stop_service();
        remove_dir_retry(&dir)?;
        copy_dir(stage, &dir)?;
    }
    let exe = dir.join("OpenRGB.exe");
    if !exe.exists() {
        return Err(format!("Не найден {}", exe.display()));
    }

    if service_state(SERVICE_NAME).is_none() {
        let bin = format!("\"{}\"", exe.display());
        sc(&["create", SERVICE_NAME, "binPath=", &bin, "start=", "auto", "DisplayName=", "UniRGB OpenRGB SDK Server"])?;
        let _ = sc(&["description", SERVICE_NAME, "OpenRGB SDK server used by UniRGB (localhost:6742)"]);
        let _ = sc(&["failure", SERVICE_NAME, "reset=", "86400", "actions=", "restart/3000/restart/5000/restart/30000"]);
    }
    if service_state(SERVICE_NAME) != Some(true) {
        sc(&["start", SERVICE_NAME])?;
    }
    Ok(())
}

/// Runs the signed upstream USBPcap installer silently (NSIS `/S`).
#[cfg(windows)]
fn elevated_install_usbpcap(setup: &Path) -> Result<(), String> {
    if service_state("USBPcap").is_some() {
        return Ok(());
    }
    let status = Command::new(setup)
        .arg("/S")
        .status()
        .map_err(|e| format!("Не удалось запустить установщик USBPcap: {e}"))?;
    if service_state("USBPcap").is_none() {
        return Err(format!("Установщик USBPcap завершился с кодом {}", status.code().unwrap_or(-1)));
    }
    Ok(())
}

#[cfg(not(windows))]
fn elevated_install_usbpcap(_setup: &Path) -> Result<(), String> {
    Err("Только для Windows".into())
}

/// Installs the USBPcap filter driver for learning mode (one UAC prompt;
/// Windows needs a reboot before the driver sees the devices).
#[cfg(bundled_openrgb)]
fn install_usbpcap_blocking() -> Result<(), String> {
    let stage = Stage::new()?;
    let setup = stage.root.join("USBPcapSetup.exe");
    fs::write(&setup, USBPCAP_SETUP).map_err(|e| e.to_string())?;
    run_elevated(&["--usbpcap-install".to_string(), setup.to_string_lossy().into_owned()])
}

#[cfg(not(bundled_openrgb))]
fn install_usbpcap_blocking() -> Result<(), String> {
    Err("Эта сборка UniRGB не содержит USBPcap (только Windows-релиз)".into())
}

#[tauri::command]
pub async fn install_usbpcap(app: AppHandle) -> Result<ComponentsInfo, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let comps = app.state::<Arc<Components>>().inner().clone();
        comps.modify(&app, |i| i.busy = true);
        let result = install_usbpcap_blocking();
        comps.modify(&app, |i| {
            i.busy = false;
            i.message = result.as_ref().err().cloned();
        });
        refresh(&app, &comps);
        result.map(|_| comps.get())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Installs/updates the fan service from a staged folder. Stopping the old
/// service first makes it hand every fan back to BIOS/firmware.
#[cfg(windows)]
fn elevated_install_fans(stage: &Path) -> Result<(), String> {
    if service_state(FANS_SERVICE) == Some(true) {
        let _ = sc(&["stop", FANS_SERVICE]);
        let until = Instant::now() + Duration::from_secs(20);
        while Instant::now() < until && service_state(FANS_SERVICE) == Some(true) {
            std::thread::sleep(Duration::from_millis(300));
        }
    }
    let dir = fans_dir();
    remove_dir_retry(&dir)?;
    copy_dir(stage, &dir)?;
    let exe = dir.join("UniRGB.Fans.exe");
    if service_state(FANS_SERVICE).is_none() {
        let bin = format!("\"{}\" --service", exe.display());
        sc(&["create", FANS_SERVICE, "binPath=", &bin, "start=", "auto", "DisplayName=", "UniRGB Fan Control"])?;
        let _ = sc(&["description", FANS_SERVICE, "Fan curves for UniRGB (LibreHardwareMonitor + USB controllers). Stopping it returns fans to BIOS/firmware control."]);
        let _ = sc(&["failure", FANS_SERVICE, "reset=", "86400", "actions=", "restart/3000/restart/5000/restart/30000"]);
    }
    sc(&["start", FANS_SERVICE])?;
    Ok(())
}

#[cfg(not(windows))]
fn elevated_install_fans(_stage: &Path) -> Result<(), String> {
    Err("Только для Windows".into())
}

#[cfg(windows)]
fn elevated_remove() -> Result<(), String> {
    if service_state(FANS_SERVICE).is_some() {
        // Stopping restores BIOS/firmware fan control before the files go.
        let _ = sc(&["stop", FANS_SERVICE]);
        let until = Instant::now() + Duration::from_secs(20);
        while Instant::now() < until && service_state(FANS_SERVICE) == Some(true) {
            std::thread::sleep(Duration::from_millis(300));
        }
        let _ = sc(&["delete", FANS_SERVICE]);
    }
    let _ = remove_dir_retry(&fans_dir());
    stop_service();
    if service_state(SERVICE_NAME).is_some() {
        sc(&["delete", SERVICE_NAME])?;
    }
    let dir = service_dir();
    remove_dir_retry(&dir)?;
    if let Some(parent) = dir.parent() {
        let _ = fs::remove_dir(parent); // only if empty
    }
    Ok(())
}

#[cfg(not(windows))]
fn elevated_install(_stage: Option<&Path>, _pawnio: Option<&Path>) -> Result<(), String> {
    Err("Только для Windows".into())
}

#[cfg(not(windows))]
fn elevated_remove() -> Result<(), String> {
    Ok(())
}

/// Re-launches this exe elevated (UAC) with `args` and waits for it.
#[cfg(windows)]
fn run_elevated(args: &[String]) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let log = std::env::temp_dir().join(format!("unirgb-elevated-{}.log", std::process::id()));
    let _ = fs::remove_file(&log);
    let mut full: Vec<String> = args.to_vec();
    full.push("--log".into());
    full.push(log.to_string_lossy().into_owned());
    let arg_line = full
        .iter()
        .map(|a| if a.contains(' ') || a.is_empty() { format!("\"{a}\"") } else { a.clone() })
        .collect::<Vec<_>>()
        .join(" ");

    let script = "try { $p = Start-Process -FilePath $env:UNIRGB_EXE -ArgumentList $env:UNIRGB_ARGS \
                  -Verb RunAs -Wait -PassThru -WindowStyle Hidden; exit $p.ExitCode } catch { exit 1223 }";
    let status = hidden("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .env("UNIRGB_EXE", &exe)
        .env("UNIRGB_ARGS", arg_line)
        .status()
        .map_err(|e| format!("Ошибка запуска PowerShell: {e}"))?;
    let detail = fs::read_to_string(&log).unwrap_or_default();
    let _ = fs::remove_file(&log);
    match status.code() {
        Some(0) => Ok(()),
        Some(EXIT_UAC_CANCELLED) => Err("Нет подтверждения администратора (UAC отменён)".into()),
        code => Err(if detail.trim().is_empty() {
            format!("Помощник установки завершился с кодом {code:?}")
        } else {
            detail.trim().to_string()
        }),
    }
}

/// Runs this exe elevated with `args` (one UAC prompt) and waits.
pub fn run_elevated_args(args: &[String]) -> Result<(), String> {
    #[cfg(windows)]
    {
        run_elevated(args)
    }
    #[cfg(not(windows))]
    {
        let _ = args;
        Err("Только для Windows".into())
    }
}

// ---------------------------------------------------------------------------
// High-level operations used by the app / installer
// ---------------------------------------------------------------------------

struct Stage {
    root: PathBuf,
}

impl Stage {
    fn new() -> Result<Stage, String> {
        let root = std::env::temp_dir().join(format!("unirgb-components-{}", std::process::id()));
        remove_dir_retry(&root)?;
        fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        Ok(Stage { root })
    }
    fn openrgb(&self) -> PathBuf {
        self.root.join("openrgb")
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn installed_version(mode: HostMode) -> Option<String> {
    match mode {
        HostMode::Service => read_version(&service_dir()),
        HostMode::User => read_version(&user_dir()),
        _ => None,
    }
}

/// Re-reads installation facts into `info`.
fn refresh(app: &AppHandle, comps: &Components) {
    let service = service_state(SERVICE_NAME).is_some();
    let pawnio = pawnio_installed();
    let fans = service_state(FANS_SERVICE);
    let usbpcap = service_state("USBPcap").is_some();
    let fans_outdated = fans.is_some()
        && fans_version().map_or(true, |v| version_newer(env!("CARGO_PKG_VERSION"), &v));
    comps.modify(app, |i| {
        i.service_installed = service;
        i.pawnio_installed = pawnio;
        i.fans_installed = fans.is_some();
        i.fans_running = fans == Some(true);
        i.fans_outdated = fans_outdated;
        i.usbpcap_installed = usbpcap;
        i.openrgb_version = installed_version(i.mode);
    });
}

#[cfg(bundled_openrgb)]
fn spawn_user_openrgb(comps: &Components, port: u16) -> Result<(), String> {
    let dir = user_dir();
    let current = read_version(&dir);
    if current.as_deref().map_or(true, |v| version_newer(BUNDLED_OPENRGB, v)) {
        kill_openrgb_in(&dir);
        extract_openrgb(OPENRGB_ZIP, &dir, BUNDLED_OPENRGB)?;
    }
    let cfg = user_config_dir();
    fs::create_dir_all(&cfg).map_err(|e| e.to_string())?;
    let child = hidden(&dir.join("OpenRGB.exe").to_string_lossy())
        .arg("--server")
        .arg("--server-port")
        .arg(port.to_string())
        .arg("--noautoconnect")
        .arg("--config")
        .arg(&cfg)
        .current_dir(&dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("Не удалось запустить OpenRGB: {e}"))?;
    *comps.child.lock().unwrap_or_else(|e| e.into_inner()) = Some(child);
    Ok(())
}

/// Makes sure an OpenRGB SDK server is available, starting the bundled one
/// if needed. Runs on a background thread at startup and after installs.
pub fn ensure_running(app: &AppHandle) {
    let (Some(comps), Some(core)) = (app.try_state::<Arc<Components>>(), app.try_state::<Arc<Core>>()) else {
        return;
    };
    let (demo, host, port) = {
        let g = core.lock();
        (g.settings.demo, g.settings.host.clone(), g.settings.port)
    };

    let mode = (|| {
        if demo || !is_local_host(&host) {
            return HostMode::None;
        }
        #[cfg(windows)]
        {
            if let Some(running) = service_state(SERVICE_NAME) {
                if !running {
                    let _ = sc(&["start", SERVICE_NAME]);
                }
                if wait_port(&host, port, Duration::from_secs(12)) {
                    return HostMode::Service;
                }
            }
        }
        if comps.child.lock().unwrap_or_else(|e| e.into_inner()).is_some() && port_open(&host, port) {
            return HostMode::User;
        }
        // An orphan from a previous (killed) UniRGB would look "external".
        kill_openrgb_in(&user_dir());
        if port_open(&host, port) {
            return HostMode::External;
        }
        #[cfg(bundled_openrgb)]
        {
            match spawn_user_openrgb(&comps, port) {
                Ok(()) => {
                    wait_port(&host, port, Duration::from_secs(15));
                    return HostMode::User;
                }
                Err(e) => comps.modify(app, |i| i.message = Some(e)),
            }
        }
        HostMode::None
    })();

    comps.modify(app, |i| i.mode = mode);
    refresh(app, &comps);
    core.lock().reconnect = true;
}

/// Installs PawnIO + the OpenRGB service (one UAC prompt).
#[cfg(bundled_openrgb)]
fn install_full_blocking(app: &AppHandle, comps: &Components) -> Result<(), String> {
    let stage = Stage::new()?;
    let need_files = read_version(&service_dir()).map_or(true, |v| version_newer(BUNDLED_OPENRGB, &v));
    let mut args = vec!["--components-install".to_string()];
    if need_files {
        extract_openrgb(OPENRGB_ZIP, &stage.openrgb(), BUNDLED_OPENRGB)?;
        args.push("--stage".into());
        args.push(stage.openrgb().to_string_lossy().into_owned());
    }
    #[cfg(bundled_fans)]
    {
        // Also repair a service that is installed but not running.
        let need_fans = service_state(FANS_SERVICE) != Some(true)
            || fans_version().map_or(true, |v| version_newer(env!("CARGO_PKG_VERSION"), &v));
        if need_fans {
            let dir = stage.root.join("fans");
            extract_flat_zip(FANS_ZIP, &dir)?;
            fs::write(dir.join(FANS_VERSION_FILE), env!("CARGO_PKG_VERSION")).map_err(|e| e.to_string())?;
            args.push("--fans".into());
            args.push(dir.to_string_lossy().into_owned());
        }
    }
    if !pawnio_installed() {
        let setup = stage.root.join("PawnIO_setup.exe");
        fs::write(&setup, PAWNIO_SETUP).map_err(|e| e.to_string())?;
        args.push("--pawnio".into());
        args.push(setup.to_string_lossy().into_owned());
    }
    // Free the SDK port for the service.
    comps.shutdown();
    kill_openrgb_in(&user_dir());
    let result = run_elevated(&args);
    if result.is_err() {
        // Keep lighting working in user mode.
        ensure_running(app);
    }
    result
}

#[cfg(not(bundled_openrgb))]
fn install_full_blocking(_app: &AppHandle, _comps: &Components) -> Result<(), String> {
    Err("Эта сборка UniRGB не содержит OpenRGB (только Windows-релиз)".into())
}

pub fn install_full(app: &AppHandle) -> Result<ComponentsInfo, String> {
    let comps = app.state::<Arc<Components>>().inner().clone();
    comps.modify(app, |i| {
        i.busy = true;
        i.message = None;
    });
    let result = install_full_blocking(app, &comps);
    comps.modify(app, |i| {
        i.busy = false;
        i.message = result.as_ref().err().cloned();
    });
    result?;
    if app.try_state::<Arc<Core>>().is_some() {
        ensure_running(app);
    } else {
        refresh(app, &comps);
    }
    Ok(comps.get())
}

/// Removes the service and per-user copies (uninstaller). PawnIO stays: it
/// is a shared driver other software may rely on.
pub fn remove_all() -> Result<(), String> {
    kill_openrgb_in(&user_dir());
    if let Some(base) = user_dir().parent() {
        let _ = fs::remove_dir_all(base);
    }
    #[cfg(windows)]
    {
        if service_state(SERVICE_NAME).is_some() || service_dir().exists() || service_state(FANS_SERVICE).is_some() {
            return run_elevated(&["--components-remove".to_string()]);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// OpenRGB updates
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct CbRelease {
    tag_name: String,
    #[serde(default)]
    assets: Vec<CbAsset>,
}

#[derive(Debug, Deserialize)]
struct CbAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

fn http() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout_read(Duration::from_secs(60))
        .build()
}

fn ua() -> String {
    format!("UniRGB/{}", env!("CARGO_PKG_VERSION"))
}

fn latest_upstream() -> Result<(String, Option<(String, u64)>), String> {
    let rel: CbRelease = http()
        .get(CODEBERG_LATEST)
        .set("User-Agent", &ua())
        .set("Accept", "application/json")
        .call()
        .map_err(|e| format!("Не удалось связаться с Codeberg: {e}"))?
        .into_json()
        .map_err(|e| format!("Некорректный ответ Codeberg: {e}"))?;
    let version = version_from_tag(&rel.tag_name);
    let asset = rel
        .assets
        .into_iter()
        .find(|a| a.name.contains("Windows_64") && a.name.ends_with(".zip"))
        .map(|a| (a.browser_download_url, a.size));
    Ok((version, asset))
}

pub fn check_update(app: &AppHandle) -> OpenRgbUpdate {
    let comps = app.state::<Arc<Components>>().inner().clone();
    let info = comps.get();
    if !info.supported {
        return OpenRgbUpdate::Error { message: "Обновление OpenRGB из UniRGB доступно в Windows-сборке".into() };
    }
    let current = match info.mode {
        HostMode::Service | HostMode::User => info.openrgb_version.clone(),
        HostMode::External => {
            return OpenRgbUpdate::Error {
                message: "Используется сторонний OpenRGB — обновляйте его отдельно".into(),
            }
        }
        HostMode::None => None,
    };
    let Some(current) = current else {
        return OpenRgbUpdate::Error { message: "Встроенный OpenRGB ещё не запущен".into() };
    };
    comps.set_update(app, OpenRgbUpdate::Checking);

    let next = match latest_upstream() {
        Ok((remote, asset)) if version_newer(&remote, &current) && version_newer(&remote, BUNDLED_OPENRGB) => {
            match asset {
                Some((url, size)) => OpenRgbUpdate::Available { version: remote, url: Some(url), size },
                None => OpenRgbUpdate::Error {
                    message: format!("В релизе OpenRGB {remote} нет сборки для Windows x64"),
                },
            }
        }
        _ if version_newer(BUNDLED_OPENRGB, &current) => {
            OpenRgbUpdate::Available { version: BUNDLED_OPENRGB.into(), url: None, size: 0 }
        }
        Ok(_) => OpenRgbUpdate::UpToDate,
        Err(message) => OpenRgbUpdate::Error { message },
    };
    comps.set_update(app, next.clone());
    next
}

fn download(app: &AppHandle, comps: &Components, version: &str, url: &str, expected: u64) -> Result<Vec<u8>, String> {
    let resp = http()
        .get(url)
        .set("User-Agent", &ua())
        .call()
        .map_err(|e| format!("Ошибка скачивания OpenRGB: {e}"))?;
    let total = resp
        .header("Content-Length")
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(expected);
    let mut reader = resp.into_reader();
    let mut data = Vec::with_capacity(total as usize);
    let mut chunk = [0u8; 64 * 1024];
    let mut last = 0u8;
    loop {
        let n = reader.read(&mut chunk).map_err(|e| format!("Обрыв загрузки: {e}"))?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&chunk[..n]);
        if total > 0 {
            let pct = ((data.len() as u64 * 100) / total).min(99) as u8;
            if pct >= last + 4 {
                last = pct;
                comps.set_update(app, OpenRgbUpdate::Downloading { version: version.into(), percent: pct });
            }
        }
    }
    Ok(data)
}

fn install_update_blocking(app: &AppHandle, comps: &Components) -> Result<(), String> {
    let (version, url, size) = match comps.get().update {
        OpenRgbUpdate::Available { version, url, size } => (version, url, size),
        _ => return Err("Нет доступного обновления OpenRGB".into()),
    };
    let mode = comps.get().mode;
    let zip: std::borrow::Cow<'static, [u8]> = match &url {
        Some(url) => {
            comps.set_update(app, OpenRgbUpdate::Downloading { version: version.clone(), percent: 0 });
            std::borrow::Cow::Owned(download(app, comps, &version, url, size)?)
        }
        None => bundled_zip()?,
    };
    comps.set_update(app, OpenRgbUpdate::Installing { version: version.clone() });

    let stage = Stage::new()?;
    extract_openrgb(&zip, &stage.openrgb(), &version)?;
    match mode {
        HostMode::Service => {
            carry_over_runtime(&service_dir(), &stage.openrgb());
            #[cfg(windows)]
            {
                let args = vec![
                    "--components-install".to_string(),
                    "--stage".into(),
                    stage.openrgb().to_string_lossy().into_owned(),
                ];
                run_elevated(&args)?;
            }
        }
        HostMode::User => {
            let dir = user_dir();
            carry_over_runtime(&dir, &stage.openrgb());
            comps.shutdown();
            kill_openrgb_in(&dir);
            remove_dir_retry(&dir)?;
            copy_dir(&stage.openrgb(), &dir)?;
        }
        _ => return Err("OpenRGB не управляется UniRGB".into()),
    }
    Ok(())
}

#[cfg(bundled_openrgb)]
fn bundled_zip() -> Result<std::borrow::Cow<'static, [u8]>, String> {
    Ok(std::borrow::Cow::Borrowed(OPENRGB_ZIP))
}

#[cfg(not(bundled_openrgb))]
fn bundled_zip() -> Result<std::borrow::Cow<'static, [u8]>, String> {
    Err("Сборка без встроенного OpenRGB".into())
}

/// Startup: bring OpenRGB up, then (optionally) check for its updates.
pub fn spawn_startup(app: AppHandle, check_updates: bool) {
    std::thread::Builder::new()
        .name("unirgb-components".into())
        .spawn(move || {
            ensure_running(&app);
            if check_updates && supported() {
                std::thread::sleep(Duration::from_secs(2));
                let comps = app.state::<Arc<Components>>().inner().clone();
                // Only surface the result if there is something to act on.
                let before = comps.get().update;
                match check_update(&app) {
                    OpenRgbUpdate::Available { .. } => {}
                    _ => comps.set_update(&app, before),
                }
            }
        })
        .ok();
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn get_components(comps: State<'_, Arc<Components>>) -> ComponentsInfo {
    comps.get()
}

#[tauri::command]
pub async fn install_components(app: AppHandle) -> Result<ComponentsInfo, String> {
    tauri::async_runtime::spawn_blocking(move || install_full(&app))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn check_openrgb_update(app: AppHandle) -> Result<OpenRgbUpdate, String> {
    tauri::async_runtime::spawn_blocking(move || check_update(&app))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn install_openrgb_update(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let comps = app.state::<Arc<Components>>().inner().clone();
        comps.modify(&app, |i| i.busy = true);
        let result = install_update_blocking(&app, &comps);
        comps.modify(&app, |i| i.busy = false);
        match &result {
            Ok(()) => {
                comps.set_update(&app, OpenRgbUpdate::UpToDate);
                ensure_running(&app);
            }
            Err(e) => {
                comps.set_update(&app, OpenRgbUpdate::Error { message: e.clone() });
                ensure_running(&app);
            }
        }
        result
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(version_newer("1.1", "1.0"));
        assert!(version_newer("1.0", "1.0rc3"));
        assert!(!version_newer("1.0rc3", "1.0"));
        assert!(!version_newer("1.1", "1.1"));
        assert!(!version_newer("1.1", "1.1.0"));
        assert!(version_newer("1.10", "1.9"));
        assert!(!version_newer("", "1.0"));
        assert_eq!(version_from_tag("release_1.1"), "1.1");
        assert_eq!(version_from_tag("release_candidate_1.0rc3"), "1.0rc3");
    }

    #[test]
    fn extract_flattens_wrapper_folder() {
        let mut buf = Vec::new();
        {
            let mut w = zip::ZipWriter::new(Cursor::new(&mut buf));
            let opts = zip::write::SimpleFileOptions::default();
            w.add_directory("OpenRGB Windows 64-bit/", opts).unwrap();
            w.start_file("OpenRGB Windows 64-bit/OpenRGB.exe", opts).unwrap();
            std::io::Write::write_all(&mut w, b"MZfake").unwrap();
            w.start_file("OpenRGB Windows 64-bit/platforms/qwindows.dll", opts).unwrap();
            std::io::Write::write_all(&mut w, b"dll").unwrap();
            w.finish().unwrap();
        }
        let dest = std::env::temp_dir().join(format!("unirgb-zip-test-{}", std::process::id()));
        extract_openrgb(&buf, &dest, "9.9").unwrap();
        assert_eq!(fs::read(dest.join("OpenRGB.exe")).unwrap(), b"MZfake");
        assert!(dest.join("platforms/qwindows.dll").exists());
        assert_eq!(read_version(&dest).as_deref(), Some("9.9"));
        let _ = fs::remove_dir_all(dest);
    }
}
