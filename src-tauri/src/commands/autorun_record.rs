//! Recording an area's menu path: a visible browser the person clicks
//! through, a check in a fresh browser, and the path saved only if that
//! replay lands where the recording did.
//!
//! One recording at a time, never alongside an unattended run or the
//! supervised browser. NOTHING here calls Azure DevOps.

use crate::autorun::accounts::Account;
use crate::autorun::lease::Held;
use crate::autorun::nav::{self, ModulePath};
use crate::autorun::recipe::SignInRecipe;
use crate::autorun::recorder::{self, Captured, Ended};
use crate::autorun::signin;
use crate::browser::cdp::Driver;
use crate::browser::launch::{Browser, LaunchedBrowser};
use crate::browser::timing::Timing;
use crate::events::RecordingEvent;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri_specta::Event;

static RECORDING: AtomicBool = AtomicBool::new(false);

/// A Cancel that arrived while Start was still signing in, before there was
/// a recording to cancel. Start looks at it before it opens the recording.
static CANCEL_PENDING: AtomicBool = AtomicBool::new(false);

/// Held for as long as a recording (or a Try) is going. Dropping it is the
/// only way to free the slot, so an error or a panic frees it too.
pub struct RecorderClaim(());

impl RecorderClaim {
    pub fn claim() -> Option<RecorderClaim> {
        let claim =
            RECORDING.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).ok().map(|_| RecorderClaim(()))?;
        // A Cancel meant for whatever held the slot before (a Try, say) is
        // not meant for this one.
        CANCEL_PENDING.store(false, Ordering::SeqCst);
        Some(claim)
    }
}

impl Drop for RecorderClaim {
    fn drop(&mut self) {
        RECORDING.store(false, Ordering::SeqCst);
    }
}

pub fn recording_is_going() -> bool {
    RECORDING.load(Ordering::SeqCst)
}

pub const ALREADY_RECORDING: &str =
    "something is already being recorded or checked in Auto Test - finish or cancel it first";
/// Said by an unattended run and the supervised browser while recording (a
/// module path or a sign-in) or checking.
pub const RECORDING_BUSY: &str = "something is being recorded or checked in Auto Test - finish or cancel it first";

const WOULD_NOT_LISTEN: &str =
    "the browser would not report clicks - try again, and see Settings, Logs if it keeps happening";
const RECORDER_FELL_OVER: &str =
    "the recorder stopped unexpectedly - nothing was saved; see Settings, Logs for the details";

pub fn refuse_while_recording() -> Result<(), String> {
    if recording_is_going() {
        Err(RECORDING_BUSY.to_string())
    } else {
        Ok(())
    }
}

/// The run and the supervised browser. The sentences match the ones those
/// two already use for each other.
async fn refuse_other_sessions() -> Result<(), String> {
    if crate::commands::autorun_replay::replay_is_running() {
        return Err(crate::autorun::sign_in_check::going_sentence("an unattended run is going - wait for it, or stop it first"));
    }
    if let Some(busy) = crate::commands::autorun::open_session_refusal_any().await {
        return Err(busy);
    }
    Ok(())
}

/// Whether a recording (or a Try) may start now. The commands themselves
/// claim first and look second (`claim_the_recorder`); this is the same
/// answer for a caller that only wants to ask.
pub async fn refuse_to_record_now() -> Result<(), String> {
    refuse_other_sessions().await?;
    if recording_is_going() {
        return Err(ALREADY_RECORDING.to_string());
    }
    Ok(())
}

/// The slot first, then the others: the run claims its slot and then looks
/// for a recording, so taking ours before looking for it means two that
/// start at the same moment cannot both miss each other.
pub(crate) async fn claim_the_recorder() -> Result<RecorderClaim, String> {
    let claim = RecorderClaim::claim().ok_or_else(|| ALREADY_RECORDING.to_string())?;
    refuse_other_sessions().await?;
    Ok(claim)
}

/// A browser this module started, killed when this drops - on the way out
/// of an error or a panic as much as at the end.
pub(crate) struct Owned(Option<LaunchedBrowser>);

impl Drop for Owned {
    fn drop(&mut self) {
        if let Some(b) = self.0.take() {
            super::autorun::close_browser(b);
        }
    }
}

/// `open_real`'s words name no address (the one that would goes to the
/// log there), and "Edge is not installed" is worth passing on as it is.
pub(crate) async fn open_browser(which: Browser, visible: bool) -> Result<(crate::browser::cdp::Cdp, Owned), String> {
    let (cdp, browser) =
        super::autorun_replay::open_real(which, visible).await.map_err(|e| format!("the browser did not open: {e}"))?;
    Ok((cdp, Owned(Some(browser))))
}

/// What a recording is for: where its path is saved, and who and which
/// browser the check signs in as.
pub struct RecordingFor {
    pub organization: String,
    pub project: String,
    pub module: String,
    /// The area's name, as typed (blank: the module's name).
    pub area: String,
    pub account: String,
    pub which: Browser,
    /// The path part of the page the recording began on, kept with the
    /// saved path (`ModulePath::start`).
    pub start: String,
}

/// The listening task: it owns the recording browser, and gives the claim
/// back with the clicks unless the browser was closed.
pub type Listening = tokio::task::JoinHandle<(Captured, Option<RecorderClaim>)>;

struct Recording {
    stop: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    task: Listening,
    about: RecordingFor,
}

static CURRENT: tokio::sync::Mutex<Option<Recording>> = tokio::sync::Mutex::const_new(None);

/// The menu preferences the recording browser had in force when the person
/// stopped (`menu_setup::read_preferences`), left by its listening task for
/// Stop to save with the area, as (setting name, on) pairs. One recording
/// runs at a time.
static RECORDED_PREFERENCES: std::sync::Mutex<Vec<(String, bool)>> = std::sync::Mutex::new(Vec::new());

fn set_recorded_preferences(read: Option<std::collections::BTreeMap<String, bool>>) {
    *RECORDED_PREFERENCES.lock().unwrap_or_else(|e| e.into_inner()) = read.map(|m| m.into_iter().collect()).unwrap_or_default();
}

/// The application mode the recording browser was in when the person stopped
/// (`menu_setup::read_mode`), kept the same way.
static RECORDED_MODE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn take_recorded_preferences() -> std::collections::BTreeMap<String, bool> {
    std::mem::take(&mut *RECORDED_PREFERENCES.lock().unwrap_or_else(|e| e.into_inner())).into_iter().collect()
}

/// The menu preferences and the mode in force in the recording browser right
/// now, for a project whose recipe names them: read where a recording
/// BEGINS, before the first click is captured. A dialog that cannot be read
/// gives no preferences (the area then keeps what it held,
/// `nav::keep_recorded_values`).
pub async fn read_start_state<D: crate::browser::cdp::Driver>(
    d: &mut D,
    recipe: &crate::autorun::recipe::SignInRecipe,
    timing: &Timing,
) -> (Option<std::collections::BTreeMap<String, bool>>, Option<String>) {
    let preferences = match recipe.menu_preferences.as_ref() {
        Some(prefs) => match crate::autorun::menu_setup::read_preferences(d, prefs, timing).await {
            Ok(read) => Some(read),
            Err(why) => {
                crate::applog::warn(format!("module recording: the menu preferences could not be read: {why}"));
                None
            }
        },
        None => None,
    };
    let mode = crate::autorun::menu_setup::read_mode(d, &recipe.modes, timing).await;
    (preferences, mode)
}

/// Whether a recording has been opened and not yet stopped or cancelled
/// (its browser may have been closed since).
pub async fn recording_is_open() -> bool {
    CURRENT.lock().await.is_some()
}

/// Used up by whoever asks: a Cancel that arrived while a Start was still
/// getting its browser ready. Asked under the Start's own slot lock, which
/// Cancel also holds while it decides, so neither can fall between.
pub(crate) fn take_cancel_pending() -> bool {
    CANCEL_PENDING.swap(false, Ordering::SeqCst)
}

/// Start's last step, once its browser is signed in and listening: a Cancel
/// that came in meanwhile wins, and then `start_listening` is never called -
/// it is dropped with whatever it owns, which closes the browser - and so
/// is the claim. Decided under the `CURRENT` lock, which Cancel takes too,
/// so a Cancel cannot fall between the look and the recording being put
/// there.
pub async fn open_the_recording(
    claim: RecorderClaim,
    about: RecordingFor,
    start_listening: impl FnOnce(RecorderClaim, Arc<AtomicBool>, Arc<AtomicBool>) -> Listening,
) -> Result<(), String> {
    let mut slot = CURRENT.lock().await;
    if CANCEL_PENDING.swap(false, Ordering::SeqCst) {
        crate::applog::info("Auto-run area recording cancelled while it was signing in");
        return Err(recorder::CANCELLED.to_string());
    }
    let stop = Arc::new(AtomicBool::new(false));
    let cancel = Arc::new(AtomicBool::new(false));
    let task = start_listening(claim, stop.clone(), cancel.clone());
    *slot = Some(Recording { stop, cancel, task, about });
    Ok(())
}

/// A recording whose browser was closed has ended on its own (and already
/// freed the slot); its leftovers must not stand in for a new one.
async fn drop_a_finished_recording() {
    let mut slot = CURRENT.lock().await;
    if slot.as_ref().is_some_and(|r| r.task.is_finished()) {
        *slot = None;
    }
}

#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct ModuleRecordResult {
    pub saved: bool,
    pub module: String,
    /// The area's name, as saved (the module's when none was given).
    pub area: String,
    /// Why nothing was saved; empty when `saved`.
    pub failure: String,
}

#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct ModuleTryResult {
    pub ok: bool,
    pub detail: String,
    /// The Try was cancelled - by this dialog or any other - so it says
    /// nothing about the path. The dialog shows it as stopped, not failed.
    pub cancelled: bool,
}

/// Said by a Try that was cancelled. A Try only checks a saved path, so
/// nothing was saved or lost - unlike a recording's `recorder::CANCELLED`.
pub const TRY_CANCELLED: &str = "the check was cancelled - the saved path was not changed";

pub(crate) fn now_iso() -> String {
    crate::commands::queue::iso_utc((crate::autorun::sessions::now_ms() / 1000) as i64)
}

/// Sign in, go home, and start listening. Ok is the path part of the page
/// the recording begins on (empty if the page would not say), kept with
/// the saved path so a run that signs in onto that page need not go home
/// again. The sign-in's own words can name the application's address, so
/// the person gets the same fixed sentences the check gives and the words
/// go to the log.
pub async fn prepare_to_record<D: Driver>(
    d: &mut D,
    root: &Path,
    recipe: &SignInRecipe,
    who: &Account,
    timing: &Timing,
    lease: &mut Held,
) -> Result<String, String> {
    lease.hold(root, &who.key).await?;
    let signed = signin::sign_in(d, root, recipe, who, timing).await;
    if !signed.ok {
        crate::applog::warn(format!(
            "module recording: signing in as {} did not work: {}",
            who.key,
            signin::redact(&signed.detail, who)
        ));
        return Err(if signed.harness { nav::SIGN_IN_BROWSER_SILENT } else { nav::SIGN_IN_FAILED }.to_string());
    }
    let home = nav::go_home(d, &nav::Home::of(recipe), timing).await;
    if !home.ok {
        // `go_home` words its failures without the address, and already
        // says it was the home page.
        return Err(format!("the recording could not start: {}", home.detail));
    }
    let start = match crate::browser::page::eval_value(d, "location.href").await {
        Ok(v) => nav::path_of(v.as_str().unwrap_or("")),
        Err(_) => String::new(),
    };
    recorder::arm(d).await.map_err(|e| {
        crate::applog::warn(format!("module recording: the listener could not be added: {e}"));
        WOULD_NOT_LISTEN.to_string()
    })?;
    Ok(start)
}

/// The recording itself, once its browser is listening: every click the
/// page reports is told to `tell` as a `RecordingEvent` (locator words
/// only), until Stop, Cancel or a closed browser. A closed browser ends the
/// recording with nothing to save, so its claim is dropped here and the
/// slot is free at once; otherwise the claim comes back for the caller to
/// hold through the check.
pub async fn listen<D: Driver>(
    d: &mut D,
    claim: RecorderClaim,
    stop: &AtomicBool,
    cancel: &AtomicBool,
    tell: &mut (dyn FnMut(RecordingEvent) + Send),
) -> (Captured, Option<RecorderClaim>) {
    let mut index = 0u32;
    let captured = recorder::capture(d, stop, cancel, &mut |seen| {
        tell(match seen {
            Ok(t) => {
                index += 1;
                RecordingEvent { kind: "click".into(), index, readable: t.describe(), detail: String::new(), password: false, in_menu: false }
            }
            Err(why) => RecordingEvent { kind: "unreadable".into(), index: 0, readable: String::new(), detail: why.to_string(), password: false, in_menu: false },
        })
    })
    .await;
    if captured.ended == Ended::Closed {
        drop(claim);
        tell(RecordingEvent {
            kind: "closed".into(),
            index: 0,
            readable: String::new(),
            detail: recorder::BROWSER_CLOSED.to_string(),
            password: false,
            in_menu: false,
        });
        return (captured, None);
    }
    (captured, Some(claim))
}

/// How often a check looks for a Cancel. A Cancel during a check finds no
/// recording to end, so it is left in `CANCEL_PENDING` and picked up here.
const CANCEL_POLL: std::time::Duration = std::time::Duration::from_millis(250);

/// Run `work` (a check, which holds the recorder's claim) until it ends or
/// a Cancel arrives, whichever is first. On a Cancel `work` is dropped where
/// it stands, and with it anything it borrowed a browser through - every
/// step of a check is bounded, but together they can take minutes, and the
/// person asked to stop now. The Cancel is used up, so it cannot also end
/// the next recording. `cancelled` is what a cancel says: a recording's
/// check and a Try say different things.
pub async fn unless_cancelled<T>(
    work: impl std::future::Future<Output = Result<T, String>>,
    cancelled: &'static str,
) -> Result<T, String> {
    let cancel_asked = async {
        loop {
            if CANCEL_PENDING.swap(false, Ordering::SeqCst) {
                return;
            }
            tokio::time::sleep(CANCEL_POLL).await;
        }
    };
    tokio::select! {
        out = work => out,
        () = cancel_asked => {
            crate::applog::info("Auto-run module path check cancelled");
            Err(cancelled.to_string())
        }
    }
}

/// Sign in fresh in a background browser and walk the path. The browser is
/// opened outside the race with Cancel: `open_real` holds it without a
/// guard until it answers, so dropping that mid-way would leave it running.
/// A Cancel pressed during the launch is still honoured, at the first look.
async fn check_in_fresh_browser(
    root: &Path,
    organization: &str,
    project: &str,
    account: &str,
    which: Browser,
    path: &ModulePath,
    cancelled: &'static str,
) -> Result<String, String> {
    let (recipe, who) = signin::prepare(root, organization, project, account)?;
    // The account first: one something else holds is refused before any
    // browser opens. Held until the check's browser is closed.
    let mut lease = Held::setup();
    lease.hold(root, &who.key).await?;
    let (mut cdp, browser) = open_browser(which, false).await?;
    let out = unless_cancelled(
        nav::check_path(&mut cdp, root, &recipe, &who, path, &super::autorun_replay::replay_timing(false), &mut lease),
        cancelled,
    )
    .await;
    drop(cdp);
    // `Owned`: the check's browser is killed here whichever way it ended.
    drop(browser);
    drop(lease);
    out
}

/// Open a visible browser, sign in as `account`, go home, and start
/// listening. Each captured click arrives as a `RecordingEvent`.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_record_start(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    module: String,
    area: String,
    account: String,
    browser_name: String,
    environment: String,
) -> Result<(), String> {
    let module = module.trim().to_string();
    if module.is_empty() {
        return Err("name the module first".to_string());
    }
    let area = area_to_record(&module, &area);
    drop_a_finished_recording().await;
    let claim = claim_the_recorder().await?;
    let root = super::autorun::root(&app)?;
    crate::commands::run_environment::refuse_if_moved_since(&root, &environment).await?;
    // A name another module holds is refused now, not after the person has
    // recorded and checked a path that could never be saved.
    nav::check_area_free(&nav::load_nav(&root, &organization, &project)?, &area, &module)?;
    let (recipe, who) = signin::prepare(&root, &organization, &project, &account)?;
    // The account first: one something else holds is refused before any
    // browser opens. Held until the recording browser is closed.
    let mut lease = Held::setup();
    lease.hold(&root, &who.key).await?;
    let which = Browser::from_name(&browser_name);
    let (mut cdp, browser) = open_browser(which, true).await?;
    let start = prepare_to_record(&mut cdp, &root, &recipe, &who, &Timing::supervised(), &mut lease).await?;
    // What the area is recorded in is what is in force where the recording
    // BEGINS, read before the first click is captured: a recording whose
    // clicks switch the mode (or change a preference) is for the state it
    // started in, which is where a fresh browser's check starts too. A
    // dialog that cannot be read leaves the preferences out.
    let (preferences, started_in) = read_start_state(&mut cdp, &recipe, &Timing::supervised()).await;
    set_recorded_preferences(preferences);
    *RECORDED_MODE.lock().unwrap_or_else(|e| e.into_inner()) = started_in;

    let about = RecordingFor { organization, project, module, area, account, which, start };
    open_the_recording(claim, about, move |claim, stop, cancel| {
        tokio::spawn(async move {
            let out = listen(&mut cdp, claim, &stop, &cancel, &mut |ev| {
                let _ = ev.emit(&app);
            })
            .await;
            drop(cdp);
            drop(browser);
            drop(lease);
            out
        })
    })
    .await?;
    crate::applog::info("Auto-run area recording started");
    Ok(())
}

/// Said by Stop while Start is still getting the recording browser ready:
/// there are no clicks to keep yet, and Stop does not also mean Cancel.
pub const NOT_OPEN_YET: &str =
    "the recording browser is still opening - wait for it, or press Cancel to stop the recording";

/// Stop, close the recording browser, replay the path in a fresh signed-in
/// browser, and save it only if every click found its one element and the
/// page ended where the recording did.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_record_stop(app: tauri::AppHandle) -> Result<ModuleRecordResult, String> {
    let rec = {
        let mut slot = CURRENT.lock().await;
        match slot.take() {
            Some(rec) => rec,
            None if recording_is_going() => return Err(NOT_OPEN_YET.to_string()),
            None => return Err("nothing is being recorded".to_string()),
        }
    };
    rec.stop.store(true, Ordering::SeqCst);
    let Recording { task, about: RecordingFor { organization, project, module, area, account, which, start }, .. } = rec;
    let (captured, _claim) = task.await.map_err(|e| {
        crate::applog::warn(format!("module recording: the recorder stopped unexpectedly: {e}"));
        RECORDER_FELL_OVER.to_string()
    })?;
    let path = match recorder::finish(&module, &area, captured, &now_iso()) {
        Ok(mut p) => {
            p.start = start;
            p.preferences = take_recorded_preferences();
            p.mode = RECORDED_MODE.lock().unwrap_or_else(|e| e.into_inner()).take();
            p
        }
        Err(failure) => return Ok(ModuleRecordResult { saved: false, module, area, failure }),
    };
    let root = super::autorun::root(&app)?;
    // A read that failed at the start leaves what the area already held.
    let mut path = path;
    nav::keep_recorded_values(&root, &organization, &project, &mut path);
    match check_in_fresh_browser(&root, &organization, &project, &account, which, &path, recorder::CANCELLED).await {
        Ok(_) => {
            let clicks = path.clicks.len();
            nav::put_path(&root, &organization, &project, path)?;
            crate::applog::info(format!("Auto-run area saved ({clicks} clicks)"));
            Ok(ModuleRecordResult { saved: true, module, area, failure: String::new() })
        }
        Err(failure) => Ok(ModuleRecordResult { saved: false, module, area, failure }),
    }
}

/// Close the recording browser and save nothing. While Start is still
/// signing in there is no recording yet: the Cancel is kept, and Start ends
/// with `recorder::CANCELLED` instead of opening one. The same kept Cancel
/// ends a check after Stop, or a Try, through `unless_cancelled`.
#[tauri::command]
#[specta::specta]
///
/// It ends a sign-in recording the same way, and a sign-in's Start or the
/// check before its save through the same kept Cancel. Both slots are
/// locked, module first, while it decides: each Start looks for the kept
/// Cancel under its own slot's lock, so none can fall between.
pub async fn auto_run_record_cancel() -> Result<(), String> {
    let (rec, sign_in) = {
        let mut slot = CURRENT.lock().await;
        let mut sign_in_slot = super::autorun_record_signin::CURRENT.lock().await;
        let rec = slot.take();
        let sign_in = sign_in_slot.take();
        // A recording whose browser was closed has already let the claim
        // go: whatever holds it now is a Start, a check or a Try.
        let live = rec.as_ref().is_some_and(|r| !r.task.is_finished())
            || sign_in.as_ref().is_some_and(|r| !r.is_finished());
        if !live && recording_is_going() {
            CANCEL_PENDING.store(true, Ordering::SeqCst);
        }
        (rec, sign_in)
    };
    if let Some(rec) = rec {
        rec.cancel.store(true, Ordering::SeqCst);
        // The task closes the browser before it gives the claim back, and
        // the claim is dropped with this result.
        let _ = rec.task.await;
    }
    if let Some(rec) = sign_in {
        rec.end().await;
    }
    Ok(())
}

/// Whether the recorder is held: by a recording, or by a Start, a check or
/// a Try still going. The Areas dialog asks when it opens - one it
/// replaced may have left any of these behind (the Auto Test section was
/// left mid-recording), and Cancel ends each of them. A recording whose
/// browser was closed has already let go, and Start tidies it away.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_recording_is_open() -> bool {
    recording_is_going()
}

/// The name an area is recorded under: the one typed, trimmed, or - when
/// none was typed - the module's.
pub fn area_to_record(module: &str, area: &str) -> String {
    match area.trim() {
        "" => module.trim().to_string(),
        a => a.to_string(),
    }
}

/// The saved area a Try addresses, by name: trimmed, case ignored. Its
/// module plays no part - two areas of one module are two paths.
pub fn area_to_try(nav: &nav::NavFile, area: &str) -> Result<ModulePath, String> {
    nav::find_area(nav, area).cloned().ok_or_else(|| nav::unrecorded_area(area))
}

/// The same check a recording must pass, on a saved area.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_try_module_path(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    area: String,
    account: String,
    browser_name: String,
    environment: String,
) -> Result<ModuleTryResult, String> {
    drop_a_finished_recording().await;
    let _claim = claim_the_recorder().await?;
    let root = super::autorun::root(&app)?;
    crate::commands::run_environment::refuse_if_moved_since(&root, &environment).await?;
    let nav_file = nav::load_nav(&root, &organization, &project)?;
    let path = area_to_try(&nav_file, &area)?;
    let which = Browser::from_name(&browser_name);
    Ok(match check_in_fresh_browser(&root, &organization, &project, &account, which, &path, TRY_CANCELLED).await {
        Ok(arrived) => ModuleTryResult { ok: true, cancelled: false, detail: format!("reached {arrived}") },
        Err(detail) => ModuleTryResult { ok: false, cancelled: detail == TRY_CANCELLED, detail },
    })
}
