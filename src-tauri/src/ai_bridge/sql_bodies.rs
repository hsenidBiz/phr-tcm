//! The SQL inside what an assistant sends the bridge, held to
//! `db::password_guard`: `db_query` asks `refuse` for its own statements, and
//! the router asks `refuse_body` for the scripts, components, setups and
//! flows that carry SQL to be run later.

use crate::db::password_guard::{check, protected_in, shipped, Protected, ENVIRONMENTS_UNREADABLE_FOR_SQL};
use serde_json::Value;
use std::path::Path;

/// What is protected under `root`. An environments file that cannot be read
/// refuses: which columns hold the passwords cannot be told.
pub(crate) fn protected_at(root: &Path) -> Result<Vec<Protected>, (u16, String)> {
    protected_in(root).map_err(|e| {
        crate::applog::warn(format!("the password columns could not be read: {e}"));
        (409, ENVIRONMENTS_UNREADABLE_FOR_SQL.to_string())
    })
}

/// Read per call, since an environment's lookup can change between two.
fn check_all<'a>(statements: impl IntoIterator<Item = &'a str>) -> Result<(), (u16, String)> {
    let protected = match crate::autorun::store::shared_root() {
        Some(root) => protected_at(&root)?,
        None => vec![shipped()],
    };
    statements.into_iter().try_for_each(|sql| check(sql, &protected)).map_err(|why| (400, why))
}

/// `db_query`'s own statements.
pub(crate) fn refuse<'a>(statements: impl IntoIterator<Item = &'a str>) -> Result<(), (u16, String)> {
    check_all(statements)
}

/// The refusal for a POST whose body holds SQL the app will run: `sql` on an
/// Auto Test route, a stage's `check` on the flow save. No other template
/// route reads SQL, and a product request body may use either word. A body
/// that is not JSON is left to its route to refuse.
pub(crate) fn refuse_body(method: &str, path: &str, body: &str) -> Option<(u16, String)> {
    let key = match path {
        "/api-template-flow-save" => "check",
        p if p.starts_with("/autorun-") => "sql",
        _ => return None,
    };
    if method != "POST" {
        return None;
    }
    let body: Value = serde_json::from_str(body).ok()?;
    let mut statements = Vec::new();
    collect(&body, key, &mut statements);
    if statements.is_empty() {
        return None;
    }
    check_all(statements.iter().map(String::as_str)).err()
}

/// Every string under `key`, at any depth, through JSON sent as a string.
fn collect(value: &Value, key: &str, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (name, inner) in map {
                if let (true, Value::String(sql)) = (name == key, inner) {
                    out.push(sql.clone());
                }
                collect(inner, key, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|inner| collect(inner, key, out)),
        Value::String(text) if text.trim_start().starts_with(['{', '[']) => {
            if let Ok(inner) = serde_json::from_str::<Value>(text) {
                collect(&inner, key, out);
            }
        }
        _ => {}
    }
}
