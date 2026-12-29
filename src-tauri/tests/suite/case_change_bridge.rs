//! "Case changed" as an assistant meets it: what a save keeps and says, and
//! what the script, failures and test case reads tell.

use crate::common::{route_without_rules as route, see_scripts};
use v2_lib::ado::AdoClient;
use v2_lib::ai_bridge::BridgeContext;
use v2_lib::autorun::case_change::{CaseNow, WrittenFor};
use v2_lib::autorun::store::{load_script, save_run, save_script, set_root};
use v2_lib::autorun::{CaseScript, LocalRun};
use v2_lib::commands::autorun::{case_changes_at, still_fits_at};
use v2_lib::steps_xml::{build_steps_xml, Step};
use wiremock::matchers::{method, path, query_param_is_missing};
use wiremock::{Mock, MockServer, ResponseTemplate};

const PREC: &str = "Custom.Prec";
const HEADING: &str = "## Test cases changed since their scripts were written";
const CHANGED: &str = "case 7: the test case changed after this script was written";

fn ctx() -> BridgeContext {
    BridgeContext { org: "acme".into(), project: "Web".into(), preconditions_ref: Some(PREC.into()), ..BridgeContext::default() }
}

/// Five steps, those numbered in `reworded` with another action; steps 2
/// and 5 expect a toast.
fn steps(reworded: &[usize]) -> Vec<Step> {
    (1..=5)
        .map(|n| Step {
            action: if reworded.contains(&n) { format!("Step {n} again") } else { format!("Step {n}") },
            expected: if n == 2 || n == 5 { "A toast says Saved".into() } else { String::new() },
            ..Default::default()
        })
        .collect()
}

fn case_now(reworded: &[usize], prec: &str) -> CaseNow {
    CaseNow { id: 7, steps: steps(reworded), preconditions: Some(prec.into()) }
}

fn answer(reworded: &[usize], prec: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(serde_json::json!({ "value": [ { "id": 7, "fields": {
        "System.Title": "Save a rating",
        "Microsoft.VSTS.TCM.Steps": build_steps_xml(&steps(reworded)),
        PREC: format!("<div>{prec}</div>"),
    } } ] }))
}

/// Azure DevOps holding case 7 as `now` today and as first written in any
/// historical read.
async fn serve(server: &MockServer, reworded: &[usize], prec: &str) {
    server.reset().await;
    Mock::given(method("GET"))
        .and(path("/acme/_apis/wit/workitems"))
        .and(query_param_is_missing("asOf"))
        .respond_with(answer(reworded, prec))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/acme/_apis/wit/workitems"))
        .respond_with(answer(&[], "Signed out"))
        .mount(server)
        .await;
}

async fn ado() -> (MockServer, AdoClient) {
    let server = MockServer::start().await;
    serve(&server, &[], "Signed out").await;
    let client = AdoClient::with_base_urls("tok".into(), server.uri(), server.uri());
    (server, client)
}

/// The script's steps; a step named in `moved` clicks somewhere else.
fn script(moved: &[usize]) -> serde_json::Value {
    let steps: Vec<serde_json::Value> = (1..=5)
        .map(|n| {
            let target = if moved.contains(&n) { format!(".b{n}") } else { format!("#b{n}") };
            let mut actions = vec![serde_json::json!({ "kind": "click", "selector": target })];
            if n == 1 {
                actions = vec![serde_json::json!({ "kind": "navigate", "url": "https://app.example/ratings" })];
                if moved.contains(&n) {
                    actions.push(serde_json::json!({ "kind": "click", "selector": ".b1" }));
                }
            }
            if n == 2 || n == 5 {
                actions.push(serde_json::json!({ "kind": "expect_contains_text", "selector": "#toast", "value": "Saved" }));
            }
            serde_json::json!({ "step_number": n, "actions": actions })
        })
        .collect();
    serde_json::json!({ "case_id": 7, "title": "Save a rating", "steps": steps })
}

fn new_body() -> serde_json::Value {
    serde_json::json!({ "scripts": [script(&[])] })
}

fn repair(moved: &[usize]) -> serde_json::Value {
    serde_json::json!({
        "scripts": [script(moved)],
        "edits": [{ "case_id": 7, "steps": moved, "why": "the buttons have classes now" }]
    })
}

async fn save(root: &std::path::Path, client: &AdoClient, body: &serde_json::Value) -> String {
    let body = body.to_string();
    let c = ctx();
    see_scripts(root, &c.org, &c.project, &body);
    let (status, out) = route(&c, Some(client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    out
}

fn stored(root: &std::path::Path) -> CaseScript {
    load_script(root, 7).unwrap().unwrap()
}

fn kept(root: &std::path::Path) -> WrittenFor {
    stored(root).written_for.unwrap()
}

/// `written`'s hashes are those of the case as it read with `reworded`.
fn is_for(written: &WrittenFor, reworded: &[usize], prec: &str) -> bool {
    let wanted = WrittenFor::of(&case_now(reworded, prec), written.as_of.clone());
    *written == wanted
}

/// A saved script for case 7, then the case edited in Azure DevOps.
async fn written_then_edited(root: &std::path::Path, reworded: &[usize], prec: &str) -> (MockServer, AdoClient) {
    set_root(root.to_path_buf());
    let (server, client) = ado().await;
    save(root, &client, &new_body()).await;
    serve(&server, reworded, prec).await;
    (server, client)
}

#[tokio::test]
async fn a_new_script_is_stored_with_its_case_text() {
    let dir = tempfile::tempdir().unwrap();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = ado().await;
    let out = save(dir.path(), &client, &new_body()).await;
    assert!(!out.contains("still to update"), "{out}");
    assert!(is_for(&kept(dir.path()), &[], "Signed out"));
}

#[tokio::test]
async fn text_sent_in_a_save_is_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = ado().await;
    for sent in [serde_json::json!("nonsense"), serde_json::to_value(WrittenFor::unread("2001-01-01T00:00:00Z".into())).unwrap()] {
        let mut body = new_body();
        // The live app is recorded from the clean body: the other may not parse.
        see_scripts(dir.path(), "acme", "Web", &body.to_string());
        body["scripts"][0]["written_for"] = sent;
        let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body.to_string(), "1.0.0").await;
        assert_eq!(status, 200, "{out}");
        assert!(is_for(&kept(dir.path()), &[], "Signed out"));
    }
}

#[tokio::test]
async fn a_repair_that_leaves_changed_steps_names_them() {
    let dir = tempfile::tempdir().unwrap();
    let _root = crate::serial::autorun();
    let (_server, client) = written_then_edited(dir.path(), &[2, 5], "Signed out").await;
    let before = kept(dir.path());
    let out = save(dir.path(), &client, &repair(&[3])).await;
    let line = format!("{CHANGED}; still to update: step 2, step 5");
    assert!(out.lines().any(|l| l == line), "{out}");
    assert_eq!(kept(dir.path()), before, "the old wording is still read as of the first save");
    // A resave that changes nothing says so again and keeps the record.
    let out = save(dir.path(), &client, &serde_json::json!({ "scripts": [script(&[3])] })).await;
    assert!(out.lines().any(|l| l == line), "{out}");
    assert_eq!(kept(dir.path()), before);
}

#[tokio::test]
async fn a_repair_of_every_changed_step_says_nothing_left() {
    let dir = tempfile::tempdir().unwrap();
    let _root = crate::serial::autorun();
    let (_server, client) = written_then_edited(dir.path(), &[2, 5], "Signed out").await;
    let out = save(dir.path(), &client, &repair(&[2, 5])).await;
    assert!(!out.contains("still to update"), "{out}");
    assert!(is_for(&kept(dir.path()), &[2, 5], "Signed out"));
}

#[tokio::test]
async fn changed_prerequisites_are_named_after_the_steps_or_alone() {
    let dir = tempfile::tempdir().unwrap();
    let _root = crate::serial::autorun();
    let (_server, client) = written_then_edited(dir.path(), &[2], "Signed in").await;
    let out = save(dir.path(), &client, &repair(&[3])).await;
    assert!(out.lines().any(|l| l == format!("{CHANGED}; still to update: step 2, the prerequisites")), "{out}");
    let mut second = repair(&[2, 3]);
    second["edits"][0]["steps"] = serde_json::json!([2]);
    let out = save(dir.path(), &client, &second).await;
    assert!(out.lines().any(|l| l == format!("{CHANGED}; still to update: the prerequisites")), "{out}");
}

#[tokio::test]
async fn a_dry_run_stores_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let _root = crate::serial::autorun();
    let (_server, client) = written_then_edited(dir.path(), &[2], "Signed out").await;
    let file = dir.path().join("scripts").join("case-7.json");
    let before = std::fs::read(&file).unwrap();
    let mut body = repair(&[3]);
    body["dry_run"] = serde_json::json!(true);
    let out = save(dir.path(), &client, &body).await;
    assert!(out.lines().any(|l| l == format!("{CHANGED}; still to update: step 2")), "{out}");
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

const OLD_SAVE: &str = "2026-01-02T03:04:05Z";

/// The saved script as one from before the hashes: only when it was written.
fn make_older(root: &std::path::Path) {
    let older = CaseScript { written_for: None, saved_at: Some(OLD_SAVE.into()), ..stored(root) };
    save_script(root, &older).unwrap();
}

async fn as_of_reads(server: &MockServer) -> usize {
    server.received_requests().await.unwrap().iter().filter(|r| r.url.query().unwrap_or("").contains("asOf=")).count()
}

#[tokio::test]
async fn a_repair_of_an_older_script_is_judged_against_the_case_it_was_written_for() {
    let dir = tempfile::tempdir().unwrap();
    let _root = crate::serial::autorun();
    let (server, client) = written_then_edited(dir.path(), &[2, 5], "Signed out").await;
    make_older(dir.path());
    let line = format!("{CHANGED}; still to update: step 5");
    let mut dry = repair(&[2]);
    dry["dry_run"] = serde_json::json!(true);
    let out = save(dir.path(), &client, &dry).await;
    assert!(out.lines().any(|l| l == line), "{out}");
    assert_eq!(stored(dir.path()).written_for, None, "a dry run stores nothing");

    serve(&server, &[2, 5], "Signed out").await;
    let out = save(dir.path(), &client, &repair(&[2])).await;
    assert!(out.lines().any(|l| l == line), "{out}");
    assert_eq!(as_of_reads(&server).await, 1);
    let written = kept(dir.path());
    assert_eq!(written.as_of, OLD_SAVE);
    let now = case_now(&[2, 5], "Signed out");
    let found = case_changes_at(None, dir.path(), "acme", "Web", &[now], Some(PREC)).await.changes;
    assert_eq!(found[0].steps.iter().map(|s| s.step).collect::<Vec<_>>(), [5]);
}

#[tokio::test]
async fn an_older_script_stays_unread_when_its_old_case_cannot_be_read() {
    let dir = tempfile::tempdir().unwrap();
    let _root = crate::serial::autorun();
    let (server, client) = written_then_edited(dir.path(), &[2], "Signed out").await;
    make_older(dir.path());
    server.reset().await;
    Mock::given(method("GET"))
        .and(query_param_is_missing("asOf"))
        .respond_with(answer(&[2], "Signed out"))
        .mount(&server)
        .await;
    Mock::given(method("GET")).respond_with(ResponseTemplate::new(403)).mount(&server).await;
    let out = save(dir.path(), &client, &repair(&[3])).await;
    assert!(!out.contains("changed after this script"), "{out}");
    assert_eq!(kept(dir.path()), WrittenFor::unread(OLD_SAVE.into()));
    // And the reads claim nothing for it.
    let (status, out) = route(&ctx(), Some(&client), "GET", "/autorun-script?case_id=7", "", "1.0.0").await;
    assert_eq!(status, 200);
    assert!(!out.contains("case_changed") && !out.contains("written_for"), "{out}");
}

#[tokio::test]
async fn reading_a_script_leaves_the_text_out_and_adds_case_changed() {
    let dir = tempfile::tempdir().unwrap();
    let _root = crate::serial::autorun();
    let (server, client) = written_then_edited(dir.path(), &[2], "Signed out").await;
    let read = || async {
        let (status, out) = route(&ctx(), Some(&client), "GET", "/autorun-script?case_id=7", "", "1.0.0").await;
        assert_eq!(status, 200, "{out}");
        assert!(!out.contains("written_for"), "{out}");
        serde_json::from_str::<serde_json::Value>(&out).unwrap()
    };
    let changed = read().await;
    assert_eq!(changed["case_id"], 7);
    assert_eq!(changed["steps"].as_array().unwrap().len(), 5);
    assert_eq!(
        changed["case_changed"],
        serde_json::json!(["step 2 changed: was action \"Step 2\" / now action \"Step 2 again\""])
    );
    serve(&server, &[], "Signed out").await;
    assert_eq!(read().await.get("case_changed"), None);
    // Another organization's case 7 is not this one.
    serve(&server, &[2], "Signed out").await;
    save_script(dir.path(), &CaseScript { organization: Some("other".into()), ..stored(dir.path()) }).unwrap();
    assert_eq!(read().await.get("case_changed"), None);
}

#[tokio::test]
async fn a_script_sent_back_with_case_changed_is_saved_without_it() {
    let dir = tempfile::tempdir().unwrap();
    let _root = crate::serial::autorun();
    let (_server, client) = written_then_edited(dir.path(), &[2], "Signed out").await;
    let (status, out) = route(&ctx(), Some(&client), "GET", "/autorun-script?case_id=7", "", "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let read: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert!(read.get("case_changed").is_some(), "{out}");
    let before = kept(dir.path());
    let out = save(dir.path(), &client, &serde_json::json!({ "scripts": [read] })).await;
    assert!(out.starts_with("saved 1 script(s): case 7 (unchanged)"), "{out}");
    let file = std::fs::read_to_string(dir.path().join("scripts").join("case-7.json")).unwrap();
    assert!(!file.contains("case_changed"), "{file}");
    assert_eq!(kept(dir.path()), before);
}

/// Azure DevOps answering today's case with `reworded`, after the person has
/// pressed Script still fits on the script: a press that lands mid-save.
async fn press_still_fits_during_the_next_read(server: &MockServer, root: &std::path::Path, reworded: &'static [usize]) {
    server.reset().await;
    let root = root.to_path_buf();
    Mock::given(method("GET"))
        .respond_with(move |_: &wiremock::Request| {
            still_fits_at(&root, &case_now(reworded, "Signed out")).unwrap();
            answer(reworded, "Signed out")
        })
        .mount(server)
        .await;
}

#[tokio::test]
async fn a_script_still_fits_pressed_during_a_save_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let _root = crate::serial::autorun();
    let (server, client) = written_then_edited(dir.path(), &[2], "Signed out").await;
    press_still_fits_during_the_next_read(&server, dir.path(), &[2]).await;
    save(dir.path(), &client, &new_body()).await;
    assert!(is_for(&kept(dir.path()), &[2], "Signed out"), "an unchanged re-send put the old record back");
}

#[tokio::test]
async fn a_repair_is_refused_when_the_record_moved_while_it_was_checked() {
    let dir = tempfile::tempdir().unwrap();
    let _root = crate::serial::autorun();
    let (server, client) = written_then_edited(dir.path(), &[2], "Signed out").await;
    press_still_fits_during_the_next_read(&server, dir.path(), &[2]).await;
    let body = repair(&[3]).to_string();
    see_scripts(dir.path(), "acme", "Web", &body);
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 409, "{out}");
    assert!(out.starts_with("case 7 changed while this save was checked"), "{out}");
    assert_eq!(stored(dir.path()).repairs, 0, "nothing was written");
    assert!(is_for(&kept(dir.path()), &[2], "Signed out"));
}

fn failed_run() -> LocalRun {
    serde_json::from_value(serde_json::json!({
        "id": "run-1700000000000",
        "pbi_id": 42,
        "started_at": "1700000000000",
        "cases": [{
            "case_id": 7,
            "title": "Save a rating",
            "verdict": "Failed",
            "note": "",
            "steps": [{ "step_number": 2, "outcomes": [{ "ok": false, "detail": "nothing on the page answers to #toast" }] }]
        }]
    }))
    .unwrap()
}

#[tokio::test]
async fn failures_list_the_changed_steps_of_a_failed_case() {
    let dir = tempfile::tempdir().unwrap();
    let _root = crate::serial::autorun();
    let (server, client) = written_then_edited(dir.path(), &[2], "Signed out").await;
    save_run(dir.path(), &failed_run()).unwrap();
    let read = || async {
        let (status, out) = route(&ctx(), Some(&client), "GET", "/autorun-failures?case_id=7", "", "1.0.0").await;
        assert_eq!(status, 200, "{out}");
        out
    };
    let out = read().await;
    let section = format!("{HEADING}\ncase 7:\n  step 2 changed: was action \"Step 2\" / now action \"Step 2 again\"");
    assert!(out.contains(&section), "{out}");
    serve(&server, &[], "Signed out").await;
    assert!(!read().await.contains(HEADING));
}

#[tokio::test]
async fn get_test_cases_marks_a_changed_scripted_case() {
    let dir = tempfile::tempdir().unwrap();
    let _root = crate::serial::autorun();
    let (server, client) = written_then_edited(dir.path(), &[2], "Signed in").await;
    let read = |target: &'static str| {
        let client = &client;
        async move {
            let (status, out) = route(&ctx(), Some(client), "GET", target, "", "1.0.0").await;
            assert_eq!(status, 200, "{out}");
            assert!(!out.contains("written_for"), "{out}");
            serde_json::from_str::<serde_json::Value>(&out).unwrap()["test_cases"][0].clone()
        }
    };
    let record = read("/test-cases?ids=7").await;
    assert_eq!(record["script_case_changed"], serde_json::json!(["step 2 changed", "prerequisites changed"]));
    assert_eq!(read("/test-cases?ids=7&titles_only=true").await.get("script_case_changed"), None);
    serve(&server, &[], "Signed out").await;
    assert_eq!(read("/test-cases?ids=7").await.get("script_case_changed"), None);
}

#[tokio::test]
async fn signed_out_reads_answer_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let _root = crate::serial::autorun();
    let (_server, _client) = written_then_edited(dir.path(), &[2], "Signed out").await;
    save_run(dir.path(), &failed_run()).unwrap();
    let (status, out) = route(&ctx(), None, "GET", "/autorun-script?case_id=7", "", "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let mut plain = stored(dir.path());
    plain.written_for = None;
    assert_eq!(out, serde_json::to_string_pretty(&plain).unwrap());
    let (status, out) = route(&ctx(), None, "GET", "/autorun-failures?case_id=7", "", "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(!out.contains(HEADING), "{out}");
}
