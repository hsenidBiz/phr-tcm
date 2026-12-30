//! Test doubles shared by the browser tests. Declared once in main.rs for
//! the whole suite, and not every module uses every helper.
#![allow(dead_code)]

use serde_json::{json, Value};
use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use v2_lib::autorun::accounts::Account;
use v2_lib::autorun::recipe::SignInRecipe;
use v2_lib::browser::actions::{CHECK_TEXT_JS, HIGHLIGHT_JS, RESOLVE_URL_JS};
use v2_lib::browser::cdp::{
    no_new_tab, no_tab, tab_did_not_close, tab_taken, CdpError, Driver, Event, MAIN_CANNOT_CLOSE, MAIN_TAB,
};
use v2_lib::browser::dialogs::DialogBook;
use v2_lib::browser::page_errors::PageErrorBook;
use v2_lib::browser::downloads::DownloadEntry;
use v2_lib::browser::expect::{CHECKED_JS, DISABLED_JS, IS_PASSWORD_JS, READ_ATTR_JS, READ_STYLE_JS, READ_TEXT_JS, WRITTEN_TEXT_JS};
use v2_lib::browser::input::{FOCUS_JS, HAS_FOCUS_JS, PROBE_JS};
use v2_lib::browser::locator::VISIBLE_JS;
use v2_lib::browser::net_record::{NetEntry, NetRecord};
use v2_lib::browser::timing::Timing;

type Handler =
    Box<dyn FnMut(&str, &serde_json::Value) -> Result<serde_json::Value, CdpError> + Send>;

/// Where the stack stands now: the address of a local of this call, which
/// only ever compares with another `stack_mark` taken on the same thread
/// (the stack grows down, so a deeper call reads lower).
#[inline(never)]
pub fn stack_mark() -> usize {
    let here = 0u8;
    std::hint::black_box(&here) as *const u8 as usize
}

/// A browser that answers from a closure and remembers every call.
pub struct ScriptedDriver {
    pub calls: Vec<(String, serde_json::Value)>,
    /// Where the stack stood when a test began (`stack_mark`), when it
    /// wants to know how deep a call of this driver is made from there.
    pub stack_from: Option<usize>,
    /// The most stack, in bytes, any call of this driver was made under
    /// since `stack_from`.
    pub deepest_stack: usize,
    /// The label the highlight last drew (`note_drawn_label`), until taken.
    pub drawn_label: Option<String>,
    handler: Handler,
    /// Events already waiting.
    pub events: VecDeque<Event>,
    /// Events that appear once a call to the named method has been made -
    /// how a test says "the load event follows Page.navigate".
    pub on_call_events: Vec<(String, Event)>,
    /// Events that appear while the driver idles (once): how a test says
    /// "that request finished a moment later".
    pub on_idle_events: Vec<Event>,
    /// Events that appear after EVERY call to the named method - how a
    /// test says "the load event follows Page.navigate" when that method
    /// is called more than once (`on_call_events` fires once and is
    /// consumed, which cannot express two navigations).
    pub on_every_call_events: Vec<(String, Event)>,
    pub dialogs: Vec<String>,
    /// Every value handed to `set_deadline`, in order. A wait loop must
    /// leave `Some(&None)` here on every path out, or a later action
    /// inherits a budget that has already run out.
    pub deadlines: Vec<Option<Instant>>,
    /// When no event is waiting, `wait_event` says the browser closed
    /// instead of timing out - a window the person shut.
    pub closed_when_drained: bool,
    /// A call to this method never answers: how a test says "the browser
    /// hung on it".
    pub hang_on: Option<String>,
    /// What `page_log` reports - the lines a real page's requests and
    /// console would have given.
    pub page_log: Vec<String>,
    /// A network record fed from the events this driver emits after a
    /// call, as a real browser's is (`with_net_record`). While it is on,
    /// `Network.*` events go to it and not to `events`, as they do in
    /// `Cdp`. `None` keeps the trait's defaults: no record at all.
    pub net: Option<NetRecord>,
    /// A save the guard stopped, noticed once a call to the named method
    /// has been made - how a test says "the click made the page save".
    pub block_after: Option<(String, String)>,
    /// The sentence `take_save_blocked` hands over, once.
    pub save_blocked: Option<String>,
    /// Saves the page sends when a call to the named method is made:
    /// (on method, request method, address). Stopped only while the driver
    /// guards saves (`is_guarding_saves`), as a guarded browser stops them;
    /// otherwise they go through and nothing is noted.
    pub saves_on_call: Vec<(String, String, String)>,
    /// Saves the page sends when a call this says yes to is made: (says,
    /// request method, address). Each is sent once, and is stopped on the
    /// same terms as `saves_on_call`.
    pub saves_when: Vec<(SaysYes, String, String)>,
    /// A hold asked for with `hold_saves(true)` lets the guard's saves
    /// through, as a real browser's does. Off by default: the fake guards
    /// as it always did, whatever is asked of it.
    pub honour_hold: bool,
    /// Whether a hold is on now (only while `honour_hold`).
    pub hold: bool,
    /// Every `hold_saves` this driver was asked, in order.
    pub holds: Vec<bool>,
    /// How many times the save-click window was opened, and closed.
    pub save_windows: u32,
    pub save_windows_closed: u32,
    /// What `take_saves_stopped` hands over: (method, path).
    pub saves_stopped: Vec<(String, String)>,
    /// Every folder `enable_downloads` was handed, in order.
    pub download_dirs: Vec<std::path::PathBuf>,
    /// What `downloads` reports: a test pushes the entries a real browser
    /// would have followed.
    pub downloads: Vec<DownloadEntry>,
    /// A download that the browser is heard to start once a call to the
    /// named method is made, dated then - how a test says "the browser read
    /// this download's start while that call was answered". Fires once.
    pub downloads_on_call: Vec<(String, DownloadEntry)>,
    /// Its tabs, as a test models them (`Tabs`): which tab each call went
    /// to, and what the tab actions did.
    pub tabs: Tabs,
    /// The run's dialog book, as a real browser's (`Cdp`) keeps it.
    pub book: DialogBook,
    /// A dialog the page opens once a call to the named method is made:
    /// (method, kind, message). Answered at once, as `Cdp` answers one - the
    /// answer is recorded as a `Page.handleJavaScriptDialog` call in the tab
    /// the dialog opened in - and, when nobody expected it, noted for
    /// `take_dialogs`. Fires once.
    pub dialogs_on_call: Vec<(String, String, String)>,
    /// `dialogs_on_call` for the first call a test says yes to, by method and
    /// parameters: (says yes, kind, message). Fires once.
    pub dialog_when: Option<(SaysYes, String, String)>,
    /// The run's page errors, fed every event this driver emits after a
    /// call, as `Cdp` feeds its own.
    pub page_errors: PageErrorBook,
    /// A fake clock: when set, `idle` adds its wait here, in ms, and
    /// returns at once instead of sleeping - how a test says "the page
    /// shows this 3 s in" without spending 3 s, and reads back how long a
    /// wait loop idled.
    pub idle_clock: Option<Arc<AtomicU64>>,
    /// Answers a call sent with `send_deferred` later, as `Cdp` does: the
    /// call is made (and recorded) when it is sent, and its collection is
    /// recorded as `COLLECTED` followed by the method. Off: `send_deferred`
    /// says it cannot, as every other fake.
    pub defers: bool,
    /// The browser goes away before a deferred answer is collected: every
    /// `collect` is `Closed`.
    pub dies_before_collect: bool,
    /// The deferred answers not collected yet, by id. At most
    /// `DEFERRED_CAP`, the oldest let go first, as `Cdp` keeps them.
    pub deferred: std::collections::HashMap<u64, Result<serde_json::Value, CdpError>>,
    /// The page sends a save the guard stops as a deferred answer is
    /// collected: this sentence is taken next. Fires once.
    pub block_on_collect: Option<String>,
    /// The page sends a save the guard stops as the first call this says
    /// yes to is made: the sentence is taken next. Fires once.
    pub block_when: Option<(SaysYes, String)>,
    /// Events that appear once the first call this says yes to is made:
    /// how a test says "the page sent this between two particular reads".
    /// Fires once.
    pub events_when: Option<(SaysYes, Vec<Event>)>,
    /// Events that arrive while the driver idles, once it has idled this
    /// many ms since a call to the named method: how a test says "the save
    /// was answered 150 ms after the click". Each fires once.
    pub on_idle_after_call: Vec<(String, u64, Event)>,
    /// The ones whose call was made: ms still to idle, and the event.
    pub arriving: Vec<(u64, Event)>,
    /// Marks kept as `Cdp` keeps them on the whole browser (`with_mark_ring`):
    /// (mark, record position), at most `MAX_NET_MARKS`, the oldest let go
    /// first; a mark let go reads from the start of the record.
    pub mark_ring: Option<Mutex<(u64, VecDeque<(u64, u64)>)>>,
    /// How many tabs this browser has ever opened beyond `main`
    /// (`tabs_opened`): grows on `open_tab` and `expect_tab`.
    pub tabs_seen: Arc<std::sync::atomic::AtomicU64>,
    /// The network record is not on (`net_recording` says no), as in a
    /// browser `page_log::watch` never reached.
    pub no_record: bool,
    /// What the sign-in told the capture about the current page, in order:
    /// `login` (the account name or password was typed on it,
    /// `note_capture_login_site`) and `confirm` (the signed-in marker
    /// showed on it, `confirm_capture_site`). This fake keeps no capture;
    /// it keeps only that it was told, and when.
    pub capture_notes: Vec<&'static str>,
    /// The page's captured requests, when a test gives it some
    /// (`with_capture`): what the capture tools read.
    pub capture: Option<v2_lib::browser::net_capture::NetCapture>,
    /// How many times it was asked to start capturing (`start_capture`).
    pub capture_started: usize,
    /// A capture that takes `capture`'s place at the first wait after the
    /// set moment: a save's answer that lands late.
    pub late_capture: Option<(std::sync::Arc<std::sync::Mutex<Option<std::time::Instant>>>, v2_lib::browser::net_capture::NetCapture)>,
    /// The addresses a `remember_url` noted, by name (`noted_addresses`):
    /// emptied with the case's tabs, as `Cdp` empties its own.
    pub noted: std::collections::BTreeMap<String, String>,
    /// The texts a `remember_text` noted, by name (`noted_texts`); emptied with `noted`.
    pub noted_text: std::collections::BTreeMap<String, String>,
    /// Where the home page last arrived (`note_home_path`).
    pub home: Option<String>,
    /// From this moment every element probed reads as covered.
    pub covered_from: Option<std::time::Instant>,
    /// Until this moment every element probed reads as covered.
    pub covered_until: Option<std::time::Instant>,
    /// A driver that keeps no notebook of texts (`noted_texts` answers `None`).
    pub no_text_notebook: bool,
    /// When (epoch ms) a command that delivers input was last made, as `Cdp` notes the moment the browser
    /// answered it (`Driver::last_input_ms`).
    pub last_input: Option<u64>,
    /// How busy the page's requests are (`net_quiet`), asked afresh at every
    /// look with the age a request stops counting at. `None` keeps the trait's default: no record, nothing waited for.
    pub quiet: Option<QuietNow>,
    /// Whether a JavaScript dialog is open now (`dialog_open`). `None`: never.
    pub dialog_up: Option<Arc<dyn Fn() -> bool + Send + Sync>>,
}

/// What a test says the page's requests are doing right now.
pub type QuietNow = Arc<dyn Fn(Duration) -> v2_lib::browser::net_record::NetQuiet + Send + Sync>;

/// A test's yes or no to a call, by method and parameters.
pub type SaysYes = Box<dyn FnMut(&str, &serde_json::Value) -> bool + Send>;

/// How many deferred answers `ScriptedDriver` keeps, as `Cdp` does.
pub const DEFERRED_CAP: usize = 16;

/// How `ScriptedDriver` records collecting a deferred call's answer.
pub const COLLECTED: &str = "collected ";

/// A small model of a browser's tabs for `ScriptedDriver`: `main`, the
/// tabs a script named, and tabs the page opened that nobody named yet.
#[derive(Default)]
pub struct Tabs {
    /// Named tabs other than `main`, in the order they were named.
    pub open: Vec<String>,
    /// The current tab; empty is `main`.
    pub current: String,
    /// The current tab's name once it closed by itself.
    pub gone: Option<String>,
    /// Named tabs that closed by themselves, not yet claimed.
    pub closed_by_page: Vec<String>,
    /// Tabs the page opened that no `expect_tab` claimed yet.
    pub unnamed: usize,
    /// A call to this method makes the page open a tab.
    pub opens_on: Option<String>,
    /// A call to this method makes the page close this tab itself.
    pub closes_on: Option<(String, String)>,
    /// Every call, with the tab it went to.
    pub calls: Vec<(String, String)>,
    /// How often `close_other_tabs` ran.
    pub closed_others: usize,
    /// How often `step_began` ran.
    pub steps_begun: usize,
}

impl Tabs {
    pub fn now(&self) -> String {
        if let Some(g) = &self.gone {
            return g.clone();
        }
        if self.current.is_empty() { MAIN_TAB.to_string() } else { self.current.clone() }
    }
    fn knows(&self, name: &str) -> bool {
        name == MAIN_TAB || self.open.iter().any(|t| t == name)
    }
    /// The methods called in `tab`, in order.
    pub fn called_in(&self, tab: &str) -> Vec<String> {
        self.calls.iter().filter(|(t, _)| t == tab).map(|(_, m)| m.clone()).collect()
    }
}

impl ScriptedDriver {
    pub fn new(
        handler: impl FnMut(&str, &serde_json::Value) -> Result<serde_json::Value, CdpError>
            + Send
            + 'static,
    ) -> Self {
        ScriptedDriver {
            calls: vec![],
            stack_from: None,
            deepest_stack: 0,
            handler: Box::new(handler),
            events: VecDeque::new(),
            on_call_events: vec![],
            on_every_call_events: vec![],
            dialogs: vec![],
            deadlines: vec![],
            closed_when_drained: false,
            hang_on: None,
            page_log: vec![],
            net: None,
            block_after: None,
            save_blocked: None,
            saves_on_call: vec![],
            saves_when: vec![],
            honour_hold: false,
            save_windows: 0,
            save_windows_closed: 0,
            hold: false,
            holds: vec![],
            saves_stopped: vec![],
            download_dirs: vec![],
            downloads: vec![],
            downloads_on_call: vec![],
            tabs: Tabs::default(),
            drawn_label: None,
            book: DialogBook::default(),
            dialogs_on_call: vec![],
            dialog_when: None,
            page_errors: PageErrorBook::default(),
            idle_clock: None,
            on_idle_events: vec![],
            defers: false,
            dies_before_collect: false,
            deferred: std::collections::HashMap::new(),
            block_on_collect: None,
            block_when: None,
            events_when: None,
            on_idle_after_call: vec![],
            arriving: vec![],
            mark_ring: None,
            tabs_seen: Default::default(),
            no_record: false,
            capture_notes: vec![],
            capture: None,
            capture_started: 0,
            late_capture: None,
            noted: std::collections::BTreeMap::new(),
            noted_text: std::collections::BTreeMap::new(),
            home: None,
            covered_from: None,
            covered_until: None,
            no_text_notebook: false,
            last_input: None,
            quiet: None,
            dialog_up: None,
        }
    }

    /// Keep this capture, as the supervised browser keeps one.
    pub fn with_capture(mut self, capture: v2_lib::browser::net_capture::NetCapture) -> Self {
        self.capture = Some(capture);
        self
    }

    /// Keep marks as the whole browser keeps them (`mark_ring`).
    pub fn with_mark_ring(mut self) -> Self {
        self.mark_ring = Some(Mutex::new((0, VecDeque::new())));
        self
    }

    /// Answer some calls before the driver's own answers do: `first` gives
    /// an answer, or `None` to leave the call to them. How a test puts one
    /// more answer on a page a helper built.
    pub fn answering_first(
        mut self,
        mut first: impl FnMut(&str, &serde_json::Value) -> Option<Result<serde_json::Value, CdpError>> + Send + 'static,
    ) -> Self {
        let mut inner = std::mem::replace(&mut self.handler, Box::new(|_, _| Ok(serde_json::Value::Null)));
        self.handler = Box::new(move |method, params| first(method, params).unwrap_or_else(|| inner(method, params)));
        self
    }

    /// Hand one event over as the browser would: to the page errors, and to
    /// the network record or the waiting events.
    fn deliver(&mut self, ev: Event) {
        self.page_errors.observe(&ev);
        if let Some(net) = self.net.as_mut() {
            net.observe(&ev);
            if ev.method.starts_with("Network.") {
                return;
            }
        }
        self.events.push_back(ev);
    }

    /// Keep a network record of the events this driver emits.
    pub fn with_net_record(mut self) -> Self {
        self.net = Some(NetRecord::default());
        self
    }

    pub fn methods(&self) -> Vec<String> {
        self.calls.iter().map(|(m, _)| m.clone()).collect()
    }

    pub fn calls_to(&self, method: &str) -> Vec<serde_json::Value> {
        self.calls.iter().filter(|(m, _)| m == method).map(|(_, p)| p.clone()).collect()
    }

    /// Did the wait loop that just ran hand its deadline back? Asserted on
    /// every exit path: success, page failure and harness failure alike.
    pub fn deadline_was_cleared(&self) -> bool {
        matches!(self.deadlines.last(), Some(None))
    }
}

impl Driver for ScriptedDriver {
    fn note_home_path(&mut self, path: String) {
        self.home = Some(path);
    }
    fn home_path(&self) -> Option<String> {
        self.home.clone()
    }
    fn noted_addresses(&mut self) -> Option<&mut std::collections::BTreeMap<String, String>> {
        Some(&mut self.noted)
    }
    fn noted_texts(&mut self) -> Option<&mut std::collections::BTreeMap<String, String>> {
        if self.no_text_notebook { None } else { Some(&mut self.noted_text) }
    }
    fn capture(&self) -> Option<&v2_lib::browser::net_capture::NetCapture> {
        self.capture.as_ref()
    }
    fn capture_mut(&mut self) -> Option<&mut v2_lib::browser::net_capture::NetCapture> {
        self.capture.as_mut()
    }
    fn start_capture(&mut self) {
        self.capture_started += 1;
    }
    fn confirm_capture_site(&mut self) {
        self.capture_notes.push("confirm");
    }
    fn hold_saves(&mut self, hold: bool) {
        self.holds.push(hold);
        self.hold = hold;
    }
    fn note_capture_login_site(&mut self) {
        self.capture_notes.push("login");
    }
    async fn call(
        &mut self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, CdpError> {
        if let Some(from) = self.stack_from {
            self.deepest_stack = self.deepest_stack.max(from.saturating_sub(stack_mark()));
        }
        self.tabs.calls.push((self.tabs.now(), method.to_string()));
        if let Some(name) = &self.tabs.gone {
            return Err(CdpError::Tab(no_tab(name)));
        }
        if self.tabs.opens_on.as_deref() == Some(method) {
            self.tabs.unnamed += 1;
        }
        if let Some((m, tab)) = self.tabs.closes_on.clone() {
            if m == method {
                self.tabs.closes_on = None;
                self.tabs.open.retain(|t| *t != tab);
                self.tabs.closed_by_page.push(tab.clone());
                if self.tabs.current == tab {
                    self.tabs.gone = Some(tab);
                }
            }
        }
        self.calls.push((method.to_string(), params.clone()));
        if self.hang_on.as_deref() == Some(method) {
            std::future::pending::<()>().await;
        }
        if v2_lib::browser::timing::delivers_input(method) {
            self.last_input = Some(v2_lib::browser::timing::wall_ms());
        }
        if self.block_after.as_ref().is_some_and(|(m, _)| m == method) {
            self.save_blocked = self.block_after.take().map(|(_, s)| s);
        }
        if self.block_when.as_mut().is_some_and(|(says, _)| says(method, &params)) {
            self.save_blocked = self.block_when.take().map(|(_, s)| s);
        }
        if self.is_guarding_saves() && !(self.honour_hold && self.hold) {
            let mut saves = vec![];
            let mut sent = vec![];
            let mut i = 0;
            while i < self.saves_when.len() {
                if (self.saves_when[i].0)(method, &params) {
                    let (_, verb, url) = self.saves_when.remove(i);
                    sent.push((verb, url));
                } else {
                    i += 1;
                }
            }
            saves.extend(sent);
            self.saves_on_call.retain(|(m, verb, url)| {
                if m == method {
                    saves.push((verb.clone(), url.clone()));
                    false
                } else {
                    true
                }
            });
            for (verb, url) in saves {
                self.save_blocked.get_or_insert_with(|| v2_lib::browser::save_guard::blocked(&verb, &url));
                self.saves_stopped.push((verb, v2_lib::browser::save_guard::path_of(&url)));
            }
        }
        let mut armed = vec![];
        self.on_idle_after_call.retain(|(m, ms, ev)| {
            if m == method {
                armed.push((*ms, ev.clone()));
                false
            } else {
                true
            }
        });
        self.arriving.extend(armed);
        let mut fired = vec![];
        self.on_call_events.retain(|(m, ev)| {
            if m == method {
                fired.push(ev.clone());
                false
            } else {
                true
            }
        });
        for (m, ev) in &self.on_every_call_events {
            if m == method {
                fired.push(ev.clone());
            }
        }
        if self.events_when.as_mut().is_some_and(|(says, _)| says(method, &params)) {
            fired.extend(self.events_when.take().map(|(_, events)| events).unwrap_or_default());
        }
        for ev in fired {
            self.page_errors.observe(&ev);
            if let Some(net) = self.net.as_mut() {
                net.observe(&ev);
                if ev.method.starts_with("Network.") {
                    continue;
                }
            }
            self.events.push_back(ev);
        }
        let mut heard = vec![];
        self.downloads_on_call.retain(|(m, e)| {
            if m == method {
                heard.push(e.clone());
                false
            } else {
                true
            }
        });
        for mut e in heard {
            e.started_at = Instant::now();
            self.downloads.push(e);
        }
        let mut reply = (self.handler)(method, &params);
        let now = std::time::Instant::now();
        let covered = self.covered_from.is_some_and(|t| now >= t) || self.covered_until.is_some_and(|t| now < t);
        if covered && params["functionDeclaration"].as_str() == Some(v2_lib::browser::input::PROBE_JS) {
            if let Ok(r) = &mut reply {
                r["result"]["value"]["hit"] = serde_json::json!(false);
                r["result"]["value"]["covered_by"] = serde_json::json!("div.veil");
            }
        }
        let mut opened = vec![];
        self.dialogs_on_call.retain(|(m, kind, message)| {
            if m == method {
                opened.push((kind.clone(), message.clone()));
                false
            } else {
                true
            }
        });
        if self.dialog_when.as_mut().is_some_and(|(says, _, _)| says(method, &params)) {
            if let Some((_, kind, message)) = self.dialog_when.take() {
                opened.push((kind, message));
            }
        }
        for (kind, message) in opened {
            let answer = self.book.opened(&kind, &message);
            self.tabs.calls.push((self.tabs.now(), "Page.handleJavaScriptDialog".to_string()));
            self.calls.push(("Page.handleJavaScriptDialog".to_string(), answer));
            if self.book.seen().last().is_some_and(|s| s.claimed_by.is_none()) {
                self.dialogs.push(format!("{kind}: {message}"));
            }
        }
        reply
    }

    async fn wait_event(&mut self, method: &str, _limit: Duration) -> Result<Event, CdpError> {
        match self.events.iter().position(|e| e.method == method) {
            Some(i) => Ok(self.events.remove(i).expect("position was just found")),
            None if self.closed_when_drained => Err(CdpError::Closed),
            None => Err(CdpError::Timeout { what: method.to_string(), ms: 0 }),
        }
    }

    fn forget_events(&mut self) {
        self.events.clear();
    }

    async fn idle(&mut self, wait: Duration) {
        let due_now = self
            .late_capture
            .as_ref()
            .is_some_and(|(at, _)| at.lock().unwrap().is_some_and(|t| std::time::Instant::now() >= t));
        if due_now {
            self.capture = self.late_capture.take().map(|(_, c)| c);
        }
        for ev in std::mem::take(&mut self.on_idle_events) {
            if let Some(net) = self.net.as_mut() {
                net.observe(&ev);
            }
        }
        let waited = wait.as_millis() as u64;
        let mut due = vec![];
        for (left, ev) in std::mem::take(&mut self.arriving) {
            if left <= waited {
                due.push(ev);
            } else {
                self.arriving.push((left - waited, ev));
            }
        }
        for ev in due {
            self.deliver(ev);
        }
        match &self.idle_clock {
            Some(clock) => {
                clock.fetch_add(wait.as_millis() as u64, Ordering::SeqCst);
                tokio::task::yield_now().await;
            }
            None => tokio::time::sleep(wait).await,
        }
    }

    fn take_dialogs(&mut self) -> Vec<String> {
        std::mem::take(&mut self.dialogs)
    }

    fn dialog_book(&mut self) -> Option<&mut DialogBook> {
        Some(&mut self.book)
    }

    fn page_error_book(&mut self) -> Option<&mut PageErrorBook> {
        Some(&mut self.page_errors)
    }

    fn page_log(&self) -> Vec<String> {
        self.page_log.clone()
    }

    fn net_quiet(&self) -> Option<v2_lib::browser::net_record::NetQuiet> {
        self.net_quiet_for(v2_lib::browser::net_record::LONG_LIVED)
    }

    fn net_quiet_for(&self, long_lived: Duration) -> Option<v2_lib::browser::net_record::NetQuiet> {
        self.quiet.as_ref().map(|now| now(long_lived))
    }

    fn dialog_open(&self) -> bool {
        self.dialog_up.as_ref().is_some_and(|up| up())
    }

    fn last_input_ms(&self) -> Option<u64> {
        self.last_input
    }

    fn net_mark(&self) -> u64 {
        let at = self.net.as_ref().map_or(0, NetRecord::mark);
        let Some(ring) = &self.mark_ring else { return at };
        let mut ring = ring.lock().unwrap();
        ring.0 += 1;
        let id = ring.0;
        if ring.1.len() >= v2_lib::browser::cdp::MAX_NET_MARKS {
            ring.1.pop_front();
        }
        ring.1.push_back((id, at));
        id
    }

    fn net_since(&self, mark: u64) -> Vec<NetEntry> {
        let from = match &self.mark_ring {
            Some(ring) => ring.lock().unwrap().1.iter().find(|(id, _)| *id == mark).map_or(0, |(_, at)| *at),
            None => mark,
        };
        self.net.as_ref().map_or_else(Vec::new, |n| n.since(from))
    }

    fn net_since_held(&self, mark: u64) -> Option<Vec<NetEntry>> {
        if let Some(ring) = &self.mark_ring {
            if !ring.lock().unwrap().1.iter().any(|(id, _)| *id == mark) {
                return None;
            }
        }
        Some(self.net_since(mark))
    }

    fn net_unmark(&self, mark: u64) {
        if let Some(ring) = &self.mark_ring {
            ring.lock().unwrap().1.retain(|(id, _)| *id != mark);
        }
    }

    fn net_recording(&self) -> bool {
        !self.no_record
    }

    fn tabs_opened(&self) -> u64 {
        self.tabs_seen.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn set_deadline(&mut self, deadline: Option<Instant>) {
        self.deadlines.push(deadline);
    }

    fn take_save_blocked(&mut self) -> Option<String> {
        self.save_blocked.take()
    }

    fn has_save_blocked(&self) -> bool {
        self.save_blocked.is_some()
    }

    fn take_saves_stopped(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.saves_stopped)
    }

    async fn enable_downloads(&mut self, dir: &std::path::Path) -> Result<(), CdpError> {
        self.download_dirs.push(dir.to_path_buf());
        Ok(())
    }

    fn downloads(&self) -> Vec<DownloadEntry> {
        self.downloads.clone()
    }

    /// Guarding since the last `Fetch.enable` that no `Fetch.disable`
    /// followed.
    fn guard_words(&self) -> Option<Vec<String>> {
        if self.is_guarding_saves() { Some(Vec::new()) } else { None }
    }
    fn open_save_click_window(&mut self) {
        self.save_windows += 1;
    }
    fn close_save_click_window(&mut self) {
        self.save_windows_closed += 1;
    }

    fn is_guarding_saves(&self) -> bool {
        self.calls.iter().rev().find(|(m, _)| m == "Fetch.enable" || m == "Fetch.disable").is_some_and(|(m, _)| m == "Fetch.enable")
    }

    fn step_began(&mut self) {
        self.tabs.steps_begun += 1;
    }
    fn note_drawn_label(&mut self, label: &str) {
        self.drawn_label = Some(label.to_string());
    }
    fn take_drawn_label(&mut self) -> Option<String> {
        self.drawn_label.take()
    }
    fn tab_name(&self) -> String {
        self.tabs.now()
    }
    fn missing_tab(&self) -> Option<String> {
        self.tabs.gone.clone()
    }
    async fn expect_tab(&mut self, name: &str, _url_contains: Option<&str>, within: Duration) -> Result<String, CdpError> {
        if self.tabs.knows(name) {
            return Err(CdpError::Tab(tab_taken(name)));
        }
        if self.tabs.unnamed == 0 {
            return Err(CdpError::Tab(no_new_tab(within)));
        }
        self.tabs.unnamed -= 1;
        self.tabs_seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.tabs.open.push(name.to_string());
        Ok("https://hr.example/report".to_string())
    }
    async fn open_tab(&mut self, name: &str) -> Result<(), CdpError> {
        if self.tabs.knows(name) {
            return Err(CdpError::Tab(tab_taken(name)));
        }
        self.tabs_seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.tabs.open.push(name.to_string());
        self.tabs.current = name.to_string();
        self.tabs.gone = None;
        Ok(())
    }
    async fn switch_tab(&mut self, name: &str) -> Result<(), CdpError> {
        if !self.tabs.knows(name) {
            return Err(CdpError::Tab(no_tab(name)));
        }
        self.tabs.current = if name == MAIN_TAB { String::new() } else { name.to_string() };
        self.tabs.gone = None;
        Ok(())
    }
    async fn close_tab(&mut self, name: &str) -> Result<bool, CdpError> {
        if name == MAIN_TAB {
            return Err(CdpError::Tab(MAIN_CANNOT_CLOSE.to_string()));
        }
        if !self.tabs.knows(name) {
            return Err(CdpError::Tab(no_tab(name)));
        }
        self.tabs.open.retain(|t| t != name);
        let was = self.tabs.current == name;
        if was {
            self.tabs.current.clear();
        }
        Ok(was)
    }
    async fn expect_tab_closed(&mut self, name: &str, within: Duration) -> Result<(), CdpError> {
        if name == MAIN_TAB {
            return Err(CdpError::Tab(MAIN_CANNOT_CLOSE.to_string()));
        }
        if let Some(i) = self.tabs.closed_by_page.iter().position(|t| t == name) {
            self.tabs.closed_by_page.remove(i);
            if self.tabs.gone.as_deref() == Some(name) {
                self.tabs.gone = None;
                self.tabs.current.clear();
            }
            return Ok(());
        }
        if self.tabs.knows(name) {
            return Err(CdpError::Tab(tab_did_not_close(name, within)));
        }
        Err(CdpError::Tab(no_tab(name)))
    }
    async fn send_deferred(&mut self, method: &str, params: serde_json::Value) -> Option<Result<u64, CdpError>> {
        if !self.defers {
            return None;
        }
        let answer = self.call(method, params).await;
        let id = self.calls.len() as u64;
        if self.deferred.len() >= DEFERRED_CAP {
            if let Some(oldest) = self.deferred.keys().min().copied() {
                self.deferred.remove(&oldest);
            }
        }
        self.deferred.insert(id, answer);
        Some(Ok(id))
    }
    async fn collect(&mut self, id: u64, method: &str, _limit: Duration) -> Result<serde_json::Value, CdpError> {
        self.calls.push((format!("{COLLECTED}{method}"), serde_json::json!({})));
        if let Some(sentence) = self.block_on_collect.take() {
            self.save_blocked = Some(sentence);
        }
        let answer = self.deferred.remove(&id).unwrap_or(Err(CdpError::Closed));
        if self.dies_before_collect {
            return Err(CdpError::Closed);
        }
        answer
    }
    async fn close_other_tabs(&mut self) {
        self.tabs.closed_others += 1;
        self.noted.clear();
        self.noted_text.clear();
        self.tabs.open.clear();
        self.tabs.closed_by_page.clear();
        self.tabs.unnamed = 0;
        self.tabs.current.clear();
        self.tabs.gone = None;
    }
}

/// The actionability probe's answer for an element that is fully ready:
/// visible, onscreen, enabled, editable, unobstructed, and holding still
/// across the at least 2 frames and 50 ms the probe watches it for.
pub fn ready_probe() -> Value {
    json!({
        "visible": true, "onscreen": true, "enabled": true, "editable": true,
        "hit": true, "x": 10.0, "y": 20.0, "covered_by": "", "rect": [0.0, 0.0, 80.0, 24.0],
        "stable": true
    })
}

/// A page described by what it would answer. Every locator finds `found`
/// elements (none until the `appears_on_look`-th look), and each function
/// the runner calls gets the matching field back.
pub struct FakePage {
    pub found: usize,
    /// 1 = there from the first look.
    pub appears_on_look: usize,
    /// Answers to the actionability probe, in turn; the last repeats.
    pub probes: Vec<Value>,
    pub visible: bool,
    pub fill_kind: &'static str,
    /// Does the field still hold the focus when the text is about to be
    /// sent? False is a page that moved it in between.
    pub has_focus: bool,
    pub body_has_text: bool,
    pub href: &'static str,
    /// What the page makes of a relative `navigate` url.
    pub resolved_url: &'static str,
    pub navigate_reply: Value,
    /// Answers to "what does it say", in turn; the last repeats.
    pub texts: Vec<&'static str>,
    /// What `WRITTEN_TEXT_JS` answers (the text as written in the page,
    /// which CSS may draw in other capitals); `None` answers the text
    /// `READ_TEXT_JS` last answered.
    pub written: Option<&'static str>,
    pub attribute: Option<&'static str>,
    /// Is the element a password input (`IS_PASSWORD_JS`)?
    pub password: bool,
    /// What `DISABLED_JS` answers: why the element is disabled, or `""`.
    pub disabled_why: &'static str,
    /// What `CHECKED_JS` answers: "true", "false", "mixed", or None.
    pub checked: Option<&'static str>,
    /// What `READ_STYLE_JS` answers, in turn (`{ value, moving }`); the
    /// last repeats.
    pub styles: Vec<Value>,
    /// How many `Runtime.getProperties` / `PROBE_JS` / `READ_TEXT_JS` calls
    /// `answer` has already replied to. `Cell`, not a plain field, so
    /// `answer` can take `&self` - letting a test hold onto a `FakePage`
    /// and feed it calls one at a time instead of only through `driver`,
    /// which consumes it. `pub` like every other field here: a struct
    /// update (`FakePage { found: 0, ..FakePage::default() }`) needs to
    /// see every field it does not name, from every test file that uses
    /// one.
    pub looks: Cell<usize>,
    pub probed: Cell<usize>,
    pub read: Cell<usize>,
    /// How many `READ_STYLE_JS` calls have been answered.
    pub styled: Cell<usize>,
    /// Was the last locator function `LEGACY_JS`? Its next element list
    /// then holds the first match only, as the real one returns.
    pub legacy_next: Cell<bool>,
}

impl Default for FakePage {
    fn default() -> Self {
        FakePage {
            found: 1,
            appears_on_look: 1,
            probes: vec![ready_probe()],
            visible: true,
            fill_kind: "text",
            has_focus: true,
            body_has_text: true,
            href: "https://app.example/home",
            resolved_url: "https://app.example/dashboard",
            navigate_reply: json!({ "frameId": "F", "loaderId": "L" }),
            texts: vec!["Saved"],
            written: None,
            attribute: None,
            password: false,
            disabled_why: "",
            checked: None,
            styles: vec![json!({ "value": "rgb(0, 0, 0)", "moving": false })],
            looks: Cell::new(0),
            probed: Cell::new(0),
            read: Cell::new(0),
            styled: Cell::new(0),
            legacy_next: Cell::new(false),
        }
    }
}

impl FakePage {
    /// One call, answered the way the page described by `self` would
    /// answer it. `driver` is this, wrapped in a `ScriptedDriver` that owns
    /// the page outright; a test that needs to mix real answers with a
    /// scripted failure (a browser that goes silent partway through a
    /// look, say) calls this directly instead, keeping its own `FakePage`
    /// around to delegate to one call at a time.
    pub fn answer(&self, method: &str, params: &Value) -> Result<Value, CdpError> {
        let f = params["functionDeclaration"].as_str().unwrap_or("");
        Ok(match method {
            "Runtime.evaluate" if params["expression"] == "document" => {
                json!({ "result": { "objectId": "doc" } })
            }
            "Runtime.evaluate" => json!({ "result": { "value": self.href } }),
            "Runtime.callFunctionOn" if f == PROBE_JS => {
                let i = self.probed.get().min(self.probes.len() - 1);
                self.probed.set(self.probed.get() + 1);
                json!({ "result": { "value": self.probes[i] } })
            }
            "Runtime.callFunctionOn" if f == VISIBLE_JS || f == v2_lib::browser::input::SHOWN_JS => json!({ "result": { "value": self.visible } }),
            // A legacy string resolves to its first match only.
            "Runtime.callFunctionOn" if f == v2_lib::browser::locator::LEGACY_JS => {
                self.legacy_next.set(true);
                json!({ "result": { "objectId": "arr" } })
            }
            // A legacy string's count of every match (`LEGACY_COUNT_JS`).
            "Runtime.callFunctionOn" if f == v2_lib::browser::locator::LEGACY_COUNT_JS => {
                json!({ "result": { "value": self.found } })
            }
            "Runtime.callFunctionOn" if f == HIGHLIGHT_JS => json!({ "result": { "value": true } }),
            "Runtime.callFunctionOn" if f == FOCUS_JS => json!({ "result": { "value": self.fill_kind } }),
            "Runtime.callFunctionOn" if f == HAS_FOCUS_JS => {
                json!({ "result": { "value": self.has_focus } })
            }
            "Runtime.callFunctionOn" if f == RESOLVE_URL_JS => {
                json!({ "result": { "value": self.resolved_url } })
            }
            "Runtime.callFunctionOn" if f == CHECK_TEXT_JS => {
                json!({ "result": { "value": self.body_has_text } })
            }
            "Runtime.callFunctionOn" if f == READ_TEXT_JS => {
                let i = self.read.get().min(self.texts.len() - 1);
                self.read.set(self.read.get() + 1);
                json!({ "result": { "value": self.texts[i] } })
            }
            "Runtime.callFunctionOn" if f == WRITTEN_TEXT_JS => {
                let last = self.read.get().saturating_sub(1).min(self.texts.len() - 1);
                json!({ "result": { "value": self.written.unwrap_or(self.texts[last]) } })
            }
            "Runtime.callFunctionOn" if f == READ_ATTR_JS => json!({ "result": { "value": self.attribute } }),
            "Runtime.callFunctionOn" if f == IS_PASSWORD_JS => json!({ "result": { "value": self.password } }),
            "Runtime.callFunctionOn" if f == DISABLED_JS => json!({ "result": { "value": self.disabled_why } }),
            "Runtime.callFunctionOn" if f == CHECKED_JS => json!({ "result": { "value": self.checked } }),
            "Runtime.callFunctionOn" if f == READ_STYLE_JS => {
                let i = self.styled.get().min(self.styles.len() - 1);
                self.styled.set(self.styled.get() + 1);
                json!({ "result": { "value": self.styles[i] } })
            }
            // Any locator function: an array of elements.
            "Runtime.callFunctionOn" => json!({ "result": { "objectId": "arr" } }),
            "Runtime.getProperties" => {
                self.looks.set(self.looks.get() + 1);
                let n = if self.looks.get() >= self.appears_on_look { self.found } else { 0 };
                let n = if self.legacy_next.replace(false) { n.min(1) } else { n };
                json!({ "result": (0..n)
                    .map(|i| json!({ "name": i.to_string(), "value": { "objectId": format!("el-{i}") } }))
                    .collect::<Vec<_>>() })
            }
            "Page.navigate" => self.navigate_reply.clone(),
            _ => json!({}),
        })
    }

    pub fn driver(self) -> ScriptedDriver {
        ScriptedDriver::new(move |method, params| self.answer(method, params))
    }
}

/// Every record from `dir`'s `{kind}-*.jsonl` files (as `activity_log::init`
/// was pointed at it), parsed and in file-then-line order. A bad line is
/// skipped rather than panicking the test that called this - the point is
/// to read back what `activity_log::record` wrote, not to validate it.
pub fn activity_records(dir: &std::path::Path, kind: &str) -> Vec<Value> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            name.starts_with(&format!("{kind}-")) && name.ends_with(".jsonl")
        })
        .collect();
    files.sort();
    files
        .iter()
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .flat_map(|text| {
            text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect::<Vec<_>>()
        })
        .collect()
}

/// The password `stateful_app`'s account signs in with. Used by both
/// `autorun_signin.rs` and `autorun_runner.rs` - one stateful fake, never
/// copied.
pub const PASSWORD: &str = "s3cret-Value";

pub fn quick() -> Timing {
    Timing { action_ms: 400, expect_ms: 150, nav_ms: 300, poll_ms: 10, highlight_ms: 0, lease_wait_ms: 300 }
}

pub fn account() -> Account {
    Account { key: "admin".into(), label: "Administrator".into(), username: "kim".into(), password: PASSWORD.into(), password_source: None }
}

/// The recipe `stateful_app` answers to: fill username, fill password,
/// click go, and an optional "another session" prompt that never appears
/// against this fake.
pub fn recipe() -> SignInRecipe {
    serde_json::from_value(json!({
        "start_url": "https://hr.example.internal/",
        "steps": [
            { "kind": "fill", "selector": { "css": "#user" }, "value": "{{username}}" },
            { "kind": "fill", "selector": { "css": "#pass" }, "value": "{{password}}" },
            { "kind": "click", "selector": { "css": "#go" } },
            { "kind": "when_visible", "selector": { "css": "#other-session" }, "within_ms": 60,
              "then": [ { "kind": "click", "selector": { "css": "#other-session" } } ] }
        ],
        "signed_in": { "css": "#marker" }
    }))
    .unwrap()
}

/// A page with a login form. `#marker` exists only once `signed_in` is
/// set, which happens when the password has been typed and `#go` clicked,
/// or from the start when `cookie_is_good` and cookies were restored.
pub struct StatefulApp {
    pub signed_in: Arc<AtomicBool>,
    pub typed_password: Arc<AtomicBool>,
    pub restored: Arc<AtomicBool>,
    pub clicks: Arc<AtomicUsize>,
}

pub fn stateful_app(cookie_is_good: bool, broken_selector: Option<&'static str>) -> (ScriptedDriver, StatefulApp) {
    stateful_app_with(cookie_is_good, broken_selector, false)
}

/// `stateful_app(false, None)`, except that `#marker`, once signed in, is
/// found only by a lookup that includes hidden elements (a check kept
/// inside a closed menu).
pub fn stateful_app_marker_hidden() -> (ScriptedDriver, StatefulApp) {
    stateful_app_with(false, None, true)
}

fn stateful_app_with(cookie_is_good: bool, broken_selector: Option<&'static str>, marker_hidden: bool) -> (ScriptedDriver, StatefulApp) {
    let state = StatefulApp {
        signed_in: Arc::new(AtomicBool::new(false)),
        typed_password: Arc::new(AtomicBool::new(false)),
        restored: Arc::new(AtomicBool::new(false)),
        clicks: Arc::new(AtomicUsize::new(0)),
    };
    let (signed_in, typed, restored, clicks) =
        (state.signed_in.clone(), state.typed_password.clone(), state.restored.clone(), state.clicks.clone());
    let mut last_selector = String::new();
    let mut last_visible_only = true;
    let ready = json!({ "visible": true, "onscreen": true, "enabled": true, "editable": true, "hit": true,
        "x": 5.0, "y": 5.0, "covered_by": "", "rect": [0.0, 0.0, 10.0, 10.0], "stable": true });
    let mut d = ScriptedDriver::new(move |method, params| {
        let f = params["functionDeclaration"].as_str().unwrap_or("");
        Ok(match method {
            "Network.setCookies" => {
                restored.store(true, Ordering::SeqCst);
                json!({})
            }
            "Network.clearBrowserCookies" => {
                signed_in.store(false, Ordering::SeqCst);
                restored.store(false, Ordering::SeqCst);
                json!({})
            }
            "Page.navigate" => {
                if cookie_is_good && restored.load(Ordering::SeqCst) {
                    signed_in.store(true, Ordering::SeqCst);
                }
                json!({ "frameId": "F", "loaderId": "L" })
            }
            "Network.getAllCookies" => json!({ "cookies": [
                { "name": "sid", "value": "abc", "domain": "hr.example.internal", "path": "/", "httpOnly": true, "session": true }
            ] }),
            "Runtime.evaluate" if params["expression"] == "document" => json!({ "result": { "objectId": "doc" } }),
            "Runtime.evaluate" => json!({ "result": { "value": { "origin": "https://hr.example.internal", "entries": [] } } }),
            "Runtime.callFunctionOn" if f == PROBE_JS => json!({ "result": { "value": ready } }),
            "Runtime.callFunctionOn" if f == VISIBLE_JS || f == v2_lib::browser::input::SHOWN_JS || f == HAS_FOCUS_JS => json!({ "result": { "value": true } }),
            "Runtime.callFunctionOn" if params["arguments"][0]["value"].is_string() && params["objectId"] == "doc" => {
                last_selector = params["arguments"][0]["value"].as_str().unwrap().to_string();
                last_visible_only = params["arguments"][1]["value"].as_bool().unwrap_or(true);
                json!({ "result": { "objectId": "arr" } })
            }
            "Runtime.callFunctionOn" => json!({ "result": { "value": "text" } }),
            "Runtime.getProperties" => {
                let there = match last_selector.as_str() {
                    "#marker" => signed_in.load(Ordering::SeqCst) && !(marker_hidden && last_visible_only),
                    "#other-session" => false,
                    s if Some(s) == broken_selector => false,
                    _ => true,
                };
                json!({ "result": if there { vec![json!({ "name": "0", "value": { "objectId": "el" } })] } else { vec![] } })
            }
            "Input.insertText" => {
                if params["text"] == PASSWORD {
                    typed.store(true, Ordering::SeqCst);
                }
                json!({})
            }
            "Input.dispatchMouseEvent" => {
                if params["type"] == "mouseReleased" {
                    clicks.fetch_add(1, Ordering::SeqCst);
                    if typed.load(Ordering::SeqCst) {
                        signed_in.store(true, Ordering::SeqCst);
                    }
                }
                json!({})
            }
            _ => json!({}),
        })
    });
    d.on_every_call_events.push((
        "Page.navigate".into(),
        Event { method: "Page.lifecycleEvent".into(), params: json!({ "frameId": "F", "loaderId": "L", "name": "load" }) },
    ));
    (d, state)
}

/// The sign-in recipe `menu_app` answers to: one css click, then a marker
/// that is always there. Its home page is the HR application's.
pub fn menu_recipe() -> SignInRecipe {
    serde_json::from_value(json!({
        "start_url": "https://hr.example.internal/hr/home/index",
        "steps": [ { "kind": "click", "selector": { "css": "#go" } } ],
        "signed_in": { "css": "#marker" }
    }))
    .unwrap()
}

/// What `menu_app` saw, in order: `navigate <path>`, `click <name or
/// css>`, `check <value>`; and where its page is now.
pub struct MenuApp {
    pub log: Arc<Mutex<Vec<String>>>,
    pub path: Arc<Mutex<String>>,
}

/// An application with a click-only menu. Each entry is (role, accessible
/// name, the path a click on it lands on). Every css locator is found, so
/// `menu_recipe` always signs in; its `#go` click lands on `landing`. A
/// menu click's new path shows only after `lag` more reads of the address,
/// the way an application that routes asynchronously behaves. `check_text`
/// passes for the value "yes" only.
pub fn menu_app(
    entries: &[(&'static str, &'static str, &'static str)],
    landing: &'static str,
    lag: usize,
) -> (ScriptedDriver, MenuApp) {
    stalling_menu_app(entries, landing, lag, 0)
}

/// `menu_app` whose first `stalls` menu clicks land nowhere - a page still
/// busy loading behind its menu, the way a first trip to a module can
/// stall. The clicks are still logged.
pub fn stalling_menu_app(
    entries: &[(&'static str, &'static str, &'static str)],
    landing: &'static str,
    lag: usize,
    stalls: usize,
) -> (ScriptedDriver, MenuApp) {
    menu_app_shaped(entries, landing, lag, stalls, false)
}

/// `stalling_menu_app` for a menu that opens as it goes: each entry after the
/// first is hidden until the entry before it has been clicked since the
/// page last loaded, as a real submenu is. A path through it must click
/// every entry; a walk that leaves one out cannot see the next.
pub fn nested_menu_app(
    entries: &[(&'static str, &'static str, &'static str)],
    landing: &'static str,
    lag: usize,
    stalls: usize,
) -> (ScriptedDriver, MenuApp) {
    menu_app_shaped(entries, landing, lag, stalls, true)
}

fn menu_app_shaped(
    entries: &[(&'static str, &'static str, &'static str)],
    landing: &'static str,
    lag: usize,
    stalls: usize,
    nested: bool,
) -> (ScriptedDriver, MenuApp) {
    let mut stalls = stalls;
    let mut clicked = vec![false; entries.len()];
    let app = MenuApp { log: Arc::new(Mutex::new(vec![])), path: Arc::new(Mutex::new("/".to_string())) };
    let (log, path) = (app.log.clone(), app.path.clone());
    let entries: Vec<(String, String, String)> =
        entries.iter().map(|(r, n, p)| (r.to_string(), n.to_string(), p.to_string())).collect();
    let mut last_css = String::new();
    let mut last_probed = String::new();
    let mut pending: Option<(String, usize)> = None;
    // Whether the element `object` shows: all do, unless the menu is nested.
    let shown = move |object: &str, clicked: &[bool]| match object.strip_prefix("ax-").and_then(|s| s.parse::<usize>().ok()) {
        Some(id) if nested && id > 100 => clicked.get(id - 101).copied().unwrap_or(true),
        _ => true,
    };
    let mut d = ScriptedDriver::new(move |method, params| {
        let f = params["functionDeclaration"].as_str().unwrap_or("");
        Ok(match method {
            "Page.navigate" => {
                let p = v2_lib::autorun::nav::path_of(params["url"].as_str().unwrap_or(""));
                log.lock().unwrap().push(format!("navigate {p}"));
                *path.lock().unwrap() = p;
                pending = None;
                clicked.iter_mut().for_each(|c| *c = false);
                json!({ "frameId": "F", "loaderId": "L" })
            }
            "Runtime.evaluate" if params["expression"] == "document" => json!({ "result": { "objectId": "doc" } }),
            "Runtime.evaluate" if params["expression"] == "location.href" => {
                if let Some((dest, left)) = pending.take() {
                    if left == 0 {
                        *path.lock().unwrap() = dest;
                    } else {
                        pending = Some((dest, left - 1));
                    }
                }
                json!({ "result": { "value": format!("https://hr.example.internal{}", path.lock().unwrap()) } })
            }
            "Runtime.evaluate" if params["expression"] == v2_lib::autorun::replay_to::OPEN_DIALOGS_JS => {
                json!({ "result": { "value": 0 } })
            }
            "Runtime.evaluate" => json!({ "result": { "value": null } }),
            "Accessibility.queryAXTree" => {
                let role = params["role"].as_str().unwrap_or("");
                let nodes: Vec<Value> = entries
                    .iter()
                    .enumerate()
                    .filter(|(_, (r, _, _))| r == role)
                    .map(|(i, (r, n, _))| {
                        json!({ "nodeId": format!("n{i}"), "role": { "value": r }, "name": { "value": n }, "backendDOMNodeId": 100 + i })
                    })
                    .collect();
                json!({ "nodes": nodes })
            }
            "DOM.resolveNode" => json!({ "object": { "objectId": format!("ax-{}", params["backendNodeId"]) } }),
            "Runtime.callFunctionOn" if f == PROBE_JS => {
                last_probed = params["objectId"].as_str().unwrap_or("").to_string();
                let mut p = ready_probe();
                p["visible"] = json!(shown(&last_probed, &clicked));
                json!({ "result": { "value": p } })
            }
            "Runtime.callFunctionOn" if f == VISIBLE_JS || f == v2_lib::browser::input::SHOWN_JS => {
                json!({ "result": { "value": shown(params["objectId"].as_str().unwrap_or(""), &clicked) } })
            }
            "Runtime.callFunctionOn" if f == HIGHLIGHT_JS || f == HAS_FOCUS_JS => {
                json!({ "result": { "value": true } })
            }
            "Runtime.callFunctionOn" if f == CHECK_TEXT_JS => {
                let want = params["arguments"][0]["value"].as_str().unwrap_or("").to_string();
                log.lock().unwrap().push(format!("check {want}"));
                json!({ "result": { "value": want == "yes" } })
            }
            "Runtime.callFunctionOn" => {
                if let Some(sel) = params["arguments"][0]["value"].as_str() {
                    last_css = sel.to_string();
                }
                json!({ "result": { "objectId": "arr" } })
            }
            "Runtime.getProperties" => {
                json!({ "result": [ { "name": "0", "value": { "objectId": format!("css:{last_css}") } } ] })
            }
            "Input.dispatchMouseEvent" if params["type"] == "mouseReleased" => {
                if let Some(css) = last_probed.strip_prefix("css:") {
                    log.lock().unwrap().push(format!("click {css}"));
                    if css == "#go" {
                        *path.lock().unwrap() = landing.to_string();
                    }
                } else if let Some(id) = last_probed.strip_prefix("ax-").and_then(|s| s.parse::<usize>().ok()) {
                    if let Some((_, name, dest)) = id.checked_sub(100).and_then(|i| entries.get(i)) {
                        log.lock().unwrap().push(format!("click {name}"));
                        clicked[id - 100] = true;
                        if stalls > 0 {
                            stalls -= 1;
                        } else if lag == 0 {
                            *path.lock().unwrap() = dest.clone();
                        } else {
                            pending = Some((dest.clone(), lag));
                        }
                    }
                }
                json!({})
            }
            "Page.captureScreenshot" => json!({ "data": "/9j/4AAQ" }),
            _ => json!({}),
        })
    });
    d.on_every_call_events.push((
        "Page.navigate".into(),
        Event { method: "Page.lifecycleEvent".into(), params: json!({ "frameId": "F", "loaderId": "L", "name": "load" }) },
    ));
    (d, app)
}

/// A database that answers a flow check from a script and remembers the SQL
/// of every call. An answer is chosen by a marker substring of the SQL
/// (a fixture puts `/*stage-id*/` in each check); the first marker the SQL
/// contains wins. SQL no marker matches comes back as an error, so a test
/// that forgot to script a stage sees "could not run" rather than a
/// silent "not done".
///
/// A clone shares the record of calls, so a test can hand one copy to a
/// handler that takes its database by value and still read what was asked.
#[derive(Clone)]
pub struct FakeStageDb {
    answers: Vec<(String, Result<bool, String>)>,
    calls: Arc<Mutex<Vec<String>>>,
}

impl FakeStageDb {
    pub fn new() -> Self {
        FakeStageDb { answers: Vec::new(), calls: Arc::new(Mutex::new(Vec::new())) }
    }

    pub fn answer(mut self, marker: &str, result: Result<bool, String>) -> Self {
        self.answers.push((marker.to_string(), result));
        self
    }

    /// The SQL of every check asked, in order.
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

/// It holds no rows to read: a database check against it is refused.
impl v2_lib::autorun::db_check::DbRows for FakeStageDb {
    fn select<'a>(
        &'a self,
        _sql: &'a str,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, String>> + Send + 'a>> {
        Box::pin(async { Err("FakeStageDb: no rows to read".to_string()) })
    }
}

impl v2_lib::api_templates::gate::StageDb for FakeStageDb {
    fn label(&self) -> String {
        "fake-server/fake-db".to_string()
    }

    async fn read(&self, sql: &str) -> Result<bool, String> {
        self.calls.lock().unwrap().push(sql.to_string());
        match self.answers.iter().find(|(m, _)| sql.contains(m.as_str())) {
            Some((_, r)) => r.clone(),
            None => Err("FakeStageDb: no answer scripted for this SQL".to_string()),
        }
    }
}

/// The design doc "API template flows" §3 example flow, with `/*stage-id*/`
/// on the end of every check so `FakeStageDb` can tell the checks apart.
/// Competencies is optional.
pub fn cycle_flow_json() -> Value {
    let check = |sql: &str, id: &str| format!("{sql} /*{id}*/");
    json!({
        "id": "pms-performance-cycle",
        "title": "Performance cycle wizard",
        "module": "PMS / Performance Cycle",
        "subject": { "name": "cycleId", "type": "number" },
        "sources": ["Pages/PerformanceCycle/Index.cshtml.cs:40"],
        "stages": [
            { "id": "setup", "title": "Cycle setup", "creates": true,
              "check": check("SELECT 1 FROM PeoplesHR.perf_cycle WHERE cycle_id = {{cycleId}}", "setup") },
            { "id": "rules", "title": "Evaluation rules", "requires": ["setup"],
              "check": check("SELECT 1 FROM PeoplesHR.perf_cycle_step_progress WHERE cycle_id = {{cycleId}} AND step_key = 'EvalRules' AND is_complete = 1", "rules") },
            { "id": "competencies", "title": "Competencies", "requires": ["rules"], "optional": true,
              "check": check("SELECT 1 FROM PeoplesHR.perf_cycle_competency WHERE cycle_id = {{cycleId}}", "competencies") },
            { "id": "participants", "title": "Participants", "requires": ["rules"],
              "check": check("SELECT 1 FROM PeoplesHR.perf_cycle_participant WHERE cycle_id = {{cycleId}}", "participants") },
            { "id": "publish", "title": "Publish", "requires": ["participants"],
              "check": check("SELECT 1 FROM PeoplesHR.perf_cycle WHERE cycle_id = {{cycleId}} AND status = 'Published'", "publish") }
        ]
    })
}

/// A draft template performing `stage` of `cycle_flow_json`'s flow on an
/// existing record: one step, and the `cycleId` number param every such
/// template declares.
pub fn template_on_stage(id: &str, title: &str, stage: &str) -> Value {
    json!({
        "id": id,
        "title": title,
        "module": "PMS / Performance Cycle",
        "effect": "edit",
        "description": format!("{title}, on an existing cycle."),
        "sources": ["Pages/PerformanceCycle/Index.cshtml.cs:120"],
        "antiforgery": { "page": "/hr/pmsv10/performancecycle?mode=edit" },
        "params": [ { "name": "cycleId", "type": "number" } ],
        "steps": [
            { "name": title, "method": "POST",
              "path": "/hr/pmsv10/performancecycle", "query": { "handler": "SaveStage" },
              "form": { "CycleId": "{{cycleId}}" },
              "expect": { "status": 200, "json": { "success": true } } }
        ],
        "outputs": [],
        "stage": { "flow": "pms-performance-cycle", "id": stage }
    })
}

/// `template_on_stage`, as a template the app has proven and saved.
pub fn saved_on_stage(id: &str, title: &str, stage: &str) -> v2_lib::api_templates::ApiTemplate {
    let mut t: v2_lib::api_templates::ApiTemplate =
        serde_json::from_value(template_on_stage(id, title, stage)).expect("fixture should deserialize");
    t.proven = Some(v2_lib::api_templates::Proven {
        at: "2026-09-01 09:00:00".into(),
        origin: "https://hr.example.internal".into(),
        account: "admin".into(),
        outputs: Default::default(),
        environment: None,
        via: None,
    });
    t
}

/// The live app as a save sees it: every target and `navigate` path the
/// scripts in `body` (a save route body) use, recorded as seen in the
/// discovery map - so a test about another gate saves its new scripts past
/// the seen check. Entries that do not parse as a script are passed over;
/// the route says why.
pub fn see_scripts(root: &std::path::Path, org: &str, project: &str, body: &str) {
    use v2_lib::autorun::discovery_map::{record_matched, record_seen};
    use v2_lib::browser::actions::Action;
    let Ok(v) = serde_json::from_str::<Value>(body) else { return };
    let list = v.get("scripts").cloned().unwrap_or(v);
    let scripts: Vec<v2_lib::autorun::CaseScript> = list
        .as_array()
        .map(|a| a.iter().filter_map(|s| serde_json::from_value(s.clone()).ok()).collect())
        .unwrap_or_default();
    // Seen now: a save leaves out what was not seen for 30 days.
    let now = v2_lib::autorun::sessions::now_ms();
    for script in &scripts {
        for action in script.steps.iter().flat_map(|s| s.actions.iter()).flat_map(Action::each) {
            if let Action::Navigate { url } = action {
                record_seen(root, org, project, None, url, "", &[], None, None, now).unwrap();
            }
            for target in action.targets() {
                record_matched(root, org, project, None, "/", target, now).unwrap();
            }
        }
    }
}

// ---- a step that used a component, as a run recorded it ----

/// What the component step types into its field: never to be seen in a
/// report.
pub const COMPONENT_TYPED: &str = "s3cret-day-42";

/// "Pick a date": click the field, type the day into it, then Done.
pub fn pick_a_date() -> v2_lib::autorun::components::Component {
    serde_json::from_value(json!({
        "name": "Pick a date", "description": "d", "version": 2,
        "inputs": [
            { "name": "field", "kind": "target", "description": "" },
            { "name": "day", "kind": "text", "description": "" }
        ],
        "actions": [
            { "kind": "click", "selector": { "input": "field" } },
            { "kind": "fill", "selector": { "input": "field" }, "value": "{{day}}" },
            { "kind": "click", "selector": { "text": "Done" } }
        ]
    }))
    .unwrap()
}

pub fn pick_a_date_file() -> v2_lib::autorun::components::ComponentFile {
    v2_lib::autorun::components::ComponentFile { components: vec![pick_a_date()] }
}

/// Case `case_id`'s script: step 3 clicks New, uses "Pick a date", then
/// checks the page says Saved.
pub fn component_script(case_id: i32) -> v2_lib::autorun::CaseScript {
    serde_json::from_value(json!({
        "case_id": case_id, "title": format!("case {case_id}"),
        "steps": [{ "step_number": 3, "actions": [
            { "kind": "click", "selector": "#new" },
            { "kind": "use_component", "component": "Pick a date",
              "inputs": { "field": { "css": "#start" }, "day": COMPONENT_TYPED } },
            { "kind": "check_text", "value": "Saved" }
        ] }]
    }))
    .unwrap()
}

/// Case `case_id` as a run recorded `component_script`'s step 3: the
/// component's typing failed with `typing_failed`, and the check after it
/// failed too.
pub fn component_case(case_id: i32, typing_failed: &str) -> v2_lib::autorun::CaseRecord {
    serde_json::from_value(json!({
        "case_id": case_id, "title": format!("case {case_id}"), "verdict": "", "note": "",
        "proposed": "Failed", "reason": format!("step 3: {typing_failed}"),
        "steps": [{ "step_number": 3, "components": [{ "name": "Pick a date", "version": 2 }], "outcomes": [
            { "ok": true, "detail": "clicked #new" },
            { "ok": true, "detail": "clicked #start", "component": "Pick a date" },
            { "ok": false, "detail": typing_failed, "component": "Pick a date" },
            { "ok": true, "detail": "clicked Done", "component": "Pick a date" },
            { "ok": false, "detail": "page does NOT contain Saved" }
        ] }]
    }))
    .unwrap()
}

pub fn component_run(cases: Vec<v2_lib::autorun::CaseRecord>) -> v2_lib::autorun::LocalRun {
    let mut run: v2_lib::autorun::LocalRun = serde_json::from_value(json!({
        "id": "run-1786000200000", "pbi_id": 42, "started_at": "1786000200000", "mode": "unattended", "cases": []
    }))
    .unwrap();
    run.cases = cases;
    run
}

/// Every file under `root`, by its path, with its bytes.
pub fn every_file(root: &std::path::Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                out.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
    }
    out
}


// ---- the `--mcp` proxy's view of a development app ----------------------

/// The module keys a development app with every module on reports in its
/// `/tools` answer.
pub const ALL_MODULES: [&str; 6] =
    ["db_access", "writing_style", "auto_run", "api_templates", "playwright", "crystal_reports"];

/// A `/tools` answer from a development app with every module on, the
/// network tools' switch on, and nothing switched off.
pub fn all_modules_on() -> String {
    json!({ "disabled": [], "modules": ALL_MODULES, "network_tools": true }).to_string()
}

/// `body` as a development app's `/tools` answer: a JSON object without a
/// `modules` key gains every module, and one without `network_tools` the
/// network tools' switch on; anything that is not a JSON object (a mock
/// that answers every path with the same text) becomes `all_modules_on`.
/// An object that names its modules, or says the switch, keeps them.
pub fn with_all_modules(body: &str) -> String {
    match serde_json::from_str::<Value>(body) {
        Ok(Value::Object(mut o)) => {
            o.entry("modules").or_insert(json!(ALL_MODULES));
            o.entry("network_tools").or_insert(json!(true));
            Value::Object(o).to_string()
        }
        _ => all_modules_on(),
    }
}

/// A mock bridge `inner` behind a development app with every module on:
/// its `/tools` answer is passed through `with_all_modules` when it is a
/// 200 (a non-200 or a failure stays as it is - that is an app that could
/// not say), and every other call goes to `inner` unchanged. `inner` still
/// sees the `/tools` call, so a recorder records it.
pub fn dev_app<'a>(
    inner: &'a dyn Fn(&str, &str, &str) -> Result<(u16, String), String>,
) -> impl Fn(&str, &str, &str) -> Result<(u16, String), String> + 'a {
    move |method, path, body| {
        let reply = inner(method, path, body);
        if path != "/tools" {
            return reply;
        }
        match reply {
            Ok((200, b)) => Ok((200, with_all_modules(&b))),
            other => other,
        }
    }
}

/// `ai_bridge::route` with the rules of the moment taken off the end of the five routes that carry them
/// (`roles::RULES_*`), so a test that pins a whole answer keeps pinning the old text exactly. The tests that
/// pin the rules themselves call `v2_lib::ai_bridge::route`.
pub async fn route_without_rules(
    ctx: &v2_lib::ai_bridge::BridgeContext,
    client: Option<&v2_lib::ado::AdoClient>,
    method: &str,
    target: &str,
    body: &str,
    version: &str,
) -> (u16, String) {
    use v2_lib::autorun::roles;
    let (status, out) = v2_lib::ai_bridge::route(ctx, client, method, target, body, version).await;
    let path = target.split_once('?').map(|(p, _)| p).unwrap_or(target);
    let rules = match (method, path) {
        ("GET", "/autorun-failures") => roles::RULES_FAILURES,
        ("POST", "/autorun-replay") | ("POST", "/autorun-replay-stop") => roles::RULES_REPLAY,
        ("POST", "/autorun-discover-start") => {
            // An explore start ends with its own rules (a mapping run has none; `without_rules` leaves it).
            let explore = serde_json::from_str::<serde_json::Value>(body).is_ok_and(|v| {
                v["explore"].as_bool() == Some(true)
                    || v["explore"].as_str().is_some_and(|s| s.trim().eq_ignore_ascii_case("true"))
            });
            if explore {
                roles::RULES_EXPLORE
            } else {
                roles::RULES_DISCOVERY
            }
        }
        ("POST", "/autorun-script") => roles::RULES_REPAIR_SAVE,
        _ => return (status, out),
    };
    (status, roles::without_rules(&out, rules))
}

/// Runs the async test body `make` builds on a thread of its own with an
/// 8 MB stack and a runtime of its own. The in-process bridge tests poll the
/// whole route table's future in a debug build, which needs more than a test
/// thread's default 2 MB. The body is built inside the thread, so it may hold
/// guards that are not `Send`.
pub fn on_big_stack<Fut: std::future::Future<Output = ()>>(make: impl FnOnce() -> Fut + Send + 'static) {
    let joined = std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("a runtime")
                .block_on(make())
        })
        .expect("a thread")
        .join();
    if let Err(panic) = joined {
        std::panic::resume_unwind(panic);
    }
}

// ---------------------------------------------------------------------------
// Colour contrast (WCAG 2.x relative luminance), for the diagram pages.

/// `#rrggbb` as 0-1 channels.
pub fn rgb(hex: &str) -> [f64; 3] {
    let h = hex.trim().trim_start_matches('#');
    assert_eq!(h.len(), 6, "a six-digit colour: {hex}");
    let c = |i: usize| f64::from(u8::from_str_radix(&h[i..i + 2], 16).expect("hex digits")) / 255.0;
    [c(0), c(2), c(4)]
}

/// `fg` at `pct` percent over `bg`, the way `color-mix(in srgb, ...)` blends.
pub fn mix(fg: &str, pct: f64, bg: &str) -> String {
    let (f, b) = (rgb(fg), rgb(bg));
    let ch = |i: usize| ((f[i] * pct / 100.0 + b[i] * (1.0 - pct / 100.0)) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", ch(0), ch(1), ch(2))
}

fn luminance(hex: &str) -> f64 {
    let lin = |c: f64| if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
    let [r, g, b] = rgb(hex);
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

/// The contrast ratio of two colours, 1 to 21.
pub fn contrast(a: &str, b: &str) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}
