//! The future behind the two `collecting`s (`closed_errors`,
//! `area_learning`): work run with a task-local tally of its own, which the
//! one around it gets too.
//!
//! Written by hand rather than as an `async fn`: what is run is often a whole
//! case's or a whole run's state, and in a debug build every `async` layer
//! around it keeps copies of it in its frames (`tests/suite/stack_budget.rs`).

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio::task::futures::TaskLocalFuture;
use tokio::task::LocalKey;

pub struct Tallying<T: 'static, F, G> {
    key: &'static LocalKey<T>,
    mine: T,
    /// The tally around this one, looked up when the work first runs.
    outer: Option<Option<T>>,
    inner: Pin<Box<TaskLocalFuture<T, F>>>,
    /// What this tally holds, after adding it to the one around it.
    done: fn(&T, Option<&T>) -> G,
}

impl<T: Clone + Unpin + Send + 'static, F: Future, G> Tallying<T, F, G> {
    pub fn new(key: &'static LocalKey<T>, mine: T, work: F, done: fn(&T, Option<&T>) -> G) -> Self {
        let inner = Box::pin(key.scope(mine.clone(), work));
        Tallying { key, mine, outer: None, inner, done }
    }
}

impl<T: Clone + Unpin + Send + 'static, F: Future, G> Future for Tallying<T, F, G> {
    type Output = (F::Output, G);

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        let key = this.key;
        this.outer.get_or_insert_with(|| key.try_with(Clone::clone).ok());
        let Poll::Ready(out) = this.inner.as_mut().poll(cx) else {
            return Poll::Pending;
        };
        let around = this.outer.as_ref().and_then(Option::as_ref);
        Poll::Ready((out, (this.done)(&this.mine, around)))
    }
}
