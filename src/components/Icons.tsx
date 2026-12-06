import type { EffectKind } from "../lib/api";

const GLYPHS: Record<string, string[]> = {
  U: ["10001", "10001", "10001", "10001", "10001", "10001", "01110"],
  N: ["10001", "11001", "10101", "10101", "10011", "10001", "10001"],
  I: ["01110", "00100", "00100", "00100", "00100", "00100", "01110"],
  "·": ["000", "000", "000", "010", "000", "000", "000"],
  R: ["11110", "10001", "10001", "11110", "10100", "10010", "10001"],
  G: ["01110", "10001", "10000", "10111", "10001", "10001", "01110"],
  B: ["11110", "10001", "10001", "11110", "10001", "10001", "11110"],
};

/** Nothing OS–style 5×7 dot-matrix wordmark: UNI·RGB */
export function Wordmark({ text = "UNI·RGB" }: { text?: string }) {
  const step = 4;
  const r = 1.45;
  const dots: Array<{ x: number; y: number; accent: boolean }> = [];
  let cursor = 0;

  for (const ch of text) {
    const rows = GLYPHS[ch];
    if (!rows) {
      cursor += 3;
      continue;
    }
    const cols = rows[0].length;
    for (let y = 0; y < rows.length; y++) {
      for (let x = 0; x < cols; x++) {
        if (rows[y][x] === "1") {
          dots.push({
            x: (cursor + x) * step + step / 2,
            y: y * step + step / 2,
            accent: ch === "·",
          });
        }
      }
    }
    cursor += cols + 2;
  }

  const width = Math.max(1, (cursor - 2) * step);
  const height = 7 * step;

  return (
    <svg
      width={width}
      height={height}
      viewBox={`0 0 ${width} ${height}`}
      aria-label="UniRGB"
      role="img"
    >
      {dots.map((d, i) => (
        <circle
          key={i}
          cx={d.x}
          cy={d.y}
          r={d.accent ? r * 1.25 : r}
          fill={d.accent ? "var(--accent)" : "currentColor"}
        />
      ))}
    </svg>
  );
}

export function EffectIcon({ kind }: { kind: EffectKind }) {
  const s = {
    width: 22,
    height: 22,
    viewBox: "0 0 22 22",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.5,
    strokeLinecap: "round" as const,
  };
  switch (kind) {
    case "off":
      return (
        <svg {...s}>
          <circle cx="11" cy="11" r="7" strokeDasharray="2 3" />
          <line x1="6" y1="16" x2="16" y2="6" />
        </svg>
      );
    case "static":
      return (
        <svg {...s}>
          <circle cx="11" cy="11" r="6" fill="currentColor" stroke="none" />
        </svg>
      );
    case "ambilight":
      return (
        <svg {...s}>
          <rect x="5" y="6" width="12" height="8" rx="1.5" />
          <line x1="9" y1="17.5" x2="13" y2="17.5" />
          <path d="M2.5 5v10M19.5 5v10M5 3h12" strokeOpacity="0.5" strokeDasharray="1.5 2" />
        </svg>
      );
    case "breathing":
      return (
        <svg {...s}>
          <circle cx="11" cy="11" r="3" fill="currentColor" stroke="none" />
          <circle cx="11" cy="11" r="6.5" strokeOpacity="0.65" />
          <circle cx="11" cy="11" r="9.5" strokeOpacity="0.3" />
        </svg>
      );
    case "spectrum":
      return (
        <svg {...s}>
          {[0, 45, 90, 135, 180, 225, 270, 315].map((deg, i) => {
            const a = (deg * Math.PI) / 180;
            return (
              <circle
                key={deg}
                cx={11 + Math.cos(a) * 7}
                cy={11 + Math.sin(a) * 7}
                r={1.5}
                fill="currentColor"
                fillOpacity={0.3 + (i / 8) * 0.7}
                stroke="none"
              />
            );
          })}
        </svg>
      );
    case "wave":
      return (
        <svg {...s}>
          <path d="M2 11c2.2-4 4.5-4 6.7 0s4.5 4 6.6 0 3.5-3.5 4.7-1" />
          <path d="M2 15.5c2.2-4 4.5-4 6.7 0s4.5 4 6.6 0 3.5-3.5 4.7-1" strokeOpacity="0.4" />
        </svg>
      );
    case "comet":
      return (
        <svg {...s}>
          <circle cx="17" cy="11" r="2.6" fill="currentColor" stroke="none" />
          <circle cx="11.5" cy="11" r="2" fill="currentColor" fillOpacity="0.6" stroke="none" />
          <circle cx="7" cy="11" r="1.4" fill="currentColor" fillOpacity="0.35" stroke="none" />
          <circle cx="3.5" cy="11" r="1" fill="currentColor" fillOpacity="0.18" stroke="none" />
        </svg>
      );
    case "gradient":
      return (
        <svg {...s}>
          {[3, 7, 11, 15, 19].map((x, i) => (
            <line key={x} x1={x} y1="5" x2={x} y2="17" strokeOpacity={0.25 + i * 0.18} strokeWidth="2" />
          ))}
        </svg>
      );
  }
}

export function DeviceIcon({ kind }: { kind: string }) {
  const s = {
    width: 18,
    height: 18,
    viewBox: "0 0 20 20",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.5,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
  };
  switch (kind) {
    case "keyboard":
    case "keypad":
      return (
        <svg {...s}>
          <rect x="2" y="5" width="16" height="10" rx="2.5" />
          <path d="M5.5 8.5h.01M8.5 8.5h.01M11.5 8.5h.01M14.5 8.5h.01M6.5 12h7" />
        </svg>
      );
    case "mouse":
      return (
        <svg {...s}>
          <rect x="6" y="2.5" width="8" height="15" rx="4" />
          <line x1="10" y1="5.5" x2="10" y2="8.5" />
        </svg>
      );
    case "gpu":
      return (
        <svg {...s}>
          <rect x="2.5" y="5.5" width="15" height="9" rx="2" />
          <circle cx="7.5" cy="10" r="2.2" />
          <circle cx="13" cy="10" r="2.2" />
        </svg>
      );
    case "dram":
      return (
        <svg {...s}>
          <rect x="3" y="6" width="14" height="8" rx="1.5" />
          <path d="M6 9v2M10 9v2M14 9v2" />
        </svg>
      );
    case "cooler":
      return (
        <svg {...s}>
          <rect x="3" y="3" width="14" height="14" rx="3" />
          <circle cx="10" cy="10" r="4.2" />
          <circle cx="10" cy="10" r="1" fill="currentColor" />
        </svg>
      );
    case "motherboard":
      return (
        <svg {...s}>
          <rect x="3" y="3" width="14" height="14" rx="2" />
          <rect x="6.5" y="6.5" width="4.5" height="4.5" rx="0.8" />
          <line x1="13.5" y1="6.5" x2="13.5" y2="13.5" />
          <line x1="6.5" y1="14" x2="11" y2="14" />
        </svg>
      );
    case "ledstrip":
    case "light":
      return (
        <svg {...s}>
          {[3.5, 7.8, 12.2, 16.5].map((x) => (
            <circle key={x} cx={x} cy="10" r="1.6" fill="currentColor" stroke="none" />
          ))}
        </svg>
      );
    default:
      return (
        <svg {...s}>
          <rect x="3.5" y="3.5" width="13" height="13" rx="3" />
          <circle cx="10" cy="10" r="2" fill="currentColor" stroke="none" />
        </svg>
      );
  }
}

export const KIND_LABEL: Record<string, string> = {
  motherboard: "Материнская плата",
  dram: "Память",
  gpu: "Видеокарта",
  cooler: "Охлаждение",
  ledstrip: "LED-лента",
  keyboard: "Клавиатура",
  mouse: "Мышь",
  mousemat: "Коврик",
  headset: "Гарнитура",
  headsetStand: "Подставка",
  gamepad: "Геймпад",
  light: "Свет",
  speaker: "Акустика",
  virtual: "Виртуальное",
  storage: "Накопитель",
  case: "Корпус",
  microphone: "Микрофон",
  accessory: "Аксессуар",
  keypad: "Кейпад",
  unknown: "Устройство",
};
