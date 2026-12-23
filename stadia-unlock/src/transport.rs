//! USB HID transport for the device in Serial Download Protocol mode.

use crate::error::Error;

/// USB vendor ID of the NXP i.MX RT1060 in SDP mode.
pub const SDP_VID: u16 = 0x1fc9;
/// USB product ID of the NXP i.MX RT1060 in SDP mode.
pub const SDP_PID: u16 = 0x0135;

/// A byte sink for the exploit payload.
pub trait Transport {
    /// Write one HID output report and return the number of bytes written.
    fn write(&mut self, data: &[u8]) -> Result<usize, Error>;
}

/// HID transport backed by the `hidapi` library.
pub struct HidTransport {
    device: hidapi::HidDevice,
}

impl HidTransport {
    /// Open the NXP SDP HID device.
    pub fn open() -> Result<Self, Error> {
        let api = hidapi::HidApi::new()?;
        let device = api.open(SDP_VID, SDP_PID)?;
        Ok(Self { device })
    }
}

impl Transport for HidTransport {
    fn write(&mut self, data: &[u8]) -> Result<usize, Error> {
        Ok(self.device.write(data)?)
    }
}
