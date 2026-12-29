//! Each assistant's last few tool calls, for the Assistants card: the tool's
//! name, when it started, how long it took and whether it worked. Nothing
//! else is ever taken in: never an argument, a result or an error text (they
//! can hold logins and case text), and nothing here is logged or stored.
//!
//! Coordination state in memory, like `agents.rs`, not a cache: it says what
//! the connected assistants have just done. It is one `static` mutex that is
//! never held across an await. Calls are filed by `AgentKey`, never by the
//! assistant's number, which the next assistant may take.
//!
//! Calls a connector answers itself, not relayed to the app, are not listed.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

use super::agents::AgentKey;

/// The most calls kept for one agent.
pub const KEPT: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum CallOutcome {
    Running,
    Done,
    Failed,
}

/// One tool call, as the card shows it. No value in it moves by itself: the
/// webview counts a running call's time from `started_ms`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct RecentCall {
    /// Unique while the app runs; tells the rows apart.
    pub id: u32,
    pub tool: String,
    pub started_ms: f64,
    pub duration_ms: Option<u32>,
    pub outcome: CallOutcome,
}

/// Oldest first.
static CALLS: Mutex<Vec<(AgentKey, RecentCall)>> = Mutex::new(Vec::new());
static NEXT_ID: AtomicU32 = AtomicU32::new(1);

fn calls() -> MutexGuard<'static, Vec<(AgentKey, RecentCall)>> {
    CALLS.lock().unwrap_or_else(|e| e.into_inner())
}

/// A call being answered. Dropped without `finish` (a panic, an answer that
/// never came out) it is Failed, so none is left running.
pub struct Going {
    id: u32,
    started_ms: u64,
    finished: bool,
}

/// Records the start of a call to `tool`. None, and nothing kept, for any
/// text that is not the name of one of the app's tools: a name is the
/// assistant's own text until it matches one. Whether that tool is offered
/// now is the caller's check (`mcp_relay`).
pub fn begin(key: &AgentKey, tool: &str, now_ms: u64) -> Option<Going> {
    let tool = crate::mcp::tool_names().iter().find(|name| *name == tool)?.clone();
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let call = RecentCall { id, tool, started_ms: now_ms as f64, duration_ms: None, outcome: CallOutcome::Running };
    let mut all = calls();
    all.push((key.clone(), call));
    let mine: Vec<usize> = all.iter().enumerate().filter(|(_, (k, _))| k == key).map(|(i, _)| i).collect();
    if mine.len() > KEPT {
        let finished = mine.iter().find(|&&i| all[i].1.outcome != CallOutcome::Running);
        let gone = *finished.unwrap_or(&mine[0]);
        all.remove(gone);
    }
    Some(Going { id, started_ms: now_ms, finished: false })
}

impl Going {
    pub fn finish(mut self, worked: bool, now_ms: u64) {
        self.end(if worked { CallOutcome::Done } else { CallOutcome::Failed }, now_ms);
    }

    /// Nothing to do for a call that was forgotten or pushed out meanwhile.
    fn end(&mut self, outcome: CallOutcome, now_ms: u64) {
        self.finished = true;
        let took = u32::try_from(now_ms.saturating_sub(self.started_ms)).unwrap_or(u32::MAX);
        if let Some((_, call)) = calls().iter_mut().find(|(_, c)| c.id == self.id) {
            call.outcome = outcome;
            call.duration_ms = Some(took);
        }
    }
}

impl Drop for Going {
    fn drop(&mut self) {
        if !self.finished {
            self.end(CallOutcome::Failed, crate::autorun::sessions::now_ms());
        }
    }
}

/// The agent's calls, newest first.
pub fn of(key: &AgentKey) -> Vec<RecentCall> {
    calls().iter().rev().filter(|(k, _)| k == key).map(|(_, c)| c.clone()).collect()
}

pub fn forget(key: &AgentKey) {
    calls().retain(|(k, _)| k != key);
}

/// Forgets every agent of one connector: the session and its named subagents,
/// which share its id.
pub fn forget_session(id: &str) {
    calls().retain(|(k, _)| k.id != id);
}
