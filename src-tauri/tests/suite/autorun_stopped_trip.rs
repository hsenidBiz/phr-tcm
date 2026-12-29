//! A Stop that lands while a step's own trip waits for the home page is a
//! stop wherever the trip was made from: the case proposes nothing, and the
//! step says `AFTER_STOP` as it stands, which is what a replay reads.

use crate::autorun_home_ready::{recipe, site};
use crate::common::{account, quick};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use v2_lib::autorun::lease::{Held, Holder};
use v2_lib::autorun::nav::{ModulePath, Route};
use v2_lib::autorun::recipe::save_recipe;
use v2_lib::autorun::runner::AFTER_STOP;
use v2_lib::autorun::{CaseRecord, CaseScript};

const ORG: &str = "acme";
const PROJECT: &str = "Web";

/// A passing check, then `step2`: its click on `#save` takes the home
/// page's content away, and the Stop arrives while a trip waits for it.
async fn stopped_in(step2: Value) -> CaseRecord {
    let _leases = crate::serial::account_leases();
    let dir = tempfile::tempdir().unwrap();
    save_recipe(dir.path(), ORG, PROJECT, &recipe()).unwrap();
    v2_lib::autorun::accounts::save_accounts(dir.path(), &[account()]).unwrap();
    let (mut d, s) = site(0);
    s.gone_on_save.store(true, Ordering::SeqCst);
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
    let route = Route::new(&recipe(), path);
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
