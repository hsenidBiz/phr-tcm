//! One listing at a time for each kept listing: whoever asks while another is
//! making it waits, and is answered by the listing that finished after it
//! began to ask, its output lines included; a refresh only by one that also
//! STARTED after it asked, so that it sees what was changed before. A failure
//! is shared the same way. A listing that was stopped, or never started, is
//! not: the next one waiting lists for itself. A listing going when a Refresh
//! forgets its kept list (`spoil`) keeps and shares nothing.

use crate::pw_repo::ask::Ask;
use crate::pw_repo::process::{self, RunEvent, RunId, Sink};
use crate::pw_repo::runner::{LIST_STOPPED, LIST_TIMEOUT};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError, Weak};
use std::time::{Duration, Instant};

/// The most output lines kept for those waiting.
const LINES: usize = 2000;

/// How long one waits for another's listing: all the time its maker is
/// allowed, for the run slot, the listing and the last of its output.
const FOLLOW_WAIT: Duration =
    Duration::from_secs(process::SLOT_WAIT.as_secs() + LIST_TIMEOUT.as_secs() + process::OUTPUT_GRACE.as_secs());

pub fn waited_too_long(waited: Duration) -> bool {
    waited >= FOLLOW_WAIT
}

#[derive(Default)]
struct Flight {
    /// Held while a listing is made.
    turn: Mutex<()>,
    last: Mutex<Option<Landed>>,
    /// When a Refresh last forgot the kept list; held while a list is kept.
    spoiled: Mutex<Option<u64>>,
}

#[derive(Clone)]
struct Landed {
    started: u64,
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

fn flights() -> &'static Mutex<Option<HashMap<String, Weak<Flight>>>> {
    static ALL: Mutex<Option<HashMap<String, Weak<Flight>>>> = Mutex::new(None);
    &ALL
}

/// What parts the kept list's key from the files it was asked for with.
fn joined(key: &str, print: &str) -> String {
    format!("{key}\n{print}")
}

/// A Refresh is about to forget the list kept under `key`: no listing of it
/// going now may keep or share its own.
pub(super) fn spoil(key: &str) {
    let prefix = joined(key, "");
    let going: Vec<Arc<Flight>> = locked(flights())
        .iter()
        .flatten()
        .filter(|(k, _)| k.starts_with(&prefix))
        .filter_map(|(_, f)| f.upgrade())
        .collect();
    for f in going {
        *locked(&f.spoiled) = Some(tick());
    }
}

/// The flight of `key`, shared by everyone asking for it now and gone when
/// the last one leaves.
fn flight(key: &str) -> Arc<Flight> {
    let mut all = locked(flights());
    let all = all.get_or_insert_with(HashMap::new);
    all.retain(|_, f| f.strong_count() > 0);
    if let Some(f) = all.get(key).and_then(Weak::upgrade) {
        return f;
    }
    let f = Arc::new(Flight::default());
    all.insert(key.to_string(), Arc::downgrade(&f));
    f
}

/// Keeps what was made, unless a Refresh forgot the list while it was made.
pub(super) type Keeper<'a> = dyn Fn(&dyn Fn() -> Arc<Value>) -> Option<Arc<Value>> + 'a;

/// The listing kept under `key` at `print`: another's when one lands while
/// this waits, else the `kept` one, else `make`'s. `make` sends its output to
/// the sink it is given, and keeps its list through the keeper.
pub(super) fn one_at_a_time(
    key: &str,
    print: &str,
    refresh: bool,
    ask: Option<&Ask>,
    show: &Sink,
    kept: impl FnOnce() -> Option<Arc<Value>>,
    make: impl FnOnce(&Sink, &Keeper) -> Result<Arc<Value>, String>,
) -> Result<Arc<Value>, String> {
    let flight = flight(&joined(key, print));
    let began = tick();
    let since = Instant::now();
    let _turn = loop {
        Ask::check(ask)?;
        match flight.turn.try_lock() {
            Ok(g) => break g,
            Err(TryLockError::Poisoned(p)) => break p.into_inner(),
            Err(TryLockError::WouldBlock) if !waited_too_long(since.elapsed()) => std::thread::sleep(Duration::from_millis(50)),
            Err(TryLockError::WouldBlock) => return Err(process::busy_sentence("npx playwright test --list")),
        }
    };
    Ask::check(ask)?;
    let landed = locked(&flight.last).clone().filter(|l| if refresh { l.started > began } else { l.at > began });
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
    let started = tick();
    let unspoiled = |spoiled: &Option<u64>| spoiled.is_none_or(|at| at < started);
    let result = make(&record, &|keep| {
        let spoiled = locked(&flight.spoiled);
        unspoiled(&spoiled).then(keep)
    });
    let shareable = ran.load(Ordering::SeqCst) && result.as_ref().err().is_none_or(|e| e != LIST_STOPPED);
    if shareable && unspoiled(&locked(&flight.spoiled)) {
        *locked(&flight.last) = Some(Landed { started, at: tick(), result: result.clone(), lines: locked(&lines).clone() });
    }
    result
}
