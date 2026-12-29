//! A run's trip to a module: the go, its repeat, and for an area that does
//! not know everything, what it learns, searches for and puts back.

use super::{open, say, say_used, Lesson};
use crate::autorun::nav::{
    go_within, load_home_said, log_page, reached, reached_noted, PathFailure, Route, Trip, TripFrom, Where, TRIED_TWICE,
};
use crate::browser::actions::ActionOutcome;
use crate::browser::cdp::Driver;
use crate::browser::timing::Timing;
use std::sync::atomic::AtomicBool;

pub(in crate::autorun) async fn walk<D: Driver>(
    d: &mut D,
    route: &Route,
    from: TripFrom,
    timing: &Timing,
    cancel: Option<&AtomicBool>,
    who: &str,
    account: Option<&str>,
) -> (ActionOutcome, Vec<String>) {
    // An area that does not know its side or its menu shape may be searched
    // for, and learns from the go that arrives. `route` is the way the goes
    // are walked, which may name a side the area has not.
    let (mut route, mut lesson) = open(d, route, account, timing).await;
    let mut notes = Vec::new();
    let mut trip = Trip::new(cancel);
    trip.looking = lesson.is_some();
    if let Some(lesson) = lesson.as_ref() {
        trip.control_of_side = lesson.control_of_side();
        trip.side_wanted = lesson.side_wanted();
    }
    let mut out = two_goes(d, &mut route, lesson.as_mut(), &mut trip, from, timing, who, account, &mut notes).await;
    // A failure after a Stop was asked for is the Stop's.
    if !out.ok && !out.harness && trip.stop_asked() {
        out = ActionOutcome::failed(crate::autorun::runner::AFTER_STOP);
    }
    if out.ok {
        // Only the area's own side is one it is saved for: a side remembered
        // for the account, or chosen for a control, is not.
        let own = lesson.as_ref().map_or(&route, |l| l.recorded());
        if let Some(side) = trip.touched.unread.as_deref().filter(|_| own.path.mode.is_some()) {
            super::saved_side_unread(route.path.name(), side, &mut notes);
        }
        if let Some(at) = route.teach.as_ref().filter(|_| trip.timed_out()) {
            crate::autorun::home_ready::note_slow(at);
        }
    }
    if let Some(lesson) = lesson.as_ref() {
        lesson.put_back_changed(d, &trip, timing, &mut out).await;
    }
    log_notes(&notes);
    (out, notes)
}

/// The go and, when it failed, its one repeat, then the search where the
/// menu is what was wrong twice.
#[allow(clippy::too_many_arguments)]
async fn two_goes<D: Driver>(
    d: &mut D,
    route: &mut Route,
    mut lesson: Option<&mut Lesson>,
    trip: &mut Trip<'_>,
    from: TripFrom,
    timing: &Timing,
    who: &str,
    account: Option<&str>,
    notes: &mut Vec<String>,
) -> ActionOutcome {
    let module = route.path.name().to_string();
    let module = module.as_str();
    let went = go_within(d, route, from, timing, trip, notes).await;
    note_control(lesson.as_deref_mut(), route, trip);
    if stopped(&went) {
        return ActionOutcome::failed(crate::autorun::runner::AFTER_STOP);
    }
    if let Some(lesson) = lesson.as_deref_mut() {
        lesson.went(trip, &went);
        if went.is_ok() {
            lesson.arrived(trip, d.home_path(), notes, None);
        }
    }
    let first_wrong = matches!(&went, Err(f) if trip.wrong_menu(f));
    let first = reached_noted(module, went, notes, account);
    if first.ok || first.harness {
        return first;
    }
    // A side this account may no longer use is not asked for again.
    if let Some(recorded) = lesson.as_deref_mut().filter(|_| trip.refused).and_then(|l| l.forget_side()) {
        *route = recorded;
    }
    log_page(d, &format!("{who}, first try"), &first.detail);
    let reload = load_home_said(d, &route.home, timing, notes).await;
    // Whether the failure is one the area's recorded values may explain.
    let mut explain = false;
    let mut second = if reload.ok {
        // Right after a fresh load the browser sits where a sign-in leaves
        // it: on the path's own first page, there is no going home again.
        let went = go_within(d, route, TripFrom::SignIn, timing, trip, notes).await;
        note_control(lesson.as_deref_mut(), route, trip);
        if stopped(&went) {
            return ActionOutcome::failed(crate::autorun::runner::AFTER_STOP);
        }
        if let Some(lesson) = lesson.as_deref_mut() {
            lesson.went(trip, &went);
            if went.is_ok() {
                lesson.arrived(trip, d.home_path(), notes, None);
            }
        }
        let wrong = matches!(&went, Err(f) if trip.wrong_menu(f));
        explain = wrong || trip.refused;
        if let Some(lesson) = lesson.as_deref_mut().filter(|_| wrong) {
            lesson.forget_side();
            // The same way failed twice: now the other ways are tried.
            if first_wrong {
                if let Some(mut out) = lesson.search(d, trip, timing, &first, notes).await {
                    if !stopped_outcome(&out) {
                        say_used(d, lesson.recorded(), timing, &mut out, false, lesson.first_seen()).await;
                    }
                    return out;
                }
            }
        }
        reached_noted(module, went, notes, account)
    } else {
        reached(module, Err(PathFailure { at: Where::Home, reason: reload.detail, harness: reload.harness }))
    };
    if !second.ok {
        second.detail.push_str(TRIED_TWICE);
    }
    if explain {
        // A refused side is named from the way walked.
        let used = lesson.as_ref().filter(|_| !trip.refused).map_or(&*route, |l| l.recorded());
        match lesson.as_ref().filter(|_| trip.refused).and_then(|l| l.refused_control()) {
            Some(sentence) => say(&mut second, &sentence),
            None => say_used(d, used, timing, &mut second, trip.refused, None).await,
        }
    }
    second
}

/// Takes in what a go found of the side chosen for a setting's control.
fn note_control(lesson: Option<&mut Lesson>, route: &mut Route, trip: &mut Trip<'_>) {
    if let Some(lesson) = lesson.filter(|_| std::mem::take(&mut trip.control_missing)) {
        *route = lesson.drop_control_side();
    }
    if trip.control_side.is_none() && !trip.seen.settings_seen().is_empty() {
        trip.control_side = trip.seen.side().cloned();
    }
}

fn stopped_outcome(out: &ActionOutcome) -> bool {
    out.detail.starts_with(crate::autorun::runner::AFTER_STOP)
}

fn stopped(went: &Result<String, PathFailure>) -> bool {
    matches!(went, Err(f) if f.reason == crate::autorun::runner::AFTER_STOP)
}

fn log_notes(notes: &[String]) {
    for note in notes {
        crate::applog::info(note.clone());
    }
}
