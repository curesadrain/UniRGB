import { useState, type FormEvent } from "react";
import type { Effect } from "../lib/api";
import { toHex } from "../lib/color";
import { useStore } from "../lib/store";
import { EFFECT_TITLE } from "../components/EffectEditor";

const BUILTIN_PRESETS: Array<{
  id: string;
  title: string;
  subtitle: string;
  effect: Effect;
}> = [
  {
    id: "glyph-pure",
    title: "Glyph Pure",
    subtitle: "Чистый белый свет как на глифах Nothing",
    effect: {
      kind: "static",
      colors: [
        [245, 245, 242],
        [215, 25, 33],
      ],
      speed: 0.4,
      brightness: 0.9,
      reverse: false,
    },
  },
  {
    id: "nothing-red",
    title: "Nothing Red",
    subtitle: "Фирменный красный акцент #D71921 с плавным дыханием",
    effect: {
      kind: "breathing",
      colors: [
        [215, 25, 33],
        [255, 255, 255],
      ],
      speed: 0.35,
      brightness: 1,
      reverse: false,
    },
  },
  {
    id: "signal-comet",
    title: "Signal Comet",
    subtitle: "Белый импульс по красному тлеющему следу",
    effect: {
      kind: "comet",
      colors: [
        [255, 255, 255],
        [215, 25, 33],
      ],
      speed: 0.52,
      brightness: 1,
      reverse: false,
    },
  },
  {
    id: "monolith-gradient",
    title: "Warm / Ice",
    subtitle: "Двухцветный перелив тёплого янтаря и холодного льда",
    effect: {
      kind: "gradient",
      colors: [
        [255, 130, 40],
        [120, 210, 255],
      ],
      speed: 0.38,
      brightness: 0.92,
      reverse: false,
    },
  },
  {
    id: "prism-wave",
    title: "Prism Wave",
    subtitle: "Бегущая спектральная волна через весь корпус",
    effect: {
      kind: "wave",
      colors: [
        [255, 255, 255],
        [215, 25, 33],
      ],
      speed: 0.45,
      brightness: 0.95,
      reverse: false,
    },
  },
  {
    id: "stealth",
    title: "Blackout",
    subtitle: "Полное отключение всех светодиодов для ночной работы",
    effect: {
      kind: "off",
      colors: [
        [0, 0, 0],
        [0, 0, 0],
      ],
      speed: 0.5,
      brightness: 0,
      reverse: false,
    },
  },
];

export function ProfilesPage() {
  const { profiles, saveProfile, applyProfile, deleteProfile, updateLighting, toast } = useStore();
  const [name, setName] = useState("");

  const handleSave = async (e: FormEvent) => {
    e.preventDefault();
    const trimmed = name.trim();
    if (!trimmed) return;
    try {
      await saveProfile(trimmed);
      setName("");
    } catch (err) {
      toast(String(err));
    }
  };

  return (
    <div className="page">
      <header className="page-head">
        <div className="titles">
          <p className="label">03 / Сцены и память · {profiles.length} сохр.</p>
          <h1>Профили</h1>
        </div>
      </header>

      <section className="card section">
        <p className="label">Сохранить текущее состояние</p>
        <form className="row" onSubmit={handleSave}>
          <input
            id="profile-name-input"
            className="input"
            style={{ flex: 1 }}
            placeholder="Название профиля, например «Ночной монтаж»"
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
          <button
            id="btn-save-profile"
            type="submit"
            className="btn primary"
            disabled={!name.trim()}
          >
            Сохранить сцену
          </button>
        </form>
      </section>

      <section className="section">
        <p className="label">Фирменные пресеты</p>
        <div className="grid">
          {BUILTIN_PRESETS.map((preset) => (
            <div key={preset.id} className="card profile">
              <div className="row between">
                <span className="chip">{EFFECT_TITLE[preset.effect.kind]}</span>
                <div className="row" style={{ gap: 6 }}>
                  {preset.effect.colors.slice(0, 2).map((c, idx) => (
                    <span
                      key={idx}
                      style={{
                        width: 12,
                        height: 12,
                        borderRadius: "50%",
                        background: toHex(c),
                        border: "1px solid var(--line-strong)",
                      }}
                    />
                  ))}
                </div>
              </div>
              <div className="stack" style={{ gap: 4 }}>
                <div className="name">{preset.title}</div>
                <div className="dim" style={{ fontSize: 13 }}>
                  {preset.subtitle}
                </div>
              </div>
              <div className="row" style={{ marginTop: "auto" }}>
                <button
                  id={`preset-${preset.id}`}
                  type="button"
                  className="btn small primary"
                  onClick={() => {
                    updateLighting((l) => ({
                      ...l,
                      power: preset.effect.kind !== "off",
                      sync: true,
                      syncEffect: JSON.parse(JSON.stringify(preset.effect)),
                    }));
                    toast(`Пресет «${preset.title}» активирован`);
                  }}
                >
                  Применить
                </button>
              </div>
            </div>
          ))}
        </div>
      </section>

      <section className="section">
        <p className="label">Пользовательские профили</p>
        {profiles.length === 0 ? (
          <div className="card">
            <p className="dim" style={{ margin: 0 }}>
              Сохранённых профилей пока нет. Настройте подсветку устройств или синхронизацию и сохраните сцену выше.
            </p>
          </div>
        ) : (
          <div className="grid">
            {profiles.map((p) => {
              const eff = p.lighting.sync
                ? p.lighting.syncEffect
                : Object.values(p.lighting.devices)[0]?.effect ?? p.lighting.syncEffect;
              const date = p.updatedAt
                ? new Date(p.updatedAt * 1000).toLocaleDateString("ru-RU", {
                    day: "2-digit",
                    month: "2-digit",
                    hour: "2-digit",
                    minute: "2-digit",
                  })
                : "";

              return (
                <div key={p.name} className="card profile">
                  <div className="row between">
                    <span className="chip">
                      {p.lighting.sync
                        ? `SYNC · ${EFFECT_TITLE[eff.kind]}`
                        : `${Object.keys(p.lighting.devices).length} устр.`}
                    </span>
                    <span className="mono dim" style={{ fontSize: 11 }}>
                      {date}
                    </span>
                  </div>

                  <div className="name">{p.name}</div>

                  <div className="row between" style={{ marginTop: "auto" }}>
                    <button
                      type="button"
                      className="btn small primary"
                      onClick={() => applyProfile(p.name)}
                    >
                      Применить
                    </button>
                    <button
                      type="button"
                      className="btn small danger"
                      onClick={() => deleteProfile(p.name)}
                    >
                      Удалить
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>
    </div>
  );
}
