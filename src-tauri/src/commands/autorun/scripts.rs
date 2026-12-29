//! Saved scripts, suspected defects, flaky marks, bugs, the run plan and its order.

use crate::autorun::store;
use crate::autorun::case_change::{CaseNow, WrittenFor};
use crate::autorun::CaseScript;
use super::*;
use crate::commands::run_environment::change_shown;

#[tauri::command(async)]
#[specta::specta]
pub fn auto_run_load_script(
    app: tauri::AppHandle,
    case_id: i32,
) -> Result<Option<CaseScript>, String> {
    store::load_script(&root(&app)?, case_id)
}

/// Every listed case's script in one call - what the Auto Test screen asks
/// for when it opens. Off the main thread, as every read here is: the
/// window stays responsive while hundreds of files are read.
#[tauri::command(async)]
#[specta::specta]
pub fn auto_run_load_scripts(app: tauri::AppHandle, case_ids: Vec<i32>) -> Result<Vec<store::ScriptLookup>, String> {
    Ok(store::load_scripts(&root(&app)?, &case_ids))
}

#[tauri::command]
#[specta::specta]
pub fn auto_run_save_script(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    script: CaseScript,
    // Not `case`: that is a reserved word in the generated TypeScript.
    test_case: Option<CaseNow>,
    environment: String,
) -> Result<(), String> {
    let root = root(&app)?;
    change_shown(&root, &environment, || {
        save_script_from_editor_for(&root, &organization, &project, script, test_case.as_ref())
    })
}

/// Said by a save or an import that names no organization or project.
pub const NO_PROJECT: &str = "choose an organization and a project first - scripts follow that project's rules";

/// Whether a script may open pages by address is the project's own rule,
/// read from a file found by organization and project. With either blank
/// that file is one no project has, which reads as "allowed" - so a save
/// with no project would skip the rule instead of applying it.
pub(super) fn require_project(organization: &str, project: &str) -> Result<(), String> {
    if organization.trim().is_empty() || project.trim().is_empty() {
        return Err(NO_PROJECT.to_string());
    }
    Ok(())
}

/// The pure half of [`auto_run_save_script`], so a test can reach it
/// without an `AppHandle`.
pub fn save_script_from_editor(
    root: &std::path::Path,
    organization: &str,
    project: &str,
    script: CaseScript,
) -> Result<(), String> {
    save_script_from_editor_for(root, organization, project, script, None)
}

/// [`save_script_from_editor`] with the test case the editor showed, which
/// the saved script is then written for.
pub fn save_script_from_editor_for(
    root: &std::path::Path,
    organization: &str,
    project: &str,
    mut script: CaseScript,
    case: Option<&CaseNow>,
) -> Result<(), String> {
    require_project(organization, project)?;
    // A person saving from the editor is a fresh start for the assistant's
    // repair count, whatever the editor happened to send - and the reason
    // for the last one is no longer relevant once a person has looked.
    script.repairs = 0;
    script.last_repair = None;
    script.precondition_repairs = Vec::new();
    // The editor owns what it shows: the steps, title, account, area, Must
    // not save, preconditions and the shared-state marks. Everything else
    // is the stored script's, whatever the editor sent - so a setting the
    // editor has no control for survives a save from it, and a stale
    // editor can never write an old value back. Spelt out field by field,
    // so a new field cannot be added without saying whose it is.
    let stored = store::load_script(root, script.case_id)?.unwrap_or_else(|| CaseScript {
        case_id: script.case_id,
        title: String::new(),
        account: None,
        area: None,
        steps: Vec::new(),
        repairs: 0,
        last_repair: None,
        suspected_defect: None,
        no_save: false,
        preconditions: Vec::new(),
        precondition_repairs: Vec::new(),
        needs_records: Vec::new(),
        setup: None,
        changes: Vec::new(),
        needs_unchanged: Vec::new(),
        needs_state: Default::default(),
        saved_at: None,
        fail_on_unexpected_dialog: false,
        page_errors: None,
        ignore_page_errors: Vec::new(),
        organization: None,
        project: None,
        checked: false,
        checks: 0,
        given_up: Vec::new(),
        unfired_guards: Vec::new(),
        cleared_defect: None,
        flaky: None,
        cleanup: Vec::new(),
        written_for: None,
    });
    let CaseScript {
        // The editor's own.
        case_id: _,
        title: _,
        account: _,
        area: _,
        steps: _,
        no_save: _,
        preconditions: _,
        needs_records: _,
        changes: _,
        needs_unchanged: _,
        needs_state: _,
        // Reset above: a person's save starts the repair count afresh.
        repairs: _,
        last_repair: _,
        precondition_repairs: _,
        // The store keeps the mark on disk whatever a save sends
        // (`store::save_scripts_atomically`).
        suspected_defect: _,
        // Every save stamps its own time, and its project and whether it
        // was checked, below. The stored one dates a script with no hashes.
        saved_at,
        organization: _,
        project: _,
        checked: _,
        // Stamped below: the person's save is the acceptance of what was given up.
        checks: _,
        given_up: _,
        // Kept by the store like the mark.
        cleared_defect: _,
        // Kept by the store like the mark.
        flaky: _,
        // The stored script's, for the entries a guard of the editor's script still earns.
        unfired_guards,
        // The stored script's. Only the assistant writes a setup, so the
        // webview can never change a fixture or write an old one back.
        setup,
        // The stored script's, unless the editor sent none: a person can
        // remove an opt-in here and never add one (only the assistant, or an
        // import, writes it).
        cleanup,
        fail_on_unexpected_dialog,
        page_errors,
        ignore_page_errors,
        // What the editor showed, or else the stored script's.
        written_for,
    } = stored;
    script.written_for = case
        .filter(|c| c.id == script.case_id)
        .map(|c| WrittenFor::of(c, crate::applog::iso_stamp()))
        .or(written_for)
        .or_else(|| saved_at.map(WrittenFor::unread));
    // The store stamps the time itself, and must not read one the webview sent.
    script.saved_at = None;
    script.setup = setup;
    script.cleanup = if script.cleanup.is_empty() { Vec::new() } else { cleanup };
    script.unfired_guards = unfired_guards
        .into_iter()
        .filter(|e| script.steps.iter().any(|s| crate::autorun::seen_check::guard_entries(s).contains(e)))
        .collect();
    script.fail_on_unexpected_dialog = fail_on_unexpected_dialog;
    script.page_errors = page_errors;
    script.ignore_page_errors = ignore_page_errors;
    // The editor's save runs no seen check, so its locators vouch for
    // nothing (`seen_check::vouches`), whatever an earlier save did.
    script.organization = Some(organization.trim().to_string());
    script.project = Some(project.trim().to_string());
    script.checked = false;
    // The person's save is the accepted path: it stamps the checks it leaves
    // and accepts whatever an assistant gave up.
    script.checks = crate::autorun::case_values::check_count(&script) as u32;
    script.given_up = Vec::new();
    // The project's rules - no address while that is switched off, only
    // recorded areas - the same ones the import and the assistant's save
    // apply.
    crate::autorun::nav::check_project_rules(root, organization, project, std::slice::from_ref(&script))?;
    // Through the same helper the bundle paths use, as a bundle of one:
    // the script editor is a THIRD way in, and a case id of 0 or an empty
    // step list refused from a file but accepted from the editor would be
    // a rule that depends on which door you came through.
    let case_id = script.case_id;
    store::save_scripts_atomically(root, std::slice::from_ref(&script)).map_err(|e| e.to_string())?;
    // The person's save is the acceptance of a script that waited for a
    // rewritten case: the case runs again. Said in the log when the file
    // cannot be written; the save itself is down.
    let waiting = crate::autorun::divergences::load(root, organization, project)
        .map(|l| l.iter().any(|d| d.case_id == case_id && d.status == crate::autorun::divergences::DivergenceStatus::AwaitingRepair))
        .unwrap_or(false);
    if waiting {
        let now = crate::autorun::sessions::now_ms();
        match crate::autorun::divergences::update(root, organization, project, |list| {
            Ok(crate::autorun::divergences::close_for_editor_save(list, case_id, now))
        }) {
            Ok(steps) => {
                for step in steps {
                    crate::applog::info(format!(
                        "Auto Test: case {case_id} saved in the script editor; its divergence at step {step} is closed"
                    ));
                }
            }
            Err(e) => crate::applog::warn(format!(
                "Auto Test: case {case_id} saved in the script editor, but its divergence could not be closed: {e}"
            )),
        }
    }
    Ok(())
}

/// A person's Clear on a case's suspected-defect mark: they have looked and
/// decided it is not, or no longer, the application's fault. Removes the
/// mark and nothing else - the script's actions and repair count stay.
#[tauri::command]
#[specta::specta]
pub fn auto_run_clear_suspected_defect(app: tauri::AppHandle, case_id: i32, environment: String) -> Result<(), String> {
    let root = root(&app)?;
    change_shown(&root, &environment, || clear_suspected_defect(&root, case_id))
}

/// The pure half of [`auto_run_clear_suspected_defect`], so a test can
/// reach it without an `AppHandle`. A case with no mark is left as it is.
pub fn clear_suspected_defect(root: &std::path::Path, case_id: i32) -> Result<(), String> {
    if store::clear_suspected_defect_any(root, case_id)? {
        crate::applog::info(format!("Auto Test: the suspected defect on case {case_id} was cleared from the app"));
    }
    Ok(())
}

/// The cases that passed and failed within their recent runs on one environment (`autorun::flaky`), read
/// from the run files on this machine, each with whether the person has marked it flaky.
#[tauri::command(async)]
#[specta::specta]
pub fn auto_run_flaky_cases(app: tauri::AppHandle) -> Vec<crate::autorun::flaky::FlakyCase> {
    match root(&app) {
        Ok(r) => flaky_cases_at(&r),
        Err(_) => vec![],
    }
}

/// The pure half of [`auto_run_flaky_cases`].
pub fn flaky_cases_at(root: &std::path::Path) -> Vec<crate::autorun::flaky::FlakyCase> {
    crate::autorun::flaky::flaky_cases_with_marks(
        &store::list_runs(root),
        crate::autorun::flaky::FLAKY_WINDOW,
        &store::flaky_marked(root),
    )
}

/// The ids of every case whose script carries the person's flaky mark: what the run summaries read to count
/// a failure as flaky.
#[tauri::command(async)]
#[specta::specta]
pub fn auto_run_flaky_marks(app: tauri::AppHandle) -> Vec<i32> {
    match root(&app) {
        Ok(r) => store::flaky_marked(&r),
        Err(_) => vec![],
    }
}

/// A person's Flaky toggle on a case: marks or clears it on the case's script. Changes nothing that is
/// published to Azure DevOps.
#[tauri::command(async)]
#[specta::specta]
pub fn auto_run_set_flaky(app: tauri::AppHandle, case_id: i32, flaky: bool, environment: String) -> Result<(), String> {
    let root = root(&app)?;
    change_shown(&root, &environment, || set_flaky(&root, case_id, flaky))
}

/// The pure half of [`auto_run_set_flaky`].
pub fn set_flaky(root: &std::path::Path, case_id: i32, flaky: bool) -> Result<(), String> {
    let mark = flaky.then(|| crate::autorun::FlakyMark { marked_at: crate::autorun::sessions::now_ms().to_string() });
    store::set_flaky(root, case_id, mark)?;
    crate::applog::info(format!(
        "Auto Test: case {case_id} was {} flaky from the app",
        if flaky { "marked" } else { "unmarked as" }
    ));
    Ok(())
}

/// A bug just filed from a run's review for one of its cases, kept on the case's record
/// (`CaseRecord::bugs`) so the review and Past runs still show it once the review is closed.
/// Writes only the saved run on this machine: the bug itself was made in Azure DevOps by Raise
/// bug, and nothing more is sent. Filing the same bug twice records it once.
#[tauri::command(async)]
#[specta::specta]
pub fn auto_run_record_bug(
    app: tauri::AppHandle,
    run_id: String,
    case_id: i32,
    bug_id: i32,
    org: String,
    project: String,
) -> Result<(), String> {
    record_bug_at(&root(&app)?, &run_id, case_id, bug_id, &org, &project)
}

/// The pure half of [`auto_run_record_bug`]. A run that is gone, or does not hold the case, is an
/// error rather than a silent nothing: the bug was filed, and the person is told it was not kept.
pub fn record_bug_at(
    root: &std::path::Path,
    run_id: &str,
    case_id: i32,
    bug_id: i32,
    org: &str,
    project: &str,
) -> Result<(), String> {
    if bug_id <= 0 {
        return Err("that is not a bug number".to_string());
    }
    let mut run = store::load_run(root, run_id)?.ok_or_else(|| "this run is no longer on this machine".to_string())?;
    let case = run
        .cases
        .iter_mut()
        .find(|c| c.case_id == case_id)
        .ok_or_else(|| "this run does not hold that case".to_string())?;
    if case.bugs.iter().any(|b| b.id == bug_id) {
        return Ok(());
    }
    case.bugs.push(crate::autorun::CaseBug { id: bug_id, org: org.to_string(), project: project.to_string() });
    store::save_run_guarded(root, &run)
}

/// The plan for a selection, as the screen shows it: the order, the order
/// split into batches (`phases`) at each pause, and the pauses: one before
/// each batch after the first (settings to set, state to put back), and one
/// before Batch 1 when it needs settings. `counts` is `(this order's
/// pauses, the suggested order's pauses)`, only when Auto Test's own order
/// for the PBI needs more pauses than the suggestion. `saved` says whether
/// the PBI has an order of its own on this machine. Titles are the
/// screen's: it has the case list.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct PlanView {
    pub order: Vec<i32>,
    pub phases: Vec<Vec<i32>>,
    pub pauses: Vec<crate::autorun::plan::Pause>,
    pub counts: Option<(u32, u32)>,
    pub saved: bool,
}

/// The plan for the cases selected on the Auto Test tab, in list order.
/// Each case's marks come from its saved script; a case with no script
/// has none. Scripts and orders are kept by work item id, so the
/// organization and project name the selection's source and nothing more.
/// `preview_order` stands in for the saved order for this one call (the
/// Execution order dialog asks about a list the person has moved but not
/// saved); nothing is written.
#[tauri::command(async)]
#[specta::specta]
pub fn auto_run_plan(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    scope: crate::autorun::RunScope,
    case_ids: Vec<i32>,
    preview_order: Option<Vec<i32>>,
) -> Result<PlanView, String> {
    let _ = (organization, project);
    Ok(plan_at(&root(&app)?, scope, &case_ids, preview_order.as_deref()))
}

/// The pure half of [`auto_run_plan`], so a test can reach it without an
/// `AppHandle`. A script that cannot be read counts as no marks (and is
/// logged), so one bad file never stops the plan.
pub fn plan_at(root: &std::path::Path, scope: impl Into<crate::autorun::RunScope>, case_ids: &[i32], preview_order: Option<&[i32]>) -> PlanView {
    use crate::autorun::plan::{batches_for, needs_of, Marks, Needs};
    let selected: Vec<(i32, Marks, Needs)> = case_ids
        .iter()
        .map(|&id| match store::load_script(root, id) {
            Ok(Some(script)) => (id, Marks::of(&script), needs_of(&script)),
            Ok(None) => (id, Marks::default(), Needs::new()),
            Err(e) => {
                crate::applog::warn(format!("auto-run: case {id}'s script could not be read for the plan: {e}"));
                (id, Marks::default(), Needs::new())
            }
        })
        .collect();
    let saved = match preview_order {
        Some(p) => Some(p.to_vec()),
        None => store::load_order(root, scope),
    };
    let (plan, counts) = batches_for(&selected, saved.as_deref());
    PlanView {
        order: plan.order,
        phases: plan.batches,
        pauses: plan.pauses,
        counts: counts.map(|(a, b)| (a as u32, b as u32)),
        saved: preview_order.is_none() && saved.is_some(),
    }
}

/// Save Auto Test's own execution order for a PBI on this machine. Only
/// the cases given move: the rest of an order already saved keeps its
/// places (`store::merge_order`). Run Tests' order is separate and is not
/// changed.
#[tauri::command]
#[specta::specta]
pub fn auto_run_save_order(
    app: tauri::AppHandle,
    scope: crate::autorun::RunScope,
    case_ids: Vec<i32>,
    environment: String,
) -> Result<(), String> {
    // The dialog may order only the cases ticked now: the rest of the saved
    // order is kept.
    let root = root(&app)?;
    change_shown(&root, &environment, || store::save_order_merged(&root, scope, &case_ids))
}

/// "Use suggested order": forget the PBI's own order, so the suggested
/// order is used again.
#[tauri::command]
#[specta::specta]
pub fn auto_run_clear_order(app: tauri::AppHandle, scope: crate::autorun::RunScope, environment: String) -> Result<(), String> {
    let root = root(&app)?;
    change_shown(&root, &environment, || store::clear_order(&root, scope))
}
