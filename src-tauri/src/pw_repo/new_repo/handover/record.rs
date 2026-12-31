//! Which cases were handed over to the new repo, one small file per clone and
//! project beside the old repo's Sync records. It keeps the fingerprint's
//! parts, so a changed script can say what changed. Not a cache.

use super::fingerprint;
use crate::autorun::recipe;
use crate::pw_repo::sync::{self, Fingerprint};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandedOver {
    pub title: String,
    pub fingerprint: Fingerprint,
    /// UTC "YYYY-MM-DDTHH:MM:SSZ".
    pub prepared_at: String,
    /// The line of the Prepare before this script's, when there was one: what
    /// a test still holds until it is updated.
    #[serde(default)]
    pub previous: Option<String>,
}

impl HandedOver {
    /// The fingerprint as a test's comment holds it.
    pub fn short(&self) -> String {
        fingerprint::short(&self.fingerprint)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    #[serde(default)]
    pub cases: BTreeMap<i32, HandedOver>,
}

/// `<dir>/new-<clone-hash>-<project>.json`.
pub fn path(dir: &Path, clone: &str, org: &str, project: &str) -> PathBuf {
    dir.join(format!("new-{}-{}.json", sync::clone_key(clone), recipe::project_slug(org, project)))
}

/// The record at `path`; none yet is an empty one, and one that cannot be
/// parsed is moved aside (`sync::load`).
pub fn load(path: &Path) -> Result<Record, String> {
    sync::load_json(path)
}

/// Records `cases` as just prepared, keeping every other case's entry.
pub fn add(path: &Path, cases: Vec<(i32, HandedOver)>) -> Result<(), String> {
    let _held = sync::RECORDING.lock().unwrap_or_else(|e| e.into_inner());
    let mut record = load(path)?;
    record.cases.extend(cases);
    sync::save(path, &record)
}
