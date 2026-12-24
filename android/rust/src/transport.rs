use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use btleplug::api::{Central, Manager as _, Peripheral as _, ScanFilter, WriteType};
use btleplug::platform::Manager;
use futures::executor::block_on;
use futures::StreamExt;
use jni::objects::JByteArray;
use jni::{jni_sig, jni_str};
use stadia_core::protocol::{
    format_host_log, frame, MacroSlot, Options, Response as Rsp, CAP_CALIBRATION, CAP_HOST_LOG,
    CAP_MACROS, CAP_OPTIONS, CAP_TELEMETRY, CAP_TUNING, MACRO_SLOTS, MACRO_SLOT_BYTES,
    OP_CALIBRATE, OP_GET, OP_GET_MACRO, OP_GET_OPTIONS, OP_HOST_LOG, OP_INFO, OP_NVM_DIAGNOSTICS,
    OP_SDP, OP_SET_PROFILE, OP_TELEMETRY, PROFILES, REPORT_SIZE,
};
use uuid::Uuid;

use crate::host_log::{clear_host_log, read_host_log};
use crate::i18n::{t, tf};
use crate::jni_bridge::{
    attach_jvm_thread, java_status, jni_describe_pending, with_java_class, BLE_BRIDGE_READY,
    NATIVE_BRIDGE_CLASS, USB_HID_CLASS,
};
use crate::tuning::{get_profile_tuning, TuningRecord};
use crate::{BATTERY_CHARGING, BATTERY_PERCENT, BONDED_ADDR};

const SERVICE_UUID: Uuid = Uuid::from_u128(0x0000ff10_0000_1000_8000_00805f9b34fb);
const RX_UUID: Uuid = Uuid::from_u128(0x0000ff11_0000_1000_8000_00805f9b34fb);
const TX_UUID: Uuid = Uuid::from_u128(0x0000ff12_0000_1000_8000_00805f9b34fb);

fn parse(buf: &[u8]) -> Option<Rsp> {
    stadia_core::protocol::parse(buf).ok()
}

pub(crate) struct Ble {
    peripheral: btleplug::platform::Peripheral,
    rx: btleplug::api::Characteristic,
    notes: Receiver<Vec<u8>>,
}

pub(crate) struct BleInfo {
    pub(crate) info: String,
    pub(crate) profile: i32,
    pub(crate) caps: u16,
    pub(crate) options: Option<Options>,
    pub(crate) macros: Option<[MacroSlot; MACRO_SLOTS]>,
}

pub(crate) enum BleOutcome {
    Connected(BleInfo, &'static str, Option<TuningRecord>, String),
    Profile(
        i32,
        String,
        Option<TuningRecord>,
        String,
        u16,
        Option<Options>,
        Option<[MacroSlot; MACRO_SLOTS]>,
    ),
    Diagnostics(String),
    /// Host packet log text, a short summary for the toast, and whether it
    /// is an error. Errors travel as an outcome, not `Err`, so that old
    /// firmware without the log does not drop the connected state.
    HostLog(String, String, bool),
    /// Confirmed record and its profile: a coalesced flush may confirm
    /// a profile the UI has since left, and that record must not
    /// overwrite the current tuning model.
    Tuning(Option<TuningRecord>, Option<i32>),
    /// A coalesced tuning flush failed; unconfirmed entries are parked
    /// back in the queue. An outcome, not `Err`: the generic error path
    /// drops the connected state, and reconnecting would cancel the
    /// parked entries. Keeping the session lets a later flush retry.
    TuningFailed(String),
    Options(Option<Options>, Option<String>),
    MacroSaved(u8, [MacroSlot; MACRO_SLOTS], String),
    Log(String),
    Reverted(TuningRecord),
}

fn try_open(peripheral: &btleplug::platform::Peripheral) -> Result<Ble, String> {
    let connected = block_on(peripheral.is_connected()).unwrap_or(false);
    if !connected {
        block_on(peripheral.connect()).map_err(|e| format!("connect: {e:?}"))?;
    }
    block_on(peripheral.discover_services()).map_err(|e| format!("discover: {e:?}"))?;

    let chars = peripheral.characteristics();
    let rx = chars
        .iter()
        .find(|c| c.uuid == RX_UUID)
        .cloned()
        .ok_or("RX char missing")?;
    let tx = chars
        .iter()
        .find(|c| c.uuid == TX_UUID)
        .cloned()
        .ok_or("TX char missing")?;
    block_on(peripheral.subscribe(&tx)).map_err(|e| format!("subscribe: {e:?}"))?;

    let (sender, receiver) = channel();
    let p = peripheral.clone();
    std::thread::spawn(move || {
        attach_jvm_thread();
        if let Ok(mut stream) = block_on(p.notifications()) {
            while let Some(note) = block_on(stream.next()) {
                if note.uuid == TX_UUID && sender.send(note.value).is_err() {
                    break;
                }
            }
        }
    });

    Ok(Ble {
        peripheral: peripheral.clone(),
        rx,
        notes: receiver,
    })
}

/// Asks the Android bridge whether Bluetooth can be used right now
/// (permissions, radio, location services on old Android) and turns each
/// failure into a readable message before any btleplug/JNI call can fail hard.
pub(crate) fn ble_access(method: &str) -> Result<(), String> {
    if BLE_BRIDGE_READY.get() != Some(&true) {
        return Err(t("Bluetooth is temporarily unavailable"));
    }
    let code = java_status(&NATIVE_BRIDGE_CLASS, method)?;
    match code.as_deref().unwrap_or_default() {
        "permission" => Err(t("Bluetooth permission is required. Allow it in the system dialog or in the app settings")),
        "location-permission" => Err(t("Allow location permission so Android can scan for the controller")),
        "permission-timeout" => Err(t("Permission request timed out")),
        "bt-off" => Err(t("Bluetooth is turned off. Turn it on and try again")),
        "no-ble" => Err(t("This device does not support Bluetooth LE")),
        "location-off" => Err(t("Turn on location services so Android can scan for the controller")),
        "ok" => Ok(()),
        _ => Err(t("Bluetooth is temporarily unavailable")),
    }
}

pub(crate) fn ble_open() -> Result<Ble, String> {
    ble_access("blePreflight")?;
    attach_jvm_thread();

    let manager = block_on(Manager::new()).map_err(|e| format!("ble: {e:?}"))?;
    let adapters = block_on(manager.adapters()).map_err(|e| format!("adapters: {e:?}"))?;
    let central = adapters.into_iter().next().ok_or("no BLE adapter")?;

    let mut last_err = t("Stadia controller not found over BLE");

    // First try the phone's bonded controller address. This works even when
    // the controller is connected to Android as a system HID gamepad and
    // therefore does not advertise.
    #[cfg(target_os = "android")]
    {
        let bonded = BONDED_ADDR.lock().unwrap().clone();
        if let Some(s) = bonded {
            if let Ok(addr) = btleplug::api::BDAddr::from_str_delim(&s) {
                if let Ok(p) = central.add_peripheral_by_address(addr) {
                    match try_open(&p) {
                        Ok(b) => return Ok(b),
                        Err(e) => last_err = format!("bonded: {e}"),
                    }
                }
            }
        }
    }

    if let Err(e) = block_on(central.start_scan(ScanFilter::default())) {
        jni_describe_pending();
        return Err(format!("scan: {e:?}"));
    }

    let mut candidates: Vec<(btleplug::platform::Peripheral, bool)> = Vec::new();
    for _ in 0..60 {
        std::thread::sleep(Duration::from_millis(250));
        candidates.clear();
        let peripherals = block_on(central.peripherals()).map_err(|e| format!("list: {e:?}"))?;
        for p in peripherals {
            if let Ok(Some(props)) = block_on(p.properties()) {
                let name = props.local_name.unwrap_or_default();
                if name.starts_with("Stadia")
                    || name.starts_with("Xbox")
                    || props.services.contains(&SERVICE_UUID)
                {
                    candidates.push((p, props.rssi.is_some()));
                }
            }
        }
        if candidates.iter().any(|(_, live)| *live) {
            break;
        }
    }
    let _ = block_on(central.stop_scan());

    for (p, _) in candidates {
        match try_open(&p) {
            Ok(b) => return Ok(b),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

impl Ble {
    pub(crate) fn cmd(&self, op: u8, payload: &[u8]) -> Result<Rsp, String> {
        let f = frame(op, payload);
        while self.notes.try_recv().is_ok() {}
        for chunk in f.chunks(20) {
            block_on(
                self.peripheral
                    .write(&self.rx, chunk, WriteType::WithResponse),
            )
            .map_err(|e| format!("write: {e}"))?;
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        let mut data = Vec::with_capacity(REPORT_SIZE);
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                return Err(t("notification timeout"));
            }
            let part = self
                .notes
                .recv_timeout(remaining)
                .map_err(|_| t("notification timeout"))?;
            data.extend_from_slice(&part);
            while data.len() >= REPORT_SIZE {
                let frame: Vec<u8> = data.drain(..REPORT_SIZE).collect();
                if let Some(r) = parse(&frame) {
                    if r.op == (op | 0x80) || r.op == op {
                        return Ok(r);
                    }
                }
            }
        }
    }
}

pub(crate) fn read_options_with(
    cmd: &mut impl FnMut(u8, &[u8]) -> Result<Rsp, String>,
    caps: u16,
) -> Option<Options> {
    if caps & CAP_OPTIONS == 0 {
        return None;
    }
    let reply = cmd(OP_GET_OPTIONS, &[]).ok()?;
    (reply.status == 0)
        .then(|| Options::parse(&reply.payload))
        .flatten()
}

pub(crate) fn read_macros_with(
    cmd: &mut impl FnMut(u8, &[u8]) -> Result<Rsp, String>,
    caps: u16,
) -> Option<[MacroSlot; MACRO_SLOTS]> {
    if caps & CAP_MACROS == 0 {
        return None;
    }
    let mut slots: [MacroSlot; MACRO_SLOTS] = Default::default();
    for (slot_index, dst) in slots.iter_mut().enumerate() {
        let mut image = [0u8; MACRO_SLOT_BYTES];
        let mut offset = 0usize;
        let mut ok = true;
        while offset < MACRO_SLOT_BYTES {
            let reply = cmd(
                OP_GET_MACRO,
                &[slot_index as u8, offset as u8, (offset >> 8) as u8],
            );
            let Ok(reply) = reply else {
                ok = false;
                break;
            };
            if reply.status != 0 {
                ok = false;
                break;
            }
            let Some((&slot_echo, rest)) = reply.payload.split_first() else {
                ok = false;
                break;
            };
            let Some(&[off_lo, off_hi, total_lo, total_hi, ref bytes @ ..]) =
                rest.get(..4).map(|_| rest)
            else {
                ok = false;
                break;
            };
            let reply_off = usize::from(off_lo) | (usize::from(off_hi) << 8);
            let total = usize::from(total_lo) | (usize::from(total_hi) << 8);
            if slot_echo != slot_index as u8
                || reply_off != offset
                || total != MACRO_SLOT_BYTES
                || bytes.is_empty()
                || offset + bytes.len() > MACRO_SLOT_BYTES
            {
                ok = false;
                break;
            }
            image[offset..offset + bytes.len()].copy_from_slice(bytes);
            offset += bytes.len();
        }
        if ok {
            *dst = MacroSlot::decode(&image).unwrap_or_default();
        }
    }
    Some(slots)
}

pub(crate) fn read_diagnostics(
    mut cmd: impl FnMut(u8, &[u8]) -> Result<Rsp, String>,
) -> Result<String, String> {
    BATTERY_PERCENT.store(-1, Ordering::Relaxed);
    BATTERY_CHARGING.store(false, Ordering::Relaxed);
    let info = cmd(OP_INFO, &[])?;
    if info.status != 0 || info.payload.len() < 8 {
        return Err(t("firmware INFO unavailable"));
    }
    let caps = u16::from_le_bytes([info.payload[6], info.payload[7]]);
    let mut lines = vec![tf(
        "Firmware {}.{} · capabilities 0x{}",
        &[&info.payload[1], &info.payload[2], &format!("{caps:04x}")],
    )];
    if caps & CAP_TELEMETRY != 0 {
        let r = cmd(OP_TELEMETRY, &[])?;
        if r.status == 0 && r.payload.len() >= 16 {
            let flags = r.payload[0];
            let pct = r.payload[1];
            if flags & 1 != 0 && pct <= 100 {
                BATTERY_PERCENT.store(i32::from(pct), Ordering::Relaxed);
            }
            BATTERY_CHARGING.store(flags & 8 != 0 && flags & 16 != 0, Ordering::Relaxed);
            let charging = if flags & 8 != 0 && flags & 16 != 0 {
                t(" · charging")
            } else if flags & 8 != 0 && flags & 32 != 0 {
                t(" · USB power")
            } else {
                String::new()
            };
            lines.push(if flags & 1 != 0 && pct <= 100 {
                tf("Battery {}%{}", &[&pct, &charging])
            } else {
                tf("Battery level unavailable{}", &[&charging])
            });
            lines.push(tf(
                "Stick centers L({},{}) R({},{}) · offsets from 2048 L({},{}) R({},{}) · calibration state {}",
                &[
                    &u16::from_le_bytes([r.payload[8], r.payload[9]]),
                    &u16::from_le_bytes([r.payload[10], r.payload[11]]),
                    &u16::from_le_bytes([r.payload[12], r.payload[13]]),
                    &u16::from_le_bytes([r.payload[14], r.payload[15]]),
                    &(i32::from(u16::from_le_bytes([r.payload[8], r.payload[9]])) - 2048).abs(),
                    &(i32::from(u16::from_le_bytes([r.payload[10], r.payload[11]])) - 2048).abs(),
                    &(i32::from(u16::from_le_bytes([r.payload[12], r.payload[13]])) - 2048).abs(),
                    &(i32::from(u16::from_le_bytes([r.payload[14], r.payload[15]])) - 2048).abs(),
                    &r.payload[6],
                ],
            ));
            if flags & 2 != 0 {
                lines.push(tf(
                    "Battery voltage {} mV",
                    &[&u16::from_le_bytes([r.payload[2], r.payload[3]])],
                ));
            }
            if flags & 4 != 0 {
                lines.push(tf(
                    "Battery current {} mA",
                    &[&i16::from_le_bytes([r.payload[4], r.payload[5]])],
                ));
            }
        } else {
            lines.push(t("Telemetry unavailable"));
        }
    } else {
        lines.push(t("Firmware does not advertise telemetry"));
    }
    if caps & CAP_TUNING != 0 {
        let settings = cmd(OP_GET, &[])?;
        let profile = if settings.status == 0
            && settings.payload.len() > 1
            && settings.payload[0] == 3
            && settings.payload[1] != 0
        {
            1
        } else if settings.status == 0 && !settings.payload.is_empty() {
            settings.payload[0]
        } else {
            0
        };
        lines.push(match get_profile_tuning(&mut cmd, profile) {
            Ok(tuning) => tf(
                "{} tuning · deadzone {}% · curve {}",
                &[&PROFILES[profile as usize], &tuning[1], &tuning[2]],
            ),
            Err(error) => tf("Tuning unavailable · {}", &[&error]),
        });
    } else {
        lines.push(t("Live tuning is not supported by this firmware"));
    }
    if caps & CAP_CALIBRATION == 0 {
        lines.push(t("Stick calibration is not supported by this firmware"));
    }
    let nvm = cmd(OP_NVM_DIAGNOSTICS, &[])?;
    if nvm.status == 0 && nvm.payload.len() >= 6 {
        lines.push(tf(
            "NVM · load {} · save {} · BLE bonds {} · link keys {}",
            &[
                &nvm.payload[0],
                &nvm.payload[1],
                &nvm.payload[2],
                &nvm.payload[3],
            ],
        ));
    } else {
        lines.push(t("NVM diagnostics unavailable"));
    }
    Ok(lines.join("\n"))
}

/// Read (all pages) or clear the firmware's host packet log over an already
/// open transport. Old firmware is reported as an error outcome so the
/// session stays connected; transport failures stay `Err`.
pub(crate) fn host_log_with(
    mut cmd: impl FnMut(u8, &[u8]) -> Result<Rsp, String>,
    clear: bool,
) -> Result<BleOutcome, String> {
    let unsupported =
        t("The host packet log is not available on this controller yet. Update the firmware from the Firmware tab");
    let info = cmd(OP_INFO, &[])?;
    let caps = (info.status == 0 && info.payload.len() >= 8)
        .then(|| u16::from_le_bytes([info.payload[6], info.payload[7]]));
    if caps.is_none_or(|caps| caps & CAP_HOST_LOG == 0) {
        return Ok(BleOutcome::HostLog(unsupported.clone(), unsupported, true));
    }
    let fetch = |start: u8| {
        let reply = cmd(OP_HOST_LOG, &[start])?;
        if reply.is_unsupported() {
            Err(unsupported.clone())
        } else if reply.status != 0 {
            Err(tf("host packet log status {}", &[&reply.status]))
        } else {
            Ok(reply.payload)
        }
    };
    let result = if clear {
        clear_host_log(fetch).map(|()| {
            let text = t("Host packet log cleared");
            (text.clone(), text)
        })
    } else {
        read_host_log(fetch).map(|log| {
            let summary = tf(
                "Host packet log: {} entries · out {} · bad {}",
                &[&log.entries.len(), &log.out, &log.bad],
            );
            (format_host_log(&log.entries, log.out, log.bad), summary)
        })
    };
    match result {
        Ok((text, summary)) => Ok(BleOutcome::HostLog(text, summary, false)),
        Err(error) if error == unsupported => Ok(BleOutcome::HostLog(error.clone(), error, true)),
        Err(error) => Err(error),
    }
}

fn info_from_cmd(mut cmd: impl FnMut(u8, &[u8]) -> Result<Rsp, String>) -> Result<BleInfo, String> {
    let i = cmd(OP_INFO, &[])?;
    let s = cmd(OP_GET, &[])?;
    if i.status != 0 || s.status != 0 || i.payload.len() < 6 || s.payload.len() < 10 {
        return Err(t("read failed"));
    }
    if i.payload[0] != 1 || i.payload[4] == 0 || i.payload[3] >= i.payload[4] {
        return Err(tf(
            "invalid INFO (proto {}, profile {}/{})",
            &[&i.payload[0], &i.payload[3], &i.payload[4]],
        ));
    }
    let caps = if i.payload.len() >= 8 {
        u16::from_le_bytes([i.payload[6], i.payload[7]])
    } else {
        0
    };
    let options = read_options_with(&mut cmd, caps);
    let macros = read_macros_with(&mut cmd, caps);
    let xbox_ble = s.payload[1] != 0 && s.payload[0] == 3;
    Ok(BleInfo {
        info: tf(
            "FW {}.{} · NVM {} · profile {}/{}{}",
            &[
                &i.payload[1],
                &i.payload[2],
                &if i.payload[5] & 1 != 0 {
                    t("ok")
                } else {
                    t("empty")
                },
                &i.payload[3],
                &i.payload[4],
                &if xbox_ble { " · Xbox BLE" } else { "" },
            ],
        ),
        profile: if xbox_ble { 1 } else { s.payload[0] as i32 },
        caps,
        options,
        macros,
    })
}

pub(crate) fn ble_read_info(b: &Ble) -> Result<BleInfo, String> {
    info_from_cmd(|op, payload| b.cmd(op, payload))
}

pub(crate) fn ble_set_profile(idx: i32) -> Result<BleOutcome, String> {
    let b = ble_open()?;
    let r = b.cmd(OP_SET_PROFILE, &[idx as u8])?;
    if r.status != 0 {
        return Err(format!("status {}", r.status));
    }
    let info = ble_read_info(&b).ok();
    let caps = info.as_ref().map_or(0, |i| i.caps);
    let options = info.as_ref().and_then(|i| i.options);
    let macros = info.and_then(|i| i.macros);
    let tuning = get_profile_tuning(|op, p| b.cmd(op, p), idx as u8);
    let diagnostics = read_diagnostics(|op, p| b.cmd(op, p))
        .unwrap_or_else(|e| tf("Diagnostics unavailable: {}", &[&e]));
    Ok(BleOutcome::Profile(
        idx,
        tf(
            "mode -> {}",
            &[&PROFILES.get(idx as usize).copied().unwrap_or("?")],
        ),
        tuning.ok(),
        diagnostics,
        caps,
        options,
        macros,
    ))
}

pub(crate) fn ble_action(op: u8, msg: &'static str) -> Result<BleOutcome, String> {
    let b = ble_open()?;
    let r = b.cmd(op, &[])?;
    if r.status != 0 {
        return Err(format!("status {}", r.status));
    }
    Ok(BleOutcome::Log(t(msg)))
}

static USB_OPEN: AtomicBool = AtomicBool::new(false);

pub(crate) fn usb_open() -> Result<(), String> {
    USB_OPEN.store(false, Ordering::SeqCst);
    usb_access("open")?;
    USB_OPEN.store(true, Ordering::SeqCst);
    Ok(())
}

pub(crate) fn usb_access(method: &str) -> Result<(), String> {
    match java_status(&USB_HID_CLASS, method)?.as_deref() {
        Some("OK") => Ok(()),
        Some(error) => Err(t(error)),
        None => Err(t("USB access failed")),
    }
}

pub(crate) fn usb_cmd(op: u8, payload: &[u8]) -> Result<Rsp, String> {
    usb_exchange(op, payload)?.ok_or_else(|| t("bad USB reply"))
}

pub(crate) fn usb_enter_sdp() -> Result<(), String> {
    if let Some(reply) = usb_exchange(OP_SDP, &[])? {
        reply.checked_payload()?;
    }
    Ok(())
}

fn usb_exchange(op: u8, payload: &[u8]) -> Result<Option<Rsp>, String> {
    if !USB_OPEN.load(Ordering::SeqCst) {
        return Err(t("USB not connected"));
    }
    let f = frame(op, payload);
    let bytes = with_java_class(&USB_HID_CLASS, |env, class| {
        let arg = env.byte_array_from_slice(&f)?;
        let reply = env
            .call_static_method(
                class,
                jni_str!("command"),
                jni_sig!("([B)[B"),
                &[(&arg).into()],
            )?
            .l()?;
        if reply.is_null() {
            return Ok(None);
        }
        let reply = env.cast_local::<JByteArray>(reply)?;
        Ok(Some(env.convert_byte_array(&reply)?))
    })?;
    let Some(bytes) = bytes else {
        // The transfer failed (e.g. the cable was pulled): drop the stale handle.
        USB_OPEN.store(false, Ordering::SeqCst);
        return Err(t("USB connection lost. Reconnect the controller"));
    };
    if op == OP_SDP && bytes.is_empty() {
        return Ok(None);
    }
    parse(&bytes).map(Some).ok_or_else(|| t("bad USB reply"))
}

pub(crate) fn usb_read_info() -> Result<BleInfo, String> {
    info_from_cmd(usb_cmd)
}

pub(crate) fn usb_set_profile(idx: i32) -> Result<BleOutcome, String> {
    let r = usb_cmd(OP_SET_PROFILE, &[idx as u8])?;
    if r.status != 0 {
        return Err(format!("status {}", r.status));
    }
    let info = usb_read_info().ok();
    let caps = info.as_ref().map_or(0, |i| i.caps);
    let options = info.as_ref().and_then(|i| i.options);
    let macros = info.and_then(|i| i.macros);
    let tuning = get_profile_tuning(usb_cmd, idx as u8);
    let diagnostics =
        read_diagnostics(usb_cmd).unwrap_or_else(|e| tf("Diagnostics unavailable: {}", &[&e]));
    Ok(BleOutcome::Profile(
        idx,
        tf(
            "mode -> {}",
            &[&PROFILES.get(idx as usize).copied().unwrap_or("?")],
        ),
        tuning.ok(),
        diagnostics,
        caps,
        options,
        macros,
    ))
}

pub(crate) fn usb_action(op: u8, msg: &'static str) -> Result<BleOutcome, String> {
    let r = usb_cmd(op, &[])?;
    if r.status != 0 {
        return Err(format!("status {}", r.status));
    }
    Ok(BleOutcome::Log(t(msg)))
}

pub(crate) fn usb_is_open() -> bool {
    USB_OPEN.load(Ordering::SeqCst)
}

pub(crate) fn usb_controller_attached() -> bool {
    with_java_class(&USB_HID_CLASS, |env, class| {
        env.call_static_method(
            class,
            jni_str!("isControllerAttached"),
            jni_sig!("()Z"),
            &[],
        )?
        .z()
    })
    .unwrap_or(false)
}

pub(crate) fn usb_forget() -> Result<(), String> {
    with_java_class(&USB_HID_CLASS, |env, class| {
        env.call_static_method(class, jni_str!("close"), jni_sig!("()V"), &[])?;
        Ok(())
    })?;
    USB_OPEN.store(false, Ordering::SeqCst);
    Ok(())
}

pub(crate) fn calibration_step(payload: &[u8], done: &str) -> Result<BleOutcome, String> {
    let r = if usb_is_open() {
        usb_cmd(OP_CALIBRATE, payload)?
    } else {
        ble_open()?.cmd(OP_CALIBRATE, payload)?
    };
    if r.status != 0 {
        return Err(tf("calibration status {}", &[&r.status]));
    }
    Ok(BleOutcome::Log(t(done)))
}
