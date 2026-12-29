//! Scripts and results live on THIS machine and nowhere else. These
//! tests pin the round trip and the two rules that matter: a run always
//! records the verdict the human gave (never one the machine inferred),
//! and nothing here carries a plan, suite or test-point id. The one
//! exception is `published` (a run id and web url, set only after a
//! person presses Send in `autorun::publish`) - proof of where a run
//! landed, never a foothold for driving Azure DevOps from here.

use v2_lib::autorun::store::{
    clear_order, clear_runs, clear_scripts, downloads_dir, load_order, save_order, empty_supervised_downloads, list_runs, load_run, load_script,
    load_shot, new_run_id, supervised_downloads_dir, sweep_orphan_downloads,
    safe_shot_name, save_run, save_script, save_scripts_atomically, save_scripts_checked, prune_shots_to, save_shot,
    script_version, set_checked, set_suspected_defect, SaveScriptsError, ScriptReads,
};
use v2_lib::autorun::{CaseRecord, CaseScript, LocalRun, PublishedRun, StepRecord, StepScript, SuspectedDefect};
use v2_lib::browser::actions::{Action, ActionOutcome};

struct TempDir(std::path::PathBuf);

impl TempDir {
    fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let n = N.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("tcm-autorun-test-{nanos}-{n}"));
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
    fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn script() -> CaseScript {
    CaseScript {
        case_id: 201,
        title: "Valid login".to_string(),
        account: None,
        area: None,
        steps: vec![StepScript {
            step_number: 1,
            actions: vec![
                Action::Navigate { url: "https://app.invalid/login".to_string() },
                Action::Fill { selector: "#user".into(), value: "kim".to_string(), sensitive: false },
                Action::Click { selector: "text=Sign in".into() },
                Action::CheckText { value: "Dashboard".to_string(), sensitive: false },
            ],
            unchecked: None,
            cleanup: false,
            because: Vec::new(), by_auto_run: false,
        }],
        repairs: 0,
        last_repair: None,
        suspected_defect: None,
        no_save: false,
        preconditions: vec![],
        precondition_repairs: vec![],
        needs_records: vec![],
        setup: None,
        changes: vec![],
        needs_unchanged: vec![],
        needs_state: Default::default(),
        saved_at: None,
        fail_on_unexpected_dialog: false,
        page_errors: None, ignore_page_errors: vec![], organization: None, project: None, checked: false, checks: 0, given_up: Vec::new(), unfired_guards: Vec::new(), cleared_defect: None, written_for: None, flaky: None, cleanup: Vec::new(),
    }
}

#[test]
fn a_script_round_trips_by_case_id() {
    let dir = TempDir::new();
    save_script(dir.path(), &script()).unwrap();
    let back = load_script(dir.path(), 201).unwrap().unwrap();
    assert_eq!(back, script());
}

#[test]
fn a_case_with_no_script_reads_as_none_not_an_error() {
    let dir = TempDir::new();
    assert!(load_script(dir.path(), 999).unwrap().is_none());
}

#[test]
fn run_ids_are_unique() {
    assert_ne!(new_run_id(), {
        std::thread::sleep(std::time::Duration::from_millis(2));
        new_run_id()
    });
}

/// The verdict is whatever the human typed in. Nothing in this module
/// may infer one from the outcomes - that is the whole point of a
/// supervised runner.
#[test]
fn a_run_round_trips_with_the_humans_verdict() {
    let dir = TempDir::new();
    let run = LocalRun { video_unavailable: false, changed_cases: vec![], suite: None,
        id: "run-1".to_string(),
        pbi_id: 42,
        started_at: "1786000000000".to_string(),
        cases: vec![CaseRecord { video: None, video_marks: None,
            bugs: vec![],
            case_id: 201,
            title: "Valid login".to_string(),
            verdict: "Failed".to_string(),
            note: "the dashboard came up but the name was wrong".to_string(),
            steps: vec![StepRecord {
                step_number: 1,
                // Every action succeeded and the human still said Failed.
                outcomes: vec![ActionOutcome {
                    ok: true,
                    detail: "clicked Sign in".to_string(),
                    screenshot: None,
                    harness: false,
                    component: None,
                    ..Default::default()
                }],
                screenshot: None,
                downloads: vec![],
                tab: None,
                dialog: None,
                components: Vec::new(), duration_ms: None,
            }],
            proposed: String::new(),
            reason: String::new(),
            duration_ms: None,
            account: None,
            retried: None,
            notice: None, built: Vec::new(), not_listed: Vec::new(), closed_errors: Default::default(),
            product_bugs: Vec::new(),
            page_errors_seen: 0, phases: None, cleanup: None,
        }],
        mode: String::new(),
        published: None,
        environment: None,
        resets: vec![],
        network_pauses: vec![],
    };
    save_run(dir.path(), &run).unwrap();

    let all = list_runs(dir.path());
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].cases[0].verdict, "Failed");
    assert_eq!(all[0].cases[0].steps[0].outcomes[0].ok, true);
}

#[test]
fn runs_come_back_newest_first() {
    let dir = TempDir::new();
    for (id, at) in [("run-1", "1000"), ("run-2", "3000"), ("run-3", "2000")] {
        save_run(
            dir.path(),
            &LocalRun { video_unavailable: false, changed_cases: vec![], suite: None,
                id: id.to_string(),
                pbi_id: 42,
                started_at: at.to_string(),
                cases: vec![],
                mode: String::new(),
                published: None,
                environment: None,
                resets: vec![],
                network_pauses: vec![],
            },
        )
        .unwrap();
    }
    let ids: Vec<String> = list_runs(dir.path()).into_iter().map(|r| r.id).collect();
    assert_eq!(ids, vec!["run-2", "run-3", "run-1"]);
}

/// An unreadable file is skipped, not a panic and not a lost list - one
/// corrupt run must never hide every other run from the results view.
#[test]
fn a_corrupt_run_file_is_skipped_rather_than_fatal() {
    let dir = TempDir::new();
    save_run(
        dir.path(),
        &LocalRun { video_unavailable: false, changed_cases: vec![], suite: None,
            id: "good".to_string(),
            pbi_id: 1,
            started_at: "1".to_string(),
            cases: vec![],
            mode: String::new(),
            published: None,
            environment: None,
            resets: vec![],
            network_pauses: vec![],
        },
    )
    .unwrap();
    std::fs::write(dir.path().join("runs").join("broken.json"), "{ not json").unwrap();
    let all = list_runs(dir.path());
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].id, "good");
}

fn one_step_script(case_id: i32, title: &str) -> CaseScript {
    CaseScript {
        case_id,
        title: title.to_string(),
        account: None,
        area: None,
        steps: vec![StepScript {
            step_number: 1,
            actions: vec![Action::CheckText { value: "ok".to_string(), sensitive: false }],
            unchecked: None,
            cleanup: false,
            because: Vec::new(), by_auto_run: false,
        }],
        repairs: 0,
        last_repair: None,
        suspected_defect: None,
        no_save: false,
        preconditions: vec![],
        precondition_repairs: vec![],
        needs_records: vec![],
        setup: None,
        changes: vec![],
        needs_unchanged: vec![],
        needs_state: Default::default(),
        saved_at: None,
        fail_on_unexpected_dialog: false,
        page_errors: None, ignore_page_errors: vec![], organization: None, project: None, checked: false, checks: 0, given_up: Vec::new(), unfired_guards: Vec::new(), cleared_defect: None, written_for: None, flaky: None, cleanup: Vec::new(),
    }
}

/// The whole point of the shared helper: every entry lands, and it lands
/// with the write-then-rename shape, not a direct write.
#[test]
fn a_bundle_saves_every_entry() {
    let dir = TempDir::new();
    let bundle = vec![one_step_script(101, "First"), one_step_script(102, "Second")];
    save_scripts_atomically(dir.path(), &bundle).unwrap();
    assert_eq!(load_script(dir.path(), 101).unwrap().unwrap().title, "First");
    assert_eq!(load_script(dir.path(), 102).unwrap().unwrap().title, "Second");
}

/// `case-0.json` or `case--3.json` can never correspond to a real work
/// item - saving one would report success for a script that can never be
/// matched back up.
#[test]
fn a_case_id_that_cannot_be_a_real_work_item_is_rejected() {
    let dir = TempDir::new();
    for bad_id in [0, -1, -100] {
        let err = save_scripts_atomically(dir.path(), &[one_step_script(bad_id, "Bad")])
            .expect_err(&format!("case id {bad_id} was accepted"));
        assert!(matches!(err, SaveScriptsError::Invalid(_)));
    }
}

/// Two entries for the same case in one bundle is ambiguous - "last wins"
/// silently is worse than refusing and asking which one was meant.
#[test]
fn a_duplicate_case_id_within_one_bundle_is_rejected() {
    let dir = TempDir::new();
    let bundle = vec![one_step_script(55, "First"), one_step_script(55, "Second")];
    let err = save_scripts_atomically(dir.path(), &bundle).expect_err("duplicate was accepted");
    assert!(matches!(err, SaveScriptsError::Invalid(_)));
    assert!(
        load_script(dir.path(), 55).unwrap().is_none(),
        "a duplicate bundle wrote something anyway"
    );
}

/// A script with no steps runs nothing - saving it would earn a "Script
/// ready" badge for a case that has nothing behind it.
#[test]
fn a_script_with_no_steps_is_rejected() {
    let dir = TempDir::new();
    let bundle = vec![CaseScript { case_id: 9, title: "Empty".to_string(), account: None, area: None, steps: vec![], repairs: 0, last_repair: None, suspected_defect: None, no_save: false, preconditions: vec![], precondition_repairs: vec![], needs_records: vec![], setup: None, changes: vec![], needs_unchanged: vec![], needs_state: Default::default(), saved_at: None, fail_on_unexpected_dialog: false, page_errors: None, ignore_page_errors: vec![], organization: None, project: None, checked: false, checks: 0, given_up: Vec::new(), unfired_guards: Vec::new(), cleared_defect: None, written_for: None, flaky: None, cleanup: Vec::new() }];
    let err = save_scripts_atomically(dir.path(), &bundle).expect_err("empty steps were accepted");
    assert!(matches!(err, SaveScriptsError::Invalid(_)));
}

/// Two entries for the same step number within one script is the same
/// ambiguity as a duplicate case id, one level down - a reader (or the
/// `autorun::edits` gate, which builds a map keyed by step_number) cannot
/// tell which of the two is the real step, so no path may save either.
#[test]
fn a_duplicate_step_number_within_one_script_is_rejected() {
    let dir = TempDir::new();
    let bundle = vec![CaseScript {
        case_id: 70,
        title: "Duplicate step".to_string(),
        account: None,
        area: None,
        steps: vec![
            StepScript { step_number: 1, actions: vec![Action::CheckText { value: "a".to_string(), sensitive: false }], unchecked: None, cleanup: false, because: Vec::new(), by_auto_run: false },
            StepScript { step_number: 1, actions: vec![Action::CheckText { value: "b".to_string(), sensitive: false }], unchecked: None, cleanup: false, because: Vec::new(), by_auto_run: false },
        ],
        repairs: 0,
        last_repair: None,
        suspected_defect: None,
        no_save: false,
        preconditions: vec![],
        precondition_repairs: vec![],
        needs_records: vec![],
        setup: None,
        changes: vec![],
        needs_unchanged: vec![],
        needs_state: Default::default(),
        saved_at: None,
        fail_on_unexpected_dialog: false,
        page_errors: None, ignore_page_errors: vec![], organization: None, project: None, checked: false, checks: 0, given_up: Vec::new(), unfired_guards: Vec::new(), cleared_defect: None, written_for: None, flaky: None, cleanup: Vec::new(),
    }];
    let err = save_scripts_atomically(dir.path(), &bundle).expect_err("duplicate step number was accepted");
    assert!(matches!(err, SaveScriptsError::Invalid(_)));
    assert_eq!(err.to_string(), "case 70: step 1 appears more than once");
    assert!(
        load_script(dir.path(), 70).unwrap().is_none(),
        "a script with a duplicate step number wrote something anyway"
    );
}

/// A step with no ACTIONS is a different thing entirely - the guide tells
/// an assistant to leave a step like this for a manual check rather than
/// invent a check that proves nothing. That must keep saving cleanly.
#[test]
fn a_step_with_no_actions_is_still_accepted() {
    let dir = TempDir::new();
    let bundle = vec![CaseScript {
        case_id: 60,
        title: "Manual step included".to_string(),
        account: None,
        area: None,
        steps: vec![StepScript { step_number: 1, actions: vec![], unchecked: None, cleanup: false, because: Vec::new(), by_auto_run: false }],
        repairs: 0,
        last_repair: None,
        suspected_defect: None,
        no_save: false,
        preconditions: vec![],
        precondition_repairs: vec![],
        needs_records: vec![],
        setup: None,
        changes: vec![],
        needs_unchanged: vec![],
        needs_state: Default::default(),
        saved_at: None,
        fail_on_unexpected_dialog: false,
        page_errors: None, ignore_page_errors: vec![], organization: None, project: None, checked: false, checks: 0, given_up: Vec::new(), unfired_guards: Vec::new(), cleared_defect: None, written_for: None, flaky: None, cleanup: Vec::new(),
    }];
    save_scripts_atomically(dir.path(), &bundle).unwrap();
    assert!(load_script(dir.path(), 60).unwrap().is_some());
}

/// A locator that names nothing, or a javascript: address, is refused
/// where the script is saved - not discovered halfway through a run.
#[test]
fn a_script_with_an_invalid_action_is_refused_whole() {
    let dir = tempfile::tempdir().unwrap();
    let script: v2_lib::autorun::CaseScript = serde_json::from_value(serde_json::json!({
        "case_id": 501,
        "title": "t",
        "steps": [
            { "step_number": 1, "actions": [{ "kind": "check_text", "value": "ok" }] },
            { "step_number": 2, "actions": [
                { "kind": "check_text", "value": "ok" },
                { "kind": "click", "selector": { "name": "Save" } }
            ] }
        ]
    }))
    .unwrap();
    let err = v2_lib::autorun::store::save_scripts_atomically(dir.path(), &[script]).unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("case 501 step 2 action 2"), "{msg}");
    assert!(v2_lib::autorun::store::load_script(dir.path(), 501).unwrap().is_none(), "nothing may be written");
}

/// The real atomicity claim, exercised directly against the store rather
/// than through the bridge route: case 101's target is pre-occupied by a
/// directory, so its write can never land. Case 100 - which validates and
/// would otherwise write cleanly - must not end up on disk either.
#[test]
fn a_write_failure_for_one_entry_leaves_none_of_the_bundle_behind() {
    let dir = TempDir::new();
    let scripts_dir = dir.path().join("scripts");
    std::fs::create_dir_all(&scripts_dir).unwrap();
    std::fs::create_dir_all(scripts_dir.join("case-101.json")).unwrap();

    let bundle = vec![one_step_script(100, "Would succeed"), one_step_script(101, "Blocked")];
    let err = save_scripts_atomically(dir.path(), &bundle).expect_err("the write should fail");
    assert!(matches!(err, SaveScriptsError::Io(_)));
    assert!(
        load_script(dir.path(), 100).unwrap().is_none(),
        "case 100 was written even though case 101 in the same bundle could not be"
    );
}

/// A script as the store holds it: written raw, with the moment it was saved.
fn stamped(case_id: i32, at: &str) -> CaseScript {
    CaseScript { saved_at: Some(at.to_string()), ..one_step_script(case_id, "Stamped") }
}

/// What a save's gates read of a case: its version now, `None` for no script.
fn read_of(root: &std::path::Path, case_id: i32) -> (i32, Option<String>) {
    (case_id, load_script(root, case_id).unwrap().map(|s| script_version(&s)))
}

/// Two saves of one case can overlap: both read the script, one writes, the
/// other would then overwrite it unseen. The write re-checks what was read.
#[test]
fn a_script_changed_after_its_gates_read_it_is_not_saved() {
    let dir = TempDir::new();
    save_script(dir.path(), &stamped(70, "2026-10-23T10:00:00Z")).unwrap();
    let read = vec![read_of(dir.path(), 70)];
    save_script(dir.path(), &stamped(70, "2026-10-23T10:00:05Z")).unwrap();

    let err = save_scripts_checked(dir.path(), &[one_step_script(70, "Mine")], &read).expect_err("the changed script was overwritten");
    assert!(
        matches!(&err, SaveScriptsError::Changed { case_id: 70, saved_at: Some(t) } if t == "2026-10-23T10:00:05Z"),
        "{err:?}"
    );
    assert_eq!(
        err.to_string(),
        "case 70 changed while this save was checked (saved at 2026-10-23T10:00:05Z) - read it again and save again"
    );
    let on_disk = load_script(dir.path(), 70).unwrap().unwrap();
    assert_eq!(on_disk.saved_at.as_deref(), Some("2026-10-23T10:00:05Z"), "the other save must still be there");
    assert_eq!(on_disk.title, "Stamped");
}

/// Two saves inside one second carry the same stamp; they are still told apart.
#[test]
fn two_saves_in_the_same_second_are_told_apart() {
    let dir = TempDir::new();
    save_script(dir.path(), &stamped(78, "2026-10-23T10:00:00Z")).unwrap();
    let read = vec![read_of(dir.path(), 78)];
    save_script(dir.path(), &CaseScript { title: "Theirs".into(), ..stamped(78, "2026-10-23T10:00:00Z") }).unwrap();
    let err = save_scripts_checked(dir.path(), &[one_step_script(78, "Mine")], &read).expect_err("a same-second change was overwritten");
    assert!(matches!(&err, SaveScriptsError::Changed { case_id: 78, .. }), "{err:?}");
    assert_eq!(load_script(dir.path(), 78).unwrap().unwrap().title, "Theirs");
}

/// A run's outcome flips `checked` without moving the stamp; a save that
/// read the old flag must not write it back over the new one.
#[test]
fn a_checked_flip_after_the_read_is_a_change() {
    let dir = TempDir::new();
    save_script(dir.path(), &CaseScript { checked: true, ..stamped(79, "2026-10-23T10:00:00Z") }).unwrap();
    let read = vec![read_of(dir.path(), 79)];
    set_checked(dir.path(), 79, false).unwrap();
    let err = save_scripts_checked(dir.path(), &[CaseScript { checked: true, ..one_step_script(79, "Mine") }], &read)
        .expect_err("a failed run's flag was overwritten");
    assert!(matches!(&err, SaveScriptsError::Changed { case_id: 79, saved_at: Some(t) } if t == "2026-10-23T10:00:00Z"), "{err:?}");
    assert!(!load_script(dir.path(), 79).unwrap().unwrap().checked);
}

/// A suspected-defect mark is re-read from disk by the write itself, so a
/// mark set meanwhile is kept and is no reason to refuse.
#[test]
fn a_mark_set_after_the_read_is_not_a_change() {
    let dir = TempDir::new();
    save_script(dir.path(), &stamped(80, "2026-10-23T10:00:00Z")).unwrap();
    let read = vec![read_of(dir.path(), 80)];
    let mark = SuspectedDefect { step_number: 1, note: "the app".into(), marked_at: "1".into() };
    set_suspected_defect(dir.path(), 80, Some(mark.clone())).unwrap();
    save_scripts_checked(dir.path(), &[one_step_script(80, "Mine")], &read).unwrap();
    let on_disk = load_script(dir.path(), 80).unwrap().unwrap();
    assert_eq!(on_disk.title, "Mine");
    assert_eq!(on_disk.suspected_defect, Some(mark), "the mark set meanwhile was dropped");
}

/// A save whose bundle was built from an older read of the script (a repair's
/// patch is merged onto the saved script before the gates run) is refused
/// even though the gates themselves read a newer one.
#[test]
fn a_bundle_built_from_an_older_read_is_refused_though_its_gate_read_is_newer() {
    let dir = TempDir::new();
    save_script(dir.path(), &stamped(81, "2026-10-23T10:00:00Z")).unwrap();
    let reads = ScriptReads::new();
    // The request is parsed: the saved script is read for the patch.
    reads.load(dir.path(), 81).unwrap().unwrap();
    // Another save lands; then the gates read the script.
    save_script(dir.path(), &CaseScript { title: "Theirs".into(), ..stamped(81, "2026-10-23T10:00:07Z") }).unwrap();
    let gate_read = reads.load(dir.path(), 81).unwrap();
    assert_eq!(gate_read.unwrap().title, "Theirs");
    let existing = load_script(dir.path(), 81).unwrap();
    let token = reads.first_version(81, existing.as_ref());
    assert_ne!(token, existing.as_ref().map(script_version), "the later read replaced the first");
    let err = save_scripts_checked(dir.path(), &[one_step_script(81, "Mine")], &[(81, token)])
        .expect_err("a bundle built from an older read was saved");
    assert!(matches!(&err, SaveScriptsError::Changed { case_id: 81, .. }), "{err:?}");
    assert_eq!(load_script(dir.path(), 81).unwrap().unwrap().title, "Theirs");
}

/// A case nothing read before the gates takes its version from the gate's read;
/// a case with no script has none.
#[test]
fn a_case_not_read_early_takes_the_gates_read() {
    let dir = TempDir::new();
    save_script(dir.path(), &stamped(82, "2026-10-23T10:00:00Z")).unwrap();
    let reads = ScriptReads::new();
    let existing = load_script(dir.path(), 82).unwrap();
    assert_eq!(reads.first_version(82, existing.as_ref()), existing.as_ref().map(script_version));
    assert_eq!(reads.first_version(83, None), None);
    // A case with no script, read early, stays "none" though one is made after.
    assert!(reads.load(dir.path(), 84).unwrap().is_none());
    save_script(dir.path(), &stamped(84, "2026-10-23T10:00:00Z")).unwrap();
    let now = load_script(dir.path(), 84).unwrap();
    assert_eq!(reads.first_version(84, now.as_ref()), None);
}

/// One changed case refuses the whole bundle: nothing of it lands.
#[test]
fn a_refused_checked_save_writes_none_of_its_bundle() {
    let dir = TempDir::new();
    save_script(dir.path(), &stamped(71, "2026-10-23T10:00:00Z")).unwrap();
    let read = vec![(72, None), read_of(dir.path(), 71)];
    save_script(dir.path(), &stamped(71, "2026-10-23T10:00:05Z")).unwrap();
    let err = save_scripts_checked(dir.path(), &[one_step_script(72, "New"), one_step_script(71, "Old")], &read)
        .expect_err("a changed case was saved over");
    assert!(matches!(err, SaveScriptsError::Changed { case_id: 71, .. }), "{err:?}");
    assert!(load_script(dir.path(), 72).unwrap().is_none(), "case 72 landed beside a refused case");
}

/// A script that did not exist when the gates looked, and does now, is a change.
#[test]
fn a_script_made_meanwhile_is_a_change() {
    let dir = TempDir::new();
    let read = vec![(73, None)];
    save_script(dir.path(), &stamped(73, "2026-10-23T10:00:00Z")).unwrap();
    let err = save_scripts_checked(dir.path(), &[one_step_script(73, "Mine")], &read).expect_err("saved over a new script");
    assert!(
        matches!(&err, SaveScriptsError::Changed { case_id: 73, saved_at: Some(t) } if t == "2026-10-23T10:00:00Z"),
        "{err:?}"
    );
}

/// A script the gates read and that is gone now says it was deleted.
#[test]
fn a_script_deleted_meanwhile_is_a_change() {
    let dir = TempDir::new();
    save_script(dir.path(), &stamped(74, "2026-10-23T10:00:00Z")).unwrap();
    let read = vec![read_of(dir.path(), 74)];
    clear_scripts(dir.path(), &[74]).unwrap();
    let err = save_scripts_checked(dir.path(), &[one_step_script(74, "Mine")], &read).expect_err("saved over a deleted script");
    assert!(matches!(&err, SaveScriptsError::Changed { case_id: 74, saved_at: None }), "{err:?}");
    assert_eq!(
        err.to_string(),
        "case 74 changed while this save was checked (it was deleted) - read it again and save again"
    );
    assert!(load_script(dir.path(), 74).unwrap().is_none());
}

/// A script saved before saves were stamped is still a script: deleting it
/// between the read and the write is a change, like any other.
#[test]
fn an_unstamped_script_deleted_meanwhile_is_a_change() {
    let dir = TempDir::new();
    save_script(dir.path(), &CaseScript { saved_at: None, ..one_step_script(85, "Old") }).unwrap();
    let read = vec![read_of(dir.path(), 85)];
    assert!(read[0].1.is_some(), "an unstamped script must still have a version");
    clear_scripts(dir.path(), &[85]).unwrap();
    let err = save_scripts_checked(dir.path(), &[one_step_script(85, "Mine")], &read).expect_err("a deleted legacy script came back");
    assert!(matches!(&err, SaveScriptsError::Changed { case_id: 85, saved_at: None }), "{err:?}");
    assert!(load_script(dir.path(), 85).unwrap().is_none());
}

#[test]
fn an_unchanged_script_saves() {
    let dir = TempDir::new();
    save_script(dir.path(), &stamped(75, "2026-10-23T10:00:00Z")).unwrap();
    let read = vec![read_of(dir.path(), 75), (76, None)];
    save_scripts_checked(dir.path(), &[one_step_script(75, "Again"), one_step_script(76, "New")], &read).unwrap();
    assert_eq!(load_script(dir.path(), 75).unwrap().unwrap().title, "Again");
    assert!(load_script(dir.path(), 76).unwrap().is_some());
}

/// A script saved before saves were stamped still saves while it stays as read.
#[test]
fn an_unstamped_script_that_stays_as_read_saves() {
    let dir = TempDir::new();
    save_script(dir.path(), &CaseScript { saved_at: None, ..one_step_script(77, "Old") }).unwrap();
    let read = vec![read_of(dir.path(), 77)];
    save_scripts_checked(dir.path(), &[one_step_script(77, "Again")], &read).unwrap();
    assert_eq!(load_script(dir.path(), 77).unwrap().unwrap().title, "Again");
}

/// A script that cannot be read when the save is checked is not "deleted":
/// the save says so, and writes nothing.
#[test]
fn a_script_that_cannot_be_read_is_said_so() {
    let dir = TempDir::new();
    save_script(dir.path(), &stamped(86, "2026-10-23T10:00:00Z")).unwrap();
    let read = vec![read_of(dir.path(), 86)];
    std::fs::write(dir.path().join("scripts").join("case-86.json"), "{ not json").unwrap();
    let err = save_scripts_checked(dir.path(), &[one_step_script(86, "Mine")], &read).expect_err("saved over an unreadable script");
    assert!(matches!(&err, SaveScriptsError::Unreadable { case_id: 86 }), "{err:?}");
    assert_eq!(err.to_string(), "case 86 could not be read while this save was checked - try again");
    assert_eq!(std::fs::read_to_string(dir.path().join("scripts").join("case-86.json")).unwrap(), "{ not json");
}

#[test]
fn a_shot_is_saved_under_a_safe_name_and_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let name = save_shot(dir.path(), &[0xFF, 0xD8, 0xFF, 0x00]).unwrap();
    assert!(safe_shot_name(&name), "{name}");
    assert!(dir.path().join("shots").join(&name).is_file());
    assert_eq!(load_shot(dir.path(), &name).unwrap(), vec![0xFF, 0xD8, 0xFF, 0x00]);
}

/// The name arrives from the webview. It must never be able to read a file
/// outside the shots folder.
#[test]
fn a_shot_name_cannot_leave_the_shots_folder() {
    for bad in ["../runs/run-1.json", "shot-1.jpg/../../x", "C:\\x.jpg", "shot-1.png", "", "shot-..jpg", "x.jpg"] {
        assert!(!safe_shot_name(bad), "{bad:?} was accepted");
    }
    let dir = tempfile::tempdir().unwrap();
    assert!(load_shot(dir.path(), "../runs/run-1.json").is_err());
}

/// What saving a shot used to do: write it, then prune to `keep`. The
/// prune rules are unchanged; only when they run moved.
fn save_and_prune(root: &std::path::Path, bytes: &[u8], keep: usize) -> Result<String, String> {
    let name = save_shot(root, bytes)?;
    prune_shots_to(root, keep);
    Ok(name)
}

/// Screenshots are evidence for the run in front of the person, not an
/// archive. Only the newest are kept, so the folder (and the app's backup
/// of it) cannot grow without limit.
#[test]
fn only_the_newest_shots_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let mut names = vec![];
    for i in 0..5u8 {
        names.push(save_and_prune(dir.path(), &[i], 3).unwrap());
    }
    let mut left: Vec<String> = std::fs::read_dir(dir.path().join("shots"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    left.sort();
    assert_eq!(left, names[2..].to_vec(), "the three newest stay");
}

/// The write already landed on disk by the time pruning runs. Whatever
/// pruning keeps or drops, the caller must still learn the name of the
/// file that exists - losing it would mean an outcome points at a
/// screenshot nobody can find.
#[test]
fn saving_still_returns_the_name_even_keeping_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let name = save_and_prune(dir.path(), &[1, 2, 3], 0).unwrap();
    assert!(safe_shot_name(&name), "{name}");
}

/// A shot referenced by an unpublished run's own steps must survive
/// pruning even when it is the oldest thing in the folder - it is
/// evidence for a run nobody has sent yet, not disposable. Once that run
/// IS published, its pictures are no longer protected and the next prune
/// is free to drop them like any other old shot.
#[test]
fn an_unpublished_runs_own_shots_survive_pruning_and_are_freed_once_sent() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let shot_a = save_and_prune(root, b"A", 2).unwrap();
    let mut run = LocalRun { video_unavailable: false, changed_cases: vec![], suite: None,
        id: "run-1".into(),
        pbi_id: 1,
        started_at: "1".into(),
        mode: "unattended".into(),
        published: None,
        cases: vec![CaseRecord { video: None, video_marks: None,
            bugs: vec![],
            case_id: 1,
            title: "t".into(),
            verdict: "".into(),
            note: "".into(),
            steps: vec![StepRecord { step_number: 1, outcomes: vec![], screenshot: Some(shot_a.clone()), downloads: vec![], tab: None, dialog: None, components: Vec::new(), duration_ms: None }],
            proposed: "".into(),
            reason: "".into(),
            duration_ms: None,
            account: None,
            retried: None,
            notice: None, built: Vec::new(), not_listed: Vec::new(), closed_errors: Default::default(),
            product_bugs: Vec::new(),
            page_errors_seen: 0, phases: None, cleanup: None,
        }],
        environment: None,
        resets: vec![],
        network_pauses: vec![],
    };
    save_run(root, &run).unwrap();

    // More new shots than `keep` - without the guard, shot A (the oldest
    // file in the folder) would be pruned away first.
    for i in 0..5u8 {
        save_and_prune(root, &[i], 2).unwrap();
    }
    assert!(
        root.join("shots").join(&shot_a).is_file(),
        "an unpublished run's own picture must never be pruned"
    );

    // Once the run is sent, its picture is no longer protected.
    run.published = Some(PublishedRun { run_id: 1, web_url: "https://x/run/1".into(), at: "1".into() });
    save_run(root, &run).unwrap();
    for i in 5..8u8 {
        save_and_prune(root, &[i], 2).unwrap();
    }
    assert!(
        !root.join("shots").join(&shot_a).is_file(),
        "a sent run's picture is no longer protected and should have been pruned"
    );
}

/// Pruning only ever touches files that look like screenshots - anything
/// else in the shots folder is left alone.
#[test]
fn a_non_screenshot_file_in_the_shots_folder_survives_pruning() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("shots")).unwrap();
    std::fs::write(dir.path().join("shots").join("notes.txt"), b"not a screenshot").unwrap();
    for i in 0..3u8 {
        save_and_prune(dir.path(), &[i], 1).unwrap();
    }
    assert!(dir.path().join("shots").join("notes.txt").is_file());
}

/// A script names its account by key, and one that names none still writes
/// and reads back exactly as it always did.
#[test]
fn a_script_may_name_an_account_and_one_without_is_written_as_before() {
    let with: v2_lib::autorun::CaseScript = serde_json::from_value(serde_json::json!({
        "case_id": 7, "title": "t", "account": "hr.supervisor",
        "steps": [{ "step_number": 1, "actions": [{ "kind": "sign_in", "account": "emp" }] }]
    })).unwrap();
    assert_eq!(with.account.as_deref(), Some("hr.supervisor"));
    let without: v2_lib::autorun::CaseScript = serde_json::from_value(serde_json::json!({
        "case_id": 8, "title": "t", "steps": [{ "step_number": 1, "actions": [{ "kind": "check_text", "value": "ok" }] }]
    })).unwrap();
    assert_eq!(without.account, None);
    assert!(serde_json::to_value(&without).unwrap().get("account").is_none());
}

/// Saving checks the FORM of an account key (and refuses a login typed
/// straight into a script), but never whether the account exists - that is
/// checked only when the script actually runs.
#[test]
fn a_bad_account_key_or_a_login_placeholder_in_a_script_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let save = |v: serde_json::Value| {
        let sc: v2_lib::autorun::CaseScript = serde_json::from_value(v).unwrap();
        v2_lib::autorun::store::save_scripts_atomically(dir.path(), &[sc]).map_err(|e| e.to_string())
    };
    let step = serde_json::json!([{ "step_number": 1, "actions": [{ "kind": "check_text", "value": "ok" }] }]);
    let bad_key = save(serde_json::json!({ "case_id": 1, "title": "t", "account": "HR Admin", "steps": step })).unwrap_err();
    assert!(bad_key.contains("case 1") && bad_key.contains("HR Admin"), "{bad_key}");
    let bad_action = save(serde_json::json!({ "case_id": 1, "title": "t", "steps": [{ "step_number": 2, "actions": [
        { "kind": "sign_in", "account": "Nope Nope" }] }] })).unwrap_err();
    assert!(bad_action.contains("case 1 step 2 action 1"), "{bad_action}");
    let placeholder = save(serde_json::json!({ "case_id": 1, "title": "t", "steps": [{ "step_number": 1, "actions": [
        { "kind": "fill", "selector": "#p", "value": "{{password}}" }] }] })).unwrap_err();
    assert!(placeholder.contains("sign-in recipe"), "{placeholder}");
    // An account that does not exist on THIS machine is fine to save.
    assert!(save(serde_json::json!({ "case_id": 1, "title": "t", "account": "someone.elses", "steps": step })).is_ok());
}

/// A run file saved before unattended runs existed has none of the new
/// fields. It must still load, and a supervised run must still be written
/// with exactly the shape it always had - no new keys appear just because
/// the type now knows how to carry them.
#[test]
fn a_run_file_written_before_unattended_runs_still_loads_and_is_rewritten_unchanged() {
    let old = serde_json::json!({
        "id": "run-1", "pbi_id": 42, "started_at": "1700000000000",
        "cases": [{ "case_id": 7, "title": "t", "verdict": "Passed", "note": "",
                    "steps": [{ "step_number": 1, "outcomes": [{ "ok": true, "detail": "ok" }] }] }]
    });
    let run: v2_lib::autorun::LocalRun = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(run.mode, "");
    assert!(run.published.is_none());
    assert_eq!(run.cases[0].proposed, "");
    assert_eq!(serde_json::to_value(&run).unwrap(), old, "a supervised run must be written exactly as before");
}

/// A script saved before this plan has neither `unchecked` nor `repairs`
/// in its JSON, and one saved before `last_repair` existed has none of
/// that either. All three must still load with their defaults, and be
/// written back byte-for-byte identical - the new fields never appear
/// just because the type now knows how to carry them.
#[test]
fn a_script_saved_before_this_plan_is_written_exactly_as_before() {
    let old = serde_json::json!({ "case_id": 7, "title": "t",
        "steps": [{ "step_number": 1, "actions": [{ "kind": "check_text", "value": "ok" }] }] });
    let sc: v2_lib::autorun::CaseScript = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(sc.repairs, 0);
    assert_eq!(sc.last_repair, None);
    assert_eq!(sc.steps[0].unchecked, None);
    // Nor the shared-state marks, which every script before them lacks.
    assert!(sc.changes.is_empty());
    assert!(sc.needs_unchanged.is_empty());
    assert_eq!(serde_json::to_value(&sc).unwrap(), old);
    // Through the store too: written back to the file byte for byte.
    let dir = TempDir::new();
    let text = serde_json::to_string_pretty(&sc).unwrap();
    save_script(dir.path(), &sc).unwrap();
    let back = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!(back, sc);
    save_script(dir.path(), &back).unwrap();
    assert_eq!(std::fs::read_to_string(dir.path().join("scripts").join("case-7.json")).unwrap(), text);
    assert!(!text.contains("changes") && !text.contains("needs_unchanged"), "{text}");
}

/// `unchecked` round-trips with `repairs` and `last_repair`, and a blank
/// reason (an assistant that filled the field but said nothing) is
/// refused at save time the same way a missing one would be.
#[test]
fn an_unchecked_step_needs_a_reason_and_repairs_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let mut sc: v2_lib::autorun::CaseScript = serde_json::from_value(serde_json::json!({ "case_id": 7, "title": "t", "repairs": 2, "last_repair": "the toast lost its id",
        "steps": [{ "step_number": 1, "actions": [{ "kind": "navigate", "url": "https://a.example/" }], "unchecked": "the PDF preview cannot be read" }] })).unwrap();
    v2_lib::autorun::store::save_scripts_atomically(dir.path(), std::slice::from_ref(&sc)).unwrap();
    let back = v2_lib::autorun::store::load_script(dir.path(), 7).unwrap().unwrap();
    // Every save stamps when it happened; everything else round-trips.
    assert!(back.saved_at.is_some(), "the save was not stamped");
    sc.saved_at = back.saved_at.clone();
    assert_eq!(back, sc);
    assert_eq!(back.last_repair.as_deref(), Some("the toast lost its id"));
    sc.steps[0].unchecked = Some("   ".into());
    let err = v2_lib::autorun::store::save_scripts_atomically(dir.path(), std::slice::from_ref(&sc)).unwrap_err().to_string();
    assert!(err.contains("case 7 step 1") && err.contains("reason"), "{err}");
}

/// An unattended run's proposal travels apart from `verdict`, which stays
/// the human's word alone - the machine never fills it in, even in a
/// replay.
#[test]
fn an_unattended_run_keeps_the_proposal_apart_from_the_verdict() {
    let dir = tempfile::tempdir().unwrap();
    let run: v2_lib::autorun::LocalRun = serde_json::from_value(serde_json::json!({
        "id": "run-2", "pbi_id": 42, "started_at": "1700000000000", "mode": "unattended",
        "cases": [{ "case_id": 7, "title": "t", "verdict": "", "note": "", "proposed": "Failed",
                    "reason": "step 2: button \"Save\" not found", "duration_ms": 8123, "account": "hr.admin",
                    "steps": [{ "step_number": 1, "outcomes": [], "screenshot": "shot-1-000001.jpg" }] }]
    })).unwrap();
    save_run(dir.path(), &run).unwrap();
    let back = load_run(dir.path(), "run-2").unwrap().unwrap();
    assert_eq!(back, run);
    assert_eq!(back.cases[0].verdict, "", "the machine never fills in the verdict");
    assert!(load_run(dir.path(), "run-nope").unwrap().is_none());
    assert!(load_run(dir.path(), "../escape").is_err());
}

// ---- Clearing scripts and results (dev-only Auto Test toolbar) ----------

/// Only the named cases' scripts are removed; everything else on disk is
/// left alone, and asking to clear an id nobody scripted is not an error -
/// it simply does not add to the count.
#[test]
fn clear_scripts_removes_only_the_named_ids_and_a_missing_one_is_fine() {
    let dir = TempDir::new();
    save_script(dir.path(), &one_step_script(1, "One")).unwrap();
    save_script(dir.path(), &one_step_script(2, "Two")).unwrap();
    save_script(dir.path(), &one_step_script(3, "Three")).unwrap();

    let removed = clear_scripts(dir.path(), &[1, 3, 999]).unwrap();
    assert_eq!(removed, 2, "999 has no script on disk - it does not count, and is not an error");
    assert!(load_script(dir.path(), 1).unwrap().is_none());
    assert!(load_script(dir.path(), 2).unwrap().is_some(), "case 2 was not named - it must survive");
    assert!(load_script(dir.path(), 3).unwrap().is_none());
}

/// An empty root - nothing has ever been scripted or run - clears nothing
/// and is not an error either way.
#[test]
fn clear_scripts_and_clear_runs_on_an_empty_root_return_zero() {
    let dir = TempDir::new();
    assert_eq!(clear_scripts(dir.path(), &[1, 2, 3]).unwrap(), 0);
    assert_eq!(clear_runs(dir.path()).unwrap(), 0);
}

/// Every run is removed, including one already sent to Azure DevOps - the
/// record there is the durable one, which is exactly why the confirm the
/// screen shows before calling this says so. Every screenshot goes with
/// them, and the count returned is runs, never shots (one run's evidence
/// can be many pictures).
#[test]
fn clear_runs_removes_every_run_and_shot_published_or_not() {
    let dir = TempDir::new();
    let root = dir.path();
    let shot = save_and_prune(root, b"A", 10).unwrap();
    let unpublished = LocalRun { video_unavailable: false, changed_cases: vec![], suite: None,
        id: "run-1".into(),
        pbi_id: 1,
        started_at: "1".into(),
        mode: "unattended".into(),
        published: None,
        cases: vec![CaseRecord { video: None, video_marks: None,
            bugs: vec![],
            case_id: 1,
            title: "t".into(),
            verdict: "".into(),
            note: "".into(),
            steps: vec![StepRecord { step_number: 1, outcomes: vec![], screenshot: Some(shot.clone()), downloads: vec![], tab: None, dialog: None, components: Vec::new(), duration_ms: None }],
            proposed: "".into(),
            reason: "".into(),
            duration_ms: None,
            account: None,
            retried: None,
            notice: None, built: Vec::new(), not_listed: Vec::new(), closed_errors: Default::default(),
            product_bugs: Vec::new(),
            page_errors_seen: 0, phases: None, cleanup: None,
        }],
        environment: None,
        resets: vec![],
        network_pauses: vec![],
    };
    save_run(root, &unpublished).unwrap();
    let published = LocalRun { video_unavailable: false, changed_cases: vec![], suite: None,
        id: "run-2".into(),
        pbi_id: 1,
        started_at: "2".into(),
        mode: "unattended".into(),
        published: Some(PublishedRun {
            run_id: 42,
            web_url: "https://dev.azure.com/org/proj/_workitems/edit/42".into(),
            at: "2".into(),
        }),
        cases: vec![],
        environment: None,
        resets: vec![],
        network_pauses: vec![],
    };
    save_run(root, &published).unwrap();

    let removed = clear_runs(root).unwrap();
    assert_eq!(removed, 2, "both runs count toward the total, published or not");
    assert!(list_runs(root).is_empty());
    assert!(
        !root.join("shots").join(&shot).is_file(),
        "every screenshot is removed along with the runs, even one an unpublished run still referenced"
    );
}

/// The reports opened from runs go when the runs do - and only the files
/// directly in `reports/`: no folder in it, nothing beside it.
#[test]
fn clear_runs_also_removes_the_report_files_and_nothing_outside_reports() {
    let dir = TempDir::new();
    let root = dir.path();
    let shot = save_and_prune(root, b"A", 10).unwrap();
    let run = LocalRun { video_unavailable: false, changed_cases: vec![], suite: None,
        id: "run-1".into(),
        pbi_id: 1,
        started_at: "1".into(),
        mode: "unattended".into(),
        published: None,
        cases: vec![],
        environment: None,
        resets: vec![],
        network_pauses: vec![],
    };
    save_run(root, &run).unwrap();
    std::fs::create_dir_all(root.join("reports").join("kept-folder")).unwrap();
    std::fs::write(root.join("reports").join("run-1.html"), "<html></html>").unwrap();
    std::fs::write(root.join("reports").join("run-2.html"), "<html></html>").unwrap();
    std::fs::write(root.join("reports").join("kept-folder").join("inner.txt"), "stay").unwrap();
    // Beside reports/, not Auto Test's to clear here.
    std::fs::write(root.join("settings.json"), "{}").unwrap();
    std::fs::create_dir_all(root.join("scripts")).unwrap();
    std::fs::write(root.join("scripts").join("case-9.json"), "{}").unwrap();
    let outside = dir.path().parent().unwrap().join(format!("outside-{}.html", std::process::id()));
    std::fs::write(&outside, "keep").unwrap();

    let removed = clear_runs(root).unwrap();
    assert_eq!(removed, 1, "the count stays runs, not report files");
    assert!(!root.join("reports").join("run-1.html").exists());
    assert!(!root.join("reports").join("run-2.html").exists());
    assert!(!root.join("shots").join(&shot).exists());
    assert!(list_runs(root).is_empty());
    // Only files were swept: the folder inside reports/ and what it holds stay.
    assert_eq!(std::fs::read_to_string(root.join("reports").join("kept-folder").join("inner.txt")).unwrap(), "stay");
    assert_eq!(std::fs::read_to_string(root.join("settings.json")).unwrap(), "{}");
    assert_eq!(std::fs::read_to_string(root.join("scripts").join("case-9.json")).unwrap(), "{}");
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "keep");
    let _ = std::fs::remove_file(&outside);
}

/// A `runs/` directory that cannot be listed is not the same thing as one
/// that was never created: the first is a real failure (permissions, or -
/// as reproduced here - something else sitting where the directory should
/// be) and must reach the caller as an error naming the path, never get
/// folded into the same "0 removed" a genuinely empty root returns.
#[test]
fn clear_runs_reports_an_unreadable_runs_directory_instead_of_zero() {
    let dir = TempDir::new();
    std::fs::write(dir.path().join("runs"), b"not a directory").unwrap();

    let err = clear_runs(dir.path()).unwrap_err();
    assert!(err.contains("runs"), "the message should name the path that failed: {err}");
}

/// A directory link at `link` pointing at `target`: a junction on Windows
/// (`mklink /J` needs no admin rights), a symlink elsewhere. False if the
/// environment would not make one.
fn make_dir_link(link: &std::path::Path, target: &std::path::Path) -> bool {
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .is_ok_and(|o| o.status.success())
    }
    #[cfg(not(windows))]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
}

/// A file symlink at `link` pointing at `target`; false when the
/// environment would not make one (on Windows that takes Developer Mode or
/// admin rights).
fn make_file_link(link: &std::path::Path, target: &std::path::Path) -> bool {
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(target, link).is_ok()
    }
    #[cfg(not(windows))]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
}

/// Clearing removes regular files only, in `shots/` and `reports/`: a
/// nested folder and what is in it stays.
#[test]
fn clear_runs_leaves_nested_folders_in_shots_and_reports_alone() {
    let dir = TempDir::new();
    let root = dir.path();
    for sub in ["shots", "reports"] {
        std::fs::create_dir_all(root.join(sub).join("nested")).unwrap();
        std::fs::write(root.join(sub).join("nested").join("inner.txt"), "stay").unwrap();
        std::fs::write(root.join(sub).join("top.bin"), "go").unwrap();
    }
    assert_eq!(clear_runs(root).unwrap(), 0);
    for sub in ["shots", "reports"] {
        assert!(!root.join(sub).join("top.bin").exists(), "{sub}: the file goes");
        assert_eq!(std::fs::read_to_string(root.join(sub).join("nested").join("inner.txt")).unwrap(), "stay");
    }
}

/// A `shots/` or `reports/` that is itself a link (a junction on Windows)
/// is skipped whole: what it points at is not Auto Test's to clear.
#[test]
fn clear_runs_skips_a_shots_or_reports_folder_that_is_a_link() {
    let dir = TempDir::new();
    let root = dir.path().join("autorun");
    std::fs::create_dir_all(&root).unwrap();
    let elsewhere = dir.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("precious.html"), "stay").unwrap();
    if !make_dir_link(&root.join("reports"), &elsewhere) || !make_dir_link(&root.join("shots"), &elsewhere) {
        eprintln!("NOTE: a directory link could not be made here, so this part is not exercised");
        return;
    }
    assert_eq!(clear_runs(&root).unwrap(), 0);
    assert_eq!(std::fs::read_to_string(elsewhere.join("precious.html")).unwrap(), "stay");
}

/// A file symlink inside `reports/` is neither followed nor removed.
/// Needs symlink rights: Developer Mode or admin on Windows.
#[test]
fn clear_runs_neither_follows_nor_removes_a_file_link() {
    let dir = TempDir::new();
    let root = dir.path().join("autorun");
    std::fs::create_dir_all(root.join("reports")).unwrap();
    let target = dir.path().join("target.html");
    std::fs::write(&target, "stay").unwrap();
    std::fs::write(root.join("reports").join("plain.html"), "go").unwrap();
    if !make_file_link(&root.join("reports").join("link.html"), &target) {
        eprintln!("NOTE: a file symlink could not be made here (no symlink rights), so this part is not exercised");
        return;
    }
    clear_runs(&root).unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "stay");
    assert!(std::fs::symlink_metadata(root.join("reports").join("link.html")).is_ok(), "the link itself is left");
    assert!(!root.join("reports").join("plain.html").exists());
}

/// A picture name that is a link is not a picture of the run.
#[test]
fn shot_exists_wants_a_regular_file_not_a_link() {
    let dir = TempDir::new();
    let root = dir.path();
    let name = save_and_prune(root, b"A", 10).unwrap();
    assert!(v2_lib::autorun::store::shot_exists(root, &name));
    assert!(!v2_lib::autorun::store::shot_exists(root, "shot-1-2.jpg"), "missing");
    assert!(!v2_lib::autorun::store::shot_exists(root, "../x.jpg"), "not a shot name");
    let linked = "shot-111-222.jpg";
    let outside = dir.path().join("outside.jpg");
    std::fs::write(&outside, "x").unwrap();
    if make_file_link(&root.join("shots").join(linked), &outside) {
        assert!(!v2_lib::autorun::store::shot_exists(root, linked));
    } else {
        eprintln!("NOTE: a file symlink could not be made here (no symlink rights), so that part is not exercised");
    }
}

/// A file that cannot be removed does not stop the other passes: they all
/// finish, then the failure comes back naming the file. (Windows: a file
/// held open with no sharing cannot be deleted.)
#[cfg(windows)]
#[test]
fn clear_runs_finishes_every_pass_and_then_reports_a_file_it_could_not_remove() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = TempDir::new();
    let root = dir.path();
    let shot = save_and_prune(root, b"A", 10).unwrap();
    save_run(
        root,
        &LocalRun { video_unavailable: false, changed_cases: vec![], suite: None,
            id: "run-1".into(),
            pbi_id: 1,
            started_at: "1".into(),
            mode: "unattended".into(),
            published: None,
            cases: vec![],
            environment: None,
            resets: vec![],
            network_pauses: vec![],
        },
    )
    .unwrap();
    std::fs::create_dir_all(root.join("reports")).unwrap();
    let held_path = root.join("reports").join("held.html");
    std::fs::write(&held_path, "x").unwrap();
    std::fs::write(root.join("reports").join("free.html"), "x").unwrap();
    let _held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&held_path).unwrap();

    let err = clear_runs(root).unwrap_err();
    assert!(err.contains("held.html"), "{err}");
    // Runs and shots were cleared all the same; so was the other report.
    assert!(list_runs(root).is_empty());
    assert!(!root.join("shots").join(&shot).exists());
    assert!(!root.join("reports").join("free.html").exists());
}

/// A run's downloads live beside its screenshots, in a folder of its own.
#[test]
fn a_runs_downloads_folder_is_named_for_the_run() {
    let root = std::path::Path::new("C:/data/autorun");
    assert_eq!(downloads_dir(root, "run-1700000000000"), root.join("downloads").join("run-1700000000000"));
    assert_eq!(supervised_downloads_dir(root), root.join("downloads").join("supervised"));
}

/// A run id is a filename component: one that is not a safe one never
/// takes the folder outside `downloads/`.
#[test]
fn an_unsafe_run_id_never_leaves_the_downloads_folder() {
    let root = std::path::Path::new("C:/data/autorun");
    for bad in ["..", "../x", r"a\b", "", "C:"] {
        let got = downloads_dir(root, bad);
        assert_eq!(got.parent(), Some(root.join("downloads").as_path()), "{bad:?} gave {got:?}");
        assert_ne!(got, supervised_downloads_dir(root), "{bad:?} must not share the supervised folder");
    }
    // The supervised folder's own name, in any case, is not a run's: Windows
    // would open the same folder for each.
    for name in ["supervised", "Supervised", "SUPERVISED", "sUpErViSeD"] {
        let got = downloads_dir(root, name);
        assert_eq!(got, root.join("downloads").join("unnamed-run"), "{name:?} gave {got:?}");
    }
}

/// Clearing the runs clears their downloads: every run's folder and what
/// is in it.
#[test]
fn clear_runs_also_removes_every_runs_downloads() {
    let dir = TempDir::new();
    let root = dir.path();
    for run in ["run-1", "run-2"] {
        let folder = downloads_dir(root, run);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("Template.xlsx"), "x").unwrap();
        std::fs::write(folder.join("Template (2).xlsx"), "y").unwrap();
    }
    std::fs::write(root.join("downloads").join("stray.csv"), "z").unwrap();
    assert_eq!(clear_runs(root).unwrap(), 0, "the count stays runs");
    assert!(!downloads_dir(root, "run-1").exists());
    assert!(!downloads_dir(root, "run-2").exists());
    assert!(!root.join("downloads").join("stray.csv").exists());
}

/// A run with nothing in it, saved under `id`.
fn saved_run(root: &std::path::Path, id: &str) {
    let run = LocalRun { video_unavailable: false, changed_cases: vec![], suite: None,
        id: id.to_string(),
        pbi_id: 42,
        started_at: "1786000000000".to_string(),
        cases: vec![],
        mode: String::new(),
        published: None,
        environment: None,
        resets: vec![],
        network_pauses: vec![],
    };
    save_run(root, &run).unwrap();
}

/// A download folder for `id` holding one file.
fn downloads_for(root: &std::path::Path, id: &str) -> std::path::PathBuf {
    let folder = downloads_dir(root, id);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("Template.xlsx"), "x").unwrap();
    folder
}

/// A run whose file is removed some other way than Clear loses its
/// downloads on the next sweep; a run still there keeps its own.
#[test]
fn a_deleted_runs_downloads_go_with_it() {
    let _tail = crate::serial::log_tail();
    let dir = TempDir::new();
    let root = dir.path();
    saved_run(root, "run-1");
    saved_run(root, "run-2");
    let gone = downloads_for(root, "run-1");
    let kept = downloads_for(root, "run-2");
    std::fs::remove_file(root.join("runs").join("run-1.json")).unwrap();

    assert_eq!(sweep_orphan_downloads(root), 1);
    assert!(!gone.exists(), "the deleted run's downloads stayed");
    assert_eq!(std::fs::read_to_string(kept.join("Template.xlsx")).unwrap(), "x");
    assert_eq!(list_runs(root).len(), 1);
}

/// Folders no run names are swept, the supervised browser's folder is
/// never touched (it has its own sweep), and a folder nested in an orphan
/// keeps it, as Clear keeps one.
#[test]
fn orphan_downloads_are_swept_and_the_supervised_folder_is_untouched() {
    let _tail = crate::serial::log_tail();
    let dir = TempDir::new();
    let root = dir.path();
    saved_run(root, "run-5");
    let own = downloads_for(root, "run-5");
    let orphan = downloads_for(root, "run-9");
    let unnamed = downloads_for(root, "../escape");
    let nested = downloads_for(root, "run-8");
    std::fs::create_dir_all(nested.join("inner")).unwrap();
    std::fs::write(nested.join("inner").join("keep.txt"), "stay").unwrap();
    let supervised = supervised_downloads_dir(root);
    std::fs::create_dir_all(&supervised).unwrap();
    std::fs::write(supervised.join("open.csv"), "in use").unwrap();
    std::fs::write(root.join("downloads").join("stray.csv"), "z").unwrap();

    assert_eq!(sweep_orphan_downloads(root), 2, "run-9 and the unnamed-run folder");
    assert!(!orphan.exists());
    assert!(!unnamed.exists());
    assert!(own.join("Template.xlsx").exists(), "a run that is there keeps its downloads");
    assert_eq!(std::fs::read_to_string(supervised.join("open.csv")).unwrap(), "in use");
    assert!(!nested.join("Template.xlsx").exists());
    assert_eq!(std::fs::read_to_string(nested.join("inner").join("keep.txt")).unwrap(), "stay");
    assert!(root.join("downloads").join("stray.csv").exists(), "only folders are a run's");

    // Nothing left to sweep, and a root with no downloads at all is fine.
    assert_eq!(sweep_orphan_downloads(root), 0);
    let empty = TempDir::new();
    assert_eq!(sweep_orphan_downloads(empty.path()), 0);
}

/// The same rule as `shots/`: only files go, and a folder nested deeper
/// stays with what is in it.
#[test]
fn clear_runs_leaves_a_folder_nested_inside_a_runs_downloads_alone() {
    let dir = TempDir::new();
    let root = dir.path();
    let folder = downloads_dir(root, "run-1");
    std::fs::create_dir_all(folder.join("nested")).unwrap();
    std::fs::write(folder.join("nested").join("inner.txt"), "stay").unwrap();
    std::fs::write(folder.join("top.csv"), "go").unwrap();
    clear_runs(root).unwrap();
    assert!(!folder.join("top.csv").exists());
    assert_eq!(std::fs::read_to_string(folder.join("nested").join("inner.txt")).unwrap(), "stay");
}

/// A run's downloads folder that is a link is skipped whole.
#[test]
fn clear_runs_skips_a_downloads_folder_that_is_a_link() {
    let dir = TempDir::new();
    let root = dir.path().join("autorun");
    std::fs::create_dir_all(root.join("downloads")).unwrap();
    let elsewhere = dir.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("precious.xlsx"), "stay").unwrap();
    if !make_dir_link(&downloads_dir(&root, "run-1"), &elsewhere) {
        eprintln!("NOTE: a directory link could not be made here, so this part is not exercised");
        return;
    }
    clear_runs(&root).unwrap();
    assert_eq!(std::fs::read_to_string(elsewhere.join("precious.xlsx")).unwrap(), "stay");
}

/// The supervised browser's folder is emptied when it closes, and nothing
/// of a run's goes with it.
#[test]
fn emptying_the_supervised_downloads_leaves_the_runs_alone() {
    let dir = TempDir::new();
    let root = dir.path();
    let supervised = supervised_downloads_dir(root);
    std::fs::create_dir_all(&supervised).unwrap();
    std::fs::write(supervised.join("a.csv"), "x").unwrap();
    let run = downloads_dir(root, "run-1");
    std::fs::create_dir_all(&run).unwrap();
    std::fs::write(run.join("b.csv"), "keep").unwrap();
    assert_eq!(empty_supervised_downloads(root).unwrap(), 1);
    assert!(!supervised.join("a.csv").exists());
    assert_eq!(std::fs::read_to_string(run.join("b.csv")).unwrap(), "keep");
    // Nothing there is nothing to do.
    assert_eq!(empty_supervised_downloads(&root.join("missing")).unwrap(), 0);
}

// ------------------------------------------------------------ Auto Test's own order

/// Auto Test's order for a PBI is kept in `orders/<pbi id>.json` as
/// `{ "case_ids": [...] }`, and comes back as it was saved.
#[test]
fn an_order_round_trips_per_pbi() {
    let dir = TempDir::new();
    assert_eq!(load_order(dir.path(), 100), None);
    save_order(dir.path(), 100, &[3, 1, 2]).unwrap();
    save_order(dir.path(), 200, &[5]).unwrap();
    assert_eq!(load_order(dir.path(), 100), Some(vec![3, 1, 2]));
    assert_eq!(load_order(dir.path(), 200), Some(vec![5]));
    let file = std::fs::read_to_string(dir.path().join("orders").join("100.json")).unwrap();
    let v: serde_json::Value = serde_json::from_str(&file).unwrap();
    assert_eq!(v, serde_json::json!({ "case_ids": [3, 1, 2] }));
    // Saved again: replaced, and nothing is left beside it.
    save_order(dir.path(), 100, &[2, 3]).unwrap();
    assert_eq!(load_order(dir.path(), 100), Some(vec![2, 3]));
    let mut left: Vec<String> = std::fs::read_dir(dir.path().join("orders"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, vec!["100.json", "200.json"]);
}

/// An id listed twice is kept once, where it first appears.
#[test]
fn an_order_keeps_each_case_once() {
    let dir = TempDir::new();
    save_order(dir.path(), 100, &[3, 1, 3, 2, 1]).unwrap();
    assert_eq!(load_order(dir.path(), 100), Some(vec![3, 1, 2]));
}

/// Clearing removes that PBI's order file and nothing else: not another
/// PBI's order, not a script, not a run.
#[test]
fn clearing_an_order_removes_only_that_file() {
    let dir = TempDir::new();
    save_order(dir.path(), 100, &[1, 2]).unwrap();
    save_order(dir.path(), 200, &[3]).unwrap();
    save_script(dir.path(), &script()).unwrap();
    clear_order(dir.path(), 100).unwrap();
    assert_eq!(load_order(dir.path(), 100), None);
    assert_eq!(load_order(dir.path(), 200), Some(vec![3]));
    assert!(load_script(dir.path(), script().case_id).unwrap().is_some());
    // Clearing an order that is not there is not an error.
    clear_order(dir.path(), 100).unwrap();
    clear_order(dir.path(), 300).unwrap();
}

/// An order file that cannot be read, or holds no cases, is no order: the
/// suggestion is used rather than nothing.
#[test]
fn an_unreadable_or_empty_order_is_no_order() {
    let dir = TempDir::new();
    std::fs::create_dir_all(dir.path().join("orders")).unwrap();
    std::fs::write(dir.path().join("orders").join("100.json"), "not json").unwrap();
    assert_eq!(load_order(dir.path(), 100), None);
    std::fs::write(dir.path().join("orders").join("100.json"), r#"{ "case_ids": [] }"#).unwrap();
    assert_eq!(load_order(dir.path(), 100), None);
    assert!(save_order(dir.path(), 100, &[]).is_err(), "an empty order is refused");
}

/// A script that does not read is skipped with a warning naming its file,
/// never what is in it.
#[test]
fn an_unreadable_script_is_skipped_with_a_warning() {
    let _tail = crate::serial::log_tail();
    let dir = TempDir::new();
    let root = dir.path();
    std::fs::create_dir_all(root.join("scripts")).unwrap();
    std::fs::write(root.join("scripts").join("case-41.json"), "{ secret-ish text").unwrap();
    assert!(v2_lib::autorun::store::list_scripts(root).is_empty());
    let lines: Vec<String> = v2_lib::applog::recent(400).into_iter().map(|l| l.message).collect();
    let warned: Vec<&String> = lines.iter().filter(|l| l.contains("case-41.json")).collect();
    assert_eq!(warned.len(), 1, "{lines:?}");
    assert!(!warned[0].contains("secret-ish"), "{}", warned[0]);
    assert!(!warned[0].contains(&*root.to_string_lossy()), "{}", warned[0]);
}

#[test]
fn a_run_without_phase_timings_still_loads() {
    let old: v2_lib::autorun::CaseRecord = serde_json::from_value(serde_json::json!({
        "case_id": 7, "title": "old", "verdict": "", "note": "",
        "steps": [{ "step_number": 1, "outcomes": [] }]
    }))
    .unwrap();
    assert_eq!(old.phases, None);
    assert_eq!(old.steps[0].duration_ms, None);
    // And a record without timings writes none back.
    let json = serde_json::to_string(&old).unwrap();
    assert!(!json.contains("phases") && !json.contains("duration_ms"), "{json}");
}

/// A supervised run's first save prunes the shots folder once, after its
/// pictures are taken. The Review screen's Save of that run adds no
/// pictures, so it does not read every run on disk to prune again.
#[test]
fn a_review_save_does_not_prune() {
    use v2_lib::commands::autorun::save_run_at;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let shots = root.join("shots");
    std::fs::create_dir_all(&shots).unwrap();
    let write = |i: usize| std::fs::write(shots.join(format!("shot-{:013}-000000.jpg", i + 1)), [1u8]).unwrap();
    let count = || std::fs::read_dir(&shots).unwrap().count();
    for i in 0..1001 {
        write(i);
    }
    let run = LocalRun { video_unavailable: false, changed_cases: vec![], suite: None,
        id: "run-review".into(),
        pbi_id: 1,
        started_at: "1700000000000".into(),
        cases: vec![],
        mode: "supervised".into(),
        published: None,
        environment: None,
        resets: vec![],
        network_pauses: vec![],
    };
    save_run_at(root, run.clone()).unwrap();
    assert_eq!(count(), 1000, "the run's first save prunes");

    write(2000);
    save_run_at(root, run).unwrap();
    assert_eq!(count(), 1001, "a review save of a run already on disk does not");
}

/// The Auto Test screen asks for every case's script at once: one read of
/// the folder, one result per id in the order asked, a missing script as
/// none and an unreadable one as its own error - never failing the others.
#[test]
fn many_scripts_load_in_one_call_each_with_its_own_answer() {
    let dir = TempDir::new();
    save_script(dir.path(), &script()).unwrap();
    let mut other = script();
    other.case_id = 202;
    save_script(dir.path(), &other).unwrap();
    std::fs::write(dir.path().join("scripts").join("case-203.json"), "{ not json").unwrap();

    let got = v2_lib::autorun::store::load_scripts(dir.path(), &[202, 999, 203, 201]);
    let ids: Vec<i32> = got.iter().map(|l| l.case_id).collect();
    assert_eq!(ids, vec![202, 999, 203, 201]);
    assert_eq!(got[0].script.as_ref().map(|s| s.case_id), Some(202));
    assert!(got[0].error.is_none());
    assert!(got[1].script.is_none() && got[1].error.is_none());
    assert!(got[2].script.is_none() && got[2].error.as_deref().is_some_and(|e| e.contains("not a readable script")));
    assert_eq!(got[3].script.as_ref(), Some(&script()));
}

#[test]
fn many_scripts_with_no_scripts_folder_are_all_none() {
    let dir = TempDir::new();
    let got = v2_lib::autorun::store::load_scripts(dir.path(), &[1, 2]);
    assert_eq!(got.len(), 2);
    assert!(got.iter().all(|l| l.script.is_none() && l.error.is_none()));
}

// ---- #46: a clean-up step --------------------------------------------------

fn cleanup_script(steps: serde_json::Value) -> CaseScript {
    serde_json::from_value(serde_json::json!({ "case_id": 46, "title": "Clean-up", "steps": steps })).unwrap()
}

fn tidy() -> serde_json::Value {
    serde_json::json!([{ "kind": "click", "selector": { "role": "button", "name": "Delete" } }])
}

#[test]
fn a_last_unchecked_clean_up_step_is_accepted() {
    let sc = cleanup_script(serde_json::json!([
        { "step_number": 1, "actions": [{ "kind": "check_text", "value": "a" }] },
        { "step_number": 2, "actions": tidy(), "cleanup": true, "unchecked": "removes what step 1 made" }
    ]));
    assert_eq!(v2_lib::autorun::store::check_scripts(&[sc.clone()]), Ok(()));
    assert!(sc.steps[1].cleanup);
    // Written only when true, so every other step reads as it always did.
    let written = serde_json::to_value(&sc).unwrap();
    assert_eq!(written["steps"][1]["cleanup"], serde_json::json!(true));
    assert!(written["steps"][0].get("cleanup").is_none(), "{written}");
}

#[test]
fn a_clean_up_step_that_is_not_the_last_is_refused() {
    let sc = cleanup_script(serde_json::json!([
        { "step_number": 2, "actions": tidy(), "cleanup": true, "unchecked": "tidy" },
        { "step_number": 1, "actions": [{ "kind": "check_text", "value": "a" }] }
    ]));
    assert_eq!(
        v2_lib::autorun::store::check_scripts(&[sc]).unwrap_err(),
        "case 46 step 2: the clean-up must be the script's last step, numbered after every other step"
    );
    let sc = cleanup_script(serde_json::json!([
        { "step_number": 1, "actions": [{ "kind": "check_text", "value": "a" }] },
        { "step_number": 3, "actions": [{ "kind": "check_text", "value": "b" }] },
        { "step_number": 2, "actions": tidy(), "cleanup": true, "unchecked": "tidy" }
    ]));
    assert_eq!(
        v2_lib::autorun::store::check_scripts(&[sc]).unwrap_err(),
        "case 46 step 2: the clean-up must be the script's last step, numbered after every other step"
    );
}

#[test]
fn two_clean_up_steps_are_refused() {
    let sc = cleanup_script(serde_json::json!([
        { "step_number": 1, "actions": [{ "kind": "check_text", "value": "a" }] },
        { "step_number": 2, "actions": tidy(), "cleanup": true, "unchecked": "tidy" },
        { "step_number": 3, "actions": tidy(), "cleanup": true, "unchecked": "tidy" }
    ]));
    assert_eq!(
        v2_lib::autorun::store::check_scripts(&[sc]).unwrap_err(),
        "case 46: steps 2 and 3 are both marked \"cleanup\" - a script has at most one clean-up step"
    );
}

#[test]
fn a_clean_up_step_must_be_unchecked_and_check_nothing() {
    let sc = cleanup_script(serde_json::json!([
        { "step_number": 1, "actions": [{ "kind": "check_text", "value": "a" }] },
        { "step_number": 2, "actions": tidy(), "cleanup": true }
    ]));
    assert_eq!(
        v2_lib::autorun::store::check_scripts(&[sc]).unwrap_err(),
        "case 46 step 2: a clean-up step checks nothing, so it needs \"unchecked\" with the reason (what it removes)"
    );
    let sc = cleanup_script(serde_json::json!([
        { "step_number": 1, "actions": [{ "kind": "check_text", "value": "a" }] },
        { "step_number": 2, "actions": [{ "kind": "check_text", "value": "gone" }], "cleanup": true, "unchecked": "tidy" }
    ]));
    assert_eq!(
        v2_lib::autorun::store::check_scripts(&[sc]).unwrap_err(),
        "case 46 step 2: a clean-up step checks nothing - its failures never fail the case, so move the check to a case step (an expect_dialog answering a confirm its own Delete opens is the one it may hold)"
    );
}

/// Ruling: an `expect_dialog` is the one check a clean-up may hold - it
/// answers the confirm the clean-up's own Delete opens and asserts nothing
/// the case expects - inside a guard too. Any other check beside it is
/// still refused.
#[test]
fn a_clean_up_may_answer_its_own_deletes_confirm() {
    let confirm = serde_json::json!({ "kind": "expect_dialog", "contains": "delete", "answer": "accept" });
    let delete = serde_json::json!({ "kind": "click", "selector": { "role": "button", "name": "Delete" } });
    let sc = cleanup_script(serde_json::json!([
        { "step_number": 1, "actions": [{ "kind": "check_text", "value": "a" }] },
        { "step_number": 2, "actions": [confirm.clone(), delete.clone()], "cleanup": true, "unchecked": "removes what step 1 made" }
    ]));
    assert_eq!(v2_lib::autorun::store::check_scripts(&[sc]), Ok(()));
    let sc = cleanup_script(serde_json::json!([
        { "step_number": 1, "actions": [{ "kind": "check_text", "value": "a" }] },
        { "step_number": 2, "actions": [confirm, delete, { "kind": "check_text", "value": "gone" }], "cleanup": true, "unchecked": "tidy" }
    ]));
    assert!(
        v2_lib::autorun::store::check_scripts(&[sc]).unwrap_err().starts_with("case 46 step 2: a clean-up step checks nothing"),
        "a check_text beside the expect_dialog slipped through"
    );
}

/// A loop's `expect_hidden` is a wait for the row to go, not a check, so a
/// clean-up may hold a loop that confirms only if shown and waits.
#[test]
fn a_clean_up_may_hold_a_loop_that_waits_for_its_row_to_go() {
    let looped = serde_json::json!({
        "kind": "repeat_while_visible", "selector": { "css": ".delete" }, "max": 5,
        "then": [
            { "kind": "click", "selector": [ { "css": "[data-autorun-row]" }, { "css": ".delete" } ] },
            { "kind": "when_visible", "selector": { "css": "#confirm" }, "then": [ { "kind": "click", "selector": { "css": "#confirm" } } ] },
            { "kind": "expect_hidden", "selector": { "css": "[data-autorun-row]" } }
        ]
    });
    let sc = cleanup_script(serde_json::json!([
        { "step_number": 1, "actions": [{ "kind": "check_text", "value": "a" }] },
        { "step_number": 2, "actions": [looped], "cleanup": true, "unchecked": "removes what step 1 made" }
    ]));
    assert_eq!(v2_lib::autorun::store::check_scripts(&[sc]), Ok(()));
}

#[test]
fn a_clean_up_step_alone_is_not_a_script() {
    let sc = cleanup_script(serde_json::json!([
        { "step_number": 1, "actions": tidy(), "cleanup": true, "unchecked": "tidy" }
    ]));
    assert_eq!(
        v2_lib::autorun::store::check_scripts(&[sc]).unwrap_err(),
        "case 46 step 1: a script with only a clean-up step runs none of the case - write the case's steps first"
    );
}

/// #46 review: the pictures of an unpublished run's clean-up are kept like
/// its steps' pictures.
#[test]
fn an_unpublished_runs_clean_up_pictures_survive_pruning() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let step_shot = save_and_prune(root, b"S", 2).unwrap();
    let fail_shot = save_and_prune(root, b"F", 2).unwrap();
    let run: LocalRun = serde_json::from_value(serde_json::json!({
        "id": "run-1", "pbi_id": 1, "started_at": "1", "mode": "unattended",
        "cases": [{
            "case_id": 1, "title": "t", "verdict": "", "note": "", "steps": [],
            "cleanup": { "step_number": 2, "screenshot": step_shot,
                         "outcomes": [{ "ok": false, "detail": "x", "screenshot": fail_shot }] }
        }]
    }))
    .unwrap();
    save_run(root, &run).unwrap();
    for i in 0..5u8 {
        save_and_prune(root, &[i, 9], 2).unwrap();
    }
    assert!(root.join("shots").join(&step_shot).is_file(), "the clean-up's step picture was pruned");
    assert!(root.join("shots").join(&fail_shot).is_file(), "the clean-up's failure picture was pruned");
}

// ---- a same_as needs an earlier remember_url -------------------------------

fn address_script(steps: serde_json::Value) -> CaseScript {
    serde_json::from_value(serde_json::json!({ "case_id": 37, "title": "Address", "steps": steps })).unwrap()
}

#[test]
fn a_same_as_needs_an_earlier_remember_url() {
    let remember = serde_json::json!({ "kind": "remember_url", "as": "before" });
    let same = serde_json::json!({ "kind": "check_url", "same_as": "before" });
    let other = serde_json::json!({ "kind": "check_text", "value": "a" });
    let refused = "check_url same_as \"before\" names no address an earlier remember_url of this case notes";

    // Noted in step 1, compared in step 3; and noted earlier in the same step.
    let sc = address_script(serde_json::json!([
        { "step_number": 1, "actions": [remember.clone()], "unchecked": "notes the address" },
        { "step_number": 2, "actions": [other.clone()] },
        { "step_number": 3, "actions": [same.clone()] }
    ]));
    assert_eq!(v2_lib::autorun::store::check_scripts(&[sc]), Ok(()));
    let sc = address_script(serde_json::json!([{ "step_number": 1, "actions": [remember.clone(), same.clone()] }]));
    assert_eq!(v2_lib::autorun::store::check_scripts(&[sc]), Ok(()));

    // Nothing noted, noted later, noted before it in the same step's list but after, or inside a guard.
    for steps in [
        serde_json::json!([{ "step_number": 1, "actions": [same.clone()] }]),
        serde_json::json!([
            { "step_number": 2, "actions": [same.clone()] },
            { "step_number": 3, "actions": [remember.clone()], "unchecked": "notes the address" }
        ]),
        serde_json::json!([{ "step_number": 1, "actions": [same.clone(), remember.clone()] }]),
        serde_json::json!([
            { "step_number": 1, "actions": [{ "kind": "when_visible", "selector": "s", "then": [remember.clone()] }] },
            { "step_number": 2, "actions": [same.clone()] }
        ]),
    ] {
        let err = v2_lib::autorun::store::check_scripts(&[address_script(steps)]).unwrap_err();
        assert!(err.ends_with(refused), "{err}");
    }
}

#[test]
fn a_text_same_as_needs_an_earlier_remember_text() {
    let remember = serde_json::json!({ "kind": "remember_text", "selector": "#pills", "as": "counts" });
    let same = serde_json::json!({ "kind": "expect_text", "selector": "#pills", "same_as": "counts" });
    let other = serde_json::json!({ "kind": "check_text", "value": "a" });
    let refused = "expect_text same_as \"counts\" names no text an earlier remember_text of this case notes";

    let sc = address_script(serde_json::json!([
        { "step_number": 1, "actions": [remember.clone()], "unchecked": "notes the counts" },
        { "step_number": 2, "actions": [other.clone()] },
        { "step_number": 3, "actions": [same.clone()] }
    ]));
    assert_eq!(v2_lib::autorun::store::check_scripts(&[sc]), Ok(()));
    let sc = address_script(serde_json::json!([{ "step_number": 1, "actions": [remember.clone(), same.clone()] }]));
    assert_eq!(v2_lib::autorun::store::check_scripts(&[sc]), Ok(()));

    // A remember_url of the same name does not count, nor one noted later, nor one inside a guard.
    for steps in [
        serde_json::json!([{ "step_number": 1, "actions": [same.clone()] }]),
        serde_json::json!([
            { "step_number": 1, "actions": [{ "kind": "remember_url", "as": "counts" }], "unchecked": "notes the address" },
            { "step_number": 2, "actions": [same.clone()] }
        ]),
        serde_json::json!([{ "step_number": 1, "actions": [same.clone(), remember.clone()] }]),
        serde_json::json!([
            { "step_number": 1, "actions": [{ "kind": "when_visible", "selector": "s", "then": [remember.clone()] }] },
            { "step_number": 2, "actions": [same.clone()] }
        ]),
    ] {
        let err = v2_lib::autorun::store::check_scripts(&[address_script(steps)]).unwrap_err();
        assert!(err.ends_with(refused), "{err}");
    }
}


/// Backlog 75: `expect_text_moved` has the same_as gate `expect_text` has - a
/// counted text still needs an earlier remember_text of its name.
#[test]
fn a_moved_count_keeps_the_remember_text_gate() {
    let remember = serde_json::json!({ "kind": "remember_text", "selector": "#pills", "as": "counts" });
    let moved = serde_json::json!({ "kind": "expect_text_moved", "selector": "#pills", "same_as": "counts", "by": 1 });
    let sc = address_script(serde_json::json!([
        { "step_number": 1, "actions": [remember.clone()], "unchecked": "notes the counts" },
        { "step_number": 2, "actions": [moved.clone()] }
    ]));
    assert_eq!(v2_lib::autorun::store::check_scripts(&[sc]), Ok(()));
    let sc = address_script(serde_json::json!([{ "step_number": 1, "actions": [moved.clone()] }]));
    let err = v2_lib::autorun::store::check_scripts(&[sc]).unwrap_err();
    assert!(err.ends_with("expect_text_moved same_as \"counts\" names no text an earlier remember_text of this case notes"), "{err}");
}
/// A one-case, one-step script with these actions.
fn timing_script(actions: serde_json::Value) -> CaseScript {
    serde_json::from_value(serde_json::json!({ "case_id": 7, "title": "t",
        "steps": [{ "step_number": 1, "actions": actions }] })).unwrap()
}

#[test]
fn a_timed_check_needs_an_action_before_it() {
    let fill = serde_json::json!({ "kind": "fill", "selector": "#a", "value": "x" });
    let press = serde_json::json!({ "kind": "press_key", "key": "Enter" });
    let visible = serde_json::json!({ "kind": "expect_visible", "selector": "#a" });
    let nb = serde_json::json!({ "kind": "expect_response", "url_contains": "/api/x", "not_before_ms": 600 });
    let sw = serde_json::json!({ "kind": "expect_response", "url_contains": "/api/x", "started_within_ms": 300 });
    let refused = "case 7 step 1 action {i}: not_before_ms and started_within_ms time the request from the action before it in its step - put the action that sends it (a fill, a click, a press_key) before this expect_response in the same step";

    let err = v2_lib::autorun::store::check_scripts(&[timing_script(serde_json::json!([nb.clone()]))]).unwrap_err();
    assert_eq!(err, refused.replace("{i}", "1"));
    // A check is not an action to time from.
    let err = v2_lib::autorun::store::check_scripts(&[timing_script(serde_json::json!([visible, nb.clone()]))]).unwrap_err();
    assert_eq!(err, refused.replace("{i}", "2"));
    assert_eq!(v2_lib::autorun::store::check_scripts(&[timing_script(serde_json::json!([fill, nb]))]), Ok(()));
    assert_eq!(v2_lib::autorun::store::check_scripts(&[timing_script(serde_json::json!([press, sw]))]), Ok(()));
}

#[test]
fn a_guard_between_the_action_and_a_timed_check_is_refused() {
    let click = serde_json::json!({ "kind": "click", "selector": "#a" });
    let guard = serde_json::json!({ "kind": "when_visible", "selector": { "css": "#b" }, "then": [click.clone()] });
    let repeat = serde_json::json!({ "kind": "repeat_while_visible", "selector": { "css": "#b" }, "max": 3, "then": [click.clone()] });
    let nb = serde_json::json!({ "kind": "expect_response", "url_contains": "/api/x", "not_before_ms": 600 });
    let refused = "case 7 step 1 action 3: not_before_ms and started_within_ms time the request from the action before it in its step - put the action that sends it (a fill, a click, a press_key) before this expect_response in the same step";
    for g in [guard, repeat] {
        let err = v2_lib::autorun::store::check_scripts(&[timing_script(serde_json::json!([click.clone(), g, nb.clone()]))])
            .unwrap_err();
        assert_eq!(err, refused);
    }
}

fn component_file(name: &str, actions: serde_json::Value) -> v2_lib::autorun::components::ComponentFile {
    serde_json::from_value(serde_json::json!({ "components": [{
        "name": name, "description": "d", "inputs": [], "actions": actions
    }] }))
    .unwrap()
}

#[test]
fn the_placement_rules_look_at_a_components_actions() {
    use v2_lib::autorun::store::check_expanded_response_timings;
    let use_it = serde_json::json!({ "kind": "use_component", "component": "Go" });
    let nb = serde_json::json!({ "kind": "expect_response", "url_contains": "/api/x", "not_before_ms": 600 });
    let same = serde_json::json!({ "kind": "expect_response", "url_contains": "/api/x", "same_document": true });
    let click = serde_json::json!({ "kind": "click", "selector": "#a" });
    let check_only = component_file("Go", serde_json::json!([{ "kind": "expect_visible", "selector": "#a" }]));
    let navigates = component_file("Go", serde_json::json!([{ "kind": "navigate", "url": "https://app.example/x" }]));
    let guarded = component_file(
        "Go",
        serde_json::json!([{ "kind": "when_visible", "selector": { "css": "#b" }, "then": [click.clone()] }]),
    );
    let clicks = component_file("Go", serde_json::json!([click.clone()]));

    // A component made only of checks is not an action to time from.
    let script = timing_script(serde_json::json!([use_it.clone(), nb.clone()]));
    assert_eq!(v2_lib::autorun::store::check_scripts(&[script.clone()]), Ok(()), "written, it looks like an action");
    let err = check_expanded_response_timings(&script, None, &check_only).unwrap_err();
    assert!(err.starts_with("case 7 step 1 action 2: not_before_ms and started_within_ms time the request from the action before it"), "{err}");
    // A component that navigates loads a page before a same_document check.
    let script = timing_script(serde_json::json!([use_it.clone(), same.clone()]));
    assert_eq!(v2_lib::autorun::store::check_scripts(&[script.clone()]), Ok(()));
    let err = check_expanded_response_timings(&script, None, &navigates).unwrap_err();
    assert_eq!(err, "case 7 step 1 action 2: same_document checks the step loads no new page, and action 1 of this step (navigate) does");
    // A component whose last action is a guard cannot be timed from.
    let script = timing_script(serde_json::json!([use_it.clone(), nb.clone()]));
    assert!(check_expanded_response_timings(&script, None, &guarded).is_err());
    // A component that clicks is fine, and so is a step that was not changed.
    assert_eq!(check_expanded_response_timings(&script, None, &clicks), Ok(()));
    assert_eq!(check_expanded_response_timings(&script, Some(&[2]), &check_only), Ok(()));
}

#[test]
fn same_document_refuses_a_step_that_loads_a_page() {
    let same = serde_json::json!({ "kind": "expect_response", "url_contains": "/api/x", "same_document": true });
    let click = serde_json::json!({ "kind": "click", "selector": "#a" });
    let reload = serde_json::json!({ "kind": "reload" });
    let err = v2_lib::autorun::store::check_scripts(&[timing_script(serde_json::json!([reload, click.clone(), same.clone()]))])
        .unwrap_err();
    assert_eq!(
        err,
        "case 7 step 1 action 3: same_document checks the step loads no new page, and action 1 of this step (reload) does"
    );
    assert_eq!(v2_lib::autorun::store::check_scripts(&[timing_script(serde_json::json!([click, same]))]), Ok(()));
}

#[test]
fn a_timed_check_inside_a_guard_is_refused() {
    let timed = serde_json::json!({ "kind": "expect_response", "url_contains": "/api/x", "started_within_ms": 300 });
    let click = serde_json::json!({ "kind": "click", "selector": "#a" });
    for (kind, extra) in [("when_visible", serde_json::json!({})), ("repeat_while_visible", serde_json::json!({ "max": 3 }))] {
        let mut guard = serde_json::json!({ "kind": kind, "selector": { "css": "#b" }, "then": [timed.clone()] });
        for (k, v) in extra.as_object().unwrap() {
            guard[k] = v.clone();
        }
        let err = v2_lib::autorun::store::check_scripts(&[timing_script(serde_json::json!([click.clone(), guard]))]).unwrap_err();
        assert_eq!(
            err,
            format!("case 7 step 1 action 2: not_before_ms, started_within_ms and same_document go on an expect_response of the step itself, not inside {kind}")
        );
    }
}

/// A one-step script whose step carries `unchecked` and these actions.
fn unchecked_script(actions: serde_json::Value, unchecked: serde_json::Value) -> CaseScript {
    serde_json::from_value(serde_json::json!({ "case_id": 7, "title": "t",
        "steps": [{ "step_number": 1, "actions": actions, "unchecked": unchecked }] })).unwrap()
}

fn refusal(sc: CaseScript) -> String {
    v2_lib::autorun::store::check_scripts(&[sc]).unwrap_err()
}

#[test]
fn an_empty_unchecked_list_means_none() {
    let sc = unchecked_script(serde_json::json!([{ "kind": "expect_visible", "selector": "#a" }]), serde_json::json!([]));
    assert!(sc.steps[0].unchecked.is_none());
    v2_lib::autorun::store::check_scripts(&[sc.clone()]).unwrap();
    let written = serde_json::to_value(&sc).unwrap();
    assert!(written["steps"][0].get("unchecked").is_none(), "{written}");
}

#[test]
fn an_empty_unchecked_list_on_a_cleanup_is_the_missing_reason() {
    let sc: CaseScript = serde_json::from_value(serde_json::json!({ "case_id": 7, "title": "t", "steps": [
        { "step_number": 1, "actions": [{ "kind": "reload" }] },
        { "step_number": 2, "cleanup": true, "unchecked": [], "actions": [{ "kind": "reload" }] }] })).unwrap();
    assert_eq!(
        refusal(sc),
        "case 7 step 2: a clean-up step checks nothing, so it needs \"unchecked\" with the reason (what it removes)"
    );
}

#[test]
fn an_unchecked_entry_over_200_characters_or_on_two_lines_is_refused() {
    let want = "case 7 step 1: each \"unchecked\" entry is { \"item\", \"why\" }, each one line of at most 200 characters";
    let acts = || serde_json::json!([{ "kind": "expect_visible", "selector": "#a" }]);
    let long = "x".repeat(201);
    for entry in [
        serde_json::json!({ "item": long, "why": "y" }),
        serde_json::json!({ "item": "x", "why": long }),
        serde_json::json!({ "item": "two
lines", "why": "y" }),
        serde_json::json!({ "item": "x", "why": "two
lines" }),
    ] {
        assert_eq!(refusal(unchecked_script(acts(), serde_json::json!([entry]))), want);
    }
    // Exactly 200 characters on one line is fine.
    let ok = unchecked_script(acts(), serde_json::json!([{ "item": "x".repeat(200), "why": "y" }]));
    v2_lib::autorun::store::check_scripts(&[ok]).unwrap();
}

#[test]
fn more_than_20_unchecked_entries_are_refused() {
    let entries: Vec<_> = (0..21).map(|i| serde_json::json!({ "item": format!("item {i}"), "why": "y" })).collect();
    let sc = unchecked_script(serde_json::json!([{ "kind": "expect_visible", "selector": "#a" }]), serde_json::Value::Array(entries.clone()));
    assert_eq!(refusal(sc), "case 7 step 1: at most 20 \"unchecked\" entries");
    let sc = unchecked_script(serde_json::json!([{ "kind": "expect_visible", "selector": "#a" }]), serde_json::Value::Array(entries[..20].to_vec()));
    v2_lib::autorun::store::check_scripts(&[sc]).unwrap();
}

#[test]
fn a_stand_in_must_name_a_check_of_the_step() {
    let acts = || serde_json::json!([{ "kind": "expect_hidden", "selector": "#a" }]);
    let sc = unchecked_script(acts(), serde_json::json!([{ "item": "no denied message", "why": "y", "stand_in": "expect_text" }]));
    assert_eq!(
        refusal(sc),
        "case 7 step 1: \"stand_in\": \"expect_text\" names no check of this step - name the kind of the check that stands in for \"no denied message\""
    );
    let sc = unchecked_script(acts(), serde_json::json!([{ "item": "no denied message", "why": "y", "stand_in": "expect_hidden" }]));
    v2_lib::autorun::store::check_scripts(&[sc]).unwrap();
}

#[test]
fn a_stand_in_cannot_name_a_loops_wait() {
    let acts = serde_json::json!([{ "kind": "repeat_while_visible", "selector": "#row", "max": 3,
        "then": [{ "kind": "click", "selector": "#del" }, { "kind": "expect_hidden", "selector": "#row" }] }]);
    let sc = unchecked_script(acts, serde_json::json!([{ "item": "the row is gone", "why": "y", "stand_in": "expect_hidden" }]));
    assert_eq!(
        refusal(sc),
        "case 7 step 1: \"stand_in\": \"expect_hidden\" names no check of this step - name the kind of the check that stands in for \"the row is gone\""
    );
}

#[test]
fn a_cleanup_unchecked_is_one_sentence() {
    let mut sc: CaseScript = serde_json::from_value(serde_json::json!({ "case_id": 7, "title": "t", "steps": [
        { "step_number": 1, "actions": [{ "kind": "check_text", "value": "Saved" }] },
        { "step_number": 2, "actions": [{ "kind": "click", "selector": "#delete" }], "cleanup": true,
          "unchecked": [{ "item": "the record", "why": "removed" }] }
    ] })).unwrap();
    assert_eq!(refusal(sc.clone()), "case 7 step 2: a clean-up's \"unchecked\" is one sentence saying what it removes");
    sc.steps[1].unchecked = Some("removes the record".into());
    v2_lib::autorun::store::check_scripts(&[sc]).unwrap();
}

#[test]
fn order_saves_from_many_threads_lose_none() {
    let dir = TempDir::new();
    let root = dir.path().to_path_buf();
    // The threads start together, and each saves several ids, so their
    // read-merge-write steps overlap if nothing orders them.
    let start = std::sync::Arc::new(std::sync::Barrier::new(8));
    let threads: Vec<_> = (0..8)
        .map(|i| {
            let (root, start) = (root.clone(), std::sync::Arc::clone(&start));
            std::thread::spawn(move || {
                start.wait();
                for n in 0..5 {
                    v2_lib::autorun::store::save_order_merged(&root, 4242, &[i * 5 + n]).unwrap();
                }
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
    let mut held = load_order(&root, 4242).expect("an order was saved");
    held.sort();
    assert_eq!(held, (0..40).collect::<Vec<i32>>());
}

/// A clear that comes while an append holds the order lock waits for it and
/// then removes the order: it is not lost, and the append's write is not
/// put back over it.
#[test]
fn a_clear_while_an_order_is_being_saved_is_not_lost() {
    let dir = TempDir::new();
    let root = dir.path().to_path_buf();
    save_order(&root, 7, &[1, 2]).unwrap();
    let (held_tx, held_rx) = std::sync::mpsc::channel::<()>();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let (saver_root, clearer_root) = (root.clone(), root.clone());
    // An append: reads the order, then holds the lock until told.
    let saver = std::thread::spawn(move || {
        v2_lib::autorun::store::with_order_locked(|| {
            let mut ids = load_order(&saver_root, 7).unwrap();
            ids.push(3);
            held_tx.send(()).unwrap();
            release_rx.recv().unwrap();
            save_order(&saver_root, 7, &ids).unwrap();
        });
    });
    held_rx.recv().unwrap();
    let cleared = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = std::sync::Arc::clone(&cleared);
    let clearer = std::thread::spawn(move || {
        clear_order(&clearer_root, 7).unwrap();
        flag.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!cleared.load(std::sync::atomic::Ordering::SeqCst), "the clear ran while the order lock was held");
    release_tx.send(()).unwrap();
    saver.join().unwrap();
    clearer.join().unwrap();
    assert!(load_order(&root, 7).is_none(), "the clear came after the append and removed the order");
}
