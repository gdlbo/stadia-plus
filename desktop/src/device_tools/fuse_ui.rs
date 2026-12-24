use stadia_core::fuse_checks::{
    classify_serial, post_check, preflight, CheckId, CheckStatus, ObservedDevice, PostCheck,
    PreflightInput, PreflightReport, PreflightVerdict, SerialVerdict, UnlockState,
    MIN_BATTERY_PERCENT, STOCK_ID,
};

use crate::i18n::{t, tf};

use super::super::UnlockCheckItem;
use super::post;
use super::worker::Worker;

impl Worker {
    /// A different serial means a different controller: an earlier
    /// irreversibility confirmation must not carry over to it.
    pub(super) fn remember_fuse_serial(&mut self, serial: String) {
        if self.fuse_serial.as_deref() != Some(serial.as_str()) {
            self.fuse_serial = Some(serial);
            self.fuse_acknowledged = false;
            // A confirmed unlock belongs to the previous controller; a
            // different serial starts with no result to show.
            if self.fuse_post_check == Some(PostCheck::ConfirmedUnlocked) {
                self.fuse_post_check = None;
            }
        }
    }

    /// Recompute and publish the FIELD_RETURN unlock checklist. Also the
    /// post-check: a controller that was locked/unknown and now reports
    /// FR Blank in SDP (after the desktop unlock step and a reconnect)
    /// is announced once, as confirmed by the product string.
    pub(super) fn publish_fuse_checks(&mut self) {
        let report = preflight(&PreflightInput {
            device: self.fuse_device.clone(),
            serial_number: self.fuse_serial.clone(),
            battery_percent: self.fuse_battery_percent,
            charging: self.fuse_charging,
            irreversibility_acknowledged: self.fuse_acknowledged,
        });
        if self.fuse_state == UnlockState::Locked && report.state == UnlockState::Unlocked {
            // Against the pre-unlock baseline, not the current serial:
            // a different FR Blank controller must not confirm this one.
            let serial_before = self
                .fuse_serial_before
                .as_deref()
                .or(self.fuse_serial.as_deref());
            if post_check(serial_before, self.fuse_device.as_ref()) == PostCheck::ConfirmedUnlocked
            {
                let text = t("Unlock confirmed: the controller now reports FR Blank in update mode. No further unlock is needed");
                self.log(text.clone());
                self.status(text);
            }
        }
        if report.state != UnlockState::Locked && report.state != UnlockState::Unknown {
            // Nothing left to confirm for this state; the next locked
            // controller starts unconfirmed.
            self.fuse_acknowledged = false;
        }
        self.fuse_state = report.state;
        if matches!(report.state, UnlockState::Locked | UnlockState::Unknown)
            && self.fuse_serial.is_some()
        {
            self.fuse_serial_before = self.fuse_serial.clone();
        }
        let text = fuse_checks_text(&report, self.fuse_serial.as_deref());
        let items = fuse_check_items(&report, self.fuse_serial.as_deref());
        let verdict = report.verdict.key();
        let acknowledged = self.fuse_acknowledged;
        let post_text = self
            .fuse_post_check
            .map(fuse_post_check_text)
            .unwrap_or_default();
        let post_key = self.fuse_post_check.map_or("", PostCheck::key);
        // The post-check verdict is part of the published state: a result
        // press must repaint even when the checklist itself is unchanged.
        let published = format!("{text}\u{1}{verdict}\u{1}{post_key}");
        if published == self.fuse_published {
            // Still republish the confirmation flag: it can change
            // without the checklist text changing (already unlocked).
            post(&self.weak, move |ui| {
                ui.set_unlock_acknowledged(acknowledged)
            });
            return;
        }
        self.fuse_published = published;
        post(&self.weak, move |ui| {
            ui.set_unlock_checks(text.into());
            ui.set_unlock_check_items(slint::ModelRc::new(slint::VecModel::from(items)));
            ui.set_unlock_verdict(verdict.into());
            ui.set_unlock_acknowledged(acknowledged);
            ui.set_unlock_post_check(post_text.into());
            ui.set_unlock_post_verdict(post_key.into());
        });
    }

    /// Burn the FIELD_RETURN eFuse through the embedded `stadia-unlock`
    /// crate. The gate is re-evaluated here, not trusted from the UI: a
    /// controller in SDP is probed fresh, the preflight must report
    /// `Ready`, and the irreversibility acknowledgement must be set.
    pub(super) fn burn_fuse(&mut self) {
        if self.session.is_some() {
            let message = t(
                "The controller is running custom firmware: put it into update mode (SDP) first",
            );
            self.log(message.clone());
            self.status(message.clone());
            self.notify_error(message);
            return;
        }
        self.refresh_firmware_mode();
        let report = preflight(&PreflightInput {
            device: self.fuse_device.clone(),
            serial_number: self.fuse_serial.clone(),
            battery_percent: self.fuse_battery_percent,
            charging: self.fuse_charging,
            irreversibility_acknowledged: self.fuse_acknowledged,
        });
        if report.verdict != PreflightVerdict::Ready {
            let message = t("Unlock blocked: the checks above must pass first");
            self.log(message.clone());
            self.status(message.clone());
            self.notify_error(message);
            return;
        }

        use stadia_unlock::payload::Mode;
        use stadia_unlock::transport::{HidTransport, Transport};

        let payload = match stadia_unlock::build_payload(&stadia_unlock::RT1060, Mode::FieldReturn)
        {
            Ok(payload) => payload,
            Err(error) => {
                let message = tf("Unlock failed: {}", &[&error.to_string()]);
                self.log(message.clone());
                self.status(message.clone());
                self.notify_error(message);
                return;
            }
        };

        self.status_key("Burning FIELD_RETURN eFuse…");
        self.log(t("Burning FIELD_RETURN eFuse…"));
        // hidapi enumeration/opening is not safe across threads on Windows.
        let opened = {
            let _guard = crate::HID_ENUM_LOCK
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            HidTransport::open()
        };
        let mut transport = match opened {
            Ok(transport) => transport,
            Err(error) => {
                let message = tf("Unlock failed: {}", &[&error.to_string()]);
                self.log(message.clone());
                self.status(message.clone());
                self.notify_error(message);
                return;
            }
        };
        // A short count or an error here does not prove the burn failed: the
        // device resets as soon as the fuse blows, and the write can lose the
        // controller mid-transfer. The result check confirms FR Blank either
        // way, so report an unconfirmed write instead of a hard failure.
        let message = match transport.write(payload.bytes()) {
            Ok(written) if written == payload.len() => t(
                "Unlock written: the controller is restarting into update mode (SDP). Check the result after it reconnects",
            ),
            Ok(written) => tf(
                "Unlock result unconfirmed: sent {} of {} payload bytes. The controller may already be restarting — press Check the result",
                &[&written, &payload.len()],
            ),
            Err(error) => tf(
                "Unlock result unconfirmed: {}. The controller may already be restarting — press Check the result",
                &[&error.to_string()],
            ),
        };
        self.log(message.clone());
        self.status(message.clone());
        self.notify(message);
        self.fuse_published.clear();
        self.publish_fuse_checks();
    }

    /// "Check the result": force a fresh probe instead of trusting the
    /// periodic one, then judge it against the serial captured before
    /// the desktop unlock step ran. A running-firmware session is by
    /// definition not in SDP, so it reports not-reconnected (or a
    /// different controller) without disturbing the session's mode.
    pub(super) fn check_fuse_result(&mut self) {
        let serial_before = self
            .fuse_serial_before
            .clone()
            .or_else(|| self.fuse_serial.clone());
        let observed = if let Some(session) = &self.session {
            Some(ObservedDevice {
                vendor_id: STOCK_ID.0,
                product_id: STOCK_ID.1,
                product_string: None,
                serial_number: session.transport.serial().map(str::to_owned),
            })
        } else {
            self.refresh_firmware_mode();
            self.fuse_device.clone()
        };
        let verdict = post_check(serial_before.as_deref(), observed.as_ref());
        self.fuse_post_check = Some(verdict);
        let text = fuse_post_check_text(verdict);
        self.log(text.clone());
        self.status(text);
        self.fuse_published.clear();
        self.publish_fuse_checks();
    }
}

pub(super) fn fuse_checks_text(report: &PreflightReport, serial: Option<&str>) -> String {
    let mut lines = vec![match report.verdict {
        PreflightVerdict::Ready => {
            t("Ready to unlock from this desktop app: every check passes. Burning the fuse is a desktop-only step")
        }
        PreflightVerdict::AlreadyUnlocked => {
            t("Already unlocked (FR Blank): no unlock needed, do not burn again")
        }
        PreflightVerdict::Blocked => {
            t("Not ready to unlock: fix the failed checks below first")
        }
        PreflightVerdict::NotInSdpMode => {
            t("Unlock state unknown: enter SDP update mode to check it")
        }
    }];
    for check in &report.checks {
        if check.status == CheckStatus::NotApplicable {
            continue;
        }
        let mark = match check.status {
            CheckStatus::Pass => "OK",
            CheckStatus::Warn => "!",
            CheckStatus::Fail => "X",
            CheckStatus::NotApplicable => "-",
        };
        let detail = check.detail.as_deref().unwrap_or_default();
        let text = match (check.id, check.status) {
            (CheckId::InSdpMode, CheckStatus::Pass) => {
                t("Update mode (SDP 1FC9:0135) detected")
            }
            (CheckId::InSdpMode, _) => {
                t("Not in update mode (SDP 1FC9:0135): the lock state cannot be read yet")
            }
            (CheckId::LockState, CheckStatus::Pass) => {
                t("Locked (SP/SE Blank): secure boot is on")
            }
            (CheckId::LockState, _) if report.state == UnlockState::Unknown => {
                t("Lock state unknown: the SDP name matches neither SP/SE Blank nor FR Blank")
            }
            (CheckId::LockState, _) => {
                t("Unlocked (FR Blank): FIELD_RETURN is already burned")
            }
            (CheckId::Serial, CheckStatus::Pass) => tf(
                "Serial prefix {} is not an engineering sample (91–94)",
                &[&detail],
            ),
            (CheckId::Serial, _) if classify_serial(serial) == SerialVerdict::Forbidden => tf(
                "Serial prefix {} is an engineering sample (91–94): never unlock this controller",
                &[&detail],
            ),
            (CheckId::Serial, _) => {
                t("Serial could not be read: check the label — 91–94 engineering samples must never be unlocked")
            }
            (CheckId::Battery, CheckStatus::Pass) => {
                tf("Battery {}%", &[&detail])
            }
            (CheckId::Battery, CheckStatus::Warn) if !detail.is_empty() => tf(
                "Battery {}% but charging: keep the USB cable connected",
                &[&detail],
            ),
            (CheckId::Battery, CheckStatus::Warn) => {
                t("Battery level unknown in update mode: charge the controller before unlocking")
            }
            (CheckId::Battery, _) => tf(
                "Battery {}% is below {}%: charge the controller before unlocking",
                &[&detail, &MIN_BATTERY_PERCENT],
            ),
            (CheckId::IrreversibilityAcknowledged, CheckStatus::Pass) => {
                t("Irreversibility confirmed")
            }
            (CheckId::IrreversibilityAcknowledged, _) => {
                t("Confirm below that the unlock is one-time and irreversible")
            }
        };
        lines.push(format!("{mark} {text}"));
    }
    lines.join("\n")
}

/// Structured checklist items for icon rendering in the UI (avoids missing
/// box-drawing glyphs in system fonts).
pub(super) fn fuse_check_items(
    report: &PreflightReport,
    serial: Option<&str>,
) -> Vec<UnlockCheckItem> {
    let mut items = Vec::new();
    for check in &report.checks {
        if check.status == CheckStatus::NotApplicable {
            continue;
        }
        let status = match check.status {
            CheckStatus::Pass => 0,
            CheckStatus::Warn => 1,
            CheckStatus::Fail => 2,
            CheckStatus::NotApplicable => continue,
        };
        let detail = check.detail.as_deref().unwrap_or_default();
        let text = match (check.id, check.status) {
            (CheckId::InSdpMode, CheckStatus::Pass) => {
                t("Update mode (SDP 1FC9:0135) detected")
            }
            (CheckId::InSdpMode, _) => {
                t("Not in update mode (SDP 1FC9:0135): the lock state cannot be read yet")
            }
            (CheckId::LockState, CheckStatus::Pass) => {
                t("Locked (SP/SE Blank): secure boot is on")
            }
            (CheckId::LockState, _) if report.state == UnlockState::Unknown => {
                t("Lock state unknown: the SDP name matches neither SP/SE Blank nor FR Blank")
            }
            (CheckId::LockState, _) => {
                t("Unlocked (FR Blank): FIELD_RETURN is already burned")
            }
            (CheckId::Serial, CheckStatus::Pass) => tf(
                "Serial prefix {} is not an engineering sample (91–94)",
                &[&detail],
            ),
            (CheckId::Serial, _) if classify_serial(serial) == SerialVerdict::Forbidden => tf(
                "Serial prefix {} is an engineering sample (91–94): never unlock this controller",
                &[&detail],
            ),
            (CheckId::Serial, _) => {
                t("Serial could not be read: check the label — 91–94 engineering samples must never be unlocked")
            }
            (CheckId::Battery, CheckStatus::Pass) => tf("Battery {}%", &[&detail]),
            (CheckId::Battery, CheckStatus::Warn) if !detail.is_empty() => tf(
                "Battery {}% but charging: keep the USB cable connected",
                &[&detail],
            ),
            (CheckId::Battery, CheckStatus::Warn) => {
                t("Battery level unknown in update mode: charge the controller before unlocking")
            }
            (CheckId::Battery, _) => tf(
                "Battery {}% is below {}%: charge the controller before unlocking",
                &[&detail, &MIN_BATTERY_PERCENT],
            ),
            (CheckId::IrreversibilityAcknowledged, CheckStatus::Pass) => {
                t("Irreversibility confirmed")
            }
            (CheckId::IrreversibilityAcknowledged, _) => {
                t("Confirm below that the unlock is one-time and irreversible")
            }
        };
        items.push(UnlockCheckItem {
            status,
            text: text.into(),
        });
    }
    items
}

/// Only `FR Blank` in SDP confirms the unlock.
pub(super) fn fuse_post_check_text(verdict: PostCheck) -> String {
    match verdict {
        PostCheck::ConfirmedUnlocked => t(
            "Unlock confirmed: the controller now reports FR Blank in update mode. No further unlock is needed",
        ),
        PostCheck::StillLocked => t(
            "Still locked: the controller reports SP/SE Blank in update mode, so the unlock did not take. You can retry the desktop unlock step; checking damaged nothing",
        ),
        PostCheck::UnknownState => t(
            "Result unknown: the controller is in update mode, but its name matches neither SP/SE Blank nor FR Blank. Power it off fully, re-enter update mode, and check again",
        ),
        PostCheck::NotReconnectedInSdp => t(
            "Not reconnected in update mode: no controller was found in SDP. Reconnect the same controller in update mode (SDP), then check again",
        ),
        PostCheck::DifferentController => t(
            "Different controller: the serial number does not match the controller checked before the unlock, so this result says nothing about it. Reconnect the original controller in update mode and check again",
        ),
    }
}
