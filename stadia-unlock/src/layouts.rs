//! Serialized forms of the NXP USB device structures used by the exploit.
//!
//! Field order and sizes match the MCUXpresso USB stack on the i.MX RT1060.
//! All structures use little-endian byte order.

fn put_u32(buffer: &mut [u8], offset: usize, value: u32) {
    buffer[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_u8(buffer: &mut [u8], offset: usize, value: u8) {
    buffer[offset] = value;
}

fn put_bool(buffer: &mut [u8], offset: usize, value: bool) {
    buffer[offset] = u8::from(value);
}

/// An endpoint callback entry (`usb_device_endpoint_callback_struct_t`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EpCallback {
    /// Callback function address. The Thumb bit must be set for code.
    pub callback_fn: u32,
    /// Callback argument.
    pub callback_param: u32,
    /// Busy flag.
    pub is_busy: bool,
}

impl EpCallback {
    /// Serialized size in bytes.
    pub const SIZE: usize = 12;

    /// Serialize the callback into its fixed-size layout.
    pub fn encode(&self) -> [u8; Self::SIZE] {
        let mut bytes = [0u8; Self::SIZE];
        put_u32(&mut bytes, 0, self.callback_fn);
        put_u32(&mut bytes, 4, self.callback_param);
        put_bool(&mut bytes, 8, self.is_busy);
        bytes
    }
}

/// The generic USB device structure (`usb_device_struct_t`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsbDevice {
    /// Pointer to the controller-specific state.
    pub controller_handle: u32,
    /// Controller interface index. Unused by the vulnerable code path.
    pub controller_interface: u32,
    /// Device callback pointer. Must be nonzero and non-Thumb.
    pub device_callback: u32,
    /// Per-endpoint callbacks. Endpoint 0 OUT is index 0.
    pub ep_callbacks: [EpCallback; 8],
    /// USB device address.
    pub device_address: u8,
    /// Controller ID.
    pub controller_id: u8,
    /// Device state. Zero is `kUSB_DeviceStateConfigured`.
    pub state: u8,
    /// Reset flag.
    pub is_resetting: bool,
}

impl UsbDevice {
    /// Serialized size in bytes.
    pub const SIZE: usize = 112;

    /// Serialize the device structure into its fixed-size layout.
    pub fn encode(&self) -> [u8; Self::SIZE] {
        let mut bytes = [0u8; Self::SIZE];
        put_u32(&mut bytes, 0, self.controller_handle);
        put_u32(&mut bytes, 4, self.controller_interface);
        put_u32(&mut bytes, 8, self.device_callback);
        for (index, callback) in self.ep_callbacks.iter().enumerate() {
            let start = 12 + index * EpCallback::SIZE;
            bytes[start..start + EpCallback::SIZE].copy_from_slice(&callback.encode());
        }
        put_u8(&mut bytes, 108, self.device_address);
        put_u8(&mut bytes, 109, self.controller_id);
        put_u8(&mut bytes, 110, self.state);
        put_bool(&mut bytes, 111, self.is_resetting);
        bytes
    }
}

/// The EHCI controller state structure (`usb_device_ehci_state_struct_t`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EhciState {
    /// Pointer to the generic USB device structure.
    pub device_handle: u32,
    /// Pointer to the EHCI register block.
    pub register_base: u32,
    /// Pointer to the queue head list.
    pub qh: u32,
    /// Pointer to the dTD pool.
    pub dtd: u32,
    /// Pointer to the free dTD list.
    pub dtd_free: u32,
    /// Hard dTD pointers.
    pub dtd_hard: [u32; 8],
    /// Tail dTD pointers.
    pub dtd_tail: [u32; 8],
    /// Number of active dTDs.
    pub dtd_count: u8,
    /// Number of endpoints.
    pub endpoint_count: u8,
    /// Reset flag.
    pub is_resetting: bool,
    /// Controller ID.
    pub controller_id: u8,
    /// USB speed.
    pub speed: u8,
    /// Suspend flag.
    pub is_suspending: bool,
}

impl EhciState {
    /// Serialized size in bytes.
    pub const SIZE: usize = 92;

    /// Serialize the state structure into its fixed-size layout.
    pub fn encode(&self) -> [u8; Self::SIZE] {
        let mut bytes = [0u8; Self::SIZE];
        put_u32(&mut bytes, 0, self.device_handle);
        put_u32(&mut bytes, 4, self.register_base);
        put_u32(&mut bytes, 8, self.qh);
        put_u32(&mut bytes, 12, self.dtd);
        put_u32(&mut bytes, 16, self.dtd_free);
        for (index, value) in self.dtd_hard.iter().enumerate() {
            put_u32(&mut bytes, 20 + index * 4, *value);
        }
        for (index, value) in self.dtd_tail.iter().enumerate() {
            put_u32(&mut bytes, 52 + index * 4, *value);
        }
        put_u8(&mut bytes, 84, self.dtd_count);
        put_u8(&mut bytes, 85, self.endpoint_count);
        put_bool(&mut bytes, 86, self.is_resetting);
        put_u8(&mut bytes, 87, self.controller_id);
        put_u8(&mut bytes, 88, self.speed);
        put_bool(&mut bytes, 89, self.is_suspending);
        bytes
    }
}

/// EHCI registers from offset `0x140` to `0x1c0` in the register block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EhciRegs {
    /// USB command register.
    pub usbcmd: u32,
    /// USB status register.
    pub usbsts: u32,
    /// USB interrupt enable register.
    pub usbintr: u32,
    /// Port status and control register.
    pub portsc1: u32,
    /// Endpoint setup status register.
    pub endptsetupstat: u32,
    /// Endpoint prime register.
    pub endptprime: u32,
    /// Endpoint flush register.
    pub endptflush: u32,
    /// Endpoint status register.
    pub endptstat: u32,
    /// Endpoint complete register.
    pub endptcomplete: u32,
}

impl EhciRegs {
    /// Serialized size in bytes.
    pub const SIZE: usize = 128;

    /// Serialize the register subset into its fixed-size layout.
    pub fn encode(&self) -> [u8; Self::SIZE] {
        let mut bytes = [0u8; Self::SIZE];
        put_u32(&mut bytes, 0, self.usbcmd);
        put_u32(&mut bytes, 4, self.usbsts);
        put_u32(&mut bytes, 8, self.usbintr);
        put_u32(&mut bytes, 68, self.portsc1);
        put_u32(&mut bytes, 108, self.endptsetupstat);
        put_u32(&mut bytes, 112, self.endptprime);
        put_u32(&mut bytes, 116, self.endptflush);
        put_u32(&mut bytes, 120, self.endptstat);
        put_u32(&mut bytes, 124, self.endptcomplete);
        bytes
    }
}

/// A USB device transfer descriptor (`usb_device_ehci_dtd_struct_t`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dtd {
    /// Next dTD pointer.
    pub next_dtd_pointer: u32,
    /// dTD token word.
    pub dtd_token: u32,
}

impl Dtd {
    /// Serialized size in bytes.
    pub const SIZE: usize = 20;

    /// Serialize the descriptor into its fixed-size layout.
    pub fn encode(&self) -> [u8; Self::SIZE] {
        let mut bytes = [0u8; Self::SIZE];
        put_u32(&mut bytes, 0, self.next_dtd_pointer);
        put_u32(&mut bytes, 4, self.dtd_token);
        bytes
    }
}
