//! Self-updater backed by GitHub Releases.
//!
//! * Checks once at startup (if enabled in Settings) without writing a single
//!   byte to disk.
//! * Downloads the standalone binary in memory/stream to `<current_exe>.new`,
//!   verifies its executable header (`MZ` on Windows, `\x7fELF` on Linux),
//!   swaps `<current_exe>` in place, and restarts UniRGB automatically.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const REPO_LATEST_URL: &str = "https://api.github.com/repos/curesadrain/UniRGB/releases/latest";
const MIN_BINARY_BYTES: usize = 500_000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate,
    Available {
        version: String,
        notes: String,
        url: String,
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

pub struct UpdaterState {
    pub status: Mutex<UpdateStatus>,
}

impl Default for UpdaterState {
    fn default() -> Self {
        Self {
            status: Mutex::new(UpdateStatus::Idle),
        }
    }
}

impl UpdaterState {
    pub fn get(&self) -> UpdateStatus {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn set(&self, app: &AppHandle, next: UpdateStatus) {
        {
            let mut g = self.status.lock().unwrap_or_else(|e| e.into_inner());
            *g = next.clone();
        }
        let _ = app.emit("update", &next);
    }
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GhAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
}

pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer(remote_tag: &str, current_version: &str) -> bool {
    match (parse_semver(remote_tag), parse_semver(current_version)) {
        (Some(r), Some(c)) => r > c,
        _ => false,
    }
}

pub fn pick_asset<'a>(assets: &'a [GhAsset], target_os: &str) -> Option<&'a GhAsset> {
    assets.iter().find(|a| {
        let name = a.name.to_ascii_lowercase();
        match target_os {
            "windows" => name.contains("windows") && name.contains("portable") && name.ends_with(".exe"),
            "linux" => name.contains("linux") && name.contains("portable") && !name.ends_with(".deb"),
            _ => false,
        }
    })
}

pub fn valid_executable_header(bytes: &[u8], target_os: &str) -> bool {
    if bytes.len() < MIN_BINARY_BYTES {
        return false;
    }
    match target_os {
        "windows" => bytes.starts_with(b"MZ"),
        "linux" => bytes.starts_with(b"\x7fELF"),
        _ => false,
    }
}

/// Deletes `<current_exe>.old` left over from a previous in-place self-update.
pub fn cleanup_old_binary() {
    if let Ok(cur) = std::env::current_exe() {
        let mut old = cur.into_os_string();
        old.push(".old");
        let old_path = PathBuf::from(old);
        if old_path.exists() {
            let _ = fs::remove_file(old_path);
        }
    }
}

fn target_os_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "other"
    }
}

fn query_github_latest() -> Result<UpdateStatus, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(6))
        .timeout_read(Duration::from_secs(10))
        .build();

    let resp = agent
        .get(REPO_LATEST_URL)
        .set("User-Agent", &format!("UniRGB/{}", env!("CARGO_PKG_VERSION")))
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(404, _) => {
                "Релизы UniRGB недоступны (репозиторий приватный или ещё нет релизов)".to_string()
            }
            ureq::Error::Status(403 | 429, _) => {
                "GitHub временно ограничил запросы, попробуйте позже".to_string()
            }
            other => format!("Не удалось связаться с GitHub: {other}"),
        })?;

    let rel: GhRelease = resp
        .into_json()
        .map_err(|e| format!("Некорректный ответ GitHub API: {e}"))?;

    let current = env!("CARGO_PKG_VERSION");
    if !is_newer(&rel.tag_name, current) {
        return Ok(UpdateStatus::UpToDate);
    }

    let version = rel.tag_name.trim_start_matches(['v', 'V']).to_string();
    let asset = pick_asset(&rel.assets, target_os_name()).ok_or_else(|| {
        format!("В релизе {} ещё не выложен бинарный пакет для вашей ОС", rel.tag_name)
    })?;

    Ok(UpdateStatus::Available {
        version,
        notes: rel.body.unwrap_or_default(),
        url: asset.browser_download_url.clone(),
        size: asset.size,
    })
}

/// Runs a single non-blocking startup check 1.5s after launch.
pub fn spawn_startup_check(app: AppHandle, state: Arc<UpdaterState>) {
    thread::Builder::new()
        .name("unirgb-update-check".into())
        .spawn(move || {
            thread::sleep(Duration::from_millis(1500));
            if let Ok(next @ UpdateStatus::Available { .. }) = query_github_latest() {
                state.set(&app, next);
            }
        })
        .ok();
}

#[tauri::command]
pub fn get_update_status(state: State<'_, Arc<UpdaterState>>) -> UpdateStatus {
    state.get()
}

#[tauri::command]
pub async fn check_for_updates(
    app: AppHandle,
    state: State<'_, Arc<UpdaterState>>,
) -> Result<UpdateStatus, String> {
    let st = state.inner().clone();
    st.set(&app, UpdateStatus::Checking);
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let next = match query_github_latest() {
            Ok(s) => s,
            Err(message) => UpdateStatus::Error { message },
        };
        st.set(&app2, next.clone());
        Ok(next)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    state: State<'_, Arc<UpdaterState>>,
) -> Result<(), String> {
    let (version, download_url, expected_size) = match state.get() {
        UpdateStatus::Available {
            version,
            url,
            size,
            ..
        } => (version, url, size),
        _ => return Err("Нет доступного обновления для загрузки".into()),
    };

    let st = state.inner().clone();
    let app2 = app.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let result = download_and_apply(&app2, &st, &version, &download_url, expected_size);
        if let Err(ref e) = result {
            st.set(
                &app2,
                UpdateStatus::Error {
                    message: e.clone(),
                },
            );
        }
        result
    })
    .await
    .map_err(|e| e.to_string())?
}

fn download_and_apply(
    app: &AppHandle,
    state: &UpdaterState,
    version: &str,
    url: &str,
    expected_size: u64,
) -> Result<(), String> {
    state.set(
        app,
        UpdateStatus::Downloading {
            version: version.to_string(),
            percent: 0,
        },
    );

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(60))
        .build();

    let resp = agent
        .get(url)
        .set("User-Agent", &format!("UniRGB/{}", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|e| format!("Ошибка скачивания обновления: {e}"))?;

    let total = resp
        .header("Content-Length")
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(expected_size);

    let mut reader = resp.into_reader();
    let mut data = Vec::with_capacity((total as usize).max(4 * 1024 * 1024));
    let mut chunk = [0u8; 64 * 1024];
    let mut last_pct = 0u8;

    loop {
        let n = reader
            .read(&mut chunk)
            .map_err(|e| format!("Обрыв загрузки: {e}"))?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&chunk[..n]);
        if total > 0 {
            let pct = ((data.len() as u64 * 100) / total).min(99) as u8;
            if pct >= last_pct + 4 {
                last_pct = pct;
                state.set(
                    app,
                    UpdateStatus::Downloading {
                        version: version.to_string(),
                        percent: pct,
                    },
                );
            }
        }
    }

    if !valid_executable_header(&data, target_os_name()) {
        return Err("Скачанный файл повреждён или не является исполняемым модулем".into());
    }

    state.set(
        app,
        UpdateStatus::Installing {
            version: version.to_string(),
        },
    );

    let cur_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut new_os = cur_exe.clone().into_os_string();
    new_os.push(".new");
    let new_exe = PathBuf::from(new_os);

    let mut old_os = cur_exe.clone().into_os_string();
    old_os.push(".old");
    let old_exe = PathBuf::from(old_os);

    {
        let mut f = File::create(&new_exe)
            .map_err(|e| format!("Нет прав на запись рядом с {}: {e}", cur_exe.display()))?;
        f.write_all(&data)
            .map_err(|e| format!("Ошибка записи обновления: {e}"))?;
        f.sync_all().ok();
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&new_exe, fs::Permissions::from_mode(0o755));
        fs::rename(&new_exe, &cur_exe)
            .map_err(|e| format!("Не удалось заменить бинарник: {e}"))?;
        Command::new(&cur_exe)
            .arg("--app")
            .spawn()
            .map_err(|e| format!("Не удалось перезапустить UniRGB: {e}"))?;
    }

    #[cfg(target_os = "windows")]
    {
        let _ = fs::remove_file(&old_exe);
        let swapped_directly = fs::rename(&cur_exe, &old_exe).is_ok() && fs::rename(&new_exe, &cur_exe).is_ok();

        if swapped_directly {
            Command::new(&cur_exe)
                .arg("--app")
                .spawn()
                .map_err(|e| format!("Не удалось перезапустить UniRGB: {e}"))?;
        } else {
            // Restore if first rename succeeded but second failed
            if !cur_exe.exists() && old_exe.exists() {
                let _ = fs::rename(&old_exe, &cur_exe);
            }
            let ps_swap = r#"
Start-Sleep -Milliseconds 900
Move-Item -LiteralPath $env:UNIRGB_NEW -Destination $env:UNIRGB_CUR -Force
Start-Process -FilePath $env:UNIRGB_CUR -ArgumentList '--app'
"#;
            Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-EncodedCommand",
                    &crate::installer::encode_ps_utf16le(&crate::installer::wrap_ps(ps_swap)),
                ])
                .env("UNIRGB_NEW", &new_exe)
                .env("UNIRGB_CUR", &cur_exe)
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| format!("Не удалось запустить скрипт обновления: {e}"))?;
        }
    }

    app.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison() {
        assert_eq!(parse_semver("v0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse_semver("1.10.3-beta.1"), Some((1, 10, 3)));
        assert!(is_newer("v0.2.1", "0.2.0"));
        assert!(is_newer("v1.0.0", "0.9.9"));
        assert!(!is_newer("v0.2.0", "0.2.0"));
        assert!(!is_newer("v0.1.9", "0.2.0"));
    }

    #[test]
    fn asset_matching() {
        let assets = vec![
            GhAsset {
                name: "UniRGB_0.3.0_Windows_x64_Setup.exe".into(),
                browser_download_url: "https://x/setup.exe".into(),
                size: 4000000,
            },
            GhAsset {
                name: "UniRGB_0.3.0_Windows_x64_Portable.exe".into(),
                browser_download_url: "https://x/portable.exe".into(),
                size: 4000000,
            },
            GhAsset {
                name: "UniRGB_0.3.0_Linux_amd64.deb".into(),
                browser_download_url: "https://x/linux.deb".into(),
                size: 2600000,
            },
            GhAsset {
                name: "UniRGB_0.3.0_Linux_x64_Portable".into(),
                browser_download_url: "https://x/linux-bin".into(),
                size: 5100000,
            },
        ];
        assert_eq!(
            pick_asset(&assets, "windows").unwrap().browser_download_url,
            "https://x/portable.exe"
        );
        assert_eq!(
            pick_asset(&assets, "linux").unwrap().browser_download_url,
            "https://x/linux-bin"
        );
    }
}
