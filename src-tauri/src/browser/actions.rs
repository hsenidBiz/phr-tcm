//! The typed steps a script is made of, and what each does to the browser.
//!
//! Every action answers `{ ok, detail }`. `detail` is written for the
//! human watching, because in this runner the person - not the machine -
//! decides the verdict. An action that cannot tell what happened says so
//! rather than guessing.

use super::dialogs;
use super::each;
use super::table;
use super::drag;
use super::keys;
use super::cdp::{browser_silent, no_tab, tab_taken, CdpError, Driver, MAIN_CANNOT_CLOSE, MAIN_TAB};
use super::expect::{self, Check};
use super::highlight::{self, Say};
use super::input::{self, Blocked};
use super::locator::{resolve_explained, Target};
use super::net_record::LONG_LIVED;
use super::page;
use super::page_messages::PageMessage;
use super::timing::Timing;
use crate::autorun::refusals::RefusedRequest;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

thread_local! {
    static KEEP_MARKS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `f` (synchronous, so it stays on this thread) with the run-time
/// `sensitive` marks written when an action is serialised. The run's own
/// passes over a script that go through JSON (filling in a setup's values,
/// expanding a component) use it so the mark survives them; nothing that
/// saves or sends an action out does.
pub fn with_run_marks<T>(f: impl FnOnce() -> T) -> T {
    // Restored on the way out of a panic too: the flag never stays set on a
    // thread that has left the scope.
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            KEEP_MARKS.with(|k| k.set(self.0));
        }
    }
    let _restore = Restore(KEEP_MARKS.with(|k| k.replace(true)));
    f()
}

/// `skip_serializing_if` for the `sensitive` marks: written only for a run's
/// own pass (`with_run_marks`), and only when set.
fn hide_mark(mark: &bool) -> bool {
    !*mark || !KEEP_MARKS.with(|k| k.get())
}

/// `action` with its value marked `sensitive`, when it is one that types or
/// compares a value (a guard's own actions too).
pub(crate) fn marked_sensitive(action: Action) -> Action {
    match action {
        Action::Fill { selector, value, .. } => Action::Fill { selector, value, sensitive: true },
        Action::CheckText { value, .. } => Action::CheckText { value, sensitive: true },
        Action::ExpectText { selector, equals, matches, same_as, timeout_ms, .. } => {
            Action::ExpectText { selector, equals, matches, same_as, timeout_ms, sensitive: true }
        }
        Action::ExpectContainsText { selector, value, timeout_ms, .. } => {
            Action::ExpectContainsText { selector, value, timeout_ms, sensitive: true }
        }
        Action::ExpectDatabase { sql, exists, count, at_least, at_most, column, equals, matches, timeout_ms, .. } => {
            Action::ExpectDatabase {
                sql,
                exists,
                count,
                at_least,
                at_most,
                column,
                equals,
                matches,
                timeout_ms,
                sensitive: true,
            }
        }
        Action::WhenVisible { selector, within_ms, then } => {
            Action::WhenVisible { selector, within_ms, then: then.into_iter().map(marked_sensitive).collect() }
        }
        Action::WhenHidden { selector, within_ms, then } => {
            Action::WhenHidden { selector, within_ms, then: then.into_iter().map(marked_sensitive).collect() }
        }
        Action::RepeatWhileVisible { selector, max, except, then, settle_ms } => Action::RepeatWhileVisible {
            selector,
            max,
            except,
            then: then.into_iter().map(marked_sensitive).collect(),
            settle_ms,
        },
        other => other,
    }
}

/// The texts a marked check compares: what its outcome must never say.
fn hidden_texts(action: &Action) -> Vec<&str> {
    match action {
        Action::CheckText { value, sensitive: true } => vec![value],
        Action::ExpectContainsText { value, sensitive: true, .. } => vec![value],
        Action::ExpectText { equals, matches, sensitive: true, .. }
        | Action::ExpectDatabase { equals, matches, sensitive: true, .. } => {
            equals.iter().chain(matches.iter()).map(String::as_str).collect()
        }
        _ => vec![],
    }
}

/// What an outcome says in place of a marked check's compared text.
pub const HIDDEN_VALUE: &str = "the hidden value";

/// `out` with a marked check's compared text taken out of every sentence it
/// echoes (a pass, an expected-versus-seen failure), as written and as a
/// debug-quoted string. Everything else is as it was.
fn hide_compared_text(action: &Action, mut out: ActionOutcome) -> ActionOutcome {
    let mut texts = hidden_texts(action);
    texts.retain(|t| !t.is_empty());
    texts.sort_by_key(|t| std::cmp::Reverse(t.len()));
    for t in texts {
        let quoted = format!("{t:?}");
        let escaped = &quoted[1..quoted.len() - 1];
        out.detail = out.detail.replace(escaped, HIDDEN_VALUE).replace(t, HIDDEN_VALUE);
    }
    out
}

/// `expect_checked` with no `checked` asks for a ticked box.
fn ticked() -> bool {
    true
}

fn ok_status() -> u16 {
    200
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    Navigate { url: String },
    /// Runs a saved component with its inputs. Expanded into the
    /// component's own steps before a script runs.
    UseComponent {
        component: String,
        #[serde(default)]
        #[specta(type = BTreeMap<String, specta_typescript::Unknown>)]
        inputs: serde_json::Map<String, serde_json::Value>,
        /// An input came from a secret placeholder: what the expanded
        /// actions type or compare is hidden from the watcher's label. A
        /// run-time mark, written only inside `with_run_marks`.
        #[serde(default, skip_serializing_if = "hide_mark")]
        sensitive: bool,
    },
    Click { selector: Target },
    /// Move the pointer onto `selector` (waited for as a click waits, scrolled
    /// into view) and let what it reveals show (`HOVER_SETTLE_MS`): a tooltip,
    /// a hover menu. Presses nothing. Not a check: a later check in the same
    /// step (an `expect_visible` of the tooltip) proves the reveal.
    /// `within_ms` is how long the element is waited for (the action wait when
    /// left out).
    Hover {
        selector: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        within_ms: Option<u32>,
    },
    /// Move the page: with `selector`, bring that one element to the middle
    /// of the window; with `to`, take the page - or `within`'s one match, a
    /// scrollable box - to its `top` or `bottom`. Exactly one of the two, and
    /// `within` only with `to`. Waited for as a click waits. A box with
    /// nothing to scroll passes. Not a check.
    Scroll {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selector: Option<Target>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<super::scroll::ScrollTo>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        within: Option<Target>,
    },
    Fill {
        selector: Target,
        value: String,
        /// The value came from a secret placeholder (a setup's or a fixture's
        /// output named like a password or a token) that was filled in before
        /// the step ran: the watcher's label never shows it. Set when the
        /// placeholder is resolved. A run-time mark: written only inside
        /// `with_run_marks` (the run's own passes over a script), so a saved
        /// script, a kept action or anything sent out comes back without it.
        #[serde(default, skip_serializing_if = "hide_mark")]
        sensitive: bool,
    },
    /// Choose an option in a native list (`<select>`), by the option's
    /// visible text (`label`, trimmed, exact) or by its `value`, exactly
    /// one of them. Waited for as a `fill` waits (`within_ms` is how long,
    /// the action wait when left out). The list is set the way a person's
    /// choice sets it - focus, `input`, `change`, blur - and read again
    /// shortly after: a page whose own script puts the old choice back
    /// fails the action. Not a check, and not for a custom dropdown (click
    /// it and click its option).
    SelectOption {
        selector: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        within_ms: Option<u32>,
    },
    WaitFor { selector: Target, timeout_ms: u32 },
    CheckText {
        value: String,
        /// The compared text came from a secret placeholder: the watcher's
        /// label never shows it. A run-time mark: read when sent in, never written (a saved
        /// script, a kept action or anything sent out comes back without it).
        #[serde(default, skip_serializing_if = "hide_mark")]
        sensitive: bool,
    },
    /// The address holds `contains`, or is exactly `equals` (a value
    /// starting with / is compared with the path, query and fragment), or is
    /// the one `remember_url` noted as `same_as` - exactly one of the three.
    /// Looked at again until it does, like every `expect_` check: a page
    /// that is still redirecting is not a failure yet.
    CheckUrl {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        contains: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        equals: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        same_as: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
    },
    /// Note the address the page is on now as `name`, for a later
    /// `check_url` `same_as` in the same case.
    RememberUrl {
        #[serde(rename = "as")]
        name: String,
    },
    /// Note the one element's text (a field's value for a field), whitespace
    /// folded, as `name`, for a later `expect_text` `same_as` in the same
    /// case. Fails like a click when the locator finds nothing or several.
    RememberText {
        selector: Target,
        #[serde(rename = "as")]
        name: String,
    },
    ExpectVisible {
        selector: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
    },
    ExpectHidden {
        selector: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
    },
    /// The one element's text (whitespace collapsed) is `equals`, or
    /// matches the pattern `matches` (`pattern`), or is the one
    /// `remember_text` noted as `same_as` - exactly one of the three.
    ExpectText {
        selector: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        equals: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        matches: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        same_as: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
        /// The compared text came from a secret placeholder: the watcher's
        /// label never shows it. A run-time mark: read when sent in, never written (a saved
        /// script, a kept action or anything sent out comes back without it).
        #[serde(default, skip_serializing_if = "hide_mark")]
        sensitive: bool,
    },
    /// The first whole number in the one element's text is the first whole
    /// number in the text `remember_text` noted as `same_as`, plus `by`
    /// (never 0: that is `expect_text` `same_as`). Its own kind, not a
    /// field of `expect_text`, so a build that does not know it refuses the
    /// script instead of dropping the field and checking plain equality.
    ExpectTextMoved {
        selector: Target,
        same_as: String,
        #[specta(type = i32)]
        by: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
    },
    ExpectContainsText {
        selector: Target,
        value: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
        /// The compared text came from a secret placeholder: the watcher's
        /// label never shows it. A run-time mark: read when sent in, never written (a saved
        /// script, a kept action or anything sent out comes back without it).
        #[serde(default, skip_serializing_if = "hide_mark")]
        sensitive: bool,
    },
    /// A read-only look at the database: `sql` is run (placeholders
    /// `{{setup.*}}`, `{{fixture.*}}`, `{{noted.*}}` bound as quoted literals)
    /// and the answer must satisfy exactly one expectation group: `exists`,
    /// one of `count` / `at_least` / `at_most`, or `column` with one of
    /// `equals` / `matches`. Carried out by the runner.
    ExpectDatabase {
        sql: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exists: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        count: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at_least: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at_most: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        column: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        equals: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        matches: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
        /// The compared text came from a secret placeholder: the check's
        /// detail and report never show it. A run-time mark: read when sent
        /// in, never written (a saved script comes back without it).
        #[serde(default, skip_serializing_if = "hide_mark")]
        sensitive: bool,
    },
    /// How many elements match: exactly `equals`, or `at_least` / `at_most`
    /// - exactly one of the three. Only `at_most` (like `equals: 0`) waits
    /// for the count to hold still, since too few passes it.
    ExpectCount {
        selector: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        equals: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at_least: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at_most: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
    },
    /// The one element's attribute `name` is `equals`, matches the pattern
    /// `matches`, or, with `absent`, the element has no such attribute.
    /// Exactly one of the three is given.
    ExpectAttribute {
        selector: Target,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        equals: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        matches: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        absent: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
    },
    /// The one element's computed style `property` (`getComputedStyle`,
    /// written as CSS writes it) is `equals`, holds `contains`, or is
    /// anything but `not_equals`, or - for a colour property - reads as the
    /// colour family `colour` (`style::FAMILIES`) - exactly one of the four.
    /// A colour is
    /// compared as the `rgb()`/`rgba()` the browser reports, however it is
    /// written; any other value trimmed and, unless quoted, ignoring case
    /// (`style`). Retried like `expect_text`, and a transition or a finite
    /// animation still changing the property is waited out
    /// (`expect::READ_STYLE_JS`).
    ExpectStyle {
        selector: Target,
        property: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        equals: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        contains: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        not_equals: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        colour: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
    },
    /// The one element can be used: not disabled (`expect::DISABLED_JS`).
    ExpectEnabled {
        selector: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
    },
    /// The one element is disabled: its `disabled` property is set, it
    /// carries `aria-disabled="true"`, or a disabled fieldset holds it
    /// (outside that fieldset's first legend) - `expect::DISABLED_JS`.
    ExpectDisabled {
        selector: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
    },
    /// The one checkbox or radio is ticked (`checked`, the default) or not:
    /// its live `checked` state, which follows clicks, never the `checked`
    /// attribute, which does not. Any other element answers by its
    /// `aria-checked` (`expect::CHECKED_JS`).
    ExpectChecked {
        selector: Target,
        #[serde(default = "ticked")]
        checked: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
    },
    /// Click `selector` anyway, disabled or `aria-disabled` as it may be, as a person's click at its centre
    /// lands, then check for `within_ms` (`no_change::WAIT_MS` when left out) that nothing happened: the
    /// address, the page's open dialogs, any browser dialog, and the text and states of `region` (the
    /// clicked element when left out) read as before the click (`no_change`).
    ExpectNoChange {
        selector: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        region: Option<Target>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        within_ms: Option<u32>,
    },
    /// Change who is signed in. Carried out by the runner (it needs the
    /// tester's accounts and the project's recipe), not by this driver.
    SignIn { account: String },
    /// Put a file from the project's Test files into the page: into the
    /// file input `selector` names, or through the file chooser that
    /// clicking it opens. `file` is a test file's NAME, never a path. The
    /// runner finds the file (it knows the project) and hands this driver
    /// its path - see `upload_in`.
    Upload { selector: Target, file: String },
    /// Check a request the page made since this script step began: that
    /// one matching `url_contains` (and `method`, when given) finished,
    /// answered `status`, and, with `json`, carried those fields. Carried
    /// out by the runner, which alone holds the network record.
    ExpectResponse {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        method: Option<String>,
        url_contains: String,
        #[serde(default = "ok_status")]
        status: u16,
        // See `ApiExpect::json` for why the TypeScript type is overridden.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(type = Option<specta_typescript::Unknown>)]
        json: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
        /// The request must have started at least this many ms after the action before this check in its
        /// step finished sending its input.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        not_before_ms: Option<u32>,
        /// The request must have started within this many ms of that same moment.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        started_within_ms: Option<u32>,
        /// The step must load no new document: the page's top frame is the one it was at the step's start.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        same_document: bool,
        /// Any other key the script carried - see `Stray`.
        #[serde(flatten)]
        #[specta(skip)]
        stray: Stray,
    },
    /// Ask the current site a GET question, sent by the page itself, and
    /// check the answer. `path` is a path on the page's own site, never an
    /// address. Carried out by the runner.
    ApiRequest {
        path: String,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        query: BTreeMap<String, String>,
        #[serde(default)]
        expect: ApiExpect,
        /// Any other key the script carried - see `Stray`.
        #[serde(flatten)]
        #[specta(skip)]
        stray: Stray,
    },
    /// Something that may or may not show up (a consent banner, an "Another
    /// active session" prompt): if `selector` becomes visible within
    /// `within_ms` (`WHEN_VISIBLE_MS` when left out), the `then` actions
    /// run; otherwise the step passes with `NOT_SHOWN`. `then` holds plain
    /// actions and one level of guard - see `validate`. The sign-in recipe's own `WhenVisible`
    /// is the same step; this one is a case script's. Carried out by the
    /// runner, which alone can place an `upload` inside it.
    WhenVisible {
        selector: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        within_ms: Option<u32>,
        then: Vec<Action>,
    },
    /// The other way round (`WhenVisible`'s twin): `then` runs when
    /// `selector` is NOT on the page - nothing matched it at any point in
    /// `within_ms` (`WHEN_VISIBLE_MS` when left out, the same wait and the
    /// same `then` rules). A target that matches any element at any point in the
    /// wait (hidden or off-window ones included) skips the guard,
    /// `SHOWN_SKIPPED`. For "apply it from the template if it is
    /// not there already". Carried out by the runner.
    WhenHidden {
        selector: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        within_ms: Option<u32>,
        then: Vec<Action>,
    },
    /// Reset a list to a known state: while `selector` shows a match whose
    /// row (`repeat::ROW_RULE`) reads none of the `except` texts, the first
    /// such row is marked and `then` runs once more - at most `max` passes
    /// (1 to `REPEAT_MAX`, required). Each pass looks once, without
    /// waiting. A `then` locator that starts with `{ "css":
    /// "[data-autorun-row]" }` (`repeat::ROW_SCOPE`) is resolved inside the
    /// marked row, so a protected row is never the one acted on. Matches
    /// that are all protected end the loop; unprotected ones still there
    /// after `max` passes fail it. `then` holds plain actions,
    /// `when_visible` (plain actions inside) and `expect_hidden`. Carried out
    /// by the runner.
    RepeatWhileVisible {
        selector: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<u32>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        except: Vec<String>,
        then: Vec<Action>,
        /// How long a pass waits for its row to go once the page's requests
        /// have finished, 100 to 30000 ms (5000 when left out).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        settle_ms: Option<u32>,
    },
    /// Reload the page, as a person pressing F5 would, and wait for it to
    /// load again. Where it lands is the application's business: a page
    /// that sends a reload elsewhere (PeoplesHR's wizard goes back to the
    /// home page) is followed by `return_to_area`, not by an address.
    Reload,
    /// End the session the way a timeout would look to the site: the
    /// browser forgets what it holds for the page's own site, so the next
    /// request arrives with no session at all (see `expire_session`). The
    /// server's own record is not touched - what a script then checks is
    /// how the application treats a request whose session is gone.
    ExpireSession,
    /// Take the browser to an area by its recorded menu path: the case's
    /// own area (the trip a run makes before step 1) when `area` is left
    /// out, else the recorded area of that name - so a case can look at
    /// another area partway through and come back. The one way about for a
    /// project that refuses `navigate`. Carried out by the runner, which
    /// alone knows the areas' routes.
    ReturnToArea {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        area: Option<String>,
    },
    /// Press one key on whatever has the focus, as a keyboard would: Tab
    /// and Shift+Tab move the focus, Enter and Space activate, Escape
    /// closes. One of `PRESS_KEYS`, with any of Ctrl, Shift, Alt and Meta
    /// held for it (`Ctrl+ArrowUp`, see `keys`), nothing else - a script
    /// that needs a field's text uses `fill`. `times` (1 to 50) presses the
    /// same combination that many times.
    PressKey {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        times: Option<u8>,
    },
    /// Pick `from` up and drop it on `to` - before it, after it, or onto
    /// it (`position`, onto when left out) - as a mouse would, within
    /// `within_ms` (`drag::DRAG_WAIT_MS` when left out). Serves pages that
    /// drag with mouse or pointer events and pages that use the browser's
    /// own drag and drop alike (see `drag`).
    Drag {
        from: Target,
        to: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        position: Option<DropAt>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        within_ms: Option<u32>,
    },
    /// The focus is on this element, or on something inside it (a card
    /// whose own button has it counts, as `:focus-within` would).
    ExpectFocused {
        selector: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
    },
    /// Check the file this step downloaded: the first download that started
    /// during the step, once it completes within `within_ms`
    /// (`DOWNLOAD_WAIT_MS` when left out). `name` is the whole file name,
    /// ignoring case, with `*` for any run of characters; the other keys
    /// read what is in it (`autorun::downloads::check_file`). Carried out by
    /// the runner, which alone knows where the step began.
    ExpectDownload {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        within_ms: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sheet: Option<String>,
        /// How many sheets the workbook has (a CSV has one).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sheet_count: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        headers: Option<HeadersSpec>,
        /// `None` when left out; an empty list is refused, not ignored.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cells: Option<Vec<CellSpec>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        contains_text: Option<Vec<String>>,
        /// What a PDF's text must hold - for a name ending in .pdf only.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pdf: Option<PdfSpec>,
        /// Any other key the script carried - see `Stray`.
        #[serde(flatten)]
        #[specta(skip)]
        stray: Stray,
    },
    /// Text the page showed at any moment of this step, even if it has gone
    /// again (a toast that faded, a banner that was replaced). `value` is
    /// the whole text, or - with `contains` - a part of it; white space is
    /// collapsed and capitals matter.
    /// What the step's page showed is watched from the step's start
    /// (`step_observer`); text that is on the page now counts too. `selector`
    /// narrows only that "on the page now" part: a text the step recorded is
    /// matched wherever on the page it was shown. Carried out by the runner,
    /// which alone watches the step. Not a page-changing action.
    ExpectTextSeen {
        value: String,
        #[serde(default)]
        contains: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selector: Option<Target>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
    },
    /// The page showed no message (a toast, an alert, a field error) at any
    /// moment of this step, and shows none within `within_ms` more
    /// (`step_observer::NO_MESSAGE_MS` when left out, at most
    /// `step_observer::MAX_NO_MESSAGE_MS`). Carried out by the runner.
    ExpectNoMessage {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        within_ms: Option<u32>,
    },
    /// Wait for a tab the page opened since the previous step began (a
    /// `target=_blank` link, `window.open`), within `within_ms`
    /// (`TAB_WAIT_MS` when left out), and call it `name`. With
    /// `url_contains`, its address must contain that text. It does not
    /// switch to it: `switch_tab` does.
    ExpectTab {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        url_contains: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        within_ms: Option<u32>,
    },
    /// Open a new tab called `name` at `url`, in the same signed-in
    /// session, and switch to it. `url` follows `navigate`'s rules.
    OpenTab { name: String, url: String },
    /// Make the tab called `name` the current tab, and bring it to the
    /// front. Every later action acts in it.
    SwitchTab { name: String },
    /// Close the tab called `name`. If it was the current tab, `main` is
    /// current again. `main` is never closed.
    CloseTab { name: String },
    /// The page closes the tab called `name` itself (a print preview that
    /// closes after printing), within `within_ms` (`TAB_WAIT_MS` when left
    /// out).
    ExpectTabClosed {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        within_ms: Option<u32>,
    },
    /// The next browser dialog (`alert`, `confirm`, `prompt`,
    /// `beforeunload`) in any tab: answered as `answer` says, with
    /// `prompt_text` typed into a prompt first, then its message checked -
    /// equal to `text`, or holding `contains` (ignoring case), or anything
    /// when neither is given. Armed when its step starts, so a dialog an
    /// earlier action of the step opens is caught; it waits up to
    /// `within_ms` (`dialogs::DIALOG_WAIT_MS` when left out) once the
    /// step's other actions are done. Carried out by the runner, which arms
    /// a step's expectations; run on its own, it arms itself first.
    ExpectDialog {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        contains: Option<String>,
        answer: DialogAnswer,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prompt_text: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        within_ms: Option<u32>,
    },
    /// Some row of the table or grid `table` has every one of `cells` (by
    /// column header): each text in its cell, ignoring case - or equal to
    /// it with `exact` (see `table`). Retried like `expect_text`.
    ExpectRow {
        table: Target,
        #[specta(type = BTreeMap<String, String>)]
        cells: table::Cells,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        exact: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
    },
    /// No row of `table` has every one of `cells`.
    ExpectNoRow {
        table: Target,
        #[specta(type = BTreeMap<String, String>)]
        cells: table::Cells,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        exact: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
    },
    /// The values of `column` in `table` are in `order`, read as text
    /// (when `as` is left out), numbers or dates. Blank cells are passed
    /// over.
    ExpectSorted {
        table: Target,
        column: String,
        order: table::SortOrder,
        #[serde(rename = "as", default, skip_serializing_if = "Option::is_none")]
        sort_as: Option<table::SortAs>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
    },
    /// `table` has `equals` rows, or `at_least`, or `at_most` - exactly
    /// one of the three.
    ExpectRowCount {
        table: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        equals: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at_least: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at_most: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
    },
    /// Every match of `selector` (a list) passes one check, exactly one of
    /// `visible` (the `child`, which needs one), `equals`, `contains`,
    /// `matches` or `not_empty`. With `child`, the check reads the one
    /// element `child` finds inside each item; with `attribute`, that
    /// attribute instead of the text. `min` (default 1) is the fewest items
    /// there may be; at most `each::EACH_MAX` are read.
    ExpectEach {
        selector: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        child: Option<Target>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        attribute: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        visible: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        equals: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        contains: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        matches: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        not_empty: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
    },
    /// The matches of `selector` (a list), in page order, contain `texts` in
    /// that order, others between allowed. Each text is compared as
    /// `expect_contains_text` compares.
    ExpectOrder {
        selector: Target,
        texts: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
    },
    /// The one element `selector` finds sits `relation` the one element
    /// `relative_to` finds: left of, right of, above, below, inside it, or
    /// in one of its four corners. No pixel sizes.
    ExpectPosition {
        selector: Target,
        relative_to: Target,
        relation: super::position::Relation,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u32>,
    },
    /// Click `next` page by page until the target has been seen: `until`
    /// is ONE target (a locator, or a chain written as a list of locator
    /// objects, outermost first), `until_all` is several, each seen on any
    /// page. Exactly one of the two is given.
    PageUntil {
        next: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        until: Option<Target>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        until_all: Option<Vec<Target>>,
        max_pages: u32,
    },
}

/// The targets a `page_until` walks to, in order: its one `until`, or each
/// of its `until_all`.
pub fn page_goals<'a>(until: &'a Option<Target>, until_all: &'a Option<Vec<Target>>) -> Vec<&'a Target> {
    until.iter().chain(until_all.iter().flatten()).collect()
}

fn page_goals_mut<'a>(until: &'a mut Option<Target>, until_all: &'a mut Option<Vec<Target>>) -> Vec<&'a mut Target> {
    until.iter_mut().chain(until_all.iter_mut().flatten()).collect()
}

/// The most pages `page_until` may walk.
pub const PAGE_UNTIL_MAX_PAGES: u32 = 100;
/// The most `until` locators `page_until` may wait for.
pub const PAGE_UNTIL_MAX_TARGETS: usize = 10;
/// `page_until` with `max_pages` outside 1 to 100.
pub const PAGE_UNTIL_PAGES: &str = "page_until needs \"max_pages\" from 1 to 100";
/// `page_until` with an empty `until_all`.
pub const PAGE_UNTIL_NONE: &str = "page_until needs at least one target in \"until_all\"";
/// `page_until` with more than ten `until_all` targets.
pub const PAGE_UNTIL_MANY: &str = "page_until takes at most 10 targets in \"until_all\"";
/// `page_until` with both `until` and `until_all`, or neither.
pub const PAGE_UNTIL_ONE_OF: &str = "page_until takes \"until\" (one target; a chain is a list of locator objects, outermost first) or \"until_all\" (a list of targets), not both and not neither";

/// How an `expect_dialog` answers: OK, or Cancel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum DialogAnswer {
    Accept,
    Dismiss,
}

/// Where on `to` a `drag` drops: its upper part, its lower part, or its
/// middle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum DropAt {
    Before,
    After,
    #[default]
    Onto,
}

impl DropAt {
    /// As a sentence says it: `dragged <from> before <to>`.
    pub fn word(self) -> &'static str {
        match self {
            DropAt::Before => "before",
            DropAt::After => "after",
            DropAt::Onto => "onto",
        }
    }
}

/// How long `expect_tab` and `expect_tab_closed` wait when they name no
/// `within_ms`.
pub const TAB_WAIT_MS: u32 = 10_000;
/// The longest `expect_tab` and `expect_tab_closed` may wait.
pub const TAB_WAIT_MAX_MS: u32 = 60_000;

/// The rule every tab name follows.
pub const TAB_NAME_RULE: &str = "a tab name is 1 to 30 letters, digits, - or _";

/// Is this a name a script may give a tab?
pub fn valid_tab_name(name: &str) -> bool {
    (1..=30).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn check_tab_name(kind: &str, name: &str) -> Result<(), String> {
    if valid_tab_name(name) {
        return Ok(());
    }
    let shown: String = name.chars().take(40).collect();
    Err(format!("{kind}: {TAB_NAME_RULE}, not \"{shown}\""))
}

fn check_note_name(kind: &str, name: &str) -> Result<(), String> {
    if valid_tab_name(name) {
        return Ok(());
    }
    let shown: String = name.chars().take(40).collect();
    Err(format!("{kind}: {NOTE_NAME_RULE}, not \"{shown}\""))
}

fn check_tab_wait(kind: &str, within_ms: &Option<u32>) -> Result<(), String> {
    match within_ms {
        Some(0) => Err(WITHIN_MS_ZERO.to_string()),
        Some(ms) if *ms > TAB_WAIT_MAX_MS => Err(format!("{kind} waits at most {TAB_WAIT_MAX_MS} ms, not {ms}")),
        _ => Ok(()),
    }
}

/// A script's address, as a sentence may say it: its path only, with no
/// host, query or fragment.
pub fn path_only(url: &str) -> String {
    let url = url.trim();
    let cut = url.split(['?', '#']).next().unwrap_or("");
    match cut.find("://") {
        Some(i) => {
            let rest = &cut[i + 3..];
            rest.find('/').map_or_else(|| "/".to_string(), |j| rest[j..].to_string())
        }
        None => cut.to_string(),
    }
}

/// An `expect_download`'s first row: `{ "exact": [...] }`, exactly these in
/// this order, or `{ "contains": [...] }`, each of these in any order.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum HeadersSpec {
    Exact(Vec<String>),
    Contains(Vec<String>),
}

/// One cell an `expect_download` reads: `{ "ref": "B2", "text": "...",
/// "match": "exact" | "contains" }`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct CellSpec {
    #[serde(rename = "ref")]
    pub at: String,
    pub text: String,
    #[serde(rename = "match", default)]
    pub how: CellMatch,
}

/// One phrase, or a list of them: `"Total"` or `["Total", "Net pay"]`.
/// Kept as the script wrote it, so a file round-trips unchanged.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(untagged)]
pub enum Phrases {
    One(String),
    Many(Vec<String>),
}

impl Phrases {
    pub fn list(&self) -> Vec<String> {
        match self {
            Phrases::One(s) => vec![s.clone()],
            Phrases::Many(v) => v.clone(),
        }
    }
}

/// An `expect_download`'s `pdf` block: phrases the PDF contains, its page
/// count, and phrases on given pages.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct PdfSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contains: Option<Phrases>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pages: Option<PdfPages>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_page: Option<Vec<PdfOnPage>>,
    /// Any other key the block carried - see `Stray`.
    #[serde(flatten)]
    #[specta(skip)]
    pub stray: Stray,
}

/// The PDF's page count: exactly one of the three.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct PdfPages {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equals: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_most: Option<u32>,
}

/// Phrases one page holds. `page` counts from 1, and `-1` is the last.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct PdfOnPage {
    pub page: i32,
    pub contains: Phrases,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum CellMatch {
    #[default]
    Exact,
    Contains,
}

/// How long an `expect_download` waits when it names no `within_ms`.
pub const DOWNLOAD_WAIT_MS: u32 = 15_000;
/// The longest an `expect_download` may wait.
pub const DOWNLOAD_WAIT_MAX_MS: u32 = 120_000;

/// The file types whose cells an `expect_download` reads, and whose text.
const SHEET_TYPES: (&[&str], &str, &str) = (&[".xlsx", ".xls", ".csv"], ".xlsx, .xls or .csv", "Template*.xlsx");
const TEXT_TYPES: (&[&str], &str, &str) = (&[".csv", ".txt"], ".csv or .txt", "errors*.csv");

/// A key `expect_download` reads only in a file of `types`, refused unless
/// the name ends in one: the type is known before the file arrives, so a
/// saved script never asks to read a workbook as text.
fn needs_type(key: &str, name: &str, (exts, said, example): (&[&str], &str, &str)) -> Result<(), String> {
    let lower = name.trim().to_lowercase();
    if exts.iter().any(|e| lower.ends_with(e)) {
        return Ok(());
    }
    Err(format!(
        "expect_download can check {key} only in a file whose name ends in {said}, and \"{}\" does not - name the file type (such as {example}) so it is known before the file arrives, or check only name and within_ms",
        name.trim()
    ))
}

/// What `validate` says about an `expect_download`.
#[allow(clippy::too_many_arguments)]
fn check_download(
    name: &str,
    within_ms: &Option<u32>,
    sheet: &Option<String>,
    sheet_count: &Option<u32>,
    headers: &Option<HeadersSpec>,
    cells: &Option<Vec<CellSpec>>,
    contains_text: &Option<Vec<String>>,
    pdf: &Option<PdfSpec>,
    stray: &Stray,
) -> Result<(), String> {
    if let Some(key) = stray.keys().next() {
        let shown: String = key.chars().take(40).collect();
        return Err(format!(
            "expect_download has no \"{shown}\" - it takes name, within_ms, sheet, sheet_count, headers, cells, contains_text and pdf"
        ));
    }
    if name.trim().is_empty() {
        return Err("expect_download needs a name, such as Template*.xlsx".to_string());
    }
    match within_ms {
        Some(0) => return Err(WITHIN_MS_ZERO.to_string()),
        Some(ms) if *ms > DOWNLOAD_WAIT_MAX_MS => {
            return Err(format!("within_ms is at most {DOWNLOAD_WAIT_MAX_MS} (got {ms})"))
        }
        _ => {}
    }
    if let Some(pdf) = pdf {
        if sheet.is_some() || sheet_count.is_some() || headers.is_some() || cells.is_some() {
            return Err("a download check is either a PDF check or a spreadsheet check".to_string());
        }
        if !name.trim().to_lowercase().ends_with(".pdf") {
            return Err("pdf checks need a name ending in .pdf".to_string());
        }
        check_pdf_spec(pdf)?;
    }
    if sheet.is_some() {
        needs_type("sheet", name, SHEET_TYPES)?;
    }
    if sheet_count.is_some() {
        needs_type("sheet_count", name, SHEET_TYPES)?;
        if *sheet_count == Some(0) {
            return Err("expect_download sheet_count is 0 - a workbook has at least one sheet".to_string());
        }
    }
    if headers.is_some() {
        needs_type("headers", name, SHEET_TYPES)?;
    }
    if cells.is_some() {
        needs_type("cells", name, SHEET_TYPES)?;
    }
    if contains_text.is_some() {
        needs_type("contains_text", name, TEXT_TYPES)?;
    }
    if let Some(s) = sheet {
        if s.trim().is_empty() {
            return Err("expect_download sheet is empty - leave it out for the first sheet".to_string());
        }
        if headers.is_none() && cells.is_none() {
            return Err(format!(
                "expect_download sheet \"{}\" is read only for headers or cells - add one, or leave sheet out",
                s.trim()
            ));
        }
    }
    if let Some(HeadersSpec::Exact(h) | HeadersSpec::Contains(h)) = headers {
        if h.is_empty() {
            return Err(
                "expect_download headers is an empty list - name at least one header, or leave headers out".to_string()
            );
        }
    }
    if let Some(cells) = cells {
        if cells.is_empty() {
            return Err("expect_download cells is an empty list - give at least one cell, or leave cells out".to_string());
        }
        for (i, c) in cells.iter().enumerate() {
            let n = i + 1;
            if crate::autorun::downloads::parse_a1(c.at.trim()).is_none() {
                return Err(format!("expect_download cells {n}: \"{}\" is not a cell reference like B2", c.at.trim()));
            }
            if c.how == CellMatch::Contains && c.text.trim().is_empty() {
                return Err(format!(
                    "expect_download cells {n}: an empty text with match contains holds for any cell - give the text to find"
                ));
            }
        }
    }
    if let Some(texts) = contains_text {
        if texts.is_empty() {
            return Err(
                "expect_download contains_text is an empty list - give at least one text, or leave contains_text out"
                    .to_string(),
            );
        }
        if let Some(i) = texts.iter().position(|t| t.trim().is_empty()) {
            return Err(format!("expect_download contains_text {} is empty - every file contains nothing", i + 1));
        }
    }
    Ok(())
}

/// What `validate` says about an `expect_download`'s `pdf` block.
fn check_pdf_spec(pdf: &PdfSpec) -> Result<(), String> {
    if let Some(key) = pdf.stray.keys().next() {
        let shown: String = key.chars().take(40).collect();
        return Err(format!("pdf has no \"{shown}\" - it takes contains, pages and on_page"));
    }
    if pdf.contains.is_none() && pdf.pages.is_none() && pdf.on_page.is_none() {
        return Err("pdf is empty - give contains, pages or on_page, or leave pdf out".to_string());
    }
    if let Some(c) = &pdf.contains {
        phrases_given("pdf contains", c)?;
    }
    if let Some(p) = &pdf.pages {
        let given = [p.equals, p.at_least, p.at_most].iter().filter(|n| n.is_some()).count();
        if given != 1 {
            return Err("pdf pages takes exactly one of equals, at_least or at_most".to_string());
        }
        if p.equals == Some(0) || p.at_least == Some(0) || p.at_most == Some(0) {
            return Err("pdf pages counts from 1".to_string());
        }
    }
    if let Some(on) = &pdf.on_page {
        if on.is_empty() {
            return Err("pdf on_page is an empty list - give at least one page, or leave on_page out".to_string());
        }
        for o in on {
            if o.page == 0 || o.page < -1 {
                return Err("on_page: page counts from 1, or -1 for the last page".to_string());
            }
            phrases_given("pdf on_page contains", &o.contains)?;
        }
    }
    Ok(())
}

/// A list of phrases holds at least one, and none is empty.
fn phrases_given(key: &str, phrases: &Phrases) -> Result<(), String> {
    let list = phrases.list();
    if list.is_empty() {
        return Err(format!("{key} is an empty list - give at least one text"));
    }
    if list.iter().any(|t| t.trim().is_empty()) {
        return Err(format!("{key} has an empty text - every PDF contains nothing"));
    }
    Ok(())
}

/// The keys `press_key` may press, as a script names them: name, the DOM
/// `key`, the DOM `code`, the Windows virtual key, and the text a key types
/// (for those that type one). Shift+Tab, once a row of its own, is Tab with
/// Shift held (`keys::parse`), and is pressed with Shift held as before.
pub const PRESS_KEYS: &[(&str, &str, &str, i64, Option<&str>)] = &[
    ("Tab", "Tab", "Tab", 9, None),
    ("Enter", "Enter", "Enter", 13, Some("\r")),
    ("Space", " ", "Space", 32, Some(" ")),
    ("Escape", "Escape", "Escape", 27, None),
    ("ArrowUp", "ArrowUp", "ArrowUp", 38, None),
    ("ArrowDown", "ArrowDown", "ArrowDown", 40, None),
    ("ArrowLeft", "ArrowLeft", "ArrowLeft", 37, None),
    ("ArrowRight", "ArrowRight", "ArrowRight", 39, None),
    ("Home", "Home", "Home", 36, None),
    ("End", "End", "End", 35, None),
];

/// How long a script's `when_visible` waits when it names no `within_ms`.
pub const WHEN_VISIBLE_MS: u32 = 2000;
/// The longest a script's `when_visible` may wait: a step that may not
/// show up costs this much on every run where it does not.
pub const WHEN_VISIBLE_MAX_MS: u32 = 10_000;
/// A `when_visible` whose target never appeared, after the target's words.
pub const NOT_SHOWN: &str = "not shown, skipped";
/// A `when_hidden` whose target was on the page (shown or not), after the
/// target's words.
pub const SHOWN_SKIPPED: &str = "on the page, skipped";
/// A `when_visible` (recipe or script) told to wait no time at all.
pub const WITHIN_MS_ZERO: &str = "within_ms must be more than 0";

/// A `select_option` that names both an option's label and its value, or neither.
pub const SELECT_ONE_OF: &str = "select_option picks by label or by value, one of them";
/// A `when_visible` inside another one's `then`: the sign-in recipe's rule,
/// whose guard holds plain actions only. A case script may nest one level
/// (`NESTED_GUARD`).
pub const NESTED_WHEN_VISIBLE: &str = "when_visible \"then\" cannot hold another when_visible";
/// A guard inside a guard that is itself inside a guard.
pub const NESTED_GUARD: &str = "a guard inside a guard's then cannot hold another guard - one level of nesting";

/// What a script's `when_visible` or `when_hidden` may hold in `then`: plain
/// actions, and one level of guard (`nested` is true when this guard is
/// itself in another's `then`, which then holds no guard). A guarded click
/// is a tidy-up, not an assertion, so no check goes inside one (nothing
/// there could count toward the expected-result floor), and neither does a
/// change of who is signed in.
fn check_guarded(kind: &str, then: &[Action], nested: bool) -> Result<(), String> {
    if then.is_empty() {
        let when = if kind == "when_hidden" { "when it is not on the page" } else { "when it shows up" };
        return Err(format!("{kind} has nothing in \"then\" - say what to do {when}"));
    }
    for (i, a) in then.iter().enumerate() {
        if a.is_guard() {
            if nested {
                return Err(NESTED_GUARD.to_string());
            }
            // The inner guard is held to the same rules, one level down.
            a.check_guard(true).map_err(|e| if e == NESTED_GUARD { e } else { format!("{kind} then {}: {e}", i + 1) })?;
            continue;
        }
        if matches!(a, Action::SignIn { .. }) {
            return Err(format!(
                "{kind} \"then\" cannot hold sign_in - change who is signed in as an action of its own"
            ));
        }
        // Each moves the whole case - out of its session, or to another
        // tab - which is never a tidy-up that may or may not happen. A
        // `return_to_area` may: it is how a guard recovers from a bounce
        // to the home page, walking back to the area before the step goes on.
        if matches!(
            a,
            Action::ExpireSession
                | Action::OpenTab { .. }
                | Action::SwitchTab { .. }
                | Action::CloseTab { .. }
                | Action::RepeatWhileVisible { .. }
        ) {
            return Err(format!(
                "{kind} \"then\" cannot hold {} - write it as an action of its own",
                a.kind()
            ));
        }
        if a.is_check() {
            return Err(format!(
                "{kind} \"then\" cannot hold {} - a guarded step tidies up and checks nothing, so put the check after it",
                a.kind()
            ));
        }
        a.validate().map_err(|e| format!("{kind} then {}: {e}", i + 1))?;
    }
    Ok(())
}

/// The most passes a `repeat_while_visible` may make.
pub const REPEAT_MAX: u32 = 200;

/// A `repeat_while_visible` inside another one's `then`.
pub const NESTED_REPEAT: &str = "repeat_while_visible \"then\" cannot hold another repeat_while_visible";

/// What a `repeat_while_visible`'s `then` may hold, as its refusals say it.
pub const LOOP_THEN_ALLOWS: &str = "plain actions, when_visible (plain actions inside) and expect_hidden";

/// Every rule a `repeat_while_visible` is held to, as written: `max` given
/// and in range, a selector that can list its matches, protected texts that
/// say something, and a `then` of `LOOP_THEN_ALLOWS` that - when rows are
/// protected - acts inside the row the pass works on and never on the
/// loop's own selector across the whole page.
fn check_repeat(selector: &Target, max: Option<u32>, except: &[String], then: &[Action], settle_ms: Option<u32>) -> Result<(), String> {
    use super::repeat::{is_row_scoped, ROW_SCOPE};
    match max {
        None => return Err(format!("repeat_while_visible needs max - the most passes it may make, 1 to {REPEAT_MAX}")),
        Some(n) if n == 0 || n > REPEAT_MAX => {
            return Err(format!("repeat_while_visible max is 1 to {REPEAT_MAX}, not {n}"))
        }
        _ => {}
    }
    if selector.is_legacy() {
        return Err("repeat_while_visible needs a locator object for selector, not a selector string".to_string());
    }
    selector.validate()?;
    if let Some(n) = settle_ms.filter(|n| !(100..=30_000).contains(n)) {
        return Err(format!("repeat_while_visible settle_ms is 100 to 30000, not {n}"));
    }
    if let Some(i) = except.iter().position(|e| e.trim().is_empty()) {
        return Err(format!("repeat_while_visible except {} is empty - give the protected text", i + 1));
    }
    if then.is_empty() {
        return Err("repeat_while_visible has nothing in \"then\" - say what to do on each pass".to_string());
    }
    for (i, a) in then.iter().enumerate() {
        // The loop's kind refusals reach into a nested when_visible too.
        if let Some(bad) = a.each().into_iter().skip(1).find(|x| {
            matches!(
                x,
                Action::SignIn { .. }
                    | Action::UseComponent { .. }
                    | Action::ExpireSession
                    | Action::OpenTab { .. }
                    | Action::SwitchTab { .. }
                    | Action::CloseTab { .. }
            )
        }) {
            return Err(format!(
                "repeat_while_visible \"then\" cannot hold {} - write it as an action of its own",
                bad.kind()
            ));
        }
        // A loop's `then` holds a `when_visible` of plain actions, and no
        // `when_hidden` or guard inside a guard.
        let own_guard = matches!(a, Action::WhenHidden { .. }).then_some(a);
        if let Some(bad) = own_guard.or_else(|| a.each().into_iter().skip(1).find(|x| x.is_guard())) {
            // The long-standing sentence for a `when_visible` in one.
            if matches!(bad, Action::WhenVisible { .. }) {
                return Err(NESTED_WHEN_VISIBLE.to_string());
            }
            return Err(format!(
                "repeat_while_visible \"then\" cannot hold {} - write it as an action of its own",
                bad.kind()
            ));
        }
        let repeats_inside = match a {
            Action::RepeatWhileVisible { .. } => true,
            Action::WhenVisible { then, .. } => then.iter().any(|t| matches!(t, Action::RepeatWhileVisible { .. })),
            _ => false,
        };
        if repeats_inside {
            return Err(NESTED_REPEAT.to_string());
        }
        if matches!(
            a,
            Action::SignIn { .. }
                | Action::UseComponent { .. }
                | Action::ExpireSession
                | Action::OpenTab { .. }
                | Action::SwitchTab { .. }
                | Action::CloseTab { .. }
        ) {
            return Err(format!(
                "repeat_while_visible \"then\" cannot hold {} - write it as an action of its own",
                a.kind()
            ));
        }
        if a.is_check() && !matches!(a, Action::ExpectHidden { .. }) {
            return Err(format!(
                "repeat_while_visible \"then\" cannot hold {} - a pass holds {LOOP_THEN_ALLOWS} and no other check, so put the check after the loop",
                a.kind()
            ));
        }
        a.validate().map_err(|e| format!("repeat_while_visible then {}: {e}", i + 1))?;
    }
    if !except.is_empty() {
        let rule = format!("start its locator with {{ \"css\": \"{ROW_SCOPE}\" }}");
        if let Some(i) = then.iter().position(|a| a.targets().contains(&selector)) {
            return Err(format!(
                "repeat_while_visible then {} points at the loop's own selector across the whole page, which can be a protected row - {rule}",
                i + 1
            ));
        }
        if !then.iter().any(|a| a.targets().into_iter().any(is_row_scoped)) {
            return Err(format!(
                "repeat_while_visible with except needs a then action on the row it is working on - {rule}"
            ));
        }
    }
    Ok(())
}

/// Keys a script gave one of the two API checks that it does not take,
/// kept only so `validate` can refuse them: an expectation written in the
/// other kind's shape (`api_request` with `status` beside `kind`) would
/// otherwise be dropped without a word, and the step would still count as
/// a check. Empty in every valid action, so never written back out, and
/// not part of the TypeScript type. The other kinds keep ignoring a key
/// they do not know, as scripts saved by older versions rely on.
pub type Stray = BTreeMap<String, Value>;

/// What an `api_request` expects back. Mirrors the API templates'
/// `Expect` (status, then a partial JSON match), and like it refuses a key
/// it does not know: a misspelt `json` must not pass as "answered 200".
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(deny_unknown_fields)]
pub struct ApiExpect {
    #[serde(default = "ok_status")]
    pub status: u16,
    // `serde_json::Value`'s specta mapping pulls in `serde_json::Number`'s
    // i64/u64 variants, which the TypeScript exporter refuses to emit
    // (precision loss) - the same override, and reason, as
    // `api_templates::Expect::json`. The wire format is still real JSON.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Unknown>)]
    pub json: Option<Value>,
}

impl Default for ApiExpect {
    fn default() -> Self {
        ApiExpect { status: 200, json: None }
    }
}

/// An `api_request` path that is not a safe path on the page's own site -
/// not repeated, since it can be a whole address.
const UNSAFE_API_PATH: &str =
    "api_request path is not a safe path on this site - give a path such as /api/cycles/42, never an address";

const HTTP_METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

/// A key an API check does not take, refused with what goes where. The
/// key is the script's own word, shown cut short; its value never is.
fn refuse_stray(kind: &str, stray: &Stray) -> Result<(), String> {
    // The other kind's expectation keys first: they are the likely mistake.
    let sibling: &[&str] = match kind {
        "api_request" => &["status", "json", "method", "url_contains", "timeout_ms"],
        _ => &["expect"],
    };
    let first = sibling.iter().copied().find(|k| stray.contains_key(*k));
    let Some(key) = first.or_else(|| stray.keys().next().map(String::as_str)) else {
        return Ok(());
    };
    let shown: String = key.chars().take(40).collect();
    Err(match (kind, key) {
        ("api_request", "status" | "json") => {
            "api_request takes status and json under \"expect\", not beside \"kind\"".to_string()
        }
        ("api_request", "method" | "url_contains" | "timeout_ms") => {
            format!("api_request takes status and json under \"expect\", and has no \"{shown}\" (that is expect_response's)")
        }
        ("api_request", _) => format!("api_request has no \"{shown}\" - it takes path, query and expect"),
        (_, "expect") => "expect_response takes status and json directly, not under \"expect\"".to_string(),
        _ => format!(
            "expect_response has no \"{shown}\" - it takes method, url_contains, status, json, timeout_ms, not_before_ms, started_within_ms and same_document"
        ),
    })
}

fn check_status(status: u16) -> Result<(), String> {
    if (100..=599).contains(&status) {
        Ok(())
    } else {
        Err(format!("status {status} is not an HTTP status"))
    }
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct ActionOutcome {
    pub ok: bool,
    pub detail: String,
    /// A file in the autorun `shots` folder, taken when the action failed.
    /// A name, never a path and never the image: run files stay small, and
    /// the webview cannot ask for anything outside that folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screenshot: Option<String>,
    /// True when the browser connection failed rather than the page, so
    /// callers do not ask a dead browser for a picture. Process-internal
    /// only: never crosses the IPC boundary and never lands in a saved run
    /// file.
    #[serde(skip)]
    #[specta(skip)]
    pub harness: bool,
    /// The component this action came from, when a `use_component` was
    /// expanded into it. Left out otherwise, so older run files read the
    /// same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    /// What the page newly showed after this action changed it - toasts,
    /// alerts, field errors (`page_messages`). Never fails the action by
    /// itself. Left out when empty, so older run files read the same.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub page_said: Vec<PageMessage>,
    /// The requests this action started that the application refused
    /// (`autorun::refusals`). Left out when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refused: Vec<RefusedRequest>,
    /// The page's step indicator after this action, when it has one: kept
    /// in memory for whoever remembers what the page refused where, never
    /// saved and never sent to the webview.
    #[serde(skip)]
    #[specta(skip)]
    pub page_step: Option<String>,
    /// The page's path at the read after this action changed it: `Some`
    /// once that read was made (empty when the page would not say), `None`
    /// for an action that changed nothing. In memory only, as `page_step`.
    #[serde(skip)]
    #[specta(skip)]
    pub page_path: Option<String>,
    /// What a `when_visible` / `when_hidden` did, guard by guard, for whoever
    /// files what a guard that acted found (`ai_bridge::guard_finds`). In
    /// memory only, as `page_step`: the sentence in `detail` is for the
    /// person.
    #[serde(skip)]
    #[specta(skip)]
    pub guard: Option<GuardTrace>,
    /// A `repeat_while_visible` with `except` whose first look had a match
    /// whose row read an except text: its rows can be told apart, which is
    /// what `repeat::except_guard` asks. In memory only, as `page_step`, for
    /// whoever files what a try found (`ai_bridge::loop_rows_verdict`).
    #[serde(skip)]
    #[specta(skip)]
    pub rows_told_apart: bool,
}

/// One guard's record: whether its `then` ran (a `when_visible` that showed,
/// a `when_hidden` that did not), and the record of each guard inside that
/// `then` that was looked at, in order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GuardTrace {
    pub acted: bool,
    pub inner: Vec<GuardTrace>,
}

impl ActionOutcome {
    pub fn passed(detail: impl Into<String>) -> Self {
        ActionOutcome { ok: true, detail: detail.into(), ..Default::default() }
    }
    pub fn failed(detail: impl Into<String>) -> Self {
        // The one place a failure's words are made, so every reader of it
        // (a try, a replay, a stored run failure) gets the same hint.
        let detail: String = detail.into();
        ActionOutcome { ok: false, detail: super::input::with_offscreen_hint(&detail), ..Default::default() }
    }
}

// The words an action's own failures are reported in, beside the ones
// `input` and `expect` name for theirs - read back by `autorun::patterns`.

/// Every harness failure starts with this: the browser, not the page.
pub const BROWSER_SILENT: &str = "the browser did not answer";
/// An action refused before it reached the page (followed by why).
pub const CANNOT_RUN: &str = "this action cannot run: ";
/// `wait_for` ran out: `waited Nms and never saw <target>`.
pub const NEVER_SAW: &str = "ms and never saw ";
/// A navigation the page did not finish in time.
pub const DID_NOT_FINISH_LOADING: &str = " did not finish loading within ";
/// A navigation the browser refused outright.
pub const WOULD_NOT_LOAD: &str = " would not load: ";
/// A navigation outside the recipe's allowed origins.
pub const ALLOWED_ORIGINS: &str = "this project's allowed origins";
/// `check_text` on a page without the words.
pub const PAGE_LACKS: &str = "page does NOT contain ";
/// `check_url` - followed by the address actually showing.
pub const URL_IS: &str = "url is ";
/// A `check_url` that names two of `contains`, `equals` and `same_as`.
pub const URL_ONE_OF: &str = "check_url takes one of \"contains\", \"equals\" or \"same_as\", not two";
/// The rule a noted name follows.
pub const NOTE_NAME_RULE: &str = "a noted name is 1 to 30 letters, digits, - or _";
/// A `remember_url` on a browser that keeps no notebook.
pub const NO_NOTEBOOK: &str = "this browser cannot note an address";

/// A `check_url` `same_as` with nothing noted under `name`.
pub fn not_noted(name: &str) -> String {
    format!(
        "no address was noted as \"{name}\" in this case: a remember_url with \"as\": \"{name}\" must come before this check"
    )
}
/// A `remember_text` on a browser that keeps no notebook.
pub const NO_TEXT_NOTEBOOK: &str = "this browser cannot note a text";

/// An `expect_text` `same_as` with nothing noted under `name`.
pub fn no_noted_text(name: &str) -> String {
    format!(
        "no text was noted as \"{name}\" in this case: a remember_text with \"as\": \"{name}\" must come before this check"
    )
}
/// What an upload's click opened instead of a file chooser.
pub const FILE_CHOOSER: &str = "file chooser";
/// Appended, in run files from before `dialogs`, when a page raised
/// dialogs during the action. Now ` (a <kind> dialog was accepted: ...)`
/// (`dialogs::accepted`); both are read back by `autorun::patterns`.
pub const DIALOG_NOTE: &str = " (the page showed ";

/// A harness failure, said plainly: the app under test did nothing wrong,
/// the browser connection did.
pub(crate) fn harness(e: CdpError) -> ActionOutcome {
    // A tab rule is the script's, not the browser's: its sentence is the
    // whole failure, and a picture can still be taken.
    if let CdpError::Tab(sentence) = e {
        return ActionOutcome::failed(sentence);
    }
    let mut out = ActionOutcome::failed(format!("{BROWSER_SILENT}: {e}"));
    out.harness = true;
    out
}

/// A wait loop's deadline ran out and not one look ever completed. Shared
/// by `expect`'s loop and `wait_for` below, so their wording can never
/// drift apart; `wait_ready` (which returns a `Blocked`, not an
/// `ActionOutcome`) builds the equivalent `Blocked::Harness` itself from
/// the same `browser_silent` wording.
pub(crate) fn harness_timeout(waited_ms: u64, target: &str) -> ActionOutcome {
    let mut out = ActionOutcome::failed(browser_silent(waited_ms, target));
    out.harness = true;
    out
}

pub(crate) fn blocked(b: Blocked) -> ActionOutcome {
    match b {
        Blocked::Page(why) => ActionOutcome::failed(why),
        Blocked::Harness(why) => {
            let mut out = ActionOutcome::failed(format!("{BROWSER_SILENT}: {why}"));
            out.harness = true;
            out
        }
    }
}

/// The same division `input::blame` draws, for the sites that produce an
/// `ActionOutcome` directly: a refusal came from the PAGE (a navigation
/// landing mid-action yields "Cannot find context with specified id"),
/// anything else is the browser connection. It matters twice over -
/// "the browser did not answer" about a browser that is alive and well is
/// simply wrong, and `harness` also suppresses the failure screenshot.
pub(crate) fn failed_by(e: CdpError) -> ActionOutcome {
    match e {
        CdpError::Protocol { message, .. } => {
            ActionOutcome::failed(format!("{}{message}", input::PAGE_REFUSED))
        }
        other => harness(other),
    }
}

/// Where an authored `navigate` may go. `None` is no restriction, which is
/// what a project with no sign-in recipe gets.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Policy {
    pub allowed_origins: Option<Vec<String>>,
    /// The runner's own action (a sign-in, a menu walk, a popup close, menu
    /// preferences), not the script's: its clicks never open the no-save
    /// window.
    pub runner_own: bool,
}

impl Policy {
    pub fn open() -> Self {
        Policy { allowed_origins: None, runner_own: false }
    }
    /// This policy for the runner's own actions.
    pub fn as_runner(&self) -> Policy {
        Policy { runner_own: true, ..self.clone() }
    }
    pub fn only(origins: Vec<String>) -> Self {
        Policy { allowed_origins: Some(origins.into_iter().map(|o| o.to_ascii_lowercase()).collect()), runner_own: false }
    }
    pub fn allows(&self, url: &str) -> bool {
        match &self.allowed_origins {
            None => true,
            Some(list) => crate::autorun::recipe::origin_of(url).is_some_and(|o| list.contains(&o)),
        }
    }
}

/// An address the browser can be sent to. `file://` is allowed on
/// purpose: the live fixture is a local file and this tab is a
/// development-only one. Which of these an authored `navigate` may
/// actually use is `Policy`'s job, not this function's.
fn is_page_url(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    u.starts_with("http://") || u.starts_with("https://") || u.starts_with("file://")
}

/// Does this start with a URI scheme (RFC 3986: a letter, then letters,
/// digits, `+`, `-` or `.`, then `:`)? Anything that does NOT is a
/// relative reference, which the page resolves at run time.
fn has_scheme(url: &str) -> bool {
    let mut chars = url.chars();
    if !chars.next().is_some_and(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    for c in chars {
        if c == ':' {
            return true;
        }
        if !(c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.') {
            return false;
        }
    }
    false
}

/// What `navigate` accepts when a script is SAVED: a page address, or a
/// relative reference like `/dashboard`. Scripts have always been able to
/// write the latter, and because saving validates every action, refusing
/// one here would refuse a whole bundle for containing a single such
/// script. Anything carrying another scheme (`javascript:`, `data:`,
/// `about:`, `chrome:`) is still refused.
fn is_navigable(url: &str) -> bool {
    let u = url.trim();
    !u.is_empty() && (is_page_url(u) || !has_scheme(u))
}

impl Action {
    /// What can be known to be wrong before a browser is involved. Run on
    /// save, so a bad script is refused where it is written, and again on
    /// execute, so nothing invalid reaches the page.
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Action::Navigate { url } if !is_navigable(url) => Err(not_an_address("navigate", url)),
            Action::Navigate { .. } => Ok(()),
            Action::UseComponent { component, .. } if component.trim().is_empty() => {
                Err("use_component names no component".to_string())
            }
            Action::UseComponent { .. } => Ok(()),
            Action::Hover { selector, within_ms } => {
                selector.validate()?;
                match within_ms {
                    Some(0) => Err(WITHIN_MS_ZERO.to_string()),
                    _ => Ok(()),
                }
            }
            Action::Scroll { selector, to, within } => {
                if selector.is_some() == to.is_some() {
                    return Err(super::scroll::NEEDS_ONE.to_string());
                }
                if within.is_some() && to.is_none() {
                    return Err(super::scroll::WITHIN_NEEDS_TO.to_string());
                }
                selector.iter().chain(within.iter()).try_for_each(Target::validate)
            }
            Action::SelectOption { selector, label, value, within_ms } => {
                selector.validate()?;
                if label.is_some() == value.is_some() {
                    return Err(SELECT_ONE_OF.to_string());
                }
                match within_ms {
                    Some(0) => Err(WITHIN_MS_ZERO.to_string()),
                    _ => Ok(()),
                }
            }
            Action::Click { selector }
            | Action::Fill { selector, .. }
            | Action::WaitFor { selector, .. }
            | Action::ExpectVisible { selector, .. }
            | Action::ExpectHidden { selector, .. }
            | Action::ExpectEnabled { selector, .. }
            | Action::ExpectDisabled { selector, .. }
            | Action::ExpectChecked { selector, .. } => selector.validate(),
            Action::ExpectNoChange { selector, region, within_ms } => {
                selector.validate()?;
                if let Some(region) = region {
                    region.validate().map_err(|why| format!("expect_no_change region: {why}"))?;
                }
                match within_ms {
                    Some(ms) if !(super::no_change::MIN_MS..=super::no_change::MAX_MS).contains(ms) => {
                        Err(super::no_change::TIME.to_string())
                    }
                    _ => Ok(()),
                }
            }
            Action::ExpectTextMoved { selector, same_as, by, .. } => {
                selector.validate()?;
                if *by == 0 {
                    return Err(BY_ZERO.to_string());
                }
                check_note_name("expect_text_moved same_as", same_as)
            }
            Action::ExpectText { selector, equals, matches, same_as, .. } => {
                selector.validate()?;
                match (equals, matches, same_as) {
                    (Some(_), None, None) => Ok(()),
                    (None, Some(p), None) => super::pattern::check_pattern("expect_text", p),
                    (None, None, Some(name)) => check_note_name("expect_text same_as", name),
                    _ => Err(TEXT_NEEDS_ONE.to_string()),
                }
            }
            Action::RememberText { selector, name } => {
                selector.validate()?;
                check_note_name("remember_text", name)
            }
            Action::ExpectCount { selector, equals, at_least, at_most, timeout_ms } => {
                selector.validate()?;
                table::row_count(*equals, *at_least, *at_most).map_err(|_| COUNT_NEEDS_ONE.to_string())?;
                // An `at_most` passes only once the count has held still
                // for `table::SETTLE_MS`: a shorter wait ends before it can.
                if at_most.is_some() && timeout_ms.is_some_and(|t| t < AT_MOST_MIN_MS) {
                    return Err(COUNT_AT_MOST_TIME.to_string());
                }
                Ok(())
            }
            Action::ExpectDatabase { sql, timeout_ms, .. } => {
                let expect = crate::autorun::db_check::try_expectation(self).unwrap_or_else(|| Err(String::new()));
                crate::autorun::db_check::validate(sql, expect, *timeout_ms)
            }
            Action::ExpectContainsText { selector, value, .. } => {
                if value.trim().is_empty() {
                    return Err("expect_contains_text has an empty value - everything contains nothing".to_string());
                }
                selector.validate()
            }
            Action::ExpectAttribute { selector, name, equals, matches, absent, .. } => {
                if name.trim().is_empty() {
                    return Err("expect_attribute has an empty name".to_string());
                }
                match (equals.is_some(), matches.is_some(), *absent) {
                    (true, false, true) => return Err(ATTRIBUTE_EQUALS_OR_ABSENT.to_string()),
                    (false, false, false) => return Err(ATTRIBUTE_NEEDS_ONE.to_string()),
                    (_, true, _) if equals.is_some() || *absent => return Err(ATTRIBUTE_ONE_OF.to_string()),
                    _ => {}
                }
                selector.validate()?;
                match matches {
                    Some(p) => super::pattern::check_pattern("expect_attribute", p),
                    None => Ok(()),
                }
            }
            Action::ExpectStyle { selector, property, equals, contains, not_equals, colour, .. } => {
                if let Some(why) = super::style::property_problem(property) {
                    return Err(why);
                }
                if [equals.is_some(), contains.is_some(), not_equals.is_some(), colour.is_some()].iter().filter(|g| **g).count() != 1 {
                    return Err(STYLE_NEEDS_ONE.to_string());
                }
                if let Some(c) = colour {
                    if super::style::family_name(c).is_none() {
                        return Err(format!("expect_style: \"{}\" is not a colour name this knows - use one of {}", c.trim(), super::style::FAMILIES.join(", ")));
                    }
                    if !super::style::colour_property(property) {
                        return Err(format!("expect_style: \"colour\" names a colour, and {} is not a colour property (color, any -color, fill or stroke)", property.trim()));
                    }
                }
                if [equals, contains, not_equals].into_iter().flatten().any(|v| super::style::names_current_colour(v)) {
                    return Err(STYLE_CURRENTCOLOR.to_string());
                }
                if contains.as_deref().is_some_and(|c| c.trim().is_empty()) {
                    return Err("expect_style has an empty contains - everything contains nothing".to_string());
                }
                selector.validate()
            }
            Action::ExpectEach { selector, min, child, attribute, visible, equals, contains, matches, not_empty, timeout_ms } => {
                selector.validate()?;
                // A string reaches only the first match: that would be a
                // list of one.
                if selector.is_legacy() {
                    return Err(EACH_SELECTOR_LEGACY.to_string());
                }
                match min {
                    Some(0) => return Err(EACH_MIN_ZERO.to_string()),
                    Some(n) if *n as usize > super::each::EACH_MAX => {
                        return Err(format!("expect_each reads at most {} items, so \"min\" cannot be {n}", super::each::EACH_MAX));
                    }
                    _ => {}
                }
                let given = [*visible, equals.is_some(), contains.is_some(), matches.is_some(), *not_empty];
                if given.iter().filter(|g| **g).count() != 1 {
                    return Err(EACH_NEEDS_ONE.to_string());
                }
                if *visible && child.is_none() {
                    return Err(EACH_VISIBLE_NEEDS_CHILD.to_string());
                }
                if *visible && attribute.is_some() {
                    return Err(EACH_VISIBLE_NO_ATTRIBUTE.to_string());
                }
                if attribute.as_deref().is_some_and(|a| a.trim().is_empty()) {
                    return Err("expect_each has an empty attribute name".to_string());
                }
                if contains.as_deref().is_some_and(|c| c.trim().is_empty()) {
                    return Err("expect_each has an empty contains - everything contains nothing".to_string());
                }
                if let Some(p) = matches {
                    super::pattern::check_pattern("expect_each", p)?;
                }
                if let Some(child) = child {
                    if child.is_legacy() {
                        return Err(EACH_CHILD_LEGACY.to_string());
                    }
                    if super::locator::has_input_placeholder(child) {
                        return Err(EACH_CHILD_INPUT.to_string());
                    }
                    child.validate().map_err(|why| format!("expect_each child: {why}"))?;
                }
                // The list passes only once it has held still, like `at_most`.
                if timeout_ms.is_some_and(|t| t < AT_MOST_MIN_MS) {
                    return Err(EACH_TIME.to_string());
                }
                Ok(())
            }
            Action::ExpectOrder { selector, texts, timeout_ms } => {
                selector.validate()?;
                if selector.is_legacy() {
                    return Err(ORDER_SELECTOR_LEGACY.to_string());
                }
                if texts.len() < super::order::TEXTS_MIN {
                    return Err(ORDER_FEW_TEXTS.to_string());
                }
                if texts.len() > super::order::TEXTS_MAX {
                    return Err(ORDER_MANY_TEXTS.to_string());
                }
                if texts.iter().any(|t| t.trim().is_empty()) {
                    return Err(ORDER_EMPTY_TEXT.to_string());
                }
                // The list passes only once it has held still, like `at_most`.
                if timeout_ms.is_some_and(|t| t < AT_MOST_MIN_MS) {
                    return Err(ORDER_TIME.to_string());
                }
                Ok(())
            }
            Action::ExpectPosition { selector, relative_to, timeout_ms, .. } => {
                selector.validate()?;
                relative_to.validate().map_err(|why| format!("expect_position relative_to: {why}"))?;
                if selector.links() == relative_to.links() {
                    return Err(POSITION_SAME.to_string());
                }
                // Both boxes must be seen at rest, which takes time.
                if timeout_ms.is_some_and(|t| t < AT_MOST_MIN_MS) {
                    return Err(POSITION_TIME.to_string());
                }
                Ok(())
            }
            Action::PageUntil { next, until, until_all, max_pages } => {
                if !(1..=PAGE_UNTIL_MAX_PAGES).contains(max_pages) {
                    return Err(PAGE_UNTIL_PAGES.to_string());
                }
                if until.is_some() == until_all.is_some() {
                    return Err(PAGE_UNTIL_ONE_OF.to_string());
                }
                match until_all.as_ref().map(Vec::len) {
                    Some(0) => return Err(PAGE_UNTIL_NONE.to_string()),
                    Some(n) if n > PAGE_UNTIL_MAX_TARGETS => return Err(PAGE_UNTIL_MANY.to_string()),
                    _ => {}
                }
                next.validate()?;
                page_goals(until, until_all)
                    .into_iter()
                    .try_for_each(|u| u.validate().map_err(|why| format!("page_until until: {why}")))
            }
            Action::CheckText { value, .. } if value.trim().is_empty() => {
                Err("check_text has an empty value".to_string())
            }
            Action::CheckUrl { contains, equals, same_as, .. } => {
                let given = usize::from(!contains.trim().is_empty())
                    + usize::from(equals.is_some())
                    + usize::from(same_as.is_some());
                if given > 1 {
                    return Err(URL_ONE_OF.to_string());
                }
                if given == 0 || equals.as_deref().is_some_and(|e| e.trim().is_empty()) {
                    return Err("check_url has an empty value".to_string());
                }
                match same_as {
                    Some(name) => check_note_name("check_url same_as", name),
                    None => Ok(()),
                }
            }
            Action::RememberUrl { name } => check_note_name("remember_url", name),
            Action::CheckText { .. } => Ok(()),
            Action::SignIn { account } if !crate::autorun::accounts::valid_key(account) => {
                Err(format!("sign_in names \"{account}\", which is not a usable account key"))
            }
            Action::SignIn { .. } => Ok(()),
            Action::Upload { file, .. } if !crate::test_files::valid_test_file_name(file) => {
                Err(format!("upload: {}", crate::test_files::bad_name(file)))
            }
            Action::Upload { selector, .. } => selector.validate(),
            Action::ExpectResponse { method, url_contains, status, timeout_ms, not_before_ms, started_within_ms, stray, .. } => {
                refuse_stray("expect_response", stray)?;
                if url_contains.trim().is_empty() {
                    return Err("expect_response needs url_contains".to_string());
                }
                // The record holds no host: a whole address could never match.
                if url_contains.contains("://") {
                    return Err("url_contains is a path fragment, not a full address".to_string());
                }
                if let Some(m) = method {
                    if !HTTP_METHODS.iter().any(|k| k.eq_ignore_ascii_case(m.trim())) {
                        return Err(format!("expect_response method \"{m}\" is not an HTTP method"));
                    }
                }
                check_status(*status)?;
                if *not_before_ms == Some(0) {
                    return Err("expect_response not_before_ms must be more than 0".to_string());
                }
                if *started_within_ms == Some(0) {
                    return Err("expect_response started_within_ms must be more than 0".to_string());
                }
                if let (Some(nb), Some(sw)) = (not_before_ms, started_within_ms) {
                    if nb >= sw {
                        return Err("expect_response not_before_ms must be less than started_within_ms".to_string());
                    }
                }
                // A request that may not start before `nb` ms cannot be waited for by a check that waits less:
                // `timeout_ms`, or the run's default wait when it gives none.
                if let Some(nb) = not_before_ms {
                    let waits = timeout_ms.map_or(crate::browser::timing::Timing::default().expect_ms, u64::from);
                    if u64::from(*nb) >= waits {
                        return Err("not_before_ms must be shorter than the time the check waits.".to_string());
                    }
                }
                Ok(())
            }
            Action::ApiRequest { path, expect, stray, .. } => {
                refuse_stray("api_request", stray)?;
                // A refusal repeats only a safe path on this site: never
                // what follows a `?` (it can be a token), never an address
                // (it names a host).
                let before = path.find(['?', '#']).map(|i| &path[..i]);
                if !crate::api_templates::is_safe_relative_path(before.unwrap_or(path)) {
                    return Err(UNSAFE_API_PATH.to_string());
                }
                // The query goes only through `query`.
                if let Some(before) = before {
                    return Err(format!(
                        "api_request path \"{before}\" must not contain ? or # - put the query in \"query\""
                    ));
                }
                check_status(expect.status)
            }
            Action::WhenVisible { .. } | Action::WhenHidden { .. } => self.check_guard(false),
            Action::RepeatWhileVisible { selector, max, except, then, settle_ms } => check_repeat(selector, *max, except, then, *settle_ms),
            Action::Reload | Action::ExpireSession | Action::ReturnToArea { .. } => Ok(()),
            Action::PressKey { key, times } => keys::check(key, *times),
            Action::ExpectRow { table, cells, exact, .. } | Action::ExpectNoRow { table, cells, exact, .. } => {
                let kind = self.kind();
                if cells.0.is_empty() {
                    return Err(format!("{kind} needs at least one cell"));
                }
                if cells.0.iter().any(|(c, _)| c.trim().is_empty()) {
                    return Err(format!("{kind} has a cell with an empty column name"));
                }
                if let Some((c, _)) = cells.0.iter().find(|(_, t)| t.trim().is_empty() && !exact) {
                    return Err(format!(
                        "{kind}: an empty text for \"{}\" holds for any cell - give the text, or set exact for an empty cell",
                        c.trim()
                    ));
                }
                table.validate()
            }
            Action::ExpectSorted { table, column, sort_as, .. } => {
                if column.trim().is_empty() {
                    return Err("expect_sorted needs a column".to_string());
                }
                if let Some(table::SortAs::Format { date }) = sort_as {
                    if !table::is_date_format(date) {
                        return Err(format!(
                            "expect_sorted: \"{date}\" is not a date format - use letters such as dd/MM/yyyy, MM/dd/yyyy, yyyy-MM-dd or d MMM yyyy"
                        ));
                    }
                }
                table.validate()
            }
            Action::ExpectRowCount { table, equals, at_least, at_most, .. } => {
                table::row_count(*equals, *at_least, *at_most)?;
                table.validate()
            }
            Action::ExpectDialog { text, contains, answer, prompt_text, within_ms } => {
                if text.is_some() && contains.is_some() {
                    return Err(dialogs::TEXT_OR_CONTAINS.to_string());
                }
                if contains.as_deref().is_some_and(|c| c.trim().is_empty()) {
                    return Err(
                        "expect_dialog has an empty contains - every message contains nothing; leave it out to take any message"
                            .to_string(),
                    );
                }
                if prompt_text.is_some() && *answer == DialogAnswer::Dismiss {
                    return Err(dialogs::PROMPT_NEEDS_ACCEPT.to_string());
                }
                match within_ms {
                    Some(0) => Err(WITHIN_MS_ZERO.to_string()),
                    Some(ms) if *ms > dialogs::DIALOG_WAIT_MAX_MS => {
                        Err(format!("expect_dialog waits at most {} ms, not {ms}", dialogs::DIALOG_WAIT_MAX_MS))
                    }
                    _ => Ok(()),
                }
            }
            Action::Drag { from, to, within_ms, .. } => {
                from.validate().map_err(|e| format!("drag from: {e}"))?;
                to.validate().map_err(|e| format!("drag to: {e}"))?;
                match within_ms {
                    Some(0) => Err(WITHIN_MS_ZERO.to_string()),
                    Some(ms) if *ms > drag::DRAG_WAIT_MAX_MS => {
                        Err(format!("drag waits at most {} ms, not {ms}", drag::DRAG_WAIT_MAX_MS))
                    }
                    _ => Ok(()),
                }
            }
            Action::ExpectFocused { selector, .. } => selector.validate(),
            Action::ExpectDownload { name, within_ms, sheet, sheet_count, headers, cells, contains_text, pdf, stray } => {
                check_download(name, within_ms, sheet, sheet_count, headers, cells, contains_text, pdf, stray)
            }
            Action::ExpectTextSeen { value, selector, .. } => {
                if value.trim().is_empty() {
                    return Err("expect_text_seen has an empty value".to_string());
                }
                selector.iter().try_for_each(Target::validate)
            }
            Action::ExpectNoMessage { within_ms } => match within_ms {
                Some(ms) if *ms > super::step_observer::MAX_NO_MESSAGE_MS => Err(format!(
                    "expect_no_message within_ms is {ms} - at most {} (it waits that long after the step's last action)",
                    super::step_observer::MAX_NO_MESSAGE_MS
                )),
                _ => Ok(()),
            },
            Action::ExpectTab { name, url_contains, within_ms } => {
                check_tab_name("expect_tab", name)?;
                if name == MAIN_TAB {
                    return Err(tab_taken(name));
                }
                if url_contains.as_deref().is_some_and(|u| u.trim().is_empty()) {
                    return Err("expect_tab has an empty url_contains - leave it out to take the new tab wherever it is".to_string());
                }
                check_tab_wait("expect_tab", within_ms)
            }
            Action::OpenTab { name, url } => {
                check_tab_name("open_tab", name)?;
                if name == MAIN_TAB {
                    return Err(tab_taken(name));
                }
                if !is_navigable(url) {
                    return Err(not_an_address("open_tab", url));
                }
                Ok(())
            }
            Action::SwitchTab { name } => check_tab_name("switch_tab", name),
            Action::CloseTab { name } => {
                check_tab_name("close_tab", name)?;
                if name == MAIN_TAB {
                    return Err(MAIN_CANNOT_CLOSE.to_string());
                }
                Ok(())
            }
            Action::ExpectTabClosed { name, within_ms } => {
                check_tab_name("expect_tab_closed", name)?;
                if name == MAIN_TAB {
                    return Err(MAIN_CANNOT_CLOSE.to_string());
                }
                check_tab_wait("expect_tab_closed", within_ms)
            }
        }
    }

    /// One of the five tab actions: the ones that still run when the
    /// current tab has closed by itself, because they do not act in it.
    pub fn is_tab_action(&self) -> bool {
        matches!(
            self,
            Action::ExpectTab { .. }
                | Action::OpenTab { .. }
                | Action::SwitchTab { .. }
                | Action::CloseTab { .. }
                | Action::ExpectTabClosed { .. }
        )
    }

    /// Is this a script's guard, `when_visible` or `when_hidden`?
    pub fn is_guard(&self) -> bool {
        matches!(self, Action::WhenVisible { .. } | Action::WhenHidden { .. })
    }

    /// A guard's parts: what it looks for, how long it waits, and its `then`.
    pub fn guard_parts(&self) -> Option<(&Target, Option<u32>, &[Action])> {
        match self {
            Action::WhenVisible { selector, within_ms, then } | Action::WhenHidden { selector, within_ms, then } => {
                Some((selector, *within_ms, then))
            }
            _ => None,
        }
    }

    /// A guard's own rules (`validate` for a `when_visible` or `when_hidden`):
    /// a wait of at most `WHEN_VISIBLE_MAX_MS`, a locator, and a `then` of
    /// `check_guarded`. `nested` when it sits in another guard's `then`.
    fn check_guard(&self, nested: bool) -> Result<(), String> {
        let kind = self.kind();
        let Some((selector, within_ms, then)) = self.guard_parts() else { return Ok(()) };
        match within_ms {
            Some(0) => return Err(WITHIN_MS_ZERO.to_string()),
            Some(ms) if ms > WHEN_VISIBLE_MAX_MS => {
                return Err(format!("{kind} waits at most {WHEN_VISIBLE_MAX_MS} ms, not {ms}"))
            }
            _ => {}
        }
        selector.validate()?;
        check_guarded(&kind, then, nested)
    }

    /// The script's own word for this action: `"click"`, `"when_visible"`.
    pub fn kind(&self) -> String {
        serde_json::to_value(self)
            .ok()
            .and_then(|v| v["kind"].as_str().map(str::to_string))
            .unwrap_or_default()
    }

    /// This action, then every action a `when_visible` or loop holds, to any
    /// depth (a loop's `then` may hold a `when_visible`) - for a rule that
    /// has to see an action wherever in a step it is written.
    pub fn each(&self) -> Vec<&Action> {
        match self {
            Action::WhenVisible { then, .. } | Action::WhenHidden { then, .. } | Action::RepeatWhileVisible { then, .. } => {
                std::iter::once(self).chain(then.iter().flat_map(Action::each)).collect()
            }
            _ => vec![self],
        }
    }

    /// Like `each`, but without the `expect_hidden` a loop's `then` holds:
    /// that is a wait for the row to go, not a check the case makes, so
    /// every rule that counts or bars checks reads this list.
    pub fn judging(&self) -> Vec<&Action> {
        match self {
            Action::RepeatWhileVisible { then, .. } => std::iter::once(self)
                .chain(then.iter().filter(|t| !matches!(t, Action::ExpectHidden { .. })).flat_map(Action::judging))
                .collect(),
            Action::WhenVisible { then, .. } | Action::WhenHidden { then, .. } => {
                std::iter::once(self).chain(then.iter().flat_map(Action::judging)).collect()
            }
            _ => vec![self],
        }
    }

    /// Every target this action points at, wherever it is written: inside a
    /// `when_visible`, both ends of a `drag`, a table action's `table`.
    /// Matched without a catch-all, so a new action kind will not compile
    /// until it is classified here.
    pub fn targets(&self) -> Vec<&Target> {
        match self {
            Action::Click { selector }
            | Action::Hover { selector, .. }
            | Action::Fill { selector, .. }
            | Action::SelectOption { selector, .. }
            | Action::WaitFor { selector, .. }
            | Action::ExpectVisible { selector, .. }
            | Action::ExpectHidden { selector, .. }
            | Action::ExpectText { selector, .. }
            | Action::ExpectTextMoved { selector, .. }
            | Action::RememberText { selector, .. }
            | Action::ExpectContainsText { selector, .. }
            | Action::ExpectCount { selector, .. }
            | Action::ExpectAttribute { selector, .. }
            | Action::ExpectStyle { selector, .. }
            | Action::ExpectEnabled { selector, .. }
            | Action::ExpectDisabled { selector, .. }
            | Action::ExpectChecked { selector, .. }
            | Action::Upload { selector, .. }
            | Action::ExpectFocused { selector, .. } => vec![selector],
            Action::ExpectEach { selector, child, .. } => std::iter::once(selector).chain(child.as_ref()).collect(),
            Action::ExpectOrder { selector, .. } => vec![selector],
            Action::Scroll { selector, within, .. } => selector.iter().chain(within.iter()).collect(),
            Action::ExpectTextSeen { selector, .. } => selector.iter().collect(),
            Action::ExpectPosition { selector, relative_to, .. } => vec![selector, relative_to],
            Action::ExpectNoChange { selector, region, .. } => std::iter::once(selector).chain(region.as_ref()).collect(),
            Action::PageUntil { next, until, until_all, .. } => std::iter::once(next).chain(page_goals(until, until_all)).collect(),
            Action::WhenVisible { selector, then, .. }
            | Action::WhenHidden { selector, then, .. }
            | Action::RepeatWhileVisible { selector, then, .. } => {
                std::iter::once(selector).chain(then.iter().flat_map(Action::targets)).collect()
            }
            Action::Drag { from, to, .. } => vec![from, to],
            Action::ExpectRow { table, .. }
            | Action::ExpectNoRow { table, .. }
            | Action::ExpectSorted { table, .. }
            | Action::ExpectRowCount { table, .. } => vec![table],
            Action::Navigate { .. }
            | Action::UseComponent { .. }
            | Action::CheckText { .. }
            | Action::CheckUrl { .. }
            | Action::RememberUrl { .. }
            | Action::SignIn { .. }
            | Action::ExpectResponse { .. }
            | Action::ApiRequest { .. }
            | Action::ExpectDatabase { .. }
            | Action::Reload
            | Action::ExpireSession
            | Action::ReturnToArea { .. }
            | Action::PressKey { .. }
            | Action::ExpectDownload { .. }
            | Action::ExpectNoMessage { .. }
            | Action::ExpectTab { .. }
            | Action::OpenTab { .. }
            | Action::SwitchTab { .. }
            | Action::CloseTab { .. }
            | Action::ExpectTabClosed { .. }
            | Action::ExpectDialog { .. } => Vec::new(),
        }
    }

    /// `targets`, to change in place: every target this action points at,
    /// in the same order.
    pub fn targets_mut(&mut self) -> Vec<&mut Target> {
        match self {
            Action::Click { selector }
            | Action::Hover { selector, .. }
            | Action::Fill { selector, .. }
            | Action::SelectOption { selector, .. }
            | Action::WaitFor { selector, .. }
            | Action::ExpectVisible { selector, .. }
            | Action::ExpectHidden { selector, .. }
            | Action::ExpectText { selector, .. }
            | Action::ExpectTextMoved { selector, .. }
            | Action::RememberText { selector, .. }
            | Action::ExpectContainsText { selector, .. }
            | Action::ExpectCount { selector, .. }
            | Action::ExpectAttribute { selector, .. }
            | Action::ExpectStyle { selector, .. }
            | Action::ExpectEnabled { selector, .. }
            | Action::ExpectDisabled { selector, .. }
            | Action::ExpectChecked { selector, .. }
            | Action::Upload { selector, .. }
            | Action::ExpectFocused { selector, .. } => vec![selector],
            Action::ExpectEach { selector, child, .. } => std::iter::once(selector).chain(child.as_mut()).collect(),
            Action::ExpectOrder { selector, .. } => vec![selector],
            Action::Scroll { selector, within, .. } => selector.iter_mut().chain(within.iter_mut()).collect(),
            Action::ExpectTextSeen { selector, .. } => selector.iter_mut().collect(),
            Action::ExpectPosition { selector, relative_to, .. } => vec![selector, relative_to],
            Action::ExpectNoChange { selector, region, .. } => std::iter::once(selector).chain(region.as_mut()).collect(),
            Action::PageUntil { next, until, until_all, .. } => {
                std::iter::once(next).chain(page_goals_mut(until, until_all)).collect()
            }
            Action::WhenVisible { selector, then, .. }
            | Action::WhenHidden { selector, then, .. }
            | Action::RepeatWhileVisible { selector, then, .. } => {
                std::iter::once(selector).chain(then.iter_mut().flat_map(Action::targets_mut)).collect()
            }
            Action::Drag { from, to, .. } => vec![from, to],
            Action::ExpectRow { table, .. }
            | Action::ExpectNoRow { table, .. }
            | Action::ExpectSorted { table, .. }
            | Action::ExpectRowCount { table, .. } => vec![table],
            Action::Navigate { .. }
            | Action::UseComponent { .. }
            | Action::CheckText { .. }
            | Action::CheckUrl { .. }
            | Action::RememberUrl { .. }
            | Action::SignIn { .. }
            | Action::ExpectResponse { .. }
            | Action::ApiRequest { .. }
            | Action::ExpectDatabase { .. }
            | Action::Reload
            | Action::ExpireSession
            | Action::ReturnToArea { .. }
            | Action::PressKey { .. }
            | Action::ExpectDownload { .. }
            | Action::ExpectNoMessage { .. }
            | Action::ExpectTab { .. }
            | Action::OpenTab { .. }
            | Action::SwitchTab { .. }
            | Action::CloseTab { .. }
            | Action::ExpectTabClosed { .. }
            | Action::ExpectDialog { .. } => Vec::new(),
        }
    }

    /// The text a `fill` types; `None` for any other action.
    pub fn typed_value(&self) -> Option<&str> {
        match self {
            Action::Fill { value, .. } => Some(value),
            _ => None,
        }
    }

    /// The area a `return_to_area` names, trimmed; `None` for any other
    /// action, and for one that names none or a blank one - both go to the
    /// case's own area, as a script's blank `area` means its default one.
    pub fn area_named(&self) -> Option<&str> {
        match self {
            Action::ReturnToArea { area } => area.as_deref().map(str::trim).filter(|a| !a.is_empty()),
            _ => None,
        }
    }

    /// Does this action JUDGE the page (rather than drive it or wait for it)?
    pub fn is_check(&self) -> bool {
        matches!(
            self,
            Action::CheckText { .. }
                | Action::CheckUrl { .. }
                | Action::ExpectVisible { .. }
                | Action::ExpectHidden { .. }
                | Action::ExpectText { .. }
                | Action::ExpectTextMoved { .. }
                | Action::ExpectContainsText { .. }
                | Action::ExpectCount { .. }
                | Action::ExpectDatabase { .. }
                | Action::ExpectAttribute { .. }
                | Action::ExpectStyle { .. }
                | Action::ExpectEnabled { .. }
                | Action::ExpectDisabled { .. }
                | Action::ExpectChecked { .. }
                | Action::ExpectNoChange { .. }
                | Action::ExpectFocused { .. }
                | Action::ExpectResponse { .. }
                | Action::ApiRequest { .. }
                | Action::ExpectDownload { .. }
                | Action::ExpectTextSeen { .. }
                | Action::ExpectNoMessage { .. }
                | Action::ExpectTab { .. }
                | Action::ExpectTabClosed { .. }
                | Action::ExpectDialog { .. }
                | Action::ExpectRow { .. }
                | Action::ExpectNoRow { .. }
                | Action::ExpectSorted { .. }
                | Action::ExpectRowCount { .. }
                | Action::ExpectEach { .. }
                | Action::ExpectOrder { .. }
                | Action::ExpectPosition { .. }
                | Action::PageUntil { .. }
        )
    }
}

/// `expect_attribute` given both `equals` and `absent: true`.
pub const ATTRIBUTE_EQUALS_OR_ABSENT: &str =
    "expect_attribute takes \"equals\" or \"absent\": true, not both - a missing attribute has no value to compare";
/// `expect_attribute` given neither.
pub const ATTRIBUTE_NEEDS_ONE: &str = "expect_attribute needs \"equals\" (the value it must have), \"matches\" (a pattern its value must match) or \"absent\": true (it must not be there)";
/// `expect_attribute` given `matches` together with `equals` or `absent`.
pub const ATTRIBUTE_ONE_OF: &str = "expect_attribute takes one of \"equals\", \"matches\" or \"absent\": true, not two";
/// `expect_each` with a selector string, which reaches only one match.
pub const EACH_SELECTOR_LEGACY: &str =
    "expect_each needs a locator object for selector, not a selector string - a string reaches only the first match, and this reads every item";
/// `expect_each` with a `timeout_ms` under `AT_MOST_MIN_MS`: the list must
/// hold still for `table::SETTLE_MS`, and be seen to.
pub const EACH_TIME: &str = "expect_each: needs at least 1500 ms to see the list hold still";
/// `expect_each` given none or several of its five checks.
pub const EACH_NEEDS_ONE: &str = "expect_each takes exactly one of \"visible\": true, \"equals\", \"contains\", \"matches\" or \"not_empty\": true";
/// `expect_each` with a `min` of 0: a list of none would pass any check.
pub const EACH_MIN_ZERO: &str = "expect_each needs \"min\" of 1 or more - a list of none would pass any check";
/// `expect_each` with `visible` and no `child`.
pub const EACH_VISIBLE_NEEDS_CHILD: &str =
    "expect_each: \"visible\": true needs a \"child\" - every item of the list is already visible";
/// `expect_each` with `visible` and an `attribute`.
pub const EACH_VISIBLE_NO_ATTRIBUTE: &str = "expect_each: \"visible\" reads no attribute - leave \"attribute\" out";
/// `expect_each` with a child written as a selector string.
pub const EACH_CHILD_LEGACY: &str =
    "expect_each's child is a locator object or a list of them, not a selector string: it is looked for inside each item";
/// `expect_each` with a child holding a component input.
pub const EACH_CHILD_INPUT: &str =
    "expect_each's child cannot hold a component input - put the input in the list's locator";
/// `expect_order` with a selector string, which reaches only one match.
pub const ORDER_SELECTOR_LEGACY: &str =
    "expect_order needs a locator object for selector, not a selector string - a string reaches only the first match, and this reads every item";
/// `expect_order` with a `timeout_ms` under `AT_MOST_MIN_MS`: the list must
/// hold still for `table::SETTLE_MS`, and be seen to.
pub const ORDER_TIME: &str = "expect_order: needs at least 1500 ms to see the list hold still";
/// `expect_order` with fewer than two texts.
pub const ORDER_FEW_TEXTS: &str = "expect_order needs at least two texts - for one, use expect_contains_text";
/// `expect_order` with more than `order::TEXTS_MAX` texts.
pub const ORDER_MANY_TEXTS: &str = "expect_order takes at most 50 texts";
/// `expect_order` with a blank text.
pub const ORDER_EMPTY_TEXT: &str = "expect_order has an empty text - everything contains nothing";
/// `expect_position` whose two locators are the same.
pub const POSITION_SAME: &str =
    "expect_position compares two elements - relative_to is the same locator as selector";
/// `expect_position` with a `timeout_ms` under `AT_MOST_MIN_MS`: both boxes
/// must hold still for `table::SETTLE_MS`, and be seen to.
pub const POSITION_TIME: &str = "expect_position: needs at least 1500 ms to see both elements at rest";
/// `expect_text` given both `equals` and `matches`, or neither.
pub const TEXT_NEEDS_ONE: &str = "expect_text takes exactly one of \"equals\" (the whole text), \"matches\" (a pattern) or \"same_as\" (a text remember_text noted)";
/// `expect_text_moved` with `by: 0`.
pub const BY_ZERO: &str = "by 0 is no move - use expect_text same_as";
/// The shortest `timeout_ms` an `expect_count` with `at_most` may have: the
/// count must hold still for `table::SETTLE_MS`, and be seen to, at the
/// slowest poll.
pub const AT_MOST_MIN_MS: u32 = 1500;
/// `expect_count` with `at_most` and a `timeout_ms` under `AT_MOST_MIN_MS`.
pub const COUNT_AT_MOST_TIME: &str = "expect_count: at_most needs at least 1500 ms to see the count hold still";
/// `expect_count` given none, or more than one, of its bounds.
pub const COUNT_NEEDS_ONE: &str = "expect_count takes one of equals, at_least or at_most";
/// `expect_style` comparing with `currentcolor`.
pub const STYLE_CURRENTCOLOR: &str = "expect_style cannot compare currentcolor: the computed value is always the actual colour - write that colour instead.";
/// `expect_style` given none, or more than one, of its comparisons.
pub const STYLE_NEEDS_ONE: &str =
    "expect_style takes exactly one of \"equals\", \"contains\", \"not_equals\" or \"colour\"";

/// What `navigate`, and `open_tab` after it, say about an address that is
/// not one a browser can be sent to.
fn not_an_address(kind: &str, url: &str) -> String {
    format!("{kind} needs an http, https or file address, not {url:?}")
}

/// The script that draws a step's box over its element: see `highlight`.
/// `this` is the element about to be touched; arguments are the colour's key
/// and the label.
pub const HIGHLIGHT_JS: &str = super::highlight::SHOW_JS;

/// `this` is the document. Argument: the words to look for.
///
/// "Anywhere on the page" includes what same-origin frames show, at any
/// depth: a page's own `innerText` stops at each iframe. A frame no one can
/// see is skipped (a hidden frame's document is not rendered, and its
/// `innerText` would hand back every word in it), and so is a frame from
/// another site, whose document cannot be read (null, or a throw).
pub const CHECK_TEXT_JS: &str = r#"function(want) {
  const needle = String(want).toLowerCase();
  const has = (doc) => {
    const hay = (doc.body ? doc.body.innerText : '') || '';
    if (hay.toLowerCase().includes(needle)) return true;
    for (const f of doc.querySelectorAll('iframe, frame')) {
      const r = f.getBoundingClientRect();
      if (!f.checkVisibility({ visibilityProperty: true }) || r.width <= 0 || r.height <= 0) continue;
      let inner = null;
      try { inner = f.contentDocument; } catch (e) { inner = null; }
      if (inner && has(inner)) return true;
    }
    return false;
  };
  return has(this);
}"#;

/// `this` is the document. Argument: the relative reference. Resolved in
/// the PAGE against its own address, with the script's value passed as an
/// argument and never concatenated into this source.
pub const RESOLVE_URL_JS: &str = r#"function(rel) { return new URL(rel, location.href).href; }"#;

/// Draw `say` over the element and pause for `timing.highlight_ms`, so a
/// watcher sees WHERE and WHAT before it happens. The box is drawn either
/// way; `highlight_ms` of 0 (the Pause before each action choice off) only
/// skips the wait. `true` when a box was drawn.
pub(crate) async fn point_and_pause<D: Driver>(
    d: &mut D,
    ready: &input::Ready,
    timing: &Timing,
    say: &Say,
) -> bool {
    point_at(d, &ready.handle, timing, say).await
}

/// `point_and_pause` for an element that is held as a bare handle.
///
/// A highlight never fails a step: when the page will not take the box (a
/// dialog holds it, the element is gone) this says so in the log, without a
/// value, draws nothing and waits for nothing. The action's own first look at
/// the page reports what is wrong with it.
pub(crate) async fn point_at<D: Driver>(d: &mut D, handle: &page::Handle, timing: &Timing, say: &Say) -> bool {
    if !matches!(highlight::show(d, handle, say, timing).await, Ok(true)) {
        crate::applog::warn("Auto Test highlight: the box could not be drawn over the element; the step goes on");
        return false;
    }
    if timing.highlight_ms > 0 {
        d.idle(Duration::from_millis(timing.highlight_ms)).await;
    }
    true
}

/// A page address as given, or a relative reference made absolute against
/// the page's own address. What comes back has to be an address a browser
/// can be sent to in its own right: `new URL("javascript:x", base)` keeps
/// that scheme, so the check is applied again to the RESULT.
async fn absolute<D: Driver>(d: &mut D, url: &str) -> Result<String, ActionOutcome> {
    if is_page_url(url) {
        return Ok(url.to_string());
    }
    let doc = page::document(d).await.map_err(failed_by)?;
    let resolved = page::call_value(d, &doc, RESOLVE_URL_JS, &[json!(url)])
        .await
        .map_err(failed_by)?;
    let resolved = resolved.as_str().unwrap_or("").to_string();
    if !is_page_url(&resolved) {
        return Err(ActionOutcome::failed(format!(
            "navigate needs an http, https or file address, not {resolved:?}"
        )));
    }
    Ok(resolved)
}

/// A script's address made absolute and checked against `policy`: where
/// a `navigate` or an `open_tab` may go, or the outcome that says why not.
async fn reachable<D: Driver>(d: &mut D, url: &str, policy: &Policy) -> Result<String, ActionOutcome> {
    let url = absolute(d, url).await?;
    if !policy.allows(&url) {
        // `origin_of` returning `None` here (rather than an origin outside
        // the list) means the address itself cannot be trusted to go
        // where it reads as - naming a made-up origin for it would be
        // worse than not naming one.
        let detail = match crate::autorun::recipe::origin_of(&url) {
            Some(origin) => format!(
                "{origin} is not one of {ALLOWED_ORIGINS} - add it to the sign-in recipe if the test really goes there"
            ),
            None => format!("this address is not one that can be checked against {ALLOWED_ORIGINS} - it does not read as a usable http, https or file address"),
        };
        return Err(ActionOutcome::failed(detail));
    }
    Ok(url)
}

async fn navigate<D: Driver>(d: &mut D, url: &str, timing: &Timing, policy: &Policy) -> ActionOutcome {
    let url = match reachable(d, url, policy).await {
        Ok(u) => u,
        Err(out) => return out,
    };
    let url = url.as_str();
    // Older lifecycle events would satisfy the wait below before this
    // page has even started.
    d.forget_events();
    let reply = match d.call("Page.navigate", json!({ "url": url })).await {
        Ok(r) => r,
        Err(e) => return failed_by(e),
    };
    if let Some(err) = reply["errorText"].as_str() {
        return ActionOutcome::failed(format!("{url}{WOULD_NOT_LOAD}{err}"));
    }
    // No loaderId means the same document (a #fragment): nothing loads.
    let Some(loader_id) = reply["loaderId"].as_str().map(str::to_string) else {
        return ActionOutcome::passed(format!("moved to {url}"));
    };
    let frame_id = reply["frameId"].as_str().map(str::to_string);
    let deadline = Instant::now() + Duration::from_millis(timing.nav_ms);
    let timed_out = || {
        ActionOutcome::failed(format!("{url}{DID_NOT_FINISH_LOADING}{}ms", timing.nav_ms))
    };
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        // The `frameId`/`loaderId` filter can only be applied here: the
        // driver hands back events by method name alone, so a lifecycle
        // event for a stale navigation or a sub-frame is still received
        // and has to be told apart from this navigation's own "load".
        let ev = match d.wait_event("Page.lifecycleEvent", remaining).await {
            Ok(ev) => ev,
            Err(CdpError::Timeout { .. }) => return timed_out(),
            Err(e) => return failed_by(e),
        };
        let is_this_navigation = ev.params["loaderId"].as_str() == Some(loader_id.as_str())
            && ev.params["name"].as_str() == Some("load")
            && frame_id.as_deref().map_or(true, |f| ev.params["frameId"].as_str() == Some(f));
        if is_this_navigation {
            return ActionOutcome::passed(format!("loaded {url}"));
        }
        if Instant::now() >= deadline {
            return timed_out();
        }
    }
}

/// The deadline is pushed down into the driver so no single protocol call
/// can outlive this wait's budget, and cleared on EVERY path out - which
/// is why the loop is a separate function rather than an early `return`
/// away from a `set_deadline(None)`.
async fn wait_for<D: Driver>(d: &mut D, target: &Target, timeout_ms: u32, timing: &Timing) -> ActionOutcome {
    let deadline = Instant::now() + Duration::from_millis(u64::from(timeout_ms));
    d.set_deadline(Some(deadline));
    let out = keep_waiting(d, target, timeout_ms, timing, deadline).await;
    d.set_deadline(None);
    out
}

async fn keep_waiting<D: Driver>(
    d: &mut D,
    target: &Target,
    timeout_ms: u32,
    timing: &Timing,
    deadline: Instant,
) -> ActionOutcome {
    // A frame the chain could not enter is the reason it never appeared, and
    // says so instead of "never saw".
    let mut frame: Option<String> = None;
    let gave_up = |frame: &Option<String>| match frame {
        Some(why) => ActionOutcome::failed(format!("waited {timeout_ms}ms: {} {why}", target.describe())),
        None => ActionOutcome::failed(format!("waited {timeout_ms}{NEVER_SAW}{}", target.describe())),
    };
    // Whether any call has actually come back - a page that is merely slow
    // to show the element is not the same failure as a browser that has
    // stopped answering, and the two must not be reported the same way.
    let mut looked = false;
    loop {
        page::release(d).await;
        match resolve_explained(d, target).await {
            Ok(found) if !found.handles.is_empty() => {
                return ActionOutcome::passed(format!("found {}", target.describe()));
            }
            Ok(found) => {
                looked = true;
                frame = found.unreachable_frame;
            }
            // The page refusing mid-navigation is the page answering, just
            // between two documents - it counts as a completed look.
            Err(e) if e.is_transient() => looked = true,
            // No new information about the page: the browser did not
            // answer THIS call. Keep going; only the deadline decides
            // whether that is the wait ending or the browser's silence.
            Err(CdpError::Timeout { .. }) => {}
            Err(e) => return harness(e),
        }
        if Instant::now() >= deadline {
            return if looked { gave_up(&frame) } else { harness_timeout(u64::from(timeout_ms), &target.describe()) };
        }
        d.idle(Duration::from_millis(timing.poll_ms)).await;
    }
}

fn wait(own: &Option<u32>, timing: &Timing) -> u64 {
    own.map(u64::from).unwrap_or(timing.expect_ms)
}

/// How long the page's requests must have been still before a click or a
/// fill (`settle`).
pub const SETTLE_QUIET: Duration = Duration::from_millis(300);
/// The longest a click or a fill waits for the page's requests to settle.
pub const SETTLE_CAP: Duration = Duration::from_secs(2);

/// Before a click or a fill: let the page's own requests settle. A button
/// can be there before its page has finished loading, and a click it takes
/// then can land on a page that is about to change under it (a run's click
/// once sent the browser home). Waits while a request the network record
/// keeps is in flight - a document, an XHR, a fetch, or one of type Other
/// or of no type (`net_record::NetQuiet`) - until none has started or
/// ended for `SETTLE_QUIET`: at most `SETTLE_CAP`, and it never fails: on a
/// page still busy at the cap the action goes ahead, as it always did. A
/// long poll (`net_record::LONG_LIVED`) and a request the page repeats to
/// the same path (`net_record::POLL_REPEAT`) never count, so a page that
/// polls does not make every action wait. Nothing is waited for while a
/// JavaScript dialog is open (`Driver::dialog_open`): the page is held by
/// it, not loading. A page with nothing in flight and nothing just ended
/// costs one light call. A driver with no network record waits for
/// nothing. How long it waited.
pub async fn settle<D: Driver>(d: &mut D, timing: &Timing) -> Duration {
    let for_a_click = SettleFor { longest: SETTLE_CAP, long_lived: LONG_LIVED, past_dialogs: false, stop: None };
    settle_within(d, timing, for_a_click).await.1
}

/// How a wait for the page's requests ended (`settle_within`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Settled {
    /// Quiet, or a driver with no network record.
    Quiet,
    /// Still busy, or still held by a dialog, when the time was up.
    Capped,
    /// A JavaScript dialog holds the page (and the wait ends on one).
    Dialog,
    /// The run's Stop was set.
    Stopped,
}

/// What one wait for the page's requests is for (`settle_within`).
#[derive(Debug, Clone, Copy)]
pub struct SettleFor<'a> {
    /// The longest the whole wait takes, dialogs included.
    pub longest: Duration,
    /// A request in flight for longer than this stops counting
    /// (`NetRecord::quiet_for`).
    pub long_lived: Duration,
    /// Wait on through a JavaScript dialog rather than end on it. The page
    /// is not quiet while one is open.
    pub past_dialogs: bool,
    /// The run's Stop, heard at every look.
    pub stop: Option<&'a AtomicBool>,
}

/// `settle` with the caller's own terms: how the wait ended, and how long it
/// was.
pub async fn settle_within<D: Driver>(d: &mut D, timing: &Timing, wanted: SettleFor<'_>) -> (Settled, Duration) {
    let SettleFor { longest, long_lived, past_dialogs, stop } = wanted;
    let began = Instant::now();
    if d.net_quiet_for(long_lived).is_none() {
        return (Settled::Quiet, Duration::ZERO);
    }
    if d.dialog_open() && !past_dialogs {
        return (Settled::Dialog, Duration::ZERO);
    }
    let cap = began + longest;
    d.set_deadline(Some(cap));
    let ended = loop {
        if stop.is_some_and(|s| s.load(Ordering::SeqCst)) {
            break Settled::Stopped;
        }
        // Carries nothing: reading its answer reads every event before it.
        let _ = d.call("Runtime.evaluate", json!({ "expression": "1", "returnByValue": true })).await;
        let held = d.dialog_open();
        if held && !past_dialogs {
            break Settled::Dialog;
        }
        let Some(q) = d.net_quiet_for(long_lived) else { break Settled::Quiet };
        let still_for = q.since_change.unwrap_or(SETTLE_QUIET);
        let now = Instant::now();
        let idle = q.in_flight == 0 && !held;
        if idle && still_for >= SETTLE_QUIET {
            break Settled::Quiet;
        }
        if now >= cap {
            break Settled::Capped;
        }
        // Nothing in flight: only the rest of the quiet time is left.
        let pause = if idle {
            SETTLE_QUIET - still_for
        } else {
            Duration::from_millis(timing.poll_ms.max(10))
        };
        d.idle(pause.min(cap - now)).await;
    };
    d.set_deadline(None);
    (ended, began.elapsed())
}

/// What `check_url` waits for the address to be.
#[derive(Debug, Clone, Copy)]
pub enum UrlWant<'a> {
    /// The address holds these words.
    Contains(&'a str),
    /// The address is exactly this (`url_equals`).
    Equals(&'a str),
    /// The address is the one noted as `name`, which was `noted`.
    SameAs { name: &'a str, noted: &'a str },
}

impl UrlWant<'_> {
    fn holds(&self, href: &str) -> bool {
        match self {
            UrlWant::Contains(c) => href.contains(c),
            UrlWant::Equals(e) => url_equals(href, e),
            UrlWant::SameAs { noted, .. } => href == *noted,
        }
    }

    /// What a failure says: the address showing, and what it was not.
    fn missed(&self, href: &str) -> String {
        match self {
            UrlWant::Contains(_) => format!("{URL_IS}{href}"),
            UrlWant::Equals(e) => format!("{URL_IS}{href}, not \"{e}\""),
            UrlWant::SameAs { name, noted } => {
                format!("{URL_IS}{href}, not the address noted as \"{name}\" ({})", path_only(noted))
            }
        }
    }
}

/// What `check_url` `equals` asks of an address, read from the trimmed
/// `want` (`url_rule`): the one rule the app and the Playwright export share.
///
/// - A full address (`scheme://host/...`) must have the same origin (scheme,
///   host lowercased, no default port), path (an empty one is `/`) and query.
/// - A path (starting with `/`) must have the same path and query as the
///   current address, whatever its origin.
/// - A fragment is compared only when `want` names one (a page that routes
///   by `#/...` can still be checked).
/// - Anything else is compared as the whole trimmed string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlRule {
    /// The origin to match, for a full address.
    pub origin: Option<String>,
    /// Path and query, `?` included when there is a query.
    pub path_query: String,
    /// The fragment to match, `#` included, when `want` names one.
    pub fragment: Option<String>,
    /// `want` was neither a full address nor a path: compare it whole.
    pub whole: bool,
}

/// An address read in parts: origin (None for a path), path, query without
/// its `?`, fragment without its `#`.
fn address_parts(address: &str) -> Option<(Option<String>, String, String, String)> {
    let address = address.trim();
    let (rest, fragment) = match address.find('#') {
        Some(i) => (&address[..i], &address[i + 1..]),
        None => (address, ""),
    };
    let (rest, query) = match rest.find('?') {
        Some(i) => (&rest[..i], &rest[i + 1..]),
        None => (rest, ""),
    };
    if let Some(i) = rest.find("://") {
        let scheme = rest[..i].to_ascii_lowercase();
        if scheme.is_empty() || !scheme.chars().all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.') {
            return None;
        }
        let after = &rest[i + 3..];
        let (authority, path) = match after.find('/') {
            Some(j) => (&after[..j], after[j..].to_string()),
            None => (after, "/".to_string()),
        };
        let mut host = authority.to_ascii_lowercase();
        let default_port = match scheme.as_str() {
            "http" => ":80",
            "https" => ":443",
            _ => "",
        };
        if !default_port.is_empty() && host.ends_with(default_port) {
            host.truncate(host.len() - default_port.len());
        }
        return Some((Some(format!("{scheme}://{host}")), path, query.to_string(), fragment.to_string()));
    }
    if rest.starts_with('/') {
        return Some((None, rest.to_string(), query.to_string(), fragment.to_string()));
    }
    None
}

fn path_and_query(path: &str, query: &str) -> String {
    if query.is_empty() {
        path.to_string()
    } else {
        format!("{path}?{query}")
    }
}

/// The rule a `check_url` `equals` of `want` applies.
pub fn url_rule(want: &str) -> UrlRule {
    let want = want.trim();
    match address_parts(want) {
        Some((origin, path, query, fragment)) => UrlRule {
            origin,
            path_query: path_and_query(&path, &query),
            fragment: (!fragment.is_empty()).then(|| format!("#{fragment}")),
            whole: false,
        },
        None => UrlRule { origin: None, path_query: want.to_string(), fragment: None, whole: true },
    }
}

impl UrlRule {
    /// The address as a page reads it once reduced to what the rule
    /// compares: origin (if any), path, query, and the fragment (if named).
    /// What the export's `expect.poll` produces from `cur.url()` is
    /// compared with exactly this.
    pub fn expected(&self) -> String {
        format!("{}{}{}", self.origin.as_deref().unwrap_or(""), self.path_query, self.fragment.as_deref().unwrap_or(""))
    }
}

/// Is the address `href` the one `want` names (`UrlRule`)? Both sides are
/// trimmed.
pub fn url_equals(href: &str, want: &str) -> bool {
    let rule = url_rule(want);
    if rule.whole {
        return href.trim() == rule.path_query;
    }
    let Some((origin, path, query, fragment)) = address_parts(href) else { return false };
    if rule.origin.is_some() && origin != rule.origin {
        return false;
    }
    if path_and_query(&path, &query) != rule.path_query {
        return false;
    }
    rule.fragment.as_ref().is_none_or(|f| *f == format!("#{fragment}"))
}

/// `check_url`: does the address hold what `want` names? Looked at again
/// until it does or time runs out, like every `expect_` check - a page still
/// redirecting is not a failure yet. The deadline is cleared on every way
/// out, each look releases what it held, a transient error counts as a
/// look, and a call the browser did not answer keeps going until the
/// deadline decides.
pub async fn check_url<D: Driver>(d: &mut D, want: UrlWant<'_>, timeout_ms: u64, poll_ms: u64) -> ActionOutcome {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    d.set_deadline(Some(deadline));
    let out = keep_checking_url(d, want, timeout_ms, poll_ms, deadline).await;
    d.set_deadline(None);
    out
}

async fn keep_checking_url<D: Driver>(
    d: &mut D,
    want: UrlWant<'_>,
    timeout_ms: u64,
    poll_ms: u64,
    deadline: Instant,
) -> ActionOutcome {
    // The address as last read; None until a look has read one. A page
    // refusing the read mid-navigation is the page answering, so it counts
    // as a look (`refused`), just not one that read an address.
    let mut last: Option<String> = None;
    let mut refused: Option<ActionOutcome> = None;
    loop {
        page::release(d).await;
        match page::eval_value(d, "location.href").await {
            Ok(v) => {
                let href = v.as_str().unwrap_or("").to_string();
                if want.holds(&href) {
                    return ActionOutcome::passed(format!("{URL_IS}{href}"));
                }
                last = Some(href);
            }
            Err(e) if e.is_transient() => refused = Some(failed_by(e)),
            Err(CdpError::Timeout { .. }) => {}
            Err(e) => return failed_by(e),
        }
        if Instant::now() >= deadline {
            return match (last, refused) {
                (Some(href), _) => ActionOutcome::failed(want.missed(&href)),
                (None, Some(why)) => why,
                (None, None) => harness_timeout(timeout_ms, "the page address"),
            };
        }
        d.idle(Duration::from_millis(poll_ms)).await;
    }
}

/// `remember_url`: note the address the page is on now as `name`.
async fn remember_url<D: Driver>(d: &mut D, name: &str) -> ActionOutcome {
    if d.noted_addresses().is_none() {
        return ActionOutcome::failed(NO_NOTEBOOK.to_string());
    }
    page::release(d).await;
    let href = match page::eval_value(d, "location.href").await {
        Ok(v) => v.as_str().unwrap_or("").to_string(),
        Err(e) => return failed_by(e),
    };
    let shown = path_only(&href);
    match d.noted_addresses() {
        Some(book) => {
            book.insert(name.to_string(), href);
            ActionOutcome::passed(format!("noted the address as \"{name}\": {shown}"))
        }
        None => ActionOutcome::failed(NO_NOTEBOOK.to_string()),
    }
}

/// `remember_text`: note the one element's text as `name`.
async fn remember_text<D: Driver>(d: &mut D, selector: &Target, name: &str, timing: &Timing) -> ActionOutcome {
    if d.noted_texts().is_none() {
        return ActionOutcome::failed(NO_TEXT_NOTEBOOK.to_string());
    }
    settle(d, timing).await;
    let cell = std::sync::Mutex::new(None);
    let out = expect::expect(d, selector, Check::Capture(&cell), timing.action_ms, timing.poll_ms).await;
    if !out.ok {
        return out;
    }
    let (text, secret) = cell.into_inner().unwrap_or_else(|e| e.into_inner()).unwrap_or_default();
    let text = if secret { format!("{}{text}", expect::NOTED_SECRET) } else { text };
    match d.noted_texts() {
        Some(book) => {
            book.insert(name.to_string(), text);
            ActionOutcome::passed(format!("noted the text of {} as \"{name}\"", selector.describe()))
        }
        None => ActionOutcome::failed(NO_TEXT_NOTEBOOK.to_string()),
    }
}

/// What an action's outcome adds when its locator found the element by the
/// text as written in the page (CSS draws it in other capitals).
fn written_note(ready: &input::Ready) -> String {
    if ready.as_written {
        format!(" ({})", expect::MATCHED_AS_WRITTEN)
    } else {
        String::new()
    }
}

/// How long a `hover` waits after the pointer lands for what it reveals (a
/// tooltip, a hover menu) to show.
pub const HOVER_SETTLE_MS: u64 = 300;

async fn hover<D: Driver>(
    d: &mut D,
    selector: &Target,
    within_ms: Option<u32>,
    timing: &Timing,
    say: &Say,
    drew: &mut bool,
) -> ActionOutcome {
    settle(d, timing).await;
    let mut own = timing.clone();
    if let Some(ms) = within_ms {
        own.action_ms = u64::from(ms);
    }
    let ready = match input::wait_ready(d, selector, false, &own).await {
        Ok(r) => r,
        Err(b) => return blocked(b),
    };
    *drew |= point_and_pause(d, &ready, timing, say).await;
    match input::hover(d, &ready).await {
        Ok(()) => {
            d.idle(Duration::from_millis(HOVER_SETTLE_MS)).await;
            ActionOutcome::passed(format!("hovered {}{}", selector.describe(), written_note(&ready)))
        }
        Err(b) => blocked(b),
    }
}

/// `run_arms`' future, boxed here. In a debug build a function's frame holds
/// a copy of every future it awaits, one per `.await`, so a big future
/// awaited at a few places puts all of them on the stack for as long as the
/// function runs. The future is made in this frame and moved to the heap
/// before the frame is left, so what the caller keeps is a pointer (the
/// chain this sits in is held by `tests/suite/stack_budget.rs`).
fn run<'a, D: Driver>(
    d: &'a mut D,
    action: &'a Action,
    timing: &'a Timing,
    policy: &'a Policy,
    drew: &'a mut bool,
) -> std::pin::Pin<Box<impl std::future::Future<Output = ActionOutcome> + 'a>> {
    Box::pin(run_arms(d, action, timing, policy, drew))
}

async fn run_arms<D: Driver>(
    d: &mut D,
    action: &Action,
    timing: &Timing,
    policy: &Policy,
    drew: &mut bool,
) -> ActionOutcome {
    match action {
        Action::Navigate { url } => navigate(d, url.trim(), timing, policy).await,
        Action::Click { selector } => {
            settle(d, timing).await;
            let ready = match input::wait_ready(d, selector, false, timing).await {
                Ok(r) => r,
                Err(b) => return blocked(b),
            };
            *drew |= point_and_pause(d, &ready, timing, &Say::of(action)).await;
            // A control named like a save opens the no-save window before
            // the click: whatever it sends in the next seconds is stopped.
            // Judged by the selector's words and by the element it found.
            let opened = if policy.runner_own { false } else { open_window_for_click(d, selector, &ready).await };
            match input::click(d, &ready).await {
                Ok(()) => ActionOutcome::passed(format!("clicked {}{}", selector.describe(), written_note(&ready))),
                Err(b) => {
                    if opened {
                        d.close_save_click_window();
                    }
                    blocked(b)
                }
            }
        }
        Action::Hover { selector, within_ms } => hover(d, selector, *within_ms, timing, &Say::of(action), drew).await,
        Action::Scroll { selector: Some(selector), .. } => {
            settle(d, timing).await;
            super::scroll::into_view(d, selector, timing).await
        }
        Action::Scroll { selector: None, to: Some(to), within } => {
            settle(d, timing).await;
            super::scroll::to_end(d, *to, within.as_ref(), timing).await
        }
        Action::Scroll { .. } => ActionOutcome::failed(super::scroll::NEEDS_ONE),
        Action::Fill { selector, value, .. } => {
            settle(d, timing).await;
            let ready = match input::wait_ready(d, selector, true, timing).await {
                Ok(r) => r,
                Err(b) => return blocked(b),
            };
            *drew |= point_and_pause(d, &ready, timing, &Say::of_in(action, policy.runner_own)).await;
            match input::fill(d, &ready, value).await {
                Ok(()) => ActionOutcome::passed(format!("filled {}{}", selector.describe(), written_note(&ready))),
                Err(b) => blocked(b),
            }
        }
        Action::SelectOption { selector, label, value, within_ms } => {
            settle(d, timing).await;
            let mut own = timing.clone();
            if let Some(ms) = within_ms {
                own.action_ms = u64::from(*ms);
            }
            let ready = match input::wait_ready(d, selector, false, &own).await {
                Ok(r) => r,
                Err(b) => return blocked(b),
            };
            *drew |= point_and_pause(d, &ready, timing, &Say::of(action)).await;
            match input::select_option(d, &ready, label.as_deref(), value.as_deref()).await {
                Ok(chosen) => ActionOutcome::passed(format!(
                    "chose \"{chosen}\" in {}{}",
                    selector.describe(),
                    written_note(&ready)
                )),
                Err(b) => blocked(b),
            }
        }
        Action::WaitFor { selector, timeout_ms } => wait_for(d, selector, *timeout_ms, timing).await,
        Action::CheckText { value, .. } => {
            let doc = match page::document(d).await {
                Ok(h) => h,
                Err(e) => return failed_by(e),
            };
            match page::call_value(d, &doc, CHECK_TEXT_JS, &[json!(value)]).await {
                Ok(v) if v.as_bool().unwrap_or(false) => {
                    ActionOutcome::passed(format!("page contains {value}"))
                }
                Ok(_) => ActionOutcome::failed(format!("{PAGE_LACKS}{value}")),
                Err(e) => failed_by(e),
            }
        }
        Action::CheckUrl { contains, equals, same_as, timeout_ms } => {
            let within = wait(timeout_ms, timing);
            if let Some(want) = equals {
                return check_url(d, UrlWant::Equals(want), within, timing.poll_ms).await;
            }
            if let Some(name) = same_as {
                let noted = d.noted_addresses().and_then(|book| book.get(name).cloned());
                return match noted {
                    Some(noted) => {
                        check_url(d, UrlWant::SameAs { name, noted: &noted }, within, timing.poll_ms).await
                    }
                    None => ActionOutcome::failed(not_noted(name)),
                };
            }
            check_url(d, UrlWant::Contains(contains), within, timing.poll_ms).await
        }
        Action::RememberUrl { name } => remember_url(d, name).await,
        Action::ExpectVisible { selector, timeout_ms } => {
            expect::expect(d, selector, Check::Visible, wait(timeout_ms, timing), timing.poll_ms).await
        }
        Action::ExpectHidden { selector, timeout_ms } => {
            expect::expect(d, selector, Check::Hidden, wait(timeout_ms, timing), timing.poll_ms).await
        }
        Action::RememberText { selector, name } => remember_text(d, selector, name, timing).await,
        Action::ExpectTextMoved { selector, same_as, by, timeout_ms } => {
            let noted = match d.noted_texts().and_then(|book| book.get(same_as).cloned()) {
                Some(t) => t,
                None => return ActionOutcome::failed(no_noted_text(same_as)),
            };
            let check = Check::SameText { name: same_as, noted: &noted, by: Some(*by) };
            expect::expect(d, selector, check, wait(timeout_ms, timing), timing.poll_ms).await
        }
        Action::ExpectText { selector, equals, matches, same_as, timeout_ms, .. } => {
            // `validate` holds the three to exactly one.
            let re;
            let noted;
            let check = match (equals, matches, same_as) {
                (Some(equals), _, _) => Check::Text(equals),
                (_, _, Some(name)) => {
                    noted = match d.noted_texts().and_then(|book| book.get(name).cloned()) {
                        Some(t) => t,
                        None => return ActionOutcome::failed(no_noted_text(name)),
                    };
                    Check::SameText { name, noted: &noted, by: None }
                }
                (_, Some(p), _) => {
                    re = match super::pattern::compiled(p) {
                        Ok(re) => re,
                        Err(why) => return ActionOutcome::failed(why),
                    };
                    Check::TextMatches { pattern: p, re: &re }
                }
                _ => return ActionOutcome::failed(TEXT_NEEDS_ONE),
            };
            expect::expect(d, selector, check, wait(timeout_ms, timing), timing.poll_ms).await
        }
        Action::ExpectContainsText { selector, value, timeout_ms, .. } => {
            expect::expect(d, selector, Check::ContainsText(value), wait(timeout_ms, timing), timing.poll_ms).await
        }
        Action::ExpectCount { selector, equals, at_least, at_most, timeout_ms } => {
            let check = match table::row_count(*equals, *at_least, *at_most) {
                Ok(table::RowCount::Equals(n)) => Check::Count(n),
                Ok(bound) => Check::CountBound(bound),
                Err(_) => return ActionOutcome::failed(COUNT_NEEDS_ONE),
            };
            expect::expect(d, selector, check, wait(timeout_ms, timing), timing.poll_ms).await
        }
        Action::ExpectAttribute { selector, name, equals, matches, timeout_ms, .. } => {
            // `validate` holds `equals`, `matches` and `absent` to exactly one.
            let re;
            let check = match (equals, matches) {
                (Some(equals), _) => Check::Attribute { name, equals },
                (_, Some(p)) => {
                    re = match super::pattern::compiled(p) {
                        Ok(re) => re,
                        Err(why) => return ActionOutcome::failed(why),
                    };
                    Check::AttributeMatches { name, pattern: p, re: &re }
                }
                _ => Check::NoAttribute { name },
            };
            expect::expect(d, selector, check, wait(timeout_ms, timing), timing.poll_ms).await
        }
        Action::ExpectStyle { selector, property, equals, contains, not_equals, colour, timeout_ms } => {
            // `validate` holds the four to exactly one.
            let want = match (equals, contains, not_equals, colour) {
                (Some(w), ..) => super::style::Want::Equals(w),
                (_, Some(w), ..) => super::style::Want::Contains(w),
                (_, _, Some(w), _) => super::style::Want::NotEquals(w),
                (_, _, _, Some(w)) => super::style::Want::Colour(w),
                _ => return ActionOutcome::failed(STYLE_NEEDS_ONE),
            };
            let check = Check::Style { property: property.trim(), want };
            expect::expect(d, selector, check, wait(timeout_ms, timing), timing.poll_ms).await
        }
        Action::ExpectEnabled { selector, timeout_ms } => {
            expect::expect(d, selector, Check::Enabled, wait(timeout_ms, timing), timing.poll_ms).await
        }
        Action::ExpectDisabled { selector, timeout_ms } => {
            expect::expect(d, selector, Check::Disabled, wait(timeout_ms, timing), timing.poll_ms).await
        }
        Action::ExpectChecked { selector, checked, timeout_ms } => {
            expect::expect(d, selector, Check::Checked(*checked), wait(timeout_ms, timing), timing.poll_ms).await
        }
        Action::ExpectNoChange { selector, region, within_ms } => {
            super::no_change::expect_no_change(d, selector, region.as_ref(), *within_ms, timing, drew).await
        }
        // The runner intercepts `sign_in` before it ever reaches this
        // executor (it alone has the tester's accounts and the project's
        // recipe). Reaching here means a caller forgot to.
        Action::SignIn { .. } => ActionOutcome::failed("sign_in is carried out by the runner"),
        // The same for `upload`: only the runner knows the project, and so
        // where its Test files are. It calls `upload_in` with the path.
        Action::Upload { .. } => ActionOutcome::failed("upload is carried out by the runner"),
        // The runner holds the network record and runs the page's own
        // requests; this driver has neither.
        Action::ExpectResponse { .. } => ActionOutcome::failed("expect_response is carried out by the runner"),
        Action::ApiRequest { .. } => ActionOutcome::failed("api_request is carried out by the runner"),
        Action::ExpectDatabase { .. } => ActionOutcome::failed("expect_database is carried out by the runner"),
        // Its `then` may hold an `upload`, which only the runner can place.
        Action::WhenVisible { .. } => ActionOutcome::failed("when_visible is carried out by the runner"),
        Action::WhenHidden { .. } => ActionOutcome::failed("when_hidden is carried out by the runner"),
        Action::RepeatWhileVisible { .. } => ActionOutcome::failed("repeat_while_visible is carried out by the runner"),
        Action::UseComponent { .. } => ActionOutcome::failed("components are expanded before they run"),
        Action::Reload => reload(d, timing).await,
        Action::ExpireSession => expire_session(d).await,
        Action::PressKey { key, times } => {
            // Enter or Space can submit a form or press a focused Finish:
            // the window opens for it, as for a click on a save.
            if !policy.runner_own && super::save_guard::key_submits(key) && d.guard_words().is_some() {
                d.open_save_click_window();
            }
            press_key(d, key, times.unwrap_or(1), timing).await
        }
        Action::ExpectRow { table, cells, exact, timeout_ms } => {
            let check = table::TableCheck::Row { cells: &cells.0, exact: *exact };
            table::expect_table(d, table, check, wait(timeout_ms, timing), timing.poll_ms).await
        }
        Action::ExpectNoRow { table, cells, exact, timeout_ms } => {
            let check = table::TableCheck::NoRow { cells: &cells.0, exact: *exact };
            table::expect_table(d, table, check, wait(timeout_ms, timing), timing.poll_ms).await
        }
        Action::ExpectSorted { table, column, order, sort_as, timeout_ms } => {
            let text = table::SortAs::Kind(table::SortKind::Text);
            let check = table::TableCheck::Sorted { column, order: *order, sort_as: sort_as.as_ref().unwrap_or(&text) };
            table::expect_table(d, table, check, wait(timeout_ms, timing), timing.poll_ms).await
        }
        Action::ExpectEach { selector, min, child, attribute, visible, equals, contains, matches, not_empty, timeout_ms } => {
            // `validate` holds the five to exactly one.
            let re;
            let want = match (visible, equals, contains, matches, not_empty) {
                (true, ..) => each::EachWant::Visible,
                (_, Some(w), ..) => each::EachWant::Equals(w),
                (_, _, Some(w), ..) => each::EachWant::Contains(w),
                (_, _, _, Some(p), _) => {
                    re = match super::pattern::compiled(p) {
                        Ok(re) => re,
                        Err(why) => return ActionOutcome::failed(why),
                    };
                    each::EachWant::Matches { pattern: p, re: &re }
                }
                (_, _, _, _, true) => each::EachWant::NotEmpty,
                _ => return ActionOutcome::failed(EACH_NEEDS_ONE),
            };
            let check = Check::Each { min: min.unwrap_or(1), child: child.as_ref(), attribute: attribute.as_deref(), want };
            expect::expect(d, selector, check, wait(timeout_ms, timing), timing.poll_ms).await
        }
        Action::ExpectOrder { selector, texts, timeout_ms } => {
            // `validate` holds the texts to two or more.
            if texts.len() < super::order::TEXTS_MIN {
                return ActionOutcome::failed(ORDER_FEW_TEXTS);
            }
            expect::expect(d, selector, Check::Order(texts), wait(timeout_ms, timing), timing.poll_ms).await
        }
        Action::ExpectPosition { selector, relative_to, relation, timeout_ms } => {
            let check = Check::Position { relative_to, relation: *relation };
            expect::expect(d, selector, check, wait(timeout_ms, timing), timing.poll_ms).await
        }
        Action::PageUntil { next, until, until_all, max_pages } => {
            super::page_until::page_until(d, next, &page_goals(until, until_all), *max_pages, timing, drew).await
        }
        Action::ExpectRowCount { table, equals, at_least, at_most, timeout_ms } => match table::row_count(*equals, *at_least, *at_most) {
            Ok(want) => table::expect_table(d, table, table::TableCheck::Count(want), wait(timeout_ms, timing), timing.poll_ms).await,
            Err(why) => ActionOutcome::failed(why),
        },
        // Run on its own (a try, a recipe), it arms itself: it can only
        // catch a dialog that opens from now on.
        Action::ExpectDialog { .. } => {
            let Some(want) = expectation(action) else {
                return ActionOutcome::failed("expect_dialog could not be read");
            };
            let plan = dialogs::plan_of(STANDALONE_DIALOG, want.answer, &want.prompt_text.map(str::to_string));
            if let Some(book) = d.dialog_book() {
                book.take_seen();
                book.arm(vec![plan]);
            }
            let out = dialogs::judge(d, STANDALONE_DIALOG, &want, timing).await;
            if let Some(book) = d.dialog_book() {
                book.disarm();
            }
            out
        }
        Action::Drag { from, to, position, within_ms } => {
            let within = within_ms.unwrap_or(drag::DRAG_WAIT_MS);
            drag::drag(d, from, to, position.unwrap_or_default(), within, timing, drew).await
        }
        Action::ExpectFocused { selector, timeout_ms } => {
            expect::expect(d, selector, Check::Focused, wait(timeout_ms, timing), timing.poll_ms).await
        }
        // Only the runner knows the case's area and the recipe's home.
        Action::ReturnToArea { .. } => ActionOutcome::failed("return_to_area is carried out by the runner"),
        // Only the runner knows where the step began, and so which
        // download is the step's.
        Action::ExpectDownload { .. } => ActionOutcome::failed("expect_download is carried out by the runner"),
        Action::ExpectTextSeen { .. } => ActionOutcome::failed("expect_text_seen is carried out by the runner"),
        Action::ExpectNoMessage { .. } => ActionOutcome::failed("expect_no_message is carried out by the runner"),
        Action::ExpectTab { name, url_contains, within_ms } => {
            let within = Duration::from_millis(u64::from(within_ms.unwrap_or(TAB_WAIT_MS)));
            match d.expect_tab(name, url_contains.as_deref().map(str::trim), within).await {
                Ok(address) => ActionOutcome::passed(format!("a new tab opened at {}; it is called \"{name}\"", path_only(&address))),
                Err(e) => failed_by(e),
            }
        }
        Action::OpenTab { name, url } => open_tab(d, name, url.trim(), timing, policy).await,
        Action::SwitchTab { name } => match d.switch_tab(name).await {
            Ok(()) => ActionOutcome::passed(format!("switched to the \"{name}\" tab")),
            Err(e) => failed_by(e),
        },
        Action::CloseTab { name } => match d.close_tab(name).await {
            Ok(true) => ActionOutcome::passed(format!("closed the \"{name}\" tab; {MAIN_TAB} is the current tab now")),
            Ok(false) => ActionOutcome::passed(format!("closed the \"{name}\" tab")),
            Err(e) => failed_by(e),
        },
        Action::ExpectTabClosed { name, within_ms } => {
            let within = Duration::from_millis(u64::from(within_ms.unwrap_or(TAB_WAIT_MS)));
            match d.expect_tab_closed(name, within).await {
                Ok(()) => ActionOutcome::passed(format!("the \"{name}\" tab closed")),
                Err(e) => failed_by(e),
            }
        }
    }
}

/// `open_tab`: the address is made absolute in the tab the step is in and
/// held to `navigate`'s rules first, so a refused one opens nothing. Then a
/// blank tab is opened and set up (guarded first in a no-save case), made
/// current, and sent there the way `navigate` sends a page.
async fn open_tab<D: Driver>(d: &mut D, name: &str, url: &str, timing: &Timing, policy: &Policy) -> ActionOutcome {
    let url = match reachable(d, url, policy).await {
        Ok(u) => u,
        Err(out) => return out,
    };
    if let Err(e) = d.open_tab(name).await {
        return failed_by(e);
    }
    let loaded = navigate(d, &url, timing, policy).await;
    if !loaded.ok {
        return loaded;
    }
    ActionOutcome::passed(format!("opened the \"{name}\" tab at {}", path_only(&url)))
}

/// What a reload that never finished loading says, after the address.
pub const RELOAD_DID_NOT_FINISH: &str = " did not finish loading after the reload within ";

/// `reload`: the main frame loaded afresh, as F5 does. Lifecycle events are
/// matched to the MAIN frame only - a sub-frame's "load" is not the page's -
/// and older ones are forgotten first, so the wait is for this reload's own.
/// A "Leave site?" prompt the reload raises is answered by the driver and
/// shown in the outcome like any other dialog.
async fn reload<D: Driver>(d: &mut D, timing: &Timing) -> ActionOutcome {
    let before = page::eval_value(d, "location.href").await.ok();
    let before = before.as_ref().and_then(|v| v.as_str()).unwrap_or("the page").to_string();
    let tree = match d.call("Page.getFrameTree", json!({})).await {
        Ok(t) => t,
        Err(e) => return failed_by(e),
    };
    let main = tree["frameTree"]["frame"]["id"].as_str().map(str::to_string);
    d.forget_events();
    if let Err(e) = d.call("Page.reload", json!({ "ignoreCache": false })).await {
        return failed_by(e);
    }
    let deadline = Instant::now() + Duration::from_millis(timing.nav_ms);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let ev = match d.wait_event("Page.lifecycleEvent", remaining).await {
            Ok(ev) => ev,
            Err(CdpError::Timeout { .. }) => {
                return ActionOutcome::failed(format!("{before}{RELOAD_DID_NOT_FINISH}{}ms", timing.nav_ms))
            }
            Err(e) => return failed_by(e),
        };
        let is_main = main.as_deref().map_or(true, |m| ev.params["frameId"].as_str() == Some(m));
        if is_main && ev.params["name"].as_str() == Some("load") {
            break;
        }
        if Instant::now() >= deadline {
            return ActionOutcome::failed(format!("{before}{RELOAD_DID_NOT_FINISH}{}ms", timing.nav_ms));
        }
    }
    // Where it landed, which may not be where it was: a page that sends a
    // reload home says so here, and the script's next action follows on.
    let after = page::eval_value(d, "location.href").await.ok();
    match after.as_ref().and_then(|v| v.as_str()) {
        Some(now) if now != before => ActionOutcome::passed(format!("reloaded {before}; the page is now {now}")),
        _ => ActionOutcome::passed(format!("reloaded {before}")),
    }
}

/// `this` is the document. Where the focus is, in words: the deepest
/// focused element, followed into same-origin frames and open shadow roots,
/// as its tag, id and accessible-ish name. Empty when nothing but the page
/// itself has it. Only for a person to read - never matched against.
pub const FOCUS_NOW_JS: &str = r#"function() {
  let doc = this, a = doc.activeElement;
  for (;;) {
    if (a && a.shadowRoot && a.shadowRoot.activeElement) { a = a.shadowRoot.activeElement; continue; }
    let inner = null;
    if (a && (a.tagName === 'IFRAME' || a.tagName === 'FRAME')) { try { inner = a.contentDocument; } catch (e) { inner = null; } }
    if (inner && inner.activeElement) { doc = inner; a = inner.activeElement; continue; }
    break;
  }
  if (!a || a === doc.body || a === doc.documentElement) return '';
  const words = (a.getAttribute('aria-label') || a.innerText || a.value || '').replace(/\s+/g, ' ').trim().slice(0, 60);
  return a.tagName.toLowerCase() + (a.id ? '#' + a.id : '') + (words ? ' "' + words + '"' : '');
}"#;

/// The focus, said for an outcome: `the focus is on button "Save"`.
pub(crate) async fn focus_now<D: Driver>(d: &mut D) -> String {
    let doc = match page::document(d).await {
        Ok(h) => h,
        Err(_) => return "the focus could not be read".to_string(),
    };
    match page::call_value(d, &doc, FOCUS_NOW_JS, &[]).await {
        Ok(v) => match v.as_str() {
            Some(s) if !s.is_empty() => format!("the focus is on {s}"),
            _ => "nothing on the page has the focus".to_string(),
        },
        Err(_) => "the focus could not be read".to_string(),
    }
}

/// `press_key`: the combination down and up (`keys`), `times` times, sent
/// to the page as a keyboard sends it, so its default does what a person's
/// would - Tab moves the focus, Enter submits, Space presses a button. Says
/// where the focus went after.
/// Open the save-click window when this click is on a control named like a
/// save: by the selector's words, else by what the found element says of
/// itself. True when it opened.
async fn open_window_for_click<D: Driver>(d: &mut D, selector: &Target, ready: &input::Ready) -> bool {
    let Some(words) = d.guard_words() else { return false };
    let mut opens = super::save_guard::click_saves(selector, &words);
    if !opens {
        const ELEMENT_WORDS_JS: &str = "function(){const out=[];const c=this.closest?this.closest('button,a,[role=button],input[type=submit],input[type=button]'):null;for(const n of [this,c]){if(!n)continue;out.push(String(n.innerText||n.textContent||'').slice(0,200),String(n.value||'').slice(0,200),String((n.getAttribute&&n.getAttribute('aria-label'))||'').slice(0,200),String(n.title||'').slice(0,200));}return out;}";
        if let Ok(v) = page::call_value(d, &ready.handle, ELEMENT_WORDS_JS, &[]).await {
            let texts: Vec<String> = v.as_array().into_iter().flatten().filter_map(|t| t.as_str().map(str::to_string)).collect();
            opens = super::save_guard::element_saves(&texts, &words);
        }
    }
    if opens {
        d.open_save_click_window();
    }
    opens
}

async fn press_key<D: Driver>(d: &mut D, key: &str, times: u8, timing: &Timing) -> ActionOutcome {
    let combo = match keys::parse(key) {
        Ok(c) => c,
        Err(why) => return ActionOutcome::failed(why),
    };
    for _ in 0..times {
        if let Err(e) = combo.press(d).await {
            return failed_by(e);
        }
    }
    // A moment for the page to move the focus before saying where it is.
    d.idle(Duration::from_millis(timing.poll_ms.min(200))).await;
    let pressed = if times > 1 { format!("{} {times} times", combo.name()) } else { combo.name() };
    ActionOutcome::passed(format!("pressed {pressed}; {}", focus_now(d).await))
}

/// What `expire_session` says when the site has no cookies to drop.
pub const NO_SESSION_TO_END: &str =
    "there was no session to end: the browser holds no cookies for this site - is anyone signed in?";

/// `expire_session`: every cookie the browser would send to the current
/// page's address, dropped - session and sign-in cookies included, HttpOnly
/// ones too (the protocol sees them; the page could not). Only the count is
/// said, never a cookie's name or value: a cookie is a credential.
async fn expire_session<D: Driver>(d: &mut D) -> ActionOutcome {
    let href = match page::eval_value(d, "location.href").await {
        Ok(v) => v.as_str().unwrap_or("").to_string(),
        Err(e) => return failed_by(e),
    };
    if !is_page_url(&href) || href.starts_with("file:") {
        return ActionOutcome::failed(format!("expire_session needs a page from a website, not {href:?}"));
    }
    let site = crate::autorun::recipe::origin_of(&href).unwrap_or_else(|| "this site".to_string());
    let reply = match d.call("Network.getCookies", json!({ "urls": [href] })).await {
        Ok(r) => r,
        Err(e) => return failed_by(e),
    };
    let cookies = reply["cookies"].as_array().cloned().unwrap_or_default();
    if cookies.is_empty() {
        return ActionOutcome::failed(NO_SESSION_TO_END);
    }
    for c in &cookies {
        let params = json!({
            "name": c["name"],
            "domain": c["domain"],
            "path": c["path"],
        });
        if let Err(e) = d.call("Network.deleteCookies", params).await {
            return failed_by(e);
        }
    }
    ActionOutcome::passed(format!(
        "ended the session: dropped {} cookie(s) for {site} - the site sees no session from its next request",
        cookies.len()
    ))
}

/// The least a `when_visible` waits, whatever its `within_ms` says. One
/// protocol call may take `cdp::MIN_CALL_TIMEOUT` (250 ms) even at the edge
/// of a budget, so a shorter wait on a slow page could end before a single
/// look had completed - which reads as the browser having stopped
/// answering, a harness failure, for a page that was only slow.
pub const WHEN_VISIBLE_FLOOR_MS: u32 = 500;

/// Did `target` become visible within `within_ms` (never less than
/// `WHEN_VISIBLE_FLOOR_MS`)? The look the sign-in recipe's `when_visible`
/// takes for its prompt; it never moves the page. Any visible match
/// counts, two or more included: the guarded actions then run and an
/// ambiguous click says "matched N" itself. `Err` is the browser failing
/// to answer, as the outcome to report.
pub async fn shows_up<D: Driver>(
    d: &mut D,
    target: &Target,
    within_ms: u32,
    timing: &Timing,
) -> Result<bool, ActionOutcome> {
    shows_up_as(d, target, within_ms, timing, Check::Shown).await
}

/// `shows_up` for a script's `when_visible` guard: shown the way the
/// click that follows needs it (`Check::ShownToClick`), so a match left in
/// the page outside the visible part of it is not shown and the guard is
/// skipped, where its click would wait out its time and fail the step.
pub async fn shows_up_to_click<D: Driver>(
    d: &mut D,
    target: &Target,
    within_ms: u32,
    timing: &Timing,
) -> Result<bool, ActionOutcome> {
    shows_up_as(d, target, within_ms, timing, Check::ShownToClick).await
}

/// For a script's `when_hidden`: did ANY element match `target` at some
/// point in the window (`Check::Present`)? An element that is there but
/// hidden or off-window still counts as there, so the guard only acts when
/// the page held nothing of the kind for the whole wait. A frame the chain
/// could not enter is not "absent": Auto Test could not look, so that fails
/// the step (`Err`) rather than acting or skipping.
pub async fn is_on_page_within<D: Driver>(
    d: &mut D,
    target: &Target,
    within_ms: u32,
    timing: &Timing,
) -> Result<bool, ActionOutcome> {
    let wait = u64::from(within_ms.max(WHEN_VISIBLE_FLOOR_MS));
    let seen = expect::expect(d, target, Check::Present, wait, timing.poll_ms).await;
    if seen.harness || (!seen.ok && seen.detail.contains(super::locator::FRAME_UNREACHABLE)) {
        return Err(seen);
    }
    Ok(seen.ok)
}

async fn shows_up_as<D: Driver>(
    d: &mut D,
    target: &Target,
    within_ms: u32,
    timing: &Timing,
    check: Check<'_>,
) -> Result<bool, ActionOutcome> {
    let wait = u64::from(within_ms.max(WHEN_VISIBLE_FLOOR_MS));
    let seen = expect::expect(d, target, check, wait, timing.poll_ms).await;
    if seen.harness {
        return Err(seen);
    }
    Ok(seen.ok)
}

/// Is `target` showing right now? One look, no waiting - how the prompts a
/// signed-in page may show are watched together (`autorun::signin`), and
/// how a sign-in prompt is checked once the login form is already up.
/// `Ok(None)` is a look the browser did not finish in time: no answer
/// either way, for the caller's own deadline to weigh. `Err` is the
/// browser failing outright, as the outcome to report. A page that
/// refused mid-navigation is between two documents: not showing.
pub async fn shown_now<D: Driver>(d: &mut D, target: &Target) -> Result<Option<bool>, ActionOutcome> {
    page::release(d).await;
    match expect::look(d, target, &Check::Shown).await {
        Ok(found) => Ok(Some(found.is_ok())),
        Err(e) if e.is_transient() => Ok(Some(false)),
        Err(CdpError::Timeout { .. }) => Ok(None),
        Err(e) => Err(harness(e)),
    }
}

/// `this` is the element. Is it a file input, and may it be used?
pub const FILE_INPUT_JS: &str = r#"function() {
  return {
    file: this instanceof HTMLInputElement && this.type === 'file',
    disabled: !!this.disabled || !!this.closest('fieldset[disabled]'),
  };
}"#;

/// What `upload` says when a click opened no file chooser.
pub fn no_chooser(target: &str) -> String {
    format!(
        "clicking {target} did not open a {FILE_CHOOSER} - point upload at the page's file input or the button that opens it"
    )
}

/// Puts the file at `file` into the page through `selector`, and says so
/// with `shown` (the file's name and size, as the person reads them):
/// `uploaded "cv.pdf" (12.0 KB) to <target>`.
///
/// The ONE element the selector names is found first, by the same rules a
/// click or a fill finds theirs (the only match, waited for up to
/// `action_ms`). A file input gets the file directly
/// (`DOM.setFileInputFiles`, which raises the input's own `input` and
/// `change` events). Anything else - the button a page draws over its
/// hidden input - is clicked the way `click` clicks, with the browser told
/// to hand the file chooser to this driver rather than show it
/// (`Page.setInterceptFileChooserDialog`); the chooser's input then gets
/// the file. That interception is switched off again on every way out.
///
/// The caller has already checked the file exists and is within the cap,
/// before anything here touches the page. The dialogs a page raised are
/// reported the way `execute_in` reports them.
pub async fn upload_in<D: Driver>(
    d: &mut D,
    selector: &Target,
    file: &std::path::Path,
    shown: &str,
    timing: &Timing,
) -> ActionOutcome {
    let path = std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf()).to_string_lossy().into_owned();
    let mut drew = false;
    let mut out = upload(d, selector, &path, shown, timing, &mut drew).await;
    if drew {
        highlight::conclude(d, timing, out.ok).await;
    }
    append_dialogs(d, &mut out);
    out
}

async fn upload<D: Driver>(
    d: &mut D,
    selector: &Target,
    path: &str,
    shown: &str,
    timing: &Timing,
    drew: &mut bool,
) -> ActionOutcome {
    let handle = match find_one(d, selector, timing).await {
        Ok(h) => h,
        Err(out) => return out,
    };
    let say = Say::new(highlight::Kind::Type, highlight::upload_label(path));
    let kind = match page::call_value(d, &handle, FILE_INPUT_JS, &[]).await {
        Ok(v) => v,
        Err(e) => return failed_by(e),
    };
    let done = || ActionOutcome::passed(format!("uploaded {shown} to {}", selector.describe()));
    if kind["file"].as_bool() != Some(true) {
        let (result, switched_off) = through_chooser(d, selector, path, timing, &say, drew).await;
        let mut out = match result {
            Ok(()) => done(),
            Err(out) => out,
        };
        if !switched_off {
            out.detail.push_str(CHOOSER_STILL_HELD);
        }
        return out;
    }
    if kind["disabled"].as_bool() == Some(true) {
        return ActionOutcome::failed(format!("{} {}", selector.describe(), input::DISABLED));
    }
    *drew |= point_at(d, &handle, timing, &say).await;
    let backend = match page::backend_id(d, &handle).await {
        Ok(id) => id,
        Err(e) => return failed_by(e),
    };
    match d.call("DOM.setFileInputFiles", json!({ "files": [path], "backendNodeId": backend })).await {
        Ok(_) => done(),
        Err(e) => failed_by(e),
    }
}

/// Added to an upload's outcome when the browser would not stop
/// intercepting file choosers afterwards.
pub const CHOOSER_STILL_HELD: &str =
    " (the browser did not confirm it stopped holding back file choosers - if a file chooser does not open, close the browser and open it again)";

/// Clicks `selector` with the file chooser intercepted, and gives the
/// chooser's input the file. Interception is switched off again whatever
/// happened in between - a page left intercepting would swallow the
/// person's own next chooser. The second value is whether switching it off
/// worked; a failure is logged.
async fn through_chooser<D: Driver>(
    d: &mut D,
    selector: &Target,
    path: &str,
    timing: &Timing,
    say: &Say,
    drew: &mut bool,
) -> (Result<(), ActionOutcome>, bool) {
    let out = match d.call("Page.setInterceptFileChooserDialog", json!({ "enabled": true })).await {
        // Switched off below anyway: a browser that refused may still have
        // switched it on.
        Err(e) => Err(failed_by(e)),
        Ok(_) => choose(d, selector, path, timing, say, drew).await,
    };
    let switched_off = match d.call("Page.setInterceptFileChooserDialog", json!({ "enabled": false })).await {
        Ok(_) => true,
        Err(e) => {
            crate::applog::warn(format!("upload: file chooser interception could not be switched off: {e}"));
            false
        }
    };
    (out, switched_off)
}

async fn choose<D: Driver>(
    d: &mut D,
    selector: &Target,
    path: &str,
    timing: &Timing,
    say: &Say,
    drew: &mut bool,
) -> Result<(), ActionOutcome> {
    let ready = input::wait_ready(d, selector, false, timing).await.map_err(blocked)?;
    *drew |= point_and_pause(d, &ready, timing, say).await;
    // A chooser event left over from an earlier upload must not stand in
    // for the one this click opens.
    d.forget_events();
    input::click(d, &ready).await.map_err(blocked)?;
    let ev = match d.wait_event("Page.fileChooserOpened", Duration::from_millis(timing.action_ms)).await {
        Ok(ev) => ev,
        Err(CdpError::Timeout { .. }) => return Err(ActionOutcome::failed(no_chooser(&selector.describe()))),
        Err(e) => return Err(failed_by(e)),
    };
    let Some(backend) = ev.params["backendNodeId"].as_i64() else {
        return Err(ActionOutcome::failed(format!(
            "clicking {} opened a {FILE_CHOOSER} the browser did not tie to a file input - point upload at the page's file input",
            selector.describe()
        )));
    };
    d.call("DOM.setFileInputFiles", json!({ "files": [path], "backendNodeId": backend }))
        .await
        .map_err(failed_by)?;
    Ok(())
}

/// The one element `target` names, waited for up to `action_ms` the way
/// `wait_ready` waits for its element - but not for it to be usable, since
/// a file input is set rather than clicked. Several matches are refused
/// as a click refuses them (a legacy string selector takes the first). The
/// deadline is cleared on every way out.
async fn find_one<D: Driver>(d: &mut D, target: &Target, timing: &Timing) -> Result<page::Handle, ActionOutcome> {
    let deadline = Instant::now() + Duration::from_millis(timing.action_ms);
    d.set_deadline(Some(deadline));
    let out = keep_finding(d, target, timing, deadline).await;
    d.set_deadline(None);
    out
}

async fn keep_finding<D: Driver>(
    d: &mut D,
    target: &Target,
    timing: &Timing,
    deadline: Instant,
) -> Result<page::Handle, ActionOutcome> {
    let mut looked = false;
    let mut last = input::STILL_LOOKING.to_string();
    loop {
        page::release(d).await;
        match resolve_explained(d, target).await {
            Ok(r) if r.handles.len() == 1 || (!r.handles.is_empty() && target.is_legacy()) => {
                return Ok(r.handles.into_iter().next().expect("checked non-empty"));
            }
            Ok(r) => {
                looked = true;
                last = if !r.handles.is_empty() {
                    input::matched_many(r.handles.len())
                } else {
                    r.unreachable_frame.unwrap_or_else(|| input::NOT_FOUND.to_string())
                };
            }
            Err(e) if e.is_transient() => {
                looked = true;
                last = e.to_string();
            }
            Err(CdpError::Timeout { .. }) => {}
            Err(e) => return Err(harness(e)),
        }
        if Instant::now() >= deadline {
            return Err(if looked {
                ActionOutcome::failed(format!("waited {}ms: {} {last}", timing.action_ms, target.describe()))
            } else {
                harness_timeout(timing.action_ms, &target.describe())
            });
        }
        d.idle(Duration::from_millis(timing.poll_ms)).await;
    }
}

/// The id an `expect_dialog` run on its own arms itself under.
const STANDALONE_DIALOG: u32 = u32::MAX;

/// What an `expect_dialog` checks, or `None` for any other action.
pub fn expectation(action: &Action) -> Option<dialogs::Expectation<'_>> {
    match action {
        Action::ExpectDialog { text, contains, answer, prompt_text, within_ms } => Some(dialogs::Expectation {
            text: text.as_deref(),
            contains: contains.as_deref(),
            answer: *answer,
            prompt_text: prompt_text.as_deref(),
            within_ms: within_ms.unwrap_or(dialogs::DIALOG_WAIT_MS),
        }),
        _ => None,
    }
}

/// A dialog nobody expected, accepted while this action ran, is said on
/// it: ` (a confirm dialog was accepted: "Leave?")`. One raised BETWEEN two
/// actions is reported with the NEXT one: the client only reads frames off
/// the socket while a call is in flight, so nothing is noticed until
/// something asks again. (Run files from before said
/// ` (the page showed confirm: Leave? and it was accepted)` - `DIALOG_NOTE`.)
fn append_dialogs<D: Driver>(d: &mut D, out: &mut ActionOutcome) {
    let dialogs = d.take_dialogs();
    if !dialogs.is_empty() {
        let said: Vec<String> = dialogs
            .iter()
            .map(|s| match s.split_once(": ") {
                Some((kind, message)) => dialogs::accepted(kind, message),
                None => dialogs::accepted("dialog", s),
            })
            .collect();
        out.detail.push_str(&format!(" ({})", said.join("; ")));
    }
}

/// An action that acts in the current tab, when that tab has closed by
/// itself: `there is no tab <name>`, at once. The tab actions still run.
pub fn in_missing_tab<D: Driver>(d: &D, action: &Action) -> Option<ActionOutcome> {
    if action.is_tab_action() {
        return None;
    }
    d.missing_tab().map(|name| ActionOutcome::failed(no_tab(&name)))
}

/// Run one action with the standard waits.
pub async fn execute<D: Driver>(d: &mut D, action: &Action) -> ActionOutcome {
    execute_with(d, action, &Timing::default()).await
}

pub async fn execute_with<D: Driver>(d: &mut D, action: &Action, timing: &Timing) -> ActionOutcome {
    execute_in(d, action, timing, &Policy::open()).await
}

pub async fn execute_in<D: Driver>(
    d: &mut D,
    action: &Action,
    timing: &Timing,
    policy: &Policy,
) -> ActionOutcome {
    if let Err(why) = action.validate() {
        return ActionOutcome::failed(format!("{CANNOT_RUN}{why}"));
    }
    if let Some(gone) = in_missing_tab(d, action) {
        return gone;
    }
    let mut drew = false;
    let mut out = hide_compared_text(action, run(d, action, timing, policy, &mut drew).await);
    if drew {
        highlight::conclude(d, timing, out.ok).await;
    } else if !highlight::draws_before(action) {
        highlight::after_check(d, action, out.ok, timing).await;
    }
    append_dialogs(d, &mut out);
    out
}
