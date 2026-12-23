//! Error types for payload generation and device communication.

use thiserror::Error;

/// Errors returned by the library and command line tool.
#[derive(Debug, Error)]
pub enum Error {
    /// Address or size arithmetic exceeded the 32-bit address space.
    #[error("address arithmetic overflow")]
    AddressOverflow,
    /// The requested alignment is zero or is not a power of two.
    #[error("invalid alignment: {0}")]
    InvalidAlignment(usize),
    /// An absolute address is below the base address of the target buffer.
    #[error("address 0x{addr:08x} is below buffer base 0x{base:08x}")]
    AddressBeforeBase {
        /// The requested absolute address.
        addr: u32,
        /// The base address of the target buffer.
        base: u32,
    },
    /// The generated payload is larger than the SDP HID report limit.
    #[error("payload is {len} bytes; maximum is {max} bytes")]
    PayloadTooLarge {
        /// The generated payload length.
        len: usize,
        /// The maximum accepted length.
        max: usize,
    },
    /// A shellcode label was not defined before assembly ended.
    #[error("shellcode label not found: {0}")]
    MissingLabel(&'static str),
    /// A shellcode label was defined more than once.
    #[error("shellcode label already defined: {0}")]
    DuplicateLabel(&'static str),
    /// A branch target is outside the reach of its instruction.
    #[error("branch to label {0} is out of range")]
    BranchOutOfRange(&'static str),
    /// An ADR target is not in the positive, word-aligned range.
    #[error("ADR target {0} is out of range")]
    AdrOutOfRange(&'static str),
    /// A literal pool entry is outside the 8-bit offset range.
    #[error("literal pool entry is out of range")]
    LiteralOutOfRange,
    /// Shellcode code must start at a halfword-aligned address.
    #[error("shellcode address 0x{0:08x} is not halfword aligned")]
    UnalignedShellcode(u32),
    /// An I/O operation failed.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// The HID layer returned an error.
    #[error(transparent)]
    Hid(#[from] hidapi::HidError),
}
