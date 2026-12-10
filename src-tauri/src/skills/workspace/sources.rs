//! `skill_sources`: records the code folder and the knowledge source a run
//! used in the workspace's registry, as the published `workspace.py sources`
//! does. The values are text for the registry; TCM never opens them as paths.

use std::path::Path;

use serde::Deserialize;
use serde_json::json;

use super::common::reply;
use super::open_in;
use super::registry::save;
use super::SETUP_LOCK;

const MAX_CHARS: usize = 1000;
const BAD_REQUEST: &str = "Say which workspace and what to record: feature, and code and/or knowledge as text.";

#[derive(Deserialize)]
struct Body {
    feature: String,
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    knowledge: Option<String>,
}

/// A value to record: at most 1000 characters and no control characters.
/// Empty text clears the entry, as `workspace.py` does.
pub(super) fn clean(what: &str, value: &str) -> Result<Option<String>, String> {
    let v = value.trim();
    if v.chars().count() > MAX_CHARS {
        return Err(format!("The {what} is too long (the limit is {MAX_CHARS} characters)."));
    }
    if v.chars().any(char::is_control) {
        return Err(format!("The {what} holds a character that cannot be recorded."));
    }
    Ok(if v.is_empty() { None } else { Some(v.to_string()) })
}

/// Records `code` and/or `knowledge` for the feature's workspace; a value
/// that is not given stays as it was. Answers with both as now recorded.
pub async fn skill_sources_in(work_root: &Path, body: &str) -> (u16, String) {
    let Ok(req) = serde_json::from_str::<Body>(body) else { return reply(400, BAD_REQUEST) };
    let feature = req.feature.trim();
    let code = match req.code.as_deref().map(|v| clean("code folder", v)).transpose() {
        Ok(v) => v,
        Err(e) => return reply(400, &e),
    };
    let knowledge = match req.knowledge.as_deref().map(|v| clean("knowledge source", v)).transpose() {
        Ok(v) => v,
        Err(e) => return reply(400, &e),
    };

    // One registry change at a time, with setup, publish and upload.
    let _one_at_a_time = SETUP_LOCK.lock().await;
    let (dir, mut reg) = match open_in(work_root, feature, None) {
        Ok(found) => found,
        Err((code, msg)) => return reply(code, &msg),
    };
    if let Some(v) = code {
        reg.sources.code = v;
    }
    if let Some(v) = knowledge {
        reg.sources.knowledge = v;
    }
    if let Err(e) = save(&dir, &mut reg) {
        return reply(500, &e);
    }
    crate::skills::events::workspace_changed(feature);
    (200, json!({ "code": reg.sources.code, "knowledge": reg.sources.knowledge }).to_string())
}
