use crate::host_log::{clear_host_log, read_host_log};
use crate::i18n::{t, tf};
use crate::protocol::*;

use super::worker::Worker;
use super::{post, tuning_model};

impl Worker {
    pub(super) fn sync_macro_draft(&mut self) {
        if let Some(slots) = self
            .session
            .as_ref()
            .and_then(|session| session.macros.as_ref())
        {
            self.macro_draft = slots[usize::from(self.macro_slot)].clone();
        }
    }

    pub(super) fn tune(&mut self, changes: &[(u8, u8)]) {
        let result = self
            .session
            .as_mut()
            .ok_or_else(|| t("Connect a controller first"))
            .and_then(|session| session.tune(changes));
        if let Some(session) = &mut self.session {
            session.unapplied_edit = result.is_err();
            if result.is_err() {
                session.read_tuning();
            }
        }
        self.publish_tuning();
        match result {
            Ok(()) => self.status(t("Changes applied. Save settings to keep them")),
            Err(err) => {
                self.log(format!("Live setting: {err}"));
                self.status(err);
            }
        }
    }

    pub(super) fn range_capturing(&self) -> bool {
        self.session
            .as_ref()
            .and_then(|session| session.telemetry)
            .is_some_and(|telemetry| telemetry.range == 1)
    }

    pub(super) fn publish_tuning(&self) {
        let Some(session) = &self.session else {
            return;
        };
        let len = session.record_len();
        let confirmed = session.tuning;
        post(&self.weak, move |ui| {
            ui.set_tools_settings(tuning_model(
                confirmed.as_ref().map(|record| &record[..len]),
            ))
        });
    }

    /// Preset or import: every key but the global LED level.
    pub(super) fn apply_record(&mut self, record: [u8; RECORD_LEN]) {
        let Some(session) = &self.session else {
            return;
        };
        let (Some(current), len) = (session.tuning, session.record_len()) else {
            return;
        };
        let changes: Vec<(u8, u8)> = (1..len)
            .filter(|&index| record[index] != current[index])
            .map(|index| (index as u8, record[index]))
            .collect();
        if changes.is_empty() {
            self.notify(t("These settings are already applied"));
            return;
        }
        self.tune(&changes);
        if self
            .session
            .as_ref()
            .is_some_and(|session| !session.unapplied_edit)
        {
            self.notify(t("Settings applied · Save to keep them"));
        }
    }

    pub(super) fn copy_to_profile(&mut self, target: u8) {
        let result = self
            .session
            .as_ref()
            .ok_or_else(|| t("Connect a controller first"))
            .and_then(|session| {
                if !session.supports(CAP_RECORD) {
                    return Err(t("This setting is not available on this controller yet. Update the firmware from the Firmware tab"));
                }
                let record = session
                    .tuning
                    .ok_or_else(|| t("Live settings unavailable"))?;
                session.write_record(target, 1, &record[1..])
            });
        let name = PROFILES.get(usize::from(target)).copied().unwrap_or("?");
        match result {
            Ok(_) => {
                self.log(format!("Tuning copied to {name}"));
                self.notify(tf("Copied to {} · Save to keep it", &[&name]));
            }
            Err(err) => {
                self.log(format!("Copy to {name}: {err}"));
                self.notify_error(err);
            }
        }
    }

    pub(super) fn range_calibration(&mut self, step: u8) {
        let result = self
            .session
            .as_ref()
            .ok_or_else(|| t("Connect a controller first"))
            .and_then(|session| {
                if !session.supports(CAP_RANGE_CALIBRATION) {
                    return Err(t("This firmware does not support the action"));
                }
                let reply = session.transport.command(OP_CALIBRATE, &[step])?;
                Ok(reply.checked_payload()?.first().copied().unwrap_or(0))
            });
        match result {
            Ok(status) => {
                if let Some(session) = &mut self.session {
                    if let Some(telemetry) = &mut session.telemetry {
                        telemetry.range = status;
                    }
                }
                self.status(match (step, status) {
                    (RANGE_START, _) => t(
                        "Move both sticks around their full circle a few times, then press Finish",
                    ),
                    (RANGE_FINISH, 2) => t("Stick range calibrated · Save to keep it"),
                    (RANGE_FORGET, _) => t("Stick range calibration removed · Save to keep it"),
                    (CALIBRATION_RESET, _) => t("Calibration reset · Save to keep it"),
                    _ => t("Stick range calibration cancelled"),
                });
                self.publish(false);
            }
            Err(err) => {
                self.log(format!("Range calibration: {err}"));
                let message = if step == RANGE_FINISH {
                    t("Not enough stick movement recorded. Move both sticks to every edge and try again")
                } else {
                    err
                };
                self.status(message.clone());
                self.notify_error(message);
            }
        }
    }

    pub(super) fn save_macro(&mut self) {
        let slot = self.macro_slot;
        let draft = self.macro_draft.clone();
        let result = self
            .session
            .as_mut()
            .ok_or_else(|| t("Connect a controller first"))
            .and_then(|session| {
                session.write_macro(slot, &draft)?;
                if let Some(slots) = &mut session.macros {
                    slots[usize::from(slot)] = draft.clone();
                }
                Ok(())
            });
        match result {
            Ok(()) => {
                self.status(tf(
                    "Macro {} saved · {} steps",
                    &[&(slot + 1), &draft.steps.len()],
                ));
                self.publish(false);
            }
            Err(err) => {
                self.status(err);
                self.publish(false);
            }
        }
    }

    pub(super) fn set_option(&mut self, bit: u8, on: bool) {
        let result = self
            .session
            .as_ref()
            .ok_or_else(|| t("Connect a controller first"))
            .and_then(|session| {
                session
                    .transport
                    .command(OP_SET_OPTIONS, &[bit, if on { bit } else { 0 }])?
                    .checked_payload()
                    .map(|_| session.transport.label() == "USB")
            });
        match result {
            Ok(usb) => {
                self.log(format!(
                    "Option {bit:#04x} {}",
                    if on { "on" } else { "off" }
                ));
                if bit == OPTION_DEBUG {
                    // The controller re-enumerates USB with or without the
                    // serial console: reconnect like after a profile change.
                    self.notify(if on {
                        t("Debug mode on · the controller reconnects with a serial console")
                    } else {
                        t("Debug mode off · the controller reconnects")
                    });
                    if usb {
                        self.reconnect_after_profile_change(true);
                        return;
                    }
                }
                if bit == OPTION_TOURNAMENT_LOCK && on {
                    self.notify(t(
                        "Tournament lock on · hold Capture + Options + Menu for 2 s on the controller to unlock",
                    ));
                }
                if let Some(session) = &mut self.session {
                    session.read_options();
                }
                self.publish(false);
            }
            Err(err) => {
                self.log(format!("Option: {err}"));
                if let Some(session) = &mut self.session {
                    session.read_options();
                }
                self.publish(false);
                self.notify_error(err);
            }
        }
    }

    pub(super) fn host_log(&mut self, clear: bool) {
        let unsupported = || {
            t("The host packet log is not available on this controller yet. Update the firmware from the Firmware tab")
        };
        let result = self
            .session
            .as_ref()
            .ok_or_else(|| t("Connect a controller first"))
            .and_then(|session| {
                if !session.supports(CAP_HOST_LOG) {
                    return Err(unsupported());
                }
                let fetch = |start: u8| {
                    let reply = session.transport.command(OP_HOST_LOG, &[start])?;
                    if reply.is_unsupported() {
                        Err(unsupported())
                    } else {
                        reply.checked_payload().map(<[u8]>::to_vec)
                    }
                };
                if clear {
                    clear_host_log(fetch).map(|()| None)
                } else {
                    read_host_log(fetch).map(Some)
                }
            });
        match result {
            Ok(Some(log)) => {
                let count = log.entries.len();
                let header = tf(
                    "Host packet log: {} entries · out {} · bad {}",
                    &[&count, &log.out, &log.bad],
                );
                self.log(header.clone());
                let mut rows: Vec<slint::SharedString> = Vec::with_capacity(count + 1);
                rows.push(header.into());
                // The shared formatter's first line repeats out/bad.
                for line in format_host_log(&log.entries, log.out, log.bad)
                    .lines()
                    .skip(1)
                {
                    self.log(line);
                    rows.push(line.into());
                }
                let text = rows
                    .iter()
                    .map(slint::SharedString::as_str)
                    .collect::<Vec<_>>()
                    .join("\n");
                post(&self.weak, move |ui| {
                    ui.set_host_log_text(text.into());
                    ui.set_host_log_lines(slint::ModelRc::new(slint::VecModel::from(rows)));
                });
                self.status(tf(
                    "Host packet log: {} entries written to the Log tab",
                    &[&count],
                ));
            }
            Ok(None) => {
                post(&self.weak, |ui| {
                    ui.set_host_log_text("".into());
                    ui.set_host_log_lines(slint::ModelRc::default());
                });
                self.log("host packet log: cleared");
                self.status(t("Host packet log cleared"));
            }
            Err(err) => {
                self.log(format!("host packet log: {err}"));
                self.status(err.clone());
                self.notify_error(err);
            }
        }
    }

    /// Undo (`defaults == false`) or reset to defaults, as ordinary live edits.
    pub(super) fn restore_tuning(&mut self, defaults: bool) {
        let Some(session) = &self.session else {
            return;
        };
        let len = session.record_len();
        let target = if defaults {
            Some(DEFAULT_RECORD)
        } else {
            session.baseline
        };
        let (Some(target), Some(current)) = (target, session.tuning) else {
            return;
        };
        let mut changes: Vec<(u8, u8)> = (0..len)
            .filter(|&index| target[index] != current[index])
            .map(|index| (index as u8, target[index]))
            .collect();
        if changes.is_empty() {
            self.notify(t("Nothing to undo"));
            return;
        }
        // The firmware rejects a trigger minimum at or above the maximum, so
        // raise the maximum first and lower it last.
        if target[4] > current[4] {
            changes.sort_by_key(|&(key, _)| key != 4);
        }
        self.tune(&changes);
        self.notify(if defaults {
            t("Tuning reset to defaults")
        } else {
            t("Changes undone")
        });
    }
}
