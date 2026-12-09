//! The design's test cases as TCM's import JSON: ports of `case_tags`,
//! `prerequisites_html` and `case_priority` of the published `workspace.py`
//! (the text of the prerequisites, not its HTML: the importer takes text).
//! Pure, and tolerant of odd shapes: a value of the wrong type is left out.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{json, Value};

static SOURCE_AT_END: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s*\((?:Code|Knowledge) [^)]*\)\s*$").expect("a fixed pattern"));

/// A string or number as text; anything else is not a value here.
fn text_of(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// A list of values, or one string taken as a one-item list; anything else is empty.
fn items(v: Option<&Value>) -> Vec<&Value> {
    match v {
        Some(Value::Array(list)) => list.iter().collect(),
        Some(s @ Value::String(_)) => vec![s],
        _ => Vec::new(),
    }
}

/// The tags of one test case: its own, then the PBI id, the feature slug and the
/// Module. Azure DevOps ends a tag at ";" or ",", so one that holds either gets
/// a space there; blanks and repeats are dropped, in order.
pub fn case_tags(case: &Value, pbi: i32, slug: Option<&str>, module: &str) -> Vec<String> {
    let mut raw: Vec<String> = items(case.get("tags")).into_iter().filter_map(text_of).collect();
    if pbi != 0 {
        raw.push(pbi.to_string());
    }
    raw.extend(slug.map(str::to_string));
    raw.push(module.to_string());
    let mut out: Vec<String> = Vec::new();
    for tag in raw {
        let tag = tag.replace([';', ','], " ").split_whitespace().collect::<Vec<_>>().join(" ");
        if !tag.is_empty() && !out.contains(&tag) {
            out.push(tag);
        }
    }
    out
}

/// The common preconditions, then the case's own, one per line: a trailing
/// "(Code ...)" or "(Knowledge ...)" source note stripped, blank lines dropped.
pub fn preconditions_text(common: &[Value], own: &[Value]) -> String {
    common
        .iter()
        .chain(own.iter())
        .filter_map(text_of)
        .map(|p| SOURCE_AT_END.replace(&p, "").trim().to_string())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// 1, 2 or 3 as a whole number; anything else (a float, a string, 4) is none.
pub fn case_priority(case: &Value) -> Option<i64> {
    case.get("priority").and_then(Value::as_i64).filter(|p| (1..=3).contains(p))
}

fn one_step(step: &Value) -> Value {
    let (action, expected) = match step {
        Value::Object(_) => (
            step.get("do").and_then(text_of).unwrap_or_default(),
            step.get("expect").and_then(text_of).unwrap_or_default(),
        ),
        other => (text_of(other).unwrap_or_default(), String::new()),
    };
    json!({ "action": action, "expected": expected })
}

/// The import entry for one case. `design_id` is TCM's marker: the queue keeps keys
/// it does not model and stamps the created work item's `id` into the same entry,
/// so the pair names exactly which design case got which work item.
pub fn entry_for(spec: &Value, case: &Value, pbi: i32, module: &str) -> Value {
    let slug = spec.get("feature_slug").and_then(Value::as_str);
    let common: Vec<Value> = items(spec.get("common_preconditions")).into_iter().cloned().collect();
    let own: Vec<Value> = items(case.get("preconditions")).into_iter().cloned().collect();
    let id = case.get("id").and_then(text_of).unwrap_or_default();
    let scenario = case.get("scenario").and_then(Value::as_str).unwrap_or_default().trim();
    let notes = format!("From the test design: {id}. {scenario}").trim_end().to_string();
    let mut entry = serde_json::Map::new();
    entry.insert("title".into(), json!(case.get("title").and_then(text_of).unwrap_or_default().trim()));
    if let Some(p) = case_priority(case) {
        entry.insert("priority".into(), json!(p));
    }
    entry.insert("tags".into(), json!(case_tags(case, pbi, slug, module).join("; ")));
    entry.insert("module".into(), json!(module));
    entry.insert("preconditions".into(), json!(preconditions_text(&common, &own)));
    let steps: Vec<Value> = items(case.get("steps")).into_iter().map(one_step).collect();
    entry.insert("steps".into(), Value::Array(steps));
    entry.insert("reviewer_notes".into(), json!(notes));
    entry.insert("design_id".into(), json!(id));
    Value::Object(entry)
}

/// The import file for `cases`: `{"test_cases": [...]}`, pretty, with a trailing
/// newline. An entry never carries an id, so the importer creates each case.
pub fn import_json(spec: &Value, cases: &[&Value], pbi: i32, module: &str) -> String {
    let list: Vec<Value> = cases.iter().map(|c| entry_for(spec, c, pbi, module)).collect();
    let mut text = serde_json::to_string_pretty(&json!({ "test_cases": list })).unwrap_or_else(|_| "{\"test_cases\":[]}".to_string());
    text.push('\n');
    text
}
