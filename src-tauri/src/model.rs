//! Hardware-agnostic data model shared by all backends and the UI.

use serde::{Deserialize, Serialize};

/// A single LED color. Serialized as `[r, g, b]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const BLACK: Rgb = Rgb(0, 0, 0);
    pub const WHITE: Rgb = Rgb(255, 255, 255);

    pub fn scale(self, k: f32) -> Rgb {
        let k = k.clamp(0.0, 1.0);
        Rgb(
            (self.0 as f32 * k).round() as u8,
            (self.1 as f32 * k).round() as u8,
            (self.2 as f32 * k).round() as u8,
        )
    }

    pub fn lerp(self, other: Rgb, k: f32) -> Rgb {
        let k = k.clamp(0.0, 1.0);
        let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k).round() as u8;
        Rgb(mix(self.0, other.0), mix(self.1, other.1), mix(self.2, other.2))
    }

    /// `h`, `s`, `v` in `0..=1`.
    pub fn from_hsv(h: f32, s: f32, v: f32) -> Rgb {
        let h = h.rem_euclid(1.0) * 6.0;
        let i = h.floor() as i32;
        let f = h - i as f32;
        let p = v * (1.0 - s);
        let q = v * (1.0 - s * f);
        let t = v * (1.0 - s * (1.0 - f));
        let (r, g, b) = match i {
            0 => (v, t, p),
            1 => (q, v, p),
            2 => (p, v, t),
            3 => (p, q, v),
            4 => (t, p, v),
            _ => (v, p, q),
        };
        Rgb(
            (r * 255.0).round() as u8,
            (g * 255.0).round() as u8,
            (b * 255.0).round() as u8,
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Matrix {
    pub height: u32,
    pub width: u32,
    /// Row-major map of zone-relative LED indices; `u32::MAX` means "no LED".
    pub map: Vec<u32>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ZoneKind {
    Single,
    Linear,
    Matrix,
}

impl ZoneKind {
    pub fn from_raw(v: i32) -> ZoneKind {
        match v {
            0 => ZoneKind::Single,
            2 => ZoneKind::Matrix,
            _ => ZoneKind::Linear,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Zone {
    pub name: String,
    pub kind: ZoneKind,
    /// Index of the first LED of this zone inside the device LED array.
    pub start: usize,
    pub leds_count: usize,
    /// Allowed size range; `leds_min != leds_max` means the user has to tell
    /// OpenRGB how many LEDs are attached (ARGB headers, fan hub channels).
    #[serde(default)]
    pub leds_min: usize,
    #[serde(default)]
    pub leds_max: usize,
    pub matrix: Option<Matrix>,
}

impl Zone {
    pub fn resizable(&self) -> bool {
        self.leds_max > self.leds_min
    }
}

/// OpenRGB `mode` flags (RGBController.h).
pub mod mode_flags {
    pub const HAS_BRIGHTNESS: u32 = 1 << 4;
    pub const MANUAL_SAVE: u32 = 1 << 8;
    pub const AUTOMATIC_SAVE: u32 = 1 << 9;
}

/// OpenRGB `mode.color_mode` values.
pub mod color_mode {
    pub const NONE: u32 = 0;
    pub const PER_LED: u32 = 1;
    pub const MODE_SPECIFIC: u32 = 2;
}

/// A hardware mode exactly as OpenRGB describes it, so it can be sent back
/// with `UpdateMode` / `SaveMode`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Mode {
    pub name: String,
    pub value: i32,
    pub flags: u32,
    pub speed_min: u32,
    pub speed_max: u32,
    pub brightness_min: u32,
    pub brightness_max: u32,
    pub colors_min: u32,
    pub colors_max: u32,
    pub speed: u32,
    pub brightness: u32,
    pub direction: u32,
    pub color_mode: u32,
    pub colors: Vec<Rgb>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    /// Index on the backend (OpenRGB controller index).
    pub index: u32,
    /// Stable identifier used to persist per-device settings.
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub description: String,
    pub version: String,
    pub serial: String,
    pub location: String,
    /// Normalized device type, e.g. `keyboard`, `gpu`, `ledstrip`.
    pub kind: String,
    pub modes: Vec<Mode>,
    pub active_mode: i32,
    pub zones: Vec<Zone>,
    pub led_count: usize,
    /// Per-LED position inside its zone, `0..=1`. Matrix zones use the
    /// horizontal position so that waves sweep across keyboards nicely.
    #[serde(skip)]
    pub positions: Vec<f32>,
}

impl Device {
    pub fn make_id(name: &str, location: &str, serial: &str) -> String {
        format!("{name}|{location}|{serial}")
    }

    /// Recomputes `start` of every zone, `led_count` (if needed) and `positions`.
    pub fn finalize(&mut self) {
        let mut start = 0usize;
        for z in &mut self.zones {
            z.start = start;
            start += z.leds_count;
        }
        if self.led_count < start {
            self.led_count = start;
        }
        let mut pos = vec![0.0f32; self.led_count];
        for z in &self.zones {
            let n = z.leds_count;
            if n == 0 {
                continue;
            }
            // Linear default.
            for i in 0..n {
                if let Some(p) = pos.get_mut(z.start + i) {
                    *p = if n == 1 { 0.5 } else { i as f32 / (n - 1) as f32 };
                }
            }
            if let Some(m) = &z.matrix {
                if m.width > 0 {
                    for row in 0..m.height {
                        for col in 0..m.width {
                            let idx = (row * m.width + col) as usize;
                            if let Some(&led) = m.map.get(idx) {
                                if led != u32::MAX && (led as usize) < n {
                                    let p = if m.width == 1 {
                                        0.5
                                    } else {
                                        col as f32 / (m.width - 1) as f32
                                    };
                                    if let Some(slot) = pos.get_mut(z.start + led as usize) {
                                        *slot = p;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        self.positions = pos;
    }
}

pub fn device_kind_name(raw: i32) -> &'static str {
    match raw {
        0 => "motherboard",
        1 => "dram",
        2 => "gpu",
        3 => "cooler",
        4 => "ledstrip",
        5 => "keyboard",
        6 => "mouse",
        7 => "mousemat",
        8 => "headset",
        9 => "headsetStand",
        10 => "gamepad",
        11 => "light",
        12 => "speaker",
        13 => "virtual",
        14 => "storage",
        15 => "case",
        16 => "microphone",
        17 => "accessory",
        18 => "keypad",
        _ => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_primaries() {
        assert_eq!(Rgb::from_hsv(0.0, 1.0, 1.0), Rgb(255, 0, 0));
        assert_eq!(Rgb::from_hsv(1.0 / 3.0, 1.0, 1.0), Rgb(0, 255, 0));
        assert_eq!(Rgb::from_hsv(2.0 / 3.0, 1.0, 1.0), Rgb(0, 0, 255));
        assert_eq!(Rgb::from_hsv(0.5, 0.0, 1.0), Rgb::WHITE);
    }

    #[test]
    fn finalize_positions() {
        let mut d = Device {
            index: 0,
            id: String::new(),
            name: "x".into(),
            vendor: String::new(),
            description: String::new(),
            version: String::new(),
            serial: String::new(),
            location: String::new(),
            kind: "ledstrip".into(),
            modes: vec![],
            active_mode: 0,
            zones: vec![
                Zone { name: "a".into(), kind: ZoneKind::Linear, start: 0, leds_count: 3, leds_min: 3, leds_max: 3, matrix: None },
                Zone { name: "b".into(), kind: ZoneKind::Single, start: 0, leds_count: 1, leds_min: 1, leds_max: 1, matrix: None },
            ],
            led_count: 0,
            positions: vec![],
        };
        d.finalize();
        assert_eq!(d.led_count, 4);
        assert_eq!(d.zones[1].start, 3);
        assert_eq!(d.positions, vec![0.0, 0.5, 1.0, 0.5]);
    }
}
