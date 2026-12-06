import { useCallback, useEffect, useRef, useState } from "react";
import { api, type Rgb } from "../lib/api";
import { useStore } from "../lib/store";

interface UsbDev {
  vid: number;
  pid: number;
  name: string | null;
  manufacturer: string | null;
  hid: boolean;
  learned: boolean;
}

interface UsbStatus {
  driverInstalled: boolean;
  filters: number;
  capturing: boolean;
  packets: number;
  error: string | null;
}

interface LearnResult {
  ok: boolean;
  driver: LearnedDriver | null;
  log: string[];
}

interface LearnedDriver {
  name: string;
  deviceKind: string;
  leds: number;
  verified: boolean;
  notes: string[];
  [k: string]: unknown;
}

const STEPS: { label: string; color: Rgb }[] = [
  { label: "Красный", color: [255, 0, 0] },
  { label: "Зелёный", color: [0, 255, 0] },
  { label: "Синий", color: [0, 0, 255] },
  { label: "Белый", color: [255, 255, 255] },
  { label: "Чёрный (выкл.)", color: [0, 0, 0] },
  { label: "Смешанный", color: [0x33, 0x66, 0x99] },
];

const KINDS: { value: string; label: string }[] = [
  { value: "keyboard", label: "Клавиатура" },
  { value: "mouse", label: "Мышь" },
  { value: "mousemat", label: "Коврик" },
  { value: "headset", label: "Гарнитура" },
  { value: "ledstrip", label: "Лента" },
  { value: "cooler", label: "Охлаждение" },
  { value: "case", label: "Корпус" },
  { value: "unknown", label: "Другое" },
];

const hex = ([r, g, b]: Rgb) => `#${[r, g, b].map((v) => v.toString(16).padStart(2, "0")).join("").toUpperCase()}`;
const vidpid = (d: { vid: number; pid: number }) =>
  `${d.vid.toString(16).padStart(4, "0")}:${d.pid.toString(16).padStart(4, "0")}`;

type Phase =
  | { name: "setup" }
  | { name: "device" }
  | { name: "prepare" }
  | { name: "step"; index: number }
  | { name: "analyzing" }
  | { name: "result"; result: LearnResult; file: string; packets: number }
  | { name: "saved" };

export function LearnPage({ onBack }: { onBack: () => void }) {
  const { components, toast, reconnect } = useStore();
  const [phase, setPhase] = useState<Phase>({ name: "setup" });
  const [status, setStatus] = useState<UsbStatus | null>(null);
  const [statusError, setStatusError] = useState<string | null>(null);
  const [devices, setDevices] = useState<UsbDev[]>([]);
  const [device, setDevice] = useState<UsbDev | null>(null);
  const [kind, setKind] = useState("keyboard");
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [tested, setTested] = useState<Rgb | null>(null);
  const capturing = useRef(false);

  const refreshStatus = useCallback(async () => {
    try {
      const s = (await api.serviceCall({ cmd: "usbStatus" })) as UsbStatus;
      setStatus(s);
      setStatusError(null);
      return s;
    } catch (e) {
      setStatusError(String(e));
      return null;
    }
  }, []);

  useEffect(() => {
    refreshStatus();
  }, [refreshStatus]);

  // Live packet counter while capturing.
  useEffect(() => {
    if (phase.name !== "step" && phase.name !== "prepare") return;
    const id = window.setInterval(refreshStatus, 1000);
    return () => window.clearInterval(id);
  }, [phase.name, refreshStatus]);

  // Never leave a capture running when the page is closed.
  useEffect(
    () => () => {
      if (capturing.current) api.serviceCall({ cmd: "captureCancel" }).catch(() => {});
    },
    []
  );

  const ready = status?.driverInstalled && status.filters > 0;

  const loadDevices = async () => {
    setBusy(true);
    try {
      const list = (await api.serviceCall({ cmd: "usbDevices" })) as UsbDev[];
      setDevices(list.sort((a, b) => Number(b.hid) - Number(a.hid)));
      setPhase({ name: "device" });
    } catch (e) {
      toast(`${e}`);
    } finally {
      setBusy(false);
    }
  };

  const installUsbpcap = async () => {
    setBusy(true);
    try {
      await api.installUsbpcap();
      toast("USBPcap установлен. Перезагрузите ПК, чтобы драйвер увидел устройства.");
      await refreshStatus();
    } catch (e) {
      toast(`Не удалось: ${e}`);
    } finally {
      setBusy(false);
    }
  };

  const start = async () => {
    if (!device) return;
    setBusy(true);
    try {
      await api.serviceCall({ cmd: "captureStart", vid: device.vid, pid: device.pid });
      capturing.current = true;
      await api.serviceCall({ cmd: "captureMark", label: STEPS[0].label, color: STEPS[0].color });
      setPhase({ name: "step", index: 0 });
    } catch (e) {
      toast(`${e}`);
    } finally {
      setBusy(false);
    }
  };

  const next = async (index: number) => {
    setBusy(true);
    try {
      if (index + 1 < STEPS.length) {
        const s = STEPS[index + 1];
        await api.serviceCall({ cmd: "captureMark", label: s.label, color: s.color });
        setPhase({ name: "step", index: index + 1 });
      } else {
        await api.serviceCall({ cmd: "captureMark", label: "конец", color: null });
        setPhase({ name: "analyzing" });
        const r = (await api.serviceCall({ cmd: "captureStop" })) as { file: string; packets: number; result: LearnResult };
        capturing.current = false;
        setPhase({ name: "result", result: r.result, file: r.file, packets: r.packets });
      }
    } catch (e) {
      toast(`${e}`);
    } finally {
      setBusy(false);
    }
  };

  const cancel = async () => {
    if (capturing.current) await api.serviceCall({ cmd: "captureCancel" }).catch(() => {});
    capturing.current = false;
    setPhase({ name: "device" });
  };

  const driverFrom = (r: LearnResult): LearnedDriver | null =>
    r.driver ? { ...r.driver, name: name.trim() || r.driver.name || "Устройство", deviceKind: kind } : null;

  const test = async (r: LearnResult, color: Rgb) => {
    const driver = driverFrom(r);
    if (!driver) return;
    setBusy(true);
    try {
      await api.serviceCall({ cmd: "learnedTest", driver, color });
      setTested(color);
    } catch (e) {
      toast(`Тест не прошёл: ${e}`);
    } finally {
      setBusy(false);
    }
  };

  const save = async (r: LearnResult, verified: boolean) => {
    const driver = driverFrom(r);
    if (!driver) return;
    setBusy(true);
    try {
      await api.serviceCall({ cmd: "learnedSave", driver: { ...driver, verified } });
      toast(`Драйвер «${driver.name}» сохранён`);
      reconnect();
      setPhase({ name: "saved" });
    } catch (e) {
      toast(`${e}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="page" id="learn-page">
      <button type="button" className="btn small back" onClick={onBack}>
        ← Все устройства
      </button>
      <header className="page-head">
        <div className="titles">
          <p className="label">Режим обучения · экспериментально</p>
          <h1>Обучить устройство</h1>
        </div>
      </header>

      {phase.name === "setup" && (
        <section className="card section">
          <div className="dim" style={{ fontSize: 13, lineHeight: 1.55 }}>
            UniRGB запишет, какие команды программа производителя отправляет устройству, пока вы по подсказкам меняете цвет, и
            построит из них драйвер. Записываются только данные от компьютера к устройству — нажатия клавиш и движения мыши в
            запись не попадают. Захват работает через драйвер USBPcap (открытый, как в Wireshark) и автоматически
            останавливается через 10 минут.
          </div>
          <div className="setting">
            <div className="text">
              <span>Драйвер USBPcap</span>
              <small>
                {statusError
                  ? `Служба UniRGB недоступна: ${statusError}`
                  : !status
                    ? "Проверка…"
                    : !status.driverInstalled
                      ? "Не установлен — нужен один раз (подтверждение UAC и перезагрузка)"
                      : status.filters === 0
                        ? "Установлен, но ещё не активен — перезагрузите ПК"
                        : `Активен (${status.filters} USB-контроллер${status.filters === 1 ? "" : "а"})`}
              </small>
            </div>
            <span className={ready ? "chip" : "chip red"}>{ready ? "ГОТОВ" : "НЕ ГОТОВ"}</span>
          </div>
          <div className="row" style={{ flexWrap: "wrap" }}>
            {status && !status.driverInstalled && (
              <button
                type="button"
                className="btn primary"
                disabled={busy || components.busy || !components.supported}
                onClick={installUsbpcap}
              >
                {busy ? "Установка…" : "Установить USBPcap →"}
              </button>
            )}
            <button type="button" className="btn" onClick={refreshStatus}>
              Проверить снова
            </button>
            <button type="button" className="btn primary" disabled={!ready || busy} onClick={loadDevices}>
              Выбрать устройство →
            </button>
          </div>
        </section>
      )}

      {phase.name === "device" && (
        <section className="card section">
          <div>
            <p className="label">Шаг 1</p>
            <h2>Какое устройство обучаем?</h2>
          </div>
          <div className="dim" style={{ fontSize: 13 }}>
            Для беспроводных устройств выбирайте их приёмник (донгл). Устройства с пометкой HID подходят лучше всего.
          </div>
          <div>
            {devices.map((d) => {
              const selected = device && vidpid(device) === vidpid(d);
              return (
                <button
                  key={vidpid(d)}
                  type="button"
                  className="target"
                  aria-pressed={Boolean(selected)}
                  style={{ width: "100%", marginBottom: 6 }}
                  onClick={() => {
                    setDevice(d);
                    setName([d.manufacturer, d.name].filter(Boolean).join(" "));
                  }}
                >
                  <div className="row between" style={{ width: "100%" }}>
                    <span>
                      {[d.manufacturer, d.name].filter(Boolean).join(" ") || "Без названия"}{" "}
                      <span className="mono dim">{vidpid(d)}</span>
                    </span>
                    <span className="row" style={{ gap: 6 }}>
                      {d.learned && <span className="chip">ОБУЧЕНО</span>}
                      <span className={d.hid ? "chip" : "chip red"}>{d.hid ? "HID" : "НЕ HID"}</span>
                    </span>
                  </div>
                </button>
              );
            })}
          </div>
          {device && (
            <div className="stack" style={{ gap: 10 }}>
              <label className="stack" style={{ gap: 4 }}>
                <span className="dim" style={{ fontSize: 12 }}>
                  Название в UniRGB
                </span>
                <input className="input" value={name} onChange={(e) => setName(e.target.value)} />
              </label>
              <div className="row" style={{ flexWrap: "wrap", gap: 6 }}>
                {KINDS.map((k) => (
                  <button
                    key={k.value}
                    type="button"
                    className={kind === k.value ? "btn small primary" : "btn small"}
                    onClick={() => setKind(k.value)}
                  >
                    {k.label}
                  </button>
                ))}
              </div>
              <div className="row">
                <button type="button" className="btn primary" onClick={() => setPhase({ name: "prepare" })}>
                  Дальше →
                </button>
              </div>
            </div>
          )}
        </section>
      )}

      {phase.name === "prepare" && (
        <section className="card section">
          <div>
            <p className="label">Шаг 2</p>
            <h2>Подготовьте программу производителя</h2>
          </div>
          <ol className="dim" style={{ fontSize: 13, lineHeight: 1.7, paddingLeft: 18 }}>
            <li>Откройте программу производителя устройства (её можно временно включить обратно в «Настройки → Конфликты»).</li>
            <li>Выберите режим «Статичный / Static / Постоянный» для всей подсветки.</li>
            <li>Поставьте яркость на максимум и выключите эффекты.</li>
            <li>Найдите, где вводится цвет: лучше всего, если можно ввести HEX-код или значения R, G, B.</li>
          </ol>
          <div className="row">
            <button type="button" className="btn primary" disabled={busy} onClick={start}>
              {busy ? "Запуск…" : "Начать запись →"}
            </button>
            <button type="button" className="btn" onClick={() => setPhase({ name: "device" })}>
              Назад
            </button>
          </div>
        </section>
      )}

      {phase.name === "step" && (
        <section className="card section">
          <div className="row between">
            <div>
              <p className="label">
                Шаг 3 · цвет {phase.index + 1} из {STEPS.length}
              </p>
              <h2>{STEPS[phase.index].label}</h2>
            </div>
            <span className="chip red">ЗАПИСЬ · {status?.packets ?? 0} пакетов</span>
          </div>
          <div className="row" style={{ gap: 18, alignItems: "center" }}>
            <div
              style={{
                width: 84,
                height: 84,
                borderRadius: 20,
                background: `rgb(${STEPS[phase.index].color.join(",")})`,
                border: "1px solid var(--line, #333)",
              }}
            />
            <div className="stack" style={{ gap: 4 }}>
              <span className="mono" style={{ fontSize: 28 }}>
                {hex(STEPS[phase.index].color)}
              </span>
              <span className="mono dim">RGB {STEPS[phase.index].color.join(", ")}</span>
            </div>
          </div>
          <div className="dim" style={{ fontSize: 13 }}>
            Установите этот цвет в программе производителя для всей подсветки (и нажмите в ней «Применить», если такая кнопка
            есть). Когда устройство засветится этим цветом, нажмите «Готово».
          </div>
          {status?.error && <div className="mono" style={{ color: "var(--accent)", fontSize: 12 }}>{status.error}</div>}
          <div className="row">
            <button type="button" className="btn primary" disabled={busy} onClick={() => next(phase.index)}>
              {phase.index + 1 < STEPS.length ? "Готово, следующий цвет →" : "Готово, построить драйвер →"}
            </button>
            <button type="button" className="btn" disabled={busy} onClick={cancel}>
              Отмена
            </button>
          </div>
        </section>
      )}

      {phase.name === "analyzing" && (
        <section className="card section">
          <h2>Анализ записи…</h2>
          <div className="boot-dots" aria-label="Анализ">
            <i />
            <i />
            <i />
          </div>
        </section>
      )}

      {phase.name === "result" && (
        <section className="card section">
          <div className="row between">
            <div>
              <p className="label">Результат · {phase.packets} пакетов</p>
              <h2>{phase.result.ok ? `Драйвер готов: ${phase.result.driver?.leds} LED` : "Драйвер построить не удалось"}</h2>
            </div>
            <span className={phase.result.ok ? "chip" : "chip red"}>{phase.result.ok ? "ГОТОВО" : "ОШИБКА"}</span>
          </div>
          <div className="mono dim" style={{ fontSize: 12, lineHeight: 1.6 }}>
            {phase.result.log.map((l, i) => (
              <div key={i}>· {l}</div>
            ))}
          </div>
          <div className="dim" style={{ fontSize: 12 }}>
            Запись сохранена: <span className="mono">{phase.file}</span>
            {!phase.result.ok && " — по ней драйвер можно написать вручную."}
          </div>
          {phase.result.ok && (
            <>
              <div className="dim" style={{ fontSize: 13 }}>
                Закройте программу производителя и проверьте: UniRGB сам отправит цвет устройству.
              </div>
              <div className="row" style={{ flexWrap: "wrap", gap: 6 }}>
                {STEPS.slice(0, 4).map((s) => (
                  <button key={s.label} type="button" className="btn small" disabled={busy} onClick={() => test(phase.result, s.color)}>
                    <span
                      style={{
                        display: "inline-block",
                        width: 10,
                        height: 10,
                        borderRadius: 5,
                        background: `rgb(${s.color.join(",")})`,
                        marginRight: 6,
                      }}
                    />
                    {s.label}
                  </button>
                ))}
              </div>
              {tested && (
                <div className="row" style={{ flexWrap: "wrap" }}>
                  <span>Устройство засветилось цветом {hex(tested)}?</span>
                  <button type="button" className="btn primary" disabled={busy} onClick={() => save(phase.result, true)}>
                    Да, сохранить драйвер
                  </button>
                  <button type="button" className="btn" disabled={busy} onClick={() => setPhase({ name: "prepare" })}>
                    Нет, записать заново
                  </button>
                </div>
              )}
            </>
          )}
          {!phase.result.ok && (
            <div className="row">
              <button type="button" className="btn primary" onClick={() => setPhase({ name: "prepare" })}>
                Записать заново
              </button>
            </div>
          )}
        </section>
      )}

      {phase.name === "saved" && (
        <section className="card section">
          <h2>Готово</h2>
          <div className="dim" style={{ fontSize: 13 }}>
            Устройство появится в списке через несколько секунд. Программу производителя держите закрытой, иначе она будет
            перебивать UniRGB.
          </div>
          <div className="row">
            <button type="button" className="btn primary" onClick={onBack}>
              К устройствам
            </button>
            <button type="button" className="btn" onClick={() => setPhase({ name: "device" })}>
              Обучить ещё одно
            </button>
          </div>
        </section>
      )}
    </div>
  );
}
