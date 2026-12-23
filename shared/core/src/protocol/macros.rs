//! Button macros (firmware `macro.h`): 4 slots of up to 32 steps. The
//! slot image below is the NVM record itself, CRC included, transferred
//! in chunks with [`super::OP_GET_MACRO`]/[`super::OP_SET_MACRO`].

pub const MACRO_SLOTS: usize = 4;
pub const MACRO_MAX_STEPS: usize = 32;
pub const MACRO_STEP_BYTES: usize = 10;
pub const MACRO_SLOT_BYTES: usize = 8 + MACRO_MAX_STEPS * MACRO_STEP_BYTES + 4;
pub const MACRO_VERSION: u8 = 1;
/// Canonical buttons in a macro mask (the remap order).
pub const MACRO_BUTTONS: usize = 17;
/// Stadia and Assistant: their chords belong to controller gestures, so
/// they cannot trigger or appear in a macro.
pub const MACRO_FORBIDDEN_BITS: u32 = (1 << 10) | (1 << 16);

/// One macro step: buttons held, stick and trigger positions as
/// percentages (sticks -100..100, triggers 0..100), for `duration_ms`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MacroStep {
    pub buttons: u32,
    pub lx: i8,
    pub ly: i8,
    pub rx: i8,
    pub ry: i8,
    pub lt: u8,
    pub rt: u8,
    pub duration_ms: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MacroSlot {
    pub enabled: bool,
    pub trigger: u32,
    pub steps: Vec<MacroStep>,
}

fn macro_crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}

impl MacroSlot {
    /// Same rules as the firmware's `macro_slot_valid` (without the CRC,
    /// which only the stored image carries).
    pub fn valid(&self) -> bool {
        if self.steps.len() > MACRO_MAX_STEPS {
            return false;
        }
        let mask_ok =
            |mask: u32| mask & !((1 << MACRO_BUTTONS) - 1) == 0 && mask & MACRO_FORBIDDEN_BITS == 0;
        if !mask_ok(self.trigger) || (!self.steps.is_empty() && self.trigger == 0) {
            return false;
        }
        let mut total_ms = 0u32;
        for step in &self.steps {
            if !mask_ok(step.buttons)
                || [step.lx, step.ly, step.rx, step.ry]
                    .iter()
                    .any(|&v| !(-100..=100).contains(&v))
                || step.lt > 100
                || step.rt > 100
                || step.duration_ms == 0
                || step.duration_ms % 10 != 0
                || step.duration_ms > 2550
            {
                return false;
            }
            total_ms += u32::from(step.duration_ms);
        }
        total_ms <= 30_000
    }

    /// The stored slot image: header, 32 step slots (unused zeroed), CRC.
    pub fn encode(&self) -> [u8; MACRO_SLOT_BYTES] {
        let mut image = [0u8; MACRO_SLOT_BYTES];
        image[0] = MACRO_VERSION;
        image[1] = self.steps.len() as u8;
        image[2..5].copy_from_slice(&self.trigger.to_le_bytes()[..3]);
        image[5] = u8::from(self.enabled);
        for (i, step) in self.steps.iter().enumerate() {
            let at = 8 + i * MACRO_STEP_BYTES;
            image[at..at + 3].copy_from_slice(&step.buttons.to_le_bytes()[..3]);
            image[at + 3] = step.lx as u8;
            image[at + 4] = step.ly as u8;
            image[at + 5] = step.rx as u8;
            image[at + 6] = step.ry as u8;
            image[at + 7] = step.lt;
            image[at + 8] = step.rt;
            image[at + 9] = (step.duration_ms / 10) as u8;
        }
        let crc = macro_crc32(&image[..MACRO_SLOT_BYTES - 4]);
        image[MACRO_SLOT_BYTES - 4..].copy_from_slice(&crc.to_le_bytes());
        image
    }

    /// Parse a stored slot image. A slot with a bad CRC or version reads
    /// as empty, matching the firmware.
    pub fn decode(image: &[u8]) -> Option<Self> {
        if image.len() != MACRO_SLOT_BYTES
            || image[0] != MACRO_VERSION
            || image[5] & !1 != 0
            || image[6] != 0
            || image[7] != 0
        {
            return None;
        }
        let stored = u32::from_le_bytes(image[MACRO_SLOT_BYTES - 4..].try_into().ok()?);
        if stored != macro_crc32(&image[..MACRO_SLOT_BYTES - 4]) {
            return None;
        }
        let count = usize::from(image[1]);
        if count > MACRO_MAX_STEPS {
            return None;
        }
        let mask = |at: usize| {
            u32::from(image[at]) | u32::from(image[at + 1]) << 8 | u32::from(image[at + 2]) << 16
        };
        let steps = (0..count)
            .map(|i| {
                let at = 8 + i * MACRO_STEP_BYTES;
                MacroStep {
                    buttons: mask(at),
                    lx: image[at + 3] as i8,
                    ly: image[at + 4] as i8,
                    rx: image[at + 5] as i8,
                    ry: image[at + 6] as i8,
                    lt: image[at + 7],
                    rt: image[at + 8],
                    duration_ms: u16::from(image[at + 9]) * 10,
                }
            })
            .collect();
        let slot = Self {
            enabled: image[5] & 1 != 0,
            trigger: mask(2),
            steps,
        };
        slot.valid().then_some(slot)
    }
}

/// Payloads of [`super::OP_SET_MACRO`] staging `image` into `slot`: chunks of at
/// most 52 bytes, the last one flagged as the commit.
pub fn macro_write_payloads(slot: u8, image: &[u8; MACRO_SLOT_BYTES]) -> Vec<Vec<u8>> {
    let mut payloads = Vec::new();
    let mut offset = 0usize;
    loop {
        let chunk = (MACRO_SLOT_BYTES - offset).min(52);
        let last = offset + chunk == MACRO_SLOT_BYTES;
        let mut payload = vec![slot, offset as u8, (offset >> 8) as u8, u8::from(last)];
        payload.extend_from_slice(&image[offset..offset + chunk]);
        payloads.push(payload);
        offset += chunk;
        if last {
            return payloads;
        }
    }
}
