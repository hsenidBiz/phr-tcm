//! What the skill tools tell the app, without holding an `AppHandle`: the app
//! adds a sink at startup that says so to the window. Same shape as
//! `autorun::store::on_scripts_changed`.

use std::sync::{Arc, Mutex};

type WorkspaceSink = Arc<dyn Fn(&str) + Send + Sync>;
type PageSink = Arc<dyn Fn(&str) + Send + Sync>;
type AskSink = Arc<dyn Fn() + Send + Sync>;

static WORKSPACE: Mutex<Vec<WorkspaceSink>> = Mutex::new(Vec::new());
static PAGES: Mutex<Vec<PageSink>> = Mutex::new(Vec::new());
static ASK: Mutex<Vec<AskSink>> = Mutex::new(Vec::new());

/// Be told of every workspace change from now on, as the feature's folder name.
pub fn on_workspace_changed(f: impl Fn(&str) + Send + Sync + 'static) {
    WORKSPACE.lock().unwrap_or_else(|e| e.into_inner()).push(Arc::new(f));
}

/// Say that a feature's workspace changed. Nothing happens until a sink is set.
pub fn workspace_changed(feature: &str) {
    // Copied out first: a sink runs with no lock of this module held.
    let sinks: Vec<WorkspaceSink> = WORKSPACE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for s in sinks {
        s(feature);
    }
}

/// Be told of every preview page defined, replaced or removed, as its id.
pub fn on_page_changed(f: impl Fn(&str) + Send + Sync + 'static) {
    PAGES.lock().unwrap_or_else(|e| e.into_inner()).push(Arc::new(f));
}

/// Say that a preview page changed. Nothing happens until a sink is set.
pub fn page_changed(id: &str) {
    // Copied out first: a sink runs with no lock of this module held.
    let sinks: Vec<PageSink> = PAGES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for s in sinks {
        s(id);
    }
}

/// Be told whenever the pending question changes.
pub fn on_ask_changed(f: impl Fn() + Send + Sync + 'static) {
    ASK.lock().unwrap_or_else(|e| e.into_inner()).push(Arc::new(f));
}

/// Say that the pending question changed. Call it with no lock of the ask
/// store held: a sink reads the store.
pub fn ask_changed() {
    let sinks: Vec<AskSink> = ASK.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for s in sinks {
        s();
    }
}
