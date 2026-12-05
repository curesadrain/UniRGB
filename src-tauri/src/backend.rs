//! Lighting backends: real hardware via OpenRGB, or a built-in demo rig.

use crate::model::{Device, Matrix, Mode, Rgb, Zone, ZoneKind};
use crate::openrgb::{OpenRgbClient, Res};

pub trait Backend: Send {
    fn devices(&mut self) -> Res<Vec<Device>>;
    /// Prepares a device for per-LED software control.
    fn prepare(&mut self, dev: &Device) -> Res<()>;
    fn update_leds(&mut self, dev: &Device, colors: &[Rgb]) -> Res<()>;
    /// Processes background notifications. Returns `true` if the device list changed.
    fn poll(&mut self) -> Res<bool>;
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

    fn update_leds(&mut self, dev: &Device, colors: &[Rgb]) -> Res<()> {
        self.client.update_leds(dev.index, colors)
    }

    fn poll(&mut self) -> Res<bool> {
        self.client.poll()?;
        let changed = self.client.list_dirty;
        self.client.list_dirty = false;
        Ok(changed)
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
        modes: vec![Mode { name: "Direct".into(), value: 0, flags: 1 << 5 }],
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

    fn update_leds(&mut self, _dev: &Device, _colors: &[Rgb]) -> Res<()> {
        Ok(())
    }

    fn poll(&mut self) -> Res<bool> {
        Ok(false)
    }
}
