import { useEffect, useRef, useState, type PointerEvent } from "react";
import type { Rgb } from "../lib/api";
import { SWATCHES, fromHex, hsvToRgb, rgbToHsv, toHex } from "../lib/color";

export function ColorPicker({
  colors,
  slotCount,
  onChange,
}: {
  colors: Rgb[];
  slotCount: 1 | 2;
  onChange: (next: Rgb[]) => void;
}) {
  const [slot, setSlot] = useState<0 | 1>(0);
  const activeSlot: 0 | 1 = slotCount === 1 ? 0 : slot;
  const current: Rgb = colors[activeSlot] ?? (activeSlot === 0 ? [255, 255, 255] : [215, 25, 33]);

  const [hsv, setHsv] = useState<[number, number, number]>(() => rgbToHsv(current));
  const [hexDraft, setHexDraft] = useState<string>(() => toHex(current).toUpperCase());

  const svRef = useRef<HTMLDivElement | null>(null);
  const hueRef = useRef<HTMLDivElement | null>(null);

  // Sync external color changes without clobbering hue when S=0 or V=0
  useEffect(() => {
    const [nh, ns, nv] = rgbToHsv(current);
    setHsv(([oh]) => [ns < 0.01 || nv < 0.01 ? oh : nh, ns, nv]);
    setHexDraft(toHex(current).toUpperCase());
  }, [current[0], current[1], current[2], activeSlot]);

  const commitRgb = (rgb: Rgb, nextHsv?: [number, number, number]) => {
    if (nextHsv) setHsv(nextHsv);
    setHexDraft(toHex(rgb).toUpperCase());
    const c0: Rgb = colors[0] ?? [255, 255, 255];
    const c1: Rgb = colors[1] ?? [215, 25, 33];
    onChange(activeSlot === 0 ? [rgb, c1] : [c0, rgb]);
  };

  const updateSv = (e: PointerEvent<HTMLDivElement>) => {
    const el = svRef.current;
    if (!el) return;
    const r = el.getBoundingClientRect();
    const s = Math.max(0, Math.min(1, (e.clientX - r.left) / r.width));
    const v = Math.max(0, Math.min(1, 1 - (e.clientY - r.top) / r.height));
    const next: [number, number, number] = [hsv[0], s, v];
    commitRgb(hsvToRgb(next[0], next[1], next[2]), next);
  };

  const updateHue = (e: PointerEvent<HTMLDivElement>) => {
    const el = hueRef.current;
    if (!el) return;
    const r = el.getBoundingClientRect();
    const h = Math.max(0, Math.min(0.9999, (e.clientX - r.left) / r.width));
    const s = hsv[1] < 0.02 ? 1 : hsv[1];
    const v = hsv[2] < 0.02 ? 1 : hsv[2];
    const next: [number, number, number] = [h, s, v];
    commitRgb(hsvToRgb(next[0], next[1], next[2]), next);
  };

  const pureHue = toHex(hsvToRgb(hsv[0], 1, 1));

  return (
    <div className="picker">
      <div className="row between">
        <span className="label">Цвет</span>
        {slotCount === 2 && (
          <div className="slots" role="group" aria-label="Слот цвета">
            {([0, 1] as const).map((idx) => {
              const col = colors[idx] ?? (idx === 0 ? [255, 255, 255] : [215, 25, 33]);
              return (
                <button
                  key={idx}
                  type="button"
                  className="slot"
                  aria-pressed={activeSlot === idx}
                  onClick={() => setSlot(idx)}
                >
                  <i style={{ background: toHex(col) }} />
                  <span>{idx === 0 ? "Основной" : "Второй"}</span>
                </button>
              );
            })}
          </div>
        )}
      </div>

      <div
        ref={svRef}
        className="sv"
        style={{
          background: `linear-gradient(to top, #000, transparent), linear-gradient(to right, #fff, ${pureHue})`,
        }}
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId);
          updateSv(e);
        }}
        onPointerMove={(e) => {
          if (e.buttons & 1) updateSv(e);
        }}
      >
        <div
          className="knob"
          style={{
            left: `${hsv[1] * 100}%`,
            top: `${(1 - hsv[2]) * 100}%`,
            background: toHex(current),
          }}
        />
      </div>

      <div
        ref={hueRef}
        className="hue"
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId);
          updateHue(e);
        }}
        onPointerMove={(e) => {
          if (e.buttons & 1) updateHue(e);
        }}
      >
        <div
          className="knob"
          style={{
            left: `${hsv[0] * 100}%`,
            background: pureHue,
          }}
        />
      </div>

      <div className="swatches">
        {SWATCHES.map((sw, i) => (
          <button
            key={i}
            type="button"
            className="swatch"
            aria-label={`Цвет ${toHex(sw)}`}
            style={{ background: toHex(sw) }}
            onClick={() => commitRgb(sw, rgbToHsv(sw))}
          />
        ))}
        <input
          id="hex-color-input"
          className="input"
          value={hexDraft}
          maxLength={7}
          aria-label="HEX-код цвета"
          onChange={(e) => {
            const val = e.target.value;
            setHexDraft(val);
            const parsed = fromHex(val);
            if (parsed) commitRgb(parsed, rgbToHsv(parsed));
          }}
          onBlur={() => setHexDraft(toHex(current).toUpperCase())}
        />
      </div>
    </div>
  );
}
