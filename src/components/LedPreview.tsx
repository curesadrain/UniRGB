import { useEffect, useRef } from "react";
import type { Device, Zone } from "../lib/api";
import { frames } from "../lib/frames";

const U32_MAX = 0xffffffff;

function parseRgb(hex: string | undefined, ledIndex: number): [number, number, number] {
  const o = ledIndex * 6;
  if (!hex || o + 6 > hex.length) return [0, 0, 0];
  const n = parseInt(hex.slice(o, o + 6), 16);
  if (Number.isNaN(n)) return [0, 0, 0];
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

let offCache: { theme: string | undefined; color: string } | null = null;

/** Unlit-dot color for the current theme (cached: getComputedStyle is not free at 30 fps). */
function dotOffColor(): string {
  const theme = document.documentElement.dataset.theme;
  if (!offCache || offCache.theme !== theme) {
    const color = getComputedStyle(document.documentElement).getPropertyValue("--dot-off").trim() || "#1e1e1e";
    offCache = { theme, color };
  }
  return offCache.color;
}

/** Tracks an element's width without forcing layout every animation frame. */
function observeWidth(el: Element, onWidth: (w: number) => void): () => void {
  onWidth(el.getBoundingClientRect().width);
  const ro = new ResizeObserver((entries) => {
    for (const e of entries) onWidth(e.contentRect.width);
  });
  ro.observe(el);
  return () => ro.disconnect();
}

function drawDot(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  r: number,
  rgb: [number, number, number],
  offFill: string
) {
  const [cr, cg, cb] = rgb;
  const lum = Math.max(cr, cg, cb);
  if (lum <= 3) {
    ctx.fillStyle = offFill;
    ctx.beginPath();
    ctx.arc(x, y, r, 0, Math.PI * 2);
    ctx.fill();
    return;
  }
  if (lum > 40) {
    const glow = ctx.createRadialGradient(x, y, r * 0.2, x, y, r * 2.4);
    glow.addColorStop(0, `rgba(${cr},${cg},${cb},0.36)`);
    glow.addColorStop(1, `rgba(${cr},${cg},${cb},0)`);
    ctx.fillStyle = glow;
    ctx.beginPath();
    ctx.arc(x, y, r * 2.4, 0, Math.PI * 2);
    ctx.fill();
  }
  ctx.fillStyle = `rgb(${cr},${cg},${cb})`;
  ctx.beginPath();
  ctx.arc(x, y, r, 0, Math.PI * 2);
  ctx.fill();
}

/**
 * Live dot-matrix preview for a whole device or a single zone.
 * Reads directly from `frames` inside requestAnimationFrame — zero React re-renders.
 */
export function LedPreview({
  device,
  zone,
  height = 56,
}: {
  device: Device;
  zone?: Zone;
  height?: number;
}) {
  const ref = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    let raf = 0;
    let lastStamp = -1;
    let lastW = 0;
    let cssW = 0;
    const stopObserving = observeWidth(canvas, (w) => (cssW = w));

    const matrixZone = zone?.matrix ? zone : !zone && device.zones.length === 1 && device.zones[0].matrix ? device.zones[0] : null;

    const draw = () => {
      const w = Math.max(40, Math.floor(cssW));
      const h = height;
      const dpr = window.devicePixelRatio || 1;
      const resized = w !== lastW;

      if (resized || frames.stamp !== lastStamp) {
        if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
          canvas.width = Math.round(w * dpr);
          canvas.height = Math.round(h * dpr);
        }
        lastW = w;
        lastStamp = frames.stamp;

        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        ctx.clearRect(0, 0, w, h);
        const hex = frames.get(device.id);
        const off = dotOffColor();

        if (matrixZone && matrixZone.matrix) {
          const { width: cols, height: rows, map } = matrixZone.matrix;
          const pad = 6;
          const stepX = (w - pad * 2) / Math.max(1, cols);
          const stepY = (h - pad * 2) / Math.max(1, rows);
          const step = Math.min(stepX, stepY);
          const r = Math.max(1.8, Math.min(4.2, step * 0.34));
          const ox = (w - step * cols) / 2 + step / 2;
          const oy = (h - step * rows) / 2 + step / 2;

          for (let row = 0; row < rows; row++) {
            for (let col = 0; col < cols; col++) {
              const rel = map[row * cols + col];
              if (rel === undefined || rel === U32_MAX) continue;
              const rgb = parseRgb(hex, matrixZone.start + rel);
              drawDot(ctx, ox + col * step, oy + row * step, r, rgb, off);
            }
          }
        } else {
          const start = zone ? zone.start : 0;
          const total = zone ? zone.ledsCount : device.ledCount;
          const maxDots = Math.max(1, Math.min(total, Math.floor((w - 12) / 9)));
          const rows = total > 28 && h >= 44 ? 2 : 1;
          const perRow = Math.max(1, Math.ceil(Math.min(total, maxDots * rows) / rows));
          const count = Math.min(total, perRow * rows);
          const stepX = (w - 16) / Math.max(1, perRow);
          const r = Math.max(2.2, Math.min(4.8, stepX * 0.32));

          for (let i = 0; i < count; i++) {
            const ledIdx = start + Math.min(total - 1, Math.round((i / Math.max(1, count - 1)) * (total - 1)));
            const row = Math.floor(i / perRow);
            const col = i % perRow;
            const colsInRow = row === rows - 1 ? count - row * perRow : perRow;
            const rowW = (colsInRow - 1) * stepX;
            const x = perRow === 1 ? w / 2 : (w - rowW) / 2 + col * stepX;
            const y = rows === 1 ? h / 2 : h / 2 + (row === 0 ? -8 : 8);
            drawDot(ctx, x, y, r, parseRgb(hex, ledIdx), off);
          }
        }
      }
      raf = requestAnimationFrame(draw);
    };

    raf = requestAnimationFrame(draw);
    return () => {
      cancelAnimationFrame(raf);
      stopObserving();
    };
  }, [device, zone, height]);

  return <canvas ref={ref} className="dotcanvas" style={{ height }} />;
}

/**
 * Continuous Glyph-style dot bar spanning every connected device in order,
 * showing how synchronized effects travel across the whole PC.
 */
export function RigPreview({ devices }: { devices: Device[] }) {
  const ref = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    let raf = 0;
    let lastStamp = -1;
    let lastW = 0;
    let cssW = 0;
    const stopObserving = observeWidth(canvas, (w) => (cssW = w));
    const h = 68;
    const totalLeds = devices.reduce((n, d) => n + d.ledCount, 0);

    const draw = () => {
      const w = Math.max(80, Math.floor(cssW));
      const dpr = window.devicePixelRatio || 1;
      if (w !== lastW || frames.stamp !== lastStamp) {
        if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
          canvas.width = Math.round(w * dpr);
          canvas.height = Math.round(h * dpr);
        }
        lastW = w;
        lastStamp = frames.stamp;
        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        ctx.clearRect(0, 0, w, h);

        const off = dotOffColor();
        if (totalLeds > 0) {
          const dots = Math.min(72, Math.max(devices.length * 4, Math.floor((w - 24) / 11)));
          const step = (w - 24) / Math.max(1, dots - 1);
          const r = Math.max(2.5, Math.min(4.5, step * 0.32));

          // Map each sampled dot back to (device, ledIndex)
          for (let i = 0; i < dots; i++) {
            const globalIdx = Math.min(totalLeds - 1, Math.round((i / Math.max(1, dots - 1)) * (totalLeds - 1)));
            let acc = 0;
            let rgb: [number, number, number] = [0, 0, 0];
            for (const d of devices) {
              if (globalIdx < acc + d.ledCount) {
                rgb = parseRgb(frames.get(d.id), globalIdx - acc);
                break;
              }
              acc += d.ledCount;
            }
            const x = dots === 1 ? w / 2 : 12 + i * step;
            drawDot(ctx, x, h / 2, r, rgb, off);
          }
        }
      }
      raf = requestAnimationFrame(draw);
    };

    raf = requestAnimationFrame(draw);
    return () => {
      cancelAnimationFrame(raf);
      stopObserving();
    };
  }, [devices]);

  return <canvas ref={ref} className="dotcanvas" style={{ height: 68 }} />;
}
