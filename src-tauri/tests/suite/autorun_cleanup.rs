//! Clean up test-made drafts (design doc section 4): the preview's filters,
//! what can be deleted, the run with the fake browsers, the prove rule for
//! a delete template, the refusals that keep a delete template out of
//! everything but Clean up, and the tripwire that keeps Clean up out of the
//! bridge and the MCP tools.

use crate::api_templates_runner::{answer, rig, FakeBrowsers, Rig, ORG, PAGE, PROJECT, QUICK_PAUSES};
use crate::common::quick;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use v2_lib::api_templates::runner::RUN_LIMIT;
use v2_lib::api_templates::{store, ApiTemplate, Proven};
use v2_lib::autorun::cleanup::{
    delete_template_for, is_session_id, more_than_one_kind, no_delete_template, not_active, not_this_sessions, preview,
    ran_elsewhere, run_cleanup_within, undo_explore_session_within, undo_plan, CleanupPick, CleanupProgress,
    CleanupQuery, NOT_A_SESSION, NOTHING_NAMED, NOTHING_TO_DELETE, NOT_IN_PREVIEW, NO_SUCH_ENVIRONMENT, OLDER_THAN_MIN, PREFIX_NEEDED, PROVE_REFUSAL,
};
use v2_lib::autorun::test_made::{self, TestMade};

/// The time every test looks from.
fn now() -> chrono::DateTime<chrono::Utc> {
    "2026-10-06T12:00:00Z".parse().unwrap()
}

/// `now` less `minutes`, as the record writes a time.
fn ago(minutes: i64) -> String {
    (now() - chrono::Duration::minutes(minutes)).format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

const DAY: i64 = 24 * 60;

fn entry(env: &str, kind: &str, id: &str, name: &str, minutes_old: i64, status: &str) -> TestMade {
    TestMade {
        environment: env.into(),
        kind: kind.into(),
        id: id.into(),
        name: name.into(),
        created_at: ago(minutes_old),
        fixture: "draft-cycle".into(),
        run_id: "run-1".into(),
        case_id: None,
        status: status.into(),
    }
}

/// Writes the record as the fixture runner would have left it. The record's
/// writers are the crate's own, so a test puts the file there itself.
pub(crate) fn seed(root: &Path, entries: &[TestMade]) {
    std::fs::write(root.join("test-made.json"), serde_json::to_string_pretty(entries).unwrap()).unwrap();
}

pub(crate) fn status_of(root: &Path, env: &str, kind: &str, id: &str) -> String {
    test_made::list(root)
        .into_iter()
        .find(|e| e.environment == env && e.kind == kind && e.id == id)
        .map(|e| e.status)
        .expect("in the record")
}

pub(crate) fn active(root: &Path) -> v2_lib::environments::Environment {
    v2_lib::environments::active(root).unwrap()
}

fn proof(at: &str, env: Option<&str>) -> Proven {
    Proven {
        at: at.into(),
        origin: "https://hr.example.internal".into(),
        account: "admin".into(),
        outputs: BTreeMap::new(),
        environment: env.map(str::to_string),
        via: None,
    }
}

/// A delete template for `kind`: one request that deletes the record named
/// by `{{id}}`. Unproven; `proven` adds the proof.
fn delete_draft(id: &str, kind: Option<&str>) -> ApiTemplate {
    let mut v = json!({
        "id": id, "title": "Delete a draft", "module": "PMS", "effect": "delete",
        "description": "d", "sources": ["x:1"], "antiforgery": { "page": PAGE },
        "params": [ { "name": "id", "type": "string", "required": true } ],
        "steps": [ { "name": "Delete", "method": "POST", "path": "/hr/pmsv10/performancecycle",
                     "query": { "handler": "DeleteCycle" }, "form": { "Id": "{{id}}" } } ],
        "outputs": []
    });
    if let Some(k) = kind {
        v["deletes_kind"] = json!(k);
    }
    serde_json::from_value(v).unwrap()
}

fn proven(mut t: ApiTemplate, at: &str, env: Option<&str>) -> ApiTemplate {
    t.proven = Some(proof(at, env));
    t
}

fn query(root: &Path, prefix: &str, days: i32) -> CleanupQuery {
    CleanupQuery { environment: active(root).id, prefix: prefix.into(), older_than_days: days }
}

fn ids(lines: &[v2_lib::autorun::cleanup::CleanupLine]) -> Vec<&str> {
    lines.iter().map(|l| l.entry.id.as_str()).collect()
}

/// Review Focus 4: the status, environment, prefix and age filters, each at
/// its boundary.
#[test]
fn the_preview_filters_by_status_environment_prefix_and_age() {
    let dir = tempfile::tempdir().unwrap();
    let env = active(dir.path()).id;
    seed(
        dir.path(),
        &[
            entry(&env, "cycle", "1", "AUTOTEST exactly seven days", 7 * DAY, "present"),
            entry(&env, "cycle", "2", "autotest in lower case", 8 * DAY, "present"),
            entry(&env, "cycle", "3", "AUTOTEST a minute too young", 7 * DAY - 1, "present"),
            entry(&env, "cycle", "4", "AUTOTEST already deleted", 30 * DAY, "deleted"),
            entry(&env, "cycle", "5", "AUTOTEST failed before", 30 * DAY, "delete failed: expected status 200, got 500"),
            entry("env-0000ffff", "cycle", "6", "AUTOTEST elsewhere", 30 * DAY, "present"),
            entry(&env, "cycle", "7", "Manual cycle", 30 * DAY, "present"),
            entry(&env, "cycle", "8", "AUTOTES too short a name", 30 * DAY, "present"),
        ],
    );
    let lines = preview(dir.path(), ORG, PROJECT, &query(dir.path(), "AUTOTEST", 7), now()).unwrap();
    assert_eq!(ids(&lines), vec!["1", "2", "5"], "{lines:?}");

    // The prefix is trimmed and its case does not matter.
    let lines = preview(dir.path(), ORG, PROJECT, &query(dir.path(), "  autoTest ", 7), now()).unwrap();
    assert_eq!(ids(&lines), vec!["1", "2", "5"]);

    // A day older is a day fewer: 8 days leaves out the one exactly 7 old.
    let lines = preview(dir.path(), ORG, PROJECT, &query(dir.path(), "AUTOTEST", 8), now()).unwrap();
    assert_eq!(ids(&lines), vec!["2", "5"]);

    // One day takes in the one a minute short of seven.
    let lines = preview(dir.path(), ORG, PROJECT, &query(dir.path(), "AUTOTEST", 1), now()).unwrap();
    assert_eq!(ids(&lines), vec!["1", "2", "3", "5"]);
}

#[test]
fn the_preview_refuses_what_it_cannot_filter_by() {
    let dir = tempfile::tempdir().unwrap();
    for days in [0, -1] {
        assert_eq!(preview(dir.path(), ORG, PROJECT, &query(dir.path(), "AUTOTEST", days), now()), Err(OLDER_THAN_MIN.to_string()));
    }
    assert_eq!(OLDER_THAN_MIN, "older than must be at least 1 day");
    assert_eq!(preview(dir.path(), ORG, PROJECT, &query(dir.path(), "   ", 7), now()), Err(PREFIX_NEEDED.to_string()));
    let elsewhere = CleanupQuery { environment: "env-0000ffff".into(), prefix: "AUTOTEST".into(), older_than_days: 7 };
    assert_eq!(preview(dir.path(), ORG, PROJECT, &elsewhere, now()), Err(NO_SUCH_ENVIRONMENT.to_string()));
}

/// A kind with no proven delete template - none at all, only an unproven
/// one, one proven in another environment, or an old delete template that
/// names no kind - is shown, not deletable, with its note.
#[test]
fn a_kind_with_no_proven_delete_template_is_not_deletable() {
    let dir = tempfile::tempdir().unwrap();
    let env = active(dir.path());
    for t in [
        proven(delete_draft("remove-cycle", Some("cycle")), "2026-10-01 09:00:00", Some(&env.name)),
        delete_draft("remove-suite", Some("suite")),
        proven(delete_draft("remove-goal", Some("goal")), "2026-10-01 09:00:00", Some("Staging")),
        proven(delete_draft("remove-anything", None), "2026-10-01 09:00:00", None),
    ] {
        store::save(dir.path(), ORG, PROJECT, &t).unwrap();
    }
    seed(
        dir.path(),
        &[
            entry(&env.id, "cycle", "1", "AUTOTEST cycle", 9 * DAY, "present"),
            entry(&env.id, "suite", "2", "AUTOTEST suite", 9 * DAY, "present"),
            entry(&env.id, "goal", "3", "AUTOTEST goal", 9 * DAY, "present"),
            entry(&env.id, "plan", "4", "AUTOTEST plan", 9 * DAY, "present"),
        ],
    );
    let lines = preview(dir.path(), ORG, PROJECT, &query(dir.path(), "AUTOTEST", 7), now()).unwrap();
    let got: Vec<(bool, Option<&str>)> = lines.iter().map(|l| (l.deletable, l.note.as_deref())).collect();
    assert_eq!(
        got,
        vec![
            (true, None),
            (false, Some("no proven delete template for suite")),
            (false, Some("no proven delete template for goal")),
            (false, Some("no proven delete template for plan")),
        ]
    );
    assert_eq!(no_delete_template("suite"), "no proven delete template for suite");
}

/// Of several proven delete templates for a kind, the most recently proven
/// one that names the chosen environment; a proof that names none does not
/// count, nor does one of the wrong shape.
#[test]
fn the_newest_proven_delete_template_is_the_one_used() {
    let older = proven(delete_draft("older", Some("cycle")), "2026-10-01 09:00:00", Some("Default"));
    let newer = proven(delete_draft("newer", Some("cycle")), "2026-10-02 09:00:00", Some("default"));
    let unnamed = proven(delete_draft("unnamed", Some("cycle")), "2026-10-04 09:00:00", None);
    let other = proven(delete_draft("other", Some("cycle")), "2026-10-05 09:00:00", Some("Staging"));
    let all = [older.clone(), newer, unnamed.clone(), other];
    assert_eq!(delete_template_for(&all, "cycle", "Default").map(|t| t.id.as_str()), Some("newer"), "names ignore case");
    assert_eq!(delete_template_for(&all, "cycle", "Staging").map(|t| t.id.as_str()), Some("other"));
    assert_eq!(delete_template_for(&all[..1], "cycle", "Default").map(|t| t.id.as_str()), Some("older"));
    assert_eq!(delete_template_for(&all, "suite", "Default"), None);
    assert_eq!(delete_template_for(&[unnamed], "cycle", "Default"), None, "a proof naming no environment");
    let wide = proven(with_target(delete_draft("wide", Some("cycle"))), "2026-10-06 09:00:00", Some("Default"));
    assert_eq!(delete_template_for(&[wide], "cycle", "Default"), None, "an old file of the wrong shape");
}

/// `t` with a second param, `target`, that its step also sends.
fn with_target(mut t: ApiTemplate) -> ApiTemplate {
    t.params.push(serde_json::from_value(json!({ "name": "target", "type": "string", "required": true })).unwrap());
    t.steps[0].form.as_mut().unwrap().insert("Target".into(), "{{target}}".into());
    t
}

/// Review Focus 1 of the fix round: a delete template takes exactly one
/// value, `id` (required, no default), and a step uses it.
#[test]
fn a_delete_template_takes_exactly_one_value_id() {
    use v2_lib::api_templates::{check, DELETE_SHAPE};
    assert_eq!(DELETE_SHAPE, "a delete template takes exactly one value, id, and deletes only that record");
    assert_eq!(check(&delete_draft("remove-cycle", Some("cycle"))), Vec::<String>::new(), "the valid shape");

    let refused = |t: &ApiTemplate| check(t).contains(&DELETE_SHAPE.to_string());
    assert!(refused(&with_target(delete_draft("x", Some("cycle")))), "an extra param");

    let mut optional = delete_draft("x", Some("cycle"));
    optional.params.push(
        serde_json::from_value(json!({ "name": "scope", "type": "string", "required": false, "default": "all" })).unwrap(),
    );
    assert!(refused(&optional), "an optional param with a default");

    let mut id_default = delete_draft("x", Some("cycle"));
    id_default.params[0] = serde_json::from_value(json!({ "name": "id", "type": "string", "required": false, "default": "1" })).unwrap();
    assert!(refused(&id_default), "an id with a default");

    let mut unused = delete_draft("x", Some("cycle"));
    unused.steps[0].form = Some(BTreeMap::from([("Id".to_string(), "7".to_string())]));
    assert!(refused(&unused), "an id no step sends");
}

/// The `id` param is a string or a number: a date, a boolean or a list is
/// refused.
#[test]
fn a_delete_templates_id_is_a_string_or_a_number() {
    use v2_lib::api_templates::{check, delete_shape_ok, DELETE_SHAPE};
    for (kind, ok) in [("string", true), ("number", true), ("date", false), ("boolean", false), ("list", false)] {
        let mut t = delete_draft("x", Some("cycle"));
        t.params[0] = serde_json::from_value(json!({ "name": "id", "type": kind, "required": true })).unwrap();
        assert_eq!(delete_shape_ok(&t), ok, "{kind}");
        assert_eq!(check(&t).contains(&DELETE_SHAPE.to_string()), !ok, "{kind}");
    }
}

/// A delete template whose first step looks something up (a GET that
/// captures `target`) and whose POST then deletes `{{target}}`, or a record
/// written into the template, never reaches anything: refused at check, at
/// preflight in Cleanup mode, and never offered by `delete_template_for`.
fn looks_up_then_deletes(post_form: &str) -> ApiTemplate {
    serde_json::from_value(json!({
        "id": "remove-cycle", "title": "Delete a draft", "module": "PMS", "effect": "delete",
        "description": "d", "sources": ["x:1"], "antiforgery": { "page": PAGE },
        "deletes_kind": "cycle",
        "params": [ { "name": "id", "type": "string", "required": true } ],
        "steps": [
            { "name": "Find", "method": "GET", "path": "/hr/pmsv10/performancecycle",
              "query": { "handler": "Find", "Id": "{{id}}" }, "capture": { "target": "$.other" } },
            { "name": "Delete", "method": "POST", "path": "/hr/pmsv10/performancecycle",
              "query": { "handler": "DeleteCycle" }, "form": { "Id": post_form } }
        ],
        "outputs": []
    }))
    .unwrap()
}

fn refused_everywhere(t: ApiTemplate) {
    use v2_lib::api_templates::runner::{preflight, Mode, RunRequest};
    use v2_lib::api_templates::{check, delete_shape_ok, DELETE_SHAPE};
    assert!(!delete_shape_ok(&t));
    assert!(check(&t).contains(&DELETE_SHAPE.to_string()), "check: {:?}", check(&t));
    let dir = tempfile::tempdir().unwrap();
    v2_lib::autorun::recipe::save_recipe(dir.path(), ORG, PROJECT, &crate::common::recipe()).unwrap();
    v2_lib::autorun::accounts::save_accounts(dir.path(), &[crate::common::account()]).unwrap();
    let proven_t = proven(t, "2026-10-01 09:00:00", Some("Default"));
    let mut values = serde_json::Map::new();
    values.insert("id".into(), json!("1"));
    let req = RunRequest {
        org: ORG.into(),
        project: PROJECT.into(),
        account: "admin".into(),
        values,
        mode: Mode::Cleanup,
        template: proven_t.clone(),
        step_limit: None,
        keep: Default::default(),
    };
    let problems = preflight(dir.path(), &req, None).unwrap_err();
    assert!(problems.contains(&DELETE_SHAPE.to_string()), "preflight: {problems:?}");
    assert_eq!(delete_template_for(&[proven_t], "cycle", "Default"), None);
}

#[test]
fn only_id_may_appear_in_a_delete_template() {
    // A captured value standing in for the record.
    refused_everywhere(looks_up_then_deletes("{{target}}"));
}

#[test]
fn every_post_step_of_a_delete_template_uses_id() {
    // A record written into the template: the POST never uses `{{id}}`,
    // though the GET before it does.
    refused_everywhere(looks_up_then_deletes("12345"));
    // The same template deleting `{{id}}` is the valid shape.
    let ok = looks_up_then_deletes("{{id}}");
    let mut ok = ok;
    ok.steps[0].capture.clear();
    assert_eq!(v2_lib::api_templates::check(&ok), Vec::<String>::new());
}

/// Only the fixture runner and a run's build of a missing record add to the
/// record of test-made drafts, and only Clean up changes a status - a crate-wide scan of every caller. The
/// prove path marks the entry it deleted through `cleanup::proof_deleted`,
/// which lives in `autorun/cleanup.rs`, so it is no caller of its own.
#[test]
fn only_the_fixture_runner_records_and_only_clean_up_sets_a_status() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut records = Vec::new();
    let mut explore_records = Vec::new();
    let mut statuses = Vec::new();
    let mut stack = vec![src.clone()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
                let name = p.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
                if text.contains("test_made::record(") {
                    records.push(name.clone());
                }
                if text.contains("test_made::record_explore(") {
                    explore_records.push(name.clone());
                }
                // The definition itself is not a call.
                if text.lines().any(|l| l.contains("set_status(") && !l.contains("fn set_status(")) {
                    statuses.push(name);
                }
            }
        }
    }
    records.sort();
    assert_eq!(records, vec!["api_templates/fixture_run.rs", "autorun/needs_build_run.rs"]);
    assert_eq!(explore_records, vec!["autorun/explore.rs"]);
    assert_eq!(statuses, vec!["autorun/cleanup.rs"]);
}

/// Outside Clean up, the only thing that may mark a test-made draft
/// deleted is a successful prove of a delete template: `proof_deleted` is
/// called from the prove handler in `ai_bridge.rs`
/// (`run_api_template_request`) and from nowhere else but `cleanup.rs`
/// itself - a crate-wide scan naming the function each call sits in.
#[test]
fn only_a_successful_prove_or_clean_up_calls_proof_deleted() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut callers = Vec::new();
    let mut stack = vec![src.clone()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
                let name = p.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
                let mut current_fn = String::new();
                for line in text.lines() {
                    let t = line.trim_start();
                    if t.starts_with("//") {
                        continue;
                    }
                    // The nearest `fn` above a call is the function it is in.
                    if let Some(i) = t.find("fn ") {
                        let head = &t[..i];
                        if head.split_whitespace().all(|w| {
                            matches!(w, "pub" | "pub(crate)" | "pub(super)" | "async" | "const" | "unsafe")
                        }) {
                            current_fn = t[i + 3..]
                                .split(|c: char| c == '(' || c == '<')
                                .next()
                                .unwrap_or("")
                                .trim()
                                .to_string();
                        }
                    }
                    if line.contains("proof_deleted(") && !line.contains("fn proof_deleted(") {
                        callers.push(format!("{name}::{current_fn}"));
                    }
                }
            }
        }
    }
    callers.sort();
    callers.dedup();
    let prove = "ai_bridge/template_routes.rs::run_api_template_request".to_string();
    let stray: Vec<_> = callers.iter().filter(|c| **c != prove && !c.starts_with("autorun/cleanup.rs::")).collect();
    assert!(stray.is_empty(), "proof_deleted called from {stray:?}");
    assert!(callers.contains(&prove), "the prove handler no longer marks what it deleted: {callers:?}");
}

/// The same rule at cleanup, for a file saved before it: preflight refuses
/// it in Cleanup mode, the preview does not offer it, and nothing is sent.
#[tokio::test]
async fn a_saved_delete_template_with_another_value_is_refused_at_cleanup() {
    use v2_lib::api_templates::runner::{preflight, Mode, RunRequest};
    use v2_lib::api_templates::DELETE_SHAPE;
    let _act = crate::serial::activity_log();
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let (mut r, env) = cleanup_rig(vec![], &[("81", "AUTOTEST cycle", 9)]);
    let name = active(r.root.path()).name;
    let wide = proven(with_target(delete_draft("remove-cycle", Some("cycle"))), "2026-10-02 09:00:00", Some(&name));
    store::save(r.root.path(), ORG, PROJECT, &wide).unwrap();

    let mut values = serde_json::Map::new();
    values.insert("id".into(), json!("81"));
    values.insert("target".into(), json!("anything"));
    let req = RunRequest {
        org: ORG.into(),
        project: PROJECT.into(),
        account: "admin".into(),
        values,
        mode: Mode::Cleanup,
        template: wide,
        step_limit: None,
        keep: Default::default(),
    };
    let problems = preflight(r.root.path(), &req, None).unwrap_err();
    assert!(problems.contains(&DELETE_SHAPE.to_string()), "{problems:?}");

    let q = q_for(&r);
    let lines = preview(r.root.path(), ORG, PROJECT, &q, now()).unwrap();
    assert_eq!(lines[0].note.as_deref(), Some("no proven delete template for cycle"));
    let got = clean(&mut r, &q, &["81"], &AtomicBool::new(false), &mut vec![], None).await;
    assert_eq!(got, Err(NOTHING_TO_DELETE.to_string()));
    assert_eq!(r.browsers.opened, 0);
    assert!(r.fetched().is_empty(), "nothing sent");
    assert_eq!(status_of(r.root.path(), &env, "cycle", "81"), "present");
}

/// Review Focus 4 of the fix round: entries in the preview whose only delete
/// template was proven before environments existed are not deletable.
#[test]
fn a_proof_that_names_no_environment_does_not_count() {
    let dir = tempfile::tempdir().unwrap();
    let env = active(dir.path());
    store::save(dir.path(), ORG, PROJECT, &proven(delete_draft("remove-cycle", Some("cycle")), "2026-10-01 09:00:00", None))
        .unwrap();
    seed(dir.path(), &[entry(&env.id, "cycle", "1", "AUTOTEST cycle", 9 * DAY, "present")]);
    let lines = preview(dir.path(), ORG, PROJECT, &query(dir.path(), "AUTOTEST", 7), now()).unwrap();
    assert!(!lines[0].deletable);
    assert_eq!(lines[0].note.as_deref(), Some("no proven delete template for cycle"));
}

/// Review Focus 3 of the fix round: a cleanup states the query it was
/// previewed with; any other is refused.
#[test]
fn a_cleanup_must_state_the_query_it_previewed() {
    use v2_lib::autorun::cleanup::{previewed, remember_preview, PREVIEW_FIRST};
    let _root = crate::serial::autorun();
    let a = CleanupQuery { environment: "env-aaaa0001".into(), prefix: "AUTOTEST".into(), older_than_days: 7 };
    remember_preview(ORG, PROJECT, &a);
    assert_eq!(previewed(ORG, PROJECT, &a), Ok(()));
    let same = CleanupQuery { prefix: "  autotest ".into(), ..a.clone() };
    assert_eq!(previewed(ORG, PROJECT, &same), Ok(()), "trimmed, case ignored");
    for b in [
        CleanupQuery { prefix: "QA".into(), ..a.clone() },
        CleanupQuery { older_than_days: 8, ..a.clone() },
        CleanupQuery { environment: "env-aaaa0002".into(), ..a.clone() },
    ] {
        assert_eq!(previewed(ORG, PROJECT, &b), Err(PREVIEW_FIRST.to_string()), "{b:?}");
    }
    assert_eq!(previewed("Other", PROJECT, &a), Err(PREVIEW_FIRST.to_string()));
    assert_eq!(previewed(ORG, "Other", &a), Err(PREVIEW_FIRST.to_string()));
    assert_eq!(PREVIEW_FIRST, "preview the drafts to clean up first");
}

/// Review Focus 2 of the fix round: cycle 42 and suite 42 in one preview;
/// ticking cycle 42 deletes only cycle 42.
#[tokio::test]
async fn kind_and_id_together_name_what_is_deleted() {
    let _act = crate::serial::activity_log();
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let (mut r, env) = cleanup_rig(vec![answer(200, json!({ "success": true }))], &[("42", "AUTOTEST cycle", 9)]);
    let name = active(r.root.path()).name;
    let suites = proven(delete_draft("remove-suite", Some("suite")), "2026-10-01 09:00:00", Some(&name));
    store::save(r.root.path(), ORG, PROJECT, &suites).unwrap();
    let mut made = test_made::list(r.root.path());
    made.push(entry(&env, "suite", "42", "AUTOTEST suite", 9 * DAY, "present"));
    seed(r.root.path(), &made);
    let q = q_for(&r);
    assert!(preview(r.root.path(), ORG, PROJECT, &q, now()).unwrap().iter().all(|l| l.deletable));

    // A pair not in the preview is refused, though its id is there.
    let got = clean(&mut r, &q, &["goal:42"], &AtomicBool::new(false), &mut vec![], None).await;
    assert_eq!(got, Err(NOT_IN_PREVIEW.to_string()));

    let report = clean(&mut r, &q, &["cycle:42"], &AtomicBool::new(false), &mut vec![], None).await.unwrap();
    assert_eq!(report.results.len(), 1);
    assert_eq!((report.results[0].kind.as_str(), report.results[0].id.as_str()), ("cycle", "42"));
    assert_eq!(deleted_ids(&r), vec![json!("42")]);
    assert_eq!(status_of(r.root.path(), &env, "cycle", "42"), "deleted");
    assert_eq!(status_of(r.root.path(), &env, "suite", "42"), "present");
}

/// A delete template for cycles with its own title and form field, so a
/// run's request shows which of several it used.
fn titled_delete(id: &str, title: &str, field: &str, at: &str, env: &str) -> ApiTemplate {
    let mut t = proven(delete_draft(id, Some("cycle")), at, Some(env));
    t.title = title.into();
    t.steps[0].form = Some(BTreeMap::from([(field.to_string(), "{{id}}".to_string())]));
    t
}

/// Each deletable line names the most recently proven delete template for
/// its kind; a line that cannot be deleted names none.
#[test]
fn the_preview_names_the_most_recently_proven_delete_template() {
    let dir = tempfile::tempdir().unwrap();
    let env = active(dir.path());
    for t in [
        titled_delete("old-cycle", "Delete a cycle (old)", "Id", "2026-10-01 09:00:00", &env.name),
        titled_delete("new-cycle", "Delete a cycle (new)", "Id", "2026-10-02 09:00:00", &env.name),
        {
            let mut t = proven(delete_draft("remove-suite", Some("suite")), "2026-10-01 09:00:00", Some(&env.name));
            t.title = String::new();
            t
        },
    ] {
        store::save(dir.path(), ORG, PROJECT, &t).unwrap();
    }
    seed(
        dir.path(),
        &[
            entry(&env.id, "cycle", "1", "AUTOTEST cycle", 9 * DAY, "present"),
            entry(&env.id, "suite", "2", "AUTOTEST suite", 9 * DAY, "present"),
            entry(&env.id, "plan", "3", "AUTOTEST plan", 9 * DAY, "present"),
        ],
    );
    let lines = preview(dir.path(), ORG, PROJECT, &query(dir.path(), "AUTOTEST", 7), now()).unwrap();
    let got: Vec<Option<&str>> = lines.iter().map(|l| l.template.as_deref()).collect();
    assert_eq!(got, vec![Some("Delete a cycle (new)"), Some("remove-suite"), None]);
    assert!(!lines[2].deletable);
}

/// The template the preview names is the one the run sends with.
#[tokio::test]
async fn the_preview_and_the_run_use_the_same_delete_template() {
    let _act = crate::serial::activity_log();
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let (mut r, _env) = cleanup_rig(vec![answer(200, json!({ "success": true }))], &[("31", "AUTOTEST one", 9)]);
    let env = active(r.root.path());
    store::save(
        r.root.path(),
        ORG,
        PROJECT,
        &titled_delete("newer-cycle", "Delete a cycle (newer)", "CycleId", "2026-10-03 09:00:00", &env.name),
    )
    .unwrap();
    let q = query(r.root.path(), "AUTOTEST", 7);
    let lines = preview(r.root.path(), ORG, PROJECT, &q, now()).unwrap();
    assert_eq!(lines[0].template.as_deref(), Some("Delete a cycle (newer)"));

    clean(&mut r, &q, &["31"], &AtomicBool::new(false), &mut vec![], None).await.unwrap();
    let sent = &r.fetched()[0][0]["body"]["fields"];
    assert_eq!(sent["CycleId"], json!("31"), "the run sent through the template the preview named: {sent}");
    assert!(sent.get("Id").is_none());
}

/// A rig whose root holds a proven delete template for cycles and the
/// record `entries` (each in the active environment).
pub(crate) fn cleanup_rig(responses: Vec<Value>, entries: &[(&str, &str, i64)]) -> (Rig, String) {
    let r = rig(responses, None);
    let env = active(r.root.path());
    let t = proven(delete_draft("remove-cycle", Some("cycle")), "2026-10-01 09:00:00", Some(&env.name));
    store::save(r.root.path(), ORG, PROJECT, &t).unwrap();
    let made: Vec<TestMade> =
        entries.iter().map(|(id, name, days)| entry(&env.id, "cycle", id, name, days * DAY, "present")).collect();
    seed(r.root.path(), &made);
    (r, env.id)
}

async fn clean(
    r: &mut Rig,
    q: &CleanupQuery,
    chosen: &[&str],
    cancel: &AtomicBool,
    heard: &mut Vec<CleanupProgress>,
    stop_after: Option<u32>,
) -> Result<v2_lib::autorun::cleanup::CleanupReport, String> {
    // `kind:id`, or a bare id for a cycle.
    let chosen: Vec<CleanupPick> = chosen
        .iter()
        .map(|s| match s.split_once(':') {
            Some((kind, id)) => CleanupPick { kind: kind.into(), id: id.into() },
            None => CleanupPick { kind: "cycle".into(), id: s.to_string() },
        })
        .collect();
    run_cleanup_within(
        &mut r.browsers,
        r.root.path(),
        ORG,
        PROJECT,
        q,
        &chosen,
        &quick(),
        RUN_LIMIT,
        &QUICK_PAUSES,
        now(),
        cancel,
        |p| {
            if stop_after == Some(p.done) {
                cancel.store(true, Ordering::SeqCst);
            }
            heard.push(p);
        },
    )
    .await
}

pub(crate) fn deleted_ids(r: &Rig) -> Vec<Value> {
    r.fetched().iter().map(|f| f[0]["body"]["fields"]["Id"].clone()).collect()
}

/// The ticked drafts go one at a time, in the record's order, in one
/// browser signed in once; each is marked deleted and said as it goes. An
/// unticked one, and an entry of the same id in another environment, stay
/// as they were (`test_made::set_status` matches environment, kind and id).
#[tokio::test]
async fn the_run_deletes_in_order_and_records_each() {
    let _act = crate::serial::activity_log();
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let (mut r, env) = cleanup_rig(
        vec![answer(200, json!({ "success": true })), answer(200, json!({ "success": true }))],
        &[("11", "AUTOTEST first", 9), ("12", "AUTOTEST second", 8), ("13", "AUTOTEST left alone", 8)],
    );
    let mut made = test_made::list(r.root.path());
    made.push(entry("env-0000ffff", "cycle", "11", "AUTOTEST first", 9 * DAY, "present"));
    seed(r.root.path(), &made);

    let q = query(r.root.path(), "AUTOTEST", 7);
    let cancel = AtomicBool::new(false);
    let mut heard = vec![];
    let report = clean(&mut r, &q, &["12", "11"], &cancel, &mut heard, None).await.unwrap();

    assert_eq!(deleted_ids(&r), vec![json!("11"), json!("12")], "in the record's order");
    assert_eq!(
        heard,
        vec![
            CleanupProgress { done: 1, total: 2, kind: "cycle".into(), id: "11".into(), outcome: "deleted".into() },
            CleanupProgress { done: 2, total: 2, kind: "cycle".into(), id: "12".into(), outcome: "deleted".into() },
        ]
    );
    assert!(!report.stopped);
    assert_eq!(report.total, 2);
    assert!(report.results.iter().all(|x| x.ok && x.outcome == "deleted"), "{report:?}");
    assert_eq!(status_of(r.root.path(), &env, "cycle", "11"), "deleted");
    assert_eq!(status_of(r.root.path(), &env, "cycle", "12"), "deleted");
    assert_eq!(status_of(r.root.path(), &env, "cycle", "13"), "present", "not ticked");
    assert_eq!(status_of(r.root.path(), "env-0000ffff", "cycle", "11"), "present", "another environment's");
    assert_eq!((r.browsers.opened, r.browsers.closed, r.sign_ins()), (1, 1, 1));

    // Deleted ones leave the preview.
    let lines = preview(r.root.path(), ORG, PROJECT, &q, now()).unwrap();
    assert_eq!(ids(&lines), vec!["13"]);
}

/// A delete that fails is recorded with the runner's own sentence, said as
/// it comes, and the cleanup goes on to the next; the failed one is in the
/// next preview again.
#[tokio::test]
async fn a_failed_delete_is_recorded_with_its_reason() {
    let _act = crate::serial::activity_log();
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let (mut r, env) = cleanup_rig(
        vec![answer(500, json!({ "error": "no" })), answer(200, json!({ "success": true }))],
        &[("21", "AUTOTEST refused", 9), ("22", "AUTOTEST fine", 9)],
    );
    let q = query(r.root.path(), "AUTOTEST", 7);
    let cancel = AtomicBool::new(false);
    let mut heard = vec![];
    let report = clean(&mut r, &q, &["21", "22"], &cancel, &mut heard, None).await.unwrap();

    let why = &heard[0].outcome;
    assert!(why.starts_with("nothing had been captured yet; failed at Delete (DeleteCycle)"), "{why}");
    assert!(why.contains("500"), "{why}");
    assert!(!why.contains("hr.example.internal"), "no host: {why}");
    assert_eq!(status_of(r.root.path(), &env, "cycle", "21"), format!("delete failed: {why}"));
    assert_eq!(status_of(r.root.path(), &env, "cycle", "22"), "deleted");
    assert_eq!(heard[1], CleanupProgress { done: 2, total: 2, kind: "cycle".into(), id: "22".into(), outcome: "deleted".into() });
    assert_eq!(report.results.iter().map(|x| x.ok).collect::<Vec<_>>(), vec![false, true]);

    let lines = preview(r.root.path(), ORG, PROJECT, &q, now()).unwrap();
    assert_eq!(ids(&lines), vec!["21"], "a failed delete is offered again");
}

/// Stop is heard between deletes: the one sent finishes, the rest stay
/// present.
#[tokio::test]
async fn stop_between_deletes_leaves_the_rest_present() {
    let _act = crate::serial::activity_log();
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let (mut r, env) = cleanup_rig(
        vec![answer(200, json!({ "success": true }))],
        &[("31", "AUTOTEST one", 9), ("32", "AUTOTEST two", 9), ("33", "AUTOTEST three", 9)],
    );
    let q = query(r.root.path(), "AUTOTEST", 7);
    let cancel = AtomicBool::new(false);
    let mut heard = vec![];
    let report = clean(&mut r, &q, &["31", "32", "33"], &cancel, &mut heard, Some(1)).await.unwrap();

    assert!(report.stopped);
    assert_eq!(report.results.len(), 1);
    assert_eq!(heard.len(), 1);
    assert_eq!(deleted_ids(&r), vec![json!("31")]);
    assert_eq!(status_of(r.root.path(), &env, "cycle", "31"), "deleted");
    assert_eq!(status_of(r.root.path(), &env, "cycle", "32"), "present");
    assert_eq!(status_of(r.root.path(), &env, "cycle", "33"), "present");
    assert_eq!(r.browsers.closed, 1, "the browser is closed on a stop too");

    // A stop before the first delete deletes nothing and opens nothing.
    let (mut r, _) = cleanup_rig(vec![], &[("41", "AUTOTEST one", 9)]);
    let cancel = AtomicBool::new(true);
    let q = q_for(&r);
    let report = clean(&mut r, &q, &["41"], &cancel, &mut vec![], None).await.unwrap();
    assert!(report.stopped);
    assert!(report.results.is_empty());
    assert_eq!(r.browsers.opened, 0);
}

fn q_for(r: &Rig) -> CleanupQuery {
    query(r.root.path(), "AUTOTEST", 7)
}

/// Only an id the preview shows now is deleted; one outside it - unknown,
/// already deleted, too young, of another environment - refuses the whole
/// run before anything opens. A choice with nothing deletable in it is
/// refused too, and so is an environment that is not the active one.
#[tokio::test]
async fn ids_outside_the_preview_are_refused_and_nothing_runs() {
    let _act = crate::serial::activity_log();
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let (mut r, env) = cleanup_rig(vec![], &[("51", "AUTOTEST old", 9), ("52", "AUTOTEST young", 1)]);
    let mut made = test_made::list(r.root.path());
    made.push(entry(&env, "cycle", "53", "AUTOTEST gone", 9 * DAY, "deleted"));
    made.push(entry(&env, "suite", "54", "AUTOTEST suite", 9 * DAY, "present"));
    seed(r.root.path(), &made);
    let q = q_for(&r);
    let cancel = AtomicBool::new(false);

    for chosen in [vec!["51", "999"], vec!["52"], vec!["53"], vec!["suite:51"]] {
        let got = clean(&mut r, &q, &chosen, &cancel, &mut vec![], None).await;
        assert_eq!(got, Err(NOT_IN_PREVIEW.to_string()), "{chosen:?}");
    }
    // In the preview, but no delete template for suites.
    let got = clean(&mut r, &q, &["suite:54"], &cancel, &mut vec![], None).await;
    assert_eq!(got, Err(NOTHING_TO_DELETE.to_string()));

    // Another environment, saved but not active.
    let mut staging = active(r.root.path());
    staging.id = String::new();
    staging.name = "Staging".into();
    let db = staging.db_id.clone();
    let file = v2_lib::environments::save_env(r.root.path(), staging, &[db]).unwrap();
    let staging = file.environments.iter().find(|e| e.name == "Staging").unwrap().id.clone();
    let mut made = test_made::list(r.root.path());
    made.push(entry(&staging, "cycle", "55", "AUTOTEST staging", 9 * DAY, "present"));
    seed(r.root.path(), &made);
    let there = CleanupQuery { environment: staging, ..q.clone() };
    let got = clean(&mut r, &there, &["55"], &cancel, &mut vec![], None).await;
    assert_eq!(got, Err(not_active("Staging")));

    assert_eq!(r.browsers.opened, 0, "nothing opened for a refused run");
    assert!(r.fetched().is_empty());
    for id in ["51", "52"] {
        assert_eq!(status_of(r.root.path(), &env, "cycle", id), "present");
    }
}

/// The bridge's prove of a delete template, end to end.
mod proving {
    use super::*;
    use v2_lib::ai_bridge::{api_template_prove, api_template_run, BridgeContext};
    use v2_lib::browser::launch::Browser;

    fn ctx() -> BridgeContext {
        BridgeContext { org: ORG.into(), project: PROJECT.into(), api_writes: true, ..BridgeContext::default() }
    }

    fn no_db(_: &BridgeContext) -> Result<crate::common::FakeStageDb, (u16, String)> {
        panic!("a database was asked for by a template that is on no flow")
    }

    fn never_opened(_: Browser) -> FakeBrowsers {
        panic!("a browser was opened for a call that should have been refused first")
    }

    fn body(id: Value) -> String {
        json!({ "template": delete_draft("remove-cycle", Some("cycle")), "account": "admin", "values": { "id": id } })
            .to_string()
    }

    /// Refused unless `{{id}}` is a present entry of the template's kind in
    /// the active environment: an unknown id, one already deleted, one of
    /// another kind, one of another environment. Nothing opens.
    #[tokio::test]
    async fn a_delete_template_proved_off_the_record_is_refused() {
        let _root = crate::serial::autorun();
        let _slot = crate::serial::api_template_run();
        let _act = crate::serial::activity_log();
        let dir = tempfile::tempdir().unwrap();
        v2_lib::autorun::store::set_root(dir.path().to_path_buf());
        v2_lib::autorun::recipe::save_recipe(dir.path(), ORG, PROJECT, &crate::common::recipe()).unwrap();
        v2_lib::autorun::accounts::save_accounts(dir.path(), &[crate::common::account()]).unwrap();
        let env = active(dir.path()).id;
        seed(
            dir.path(),
            &[
                entry(&env, "cycle", "61", "AUTOTEST gone", DAY, "deleted"),
                entry(&env, "suite", "62", "AUTOTEST suite", DAY, "present"),
                entry("env-0000ffff", "cycle", "63", "AUTOTEST elsewhere", DAY, "present"),
            ],
        );
        for id in [json!("999"), json!("61"), json!("62"), json!("63")] {
            let (status, out) = api_template_prove(&ctx(), &body(id.clone()), never_opened, no_db, &quick()).await;
            assert_eq!((status, out.as_str()), (400, PROVE_REFUSAL), "{id}");
        }
        assert_eq!(PROVE_REFUSAL, "a delete template is only proven on a draft the tests made");
        assert_eq!(store::load(dir.path(), ORG, PROJECT, "remove-cycle").unwrap(), None, "nothing saved");
    }

    /// A delete template with a second value is refused at prove, even on a
    /// present entry, and nothing is sent.
    #[tokio::test]
    async fn a_delete_template_with_another_value_is_refused_at_prove() {
        use v2_lib::api_templates::DELETE_SHAPE;
        let _root = crate::serial::autorun();
        let _slot = crate::serial::api_template_run();
        let _act = crate::serial::activity_log();
        let dir = tempfile::tempdir().unwrap();
        v2_lib::autorun::store::set_root(dir.path().to_path_buf());
        v2_lib::autorun::recipe::save_recipe(dir.path(), ORG, PROJECT, &crate::common::recipe()).unwrap();
        v2_lib::autorun::accounts::save_accounts(dir.path(), &[crate::common::account()]).unwrap();
        let env = active(dir.path()).id;
        seed(dir.path(), &[entry(&env, "cycle", "91", "AUTOTEST cycle", DAY, "present")]);
        let body = json!({
            "template": super::with_target(delete_draft("remove-cycle", Some("cycle"))),
            "account": "admin",
            "values": { "id": "91", "target": "anything" },
        })
        .to_string();
        let (status, out) = api_template_prove(&ctx(), &body, never_opened, no_db, &quick()).await;
        assert_eq!(status, 400);
        assert!(out.lines().any(|l| l == DELETE_SHAPE), "{out}");
        assert_eq!(status_of(dir.path(), &env, "cycle", "91"), "present");
        assert_eq!(store::load(dir.path(), ORG, PROJECT, "remove-cycle").unwrap(), None);
    }

    /// On a present entry the proof runs, is saved, and marks the entry it
    /// deleted - and only that one.
    #[tokio::test]
    async fn a_proof_on_the_record_marks_the_entry_deleted() {
        let _root = crate::serial::autorun();
        let _slot = crate::serial::api_template_run();
        let _act = crate::serial::activity_log();
        let _leases = crate::serial::account_leases();
        let mut r = rig(vec![answer(200, json!({ "success": true }))], None);
        let browsers =
            std::mem::replace(&mut r.browsers, FakeBrowsers { next: None, opened: 0, closed: 0, last: None });
        let root = r.root.path().to_path_buf();
        v2_lib::autorun::store::set_root(root.clone());
        let env = active(&root).id;
        seed(
            &root,
            &[entry(&env, "cycle", "71", "AUTOTEST cycle", DAY, "present"), entry(&env, "cycle", "72", "AUTOTEST other", DAY, "present")],
        );
        let (status, out) = api_template_prove(&ctx(), &body(json!("71")), |_| browsers, no_db, &quick()).await;
        assert_eq!(status, 200, "{out}");
        assert!(store::load(&root, ORG, PROJECT, "remove-cycle").unwrap().unwrap().proven.is_some());
        assert_eq!(status_of(&root, &env, "cycle", "71"), "deleted");
        assert_eq!(status_of(&root, &env, "cycle", "72"), "present");
        assert_eq!(deleted_ids(&r), vec![json!("71")]);
    }

    /// Review Focus 3, pinned beside Clean up: `run_api_template` refuses a
    /// saved delete template before anything opens.
    #[tokio::test]
    async fn run_api_template_refuses_a_delete_template() {
        let _root = crate::serial::autorun();
        let _slot = crate::serial::api_template_run();
        let _act = crate::serial::activity_log();
        let dir = tempfile::tempdir().unwrap();
        v2_lib::autorun::store::set_root(dir.path().to_path_buf());
        v2_lib::autorun::recipe::save_recipe(dir.path(), ORG, PROJECT, &crate::common::recipe()).unwrap();
        v2_lib::autorun::accounts::save_accounts(dir.path(), &[crate::common::account()]).unwrap();
        let t = proven(delete_draft("remove-cycle", Some("cycle")), "2026-10-01 09:00:00", None);
        store::save(dir.path(), ORG, PROJECT, &t).unwrap();
        let body = json!({ "id": "remove-cycle", "account": "admin", "values": { "id": "1" } }).to_string();
        let (status, out) = api_template_run(&ctx(), &body, never_opened, no_db, &quick()).await;
        assert_eq!(status, 400);
        assert_eq!(out, "template remove-cycle deletes, and only Clean up test-made drafts runs a delete template");
    }
}

/// Review Focus 3, pinned beside Clean up: a fixture refuses a delete
/// template step, at save and again when it runs, before any browser opens.
#[tokio::test]
async fn a_fixture_step_on_a_delete_template_is_refused() {
    use v2_lib::api_templates::fixture::{Fixture, FixtureStep};
    use v2_lib::api_templates::fixture_run::{run_fixture_within, Clock};
    let _act = crate::serial::activity_log();
    let _held = crate::serial::held_browsers();
    let mut r = rig(vec![], None);
    let t = proven(delete_draft("remove-cycle", Some("cycle")), "2026-10-01 09:00:00", None);
    store::save(r.root.path(), ORG, PROJECT, &t).unwrap();
    let f = Fixture {
        id: "deletes".into(),
        name: "Deletes".into(),
        account: "admin".into(),
        steps: vec![FixtureStep { template: "remove-cycle".into(), params: [("id".to_string(), "1".to_string())].into() }],
        outputs: BTreeMap::new(),
        creates: vec![],
        skip_stages: vec![],
    };
    let clock = Clock { year: 2026, month: 10, day: 6, hour: 12, minute: 0, second: 0 };
    let report =
        run_fixture_within(&mut r.browsers, r.root.path(), ORG, PROJECT, &f, &quick(), RUN_LIMIT, &QUICK_PAUSES, clock).await;
    assert!(!report.ok);
    assert_eq!(report.failed.as_deref(), Some("step 1: template remove-cycle deletes, and a fixture never deletes"));
    assert_eq!(r.browsers.opened, 0);
    assert!(r.fetched().is_empty());
}

/// Two explore sessions' ids, in the shape of a change list's file stem.
const S1: &str = "20261022-101500-admin";
const S2: &str = "20261022-103000-admin";

/// An entry an explore session made, in `env`.
fn explored(env: &str, kind: &str, id: &str, session: &str) -> TestMade {
    TestMade {
        fixture: "explore".into(),
        run_id: session.into(),
        ..entry(env, kind, id, &format!("explored {kind} {id}"), 5, "present")
    }
}

async fn undo(
    r: &mut Rig,
    session: &str,
    ids: &[&str],
    kind: Option<&str>,
) -> Result<v2_lib::autorun::cleanup::CleanupReport, String> {
    let ids: Vec<String> = ids.iter().map(|s| s.to_string()).collect();
    undo_explore_session_within(
        &mut r.browsers,
        r.root.path(),
        ORG,
        PROJECT,
        session,
        &ids,
        kind,
        &quick(),
        RUN_LIMIT,
        &QUICK_PAUSES,
        &AtomicBool::new(false),
        |_| {},
    )
    .await
}

/// An undo deletes the ids it names from its own session and nothing else:
/// not another session's create, and not a fixture's.
#[tokio::test]
async fn undo_deletes_only_this_sessions_verified_creates() {
    let _act = crate::serial::activity_log();
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let (mut r, env) = cleanup_rig(vec![answer(200, json!({ "success": true }))], &[("276", "AUTOTEST fixture", 9)]);
    let mut made = test_made::list(r.root.path());
    made.push(explored(&env, "cycle", "274", S1));
    made.push(explored(&env, "cycle", "275", S2));
    seed(r.root.path(), &made);

    let report = undo(&mut r, S1, &["274"], None).await.unwrap();
    assert_eq!(report.results.len(), 1, "{report:?}");
    assert!(report.results[0].ok && report.results[0].id == "274" && report.results[0].outcome == "deleted");
    assert_eq!(report.total, 1);
    assert_eq!(deleted_ids(&r), vec![json!("274")]);
    assert_eq!(status_of(r.root.path(), &env, "cycle", "274"), "deleted");
    assert_eq!(status_of(r.root.path(), &env, "cycle", "275"), "present");
    assert_eq!(status_of(r.root.path(), &env, "cycle", "276"), "present");
}

#[tokio::test]
async fn undo_refuses_an_id_this_session_did_not_verify() {
    let _act = crate::serial::activity_log();
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let (mut r, env) = cleanup_rig(vec![], &[("276", "AUTOTEST fixture", 9)]);
    let mut made = test_made::list(r.root.path());
    made.push(explored(&env, "cycle", "274", S1));
    made.push(explored(&env, "cycle", "275", S2));
    seed(r.root.path(), &made);

    for id in ["275", "276"] {
        assert_eq!(undo(&mut r, S1, &[id], None).await, Err(not_this_sessions(id)), "{id}");
    }
    // One id that is not the session's refuses all of them.
    assert_eq!(undo(&mut r, S1, &["274", "275"], None).await, Err(not_this_sessions("275")));
    assert_eq!(r.browsers.opened, 0);
    assert!(r.fetched().is_empty(), "nothing sent");
    assert_eq!(status_of(r.root.path(), &env, "cycle", "274"), "present");
    assert_eq!(
        not_this_sessions("275"),
        "275 is not one of the creates this explore session verified, so nothing was deleted"
    );
}

/// Review Focus 3: an undo asked for after the person switched environment
/// is refused with the environment the session ran in.
#[test]
fn undo_says_which_environment_the_session_ran_in() {
    let dir = tempfile::tempdir().unwrap();
    let mut staging = active(dir.path());
    staging.id = String::new();
    staging.name = "Staging".into();
    let db = staging.db_id.clone();
    let file = v2_lib::environments::save_env(dir.path(), staging, &[db]).unwrap();
    let staging = file.environments.iter().find(|e| e.name == "Staging").unwrap().id.clone();
    assert_ne!(staging, active(dir.path()).id);
    seed(dir.path(), &[explored(&staging, "cycle", "274", S1)]);

    let ids = vec!["274".to_string()];
    assert_eq!(undo_plan(dir.path(), ORG, PROJECT, S1, &ids, None).unwrap_err(), ran_elsewhere("Staging"));
    assert_eq!(ran_elsewhere("Staging"), "this session ran in Staging - switch to it, then undo");
    // An id the session never made anywhere is still just not its own.
    let other = vec!["999".to_string()];
    assert_eq!(undo_plan(dir.path(), ORG, PROJECT, S1, &other, None).unwrap_err(), not_this_sessions("999"));
    // Another session's create in that environment says nothing of it.
    assert_eq!(undo_plan(dir.path(), ORG, PROJECT, S2, &ids, None).unwrap_err(), not_this_sessions("274"));
}

#[test]
fn undo_needs_an_id_and_a_kind_when_one_id_has_two() {
    let dir = tempfile::tempdir().unwrap();
    let env = active(dir.path()).id;
    seed(
        dir.path(),
        &[
            explored(&env, "cycle", "9", S1),
            explored(&env, "suite", "9", S1),
            explored(&env, "cycle", "10", S1),
            TestMade { status: "deleted".into(), ..explored(&env, "goal", "10", S1) },
        ],
    );
    assert_eq!(undo_plan(dir.path(), ORG, PROJECT, S1, &[], None).unwrap_err(), NOTHING_NAMED);
    assert_eq!(NOTHING_NAMED, "name at least one id to undo");

    let nine = vec!["9".to_string()];
    assert_eq!(undo_plan(dir.path(), ORG, PROJECT, S1, &nine, None).unwrap_err(), more_than_one_kind("9"));
    assert_eq!(more_than_one_kind("9"), "9 is on this session's list as more than one kind - send kind as well");
    let plan = undo_plan(dir.path(), ORG, PROJECT, S1, &nine, Some("suite")).unwrap();
    assert_eq!(plan.len(), 1);
    assert_eq!((plan[0].0.kind.as_str(), plan[0].0.id.as_str()), ("suite", "9"));
    assert!(plan[0].1.is_none(), "no suite delete template");

    // A deleted entry is not on the list any more, so 10 is a cycle only.
    let ten = vec!["10".to_string(), "10".to_string()];
    let plan = undo_plan(dir.path(), ORG, PROJECT, S1, &ten, None).unwrap();
    assert_eq!(plan.len(), 1, "an id named twice is planned once");
}

#[tokio::test]
async fn undo_names_a_create_with_no_delete_template() {
    let _act = crate::serial::activity_log();
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let (mut r, env) = cleanup_rig(vec![], &[]);
    seed(r.root.path(), &[explored(&env, "suite", "31", S1)]);

    let report = undo(&mut r, S1, &["31"], None).await.unwrap();
    assert_eq!(report.results.len(), 1, "{report:?}");
    assert!(!report.results[0].ok);
    assert_eq!(report.results[0].outcome, no_delete_template("suite"));
    assert_eq!(report.total, 1);
    assert_eq!(status_of(r.root.path(), &env, "suite", "31"), "present");
    assert_eq!(r.browsers.opened, 0);
    assert!(r.fetched().is_empty());
}

/// Review Focus 1 of the fix round: `explore` is a fixture id as far as the
/// id rules go, so a fixture's drafts could carry the explore marker. A
/// session id that is not an explore session's shape plans nothing, so a
/// fixture run's `run-<ms>` can never match.
#[test]
fn undo_refuses_a_session_id_that_is_not_an_explore_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let env = active(dir.path()).id;
    // What a fixture saved as `explore` would have recorded.
    let made = explored(&env, "cycle", "274", "run-1761130000000");
    seed(dir.path(), &[made]);
    let ids = vec!["274".to_string()];
    assert_eq!(undo_plan(dir.path(), ORG, PROJECT, "run-1761130000000", &ids, None).unwrap_err(), NOT_A_SESSION);
    assert_eq!(NOT_A_SESSION, "that is not an explore session, so nothing was deleted");
    for bad in ["", "S1", "run-1", "20261022-101500", "20261022-101500-", "2026102-101500-admin", "20261022_101500-admin"] {
        assert!(!is_session_id(bad), "{bad:?}");
        assert_eq!(undo_plan(dir.path(), ORG, PROJECT, bad, &ids, None).unwrap_err(), NOT_A_SESSION, "{bad:?}");
    }
    for good in [S1, "20261022-101500-a.b_c-d", "20261022-101500-x"] {
        assert!(is_session_id(good), "{good:?}");
    }
    assert!(!is_session_id("20261022-101500-a b"), "a key holds no space");
    assert!(!is_session_id("20261022-101500-../x"), "nor a path separator");
}

/// A record that already holds another claim on the id (a fixture's, or
/// another session's) is not one this session can delete alone.
#[test]
fn undo_refuses_an_id_another_entry_also_claims() {
    let dir = tempfile::tempdir().unwrap();
    let env = active(dir.path()).id;
    seed(
        dir.path(),
        &[entry(&env, "cycle", "274", "AUTOTEST fixture", 9 * DAY, "present"), explored(&env, "cycle", "274", S1)],
    );
    let ids = vec!["274".to_string()];
    assert_eq!(undo_plan(dir.path(), ORG, PROJECT, S1, &ids, None).unwrap_err(), not_this_sessions("274"));
}

#[tokio::test]
async fn undo_with_a_wrong_kind_refuses() {
    let _act = crate::serial::activity_log();
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let (mut r, env) = cleanup_rig(vec![], &[]);
    seed(r.root.path(), &[explored(&env, "cycle", "274", S1)]);
    assert_eq!(undo(&mut r, S1, &["274"], Some("goal")).await, Err(not_this_sessions("274")));
    assert_eq!(r.browsers.opened, 0);
    assert_eq!(status_of(r.root.path(), &env, "cycle", "274"), "present");
}

/// A mixed undo: the untemplated one is named first (it is never sent), the
/// templated one is deleted, and the counts add up.
#[tokio::test]
async fn undo_of_a_mix_counts_both() {
    let _act = crate::serial::activity_log();
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let (mut r, env) = cleanup_rig(vec![answer(200, json!({ "success": true }))], &[]);
    seed(r.root.path(), &[explored(&env, "cycle", "274", S1), explored(&env, "suite", "31", S1)]);
    let ids: Vec<String> = vec!["274".into(), "31".into()];
    let mut heard = vec![];
    let report = undo_explore_session_within(
        &mut r.browsers,
        r.root.path(),
        ORG,
        PROJECT,
        S1,
        &ids,
        None,
        &quick(),
        RUN_LIMIT,
        &QUICK_PAUSES,
        &AtomicBool::new(false),
        |p| heard.push(p),
    )
    .await
    .unwrap();
    assert_eq!(report.total, 2);
    let got: Vec<(&str, bool)> = report.results.iter().map(|x| (x.id.as_str(), x.ok)).collect();
    assert_eq!(got, vec![("31", false), ("274", true)]);
    assert_eq!(heard.iter().map(|p| (p.done, p.total)).collect::<Vec<_>>(), vec![(1, 2), (2, 2)]);
    assert_eq!(status_of(r.root.path(), &env, "suite", "31"), "present");
    assert_eq!(status_of(r.root.path(), &env, "cycle", "274"), "deleted");
}

/// A Stop heard before the first delete leaves everything as it was.
#[tokio::test]
async fn undo_hears_a_stop() {
    let _act = crate::serial::activity_log();
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let (mut r, env) = cleanup_rig(vec![], &[]);
    seed(r.root.path(), &[explored(&env, "cycle", "274", S1)]);
    let ids: Vec<String> = vec!["274".into()];
    let report = undo_explore_session_within(
        &mut r.browsers,
        r.root.path(),
        ORG,
        PROJECT,
        S1,
        &ids,
        None,
        &quick(),
        RUN_LIMIT,
        &QUICK_PAUSES,
        &AtomicBool::new(true),
        |_| {},
    )
    .await
    .unwrap();
    assert!(report.stopped && report.results.is_empty(), "{report:?}");
    assert_eq!(r.browsers.opened, 0);
    assert_eq!(status_of(r.root.path(), &env, "cycle", "274"), "present");
}

/// The rust files under `src` (paths relative to it, `/`-separated) whose
/// text names the undo function in any form: a path, an alias, a bare
/// import, a wrapper that calls it. A call has to name it, so a file that
/// does not is no caller. `cleanup.rs` itself is left out.
fn files_naming_the_undo(src: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut stack = vec![src.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let name = p.strip_prefix(src).unwrap().to_string_lossy().replace('\\', "/");
                let text = std::fs::read_to_string(&p).unwrap();
                // A glob import of the module would reach it without the name.
                if name != "autorun/cleanup.rs" && (text.contains("undo_explore_session") || text.contains("cleanup::*"))
                {
                    found.push(name);
                }
            }
        }
    }
    found.sort();
    found
}

/// Review Focus 2 of the fix round: the scan reads every file, so an alias,
/// a bare import or a wrapper in another module is seen.
#[test]
fn the_undo_scan_sees_an_alias_a_bare_import_and_a_wrapper() {
    let dir = tempfile::tempdir().unwrap();
    let w = |name: &str, text: &str| {
        let p = dir.path().join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    w("ai_bridge.rs", "use crate::autorun::cleanup as c;\nfn r() { c::undo_explore_session_within(); }\n");
    w("mcp.rs", "use crate::autorun::cleanup::undo_explore_session;\nfn r() { undo_explore_session(); }\n");
    w("autorun/explore.rs", "pub fn undo_all() { super::cleanup::undo_explore_session(); }\n");
    w("autorun/glob.rs", "use super::cleanup::*;\n");
    w("autorun/cleanup.rs", "pub async fn undo_explore_session() {}\n");
    w("autorun/clean.rs", "fn nothing() {}\n");
    assert_eq!(
        files_naming_the_undo(dir.path()),
        vec!["ai_bridge.rs", "autorun/explore.rs", "autorun/glob.rs", "mcp.rs"]
    );
}

/// Review Focus 5, for Clean up: it starts from the app, by a person. The
/// one way the bridge reaches it is to undo an explore session's own
/// verified creates. No MCP tool reaches it, no bridge route or tool names
/// a cleanup command, and the commands are registered for the webview.
#[test]
fn the_bridge_reaches_clean_up_only_to_undo_an_explore_session() {
    let read = |p: &str| {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(p)).unwrap().replace("\r\n", "\n")
    };
    let bridge = crate::bridge_source::ai_bridge_source();
    let mcp = crate::mcp_source::mcp_source();
    for (name, text) in [("src/ai_bridge.rs", &bridge), ("src/mcp/", &mcp)] {
        for forbidden in [
            "cleanup::run_cleanup",
            "run_cleanup",
            "cleanup::{",
            "cleanup as",
            "auto_run_cleanup_preview",
            "auto_run_cleanup_run",
            "auto_run_cleanup_stop",
            "autorun-cleanup",
        ] {
            assert!(!text.contains(forbidden), "{name} reaches {forbidden}");
        }
    }

    // Every `cleanup::<name>` the bridge uses is one of these.
    let allowed = ["proof_subject", "proof_deleted", "undo_plan", "undo_explore_session"];
    for (i, _) in bridge.match_indices("cleanup::") {
        let name: String =
            bridge[i + "cleanup::".len()..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        assert!(allowed.contains(&name.as_str()), "src/ai_bridge.rs reaches cleanup::{name}");
    }
    assert!(!mcp.contains("cleanup::"), "src/mcp/ names the cleanup module");

    // The undo function is named in no file but cleanup.rs and one caller,
    // in any form (see `files_naming_the_undo`): the explore undo route, once,
    // as `cleanup::undo_explore_session(`, inside `fn explore_undo_in`.
    let callers: &[&str] = &["ai_bridge/explore.rs"];
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    assert_eq!(files_naming_the_undo(&src), callers, "the undo function is named outside its one allowed caller");

    // Counted on the word in any form: the plain name, the `_within` one and
    // the call must be the same one thing.
    let named = bridge.matches("undo_explore_session").count();
    let calls = bridge.matches("cleanup::undo_explore_session(").count();
    assert!(calls == 1 && named == calls, "undo_explore_session is named {named} times, called {calls}");
    if let Some(at) = bridge.find("cleanup::undo_explore_session(") {
        // The nearest item start above the call, not a `fn` in a comment.
        let before = &bridge[..at];
        let start = [
            "\nfn ",
            "\nasync fn ",
            "\npub fn ",
            "\npub async fn ",
            "\npub(crate) fn ",
            "\npub(crate) async fn ",
        ]
        .iter()
        .filter_map(|h| before.rfind(h).map(|i| (i, h.len())))
        .max()
        .map(|(i, len)| &before[i + len..])
        .unwrap_or("");
        let name: String = start.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        assert_eq!(name, "explore_undo_in", "undo_explore_session is called from fn {name}");
    }

    let lib = read("src/lib.rs");
    for command in ["auto_run_cleanup_preview", "auto_run_cleanup_run", "auto_run_cleanup_stop"] {
        assert!(lib.contains(&format!("api_templates::{command},")), "{command} is not registered");
    }
}

/// The route's function is the one place that reaches the explore undo, so
/// who reaches the route's function matters too: it is named in no file but
/// `ai_bridge.rs`, called once, from the function the route arm calls, and
/// that function is called from nowhere but the arm for the route's path.
#[test]
fn the_explore_undo_function_has_one_caller_and_one_route() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut naming = Vec::new();
    let mut stack = vec![src.clone()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs")
                && std::fs::read_to_string(&p).unwrap().contains("explore_undo_in")
            {
                naming.push(p.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    naming.sort();
    assert_eq!(
        naming,
        ["ai_bridge/explore.rs"],
        "the explore undo function is named outside the bridge"
    );

    let bridge = crate::bridge_source::ai_bridge_source();
    // The nearest item start above `at`.
    let enclosing = |at: usize| -> String {
        let before = &bridge[..at];
        let start = ["\nfn ", "\nasync fn ", "\npub fn ", "\npub async fn ", "\npub(crate) fn ", "\npub(crate) async fn "]
            .iter()
            .filter_map(|h| before.rfind(h).map(|i| (i, h.len())))
            .max()
            .map(|(i, len)| &before[i + len..])
            .unwrap_or("");
        start.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect()
    };

    let calls: Vec<usize> = bridge.match_indices("explore_undo_in(").map(|(i, _)| i).collect();
    assert_eq!(calls.len(), 1, "the explore undo function is called {} times", calls.len());
    assert_eq!(enclosing(calls[0]), "api_template_explore_undo");

    // That wrapper is defined once and called once: on the route's own arm.
    let uses: Vec<usize> = bridge.match_indices("api_template_explore_undo(").map(|(i, _)| i).collect();
    assert_eq!(uses.len(), 2, "api_template_explore_undo is named {} times", uses.len());
    let arm = bridge.find("(\"POST\", \"/api-template-explore-undo\") => api_template_explore_undo(").expect("the route arm");
    assert!(uses.iter().any(|u| *u > arm && *u < arm + 80), "the wrapper is not called from its route arm");
    assert_eq!(bridge.matches("\"/api-template-explore-undo\")").count(), 1, "another arm for the route");
}
