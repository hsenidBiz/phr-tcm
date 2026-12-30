//! The new repo's tree: `npx playwright test --list`, kept under
//! `tests/specs/`, per environment (the repo leaves out tests of other
//! releases).
//!
//! No `--project` is given, so a test that only the settings project
//! (`sys-param`) runs is listed too, shown as one that cannot be run from
//! here. The setup stages, the clean-up and the other browsers are left out.

use super::running::Starter;
use super::{environments, flight, reports};
use crate::cache::{self, keys};
use crate::pw_repo::ask::Ask;
use crate::pw_repo::process::Sink;
use crate::pw_repo::runner::{self, ListedTest, NotRunnable, Spec, TestTree};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The one project a run of the new repo uses.
pub const PROJECT: &str = "chromium";
/// The project of the tests that change the environment or sign in.
const SETTINGS_PROJECT: &str = "sys-param";
/// The specs folder under the config's `testDir`, as Playwright names files.
pub(super) const SPECS: &str = "specs/";

/// One test, gathered from every project's entry of it.
struct Gathered {
    spec: Spec,
    projects: HashSet<String>,
    tags: Vec<String>,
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
            out.push(Gathered { spec: spec.clone(), projects: HashSet::new(), tags: vec![] });
            out.len() - 1
        });
        let test = &mut out[i];
        test.projects.extend(spec.tests.iter().map(|(p, _)| p.clone()));
        for tag in spec.tags {
            if !test.tags.contains(&tag) {
                test.tags.push(tag);
            }
        }
    }
    out
}

/// The case ids of the `tc-<digits>` tags, in order, each once; never 0.
fn case_ids(tags: &[String]) -> Vec<i32> {
    let mut out = Vec::new();
    for tag in tags {
        let Some(digits) = tag.strip_prefix("tc-").filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())) else {
            continue;
        };
        if let Ok(id) = digits.parse() {
            // 0 is no case's number.
            if id > 0 && !out.contains(&id) {
                out.push(id);
            }
        }
    }
    out
}

/// The listing `json` as environment `env`'s tree, with each test's result in
/// that environment's newest report.
pub fn build(clone: &Path, env: &str, json: &Value) -> TestTree {
    let (last_report, results) = reports::last_results(clone, env);
    let mut tests = Vec::new();
    for Gathered { spec, projects, tags } in gather(json) {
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
    TestTree { tests, projects, last_report, load_errors: runner::load_errors(clone, json) }
}

/// What decides what `--list` returns in environment `env`: every spec under
/// `tests/`, the config, the files directly in `specs/` (the releases) and the
/// environment's `profile.json`, each by path, size and modified time.
pub fn fingerprint(clone: &Path, env: &str) -> String {
    print_with(clone, Some(clone.join("profiles").join(env).join("profile.json")))
}

/// `fingerprint` without any environment's profile: what the specs look
/// watches.
pub fn repo_fingerprint(clone: &Path) -> String {
    print_with(clone, None)
}

fn print_with(clone: &Path, profile: Option<PathBuf>) -> String {
    let mut files = Vec::new();
    runner::files_under(&clone.join("tests"), ".spec.ts", &mut files);
    files.extend(std::fs::read_dir(clone.join("specs")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()));
    files.push(clone.join("playwright.config.ts"));
    files.extend(profile);
    let mut parts: Vec<String> = files.iter().map(|f| runner::stamp(f, clone)).collect();
    parts.sort();
    parts.join("\n")
}

/// Environment `env`'s tests: the kept listing unless `refresh`, else a new
/// one. Kept as the current repo's is (`runner::list`), one per environment.
/// A `refresh` forgets the environment's listing of every release too, so it
/// is made again when coverage next needs it.
pub fn list(clone: &Path, env: &str, refresh: bool, ask: Option<&Ask>, show: &Sink, launch: Starter) -> Result<TestTree, String> {
    let at = clone.to_string_lossy();
    if refresh {
        let every = keys::pw_new_list_all(&at, env);
        flight::spoil(&every);
        cache::forget(&every);
    }
    listed(clone, env, &keys::pw_new_list(&at, env), refresh, Keep::Always, vec![], ask, show, launch)
}

/// Environment `env`'s tests of every release, the ones it leaves out
/// included: for coverage. Kept under a key of its own, and only when every
/// test loaded: nothing but a Refresh would remake a broken one.
pub fn list_every_release(clone: &Path, env: &str, ask: Option<&Ask>, show: &Sink, launch: Starter) -> Result<TestTree, String> {
    let key = keys::pw_new_list_all(&clone.to_string_lossy(), env);
    let extra = vec![("RELEASE".to_string(), OsString::from("all"))];
    listed(clone, env, &key, false, Keep::OnlyWhole, extra, ask, show, launch)
}

/// Which new listings are kept.
#[derive(Clone, Copy, PartialEq)]
enum Keep {
    /// The Runner shows what did not load beside the tree.
    Always,
    /// Not one with load errors.
    OnlyWhole,
}

fn listed(
    clone: &Path,
    env: &str,
    key: &str,
    refresh: bool,
    keep: Keep,
    extra: Vec<(String, OsString)>,
    ask: Option<&Ask>,
    show: &Sink,
    launch: Starter,
) -> Result<TestTree, String> {
    environments::ready(clone, env)?;
    let print = runner::fingerprint_hash(&fingerprint(clone, env));
    let kept = || if refresh { None } else { runner::kept_for(key, &[&print]) };
    let raw = match kept() {
        Some(v) => v,
        None => flight::one_at_a_time(key, &print, refresh, ask, show, kept, |show, keeper| {
            let start = |args: &[String]| launch(args, extra.clone()).map(|l| l.for_ask(ask));
            let full = runner::parse_list_stdout(&runner::capture(&runner::list_args(&[]), show, &start)?)?;
            let whole = keep == Keep::Always || runner::load_errors(clone, &full).is_empty();
            let stored = whole.then(|| keeper(&|| runner::keep_listing(key, print.clone(), &full))).flatten();
            Ok(stored.unwrap_or_else(|| Arc::new(full)))
        })?,
    };
    Ok(build(clone, env, &raw))
}
