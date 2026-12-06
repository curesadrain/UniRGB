import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Rgb = [number, number, number];

export type EffectKind = "off" | "static" | "breathing" | "spectrum" | "wave" | "comet" | "gradient" | "ambilight";

export type Corner = "bottomLeft" | "topLeft" | "topRight" | "bottomRight";

export interface AmbilightCfg {
  monitor: number;
  start: Corner;
  clockwise: boolean;
  top: number;
  right: number;
  bottom: number;
  left: number;
  skip: number;
  depth: number;
  smoothing: number;
  saturation: number;
}

export interface Effect {
  kind: EffectKind;
  colors: Rgb[];
  speed: number;
  brightness: number;
  reverse: boolean;
  /** Filled in by the backend with defaults when missing. */
  ambilight?: AmbilightCfg;
}

export interface MonitorInfo {
  index: number;
  name: string;
  x: number;
  y: number;
  width: number;
  height: number;
  primary: boolean;
}

export type BootOutcome =
  | { result: "hardware"; mode: string }
  | { result: "windows"; mode: string }
  | { result: "failed"; error: string };

export type BootDeviceReport = { id: string; name: string } & BootOutcome;

export interface BootReport {
  devices: BootDeviceReport[];
  profileInstalled: boolean;
  profileError: string | null;
}

export interface DeviceAssignment {
  effect: Effect;
  zones: Record<string, Effect>;
}

export interface LightingState {
  power: boolean;
  masterBrightness: number;
  sync: boolean;
  syncEffect: Effect;
  devices: Record<string, DeviceAssignment>;
}

export interface Matrix {
  height: number;
  width: number;
  map: number[];
}

export interface Zone {
  name: string;
  kind: "single" | "linear" | "matrix";
  start: number;
  ledsCount: number;
  ledsMin: number;
  ledsMax: number;
  matrix: Matrix | null;
}

export interface Device {
  index: number;
  id: string;
  name: string;
  vendor: string;
  description: string;
  version: string;
  serial: string;
  location: string;
  kind: string;
  modes: { name: string; value: number; flags: number }[];
  activeMode: number;
  zones: Zone[];
  ledCount: number;
}

export interface Settings {
  host: string;
  port: number;
  autoConnect: boolean;
  demo: boolean;
  startMinimized: boolean;
  minimizeToTray: boolean;
  checkUpdatesOnStart: boolean;
  theme: "dark" | "light";
  fps: number;
  bootColor: Rgb;
  bootEnabled: boolean;
}

export interface Profile {
  name: string;
  lighting: LightingState;
  updatedAt: number;
}

export type ConnStatus =
  | { state: "disconnected" }
  | { state: "connecting" }
  | { state: "connected"; address: string; protocol: number }
  | { state: "demo" }
  | { state: "error"; message: string };

export type UpdateStatus =
  | { state: "idle" }
  | { state: "checking" }
  | { state: "upToDate" }
  | { state: "available"; version: string; notes: string; url: string; size: number }
  | { state: "downloading"; version: string; percent: number }
  | { state: "installing"; version: string }
  | { state: "error"; message: string };

export type OpenRgbUpdate =
  | { state: "idle" }
  | { state: "checking" }
  | { state: "upToDate" }
  | { state: "available"; version: string; url: string | null; size: number }
  | { state: "downloading"; version: string; percent: number }
  | { state: "installing"; version: string }
  | { state: "error"; message: string };

/** How the OpenRGB SDK server is provided. */
export type HostMode = "none" | "external" | "service" | "user";

export interface ComponentsInfo {
  supported: boolean;
  mode: HostMode;
  openrgbVersion: string | null;
  bundledOpenrgb: string;
  bundledPawnio: string;
  pawnioInstalled: boolean;
  serviceInstalled: boolean;
  fansSupported: boolean;
  fansInstalled: boolean;
  fansRunning: boolean;
  fansOutdated: boolean;
  usbpcapInstalled: boolean;
  busy: boolean;
  update: OpenRgbUpdate;
  message: string | null;
}

export interface ConflictSvc {
  name: string;
  display: string;
  running: boolean;
  startMode: string;
}

export interface Conflict {
  id: string;
  name: string;
  vendor: string;
  warning: string | null;
  running: string[];
  services: ConflictSvc[];
  tasks: { name: string; path: string; enabled: boolean }[];
  installed: { name: string; uninstall: string | null }[];
  disabledByUs: boolean;
  active: boolean;
}

export interface ConflictsState {
  scanned: boolean;
  busy: boolean;
  items: Conflict[];
  message: string | null;
}

export interface FanPoint {
  t: number;
  p: number;
}

export interface FanCurve {
  id: string;
  name: string;
  sensors: string[];
  points: FanPoint[];
  hysteresis: number;
}

export interface FanAssignment {
  mode: "default" | "fixed" | "curve";
  percent: number;
  curve: string;
  minPercent: number;
}

export interface FansConfig {
  version: number;
  curves: FanCurve[];
  assignments: Record<string, FanAssignment>;
  names: Record<string, string>;
  hubFans?: Record<string, number[]>;
}

export interface FanControlInfo {
  id: string;
  name: string;
  device: string;
  kind: "fan" | "pump";
  floor: number;
  rpm: number | null;
  duty: number | null;
  managed: boolean;
  resetDescription: string;
}

export interface FansState {
  version: string;
  controls: FanControlInfo[];
  temps: { id: string; name: string; device: string; value: number | null }[];
  rpms: { id: string; name: string; device: string; rpm: number | null }[];
  curves: Record<string, number>;
  config: FansConfig;
  errors: string[];
  hubs?: { key: string; name: string; groups: number; fans: number[] | null }[];
}

export type ConflictAction = "stop" | "disable" | "restore" | "uninstall";

export interface Snapshot {
  settings: Settings;
  lighting: LightingState;
  profiles: Profile[];
  devices: Device[];
  status: ConnStatus;
  update: UpdateStatus;
  components: ComponentsInfo;
  conflicts: ConflictsState;
  autostart: boolean;
  version: string;
}

export type LaunchMode = "app" | "setup" | "uninstall";

export interface InstallDefaults {
  installDir: string;
  exeSizeBytes: number;
  existingInstall: boolean;
  version: string;
  platform: "windows" | "linux";
}

export interface InstallOptions {
  installDir: string;
  desktopShortcut: boolean;
  startMenuShortcut: boolean;
  autostart: boolean;
}

export interface InstallResult {
  exePath: string;
}

/** Device id → hex string of LED colors ("rrggbb" per LED). */
export type Frame = Record<string, string>;

export { DEFAULT_EFFECT } from "./defaults";

type WebApi = typeof import("./webFallback")["webApi"];

const isTauri = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

// The browser fallback (demo rig + localStorage) is only needed outside Tauri,
// so it is code-split and never loaded inside the desktop app.
let webApiPromise: Promise<WebApi> | null = null;
const web = <T,>(fn: (w: WebApi) => Promise<T>): Promise<T> => {
  webApiPromise ??= import("./webFallback").then((m) => m.webApi);
  return webApiPromise.then(fn);
};

const call = <T,>(cmd: string, args: Record<string, unknown> | undefined, fallback: (w: WebApi) => Promise<T>) =>
  isTauri() ? invoke<T>(cmd, args) : web(fallback);

export const api = {
  launchMode: () => call<LaunchMode>("get_launch_mode", undefined, (w) => w.launchMode()),
  snapshot: () => call<Snapshot>("get_snapshot", undefined, (w) => w.snapshot()),
  setLighting: (lighting: LightingState) => call<void>("set_lighting", { lighting }, (w) => w.setLighting(lighting)),
  updateSettings: (settings: Settings) =>
    call<Settings>("update_settings", { settings }, (w) => w.updateSettings(settings)),
  reconnect: () => call<void>("reconnect", undefined, (w) => w.reconnect()),
  saveProfile: (name: string) => call<Profile[]>("save_profile", { name }, (w) => w.saveProfile(name)),
  applyProfile: (name: string) => call<LightingState>("apply_profile", { name }, (w) => w.applyProfile(name)),
  deleteProfile: (name: string) => call<Profile[]>("delete_profile", { name }, (w) => w.deleteProfile(name)),
  setAutostart: (enabled: boolean) => call<boolean>("set_autostart", { enabled }, (w) => w.setAutostart(enabled)),
  checkForUpdates: () => call<UpdateStatus>("check_for_updates", undefined, (w) => w.checkForUpdates()),
  installUpdate: () => call<void>("install_update", undefined, (w) => w.installUpdate()),
  installDefaults: () => call<InstallDefaults>("get_install_defaults", undefined, (w) => w.installDefaults()),
  performInstall: (opts: InstallOptions) =>
    call<InstallResult>("perform_install", { opts }, (w) => w.performInstall(opts)),
  finishInstall: (args: { launch: boolean; exePath: string | null; portable: boolean }) =>
    call<void>("finish_install", args, (w) => w.finishInstall(args)),
  performUninstall: (removeData: boolean) =>
    call<void>("perform_uninstall", { removeData }, (w) => w.performUninstall(removeData)),
  closeWindow: () => call<void>("close_window", undefined, (w) => w.closeWindow()),
  components: () => call<ComponentsInfo>("get_components", undefined, (w) => w.components()),
  installComponents: () => call<ComponentsInfo>("install_components", undefined, (w) => w.components()),
  checkOpenRgbUpdate: () =>
    call<OpenRgbUpdate>("check_openrgb_update", undefined, async () => ({ state: "upToDate" }) as OpenRgbUpdate),
  installOpenRgbUpdate: () => call<void>("install_openrgb_update", undefined, async () => {}),
  scanConflicts: () =>
    call<ConflictsState>("scan_conflicts", undefined, async () => ({ scanned: true, busy: false, items: [], message: null })),
  resolveConflict: (id: string, action: ConflictAction) =>
    call<ConflictsState>("resolve_conflict", { id, action }, async () => ({
      scanned: true,
      busy: false,
      items: [],
      message: null,
    })),
  fansState: () => call<FansState>("fans_state", undefined, (w) => w.fansState()),
  fansSetConfig: (config: FansConfig) =>
    call<FansState>("fans_set_config", { config }, (w) => w.fansSetConfig(config)),
  fansResetAll: () => call<FansState>("fans_reset_all", undefined, (w) => w.fansResetAll()),
  fansRescan: () => call<FansState>("fans_rescan", undefined, (w) => w.fansState()),
  applyBootLighting: (color: Rgb, save: boolean) =>
    call<BootReport>("apply_boot_lighting", { color, save }, (w) => w.applyBootLighting(color, save)),
  disableBootLighting: () => call<void>("disable_boot_lighting", undefined, (w) => w.disableBootLighting()),
  resizeZones: (deviceId: string, sizes: { zone: string; size: number }[]) =>
    call<void>("resize_zones", { deviceId, sizes }, (w) => w.resizeZones(deviceId, sizes)),
  listMonitors: () => call<MonitorInfo[]>("list_monitors", undefined, (w) => w.listMonitors()),
  /** Learning-mode commands of the UniRGB service (usbStatus, usbDevices, capture*, learned*). */
  serviceCall: (body: Record<string, unknown>) =>
    call<unknown>("service_call", { body }, (w) => w.serviceCall(body)),
  installUsbpcap: () => call<ComponentsInfo>("install_usbpcap", undefined, (w) => w.components()),
  dragWindow: () => (isTauri() ? invoke<void>("drag_window") : Promise.resolve()),
  /** Tells the engine whether anyone is looking at the live preview. */
  setUiVisible: (visible: boolean) =>
    isTauri() ? invoke<void>("set_ui_visible", { visible }) : Promise.resolve(),
};

export function on<T>(event: string, cb: (payload: T) => void): Promise<UnlistenFn> {
  return isTauri() ? listen<T>(event, (e) => cb(e.payload)) : web((w) => w.on<T>(event, cb));
}
