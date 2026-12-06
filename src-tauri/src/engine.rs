//! The render loop: keeps the backend connected, renders effects for every
//! device and streams frames to hardware and to the UI preview.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};

use crate::ambilight::{self, Grabber, Screen};
use crate::backend::{Backend, BootDeviceReport, DemoBackend, OpenRgbBackend, WithLearned};
use crate::effects::{self, Effect, EffectKind};
use crate::model::{Device, Rgb};
use crate::openrgb::{self, OpenRgbClient};
use crate::state::{BootReport, ConnStatus, Core, EngineJob, LightingState};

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

/// Small zones (AIO pump heads, logos) can have an effect per LED, stored as
/// a zone override named `"<zone>#<led>"`.
pub const PER_LED_MAX: usize = 16;

pub fn led_key(zone: &str, led: usize) -> String {
    format!("{zone}#{led}")
}

/// Per-frame inputs that are not part of the lighting state.
pub struct RenderCtx<'a> {
    /// Latest screen grab per monitor index (Ambilight).
    pub screens: &'a HashMap<u32, Arc<Screen>>,
    /// Smoothed Ambilight colors, keyed by device id + zone start.
    pub ambi: &'a mut HashMap<String, Vec<[f32; 3]>>,
}

fn render_effect(
    effect: &Effect,
    t: f64,
    positions: &[f32],
    offset: f32,
    span: f32,
    out: &mut [Rgb],
    key: String,
    ctx: &mut RenderCtx<'_>,
) {
    if effect.kind == EffectKind::Ambilight {
        let screen = ctx.screens.get(&effect.ambilight.monitor).map(|s| s.as_ref());
        let prev = ctx.ambi.entry(key).or_default();
        ambilight::render(&effect.ambilight, screen, effect.brightness, prev, out);
    } else {
        effects::render(effect, t, positions, offset, span, out);
    }
}

/// Monitors any effect in `lighting` needs grabbed this frame.
pub fn ambilight_monitors(lighting: &LightingState) -> Vec<u32> {
    if !lighting.power {
        return Vec::new();
    }
    let mut out: Vec<u32> = Vec::new();
    let mut add = |e: &Effect| {
        if e.kind == EffectKind::Ambilight && !out.contains(&e.ambilight.monitor) {
            out.push(e.ambilight.monitor);
        }
    };
    if lighting.sync {
        add(&lighting.sync_effect);
    } else {
        for a in lighting.devices.values() {
            add(&a.effect);
            a.zones.values().for_each(&mut add);
        }
    }
    out
}

/// Renders a full device frame for the current lighting state.
pub fn render_device(
    dev: &Device,
    lighting: &LightingState,
    t: f64,
    global_start: usize,
    global_total: usize,
    out: &mut Vec<Rgb>,
    ctx: &mut RenderCtx<'_>,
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
        let key = format!("{}#{}", dev.id, zone.start);
        render_effect(effect, t, positions, offset, span, &mut out[zone.start..end], key, ctx);

        // Per-LED overrides of small zones.
        if !lighting.sync && n <= PER_LED_MAX {
            if let Some(a) = assignment {
                for i in 0..(end - zone.start) {
                    if let Some(e) = a.zones.get(&led_key(&zone.name, i)) {
                        let p = positions.get(i..i + 1).unwrap_or(&[]);
                        let key = format!("{}#{}#{}", dev.id, zone.start, i);
                        let at = zone.start + i;
                        render_effect(e, t, p, 0.0, 1.0, &mut out[at..at + 1], key, ctx);
                    }
                }
            }
        }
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

/// Installs the power-on profile in OpenRGB (protocol 6 management link).
fn install_boot_profile(host: &str, port: u16, enabled: bool, save_profile: bool) -> Result<(), String> {
    let mut c = OpenRgbClient::connect_with(host, port, "UniRGB (boot)", openrgb::MANAGEMENT_PROTOCOL)?;
    c.become_local_client()?;
    if save_profile {
        c.save_profile(crate::state::BOOT_PROFILE)?;
    }
    c.modify_settings(&openrgb::boot_profile_settings(crate::state::BOOT_PROFILE, enabled))
}

fn refresh_devices(app: &AppHandle, core: &Core, a: &mut Active) -> Result<(), String> {
    let devs = a.backend.devices()?;
    for d in &devs {
        let _ = a.backend.prepare(d);
    }
    publish_devices(app, core, devs);
    Ok(())
}

fn set_boot_settings(app: &AppHandle, core: &Core, color: Option<Rgb>, enabled: bool) {
    let settings = {
        let mut g = core.lock();
        if let Some(c) = color {
            g.settings.boot_color = c;
        }
        g.settings.boot_enabled = enabled;
        g.settings.clone()
    };
    let _ = core.save_settings(&settings);
    let _ = app.emit("settings", &settings);
}

/// Runs jobs that need the hardware connection.
fn run_jobs(app: &AppHandle, core: &Core, active: &mut Option<Active>, jobs: Vec<EngineJob>, host: &str, port: u16) {
    for job in jobs {
        let Some(a) = active.as_mut() else {
            let msg = "Нет подключения к OpenRGB".to_string();
            match job {
                EngineJob::Boot { reply, .. } => drop(reply.send(Err(msg))),
                EngineJob::BootDisable { reply } => drop(reply.send(Err(msg))),
                EngineJob::Resize { reply, .. } => drop(reply.send(Err(msg))),
            }
            continue;
        };
        match job {
            EngineJob::Boot { color, save, reply } => {
                let devices = core.lock().devices.clone();
                let mut reports = Vec::with_capacity(devices.len());
                for dev in &devices {
                    let outcome = a.backend.apply_boot(dev, color, save);
                    reports.push(BootDeviceReport { id: dev.id.clone(), name: dev.name.clone(), outcome });
                }
                // Snapshot the static state as the OpenRGB boot profile while
                // the devices still show it.
                let profile = if a.kind == Kind::OpenRgb {
                    install_boot_profile(host, port, true, true)
                } else {
                    Err("демо-режим".to_string())
                };
                for dev in &devices {
                    let _ = a.backend.prepare(dev);
                }
                set_boot_settings(app, core, Some(color), profile.is_ok());
                let _ = reply.send(Ok(BootReport {
                    devices: reports,
                    profile_installed: profile.is_ok(),
                    profile_error: profile.err(),
                }));
            }
            EngineJob::BootDisable { reply } => {
                let r = if a.kind == Kind::OpenRgb {
                    install_boot_profile(host, port, false, false)
                } else {
                    Ok(())
                };
                if r.is_ok() {
                    set_boot_settings(app, core, None, false);
                }
                let _ = reply.send(r);
            }
            EngineJob::Resize { device_id, sizes, reply } => {
                let dev = core.lock().devices.iter().find(|d| d.id == device_id).cloned();
                let r = (|| -> Result<(), String> {
                    let dev = dev.ok_or("Устройство не найдено")?;
                    for (zone, size) in &sizes {
                        let zi = dev.zones.iter().position(|z| &z.name == zone).ok_or(format!("Нет зоны «{zone}»"))?;
                        let z = &dev.zones[zi];
                        if !z.resizable() {
                            return Err(format!("Размер зоны «{zone}» не настраивается"));
                        }
                        let size = (*size as usize).clamp(z.leds_min, z.leds_max) as u32;
                        a.backend.resize_zone(dev.index, zi as u32, size)?;
                        thread::sleep(Duration::from_millis(80));
                    }
                    Ok(())
                })();
                // The LED layout changed: re-read everything.
                let refreshed = refresh_devices(app, core, a);
                let _ = reply.send(r.and(refreshed));
            }
        }
    }
}

fn run(app: AppHandle, core: Arc<Core>) {
    let started = Instant::now();
    let mut active: Option<Active> = None;
    let mut next_attempt = Instant::now();
    let mut last_sent: HashMap<String, (Vec<Rgb>, Instant)> = HashMap::new();
    let mut frame_no: u64 = 0;
    let mut buf: Vec<Rgb> = Vec::new();
    let grabber = Grabber::new();
    let mut ambi: HashMap<String, Vec<[f32; 3]>> = HashMap::new();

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
                    let mut b: Box<dyn Backend> = Box::new(WithLearned::new(Box::new(DemoBackend)));
                    let devs = b.devices().unwrap_or_default();
                    publish_devices(&app, &core, devs);
                    set_status(&app, &core, ConnStatus::Demo);
                    active = Some(Active { kind: Kind::Demo, backend: b });
                }
                Kind::OpenRgb if (auto || reconnect) && Instant::now() >= next_attempt => {
                    set_status(&app, &core, ConnStatus::Connecting);
                    let result = OpenRgbBackend::connect(&host, port).and_then(|b| {
                        let protocol = b.protocol();
                        let mut b = WithLearned::new(Box::new(b));
                        let devs = b.devices()?;
                        for d in &devs {
                            b.prepare(d)?;
                        }
                        Ok((b, devs, protocol))
                    });
                    match result {
                        Ok((b, devs, protocol)) => {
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

        // --- jobs (power-on color, zone sizes) -------------------------------------
        let jobs = std::mem::take(&mut core.lock().jobs);
        if !jobs.is_empty() {
            run_jobs(&app, &core, &mut active, jobs, &host, port);
            last_sent.clear();
            ambi.clear();
        }

        // --- Ambilight screen grabs ---------------------------------------------------
        let wanted = ambilight_monitors(&core.lock().lighting);
        let mut screens: HashMap<u32, Arc<Screen>> = HashMap::new();
        for m in &wanted {
            if let Some(f) = grabber.frame(*m) {
                screens.insert(*m, f);
            }
        }
        grabber.want(wanted);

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
                    let mut ctx = RenderCtx { screens: &screens, ambi: &mut ambi };
                    for dev in &g.devices {
                        render_device(dev, &g.lighting, t, start, total, &mut buf, &mut ctx);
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
        // Per-LED override of LED 2 in zone 0.
        a.zones.insert(
            led_key(&dev.zones[0].name, 2),
            Effect { kind: EffectKind::Static, colors: vec![Rgb(7, 7, 7)], ..Default::default() },
        );
        l.devices.insert(dev.id.clone(), a);
        let screens = HashMap::new();
        let mut ambi = HashMap::new();
        let mut ctx = RenderCtx { screens: &screens, ambi: &mut ambi };
        let mut out = Vec::new();
        render_device(dev, &l, 0.0, 0, dev.led_count, &mut out, &mut ctx);
        assert_eq!(out.len(), dev.led_count);
        assert_eq!(out[0], Rgb(1, 2, 3));
        assert_eq!(out[2], Rgb(7, 7, 7));
        assert_eq!(out[3], Rgb(1, 2, 3));
        assert_eq!(out[dev.zones[1].start], Rgb(9, 9, 9));

        l.power = false;
        render_device(dev, &l, 0.0, 0, dev.led_count, &mut out, &mut ctx);
        assert!(out.iter().all(|c| *c == Rgb::BLACK));
    }

    #[test]
    fn ambilight_monitor_collection() {
        let mut l = LightingState { sync: false, ..Default::default() };
        assert!(ambilight_monitors(&l).is_empty());
        let mut e = Effect { kind: EffectKind::Ambilight, ..Default::default() };
        e.ambilight.monitor = 1;
        let mut a = DeviceAssignment::default();
        a.zones.insert("Strip".into(), e);
        l.devices.insert("x".into(), a);
        assert_eq!(ambilight_monitors(&l), vec![1]);
        l.power = false;
        assert!(ambilight_monitors(&l).is_empty());
    }

    #[test]
    fn hex_encoding() {
        assert_eq!(hex(&[Rgb(255, 0, 16)]), "ff0010");
    }
}
