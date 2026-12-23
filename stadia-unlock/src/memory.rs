//! A byte buffer that maps offsets to addresses on the target device.

use crate::error::Error;

/// A memory image with a fixed base address on the target device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetMemory {
    base: u32,
    bytes: Vec<u8>,
}

impl TargetMemory {
    /// Create an empty image at `base`.
    pub fn new(base: u32) -> Self {
        Self {
            base,
            bytes: Vec::new(),
        }
    }

    /// Return the base address of the image.
    pub fn base(&self) -> u32 {
        self.base
    }

    /// Return the image bytes.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Consume the image and return its bytes.
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    /// Write `data` at `offset` from the base address.
    ///
    /// The buffer grows with zero bytes when `data` extends past its end.
    pub fn place_relative(&mut self, offset: usize, data: &[u8]) -> Result<(), Error> {
        let end = offset
            .checked_add(data.len())
            .ok_or(Error::AddressOverflow)?;
        if self.bytes.len() < end {
            self.bytes.resize(end, 0);
        }
        self.bytes[offset..end].copy_from_slice(data);
        Ok(())
    }

    /// Write `data` at an absolute target address.
    pub fn place_absolute(&mut self, addr: u32, data: &[u8]) -> Result<(), Error> {
        let offset = self.rel_from_abs(addr)?;
        let offset = usize::try_from(offset).map_err(|_| Error::AddressOverflow)?;
        self.place_relative(offset, data)
    }

    /// Convert an offset from the base address to an absolute address.
    pub fn abs_from_rel(&self, offset: usize) -> Result<u32, Error> {
        let offset = u32::try_from(offset).map_err(|_| Error::AddressOverflow)?;
        self.base.checked_add(offset).ok_or(Error::AddressOverflow)
    }

    /// Convert an absolute address to an offset from the base address.
    pub fn rel_from_abs(&self, addr: u32) -> Result<u32, Error> {
        addr.checked_sub(self.base).ok_or(Error::AddressBeforeBase {
            addr,
            base: self.base,
        })
    }

    /// Reserve `size` bytes with the requested alignment.
    ///
    /// The allocation returns its aligned address. The buffer includes all
    /// alignment padding.
    pub fn allocate(&mut self, size: usize, align: usize) -> Result<u32, Error> {
        if align == 0 || !align.is_power_of_two() {
            return Err(Error::InvalidAlignment(align));
        }

        let mut addr = self.abs_from_rel(self.bytes.len())?;
        let mut padded_size = size;

        if align != 1 {
            let align32 = u32::try_from(align).map_err(|_| Error::InvalidAlignment(align))?;
            let remainder = addr % align32;
            if remainder != 0 {
                let padding = align32 - remainder;
                addr = addr.checked_add(padding).ok_or(Error::AddressOverflow)?;
                padded_size = padded_size
                    .checked_add(padding as usize)
                    .ok_or(Error::AddressOverflow)?;
            }
        }

        let new_len = self
            .bytes
            .len()
            .checked_add(padded_size)
            .ok_or(Error::AddressOverflow)?;
        self.bytes.resize(new_len, 0);
        Ok(addr)
    }

    /// Format the image as a hexadecimal dump.
    ///
    /// Each line starts with the aligned address and contains up to 16 bytes.
    pub fn dump(&self) -> String {
        const ALIGNMENT: u32 = 16;
        if self.bytes.is_empty() {
            return String::new();
        }

        let start = self.base & !(ALIGNMENT - 1);
        let end = self
            .base
            .saturating_add(u32::try_from(self.bytes.len()).unwrap_or(u32::MAX));
        let mut output = String::new();
        let mut addr = start;

        while addr < end {
            use std::fmt::Write as _;
            let _ = write!(output, "{addr:08x}: ");

            let offset_start = addr as i64 - self.base as i64;
            let offset_end = offset_start + ALIGNMENT as i64;
            let mut slice_start = offset_start;
            if slice_start < 0 {
                for _ in 0..(-slice_start) {
                    output.push_str("   ");
                }
                slice_start = 0;
            }

            let from = usize::try_from(slice_start).unwrap_or(usize::MAX);
            let to = usize::try_from(offset_end.max(0)).unwrap_or(0);
            let from = from.min(self.bytes.len());
            let to = to.min(self.bytes.len());

            if from < to {
                for (index, byte) in self.bytes[from..to].iter().enumerate() {
                    if index != 0 {
                        output.push(' ');
                    }
                    let _ = write!(output, "{byte:02x}");
                }
            }
            output.push('\n');
            addr = addr.saturating_add(ALIGNMENT);
        }

        output
    }
}
