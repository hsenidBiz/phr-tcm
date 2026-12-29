//! What a run's trips said that the case itself must be told: which side an
//! area with none was opened on, and what could not be put back.
//!
//! As `closed_errors`: the walk notes a sentence, whoever runs a case wraps
//! it in `collecting`, and the sentences travel with the task, so a setup's
//! or a build's trip in a browser of its own is counted too. Each distinct
//! sentence once. Outside any `collecting` a note goes nowhere.

use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Said {
    /// The side sentences: they go on the case's notice.
    pub side: Vec<String>,
    /// What could not be put back.
    pub lost: Vec<String>,
}

impl Said {
    pub fn add(&mut self, more: &Said) {
        push_new(&mut self.side, &more.side);
        push_new(&mut self.lost, &more.lost);
    }
}

fn push_new(into: &mut Vec<String>, more: &[String]) {
    for s in more {
        if !into.contains(s) {
            into.push(s.clone());
        }
    }
}

type Tally = Arc<Mutex<Said>>;

tokio::task_local! {
    static HERE: Tally;
}

fn held(t: &Tally) -> MutexGuard<'_, Said> {
    t.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn note_side(sentence: &str) {
    let _ = HERE.try_with(|t| push_new(&mut held(t).side, &[sentence.to_string()]));
}

pub(super) fn note_lost(sentence: &str) {
    let _ = HERE.try_with(|t| push_new(&mut held(t).lost, &[sentence.to_string()]));
}

/// Run `work`, and answer what was said during it as well. Inside another
/// `collecting`, the outer one has it too.
pub async fn collecting<F: Future>(work: F) -> (F::Output, Said) {
    let outer = HERE.try_with(Arc::clone).ok();
    let mine = Tally::default();
    let out = HERE.scope(mine.clone(), Box::pin(work)).await;
    let got = held(&mine).clone();
    if let Some(outer) = outer {
        held(&outer).add(&got);
    }
    (out, got)
}

/// What was said so far in the `collecting` this is in, which then starts
/// again from nothing.
pub fn take() -> Said {
    HERE.try_with(|t| std::mem::take(&mut *held(t))).unwrap_or_default()
}

/// A case's notice with the side sentences it does not already carry.
pub fn on_notice(notice: Option<String>, said: &Said) -> Option<String> {
    said.side.iter().fold(notice, |notice, s| match notice {
        Some(n) if n.contains(s.as_str()) => Some(n),
        Some(n) => Some(format!("{n}; {s}")),
        None => Some(s.clone()),
    })
}
