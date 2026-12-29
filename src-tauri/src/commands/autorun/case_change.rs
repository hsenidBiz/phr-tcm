//! Whether the test cases behind saved scripts changed since each was written
//! (`autorun::case_change`). Azure DevOps is only read here, and a read that
//! fails makes no claim: it blocks nothing.

use std::path::Path;
use std::time::Duration;

use futures::stream::{self, StreamExt};

use super::*;
use crate::ado::{AdoClient, READ_CONCURRENCY};
use crate::autorun::case_change::{self, CaseChange, CaseChanges, CaseNow, WrittenFor};
use crate::autorun::seen_check::legacy_scripts_count;
use crate::autorun::{store, CaseScript};
use crate::commands::run_environment::{change_shown, environment_shown};

/// How long a read the person or a run is waiting on may take.
const READ_WITHIN: Duration = Duration::from_secs(10);
/// How long one ask for the list's changes goes on reading older scripts.
const FILL_WITHIN: Duration = Duration::from_secs(10);

/// The case's saved script, unless it cannot be read or is not this
/// organization's (its work item ids would not be this one's). One saved
/// before scripts were stamped is this one's only when `legacy` says such
/// scripts count here (`seen_check::legacy_scripts_count`).
pub(crate) fn script_here(root: &Path, organization: &str, legacy: bool, case_id: i32) -> Option<CaseScript> {
    let script = store::load_script(root, case_id).ok().flatten()?;
    let here = match &script.organization {
        Some(o) => o.eq_ignore_ascii_case(organization.trim()),
        None => legacy,
    };
    here.then_some(script)
}

/// What a script written at `as_of` was written for: the case as it read
/// then, hashed. None when Azure DevOps has nothing for it then, or the read
/// fails or takes longer than [`READ_WITHIN`].
pub(crate) async fn written_as_of(
    client: &AdoClient,
    organization: &str,
    id: i32,
    as_of: String,
    preconditions_ref: Option<&str>,
) -> Option<WrittenFor> {
    let read = client.get_test_case_as_of(organization, id, &as_of, preconditions_ref);
    let why = match tokio::time::timeout(READ_WITHIN, read).await {
        Ok(Ok(then)) => {
            return then.map(|then| WrittenFor::of(&CaseNow::from_case(&then, preconditions_ref.is_some()), as_of))
        }
        Ok(Err(e)) => e.user_text(),
        Err(_) => "the read took too long".to_string(),
    };
    crate::applog::warn(format!("Auto Test: case {id} could not be read as of its script's save: {why}"));
    None
}

/// What changed in each case since its script was written, in the order
/// given. A script with no hashes yet is read once as of when it was written
/// and filled; signed out (`client` None), only what is known is compared.
pub async fn case_changes_at(
    client: Option<&AdoClient>,
    root: &Path,
    organization: &str,
    project: &str,
    cases: &[CaseNow],
    preconditions_ref: Option<&str>,
) -> CaseChanges {
    case_changes_within(client, root, organization, project, cases, preconditions_ref, FILL_WITHIN).await
}

/// [`case_changes_at`], reading older scripts for no longer than `within`.
pub async fn case_changes_within(
    client: Option<&AdoClient>,
    root: &Path,
    organization: &str,
    project: &str,
    cases: &[CaseNow],
    preconditions_ref: Option<&str>,
    within: Duration,
) -> CaseChanges {
    let legacy = legacy_scripts_count(root, organization, project);
    let mut more = false;
    let mut written: Vec<(&CaseNow, Option<WrittenFor>)> = Vec::new();
    let mut unread: Vec<(usize, i32, String)> = Vec::new();
    for case in cases {
        let Some(script) = script_here(root, organization, legacy, case.id) else { continue };
        let known = script.written_for.as_ref().is_some_and(|w| w.known().is_some());
        if !known {
            if let Some(as_of) = script.written_for.as_ref().map(|w| w.as_of.clone()).or(script.saved_at) {
                unread.push((written.len(), case.id, as_of));
            }
        }
        written.push((case, script.written_for));
    }
    if let Some(client) = client {
        // One read each, so a case that cannot be read costs only itself.
        let reads: Vec<_> = unread
            .into_iter()
            .map(|(at, id, as_of)| async move {
                (at, id, written_as_of(client, organization, id, as_of, preconditions_ref).await)
            })
            .collect();
        let mut left = reads.len();
        let mut filled_any = false;
        let deadline = tokio::time::Instant::now() + within;
        // Unordered, so a read that answered is not lost behind a slow one.
        let mut reads = stream::iter(reads).buffer_unordered(READ_CONCURRENCY);
        while let Ok(Some((at, id, filled))) = tokio::time::timeout_at(deadline, reads.next()).await {
            left -= 1;
            let Some(filled) = filled else { continue };
            // Refused once another environment is active.
            match store::set_written_for(root, id, filled.clone(), true) {
                Ok(true) => {
                    written[at].1 = Some(filled);
                    filled_any = true;
                }
                Ok(false) => {}
                Err(e) => crate::applog::warn(format!(
                    "Auto Test: case {id}'s script could not be told what it was written for: {e}"
                )),
            }
        }
        // Only when this pass filled something: reads that keep failing must
        // never be asked for round and round.
        more = left > 0 && filled_any;
    }
    let mut found = CaseChanges { more, ..Default::default() };
    for (case, w) in written {
        match w.filter(|w| w.known().is_some()) {
            Some(w) => found.changes.extend(case_change::change(&w, case)),
            None => found.unread.push(case.id),
        }
    }
    found
}

/// `change` with the old wording, read as of when the script was written and
/// shown only where it matches the stored hashes. A read that fails or takes
/// too long answers the change as it was.
pub async fn with_words_from_then(
    client: &AdoClient,
    organization: &str,
    written: &WrittenFor,
    change: CaseChange,
    preconditions_ref: Option<&str>,
) -> CaseChange {
    let read = client.get_test_case_as_of(organization, change.case_id, &written.as_of, preconditions_ref);
    match tokio::time::timeout(READ_WITHIN, read).await {
        Ok(Ok(Some(then))) => {
            let then = CaseNow::from_case(&then, preconditions_ref.is_some());
            case_change::with_old_words(change, written, &then)
        }
        _ => {
            crate::applog::warn(format!("Auto Test: the old wording of case {} could not be read", change.case_id));
            change
        }
    }
}

/// One case's change, with the old wording when it can be read.
pub async fn old_words_at(
    client: Option<&AdoClient>,
    root: &Path,
    organization: &str,
    project: &str,
    case: &CaseNow,
    preconditions_ref: Option<&str>,
) -> Option<CaseChange> {
    let legacy = legacy_scripts_count(root, organization, project);
    let written = script_here(root, organization, legacy, case.id)?.written_for?;
    let change = case_change::change(&written, case)?;
    Some(match client {
        Some(client) => with_words_from_then(client, organization, &written, change, preconditions_ref).await,
        None => change,
    })
}

/// The person's "Script still fits": the case as it was shown to them is what
/// the script is now written for.
pub fn still_fits_at(root: &Path, case: &CaseNow) -> Result<(), String> {
    let written = WrittenFor::of(case, crate::applog::iso_stamp());
    if store::load_script(root, case.id)?.is_none() {
        return Err(format!("case {} has no script on this machine", case.id));
    }
    store::set_written_for(root, case.id, written, false)?;
    crate::applog::info(format!("Auto Test: the script of case {} was kept as fitting its changed test case", case.id));
    Ok(())
}

/// Which of `case_ids` changed since their scripts were written, from one
/// read. Any failure, or a read over [`READ_WITHIN`], answers none.
pub async fn changed_cases_at(
    client: &AdoClient,
    root: &Path,
    organization: &str,
    project: &str,
    case_ids: &[i32],
    preconditions_ref: Option<&str>,
) -> Vec<i32> {
    let legacy = legacy_scripts_count(root, organization, project);
    let written: Vec<(i32, WrittenFor)> = case_ids
        .iter()
        .filter_map(|&id| Some((id, script_here(root, organization, legacy, id)?.written_for?)))
        .filter(|(_, w)| w.known().is_some())
        .collect();
    let ids: Vec<i32> = written.iter().map(|(id, _)| *id).collect();
    if ids.is_empty() {
        return Vec::new();
    }
    let read = client.get_test_cases_by_ids(organization, &ids, None, preconditions_ref);
    let cases = match tokio::time::timeout(READ_WITHIN, read).await {
        Ok(Ok(cases)) => cases,
        Ok(Err(e)) => {
            crate::applog::warn(format!("Auto Test: a run's cases could not be checked for changes: {}", e.user_text()));
            return Vec::new();
        }
        Err(_) => {
            crate::applog::warn("Auto Test: checking a run's cases for changes took too long");
            return Vec::new();
        }
    };
    written
        .into_iter()
        .filter(|(id, w)| {
            cases
                .iter()
                .find(|c| c.id == *id)
                .is_some_and(|c| case_change::change(w, &CaseNow::from_case(c, preconditions_ref.is_some())).is_some())
        })
        .map(|(id, _)| id)
        .collect()
}

/// A client for the signed-in person, or none when signed out or offline.
async fn client(app: &tauri::AppHandle) -> Option<AdoClient> {
    crate::state::get_fresh_token(app).await.ok().map(AdoClient::new)
}

/// What the case list shows as changed. Older scripts are filled on the way.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_case_changes(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    cases: Vec<CaseNow>,
    preconditions_ref: Option<String>,
    environment: String,
) -> Result<CaseChanges, String> {
    let root = root(&app)?;
    environment_shown(&root, &environment)?;
    let client = client(&app).await;
    let preconditions_ref = preconditions_ref.as_deref();
    Ok(case_changes_at(client.as_ref(), &root, &organization, &project, &cases, preconditions_ref).await)
}

/// One case's change with its old wording, asked for when a person opens it.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_case_old_words(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    // Not `case`: that is a reserved word in the generated TypeScript.
    test_case: CaseNow,
    preconditions_ref: Option<String>,
    environment: String,
) -> Result<Option<CaseChange>, String> {
    let root = root(&app)?;
    environment_shown(&root, &environment)?;
    let client = client(&app).await;
    let preconditions_ref = preconditions_ref.as_deref();
    Ok(old_words_at(client.as_ref(), &root, &organization, &project, &test_case, preconditions_ref).await)
}

#[tauri::command(async)]
#[specta::specta]
pub fn auto_run_case_still_fits(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    test_case: CaseNow,
    environment: String,
) -> Result<(), String> {
    let _ = (organization, project);
    let root = root(&app)?;
    change_shown(&root, &environment, || still_fits_at(&root, &test_case))
}

/// Which of a run's cases had changed when it started.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_changed_cases(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    case_ids: Vec<i32>,
    preconditions_ref: Option<String>,
    environment: String,
) -> Result<Vec<i32>, String> {
    let root = root(&app)?;
    environment_shown(&root, &environment)?;
    let Some(client) = client(&app).await else { return Ok(Vec::new()) };
    Ok(changed_cases_at(&client, &root, &organization, &project, &case_ids, preconditions_ref.as_deref()).await)
}
