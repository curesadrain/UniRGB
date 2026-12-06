import type {
  AmbilightCfg,
  BootReport,
  MonitorInfo,
  FansConfig,
  FansState,
  ComponentsInfo,
  ConnStatus,
  Device,
  Effect,
  Frame,
  InstallDefaults,
  InstallOptions,
  InstallResult,
  LaunchMode,
  LightingState,
  Profile,
  Rgb,
  Settings,
  Snapshot,
  UpdateStatus,
  Zone,
} from "./api";
import { hsvToRgb } from "./color";
import { DEFAULT_AMBILIGHT, DEFAULT_EFFECT } from "./defaults";

type Listener = (payload: unknown) => void;

const listeners = new Map<string, Set<Listener>>();

function emit(event: string, payload: unknown) {
  listeners.get(event)?.forEach((cb) => cb(payload));
}

function linear(name: string, ledsCount: number, start: number, min = ledsCount, max = ledsCount): Zone {
  return {
    name,
    kind: ledsCount === 1 ? "single" : "linear",
    start,
    ledsCount,
    ledsMin: min,
    ledsMax: max,
    matrix: null,
  };
}

/** Sizes of resizable demo zones ("device|zone" → LEDs), changed via resizeZones. */
const demoSizes: Record<string, number> = {};

function keyboardZone(): Zone {
  const rows = [13, 17, 17, 16, 15, 11];
  const width = 17;
  const height = rows.length;
  const U32_MAX = 0xffffffff;
  const map = new Array<number>(width * height).fill(U32_MAX);
  let led = 0;
  rows.forEach((count, r) => {
    for (let c = 0; c < count; c++) {
      const col = count >= width ? c : Math.round((c * (width - 1)) / (count - 1));
      map[r * width + col] = led++;
    }
  });
  return {
    name: "Keyboard",
    kind: "matrix",
    start: 0,
    ledsCount: led,
    ledsMin: led,
    ledsMax: led,
    matrix: { height, width, map },
  };
}

function makeDemoDevices(): Array<Device & { positions: number[] }> {
  const specs: Array<{
    kind: string;
    name: string;
    vendor: string;
    zones: Array<[string, number] | [string, number, number, number]> | Zone[];
  }> = [
    {
      kind: "motherboard",
      name: "ROG STRIX X670E-E",
      vendor: "ASUS",
      zones: [
        ["Aura Mainboard", 6],
        ["Addressable Header 1", 24],
        ["Addressable Header 2", 0, 0, 120],
      ],
    },
    {
      kind: "cooler",
      name: "Lian Li Uni Hub - SL Infinity",
      vendor: "Lian Li",
      zones: [1, 2, 3, 4, 5, 6, 7, 8].map((i) => [`Channel ${i}`, 0, 0, 96] as [string, number, number, number]),
    },
    {
      kind: "cooler",
      name: "Lian Li GAII Trinity",
      vendor: "Lian Li",
      zones: [["GAII Trinity", 2]],
    },
    {
      kind: "ledstrip",
      name: "Robobloq Monitor Light Strip",
      vendor: "Robobloq",
      zones: [["Light Strip", 75]],
    },
    {
      kind: "gpu",
      name: "GeForce RTX 4080 SUPER",
      vendor: "NVIDIA",
      zones: [
        ["Logo", 1],
        ["Light Bar", 18],
      ],
    },
    {
      kind: "dram",
      name: "Vengeance RGB DDR5",
      vendor: "Corsair",
      zones: [
        ["DIMM 1", 10],
        ["DIMM 2", 10],
      ],
    },
    {
      kind: "cooler",
      name: "UNI FAN SL-INF 120",
      vendor: "Lian Li",
      zones: [
        ["Fan 1", 16],
        ["Fan 2", 16],
        ["Fan 3", 16],
      ],
    },
    {
      kind: "keyboard",
      name: "K8 Pro",
      vendor: "Keychron",
      zones: [keyboardZone()],
    },
    {
      kind: "mouse",
      name: "G502 X PLUS",
      vendor: "Logitech",
      zones: [
        ["Logo", 1],
        ["Strip", 8],
      ],
    },
    {
      kind: "ledstrip",
      name: "Desk Strip",
      vendor: "Generic",
      zones: [["Strip", 60]],
    },
  ];

  return specs.map((s, index) => {
    let start = 0;
    const zones: Zone[] = s.zones.map((z) => {
      if (Array.isArray(z)) {
        const resizable = z.length === 4;
        const n = resizable ? (demoSizes[`${s.name}|${z[0]}`] ?? z[1]) : z[1];
        const zone = resizable ? linear(z[0], n, start, z[2], z[3]) : linear(z[0], n, start);
        start += n;
        return zone;
      }
      const zone = { ...z, start };
      start += z.ledsCount;
      return zone;
    });
    const ledCount = start;
    const positions = new Array<number>(ledCount).fill(0);
    for (const z of zones) {
      const n = z.ledsCount;
      for (let i = 0; i < n; i++) {
        positions[z.start + i] = n <= 1 ? 0.5 : i / (n - 1);
      }
      if (z.matrix && z.matrix.width > 0) {
        const { width, height, map } = z.matrix;
        for (let r = 0; r < height; r++) {
          for (let c = 0; c < width; c++) {
            const led = map[r * width + c];
            if (led !== 0xffffffff && led < n) {
              positions[z.start + led] = width <= 1 ? 0.5 : c / (width - 1);
            }
          }
        }
      }
    }
    const location = `DEMO:${index}`;
    return {
      index,
      id: `${s.name}|${location}|`,
      name: s.name,
      vendor: s.vendor,
      description: "Демо-устройство",
      version: "1.0",
      serial: "",
      location,
      kind: s.kind,
      modes: [{ name: "Direct", value: 0, flags: 32 }],
      activeMode: 0,
      zones,
      ledCount,
      positions,
    };
  });
}

function scale([r, g, b]: Rgb, k: number): Rgb {
  const c = Math.max(0, Math.min(1, k));
  return [Math.round(r * c), Math.round(g * c), Math.round(b * c)];
}

function lerp(a: Rgb, b: Rgb, k: number): Rgb {
  const c = Math.max(0, Math.min(1, k));
  return [
    Math.round(a[0] + (b[0] - a[0]) * c),
    Math.round(a[1] + (b[1] - a[1]) * c),
    Math.round(a[2] + (b[2] - a[2]) * c),
  ];
}

function mod1(x: number): number {
  return ((x % 1) + 1) % 1;
}

function renderZone(effect: Effect, t: number, positions: number[], offset: number, span: number): Rgb[] {
  const b = Math.max(0, Math.min(1, effect.brightness));
  const c0: Rgb = effect.colors[0] ?? [255, 255, 255];
  const c1: Rgb = effect.colors[1] ?? [215, 25, 33];
  const s = Math.max(0, Math.min(1, effect.speed));
  const rate = 0.05 + s * s * 1.5;
  const dir = effect.reverse ? -1 : 1;
  const out: Rgb[] = new Array(positions.length);

  switch (effect.kind) {
    case "ambilight":
      return renderAmbilight(effect, t, positions.length);
    case "off":
      return out.fill([0, 0, 0]);
    case "static":
      return out.fill(scale(c0, b));
    case "breathing": {
      let k = 0.5 - 0.5 * Math.cos(Math.PI * 2 * mod1(t * rate));
      k = k * k * (3 - 2 * k);
      return out.fill(scale(c0, k * b));
    }
    case "spectrum": {
      const h = mod1(t * rate * 0.25 * dir);
      return out.fill(hsvToRgb(h, 1, b));
    }
    case "wave": {
      const ph = mod1(t * rate * 0.5);
      for (let i = 0; i < positions.length; i++) {
        out[i] = hsvToRgb(mod1(offset + span * positions[i] - ph * dir), 1, b);
      }
      return out;
    }
    case "comet": {
      const head = mod1(t * rate * 0.6);
      const tail = 0.35;
      for (let i = 0; i < positions.length; i++) {
        let p = mod1(offset + span * positions[i]);
        if (effect.reverse) p = 1 - p;
        const d = mod1(head - p);
        const k = d < tail ? (1 - d / tail) ** 2 : 0;
        out[i] = lerp(scale(c1, 0.06 * b), scale(c0, b), k);
      }
      return out;
    }
    case "gradient": {
      const flow = mod1(t * s * 0.3);
      for (let i = 0; i < positions.length; i++) {
        const x = mod1(offset + span * positions[i] - flow * dir);
        const k = 1 - Math.abs(2 * x - 1);
        out[i] = scale(lerp(c0, c1, k), b);
      }
      return out;
    }
  }
}

/** Same strip layout as `ambilight.rs`: region per LED, `null` when off-screen. */
function ambiLayout(cfg: AmbilightCfg, n: number): Array<[number, number, number, number] | null> {
  let { top: t, right: r, bottom: b, left: l } = cfg;
  if (t + r + b + l === 0) {
    const usable = Math.max(0, n - cfg.skip);
    const side = Math.round(usable / (2 + 16 / 9));
    l = side;
    r = side;
    t = Math.max(0, usable - 2 * side);
    b = 0;
  }
  const counts: Record<string, number> = { top: t, right: r, bottom: b, left: l };
  const cw = ["top", "right", "bottom", "left"];
  const first = { topLeft: 0, topRight: 1, bottomRight: 2, bottomLeft: 3 }[cfg.start];
  const d = Math.max(0.02, Math.min(0.5, cfg.depth));
  const ring: Array<[number, number, number, number]> = [];
  for (let i = 0; i < 4; i++) {
    const side = cw[(first + i) % 4];
    const k = counts[side];
    for (let j = 0; j < k; j++) {
      const a0 = j / k;
      const a1 = (j + 1) / k;
      ring.push(
        side === "top"
          ? [a0, 0, a1, d]
          : side === "right"
            ? [1 - d, a0, 1, a1]
            : side === "bottom"
              ? [1 - a1, 1 - d, 1 - a0, 1]
              : [0, 1 - a1, d, 1 - a0]
      );
    }
  }
  if (!cfg.clockwise) ring.reverse();
  const out: Array<[number, number, number, number] | null> = new Array(Math.min(cfg.skip, n)).fill(null);
  out.push(...ring);
  while (out.length < n) out.push(null);
  return out.slice(0, n);
}

/** Fake "screen" for the browser demo: hue sweeps horizontally, darker at the bottom. */
function fakeScreen(x: number, y: number, t: number): Rgb {
  return hsvToRgb(mod1(x * 0.8 + t * 0.05), 0.9, 1 - y * 0.6);
}

function renderAmbilight(effect: Effect, t: number, n: number): Rgb[] {
  const cfg = { ...DEFAULT_AMBILIGHT, ...effect.ambilight };
  const b = Math.max(0, Math.min(1, effect.brightness));
  return ambiLayout(cfg, n).map((r) => (r ? scale(fakeScreen((r[0] + r[2]) / 2, (r[1] + r[3]) / 2, t), b) : [0, 0, 0]));
}

function loadJson<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw ? { ...fallback, ...JSON.parse(raw) } : fallback;
  } catch {
    return fallback;
  }
}

let demoDevices = makeDemoDevices();

let settings: Settings = loadJson<Settings>("unirgb.settings", {
  host: "127.0.0.1",
  port: 6742,
  autoConnect: true,
  demo: true,
  startMinimized: false,
  minimizeToTray: true,
  checkUpdatesOnStart: true,
  theme: "dark",
  fps: 30,
  bootColor: [255, 255, 255],
  bootEnabled: false,
});

let lighting: LightingState = loadJson<LightingState>("unirgb.lighting", {
  power: true,
  masterBrightness: 1,
  sync: true,
  syncEffect: { ...DEFAULT_EFFECT, kind: "wave" },
  devices: {},
});

let profiles: Profile[] = (() => {
  try {
    const raw = localStorage.getItem("unirgb.profiles");
    return raw ? JSON.parse(raw) : [];
  } catch {
    return [];
  }
})();

let autostart = false;
let loopStarted = false;
const t0 = performance.now();

const components: ComponentsInfo = {
  supported: false,
  mode: "none",
  openrgbVersion: null,
  bundledOpenrgb: "1.1",
  bundledPawnio: "2.2.0",
  pawnioInstalled: false,
  serviceInstalled: false,
  fansSupported: false,
  fansInstalled: false,
  fansRunning: false,
  fansOutdated: false,
  usbpcapInstalled: true,
  busy: false,
  update: { state: "idle" },
  message: null,
};

function currentStatus(): ConnStatus {
  return settings.demo
    ? { state: "demo" }
    : { state: "error", message: "Браузерный режим: запустите через Tauri для подключения к OpenRGB SDK" };
}

function activeDevices() {
  return settings.demo ? demoDevices : [];
}

function startLoop() {
  if (loopStarted) return;
  loopStarted = true;
  const tick = () => {
    const devs = activeDevices();
    if (devs.length > 0) {
      const t = (performance.now() - t0) / 1000;
      const total = devs.reduce((n, d) => n + d.ledCount, 0) || 1;
      let globalStart = 0;
      const frame: Frame = {};
      for (const dev of devs) {
        if (!lighting.power) {
          frame[dev.id] = "000000".repeat(dev.ledCount);
          globalStart += dev.ledCount;
          continue;
        }
        const assign = lighting.devices[dev.id];
        const devTotal = Math.max(1, dev.ledCount);
        const colors: Rgb[] = new Array(dev.ledCount).fill([0, 0, 0]);
        for (const z of dev.zones) {
          const pos = dev.positions.slice(z.start, z.start + z.ledsCount);
          let eff: Effect;
          let offset = 0;
          let span = 1;
          if (lighting.sync) {
            eff = lighting.syncEffect;
            offset = (globalStart + z.start) / total;
            span = z.ledsCount / total;
          } else if (assign?.zones[z.name]) {
            eff = assign.zones[z.name];
          } else {
            eff = assign?.effect ?? DEFAULT_EFFECT;
            offset = z.start / devTotal;
            span = z.ledsCount / devTotal;
          }
          const rendered = renderZone(eff, t, pos, offset, span);
          if (!lighting.sync && z.ledsCount <= 16 && assign) {
            for (let i = 0; i < rendered.length; i++) {
              const own = assign.zones[`${z.name}#${i}`];
              if (own) rendered[i] = renderZone(own, t, [pos[i] ?? 0.5], 0, 1)[0];
            }
          }
          for (let i = 0; i < rendered.length; i++) {
            colors[z.start + i] = scale(rendered[i], lighting.masterBrightness);
          }
        }
        frame[dev.id] = colors
          .map(([r, g, b]) =>
            [r, g, b].map((v) => v.toString(16).padStart(2, "0")).join("")
          )
          .join("");
        globalStart += dev.ledCount;
      }
      emit("frame", frame);
    }
    window.setTimeout(tick, Math.round(1000 / Math.max(10, Math.min(60, settings.fps))));
  };
  tick();
}

// Demo fan rig for the browser preview (no hardware access).
let fansConfig: FansConfig = { version: 1, curves: [], assignments: {}, names: {} };
function fansDemo(): FansState {
  const t = (performance.now() - t0) / 1000;
  const cpu = 48 + Math.sin(t / 7) * 12;
  const controls = [
    ["lhm/lpc/nct6799d/0/control/0", "CPU Fan", "ASUS ProArt X670E-CREATOR WIFI", "fan"],
    ["lhm/lpc/nct6799d/0/control/1", "Chassis Fan 1", "ASUS ProArt X670E-CREATOR WIFI", "fan"],
    ["lhm/gpu-nvidia/0/control/1", "GPU Fan", "NVIDIA GeForce RTX 4090", "fan"],
    ["lianli-ga2/0/fan", "Вентиляторы радиатора", "Lian Li GALAHAD II Trinity", "fan"],
    ["lianli-ga2/0/pump", "Помпа", "Lian Li GALAHAD II Trinity", "pump"],
  ].map(([id, name, device, kind]) => {
    const a = fansConfig.assignments[id];
    const curve = a?.mode === "curve" ? fansConfig.curves.find((c) => c.id === a.curve) : undefined;
    let duty: number | null = null;
    if (a?.mode === "fixed") duty = a.percent;
    if (curve) {
      const pts = [...curve.points].sort((x, y) => x.t - y.t);
      duty = pts[pts.length - 1]?.p ?? 100;
      for (let i = 1; i < pts.length; i++) {
        if (cpu <= pts[i].t) {
          const k = (cpu - pts[i - 1].t) / Math.max(1, pts[i].t - pts[i - 1].t);
          duty = Math.max(pts[0].p, pts[i - 1].p + (pts[i].p - pts[i - 1].p) * Math.max(0, k));
          break;
        }
      }
    }
    const floor = kind === "pump" ? 50 : 0;
    if (duty != null) duty = Math.max(floor, duty);
    return {
      id,
      name,
      device,
      kind: kind as "fan" | "pump",
      floor,
      rpm: Math.round((duty ?? 45) * (kind === "pump" ? 32 : 18)),
      duty: duty == null ? null : Math.round(duty),
      managed: duty != null,
      resetDescription: kind === "pump" ? "фиксированно 100%" : "управление BIOS / видеокарты",
    };
  });
  return {
    version: "0.6.0",
    controls,
    temps: [
      { id: "lhm/amdcpu/0/temperature/2", name: "Core (Tctl/Tdie)", device: "AMD Ryzen 9 7950X3D", value: cpu },
      { id: "lhm/gpu-nvidia/0/temperature/0", name: "GPU Core", device: "NVIDIA GeForce RTX 4090", value: 41 + Math.sin(t / 11) * 6 },
      { id: "lhm/lpc/nct6799d/0/temperature/1", name: "Motherboard", device: "ASUS ProArt X670E-CREATOR WIFI", value: 34 },
    ],
    rpms: [],
    curves: {},
    config: fansConfig,
    errors: [],
  };
}

// Demo of the learning-mode service API.
let demoCapture: { packets: number; marks: number } | null = null;
const demoLearned: Array<{ id: string; name: string; deviceKind: string; leds: number }> = [];

export const webApi = {
  async serviceCall(body: Record<string, unknown>): Promise<unknown> {
    await new Promise((r) => setTimeout(r, 150));
    switch (body.cmd) {
      case "usbStatus":
        if (demoCapture) demoCapture.packets += 7;
        return { driverInstalled: true, filters: 2, capturing: !!demoCapture, packets: demoCapture?.packets ?? 0, error: null };
      case "usbDevices":
        return [
          { vid: 0x3554, pid: 0xf548, name: "2.4G Wireless Receiver", manufacturer: "Compx", hid: true, learned: false },
          { vid: 0x3554, pid: 0xf549, name: "2.4G Dual Mode Mouse", manufacturer: "compx", hid: true, learned: false },
          { vid: 0x0489, pid: 0xe0e2, name: null, manufacturer: null, hid: false, learned: false },
        ];
      case "captureStart":
        demoCapture = { packets: 0, marks: 0 };
        return { started: true };
      case "captureMark":
        if (demoCapture) demoCapture.marks++;
        return { packets: demoCapture?.packets ?? 0 };
      case "captureCancel":
        demoCapture = null;
        return {};
      case "captureStop": {
        const packets = demoCapture?.packets ?? 0;
        demoCapture = null;
        return {
          file: "C:\\ProgramData\\UniRGB\\captures\\3554-f548-demo.json",
          packets,
          result: {
            ok: true,
            log: [
              `Перехвачено пакетов от компьютера к устройству: ${packets}`,
              "Посылка цвета: 2 пакет(ов), длины 64, 64 байт",
              "Найдено светодиодов: 21, контрольные суммы: sum8",
              "Драйвер построен. Проверьте его на устройстве.",
            ],
            driver: { name: "Compx 2.4G Wireless Receiver", deviceKind: "keyboard", leds: 21, verified: false, notes: [], vid: 0x3554, pid: 0xf548 },
          },
        };
      }
      case "learnedTest":
        return {};
      case "learnedSave": {
        const d = body.driver as { name: string; deviceKind: string; leds: number };
        demoLearned.push({ id: "3554-f548", name: d.name, deviceKind: d.deviceKind, leds: d.leds });
        return { file: "demo" };
      }
      case "learnedList":
        return demoLearned;
      case "learnedDelete":
        return {};
      default:
        throw new Error(`unknown cmd ${String(body.cmd)}`);
    }
  },
  async applyBootLighting(color: Rgb, _save: boolean): Promise<BootReport> {
    await new Promise((r) => setTimeout(r, 600));
    settings = { ...settings, bootColor: color, bootEnabled: true };
    emit("settings", settings);
    return {
      devices: activeDevices().map((d) =>
        d.kind === "motherboard" || d.kind === "gpu"
          ? { id: d.id, name: d.name, result: "hardware" as const, mode: "Static" }
          : { id: d.id, name: d.name, result: "windows" as const, mode: d.kind === "cooler" ? "Direct" : "Static" }
      ),
      profileInstalled: true,
      profileError: null,
    };
  },
  async disableBootLighting(): Promise<void> {
    settings = { ...settings, bootEnabled: false };
    emit("settings", settings);
  },
  async resizeZones(deviceId: string, sizes: { zone: string; size: number }[]): Promise<void> {
    const dev = demoDevices.find((d) => d.id === deviceId);
    if (!dev) throw new Error("Устройство не найдено");
    for (const { zone, size } of sizes) demoSizes[`${dev.name}|${zone}`] = size;
    demoDevices = makeDemoDevices();
    emit("devices", activeDevices());
  },
  async listMonitors(): Promise<MonitorInfo[]> {
    return [{ index: 0, name: "DISPLAY1", x: 0, y: 0, width: 2560, height: 1440, primary: true }];
  },
  async fansState(): Promise<FansState> {
    return fansDemo();
  },
  async fansSetConfig(config: FansConfig): Promise<FansState> {
    fansConfig = JSON.parse(JSON.stringify(config));
    return fansDemo();
  },
  async fansResetAll(): Promise<FansState> {
    fansConfig = { ...fansConfig, assignments: {} };
    return fansDemo();
  },
  async snapshot(): Promise<Snapshot> {
    startLoop();
    return {
      settings,
      lighting,
      profiles,
      devices: activeDevices(),
      status: currentStatus(),
      update: { state: "idle" },
      components,
      conflicts: { scanned: true, busy: false, items: [], message: null },
      autostart,
      version: __APP_VERSION__,
    };
  },
  async checkForUpdates(): Promise<UpdateStatus> {
    emit("update", { state: "checking" } satisfies UpdateStatus);
    await new Promise((r) => setTimeout(r, 500));
    const res: UpdateStatus = { state: "upToDate" };
    emit("update", res);
    return res;
  },
  async installUpdate(): Promise<void> {
    /* browser stub */
  },
  async setLighting(next: LightingState): Promise<void> {
    lighting = next;
    try {
      localStorage.setItem("unirgb.lighting", JSON.stringify(lighting));
    } catch {
      /* ignore */
    }
  },
  async updateSettings(next: Settings): Promise<Settings> {
    const demoChanged = settings.demo !== next.demo;
    settings = next;
    try {
      localStorage.setItem("unirgb.settings", JSON.stringify(settings));
    } catch {
      /* ignore */
    }
    emit("settings", settings);
    if (demoChanged) {
      emit("devices", activeDevices());
      emit("status", currentStatus());
    }
    return settings;
  },
  async reconnect(): Promise<void> {
    emit("status", currentStatus());
    emit("devices", activeDevices());
  },
  async saveProfile(name: string): Promise<Profile[]> {
    const trimmed = name.trim();
    if (!trimmed) throw new Error("Имя профиля не может быть пустым");
    const entry: Profile = {
      name: trimmed,
      lighting: JSON.parse(JSON.stringify(lighting)),
      updatedAt: Math.floor(Date.now() / 1000),
    };
    const idx = profiles.findIndex((p) => p.name === trimmed);
    if (idx >= 0) profiles[idx] = entry;
    else profiles = [...profiles, entry];
    try {
      localStorage.setItem("unirgb.profiles", JSON.stringify(profiles));
    } catch {
      /* ignore */
    }
    return profiles;
  },
  async applyProfile(name: string): Promise<LightingState> {
    const found = profiles.find((p) => p.name === name);
    if (!found) throw new Error(`Профиль «${name}» не найден`);
    lighting = JSON.parse(JSON.stringify(found.lighting));
    return lighting;
  },
  async deleteProfile(name: string): Promise<Profile[]> {
    profiles = profiles.filter((p) => p.name !== name);
    try {
      localStorage.setItem("unirgb.profiles", JSON.stringify(profiles));
    } catch {
      /* ignore */
    }
    return profiles;
  },
  async setAutostart(enabled: boolean): Promise<boolean> {
    autostart = enabled;
    return autostart;
  },
  async components(): Promise<ComponentsInfo> {
    return components;
  },
  async launchMode(): Promise<LaunchMode> {
    const m = new URLSearchParams(window.location.search).get("mode");
    if (m === "setup" || m === "uninstall") return m;
    return "app";
  },
  async installDefaults(): Promise<InstallDefaults> {
    return {
      installDir: "C:\\Users\\User\\AppData\\Local\\Programs\\UniRGB",
      exeSizeBytes: 3_120_000,
      existingInstall: false,
      version: __APP_VERSION__,
      platform: "windows",
    };
  },
  async performInstall(opts: InstallOptions): Promise<InstallResult> {
    await new Promise((r) => setTimeout(r, 900));
    return { exePath: `${opts.installDir}\\UniRGB.exe` };
  },
  async finishInstall(_args: { launch: boolean; exePath: string | null; portable: boolean }): Promise<void> {
    window.location.search = "";
  },
  async performUninstall(_removeData: boolean): Promise<void> {
    await new Promise((r) => setTimeout(r, 700));
  },
  async closeWindow(): Promise<void> {
    window.close();
  },
  on<T>(event: string, cb: (payload: T) => void): Promise<() => void> {
    let set = listeners.get(event);
    if (!set) {
      set = new Set();
      listeners.set(event, set);
    }
    const fn: Listener = (p) => cb(p as T);
    set.add(fn);
    return Promise.resolve(() => {
      set?.delete(fn);
    });
  },
};
