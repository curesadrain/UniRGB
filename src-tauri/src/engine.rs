//! The render loop: keeps the backend connected, renders effects for every
//! device and streams frames to hardware and to the UI preview.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};

use crate::backend::{Backend, DemoBackend, OpenRgbBackend};
use crate::effects::{self, Effect};
use crate::model::{Device, Rgb};
use crate::state::{ConnStatus, Core, LightingState};

const RETRY_EVERY: Duration = Duration::from_secs(3);
/// Re-send unchanged frames this often (devices may reset on their own).
const KEEPALIVE: Duration = Duration::from_secs(2);
const SAVE_DEBOUNCE: Duration = Duration::from_millis(800);

#[derive(PartialEq, Clone, Copy)]
enum Kind {
    Demo,
    OpenRgb,
}

struct Active {
    kind: Kind,
    backend: Box<dyn Backend>,
}

/// Renders a full device frame for the current lighting state.
pub fn render_device(
    dev: &Device,
    lighting: &LightingState,
    t: f64,
    global_start: usize,
    global_total: usize,
    out: &mut Vec<Rgb>,
) {
    out.clear();
    out.resize(dev.led_count, Rgb::BLACK);
    if !lighting.power {
        return;
    }
    let default_effect = Effect::default();
    let assignment = lighting.devices.get(&dev.id);
    let dev_total = dev.led_count.max(1) as f32;
    let global_total = global_total.max(1) as f32;

    for zone in &dev.zones {
        let n = zone.leds_count;
        if n == 0 || zone.start >= out.len() {
            continue;
        }
        let end = (zone.start + n).min(out.len());
        let (effect, offset, span) = if lighting.sync {
            (
                &lighting.sync_effect,
                (global_start + zone.start) as f32 / global_total,
                n as f32 / global_total,
            )
        } else if let Some(z) = assignment.and_then(|a| a.zones.get(&zone.name)) {
            (z, 0.0, 1.0)
        } else {
            (
                assignment.map(|a| &a.effect).unwrap_or(&default_effect),
                zone.start as f32 / dev_total,
                n as f32 / dev_total,
            )
        };
        let positions = dev.positions.get(zone.start..end).unwrap_or(&[]);
        effects::render(effect, t, positions, offset, span, &mut out[zone.start..end]);
    }

    let mb = lighting.master_brightness.clamp(0.0, 1.0);
    if mb < 0.999 {
        for c in out.iter_mut() {
            *c = c.scale(mb);
        }
    }
}

fn hex(colors: &[Rgb]) -> String {
    let mut s = String::with_capacity(colors.len() * 6);
    for c in colors {
        let _ = write!(s, "{:02x}{:02x}{:02x}", c.0, c.1, c.2);
    }
    s
}

pub fn spawn(app: AppHandle, core: Arc<Core>) {
    thread::Builder::new()
        .name("unirgb-engine".into())
        .spawn(move || run(app, core))
        .expect("failed to spawn engine thread");
}

fn set_status(app: &AppHandle, core: &Core, status: ConnStatus) {
    let changed = {
        let mut g = core.lock();
        if g.status != status {
            g.status = status.clone();
            true
        } else {
            false
        }
    };
    if changed {
        let _ = app.emit("status", &status);
    }
}

fn publish_devices(app: &AppHandle, core: &Core, devices: Vec<Device>) {
    let _ = app.emit("devices", &devices);
    core.lock().devices = devices;
}

fn run(app: AppHandle, core: Arc<Core>) {
    let started = Instant::now();
    let mut active: Option<Active> = None;
    let mut next_attempt = Instant::now();
    let mut last_sent: HashMap<String, (Vec<Rgb>, Instant)> = HashMap::new();
    let mut frame_no: u64 = 0;
    let mut buf: Vec<Rgb> = Vec::new();

    loop {
        let tick_start = Instant::now();
        let (want_demo, host, port, auto, reconnect, fps) = {
            let mut g = core.lock();
            let r = g.reconnect;
            g.reconnect = false;
            (g.settings.demo, g.settings.host.clone(), g.settings.port, g.settings.auto_connect, r, g.settings.fps)
        };
        let want_kind = if want_demo { Kind::Demo } else { Kind::OpenRgb };

        // --- connection management -------------------------------------------------
        if reconnect || active.as_ref().map(|a| a.kind) != Some(want_kind) {
            if active.is_some() {
                active = None;
                last_sent.clear();
                publish_devices(&app, &core, Vec::new());
                set_status(&app, &core, ConnStatus::Disconnected);
            }
            if reconnect {
                next_attempt = Instant::now();
            }
        }

        if active.is_none() {
            match want_kind {
                Kind::Demo => {
                    let mut b: Box<dyn Backend> = Box::new(DemoBackend);
                    let devs = b.devices().unwrap_or_default();
                    publish_devices(&app, &core, devs);
                    set_status(&app, &core, ConnStatus::Demo);
                    active = Some(Active { kind: Kind::Demo, backend: b });
                }
                Kind::OpenRgb if (auto || reconnect) && Instant::now() >= next_attempt => {
                    set_status(&app, &core, ConnStatus::Connecting);
                    let result = OpenRgbBackend::connect(&host, port).and_then(|mut b| {
                        let devs = b.devices()?;
                        for d in &devs {
                            b.prepare(d)?;
                        }
                        Ok((b, devs))
                    });
                    match result {
                        Ok((b, devs)) => {
                            let protocol = b.protocol();
                            publish_devices(&app, &core, devs);
                            set_status(&app, &core, ConnStatus::Connected { address: format!("{host}:{port}"), protocol });
                            active = Some(Active { kind: Kind::OpenRgb, backend: Box::new(b) });
                        }
                        Err(e) => {
                            set_status(&app, &core, ConnStatus::Error { message: e });
                            next_attempt = Instant::now() + RETRY_EVERY;
                        }
                    }
                }
                _ => {}
            }
        }

        // --- rendering -------------------------------------------------------------
        let mut failure: Option<String> = None;
        if let Some(a) = active.as_mut() {
            match a.backend.poll() {
                Ok(true) => match a.backend.devices() {
                    Ok(devs) => {
                        for d in &devs {
                            let _ = a.backend.prepare(d);
                        }
                        last_sent.clear();
                        publish_devices(&app, &core, devs);
                    }
                    Err(e) => failure = Some(e),
                },
                Ok(false) => {}
                Err(e) => failure = Some(e),
            }

            let ui_visible = core.ui_visible();
            // The demo rig has no hardware: with the window hidden there is
            // nothing to render for at all.
            let skip_render = a.kind == Kind::Demo && !ui_visible;

            if failure.is_none() && !skip_render {
                let t = started.elapsed().as_secs_f64();
                // Preview at half the engine rate, and only while it is visible.
                let emit_preview = ui_visible && frame_no % 2 == 0;
                let mut preview: HashMap<String, String> = HashMap::new();
                let mut frames: Vec<(u32, String, Vec<Rgb>)> = Vec::new();
                {
                    let g = core.lock();
                    let total: usize = g.devices.iter().map(|d| d.led_count).sum();
                    let mut start = 0usize;
                    for dev in &g.devices {
                        render_device(dev, &g.lighting, t, start, total, &mut buf);
                        start += dev.led_count;
                        if emit_preview {
                            preview.insert(dev.id.clone(), hex(&buf));
                        }
                        let stale = match last_sent.get(&dev.id) {
                            Some((prev, at)) => prev != &buf || at.elapsed() > KEEPALIVE,
                            None => true,
                        };
                        if stale {
                            frames.push((dev.index, dev.id.clone(), buf.clone()));
                        }
                    }
                }
                for (index, id, colors) in frames {
                    if let Err(e) = a.backend.update_leds(index, &colors) {
                        failure = Some(e);
                        break;
                    }
                    last_sent.insert(id, (colors, Instant::now()));
                }
                if emit_preview {
                    let _ = app.emit("frame", &preview);
                }
            }
        }
        if let Some(e) = failure {
            active = None;
            last_sent.clear();
            publish_devices(&app, &core, Vec::new());
            set_status(&app, &core, ConnStatus::Error { message: e });
            next_attempt = Instant::now() + RETRY_EVERY;
        }

        // --- debounced persistence -------------------------------------------------
        let to_save = {
            let mut g = core.lock();
            match g.lighting_dirty_since {
                Some(at) if at.elapsed() > SAVE_DEBOUNCE => {
                    g.lighting_dirty_since = None;
                    Some(g.lighting.clone())
                }
                _ => None,
            }
        };
        if let Some(l) = to_save {
            let _ = core.save_lighting(&l);
        }

        frame_no = frame_no.wrapping_add(1);
        let frame = Duration::from_secs_f64(1.0 / fps.clamp(5, 60) as f64);
        if let Some(rest) = frame.checked_sub(tick_start.elapsed()) {
            thread::sleep(rest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::DemoBackend;
    use crate::effects::EffectKind;
    use crate::state::DeviceAssignment;

    #[test]
    fn zone_override_and_power() {
        let devs = DemoBackend.devices().unwrap();
        let dev = &devs[0]; // two zones
        let mut l = LightingState { sync: false, ..Default::default() };
        let mut a = DeviceAssignment {
            effect: Effect { kind: EffectKind::Static, colors: vec![Rgb(1, 2, 3)], ..Default::default() },
            ..Default::default()
        };
        a.zones.insert(
            dev.zones[1].name.clone(),
            Effect { kind: EffectKind::Static, colors: vec![Rgb(9, 9, 9)], ..Default::default() },
        );
        l.devices.insert(dev.id.clone(), a);
        let mut out = Vec::new();
        render_device(dev, &l, 0.0, 0, dev.led_count, &mut out);
        assert_eq!(out.len(), dev.led_count);
        assert_eq!(out[0], Rgb(1, 2, 3));
        assert_eq!(out[dev.zones[1].start], Rgb(9, 9, 9));

        l.power = false;
        render_device(dev, &l, 0.0, 0, dev.led_count, &mut out);
        assert!(out.iter().all(|c| *c == Rgb::BLACK));
    }

    #[test]
    fn hex_encoding() {
        assert_eq!(hex(&[Rgb(255, 0, 16)]), "ff0010");
    }
}
