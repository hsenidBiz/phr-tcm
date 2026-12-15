//! A one-time re-stamp of cases queued under the old title.
//!
//! Before the functional layer, TCM queued a case as `Feature | Area | Title`
//! and tagged it with the Area slug (2.5.3-beta.23). The title is now
//! `Feature | functional layer | Title`, so the stamp recorded at queue time no
//! longer matches what the design builds, and `skill_upload` would report every
//! such case as changed in the design. A case whose queue entry is still exactly
//! what that version wrote is rewritten to the new entry; any other entry is
//! left alone, so an edit by the person or a real change still reads as changed.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use super::upload::queued_stamp;
use super::upload_map::{case_tags, entry_for};
use super::case_id;
use crate::skills::draw::mindmap::spec::is_py_space;
use crate::skills::draw::pyfmt::{py_str, truthy};

/// A text part as the old title joined it: only a truthy value, as text, trimmed.
fn old_part(v: Option<&Value>) -> Option<String> {
    v.filter(|v| truthy(Some(v))).map(|v| py_str(v).trim_matches(is_py_space).to_string())
}

/// The old title: `Feature | Area | Title`, a missing or falsy part left out.
fn old_title(spec: &Value, case: &Value) -> String {
    let title = case.as_object().and_then(|o| old_part(o.get("title")));
    [old_part(spec.get("feature")), old_part(spec.get("area")), title].into_iter().flatten().collect::<Vec<_>>().join(" | ")
}

/// The old tags: the case's own, its UACs, then the PBI, Module, Feature slug and Area slug.
fn old_tags(spec: &Value, case: &Value, pbi: i32, module: &str) -> String {
    let given = |k: &str| spec.get(k).filter(|v| truthy(Some(v))).map(py_str);
    let mut common = Vec::new();
    if pbi != 0 {
        common.push(pbi.to_string());
    }
    common.extend(given("module").or_else(|| Some(module.to_string()).filter(|m| !m.is_empty())));
    common.extend(given("feature_slug"));
    common.extend(given("area_slug"));
    case_tags(case, &common).join("; ")
}

/// The entry exactly as 2.5.3-beta.23 built it: the old title and the Area slug tag.
pub fn legacy_entry(spec: &Value, case: &Value, pbi: i32, module: &str) -> Value {
    let mut old_case = case.clone();
    if let Some(o) = old_case.as_object_mut() {
        o.insert("_title".into(), json!(old_title(spec, case)));
    }
    let mut entry = entry_for(spec, &old_case, pbi, module);
    entry["tags"] = json!(old_tags(spec, case, pbi, module));
    entry
}

/// Rewrite each pending case's queue entry that is still the old one, and its stamp. Returns how many.
pub fn restamp_queued(doc: &mut Value, queued: &mut BTreeMap<String, String>, spec: &Value, pending: &[&Value], pbi: i32, module: &str) -> usize {
    let list = match doc {
        Value::Array(a) => Some(a),
        Value::Object(o) => o.get_mut("test_cases").and_then(Value::as_array_mut),
        _ => None,
    };
    let Some(list) = list else { return 0 };
    let mut done = 0;
    for case in pending {
        let Some(id) = case_id(case) else { continue };
        let old = legacy_entry(spec, case, pbi, module);
        if queued.get(&id) != Some(&queued_stamp(pbi, &old)) {
            continue;
        }
        let Some(slot) = list.iter_mut().find(|e| design_id_of(e).as_deref() == Some(id.as_str())) else { continue };
        let new = entry_for(spec, case, pbi, module);
        // A slot already holding the new entry is a file written before its stamp was saved: only the stamp is reset.
        if *slot != old && *slot != new {
            continue;
        }
        queued.insert(id, queued_stamp(pbi, &new));
        *slot = new;
        done += 1;
    }
    done
}

/// The `design_id` of a queue entry, as upload reads it.
fn design_id_of(e: &Value) -> Option<String> {
    let d = e.get("design_id")?;
    d.as_str().map(str::to_string).or_else(|| d.as_i64().map(|n| n.to_string()))
}
