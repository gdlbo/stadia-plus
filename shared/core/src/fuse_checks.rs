//! Preflight and post-checks for the one-time FIELD_RETURN eFuse unlock.
//!
//! This module only *checks* controller state. It never burns a fuse and
//! contains no SDP exploit payload: burning the fuse is a desktop-only
//! step done from the Stadia+ desktop app (Android and web only check),
//! and this code decides whether attempting it would be
//! allowed, pointless (already unlocked), or unsafe to guess at.
//!
//! How the lock state is known at all: in NXP SDP (update) mode
//! (`1FC9:0135`) the boot ROM names itself after the fuse state —
//! `FR Blank RT Family` once FIELD_RETURN is burned, `SP Blank` /
//! `SE Blank RT Family` while secure boot is still on. Outside SDP (stock
//! or custom firmware, flashloader `15A2:0073`) the product string says
//! nothing about the fuse, so the state is [`UnlockState::Unknown`] there
//! rather than a guess. An SDP device whose product string matches neither
//! family is unknown too: a check that cannot tell must not report
//! "locked" (and a future burn step must not proceed on it).

/// NXP boot ROM in SDP / update mode. The only mode that reports the
/// FIELD_RETURN fuse state, via its product string.
pub const SDP_ID: (u16, u16) = (0x1FC9, 0x0135);
/// Flashloader loaded into RAM over SDP; says nothing about the fuse.
pub const FLASHLOADER_ID: (u16, u16) = (0x15A2, 0x0073);
/// Stock (or Stadia+) firmware running normally.
pub const STOCK_ID: (u16, u16) = (0x18D1, 0x9400);
/// Google bootloader mode, before SDP is entered.
pub const BOOTLOADER_ID: (u16, u16) = (0x18D1, 0x946B);

/// Serial prefixes that must never be unlocked: `91`–`94` are engineering
/// samples (only PVT units may be burned). The bundled stadiatool refuses
/// the same prefixes before flashing.
pub const FORBIDDEN_SERIAL_PREFIXES: [&str; 4] = ["91", "92", "93", "94"];

/// Minimum known battery level for an irreversible step. The install guide
/// already tells users to charge first; below this a known reading blocks,
/// while an unknown reading (SDP exposes no telemetry) only warns.
pub const MIN_BATTERY_PERCENT: u8 = 30;

/// Minimum known battery level to start flashing firmware. Flashing runs
/// over USB, so the cable supplies power, but a nearly empty battery can
/// still brown out if the cable is disturbed mid-write; charge past this
/// first. Lower than the unlock threshold: a failed flash is recoverable
/// through SDP, a failed fuse burn is not.
pub const MIN_FLASH_BATTERY_PERCENT: u8 = 10;

/// Battery verdict for starting a firmware flash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlashBatteryVerdict {
    /// Known level at or above [`MIN_FLASH_BATTERY_PERCENT`].
    Ok,
    /// Known level below the minimum: block and tell the user to charge.
    Low(u8),
    /// No reading (stock firmware, SDP, flashloader expose no telemetry).
    /// Warn but allow: SDP flashing is also the recovery path, and
    /// blocking it on an unreadable battery would brick recovery.
    Unknown,
}

/// Judge a battery reading for flashing. Pure: no I/O.
pub fn flash_battery_check(percent: Option<u8>) -> FlashBatteryVerdict {
    match percent {
        Some(percent) if percent >= MIN_FLASH_BATTERY_PERCENT => FlashBatteryVerdict::Ok,
        Some(percent) => FlashBatteryVerdict::Low(percent),
        None => FlashBatteryVerdict::Unknown,
    }
}

/// FIELD_RETURN fuse state as far as it can be known right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnlockState {
    /// `SP Blank` / `SE Blank` in SDP: secure boot on, fuse not burned.
    Locked,
    /// `FR Blank` / FIELD_RETURN in SDP: fuse burned, permanently unlocked.
    Unlocked,
    /// Not in SDP, or an SDP product string that matches neither family.
    Unknown,
}

impl UnlockState {
    /// Stable key for UI layers (`"locked"` / `"unlocked"` / `"unknown"`).
    pub fn key(self) -> &'static str {
        match self {
            Self::Locked => "locked",
            Self::Unlocked => "unlocked",
            Self::Unknown => "unknown",
        }
    }
}

/// Parse the lock state from an SDP product string.
///
/// Only call this for an SDP device: the same words elsewhere (a cached
/// Windows device name, say) do not prove anything. A string carrying both
/// families is contradictory and parses as unknown, never as unlocked.
pub fn unlock_state_from_product(product: Option<&str>) -> UnlockState {
    let text = product.unwrap_or_default().to_ascii_lowercase();
    let unlocked = text.contains("fr blank") || text.contains("field return");
    let locked = text.contains("sp blank") || text.contains("se blank");
    match (unlocked, locked) {
        (true, false) => UnlockState::Unlocked,
        (false, true) => UnlockState::Locked,
        _ => UnlockState::Unknown,
    }
}

/// Which USB identity the controller currently presents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    Sdp,
    Flashloader,
    Stock,
    Bootloader,
    Other,
}

pub fn device_kind(vendor_id: u16, product_id: u16) -> DeviceKind {
    match (vendor_id, product_id) {
        SDP_ID => DeviceKind::Sdp,
        FLASHLOADER_ID => DeviceKind::Flashloader,
        STOCK_ID => DeviceKind::Stock,
        BOOTLOADER_ID => DeviceKind::Bootloader,
        _ => DeviceKind::Other,
    }
}

/// One enumerated USB device, as much of it as the checks need. Platform
/// code (desktop HID, Android USB host, WebUSB) fills this in; everything
/// below is pure logic over it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedDevice {
    pub vendor_id: u16,
    pub product_id: u16,
    pub product_string: Option<String>,
    pub serial_number: Option<String>,
}

impl ObservedDevice {
    pub fn kind(&self) -> DeviceKind {
        device_kind(self.vendor_id, self.product_id)
    }

    /// Fuse state, known only in SDP mode.
    pub fn unlock_state(&self) -> UnlockState {
        if self.kind() == DeviceKind::Sdp {
            unlock_state_from_product(self.product_string.as_deref())
        } else {
            UnlockState::Unknown
        }
    }
}

/// Whether a serial number may be unlocked at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SerialVerdict {
    /// Prefix is present and not an engineering-sample prefix.
    Allowed,
    /// `91`–`94` engineering sample: never burn.
    Forbidden,
    /// Missing, too short, or not starting with two digits: cannot verify,
    /// so a burn step must fail closed instead of assuming a PVT unit.
    Unknown,
}

pub fn classify_serial(serial: Option<&str>) -> SerialVerdict {
    let serial = serial.unwrap_or_default().trim();
    let prefix = serial.get(..2).unwrap_or_default();
    if prefix.len() != 2 || !prefix.bytes().all(|b| b.is_ascii_digit()) {
        return SerialVerdict::Unknown;
    }
    if FORBIDDEN_SERIAL_PREFIXES.contains(&prefix) {
        SerialVerdict::Forbidden
    } else {
        SerialVerdict::Allowed
    }
}

/// One preflight check and how it came out. UI layers localize by `id`;
/// `detail` carries the raw value behind the verdict (product string,
/// serial prefix, battery percent) when there is one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckId {
    /// Controller is present in SDP mode (`1FC9:0135`).
    InSdpMode,
    /// Fuse state could be read and is not already unlocked.
    LockState,
    /// Serial is readable and not a `91`–`94` engineering sample.
    Serial,
    /// Battery is known-good, or at least not known-low.
    Battery,
    /// The user confirmed the burn is one-time and irreversible.
    IrreversibilityAcknowledged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStatus {
    Pass,
    /// Proceeding is not blocked, but the user should see this first.
    Warn,
    /// Blocks any burn attempt.
    Fail,
    /// Meaningless in the current state (e.g. serial of an already
    /// unlocked controller).
    NotApplicable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub id: CheckId,
    pub status: CheckStatus,
    pub detail: Option<String>,
}

impl Check {
    fn new(id: CheckId, status: CheckStatus, detail: Option<String>) -> Self {
        Self { id, status, detail }
    }
}

/// Overall answer of the preflight: what a burn step may do next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreflightVerdict {
    /// Locked, every check passes (warnings allowed): a burn may be
    /// attempted by whatever performs it. This module never does.
    Ready,
    /// `FR Blank`: fuse already burned, skip the unlock entirely.
    AlreadyUnlocked,
    /// At least one check failed: do not burn.
    Blocked,
    /// No controller, or not in SDP: the fuse state cannot be read yet.
    NotInSdpMode,
}

impl PreflightVerdict {
    pub fn key(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::AlreadyUnlocked => "already_unlocked",
            Self::Blocked => "blocked",
            Self::NotInSdpMode => "not_in_sdp",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreflightReport {
    pub state: UnlockState,
    pub verdict: PreflightVerdict,
    pub checks: Vec<Check>,
}

impl PreflightReport {
    pub fn check(&self, id: CheckId) -> Option<&Check> {
        self.checks.iter().find(|check| check.id == id)
    }
}

/// Everything the preflight needs, gathered by the platform layer.
///
/// `serial_number` is separate from the SDP device because SDP may not
/// expose one: callers should pass the serial read earlier from the same
/// controller in stock/custom mode (or entered from the label), and `None`
/// when it was never read — the serial check then fails closed.
/// `battery_percent` / `charging` likewise come from the last telemetry
/// reading before SDP; SDP itself reports neither.
#[derive(Debug, Clone, Default)]
pub struct PreflightInput {
    pub device: Option<ObservedDevice>,
    pub serial_number: Option<String>,
    pub battery_percent: Option<u8>,
    pub charging: Option<bool>,
    pub irreversibility_acknowledged: bool,
}

/// Run every pre-burn check. Pure: no I/O, no fuse access.
pub fn preflight(input: &PreflightInput) -> PreflightReport {
    let state = input
        .device
        .as_ref()
        .map_or(UnlockState::Unknown, ObservedDevice::unlock_state);
    let in_sdp = input
        .device
        .as_ref()
        .is_some_and(|device| device.kind() == DeviceKind::Sdp);

    let mut checks = Vec::with_capacity(5);
    checks.push(Check::new(
        CheckId::InSdpMode,
        if in_sdp {
            CheckStatus::Pass
        } else {
            CheckStatus::Fail
        },
        input
            .device
            .as_ref()
            .map(|d| format!("{:04X}:{:04X}", d.vendor_id, d.product_id)),
    ));

    checks.push(Check::new(
        CheckId::LockState,
        match state {
            UnlockState::Locked => CheckStatus::Pass,
            // Not a failure: there is simply nothing left to burn.
            UnlockState::Unlocked => CheckStatus::NotApplicable,
            UnlockState::Unknown => CheckStatus::Fail,
        },
        input
            .device
            .as_ref()
            .and_then(|d| d.product_string.clone()),
    ));

    // The serial guard only matters for a burn that could still happen.
    let serial = input
        .serial_number
        .as_deref()
        .or_else(|| {
            input
                .device
                .as_ref()
                .and_then(|d| d.serial_number.as_deref())
        });
    checks.push(Check::new(
        CheckId::Serial,
        match (state, classify_serial(serial)) {
            (UnlockState::Unlocked, _) => CheckStatus::NotApplicable,
            (_, SerialVerdict::Allowed) => CheckStatus::Pass,
            (_, SerialVerdict::Forbidden | SerialVerdict::Unknown) => CheckStatus::Fail,
        },
        serial.map(|s| s.trim().chars().take(2).collect()),
    ));

    checks.push(Check::new(
        CheckId::Battery,
        match (state, input.battery_percent, input.charging) {
            (UnlockState::Unlocked, _, _) => CheckStatus::NotApplicable,
            (_, Some(percent), _) if percent >= MIN_BATTERY_PERCENT => CheckStatus::Pass,
            // Known-low but on USB power: warn, the cable is the supply
            // during SDP anyway; known-low on battery alone blocks.
            (_, Some(_), Some(true)) => CheckStatus::Warn,
            (_, Some(_), _) => CheckStatus::Fail,
            // SDP exposes no telemetry, so unknown is the normal case
            // here: warn to charge first instead of blocking every check.
            (_, None, _) => CheckStatus::Warn,
        },
        input.battery_percent.map(|percent| percent.to_string()),
    ));

    checks.push(Check::new(
        CheckId::IrreversibilityAcknowledged,
        match (state, input.irreversibility_acknowledged) {
            (UnlockState::Unlocked, _) => CheckStatus::NotApplicable,
            (_, true) => CheckStatus::Pass,
            (_, false) => CheckStatus::Fail,
        },
        None,
    ));

    let verdict = if !in_sdp {
        PreflightVerdict::NotInSdpMode
    } else if state == UnlockState::Unlocked {
        PreflightVerdict::AlreadyUnlocked
    } else if checks.iter().any(|c| c.status == CheckStatus::Fail) {
        PreflightVerdict::Blocked
    } else {
        PreflightVerdict::Ready
    };

    PreflightReport {
        state,
        verdict,
        checks,
    }
}

/// Result of re-checking the controller after the desktop unlock step ran
/// (or after any reconnect where the user expects the state to have
/// changed). Confirmation is only ever the `FR Blank` product string in
/// SDP — a controller that boots custom firmware afterwards is supporting
/// evidence, not the check itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostCheck {
    /// Back in SDP as `FR Blank`: unlock confirmed, nothing more to do.
    ConfirmedUnlocked,
    /// Back in SDP still `SP/SE Blank`: the burn did not take; the
    /// desktop unlock step may be retried, nothing was damaged by checking.
    StillLocked,
    /// In SDP but the product string matches neither family.
    UnknownState,
    /// Not seen in SDP (absent, stock/custom, flashloader): re-enter SDP
    /// to verify. SDP survives a USB replug and ends only when power is
    /// removed, so a missing device usually means it powered off.
    NotReconnectedInSdp,
    /// A different serial than before the attempt: whatever this
    /// controller reports says nothing about the one that was unlocked.
    DifferentController,
}

impl PostCheck {
    pub fn key(self) -> &'static str {
        match self {
            Self::ConfirmedUnlocked => "confirmed_unlocked",
            Self::StillLocked => "still_locked",
            Self::UnknownState => "unknown",
            Self::NotReconnectedInSdp => "not_reconnected",
            Self::DifferentController => "different_controller",
        }
    }
}

/// Compare the controller seen before the attempt with the one seen after.
/// Serials are compared only when both are known; an unreadable serial on
/// either side does not block confirmation by product string.
pub fn post_check(
    serial_before: Option<&str>,
    after: Option<&ObservedDevice>,
) -> PostCheck {
    let Some(after) = after else {
        return PostCheck::NotReconnectedInSdp;
    };
    if let (Some(before), Some(now)) = (
        serial_before.map(str::trim).filter(|s| !s.is_empty()),
        after
            .serial_number
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
    ) {
        if before != now {
            return PostCheck::DifferentController;
        }
    }
    if after.kind() != DeviceKind::Sdp {
        return PostCheck::NotReconnectedInSdp;
    }
    match after.unlock_state() {
        UnlockState::Unlocked => PostCheck::ConfirmedUnlocked,
        UnlockState::Locked => PostCheck::StillLocked,
        UnlockState::Unknown => PostCheck::UnknownState,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flash_battery_threshold() {
        assert_eq!(flash_battery_check(Some(100)), FlashBatteryVerdict::Ok);
        assert_eq!(
            flash_battery_check(Some(MIN_FLASH_BATTERY_PERCENT)),
            FlashBatteryVerdict::Ok
        );
        assert_eq!(
            flash_battery_check(Some(MIN_FLASH_BATTERY_PERCENT - 1)),
            FlashBatteryVerdict::Low(MIN_FLASH_BATTERY_PERCENT - 1)
        );
        assert_eq!(flash_battery_check(Some(0)), FlashBatteryVerdict::Low(0));
        assert_eq!(flash_battery_check(None), FlashBatteryVerdict::Unknown);
    }
}
