//! The replay to a step (the person's command, and the supervised replay both callers share), and the stop command.

use crate::autorun::slots::SlotNo;
use crate::autorun::store;
use tauri::Manager;
use super::*;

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
    environment: String,
) -> Result<crate::autorun::replay_to::ReplayAnswer, String> {
    let db_read_access = crate::autorun::preconditions::read_access(db_read_access);
    let req = crate::autorun::replay_to::ReplayRequest { case_id, step, db_read_access };
    // The person's own replay, as their own step: it may lift an earlier
    // case's guard. The tabs its steps ran in go to the pane beside them.
    let (mut built, mut not_listed) = (Vec::new(), Vec::new());
    let replay = crate::autorun::closed_errors::collecting(replay_supervised(&app, SlotNo::MAIN, &organization, &project, req, ReplayBy::Person, None, Some(&environment), &mut built, &mut not_listed));
    let ((replayed, closed), said) = crate::autorun::area_learning::collecting(replay).await;
    let (end, tabs, _, _, _, _, _) = replayed?;
    // The clean-up named as such: noted by this replay's steps.
    let cleanup = crate::autorun::replay_to::cleanup_at();
    let answer = crate::autorun::replay_to::ReplayAnswer::with_tabs(end, tabs, cleanup);
    Ok(answer.with_built(built).with_not_listed(not_listed).with_closed_errors(closed).with_said(said))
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

/// A replay to a step in slot `n`'s supervised browser (the person's
/// callers pass `SlotNo::MAIN`), for the person's button and the assistant's
/// tool alike (`ai_bridge`'s `/autorun-replay`). One at a time in a slot;
/// refused before anything opens when the checks fail; the browser open is
/// used, else the one last chosen is opened. `by` decides
/// whether another case's guard may be lifted and whether a discovery
/// holding the browser is ended (under the same lock the replay then runs
/// under) or refused (`ReplayBy`); the third value is the discovery it
/// ended, if any. With the end come the tabs its steps ran in outside
/// `main` (`replay_to_traced`), and, last, what it made of a browser
/// already signed in as the case's account (`replay_to_traced`'s `reuse`).
/// `built` is filled with what the replay built before its case. `Err` is a
/// browser that would not open. `holder` is the assistant whose
/// call it is, if it is one: its binding of slot `n` is kept through ending a
/// discovery, letting a gone browser go and opening the browser the replay
/// uses, so no other assistant's call can take the slot in between. The
/// person's replay and the default caller pass none.
pub(crate) async fn replay_supervised(
    app: &tauri::AppHandle,
    n: SlotNo,
    organization: &str,
    project: &str,
    req: crate::autorun::replay_to::ReplayRequest,
    by: ReplayBy,
    holder: Option<&crate::autorun::agents::AgentKey>,
    set_up_in: Option<&str>,
    built: &mut Vec<String>,
    not_listed: &mut Vec<String>,
) -> Result<
    (
        crate::autorun::replay_to::ReplayEnd,
        Vec<crate::autorun::replay_to::ReplayedTab>,
        crate::ai_bridge::DiscoveryEnded,
        Option<crate::autorun::replay_to::LeftOpen>,
        crate::autorun::replay_to::ReplayFrom,
        crate::autorun::replay_to::Reuse,
        crate::autorun::overrides::Overrides,
    ),
    String,
> {
    use crate::ai_bridge::DiscoveryEnded;
    use crate::autorun::replay_to::{self, OneReplay, ReplayEnd, ReplayFrom};
    const BEGINNING: ReplayFrom = ReplayFrom::Beginning;
    // Whose it is: the replay tool's `stop` stops the assistant's only.
    let claimed = match by {
        ReplayBy::Assistant => OneReplay::claim_for_assistant_in(n),
        ReplayBy::Person => OneReplay::claim_in(n),
    };
    let _one = match claimed {
        Ok(one) => one,
        Err(why) => return Ok((ReplayEnd::Refused(why), Vec::new(), DiscoveryEnded::default(), None, BEGINNING, Default::default(), overrides_now_in(n))),
    };
    // Never beside a sign-in check, which signs accounts in in browsers of
    // its own: a replay in a browser already open is refused too.
    if let Some(going) = crate::autorun::sign_in_check::running_sentence() {
        return Ok((ReplayEnd::Refused(going), Vec::new(), DiscoveryEnded::default(), None, BEGINNING, Default::default(), overrides_now_in(n)));
    }
    let root = root(app)?;
    // Its script is not deleted while the replay goes: noted before the
    // check reads the script, so a delete is either done already (the
    // check finds no script) or refused.
    let _replaying = store::replaying(req.case_id);
    // Refused before anything opens.
    if let Err(why) = replay_to::check(&root, organization, project, &req) {
        return Ok((ReplayEnd::Refused(why), Vec::new(), DiscoveryEnded::default(), None, BEGINNING, Default::default(), overrides_now_in(n)));
    }
    let (case_id, step, db_read_access) = (req.case_id, req.step, req.db_read_access);
    let secrets = std::sync::Arc::clone(&app.state::<crate::db::DbSecrets>().0);
    let mut slot = session_slot(n).lock().await;
    let hold = holder.map(|key| crate::commands::autorun_slots::hold_binding(n, key));
    // A Close that took the lock first is respected: no browser is opened
    // again for a replay the person has already stopped.
    if let Some(stopped) = replay_to::stopped_before_opening(&replay_to::state(n).cancel) {
        return Ok((stopped, Vec::new(), DiscoveryEnded::default(), None, BEGINNING, Default::default(), overrides_now_in(n)));
    }
    // The person's replay is for the environment their pane was set up in;
    // the assistant's names none. Said as a refusal: nothing was opened.
    if let Some(Err(why)) = set_up_in.map(|env| crate::commands::run_environment::refuse_if_moved(&root, env)) {
        return Ok((ReplayEnd::Refused(why), Vec::new(), DiscoveryEnded::default(), None, BEGINNING, Default::default(), overrides_now_in(n)));
    }
    // A replay never runs beside a discovery. The person's is refused; the
    // assistant's ends its own discovery first, the way End discovery does,
    // still holding the lock it replays under, and replays in that same
    // browser, signed in as it was.
    // A held browser that has gone - a discovery's, or one an earlier replay
    // or the person left - is let go before anything is refused for it or
    // replayed in it (`open_if_none` then opens a new one).
    let_go_if_gone_in(n, &mut slot).await;
    let mut discovery = DiscoveryEnded::default();
    if by.ends_discovery() {
        discovery = crate::ai_bridge::end_discovery_for_replay(&mut slot, &root).await;
        if discovery.ended {
            publish_discovery_in(n, &slot);
        }
    } else if let Err(why) = crate::ai_bridge::refuse_while_discovering(&mut slot) {
        return Ok((ReplayEnd::Refused(why), Vec::new(), DiscoveryEnded::default(), None, BEGINNING, Default::default(), overrides_now_in(n)));
    }
    let had_browser = slot.is_some();
    if let Err(why) = open_if_none(app, &mut slot, n, by.opens_as()).await {
        return Err(crate::ai_bridge::after_ended_discovery(discovery.ended, &why));
    }
    if let Some(key) = holder {
        crate::commands::autorun_slots::bind_if_free(n, key);
    }
    // The hold covered the open only: a browser that closes during the
    // replay, or at its end, leaves the slot empty and unbound
    // (`close_session`), as it does for anyone else.
    drop(hold);
    // The panes hear of a browser this replay opened, and of the account
    // it leaves the browser signed in as, before the lock lets them in. Only
    // the person's browser is theirs to hear of (`emit_if_main`).
    if let Some(changed) = replay_to::opened_event(had_browser) {
        emit_if_main(n, app, changed);
    }
    let session = slot.as_mut().ok_or_else(describe_session_error)?;
    // The person's replay makes a browser already open theirs; the
    // assistant's leaves its mark as it was.
    if by == ReplayBy::Person {
        if let Err(why) = session.make_persons().await {
            let changed = session.overrides.clone();
            return Ok((ReplayEnd::Refused(why), Vec::new(), discovery, None, BEGINNING, Default::default(), changed));
        }
    }
    // Where it starts: the assistant's own browser, open and alive, that
    // its last replay of this case left before an earlier step, with
    // nothing used in it since, carries on from there; anything else
    // starts from the beginning, and so does a replay of the whole case,
    // which proves it from its first step. The stand is used up either way.
    note_session_use_in(n);
    let stand = session.replay_stand.take();
    // A watched run's last page change is not carried past a replay.
    session.noted.forget(&session.cdp);
    // The script as it is now, loaded once: what this replay runs, what
    // decides whether it carries on, and what its stand is stamped with.
    let saved = store::load_script(&root, case_id).ok().flatten();
    let mut not_carried: Option<String> = None;
    let from = match (by, had_browser, session.opened_by, &stand, &saved) {
        (ReplayBy::Assistant, true, OpenedBy::Assistant, Some(stand), Some(saved)) => {
            let (here, _) = crate::ai_bridge::current_page(&mut session.cdp).await;
            let now_ms = crate::autorun::sessions::now_ms();
            match replay_to::carry_from(Some(stand), saved, step, &here, now_ms) {
                // Not the same case's carry: another case's first steps,
                // when they are the same and left the page as it is.
                ReplayFrom::Beginning => {
                    let now = replay_to::page_state(&mut session.cdp).await;
                    let (from, why) = replay_to::carry_across_why(Some(stand), saved, step, &now, now_ms);
                    not_carried = why;
                    from
                }
                same_case => same_case,
            }
        }
        _ => BEGINNING,
    };
    let account_before = session.account.clone();
    // The replay starts the case afresh, closing every tab but `main`
    // first (`replay_to_checked`): the tabs left are this case's.
    session.tabs_case = Some(case_id);
    // A case's setup runs in a browser of its own, the one last chosen.
    // What the replay cleans performance cycles up with, for this slot: read
    // only when the case opted in, so a plain case costs nothing.
    replay_to::state(n).set_seeder(
        saved.as_ref().filter(|s| !s.cleanup.is_empty()).and_then(|_| crate::seeder::session::context_for_slot(n.index() as u16)),
    );
    let mut setup_browsers = crate::commands::autorun_replay::RealBrowsers::new(
        crate::browser::launch::Browser::from_name(&store::last_browser(&root)),
        false,
    );
    let mut tabs = Vec::new();
    let mut reuse = replay_to::Reuse::default();
    // Where the page stood after each case step this replay ran.
    let mut marks = replay_to::Marks::default();
    // The guard as its owner needs it, before anything runs: a no_save
    // discovery this replay ended keeps its guard on (`guard_before_replay`),
    // and whether this replay may lift a guard is decided by whose it is.
    let guard = guard_before_replay(
        &mut session.cdp,
        &mut session.guard_owner,
        discovery.no_save,
        by,
        &root,
        organization,
        project,
    )
    .await;
    // The place a carried-on replay's database checks are asked, looked at
    // only when the script may have one.
    let carry_db = saved
        .as_ref()
        .is_some_and(replay_to::may_check_database)
        .then(|| crate::autorun::preconditions::for_run(&root, Some(secrets.as_ref()), db_read_access));
    let carry_source = carry_db.as_ref().map(|p| p.source()).unwrap_or_default();
    let mut end = match (guard, from) {
        (Err(why), _) => ReplayEnd::Refused(why),
        (Ok(_), ReplayFrom::AlreadyThere) => ReplayEnd::Ready {
            case_id,
            step,
            notice: None,
            whole: saved.as_ref().and_then(|s| replay_to::whole_case(s, step)),
            cleanup: saved.as_ref().and_then(|s| replay_to::cleanup_ran(s, step)),
        },
        (Ok(_), ReplayFrom::CarriedOn(k)) => {
            replay_to::carry_on(
                &mut session.cdp,
                &root,
                organization,
                project,
                &req,
                k,
                &mut session.account,
                &mut session.lease,
                &mut session.guarded_case,
                &crate::browser::timing::Timing::supervised(),
                replay_to::state(n),
                |k, of| {
                    emit_if_main(n, app, crate::events::AutorunReplayProgress { case_id, step: k, of });
                },
                &mut tabs,
                replay_to::wrote_before(stand.as_ref(), k),
                &mut marks,
                &carry_source,
            )
            .await
        }
        (Ok(_), ReplayFrom::CarriedOnFrom { k, .. }) => {
            // The checkpoint it carries on from saved nothing.
            replay_to::carry_on(
                &mut session.cdp,
                &root,
                organization,
                project,
                &req,
                k + 1,
                &mut session.account,
                &mut session.lease,
                &mut session.guarded_case,
                &crate::browser::timing::Timing::supervised(),
                replay_to::state(n),
                |k, of| {
                    emit_if_main(n, app, crate::events::AutorunReplayProgress { case_id, step: k, of });
                },
                &mut tabs,
                false,
                &mut marks,
                &carry_source,
            )
            .await
        }
        (Ok(may_lift), ReplayFrom::Beginning) => {
            replay_to::replay_to_traced(
                &mut session.cdp,
                &mut setup_browsers,
                &root,
                organization,
                project,
                &req,
                &mut session.account,
                &mut session.lease,
                &mut session.guarded_case,
                may_lift,
                &crate::browser::timing::Timing::supervised(),
                replay_to::state(n),
                || crate::autorun::preconditions::for_run(&root, Some(secrets.as_ref()), db_read_access),
                |k, of| {
                    emit_if_main(n, app, crate::events::AutorunReplayProgress { case_id, step: k, of });
                },
                &mut tabs,
                &mut reuse,
                &mut marks,
            )
            .await
        }
    };
    // Read while the claim is held; a replay refused at it leaves this empty.
    *built = _one.built();
    *not_listed = _one.not_listed();
    // An assistant's replay that reached its step leaves its stand, for its
    // next replay of this case to carry on from; any other end leaves none.
    session.replay_stand = match (&end, &saved) {
        (ReplayEnd::Ready { .. }, Some(saved)) if by == ReplayBy::Assistant => {
            let (here, _) = crate::ai_bridge::current_page(&mut session.cdp).await;
            // What the old stand's checkpoints still hold, then this run's own.
            let mut checkpoints = replay_to::checkpoints_kept(from, stand.as_ref());
            checkpoints.append(&mut marks.checkpoints);
            // What an earlier segment of this replay did stays with it.
            let unclean = replay_to::unclean_kept(from, stand.as_ref()).or(marks.unclean);
            Some(replay_to::ReplayStand::of(saved, step, &here, crate::autorun::sessions::now_ms(), checkpoints).with_unclean(unclean))
        }
        _ => None,
    };
    if from == ReplayFrom::Beginning {
        reuse.not_carried = not_carried;
    }
    if let Some(changed) = replay_to::signed_in_event(&account_before, &session.account) {
        emit_if_main(n, app, changed);
    }
    // A guard this replay put on for its case is the replay's; one it
    // lifted has no owner left; one it kept keeps its own - but a no_save
    // discovery's guard, once the discovery is gone, was this replay's only.
    let discovering = session.discovery.is_some();
    settle_replay_guard(&session.cdp, session.guarded_case, &mut session.guard_owner, case_id, by, discovering);
    if session.cdp.is_guarding_saves() {
        answer_between_commands_in(n);
    }
    // The browser is kept or let go the same way on every path: kept while
    // it is there, so the person can heal the step; let go, through its
    // normal close, once it has gone - when the replay met it closed, or
    // stopped early and the browser is then found gone.
    let gone = match &end {
        ReplayEnd::BrowserGone { .. } => {
            crate::ai_bridge::close_browser_in(&mut slot).await;
            publish_discovery_in(n, &slot);
            true
        }
        ReplayEnd::Ready { .. } => false,
        _ => let_go_if_gone_in(n, &mut slot).await,
    };
    if gone {
        // Said as the browser closing, keeping a failure's reason and rows.
        end = match end {
            ReplayEnd::StoppedAt { step, why, outcomes, .. } => ReplayEnd::BrowserGone { step, why: Some(why), outcomes },
            ReplayEnd::Stopped { step } => ReplayEnd::BrowserGone { step, why: None, outcomes: Vec::new() },
            other => other,
        };
        emit_if_main(n, app, crate::events::AutorunSessionChanged { opened: false, account: None });
    }
    let how = match &end {
        ReplayEnd::Ready { .. } => match from {
            ReplayFrom::Beginning if reuse.went.is_some() => "ready, signed in already".to_string(),
            ReplayFrom::Beginning => "ready".to_string(),
            ReplayFrom::CarriedOn(k) => format!("ready, carried on from step {k}"),
            ReplayFrom::CarriedOnFrom { case_id: other, k } => {
                format!("ready, carried on from step {k} of case {other}")
            }
            ReplayFrom::AlreadyThere => "already there, nothing ran".to_string(),
        },
        ReplayEnd::StoppedAt { phase: replay_to::ReplayPhase::SignIn, .. } => "stopped while signing in".to_string(),
        ReplayEnd::StoppedAt { phase: replay_to::ReplayPhase::Area, .. } => "stopped going to the area".to_string(),
        ReplayEnd::StoppedAt { step, .. } => format!("stopped at step {step}"),
        ReplayEnd::Blocked(_) => "blocked before signing in".to_string(),
        ReplayEnd::Stopped { step } => format!("stopped before step {step} finished"),
        ReplayEnd::BrowserGone { step, .. } => format!("stopped at step {step}: the browser had closed, and it is let go"),
        ReplayEnd::Refused(_) => "refused".to_string(),
    };
    let who = match by {
        ReplayBy::Person => "",
        ReplayBy::Assistant => " for the assistant",
    };
    crate::applog::info(format!("Auto Test replay of case {case_id} to step {step}{who}: {how}"));
    // A replay that stopped on a failure is kept as the case's newest word,
    // for get_autorun_failures and a suspected defect; one that reached its
    // step lets an earlier one go.
    let title = store::load_script(&root, case_id).ok().flatten().map(|s| s.title).unwrap_or_default();
    let ran_as = slot.as_ref().and_then(|s| s.lease.account().map(str::to_string));
    crate::autorun::replay_record::note(&root, case_id, &title, step, &end, ran_as, crate::autorun::sessions::now_ms());
    if let Some(o) = crate::autorun::proven::outcome_of_replay(&end) {
        crate::autorun::proven::note_outcome(&root, case_id, o);
    }
    // The browser the replay leaves open, if it does, and whose it is.
    let left_open = slot.as_ref().map(|s| replay_to::LeftOpen {
        account: s.lease.account().map(str::to_string),
        by_assistant: s.opened_by == OpenedBy::Assistant,
    });
    // What the assistant changed for testing, as it stands the moment the
    // replay ends, read under the lock the replay ran under.
    let changed = slot.as_ref().map(|s| s.overrides.clone()).unwrap_or_default();
    Ok((end, tabs, discovery, left_open, from, reuse, changed))
}

/// The replay's stop control: the replay going, if any, ends at its next
/// look and says where it stopped.
#[tauri::command]
#[specta::specta]
pub fn auto_run_stop_replay() {
    crate::autorun::replay_to::stop();
}
