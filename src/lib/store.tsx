import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  api,
  on,
  DEFAULT_EFFECT,
  type ConnStatus,
  type Device,
  type Effect,
  type Frame,
  type LightingState,
  type Profile,
  type Settings,
  type Snapshot,
  type UpdateStatus,
} from "./api";
import { frames } from "./frames";

interface Store {
  settings: Settings;
  lighting: LightingState;
  profiles: Profile[];
  devices: Device[];
  status: ConnStatus;
  update: UpdateStatus;
  autostart: boolean;
  version: string;
  updateLighting: (fn: (l: LightingState) => LightingState) => void;
  updateSettings: (patch: Partial<Settings>) => Promise<void>;
  reconnect: () => void;
  saveProfile: (name: string) => Promise<void>;
  applyProfile: (name: string) => Promise<void>;
  deleteProfile: (name: string) => Promise<void>;
  setAutostart: (v: boolean) => Promise<void>;
  checkForUpdates: () => Promise<void>;
  installUpdate: () => Promise<void>;
  toast: (msg: string) => void;
  toastMessage: { id: number; text: string } | null;
}

const Ctx = createContext<Store | null>(null);

export function useStore(): Store {
  const s = useContext(Ctx);
  if (!s) throw new Error("useStore outside provider");
  return s;
}

/** Effect currently driving a device (or one of its zones). */
export function effectFor(l: LightingState, deviceId: string, zone?: string): Effect {
  const a = l.devices[deviceId];
  if (zone && a?.zones[zone]) return a.zones[zone];
  return a?.effect ?? DEFAULT_EFFECT;
}

export function StoreProvider({ children }: { children: ReactNode }) {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [toastMessage, setToast] = useState<{ id: number; text: string } | null>(null);
  const lightingRef = useRef<LightingState | null>(null);

  const toast = useCallback((text: string) => {
    const id = Date.now();
    setToast({ id, text });
    window.setTimeout(() => setToast((t) => (t && t.id === id ? null : t)), 2600);
  }, []);

  useEffect(() => {
    let disposed = false;
    const unlisten: Array<() => void> = [];
    const sub = <T,>(ev: string, cb: (p: T) => void) =>
      on<T>(ev, cb).then((u) => (disposed ? u() : unlisten.push(u)));

    sub<Frame>("frame", (f) => frames.set(f));
    sub<ConnStatus>("status", (status) => setSnap((s) => (s ? { ...s, status } : s)));
    sub<UpdateStatus>("update", (update) => setSnap((s) => (s ? { ...s, update } : s)));
    sub<Device[]>("devices", (devices) => {
      if (devices.length === 0) frames.clear();
      setSnap((s) => (s ? { ...s, devices } : s));
    });
    sub<Settings>("settings", (settings) => setSnap((s) => (s ? { ...s, settings } : s)));
    sub<LightingState>("lighting", (lighting) => {
      lightingRef.current = lighting;
      setSnap((s) => (s ? { ...s, lighting } : s));
    });

    api
      .snapshot()
      .then((s) => {
        lightingRef.current = s.lighting;
        setSnap(s);
      })
      .catch((e) => setError(String(e)));

    // Stop the engine from streaming preview frames while nobody can see them
    // (window hidden to tray / minimized) — saves CPU and IPC traffic.
    const onVisibility = () => {
      api.setUiVisible(!document.hidden).catch(() => {});
    };
    document.addEventListener("visibilitychange", onVisibility);
    onVisibility();

    return () => {
      disposed = true;
      document.removeEventListener("visibilitychange", onVisibility);
      unlisten.forEach((u) => u());
    };
  }, []);

  useEffect(() => {
    if (snap) document.documentElement.dataset.theme = snap.settings.theme;
  }, [snap?.settings.theme]);

  const updateLighting = useCallback((fn: (l: LightingState) => LightingState) => {
    const cur = lightingRef.current;
    if (!cur) return;
    const next = fn(cur);
    lightingRef.current = next;
    setSnap((s) => (s ? { ...s, lighting: next } : s));
    api.setLighting(next).catch((e) => console.error(e));
  }, []);

  const value = useMemo<Store | null>(() => {
    if (!snap) return null;
    return {
      ...snap,
      updateLighting,
      toast,
      toastMessage,
      updateSettings: async (patch) => {
        const settings = await api.updateSettings({ ...snap.settings, ...patch });
        setSnap((s) => (s ? { ...s, settings } : s));
      },
      reconnect: () => {
        api.reconnect();
      },
      saveProfile: async (name) => {
        const profiles = await api.saveProfile(name);
        setSnap((s) => (s ? { ...s, profiles } : s));
        toast(`Профиль «${name.trim()}» сохранён`);
      },
      applyProfile: async (name) => {
        const lighting = await api.applyProfile(name);
        lightingRef.current = lighting;
        setSnap((s) => (s ? { ...s, lighting } : s));
        toast(`Применён «${name}»`);
      },
      deleteProfile: async (name) => {
        const profiles = await api.deleteProfile(name);
        setSnap((s) => (s ? { ...s, profiles } : s));
      },
      setAutostart: async (v) => {
        try {
          const autostart = await api.setAutostart(v);
          setSnap((s) => (s ? { ...s, autostart } : s));
        } catch (e) {
          toast(`Автозапуск: ${e}`);
        }
      },
      checkForUpdates: async () => {
        try {
          const update = await api.checkForUpdates();
          setSnap((s) => (s ? { ...s, update } : s));
          if (update.state === "upToDate") {
            toast("Установлена актуальная версия UniRGB");
          }
        } catch (e) {
          toast(`Обновление: ${e}`);
        }
      },
      installUpdate: async () => {
        try {
          await api.installUpdate();
        } catch (e) {
          toast(`Ошибка обновления: ${e}`);
        }
      },
    };
  }, [snap, updateLighting, toast, toastMessage]);

  if (error) {
    return (
      <div className="boot">
        <p className="label">Ошибка запуска</p>
        <p className="mono dim">{error}</p>
      </div>
    );
  }
  if (!value) {
    return (
      <div className="boot">
        <div className="boot-dots" aria-label="Загрузка">
          <i />
          <i />
          <i />
        </div>
      </div>
    );
  }
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}
