//! One press or query of the webview, by the id it made, so that it can be
//! stopped wherever it is: waiting for the run slot or for another's listing,
//! between its steps, or running. A stopped ask starts nothing afterwards,
//! and stopping one touches no other.
//!
//! An ask is known only while something holds it: its command, or the run it
//! started. So the list of them cannot grow, and an id seen again is a new
//! ask that inherits nothing.

use super::{process, runner};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

#[derive(Debug)]
struct Inner {
    id: String,
    stopped: AtomicBool,
}

#[derive(Debug, Clone)]
pub struct Ask(Arc<Inner>);

fn live() -> std::sync::MutexGuard<'static, BTreeMap<String, Weak<Inner>>> {
    static LIVE: Mutex<BTreeMap<String, Weak<Inner>>> = Mutex::new(BTreeMap::new());
    LIVE.lock().unwrap_or_else(|e| e.into_inner())
}

impl Drop for Inner {
    fn drop(&mut self) {
        let mut live = live();
        // Not an ask of the same id that began since.
        if live.get(&self.id).is_some_and(|w| std::ptr::eq(w.as_ptr(), self)) {
            live.remove(&self.id);
        }
    }
}

impl Ask {
    pub fn begin(id: &str) -> Ask {
        let inner = Arc::new(Inner { id: id.to_string(), stopped: AtomicBool::new(false) });
        live().insert(id.to_string(), Arc::downgrade(&inner));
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

/// Stops the ask `id`; `false` when there is no such ask going.
pub fn stop(id: &str) -> bool {
    let found = live().get(id).and_then(Weak::upgrade);
    let Some(ask) = found.map(Ask) else { return false };
    // Marked before the slot is looked at: a start reads the mark under the
    // slot's lock, so it either sees it or is seen here.
    ask.0.stopped.store(true, Ordering::SeqCst);
    process::end_ask(&ask);
    true
}

/// How many asks are known, for the tests.
#[doc(hidden)]
pub fn known() -> usize {
    live().len()
}
