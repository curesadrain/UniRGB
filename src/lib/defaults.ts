import type { AmbilightCfg, Effect } from "./api";

export const DEFAULT_AMBILIGHT: AmbilightCfg = {
  monitor: 0,
  start: "bottomLeft",
  clockwise: true,
  top: 0,
  right: 0,
  bottom: 0,
  left: 0,
  skip: 0,
  depth: 0.12,
  smoothing: 0.5,
  saturation: 1.2,
};

/**
 * Lives in its own module on purpose: `api.ts` and `webFallback.ts` both need
 * it, and keeping it in `api.ts` created an import cycle that crashed the
 * bundle at startup with a TDZ ReferenceError (black window in v0.2.0).
 */
export const DEFAULT_EFFECT: Effect = {
  kind: "static",
  colors: [
    [255, 255, 255],
    [215, 25, 33],
  ],
  speed: 0.5,
  brightness: 1,
  reverse: false,
};
