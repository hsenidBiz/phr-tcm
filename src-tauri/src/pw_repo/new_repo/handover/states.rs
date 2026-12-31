//! Where each case stands in the new repo: its script here, the tests the
//! repo has for it (`lines`, and its own coverage record) and what was handed
//! over (`record`).

use super::record::{self, HandedOver, Record};
use super::{fingerprint, lines, prepare, prompts};
use crate::autorun::nav::{self, NavFile};
use crate::autorun::recipe::{self, SignInRecipe};
use crate::autorun::{accounts, store, CaseScript};
use crate::pw_export::export::load_expanded_named;
use crate::pw_export::handover::{step_effects, EffectKind};
use crate::pw_export::translate::{checks_not_in_code, RawSpecInput};
use crate::pw_repo::new_repo::coverage;
use crate::pw_repo::sync::Parts;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

pub const BAD_SCRIPT: &str = "Its script could not be read. Open it in Auto Test.";
pub const BAD_COMPONENT: &str = "Its script uses a component that cannot be expanded. Open it in Auto Test.";
pub const GONE_AREA: &str = "Its area is no longer recorded in Auto Test, so the file gets no menu path.";
pub const GONE_ACCOUNT: &str = "Its account is not saved in Auto Test, so the file only has the account's key.";
pub const NO_LINE: &str = "one of its tests has no TCM script line";
pub const CHANGED: &str = "the script changed";

/// Where a case stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "kind")]
pub enum NewSyncState {
    /// A script, and no test.
    NotInRepo,
    /// Prepared, and no test yet.
    HandedOver,
    /// Every test of it was written from the script as it is now.
    UpToDate,
    /// The script changed since; `why` says what.
    ScriptChanged { why: String },
    /// The repo has a test that does not say it came from TCM.
    NotLinked,
    /// There is no script to compare or to prepare.
    NoScript,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct NewSyncRow {
    pub case_id: i32,
    pub title: String,
    pub state: NewSyncState,
    /// When it was last prepared, UTC.
    pub prepared_at: Option<String>,
    pub has_script: bool,
    /// A hand-over file can be made for it.
    pub can_prepare: bool,
    /// Why not, or what the file will lack.
    pub problem: Option<String>,
    pub notes: Vec<String>,
    /// For Claude Code, when the hand-over file there is current.
    pub prompt: Option<String>,
    /// The spec files that have a test of it, from the repo's root.
    pub files: Vec<String>,
}

/// The tests the repo has for one case.
#[derive(Debug, Clone, Default)]
pub struct CaseTests {
    /// The `TCM script:` line of each tagged test.
    pub lines: Vec<Option<String>>,
    /// Test files, from the repo's root; a coverage record alone names them
    /// too, for a tag built when the test runs.
    pub files: BTreeSet<String>,
    pub title: String,
}

/// Every case that has a test: the tags of `tests/specs`, and the repo's
/// coverage record. A record that cannot be read is logged and left out.
pub fn tests_of(clone: &Path) -> BTreeMap<i32, CaseTests> {
    let mut out: BTreeMap<i32, CaseTests> = BTreeMap::new();
    for (file, tests) in lines::read(clone) {
        for test in tests.iter() {
            for id in &test.ids {
                let case = out.entry(*id).or_default();
                case.lines.push(test.line.clone());
                case.files.insert(file.clone());
            }
        }
    }
    let never = |_: &[String], _| Err(String::new());
    // Its own failure is logged; the tags stand without it.
    let sink: crate::pw_repo::process::Sink = Arc::new(|_| {});
    if let Ok(found) = coverage::read(clone, None, false, None, &sink, &never) {
        for case in found.cases.into_iter().chain(found.unrecorded) {
            if case.tests.is_empty() {
                continue;
            }
            let entry = out.entry(case.id).or_default();
            entry.files.extend(case.tests.iter().map(|t| format!("tests/{}", t.file)));
            entry.title = case.title;
        }
    }
    out
}

/// Whether the script is this organisation's and project's.
pub fn ours(script: &CaseScript, org: &str, project: &str) -> bool {
    let same = |a: &Option<String>, b: &str| a.as_deref().is_some_and(|a| a.trim().eq_ignore_ascii_case(b.trim()));
    same(&script.project, project) && (script.organization.is_none() || same(&script.organization, org))
}

/// What the rows are judged against, read once.
struct Project {
    nav: NavFile,
    recipe: Option<SignInRecipe>,
    accounts: BTreeSet<String>,
}

fn project_of(root: &Path, org: &str, project: &str) -> Result<Project, String> {
    const UNREADABLE: &str = "The project's Auto Test files could not be read.";
    let failed = |_| {
        crate::applog::warn("pw-repo: Auto Test's project files could not be read for Sync");
        UNREADABLE.to_string()
    };
    let mut keys = BTreeSet::new();
    for env in crate::environments::load_or_init(root, None).map_err(failed)?.environments {
        let saved = accounts::load_accounts_for(root, &env.id).map_err(failed)?;
        keys.extend(saved.into_iter().map(|a| a.key.trim().to_lowercase()));
    }
    Ok(Project {
        nav: nav::load_nav(root, org, project).map_err(failed)?,
        recipe: recipe::load_effective_recipe_if_any(root, org, project).map_err(failed)?,
        accounts: keys,
    })
}

/// What a script says about its row.
struct Scripted {
    title: String,
    /// The fingerprint a test's line would hold now.
    now: Option<(String, Parts)>,
    can_prepare: bool,
    problem: Option<String>,
    notes: Vec<String>,
}

fn unusable(title: String, problem: &str) -> Scripted {
    Scripted { title, now: None, can_prepare: false, problem: Some(problem.to_string()), notes: Vec::new() }
}

fn scripted(root: &Path, org: &str, project: &str, id: i32, saved: &CaseScript, known: &Project) -> Scripted {
    let title = saved.title.clone();
    let now = match fingerprint::of(root, org, project, id) {
        Ok(Some(p)) => Some((fingerprint::short(&p), p.parts)),
        _ => return unusable(title, BAD_SCRIPT),
    };
    let Ok(Some((script, _))) = load_expanded_named(root, org, project, id, &[]) else {
        return Scripted { now, ..unusable(title, BAD_COMPONENT) };
    };
    let named = saved.area.as_deref().map(str::trim).filter(|a| !a.is_empty());
    let account = saved.account.as_deref().map(str::trim).filter(|a| !a.is_empty());
    let problem = if named.is_some_and(|a| nav::find_area(&known.nav, a).is_none()) {
        Some(GONE_AREA)
    } else if account.is_some_and(|a| !known.accounts.contains(&a.to_lowercase())) {
        Some(GONE_ACCOUNT)
    } else {
        None
    };
    Scripted { title, now, can_prepare: true, problem: problem.map(str::to_string), notes: notes(&script, known) }
}

fn notes(script: &CaseScript, known: &Project) -> Vec<String> {
    let mut out = Vec::new();
    let mut publishes: Vec<i32> =
        step_effects(script).iter().filter(|e| e.kind == EffectKind::Publish).map(|e| e.step).collect();
    publishes.dedup();
    out.extend(publishes.iter().map(|n| format!("Publishes in step {n}")));
    match script.needs_records.len() {
        0 => {}
        1 => out.push("Needs 1 record built first".to_string()),
        n => out.push(format!("Needs {n} records built first")),
    }
    let origins = known.recipe.as_ref().map(|r| r.origins()).unwrap_or_default();
    let checks = checks_not_in_code(&RawSpecInput {
        script,
        md_path: String::new(),
        feature_title: String::new(),
        after_sign_in: known.recipe.as_ref().map(|r| r.after_sign_in.as_slice()).unwrap_or_default(),
        area_clicks: &[],
        area_clicks_by_name: &BTreeMap::new(),
        step_texts: &BTreeMap::new(),
        origins: &origins,
        fixme: None,
    });
    match checks {
        0 => {}
        1 => out.push("1 check has no Playwright form".to_string()),
        n => out.push(format!("{n} checks have no Playwright form")),
    }
    if let Some(d) = &script.suspected_defect {
        out.push(format!("Known product defect in step {}", d.step_number));
    }
    out
}

/// Which parts of the script differ from what was handed over.
fn changed_parts(was: &Parts, now: &Parts) -> String {
    let parts = [
        ("title", &was.title, &now.title),
        ("steps", &was.steps, &now.steps),
        ("area", &was.area, &now.area),
        ("account", &was.account, &now.account),
        ("notes", &was.handover, &now.handover),
    ];
    let what: Vec<&str> = parts.iter().filter(|(_, was, now)| was != now).map(|(name, ..)| *name).collect();
    if what.is_empty() {
        CHANGED.to_string()
    } else {
        format!("changed: {}", what.join(", "))
    }
}

/// The first state that fits.
fn state_of(
    tests: Option<&CaseTests>,
    script: Option<&Scripted>,
    handed: Option<&HandedOver>,
    file_there: bool,
) -> NewSyncState {
    let Some(tests) = tests else {
        return match (script, handed) {
            (None, _) => NewSyncState::NoScript,
            (Some(_), Some(_)) if file_there => NewSyncState::HandedOver,
            (Some(_), _) => NewSyncState::NotInRepo,
        };
    };
    if script.is_none() && handed.is_some() {
        return NewSyncState::NoScript;
    }
    if tests.lines.iter().all(Option::is_none) {
        return NewSyncState::NotLinked;
    }
    let Some(script) = script else {
        return NewSyncState::NoScript;
    };
    let Some((now, parts)) = &script.now else {
        return NewSyncState::ScriptChanged { why: CHANGED.to_string() };
    };
    if tests.lines.iter().all(|l| l.as_ref() == Some(now)) {
        return NewSyncState::UpToDate;
    }
    if tests.lines.iter().any(Option::is_none) {
        return NewSyncState::ScriptChanged { why: NO_LINE.to_string() };
    }
    let stale: BTreeSet<&String> = tests.lines.iter().flatten().filter(|l| *l != now).collect();
    let why = match handed {
        Some(h) if stale.iter().all(|l| **l == h.short()) => changed_parts(&h.fingerprint.parts, parts),
        _ => CHANGED.to_string(),
    };
    NewSyncState::ScriptChanged { why }
}

/// The rows of `case_ids`, or without them of every case that has a script of
/// this project or was handed over. `root` is Auto Test's store, `dir` the
/// records' folder, `clone` the new repo. Writes nothing but a corrupt
/// record moved aside.
pub fn states(
    root: &Path,
    dir: &Path,
    clone: &Path,
    org: &str,
    project: &str,
    case_ids: Option<&[i32]>,
) -> Result<Vec<NewSyncRow>, String> {
    prepare::check_repo(clone)?;
    let handed: Record = record::load(&record::path(dir, &clone.to_string_lossy(), org, project))?;
    let mut scripts: BTreeMap<i32, CaseScript> = store::list_scripts(root)
        .into_iter()
        .filter(|s| ours(s, org, project))
        .map(|s| (s.case_id, s))
        .collect();
    let ids: BTreeSet<i32> = match case_ids {
        Some(ids) => ids.iter().copied().collect(),
        None => scripts.keys().chain(handed.cases.keys()).copied().collect(),
    };
    // A script file that is there and cannot be read is a row that says so.
    let mut unreadable = BTreeSet::new();
    for id in &ids {
        if !scripts.contains_key(id) {
            match store::load_script(root, *id) {
                Ok(Some(s)) if ours(&s, org, project) => {
                    scripts.insert(*id, s);
                }
                Ok(_) => {}
                Err(_) => {
                    unreadable.insert(*id);
                }
            }
        }
    }
    let known = project_of(root, org, project)?;
    let tests = tests_of(clone);
    let mut rows = Vec::with_capacity(ids.len());
    for id in ids {
        let script = scripts
            .get(&id)
            .map(|s| scripted(root, org, project, id, s, &known))
            .or_else(|| unreadable.contains(&id).then(|| unusable(String::new(), BAD_SCRIPT)));
        let rec = handed.cases.get(&id);
        let found = tests.get(&id);
        let file_there = prepare::own_file_there(clone, id);
        let state = state_of(found, script.as_ref(), rec, file_there);
        let now = script.as_ref().and_then(|s| s.now.as_ref()).map(|(short, _)| short.as_str());
        let current = file_there && rec.zip(now).is_some_and(|(r, now)| r.short() == now);
        let prompt = match (&state, now) {
            (NewSyncState::HandedOver, Some(now)) if current => Some(prompts::new_test(id, now)),
            (NewSyncState::ScriptChanged { .. } | NewSyncState::NotLinked, Some(now)) if current => {
                Some(prompts::update(id, now))
            }
            _ => None,
        };
        let title = [
            script.as_ref().map(|s| s.title.as_str()),
            rec.map(|r| r.title.as_str()),
            found.map(|t| t.title.as_str()),
        ]
        .into_iter()
        .flatten()
        .find(|t| !t.is_empty())
        .unwrap_or_default()
        .to_string();
        rows.push(NewSyncRow {
            case_id: id,
            title,
            state,
            prepared_at: rec.map(|r| r.prepared_at.clone()),
            has_script: script.is_some(),
            can_prepare: script.as_ref().is_some_and(|s| s.can_prepare),
            problem: script.as_ref().and_then(|s| s.problem.clone()),
            notes: script.map(|s| s.notes).unwrap_or_default(),
            prompt,
            files: found.map(|t| t.files.iter().cloned().collect()).unwrap_or_default(),
        });
    }
    Ok(rows)
}
