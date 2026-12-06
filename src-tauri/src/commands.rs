//! Tauri commands invoked by the UI.

use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;

use crate::components::Components;
use crate::conflicts::Conflicts;
use crate::installer::LaunchMode;
use crate::ambilight::MonitorInfo;
use crate::model::Rgb;
use crate::state::{BootReport, Core, EngineJob, LightingState, Profile, Settings, Snapshot};
use crate::updater::UpdaterState;

type Cmd<T> = Result<T, String>;

fn autostart_enabled(app: &AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[tauri::command]
pub fn get_launch_mode(mode: State<'_, LaunchMode>) -> LaunchMode {
    *mode
}

#[tauri::command]
pub fn get_snapshot(
    app: AppHandle,
    core: State<'_, Arc<Core>>,
    updater: State<'_, Arc<UpdaterState>>,
    comps: State<'_, Arc<Components>>,
    conflicts: State<'_, Arc<Conflicts>>,
) -> Snapshot {
    let g = core.lock();
    Snapshot {
        settings: g.settings.clone(),
        lighting: g.lighting.clone(),
        profiles: g.profiles.clone(),
        devices: g.devices.clone(),
        status: g.status.clone(),
        update: updater.get(),
        components: comps.get(),
        conflicts: conflicts.get(),
        autostart: autostart_enabled(&app),
        version: app.package_info().version.to_string(),
    }
}

/// Replaces the whole lighting state (the UI owns edits).
#[tauri::command]
pub fn set_lighting(core: State<'_, Arc<Core>>, lighting: LightingState) {
    let mut g = core.lock();
    g.lighting = lighting;
    g.lighting_dirty_since = Some(Instant::now());
}

/// Used by the tray menu as well.
pub fn toggle_power(app: &AppHandle, core: &Core) {
    let lighting = {
        let mut g = core.lock();
        g.lighting.power = !g.lighting.power;
        g.lighting_dirty_since = Some(Instant::now());
        g.lighting.clone()
    };
    let _ = app.emit("lighting", &lighting);
}

#[tauri::command]
pub fn update_settings(app: AppHandle, core: State<'_, Arc<Core>>, settings: Settings) -> Cmd<Settings> {
    let mut g = core.lock();
    let reconnect = g.settings.host != settings.host
        || g.settings.port != settings.port
        || g.settings.demo != settings.demo
        || (!g.settings.auto_connect && settings.auto_connect);
    g.settings = settings.clone();
    if reconnect {
        g.reconnect = true;
    }
    drop(g);
    core.save_settings(&settings)?;
    if let Some(w) = app.get_webview_window("main") {
        let win_theme = if settings.theme == "light" {
            tauri::Theme::Light
        } else {
            tauri::Theme::Dark
        };
        let _ = w.set_theme(Some(win_theme));
    }
    let _ = app.emit("settings", &settings);
    if reconnect {
        // Host/port/demo changed: (re)start or release the bundled OpenRGB.
        let app = app.clone();
        std::thread::spawn(move || crate::components::ensure_running(&app));
    }
    Ok(settings)
}

#[tauri::command]
pub fn set_ui_visible(core: State<'_, Arc<Core>>, visible: bool) {
    core.set_ui_visible(visible);
}

#[tauri::command]
pub fn reconnect(core: State<'_, Arc<Core>>) {
    core.lock().reconnect = true;
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[tauri::command]
pub fn save_profile(core: State<'_, Arc<Core>>, name: String) -> Cmd<Vec<Profile>> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("Имя профиля не может быть пустым".into());
    }
    let profiles = {
        let mut g = core.lock();
        let lighting = g.lighting.clone();
        let p = Profile { name: name.clone(), lighting, updated_at: now_secs() };
        match g.profiles.iter().position(|x| x.name == name) {
            Some(i) => g.profiles[i] = p,
            None => g.profiles.push(p),
        }
        g.profiles.clone()
    };
    core.save_profiles(&profiles)?;
    Ok(profiles)
}

#[tauri::command]
pub fn apply_profile(core: State<'_, Arc<Core>>, name: String) -> Cmd<LightingState> {
    let mut g = core.lock();
    let lighting = g
        .profiles
        .iter()
        .find(|p| p.name == name)
        .map(|p| p.lighting.clone())
        .ok_or_else(|| format!("Профиль «{name}» не найден"))?;
    g.lighting = lighting.clone();
    g.lighting_dirty_since = Some(Instant::now());
    Ok(lighting)
}

#[tauri::command]
pub fn delete_profile(core: State<'_, Arc<Core>>, name: String) -> Cmd<Vec<Profile>> {
    let profiles = {
        let mut g = core.lock();
        g.profiles.retain(|p| p.name != name);
        g.profiles.clone()
    };
    core.save_profiles(&profiles)?;
    Ok(profiles)
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Cmd<bool> {
    let al = app.autolaunch();
    let r = if enabled { al.enable() } else { al.disable() };
    r.map_err(|e| e.to_string())?;
    Ok(autostart_enabled(&app))
}

/// Queues a job for the engine thread and waits for its answer.
async fn engine_job<T: Send + 'static>(
    core: Arc<Core>,
    make: impl FnOnce(std::sync::mpsc::Sender<Result<T, String>>) -> EngineJob,
) -> Cmd<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    core.lock().jobs.push(make(tx));
    tauri::async_runtime::spawn_blocking(move || {
        rx.recv_timeout(std::time::Duration::from_secs(90))
            .map_err(|_| "Движок не ответил (нет подключения к OpenRGB?)".to_string())?
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Shows `color` on every device, stores it in controllers that can keep it
/// and installs it as OpenRGB's startup/shutdown profile.
#[tauri::command]
pub async fn apply_boot_lighting(core: State<'_, Arc<Core>>, color: Rgb, save: bool) -> Cmd<BootReport> {
    let core = core.inner().clone();
    engine_job(core, |reply| EngineJob::Boot { color, save, reply }).await
}

#[tauri::command]
pub async fn disable_boot_lighting(core: State<'_, Arc<Core>>) -> Cmd<()> {
    let core = core.inner().clone();
    engine_job(core, |reply| EngineJob::BootDisable { reply }).await
}

#[derive(serde::Deserialize)]
pub struct ZoneSize {
    pub zone: String,
    pub size: u32,
}

/// Tells OpenRGB how many LEDs hang off resizable zones (ARGB headers, hub channels).
#[tauri::command]
pub async fn resize_zones(core: State<'_, Arc<Core>>, device_id: String, sizes: Vec<ZoneSize>) -> Cmd<()> {
    let core = core.inner().clone();
    let sizes = sizes.into_iter().map(|z| (z.zone, z.size)).collect();
    engine_job(core, |reply| EngineJob::Resize { device_id, sizes, reply }).await
}

#[tauri::command]
pub fn list_monitors() -> Vec<MonitorInfo> {
    crate::ambilight::monitors()
}
