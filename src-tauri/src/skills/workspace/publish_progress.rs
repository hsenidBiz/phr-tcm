//! The progress a publish tells the window while it writes to the wiki. One
//! `Progress` lives for the writes of one publish: it says "0 of N" when it
//! starts, one more after each write, and "finished" when it is dropped, so a
//! failure anywhere in the writes ends the bar too.

use crate::skills::events::{publish_progress, PublishProgress, PublishStep};

pub struct Progress {
    feature: String,
    steps: Vec<PublishStep>,
    done: usize,
}

impl Progress {
    /// Begin: `steps` is what each write is, in order. Says "0 of N" at once.
    pub fn start(feature: &str, steps: Vec<PublishStep>) -> Self {
        let p = Self { feature: feature.to_string(), steps, done: 0 };
        p.say(false);
        p
    }

    /// One write is done.
    pub fn wrote(&mut self) {
        self.done = (self.done + 1).min(self.steps.len());
        self.say(false);
    }

    fn say(&self, finished: bool) {
        let step = if finished { PublishStep::Done } else { self.steps.get(self.done).copied().unwrap_or(PublishStep::Done) };
        publish_progress(&PublishProgress {
            feature: self.feature.clone(),
            done: u32::try_from(self.done).unwrap_or(u32::MAX),
            total: u32::try_from(self.steps.len()).unwrap_or(u32::MAX),
            step,
            finished,
        });
    }
}

impl Drop for Progress {
    fn drop(&mut self) {
        self.say(true);
    }
}
