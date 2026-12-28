//! Which slots are open or held, the refusals that follow, and the check that a
//! held browser is still alive; also how a session serves as the assistant's discovery browser.

use crate::autorun::slots::{SlotNo, SLOT_COUNT};
use crate::browser::cdp::Cdp;
use crate::browser::launch::{Browser, LaunchedBrowser};
use super::*;

/// Said when something wants the browser a session holds. A discovery's
/// names the assistant's own way out.
pub fn busy_browser_sentence(discovering: bool) -> &'static str {
    if discovering {
        "the assistant is exploring the app in the Auto Test browser - end it with end_autorun_discovery, or press End discovery in Auto Test, Setup, first"
    } else {
        "close the supervised browser first"
    }
}

/// The sentence for a browser a session holds, or `None` when none is
/// open.
pub async fn open_session_refusal() -> Option<String> {
    let mut slot = SESSION.lock().await;
    // A browser that has gone refuses nothing: it is let go.
    let_go_if_gone(&mut slot).await;
    slot.as_ref().map(|s| busy_browser_sentence(s.discovery.is_some()).to_string())
}

/// Said when an assistant's own browser (a slot beside the main one) is open
/// where a global check - an unattended run, a recording, the environment
/// switch - looks. Every caller is the person's own command, so the sentence
/// is for the person: it says what to do on the Auto Test screen.
pub const EXTRA_BROWSER_OPEN: &str = "an assistant's Auto Test browser is open - wait for it to finish, or release it on the Assistants card at the top of the Auto Test screen";

/// The lowest slot whose browser is open, if any: the one a global check
/// names when it refuses.
pub fn first_open(open: [bool; SLOT_COUNT]) -> Option<SlotNo> {
    SlotNo::all().into_iter().find(|n| open[n.index()])
}

/// Which slots hold a browser, each looked at on its own (never two locks at
/// once), a browser that has gone let go first. Stops at the first one open,
/// so the slots after it are `false` whether or not they hold one. The
/// second is whether main's holds a discovery, for its sentence.
async fn slots_open() -> ([bool; SLOT_COUNT], bool) {
    let mut open = [false; SLOT_COUNT];
    let mut main_discovering = false;
    for n in SlotNo::all() {
        let mut slot = session_slot(n).lock().await;
        let_go_if_gone_in(n, &mut slot).await;
        if let Some(s) = slot.as_ref() {
            open[n.index()] = true;
            main_discovering = n.is_main() && s.discovery.is_some();
            break;
        }
    }
    (open, main_discovering)
}

/// `open_session_refusal` for every slot: main's sentence when main holds a
/// browser (the person's, or a discovery), `EXTRA_BROWSER_OPEN` when the
/// first one open is an assistant's beside it, `None` when none is.
pub async fn open_session_refusal_any() -> Option<String> {
    let (open, main_discovering) = slots_open().await;
    first_open(open).map(|n| {
        if n.is_main() {
            busy_browser_sentence(main_discovering).to_string()
        } else {
            EXTRA_BROWSER_OPEN.to_string()
        }
    })
}

/// Whether any slot's session is open, as `supervised_session_is_open` says
/// of main's alone.
pub async fn any_session_open() -> bool {
    first_open(slots_open().await.0).is_some()
}

/// `any_session_open` without waiting, as `supervised_session_is_open_now`
/// does it: a lock that stays taken counts as open (something is using that
/// browser), one held for a moment is waited out (`try_lock_briefly`).
pub fn any_session_open_now() -> bool {
    SlotNo::all().into_iter().any(|n| try_lock_briefly(session_slot(n)).map_or(true, |slot| slot.is_some()))
}

/// The slots' session locks as the environment save and switch hold them
/// (`lock_every_slot`).
pub(crate) struct EverySlot {
    held: Vec<tokio::sync::MutexGuard<'static, Option<Session>>>,
    /// An assistant's slot (1 or 2) stayed taken through the brief tries: a
    /// replay, a batch or an open is using that browser. Its lock is not held.
    pub busy: bool,
}

impl EverySlot {
    /// Whether any slot whose lock is held has a browser open.
    pub fn any_open(&self) -> bool {
        self.held.iter().any(|s| s.is_some())
    }
}

/// The slots' session locks, taken in slot order 0, 1, 2 and held together:
/// the environment save and switch, which refuse while any holds a browser.
/// Callers hold `opening().write()` first, so no browser opens between the
/// first lock and the last. Main's lock is waited for, as ever; an
/// assistant's slot is only tried briefly (`try_lock_briefly`), because what
/// holds it can be a whole replay: a slot that stays taken sets `busy`
/// (the caller refuses with `SWITCH_BUSY`) and the tries stop there.
pub(crate) async fn lock_every_slot() -> EverySlot {
    lock_slots(true).await
}

/// `lock_every_slot` for an assistant's switch: main's lock is only tried
/// briefly too, so a call never waits on a browser in use.
pub(crate) async fn lock_every_slot_briefly() -> EverySlot {
    lock_slots(false).await
}

async fn lock_slots(wait_for_main: bool) -> EverySlot {
    let mut every = EverySlot { held: Vec::with_capacity(SLOT_COUNT), busy: false };
    for n in SlotNo::all() {
        if n.is_main() && wait_for_main {
            every.held.push(session_slot(n).lock().await);
        } else if let Some(slot) = try_lock_briefly(session_slot(n)) {
            every.held.push(slot);
        } else {
            every.busy = true;
            break;
        }
    }
    every
}

/// A slot's session lock held, as an open or a replay holds it: for a test
/// of what waits on a browser in use. Nothing else holds a lock this way.
pub struct HeldSlot(#[allow(dead_code)] tokio::sync::MutexGuard<'static, Option<Session>>);

/// Wait for slot `n`'s session lock and hold it until the result drops.
pub async fn hold_slot(n: SlotNo) -> HeldSlot {
    HeldSlot(session_slot(n).lock().await)
}

/// `hold_slot` without waiting: `None` when something holds the lock.
pub fn try_hold_slot(n: SlotNo) -> Option<HeldSlot> {
    session_slot(n).try_lock().ok().map(HeldSlot)
}

/// Said by `end_autorun_discovery` when the discovery's browser had
/// already gone: it is let go, and the discovery is over.
pub const DISCOVERY_BROWSER_HAD_GONE: &str =
    "the discovery is over: its browser had already closed, and the app let it go";

/// Is the browser a session holds still there to drive? Its processes run
/// (its job still holds some; off Windows, its first process) and its own
/// DevTools connection answers a trivial call: one closed (the window or
/// its last tab was closed, or the browser crashed) or whose socket failed
/// is gone, even while some of its processes linger. One that is slow to
/// answer is busy, not gone. The yes or no is `launch::still_alive`'s.
pub async fn held_browser_alive<T: crate::browser::cdp::Transport>(
    browser: &mut LaunchedBrowser,
    cdp: &mut Cdp<T>,
) -> bool {
    use crate::browser::cdp::CdpError;
    let processes = crate::browser::tree::blocking(|| browser.processes());
    // On Windows the job is the word on whether it runs; when the job
    // cannot be listed (`None`) the first process says nothing - Edge may
    // have handed it on - so the socket is asked instead.
    let pid_ended = if cfg!(windows) && processes.is_none() { false } else { browser.pid_ended() };
    // Nothing of it runs: gone, without asking.
    if !crate::browser::launch::still_alive(processes, pid_ended, true) {
        return false;
    }
    let ask = serde_json::json!({ "expression": "1", "returnByValue": true });
    let mut asked = cdp.call_within("Runtime.evaluate", ask.clone(), ALIVE_WITHIN).await;
    // A refusal can be a page between two documents, or the answer to a
    // page that has just closed read before the browser's word that it
    // closed: asked once more a moment later, by when that word is read.
    if matches!(asked, Err(CdpError::Protocol { .. })) {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        asked = cdp.call_within("Runtime.evaluate", ask, ALIVE_WITHIN).await;
    }
    let answered = !matches!(asked, Err(CdpError::Closed) | Err(CdpError::Transport(_)));
    crate::browser::launch::still_alive(processes, pid_ended, answered)
}

/// How long a liveness check waits for the browser's connection to answer.
/// No answer in that time is a busy page, not a dead browser.
const ALIVE_WITHIN: std::time::Duration = std::time::Duration::from_secs(2);

/// Let go of the session in `slot` when its browser has gone
/// (`ai_bridge::forget_gone_browser`), saying so to the window when a
/// discovery went with it. True when it did. Called with the lock held.
pub(crate) async fn let_go_if_gone(slot: &mut Option<Session>) -> bool {
    let_go_if_gone_in(SlotNo::MAIN, slot).await
}

/// `let_go_if_gone` for slot `n`'s session: the discovery flag is that
/// slot's, and the panes are told only when it is the main browser that went.
pub(crate) async fn let_go_if_gone_in(n: SlotNo, slot: &mut Option<Session>) -> bool {
    let gone = crate::ai_bridge::forget_gone_browser(slot).await;
    if gone {
        publish_discovery_in(n, slot);
        tell_panes_closed_in(n);
    }
    gone
}

impl crate::ai_bridge::DiscoveryBrowser for Session {
    type D = Cdp;
    fn parts(&mut self) -> crate::ai_bridge::DiscoveryParts<'_, Cdp> {
        crate::ai_bridge::DiscoveryParts {
            driver: &mut self.cdp,
            lease: &mut self.lease,
            signed_in: &mut self.account,
            discovery: &mut self.discovery,
            guarded_case: &mut self.guarded_case,
            guard_owner: &mut self.guard_owner,
            overrides: Some(&mut self.overrides),
        }
    }
    fn close(self) {
        close_session(self);
    }
    async fn alive(&mut self) -> bool {
        held_browser_alive(&mut self.browser, &mut self.cdp).await
    }
    fn opened_by_assistant(&mut self) -> bool {
        self.opened_by == OpenedBy::Assistant
    }
    fn taken_over(&mut self) {
        // Its tabs other than `main` were just closed: they are no case's.
        self.tabs_case = None;
        self.used_otherwise();
        note_session_use_in(self.slot);
    }
    fn browser(&mut self) -> Option<Browser> {
        Some(self.kind)
    }
    fn seeder_cx(&mut self) -> Option<crate::seeder::session::SeederCx> {
        crate::seeder::session::context_for_slot(self.slot.index() as u16)
    }
}
