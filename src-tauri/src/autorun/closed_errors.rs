//! The application's own error messages the runner closed, counted by the
//! recipe's name for each, so a case can say so and a closed message never
//! hides a defect.
//!
//! Whatever closes one calls `note`; whoever prepares and runs a case wraps
//! it in `collecting`. The count travels with the task, not with a browser,
//! so what a setup or a build closed in a browser of its own for that case
//! is counted too. Outside any `collecting` a note goes nowhere: the log
//! already has it.

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard};

/// How many times each error pop-up was closed, by the recipe's name.
pub type ClosedErrors = BTreeMap<String, u32>;

type Tally = Arc<Mutex<ClosedErrors>>;

tokio::task_local! {
    static HERE: Tally;
}

fn held(t: &Tally) -> MutexGuard<'_, ClosedErrors> {
    t.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn add(into: &mut ClosedErrors, more: &ClosedErrors) {
    for (name, n) in more {
        *into.entry(name.clone()).or_default() += n;
    }
}

/// One error message called `name` was closed, and is gone.
pub fn note(name: &str) {
    let _ = HERE.try_with(|t| *held(t).entry(name.to_string()).or_default() += 1);
}

/// Run `work`, and answer what was closed during it as well. Inside another
/// `collecting`, the outer one has it too.
pub async fn collecting<F: Future>(work: F) -> (F::Output, ClosedErrors) {
    let outer = HERE.try_with(Arc::clone).ok();
    let mine = Tally::default();
    // Boxed: what is run is often a whole case's state.
    let out = HERE.scope(mine.clone(), Box::pin(work)).await;
    let got = held(&mine).clone();
    if let Some(outer) = outer {
        add(&mut held(&outer), &got);
    }
    (out, got)
}

/// What was closed so far in the `collecting` this is in, which then starts
/// again from nothing.
pub fn take() -> ClosedErrors {
    HERE.try_with(|t| std::mem::take(&mut *held(t))).unwrap_or_default()
}

/// What the report and the assistant's answer say of them.
pub fn line(closed: &ClosedErrors) -> String {
    let each: Vec<String> = closed
        .iter()
        .map(|(name, n)| if *n == 1 { name.clone() } else { format!("{name} ({n} times)") })
        .collect();
    format!("The application's own error message was closed during the run: {}. The result was not changed", each.join(", "))
}
