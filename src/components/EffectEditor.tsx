import { useEffect, useState } from "react";
import { api, type AmbilightCfg, type Corner, type Effect, type EffectKind, type MonitorInfo } from "../lib/api";
import { DEFAULT_AMBILIGHT } from "../lib/defaults";
import { ColorPicker } from "./ColorPicker";
import { Segmented, Slider, Switch } from "./Controls";
import { EffectIcon } from "./Icons";

export const EFFECTS: Array<{
  kind: EffectKind;
  title: string;
  colors: 0 | 1 | 2;
  animated: boolean;
  directional: boolean;
}> = [
  { kind: "static", title: "Статика", colors: 1, animated: false, directional: false },
  { kind: "breathing", title: "Дыхание", colors: 1, animated: true, directional: false },
  { kind: "wave", title: "Волна", colors: 0, animated: true, directional: true },
  { kind: "spectrum", title: "Радуга", colors: 0, animated: true, directional: false },
  { kind: "comet", title: "Комета", colors: 2, animated: true, directional: true },
  { kind: "gradient", title: "Градиент", colors: 2, animated: true, directional: true },
  { kind: "ambilight", title: "Амбилайт", colors: 0, animated: false, directional: false },
  { kind: "off", title: "Выкл", colors: 0, animated: false, directional: false },
];

export const EFFECT_TITLE: Record<EffectKind, string> = {
  static: "Статика",
  breathing: "Дыхание",
  wave: "Волна",
  spectrum: "Радуга",
  comet: "Комета",
  gradient: "Градиент",
  ambilight: "Амбилайт",
  off: "Выкл",
};

const CORNERS: { value: Corner; label: string }[] = [
  { value: "bottomLeft", label: "Левый нижний" },
  { value: "topLeft", label: "Левый верхний" },
  { value: "topRight", label: "Правый верхний" },
  { value: "bottomRight", label: "Правый нижний" },
];

function NumberField({
  label,
  value,
  onChange,
  max = 500,
}: {
  label: string;
  value: number;
  onChange: (v: number) => void;
  max?: number;
}) {
  return (
    <label className="stack" style={{ gap: 4, fontSize: 12 }}>
      <span className="dim">{label}</span>
      <input
        className="input"
        type="number"
        min={0}
        max={max}
        value={value}
        style={{ width: 84, height: 34 }}
        onChange={(e) => onChange(Math.max(0, Math.min(max, Math.round(Number(e.target.value) || 0))))}
      />
    </label>
  );
}

/** Where the strip sits behind the monitor and how it samples the picture. */
function AmbilightEditor({
  cfg,
  ledCount,
  onChange,
}: {
  cfg: AmbilightCfg;
  ledCount?: number;
  onChange: (c: AmbilightCfg) => void;
}) {
  const [monitors, setMonitors] = useState<MonitorInfo[]>([]);
  useEffect(() => {
    api.listMonitors().then(setMonitors).catch(() => setMonitors([]));
  }, []);
  const set = (patch: Partial<AmbilightCfg>) => onChange({ ...cfg, ...patch });
  const manual = cfg.top + cfg.right + cfg.bottom + cfg.left;
  const usable = Math.max(0, (ledCount ?? 0) - cfg.skip);
  const autoSide = Math.round(usable / (2 + 16 / 9));
  const autoText =
    ledCount != null
      ? `Авто: слева ${autoSide}, сверху ${Math.max(0, usable - 2 * autoSide)}, справа ${autoSide}, снизу 0.`
      : "Авто: левая, верхняя и правая стороны.";

  return (
    <div className="section" id="ambilight-editor">
      <p className="label">Лента за монитором</p>
      {monitors.length > 0 ? (
        <label className="stack" style={{ gap: 4 }}>
          <span className="dim" style={{ fontSize: 12 }}>
            Монитор
          </span>
          <select className="input" value={cfg.monitor} onChange={(e) => set({ monitor: Number(e.target.value) })}>
            {monitors.map((m) => (
              <option key={m.index} value={m.index}>
                {m.index + 1}. {m.name} · {m.width}×{m.height}
                {m.primary ? " · основной" : ""}
              </option>
            ))}
          </select>
        </label>
      ) : (
        <div className="dim" style={{ fontSize: 12 }}>
          Захват экрана работает только в Windows-версии.
        </div>
      )}

      <div className="stack" style={{ gap: 6 }}>
        <span className="dim" style={{ fontSize: 12 }}>
          Угол, где у ленты первый светодиод (если смотреть на экран спереди)
        </span>
        <div className="row" style={{ flexWrap: "wrap", gap: 6 }}>
          {CORNERS.map((c) => (
            <button
              key={c.value}
              type="button"
              className={cfg.start === c.value ? "btn small primary" : "btn small"}
              onClick={() => set({ start: c.value })}
            >
              {c.label}
            </button>
          ))}
        </div>
      </div>
      <Segmented
        label="Направление ленты"
        value={cfg.clockwise ? "cw" : "ccw"}
        options={[
          { value: "cw", label: "По часовой ↻" },
          { value: "ccw", label: "Против часовой ↺" },
        ]}
        onChange={(v) => set({ clockwise: v === "cw" })}
      />

      <div className="stack" style={{ gap: 6 }}>
        <span className="dim" style={{ fontSize: 12 }}>
          Светодиодов на сторонах (все 0 = автоматически).{" "}
          {manual > 0 && ledCount != null ? `Задано ${manual} из ${usable}.` : autoText}
        </span>
        <div className="row" style={{ flexWrap: "wrap", gap: 10 }}>
          <NumberField label="Слева" value={cfg.left} onChange={(left) => set({ left })} />
          <NumberField label="Сверху" value={cfg.top} onChange={(top) => set({ top })} />
          <NumberField label="Справа" value={cfg.right} onChange={(right) => set({ right })} />
          <NumberField label="Снизу" value={cfg.bottom} onChange={(bottom) => set({ bottom })} />
          <NumberField label="Пропустить в начале" value={cfg.skip} max={100} onChange={(skip) => set({ skip })} />
        </div>
      </div>

      <Slider
        id="ambi-depth"
        label="Глубина захвата от края"
        value={cfg.depth}
        min={0.02}
        max={0.5}
        step={0.01}
        onChange={(depth) => set({ depth })}
      />
      <Slider
        id="ambi-smoothing"
        label="Плавность"
        value={cfg.smoothing}
        min={0}
        max={0.95}
        step={0.05}
        onChange={(smoothing) => set({ smoothing })}
      />
      <Slider
        id="ambi-saturation"
        label="Насыщенность"
        value={cfg.saturation}
        min={0}
        max={2}
        step={0.05}
        onChange={(saturation) => set({ saturation })}
      />
    </div>
  );
}

export function EffectEditor({
  effect,
  onChange,
  ledCount,
}: {
  effect: Effect;
  onChange: (next: Effect) => void;
  /** LEDs in the edited zone (used by Ambilight's automatic layout). */
  ledCount?: number;
}) {
  const meta = EFFECTS.find((e) => e.kind === effect.kind) ?? EFFECTS[0];

  return (
    <div className="editor">
      <div className="section">
        <p className="label">Режим свечения</p>
        <div className="effects" role="group" aria-label="Эффекты">
          {EFFECTS.map((item) => (
            <button
              key={item.kind}
              id={`effect-${item.kind}`}
              type="button"
              className="effect"
              aria-pressed={effect.kind === item.kind}
              onClick={() => onChange({ ...effect, kind: item.kind })}
            >
              <EffectIcon kind={item.kind} />
              <span>{item.title}</span>
            </button>
          ))}
        </div>
      </div>

      {effect.kind !== "off" && (
        <div className={meta.colors > 0 ? "editor-grid" : "section"}>
          {meta.colors > 0 && (
            <ColorPicker
              colors={effect.colors}
              slotCount={meta.colors as 1 | 2}
              onChange={(colors) => onChange({ ...effect, colors })}
            />
          )}

          <div className="section">
            <Slider
              id="effect-brightness"
              label="Яркость зоны"
              value={effect.brightness}
              onChange={(brightness) => onChange({ ...effect, brightness })}
            />

            {effect.kind === "ambilight" && (
              <AmbilightEditor
                cfg={{ ...DEFAULT_AMBILIGHT, ...effect.ambilight }}
                ledCount={ledCount}
                onChange={(ambilight) => onChange({ ...effect, ambilight })}
              />
            )}

            {meta.animated && (
              <Slider
                id="effect-speed"
                label="Скорость"
                value={effect.speed}
                onChange={(speed) => onChange({ ...effect, speed })}
              />
            )}

            {meta.directional && (
              <div className="setting">
                <div className="text">
                  <span>Обратное направление</span>
                  <small>Инвертировать движение эффекта по зоне</small>
                </div>
                <Switch
                  id="effect-reverse"
                  label="Обратное направление"
                  checked={effect.reverse}
                  onChange={(reverse) => onChange({ ...effect, reverse })}
                />
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
