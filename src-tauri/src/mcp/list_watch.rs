//! Watching the app's tool list, so a change reaches the client as `tools/list_changed`.

use std::io::{Write};
use super::*;

/// How often the connector asks the app whether its tool list changed.
pub const LIST_POLL: std::time::Duration = std::time::Duration::from_secs(5);

/// The notice that tells the client to ask for `tools/list` again.
pub const LIST_CHANGED: &str = r#"{"jsonrpc":"2.0","method":"notifications/tools/list_changed"}"#;

/// What one look at the app's tool list showed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListSeen {
    /// The app's version of its tool list.
    Version(String),
    /// The app could not be reached.
    Down,
    /// An older app without the route: it can never be watched.
    Unsupported,
}

/// Whether `now` is a change worth a notice after `last`. The first reading only records; an app that
/// cannot be watched never triggers one; going down or coming back counts as a change.
pub fn notice_due(last: Option<&ListSeen>, now: &ListSeen) -> bool {
    match last {
        // An old app replaced by a new one: its tool list may differ from the one answered locally.
        Some(ListSeen::Unsupported) => matches!(now, ListSeen::Version(_)),
        None => false,
        Some(_) if *now == ListSeen::Unsupported => false,
        Some(last) => last != now,
    }
}

/// A reading of the app's tool list, or None when it gave no reading (it could not read its own list).
pub type SharedListReader = std::sync::Arc<dyn Fn() -> Option<ListSeen> + Send + Sync>;

/// The reading at the handshake `handshake`: 200 a version, 404 unsupported, a failed send down, anything
/// else (the app could not read its own list) no reading. Gives up after `RELAY_QUICK_TIMEOUT`.
pub fn read_list_at(handshake: &std::path::Path) -> Option<ListSeen> {
    match request_app_at(handshake, "GET", crate::mcp_relay::LIST_VERSION_PATH, "", RELAY_QUICK_TIMEOUT) {
        Ok((200, text)) => serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|v| v["version"].as_str().map(|s| ListSeen::Version(s.to_string()))),
        Ok((404, _)) => Some(ListSeen::Unsupported),
        Ok(_) => None,
        Err(_) => Some(ListSeen::Down),
    }
}

/// `read_list_at` the running app's handshake.
pub fn read_list() -> Option<ListSeen> {
    read_list_at(&crate::ai_bridge::handshake_path())
}

/// One look: no reading changes nothing; otherwise a due notice is written whole under the output lock, and
/// the reading becomes `last`.
pub fn watch_step<W: Write>(last: &mut Option<ListSeen>, now: Option<ListSeen>, out: &std::sync::Mutex<W>) {
    let Some(now) = now else { return };
    if notice_due(last.as_ref(), &now) {
        write_response_line(out, LIST_CHANGED);
    }
    *last = Some(now);
}

/// How the connector watches the app's tool list.
#[derive(Clone)]
pub struct Watch {
    pub read: SharedListReader,
    pub poll: std::time::Duration,
}

impl Watch {
    /// The running app, every `LIST_POLL`.
    pub fn real() -> Watch {
        Watch { read: std::sync::Arc::new(read_list), poll: LIST_POLL }
    }
}

/// The watcher thread: records a first reading, then looks every `poll`. A reading on `listed` was taken
/// BEFORE a `tools/list` was answered, so it is recorded without a notice: a change after it is announced
/// on the next poll, never lost. Ends when `listed` is dropped.
pub(super) fn run_watcher<W: Write>(
    watch: Watch,
    out: std::sync::Arc<std::sync::Mutex<W>>,
    listed: std::sync::mpsc::Receiver<Option<ListSeen>>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    use std::sync::atomic::Ordering;
    use std::sync::mpsc::RecvTimeoutError;
    let mut last: Option<ListSeen> = None;
    watch_step(&mut last, (watch.read)(), &out);
    loop {
        match listed.recv_timeout(watch.poll) {
            Ok(taken) => {
                if taken.is_some() {
                    last = taken;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                let now = (watch.read)();
                // The input closed while the app was being asked: nothing more is written.
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                watch_step(&mut last, now, &out);
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}
