//! The section clicks the export preview shows for a script.

use serde_json::{json, Value};
use v2_lib::autorun::CaseScript;
use v2_lib::pw_export::sections::section_clicks;

fn script(steps: Value) -> CaseScript {
    serde_json::from_value(json!({ "case_id": 1, "title": "t", "steps": steps })).unwrap()
}

fn one_step(actions: Value) -> CaseScript {
    script(json!([{ "step_number": 1, "actions": actions }]))
}

fn click(text: &str) -> Value {
    json!({ "kind": "click", "selector": { "text": text } })
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn the_opening_clicks_are_the_section_clicks() {
    let s = one_step(json!([
        { "kind": "click", "selector": { "role": "tab", "name": "Competencies" } },
        { "kind": "expect_visible", "selector": { "text": "Competencies" } },
        { "kind": "click", "selector": { "text": "Add competency" } },
        { "kind": "fill", "selector": { "role": "textbox", "name": "Name" }, "value": "x" },
        { "kind": "click", "selector": { "role": "button", "name": "Save" } }
    ]));
    assert_eq!(section_clicks(&s), strs(&["Competencies", "Add competency"]));
}

#[test]
fn the_innermost_link_names_the_click() {
    let s = one_step(json!([
        { "kind": "click", "selector": [{ "role": "dialog", "name": "Wizard" }, { "role": "link", "name": "Goal groups" }] }
    ]));
    assert_eq!(section_clicks(&s), strs(&["Goal groups"]));
    let s = one_step(json!([{ "kind": "click", "selector": { "css": "li", "has_text": "Preview" } }]));
    assert_eq!(section_clicks(&s), strs(&["Preview"]));
}

#[test]
fn a_css_selector_or_a_blank_name_gives_no_label() {
    let s = one_step(json!([
        { "kind": "click", "selector": "#go" },
        { "kind": "click", "selector": { "css": ".x" } },
        { "kind": "click", "selector": { "role": "button", "name": "  " } }
    ]));
    assert!(section_clicks(&s).is_empty());
}

#[test]
fn conditional_actions_are_skipped_whole() {
    let s = one_step(json!([
        { "kind": "when_visible", "selector": { "text": "Banner" }, "then": [click("Close")] },
        click("Preview")
    ]));
    assert_eq!(section_clicks(&s), strs(&["Preview"]));
}

#[test]
fn at_most_three_labels_and_each_once() {
    let s = one_step(json!([click("A"), click("a"), click("B"), click("C"), click("D")]));
    assert_eq!(section_clicks(&s), strs(&["A", "B", "C"]));
}

#[test]
fn the_scan_stops_at_the_first_fill_or_navigation() {
    let s = one_step(json!([click("A"), { "kind": "navigate", "url": "https://x.test/" }, click("B")]));
    assert_eq!(section_clicks(&s), strs(&["A"]));
    let s = one_step(json!([
        click("A"),
        { "kind": "select_option", "selector": { "role": "combobox", "name": "Type" }, "label": "One" },
        click("B")
    ]));
    assert_eq!(section_clicks(&s), strs(&["A"]));
}

#[test]
fn clicks_in_later_steps_count_too() {
    let s = script(json!([
        { "step_number": 1, "by_auto_run": true, "actions": [] },
        { "step_number": 2, "actions": [click("A")] },
        { "step_number": 3, "actions": [click("B")] }
    ]));
    assert_eq!(section_clicks(&s), strs(&["A", "B"]));
}
