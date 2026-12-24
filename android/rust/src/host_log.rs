//! Reading the firmware's host packet log (`OP_HOST_LOG` in
//! `stadia_core::protocol`, which also owns the page parser and
//! `format_host_log`): fetch every page, or clear the log.
//!
//! Request payload: `[start]` reads a page of at most two entries,
//! `[HOST_LOG_CLEAR]` clears the log.

use stadia_core::protocol::{HostLogEntry, HostLogPage};

use crate::i18n::t;

/// Request start value that clears the log instead of reading a page.
pub const HOST_LOG_CLEAR: u8 = 0xFF;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostLog {
    /// Entries the firmware reported on the last page read.
    pub total: usize,
    /// Wired accepted/rejected counters from the last page read.
    pub out: u16,
    pub bad: u16,
    pub entries: Vec<HostLogEntry>,
}

fn invalid() -> String {
    t("Invalid host packet log response from the controller")
}

/// Read every page. `fetch(start)` sends one `OP_HOST_LOG` request and returns
/// the reply payload, mapping an unsupported-op status to a readable error.
pub fn read_host_log(
    mut fetch: impl FnMut(u8) -> Result<Vec<u8>, String>,
) -> Result<HostLog, String> {
    let mut log = HostLog {
        total: 0,
        out: 0,
        bad: 0,
        entries: Vec::new(),
    };
    let mut start = 0usize;
    loop {
        // 0xFF is the clear sentinel, never a page start.
        if start >= usize::from(HOST_LOG_CLEAR) {
            return Err(invalid());
        }
        let page = HostLogPage::parse(&fetch(start as u8)?).ok_or_else(invalid)?;
        if usize::from(page.start) != start {
            return Err(invalid());
        }
        log.total = usize::from(page.total);
        log.out = page.out;
        log.bad = page.bad;
        let count = page.entries.len();
        log.entries.extend(page.entries);
        if log.entries.len() >= log.total {
            return Ok(log);
        }
        if count == 0 {
            // The firmware claims more entries but sent none: stop instead
            // of asking for the same page forever.
            return Err(invalid());
        }
        start += count;
    }
}

/// Clear the log (`fetch(HOST_LOG_CLEAR)`). A status-OK reply is enough; the
/// payload, if any, is not required to describe the now-empty log.
pub fn clear_host_log(mut fetch: impl FnMut(u8) -> Result<Vec<u8>, String>) -> Result<(), String> {
    fetch(HOST_LOG_CLEAR).map(|_| ())
}

#[cfg(test)]
#[path = "../tests/unit/host_log.rs"]
mod tests;
