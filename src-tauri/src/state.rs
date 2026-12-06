//! Application state, persistence and the snapshot sent to the UI.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use std::time::Instant;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::components::ComponentsInfo;
use crate::conflicts::ConflictsState;
use crate::backend::BootDeviceReport;
use crate::effects::Effect;
use crate::model::{Device, Rgb};
use crate::updater::UpdateStatus;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub host: String,
    pub port: u16,
    pub auto_connect: bool,
    pub demo: bool,
    pub start_minimized: bool,
    pub minimize_to_tray: bool,
    pub check_updates_on_start: bool,
    pub theme: String,
    pub fps: u32,
    /// Color shown from power-on until the app takes over.
    pub boot_color: Rgb,
    /// The power-on color is installed (OpenRGB startup/shutdown profile).
    pub boot_enabled: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            host: "127.0.0.1".into(),
            port: 6742,
            auto_connect: true,
            demo: false,
            start_minimized: false,
            minimize_to_tray: true,
            check_updates_on_start: true,
            theme: "dark".into(),
            fps: 30,
            boot_color: Rgb(255, 255, 255),
            boot_enabled: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DeviceAssignment {
    pub effect: Effect,
    /// Per-zone overrides keyed by zone name.
    pub zones: HashMap<String, Effect>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LightingState {
    pub power: bool,
    pub master_brightness: f32,
    pub sync: bool,
    pub sync_effect: Effect,
    /// Keyed by `Device::id`.
    pub devices: HashMap<String, DeviceAssignment>,
}

impl Default for LightingState {
    fn default() -> Self {
        LightingState {
            power: true,
            master_brightness: 1.0,
            sync: true,
            sync_effect: Effect { kind: crate::effects::EffectKind::Wave, ..Effect::default() },
            devices: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub name: String,
    pub lighting: LightingState,
    pub updated_at: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum ConnStatus {
    Disconnected,
    Connecting,
    Connected { address: String, protocol: u32 },
    Demo,
    Error { message: String },
}

/// Name of the OpenRGB profile holding the power-on lighting.
pub const BOOT_PROFILE: &str = "UniRGB Boot";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootReport {
    pub devices: Vec<BootDeviceReport>,
    /// OpenRGB will re-apply the color at service start and before shutdown.
    pub profile_installed: bool,
    pub profile_error: Option<String>,
}

/// Work that needs the engine's hardware connection.
pub enum EngineJob {
    Boot { color: Rgb, save: bool, reply: Sender<Result<BootReport, String>> },
    BootDisable { reply: Sender<Result<(), String>> },
    Resize { device_id: String, sizes: Vec<(String, u32)>, reply: Sender<Result<(), String>> },
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub settings: Settings,
    pub lighting: LightingState,
    pub profiles: Vec<Profile>,
    pub devices: Vec<Device>,
    pub status: ConnStatus,
    pub update: UpdateStatus,
    pub components: ComponentsInfo,
    pub conflicts: ConflictsState,
    pub autostart: bool,
    pub version: String,
}

pub struct Inner {
    pub settings: Settings,
    pub lighting: LightingState,
    pub profiles: Vec<Profile>,
    pub devices: Vec<Device>,
    pub status: ConnStatus,
    /// Engine should (re)connect ASAP.
    pub reconnect: bool,
    /// Lighting changed and must be written to disk (debounced).
    pub lighting_dirty_since: Option<Instant>,
    pub jobs: Vec<EngineJob>,
}

pub struct Core {
    pub inner: Mutex<Inner>,
    pub dir: PathBuf,
    /// Whether the window is on screen. While hidden (tray / minimized) the
    /// engine stops streaming preview frames to the WebView.
    ui_visible: AtomicBool,
}

const SETTINGS_FILE: &str = "settings.json";
const LIGHTING_FILE: &str = "lighting.json";
const PROFILES_FILE: &str = "profiles.json";

fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn store<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let json = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

impl Core {
    pub fn load(dir: PathBuf) -> Core {
        let _ = fs::create_dir_all(&dir);
        let settings: Settings = load(&dir.join(SETTINGS_FILE));
        let lighting: LightingState = load(&dir.join(LIGHTING_FILE));
        let profiles: Vec<Profile> = load(&dir.join(PROFILES_FILE));
        Core {
            inner: Mutex::new(Inner {
                settings,
                lighting,
                profiles,
                devices: Vec::new(),
                status: ConnStatus::Disconnected,
                reconnect: true,
                lighting_dirty_since: None,
                jobs: Vec::new(),
            }),
            dir,
            ui_visible: AtomicBool::new(true),
        }
    }

    pub fn ui_visible(&self) -> bool {
        self.ui_visible.load(Ordering::Relaxed)
    }

    pub fn set_ui_visible(&self, visible: bool) {
        self.ui_visible.store(visible, Ordering::Relaxed);
    }

    pub fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        // A panic while holding the lock must not brick the app.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn save_settings(&self, s: &Settings) -> Result<(), String> {
        store(&self.dir.join(SETTINGS_FILE), s)
    }

    pub fn save_lighting(&self, l: &LightingState) -> Result<(), String> {
        store(&self.dir.join(LIGHTING_FILE), l)
    }

    pub fn save_profiles(&self, p: &[Profile]) -> Result<(), String> {
        store(&self.dir.join(PROFILES_FILE), &p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lighting_roundtrip_and_defaults() {
        let l: LightingState = serde_json::from_str("{}").unwrap();
        assert!(l.power);
        let json = serde_json::to_string(&LightingState::default()).unwrap();
        let back: LightingState = serde_json::from_str(&json).unwrap();
        assert_eq!(back, LightingState::default());
    }

    #[test]
    fn persistence() {
        let dir = std::env::temp_dir().join(format!("unirgb-test-{}", std::process::id()));
        let core = Core::load(dir.clone());
        let mut s = Settings::default();
        s.port = 1234;
        core.save_settings(&s).unwrap();
        let core2 = Core::load(dir.clone());
        assert_eq!(core2.lock().settings.port, 1234);
        let _ = fs::remove_dir_all(dir);
    }
}
