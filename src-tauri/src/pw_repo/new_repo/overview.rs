//! The new repo's overview: how many specs each module has, how many
//! environments there are, and what stops the tab working. Read only.

use super::environments;
use crate::pw_repo::kind::{self, RepoKind};
use crate::pw_repo::runner;
use crate::pw_repo::structure::HealthIssue;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;

/// How many folders under `tests/specs/` name a module: app, side, module.
const MODULE_DEPTH: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ModuleSpecs {
    /// `<app>/<side>/<module>`; fewer for a spec kept higher up.
    pub path: Vec<String>,
    pub specs: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct NewRepoOverview {
    /// Sorted by path.
    pub modules: Vec<ModuleSpecs>,
    /// Every spec file under `tests/specs/`.
    pub specs: u32,
    pub environments: u32,
    pub health: Vec<HealthIssue>,
}

/// The overview of the repo at `root`, with `chosen_env` the environment the
/// app is set to (empty for none). A folder that is no longer the new repo,
/// on another branch say, is an error that says what to do.
pub fn read(root: &Path, chosen_env: &str, node_found: bool) -> Result<NewRepoOverview, String> {
    if kind::detect(root)? != RepoKind::New {
        return Err(kind::NEITHER.to_string());
    }
    let specs_dir = root.join("tests/specs");
    let mut files = Vec::new();
    runner::files_under(&specs_dir, ".spec.ts", &mut files);
    let mut modules: BTreeMap<Vec<String>, u32> = BTreeMap::new();
    for file in &files {
        let Ok(rel) = file.strip_prefix(&specs_dir) else { continue };
        let mut path: Vec<String> = rel.iter().map(|p| p.to_string_lossy().to_string()).collect();
        path.pop();
        path.truncate(MODULE_DEPTH);
        if !path.is_empty() {
            *modules.entry(path).or_default() += 1;
        }
    }
    let mut health = Vec::new();
    if !root.join("node_modules").is_dir() {
        health.push(HealthIssue::NoNodeModules);
    }
    if !node_found {
        health.push(HealthIssue::NoNode);
    }
    if environments::ready(root, chosen_env).is_err() {
        health.push(HealthIssue::NoEnvironment);
    }
    Ok(NewRepoOverview {
        modules: modules.into_iter().map(|(path, specs)| ModuleSpecs { path, specs }).collect(),
        specs: files.len() as u32,
        environments: environments::list(root).len() as u32,
        health,
    })
}
