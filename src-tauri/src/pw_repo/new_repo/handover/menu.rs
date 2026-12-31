//! The way to the screen, as the new repo's `test-data/navigation.json`
//! writes it: the side, the menu and module links, and the file's own key
//! when exactly one entry is that path. The file is data: it is read for its
//! labels and nothing in it is followed.

use crate::autorun::nav::ModulePath;
use crate::browser::locator::Target;
use serde_json::Value;
use std::path::Path;

const NAVIGATION: [&str; 2] = ["test-data", "navigation.json"];
const MAX_BYTES: u64 = 2 * 1024 * 1024;
const MAX_KEY: usize = 100;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Menu {
    /// "admin" or "self", as the repo names the sides; `None` when the area
    /// does not record one.
    pub side: Option<String>,
    /// The links, in the order clicked.
    pub links: Vec<String>,
    /// The repo's key for this path.
    pub key: Option<String>,
    /// That entry's `menuModuleId`, when it has one.
    pub module_id: Option<i64>,
}

/// The repo's word for the application's mode an area was recorded in.
fn side_of(mode: &str) -> Option<&'static str> {
    let plain: String = mode.chars().filter(char::is_ascii_alphabetic).map(|c| c.to_ascii_lowercase()).collect();
    match plain.as_str() {
        "admin" | "administrator" => Some("admin"),
        "self" | "selfservice" | "employeeselfservice" | "ess" => Some("self"),
        _ => None,
    }
}

/// What a click is called: its innermost link's name, else its text.
fn label(t: &Target) -> Option<String> {
    let links = t.links();
    let last = links.last()?;
    last.name.as_deref().or(last.text.as_deref()).map(str::trim).filter(|n| !n.is_empty()).map(str::to_string)
}

/// `area`'s way in, with the clone's key for it when it has exactly one.
pub fn of(clone: &Path, area: &ModulePath) -> Menu {
    let side = area.mode.as_deref().and_then(side_of);
    let labels: Vec<Option<String>> = area.clicks.iter().map(label).collect();
    let (key, module_id) = key_of(clone, side, &labels).map_or((None, None), |(k, id)| (Some(k), id));
    let links = area.clicks.iter().zip(&labels).map(|(t, l)| l.clone().unwrap_or_else(|| t.describe())).collect();
    Menu { side: side.map(str::to_string), links, key, module_id }
}

/// The file's text, only when neither it nor its folder is a link and it is
/// not too large to be what it says it is.
fn read(clone: &Path) -> Option<Value> {
    let folder = clone.join(NAVIGATION[0]);
    if !std::fs::symlink_metadata(&folder).ok()?.is_dir() {
        return None;
    }
    let file = folder.join(NAVIGATION[1]);
    let meta = std::fs::symlink_metadata(&file).ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return None;
    }
    let text = std::fs::read_to_string(file).ok()?;
    serde_json::from_str(text.strip_prefix('\u{feff}').unwrap_or(&text)).ok()
}

fn labels_of(entry: &Value, field: &str) -> Vec<String> {
    entry[field].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

fn key_of(clone: &Path, side: Option<&str>, clicked: &[Option<String>]) -> Option<(String, Option<i64>)> {
    let file = read(clone)?;
    let mut matching = file["entries"].as_object()?.iter().filter(|(_, entry)| {
        let theirs = entry["side"].as_str().and_then(side_of);
        if side.is_some() && theirs.is_some() && side != theirs {
            return false;
        }
        let mut path = labels_of(entry, "menu");
        path.extend(labels_of(entry, "moduleNav"));
        if path.is_empty() || path.len() > clicked.len() {
            return false;
        }
        path.iter().zip(&clicked[clicked.len() - path.len()..]).all(|(want, got)| {
            got.as_deref().is_some_and(|got| got.trim().to_lowercase() == want.trim().to_lowercase())
        })
    });
    let (key, entry) = matching.next()?;
    let plain = key.len() <= MAX_KEY && key.chars().all(|c| c.is_ascii_alphanumeric() || "-_/.".contains(c));
    (matching.next().is_none() && plain).then(|| (key.clone(), entry["menuModuleId"].as_i64()))
}
