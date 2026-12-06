//! Ambilight: LED colors taken from the picture at the edges of a monitor.
//!
//! The pure part (strip layout → screen regions → colors) is unit-tested; the
//! screen grab is a small GDI downscale (`StretchBlt` into a tiny bitmap) that
//! runs on its own thread only while some zone actually uses the effect.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::model::Rgb;

/// Width/height of the downscaled screen image.
pub const GRAB_W: usize = 96;
pub const GRAB_H: usize = 54;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Corner {
    BottomLeft,
    TopLeft,
    TopRight,
    BottomRight,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AmbilightCfg {
    /// Index in `monitors()` (0 = primary).
    pub monitor: u32,
    /// Corner (looking at the screen) where the first LED of the strip is.
    pub start: Corner,
    /// Direction the strip runs from `start`, as seen from the front.
    pub clockwise: bool,
    /// LEDs on each side. All zero = automatic: left/top/right split.
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
    pub left: u32,
    /// LEDs skipped at the beginning of the strip (lead-in cable, corner gap).
    pub skip: u32,
    /// How deep into the picture each LED looks, `0.02..=0.5` of the screen.
    pub depth: f32,
    /// Temporal smoothing `0..=0.95` (higher = calmer, slower).
    pub smoothing: f32,
    /// Saturation boost `0..=2` (1 = as on screen).
    pub saturation: f32,
}

impl Default for AmbilightCfg {
    fn default() -> Self {
        AmbilightCfg {
            monitor: 0,
            start: Corner::BottomLeft,
            clockwise: true,
            top: 0,
            right: 0,
            bottom: 0,
            left: 0,
            skip: 0,
            depth: 0.12,
            smoothing: 0.5,
            saturation: 1.2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

/// Normalized screen rectangle `x0,y0,x1,y1` in `0..=1`.
pub type Region = [f32; 4];

/// LEDs per side; all-zero means "spread `n` over left, top and right" (the
/// usual monitor back-light that leaves the bottom edge free).
fn side_counts(cfg: &AmbilightCfg, n: usize) -> [(Side, usize); 4] {
    let (mut t, mut r, mut b, mut l) = (cfg.top as usize, cfg.right as usize, cfg.bottom as usize, cfg.left as usize);
    if t + r + b + l == 0 {
        let usable = n.saturating_sub(cfg.skip as usize);
        // 16:9 screen: the top is ~1.78x as long as a side.
        let side = ((usable as f32) / (2.0 + 16.0 / 9.0)).round() as usize;
        l = side;
        r = side;
        t = usable.saturating_sub(2 * side);
        b = 0;
    }
    [(Side::Top, t), (Side::Right, r), (Side::Bottom, b), (Side::Left, l)]
}

/// Screen region every LED of an `n`-LED strip looks at (`None` = not on the
/// screen edge, e.g. skipped lead-in LEDs or more LEDs than configured).
pub fn layout(cfg: &AmbilightCfg, n: usize) -> Vec<Option<Region>> {
    let counts = side_counts(cfg, n);
    let count = |s: Side| counts.iter().find(|(x, _)| *x == s).map(|(_, c)| *c).unwrap_or(0);
    // Clockwise loop (seen from the front) starting at the chosen corner;
    // each side is walked clockwise: top L→R, right T→B, bottom R→L, left B→T.
    let cw = [Side::Top, Side::Right, Side::Bottom, Side::Left];
    let first = match cfg.start {
        Corner::TopLeft => 0,
        Corner::TopRight => 1,
        Corner::BottomRight => 2,
        Corner::BottomLeft => 3,
    };
    let d = cfg.depth.clamp(0.02, 0.5);
    let mut ring: Vec<Region> = Vec::new();
    for i in 0..4 {
        let side = cw[(first + i) % 4];
        let k = count(side);
        for j in 0..k {
            let a0 = j as f32 / k as f32;
            let a1 = (j + 1) as f32 / k as f32;
            ring.push(match side {
                Side::Top => [a0, 0.0, a1, d],
                Side::Right => [1.0 - d, a0, 1.0, a1],
                Side::Bottom => [1.0 - a1, 1.0 - d, 1.0 - a0, 1.0],
                Side::Left => [0.0, 1.0 - a1, d, 1.0 - a0],
            });
        }
    }
    // The counter-clockwise loop from a corner is the clockwise loop from the
    // same corner walked backwards.
    if !cfg.clockwise {
        ring.reverse();
    }
    let skip = (cfg.skip as usize).min(n);
    let mut out: Vec<Option<Region>> = vec![None; skip];
    out.extend(ring.into_iter().map(Some));
    out.resize(n, None);
    out
}

/// A downscaled screen image, RGB, row-major.
#[derive(Clone)]
pub struct Screen {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[u8; 3]>,
}

impl Screen {
    /// Average color of a normalized region.
    pub fn average(&self, r: &Region) -> [f32; 3] {
        let x0 = ((r[0] * self.w as f32).floor() as usize).min(self.w.saturating_sub(1));
        let y0 = ((r[1] * self.h as f32).floor() as usize).min(self.h.saturating_sub(1));
        let x1 = ((r[2] * self.w as f32).ceil() as usize).clamp(x0 + 1, self.w);
        let y1 = ((r[3] * self.h as f32).ceil() as usize).clamp(y0 + 1, self.h);
        let mut acc = [0f32; 3];
        let mut n = 0f32;
        for y in y0..y1 {
            for x in x0..x1 {
                let p = self.px[y * self.w + x];
                acc[0] += p[0] as f32;
                acc[1] += p[1] as f32;
                acc[2] += p[2] as f32;
                n += 1.0;
            }
        }
        if n == 0.0 {
            return [0.0; 3];
        }
        [acc[0] / n, acc[1] / n, acc[2] / n]
    }
}

fn saturate(c: [f32; 3], k: f32) -> [f32; 3] {
    let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    [l + (c[0] - l) * k, l + (c[1] - l) * k, l + (c[2] - l) * k]
}

/// Renders one zone. `prev` keeps the smoothed colors between frames.
pub fn render(cfg: &AmbilightCfg, screen: Option<&Screen>, brightness: f32, prev: &mut Vec<[f32; 3]>, out: &mut [Rgb]) {
    let n = out.len();
    if prev.len() != n {
        *prev = vec![[0.0; 3]; n];
    }
    let Some(screen) = screen else {
        // No picture (other OS, capture failed): fade out instead of freezing.
        for (i, px) in out.iter_mut().enumerate() {
            let p = &mut prev[i];
            for c in p.iter_mut() {
                *c *= 0.85;
            }
            *px = Rgb(p[0] as u8, p[1] as u8, p[2] as u8);
        }
        return;
    };
    let regions = layout(cfg, n);
    let keep = cfg.smoothing.clamp(0.0, 0.95);
    let sat = cfg.saturation.clamp(0.0, 2.0);
    let b = brightness.clamp(0.0, 1.0);
    for (i, px) in out.iter_mut().enumerate() {
        let target = match &regions[i] {
            Some(r) => saturate(screen.average(r), sat),
            None => [0.0; 3],
        };
        let p = &mut prev[i];
        for k in 0..3 {
            p[k] = p[k] * keep + target[k].clamp(0.0, 255.0) * (1.0 - keep);
        }
        *px = Rgb((p[0] * b).round() as u8, (p[1] * b).round() as u8, (p[2] * b).round() as u8);
    }
}

// ---------------------------------------------------------------------------
// Monitors and screen capture
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub index: u32,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub primary: bool,
}

#[cfg(windows)]
mod win {
    #![allow(non_snake_case, clippy::upper_case_acronyms)]
    use super::{MonitorInfo, Screen, GRAB_H, GRAB_W};
    use std::ffi::c_void;

    type HANDLE = *mut c_void;
    type BOOL = i32;

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct RECT {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct MONITORINFOEXW {
        cbSize: u32,
        rcMonitor: RECT,
        rcWork: RECT,
        dwFlags: u32,
        szDevice: [u16; 32],
    }

    #[repr(C)]
    struct BITMAPINFOHEADER {
        biSize: u32,
        biWidth: i32,
        biHeight: i32,
        biPlanes: u16,
        biBitCount: u16,
        biCompression: u32,
        biSizeImage: u32,
        biXPelsPerMeter: i32,
        biYPelsPerMeter: i32,
        biClrUsed: u32,
        biClrImportant: u32,
    }

    #[repr(C)]
    struct BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER,
        bmiColors: [u32; 1],
    }

    type MonitorEnumProc = unsafe extern "system" fn(HANDLE, HANDLE, *mut RECT, isize) -> BOOL;

    #[link(name = "user32")]
    extern "system" {
        fn GetDC(hwnd: HANDLE) -> HANDLE;
        fn ReleaseDC(hwnd: HANDLE, hdc: HANDLE) -> i32;
        fn EnumDisplayMonitors(hdc: HANDLE, clip: *const RECT, cb: MonitorEnumProc, data: isize) -> BOOL;
        fn GetMonitorInfoW(hmon: HANDLE, info: *mut MONITORINFOEXW) -> BOOL;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(hdc: HANDLE) -> HANDLE;
        fn CreateCompatibleBitmap(hdc: HANDLE, w: i32, h: i32) -> HANDLE;
        fn SelectObject(hdc: HANDLE, obj: HANDLE) -> HANDLE;
        fn DeleteObject(obj: HANDLE) -> BOOL;
        fn DeleteDC(hdc: HANDLE) -> BOOL;
        fn SetStretchBltMode(hdc: HANDLE, mode: i32) -> i32;
        fn SetBrushOrgEx(hdc: HANDLE, x: i32, y: i32, old: *mut c_void) -> BOOL;
        fn StretchBlt(dst: HANDLE, x: i32, y: i32, w: i32, h: i32, src: HANDLE, sx: i32, sy: i32, sw: i32, sh: i32, rop: u32) -> BOOL;
        fn GetDIBits(hdc: HANDLE, bmp: HANDLE, start: u32, lines: u32, bits: *mut c_void, bmi: *mut BITMAPINFO, usage: u32) -> i32;
    }

    const HALFTONE: i32 = 4;
    const SRCCOPY: u32 = 0x00CC_0020;
    const MONITORINFOF_PRIMARY: u32 = 1;

    unsafe extern "system" fn collect(hmon: HANDLE, _hdc: HANDLE, _r: *mut RECT, data: isize) -> BOOL {
        let list = &mut *(data as *mut Vec<MonitorInfo>);
        let mut mi: MONITORINFOEXW = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(hmon, &mut mi) != 0 {
            let r = mi.rcMonitor;
            let len = mi.szDevice.iter().position(|&c| c == 0).unwrap_or(32);
            let name = String::from_utf16_lossy(&mi.szDevice[..len]).trim_start_matches("\\\\.\\").to_string();
            list.push(MonitorInfo {
                index: 0,
                name,
                x: r.left,
                y: r.top,
                width: r.right - r.left,
                height: r.bottom - r.top,
                primary: mi.dwFlags & MONITORINFOF_PRIMARY != 0,
            });
        }
        1
    }

    pub fn monitors() -> Vec<MonitorInfo> {
        let mut list: Vec<MonitorInfo> = Vec::new();
        unsafe {
            EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), collect, &mut list as *mut _ as isize);
        }
        // Primary first, then left to right.
        list.sort_by_key(|m| (!m.primary, m.x, m.y));
        for (i, m) in list.iter_mut().enumerate() {
            m.index = i as u32;
        }
        list
    }

    pub fn grab(m: &MonitorInfo) -> Option<Screen> {
        if m.width <= 0 || m.height <= 0 {
            return None;
        }
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            if screen.is_null() {
                return None;
            }
            let mem = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, GRAB_W as i32, GRAB_H as i32);
            let mut result = None;
            if !mem.is_null() && !bmp.is_null() {
                let old = SelectObject(mem, bmp);
                SetStretchBltMode(mem, HALFTONE);
                SetBrushOrgEx(mem, 0, 0, std::ptr::null_mut());
                let ok = StretchBlt(mem, 0, 0, GRAB_W as i32, GRAB_H as i32, screen, m.x, m.y, m.width, m.height, SRCCOPY);
                // GetDIBits wants the bitmap deselected.
                SelectObject(mem, old);
                if ok != 0 {
                    let mut bmi = BITMAPINFO {
                        bmiHeader: BITMAPINFOHEADER {
                            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                            biWidth: GRAB_W as i32,
                            biHeight: -(GRAB_H as i32), // top-down
                            biPlanes: 1,
                            biBitCount: 32,
                            biCompression: 0, // BI_RGB
                            biSizeImage: 0,
                            biXPelsPerMeter: 0,
                            biYPelsPerMeter: 0,
                            biClrUsed: 0,
                            biClrImportant: 0,
                        },
                        bmiColors: [0],
                    };
                    let mut buf = vec![0u8; GRAB_W * GRAB_H * 4];
                    let lines = GetDIBits(mem, bmp, 0, GRAB_H as u32, buf.as_mut_ptr() as *mut c_void, &mut bmi, 0);
                    if lines == GRAB_H as i32 {
                        // BGRA → RGB
                        let px = buf.chunks_exact(4).map(|p| [p[2], p[1], p[0]]).collect();
                        result = Some(Screen { w: GRAB_W, h: GRAB_H, px });
                    }
                }
            }
            if !bmp.is_null() {
                DeleteObject(bmp);
            }
            if !mem.is_null() {
                DeleteDC(mem);
            }
            ReleaseDC(std::ptr::null_mut(), screen);
            result
        }
    }
}

pub fn monitors() -> Vec<MonitorInfo> {
    #[cfg(windows)]
    {
        win::monitors()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Background grabber: captures the monitors that are in use at ~30 fps and
/// sleeps when no zone uses Ambilight.
pub struct Grabber {
    wanted: Mutex<Vec<u32>>,
    frames: Mutex<HashMap<u32, Arc<Screen>>>,
    running: AtomicBool,
}

impl Grabber {
    pub fn new() -> Arc<Grabber> {
        Arc::new(Grabber { wanted: Mutex::new(Vec::new()), frames: Mutex::new(HashMap::new()), running: AtomicBool::new(false) })
    }

    /// Which monitors the engine needs this frame. Starts the thread lazily.
    pub fn want(self: &Arc<Self>, monitors: Vec<u32>) {
        let active = !monitors.is_empty();
        *self.wanted.lock().unwrap_or_else(|e| e.into_inner()) = monitors;
        if active && !self.running.swap(true, Ordering::SeqCst) {
            let me = self.clone();
            let spawned = std::thread::Builder::new().name("unirgb-ambilight".into()).spawn(move || me.run());
            if spawned.is_err() {
                self.running.store(false, Ordering::SeqCst);
            }
        }
    }

    pub fn frame(&self, monitor: u32) -> Option<Arc<Screen>> {
        self.frames.lock().unwrap_or_else(|e| e.into_inner()).get(&monitor).cloned()
    }

    fn run(self: Arc<Self>) {
        let mut monitors = monitors();
        let mut refreshed = Instant::now();
        let mut idle_since: Option<Instant> = None;
        loop {
            let tick = Instant::now();
            let wanted = self.wanted.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if wanted.is_empty() {
                // Stop after a few idle seconds; `want` restarts us.
                let since = *idle_since.get_or_insert_with(Instant::now);
                if since.elapsed() > Duration::from_secs(3) {
                    self.frames.lock().unwrap_or_else(|e| e.into_inner()).clear();
                    self.running.store(false, Ordering::SeqCst);
                    // A `want` racing with this exit restarts the thread itself.
                    if !self.wanted.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
                        && !self.running.swap(true, Ordering::SeqCst)
                    {
                        continue;
                    }
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            idle_since = None;
            if refreshed.elapsed() > Duration::from_secs(5) {
                monitors = self::monitors();
                refreshed = Instant::now();
            }
            for idx in wanted {
                #[cfg(windows)]
                let shot = monitors.iter().find(|m| m.index == idx).or(monitors.first()).and_then(win::grab);
                #[cfg(not(windows))]
                let shot: Option<Screen> = {
                    let _ = &monitors;
                    None
                };
                let mut frames = self.frames.lock().unwrap_or_else(|e| e.into_inner());
                match shot {
                    Some(s) => {
                        frames.insert(idx, Arc::new(s));
                    }
                    None => {
                        frames.remove(&idx);
                    }
                }
            }
            if let Some(rest) = Duration::from_millis(33).checked_sub(tick.elapsed()) {
                std::thread::sleep(rest);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(start: Corner, clockwise: bool, t: u32, r: u32, b: u32, l: u32) -> AmbilightCfg {
        AmbilightCfg { start, clockwise, top: t, right: r, bottom: b, left: l, depth: 0.1, ..Default::default() }
    }

    fn center(r: &Region) -> (f32, f32) {
        ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0)
    }

    #[test]
    fn clockwise_from_bottom_left_goes_up_left_side_first() {
        let l = layout(&cfg(Corner::BottomLeft, true, 4, 2, 0, 2), 8);
        let c: Vec<_> = l.iter().map(|r| center(r.as_ref().unwrap())).collect();
        // left side bottom→top
        assert!(c[0].0 < 0.1 && c[0].1 > c[1].1);
        // then the top, left→right
        assert!(c[2].1 < 0.1 && c[2].0 < c[3].0 && c[3].0 < c[5].0);
        // then the right side, top→bottom
        assert!(c[6].0 > 0.9 && c[6].1 < c[7].1);
    }

    #[test]
    fn counter_clockwise_from_bottom_right_mirrors() {
        let l = layout(&cfg(Corner::BottomRight, false, 4, 2, 0, 2), 8);
        let c: Vec<_> = l.iter().map(|r| center(r.as_ref().unwrap())).collect();
        // right side bottom→top
        assert!(c[0].0 > 0.9 && c[0].1 > c[1].1, "{c:?}");
        // top right→left
        assert!(c[2].1 < 0.1 && c[2].0 > c[3].0 && c[4].0 > c[5].0, "{c:?}");
        // left top→bottom
        assert!(c[6].0 < 0.1 && c[6].1 < c[7].1, "{c:?}");
    }

    #[test]
    fn auto_split_skip_and_overflow() {
        let mut a = AmbilightCfg { skip: 2, ..Default::default() };
        a.depth = 0.1;
        let l = layout(&a, 77);
        assert_eq!(l.len(), 77);
        assert!(l[0].is_none() && l[1].is_none());
        assert_eq!(l.iter().filter(|r| r.is_some()).count(), 75);
        let l = layout(&cfg(Corner::TopLeft, true, 3, 0, 0, 0), 5);
        assert!(l[3].is_none() && l[4].is_none());
    }

    #[test]
    fn render_samples_edges() {
        // Left half red, right half blue.
        let (w, h) = (8, 4);
        let px = (0..w * h).map(|i| if i % w < w / 2 { [255, 0, 0] } else { [0, 0, 255] }).collect();
        let s = Screen { w, h, px };
        let mut a = cfg(Corner::BottomLeft, true, 0, 1, 0, 1);
        a.smoothing = 0.0;
        a.saturation = 1.0;
        let mut prev = Vec::new();
        let mut out = vec![Rgb::BLACK; 2];
        render(&a, Some(&s), 1.0, &mut prev, &mut out);
        assert_eq!(out, vec![Rgb(255, 0, 0), Rgb(0, 0, 255)]);
        // Without a picture the strip fades instead of freezing.
        render(&a, None, 1.0, &mut prev, &mut out);
        assert!(out[0].0 < 255 && out[0].0 > 0);
    }
}
