//! Software lighting effects. Every effect is a pure function of time and
//! LED position, so the same effect can span several devices seamlessly.

use serde::{Deserialize, Serialize};

use crate::ambilight::AmbilightCfg;
use crate::model::Rgb;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EffectKind {
    Off,
    Static,
    Breathing,
    Spectrum,
    Wave,
    Comet,
    Gradient,
    /// Colors from the edges of a monitor (rendered by the engine with a
    /// screen grab, see `ambilight.rs`).
    Ambilight,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Effect {
    pub kind: EffectKind,
    /// Effect colors. `[0]` is primary, `[1]` secondary.
    pub colors: Vec<Rgb>,
    /// `0..=1`
    pub speed: f32,
    /// `0..=1`
    pub brightness: f32,
    pub reverse: bool,
    pub ambilight: AmbilightCfg,
}

impl Default for Effect {
    fn default() -> Self {
        Effect {
            kind: EffectKind::Static,
            colors: vec![Rgb::WHITE, Rgb(215, 25, 33)],
            speed: 0.5,
            brightness: 1.0,
            reverse: false,
            ambilight: AmbilightCfg::default(),
        }
    }
}

impl Effect {
    fn color(&self, i: usize) -> Rgb {
        self.colors.get(i).copied().unwrap_or(match i {
            0 => Rgb::WHITE,
            _ => Rgb(215, 25, 33),
        })
    }
}

/// Cycles per second for a `0..=1` speed value.
fn rate(speed: f32) -> f64 {
    let s = speed.clamp(0.0, 1.0) as f64;
    0.05 + s * s * 1.5
}

fn phase(t: f64, cycles_per_sec: f64) -> f32 {
    (t * cycles_per_sec).rem_euclid(1.0) as f32
}

/// Renders `effect` into `out`.
///
/// * `positions` — local position of each LED, `0..=1` (same length as `out`).
/// * `offset`, `span` — maps local positions into a global coordinate
///   `offset + span * p`, used to stretch one effect across several zones/devices.
pub fn render(effect: &Effect, t: f64, positions: &[f32], offset: f32, span: f32, out: &mut [Rgb]) {
    let b = effect.brightness.clamp(0.0, 1.0);
    let c0 = effect.color(0);
    let c1 = effect.color(1);
    let r = rate(effect.speed);
    let dir = if effect.reverse { -1.0f32 } else { 1.0 };
    let gpos = |i: usize| -> f32 {
        let p = positions.get(i).copied().unwrap_or(0.0);
        offset + span * p
    };

    match effect.kind {
        // Needs a screen grab: the engine renders it; black if called here.
        EffectKind::Off | EffectKind::Ambilight => out.fill(Rgb::BLACK),
        EffectKind::Static => out.fill(c0.scale(b)),
        EffectKind::Breathing => {
            let k = 0.5 - 0.5 * (std::f32::consts::TAU * phase(t, r)).cos();
            // Ease so the "off" part lingers a bit, like a glyph pulse.
            let k = k * k * (3.0 - 2.0 * k);
            out.fill(c0.scale(k * b));
        }
        EffectKind::Spectrum => {
            let h = phase(t, r * 0.25) * dir;
            out.fill(Rgb::from_hsv(h, 1.0, b));
        }
        EffectKind::Wave => {
            let ph = phase(t, r * 0.5);
            for (i, px) in out.iter_mut().enumerate() {
                let h = gpos(i) - ph * dir;
                *px = Rgb::from_hsv(h, 1.0, b);
            }
        }
        EffectKind::Comet => {
            let head = phase(t, r * 0.6);
            let tail = 0.35f32;
            for (i, px) in out.iter_mut().enumerate() {
                let p = gpos(i).rem_euclid(1.0);
                let p = if effect.reverse { 1.0 - p } else { p };
                let d = (head - p).rem_euclid(1.0);
                let k = if d < tail { (1.0 - d / tail).powi(2) } else { 0.0 };
                *px = c1.scale(0.06 * b).lerp(c0.scale(b), k);
            }
        }
        EffectKind::Gradient => {
            let flow = (t * effect.speed.clamp(0.0, 1.0) as f64 * 0.3).rem_euclid(1.0) as f32;
            for (i, px) in out.iter_mut().enumerate() {
                let x = (gpos(i) - flow * dir).rem_euclid(1.0);
                // Triangle wave so the gradient loops without a hard seam.
                let k = 1.0 - (2.0 * x - 1.0).abs();
                *px = c0.lerp(c1, k).scale(b);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_and_off() {
        let mut out = vec![Rgb::BLACK; 3];
        let pos = [0.0, 0.5, 1.0];
        let e = Effect { kind: EffectKind::Static, colors: vec![Rgb(10, 20, 30)], ..Default::default() };
        render(&e, 1.0, &pos, 0.0, 1.0, &mut out);
        assert!(out.iter().all(|c| *c == Rgb(10, 20, 30)));
        let e = Effect { kind: EffectKind::Off, ..Default::default() };
        render(&e, 1.0, &pos, 0.0, 1.0, &mut out);
        assert!(out.iter().all(|c| *c == Rgb::BLACK));
    }

    #[test]
    fn wave_varies_with_position() {
        let mut out = vec![Rgb::BLACK; 3];
        let e = Effect { kind: EffectKind::Wave, ..Default::default() };
        render(&e, 0.0, &[0.0, 0.33, 0.66], 0.0, 1.0, &mut out);
        assert_ne!(out[0], out[1]);
        assert_ne!(out[1], out[2]);
    }

    #[test]
    fn brightness_scales() {
        let mut out = vec![Rgb::BLACK; 1];
        let e = Effect { kind: EffectKind::Static, colors: vec![Rgb::WHITE], brightness: 0.5, ..Default::default() };
        render(&e, 0.0, &[0.0], 0.0, 1.0, &mut out);
        assert_eq!(out[0], Rgb(128, 128, 128));
    }
}
