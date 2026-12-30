//! What the three starts of a case (unattended, watched, replay to a step)
//! share around `needs_build` and `setup`: whether the run may build, the
//! names of what was built, and the hold on an environment switch while a
//! watched start prepares.

use super::needs_build::{MayBuild, MUST_NOT_SAVE};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// A start in a browser a no-save guard the start may not lift is holding
/// (`guarded`) builds nothing: that guard is about the session. A script's own
/// `no_save` is about what the case does, not the data it starts with: data is
/// built before the case, never in the browser the case then runs in.
pub fn may_build(guarded: bool) -> MayBuild {
    if guarded {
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
    /// Those whose build may have left a record off the Clean up list.
    not_listed: Vec<String>,
}

impl Built {
    /// Nothing built, as a `const`.
    pub const fn new() -> Built {
        Built { records: Vec::new(), fixtures: Vec::new(), not_listed: Vec::new() }
    }

    pub fn add_records(&mut self, names: &[String]) {
        self.records.extend_from_slice(names);
    }

    pub fn add_fixtures(&mut self, names: &[String]) {
        self.fixtures.extend_from_slice(names);
    }

    pub fn add_not_listed(&mut self, names: &[String]) {
        for name in names {
            if !self.not_listed.contains(name) {
                self.not_listed.push(name.clone());
            }
        }
    }

    pub fn not_listed(&self) -> Vec<String> {
        self.not_listed.clone()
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

/// What is said of `names`, whose build may have left a record that is not
/// on the Clean up list (`CaseRecord::not_listed`).
pub fn not_listed_line(names: &[String]) -> String {
    format!("What {} made may still be there and is not on the Clean up list", names.join(", "))
}

/// Said when a watched start is asked for while an earlier one has not
/// finished. The pane knows it by these words
/// (`src/screens/AutoRun/RunPane.tsx`, `STILL_PREPARING`).
pub const STILL_PREPARING: &str = "the last case is still being prepared - wait a moment and start again";

/// The stop flag of the watched start that is preparing, `None` while none is.
static PREPARING: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

fn preparing() -> MutexGuard<'static, Option<Arc<AtomicBool>>> {
    PREPARING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Held while a watched start looks for and builds a case's data. It holds
/// no browser's lock then, so this is what refuses an environment switch
/// (`commands::environments::refuse_switch`), and a second start. Each start
/// has its own stop flag, so no later start undoes a Stop.
pub struct Preparing(Arc<AtomicBool>);

impl Preparing {
    pub fn begin() -> Result<Preparing, String> {
        let flag = Arc::new(AtomicBool::new(false));
        let mut going = preparing();
        if going.is_some() {
            return Err(STILL_PREPARING.to_string());
        }
        *going = Some(flag.clone());
        Ok(Preparing(flag))
    }

    /// This start's stop.
    pub fn cancel(&self) -> &AtomicBool {
        &self.0
    }

    pub fn is_going() -> bool {
        preparing().is_some()
    }
}

impl Drop for Preparing {
    fn drop(&mut self) {
        *preparing() = None;
    }
}

/// Asks the watched start that is preparing, if any, to stop.
pub fn stop_preparing() {
    if let Some(flag) = preparing().as_ref() {
        flag.store(true, Ordering::SeqCst);
    }
}
