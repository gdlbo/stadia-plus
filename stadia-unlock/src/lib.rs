//! Bypass NXP i.MX RT High-Assurance Boot via a Serial Download Protocol
//! buffer overrun.
//!
//! The crate builds a single HID report that corrupts the SDP USB device
//! pointer. The report also contains forged USB structures and Thumb shellcode.
//! The payload generation code is deterministic and has no device dependency.

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod addresses;
pub mod error;
pub mod layouts;
pub mod memory;
pub mod payload;
pub mod shellcode;
pub mod thumb;
pub mod transport;
pub mod workflow;

pub use addresses::{TargetAddresses, RT1060};
pub use error::Error;
pub use payload::{build_payload, Mode, Payload};
