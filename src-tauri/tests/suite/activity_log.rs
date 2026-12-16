//! `activity_log`: detailed DB (and, later, API) records in their own
//! daily JSONL files, apart from `applog`.

use serde_json::json;
use std::time::{Duration, SystemTime};
use v2_lib::activity_log::{self, Kind};

#[test]
fn a_record_lands_in_todays_file_for_its_kind() {
    let _g = crate::serial::activity_log();
    let dir = tempfile::tempdir().unwrap();
    activity_log::init(dir.path().to_path_buf());
    // The log folder is process-wide and other modules' tests reach the
    // database code without this lock, so a stray record of theirs can land
    // in this folder: count only the one this test writes, by its marker.
    let marker = "SELECT 'activity-log-test-marker'";
    activity_log::record(Kind::Db, json!({ "sql": marker }));
    let recs: Vec<_> = crate::common::activity_records(dir.path(), "db").into_iter().filter(|r| r["sql"] == marker).collect();
    assert_eq!(recs.len(), 1);
    assert!(recs[0]["at"].as_str().unwrap().len() >= 19);
    assert!(!crate::common::activity_records(dir.path(), "api").iter().any(|r| r["sql"] == marker));
}

/// Records written at the same moment from several threads each stay one
/// whole line. The folder is process-wide and other modules' tests record
/// into it without this lock, so two appends can meet: written as the JSON
/// and then its newline, they interleaved into `{a}{b}` - a line that parses
/// as nothing, which is how the marker test above once read back no record.
#[test]
fn records_written_at_once_never_share_a_line() {
    let _g = crate::serial::activity_log();
    let dir = tempfile::tempdir().unwrap();
    activity_log::init(dir.path().to_path_buf());
    const THREADS: usize = 8;
    const EACH: usize = 200;
    std::thread::scope(|s| {
        for t in 0..THREADS {
            s.spawn(move || {
                for i in 0..EACH {
                    activity_log::record(Kind::Db, json!({ "sql": "concurrent-marker", "t": t, "i": i }));
                }
            });
        }
    });
    let text: String = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("db-"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect();
    let ours: Vec<_> = text.lines().filter(|l| l.contains("concurrent-marker")).collect();
    for line in &ours {
        assert!(serde_json::from_str::<serde_json::Value>(line).is_ok(), "a record shares its line: {line}");
    }
    assert_eq!(ours.len(), THREADS * EACH);
}

#[test]
fn file_names_are_kind_and_date() {
    assert_eq!(activity_log::file_name(Kind::Api, "2026-09-28"), "api-2026-09-28.jsonl");
    assert_eq!(activity_log::file_name(Kind::Db, "2026-09-28"), "db-2026-09-28.jsonl");
    assert_eq!(activity_log::file_name(Kind::Assistant, "2026-09-28"), "assistant-2026-09-28.jsonl");
}

/// Old files this module wrote go; a recent one and a file it never wrote
/// both stay - the same "never touch what it did not write" rule
/// `applog::prune` follows.
#[test]
fn prune_keeps_thirty_days_and_touches_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let now = SystemTime::now();

    let old_db = dir.path().join("db-2026-08-01.jsonl");
    let old_api = dir.path().join("api-2026-08-01.jsonl");
    let old_assistant = dir.path().join("assistant-2026-08-01.jsonl");
    let recent = dir.path().join("db-2026-08-30.jsonl");
    let notes = dir.path().join("notes.txt");
    for p in [&old_db, &old_api, &old_assistant, &recent, &notes] {
        std::fs::write(p, "x").unwrap();
    }

    touch(&old_db, now - Duration::from_secs(31 * 86_400));
    touch(&old_api, now - Duration::from_secs(31 * 86_400));
    touch(&old_assistant, now - Duration::from_secs(31 * 86_400));
    touch(&recent, now - Duration::from_secs(29 * 86_400));
    touch(&notes, now - Duration::from_secs(31 * 86_400));

    activity_log::prune(dir.path(), now, activity_log::KEEP_DAYS);

    assert!(!old_db.exists(), "a 31-day-old db activity file must be pruned");
    assert!(!old_api.exists(), "a 31-day-old api activity file must be pruned");
    assert!(!old_assistant.exists(), "a 31-day-old assistant activity file must be pruned");
    assert!(recent.exists(), "a 29-day-old activity file must stay");
    assert!(notes.exists(), "prune must never touch a file this module did not write");
}

fn touch(path: &std::path::Path, when: SystemTime) {
    let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    f.set_modified(when).unwrap();
}
