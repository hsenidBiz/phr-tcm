//! A Stop that lands while a step's own trip waits for the home page is a
//! stop wherever the trip was made from: the case proposes nothing, and the
//! step says `AFTER_STOP` as it stands, which is what a replay reads.

use crate::autorun_home_ready::{recipe_value, site};
use crate::common::{account, quick};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use v2_lib::autorun::lease::{Held, Holder};
use v2_lib::autorun::nav::{ModulePath, Route};
use v2_lib::autorun::recipe::{save_recipe, SignInRecipe};
use v2_lib::autorun::runner::AFTER_STOP;
use v2_lib::autorun::replay::propose;
use v2_lib::autorun::{CaseRecord, CaseScript, StepRecord};
use v2_lib::browser::actions::ActionOutcome;

const ORG: &str = "acme";
const PROJECT: &str = "Web";

/// A passing check, then `step2`: its click on `#save` takes the home
/// page's content away, and the Stop arrives while a trip waits for it.
async fn stopped_in(step2: Value) -> CaseRecord {
    stopped_after(0, step2).await
}

/// The recipe with `#loader` as its loading indicator.
fn loading_recipe() -> SignInRecipe {
    let mut v = recipe_value();
    v["wait_while_shown"] = json!([ { "name": "page loader", "shown": { "css": "#loader" } } ]);
    serde_json::from_value(v).unwrap()
}

/// `stopped_in`, the click on `#save` also putting a loader up for `loads` ms.
async fn stopped_after(loads: usize, step2: Value) -> CaseRecord {
    let _leases = crate::serial::account_leases();
    let dir = tempfile::tempdir().unwrap();
    let recipe = loading_recipe();
    save_recipe(dir.path(), ORG, PROJECT, &recipe).unwrap();
    v2_lib::autorun::accounts::save_accounts(dir.path(), &[account()]).unwrap();
    let (mut d, s) = site(0);
    s.gone_on_save.store(true, Ordering::SeqCst);
    s.loads_for.store(loads, Ordering::SeqCst);
    let script: CaseScript = serde_json::from_value(json!({
        "case_id": 7, "title": "Save", "steps": [
            { "step_number": 1, "actions": [ { "kind": "expect_visible", "selector": { "css": "#ok" } } ] },
            { "step_number": 2, "actions": step2 }
        ]
    }))
    .unwrap();
    let path: ModulePath = serde_json::from_value(json!({
        "module": "Leave", "clicks": [ { "css": "#leave" } ], "arrived": "/hr/leave",
        "recorded": "2026-12-29T10:00:00Z"
    }))
    .unwrap();
    let route = Route::new(&recipe, path);
    let mut lease = Held::new(Holder::Case { run: String::new() }, quick().lease_wait());
    let record = v2_lib::autorun::replay::run_case_as(
        &mut d, dir.path(), ORG, PROJECT, &mut lease, &script, None, Some(&route), &quick(), &s.stop, false, &mut |_| {},
    )
    .await;
    assert!(s.stop.load(Ordering::SeqCst), "the Stop never came: {:?}", record.steps);
    record
}

fn assert_stopped(record: &CaseRecord) {
    assert_eq!(record.proposed, "", "{:?}", record.steps);
    let said: Vec<&str> =
        record.steps.iter().filter(|r| r.step_number == 2).flat_map(|r| &r.outcomes).map(|o| o.detail.as_str()).collect();
    assert!(said.iter().any(|d| *d == AFTER_STOP), "{said:?}");
}

fn save() -> Value {
    json!({ "kind": "click", "selector": { "css": "#save" } })
}

fn back() -> Value {
    json!({ "kind": "return_to_area" })
}

#[tokio::test]
async fn in_a_return_to_area() {
    assert_stopped(&stopped_in(json!([save(), back()])).await);
}

#[tokio::test]
async fn in_a_return_to_area_inside_a_guard() {
    let guard = json!({ "kind": "when_visible", "selector": { "css": "#x" }, "then": [ back() ] });
    assert_stopped(&stopped_in(json!([save(), guard])).await);
}

#[tokio::test]
async fn in_a_return_to_area_inside_a_loop() {
    let again = json!({ "kind": "repeat_while_visible", "selector": { "css": "#row" }, "max": 1, "then": [ back() ] });
    assert_stopped(&stopped_in(json!([save(), again])).await);
}

#[tokio::test]
async fn in_the_trip_back_after_a_sign_in_inside_the_case() {
    let sign_in = json!({ "kind": "sign_in", "account": account().key });
    assert_stopped(&stopped_in(json!([save(), sign_in])).await);
}

/// What comes after the stopped trip is stopped too, not "the area was not
/// reached".
#[tokio::test]
async fn and_the_actions_after_it_say_the_stop() {
    let record = stopped_in(json!([save(), back(), save()])).await;
    let step = record.steps.iter().find(|r| r.step_number == 2).unwrap();
    let after: Vec<&str> = step.outcomes[1..].iter().map(|o| o.detail.as_str()).collect();
    assert_eq!(after, vec![AFTER_STOP, AFTER_STOP]);
}

// ------------------------------- a loader waited out before the Stop came

/// Long enough that the wait is said on the outcome.
const LOADS_MS: usize = 1_300;

fn when_x(then: Value) -> Value {
    json!({ "kind": "when_visible", "selector": { "css": "#x" }, "then": then })
}

#[tokio::test]
async fn a_guard_that_waited_for_a_loader_still_says_the_stop() {
    assert_stopped(&stopped_after(LOADS_MS, json!([save(), when_x(json!([back()]))])).await);
}

#[tokio::test]
async fn a_nested_guard_that_waited_for_a_loader_still_says_the_stop() {
    let outer = when_x(json!([save(), when_x(json!([back()]))]));
    assert_stopped(&stopped_after(LOADS_MS, json!([outer])).await);
}

#[tokio::test]
async fn a_loop_that_waited_for_a_loader_still_says_the_stop() {
    let again = json!({ "kind": "repeat_while_visible", "selector": { "css": "#row" }, "max": 1,
                        "then": [ save(), when_x(json!([back()])) ] });
    assert_stopped(&stopped_after(LOADS_MS, json!([again])).await);
}

// ------------------------------------------------------------ the proposal

fn checked_script() -> CaseScript {
    serde_json::from_value(json!({
        "case_id": 7, "title": "Save", "steps": [
            { "step_number": 1, "actions": [ { "kind": "expect_visible", "selector": { "css": "#ok" } } ] },
            { "step_number": 2, "actions": [ save() ] }
        ]
    }))
    .unwrap()
}

fn ran(step_number: i32, outcome: ActionOutcome) -> StepRecord {
    StepRecord {
        step_number,
        outcomes: vec![outcome],
        screenshot: None,
        downloads: Vec::new(),
        tab: None,
        dialog: None,
        components: Vec::new(),
        duration_ms: None,
    }
}

/// Whatever words were added to a stopped action, the case is not Passed.
#[test]
fn a_stopped_action_with_extra_words_is_never_passed() {
    let stopped = ActionOutcome::failed(format!("{AFTER_STOP} (waited 2 s for page loader)"));
    let steps = [ran(1, ActionOutcome::passed("#ok is visible")), ran(2, stopped.clone())];
    assert_eq!(propose(&checked_script(), &steps, None, false).verdict, "");
    // A failure before the Stop is still the case's.
    let steps = [ran(1, ActionOutcome::failed("#ok not found")), ran(2, stopped)];
    assert_eq!(propose(&checked_script(), &steps, None, false).verdict, "Failed");
}

// -------------------------------------------------------------- the replay

#[tokio::test]
async fn a_replay_through_a_guard_that_waited_says_it_was_stopped() {
    use v2_lib::autorun::nav::{save_nav, NavFile};
    use v2_lib::autorun::preconditions::{NoDb, PreconditionDb};
    use v2_lib::autorun::replay_to::{replay_to_checked, ReplayEnd, ReplayRequest, ReplayState};
    let _leases = crate::serial::account_leases();
    let dir = tempfile::tempdir().unwrap();
    let recipe = loading_recipe();
    save_recipe(dir.path(), ORG, PROJECT, &recipe).unwrap();
    v2_lib::autorun::accounts::save_accounts(dir.path(), &[account()]).unwrap();
    let area: ModulePath = serde_json::from_value(json!({
        "module": "Leave", "clicks": [ { "css": "#leave" } ], "arrived": "/hr/leave",
        "recorded": "2026-12-29T10:00:00Z"
    }))
    .unwrap();
    let nav = NavFile { direct_urls: false, modules: vec![area], save_words: vec![], protected: vec![] };
    save_nav(dir.path(), ORG, PROJECT, &nav).unwrap();
    let script: CaseScript = serde_json::from_value(json!({
        "case_id": 7, "title": "Save", "account": account().key, "area": "Leave", "steps": [
            { "step_number": 1, "actions": [ { "kind": "expect_visible", "selector": { "css": "#ok" } } ] },
            { "step_number": 2, "actions": [ save(), when_x(json!([back()])) ] },
            { "step_number": 3, "actions": [ save() ] }
        ]
    }))
    .unwrap();
    v2_lib::autorun::store::save_script(dir.path(), &script).unwrap();
    let (d, s) = site(0);
    s.gone_on_save.store(true, Ordering::SeqCst);
    s.loads_for.store(LOADS_MS, Ordering::SeqCst);
    let state = std::sync::Arc::new(ReplayState::new());
    let (stop, heard) = (s.stop.clone(), state.clone());
    let mut d = d.answering_first(move |_, _| {
        if stop.load(Ordering::SeqCst) {
            heard.cancel.store(true, Ordering::SeqCst);
        }
        None
    });
    let (mut signed, mut lease, mut guarded) = (None, Held::supervised(), None);
    let end = replay_to_checked(
        &mut d,
        &mut v2_lib::autorun::setup::NoBrowsers::<crate::common::ScriptedDriver>::default(),
        dir.path(),
        ORG,
        PROJECT,
        &ReplayRequest { case_id: 7, step: 3, db_read_access: false },
        &mut signed,
        &mut lease,
        &mut guarded,
        true,
        &quick(),
        &state,
        || -> PreconditionDb<NoDb> { PreconditionDb::ReadingOff },
        |_, _| {},
    )
    .await;
    assert_eq!(end, ReplayEnd::Stopped { step: 2 });
}
