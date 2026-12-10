//! `skill_names`: reads or sets the Module, Feature and Area names the
//! workspace keeps, as the published `workspace.py names` does. An empty
//! value clears one; a value that is not given stays as it was.

use std::path::Path;

use serde_json::{json, Value};

use super::common::today;
use super::registry::{log, save};
use super::sources::clean;
use super::{open_in, SETUP_LOCK};

pub(crate) const BAD_REQUEST: &str = "Say which workspace: feature, and module, feature_name and/or area as text.";

/// One name from the body: absent stays `None`, text is stripped.
fn given(body: &Value, key: &str) -> Result<Option<String>, (u16, String)> {
    match body.get(key) {
        None | Some(Value::Null) => Ok(None),
        // The same length and character limits as the other recorded text; an empty one clears.
        Some(Value::String(s)) => clean(&key.replace('_', " "), s).map(|v| Some(v.unwrap_or_default())).map_err(|m| (400, m)),
        Some(_) => Err((400, BAD_REQUEST.to_string())),
    }
}

/// Sets the names that are given (empty clears) and answers with all three as now kept.
pub fn skill_names_in(work_root: &Path, body: &Value) -> Result<Value, (u16, String)> {
    let Some(feature) = body.get("feature").and_then(Value::as_str) else { return Err((400, BAD_REQUEST.to_string())) };
    let feature = feature.trim();
    let module = given(body, "module")?;
    let name = given(body, "feature_name")?;
    let area = given(body, "area")?;

    // One registry change at a time, with setup, publish, upload and sources. This is sync, so callers on
    // the async runtime reach it through `spawn_blocking` (`blocking_lock` panics on a runtime thread).
    let _one_at_a_time = SETUP_LOCK.blocking_lock();
    let (dir, mut reg) = open_in(work_root, feature, None)?;
    let mut notes = Vec::new();
    for (field, value, slot) in [
        ("module", module, &mut reg.module),
        ("feature", name, &mut reg.feature),
        ("area", area, &mut reg.area),
    ] {
        let Some(v) = value else { continue };
        let v = if v.is_empty() { None } else { Some(v) };
        if *slot != v {
            notes.push(format!("names: {field} {}", v.as_deref().unwrap_or("cleared")));
            *slot = v;
        }
    }
    if !notes.is_empty() {
        let day = today();
        for note in &notes {
            log(&mut reg, note, &day);
        }
        save(&dir, &mut reg).map_err(|e| (500, e))?;
        crate::skills::events::workspace_changed(feature);
    }
    Ok(json!({ "module": reg.module, "feature": reg.feature, "area": reg.area }))
}
