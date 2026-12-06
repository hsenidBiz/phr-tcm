//! A watched step, and the assistant's replay to a step.

use crate::autorun::slots::SlotNo;
use crate::autorun::store;
use crate::autorun::StepScript;
use crate::browser::actions::ActionOutcome;
use tauri::Manager;
use super::*;

/// What a supervised step answers: one outcome per action, the tab the
/// step ran in when that was not `main` (`runner::InRun::tab`), and the
/// browser dialog it met, if any (`runner::InRun::dialog`).
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct StepRun {
    pub outcomes: Vec<ActionOutcome>,
    pub tab: Option<String>,
    pub dialog: Option<crate::autorun::StepDialog>,
    /// How many page errors a `"page_errors": "flag"` script counted in the
    /// step (`runner::InRun::page_errors_seen`).
    pub page_errors_seen: u32,
}

/// Run one step's actions in order and report every outcome. Actions after
/// an ordinary failure still run: the watcher learns more from "the click
/// worked, the check did not" than from a run that stops at the first red.
/// A failed `sign_in` is the exception - see `autorun::runner::run_step`,
/// which does the actual work; this command is just the IPC-facing shell
/// around it.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_step(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    case_id: i32,
    step: StepScript,
    db_read_access: bool,
) -> Result<StepRun, String> {
    let root = root(&app)?;
    // The case's script is not deleted while it is run step by step: noted
    // before anything reads it, and kept by the browser below.
    let replaying = store::replaying(case_id);
    // The step's fixture values: shared drafts' current outputs, and what
    // the case's setup gave at its start. The step the pane holds is never
    // changed; a value still missing refuses the step with its sentence.
    let step = crate::autorun::setup::resolve_step(&root, &organization, &project, case_id, &step)?;
    let mut slot = SESSION.lock().await;
    // A discovery's browser is the assistant's: a step would act behind its
    // back, and could lift a mapping run's save guard (`guard_supervised`).
    // One that has gone is let go rather than refused for.
    if slot.as_ref().is_some_and(|s| s.discovery.is_some()) {
        let_go_if_gone(&mut slot).await;
    }
    crate::ai_bridge::refuse_while_discovering(&mut slot)?;
    let session = slot.as_mut().ok_or_else(describe_session_error)?;
    // A browser the person runs a step in is theirs from now on, and no
    // replay carries on from where it stood.
    session.make_persons().await?;
    session.replay_stand = None;
    hold_stepped_run(&mut session.stepping, replaying);
    note_session_use();
    // Another case's tabs do not carry over into this one.
    // The saved script's own choices about dialogs nobody expected and the
    // page's own errors, and which of its steps comes first.
    let saved = crate::autorun::store::load_script(&root, case_id).ok().flatten();
    let first_step = saved.as_ref().and_then(|s| s.steps.iter().map(|s| s.step_number).min()) == Some(step.step_number);
    if first_step || session.tabs_case != Some(case_id) {
        session.noted.forget(&session.cdp);
    }
    // Every step a place of its own. The pane holds the records, so what an
    // earlier step's action caused late is said only in a failure's words.
    session.noted.step = session.noted.step.wrapping_add(1);
    session.noted.take_late();
    // The area the case is in: its script's, unless a `return_to_area` of
    // an earlier step took it elsewhere.
    session.noted.in_case(saved.as_ref().and_then(|s| s.area.as_deref()));
    crate::autorun::runner::supervised_step_begins(&mut session.cdp, &mut session.tabs_case, case_id, first_step).await;
    guard_supervised(session, &root, &organization, &project, case_id, true).await?;
    // A watched run makes no trip of its own: a bare `return_to_area` builds
    // the case's route from its saved script, and one that names an area
    // that area's route - each only when the step has one.
    use crate::autorun::runner::{area_route, area_routes, named_areas, AreaRoute};
    let wants_area = step.actions.iter().flat_map(|a| a.each()).any(|a| {
        matches!(a, crate::browser::actions::Action::ReturnToArea { .. }) && a.area_named().is_none()
    });
    let resolved = if wants_area { Some(area_route(&root, &organization, &project, case_id)) } else { None };
    let area = match &resolved {
        Some(Ok(r)) => AreaRoute::To(r),
        Some(Err(why)) => AreaRoute::Unknown(why),
        None => AreaRoute::Unknown(crate::autorun::runner::NEEDS_SCRIPT_AREA),
    };
    let areas = area_routes(&root, &organization, &project, &named_areas(&step.actions));
    // The database a step's `expect_database` asks: the active environment's,
    // looked at only when the step has one.
    let secrets = std::sync::Arc::clone(&app.state::<crate::db::DbSecrets>().0);
    let step_db = crate::autorun::preconditions::for_actions(
        step.actions.iter(),
        db_read_access,
        &root,
        Some(secrets.as_ref()),
    );
    let mut run = crate::autorun::runner::InRun {
        db: step_db.as_ref().map(|p| p.source()).unwrap_or_default(),
        areas: Some(&areas),
        fail_on_unexpected_dialog: saved.as_ref().is_some_and(|s| s.fail_on_unexpected_dialog),
        page_errors: saved.as_ref().and_then(|s| s.page_errors),
        ignore_page_errors: saved.map(|s| s.ignore_page_errors).unwrap_or_default(),
        noted: Some(&mut session.noted),
        ..Default::default()
    };
    let outcomes = crate::autorun::runner::run_step_in_run(
        &mut session.cdp,
        &root,
        &organization,
        &project,
        &step,
        &crate::browser::timing::Timing::supervised(),
        &mut session.account,
        &mut session.lease,
        None,
        area,
        &mut run,
    )
    .await?;
    let (tab, dialog, page_errors_seen) = (run.tab.take(), run.dialog.take(), run.page_errors_seen);
    drop(run);
    // A step that failed teaches the application's rules, with what came
    // late for the step before and the earlier action its failure line
    // names (`runner::remember_failed_step`).
    if outcomes.iter().any(|o| !o.ok) {
        let late = session.noted.take_late();
        let answers = session.noted.with_earlier(&late);
        crate::autorun::runner::remember_failed_step(
            &root,
            &organization,
            &project,
            &step,
            &outcomes,
            &answers,
            session.noted.area(),
            case_id,
        );
    }
    Ok(StepRun { outcomes, tab, dialog, page_errors_seen })
}

/// Replay case `case_id`'s saved steps 1 to `step` - 1 in the supervised
/// browser and stop before `step` (`autorun::replay_to`), for the person's
/// Replay to step button. The browser open is used; with none, the one last
/// chosen is opened first, as Open browser opens it. One replay at a time.
/// The pane hears `AutorunReplayProgress` before each step. Refusals and
/// the end come back as the `ReplayEnd` with its sentence, which the pane
/// shows as it is; `Err` is a browser that would not open.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_replay_to_step(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    case_id: i32,
    step: i32,
    db_read_access: bool,
) -> Result<crate::autorun::replay_to::ReplayAnswer, String> {
    let db_read_access = crate::autorun::preconditions::read_access(db_read_access);
    let req = crate::autorun::replay_to::ReplayRequest { case_id, step, db_read_access };
    // The person's own replay, as their own step: it may lift an earlier
    // case's guard. The tabs its steps ran in go to the pane beside them.
    let (end, tabs, _, _, _, _, _) = replay_supervised(&app, SlotNo::MAIN, &organization, &project, req, ReplayBy::Person, None).await?;
    // The clean-up named as such: noted by this replay's steps.
    let cleanup = crate::autorun::replay_to::cleanup_at();
    Ok(crate::autorun::replay_to::ReplayAnswer::with_tabs(end, tabs, cleanup))
}

/// Who asked for a replay to a step, which decides two rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayBy {
    /// The person's Replay to step button.
    Person,
    /// The assistant's `replay_autorun_to_step` (`ai_bridge`'s
    /// `/autorun-replay`).
    Assistant,
}

impl ReplayBy {
    /// `guard_for_case`'s `may_lift`, for a guard `owner` holds: the
    /// person's replay may lift a no-save guard held for another case; the
    /// assistant's may switch one on, and lifts only one a call of its own
    /// left (`GuardOwner::Call`) - never the person's, nor a no_save
    /// discovery's.
    pub fn may_lift(self, owner: Option<&GuardOwner>) -> bool {
        match self {
            ReplayBy::Person => true,
            ReplayBy::Assistant => matches!(owner, None | Some(GuardOwner::Call { .. })),
        }
    }

    /// Who a guard this replay puts on for case `case_id` belongs to.
    pub fn owns_as(self, case_id: i32) -> GuardOwner {
        match self {
            ReplayBy::Person => GuardOwner::Person,
            ReplayBy::Assistant => GuardOwner::Call { case_id: Some(case_id) },
        }
    }

    /// Whether a discovery holding the browser is ended first rather than
    /// refusing: only for the assistant, whose own discovery it is. The
    /// person's button is greyed while one runs, and refused if pressed.
    pub fn ends_discovery(self) -> bool {
        self == ReplayBy::Assistant
    }

    /// Who a browser this replay opens is marked as opened by.
    pub fn opens_as(self) -> OpenedBy {
        match self {
            ReplayBy::Person => OpenedBy::Person,
            ReplayBy::Assistant => OpenedBy::Assistant,
        }
    }
}
