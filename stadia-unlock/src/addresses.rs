//! Target addresses for the i.MX RT1060 BootROM with HAB 4.3.7.

/// A 32-bit target memory address.
pub type Address = u32;

/// Addresses and constants used by the i.MX RT1060 exploit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetAddresses {
    /// Start of the overflow-limited HID report buffer (`sdp_hid_request + 3`).
    pub report_buf: Address,
    /// Pointer to the SDP USB device state.
    pub sdp_dev: Address,
    /// Pointer to the active USB device state.
    pub usb_dev: Address,
    /// Scratch memory in DTCM.
    pub scratch_mem: Address,
    /// Pointer to the BootROM API root.
    pub romapi_root: Address,
    /// Base address of the ROMC peripheral.
    pub romc_base: Address,
    /// Base address of the OCOTP peripheral.
    pub ocotp_base: Address,
    /// Pointer to the `HAB_GET_CONFIG` ROM function.
    pub hab_get_config_fn: Address,
    /// OCOTP timing register value for the current IPG clock.
    pub ocotp_timing: u32,
    /// OCOTP timing register 2 value for the current IPG clock.
    pub ocotp_timing2: u32,
}

/// Address map for the i.MX RT1060 BootROM with HAB 4.3.7.
pub const RT1060: TargetAddresses = TargetAddresses {
    report_buf: 0x2020_723f,
    sdp_dev: 0x2020_7a3c,
    usb_dev: 0x2020_7ee8,
    scratch_mem: 0x2000_0000,
    romapi_root: 0x0020_001c,
    romc_base: 0x4018_0000,
    ocotp_base: 0x401f_4000,
    // Do not set the Thumb bit. The address is used as a patch target only.
    hab_get_config_fn: 0x0021_47f8,
    ocotp_timing: 0x04c9_d623,
    ocotp_timing2: 0x0001_007d,
};
