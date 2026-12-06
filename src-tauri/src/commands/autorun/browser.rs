//! Opening a session into a slot, closing browsers, and releasing them all.

use crate::autorun::slots::{SlotNo, SLOT_COUNT};
use crate::autorun::store;
use crate::browser::cdp::Cdp;
use crate::browser::launch::{launch_in_at, Browser, LaunchedBrowser};
use std::path::PathBuf;
use super::*;

/// Open the supervised browser into `slot`, which is slot number `n`'s
/// session, closing one already there, marked as opened `by`. `root` is the
/// Auto Test folder its downloads go under (in slot `n`'s own folder). Called
/// with slot `n`'s session lock held.
pub(super) async fn open_into(
    root: Result<PathBuf, String>,
    slot: &mut Option<Session>,
    n: SlotNo,
    which: Browser,
    by: OpenedBy,
) -> Result<(), String> {
    // Read for as long as this goes, never waited for: this holds its slot's
    // lock, which a switch holding the write waits for.
    let Ok(_opening) = crate::commands::autorun_slots::opening().try_read() else {
        return Err(crate::commands::autorun_slots::OPEN_WHILE_SWITCHING.to_string());
    };
    // Looked at with the session lock held: a recording claims its slot and
    // then waits on this lock to look for a session, so the two can never
    // both miss each other.
    crate::commands::autorun_record::refuse_while_recording()?;
    // A browser the person opens is theirs: no assistant holds it, even one
    // that was bound to this slot while it had no browser.
    if by == OpenedBy::Person {
        crate::commands::autorun_slots::unbind(n);
    }
    // A browser this one replaces carries its session's cycles away with it:
    // they are cleaned up first, while its cookies still work.
    crate::ai_bridge::clean_up_before_it_goes(slot).await;
    if let Some(old) = slot.take() {
        close_session(old);
    }
    let browser = launch_in_at(which, crate::commands::autorun_slots::window_position(n))?;
    // The browser binds its port when it is ready, which varies with what
    // else the machine is doing: asked until it answers, as an unattended
    // run's launch asks, rather than after one fixed sleep that a busy
    // machine outlasts.
    let port = browser.port;
    if let Err(last) = until_answers(|| Cdp::answers(port), ANSWER_TRIES, ANSWER_PAUSE).await {
        close_browser(browser);
        crate::applog::warn(format!("Auto-run browser never answered: {last}"));
        return Err(crate::commands::autorun_replay::NEVER_ANSWERED.to_string());
    }
    let mut cdp = match Cdp::connect(browser.port).await {
        Ok(cdp) => cdp,
        Err(e) => {
            // Connect failed after the process was already spawned and its
            // temp profile created. Without this, `browser` is dropped here
            // (Child has no kill-on-drop) and `*slot` is never assigned, so
            // `auto_run_close_browser` has nothing to take - the msedge.exe
            // and its %TEMP% profile dir leak for the rest of the app's
            // lifetime, and every retry leaks another pair.
            close_browser(browser);
            return Err(e);
        }
    };
    // Network and console events on from the start, as an unattended run's
    // browser has them: a step that checks a request reads the network
    // record, and a failure can say what the page was doing. Losing them is
    // no reason not to open the browser.
    if let Err(e) = crate::browser::page_log::watch(&mut cdp).await {
        crate::applog::warn(format!("auto-run: the page log could not be switched on: {e}"));
    }
    // The page's own requests and responses, for the assistant to read
    // while this browser is open (`net_capture`); gone when it closes.
    capture_supervised(&mut cdp, root.as_deref().ok());
    // Downloads are kept while this browser is open, in a folder emptied
    // as it opens and as it closes: they belong to no run. Losing them is
    // no reason not to open the browser either.
    let downloads_root = match keep_supervised_downloads(root, n, &mut cdp).await {
        Ok(root) => Some(root),
        Err(e) => {
            crate::applog::warn(format!("auto-run: downloads could not be switched on: {e}"));
            None
        }
    };
    *slot = Some(Session {
        browser,
        kind: which,
        cdp,
        account: None,
        lease: crate::autorun::lease::Held::supervised_in(n),
        guarded_case: None,
        guard_owner: None,
        downloads_root,
        tabs_case: None,
        discovery: None,
        opened_by: by,
        replay_stand: None,
        stepping: None,
        noted: Default::default(),
        overrides: Default::default(),
        slot: n,
    });
    note_session_use_in(n);
    // A tab the page opens waits, paused, until this connection reads that
    // it opened and sets it up: read between commands too, or a popup a
    // person opens by hand would sit blank until the next step.
    answer_between_commands_in(n);
    crate::applog::info(format!("Auto-run opened {}", which.label()));
    Ok(())
}

/// Switch a supervised browser's capture on, with the application's site
/// from the active environment's address when it has one - so a browser a
/// person signs in to by hand captures from the start. A sign-in, or a trip
/// to a module, names the site again (`Driver::set_capture_site`).
pub fn capture_supervised<T: crate::browser::cdp::Transport>(cdp: &mut Cdp<T>, root: Option<&std::path::Path>) {
    cdp.capture_requests();
    let site = root
        .and_then(|r| crate::environments::read_active(r).ok().flatten())
        .map(|e| e.start_url.trim().to_string())
        .filter(|u| !u.is_empty());
    if let Some(site) = site {
        if let Some(c) = cdp.capture_mut() {
            c.set_app_site(Some(&site));
        }
    }
}

/// How many times, and how far apart, a browser just started is asked
/// whether its DevTools port answers: about 15 seconds in all.
pub const ANSWER_TRIES: u32 = 60;
pub const ANSWER_PAUSE: std::time::Duration = std::time::Duration::from_millis(250);

/// Ask `ask` up to `tries` times, `every` apart (the first after one
/// pause), until it answers. `Err` is the last refusal, for the log: it
/// names a local port, nothing a person can act on.
pub async fn until_answers<F, Fut>(mut ask: F, tries: u32, every: std::time::Duration) -> Result<(), String>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<(), String>>,
{
    let mut last = String::from("it was never asked");
    for _ in 0..tries {
        tokio::time::sleep(every).await;
        match ask().await {
            Ok(()) => return Ok(()),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// End the browser's whole process tree and drop its throwaway profile
/// (`LaunchedBrowser::close`). Shared with `autorun_replay`, whose
/// `RealBrowsers` closes one of these after every `open`, and with the
/// recorder and the held template browsers. It waits for every process of
/// the browser to be gone first: a browser still shutting down holds files
/// in its profile, and removing the folder under it fails. True when the
/// tree is gone. One that will not go is dropped here, which closes its
/// job, and Windows kills what is left. The unattended run, which must not
/// start another browser beside one that will not go, uses
/// `LaunchedBrowser::close` itself.
pub(crate) fn close_browser(browser: LaunchedBrowser) -> bool {
    browser.close().is_ok()
}

/// Point slot `n`'s supervised browser at its own downloads folder
/// (`downloads/supervised` for main), emptied first of whatever an earlier
/// session left there. Returns the Auto Test folder it lives in, for the
/// close to empty it again.
async fn keep_supervised_downloads(root: Result<PathBuf, String>, n: SlotNo, cdp: &mut Cdp) -> Result<PathBuf, String> {
    let root = root?;
    if let Err(e) = store::empty_supervised_downloads_for(&root, n) {
        crate::applog::warn(format!("auto-run: an earlier browser's downloads could not all be removed: {e}"));
    }
    cdp.enable_downloads(&store::supervised_downloads_dir_for(&root, n)).await.map_err(|e| e.to_string())?;
    Ok(root)
}

/// The browser goes first: one still running holds the files it saved.
pub(super) fn close_session(s: Session) {
    note_session_use_in(s.slot);
    // No assistant has a browser that is gone. A call that closes this
    // browser to open another for the same assistant binds it again.
    crate::commands::autorun_slots::unbind(s.slot);
    // What the assistant changed for testing went with the browser.
    show_overrides_in(s.slot, &crate::autorun::overrides::Overrides::new());
    close_browser(s.browser);
    if let Some(root) = s.downloads_root {
        if let Err(e) = store::empty_supervised_downloads_for(&root, s.slot) {
            crate::applog::warn(format!("auto-run: the closed browser's downloads could not all be removed: {e}"));
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn auto_run_close_browser() -> Result<(), String> {
    // A replay going in this browser is stopped first, without the lock it
    // holds: it ends at its next look, and the browser closes after it. A
    // case's setup still running is stopped between its template steps.
    crate::autorun::replay_to::stop();
    crate::autorun::setup::stop();
    crate::ai_bridge::stop_batch();
    // A discovery going in it ends with it: its state lives in the session.
    let mut slot = SESSION.lock().await;
    if crate::ai_bridge::close_browser_in(&mut slot).await {
        crate::applog::info("Auto-run browser closed");
    }
    publish_discovery(&slot);
    Ok(())
}

/// Release Auto Test browser, on Auto Test's Setup card: for a browser the
/// app still holds after it is gone, so a restart is never needed. A replay
/// going is stopped (in every slot) and a case's setup between its template
/// steps; then every Auto Test browser record is cleared - every slot's
/// supervised browser, the discovery in it (a mapping run keeps its summary)
/// and the replay's, which is that same browser - and the browser closed
/// through its normal close, with each assistant's hold on it; then the
/// signed-in template browsers held for API templates; then
/// every browser still in the app's registry (`browser::tree::end_all`).
/// Each is ended through the job the app put it in, so nothing outside the
/// app's own jobs - the person's own Edge or Chrome, or any other program -
/// is ever touched.
///
/// It never races a run: the unattended run's, the recorder's and the API
/// template run's claims are TAKEN, not only looked at, and held with the
/// session's lock until `end_all` has returned, so nothing can start a
/// browser between the checks and the end. A claim another holds refuses
/// it with that run's sentence. The answer says what was released.
pub async fn release_autorun_browsers() -> Result<String, String> {
    // A sign-in check going is ended first: it stops between accounts and
    // closes the browser of the one it is on.
    if crate::autorun::sign_in_check::running_account().is_some() {
        crate::autorun::sign_in_check::cancel();
        for _ in 0..150 {
            if crate::autorun::sign_in_check::running_account().is_none() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
    }
    let _unattended = crate::commands::autorun_replay::OneAtATime::claim().ok_or_else(|| crate::autorun::sign_in_check::going_sentence(UNATTENDED_GOING))?;
    let _recorder = crate::commands::autorun_record::RecorderClaim::claim()
        .ok_or_else(|| crate::commands::autorun_record::RECORDING_BUSY.to_string())?;
    let _template = crate::api_templates::runner::claim().ok_or_else(|| TEMPLATE_RUN_GOING.to_string())?;
    // A replay holds the session's lock while it goes: it is stopped first,
    // without the lock, and ends at its next look. Every slot's is.
    for n in SlotNo::all() {
        crate::autorun::replay_to::state(n).stop();
    }
    crate::autorun::setup::stop();
    crate::ai_bridge::stop_all_batches();
    // No browser opens while this goes (an open reads the opening lock and is
    // refused when it is written), and then every slot's session is locked in
    // slot order, each within `RELEASE_WAIT`.
    let Ok(_opening) = tokio::time::timeout(RELEASE_WAIT, crate::commands::autorun_slots::opening().write()).await
    else {
        return Err(BROWSER_BUSY.to_string());
    };
    let mut slots = Vec::with_capacity(SLOT_COUNT);
    for n in SlotNo::all() {
        let Ok(slot) = tokio::time::timeout(RELEASE_WAIT, session_slot(n).lock()).await else {
            return Err(BROWSER_BUSY.to_string());
        };
        slots.push(slot);
    }
    let mut held = false;
    for (n, slot) in SlotNo::all().into_iter().zip(slots.iter_mut()) {
        crate::ai_bridge::forget_gone_browser(slot).await;
        held |= crate::ai_bridge::close_browser_in(slot).await;
        publish_discovery_in(n, slot);
        // Nobody holds a browser that is gone, one bound while it had none
        // included.
        crate::commands::autorun_slots::unbind(n);
    }
    crate::browser::tree::blocking(crate::api_templates::held::close_all);
    let others = crate::browser::tree::held_profiles().len();
    let left = crate::browser::tree::blocking(crate::browser::tree::end_all);
    // The locks and the claims go only now: nothing could start a browser
    // that `end_all` would then have ended.
    drop(slots);
    tell_panes_closed();
    let answer = released_sentence(held, others, left);
    crate::applog::info(format!("Auto Test: {answer}"));
    Ok(answer)
}

/// How long Release waits for the browser's lock: a replay to stop, or a
/// supervised step or an assistant's call to finish.
pub(crate) const RELEASE_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// Said when Release is pressed while the template runner's one slot is
/// held: by an API template run, a fixture run (Run or Rebuild, the
/// person's or the assistant's), a cleanup run, or a case's setup (a
/// watched start's, a replay's or an unattended case's). Each holds that
/// claim for as long as its browser is open.
pub const TEMPLATE_RUN_GOING: &str =
    "an API template, fixture, cleanup or case setup run is going - wait for it, or stop it first";

/// Said when the browser's lock did not come free within `RELEASE_WAIT`: a
/// replay still stopping, or a long step or call still going in it.
pub const BROWSER_BUSY: &str = "the Auto Test browser is busy - press Release Auto Test browser again in a moment";

/// Whether the supervised browser open now is one the assistant opened,
/// with no discovery in it, holding the account `key`: what a template
/// refused that account names the release (`reset_autorun_browser`) for. Asked without
/// waiting on a replay or a step holding the lock: a busy browser answers
/// no.
pub async fn assistant_browser_holds(n: SlotNo, key: &str) -> bool {
    match tokio::time::timeout(std::time::Duration::from_millis(500), session_slot(n).lock()).await {
        Ok(slot) => slot.as_ref().is_some_and(|s| {
            s.opened_by == OpenedBy::Assistant && s.discovery.is_none() && s.lease.account() == Some(key)
        }),
        Err(_) => false,
    }
}

/// Said to the assistant's release while the person's own Auto Test browser
/// is open and answering: only the person closes it.
pub const PERSONS_BROWSER_OPEN: &str =
    "the person's Auto Test browser is open - ask them to close it, or to press Release Auto Test browser";
