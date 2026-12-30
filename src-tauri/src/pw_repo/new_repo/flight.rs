//! One listing at a time for each kept listing: whoever asks while another is
//! making it waits, and is answered by the listing that finished after it
//! began to ask, its output lines included. A failure is shared the same way.
//! A listing that was stopped, or never started, is not: the next one waiting
//! lists for itself.

use crate::pw_repo::ask::Ask;
use crate::pw_repo::process::{self, RunEvent, RunId, Sink};
use crate::pw_repo::runner::LIST_STOPPED;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError, Weak};
use std::time::{Duration, Instant};

/// The most output lines kept for those waiting.
const LINES: usize = 2000;

#[derive(Default)]
struct Flight {
    /// Held while a listing is made.
    turn: Mutex<()>,
    last: Mutex<Option<Landed>>,
}

#[derive(Clone)]
struct Landed {
    at: u64,
    result: Result<Arc<Value>, String>,
    lines: Vec<(RunId, String)>,
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Orders "began to ask" against "finished".
fn tick() -> u64 {
    static T: AtomicU64 = AtomicU64::new(0);
    T.fetch_add(1, Ordering::SeqCst)
}

/// The flight of `key`, shared by everyone asking for it now and gone when
/// the last one leaves.
fn flight(key: &str) -> Arc<Flight> {
    static ALL: Mutex<Option<HashMap<String, Weak<Flight>>>> = Mutex::new(None);
    let mut all = locked(&ALL);
    let all = all.get_or_insert_with(HashMap::new);
    all.retain(|_, f| f.strong_count() > 0);
    if let Some(f) = all.get(key).and_then(Weak::upgrade) {
        return f;
    }
    let f = Arc::new(Flight::default());
    all.insert(key.to_string(), Arc::downgrade(&f));
    f
}

/// The listing of `key`: another's when one lands while this waits, else the
/// `kept` one, else `make`'s. `make` sends its output to the sink it is given.
pub(super) fn one_at_a_time(
    key: &str,
    ask: Option<&Ask>,
    show: &Sink,
    kept: impl FnOnce() -> Option<Arc<Value>>,
    make: impl FnOnce(&Sink) -> Result<Arc<Value>, String>,
) -> Result<Arc<Value>, String> {
    let flight = flight(key);
    let began = tick();
    let until = Instant::now() + process::SLOT_WAIT;
    let _turn = loop {
        Ask::check(ask)?;
        match flight.turn.try_lock() {
            Ok(g) => break g,
            Err(TryLockError::Poisoned(p)) => break p.into_inner(),
            Err(TryLockError::WouldBlock) if Instant::now() < until => std::thread::sleep(Duration::from_millis(50)),
            Err(TryLockError::WouldBlock) => return Err(process::busy_sentence("npx playwright test --list")),
        }
    };
    Ask::check(ask)?;
    let landed = locked(&flight.last).clone().filter(|l| l.at > began);
    if let Some(l) = landed {
        for (run, line) in l.lines {
            show(RunEvent::Output { run, line });
        }
        return l.result;
    }
    if let Some(v) = kept() {
        return Ok(v);
    }
    let lines = Arc::new(Mutex::new(Vec::new()));
    let ran = Arc::new(AtomicBool::new(false));
    let record: Sink = {
        let (show, lines, ran) = (show.clone(), lines.clone(), ran.clone());
        Arc::new(move |event| {
            match &event {
                RunEvent::Output { run, line } => {
                    let mut lines = locked(&lines);
                    if lines.len() < LINES {
                        lines.push((*run, line.clone()));
                    }
                }
                RunEvent::Done { .. } => ran.store(true, Ordering::SeqCst),
            }
            show(event);
        })
    };
    let result = make(&record);
    if ran.load(Ordering::SeqCst) && result.as_ref().err().is_none_or(|e| e != LIST_STOPPED) {
        *locked(&flight.last) = Some(Landed { at: tick(), result: result.clone(), lines: locked(&lines).clone() });
    }
    result
}
