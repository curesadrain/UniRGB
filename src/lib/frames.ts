import type { Frame } from "./api";

/**
 * Latest LED frame, kept outside React so 15–30 fps previews never trigger
 * component re-renders. Canvases read it in their own rAF loop.
 */
let latest: Frame = {};
let stamp = 0;

export const frames = {
  set(f: Frame) {
    latest = f;
    stamp++;
  },
  clear() {
    latest = {};
    stamp++;
  },
  get(deviceId: string): string | undefined {
    return latest[deviceId];
  },
  get stamp() {
    return stamp;
  },
};

/** Reads LED `i` from a hex frame as a CSS color, or null if unknown. */
export function ledColor(hex: string | undefined, i: number): string | null {
  if (!hex || hex.length < (i + 1) * 6) return null;
  return "#" + hex.substr(i * 6, 6);
}

/** Average color of LEDs [start, start+count) — handy for glows. */
export function averageColor(hex: string | undefined, start: number, count: number): [number, number, number] | null {
  if (!hex || count <= 0) return null;
  let r = 0,
    g = 0,
    b = 0,
    n = 0;
  for (let i = start; i < start + count; i++) {
    const o = i * 6;
    if (o + 6 > hex.length) break;
    r += parseInt(hex.substr(o, 2), 16);
    g += parseInt(hex.substr(o + 2, 2), 16);
    b += parseInt(hex.substr(o + 4, 2), 16);
    n++;
  }
  return n ? [r / n, g / n, b / n] : null;
}
