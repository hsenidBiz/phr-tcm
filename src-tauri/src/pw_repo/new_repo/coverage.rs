//! Which test cases have an automated test in the new repo: its own record
//! (`test-cases/coverage-map.json`) beside what Playwright would run in the
//! chosen environment.
//!
//! The record is data from a file people can edit: an entry of another shape
//! is skipped and counted, never taken on trust. Titles are shown, never
//! logged.
//!
//! The record names a test's file under the repo's root (`tests/specs/…`);
//! it is answered as the Runner's tree names it (`specs/…`).

use super::listing;
use super::running::Starter;
use super::environments;
use crate::pw_repo::process::Sink;
use crate::pw_repo::runner::{ListedTest, TestTree};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::path::Path;

/// The record, relative to the repo.
const MAP_FILE: &str = "test-cases/coverage-map.json";
/// The only `schemaVersion` read.
const SCHEMA: u64 = 1;
/// The largest record read, in bytes (about twenty times today's).
pub const MAP_LIMIT: u64 = 32 * 1024 * 1024;

pub const MAP_MISSING: &str = "The repo has no coverage-map.json, so coverage is not shown. Switch it to the framework/restructure branch and pull.";
pub const MAP_UNREADABLE: &str = "The repo's coverage-map.json could not be read, so coverage is not shown. Check the file, or pull again.";
pub const MAP_NEWER: &str = "The repo's coverage-map.json is in a format this version of the app does not read. Update TCM.";
pub const MAP_TOO_LARGE: &str = "The repo's coverage-map.json is too large to read, so coverage is not shown.";
pub const NOT_LOADED: &str = "Playwright could not load the repo's tests, so which of them run here is not known. The Runner shows why.";

/// What the record says of a case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
pub enum CaseStatus {
    Automated,
    NotAutomated,
    /// Automated, and the case changed after its tests were recorded.
    ChangedSince,
}

/// Where a case's test is, for the chosen environment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
pub enum InEnvironment {
    /// It runs there.
    Yes,
    /// Only the list of every release has it.
    OtherRelease,
    /// Listed, but only as part of every other test.
    SettingsTest,
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct CaseTest {
    /// As `ListedTest::file` names it.
    pub file: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct CoverageCase {
    pub id: i32,
    pub title: String,
    /// The folders of its `moduleFile`; empty for an unrecorded case.
    pub module: Vec<String>,
    pub status: CaseStatus,
    /// Why it has no test, when the record says; else empty.
    pub blocked_reason: String,
    pub tests: Vec<CaseTest>,
    /// `None` without an environment.
    pub here: Option<InEnvironment>,
    /// The record and the environment's list disagree.
    pub out_of_date: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct Coverage {
    /// The record's cases, by number.
    pub cases: Vec<CoverageCase>,
    /// Cases that have a test and are not among `cases`, by number.
    pub unrecorded: Vec<CoverageCase>,
    /// Whether an environment's list was asked.
    pub listed: bool,
}

// ---- The record ---------------------------------------------------------------

struct Recorded {
    title: String,
    module: Vec<String>,
    status: CaseStatus,
    blocked_reason: String,
    tests: Vec<CaseTest>,
}

struct Record {
    cases: BTreeMap<i32, Recorded>,
    /// Tests of cases the record has no entry for, in the file's order.
    untracked: Vec<(i32, CaseTest)>,
}

fn text_of<'a>(entry: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    entry.get(key).and_then(Value::as_str)
}

/// A case number: digits only, above zero.
fn case_number(key: &str) -> Option<i32> {
    if !key.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    key.parse().ok().filter(|id| *id > 0)
}

fn test_of(value: &Value) -> Option<CaseTest> {
    let test = value.as_object()?;
    let file = text_of(test, "file")?.replace('\\', "/");
    let file = file.strip_prefix("tests/").unwrap_or(&file).to_string();
    Some(CaseTest { file, title: text_of(test, "title")?.to_string() })
}

fn recorded_of(value: &Value, skipped: &mut usize) -> Option<Recorded> {
    let case = value.as_object()?;
    let status = match text_of(case, "status")? {
        "Automated" => CaseStatus::Automated,
        "Not automated" => CaseStatus::NotAutomated,
        "Stale" => CaseStatus::ChangedSince,
        _ => return None,
    };
    let title = text_of(case, "title")?.to_string();
    let file = text_of(case, "moduleFile")?.replace('\\', "/");
    let mut module: Vec<String> = file.split('/').filter(|p| !p.is_empty()).map(str::to_string).collect();
    module.pop();
    let mut tests = Vec::new();
    for test in case.get("tests")?.as_array()? {
        match test_of(test) {
            Some(t) => tests.push(t),
            None => *skipped += 1,
        }
    }
    let blocked_reason = case
        .get("dev")
        .and_then(|d| d.get("blockedReason"))
        .and_then(Value::as_str)
        .filter(|_| status == CaseStatus::NotAutomated)
        .unwrap_or_default()
        .to_string();
    Some(Recorded { title, module, status, blocked_reason, tests })
}

fn parse(text: &str) -> Result<Record, String> {
    let unreadable = || MAP_UNREADABLE.to_string();
    let value = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).map_err(|e| {
        // The line and column only: the message can quote the file.
        crate::applog::warn(format!("pw-repo: coverage-map.json is not JSON at line {} column {}", e.line(), e.column()));
        unreadable()
    })?;
    let map = value.as_object().ok_or_else(unreadable)?;
    if map.get("schemaVersion").and_then(Value::as_u64) != Some(SCHEMA) {
        return Err(MAP_NEWER.to_string());
    }
    let entries = map.get("cases").and_then(Value::as_object).ok_or_else(unreadable)?;
    let others = match map.get("untracked") {
        None => &[][..],
        Some(v) => v.as_array().ok_or_else(unreadable)?.as_slice(),
    };
    let mut skipped = 0;
    let mut cases = BTreeMap::new();
    for (key, entry) in entries {
        match case_number(key).filter(|id| !cases.contains_key(id)).zip(recorded_of(entry, &mut skipped)) {
            Some((id, case)) => {
                cases.insert(id, case);
            }
            None => skipped += 1,
        }
    }
    let mut untracked = Vec::new();
    for entry in others {
        let id = entry.get("caseId").and_then(Value::as_i64).and_then(|id| i32::try_from(id).ok()).filter(|id| *id > 0);
        match id.zip(test_of(entry)) {
            Some(pair) => untracked.push(pair),
            None => skipped += 1,
        }
    }
    if skipped > 0 {
        crate::applog::warn(format!("pw-repo: {skipped} entries of coverage-map.json were skipped: not in the expected shape"));
    }
    Ok(Record { cases, untracked })
}

fn record(clone: &Path) -> Result<Record, String> {
    let failed = |e: std::io::Error| {
        crate::applog::warn(format!("pw-repo: coverage-map.json could not be read: {:?}", e.kind()));
        if e.kind() == std::io::ErrorKind::NotFound { MAP_MISSING } else { MAP_UNREADABLE }.to_string()
    };
    // One byte past the limit says it is too large; no more is read.
    let mut bytes = Vec::new();
    std::fs::File::open(clone.join(MAP_FILE))
        .and_then(|f| f.take(MAP_LIMIT + 1).read_to_end(&mut bytes))
        .map_err(failed)?;
    if bytes.len() as u64 > MAP_LIMIT {
        return Err(MAP_TOO_LARGE.to_string());
    }
    parse(&String::from_utf8_lossy(&bytes))
}

// ---- The environment's list ---------------------------------------------------

/// The tests of `tree` by each case number they carry, in the tree's order.
fn by_case(tree: &TestTree) -> HashMap<i32, Vec<&ListedTest>> {
    let mut out: HashMap<i32, Vec<&ListedTest>> = HashMap::new();
    for test in &tree.tests {
        for id in &test.ado_ids {
            out.entry(*id).or_default().push(test);
        }
    }
    out
}

/// A listing with nothing in it because the tests did not load says nothing.
fn loaded(tree: TestTree) -> Result<TestTree, String> {
    if tree.tests.is_empty() && !tree.load_errors.is_empty() {
        return Err(NOT_LOADED.to_string());
    }
    Ok(tree)
}

fn listed_test(test: &ListedTest) -> CaseTest {
    CaseTest { file: test.file.clone(), title: test.title.clone() }
}

/// What the lists answer: the environment's tests by case, and the case
/// numbers the list of every release has, when it had to be made.
struct Lists<'a> {
    here: HashMap<i32, Vec<&'a ListedTest>>,
    every: HashSet<i32>,
}

impl Lists<'_> {
    fn place(&self, id: i32, status: CaseStatus) -> InEnvironment {
        match self.here.get(&id) {
            Some(tests) if tests.iter().any(|t| t.not_runnable.is_none()) => InEnvironment::Yes,
            Some(_) => InEnvironment::SettingsTest,
            // A case recorded with no test is never looked for elsewhere, so
            // its answer does not depend on whether another case was.
            None if status != CaseStatus::NotAutomated && self.every.contains(&id) => InEnvironment::OtherRelease,
            None => InEnvironment::Missing,
        }
    }
}

fn case_of(id: i32, case: Recorded, lists: Option<&Lists>) -> CoverageCase {
    let Recorded { title, module, status, blocked_reason, mut tests } = case;
    let here = lists.map(|l| l.place(id, status));
    let listed = lists.and_then(|l| l.here.get(&id));
    let out_of_date = match status {
        CaseStatus::NotAutomated => listed.is_some(),
        _ => here == Some(InEnvironment::Missing),
    };
    if status == CaseStatus::NotAutomated {
        if let Some(listed) = listed {
            tests = listed.iter().map(|t| listed_test(t)).collect();
        }
    }
    CoverageCase { id, title, module, status, blocked_reason, tests, here, out_of_date }
}

/// The cases with a test and no entry among `recorded`: from the record's
/// `untracked` and from the environment's list, each with all its tests.
fn unrecorded(untracked: Vec<(i32, CaseTest)>, recorded: &BTreeMap<i32, Recorded>, lists: Option<&Lists>) -> Vec<CoverageCase> {
    let mut found: BTreeMap<i32, Vec<CaseTest>> = BTreeMap::new();
    let mut seen: HashSet<(i32, String, String)> = HashSet::new();
    let listed = lists.into_iter().flat_map(|l| l.here.iter()).flat_map(|(id, tests)| tests.iter().map(|t| (*id, listed_test(t))));
    for (id, test) in untracked.into_iter().chain(listed) {
        if !recorded.contains_key(&id) && seen.insert((id, test.file.clone(), test.title.clone())) {
            found.entry(id).or_default().push(test);
        }
    }
    found
        .into_iter()
        .map(|(id, tests)| {
            let title = tests.first().map(|t| t.title.clone()).unwrap_or_default();
            let case = Recorded { title, module: vec![], status: CaseStatus::Automated, blocked_reason: String::new(), tests };
            case_of(id, case, lists)
        })
        .collect()
}

/// Coverage of the repo at `clone`. Without `env`, the record alone and
/// nothing started. With one, its listing too, and the list of every release
/// only when a recorded test is not in it.
pub fn read(clone: &Path, env: Option<&str>, show: &Sink, launch: Starter) -> Result<Coverage, String> {
    let Record { cases, untracked } = record(clone)?;
    let here_tree = match env {
        Some(env) => {
            environments::ready(clone, env)?;
            Some((env, loaded(listing::list(clone, env, false, show, launch)?)?))
        }
        None => None,
    };
    let every_tree;
    let lists = match &here_tree {
        None => None,
        Some((env, tree)) => {
            let here = by_case(tree);
            let missing = cases
                .iter()
                .filter(|(_, c)| c.status != CaseStatus::NotAutomated)
                .map(|(id, _)| id)
                .chain(untracked.iter().map(|(id, _)| id))
                .any(|id| !here.contains_key(id));
            let every = if missing {
                every_tree = loaded(listing::list_every_release(clone, env, show, launch)?)?;
                every_tree.tests.iter().flat_map(|t| t.ado_ids.iter().copied()).collect()
            } else {
                HashSet::new()
            };
            Some(Lists { here, every })
        }
    };
    let unrecorded = unrecorded(untracked, &cases, lists.as_ref());
    let listed = lists.is_some();
    let cases = cases.into_iter().map(|(id, case)| case_of(id, case, lists.as_ref())).collect();
    Ok(Coverage { cases, unrecorded, listed })
}
