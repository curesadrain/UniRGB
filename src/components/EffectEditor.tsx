import type { Effect, EffectKind } from "../lib/api";
import { ColorPicker } from "./ColorPicker";
import { Slider, Switch } from "./Controls";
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
  { kind: "off", title: "Выкл", colors: 0, animated: false, directional: false },
];

export const EFFECT_TITLE: Record<EffectKind, string> = {
  static: "Статика",
  breathing: "Дыхание",
  wave: "Волна",
  spectrum: "Радуга",
  comet: "Комета",
  gradient: "Градиент",
  off: "Выкл",
};

export function EffectEditor({
  effect,
  onChange,
}: {
  effect: Effect;
  onChange: (next: Effect) => void;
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
