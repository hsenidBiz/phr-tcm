//! Playwright export, one step at a time: the code of each step, with what
//! Playwright cannot express written in words in its place.

use serde_json::{json, Value};
use std::collections::BTreeMap;
use v2_lib::autorun::recipe::RecipeStep;
use v2_lib::autorun::CaseScript;
use v2_lib::browser::locator::Target;
use v2_lib::pw_export::translate::{raw_spec, step_codes, RawSpecInput, StepCode, StepsCode};

fn origins() -> Vec<String> {
    vec!["https://app.example".into(), "https://sso.example".into()]
}

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn target(v: Value) -> Target {
    serde_json::from_value(v).unwrap()
}

struct Fx {
    script: CaseScript,
    signin: Vec<RecipeStep>,
    area: Vec<Target>,
    by_name: BTreeMap<String, Vec<Target>>,
    texts: BTreeMap<i32, String>,
}

impl Fx {
    fn new(steps: Value) -> Fx {
        Fx {
            script: serde_json::from_value(json!({ "case_id": 7, "title": "Lamps", "steps": steps })).unwrap(),
            signin: vec![],
            area: vec![target(json!({ "css": "a.lamps" }))],
            by_name: BTreeMap::new(),
            texts: BTreeMap::new(),
        }
    }

    fn input<'a>(&'a self, origins: &'a [String]) -> RawSpecInput<'a> {
        RawSpecInput {
            script: &self.script,
            md_path: "suites/x/test-cases/x.md".into(),
            feature_title: "F".into(),
            after_sign_in: &self.signin,
            area_clicks: &self.area,
            area_clicks_by_name: &self.by_name,
            step_texts: &self.texts,
            origins,
            fixme: None,
        }
    }

    fn steps(&self) -> StepsCode {
        let o = origins();
        step_codes(&self.input(&o))
    }

    fn raw(&self) -> String {
        let o = origins();
        lf(&raw_spec(&self.input(&o)).unwrap())
    }
}

fn one_step(actions: Value) -> Fx {
    Fx::new(json!([{ "step_number": 1, "actions": actions }]))
}

fn only(fx: &Fx) -> StepCode {
    let mut got = fx.steps();
    assert_eq!(got.steps.len(), 1);
    got.steps.remove(0)
}

/// The step's code, indented as the raw spec indents it, is there line for line.
fn assert_in_raw(raw: &str, code: &str, indent: usize) {
    let pad = " ".repeat(indent);
    let block: String = code.lines().map(|l| format!("{pad}{l}\n")).collect();
    assert!(raw.contains(&block), "not in the raw spec:\n{block}\n---\n{raw}");
}

const SAVE: &str = "await cur.locator('#save').first().click();";

#[test]
fn a_plain_scripts_step_code_is_the_raw_specs_lines() {
    let fx = Fx::new(json!([
        { "step_number": 1, "actions": [
            { "kind": "click", "selector": "#open" },
            { "kind": "fill", "selector": "#name", "value": "Lamp one" },
            { "kind": "expect_download", "name": "lamps*.csv" }
        ] },
        { "step_number": 2, "actions": [
            { "kind": "click", "selector": "#save" },
            { "kind": "expect_response", "url_contains": "api/Lamp", "status": 200, "started_within_ms": 500 },
            { "kind": "expect_text", "selector": "#state", "equals": "Saved" },
            { "kind": "return_to_area" }
        ] }
    ]));
    let raw = fx.raw();
    let got = fx.steps();
    assert_eq!(got.steps.iter().map(|s| (s.step, s.cleanup)).collect::<Vec<_>>(), vec![(1, false), (2, false)]);
    for s in &got.steps {
        assert!(s.not_in_code.is_empty(), "{:?}", s.not_in_code);
        assert!(!s.code.is_empty() && !s.code.starts_with(' ') && !s.code.ends_with('\n'), "{:?}", s.code);
        assert_in_raw(&raw, &s.code, 4);
    }
    // The helpers are the raw spec's own lines too, in one piece. A helper
    // written as one multi-line string is indented on its first line only,
    // so the lines are compared without their indent.
    let flat = |s: &str| s.lines().map(|l| format!("{}\n", l.trim_start())).collect::<String>();
    assert!(flat(&raw).contains(&flat(&got.helpers)), "{}", got.helpers);
    assert!(got.helpers.contains("const readText") && got.helpers.contains("const nextResponse"), "{}", got.helpers);
    assert!(!got.helpers.contains("let cur") && !got.helpers.contains("page.goto"), "{}", got.helpers);
}

#[test]
fn tabs_a_clean_up_and_unchecked_notes_are_the_raw_specs_lines_too() {
    let fx = Fx::new(json!([
        { "step_number": 1, "actions": [{ "kind": "click", "selector": "#open" }],
          "unchecked": "the colour of the lamp is not checked" },
        { "step_number": 2, "actions": [
            { "kind": "expect_tab", "name": "report" },
            { "kind": "close_tab", "name": "report" }
        ] },
        { "step_number": 3, "cleanup": true, "unchecked": "removes the lamp", "actions": [
            { "kind": "click", "selector": "#remove" }
        ] }
    ]));
    let raw = fx.raw();
    let got = fx.steps();
    assert_eq!(got.steps.iter().map(|s| (s.step, s.cleanup)).collect::<Vec<_>>(), vec![(1, false), (2, false), (3, true)]);
    assert!(got.steps[0].code.contains("// TODO unchecked:"), "{}", got.steps[0].code);
    assert!(got.steps[1].code.contains("const mark2 = opened.length;"), "{}", got.steps[1].code);
    assert!(got.steps[1].code.contains("nextTab(mark1, "), "{}", got.steps[1].code);
    assert!(got.steps[2].code.starts_with("// Clean-up: removes the lamp\n"), "{}", got.steps[2].code);
    for s in &got.steps[..2] {
        assert_in_raw(&raw, &s.code, 6);
    }
    // In the raw spec the clean-up's note and mark sit outside its own `try`.
    let lines: Vec<&str> = got.steps[2].code.lines().collect();
    assert_in_raw(&raw, &lines[..2].join("\n"), 6);
    assert_in_raw(&raw, &lines[2..].join("\n"), 8);
    assert!(got.helpers.contains("const nextTab"), "{}", got.helpers);
}

#[test]
fn helpers_are_empty_when_nothing_needs_one() {
    let got = one_step(json!([{ "kind": "click", "selector": "#save" }])).steps();
    assert_eq!(got.helpers, "");
    assert_eq!(got.steps[0].code, SAVE);
}

#[test]
fn each_refused_kind_is_in_words_and_the_rest_of_its_step_is_code() {
    let cases: Vec<(Value, &[&str])> = vec![
        (json!({ "kind": "upload", "selector": "#file", "file": "lamps.xlsx" }), &["upload lamps.xlsx into #file"]),
        (
            json!({ "kind": "expect_dialog", "contains": "Remove the lamp", "answer": "dismiss" }),
            &["dialog containing \"Remove the lamp\"", "press Cancel"],
        ),
        (json!({ "kind": "sign_in", "account": "keeper" }), &["sign in as keeper"]),
        (
            json!({ "kind": "expect_download", "name": "lamps.xlsx", "sheet": "Stock", "sheet_count": 2,
                    "headers": { "contains": ["Name", "Watts"] },
                    "cells": [{ "ref": "B2", "text": "Sixty", "match": "contains" }] }),
            &["a download named \"lamps.xlsx\"", "sheet \"Stock\"", "2 sheets", "\"Name\", \"Watts\"", "B2 contains \"Sixty\""],
        ),
        (
            json!({ "kind": "expect_download", "name": "lamps.pdf",
                    "pdf": { "contains": "Total", "pages": { "equals": 3 }, "on_page": [{ "page": -1, "contains": ["End"] }] } }),
            &["\"Total\"", "3 pages", "the last page holds \"End\""],
        ),
        (json!({ "kind": "expect_download", "name": "lamps.csv", "contains_text": ["Sixty"] }), &["holds \"Sixty\""]),
        (json!({ "kind": "expect_text_seen", "value": "Lamp saved" }), &["\"Lamp saved\""]),
        (json!({ "kind": "expect_no_message" }), &["show no message"]),
        (json!({ "kind": "expect_style", "selector": "#lamp", "property": "color", "colour": "red" }), &["#lamp's color to be red"]),
        (json!({ "kind": "drag", "from": "#a", "to": "#b", "position": "before" }), &["drag #a", "before", "#b"]),
        (json!({ "kind": "use_component", "component": "add lamp" }), &["run the component \"add lamp\""]),
        (json!({ "kind": "close_tab", "name": "main" }), &["close the \"main\" tab"]),
        (json!({ "kind": "open_tab", "name": "main", "url": "/lamps" }), &["tab \"main\" at /lamps"]),
        (
            json!({ "kind": "expect_response", "url_contains": "api/Lamp", "status": 200, "json": 5 }),
            &["request to api/Lamp to answer 200", "holding 5"],
        ),
        (json!({ "kind": "api_request", "path": "/api/Lamp", "expect": { "status": 200, "json": [{ "name": "Lamp" }] } }),
         &["/api/Lamp", "\"Lamp\""]),
        (json!({ "kind": "return_to_area", "area": "Shed" }), &["the Shed area", "no recorded menu path"]),
        (json!({ "kind": "repeat_while_visible", "selector": "#row", "then": [{ "kind": "click", "selector": "#del" }] }),
         &["While #row shows", "click #del"]),
        (json!({ "kind": "press_key", "key": "Lantern" }), &["press Lantern"]),
    ];
    for (action, words) in cases {
        let fx = one_step(json!([
            { "kind": "click", "selector": "#open" },
            action,
            { "kind": "click", "selector": "#save" }
        ]));
        let got = only(&fx);
        assert_eq!(
            got.code,
            format!("await cur.locator('#open').first().click();\n// Not in code (1): see below\n{SAVE}"),
            "{action}"
        );
        assert_eq!(got.not_in_code.len(), 1, "{action}: {:?}", got.not_in_code);
        for w in words {
            // The entry starts with a capital.
            assert!(got.not_in_code[0].to_lowercase().contains(&w.to_lowercase()), "{action}: {w} is not in {:?}", got.not_in_code[0]);
        }
        // Nothing of it is armed, and no helper is written for it.
        assert_eq!(fx.steps().helpers, "", "{action}");
    }
}

#[test]
fn an_address_outside_the_sites_is_said_as_its_path_only() {
    let fx = one_step(json!([
        { "kind": "navigate", "url": "https://elsewhere.test/lamps/list?key=abc" },
        { "kind": "check_url", "equals": "https://elsewhere.test/lamps/one" },
        { "kind": "open_tab", "name": "shop", "url": "https://elsewhere.test/shop" }
    ]));
    let got = only(&fx);
    assert_eq!(got.code, "// Not in code (1): see below\n// Not in code (2): see below\n// Not in code (3): see below");
    for (w, path) in got.not_in_code.iter().zip(["/lamps/list", "/lamps/one", "/shop"]) {
        assert!(w.contains(path), "{w}");
        assert!(!w.contains("elsewhere") && !w.contains("https") && !w.contains("abc"), "{w}");
    }
}

#[test]
fn a_guard_holding_a_refused_action_goes_to_words_whole() {
    let fx = one_step(json!([
        { "kind": "when_visible", "selector": "#banner", "then": [
            { "kind": "expect_download", "name": "lamps.csv", "contains_text": ["Sixty"] },
            { "kind": "click", "selector": "#close" }
        ] },
        { "kind": "when_hidden", "selector": "#lamp", "then": [
            { "kind": "upload", "selector": "#file", "file": "C:/somewhere/lamps.xlsx" }
        ] },
        { "kind": "click", "selector": "#save" }
    ]));
    let got = only(&fx);
    assert_eq!(got.code, format!("// Not in code (1): see below\n// Not in code (2): see below\n{SAVE}"));
    assert!(got.not_in_code[0].starts_with("If #banner shows up"), "{:?}", got.not_in_code);
    assert!(got.not_in_code[0].contains("holds \"Sixty\"") && got.not_in_code[0].contains("click #close"), "{:?}", got.not_in_code);
    assert!(got.not_in_code[1].starts_with("If #lamp is not on the page"), "{:?}", got.not_in_code);
    assert!(got.not_in_code[1].contains("upload lamps.xlsx") && !got.not_in_code[1].contains("somewhere"), "{:?}", got.not_in_code);
    assert!(!got.code.contains("waitForEvent"), "{}", got.code);
}

#[test]
fn a_download_not_in_code_leaves_the_next_one_its_own_variable() {
    let fx = one_step(json!([
        { "kind": "click", "selector": "#export" },
        { "kind": "expect_download", "name": "a.xlsx", "sheet": "Stock" },
        { "kind": "expect_download", "name": "b.csv" }
    ]));
    let got = only(&fx);
    assert_eq!(got.code.matches("waitForEvent('download'").count(), 1, "{}", got.code);
    assert!(got.code.contains("const dl1_0 = ") && got.code.contains("await dl1_0;"), "{}", got.code);
    assert!(!got.code.contains("dl1_1"), "{}", got.code);
}

#[test]
fn a_database_check_is_the_question_and_the_answer_in_words() {
    let fx = one_step(json!([
        { "kind": "click", "selector": "#save" },
        { "kind": "expect_database", "sql": "SELECT Name FROM Lamp WHERE Code = {{noted.code}}", "count": 1 }
    ]));
    let got = only(&fx);
    assert_eq!(got.code, format!("{SAVE}\n// Not in code (1): see below"));
    let w = &got.not_in_code[0];
    assert!(w.contains("1 row") && w.contains("SELECT Name FROM Lamp WHERE Code = {{noted.code}}"), "{w}");
    // The query comes last, on its own lines, so it runs into no sentence.
    assert!(w.ends_with("Raise this with the person.\nQuery:\nSELECT Name FROM Lamp WHERE Code = {{noted.code}}"), "{w}");
    assert_eq!(fx.steps().helpers, "");

    // Inside a guard, the whole guard is in words, and still says to raise it.
    let fx = one_step(json!([
        { "kind": "when_visible", "selector": "#banner", "then": [
            { "kind": "expect_database", "sql": "SELECT 1", "exists": false }
        ] }
    ]));
    let got = only(&fx);
    assert_eq!(got.code, "// Not in code (1): see below");
    assert!(got.not_in_code[0].contains("no row") && got.not_in_code[0].contains("SELECT 1"), "{:?}", got.not_in_code);
    assert!(got.not_in_code[0].ends_with("Raise this with the person.\nQuery:\nSELECT 1"), "{:?}", got.not_in_code);
}

#[test]
fn words_never_print_a_secret_value() {
    const MARK: &str = "zq-marker-71";
    let fx = one_step(json!([
        { "kind": "when_visible", "selector": "#banner", "then": [
            { "kind": "upload", "selector": "#file", "file": "a.csv" },
            { "kind": "fill", "selector": "#note", "value": MARK, "sensitive": true },
            { "kind": "fill", "selector": "#password", "value": MARK },
            { "kind": "check_text", "value": MARK, "sensitive": true },
            { "kind": "expect_text", "selector": "#api-token", "equals": MARK },
            { "kind": "expect_contains_text", "selector": "#note", "value": MARK, "sensitive": true },
            { "kind": "expect_attribute", "selector": "#a", "name": "data-token", "equals": MARK }
        ] },
        { "kind": "expect_text_seen", "value": MARK, "selector": "#password" },
        { "kind": "expect_row", "table": "#t", "cells": { "Password": MARK } , "exact": true },
        { "kind": "drag", "from": "#a", "to": "#b", "position": "after" },
        { "kind": "expect_database", "sql": "SELECT Password FROM Keeper", "column": "Password", "equals": MARK },
        { "kind": "expect_database", "sql": "SELECT Name FROM Keeper WHERE Token = 'zq-marker-71'", "exists": true },
        { "kind": "api_request", "path": "/api/x", "expect": { "status": 200, "json": [{ "password": MARK }] } }
    ]));
    for w in only(&fx).not_in_code {
        assert!(!w.contains(MARK), "{w}");
    }
    // A plain value is said, so a tester can follow it.
    let fx = one_step(json!([{ "kind": "when_visible", "selector": "#banner", "then": [
        { "kind": "upload", "selector": "#file", "file": "a.csv" },
        { "kind": "fill", "selector": "#name", "value": "Lamp one" },
        { "kind": "select_option", "selector": "#watts", "label": "Sixty" }
    ] }]));
    let w = only(&fx).not_in_code.remove(0);
    assert!(w.contains("\"Lamp one\"") && w.contains("\"Sixty\""), "{w}");
}

#[test]
fn placeholders_stay_as_they_are() {
    let fx = one_step(json!([
        { "kind": "fill", "selector": "#name", "value": "{{setup.lamp}}" },
        { "kind": "when_visible", "selector": "#banner", "then": [
            { "kind": "upload", "selector": "#file", "file": "a.csv" },
            { "kind": "check_text", "value": "{{shared.lamp}}" }
        ] }
    ]));
    let got = only(&fx);
    assert!(got.code.contains("fill('{{setup.lamp}}')"), "{}", got.code);
    assert!(got.not_in_code[0].contains("{{shared.lamp}}"), "{:?}", got.not_in_code);
}

#[test]
fn odd_scripts_never_fail() {
    assert_eq!(Fx::new(json!([])).steps(), StepsCode { steps: vec![], helpers: String::new() });
    let got = only(&one_step(json!([])));
    assert_eq!((got.code.as_str(), got.not_in_code.len()), ("", 0));
    // An empty selector chain, and no origins at all.
    let fx = one_step(json!([{ "kind": "click", "selector": [] }, { "kind": "navigate", "url": "nowhere" }]));
    let got = step_codes(&fx.input(&[]));
    assert_eq!(got.steps[0].not_in_code.len(), 2, "{:?}", got.steps[0].not_in_code);
}

#[test]
fn a_tab_the_code_never_opens_is_not_used_by_it() {
    let fx = Fx::new(json!([
        { "step_number": 1, "actions": [
            { "kind": "open_tab", "name": "list", "url": "reports/list" },
            { "kind": "click", "selector": "#save" }
        ] },
        { "step_number": 2, "actions": [
            { "kind": "switch_tab", "name": "list" },
            { "kind": "when_visible", "selector": "#banner", "then": [{ "kind": "switch_tab", "name": "list" }] },
            { "kind": "expect_tab_closed", "name": "list" },
            { "kind": "close_tab", "name": "list" },
            { "kind": "switch_tab", "name": "main" }
        ] }
    ]));
    let got = fx.steps();
    assert!(got.steps.iter().all(|s| !s.code.contains("tab_list")), "{:?}", got.steps);
    assert_eq!(got.steps[0].code, format!("// Not in code (1): see below\n{SAVE}"));
    assert_eq!(got.steps[1].not_in_code.len(), 4, "{:?}", got.steps[1].not_in_code);
    for w in &got.steps[1].not_in_code {
        assert!(w.contains("the code never opens the \"list\" tab"), "{w}");
    }
    assert!(got.steps[1].code.ends_with("cur = page;"), "{}", got.steps[1].code);

    // A tab the code does open is used as before, across steps.
    let fx = Fx::new(json!([
        { "step_number": 1, "actions": [{ "kind": "open_tab", "name": "list", "url": "/reports/list" }] },
        { "step_number": 2, "actions": [{ "kind": "close_tab", "name": "list" }] }
    ]));
    assert!(fx.steps().steps.iter().all(|s| s.not_in_code.is_empty()), "{:?}", fx.steps());
}

#[test]
fn a_noted_value_the_code_never_notes_is_not_compared_by_it() {
    // Noted only inside a guard that goes to words whole.
    let fx = Fx::new(json!([
        { "step_number": 1, "actions": [
            { "kind": "when_visible", "selector": "#banner", "then": [
                { "kind": "upload", "selector": "#file", "file": "a.csv" },
                { "kind": "remember_text", "selector": "#total", "as": "total" },
                { "kind": "remember_url", "as": "start" }
            ] }
        ] },
        { "step_number": 2, "actions": [
            { "kind": "expect_text", "selector": "#total", "same_as": "total" },
            { "kind": "expect_text_moved", "selector": "#total", "same_as": "total", "by": 1 },
            { "kind": "check_url", "same_as": "start" }
        ] }
    ]));
    let got = fx.steps();
    let code = &got.steps[1].code;
    assert!(!code.contains("notedTexts") && !code.contains("notedUrls"), "{code}");
    assert_eq!(got.helpers, "");
    let words = &got.steps[1].not_in_code;
    assert_eq!(words.len(), 3, "{words:?}");
    assert!(words[0].contains("the code never notes \"total\""), "{words:?}");
    assert!(words[2].contains("the code never notes \"start\""), "{words:?}");
}

#[test]
fn a_database_check_never_prints_the_secret_it_expects() {
    const MARK: &str = "zq-marker-83";
    for (sql, column) in [
        ("SELECT Value FROM Setting WHERE Name = 'SmtpPassword'", "Value"),
        ("SELECT Password AS P FROM Keeper", "P"),
    ] {
        let fx = one_step(json!([{ "kind": "expect_database", "sql": sql, "column": column, "equals": MARK }]));
        let w = only(&fx).not_in_code.remove(0);
        assert!(!w.contains(MARK) && !w.contains("SELECT"), "{w}");
        assert!(w.contains(&format!("{column} is the hidden value")) && w.contains("left out"), "{w}");
    }
}

#[test]
fn a_refused_address_never_says_its_host_or_a_local_path() {
    for url in [
        "//portal.other.example/lamps",
        "portal.other.example/lamps",
        "portal.other.example:8443/lamps",
        "portal:8443/lamps",
        "keeper@portal.other.example/lamps",
        "\\\\portal.other.example\\lamps",
        "file:///C:/Users/somebody/lamps.html",
        "file://portal.other.example/share/lamps",
        "portal.other.example",
    ] {
        for action in [
            json!({ "kind": "navigate", "url": url }),
            json!({ "kind": "check_url", "equals": url }),
            json!({ "kind": "open_tab", "name": "shop", "url": url }),
        ] {
            let w = only(&one_step(json!([action]))).not_in_code.remove(0);
            for bad in ["portal", "other.example", "Users", "somebody", "C:", "keeper"] {
                assert!(!w.contains(bad), "{action}: {w}");
            }
            if url.starts_with("file:") {
                assert!(w.contains("a local file"), "{w}");
            } else if url.contains("lamps") {
                assert!(w.contains("/lamps"), "{action}: {w}");
            }
        }
    }
    // A plain relative path keeps its words.
    for url in ["reports/list", "../reports/list", "./list"] {
        let w = only(&one_step(json!([{ "kind": "navigate", "url": url }]))).not_in_code.remove(0);
        assert!(w.contains(&format!("go to {url}")) || w.contains(&format!("Go to {url}")), "{w}");
    }
}

#[test]
fn a_left_out_response_check_says_it_takes_the_first_match() {
    let fx = one_step(json!([{ "kind": "expect_response", "url_contains": "api/Lamp", "status": 200, "json": 5 }]));
    let w = only(&fx).not_in_code.remove(0);
    assert!(w.contains("takes the first matching request") && w.contains("must skip it"), "{w}");
}

#[test]
fn a_left_out_api_request_says_its_query() {
    let fx = one_step(json!([
        { "kind": "api_request", "path": "/api/Lamp", "query": { "watts": "60", "api_key": "zq-marker-84" },
          "expect": { "status": 200, "json": [{ "name": "Lamp" }] } }
    ]));
    let w = only(&fx).not_in_code.remove(0);
    assert!(w.contains("watts=\"60\"") && w.contains("api_key=the hidden value"), "{w}");
    assert!(!w.contains("zq-marker-84"), "{w}");
}
