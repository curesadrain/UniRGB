import { useEffect, useState } from "react";
import { api, DEFAULT_EFFECT, type Device, type Effect, type Zone } from "../lib/api";
import { effectFor, useStore } from "../lib/store";
import { EFFECT_TITLE, EffectEditor } from "../components/EffectEditor";
import { DeviceIcon, KIND_LABEL } from "../components/Icons";
import { LedPreview } from "../components/LedPreview";
import { LearnPage } from "./LearnPage";

export function DevicesPage({ onGoSync }: { onGoSync: () => void }) {
  const { devices, lighting, status, updateLighting, updateSettings, reconnect } = useStore();
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [selectedZone, setSelectedZone] = useState<string | null>(null);
  const [learning, setLearning] = useState(false);

  const selected = devices.find((d) => d.id === selectedId) ?? null;

  useEffect(() => {
    if (selectedId && !selected) {
      setSelectedId(null);
      setSelectedZone(null);
    }
  }, [selectedId, selected]);

  if (learning) {
    return <LearnPage onBack={() => setLearning(false)} />;
  }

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
          <button
            id="btn-learn"
            type="button"
            className="btn"
            title="Записать протокол из программы производителя и сделать драйвер"
            onClick={() => setLearning(true)}
          >
            + Обучить устройство
          </button>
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
  // "<zone>#<led>" selects a single LED of a small zone.
  const ledSel = selectedZone ? parseLedKey(selectedZone, device) : null;
  const zoneName = ledSel ? ledSel.zone.name : selectedZone;
  const zoneObj = zoneName ? device.zones.find((z) => z.name === zoneName) : undefined;
  const hasZoneOverride = Boolean(selectedZone && assignment?.zones[selectedZone]);

  const currentEffect: Effect = selectedZone
    ? (assignment?.zones[selectedZone] ??
      (ledSel ? assignment?.zones[ledSel.zone.name] : undefined) ??
      effectFor(lighting, device.id))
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
        <div className="row">
          {lighting.sync && (
            <span className="chip red" title="При изменении параметров синхронизация отключится автоматически">
              Режим Sync активен
            </span>
          )}
          {device.location.startsWith("LEARNED:") && <ForgetLearned device={device} onDone={onBack} />}
        </div>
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
                {perLed(z) && (
                  <div className="row" style={{ flexWrap: "wrap", gap: 4 }}>
                    {Array.from({ length: z.ledsCount }, (_, i) => {
                      const key = `${z.name}#${i}`;
                      const own = Boolean(assignment?.zones[key]);
                      return (
                        <span
                          key={key}
                          role="button"
                          tabIndex={0}
                          id={`target-led-${idx}-${i}`}
                          className={selectedZone === key ? "chip red" : own ? "chip red" : "chip"}
                          style={{ cursor: "pointer", outline: selectedZone === key ? "1px solid var(--text)" : undefined }}
                          title="Настроить этот светодиод отдельно"
                          onClick={(e) => {
                            e.stopPropagation();
                            onSelectZone(key);
                          }}
                          onKeyDown={(e) => {
                            if (e.key === "Enter" || e.key === " ") {
                              e.preventDefault();
                              e.stopPropagation();
                              onSelectZone(key);
                            }
                          }}
                        >
                          LED {i + 1}
                          {own ? " ●" : ""}
                        </span>
                      );
                    })}
                  </div>
                )}
              </button>
            );
          })}
        </aside>

        <section className="card section">
          <div className="row between">
            <div>
              <p className="label">{ledSel ? `Светодиод зоны «${ledSel.zone.name}»` : selectedZone ? "Зона" : "Контроллер целиком"}</p>
              <h2>{ledSel ? `LED ${ledSel.led + 1}` : (selectedZone ?? device.name)}</h2>
            </div>
            {hasZoneOverride && (
              <button type="button" className="btn small danger" onClick={clearZoneOverride}>
                {ledSel ? "Сбросить светодиод" : "Сбросить зону"}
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

          <EffectEditor
            effect={currentEffect}
            onChange={setEffect}
            ledCount={ledSel ? 1 : (zoneObj?.ledsCount ?? device.ledCount)}
          />
        </section>
      </div>

      {selectedZone === null && device.zones.some((z) => z.ledsMax > z.ledsMin) && <ZoneSizes device={device} />}
    </div>
  );
}

/** Zones small enough to configure LED by LED (AIO pump heads, logos). */
const PER_LED_MAX = 16;
function perLed(z: Zone) {
  return z.kind !== "matrix" && z.ledsCount >= 2 && z.ledsCount <= PER_LED_MAX;
}

function parseLedKey(key: string, device: Device): { zone: Zone; led: number } | null {
  const i = key.lastIndexOf("#");
  if (i < 0) return null;
  const zone = device.zones.find((z) => z.name === key.slice(0, i));
  const led = Number(key.slice(i + 1));
  return zone && Number.isInteger(led) ? { zone, led } : null;
}

/** Lian Li SL-Infinity hub: OpenRGB channel = L-Connect port, 2 ports (inner/outer ring) per fan group, 16 LEDs per fan. */
function isSlInfinity(d: Device) {
  return /sl[ -]?infinity/i.test(d.name) && d.zones.length === 8 && d.zones.every((z) => z.ledsMax === 96);
}
const SLINF_LEDS_PER_FAN = 16;

function ZoneSizes({ device }: { device: Device }) {
  const { toast } = useStore();
  const resizable = device.zones.filter((z) => z.ledsMax > z.ledsMin);
  const hub = isSlInfinity(device);
  const [sizes, setSizes] = useState<Record<string, number>>(() =>
    Object.fromEntries(resizable.map((z) => [z.name, z.ledsCount]))
  );
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    setSizes(Object.fromEntries(resizable.map((z) => [z.name, z.ledsCount])));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [device]);

  const groups = hub ? [0, 1, 2, 3].map((g) => [device.zones[2 * g], device.zones[2 * g + 1]] as const) : [];
  const fansOf = (g: number) => Math.round((sizes[groups[g][0].name] ?? 0) / SLINF_LEDS_PER_FAN);
  const setFans = (g: number, n: number) =>
    setSizes((s) => ({ ...s, [groups[g][0].name]: n * SLINF_LEDS_PER_FAN, [groups[g][1].name]: n * SLINF_LEDS_PER_FAN }));
  const dirty = resizable.some((z) => (sizes[z.name] ?? z.ledsCount) !== z.ledsCount);

  const apply = async () => {
    setBusy(true);
    try {
      const changed = resizable
        .filter((z) => (sizes[z.name] ?? z.ledsCount) !== z.ledsCount)
        .map((z) => ({ zone: z.name, size: Math.max(z.ledsMin, Math.min(z.ledsMax, sizes[z.name] ?? 0)) }));
      await api.resizeZones(device.id, changed);
      let note = "";
      if (hub) {
        // The fan service tells the hub the same fan counts (it reports RPM only for fans it knows about).
        try {
          const st = await api.fansState();
          if (st.hubs?.length) {
            const fans = [0, 1, 2, 3].map(fansOf);
            const hubFans = { ...(st.config.hubFans ?? {}) };
            for (const h of st.hubs) hubFans[h.key] = fans;
            await api.fansSetConfig({ ...st.config, hubFans });
            note = " и в службе вентиляторов";
          }
        } catch {
          note = " (служба вентиляторов недоступна — обороты хаба появятся после её запуска)";
        }
      }
      toast(`Размеры зон сохранены в OpenRGB${note}`);
    } catch (e) {
      toast(`Не удалось: ${e}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="card section" style={{ marginTop: 16 }} id="zone-sizes">
      <div>
        <p className="label">Подключение</p>
        <h2>{hub ? "Вентиляторы на хабе" : "Сколько светодиодов подключено"}</h2>
      </div>
      <div className="dim" style={{ fontSize: 13 }}>
        {hub
          ? "Укажите, сколько вентиляторов подключено к каждой группе хаба (порты 1–4). Без этого OpenRGB не знает о вентиляторах и не может ими управлять."
          : "Эти разъёмы не умеют определять длину ленты сами. Укажите число светодиодов (0 — ничего не подключено)."}
      </div>
      {hub ? (
        <div>
          {groups.map(([inner], g) => (
            <div className="setting" key={inner.name}>
              <div className="text">
                <span>Группа {g + 1}</span>
                <small>
                  Каналы {2 * g + 1} и {2 * g + 2} (внутреннее и внешнее кольцо) · {fansOf(g) * SLINF_LEDS_PER_FAN} LED на канал
                </small>
              </div>
              <div className="segmented" role="group" aria-label={`Вентиляторов в группе ${g + 1}`}>
                {[0, 1, 2, 3, 4].map((n) => (
                  <button key={n} type="button" aria-pressed={fansOf(g) === n} onClick={() => setFans(g, n)}>
                    {n}
                  </button>
                ))}
              </div>
            </div>
          ))}
        </div>
      ) : (
        <div>
          {resizable.map((z) => (
            <div className="setting" key={z.name}>
              <div className="text">
                <span>{z.name}</span>
                <small>
                  от {z.ledsMin} до {z.ledsMax} LED · сейчас {z.ledsCount}
                </small>
              </div>
              <input
                className="input"
                type="number"
                min={z.ledsMin}
                max={z.ledsMax}
                value={sizes[z.name] ?? z.ledsCount}
                style={{ width: 96 }}
                aria-label={`Светодиодов в зоне ${z.name}`}
                onChange={(e) =>
                  setSizes((s) => ({ ...s, [z.name]: Math.max(z.ledsMin, Math.min(z.ledsMax, Math.round(Number(e.target.value) || 0))) }))
                }
              />
            </div>
          ))}
        </div>
      )}
      <div className="row">
        <button type="button" className="btn primary" disabled={!dirty || busy} onClick={apply}>
          {busy ? "Сохранение…" : "Сохранить"}
        </button>
      </div>
    </section>
  );
}

/** Removes the driver of a device added through learning mode. */
function ForgetLearned({ device, onDone }: { device: Device; onDone: () => void }) {
  const { toast, reconnect } = useStore();
  return (
    <button
      type="button"
      className="btn small danger"
      onClick={async () => {
        if (!window.confirm(`Удалить выученный драйвер «${device.name}»?`)) return;
        try {
          await api.serviceCall({ cmd: "learnedDelete", id: device.location.slice("LEARNED:".length) });
          toast("Драйвер удалён");
          reconnect();
          onDone();
        } catch (e) {
          toast(`${e}`);
        }
      }}
    >
      Удалить драйвер
    </button>
  );
}
