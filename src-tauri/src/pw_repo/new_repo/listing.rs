//! The new repo's tree: `npx playwright test --list`, kept under
//! `tests/specs/`, per environment (the repo leaves out tests of other
//! releases).
//!
//! No `--project` is given, so a test that only the settings project
//! (`sys-param`) runs is listed too, shown as one that cannot be run from
//! here. The setup stages, the clean-up and the other browsers are left out.

use super::running::{plain, Starter};
use super::{environments, reports};
use crate::cache::keys;
use crate::pw_repo::process::Sink;
use crate::pw_repo::runner::{self, ListedTest, NotRunnable, Spec, TestTree};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// The one project a run of the new repo uses.
pub const PROJECT: &str = "chromium";
/// The project of the tests that change the environment or sign in.
const SETTINGS_PROJECT: &str = "sys-param";
/// The specs folder under the config's `testDir`, as Playwright names files.
pub(super) const SPECS: &str = "specs/";

/// A listing as the tab uses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub tree: TestTree,
    /// Playwright's ids of the tests `chromium` runs: what the last run's
    /// failures are matched against.
    pub spec_ids: Vec<String>,
}

/// One test, gathered from every project's entry of it.
struct Gathered {
    spec: Spec,
    projects: HashSet<String>,
    tags: Vec<String>,
    /// Playwright's ids of the `chromium` entries.
    chromium_ids: Vec<String>,
}

/// The entries of one file and title path in several projects are one test.
fn gather(json: &Value) -> Vec<Gathered> {
    let mut at: HashMap<(String, Vec<String>), usize> = HashMap::new();
    let mut out: Vec<Gathered> = Vec::new();
    for spec in runner::specs_of(json) {
        if !spec.file.starts_with(SPECS) {
            continue;
        }
        let i = *at.entry((spec.file.clone(), spec.title_path.clone())).or_insert_with(|| {
            out.push(Gathered { spec: spec.clone(), projects: HashSet::new(), tags: vec![], chromium_ids: vec![] });
            out.len() - 1
        });
        let test = &mut out[i];
        if spec.tests.iter().any(|(p, _)| p == PROJECT) {
            test.chromium_ids.push(spec.id.clone());
        }
        test.projects.extend(spec.tests.iter().map(|(p, _)| p.clone()));
        for tag in spec.tags {
            if !test.tags.contains(&tag) {
                test.tags.push(tag);
            }
        }
    }
    out
}

/// The case ids of the `tc-<digits>` tags, in order, each once.
fn case_ids(tags: &[String]) -> Vec<i32> {
    let mut out = Vec::new();
    for tag in tags {
        let Some(digits) = tag.strip_prefix("tc-").filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())) else {
            continue;
        };
        if let Ok(id) = digits.parse() {
            if !out.contains(&id) {
                out.push(id);
            }
        }
    }
    out
}

/// The listing `json` as environment `env`'s tree, with each test's result in
/// that environment's newest report.
pub fn build(clone: &Path, env: &str, json: &Value) -> Listing {
    let (last_report, results) = reports::last_results(clone, env);
    let mut spec_ids = Vec::new();
    let mut tests = Vec::new();
    for Gathered { spec, projects, tags, chromium_ids } in gather(json) {
        let not_runnable = if projects.contains(PROJECT) {
            None
        } else if !projects.contains(SETTINGS_PROJECT) {
            // Another browser only: not listed.
            continue;
        } else if tags.iter().any(|t| t == "sign-in") {
            Some(NotRunnable::SignInTest)
        } else {
            Some(NotRunnable::SettingsTest)
        };
        spec_ids.extend(chromium_ids);
        let mut path: Vec<String> = spec.file[SPECS.len()..].split('/').map(str::to_string).collect();
        let name = path.pop().unwrap_or_default();
        let id = runner::test_id(&spec.file, &spec.title_path);
        tests.push(ListedTest {
            last_result: results.get(&id).copied(),
            id,
            path,
            spec: name.strip_suffix(".spec.ts").unwrap_or(&name).to_string(),
            file: spec.file,
            title: spec.title,
            title_path: spec.title_path,
            line: spec.line,
            project: PROJECT.to_string(),
            ado_ids: case_ids(&tags),
            not_runnable,
        });
    }
    runner::sort_tree(&mut tests);
    let projects = if tests.is_empty() { vec![] } else { vec![PROJECT.to_string()] };
    Listing { tree: TestTree { tests, projects, last_report, load_errors: runner::load_errors(clone, json) }, spec_ids }
}

/// What decides what `--list` returns in environment `env`: every spec under
/// `tests/`, the config, the files directly in `specs/` (the releases) and the
/// environment's `profile.json`, each by path, size and modified time.
pub fn fingerprint(clone: &Path, env: &str) -> String {
    let mut files = Vec::new();
    runner::files_under(&clone.join("tests"), ".spec.ts", &mut files);
    files.extend(std::fs::read_dir(clone.join("specs")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()));
    files.push(clone.join("playwright.config.ts"));
    files.push(clone.join("profiles").join(env).join("profile.json"));
    let mut parts: Vec<String> = files.iter().map(|f| runner::stamp(f, clone)).collect();
    parts.sort();
    parts.join("\n")
}

/// Environment `env`'s tests: the kept listing unless `refresh`, else a new
/// one. Kept as the current repo's is (`runner::list`), one per environment.
pub fn list(clone: &Path, env: &str, refresh: bool, show: &Sink, launch: Starter) -> Result<Listing, String> {
    environments::ready(clone, env)?;
    let key = keys::pw_new_list(&clone.to_string_lossy(), env);
    let print = runner::fingerprint_hash(&fingerprint(clone, env));
    let raw = match if refresh { None } else { runner::kept_for(&key, &[&print]) } {
        Some(v) => v,
        None => {
            let full = runner::parse_list_stdout(&runner::capture(&runner::list_args(&[]), show, &plain(launch))?)?;
            runner::keep_listing(&key, print, &full)
        }
    };
    Ok(build(clone, env, &raw))
}
