//! Whether the person has unsaved work in an editor that a switch of
//! environment would close. The window says so (`useHoldsUnsavedWork`) and
//! says false when it starts, so a reload clears it. Held in memory only; it
//! carries no content and names no editor. Only an assistant's switch reads it.

use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Default)]
pub struct UnsavedWork(AtomicBool);

impl UnsavedWork {
    pub fn set(&self, open: bool) {
        self.0.store(open, Ordering::SeqCst);
    }

    pub fn get(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

#[tauri::command]
#[specta::specta]
pub fn set_unsaved_work(state: tauri::State<'_, UnsavedWork>, open: bool) {
    state.set(open);
}
