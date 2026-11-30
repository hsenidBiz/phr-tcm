//! Expectations look again until they hold or time runs out, and a failure
//! says what was actually seen.

use crate::common;

use common::{FakePage, ScriptedDriver};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use v2_lib::browser::actions::{execute_with, Action};
use v2_lib::browser::cdp::CdpError;
use v2_lib::browser::expect::{expect, Check};
use v2_lib::browser::locator::Target;
use v2_lib::browser::timing::Timing;

fn quick() -> Timing {
    Timing { action_ms: 300, expect_ms: 250, nav_ms: 300, poll_ms: 10, highlight_ms: 0, lease_wait_ms: 300 }
}

fn action(v: serde_json::Value) -> Action {
    serde_json::from_value(v).unwrap()
}

fn timeout_of(method: &str) -> CdpError {
    CdpError::Timeout { what: method.to_string(), ms: 50 }
}

#[tokio::test]
async fn visible_holds_once_the_element_shows_up() {
    let mut d = FakePage { appears_on_look: 3, ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &action(json!({ "kind": "expect_visible", "selector": { "css": "#toast" } })), &quick()).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(out.detail, "#toast is visible");
}

#[tokio::test]
async fn visible_fails_with_what_it_saw() {
    let mut d = FakePage { found: 0, ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &action(json!({ "kind": "expect_visible", "selector": { "css": "#toast" } })), &quick()).await;
    assert!(!out.ok);
    assert!(out.detail.contains("250ms") && out.detail.contains("#toast") && out.detail.contains("is not on the page"), "{}", out.detail);

    // A legacy selector has no visibility filter of its own, so the
    // expectation checks: there, but not showing, is not visible.
    let mut d = FakePage { visible: false, ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &action(json!({ "kind": "expect_visible", "selector": "#toast" })), &quick()).await;
    assert!(!out.ok && out.detail.contains("is there but cannot be seen"), "{}", out.detail);
}

/// `expect_visible` on a locator that matches several elements must not
/// silently pick the first one - it has to say the match is ambiguous,
/// the same way the text and attribute checks already do.
#[tokio::test]
async fn visible_rejects_an_ambiguous_match() {
    let mut d = FakePage { found: 3, ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &action(json!({ "kind": "expect_visible", "selector": { "css": "button" } })), &quick()).await;
    assert!(!out.ok && out.detail.contains("matched 3 elements"), "{}", out.detail);
}

#[tokio::test]
async fn hidden_holds_when_nothing_can_be_seen() {
    let mut d = FakePage { found: 0, ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &action(json!({ "kind": "expect_hidden", "selector": { "role": "dialog" } })), &quick()).await;
    assert!(out.ok, "{}", out.detail);

    let mut d = FakePage::default().driver();
    let out = execute_with(&mut d, &action(json!({ "kind": "expect_hidden", "selector": { "css": "#spinner" } })), &quick()).await;
    assert!(!out.ok && out.detail.contains("is still visible"), "{}", out.detail);
}

/// The text settles after a moment, the way a saved record's name does.
#[tokio::test]
async fn text_is_compared_after_collapsing_whitespace_and_retried() {
    let mut d = FakePage { texts: vec!["Saving...", "  Custom   4-Point\n"], ..FakePage::default() }.driver();
    let out = execute_with(
        &mut d,
        &action(json!({ "kind": "expect_text", "selector": { "css": "h2" }, "equals": "Custom 4-Point" })),
        &quick(),
    )
    .await;
    assert!(out.ok, "{}", out.detail);
}

#[tokio::test]
async fn a_text_mismatch_shows_both_sides() {
    let mut d = FakePage { texts: vec!["Custom 5-Point"], ..FakePage::default() }.driver();
    let out = execute_with(
        &mut d,
        &action(json!({ "kind": "expect_text", "selector": { "css": "h2" }, "equals": "Custom 4-Point" })),
        &quick(),
    )
    .await;
    assert!(!out.ok);
    assert!(out.detail.contains("\"Custom 4-Point\"") && out.detail.contains("\"Custom 5-Point\""), "{}", out.detail);
}

#[tokio::test]
async fn contains_text_is_a_substring_and_case_matters() {
    let mut d = FakePage { texts: vec!["Rating method saved successfully"], ..FakePage::default() }.driver();
    let yes = action(json!({ "kind": "expect_contains_text", "selector": { "css": ".toast" }, "value": "saved successfully" }));
    assert!(execute_with(&mut d, &yes, &quick()).await.ok);
    let no = action(json!({ "kind": "expect_contains_text", "selector": { "css": ".toast" }, "value": "Saved Successfully" }));
    assert!(!execute_with(&mut d, &no, &quick()).await.ok);
}

/// Reading "the" text of three elements would be a guess.
#[tokio::test]
async fn a_text_expectation_needs_exactly_one_element() {
    let mut d = FakePage { found: 3, ..FakePage::default() }.driver();
    let out = execute_with(
        &mut d,
        &action(json!({ "kind": "expect_text", "selector": { "css": "li" }, "equals": "one" })),
        &quick(),
    )
    .await;
    assert!(!out.ok && out.detail.contains("matched 3 elements"), "{}", out.detail);
}

#[tokio::test]
async fn count_says_how_many_it_found() {
    let mut d = FakePage { found: 3, ..FakePage::default() }.driver();
    let three = action(json!({ "kind": "expect_count", "selector": { "css": "tbody tr" }, "equals": 3 }));
    assert!(execute_with(&mut d, &three, &quick()).await.ok);
    let two = action(json!({ "kind": "expect_count", "selector": { "css": "tbody tr" }, "equals": 2 }));
    let out = execute_with(&mut d, &two, &quick()).await;
    assert!(!out.ok && out.detail.contains("expected 2") && out.detail.contains("counted 3"), "{}", out.detail);
    // Zero is a real expectation: "the row is gone".
    let mut d = FakePage { found: 0, ..FakePage::default() }.driver();
    let none = action(json!({ "kind": "expect_count", "selector": { "css": "tbody tr" }, "equals": 0 }));
    assert!(execute_with(&mut d, &none, &quick()).await.ok);
}

#[tokio::test]
async fn attribute_compares_and_reports_a_missing_one() {
    let check = action(json!({ "kind": "expect_attribute", "selector": { "css": "#agree" }, "name": "aria-checked", "equals": "true" }));
    let mut d = FakePage { attribute: Some("true"), ..FakePage::default() }.driver();
    assert!(execute_with(&mut d, &check, &quick()).await.ok);
    let mut d = FakePage { attribute: None, ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &check, &quick()).await;
    assert!(!out.ok && out.detail.contains("has no aria-checked"), "{}", out.detail);
}

/// `absent: true` passes when the element has no such attribute and fails
/// naming the value it has; it takes the place of `equals`, never both.
#[tokio::test]
async fn an_absent_attribute_passes_only_when_it_is_not_there() {
    let check = action(json!({ "kind": "expect_attribute", "selector": { "css": "#toggle" }, "name": "aria-pressed", "absent": true }));
    let mut d = FakePage { attribute: None, ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &check, &quick()).await;
    assert!(out.ok && out.detail == "#toggle has no aria-pressed attribute", "{}", out.detail);
    let mut d = FakePage { attribute: Some("false"), ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &check, &quick()).await;
    assert!(!out.ok && out.detail.contains("still has aria-pressed=\"false\""), "{}", out.detail);

    let both = action(json!({ "kind": "expect_attribute", "selector": "#t", "name": "x", "equals": "1", "absent": true }));
    assert_eq!(both.validate().unwrap_err(), v2_lib::browser::actions::ATTRIBUTE_EQUALS_OR_ABSENT);
    let neither = action(json!({ "kind": "expect_attribute", "selector": "#t", "name": "x" }));
    assert_eq!(neither.validate().unwrap_err(), v2_lib::browser::actions::ATTRIBUTE_NEEDS_ONE);
    // `absent` is written only when it is set, and `equals` only when given,
    // so a script saved before either existed reads back as it was written.
    let old = json!({ "kind": "expect_attribute", "selector": "#t", "name": "x", "equals": "" });
    assert_eq!(serde_json::to_value(action(old.clone())).unwrap(), old);
    assert_eq!(serde_json::to_value(&check).unwrap()["absent"], true);
    assert!(serde_json::to_value(&check).unwrap().get("equals").is_none());
}

/// `expect_enabled` and `expect_disabled` read one element's state, say why
/// it is disabled, and need exactly one match.
#[tokio::test]
async fn enabled_and_disabled_read_one_elements_state() {
    let enabled = action(json!({ "kind": "expect_enabled", "selector": { "css": "#save" } }));
    let disabled = action(json!({ "kind": "expect_disabled", "selector": { "css": "#save" } }));
    let mut d = FakePage::default().driver();
    let out = execute_with(&mut d, &enabled, &quick()).await;
    assert!(out.ok && out.detail == "#save is enabled", "{}", out.detail);
    let out = execute_with(&mut d, &disabled, &quick()).await;
    assert!(!out.ok && out.detail.ends_with(" is enabled"), "{}", out.detail);

    let mut d = FakePage { disabled_why: "it has aria-disabled=\"true\"", ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &disabled, &quick()).await;
    assert!(out.ok && out.detail == "#save is disabled: it has aria-disabled=\"true\"", "{}", out.detail);
    let out = execute_with(&mut d, &enabled, &quick()).await;
    assert!(!out.ok && out.detail.contains("is disabled: it has aria-disabled"), "{}", out.detail);

    let mut d = FakePage { found: 2, ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &enabled, &quick()).await;
    assert!(!out.ok && out.detail.contains("matched 2 elements"), "{}", out.detail);
    assert!(enabled.is_check() && disabled.is_check());
    assert_eq!(enabled.kind(), "expect_enabled");
    assert_eq!(disabled.kind(), "expect_disabled");
}

/// `expect_checked` reads one box's live state: ticked, clear, partly
/// ticked (never either), or no checked state at all. `checked` is true
/// when left out, and written back as given.
#[tokio::test]
async fn checked_reads_one_boxs_live_state() {
    use v2_lib::browser::expect::{IS_CHECKED, IS_MIXED, IS_NOT_CHECKED, MATCHES_A_CONTAINER, NOT_CHECKABLE};
    let ticked = action(json!({ "kind": "expect_checked", "selector": { "css": "#agree" } }));
    let clear = action(json!({ "kind": "expect_checked", "selector": { "css": "#agree" }, "checked": false }));
    assert_eq!(serde_json::to_value(&ticked).unwrap()["checked"], true);
    assert!(ticked.is_check() && clear.is_check());
    assert_eq!(ticked.kind(), "expect_checked");

    let mut d = FakePage { checked: Some("true"), ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &ticked, &quick()).await;
    assert!(out.ok && out.detail == format!("#agree {IS_CHECKED}"), "{}", out.detail);
    let out = execute_with(&mut d, &clear, &quick()).await;
    assert!(!out.ok && out.detail.contains(IS_CHECKED), "{}", out.detail);

    let mut d = FakePage { checked: Some("false"), ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &clear, &quick()).await;
    assert!(out.ok && out.detail == format!("#agree {IS_NOT_CHECKED}"), "{}", out.detail);
    let out = execute_with(&mut d, &ticked, &quick()).await;
    assert!(!out.ok && out.detail.contains(IS_NOT_CHECKED), "{}", out.detail);

    let mut d = FakePage { checked: Some("mixed"), ..FakePage::default() }.driver();
    for a in [&ticked, &clear] {
        let out = execute_with(&mut d, a, &quick()).await;
        assert!(!out.ok && out.detail.contains(IS_MIXED), "{}", out.detail);
    }
    let mut d = FakePage::default().driver();
    let out = execute_with(&mut d, &ticked, &quick()).await;
    assert!(!out.ok && out.detail.contains(NOT_CHECKABLE), "{}", out.detail);
    let mut d = FakePage { checked: Some("container:2"), ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &ticked, &quick()).await;
    assert!(!out.ok && out.detail.contains(MATCHES_A_CONTAINER), "{}", out.detail);
    let mut d = FakePage { found: 2, checked: Some("true"), ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &ticked, &quick()).await;
    assert!(!out.ok && out.detail.contains("matched 2 elements"), "{}", out.detail);
}


/// Backlog 74: a switch drawn as a wrapper holding exactly one box is read
/// through that box's live state, and the outcome says so. `CHECKED_JS`
/// answers `inside:<state>` for it.
#[tokio::test]
async fn a_container_with_one_box_is_read_through_that_box() {
    use v2_lib::browser::expect::{IS_CHECKED, IS_NOT_CHECKED};
    let ticked = action(json!({ "kind": "expect_checked", "selector": { "css": ".switch" } }));
    let clear = action(json!({ "kind": "expect_checked", "selector": { "css": ".switch" }, "checked": false }));
    let mut d = FakePage { checked: Some("inside:true"), ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &ticked, &quick()).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(out.detail, format!(".switch {IS_CHECKED} (read the switch inside .switch)"));
    let out = execute_with(&mut d, &clear, &quick()).await;
    assert!(!out.ok && out.detail.contains(IS_CHECKED) && out.detail.contains("read the switch inside"), "{}", out.detail);
    let mut d = FakePage { checked: Some("inside:false"), ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &clear, &quick()).await;
    assert!(out.ok && out.detail.contains(IS_NOT_CHECKED) && out.detail.contains("(read the switch inside .switch)"), "{}", out.detail);
    let mut d = FakePage { checked: Some("inside:mixed"), ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &ticked, &quick()).await;
    assert!(!out.ok && out.detail.contains("partly checked"), "{}", out.detail);
}

/// Two or more boxes inside: still refused, and the refusal says how many.
#[tokio::test]
async fn a_container_with_two_boxes_is_still_refused() {
    use v2_lib::browser::expect::MATCHES_A_CONTAINER;
    let ticked = action(json!({ "kind": "expect_checked", "selector": { "css": ".switches" } }));
    for n in [2, 5] {
        let answer: &'static str = if n == 2 { "container:2" } else { "container:5" };
        let mut d = FakePage { checked: Some(answer), ..FakePage::default() }.driver();
        let out = execute_with(&mut d, &ticked, &quick()).await;
        assert!(!out.ok && !out.harness, "{}", out.detail);
        assert!(out.detail.contains(MATCHES_A_CONTAINER), "{}", out.detail);
        assert!(out.detail.contains(&format!("holding {n} boxes - point at one")), "{}", out.detail);
    }
}
#[tokio::test]
async fn its_own_timeout_wins_over_the_default() {
    let mut d = FakePage { found: 0, ..FakePage::default() }.driver();
    let out = execute_with(
        &mut d,
        &action(json!({ "kind": "expect_visible", "selector": { "css": "#x" }, "timeout_ms": 40 })),
        &quick(),
    )
    .await;
    assert!(out.detail.contains("40ms"), "{}", out.detail);
}

/// A locator keeps only what a person could see, so an element that IS in
/// the page but hidden resolves to nothing - and "is not on the page" is
/// then a lie that sends someone looking for a selector bug. Asked again
/// including hidden elements, the honest answer is reachable.
#[tokio::test]
async fn a_hidden_element_is_not_reported_as_missing() {
    // Answers the visible-only look with nothing and the second look with
    // one element, the way a `display:none` element really behaves.
    let asked_for_visible = Arc::new(AtomicBool::new(true));
    let flag = asked_for_visible.clone();
    let mut d = ScriptedDriver::new(move |method, params| match method {
        "Runtime.evaluate" => Ok(json!({ "result": { "objectId": "doc" } })),
        "Runtime.callFunctionOn" => {
            // CSS_JS takes (selector, visibleOnly).
            flag.store(params["arguments"][1]["value"].as_bool().unwrap_or(true), Ordering::SeqCst);
            Ok(json!({ "result": { "objectId": "arr" } }))
        }
        "Runtime.getProperties" => {
            let found: Value = if flag.load(Ordering::SeqCst) {
                json!([])
            } else {
                json!([{ "name": "0", "value": { "objectId": "el-0" } }])
            };
            Ok(json!({ "result": found }))
        }
        _ => Ok(json!({})),
    });
    let out = execute_with(
        &mut d,
        &action(json!({ "kind": "expect_visible", "selector": { "css": "#ghost" }, "timeout_ms": 40 })),
        &quick(),
    )
    .await;
    assert!(!out.ok);
    assert!(out.detail.contains("is there but cannot be seen"), "{}", out.detail);
    assert!(!out.detail.contains("is not on the page"), "{}", out.detail);
}

/// Every way out of the loop hands the deadline back, or the next action
/// inherits a budget that has already run out.
#[tokio::test]
async fn an_expectation_always_hands_its_deadline_back() {
    let visible = action(json!({ "kind": "expect_visible", "selector": { "css": "#toast" } }));

    let mut d = FakePage::default().driver();
    assert!(execute_with(&mut d, &visible, &quick()).await.ok);
    assert!(d.deadlines.first().is_some_and(Option::is_some), "it never set one");
    assert!(d.deadline_was_cleared(), "after success");

    let mut d = FakePage { found: 0, ..FakePage::default() }.driver();
    assert!(!execute_with(&mut d, &visible, &quick()).await.ok);
    assert!(d.deadline_was_cleared(), "after a page failure");

    let mut d = ScriptedDriver::new(|_, _| Err(CdpError::Closed));
    let out = execute_with(&mut d, &visible, &quick()).await;
    assert!(out.harness, "{}", out.detail);
    assert!(d.deadline_was_cleared(), "after a harness failure");
}

/// A single call that eats the whole budget and then times out never let
/// a single look complete either - the wait ending mid-call rather than
/// between two of them does not change that. This used to be misreported
/// with page wording ("waited 250ms: ..."); it is the browser's silence,
/// not a slow page, and is now said that way.
#[tokio::test]
async fn a_call_that_burns_the_whole_budget_with_no_look_is_the_harness() {
    let mut d = ScriptedDriver::new(|method, _| {
        std::thread::sleep(Duration::from_millis(350));
        Err(CdpError::Timeout { what: method.to_string(), ms: 350 })
    });
    let out = execute_with(
        &mut d,
        &action(json!({ "kind": "expect_visible", "selector": { "css": "#toast" } })),
        &quick(),
    )
    .await;
    assert!(!out.ok);
    assert!(out.harness, "no look ever completed: {}", out.detail);
    assert!(out.detail.contains("browser did not answer"), "{}", out.detail);
    assert!(d.deadline_was_cleared());
}

/// Not one look completed before the deadline - every call timed out - so
/// this is the browser's silence, not a missing element. Reporting it as
/// "not found" would send someone looking for a selector bug that was
/// never there.
#[tokio::test]
async fn a_browser_that_never_answers_is_not_reported_as_a_missing_element() {
    let mut d = ScriptedDriver::new(|method, _| Err(timeout_of(method)));
    let out = expect(&mut d, &Target::from("#save"), Check::Visible, 300, 50).await;
    assert!(!out.ok);
    assert!(out.harness, "no look completed, so this is the browser's failure");
    assert!(out.detail.contains("browser did not answer"), "{}", out.detail);
    assert!(!out.detail.contains("not found"), "{}", out.detail);
}

/// Once one look has completed (the browser answered, even if the
/// element was not yet there), later silence still ends the wait with
/// today's page wording, not a harness failure.
#[tokio::test]
async fn one_completed_look_keeps_the_page_wording() {
    // Not visible, so the first look holds neither element nor visibility
    // - a completed look reporting "is there but cannot be seen" - and
    // every call after it (starting with the very next `look`'s own
    // first call) goes silent. A full look here is 5 calls: the loop's
    // own `release`, then `resolve` (document, the css lookup, and
    // getProperties), then the visibility check.
    let page = FakePage { visible: false, ..FakePage::default() };
    let calls = AtomicUsize::new(0);
    let mut d = ScriptedDriver::new(move |method, params| {
        if calls.fetch_add(1, Ordering::SeqCst) < 5 {
            page.answer(method, params)
        } else {
            Err(timeout_of(method))
        }
    });
    let out = expect(&mut d, &Target::from("#never-there"), Check::Visible, 300, 50).await;
    assert!(!out.ok && !out.harness, "{}", out.detail);
    assert!(out.detail.starts_with("waited"), "{}", out.detail);
}

#[test]
fn an_expectation_is_validated_like_any_other_action() {
    assert!(action(json!({ "kind": "expect_visible", "selector": {} })).validate().is_err());
    assert!(action(json!({ "kind": "expect_attribute", "selector": "#a", "name": " ", "equals": "x" })).validate().is_err());
    // An empty expected text is legitimate: "the field is now empty".
    assert!(action(json!({ "kind": "expect_text", "selector": "#a", "equals": "" })).validate().is_ok());
    assert!(action(json!({ "kind": "expect_contains_text", "selector": "#a", "value": "" })).validate().is_err());
}

#[test]
fn a_pattern_is_refused_when_it_cannot_be_carried_or_fits_any_text() {
    let check = |p: &str| v2_lib::browser::pattern::check_pattern("expect_text", p);
    let carried = |what: &str| {
        format!("expect_text: \"matches\" uses {what}, which a Playwright export cannot carry - write the pattern without it")
    };
    assert_eq!(check("").unwrap_err(), "expect_text has an empty \"matches\" - it would match any text");
    assert_eq!(check("   ").unwrap_err(), "expect_text has an empty \"matches\" - it would match any text");
    assert_eq!(check(&"a".repeat(501)).unwrap_err(), "expect_text: \"matches\" is longer than 500 characters");
    assert!(check(&"a".repeat(500)).is_ok());
    assert_eq!(check("(?i)draft").unwrap_err(), carried("a (?...) flag or group other than (?:...)"));
    assert_eq!(check("\\Adraft").unwrap_err(), carried("\\A, \\z or \\Z"));
    assert_eq!(check("draft\\z").unwrap_err(), carried("\\A, \\z or \\Z"));
    assert_eq!(check("\\p{L}+").unwrap_err(), carried("\\p{...} or \\P{...}"));
    assert_eq!(check("[[:alpha:]]").unwrap_err(), carried("a [[:class:]]"));
    assert!(check("a{").unwrap_err().starts_with("expect_text: \"matches\" is not a valid pattern: "));
    let any = "expect_text: \"matches\" fits any text, even an empty one - write what the text must hold";
    assert_eq!(check(".*").unwrap_err(), any);
    for ok in ["^Draft \\(\\d+\\)$", "^$", "^\\(?\\d+\\)?$", "[(?]x", "(?:ab)+c", "\\\\Adraft"] {
        assert_eq!(check(ok), Ok(()), "{ok}");
    }
}

#[tokio::test]
async fn text_matches_a_pattern_on_the_collapsed_text() {
    let check = action(json!({ "kind": "expect_text", "selector": { "css": "#n" }, "matches": "^Showing 1-10 of \\d+$" }));
    let mut d = FakePage { texts: vec!["Showing  1-10 of 57"], ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &check, &quick()).await;
    assert!(out.ok, "{}", out.detail);
    // What a field holds is never in a pass: the sentence does not carry the text.
    assert_eq!(out.detail, "#n matches /^Showing 1-10 of \\d+$/");

    let mut d = FakePage { texts: vec!["Showing 1-10 of many"], ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &check, &quick()).await;
    assert!(!out.ok);
    assert!(out.detail.ends_with("expected text to match /^Showing 1-10 of \\d+$/ but saw \"Showing 1-10 of many\""), "{}", out.detail);
}

/// A password at least eight long passes `matches` without the password
/// reaching the outcome (passed outcomes are listed in the HTML report).
#[tokio::test]
async fn a_passing_text_match_does_not_carry_the_text() {
    let check = action(json!({ "kind": "expect_text", "selector": { "css": "#password" }, "matches": "^.{8,}$" }));
    let mut d = FakePage { texts: vec!["hunter2-hunter2"], ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &check, &quick()).await;
    assert!(out.ok, "{}", out.detail);
    assert!(!out.detail.contains("hunter2"), "{}", out.detail);
}

#[tokio::test]
async fn a_pattern_is_not_anchored_unless_written() {
    let pattern = |p: &str| action(json!({ "kind": "expect_text", "selector": { "css": "#n" }, "matches": p }));
    let mut d = FakePage { texts: vec!["Draft (3)"], ..FakePage::default() }.driver();
    assert!(execute_with(&mut d, &pattern("Draft"), &quick()).await.ok);
    assert!(!execute_with(&mut d, &pattern("^raft"), &quick()).await.ok);
}

#[tokio::test]
async fn attribute_matches_a_pattern_and_names_a_missing_attribute() {
    let check = action(json!({ "kind": "expect_attribute", "selector": { "css": "#b" }, "name": "aria-label", "matches": "^View " }));
    let mut d = FakePage { attribute: Some("View A"), ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &check, &quick()).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(out.detail, "#b has aria-label=\"View A\", matching /^View /");
    let mut d = FakePage { attribute: None, ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &check, &quick()).await;
    assert!(!out.ok && out.detail.ends_with("has no aria-label attribute"), "{}", out.detail);
    let mut d = FakePage { attribute: Some("Edit x"), ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &check, &quick()).await;
    assert!(!out.ok && out.detail.ends_with("expected aria-label=/^View / but saw \"Edit x\""), "{}", out.detail);
}

#[tokio::test]
async fn count_bounds_pass_and_fail_with_the_count_seen() {
    let bound = |k: &str, n: u32| action(json!({ "kind": "expect_count", "selector": { "css": "li" }, k: n }));
    let mut d = FakePage { found: 3, ..FakePage::default() }.driver();
    let out = execute_with(&mut d, &bound("at_least", 2), &quick()).await;
    assert!(out.ok && out.detail.starts_with("counted 3: "), "{}", out.detail);
    let out = execute_with(&mut d, &bound("at_least", 4), &quick()).await;
    assert!(!out.ok && out.detail.ends_with("expected at least 4, counted 3"), "{}", out.detail);
    let out = execute_with(&mut d, &bound("at_most", 3), &quick()).await;
    assert!(out.ok && out.detail.starts_with("counted 3: "), "{}", out.detail);
    let out = execute_with(&mut d, &bound("at_most", 2), &quick()).await;
    assert!(!out.ok && out.detail.ends_with("expected at most 2, counted 3"), "{}", out.detail);
}

/// `at_most` passes on too few, so the first empty looks of a list still
/// loading must not pass it: the count has to hold still first.
#[tokio::test]
async fn at_most_waits_for_the_count_to_hold_still() {
    let mut d = FakePage { found: 3, appears_on_look: 3, ..FakePage::default() }.driver();
    let check = action(json!({ "kind": "expect_count", "selector": { "css": "li" }, "at_most": 5, "timeout_ms": 3000 }));
    let began = std::time::Instant::now();
    let out = execute_with(&mut d, &check, &quick()).await;
    assert!(out.ok && out.detail.starts_with("counted 3:"), "{}", out.detail);
    // The looks run at 0, 250 and 500 ms (the third sees 3 and restarts the
    // hold), so it holds from 500 ms and passes at 1250: SETTLE_MS after the
    // look that first saw 3, not after the empty ones.
    assert!(began.elapsed() >= Duration::from_millis(1250), "{:?}", began.elapsed());
}

/// The export cannot carry these forms (JavaScript reads them as something
/// else, or refuses them), so the app refuses them at save, each by name.
#[test]
fn a_pattern_in_a_form_javascript_reads_differently_is_refused() {
    let check = |p: &str| v2_lib::browser::pattern::check_pattern("expect_text", p);
    let carried = |what: &str| {
        format!("expect_text: \"matches\" uses {what}, which a Playwright export cannot carry - write the pattern without it")
    };
    for (p, what) in [
        ("\\x{41}", "\\x{...} or \\u{...}"),
        ("\\u{41}", "\\x{...} or \\u{...}"),
        ("\\U00000041", "\\U..."),
        ("a\\b{start}", "\\b{...}"),
        ("\\B{end}a", "\\b{...}"),
        ("\\<word\\>", "\\< or \\>"),
        ("word\\>", "\\< or \\>"),
        ("\\a", "\\a"),
        ("[]a]", "a class starting with ]"),
        ("[^]a]", "a class starting with ]"),
        ("[a[bc]]", "a class inside a class"),
        ("[a-z&&[^aeiou]]", "a class set operation (&&, -- or ~~)"),
        ("[a-z--b]", "a class set operation (&&, -- or ~~)"),
        ("[a~~b]", "a class set operation (&&, -- or ~~)"),
    ] {
        assert_eq!(check(p).unwrap_err(), carried(what), "{p}");
    }
    // What JavaScript reads the same stays.
    for ok in ["\\x41", "\\u0041", "[a-z-]", "[\\w-]", "a\\.b", "[a\\]b]", "\\(x\\)", "a&b", "a-b", "\\t\\n"] {
        assert_eq!(check(ok), Ok(()), "{ok}");
    }
}

/// `\w \d \s \b` are ASCII in JavaScript, so in a run too: an accented name
/// is not a word there, and the export agrees. Literal text still matches
/// itself, whatever the script.
#[tokio::test]
async fn the_perl_classes_are_ascii_as_in_javascript() {
    let run = |text: &'static str, p: &str| {
        let check = action(json!({ "kind": "expect_text", "selector": { "css": "#n" }, "matches": p }));
        async move {
            let mut d = FakePage { texts: vec![text], ..FakePage::default() }.driver();
            execute_with(&mut d, &check, &quick()).await.ok
        }
    };
    assert!(run("Jose Silva", "^\\w+ \\w+$").await);
    assert!(!run("José Silva", "^\\w+ \\w+$").await);
    assert!(run("José Silva", "^Jos\\W Silva$").await, "an accented letter is a non-word character");
    assert!(run("José Silva", "^José \\w+$").await, "literal non-ASCII text matches itself");
    assert!(!run("José Silva", "^[\\w ]+$").await);
    assert!(run("Jose Silva", "^[\\w ]+$").await);
    assert!(run("Jose Silva", "^[^\\W]+ \\S+$").await);
    assert!(run("Ref 42", "\\bRef \\d+\\b").await);
    assert!(!run("Ref ٤٢", "^Ref \\d+$").await, "an Arabic-Indic digit is no \\d in JavaScript");
    assert!(run("Ref 42 x", "^Ref\\s\\d+\\s\\w$").await);
    assert!(run("Ref 42", "^\\w+\\B\\w* \\d+$").await);
    // The refusals use the same compile, so a bad rewrite shows at save.
    assert_eq!(v2_lib::browser::pattern::check_pattern("expect_text", "^\\w+ \\d{2}$"), Ok(()));
}

/// An attribute is matched raw, not collapsed, so a pattern meets the spaces
/// and line ends JavaScript's `\s` and `.` do: a no-break space is a space,
/// and a carriage return is no `.`.
#[tokio::test]
async fn an_attribute_pattern_reads_unicode_spaces_and_line_ends_as_javascript_does() {
    let run = |value: &'static str, p: &str| {
        let check = action(json!({ "kind": "expect_attribute", "selector": { "css": "#b" }, "name": "aria-label", "matches": p }));
        async move {
            let mut d = FakePage { attribute: Some(value), ..FakePage::default() }.driver();
            execute_with(&mut d, &check, &quick()).await.ok
        }
    };
    assert!(run("View\u{a0}A", "^View\\sA$").await, "a no-break space is a \\s");
    assert!(run("View\u{3000}A", "^View\\sA$").await);
    assert!(run("View\u{feff}A", "^View\\sA$").await);
    assert!(!run("View\u{85}A", "^View\\sA$").await, "U+0085 is no \\s in JavaScript");
    assert!(!run("View\u{200b}A", "^View\\sA$").await, "a zero-width space is no \\s in JavaScript");
    assert!(run("View\u{a0}A", "^View\\S?\\sA$").await);
    assert!(!run("View\u{a0}A", "^View\\SA$").await);
    assert!(!run("A\rB", "^A.B$").await, "a carriage return is no . in JavaScript");
    assert!(!run("A\u{2028}B", "^A.B$").await);
    assert!(run("A\u{85}B", "^A.B$").await, "U+0085 is a . in JavaScript");
    assert!(run("A\rB", "^A[.\\r]B$").await, "a . inside a class is a dot");
    let each = action(json!({ "kind": "expect_each", "selector": { "css": "div.card" }, "attribute": "aria-label", "matches": "^View\\sA$" }));
    let page = ListPage::default().list("div.card", 1).attr("c1", "View\u{a0}A");
    let out = execute_with(&mut page.driver(Arc::default()), &each, &quick()).await;
    assert!(out.ok, "{}", out.detail);
}

/// The run's `\s`, `\S` and `.` are exactly JavaScript's, which is what the
/// exported spec runs: asked of node for every character of the Basic
/// Multilingual Plane, the same set matches here.
#[test]
fn the_run_and_the_export_agree_on_s_and_dot_for_every_character() {
    let patterns = ["^\\s$", "^\\S$", "^[\\s]$", "^[^\\s]$", "^.$", "^[.]$", "^\\w$", "^\\d$", "^\\W$"];
    let dir = tempfile::tempdir().unwrap();
    let (list, script, out) = (dir.path().join("patterns.json"), dir.path().join("hits.js"), dir.path().join("out.json"));
    std::fs::write(&list, serde_json::to_string(&patterns).unwrap()).unwrap();
    std::fs::write(
        &script,
        "const fs = require('node:fs');\n\
         const patterns = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));\n\
         const hits = patterns.map((p) => {\n\
           const re = new RegExp(p);\n\
           const at = [];\n\
           for (let c = 0; c <= 0xffff; c++) {\n\
             if (c >= 0xd800 && c <= 0xdfff) continue;\n\
             if (re.test(String.fromCharCode(c))) at.push(c);\n\
           }\n\
           return at;\n\
         });\n\
         fs.writeFileSync(process.argv[3], JSON.stringify(hits));\n",
    )
    .unwrap();
    let run = std::process::Command::new("node").arg("--no-warnings").arg(&script).arg(&list).arg(&out).output().expect("node is needed for this test");
    assert!(run.status.success(), "node failed: {}", String::from_utf8_lossy(&run.stderr));
    let theirs: Vec<Vec<u32>> = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    for (p, js) in patterns.iter().zip(theirs) {
        let re = v2_lib::browser::pattern::compiled(p).unwrap();
        let ours: Vec<u32> = (0..=0xffffu32)
            .filter_map(|c| char::from_u32(c).map(|ch| (c, ch)))
            .filter(|(_, ch)| re.is_match(&ch.to_string()))
            .map(|(c, _)| c)
            .collect();
        let extra: Vec<String> = ours.iter().filter(|c| !js.contains(c)).map(|c| format!("{c:04X}")).collect();
        let missing: Vec<String> = js.iter().filter(|c| !ours.contains(c)).map(|c| format!("{c:04X}")).collect();
        assert!(extra.is_empty() && missing.is_empty(), "{p}: the run also matches {extra:?} and lacks {missing:?}");
    }
}

#[test]
fn at_most_needs_time_to_see_the_count_hold_still() {
    use v2_lib::browser::actions::{AT_MOST_MIN_MS, COUNT_AT_MOST_TIME};
    assert_eq!(COUNT_AT_MOST_TIME, "expect_count: at_most needs at least 1500 ms to see the count hold still");
    assert_eq!(AT_MOST_MIN_MS, 1500);
    let with = |timeout: serde_json::Value, bound: &str| {
        let mut v = json!({ "kind": "expect_count", "selector": "li", bound: 2 });
        if !timeout.is_null() {
            v["timeout_ms"] = timeout;
        }
        action(v).validate()
    };
    assert_eq!(with(json!(300), "at_most"), Err(COUNT_AT_MOST_TIME.to_string()));
    assert_eq!(with(json!(1499), "at_most"), Err(COUNT_AT_MOST_TIME.to_string()));
    assert_eq!(with(json!(1500), "at_most"), Ok(()));
    assert_eq!(with(serde_json::Value::Null, "at_most"), Ok(()));
    // Only `at_most` settles, so only it is held to the time.
    assert_eq!(with(json!(300), "at_least"), Ok(()));
    assert_eq!(with(json!(300), "equals"), Ok(()));
}

// ---- expect_each: one check on every item of a list -------------------

/// A page of lists, for the checks that read every item. An element is an
/// object id; a css locator called on object `R` with selector `S` finds
/// `found[(R, S)]`, and the page's document is `doc`. Text and attributes
/// are answered by object id. An id in `detached` is out of the page until
/// that many looks (loads of the document) have been made.
#[derive(Default)]
struct ListPage {
    found: std::collections::HashMap<(String, String), Vec<String>>,
    texts: std::collections::HashMap<String, String>,
    attrs: std::collections::HashMap<String, String>,
    /// What a person calls an element (its label or name), when that is
    /// not its text: how a form control is named without its value.
    names: std::collections::HashMap<String, String>,
    detached: Vec<String>,
    detached_looks: usize,
    /// In the page but not drawn: a locator that keeps only what is seen
    /// leaves them out, and they are not visible.
    hidden: std::collections::HashSet<String>,
    /// What a frame element answers (`FRAME_JS`): "frame" or "unreachable".
    frames: std::collections::HashMap<String, String>,
    /// From this look on, `grown` replaces what `found` lists for a key:
    /// a list still filling in.
    grows_at: usize,
    grown: std::collections::HashMap<(String, String), Vec<String>>,
    /// Where an element is drawn: `(x, y, width, height)` in the window.
    boxes: std::collections::HashMap<String, (f64, f64, f64, f64)>,
    /// From this look on, `moved` replaces where an element is drawn.
    moves_at: usize,
    moved: std::collections::HashMap<String, (f64, f64, f64, f64)>,
    /// Every document read moves an element's x by this much more: a box
    /// easing into place.
    drift: std::collections::HashMap<String, f64>,
    /// At exactly this many document reads every box is answered at no size
    /// (a target gone for one look).
    blank_at: usize,
    /// Elements that are a `<select>`: shown by the option chosen (their
    /// text), where a text field is shown by its name.
    selects: std::collections::HashSet<String>,
    /// Elements that are an `<input>` or `<textarea>`: what they hold is
    /// never put in a message.
    fields: std::collections::HashSet<String>,
    /// Elements that are an `<input type=password>`.
    passwords: std::collections::HashSet<String>,
}

impl ListPage {
    /// `n` items `c1..cn` matching `css` in the document.
    fn list(mut self, css: &str, n: usize) -> Self {
        let ids = (1..=n).map(|i| format!("c{i}")).collect();
        self.found.insert(("doc".to_string(), css.to_string()), ids);
        self
    }
    fn text(mut self, id: &str, text: &str) -> Self {
        self.texts.insert(id.to_string(), text.to_string());
        self
    }
    fn attr(mut self, id: &str, value: &str) -> Self {
        self.attrs.insert(id.to_string(), value.to_string());
        self
    }
    /// The one element matching `css` in the document, with id `id`.
    fn one(mut self, css: &str, id: &str) -> Self {
        self.found.insert(("doc".to_string(), css.to_string()), vec![id.to_string()]);
        self
    }
    fn at(mut self, id: &str, x: f64, y: f64, w: f64, h: f64) -> Self {
        self.boxes.insert(id.to_string(), (x, y, w, h));
        self
    }
    /// Item `c{item}` holds `n` elements matching `css`: `c{item}-{css}-1`...
    fn inside(mut self, item: usize, css: &str, n: usize) -> Self {
        let ids = (1..=n).map(|k| format!("c{item}-{css}-{k}")).collect();
        self.found.insert((format!("c{item}"), css.to_string()), ids);
        self
    }
    /// Answers as a browser would; the counter is how many looks were made.
    fn driver(self, looks: Arc<AtomicUsize>) -> common::ScriptedDriver {
        use v2_lib::browser::each::{CONNECTED_JS, IS_FIELD_JS};
        use v2_lib::browser::expect::{READ_ATTR_JS, READ_TEXT_JS};
        use v2_lib::browser::input::SHOWN_JS;
        use v2_lib::browser::locator::{FRAME_JS, VISIBLE_JS};
        use v2_lib::browser::position::{READ_BOXES_JS, READ_BOX_JS};
        common::ScriptedDriver::new(move |method, params| {
            let f = params["functionDeclaration"].as_str().unwrap_or("");
            let id = params["objectId"].as_str().unwrap_or("").to_string();
            Ok(match method {
                "Runtime.evaluate" if params["expression"] == "document" => {
                    looks.fetch_add(1, Ordering::SeqCst);
                    json!({ "result": { "objectId": "doc" } })
                }
                "Runtime.callFunctionOn" if f == VISIBLE_JS || f == SHOWN_JS => {
                    json!({ "result": { "value": !self.hidden.contains(&id) } })
                }
                "Runtime.callFunctionOn" if f == CONNECTED_JS => {
                    let gone = self.detached.contains(&id) && looks.load(Ordering::SeqCst) <= self.detached_looks;
                    json!({ "result": { "value": !gone } })
                }
                "Runtime.callFunctionOn" if f == v2_lib::browser::expect::IS_PASSWORD_JS => {
                    json!({ "result": { "value": self.passwords.contains(&id) } })
                }
                "Runtime.callFunctionOn" if f == IS_FIELD_JS => {
                    json!({ "result": { "value": self.fields.contains(&id) } })
                }
                "Runtime.callFunctionOn" if f == READ_BOXES_JS => {
                    let n = looks.load(Ordering::SeqCst);
                    let other = params["arguments"][0]["objectId"].as_str().unwrap_or("").to_string();
                    let read = |id: &String| {
                        if n == self.blank_at {
                            return json!({ "x": 0.0, "y": 0.0, "w": 0.0, "h": 0.0 });
                        }
                        let moved = n >= self.moves_at;
                        let there = if moved { self.moved.get(id) } else { None };
                        let (x, y, w, h) = there.or_else(|| self.boxes.get(id)).copied().unwrap_or((0.0, 0.0, 0.0, 0.0));
                        let x = x + self.drift.get(id).copied().unwrap_or(0.0) * n as f64;
                        json!({ "x": x, "y": y, "w": w, "h": h })
                    };
                    json!({ "result": { "value": { "a": read(&id), "b": read(&other) } } })
                }
                "Runtime.callFunctionOn" if f == READ_BOX_JS => {
                    let moved = looks.load(Ordering::SeqCst) >= self.moves_at;
                    let there = if moved { self.moved.get(&id) } else { None };
                    let (x, y, w, h) = there.or_else(|| self.boxes.get(&id)).copied().unwrap_or((0.0, 0.0, 0.0, 0.0));
                    json!({ "result": { "value": { "x": x, "y": y, "w": w, "h": h } } })
                }
                "Runtime.callFunctionOn" if f == FRAME_JS => {
                    json!({ "result": { "value": self.frames.get(&id).map_or("element", String::as_str) } })
                }
                "Runtime.callFunctionOn" if f == READ_TEXT_JS => {
                    json!({ "result": { "value": self.texts.get(&id).cloned().unwrap_or_default() } })
                }
                "Runtime.callFunctionOn" if f == READ_ATTR_JS => {
                    json!({ "result": { "value": self.attrs.get(&id) } })
                }
                // How `expect_order` shows an item in a failure.
                "Runtime.callFunctionOn" if f == v2_lib::browser::order::SHOWN_JS => {
                    let said = if self.selects.contains(&id) { self.texts.get(&id) } else { self.names.get(&id).or_else(|| self.texts.get(&id)) };
                    json!({ "result": { "value": said.cloned().unwrap_or_default() } })
                }
                // The label a failure names an item by: read from the
                // element's labels, never its value.
                "Runtime.callFunctionOn" if f.contains("this.labels") => {
                    let said = self.names.get(&id).or_else(|| self.texts.get(&id)).cloned().unwrap_or_default();
                    json!({ "result": { "value": said } })
                }
                "Runtime.callFunctionOn" => {
                    let css = params["arguments"][0]["value"].as_str().unwrap_or("");
                    let seen_only = params["arguments"][1]["value"].as_bool().unwrap_or(true);
                    json!({ "result": { "objectId": format!("arr|{id}|{seen_only}|{css}") } })
                }
                "Runtime.getProperties" => {
                    let mut parts = id.splitn(4, '|');
                    let (_, root, seen_only, css) =
                        (parts.next(), parts.next().unwrap_or(""), parts.next() == Some("true"), parts.next().unwrap_or(""));
                    let key = (root.to_string(), css.to_string());
                    let grown = looks.load(Ordering::SeqCst) >= self.grows_at && self.grown.contains_key(&key);
                    let ids = if grown { self.grown.get(&key) } else { self.found.get(&key) }.cloned().unwrap_or_default();
                    let ids: Vec<String> = ids.into_iter().filter(|e| !(seen_only && self.hidden.contains(e))).collect();
                    json!({ "result": ids.iter().enumerate()
                        .map(|(i, e)| json!({ "name": i.to_string(), "value": { "objectId": e } }))
                        .collect::<Vec<_>>() })
                }
                _ => json!({}),
            })
        })
    }
}

fn each(v: Value) -> Action {
    let mut base = json!({ "kind": "expect_each", "selector": { "css": "div.card" } });
    for (k, val) in v.as_object().unwrap() {
        base[k] = val.clone();
    }
    action(base)
}

#[tokio::test]
async fn each_passes_when_every_item_matches_and_names_the_count() {
    let page = ListPage::default()
        .list("div.card", 3)
        .text("c1", "AUTOTEST A")
        .text("c2", "AUTOTEST B")
        .text("c3", "AUTOTEST C");
    let mut d = page.driver(Arc::default());
    let out = execute_with(&mut d, &each(json!({ "matches": "^AUTOTEST " })), &quick()).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(out.detail, "3 items of div.card each match /^AUTOTEST /");
    assert!(d.deadline_was_cleared());
}

/// The brief names a 300 ms wait; a list is only trusted once it has held
/// still, so a wait under 1500 ms is refused and this one is the default
/// (250 ms in these tests).
#[tokio::test]
async fn each_fails_naming_the_item_and_its_text() {
    let page = ListPage::default()
        .list("div.card", 3)
        .text("c1", "AUTOTEST A")
        .text("c2", "Other B")
        .text("c3", "AUTOTEST C");
    let mut d = page.driver(Arc::default());
    let out = execute_with(&mut d, &each(json!({ "matches": "^AUTOTEST " })), &quick()).await;
    assert!(!out.ok);
    assert_eq!(
        out.detail,
        "waited 250ms: div.card item 2 of 3 (\"Other B\"): expected text to match /^AUTOTEST / but saw \"Other B\""
    );
}

#[tokio::test]
async fn each_needs_min_items() {
    let mut d = ListPage::default().driver(Arc::default());
    let out = execute_with(&mut d, &each(json!({ "not_empty": true })), &quick()).await;
    assert!(!out.ok && out.detail.ends_with("expected at least 1, counted 0"), "{}", out.detail);

    let page = ListPage::default().list("div.card", 2).text("c1", "a").text("c2", "b");
    let mut d = page.driver(Arc::default());
    let out = execute_with(&mut d, &each(json!({ "not_empty": true, "min": 3 })), &quick()).await;
    assert!(!out.ok && out.detail.ends_with("expected at least 3, counted 2"), "{}", out.detail);
    // Two is enough for a min of 2, and a single item is "1 item".
    let page = ListPage::default().list("div.card", 2).text("c1", "a").text("c2", "b");
    let out = execute_with(&mut page.driver(Arc::default()), &each(json!({ "not_empty": true, "min": 2 })), &quick()).await;
    assert!(out.ok && out.detail == "2 items of div.card each have text", "{}", out.detail);
    let page = ListPage::default().list("div.card", 1).text("c1", "a");
    let out = execute_with(&mut page.driver(Arc::default()), &each(json!({ "equals": "a" })), &quick()).await;
    assert_eq!(out.detail, "1 item of div.card each read \"a\"");
}

#[tokio::test]
async fn each_reads_a_child_inside_each_item() {
    let child = json!({ "css": "h3" });
    let run = |counts: [usize; 3]| {
        let mut page = ListPage::default().list("div.card", 3);
        for (i, n) in counts.iter().enumerate() {
            page = page.inside(i + 1, "h3", *n).text(&format!("c{}-h3-1", i + 1), "Title");
        }
        let child = child.clone();
        async move { execute_with(&mut page.driver(Arc::default()), &each(json!({ "child": child, "not_empty": true })), &quick()).await }
    };
    let out = run([1, 0, 1]).await;
    assert!(!out.ok);
    assert!(out.detail.contains("item 2 of 3 (") && out.detail.ends_with("h3 is not on the page"), "{}", out.detail);
    let out = run([1, 2, 1]).await;
    assert!(!out.ok && out.detail.ends_with("h3 matched 2 elements - narrow it, or add nth"), "{}", out.detail);
    let out = run([1, 1, 1]).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(out.detail, "3 items of div.card, each with h3 that has text");
}

#[tokio::test]
async fn each_looks_again_when_an_item_is_detached_mid_read() {
    let build = |detached_looks: usize| {
        let mut page = ListPage::default().list("div.card", 2).text("c1", "AUTOTEST A").text("c2", "AUTOTEST B");
        page.detached = vec!["c1".to_string()];
        page.detached_looks = detached_looks;
        page
    };
    let looks = Arc::new(AtomicUsize::new(0));
    let out = execute_with(&mut build(1).driver(looks.clone()), &each(json!({ "matches": "^AUTOTEST " })), &quick()).await;
    assert!(out.ok, "{}", out.detail);
    assert!(looks.load(Ordering::SeqCst) >= 2, "a second look was made");

    let out = execute_with(&mut build(usize::MAX).driver(Arc::default()), &each(json!({ "matches": "^AUTOTEST " })), &quick()).await;
    assert!(!out.ok && out.detail.ends_with("the list changed while it was read"), "{}", out.detail);
}

/// A detached item that would also have failed is reported as the list
/// changing, never as its stale text: the probe comes before the verdict.
#[tokio::test]
async fn a_failing_item_that_is_detached_reports_the_list_changing() {
    let mut page = ListPage::default().list("div.card", 2).text("c1", "AUTOTEST A").text("c2", "Other B");
    page.detached = vec!["c2".to_string()];
    page.detached_looks = usize::MAX;
    let out = execute_with(&mut page.driver(Arc::default()), &each(json!({ "matches": "^AUTOTEST " })), &quick()).await;
    assert!(!out.ok);
    assert!(out.detail.ends_with("the list changed while it was read"), "{}", out.detail);
    assert!(!out.detail.contains("Other B"), "{}", out.detail);
}

/// The element that was read is the one probed: a child remounted inside a
/// card that stays in the page leaves a stale text behind.
#[tokio::test]
async fn each_probes_the_child_it_read_not_only_the_item() {
    let mut page = ListPage::default().list("div.card", 1).inside(1, "h3", 1).text("c1-h3-1", "AUTOTEST A");
    page.detached = vec!["c1-h3-1".to_string()];
    page.detached_looks = usize::MAX;
    let out = execute_with(
        &mut page.driver(Arc::default()),
        &each(json!({ "child": { "css": "h3" }, "matches": "^AUTOTEST " })),
        &quick(),
    )
    .await;
    assert!(!out.ok, "a child no longer in the page was read: {}", out.detail);
    assert!(out.detail.ends_with("the list changed while it was read"), "{}", out.detail);
}

#[tokio::test]
async fn each_refuses_a_list_longer_than_it_reads() {
    let page = ListPage::default().list("div.card", 201);
    let out = execute_with(&mut page.driver(Arc::default()), &each(json!({ "not_empty": true })), &quick()).await;
    assert!(
        !out.ok && out.detail.ends_with("matched 201 items, more than the 200 expect_each reads - narrow the list"),
        "{}",
        out.detail
    );
}

#[tokio::test]
async fn each_attribute_checks_read_the_attribute_not_the_text() {
    // The text would match; the attribute is what is asked.
    let page = ListPage::default()
        .list("div.card", 2)
        .text("c1", "View A")
        .text("c2", "View B")
        .attr("c1", "View A");
    let out = execute_with(
        &mut page.driver(Arc::default()),
        &each(json!({ "attribute": "aria-label", "matches": "^View " })),
        &quick(),
    )
    .await;
    assert!(!out.ok);
    assert!(out.detail.contains("item 2 of 2 (") && out.detail.ends_with("has no aria-label attribute"), "{}", out.detail);

    let page = ListPage::default().list("div.card", 2).attr("c1", "View A").attr("c2", "View B");
    let out = execute_with(
        &mut page.driver(Arc::default()),
        &each(json!({ "attribute": "aria-label", "matches": "^View " })),
        &quick(),
    )
    .await;
    assert_eq!(out.detail, "2 items of div.card each have aria-label matching /^View /");
}

/// Every reason an item can fail, in the words a person reads, and the way
/// each passes.
#[tokio::test]
async fn each_says_why_in_every_form() {
    let run = |attrs: &'static [(&str, &str)], texts: &'static [(&str, &str)], v: Value| async move {
        let mut page = ListPage::default().list("div.card", 2);
        for (k, t) in texts {
            page = page.text(k, t);
        }
        for (k, a) in attrs {
            page = page.attr(k, a);
        }
        execute_with(&mut page.driver(Arc::default()), &each(v), &quick()).await.detail
    };
    let t: &[(&str, &str)] = &[("c1", "Draft one"), ("c2", "Draft  two")];
    assert!(run(&[], t, json!({ "equals": "Draft one" })).await.ends_with("item 2 of 2 (\"Draft two\"): expected text \"Draft one\" but saw \"Draft two\""));
    assert!(run(&[], t, json!({ "contains": "one" })).await.ends_with("item 2 of 2 (\"Draft two\"): expected it to contain \"one\" but saw \"Draft two\""));
    assert!(run(&[], &[("c1", "x")], json!({ "not_empty": true })).await.ends_with("item 2 of 2 (\"\"): expected text but saw \"\""));
    assert_eq!(run(&[], t, json!({ "contains": "Draft" })).await, "2 items of div.card each contain \"Draft\"");
    let a: &[(&str, &str)] = &[("c1", "/a"), ("c2", "/b")];
    assert!(run(a, &[], json!({ "attribute": "href", "equals": "/a" })).await.ends_with("item 2 of 2 (\"\"): expected href=\"/a\" but saw \"/b\""));
    assert!(run(a, &[], json!({ "attribute": "href", "contains": "a" })).await.ends_with("expected href=\"a\" as part of it but saw \"/b\""));
    assert!(run(a, &[], json!({ "attribute": "href", "matches": "a$" })).await.ends_with("expected href=/a$/ but saw \"/b\""));
    assert!(run(&[("c1", "/a"), ("c2", "")], &[], json!({ "attribute": "href", "not_empty": true })).await.ends_with("expected href=(not empty) but saw \"\""));
    assert_eq!(run(a, &[], json!({ "attribute": "href", "not_empty": true })).await, "2 items of div.card each have a href");
    assert_eq!(run(a, &[], json!({ "attribute": "href", "contains": "/" })).await, "2 items of div.card each have href containing \"/\"");
}

/// A long label is cut, and the item's own text is read when the check
/// looked at something else.
#[tokio::test]
async fn each_cuts_a_long_label_and_reads_the_item_for_a_child_failure() {
    let long = "x".repeat(80);
    let page = ListPage::default().list("div.card", 1).text("c1", &long);
    let out = execute_with(&mut page.driver(Arc::default()), &each(json!({ "equals": "short" })), &quick()).await;
    assert!(out.detail.contains(&format!("(\"{}...\")", "x".repeat(60))), "{}", out.detail);

    let page = ListPage::default().list("div.card", 1).text("c1", "Card one").inside(1, "h3", 0);
    let out = execute_with(
        &mut page.driver(Arc::default()),
        &each(json!({ "child": { "css": "h3" }, "visible": true })),
        &quick(),
    )
    .await;
    assert!(out.detail.ends_with("item 1 of 1 (\"Card one\"): h3 is not on the page"), "{}", out.detail);
}

/// The branch that tells a child that is there but not drawn from one that
/// is missing: found only when the locator may match what cannot be seen,
/// and, for a locator that already may, by its own visibility.
#[tokio::test]
async fn each_names_a_child_that_is_there_but_hidden() {
    let hidden = |locator: Value| {
        let mut page = ListPage::default().list("div.card", 1).text("c1", "Card one").inside(1, "h3", 1);
        page.hidden.insert("c1-h3-1".to_string());
        let each = each(json!({ "child": locator, "visible": true }));
        async move { execute_with(&mut page.driver(Arc::default()), &each, &quick()).await }
    };
    let out = hidden(json!({ "css": "h3" })).await;
    assert!(!out.ok && out.detail.ends_with("item 1 of 1 (\"Card one\"): h3 is there but cannot be seen"), "{}", out.detail);
    // A locator written to match what is hidden finds it, and it is not visible.
    let out = hidden(json!({ "css": "h3", "visible": false })).await;
    assert!(!out.ok && out.detail.ends_with("item 1 of 1 (\"Card one\"): h3 is there but cannot be seen"), "{}", out.detail);
}

/// A list still filling in passes nothing on the items drawn so far: the
/// third card arrives on the second look and fails.
#[tokio::test]
async fn each_does_not_pass_a_list_that_is_still_filling_in() {
    let mut page = ListPage::default()
        .list("div.card", 2)
        .text("c1", "AUTOTEST A")
        .text("c2", "AUTOTEST B")
        .text("c3", "Other C");
    page.grows_at = 2;
    page.grown.insert(("doc".to_string(), "div.card".to_string()), vec!["c1".into(), "c2".into(), "c3".into()]);
    let out = execute_with(
        &mut page.driver(Arc::default()),
        &each(json!({ "matches": "^AUTOTEST ", "timeout_ms": 2000 })),
        &quick(),
    )
    .await;
    assert!(!out.ok, "a list still filling in passed: {}", out.detail);
    assert!(out.detail.contains("item 3 of 3 (\"Other C\")"), "{}", out.detail);
}

/// A stable passing list passes once it has held still, not on the first look.
#[tokio::test]
async fn each_passes_a_stable_list_only_after_it_has_held_still() {
    let page = ListPage::default().list("div.card", 2).text("c1", "AUTOTEST A").text("c2", "AUTOTEST B");
    let looks = Arc::new(AtomicUsize::new(0));
    let started = std::time::Instant::now();
    let out = execute_with(
        &mut page.driver(looks.clone()),
        &each(json!({ "matches": "^AUTOTEST ", "timeout_ms": 2000 })),
        &quick(),
    )
    .await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(out.detail, "2 items of div.card each match /^AUTOTEST /");
    assert!(looks.load(Ordering::SeqCst) >= 3, "passed on {} look(s)", looks.load(Ordering::SeqCst));
    assert!(started.elapsed() >= Duration::from_millis(700), "passed after {:?}", started.elapsed());
}

/// A form control is never named by what was typed into it: not a
/// password, not anything.
#[tokio::test]
async fn each_names_a_failing_control_by_its_label_not_its_value() {
    let mut page = ListPage::default().list("input.secret", 1).text("c1", "hunter2");
    page.names.insert("c1".to_string(), "Password".to_string());
    let out = execute_with(
        &mut page.driver(Arc::default()),
        &action(json!({ "kind": "expect_each", "selector": { "css": "input.secret" }, "attribute": "data-x", "not_empty": true })),
        &quick(),
    )
    .await;
    assert!(!out.ok);
    assert!(!out.detail.contains("hunter2"), "the typed value reached the failure: {}", out.detail);
    assert!(out.detail.contains("item 1 of 1 (\"Password\"): has no data-x attribute"), "{}", out.detail);
}

/// What a form field holds is never put in a failure - not by `equals`,
/// `contains`, `matches` or `not_empty` - whatever its type: the failure says
/// `(a field)`, as the exported spec does. An ordinary element's text is
/// still shown.
#[tokio::test]
async fn each_never_prints_what_a_field_holds() {
    let run = |want: Value| async move {
        let mut page = ListPage::default().list("input.f", 2).text("c1", "ok-value").text("c2", "hunter2");
        page.fields.insert("c1".to_string());
        page.fields.insert("c2".to_string());
        page.names.insert("c2".to_string(), "Password".to_string());
        let mut base = json!({ "kind": "expect_each", "selector": { "css": "input.f" } });
        for (k, v) in want.as_object().unwrap() {
            base[k] = v.clone();
        }
        execute_with(&mut page.driver(Arc::default()), &action(base), &quick()).await
    };
    for (want, tail) in [
        (json!({ "equals": "ok-value" }), "item 2 of 2 (\"Password\"): expected text \"ok-value\" but saw (a field)"),
        (json!({ "contains": "ok" }), "item 2 of 2 (\"Password\"): expected it to contain \"ok\" but saw (a field)"),
        (json!({ "matches": "^ok" }), "item 2 of 2 (\"Password\"): expected text to match /^ok/ but saw (a field)"),
    ] {
        let out = run(want).await;
        assert!(!out.ok);
        assert!(!out.detail.contains("hunter2"), "a field's value reached the failure: {}", out.detail);
        assert!(out.detail.ends_with(tail), "{}", out.detail);
    }
    // An empty field is not shown as empty either.
    let mut page = ListPage::default().list("input.f", 1).text("c1", "");
    page.fields.insert("c1".to_string());
    page.names.insert("c1".to_string(), "Name".to_string());
    let out = execute_with(
        &mut page.driver(Arc::default()),
        &action(json!({ "kind": "expect_each", "selector": { "css": "input.f" }, "not_empty": true })),
        &quick(),
    )
    .await;
    assert!(out.detail.ends_with("item 1 of 1 (\"Name\"): expected text but saw (a field)"), "{}", out.detail);
    // An ordinary element's text is still the evidence.
    let page = ListPage::default().list("div.card", 1).text("c1", "Draft one");
    let out = execute_with(&mut page.driver(Arc::default()), &each(json!({ "equals": "Open" })), &quick()).await;
    assert!(out.detail.ends_with("expected text \"Open\" but saw \"Draft one\""), "{}", out.detail);
}

/// `expect_each` on the `value` attribute of a password input shows
/// `(a password field)`; another attribute, or another field, still shows it.
#[tokio::test]
async fn each_never_prints_a_password_fields_value_attribute() {
    let mut page = ListPage::default().list("input.f", 1).attr("c1", "hunter2-Secret");
    page.passwords.insert("c1".to_string());
    for want in [
        json!({ "equals": "other" }),
        json!({ "contains": "other" }),
        json!({ "matches": "^other" }),
    ] {
        let mut base = json!({ "kind": "expect_each", "selector": { "css": "input.f" }, "attribute": "value" });
        for (k, v) in want.as_object().unwrap() {
            base[k] = v.clone();
        }
        let out = execute_with(&mut page_driver(&page), &action(base), &quick()).await;
        assert!(!out.ok);
        assert!(!out.detail.contains("hunter2"), "{}", out.detail);
        assert!(out.detail.contains("but saw (a password field)"), "{}", out.detail);
    }
    // An ordinary field's value attribute is still the evidence.
    let page = ListPage::default().list("input.f", 1).attr("c1", "typo-value");
    let out = execute_with(&mut page_driver(&page), &each_input(json!({ "attribute": "value", "equals": "other" })), &quick()).await;
    assert!(out.detail.contains("but saw \"typo-value\""), "{}", out.detail);
}

fn page_driver(page: &ListPage) -> ScriptedDriver {
    ListPage {
        found: page.found.clone(),
        attrs: page.attrs.clone(),
        passwords: page.passwords.clone(),
        ..ListPage::default()
    }
    .driver(Arc::default())
}

fn each_input(v: Value) -> Action {
    let mut base = json!({ "kind": "expect_each", "selector": { "css": "input.f" } });
    for (k, val) in v.as_object().unwrap() {
        base[k] = val.clone();
    }
    action(base)
}

/// A child behind a frame this page cannot enter is not "not on the page".
#[tokio::test]
async fn each_child_behind_an_unreachable_frame_says_so() {
    let mut page = ListPage::default().list("div.card", 1).text("c1", "Card one").inside(1, "iframe", 1);
    page.frames.insert("c1-iframe-1".to_string(), "unreachable".to_string());
    let child = json!([{ "css": "iframe" }, { "css": "h3" }]);
    let out = execute_with(&mut page.driver(Arc::default()), &each(json!({ "child": child, "not_empty": true })), &quick()).await;
    assert!(!out.ok);
    assert!(out.detail.contains("holds a page from another site (or has not loaded), which Auto Test cannot reach"), "{}", out.detail);
    assert!(!out.detail.ends_with("is not on the page"), "{}", out.detail);
    assert_eq!(v2_lib::autorun::patterns::classify(&out.detail, Some("div.card")), v2_lib::autorun::patterns::ErrorClass::FrameUnreachable);
}

/// A look that runs out of time on a long list - after it has read some of
/// the items - is the list check's own failure, not a browser that stopped
/// answering.
#[tokio::test]
async fn each_overrunning_look_is_the_lists_own_failure() {
    use v2_lib::browser::expect::READ_TEXT_JS;
    let page = ListPage::default().list("div.card", 3).text("c1", "a").text("c2", "b").text("c3", "c");
    let reads = Arc::new(AtomicUsize::new(0));
    let mut d = page.driver(Arc::default()).answering_first(move |method, params| {
        (method == "Runtime.callFunctionOn" && params["functionDeclaration"] == READ_TEXT_JS && reads.fetch_add(1, Ordering::SeqCst) >= 1)
            .then(|| Err(CdpError::Timeout { what: "Runtime.callFunctionOn".to_string(), ms: 50 }))
    });
    let out = execute_with(&mut d, &each(json!({ "not_empty": true })), &quick()).await;
    assert!(!out.ok);
    assert_eq!(out.detail, "waited 250ms: div.card could not read every item in time - narrow the list, or allow more time");
    assert!(!out.harness, "the page's own slowness is not the browser's silence");
    assert_eq!(
        v2_lib::autorun::patterns::classify(&out.detail, Some("div.card")),
        v2_lib::autorun::patterns::ErrorClass::TimedOut
    );
}

/// The list was found but not one item could be read: the browser stopped
/// answering between the two, which is the browser's silence, not the list's.
#[tokio::test]
async fn each_a_browser_that_goes_silent_after_the_list_was_found_is_a_harness_timeout() {
    use v2_lib::browser::expect::READ_TEXT_JS;
    let page = ListPage::default().list("div.card", 3).text("c1", "a").text("c2", "b").text("c3", "c");
    let mut d = page.driver(Arc::default()).answering_first(|method, params| {
        (method == "Runtime.callFunctionOn" && params["functionDeclaration"] == READ_TEXT_JS)
            .then(|| Err(CdpError::Timeout { what: "Runtime.callFunctionOn".to_string(), ms: 50 }))
    });
    let out = execute_with(&mut d, &each(json!({ "not_empty": true })), &quick()).await;
    assert!(!out.ok);
    assert!(out.harness, "{}", out.detail);
    assert!(!out.detail.contains("could not read every item"), "{}", out.detail);
}

/// A pass that has held when a later look is cut off by the deadline is
/// still the answer at the deadline - as `expect_position` and `at_most`
/// give it, and the exported spec.
#[tokio::test]
async fn each_a_held_pass_survives_a_look_cut_off_at_the_deadline() {
    use v2_lib::browser::expect::READ_TEXT_JS;
    let page = ListPage::default().list("div.card", 2).text("c1", "AUTOTEST A").text("c2", "AUTOTEST B");
    // Two items a look: from the sixth read (look 3, its second item) every
    // second read is cut off.
    let reads = Arc::new(AtomicUsize::new(0));
    let mut d = page.driver(Arc::default()).answering_first(move |method, params| {
        if method == "Runtime.callFunctionOn" && params["functionDeclaration"] == READ_TEXT_JS {
            let n = reads.fetch_add(1, Ordering::SeqCst) + 1;
            if n >= 6 && n % 2 == 0 {
                return Some(Err(CdpError::Timeout { what: "Runtime.callFunctionOn".to_string(), ms: 50 }));
            }
        }
        None
    });
    let out = execute_with(&mut d, &each(json!({ "matches": "^AUTOTEST ", "timeout_ms": 1500 })), &quick()).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(out.detail, "2 items of div.card each match /^AUTOTEST /");
}

// ---- expect_order: the texts of a list come in this order -------------

fn order(texts: Value) -> Action {
    action(json!({ "kind": "expect_order", "selector": { "css": "li" }, "texts": texts }))
}

/// `li` items with these texts, `c1..cn`.
fn items(texts: &[&str]) -> ListPage {
    let mut page = ListPage::default().list("li", texts.len());
    for (i, t) in texts.iter().enumerate() {
        page = page.text(&format!("c{}", i + 1), t);
    }
    page
}

#[tokio::test]
async fn order_passes_when_the_texts_come_in_that_order_with_others_between() {
    let page = items(&["All (12)", "Draft (3)", "Archived (1)", "Published (5)", "Unpublished (4)"]);
    let mut d = page.driver(Arc::default());
    let out = execute_with(&mut d, &order(json!(["All", "Draft", "Published", "Unpublished"])), &quick()).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(out.detail, "li reads \"All\", \"Draft\", \"Published\", \"Unpublished\" in that order");
    assert!(d.deadline_was_cleared());
}

#[tokio::test]
async fn order_fails_when_unpublished_comes_before_published() {
    let page = items(&["All (12)", "Draft (3)", "Unpublished (4)", "Published (5)"]);
    let out = execute_with(&mut page.driver(Arc::default()), &order(json!(["All", "Draft", "Published", "Unpublished"])), &quick()).await;
    assert!(!out.ok);
    assert!(
        out.detail.ends_with(
            "expected text order \"All\", \"Draft\", \"Published\", \"Unpublished\" but \"Unpublished\" is not after \"Published\"; saw \"All (12)\", \"Draft (3)\", \"Unpublished (4)\", \"Published (5)\""
        ),
        "{}",
        out.detail
    );
    assert!(out.detail.starts_with("waited 250ms: li expected text order"), "{}", out.detail);
}

#[tokio::test]
async fn order_names_a_first_text_found_nowhere() {
    let page = items(&["Draft (3)", "Published (5)"]);
    let out = execute_with(&mut page.driver(Arc::default()), &order(json!(["All", "Draft"])), &quick()).await;
    assert!(!out.ok);
    assert!(
        out.detail.ends_with("expected text order \"All\", \"Draft\" but \"All\" is in none of them; saw \"Draft (3)\", \"Published (5)\""),
        "{}",
        out.detail
    );
}

#[tokio::test]
async fn order_cuts_a_long_list_in_its_failure() {
    let texts: Vec<String> = (1..=15).map(|i| format!("Item {i}")).collect();
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let out = execute_with(&mut items(&refs).driver(Arc::default()), &order(json!(["Item 3", "Nowhere"])), &quick()).await;
    assert!(!out.ok);
    assert!(out.detail.contains("\"Nowhere\" is not after \"Item 3\"; saw \"Item 1\", \"Item 2\""), "{}", out.detail);
    assert!(out.detail.ends_with("\"Item 10\" and 5 more"), "{}", out.detail);

    // Each item shown is cut, and says so.
    let long = "x".repeat(60);
    let out = execute_with(&mut items(&[&long, "b"]).driver(Arc::default()), &order(json!(["b", "zzz"])), &quick()).await;
    assert!(out.detail.contains(&format!("saw \"{}...\", \"b\"", "x".repeat(40))), "{}", out.detail);
}

/// Texts are compared as `expect_contains_text` compares: collapsed, and
/// with case.
#[tokio::test]
async fn order_collapses_whitespace_and_keeps_case() {
    let page = items(&["  All \n (12)", "Draft"]);
    let out = execute_with(&mut page.driver(Arc::default()), &order(json!(["All (12)", "Draft"])), &quick()).await;
    assert!(out.ok, "{}", out.detail);
    let page = items(&["  All \n (12)", "Draft"]);
    let out = execute_with(&mut page.driver(Arc::default()), &order(json!(["all", "Draft"])), &quick()).await;
    assert!(!out.ok, "{}", out.detail);
}

#[tokio::test]
async fn order_says_when_its_list_is_missing_or_too_long() {
    let out = execute_with(&mut ListPage::default().driver(Arc::default()), &order(json!(["a", "b"])), &quick()).await;
    assert!(!out.ok && out.detail.ends_with("li is not on the page"), "{}", out.detail);

    let out = execute_with(&mut ListPage::default().list("li", 201).driver(Arc::default()), &order(json!(["a", "b"])), &quick()).await;
    assert!(
        !out.ok && out.detail.ends_with("matched 201 items, more than the 200 expect_order reads - narrow the list"),
        "{}",
        out.detail
    );
}

#[tokio::test]
async fn order_looks_again_when_an_item_is_detached_mid_read() {
    let build = |detached_looks: usize| {
        let mut page = items(&["All", "Draft"]);
        page.detached = vec!["c1".to_string()];
        page.detached_looks = detached_looks;
        page
    };
    let looks = Arc::new(AtomicUsize::new(0));
    let out = execute_with(&mut build(1).driver(looks.clone()), &order(json!(["All", "Draft"])), &quick()).await;
    assert!(out.ok, "{}", out.detail);
    assert!(looks.load(Ordering::SeqCst) >= 2, "a second look was made");

    let out = execute_with(&mut build(usize::MAX).driver(Arc::default()), &order(json!(["All", "Draft"])), &quick()).await;
    assert!(!out.ok && out.detail.ends_with("the list changed while it was read"), "{}", out.detail);
}

/// A list that has not finished drawing passes only once it has held still,
/// like `expect_each`: the items drawn so far may already hold the texts in
/// order.
#[tokio::test]
async fn order_passes_a_stable_list_only_after_it_has_held_still() {
    let page = items(&["All", "Draft"]);
    let looks = Arc::new(AtomicUsize::new(0));
    let started = std::time::Instant::now();
    let out = execute_with(
        &mut page.driver(looks.clone()),
        &action(json!({ "kind": "expect_order", "selector": { "css": "li" }, "texts": ["All", "Draft"], "timeout_ms": 2000 })),
        &quick(),
    )
    .await;
    assert!(out.ok, "{}", out.detail);
    assert!(looks.load(Ordering::SeqCst) >= 3, "passed on {} look(s)", looks.load(Ordering::SeqCst));
    assert!(started.elapsed() >= Duration::from_millis(700), "passed after {:?}", started.elapsed());
}

/// A look that runs out of time on a long list, after it has read some of
/// the items, is the list check's own failure, not a silent browser.
#[tokio::test]
async fn order_overrunning_look_is_the_lists_own_failure() {
    use v2_lib::browser::expect::READ_TEXT_JS;
    let reads = Arc::new(AtomicUsize::new(0));
    let mut d = items(&["a", "b", "c"]).driver(Arc::default()).answering_first(move |method, params| {
        (method == "Runtime.callFunctionOn" && params["functionDeclaration"] == READ_TEXT_JS && reads.fetch_add(1, Ordering::SeqCst) >= 1)
            .then(|| Err(CdpError::Timeout { what: "Runtime.callFunctionOn".to_string(), ms: 50 }))
    });
    let out = execute_with(&mut d, &order(json!(["a", "b"])), &quick()).await;
    assert!(!out.ok);
    assert_eq!(out.detail, "waited 250ms: li could not read every item in time - narrow the list, or allow more time");
    assert!(!out.harness);
}

/// Not one item read: the browser's silence.
#[tokio::test]
async fn order_a_browser_that_goes_silent_after_the_list_was_found_is_a_harness_timeout() {
    use v2_lib::browser::expect::READ_TEXT_JS;
    let mut d = items(&["a", "b", "c"]).driver(Arc::default()).answering_first(|method, params| {
        (method == "Runtime.callFunctionOn" && params["functionDeclaration"] == READ_TEXT_JS)
            .then(|| Err(CdpError::Timeout { what: "Runtime.callFunctionOn".to_string(), ms: 50 }))
    });
    let out = execute_with(&mut d, &order(json!(["a", "b"])), &quick()).await;
    assert!(!out.ok);
    assert!(out.harness, "{}", out.detail);
}

/// A pass held when a later look is cut off is still the answer.
#[tokio::test]
async fn order_a_held_pass_survives_a_look_cut_off_at_the_deadline() {
    use v2_lib::browser::expect::READ_TEXT_JS;
    let reads = Arc::new(AtomicUsize::new(0));
    let mut d = items(&["a", "b"]).driver(Arc::default()).answering_first(move |method, params| {
        if method == "Runtime.callFunctionOn" && params["functionDeclaration"] == READ_TEXT_JS {
            let n = reads.fetch_add(1, Ordering::SeqCst) + 1;
            if n >= 6 && n % 2 == 0 {
                return Some(Err(CdpError::Timeout { what: "Runtime.callFunctionOn".to_string(), ms: 50 }));
            }
        }
        None
    });
    let out = execute_with(
        &mut d,
        &action(json!({ "kind": "expect_order", "selector": { "css": "li" }, "texts": ["a", "b"], "timeout_ms": 1500 })),
        &quick(),
    )
    .await;
    assert!(out.ok, "{}", out.detail);
}

/// A form control in the list is shown by its label, never by what was
/// typed into it.
#[tokio::test]
async fn order_names_a_control_by_its_label_not_its_value() {
    let mut page = ListPage::default().list("input.secret", 2).text("c1", "hunter2").text("c2", "swordfish");
    page.names.insert("c1".to_string(), "Password".to_string());
    page.names.insert("c2".to_string(), "Confirm".to_string());
    let out = execute_with(
        &mut page.driver(Arc::default()),
        &action(json!({ "kind": "expect_order", "selector": { "css": "input.secret" }, "texts": ["nope", "never"] })),
        &quick(),
    )
    .await;
    assert!(!out.ok);
    assert!(!out.detail.contains("hunter2") && !out.detail.contains("swordfish"), "a typed value reached the failure: {}", out.detail);
    assert!(out.detail.contains("saw \"Password\", \"Confirm\""), "{}", out.detail);
}

// ---- expect_position: where one element sits against another ----------

fn rect(x: f64, y: f64, w: f64, h: f64) -> v2_lib::browser::position::Rect {
    v2_lib::browser::position::Rect { x, y, w, h }
}

#[test]
fn position_relations_hold_within_one_pixel() {
    use v2_lib::browser::position::{holds, shown, Relation::*};
    let b = rect(100.0, 100.0, 200.0, 100.0); // 100..300 by 100..200
    let table = [
        (LeftOf, rect(0.0, 100.0, 100.0, 10.0), true), // a's right edge is b's left edge
        (LeftOf, rect(0.0, 100.0, 101.0, 10.0), true), // one pixel over
        (LeftOf, rect(0.0, 100.0, 101.01, 10.0), false),
        (RightOf, rect(299.0, 100.0, 10.0, 10.0), true), // a.x == b.x + b.w - 1
        (RightOf, rect(298.99, 100.0, 10.0, 10.0), false),
        (RightOf, rect(300.0, 100.0, 10.0, 10.0), true),
        (Above, rect(100.0, 0.0, 10.0, 101.0), true),
        (Above, rect(100.0, 0.0, 10.0, 101.01), false),
        (Below, rect(100.0, 199.0, 10.0, 10.0), true),
        (Below, rect(100.0, 198.99, 10.0, 10.0), false),
        (Inside, rect(100.0, 100.0, 200.0, 100.0), true), // the same box
        (Inside, rect(99.0, 99.0, 202.0, 102.0), true),   // one pixel out all round
        (Inside, rect(98.99, 100.0, 50.0, 10.0), false),
        (Inside, rect(100.0, 100.0, 201.01, 10.0), false),
        (Inside, rect(150.0, 100.0, 10.0, 101.01), false),
        (InTopLeft, rect(100.0, 100.0, 20.0, 20.0), true),
        (InTopLeft, rect(190.0, 100.0, 20.0, 20.0), true), // centre at 200: on the midline, both halves
        (InTopLeft, rect(191.0, 100.0, 20.0, 20.0), true), // a pixel past it still counts
        (InTopLeft, rect(191.01, 100.0, 20.0, 20.0), false), // past the pixel: the right half
        (InTopLeft, rect(200.0, 100.0, 20.0, 20.0), false), // centre at 210: the right half
        (InTopRight, rect(280.0, 100.0, 20.0, 20.0), true),
        (InTopRight, rect(100.0, 100.0, 20.0, 20.0), false),
        (InBottomLeft, rect(100.0, 180.0, 20.0, 20.0), true),
        (InBottomLeft, rect(100.0, 100.0, 20.0, 20.0), false),
        (InBottomRight, rect(280.0, 180.0, 20.0, 20.0), true),
        (InBottomRight, rect(280.0, 100.0, 20.0, 20.0), false),
        // A corner is inside first.
        (InTopLeft, rect(0.0, 0.0, 20.0, 20.0), false),
    ];
    for (relation, a, expected) in table {
        assert_eq!(holds(relation, a, b), expected, "{relation:?} {}", shown(&a));
    }
    // A box on the centre is inside, and on the midline both ways: in every
    // corner. One two pixels off the centre is only in the corners it leans to.
    let centred = rect(190.0, 140.0, 20.0, 20.0);
    for corner in [InTopLeft, InTopRight, InBottomLeft, InBottomRight] {
        assert!(holds(corner, centred, b), "{corner:?}");
    }
    assert!(holds(Inside, centred, b));
    let leaning = rect(192.0, 142.0, 20.0, 20.0); // centre (202, 152): right and below
    for (corner, expected) in [(InTopLeft, false), (InTopRight, false), (InBottomLeft, false), (InBottomRight, true)] {
        assert_eq!(holds(corner, leaning, b), expected, "{corner:?}");
    }
    // A button centred up a one-row bar, in its right half: top-right.
    let bar = rect(0.0, 0.0, 800.0, 48.0);
    assert!(holds(InTopRight, rect(702.0, 8.0, 90.0, 32.0), bar));
    assert!(!holds(InTopLeft, rect(702.0, 8.0, 90.0, 32.0), bar));
    assert_eq!(shown(&rect(0.4, 9.6, 399.5, 60.0)), "(0, 10) 400x60");
}

fn position(relation: &str) -> Action {
    action(json!({ "kind": "expect_position", "selector": { "css": "#a" }, "relative_to": { "css": "#bar" }, "relation": relation }))
}

fn bar_page() -> ListPage {
    ListPage::default().one("#a", "a").one("#bar", "bar").at("a", 300.0, 10.0, 80.0, 30.0).at("bar", 0.0, 0.0, 400.0, 60.0)
}

#[tokio::test]
async fn position_passes_and_fails_naming_both_boxes() {
    let mut d = bar_page().driver(Arc::default());
    let out = execute_with(&mut d, &position("in_top_right"), &quick()).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(out.detail, "#a is in the top-right of #bar");
    assert!(d.deadline_was_cleared());

    let out = execute_with(&mut bar_page().driver(Arc::default()), &position("left_of"), &quick()).await;
    assert!(!out.ok);
    assert_eq!(out.detail, "waited 250ms: #a is not left of #bar: it is at (300, 10) 80x30, and #bar at (0, 0) 400x60");
}

#[tokio::test]
async fn position_says_when_its_reference_is_missing() {
    let page = ListPage::default().one("#a", "a").at("a", 300.0, 10.0, 80.0, 30.0);
    let out = execute_with(&mut page.driver(Arc::default()), &position("inside"), &quick()).await;
    assert!(!out.ok);
    assert!(out.detail.ends_with("cannot be placed: #bar is not on the page"), "{}", out.detail);

    // The element itself missing is said as every one-element check says it.
    let page = ListPage::default().one("#bar", "bar").at("bar", 0.0, 0.0, 400.0, 60.0);
    let out = execute_with(&mut page.driver(Arc::default()), &position("inside"), &quick()).await;
    assert!(!out.ok && out.detail.ends_with("#a is not on the page"), "{}", out.detail);

    // A reference that matches several cannot say where it is.
    let mut page = bar_page();
    page.found.insert(("doc".to_string(), "#bar".to_string()), vec!["bar".into(), "bar2".into()]);
    let out = execute_with(&mut page.driver(Arc::default()), &position("inside"), &quick()).await;
    assert!(!out.ok && out.detail.contains("cannot be placed: #bar matched 2 elements"), "{}", out.detail);
}

// ---- fix round: no-size boxes, settling positions, order holds --------

/// A box of no size (`display: none`, `display: contents`) is nowhere: it
/// is never right of, below, left of or above anything.
#[tokio::test]
async fn position_refuses_a_box_of_no_size() {
    // The reference has no box (the fake page draws what it is not told of
    // at 0x0).
    let no_bar = || ListPage::default().one("#a", "a").one("#bar", "bar").at("a", 300.0, 10.0, 80.0, 30.0);
    for relation in ["right_of", "below", "left_of", "above", "inside", "in_top_right"] {
        let out = execute_with(&mut no_bar().driver(Arc::default()), &position(relation), &quick()).await;
        assert!(!out.ok, "{relation} passed against a box of no size: {}", out.detail);
        assert!(out.detail.ends_with("cannot be placed: #bar is drawn at no size"), "{}", out.detail);
    }
    // The element itself has none.
    let no_a = || ListPage::default().one("#a", "a").one("#bar", "bar").at("bar", 0.0, 0.0, 400.0, 60.0);
    for relation in ["left_of", "above", "right_of", "inside"] {
        let out = execute_with(&mut no_a().driver(Arc::default()), &position(relation), &quick()).await;
        assert!(!out.ok, "{relation} passed with an element of no size: {}", out.detail);
        assert!(out.detail.ends_with("cannot be placed: #a is drawn at no size"), "{}", out.detail);
    }
    // A box with a width and no height is none either.
    let page = ListPage::default().one("#a", "a").one("#bar", "bar").at("a", 5.0, 5.0, 80.0, 0.0).at("bar", 0.0, 0.0, 400.0, 60.0);
    let out = execute_with(&mut page.driver(Arc::default()), &position("inside"), &quick()).await;
    assert!(!out.ok && out.detail.ends_with("cannot be placed: #a is drawn at no size"), "{}", out.detail);
    assert_eq!(
        v2_lib::autorun::patterns::classify(&out.detail, Some("#a")),
        v2_lib::autorun::patterns::ErrorClass::NotVisible
    );
}

fn timed(relation: &str) -> Action {
    action(json!({
        "kind": "expect_position", "selector": { "css": "#a" }, "relative_to": { "css": "#bar" },
        "relation": relation, "timeout_ms": 3000
    }))
}

/// A box still moving is not at rest: the pass is held until both boxes
/// have stayed where they are for the settling time.
#[tokio::test]
async fn position_passes_only_once_both_boxes_are_at_rest() {
    // At rest: it passes once it has held still.
    let started = std::time::Instant::now();
    let out = execute_with(&mut bar_page().driver(Arc::default()), &timed("in_top_right"), &quick()).await;
    assert!(out.ok, "{}", out.detail);
    assert!(started.elapsed() >= Duration::from_millis(700), "passed after {:?}", started.elapsed());

    // Moving at the third look (a panel sliding in): the hold starts again.
    let mut page = bar_page();
    page.moves_at = 5; // two document reads a look: the third look
    page.moved.insert("a".to_string(), (320.0, 10.0, 80.0, 30.0));
    let started = std::time::Instant::now();
    let out = execute_with(&mut page.driver(Arc::default()), &timed("in_top_right"), &quick()).await;
    assert!(out.ok, "{}", out.detail);
    assert!(started.elapsed() >= Duration::from_millis(1200), "a moved box passed after {:?}", started.elapsed());

    // Within a pixel is rest: a box that shifts by half a pixel does not restart it.
    let mut page = bar_page();
    page.moves_at = 5; // two document reads a look: the third look
    page.moved.insert("a".to_string(), (300.5, 10.0, 80.0, 30.0));
    let started = std::time::Instant::now();
    let out = execute_with(&mut page.driver(Arc::default()), &timed("in_top_right"), &quick()).await;
    assert!(out.ok, "{}", out.detail);
    assert!(started.elapsed() < Duration::from_millis(1100), "a half pixel restarted the hold: {:?}", started.elapsed());
}

/// Each look is compared with the look before it: a box easing into place
/// half a pixel a look is at rest, where a fixed anchor (1.5 px off by the
/// fourth look) would have kept restarting until the deadline.
#[tokio::test]
async fn rolling_hold_passes_slow_settle() {
    let mut page = bar_page();
    // Two document reads a look: a quarter pixel each, half a pixel a look.
    page.drift.insert("a".to_string(), 0.25);
    let started = std::time::Instant::now();
    let out = execute_with(&mut page.driver(Arc::default()), &timed("in_top_right"), &quick()).await;
    assert!(out.ok, "{}", out.detail);
    assert!(started.elapsed() >= Duration::from_millis(700), "passed after {:?}", started.elapsed());
    assert!(started.elapsed() < Duration::from_millis(2000), "kept restarting: {:?}", started.elapsed());
}

/// A look where a target is gone restarts the hold but does not end the
/// wait: the pass that follows is held afresh and passes before the timeout.
#[tokio::test]
async fn brief_miss_restarts_hold_but_keeps_waiting() {
    let mut page = bar_page();
    page.blank_at = 4; // the second look
    let started = std::time::Instant::now();
    let out = execute_with(&mut page.driver(Arc::default()), &timed("in_top_right"), &quick()).await;
    assert!(out.ok, "{}", out.detail);
    // The hold began again at the third look: a full settle after it.
    assert!(started.elapsed() >= Duration::from_millis(1200), "passed after {:?}", started.elapsed());
    assert!(started.elapsed() < Duration::from_millis(2900), "waited to the deadline: {:?}", started.elapsed());
}

#[test]
fn centred_in_holds_within_two_px() {
    use v2_lib::browser::position::{holds, Relation::CentredIn};
    let inner = rect(100.0, 10.0, 200.0, 20.0); // centre 200
    assert!(holds(CentredIn, inner, rect(0.0, 0.0, 401.0, 100.0))); // centre 200.5
    assert!(holds(CentredIn, inner, rect(0.0, 0.0, 404.0, 100.0))); // centre 202: on the line
    assert!(!holds(CentredIn, inner, rect(0.0, 0.0, 406.0, 100.0))); // centre 203
    // Only the horizontal centre counts.
    assert!(holds(CentredIn, inner, rect(0.0, 500.0, 400.0, 10.0)));
}

#[test]
fn centred_vertically_in_holds() {
    use v2_lib::browser::position::{holds, Relation::CentredVerticallyIn};
    let inner = rect(10.0, 40.0, 20.0, 20.0); // centre 50
    assert!(holds(CentredVerticallyIn, inner, rect(500.0, 0.0, 10.0, 101.0)));
    assert!(holds(CentredVerticallyIn, inner, rect(500.0, 0.0, 10.0, 104.0)));
    assert!(!holds(CentredVerticallyIn, inner, rect(500.0, 0.0, 10.0, 106.0)));
}

#[test]
fn left_aligned_with_holds_within_one_px() {
    use v2_lib::browser::position::{holds, Relation::LeftAlignedWith};
    let b = rect(10.8, 200.0, 50.0, 50.0);
    assert!(holds(LeftAlignedWith, rect(10.0, 0.0, 99.0, 10.0), b));
    assert!(!holds(LeftAlignedWith, rect(10.0, 0.0, 99.0, 10.0), rect(12.0, 200.0, 50.0, 50.0)));
}

#[test]
fn right_aligned_with_holds() {
    use v2_lib::browser::position::{holds, Relation::RightAlignedWith};
    let b = rect(0.0, 0.0, 300.0, 50.0); // right edge 300
    assert!(holds(RightAlignedWith, rect(200.0, 90.0, 100.5, 10.0), b));
    assert!(!holds(RightAlignedWith, rect(200.0, 90.0, 102.0, 10.0), b));
    assert!(!holds(RightAlignedWith, rect(0.0, 90.0, 100.0, 10.0), b)); // left edges meet, right edges do not
}

#[test]
fn top_aligned_with_holds() {
    use v2_lib::browser::position::{holds, Relation::TopAlignedWith};
    let b = rect(0.0, 40.0, 50.0, 50.0);
    assert!(holds(TopAlignedWith, rect(500.0, 40.9, 5.0, 5.0), b));
    assert!(!holds(TopAlignedWith, rect(500.0, 42.0, 5.0, 5.0), b));
}

#[tokio::test]
async fn failure_text_names_the_new_relation() {
    for (relation, words) in [
        ("centred_in", "centred in"),
        ("centred_vertically_in", "centred vertically in"),
        ("left_aligned_with", "left-aligned with"),
        ("right_aligned_with", "right-aligned with"),
        ("top_aligned_with", "top-aligned with"),
    ] {
        // #a at x 300, y 10, 80x30 in #bar at 0,0 400x60: centre 340 against 200; edges apart.
        let out = execute_with(&mut bar_page().driver(Arc::default()), &position(relation), &quick()).await;
        assert!(!out.ok, "{relation}: {}", out.detail);
        assert!(out.detail.contains(&format!("is not {words} #bar: it is at (300, 10) 80x30, and #bar at (0, 0) 400x60")), "{}", out.detail);
        assert_eq!(
            v2_lib::autorun::patterns::classify(&out.detail, Some("#a")),
            v2_lib::autorun::patterns::classify(
                "waited 250ms: #a is not left of #bar: it is at (300, 10) 80x30, and #bar at (0, 0) 400x60",
                Some("#a")
            ),
            "{relation}"
        );
    }
}

/// A list re-sorted during the hold is a new list: the hold starts again.
#[tokio::test]
async fn order_hold_starts_again_when_the_items_change() {
    let mut page = items(&["All", "Draft", "Zed"]);
    page.grows_at = 3;
    page.grown.insert(("doc".to_string(), "li".to_string()), vec!["c1".into(), "c3".into(), "c2".into()]);
    let started = std::time::Instant::now();
    let out = execute_with(
        &mut page.driver(Arc::default()),
        &action(json!({ "kind": "expect_order", "selector": { "css": "li" }, "texts": ["All", "Zed"], "timeout_ms": 3000 })),
        &quick(),
    )
    .await;
    assert!(out.ok, "{}", out.detail);
    // It held from the first look; the re-sort at the third (500 ms) began it again.
    assert!(started.elapsed() >= Duration::from_millis(1200), "a re-sorted list passed after {:?}", started.elapsed());
}

/// Each wanted text takes its own item.
#[tokio::test]
async fn order_with_a_text_twice_needs_two_items() {
    let two = ["A", "A"];
    let out = execute_with(&mut items(&["A", "B"]).driver(Arc::default()), &order(json!(two)), &quick()).await;
    assert!(!out.ok && out.detail.contains("\"A\" is not after \"A\""), "{}", out.detail);
    let out = execute_with(&mut items(&["A", "B", "A"]).driver(Arc::default()), &order(json!(two)), &quick()).await;
    assert!(out.ok, "{}", out.detail);
}

/// A select is shown by the option that was compared, a text field by its name.
#[tokio::test]
async fn order_shows_a_select_by_its_chosen_option() {
    let mut page = ListPage::default().list("select.pick", 2).text("c1", "Two").text("c2", "Open");
    page.names.insert("c1".to_string(), "Pick".to_string());
    page.names.insert("c2".to_string(), "State".to_string());
    page.selects.insert("c1".to_string());
    let out = execute_with(
        &mut page.driver(Arc::default()),
        &action(json!({ "kind": "expect_order", "selector": { "css": "select.pick" }, "texts": ["nope", "never"] })),
        &quick(),
    )
    .await;
    assert!(!out.ok);
    assert!(out.detail.contains("saw \"Two\", \"State\""), "{}", out.detail);
}

/// The pure rule, on its own: `look_order` judges through it.
#[test]
fn order_judge_is_greedy_collapsed_and_cut() {
    use v2_lib::browser::order::judge;
    let s = |v: &[&str]| v.iter().map(|t| t.to_string()).collect::<Vec<_>>();
    // Others between, the earliest later item each time.
    assert_eq!(judge(&s(&["a", "c"]), &s(&["a", "b", "c"])).unwrap(), "reads \"a\", \"c\" in that order");
    // The same text twice needs two items.
    assert!(judge(&s(&["a", "a"]), &s(&["a", "b"])).is_err());
    assert!(judge(&s(&["a", "a"]), &s(&["a", "a b"])).is_ok());
    // One item never answers two texts.
    assert!(judge(&s(&["a", "b"]), &s(&["a b"])).is_err());
    // An item contains the text (collapsed, case kept): "Paid" is in "Part Paid".
    assert!(judge(&s(&["Paid", "Unpaid"]), &s(&["Part   Paid", "Unpaid"])).is_ok());
    assert!(judge(&s(&["paid", "Unpaid"]), &s(&["Part Paid", "Unpaid"])).is_err());
    // The failure names the first text with no place.
    assert_eq!(
        judge(&s(&["x", "y"]), &s(&["a"])).unwrap_err(),
        "expected text order \"x\", \"y\" but \"x\" is in none of them; saw \"a\""
    );
    assert_eq!(
        judge(&s(&["a", "b", "c"]), &s(&["b", "a", "c"])).unwrap_err(),
        "expected text order \"a\", \"b\", \"c\" but \"b\" is not after \"a\"; saw \"b\", \"a\", \"c\""
    );
    // Ten items are shown, then the count of the rest.
    let many: Vec<String> = (0..12).map(|i| format!("i{i}")).collect();
    assert!(judge(&s(&["i1", "zz"]), &many).unwrap_err().ends_with("\"i9\" and 2 more"));
}

// ---- a password input's value is never put in a sentence ----------------

const SECRET: &str = "hunter2-Secret";

/// Runs `check` against one password input (or an ordinary text input when
/// `password` is false) holding `SECRET`.
async fn on_input(password: bool, attribute: Option<&'static str>, check: Value) -> v2_lib::browser::actions::ActionOutcome {
    let mut d = FakePage { texts: vec![SECRET], attribute, password, ..FakePage::default() }.driver();
    execute_with(&mut d, &action(check), &quick()).await
}

/// `expect_text`, `expect_contains_text`, `expect_text` with `matches` and
/// `expect_attribute` on `value`, passing and failing, against a password
/// input: `(a password field)` stands where the value would be.
#[tokio::test]
async fn no_check_shows_a_password_fields_value() {
    let sel = json!({ "css": "#password" });
    let checks = [
        // Passing, then failing.
        json!({ "kind": "expect_text", "selector": sel, "equals": SECRET }),
        json!({ "kind": "expect_text", "selector": sel, "equals": "other" }),
        json!({ "kind": "expect_contains_text", "selector": sel, "value": "hunter2" }),
        json!({ "kind": "expect_contains_text", "selector": sel, "value": "nothing" }),
        json!({ "kind": "expect_text", "selector": sel, "matches": "^h.+t" }),
        json!({ "kind": "expect_text", "selector": sel, "matches": "^x.+t" }),
        json!({ "kind": "expect_attribute", "selector": sel, "name": "value", "equals": SECRET }),
        json!({ "kind": "expect_attribute", "selector": sel, "name": "value", "equals": "other" }),
        json!({ "kind": "expect_attribute", "selector": sel, "name": "value", "matches": "^h.+t" }),
        json!({ "kind": "expect_attribute", "selector": sel, "name": "value", "matches": "^x.+t" }),
        json!({ "kind": "expect_attribute", "selector": sel, "name": "value", "absent": true }),
    ];
    for (i, check) in checks.iter().enumerate() {
        let out = on_input(true, Some(SECRET), check.clone()).await;
        assert_eq!(out.ok, i % 2 == 0 && i < 10, "{check}: {}", out.detail);
        assert!(!out.detail.contains("hunter2"), "{check} showed the value: {}", out.detail);
        // The passes that name the text say what stood in its place.
        if out.ok && !matches!(check["matches"], Value::String(_)) {
            assert!(out.detail.contains("(a password field)"), "{check}: {}", out.detail);
        }
    }
    // The exact sentences.
    let out = on_input(true, None, checks[0].clone()).await;
    assert_eq!(out.detail, "#password says (a password field)");
    let out = on_input(true, None, checks[1].clone()).await;
    assert!(out.detail.ends_with("expected text \"other\" but saw (a password field)"), "{}", out.detail);
}

/// Another field, and another attribute of a password input, still show
/// what they hold: a typo is what the sentence is for.
#[tokio::test]
async fn an_ordinary_field_still_shows_its_value() {
    let sel = json!({ "css": "#name" });
    let out = on_input(false, Some(SECRET), json!({ "kind": "expect_text", "selector": sel, "equals": "other" })).await;
    assert!(!out.ok && out.detail.ends_with("expected text \"other\" but saw \"hunter2-Secret\""), "{}", out.detail);
    let out = on_input(false, Some(SECRET), json!({ "kind": "expect_text", "selector": sel, "equals": SECRET })).await;
    assert_eq!(out.detail, "#name says \"hunter2-Secret\"");
    let out = on_input(false, Some(SECRET), json!({ "kind": "expect_attribute", "selector": sel, "name": "value", "equals": "other" })).await;
    assert!(out.detail.ends_with("expected value=\"other\" but saw \"hunter2-Secret\""), "{}", out.detail);
    // A password input's other attributes are not what it holds.
    let out = on_input(true, Some("Your password"), json!({ "kind": "expect_attribute", "selector": sel, "name": "placeholder", "equals": "Pass" })).await;
    assert!(out.detail.ends_with("but saw \"Your password\""), "{}", out.detail);
}

/// The words a check compares are the drawn ones, unless CSS draws the page's
/// words in other capitals: then the page's own words count. Only the letter
/// case may differ; a hidden tooltip's words never pass.
#[test]
fn the_written_text_counts_only_when_only_the_letter_case_differs() {
    use v2_lib::browser::expect::text_as_case;
    assert_eq!(text_as_case("DURATION", "Duration", "Duration", true), ("Duration", true));
    assert_eq!(text_as_case("Duration", "Duration", "Duration", true), ("Duration", false));
    // Hidden text never passes.
    assert_eq!(text_as_case("DURATION", "Duration (days)", "Duration (days)", true), ("DURATION", false));
    assert_eq!(text_as_case("TOTAL DURATION", "Total Duration", "Duration", false), ("Total Duration", true));
    assert_eq!(text_as_case("DURATION", "Duration", "Length", true), ("DURATION", false));
}

#[tokio::test]
async fn expect_text_matches_the_case_words_as_written_when_css_draws_capitals() {
    let mut d = FakePage { texts: vec!["DURATION"], written: Some("Duration"), ..FakePage::default() }.driver();
    let out = execute_with(
        &mut d,
        &action(json!({ "kind": "expect_text", "selector": { "css": "label" }, "equals": "Duration" })),
        &quick(),
    )
    .await;
    assert!(out.ok, "{}", out.detail);
    assert!(out.detail.contains("as written in the page; drawn \"DURATION\""), "{}", out.detail);
}

#[tokio::test]
async fn expect_contains_text_matches_as_written_too() {
    let mut d = FakePage { texts: vec!["TOTAL DURATION"], written: Some("Total Duration"), ..FakePage::default() }.driver();
    let out = execute_with(
        &mut d,
        &action(json!({ "kind": "expect_contains_text", "selector": { "css": "label" }, "value": "Duration" })),
        &quick(),
    )
    .await;
    assert!(out.ok, "{}", out.detail);
    assert!(out.detail.contains("as written in the page"), "{}", out.detail);
}

/// A text that already reads as the case says it never asks the page for
/// anything more.
#[tokio::test]
async fn a_drawn_match_never_reads_the_written_text() {
    use v2_lib::browser::expect::WRITTEN_TEXT_JS;
    let mut d = FakePage { texts: vec!["Duration"], ..FakePage::default() }.driver();
    let out = execute_with(
        &mut d,
        &action(json!({ "kind": "expect_text", "selector": { "css": "label" }, "equals": "Duration" })),
        &quick(),
    )
    .await;
    assert!(out.ok, "{}", out.detail);
    assert!(!out.detail.contains("as written"), "{}", out.detail);
    assert!(
        !d.calls_to("Runtime.callFunctionOn").iter().any(|p| p["functionDeclaration"] == WRITTEN_TEXT_JS),
        "the written text was read for a drawn match"
    );
}

#[tokio::test]
async fn a_text_that_differs_in_more_than_case_still_fails() {
    let mut d = FakePage { texts: vec!["DURATION"], written: Some("Period"), ..FakePage::default() }.driver();
    let out = execute_with(
        &mut d,
        &action(json!({ "kind": "expect_text", "selector": { "css": "label" }, "equals": "Duration" })),
        &quick(),
    )
    .await;
    assert!(!out.ok && out.detail.contains("DURATION"), "{}", out.detail);
}

/// A locator that found its element by the page's own words (CSS draws them in
/// capitals) says so in the action's outcome, and in a check's.
#[tokio::test]
async fn an_action_found_by_the_words_as_written_says_so() {
    // The page flags the array a text locator returned, as `TEXT_JS` does.
    let flagged = || {
        let page = FakePage::default();
        common::ScriptedDriver::new(move |method, params| {
            let mut answer = page.answer(method, params)?;
            if method == "Runtime.getProperties" {
                if let Some(list) = answer["result"].as_array_mut() {
                    list.push(json!({ "name": "asWritten", "value": { "type": "boolean", "value": true } }));
                }
            }
            Ok(answer)
        })
    };
    let target = json!({ "text": "Save draft", "exact": true });
    let mut d = flagged();
    let out = execute_with(&mut d, &action(json!({ "kind": "click", "selector": target })), &quick()).await;
    assert!(out.ok, "{}", out.detail);
    assert!(out.detail.contains("as written in the page"), "{}", out.detail);
    let mut d = flagged();
    let out = execute_with(&mut d, &action(json!({ "kind": "fill", "selector": target, "value": "x" })), &quick()).await;
    assert!(out.ok && out.detail.contains("as written in the page"), "{}", out.detail);
    let mut d = flagged();
    let out = execute_with(&mut d, &action(json!({ "kind": "expect_visible", "selector": target })), &quick()).await;
    assert!(out.ok && out.detail.contains("as written in the page"), "{}", out.detail);
    // And a locator that matched the drawn words says nothing of it.
    let mut d = FakePage::default().driver();
    let out = execute_with(&mut d, &action(json!({ "kind": "click", "selector": target })), &quick()).await;
    assert!(out.ok && !out.detail.contains("as written"), "{}", out.detail);
}

/// The number a count is read from is the one the exported JS `/-?\d+/`
/// reads: ASCII digits only, so an Arabic-Indic digit before an ASCII number
/// is skipped by both.
#[test]
fn first_integer_reads_ascii_digits_only() {
    use v2_lib::browser::expect::first_integer;
    assert_eq!(first_integer("Showing \u{0663} of 12 rows"), Some(12));
    assert_eq!(first_integer("\u{0665}\u{0666}"), None);
    assert_eq!(first_integer("moved -3 places"), Some(-3));
    assert_eq!(first_integer("1,000"), Some(1));
}
