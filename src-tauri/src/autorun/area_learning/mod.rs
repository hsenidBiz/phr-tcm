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

mod put_back;
mod said;
mod search;
mod walk;

pub use said::{collecting, on_notice, take, Said};

pub(super) use walk::walk;

use super::area_memory::Place;
use crate::autorun::menu_setup::{read_mode, read_preferences};
use crate::autorun::nav::{self, Home, ModulePath, PathFailure, Route, Trip};
use crate::browser::actions::ActionOutcome;
use crate::browser::cdp::Driver;
use crate::browser::expect::expect;
use crate::browser::timing::Timing;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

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

/// On a case whose trip arrived where the area's saved side could not be
/// looked for: it may be on either side.
fn saved_side_unread(area: &str, side: &str, notes: &mut Vec<String>) {
    let sentence = format!("The side for \"{area}\" could not be read; the area is saved for the {side} side.");
    said::note_side(&sentence);
    notes.push(sentence);
}

/// The look before a path's first click, for a side still wanted on the case:
/// a slow page is waited for briefly (`read_mode` holds it to 2 s), while the
/// menu is still there. Answers whether it waited.
pub(super) async fn look_for_side<D: Driver>(
    d: &mut D,
    home: &Home,
    timing: &Timing,
    seen: &mut InForce,
    wanted: bool,
) -> bool {
    if !wanted || seen.side.is_some() {
        return false;
    }
    seen.side = read_mode(d, &home.modes, timing).await;
    true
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
fn found_on(home: &Home, area: &str, side: &str) -> Option<String> {
    let missed = other_side(home, side)?;
    Some(format!(
        "\"{area}\" was opened on the {side} side: its menu item was not found on the {missed} side. If this is the wrong screen, record the area again."
    ))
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

    /// Whether this trip waits for the side before its clicks: an area with
    /// none, and an account whose page has not been seen to offer no side.
    pub(super) fn side_wanted(&self) -> bool {
        side_open(&self.route.home, &self.route.path) && !self.place().shows_no_side(&self.account)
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
        // Past a control that did not say, nothing is proved: the side the
        // search found is this account's alone.
        if let Some(side) = now.side.as_deref().filter(|_| sideless && now.unread && searched.is_some()) {
            if as_taught(&self.at, path).mode.is_none() {
                self.place().keep_side(&self.account, side);
            }
        }
        let area = path.name();
        // A side that could not be read is not claimed from what was kept.
        let remembered = self.chosen.as_ref().filter(|c| c.remembered && now.side.is_some()).map(|c| c.side.as_str());
        let told = match searched.or(remembered) {
            Some(side) => found_on(&self.route.home, area, side),
            None if sideless && as_taught(&self.at, path).mode.is_none() => Some(match now.side.as_deref() {
                Some(side) => format!("\"{area}\" was opened on the {side} side; the area has no side saved."),
                None => {
                    // Waited for and still not there: not waited for again.
                    if trip.side_waited {
                        self.place().note_no_side(&self.account);
                    }
                    format!("The side for \"{area}\" could not be read; the area has no side saved.")
                }
            }),
            None => None,
        };
        if let Some(sentence) = told {
            said::note_side(&sentence);
            notes.push(sentence);
        }
        saved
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
