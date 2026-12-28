//! Opening the browser: the open command, the open for a discovery, and ending one; also the
//! helpers the other files share (the session error words, the root, the briefly-held locks).

use crate::autorun::slots::SlotNo;
use crate::autorun::store;
use crate::browser::launch::Browser;
use std::path::PathBuf;
use super::*;

/// Said when a step arrives with no browser behind it. Pulled out so a
/// test can hold the wording to account - "no session" would tell the
/// person nothing about what to do.
pub fn describe_session_error() -> String {
    "no browser is open - press Open browser first".to_string()
}

/// Where scripts and runs live: beside the app's other data.
///
/// The value app setup published process-wide: the active environment's
/// folder. The AI bridge writes through that same value and has no
/// `AppHandle` to derive one from, and two independent derivations of "the
/// autorun directory" is exactly how an assistant's saved script ends up
/// somewhere this screen never looks. There is no fallback, so the handle
/// is unused; it stays so every caller keeps its shape.
pub fn root(_app: &tauri::AppHandle) -> Result<PathBuf, String> {
    store::resolve_root()
}

/// Guards a run id from escaping the runs directory. The rule itself lives
/// in `store::safe_run_id` - `load_run` needs it too, and there is exactly
/// one copy - re-exported here because this command module is the id's
/// first IPC-facing entry point, and existing callers still import it from
/// here.
pub use store::safe_run_id;

/// Whether the one supervised session is currently open. Peeked by
/// `auto_run_replay` (F7): an unattended run and a supervised session
/// must never be open at once, and this is the mutex side of that
/// exclusion - the other direction (`auto_run_open_browser` refusing
/// while an unattended run is going) uses the pure, AppHandle-free
/// `autorun_replay::replay_is_running` instead.
pub async fn supervised_session_is_open() -> bool {
    SESSION.lock().await.is_some()
}

/// `supervised_session_is_open` without waiting: a session lock that is
/// taken counts as open (something is using the browser). A lock held for a
/// moment (the Assistants card reading the slot) is waited out first
/// (`try_lock_briefly`), so it is never mistaken for a browser in use.
pub fn supervised_session_is_open_now() -> bool {
    try_lock_briefly(&SESSION).map_or(true, |slot| slot.is_some())
}

/// How many times `try_lock_briefly` tries.
const BRIEF_TRIES: usize = 5;

/// `Mutex::try_lock` that waits out a hold of a moment: up to
/// `BRIEF_TRIES` tries with a millisecond between, then `None` - a replay,
/// a step or a call holding the lock still reads as busy. For the readers
/// that answer the person from a lock they must not wait on.
pub fn try_lock_briefly<T>(m: &tokio::sync::Mutex<T>) -> Option<tokio::sync::MutexGuard<'_, T>> {
    try_lock_with_retries(m, BRIEF_TRIES, &|| std::thread::sleep(std::time::Duration::from_millis(1)))
}

/// `try_lock_briefly` with its tries and its pause given.
pub fn try_lock_with_retries<'a, T>(
    m: &'a tokio::sync::Mutex<T>,
    tries: usize,
    pause: &dyn Fn(),
) -> Option<tokio::sync::MutexGuard<'a, T>> {
    for attempt in 0..tries {
        if let Ok(guard) = m.try_lock() {
            return Some(guard);
        }
        if attempt + 1 < tries {
            pause();
        }
    }
    None
}

#[tauri::command]
#[specta::specta]
pub async fn auto_run_open_browser(app: tauri::AppHandle, browser_name: String, environment: String) -> Result<(), String> {
    if crate::commands::autorun_replay::replay_is_running() {
        return Err(crate::autorun::sign_in_check::going_sentence(UNATTENDED_GOING));
    }
    // A discovery's browser is never replaced: heard before a replay is
    // stopped, and again under the lock. No replay goes beside a discovery
    // (`replay_supervised` refuses the person's, and the assistant's ends
    // the discovery under the lock first), so the lock is free to take.
    // A discovery browser that has gone is let go first, never refused for.
    if auto_run_discovery_active() {
        let mut slot = SESSION.lock().await;
        let_go_if_gone(&mut slot).await;
        if slot.as_ref().is_some_and(|s| s.discovery.is_some()) {
            return Err(busy_browser_sentence(true).to_string());
        }
    }
    // A replay going in the browser this replaces ends first: it is heard
    // without the session's lock, which the replay holds.
    crate::autorun::replay_to::stop();
    let mut slot = SESSION.lock().await;
    let_go_if_gone(&mut slot).await;
    crate::ai_bridge::refuse_while_discovering(&mut slot)?;
    // Under the slot lock: no switch lands until it is let go, and one that
    // comes after finds the browser open.
    crate::commands::run_environment::refuse_if_moved(&root(&app)?, &environment)?;
    let opened = open_into(root(&app), &mut slot, SlotNo::MAIN, Browser::from_name(&browser_name), OpenedBy::Person).await;
    // A discovery this replaced is over, whether or not the new one opened.
    publish_discovery(&slot);
    opened?;
    // The person's choice, once it opened, for a replay that finds no
    // browser. Best effort: the browser is open either way.
    match root(&app) {
        Ok(root) => store::remember_browser(&root, &browser_name),
        Err(e) => crate::applog::warn(format!("auto-run: the browser choice could not be remembered: {e}")),
    }
    Ok(())
}

/// Said when a supervised browser is asked for while an unattended run is
/// going.
pub(super) const UNATTENDED_GOING: &str = "an unattended run is going - wait for it, or stop it first";

/// The supervised session, opened with the browser last chosen
/// (`store::last_browser`) when none is open - the same opening as Open
/// browser, marked as opened `by`. Called with the session lock held.
pub(super) async fn open_if_none(app: &tauri::AppHandle, slot: &mut Option<Session>, n: SlotNo, by: OpenedBy) -> Result<(), String> {
    // A held browser that has gone is let go, and a new one opened. Whose the
    // new one is stays with the caller (`replay_supervised` holds the
    // assistant's binding through all of this).
    let_go_if_gone_in(n, slot).await;
    if slot.is_some() {
        return Ok(());
    }
    if crate::commands::autorun_replay::replay_is_running() {
        return Err(crate::autorun::sign_in_check::going_sentence(UNATTENDED_GOING));
    }
    let which = Browser::from_name(&store::last_browser(&root(app)?));
    open_into(root(app), slot, n, which, by).await
}

/// Said by `open_for_discovery` when the app set up no data directory.
pub const NO_DATA_DIRECTORY: &str = "the app could not set up its data directory this session - restart the app";

/// What a discovery is refused for before anything is looked at under the
/// session's lock: an unattended run, a recording or check, a replay to a
/// step in slot `n`. A replay holds the lock while it goes, so it is heard
/// here, not waited for.
pub(crate) fn refuse_discovery_while_busy(n: SlotNo) -> Result<(), String> {
    if crate::commands::autorun_replay::replay_is_running() {
        return Err(crate::autorun::sign_in_check::going_sentence(UNATTENDED_GOING));
    }
    crate::commands::autorun_record::refuse_while_recording()?;
    if crate::autorun::replay_to::state(n).is_running() {
        return Err(crate::autorun::replay_to::ALREADY_RUNNING.to_string());
    }
    Ok(())
}

/// Open the Auto Test browser for the assistant's discovery, in the browser
/// named (`edge` or `chrome`). Refused while anything else holds the
/// browser - the person's browser included, which a discovery never
/// replaces or takes over. The session is marked a discovery from the
/// moment it opens; its area and account are set once the sign-in arrives.
/// `mapping` makes it a mapping run, whose save guard goes on once it has
/// signed in (`ai_bridge::discover_start_in`); so does the guard of a
/// discovery for a case that must not save (`no_save`). A browser the
/// assistant's own replay left open is taken over, signed in as it was
/// (`ai_bridge::make_way_for_discovery`); a guarded discovery's guard is on
/// in it before this lets the lock go - the replay's handed on without a
/// gap, or the discovery's own armed with `from`'s save words - so no call
/// between here and the start finds it unguarded. Unless `browser_name`
/// names the other browser: that one is closed, and the one named opened.
/// With none named a new browser is the one last chosen. Says which
/// (`MadeWay`). It all happens in slot `n`'s browser, under that slot's lock.
/// `holder` is the assistant whose call it is, if it is one: its binding of
/// slot `n` is kept through closing a browser that has gone, or the other
/// kind, and through opening the new one, so no other assistant's call can
/// take the slot in between; the default caller passes none and is never bound.
pub(crate) async fn open_for_discovery(
    browser_name: Option<&str>,
    mapping: Option<MappingRun>,
    no_save: DiscoveryFor,
    from: crate::ai_bridge::GuardFrom<'_>,
    n: SlotNo,
    holder: Option<&crate::autorun::agents::AgentKey>,
) -> Result<crate::ai_bridge::MadeWay, String> {
    use crate::ai_bridge::MadeWay;
    refuse_discovery_while_busy(n)?;
    let wanted = browser_name.map(Browser::from_name);
    let guarded = (mapping.is_some() || no_save.no_save).then_some(from);
    let mut slot = session_slot(n).lock().await;
    let _hold = holder.map(|key| crate::commands::autorun_slots::hold_binding(n, key));
    // Refused only for a browser that is really there: one that has gone
    // is let go, and the discovery opens.
    let made_way = crate::ai_bridge::make_way_for_discovery(&mut slot, wanted, guarded).await;
    publish_discovery_in(n, &slot);
    let made_way = made_way?;
    if made_way == MadeWay::Closed {
        tell_panes_closed_in(n);
    }
    if made_way != MadeWay::TookOver {
        let root = store::configured_root().ok_or_else(|| NO_DATA_DIRECTORY.to_string())?;
        let which = wanted.unwrap_or_else(|| Browser::from_name(&store::last_browser(&root)));
        open_into(Ok(root), &mut slot, n, which, OpenedBy::Assistant).await?;
    }
    if let Some(key) = holder {
        crate::commands::autorun_slots::bind_if_free(n, key);
    }
    if let Some(session) = slot.as_mut() {
        session.discovery = Some(DiscoveryState {
            area: None,
            account: None,
            started_at: crate::autorun::sessions::now_ms(),
            tried: Vec::new(),
            mapping,
            case_id: no_save.case_id,
            no_save: no_save.no_save,
            call_no_save: false,
            call_case_id: None,
            explore: no_save.explore.then(crate::autorun::explore::ExploreRun::default),
            carried: Vec::new(),
            kept: Default::default(),
            signed_out: false,
            recording: None,
        });
    }
    publish_discovery_in(n, &slot);
    Ok(made_way)
}

/// End the discovery under way in slot `n`'s browser as `by` ends it
/// (`ai_bridge::end_discovery_as`):
/// the assistant's `end_autorun_discovery` closes its browser and frees the
/// account, unless it keeps it (`keep_browser`) signed in for its next
/// replay or discovery, its guard lifted; with no discovery going it still
/// closes the browser its replay left open. The person's End discovery
/// closes it so Auto Test can run again.
pub(crate) async fn end_discovery(by: crate::ai_bridge::EndedBy, n: SlotNo) -> (u16, String) {
    // A batch of actions holding the browser gives way before its next
    // action, so this is not kept waiting behind it.
    crate::ai_bridge::stop_batch_in(n);
    let mut slot = session_slot(n).lock().await;
    // A discovery browser that has gone ends with it, as any other does.
    let gone = slot.as_ref().is_some_and(|s| s.discovery.is_some()) && let_go_if_gone_in(n, &mut slot).await;
    if gone {
        return (200, DISCOVERY_BROWSER_HAD_GONE.to_string());
    }
    let held = slot.is_some();
    let answer = crate::ai_bridge::end_discovery_as(&mut slot, by).await;
    publish_discovery_in(n, &slot);
    // The assistant's end names what it changed for testing, read here
    // under the lock: the browser it keeps still has it.
    let answer = match by {
        crate::ai_bridge::EndedBy::Assistant | crate::ai_bridge::EndedBy::AssistantKeeping => {
            crate::autorun::overrides::with_note(answer, &overrides_of(&slot))
        }
        crate::ai_bridge::EndedBy::Person => answer,
    };
    if held && slot.is_none() {
        tell_panes_closed_in(n);
        // The assistant's end closed the browser: it holds no slot now.
        if by == crate::ai_bridge::EndedBy::Assistant {
            crate::commands::autorun_slots::unbind(n);
        }
    }
    answer
}

/// End Discovery on Auto Test's Setup card: the person closes the
/// assistant's discovery browser so Auto Test can run again
/// (`ai_bridge::EndedBy::Person`), and the window is told. With no
/// discovery going this does nothing. Nothing is lost: the map keeps what
/// was seen, and a mapping run's summary is kept.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_end_discovery() -> Result<(), String> {
    end_discovery(crate::ai_bridge::EndedBy::Person, SlotNo::MAIN).await;
    Ok(())
}
