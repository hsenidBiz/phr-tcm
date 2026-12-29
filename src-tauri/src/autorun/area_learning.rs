//! An area recorded before the app knew about sides (Admin, Self Service)
//! and menu shapes ("Group Menu Items") has neither written down. A run's
//! trip to such an area tries the other ways the account can be set, when
//! the menu is what is wrong, and the go that arrives teaches the area:
//! what was in force before its clicks is saved where the area has no value.
//!
//!
//! The application loads every screen inside its home page, so the address
//! often proves nothing about where a click led. Then a value is saved only
//! when a contrast proved it: an earlier go of the trip failed because a
//! click found nothing, and the go that arrived differs from it in that one
//! value alone.
//!
//! A menu item can also be missing because the account has no right to it,
//! and the other side may have one of the same name. So a side found by a
//! search, off the address, is kept for that account only until a second
//! account proves it (`area_memory`). A setting's control is on one side, so
//! an area with a setting is on that side.
//!
//! An area with everything known is none of this module's business: its
//! trip is made as it always was. So is a route that teaches nothing
//! (`Route::teach`): a Try, the sign-in check, a recording.
//!
//! Each environment has its own folder and its own areas file, so a lesson
//! is for the environment its route was read in and no other.

use super::area_memory::Place;
use super::menu_setup::{
    match_mode, match_mode_noting, match_preferences, match_preferences_noting, read_mode, read_preferences, ModeError,
    Touched,
};
use super::nav::{self, Home, ModulePath, PathFailure, Route, Trip, TripFrom};
use crate::browser::actions::ActionOutcome;
use crate::browser::cdp::Driver;
use crate::browser::expect::expect;
use crate::browser::timing::Timing;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// No new go of a search starts after this long.
pub const SEARCH_LIMIT: Duration = Duration::from_secs(90);

/// The areas file a route's path was read from.
#[derive(Debug, Clone, PartialEq)]
pub struct TeachAt {
    pub root: PathBuf,
    pub org: String,
    pub project: String,
    /// `SEARCH_LIMIT`; a test makes it short.
    pub search_for: Duration,
}

/// What a page showed of how the account is set, each thing only when the
/// page had it: the side by the link that offers the other one, a setting
/// by its control (there on the Admin side only).
#[derive(Debug, Clone, Default)]
pub(super) struct InForce {
    side: Option<String>,
    settings: BTreeMap<String, bool>,
    /// A control that is on the page did not say: nothing is proved past it.
    unread: bool,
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

impl InForce {
    pub(super) fn side(&self) -> Option<&String> {
        self.side.as_ref()
    }

    pub(super) fn settings_seen(&self) -> &BTreeMap<String, bool> {
        &self.settings
    }

    /// Whether nothing seen both here and in `other` differs, `except` a
    /// setting left aside. A thing a go's page did not show is not a
    /// difference: the setting has no control on the other side.
    fn agrees(&self, other: &InForce, except: Option<&str>, side: bool) -> bool {
        let sides = !side || self.side.is_none() || other.side.is_none() || self.side == other.side;
        sides
            && self
                .settings
                .iter()
                .all(|(n, on)| Some(n.as_str()) == except || other.settings.get(n).is_none_or(|o| o == on))
    }
}

/// One look, no wait: the side the page shows and the settings it holds.
/// Only a `read_closed` setting is read, which takes no click.
pub(super) async fn look<D: Driver>(d: &mut D, home: &Home, timing: &Timing) -> InForce {
    let once = Timing { expect_ms: 0, ..timing.clone() };
    let side = read_mode(d, &home.modes, &once).await;
    let mut unread = false;
    let settings = match home.menu_preferences.as_ref().filter(|p| p.read_closed) {
        Some(prefs) => read_preferences(d, prefs, timing).await.unwrap_or_else(|why| {
            crate::applog::warn(format!("Auto Test: the menu preferences could not be read: {why}"));
            unread = true;
            BTreeMap::new()
        }),
        None => BTreeMap::new(),
    };
    InForce { side, settings, unread }
}

/// Whether the page shows none of the controls of `settings`.
pub(super) async fn shows_none<D: Driver>(d: &mut D, home: &Home, timing: &Timing, settings: &[String]) -> bool {
    let seen = look(d, home, timing).await;
    !seen.unread && settings.iter().all(|n| !seen.settings.contains_key(n))
}

/// Ends the sentence of a case that arrived at an area with no side saved.
const NO_SIDE_SAVED: &str = "the area has no side saved.";
const FOUND_ELSEWHERE: &str = "If this is the wrong screen, record the area again.";

/// Whether an outcome's words say which side an area with none was opened on:
/// a trip made on the way to something else must not lose them.
pub(super) fn says_a_side(detail: &str) -> bool {
    detail.contains(NO_SIDE_SAVED) || detail.contains(FOUND_ELSEWHERE)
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
    /// What was in force at each go that failed because a click found nothing.
    missed: Vec<InForce>,
    /// What was in force at the first go, whose failure a search answers with.
    first: Option<InForce>,
    /// The side this trip is made to that the area does not record.
    chosen: Option<Chosen>,
}

struct Chosen {
    side: String,
    /// Kept for this account from an earlier search; otherwise it is the side
    /// that has a recorded setting's control.
    remembered: bool,
}

/// The search memory's name for "this account's settings control is on
/// neither side".
fn control_of(account: &str) -> String {
    format!("control:{account}")
}

/// The recipe's mode that is not `side`.
fn other_side(home: &Home, side: &str) -> Option<String> {
    home.modes.iter().find(|m| !m.name.eq_ignore_ascii_case(side)).map(|m| m.name.clone())
}

/// Said on a case whose trip went to a side the area does not record.
fn found_on(home: &Home, side: &str) -> Option<String> {
    let missed = other_side(home, side)?;
    Some(format!("Opened on the {side} side: its menu item was not found on the {missed} side. {FOUND_ELSEWHERE}"))
}

/// What a failed trip to an area with recorded values ends with: what was
/// really in force, so a wrong record can be found. Nothing for a page that
/// is not signed in. `seen` is what was in force at the go being answered,
/// where the account has been changed since; otherwise the page is read.
pub(super) async fn say_used<D: Driver>(
    d: &mut D,
    route: &Route,
    timing: &Timing,
    out: &mut ActionOutcome,
    refused: bool,
    seen: Option<&InForce>,
) {
    if out.ok || out.harness {
        return;
    }
    let recorded = route.path.mode.as_deref().and_then(|w| route.home.modes.iter().find(|m| m.name.eq_ignore_ascii_case(w)));
    if refused {
        if let Some(side) = recorded {
            say(out, &refused_sentence(&side.name, ", which is saved with the area"));
        }
        return;
    }
    if !expect(d, &route.home.signed_in, route.home.signed_in_check(), 0, timing.poll_ms).await.ok {
        return;
    }
    let now = match seen {
        Some(seen) => seen.clone(),
        None => look(d, &route.home, timing).await,
    };
    let side = recorded.filter(|m| now.side.as_deref() == Some(m.name.as_str()));
    let settings: Vec<String> = route
        .path
        .preferences
        .iter()
        .filter(|(n, on)| now.settings.get(*n) == Some(*on))
        .map(|(n, on)| format!("{n} {}", on_off(*on)))
        .collect();
    let settings = settings.join(" and ");
    let used = match (side, settings.is_empty()) {
        (Some(side), true) => format!("on the {} side", side.name),
        (Some(side), false) => format!("on the {} side with {settings}", side.name),
        (None, false) => format!("with {settings}"),
        (None, true) => return,
    };
    say(out, &format!("It was opened {used}, as saved with the area. If that is wrong, record the area again."));
}

fn refused_sentence(side: &str, why: &str) -> String {
    format!("This account could not be switched to the {side} side{why}. It may have no access to that side.")
}

pub(super) fn say(out: &mut ActionOutcome, sentence: &str) {
    if !out.detail.ends_with('.') {
        out.detail.push('.');
    }
    out.detail.push(' ');
    out.detail.push_str(sentence);
}

fn on_off(on: bool) -> &'static str {
    if on {
        "on"
    } else {
        "off"
    }
}

/// The route to travel, and the lesson when the area does not know
/// everything. The route may name a side the area does not: the one that has
/// a recorded setting's control, or the one this account found it on before.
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
    let account = account.unwrap_or("").to_string();
    let recorded: Vec<&String> = route
        .home
        .menu_preferences
        .iter()
        .filter(|p| p.read_closed)
        .flat_map(|p| &p.settings)
        .filter_map(|s| route.path.preferences.get_key_value(&s.name).map(|(n, _)| n))
        .collect();
    let sideless = side_open(&route.home, &route.path);
    let remembered = match sideless && route.path.preferences.is_empty() {
        true => Place::of(&at, &route.home, &route.path).side_of(&account),
        false => None,
    };
    // The first go sets what is recorded or remembered, so the account is
    // looked at before it. Otherwise nothing changes, and the look before the
    // first click is the same one.
    let start = match route.path.mode.is_some() || !route.path.preferences.is_empty() || remembered.is_some() {
        true => look(d, &route.home, timing).await,
        false => InForce::default(),
    };
    let chosen = match remembered {
        Some(side) => Some(Chosen { side, remembered: true }),
        // Looked for before on the other side, and it was not there either.
        None if Place::of(&at, &route.home, &route.path).search_remembered(&control_of(account.as_str())).is_some() => None,
        // A setting's control is on one side only: not here, so on the other.
        None => start
            .side
            .as_deref()
            .filter(|_| sideless && !recorded.is_empty() && !start.unread)
            .filter(|_| recorded.iter().all(|n| !start.settings.contains_key(*n)))
            .and_then(|here| other_side(&route.home, here))
            .map(|side| Chosen { side, remembered: false }),
    };
    let mut walked = route.clone();
    if let Some(chosen) = &chosen {
        walked.path.mode = Some(chosen.side.clone());
    }
    let lesson = Lesson { route, at, account, start, missed: Vec::new(), first: None, chosen };
    (walked, Some(lesson))
}

impl Lesson {
    /// The route with only what the area records.
    pub(super) fn recorded(&self) -> &Route {
        &self.route
    }

    pub(super) fn first_seen(&self) -> Option<&InForce> {
        self.first.as_ref()
    }

    /// The settings whose control the chosen side must show: a side chosen
    /// for them, not one remembered.
    pub(super) fn control_of_side(&self) -> Vec<String> {
        match &self.chosen {
            Some(c) if !c.remembered => self.route.path.preferences.keys().cloned().collect(),
            _ => Vec::new(),
        }
    }

    /// The control is on neither side: the choice is dropped, the area is
    /// walked as recorded, and it is not looked for again for a while.
    pub(super) fn drop_control_side(&mut self) -> Route {
        self.place().searched(&control_of(&self.account), true);
        self.chosen = None;
        self.route.clone()
    }

    /// Why the side chosen for a setting was refused.
    pub(super) fn refused_control(&self) -> Option<String> {
        let chosen = self.chosen.as_ref().filter(|c| !c.remembered)?;
        let settings: Vec<&str> = self.route.path.preferences.keys().map(String::as_str).collect();
        Some(refused_sentence(&chosen.side, &format!(", where {} is set", settings.join(" and "))))
    }

    fn place(&self) -> Place {
        Place::of(&self.at, &self.route.home, &self.route.path)
    }

    /// A remembered side that failed: forgotten, and the route to walk on is
    /// the area's own.
    pub(super) fn forget_side(&mut self) -> Option<Route> {
        if !self.chosen.as_ref().is_some_and(|c| c.remembered) {
            return None;
        }
        self.place().forget_side(&self.account);
        self.chosen = None;
        Some(self.route.clone())
    }

    /// Takes what the go just made read before its clicks.
    pub(super) fn went(&mut self, trip: &Trip<'_>, went: &Result<String, PathFailure>) {
        self.start.fill(&trip.seen);
        self.first.get_or_insert_with(|| trip.seen.clone());
        // A go past a setting that did not say proves nothing.
        if !trip.seen.unread && matches!(went, Err(f) if trip.found_nothing(f)) {
            self.missed.push(trip.seen.clone());
        }
    }

    /// Whether arriving where the last go did says it is the area's screen:
    /// not the home page, and not where the page already was.
    fn address_proves(&self, trip: &Trip<'_>, home_path: Option<String>) -> bool {
        let Some((arrived, already)) = &trip.landed else { return false };
        !arrived.is_empty()
            && !already
            && home_path.as_ref() != Some(arrived)
            && *arrived != nav::path_of(&self.route.home.start_url)
            && *arrived != self.route.path.start
    }

    /// A go arrived: saves what was in force before its clicks that the area
    /// needs - everything it lacks where the address proves the screen,
    /// otherwise only what a contrast proves. A case whose area still has no
    /// side is told which one it was opened on: at more length where this
    /// account found it by a search (`searched`, or remembered from one).
    /// Whether anything was saved.
    pub(super) fn arrived(
        &self,
        trip: &Trip<'_>,
        home_path: Option<String>,
        notes: &mut Vec<String>,
        searched: Option<&str>,
    ) -> bool {
        let path = &self.route.path;
        let proved = self.address_proves(trip, home_path);
        let now = &trip.seen;
        let contrast = !now.unread && !trip.timed_out();
        let settings: BTreeMap<String, bool> = now
            .settings
            .iter()
            .filter(|(name, on)| {
                !path.preferences.contains_key(*name)
                    && (proved
                        || contrast
                            && self
                                .missed
                                .iter()
                                .any(|f| f.settings.get(*name).is_some_and(|was| was != *on) && f.agrees(now, Some(name), true)))
            })
            .map(|(name, on)| (name.clone(), *on))
            .collect();
        // A setting's control is on one side only: that is the area's side.
        let by_control = !settings.is_empty() || path.preferences.keys().any(|n| now.settings.contains_key(n));
        // Every arrival counts for or against a side other accounts prove.
        let sideless = side_open(&self.route.home, path);
        if let Some(side) = now.side.as_deref().filter(|_| sideless) {
            self.place().arrived_on(&self.account, side);
        }
        let side = now.side.clone().filter(|_| path.mode.is_none()).filter(|side| {
            proved
                || by_control
                || contrast
                    && self.missed.iter().any(|f| f.side.as_ref().is_some_and(|s| s != side) && f.agrees(now, None, false))
                    && self.place().proved_side(&self.account, side)
        });
        let saved = match save(&self.at, path, side, settings) {
            Ok(Some(note)) => {
                notes.push(note);
                true
            }
            Ok(None) => false,
            Err(why) => {
                crate::applog::warn(format!("area {}: what the trip learned was not saved: {why}", path.name()));
                false
            }
        };
        let remembered = self.chosen.as_ref().filter(|c| c.remembered).map(|c| c.side.as_str());
        match searched.or(remembered) {
            Some(side) => notes.extend(found_on(&self.route.home, side)),
            None => {
                let open = sideless && as_taught(&self.at, path).mode.is_none();
                if let Some(side) = now.side.as_deref().filter(|_| open) {
                    notes.push(format!("Opened on the {side} side; {NO_SIDE_SAVED}"));
                }
            }
        }
        saved
    }

    /// A trip to an area that does not know everything, and that did not
    /// arrive, puts back whatever it changed of the account, however it went.
    /// What cannot be put back is added to its outcome.
    pub(super) async fn put_back_changed<D: Driver>(
        &self,
        d: &mut D,
        trip: &Trip<'_>,
        timing: &Timing,
        out: &mut ActionOutcome,
    ) {
        let touched = &trip.touched;
        if out.ok || (touched.side.is_none() && touched.settings.is_empty()) {
            return;
        }
        // A setting's control is on the side it was seen on, or the one the
        // account was found on with it.
        let control_side = trip
            .control_side
            .as_deref()
            .or(self.start.side.as_deref().filter(|_| !self.start.settings.is_empty()));
        // A browser that stopped answering is not asked for anything more.
        let lost = match out.harness && nav::dead(d).await {
            true => {
                let all: Vec<&String> = touched.settings.keys().collect();
                lost_sentences(&touched.settings, &all, touched.side.as_deref())
            }
            false => put_back(d, &self.route.home, touched, control_side, timing).await,
        };
        for sentence in lost {
            say(out, &sentence);
        }
    }

    /// The settings the account was switched to for the go that arrived, when
    /// the area could not be told them: `None` when nothing differs.
    fn switched_to(&self, now: &InForce) -> Option<String> {
        let said: Vec<String> = now
            .settings
            .iter()
            .filter(|(name, on)| self.start.settings.get(*name).is_some_and(|was| was != *on))
            .map(|(name, on)| format!("{name} was turned {}", on_off(*on)))
            .collect();
        (!said.is_empty()).then(|| format!("for this trip {}", said.join(" and ")))
    }

    /// The first go and its repeat failed as a wrong menu fails: tries the
    /// other combinations, each once, from a fresh home page, in order - the
    /// menu setting the other way round, the other side, the other side with
    /// the setting the other way (where its control is there).
    ///
    /// `None`: there is nothing new to try, and the repeat is the answer.
    /// `Some`: the trip's outcome. One that did not arrive answers `first`,
    /// the first go's failure.
    pub(super) async fn search<D: Driver>(
        &mut self,
        d: &mut D,
        trip: &mut Trip<'_>,
        timing: &Timing,
        first: &ActionOutcome,
        notes: &mut Vec<String>,
    ) -> Option<ActionOutcome> {
        let home = self.route.home.clone();
        let place = self.place();
        if trip.timed_out()
            || place.search_remembered(&self.account).is_some()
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
        if trip.control_side.is_none() && !here.settings.is_empty() {
            trip.control_side = here.side.clone();
        }
        // The other of the side the account stands on, only for an area with
        // no side and no setting (a setting says the side).
        let mut other = here
            .side
            .as_ref()
            .or(self.start.side.as_ref())
            .filter(|_| self.route.path.mode.is_none() && self.route.path.preferences.is_empty())
            .and_then(|s| other_side(&home, s));
        let flip_here = flipped(&self.start, &here);
        if flip_here.is_empty() && other.is_none() {
            return None;
        }

        let (mut tried_side, mut tried_setting, mut refused) = (false, false, false);
        let mut scratch = Vec::new();
        let mut ended = Ended::SearchedAll;
        let began = Instant::now();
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
            if began.elapsed() >= self.at.search_for {
                crate::applog::info(format!("area {}: the search ran out of time", self.route.path.name()));
                ended = Ended::CutShort;
                break;
            }
            let flips: Vec<String> = next
                .settings
                .iter()
                .filter(|(n, on)| self.start.settings.get(*n) != Some(*on))
                .map(|(n, _)| n.clone())
                .collect();
            let mut switched_now = false;
            let went = self.go(d, &next, &mut switched_now, trip, timing, &mut scratch).await;
            tried_side |= switched_now;
            let went = match went {
                Ok(Some(went)) => went,
                // One side only: the other is not asked for again.
                Ok(None) => {
                    refused = true;
                    other = None;
                    continue;
                }
                Err(end) => {
                    ended = end;
                    break;
                }
            };
            tried_setting |= !flips.is_empty();
            self.went(trip, &went);
            if trip.control_side.is_none() && !trip.seen.settings.is_empty() {
                trip.control_side = trip.seen.side.clone();
            }
            match went {
                Ok(_) => {
                    keep_close_failures(&mut scratch, notes);
                    if !self.arrived(trip, d.home_path(), notes, next.side.as_deref()) {
                        notes.extend(self.switched_to(&trip.seen));
                    }
                    return Some(nav::reached_noted(self.route.path.name(), Ok(String::new()), notes, None));
                }
                Err(f) => {
                    if f.reason == super::runner::AFTER_STOP || trip.stop_asked() {
                        ended = Ended::Stopped;
                    } else if f.harness {
                        ended = Ended::Harness;
                    } else if d.has_save_blocked() || !trip.wrong_menu(&f) || trip.timed_out() {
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
        let mut out = first.clone();
        match ended {
            Ended::Stopped => out = ActionOutcome::failed(super::runner::AFTER_STOP),
            Ended::Harness => {
                out.harness = true;
                say(&mut out, "The browser stopped answering.");
            }
            // A refusal may pass (a user limit), so it is not kept as long.
            Ended::SearchedAll => place.searched(&self.account, !refused),
            Ended::CutShort => place.searched(&self.account, false),
        }
        if !matches!(ended, Ended::Stopped) {
            out.detail.push_str(match (tried_side, tried_setting) {
                (true, true) => " The other side and menu setting were tried too.",
                (true, false) => " The other side was tried too.",
                (false, true) => " The other menu setting was tried too.",
                (false, false) => "",
            });
        }
        Some(out)
    }

    /// One go of the search, from a freshly loaded home page. `switched` is set once the side has been changed.
    /// `Ok(None)`: the account may not use the other side. `Err`: the go could
    /// not be made.
    #[allow(clippy::too_many_arguments)]
    async fn go<D: Driver>(
        &self,
        d: &mut D,
        next: &Combination,
        switched: &mut bool,
        trip: &mut Trip<'_>,
        timing: &Timing,
        notes: &mut Vec<String>,
    ) -> Result<Option<Result<String, PathFailure>>, Ended> {
        let home = &self.route.home;
        load(d, home, timing, notes).await?;
        let mut route = self.route.clone();
        route.path.mode = next.side.clone().or(route.path.mode);
        route.path.preferences.extend(next.settings.clone());
        // The side is switched here, so the trip starts on a home page that
        // is already on it. A setting can only be changed where its control
        // is: one going back to how it was is put back first.
        if next.side.is_some() {
            let name = self.route.path.name();
            let cut_short = |why: String| {
                crate::applog::warn(format!("area {name}: {why}"));
                Ended::CutShort
            };
            match match_preferences_noting(d, home, &route.path.preferences, timing, &mut trip.touched).await {
                Ok(done) => notes.extend(done),
                Err(_) if nav::dead(d).await => return Err(Ended::Harness),
                Err(why) => return Err(cut_short(why)),
            }
            match match_mode_noting(d, home, route.path.mode.as_deref(), timing, &mut trip.touched).await {
                Ok(None) => {}
                Ok(Some(note)) => {
                    *switched = true;
                    notes.push(note);
                    // The new side loads with its menu closed.
                    if !home.after_sign_in.is_empty() {
                        load(d, home, timing, notes).await?;
                    }
                }
                Err(why @ ModeError::Refused { .. }) => {
                    crate::applog::info(format!("area {name}: {why}"));
                    return Ok(None);
                }
                // It may have gone through before the browser stopped.
                Err(_) if nav::dead(d).await => {
                    *switched = true;
                    return Err(Ended::Harness);
                }
                Err(why) => return Err(cut_short(why.to_string())),
            }
        }
        trip.seen = InForce::default();
        Ok(Some(nav::go_within(d, &route, TripFrom::SignIn, timing, trip, notes).await))
    }
}

/// The home page loaded afresh, signed in.
async fn load<D: Driver>(d: &mut D, home: &Home, timing: &Timing, notes: &mut Vec<String>) -> Result<(), Ended> {
    let loaded = nav::load_home_said(d, home, timing, notes).await;
    if !loaded.ok {
        return Err(if loaded.harness && nav::dead(d).await { Ended::Harness } else { Ended::CutShort });
    }
    match signed_in(d, home, timing).await {
        true => Ok(()),
        false => Err(Ended::CutShort),
    }
}

fn lost_sentences(found: &BTreeMap<String, bool>, settings: &[&String], side: Option<&str>) -> Vec<String> {
    let mut said: Vec<String> = settings
        .iter()
        .filter_map(|n| found.get(*n).map(|on| format!("{n} could not be put back to {} for this account.", on_off(*on))))
        .collect();
    if let Some(was) = side {
        said.push(format!("The account could not be put back to the {was} side."));
    }
    said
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

/// The account as it was found: a setting from the side its control is on,
/// then the side. Each wait inside is bounded as on any trip, and no search's
/// time limit cuts it. Answers what could not be put back.
async fn put_back<D: Driver>(
    d: &mut D,
    home: &Home,
    touched: &Touched,
    control_side: Option<&str>,
    timing: &Timing,
) -> Vec<String> {
    let all: Vec<&String> = touched.settings.keys().collect();
    let all_lost = || lost_sentences(&touched.settings, &all, touched.side.as_deref());
    let loaded = nav::load_home(d, home, timing).await;
    if !loaded.ok {
        crate::applog::warn(format!("Auto Test: the account was not put back: {}", loaded.detail));
        return all_lost();
    }
    let warn = |why: String| crate::applog::warn(format!("Auto Test: the account was not put back: {why}"));
    // A side that was not switched is the one to come back to.
    let was = match &touched.side {
        Some(side) => Some(side.clone()),
        None => look(d, home, timing).await.side,
    };
    let mut lost: Vec<&String> = Vec::new();
    if !touched.settings.is_empty() {
        if let Err(why) = match_mode(d, home, control_side, timing).await {
            warn(why.to_string());
        }
        if let Err(why) = match_preferences(d, home, &touched.settings, timing).await {
            warn(why);
        }
        let now = look(d, home, timing).await;
        lost = all.iter().copied().filter(|n| now.settings.get(*n) != touched.settings.get(*n)).collect();
    }
    if let Err(why) = match_mode(d, home, was.as_deref(), timing).await {
        warn(why.to_string());
    }
    let side_lost = match was {
        Some(was) if look(d, home, timing).await.side.as_ref() != Some(&was) => Some(was),
        _ => None,
    };
    lost_sentences(&touched.settings, &lost, side_lost.as_deref())
}

/// Saves what was found with the area, only where it still has no value and
/// its way in is the one that was travelled: the first lesson wins. Answers
/// the sentence for the trip's note, `None` when nothing was written.
fn save(at: &TeachAt, was: &ModulePath, side: Option<String>, settings: BTreeMap<String, bool>) -> Result<Option<String>, String> {
    if side.is_none() && settings.is_empty() {
        return Ok(None);
    }
    let one_writer = nav::nav_lock();
    let (mut file, dropped) = nav::load_nav_counted(&at.root, &at.org, &at.project)?;
    if dropped > 0 {
        crate::applog::warn(format!(
            "area {}: nothing is learned, because writing the areas file would take out {dropped} of its areas",
            was.name()
        ));
        return Ok(None);
    }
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
