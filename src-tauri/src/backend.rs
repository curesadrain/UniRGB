//! Lighting backends: real hardware via OpenRGB, or a built-in demo rig.

use std::time::Duration;

use serde::Serialize;

use crate::fans::LearnedLink;
use crate::model::{color_mode, mode_flags, Device, Matrix, Mode, Rgb, Zone, ZoneKind};
use crate::openrgb::{OpenRgbClient, Res};

/// What happened to one device when the power-on color was applied.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "result")]
pub enum BootOutcome {
    /// Written to the controller's own memory: shows from power-on (BIOS).
    Hardware { mode: String },
    /// Applied, but the controller cannot store it; OpenRGB re-applies it
    /// when its service starts (early Windows boot) and before shutdown.
    Windows { mode: String },
    Failed { error: String },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootDeviceReport {
    pub id: String,
    pub name: String,
    #[serde(flatten)]
    pub outcome: BootOutcome,
}

pub trait Backend: Send {
    fn devices(&mut self) -> Res<Vec<Device>>;
    /// Prepares a device for per-LED software control.
    fn prepare(&mut self, dev: &Device) -> Res<()>;
    fn update_leds(&mut self, index: u32, colors: &[Rgb]) -> Res<()>;
    /// Processes background notifications. Returns `true` if the device list changed.
    fn poll(&mut self) -> Res<bool>;
    /// Sets the number of LEDs of a resizable zone.
    fn resize_zone(&mut self, index: u32, zone_idx: u32, size: u32) -> Res<()>;
    /// Puts the device into a static `color` and, if `save`, stores it in the
    /// controller where the hardware supports it.
    fn apply_boot(&mut self, dev: &Device, color: Rgb, save: bool) -> BootOutcome;
}

/// Picks the hardware mode used for the power-on color: a real "Static"
/// mode when there is one (that is what controllers keep in flash), else
/// the per-LED Direct mode.
pub fn boot_mode(dev: &Device) -> Option<usize> {
    let by_name = |n: &str| dev.modes.iter().position(|m| m.name.eq_ignore_ascii_case(n));
    by_name("Static").or_else(|| by_name("Direct")).or_else(|| by_name("Custom"))
}

/// The mode description to send for a static `color`.
pub fn static_mode(m: &Mode, color: Rgb) -> Mode {
    let mut m = m.clone();
    if m.color_mode == color_mode::MODE_SPECIFIC {
        let n = (m.colors_min.max(1) as usize).max(m.colors.len());
        let n = if m.colors_max > 0 { n.min(m.colors_max as usize) } else { n };
        m.colors = vec![color; n.max(1)];
    }
    if m.flags & mode_flags::HAS_BRIGHTNESS != 0 && m.brightness_max >= m.brightness_min {
        m.brightness = m.brightness_max;
    }
    m
}

// ---------------------------------------------------------------------------

pub struct OpenRgbBackend {
    client: OpenRgbClient,
}

impl OpenRgbBackend {
    pub fn connect(host: &str, port: u16) -> Res<Self> {
        Ok(Self { client: OpenRgbClient::connect(host, port, "UniRGB")? })
    }

    pub fn protocol(&self) -> u32 {
        self.client.protocol
    }
}

impl Backend for OpenRgbBackend {
    fn devices(&mut self) -> Res<Vec<Device>> {
        self.client.devices()
    }

    fn prepare(&mut self, dev: &Device) -> Res<()> {
        self.client.set_custom_mode(dev.index)
    }

    fn update_leds(&mut self, index: u32, colors: &[Rgb]) -> Res<()> {
        self.client.update_leds(index, colors)
    }

    fn poll(&mut self) -> Res<bool> {
        self.client.poll()?;
        let changed = self.client.list_dirty;
        self.client.list_dirty = false;
        Ok(changed)
    }

    fn resize_zone(&mut self, index: u32, zone_idx: u32, size: u32) -> Res<()> {
        self.client.resize_zone(index, zone_idx, size)
    }

    fn apply_boot(&mut self, dev: &Device, color: Rgb, save: bool) -> BootOutcome {
        let Some(mi) = boot_mode(dev) else {
            return BootOutcome::Failed { error: "нет статичного или Direct-режима".into() };
        };
        let mode = static_mode(&dev.modes[mi], color);
        let pause = || std::thread::sleep(Duration::from_millis(60));
        let res = (|| -> Res<BootOutcome> {
            self.client.update_mode(dev.index, mi as u32, &mode)?;
            pause();
            if mode.color_mode != color_mode::MODE_SPECIFIC && dev.led_count > 0 {
                self.client.update_leds(dev.index, &vec![color; dev.led_count])?;
                pause();
            }
            if save && mode.flags & mode_flags::MANUAL_SAVE != 0 {
                self.client.save_mode(dev.index, mi as u32, &mode)?;
                // Flash writes are slow on some controllers.
                std::thread::sleep(Duration::from_millis(300));
                return Ok(BootOutcome::Hardware { mode: mode.name.clone() });
            }
            if mode.flags & mode_flags::AUTOMATIC_SAVE != 0 {
                return Ok(BootOutcome::Hardware { mode: mode.name.clone() });
            }
            Ok(BootOutcome::Windows { mode: mode.name.clone() })
        })();
        res.unwrap_or_else(|error| BootOutcome::Failed { error })
    }
}

// ---------------------------------------------------------------------------
// Learned devices (learning mode) on top of another backend
// ---------------------------------------------------------------------------

/// Device indices from here on belong to learned devices.
pub const LEARNED_BASE: u32 = 100_000;

/// Wraps the main backend (OpenRGB/demo) and appends devices that were
/// taught in learning mode; their frames go to the UniRGB service.
pub struct WithLearned {
    pub main: Box<dyn Backend>,
    link: LearnedLink,
    learned: Vec<(String, usize)>,
    checked: std::time::Instant,
}

impl WithLearned {
    pub fn new(main: Box<dyn Backend>) -> Self {
        WithLearned { main, link: LearnedLink::new(), learned: Vec::new(), checked: std::time::Instant::now() }
    }

    fn learned_devices(&mut self) -> Vec<Device> {
        let list = match self.link.call(&serde_json::json!({ "cmd": "learnedList" })) {
            Ok(v) => v.as_array().cloned().unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        let mut out = Vec::new();
        self.learned.clear();
        for (i, d) in list.iter().enumerate() {
            let (Some(id), Some(leds)) = (d["id"].as_str(), d["leds"].as_u64()) else { continue };
            if d["present"].as_bool() == Some(false) || leds == 0 {
                continue;
            }
            let leds = leds as usize;
            let name = d["name"].as_str().filter(|s| !s.is_empty()).unwrap_or(id).to_string();
            let location = format!("LEARNED:{id}");
            let mut dev = Device {
                index: LEARNED_BASE + i as u32,
                id: Device::make_id(&name, &location, ""),
                name,
                vendor: "UniRGB · обучено".into(),
                description: "Драйвер из режима обучения".into(),
                version: String::new(),
                serial: String::new(),
                location,
                kind: d["deviceKind"].as_str().unwrap_or("unknown").to_string(),
                modes: vec![Mode { name: "Direct".into(), flags: 1 << 5, color_mode: 1, ..Default::default() }],
                active_mode: 0,
                zones: vec![linear("LEDs", leds)],
                led_count: 0,
                positions: vec![],
            };
            dev.finalize();
            self.learned.push((id.to_string(), leds));
            out.push(dev);
        }
        out
    }

    fn send_learned(&mut self, index: u32, colors: &[Rgb]) {
        let Some((id, leds)) = self.learned.get((index - LEARNED_BASE) as usize).cloned() else { return };
        let mut hex = String::with_capacity(leds * 6);
        for i in 0..leds {
            let c = colors.get(i).copied().unwrap_or(Rgb::BLACK);
            hex.push_str(&format!("{:02x}{:02x}{:02x}", c.0, c.1, c.2));
        }
        // A learned device failing must never stop the OpenRGB lighting.
        let _ = self.link.call(&serde_json::json!({ "cmd": "learnedFrame", "id": id, "rgb": hex }));
    }
}

impl Backend for WithLearned {
    fn devices(&mut self) -> Res<Vec<Device>> {
        let mut devs = self.main.devices()?;
        devs.extend(self.learned_devices());
        self.checked = std::time::Instant::now();
        Ok(devs)
    }

    fn prepare(&mut self, dev: &Device) -> Res<()> {
        if dev.index >= LEARNED_BASE {
            return Ok(());
        }
        self.main.prepare(dev)
    }

    fn update_leds(&mut self, index: u32, colors: &[Rgb]) -> Res<()> {
        if index >= LEARNED_BASE {
            self.send_learned(index, colors);
            return Ok(());
        }
        self.main.update_leds(index, colors)
    }

    fn poll(&mut self) -> Res<bool> {
        let changed = self.main.poll()?;
        // Learned drivers can be added/removed or devices plugged in: re-check now and then.
        if !changed && self.checked.elapsed() > std::time::Duration::from_secs(5) {
            self.checked = std::time::Instant::now();
            let before = self.learned.clone();
            let _ = self.learned_devices();
            return Ok(before != self.learned);
        }
        Ok(changed)
    }

    fn resize_zone(&mut self, index: u32, zone_idx: u32, size: u32) -> Res<()> {
        if index >= LEARNED_BASE {
            return Err("Размер зоны выученного устройства задаётся драйвером".into());
        }
        self.main.resize_zone(index, zone_idx, size)
    }

    fn apply_boot(&mut self, dev: &Device, color: Rgb, save: bool) -> BootOutcome {
        if dev.index >= LEARNED_BASE {
            self.send_learned(dev.index, &vec![color; dev.led_count]);
            let r = self.link.call(&serde_json::json!({ "cmd": "learnedBoot", "color": [color.0, color.1, color.2] }));
            return match r {
                Ok(_) => BootOutcome::Windows { mode: "UniRGB".into() },
                Err(error) => BootOutcome::Failed { error },
            };
        }
        self.main.apply_boot(dev, color, save)
    }
}

// ---------------------------------------------------------------------------

/// A fake PC full of RGB, so the app is explorable without OpenRGB.
pub struct DemoBackend;

fn linear(name: &str, n: usize) -> Zone {
    Zone {
        name: name.into(),
        kind: if n == 1 { ZoneKind::Single } else { ZoneKind::Linear },
        start: 0,
        leds_count: n,
        leds_min: n,
        leds_max: n,
        matrix: None,
    }
}

fn keyboard_zone() -> Zone {
    // 6 rows of a TKL layout; widths sum to <= 17 columns.
    let rows: [usize; 6] = [13, 17, 17, 16, 15, 11];
    let width = 17u32;
    let height = rows.len() as u32;
    let mut map = vec![u32::MAX; (width * height) as usize];
    let mut led = 0u32;
    for (r, &count) in rows.iter().enumerate() {
        for c in 0..count {
            // Spread keys across the row so positions look natural.
            let col = if count >= width as usize {
                c
            } else {
                (c as f32 * (width - 1) as f32 / (count - 1) as f32).round() as usize
            };
            map[r * width as usize + col] = led;
            led += 1;
        }
    }
    Zone {
        name: "Keyboard".into(),
        kind: ZoneKind::Matrix,
        start: 0,
        leds_count: led as usize,
        leds_min: led as usize,
        leds_max: led as usize,
        matrix: Some(Matrix { height, width, map }),
    }
}

fn demo_device(index: u32, kind: &str, name: &str, vendor: &str, zones: Vec<Zone>) -> Device {
    let location = format!("DEMO:{index}");
    let mut d = Device {
        index,
        id: Device::make_id(name, &location, ""),
        name: name.into(),
        vendor: vendor.into(),
        description: "Демо-устройство".into(),
        version: "1.0".into(),
        serial: String::new(),
        location,
        kind: kind.into(),
        modes: vec![Mode { name: "Direct".into(), value: 0, flags: 1 << 5, color_mode: 1, ..Default::default() }],
        active_mode: 0,
        zones,
        led_count: 0,
        positions: vec![],
    };
    d.finalize();
    d
}

impl Backend for DemoBackend {
    fn devices(&mut self) -> Res<Vec<Device>> {
        Ok(vec![
            demo_device(0, "motherboard", "ROG STRIX X670E-E", "ASUS", vec![
                linear("Aura Mainboard", 6),
                linear("Addressable Header 1", 24),
            ]),
            demo_device(1, "gpu", "GeForce RTX 4080 SUPER", "NVIDIA", vec![linear("Logo", 1), linear("Light Bar", 18)]),
            demo_device(2, "dram", "Vengeance RGB DDR5", "Corsair", vec![
                linear("DIMM 1", 10),
                linear("DIMM 2", 10),
            ]),
            demo_device(3, "cooler", "UNI FAN SL-INF 120", "Lian Li", vec![
                linear("Fan 1", 16),
                linear("Fan 2", 16),
                linear("Fan 3", 16),
            ]),
            demo_device(4, "keyboard", "K8 Pro", "Keychron", vec![keyboard_zone()]),
            demo_device(5, "mouse", "G502 X PLUS", "Logitech", vec![linear("Logo", 1), linear("Strip", 8)]),
            demo_device(6, "ledstrip", "Desk Strip", "Generic", vec![linear("Strip", 60)]),
        ])
    }

    fn prepare(&mut self, _dev: &Device) -> Res<()> {
        Ok(())
    }

    fn update_leds(&mut self, _index: u32, _colors: &[Rgb]) -> Res<()> {
        Ok(())
    }

    fn poll(&mut self) -> Res<bool> {
        Ok(false)
    }

    fn resize_zone(&mut self, _index: u32, _zone_idx: u32, _size: u32) -> Res<()> {
        Err("В демо-режиме размер зон не меняется".into())
    }

    fn apply_boot(&mut self, _dev: &Device, _color: Rgb, _save: bool) -> BootOutcome {
        BootOutcome::Windows { mode: "Demo".into() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(name: &str, flags: u32, cm: u32) -> Mode {
        Mode { name: name.into(), flags, color_mode: cm, colors_min: 1, colors_max: 1, brightness_max: 255, ..Default::default() }
    }

    #[test]
    fn boot_mode_prefers_static() {
        let mut d = DemoBackend.devices().unwrap().remove(0);
        d.modes = vec![mode("Direct", 0, 1), mode("Breathing", 0, 2), mode("STATIC", 0, 2)];
        assert_eq!(boot_mode(&d), Some(2));
        d.modes.remove(2);
        assert_eq!(boot_mode(&d), Some(0));
        d.modes = vec![mode("Rainbow", 0, 0)];
        assert_eq!(boot_mode(&d), None);
    }

    #[test]
    fn static_mode_fills_colors_and_brightness() {
        let m = static_mode(&mode("Static", mode_flags::HAS_BRIGHTNESS, color_mode::MODE_SPECIFIC), Rgb(1, 2, 3));
        assert_eq!(m.colors, vec![Rgb(1, 2, 3)]);
        assert_eq!(m.brightness, 255);
        let m = static_mode(&mode("Static", 0, color_mode::PER_LED), Rgb(1, 2, 3));
        assert!(m.colors.is_empty());
        assert_eq!(m.brightness, 0);
    }
}
