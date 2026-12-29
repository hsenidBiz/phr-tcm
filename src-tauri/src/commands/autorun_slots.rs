//! Which Auto Test browser a bridge call uses.
//!
//! `slot_for` is asked once, at the top of the bridge's router
//! (`ai_bridge::route_as`), and the slot it answers is the one every handler
//! of that call locks and publishes to. The default caller (an older proxy, a
//! test, the person) always gets the main browser. One assistant alone does
//! too, exactly as before there were extra browsers; a second assistant that
//! opens one while a live assistant holds main gets a browser of its own, up
//! to three in all (`slot_for` has the rules).
//!
//! Beside that sit the bindings (which assistant a slot's browser is in use
//! by), the views the Assistants card shows and the card's commands.

use crate::autorun::agents::{self, AgentKey, Caller};
use crate::autorun::recent_calls::{self, RecentCall};
use crate::autorun::slots::{SlotNo, SLOT_COUNT};
use crate::commands::autorun::{session_slot, Session};
use std::sync::Mutex;

/// What a route does with a supervised browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    /// It may open one: a discovery's start, a replay.
    Open,
    /// It acts on the one the caller has, or ends it: a try, a discovery
    /// action, a release, a reset, a header.
    Act,
    /// It only reads the one the caller has: a page, a probe, the captured
    /// requests.
    Read,
}

/// What the route `method path` needs of a supervised browser. `None`: the
/// route uses no supervised browser (a file, Azure DevOps, the database, the
/// process-wide imported capture sets, or `/api-template-run`, which asks
/// `slot_if_any` itself).
pub fn need_of(method: &str, path: &str) -> Option<Need> {
    match (method, path) {
        ("POST", "/autorun-discover-start" | "/autorun-replay") => Some(Need::Open),
        (
            "POST",
            "/autorun-try"
            | "/autorun-discover-action"
            | "/autorun-discover-actions"
            | "/autorun-discover-area"
            | "/autorun-discover-end"
            | "/autorun-recording-start"
            | "/autorun-recording-stop"
            | "/autorun-setup-run"
            | "/autorun-replay-stop"
            | "/autorun-release"
            | "/autorun-reset"
            | "/autorun-cookies-clear"
            | "/autorun-headers"
            | "/autorun-cookies"
            | "/autorun-cookie"
            | "/seeder-cleanup"
            | "/seeder-cycle-drop"
            | "/api-template-send"
            | "/api-template-explore-undo",
        ) => Some(Need::Act),
        ("GET", "/autorun-page" | "/autorun-capture") => Some(Need::Read),
        (
            "POST",
            "/autorun-probe"
            | "/autorun-inspect"
            | "/autorun-requests"
            | "/autorun-requests-search"
            | "/autorun-request"
            | "/autorun-response"
            | "/autorun-response-body"
            | "/autorun-capture"
            | "/autorun-requests-export"
            | "/autorun-component-save"
            | "/autorun-validation-rule"
            | "/autorun-explore-change"
            | "/seeder-cycles",
        ) => Some(Need::Read),
        _ => None,
    }
}

/// Said to an assistant that opens a browser when every browser there can be
/// is open already.
pub const ALL_BROWSERS_OPEN: &str = "The most Auto Test browsers allowed at once are open already - wait for another assistant to finish, or ask the person to release one on the Auto Test screen";

/// Said to an assistant that acts on or reads a browser when it has none and
/// main is another assistant's.
pub const NO_BROWSER_OF_YOURS: &str = "you have no Auto Test browser - start_autorun_discovery or replay_autorun_to_step opens one (another assistant is using the main one)";

/// Said, once, to an assistant whose own browser was released because it made
/// no call for `IDLE_RELEASE_MS`: its next call that acts on or reads a
/// browser, in place of the usual refusal.
pub const IDLE_RELEASED: &str =
    "your Auto Test browser was released after it sat with no call from you (10 minutes for a named subagent, 30 for any other) - start a discovery or replay again";

/// Does this call read a capture set that was imported (`from` names one)?
/// Such a read answers from the imported sets and uses no browser, so it needs
/// no slot: an assistant with no browser of its own is not refused it. A body
/// that cannot be read is answered 400 before any browser is used too. The
/// same read of the live capture (no `from`, or `from: live`) is as `need_of`
/// says.
pub fn reads_an_imported_set(method: &str, path: &str, body: &str) -> bool {
    use crate::autorun::capture_tools as ct;
    if method != "POST"
        || !matches!(
            path,
            "/autorun-requests" | "/autorun-requests-search" | "/autorun-request" | "/autorun-response" | "/autorun-response-body"
        )
    {
        return false;
    }
    match ct::args_of(body) {
        Err(_) => true,
        Ok(args) => ct::from_of(&args).map_or(true, |from| from.is_some()),
    }
}

/// Where slot `n`'s window opens: the main browser's is wherever the browser
/// puts it, and each extra one is offset from the one before so the windows
/// are never exactly stacked. The step is small enough that the last slot's
/// window (a 1280 x 720 page plus its chrome) still fits a 1920 x 1080 screen.
pub fn window_position(n: SlotNo) -> Option<(i32, i32)> {
    (!n.is_main()).then(|| {
        let step = 30 * i32::from(n.0);
        (step, step)
    })
}

/// The browser `caller` uses for a route that `need`s one.
///
/// 1. The default caller gets main, and no binding changes.
/// 2. An assistant bound to a slot gets that slot.
/// 3. An unbound assistant gets main when nobody holds it, when this
///    assistant does, or when the assistant that does has gone (is not live):
///    an Open or an Act binds it.
/// 4. Main is another live assistant's. An Open takes the lowest extra
///    browser with no binding and no session (one being worked in is not
///    free), binding it to this assistant in the same step; with none left
///    it is refused (`ALL_BROWSERS_OPEN`). An Act or a Read is refused
///    (`NO_BROWSER_OF_YOURS`): it has no browser to act on.
///
/// An assistant whose browser was released for idleness (`ReleaseWhy::Idle`)
/// is told so once first: its next Act or Read, while it holds no browser,
/// is refused with `IDLE_RELEASED` (409), after which the rules above apply
/// as usual. An Open, and any call that finds it bound, drops the notice.
///
/// So one assistant alone, an older proxy and the person see no change.
pub fn slot_for(caller: &Caller, need: Need) -> Result<SlotNo, (u16, String)> {
    slot_for_with(caller, need, &slot_is_empty)
}

/// `slot_for`, with what each extra browser holds given: `is_empty(n)` says
/// slot `n` has no session and nothing working in it. Rule 4 gives out only a
/// slot that is empty and unbound, so a test can say a slot is not.
pub fn slot_for_with(caller: &Caller, need: Need, is_empty: &dyn Fn(SlotNo) -> bool) -> Result<SlotNo, (u16, String)> {
    slot_for_limited(caller, need, is_empty, crate::app_settings::autorun_browser_limit())
}

/// `slot_for_with`, with how many browsers may be open at once (main
/// included) given: an assistant is handed an extra browser only while fewer
/// than `limit - 1` extras are in use (open, or reserved by an assistant).
/// Lowering the limit closes nothing; it only stops new ones. The main
/// browser is never refused for it.
pub fn slot_for_limited(
    caller: &Caller,
    need: Need,
    is_empty: &dyn Fn(SlotNo) -> bool,
    limit: u8,
) -> Result<SlotNo, (u16, String)> {
    let Caller::Agent(key) = caller else {
        return Ok(SlotNo::MAIN);
    };
    // Looked at before the bindings are locked (a briefly busy lock is waited
    // out): a slot nobody is bound to has a session only if one was left.
    let empty = (need == Need::Open).then(|| SlotNo::extras().map(is_empty));
    let mut t = bindings();
    if let Some(i) = t.bound.iter().position(|b| b.as_ref() == Some(key)) {
        let _ = take_idle_notice(key);
        return Ok(SlotNo(i as u8));
    }
    // Having been told (or, for an Open, having started again) ends the notice.
    if take_idle_notice(key) && need != Need::Open {
        return Err((409, IDLE_RELEASED.to_string()));
    }
    if main_is_free_for(&t, key) {
        if need != Need::Read {
            t.bound[SlotNo::MAIN.index()] = Some(key.clone());
        }
        return Ok(SlotNo::MAIN);
    }
    if need != Need::Open {
        return Err((409, NO_BROWSER_OF_YOURS.to_string()));
    }
    let empty = empty.unwrap_or_default();
    let allowed = usize::from(crate::app_settings::clamp_autorun_browsers(limit)) - 1;
    let in_use = SlotNo::extras().iter().zip(empty).filter(|(n, e)| !e || t.bound[n.index()].is_some()).count();
    if in_use >= allowed {
        return Err((409, ALL_BROWSERS_OPEN.to_string()));
    }
    for (n, empty) in SlotNo::extras().into_iter().zip(empty) {
        if empty && t.bound[n.index()].is_none() {
            t.bound[n.index()] = Some(key.clone());
            return Ok(n);
        }
    }
    Err((409, ALL_BROWSERS_OPEN.to_string()))
}

/// After an Open (a discovery's start, a replay) answered `status` in slot
/// `n` for the assistant `holder`: an answer of 400 or more that left an extra
/// browser with nothing open in it gives it back, so a refused or failed Open
/// (bad request, unknown account, a browser that would not start) never
/// leaves it reserved with no browser. Main is never freed this way, a slot
/// with a browser in it, or being worked in, is left alone, and so is one
/// another assistant has by now.
pub fn free_extra_if_unused(n: SlotNo, holder: Option<&AgentKey>, status: u16) {
    let Some(key) = holder else { return };
    if status < 400 || n.is_main() || !slot_is_empty(n) {
        return;
    }
    let mut t = bindings();
    if t.bound[n.index()].as_ref() == Some(key) && t.held[n.index()].is_none() {
        t.bound[n.index()] = None;
    }
}

/// The opening lock: coordination between a browser opening and the few
/// things that must see every slot still. Not a cache. An open reads it for
/// as long as it goes and never waits for it (`open_into` takes
/// `opening().try_read()` while it holds its slot's lock, and is refused at
/// once when a write has it). The environment save and switch and Release all
/// write it, and then lock every slot's session in order 0, 1, 2. So a browser
/// cannot start halfway through either, and the two never wait on each other
/// (an open holding a slot's lock would otherwise wait for the write while the
/// write waited for that slot).
pub fn opening() -> &'static tokio::sync::RwLock<()> {
    static OPENING: tokio::sync::RwLock<()> = tokio::sync::RwLock::const_new(());
    &OPENING
}

/// Said to an open that meets the environment being switched or every Auto
/// Run browser being released.
pub const OPEN_WHILE_SWITCHING: &str =
    "the Auto Test browsers are being released or the environment is being switched - try again in a moment";

/// No browser is open in extra slot `n`, and nothing is working in it.
fn slot_is_empty(n: SlotNo) -> bool {
    crate::commands::autorun::try_lock_briefly(session_slot(n)).is_some_and(|slot| slot.is_none())
}

/// May `key` use main (rule 3 of `slot_for`): nobody holds it, `key` does, or
/// the assistant that does has gone.
fn main_is_free_for(t: &Table, key: &AgentKey) -> bool {
    match &t.bound[SlotNo::MAIN.index()] {
        None => true,
        Some(holder) => holder == key || !agents::is_live(holder),
    }
}

/// The caller's slot when it has one, else `None`, and never a refusal or a
/// binding: for the routes that use a browser only when the caller has one
/// (`/api-template-run`, `/autorun-script`, the guide). The default caller
/// has main; an assistant has its own slot, or main when `slot_for` would
/// give it that.
pub fn slot_if_any(caller: &Caller) -> Option<SlotNo> {
    let Caller::Agent(key) = caller else {
        return Some(SlotNo::MAIN);
    };
    let t = bindings();
    if let Some(i) = t.bound.iter().position(|b| b.as_ref() == Some(key)) {
        return Some(SlotNo(i as u8));
    }
    main_is_free_for(&t, key).then_some(SlotNo::MAIN)
}

// ---------------------------------------------------------------------------
// Bindings: which assistant a slot's browser is in use by
// ---------------------------------------------------------------------------

/// The assistant each slot's browser is in use by, if any. Coordination
/// state, not a cache: it says who holds a browser right now, so nothing
/// here may be stored on disk or kept across a restart, and nothing else in
/// the app may keep a second copy of it (the same rule as `IMPORTING` in
/// `commands/autorun/session.rs`). One `static` mutex, never held across an await.
/// An agent is bound to at most one slot.
static BINDINGS: Mutex<Table> =
    Mutex::new(Table { bound: [const { None }; SLOT_COUNT], held: [const { None }; SLOT_COUNT], last: [const { None }; SLOT_COUNT] });

struct Table {
    /// Who each slot's browser is in use by.
    bound: [Option<AgentKey>; SLOT_COUNT],
    /// The assistant whose open is replacing the browser in a slot right now
    /// (`hold_binding`): that slot's unbind leaves its binding alone.
    held: [Option<AgentKey>; SLOT_COUNT],
    /// The assistant each slot's browser was last let go from, and when: the
    /// person's Release of a slot nobody holds any more still ends the claims
    /// that assistant made before it let go (`last_unbound`).
    last: [Option<(AgentKey, u64)>; SLOT_COUNT],
}

fn bindings() -> std::sync::MutexGuard<'static, Table> {
    BINDINGS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The assistant slot `n`'s browser is in use by.
pub fn bound(n: SlotNo) -> Option<AgentKey> {
    bindings().bound[n.index()].clone()
}

/// The slot `key` is bound to.
pub fn slot_of(key: &AgentKey) -> Option<SlotNo> {
    bindings().bound.iter().position(|b| b.as_ref() == Some(key)).map(|i| SlotNo(i as u8))
}

/// Slot `n`'s browser is in use by `key` from now on, and `key` is bound
/// to no other slot. Whoever held `n` before no longer does.
pub fn bind(n: SlotNo, key: &AgentKey) {
    let mut t = bindings();
    for held in t.bound.iter_mut() {
        if held.as_ref() == Some(key) {
            *held = None;
        }
    }
    t.bound[n.index()] = Some(key.clone());
}

/// Slot `n`'s browser is bound to `key` if nobody holds it, `key` holds no
/// other and `key` is still live: after an open, in case the slot was let go
/// on the way. An assistant the sweeper unbound while its open ran is not
/// bound again, for nothing would free the slot after that.
pub fn bind_if_free(n: SlotNo, key: &AgentKey) {
    let mut t = bindings();
    if agents::is_live(key) && t.bound[n.index()].is_none() && !t.bound.iter().any(|b| b.as_ref() == Some(key)) {
        t.bound[n.index()] = Some(key.clone());
    }
}

/// Slot `n`'s browser is in use by nobody - unless an assistant's open is
/// replacing it right now (`hold_binding`), whose binding stays.
pub fn unbind(n: SlotNo) {
    unbind_noting(n, None);
}

/// `unbind`, and when `idle_of` names the assistant whose browser was let go
/// for idleness, its notice (`take_idle_notice`) is left in the same step, so
/// no call of its sees the browser gone without being told why. Bindings
/// first, then the notices.
fn unbind_noting(n: SlotNo, idle_of: Option<&AgentKey>) {
    unbind_noting_if(n, idle_of, &|| true);
}

/// `unbind_noting`, done only if `still` (asked under the bindings lock, so
/// no binding can change between the question and the unbind) says so.
/// Whether it unbound.
fn unbind_noting_if(n: SlotNo, idle_of: Option<&AgentKey>, still: &dyn Fn() -> bool) -> bool {
    let mut t = bindings();
    if !still() {
        return false;
    }
    let kept = t.held[n.index()].is_some() && t.held[n.index()] == t.bound[n.index()];
    if !kept {
        if let Some(was) = t.bound[n.index()].take() {
            t.last[n.index()] = Some((was, crate::autorun::sessions::now_ms()));
        }
        if let Some(key) = idle_of {
            let mut notices = idle_notices();
            if !notices.contains(key) {
                notices.push(key.clone());
            }
        }
    }
    !kept
}

/// The assistant `key` is opening a browser in slot `n`, closing the one
/// there first: while the returned hold lives, closing that browser leaves
/// the slot bound to `key` (an unbind of the slot does nothing), so there is
/// no moment in which another assistant's call finds the slot free and takes
/// it. Taken under the slot's session lock, by the paths that open a browser
/// for an assistant, and let go (dropped) when the open is over.
pub fn hold_binding(n: SlotNo, key: &AgentKey) -> BindingHold {
    bindings().held[n.index()] = Some(key.clone());
    BindingHold(n)
}

/// An assistant's open is replacing the browser in a slot (`hold_binding`).
#[must_use = "the binding is held only while this lives"]
pub struct BindingHold(SlotNo);

impl Drop for BindingHold {
    fn drop(&mut self) {
        bindings().held[self.0.index()] = None;
    }
}

/// `key` holds no browser.
pub fn unbind_agent(key: &AgentKey) {
    let mut t = bindings();
    for i in 0..SLOT_COUNT {
        if t.bound[i].as_ref() == Some(key) {
            t.bound[i] = None;
            t.last[i] = Some((key.clone(), crate::autorun::sessions::now_ms()));
        }
    }
}

/// The assistant slot `n`'s browser was last let go from, and when, if it
/// is bound to no slot now: what the person's Release of a slot nobody
/// holds ends the claims of (`claims::release_before`). Taken: it ends them
/// once.
pub fn take_last_unbound(n: SlotNo) -> Option<(AgentKey, u64)> {
    let mut t = bindings();
    let (key, ms) = t.last[n.index()].clone()?;
    if t.bound.iter().any(|b| b.as_ref() == Some(&key)) {
        return None;
    }
    t.last[n.index()] = None;
    Some((key, ms))
}

/// Every binding and every remembered reading of a slot (tests).
pub fn clear() {
    let mut t = bindings();
    t.bound = [const { None }; SLOT_COUNT];
    t.held = [const { None }; SLOT_COUNT];
    t.last = [const { None }; SLOT_COUNT];
    drop(t);
    release_retries().clear();
    idle_notices().clear();
    for f in FACTS.iter() {
        *f.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// The extra slots whose release for a gone assistant found the browser busy
/// (`BROWSER_BUSY`), with the assistant they were bound to. An agent is past
/// its grace in one sweep only, so these are asked again on each later sweep
/// until released or bound to someone else. Coordination state, not a cache:
/// in memory only, gone when the app closes.
static RELEASE_RETRIES: Mutex<Vec<(SlotNo, AgentKey)>> = Mutex::new(Vec::new());

fn release_retries() -> std::sync::MutexGuard<'static, Vec<(SlotNo, AgentKey)>> {
    RELEASE_RETRIES.lock().unwrap_or_else(|e| e.into_inner())
}

/// A browser whose assistant (not a named subagent: `idle_after`) made no call
/// for this long is released (`idle_slots`).
pub const IDLE_RELEASE_MS: u64 = 30 * 60 * 1000;

/// A named subagent's browser (the main one too, when an assistant opened it)
/// and case holds are let go after this long without a call from it.
pub const NAMED_IDLE_RELEASE_MS: u64 = agents::NAMED_HOLD_MS;

/// How long `key` may make no call before its browser is let go: a named
/// subagent's `NAMED_IDLE_RELEASE_MS`, any other assistant's `IDLE_RELEASE_MS`.
pub fn idle_after(key: &AgentKey) -> u64 {
    if key.name.is_some() {
        NAMED_IDLE_RELEASE_MS
    } else {
        IDLE_RELEASE_MS
    }
}

/// The assistants whose own browser was released for idleness and who have
/// not yet been told (`slot_for`). Coordination state, not a cache: in
/// memory only, gone when the app closes, never shown to anyone but the
/// assistant it is about. Never held across an await. When this and the
/// bindings are both held, the bindings are taken first. A notice is added
/// only by a successful idle release and dropped by that assistant's next
/// call, so the set holds at most one key for each assistant that held an
/// extra browser and never called again.
static IDLE_NOTICES: Mutex<Vec<AgentKey>> = Mutex::new(Vec::new());

fn idle_notices() -> std::sync::MutexGuard<'static, Vec<AgentKey>> {
    IDLE_NOTICES.lock().unwrap_or_else(|e| e.into_inner())
}

/// Once after `key`'s browser was released for idleness, true; then false.
pub fn take_idle_notice(key: &AgentKey) -> bool {
    let mut notices = idle_notices();
    let before = notices.len();
    notices.retain(|k| k != key);
    notices.len() != before
}

/// The slots bound to an assistant whose last call, live or gone, is
/// `idle_after` or more before `now_ms`. Main is among them only when a named
/// subagent holds it and an assistant opened its browser: a browser the person
/// opened is never let go this way. An assistant the registry has forgotten
/// counts as idle. A slot with a replay or a batch going, or whose session
/// lock is held (a call is going), is not idle.
pub fn idle_extras(now_ms: u64) -> Vec<SlotNo> {
    idle_slots(now_ms).into_iter().map(|j| j.slot).collect()
}

/// A slot judged idle, with what it was judged on: the assistant it
/// was bound to and that assistant's last call (`None`: the registry had
/// forgotten it). The release refuses unless both are still so once it holds
/// the slot's lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdleSlot {
    pub slot: SlotNo,
    pub key: AgentKey,
    pub last_ms: Option<u64>,
}

/// `idle_extras`, with what each was judged on.
pub fn idle_slots(now_ms: u64) -> Vec<IdleSlot> {
    idle_slots_with(now_ms, &main_opened_by_assistant)
}

/// Is the main browser one an assistant opened? A browser the person opened,
/// or none open, is not.
fn main_opened_by_assistant() -> bool {
    session_slot(SlotNo::MAIN)
        .try_lock()
        .is_ok_and(|slot| slot.as_ref().is_some_and(|s| s.opened_by == crate::commands::autorun::OpenedBy::Assistant))
}

/// Is something going in slot `n`: a replay (the person's too), a batch or a
/// call holding its session lock? One predicate for the browser's idle check
/// and for the claims of the agent that holds it.
pub fn slot_busy(n: SlotNo) -> bool {
    crate::autorun::replay_to::state(n).is_running()
        || crate::ai_bridge::batch_going(n)
        || session_slot(n).try_lock().is_err()
}

/// Is a browser of `key`'s in use (`slot_busy`)?
pub fn agent_busy(key: &AgentKey) -> bool {
    slot_of(key).is_some_and(slot_busy)
}

/// `idle_slots`, with whether an assistant opened the main browser given.
pub fn idle_slots_with(now_ms: u64, main_by_assistant: &dyn Fn() -> bool) -> Vec<IdleSlot> {
    SlotNo::all()
        .into_iter()
        .filter_map(|n| {
            let key = bound(n)?;
            if n.is_main() && !(key.name.is_some() && main_by_assistant()) {
                return None;
            }
            let last_ms = agents::info(&key).map(|i| i.last_ms);
            let quiet_for = last_ms.map_or(u64::MAX, |last| now_ms.saturating_sub(last));
            (quiet_for >= idle_after(&key) && !slot_busy(n)).then_some(IdleSlot { slot: n, key, last_ms })
        })
        .collect()
}

/// Releases every idle browser (`idle_slots`) as the person's release
/// does, and leaves each assistant a notice of why. The releases never wait
/// for a slot's lock (`release_idle_slot`), so the sweep is not held; a
/// browser still idle next time is asked again by the next sweep. Called by
/// the sweeper after every sweep.
pub async fn release_idle(now_ms: u64) {
    let idle = idle_slots(now_ms);
    let _ = futures::future::join_all(idle.iter().map(release_idle_slot)).await;
}

/// Lets go of a browser judged idle (`idle_slots`), only if it is
/// still the same assistant's, that assistant has made no call since, and no
/// replay, batch or call is going in it: a browser in use is refused
/// (`BROWSER_BUSY`) with nothing stopped, the binding kept and no notice
/// left. It never waits for the slot's lock. The slot is unbound and the
/// assistant's notice is left in one step, so its next call hears why before
/// anything else (`slot_for`).
pub async fn release_idle_slot(j: &IdleSlot) -> Result<String, String> {
    let busy = || Err(crate::commands::autorun::BROWSER_BUSY.to_string());
    let n = j.slot;
    let unchanged = || bound(n).as_ref() == Some(&j.key) && agents::info(&j.key).map(|i| i.last_ms) == j.last_ms;
    let working = || crate::autorun::replay_to::state(n).is_running() || crate::ai_bridge::batch_going(n);
    // Read first: the label is kept in the registry until its next sweep.
    let who = whose(n);
    if working() || !unchanged() {
        return busy();
    }
    let Ok(mut slot) = session_slot(n).try_lock() else { return busy() };
    if working() || !unchanged() {
        return busy();
    }
    // The main browser is let go only when an assistant opened it.
    // ... and held by a named subagent (`idle_slots_with`).
    if n.is_main()
        && (j.key.name.is_none()
            || !slot.as_ref().is_some_and(|s| s.opened_by == crate::commands::autorun::OpenedBy::Assistant))
    {
        return busy();
    }
    let answer = release_answer_in(&mut slot, &who).await;
    crate::commands::autorun::publish_discovery_in(n, &slot);
    crate::commands::autorun::publish_overrides_in(n, &slot);
    if slot.is_none() {
        crate::commands::autorun::tell_panes_closed_in(n);
    }
    drop(slot);
    // Unbound only if the assistant has made no call since it was judged
    // (checked under the bindings lock, so another assistant cannot take the
    // slot in between); its claims go only then, and only the ones it made
    // before that last call.
    let quiet = || agents::info(&j.key).map(|i| i.last_ms) == j.last_ms;
    if unbind_noting_if(n, Some(&j.key), &quiet) {
        crate::autorun::claims::release_before(&j.key, j.last_ms);
    }
    crate::applog::info(format!("Auto Test: released {who} (no call for {} minutes or more)", idle_after(&j.key) / 60_000));
    Ok(answer)
}

/// An agent that has gone past its grace (`agents::Sweep::past_grace`) holds
/// no browser: a main binding is only cleared (the browser stays as it is),
/// and an extra browser bound to it is released as the person's release does
/// (`release_slot`, its replay stopped through that slot's own cancel first).
/// Its claims end and its writing-job entries are forgotten, as its goodbye
/// would have. A quiet one (`agents::Sweep::quiet`: no call for an hour, no
/// session seen to end) no longer holds the main browser; an extra browser it
/// holds is left to the idle release, and its claims time out. A release that
/// found the browser busy is tried again on each later sweep. Called by the
/// sweeper after every sweep.
pub async fn on_sweep(s: &agents::Sweep) {
    on_sweep_within(s, crate::commands::autorun::RELEASE_WAIT).await;
}

/// `on_sweep`, each release waiting at most `wait` for its slot's lock. The
/// releases run side by side, so the sweep takes one wait at most however
/// many extra browsers are let go.
pub async fn on_sweep_within(s: &agents::Sweep, wait: std::time::Duration) {
    // An assistant no longer listed keeps no record of its tool calls. One
    // that called again since the sweep looked is listed, and keeps them.
    for key in s.newly_gone.iter().chain(&s.quiet).chain(&s.forgotten) {
        if !agents::is_live(key) {
            recent_calls::forget(key);
        }
    }
    let mut releases: Vec<(SlotNo, AgentKey)> = Vec::new();
    for key in &s.past_grace {
        crate::ai_bridge::forget_writing_jobs_of(&key.id);
        crate::autorun::claims::end_for(key);
        let mut t = bindings();
        if t.bound[SlotNo::MAIN.index()].as_ref() == Some(key) {
            t.bound[SlotNo::MAIN.index()] = None;
        }
        for n in SlotNo::extras() {
            if t.bound[n.index()].as_ref() == Some(key) {
                releases.push((n, key.clone()));
            }
        }
    }
    // The releases an earlier sweep could not make, while the slot is still
    // the gone assistant's.
    let again = std::mem::take(&mut *release_retries());
    for (n, key) in again {
        if bound(n).as_ref() == Some(&key) && !releases.contains(&(n, key.clone())) {
            releases.push((n, key));
        }
    }
    {
        let mut t = bindings();
        for key in &s.quiet {
            if t.bound[SlotNo::MAIN.index()].as_ref() == Some(key) {
                t.bound[SlotNo::MAIN.index()] = None;
            }
        }
    }
    let answers =
        futures::future::join_all(releases.iter().map(|(n, _)| release_slot_within(*n, ReleaseWhy::SessionEnded, wait)))
            .await;
    let mut failed = release_retries();
    for ((n, key), answer) in releases.into_iter().zip(answers) {
        if answer.is_err() {
            failed.push((n, key));
        }
    }
}

// ---------------------------------------------------------------------------
// Views: what the Assistants card shows
// ---------------------------------------------------------------------------

/// What an assistant is doing in its browser.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AgentActivity {
    Idle,
    Discovering { area: Option<String> },
    Mapping { modules: Vec<String> },
    Exploring,
    Replaying { case_id: i32, step: i32, of: i32 },
    /// Its browser is busy with something not known (a call going).
    Working,
}

/// One connected assistant, as the card shows it. Carries neither the
/// agent's id nor its pid, and no login, host or address: the account is
/// the key the browser's lease holds.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct AgentView {
    pub label: String,
    pub client: Option<String>,
    /// The browser slot it is bound to.
    pub slot: Option<u8>,
    /// Its slot is an extra one, not the main browser.
    pub own_browser: bool,
    /// Which browser it is (`Browser::label`), when its slot has a session.
    pub browser: Option<String>,
    /// The account key its slot's lease holds, never a login.
    pub account: Option<String>,
    pub activity: AgentActivity,
    /// Whole minutes since its last call.
    pub idle_minutes: u32,
    /// Its slot's browser has changes set for testing.
    pub changed_for_testing: bool,
    /// Its slot's browser stops the page's saves.
    pub saves_blocked: bool,
    /// Its slot runs an assistant's replay or a batch, which Stop ends.
    pub can_stop: bool,
    /// Its last few tool calls, newest first: names and outcomes only.
    pub recent_calls: Vec<RecentCall>,
}

/// What was last read from a slot's session. A busy slot (a replay, a step,
/// a call holding its lock) is never waited for: it reports what was read
/// last. A reading of what the slot held, kept only so the card never waits
/// on a lock; each slot's is replaced by every successful reading and
/// emptied by `clear`. Not shared data, not saved.
#[derive(Debug, Clone, Default)]
struct SlotFacts {
    /// What the session says (a replay is read from the slot's replay state,
    /// which needs no lock).
    activity: Option<AgentActivity>,
    browser: Option<String>,
    account: Option<String>,
    saves_blocked: bool,
}

static FACTS: [Mutex<Option<SlotFacts>>; SLOT_COUNT] = [const { Mutex::new(None) }; SLOT_COUNT];

fn facts_of(slot: &Option<Session>) -> SlotFacts {
    let Some(s) = slot.as_ref() else {
        return SlotFacts { activity: Some(AgentActivity::Idle), ..SlotFacts::default() };
    };
    let activity = match s.discovery.as_ref() {
        None => AgentActivity::Idle,
        Some(d) => match (&d.mapping, &d.explore) {
            (Some(m), _) => AgentActivity::Mapping { modules: m.modules.clone() },
            (None, Some(_)) => AgentActivity::Exploring,
            (None, None) => AgentActivity::Discovering { area: d.area.clone() },
        },
    };
    SlotFacts {
        activity: Some(activity),
        browser: Some(s.kind.label().to_string()),
        account: s.lease.account().map(str::to_string),
        saves_blocked: s.cdp.is_guarding_saves(),
    }
}

/// Slot `n`'s session read without waiting; a busy slot answers what was
/// read last, `None` when nothing was read yet.
fn slot_facts(n: SlotNo) -> Option<SlotFacts> {
    let mut kept = FACTS[n.index()].lock().unwrap_or_else(|e| e.into_inner());
    match session_slot(n).try_lock() {
        Ok(slot) => {
            let facts = facts_of(&slot);
            *kept = Some(facts.clone());
            Some(facts)
        }
        Err(_) => kept.clone(),
    }
}

/// What the replay going in slot `n` is, when it is an assistant's: the
/// person's replay is never shown as an assistant's.
fn replaying(n: SlotNo) -> Option<AgentActivity> {
    let replay = crate::autorun::replay_to::state(n);
    if !replay.assistants_replay_running() {
        return None;
    }
    let (case_id, _target) = crate::ai_bridge::assistant_replay_of(n)?;
    Some(replaying_activity(case_id, replay.progress()))
}

/// An assistant's replay of `case_id` that is on step `progress.0` of
/// `progress.1`. Before its first step begins that is honestly `0 of 0`:
/// the step it was asked to reach is where it stops, not a step it is on.
pub fn replaying_activity(case_id: i32, progress: (i32, i32)) -> AgentActivity {
    AgentActivity::Replaying { case_id, step: progress.0, of: progress.1 }
}

/// The agents `agents::live()` lists, by number, each with what its slot's
/// browser holds. Slot facts are read with `try_lock` only; a busy slot
/// reports its last known activity, `Working` when none is known.
pub fn agent_views(now_ms: u64) -> Vec<AgentView> {
    agents::live()
        .into_iter()
        .map(|info| {
            let idle_minutes = u32::try_from(now_ms.saturating_sub(info.last_ms) / 60_000).unwrap_or(u32::MAX);
            let base = AgentView {
                label: info.label,
                client: info.client,
                slot: None,
                own_browser: false,
                browser: None,
                account: None,
                activity: AgentActivity::Idle,
                idle_minutes,
                changed_for_testing: false,
                saves_blocked: false,
                can_stop: false,
                recent_calls: recent_calls::of(&info.key),
            };
            let Some(n) = slot_of(&info.key) else { return base };
            let facts = slot_facts(n);
            let activity = replaying(n).or_else(|| facts.as_ref().and_then(|f| f.activity.clone()));
            AgentView {
                slot: Some(n.0),
                own_browser: !n.is_main(),
                browser: facts.as_ref().and_then(|f| f.browser.clone()),
                account: facts.as_ref().and_then(|f| f.account.clone()),
                // The activity is read, not assumed: a busy slot nobody has
                // read yet is working at something.
                activity: activity.unwrap_or(AgentActivity::Working),
                changed_for_testing: !crate::commands::autorun::overrides_now_in(n).is_empty(),
                saves_blocked: facts.as_ref().is_some_and(|f| f.saves_blocked),
                can_stop: crate::autorun::replay_to::state(n).assistants_replay_running()
                    || crate::ai_bridge::batch_going(n),
                ..base
            }
        })
        .collect()
}

/// The views if they differ from `last` (the ones sent before), which then
/// become `last`.
pub fn next_views_to_send(last: &mut Vec<AgentView>, now_ms: u64) -> Option<Vec<AgentView>> {
    let views = agent_views(now_ms);
    if views == *last {
        return None;
    }
    *last = views.clone();
    Some(views)
}

/// Every second, send `AutorunAgentsChanged` when the views differ from the
/// last ones sent: so the event goes at most once a second, and a change
/// site needs to tell no one. Started once, beside `set_discovery_events`;
/// a second call does nothing.
pub fn spawn_agents_watch(app: tauri::AppHandle) {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        tauri::async_runtime::spawn(async move {
            use tauri_specta::Event as _;
            let mut last: Vec<AgentView> = Vec::new();
            let mut last_trial = crate::autorun::signin_trial::current();
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                let changed = next_views_to_send(&mut last, crate::autorun::sessions::now_ms());
                let trial = crate::autorun::signin_trial::current();
                if changed.is_some() || trial != last_trial {
                    let agents = changed.unwrap_or_else(|| last.clone());
                    last_trial = trial.clone();
                    let _ = crate::events::AutorunAgentsChanged { agents, trial }.emit(&app);
                }
            }
        });
    });
}

// ---------------------------------------------------------------------------
// The card's commands
// ---------------------------------------------------------------------------

/// Said for a slot number from `SLOT_COUNT` up.
pub const NO_SUCH_BROWSER: &str = "that Auto Test browser is not open any more";

/// Said by Release when the browser it let go is one the person opened.
pub const PERSONS_BROWSER_KEPT: &str =
    "the main Auto Test browser was opened by you, so it stays open - the assistant no longer uses it";

fn slot_numbered(n: u8) -> Result<SlotNo, String> {
    SlotNo::from_number(n).ok_or_else(|| NO_SUCH_BROWSER.to_string())
}

/// The assistants connected now, and what each is doing.
#[tauri::command]
#[specta::specta]
pub fn auto_run_agents() -> Vec<AgentView> {
    agent_views(crate::autorun::sessions::now_ms())
}

/// The sign-in trial running now, by environment name only. No Stop: nothing
/// cancels a trial safely.
#[tauri::command]
#[specta::specta]
pub fn auto_run_sign_in_trial() -> Option<crate::autorun::signin_trial::SignInTrial> {
    crate::autorun::signin_trial::current()
}

/// Stop what slot `slot`'s assistant is doing: its replay (never the
/// person's), and a batch of discovery actions, at their next look. The
/// assistant's browser stays as it is.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_stop_agent(slot: u8) -> Result<(), String> {
    let n = slot_numbered(slot)?;
    // Only an assistant's replay: the person's own, which a card showing Stop
    // may be a second behind, is never stopped from here.
    let replay = crate::autorun::replay_to::state(n);
    if replay.assistants_replay_running() {
        replay.stop();
    }
    crate::ai_bridge::stop_batch_in(n);
    crate::applog::info(format!("Auto Test: stopped {} (the person stopped it)", whose(n)));
    Ok(())
}

/// End the discovery going in slot `slot`'s browser, as the person's End
/// discovery does (`EndedBy::Person`); with none going this does nothing.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_end_agent_discovery(slot: u8) -> Result<(), String> {
    let n = slot_numbered(slot)?;
    crate::commands::autorun::end_discovery(crate::ai_bridge::EndedBy::Person, n).await;
    Ok(())
}

/// Release slot `slot`'s browser from its assistant (`release_slot`).
#[tauri::command]
#[specta::specta]
pub async fn auto_run_release_agent(slot: u8) -> Result<String, String> {
    release_slot(slot_numbered(slot)?, ReleaseWhy::Person).await
}

/// Who a release or stop is logged for: the assistant's label when slot `n`
/// is bound to one, else the slot. Never an id or a pid.
pub(crate) fn whose(n: SlotNo) -> String {
    match bound(n).and_then(|key| agents::info(&key)) {
        Some(info) => format!("{}'s browser", info.label),
        None if n.is_main() => "the main Auto Test browser".to_string(),
        None => "an Auto Test browser".to_string(),
    }
}

/// Who asked for a release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseWhy {
    Person,
    /// The assistant's session ended without a goodbye (the sweep found its
    /// process gone, and its grace passed).
    SessionEnded,
    /// A browser whose assistant made no call for `idle_after`.
    Idle,
}

/// Stops slot `n`'s assistant's replay (never the person's) and batch, waits
/// for its lock (`RELEASE_WAIT`),
/// then lets the browser go as the assistant's own release does
/// (`release_in_for_assistant`): a discovery is ended, its map kept, and its
/// browser closed; a browser an assistant opened is closed; one the person
/// opened is left open (`PERSONS_BROWSER_KEPT`). The slot is unbound either
/// way. The answer is the card's own sentence for what happened
/// (`release_answer_in`), not the assistant's text. A browser that stays busy past the wait is refused
/// (`BROWSER_BUSY`) and the binding kept.
///
/// An idle release (`ReleaseWhy::Idle`) is the exception to the stopping and
/// the waiting: it stops nothing and never waits (`release_idle_slot`),
/// judging idleness on the slot's binding as it is now, and refuses
/// (`BROWSER_BUSY`) a browser with a replay, a batch or a call going.
pub async fn release_slot(n: SlotNo, why: ReleaseWhy) -> Result<String, String> {
    release_slot_within(n, why, crate::commands::autorun::RELEASE_WAIT).await
}

/// `release_slot`, waiting at most `wait` for the slot's lock (an idle
/// release does not wait).
pub async fn release_slot_within(n: SlotNo, why: ReleaseWhy, wait: std::time::Duration) -> Result<String, String> {
    if why == ReleaseWhy::Idle {
        // Judged on what the slot holds now; nothing bound is nothing to release.
        let Some(key) = bound(n) else { return Err(crate::commands::autorun::BROWSER_BUSY.to_string()) };
        let last_ms = agents::info(&key).map(|i| i.last_ms);
        return release_idle_slot(&IdleSlot { slot: n, key, last_ms }).await;
    }
    // Read first: the label is kept in the registry until its next sweep.
    let who = whose(n);
    // Read before the unbind below: whose claims end with the release.
    let held = bound(n);
    // Only an assistant's replay is stopped; the person's goes on, and the
    // release then waits for its lock and says the browser is busy.
    let replay = crate::autorun::replay_to::state(n);
    if replay.assistants_replay_running() {
        replay.stop();
    }
    crate::ai_bridge::stop_batch_in(n);
    let Ok(mut slot) = tokio::time::timeout(wait, session_slot(n).lock()).await else {
        return Err(crate::commands::autorun::BROWSER_BUSY.to_string());
    };
    let answer = release_answer_in(&mut slot, &who).await;
    crate::commands::autorun::publish_discovery_in(n, &slot);
    crate::commands::autorun::publish_overrides_in(n, &slot);
    if slot.is_none() {
        crate::commands::autorun::tell_panes_closed_in(n);
    }
    drop(slot);
    unbind(n);
    // The person let this assistant's browser go: the cases it was working on
    // are free for another assistant. Of a slot nobody holds any more (the
    // assistant let it go itself), the claims that last holder made before it
    // did, unless it holds another browser now.
    match held {
        Some(key) => crate::autorun::claims::end_for(&key),
        None => {
            if let Some((key, unbound_ms)) = take_last_unbound(n) {
                crate::autorun::claims::release_before(&key, Some(unbound_ms));
            }
        }
    }
    let by = match why {
        ReleaseWhy::Person => "the person released it",
        ReleaseWhy::SessionEnded => "its session ended",
        ReleaseWhy::Idle => "no call for a while",
    };
    crate::applog::info(format!("Auto Test: released {who} ({by})"));
    Ok(answer)
}

/// Lets go of the browser in `slot` as the assistant's own release does
/// (`release_outcome_in`) and answers the person in sentences of the card's
/// own, by what happened: never the assistant's text, which is JSON for a
/// mapping or explore discovery and names the application's requests. That
/// text goes to the log. `who` is `whose` of the slot.
pub async fn release_answer_in<B: crate::ai_bridge::DiscoveryBrowser>(slot: &mut Option<B>, who: &str) -> String {
    use crate::commands::autorun::ReleaseOutcome;
    match crate::commands::autorun::release_outcome_in(slot).await {
        ReleaseOutcome::AlreadyGone => {
            let mut sentence = format!("{who} had already closed, so there was nothing to close.");
            sentence[..1].make_ascii_uppercase();
            sentence
        }
        ReleaseOutcome::NothingHeld => "No Auto Test browser was held, so there was nothing to release.".to_string(),
        ReleaseOutcome::EndedDiscovery(_, said) => {
            let kept: String = said.chars().take(400).collect();
            crate::applog::info(format!("Auto Test: the discovery ended by the release said: {kept}"));
            format!("Ended the discovery in {who}, kept what it found, and closed the browser.")
        }
        ReleaseOutcome::ClosedAssistants => format!("Released {who} and closed it."),
        ReleaseOutcome::PersonsKept => PERSONS_BROWSER_KEPT.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Live holds: what a reset lists
// ---------------------------------------------------------------------------

/// One assistant's hold on a browser, as a reset lists it. Carries neither an
/// agent id nor a pid, and no login: the account is the key the lease holds.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct LiveHold {
    /// "Assistant 2 (dw-levels)": the label, and the subagent's name.
    pub agent: String,
    /// "main", "extra 1" or "extra 2".
    pub browser: String,
    pub account: Option<String>,
    /// The cases it holds, the one it claimed first first.
    pub cases: Vec<i32>,
    /// Whole seconds since its last call.
    pub quiet_for_s: u64,
}

/// Every slot bound to an assistant the registry knows, with its claims. A
/// busy slot reports the account last read. An assistant the registry has
/// forgotten is not listed: the next sweep lets its browser go.
pub fn live_holds(now_ms: u64) -> Vec<LiveHold> {
    live_holds_except(now_ms, None)
}

/// `live_holds`, without the browser `except` holds (a reset's caller knows
/// its own).
pub fn live_holds_except(now_ms: u64, except: Option<&AgentKey>) -> Vec<LiveHold> {
    SlotNo::all()
        .into_iter()
        .filter_map(|n| {
            let key = bound(n)?;
            if except == Some(&key) {
                return None;
            }
            let info = agents::info(&key)?;
            let agent = match &key.name {
                Some(name) => format!("{} ({name})", info.label),
                None => info.label.clone(),
            };
            Some(LiveHold {
                agent,
                browser: if n.is_main() { "main".to_string() } else { format!("extra {}", n.0) },
                account: slot_facts(n).and_then(|f| f.account),
                cases: crate::autorun::claims::cases_of(&key, now_ms),
                quiet_for_s: now_ms.saturating_sub(info.last_ms) / 1000,
            })
        })
        .collect()
}

/// How long a holder has been quiet, as the answers word it.
pub fn quiet_words(quiet_for_s: u64) -> String {
    if quiet_for_s < 60 {
        "<1 min".to_string()
    } else {
        format!("{} min", quiet_for_s / 60)
    }
}

/// The holds as the reset answer says them, one line each; empty with none.
pub fn holds_note(holds: &[LiveHold]) -> String {
    if holds.is_empty() {
        return String::new();
    }
    let mut out = String::from("Browsers held now:");
    for h in holds {
        let account = h.account.as_deref().map(|a| format!(", account {a}")).unwrap_or_default();
        let cases = if h.cases.is_empty() {
            String::new()
        } else {
            format!(", cases {}", h.cases.iter().map(i32::to_string).collect::<Vec<_>>().join(" "))
        };
        let quiet = quiet_words(h.quiet_for_s);
        out.push_str(&format!("\n- {} has the {} browser{account}{cases}, no call for {quiet}", h.agent, h.browser));
    }
    out
}
