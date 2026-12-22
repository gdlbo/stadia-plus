pub mod host_log;
pub mod i18n;
pub mod protocol;

#[cfg(any(feature = "cli", feature = "gui"))]
pub mod hid;

#[cfg(feature = "ble")]
pub mod ble;

#[cfg(all(feature = "ble", windows))]
pub mod ble_winrt;

#[cfg(feature = "gui")]
pub mod gui;

#[cfg(feature = "gui")]
mod tools_data;

#[cfg(feature = "gui")]
mod flasher;

#[cfg(any(feature = "cli", feature = "gui"))]
pub mod gamepad;

/// Serializes hidapi enumeration/opening: the Windows backend is not safe to
/// initialize and enumerate from two threads at the same time.
#[cfg(any(feature = "cli", feature = "gui"))]
pub static HID_ENUM_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
