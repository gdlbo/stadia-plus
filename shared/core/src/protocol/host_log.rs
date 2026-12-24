//! Host output-report log parsing and formatting (`OP_HOST_LOG`).

/// One host output report from the firmware log ([`super::OP_HOST_LOG`]).
/// Identical consecutive packets coalesce into one entry: `repeats` is
/// how many packets it stands for and `seq` is the first one's sequence
/// number (seq grows by one per packet, so the next entry's seq jumps
/// by `repeats`). Only the first 12 packet bytes are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostLogEntry {
    pub seq: u16,
    pub repeats: u16,
    /// 0 USB interrupt OUT, 1 USB EP0 SET_REPORT, 2 Bluetooth.
    pub transport: u8,
    /// Firmware profile: 0 Switch, 1 Xbox, 2 Stadia, 3 Stadia BLE,
    /// 4 DualSense (the Xbox-shaped identities report 1).
    pub profile: u8,
    /// 0 rejected, 1 accepted without a motor command, 2 accepted with
    /// the motors left nonzero, 3 accepted with the motors left zero.
    pub result: u8,
    /// Packet length, capped at 255.
    pub len: u8,
    pub data: [u8; 12],
}

/// One reply page of [`super::OP_HOST_LOG`]: at most 2 entries, starting at
/// `start` counting from the oldest of `total` records. `out`/`bad`
/// are the wired accepted/rejected counters (16-bit truncated). Fetch
/// pages at `start`, `start + entries.len()`, ... until `total`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostLogPage {
    pub total: u8,
    pub start: u8,
    pub out: u16,
    pub bad: u16,
    pub entries: Vec<HostLogEntry>,
}

impl HostLogPage {
    pub fn parse(payload: &[u8]) -> Option<Self> {
        let [1, total, start, count, out_lo, out_hi, bad_lo, bad_hi, rest @ ..] = payload else {
            return None;
        };
        let (total, start, count) = (*total, *start, *count);
        if total > 32 || count > 2 || rest.len() < usize::from(count) * 20 {
            return None;
        }
        // An empty page may start past the end; a non-empty one may not.
        if count > 0 && u16::from(start) + u16::from(count) > u16::from(total) {
            return None;
        }
        let mut entries = Vec::with_capacity(usize::from(count));
        for record in rest[..usize::from(count) * 20].as_chunks::<20>().0 {
            let entry = HostLogEntry {
                seq: u16::from_le_bytes([record[0], record[1]]),
                repeats: u16::from_le_bytes([record[2], record[3]]),
                transport: record[4],
                profile: record[5],
                result: record[6],
                len: record[7],
                data: record[8..20].try_into().ok()?,
            };
            if entry.repeats == 0 {
                return None;
            }
            entries.push(entry);
        }
        Some(Self {
            total,
            start,
            out: u16::from_le_bytes([*out_lo, *out_hi]),
            bad: u16::from_le_bytes([*bad_lo, *bad_hi]),
            entries,
        })
    }
}

/// Human-readable host log for diagnostics screens and bug reports:
///
/// ```text
/// out=123 bad=4
/// #12 x50 usb-out profile=switch result=accepted+rumble len=64 data=10 00 ...
/// ```
pub fn format_host_log(entries: &[HostLogEntry], out: u16, bad: u16) -> String {
    use std::fmt::Write as _;

    let mut text = format!("out={out} bad={bad}");
    if entries.is_empty() {
        text.push_str("\n(empty)");
    }
    for entry in entries {
        let transport = match entry.transport {
            0 => "usb-out".to_owned(),
            1 => "usb-ep0".to_owned(),
            2 => "bluetooth".to_owned(),
            other => format!("transport-{other}"),
        };
        let profile = match entry.profile {
            0 => "switch".to_owned(),
            1 => "xbox".to_owned(),
            2 => "stadia".to_owned(),
            3 => "stadia-ble".to_owned(),
            4 => "dualsense".to_owned(),
            other => format!("unknown-{other}"),
        };
        let result = match entry.result {
            0 => "rejected".to_owned(),
            1 => "accepted".to_owned(),
            2 => "accepted+rumble".to_owned(),
            3 => "accepted+motors-zero".to_owned(),
            other => format!("unknown-{other}"),
        };
        let shown = usize::from(entry.len).min(entry.data.len());
        let mut data = entry.data[..shown]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<Vec<_>>()
            .join(" ");
        if shown == 0 {
            data.push('-');
        } else if usize::from(entry.len) > shown {
            data.push_str(" ...");
        }
        let _ = write!(
            text,
            "\n#{} x{} {transport} profile={profile} result={result} len={} data={data}",
            entry.seq, entry.repeats, entry.len
        );
    }
    text
}
