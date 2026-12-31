//! Where each case stands in the new repo: its script here, the tests the
//! repo has for it (`found`) and what was handed over (`record`).

use super::record::{self, HandedOver, Record};
use super::fingerprint::{self, Loaded};
use super::found::{self, CaseTests};
use super::{prepare, prompts, write};
use crate::autorun::nav;
use crate::autorun::recipe::{self, SignInRecipe};
use crate::autorun::{accounts, store, CaseScript};
use crate::pw_export::handover::{step_effects, EffectKind};
use crate::pw_export::translate::{checks_not_in_code, RawSpecInput};
use crate::pw_repo::sync::Parts;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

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

/// Whether the script is this organisation's and project's.
pub fn ours(script: &CaseScript, org: &str, project: &str) -> bool {
    let same = |a: &Option<String>, b: &str| a.as_deref().is_some_and(|a| a.trim().eq_ignore_ascii_case(b.trim()));
    same(&script.project, project) && (script.organization.is_none() || same(&script.organization, org))
}

/// What the rows are judged against, read once.
struct Project {
    loaded: Loaded,
    recipe: Option<SignInRecipe>,
    accounts: BTreeSet<String>,
}

/// The project's files every fingerprint and row reads. One that cannot be
/// read is said of the project, not of whichever case is asked about.
pub(super) fn load_project(root: &Path, org: &str, project: &str) -> Result<Loaded, String> {
    fingerprint::load(root, org, project).map_err(unreadable)
}

/// `what` names the file for the person; the reason can name a path, so
/// neither it nor the log carries it.
pub(super) fn unreadable(what: &str) -> String {
    crate::applog::warn(format!("pw-repo: the project's {what} could not be read for the new repo"));
    format!("The project's {what} could not be read.")
}

fn project_of(root: &Path, org: &str, project: &str) -> Result<Project, String> {
    let mut keys = BTreeSet::new();
    let lost = |_| unreadable("test accounts");
    for env in crate::environments::load_or_init(root, None).map_err(lost)?.environments {
        let saved = accounts::load_accounts_for(root, &env.id).map_err(lost)?;
        keys.extend(saved.into_iter().map(|a| a.key.trim().to_lowercase()));
    }
    Ok(Project {
        loaded: load_project(root, org, project)?,
        recipe: recipe::load_effective_recipe_if_any(root, org, project).map_err(|_| unreadable("sign-in"))?,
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

fn scripted(saved: &CaseScript, known: &Project) -> Scripted {
    let title = saved.title.clone();
    let expanded = known.loaded.expand(saved);
    let print = known.loaded.fingerprint(saved, &expanded);
    let now = Some((fingerprint::short(&print), print.parts));
    let Ok(script) = expanded else {
        return Scripted { now, ..unusable(title, BAD_COMPONENT) };
    };
    let named = saved.area.as_deref().map(str::trim).filter(|a| !a.is_empty());
    let account = saved.account.as_deref().map(str::trim).filter(|a| !a.is_empty());
    let problem = if named.is_some_and(|a| nav::find_area(&known.loaded.nav, a).is_none()) {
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

/// Why the script is behind, `held` saying of each stale test whether it
/// holds the line that was handed over.
fn behind(handed: Option<&HandedOver>, parts: &Parts, held: bool) -> NewSyncState {
    let why = match handed {
        Some(h) if held => changed_parts(&h.fingerprint.parts, parts),
        _ => CHANGED.to_string(),
    };
    NewSyncState::ScriptChanged { why }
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
    let now = script.and_then(|s| s.now.as_ref());
    if tests.tagged.is_empty() {
        // Named by the coverage record alone: only a line that is this case's says anything.
        let recorded = handed.map(|h| (h.short(), h.previous.as_ref()));
        return match now {
            Some((now, _)) if tests.named.contains(now) => NewSyncState::UpToDate,
            Some((_, parts)) if recorded.as_ref().is_some_and(|(s, p)| {
                tests.named.contains(s) || p.is_some_and(|p| tests.named.contains(p))
            }) => behind(handed, parts, recorded.is_some_and(|(s, _)| tests.named.contains(&s))),
            _ => NewSyncState::NotLinked,
        };
    }
    // A test of several cases with fewer lines than cases, none of them one
    // this case was ever given, has no line for this case.
    let mine = [
        now.map(|(short, _)| short.clone()),
        handed.map(HandedOver::short),
        handed.and_then(|h| h.previous.clone()),
    ];
    let tagged: Vec<&[String]> = tests
        .tagged
        .iter()
        .map(|(lines, cases)| {
            let others = *cases > 1 && lines.len() < *cases && !mine.iter().flatten().any(|m| lines.contains(m));
            if others { &[] } else { lines.as_slice() }
        })
        .collect();
    if tagged.iter().all(|lines| lines.is_empty()) {
        return NewSyncState::NotLinked;
    }
    let Some(script) = script else {
        return NewSyncState::NoScript;
    };
    let Some((now, parts)) = &script.now else {
        return NewSyncState::ScriptChanged { why: CHANGED.to_string() };
    };
    // A test of several cases is current for this one when any line is its own.
    let stale: Vec<&[String]> = tagged.into_iter().filter(|lines| !lines.contains(now)).collect();
    if stale.is_empty() {
        return NewSyncState::UpToDate;
    }
    if stale.iter().any(|lines| lines.is_empty()) {
        return NewSyncState::ScriptChanged { why: NO_LINE.to_string() };
    }
    let held = handed.is_some_and(|h| stale.iter().all(|lines| lines.contains(&h.short())));
    behind(handed, parts, held)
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
    let tests = found::tests_of(clone);
    let mut rows = Vec::with_capacity(ids.len());
    for id in ids {
        let script = scripts
            .get(&id)
            .map(|s| scripted(s, &known))
            .or_else(|| unreadable.contains(&id).then(|| unusable(String::new(), BAD_SCRIPT)));
        let rec = handed.cases.get(&id);
        let found = tests.get(&id);
        let file_there = write::own_file_there(clone, id);
        let state = state_of(found, script.as_ref(), rec, file_there);
        let now = script.as_ref().and_then(|s| s.now.as_ref()).map(|(short, _)| short.as_str());
        // The file on disk must itself hold the line of now.
        let current = rec.zip(now).is_some_and(|(r, now)| r.short() == now && write::file_holds(clone, id, now));
        let prompt = match (&state, now) {
            (NewSyncState::HandedOver, Some(now)) if current => Some(prompts::new_test(id, now)),
            (NewSyncState::ScriptChanged { .. } | NewSyncState::NotLinked, Some(now)) if current => {
                Some(prompts::update_from(id, now, rec.and_then(|r| r.previous.as_deref())))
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
