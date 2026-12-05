import { useEffect, useState } from "react";
import { DEFAULT_EFFECT, type Device, type Effect } from "../lib/api";
import { effectFor, useStore } from "../lib/store";
import { EFFECT_TITLE, EffectEditor } from "../components/EffectEditor";
import { DeviceIcon, KIND_LABEL } from "../components/Icons";
import { LedPreview } from "../components/LedPreview";

export function DevicesPage({ onGoSync }: { onGoSync: () => void }) {
  const { devices, lighting, status, updateLighting, updateSettings, reconnect } = useStore();
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [selectedZone, setSelectedZone] = useState<string | null>(null);

  const selected = devices.find((d) => d.id === selectedId) ?? null;

  useEffect(() => {
    if (selectedId && !selected) {
      setSelectedId(null);
      setSelectedZone(null);
    }
  }, [selectedId, selected]);

  if (selected) {
    return (
      <DeviceDetail
        device={selected}
        selectedZone={selectedZone}
        onSelectZone={setSelectedZone}
        onBack={() => {
          setSelectedId(null);
          setSelectedZone(null);
        }}
      />
    );
  }

  const totalLeds = devices.reduce((acc, d) => acc + d.ledCount, 0);

  return (
    <div className="page">
      <header className="page-head">
        <div className="titles">
          <p className="label">
            01 / Оборудование · {devices.length} устр. · {totalLeds} LED
          </p>
          <h1>Устройства</h1>
        </div>
        <div className="row">
          <button id="btn-rescan" type="button" className="btn" onClick={reconnect}>
            Обновить
          </button>
        </div>
      </header>

      {lighting.sync && devices.length > 0 && (
        <div className="banner">
          <div className="row">
            <span className="mark" />
            <div>
              <strong>Активна общая синхронизация</strong>
              <div className="dim">
                Все устройства сейчас работают в едином режиме «{EFFECT_TITLE[lighting.syncEffect.kind]}».
              </div>
            </div>
          </div>
          <div className="row">
            <button type="button" className="btn small" onClick={onGoSync}>
              Настроить общую
            </button>
            <button
              type="button"
              className="btn small primary"
              onClick={() => updateLighting((l) => ({ ...l, sync: false }))}
            >
              Разделить устройства
            </button>
          </div>
        </div>
      )}

      {devices.length === 0 ? (
        <div className="card empty">
          <p className="label">Нет подключённых контроллеров</p>
          <h2>Запустите OpenRGB SDK Server или включите демо-стенд</h2>
          <p>
            Откройте OpenRGB, перейдите на вкладку <code>SDK Server</code> и нажмите{" "}
            <code>Start Server</code> (по умолчанию порт <code>6742</code>). UniRGB подключится
            автоматически и переведёт контроллеры в режим Direct.
          </p>
          {status.state === "error" && <p className="mono dim">Статус: {status.message}</p>}
          <div className="row">
            <button id="btn-retry-connect" type="button" className="btn primary" onClick={reconnect}>
              Повторить подключение
            </button>
            <button
              id="btn-enable-demo"
              type="button"
              className="btn"
              onClick={() => updateSettings({ demo: true })}
            >
              Включить демо-стенд
            </button>
          </div>
        </div>
      ) : (
        <div className="grid">
          {devices.map((dev) => {
            const eff = lighting.sync ? lighting.syncEffect : effectFor(lighting, dev.id);
            const zoneOverrides = Object.keys(lighting.devices[dev.id]?.zones ?? {}).length;
            return (
              <button
                key={dev.id}
                id={`device-card-${dev.index}`}
                type="button"
                className="card device-card"
                onClick={() => {
                  setSelectedId(dev.id);
                  setSelectedZone(null);
                }}
              >
                <div className="row between" style={{ width: "100%" }}>
                  <span className="label">
                    {dev.vendor || KIND_LABEL[dev.kind] || "RGB"} · {KIND_LABEL[dev.kind] ?? dev.kind}
                  </span>
                  <DeviceIcon kind={dev.kind} />
                </div>

                <div className="name">{dev.name}</div>

                <div className="preview" style={{ width: "100%" }}>
                  <LedPreview device={dev} height={dev.kind === "keyboard" ? 64 : 52} />
                </div>

                <div className="foot" style={{ width: "100%" }}>
                  <span className="mono dim" style={{ fontSize: 12 }}>
                    {dev.zones.length} зон · {dev.ledCount} LED
                  </span>
                  <span className={zoneOverrides > 0 && !lighting.sync ? "chip red" : "chip"}>
                    {lighting.sync
                      ? `SYNC · ${EFFECT_TITLE[eff.kind]}`
                      : zoneOverrides > 0
                        ? `${zoneOverrides} зон св.`
                        : EFFECT_TITLE[eff.kind]}
                  </span>
                </div>
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}

function DeviceDetail({
  device,
  selectedZone,
  onSelectZone,
  onBack,
}: {
  device: Device;
  selectedZone: string | null;
  onSelectZone: (zone: string | null) => void;
  onBack: () => void;
}) {
  const { lighting, updateLighting } = useStore();
  const assignment = lighting.devices[device.id];
  const zoneObj = selectedZone ? device.zones.find((z) => z.name === selectedZone) : undefined;
  const hasZoneOverride = Boolean(selectedZone && assignment?.zones[selectedZone]);

  const currentEffect: Effect = selectedZone
    ? effectFor(lighting, device.id, selectedZone)
    : effectFor(lighting, device.id);

  const setEffect = (next: Effect) => {
    updateLighting((l) => {
      const prev = l.devices[device.id] ?? {
        effect: l.sync ? l.syncEffect : DEFAULT_EFFECT,
        zones: {},
      };
      const updated = selectedZone
        ? { ...prev, zones: { ...prev.zones, [selectedZone]: next } }
        : { ...prev, effect: next };
      return {
        ...l,
        // Editing a specific device automatically unlocks individual control
        sync: false,
        devices: { ...l.devices, [device.id]: updated },
      };
    });
  };

  const clearZoneOverride = () => {
    if (!selectedZone) return;
    updateLighting((l) => {
      const prev = l.devices[device.id];
      if (!prev) return l;
      const nextZones = { ...prev.zones };
      delete nextZones[selectedZone];
      return {
        ...l,
        devices: { ...l.devices, [device.id]: { ...prev, zones: nextZones } },
      };
    });
  };

  return (
    <div className="page">
      <button id="btn-back-devices" type="button" className="btn small back" onClick={onBack}>
        ← Все устройства
      </button>

      <header className="page-head">
        <div className="titles">
          <p className="label">
            {device.vendor || "Controller"} · {KIND_LABEL[device.kind] ?? device.kind} · {device.ledCount} LED
          </p>
          <h1>{device.name}</h1>
        </div>
        {lighting.sync && (
          <span className="chip red" title="При изменении параметров синхронизация отключится автоматически">
            Режим Sync активен
          </span>
        )}
      </header>

      <div className="detail">
        <aside className="card targets" aria-label="Зоны устройства">
          <button
            id="target-all"
            type="button"
            className="target"
            aria-pressed={selectedZone === null}
            onClick={() => onSelectZone(null)}
          >
            <div className="row">
              <strong>Всё устройство</strong>
              <span className="chip">{device.ledCount} LED</span>
            </div>
            <span className="dim" style={{ fontSize: 12.5 }}>
              Базовый эффект для всех зон без своего правила
            </span>
          </button>

          {device.zones.length > 1 && <hr className="divider" />}

          {device.zones.map((z, idx) => {
            const overridden = Boolean(assignment?.zones[z.name]);
            return (
              <button
                key={z.name}
                id={`target-zone-${idx}`}
                type="button"
                className="target"
                aria-pressed={selectedZone === z.name}
                onClick={() => onSelectZone(z.name)}
              >
                <div className="row">
                  <span>{z.name}</span>
                  <span className={overridden ? "chip red" : "chip"}>
                    {overridden ? "Свой" : `${z.ledsCount} LED`}
                  </span>
                </div>
                <LedPreview device={device} zone={z} height={z.matrix ? 48 : 26} />
              </button>
            );
          })}
        </aside>

        <section className="card section">
          <div className="row between">
            <div>
              <p className="label">{selectedZone ? "Зона" : "Контроллер целиком"}</p>
              <h2>{selectedZone ?? device.name}</h2>
            </div>
            {hasZoneOverride && (
              <button type="button" className="btn small danger" onClick={clearZoneOverride}>
                Сбросить зону
              </button>
            )}
          </div>

          <div className="card" style={{ background: "var(--bg)", padding: "16px 20px" }}>
            <LedPreview
              device={device}
              zone={zoneObj}
              height={zoneObj?.matrix || (!zoneObj && device.kind === "keyboard") ? 96 : 60}
            />
          </div>

          <EffectEditor effect={currentEffect} onChange={setEffect} />
        </section>
      </div>
    </div>
  );
}
