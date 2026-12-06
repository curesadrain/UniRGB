import { useCallback, useEffect, useMemo, useRef, useState, type PointerEvent as RPointerEvent, type ReactNode } from "react";
import { Segmented, Slider } from "../components/Controls";
import {
  api,
  type FanAssignment,
  type FanControlInfo,
  type FanCurve,
  type FanPoint,
  type FansConfig,
  type FansState,
} from "../lib/api";
import { useStore } from "../lib/store";

const PRESETS: Record<string, { label: string; points: FanPoint[] }> = {
  silent: {
    label: "Тихо",
    points: [
      { t: 30, p: 20 },
      { t: 50, p: 30 },
      { t: 65, p: 45 },
      { t: 75, p: 70 },
      { t: 85, p: 100 },
    ],
  },
  balanced: {
    label: "Баланс",
    points: [
      { t: 30, p: 30 },
      { t: 50, p: 40 },
      { t: 65, p: 60 },
      { t: 75, p: 85 },
      { t: 82, p: 100 },
    ],
  },
  performance: {
    label: "Макс",
    points: [
      { t: 30, p: 45 },
      { t: 50, p: 60 },
      { t: 65, p: 80 },
      { t: 75, p: 100 },
    ],
  },
};

const DEFAULT_ASSIGNMENT: FanAssignment = { mode: "default", percent: 50, curve: "", minPercent: 0 };

function newId() {
  return `curve-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
}

function evaluate(points: FanPoint[], t: number): number {
  const pts = [...points].sort((a, b) => a.t - b.t);
  if (!pts.length) return 100;
  if (t <= pts[0].t) return pts[0].p;
  for (let i = 1; i < pts.length; i++) {
    if (t <= pts[i].t) {
      const k = (t - pts[i - 1].t) / Math.max(0.001, pts[i].t - pts[i - 1].t);
      return pts[i - 1].p + (pts[i].p - pts[i - 1].p) * k;
    }
  }
  return pts[pts.length - 1].p;
}

// ---------------------------------------------------------------------------
// Curve editor (SVG, drag points; double-click adds, right-click removes)
// ---------------------------------------------------------------------------

const T_MIN = 20;
const T_MAX = 100;
const W = 560;
const H = 220;
const PAD = 28;

function CurveEditor({
  points,
  temp,
  onChange,
  onCommit,
}: {
  points: FanPoint[];
  temp: number | null;
  onChange: (p: FanPoint[]) => void;
  onCommit: () => void;
}) {
  const svg = useRef<SVGSVGElement | null>(null);
  const [drag, setDrag] = useState<number | null>(null);
  const sorted = useMemo(() => [...points].sort((a, b) => a.t - b.t), [points]);

  const x = (t: number) => PAD + ((t - T_MIN) / (T_MAX - T_MIN)) * (W - PAD * 2);
  const y = (p: number) => H - PAD - (p / 100) * (H - PAD * 2);
  const fromEvent = (e: { clientX: number; clientY: number }): FanPoint => {
    const r = svg.current!.getBoundingClientRect();
    const sx = ((e.clientX - r.left) / r.width) * W;
    const sy = ((e.clientY - r.top) / r.height) * H;
    const t = T_MIN + ((sx - PAD) / (W - PAD * 2)) * (T_MAX - T_MIN);
    const p = ((H - PAD - sy) / (H - PAD * 2)) * 100;
    return { t: Math.round(Math.min(T_MAX, Math.max(T_MIN, t))), p: Math.round(Math.min(100, Math.max(0, p))) };
  };

  const move = (e: RPointerEvent<SVGSVGElement>) => {
    if (drag == null) return;
    const pt = fromEvent(e);
    const next = sorted.map((q, i) => {
      if (i !== drag) return q;
      // keep the order: a point can't cross its neighbours
      const lo = i > 0 ? sorted[i - 1].t + 1 : T_MIN;
      const hi = i < sorted.length - 1 ? sorted[i + 1].t - 1 : T_MAX;
      return { t: Math.min(hi, Math.max(lo, pt.t)), p: pt.p };
    });
    onChange(next);
  };

  const path = sorted.map((p, i) => `${i ? "L" : "M"}${x(p.t)},${y(p.p)}`).join(" ");
  const fill = sorted.length
    ? `M${x(T_MIN)},${y(sorted[0].p)} L${path.slice(1)} L${x(T_MAX)},${y(sorted[sorted.length - 1].p)} L${x(T_MAX)},${y(0)} L${x(T_MIN)},${y(0)} Z`
    : "";

  return (
    <svg
      ref={svg}
      viewBox={`0 0 ${W} ${H}`}
      style={{ width: "100%", height: "auto", touchAction: "none", userSelect: "none", cursor: drag != null ? "grabbing" : "crosshair" }}
      onPointerMove={move}
      onPointerUp={() => {
        if (drag != null) onCommit();
        setDrag(null);
      }}
      onPointerLeave={() => {
        if (drag != null) onCommit();
        setDrag(null);
      }}
      onDoubleClick={(e) => {
        const pt = fromEvent(e);
        if (sorted.some((q) => q.t === pt.t)) return;
        onChange([...sorted, pt].sort((a, b) => a.t - b.t));
        onCommit();
      }}
    >
      {[0, 25, 50, 75, 100].map((p) => (
        <g key={p}>
          <line x1={PAD} x2={W - PAD} y1={y(p)} y2={y(p)} stroke="var(--line, #2a2a2a)" strokeDasharray="2 4" />
          <text x={4} y={y(p) + 3} fontSize="9" fill="var(--text-3, #777)" fontFamily="var(--mono, monospace)">
            {p}%
          </text>
        </g>
      ))}
      {[20, 40, 60, 80, 100].map((t) => (
        <text key={t} x={x(t) - 8} y={H - 8} fontSize="9" fill="var(--text-3, #777)" fontFamily="var(--mono, monospace)">
          {t}°
        </text>
      ))}
      <path d={fill} fill="var(--accent)" opacity="0.08" />
      <path d={path} fill="none" stroke="var(--text)" strokeWidth="2" />
      {temp != null && temp >= T_MIN && temp <= T_MAX && (
        <g>
          <line x1={x(temp)} x2={x(temp)} y1={PAD} y2={H - PAD} stroke="var(--accent)" strokeWidth="1" />
          <circle cx={x(temp)} cy={y(evaluate(sorted, temp))} r="4" fill="var(--accent)" />
        </g>
      )}
      {sorted.map((p, i) => (
        <circle
          key={i}
          cx={x(p.t)}
          cy={y(p.p)}
          r={drag === i ? 7 : 5.5}
          fill="var(--bg, #000)"
          stroke="var(--text)"
          strokeWidth="2"
          style={{ cursor: "grab" }}
          onPointerDown={(e) => {
            try {
              (e.target as Element).setPointerCapture(e.pointerId);
            } catch {
              /* capture is a nicety; dragging works without it */
            }
            setDrag(i);
          }}
          onContextMenu={(e) => {
            e.preventDefault();
            if (sorted.length <= 2) return;
            onChange(sorted.filter((_, j) => j !== i));
            onCommit();
          }}
        >
          <title>
            {p.t}° → {p.p}%
          </title>
        </circle>
      ))}
    </svg>
  );
}

// ---------------------------------------------------------------------------
// Page
// ---------------------------------------------------------------------------

export function FansPage() {
  const { components, installComponents, toast } = useStore();
  const [state, setState] = useState<FansState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [draft, setDraft] = useState<FansConfig | null>(null);
  const draftRef = useRef<FansConfig | null>(null);
  const editing = useRef(false);
  const saveTimer = useRef<number | undefined>(undefined);

  const poll = useCallback(async () => {
    try {
      const s = await api.fansState();
      setState(s);
      setError(null);
      if (!editing.current && !saveTimer.current) {
        draftRef.current = s.config;
        setDraft(s.config);
      }
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    poll();
    const id = window.setInterval(() => {
      if (!document.hidden) poll();
    }, 1500);
    return () => window.clearInterval(id);
  }, [poll]);

  const save = useCallback(
    (cfg: FansConfig, delay = 350) => {
      draftRef.current = cfg;
      setDraft(cfg);
      window.clearTimeout(saveTimer.current);
      saveTimer.current = window.setTimeout(async () => {
        saveTimer.current = undefined;
        try {
          setState(await api.fansSetConfig(draftRef.current!));
        } catch (e) {
          toast(`Вентиляторы: ${e}`);
          poll();
        }
      }, delay);
    },
    [poll, toast]
  );

  const temps = state?.temps ?? [];
  const tempOf = (id: string) => temps.find((t) => t.id === id)?.value ?? null;
  const curveTemp = (c: FanCurve) => {
    const v = c.sensors.map(tempOf).filter((v): v is number => v != null);
    return v.length ? Math.max(...v) : null;
  };

  if (error && !state) {
    const missing =
      components.supported && components.fansSupported && (!components.fansInstalled || !components.fansRunning);
    return (
      <div className="page">
        <PageHead />
        <section className="card section">
          <h2>Служба вентиляторов недоступна</h2>
          <div className="dim" style={{ fontSize: 13 }}>
            {components.fansInstalled && !components.fansRunning
              ? "Служба UniRGB Fan Control установлена, но не запущена. Переустановка исправит её (одно подтверждение UAC)."
              : missing || components.fansOutdated
              ? "Управлению вентиляторами нужны драйвер PawnIO и служба UniRGB Fan Control (одно подтверждение UAC)."
              : components.fansSupported
                ? `Служба установлена, но не отвечает: ${error}`
                : "В этой сборке нет службы вентиляторов (только Windows-релиз)."}
          </div>
          {(missing || components.fansOutdated) && (
            <div className="row">
              <button type="button" className="btn primary" disabled={components.busy} onClick={installComponents}>
                {components.busy
                  ? "Установка…"
                  : components.fansInstalled
                    ? "Переустановить и запустить службу →"
                    : "Установить службу вентиляторов →"}
              </button>
            </div>
          )}
        </section>
      </div>
    );
  }

  if (!state || !draft) {
    return (
      <div className="page">
        <PageHead />
        <div className="boot-dots" aria-label="Загрузка">
          <i />
          <i />
          <i />
        </div>
      </div>
    );
  }

  const devices = Array.from(new Set(state.controls.map((c) => c.device)));
  // Edits always start from the latest draft (several can land before a re-render).
  const cur = () => draftRef.current ?? draft;
  const assignmentOf = (id: string): FanAssignment => draft.assignments[id] ?? DEFAULT_ASSIGNMENT;
  const setAssignment = (id: string, patch: Partial<FanAssignment>, delay?: number) => {
    const d = cur();
    save({ ...d, assignments: { ...d.assignments, [id]: { ...(d.assignments[id] ?? DEFAULT_ASSIGNMENT), ...patch } } }, delay);
  };
  const setCurve = (id: string, patch: Partial<FanCurve>, delay?: number) => {
    const d = cur();
    save({ ...d, curves: d.curves.map((c) => (c.id === id ? { ...c, ...patch } : c)) }, delay);
  };

  const addCurve = () => {
    const cpu =
      temps.find((t) => /tctl|tdie|package|cpu/i.test(t.name) && /cpu|ryzen|intel|core/i.test(t.device)) ?? temps[0];
    const d = cur();
    const c: FanCurve = {
      id: newId(),
      name: `Кривая ${d.curves.length + 1}`,
      sensors: cpu ? [cpu.id] : [],
      points: PRESETS.balanced.points,
      hysteresis: 2,
    };
    save({ ...d, curves: [...d.curves, c] }, 0);
  };

  const removeCurve = (id: string) => {
    const d = cur();
    const assignments = Object.fromEntries(
      Object.entries(d.assignments).map(([k, a]) => [k, a.curve === id ? { ...a, mode: "default" as const } : a])
    );
    save({ ...d, curves: d.curves.filter((c) => c.id !== id), assignments }, 0);
  };

  return (
    <div className="page">
      <PageHead
        count={state.controls.length}
        actions={
          <>
            <button
              type="button"
              className="btn small"
              onClick={async () => {
                try {
                  setState(await api.fansRescan());
                  toast("Оборудование пересканировано");
                } catch (e) {
                  toast(`${e}`);
                }
              }}
            >
              Пересканировать
            </button>
            <button
              type="button"
              className="btn small"
              style={{ color: "var(--accent)" }}
              onClick={async () => {
                if (!window.confirm("Вернуть все вентиляторы под управление BIOS/контроллеров?")) return;
                try {
                  const s = await api.fansResetAll();
                  setState(s);
                  draftRef.current = s.config;
                  setDraft(s.config);
                  toast("Все вентиляторы возвращены в авто");
                } catch (e) {
                  toast(`${e}`);
                }
              }}
            >
              Всё в авто
            </button>
          </>
        }
      />

      {state.errors.length > 0 && (
        <div className="banner" style={{ marginBottom: 16 }}>
          <div className="row">
            <span className="mark" />
            <div className="mono" style={{ fontSize: 12 }}>
              {state.errors.slice(0, 4).map((e, i) => (
                <div key={i}>{e}</div>
              ))}
            </div>
          </div>
        </div>
      )}

      {state.controls.length === 0 && (
        <section className="card section">
          <h2>Управляемых вентиляторов не найдено</h2>
          <div className="dim" style={{ fontSize: 13 }}>
            Материнская плата или контроллер не поддерживается LibreHardwareMonitor / драйверами UniRGB, либо вентиляторы
            подключены к хабу без USB. Обороты и температуры ниже всё равно показываются.
          </div>
        </section>
      )}

      {devices.map((dev) => (
        <section className="card section" key={dev}>
          <div>
            <p className="label">Устройство</p>
            <h2>{dev}</h2>
          </div>
          <div>
            {state.controls
              .filter((c) => c.device === dev)
              .map((c) => (
                <ControlRow
                  key={c.id}
                  c={c}
                  a={assignmentOf(c.id)}
                  curves={draft.curves}
                  onChange={(patch, delay) => setAssignment(c.id, patch, delay)}
                />
              ))}
          </div>
        </section>
      ))}

      <section className="card section">
        <div className="row between">
          <div>
            <p className="label">Температура → обороты</p>
            <h2>Кривые</h2>
          </div>
          <button type="button" className="btn primary small" onClick={addCurve}>
            + Новая кривая
          </button>
        </div>
        {draft.curves.length === 0 && (
          <div className="dim" style={{ fontSize: 13 }}>
            Создайте кривую и выберите её в режиме «Кривая» у нужных вентиляторов. Можно взять несколько датчиков —
            тогда используется самая горячая температура.
          </div>
        )}
        {draft.curves.map((c) => {
          const t = curveTemp(c);
          return (
            <div key={c.id} className="card" style={{ padding: 16, borderRadius: 18 }}>
              <div className="row between" style={{ flexWrap: "wrap", gap: 8 }}>
                <input
                  className="input"
                  style={{ flex: "1 1 200px", maxWidth: 320 }}
                  value={c.name}
                  aria-label="Название кривой"
                  onChange={(e) => setCurve(c.id, { name: e.target.value }, 800)}
                />
                <div className="row" style={{ flexWrap: "wrap" }}>
                  {Object.entries(PRESETS).map(([k, v]) => (
                    <button key={k} type="button" className="btn small" onClick={() => setCurve(c.id, { points: v.points }, 0)}>
                      {v.label}
                    </button>
                  ))}
                  <button
                    type="button"
                    className="btn small"
                    style={{ color: "var(--accent)" }}
                    onClick={() => window.confirm(`Удалить «${c.name}»?`) && removeCurve(c.id)}
                  >
                    Удалить
                  </button>
                </div>
              </div>

              <div className="row" style={{ flexWrap: "wrap", gap: 6, margin: "10px 0" }}>
                {temps.map((s) => {
                  const on = c.sensors.includes(s.id);
                  return (
                    <button
                      key={s.id}
                      type="button"
                      className={on ? "chip red" : "chip"}
                      style={{ cursor: "pointer", border: "none" }}
                      title={s.device}
                      onClick={() =>
                        setCurve(c.id, { sensors: on ? c.sensors.filter((x) => x !== s.id) : [...c.sensors, s.id] }, 0)
                      }
                    >
                      {s.name} · {s.value != null ? `${s.value.toFixed(0)}°` : "—"}
                    </button>
                  );
                })}
              </div>

              <CurveEditor
                points={c.points}
                temp={t}
                onChange={(points) => {
                  editing.current = true;
                  const d = cur();
                  const next = { ...d, curves: d.curves.map((x) => (x.id === c.id ? { ...x, points } : x)) };
                  draftRef.current = next;
                  setDraft(next);
                }}
                onCommit={() => {
                  editing.current = false;
                  save(draftRef.current!, 0);
                }}
              />
              <div className="row between mono dim" style={{ fontSize: 12, flexWrap: "wrap" }}>
                <span>
                  {t != null ? `Сейчас ${t.toFixed(1)}° → ${Math.round(evaluate(c.points, t))}%` : "Нет данных с датчиков → 100% (защита)"}
                </span>
                <span>Двойной клик — точка, правый клик — удалить</span>
                <label className="row" style={{ gap: 6 }}>
                  Гистерезис
                  <input
                    className="input"
                    type="number"
                    min={0}
                    max={10}
                    style={{ width: 64, height: 30 }}
                    value={c.hysteresis}
                    onChange={(e) => setCurve(c.id, { hysteresis: Math.max(0, Math.min(10, Number(e.target.value) || 0)) }, 600)}
                  />
                  °C
                </label>
              </div>
            </div>
          );
        })}
      </section>

      <section className="card section">
        <div>
          <p className="label">Мониторинг</p>
          <h2>Датчики температуры</h2>
        </div>
        <div>
          {temps.map((t) => (
            <div className="setting" key={t.id}>
              <div className="text">
                <span>{t.name}</span>
                <small>{t.device}</small>
              </div>
              <span className="mono">{t.value != null ? `${t.value.toFixed(1)} °C` : "—"}</span>
            </div>
          ))}
        </div>
        <div className="dim" style={{ fontSize: 12 }}>
          Служба UniRGB Fan Control v{state.version} работает в фоне: кривые действуют и при закрытом окне. Остановка службы или
          «Всё в авто» возвращают вентиляторы BIOS/контроллерам. Без назначенного режима служба вентиляторы не трогает.
        </div>
      </section>
    </div>
  );
}

function PageHead({ count, actions }: { count?: number; actions?: ReactNode }) {
  return (
    <header className="page-head">
      <div className="titles">
        <p className="label">04 / Охлаждение{count != null ? ` · ${count} каналов` : ""}</p>
        <h1>Вентиляторы</h1>
      </div>
      {actions && <div className="row">{actions}</div>}
    </header>
  );
}

function ControlRow({
  c,
  a,
  curves,
  onChange,
}: {
  c: FanControlInfo;
  a: FanAssignment;
  curves: FanCurve[];
  onChange: (patch: Partial<FanAssignment>, delay?: number) => void;
}) {
  return (
    <div className="setting" style={{ alignItems: "flex-start", gap: 16, flexWrap: "wrap" }}>
      <div className="text" style={{ minWidth: 180 }}>
        <span>
          {c.kind === "pump" ? "💧 " : ""}
          {c.name}
        </span>
        <small className="mono">
          {c.rpm != null ? `${Math.round(c.rpm)} об/мин` : "— об/мин"}
          {c.duty != null ? ` · ${Math.round(c.duty)}%` : ""}
          {c.managed ? " · UniRGB" : " · авто"}
        </small>
        {a.mode === "default" && <small>Авто: {c.resetDescription}</small>}
        {c.floor > 0 && <small>Минимум {c.floor}% (защита)</small>}
      </div>
      <div className="stack" style={{ gap: 8, flex: "1 1 260px", maxWidth: 420 }}>
        <Segmented
          label="Режим"
          value={a.mode}
          options={[
            { value: "default", label: "Авто" },
            { value: "fixed", label: "Фикс." },
            { value: "curve", label: "Кривая" },
          ]}
          onChange={(mode) => onChange({ mode, curve: mode === "curve" && !a.curve ? curves[0]?.id ?? "" : a.curve }, 0)}
        />
        {a.mode === "fixed" && (
          <Slider
            label="Скорость"
            value={Math.max(c.floor, a.percent)}
            min={0}
            max={100}
            step={1}
            format={(v) => `${Math.round(v)}%`}
            onChange={(percent) => onChange({ percent: Math.max(c.floor, percent) }, 400)}
          />
        )}
        {a.mode === "curve" && (
          <select
            className="input"
            value={a.curve}
            aria-label="Кривая"
            onChange={(e) => onChange({ curve: e.target.value }, 0)}
          >
            {curves.length === 0 && <option value="">Сначала создайте кривую ниже</option>}
            {curves.map((k) => (
              <option key={k.id} value={k.id}>
                {k.name}
              </option>
            ))}
          </select>
        )}
      </div>
    </div>
  );
}
