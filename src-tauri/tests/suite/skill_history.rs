//! `skill_history`: clearing a workspace into a dated History folder, and the History list.

use std::path::{Path, PathBuf};

use chrono::{DateTime, TimeZone, Utc};
use v2_lib::skills::ask::{self, AskKind, NewAsk};
use v2_lib::skills::workspace::history::{
    ask_blocks, clear_in, history_in, read_root, rename_error_sentence, stamp_of, valid_stamp, SkillHistoryEntry, ALREADY_CLEARED,
    ASK_WAITING, IN_USE, NOT_CLEARED, QUEUE_WAITING, RECORD, queued_not_uploaded, queue_waiting, QueueState, paths_to_drop, queue_files,
};
use v2_lib::skills::workspace::view::status_in;
use v2_lib::skills::workspace::{load, save, NO_WORKSPACE, OTHER_ORG, REGISTRY};

use crate::skill_upload::{two_cases, workspace};

fn at(day: u32, h: u32, m: u32, s: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, day, h, m, s).unwrap()
}

/// A workspace named `name` with its wiki feature path's leaf `title`.
fn named(root: &Path, name: &str, title: &str) -> PathBuf {
    let dir = workspace(root, &two_cases());
    let mut reg = load(&dir).unwrap().unwrap();
    reg.wiki.feature_path = format!("/{title}");
    save(&dir, &mut reg).unwrap();
    let to = root.join(name);
    std::fs::rename(&dir, &to).unwrap();
    to
}

fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                out.push((p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"), std::fs::read(&p).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[test]
fn clear_moves_the_folder_and_writes_the_record() {
    let t = tempfile::tempdir().unwrap();
    let (work, hist) = (t.path().join("work"), t.path().join("hist"));
    let live = named(&work_dir(&work), "one", "One");
    let before = files(&live);
    let entry = clear_in(&work, &hist, "org", "one", at(11, 9, 30, 12), false).unwrap();
    assert_eq!(entry.cleared.as_deref(), Some("20261211T093012Z"));
    assert!(!live.exists());
    let copy = hist.join("20261211T093012Z").join("one");
    assert!(copy.join(REGISTRY).exists());
    let record: SkillHistoryEntry = serde_json::from_slice(&std::fs::read(copy.join(RECORD)).unwrap()).unwrap();
    assert_eq!(record, entry);
    let after: Vec<_> = files(&copy).into_iter().filter(|(n, _)| n != RECORD).collect();
    assert_eq!(after, before);
}

fn work_dir(p: &Path) -> PathBuf {
    std::fs::create_dir_all(p).unwrap();
    p.to_path_buf()
}

#[test]
fn clear_refuses_another_org() {
    let t = tempfile::tempdir().unwrap();
    let (work, hist) = (work_dir(&t.path().join("work")), t.path().join("hist"));
    let live = named(&work, "one", "One");
    assert_eq!(clear_in(&work, &hist, "other-org", "one", at(11, 9, 0, 0), false), Err(OTHER_ORG.to_string()));
    assert!(live.exists());
}

#[test]
fn clear_of_a_missing_feature_says_so() {
    let t = tempfile::tempdir().unwrap();
    let (work, hist) = (work_dir(&t.path().join("work")), t.path().join("hist"));
    assert_eq!(clear_in(&work, &hist, "org", "nope", at(11, 9, 0, 0), false), Err(NO_WORKSPACE.to_string()));
}

#[test]
fn clear_twice_in_one_second_keeps_the_first() {
    let t = tempfile::tempdir().unwrap();
    let (work, hist) = (work_dir(&t.path().join("work")), t.path().join("hist"));
    named(&work, "one", "One");
    let first = clear_in(&work, &hist, "org", "one", at(11, 9, 0, 0), false).unwrap();
    let copy = hist.join("20261211T090000Z").join("one");
    let kept = files(&copy);
    let again = named(&work, "one", "One");
    assert_eq!(clear_in(&work, &hist, "org", "one", at(11, 9, 0, 0), false), Err(ALREADY_CLEARED.to_string()));
    assert_eq!(files(&copy), kept);
    assert!(again.exists());
    assert_eq!(first.cleared.as_deref(), Some("20261211T090000Z"));
}

#[test]
fn clearing_two_features_in_one_second_refuses_the_second() {
    let t = tempfile::tempdir().unwrap();
    let (work, hist) = (work_dir(&t.path().join("work")), t.path().join("hist"));
    named(&work, "one", "One");
    let two = named(&work, "two", "Two");
    clear_in(&work, &hist, "org", "one", at(11, 9, 0, 0), false).unwrap();
    let copy = hist.join("20261211T090000Z").join("one");
    let kept = files(&copy);
    assert_eq!(clear_in(&work, &hist, "org", "two", at(11, 9, 0, 0), false), Err(ALREADY_CLEARED.to_string()));
    assert!(two.exists());
    assert!(!two.join(RECORD).exists());
    assert_eq!(files(&copy), kept);
    assert!(!hist.join("20261211T090000Z").join("two").exists());
}

#[test]
fn history_lists_live_and_cleared_newest_first() {
    let t = tempfile::tempdir().unwrap();
    let (work, hist) = (work_dir(&t.path().join("work")), t.path().join("hist"));
    named(&work, "a", "Alpha");
    named(&work, "b", "Beta");
    clear_in(&work, &hist, "org", "b", at(10, 8, 0, 0), false).unwrap();
    named(&work, "b", "Beta");
    clear_in(&work, &hist, "org", "b", at(11, 8, 0, 0), false).unwrap();
    named(&work, "c", "Charlie");
    let rows = history_in(&work, &hist, "org");
    let seen: Vec<_> = rows.iter().map(|r| (r.feature.as_str(), r.cleared.as_deref())).collect();
    assert_eq!(
        seen,
        vec![("a", None), ("c", None), ("b", Some("20261211T080000Z")), ("b", Some("20261210T080000Z"))]
    );
    assert_eq!(rows[0].title, "Alpha");
}

#[test]
fn history_leaves_out_other_orgs_and_junk() {
    let t = tempfile::tempdir().unwrap();
    let (work, hist) = (work_dir(&t.path().join("work")), t.path().join("hist"));
    named(&work, "a", "Alpha");
    clear_in(&work, &hist, "org", "a", at(10, 8, 0, 0), false).unwrap();
    // Another organization's copy.
    named(&work, "x", "Other");
    clear_in(&work, &hist, "org", "x", at(10, 9, 0, 0), false).unwrap();
    let theirs = hist.join("20261210T090000Z").join("x");
    let mut reg = load(&theirs).unwrap().unwrap();
    reg.wiki.organization = "https://dev.azure.com/other".into();
    save(&theirs, &mut reg).unwrap();
    // A bad stamp name, and a stamp folder holding two features.
    let src = hist.join("20261210T080000Z").join("a");
    // The bad-name folder holds a valid registry, so only its name excludes it.
    let bad = hist.join("not-a-stamp").join("a");
    std::fs::create_dir_all(&bad).unwrap();
    std::fs::copy(src.join(REGISTRY), bad.join(REGISTRY)).unwrap();
    let two = hist.join("20261210T100000Z");
    std::fs::create_dir_all(&two).unwrap();
    for f in ["p", "q"] {
        let to = two.join(f);
        std::fs::create_dir_all(&to).unwrap();
        std::fs::copy(src.join(REGISTRY), to.join(REGISTRY)).unwrap();
    }
    let rows = history_in(&work, &hist, "org");
    let seen: Vec<_> = rows.iter().filter_map(|r| r.cleared.as_deref()).collect();
    assert_eq!(seen, vec!["20261210T080000Z"]);
}

#[test]
fn history_without_a_record_falls_back_to_the_registry() {
    let t = tempfile::tempdir().unwrap();
    let (work, hist) = (work_dir(&t.path().join("work")), t.path().join("hist"));
    named(&work, "a", "Alpha");
    clear_in(&work, &hist, "org", "a", at(10, 8, 0, 0), false).unwrap();
    std::fs::remove_file(hist.join("20261210T080000Z").join("a").join(RECORD)).unwrap();
    let rows = history_in(&work, &hist, "org");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].title, "Alpha");
    assert_eq!(rows[0].cleared.as_deref(), Some("20261210T080000Z"));
}

#[test]
fn the_record_cannot_redirect_a_row() {
    let t = tempfile::tempdir().unwrap();
    let (work, hist) = (work_dir(&t.path().join("work")), t.path().join("hist"));
    named(&work, "a", "Alpha");
    clear_in(&work, &hist, "org", "a", at(10, 8, 0, 0), false).unwrap();
    let rec = hist.join("20261210T080000Z").join("a").join(RECORD);
    let mut e: SkillHistoryEntry = serde_json::from_slice(&std::fs::read(&rec).unwrap()).unwrap();
    e.feature = "elsewhere".into();
    e.cleared = Some("20200101T000000Z".into());
    std::fs::write(&rec, serde_json::to_vec(&e).unwrap()).unwrap();
    let rows = history_in(&work, &hist, "org");
    assert_eq!((rows[0].feature.as_str(), rows[0].cleared.as_deref()), ("a", Some("20261210T080000Z")));
}

#[test]
fn stamps() {
    assert_eq!(stamp_of(at(11, 9, 30, 12)), "20261211T093012Z");
    assert!(valid_stamp("20261211T093012Z"));
    for bad in ["20261211T093012", "2026121T0930123Z", "20261211t093012Z", "٢٠٢٦١٢١١T093012Z", "20261211T093012Zx", ""] {
        assert!(!valid_stamp(bad), "{bad}");
    }
}

#[test]
fn clear_is_refused_while_a_question_waits_for_that_feature() {
    let _g = crate::serial::skill_ask();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(async {
        let waiting = tokio::spawn(ask::ask(
            NewAsk {
                feature: Some("held-feature".into()),
                kind: AskKind::Confirm,
                title: "Q".into(),
                text: "Q".into(),
                files: Vec::new(),
                payload: serde_json::Value::Null,
            },
            std::time::Duration::from_secs(5),
        ));
        for _ in 0..200 {
            if ask::pending().is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(ask_blocks("held-feature"), Some(ASK_WAITING));
        assert_eq!(ask_blocks("another-feature"), None);
        let p = ask::pending().unwrap();
        ask::answer(p.id, ask::AskAnswer { yes: false, text: None }).unwrap();
        let _ = waiting.await;
        assert_eq!(ask_blocks("held-feature"), None);
    });
}

#[test]
fn already_cleared_names_the_same_second() {
    assert_eq!(ALREADY_CLEARED, "Another feature was cleared this same second. Try again in a moment.");
}

#[test]
fn a_rename_error_names_the_file_in_use_only_for_a_lock() {
    use std::io::{Error, ErrorKind};
    assert_eq!(rename_error_sentence(&Error::from(ErrorKind::PermissionDenied)), IN_USE);
    assert_eq!(rename_error_sentence(&Error::from_raw_os_error(32)), IN_USE);
    assert_ne!(rename_error_sentence(&Error::from(ErrorKind::NotFound)), IN_USE);
    assert_ne!(rename_error_sentence(&Error::from(ErrorKind::Other)), IN_USE);
}

#[test]
fn clear_with_an_unwritable_record_answers_the_general_sentence() {
    let t = tempfile::tempdir().unwrap();
    let (work, hist) = (work_dir(&t.path().join("work")), t.path().join("hist"));
    let live = named(&work, "one", "One");
    // A folder named like the record makes the write fail.
    std::fs::create_dir(live.join(RECORD)).unwrap();
    let before = files(&live);
    let err = clear_in(&work, &hist, "org", "one", at(11, 9, 0, 0), false).unwrap_err();
    assert_eq!(err, "That could not be done. Settings → Logs has the details.");
    assert_ne!(err, IN_USE);
    assert_eq!(files(&live), before);
    assert!(live.join(REGISTRY).exists());
    assert!(!hist.join("20261211T090000Z").exists());
}

#[test]
fn read_root_refuses_crafted_stamps() {
    let t = tempfile::tempdir().unwrap();
    let (work, hist) = (work_dir(&t.path().join("work")), t.path().join("hist"));
    let outside = t.path().join("outside");
    // Every crafted target exists, so only the stamp check can refuse it.
    for made in ["x", "20261211T093012", "٢٠٢٦١٢١١T093012Z", "outside"] {
        std::fs::create_dir_all(hist.join(made)).unwrap();
    }
    std::fs::create_dir_all(&outside).unwrap();
    let absolute = outside.to_string_lossy().to_string();
    for bad in ["..", "20261211T093012Z/../x", absolute.as_str(), "", "20261211T093012", "20261211T093012Z\\..", "٢٠٢٦١٢١١T093012Z"] {
        assert_eq!(read_root(work.clone(), &hist, Some(bad)), Err(NOT_CLEARED.to_string()), "{bad:?}");
    }
    assert!(hist.join("20261211T093012").is_dir() && hist.join("x").is_dir());
    assert_eq!(read_root(work.clone(), &hist, Some("20261211T093012Z")), Err(NOT_CLEARED.to_string()));
}

#[test]
fn a_live_read_needs_no_history_folder() {
    let work = PathBuf::from("w");
    assert_eq!(read_root(work.clone(), Path::new("does-not-exist"), None), Ok(work));
}

#[test]
fn a_cleared_copy_reads_through_the_same_functions() {
    let t = tempfile::tempdir().unwrap();
    let (work, hist) = (work_dir(&t.path().join("work")), t.path().join("hist"));
    named(&work, "one", "One");
    let live = status_in(&work, "org", "one").unwrap();
    let entry = clear_in(&work, &hist, "org", "one", at(11, 9, 30, 12), false).unwrap();
    let root = read_root(work.clone(), &hist, entry.cleared.as_deref()).unwrap();
    let copy = status_in(&root, "org", "one").unwrap();
    assert_eq!(copy.files, live.files);
    // The live workspace is gone.
    assert_eq!(status_in(&work, "org", "one").unwrap_err(), NO_WORKSPACE);
}

/// Writes a queue file for a PBI with the given entries.
fn queue_file(live: &Path, entries: serde_json::Value) {
    std::fs::create_dir_all(live.join("upload")).unwrap();
    std::fs::write(live.join("upload").join("pbi-7.json"), serde_json::json!({ "test_cases": entries }).to_string()).unwrap();
}

#[test]
fn clear_refuses_while_cases_wait_in_the_queue() {
    let t = tempfile::tempdir().unwrap();
    let (work, hist) = (work_dir(&t.path().join("work")), t.path().join("hist"));
    let live = named(&work, "one", "One");
    queue_file(&live, serde_json::json!([{ "design_id": "TC01", "title": "A" }]));
    let before = files(&live);
    assert_eq!(clear_in(&work, &hist, "org", "one", at(11, 9, 0, 0), false), Err(QUEUE_WAITING.to_string()));
    assert_eq!(QUEUE_WAITING, "Test cases from this feature are waiting in the queue. Close this and open Clear again to discard them, or upload them first.");
    assert_eq!(files(&live), before);
    assert!(!hist.join("20261211T090000Z").exists());
}

#[test]
fn clear_goes_ahead_when_every_queued_case_has_its_id() {
    let t = tempfile::tempdir().unwrap();
    let (work, hist) = (work_dir(&t.path().join("work")), t.path().join("hist"));
    let live = named(&work, "one", "One");
    queue_file(&live, serde_json::json!([{ "design_id": "TC01", "title": "A", "id": 4101 }]));
    clear_in(&work, &hist, "org", "one", at(11, 9, 0, 0), false).unwrap();
    assert!(!live.exists());
}

#[test]
fn a_watched_upload_folder_clears_after_the_watch_is_released() {
    use v2_lib::filewatch::{start_with, stop_inside, watched_paths, FileWatchState};
    let t = tempfile::tempdir().unwrap();
    let (work, hist) = (work_dir(&t.path().join("work")), t.path().join("hist"));
    let live = named(&work, "one", "One");
    queue_file(&live, serde_json::json!([{ "design_id": "TC01", "title": "A", "id": 4101 }]));
    let other = t.path().join("elsewhere");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("q.json"), "{}").unwrap();
    let state = FileWatchState::default();
    start_with(&state, &live.join("upload").join("pbi-7.json").to_string_lossy(), |_| {}).unwrap();
    start_with(&state, &other.join("q.json").to_string_lossy(), |_| {}).unwrap();
    assert_eq!(stop_inside(&state, &live), vec![live.join("upload").join("pbi-7.json").to_string_lossy().to_string()]);
    assert_eq!(watched_paths(&state), vec![other.join("q.json").to_string_lossy().to_string()]);
    clear_in(&work, &hist, "org", "one", at(11, 9, 0, 0), false).unwrap();
    assert!(!live.exists());
    assert!(hist.join("20261211T090000Z").join("one").join("upload").join("pbi-7.json").exists());
}

/// Writes a second queue file, for another PBI.
fn queue_file_for(live: &Path, pbi: u32, entries: serde_json::Value) {
    std::fs::create_dir_all(live.join("upload")).unwrap();
    std::fs::write(live.join("upload").join(format!("pbi-{pbi}.json")), serde_json::json!({ "test_cases": entries }).to_string()).unwrap();
}

#[test]
fn the_queue_count_adds_the_cases_without_an_id_across_pbi_files() {
    let t = tempfile::tempdir().unwrap();
    let live = named(&work_dir(&t.path().join("work")), "one", "One");
    assert_eq!(queued_not_uploaded(&live), QueueState { cases: 0, unreadable: false });
    queue_file_for(&live, 7, serde_json::json!([{ "design_id": "TC01", "title": "A", "id": 4101 }]));
    queue_file_for(&live, 8, serde_json::json!([{ "design_id": "TC02", "title": "B" }, { "design_id": "TC03", "title": "C" }, { "design_id": "TC04", "title": "D", "id": 9 }]));
    assert_eq!(queued_not_uploaded(&live), QueueState { cases: 2, unreadable: false });
    assert!(queue_waiting(&live));
}

#[test]
fn an_unreadable_queue_file_sets_unreadable_and_counts_nothing() {
    let t = tempfile::tempdir().unwrap();
    let live = named(&work_dir(&t.path().join("work")), "one", "One");
    std::fs::create_dir_all(live.join("upload")).unwrap();
    std::fs::write(live.join("upload").join("pbi-9.json"), "{ not json").unwrap();
    assert_eq!(queued_not_uploaded(&live), QueueState { cases: 0, unreadable: true });
    assert!(queue_waiting(&live));
}

#[test]
fn clear_with_discard_false_still_refuses_queued_cases() {
    let t = tempfile::tempdir().unwrap();
    let (work, hist) = (work_dir(&t.path().join("work")), t.path().join("hist"));
    let live = named(&work, "one", "One");
    queue_file(&live, serde_json::json!([{ "design_id": "TC01", "title": "A" }]));
    assert_eq!(clear_in(&work, &hist, "org", "one", at(11, 9, 0, 0), false), Err(QUEUE_WAITING.to_string()));
    assert!(live.exists());
}

#[test]
fn clear_with_discard_true_moves_the_queue_files_with_the_folder() {
    let t = tempfile::tempdir().unwrap();
    let (work, hist) = (work_dir(&t.path().join("work")), t.path().join("hist"));
    let live = named(&work, "one", "One");
    queue_file(&live, serde_json::json!([{ "design_id": "TC01", "title": "A" }]));
    let before = files(&live);
    clear_in(&work, &hist, "org", "one", at(11, 9, 0, 0), true).unwrap();
    assert!(!live.exists());
    let copy = hist.join("20261211T090000Z").join("one");
    assert!(copy.join("upload").join("pbi-7.json").exists());
    let after: Vec<_> = files(&copy).into_iter().filter(|(n, _)| n != RECORD).collect();
    assert_eq!(after, before);
}

#[test]
fn a_discard_logs_the_count_and_nothing_else() {
    let _g = crate::serial::log_tail();
    let t = tempfile::tempdir().unwrap();
    let (work, hist) = (work_dir(&t.path().join("work")), t.path().join("hist"));
    let live = named(&work, "one", "One");
    queue_file(&live, serde_json::json!([{ "design_id": "TC01", "title": "Secret case title" }, { "design_id": "TC02", "title": "B" }, { "design_id": "TC03", "title": "C" }]));
    clear_in(&work, &hist, "org", "one", at(11, 9, 0, 0), true).unwrap();
    let lines: Vec<String> = v2_lib::applog::recent(50).into_iter().map(|l| l.message).filter(|m| m.contains("never uploaded")).collect();
    // Another test may log its own discard too: this one is the newest.
    assert_eq!(lines.last().map(String::as_str), Some("skills: cleared a feature with 3 queued test case(s) that were never uploaded"));
    let all = v2_lib::applog::recent(50).into_iter().map(|l| l.message).collect::<Vec<_>>().join("\n");
    assert!(!all.contains("Secret case title") && !all.contains(t.path().to_string_lossy().as_ref()));
}

#[test]
fn a_waiting_question_blocks_a_clear_even_when_queued_cases_are_discarded() {
    // The roots are set once per process, so the command is read, not run: the ask
    // refusal comes first and does not look at the flag; only the queue refusal does.
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/commands/skill_history.rs")).unwrap();
    let body = &src[src.find("pub async fn clear_with(").unwrap()..];
    let ask = body.find("history::ask_blocks(&feature)").unwrap();
    let flag = body.find("if !discard_queued {").unwrap();
    let queue = body.find("history::queue_blocks(").unwrap();
    assert!(ask < flag && flag < queue, "the ask check must come first and unconditionally");
    assert_eq!(body.matches("discard_queued").count(), 3, "the flag is only used to skip the queue check and to pass it on");
}

#[test]
fn the_clear_check_has_the_shape_the_confirm_reads() {
    use v2_lib::commands::skill_history::ClearCheck;
    let json = serde_json::to_value(ClearCheck { asking: Some(ASK_WAITING.into()), queued: 3, queued_unreadable: true }).unwrap();
    assert_eq!(json, serde_json::json!({ "asking": ASK_WAITING, "queued": 3, "queued_unreadable": true }));
    let none = serde_json::to_value(ClearCheck { asking: None, queued: 0, queued_unreadable: false }).unwrap();
    assert_eq!(none["asking"], serde_json::Value::Null);
}

#[test]
fn clearing_tells_the_webview_which_watches_it_stopped() {
    // The roots are process-wide, so the command is read: it takes what clear_with
    // stopped and raises WatchesStopped with exactly those paths, after the clear worked.
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/commands/skill_history.rs")).unwrap();
    let cmd = &src[src.find("pub async fn skill_workspace_clear(").unwrap()..src.find("pub async fn clear_with(").unwrap()];
    assert!(cmd.contains("clear_with(&state, organization, feature, discard_queued).await?"));
    assert!(cmd.contains("WatchesStopped { paths: stopped }.emit(&app)"));
    let events = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/events.rs")).unwrap();
    assert!(events.contains("pub struct WatchesStopped"));
    let lib = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs")).unwrap();
    assert!(lib.contains("events::WatchesStopped,"));
}

#[test]
fn stop_inside_reports_only_the_watches_inside_the_folder() {
    use v2_lib::filewatch::{start_with, stop_inside, FileWatchState};
    let t = tempfile::tempdir().unwrap();
    let inside = work_dir(&t.path().join("feature").join("upload"));
    let outside = work_dir(&t.path().join("elsewhere"));
    std::fs::write(inside.join("pbi-1.json"), "{}").unwrap();
    std::fs::write(inside.join("pbi-2.json"), "{}").unwrap();
    std::fs::write(outside.join("q.json"), "{}").unwrap();
    let state = FileWatchState::default();
    for p in [inside.join("pbi-2.json"), inside.join("pbi-1.json"), outside.join("q.json")] {
        start_with(&state, &p.to_string_lossy(), |_| {}).unwrap();
    }
    let got = stop_inside(&state, &t.path().join("feature"));
    assert_eq!(got, vec![inside.join("pbi-1.json").to_string_lossy().to_string(), inside.join("pbi-2.json").to_string_lossy().to_string()]);
    assert!(stop_inside(&state, &t.path().join("feature")).is_empty());
}

#[test]
fn the_queue_files_listed_are_the_pbi_json_files_only() {
    let t = tempfile::tempdir().unwrap();
    let live = named(&work_dir(&t.path().join("work")), "one", "One");
    queue_file_for(&live, 5, serde_json::json!([]));
    queue_file_for(&live, 8, serde_json::json!([]));
    let up = live.join("upload");
    std::fs::write(up.join("notes.json"), "{}").unwrap();
    std::fs::write(up.join("pbi-9.txt"), "x").unwrap();
    std::fs::create_dir(up.join("pbi-10.json")).unwrap();
    let mut got = queue_files(&live);
    got.sort();
    assert_eq!(got, vec![up.join("pbi-5.json"), up.join("pbi-8.json")]);
}

#[test]
fn the_drop_list_comes_from_the_files_even_when_no_watch_was_live() {
    let t = tempfile::tempdir().unwrap();
    let live = named(&work_dir(&t.path().join("work")), "one", "One");
    queue_file_for(&live, 5, serde_json::json!([{ "design_id": "TC01", "title": "A" }]));
    let up = live.join("upload");
    let want = up.join("pbi-5.json").to_string_lossy().to_string();
    // Import has unmounted, so nothing was stopped: the file still names the path.
    assert_eq!(paths_to_drop(&live, Vec::new()), vec![want.clone()]);
    // A stopped watch on the same file (spelled differently) is not listed twice; another one is kept.
    let spelled = want.replace('\\', "/").to_uppercase();
    assert_eq!(paths_to_drop(&live, vec![spelled.clone(), "D:/else/q.json".into()]), vec![spelled, "D:/else/q.json".to_string(), ]);
    // No queue files, no watches: nothing to emit.
    let bare = named(&work_dir(&t.path().join("work2")), "two", "Two");
    assert!(paths_to_drop(&bare, Vec::new()).is_empty());
}

#[test]
fn an_old_record_with_an_area_still_lists() {
    let t = tempfile::tempdir().unwrap();
    let (work, hist) = (t.path().join("work"), t.path().join("hist"));
    named(&work_dir(&work), "one", "One");
    let entry = clear_in(&work, &hist, "org", "one", at(11, 9, 30, 12), false).unwrap();
    let path = hist.join("20261211T093012Z").join("one").join(RECORD);
    let mut value: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    value["area"] = serde_json::json!("X");
    std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    let back: SkillHistoryEntry = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(back, entry);
}
