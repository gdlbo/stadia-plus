use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use slint::{ModelRc, VecModel};

use crate::{local_timestamp, AppWindow, LogEntry, LogFilter};

const MAX_ENTRIES: usize = 400;

pub(crate) type Log = Arc<Mutex<VecDeque<LogEntry>>>;

fn matching_entries<'a>(
    entries: &'a VecDeque<LogEntry>,
    filter: LogFilter,
    query: &str,
) -> impl DoubleEndedIterator<Item = &'a LogEntry> + use<'a> {
    let query = query.trim().to_lowercase();
    entries.iter().filter(move |entry| {
        let matches_level = match filter {
            LogFilter::All => true,
            LogFilter::Events => !entry.error,
            LogFilter::Errors => entry.error,
        };
        matches_level
            && (query.is_empty()
                || entry.time.contains(&query)
                || entry.message.to_lowercase().contains(&query))
    })
}

pub(crate) fn refresh(ui: &AppWindow, log: &Log) {
    let query = ui.get_log_query();
    let filter = ui.get_log_filter();
    let (total, results) = {
        let entries = log.lock().unwrap();
        let results: Vec<_> = matching_entries(&entries, filter, &query)
            .cloned()
            .collect();
        (entries.len(), results)
    };
    ui.set_log_total(total as i32);
    ui.set_log_entries(ModelRc::new(VecModel::from(results)));
}

pub(crate) fn push(
    ui: &AppWindow,
    log: &Log,
    message: impl Into<slint::SharedString>,
    error: bool,
) {
    let entry = LogEntry {
        time: local_timestamp().unwrap_or_default().into(),
        message: message.into(),
        error,
    };
    eprintln!("ui-log: {}", format_entry(&entry));
    {
        let mut entries = log.lock().unwrap();
        entries.push_front(entry);
        entries.truncate(MAX_ENTRIES);
    }
    refresh(ui, log);
}

pub(crate) fn format_entry(entry: &LogEntry) -> String {
    let level = if entry.error { "ERROR" } else { "INFO" };
    let header = if entry.time.is_empty() {
        format!("[{level}]")
    } else {
        format!("{}  [{level}]", entry.time)
    };
    format!("{header}  {}", entry.message)
}

pub(crate) fn export_results(ui: &AppWindow, log: &Log) -> String {
    matching_entries(
        &log.lock().unwrap(),
        ui.get_log_filter(),
        &ui.get_log_query(),
    )
    .rev()
    .map(format_entry)
    .collect::<Vec<_>>()
    .join("\n")
}
