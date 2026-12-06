//! Minimal client for the OpenRGB SDK network protocol.
//!
//! Spec: https://gitlab.com/OpenRGBDevelopers/OpenRGB-Wiki/-/blob/stable/Developer-Documentation/OpenRGB-SDK-Documentation.md
//!
//! We negotiate protocol version `<= 3`, whose controller-data layout is
//! stable and supported by OpenRGB 0.6+.

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use crate::model::{device_kind_name, Device, Matrix, Mode, Rgb, Zone, ZoneKind};

pub type Res<T> = Result<T, String>;

const MAGIC: &[u8; 4] = b"ORGB";
const HEADER_LEN: usize = 16;
/// Highest protocol version this client understands.
pub const CLIENT_PROTOCOL: u32 = 3;

pub mod pkt {
    pub const REQUEST_CONTROLLER_COUNT: u32 = 0;
    pub const REQUEST_CONTROLLER_DATA: u32 = 1;
    pub const ACK: u32 = 10;
    pub const REQUEST_PROTOCOL_VERSION: u32 = 40;
    pub const SET_CLIENT_NAME: u32 = 50;
    pub const SET_CLIENT_FLAGS: u32 = 52;
    pub const SET_SERVER_FLAGS: u32 = 53;
    pub const DEVICE_LIST_UPDATED: u32 = 100;
    pub const PROFILE_SAVE: u32 = 151;
    pub const SETTINGS_MODIFY: u32 = 252;
    pub const SETTINGS_SAVE: u32 = 254;
    pub const RESIZE_ZONE: u32 = 1000;
    pub const UPDATE_LEDS: u32 = 1050;
    pub const SET_CUSTOM_MODE: u32 = 1100;
    pub const UPDATE_MODE: u32 = 1101;
    pub const SAVE_MODE: u32 = 1102;
}

/// Client flags of protocol 6 (OpenRGB 1.0+).
mod client_flags {
    pub const PROFILE_MANAGER: u32 = 1 << 2;
    pub const SETTINGS_MANAGER: u32 = 1 << 4;
    pub const REQUEST_LOCAL_CLIENT: u32 = 1 << 16;
}
const SERVER_FLAG_LOCAL_CLIENT: u32 = 1 << 16;
/// Protocol that introduced ACKs, profiles and settings over the SDK.
pub const MANAGEMENT_PROTOCOL: u32 = 6;

fn io_err(e: std::io::Error) -> String {
    e.to_string()
}

// ---------------------------------------------------------------------------
// Packet parsing
// ---------------------------------------------------------------------------

pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn take(&mut self, n: usize) -> Res<&'a [u8]> {
        if self.pos + n > self.buf.len() {
            return Err(format!(
                "malformed packet: need {n} bytes at offset {}, have {}",
                self.pos,
                self.buf.len() - self.pos
            ));
        }
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    pub fn u16(&mut self) -> Res<u16> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn u32(&mut self) -> Res<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn i32(&mut self) -> Res<i32> {
        Ok(self.u32()? as i32)
    }

    pub fn skip(&mut self, n: usize) -> Res<()> {
        self.take(n).map(|_| ())
    }

    /// Length-prefixed (u16, includes the trailing NUL) string.
    pub fn string(&mut self) -> Res<String> {
        let len = self.u16()? as usize;
        let raw = self.take(len)?;
        let raw = raw.split(|&c| c == 0).next().unwrap_or(&[]);
        Ok(String::from_utf8_lossy(raw).into_owned())
    }
}

pub fn parse_controller(index: u32, data: &[u8], proto: u32) -> Res<Device> {
    let mut r = Reader::new(data);
    let _size = r.u32()?;
    let raw_type = r.i32()?;
    let name = r.string()?;
    let vendor = if proto >= 1 { r.string()? } else { String::new() };
    let description = r.string()?;
    let version = r.string()?;
    let serial = r.string()?;
    let location = r.string()?;

    let num_modes = r.u16()?;
    let active_mode = r.i32()?;
    let mut modes = Vec::with_capacity(num_modes as usize);
    for _ in 0..num_modes {
        let mut m = Mode { name: r.string()?, value: r.i32()?, flags: r.u32()?, ..Default::default() };
        m.speed_min = r.u32()?;
        m.speed_max = r.u32()?;
        if proto >= 3 {
            m.brightness_min = r.u32()?;
            m.brightness_max = r.u32()?;
        }
        m.colors_min = r.u32()?;
        m.colors_max = r.u32()?;
        m.speed = r.u32()?;
        if proto >= 3 {
            m.brightness = r.u32()?;
        }
        m.direction = r.u32()?;
        m.color_mode = r.u32()?;
        let ncolors = r.u16()? as usize;
        for _ in 0..ncolors {
            let c = r.take(4)?;
            m.colors.push(Rgb(c[0], c[1], c[2]));
        }
        modes.push(m);
    }

    let num_zones = r.u16()?;
    let mut zones = Vec::with_capacity(num_zones as usize);
    for _ in 0..num_zones {
        let name = r.string()?;
        let kind = ZoneKind::from_raw(r.i32()?);
        let leds_min = r.u32()? as usize;
        let leds_max = r.u32()? as usize;
        let leds_count = r.u32()? as usize;
        let matrix_len = r.u16()? as usize;
        let mut matrix = None;
        if matrix_len > 0 {
            let block = r.take(matrix_len)?;
            let mut m = Reader::new(block);
            let height = m.u32()?;
            let width = m.u32()?;
            let cells = (height as usize).saturating_mul(width as usize);
            let mut map = Vec::with_capacity(cells.min(4096));
            for _ in 0..cells {
                map.push(m.u32()?);
            }
            matrix = Some(Matrix { height, width, map });
        }
        zones.push(Zone { name, kind, start: 0, leds_count, leds_min, leds_max, matrix });
    }

    let num_leds = r.u16()? as usize;
    for _ in 0..num_leds {
        let _led_name = r.string()?;
        let _led_value = r.u32()?;
    }
    // Remaining: colors (u16 + n*4). Not needed — we drive colors ourselves.

    let mut dev = Device {
        index,
        id: Device::make_id(&name, &location, &serial),
        name,
        vendor,
        description,
        version,
        serial,
        location,
        kind: device_kind_name(raw_type).to_string(),
        modes,
        active_mode,
        zones,
        led_count: num_leds,
        positions: Vec::new(),
    };
    dev.finalize();
    Ok(dev)
}

// ---------------------------------------------------------------------------
// Packet building
// ---------------------------------------------------------------------------

pub fn build_packet(dev: u32, id: u32, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER_LEN + data.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&dev.to_le_bytes());
    out.extend_from_slice(&id.to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    out
}

pub fn build_update_leds(colors: &[Rgb]) -> Vec<u8> {
    let n = colors.len().min(u16::MAX as usize);
    let size = 4 + 2 + 4 * n;
    let mut d = Vec::with_capacity(size);
    d.extend_from_slice(&(size as u32).to_le_bytes());
    d.extend_from_slice(&(n as u16).to_le_bytes());
    for c in &colors[..n] {
        d.extend_from_slice(&[c.0, c.1, c.2, 0]);
    }
    d
}

fn put_string(d: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    d.extend_from_slice(&((bytes.len() + 1) as u16).to_le_bytes());
    d.extend_from_slice(bytes);
    d.push(0);
}

/// Payload of `UpdateMode` / `SaveMode`: size, mode index, mode description.
pub fn build_mode_payload(mode_idx: u32, m: &Mode, proto: u32) -> Vec<u8> {
    let mut d = Vec::with_capacity(96 + m.colors.len() * 4);
    d.extend_from_slice(&0u32.to_le_bytes()); // size, patched below
    d.extend_from_slice(&(mode_idx as i32).to_le_bytes());
    put_string(&mut d, &m.name);
    d.extend_from_slice(&m.value.to_le_bytes());
    d.extend_from_slice(&m.flags.to_le_bytes());
    d.extend_from_slice(&m.speed_min.to_le_bytes());
    d.extend_from_slice(&m.speed_max.to_le_bytes());
    if proto >= 3 {
        d.extend_from_slice(&m.brightness_min.to_le_bytes());
        d.extend_from_slice(&m.brightness_max.to_le_bytes());
    }
    d.extend_from_slice(&m.colors_min.to_le_bytes());
    d.extend_from_slice(&m.colors_max.to_le_bytes());
    d.extend_from_slice(&m.speed.to_le_bytes());
    if proto >= 3 {
        d.extend_from_slice(&m.brightness.to_le_bytes());
    }
    d.extend_from_slice(&m.direction.to_le_bytes());
    d.extend_from_slice(&m.color_mode.to_le_bytes());
    let n = m.colors.len().min(u16::MAX as usize);
    d.extend_from_slice(&(n as u16).to_le_bytes());
    for c in &m.colors[..n] {
        d.extend_from_slice(&[c.0, c.1, c.2, 0]);
    }
    let size = d.len() as u32;
    d[0..4].copy_from_slice(&size.to_le_bytes());
    d
}

pub fn build_resize_zone(zone_idx: u32, new_size: u32) -> Vec<u8> {
    let mut d = Vec::with_capacity(8);
    d.extend_from_slice(&(zone_idx as i32).to_le_bytes());
    d.extend_from_slice(&(new_size as i32).to_le_bytes());
    d
}

/// Settings that make the OpenRGB service load `profile` when it starts
/// (before anyone logs in) and right before it stops (shutdown/reboot).
pub fn boot_profile_settings(profile: &str, enabled: bool) -> String {
    let entry = serde_json::json!({ "enabled": enabled, "name": profile });
    serde_json::json!({
        "ProfileManager": {
            "service_startup_profile": entry,
            "service_shutdown_profile": entry,
        }
    })
    .to_string()
}

// ---------------------------------------------------------------------------
// Client
// ---------------------------------------------------------------------------

pub struct OpenRgbClient {
    stream: TcpStream,
    pub protocol: u32,
    pub server_protocol: u32,
    /// Set when the server notified us that its device list changed.
    pub list_dirty: bool,
}

impl OpenRgbClient {
    pub fn connect(host: &str, port: u16, client_name: &str) -> Res<Self> {
        Self::connect_with(host, port, client_name, CLIENT_PROTOCOL)
    }

    pub fn connect_with(host: &str, port: u16, client_name: &str, want_protocol: u32) -> Res<Self> {
        let addr = (host, port)
            .to_socket_addrs()
            .map_err(io_err)?
            .next()
            .ok_or_else(|| format!("не удалось разрешить адрес {host}"))?;
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(io_err)?;
        stream.set_nodelay(true).ok();
        stream.set_write_timeout(Some(Duration::from_secs(3))).map_err(io_err)?;
        let mut c = Self { stream, protocol: 0, server_protocol: 0, list_dirty: false };

        // Old servers (protocol 0) silently ignore this request, hence the short timeout.
        c.stream.set_read_timeout(Some(Duration::from_millis(1500))).map_err(io_err)?;
        c.send(0, pkt::REQUEST_PROTOCOL_VERSION, &want_protocol.to_le_bytes())?;
        c.server_protocol = match c.recv_expect(pkt::REQUEST_PROTOCOL_VERSION) {
            Ok(d) if d.len() >= 4 => u32::from_le_bytes([d[0], d[1], d[2], d[3]]),
            _ => 0,
        };
        c.protocol = c.server_protocol.min(want_protocol);
        c.stream.set_read_timeout(Some(Duration::from_secs(5))).map_err(io_err)?;

        let mut name = client_name.as_bytes().to_vec();
        name.push(0);
        c.send(0, pkt::SET_CLIENT_NAME, &name)?;
        Ok(c)
    }

    fn send(&mut self, dev: u32, id: u32, data: &[u8]) -> Res<()> {
        self.stream.write_all(&build_packet(dev, id, data)).map_err(io_err)
    }

    fn recv(&mut self) -> Res<(u32, u32, Vec<u8>)> {
        let mut h = [0u8; HEADER_LEN];
        self.stream.read_exact(&mut h).map_err(io_err)?;
        if &h[0..4] != MAGIC {
            return Err("неверный заголовок пакета OpenRGB".into());
        }
        let dev = u32::from_le_bytes([h[4], h[5], h[6], h[7]]);
        let id = u32::from_le_bytes([h[8], h[9], h[10], h[11]]);
        let size = u32::from_le_bytes([h[12], h[13], h[14], h[15]]) as usize;
        if size > 64 * 1024 * 1024 {
            return Err("слишком большой пакет OpenRGB".into());
        }
        let mut data = vec![0u8; size];
        self.stream.read_exact(&mut data).map_err(io_err)?;
        Ok((dev, id, data))
    }

    fn recv_expect(&mut self, want: u32) -> Res<Vec<u8>> {
        loop {
            let (_dev, id, data) = self.recv()?;
            if id == pkt::DEVICE_LIST_UPDATED {
                self.list_dirty = true;
                continue;
            }
            if id == want {
                return Ok(data);
            }
        }
    }

    pub fn controller_count(&mut self) -> Res<u32> {
        self.send(0, pkt::REQUEST_CONTROLLER_COUNT, &[])?;
        let d = self.recv_expect(pkt::REQUEST_CONTROLLER_COUNT)?;
        Reader::new(&d).u32()
    }

    pub fn controller(&mut self, index: u32) -> Res<Device> {
        let payload = if self.protocol >= 1 { self.protocol.to_le_bytes().to_vec() } else { vec![] };
        self.send(index, pkt::REQUEST_CONTROLLER_DATA, &payload)?;
        let d = self.recv_expect(pkt::REQUEST_CONTROLLER_DATA)?;
        parse_controller(index, &d, self.protocol)
    }

    pub fn devices(&mut self) -> Res<Vec<Device>> {
        self.list_dirty = false;
        let n = self.controller_count()?;
        let mut out = Vec::with_capacity(n as usize);
        for i in 0..n {
            out.push(self.controller(i)?);
        }
        Ok(out)
    }

    /// Switches the controller into its "Direct"/custom mode so per-LED updates work.
    pub fn set_custom_mode(&mut self, index: u32) -> Res<()> {
        self.send(index, pkt::SET_CUSTOM_MODE, &[])
    }

    pub fn update_leds(&mut self, index: u32, colors: &[Rgb]) -> Res<()> {
        self.send(index, pkt::UPDATE_LEDS, &build_update_leds(colors))
    }

    /// Activates a hardware mode with the given parameters.
    pub fn update_mode(&mut self, index: u32, mode_idx: u32, m: &Mode) -> Res<()> {
        self.send(index, pkt::UPDATE_MODE, &build_mode_payload(mode_idx, m, self.protocol))
    }

    /// Like `update_mode`, then asks the controller to store it in its own
    /// memory (only meaningful for modes flagged `MANUAL_SAVE`).
    pub fn save_mode(&mut self, index: u32, mode_idx: u32, m: &Mode) -> Res<()> {
        self.send(index, pkt::SAVE_MODE, &build_mode_payload(mode_idx, m, self.protocol))
    }

    /// Tells OpenRGB how many LEDs are attached to a resizable zone. OpenRGB
    /// stores it in its own configuration.
    pub fn resize_zone(&mut self, index: u32, zone_idx: u32, size: u32) -> Res<()> {
        self.send(index, pkt::RESIZE_ZONE, &build_resize_zone(zone_idx, size))
    }

    // --- protocol 6 management (profiles/settings) --------------------------

    /// Waits for the ACK of `pkt_id` (protocol 6) and checks its status.
    fn ack(&mut self, pkt_id: u32) -> Res<()> {
        loop {
            let d = self.recv_expect(pkt::ACK)?;
            if d.len() >= 8 {
                let acked = u32::from_le_bytes([d[0], d[1], d[2], d[3]]);
                let status = u32::from_le_bytes([d[4], d[5], d[6], d[7]]);
                if acked == pkt_id {
                    return match status {
                        0 => Ok(()),
                        2 => Err("OpenRGB: команда не поддерживается".into()),
                        3 => Err("OpenRGB: нет прав (нужно локальное подключение)".into()),
                        s => Err(format!("OpenRGB: ошибка {s}")),
                    };
                }
            }
        }
    }

    /// Asks to be treated as the local client, which OpenRGB requires for
    /// profile and settings management.
    pub fn become_local_client(&mut self) -> Res<()> {
        if self.protocol < MANAGEMENT_PROTOCOL {
            return Err(format!(
                "OpenRGB слишком старый (протокол {}), нужен 1.0 или новее",
                self.server_protocol
            ));
        }
        let flags = client_flags::PROFILE_MANAGER | client_flags::SETTINGS_MANAGER | client_flags::REQUEST_LOCAL_CLIENT;
        self.send(0, pkt::SET_CLIENT_FLAGS, &flags.to_le_bytes())?;
        let d = self.recv_expect(pkt::SET_SERVER_FLAGS)?;
        let server = Reader::new(&d).u32()?;
        if server & SERVER_FLAG_LOCAL_CLIENT == 0 {
            return Err("OpenRGB не разрешил управление профилями (подключение не локальное)".into());
        }
        Ok(())
    }

    pub fn save_profile(&mut self, name: &str) -> Res<()> {
        let mut d = name.as_bytes().to_vec();
        d.push(0);
        self.send(0, pkt::PROFILE_SAVE, &d)?;
        self.ack(pkt::PROFILE_SAVE)
    }

    pub fn modify_settings(&mut self, json: &str) -> Res<()> {
        let mut d = json.as_bytes().to_vec();
        d.push(0);
        self.send(0, pkt::SETTINGS_MODIFY, &d)?;
        self.ack(pkt::SETTINGS_MODIFY)?;
        self.send(0, pkt::SETTINGS_SAVE, &[])?;
        self.ack(pkt::SETTINGS_SAVE)
    }

    /// Drains pending server notifications without blocking.
    pub fn poll(&mut self) -> Res<()> {
        self.stream.set_nonblocking(true).map_err(io_err)?;
        let mut result = Ok(());
        loop {
            let mut h = [0u8; HEADER_LEN];
            match self.stream.peek(&mut h) {
                Ok(0) => {
                    result = Err("OpenRGB закрыл соединение".into());
                    break;
                }
                Ok(n) if n >= HEADER_LEN => {
                    if let Err(e) = self.stream.set_nonblocking(false).map_err(io_err) {
                        result = Err(e);
                        break;
                    }
                    match self.recv() {
                        Ok((_, id, _)) => {
                            if id == pkt::DEVICE_LIST_UPDATED {
                                self.list_dirty = true;
                            }
                        }
                        Err(e) => {
                            result = Err(e);
                            break;
                        }
                    }
                    if let Err(e) = self.stream.set_nonblocking(true).map_err(io_err) {
                        result = Err(e);
                        break;
                    }
                }
                Ok(_) => break, // partial header; try next tick
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) => {
                    result = Err(io_err(e));
                    break;
                }
            }
        }
        let _ = self.stream.set_nonblocking(false);
        result
    }
}

// ---------------------------------------------------------------------------
// Tests: a tiny fake OpenRGB server.
// ---------------------------------------------------------------------------

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::net::TcpListener;

    fn put_str(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(&((s.len() + 1) as u16).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
        out.push(0);
    }

    /// Builds a protocol-3 controller blob: one linear zone of `leds` LEDs and
    /// one 2x2 matrix zone with 3 LEDs.
    pub fn controller_blob(name: &str, leds: u32) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&5i32.to_le_bytes()); // keyboard
        put_str(&mut b, name);
        put_str(&mut b, "Vendor");
        put_str(&mut b, "Desc");
        put_str(&mut b, "1.0");
        put_str(&mut b, "SN1");
        put_str(&mut b, "HID: /dev/x");
        // modes
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&0i32.to_le_bytes());
        put_str(&mut b, "Direct");
        b.extend_from_slice(&0i32.to_le_bytes()); // value
        b.extend_from_slice(&(1u32 << 5).to_le_bytes()); // flags
        for _ in 0..10 {
            b.extend_from_slice(&0u32.to_le_bytes());
        }
        b.extend_from_slice(&1u16.to_le_bytes()); // 1 mode color
        b.extend_from_slice(&[1, 2, 3, 0]);
        // zones
        b.extend_from_slice(&2u16.to_le_bytes());
        put_str(&mut b, "Strip");
        b.extend_from_slice(&1i32.to_le_bytes());
        b.extend_from_slice(&leds.to_le_bytes());
        b.extend_from_slice(&leds.to_le_bytes());
        b.extend_from_slice(&leds.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        put_str(&mut b, "Keys");
        b.extend_from_slice(&2i32.to_le_bytes());
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(&((2 + 4) as u16 * 4).to_le_bytes());
        b.extend_from_slice(&2u32.to_le_bytes());
        b.extend_from_slice(&2u32.to_le_bytes());
        for v in [0u32, 1, u32::MAX, 2] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        // leds
        let total = leds + 3;
        b.extend_from_slice(&(total as u16).to_le_bytes());
        for i in 0..total {
            put_str(&mut b, &format!("LED {i}"));
            b.extend_from_slice(&i.to_le_bytes());
        }
        // colors
        b.extend_from_slice(&(total as u16).to_le_bytes());
        for _ in 0..total {
            b.extend_from_slice(&[0, 0, 0, 0]);
        }
        let mut full = ((b.len() + 4) as u32).to_le_bytes().to_vec();
        full.extend_from_slice(&b);
        full
    }

    #[test]
    fn parse_blob() {
        let blob = controller_blob("Kbd", 4);
        let d = parse_controller(0, &blob, 3).unwrap();
        assert_eq!(d.name, "Kbd");
        assert_eq!(d.vendor, "Vendor");
        assert_eq!(d.kind, "keyboard");
        assert_eq!(d.modes.len(), 1);
        assert_eq!(d.zones.len(), 2);
        assert_eq!(d.zones[1].start, 4);
        assert_eq!(d.led_count, 7);
        assert_eq!(d.zones[1].matrix.as_ref().unwrap().map.len(), 4);
        // matrix LED 2 sits in column 1 → position 1.0
        assert_eq!(d.positions[4 + 2], 1.0);
    }

    #[test]
    fn mode_payload_roundtrip() {
        let m = Mode {
            name: "Static".into(),
            value: 7,
            flags: 0x130,
            speed_min: 1,
            speed_max: 2,
            brightness_min: 0,
            brightness_max: 100,
            colors_min: 1,
            colors_max: 1,
            speed: 1,
            brightness: 100,
            direction: 0,
            color_mode: 2,
            colors: vec![Rgb(10, 20, 30)],
        };
        let d = build_mode_payload(3, &m, 3);
        assert_eq!(u32::from_le_bytes(d[0..4].try_into().unwrap()) as usize, d.len());
        assert_eq!(i32::from_le_bytes(d[4..8].try_into().unwrap()), 3);
        // Parse it back with the same reader the controller parser uses.
        let mut r = Reader::new(&d[8..]);
        assert_eq!(r.string().unwrap(), "Static");
        assert_eq!(r.i32().unwrap(), 7);
        assert_eq!(r.u32().unwrap(), 0x130);
        for want in [1, 2, 0, 100, 1, 1, 1, 100, 0, 2] {
            assert_eq!(r.u32().unwrap(), want);
        }
        assert_eq!(r.u16().unwrap(), 1);
        assert_eq!(r.take(4).unwrap(), &[10, 20, 30, 0]);
        assert!(r.take(1).is_err());
        assert_eq!(build_resize_zone(2, 48), vec![2, 0, 0, 0, 48, 0, 0, 0]);
        let v: serde_json::Value = serde_json::from_str(&boot_profile_settings("UniRGB Boot", true)).unwrap();
        assert_eq!(v["ProfileManager"]["service_startup_profile"]["name"], "UniRGB Boot");
        assert_eq!(v["ProfileManager"]["service_shutdown_profile"]["enabled"], true);
    }

    #[test]
    fn management_handshake() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let ack = |s: &mut TcpStream, id: u32, status: u32| {
                let mut d = id.to_le_bytes().to_vec();
                d.extend_from_slice(&status.to_le_bytes());
                s.write_all(&build_packet(0, pkt::ACK, &d)).unwrap();
            };
            let (_, id, d) = read_pkt(&mut s);
            assert_eq!((id, u32::from_le_bytes(d[..4].try_into().unwrap())), (pkt::REQUEST_PROTOCOL_VERSION, 6));
            s.write_all(&build_packet(0, pkt::REQUEST_PROTOCOL_VERSION, &6u32.to_le_bytes())).unwrap();
            ack(&mut s, pkt::REQUEST_PROTOCOL_VERSION, 0);
            let (_, id, _) = read_pkt(&mut s);
            assert_eq!(id, pkt::SET_CLIENT_NAME);
            let (_, id, d) = read_pkt(&mut s);
            assert_eq!(id, pkt::SET_CLIENT_FLAGS);
            assert_ne!(u32::from_le_bytes(d[..4].try_into().unwrap()) & (1 << 16), 0);
            ack(&mut s, pkt::SET_CLIENT_NAME, 0);
            s.write_all(&build_packet(0, pkt::SET_SERVER_FLAGS, &0x1007fu32.to_le_bytes())).unwrap();
            let (_, id, d) = read_pkt(&mut s);
            assert_eq!((id, d.as_slice()), (pkt::PROFILE_SAVE, &b"Boot\0"[..]));
            ack(&mut s, pkt::PROFILE_SAVE, 0);
            let (_, id, _) = read_pkt(&mut s);
            assert_eq!(id, pkt::SETTINGS_MODIFY);
            ack(&mut s, pkt::SETTINGS_MODIFY, 3);
        });
        let mut c = OpenRgbClient::connect_with("127.0.0.1", port, "t", MANAGEMENT_PROTOCOL).unwrap();
        assert_eq!(c.protocol, 6);
        c.become_local_client().unwrap();
        c.save_profile("Boot").unwrap();
        assert!(c.modify_settings("{}").unwrap_err().contains("нет прав"));
        server.join().unwrap();
    }

    fn read_pkt(s: &mut TcpStream) -> (u32, u32, Vec<u8>) {
        let mut h = [0u8; 16];
        s.read_exact(&mut h).unwrap();
        assert_eq!(&h[0..4], MAGIC);
        let dev = u32::from_le_bytes(h[4..8].try_into().unwrap());
        let id = u32::from_le_bytes(h[8..12].try_into().unwrap());
        let n = u32::from_le_bytes(h[12..16].try_into().unwrap()) as usize;
        let mut d = vec![0; n];
        s.read_exact(&mut d).unwrap();
        (dev, id, d)
    }

    #[test]
    fn client_roundtrip() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            // protocol version
            let (_, id, d) = read_pkt(&mut s);
            assert_eq!(id, pkt::REQUEST_PROTOCOL_VERSION);
            assert_eq!(u32::from_le_bytes(d[..4].try_into().unwrap()), CLIENT_PROTOCOL);
            s.write_all(&build_packet(0, pkt::REQUEST_PROTOCOL_VERSION, &4u32.to_le_bytes())).unwrap();
            let (_, id, d) = read_pkt(&mut s);
            assert_eq!(id, pkt::SET_CLIENT_NAME);
            assert_eq!(d, b"test\0");
            // count — interleave an unsolicited notification first
            let (_, id, _) = read_pkt(&mut s);
            assert_eq!(id, pkt::REQUEST_CONTROLLER_COUNT);
            s.write_all(&build_packet(0, pkt::DEVICE_LIST_UPDATED, &[])).unwrap();
            s.write_all(&build_packet(0, pkt::REQUEST_CONTROLLER_COUNT, &1u32.to_le_bytes())).unwrap();
            let (dev, id, d) = read_pkt(&mut s);
            assert_eq!((dev, id), (0, pkt::REQUEST_CONTROLLER_DATA));
            assert_eq!(u32::from_le_bytes(d[..4].try_into().unwrap()), 3);
            s.write_all(&build_packet(0, pkt::REQUEST_CONTROLLER_DATA, &controller_blob("Fake", 5))).unwrap();
            let (_, id, _) = read_pkt(&mut s);
            assert_eq!(id, pkt::SET_CUSTOM_MODE);
            let (_, id, d) = read_pkt(&mut s);
            assert_eq!(id, pkt::UPDATE_LEDS);
            assert_eq!(u16::from_le_bytes([d[4], d[5]]), 2);
            assert_eq!(&d[6..14], &[255, 0, 0, 0, 0, 255, 0, 0]);
            s.write_all(&build_packet(0, pkt::DEVICE_LIST_UPDATED, &[])).unwrap();
            std::thread::sleep(Duration::from_millis(300));
        });

        let mut c = OpenRgbClient::connect("127.0.0.1", port, "test").unwrap();
        assert_eq!(c.server_protocol, 4);
        assert_eq!(c.protocol, 3);
        let devs = c.devices().unwrap();
        assert!(c.list_dirty);
        c.list_dirty = false;
        assert_eq!(devs.len(), 1);
        assert_eq!(devs[0].name, "Fake");
        assert_eq!(devs[0].led_count, 8);
        c.set_custom_mode(0).unwrap();
        c.update_leds(0, &[Rgb(255, 0, 0), Rgb(0, 255, 0)]).unwrap();
        std::thread::sleep(Duration::from_millis(150));
        c.poll().unwrap();
        assert!(c.list_dirty);
        server.join().unwrap();
    }
}
