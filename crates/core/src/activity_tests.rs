//! Unit tests for the unified `ActivityStore` ring buffer, `Warn` status,
//! `timestamp_ms`, and `update_key` in-place upsert.

use super::*;

#[test]
fn ring_buffer_stays_bounded_at_1000_events_and_200_traces() {
    let store = ActivityStore::new();
    for i in 0..250 {
        let tid = store.start_trace("Поиск", format!("req-{i}").as_str(), "RuTor");
        store.record_step(tid, "Поиск", ActivityStatus::Retry, "Повтор", "JacRed", Some(50), "", None);
        store.record_step(tid, "Поиск", ActivityStatus::Warn, "Таймаут", "RuTracker", Some(2100), "", None);
        store.record_step(tid, "Поиск", ActivityStatus::Skipped, "Пусто", "P2P", Some(5), "", None);
        store.finish_trace(tid, ActivityStatus::Success, "Готово", "RuTor", "");
    }
    let (traces, events) = store.snapshot_filtered(&ActivityFilter::default());
    assert!(traces.len() <= MAX_ACTIVITY_TRACES);
    assert!(events.len() <= MAX_ACTIVITY_EVENTS);
    assert!(events.iter().all(|e| e.timestamp_ms > 0));
}

#[test]
fn update_key_upserts_in_place_without_duplicate_rows() {
    let store = ActivityStore::new();
    let tid = store.start_trace("Плеер", "Буферизация", "libmpv");
    store.record_step(tid, "Плеер", ActivityStatus::Running, "Буферизация 12%", "libmpv", None, "", Some("buf_pct"));
    store.record_step(tid, "Плеер", ActivityStatus::Running, "Буферизация 13%", "libmpv", None, "", Some("buf_pct"));
    store.record_step(tid, "Плеер", ActivityStatus::Running, "Буферизация 84%", "libmpv", None, "", Some("buf_pct"));

    let (_, events) = store.snapshot_filtered(&ActivityFilter::default());
    let buf_events: Vec<&ActivityEvent> = events
        .iter()
        .filter(|e| e.update_key.as_deref() == Some("buf_pct"))
        .collect();
    assert_eq!(buf_events.len(), 1);
    assert_eq!(buf_events[0].step, "Буферизация 84%");
    assert!(buf_events[0].timestamp_ms > 0);
}

#[test]
fn warn_status_strings_and_filter_bucket_work() {
    assert_eq!(ActivityStatus::Running.as_str(), "running");
    assert_eq!(ActivityStatus::Success.as_str(), "ok");
    assert_eq!(ActivityStatus::Retry.as_str(), "retry");
    assert_eq!(ActivityStatus::Skipped.as_str(), "skip");
    assert_eq!(ActivityStatus::Warn.as_str(), "warn");
    assert_eq!(ActivityStatus::Error.as_str(), "error");
    assert_eq!(ActivityStatus::from_i32(5), ActivityStatus::Warn);
    assert_eq!(ActivityStatus::from_str_loose("warn"), ActivityStatus::Warn);

    let store = ActivityStore::new();
    store.record_step(0, "Сеть", ActivityStatus::Warn, "Высокий пинг", "Tor", Some(900), "", None);
    let f = ActivityFilter { status_filter: 2, ..ActivityFilter::default() };
    let (_, events) = store.snapshot_filtered(&f);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].status, ActivityStatus::Warn);
}
