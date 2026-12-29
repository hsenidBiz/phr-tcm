//! What the three starts of a case (unattended, watched, replay to a step)
//! share around `needs_build` and `setup`: whether the run may build, the
//! names of what was built, and the hold on an environment switch while a
//! watched start prepares.

use super::needs_build::{MayBuild, MUST_NOT_SAVE};
use super::CaseScript;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A case that must not save builds nothing: one its script marks
/// `no_save`, or one started in a browser a no-save guard the start may not
/// lift is holding (`guarded`).
pub fn may_build(script: &CaseScript, guarded: bool) -> MayBuild {
    if script.no_save || guarded {
        MayBuild::No(MUST_NOT_SAVE)
    } else {
        MayBuild::Yes
    }
}

/// The names built just before one case, over every try of it: the needed
/// records' setups, then the shared fixtures, each name once.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Built {
    records: Vec<String>,
    fixtures: Vec<String>,
}

impl Built {
    pub fn add_records(&mut self, names: &[String]) {
        self.records.extend_from_slice(names);
    }

    pub fn add_fixtures(&mut self, names: &[String]) {
        self.fixtures.extend_from_slice(names);
    }

    pub fn names(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for name in self.records.iter().chain(&self.fixtures) {
            if !out.contains(name) {
                out.push(name.clone());
            }
        }
        out
    }
}

/// How many watched starts are preparing.
static PREPARING: AtomicUsize = AtomicUsize::new(0);

/// Held while a watched start looks for and builds a case's data. It holds
/// no browser's lock then, so this is what refuses an environment switch
/// (`commands::environments::refuse_switch`).
pub struct Preparing(());

impl Preparing {
    pub fn begin() -> Preparing {
        PREPARING.fetch_add(1, Ordering::SeqCst);
        Preparing(())
    }

    pub fn is_going() -> bool {
        PREPARING.load(Ordering::SeqCst) > 0
    }
}

impl Drop for Preparing {
    fn drop(&mut self) {
        PREPARING.fetch_sub(1, Ordering::SeqCst);
    }
}
