//! Windows GATT fallback for paired controllers whose LE advertisement name
//! is hidden by the Bluetooth stack.

use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use futures::executor::block_on;
use std::future::IntoFuture;

use windows::core::GUID;
use windows::Devices::Bluetooth::BluetoothLEDevice;
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristic, GattClientCharacteristicConfigurationDescriptorValue as Cccd,
    GattCommunicationStatus, GattSession, GattSessionStatus, GattValueChangedEventArgs,
};
#[cfg(feature = "gui")]
use windows::Devices::Enumeration::DeviceAccessStatus;
use windows::Devices::Enumeration::DeviceInformation;
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::{DataReader, DataWriter};

use crate::i18n::{t, tf};
use crate::protocol::{
    parse, request_frame, BuildInfo, Info, Response, Settings, OP_BUILD, OP_GET, OP_INFO,
    REPORT_SIZE,
};

/// Why opening a paired controller failed. Callers match on the variant
/// instead of the message text, so localization cannot break the logic.
pub enum OpenPairedError {
    /// No paired Xbox/Stadia controller exists.
    NotFound(String),
    /// A paired controller exists, but its settings link is unavailable.
    Unavailable(String),
    #[cfg(feature = "gui")]
    AccessDenied(&'static str),
}

impl From<String> for OpenPairedError {
    /// Enumeration failures before any paired controller is identified.
    fn from(message: String) -> Self {
        Self::NotFound(message)
    }
}

impl OpenPairedError {
    pub fn message(&self) -> String {
        match self {
            Self::NotFound(message) | Self::Unavailable(message) => message.clone(),
            #[cfg(feature = "gui")]
            Self::AccessDenied(msgid) => t(msgid),
        }
    }
}

const CONFIG_SERVICE: GUID = GUID::from_u128(0x0000ff10_0000_1000_8000_00805f9b34fb);
const CONFIG_RX: GUID = GUID::from_u128(0x0000ff11_0000_1000_8000_00805f9b34fb);
const CONFIG_TX: GUID = GUID::from_u128(0x0000ff12_0000_1000_8000_00805f9b34fb);

pub struct WinRtController {
    _device: BluetoothLEDevice,
    _session: GattSession,
    rx: GattCharacteristic,
    tx: GattCharacteristic,
    notification_rx: Receiver<Vec<u8>>,
    notification_token: i64,
    description: String,
}

impl WinRtController {
    pub fn open_paired() -> Result<Self, OpenPairedError> {
        let selector =
            BluetoothLEDevice::GetDeviceSelectorFromPairingState(true).map_err(win_error)?;
        let operation = DeviceInformation::FindAllAsyncAqsFilter(&selector).map_err(win_error)?;
        let devices = wait(operation).map_err(win_error)?;
        let mut errors = Vec::new();

        for index in 0..devices.Size().map_err(win_error)? {
            let info = devices.GetAt(index).map_err(win_error)?;
            let name = info.Name().map_err(win_error)?.to_string();
            if !name.starts_with("Xbox") && !name.starts_with("Stadia") {
                continue;
            }
            let id = info.Id().map_err(win_error)?;
            match request_device(id) {
                Ok(device) => match Self::open_device(device, name.clone()) {
                    Ok(controller) => return Ok(controller),
                    Err(error) => errors.push(format!("{name}: {error}")),
                },
                #[cfg(feature = "gui")]
                Err(error @ OpenPairedError::AccessDenied(_)) => return Err(error),
                Err(error) => errors.push(format!("{name}: {}", error.message())),
            }
        }

        if errors.is_empty() {
            Err(OpenPairedError::NotFound(t(
                "No paired Xbox or Stadia Bluetooth controller was found",
            )))
        } else {
            Err(OpenPairedError::Unavailable(tf(
                "Paired controller settings unavailable: {}",
                &[&errors.join("; ")],
            )))
        }
    }

    fn open_device(device: BluetoothLEDevice, name: String) -> Result<Self, String> {
        let operation = device
            .GetGattServicesForUuidAsync(CONFIG_SERVICE)
            .map_err(win_error)?;
        let services = wait(operation).map_err(win_error)?;
        if services.Status().map_err(win_error)? != GattCommunicationStatus::Success {
            return Err(tf(
                "GATT service discovery status {}",
                &[&format!("{:?}", services.Status().map_err(win_error)?)],
            ));
        }
        let service = services
            .Services()
            .map_err(win_error)?
            .GetAt(0)
            .map_err(win_error)?;
        let session = service.Session().map_err(win_error)?;
        session.SetMaintainConnection(true).map_err(win_error)?;
        let deadline = Instant::now() + Duration::from_secs(10);
        while session.SessionStatus().map_err(win_error)? != GattSessionStatus::Active {
            if Instant::now() >= deadline {
                let _ = session.SetMaintainConnection(false);
                return Err(t(
                    "Windows could not establish a Bluetooth settings connection",
                ));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let operation = service.GetCharacteristicsAsync().map_err(win_error)?;
        let characteristics = wait(operation).map_err(win_error)?;
        if characteristics.Status().map_err(win_error)? != GattCommunicationStatus::Success {
            return Err(t("Could not enumerate controller settings characteristics"));
        }
        let characteristics = characteristics.Characteristics().map_err(win_error)?;
        let mut rx = None;
        let mut tx = None;
        for index in 0..characteristics.Size().map_err(win_error)? {
            let characteristic = characteristics.GetAt(index).map_err(win_error)?;
            match characteristic.Uuid().map_err(win_error)? {
                CONFIG_RX => rx = Some(characteristic),
                CONFIG_TX => tx = Some(characteristic),
                _ => {}
            }
        }
        let rx = rx.ok_or_else(|| t("Controller settings write characteristic is missing"))?;
        let tx =
            tx.ok_or_else(|| t("Controller settings notification characteristic is missing"))?;

        let (notification_tx, notification_rx) = mpsc::channel();
        let handler = TypedEventHandler::<GattCharacteristic, GattValueChangedEventArgs>::new(
            move |_, args| {
                let buffer = args.ok()?.CharacteristicValue()?;
                let reader = DataReader::FromBuffer(&buffer)?;
                let mut bytes = vec![0; reader.UnconsumedBufferLength()? as usize];
                reader.ReadBytes(&mut bytes)?;
                let _ = notification_tx.send(bytes);
                Ok(())
            },
        );
        let notification_token = tx.ValueChanged(&handler).map_err(win_error)?;
        let operation = tx
            .WriteClientCharacteristicConfigurationDescriptorAsync(Cccd::Notify)
            .map_err(win_error)?;
        let subscribed = wait(operation).map_err(win_error)?;
        if subscribed != GattCommunicationStatus::Success {
            let _ = tx.RemoveValueChanged(notification_token);
            return Err(tf(
                "Could not subscribe to controller replies: {}",
                &[&format!("{subscribed:?}")],
            ));
        }

        Ok(Self {
            _device: device,
            _session: session,
            rx,
            tx,
            notification_rx,
            notification_token,
            description: name,
        })
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn command(&self, op: u8, payload: &[u8]) -> Result<Response, String> {
        self.command_with_tag(op, payload, false)
    }

    pub fn command_with_tag(
        &self,
        op: u8,
        payload: &[u8],
        tagged_save: bool,
    ) -> Result<Response, String> {
        let (frame, tag) = request_frame(op, payload, tagged_save);
        while self.notification_rx.try_recv().is_ok() {}
        for chunk in frame.chunks(20) {
            let writer = DataWriter::new().map_err(win_error)?;
            writer.WriteBytes(chunk).map_err(win_error)?;
            let buffer = writer.DetachBuffer().map_err(win_error)?;
            let operation = self
                .rx
                .WriteValueWithResultAsync(&buffer)
                .map_err(win_error)?;
            let result = wait(operation).map_err(win_error)?;
            if result.Status().map_err(win_error)? != GattCommunicationStatus::Success {
                return Err(tf(
                    "Bluetooth write failed: {}",
                    &[&format!("{:?}", result.Status().map_err(win_error)?)],
                ));
            }
        }

        let deadline = Instant::now() + Duration::from_secs(3);
        let mut data = Vec::with_capacity(REPORT_SIZE);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(t("Bluetooth response timed out"));
            }
            let part = self
                .notification_rx
                .recv_timeout(remaining)
                .map_err(|_| t("Bluetooth response timed out"))?;
            data.extend_from_slice(&part);
            while data.len() >= REPORT_SIZE {
                let response_frame: Vec<u8> = data.drain(..REPORT_SIZE).collect();
                if let Ok(response) = parse(&response_frame) {
                    if response.matches(op, tag) {
                        return Ok(response);
                    }
                }
            }
        }
    }

    pub fn info(&self) -> Result<Info, String> {
        let response = self.command(OP_INFO, &[])?;
        response.checked_payload()?;
        let info = Info::parse(&response.payload).ok_or_else(|| t("short INFO"))?;
        if info.proto != 1 || info.profile_count == 0 || info.profile >= info.profile_count {
            return Err(t("invalid controller INFO"));
        }
        Ok(info)
    }

    pub fn settings(&self) -> Result<Settings, String> {
        let response = self.command(OP_GET, &[])?;
        response.checked_payload()?;
        Settings::parse(&response.payload).ok_or_else(|| t("short SETTINGS"))
    }

    pub fn build(&self) -> Result<BuildInfo, String> {
        let response = self.command(OP_BUILD, &[])?;
        response.checked_payload()?;
        BuildInfo::parse(&response.payload).ok_or_else(|| t("invalid BUILD reply"))
    }
}

#[cfg(feature = "gui")]
fn request_device(id: windows::core::HSTRING) -> Result<BluetoothLEDevice, OpenPairedError> {
    let (sender, result) = mpsc::sync_channel(1);
    // FromIdAsync can show consent. Start and await it on the Slint UI thread
    // while the connection worker waits without blocking the window.
    slint::invoke_from_event_loop(move || {
        let _ = slint::spawn_local(async move {
            let _ = sender.send(request_device_on_ui(&id).await);
        });
    })
    .map_err(|_| {
        OpenPairedError::Unavailable(t("Windows Bluetooth request could not be opened"))
    })?;
    result
        .recv_timeout(Duration::from_secs(120))
        .map_err(|error| {
            OpenPairedError::Unavailable(t(match error {
                mpsc::RecvTimeoutError::Timeout => "Bluetooth permission request timed out",
                mpsc::RecvTimeoutError::Disconnected => {
                    "Windows Bluetooth request could not be opened"
                }
            }))
        })?
}

#[cfg(feature = "gui")]
async fn request_device_on_ui(
    id: &windows::core::HSTRING,
) -> Result<BluetoothLEDevice, OpenPairedError> {
    let device = BluetoothLEDevice::FromIdAsync(id)
        .map_err(access_error)?
        .await
        .map_err(access_error)?;
    let operation = match device.RequestAccessAsync() {
        Ok(operation) => operation,
        // Windows versions without RequestAccessAsync already use the FromIdAsync consent flow.
        Err(error) if error.code().0 as u32 == 0x8000_4002 => return Ok(device),
        Err(error) => return Err(access_error(error)),
    };
    match operation.await.map_err(access_error)? {
        DeviceAccessStatus::Allowed => Ok(device),
        DeviceAccessStatus::DeniedByUser => Err(OpenPairedError::AccessDenied(
            "Bluetooth access was denied. Allow it in Windows Bluetooth settings and retry",
        )),
        DeviceAccessStatus::DeniedBySystem => Err(OpenPairedError::AccessDenied(
            "Windows blocked Bluetooth access. Check the Bluetooth and device privacy settings",
        )),
        _ => Err(OpenPairedError::Unavailable(t(
            "Windows could not determine Bluetooth access",
        ))),
    }
}

#[cfg(feature = "gui")]
fn access_error(error: windows::core::Error) -> OpenPairedError {
    if error.code().0 as u32 == 0x8007_0005 {
        OpenPairedError::AccessDenied(
            "Windows blocked Bluetooth access. Check the Bluetooth and device privacy settings",
        )
    } else {
        OpenPairedError::Unavailable(error.to_string())
    }
}

#[cfg(not(feature = "gui"))]
fn request_device(id: windows::core::HSTRING) -> Result<BluetoothLEDevice, OpenPairedError> {
    let operation = BluetoothLEDevice::FromIdAsync(&id).map_err(win_error)?;
    wait(operation).map_err(|error| OpenPairedError::Unavailable(error.to_string()))
}

impl Drop for WinRtController {
    fn drop(&mut self) {
        let _ = self.tx.RemoveValueChanged(self.notification_token);
        if let Ok(operation) = self
            .tx
            .WriteClientCharacteristicConfigurationDescriptorAsync(Cccd::None)
        {
            let _ = wait(operation);
        }
        let _ = self._session.SetMaintainConnection(false);
    }
}

fn win_error(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn wait<T, F>(operation: F) -> Result<T, windows::core::Error>
where
    F: IntoFuture<Output = Result<T, windows::core::Error>>,
{
    block_on(async { operation.into_future().await })
}
