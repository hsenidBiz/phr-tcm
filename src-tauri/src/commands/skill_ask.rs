//! The window's two ends of the one pending question (`crate::skills::ask`).
//! The answer comes only from here: no AI bridge route calls it.

use crate::skills::ask::{self, AskAnswer, PendingAsk};

/// The question waiting for the person, if any. None while the skill tools
/// are not offered (Experimental off, or Basic mode on).
#[tauri::command]
#[specta::specta]
pub fn skill_ask_pending() -> Option<PendingAsk> {
    if !crate::experimental::tools_offered() {
        return None;
    }
    ask::pending()
}

/// The person's answer to the waiting question.
#[tauri::command]
#[specta::specta]
pub fn skill_ask_answer(id: u32, answer: AskAnswer) -> Result<(), String> {
    if !crate::experimental::tools_offered() {
        return Err(crate::ai_bridge::EXPERIMENTAL_OFF.to_string());
    }
    crate::skills::ask::answer(id, answer)
}
