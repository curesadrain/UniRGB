//! Detection and neutralisation of vendor RGB software that fights OpenRGB
//! for the same controllers (Armoury Crate, L-Connect, GIGABYTE Control
//! Center, iCUE, Synapse, G HUB, …).
//!
//! * **Scan** (no admin): processes, services (by name or executable path),
//!   scheduled tasks and installed-programs entries.
//! * **Stop** / **Disable** / **Restore** (one UAC prompt, run by the elevated
//!   helper): stop services + kill processes; additionally set services to
//!   Disabled and disable autostart tasks, remembering the previous state in
//!   `%ProgramData%\UniRGB\conflicts-backup.json` so it can be undone.
//! * **Uninstall**: launches the vendor's own uninstaller.

use std::process::Command;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownApp {
    pub id: &'static str,
    pub name: &'static str,
    pub vendor: &'static str,
    /// Extra caveat shown in the UI (e.g. the app also drives fan curves).
    pub warning: Option<&'static str>,
    /// Process names without `.exe` (case-insensitive).
    pub processes: &'static [&'static str],
    /// Exact service names.
    pub services: &'static [&'static str],
    /// Regex on the service executable path (catches renamed services).
    pub service_path: Option<&'static str>,
    /// Regex on scheduled task names (vendor autostart).
    pub tasks: Option<&'static str>,
    /// Regex on "Installed apps" display names.
    pub uninstall: Option<&'static str>,
}

const FANS: &str = "Эта программа управляет и оборотами вентиляторов/помпы: без неё они работают по профилю BIOS/контроллера.";
const PERIPHERALS: &str = "В ней хранятся настройки мыши/клавиатуры (DPI, макросы) — после отключения действуют настройки из памяти устройства.";

pub static CATALOG: &[KnownApp] = &[
    KnownApp {
        id: "asus",
        name: "Armoury Crate / Aura Sync",
        vendor: "ASUS",
        warning: None,
        processes: &["ArmouryCrate", "ArmouryCrate.Service", "ArmouryCrate.UserSessionHelper", "ArmourySocketServer", "ArmourySwAgent", "LightingService", "AuraService", "AacAmbientLighting"],
        services: &["LightingService", "ArmouryCrateService", "ArmouryCrateControlInterface", "AsusAppService", "AuraWallpaperService"],
        service_path: Some(r"(?i)\\ASUS\\(ARMOURY CRATE|AURA|AacKingstonDramHal|LightingService)"),
        tasks: Some(r"(?i)^(ArmouryCrate|ASUS.*Aura)"),
        uninstall: Some(r"(?i)^(Armoury Crate|AURA lighting|Aura Service|AURA Creator)"),
    },
    KnownApp {
        id: "msi",
        name: "MSI Center / Mystic Light",
        vendor: "MSI",
        warning: Some(FANS),
        processes: &["MSI.CentralServer", "MSI_Central_Service", "MSI Center", "MysticLight", "MSI.TerminalServer", "LEDKeeper", "LEDKeeper2"],
        services: &["MSI.CentralServer", "MSI_Central_Service", "Mystic_Light_Service", "LEDKeeper2"],
        service_path: Some(r"(?i)\\MSI\\(MSI Center|One Dragon Center|Mystic Light)"),
        tasks: Some(r"(?i)^(MSI ?Center|MSI_Center|Mystic ?Light|Dragon ?Center)"),
        uninstall: Some(r"(?i)^(MSI Center|Mystic Light|MSI Dragon Center)"),
    },
    KnownApp {
        id: "gigabyte",
        name: "GIGABYTE Control Center / RGB Fusion",
        vendor: "GIGABYTE",
        warning: Some(FANS),
        processes: &["GCC", "GigabyteControlCenter", "RGBFusion", "RGBFusion2", "GBT_RGB_Sync", "AorusLcdService", "GraphicsEngine", "AORUS"],
        services: &["AorusLcdService", "GigabyteUpdateService", "RGBFusionService"],
        service_path: Some(r"(?i)\\GIGABYTE\\(Control Center|RGB Fusion|AORUS)"),
        tasks: Some(r"(?i)^(GCC|GIGABYTE|RGB ?Fusion|AORUS)"),
        uninstall: Some(r"(?i)^(GIGABYTE Control Center|GBT_RGB_Sync|ENE_DRAM_RGB|RGB Fusion|AORUS ENGINE)"),
    },
    KnownApp {
        id: "lianli",
        name: "L-Connect 3",
        vendor: "Lian Li",
        warning: Some(FANS),
        processes: &["L-Connect 3", "L-Connect-Service", "L-Connect-Service-Watcher", "L-Connect"],
        services: &["LConnectService", "LConnectServiceWatcher"],
        service_path: Some(r"(?i)\\Lian-Li\\"),
        tasks: Some(r"(?i)^L-?Connect"),
        uninstall: Some(r"(?i)^L-Connect"),
    },
    KnownApp {
        id: "corsair",
        name: "iCUE",
        vendor: "Corsair",
        warning: Some(PERIPHERALS),
        processes: &["iCUE", "Corsair.Service", "CorsairCpuIdService", "iCUEDevicePluginHost"],
        services: &["CorsairService", "CorsairLLAService", "CorsairGamingAudioConfig", "CorsairCpuIdService"],
        service_path: Some(r"(?i)\\Corsair\\(CORSAIR iCUE|Corsair LLA)"),
        tasks: Some(r"(?i)^(iCUE|Corsair)"),
        uninstall: Some(r"(?i)iCUE"),
    },
    KnownApp {
        id: "razer",
        name: "Razer Synapse / Chroma",
        vendor: "Razer",
        warning: Some(PERIPHERALS),
        processes: &["Razer Synapse", "Razer Synapse 3", "RazerAppEngine", "RazerCentralService", "Razer Synapse Service", "RzSDKServer", "RzSDKService", "RzChromaStreamServer", "RzChromaConnectServer"],
        services: &["Razer Synapse Service", "Razer Central Service", "Razer Chroma SDK Server", "Razer Chroma SDK Service", "Razer Chroma Stream Server", "RzActionSvc"],
        service_path: Some(r"(?i)\\Razer( Chroma SDK)?\\"),
        tasks: Some(r"(?i)^Razer"),
        uninstall: Some(r"(?i)^Razer (Synapse|Chroma|Central|App Engine)"),
    },
    KnownApp {
        id: "logitech",
        name: "G HUB",
        vendor: "Logitech",
        warning: Some(PERIPHERALS),
        processes: &["lghub", "lghub_agent", "lghub_system_tray", "lghub_updater"],
        services: &["LGHUBUpdaterService"],
        service_path: Some(r"(?i)\\LGHUB\\"),
        tasks: Some(r"(?i)^(LGHUB|Logitech G HUB)"),
        uninstall: Some(r"(?i)^Logitech G HUB"),
    },
    KnownApp {
        id: "steelseries",
        name: "SteelSeries GG / Engine",
        vendor: "SteelSeries",
        warning: Some(PERIPHERALS),
        processes: &["SteelSeriesGG", "SteelSeriesGGClient", "SteelSeriesEngine", "SteelSeriesPrism", "SteelSeriesSonar"],
        services: &["SteelSeriesGGUpdateServiceProxy", "SteelSeriesUpdateService"],
        service_path: Some(r"(?i)\\SteelSeries\\"),
        tasks: Some(r"(?i)^SteelSeries"),
        uninstall: Some(r"(?i)^SteelSeries (GG|Engine)"),
    },
    KnownApp {
        id: "nzxt",
        name: "NZXT CAM",
        vendor: "NZXT",
        warning: Some(FANS),
        processes: &["NZXT CAM", "NZXT.CAM"],
        services: &[],
        service_path: Some(r"(?i)\\NZXT CAM\\"),
        tasks: Some(r"(?i)^NZXT"),
        uninstall: Some(r"(?i)^NZXT CAM"),
    },
    KnownApp {
        id: "asrock",
        name: "Polychrome RGB",
        vendor: "ASRock",
        warning: None,
        processes: &["PolychromeRGB", "ASRPolychromeRGB", "AsrPolychromeSync", "ASRockPolychromeRGB"],
        services: &[],
        service_path: Some(r"(?i)\\ASRock( Utility)?\\Polychrome"),
        tasks: Some(r"(?i)Polychrome"),
        uninstall: Some(r"(?i)Polychrome"),
    },
    KnownApp {
        id: "coolermaster",
        name: "MasterPlus+",
        vendor: "Cooler Master",
        warning: Some(FANS),
        processes: &["MasterPlus", "MasterPlusApp", "MasterCTRL"],
        services: &[],
        service_path: Some(r"(?i)\\Cooler ?Master\\"),
        tasks: Some(r"(?i)^(MasterPlus|Cooler ?Master)"),
        uninstall: Some(r"(?i)^(MasterPlus|Cooler Master MasterCTRL)"),
    },
    KnownApp {
        id: "thermaltake",
        name: "TT RGB Plus",
        vendor: "Thermaltake",
        warning: Some(FANS),
        processes: &["TT RGB Plus", "TTRGBPlus", "TT RGB PLUS 3.0"],
        services: &[],
        service_path: Some(r"(?i)\\Thermaltake\\"),
        tasks: Some(r"(?i)^(TT ?RGB|Thermaltake)"),
        uninstall: Some(r"(?i)^TT RGB Plus"),
    },
    KnownApp {
        id: "signalrgb",
        name: "SignalRGB",
        vendor: "WhirlwindFX",
        warning: None,
        processes: &["SignalRgb", "SignalRgbLauncher", "SignalRgbService"],
        services: &[],
        service_path: Some(r"(?i)\\VortxEngine\\|\\SignalRgb\\"),
        tasks: Some(r"(?i)^SignalRgb"),
        uninstall: Some(r"(?i)^SignalRGB"),
    },
];

// ---------------------------------------------------------------------------
// Scan results
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SvcInfo {
    pub name: String,
    pub display: String,
    pub running: bool,
    pub start_mode: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TaskInfo {
    pub name: String,
    pub path: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AppInfo {
    pub name: String,
    pub uninstall: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawHit {
    id: String,
    running: Vec<String>,
    services: Vec<SvcInfo>,
    tasks: Vec<TaskInfo>,
    installed: Vec<AppInfo>,
    disabled_by_us: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub warning: Option<String>,
    pub running: Vec<String>,
    pub services: Vec<SvcInfo>,
    pub tasks: Vec<TaskInfo>,
    pub installed: Vec<AppInfo>,
    /// Services/tasks were disabled by UniRGB and can be restored.
    pub disabled_by_us: bool,
    /// Something is actively running right now (processes or services).
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictsState {
    pub scanned: bool,
    pub busy: bool,
    pub items: Vec<Conflict>,
    pub message: Option<String>,
}

pub struct Conflicts {
    state: Mutex<ConflictsState>,
}

impl Default for Conflicts {
    fn default() -> Self {
        Conflicts { state: Mutex::new(ConflictsState { scanned: false, busy: false, items: Vec::new(), message: None }) }
    }
}

impl Conflicts {
    pub fn get(&self) -> ConflictsState {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn modify(&self, app: &AppHandle, f: impl FnOnce(&mut ConflictsState)) {
        let next = {
            let mut g = self.state.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut g);
            g.clone()
        };
        let _ = app.emit("conflicts", &next);
    }
}

// ---------------------------------------------------------------------------
// PowerShell
// ---------------------------------------------------------------------------

const BACKUP_FN: &str = r#"
function Get-UniBackupPath { Join-Path $env:ProgramData 'UniRGB\conflicts-backup.json' }
function Read-UniBackup {
  $p = Get-UniBackupPath
  $b = [pscustomobject]@{ services = @(); tasks = @() }
  if (Test-Path -LiteralPath $p) {
    try {
      $j = Get-Content -LiteralPath $p -Raw | ConvertFrom-Json
      if ($j.services) { $b.services = @($j.services) }
      if ($j.tasks) { $b.tasks = @($j.tasks) }
    } catch {}
  }
  $b
}
function Test-UniMatch($c, $svc) {
  ($c.services -contains $svc.Name) -or ($c.servicePath -and $svc.PathName -and ($svc.PathName -match $c.servicePath))
}
"#;

const SCAN_PS: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
$cat = $env:UNIRGB_CATALOG | ConvertFrom-Json
$procs = @(Get-Process | ForEach-Object { $_.ProcessName })
$svcs = @(Get-CimInstance Win32_Service)
$tasks = @(Get-ScheduledTask)
$apps = @(Get-ItemProperty 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*',
  'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*',
  'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*' | Where-Object { $_.DisplayName })
$backup = Read-UniBackup
$out = foreach ($c in $cat) {
  $p = @($procs | Where-Object { $c.processes -contains $_ } | Sort-Object -Unique)
  $s = @($svcs | Where-Object { Test-UniMatch $c $_ } | ForEach-Object {
      [pscustomobject]@{ name = "$($_.Name)"; display = "$($_.DisplayName)"; running = ($_.State -eq 'Running'); startMode = "$($_.StartMode)" } })
  $t = @(); if ($c.tasks) { $t = @($tasks | Where-Object { $_.TaskName -match $c.tasks } | ForEach-Object {
      [pscustomobject]@{ name = "$($_.TaskName)"; path = "$($_.TaskPath)"; enabled = ("$($_.State)" -ne 'Disabled') } }) }
  $a = @(); if ($c.uninstall) { $a = @($apps | Where-Object { $_.DisplayName -match $c.uninstall } | ForEach-Object {
      [pscustomobject]@{ name = "$($_.DisplayName)"; uninstall = $_.UninstallString } } | Sort-Object name -Unique) }
  $mine = @($backup.services | Where-Object { $s.name -contains $_.name }).Count -gt 0 -or
          @($backup.tasks | Where-Object { $c.tasks -and $_.name -match $c.tasks }).Count -gt 0
  if ($p.Count -or $s.Count -or $t.Count -or $a.Count) {
    [pscustomobject]@{ id = $c.id; running = $p; services = $s; tasks = $t; installed = $a; disabledByUs = $mine }
  }
}
[Console]::Out.Write((ConvertTo-Json -InputObject @($out) -Depth 6 -Compress))
"#;

const ACT_PS: &str = r#"
$ErrorActionPreference = 'Continue'
$cat = $env:UNIRGB_CATALOG | ConvertFrom-Json
$action = $env:UNIRGB_ACTION
$backup = Read-UniBackup
$bs = [System.Collections.ArrayList]@($backup.services)
$bt = [System.Collections.ArrayList]@($backup.tasks)
$svcs = @(Get-CimInstance Win32_Service)
foreach ($c in $cat) {
  $mine = @($svcs | Where-Object { Test-UniMatch $c $_ })
  if ($action -eq 'restore') {
    foreach ($b in @($bs)) {
      if ($mine.Name -contains $b.name) {
        $mode = switch ($b.startMode) { 'Auto' { 'Automatic' } 'Disabled' { 'Disabled' } default { 'Manual' } }
        Set-Service -Name $b.name -StartupType $mode
        if ($mode -eq 'Automatic') { Start-Service -Name $b.name -ErrorAction SilentlyContinue }
        [void]$bs.Remove($b)
      }
    }
    foreach ($b in @($bt)) {
      if ($c.tasks -and $b.name -match $c.tasks) {
        Enable-ScheduledTask -TaskName $b.name -TaskPath $b.path -ErrorAction SilentlyContinue | Out-Null
        [void]$bt.Remove($b)
      }
    }
    continue
  }
  if ($action -eq 'disable') {
    foreach ($s in $mine) {
      if (-not ($bs | Where-Object { $_.name -eq $s.Name })) {
        [void]$bs.Add([pscustomobject]@{ name = $s.Name; startMode = $s.StartMode })
      }
      Set-Service -Name $s.Name -StartupType Disabled
    }
    if ($c.tasks) {
      Get-ScheduledTask | Where-Object { $_.TaskName -match $c.tasks -and "$($_.State)" -ne 'Disabled' } | ForEach-Object {
        [void]$bt.Add([pscustomobject]@{ name = $_.TaskName; path = $_.TaskPath })
        Disable-ScheduledTask -TaskName $_.TaskName -TaskPath $_.TaskPath | Out-Null
      }
    }
  }
  # Watchdog services restart their siblings, so do two passes.
  foreach ($pass in 1..2) {
    foreach ($s in $mine) { Stop-Service -Name $s.Name -Force -NoWait -ErrorAction SilentlyContinue }
    Get-Process | Where-Object { $c.processes -contains $_.ProcessName } | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 700
  }
}
$path = Get-UniBackupPath
New-Item -ItemType Directory -Force -Path (Split-Path $path) | Out-Null
ConvertTo-Json -InputObject ([pscustomobject]@{ services = @($bs); tasks = @($bt) }) -Depth 4 | Set-Content -LiteralPath $path -Encoding UTF8
"#;

fn catalog_json(ids: Option<&[String]>) -> String {
    let list: Vec<&KnownApp> = CATALOG.iter().filter(|c| ids.map_or(true, |ids| ids.iter().any(|i| i == c.id))).collect();
    serde_json::to_string(&list).unwrap_or_else(|_| "[]".into())
}

#[cfg(windows)]
fn powershell(script: &str, envs: &[(&str, String)]) -> Result<String, String> {
    let full = crate::installer::wrap_ps(&format!("{BACKUP_FN}\n{script}"));
    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-EncodedCommand",
        &crate::installer::encode_ps_utf16le(&full),
    ])
    .creation_flags(CREATE_NO_WINDOW);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let out = cmd.output().map_err(|e| format!("PowerShell: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[cfg(not(windows))]
fn powershell(_script: &str, _envs: &[(&str, String)]) -> Result<String, String> {
    Ok("[]".into())
}

pub fn scan_blocking() -> Result<Vec<Conflict>, String> {
    let raw = powershell(SCAN_PS, &[("UNIRGB_CATALOG", catalog_json(None))])?;
    let raw = raw.trim().trim_start_matches('\u{feff}');
    let hits: Vec<RawHit> = if raw.is_empty() || raw == "null" {
        Vec::new()
    } else if raw.starts_with('{') {
        // A single object if PowerShell unwrapped the array.
        vec![serde_json::from_str(raw).map_err(|e| format!("scan: {e}"))?]
    } else {
        serde_json::from_str(raw).map_err(|e| format!("scan: {e}"))?
    };
    Ok(hits
        .into_iter()
        .filter_map(|h| {
            let k = CATALOG.iter().find(|c| c.id == h.id)?;
            let active = !h.running.is_empty() || h.services.iter().any(|s| s.running);
            Some(Conflict {
                id: h.id,
                name: k.name.into(),
                vendor: k.vendor.into(),
                warning: k.warning.map(Into::into),
                running: h.running,
                services: h.services,
                tasks: h.tasks,
                installed: h.installed,
                disabled_by_us: h.disabled_by_us,
                active,
            })
        })
        .collect())
}

/// Runs inside the elevated helper: `--conflicts <stop|disable|restore> --ids a,b`.
pub fn elevated(action: &str, ids: &str) -> Result<(), String> {
    if !matches!(action, "stop" | "disable" | "restore") {
        return Err(format!("unknown action {action}"));
    }
    let ids: Vec<String> = ids.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    powershell(ACT_PS, &[("UNIRGB_CATALOG", catalog_json(Some(&ids))), ("UNIRGB_ACTION", action.to_string())])
        .map(|_| ())
}

/// Launches the vendor's own uninstaller for every matching installed entry.
#[cfg(windows)]
fn launch_uninstallers(c: &Conflict) -> Result<usize, String> {
    let mut n = 0;
    for app in &c.installed {
        let Some(cmdline) = app.uninstall.as_deref().map(str::trim).filter(|s| !s.is_empty()) else { continue };
        // `MsiExec /I{GUID}` opens "modify/repair"; `/X` is the uninstall.
        let cmdline = if cmdline.to_ascii_lowercase().starts_with("msiexec") {
            cmdline.replacen("/I{", "/X{", 1).replacen("/i{", "/X{", 1)
        } else {
            cmdline.to_string()
        };
        Command::new("cmd.exe")
            .raw_arg(format!("/S /C \"{cmdline}\""))
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("{}: {e}", app.name))?;
        n += 1;
    }
    Ok(n)
}

#[cfg(not(windows))]
fn launch_uninstallers(_c: &Conflict) -> Result<usize, String> {
    Err("Только для Windows".into())
}

// ---------------------------------------------------------------------------
// Glue
// ---------------------------------------------------------------------------

fn state(app: &AppHandle) -> Arc<Conflicts> {
    app.state::<Arc<Conflicts>>().inner().clone()
}

pub fn rescan(app: &AppHandle) -> ConflictsState {
    let c = state(app);
    c.modify(app, |s| s.busy = true);
    let result = scan_blocking();
    c.modify(app, |s| {
        s.busy = false;
        s.scanned = true;
        match result {
            Ok(items) => {
                s.items = items;
                s.message = None;
            }
            Err(e) => s.message = Some(format!("Сканирование: {e}")),
        }
    });
    c.get()
}

#[tauri::command]
pub fn get_conflicts(c: State<'_, Arc<Conflicts>>) -> ConflictsState {
    c.get()
}

#[tauri::command]
pub async fn scan_conflicts(app: AppHandle) -> Result<ConflictsState, String> {
    tauri::async_runtime::spawn_blocking(move || rescan(&app)).await.map_err(|e| e.to_string())
}

/// `action`: `stop` | `disable` | `restore` (elevated) or `uninstall`.
#[tauri::command]
pub async fn resolve_conflict(app: AppHandle, id: String, action: String) -> Result<ConflictsState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let st = state(&app);
        st.modify(&app, |s| {
            s.busy = true;
            s.message = None;
        });
        let result: Result<(), String> = match action.as_str() {
            "uninstall" => match st.get().items.iter().find(|c| c.id == id) {
                Some(c) => launch_uninstallers(c).and_then(|n| {
                    if n == 0 {
                        Err("Для этой программы не найден деинсталлятор".into())
                    } else {
                        Ok(())
                    }
                }),
                None => Err("Программа не найдена — пересканируйте".into()),
            },
            "stop" | "disable" | "restore" => crate::components::run_elevated_args(&[
                "--conflicts".to_string(),
                action.clone(),
                "--ids".to_string(),
                id.clone(),
            ]),
            other => Err(format!("Неизвестное действие {other}")),
        };
        st.modify(&app, |s| s.busy = false);
        let snapshot = rescan(&app);
        if result.is_ok() && action != "uninstall" {
            // Controllers may have been held by the vendor app: refresh devices.
            if let Some(core) = app.try_state::<Arc<crate::state::Core>>() {
                core.lock().reconnect = true;
            }
        }
        if let Err(e) = &result {
            st.modify(&app, |s| s.message = Some(e.clone()));
        }
        result.map(|_| snapshot)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_consistent() {
        let mut ids: Vec<&str> = CATALOG.iter().map(|c| c.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), CATALOG.len(), "duplicate ids");
        let json = catalog_json(Some(&["lianli".to_string()]));
        assert!(json.contains("LConnectServiceWatcher"));
        assert!(json.contains("\"servicePath\""));
        assert!(!json.contains("\"asus\""));
    }
}
