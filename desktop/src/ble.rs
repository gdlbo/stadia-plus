//! BLE transport: the controller exposes the same 64-byte protocol over a
//! vendor GATT service (0xFF10) with a write characteristic (0xFF11) and a
//! notify characteristic (0xFF12).

use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use btleplug::api::{Central, Manager as _, Peripheral as _, ScanFilter, WriteType};
use btleplug::platform::{Manager, Peripheral};
use futures::channel::oneshot;
use futures::executor::block_on;
use futures::StreamExt;
use uuid::Uuid;

use crate::i18n::{t, tf};
use crate::protocol::{
    parse, request_frame, status_message, Response, OP_GET, OP_INFO, OP_RESET, OP_SAVE,
    OP_SET_PROFILE,
};

pub const SERVICE_UUID: Uuid = Uuid::from_u128(0x0000ff10_0000_1000_8000_00805f9b34fb);
pub const RX_UUID: Uuid = Uuid::from_u128(0x0000ff11_0000_1000_8000_00805f9b34fb);
pub const TX_UUID: Uuid = Uuid::from_u128(0x0000ff12_0000_1000_8000_00805f9b34fb);
const BATTERY_UUID: Uuid = Uuid::from_u128(0x00002a19_0000_1000_8000_00805f9b34fb);

pub struct BleController {
    peripheral: Peripheral,
    rx: btleplug::api::Characteristic,
    notifications: Receiver<Vec<u8>>,
    stop_notifications: Option<oneshot::Sender<()>>,
    battery: Option<btleplug::api::Characteristic>,
    description: String,
}

#[derive(Clone)]
pub struct ConfigTarget {
    pub id: String,
    pub description: String,
    peripheral: Peripheral,
}

pub fn config_targets() -> Result<Vec<ConfigTarget>, String> {
    let manager = block_on(Manager::new()).map_err(|e| format!("ble manager: {e}"))?;
    let adapters = block_on(manager.adapters()).map_err(|e| format!("ble adapters: {e}"))?;
    if adapters.is_empty() {
        return Err(t("no Bluetooth adapter available"));
    }

    let mut found = Vec::new();
    let mut scan_errors = Vec::new();
    for central in &adapters {
        match matching_peripherals(central) {
            Ok(peripherals) => found.extend(peripherals),
            Err(error) => scan_errors.push(error),
        }
    }
    found.sort_by_key(Peripheral::id);
    found.dedup_by(|left, right| left.id() == right.id());
    if found.is_empty() && !scan_errors.is_empty() {
        return Err(tf(
            "Bluetooth scan failed on {} adapter(s): {}",
            &[&adapters.len(), &scan_errors.join("; ")],
        ));
    }

    Ok(found
        .into_iter()
        .map(|peripheral| {
            let id = peripheral.id().to_string();
            let local_name = block_on(peripheral.properties())
                .ok()
                .flatten()
                .and_then(|p| p.local_name)
                .filter(|name| !name.is_empty());
            ConfigTarget {
                description: format!(
                    "{} · {}",
                    local_name.as_deref().unwrap_or("Stadia BLE"),
                    peripheral.address()
                ),
                id,
                peripheral,
            }
        })
        .collect())
}

fn matching_peripherals(central: &btleplug::platform::Adapter) -> Result<Vec<Peripheral>, String> {
    block_on(central.start_scan(ScanFilter::default())).map_err(|e| access_error("scan", e))?;
    let mut found = Vec::new();
    for _ in 0..60 {
        std::thread::sleep(Duration::from_millis(250));
        let peripherals =
            block_on(central.peripherals()).map_err(|e| format!("peripherals: {e}"))?;
        found.clear();
        for p in peripherals {
            let props = match block_on(p.properties()) {
                Ok(Some(props)) => props,
                _ => continue,
            };
            let name = props.local_name.unwrap_or_default();
            let matches = name.starts_with("Stadia")
                || name.starts_with("Xbox")
                || props.services.contains(&SERVICE_UUID);
            if matches {
                found.push((p, props.rssi.is_some(), name));
            }
        }
        // A cached peripheral can be present without advertising; wait for a
        // live one when possible instead of failing to connect to stale state.
        if found.iter().any(|(_, live, _)| *live) {
            break;
        }
    }
    let _ = block_on(central.stop_scan());
    // Prefer devices that are actually advertising right now (live RSSI),
    // but keep cached ones as a fallback for Windows.
    found.sort_by_key(|(_, live, _)| !*live);
    Ok(found.into_iter().map(|(p, _, _)| p).collect())
}

fn access_error(operation: &str, error: btleplug::Error) -> String {
    match error {
        btleplug::Error::PermissionDenied => {
            t("Bluetooth access was denied. Check system Bluetooth permissions and retry")
        }
        _ => format!("{operation}: {error}"),
    }
}

pub fn scan_list() -> Result<Vec<String>, String> {
    let manager = block_on(Manager::new()).map_err(|e| format!("ble manager: {e}"))?;
    let adapters = block_on(manager.adapters()).map_err(|e| format!("ble adapters: {e}"))?;
    if adapters.is_empty() {
        return Err(t("no Bluetooth adapter available"));
    }
    let mut out = Vec::new();
    for (adapter_index, central) in adapters.iter().enumerate() {
        block_on(central.start_scan(ScanFilter::default()))
            .map_err(|e| access_error(&format!("scan adapter {adapter_index}"), e))?;
    }
    std::thread::sleep(Duration::from_secs(5));
    for (adapter_index, central) in adapters.iter().enumerate() {
        for peripheral in block_on(central.peripherals())
            .map_err(|e| format!("peripherals adapter {adapter_index}: {e}"))?
        {
            match block_on(peripheral.properties()) {
                Ok(Some(props)) => {
                    let name = props.local_name.unwrap_or_default();
                    if name.starts_with("Xbox")
                        || name.starts_with("Stadia")
                        || props.services.contains(&SERVICE_UUID)
                    {
                        out.push(format!(
                            "adapter={adapter_index} id={} address={} name={:?} rssi={:?} connected={} services={:?}",
                            peripheral.id(),
                            peripheral.address(),
                            name,
                            props.rssi,
                            block_on(peripheral.is_connected()).unwrap_or(false),
                            props.services.iter().map(ToString::to_string).collect::<Vec<_>>()
                        ));
                    }
                }
                Ok(None) => out.push(format!(
                    "adapter={adapter_index} id={} address={} properties=unavailable",
                    peripheral.id(),
                    peripheral.address()
                )),
                Err(error) => out.push(format!(
                    "adapter={adapter_index} id={} address={} properties_error={error}",
                    peripheral.id(),
                    peripheral.address()
                )),
            }
        }
    }
    for central in &adapters {
        let _ = block_on(central.stop_scan());
    }
    Ok(out)
}

pub fn open() -> Result<BleController, String> {
    let mut last_err = t("Stadia Controller with BLE config service not found");
    for target in config_targets()? {
        match BleController::open_target(&target) {
            Ok(device) => return Ok(device),
            Err(err) => last_err = err,
        }
    }
    Err(last_err)
}

impl BleController {
    pub fn open_target(target: &ConfigTarget) -> Result<Self, String> {
        let peripheral = target.peripheral.clone();
        if !block_on(peripheral.is_connected()).unwrap_or(false) {
            block_on(peripheral.connect()).map_err(|e| access_error("connect", e))?;
        }
        block_on(peripheral.discover_services()).map_err(|e| access_error("discover", e))?;
        let chars = peripheral.characteristics();
        let rx = chars
            .iter()
            .find(|c| c.uuid == RX_UUID)
            .cloned()
            .ok_or_else(|| t("config RX characteristic not found"))?;
        let tx = chars
            .iter()
            .find(|c| c.uuid == TX_UUID)
            .ok_or_else(|| t("config TX characteristic not found"))?;
        let battery = chars.iter().find(|c| c.uuid == BATTERY_UUID).cloned();
        let mut stream = block_on(peripheral.notifications())
            .map_err(|e| format!("notification stream: {e}"))?;
        block_on(peripheral.subscribe(tx)).map_err(|e| format!("subscribe: {e}"))?;

        let (sender, receiver) = channel();
        let (stop_notifications, stop) = oneshot::channel();
        std::thread::spawn(move || {
            let read = async move {
                while let Some(note) = stream.next().await {
                    if note.uuid == TX_UUID {
                        if sender.send(note.value).is_err() {
                            break;
                        }
                    }
                }
            };
            block_on(futures::future::select(Box::pin(read), stop));
        });

        Ok(Self {
            peripheral,
            rx,
            notifications: receiver,
            stop_notifications: Some(stop_notifications),
            battery,
            description: target.description.clone(),
        })
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn battery_percent(&self) -> Option<u8> {
        let characteristic = self.battery.as_ref()?;
        let value = block_on(self.peripheral.read(characteristic)).ok()?;
        value.first().copied().filter(|&level| level <= 100)
    }

    pub fn command(&self, op: u8, payload: &[u8]) -> Result<Response, String> {
        self.command_with_tag(op, payload, false)
    }

    pub(crate) fn command_with_tag(
        &self,
        op: u8,
        payload: &[u8],
        tagged_save: bool,
    ) -> Result<Response, String> {
        let (f, tag) = request_frame(op, payload, tagged_save);
        // Drop any late notification from a previous command before writing.
        while self.notifications.try_recv().is_ok() {}
        // BLE ATT payload is MTU-3; chunk safely at 20 bytes.
        for chunk in f.chunks(20) {
            block_on(
                self.peripheral
                    .write(&self.rx, chunk, WriteType::WithResponse),
            )
            .map_err(|e| format!("ble write: {e}"))?;
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        let mut data = Vec::with_capacity(crate::protocol::REPORT_SIZE);
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                return Err(t("ble notification timeout"));
            }
            let part = self
                .notifications
                .recv_timeout(remaining)
                .map_err(|_| t("ble notification timeout"))?;
            data.extend_from_slice(&part);
            while data.len() >= crate::protocol::REPORT_SIZE {
                let frame: Vec<u8> = data.drain(..crate::protocol::REPORT_SIZE).collect();
                if let Ok(r) = parse(&frame) {
                    if r.matches(op, tag) {
                        return Ok(r);
                    }
                }
            }
        }
    }

    pub fn info(&self) -> Result<crate::protocol::Info, String> {
        let r = self.command(OP_INFO, &[])?;
        if r.status != 0 {
            return Err(status_message(r.status));
        }
        let i = crate::protocol::Info::parse(&r.payload).ok_or_else(|| t("short INFO"))?;
        if i.proto != 1 || i.profile_count == 0 || i.profile >= i.profile_count {
            return Err(tf(
                "invalid INFO (proto {}, profile {}/{})",
                &[&i.proto, &i.profile, &i.profile_count],
            ));
        }
        Ok(i)
    }

    pub fn settings(&self) -> Result<crate::protocol::Settings, String> {
        let r = self.command(OP_GET, &[])?;
        if r.status != 0 {
            return Err(status_message(r.status));
        }
        crate::protocol::Settings::parse(&r.payload).ok_or_else(|| t("short SETTINGS"))
    }

    pub fn set_profile(&self, profile: u8) -> Result<u8, String> {
        Ok(self.command(OP_SET_PROFILE, &[profile])?.status)
    }

    pub fn save(&self) -> Result<u8, String> {
        Ok(self.command(OP_SAVE, &[])?.status)
    }

    pub fn reset(&self) -> Result<u8, String> {
        Ok(self.command(OP_RESET, &[])?.status)
    }
}

impl Drop for BleController {
    fn drop(&mut self) {
        if let Some(stop) = self.stop_notifications.take() {
            let _ = stop.send(());
        }
    }
}
