//! The per-slot discovery and mapping flags, and the claim on starting a mapping run.

use crate::autorun::slots::{SlotNo, SLOT_COUNT};
use crate::autorun::{roots, store};
use super::*;

/// Whether a discovery holds each slot's Auto Test browser, as last
/// published. Kept beside the sessions rather than read from them, so asking
/// never waits on the session lock a replay holds while it goes.
static DISCOVERY_ACTIVE: [std::sync::atomic::AtomicBool; SLOT_COUNT] =
    [const { std::sync::atomic::AtomicBool::new(false) }; SLOT_COUNT];

/// Whether the discovery in each slot is a mapping run, as last published
/// with it (`publish_discovery_in`). Only one mapping run goes at a time,
/// whoever runs it, so the start of a second reads this
/// (`ai_bridge::mapping_refusal`). Like the flag above it is coordination
/// state, not a cache: memory only, never kept or read from anywhere else.
static MAPPING_ACTIVE: [std::sync::atomic::AtomicBool; SLOT_COUNT] =
    [const { std::sync::atomic::AtomicBool::new(false) }; SLOT_COUNT];

/// The window `autorun_discovery_changed` goes to. Set once during app
/// setup: the bridge, which starts and ends discoveries, has no
/// `AppHandle` of its own. Unset in the test binaries, where publishing
/// only moves the flag.
pub(super) static DISCOVERY_EVENTS: std::sync::OnceLock<tauri::AppHandle> = std::sync::OnceLock::new();

/// Called once during app setup.
pub fn set_discovery_events(app: tauri::AppHandle) {
    let _ = DISCOVERY_EVENTS.set(app);
}

/// Say whether `slot`, the main session, now holds a discovery, to the
/// window too when that changed. Called, with the session lock held,
/// wherever a discovery can start or end: its open, its end, a failed
/// sign-in closing it, Close browser, and Open browser replacing the session.
pub(crate) fn publish_discovery(slot: &Option<Session>) {
    publish_discovery_in(SlotNo::MAIN, slot);
}

/// Say whether `slot`, slot `n`'s session, now holds a discovery. The window
/// is told (`AutorunDiscoveryChanged`) for the main slot only, with the
/// shape it has always had.
pub(crate) fn publish_discovery_in(n: SlotNo, slot: &Option<Session>) {
    use std::sync::atomic::Ordering;
    use tauri_specta::Event as _;
    let active = slot.as_ref().is_some_and(|s| s.discovery.is_some());
    let mapping = slot.as_ref().and_then(|s| s.discovery.as_ref()).is_some_and(|d| d.mapping.is_some());
    MAPPING_ACTIVE[n.index()].store(mapping, Ordering::SeqCst);
    if DISCOVERY_ACTIVE[n.index()].swap(active, Ordering::SeqCst) != active && n.is_main() {
        if let Some(app) = DISCOVERY_EVENTS.get() {
            let _ = crate::events::AutorunDiscoveryChanged { active }.emit(app);
        }
    }
}

/// Whether the assistant is exploring the app in the Auto Test browser:
/// Auto Test's runs and Open browser wait while it is.
#[tauri::command]
#[specta::specta]
pub fn auto_run_discovery_active() -> bool {
    discovery_active_in(SlotNo::MAIN)
}

/// What the per-environment update did, once: the notice it left in the
/// shared root, removed as it is read. `None` when there is none to say.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_migration_note() -> Option<String> {
    let root = store::resolve_root().ok()?;
    roots::take_migration_note(&roots::shared_of(&root))
}

/// Whether a discovery holds slot `n`'s browser, as last published.
pub fn discovery_active_in(n: SlotNo) -> bool {
    DISCOVERY_ACTIVE[n.index()].load(std::sync::atomic::Ordering::SeqCst)
}

/// Whether a mapping run holds slot `n`'s browser, as last published.
pub fn mapping_in(n: SlotNo) -> bool {
    MAPPING_ACTIVE[n.index()].load(std::sync::atomic::Ordering::SeqCst)
}

/// The slot whose mapping run is starting right now: taken by a mapping
/// start before anything opens (`claim_mapping_start`) and given back when
/// the start returns, by which time `MAPPING_ACTIVE` says whether the run is
/// going. Coordination state, not a cache: memory only. One std mutex, never
/// held across an await.
static MAPPING_STARTING: std::sync::Mutex<Option<SlotNo>> = std::sync::Mutex::new(None);

/// A mapping start under way in a slot; dropping it gives the start back.
pub struct MappingStart(SlotNo);

impl Drop for MappingStart {
    fn drop(&mut self) {
        let mut s = MAPPING_STARTING.lock().unwrap_or_else(|e| e.into_inner());
        if *s == Some(self.0) {
            *s = None;
        }
    }
}

/// Slot `n` starts a mapping run, or `Err(going)`: per slot, whether a
/// mapping run is going or starting there. Looked at and taken in one step,
/// so two starts at the same moment cannot both pass.
pub fn claim_mapping_start(n: SlotNo) -> Result<MappingStart, [bool; SLOT_COUNT]> {
    let mut s = MAPPING_STARTING.lock().unwrap_or_else(|e| e.into_inner());
    let mut going = SlotNo::all().map(mapping_in);
    if let Some(m) = *s {
        going[m.index()] = true;
    }
    if SlotNo::all().into_iter().any(|m| m != n && going[m.index()]) {
        return Err(going);
    }
    *s = Some(n);
    Ok(MappingStart(n))
}

/// Whether a discovery holds any slot's browser.
pub fn any_discovery_active() -> bool {
    SlotNo::all().into_iter().any(discovery_active_in)
}
