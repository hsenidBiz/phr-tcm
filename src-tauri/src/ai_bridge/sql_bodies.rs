//! The SQL inside what an assistant sends the bridge, held to
//! `db::password_guard`: `db_query` asks `refuse` for its own statements, and
//! the router asks `refuse_body` for the scripts, components, setups and
//! flows that carry SQL to be run later.

use crate::db::password_guard::{check, protected_in, shipped, Protected};
use serde_json::Value;

/// What is protected now: read per call, since an environment's lookup can
/// change between two.
fn protected() -> Vec<Protected> {
    match crate::autorun::store::shared_root() {
        Some(root) => protected_in(&root),
        None => vec![shipped()],
    }
}

/// `check` against what is protected now.
pub(crate) fn refuse<'a>(statements: impl IntoIterator<Item = &'a str>) -> Result<(), (u16, String)> {
    let protected = protected();
    statements.into_iter().try_for_each(|sql| check(sql, &protected)).map_err(|why| (400, why))
}

/// The refusal for a POST to an Auto Test or API template route whose body
/// holds such SQL. A body that is not JSON is left to its route to refuse.
pub(crate) fn refuse_body(method: &str, path: &str, body: &str) -> Option<(u16, String)> {
    let templates = path.starts_with("/api-template");
    if method != "POST" || !(templates || path.starts_with("/autorun-")) {
        return None;
    }
    let body: Value = serde_json::from_str(body).ok()?;
    walk(&body, templates, &protected()).err().map(|why| (400, why))
}

/// Every string under `sql` (and, for a template route, a flow stage's
/// `check`), at any depth, through JSON sent as a string.
fn walk(value: &Value, templates: bool, protected: &[Protected]) -> Result<(), String> {
    match value {
        Value::Object(map) => map.iter().try_for_each(|(key, inner)| {
            if let Value::String(sql) = inner {
                if key == "sql" || (templates && key == "check") {
                    check(sql, protected)?;
                }
            }
            walk(inner, templates, protected)
        }),
        Value::Array(items) => items.iter().try_for_each(|inner| walk(inner, templates, protected)),
        Value::String(text) if text.trim_start().starts_with(['{', '[']) => match serde_json::from_str::<Value>(text) {
            Ok(inner) => walk(&inner, templates, protected),
            Err(_) => Ok(()),
        },
        _ => Ok(()),
    }
}
