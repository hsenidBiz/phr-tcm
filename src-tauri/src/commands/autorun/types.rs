//! The small types a session carries: who opened it, who owns its save guard,
//! and the discovery and mapping state.

use crate::browser::cdp::Driver;
use std::path::PathBuf;

/// Who opened the supervised browser. The assistant: its replay or its
/// discovery opened it. The person: Open browser, or their own replay.
/// A browser already open keeps its mark when an assistant's replay or try
/// uses it; the person's own step or replay in it makes it the person's,
/// so the assistant never closes a browser the person is working in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenedBy {
    Person,
    Assistant,
}

/// Who the supervised browser's save guard belongs to, which decides how
/// long it lasts and who may lift it.
///
/// - `Person`: the person's own step or replay of a case marked `no_save`.
///   Never lifted by the assistant; the person's next step or replay of a
///   case that may save lifts it.
/// - `Discovery`: a discovery started with `no_save` (or for a case marked
///   so), or a mapping run, while it runs. It lasts until that discovery
///   ends; the assistant's replay that ends it to take the browser is the
///   last call it guards (`guard_before_replay`), and the guard is then that
///   replay's call's (`settle_replay_guard`).
/// - `Call`: one call of the assistant's - a discovery action or batch that
///   said `no_save` itself (lifted when that call ends), or its try or
///   replay of a case marked `no_save` (`case_id`, guarded for every call on
///   that case). The assistant's replay of another case that may save lifts
///   it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardOwner {
    Person,
    Discovery,
    Call { case_id: Option<i32> },
}

impl GuardOwner {
    /// Which of two owners a guard keeps: the person's above a discovery's
    /// above a call's, so a later call never takes over a longer guard.
    fn rank(&self) -> u8 {
        match self {
            GuardOwner::Call { .. } => 0,
            GuardOwner::Discovery => 1,
            GuardOwner::Person => 2,
        }
    }
}

/// The guard went on, or stayed on, for `wanted`: it is `wanted`'s unless a
/// longer owner already holds it (`GuardOwner::rank`).
pub fn claim_guard(owner: &mut Option<GuardOwner>, wanted: GuardOwner) {
    if owner.as_ref().is_none_or(|held| held.rank() <= wanted.rank()) {
        *owner = Some(wanted);
    }
}

/// After the guard was put where case `case_id` needs it (`guard_for_case`)
/// by `who`: no guard on, no owner; this case's guard, `who`'s
/// (`claim_guard`); a guard kept for another case keeps its owner.
pub fn settle_guard_owner<D: Driver>(
    d: &D,
    guarded_case: Option<i32>,
    owner: &mut Option<GuardOwner>,
    case_id: i32,
    who: GuardOwner,
) {
    if !d.is_guarding_saves() {
        *owner = None;
    } else if guarded_case == Some(case_id) {
        claim_guard(owner, who);
    }
}

/// Lift the save guard on `d`, whoever owns it: the browser stops guarding
/// and the guard's case and owner are forgotten. Only once the browser says
/// it stopped: a lift it refuses keeps both, and the browser still answers
/// every paused request as a guarded one does, so it is asked again. True
/// when no guard is left on.
pub async fn lift_guard_of<D: Driver>(d: &mut D, guarded_case: &mut Option<i32>, owner: &mut Option<GuardOwner>) -> bool {
    if d.is_guarding_saves() {
        if let Err(e) = d.stop_guarding_saves().await {
            crate::applog::warn(format!("Auto Test: the no-save guard could not be lifted yet: {e}"));
            return false;
        }
    }
    *guarded_case = None;
    *owner = None;
    true
}

/// A discovery under way in the supervised browser: the area it explores
/// and the account KEY it explores as (never a login). Both are `None` from
/// the moment the browser opens for a discovery until its sign-in arrives.
pub struct DiscoveryState {
    pub area: Option<String>,
    pub account: Option<String>,
    /// When the discovery started (milliseconds since the epoch): a page it
    /// reads again keeps the locators matched since then.
    pub started_at: u64,
    /// The components tried in this discovery that worked, by
    /// `components::draft_fingerprint`. It goes with the discovery.
    pub tried: Vec<String>,
    /// Set when this discovery is a mapping run: read only, every save the
    /// page tries is stopped (`browser::save_guard`).
    pub mapping: Option<MappingRun>,
    /// The case this discovery explores for, when the assistant named one.
    /// Its saved script is read again before every action, so a case marked
    /// `no_save` keeps its discovery guarded (`ai_bridge::guard_a_no_save_discovery`).
    pub case_id: Option<i32>,
    /// Set for a discovery that must not save: its start said `no_save`, or
    /// the case it explores for is marked `no_save`. Every save the page
    /// tries is then blocked, never only reported, and it is never cleared
    /// while the discovery lasts (`GuardOwner::Discovery`). An action's own
    /// `no_save` never sets it: that is `call_no_save`.
    pub no_save: bool,
    /// The call under way said `no_save` itself (`ai_bridge::mark_discovery_for`):
    /// its actions are guarded, and the guard that call put on is lifted
    /// when it ends unless the discovery itself must not save
    /// (`GuardOwner::Call`). Set by every discovery call, for that call only.
    pub call_no_save: bool,
    /// The case the call under way named (`case_id`), which may not be the
    /// one the discovery is for: the guard that call puts on is that case's
    /// (`GuardOwner::Call`). Set by every discovery call, for that call only.
    pub call_case_id: Option<i32>,
    /// Set when this discovery is an explore session: the assistant does a
    /// plain task with no test case, nothing is filed in the discovery map,
    /// and its change list is its own file (`autorun::explore`).
    pub explore: Option<crate::autorun::explore::ExploreRun>,
    /// What this discovery saw in the areas it left, filed under the area it
    /// moved to (`discovery_map::carry_seen`): read by the save's seen check
    /// while this discovery goes on, never written to the map, gone with the
    /// discovery.
    pub carried: Vec<crate::autorun::discovery_map::AreaMap>,
    /// Values `send_api_request` kept for `{{var.name}}`, by name. In memory
    /// only, never answered, logged or written to a file; they go with the
    /// discovery (its end, its release, or a new start).
    pub kept: std::collections::BTreeMap<String, serde_json::Value>,
    /// Set when a call's answer was the app's sign-in page: this discovery's
    /// account is signed out, and every later `send_api_request` on it is
    /// refused unsent (`api_templates::one_off::SIGNED_OUT_BEFORE`). It goes
    /// with the discovery.
    pub signed_out: bool,
    /// The video this discovery is recording of its checks, if one is going
    /// (`ai_bridge::recording_start_in`). It is stopped and kept however the
    /// discovery ends (`ai_bridge::finish_recording`).
    pub recording: Option<crate::autorun::recordings::Running>,
}

impl DiscoveryState {
    /// The id of the explore session this discovery is, once its change
    /// list file exists.
    pub fn explore_session(&self) -> Option<&str> {
        self.explore.as_ref().and_then(|e| e.session.as_deref())
    }
}

/// The case a discovery is for, as its start named it, whether it must not
/// save (`DiscoveryState::no_save`), and whether it is an explore session
/// (`DiscoveryState::explore`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiscoveryFor {
    pub case_id: Option<i32>,
    pub no_save: bool,
    pub explore: bool,
}

/// A mapping run: a discovery that walks the menus of `modules` and saves
/// nothing. Its browser's save guard is on from the sign-in to the end.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MappingRun {
    /// The test-case Modules the run maps, as named at its start.
    pub modules: Vec<String>,
    /// When the run started (milliseconds since the epoch).
    pub started_at: u64,
    /// The areas the run added.
    pub added: Vec<String>,
    /// The areas whose path the run changed: (name, old path, new path).
    pub updated: Vec<(String, String, String)>,
    /// The areas the run found where they were.
    pub unchanged: Vec<String>,
    /// The areas the run could not reach: (name, reason).
    pub unreached: Vec<(String, String)>,
    /// How many saves the page tried that the guard stopped.
    pub blocked_writes: u32,
    /// Every outcome, in the order it came: a screen met more than once is
    /// summarized by its last (`mapping_summary::summarize`). The third
    /// part is where that screen is, when the save said (`locate_last`).
    pub outcomes: Vec<(String, MappingOutcome, Option<MappingScreen>)>,
    /// Where the run's summary is kept, set once it has signed in. A run
    /// that never signed in mapped nothing, and keeps no summary.
    pub place: Option<MappingPlace>,
}

/// What happened to one screen in a mapping run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MappingOutcome {
    Added,
    Updated,
    Unchanged,
    Unreached,
}

/// Where a screen a mapping run met is: the address path its clicks
/// arrive on (or had to, for one not reached), when it is known, and its
/// menu path in words (`nav::menu_path`). Two outcomes with the same
/// `arrived` are the same screen whatever they were named.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MappingScreen {
    pub arrived: Option<String>,
    pub menu: String,
}

/// The Auto Test folder and project a mapping run's summary is saved under.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MappingPlace {
    pub root: PathBuf,
    pub organization: String,
    pub project: String,
}

impl MappingRun {
    /// A screen the run added.
    pub fn record_added(&mut self, name: String) {
        self.outcomes.push((name.clone(), MappingOutcome::Added, None));
        self.added.push(name);
    }

    /// A screen whose menu path the run changed from `old` to `new`.
    pub fn record_updated(&mut self, name: String, old: String, new: String) {
        self.outcomes.push((name.clone(), MappingOutcome::Updated, None));
        self.updated.push((name, old, new));
    }

    /// A screen the run found where it was, or a person's it left alone.
    pub fn record_unchanged(&mut self, name: String) {
        self.outcomes.push((name.clone(), MappingOutcome::Unchanged, None));
        self.unchanged.push(name);
    }

    /// A screen the run could not reach. The reason is kept with its
    /// addresses taken out (`mapping_summary::without_addresses`).
    pub fn record_unreached(&mut self, name: String, reason: &str) {
        self.outcomes.push((name.clone(), MappingOutcome::Unreached, None));
        self.unreached.push((name, crate::autorun::mapping_summary::without_addresses(reason)));
    }

    /// Where the screen the last outcome named is. With no outcome yet
    /// there is nothing to place, and nothing happens.
    pub fn locate_last(&mut self, screen: MappingScreen) {
        if let Some(last) = self.outcomes.last_mut() {
            last.2 = Some(screen);
        }
    }

    /// A run over `modules` (trimmed, blanks left out) starting now.
    pub fn new(modules: &[String]) -> Self {
        MappingRun {
            modules: modules.iter().map(|m| m.trim().to_string()).filter(|m| !m.is_empty()).collect(),
            started_at: crate::autorun::sessions::now_ms(),
            ..Default::default()
        }
    }
}
