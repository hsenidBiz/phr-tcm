//! The one question an assistant may have waiting for the person at a time.
//! An assistant raises it (`ask_user`, or `skill_publish`'s confirm) and waits;
//! only the window answers, through the `skill_ask_answer` command. Nothing
//! reachable from the AI bridge answers.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

/// Whether Test Case Manager has a screen that can answer a question. The
/// Test Case Generator screen (Phase 3) is the first one: it flips this to
/// `true`. Until then `ask_user` and `skill_publish`, the two tools that wait
/// for the person, are not offered anywhere (`asking_offered`): no window
/// could answer, so every call would only time out.
pub const SCREEN_READY: bool = false;

/// The tools that wait for the person's answer in Test Case Manager.
pub const ASKING_TOOLS: &[&str] = &["ask_user", "skill_publish"];

/// Whether the tools that ask the person are offered: Experimental's skill
/// tools are offered (`experimental_offered`) and a screen can answer them.
/// Both are passed in so each combination is testable; production passes
/// `SCREEN_READY`.
pub fn asking_offered(experimental_offered: bool, screen_ready: bool) -> bool {
    experimental_offered && screen_ready
}

/// Said when an asking tool (or its bridge route) is called while no screen can answer.
pub fn not_yet(tool: &str) -> String {
    format!("The `{tool}` tool arrives with the Test Case Generator screen in a later update.")
}

/// How long `ask_user` waits for the person. Under the proxy's 300 s limit on
/// one bridge call (`mcp/bridge.rs`).
pub const ASK_TIMEOUT_SECS: u64 = 240;
/// How long a publish confirm waits. Shorter than `ASK_TIMEOUT_SECS`, so the reads and
/// writes that follow the yes (up to 20 tries per attachment, the pages) still fit under
/// the proxy's 300 s limit on one bridge call.
pub const PUBLISH_CONFIRM_SECS: u64 = 150;

pub const BUSY: &str = "Another question is already waiting in Test Case Manager: wait for the person to answer it.";
pub const STALE: &str = "That question is no longer waiting.";
pub const TIMED_OUT: &str = "No answer in Test Case Manager within the time allowed. Ask the person to answer in Test Case Manager, then ask again.";

const MAX_TEXT_CHARS: usize = 20_000;
const MAX_FILES: usize = 50;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum AskKind {
    Review,
    Confirm,
    Publish,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct PendingAsk {
    pub id: u32,
    pub feature: Option<String>,
    pub kind: AskKind,
    pub title: String,
    pub text: String,
    /// Workspace-relative, for the review panel.
    pub files: Vec<String>,
    /// For example the publish dry run. Any JSON: `unknown` in TypeScript.
    #[specta(type = specta_typescript::Unknown)]
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, specta::Type)]
pub struct AskAnswer {
    pub yes: bool,
    #[serde(default)]
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum AskOutcome {
    Answered { yes: bool, text: Option<String> },
    TimedOut,
    Busy,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewAsk {
    pub feature: Option<String>,
    pub kind: AskKind,
    pub title: String,
    pub text: String,
    pub files: Vec<String>,
    pub payload: serde_json::Value,
}

static SLOT: Mutex<Option<(PendingAsk, oneshot::Sender<AskAnswer>)>> = Mutex::new(None);
static NEXT_ID: AtomicU32 = AtomicU32::new(1);

fn slot() -> std::sync::MutexGuard<'static, Option<(PendingAsk, oneshot::Sender<AskAnswer>)>> {
    SLOT.lock().unwrap_or_else(|e| e.into_inner())
}

/// The question waiting now, if any.
pub fn pending() -> Option<PendingAsk> {
    slot().as_ref().map(|(p, _)| p.clone())
}

/// Clears the slot when `ask` ends any way at all (answer, timeout, the
/// caller dropped), but only if it still holds this question.
struct Clear(u32);

impl Drop for Clear {
    fn drop(&mut self) {
        let cleared = {
            let mut g = slot();
            if g.as_ref().is_some_and(|(p, _)| p.id == self.0) {
                *g = None;
                true
            } else {
                false
            }
        };
        // The guard above is gone: a sink reads the store.
        if cleared {
            super::events::ask_changed();
        }
    }
}

/// Raise a question and wait for the person. `Busy` at once when one is
/// already waiting.
pub async fn ask(question: NewAsk, wait: Duration) -> AskOutcome {
    let (tx, rx) = oneshot::channel();
    let id = {
        let mut g = slot();
        if g.is_some() {
            return AskOutcome::Busy;
        }
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        *g = Some((
            PendingAsk {
                id,
                feature: question.feature,
                kind: question.kind,
                title: question.title,
                text: question.text,
                files: question.files,
                payload: question.payload,
            },
            tx,
        ));
        id
    };
    let _clear = Clear(id);
    super::events::ask_changed();
    match tokio::time::timeout(wait, rx).await {
        Ok(Ok(a)) => AskOutcome::Answered { yes: a.yes, text: a.text },
        _ => AskOutcome::TimedOut,
    }
}

/// Answer the waiting question. `Err(STALE)` when `id` is not the one waiting.
/// Only `commands/skill_ask.rs` calls this.
pub fn answer(id: u32, a: AskAnswer) -> Result<(), String> {
    let taken = {
        let mut g = slot();
        if g.as_ref().is_some_and(|(p, _)| p.id == id) {
            g.take()
        } else {
            None
        }
    };
    let Some((_, tx)) = taken else {
        return Err(STALE.to_string());
    };
    // The waiting side may have just gone; then there is nobody to tell.
    let _ = tx.send(a);
    super::events::ask_changed();
    Ok(())
}

/// Read the `/skills/ask` body. Only `review` and `confirm` can be raised
/// this way, so an assistant never raises a publish question; and no field
/// of the body answers anything.
pub fn parse_new_ask(body: &str) -> Result<NewAsk, String> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(|_| "the question is not valid JSON".to_string())?;
    let obj = v.as_object().ok_or("the question must be a JSON object")?;
    let kind = match obj.get("kind").and_then(|k| k.as_str()).unwrap_or("review") {
        "review" => AskKind::Review,
        "confirm" => AskKind::Confirm,
        _ => return Err("kind must be review or confirm".to_string()),
    };
    let title = obj.get("title").and_then(|t| t.as_str()).map(str::trim).unwrap_or("");
    if title.is_empty() {
        return Err("title is required".to_string());
    }
    let text = obj.get("text").and_then(|t| t.as_str()).unwrap_or("");
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(format!("text is over {MAX_TEXT_CHARS} characters"));
    }
    let feature = obj.get("feature").and_then(|f| f.as_str()).filter(|f| !f.is_empty()).map(str::to_string);
    let files: Vec<String> = match obj.get("files") {
        None | Some(serde_json::Value::Null) => vec![],
        Some(serde_json::Value::Array(a)) => a
            .iter()
            .map(|f| f.as_str().map(str::to_string).ok_or("each file must be a path"))
            .collect::<Result<_, _>>()?,
        Some(_) => return Err("files must be a list of paths".to_string()),
    };
    if files.len() > MAX_FILES {
        return Err(format!("at most {MAX_FILES} files"));
    }
    if !files.is_empty() && feature.is_none() {
        return Err("files need feature, the workspace skill_setup returned".to_string());
    }
    for f in &files {
        if crate::fs_safe::safe_entry(f).is_none() {
            return Err("each file must be a path inside the workspace".to_string());
        }
    }
    Ok(NewAsk {
        feature,
        kind,
        title: title.to_string(),
        text: text.to_string(),
        files,
        // Never taken from the body: only `skill_publish` fills a payload.
        payload: serde_json::Value::Null,
    })
}
