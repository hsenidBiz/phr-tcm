//! Putting back what a trip changed of the account, for a trip to an area
//! that does not know everything and did not arrive.

use super::{look, on_off, say, Lesson};
use crate::autorun::menu_setup::{match_mode, match_preferences, Touched};
use crate::autorun::nav::{self, Home, Trip};
use crate::browser::actions::ActionOutcome;
use crate::browser::cdp::Driver;
use crate::browser::timing::Timing;
use std::collections::BTreeMap;

impl Lesson {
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
            super::said::note_lost(&sentence);
            say(out, &sentence);
        }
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
    // The put-back's switches (`match_mode`) do not hear the run's Stop on
    // purpose: the account is left as it was found. So after a Stop, each can
    // still wait out a slow page, up to `menu_setup::SIDE_SETTLE_CAP` before
    // its click and again after it.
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
