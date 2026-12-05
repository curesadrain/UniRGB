import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Rgb = [number, number, number];

export type EffectKind = "off" | "static" | "breathing" | "spectrum" | "wave" | "comet" | "gradient";

export interface Effect {
  kind: EffectKind;
  colors: Rgb[];
  speed: number;
  brightness: number;
  reverse: boolean;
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

export interface Snapshot {
  settings: Settings;
  lighting: LightingState;
  profiles: Profile[];
  devices: Device[];
  status: ConnStatus;
  update: UpdateStatus;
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

import { webApi } from "./webFallback";

const isTauri = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export const api = {
  launchMode: () => (isTauri() ? invoke<LaunchMode>("get_launch_mode") : webApi.launchMode()),
  snapshot: () => (isTauri() ? invoke<Snapshot>("get_snapshot") : webApi.snapshot()),
  setLighting: (lighting: LightingState) =>
    isTauri() ? invoke<void>("set_lighting", { lighting }) : webApi.setLighting(lighting),
  updateSettings: (settings: Settings) =>
    isTauri() ? invoke<Settings>("update_settings", { settings }) : webApi.updateSettings(settings),
  reconnect: () => (isTauri() ? invoke<void>("reconnect") : webApi.reconnect()),
  saveProfile: (name: string) =>
    isTauri() ? invoke<Profile[]>("save_profile", { name }) : webApi.saveProfile(name),
  applyProfile: (name: string) =>
    isTauri() ? invoke<LightingState>("apply_profile", { name }) : webApi.applyProfile(name),
  deleteProfile: (name: string) =>
    isTauri() ? invoke<Profile[]>("delete_profile", { name }) : webApi.deleteProfile(name),
  setAutostart: (enabled: boolean) =>
    isTauri() ? invoke<boolean>("set_autostart", { enabled }) : webApi.setAutostart(enabled),
  checkForUpdates: () =>
    isTauri() ? invoke<UpdateStatus>("check_for_updates") : webApi.checkForUpdates(),
  installUpdate: () =>
    isTauri() ? invoke<void>("install_update") : webApi.installUpdate(),
  installDefaults: () =>
    isTauri() ? invoke<InstallDefaults>("get_install_defaults") : webApi.installDefaults(),
  performInstall: (opts: InstallOptions) =>
    isTauri() ? invoke<InstallResult>("perform_install", { opts }) : webApi.performInstall(opts),
  finishInstall: (args: { launch: boolean; exePath: string | null; portable: boolean }) =>
    isTauri() ? invoke<void>("finish_install", args) : webApi.finishInstall(args),
  performUninstall: (removeData: boolean) =>
    isTauri() ? invoke<void>("perform_uninstall", { removeData }) : webApi.performUninstall(removeData),
  closeWindow: () => (isTauri() ? invoke<void>("close_window") : webApi.closeWindow()),
  dragWindow: () => (isTauri() ? invoke<void>("drag_window") : Promise.resolve()),
};

export function on<T>(event: string, cb: (payload: T) => void): Promise<UnlistenFn> {
  return isTauri() ? listen<T>(event, (e) => cb(e.payload)) : webApi.on<T>(event, cb);
}

export const DEFAULT_EFFECT: Effect = {
  kind: "static",
  colors: [
    [255, 255, 255],
    [215, 25, 33],
  ],
  speed: 0.5,
  brightness: 1,
  reverse: false,
};
