//! Gamepad reader/decoder for the input tester.
//!
//! Stadia / Switch / DualSense expose a standard HID gamepad interface
//! (usage page 1 / usage 5 or 4). Xbox uses XUSB; on Windows we read it through
//! XInput (dynamically loaded, no import library needed). Every source is
//! normalized to the same `PadState`, so the on-screen Stadia preview has the
//! same button and stick positions in all modes.

use hidapi::{HidApi, HidDevice};
use std::time::Duration;

use crate::i18n::{t, tf};

#[derive(Clone, Debug)]
pub struct PadState {
    pub connected: bool,
    pub kind: &'static str,
    pub lx: f32,
    pub ly: f32,
    pub rx: f32,
    pub ry: f32,
    pub lt: f32,
    pub rt: f32,
    pub a: bool,
    pub b: bool,
    pub x: bool,
    pub y: bool,
    pub lb: bool,
    pub rb: bool,
    pub lt_digital: bool,
    pub rt_digital: bool,
    pub start: bool,
    pub back: bool,
    pub guide: bool,
    pub ls: bool,
    pub rs: bool,
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub capture: bool,
    pub assistant: bool,
    pub share: bool,
    pub raw: String,
}

impl Default for PadState {
    fn default() -> Self {
        Self {
            connected: false,
            kind: "",
            lx: 0.0,
            ly: 0.0,
            rx: 0.0,
            ry: 0.0,
            lt: 0.0,
            rt: 0.0,
            a: false,
            b: false,
            x: false,
            y: false,
            lb: false,
            rb: false,
            lt_digital: false,
            rt_digital: false,
            start: false,
            back: false,
            guide: false,
            ls: false,
            rs: false,
            up: false,
            down: false,
            left: false,
            right: false,
            capture: false,
            assistant: false,
            share: false,
            raw: String::new(),
        }
    }
}

impl PadState {
    pub fn same_inputs(&self, other: &Self) -> bool {
        let axes_equal = [self.lx, self.ly, self.rx, self.ry, self.lt, self.rt]
            .map(f32::to_bits)
            == [other.lx, other.ly, other.rx, other.ry, other.lt, other.rt].map(f32::to_bits);
        let buttons_equal = [
            self.a,
            self.b,
            self.x,
            self.y,
            self.lb,
            self.rb,
            self.lt_digital,
            self.rt_digital,
            self.start,
            self.back,
            self.guide,
            self.ls,
            self.rs,
            self.up,
            self.down,
            self.left,
            self.right,
            self.capture,
            self.assistant,
            self.share,
        ] == [
            other.a,
            other.b,
            other.x,
            other.y,
            other.lb,
            other.rb,
            other.lt_digital,
            other.rt_digital,
            other.start,
            other.back,
            other.guide,
            other.ls,
            other.rs,
            other.up,
            other.down,
            other.left,
            other.right,
            other.capture,
            other.assistant,
            other.share,
        ];
        self.connected == other.connected && self.kind == other.kind && axes_equal && buttons_equal
    }
}

pub struct Gamepad {
    source: Source,
    pub desc: String,
    pub info: DeviceInfo,
}

enum Source {
    Hid(HidDevice),
    #[cfg(windows)]
    XInput(u32),
}

#[cfg(windows)]
mod xinput_ffi {
    use std::ffi::c_void;
    use std::sync::OnceLock;

    #[repr(C)]
    pub struct Gamepad {
        pub buttons: u16,
        pub left_trigger: u8,
        pub right_trigger: u8,
        pub thumb_lx: i16,
        pub thumb_ly: i16,
        pub thumb_rx: i16,
        pub thumb_ry: i16,
    }

    #[repr(C)]
    pub struct State {
        pub packet: u32,
        pub gamepad: Gamepad,
    }

    type GetState = unsafe extern "system" fn(u32, *mut State) -> u32;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryA(name: *const u8) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    }

    fn load() -> Option<GetState> {
        static FN: OnceLock<Option<GetState>> = OnceLock::new();
        *FN.get_or_init(|| unsafe {
            for dll in [
                b"xinput1_4.dll\0".as_slice(),
                b"xinput1_3.dll\0".as_slice(),
                b"xinput9_1_0.dll\0".as_slice(),
            ] {
                let h = LoadLibraryA(dll.as_ptr());
                if h.is_null() {
                    continue;
                }
                let p = GetProcAddress(h, b"XInputGetState\0".as_ptr());
                if !p.is_null() {
                    return Some(std::mem::transmute::<*mut c_void, GetState>(p));
                }
            }
            None
        })
    }

    pub fn get_state(index: u32, state: *mut State) -> u32 {
        match load() {
            Some(f) => unsafe { f(index, state) },
            None => 1167, // ERROR_DEVICE_NOT_CONNECTED
        }
    }
}

#[cfg(windows)]
fn xinput_read(index: u32) -> Option<PadState> {
    let mut st: xinput_ffi::State = unsafe { std::mem::zeroed() };
    let rc = xinput_ffi::get_state(index, &mut st);
    if rc != 0 {
        return None;
    }
    Some(xinput_gamepad_to_pad(index, st.packet, &st.gamepad))
}

#[cfg(windows)]
fn xinput_gamepad_to_pad(index: u32, packet: u32, g: &xinput_ffi::Gamepad) -> PadState {
    let mut s = PadState {
        connected: true,
        kind: "Xbox (XUSB)",
        raw: format!(
            "XInput #{} pkt={} btn={:04X}\nLX={} LY={} RX={} RY={} LT={} RT={}",
            index,
            packet,
            g.buttons,
            g.thumb_lx,
            g.thumb_ly,
            g.thumb_rx,
            g.thumb_ry,
            g.left_trigger,
            g.right_trigger
        ),
        ..Default::default()
    };
    s.up = g.buttons & 0x0001 != 0;
    s.down = g.buttons & 0x0002 != 0;
    s.left = g.buttons & 0x0004 != 0;
    s.right = g.buttons & 0x0008 != 0;
    s.start = g.buttons & 0x0010 != 0;
    s.back = g.buttons & 0x0020 != 0;
    s.ls = g.buttons & 0x0040 != 0;
    s.rs = g.buttons & 0x0080 != 0;
    s.lb = g.buttons & 0x0100 != 0;
    s.rb = g.buttons & 0x0200 != 0;
    s.guide = g.buttons & 0x0400 != 0;
    s.a = g.buttons & 0x1000 != 0;
    s.b = g.buttons & 0x2000 != 0;
    s.x = g.buttons & 0x4000 != 0;
    s.y = g.buttons & 0x8000 != 0;
    s.lx = g.thumb_lx as f32 / 32767.0;
    s.ly = g.thumb_ly as f32 / 32767.0;
    s.rx = g.thumb_rx as f32 / 32767.0;
    s.ry = g.thumb_ry as f32 / 32767.0;
    s.lt = g.left_trigger as f32 / 255.0;
    s.rt = g.right_trigger as f32 / 255.0;
    s.lt_digital = s.lt > 0.2;
    s.rt_digital = s.rt > 0.2;
    s
}

#[cfg(windows)]
pub fn xinput_available() -> bool {
    (0..4).any(|index| xinput_read(index).is_some())
}

#[cfg(not(windows))]
pub fn xinput_available() -> bool {
    false
}

fn known_vendor(vid: u16) -> bool {
    matches!(vid, 0x18D1 | 0x045E | 0x054C | 0x057E)
}

/// A key identifies one enumerated HID path or XInput slot. HID paths can
/// change after re-pairing or reconnecting; XInput slots can be reassigned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceInfo {
    pub key: String,
    pub desc: String,
    pub name: String,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    pub bcd_device: Option<u16>,
    pub transport: Option<&'static str>,
    pub xinput_slot: Option<u32>,
}

/// Pad kind for display: product names stay as-is, only the generic
/// "Unknown" is translated. The stored `kind` remains the English key.
pub fn kind_text(kind: &str) -> String {
    if kind == "Unknown" {
        t("Unknown")
    } else {
        kind.to_owned()
    }
}

/// Device name for display. The stored `name` stays the English key (a
/// product string, "Controller", or "Xbox controller N") so a language
/// switch re-renders it instead of showing the cached translation.
pub fn name_text(info: &DeviceInfo) -> String {
    if let Some(slot) = info.xinput_slot {
        tf("Xbox controller {}", &[&(slot + 1)])
    } else if info.name == "Controller" {
        t("Controller")
    } else {
        info.name.clone()
    }
}

/// Transport name for display.
pub fn transport_text(transport: &str) -> String {
    match transport {
        "USB" => t("USB"),
        "Bluetooth" => t("Bluetooth"),
        "I2C" => t("I2C"),
        "SPI" => t("SPI"),
        other => other.to_owned(),
    }
}

fn hid_info(info: &hidapi::DeviceInfo) -> Option<DeviceInfo> {
    if !known_vendor(info.vendor_id())
        || (info.vendor_id() == 0x18D1 && info.product_id() == 0x4EE7)
        || (info.vendor_id() == 0x045E && matches!(info.product_id(), 0x028E | 0x5D10 | 0x0B13 | 0x0B20))
        || info.usage_page() != 1
        || !matches!(info.usage(), 4 | 5)
    {
        return None;
    }
    let mut key = String::from("hid:");
    for byte in info.path().to_bytes() {
        use std::fmt::Write;
        let _ = write!(key, "{byte:02x}");
    }
    let transport = match info.bus_type() {
        hidapi::BusType::Usb => Some("USB"),
        hidapi::BusType::Bluetooth => Some("Bluetooth"),
        hidapi::BusType::I2c => Some("I2C"),
        hidapi::BusType::Spi => Some("SPI"),
        _ => None,
    };
    Some(DeviceInfo {
        key,
        desc: format!(
            "{:04X}:{:04X} if={} usage={:04X}/{:04X} \"{}\"",
            info.vendor_id(),
            info.product_id(),
            info.interface_number(),
            info.usage_page(),
            info.usage(),
            info.product_string().unwrap_or("?")
        ),
        vid: Some(info.vendor_id()),
        pid: Some(info.product_id()),
        bcd_device: (info.release_number() != 0).then_some(info.release_number()),
        name: info
            .product_string()
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| "Controller".to_owned()),
        transport,
        xinput_slot: None,
    })
}

#[cfg(windows)]
fn xinput_info(slot: u32) -> DeviceInfo {
    DeviceInfo {
        key: format!("xinput:{slot}"),
        desc: format!("XInput #{slot} (XUSB)"),
        vid: None,
        pid: None,
        bcd_device: None,
        name: format!("Xbox controller {}", slot + 1),
        transport: None,
        xinput_slot: Some(slot),
    }
}

/// List matching devices. An empty list can also mean HID enumeration failed.
pub fn list() -> Vec<DeviceInfo> {
    let _guard = crate::HID_ENUM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut result = Vec::new();
    if let Ok(api) = HidApi::new() {
        result.extend(api.device_list().filter_map(hid_info));
    }
    // Preserve the historical Stadia-first preference of open().
    result.sort_by_key(|i| {
        if i.vid == Some(0x18d1) && i.pid == Some(0x9400) {
            0
        } else {
            1
        }
    });
    #[cfg(windows)]
    for slot in 0..4 {
        if xinput_read(slot).is_some() {
            result.push(xinput_info(slot));
        }
    }
    result
}

/// Open exactly the selected key; never silently fall back to another device.
pub fn open_selected(key: &str) -> Option<Gamepad> {
    let _guard = crate::HID_ENUM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    #[cfg(windows)]
    if let Some(slot) = key
        .strip_prefix("xinput:")
        .and_then(|v| v.parse::<u32>().ok())
    {
        if slot < 4 && xinput_read(slot).is_some() {
            let info = xinput_info(slot);
            return Some(Gamepad {
                source: Source::XInput(slot),
                desc: info.desc.clone(),
                info,
            });
        }
        return None;
    }
    let api = HidApi::new().ok()?;
    for dev in api.device_list() {
        if let Some(info) = hid_info(dev) {
            if info.key == key {
                let device = dev.open_device(&api).ok()?;
                return Some(Gamepad {
                    source: Source::Hid(device),
                    desc: info.desc.clone(),
                    info,
                });
            }
        }
    }
    None
}

/// Open the first available pad using the existing preference order.
pub fn open() -> Option<Gamepad> {
    list().into_iter().find_map(|info| open_selected(&info.key))
}

impl Gamepad {
    pub fn read_state(&self) -> Result<Option<PadState>, ()> {
        match &self.source {
            Source::Hid(dev) => {
                let mut buf = [0u8; 64];
                match dev.read_timeout(&mut buf, 50) {
                    Ok(0) => Ok(None),
                    Ok(n) => Ok(decode(&buf[..n])),
                    Err(_) => Err(()),
                }
            }
            #[cfg(windows)]
            Source::XInput(index) => match xinput_read(*index) {
                Some(s) => {
                    // XInputGetState is non-blocking; throttle so the UI event
                    // loop is not flooded at ~1 kHz.
                    std::thread::sleep(std::time::Duration::from_millis(8));
                    Ok(Some(s))
                }
                None => Err(()),
            },
        }
    }
}

pub fn changed_buttons(a: &PadState, b: &PadState) -> Vec<String> {
    let mut v = Vec::new();
    macro_rules! chk {
        ($name:literal, $f:ident) => {
            if a.$f != b.$f {
                v.push(format!(
                    "{} {}",
                    $name,
                    if b.$f { "pressed" } else { "released" }
                ));
            }
        };
    }
    chk!("A", a);
    chk!("B", b);
    chk!("X", x);
    chk!("Y", y);
    chk!("LB", lb);
    chk!("RB", rb);
    chk!("LT", lt_digital);
    chk!("RT", rt_digital);
    chk!("Start", start);
    chk!("Back", back);
    chk!("Guide", guide);
    chk!("LS", ls);
    chk!("RS", rs);
    chk!("Up", up);
    chk!("Down", down);
    chk!("Left", left);
    chk!("Right", right);
    chk!("Capture", capture);
    chk!("Assistant", assistant);
    v
}

pub fn pressed_names(s: &PadState) -> String {
    let mut n = Vec::new();
    macro_rules! add {
        ($cond:expr, $name:literal) => {
            if $cond {
                n.push($name);
            }
        };
    }
    add!(s.a, "A");
    add!(s.b, "B");
    add!(s.x, "X");
    add!(s.y, "Y");
    add!(s.lb, "LB");
    add!(s.rb, "RB");
    add!(s.lt_digital, "LT");
    add!(s.rt_digital, "RT");
    add!(s.start, "Start");
    add!(s.back, "Back");
    add!(s.guide, "Guide");
    add!(s.ls, "LS");
    add!(s.rs, "RS");
    add!(s.up, "Up");
    add!(s.down, "Down");
    add!(s.left, "Left");
    add!(s.right, "Right");
    add!(s.capture, "Capture");
    add!(s.assistant, "Assistant");
    if n.is_empty() {
        t("Pressed: —")
    } else {
        tf("Pressed: {}", &[&n.join(" ")])
    }
}

pub fn values_text(s: &PadState) -> String {
    format!(
        "LX {:+.2}  LY {:+.2}   RX {:+.2}  RY {:+.2}   LT {:.2}  RT {:.2}",
        s.lx, s.ly, s.rx, s.ry, s.lt, s.rt
    )
}

fn hex(buf: &[u8]) -> String {
    let mut s = String::with_capacity(buf.len() * 3);
    for (i, b) in buf.iter().enumerate() {
        if i != 0 {
            s.push(' ');
        }
        s.push_str(&format!("{b:02X}"));
    }
    s
}

fn axis8(v: u8) -> f32 {
    ((v as f32) - 128.0) / 127.0
}

fn axis12(v: u16) -> f32 {
    ((v as f32) - 2048.0) / 2047.0
}

fn hat(bits: u8, s: &mut PadState) {
    match bits & 0x0F {
        0 => s.up = true,
        1 => {
            s.up = true;
            s.right = true;
        }
        2 => s.right = true,
        3 => {
            s.right = true;
            s.down = true;
        }
        4 => s.down = true,
        5 => {
            s.down = true;
            s.left = true;
        }
        6 => s.left = true,
        7 => {
            s.left = true;
            s.up = true;
        }
        _ => {}
    }
}

/// Stadia / Stadia BLE stock report: ID 3 + hat, 2 button bytes, 4 axes, LT, RT.
fn decode_stadia(v: &[u8], s: &mut PadState) -> Option<()> {
    if v.len() < 9 {
        return None;
    }
    s.kind = "Stadia";
    hat(v[0], s);
    // First button byte: C/Capture, padding, Guide, Start, Back, R3.
    s.capture = v[1] & 0x01 != 0;
    s.guide = v[1] & 0x10 != 0;
    s.start = v[1] & 0x20 != 0;
    s.back = v[1] & 0x40 != 0;
    s.rs = v[1] & 0x80 != 0;
    // Face byte (Stadia wire order): L3, RB, LB, Y, X, B, A, padding.
    s.ls = v[2] & 0x01 != 0;
    s.rb = v[2] & 0x02 != 0;
    s.lb = v[2] & 0x04 != 0;
    s.y = v[2] & 0x08 != 0;
    s.x = v[2] & 0x10 != 0;
    s.b = v[2] & 0x20 != 0;
    s.a = v[2] & 0x40 != 0;
    s.lx = axis8(v[3]);
    s.ly = -axis8(v[4]);
    s.rx = axis8(v[5]);
    s.ry = -axis8(v[6]);
    s.lt = v[7] as f32 / 255.0;
    s.rt = v[8] as f32 / 255.0;
    s.lt_digital = s.lt > 0.2;
    s.rt_digital = s.rt > 0.2;
    Some(())
}

/// Switch Pro report: ID 0x30 + seq, 0x81, buttons, packed 12-bit sticks.
fn decode_switch(v: &[u8], s: &mut PadState) -> Option<()> {
    if v.len() < 11 {
        return None;
    }
    s.kind = "Switch";
    let br = v[2];
    let bs = v[3];
    let bl = v[4];
    let lx = v[5] as u16 | (((v[6] & 0x0F) as u16) << 8);
    let ly = ((v[6] >> 4) as u16) | ((v[7] as u16) << 4);
    let rx = v[8] as u16 | (((v[9] & 0x0F) as u16) << 8);
    let ry = ((v[9] >> 4) as u16) | ((v[10] as u16) << 4);
    s.lx = axis12(lx);
    s.ly = -axis12(ly);
    s.rx = axis12(rx);
    s.ry = -axis12(ry);
    // Switch right-byte bits: Y=1, B=2, A=4, X=8. Map by physical position to
    // the same preview as Stadia: X=left, Y=top, B=right, A=bottom.
    s.x = br & 0x01 != 0; // Y (left)
    s.a = br & 0x02 != 0; // B (bottom)
    s.b = br & 0x04 != 0; // A (right)
    s.y = br & 0x08 != 0; // X (top)
    s.rb = br & 0x40 != 0;
    s.lb = bl & 0x40 != 0;
    s.rt_digital = br & 0x80 != 0;
    s.lt_digital = bl & 0x80 != 0;
    s.rt = if s.rt_digital { 1.0 } else { 0.0 };
    s.lt = if s.lt_digital { 1.0 } else { 0.0 };
    s.start = bs & 2 != 0;
    s.back = bs & 1 != 0;
    s.guide = bs & 16 != 0;
    s.capture = bs & 32 != 0;
    s.ls = bs & 8 != 0;
    s.rs = bs & 4 != 0;
    // Switch left-byte D-pad is four separate bits, not a hat value.
    s.down = bl & 0x01 != 0;
    s.up = bl & 0x02 != 0;
    s.right = bl & 0x04 != 0;
    s.left = bl & 0x08 != 0;
    Some(())
}

/// DualSense USB report: ID 1 + axes, LT/RT, sequence, buttons.
fn decode_ds(v: &[u8], s: &mut PadState) -> Option<()> {
    if v.len() < 11 {
        return None;
    }
    s.kind = "DualSense";
    s.lx = axis8(v[0]);
    s.ly = -axis8(v[1]);
    s.rx = axis8(v[2]);
    s.ry = -axis8(v[3]);
    s.lt = v[4] as f32 / 255.0;
    s.rt = v[5] as f32 / 255.0;
    // v[6] is the report sequence number.
    let face = v[7];
    hat(face, s);
    s.x = face & 0x10 != 0;
    s.a = face & 0x20 != 0;
    s.b = face & 0x40 != 0;
    s.y = face & 0x80 != 0;
    let r = v[8];
    s.lb = r & 0x01 != 0;
    s.rb = r & 0x02 != 0;
    s.lt_digital = r & 0x04 != 0 || s.lt > 0.2;
    s.rt_digital = r & 0x08 != 0 || s.rt > 0.2;
    s.back = r & 0x10 != 0;
    s.start = r & 0x20 != 0;
    s.ls = r & 0x40 != 0;
    s.rs = r & 0x80 != 0;
    let q = v[10];
    s.guide = q & 0x01 != 0;
    s.share = q & 0x02 != 0;
    s.capture = q & 0x04 != 0;
    Some(())
}

pub fn decode(buf: &[u8]) -> Option<PadState> {
    let id = *buf.first()?;
    let mut s = PadState {
        connected: true,
        raw: hex(buf),
        ..Default::default()
    };
    match id {
        3 => decode_stadia(&buf[1..], &mut s)?,
        0x30 => decode_switch(&buf[1..], &mut s)?,
        1 => decode_ds(&buf[1..], &mut s)?,
        _ => {
            s.kind = "Unknown";
        }
    }
    Some(s)
}

pub fn reopen_delay() -> Duration {
    Duration::from_millis(300)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stadia_idle_face_and_stick_clicks() {
        let idle = [3u8, 8, 0, 0, 128, 128, 128, 128, 0, 0];
        let s = decode(&idle).expect("stadia decode");
        assert_eq!(s.kind, "Stadia");
        assert!(s.lx.abs() < 0.01 && s.ly.abs() < 0.01);
        assert!(!s.a && !s.b && !s.x && !s.y);
        assert!(!s.ls && !s.rs);
        assert_eq!(pressed_names(&s), "Pressed: —");

        // A is bit 6 of the face byte; R3 is bit 7 of the first button byte.
        let mut a = idle;
        a[3] = 0x40;
        let s = decode(&a).expect("stadia decode");
        assert!(s.a);
        assert_eq!(pressed_names(&s), "Pressed: A");
        let idle_state = decode(&idle).unwrap();
        assert_eq!(
            changed_buttons(&idle_state, &s),
            vec!["A pressed".to_string()]
        );

        let mut r3 = idle;
        r3[2] = 0x80;
        let s = decode(&r3).expect("stadia decode");
        assert!(s.rs);
        assert_eq!(pressed_names(&s), "Pressed: RS");

        let mut face = idle;
        face[3] = 0x01; // L3
        assert!(decode(&face).unwrap().ls);
        face[3] = 0x02;
        assert!(decode(&face).unwrap().rb);
        face[3] = 0x04;
        assert!(decode(&face).unwrap().lb);
        face[3] = 0x08;
        assert!(decode(&face).unwrap().y);
        face[3] = 0x10;
        assert!(decode(&face).unwrap().x);
        face[3] = 0x20;
        assert!(decode(&face).unwrap().b);
        face[3] = 0x40;
        assert!(decode(&face).unwrap().a);
    }

    #[test]
    fn stadia_axes_and_triggers() {
        // LX max, LY min, RX max, RY min, LT/RT full.
        let buf = [3u8, 8, 0, 0, 255, 0, 255, 0, 255, 255];
        let s = decode(&buf).expect("stadia decode");
        assert!((s.lx - 1.0).abs() < 0.01);
        assert!((s.ly - 1.0).abs() < 0.01);
        assert!((s.rx - 1.0).abs() < 0.01);
        assert!((s.ry - 1.0).abs() < 0.01);
        assert!((s.lt - 1.0).abs() < 0.01 && s.lt_digital);
        assert!((s.rt - 1.0).abs() < 0.01 && s.rt_digital);
    }

    #[test]
    fn switch_centered_sticks_and_face_layout() {
        // ID 0x30, timer, 0x81, buttons, shared, left, sticks (12-bit centers).
        let buf = [
            0x30u8, 0, 0x81, 0x08, 0, 0, 0x00, 0x08, 0x80, 0x00, 0x08, 0x80,
        ];
        let s = decode(&buf).expect("switch decode");
        assert_eq!(s.kind, "Switch");
        // Switch X is the top button -> Stadia Y position.
        assert!(s.y && !s.a);
        assert!(s.lx.abs() < 0.01 && s.ly.abs() < 0.01);
        assert!(s.rx.abs() < 0.01 && s.ry.abs() < 0.01);

        // Switch B (bottom) -> A position, A (right) -> B, Y (left) -> X.
        let mut b = buf;
        b[3] = 0x02;
        assert!(decode(&b).unwrap().a);
        b[3] = 0x04;
        assert!(decode(&b).unwrap().b);
        b[3] = 0x01;
        assert!(decode(&b).unwrap().x);
        b[3] = 0x00;
        b[5] = 0x02; // left byte up bit
        assert!(decode(&b).unwrap().up);
    }

    #[cfg(windows)]
    #[test]
    fn xinput_start_and_back_bits() {
        let mut g: xinput_ffi::Gamepad = unsafe { std::mem::zeroed() };
        g.buttons = 0x0010; // XINPUT_GAMEPAD_START
        let s = xinput_gamepad_to_pad(0, 1, &g);
        assert!(s.start && !s.back);
        assert_eq!(pressed_names(&s), "Pressed: Start");
        g.buttons = 0x0020; // XINPUT_GAMEPAD_BACK
        let s = xinput_gamepad_to_pad(0, 1, &g);
        assert!(s.back && !s.start);
        assert_eq!(pressed_names(&s), "Pressed: Back");
    }

    #[test]
    fn dualsense_idle_and_face() {
        // ID, LX/LY/RX/RY, LT/RT, seq, face(hat center), shoulders, b2, b3.
        let idle = [1u8, 128, 128, 128, 128, 0, 0, 0x89, 0x08, 0, 0, 0];
        let s = decode(&idle).expect("ds decode");
        assert_eq!(s.kind, "DualSense");
        assert!(!s.a && !s.up);
        let mut x = idle;
        x[8] = 0x08 | 0x10; // hat center + square/X
        let s = decode(&x).expect("ds decode");
        assert!(s.x);
        assert_eq!(pressed_names(&s), "Pressed: X");

        let mut trig = idle;
        trig[5] = 255; // LT
        trig[6] = 128; // RT
        let s = decode(&trig).expect("ds decode");
        assert!((s.lt - 1.0).abs() < 0.01 && s.lt_digital);
        assert!(s.rt > 0.4 && s.rt < 0.6 && s.rt_digital);
    }
}
