//! The window's two ends of the one pending question (`crate::skills::ask`).
//! The answer comes only from here: no AI bridge route calls it.

use crate::skills::ask::{self, AskAnswer, PendingAsk};

/// The question waiting for the person, if any. None while Experimental
/// features are off.
#[tauri::command]
#[specta::specta]
pub fn skill_ask_pending() -> Option<PendingAsk> {
    if !crate::experimental::on() {
        return None;
    }
    ask::pending()
}

/// The person's answer to the waiting question.
#[tauri::command]
#[specta::specta]
pub fn skill_ask_answer(id: u32, answer: AskAnswer) -> Result<(), String> {
    crate::experimental::require()?;
    crate::skills::ask::answer(id, answer)
}
