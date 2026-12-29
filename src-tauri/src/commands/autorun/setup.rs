//! The precondition check, setup runs, the save guard before a replay, and the
//! answering of the page's requests between commands.

use crate::autorun::slots::{SlotNo, SLOT_COUNT};
use crate::autorun::store;
use crate::browser::cdp::{Cdp, Driver};
use tauri::Manager;
use super::*;

/// A supervised case's preconditions, checked where the case starts and
/// before its sign-in; a missing needed record is built here, and `built`
/// names what was. `blocked`: the case is Blocked, with the sentence
/// as its reason, and the pane never signs it in. `notice`: said before
/// step 1, and the case goes on (the checks were skipped while
/// `db_read_access`, the Database Access module being on, is off). Neither: the case goes on. The active environment's database is
/// looked up only when the case's script has preconditions. Once they are
/// met, the case's fixtures are prepared as an unattended case's are
/// (`autorun::setup::check_supervised`): a setup fixture that is not
/// saved, a shared fixture never built or a failed setup run is `blocked` with its
/// sentence, and what the setup gave is kept for the case's steps.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_check_preconditions(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    case_id: i32,
    db_read_access: bool,
    environment: String,
) -> Result<crate::autorun::preconditions::PreconditionCheck, String> {
    let db_read_access = crate::autorun::preconditions::read_access(db_read_access);
    let root = root(&app)?;
    // A watched case starts here: the last case's tabs are closed, even
    // when it is the same case started again.
    // Looked at under the slot lock, which a switch takes: the pane starts a
    // case only with its browser open, and a switch is refused while it is.
    let mut slot = SESSION.lock().await;
    crate::commands::run_environment::refuse_if_moved(&root, &environment)?;
    if let Some(session) = slot.as_mut() {
        session.cdp.close_other_tabs().await;
        session.tabs_case = Some(case_id);
        // The person starting a case in this browser makes it theirs.
        session.make_persons().await?;
        session.used_otherwise();
        note_session_use();
    }
    // Not held over the start, which needs it (`make_way_for_setup`): an
    // environment switch is refused while it prepares.
    let preparing = crate::autorun::case_start::Preparing::begin()?;
    drop(slot);
    let secrets = std::sync::Arc::clone(&app.state::<crate::db::DbSecrets>().0);
    let mut browsers = crate::commands::autorun_replay::RealBrowsers::new(
        crate::browser::launch::Browser::from_name(&store::last_browser(&root)),
        false,
    );
    let timing = crate::commands::autorun_replay::replay_timing(false);
    let (mut check, closed) = crate::autorun::closed_errors::collecting(supervised_setup(
        &mut browsers,
        || crate::autorun::preconditions::for_run(&root, Some(secrets.as_ref()), db_read_access),
        &root,
        &organization,
        &project,
        case_id,
        &timing,
        preparing.cancel(),
        crate::api_templates::runner::RUN_LIMIT,
        &crate::api_templates::runner::RETRY_PAUSES,
    ))
    .await;
    check.closed_errors = closed;
    Ok(check)
}

/// `lock`, unless `cancel` is set first.
pub async fn lock_unless_stopped<'a, T>(
    lock: &'a tokio::sync::Mutex<T>,
    cancel: &std::sync::atomic::AtomicBool,
) -> Option<tokio::sync::MutexGuard<'a, T>> {
    let stopped = async {
        while !cancel.load(std::sync::atomic::Ordering::SeqCst) {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    };
    tokio::select! {
        biased;
        () = stopped => None,
        guard = lock.lock() => Some(guard),
    }
}

/// The supervised browser making way for a fixture run that signs in as `key`
/// (`setup::make_way`). The main browser always makes way, as it always did
/// (it only lets go of an account it holds); an extra browser does only when
/// it holds `key` - the account is held by one browser at a time, so that is
/// where the setup's sign-in would meet it. Each slot's lock is held for that
/// alone, one after the other, never while the setup runs.
///
/// A Stop is heard while a slot is waited for and between slots. Ending one
/// session is not dropped midway: that would leave a browser half signed out
/// with its account still held.
pub async fn make_way_for_setup(key: String, timing: &crate::browser::timing::Timing, cancel: &std::sync::atomic::AtomicBool) {
    for n in SlotNo::all() {
        let Some(mut slot) = lock_unless_stopped(session_slot(n), cancel).await else { return };
        let Some(s) = slot.as_mut() else { continue };
        let holds = s.lease.account() == Some(key.as_str()) || s.account.as_deref() == Some(key.as_str());
        if !n.is_main() && !holds {
            continue;
        }
        s.used_otherwise();
        note_session_use_in(n);
        crate::autorun::setup::make_way(&mut s.cdp, &mut s.account, &mut s.lease, &key, timing).await;
        if holds {
            break;
        }
    }
}

/// A supervised start's checks and preparation (`setup::check_supervised`),
/// with the supervised browser making way only once a build or a setup will
/// run. Nothing here holds `SESSION` while it goes, so Close, a step, Open
/// browser and an unattended Start all still answer; Close stops it.
#[allow(clippy::too_many_arguments)]
pub async fn supervised_setup<B: crate::autorun::replay::Browsers, D: crate::api_templates::gate::StageDb>(
    browsers: &mut B,
    db: impl FnOnce() -> crate::autorun::preconditions::PreconditionDb<D>,
    root: &std::path::Path,
    organization: &str,
    project: &str,
    case_id: i32,
    timing: &crate::browser::timing::Timing,
    cancel: &std::sync::atomic::AtomicBool,
    limit: std::time::Duration,
    retry_pauses: &[std::time::Duration],
) -> crate::autorun::preconditions::PreconditionCheck {
    crate::autorun::setup::check_supervised(
        browsers,
        db,
        root,
        organization,
        project,
        case_id,
        timing,
        cancel,
        &mut |key: String| make_way_for_setup(key, timing, cancel),
        limit,
        retry_pauses,
    )
    .await
}

/// Put the supervised browser's no-save guard where this case needs it
/// (`guard_for_case`), for a step or an assistant's try alike. `may_lift`
/// is the person's step; an assistant's try never lifts a guard. A guard
/// this puts on for the case is the person's for a step, the try's call's
/// for a try (`settle_guard_owner`).
pub(crate) async fn guard_supervised(
    session: &mut Session,
    root: &std::path::Path,
    organization: &str,
    project: &str,
    case_id: i32,
    may_lift: bool,
) -> Result<(), String> {
    // A discovery that must not save keeps its guard: no step run in its
    // browser lifts it.
    let who = if may_lift { GuardOwner::Person } else { GuardOwner::Call { case_id: Some(case_id) } };
    let may_lift = may_lift && !session.discovery.as_ref().is_some_and(|s| s.no_save);
    let out =
        guard_for_case(&mut session.cdp, &mut session.guarded_case, root, organization, project, case_id, may_lift).await;
    settle_guard_owner(&session.cdp, session.guarded_case, &mut session.guard_owner, case_id, who);
    if session.cdp.is_guarding_saves() {
        answer_between_commands_in(session.slot);
    }
    out
}

/// Before a replay of `by`'s runs in the browser `d`: the guard as its
/// owner needs it. `ended_no_save` is a no_save discovery the replay ended
/// to take the browser: the replay is the call that ended it, so it is
/// guarded as the discovery's last call (`GuardOwner::Discovery`) - put
/// back on here when the browser does not have it - and the guard is that
/// replay's alone once it settles (`settle_replay_guard`). Answers the
/// `may_lift` the replay runs with (`ReplayBy::may_lift`). `Err` is a guard
/// that would not go on: the replay is refused.
pub async fn guard_before_replay<D: Driver>(
    d: &mut D,
    owner: &mut Option<GuardOwner>,
    ended_no_save: bool,
    by: ReplayBy,
    root: &std::path::Path,
    organization: &str,
    project: &str,
) -> Result<bool, String> {
    if ended_no_save {
        claim_guard(owner, GuardOwner::Discovery);
    }
    if *owner == Some(GuardOwner::Discovery) && !d.is_guarding_saves() {
        let nav = crate::autorun::nav::load_nav(root, organization, project)
            .map_err(|why| crate::browser::save_guard::setup_failed(&why))?;
        d.guard_saves(&nav.save_words).await.map_err(|e| crate::browser::save_guard::setup_failed(&e.to_string()))?;
    }
    Ok(by.may_lift(owner.as_ref()))
}

/// After a replay of `by`'s of case `case_id`: the guard's owner settled as
/// after any guard (`settle_guard_owner`). A no_save discovery's guard the
/// replay kept, with no discovery running any more (`discovering` false),
/// lasted for that replay only: it becomes that call's
/// (`GuardOwner::Call`), so the next call that does not need it lifts it -
/// otherwise it would outlive its discovery with nothing left to end it. A
/// replay while such a discovery still runs stays under its guard.
pub fn settle_replay_guard<D: Driver>(
    d: &D,
    guarded_case: Option<i32>,
    owner: &mut Option<GuardOwner>,
    case_id: i32,
    by: ReplayBy,
    discovering: bool,
) {
    settle_guard_owner(d, guarded_case, owner, case_id, by.owns_as(case_id));
    if !discovering && *owner == Some(GuardOwner::Discovery) {
        *owner = Some(GuardOwner::Call { case_id: guarded_case });
    }
}

/// Put a browser's no-save guard where this case needs it. A case whose
/// script on this machine is marked `no_save` is guarded, with the
/// project's save words read afresh, so an edit on the Setup tab counts
/// from the next step. Any other case has an earlier case's guard lifted -
/// but only when `may_lift`: a person's own step. An assistant's try may add
/// a guard and never take one away, so naming the wrong case (or one with
/// no script) can never let a supervised no-save case's draft be saved.
/// A save stopped for the case that held the guard before, and not yet
/// reported, is that case's: it is written to the application log under
/// that case and never carried into this one. `Err` is the step or try
/// refused: a no-save case never runs unguarded.
pub async fn guard_for_case<D: Driver>(
    d: &mut D,
    guarded_case: &mut Option<i32>,
    root: &std::path::Path,
    organization: &str,
    project: &str,
    case_id: i32,
    may_lift: bool,
) -> Result<(), String> {
    let no_save = store::load_script(root, case_id)?.is_some_and(|s| s.no_save);
    if !no_save && !may_lift {
        return Ok(());
    }
    if let Some(before) = guarded_case.filter(|c| *c != case_id) {
        if let Some(sentence) = d.take_save_blocked() {
            crate::applog::warn(format!("Auto Test, case {before}: {sentence}"));
        }
    }
    if no_save {
        let guarded = match crate::autorun::nav::load_nav(root, organization, project) {
            Err(why) => Err(why),
            Ok(nav) => d.guard_saves(&nav.save_words).await.map_err(|e| e.to_string()),
        };
        guarded.map_err(|why| crate::browser::save_guard::setup_failed(&why))?;
        *guarded_case = Some(case_id);
    } else if d.is_guarding_saves() {
        // Lifted only once the browser says so; until then it keeps
        // answering every paused request as a guarded browser does.
        match d.stop_guarding_saves().await {
            Ok(()) => *guarded_case = None,
            Err(e) => crate::applog::warn(format!("Auto Test: the no-save guard could not be lifted yet: {e}")),
        }
    } else {
        *guarded_case = None;
    }
    Ok(())
}

/// How often the supervised browser is read between commands while
/// something waits on it (`Cdp::wants_reading`), and for how long each
/// time.
const ANSWER_EVERY: std::time::Duration = std::time::Duration::from_millis(50);
const ANSWER_FOR: std::time::Duration = std::time::Duration::from_millis(10);

/// Whether the task that answers each slot's supervised browser between
/// commands is running. A slot's is only ever changed with that slot's
/// session lock held, so starting one and the last one ending can never miss
/// each other.
static ANSWERING: [std::sync::atomic::AtomicBool; SLOT_COUNT] =
    [const { std::sync::atomic::AtomicBool::new(false) }; SLOT_COUNT];

/// A guarded browser pauses every request until it is answered, and the
/// client only reads the socket while something calls it. Between two
/// commands - a person reading the page before pressing the next step -
/// a task reads it (`keep_answering`), so the page is never held up
/// waiting. This does it for slot `n`'s browser, called with that slot's
/// session lock held.
pub(crate) fn answer_between_commands_in(n: SlotNo) {
    if ANSWERING[n.index()].swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(keep_answering(
        session_slot(n),
        &ANSWERING[n.index()],
        |s: &mut Session| &mut s.cdp,
        ANSWER_EVERY,
        ANSWER_FOR,
    ));
}

/// Every `every`, read the browser in `slot` for `read_for` while it wants
/// reading (`Cdp::wants_reading`: it is guarded, or it drives the whole
/// browser, where a tab the page opens waits to be set up); a command
/// holding the slot reads it itself and is never waited on. Ends, clearing
/// `running` with the slot still locked, once the slot is empty or its
/// browser no longer wants reading.
pub async fn keep_answering<S, T: crate::browser::cdp::Transport>(
    slot: &tokio::sync::Mutex<Option<S>>,
    running: &std::sync::atomic::AtomicBool,
    cdp_of: fn(&mut S) -> &mut Cdp<T>,
    every: std::time::Duration,
    read_for: std::time::Duration,
) {
    loop {
        tokio::time::sleep(every).await;
        let Ok(mut held) = slot.try_lock() else { continue };
        match held.as_mut().map(cdp_of) {
            Some(cdp) if cdp.wants_reading() => cdp.pump(read_for).await,
            _ => {
                running.store(false, std::sync::atomic::Ordering::SeqCst);
                return;
            }
        }
    }
}
