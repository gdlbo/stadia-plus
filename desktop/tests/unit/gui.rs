use super::ReportRate;
use std::time::{Duration, Instant};

#[test]
fn rate_summary_uses_observed_report_intervals() {
    let _guard = crate::i18n::test_language_guard();
    let start = Instant::now();
    let mut rate = ReportRate::default();
    for sample in 0..=150 {
        rate.observe(start + Duration::from_millis(sample * 8));
    }
    let summary = rate.summary();
    assert!(summary.contains("reports/s"));
    assert!(summary.contains("median 8.00 ms"));
    assert!(summary.contains("p95 8.00 ms"));
    assert!(summary.contains("p99 8.00 ms"));
    assert!(summary.contains("Steady delivery"));
    // The benchmark counts intervals between arrivals, so N reports yield N-1 samples.
    assert!(summary.contains("150 samples"));
}
