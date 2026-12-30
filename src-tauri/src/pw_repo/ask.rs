//! One press or query of the webview, by the id it made, so that it can be
//! stopped wherever it is: waiting for the run slot or for another's listing,
//! between its steps, or running. A stopped ask starts nothing afterwards,
//! and stopping one touches no other.
//!
//! An ask is known only while something holds it: its command, or the run it
//! started, so the list of them cannot grow.
//!
//! A stop can arrive before the command it is for: it is remembered for a
//! short while (`EARLY_FOR`, at most `EARLY_CAP` of them) and that ask begins
//! stopped. The webview's ids are random and never used twice.

use super::{process, runner};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// How long, and how many, stops of asks not yet begun are remembered.
pub const EARLY_FOR: Duration = Duration::from_secs(60);
pub const EARLY_CAP: usize = 64;

#[derive(Debug)]
struct Inner {
    id: String,
    stopped: AtomicBool,
}

#[derive(Debug, Clone)]
pub struct Ask(Arc<Inner>);

/// The asks held, and the stops that arrived before theirs, oldest first.
/// One lock: a stop either finds its ask or is there when it begins.
type Registry = (BTreeMap<String, Weak<Inner>>, Vec<(String, Instant)>);

fn live() -> std::sync::MutexGuard<'static, Registry> {
    static LIVE: Mutex<(BTreeMap<String, Weak<Inner>>, Vec<(String, Instant)>)> = Mutex::new((BTreeMap::new(), Vec::new()));
    LIVE.lock().unwrap_or_else(|e| e.into_inner())
}

impl Drop for Inner {
    fn drop(&mut self) {
        let live = &mut live().0;
        // Not an ask of the same id that began since.
        if live.get(&self.id).is_some_and(|w| std::ptr::eq(w.as_ptr(), self)) {
            live.remove(&self.id);
        }
    }
}

impl Ask {
    pub fn begin(id: &str) -> Ask {
        let mut live = live();
        let (held, early) = &mut *live;
        early.retain(|(_, at)| at.elapsed() < EARLY_FOR);
        let before = early.len();
        early.retain(|(was, _)| was != id);
        let stopped = before != early.len();
        let inner = Arc::new(Inner { id: id.to_string(), stopped: AtomicBool::new(stopped) });
        held.insert(id.to_string(), Arc::downgrade(&inner));
        Ask(inner)
    }

    pub fn id(&self) -> &str {
        &self.0.id
    }

    pub fn stopped(&self) -> bool {
        self.0.stopped.load(Ordering::SeqCst)
    }

    /// Whether this is that very ask.
    pub fn is(&self, other: &Ask) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// `Err` with the stopped answer once `ask` was stopped.
    pub fn check(ask: Option<&Ask>) -> Result<(), String> {
        match ask {
            Some(a) if a.stopped() => Err(runner::LIST_STOPPED.to_string()),
            _ => Ok(()),
        }
    }
}

/// Stops the ask `id`. `false` when none is going: the stop is then kept for
/// one that has not begun.
pub fn stop(id: &str) -> bool {
    let found = {
        let mut live = live();
        let (held, early) = &mut *live;
        let found = held.get(id).and_then(Weak::upgrade);
        if found.is_none() {
            early.retain(|(was, at)| was != id && at.elapsed() < EARLY_FOR);
            early.push((id.to_string(), Instant::now()));
            let over = early.len().saturating_sub(EARLY_CAP);
            early.drain(..over);
        }
        found.map(Ask)
    };
    // Dropped outside the lock: an ask's drop takes it.
    let Some(ask) = found else { return false };
    // Marked before the slot is looked at: a start reads the mark under the
    // slot's lock, so it either sees it or is seen here.
    ask.0.stopped.store(true, Ordering::SeqCst);
    process::end_ask(&ask);
    true
}

/// How many asks are held, and how many early stops are kept, for the tests.
#[doc(hidden)]
pub fn known() -> usize {
    live().0.len()
}

#[doc(hidden)]
pub fn early() -> usize {
    live().1.len()
}
