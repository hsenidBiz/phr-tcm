//! The search of a trip whose own go and repeat both failed as a wrong menu
//! fails: the other ways the account can be set, one go each.

use super::{look, open_settings, other_side, say, InForce, Lesson};
use crate::autorun::area_memory::Place;
use crate::autorun::menu_setup::{match_mode_noting, match_preferences_noting, ModeError};
use crate::autorun::nav::{self, Home, PathFailure, Trip, TripFrom};
use crate::autorun::runner::AFTER_STOP;
use crate::browser::actions::ActionOutcome;
use crate::browser::cdp::Driver;
use crate::browser::expect::expect;
use crate::browser::timing::Timing;
use std::collections::BTreeMap;
use std::time::Instant;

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

impl Ended {
    /// How a failed go ends the search; `None` when it goes on.
    fn of_failure(stop: bool, harness: bool, lasting: bool) -> Option<Ended> {
        match () {
            _ if stop => Some(Ended::Stopped),
            _ if harness => Some(Ended::Harness),
            _ if lasting => Some(Ended::CutShort),
            _ => None,
        }
    }
}

/// What the search has tried so far, and how it stands.
struct Tried {
    /// The side not yet refused; `None` where the other side is not tried.
    other: Option<String>,
    /// A go was made with the side switched.
    side: bool,
    /// A go was made with a menu setting the other way.
    setting: bool,
    refused: bool,
    /// How it ended, unless a go arrived.
    ended: Ended,
}

impl Tried {
    fn new(other: Option<String>) -> Tried {
        Tried { other, side: false, setting: false, refused: false, ended: Ended::SearchedAll }
    }

    /// One side only: the other is not asked for again.
    fn refused(&mut self) {
        self.refused = true;
        self.other = None;
    }

    /// The outcome of a search that did not arrive: `first`, the first go's
    /// failure, with what was tried, and remembered where that is right.
    fn answer(self, first: &ActionOutcome, place: &Place, account: &str) -> ActionOutcome {
        let mut out = first.clone();
        match self.ended {
            Ended::Stopped => return ActionOutcome::failed(AFTER_STOP),
            Ended::Harness => {
                out.harness = true;
                say(&mut out, "The browser stopped answering.");
            }
            // A refusal may pass (a user limit), so it is not kept as long.
            Ended::SearchedAll => place.searched(account, !self.refused),
            Ended::CutShort => place.searched(account, false),
        }
        out.detail.push_str(match (self.side, self.setting) {
            (true, true) => " The other side and menu setting were tried too.",
            (true, false) => " The other side was tried too.",
            (false, true) => " The other menu setting was tried too.",
            (false, false) => "",
        });
        out
    }
}

impl Lesson {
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
        let other = here
            .side
            .as_ref()
            .or(self.start.side.as_ref())
            .filter(|_| self.route.path.mode.is_none() && self.route.path.preferences.is_empty())
            .and_then(|s| other_side(&home, s));
        let flip_here = flipped(&self.start, &here);
        if flip_here.is_empty() && other.is_none() {
            return None;
        }

        let mut tried = Tried::new(other);
        let mut scratch = Vec::new();
        let began = Instant::now();
        let waited = trip.touched.waited;
        for step in 0..3 {
            let next = match step {
                0 if !flip_here.is_empty() => Combination { side: None, settings: flip_here.clone() },
                1 if tried.other.is_some() => Combination { side: tried.other.clone(), settings: as_found(&self.start) },
                2 if tried.other.is_some() => {
                    // Read before the go just made, on the other side.
                    let there = trip.seen.clone();
                    let flip = flipped(&self.start, &there);
                    if flip.is_empty() {
                        continue;
                    }
                    Combination { side: tried.other.clone(), settings: flip }
                }
                _ => continue,
            };
            if trip.stop_asked() {
                tried.ended = Ended::Stopped;
                break;
            }
            // Waiting for the page around a switch of sides is not searching:
            // a slow page does not cut the search short.
            if began.elapsed().saturating_sub(trip.touched.waited - waited) >= self.at.search_for {
                crate::applog::info(format!("area {}: the search ran out of time", self.route.path.name()));
                tried.ended = Ended::CutShort;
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
            tried.side |= switched_now;
            let went = match went {
                Ok(Some(went)) => went,
                // One side only: the other is not asked for again.
                Ok(None) => {
                    tried.refused();
                    continue;
                }
                Err(end) => {
                    tried.ended = end;
                    break;
                }
            };
            tried.setting |= !flips.is_empty();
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
                    let stop = f.reason == AFTER_STOP || trip.stop_asked();
                    let lasting = d.has_save_blocked() || !trip.wrong_menu(&f) || trip.timed_out();
                    match Ended::of_failure(stop, f.harness, lasting) {
                        Some(ended) => tried.ended = ended,
                        None => continue,
                    }
                    // A failure's own words can name an address: not logged here.
                    crate::applog::info(format!("area {}: the search ended early", self.route.path.name()));
                    break;
                }
            }
        }
        keep_close_failures(&mut scratch, notes);
        Some(tried.answer(first, &place, &self.account))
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
            let cancel = trip.cancel();
            match match_mode_noting(d, home, route.path.mode.as_deref(), timing, cancel, &mut trip.touched).await {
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

async fn signed_in<D: Driver>(d: &mut D, home: &Home, timing: &Timing) -> bool {
    expect(d, &home.signed_in, home.signed_in_check(), timing.nav_ms, timing.poll_ms).await.ok
}

/// The search's own switches are for the log; a pop-up that would not close
/// is for the person.
fn keep_close_failures(scratch: &mut Vec<String>, notes: &mut Vec<String>) {
    for note in scratch.drain(..) {
        if !crate::autorun::popups::is_close_failure(&note) {
            crate::applog::info(note);
        } else if !notes.contains(&note) {
            notes.push(note);
        }
    }
}
