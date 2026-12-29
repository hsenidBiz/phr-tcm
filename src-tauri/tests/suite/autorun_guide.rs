//! The guide an AI assistant reads before writing an action script, and
//! the process-wide root that lets the bridge write one.
//!
//! The bridge runs without a `tauri::AppHandle`, so it cannot ask Tauri
//! where the app data lives. The app hands it the path once at startup -
//! the same shape `/begin` already uses for its plan-file sink.

use v2_lib::autorun::guide::{autorun_guide, ACTION_KINDS};
use v2_lib::autorun::recipe::SignInRecipe;
use v2_lib::autorun::store::{configured_root, set_root};
use v2_lib::browser::actions::{Action, DialogAnswer};

/// The Quick rules carry one more line while another test holds the extras
/// lock (`serial::crystal_on`), so a test that counts their lines, or reads
/// them twice and compares, holds that lock too.
fn steady_quick_rules() -> std::sync::MutexGuard<'static, ()> {
    crate::serial::extras()
}

/// The guide is built from Markdown files with include_str!, so a file saved
/// with CRLF in a working tree would change what the assistant reads without
/// git showing a diff. The compiled guide must hold no carriage return.
#[test]
fn the_compiled_guide_holds_no_carriage_return() {
    assert!(!autorun_guide().contains('\r'), "a guide source file has CRLF line endings");
}

/// Drift gate. An action the executor understands but the guide never
/// mentions is one the assistant will never write; an action the guide
/// advertises but serde does not produce is one it will write and the
/// runner will reject. Both directions are checked here, so adding a
/// variant to `Action` without touching the guide fails.
#[test]
fn the_guide_names_every_action_the_executor_can_run() {
    let g = autorun_guide();
    for kind in ACTION_KINDS {
        assert!(g.contains(kind), "the guide never mentions `{kind}`");
    }

    // And the names are the ones serde actually emits, not a wish list.
    let samples = vec![
        Action::Navigate { url: "u".into() },
        Action::Click { selector: "s".into() },
        Action::Fill { selector: "s".into(), value: "v".into(), sensitive: false },
        serde_json::from_value(serde_json::json!({ "kind": "select_option", "selector": "s", "label": "v" })).unwrap(),
        Action::Hover { selector: "s".into(), within_ms: None },
        serde_json::from_value(serde_json::json!({ "kind": "scroll", "to": "bottom" })).unwrap(),
        Action::WaitFor { selector: "s".into(), timeout_ms: 1 },
        Action::CheckText { value: "v".into(), sensitive: false },
        Action::CheckUrl { contains: "c".into(), equals: None, same_as: None, timeout_ms: None },
        Action::RememberUrl { name: "a".into() },
        Action::RememberText { selector: "s".into(), name: "a".into() },
        Action::ExpectVisible { selector: "s".into(), timeout_ms: None },
        Action::ExpectHidden { selector: "s".into(), timeout_ms: None },
        Action::ExpectText { selector: "s".into(), equals: Some("v".into()), matches: None, same_as: None, timeout_ms: None, sensitive: false },
        Action::ExpectTextMoved { selector: "s".into(), same_as: "n".into(), by: 1, timeout_ms: None },
        Action::ExpectContainsText { selector: "s".into(), value: "v".into(), timeout_ms: None, sensitive: false },
        Action::ExpectCount { selector: "s".into(), equals: Some(1), at_least: None, at_most: None, timeout_ms: None },
        Action::ExpectAttribute { selector: "s".into(), name: "n".into(), equals: Some("v".into()), matches: None, absent: false, timeout_ms: None },
        serde_json::from_value(serde_json::json!({ "kind": "expect_style", "selector": "s", "property": "color", "equals": "red" })).unwrap(),
        Action::ExpectEnabled { selector: "s".into(), timeout_ms: None },
        Action::ExpectDisabled { selector: "s".into(), timeout_ms: None },
        Action::ExpectChecked { selector: "s".into(), checked: true, timeout_ms: None },
        Action::ExpectNoChange { selector: "s".into(), region: None, within_ms: None },
        Action::SignIn { account: "a".into() },
        Action::Upload { selector: "s".into(), file: "f.pdf".into() },
        Action::ExpectResponse { method: None, url_contains: "/x".into(), status: 200, json: None, timeout_ms: None, not_before_ms: None, started_within_ms: None, same_document: false, stray: Default::default() },
        Action::ApiRequest { path: "/api/x".into(), query: Default::default(), expect: Default::default(), stray: Default::default() },
        Action::WhenVisible { selector: "s".into(), within_ms: None, then: vec![Action::Click { selector: "s".into() }] },
        Action::WhenHidden { selector: "s".into(), within_ms: None, then: vec![Action::Click { selector: "s".into() }] },
        Action::RepeatWhileVisible { selector: v2_lib::browser::locator::Target::One(v2_lib::browser::locator::LocatorStep { css: Some(".delete".into()), ..Default::default() }), max: Some(3), except: vec![], then: vec![Action::Click { selector: "s".into() }], settle_ms: None },
        Action::ExpectDownload {
            name: "a.csv".into(),
            within_ms: None,
            sheet: None,
            sheet_count: None,
            headers: None,
            cells: None,
            contains_text: None,
            pdf: None,
            stray: Default::default(),
        },
        Action::ExpectTab { name: "r".into(), url_contains: None, within_ms: None },
        Action::OpenTab { name: "r".into(), url: "/x".into() },
        Action::SwitchTab { name: "r".into() },
        Action::CloseTab { name: "r".into() },
        Action::ExpectTabClosed { name: "r".into(), within_ms: None },
        Action::Drag { from: "s".into(), to: "t".into(), position: None, within_ms: None },
        Action::ExpectDialog { text: None, contains: None, answer: DialogAnswer::Accept, prompt_text: None, within_ms: None },
        serde_json::from_value(serde_json::json!({ "kind": "expect_row", "table": "t", "cells": { "A": "b" } })).unwrap(),
        serde_json::from_value(serde_json::json!({ "kind": "expect_no_row", "table": "t", "cells": { "A": "b" } })).unwrap(),
        serde_json::from_value(serde_json::json!({ "kind": "expect_sorted", "table": "t", "column": "A", "order": "ascending" })).unwrap(),
        serde_json::from_value(serde_json::json!({ "kind": "expect_row_count", "table": "t", "equals": 1 })).unwrap(),
        serde_json::from_value(serde_json::json!({ "kind": "expect_each", "selector": "s", "not_empty": true })).unwrap(),
        serde_json::from_value(serde_json::json!({ "kind": "expect_order", "selector": "s", "texts": ["a", "b"] })).unwrap(),
        serde_json::from_value(serde_json::json!({ "kind": "expect_position", "selector": "s", "relative_to": "t", "relation": "inside" })).unwrap(),
        serde_json::from_value(serde_json::json!({ "kind": "expect_text_seen", "value": "v" })).unwrap(),
        serde_json::from_value(serde_json::json!({ "kind": "expect_no_message" })).unwrap(),
        serde_json::from_value(serde_json::json!({ "kind": "page_until", "next": "n", "until": "u", "max_pages": 2 })).unwrap(),
        serde_json::from_value(serde_json::json!({ "kind": "use_component", "component": "c" })).unwrap(),
    ];
    let emitted: Vec<String> = samples
        .iter()
        .map(|a| serde_json::to_value(a).unwrap()["kind"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        emitted,
        ACTION_KINDS.to_vec(),
        "ACTION_KINDS has drifted from what serde emits"
    );
}

/// The guide has to teach locators, or an assistant keeps writing the
/// fragile string form. And it must never suggest a fixed pause.
#[test]
fn the_guide_teaches_locators_and_forbids_pauses() {
    let g = autorun_guide();
    for term in ["\"role\"", "\"name\"", "\"exact\"", "\"nth\"", "\"visible\": false", "accessible name"] {
        assert!(g.contains(term), "the guide never mentions {term}");
    }
    assert!(g.contains("Never add a fixed pause"), "the guide must rule out sleeps");
    assert!(!g.contains('\u{2014}'), "no em dashes in text an assistant reads");
    // Every example that uses a locator must validate, not just parse.
    let example = first_balanced(&g, g.find("## A worked example").unwrap(), '[', ']');
    let steps: Vec<v2_lib::autorun::StepScript> = serde_json::from_str(example).unwrap();
    for s in &steps {
        for a in &s.actions {
            a.validate().unwrap_or_else(|e| panic!("the worked example has an invalid action: {e}"));
        }
    }
}

#[test]
fn the_guide_tells_assistants_what_simple_mode_hides() {
    let g = autorun_guide().split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(g.contains("## Basic mode"), "the guide needs its Basic mode section");
    assert!(
        g.contains("do not send them to Discovery, Components, Fixtures or the sign-in recipe"),
        "an assistant must not send a Basic person to a hidden control"
    );
    assert!(g.contains("autorun_mode") && g.contains("`get_current_pbi` also says"), "the guide names where an assistant reads the mode");
}

/// The two API checks have limits an assistant cannot guess: what each one
/// can look at, what it assumes when a field is left out, and where its
/// facts may come from. The guide must say all of it, and must send the
/// assistant to the proven API templates as REFERENCE only.
#[test]
fn the_guide_teaches_the_api_checks_and_their_limits() {
    let g = autorun_guide();
    assert!(g.contains("## Checking the API"), "the guide has no API section");
    let section = g.split_once("## Checking the API").unwrap().1;
    let section = section.split("\n## ").next().unwrap();
    for term in [
        "expect_response",
        "api_request",
        "GET only",
        "since the step began",
        "url_contains",
        "/PerformanceCycle/Save",
        "never a full address",
        "status",
        "200",
        "only the fields you list",
        "list_api_templates",
        "reference only",
        "never run a template from a script",
        "expected result",
    ] {
        assert!(section.contains(term), "the API section never says {term:?}");
    }
    // A host never matches and is refused: the assistant has to know why.
    assert!(section.contains("host"), "the API section never mentions the host");
    assert!(!section.contains('\u{2014}'), "no em dashes in text an assistant reads");
    // Imported templates are labelled Unproven: only the proven ones are proof.
    assert!(section.contains("the ones marked proven"), "the guide must send the assistant to the PROVEN templates");
    assert!(!section.contains("were proven against this site"), "not every saved template is proven");
    let flat = section.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    // A sign-in page or app shell answered 200 with no redirect passes a
    // status-only check: the guide has to say so and advise `json`.
    assert!(flat.contains("no redirect"), "the guide never says a 200 sign-in page without a redirect passes");
    assert!(flat.contains("give `json` whenever the answer must be data"), "the guide never advises json for data");
    // Every check is armed as the step starts, takes the next request in order, and says which.
    assert!(
        flat.contains("every `expect_response` of a step is armed when the step starts, so a request an earlier action of the step made is caught."),
        "the guide never says the checks are armed at the step's start"
    );
    assert!(
        flat.contains("that no earlier `expect_response` of the step took, passing over one the page cancelled when a later one matches, and its answer says which: `the step's matching request 2 of 3, sent after action 3 (press_key) began`."),
        "the guide never says each check takes the next request in order"
    );
    assert!(!flat.contains("the most recent one that finished is checked"), "the old rule is still taught");
    // A tried expect_response is a step of its own.
    assert!(flat.contains("sees only the requests the page makes while it waits"), "the guide never explains a tried check");
    // Every example line in the section is a real action, so a copied one
    // runs, and is indented like the guide's other examples.
    let mut seen = 0;
    for line in section.lines().filter(|l| l.trim_start().starts_with("{ \"kind\"")) {
        assert!(line.starts_with("    { \"kind\""), "an example line is not indented: {line}");
        let action: Action = serde_json::from_str(line.trim()).unwrap_or_else(|e| panic!("{line}: {e}"));
        action.validate().unwrap_or_else(|e| panic!("{line} is refused: {e}"));
        seen += 1;
    }
    assert!(seen >= 2, "the API section should show both kinds as examples");
}

/// A request's timing checks: what they time from, what they measure, how a
/// value is held, where they go, and how a repair gives one up.
#[test]
fn the_guide_teaches_the_timing_checks() {
    let g = autorun_guide();
    let section = g.split_once("## Checking the API").unwrap().1;
    let section = section.split("\n## ").next().unwrap();
    for term in [
        "not_before_ms",
        "started_within_ms",
        "same_document",
        "never when it was answered",
        "a near miss",
        "needs a because",
        "try_autorun_action",
        "Export to Playwright",
    ] {
        assert!(section.contains(term), "the API section never says {term:?}");
    }
    // Each phrase sits on one line, so a re-wrap cannot split it.
    for term in ["never when it was answered", "a near miss", "needs a because"] {
        assert!(section.lines().any(|l| l.contains(term)), "{term:?} is split across lines");
    }
    assert!(g.contains("A timing it states"), "the guide never ties a stated timing to the check");
    assert!(
        g.contains("removes `not_before_ms`, `started_within_ms` or `same_document`"),
        "the guide never says a repair names a dropped timing in gives_up"
    );
    assert!(!section.contains('\u{2014}') && !section.contains('\u{2013}'), "no em or en dashes in the timing text");
}

/// The assistant can read code, so the guide has to say what code is and
/// is not allowed to decide. Reading an implementation to learn WHERE a
/// button is is fine; reading it to learn what SHOULD happen turns the
/// script into a mirror of the bug it was meant to catch.
#[test]
fn the_guide_says_where_assertions_may_come_from() {
    let g = autorun_guide().to_lowercase();
    assert!(g.contains("selector"), "no selector guidance");
    assert!(g.contains("text="), "the text= selector form is undocumented");
    assert!(
        g.contains("expected result"),
        "the guide must point assertions at the case's expected result"
    );
    assert!(
        g.contains("implementation") || g.contains("source"),
        "the guide must warn about deriving assertions from the code"
    );
}

/// The sources section lists the database as a way to verify an effect
/// the UI does not show. It now has tools of its own, so the bullet names
/// them - an assistant told a source exists and not how to reach it
/// either guesses at a server it does not have or skips the check.
#[test]
fn the_database_bullet_names_the_tools_that_reach_it() {
    let g = autorun_guide();
    let bullet = g
        .split("**The database")
        .nth(1)
        .and_then(|rest| rest.split("\n- ").next())
        .expect("the guide still lists the database as a source");
    assert!(bullet.contains("`db_lookup`"), "{bullet}");
    assert!(bullet.contains("`db_query`"), "{bullet}");
    // And it stays out of the script itself: a script that reads the
    // database is a script the runner cannot execute.
    assert!(bullet.contains("Out of scope for the script"), "{bullet}");
}

/// Extracts the first balanced `open`/`close` run starting at `from`,
/// tracking depth rather than jumping to the string's last matching
/// character - the guide carries more than one JSON example, and `find`
/// paired with `rfind` would swallow everything between the first and the
/// last regardless of what sits in between.
fn first_balanced(text: &str, from: usize, open: char, close: char) -> &str {
    let rel_start = text[from..].find(open).expect("no opening bracket found");
    let start = from + rel_start;
    let mut depth = 0i32;
    for (i, c) in text[start..].char_indices() {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return &text[start..start + i + c.len_utf8()];
            }
        }
    }
    panic!("bracket never closes");
}

/// A worked example is what an assistant copies, so it has to be valid -
/// parseable as the very steps the runner executes.
#[test]
fn the_guides_worked_example_parses_as_real_steps() {
    let g = autorun_guide();
    let example = first_balanced(&g, g.find("## A worked example").unwrap(), '[', ']');
    let steps: Vec<v2_lib::autorun::StepScript> =
        serde_json::from_str(example).expect("the example is not a valid script");
    assert!(!steps.is_empty(), "the example has no steps");
    assert!(
        steps.iter().any(|s| !s.actions.is_empty()),
        "the example has no actions"
    );
}

/// The saving section's payload is the one shape an assistant actually
/// has to send `save_autorun_script` - a list of scripts, each carrying
/// `case_id` and `title` alongside its steps, not the bare steps array
/// from the worked example above. If this drifts from what the command
/// deserialises, the guide would be teaching the wrong shape.
#[test]
fn the_saving_example_parses_as_a_real_save_payload() {
    #[derive(serde::Deserialize)]
    struct Payload {
        scripts: Vec<v2_lib::autorun::CaseScript>,
    }
    let g = autorun_guide();
    // From the line that introduces it: the rules above it name
    // placeholders in braces.
    let saving = g.find("## Saving it").unwrap();
    let example = first_balanced(&g, saving + g[saving..].find("For the case above").unwrap(), '{', '}');
    let payload: Payload =
        serde_json::from_str(example).expect("the save example is not a valid payload");
    assert_eq!(payload.scripts.len(), 1, "expected one script in the example");
    assert!(!payload.scripts[0].title.is_empty(), "the example script has no title");
    assert!(!payload.scripts[0].steps.is_empty(), "the example script has no steps");
}

/// The tool takes `{ case_id, title, steps }` per entry, but a reader
/// could easily come away thinking it takes the bare steps array (that is
/// literally what the worked example above shows). The guide has to name
/// the actual field names somewhere, or an assistant following it
/// literally sends the wrong shape.
#[test]
fn the_guide_names_the_save_payloads_fields() {
    let g = autorun_guide();
    for term in ["case_id", "title", "scripts"] {
        assert!(g.contains(term), "the guide never mentions `{term}`");
    }
    assert!(
        g.to_lowercase().contains("timeout_ms"),
        "the guide never calls out timeout_ms as required"
    );
}

/// A script never carries a login - the guide has to say so outright, not
/// just imply it by omission.
#[test]
fn the_guide_keeps_logins_out_of_scripts() {
    let g = autorun_guide();
    for term in ["\"account\"", "sign_in", "sign-in recipe"] {
        assert!(g.contains(term), "the guide never mentions {term}");
    }
    assert!(g.contains("Never put a username or a password in a script"), "the rule must be stated outright");
    assert!(!g.contains("REPLACE_ME"), "the old example typed a login into a script");
}

/// The floor, the declared-edit gate and the page-seeing tools all have to
/// be taught by name and by their real wording - an assistant that never
/// reads the exact sentences cannot recognise a `STOP` line for what it
/// is, or word an `edits` declaration the gate will actually accept.
#[test]
fn the_guide_teaches_the_floor_the_gate_and_the_page_tools() {
    let g = autorun_guide();
    for term in [
        "get_autorun_page",
        "probe_autorun_locator",
        "try_autorun_action",
        "replay_autorun_to_step",
        "get_autorun_failures",
        "record_quirk",
        "retire: id",
        "Patterns across cases",
        "unchecked",
        "edits",
        "STOP",
    ] {
        assert!(g.contains(term), "the guide never mentions `{term}`");
    }

    // The declared-edit example - the one shape that carries both a
    // script and its "edits" alongside it - has to parse as exactly what
    // save_autorun_script reads for a repair, not just as some JSON.
    #[derive(serde::Deserialize)]
    struct SaveWithEdits {
        scripts: Vec<v2_lib::autorun::CaseScript>,
        edits: Vec<v2_lib::autorun::edits::Edit>,
    }
    let example =
        first_balanced(&g, g.find("## Repairing a script that failed").unwrap(), '{', '}');
    let payload: SaveWithEdits =
        serde_json::from_str(example).expect("the declared-edit example is not a valid payload");
    assert_eq!(payload.scripts.len(), 1, "expected one script in the declared-edit example");
    assert_eq!(payload.edits.len(), 1, "expected one edit in the declared-edit example");
    assert!(!payload.edits[0].why.is_empty(), "the example edit has no reason");
    // The documented shape is the top-level list, said in words too: an
    // `edits` put inside each script is what used to go missing.
    let flat = g.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains("`edits` is a TOP-LEVEL list beside `scripts`, as above - never inside a script - with one entry per case you are changing"),
        "the guide never says where `edits` goes"
    );
}

/// #28: the repair section shows a precondition edit as the save reads it,
/// says a removal's reason names what now creates that state, and lists
/// the refusals in the gate's own words.
#[test]
fn the_guide_teaches_a_precondition_edit() {
    use v2_lib::autorun::edits::{
        Edit, ONE_PRECONDITION_EDIT, PRECONDITIONS_KEPT, PRECONDITIONS_UNDECLARED, PRECONDITION_NEEDS_REASON,
        PRECONDITION_REASON_LONG,
    };
    let g = autorun_guide();
    let repair = &g[g.find("## Repairing a script that failed").unwrap()..];
    let start = repair.find("### Changing a precondition").expect("the subsection is missing");
    let section = &repair[start..repair[start + 4..].find("\n#").map_or(repair.len(), |e| start + 4 + e)];
    #[derive(serde::Deserialize)]
    struct Body {
        scripts: Vec<serde_json::Value>,
        edits: Vec<Edit>,
    }
    let example: Body = serde_json::from_str(first_balanced(section, 0, '{', '}')).expect("not a save body");
    assert_eq!(example.scripts[0]["patch_steps"], serde_json::json!([]));
    let edit = example.edits[0].precondition.as_ref().expect("the example declares no precondition edit");
    assert!(!edit.reason.is_empty());
    let flat = section.split_whitespace().collect::<Vec<_>>().join(" ");
    for said in [
        "ONE of the script's preconditions per save",
        "which steps now create that state, or why the case no longer needs it",
        "counts as a repair",
        "can put it back",
        "case 135057: precondition removed: Publish for 274 (Performance cycle wizard) - step 4 now publishes the cycle itself",
    ] {
        assert!(flat.contains(said), "the section never says {said:?}");
    }
    for refusal in [
        PRECONDITION_NEEDS_REASON,
        PRECONDITION_REASON_LONG,
        ONE_PRECONDITION_EDIT,
        PRECONDITIONS_UNDECLARED,
        PRECONDITIONS_KEPT,
    ] {
        let opening = refusal.split(" - ").next().unwrap().split(':').next().unwrap();
        assert!(flat.contains(opening), "the section never lists {opening:?}");
    }
    assert!(!section.contains('\u{2014}'), "no em dashes in text an assistant reads");
}

/// `check_edits` can refuse a save for six distinct reasons; the guide's
/// "Repairing a script that failed" section used to list only three of
/// them. Every sentence here is taken verbatim from `edits.rs` / the gate
/// itself, so a later wording change there without a matching guide
/// update would fail this test.
#[test]
fn the_guide_lists_every_refusal_the_edit_gate_can_give() {
    let g = autorun_guide();
    for term in [
        "an edit needs a reason",
        "but was not declared - add \"account\": true",
        "the account was declared but not changed",
        "there is no saved account",
        "step N appears more than once in the script",
        "the steps are in a different order - a repair does not reorder a script",
    ] {
        assert!(g.contains(term), "the guide never mentions `{term}`");
    }
}

/// A repair may change what a declared step does (the locator, the waiting,
/// the navigation, how a check is made) but keeps the script's checks unless
/// its edit names each one given up, and never moves a value away from the
/// case. No cap on repairs, and the guide no longer says a check may be
/// dropped freely.
#[test]
fn the_guide_limits_what_a_repair_may_drop_and_names_no_repair_cap() {
    let g = autorun_guide();
    let flat = g.split_whitespace().collect::<Vec<_>>().join(" ");
    for said in [
        "A repair may change the steps it declares: the locator, the waiting, the navigation, or how a check is made.",
        "Every step it does not declare stays exactly as it was",
        "A script may be repaired as often as it needs;",
    ] {
        assert!(flat.contains(said), "the guide never says {said:?}");
    }
    for gone in [
        "removing one or turning it into an action that checks nothing",
        "removing a check included",
        "repair cap",
        "never removed or weakened",
        "repaired 3 times",
        "a script's 3 repairs",
        "a component's 3 changes",
        "accepted changes",
        "never weaker",
    ] {
        assert!(!flat.contains(gone), "the guide still says {gone:?}");
    }
    let quick = v2_lib::autorun::guide::quick_rules();
    assert!(quick.contains("you reach a cap"), "the quick rules lost their stop-at-a-cap rule");
    assert!(!quick.contains("repair cap") && !quick.contains("3 changes"), "{quick}");
}

/// Every `STOP:` line `failures::stop_reason` can give is listed in the
/// guide in its own words, and no count is given for them: a count went
/// stale once already when the module-path line was added.
#[test]
fn the_guide_lists_every_stop_line_and_gives_no_count() {
    let g = autorun_guide();
    for line in [
        "the sign-in failed - fix the account or the recipe in the app, not the script",
        "the browser stopped answering - rerun before changing anything",
        "the run could not reach this case's area - repair the area's path with save_autorun_area and its repair argument (the guide's areas section), not the script",
        "the run could not take this case to its module screen - fix the module path or the case's Module in the app, not the script",
        "the person marked this case Blocked - a missing precondition is not a script defect",
        v2_lib::autorun::failures::SAME_FAILURE_STOP,
    ] {
        assert!(g.contains(&format!("`STOP: {line}`")), "the guide never lists `STOP: {line}`");
    }
    let flat = g.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    for count in ["three of its lines", "none of those three", "three `stop:`", "the three stop"] {
        assert!(!flat.contains(count), "the guide still counts its STOP lines: `{count}`");
    }
}

/// What to do when the application, not the script, is wrong. The mark is
/// the outcome for a failure the script cannot fix, so the guide has to say
/// when to use it and what it is not.
#[test]
fn the_guide_teaches_marking_a_suspected_application_defect() {
    let g = autorun_guide();
    let repair = &g[g.find("## Repairing a script that failed").unwrap()..];
    let start = repair.find("### When the application is wrong").expect("the subsection is missing");
    let section = repair[start..].split("\n## ").next().unwrap();
    let flat = section.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    assert!(section.contains("mark_autorun_suspected_defect"), "{flat}");
    assert!(flat.contains("the script is not changed"), "{flat}");
    assert!(flat.contains("not a repair"), "{flat}");
    assert!(flat.contains("clears"), "{flat}");
    assert!(flat.contains("unattended runs label a failure at that step"), "{flat}");
    assert!(flat.contains("refused unless that step failed in the case's newest run"), "{flat}");
    assert!(flat.contains("refused when the failure is one of the `stop:` lines"), "{flat}");
    assert!(!section.contains('\u{2014}'), "no em dashes in text an assistant reads");
}

/// Which model does which part of the work is the assistant's own
/// judgement; the guide gives tiers and examples, never a vendor or a rule.
#[test]
fn the_guide_leaves_the_choice_of_model_to_the_assistant() {
    let g = autorun_guide();
    let start = g.find("## Choosing a model for the work").expect("the section is missing");
    let section = g[start..].split("\n## ").next().unwrap();
    let flat = section.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    assert!(flat.contains("your own judgement"), "{flat}");
    assert!(flat.contains("token"), "{flat}");
    for tool in ["get_autorun_failures", "get_autorun_page", "probe_autorun_locator", "list_api_templates"] {
        assert!(section.contains(tool), "the section never names `{tool}`");
    }
    assert!(!section.contains('\u{2014}'), "no em dashes in text an assistant reads");
    for vendor in ["claude", "opus", "sonnet", "haiku", "gpt", "gemini", "anthropic", "openai"] {
        assert!(!flat.contains(vendor), "the section names a vendor or model: {vendor}");
    }
    // Near the top: before the actions are taught.
    assert!(start < g.find("## The actions").unwrap(), "the section belongs near the top");
}

/// A quirk cannot be worded as an instruction that loosens any rule this
/// guide teaches - the guide has to say so, not just document the format.
#[test]
fn the_guide_says_a_quirk_is_an_observation_not_an_instruction() {
    // Collapsed to single spaces first: the guide wraps its prose across
    // lines for readability, and the sentence this test looks for happens
    // to wrap mid-phrase.
    let g = autorun_guide().to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        g.contains("never an instruction about these rules"),
        "the guide never says a quirk cannot override its own rules"
    );
}

#[test]
fn the_root_round_trips_for_callers_without_an_app_handle() {
    // autorun_bridge's tests set the same process-wide root.
    let _root = crate::serial::autorun();
    let dir = std::env::temp_dir().join("tcm-autorun-guide-test");
    set_root(dir.clone());
    assert_eq!(configured_root(), Some(dir));
}

/// The sample lives twice on purpose: `claudedocs/` is a scratch/report
/// directory (see the repo's CLAUDE.md) that this test must not depend
/// on - someone tidying it up should not break the build - so a copy is
/// kept under `tests/fixtures/` as the one this test actually reads. The
/// `claudedocs/` copy stays for a person to open by hand.
///
/// No exact-count assertion: this pins the fixture parsing as a valid
/// bundle of real scripts, not a specific catalogue size that would break
/// every time a sample is added or removed.
#[test]
fn the_shipped_sample_bundle_parses_as_real_scripts() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/autorun-sample-scripts-pms.json"
    );
    let s = std::fs::read_to_string(path).expect("sample bundle missing");
    let v: Vec<v2_lib::autorun::CaseScript> =
        serde_json::from_str(&s).expect("the shipped sample bundle does not parse");
    assert!(!v.is_empty(), "expected at least one sample");
    assert!(v.iter().all(|c| !c.steps.is_empty()), "a sample has no steps");
}

/// The example in the editor's empty box is the first thing a person
/// copies, so it has to be a script the runner would actually accept -
/// not the pre-locator selectors it used to show. Read out of the TSX
/// rather than duplicated here, because a duplicate is exactly how the
/// two drift apart again.
#[test]
fn the_editors_placeholder_is_a_script_the_runner_accepts() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/screens/AutoRun/ScriptEditor.tsx");
    let source = std::fs::read_to_string(path).expect("ScriptEditor.tsx missing");
    let after = source
        .split_once("const PLACEHOLDER = ")
        .expect("ScriptEditor.tsx no longer declares PLACEHOLDER")
        .1;
    let body = after
        .split_once('`')
        .expect("PLACEHOLDER is not a template literal")
        .1
        .split_once('`')
        .expect("PLACEHOLDER's template literal is never closed")
        .0;
    let steps: Vec<v2_lib::autorun::StepScript> =
        serde_json::from_str(body).expect("the editor's example is not a valid script");
    assert!(!steps.is_empty(), "the example has no steps");
    // Being accepted is not enough: the pre-locator selectors it used to
    // show would still be accepted. It has to TEACH the current format.
    assert!(body.contains("\"role\""), "the example never points at an element by role and name");
    assert!(body.contains("\"expect_"), "the example never shows an expectation");
    for step in &steps {
        assert!(!step.actions.is_empty(), "step {} has no actions", step.step_number);
        for action in &step.actions {
            action
                .validate()
                .unwrap_or_else(|why| panic!("the editor's example would be refused: {why}"));
        }
    }
}

/// Same drift guard, for the sign-in recipe editor's placeholder: the
/// example a person copies into the recipe box has to be a recipe
/// `SignInRecipe::validate` actually accepts, not just valid JSON.
#[test]
fn the_recipe_editors_placeholder_is_a_recipe_the_app_accepts() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/screens/AutoRun/RecipeEditor.tsx");
    let source = std::fs::read_to_string(path).expect("RecipeEditor.tsx missing");
    let after = source
        .split_once("const PLACEHOLDER = ")
        .expect("RecipeEditor.tsx no longer declares PLACEHOLDER")
        .1;
    let body = after
        .split_once('`')
        .expect("PLACEHOLDER is not a template literal")
        .1
        .split_once('`')
        .expect("PLACEHOLDER's template literal is never closed")
        .0;
    let recipe: SignInRecipe =
        serde_json::from_str(body).expect("the recipe editor's example is not a valid recipe");
    recipe
        .validate()
        .unwrap_or_else(|why| panic!("the recipe editor's example would be refused: {why}"));
}

/// The built-in recipe restricts navigation too: the guide must not tell an
/// assistant that a project without its own recipe can go anywhere.
#[test]
fn the_guide_says_navigate_is_held_to_the_site_address_with_either_recipe() {
    let flat = autorun_guide().split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains(
            "`navigate` is held to the site address and its allowed sites, whether the sign-in is the \
             project's own recipe or the built-in one. Only with no site address and no saved recipe is it \
             unrestricted."
        ),
        "{flat}"
    );
    assert!(!flat.contains("A project with no recipe saved yet has no such restriction"), "{flat}");
}

/// `when_visible` dismisses what may or may not show up. The guide's own
/// examples - the cookie banner and "Another active session" - are what an
/// assistant copies, so each must validate as a script action.
#[test]
fn the_guide_teaches_when_visible_with_its_two_examples() {
    let g = autorun_guide();
    assert!(g.contains("## Dismissing what may not show up"), "the guide has no when_visible section");
    let section = g.split_once("## Dismissing what may not show up").unwrap().1;
    let section = section.split("
## ").next().unwrap();
    for term in ["not shown, skipped", "2000", "10000", "Another active session", "cookie", "expected-result floor"] {
        assert!(section.contains(term), "the when_visible section never mentions {term}");
    }
    let mut from = 0;
    let mut seen = 0;
    while let Some(at) = section[from..].find("{ \"kind\": \"when_visible\"") {
        let example = first_balanced(section, from + at, '{', '}');
        let a: Action = serde_json::from_str(example).unwrap_or_else(|e| panic!("{e}: {example}"));
        a.validate().unwrap_or_else(|e| panic!("the guide's example is refused: {e}: {example}"));
        seen += 1;
        from += at + example.len();
    }
    assert!(seen >= 2, "the section has {seen} when_visible examples, wants the cookie banner and the session prompt");
}

/// Backlog 72: `when_hidden` runs its `then` when something is NOT on the
/// page, and one guard may sit inside another. The guide teaches both with
/// the two cases that needed them, and every example it gives validates.
#[test]
fn the_guide_teaches_when_hidden_and_one_level_of_nesting() {
    let g = autorun_guide();
    let section = g.split_once("## Dismissing what may not show up").unwrap().1;
    let section = section.split("
## ").next().unwrap();
    let flat: String = section.split_whitespace().collect::<Vec<_>>().join(" ");
    for term in [
        "when_hidden",
        "on the page, skipped",
        "matches nothing on the page",
        "still counts as there",
        "never acts on a first empty look",
        "apply it from the template",
        "Financial",
        "baseline",
        "one level",
        "inside a guard",
    ] {
        assert!(flat.contains(term), "the pop-ups section never says {term:?}");
    }
    assert!(!flat.contains("no `when_visible` inside it"), "the old nesting ban is still taught: {flat}");
    let mut from = 0;
    let mut hidden = 0;
    let mut nested = 0;
    while let Some(at) = section[from..].find("{ \"kind\": \"when_hidden\"") {
        let example = first_balanced(section, from + at, '{', '}');
        let a: Action = serde_json::from_str(example).unwrap_or_else(|e| panic!("{e}: {example}"));
        a.validate().unwrap_or_else(|e| panic!("the guide's example is refused: {e}: {example}"));
        hidden += 1;
        nested += usize::from(a.each().iter().skip(1).any(|x| x.is_guard()));
        from += at + example.len();
    }
    assert!(hidden >= 2, "the section has {hidden} when_hidden examples, wants the template and the baseline group");
    assert!(nested >= 1, "no example shows a guard inside a guard");
}

/// The runner closes the recipe's listed pop-ups itself, so the guide must
/// not teach a guard for them - and must say an old one is skipped once
/// the runner has closed the pop-up (tool errors #31, #71: it used to say
/// "harmless" while the guard's click failed on the closed banner).
#[test]
fn the_guide_says_listed_popups_need_no_guard() {
    let g = autorun_guide();
    let section = g.split_once("## Dismissing what may not show up").unwrap().1;
    let section = section.split("\n## ").next().unwrap();
    assert!(!section.contains("harmless"), "an old guard is skipped, not harmless");
    for term in ["close_when_shown", "without waiting", "NO guard", "the guard is skipped", "outside the visible part", "cookie banner first","never Accept All"] {
        assert!(section.contains(term), "the when_visible section never says {term:?}");
    }
}

/// The runner waits out the recipe's listed loading indicators, so the
/// guide must tell an assistant not to lengthen first-step waits for them.
#[test]
fn the_guide_says_listed_loaders_need_no_long_waits() {
    let g = autorun_guide();
    for term in ["wait_while_shown", "#ehrmLoader", "NO long", "first-step waits", "the page was still loading", "max_ms"] {
        assert!(g.contains(term), "the guide never says {term:?}");
    }
}

/// Spec 9: "anywhere on the page" now includes same-origin frames, and the
/// guide says which frames are not read.
#[test]
fn the_guide_says_which_frames_check_text_reads() {
    let g = autorun_guide();
    let line = g.lines().find(|l| l.contains("\"kind\": \"check_text\"")).expect("no check_text line");
    assert!(line.contains("same-origin frames included"), "{line}");
    assert!(line.contains("a frame holding a page from another site is not searched"), "{line}");
}

/// Spec 4: the guide documents `expect_download`, its keys and its two
/// examples (137540's template columns, 137537's error log), says where
/// the export is clicked, and says cells are compared as stored values.
#[test]
fn the_guide_teaches_expect_download_with_its_two_examples() {
    let g = autorun_guide();
    let line = g.lines().find(|l| l.starts_with("- `{ \"kind\": \"expect_download\"")).expect("no expect_download line");
    let action: Action = serde_json::from_str(&line[3..line.find("}` -").unwrap() + 1]).unwrap();
    action.validate().unwrap_or_else(|e| panic!("the list's example is refused: {e}"));

    assert!(g.contains("## Checking a downloaded file"), "the guide has no downloads section");
    let section = g.split_once("## Checking a downloaded file").unwrap().1;
    let section = section.split("\n## ").next().unwrap();
    for term in [
        "137540",
        "137537",
        "within_ms",
        "15000",
        "120000",
        "started during this step",
        "\"exact\"",
        "\"contains\"",
        "sheet",
        "cells",
        "contains_text",
        ".xlsx, .xls or .csv",
        ".csv or .txt",
        "in the step before",
        "in the same step",
        "serial number",
        "Watched runs list no downloads, because their download folder is emptied",
        "when the browser closes",
        "at most 30 seconds",
        "50%",
        "`pdf` is only for a name ending in .pdf",
        "-1 is the last page",
        "the PDF's text could not be read",
    ] {
        assert!(section.contains(term), "the downloads section never says {term:?}");
    }
    assert!(!section.contains('\u{2014}'), "no em dashes in text an assistant reads");
    // Each example checks one download once: two checks in a row would read
    // as one file checked twice, when the error log's are alternatives.
    let lines: Vec<&str> = section.lines().collect();
    for pair in lines.windows(2) {
        assert!(
            !(pair[0].contains("\"expect_download\"") && pair[1].contains("\"expect_download\"")),
            "two expect_download examples run together: {pair:?}"
        );
    }
    assert!(section.contains("Use one of these two"), "the error log's checks must read as alternatives");
    let mut seen = 0;
    for line in section.lines().filter(|l| l.trim_start().starts_with("{ \"kind\"")) {
        assert!(line.starts_with("    { \"kind\""), "an example line is not indented: {line}");
        let action: Action = serde_json::from_str(line.trim().trim_end_matches(',')).unwrap_or_else(|e| panic!("{line}: {e}"));
        action.validate().unwrap_or_else(|e| panic!("{line} is refused: {e}"));
        seen += 1;
    }
    assert!(seen >= 3, "the section should show the click and both examples, saw {seen}");
}

/// The dialogs section says a dialog between steps never fails a step,
/// and that a watched run reads the saved script's settings.
#[test]
fn the_guide_says_when_a_dialog_never_fails_and_which_settings_a_watched_run_reads() {
    let g = autorun_guide();
    let section = g.split_once("## Browser dialogs").expect("no dialogs section").1;
    let section = section.split("\n## ").next().unwrap();
    let flat = section.split_whitespace().collect::<Vec<_>>().join(" ");
    for term in [
        "A dialog that opens between steps, before the next step has started, is accepted and noted but never fails a step",
        "A watched run reads `fail_on_unexpected_dialog` and `page_errors` from the saved script",
        "an edit to them that has not been saved yet does not apply",
    ] {
        assert!(flat.contains(term), "the dialogs section never says {term:?}");
    }
    assert!(!section.contains('\u{2014}'), "no em dashes in text an assistant reads");
}

/// Healing starts from the failing step: the repair section says to replay
/// there first, that the assistant may replay without asking (a
/// must-not-save script too, its saves stopped), never to replay past the
/// failing step, and how to keep waiting on a replay still running.
#[test]
fn the_guide_teaches_replaying_to_the_failing_step() {
    let g = autorun_guide();
    let repair = &g[g.find("## Repairing a script that failed").unwrap()..];
    let section = repair.split("\n## ").next().unwrap();
    let flat = section.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat.contains("`replay_autorun_to_step`"), "{flat}");
    assert!(flat.contains("Replay to the failing step before trying fixes."), "{flat}");
    assert!(
        flat.contains(
            "You may replay without asking the person. A script marked must not save replays at once too, its saves stopped throughout."
        ),
        "{flat}"
    );
    assert!(!flat.contains("Allow"), "the guide still names the removed Allow prompt: {flat}");
    assert!(flat.contains("still running, now at step N of M"), "{flat}");
    assert!(flat.contains("again with the same case and step to keep waiting"), "{flat}");
    assert!(flat.contains("The replay leaves the Auto Test browser open on that step"), "{flat}");
    assert!(flat.contains("carries on from where your last replay of it stood"), "{flat}");
    assert!(flat.contains("\"Carried on from step K\" or \"Started from the beginning\""), "{flat}");
    assert!(flat.contains("(the same first K steps)"), "{flat}");
    assert!(flat.contains("Do not release the browser between replays"), "{flat}");
    assert!(flat.contains("`start_autorun_discovery` takes it over (its other tabs closed, then home)"), "{flat}");
    assert!(!flat.contains("takes it over as it is"), "{flat}");
    // A takeover keeps the account's lease: template runs as it stay
    // refused until release, not until a discovery starts.
    assert!(
        flat.contains("template runs as the case's account stay refused until a release (`reset_autorun_browser` with `release: true`) frees it"),
        "{flat}"
    );
    assert!(flat.contains("\"Signed in already: went to <area>.\""), "{flat}");
    assert!(!flat.contains("starting a discovery closes it"), "{flat}");
    assert!(flat.contains("Never replay past the failing step to \"see what happens\"."), "{flat}");
    assert!(flat.contains("No browser needs to be open"), "{flat}");
    assert!(!section.contains('\u{2014}'), "no em dashes in text an assistant reads");
}

/// Marks: the guide says when to mark a case (only for shared state
/// another case depends on), gives the publish example, says to reuse one
/// name for one change, and lists the save's refusals in its own words.
#[test]
fn the_guide_teaches_marking_shared_state() {
    let g = autorun_guide();
    let at = g.find("## Shared state a case changes").expect("the guide has no marks section");
    let section = g[at..].split("\n## ").next().unwrap();
    let flat = section.split_whitespace().collect::<Vec<_>>().join(" ");
    for term in [
        "`changes`",
        "`needs_unchanged`",
        "Mark a case only when it really leaves shared state that another case depends on.",
        "Re-runnable cases that clean up after themselves carry no marks.",
        "the case that publishes has `\"changes\": [\"cycle published\"]`",
        "each case that edits the draft cycle has `\"needs_unchanged\": [\"cycle published\"]`",
        "Reuse one name for one change across the set",
        "compared trimmed and case-insensitively",
        "The same name in both lists is allowed.",
        "changes: \"<name>\" is longer than 60 characters",
        "changes holds more than 10 names",
        "changes: a name cannot be empty",
        "changes: \"<name>\" is listed twice",
        "A repair may change these lists.",
        "When you save a script that has marks, send its marks back as they are, or the person's marks are lost.",
        "`set_autorun_order`",
        "does not change Run Tests' order.",
        "Without a saved order, Auto Test already works out a suggested order from the marks.",
        "A saved order replaces the suggestion for every later run until the person picks Use suggested order, so set one only when a particular order is wanted.",
    ] {
        assert!(flat.contains(term), "the marks section never says {term:?}\n{flat}");
    }
    assert!(!section.contains('\u{2014}'), "no em dashes in text an assistant reads");
}

/// The guide teaches a script's setup and shared fixtures: the two
/// placeholders and when to choose which. No approval is asked of anyone.
#[test]
fn the_guide_teaches_setups_and_shared_fixtures() {
    let g = autorun_guide();
    let start = g.find("## Drafts a case needs: fixtures and setups").expect("the section is missing");
    let section = g[start..].split("\n## ").next().unwrap();
    let flat = section.split_whitespace().collect::<Vec<_>>().join(" ");
    for needle in [
        "`\"setup\": { \"fixture\": \"<id>\" }`",
        "`{{setup.<output>}}`",
        "`{{fixture.<id>.<output>}}`",
        "Use a setup only when the case needs its own fresh draft",
        "Otherwise use a shared `{{fixture...}}`",
    ] {
        assert!(flat.contains(needle), "{needle} not in: {flat}");
    }
    assert!(!flat.to_lowercase().contains("approv"), "a setup needs no approval: {flat}");
    assert!(!section.contains('\u{2014}') && !section.contains('\u{2013}'), "no em or en dashes");
}

/// A case's missing data is made, not waited for, within the owner's limits (backlog 43).
#[test]
fn the_guide_says_a_cases_data_is_made_not_held_back() {
    let g = autorun_guide();
    let start = g.find("## Drafts a case needs: fixtures and setups").expect("the section is missing");
    let section = g[start..].split("\n## ").next().unwrap();
    let flat = section.split_whitespace().collect::<Vec<_>>().join(" ");
    for needle in [
        "Data a case needs is made, not waited for.",
        "do not hold it back and do not ask",
        "(`run_api_template`, `run_api_fixture`)",
        "by hand in the live app in an explore discovery",
        "Never make data with your own SQL: `db_query` only reads.",
        "its own record (its own participant, record or cycle)",
        "a saver can replay twice",
        "test name prefix and a natural name",
        "Never alter or delete data the run did not create.",
        "only a cycle the run made may be published",
        "Save what you made as a fixture (`save_api_fixture`)",
        "list it in your report",
        "Hold a case back only when its data cannot be made (no template and no way in the app), and say why.",
    ] {
        assert!(flat.contains(needle), "{needle} not in: {flat}");
    }
    assert!(!section.contains('\u{2014}') && !section.contains('\u{2013}'), "no em or en dashes");
}

/// The guide teaches the five tab actions and the spec's three scenarios,
/// one example each, and every example is a script the runner accepts.
#[test]
fn the_guide_teaches_tabs_with_one_example_per_scenario() {
    let g = autorun_guide().replace("\r\n", "\n");
    let start = g.find("## Tabs").expect("no Tabs section");
    let end = g[start + 1..].find("\n## ").map_or(g.len(), |i| start + 1 + i);
    let tabs = &g[start..end];
    for words in [
        "The tab a case starts in is `main`",
        "`main` cannot be closed",
        "there is no tab <name>",
        "no new tab opened within <n> seconds",
        "the new tab's address does not contain \"<text>\"",
        "a tab opened: <path>",
        "every tab but `main` is closed",
        "A replay to step N opens\nthe tabs again",
        "**Follow a new tab.**",
        "**A second tab on the same record.**",
        "**One tab ends the session, the other reacts.**",
        "`expire_session`",
        "follow\n`expect_tab` with `url_contains`, or with an `expect_` check that waits",
        "`expect_tab_closed` on the\ncurrent tab makes `main` the current tab again, as `close_tab` does",
    ] {
        assert!(tabs.contains(words), "the Tabs section does not say {words:?}");
    }
    // Each example line is an action the runner accepts.
    let mut kinds = std::collections::BTreeSet::new();
    for line in tabs.lines().filter(|l| l.trim_start().starts_with("{ \"kind\"")) {
        let json = line.trim().trim_end_matches(',');
        let a: Action = serde_json::from_str(json).unwrap_or_else(|e| panic!("{json}: {e}"));
        assert!(a.validate().is_ok(), "{json}: {:?}", a.validate());
        kinds.insert(a.kind());
    }
    for k in ["expect_tab", "open_tab", "switch_tab", "close_tab", "expect_tab_closed", "expire_session"] {
        assert!(kinds.contains(k), "no example uses {k}: {kinds:?}");
    }
    assert!(!tabs.contains('\u{2013}') && !tabs.contains('\u{2014}'), "a dash crept in");
}

/// The refresh section teaches `return_to_area` with an `area`: the
/// configurator example, and the advice for a script that changes a
/// setting in another area. Every example line is an action the runner
/// accepts.
#[test]
fn the_guide_teaches_going_to_another_area_and_back() {
    let g = autorun_guide().replace("\r\n", "\n");
    let start = g.find("## Refreshing, sessions and the keyboard").expect("no Refreshing section");
    let end = g[start + 1..].find("\n## ").map_or(g.len(), |i| start + 1 + i);
    let section = &g[start..end];
    for words in [
        "**Another area, then back.**",
        "{ \"kind\": \"return_to_area\", \"area\": \"Common Configurator\" },",
        "{ \"kind\": \"check_text\", \"value\": \"MaxGoalGroups\" },",
        "matched the way the\nscript's own `area` is",
        "is refused when it is saved",
        "must put the value back\nin its last step",
        "`\"changes\": [\"configurator setting changed\"]`",
        "should carry the same name in `needs_unchanged`",
        "runs those cases first and pauses for a reset point",
        "cannot\nbe \"must not save\"",
        "the guard would stop the\nconfigurator's own Save",
    ] {
        assert!(section.contains(words), "the Refreshing section does not say {words:?}");
    }
    let mut named = 0;
    for line in section.lines().filter(|l| l.trim_start().starts_with("{ \"kind\"")) {
        let json = line.trim().trim_end_matches(',');
        let a: Action = serde_json::from_str(json).unwrap_or_else(|e| panic!("{json}: {e}"));
        assert!(a.validate().is_ok(), "{json}: {:?}", a.validate());
        named += usize::from(a.area_named().is_some());
    }
    assert_eq!(named, 1, "the section should have the one configurator example");
    assert!(!section.contains('\u{2013}') && !section.contains('\u{2014}'), "a dash crept in");
}

/// Scripts are written from the live app, never from its code: no text an
/// assistant reads - the guide, any tool description, any command - may
/// send it to the source for selectors again.
#[test]
fn the_guide_never_points_at_the_source() {
    use v2_lib::autorun::discovery_map::{explore_section, AreaMap, DiscoveryMap};
    let stub = |_m: &str, _p: &str, _b: &str| -> Result<(u16, String), String> { Ok((200, "{}".into())) };
    let resp = v2_lib::mcp::handle_message(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#, "1.0.0", &crate::common::dev_app(&stub)).unwrap();
    let v: serde_json::Value = serde_json::from_str(&resp).unwrap();
    let mut texts: Vec<(String, String)> = vec![
        ("the guide".into(), autorun_guide()),
        ("the quick guide".into(), v2_lib::autorun::guide::quick_rules()),
    ];
    for t in v["result"]["tools"].as_array().unwrap() {
        texts.push((format!("tool {}", t["name"]), t.to_string()));
    }
    assert!(texts.len() > 40, "every tool description is read");
    for c in v2_lib::ai_tools::COMMANDS {
        texts.push((format!("/tcm:{}", c.stem), c.body.join("\n")));
    }
    let map = DiscoveryMap { areas: vec![AreaMap { area: "Old".into(), explored_at: Some(1), ..AreaMap::default() }] };
    texts.push(("the areas to explore".into(), explore_section(&["Old", "New"], &map, u64::MAX / 2)));
    texts.push(("this project's components".into(), v2_lib::autorun::components::guide_section(&sample_components())));
    for (what, text) in texts {
        let lower = text.to_lowercase();
        for banned in ["read the source", "application's source", "source-derived"] {
            assert!(!lower.contains(banned), "{what} says {banned:?}");
        }
    }
}

/// The guide says what a mapping run is: read-only, saving only its own
/// areas, and feeding `/tcm:discover`.
#[test]
fn the_guide_explains_mapping_the_menus() {
    let g = autorun_guide();
    let section = g
        .split("### Mapping the menus")
        .nth(1)
        .map(|rest| rest.split("\n##").next().unwrap())
        .expect("the guide has no mapping section");
    let flat = section.split_whitespace().collect::<Vec<_>>().join(" ");
    for said in [
        "`/tcm:map-menus`",
        "It is read-only",
        "blocked and counted",
        "saves only its own areas",
        "an area a person made is refused and left as it is",
        "150 screens",
        "Last menu mapping",
        "`/tcm:discover` uses the areas mapping made",
    ] {
        assert!(flat.contains(said), "the mapping section never says {said:?}: {flat}");
    }
    assert!(!section.contains('\u{2014}') && !section.contains('\u{2013}'), "no em or en dashes");
}

/// A run that cannot reach an area: the guide's areas part tells the
/// assistant to repair the area's path with `repair: { reason }`, any
/// area, and that the person can put the old path back - outside the quick
/// rules.
#[test]
fn the_guide_says_how_to_repair_an_area_a_run_cannot_reach() {
    let g = autorun_guide();
    let flat = g.split_whitespace().collect::<Vec<_>>().join(" ");
    for said in [
        "repair its path yourself instead of asking the person",
        "`repair: { \"reason\": \"...\" }`",
        "at most 200 characters",
        "a person's too",
        "the area's path still works: nothing to repair",
        "they can put the old path back",
        "repair the area, not the script",
    ] {
        assert!(flat.contains(said), "the guide never says {said}: {flat}");
    }
}

/// The guide teaches discovery: its four tools, the save check, the three
/// kinds of locator the check lets through unseen, what to do when a save
/// is refused, the script's `area`, and the test name prefix.
#[test]
fn the_guide_names_the_discovery_tools_and_the_three_exceptions() {
    let g = autorun_guide();
    let section = g
        .split("## Discovering the app")
        .nth(1)
        .map(|rest| rest.split("\n## ").next().unwrap())
        .expect("the guide has no discovery section");
    let flat = section.split_whitespace().collect::<Vec<_>>().join(" ");
    for tool in [
        "`start_autorun_discovery`",
        "`discover_autorun_actions` with one `action`",
        "`discover_autorun_actions` with `actions`",
        "`save_autorun_area`",
        "`end_autorun_discovery`",
        "`probe_autorun_locator`",
    ] {
        assert!(flat.contains(tool), "the discovery section never names {tool}: {flat}");
    }
    for said in [
        "never read the application's code to write scripts",
        "A save refuses any locator the app has not seen",
        // The three exceptions.
        "typed in an earlier step",
        "whole word or phrase in the case's own steps or expected results",
        "only the steps it declares",
        "3 characters",
        // navigate and open_tab are held to addresses discovery saw.
        "`navigate`",
        "`open_tab`",
        // The area: credit for an area's locators needs the script to name it.
        "Set the script's `area`",
        // The prefix rule.
        "test name prefix",
        "Delete only records whose name carries that prefix",
        // A refused save.
        "then save again",
        // The batch: its limit, its stopping and its one page.
        "up to 20 actions in order",
        "unless `stop_on_failure` is false",
        "then the page once",
        "if any would be refused, none runs",
    ] {
        assert!(flat.contains(said), "the discovery section never says {said:?}: {flat}");
    }
    assert!(!section.contains('\u{2014}') && !section.contains('\u{2013}'), "no em or en dashes");
    // And the place sources are listed now names the live app.
    let flat_all = g.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat_all.contains("**The live app, through discovery: locators and navigation ONLY.**"), "{flat_all}");
}

/// The live guide lists the areas to explore before a script is written or
/// repaired there: an area with no map, and a stale one with its reason.
#[test]
fn areas_without_a_map_or_stale_are_listed() {
    use v2_lib::autorun::discovery_map::{explore_section, AreaMap, DiscoveryMap, STALE_AFTER_MS};
    let now = 100 * STALE_AFTER_MS;
    let area = |name: &str, explored_at: Option<u64>, failed_since: bool| AreaMap {
        area: name.into(),
        explored_at,
        failed_since,
        ..AreaMap::default()
    };
    let map = DiscoveryMap {
        areas: vec![
            area("Fresh", Some(now - 1000), false),
            area("Old", Some(now - STALE_AFTER_MS - 1), false),
            area("Failed", Some(now - 1000), true),
            area("Seen in a replay", None, false),
            area("", None, false),
        ],
    };
    let s = explore_section(&["Fresh", "Old", "Failed", "Never", "Seen in a replay"], &map, now);
    assert!(s.starts_with("## Areas to explore\n"), "{s}");
    assert!(s.contains("`start_autorun_discovery`"), "{s}");
    let lines: Vec<&str> = s.lines().filter(|l| l.starts_with("- ")).collect();
    assert_eq!(
        lines,
        vec![
            "- Old: explored more than 30 days ago",
            "- Failed: a script failed there since it was explored",
            "- Never: no map yet",
            "- Seen in a replay: no map yet",
        ],
        "{s}"
    );
    assert!(!s.contains("- Fresh"), "{s}");

    // Nothing to explore, no section.
    assert_eq!(explore_section(&["Fresh"], &map, now), "");
    assert_eq!(explore_section(&[], &map, now), "");
    assert!(!s.contains('\u{2014}') && !s.contains('\u{2013}'), "no em or en dashes");
}

/// Writing a script follows the generator pattern: each step is carried
/// out live while it is written, and the script is saved once, after every
/// step has run. A replay comes only after the save, and a fix then is a
/// repair, declared in `edits`.
#[test]
fn the_guide_saves_a_script_only_after_every_step_was_carried_out() {
    let g = autorun_guide();
    let section = g.split("## Discovering the app").nth(1).unwrap().split("\n## ").next().unwrap();
    let flat = section.split_whitespace().collect::<Vec<_>>().join(" ");
    for said in [
        "carry each step's actions out live with `discover_autorun_actions` as you write them",
        "Save with `save_autorun_script` only once every step has been carried out",
        "any fix after the save is a repair, declared in `edits`",
    ] {
        assert!(flat.contains(said), "the discovery section never says {said:?}: {flat}");
    }
}

/// The recorded-areas section and the discovery section say the same rule
/// for a script's `area`, word for word, so the two cannot drift apart: the
/// save check credits a script only with what was seen in the area it
/// names, so it always names one - default area or not.
#[test]
fn the_areas_section_and_the_guide_give_one_rule_for_area() {
    use v2_lib::autorun::nav::{guide_section, NavFile, SET_AREA_RULE};
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let guide = flat(&autorun_guide());
    let nav: NavFile = serde_json::from_value(serde_json::json!({
        "direct_urls": true,
        "modules": [{ "area": "Leave Apply", "module": "Leave", "clicks": [], "arrived": "/hr/leave/apply", "recorded": "2026-10-08T10:00:00Z" }],
    }))
    .expect("a nav file");
    let areas = flat(&guide_section(&nav, false));
    assert!(guide.contains(SET_AREA_RULE), "the guide's discovery section lost the rule: {guide}");
    assert!(areas.contains(SET_AREA_RULE), "the areas section lost the rule: {areas}");
    for text in [&guide, &areas] {
        assert!(!text.contains("whenever the case's screen is not its module's default area"), "{text}");
    }

    // The save tool says the same rule, and nothing an assistant reads -
    // the guide, a tool description or a command - still tells it to leave
    // `area` out for the default area.
    let stub = |_m: &str, _p: &str, _b: &str| -> Result<(u16, String), String> { Ok((200, "{}".into())) };
    let resp = v2_lib::mcp::handle_message(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#, "1.0.0", &crate::common::dev_app(&stub)).unwrap();
    let v: serde_json::Value = serde_json::from_str(&resp).unwrap();
    let tools = v["result"]["tools"].as_array().unwrap();
    let save = tools.iter().find(|t| t["name"] == "save_autorun_script").unwrap();
    assert!(save["description"].as_str().unwrap().contains(SET_AREA_RULE), "{save}");
    let mut texts: Vec<(String, String)> =
        vec![("the guide".into(), guide.clone()), ("the areas section".into(), areas.clone())];
    for t in tools {
        texts.push((format!("tool {}", t["name"]), flat(&t.to_string())));
    }
    for c in v2_lib::ai_tools::COMMANDS {
        texts.push((format!("/tcm:{}", c.stem), flat(&c.body.join("\n"))));
    }
    for (what, text) in texts {
        assert!(!text.contains("leave it out for the area named like"), "{what} still says to leave `area` out");
    }
}

/// Two components as a project might hold them: one with both kinds of
/// input, changed a few times, and one with none.
fn sample_components() -> v2_lib::autorun::components::ComponentFile {
    serde_json::from_value(serde_json::json!({ "components": [
        {
            "name": "Pick a date",
            "description": "Picks a day in a date field's calendar.",
            "inputs": [
                { "name": "field", "kind": "target", "description": "the date field" },
                { "name": "day", "kind": "text", "description": "the day of the month" }
            ],
            "actions": [
                { "kind": "click", "selector": { "input": "field" } },
                { "kind": "click", "selector": { "role": "gridcell", "name": "{{day}}" } }
            ],
            "version": 4,
            "changes": 3
        },
        {
            "name": "Close the toast",
            "description": "Closes the message in the corner, when one shows.",
            "inputs": [],
            "actions": [{ "kind": "click", "selector": { "role": "button", "name": "Close" } }],
            "version": 1
        }
    ] }))
    .expect("a components file")
}

/// The guide teaches components: what one is, its two kinds of input with
/// a "Pick a date" example that is a real component and a real use of it,
/// when to make one, to use one already saved, how a draft is tried live
/// before the save, the save rules, the change rule, and removal.
#[test]
fn the_guide_teaches_components() {
    use v2_lib::autorun::components::{check_component, expand, Component};
    let g = autorun_guide();
    let at = g.find("\n## Components\n").expect("the guide has no Components section");
    let section = g[at + 1..].split("\n## ").next().unwrap();
    let flat = section.split_whitespace().collect::<Vec<_>>().join(" ");
    for said in [
        // The two kinds of input.
        "`text`",
        "`target`",
        "`{{name}}`",
        r#"`{"input": "name"}`"#,
        "Pick a date",
        // When to make one, and to use what is saved.
        "the first time a widget or short flow will be needed more than once",
        "instead of repeating its actions",
        "This project's components",
        // Trying it live as a draft, then saving it unchanged.
        "`discover_autorun_actions`",
        "`draft`",
        "`save_autorun_component`",
        "unchanged",
        // The save rules.
        "never seen",
        "declared",
        "sign in",
        "another component",
        "cannot hold `{{` or `}}`",
        // Changing one.
        "`why`",
        "It may change anything, dropping a check included.",
        "tried live again",
        // Removing one.
        "`save_autorun_component` with `remove: true`",
        "while a saved script uses it",
        // Healing.
        "fixed in the component",
    ] {
        assert!(flat.contains(said), "the Components section never says {said:?}: {flat}");
    }
    for gone in ["never weaker", "accepted changes", "stop and report to the person"] {
        assert!(!flat.contains(gone), "the Components section still says {gone:?}: {flat}");
    }
    assert!(!section.contains('\u{2013}') && !section.contains('\u{2014}'), "a dash crept in");

    // The example is a component the save would take, and a use of it the
    // runner expands.
    let component: Component =
        serde_json::from_str(first_balanced(section, 0, '{', '}')).expect("the example is not a component");
    assert_eq!(component.name, "Pick a date");
    check_component(&component).expect("the example breaks a save rule");
    let use_at = section.find("\"use_component\"").expect("the section never uses the example");
    let start = section[..use_at].rfind('{').unwrap();
    let action: Action =
        serde_json::from_str(first_balanced(section, start, '{', '}')).expect("the use is not an action");
    let Action::UseComponent { component: named, inputs, .. } = &action else { panic!("{action:?}") };
    assert_eq!(named, "Pick a date");
    let ran = expand(&component, inputs).expect("the use does not expand");
    assert_eq!(ran.len(), component.actions.len());

    // The action list's line points here.
    assert!(g.contains(r#"see "Components""#), "the use_component line never points at the section");
}

/// The live guide lists this project's components: each one's name, its
/// inputs as `name: kind`, and its description. A component changed many
/// times is listed like any other. With none saved, nothing is added.
#[test]
fn the_live_guide_lists_this_projects_components() {
    use v2_lib::autorun::components::{guide_section, ComponentFile};
    assert_eq!(guide_section(&ComponentFile::default()), "");
    let section = guide_section(&sample_components());
    assert!(section.starts_with("## This project's components\n"), "{section}");
    let flat = section.split_whitespace().collect::<Vec<_>>().join(" ");
    for said in [
        "- Pick a date (field: target, day: text): Picks a day in a date field's calendar.",
        "- Close the toast (no inputs): Closes the message in the corner, when one shows.",
        "use_component",
    ] {
        assert!(flat.contains(said), "the list never says {said:?}: {section}");
    }
    assert!(!flat.contains("accepted changes"), "{section}");
    assert!(!section.contains('\u{2013}') && !section.contains('\u{2014}'), "a dash crept in");
}

/// Pictures are named by path in every answer; the guide says so, says to
/// open one directly, and says never to search the disk for one.
#[test]
fn the_guide_says_where_pictures_are_and_never_to_search() {
    let g = autorun_guide();
    let flat = g.split_whitespace().collect::<Vec<_>>().join(" ");
    let seeing = &flat[flat.find("## Seeing the page").unwrap()..];
    let seeing = &seeing[..seeing.find("## Discovering the app").unwrap()];
    for phrase in [
        "gives its full path",
        "`shots` folder",
        "open it directly with the file reader",
        "Never search the disk for a picture",
        "Prefer `get_autorun_page` (give it a `limit`) or `probe_autorun_locator`",
    ] {
        assert!(seeing.contains(phrase), "\"Seeing the page\" never says {phrase:?}");
    }
}

/// Spec group 6: before its save examples, the guide says plainly how a
/// save goes right: probe every final locator as written just before it,
/// try a component live before saving it unchanged, a step is unchecked or
/// checked but never both, state is checked with `expect_attribute`, where
/// a fixture or setup placeholder may stand, and what a save refused in a
/// discovery checks on the page by itself.
#[test]
fn the_guide_states_the_save_rules() {
    let g = autorun_guide();
    let flat = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");

    let saving = g.split_once("\n## Saving it\n").expect("no Saving it section").1;
    let saving = saving.split("\n## ").next().unwrap();
    let (rules, example) = saving.split_once("\"scripts\": [").expect("no save example");
    let rules = flat(rules);
    for said in [
        "Probe every final locator with `probe_autorun_locator`, exactly as it is written in the script, immediately before saving",
        "A step is either `unchecked` (no checks at all, and the reason) or checked, never both",
        "`expect_attribute`",
        "Check a ticked box with `expect_checked`",
        "the `checked` attribute does not follow a click",
        "A `{{fixture.*}}` or `{{setup.*}}` placeholder may stand in a name or a text",
        "in a quoted attribute value",
        "next to fixed text in an id or class",
        "Anything else is refused: `{{prefix}}` and `{{now:...}}`, a whole id or class (`#{{setup.x}}`), and any other place in a selector",
        "the value's shape is checked once the run has filled it in",
        "open the fixture's draft by its unique name instead",
        "checks those locators on the discovery's current page once, on its own",
        "`Recorded on the current page:`",
        "nothing is clicked or typed",
    ] {
        assert!(rules.contains(said), "Saving it never says {said:?} before its example: {rules}");
    }
    assert!(!example.is_empty());

    let components = g.split_once("\n## Components\n").expect("no Components section").1;
    let components = components.split("\n## ").next().unwrap();
    let (before, _) = components.split_once("Make it during discovery:").expect("no save steps");
    let before = flat(before);
    for said in [
        "Try a component with `use_component` and `draft` before `save_autorun_component`, then save it unchanged",
        "Probe its final locators exactly as written immediately before saving",
        "checks them on the current page once, on its own",
    ] {
        assert!(before.contains(said), "Components never says {said:?} before its save steps: {before}");
    }

    for section in [saving, components] {
        assert!(!section.contains('\u{2014}') && !section.contains('\u{2013}'), "no em or en dashes");
    }
}

/// Release is for a broken browser, never a step between replays: the
/// quick rules and both sections that mention it say so, with what counts
/// as broken, and none still teaches closing the browser after a replay.
#[test]
fn the_guide_says_release_only_when_broken() {
    use v2_lib::autorun::guide::quick_rules;
    let flat = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let g = autorun_guide();
    let part = |title: &str| {
        let at = g.find(&format!("\n## {title}\n")).unwrap_or_else(|| panic!("no section {title:?}"));
        flat(g[at + 1..].split("\n## ").next().unwrap())
    };
    let quick = flat(&quick_rules());
    assert!(quick.contains("only for a broken browser (frozen, wrong account, session gone), never between replays"), "{quick}");
    let discovering = part("Discovering the app");
    for broken in ["frozen, wrong account, session gone", "\"the browser did not answer\"", "never between replays"] {
        assert!(discovering.contains(broken), "Discovering the app never says {broken:?}: {discovering}");
    }
    assert!(discovering.contains("`end_autorun_discovery` ends your discovery"), "{discovering}");
    assert!(discovering.contains("the browser is closed and its account freed. `keep_browser: true` keeps it open"), "{discovering}");
    assert!(discovering.contains("A browser the person opened is never closed by it"), "{discovering}");
    assert!(discovering.contains("takes over a browser your replay left open"), "{discovering}");
    assert!(!discovering.contains("`end_autorun_discovery` closes the browser"), "{discovering}");
    assert!(!discovering.contains("closes a browser your replay left open and says"), "{discovering}");
    let repairing = part("Repairing a script that failed");
    assert!(repairing.contains("Do not release the browser between replays"), "{repairing}");
    assert!(repairing.contains("frozen, wrong account, session gone"), "{repairing}");
    assert!(!repairing.contains("So explore, probe and save components first, and replay last"), "{repairing}");
    for text in [&quick, &discovering, &repairing] {
        assert!(!text.contains('\u{2014}'), "no em dashes in text an assistant reads");
    }
}

/// `reset_autorun_browser` is taught where the browser is shared: what it
/// does, that it keeps the sign-in, and when to use it instead of release.
#[test]
fn the_guide_names_reset() {
    use v2_lib::autorun::guide::quick_rules;
    let flat = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let g = autorun_guide();
    let quick = flat(&quick_rules());
    assert!(quick.contains("`reset_autorun_browser` gives a clean page, sign-in kept"), "{quick}");
    let full = flat(&g);
    for said in [
        "`reset_autorun_browser` gives a clean page and keeps the sign-in",
        "closes the other tabs",
        "lifts your save guard",
        "the next replay signs in again",
        "when you only want a clean page",
    ] {
        assert!(full.contains(said), "the guide never says {said:?}");
    }
    assert!(full.contains("Your replays, discovery and resets share your browser and its sign-in"), "{full}");
    assert!(full.contains("\"Signed in already: went to <area>.\""), "{full}");
}

/// How long a Must not save guard lasts, said once where the mark is
/// taught: a discovery's until it ends, one action's for that call, a
/// case's for every call on that case - and so every discovery call for a
/// marked case names the case.
#[test]
fn the_guide_says_how_long_must_not_save_lasts() {
    let flat = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let g = autorun_guide();
    let at = g.find("\n## Scripts that must not save\n").expect("no section");
    let section = flat(g[at + 1..].split("\n## ").next().unwrap());
    for said in [
        "A discovery started with `no_save`, or for a case marked `no_save`, keeps its saves stopped until it ends.",
        "`no_save: true` on one discovery action or batch lasts for that call only.",
        "A call that names a marked case (a replay, a try or a discovery call) is guarded for that call, and every call when the discovery is for that case",
        "Name the `case_id` on every discovery call for a `no_save` case",
        "The replay that ends a guarded discovery is guarded too, for that replay only",
    ] {
        assert!(section.contains(said), "the section never says {said:?}: {section}");
    }
    assert!(!section.contains('\u{2014}'));
}

/// Backlog 42: a discovery with a case id keeps the guard on, and the guide
/// has one page listing every action kind with its fields, built from the
/// examples a refused action shows.
#[test]
fn the_guide_says_a_case_id_keeps_the_guard_on_and_lists_every_action_with_its_fields() {
    let flat = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let g = autorun_guide();
    assert!(flat(&g).contains("`start_autorun_discovery` with a `case_id` keeps the save guard on"));
    let at = g.find("\n## Every action at a glance\n").expect("no action list section");
    let section = &g[at + 1..];
    let section = section.split("\n## ").next().unwrap();
    for kind in v2_lib::autorun::action_help::kinds() {
        let example = v2_lib::autorun::action_help::example_for(kind).unwrap();
        assert!(section.contains(example), "the list lacks the example of {kind}");
    }
    for kind in ACTION_KINDS {
        assert!(section.contains(&format!("\"kind\":\"{kind}\"")), "the list lacks {kind}");
    }
    assert!(section.lines().count() < 60, "the list is a page");
}

/// The Quick rules open the guide, short enough to read every time, and
/// with nothing in them an assistant must never read: no dash, no banned
/// phrase, no hidden feature.
#[test]
fn the_guide_opens_with_the_quick_rules() {
    let _steady = steady_quick_rules();
    use v2_lib::autorun::guide::quick_rules;
    let g = autorun_guide();
    let quick = quick_rules();
    assert!(g.starts_with("# Writing an Auto Test action script\n\n## Quick rules\n"), "{}", &g[..200]);
    assert_eq!(g.matches(quick.as_str()).count(), 1, "the quick rules are the guide's own, word for word, once");
    assert!(quick.lines().count() <= 45, "the quick rules run to {} lines", quick.lines().count());
    assert!(!quick.contains('\u{2014}') && !quick.contains('\u{2013}'), "no em or en dashes");
    let lower = quick.to_lowercase();
    for banned in ["read the source", "application's source", "source-derived"] {
        assert!(!lower.contains(banned), "the quick rules say {banned:?}");
    }
    // docs-site/src/guard.test.ts: hidden features are never named. Its
    // whole FORBIDDEN list, and the `\bdemo\b` its page check adds, case
    // ignored as there.
    for hidden in [
        r"konami",
        r"\bunlock",
        r"\bextras\b",
        r"dev panel",
        r"demo data",
        r"\bgames?\b",
        r"api_template",
        r"save_api_flow",
        r"risk-tiered",
        r"Test design rules",
        r"get_api_flow_progress",
        r"in dev(elopment)?\b",
        r"\bdemo\b",
    ] {
        let re = regex::Regex::new(&format!("(?i){hidden}")).unwrap();
        assert!(!re.is_match(&quick), "the quick rules name {hidden:?}");
    }
    assert!(quick.contains("call `get_guide` (topic `autorun`) with a `section`, or `full` true."), "{quick}");
}

/// The network tools and the probe's `show` are taught in one section:
/// every tool by name, that the network tools need the person's own switch,
/// the template-building advice, what is hidden, when nothing is captured,
/// how long test changes last, what is refused, and the capture-phase
/// listener that makes a click do nothing. No retired tool is named.
#[test]
fn the_guide_teaches_the_network_cookie_and_element_tools() {
    use v2_lib::autorun::guide::quick_rules;
    let flat = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let g = autorun_guide();
    let at = g.find("\n## Network, cookies and elements\n").expect("the guide has no Network, cookies and elements section");
    let section = flat(g[at + 1..].split("\n## ").next().unwrap());
    for tool in v2_lib::ai_tools::NETWORK_TOOLS.iter().chain(&["probe_autorun_locator", "expect_style"]) {
        assert!(section.contains(&format!("`{tool}`")), "the section never names `{tool}`: {section}");
    }
    for said in [
        "are there only while the person has switched Network tools on, on the AI Bridge tab, for the active environment",
        "Build API templates from captured requests",
        "`get_autorun_request` (the request, then `part: \"body\"`)",
        "Passwords, tokens, session cookies and keys are hidden",
        "never cookies or authorization",
        "Nothing is captured until the app's site is confirmed by a sign-in",
        "Test headers and cookies stay until you remove them, reset the browser (`reset_autorun_browser`) or release it",
        "every answer names them",
        "Reset or remove them before proving a fix",
        "The sign-in's cookies",
        "method-override headers are refused",
        "a `url` on it or a parent domain of it",
        "It also shows the listeners above the element",
        "a capture-phase listener above it is the usual reason a click does nothing",
        "The reads and `autorun_capture` work in the person's browser too; the header and cookie changes need one you opened",
        "Each set replaces the whole filter, and what it leaves out is gone: it cannot be brought back.",
        "A body comes in pages of 20 000 characters: pass `offset` for the next.",
        "\"clear\" signs out for real. It has no default action.",
        "`X-Original-URL` and `X-Rewrite-URL`",
        "a parent domain's `url` lists only the cookies set for that domain or above it, not the app host's own",
    ] {
        assert!(section.contains(said), "the section never says {said:?}: {section}");
    }
    assert!(!section.contains('\u{2014}') && !section.contains('\u{2013}'), "no em or en dashes");
    for gone in [
        "list_autorun_requests",
        "get_autorun_response",
        "set_autorun_capture",
        "get_autorun_capture",
        "export_autorun_requests",
        "import_autorun_requests",
        "get_autorun_cookies",
        "set_autorun_cookie",
        "clear_autorun_cookies",
        "inspect_autorun_element",
        "stop_autorun_replay",
        "release_autorun_browser",
    ] {
        assert!(!g.contains(gone), "the guide still names {gone}");
    }

    let quick = flat(&quick_rules());
    assert!(quick.contains("Test headers and cookies stay until removed or reset; do that before proving a fix."), "{quick}");
}

/// A request discovery saw that makes a case's starting state becomes an
/// API template, built the moment it is seen: the template guide first
/// (once per session), the real request read, then proven. The "API
/// templates to make" list is only for when the template tools are off.
/// The network section fetches the template guide first too, and a
/// debounced search waits on its request. The quick rule that says so took
/// the place of the dry-run rule, which `save_autorun_script`'s own
/// `dry_run` argument already says word for word.
#[test]
fn discovery_makes_an_api_template_from_the_request_it_saw() {
    let _steady = steady_quick_rules();
    use v2_lib::autorun::guide::quick_rules;
    let flat = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let g = autorun_guide();
    let part = |title: &str| {
        let at = g.find(&format!("\n## {title}\n")).unwrap_or_else(|| panic!("no section {title:?}"));
        flat(g[at + 1..].split("\n## ").next().unwrap())
    };
    let discovering = part("Discovering the app");
    for said in [
        "When the API template tools are on:",
        "call `get_guide` with topic `api_templates` once per session, before the first template",
        "with the network tools on, `get_autorun_request` by its id, `part` \"request\" for its headers and body, then \"body\"",
        "with them off, the method and path the write answer listed",
        "`prove_api_template` runs the draft and saves it only when every step passes",
        "When the API template tools are off, keep each one on a list instead",
        "under \"API templates to make\"",
        "Never make one from a request you only guessed",
    ] {
        assert!(discovering.contains(said), "Discovering the app never says {said:?}: {discovering}");
    }
    let network = part("Network, cookies and elements");
    assert!(network.contains("Fetch the template guide first (`get_guide` with topic `api_templates`"), "{network}");
    assert!(network.contains("Build API templates from captured requests when the API template tools are on."), "{network}");
    assert!(network.contains("When they are off, list the request under \"API templates to make\" in your summary instead."), "{network}");
    assert!(!network.contains("(see `get_guide`, topic `api_templates`)"), "the network section only pointed at the guide");
    let grids = part("Tables and grids");
    assert!(grids.contains("For a debounced search, an `expect_response` on the search request"), "{grids}");
    assert!(grids.contains("`get_autorun_network_wait`"), "{grids}");

    let quick = flat(&quick_rules());
    assert!(quick.contains("becomes an API template when the API template tools are on (template guide first, build it from the captured request, prove it)"), "{quick}");
    assert!(quick.contains("when they are off, list it under \"API templates to make\" in your summary"), "{quick}");
    assert!(quick_rules().lines().count() <= 45, "the quick rules run to {} lines", quick_rules().lines().count());
    assert!(!quick.contains("dry_run"), "the dry-run rule was the one replaced: {quick}");
}

/// Review Focus 5: the quick guide never contradicts the full guide. Each
/// quick rule's key phrase is in the quick rules and in the full guide's
/// own section for that rule, so a rule cannot change in one place only.
#[test]
fn every_quick_rule_is_in_the_full_guide() {
    use v2_lib::autorun::guide::quick_rules;
    let flat = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let g = autorun_guide();
    let quick = flat(&quick_rules());
    let section = |name: &str| {
        let from = g.find(&format!("\n## {name}\n")).unwrap_or_else(|| panic!("no section {name:?}"));
        let rest = &g[from + 1..];
        let end = rest[3..].find("\n## ").map(|e| e + 3).unwrap_or(rest.len());
        flat(&rest[..end])
    };
    for (phrase, home) in [
        ("never read the application's code to write scripts", "Discovering the app"),
        ("A save refuses any locator the app has not seen", "Discovering the app"),
        ("During a discovery with an area", "Discovering the app"),
        ("`get_autorun_page` records what it shows as seen under that area", "Discovering the app"),
        ("`discover_autorun_actions` with `actions` carries out up to 20 actions in order", "Discovering the app"),
        ("none runs", "Discovering the app"),
        ("stops at the first action that fails unless `stop_on_failure` is false", "Discovering the app"),
        ("ending the discovery stops it before its next action", "Discovering the app"),
        (
            "Probe every final locator with `probe_autorun_locator`, exactly as it is written in the script, immediately before saving",
            "Saving it",
        ),
        (
            "A request discovery saw that makes a case's starting state becomes an API template when the API template tools are on (template guide first, build it from the captured request, prove it); when they are off, list it under \"API templates to make\" in your summary.",
            "Discovering the app",
        ),
        (
            "Try a component with `use_component` and `draft` before `save_autorun_component`, then save it unchanged from the draft that worked",
            "Components",
        ),
        ("A step is either `unchecked` (no checks at all, and the reason) or checked, never both", "Saving it"),
        ("Check a ticked box with `expect_checked`", "Saving it"),
        ("other state with `expect_attribute`, never by adding a state to its selector", "Saving it"),
        ("A `{{fixture.*}}` or `{{setup.*}}` placeholder may stand in a name or a text", "Saving it"),
        ("in a quoted attribute value", "Saving it"),
        ("next to fixed text in an id or class", "Saving it"),
        ("`{{prefix}}` and `{{now:...}}`", "Saving it"),
        ("open it directly with the file reader", "Seeing the page"),
        ("Never search the disk for a picture", "Seeing the page"),
        ("Set `\"no_save\": true` on any script that works on a shared draft and must not change it", "Scripts that must not save"),
        ("A repair can turn `no_save` on, never off", "Scripts that must not save"),
        ("Your replays, discovery and resets share your browser and its sign-in", "Discovering the app"),
        ("`end_autorun_discovery` frees it; `keep_browser: true` keeps it for your next replay or discovery", "Discovering the app"),
        ("`reset_autorun_browser` gives a clean page", "Discovering the app"),
        ("only for a broken browser (frozen, wrong account, session gone), never between replays", "Discovering the app"),
        ("Name the `case_id` on every discovery call for a `no_save` case", "Scripts that must not save"),
        ("first, keeping what it mapped", "Repairing a script that failed"),
        ("When the sign-in fails, the session expires or you reach a cap", "Discovering the app"),
        ("stop and report to the person; never try again in a loop", "Discovering the app"),
        ("Never ask the person to restart the app", "Discovering the app"),
        ("Use full names, and probe `nth` locators exactly as written", "Selectors"),
        ("Use `exact: true` when a name is part of another, such as \"Continue\" and \"Save & Continue\"", "Selectors"),
        (
            "After typing in a search box, wait for the list to settle (the other rows gone, the target visible) before clicking",
            "Tables and grids",
        ),
        ("creates, deletes, publishes or submits shared data, or needs the site in a particular state", "Shared state a case changes"),
        ("reusing one name for one change across the PBI", "Shared state a case changes"),
        ("call `set_autorun_order` if an order is needed", "Shared state a case changes"),
        ("report the order and any reset points", "Shared state a case changes"),
        ("State needed before a run: a precondition", "Shared state a case changes"),
        ("`page_said` and \"the app refused\" are the app's own words; judge them against the case", "Discovering the app"),
        ("never fit one to the page", "When the case and the app disagree"),
        ("`report_case_divergence` and keep the case's value", "When the case and the app disagree"),
    ] {
        assert!(quick.contains(phrase), "the quick rules never say {phrase:?}: {quick}");
        assert!(section(home).contains(phrase), "\"{home}\" never says {phrase:?}");
    }
}

/// The guide says when to use `needs_state` rather than `needs_unchanged`,
/// with a made-up example, and quotes the refusal a save gives for a
/// setting needed at two values in the words the save uses.
#[test]
fn the_guide_explains_settings_and_when_to_use_them() {
    use std::collections::BTreeMap;
    use v2_lib::autorun::guide::quick_rules;
    use v2_lib::autorun::marks::check_state;
    let g = autorun_guide();
    let from = g.find("
## Settings a case needs
").expect("a Settings section");
    let rest = &g[from + 1..];
    let section = &rest[..rest[3..].find("
## ").map(|e| e + 3).unwrap_or(rest.len())];
    for word in ["`needs_state`", "`needs_unchanged`", "`changes`", "Before
Batch 2: Set Approval workflow to OFF", "\"case_id\": 701"] {
        assert!(section.contains(word), "the Settings section never says {word:?}: {section}");
    }
    let refused = check_state(&BTreeMap::from([("A".to_string(), "on".to_string()), ("a".to_string(), "off".to_string())]))
        .unwrap_err();
    let pattern = refused[0].replace("\"A\"", "\"<name>\"").replace("\"on\"", "\"<value>\"").replace("\"off\"", "\"<value>\"");
    assert!(section.contains(&pattern), "the guide does not quote {pattern:?}");
    assert!(quick_rules().contains("`needs_state`"));
}

/// The quick rules prompt an assistant to mark the state a case changes or
/// needs, and to set the run order once a PBI's scripts are written.
#[test]
fn the_quick_rules_prompt_marks_and_the_run_order() {
    use v2_lib::autorun::guide::quick_rules;
    let quick = quick_rules();
    for word in ["`changes`", "`needs_unchanged`", "`set_autorun_order`", "reset points", "precondition"] {
        assert!(quick.contains(word), "the quick rules never mention {word}");
    }
}

/// `get_guide` (topic autorun) with `section`: the Quick rules, then the one `##`
/// section asked for (case and space ignored), down to the next one and
/// with its `###` parts; the Quick rules asked for by name come once; an
/// unknown title lists every title.
#[test]
fn one_section_comes_with_the_quick_rules() {
    let _steady = steady_quick_rules();
    use v2_lib::autorun::guide::{guide_section, quick_rules, section_titles};
    let g = autorun_guide();
    let quick = quick_rules();
    let selectors = guide_section(&g, "  selectors ").unwrap();
    assert!(selectors.starts_with(quick.trim_end()), "{selectors}");
    assert!(selectors.contains("\n\n## Selectors\n"), "{selectors}");
    assert!(!selectors.contains("\n## Seeing the page"), "the next section came along: {selectors}");
    let discovering = guide_section(&g, "Discovering the app").unwrap();
    assert!(discovering.contains("### Mapping the menus"), "a ### part was left out");
    assert_eq!(guide_section(&g, "quick rules").unwrap(), quick);
    let refused = guide_section(&g, "No such part").unwrap_err();
    assert!(refused.starts_with("The guide has no section called \"No such part\". Its sections are:\n"), "{refused}");
    for title in section_titles(&g) {
        assert!(refused.contains(&format!("\n- {title}")), "{title} is not listed: {refused}");
    }
    assert!(section_titles(&g).contains(&"Saving it"));
}

/// A page read's limit: 120 lines when none is asked for, at most 3000,
/// and a `within` is a locator as a script writes one, checked the same
/// way.
#[test]
fn a_page_reads_limit_and_within_are_read_from_the_query() {
    use v2_lib::ai_bridge::{page_limit, within_target};
    use v2_lib::browser::locator::Target;
    assert_eq!(page_limit(None), 120);
    assert_eq!(page_limit(Some("0")), 120);
    assert_eq!(page_limit(Some("abc")), 120);
    assert_eq!(page_limit(Some(" 40 ")), 40);
    assert_eq!(page_limit(Some("999999")), 3000);
    // A css string, bare or quoted, is a structured css link: it counts
    // every visible match, where a legacy string takes the first.
    let css = Target::One(v2_lib::browser::locator::LocatorStep { css: Some("#form".to_string()), ..Default::default() });
    assert_eq!(within_target("#form").unwrap(), css);
    assert_eq!(within_target("\"#form\"").unwrap(), css);
    // The legacy text form stays text, as a text link.
    let words = Target::One(v2_lib::browser::locator::LocatorStep { text: Some("Edit cycle".to_string()), ..Default::default() });
    assert_eq!(within_target("text=Edit cycle").unwrap(), words);
    assert_eq!(within_target("\"text=Edit cycle\"").unwrap(), words);
    assert!(matches!(within_target(r#"{"role":"dialog","name":"Edit"}"#).unwrap(), Target::One(_)));
    assert!(matches!(within_target(r#"[{"role":"dialog"},{"css":"form"}]"#).unwrap(), Target::Chain(_)));
    assert!(within_target(r#"{"role":"dialog","colour":"red"}"#).unwrap_err().starts_with("within is not a locator"));
    assert!(within_target(r#"{"name":"Edit"}"#).unwrap_err().starts_with("within is not a locator"));
}

/// With no other arguments `get_guide` (topic autorun) answers the overview: the Quick
/// rules, then every section title of the full guide and how to ask for
/// one. The whole guide is far too long for one answer.
#[test]
fn the_overview_lists_every_section_and_how_to_ask() {
    let _steady = steady_quick_rules();
    use v2_lib::autorun::guide::{autorun_guide, guide_overview, quick_rules, section_titles};
    let full = autorun_guide();
    let overview = guide_overview(&quick_rules(), &full);
    assert!(overview.starts_with(quick_rules().trim_end()), "{overview}");
    for title in section_titles(&full) {
        assert!(overview.contains(&format!("\n- {title}\n")) || overview.ends_with(&format!("\n- {title}\n")), "{title}");
    }
    assert!(overview.contains("`section`") && overview.contains("`full` true"), "{overview}");
    assert!(overview.len() * 4 < full.len(), "the overview is {} of {} characters", overview.len(), full.len());
    assert!(!overview.contains('\u{2014}') && !overview.contains('\u{2013}'), "no em or en dashes");
}

/// The assistant is told about the application's refusals: the quick rules
/// point at the live section, and the full guide says what the answers
/// call them, how to judge each, and when to keep one.
#[test]
fn the_guide_teaches_the_applications_refusals() {
    use v2_lib::autorun::guide::quick_rules;
    let quick = quick_rules();
    assert!(quick.contains("## Known validation rules"), "{quick}");
    let flat = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let g = flat(&autorun_guide());
    for phrase in [
        "`record_validation_rule`",
        "`remove: true`",
        "`page_said`",
        "the app refused",
        "`expect_visible`",
        "the test case or its preconditions look wrong",
        "## Known validation rules",
    ] {
        assert!(g.contains(phrase), "the guide never says {phrase:?}");
    }
}

/// `expect_style` is in the vocabulary with its three comparisons, how a
/// colour is compared, and that a property is written as CSS writes it.
#[test]
fn the_guide_teaches_expect_style() {
    let g = autorun_guide();
    let line = g.lines().find(|l| l.contains("\"kind\": \"expect_style\"")).expect("no expect_style line in the vocabulary");
    for term in ["\"property\"", "`equals`", "`contains`", "`not_equals`", "computed", "rgb()", "background-color", "transition"] {
        assert!(line.contains(term), "the expect_style line never says {term}: {line}");
    }
    let flat = line.to_lowercase();
    for note in ["reads a colour word as a colour", "always animating can pass by chance", "currentcolor"] {
        assert!(flat.contains(note), "the expect_style line never says {note:?}: {line}");
    }
    // It reads one element, so the seen-check section lists it with those.
    let seen = g.split("checks that read one element").nth(1).expect("no seen-check list");
    assert!(seen[..400].contains("`expect_style`"), "the seen-check list never names expect_style");
    assert!(!line.contains('\u{2014}'), "no em dashes in text an assistant reads");
}

/// Row 33: the replay part says a failed action ends a replay at once, and
/// how to stop one no longer needed - in the replay part, never the quick
/// rules (they are at their cap).
#[test]
fn the_replay_part_teaches_stopping_a_replay() {
    let g = autorun_guide();
    let part = g.split_once("## Repairing a script that failed").expect("no replay part").1;
    let part = part.split("\n## ").next().unwrap();
    let flat = part.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat.contains("A failed action ends a replay at once."), "{flat}");
    assert!(
        flat.contains("call `replay_autorun_to_step` with only `stop: true`: it stops before the next action and says where."),
        "{flat}"
    );
    let quick = autorun_guide().split("\n## ").next().unwrap().to_string();
    assert!(!quick.contains("stop: true"), "the quick rules are at their cap");
}

/// Rows 32, 44 and 66 (tool errors 2026-10-19), and the `when_visible`
/// wording: sentences in their sections, never the quick rules (at their cap).
#[test]
fn the_guide_teaches_the_quirk_field_the_last_step_replay_and_the_banner_on_a_check_page() {
    let flat = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let g = autorun_guide();
    let quick = g.split("
## ").next().unwrap().to_string();

    // Row 66: the field is `text`, not `note`, and the limit is 300.
    let quirks = flat(g.split_once("## Repairing a script that failed").unwrap().1.split("
## ").next().unwrap());
    assert!(
        quirks.contains("That tool takes the line as `text` (not `note`), and a quirk, there or as an edit's `quirk`, is at most 300 characters."),
        "{quirks}"
    );
    assert!(!quirks.contains("the one note"), "a quirk is not called a note: {quirks}");

    // Row 44: one past the last step proves the last step.
    assert!(
        quirks.contains("To prove a case's last step, replay to one past it, its last step number + 1:"),
        "{quirks}"
    );
    assert!(quirks.contains("replayed the whole of case N (all M steps)"), "{quirks}");

    // Row 32: the runner closes a pop-up only before an action.
    let popups = flat(g.split_once("## Dismissing what may not show up").unwrap().1.split("
## ").next().unwrap());
    assert!(
        popups.contains(
            "The runner closes a pop-up only before those actions: on a page whose next action is a check, the banner can still be open, and the page a tool reads (`get_autorun_page`, a replay's answer) can still list its x"
        ),
        "{popups}"
    );

    // The guard's rule: visible and inside the page, not "nothing covers it".
    assert!(
        popups.contains("Shown means visible and inside the visible part of the page, after the page is scrolled to it"),
        "{popups}"
    );
    assert!(!popups.contains("a click could reach it"), "the guard does not check what covers an element: {popups}");

    for term in ["record_quirk", "replay_autorun_to_step", "last step number + 1"] {
        assert!(!quick.contains(term), "the quick rules are at their cap, and {term:?} does not belong there");
    }
}

/// The clean-up as the How To Use page teaches it: an unattended run plays
/// it even after a failed step, a replay stops at a failed step without it
/// and runs it only when replayed past it, and an `expect_dialog` for its
/// own Delete's confirm is the one check it may hold.
#[test]
fn the_guide_says_when_the_clean_up_runs_and_what_it_may_check() {
    let flat = autorun_guide().split_whitespace().collect::<Vec<_>>().join(" ");
    for said in [
        "In an unattended run it runs after the case's last step and also after a step that failed",
        "in a watched run the person presses Run clean-up",
        "A replay stops at a failed step without running it, and runs it only when replayed past it",
        "but for an `expect_dialog` answering the confirm its own Delete opens, the one check it may hold",
    ] {
        assert!(flat.contains(said), "the guide does not say: {said}");
    }
    assert!(!flat.contains("It runs after the case's last step and also after a step that failed"), "the old, unqualified rule is still there");
}

/// `expect_each` is taught with a sample that is a real, valid action, and
/// it is one of the checks that may match several.
#[test]
fn the_guide_teaches_expect_each() {
    let g = autorun_guide();
    let line = g.lines().find(|l| l.starts_with("- `{ \"kind\": \"expect_each\"")).expect("a vocabulary line for expect_each");
    let sample = first_balanced(line, line.find('{').unwrap(), '{', '}');
    let action: Action = serde_json::from_str(sample).expect("the sample parses");
    assert_eq!(action.validate(), Ok(()));
    assert!(matches!(action, Action::ExpectEach { .. }));
    for word in ["`min` (default 1)", "at most 200 items", "`\"not_empty\": true`", "`child`", "`attribute`"] {
        assert!(line.contains(word), "the line never says {word}");
    }
    assert!(
        g.contains("Only `expect_count`, `expect_each`, `expect_order`, `expect_hidden` and `wait_for` are"),
        "the selectors section never names expect_each"
    );
    assert!(!line.contains('\u{2014}') && !line.contains('\u{2013}'));
}

/// `expect_order` is taught with a sample that is a real, valid action; the
/// selectors section lets it match several.
#[test]
fn the_guide_teaches_expect_order() {
    let g = autorun_guide();
    let line = g.lines().find(|l| l.starts_with("- `{ \"kind\": \"expect_order\"")).expect("a vocabulary line for expect_order");
    let sample = first_balanced(line, line.find('{').unwrap(), '{', '}');
    let action: Action = serde_json::from_str(sample).expect("the sample parses");
    assert_eq!(action.validate(), Ok(()));
    assert!(matches!(action, Action::ExpectOrder { .. }));
    for word in ["in page order", "others may sit between", "case matters"] {
        assert!(line.contains(word), "the line never says {word}");
    }
    assert!(!line.contains('\u{2014}') && !line.contains('\u{2013}'));
    assert!(line.contains("an item only has to contain a text"), "the line never says what an item must hold");
    assert!(
        g.contains("(`expect_hidden`, `expect_count`, `expect_each`, `expect_order`, `wait_for`)"),
        "the part-of-a-seen-name rule never names expect_order"
    );
}

/// `expect_position` names every relation the check knows and says that no
/// pixel size is involved.
#[test]
fn the_guide_teaches_expect_position() {
    let g = autorun_guide();
    let line = g.lines().find(|l| l.starts_with("- `{ \"kind\": \"expect_position\"")).expect("a vocabulary line for expect_position");
    for word in [
        "`left_of`",
        "`right_of`",
        "`above`",
        "`below`",
        "`inside`",
        "`in_top_left`",
        "`in_top_right`",
        "`in_bottom_left`",
        "`in_bottom_right`",
        "no pixel sizes",
        "the centre of the element is in that quarter of `relative_to`",
        "a centre on a midline (within 1 px) counts for both halves",
        "`timeout_ms` is at least 1500",
        "\"relative_to\"",
    ] {
        assert!(line.contains(word), "the line never says {word}");
    }
    assert!(!line.contains('\u{2014}') && !line.contains('\u{2013}'));
    // Every relation it names is one the action reads.
    for relation in ["left_of", "right_of", "above", "below", "inside", "in_top_left", "in_top_right", "in_bottom_left", "in_bottom_right"] {
        let a: Action = serde_json::from_value(serde_json::json!({
            "kind": "expect_position", "selector": { "css": "#a" }, "relative_to": { "css": "#b" }, "relation": relation
        }))
        .unwrap();
        assert_eq!(a.validate(), Ok(()), "{relation}");
    }
}

/// "Checking thoroughly" is the section every pointer to it names, and it
/// teaches each thorough check, the absence rule and the clean-up flip-back
/// with a clean-up example that is a real step.
#[test]
fn the_guide_teaches_thorough_checks() {
    use v2_lib::autorun::guide::guide_section;
    use v2_lib::autorun::{CaseScript, StepScript};
    let g = autorun_guide();
    let section = guide_section(&g, "Checking thoroughly").expect("a Checking thoroughly section");
    let flat = section.split_whitespace().collect::<Vec<_>>().join(" ");
    for term in [
        "`expect_each`",
        "`min`",
        "`matches`",
        "`at_least`",
        "`at_most`",
        "`expect_order`",
        "`expect_position`",
        "no pixel",
        "positive control",
        "\"exact\": true",
        "`preconditions`",
        "clean-up step",
        "debounced",
    ] {
        assert!(flat.contains(term), "Checking thoroughly never says {term}");
    }
    assert!(!section.contains('\u{2014}') && !section.contains('\u{2013}'), "no em or en dashes");

    // The clean-up example is a real step, and a real script holding it saves.
    let at = section.find("{ \"step_number\": 7").expect("the clean-up example");
    let sample = first_balanced(&section, at, '{', '}');
    let cleanup: StepScript = serde_json::from_str(sample).expect("the clean-up example parses");
    assert!(cleanup.cleanup);
    let case: CaseScript = serde_json::from_value(serde_json::json!({
        "case_id": 9001,
        "title": "Publish and put back",
        "steps": [
            { "step_number": 1, "actions": [ { "kind": "expect_visible", "selector": { "css": "#a" } } ] },
            serde_json::from_str::<serde_json::Value>(sample).unwrap()
        ]
    }))
    .unwrap();
    assert_eq!(v2_lib::autorun::store::check_scripts(&[case]), Ok(()));

    // Every pointer to the section lands on it, and the section is where the
    // vocabulary lines send the reader.
    let mut pointers = 0;
    for line in g.lines() {
        if line.contains("Checking thoroughly") && !line.starts_with("## ") {
            pointers += 1;
        }
    }
    assert!(pointers >= 4, "only {pointers} lines point at Checking thoroughly");
    assert!(g.contains("## Checking thoroughly"));
    assert_eq!(g.matches("\n## Checking thoroughly").count(), 1);
    // And the section does what its pointers say it does: the vocabulary lines
    // that send a reader there are about checks it teaches.
    for line in g.lines().filter(|l| l.starts_with("- `{ \"kind\"") && l.contains("(see \"Checking thoroughly\")")) {
        assert!(
            ["expect_each", "expect_order", "expect_position"].iter().any(|k| line.contains(k)),
            "an unexpected line points at Checking thoroughly: {line}"
        );
    }
}

/// The quick rules stay a short list; the new section does not grow them.
#[test]
fn the_quick_rules_do_not_grow_for_thorough_checks() {
    let _steady = steady_quick_rules();
    assert!(v2_lib::autorun::guide::quick_rules().lines().count() <= 45);
    assert!(!v2_lib::autorun::guide::quick_rules().contains("Checking thoroughly"));
}

/// "Saving it" says, before its example, what the save refuses for an
/// absence check and that its notes never refuse.
#[test]
fn the_saving_section_names_the_absence_refusal_and_the_notes() {
    use v2_lib::autorun::guide::guide_section;
    let g = autorun_guide();
    let section = guide_section(&g, "Saving it").expect("a Saving it section");
    let before_example = section.split("For the case above").next().unwrap();
    let flat = before_example.split_whitespace().collect::<Vec<_>>().join(" ");
    for term in ["only ever seen matching nothing", "note:", "never refuse"] {
        assert!(flat.contains(term), "Saving it never says {term}");
    }
    // The first clause is the save's own.
    assert!(
        v2_lib::autorun::seen_check::ABSENCE_UNPROVEN.contains("was only ever seen matching nothing on the live app"),
        "the guide quotes a sentence the save no longer says"
    );
    // The shared-state and precondition sections point at what they need.
    let shared = guide_section(&g, "Shared state a case changes").unwrap();
    assert!(shared.contains("clean-up step") && shared.contains("Checking thoroughly"));
    let pre = guide_section(&g, "Preconditions").unwrap();
    assert!(pre.contains("names a test record and declares no"), "Preconditions never says the save notes it");
}

/// "Checking thoroughly" says an absence check can be named by the case's
/// own words, and that the save lists it as `from_case`.
#[test]
fn the_guide_explains_absence_on_the_cases_words() {
    use v2_lib::autorun::guide::guide_section;
    let g = autorun_guide();
    let section = guide_section(&g, "Checking thoroughly").expect("a Checking thoroughly section");
    let flat = section.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat.contains("from_case") && flat.contains("no access-denied message"), "Checking thoroughly never explains from_case");
    // An icon has no words: it needs a css locator with a sighting, and a
    // chain's scope must be the case's words or seen.
    assert!(flat.contains("An icon has no words to name it by"), "Checking thoroughly steers an icon to from_case");
    assert!(!flat.contains("no lock icon"), "the from_case example is an icon, which no words name");
    assert!(flat.contains("every link must be the case's own words or have been seen matching something"));
    let saving = guide_section(&g, "Saving it").expect("a Saving it section");
    assert!(saving.split_whitespace().collect::<Vec<_>>().join(" ").contains("listed as `from_case`"));
}

/// `page_until` says its `until` is one target (a chain is a list of locator
/// objects), `until_all` is several, and what fails a walk.
#[test]
fn the_guide_teaches_page_until_as_one_target_or_several() {
    let g = autorun_guide();
    let flat = g.split_whitespace().collect::<Vec<_>>().join(" ");
    for want in [
        "`until` is ONE target",
        "a chain written as a list of locator objects, outermost first",
        "\"until_all\": [ <target>, ... ]",
        "Give exactly one of `until` and `until_all`",
        "Next did not turn the page (page 3).",
        "a chain in `until` (the card, then the thing), never two separate targets",
    ] {
        assert!(flat.contains(want), "the guide never says: {want}");
    }
}

/// The publish example is its bullets and then its two-line block; the
/// flip-back paragraph comes after the block, not between the two.
#[test]
fn the_shared_state_section_keeps_its_example_whole() {
    use v2_lib::autorun::guide::guide_section;
    let g = autorun_guide();
    let section = guide_section(&g, "Shared state a case changes").expect("a Shared state section");
    let example = section.find("The publish example:").expect("the publish example");
    let second_line = section.find(r#"{ "case_id": 504"#).expect("the example's block");
    let flip_back = section.find("A case that flips shared state").expect("the flip-back paragraph");
    assert!(example < second_line && second_line < flip_back, "the flip-back paragraph splits the publish example");
}

/// The part about locators that may match many names every check that does.
#[test]
fn the_selectors_section_lists_every_check_happy_with_many() {
    use v2_lib::autorun::guide::guide_section;
    let g = autorun_guide();
    let section = guide_section(&g, "Selectors").expect("a Selectors section");
    let flat = section.split_whitespace().collect::<Vec<_>>().join(" ");
    let at = flat.find("are happy with many").expect("the happy-with-many sentence");
    let sentence = &flat[at.saturating_sub(120)..at + 20];
    for kind in ["expect_count", "expect_hidden", "wait_for", "expect_each", "expect_order"] {
        assert!(sentence.contains(kind), "the happy-with-many sentence never names {kind}: {sentence}");
    }
}

fn flat_guide(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The guide says what to do when the case and the app disagree: the case's
/// value stays, the divergence is reported, a person rules.
#[test]
fn the_guide_says_never_fit_a_check_to_the_page() {
    let _steady = steady_quick_rules();
    use v2_lib::autorun::guide::{guide_section, quick_rules, section_titles};
    let g = autorun_guide();
    let titles = section_titles(&g);
    let at = |t: &str| titles.iter().position(|x| *x == t).unwrap_or_else(|| panic!("no section {t}: {titles:?}"));
    assert_eq!(
        at("When the case and the app disagree"),
        at("Where each fact is allowed to come from") + 1,
        "the section follows `Where each fact is allowed to come from`"
    );
    let section = guide_section(&g, "When the case and the app disagree").expect("the section");
    let flat = flat_guide(&section);
    for said in [
        "never fit one to the page",
        "exactly 4 levels",
        "Level 1 to Level 6",
        "A passing script must mean the case's own expected result was seen",
        "step 2: the check counts 6 but the case says 4 (\"exactly 4 levels\")",
        "`report_case_divergence { case_id, step, case_says, app_shows, kind }`",
        "needs a ruling: step N: the case says \"...\" but the app shows \"...\" (data) - a person rules on it in Auto Test",
        "The app is wrong",
        "I fixed the data",
        "The app is right, update the case",
        "waits for a repair: step N: ...",
        "a healer pointed at a missing precondition will keep rewriting assertions and locators until an empty or disabled page satisfies them, which produces a script that passes and proves nothing",
        "An `app` divergence does not block.",
        "mark_autorun_suspected_defect",
    ] {
        assert!(flat.contains(said), "the section never says {said:?}: {flat}");
    }
    let refuses = guide_section(&g, "Discovering the app").unwrap();
    assert!(
        flat_guide(&refuses).contains("a count, a list or a state that differs from the case is never written into a check"),
        "What the application refuses never carries the rule"
    );
    let quick = quick_rules();
    assert!(quick.lines().count() <= 45, "the quick rules run to {} lines", quick.lines().count());
    assert!(flat_guide(&quick).contains("never fit one to the page"), "{quick}");
    assert!(!g.contains('\u{2014}') && !g.contains('\u{2013}'), "no dashes in text an assistant reads");
}

/// The guide repeats the repair bounds the failures answer ends with, word
/// for word.
#[test]
fn the_guide_repeats_the_repair_bounds_word_for_word() {
    use v2_lib::autorun::failures::{CLASSIFY_FIRST, REPAIR_BOUNDS};
    let guide = autorun_guide();
    let g = flat_guide(&guide);
    let body = REPAIR_BOUNDS.split_once('\n').expect("a heading line").1;
    assert!(g.contains(&flat_guide(body)), "the guide never repeats the bounds");
    assert!(g.contains(&flat_guide(CLASSIFY_FIRST)), "the guide never repeats the classification");
    assert!(REPAIR_BOUNDS.starts_with("## Bounds of a repair"));
    let repair = v2_lib::autorun::guide::guide_section(&guide, "Repairing a script that failed").unwrap();
    assert!(repair.contains("### Bounds of a repair"), "the subsection is missing");
    assert!(
        repair.find("### Bounds of a repair").unwrap() < repair.find("### Changing a precondition").unwrap(),
        "the bounds come before `Changing a precondition`"
    );
    assert!(repair.contains("At most 3 fix-run cycles per case"), "digits, not words");
}

/// Saving it: what the value check compares, the exemptions, `because` and
/// where a value comes from.
#[test]
fn the_guide_says_what_the_value_check_compares() {
    use v2_lib::autorun::guide::guide_section;
    let g = autorun_guide();
    let flat = flat_guide(&guide_section(&g, "Saving it").unwrap());
    for said in [
        "Every check's literal value is compared with the case's steps, expected results and preconditions",
        "`expect_count` and `expect_row_count`",
        "A pattern (`matches`), an attribute's or a style's value, `true` and `false`",
        "are compared too, exactly as text is: one the case does not hold and no `because` covers is refused",
        "`expect_download` holds (`contains_text`, `headers`, `cells`, a PDF's phrases and page counts)",
        "an optional letter or group counting in either form (`participants?` is held by \"participant\" or \"participants\")",
        "True: checked, ticked, selected, enabled, pressed, expanded, shown, visible, active, or \"is on\", \"turned on\", \"switched on\".",
        "False: unchecked, unticked, disabled, collapsed, hidden, inactive, or \"is off\", \"turned off\", \"switched off\".",
        "\"not\", \"isn't\" or \"no longer\" just before a state word flips it, so \"is not selected\" says false only.",
        "Zero: 0, zero, none, nothing, or \"no\" and a noun. One: 1, one, \"a single\". Words such as open, on, current, no and only say nothing alone.",
        "A repair keeps every one of these values the case gives, and a value it changes is held like a new one.",
        "An address and a response are not compared, nor are a downloaded file's name and sheet, an `expect_sorted` column or a tab's address",
        "Exempt: `at_least` 0 or 1 and `min` 1, text under 3 characters that is not a number",
        "anything holding a `{{placeholder}}`",
        "a value the script types or uploads",
        "A range the case gives",
        "needs a `because` on its step",
        "at most 200 characters",
        "never what the app shows",
        "`provenance`",
        "`from_case`",
        "`assumed`",
        "`invented`",
        "\"provenance\": \"invented\"",
        "case N: check values: 5 from the case, 1 assumed, 1 invented, 2 exempt",
        "case N: assumed: step S \"6\" - ...",
        "before you say the work is done",
        "A count the case states differently is refused naming both, and no `because` lifts it.",
        "A value chosen by clicking an option is not typed, so a check on it needs a `because` unless the case states it.",
    ] {
        assert!(flat.contains(said), "Saving it never says {said:?}: {flat}");
    }
    assert!(!flat.contains("removing a check included"), "{flat}");
    assert!(flat.contains("gives_up"), "the repair bullet never mentions the floor: {flat}");
    assert!(!g.contains('\u{2014}') && !g.contains('\u{2013}'), "no dashes in text an assistant reads");
}

/// Repairing: the check floor, the figures a repair may not move, the
/// ruling STOP, the bounds, the quirk class and the divergence route to a
/// product bug.
#[test]
fn the_repair_section_forbids_fewer_checks_and_moved_values() {
    use v2_lib::autorun::guide::guide_section;
    let g = autorun_guide();
    let repair = guide_section(&g, "Repairing a script that failed").unwrap();
    let flat = flat_guide(&repair);
    for said in [
        "`gives_up`",
        "\"gives_up\": [{ \"step\": 3, \"kind\": \"expect_count\", \"why\": \"step 4 already counts the same rows\" }]",
        "never because the app fails it",
        "The person sees every check given up on the case",
        "case N: check given up: step S kind - why",
        "A repair never changes a check's value away from the case.",
        "the repair lowers the script's checks from N to M",
        "step N: the repair drops \"4\", which the case gives",
        "A person removes or changes a check in the script editor.",
        "a repaired script is checked again once a run passes or a replay runs the whole case",
        "- `STOP: the case waits for a person's ruling on a divergence - leave the script as the case says`",
        "(`app quirk`, `environment flake` or `product bug`; an edit's `quirk_class`)",
        "a product bug is shown on every result of the cases it names and at the top of the run report",
        "While you write a script, a case the application gets wrong is reported with `report_case_divergence` and kind `app` instead; the mark comes after the run fails there.",
        "guidance",
    ] {
        assert!(flat.contains(said), "the repair section never says {said:?}: {flat}");
    }
    assert_eq!(
        v2_lib::autorun::failures::NEEDS_RULING_STOP,
        "the case waits for a person's ruling on a divergence - leave the script as the case says"
    );
}

/// A script is `checked` only while it is proven.
#[test]
fn the_guide_says_a_script_is_checked_only_while_proven() {
    use v2_lib::autorun::guide::guide_section;
    let g = autorun_guide();
    let flat = flat_guide(&guide_section(&g, "Saving it").unwrap());
    for said in [
        "only while it is proven",
        "fails or is Blocked clears it",
        "a pass of the whole case sets it again",
        "leaves it off",
        "does not vouch for its locators",
        "A case is done only when its script is checked.",
    ] {
        assert!(flat.contains(said), "Saving it never says {said:?}: {flat}");
    }
}

/// Checking thoroughly: what the expected result names, in the place the
/// case names; an action the page does not allow; a whole list needs a
/// count.
#[test]
fn the_guide_says_check_what_the_case_names_in_its_place() {
    let _steady = steady_quick_rules();
    use v2_lib::autorun::guide::{guide_section, quick_rules};
    let g = autorun_guide();
    let flat = flat_guide(&guide_section(&g, "Checking thoroughly").unwrap());
    for said in [
        "Each thing a step's expected result names is checked: a message, a state, a column, and an icon too.",
        "i.fa-sitemap",
        "Having no name is no reason to leave it out",
        "chain the check inside that place",
        "{ \"role\": \"cell\", \"name\": \"Pending\", \"exact\": true }",
        "not by `nth`",
        "An action the page does not allow",
        "Never put another action in its place without saying so.",
        "add an `expect_count` of the items with the case's number, so an extra item fails",
    ] {
        assert!(flat.contains(said), "Checking thoroughly never says {said:?}: {flat}");
    }
    assert!(quick_rules().lines().count() <= 45);
    assert!(!g.contains('\u{2014}') && !g.contains('\u{2013}'), "no dashes in text an assistant reads");
}

/// The actions section says outright that page script, a fixed wait and a retry
/// do not exist and are refused.
#[test]
fn the_guide_says_no_action_runs_page_script_waits_or_retries() {
    let flat = autorun_guide().split_whitespace().collect::<Vec<_>>().join(" ");
    let first = "There is no action that runs page script, waits a fixed time or retries a step, and none will be added: a save, a try or a discovery that asks for one (`evaluate`, `sleep`, `retry` and the like) is refused with the reason.";
    assert!(flat.contains(first), "the guide never says no action runs page script, waits or retries");
    assert!(flat.contains("Wait for what the step needs with `wait_for` or a check's `timeout_ms`"));
    assert!(!flat.contains('\u{2014}') && !flat.contains('\u{2013}'));
}

/// A discovery fills a missing wait timeout and lowers a huge one, but the
/// guide says a saved script still needs it.
#[test]
fn the_guide_says_discovery_fills_a_wait_timeout_but_a_save_still_needs_it() {
    let flat = autorun_guide().split_whitespace().collect::<Vec<_>>().join(" ");
    for said in [
        "A discovery or a try fills a `wait_for` that has no `timeout_ms` with 10 seconds and says so in its answer, and lowers a wait above 120 seconds to 120.",
        "a saved script still needs a `timeout_ms` on every `wait_for`, and the save is rejected without it.",
        "ends the call with \"did not answer\"",
    ] {
        assert!(flat.contains(said), "the guide never says {said:?}");
    }
    assert!(!flat.contains('\u{2014}') && !flat.contains('\u{2013}'));
}

#[test]
fn the_repair_section_says_a_repair_cannot_let_the_page_decide() {
    let g = autorun_guide();
    let repair = flat_guide(g.split_once("## Repairing a script that failed").unwrap().1.split("\n## ").next().unwrap());
    assert!(
        repair.contains("A repair may not let the page decide whether a failure counts, either. A check never goes inside a guard."),
        "{repair}"
    );
    assert!(repair.contains("for a `product bug` it is refused"), "{repair}");
    let dismissing = flat_guide(g.split_once("## Dismissing what may not show up").unwrap().1.split("\n## ").next().unwrap());
    assert!(dismissing.contains("In a repair, a new guard needs the edit's `quirk` and `quirk_class`"), "{dismissing}");
}

#[test]
fn the_guide_names_every_role_and_how_its_rules_arrive() {
    let guide = autorun_guide();
    let titles = v2_lib::autorun::guide::section_titles(&guide);
    assert!(titles.iter().any(|t| *t == "Roles"), "{titles:?}");
    let at = guide.find("\n## Roles").expect("a Roles section") + 1;
    let rest = &guide[at + 3..];
    let section = &guide[at..at + 3 + rest.find("\n## ").unwrap_or(rest.len())];
    for needle in [
        "writer:",
        "healer:",
        "case rewriter:",
        "auditor:",
        "start_autorun_discovery",
        "get_autorun_failures",
        "save_autorun_script",
        "save_autorun_component",
        "replay_autorun_to_step",
        "Rules now:",
        "tcm-<role>.md",
        "whatever tools",
        "20 minutes",
        "/tcm:gen-tests reads the writer's rules first",
    ] {
        assert!(section.contains(needle), "the Roles section lacks {needle:?}");
    }
    assert!(!section.contains('\u{2014}') && !section.contains('\u{2013}'));
}

#[test]
fn the_roles_section_says_where_the_rules_come_from() {
    let guide = autorun_guide();
    let section = guide.split_once("\n## Roles").unwrap().1.split("\n## ").next().unwrap();
    let flat = flat_guide(section);
    for needle in [
        "read fresh each time they are given",
        "which win wherever the two differ",
        "the copy shipped with this version",
        "`playwright_skills`",
        "`playwright_repo`",
        "The auditor and the explorer are Test Case Manager's own",
    ] {
        assert!(flat.contains(needle), "the Roles section lacks {needle:?}: {flat}");
    }
    assert!(!section.contains('\u{2014}') && !section.contains('\u{2013}'));
}

#[test]
fn the_roles_section_names_the_explorer() {
    let guide = autorun_guide();
    let section = guide.split_once("\n## Roles").unwrap().1.split("\n## ").next().unwrap();
    let flat = flat_guide(section);
    assert!(flat.contains("five roles"), "{flat}");
    assert!(flat.contains("- explorer:"), "{flat}");
    assert!(flat.contains("`explore` true"), "{flat}");
    assert!(flat.contains("`auditor` or `explorer`"), "{flat}");
}

#[test]
fn the_guide_explains_exploring_a_task() {
    let guide = autorun_guide();
    let titles = v2_lib::autorun::guide::section_titles(&guide);
    let at = |t: &str| titles.iter().position(|x| *x == t);
    assert!(at("Exploring a task").unwrap() < at("Components").unwrap(), "{titles:?}");
    let section = guide.split_once("\n## Exploring a task").expect("an Exploring a task section").1.split("\n## ").next().unwrap();
    let flat = flat_guide(section);
    for needle in [
        "`explore` true",
        "nothing is filed as seen",
        "`record_explore_change`",
        "verified",
        "only in the browser",
        "`get_explore_changes`",
        "not on the change list",
        "their yes in the chat",
        "`undo_explore_creates`",
        "tcm-explore/<date>-<short-task>.md",
    ] {
        assert!(flat.contains(needle), "{needle} not in: {flat}");
    }
    assert!(!section.contains('\u{2014}') && !section.contains('\u{2013}'), "no em or en dashes");
}

#[test]
fn the_guide_explains_saved_setups() {
    let guide = autorun_guide();
    let section = guide.split_once("\n## Exploring a task").expect("an Exploring a task section").1.split("\n## ").next().unwrap();
    assert!(section.contains("### Saved setups"), "{section}");
    let flat = flat_guide(section);
    for needle in [
        "`list_setups`",
        "`run_setup`",
        "`get_kept_actions`",
        "`save_setup`",
        "{prefix}",
        "always a find rule",
        "Aim a browser rule's last check at the record's own name",
        "both find nothing and both build",
    ] {
        assert!(flat.contains(needle), "{needle} not in: {flat}");
    }
    assert!(!section.contains('\u{2014}') && !section.contains('\u{2013}'), "no em or en dashes");
}

#[test]
fn the_guide_says_a_delete_dialog_read_may_be_refused_in_auto_mode() {
    let g = autorun_guide();
    assert!(g.contains("can be refused as a deletion"), "the guide never says a delete-dialog read may be refused");
}

/// The Selectors section says a text CSS draws in other capitals matches the
/// case's words as written in the page.
#[test]
fn the_guide_explains_text_as_written() {
    use v2_lib::autorun::guide::guide_section;
    let g = autorun_guide();
    let section = guide_section(&g, "Selectors").expect("a Selectors section");
    let flat = flat_guide(&section);
    assert!(flat.contains("text-transform"), "{flat}");
    assert!(flat.contains("as written in the page"), "{flat}");
    assert!(!section.contains('\u{2014}') && !section.contains('\u{2013}'), "no em or en dashes");
}

/// The guide explains the assistant's ruling: when it may be applied, what
/// it records, what each ruling does, and how a mark is cleared.
#[test]
fn the_guide_explains_assistant_rulings() {
    use v2_lib::autorun::guide::guide_section;
    let g = autorun_guide();
    let section = guide_section(&g, "When the case and the app disagree").expect("the section");
    let flat = flat_guide(&section);
    for needle in [
        "`rule_case_divergence { case_id, divergence_id, ruling, said, note }`",
        "`case_right`",
        "`data_fixed`",
        "`rewrite_case`",
        "all are ruled or none is",
        "ruled by the assistant",
        "relayed by another assistant",
        "undo your ruling",
    ] {
        assert!(flat.contains(needle), "the section never says {needle:?}: {flat}");
    }
    assert!(!section.contains('\u{2014}') && !section.contains('\u{2013}'), "no em or en dashes");

    let repair = &g[g.find("## Repairing a script that failed").unwrap()..];
    let start = repair.find("### When the application is wrong").expect("the subsection is missing");
    let wrong = repair[start..].split("\n## ").next().unwrap();
    assert!(wrong.contains("`clear_autorun_suspected_defect { case_id, said }`"), "{wrong}");
    assert!(!wrong.contains('\u{2014}') && !wrong.contains('\u{2013}'), "no em or en dashes");
}

/// The first thing the guide says about `propose_accounts` is to leave passwords
/// to the app, and a `no_password` is said to be words, never the value.
#[test]
fn the_guide_says_the_password_rule_in_its_first_propose_accounts_sentence() {
    let g = autorun_guide();
    let flat = g.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains("call `propose_accounts` with a key, a label and a username for each, and a role when you know it"),
        "{flat}"
    );
    assert!(flat.contains("WITHOUT reading or sending passwords"), "{flat}");
    assert!(flat.contains("never the stored value"), "{flat}");
}

/// A step whose checks leave out part of its expected result lists each part
/// in `unchecked` as { item, why }; the guide says how, beside the rule that a
/// step is either unchecked or checked.
#[test]
fn the_guide_says_how_a_checked_step_lists_what_its_checks_leave_out() {
    let g = autorun_guide();
    let flat = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let g = flat(&g);
    for said in [
        "A step whose checks leave out part of its expected result lists each part in `unchecked` instead: `\"unchecked\": [{ \"item\": \"no lock icon on the fields\", \"why\": \"no check reads an icon the app never shows (backlog 37)\" }]`. Say in `why` what is missing, naming the backlog item of a tool that does not exist yet.",
        "A check that only stands in for the item stays in the step, and the item names its kind: `\"stand_in\": \"expect_hidden\"`.",
        "Each item shows on the case card and in the run report (\"1 expectation unchecked\" on a pass), and Export to Playwright writes each as a `// TODO unchecked` line.",
        "A step is either `unchecked` (no checks at all, and the reason) or checked, never both. A checked step lists what its checks leave out in an `unchecked` list of { item, why }.",
        "A step whose `unchecked` is one sentence and that also checks something is refused.",
    ] {
        assert!(g.contains(said), "the autorun guide never says {said:?}");
    }
}

/// A case that says clicking a disabled control does nothing is written with
/// `expect_no_change`, which the guide teaches in its vocabulary and beside
/// the rule for a disabled control: a `click` on one is refused.
#[test]
fn the_guide_teaches_expect_no_change_for_a_click_on_a_disabled_control() {
    let g = autorun_guide();
    let flat = g.split_whitespace().collect::<Vec<_>>().join(" ");
    for said in [
        "- `{ \"kind\": \"expect_no_change\", \"selector\": ..., \"region\": ..., \"within_ms\": 1000 }` - click the element anyway, even disabled, where a person's click would land, then check for `within_ms` (default 1000, 200 to 10000) that nothing happened: the address, the open dialogs, any browser dialog, the text and states of `region` (the clicked element when left out) are as they were, the click sent no POST, PUT, PATCH or DELETE, and no new alert, status or toast message appeared anywhere on the page. For a case that says clicking a control does nothing; never for a click you could make with `click`",
        "When the case says clicking a disabled control does nothing, check `expect_disabled` and then `expect_no_change` on it: a `click` on a disabled control is refused.",
    ] {
        assert!(flat.contains(said), "the autorun guide never says {said:?}");
    }
    assert!(!flat.contains('\u{2013}') && !flat.contains('\u{2014}'), "no dash in text an assistant reads");
}

/// Several assistants can each have an Auto Test browser. The Quick rules and
/// the replay part of the full guide say the browser is the reader's own, and
/// a section of its own tells how to work beside others, including the name a
/// subagent passes as `agent`.
#[test]
fn the_guide_says_each_assistant_has_its_own_browser() {
    let _steady = steady_quick_rules();
    use v2_lib::autorun::guide::{guide_section, quick_rules, section_titles};
    let g = autorun_guide();
    let quick = flat_guide(&quick_rules());
    let full = flat_guide(&g);
    let sentence = "Your replays, discovery and resets share your browser and its sign-in. Other assistants may be working at the same time, each in a browser of its own.";
    assert!(quick.contains(sentence), "{quick}");
    assert!(full.contains(sentence), "{full}");
    for old in ["share one browser and its sign-in", "Replays, discovery and resets share"] {
        assert!(!full.contains(old), "the old wording is still there: {old}");
    }
    assert!(quick_rules().lines().count() <= 45, "the quick rules run to {} lines", quick_rules().lines().count());

    assert!(section_titles(&g).contains(&"Working beside other assistants"));
    let section = flat_guide(&guide_section(&g, "Working beside other assistants").expect("the section"));
    for said in [
        "Up to the number of Auto Test browsers set in Auto Test settings (five by default) can be open at once. One assistant working alone always uses the main one, as before.",
        "Each assistant needs an account of its own: signing an account in anywhere ends its session everywhere else.",
        "`get_accounts` says who uses an account (`in_use_by`)",
        "`propose_accounts` so the person can add one.",
        "Split the work so no two assistants share a case or an account.",
        "is refused at once: that is not an error to retry in a loop - take other work, or report it.",
        "One mapping run at a time, whoever runs it.",
        "The map, the areas, the components and the quirks are shared: read an area again just before you repair it.",
        "An unattended run cannot start while any assistant's browser is open.",
        "When your session ends, a browser of your own is released; the main one is left open for the person.",
        "A browser and the case holds of a subagent with a name are let go after 10 minutes without a call from it, and the main browser is released then only when an assistant opened it (one the person opened never is); any other assistant's own browser is let go after 30.",
        "`reset_autorun_browser` ends its answer with who holds which browser, account and cases now.",
        "give each subagent you start a name of its own (for example writer-1, writer-2) and tell it to pass it as `agent` on every Auto Test and API template call; each name gets its own browser.",
        "A subagent without a name shares your browser.",
        "Tell each subagent to write its report to a file of its own (<name>-report.md, beside its output) before it hands back. If a hand-back fails, read that file instead.",
        "A client that serves several chats through one connection (Claude desktop) is one assistant to the app: give each chat its own `agent` name too.",
    ] {
        assert!(section.contains(said), "the section never says {said:?}: {section}");
    }
    assert!(!section.contains('\u{2013}') && !section.contains('\u{2014}'), "no dash in text an assistant reads");
    for old in ["waits until every assistant's browser is released", "Your browser is released when your session ends."] {
        assert!(!section.contains(old), "the section still says what the code does not do: {old}");
    }
    // The section sits right after the one about discovering the app, which holds the replay sentence.
    let titles = section_titles(&g);
    let at = |t: &str| titles.iter().position(|x| *x == t).unwrap();
    assert_eq!(at("Working beside other assistants"), at("Discovering the app") + 1, "{titles:?}");
}

/// Auto Test data is per environment now: the assistant must know a save
/// belongs to the active environment only, and that copying between
/// environments is the person's action, not a tool it has.
#[test]
fn guide_says_each_environment_has_its_own_scripts() {
    let g = autorun_guide();
    assert!(g.contains("belongs to the active environment only"), "{g}");
    assert!(g.contains("You cannot copy between environments yourself"), "{g}");
    assert!(g.contains("Copy Auto Test data"), "{g}");
    assert!(g.contains("Copy to environment"), "{g}");
    assert!(g.contains("Copy from environment"), "{g}");
}

#[test]
fn active_environment_section_says_its_scripts_are_its_own() {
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
    let text = v2_lib::autorun::guide::active_environment_section(&env, None);
    assert!(
        text.contains("It is not marked as a test environment. Its scripts, areas, components and API templates are its own."),
        "{text}"
    );
}

#[test]
fn the_live_environment_section_promises_no_password() {
    for test_environment in [false, true] {
        let env = v2_lib::environments::Environment {
            id: "env-0000000a".into(),
            name: "Scratch".into(),
            start_url: String::new(),
            allowed_origins: vec![],
            db_id: String::new(),
            test_environment,
            test_prefix: "AUTOTEST".into(),
            db_auto_approve: false,
            password_expiry_query: String::new(),
            active_session_query: String::new(),
            reset_expired_passwords: false,
            account_lookup: Default::default(),
            seeder: Default::default(),
        };
        let text = v2_lib::autorun::guide::active_environment_section(&env, None);
        assert!(!text.to_lowercase().contains("password"), "{text}");
        assert!(text.contains(if test_environment { "It is marked as a test environment." } else { "It is not marked as a test environment." }), "{text}");
    }
}

/// Backlog 73: `hover` is taught with the rule that a later check in the same
/// step proves what the hover revealed.
#[test]
fn the_guide_teaches_hover_and_proving_the_reveal() {
    let g = autorun_guide();
    let flat: String = g.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat.contains("{ \"kind\": \"hover\""), "no hover line");
    for term in ["moves the pointer", "presses nothing", "later check in the same step"] {
        assert!(flat.contains(term), "the guide never says {term:?}");
    }
}

/// Backlog 74 and 75: the guide teaches `expect_text_moved`, that a thousands
/// separator ends the number, and what `expect_checked` does with a container.
#[test]
fn the_guide_teaches_a_moved_count_and_the_switch_container_rule() {
    let flat: String = autorun_guide().split_whitespace().collect::<Vec<_>>().join(" ");
    for term in [
        "\"kind\": \"expect_text_moved\"",
        "\"by\": 1",
        "first whole number",
        "thousands separators are not read",
        "needs `same_as`",
        "holds exactly one checkbox or radio",
        "read the switch inside",
        "holding two or more",
    ] {
        assert!(flat.contains(term), "the guide never says {term:?}");
    }
}

/// Backlog 72: the baseline-group example deletes the stray group by the name
/// it holds, never a bare "Delete group" button every group has.
#[test]
fn the_baseline_example_deletes_the_group_by_name() {
    let g = autorun_guide();
    let start = g.find("**A guard inside a guard.**").expect("guard-in-a-guard section");
    let section = &g[start..];
    let delete = section.find("Delete group").expect("the example clicks Delete group");
    let before = &section[..delete];
    let has_text = before.rfind("has_text").expect("a has_text before Delete group");
    assert!(
        before[has_text..].contains("Extra group"),
        "the delete is not scoped to the named row"
    );
}

/// Backlog 86 and 87: the guide teaches `select_option` (over `fill` on a native
/// list), the discovery-only `screenshot`, and `repeat` as `times`.
#[test]
fn the_guide_teaches_select_option_screenshot_and_repeat() {
    let g = autorun_guide();
    assert!(ACTION_KINDS.contains(&"select_option"));
    assert!(g.contains("\"kind\": \"select_option\""), "the guide never describes select_option");
    assert!(g.contains("native list") && g.contains("`label`") && g.contains("`value`"), "select_option is half described");
    assert!(g.contains("\"kind\": \"screenshot\""), "the guide never describes screenshot");
    assert!(g.contains("full_page"), "screenshot's one option is not named");
    assert!(g.contains("takes its pictures when a step fails") || g.contains("never saved"), "screenshot is not marked discovery-only");
    assert!(g.contains("`repeat`") && g.contains("`times`"), "repeat is not read as times in the guide");
    assert!(g.contains("does not take"), "the unknown-key refusal is not mentioned");
    assert!(!g.contains('\u{2014}'), "no em dashes in text an assistant reads");
}

/// A sign-in page that does not match the recipe is no longer just a stop:
/// one shared section tells the assistant to inspect, propose, and wait for
/// the person's approval, within hard limits.
#[test]
fn the_sign_in_rule_is_shared_and_no_longer_just_stops() {
    let g = autorun_guide();
    let heading = "## When the sign-in page does not fit";
    let start = g.find(heading).expect("the guide has the sign-in section");
    let section = &g[start..start + 3 + g[start + 3..].find("\n## ").unwrap()];
    let flat = section.split_whitespace().collect::<Vec<_>>().join(" ");
    for needle in [
        "inspect_sign_in_page",
        "propose_sign_in_recipe",
        "end_autorun_discovery",
        "check_autorun_sign_in",
        "at most 2 proposals",
        "3 sign-in attempts",
        "does not describe",
        "Also turn on Reset expired passwords",
        "no_current_password",
        "Call `inspect_sign_in_page` with just `account`",
        "with `password_reset` and `account`, and no `recipe`",
        "Proposed by the assistant",
        "captcha",
        "one-time code",
    ] {
        assert!(flat.contains(needle), "the sign-in section never says {needle:?}");
    }
    let env = g.find("## Environments").unwrap();
    assert!(env < start, "the section comes after Environments");
    let disc = g.find("## Discovering the app").unwrap();
    let disc_section = &g[disc..disc + 3 + g[disc + 3..].find("\n## ").unwrap()];
    assert!(!disc_section.contains("If the sign-in fails, report it and stop"), "{disc_section}");
    assert!(disc_section.contains("When the sign-in page does not fit"));
    let quick = v2_lib::autorun::guide::quick_rules();
    assert!(quick.contains("When the sign-in page does not fit"), "the quick rules never name the section");
    for (name, text) in [("section", section), ("discovering", disc_section), ("quick", quick.as_str())] {
        assert!(!text.contains('\u{2014}') && !text.contains('\u{2013}'), "a dash in {name}");
    }
}

/// A real defect may already be filed: the guide sends the assistant to
/// `get_bugs` before it reports one as new.
#[test]
fn the_guide_points_at_get_bugs_before_a_defect_is_reported() {
    let g = autorun_guide().split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(g.contains("call `get_bugs` with the case"), "the guide should name get_bugs");
}

/// An expired password is reset by asking TCM to sign in, never refused and
/// never typed by the assistant.
#[test]
fn the_guide_tells_the_assistant_to_ask_tcm_to_reset_an_expired_password() {
    let g = autorun_guide();
    assert!(g.contains("To reset an expired password, do not refuse and do not type one."), "rule missing");
    assert!(g.contains("with `check_autorun_sign_in` (give the account"), "tool not named");
    assert!(g.contains("never offer to type a"), "the never-type line is missing");
}

/// The guide says when to record, and keeps recording off by default.
#[test]
fn the_guide_says_when_to_record() {
    let g = autorun_guide();
    let part = g.split("\n## Discovering the app\n").nth(1).unwrap().split("\n## ").next().unwrap();
    let flat = part.split_whitespace().collect::<Vec<_>>().join(" ");
    for said in [
        "### Recording your checks",
        "Never record by default",
        "never during the sign-in",
        "Auto Test \u{2192} Recordings",
    ] {
        assert!(flat.contains(said), "{said:?} missing: {flat}");
    }
    assert!(!flat.contains('\u{2014}'));
}

#[test]
fn the_quick_rules_say_expect_text_reads_an_inputs_value() {
    let quick: String = v2_lib::autorun::guide::quick_rules().split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        quick.contains("`expect_text` reads an input's current value, so check a typed value at its own step with `expect_text` `equals`, never leave it Not checked."),
        "{quick}"
    );
}

#[test]
fn quick_rules_name_position_and_style() {
    let _steady = steady_quick_rules();
    let quick = flat_guide(&v2_lib::autorun::guide::quick_rules());
    assert!(quick.contains("`expect_position`"), "{quick}");
    assert!(quick.contains("centred or aligned"), "{quick}");
    assert!(quick.contains("`expect_style`"), "{quick}");
    assert!(quick.contains("`colour`"), "{quick}");
    assert!(v2_lib::autorun::guide::quick_rules().lines().count() <= 45);
}

#[test]
fn guide_states_the_review_round_rules() {
    let g = flat_guide(&autorun_guide());
    for sentence in [
        "prove them by replaying the step (`replay_autorun_to_step`)",
        "default 1500, at most 10000",
        "`within` (only together with `to`)",
        "narrows only that \"on the page now\" part",
        "the card shows such a step as \"Done by Auto Test\"",
        "\"Covered by the area walk\" is what a note shows",
    ] {
        assert!(g.contains(sentence), "the guide never says {sentence:?}");
    }
}

#[test]
fn guide_describes_new_checks() {
    let g = flat_guide(&autorun_guide());
    for word in [
        "expect_text_seen",
        "expect_no_message",
        "\"scroll\"",
        "sheet_count",
        "\"colour\"",
        "centred_in",
        "less than 1 px",
        "came and went",
        "after the action",
    ] {
        assert!(g.contains(word), "the guide never says {word:?}");
    }
}

#[test]
fn guide_says_cleanup_shows_as_cleanup() {
    let g = flat_guide(&autorun_guide());
    assert!(g.contains("shows as \"Clean-up\", not Not checked"), "{g}");
    assert!(g.contains("area walk's arrival is covered by `by_auto_run`"), "{g}");
}

#[test]
fn guide_says_where_a_cases_data_comes_from() {
    let g = flat_guide(&autorun_guide());
    for rule in [
        "Data the case uses up (it edits, submits or deletes it) comes from the script's own `setup`",
        "A record it only reads is declared in `needs_records`, and its steps use `{{record.<setup>.id}}` or `{{record.<setup>.name}}`, never a name typed in.",
        "The run looks first and builds only what is missing, on a test environment.",
        "Every input of such a setup is `unique`, or a run cannot build it.",
        "A fixed `preconditions` value is the last choice: it cannot be built.",
    ] {
        assert_eq!(g.matches(rule).count(), 1, "the guide states {rule:?} once");
    }
    assert!(g.contains("A fixture that never ran is built by the first case that needs it"), "{g}");
}
