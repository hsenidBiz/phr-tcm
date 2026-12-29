//! The bridge routes an AI assistant reaches through the MCP proxy: read
//! the action-script format, look at the page in the browser the person
//! opened, try a locator or a single action, read a run's failures,
//! record a quirk - and save scripts back under the expected-result
//! floor and the declared-edit gate.
//!
//! Only one of these routes reaches Azure DevOps, and only to read: the
//! save route looks the test cases up so the floor has something to
//! check the script against. Driving the browser never does.

use v2_lib::ado::AdoClient;
use crate::common::route_without_rules as route;
use v2_lib::ai_bridge::{describe_try, module_guard_for, module_of_route, BridgeContext};
use v2_lib::modules::Module;
use v2_lib::autorun::guide::autorun_guide;
use v2_lib::autorun::quirks::load_quirks;
use v2_lib::autorun::store::{load_script, save_run, save_scripts_atomically, set_root};
use v2_lib::autorun::{CaseRecord, CaseScript, LocalRun, StepRecord};
use v2_lib::browser::actions::{Action, ActionOutcome};
use v2_lib::steps_xml::{build_steps_xml, Step};
use wiremock::matchers::{method as wm_method, path as wm_path};
use wiremock::{Mock, MockServer, ResponseTemplate};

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
        let dir = std::env::temp_dir().join(format!("tcm-autorun-bridge-{nanos}-{n}"));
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

/// A real organization and project: the save route looks its cases up
/// under `ctx.org`, and a quirk is filed under the pair.
fn ctx() -> BridgeContext {
    BridgeContext { org: "acme".into(), project: "Web".into(), ..BridgeContext::default() }
}

/// Backlog 42: every bridge call leaves one log line with its route and how
/// long it took, and never its query or its body.
#[tokio::test]
async fn every_bridge_call_logs_its_route_and_its_time_but_no_arguments() {
    let _log = crate::serial::log_tail();
    let (status, _) =
        v2_lib::ai_bridge::route(&ctx(), None, "GET", "/ping?token=SECRETQUERY99", "{\"x\":\"SECRETBODY99\"}", "1.0.0").await;
    assert_eq!(status, 200);
    let lines: Vec<String> =
        v2_lib::applog::recent(500).into_iter().map(|l| l.message).filter(|m| m.starts_with("Bridge call: GET /ping ")).collect();
    let line = lines.last().expect("the call left no line");
    assert!(line.starts_with("Bridge call: GET /ping answered 200 in ") && line.ends_with(" ms"), "{line}");
    assert!(!line.contains("SECRET"), "{line}");
}

// The store root is process-wide state, and cargo runs tests in parallel -
// every test that sets it holds `crate::serial::autorun()` so one test's
// root cannot swap out from under another mid-save. The same lock covers
// the run and recording claims other modules take, which the page routes
// answer from.

/// A signed-in client standing in for Azure DevOps. Each entry is a case
/// id, its title, and one expected result per step - all the floor reads.
/// The work-items-by-ids call is the ONLY request the save route makes.
async fn client_with_cases(cases: &[(i32, &str, &[&str])]) -> (MockServer, AdoClient) {
    let server = MockServer::start().await;
    let value: Vec<serde_json::Value> = cases
        .iter()
        .map(|(id, title, expected)| {
            let steps: Vec<Step> = expected
                .iter()
                .enumerate()
                .map(|(i, e)| Step { action: format!("Step {}", i + 1), expected: (*e).to_string(), shared: None, attachments: vec![] })
                .collect();
            serde_json::json!({
                "id": id,
                "fields": {
                    "System.Title": title,
                    "Microsoft.VSTS.TCM.Steps": build_steps_xml(&steps),
                }
            })
        })
        .collect();
    Mock::given(wm_method("GET"))
        .and(wm_path("/acme/_apis/wit/workitems"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({ "value": value })),
        )
        .mount(&server)
        .await;
    let client = AdoClient::with_base_urls("tok".into(), server.uri(), server.uri());
    (server, client)
}

/// Case 7 as every save test below writes it: a navigation step with
/// nothing to assert, then a step that clicks Save and checks the toast.
fn case_7(selector: &str, value: &str) -> serde_json::Value {
    serde_json::json!([{
        "case_id": 7,
        "title": "Save a rating",
        "steps": [
            { "step_number": 1, "actions": [{ "kind": "navigate", "url": "https://app.example/ratings" }] },
            { "step_number": 2, "actions": [
                { "kind": "click", "selector": "#save" },
                { "kind": "expect_contains_text", "selector": selector, "value": value }
            ]}
        ]
    }])
}

/// Through the assistant's save, a repair may add a precondition to a
/// saved script - validated like any save, and counted as a repair - but
/// never drop or change one it has without declaring it (#28, below).
#[tokio::test]
async fn an_assistant_repair_may_add_preconditions_but_never_drop_or_change_one() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let flow: v2_lib::api_templates::flow::Flow =
        serde_json::from_value(crate::common::cycle_flow_json()).unwrap();
    v2_lib::api_templates::flow_store::save(dir.path(), "acme", "Web", &flow).unwrap();
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let send = |pre: serde_json::Value| {
        let mut body = case_7("#toast", "Saved");
        body[0]["preconditions"] = pre;
        body.to_string()
    };
    let publish = serde_json::json!({ "flow": "pms-performance-cycle", "stage": "publish", "value": 274 });
    let rules = serde_json::json!({ "flow": "pms-performance-cycle", "stage": "rules", "value": 274 });

    see_scripts(dir.path(), &send(serde_json::json!([])));
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &send(serde_json::json!([])), "1.0.0").await;
    assert_eq!(status, 200, "{out}");

    // Added to a saved script: a repair, and validated.
    let bad = serde_json::json!([{ "flow": "pms-performance-cycle", "stage": "published", "value": 274 }]);
    see_scripts(dir.path(), &send(bad.clone()));
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &send(bad), "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert_eq!(out, "case 7: precondition 1: flow Performance cycle wizard has no stage published");
    see_scripts(dir.path(), &send(serde_json::json!([publish])));
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &send(serde_json::json!([publish])), "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out.lines().next().unwrap(), "saved 1 script(s): case 7 (repaired)");

    // Sent back as it is, with one more beside it: another repair.
    let (status, out) = route(
        &ctx(),
        Some(&client),
        "POST",
        "/autorun-script",
        &send(serde_json::json!([publish, rules])),
        "1.0.0",
    )
    .await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out.lines().next().unwrap(), "saved 1 script(s): case 7 (repaired)");

    // Dropped, or changed, undeclared: refused, and the saved script keeps
    // both.
    let kept = format!(
        "case 7 already has a script, so this save is a repair, and \"edits\" is missing. {}",
        v2_lib::autorun::edits::PRECONDITIONS_KEPT
    );
    let kept = kept.as_str();
    see_scripts(dir.path(), &send(serde_json::json!([rules])));
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &send(serde_json::json!([rules])), "1.0.0").await;
    assert_eq!((status, out.as_str()), (400, kept));
    let mut moved = publish.clone();
    moved["value"] = serde_json::json!(275);
    let (status, out) = route(
        &ctx(),
        Some(&client),
        "POST",
        "/autorun-script",
        &send(serde_json::json!([moved, rules])),
        "1.0.0",
    )
    .await;
    assert_eq!((status, out.as_str()), (400, kept));
    let saved = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!(saved.preconditions.len(), 2);
    assert_eq!(saved.repairs, 2);
}

/// Case 7 saved with two preconditions on the cycle flow (`publish` and
/// `rules` for cycle 274), its flow saved and its locators seen.
async fn case_7_with_preconditions(dir: &TempDir) -> (MockServer, AdoClient) {
    set_root(dir.path().to_path_buf());
    let flow: v2_lib::api_templates::flow::Flow =
        serde_json::from_value(crate::common::cycle_flow_json()).unwrap();
    v2_lib::api_templates::flow_store::save(dir.path(), "acme", "Web", &flow).unwrap();
    let (server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let mut body = case_7("#toast", "Saved");
    body[0]["preconditions"] = serde_json::json!([cycle_pre("publish"), cycle_pre("rules")]);
    let body = body.to_string();
    see_scripts(dir.path(), &body);
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    (server, client)
}

/// One precondition of the cycle flow, for cycle 274.
fn cycle_pre(stage: &str) -> serde_json::Value {
    serde_json::json!({ "flow": "pms-performance-cycle", "stage": stage, "value": 274 })
}

/// A save of case 7 as it is saved (`patch_steps: []` keeps every step),
/// declaring only `precondition`.
fn precondition_repair(precondition: serde_json::Value) -> String {
    serde_json::json!({
        "scripts": [{ "case_id": 7, "patch_steps": [] }],
        "edits": [{ "case_id": 7, "precondition": precondition }]
    })
    .to_string()
}

/// #28: a repair changes one precondition with a declared, reasoned edit.
/// Sent as saved, the edit is applied; sent already changed, it is checked.
/// Either way it is validated like any save, counted as a repair, named
/// in the answer, and kept on the script where the editor shows it.
#[tokio::test]
async fn a_repair_may_remove_change_or_add_one_precondition_with_a_reason() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    let (_server, client) = case_7_with_preconditions(&dir).await;
    let save = |body: String| {
        let client = &client;
        async move { route(&ctx(), Some(client), "POST", "/autorun-script", &body, "1.0.0").await }
    };

    // Removed, the script sent as saved.
    let removed = "precondition removed: Publish for 274 (Performance cycle wizard) - step 1 publishes the cycle itself now";
    let (status, out) = save(precondition_repair(serde_json::json!({
        "op": "remove", "flow": "pms-performance-cycle", "stage": "publish",
        "reason": "step 1 publishes the cycle itself now"
    })))
    .await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out, format!("saved 1 script(s): case 7 (repaired)\ncase 7: {removed}"));
    let saved = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!(serde_json::to_value(&saved.preconditions).unwrap(), serde_json::json!([cycle_pre("rules")]));
    assert_eq!(saved.repairs, 1, "a precondition edit is counted as a repair");
    assert_eq!(saved.last_repair.as_deref(), Some(removed));
    assert_eq!(
        serde_json::to_value(&saved.precondition_repairs).unwrap(),
        serde_json::json!([{ "op": "remove", "before": cycle_pre("publish"), "reason": "step 1 publishes the cycle itself now" }])
    );

    // Changed beside a step edit, the whole script sent already changed.
    let mut whole = case_7(".toast", "Saved");
    whole[0]["preconditions"] = serde_json::json!([cycle_pre("participants")]);
    let body = serde_json::json!({
        "scripts": whole,
        "edits": [{
            "case_id": 7, "steps": [2], "why": "the toast has no id, only a class",
            "precondition": {
                "op": "change", "flow": "pms-performance-cycle", "stage": "rules",
                "to": cycle_pre("participants"), "reason": "the case needs a participant, not just the rules"
            }
        }]
    })
    .to_string();
    see_scripts(dir.path(), &body);
    let (status, out) = save(body).await;
    assert_eq!(status, 200, "{out}");
    let changed = "precondition changed: Evaluation rules for 274 (Performance cycle wizard) to Participants for 274 (Performance cycle wizard) - the case needs a participant, not just the rules";
    assert_eq!(out, format!("saved 1 script(s): case 7 (repaired)\ncase 7: {changed}
case 7: check values: 1 from the case, 0 assumed, 0 invented, 0 exempt"));
    let saved = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!(serde_json::to_value(&saved.preconditions).unwrap(), serde_json::json!([cycle_pre("participants")]));
    assert_eq!(saved.repairs, 2);
    assert_eq!(saved.last_repair, Some(format!("the toast has no id, only a class; {changed}")));
    assert_eq!(saved.precondition_repairs.len(), 2, "every precondition repair since a person saved is kept");

    // Added: refused with the save's own message when the project has no
    // such stage, saved when it has.
    let (status, out) = save(precondition_repair(serde_json::json!({
        "op": "add", "to": cycle_pre("published"), "reason": "the case opens a published cycle"
    })))
    .await;
    assert_eq!((status, out.as_str()), (400, "case 7: precondition 2: flow Performance cycle wizard has no stage published"));
    let (status, out) = save(precondition_repair(serde_json::json!({
        "op": "add", "to": cycle_pre("publish"), "reason": "the case opens a published cycle"
    })))
    .await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(
        out,
        "saved 1 script(s): case 7 (repaired)\ncase 7: precondition added: Publish for 274 (Performance cycle wizard) - the case opens a published cycle"
    );
    let saved = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!(saved.preconditions.len(), 2);
    assert_eq!(saved.repairs, 3);
    assert_eq!(saved.precondition_repairs.len(), 3);

    // A person's save from the editor starts afresh: the count and the
    // precondition repairs both go, whatever the editor sent.
    v2_lib::commands::autorun::save_script_from_editor(dir.path(), "acme", "Web", saved).unwrap();
    let after = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!((after.repairs, after.last_repair, after.precondition_repairs.len()), (0, None, 0));
}

/// #28's refusals through the save: a removal with no reason, two
/// precondition edits for one case, and an undeclared removal beside a
/// declared step edit. Nothing is written.
#[tokio::test]
async fn a_precondition_edit_is_refused_without_a_reason_twice_or_undeclared() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    let (_server, client) = case_7_with_preconditions(&dir).await;
    let save = |body: String| {
        let client = &client;
        async move { route(&ctx(), Some(client), "POST", "/autorun-script", &body, "1.0.0").await }
    };

    let (status, out) = save(precondition_repair(serde_json::json!({
        "op": "remove", "flow": "pms-performance-cycle", "stage": "publish"
    })))
    .await;
    assert_eq!(
        (status, out),
        (400, format!("case 7: {}", v2_lib::autorun::edits::PRECONDITION_NEEDS_REASON))
    );

    let (status, out) = save(precondition_repair(serde_json::json!([
        { "op": "remove", "flow": "pms-performance-cycle", "stage": "publish", "reason": "the steps publish it" },
        { "op": "remove", "flow": "pms-performance-cycle", "stage": "rules", "reason": "the steps set the rules" }
    ])))
    .await;
    assert_eq!((status, out), (400, format!("case 7: {}", v2_lib::autorun::edits::ONE_PRECONDITION_EDIT)));

    let mut whole = case_7(".toast", "Saved");
    whole[0]["preconditions"] = serde_json::json!([cycle_pre("rules")]);
    let body = serde_json::json!({ "scripts": whole, "edits": [edit_step_2("the toast has no id, only a class")] }).to_string();
    see_scripts(dir.path(), &body);
    let (status, out) = save(body).await;
    assert_eq!((status, out.as_str()), (400, v2_lib::autorun::edits::PRECONDITIONS_KEPT));

    let saved = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!(saved.preconditions.len(), 2, "nothing was written");
    assert_eq!(saved.repairs, 0);
}

/// A dry run checks a precondition edit as the save would and says what it
/// would do, writing nothing.
#[tokio::test]
async fn a_dry_run_checks_a_precondition_edit_and_writes_nothing() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    let (_server, client) = case_7_with_preconditions(&dir).await;
    let dry = |precondition: serde_json::Value| {
        serde_json::json!({
            "scripts": [{ "case_id": 7, "patch_steps": [] }],
            "edits": [{ "case_id": 7, "precondition": precondition }],
            "dry_run": true
        })
        .to_string()
    };
    let (status, out) = route(
        &ctx(),
        Some(&client),
        "POST",
        "/autorun-script",
        &dry(serde_json::json!({ "op": "remove", "flow": "pms-performance-cycle", "stage": "publish", "reason": "the steps publish it" })),
        "1.0.0",
    )
    .await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(
        out,
        format!(
            "{} It would save 1 script(s): case 7 (repaired)\ncase 7: precondition removed: Publish for 274 (Performance cycle wizard) - the steps publish it",
            v2_lib::ai_bridge::DRY_RUN_NOTHING_SAVED
        )
    );
    let (status, out) = route(
        &ctx(),
        Some(&client),
        "POST",
        "/autorun-script",
        &dry(serde_json::json!({ "op": "add", "to": cycle_pre("published"), "reason": "the case opens a published cycle" })),
        "1.0.0",
    )
    .await;
    assert_eq!((status, out.as_str()), (400, "case 7: precondition 3: flow Performance cycle wizard has no stage published"));
    let saved = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!((saved.preconditions.len(), saved.repairs), (2, 0), "a dry run writes nothing");
    assert!(saved.precondition_repairs.is_empty());
}

/// A `precondition` that is not one object - an empty list, a word - is
/// refused in a sentence, and nothing is written.
#[tokio::test]
async fn a_precondition_edit_that_is_not_one_object_is_refused() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    let (_server, client) = case_7_with_preconditions(&dir).await;
    for precondition in [serde_json::json!([]), serde_json::json!("remove publish"), serde_json::json!(1)] {
        let (status, out) =
            route(&ctx(), Some(&client), "POST", "/autorun-script", &precondition_repair(precondition.clone()), "1.0.0").await;
        assert_eq!(
            (status, out),
            (400, format!("case 7: {}", v2_lib::autorun::edits::PRECONDITION_ONE_OBJECT)),
            "{precondition}"
        );
    }
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().preconditions.len(), 2);
}

/// A script sent with the declared change already made, its preconditions
/// in another order, is that change. And `precondition_repairs` is never
/// the sender's: whatever the body carries - a forged record, or none - the
/// save keeps the server's own.
#[tokio::test]
async fn a_reordered_change_is_accepted_and_the_record_is_the_servers() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    let (_server, client) = case_7_with_preconditions(&dir).await;
    let mut whole = case_7("#toast", "Saved");
    // Saved: [publish, rules]. Rules changed to participants, sent first.
    whole[0]["preconditions"] = serde_json::json!([cycle_pre("participants"), cycle_pre("publish")]);
    whole[0]["precondition_repairs"] =
        serde_json::json!([{ "op": "add", "after": cycle_pre("setup"), "reason": "forged" }]);
    let body = serde_json::json!({
        "scripts": whole,
        "edits": [{ "case_id": 7, "precondition": {
            "op": "change", "flow": "pms-performance-cycle", "stage": "rules",
            "to": cycle_pre("participants"), "reason": "the case needs a participant"
        } }]
    })
    .to_string();
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let saved = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!(
        serde_json::to_value(&saved.precondition_repairs).unwrap(),
        serde_json::json!([{ "op": "change", "before": cycle_pre("rules"), "after": cycle_pre("participants"), "reason": "the case needs a participant" }]),
        "the forged record is not kept"
    );

    // An unchanged re-send that carries no record keeps the saved one.
    let mut resend = case_7("#toast", "Saved");
    resend[0]["preconditions"] = serde_json::to_value(&saved.preconditions).unwrap();
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &resend.to_string(), "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().precondition_repairs, saved.precondition_repairs);
}

/// The declaration that goes with a change to case 7's step 2.
fn edit_step_2(why: &str) -> serde_json::Value {
    serde_json::json!({ "case_id": 7, "steps": [2], "why": why })
}

/// A repair that drops step 2's toast check names it: the floor refuses a
/// lowered check count unless the edit gives each check up, with why.
fn edit_step_2_giving_up_the_toast(why: &str) -> serde_json::Value {
    serde_json::json!({
        "case_id": 7, "steps": [2], "why": why,
        "gives_up": [{ "step": 2, "kind": "expect_contains_text", "why": "the toast is not part of the case any more" }],
    })
}

/// The guide is format documentation, not org data - it must answer
/// before anyone signs in, or an assistant cannot even learn the shape.
#[tokio::test]
async fn the_guide_answers_without_a_signed_in_client() {
    let (status, body) = route(&ctx(), None, "GET", "/autorun-guide", "", "1.0.0").await;
    assert_eq!(status, 200);
    assert!(body.contains("check_text"), "not the action guide: {body}");
}

/// One file, many cases - the assistant writes a whole PBI's worth in a
/// single call rather than one round trip per case.
#[tokio::test]
async fn a_bundle_saves_every_case_it_carries() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(201, "Valid login", &["Dashboard"]), (202, "Locked account", &[""])]).await;

    let body = serde_json::json!([
        {
            "case_id": 201,
            "title": "Valid login",
            "steps": [{ "step_number": 1, "actions": [{ "kind": "check_text", "value": "Dashboard" }] }]
        },
        {
            "case_id": 202,
            "title": "Locked account",
            "steps": [{ "step_number": 1, "actions": [{ "kind": "check_url", "contains": "/locked" }] }]
        }
    ])
    .to_string();

    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(out.contains("201") && out.contains("202"), "reply names neither case: {out}");

    let a = load_script(dir.path(), 201).unwrap().unwrap();
    assert_eq!(a.title, "Valid login");
    assert_eq!(a.steps.len(), 1);
    let b = load_script(dir.path(), 202).unwrap().unwrap();
    assert_eq!(b.title, "Locked account");
}

/// A single script is the same call with one entry - the assistant does
/// not need a second tool for the one-case case.
#[tokio::test]
async fn a_single_script_is_just_a_bundle_of_one() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Only one", &[""])]).await;
    let body = serde_json::json!([{
        "case_id": 7,
        "title": "Only one",
        "steps": [{ "step_number": 1, "actions": [] }]
    }])
    .to_string();

    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().title, "Only one");
}

/// An unknown action kind must be refused at the door. Saving it would
/// hand the tester a script that dies mid-run, in front of them, with
/// the browser already open. Parsing is the FIRST gate, before the
/// sign-in check, which is why this one needs no client.
#[tokio::test]
async fn an_unknown_action_kind_is_refused_and_nothing_is_written() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let body = serde_json::json!([{
        "case_id": 9,
        "title": "Bad",
        "steps": [{ "step_number": 1, "actions": [{ "kind": "teleport", "to": "the moon" }] }]
    }])
    .to_string();

    let (status, out) = route(&ctx(), None, "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(load_script(dir.path(), 9).unwrap().is_none(), "a bad script was written anyway");
}

/// Malformed JSON gets the parser's own complaint, not a shrug.
#[tokio::test]
async fn malformed_json_is_a_400_that_says_why() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (status, out) = route(&ctx(), None, "POST", "/autorun-script", "{ not json", "1.0.0").await;
    assert_eq!(status, 400);
    assert!(!out.is_empty(), "a 400 with no explanation");
}

/// This is a PARSE-gate test, not an atomicity test: `"kind": "nope"` is
/// an action tag serde does not know, so the whole body fails to read
/// before the write loop ever starts - the good case was never going to
/// be written regardless of whether that loop is atomic. It would pass
/// even if `store::save_scripts_atomically` wrote every entry it reached
/// with no rollback at all. See
/// `a_write_failure_mid_bundle_leaves_nothing_behind` below for a test
/// that actually exercises atomicity.
#[tokio::test]
async fn a_bundle_that_fails_to_parse_writes_nothing() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let body = serde_json::json!([
        { "case_id": 11, "title": "Fine", "steps": [{ "step_number": 1, "actions": [] }] },
        { "case_id": 12, "title": "Broken", "steps": [{ "step_number": 1, "actions": [{ "kind": "nope" }] }] }
    ])
    .to_string();

    let (status, _) = route(&ctx(), None, "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 400);
    assert!(
        load_script(dir.path(), 11).unwrap().is_none(),
        "the good case was written even though the bundle failed to parse"
    );
}

/// The real atomicity claim: both cases here parse and validate fine, so
/// the write loop is reached for both - but case 12's target path is
/// already a directory, so its write can never succeed. If the loop wrote
/// case 11 before discovering that, this would be the "15 of 30 written"
/// bug the claim was supposed to rule out.
#[tokio::test]
async fn a_write_failure_mid_bundle_leaves_nothing_behind() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(11, "Fine", &[""]), (12, "Blocked", &[""])]).await;

    // Occupy case 12's target filename with a directory before the save
    // is even attempted, so its write is doomed from the start.
    let scripts_dir = dir.path().join("scripts");
    std::fs::create_dir_all(&scripts_dir).unwrap();
    std::fs::create_dir_all(scripts_dir.join("case-12.json")).unwrap();

    let body = serde_json::json!([
        { "case_id": 11, "title": "Fine", "steps": [{ "step_number": 1, "actions": [{ "kind": "check_text", "value": "ok" }] }] },
        { "case_id": 12, "title": "Blocked", "steps": [{ "step_number": 1, "actions": [{ "kind": "check_text", "value": "ok" }] }] }
    ])
    .to_string();

    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 500, "{out}");
    assert!(
        load_script(dir.path(), 11).unwrap().is_none(),
        "case 11 was written even though case 12 in the same bundle could not be"
    );
}

// --------------------------------------------------- the floor on a save

/// A brand new script declares nothing - there is no earlier version to
/// declare a change to - but it still has to check what its case says it
/// should, or say why it does not.
#[tokio::test]
async fn a_new_script_needs_no_declaration_but_must_meet_the_floor() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;

    let checks_nothing = serde_json::json!([{
        "case_id": 7,
        "title": "Save a rating",
        "steps": [
            { "step_number": 1, "actions": [{ "kind": "navigate", "url": "https://app.example/ratings" }] },
            { "step_number": 2, "actions": [{ "kind": "click", "selector": "#save" }] }
        ]
    }])
    .to_string();
    see_scripts(dir.path(), &checks_nothing);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &checks_nothing, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("step 2 expects"), "{out}");
    assert!(load_script(dir.path(), 7).unwrap().is_none(), "a script below the floor was written");

    // `repairs` is never the sender's to set: a bundle claiming 99 lands
    // as a new script at 0, and a declared repair lands at one more than
    // the file had - not at whatever the body asked for. The count is what
    // the person sees in the editor, so only a person's save resets it.
    let mut body = case_7("#toast", "Saved");
    body[0]["repairs"] = serde_json::json!(99);
    see_scripts(dir.path(), &body.to_string());
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &body.to_string(), "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out.lines().next().unwrap(), "saved 1 script(s): case 7 (new)");
    let saved = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!(saved.repairs, 0, "a new script has taken no repairs");

    let mut repaired = case_7(".toast", "Saved");
    repaired[0]["repairs"] = serde_json::json!(99);
    let declared = serde_json::json!({
        "scripts": repaired,
        "edits": [edit_step_2("the toast has no id, only a class")],
    })
    .to_string();
    see_scripts(dir.path(), &declared);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &declared, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out, "saved 1 script(s): case 7 (repaired)
case 7: check values: 1 from the case, 0 assumed, 0 invented, 0 exempt");
    assert_eq!(
        load_script(dir.path(), 7).unwrap().unwrap().repairs,
        1,
        "the count came from the file, not the body"
    );
}

/// Saying WHY a step cannot be checked is the other way past the floor -
/// it leaves the gap visible in the file instead of silently absent.
#[tokio::test]
async fn an_unchecked_step_with_a_reason_passes_the_floor() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;

    let body = serde_json::json!([{
        "case_id": 7,
        "title": "Save a rating",
        "steps": [
            { "step_number": 1, "actions": [{ "kind": "navigate", "url": "https://app.example/ratings" }] },
            {
                "step_number": 2,
                "actions": [{ "kind": "click", "selector": "#save" }],
                "unchecked": "the toast vanishes too fast to read"
            }
        ]
    }])
    .to_string();

    see_scripts(dir.path(), &body);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let saved = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!(saved.steps[1].unchecked.as_ref().and_then(v2_lib::autorun::Unchecked::reason), Some("the toast vanishes too fast to read"));
}

/// The floor needs the test case, and the test case comes from Azure
/// DevOps - so with nobody signed in there is nothing to check against
/// and the save is refused before a single byte is written. 503, like
/// every other route that needs a signed-in client: nothing about the
/// bundle is wrong, the app just cannot check it yet.
#[tokio::test]
async fn saving_without_signing_in_is_refused_before_anything_is_written() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());

    let body = case_7("#toast", "Saved").to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 503, "{out}");
    assert!(out.contains("sign in to Test Case Manager first"), "{out}");
    assert!(out.contains("checked against its test case"), "{out}");
    assert!(load_script(dir.path(), 7).unwrap().is_none(), "a script was written anyway");
}

/// A bundle bigger than the same cap `/test-cases` already applies to its
/// own `ids` list is refused before the floor even looks anything up -
/// disk or Azure DevOps.
#[tokio::test]
async fn a_bundle_over_the_case_cap_is_refused_before_any_lookup() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());

    let too_many: Vec<serde_json::Value> = (1..=201)
        .map(|id| {
            serde_json::json!({
                "case_id": id,
                "title": "t",
                "steps": [{ "step_number": 1, "actions": [{ "kind": "check_text", "value": "ok" }] }]
            })
        })
        .collect();
    let body = serde_json::Value::Array(too_many).to_string();
    // No client at all - if this reached the floor's lookup it would 503
    // instead, so a 400 here proves the cap runs first.
    let (status, out) = route(&ctx(), None, "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert_eq!(out, "a bundle can carry at most 200 scripts");
    assert!(load_script(dir.path(), 1).unwrap().is_none(), "a script was written anyway");
}

/// A case id the organization does not know is a mistake worth naming -
/// a script saved against it would never be runnable.
#[tokio::test]
async fn a_case_the_organization_does_not_have_is_named() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    // The lookup answers with nothing at all for case 7.
    let (_server, client) = client_with_cases(&[]).await;

    let body = case_7("#toast", "Saved").to_string();
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert_eq!(out, "case 7 is not a test case in this organization");
    assert!(load_script(dir.path(), 7).unwrap().is_none());
}

// ------------------------------------------ the declared-edit gate on a save

/// Changing a script that already exists is a REPAIR: every step touched
/// has to be named, and the count of repairs taken since a person last
/// saved it goes up by one. A declared step may drop its check; the save
/// still holds the script to its test case's expected results.
#[tokio::test]
async fn an_edit_must_be_declared_and_may_drop_a_check() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;

    let first = case_7("#toast", "Saved").to_string();
    see_scripts(dir.path(), &first);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &first, "1.0.0").await;
    assert_eq!(status, 200, "{out}");

    // Step 2's locator moved, and nothing said so.
    let undeclared = serde_json::json!({ "scripts": case_7(".toast", "Saved") }).to_string();
    see_scripts(dir.path(), &undeclared);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &undeclared, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("step 2 was changed but not declared"), "{out}");
    assert_eq!(
        load_script(dir.path(), 7).unwrap().unwrap().repairs,
        0,
        "a refused repair must not have counted"
    );

    // The same change, declared.
    let declared = serde_json::json!({
        "scripts": case_7(".toast", "Saved"),
        "edits": [edit_step_2("the toast has no id, only a class")],
    })
    .to_string();
    see_scripts(dir.path(), &declared);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &declared, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out.lines().next().unwrap(), "saved 1 script(s): case 7 (repaired)");
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().repairs, 1);

    // The check dropped from a declared step: the gate lets it through,
    // and the expected-result floor still asks for the toast.
    let dropped = |unchecked: Option<&str>| {
        let mut step_2 = serde_json::json!({ "step_number": 2, "actions": [{ "kind": "click", "selector": "#save" }] });
        if let Some(why) = unchecked {
            step_2["unchecked"] = serde_json::json!(why);
        }
        serde_json::json!({
            "scripts": [{
                "case_id": 7,
                "title": "Save a rating",
                "steps": [
                    { "step_number": 1, "actions": [{ "kind": "navigate", "url": "https://app.example/ratings" }] },
                    step_2
                ]
            }],
            "edits": [edit_step_2_giving_up_the_toast("the toast never appears in my run")],
        })
        .to_string()
    };
    let floor = dropped(None);
    see_scripts(dir.path(), &floor);
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &floor, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("step 2 expects"), "{out}");
    assert!(!out.contains("never removed"), "{out}");
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().repairs, 1, "still one repair in");

    let said = dropped(Some("the toast closes before it can be read"));
    see_scripts(dir.path(), &said);
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &said, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out.lines().next().unwrap(), "saved 1 script(s): case 7 (repaired)");
    let on_disk = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!(on_disk.repairs, 2);
    assert!(!on_disk.steps[1].actions.iter().any(|a| a.is_check()), "the check is gone");
}

/// A repair's `why` is persisted on the script itself, not just in the
/// applog, so a person opening the editor can see it without hunting
/// through Settings -> Logs. An unchanged re-send keeps the last repair's
/// reason exactly as it was.
#[tokio::test]
async fn a_repairs_reason_is_persisted_and_survives_an_unchanged_resend() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;

    let first = case_7("#toast", "Saved").to_string();
    see_scripts(dir.path(), &first);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &first, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().last_repair, None, "a new script has no repair yet");

    let declared = serde_json::json!({
        "scripts": case_7(".toast", "Saved"),
        "edits": [edit_step_2("the toast has no id, only a class")],
    })
    .to_string();
    see_scripts(dir.path(), &declared);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &declared, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(
        load_script(dir.path(), 7).unwrap().unwrap().last_repair.as_deref(),
        Some("the toast has no id, only a class")
    );

    // Re-sending the same script unchanged keeps the reason exactly as it
    // was - it did not repair anything this time.
    let resend = case_7(".toast", "Saved").to_string();
    see_scripts(dir.path(), &resend);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &resend, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(
        load_script(dir.path(), 7).unwrap().unwrap().last_repair.as_deref(),
        Some("the toast has no id, only a class")
    );
}

// ------------------------------------- the tool's payload shapes, end to end

/// The body `save_autorun_script` posts for these tool arguments, taken
/// from the REAL MCP dispatch - the same function the stdio proxy runs.
fn tool_body(arguments: serde_json::Value) -> String {
    let posted = std::cell::RefCell::new(None);
    let call = |method: &str, path: &str, body: &str| {
        if (method, path) == ("POST", "/autorun-script") {
            *posted.borrow_mut() = Some(body.to_string());
        }
        Ok((200, r#"{"modules": ["db_access", "writing_style", "auto_run", "api_templates", "playwright"], "disabled": []}"#.to_string()))
    };
    let req = serde_json::json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "save_autorun_script", "arguments": arguments },
    });
    v2_lib::mcp::handle_message(&req.to_string(), "1.0.0", &call).unwrap();
    posted.into_inner().expect("the tool posted nothing to /autorun-script")
}

/// Every shape an assistant sends a repair in reaches the route WITH its
/// edits: the repair lands. Owner's report: "save_autorun_script through
/// the tools drops the edits list". Each shape starts from a fresh store
/// holding case 7, and changes step 2's locator.
#[tokio::test]
async fn every_payload_shape_of_a_repair_keeps_its_edits() {
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let scripts = case_7(".toast", "Saved");
    let edits = serde_json::json!([edit_step_2("the toast has no id, only a class")]);
    let bundle = serde_json::json!({ "scripts": scripts, "edits": edits });
    let mut nested = scripts.clone();
    nested[0]["edits"] = edit_step_2("the toast has no id, only a class");
    let mut nested_list = scripts.clone();
    nested_list[0]["edits"] = edits.clone();
    let mut nested_no_id = scripts.clone();
    nested_no_id[0]["edits"] = serde_json::json!({ "steps": [2], "why": "the toast has no id, only a class" });

    let shapes: Vec<(&str, serde_json::Value)> = vec![
        ("array + array", serde_json::json!({ "scripts": scripts, "edits": edits })),
        ("array + string", serde_json::json!({ "scripts": scripts, "edits": edits.to_string() })),
        ("string + array", serde_json::json!({ "scripts": scripts.to_string(), "edits": edits })),
        ("string + string", serde_json::json!({ "scripts": scripts.to_string(), "edits": edits.to_string() })),
        ("bundle in a scripts string", serde_json::json!({ "scripts": bundle.to_string() })),
        ("bundle object as scripts", serde_json::json!({ "scripts": bundle })),
        ("bundle in a scripts string + edits null", serde_json::json!({ "scripts": bundle.to_string(), "edits": null })),
        ("bundle in a scripts string + the same edits", serde_json::json!({ "scripts": bundle.to_string(), "edits": edits })),
        ("edits nested in the script", serde_json::json!({ "scripts": nested })),
        ("edits nested as a list", serde_json::json!({ "scripts": nested_list.to_string() })),
        ("edits nested without a case id", serde_json::json!({ "scripts": nested_no_id })),
    ];
    let _root = crate::serial::autorun();
    let mut lost = vec![];
    for (name, arguments) in shapes {
        let dir = TempDir::new();
        set_root(dir.path().to_path_buf());
        let first = case_7("#toast", "Saved").to_string();
        see_scripts(dir.path(), &first);
        let (status, out) =
            route(&ctx(), Some(&client), "POST", "/autorun-script", &first, "1.0.0").await;
        assert_eq!(status, 200, "{name}: {out}");

        let body = tool_body(arguments);
        see_scripts(dir.path(), &body);
        let (status, out) =
            route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
        if status != 200 || !out.contains("case 7 (repaired)") {
            lost.push(format!("{name}: {status} {out}\n    body: {body}"));
        }
    }
    assert!(lost.is_empty(), "shapes that lost their edits:\n{}", lost.join("\n"));
}

/// `edits` sent as null on a NEW script is no declaration - there is
/// nothing to declare - and the script saves.
#[tokio::test]
async fn edits_null_on_a_new_script_is_no_declaration() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let body = tool_body(serde_json::json!({ "scripts": case_7("#toast", "Saved"), "edits": null }));
    see_scripts(dir.path(), &body);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(out.contains("case 7 (new)"), "{out}");
}

/// A repair sent with no `edits` at all is refused, and the sentence says
/// `edits` is missing rather than only that a step changed.
#[tokio::test]
async fn a_repair_without_edits_says_edits_is_missing() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let first = case_7("#toast", "Saved").to_string();
    see_scripts(dir.path(), &first);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &first, "1.0.0").await;
    assert_eq!(status, 200, "{out}");

    let body = tool_body(serde_json::json!({ "scripts": case_7(".toast", "Saved") }));
    see_scripts(dir.path(), &body);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("step 2 was changed but not declared"), "{out}");
    assert!(
        out.contains("case 7 already has a script, so this save is a repair, and \"edits\" is missing."),
        "{out}"
    );
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().repairs, 0);
}

/// When the bundle declares OTHER cases, a changed case left out of
/// `edits` gets the per-case sentence: the list is there, this case's
/// entry is what is missing.
#[tokio::test]
async fn with_other_cases_declared_an_undeclared_case_is_named_not_missing_edits() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[
        (7, "Save a rating", &["", "A toast says Saved"]),
        (9, "Delete a rating", &["", "A toast says Deleted"]),
    ])
    .await;
    let first = serde_json::json!([case_7("#toast", "Saved")[0].clone(), case_9("Deleted")]).to_string();
    see_scripts(dir.path(), &first);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &first, "1.0.0").await;
    assert_eq!(status, 200, "{out}");

    let body = serde_json::json!({
        "scripts": [case_7(".toast", "Saved")[0].clone(), case_9("Removed")],
        "edits": [edit_step_2("the toast has no id, only a class")],
    })
    .to_string();
    see_scripts(dir.path(), &body);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert_eq!(
        out,
        "case 9: step 2 was changed but not declared - name every step you change in \"edits\", or leave it as it was"
    );
}

/// Two DIFFERENT declarations for one case are refused - the gate could
/// only ever read one of them - whether both are top-level entries or one
/// is nested in the script. The same declaration sent twice is one.
#[tokio::test]
async fn two_different_declarations_for_one_case_are_refused() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let first = case_7("#toast", "Saved").to_string();
    see_scripts(dir.path(), &first);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &first, "1.0.0").await;
    assert_eq!(status, 200, "{out}");

    let refusal = "case 7 is declared twice in \"edits\", with different contents - send one entry per case";
    let top_level = serde_json::json!({
        "scripts": case_7(".toast", "Saved"),
        "edits": [edit_step_2("the toast has no id"), edit_step_2("the toast moved")],
    });
    let mut nested = case_7(".toast", "Saved");
    nested[0]["edits"] = edit_step_2("the toast has no id");
    let nested_and_top = serde_json::json!({ "scripts": nested, "edits": [edit_step_2("the toast moved")] });
    for body in [top_level, nested_and_top] {
        see_scripts(dir.path(), &body.to_string());
        let (status, out) =
            route(&ctx(), Some(&client), "POST", "/autorun-script", &body.to_string(), "1.0.0").await;
        assert_eq!((status, out.as_str()), (400, refusal), "{body}");
    }
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().repairs, 0, "nothing was written");

    let same_twice = serde_json::json!({ "scripts": nested, "edits": [edit_step_2("the toast has no id")] });
    see_scripts(dir.path(), &same_twice.to_string());
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &same_twice.to_string(), "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(out.contains("case 7 (repaired)"), "{out}");
}

/// A top-level `edits` that is one object is a one-entry list, the same
/// as one object nested in a script.
#[tokio::test]
async fn a_single_top_level_edit_object_is_a_one_entry_list() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let first = case_7("#toast", "Saved").to_string();
    see_scripts(dir.path(), &first);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &first, "1.0.0").await;
    assert_eq!(status, 200, "{out}");

    let body = tool_body(serde_json::json!({
        "scripts": case_7(".toast", "Saved"),
        "edits": edit_step_2("the toast has no id, only a class"),
    }));
    see_scripts(dir.path(), &body);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(out.contains("case 7 (repaired)"), "{out}");

    // Anything else that is not a list is still refused.
    let body = serde_json::json!({ "scripts": case_7("#toast", "Saved"), "edits": "two steps" }).to_string();
    see_scripts(dir.path(), &body);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.starts_with("that is not a list of declared edits"), "{out}");
}

/// The guide's whole body sent as `scripts`, with more `edits` beside it:
/// the bundle's own declarations are merged with them when they are a
/// list or one entry, and when they are anything else the call is refused
/// before anything reaches the app - the edits beside it are never
/// silently dropped.
#[tokio::test]
async fn a_bundles_own_edits_that_are_not_a_list_refuse_the_edits_beside_it() {
    let scripts = case_7(".toast", "Saved");
    let beside = serde_json::json!([edit_step_2("the toast moved")]);
    for own in [serde_json::json!(42), serde_json::json!("two steps"), serde_json::json!(true)] {
        let posted = std::cell::RefCell::new(false);
        let call = |method: &str, path: &str, _body: &str| {
            if (method, path) == ("POST", "/autorun-script") {
                *posted.borrow_mut() = true;
            }
            Ok((200, r#"{"modules": ["db_access", "writing_style", "auto_run", "api_templates", "playwright"], "disabled": []}"#.to_string()))
        };
        let req = serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "save_autorun_script", "arguments": {
                "scripts": serde_json::json!({ "scripts": scripts, "edits": own }).to_string(),
                "edits": beside,
            } },
        });
        let resp = v2_lib::mcp::handle_message(&req.to_string(), "1.0.0", &call).unwrap();
        let v: serde_json::Value = serde_json::from_str(&resp).unwrap();
        assert_eq!(v["result"]["isError"], true, "{own}: {resp}");
        let text = v["result"]["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("the bundle sent as \"scripts\" has an \"edits\" that is not a list, and more \"edits\" were sent beside it - send one \"edits\" list beside \"scripts\", one entry per case"),
            "{own}: {text}"
        );
        assert!(!*posted.borrow(), "{own}: nothing may reach the app");
    }

    // One entry of its own, and the same entry beside it: one declaration.
    let body = tool_body(serde_json::json!({
        "scripts": { "scripts": scripts, "edits": edit_step_2("the toast moved") },
        "edits": beside,
    }));
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["edits"], beside, "{body}");
}

/// The owner's call: an assistant may repair a script as often as it
/// needs. Each repair saves and is counted for the person to see; saving
/// the script from the app's own editor (which writes `repairs: 0`) starts
/// the count again.
#[tokio::test]
async fn a_script_can_be_repaired_any_number_of_times() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;

    see_scripts(dir.path(), &case_7("#toast", "v0").to_string());
    let (status, out) = route(
        &ctx(),
        Some(&client),
        "POST",
        "/autorun-script",
        &case_7("#toast", "v0").to_string(),
        "1.0.0",
    )
    .await;
    assert_eq!(status, 200, "{out}");

    for n in 1u32..=6 {
        let body = serde_json::json!({
            "scripts": case_7("#toast", &format!("v{n}")),
            "edits": [edit_step_2("the toast wording changed again")],
        })
        .to_string();
        see_scripts(dir.path(), &body);
        let (status, out) =
            route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
        assert_eq!(status, 200, "repair {n}: {out}");
        assert_eq!(out.lines().next().unwrap(), "saved 1 script(s): case 7 (repaired)", "repair {n}");
        assert!(!out.contains(" of 3"), "repair {n}: {out}");
        assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().repairs, n);
    }
    let on_disk = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!(serde_json::to_value(&on_disk.steps[1].actions[1]).unwrap()["value"], "v6");

    // What the app's editor does when the person saves: the same script,
    // written straight to the store with the count back at zero.
    let reset = CaseScript { repairs: 0, ..on_disk };
    save_scripts_atomically(dir.path(), &[reset]).unwrap();

    let again = serde_json::json!({
        "scripts": case_7("#toast", "v7"),
        "edits": [edit_step_2("the toast wording changed once more")],
    })
    .to_string();
    see_scripts(dir.path(), &again);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &again, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().repairs, 1);
}

/// What an assistant learned while repairing is worth more than the
/// repair: it travels with the declaration and lands in the project's
/// quirks, attributed, so the next script does not rediscover it.
#[tokio::test]
async fn a_quirk_travels_with_the_edit() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;

    see_scripts(dir.path(), &case_7("#toast", "Saved").to_string());
    let (status, out) = route(
        &ctx(),
        Some(&client),
        "POST",
        "/autorun-script",
        &case_7("#toast", "Saved").to_string(),
        "1.0.0",
    )
    .await;
    assert_eq!(status, 200, "{out}");

    let body = serde_json::json!({
        "scripts": case_7(".toast", "Saved"),
        "edits": [{
            "case_id": 7,
            "steps": [2],
            "why": "the toast has no id, only a class",
            "quirk": "the toast is rendered into a portal at the end of the body",
        }],
    })
    .to_string();
    see_scripts(dir.path(), &body);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let quirks = load_quirks(dir.path(), "acme", "Web").unwrap();
    assert!(
        out.contains(&format!(
            "quirk recorded as {}: the toast is rendered into a portal at the end of the body",
            quirks[0].id
        )),
        "{out}"
    );
    assert_eq!(quirks.len(), 1);
    assert_eq!(quirks[0].text, "the toast is rendered into a portal at the end of the body");
    assert_eq!(quirks[0].by, "assistant");
    // It remembers the repair it came with, so later runs can say whether
    // it helped. No run of case 7 is on this machine: no class to keep.
    assert_eq!(
        quirks[0].sources,
        vec![v2_lib::autorun::quirks::QuirkSource { case_id: 7, steps: vec![2], class: None }]
    );

    // The same quirk a second time is not written twice, and the report
    // says so rather than pretending something new was learned.
    let repeat = serde_json::json!({
        "scripts": case_7("#toast", "Saved"),
        "edits": [{
            "case_id": 7,
            "steps": [2],
            "why": "the id came back",
            "quirk": "The toast is rendered into a portal at the end of the body",
        }],
    })
    .to_string();
    see_scripts(dir.path(), &repeat);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &repeat, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(out.contains("quirk already known, as "), "{out}");
    assert_eq!(load_quirks(dir.path(), "acme", "Web").unwrap().len(), 1);
}

/// Case 9, the second case of the two-case bundle below. Its expected
/// result is checked, so it clears the floor on its own.
fn case_9(value: &str) -> serde_json::Value {
    serde_json::json!({
        "case_id": 9,
        "title": "Delete a rating",
        "steps": [
            { "step_number": 1, "actions": [{ "kind": "navigate", "url": "https://app.example/ratings" }] },
            { "step_number": 2, "actions": [
                { "kind": "click", "selector": "#delete" },
                { "kind": "expect_contains_text", "selector": "#toast", "value": value }
            ]}
        ]
    })
}

/// Saving a whole PBI again after fixing ONE case sends every other case
/// back exactly as it was. That is not a repair of those cases, so it
/// does not add to their count.
#[tokio::test]
async fn an_unchanged_script_costs_no_repair() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[
        (7, "Save a rating", &["", "A toast says Saved"]),
        (9, "Delete a rating", &["", "A toast says Deleted"]),
    ])
    .await;

    let both = |seven: &str, nine: &str| {
        serde_json::json!([case_7("#toast", seven)[0].clone(), case_9(nine)])
    };
    see_scripts(dir.path(), &both("Saved", "Deleted").to_string());
    let (status, out) = route(
        &ctx(),
        Some(&client),
        "POST",
        "/autorun-script",
        &both("Saved", "Deleted").to_string(),
        "1.0.0",
    )
    .await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out, "saved 2 script(s): case 7 (new), case 9 (new)
case 7: check values: 1 from the case, 0 assumed, 0 invented, 0 exempt
case 9: check values: 1 from the case, 0 assumed, 0 invented, 0 exempt");

    // Case 7 is repaired; case 9 comes back word for word.
    let body = serde_json::json!({
        "scripts": both("Saved!", "Deleted"),
        "edits": [edit_step_2("the toast gained an exclamation mark")],
    })
    .to_string();
    see_scripts(dir.path(), &body);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(
        out,
        "saved 2 script(s): case 7 (repaired), case 9 (unchanged)\ncase 7: check values: 1 from the case, 0 assumed, 0 invented, 0 exempt"
    );
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().repairs, 1);
    assert_eq!(load_script(dir.path(), 9).unwrap().unwrap().repairs, 0, "case 9 paid nothing");

    // Declaring an edit for a case nothing happened to is still refused -
    // that is rule 2, and skipping the gate must not skip it too.
    let over_declared = serde_json::json!({
        "scripts": both("Saved!", "Deleted"),
        "edits": [{ "case_id": 9, "steps": [2], "why": "I thought I changed this" }],
    })
    .to_string();
    see_scripts(dir.path(), &over_declared);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &over_declared, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("declared but not changed"), "{out}");

    // Case 7 repaired twice more, then four identical re-sends of it.
    for value in ["Saved!!", "Saved!!!"] {
        let body = serde_json::json!({
            "scripts": case_7("#toast", value),
            "edits": [edit_step_2("the toast wording moved again")],
        })
        .to_string();
        see_scripts(dir.path(), &body);
        let (status, out) =
            route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
        assert_eq!(status, 200, "{out}");
    }
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().repairs, 3);

    for round in 1..=4 {
        see_scripts(dir.path(), &case_7("#toast", "Saved!!!").to_string());
        let (status, out) = route(
            &ctx(),
            Some(&client),
            "POST",
            "/autorun-script",
            &case_7("#toast", "Saved!!!").to_string(),
            "1.0.0",
        )
        .await;
        assert_eq!(status, 200, "re-send {round}: {out}");
        assert_eq!(out, "saved 1 script(s): case 7 (unchanged)", "re-send {round}");
        assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().repairs, 3, "re-send {round}");
    }
}

/// A declaration naming a case the bundle is not saving usually means a
/// case id was typed wrong into one of the two lists. Ignoring it would
/// still file its quirk while changing nothing, so it is named back and
/// the whole call is refused.
#[tokio::test]
async fn an_edit_for_a_case_outside_the_bundle_is_refused() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());

    let body = serde_json::json!({
        "scripts": case_7("#toast", "Saved"),
        "edits": [{
            "case_id": 11,
            "steps": [2],
            "why": "fixing the locator",
            "quirk": "the toast is rendered into a portal",
        }],
    })
    .to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert_eq!(out, "edits names case 11, which is not in this bundle");
    assert!(load_script(dir.path(), 7).unwrap().is_none());
    assert!(load_quirks(dir.path(), "acme", "Web").unwrap().is_empty(), "a stray edit filed a quirk");

    let two = serde_json::json!({
        "scripts": case_7("#toast", "Saved"),
        "edits": [
            { "case_id": 13, "steps": [2], "why": "one" },
            { "case_id": 11, "steps": [2], "why": "two" },
        ],
    })
    .to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-script", &two, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert_eq!(out, "edits names cases 11, 13, which are not in this bundle");
}

/// A repair may change what a step does; it may never change the ORDER
/// the runner executes them in - `replay::run_case` runs `steps` in Vec
/// order, so a reorder is a behaviour change the signature comparison
/// alone would miss. Refused before anything is written, declared or not.
#[tokio::test]
async fn reordering_the_steps_writes_nothing() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;

    let first = case_7("#toast", "Saved").to_string();
    see_scripts(dir.path(), &first);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &first, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let before = load_script(dir.path(), 7).unwrap().unwrap();

    // Same two steps, same content, just written in the opposite order.
    let reordered = serde_json::json!([{
        "case_id": 7,
        "title": "Save a rating",
        "steps": [
            { "step_number": 2, "actions": [
                { "kind": "click", "selector": "#save" },
                { "kind": "expect_contains_text", "selector": "#toast", "value": "Saved" }
            ]},
            { "step_number": 1, "actions": [{ "kind": "navigate", "url": "https://app.example/ratings" }] }
        ]
    }])
    .to_string();
    see_scripts(dir.path(), &reordered);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &reordered, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert_eq!(out, "the steps are in a different order - a repair does not reorder a script");
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap(), before, "a refused reorder wrote something");

    // Declaring both steps does not excuse it either - a reorder is
    // refused outright, not something `edits` can sign off on.
    let declared = serde_json::json!({
        "scripts": [{
            "case_id": 7,
            "title": "Save a rating",
            "steps": [
                { "step_number": 2, "actions": [
                    { "kind": "click", "selector": "#save" },
                    { "kind": "expect_contains_text", "selector": "#toast", "value": "Saved" }
                ]},
                { "step_number": 1, "actions": [{ "kind": "navigate", "url": "https://app.example/ratings" }] }
            ]
        }],
        "edits": [{ "case_id": 7, "steps": [1, 2], "why": "reordered for readability" }],
    })
    .to_string();
    see_scripts(dir.path(), &declared);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &declared, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert_eq!(out, "the steps are in a different order - a repair does not reorder a script");
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap(), before, "a refused reorder wrote something");
}

/// A declaration whose `steps` list is empty carries only a quirk, no
/// repair. Against a script that did not change, that is exactly what it
/// claims to be and goes through as `(unchanged)`; against one that DID
/// change, rule 1 still refuses it - an empty list cannot cover a real
/// change.
#[tokio::test]
async fn a_quirk_only_declaration_is_pinned_for_unchanged_and_refused_for_changed() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;

    let first = case_7("#toast", "Saved").to_string();
    see_scripts(dir.path(), &first);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &first, "1.0.0").await;
    assert_eq!(status, 200, "{out}");

    // Unchanged script, quirk-only declaration: goes through as
    // unchanged, repairs untouched, quirk recorded.
    let unchanged = serde_json::json!({
        "scripts": case_7("#toast", "Saved"),
        "edits": [{
            "case_id": 7,
            "steps": [],
            "why": "nothing changed, just noting this",
            "quirk": "the toast always says exactly Saved",
        }],
    })
    .to_string();
    see_scripts(dir.path(), &unchanged);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &unchanged, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out.lines().next().unwrap(), "saved 1 script(s): case 7 (unchanged)");
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().repairs, 0);
    let quirks = load_quirks(dir.path(), "acme", "Web").unwrap();
    assert_eq!(quirks.len(), 1);
    assert_eq!(quirks[0].text, "the toast always says exactly Saved");

    // Changed script, same empty-steps declaration: rule 1 refuses it -
    // an empty `edits.steps` names nothing, so the real change is left
    // undeclared.
    let changed = serde_json::json!({
        "scripts": case_7(".toast", "Saved"),
        "edits": [{
            "case_id": 7,
            "steps": [],
            "why": "the locator moved",
            "quirk": "a new quirk",
        }],
    })
    .to_string();
    see_scripts(dir.path(), &changed);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &changed, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("step 2 was changed but not declared"), "{out}");
}

/// A declaration for a case with no script on disk is a mistake, not a
/// no-op: the assistant thinks it is repairing something that is not
/// there.
#[tokio::test]
async fn declaring_an_edit_for_a_case_with_no_script_is_refused() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;

    let body = serde_json::json!({
        "scripts": case_7("#toast", "Saved"),
        "edits": [edit_step_2("fixing the locator")],
    })
    .to_string();
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert_eq!(out, "case 7 has no script yet - \"edits\" is for changing one that exists");
    assert!(load_script(dir.path(), 7).unwrap().is_none());
}

/// A body key nobody reads is named back, not dropped in silence - the
/// same rule `transform_cases` follows. A misspelled "edits" that was
/// quietly ignored would save an undeclared repair.
#[tokio::test]
async fn unknown_body_keys_are_named_not_ignored() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());

    let body = serde_json::json!({
        "scripts": case_7("#toast", "Saved"),
        "edit": [edit_step_2("misspelled")],
    })
    .to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("\"edit\""), "the key is not named: {out}");
    assert!(out.contains("scripts") && out.contains("edits"), "{out}");
    assert!(load_script(dir.path(), 7).unwrap().is_none());
}

// ------------------------------------------------------- the page routes

/// Every route that touches the browser needs one the PERSON opened.
/// These tests open none, so the session slot is empty and all three
/// answer the same way - which is exactly what an assistant sees when it
/// reaches for the page before anyone has opened a browser.
#[tokio::test]
async fn page_routes_need_the_supervised_browser() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let expected = "no supervised browser is open - the person opens one with Open browser on the Auto Test tab";

    let (status, out) = route(&ctx(), None, "GET", "/autorun-page", "", "1.0.0").await;
    assert_eq!(status, 409, "{out}");
    assert_eq!(out, expected);

    let probe = serde_json::json!({ "selector": "#save" }).to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-probe", &probe, "1.0.0").await;
    assert_eq!(status, 409, "{out}");
    assert_eq!(out, expected);

    let try_body =
        serde_json::json!({ "action": { "kind": "click", "selector": "#save" }, "case_id": 7 }).to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-try", &try_body, "1.0.0").await;
    assert_eq!(status, 409, "{out}");
    assert_eq!(out, expected);
}

/// A locator that could never match anything is refused before the
/// browser is asked - the same sentence `Target::validate` gives a script
/// at save time.
#[tokio::test]
async fn probe_refuses_a_locator_that_cannot_be_read() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());

    let body = serde_json::json!({ "selector": "" }).to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-probe", &body, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert_eq!(out, "a selector is empty");

    let (status, out) = route(&ctx(), None, "POST", "/autorun-probe", "{}", "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("selector"), "{out}");
}

/// Signing in is the person's job: it needs their accounts and the
/// project's recipe, and no assistant ever drives it. An action the
/// runner could not carry out is refused before the browser is asked too.
#[tokio::test]
async fn try_refuses_a_sign_in_and_an_invalid_action() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());

    let sign_in =
        serde_json::json!({ "action": { "kind": "sign_in", "account": "tester" } }).to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-try", &sign_in, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert_eq!(out, "sign_in is not a thing an assistant does - the person signs in");

    let bad_url =
        serde_json::json!({ "action": { "kind": "navigate", "url": "javascript:alert(1)" } })
            .to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-try", &bad_url, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("navigate needs an http"), "{out}");

    let unknown = serde_json::json!({ "action": { "kind": "teleport" } }).to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-try", &unknown, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("teleport"), "{out}");
}

/// A try names the case it is for, so that case's no-save guard applies
/// (run safety §1): without one, or with one that is not a number, it is
/// refused before the browser is asked.
#[tokio::test]
async fn try_refuses_a_body_that_names_no_case() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());

    let none = serde_json::json!({ "action": { "kind": "click", "selector": "#save" } }).to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-try", &none, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert_eq!(out, "name the case this try is for (case_id), so its no-save guard applies");

    let words = serde_json::json!({ "action": { "kind": "click", "selector": "#save" }, "case_id": "seven" }).to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-try", &words, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert_eq!(out, "case_id must be a number");
}

/// The applog line for a tried action never carries a `fill`'s VALUE -
/// only its selector, the same as every other selector-carrying kind.
/// Pure, so this is provable without a browser at all.
#[test]
fn describe_try_never_carries_a_fills_value() {
    let action = Action::Fill { selector: "#password".into(), value: "hunter2".to_string(), sensitive: false };
    let out = describe_try(&action, true);
    assert!(!out.contains("hunter2"), "{out}");
    assert_eq!(out, "AI tried fill #password in the supervised browser: ok");
}

#[test]
fn describe_try_drops_an_api_checks_query_string_and_fragment() {
    let watch: Action = serde_json::from_value(serde_json::json!({
        "kind": "expect_response", "url_contains": "/hr/Cycle/Save?access_token=abc#top"
    }))
    .unwrap();
    assert_eq!(describe_try(&watch, true), "AI tried expect_response /hr/Cycle/Save in the supervised browser: ok");
    let ask: Action = serde_json::from_value(serde_json::json!({ "kind": "api_request", "path": "/api/me?token=abc#x" })).unwrap();
    assert_eq!(describe_try(&ask, false), "AI tried api_request /api/me in the supervised browser: failed");
}

#[test]
fn describe_try_names_the_kind_the_target_and_whether_it_worked() {
    let navigate = Action::Navigate { url: "https://app.example/ratings".to_string() };
    assert_eq!(
        describe_try(&navigate, true),
        "AI tried navigate /ratings in the supervised browser: ok"
    );

    let click = Action::Click { selector: serde_json::from_value(serde_json::json!({ "role": "button", "name": "Save" })).unwrap() };
    assert_eq!(
        describe_try(&click, false),
        "AI tried click button \"Save\" in the supervised browser: failed"
    );
}

/// A saved script may navigate to `file://` (the live fixture is a local
/// file), but a TRIED action runs against the person's real, open browser
/// - sending it to a local file is never something a rehearsal should do,
/// however the case is written or trimmed.
#[tokio::test]
async fn try_refuses_a_file_navigate() {
    // The refusal is compared word for word, and the route ends every answer
    // with what main's browser has changed for testing: a test that
    // publishes some must not do it in the middle of this one.
    let _root = crate::serial::autorun();
    for url in ["file:///etc/passwd", "  FILE://C:/secrets.txt"] {
        let body = serde_json::json!({ "action": { "kind": "navigate", "url": url } }).to_string();
        let (status, out) = route(&ctx(), None, "POST", "/autorun-try", &body, "1.0.0").await;
        assert_eq!(status, 400, "{out}");
        assert_eq!(out, "a tried navigate goes to http or https only");
    }
}

/// The same refusal reaches inside a guard: a `when_visible` whose `then`
/// would send the person's browser to a local file is refused before it
/// looks for anything.
#[tokio::test]
async fn try_refuses_a_file_navigate_inside_a_when_visible() {
    // Word for word again: see `try_refuses_a_file_navigate`.
    let _root = crate::serial::autorun();
    for url in ["file:///etc/passwd", "  FILE://C:/secrets.txt"] {
        let body = serde_json::json!({ "action": {
            "kind": "when_visible",
            "selector": { "role": "button", "name": "Accept" },
            "then": [
                { "kind": "click", "selector": { "role": "button", "name": "Accept" } },
                { "kind": "navigate", "url": url }
            ]
        } })
        .to_string();
        let (status, out) = route(&ctx(), None, "POST", "/autorun-try", &body, "1.0.0").await;
        assert_eq!(status, 400, "{out}");
        assert_eq!(out, "a tried navigate goes to http or https only");
    }
}

// ------------------------------------------ what the page routes record

use v2_lib::ai_bridge::{probe_page, read_page, recording_area, try_in, Sighting};
use v2_lib::autorun::discovery_map::{load_map, AreaMap};
use v2_lib::browser::snapshot::{snapshot_with_lines, DEFAULT_LIMIT, PROBE_SUMMARY_JS};

fn sighting(root: &std::path::Path, area: Option<&str>) -> Sighting {
    Sighting {
        root: root.to_path_buf(),
        org: "acme".into(),
        project: "Web".into(),
        area: area.map(str::to_string),
        account: None,
        discovering: None,
        policy: v2_lib::browser::actions::Policy::open(),
    }
}

/// The map's area by name, `""` being the unattributed bucket.
fn mapped_area(root: &std::path::Path, area: &str) -> Option<AreaMap> {
    load_map(root, "acme", "Web").unwrap().areas.into_iter().find(|a| a.area == area)
}

/// A rating form with a Name field and a Save button, at
/// `/hr/ratings?id=42`, titled Ratings.
fn ratings_page() -> crate::common::ScriptedDriver {
    crate::common::ScriptedDriver::new(|method, params| match method {
        "Accessibility.getFullAXTree" => Ok(serde_json::json!({ "nodes": [
            { "nodeId": "1", "ignored": false, "role": { "value": "form" }, "name": { "value": "Rating" },
              "childIds": ["2", "3"] },
            { "nodeId": "2", "ignored": false, "role": { "value": "textbox" }, "name": { "value": "Name" },
              "childIds": [] },
            { "nodeId": "3", "ignored": false, "role": { "value": "button" }, "name": { "value": "Save" },
              "childIds": [] }
        ] })),
        "Runtime.evaluate" if params["expression"] == "location.href" => {
            Ok(serde_json::json!({ "result": { "value": "https://app.example/hr/ratings?id=42#top" } }))
        }
        "Runtime.evaluate" if params["expression"] == "document.title" => {
            Ok(serde_json::json!({ "result": { "value": "Ratings" } }))
        }
        other => panic!("unexpected {other} {params}"),
    })
}

/// A page on which every locator finds `found` elements, at `/hr/ratings`.
fn probed_page(found: usize) -> crate::common::ScriptedDriver {
    probed_page_at("https://app.example/hr/ratings", found)
}

/// `probed_page`, at `href`.
fn probed_page_at(href: &'static str, found: usize) -> crate::common::ScriptedDriver {
    let mut legacy_next = false;
    crate::common::ScriptedDriver::new(move |method, params| {
        let f = params["functionDeclaration"].as_str().unwrap_or("");
        match method {
            "Runtime.callFunctionOn" if f == v2_lib::browser::locator::LEGACY_JS => {
                legacy_next = true;
                Ok(serde_json::json!({ "result": { "objectId": "arr" } }))
            }
            "Runtime.callFunctionOn" if f == v2_lib::browser::locator::LEGACY_COUNT_JS => {
                Ok(serde_json::json!({ "result": { "value": found } }))
            }
            "Runtime.evaluate" if params["expression"] == "document" => {
                Ok(serde_json::json!({ "result": { "objectId": "doc" } }))
            }
            "Runtime.evaluate" if params["expression"] == "location.href" => {
                Ok(serde_json::json!({ "result": { "value": href } }))
            }
            "Runtime.evaluate" if params["expression"] == "document.title" => {
                Ok(serde_json::json!({ "result": { "value": "Ratings" } }))
            }
            // The highlight's result call, sent when the browser is watched.
            "Runtime.evaluate" if params["expression"].as_str().is_some_and(|e| e.contains("tcm.action-highlight")) => {
                Ok(serde_json::json!({ "result": { "value": true } }))
            }
            "Runtime.callFunctionOn" if f == v2_lib::browser::locator::VISIBLE_JS || f == v2_lib::browser::input::SHOWN_JS => {
                Ok(serde_json::json!({ "result": { "value": true } }))
            }
            "Accessibility.getPartialAXTree" => Ok(serde_json::json!({ "nodes": [] })),
            "Runtime.callFunctionOn" if f == PROBE_SUMMARY_JS => Ok(serde_json::json!({
                "result": { "value": { "tag": "button", "text": "Archive", "rect": [10.0, 20.0, 80.0, 24.0] } }
            })),
            "Runtime.callFunctionOn" => Ok(serde_json::json!({ "result": { "objectId": "arr" } })),
            "Runtime.getProperties" => {
                let n = if std::mem::take(&mut legacy_next) { found.min(1) } else { found };
                Ok(serde_json::json!({ "result": (0..n)
                    .map(|i| serde_json::json!({ "name": i.to_string(), "value": { "objectId": format!("el-{i}") } }))
                    .collect::<Vec<_>>() }))
            }
            other => panic!("unexpected {other} {params}"),
        }
    })
}

fn archive() -> v2_lib::browser::locator::Target {
    v2_lib::browser::locator::Target::from("#archive")
}

fn click_save() -> Action {
    Action::Click { selector: "#save".into() }
}

/// Does `page` hold the CSS locator `css`?
fn holds_css(page: &v2_lib::autorun::discovery_map::PageMap, css: &str) -> bool {
    page.elements.iter().any(|e| e.key == v2_lib::browser::locator::SeenKey::Css(css.to_string()))
}

/// A page read files every locator it printed under the page's path and
/// title, and hands the assistant the same text it always did. Only a
/// discovery stamps the area as explored, by the account it ran as.
#[tokio::test]
async fn a_page_read_records_its_locators_in_the_map() {
    let dir = TempDir::new();
    let (status, text) =
        read_page(&mut ratings_page(), DEFAULT_LIMIT, Some(&sighting(dir.path(), Some("Ratings")))).await;
    assert_eq!(status, 200, "{text}");
    let (expected, _) = snapshot_with_lines(&mut ratings_page(), DEFAULT_LIMIT).await.unwrap();
    assert_eq!(text, expected, "the page text changed");

    let area = mapped_area(dir.path(), "Ratings").expect("nothing was recorded");
    assert_eq!(area.explored_at, None, "a page read is not a discovery");
    assert_eq!(area.account, None);
    assert_eq!(area.pages.len(), 1, "{:?}", area.pages);
    let page = &area.pages[0];
    assert_eq!(page.path, "/hr/ratings");
    assert_eq!(page.title, "Ratings");
    let names: Vec<&str> = page.elements.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"Save") && names.contains(&"Name"), "{names:?}");

    let discovering =
        Sighting { discovering: Some(1), account: Some("admin".into()), ..sighting(dir.path(), Some("Ratings")) };
    let (status, _) = read_page(&mut ratings_page(), DEFAULT_LIMIT, Some(&discovering)).await;
    assert_eq!(status, 200);
    let area = mapped_area(dir.path(), "Ratings").unwrap();
    assert!(area.explored_at.is_some(), "a discovery's read did not stamp the area");
    assert_eq!(area.account.as_deref(), Some("admin"));
}

/// A probe that matched files the locator it was asked about, even one the
/// snapshot never printed (a page cut off at its limit, say).
#[tokio::test]
async fn a_matched_probe_records_a_locator_the_snapshot_cut_off() {
    let dir = TempDir::new();
    let (status, text) = probe_page(&mut probed_page(1), &archive(), Some(&sighting(dir.path(), None))).await;
    assert_eq!(status, 200, "{text}");
    assert!(text.starts_with("matches: 1"), "{text}");
    let area = mapped_area(dir.path(), "").expect("nothing was recorded");
    let page = area.pages.iter().find(|p| p.path == "/hr/ratings").expect("no page");
    assert!(holds_css(page, "#archive"), "{:?}", page.elements);
}

/// A Playwright pseudo-selector is refused with the sentence that says what to
/// write instead; plain CSS (a colon pseudo-class among it) is not.
#[test]
fn a_playwright_selector_is_refused_by_the_probe() {
    use v2_lib::ai_bridge::{probe_target, NOT_A_PLAYWRIGHT_SELECTOR};
    assert_eq!(
        NOT_A_PLAYWRIGHT_SELECTOR,
        "that is a Playwright selector, which Auto Test does not take: use a CSS selector or a role and name (see get_guide topic autorun, Selectors)."
    );
    for css in ["button:has-text(\"Save\")", "li:text-is(\"Leave\")", "a:text(\"x\")", "div >> text=Save", "BUTTON:HAS-TEXT('x')"] {
        for selector in [serde_json::json!(css), serde_json::json!({ "css": css }), serde_json::json!([{ "css": "form" }, { "css": css }])] {
            assert_eq!(probe_target(selector.clone()).unwrap_err(), NOT_A_PLAYWRIGHT_SELECTOR, "{selector}");
        }
    }
    for fine in ["a:hover", "li:nth-child(2)", "input:not(:disabled)", "a > b", "text=Save"] {
        assert!(probe_target(serde_json::json!(fine)).is_ok(), "{fine}");
    }
    // The section the sentence points at exists.
    let guide = v2_lib::autorun::guide::autorun_guide();
    assert!(v2_lib::autorun::guide::guide_section(&guide, "Selectors").unwrap().contains("## Selectors"));
}

/// A chain - a dialog, then the button inside it - is probed as a script
/// writes it: a list of links, or that list sent as JSON text by a client
/// that sends only strings. It resolves, and is filed whole with what it
/// matched; its links are filed as not counted (`NOT_ONE`). A CSS string
/// that only looks like a list stays CSS.
#[tokio::test]
async fn a_chain_probe_resolves_and_records_the_whole() {
    use v2_lib::ai_bridge::probe_target;
    use v2_lib::autorun::discovery_map::NOT_ONE;
    use v2_lib::browser::locator::Target;
    let chain = serde_json::json!([{ "css": "[role=dialog]" }, { "css": "button.save" }]);
    for selector in [chain.clone(), serde_json::Value::String(chain.to_string())] {
        let target = probe_target(selector).unwrap();
        assert!(matches!(&target, Target::Chain(links) if links.len() == 2), "{target:?}");
    }
    assert!(matches!(probe_target(serde_json::json!("[data-x=\"1\"]")).unwrap(), Target::Legacy(_)));
    assert!(probe_target(serde_json::json!([])).is_err(), "an empty chain was taken");

    let dir = TempDir::new();
    let target = probe_target(chain).unwrap();
    let (status, text) = probe_page(&mut probed_page_showing(1, &[0]), &target, Some(&sighting(dir.path(), None))).await;
    assert_eq!(status, 200, "{text}");
    assert!(text.starts_with("matches: 1"), "{text}");
    let area = mapped_area(dir.path(), "").expect("nothing was recorded");
    let whole = area.wholes.iter().find(|w| w.locator == target).expect("the chain was not kept whole");
    assert_eq!(whole.matched, 1);
    assert!(!area.sightings.is_empty());
    for link in &area.sightings {
        assert_eq!(link.matched, NOT_ONE, "a link of a chain was counted on its own: {link:?}");
    }
}

/// The sighting `#archive` was filed with, with no element: `None` when
/// it was never filed.
fn archive_sighted(root: &std::path::Path) -> Option<u32> {
    let area = mapped_area(root, "")?;
    let key = v2_lib::browser::locator::SeenKey::Css("#archive".into());
    assert!(!area.pages.iter().flat_map(|p| &p.elements).any(|e| e.key == key), "a match of none added an element");
    Some(area.sightings.iter().find(|s| s.key == key)?.matched)
}

/// #42/#65: a probe that matched nothing files the locator as seen
/// matching none, for a check that passes with nothing there.
#[tokio::test]
async fn a_probe_with_no_match_files_it_as_matching_none() {
    let dir = TempDir::new();
    let (status, text) = probe_page(&mut probed_page(0), &archive(), Some(&sighting(dir.path(), None))).await;
    assert_eq!(status, 200, "{text}");
    assert!(text.starts_with("matches: 0"), "{text}");
    assert_eq!(archive_sighted(dir.path()), Some(0));
}

/// `probed_page`, every element found but only those whose index is in
/// `shown` visible.
fn probed_page_showing(found: usize, shown: &'static [usize]) -> crate::common::ScriptedDriver {
    let mut legacy_next = false;
    crate::common::ScriptedDriver::new(move |method, params| {
        let f = params["functionDeclaration"].as_str().unwrap_or("");
        match method {
            "Runtime.callFunctionOn" if f == v2_lib::browser::locator::LEGACY_JS => {
                legacy_next = true;
                Ok(serde_json::json!({ "result": { "objectId": "arr" } }))
            }
            "Runtime.callFunctionOn" if f == v2_lib::browser::locator::LEGACY_COUNT_JS => {
                Ok(serde_json::json!({ "result": { "value": found } }))
            }
            "Runtime.evaluate" if params["expression"] == "document" => {
                Ok(serde_json::json!({ "result": { "objectId": "doc" } }))
            }
            "Runtime.evaluate" if params["expression"] == "location.href" => {
                Ok(serde_json::json!({ "result": { "value": "https://app.example/hr/ratings" } }))
            }
            "Runtime.evaluate" if params["expression"] == "document.title" => {
                Ok(serde_json::json!({ "result": { "value": "Ratings" } }))
            }
            "Runtime.callFunctionOn" if f == v2_lib::browser::locator::VISIBLE_JS || f == v2_lib::browser::input::SHOWN_JS => {
                let id = params["objectId"].as_str().unwrap_or("");
                let visible = shown.iter().any(|i| id == format!("el-{i}"));
                Ok(serde_json::json!({ "result": { "value": visible } }))
            }
            "Accessibility.getPartialAXTree" => Ok(serde_json::json!({ "nodes": [] })),
            "Runtime.callFunctionOn" if f == PROBE_SUMMARY_JS => Ok(serde_json::json!({
                "result": { "value": { "tag": "button", "text": "Archive", "rect": [10.0, 20.0, 80.0, 24.0] } }
            })),
            "Runtime.callFunctionOn" => Ok(serde_json::json!({ "result": { "objectId": "arr" } })),
            "Runtime.getProperties" => {
                let n = if std::mem::take(&mut legacy_next) { found.min(1) } else { found };
                Ok(serde_json::json!({ "result": (0..n)
                    .map(|i| serde_json::json!({ "name": i.to_string(), "value": { "objectId": format!("el-{i}") } }))
                    .collect::<Vec<_>>() }))
            }
            other => panic!("unexpected {other} {params}"),
        }
    })
}

/// How many elements the map says `#archive` was seen matching, as a
/// sighting and as an element: `None` when it was never filed.
fn archive_matched(root: &std::path::Path) -> Option<(u32, u32)> {
    let area = mapped_area(root, "")?;
    let key = v2_lib::browser::locator::SeenKey::Css("#archive".into());
    let s = area.sightings.iter().find(|s| s.key == key)?.matched;
    let e = area.pages.iter().flat_map(|p| &p.elements).find(|e| e.key == key)?.matched;
    Some((s, e))
}

/// `#archive` as a structured css locator, which a run finds only visible.
fn archive_css() -> v2_lib::browser::locator::Target {
    serde_json::from_value(serde_json::json!({ "css": "#archive" })).unwrap()
}

/// A probe counts only visible matches: one that found only hidden
/// elements files it as seen matching none, a legacy string target
/// included, never as matching some.
#[tokio::test]
async fn a_probe_that_matched_only_hidden_elements_files_it_as_matching_none() {
    let dir = TempDir::new();
    let (status, _) = probe_page(&mut probed_page_showing(2, &[]), &archive(), Some(&sighting(dir.path(), None))).await;
    assert_eq!(status, 200);
    assert_eq!(archive_sighted(dir.path()), Some(0), "a hidden legacy match was filed as some");
    let css = TempDir::new();
    let (status, text) = probe_page(&mut probed_page_showing(2, &[]), &archive_css(), Some(&sighting(css.path(), None))).await;
    assert_eq!(status, 200, "{text}");
    assert!(text.starts_with("matches: 2"), "{text}");
    assert_eq!(archive_sighted(css.path()), Some(0), "a hidden match was filed as some");
}

/// One visible match beside a hidden one is filed as one; two visible are
/// filed as two. A legacy string target resolves to its first match only:
/// filed with every match, hidden ones included, when that first one is
/// visible, and not at all when it is hidden, as a run would act on it.
#[tokio::test]
async fn a_probe_with_one_visible_and_one_hidden_records_one() {
    let dir = TempDir::new();
    let (status, text) = probe_page(&mut probed_page_showing(2, &[1]), &archive_css(), Some(&sighting(dir.path(), None))).await;
    assert_eq!(status, 200, "{text}");
    assert_eq!(archive_matched(dir.path()), Some((1, 1)));

    let both = TempDir::new();
    let (status, _) = probe_page(&mut probed_page_showing(2, &[0, 1]), &archive_css(), Some(&sighting(both.path(), None))).await;
    assert_eq!(status, 200);
    assert_eq!(archive_matched(both.path()), Some((2, 2)));

    let legacy = TempDir::new();
    let (status, _) = probe_page(&mut probed_page_showing(2, &[0]), &archive(), Some(&sighting(legacy.path(), None))).await;
    assert_eq!(status, 200);
    assert_eq!(archive_matched(legacy.path()), Some((2, 2)));
    let first_hidden = TempDir::new();
    let (status, _) =
        probe_page(&mut probed_page_showing(2, &[1]), &archive(), Some(&sighting(first_hidden.path(), None))).await;
    assert_eq!(status, 200);
    assert_eq!(archive_matched(first_hidden.path()), None, "a legacy target whose first match is hidden was filed");
}

/// A timed or same_document check tried alone has no earlier action of its step to measure from: it says so
/// and where to try it, and sends the browser nothing.
#[tokio::test]
async fn a_lone_timed_or_same_document_check_says_it_needs_its_step() {
    for extra in [
        serde_json::json!({ "not_before_ms": 600 }),
        serde_json::json!({ "started_within_ms": 300 }),
        serde_json::json!({ "same_document": true }),
    ] {
        let mut value = serde_json::json!({ "kind": "expect_response", "url_contains": "/api/cards", "timeout_ms": 2000 });
        for (k, v) in extra.as_object().unwrap() {
            value[k] = v.clone();
        }
        let action: Action = serde_json::from_value(value).unwrap();
        let dir = TempDir::new();
        let mut account = None;
        let mut lease = v2_lib::autorun::lease::Held::supervised();
        let mut d = crate::common::FakePage::default().driver();
        let (status, text) = try_in(&mut d, &mut account, &mut lease, dir.path(), "acme", "Web", 7, &action).await;
        assert_eq!(status, 200, "{text}");
        assert!(text.starts_with("failed:"), "{text}");
        assert!(text.contains("Try it as part of its step with replay_autorun_to_step."), "{text}");
        assert!(d.calls.is_empty(), "nothing was sent to the browser: {:?}", d.calls);
    }
}

/// `expect_no_message` and `expect_text_seen` judge a whole step, and a lone try (or a discovery batch,
/// where each action is its own step) watches only from the check: both are refused with the way to prove them.
#[tokio::test]
async fn a_lone_step_watching_check_is_refused_and_points_at_replay() {
    for value in [
        serde_json::json!({ "kind": "expect_no_message" }),
        serde_json::json!({ "kind": "expect_text_seen", "value": "Saved" }),
    ] {
        let action: Action = serde_json::from_value(value).unwrap();
        let dir = TempDir::new();
        let mut account = None;
        let mut lease = v2_lib::autorun::lease::Held::supervised();
        let mut d = crate::common::FakePage::default().driver();
        let (status, text) = try_in(&mut d, &mut account, &mut lease, dir.path(), "acme", "Web", 7, &action).await;
        assert_eq!(status, 200, "{text}");
        assert!(text.starts_with("failed:"), "{text}");
        assert!(text.contains("prove it by replaying the step (replay_autorun_to_step)"), "{text}");
        assert!(d.calls.is_empty(), "nothing was sent to the browser: {:?}", d.calls);
    }
}

/// A tried legacy string target is probed once the try worked and filed
/// with every match the probe counts (a run does not leave hidden ones
/// out), never stamped as one.
#[tokio::test]
async fn a_tried_legacy_target_is_filed_with_every_match() {
    let wait = Action::WaitFor { selector: "#save".into(), timeout_ms: 1000 };
    for (action, found) in [(click_save(), 1), (wait, 3)] {
        let dir = TempDir::new();
        let mut account = None;
        let mut lease = v2_lib::autorun::lease::Held::supervised();
        let mut d = crate::common::FakePage { found, ..crate::common::FakePage::default() }.driver();
        let (status, text) = try_in(&mut d, &mut account, &mut lease, dir.path(), "acme", "Web", 7, &action).await;
        assert_eq!(status, 200, "{text}");
        assert!(text.starts_with("ok:"), "{found}: {text}");
        let area = mapped_area(dir.path(), "").expect("nothing was recorded");
        let key = v2_lib::browser::locator::SeenKey::Css("#save".into());
        let filed = area.sightings.iter().find(|s| s.key == key).map(|s| s.matched);
        assert_eq!(filed, Some(found as u32), "{found}");
    }
}

/// A tried `wait_for` passes on several matches without saying how many,
/// so it is probed once it worked and filed with the visible count: one
/// that matched several vouches for a check that may match several, never
/// for a click. One that matched one vouches for both.
#[tokio::test]
async fn a_tried_wait_for_that_matched_several_does_not_vouch_for_a_click() {
    use v2_lib::autorun::components::ComponentFile;
    use v2_lib::autorun::seen_check::check_seen;
    let script = |action: serde_json::Value| -> CaseScript {
        serde_json::from_value(serde_json::json!({
            "case_id": 7, "title": "T", "steps": [{ "step_number": 1, "actions": [action] }]
        }))
        .unwrap()
    };
    let click = script(serde_json::json!({ "kind": "click", "selector": "#rows" }));
    let hidden = script(serde_json::json!({ "kind": "expect_hidden", "selector": "#rows" }));
    let wait = Action::WaitFor { selector: "#rows".into(), timeout_ms: 1000 };
    let none = ComponentFile::default();

    for (found, clicks) in [(2, false), (1, true)] {
        let dir = TempDir::new();
        let mut account = None;
        let mut lease = v2_lib::autorun::lease::Held::supervised();
        let mut d = crate::common::FakePage { found, ..crate::common::FakePage::default() }.driver();
        let (status, text) = try_in(&mut d, &mut account, &mut lease, dir.path(), "acme", "Web", 7, &wait).await;
        assert_eq!(status, 200, "{text}");
        assert!(text.starts_with("ok:"), "{text}");
        let map = load_map(dir.path(), "acme", "Web").unwrap();
        assert_eq!(check_seen(&map, &none, &hidden, &[], None), Ok(()), "found {found}");
        assert_eq!(check_seen(&map, &none, &click, &[], None).is_ok(), clicks, "found {found}");
    }
}

/// #54/#55: a tried `wait_for` that found a toast, gone by the time it is
/// probed after the try, is still filed as seen: the wait found it. Its
/// count is not known, so it vouches for a check that may match several.
#[tokio::test]
async fn a_tried_wait_for_whose_text_is_gone_by_the_probe_is_still_filed() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use v2_lib::autorun::discovery_map::NOT_ONE;
    let dir = TempDir::new();
    let mut account = None;
    let mut lease = v2_lib::autorun::lease::Held::supervised();
    let page = crate::common::FakePage::default();
    let looks = AtomicUsize::new(0);
    // The wait's look finds the toast; every look after it finds nothing.
    let mut d = crate::common::ScriptedDriver::new(move |method, params| {
        if method == "Runtime.getProperties" && looks.fetch_add(1, Ordering::SeqCst) >= 1 {
            return Ok(serde_json::json!({ "result": [] }));
        }
        page.answer(method, params)
    });
    let wait: Action = serde_json::from_value(serde_json::json!({
        "kind": "wait_for", "selector": { "text": "Proficiency profile saved" }, "timeout_ms": 1000
    }))
    .unwrap();
    let (status, text) = try_in(&mut d, &mut account, &mut lease, dir.path(), "acme", "Web", 7, &wait).await;
    assert_eq!(status, 200, "{text}");
    assert!(text.starts_with("ok:"), "{text}");
    let area = mapped_area(dir.path(), "").expect("nothing was recorded");
    let key = v2_lib::browser::locator::SeenKey::Text("Proficiency profile saved".into());
    assert_eq!(area.sightings.iter().find(|s| s.key == key).map(|s| s.matched), Some(NOT_ONE), "{:?}", area.sightings);
}

/// A tried `expect_each` or `expect_order` that passed has seen its list, and
/// an `expect_each`'s child inside it as that chain, so the save does not
/// ask for a probe of what the try already proved. One that failed files
/// nothing.
#[tokio::test]
async fn a_passing_try_of_a_list_check_files_the_list_and_the_child_chain() {
    use v2_lib::autorun::components::ComponentFile;
    use v2_lib::autorun::seen_check::check_seen;
    use v2_lib::browser::expect::READ_TEXT_JS;
    let script = |action: serde_json::Value| -> CaseScript {
        serde_json::from_value(serde_json::json!({
            "case_id": 7, "title": "T", "steps": [{ "step_number": 1, "actions": [action] }]
        }))
        .unwrap()
    };
    let each = serde_json::json!({
        "kind": "expect_each", "selector": { "css": "div.card" }, "child": { "css": "h3" }, "not_empty": true,
        "timeout_ms": 1500
    });
    let order = serde_json::json!({
        "kind": "expect_order", "selector": { "css": "li.row" }, "texts": ["a", "b"]
    });
    let none = ComponentFile::default();
    for (action, found, passes) in [(each.clone(), 1, true), (order.clone(), 2, true), (each.clone(), 0, false)] {
        let dir = TempDir::new();
        let mut account = None;
        let mut lease = v2_lib::autorun::lease::Held::supervised();
        let mut d = probed_page(found).answering_first(|method, params| {
            let f = params["functionDeclaration"].as_str().unwrap_or("");
            match (method, f) {
                ("Runtime.callFunctionOn", f) if f == v2_lib::browser::each::CONNECTED_JS => Some(Ok(serde_json::json!({ "result": { "value": true } }))),
                ("Runtime.callFunctionOn", f) if f == READ_TEXT_JS && params["objectId"] == "el-0" => {
                    Some(Ok(serde_json::json!({ "result": { "value": "a" } })))
                }
                ("Runtime.callFunctionOn", f) if f == READ_TEXT_JS && params["objectId"] == "el-1" => {
                    Some(Ok(serde_json::json!({ "result": { "value": "b" } })))
                }
                ("Runtime.callFunctionOn", f) if f == READ_TEXT_JS => Some(Ok(serde_json::json!({ "result": { "value": "x" } }))),
                ("Runtime.releaseObjectGroup", _) => Some(Ok(serde_json::json!({}))),
                ("Page.captureScreenshot", _) => Some(Ok(serde_json::json!({ "data": "" }))),
                _ => None,
            }
        });
        let tried: Action = serde_json::from_value(action.clone()).unwrap();
        let (status, text) = try_in(&mut d, &mut account, &mut lease, dir.path(), "acme", "Web", 7, &tried).await;
        assert_eq!(status, 200, "{text}");
        assert_eq!(text.starts_with("ok:"), passes, "{action}: {text}");
        let checked = match load_map(dir.path(), "acme", "Web") {
            Ok(map) => check_seen(&map, &none, &script(action.clone()), &[], None),
            Err(_) => Err("no map".to_string()),
        };
        assert_eq!(checked.is_ok(), passes, "{action}: {checked:?}");
    }
}

/// A try that worked files what it acted on; one that failed files nothing:
/// a locator that did not work was never seen working.
#[tokio::test]
async fn an_ok_try_records_its_targets_and_a_failed_try_does_not() {
    let dir = TempDir::new();
    let mut account = None;
    let mut lease = v2_lib::autorun::lease::Held::supervised();
    let mut d = crate::common::FakePage::default().driver();
    let (status, text) =
        try_in(&mut d, &mut account, &mut lease, dir.path(), "acme", "Web", 7, &click_save()).await;
    assert_eq!(status, 200);
    assert!(text.starts_with("ok:"), "{text}");
    let area = mapped_area(dir.path(), "").expect("nothing was recorded");
    let page = area.pages.iter().find(|p| p.path == "/home").expect("no page");
    assert!(holds_css(page, "#save"), "{:?}", page.elements);

    let failed_dir = TempDir::new();
    let mut d = crate::common::FakePage::default().driver();
    d.block_after = Some(("Input.dispatchMouseEvent".into(), "the save was stopped".into()));
    let (status, text) =
        try_in(&mut d, &mut account, &mut lease, failed_dir.path(), "acme", "Web", 7, &click_save()).await;
    assert_eq!(status, 200);
    assert!(text.starts_with("failed:"), "{text}");
    assert!(load_map(failed_dir.path(), "acme", "Web").unwrap().areas.is_empty());
}

/// The Ruling: a discovery's own area first, then the area of the script
/// for the case being tried, then the unattributed bucket.
#[tokio::test]
async fn recordings_use_the_tried_cases_area() {
    let dir = TempDir::new();
    let script: CaseScript = serde_json::from_value(serde_json::json!({
        "case_id": 7, "title": "Save a rating", "area": "Ratings", "steps": []
    }))
    .unwrap();
    v2_lib::autorun::store::save_script(dir.path(), &script).unwrap();

    let mut account = None;
    let mut lease = v2_lib::autorun::lease::Held::supervised();
    let mut d = crate::common::FakePage::default().driver();
    let (_, text) = try_in(&mut d, &mut account, &mut lease, dir.path(), "acme", "Web", 7, &click_save()).await;
    assert!(text.starts_with("ok:"), "{text}");
    assert!(mapped_area(dir.path(), "Ratings").is_some(), "{:?}", load_map(dir.path(), "acme", "Web"));
    assert!(mapped_area(dir.path(), "").is_none(), "{:?}", load_map(dir.path(), "acme", "Web"));

    assert_eq!(recording_area(dir.path(), Some("Leave"), Some(7)).as_deref(), Some("Leave"));
    assert_eq!(recording_area(dir.path(), Some("  "), Some(7)).as_deref(), Some("Ratings"));
    assert_eq!(recording_area(dir.path(), None, Some(7)).as_deref(), Some("Ratings"));
    assert_eq!(recording_area(dir.path(), None, Some(99)), None);
    assert_eq!(recording_area(dir.path(), None, None), None);
}

/// An `expect_hidden` passes because nothing matched: it never saw its
/// locator, so it files nothing.
#[tokio::test]
async fn an_ok_expect_hidden_try_records_nothing() {
    let dir = TempDir::new();
    let mut account = None;
    let mut lease = v2_lib::autorun::lease::Held::supervised();
    let mut d = crate::common::FakePage { found: 0, ..crate::common::FakePage::default() }.driver();
    let gone = Action::ExpectHidden { selector: "#gone".into(), timeout_ms: None };
    let (status, text) = try_in(&mut d, &mut account, &mut lease, dir.path(), "acme", "Web", 7, &gone).await;
    assert_eq!(status, 200);
    assert!(text.starts_with("ok:"), "{text}");
    assert!(load_map(dir.path(), "acme", "Web").unwrap().areas.is_empty());
}

/// Only the application's own pages are recorded: an http, https or file
/// address the policy allows. A blank or browser error page never is, with
/// or without a recipe; another site is not, under a recipe; a local file
/// is only when no recipe limits the origins.
#[test]
fn may_record_allows_only_the_apps_own_pages() {
    use v2_lib::ai_bridge::may_record;
    use v2_lib::browser::actions::Policy;
    let recipe: v2_lib::autorun::recipe::SignInRecipe = serde_json::from_value(serde_json::json!({
        "start_url": "https://app.example/",
        "allowed_origins": ["https://files.example"],
        "steps": [],
        "signed_in": { "css": "#marker" }
    }))
    .unwrap();
    let with_recipe = v2_lib::autorun::runner::policy_for(Some(&recipe));
    assert!(may_record("https://app.example/hr/ratings?id=42", &with_recipe));
    assert!(may_record("https://files.example/docs/list", &with_recipe), "an extra allowed origin");
    assert!(!may_record("https://elsewhere.example/sso?ticket=abc", &with_recipe));
    assert!(!may_record("http://app.example/hr", &with_recipe), "another scheme is another origin");
    assert!(!may_record("file:///C:/fixture/page.html", &with_recipe));

    let open = Policy::open();
    assert!(may_record("http://app.example/hr", &open));
    assert!(may_record("https://elsewhere.example/sso", &open));
    assert!(may_record("file:///C:/fixture/page.html", &open));
    for not_a_page in ["about:blank", "chrome-error://chromewebdata/", "", "data:text/html,hi"] {
        assert!(!may_record(not_a_page, &open), "{not_a_page:?} with no recipe");
        assert!(!may_record(not_a_page, &with_recipe), "{not_a_page:?} with a recipe");
    }
}

/// A probe that matched on a page off the application's origins (a sign-in
/// page on another site) files nothing: a sighting counts for its area.
#[tokio::test]
async fn a_probe_off_the_app_records_nothing() {
    let dir = TempDir::new();
    let mut elsewhere = probed_page_at("https://elsewhere.example/sso?ticket=abc", 1);
    let only_the_app = Sighting {
        policy: v2_lib::browser::actions::Policy::only(vec!["https://app.example".into()]),
        ..sighting(dir.path(), Some("Ratings"))
    };
    let (status, text) = probe_page(&mut elsewhere, &archive(), Some(&only_the_app)).await;
    assert_eq!(status, 200, "{text}");
    assert!(text.starts_with("matches: 1"), "{text}");
    assert!(load_map(dir.path(), "acme", "Web").unwrap().areas.is_empty(), "an off-site probe was recorded");

    // The same probe on the application's own page is recorded.
    let (status, _) = probe_page(&mut probed_page(1), &archive(), Some(&only_the_app)).await;
    assert_eq!(status, 200);
    assert!(mapped_area(dir.path(), "Ratings").is_some(), "a probe on the app was not recorded");
}

/// A try that worked on a page that is not the application's (about:blank)
/// files nothing, with no recipe as with one.
#[tokio::test]
async fn a_try_that_works_on_a_blank_page_records_nothing() {
    let dir = TempDir::new();
    let mut account = None;
    let mut lease = v2_lib::autorun::lease::Held::supervised();
    let mut d = crate::common::FakePage { href: "about:blank", ..crate::common::FakePage::default() }.driver();
    let (status, text) =
        try_in(&mut d, &mut account, &mut lease, dir.path(), "acme", "Web", 7, &click_save()).await;
    assert_eq!(status, 200);
    assert!(text.starts_with("ok:"), "{text}");
    assert!(load_map(dir.path(), "acme", "Web").unwrap().areas.is_empty(), "a try on about:blank was recorded");
}

/// A click that takes the page somewhere else was matched on the page it
/// started on, and is filed there.
#[tokio::test]
async fn a_click_that_navigates_is_recorded_under_the_page_it_was_on() {
    let dir = TempDir::new();
    let page = crate::common::FakePage::default();
    let clicked = std::sync::atomic::AtomicBool::new(false);
    let mut d = crate::common::ScriptedDriver::new(move |method, params| {
        if method == "Input.dispatchMouseEvent" {
            clicked.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        if method == "Runtime.evaluate"
            && params["expression"] == "location.href"
            && clicked.load(std::sync::atomic::Ordering::SeqCst)
        {
            return Ok(serde_json::json!({ "result": { "value": "https://app.example/after" } }));
        }
        page.answer(method, params)
    });
    let mut account = None;
    let mut lease = v2_lib::autorun::lease::Held::supervised();
    let (_, text) = try_in(&mut d, &mut account, &mut lease, dir.path(), "acme", "Web", 7, &click_save()).await;
    assert!(text.starts_with("ok:"), "{text}");
    let area = mapped_area(dir.path(), "").expect("nothing was recorded");
    let page = area.pages.iter().find(|p| p.path == "/home").expect("not filed under the starting page");
    assert!(holds_css(page, "#save"), "{:?}", page.elements);
    assert!(area.pages.iter().all(|p| p.path != "/after"), "{:?}", area.pages);
}

// --------------------------------------------------------- the read routes

fn failed_run(id: &str, case_id: i32) -> LocalRun {
    LocalRun { video_unavailable: false, changed_cases: vec![], suite: None,
        id: id.to_string(),
        pbi_id: 42,
        started_at: "1700000000000".to_string(),
        cases: vec![CaseRecord { video: None, video_marks: None,
            bugs: vec![],
            case_id,
            title: "Save a rating".to_string(),
            verdict: "Failed".to_string(),
            note: String::new(),
            steps: vec![StepRecord {
                step_number: 2,
                outcomes: vec![ActionOutcome::failed("nothing on the page answers to #toast")],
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
    }
}

/// An assistant asks by case and gets the newest run that holds it; a
/// case nobody has ever run is a 404 that says so rather than an empty
/// report that reads like "nothing failed".
#[tokio::test]
async fn failures_are_read_from_the_latest_run() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    save_run(dir.path(), &failed_run("run-1700000000000", 7)).unwrap();

    let (status, out) =
        route(&ctx(), None, "GET", "/autorun-failures?case_id=7", "", "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(out.contains("## Case 7"), "{out}");
    assert!(out.contains("nothing on the page answers to #toast"), "{out}");

    let (status, out) =
        route(&ctx(), None, "GET", "/autorun-failures?case_id=999", "", "1.0.0").await;
    assert_eq!(status, 404, "{out}");
    assert_eq!(out, "no run on this machine has case 999");

    let (status, out) = route(
        &ctx(),
        None,
        "GET",
        "/autorun-failures?run_id=run-1700000000000",
        "",
        "1.0.0",
    )
    .await;
    assert_eq!(status, 200, "{out}");
    assert!(out.contains("## Case 7"), "{out}");

    let (status, out) =
        route(&ctx(), None, "GET", "/autorun-failures?run_id=run-9", "", "1.0.0").await;
    assert_eq!(status, 404, "{out}");
    assert_eq!(out, "no run run-9");

    // A case_id that was sent but is not a number is a mistake worth
    // naming: read as "no case given" it would answer about the newest
    // run instead, which is a different question with a plausible answer.
    let (status, out) =
        route(&ctx(), None, "GET", "/autorun-failures?case_id=seven", "", "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert_eq!(out, "case_id must be a number");

    // A run file that cannot be read is not a run that is not there, and
    // the store's own message for it names the file's path - which is
    // nothing the reader can act on.
    std::fs::write(dir.path().join("runs").join("run-bad.json"), "{ not a run").unwrap();
    let (status, out) =
        route(&ctx(), None, "GET", "/autorun-failures?run_id=run-bad", "", "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert_eq!(out, "the run file could not be read");
}

/// A quirk can be recorded on its own, not only alongside a repair - and
/// one already on the list is not written twice. The answer names its id.
#[tokio::test]
async fn a_quirk_can_be_recorded_on_its_own() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());

    let body = serde_json::json!({ "text": "the grid paginates at 25 rows" }).to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-quirk", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let quirks = load_quirks(dir.path(), "acme", "Web").unwrap();
    assert_eq!(out, format!("recorded as {}", quirks[0].id));

    let (status, out) = route(&ctx(), None, "POST", "/autorun-quirk", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out, format!("already known, as {}", quirks[0].id));

    let quirks = load_quirks(dir.path(), "acme", "Web").unwrap();
    assert_eq!(quirks.len(), 1);
    assert_eq!(quirks[0].by, "assistant");
    assert_eq!(quirks[0].from, "autorun");

    let empty = serde_json::json!({ "text": "   " }).to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-quirk", &empty, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(!out.is_empty());

    let bad_from = serde_json::json!({ "text": "x", "from": "elsewhere" }).to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-quirk", &bad_from, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
}

/// The rules the project's map keeps are in the live guide, quick or full,
/// and a project with none adds no heading.
#[tokio::test]
async fn the_route_appends_the_projects_validation_rules() {
    use v2_lib::autorun::discovery_map::{remember_refusals, RefusalRule, RuleSource};
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());

    let (_, before) = route(&ctx(), None, "GET", "/autorun-guide", "", "1.0.0").await;
    assert!(!before.contains("## Known validation rules
"), "{before}");

    let rule = RefusalRule {
        page: "/eval/rules".into(),
        step: None,
        after: "click css #save".into(),
        message: "Weightage must total 100.".into(),
        source: RuleSource::Discovery,
        case_id: None,
        first_seen: 5,
        last_seen: 5,
        count: 2,
    };
    remember_refusals(dir.path(), "acme", "Web", "Eval Rules", vec![rule]).unwrap();
    let line = "- Eval Rules, /eval/rules: after click css #save - \"Weightage must total 100.\" (seen 2 times)
";
    for target in ["/autorun-guide", "/autorun-guide?quick=true"] {
        let (status, body) = route(&ctx(), None, "GET", target, "", "1.0.0").await;
        assert_eq!(status, 200);
        assert!(body.contains("## Known validation rules

"), "{target}: {body}");
        assert!(body.contains(line), "{target}: {body}");
    }
}

/// The guide's constant only says a quirks section exists - the route is
/// what actually appends the real one, read fresh from what this project
/// has recorded. With nothing recorded, the route adds nothing at all.
#[tokio::test]
async fn the_route_appends_the_projects_quirks() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());

    let (status, body) = route(&ctx(), None, "GET", "/autorun-guide", "", "1.0.0").await;
    assert_eq!(status, 200);
    // Nothing recorded adds no quirks - only the active environment, which is
    // the app's and not the project's.
    assert!(body.starts_with(&autorun_guide()), "{body}");
    assert!(!body.contains("## Known quirks of this application\n\n"), "an empty quirks list must add nothing: {body}");

    let saved = serde_json::json!({ "text": "the grid paginates at 25 rows" }).to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-quirk", &saved, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let id = load_quirks(dir.path(), "acme", "Web").unwrap()[0].id.clone();

    let (status, body) = route(&ctx(), None, "GET", "/autorun-guide", "", "1.0.0").await;
    assert_eq!(status, 200);
    assert!(body.starts_with(&autorun_guide()), "the guide's own text must survive unchanged");
    assert!(body.contains("## Known quirks of this application\n\n"), "{body}");
    assert!(
        body.contains(&format!("- [{id}] (assistant) the grid paginates at 25 rows\n")),
        "the recorded quirk never reached the guide: {body}"
    );
}

/// The retire route: an assistant's own note goes, with its reason, and
/// leaves both guides; a replacement takes its place and its sources; a
/// person's note is refused in so many words.
#[tokio::test]
async fn the_assistant_retires_its_own_quirk_and_never_a_persons() {
    use v2_lib::autorun::quirks::{save_quirks, Quirk, QuirkSource, PERSON_NOTE};
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let mut mine = Quirk::new("the grid needs a second click", "assistant", "autorun", 1);
    mine.sources = vec![QuirkSource { case_id: 7, steps: vec![2], class: Some("not_found".into()) }];
    let theirs = Quirk::new("the search box debounces 400ms", "person", "autorun", 2);
    save_quirks(dir.path(), "acme", "Web", &[mine, theirs]).unwrap();
    let list = load_quirks(dir.path(), "acme", "Web").unwrap();
    let (mine_id, theirs_id) = (list[0].id.clone(), list[1].id.clone());

    let refused = serde_json::json!({ "id": theirs_id, "reason": "no longer true" }).to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-quirk-retire", &refused, "1.0.0").await;
    assert_eq!((status, out.as_str()), (400, PERSON_NOTE));

    let no_reason = serde_json::json!({ "id": mine_id }).to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-quirk-retire", &no_reason, "1.0.0").await;
    assert_eq!(status, 400, "{out}");

    let body = serde_json::json!({
        "id": mine_id,
        "reason": "it was the spinner, not the grid",
        "replacement": "a spinner covers the grid while it loads",
    })
    .to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-quirk-retire", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let list = load_quirks(dir.path(), "acme", "Web").unwrap();
    let new = list.iter().find(|q| q.text == "a spinner covers the grid while it loads").unwrap();
    assert_eq!(out, format!("retired {mine_id}, replaced by {}", new.id));
    assert_eq!(new.sources, vec![QuirkSource { case_id: 7, steps: vec![2], class: Some("not_found".into()) }]);
    let old = list.iter().find(|q| q.id == mine_id).unwrap();
    assert_eq!(old.status, "retired");
    assert_eq!(old.retired_reason.as_deref(), Some("it was the spinner, not the grid"));

    // Out of both guides; the replacement and the person's note stay.
    let (_, autorun) = route(&ctx(), None, "GET", "/autorun-guide", "", "1.0.0").await;
    let (_, api) = route(&ctx(), None, "GET", "/api-template-guide", "", "1.0.0").await;
    for guide in [&autorun, &api] {
        assert!(!guide.contains("the grid needs a second click"), "{guide}");
        assert!(guide.contains("a spinner covers the grid while it loads"), "{guide}");
        assert!(guide.contains("the search box debounces 400ms"), "{guide}");
    }
}

/// One list per project, read by both assistants: the API templates
/// guide ends with the same section as the Auto Test guide, and a note
/// filed from API template work says so.
#[tokio::test]
async fn the_api_template_guide_ends_with_the_same_quirks_section() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());

    let (_, before) = route(&ctx(), None, "GET", "/api-template-guide", "", "1.0.0").await;
    assert!(!before.contains("## Known quirks of this application\n\n"), "{before}");

    let body = serde_json::json!({ "text": "the leave handler wants a CSRF header", "from": "api" }).to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-quirk", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let quirks = load_quirks(dir.path(), "acme", "Web").unwrap();
    assert_eq!(quirks[0].from, "api");

    let (status, api) = route(&ctx(), None, "GET", "/api-template-guide", "", "1.0.0").await;
    assert_eq!(status, 200);
    let line = format!("- [{}] (assistant, API) the leave handler wants a CSRF header\n", quirks[0].id);
    assert!(api.contains("## Known quirks of this application\n\n") && api.contains(&line), "{api}");
    let (_, autorun) = route(&ctx(), None, "GET", "/autorun-guide", "", "1.0.0").await;
    assert!(autorun.contains(&line), "the same line in the Auto Test guide: {autorun}");
    assert!(
        api.contains("`record_quirk { text, from: \"api\" }`") && api.contains("`record_quirk { retire: id"),
        "the guide names the quirk tool, recording and retiring: {api}"
    );
}

/// Names the active environment `name` (a test environment or not) in the
/// store at `dir`.
fn name_the_active_environment(dir: &std::path::Path, name: &str, test_environment: bool) {
    let mut env = v2_lib::environments::active(dir).unwrap();
    env.name = name.into();
    env.test_environment = test_environment;
    let known = vec![env.db_id.clone()];
    v2_lib::environments::save_env(dir, env, &known).unwrap();
}

/// The Auto Test guide explains environments, and the route names the
/// active one - with no project open too, since an environment is the
/// app's, not a project's.
#[tokio::test]
async fn the_autorun_guide_explains_environments_and_names_the_active_one() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    name_the_active_environment(dir.path(), "Local QA", false);

    for context in [ctx(), BridgeContext::default()] {
        let (status, body) = route(&context, None, "GET", "/autorun-guide", "", "1.0.0").await;
        assert_eq!(status, 200);
        assert!(body.contains("## Environments"), "{body}");
        assert!(body.contains("Local QA"), "the active environment's name: {body}");
        assert!(body.contains("get_accounts") && body.contains("propose_accounts"), "{body}");
        assert!(body.contains("never invent a password"), "{body}");
        assert!(!body.contains("never put one in a proposal"), "{body}");
        assert!(body.contains("up itself") && body.contains("set_account_lookup"), "{body}");
        assert!(body.contains("read-only") && body.contains("never write"), "{body}");
        assert!(body.contains("not marked as a test environment"), "{body}");
    }

    name_the_active_environment(dir.path(), "Staging", true);
    let (_, body) = route(&ctx(), None, "GET", "/autorun-guide", "", "1.0.0").await;
    assert!(body.contains("Staging") && !body.contains("Local QA"), "{body}");
    assert!(!body.contains("not marked as a test environment"), "{body}");
    assert!(body.contains("marked as a test environment"), "{body}");
}

/// The API templates guide says templates run against the active
/// environment, by name.
#[tokio::test]
async fn the_api_template_guide_says_templates_run_against_the_active_environment() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    name_the_active_environment(dir.path(), "Local QA", false);

    let (status, api) = route(&ctx(), None, "GET", "/api-template-guide", "", "1.0.0").await;
    assert_eq!(status, 200);
    assert!(api.contains("## Environments"), "{api}");
    assert!(api.contains("run against the active environment, \"Local QA\""), "{api}");
}

/// A full list refuses one more through the bridge, naming the tool and
/// the candidates.
#[tokio::test]
async fn a_full_list_refuses_through_the_bridge_with_candidates() {
    use v2_lib::autorun::quirks::{save_quirks, Quirk, MAX_QUIRKS};
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let list: Vec<Quirk> =
        (0..MAX_QUIRKS).map(|i| Quirk::new(&format!("note {i}"), "assistant", "autorun", 100 + i as u64)).collect();
    save_quirks(dir.path(), "acme", "Web", &list).unwrap();
    let body = serde_json::json!({ "text": "one more" }).to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-quirk", &body, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("record_quirk { retire: id"), "{out}");
    assert!(out.contains("\"note 0\"") && out.contains("\"note 1\"") && out.contains("\"note 2\""), "{out}");
    let (candidates, others) = out.split_once("Oldest of the others").expect("no oldest others");
    assert!(!candidates.contains("\"note 3\""), "{out}");
    assert!(others.contains("\"note 3\""), "the next oldest is named after the candidates: {out}");
}

/// A repair's quirk the full list cannot take no longer hides at the end
/// of the answer: the answer opens with it, quotes it, and names the tool
/// to retire one and record it again. The repaired scripts are saved.
#[tokio::test]
async fn a_repair_quirk_refused_at_the_cap_leads_the_answer() {
    use v2_lib::autorun::quirks::{save_quirks, Quirk, MAX_QUIRKS};
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    see_scripts(dir.path(), &case_7("#toast", "Saved").to_string());
    let (status, out) = route(
        &ctx(),
        Some(&client),
        "POST",
        "/autorun-script",
        &case_7("#toast", "Saved").to_string(),
        "1.0.0",
    )
    .await;
    assert_eq!(status, 200, "{out}");
    let list: Vec<Quirk> =
        (0..MAX_QUIRKS).map(|i| Quirk::new(&format!("note {i}"), "assistant", "autorun", 100 + i as u64)).collect();
    save_quirks(dir.path(), "acme", "Web", &list).unwrap();

    let body = serde_json::json!({
        "scripts": case_7(".toast", "Saved"),
        "edits": [{
            "case_id": 7,
            "steps": [2],
            "why": "the toast has no id, only a class",
            "quirk": "the toast is rendered into a portal at the end of the body",
        }],
    })
    .to_string();
    see_scripts(dir.path(), &body);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let first = out.lines().next().unwrap_or("");
    assert!(first.starts_with("quirk not recorded"), "{out}");
    assert!(first.contains("the toast is rendered into a portal at the end of the body"), "{out}");
    assert!(first.contains("record_quirk"), "{out}");
    assert!(load_script(dir.path(), 7).unwrap().is_some(), "the repaired script is saved");
    assert_eq!(load_quirks(dir.path(), "acme", "Web").unwrap().len(), MAX_QUIRKS);
}

/// Several repair quirks refused at the cap: each has its own leading line
/// (quoted, with the short reason), and the retire advice and the candidates
/// are said once, after them - not once per quirk.
#[tokio::test]
async fn several_repair_quirks_refused_at_the_cap_name_the_candidates_once() {
    use v2_lib::autorun::quirks::{save_quirks, Quirk, MAX_QUIRKS};
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"]), (8, "Save a rating", &["", "A toast says Saved"])]).await;
    // Cases 7 and 8 are the same script: one entry per case in "edits".
    let both = |selector: &str| {
        let mut two = case_7(selector, "Saved");
        let mut eight = two[0].clone();
        eight["case_id"] = serde_json::json!(8);
        two.as_array_mut().unwrap().push(eight);
        two
    };
    see_scripts(dir.path(), &both("#toast").to_string());
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &both("#toast").to_string(), "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let list: Vec<Quirk> =
        (0..MAX_QUIRKS).map(|i| Quirk::new(&format!("note {i}"), "assistant", "autorun", 100 + i as u64)).collect();
    save_quirks(dir.path(), "acme", "Web", &list).unwrap();
    let body = serde_json::json!({
        "scripts": both(".toast"),
        "edits": [
            { "case_id": 7, "steps": [2], "why": "the toast has no id", "quirk": "the toast is rendered into a portal" },
            { "case_id": 8, "steps": [2], "why": "the toast has no id", "quirk": "the toast fades after three seconds" },
        ],
    })
    .to_string();
    see_scripts(dir.path(), &body);
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let lines: Vec<&str> = out.lines().collect();
    assert!(lines[0].starts_with("quirk not recorded: \"the toast is rendered into a portal\" - "), "{out}");
    assert!(lines[1].starts_with("quirk not recorded: \"the toast fades after three seconds\" - "), "{out}");
    for line in &lines[..2] {
        assert!(line.contains("already has") && !line.contains("Best candidates"), "{out}");
    }
    assert_eq!(out.matches("Best candidates").count(), 1, "{out}");
    assert_eq!(out.matches("Oldest of the others").count(), 1, "{out}");
    assert!(lines[2].contains("record_quirk { retire: id") && lines[2].contains("Best candidates"), "{out}");
}

/// A repair save with one `quirk`, on a fresh project (a person's retired
/// notes given first); the answer to it.
async fn repair_save_answer(dir: &TempDir, retired_by_person: &[&str], quirk: &str) -> String {
    use v2_lib::autorun::quirks::{retire_in, save_quirks, Quirk};
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    see_scripts(dir.path(), &case_7("#toast", "Saved").to_string());
    let (status, out) = route(
        &ctx(),
        Some(&client),
        "POST",
        "/autorun-script",
        &case_7("#toast", "Saved").to_string(),
        "1.0.0",
    )
    .await;
    assert_eq!(status, 200, "{out}");
    let mut list: Vec<Quirk> = Vec::new();
    for (i, t) in retired_by_person.iter().enumerate() {
        list.push(Quirk::new(t, "assistant", "autorun", 100 + i as u64));
    }
    v2_lib::autorun::quirks::ensure_ids(&mut list);
    let ids: Vec<String> = list.iter().map(|q| q.id.clone()).collect();
    for id in ids {
        retire_in(&mut list, &id, Some("wrong"), None, false, 500).unwrap();
    }
    save_quirks(dir.path(), "acme", "Web", &list).unwrap();
    let body = serde_json::json!({
        "scripts": case_7(".toast", "Saved"),
        "edits": [{ "case_id": 7, "steps": [2], "why": "the toast has no id, only a class", "quirk": quirk }],
    })
    .to_string();
    see_scripts(dir.path(), &body);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(load_script(dir.path(), 7).unwrap().is_some(), "the repaired script is saved");
    out
}

/// A note a person retired is refused with its own advice (ask them), not
/// the full list's "retire one and record it again".
#[tokio::test]
async fn a_repair_quirk_a_person_retired_has_no_retire_advice() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    let out = repair_save_answer(&dir, &["the toast is rendered into a portal"], "The toast is rendered into a portal").await;
    let first = out.lines().next().unwrap_or("");
    assert!(first.starts_with("quirk not recorded: \"The toast is rendered into a portal\" - a person retired this note"), "{out}");
    assert!(first.ends_with("ask them to restore it."), "{out}");
    assert!(!out.contains("Retire one and record it again"), "{out}");
}

/// A line over the length limit is refused with its own advice, and a
/// multi-line one is quoted by its first line only.
#[tokio::test]
async fn a_too_long_repair_quirk_has_no_retire_advice() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    let long = format!("the toast
{}", "x".repeat(400));
    let out = repair_save_answer(&dir, &[], &long).await;
    let first = out.lines().next().unwrap_or("");
    assert!(first.starts_with("quirk not recorded: \"the toast\" - "), "{out}");
    assert!(first.contains("at most 300 characters") && first.ends_with('.'), "{out}");
    assert!(!out.contains("Retire one and record it again"), "{out}");
}

// ----------------------------------------------------------- the dev gate
//
// Every route above runs through `route()`, which reads its own build's
// `dev_build()` - always true for this test binary, since `cargo test`
// compiles with debug assertions on. The release rule (a release build
// refuses outright) can only be proven through the guard's explicit
// `dev: bool` seam, exercised directly here.

/// Each route prefix belongs to its module: `/autorun-` and the accounts
/// routes to Auto Test, `/api-template` to API Templates, the two database
/// routes to Database Access; everything else is Core.
#[test]
fn each_route_prefix_belongs_to_its_module() {
    for path in ["/autorun-guide", "/autorun-anything-later", "/accounts", "/accounts-propose", "/test-file-save"] {
        assert_eq!(module_of_route(path), Some(Module::AutoRun), "{path}");
    }
    for path in ["/api-template-guide", "/api-templates", "/api-template-fixture-run"] {
        assert_eq!(module_of_route(path), Some(Module::ApiTemplates), "{path}");
    }
    for path in ["/db-lookup", "/db-query"] {
        assert_eq!(module_of_route(path), Some(Module::DbAccess), "{path}");
    }
    for path in ["/ping", "/guide", "/tools", "/test-cases", "/db-query-later", "/accountsx", "/test-file-save-later"] {
        assert_eq!(module_of_route(path), None, "{path}");
    }
}

/// Each guard prefix refuses with its own module's sentence while that
/// module is off, and lets the request through while it is on - whatever
/// the other modules are.
#[test]
fn each_guard_refuses_with_its_modules_sentence() {
    for (path, m, said) in [
        ("/autorun-guide", Module::AutoRun, "Auto Test is switched off in Modules"),
        ("/accounts", Module::AutoRun, "Auto Test is switched off in Modules"),
        ("/api-template-run", Module::ApiTemplates, "API Templates is switched off in Modules"),
        ("/db-query", Module::DbAccess, "Database Access is switched off in Modules"),
        ("/db-lookup", Module::DbAccess, "Database Access is switched off in Modules"),
    ] {
        let mut on: std::collections::BTreeSet<Module> = Module::ALL.into_iter().collect();
        assert!(module_guard_for(path, &on).is_none(), "{path}");
        on.remove(&m);
        assert_eq!(module_guard_for(path, &on), Some((404, said.to_string())), "{path}");
        assert!(module_guard_for(path, &[m].into_iter().collect()).is_none(), "{path}: only its own module counts");
    }
}

/// The guard is applied by PATH, once, before the router's match - so a
/// route added later is covered by the shape of its name rather than by
/// somebody remembering to repeat the check. Every Auto Test route is
/// refused outside a development build; nothing else is touched.
#[test]
fn the_guard_still_holds_for_every_new_route() {
    let autorun = [
        "/autorun-guide",
        "/autorun-script",
        "/autorun-page",
        "/autorun-network-wait",
        "/autorun-probe",
        "/autorun-try",
        "/autorun-discover-start",
        "/autorun-discover-action",
        "/autorun-discover-end",
        "/autorun-release",
        "/autorun-reset",
        "/autorun-discover-area",
        "/autorun-failures",
        "/autorun-quirk",
        "/autorun-quirk-retire",
        "/autorun-defect",
        "/autorun-order",
        "/autorun-component-save",
        "/autorun-component-retire",
    ];
    for path in autorun {
        let (status, body) =
            module_guard_for(path, &Default::default()).unwrap_or_else(|| panic!("{path} was not refused"));
        assert_eq!(status, 404, "{path}");
        assert_eq!(body, "Auto Test is switched off in Modules", "{path}");
        assert!(module_guard_for(path, &v2_lib::modules::Module::ALL.into_iter().collect()).is_none(), "{path} refused in a dev build");
    }
    for path in ["/ping", "/guide", "/test-cases", "/tools"] {
        assert!(module_guard_for(path, &Default::default()).is_none(), "{path} is not an Auto Test route");
    }
}

/// A component as the save route takes it.
fn component_body(why: Option<&str>) -> String {
    let mut body = serde_json::json!({
        "name": "Pick a date",
        "description": "picks a day in the calendar",
        "inputs": [{ "name": "day", "kind": "text", "description": "the day" }],
        "actions": [{ "kind": "click", "selector": { "role": "gridcell", "name": "{{day}}" } }],
    });
    if let Some(why) = why {
        body["why"] = serde_json::json!(why);
    }
    body.to_string()
}

#[tokio::test]
async fn a_component_saved_with_no_discovery_going_is_refused() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (status, out) =
        route(&ctx(), None, "POST", "/autorun-component-save", &component_body(Some("first")), "1.0.0").await;
    assert_eq!(status, 409, "{out}");
    assert!(out.contains("Try the component live in discovery first"), "{out}");
    // A body that is not a component says what one looks like.
    let (status, out) = route(&ctx(), None, "POST", "/autorun-component-save", "{\"name\": 5}", "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("\"inputs\""), "{out}");
    // The rules that need no discovery are checked first.
    let blank = component_body(None).replace("picks a day in the calendar", " ");
    let (status, out) = route(&ctx(), None, "POST", "/autorun-component-save", &blank, "1.0.0").await;
    assert_eq!((status, out.as_str()), (400, "Pick a date needs a description."));
    let files = v2_lib::autorun::components::load_components(dir.path(), "acme", "Web").unwrap();
    assert!(files.components.is_empty());
}

#[tokio::test]
async fn a_component_is_retired_only_when_no_script_uses_it() {
    use v2_lib::autorun::components::{find, load_components, put, Component};
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let c: Component = serde_json::from_str(&component_body(None)).unwrap();
    put(dir.path(), "acme", "Web", c).unwrap();
    let mut used = scripted(7);
    used.steps[0].actions.push(Action::UseComponent { component: "pick a date".into(), inputs: Default::default(), sensitive: false });
    save_scripts_atomically(dir.path(), &[used]).unwrap();
    let body = serde_json::json!({ "name": "Pick a date" }).to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-component-retire", &body, "1.0.0").await;
    assert_eq!((status, out.as_str()), (409, "Pick a date is used by case 7: change that script first."));
    assert!(find(&load_components(dir.path(), "acme", "Web").unwrap(), "Pick a date").is_some());

    save_scripts_atomically(dir.path(), &[scripted(7)]).unwrap();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-component-retire", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out, serde_json::json!({ "removed": "Pick a date" }).to_string());
    assert!(load_components(dir.path(), "acme", "Web").unwrap().components.is_empty());
    let (status, out) = route(&ctx(), None, "POST", "/autorun-component-retire", &body, "1.0.0").await;
    assert_eq!((status, out.as_str()), (404, "Pick a date is not saved in this project"));
    let (status, _) = route(&ctx(), None, "POST", "/autorun-component-retire", "{}", "1.0.0").await;
    assert_eq!(status, 400);
}

#[tokio::test]
async fn with_addresses_switched_off_a_bundle_with_a_navigate_is_refused_before_anything_else() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    v2_lib::autorun::nav::set_direct_urls(dir.path(), "acme", "Web", false).unwrap();
    let body = case_7("#toast", "Saved").to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert_eq!(out, format!("case 7: {}", v2_lib::autorun::nav::no_address(1)));
    assert!(load_script(dir.path(), 7).unwrap().is_none());
}

#[tokio::test]
async fn the_guide_says_a_run_starts_on_the_module_screen_only_while_addresses_are_off() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_, on) = route(&ctx(), None, "GET", "/autorun-guide", "", "1.0.0").await;
    assert!(!on.contains("## This project's runs start on the module screen"), "{on}");
    v2_lib::autorun::nav::set_direct_urls(dir.path(), "acme", "Web", false).unwrap();
    let (status, off) = route(&ctx(), None, "GET", "/autorun-guide", "", "1.0.0").await;
    assert_eq!(status, 200);
    assert!(off.contains("## This project's runs start on the module screen"), "{off}");
    assert!(!off.contains('\u{2014}'));
}

/// `cases` ties a quirk recorded on its own to steps that failed in their
/// case's newest run - a step that did not fail there is refused and
/// nothing is written - and a line a person retired is not brought back by
/// the assistant.
#[tokio::test]
async fn a_quirk_on_its_own_names_failed_steps_and_never_overrides_a_person() {
    use v2_lib::autorun::quirks::{save_quirks, update_quirks, retire_in, QuirkSource};
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let mut run: LocalRun = serde_json::from_value(serde_json::json!({
        "id": "run-1700000000000", "pbi_id": 1, "started_at": "1700000000000", "cases": [], "mode": "unattended"
    }))
    .unwrap();
    let mut case: CaseRecord = serde_json::from_value(serde_json::json!({
        "case_id": 7, "title": "case 7", "verdict": "", "note": "", "steps": [], "proposed": "Failed"
    }))
    .unwrap();
    case.steps.push(StepRecord { step_number: 1, outcomes: vec![ActionOutcome::passed("ok")], screenshot: None, downloads: vec![], tab: None, dialog: None, components: Vec::new(), duration_ms: None });
    case.steps.push(StepRecord {
        step_number: 2,
        outcomes: vec![ActionOutcome::failed("waited 5000ms: button \"Save\" not found")],
        screenshot: None,
        downloads: vec![],
        tab: None,
        dialog: None,
        components: Vec::new(), duration_ms: None,
    });
    run.cases.push(case);
    save_run(dir.path(), &run).unwrap();

    let wrong = serde_json::json!({ "text": "the save button loads late", "cases": [{ "case_id": 7, "steps": [1] }] }).to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-quirk", &wrong, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("case 7 step 1 did not fail"), "{out}");
    assert!(load_quirks(dir.path(), "acme", "Web").unwrap().is_empty());

    let right = serde_json::json!({ "text": "the save button loads late", "cases": [{ "case_id": 7, "steps": [2] }] }).to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-quirk", &right, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let quirks = load_quirks(dir.path(), "acme", "Web").unwrap();
    assert_eq!(quirks[0].sources, vec![QuirkSource { case_id: 7, steps: vec![2], class: Some("not_found".into()) }]);

    // The person retires it in the app; the assistant cannot bring it back.
    let id = quirks[0].id.clone();
    update_quirks(dir.path(), "acme", "Web", |l| retire_in(l, &id, Some("it was the network"), None, false, 5)).unwrap();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-quirk", &right, "1.0.0").await;
    assert_eq!((status, out.as_str()), (400, "a person retired this note (it was the network) - ask them to restore it"));

    // One the assistant retired itself comes back, with its old reason.
    save_quirks(dir.path(), "acme", "Web", &[]).unwrap();
    let body = serde_json::json!({ "text": "dates render as dd/mm" }).to_string();
    route(&ctx(), None, "POST", "/autorun-quirk", &body, "1.0.0").await;
    let id = load_quirks(dir.path(), "acme", "Web").unwrap()[0].id.clone();
    let retire = serde_json::json!({ "id": id, "reason": "the locale changed" }).to_string();
    route(&ctx(), None, "POST", "/autorun-quirk-retire", &retire, "1.0.0").await;
    let (status, out) = route(&ctx(), None, "POST", "/autorun-quirk", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(out.starts_with(&format!("{id} had been retired (\"the locale changed\")")), "{out}");
}

// ------------------------------------------------------- a script's area

/// Case 7 with an area, or without one.
fn case_7_in(area: Option<&str>, selector: &str) -> serde_json::Value {
    let mut sc = case_7(selector, "Saved");
    if let Some(a) = area {
        sc[0]["area"] = serde_json::json!(a);
    }
    sc
}

/// Two recorded areas under one module, for the bridge's project.
fn record_two_areas(root: &std::path::Path) {
    let nav: v2_lib::autorun::nav::NavFile = serde_json::from_value(serde_json::json!({
        "modules": [
            { "area": "Cycle Setup", "module": "PMS", "clicks": [{ "role": "link", "name": "Setup" }], "arrived": "/pms/setup", "recorded": "2026-10-01T10:00:00Z" },
            { "area": "Manage Cycle", "module": "PMS", "clicks": [{ "role": "link", "name": "Manage" }], "arrived": "/pms/manage", "recorded": "2026-10-01T10:00:00Z" }
        ]
    }))
    .unwrap();
    v2_lib::autorun::nav::save_nav(root, "acme", "Web", &nav).unwrap();
}

/// Review of Task 8, finding 1: where a case starts is part of the script.
/// A re-send that only moves it to another area is a change - refused
/// undeclared, counted as a repair once declared - never
/// "(unchanged)".
#[tokio::test]
async fn a_resend_that_only_changes_the_area_is_a_repair() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    record_two_areas(dir.path());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;

    let first = case_7_in(Some("Cycle Setup"), "#toast").to_string();
    see_scripts(dir.path(), &first);
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &first, "1.0.0").await;
    assert_eq!(status, 200, "{out}");

    let moved = case_7_in(Some("Manage Cycle"), "#toast").to_string();
    see_scripts(dir.path(), &moved);
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &moved, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("the area changed from \"Cycle Setup\" to \"Manage Cycle\" but was not declared"), "{out}");
    let on_disk = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!(on_disk.area.as_deref(), Some("Cycle Setup"));
    assert_eq!(on_disk.repairs, 0);

    let declared = serde_json::json!({
        "scripts": case_7_in(Some("Manage Cycle"), "#toast"),
        "edits": [{ "case_id": 7, "steps": [], "area": true, "why": "the case is about managing a cycle, not setting one up" }],
    })
    .to_string();
    see_scripts(dir.path(), &declared);
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &declared, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out.lines().next().unwrap(), "saved 1 script(s): case 7 (repaired)");
    let on_disk = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!(on_disk.area.as_deref(), Some("Manage Cycle"));
    assert_eq!(on_disk.repairs, 1);
}

/// Case 7 as a given saved account.
fn case_7_as(account: &str) -> serde_json::Value {
    let mut sc = case_7("#toast", "Saved");
    sc[0]["account"] = serde_json::json!(account);
    sc
}

/// Two saved accounts in a fresh environment of the temp root.
fn save_two_accounts(root: &std::path::Path) {
    use v2_lib::autorun::accounts::{save_accounts, Account};
    v2_lib::environments::load_or_init(root, None).unwrap();
    let acc = |k: &str| Account { key: k.into(), label: k.into(), username: format!("{k}-user"), password: "pw".into(), password_source: None };
    save_accounts(root, &[acc("hr_admin"), acc("hr_user")]).unwrap();
}

async fn post_as(dir: &TempDir, client: &AdoClient, body: String) -> (u16, String) {
    see_scripts(dir.path(), &body);
    route(&ctx(), Some(client), "POST", "/autorun-script", &body, "1.0.0").await
}

#[tokio::test]
async fn a_declared_account_change_by_a_writer_or_rewriter_is_saved() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    save_two_accounts(dir.path());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;

    let (status, out) = post_as(&dir, &client, case_7_as("hr_admin").to_string()).await;
    assert_eq!(status, 200, "{out}");

    let (status, out) = post_as(&dir, &client, case_7_as("hr_user").to_string()).await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("the account changed from \"hr_admin\" to \"hr_user\" but was not declared"), "{out}");
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().account.as_deref(), Some("hr_admin"));

    let declared = serde_json::json!({
        "scripts": case_7_as("hr_user"),
        "edits": [{ "case_id": 7, "steps": [], "account": true, "why": "the case is the approver's" }],
    })
    .to_string();
    let (status, out) = post_as(&dir, &client, declared).await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out.lines().next().unwrap(), "saved 1 script(s): case 7 (repaired)");
    let on_disk = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!(on_disk.account.as_deref(), Some("hr_user"));
    assert_eq!(on_disk.repairs, 1);
    assert_eq!(on_disk.last_repair.as_deref(), Some("the case is the approver's"));
}

#[tokio::test]
async fn a_declared_account_key_is_saved_trimmed_and_an_unreadable_file_is_said_without_a_path() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    save_two_accounts(dir.path());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let (status, out) = post_as(&dir, &client, case_7_as("hr_admin").to_string()).await;
    assert_eq!(status, 200, "{out}");

    let declared = serde_json::json!({
        "scripts": case_7_as(" hr_user "),
        "edits": [{ "case_id": 7, "steps": [], "account": true, "why": "the case is the approver's" }],
    })
    .to_string();
    let (status, out) = post_as(&dir, &client, declared.clone()).await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().account.as_deref(), Some("hr_user"));

    // Break the accounts file: the refusal names the case and no path.
    let path = v2_lib::autorun::accounts::accounts_path_for(dir.path(), &v2_lib::environments::active_id(dir.path()).unwrap());
    std::fs::write(&path, "{ not json").unwrap();
    let back = serde_json::json!({
        "scripts": case_7_as("hr_admin"),
        "edits": [{ "case_id": 7, "steps": [], "account": true, "why": "back again" }],
    })
    .to_string();
    let (status, out) = post_as(&dir, &client, back).await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("case 7: the saved accounts could not be read - "), "{out}");
    assert!(!out.contains(&path.to_string_lossy().to_string()) && !out.contains("accounts\\") , "{out}");
}

#[tokio::test]
async fn a_declared_change_to_an_unsaved_account_is_refused() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    save_two_accounts(dir.path());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let (status, out) = post_as(&dir, &client, case_7_as("hr_admin").to_string()).await;
    assert_eq!(status, 200, "{out}");

    let declared = serde_json::json!({
        "scripts": case_7_as("ghost"),
        "edits": [{ "case_id": 7, "steps": [], "account": true, "why": "the case is the approver's" }],
    })
    .to_string();
    let (status, out) = post_as(&dir, &client, declared).await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("there is no saved account \"ghost\""), "{out}");
    let on_disk = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!(on_disk.account.as_deref(), Some("hr_admin"));
    assert_eq!(on_disk.repairs, 0);
}

#[tokio::test]
async fn a_declared_account_change_that_changes_nothing_is_refused_by_the_save() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    save_two_accounts(dir.path());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let (status, out) = post_as(&dir, &client, case_7_as("hr_admin").to_string()).await;
    assert_eq!(status, 200, "{out}");

    let declared = serde_json::json!({
        "scripts": case_7_as("hr_admin"),
        "edits": [{ "case_id": 7, "steps": [], "account": true, "why": "the case is the approver's" }],
    })
    .to_string();
    let (status, out) = post_as(&dir, &client, declared).await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("the account was declared but not changed"), "{out}");
}

/// A repair to a step that leaves `area` out does not erase the area the
/// saved script has: declaring the step is not declaring the area, so the
/// save is refused and the area stays on disk.
#[tokio::test]
async fn a_repair_that_leaves_the_area_out_does_not_erase_it() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    record_two_areas(dir.path());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;

    let first = case_7_in(Some("Manage Cycle"), "#toast").to_string();
    see_scripts(dir.path(), &first);
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &first, "1.0.0").await;
    assert_eq!(status, 200, "{out}");

    let forgot = serde_json::json!({
        "scripts": case_7_in(None, ".toast"),
        "edits": [edit_step_2("the toast has no id, only a class")],
    })
    .to_string();
    see_scripts(dir.path(), &forgot);
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &forgot, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("the area changed from \"Manage Cycle\" to the case's Module but was not declared"), "{out}");
    let on_disk = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!(on_disk.area.as_deref(), Some("Manage Cycle"));
    assert_eq!(on_disk.repairs, 0);

    // Sending the area back with the same repair is the repair alone.
    let kept = serde_json::json!({
        "scripts": case_7_in(Some("Manage Cycle"), ".toast"),
        "edits": [edit_step_2("the toast has no id, only a class")],
    })
    .to_string();
    see_scripts(dir.path(), &kept);
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &kept, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().area.as_deref(), Some("Manage Cycle"));
}

/// `get_accounts` says who holds each account that is held, as the asker
/// reads it, and a free account has no such key. Never a login or a
/// password (this environment is not a test one), never an id.
#[tokio::test]
async fn get_accounts_names_who_holds_each_account() {
    use v2_lib::ai_bridge::route_as;
    use v2_lib::autorun::accounts::{save_accounts, Account};
    use v2_lib::autorun::agents::{self, AgentHeaders};
    use v2_lib::autorun::lease::{self, Holder};
    use v2_lib::autorun::slots::SlotNo;
    use v2_lib::commands::autorun_slots as slots;
    const ID_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const ID_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let _agents = crate::serial::agents();
    let _root = crate::serial::autorun();
    let _leases = crate::serial::account_leases();
    let dir = TempDir::new();
    set_root(dir.path().to_path_buf());
    let account = |key: &str| Account {
        key: key.into(),
        label: format!("{key} label"),
        username: format!("{key}_login"),
        password: format!("{key}_secret"),
        password_source: None,
    };
    save_accounts(dir.path(), &[account("hr_admin"), account("hr_user"), account("batch"), account("free_one")]).unwrap();
    let env = v2_lib::environments::active_id(dir.path()).unwrap();

    agents::clear();
    slots::clear();
    let mut callers = Vec::new();
    for (id, at) in [(ID_A, 1_000), (ID_B, 2_000)] {
        let h = AgentHeaders { id: Some(id.to_string()), pid: Some(4242), client: Some("claude-code".into()), name: None };
        agents::note_call(&h.caller(), &h, at);
        callers.push(h.caller());
    }
    let b = callers[1].key().unwrap().clone();
    slots::bind(SlotNo(1), &b);
    let _by_b = lease::try_acquire(&env, "hr_admin", Holder::Browser { slot: 1 }).unwrap();
    let _by_run = lease::try_acquire(&env, "hr_user", Holder::Case { run: "run-1".into() }).unwrap();
    let _by_main = lease::try_acquire(&env, "batch", Holder::Browser { slot: 0 }).unwrap();

    let read = |caller: &v2_lib::autorun::agents::Caller| {
        let caller = caller.clone();
        async move {
            let (status, body) = route_as(&caller, &ctx(), None, "GET", "/accounts", "", "1.0.0").await;
            assert_eq!(status, 200, "{body}");
            let v: serde_json::Value = serde_json::from_str(&body).unwrap();
            (v, body)
        }
    };
    let held_by = |v: &serde_json::Value, key: &str| -> Option<String> {
        let one = v["accounts"].as_array().unwrap().iter().find(|a| a["key"] == key).unwrap_or_else(|| panic!("{key} is missing: {v}"));
        one.get("in_use_by").map(|w| w.as_str().unwrap().to_string())
    };

    // The default caller (the person, an older proxy) is main's.
    let (v, body) = read(&v2_lib::autorun::agents::Caller::Default).await;
    assert_eq!(held_by(&v, "hr_admin").as_deref(), Some("Assistant 2's browser"), "{body}");
    assert_eq!(held_by(&v, "hr_user").as_deref(), Some("an unattended run"), "{body}");
    assert_eq!(held_by(&v, "batch").as_deref(), Some("your browser"), "{body}");
    assert_eq!(held_by(&v, "free_one"), None, "{body}");
    assert!(v["accounts"].as_array().unwrap().iter().find(|a| a["key"] == "free_one").unwrap().get("in_use_by").is_none());
    // (The accounts list names each login, as it always did; a password only in a test environment.)
    assert!(!body.contains("_secret"), "a password leaked: {body}");
    for a in v["accounts"].as_array().unwrap() {
        if let Some(by) = a.get("in_use_by") {
            assert!(!by.as_str().unwrap().contains("_login"), "a login in in_use_by: {body}");
        }
    }
    assert!(!body.contains(ID_A) && !body.contains(ID_B), "an agent id leaked: {body}");

    // The assistant that holds hr_admin is told it is its own; main's
    // holder is named by label once it is bound to an assistant.
    let (v, body) = read(&callers[1]).await;
    assert_eq!(held_by(&v, "hr_admin").as_deref(), Some("your browser"), "{body}");
    assert_eq!(held_by(&v, "batch").as_deref(), Some("the main Auto Test browser"), "{body}");
    slots::bind(SlotNo::MAIN, callers[0].key().unwrap());
    let (v, body) = read(&callers[1]).await;
    assert_eq!(held_by(&v, "batch").as_deref(), Some("Assistant 1's browser"), "{body}");
    assert_eq!(held_by(&v, "hr_user").as_deref(), Some("an unattended run"), "{body}");

    agents::clear();
    slots::clear();
}

/// `get_accounts` carries the project's Test files: by name and human size,
/// and nothing else - no path, no date. With no project open there is no
/// folder to read, and a note says so in their place; the accounts still
/// come. Gated with the other Auto Test routes.
#[tokio::test]
async fn get_accounts_gives_the_test_files_by_name_and_size_only() {
    use v2_lib::ai_bridge::TEST_FILES_NEED_A_PROJECT;
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let folder = v2_lib::test_files::folder(dir.path(), "acme", "Web");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("appraisal.pdf"), vec![0u8; 1536]).unwrap();
    std::fs::write(folder.join("note.txt"), b"hello").unwrap();

    let (status, body) = route(&ctx(), None, "GET", "/accounts", "", "1.0.0").await;
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(
        v["test_files"],
        serde_json::json!([
            { "name": "appraisal.pdf", "size": "1.5 KB" },
            { "name": "note.txt", "size": "5 bytes" },
        ])
    );
    assert!(v.get("test_files_note").is_none(), "{body}");
    let shown = folder.display().to_string();
    assert!(!body.contains(&shown) && !body.contains("modified"), "{body}");

    // No project open: there is no Test files folder to read.
    let (status, body) = route(&BridgeContext::default(), None, "GET", "/accounts", "", "1.0.0").await;
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert!(v.get("test_files").is_none(), "{body}");
    assert_eq!(v["test_files_note"], TEST_FILES_NEED_A_PROJECT);
    assert!(v["accounts"].is_array(), "{body}");

    // The old route is gone.
    let (status, _) = route(&ctx(), None, "GET", "/autorun-test-files", "", "1.0.0").await;
    assert_eq!(status, 404);

    // Accounts that cannot be read do not take the Test files with them: the
    // files still come, with why the accounts did not.
    let env = v2_lib::environments::active(dir.path()).unwrap();
    let accounts = v2_lib::autorun::accounts::accounts_path_for(dir.path(), &env.id);
    std::fs::create_dir_all(accounts.parent().unwrap()).unwrap();
    std::fs::write(&accounts, "not json").unwrap();
    let (status, body) = route(&ctx(), None, "GET", "/accounts", "", "1.0.0").await;
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["test_files"].as_array().map(Vec::len), Some(2), "{body}");
    assert!(v["accounts_note"].as_str().unwrap().contains("accounts file is not readable"), "{body}");
    assert!(v.get("accounts").is_none(), "{body}");
    // Neither readable: the accounts' failure, as before.
    let (status, body) = route(&BridgeContext::default(), None, "GET", "/accounts", "", "1.0.0").await;
    assert_eq!(status, 500, "{body}");
}

/// "The active environment" names its database as a person reads it - the
/// label, and `<database> on <server>` - and never the login.
#[tokio::test]
async fn the_active_environment_names_its_database_and_never_its_login() {
    use v2_lib::db::{credentials::databases, MemoryStore, SecretStore};
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let env = v2_lib::environments::active(dir.path()).unwrap();
    let store: std::sync::Arc<dyn SecretStore> = std::sync::Arc::new(MemoryStore::default());
    let db = databases(store.as_ref()).into_iter().find(|d| d.id == env.db_id).expect("the default database");
    assert!(!db.user.is_empty() && !db.server.is_empty() && !db.database.is_empty());

    let context = BridgeContext { db_secrets: Some(store), ..ctx() };
    let (status, body) = route(&context, None, "GET", "/autorun-guide", "", "1.0.0").await;
    assert_eq!(status, 200);
    let section = body.split("## The active environment").nth(1).expect("the section");
    assert!(section.contains(&format!("\"{}\"", db.label)), "{section}");
    assert!(section.contains(&format!("{} on {}", db.database, db.server)), "{section}");
    assert!(!body.contains(&db.user), "the login's user never reaches the guide");
    assert!(!section.to_lowercase().contains("password=") && !section.contains("Server="), "{section}");
}

/// No database, no site address: the section says so rather than leaving
/// the assistant to guess.
#[test]
fn the_active_environment_says_when_it_has_no_database_or_address() {
    use v2_lib::autorun::guide::active_environment_section;
    let env = v2_lib::environments::Environment {
        id: "env-0000000a".into(),
        name: "Scratch".into(),
        start_url: String::new(),
        allowed_origins: vec![],
        db_id: String::new(),
        test_environment: false,
        test_prefix: "AUTOTEST".into(),
        db_auto_approve: false,
        password_expiry_query: String::new(),
        active_session_query: String::new(),
        reset_expired_passwords: false,
        account_lookup: Default::default(),
        seeder: Default::default(),
    };
    let text = active_environment_section(&env, None);
    assert!(text.contains("\"Scratch\""), "{text}");
    assert!(text.contains("It has no database set."), "{text}");
    assert!(text.contains("It has no site address yet:"), "{text}");
    assert!(text.contains("any other project cannot sign in"), "{text}");
}

/// An environment whose database id names one the app no longer knows says
/// so, rather than that it never had one.
#[test]
fn the_active_environment_says_when_its_database_is_gone() {
    use v2_lib::autorun::guide::active_environment_section;
    let env = v2_lib::environments::Environment {
        id: "env-0000000b".into(),
        name: "Scratch".into(),
        start_url: "https://hr.example.internal/".into(),
        allowed_origins: vec![],
        db_id: "removed-db".into(),
        test_environment: false,
        test_prefix: "AUTOTEST".into(),
        db_auto_approve: false,
        password_expiry_query: String::new(),
        active_session_query: String::new(),
        reset_expired_passwords: false,
        account_lookup: Default::default(),
        seeder: Default::default(),
    };
    let text = active_environment_section(&env, None);
    assert!(text.contains("Its database is not set up any more."), "{text}");
    assert!(!text.contains("It has no database set."), "{text}");
}

/// Every save stamps the script with when it was saved.
#[tokio::test]
async fn a_saved_script_records_when_it_was_saved() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    see_scripts(dir.path(), &case_7("#toast", "Saved").to_string());
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &case_7("#toast", "Saved").to_string(), "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let saved_at = load_script(dir.path(), 7).unwrap().unwrap().saved_at.expect("no saved_at");
    // UTC, to the second: 2026-10-05T09:35:09Z
    assert_eq!(saved_at.len(), 20, "{saved_at}");
    assert!(saved_at.ends_with('Z') && saved_at.as_bytes()[10] == b'T', "{saved_at}");
}

/// The case's step 2 dropped its expected result after the script was
/// saved. A repair that follows it, step 2 no longer checking the toast, is
/// accepted, declared and counted, like any repair that drops a check.
#[tokio::test]
async fn a_repair_may_follow_what_the_case_itself_changed() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    see_scripts(dir.path(), &case_7("#toast", "Saved").to_string());
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &case_7("#toast", "Saved").to_string(), "1.0.0").await;
    assert_eq!(status, 200, "{out}");

    let (_changed, client) = client_with_cases(&[(7, "Save a rating", &["", ""])]).await;
    let following = serde_json::json!({
        "scripts": [{
            "case_id": 7,
            "title": "Save a rating",
            "steps": [
                { "step_number": 1, "actions": [{ "kind": "navigate", "url": "https://app.example/ratings" }] },
                { "step_number": 2, "actions": [{ "kind": "click", "selector": "#save" }] }
            ]
        }],
        "edits": [edit_step_2_giving_up_the_toast("the case no longer expects a toast at step 2")],
    })
    .to_string();
    see_scripts(dir.path(), &following);
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &following, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out.lines().next().unwrap(), "saved 1 script(s): case 7 (repaired)");
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().repairs, 1);
}

/// A check given up and replaced by another kind: the record and the report line say what took its
/// place. One given up with nothing added has no `replaced_by` in its JSON.
#[tokio::test]
async fn a_given_up_check_records_what_replaced_it() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    see_scripts(dir.path(), &case_7("#toast", "Saved").to_string());
    let (status, out) =
        route(&ctx(), Some(&client), "POST", "/autorun-script", &case_7("#toast", "Saved").to_string(), "1.0.0").await;
    assert_eq!(status, 200, "{out}");

    let (_changed, client) = client_with_cases(&[(7, "Save a rating", &["", ""])]).await;
    let swapped = |actions: serde_json::Value, given: &str| {
        serde_json::json!({
            "scripts": [{
                "case_id": 7,
                "title": "Save a rating",
                "steps": [
                    { "step_number": 1, "actions": [{ "kind": "navigate", "url": "https://app.example/ratings" }] },
                    { "step_number": 2, "actions": actions }
                ]
            }],
            "edits": [{ "case_id": 7, "steps": [2], "why": "the toast is gone, the panel shows it now",
                "gives_up": [{ "step": 2, "kind": given, "why": "the toast is gone, the panel shows it now" }] }],
        })
        .to_string()
    };
    let body = swapped(serde_json::json!([
        { "kind": "click", "selector": "#save" },
        { "kind": "expect_visible", "selector": "#toast" }
    ]), "expect_contains_text");
    see_scripts(dir.path(), &body);
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(out.contains("check given up: step 2 expect_contains_text - the toast is gone, the panel shows it now (replaced by expect_visible)."), "{out}");
    let on_disk = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!(on_disk.given_up[0].replaced_by, vec!["expect_visible".to_string()]);
    assert!(serde_json::to_string(&on_disk.given_up[0]).unwrap().contains("replaced_by"));

    // Nothing added: no replaced_by in the JSON, and the line is the old one.
    let body = swapped(serde_json::json!([{ "kind": "click", "selector": "#save" }]), "expect_visible");
    see_scripts(dir.path(), &body);
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(!out.contains("replaced by"), "{out}");
    let on_disk = load_script(dir.path(), 7).unwrap().unwrap();
    assert!(on_disk.given_up.last().unwrap().replaced_by.is_empty());
    assert!(!serde_json::to_string(on_disk.given_up.last().unwrap()).unwrap().contains("replaced_by"));
}

/// Marks affect order, not safety: an assistant marking a saved script
/// needs no "edits", does not add to the repair count, and the save says the
/// marks changed. A re-send with the same marks is unchanged again, and
/// one that leaves them out drops them.
#[tokio::test]
async fn marking_a_saved_script_is_no_repair() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let send = |body: serde_json::Value| {
        let client = &client;
        async move { route(&ctx(), Some(client), "POST", "/autorun-script", &body.to_string(), "1.0.0").await }
    };

    see_scripts(dir.path(), &case_7("#toast", "Saved").to_string());
    assert_eq!(send(case_7("#toast", "Saved")).await.0, 200);
    let mut marked = case_7("#toast", "Saved");
    marked[0]["changes"] = serde_json::json!(["cycle published"]);
    marked[0]["needs_unchanged"] = serde_json::json!(["cycle published"]);

    assert_eq!(send(marked.clone()).await, (200, "saved 1 script(s): case 7 (marks updated)".to_string()));
    let on_disk = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!(on_disk.repairs, 0, "marking is not a repair");
    assert_eq!(on_disk.changes, vec!["cycle published".to_string()]);
    assert_eq!(on_disk.needs_unchanged, vec!["cycle published".to_string()]);

    assert_eq!(send(marked).await, (200, "saved 1 script(s): case 7 (unchanged)".to_string()));
    assert_eq!(send(case_7("#toast", "Saved")).await, (200, "saved 1 script(s): case 7 (marks updated)".to_string()));
    let on_disk = load_script(dir.path(), 7).unwrap().unwrap();
    assert!(on_disk.changes.is_empty() && on_disk.needs_unchanged.is_empty());
    assert_eq!(on_disk.repairs, 0);
}

/// The assistant's save takes `needs_state` like the other marks: saved as
/// sent, no repair, and the save says the marks changed.
#[tokio::test]
async fn the_assistant_saves_settings_as_marks() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let send = |body: serde_json::Value| {
        let client = &client;
        async move { route(&ctx(), Some(client), "POST", "/autorun-script", &body.to_string(), "1.0.0").await }
    };
    see_scripts(dir.path(), &case_7("#toast", "Saved").to_string());
    assert_eq!(send(case_7("#toast", "Saved")).await.0, 200);
    let mut marked = case_7("#toast", "Saved");
    marked[0]["needs_state"] = serde_json::json!({ "Approval workflow": "ON" });
    assert_eq!(send(marked.clone()).await, (200, "saved 1 script(s): case 7 (marks updated)".to_string()));
    let on_disk = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!(on_disk.repairs, 0);
    assert_eq!(on_disk.needs_state.get("Approval workflow").map(String::as_str), Some("ON"));
    assert_eq!(send(marked).await, (200, "saved 1 script(s): case 7 (unchanged)".to_string()));
}

// ------------------------------------------------------------ Auto Test's own order

/// A signed-in client whose PBI `pbi` is tested by `cases`: the PBI read
/// with its relations, then the batch read of those cases. The only two
/// requests `/autorun-order` makes, both reads.
async fn client_with_pbi(pbi: i32, cases: &[i32]) -> (MockServer, AdoClient) {
    let server = MockServer::start().await;
    let relations: Vec<serde_json::Value> = cases
        .iter()
        .map(|id| {
            serde_json::json!({
                "rel": "Microsoft.VSTS.Common.TestedBy-Forward",
                "url": format!("https://dev.azure.com/acme/_apis/wit/workItems/{id}"),
            })
        })
        .collect();
    Mock::given(wm_method("GET"))
        .and(wm_path(format!("/acme/_apis/wit/workitems/{pbi}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "id": pbi, "relations": relations })))
        .mount(&server)
        .await;
    let value: Vec<serde_json::Value> = cases
        .iter()
        .map(|id| serde_json::json!({ "id": id, "fields": { "System.Title": format!("Case {id}") } }))
        .collect();
    Mock::given(wm_method("GET"))
        .and(wm_path("/acme/_apis/wit/workitems"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "value": value })))
        .mount(&server)
        .await;
    let client = AdoClient::with_base_urls("tok".into(), server.uri(), server.uri());
    (server, client)
}

fn scripted(case_id: i32) -> CaseScript {
    CaseScript {
        case_id,
        title: format!("Case {case_id}"),
        account: None,
        area: None,
        steps: vec![v2_lib::autorun::StepScript {
            step_number: 1,
            actions: vec![Action::Navigate { url: "https://app.example/".into() }],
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

/// `set_autorun_order` saves Auto Test's own order for the PBI, and names
/// every listed case that has no saved script.
#[tokio::test]
async fn an_order_is_saved_for_the_pbi_with_a_warning_for_each_case_with_no_script() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    v2_lib::autorun::store::save_script(dir.path(), &scripted(501)).unwrap();
    v2_lib::autorun::store::save_script(dir.path(), &scripted(502)).unwrap();
    let (_server, client) = client_with_pbi(100, &[501, 502, 503, 504]).await;

    let body = serde_json::json!({ "pbi_id": 100, "case_ids": [503, 502, 501, 504] }).to_string();
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-order", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines,
        vec![
            "saved Auto Test's order for PBI 100: 503, 502, 501, 504",
            v2_lib::ai_bridge::ORDER_REPLACED,
            "case 503 has no saved script",
            "case 504 has no saved script",
        ]
    );
    assert_eq!(v2_lib::autorun::store::load_order(dir.path(), 100), Some(vec![503, 502, 501, 504]));

    // Every case scripted: no warning. The answer says it replaced the
    // PBI's whole order.
    let body = serde_json::json!({ "pbi_id": 100, "case_ids": [502, 501] }).to_string();
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-order", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out, format!("saved Auto Test's order for PBI 100: 502, 501\n{}", v2_lib::ai_bridge::ORDER_REPLACED));
    assert!(out.contains("replaced the PBI's whole Auto Test order") && out.contains("mode: \"append\""), "{out}");
    assert_eq!(v2_lib::autorun::store::load_order(dir.path(), 100), Some(vec![502, 501]));
}

/// `mode: "append"` keeps the saved order's other cases after the listed
/// ones, as they were, and says so; an unknown mode is refused.
#[tokio::test]
async fn an_appended_order_keeps_the_rest_of_the_saved_one() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    for id in [501, 502, 503, 504] {
        v2_lib::autorun::store::save_script(dir.path(), &scripted(id)).unwrap();
    }
    let (_server, client) = client_with_pbi(100, &[501, 502, 503, 504]).await;
    v2_lib::autorun::store::save_order(dir.path(), 100, &[501, 502, 503, 504]).unwrap();

    let body = serde_json::json!({ "pbi_id": 100, "case_ids": [504, 502], "mode": "append" }).to_string();
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-order", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(
        out,
        "saved Auto Test's order for PBI 100: 504, 502\nAppended: the saved order's other cases run after these, as they were: 501, 503"
    );
    assert_eq!(v2_lib::autorun::store::load_order(dir.path(), 100), Some(vec![504, 502, 501, 503]));

    let body = serde_json::json!({ "pbi_id": 100, "case_ids": [501], "mode": "merge" }).to_string();
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-order", &body, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.starts_with("mode \"merge\" is not one"), "{out}");
    assert_eq!(v2_lib::autorun::store::load_order(dir.path(), 100), Some(vec![504, 502, 501, 503]));
    assert_eq!(v2_lib::autorun::store::append_order(&[1, 2, 3], &[3, 9]), vec![3, 9, 1, 2]);
}

/// An id the PBI is not tested by is refused, each one by name, and
/// nothing is saved.
#[tokio::test]
async fn an_order_naming_a_case_not_in_the_pbi_is_refused() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_pbi(100, &[501, 502]).await;

    let body = serde_json::json!({ "pbi_id": 100, "case_ids": [501, 999, 502, 998] }).to_string();
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-order", &body, "1.0.0").await;
    assert_eq!(
        (status, out.as_str()),
        (400, "case 999 is not in PBI 100; case 998 is not in PBI 100")
    );
    assert_eq!(v2_lib::autorun::store::load_order(dir.path(), 100), None);
}

/// A body that is not an order is refused before anything is read.
#[tokio::test]
async fn an_order_that_is_not_one_is_refused() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_pbi(100, &[501, 502]).await;
    let send = |body: serde_json::Value| {
        let client = &client;
        async move { route(&ctx(), Some(client), "POST", "/autorun-order", &body.to_string(), "1.0.0").await }
    };

    let (status, out) = send(serde_json::json!({ "pbi_id": 100, "case_ids": [] })).await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("case_ids is empty"), "{out}");
    let (status, out) = send(serde_json::json!({ "pbi_id": 100, "case_ids": [501, 502, 501] })).await;
    assert_eq!((status, out.as_str()), (400, "case 501 is listed twice"));
    let (status, out) = send(serde_json::json!({ "case_ids": [501] })).await;
    assert_eq!(status, 400, "{out}");
    assert!(out.starts_with("pbi_id is missing and no suite is current"), "{out}");
    let (status, out) = send(serde_json::json!({ "pbi_id": "x", "case_ids": [501] })).await;
    assert_eq!(status, 400, "{out}");
    assert!(out.starts_with("that is not an order"), "{out}");
    assert_eq!(v2_lib::autorun::store::load_order(dir.path(), 100), None);
}

/// The PBI's cases come from Azure DevOps, so the order needs a signed-in
/// app.
#[tokio::test]
async fn an_order_needs_a_signed_in_app() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let body = serde_json::json!({ "pbi_id": 100, "case_ids": [501] }).to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-order", &body, "1.0.0").await;
    assert_eq!((status, out.as_str()), (503, "sign in to Test Case Manager first"));
    assert_eq!(v2_lib::autorun::store::load_order(dir.path(), 100), None);
}

/// The live app as a save sees it: what the scripts in `body` use,
/// recorded as seen (`common::see_scripts`).
fn see_scripts(root: &std::path::Path, body: &str) {
    let c = ctx();
    crate::common::see_scripts(root, &c.org, &c.project, body);
}

/// The sentence a save refuses an unseen locator with, which the action
/// `kind` names: with what that use needs (`seen_check::wants`).
fn never_seen_as(step: i32, what: &str, kind: &str) -> String {
    format!(
        "Step {step}: {what} was never seen on the live app; {} Find it on the page first with probe_autorun_locator or discover_autorun_actions, then save again.",
        v2_lib::autorun::seen_check::wants(kind, false, false, false)
    )
}

/// [`never_seen_as`] for the fixture's click on `#save` and its
/// `expect_contains_text` on `.toast`, or any other click.
fn never_seen(step: i32, what: &str) -> String {
    never_seen_as(step, what, if what == ".toast" { "expect_contains_text" } else { "click" })
}

/// A new script is checked in full against the discovery map: a locator
/// the app never saw on the live page refuses the whole save.
#[tokio::test]
async fn a_new_script_with_an_unseen_locator_is_refused_and_nothing_is_written() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    // The page and the toast were seen; the Save button never was.
    let body = case_7("#toast", "Saved").to_string();
    see_scripts(dir.path(), &case_7("#toast", "Saved").to_string().replace("#save", "#toast"));

    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!((status, out), (400, never_seen(2, "#save")));
    assert_eq!(load_script(dir.path(), 7).unwrap(), None);
}

/// Saving a script again word for word is not checked: it was checked
/// when it was first saved, and what the map holds now does not undo that.
#[tokio::test]
async fn an_unchanged_resave_is_not_checked() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let body = case_7("#toast", "Saved").to_string();
    see_scripts(dir.path(), &body);
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");

    v2_lib::autorun::discovery_map::forget_area(dir.path(), "acme", "Web", "").unwrap();
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(out.contains("case 7 (unchanged)"), "{out}");
}

/// A repair is checked only at the steps it declares: step 1's page is no
/// longer in the map, and that is not the repair's concern.
#[tokio::test]
async fn a_repair_checks_only_its_declared_steps() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let first = case_7("#toast", "Saved").to_string();
    see_scripts(dir.path(), &first);
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &first, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    v2_lib::autorun::discovery_map::forget_area(dir.path(), "acme", "Web", "").unwrap();

    let repair = |selector: &str| {
        serde_json::json!({ "scripts": case_7(selector, "Saved"), "edits": [edit_step_2("the toast moved")] })
            .to_string()
    };
    // Step 2's new toast was never seen.
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &repair(".toast"), "1.0.0").await;
    assert_eq!((status, out), (400, format!("{}\n{}", never_seen(2, "#save"), never_seen(2, ".toast"))));
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().repairs, 0);

    // Step 2's locators seen; step 1's unseen page is not looked at.
    see_scripts(
        dir.path(),
        &serde_json::json!([{ "case_id": 7, "title": "x", "steps": [{ "step_number": 2, "actions": [
            { "kind": "click", "selector": "#save" },
            { "kind": "expect_visible", "selector": ".toast" }
        ]}]}])
        .to_string(),
    );
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &repair(".toast"), "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().repairs, 1);
}

/// A map that cannot be read refuses the save with why: the check cannot
/// be made, and a save it was not made on is not a save it passed.
#[tokio::test]
async fn an_unreadable_map_refuses_the_save() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let path = v2_lib::autorun::discovery_map::map_path(dir.path(), "acme", "Web");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "{ not a map").unwrap();

    let body = case_7("#toast", "Saved").to_string();
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    let file = v2_lib::autorun::discovery_map::map_file_name("acme", "Web");
    assert!(out.contains(&format!("The discovery map {file} is damaged")), "{out}");
    assert!(out.contains("Reset map"), "the refusal gives the person no way out: {out}");
    assert!(!out.contains(&dir.path().to_string_lossy().to_string()), "a full path reached the assistant: {out}");
    assert_eq!(load_script(dir.path(), 7).unwrap(), None);
}

/// "Edit a row" saved in the test project: click the row the script names.
fn put_edit_a_row(root: &std::path::Path) {
    let c: v2_lib::autorun::components::Component = serde_json::from_value(serde_json::json!({
        "name": "Edit a row", "description": "d", "version": 1,
        "inputs": [{ "name": "row", "kind": "target", "description": "" }],
        "actions": [{ "kind": "click", "selector": { "input": "row" } }]
    }))
    .unwrap();
    v2_lib::autorun::components::put(root, "acme", "Web", c).unwrap();
}

/// A script that uses a component saves once the component is in the
/// project and the row it is given was seen; before that, each is refused.
#[tokio::test]
async fn a_script_using_a_component_saves() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Edit a request", &[""])]).await;
    let body = serde_json::json!([{
        "case_id": 7,
        "title": "Edit a request",
        "steps": [{ "step_number": 1, "actions": [
            { "kind": "use_component", "component": "Edit a row", "inputs": { "row": { "role": "row", "name": "Alpha" } } }
        ]}]
    }])
    .to_string();

    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!((status, out.as_str()), (400, "Step 1: Edit a row is not saved in this project"));

    put_edit_a_row(dir.path());
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!((status, out), (400, never_seen(1, "row \"Alpha\"")));
    assert_eq!(load_script(dir.path(), 7).unwrap(), None);

    let row: v2_lib::browser::locator::Target =
        serde_json::from_value(serde_json::json!({ "role": "row", "name": "Alpha" })).unwrap();
    v2_lib::autorun::discovery_map::record_matched(dir.path(), "acme", "Web", None, "/", &row, v2_lib::autorun::sessions::now_ms()).unwrap();
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(load_script(dir.path(), 7).unwrap().is_some());
}

/// Backlog 42: a save made while a discovery goes on reads what that
/// discovery carried from the area it left (`DiscoveryState::carried`), and
/// nothing is written to the saved map: without the carried set the same
/// script is refused, and so it is once the discovery has ended.
#[tokio::test]
async fn a_save_during_a_discovery_reads_what_it_carried_from_the_area_it_left() {
    use v2_lib::autorun::discovery_map::{carry_seen, keep_carried, load_map};
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Edit a request", &[""])]).await;
    record_two_areas(dir.path());
    let row: v2_lib::browser::locator::Target =
        serde_json::from_value(serde_json::json!({ "role": "row", "name": "Alpha" })).unwrap();
    let now = v2_lib::autorun::sessions::now_ms();
    // Seen while the discovery stood in "My Assessments".
    v2_lib::autorun::discovery_map::record_matched(dir.path(), "acme", "Web", Some("My Assessments"), "/a", &row, now).unwrap();
    let body = serde_json::json!([{
        "case_id": 7,
        "title": "Edit a request",
        "area": "Manage Cycle",
        "steps": [{ "step_number": 1, "actions": [
            { "kind": "click", "selector": { "role": "row", "name": "Alpha" } }
        ]}]
    }])
    .to_string();
    let saved = load_map(dir.path(), "acme", "Web").unwrap();
    let mut carried = vec![];
    keep_carried(&mut carried, carry_seen(&saved, "My Assessments", "Manage Cycle", now - 1).expect("something to carry"));

    // The discovery has ended (nothing carried): area "Manage Cycle" has not seen the row.
    let (status, out) =
        v2_lib::ai_bridge::save_autorun_scripts_carrying(&ctx(), Some(&client), &body, None, vec![]).await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("never seen"), "{out}");
    assert_eq!(load_script(dir.path(), 7).unwrap(), None);

    // While it goes on, the carried set vouches for it.
    let (status, out) =
        v2_lib::ai_bridge::save_autorun_scripts_carrying(&ctx(), Some(&client), &body, None, carried).await;
    assert_eq!(status, 200, "{out}");
    assert!(load_script(dir.path(), 7).unwrap().is_some());
    assert!(
        !load_map(dir.path(), "acme", "Web").unwrap().areas.iter().any(|a| a.area == "Manage Cycle"),
        "the carried area reached the saved map"
    );
}

/// A failed try names its picture by the full path of a file that is there,
/// never by the bare name: an assistant given only a name searched the
/// whole disk for it.
#[tokio::test]
async fn a_try_answer_names_the_picture_by_a_path_that_exists() {
    let dir = TempDir::new();
    let mut account = None;
    let mut lease = v2_lib::autorun::lease::Held::supervised();
    // A page that cannot find the button and can take a picture.
    let page = crate::common::FakePage { found: 0, ..Default::default() };
    let mut d = crate::common::ScriptedDriver::new(move |method, params| match method {
        "Page.captureScreenshot" => Ok(serde_json::json!({ "data": "/9j/4AAQ" })),
        _ => page.answer(method, params),
    });
    let (status, text) = try_in(&mut d, &mut account, &mut lease, dir.path(), "acme", "Web", 7, &click_save()).await;
    assert_eq!(status, 200, "{text}");
    let at = text.find("(picture: ").unwrap_or_else(|| panic!("no picture in {text}")) + "(picture: ".len();
    let named = text[at..].trim_end_matches(')');
    let path = std::path::Path::new(named);
    assert!(path.is_absolute(), "{named}");
    assert!(path.is_file(), "{named}");
    assert_eq!(path.parent().unwrap(), dir.path().join("shots"), "{named}");
}

/// The assistant's save checks every step of a new script, so it stamps
/// the project and vouches: a locator it saved counts as seen in its area
/// after the map has let it go. A save from the editor takes that back.
#[tokio::test]
async fn a_bridge_saved_script_vouches_for_its_locators() {
    use v2_lib::autorun::discovery_map::{forget_area, record_seen};
    use v2_lib::autorun::seen_check::{check_seen, load_checked_map};
    use v2_lib::browser::locator::{LocatorStep, Target};
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(201, "Publish a rating", &[""])]).await;
    let publish = LocatorStep { role: Some("button".into()), name: Some("Publish".into()), ..LocatorStep::default() };
    v2_lib::autorun::nav::put_path(
        dir.path(),
        "acme",
        "Web",
        v2_lib::autorun::nav::ModulePath {
            area: "Ratings".to_string(),
            module: "Ratings".to_string(),
            clicks: vec![Target::from("#ratings")],
            arrived: "/ratings".to_string(),
            recorded: "2026-10-10T10:00:00Z".to_string(),
            start: String::new(),
            made_by: v2_lib::autorun::nav::MadeBy::Person,
            repaired_by_assistant: None,
            preferences: Default::default(),
            mode: None,
            variants: Vec::new(),
        },
    )
    .unwrap();
    let line = v2_lib::browser::snapshot::SnapLine {
        role: "button".into(),
        name: "Publish".into(),
        locator: Target::One(publish.clone()),
        required: false,
    };
    let now = v2_lib::autorun::sessions::now_ms();
    record_seen(dir.path(), "acme", "Web", Some("Ratings"), "/ratings", "Ratings", &[line], None, Some(now), now).unwrap();
    let script = |id: i32| {
        serde_json::json!({
            "case_id": id, "title": "Publish a rating", "area": "Ratings", "checked": false,
            "steps": [{ "step_number": 1, "actions": [{ "kind": "click", "selector": { "role": "button", "name": "Publish" } }] }]
        })
    };
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &serde_json::json!([script(201)]).to_string(), "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let saved = load_script(dir.path(), 201).unwrap().unwrap();
    assert_eq!((saved.organization.as_deref(), saved.project.as_deref(), saved.checked), (Some("acme"), Some("Web"), true));

    // The map lets the button go; the saved script still vouches for it.
    forget_area(dir.path(), "acme", "Web", "Ratings").unwrap();
    let another: CaseScript = serde_json::from_value(script(202)).unwrap();
    let map = load_checked_map(dir.path(), "acme", "Web").unwrap();
    let components = v2_lib::autorun::components::ComponentFile::default();
    assert_eq!(check_seen(&map, &components, &another, &[], None), Ok(()));

    // A person's save from the editor takes the vouching back.
    v2_lib::commands::autorun::save_script_from_editor(dir.path(), "acme", "Web", saved).unwrap();
    let map = load_checked_map(dir.path(), "acme", "Web").unwrap();
    assert!(check_seen(&map, &components, &another, &[], None).is_err());
}

/// A script saved before scripts were stamped, resent by the assistant
/// unchanged: it is stamped checked only while it is the one project with
/// recorded areas (the legacy rule), and unchecked otherwise.
async fn resave_a_legacy_script(another_project_has_areas: bool) -> CaseScript {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(201, "Publish a rating", &[""])]).await;
    let area = |project: &str| {
        v2_lib::autorun::nav::put_path(
            dir.path(),
            "acme",
            project,
            v2_lib::autorun::nav::ModulePath {
                area: "Ratings".to_string(),
                module: "Ratings".to_string(),
                clicks: vec![v2_lib::browser::locator::Target::from("#ratings")],
                arrived: "/ratings".to_string(),
                recorded: "2026-10-10T10:00:00Z".to_string(),
                start: String::new(),
                made_by: v2_lib::autorun::nav::MadeBy::Person,
                repaired_by_assistant: None,
                preferences: Default::default(),
                mode: None,
                variants: Vec::new(),
            },
        )
        .unwrap()
    };
    area("Web");
    if another_project_has_areas {
        area("Mobile");
    }
    let body = serde_json::json!([{
        "case_id": 201, "title": "Publish a rating", "area": "Ratings",
        "steps": [{ "step_number": 1, "actions": [{ "kind": "click", "selector": { "role": "button", "name": "Publish" } }] }]
    }]);
    let legacy: Vec<CaseScript> = serde_json::from_value(body.clone()).unwrap();
    save_scripts_atomically(dir.path(), &legacy).unwrap();
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body.to_string(), "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(out.contains("unchanged"), "{out}");
    load_script(dir.path(), 201).unwrap().unwrap()
}

#[tokio::test]
async fn a_legacy_script_resaved_with_two_projects_with_areas_stays_unchecked() {
    let saved = resave_a_legacy_script(true).await;
    assert_eq!((saved.project.as_deref(), saved.checked), (Some("Web"), false));
}

#[tokio::test]
async fn a_legacy_script_resaved_as_the_one_project_with_areas_is_checked() {
    let saved = resave_a_legacy_script(false).await;
    assert_eq!((saved.project.as_deref(), saved.checked), (Some("Web"), true));
}

// ------------------------- every refusal at once, and a dry run

use crate::common::every_file;

/// Case `id` as `case_7` writes it, under another id.
fn case_as(id: i32, selector: &str, value: &str) -> serde_json::Value {
    let mut v = case_7(selector, value);
    v[0]["case_id"] = serde_json::json!(id);
    v
}

/// A bundle whose scripts name locators never seen lists every one of
/// them, case by case, each line after its case.
#[tokio::test]
async fn a_bundle_refusal_names_every_unseen_locator_of_every_case() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[
        (7, "Save a rating", &["", "A toast says Saved"]),
        (8, "Save a rating", &["", "A toast says Saved"]),
    ])
    .await;
    // The page was seen; neither Save button nor toast was.
    see_scripts(dir.path(), &serde_json::json!([{ "case_id": 1, "title": "x", "steps": [{ "step_number": 1, "actions": [
        { "kind": "navigate", "url": "https://app.example/ratings" }
    ]}]}]).to_string());
    let both = serde_json::Value::Array(
        [case_as(7, ".toast", "Saved"), case_as(8, ".toast", "Saved")].into_iter().map(|v| v[0].clone()).collect(),
    );
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &both.to_string(), "1.0.0").await;
    let expected = [
        format!("case 7: {}", never_seen(2, "#save")),
        format!("case 7: {}", never_seen(2, ".toast")),
        format!("case 8: {}", never_seen(2, "#save")),
        format!("case 8: {}", never_seen(2, ".toast")),
    ];
    assert_eq!((status, out), (400, expected.join("\n")));
    assert_eq!(load_script(dir.path(), 7).unwrap(), None);
    assert_eq!(load_script(dir.path(), 8).unwrap(), None);
}

/// A dry run that passes every check says it would save, and saves
/// nothing. It travels through the tool as `dry_run` beside `scripts`.
#[tokio::test]
async fn a_dry_run_that_passes_says_it_would_save() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let scripts = case_7("#toast", "Saved");
    see_scripts(dir.path(), &scripts.to_string());

    let body = tool_body(serde_json::json!({ "scripts": scripts, "dry_run": true }));
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!((status, out.as_str()), (200, "Dry run: nothing was saved. It would save 1 script(s): case 7 (new)
case 7: check values: 1 from the case, 0 assumed, 0 invented, 0 exempt"));
    assert_eq!(load_script(dir.path(), 7).unwrap(), None, "a dry run wrote the script");
    // Never mistaken for a save: it opens by saying nothing was saved, and
    // never says "saved N script(s)".
    assert!(out.starts_with(v2_lib::ai_bridge::DRY_RUN_NOTHING_SAVED), "{out}");
    assert!(!out.contains("saved 1 script(s)"), "{out}");
    assert_eq!(v2_lib::ai_bridge::DRY_RUN_NOTHING_SAVED, "Dry run: nothing was saved.");

    // The scripts as a string, as sibling tools take them, and false.
    let body = tool_body(serde_json::json!({ "scripts": scripts.to_string(), "dry_run": true }));
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!((status, out.as_str()), (200, "Dry run: nothing was saved. It would save 1 script(s): case 7 (new)
case 7: check values: 1 from the case, 0 assumed, 0 invented, 0 exempt"));
    let body = tool_body(serde_json::json!({ "scripts": scripts, "dry_run": false }));
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(out.starts_with("saved 1 script(s)"), "{out}");
    assert!(load_script(dir.path(), 7).unwrap().is_some());

    // Anything but true or false is refused, before anything is read.
    let odd = serde_json::json!({ "scripts": scripts, "dry_run": "yes" }).to_string();
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &odd, "1.0.0").await;
    assert_eq!((status, out.as_str()), (400, "\"dry_run\" is true or false."));
}

/// A `dry_run` placed inside a script is refused, never dropped: dropped,
/// the save would be real. Nothing is written.
#[tokio::test]
async fn a_dry_run_inside_a_script_is_refused_and_saves_nothing() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let mut scripts = case_7("#toast", "Saved");
    see_scripts(dir.path(), &scripts.to_string());
    scripts[0]["dry_run"] = serde_json::json!(true);
    for body in [scripts.to_string(), serde_json::json!({ "scripts": scripts }).to_string()] {
        let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
        assert_eq!((status, out.as_str()), (400, v2_lib::ai_bridge::DRY_RUN_IN_A_SCRIPT));
    }
    assert_eq!(load_script(dir.path(), 7).unwrap(), None, "a misplaced dry run saved the script");
    assert!(v2_lib::ai_bridge::DRY_RUN_IN_A_SCRIPT.contains("nothing was saved"));
}

/// A dry run writes nothing and records nothing, refused or not: no
/// script, no map, no stamp, no repair counted, no quirk. Every file under
/// the Auto Test folder is the same, byte for byte. A refused dry run
/// answers the refusal a save would.
#[tokio::test]
async fn a_dry_run_writes_and_records_nothing() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let first = case_7("#toast", "Saved").to_string();
    see_scripts(dir.path(), &first);
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &first, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let before = every_file(dir.path());

    let dry = |selector: &str, quirk: bool| {
        let mut edit = edit_step_2("the toast moved");
        if quirk {
            edit["quirk"] = serde_json::json!("Toasts fade after two seconds");
        }
        serde_json::json!({ "scripts": case_7(selector, "Saved"), "edits": [edit], "dry_run": true }).to_string()
    };
    // Refused: the same answer as the save, and nothing changes.
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &dry(".toast", true), "1.0.0").await;
    assert_eq!((status, out.as_str()), (400, never_seen(2, ".toast").as_str()));
    assert_eq!(every_file(dir.path()), before, "a refused dry run changed a file");

    // Passing: would save, and still nothing changes - no repair counted,
    // no quirk recorded, the map left as it was.
    see_scripts(dir.path(), &case_7(".toast", "Saved").to_string());
    let seen = every_file(dir.path());
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &dry(".toast", true), "1.0.0").await;
    assert_eq!((status, out.as_str()), (200, "Dry run: nothing was saved. It would save 1 script(s): case 7 (repaired)
case 7: check values: 1 from the case, 0 assumed, 0 invented, 0 exempt"));
    assert_eq!(every_file(dir.path()), seen, "a dry run that passed changed a file");
    let kept = load_script(dir.path(), 7).unwrap().unwrap();
    assert_eq!(kept.repairs, 0);
    assert!(load_quirks(dir.path(), "acme", "Web").unwrap().is_empty());
}

/// `?quick=true` answers the Quick rules and the live sections only: the
/// active environment, the areas, the components and the quirks, and none
/// of the full guide's other sections. Without it the full guide comes
/// back, opening with the same Quick rules, and the same live sections.
#[tokio::test]
async fn the_quick_guide_holds_the_rules_and_the_live_sections() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    record_two_areas(dir.path());
    let component: v2_lib::autorun::components::Component = serde_json::from_value(serde_json::json!({
        "name": "Close the toast",
        "description": "Closes the message in the corner, when one shows.",
        "inputs": [],
        "actions": [{ "kind": "click", "selector": { "role": "button", "name": "Close" } }],
        "version": 1
    }))
    .unwrap();
    v2_lib::autorun::components::put(dir.path(), "acme", "Web", component).unwrap();
    let body = serde_json::json!({ "text": "the grid loads after a spinner" }).to_string();
    let (status, out) = route(&ctx(), None, "POST", "/autorun-quirk", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");

    let (status, quick) = route(&ctx(), None, "GET", "/autorun-guide?quick=true", "", "1.0.0").await;
    assert_eq!(status, 200, "{quick}");
    let (status, full) = route(&ctx(), None, "GET", "/autorun-guide", "", "1.0.0").await;
    assert_eq!(status, 200, "{full}");

    assert!(quick.starts_with(&v2_lib::autorun::guide::quick_rules()), "{quick}");
    for live in [
        "## The active environment",
        "## This project's areas",
        "Cycle Setup",
        "## This project's components",
        "Close the toast",
        "## Known quirks of this application",
        "the grid loads after a spinner",
    ] {
        assert!(quick.contains(live), "the quick guide has no {live:?}: {quick}");
        assert!(full.contains(live), "the full guide lost {live:?}");
    }
    for full_only in ["# Writing an Auto Test action script", "## The actions", "## Discovering the app", "## Saving it"] {
        assert!(!quick.contains(full_only), "the quick guide carries {full_only:?}");
        assert!(full.contains(full_only), "the full guide has no {full_only:?}");
    }
    assert!(full.starts_with(&autorun_guide()), "the full guide is answered as before");
    assert!(full.contains("## Quick rules"), "the full guide opens with the Quick rules too");
    assert!(quick.len() * 4 < full.len(), "the quick guide is not short: {} of {}", quick.len(), full.len());
}

/// A tried `use_component` answers every one of its actions, ok or failed,
/// as a discovery's does: the first line is the try as a whole (ok only
/// when all passed, else the first failure by its place), then one line
/// per action.
#[tokio::test]
async fn a_tried_component_answers_each_of_its_actions() {
    let dir = TempDir::new();
    let c: v2_lib::autorun::components::Component = serde_json::from_value(serde_json::json!({
        "name": "Three checks",
        "description": "Checks two texts and the Save button",
        "inputs": [],
        "actions": [
            { "kind": "check_text", "value": "Draft" },
            { "kind": "check_text", "value": "Pending" },
            { "kind": "expect_visible", "selector": { "css": "#save" } }
        ]
    }))
    .unwrap();
    v2_lib::autorun::components::put(dir.path(), "acme", "Web", c).unwrap();
    let use_it = Action::UseComponent { component: "Three checks".into(), inputs: serde_json::Map::new(), sensitive: false };

    let (mut account, mut lease) = (None, v2_lib::autorun::lease::Held::supervised());
    let mut d = crate::common::FakePage { body_has_text: false, ..crate::common::FakePage::default() }.driver();
    let (status, text) = try_in(&mut d, &mut account, &mut lease, dir.path(), "acme", "Web", 7, &use_it).await;
    assert_eq!(status, 200, "{text}");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 4, "{text}");
    // The first failure stops the component's step: the rest is not run.
    assert!(lines[0].starts_with("failed: action 1 (check_text") && !lines[0].contains(" failed)"), "{text}");
    assert!(lines[1].starts_with("1. failed: check_text"), "{text}");
    assert_eq!(lines[2], "2. not run: check_text (an earlier action in this step failed)", "{text}");
    assert!(lines[3].starts_with("3. not run: expect_visible"), "{text}");

    let mut d = crate::common::FakePage::default().driver();
    let (status, text) = try_in(&mut d, &mut account, &mut lease, dir.path(), "acme", "Web", 7, &use_it).await;
    assert_eq!(status, 200, "{text}");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "ok: all 3 of its actions passed", "{text}");
    assert!(lines[1..].iter().all(|l| l.contains(". ok: ")), "{text}");
}

/// `/autorun-network-wait` answers both shapes from the wait registry, and
/// the answer names no host, port or address: the view has none to give.
#[tokio::test]
async fn the_network_wait_route_answers_both_shapes_without_a_host() {
    let _wait = crate::serial::network_waits();
    let waits = v2_lib::autorun::network::waits();

    let (status, out) = route(&ctx(), None, "GET", "/autorun-network-wait", "", "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&out).unwrap(), serde_json::json!({ "waiting": false }));

    waits.begin("run-7", 4242, std::time::Duration::from_secs(1800));
    let (status, out) = route(&ctx(), None, "GET", "/autorun-network-wait", "", "1.0.0").await;
    waits.end("run-7");
    assert_eq!(status, 200, "{out}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["waiting"], true);
    assert_eq!(v["run_id"], "run-7");
    assert_eq!(v["before_case_id"], 4242);
    assert!(v["waited_s"].is_u64() && v["give_up_in_s"].is_u64(), "{out}");
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(|k| k.as_str()).collect();
    keys.sort();
    assert_eq!(keys, ["before_case_id", "give_up_in_s", "run_id", "waited_s", "waiting"]);
    for smell in ["host", "port", "server", "1433", "password"] {
        assert!(!out.to_lowercase().contains(smell), "{smell} in {out}");
    }

    // Read only: asking leaves the wait as it was, and nothing here ends it.
    assert!(waits.current().is_none());
}

// ------------------------------------ the assistant records or removes a rule

/// An area the project has recorded, so a rule may name it.
fn record_area(root: &std::path::Path, name: &str) {
    let path = v2_lib::autorun::nav::ModulePath {
        area: name.into(),
        module: name.into(),
        clicks: vec![v2_lib::browser::locator::Target::from("#menu")],
        arrived: "/hr/home".into(),
        recorded: "2026-10-01T00:00:00Z".into(),
        start: String::new(),
        made_by: v2_lib::autorun::nav::MadeBy::Person,
        repaired_by_assistant: None,
        preferences: Default::default(),
        mode: None,
        variants: Vec::new(),
    };
    v2_lib::autorun::nav::put_path(root, "acme", "Web", path).unwrap();
}

/// A rule the assistant judged from a message the page showed.
fn rule_body(extra: serde_json::Value) -> String {
    let mut body = serde_json::json!({
        "message": "End date must be after the start date",
        "after": "clicked Save",
        "area": "Cycles",
        "page": "/hr/cycles/42?tab=2",
    });
    body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    body.to_string()
}

/// A rule named with its area lands in the map as the assistant's own: its
/// page is filed the way the map files pages, its words and action kept,
/// and a second telling on another wizard step is another rule.
#[tokio::test]
async fn record_validation_rule_saves_into_the_named_area() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    record_area(dir.path(), "Cycles");

    let (status, out) = route(&ctx(), None, "POST", "/autorun-validation-rule", &rule_body(serde_json::json!({})), "1.0.0").await;
    assert_eq!((status, out.as_str()), (200, "Remembered for Cycles."));
    let map = v2_lib::autorun::discovery_map::load_map(dir.path(), "acme", "Web").unwrap();
    let rules = v2_lib::autorun::discovery_map::rules_of(&map, "Cycles");
    assert_eq!(rules.len(), 1, "{rules:?}");
    assert_eq!(rules[0].page, "/hr/cycles/:id");
    assert_eq!(rules[0].message, "End date must be after the start date");
    assert_eq!(rules[0].after, "clicked Save");
    assert_eq!(rules[0].source, v2_lib::autorun::discovery_map::RuleSource::Assistant);
    assert_eq!(rules[0].count, 1);
    assert!(rules[0].first_seen > 0 && rules[0].first_seen == rules[0].last_seen);

    let step = rule_body(serde_json::json!({ "step": "Step 2", "message": "  end DATE must be after the start date " }));
    let (status, _) = route(&ctx(), None, "POST", "/autorun-validation-rule", &step, "1.0.0").await;
    assert_eq!(status, 200);
    let map = v2_lib::autorun::discovery_map::load_map(dir.path(), "acme", "Web").unwrap();
    let rules = v2_lib::autorun::discovery_map::rules_of(&map, "Cycles");
    assert_eq!(rules.len(), 2, "a rule on another wizard step is another rule: {rules:?}");
    assert!(rules.iter().any(|r| r.step.as_deref() == Some("Step 2")));
}

/// `remove` takes the rule out again, and says so when there was none.
#[tokio::test]
async fn record_validation_rule_with_remove_forgets_it() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    record_area(dir.path(), "Cycles");
    let path = "/autorun-validation-rule";

    let (status, _) = route(&ctx(), None, "POST", path, &rule_body(serde_json::json!({})), "1.0.0").await;
    assert_eq!(status, 200);

    // Not on this page, so not removed.
    let elsewhere = rule_body(serde_json::json!({ "remove": true, "page": "/hr/other" }));
    let (status, out) = route(&ctx(), None, "POST", path, &elsewhere, "1.0.0").await;
    assert_eq!((status, out.as_str()), (200, "No such rule in Cycles."));

    let gone = serde_json::json!({ "message": "end date MUST be after the start date", "area": "Cycles", "page": "/hr/cycles/7", "remove": true });
    let (status, out) = route(&ctx(), None, "POST", path, &gone.to_string(), "1.0.0").await;
    assert_eq!((status, out.as_str()), (200, "Removed from Cycles."));
    let map = v2_lib::autorun::discovery_map::load_map(dir.path(), "acme", "Web").unwrap();
    assert!(v2_lib::autorun::discovery_map::rules_of(&map, "Cycles").is_empty());

    let (status, out) = route(&ctx(), None, "POST", path, &gone.to_string(), "1.0.0").await;
    assert_eq!((status, out.as_str()), (200, "No such rule in Cycles."));
}

/// No area named and no discovery to take one from: nothing is guessed. A
/// rule needs the action that caused it, a removal does not, and a body that
/// is not a rule is named.
#[tokio::test]
async fn record_validation_rule_without_an_area_is_refused() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    record_area(dir.path(), "Cycles");
    let path = "/autorun-validation-rule";

    let no_area = serde_json::json!({ "message": "Name is required", "after": "clicked Save", "page": "/hr/cycles" });
    let (status, out) = route(&ctx(), None, "POST", path, &no_area.to_string(), "1.0.0").await;
    assert_eq!((status, out.as_str()), (400, "Name the area: no discovery is running."));
    let blank = serde_json::json!({ "message": "Name is required", "after": "clicked Save", "area": "  ", "page": "/hr/cycles" });
    let (status, out) = route(&ctx(), None, "POST", path, &blank.to_string(), "1.0.0").await;
    assert_eq!((status, out.as_str()), (400, "Name the area: no discovery is running."));

    let no_after = rule_body(serde_json::json!({ "after": "  " }));
    let (status, out) = route(&ctx(), None, "POST", path, &no_after, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("after"), "{out}");
    let no_message = rule_body(serde_json::json!({ "message": " " }));
    let (status, out) = route(&ctx(), None, "POST", path, &no_message, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("message"), "{out}");
    let (status, out) = route(&ctx(), None, "POST", path, r#"{"message":"x","after":"y","area":"A","color":1}"#, "1.0.0").await;
    assert_eq!(status, 400, "{out}");

    // Named with no page and no browser on one: refused, not filed under none.
    let no_page = serde_json::json!({ "message": "Name is required", "after": "clicked Save", "area": "Cycles" });
    let (status, out) = route(&ctx(), None, "POST", path, &no_page.to_string(), "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("page"), "{out}");

    let map = v2_lib::autorun::discovery_map::load_map(dir.path(), "acme", "Web").unwrap();
    assert!(map.areas.is_empty(), "{map:?}");
}

/// A removal with no page named is from every page of the area; one that
/// names a page is from that page only.
#[tokio::test]
async fn record_validation_rule_remove_without_a_page_clears_every_page() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    record_area(dir.path(), "Cycles");
    let path = "/autorun-validation-rule";
    for page in ["/hr/cycles", "/hr/cycles/new"] {
        let (status, _) = route(&ctx(), None, "POST", path, &rule_body(serde_json::json!({ "page": page })), "1.0.0").await;
        assert_eq!(status, 200);
    }
    let one = rule_body(serde_json::json!({ "page": "/hr/cycles/new", "remove": true }));
    let (_, out) = route(&ctx(), None, "POST", path, &one, "1.0.0").await;
    assert_eq!(out, "Removed from Cycles.");
    let map = v2_lib::autorun::discovery_map::load_map(dir.path(), "acme", "Web").unwrap();
    assert_eq!(v2_lib::autorun::discovery_map::rules_of(&map, "Cycles").len(), 1);

    let all = serde_json::json!({ "message": "End date must be after the start date", "area": "Cycles", "remove": true });
    let (_, out) = route(&ctx(), None, "POST", path, &all.to_string(), "1.0.0").await;
    assert_eq!(out, "Removed from Cycles.");
    let map = v2_lib::autorun::discovery_map::load_map(dir.path(), "acme", "Web").unwrap();
    assert!(v2_lib::autorun::discovery_map::rules_of(&map, "Cycles").is_empty());
}

/// No project open: a 400, and nothing written.
#[tokio::test]
async fn record_validation_rule_needs_a_project() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    for (org, project) in [("", "Web"), ("acme", ""), (" ", "  ")] {
        let ctx = BridgeContext { org: org.into(), project: project.into(), ..BridgeContext::default() };
        let (status, out) = route(&ctx, None, "POST", "/autorun-validation-rule", &rule_body(serde_json::json!({})), "1.0.0").await;
        assert_eq!(status, 400, "{org:?} {project:?}: {out}");
        assert!(out.contains("project"), "{out}");
    }
}

/// An area that is neither recorded nor in the map is refused, so a typo
/// makes no stray area; one only the map holds, or only the areas file,
/// is known.
#[tokio::test]
async fn record_validation_rule_refuses_an_area_nobody_recorded() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    record_area(dir.path(), "Cycles");
    let path = "/autorun-validation-rule";

    let typo = rule_body(serde_json::json!({ "area": "Cyclez" }));
    let (status, out) = route(&ctx(), None, "POST", path, &typo, "1.0.0").await;
    assert_eq!((status, out.as_str()), (400, "No area named \"Cyclez\" is recorded."));
    let remove = rule_body(serde_json::json!({ "area": "Cyclez", "remove": true }));
    let (status, out) = route(&ctx(), None, "POST", path, &remove, "1.0.0").await;
    assert_eq!((status, out.as_str()), (400, "No area named \"Cyclez\" is recorded."));
    let map = v2_lib::autorun::discovery_map::load_map(dir.path(), "acme", "Web").unwrap();
    assert!(map.areas.is_empty(), "{map:?}");

    // Known by the areas file in any case; known by the map alone.
    let (status, out) = route(&ctx(), None, "POST", path, &rule_body(serde_json::json!({ "area": "cycles" })), "1.0.0").await;
    assert_eq!((status, out.as_str()), (200, "Remembered for Cycles."));
    v2_lib::autorun::discovery_map::mark_failed(dir.path(), "acme", "Web", "Mapped Only").unwrap();
    let (status, out) = route(&ctx(), None, "POST", path, &rule_body(serde_json::json!({ "area": "Mapped Only" })), "1.0.0").await;
    assert_eq!((status, out.as_str()), (200, "Remembered for Mapped Only."));
}

/// A message is kept as long as a message the page is read for: 300
/// characters, white space collapsed.
#[tokio::test]
async fn record_validation_rule_keeps_a_long_message_at_300_characters() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    record_area(dir.path(), "Cycles");
    let long = format!("{}  {}", "a".repeat(200), "b".repeat(400));
    let (status, out) =
        route(&ctx(), None, "POST", "/autorun-validation-rule", &rule_body(serde_json::json!({ "message": long })), "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let map = v2_lib::autorun::discovery_map::load_map(dir.path(), "acme", "Web").unwrap();
    let rules = v2_lib::autorun::discovery_map::rules_of(&map, "Cycles");
    assert_eq!(rules[0].message.chars().count(), 300);
    assert_eq!(rules[0].message, format!("{} {}", "a".repeat(200), "b".repeat(99)));
}

// ------------------------- the save's own rules: absence controls and notes

use v2_lib::autorun::preconditions::UNDECLARED_RECORD;
use v2_lib::autorun::seen_check::ABSENCE_UNPROVEN;

/// Case 7 as `case_7` writes it, with a third step that checks the
/// dropdown toggle is gone.
fn case_7_with_absence(toast: &str) -> serde_json::Value {
    serde_json::json!([{
        "case_id": 7,
        "title": "Save a rating",
        "steps": [
            { "step_number": 1, "actions": [{ "kind": "navigate", "url": "https://app.example/ratings" }] },
            { "step_number": 2, "actions": [
                { "kind": "click", "selector": "#save" },
                { "kind": "expect_contains_text", "selector": toast, "value": "Saved" }
            ]},
            { "step_number": 3, "actions": [{ "kind": "expect_hidden", "selector": ".phr-dropdown-toggle" }] }
        ]
    }])
}

/// Step 3 moved into step 2, as the floor's two steps have it.
fn case_7_hiding_in_step_2() -> serde_json::Value {
    serde_json::json!([{
        "case_id": 7,
        "title": "Save a rating",
        "steps": [
            { "step_number": 1, "actions": [{ "kind": "navigate", "url": "https://app.example/ratings" }] },
            { "step_number": 2, "actions": [
                { "kind": "click", "selector": "#save" },
                { "kind": "expect_contains_text", "selector": ".toast", "value": "Saved" },
                { "kind": "expect_hidden", "selector": ".phr-dropdown-toggle" }
            ]}
        ]
    }])
}

fn probed(root: &std::path::Path, css: &str, matched: usize, at: u64) {
    let target: v2_lib::browser::locator::Target = serde_json::from_value(serde_json::json!(css)).unwrap();
    v2_lib::autorun::discovery_map::record_matched_count(root, "acme", "Web", None, "/", &target, matched, at).unwrap();
}

/// An absence check on a locator the app only ever showed matching nothing
/// could pass with the locator wrong: a new script is refused until it is
/// seen present somewhere.
#[tokio::test]
async fn a_new_absence_check_on_a_locator_only_ever_probed_as_none_is_refused() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let body = case_7_hiding_in_step_2().to_string();
    let now = v2_lib::autorun::sessions::now_ms();
    // Everything but the hidden locator was seen present.
    see_scripts(dir.path(), &case_7(".toast", "Saved").to_string());
    probed(dir.path(), ".phr-dropdown-toggle", 0, now);

    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!((status, out), (400, format!("Step 2: .phr-dropdown-toggle {ABSENCE_UNPROVEN}")));
    assert_eq!(load_script(dir.path(), 7).unwrap(), None);

    // A dry run refuses it the same way.
    let dry = tool_body(serde_json::json!({ "scripts": case_7_hiding_in_step_2(), "dry_run": true }));
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &dry, "1.0.0").await;
    assert_eq!((status, out), (400, format!("Step 2: .phr-dropdown-toggle {ABSENCE_UNPROVEN}")));

    // Once a probe found it matching one, the same save goes through.
    probed(dir.path(), ".phr-dropdown-toggle", 1, now + 1000);
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(load_script(dir.path(), 7).unwrap().is_some());
}

/// An absence check named by the case's own words is saved with no
/// sighting, and the answer says it was never seen.
#[tokio::test]
async fn a_save_with_an_absence_check_on_the_cases_words_says_from_case() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "No lock icon is shown"])]).await;
    see_scripts(dir.path(), &case_7(".toast", "Saved").to_string());
    let body = serde_json::json!([{
        "case_id": 7,
        "title": "Save a rating",
        "steps": [
            { "step_number": 1, "actions": [{ "kind": "navigate", "url": "https://app.example/ratings" }] },
            { "step_number": 2, "actions": [
                { "kind": "click", "selector": "#save" },
                { "kind": "expect_hidden", "selector": { "role": "img", "name": "lock icon" } }
            ]}
        ]
    }])
    .to_string();

    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(load_script(dir.path(), 7).unwrap().is_some());
    assert!(
        out.contains("case 7: note: step 2: img \"lock icon\" is checked absent on the case's own words (from_case)"),
        "{out}"
    );
}

/// A script saved before the rule keeps going through when it is sent
/// again unchanged: the rule judges only what a save changes.
#[tokio::test]
async fn an_unchanged_resave_keeps_an_absence_check_saved_before_the_rule() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved", "The toggle is gone"])]).await;
    let body = case_7_with_absence(".toast");
    let old: Vec<CaseScript> = serde_json::from_value(body.clone()).unwrap();
    save_scripts_atomically(dir.path(), &old).unwrap();
    probed(dir.path(), ".phr-dropdown-toggle", 0, v2_lib::autorun::sessions::now_ms());

    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body.to_string(), "1.0.0").await;
    assert_eq!((status, out.as_str()), (200, "saved 1 script(s): case 7 (unchanged)"));
}

/// A repair of one step is held to the rule for that step alone: the
/// absence check in a step it does not declare stays as it was saved.
#[tokio::test]
async fn a_repair_that_does_not_touch_the_absence_step_saves() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved", "The toggle is gone"])]).await;
    let old: Vec<CaseScript> = serde_json::from_value(case_7_with_absence("#toast")).unwrap();
    save_scripts_atomically(dir.path(), &old).unwrap();
    probed(dir.path(), ".phr-dropdown-toggle", 0, v2_lib::autorun::sessions::now_ms());
    see_scripts(dir.path(), &case_7(".toast", "Saved").to_string());

    let repair = serde_json::json!({ "scripts": case_7_with_absence(".toast"), "edits": [edit_step_2("the toast moved")] })
        .to_string();
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &repair, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().repairs, 1);

    // A repair that does declare the absence step is held to the rule.
    let again = serde_json::json!({
        "scripts": case_7_with_absence(".toast"),
        "edits": [serde_json::json!({ "case_id": 7, "steps": [3], "why": "looked at the wrong control" })]
    });
    let mut changed = again["scripts"].clone();
    changed[0]["steps"][2]["actions"][0]["selector"] = serde_json::json!(".phr-dropdown-other");
    probed(dir.path(), ".phr-dropdown-other", 0, v2_lib::autorun::sessions::now_ms());
    let body = serde_json::json!({ "scripts": changed, "edits": again["edits"] }).to_string();
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!((status, out), (400, format!("Step 3: .phr-dropdown-other {ABSENCE_UNPROVEN}")));
}

/// The save says, without refusing, what it noticed: a record name that
/// would match a longer one too, and a script naming a record it does not
/// declare. Both after the save's first line, and in a dry run after its.
#[tokio::test]
async fn a_save_notes_a_loose_record_name_and_an_undeclared_record_without_refusing() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Open a review", &["", "A toast says Saved"])]).await;
    let review = "Open AUTOTEST Review FY2026";
    let body = serde_json::json!([{
        "case_id": 7,
        "title": "Open a review",
        "steps": [
            { "step_number": 1, "actions": [{ "kind": "navigate", "url": "https://app.example/ratings" }] },
            { "step_number": 2, "actions": [
                { "kind": "click", "selector": { "role": "button", "name": review } },
                { "kind": "expect_contains_text", "selector": ".toast", "value": "Saved" }
            ]}
        ]
    }]);
    see_scripts(dir.path(), &body.to_string());
    let longer: v2_lib::browser::locator::Target =
        serde_json::from_value(serde_json::json!({ "role": "button", "name": format!("{review} Copy") })).unwrap();
    v2_lib::autorun::discovery_map::record_matched(
        dir.path(),
        "acme",
        "Web",
        None,
        "/",
        &longer,
        v2_lib::autorun::sessions::now_ms(),
    )
    .unwrap();
    let notes = [
        format!(
            "case 7: note: step 2: button \"{review}\" matches loosely, and the live app also showed button \"{review} Copy\", which it would match too when both are on the page: add \"exact\": true."
        ),
        format!("case 7: note: names \"{review}\" (from step 2) {UNDECLARED_RECORD}"),
    ];

    let dry = tool_body(serde_json::json!({ "scripts": body, "dry_run": true }));
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &dry, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "Dry run: nothing was saved. It would save 1 script(s): case 7 (new)");
    assert_eq!(lines[2..], notes[..], "{out}");
    assert_eq!(load_script(dir.path(), 7).unwrap(), None);

    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body.to_string(), "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "saved 1 script(s): case 7 (new)");
    assert_eq!(lines[2..], notes[..], "{out}");
    assert!(load_script(dir.path(), 7).unwrap().is_some());

    // Saved again unchanged, it is not read for notes.
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body.to_string(), "1.0.0").await;
    assert_eq!((status, out.as_str()), (200, "saved 1 script(s): case 7 (unchanged)"));
}

/// A clean-up guard's target nobody has seen is kept on the saved script
/// (`unfired_guards`) as "step N: <locator>", whatever the sender put there;
/// an unchanged re-save keeps it and does not count as a change because of
/// it; a later save that no longer defers it drops it.
#[tokio::test]
async fn a_deferred_clean_up_target_is_stored_kept_and_dropped_when_no_longer_deferred() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    // A guard files what it proves under the script's area, so a script
    // with none defers nothing.
    record_two_areas(dir.path());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let body = |then: serde_json::Value, extra: serde_json::Value| {
        let mut v = case_7_in(Some("Cycle Setup"), "#toast");
        v[0]["steps"].as_array_mut().unwrap().push(serde_json::json!({ "step_number": 3, "cleanup": true, "unchecked": "removes the banner it opened", "actions": [
            { "kind": "when_visible", "selector": "#banner", "then": [then] }
        ]}));
        v[0]["unfired_guards"] = extra;
        v
    };
    let activate = serde_json::json!({ "kind": "click", "selector": { "role": "button", "name": "Activate" } });
    // Seen: everything but the Activate button.
    let mut seen = case_7_in(Some("Cycle Setup"), "#toast");
    seen[0]["steps"].as_array_mut().unwrap().push(serde_json::json!({ "step_number": 3, "cleanup": true, "unchecked": "removes the banner it opened", "actions": [
        { "kind": "click", "selector": "#banner" }
    ]}));
    see_scripts(dir.path(), &seen.to_string());

    let first = body(activate.clone(), serde_json::json!(["step 9: made up by the sender"]));
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &first.to_string(), "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(out.contains("checked the first time its guard fires"), "{out}");
    let entry = "step 3: button \"Activate\"".to_string();
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().unfired_guards, vec![entry.clone()]);

    // Saved again, even sending something else there: unchanged, and kept.
    let again = body(activate.clone(), serde_json::json!([]));
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &again.to_string(), "1.0.0").await;
    assert_eq!((status, out.as_str()), (200, "saved 1 script(s): case 7 (unchanged)"));
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().unfired_guards, vec![entry.clone()]);

    // A repair of the clean-up whose target was seen: no longer deferred, dropped.
    let seen_then = serde_json::json!({ "kind": "click", "selector": "#banner" });
    let repair = serde_json::json!({
        "scripts": body(seen_then, serde_json::json!([entry])),
        "edits": [{ "case_id": 7, "steps": [3], "why": "the guard's target moved" }]
    });
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &repair.to_string(), "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(out.contains("(repaired)"), "{out}");
    assert!(load_script(dir.path(), 7).unwrap().unwrap().unfired_guards.is_empty());
}

/// A script that deletes by position after a check saves, and the answer
/// notes both problems.
#[tokio::test]
async fn save_answer_notes_a_positional_delete() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Remove a method", &["", "A toast says Saved"])]).await;
    let body = serde_json::json!([{
        "case_id": 7,
        "title": "Remove a method",
        "steps": [
            { "step_number": 1, "actions": [{ "kind": "navigate", "url": "https://app.example/ratings" }] },
            { "step_number": 2, "actions": [
                { "kind": "fill", "selector": { "role": "textbox", "name": "Name" }, "value": "AUTOTEST Scale" },
                { "kind": "click", "selector": { "role": "button", "name": "Save" } },
                { "kind": "expect_contains_text", "selector": ".toast", "value": "Saved" },
                { "kind": "click", "selector": { "role": "button", "name": "Delete", "nth": 2 } }
            ]}
        ]
    }]);
    see_scripts(dir.path(), &body.to_string());
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body.to_string(), "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(out.contains("case 7: note: step 2 deletes what the case made after a check"), "{out}");
    assert!(out.contains("case 7: note: step 2: the delete picks by position (nth 2)"), "{out}");
    assert!(load_script(dir.path(), 7).unwrap().is_some());
}

/// `scripts` without its absence checks, to be seen present.
fn without_absence(scripts: &serde_json::Value) -> serde_json::Value {
    let mut v = scripts.clone();
    for script in v.as_array_mut().unwrap() {
        for step in script["steps"].as_array_mut().unwrap() {
            step["actions"].as_array_mut().unwrap().retain(|a| a["kind"] != "expect_hidden");
        }
    }
    v
}

/// A repair of a step's click keeps the absence check beside it that was
/// saved before the rule, however the steps are numbered; a new absence
/// check in the same step is still judged.
#[tokio::test]
async fn a_repair_keeps_an_untouched_absence_check_in_the_step_it_declares() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) =
        client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved", "The toggle is gone"])]).await;
    // Saved before the rule: step 3 holds a click and the absence check.
    let step_3 = |click: &str| {
        let mut v = case_7_with_absence(".toast");
        v[0]["steps"][2] = serde_json::json!({ "step_number": 3, "actions": [
            { "kind": "click", "selector": click },
            { "kind": "expect_hidden", "selector": ".phr-dropdown-toggle" }
        ]});
        v
    };
    let old: Vec<CaseScript> = serde_json::from_value(step_3("#old")).unwrap();
    save_scripts_atomically(dir.path(), &old).unwrap();
    probed(dir.path(), ".phr-dropdown-toggle", 0, v2_lib::autorun::sessions::now_ms());
    let repair = |scripts: serde_json::Value| {
        serde_json::json!({ "scripts": scripts, "edits": [{ "case_id": 7, "steps": [3], "why": "the click moved" }] }).to_string()
    };

    // New click, same absence check: saved.
    see_scripts(dir.path(), &serde_json::json!([{ "case_id": 7, "title": "x", "steps": [{ "step_number": 3, "actions": [
        { "kind": "click", "selector": "#new" }
    ]}]}]).to_string());
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &repair(step_3("#new")), "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().repairs, 1);

    // A new absence check in that step is judged.
    probed(dir.path(), ".phr-other-toggle", 0, v2_lib::autorun::sessions::now_ms());
    let mut added = step_3("#new");
    added[0]["steps"][2]["actions"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({ "kind": "expect_hidden", "selector": ".phr-other-toggle" }));
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &repair(added), "1.0.0").await;
    assert_eq!((status, out), (400, format!("Step 3: .phr-other-toggle {ABSENCE_UNPROVEN}")));
}

/// Steps renumbered by a repair (a step added before them) carry their
/// untouched absence checks along.
#[tokio::test]
async fn a_renumbered_step_keeps_its_absence_check() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(
        7,
        "Save a rating",
        &["", "A toast says Saved", "A second toast says Saved", "The toggle is gone"],
    )])
    .await;
    let old: Vec<CaseScript> = serde_json::from_value(case_7_with_absence(".toast")).unwrap();
    save_scripts_atomically(dir.path(), &old).unwrap();
    probed(dir.path(), ".phr-dropdown-toggle", 0, v2_lib::autorun::sessions::now_ms());

    // A step slipped in as step 3: the old step 3 is now step 4.
    let mut body = case_7_with_absence(".toast");
    let second = serde_json::json!({ "step_number": 3, "actions": [
        { "kind": "click", "selector": "#again" },
        { "kind": "expect_contains_text", "selector": ".toast", "value": "Saved" }
    ]});
    body[0]["steps"][2]["step_number"] = serde_json::json!(4);
    body[0]["steps"].as_array_mut().unwrap().insert(2, second);
    see_scripts(dir.path(), &without_absence(&body).to_string());
    let edits = serde_json::json!([{ "case_id": 7, "steps": [3, 4], "why": "a step was added" }]);
    let body = serde_json::json!({ "scripts": body, "edits": edits }).to_string();
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
}

/// A bundle with an unseen locator in one case and an unproven absence
/// check in another answers the unseen one alone: what is seen is settled
/// first, and the absence rule speaks once it is.
#[tokio::test]
async fn an_unseen_locator_is_answered_before_an_unproven_absence_check() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[
        (7, "Save a rating", &["", "A toast says Saved"]),
        (8, "Save a rating", &["", "A toast says Saved"]),
    ])
    .await;
    let mut seven = case_7(".toast", "Saved");
    seven[0]["steps"][1]["actions"][0]["selector"] = serde_json::json!("#other-save");
    let mut eight = case_7_hiding_in_step_2();
    eight[0]["case_id"] = serde_json::json!(8);
    see_scripts(dir.path(), &without_absence(&eight).to_string());
    probed(dir.path(), ".phr-dropdown-toggle", 0, v2_lib::autorun::sessions::now_ms());
    let both = serde_json::Value::Array(vec![seven[0].clone(), eight[0].clone()]);

    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &both.to_string(), "1.0.0").await;
    assert_eq!((status, out), (400, never_seen(2, "#other-save")));

    // Once that one is settled, the other is named, after its case.
    let mut fixed = both.clone();
    fixed[0]["steps"][1]["actions"][0]["selector"] = serde_json::json!("#save");
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &fixed.to_string(), "1.0.0").await;
    assert_eq!((status, out), (400, format!("Step 2: .phr-dropdown-toggle {ABSENCE_UNPROVEN}")));
}

/// The notes come after a repair's precondition line, in a dry run too.
#[tokio::test]
async fn notes_come_after_the_precondition_lines() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let flow: v2_lib::api_templates::flow::Flow = serde_json::from_value(crate::common::cycle_flow_json()).unwrap();
    v2_lib::api_templates::flow_store::save(dir.path(), "acme", "Web", &flow).unwrap();
    let (_server, client) = client_with_cases(&[(7, "Open a review", &["", "A toast says Saved"])]).await;
    let review = "Open AUTOTEST Review FY2026";
    let scripts = |toast: &str| {
        serde_json::json!([{
            "case_id": 7, "title": "Open a review",
            "steps": [
                { "step_number": 1, "actions": [{ "kind": "navigate", "url": "https://app.example/ratings" }] },
                { "step_number": 2, "actions": [
                    { "kind": "click", "selector": { "role": "button", "name": review } },
                    { "kind": "expect_contains_text", "selector": toast, "value": "Saved" }
                ]}
            ]
        }])
    };
    let longer: v2_lib::browser::locator::Target =
        serde_json::from_value(serde_json::json!({ "role": "button", "name": format!("{review} Copy") })).unwrap();
    let now = v2_lib::autorun::sessions::now_ms();
    v2_lib::autorun::discovery_map::record_matched(dir.path(), "acme", "Web", None, "/", &longer, now).unwrap();
    see_scripts(dir.path(), &scripts("#toast").to_string());
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &scripts("#toast").to_string(), "1.0.0").await;
    assert_eq!(status, 200, "{out}");

    // Repaired: step 2 changes, and a precondition is added beside it.
    let mut changed = scripts(".toast");
    changed[0]["preconditions"] = serde_json::json!([cycle_pre("publish")]);
    see_scripts(dir.path(), &changed.to_string());
    let edits = serde_json::json!([{
        "case_id": 7, "steps": [2], "why": "the toast moved",
        "precondition": { "op": "add", "to": cycle_pre("publish"), "reason": "the case opens a published cycle" }
    }]);
    let loose = format!(
        "case 7: note: step 2: button \"{review}\" matches loosely, and the live app also showed button \"{review} Copy\", which it would match too when both are on the page: add \"exact\": true."
    );
    let precondition = "case 7: precondition added: Publish for 274 (Performance cycle wizard) - the case opens a published cycle";
    let values = "case 7: check values: 1 from the case, 0 assumed, 0 invented, 0 exempt";
    let dry = serde_json::json!({ "scripts": changed, "edits": edits, "dry_run": true }).to_string();
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &dry, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(
        out,
        format!("{} It would save 1 script(s): case 7 (repaired)\n{precondition}\n{values}\n{loose}", v2_lib::ai_bridge::DRY_RUN_NOTHING_SAVED)
    );
    let body = serde_json::json!({ "scripts": changed, "edits": edits }).to_string();
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    // The script now declares a precondition: no note for undeclared records.
    assert_eq!(out, format!("saved 1 script(s): case 7 (repaired)\n{precondition}\n{values}\n{loose}"));
}

/// A big bundle's notes stop at 20, then say how many more there were.
#[tokio::test]
async fn a_bundles_notes_are_capped() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let ids: Vec<i32> = (101..=122).collect();
    let cases: Vec<(i32, String)> = ids.iter().map(|i| (*i, format!("Open review {i}"))).collect();
    let rows: Vec<(i32, &str, &[&str])> = cases.iter().map(|(i, t)| (*i, t.as_str(), &["", "A toast says Saved"][..])).collect();
    let (_server, client) = client_with_cases(&rows).await;
    let scripts: Vec<serde_json::Value> = ids
        .iter()
        .map(|i| {
            serde_json::json!({
                "case_id": i, "title": format!("Open review {i}"),
                "steps": [
                    { "step_number": 1, "actions": [{ "kind": "navigate", "url": "https://app.example/ratings" }] },
                    { "step_number": 2, "actions": [
                        { "kind": "click", "selector": { "role": "button", "name": format!("Open AUTOTEST Review {i}") } },
                        { "kind": "expect_contains_text", "selector": ".toast", "value": "Saved" }
                    ]}
                ]
            })
        })
        .collect();
    let body = serde_json::Value::Array(scripts).to_string();
    see_scripts(dir.path(), &body);
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 1 + 22 + 20 + 1, "{out}");
    assert!(lines[23].starts_with("case 101: note: names \"Open AUTOTEST Review 101\""), "{out}");
    assert!(lines[42].starts_with("case 120: note: names"), "{out}");
    assert_eq!(lines[43], "and 2 more notes");
}

/// A quirk's `class` is one of three words, anything else is refused
/// naming them; a product bug's answer tells the assistant what happens.
#[tokio::test]
async fn a_bad_class_is_refused_naming_the_three() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    for bad in [r#""class": "bug""#, r#""class": 3"#] {
        let body = format!(r#"{{ "text": "Save twice makes a duplicate", {bad} }}"#);
        let (status, out) = route(&ctx(), None, "POST", "/autorun-quirk", &body, "1.0.0").await;
        assert_eq!(status, 400, "{out}");
        assert_eq!(out, r#""class" is "app quirk", "environment flake" or "product bug""#);
    }
    assert!(load_quirks(dir.path(), "acme", "Web").unwrap().is_empty());

    let body = r#"{ "text": "Save twice makes a duplicate", "class": "product bug" }"#;
    let (status, out) = route(&ctx(), None, "POST", "/autorun-quirk", body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(out.starts_with("recorded as "), "{out}");
    assert!(out.contains("tell the person, never script around it"), "{out}");
    assert_eq!(load_quirks(dir.path(), "acme", "Web").unwrap()[0].class.map(|c| c.label()), Some("product bug"));

    // Known with a class of its own: says it kept it.
    let body = r#"{ "text": "Save twice makes a duplicate", "class": "app quirk" }"#;
    let (_, out) = route(&ctx(), None, "POST", "/autorun-quirk", body, "1.0.0").await;
    assert!(out.contains("already known"), "{out}");
    assert!(out.contains("(kept its class: product bug)"), "{out}");
}

/// The failures answer ends with the bounds of a repair, so an assistant that
/// reads only the answer still sees them.
#[tokio::test]
async fn the_failures_answer_ends_with_the_repair_bounds() {
    use v2_lib::autorun::failures::REPAIR_BOUNDS;
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    save_run(dir.path(), &failed_run("run-1700000000000", 7)).unwrap();
    for target in ["/autorun-failures?case_id=7", "/autorun-failures?run_id=run-1700000000000", "/autorun-failures"] {
        let (status, out) = v2_lib::ai_bridge::route(&ctx(), None, "GET", target, "", "1.0.0").await;
        assert_eq!(status, 200, "{out}");
        assert!(out.ends_with(v2_lib::autorun::roles::RULES_FAILURES), "{target}: {out}");
        let out = v2_lib::autorun::roles::without_rules(&out, v2_lib::autorun::roles::RULES_FAILURES);
        assert!(out.ends_with(REPAIR_BOUNDS.trim_end()), "{target}: {out}");
        assert!(out.contains("At most 3 fix-run cycles per case"), "{out}");
        assert_eq!(out.matches("## Bounds of a repair").count(), 1, "{out}");
    }
}

/// A run with nothing failed or blocked carries no bounds.
#[tokio::test]
async fn no_bounds_when_nothing_failed() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let mut run = failed_run("run-1700000000001", 8);
    run.cases[0].verdict = "Passed".to_string();
    run.cases[0].steps.clear();
    save_run(dir.path(), &run).unwrap();
    let (status, out) = route(&ctx(), None, "GET", "/autorun-failures?case_id=8", "", "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(out.starts_with("no failed case in run"), "{out}");
    assert!(!out.contains("Bounds of a repair"), "{out}");
}

// ------------------------------------------------------ the rules of the moment

/// Through the real router: the rules are on the answer, so the tests above that pin a whole answer
/// go through `crate::common::route_without_rules`.
async fn ruled(ctx: &BridgeContext, client: Option<&AdoClient>, method: &str, target: &str, body: &str) -> (u16, String) {
    v2_lib::ai_bridge::route(ctx, client, method, target, body, "1.0.0").await
}

#[tokio::test]
async fn every_failures_answer_ends_with_its_rules() {
    use v2_lib::autorun::failures::REPAIR_BOUNDS;
    use v2_lib::autorun::roles::RULES_FAILURES;
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (status, out) = ruled(&ctx(), None, "GET", "/autorun-failures", "").await;
    assert_eq!(status, 404, "{out}");
    assert!(out.ends_with(RULES_FAILURES), "{out}");

    let mut passed = failed_run("run-1700000000001", 8);
    passed.cases[0].verdict = "Passed".to_string();
    passed.cases[0].steps.clear();
    save_run(dir.path(), &passed).unwrap();
    let (status, out) = ruled(&ctx(), None, "GET", "/autorun-failures?case_id=8", "").await;
    assert_eq!(status, 200, "{out}");
    assert!(out.starts_with("no failed case in run"), "{out}");
    assert!(out.ends_with(RULES_FAILURES), "{out}");

    save_run(dir.path(), &failed_run("run-1700000000002", 7)).unwrap();
    let (status, out) = ruled(&ctx(), None, "GET", "/autorun-failures?case_id=7", "").await;
    assert_eq!(status, 200, "{out}");
    let bounds = out.find(REPAIR_BOUNDS).expect("the bounds of a repair");
    assert!(out[bounds..].ends_with(RULES_FAILURES), "{out}");
    assert!(out.find("Rules now:").unwrap() > bounds, "the rules come after the bounds: {out}");
}

#[tokio::test]
async fn a_repair_save_answer_ends_with_its_rules_and_a_new_script_save_does_not() {
    use v2_lib::autorun::roles::RULES_REPAIR_SAVE;
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;

    let first = case_7("#toast", "Saved").to_string();
    see_scripts(dir.path(), &first);
    let (status, out) = ruled(&ctx(), Some(&client), "POST", "/autorun-script", &first).await;
    assert_eq!(status, 200, "{out}");
    assert!(!out.contains("Rules now:"), "a new script's save carries no rules: {out}");

    let repair = serde_json::json!({
        "scripts": case_7("#toast", "Saved!"),
        "edits": [edit_step_2("the toast gained an exclamation mark")],
    })
    .to_string();
    see_scripts(dir.path(), &repair);
    let (status, out) = ruled(&ctx(), Some(&client), "POST", "/autorun-script", &repair).await;
    assert_eq!(status, 200, "{out}");
    assert!(out.ends_with(RULES_REPAIR_SAVE), "{out}");

    // A repair the route refuses (a reorder) carries them too.
    let reordered = serde_json::json!({
        "scripts": [{
            "case_id": 7, "title": "Save a rating",
            "steps": [
                { "step_number": 2, "actions": [
                    { "kind": "click", "selector": "#save" },
                    { "kind": "expect_contains_text", "selector": "#toast", "value": "Saved!" }
                ]},
                { "step_number": 1, "actions": [{ "kind": "navigate", "url": "https://app.example/ratings" }] }
            ]
        }],
        "edits": [edit_step_2("reordered")],
    })
    .to_string();
    see_scripts(dir.path(), &reordered);
    let (status, out) = ruled(&ctx(), Some(&client), "POST", "/autorun-script", &reordered).await;
    assert_eq!(status, 400, "{out}");
    assert!(out.ends_with(RULES_REPAIR_SAVE), "{out}");
}

#[tokio::test]
async fn a_discovery_start_answer_ends_with_its_rules_and_a_mapping_run_does_not() {
    use v2_lib::autorun::roles::RULES_DISCOVERY;
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let plain = serde_json::json!({ "account": "nobody-saved-this" }).to_string();
    let (status, out) = ruled(&ctx(), None, "POST", "/autorun-discover-start", &plain).await;
    assert!(status >= 400, "{out}");
    assert!(out.ends_with(RULES_DISCOVERY), "{out}");

    for mapping in [serde_json::json!(true), serde_json::json!("true")] {
        let body = serde_json::json!({ "account": "nobody-saved-this", "mapping": mapping }).to_string();
        let (status, out) = ruled(&ctx(), None, "POST", "/autorun-discover-start", &body).await;
        assert!(status >= 400, "{out}");
        assert!(!out.contains("Rules now:"), "a mapping run carries no rules: {out}");
    }
}

#[tokio::test]
async fn a_replay_answer_ends_with_its_rules() {
    use v2_lib::autorun::roles::RULES_REPLAY;
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (status, out) = ruled(&ctx(), None, "POST", "/autorun-replay", &serde_json::json!({ "case_id": 7, "step": 2 }).to_string()).await;
    assert!(status >= 400, "{out}");
    assert!(out.ends_with(RULES_REPLAY), "{out}");

    let (_, out) = ruled(&ctx(), None, "POST", "/autorun-replay-stop", "{}").await;
    assert!(out.ends_with(RULES_REPLAY), "{out}");
}

/// A `within` that matches several elements lists the first (`nth` 0) and
/// says how many matched; one that matches one, or that already has an
/// `nth`, is left as it is.
#[tokio::test]
async fn a_within_matching_several_lists_the_first_and_says_how_many() {
    use v2_lib::ai_bridge::first_of_many;
    use v2_lib::browser::locator::{LocatorStep, Target};
    let page = |n: usize| {
        crate::common::ScriptedDriver::new(move |method, _| match method {
            "Runtime.evaluate" => Ok(serde_json::json!({ "result": { "objectId": "doc" } })),
            "Runtime.callFunctionOn" => Ok(serde_json::json!({ "result": { "objectId": "arr" } })),
            "Runtime.getProperties" => Ok(serde_json::json!({ "result": (0..n)
                .map(|i| serde_json::json!({ "name": i.to_string(), "value": { "objectId": format!("el-{i}") } }))
                .collect::<Vec<_>>() })),
            other => panic!("unexpected {other}"),
        })
    };
    let step = LocatorStep { css: Some(".row".into()), ..LocatorStep::default() };
    let within = Target::One(step.clone());

    let (target, said) = first_of_many(&mut page(3), Some(&within)).await;
    assert_eq!(target, Some(Target::One(LocatorStep { nth: Some(0), ..step.clone() })));
    assert!(said.as_deref().is_some_and(|s| s.starts_with("within matched 3 elements")), "{said:?}");

    let (same, said) = first_of_many(&mut page(1), Some(&within)).await;
    assert_eq!((same, said), (Some(within.clone()), None));
    let picked = Target::One(LocatorStep { nth: Some(2), ..step });
    assert_eq!(first_of_many(&mut page(3), Some(&picked)).await, (Some(picked.clone()), None));
    assert_eq!(first_of_many(&mut page(3), None).await, (None, None));
}

/// A reset lists the other assistants' live holds: who has which browser and
/// cases, never an id or a pid.
#[tokio::test(flavor = "multi_thread")]
async fn reset_answer_lists_live_holds() {
    use v2_lib::autorun::agents::{self, AgentHeaders, AgentKey, Caller};
    use v2_lib::autorun::claims;
    use v2_lib::autorun::slots::SlotNo;
    use v2_lib::commands::autorun_slots as slots;
    const ID_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const ID_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let _g = crate::serial::agents();
    let _a = crate::serial::autorun();
    let _h = crate::serial::held_browsers();
    agents::clear();
    claims::clear();
    slots::clear();
    let now = v2_lib::autorun::sessions::now_ms();
    let register = |id: &str, name: Option<&str>| {
        let h = AgentHeaders { id: Some(id.into()), pid: Some(4242), client: Some("claude-code".into()), name: name.map(str::to_string) };
        agents::note_call(&h.caller(), &h, now);
        AgentKey { id: id.into(), name: name.map(str::to_string) }
    };
    let a = register(ID_A, None);
    let b = register(ID_B, Some("dw-levels"));
    slots::bind(SlotNo::MAIN, &a);
    slots::bind(SlotNo(1), &b);
    claims::claim(&b, 135520, now).unwrap();
    let ctx = v2_lib::ai_bridge::BridgeContext { org: "acme".into(), project: "Web".into(), ..Default::default() };
    let (status, said) = v2_lib::ai_bridge::route_as(&Caller::Agent(a.clone()), &ctx, None, "POST", "/autorun-reset", "{}", "1.0.0").await;
    assert_eq!(status, 404, "{said}");
    assert!(said.contains("Browsers held now:"), "{said}");
    assert!(said.contains("Assistant 2 (dw-levels) has the extra 1 browser, cases 135520"), "{said}");
    assert!(!said.contains("Assistant 1 "), "the caller's own browser is not listed: {said}");
    assert!(!said.contains(ID_B) && !said.contains("4242"), "{said}");
    agents::clear();
    claims::clear();
    slots::clear();
}

/// A JSON answer gets the holds as a field and stays JSON; a plain answer
/// gets the text.
#[test]
fn holds_join_a_json_answer_as_a_field_and_a_plain_one_as_text() {
    use v2_lib::autorun::agents::{self, AgentHeaders};
    use v2_lib::autorun::slots::SlotNo;
    use v2_lib::commands::autorun_slots as slots;
    const ID_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let _g = crate::serial::agents();
    let _a = crate::serial::autorun();
    agents::clear();
    slots::clear();
    let now = v2_lib::autorun::sessions::now_ms();
    let h = AgentHeaders { id: Some(ID_B.into()), pid: Some(4242), client: None, name: Some("dw-levels".into()) };
    agents::note_call(&h.caller(), &h, now);
    slots::bind(SlotNo(1), &h.caller().key().unwrap().clone());
    let (_, json) = v2_lib::ai_bridge::with_other_holds((200, r#"{"detail":"ended"}"#.to_string()), None);
    let v: serde_json::Value = serde_json::from_str(&json).expect("still JSON");
    assert_eq!(v["detail"], "ended");
    assert_eq!(v["holds"][0]["browser"], "extra 1");
    let (_, text) = v2_lib::ai_bridge::with_other_holds((200, "Released it.".to_string()), None);
    assert!(text.starts_with("Released it.\n\nBrowsers held now:"), "{text}");
    agents::clear();
    slots::clear();
}

// ---- needs_records through the assistant's save: the repair gate ----

/// Case 7 saved with a needed record naming a saved setup.
async fn case_7_needing_a_record(dir: &TempDir) -> (MockServer, AdoClient) {
    set_root(dir.path().to_path_buf());
    let setup: v2_lib::autorun::setups::SavedSetup = serde_json::from_value(serde_json::json!({
        "name": "Rating scale", "description": "d", "inputs": [], "actions": [],
        "find": { "database": { "sql": "SELECT Id, Name FROM dbo.Scale WHERE Name LIKE {prefix} + N'%'", "id_column": "Id", "name_column": "Name" } },
        "creates": [], "returns": 0, "version": 1, "changes": 0, "saved_at": 0
    }))
    .unwrap();
    std::fs::create_dir_all(dir.path().join("projects")).unwrap();
    std::fs::write(
        v2_lib::autorun::setups::setups_path(dir.path(), "acme", "Web"),
        serde_json::to_string(&v2_lib::autorun::setups::SetupFile { setups: vec![setup] }).unwrap(),
    )
    .unwrap();
    let (server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let mut body = case_7("#toast", "Saved");
    body[0]["needs_records"] = serde_json::json!([{ "setup": "Rating scale", "why": "the scale" }]);
    let body = body.to_string();
    see_scripts(dir.path(), &body);
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    (server, client)
}

#[tokio::test]
async fn a_resend_that_drops_or_changes_a_needed_record_is_refused_not_unchanged() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    let (_server, client) = case_7_needing_a_record(&dir).await;
    let save = |body: String| {
        let client = &client;
        async move { route(&ctx(), Some(client), "POST", "/autorun-script", &body, "1.0.0").await }
    };
    // Dropped, no edits.
    let body = case_7("#toast", "Saved").to_string();
    see_scripts(dir.path(), &body);
    let (status, out) = save(body).await;
    assert_eq!((status, out.as_str()), (400, v2_lib::autorun::edits::NEEDS_RECORDS_KEPT));
    // Changed, no edits.
    let mut changed = case_7("#toast", "Saved");
    changed[0]["needs_records"] = serde_json::json!([{ "setup": "Rating scale", "why": "another reason" }]);
    let (status, out) = save(changed.to_string()).await;
    assert_eq!((status, out.as_str()), (400, v2_lib::autorun::edits::NEEDS_RECORDS_KEPT));
    assert_eq!(load_script(dir.path(), 7).unwrap().unwrap().needs_records.len(), 1, "nothing was written");
}

#[tokio::test]
async fn a_needed_record_whose_setup_is_gone_may_be_dropped_by_a_repair() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    let (_server, client) = case_7_needing_a_record(&dir).await;
    std::fs::remove_file(v2_lib::autorun::setups::setups_path(dir.path(), "acme", "Web")).unwrap();
    let body = case_7("#toast", "Saved").to_string();
    see_scripts(dir.path(), &body);
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert!(load_script(dir.path(), 7).unwrap().unwrap().needs_records.is_empty());
}

// ------------------------------------------------ a failed discovery start frees its case

async fn start_as(id: &str, case_id: i32) -> (u16, String) {
    use v2_lib::autorun::agents::{AgentKey, Caller};
    let key = AgentKey { id: id.to_string(), name: None };
    let body = serde_json::json!({ "case_id": case_id, "account": "nobody-saved-this" }).to_string();
    v2_lib::ai_bridge::route_as(&Caller::Agent(key), &ctx(), None, "POST", "/autorun-discover-start", &body, "1.0.0").await
}

fn register_agent(id: &str) -> v2_lib::autorun::agents::AgentKey {
    use v2_lib::autorun::agents::{self, AgentHeaders, AgentKey};
    let now = v2_lib::autorun::sessions::now_ms();
    let h = AgentHeaders { id: Some(id.into()), pid: Some(4242), client: Some("claude-code".into()), name: None };
    agents::note_call(&h.caller(), &h, now);
    AgentKey { id: id.into(), name: None }
}

const START_A: &str = "0123456789abcdef0123456789abcdef";
const START_B: &str = "1123456789abcdef0123456789abcdef";

#[tokio::test]
async fn a_failed_discovery_start_lets_go_of_the_case_it_claimed() {
    use v2_lib::autorun::{agents, claims};
    let _a = crate::serial::agents();
    let _l = crate::serial::log_tail();
    let _r = crate::serial::autorun();
    let dir = TempDir::new();
    set_root(dir.path().to_path_buf());
    agents::clear();
    claims::clear();
    let a = register_agent(START_A);
    register_agent(START_B);
    let (status, out) = start_as(START_A, 135421).await;
    assert!(status >= 400 && !out.contains("being worked on"), "{status} {out}");
    assert_eq!(claims::holder(135421, v2_lib::autorun::sessions::now_ms()), None, "A's failed start ended its hold ({a:?})");
    let lines: Vec<String> = v2_lib::applog::recent(500).into_iter().map(|l| l.message).collect();
    assert!(lines.iter().any(|m| m == "Auto Test: case 135421's hold ended - its discovery did not start"), "{lines:?}");
    let (_, out) = start_as(START_B, 135421).await;
    assert!(!out.contains("is being worked on by"), "{out}");
    agents::clear();
    claims::clear();
}

#[tokio::test]
async fn a_failed_start_keeps_a_hold_made_earlier() {
    use v2_lib::autorun::{agents, claims};
    let _a = crate::serial::agents();
    let _l = crate::serial::log_tail();
    let _r = crate::serial::autorun();
    let dir = TempDir::new();
    set_root(dir.path().to_path_buf());
    agents::clear();
    claims::clear();
    let a = register_agent(START_A);
    register_agent(START_B);
    claims::claim(&a, 135421, v2_lib::autorun::sessions::now_ms()).unwrap();
    let (status, out) = start_as(START_A, 135421).await;
    assert!(status >= 400 && !out.contains("being worked on"), "{status} {out}");
    let (status, out) = start_as(START_B, 135421).await;
    assert_eq!(status, 409, "{out}");
    assert!(out.contains("is being worked on by Assistant 1"), "{out}");
    agents::clear();
    claims::clear();
}

#[tokio::test]
async fn a_start_refused_for_want_of_a_browser_lets_go_of_its_case() {
    use v2_lib::autorun::{agents, claims, slots::SlotNo};
    let _a = crate::serial::agents();
    let _l = crate::serial::log_tail();
    let _r = crate::serial::autorun();
    let dir = TempDir::new();
    set_root(dir.path().to_path_buf());
    agents::clear();
    claims::clear();
    v2_lib::commands::autorun_slots::clear();
    register_agent(START_A);
    // Five browsers are allowed by default, so main and four extras are bound.
    for (n, id) in [
        (0, "2123456789abcdef0123456789abcdef"),
        (1, "3123456789abcdef0123456789abcdef"),
        (2, "4123456789abcdef0123456789abcdef"),
        (3, "5123456789abcdef0123456789abcdef"),
        (4, "6123456789abcdef0123456789abcdef"),
    ] {
        let other = register_agent(id);
        v2_lib::commands::autorun_slots::bind(SlotNo(n), &other);
    }
    let (status, out) = start_as(START_A, 135421).await;
    assert_eq!(status, 409, "{out}");
    assert!(out.contains("are open already"), "{out}");
    assert_eq!(claims::holder(135421, v2_lib::autorun::sessions::now_ms()), None);
    agents::clear();
    claims::clear();
    v2_lib::commands::autorun_slots::clear();
}

/// Backlog 86 and 87: a saved script is read as it was sent. A key an action
/// does not have (`repeat` on a `press_key`, a typo) is refused with the keys
/// it takes, a `screenshot` is refused as a discovery action, and nothing is
/// written for either.
#[tokio::test]
async fn a_save_refuses_unknown_action_keys_and_a_screenshot() {
    let dir = TempDir::new();
    let _root = crate::serial::autorun();
    set_root(dir.path().to_path_buf());
    let (_server, client) = client_with_cases(&[(7, "Save a rating", &["", "A toast says Saved"])]).await;
    let scripts = case_7("#toast", "Saved");
    see_scripts(dir.path(), &scripts.to_string());

    let mut stray = scripts.clone();
    stray[0]["steps"][1]["actions"][1] = serde_json::json!({ "kind": "press_key", "key": "Tab", "repeat": 12 });
    let body = tool_body(serde_json::json!({ "scripts": stray }));
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!((status, out.as_str()), (400, "case 7: press_key does not take repeat - it takes: key, times"));

    let mut nested = scripts.clone();
    nested[0]["steps"][1]["actions"][1] = serde_json::json!({
        "kind": "when_visible", "selector": "#b",
        "then": [{ "kind": "click", "selector": "#c", "forced": true }]
    });
    let body = tool_body(serde_json::json!({ "scripts": nested }));
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!((status, out.as_str()), (400, "case 7: click does not take forced - it takes: selector"));

    let mut shot = scripts.clone();
    shot[0]["steps"][1]["actions"][1] = serde_json::json!({ "kind": "screenshot" });
    let body = tool_body(serde_json::json!({ "scripts": shot }));
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(
        (status, out.as_str()),
        (400, "case 7: screenshot is a discovery action: a saved script takes its pictures when a step fails")
    );
    assert_eq!(load_script(dir.path(), 7).unwrap(), None, "a refused script was saved");

    // The same script without the stray key saves.
    let body = tool_body(serde_json::json!({ "scripts": scripts }));
    let (status, out) = route(&ctx(), Some(&client), "POST", "/autorun-script", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
}
