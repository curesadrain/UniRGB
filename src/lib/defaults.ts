import type { Effect } from "./api";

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
