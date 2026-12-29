//! An area recorded before the app knew about sides (Admin, Self Service)
//! and menu shapes ("Group Menu Items") has neither written down. A run's
//! trip to such an area tries the other ways the account can be set, when
//! the menu is what is wrong, and the go that arrives teaches the area:
//! what was in force before its clicks is saved where the area has no value.
//!
//! An area with everything known is none of this module's business: its
//! trip is made as it always was. So is a route that teaches nothing
//! (`Route::teach`): a Try, the sign-in check, a recording.
//!
//! Each environment has its own folder and its own areas file, so a lesson
//! is for the environment its route was read in and no other.

use super::menu_setup::{match_mode, match_preferences, read_mode, read_preferences};
use super::nav::{self, Home, ModulePath, PathFailure, Route, Trip, TripFrom};
use crate::browser::actions::ActionOutcome;
use crate::browser::cdp::Driver;
use crate::browser::expect::expect;
use crate::browser::timing::Timing;
use crate::cache::keys;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The areas file a route's path was read from.
#[derive(Debug, Clone, PartialEq)]
pub struct TeachAt {
    pub root: PathBuf,
    pub org: String,
    pub project: String,
}

/// What a page showed of how the account is set, each thing only when the
/// page had it: the side by the link that offers the other one, a setting
/// by its control (there on the Admin side only).
#[derive(Debug, Clone, Default)]
pub(super) struct InForce {
    side: Option<String>,
    settings: BTreeMap<String, bool>,
}

impl InForce {
    /// Takes from `later` only what is not known yet: nothing this trip
    /// changes is changed before it has been read, so the first reading of a
    /// thing is how the account was found.
    fn fill(&mut self, later: &InForce) {
        if self.side.is_none() {
            self.side = later.side.clone();
        }
        for (name, on) in &later.settings {
            self.settings.entry(name.clone()).or_insert(*on);
        }
    }
}

/// One look, no wait: the side the page shows and the settings it holds.
/// Only a `read_closed` setting is read, which takes no click.
pub(super) async fn look<D: Driver>(d: &mut D, home: &Home, timing: &Timing) -> InForce {
    let once = Timing { expect_ms: 0, ..timing.clone() };
    let side = read_mode(d, &home.modes, &once).await;
    let settings = match home.menu_preferences.as_ref().filter(|p| p.read_closed) {
        Some(prefs) => read_preferences(d, prefs, timing).await.unwrap_or_else(|why| {
            crate::applog::warn(format!("Auto Test: the menu preferences could not be read: {why}"));
            BTreeMap::new()
        }),
        None => BTreeMap::new(),
    };
    InForce { side, settings }
}

/// Whether the area has no side while the recipe names sides.
fn side_open(home: &Home, path: &ModulePath) -> bool {
    path.mode.is_none() && !home.modes.is_empty()
}

/// The `read_closed` settings the area has no value for.
fn open_settings(home: &Home, path: &ModulePath) -> Vec<String> {
    home.menu_preferences
        .iter()
        .filter(|p| p.read_closed)
        .flat_map(|p| &p.settings)
        .filter(|s| !path.preferences.contains_key(&s.name))
        .map(|s| s.name.clone())
        .collect()
}

/// Is `now` still the way in that `was` was? Only then is what a trip by
/// `was` found true of `now`.
fn same_way(now: &ModulePath, was: &ModulePath) -> bool {
    now.clicks == was.clicks && now.start == was.start && now.arrived == was.arrived && now.variants == was.variants
}

/// `path` with what the areas file has learned about it since it was read:
/// a run holds its routes, and another run or an earlier case may have
/// taught the area.
fn as_taught(at: &TeachAt, path: &ModulePath) -> ModulePath {
    let mut path = path.clone();
    let Ok(file) = nav::load_nav(&at.root, &at.org, &at.project) else { return path };
    if let Some(now) = nav::find_area(&file, path.name()).filter(|now| same_way(now, &path)) {
        if path.mode.is_none() {
            path.mode = now.mode.clone();
        }
        for (name, on) in &now.preferences {
            path.preferences.entry(name.clone()).or_insert(*on);
        }
    }
    path
}

/// What one go of the search sets the account to, over what the area has
/// recorded (which is always applied, and never tried the other way).
struct Combination {
    side: Option<String>,
    settings: BTreeMap<String, bool>,
}

/// Why the search ended without arriving.
enum Ended {
    /// Every combination there was failed as a wrong menu fails.
    SearchedAll,
    /// A go failed some other way: the search says nothing about the area.
    CutShort,
    Harness,
    Stopped,
}

/// A trip to an area that does not know everything about itself.
pub(super) struct Lesson {
    route: Route,
    at: TeachAt,
    account: String,
    /// How the account was found, as far as any page has shown it.
    start: InForce,
}

/// The route to travel, and the lesson when the area does not know
/// everything. An account that shows no side and no control leaves the
/// lesson with nothing to try and nothing to save.
pub(super) async fn open<D: Driver>(
    d: &mut D,
    route: &Route,
    account: Option<&str>,
    timing: &Timing,
) -> (Route, Option<Lesson>) {
    let mut route = route.clone();
    let open = |r: &Route| side_open(&r.home, &r.path) || !open_settings(&r.home, &r.path).is_empty();
    let Some(at) = route.teach.clone().filter(|_| open(&route)) else { return (route, None) };
    route.path = as_taught(&at, &route.path);
    if !open(&route) {
        return (route, None);
    }
    // The first go sets what the area has recorded, so the account is looked
    // at before it. An area with nothing recorded changes nothing, and the
    // look before its first click is the same one.
    let start = match route.path.mode.is_some() || !route.path.preferences.is_empty() {
        true => look(d, &route.home, timing).await,
        false => InForce::default(),
    };
    let lesson = Lesson { route: route.clone(), at, account: account.unwrap_or("").to_string(), start };
    (route, Some(lesson))
}

impl Lesson {
    /// Takes what the go just made read before its clicks.
    pub(super) fn went(&mut self, trip: &Trip<'_>) {
        self.start.fill(&trip.seen);
    }

    /// A go arrived: what was in force before its clicks is what the area
    /// needs. `first` is whether it was the trip's first go.
    pub(super) fn arrived(&self, trip: &Trip<'_>, first: bool, notes: &mut Vec<String>) {
        let path = &self.route.path;
        // With no address to arrive on, a last click that lands proves
        // nothing about the side.
        if path.arrived.is_empty() && !first {
            crate::applog::info(format!("area {}: no address is recorded to arrive on, so nothing is learned", path.name()));
            return;
        }
        let side = trip.seen.side.clone().filter(|_| path.mode.is_none());
        let settings: BTreeMap<String, bool> = trip
            .seen
            .settings
            .iter()
            .filter(|(name, _)| !path.preferences.contains_key(*name))
            .map(|(name, on)| (name.clone(), *on))
            .collect();
        match save(&self.at, path, side, settings) {
            Ok(Some(note)) => notes.push(note),
            Ok(None) => {}
            Err(why) => crate::applog::warn(format!("area {}: what the trip learned was not saved: {why}", path.name())),
        }
    }

    fn key(&self) -> String {
        keys::area_search(
            &self.at.root.to_string_lossy(),
            &self.at.org,
            &self.at.project,
            &nav::module_key(self.route.path.name()),
            &self.account,
        )
    }

    /// The first go failed as a wrong menu fails, and the home page has been
    /// loaded afresh: tries the other combinations, each once, in order - the
    /// menu setting the other way round, the other side, the other side with
    /// the setting the other way (where its control is there).
    ///
    /// `None`: there is nothing new to try, so the caller makes its one retry.
    /// `Some`: the trip's outcome. One that did not arrive puts the account
    /// back and answers `first`, the first go's failure.
    pub(super) async fn search<D: Driver>(
        &mut self,
        d: &mut D,
        trip: &mut Trip<'_>,
        timing: &Timing,
        first: &ActionOutcome,
        notes: &mut Vec<String>,
    ) -> Option<ActionOutcome> {
        let home = self.route.home.clone();
        let key = self.key();
        if crate::cache::session_fresh::<bool>(&key, keys::AREA_SEARCH_TTL).is_some()
            || d.has_save_blocked()
            || trip.stop_asked()
            || !signed_in(d, &home, timing).await
        {
            return None;
        }
        let here = look(d, &home, timing).await;
        self.start.fill(&here);
        let open = open_settings(&home, &self.route.path);
        let as_found = |start: &InForce| -> BTreeMap<String, bool> {
            open.iter().filter_map(|n| start.settings.get(n).map(|&on| (n.clone(), on))).collect()
        };
        let flipped = |start: &InForce, there: &InForce| -> BTreeMap<String, bool> {
            open.iter()
                .filter(|n| there.settings.contains_key(*n))
                .filter_map(|n| start.settings.get(n).map(|&on| (n.clone(), !on)))
                .collect()
        };
        // A side is tried only for an area that has none, on an account whose
        // page offered another.
        let other = self
            .start
            .side
            .as_ref()
            .filter(|_| self.route.path.mode.is_none())
            .and_then(|s| home.modes.iter().find(|m| !m.name.eq_ignore_ascii_case(s)))
            .map(|m| m.name.clone());
        let flip_here = flipped(&self.start, &here);
        if flip_here.is_empty() && other.is_none() {
            return None;
        }

        // Where a setting's control has been seen, to put it back from.
        let mut control_side = here.side.clone().filter(|_| !here.settings.is_empty());
        let mut changed_setting = false;
        let (mut tried_side, mut tried_setting) = (false, false);
        let mut fresh = true;
        let mut scratch = Vec::new();
        let mut ended = Ended::SearchedAll;
        for step in 0..3 {
            let next = match step {
                0 if !flip_here.is_empty() => Combination { side: None, settings: flip_here.clone() },
                1 if other.is_some() => Combination { side: other.clone(), settings: as_found(&self.start) },
                2 if other.is_some() => {
                    // Read before the go just made, on the other side.
                    let there = trip.seen.clone();
                    let flip = flipped(&self.start, &there);
                    if flip.is_empty() {
                        continue;
                    }
                    Combination { side: other.clone(), settings: flip }
                }
                _ => continue,
            };
            if trip.stop_asked() {
                ended = Ended::Stopped;
                break;
            }
            tried_side |= next.side.is_some();
            let flips = next.settings.iter().any(|(n, on)| self.start.settings.get(n) != Some(on));
            tried_setting |= flips;
            changed_setting |= flips;
            let went = self.go(d, &next, fresh, trip, timing, &mut scratch).await;
            fresh = false;
            let went = match went {
                Ok(went) => went,
                Err(end) => {
                    ended = end;
                    break;
                }
            };
            self.start.fill(&trip.seen);
            if control_side.is_none() && !trip.seen.settings.is_empty() {
                control_side = trip.seen.side.clone();
            }
            match went {
                Ok(_) => {
                    keep_close_failures(&mut scratch, notes);
                    self.arrived(trip, false, notes);
                    return Some(nav::reached_noted(self.route.path.name(), Ok(String::new()), notes, None));
                }
                Err(f) => {
                    if f.reason == super::runner::AFTER_STOP || trip.stop_asked() {
                        ended = Ended::Stopped;
                    } else if f.harness {
                        ended = Ended::Harness;
                    } else if d.has_save_blocked() || !trip.wrong_menu(&f) {
                        ended = Ended::CutShort;
                    } else {
                        continue;
                    }
                    // A failure's own words can name an address: not logged here.
                    crate::applog::info(format!("area {}: the search ended early", self.route.path.name()));
                    break;
                }
            }
        }
        keep_close_failures(&mut scratch, notes);
        put_back(d, &home, &self.start, changed_setting.then_some(control_side), timing).await;
        let mut out = first.clone();
        match ended {
            Ended::Stopped => return Some(ActionOutcome::failed(super::runner::AFTER_STOP)),
            Ended::Harness => out.harness = true,
            Ended::SearchedAll => crate::cache::session_put(&key, true),
            Ended::CutShort => {}
        }
        out.detail.push_str(match (tried_side, tried_setting) {
            (true, true) => " The other side and menu setting were tried too.",
            (true, false) => " The other side was tried too.",
            (false, true) => " The other menu setting was tried too.",
            (false, false) => "",
        });
        Some(out)
    }

    /// One go of the search, from a freshly loaded home page (`fresh`: it is
    /// there already). `Err`: the go could not be made.
    async fn go<D: Driver>(
        &self,
        d: &mut D,
        next: &Combination,
        fresh: bool,
        trip: &mut Trip<'_>,
        timing: &Timing,
        notes: &mut Vec<String>,
    ) -> Result<Result<String, PathFailure>, Ended> {
        let home = &self.route.home;
        if !fresh {
            let loaded = nav::load_home_said(d, home, timing, notes).await;
            if !loaded.ok {
                return Err(if loaded.harness { Ended::Harness } else { Ended::CutShort });
            }
            if !signed_in(d, home, timing).await {
                return Err(Ended::CutShort);
            }
        }
        let mut route = self.route.clone();
        route.path.mode = next.side.clone().or(route.path.mode);
        route.path.preferences.extend(next.settings.clone());
        // The side is switched here, so the trip starts on a home page that
        // is already on it. A setting can only be changed where its control
        // is: one going back to how it was is put back first.
        if next.side.is_some() {
            let cut_short = |why: String| {
                crate::applog::warn(format!("area {}: {why}", self.route.path.name()));
                Ended::CutShort
            };
            notes.extend(match_preferences(d, home, &route.path.preferences, timing).await.map_err(cut_short)?);
            notes.extend(match_mode(d, home, route.path.mode.as_deref(), timing).await.map_err(cut_short)?);
        }
        trip.seen = InForce::default();
        Ok(nav::go_within(d, &route, TripFrom::SignIn, timing, trip, notes).await)
    }
}

async fn signed_in<D: Driver>(d: &mut D, home: &Home, timing: &Timing) -> bool {
    expect(d, &home.signed_in, home.signed_in_check(), timing.nav_ms, timing.poll_ms).await.ok
}

/// The search's own switches are for the log; a pop-up that would not close
/// is for the person.
fn keep_close_failures(scratch: &mut Vec<String>, notes: &mut Vec<String>) {
    for note in scratch.drain(..) {
        if !super::popups::is_close_failure(&note) {
            crate::applog::info(note);
        } else if !notes.contains(&note) {
            notes.push(note);
        }
    }
}

/// The account as it was found, best effort: a setting from the side its
/// control is on (`Some` only when a go changed one), then the side.
async fn put_back<D: Driver>(
    d: &mut D,
    home: &Home,
    start: &InForce,
    setting: Option<Option<String>>,
    timing: &Timing,
) {
    let loaded = nav::load_home(d, home, timing).await;
    if !loaded.ok {
        crate::applog::warn(format!("Auto Test: the account was not put back: {}", loaded.detail));
        return;
    }
    let warn = |why: String| crate::applog::warn(format!("Auto Test: the account was not put back: {why}"));
    if let Some(control_side) = setting {
        if let Err(why) = match_mode(d, home, control_side.as_deref(), timing).await {
            warn(why);
        }
        if let Err(why) = match_preferences(d, home, &start.settings, timing).await {
            warn(why);
        }
    }
    if let Err(why) = match_mode(d, home, start.side.as_deref(), timing).await {
        warn(why);
    }
}

/// Saves what was found with the area, only where it still has no value and
/// its way in is the one that was travelled: the first lesson wins. Answers
/// the sentence for the trip's note, `None` when nothing was written.
fn save(at: &TeachAt, was: &ModulePath, side: Option<String>, settings: BTreeMap<String, bool>) -> Result<Option<String>, String> {
    if side.is_none() && settings.is_empty() {
        return Ok(None);
    }
    let one_writer = nav::nav_lock();
    let mut file = nav::load_nav(&at.root, &at.org, &at.project)?;
    let key = nav::module_key(was.name());
    let Some(slot) = file.modules.iter_mut().find(|m| nav::module_key(m.name()) == key) else { return Ok(None) };
    if !same_way(slot, was) {
        return Ok(None);
    }
    let side = side.filter(|_| slot.mode.is_none());
    if side.is_some() {
        slot.mode = side.clone();
    }
    let mut set = Vec::new();
    for (name, on) in settings {
        if !slot.preferences.contains_key(&name) {
            set.push(format!("{name} {}", if on { "on" } else { "off" }));
            slot.preferences.insert(name, on);
        }
    }
    let set = set.join(" and ");
    let found = match (side, set.is_empty()) {
        (Some(side), true) => format!("is on the {side} side"),
        (Some(side), false) => format!("is on the {side} side with {set}"),
        (None, false) => format!("is reached with {set}"),
        (None, true) => return Ok(None),
    };
    let note = format!("\"{}\" {found}; saved with the area", slot.name());
    nav::write_nav(&at.root, &at.org, &at.project, &file)?;
    drop(one_writer);
    nav::announce_areas(&at.root);
    Ok(Some(note))
}
