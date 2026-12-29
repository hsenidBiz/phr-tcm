//! From a fresh browser to a signed-in one, for one account.
//!
//! A saved session first, because it costs one navigation; the recipe when
//! there is none or the application no longer accepts it. Whatever
//! happens, no text that leaves here contains the password.

use super::accounts::{find_account, Account};
use super::recipe::{for_account, load_effective_recipe, ClosePopup, RecipeStep, SignInRecipe, WhenVisible};
use super::signin_inspect::visible_password_fields;
use super::sessions::{forget_session, load_fresh_session, now_ms, save_session};
use super::timing::{FRESH_LOGIN_WINDOW_MS, HOME_PROMPT_WINDOW_MS, PROMPT_WINDOW_MS};
use crate::browser::actions::{
    execute_in, harness_timeout, shown_now, shows_up, Action, ActionOutcome, Policy, WHEN_VISIBLE_FLOOR_MS,
};
use crate::browser::cdp::{CdpError, Driver};
use crate::browser::expect::{expect, Check};
use crate::browser::input::{COVERED_BY, MOVED_BEFORE_CLICK, STILL_MOVING};
use crate::browser::locator::Target;
use crate::browser::session;
use crate::browser::timing::Timing;
use std::path::Path;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct SignInOutcome {
    pub ok: bool,
    pub detail: String,
    /// True when no form was touched: the saved session was still good.
    pub used_saved_session: bool,
    pub steps: Vec<ActionOutcome>,
    /// The error messages closed for the case the watched pane is running,
    /// set by the command (`CaseRecord::closed_errors`).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub closed_errors: super::closed_errors::ClosedErrors,
    /// True when this failed because the browser connection did, not the
    /// page - `run_step` (via `as_action_outcome`) must not then ask a
    /// browser that is not answering for a failure screenshot. Same
    /// meaning as `ActionOutcome.harness`. Process-internal only: never
    /// crosses the IPC boundary and never lands in a saved run file.
    #[serde(skip)]
    #[specta(skip)]
    pub harness: bool,
    /// The run's Stop ended this sign-in, set where the sign-in hears it.
    /// Process-internal like `harness`.
    #[serde(skip)]
    #[specta(skip)]
    pub stopped: bool,
    /// The optional (`when_visible`) steps whose element DID show up, by
    /// description - `button "Continue here"` is PeoplesHR taking the
    /// account's session over from wherever else it was signed in.
    /// Process-internal like `harness`.
    #[serde(skip)]
    #[specta(skip)]
    pub appeared: Vec<String>,
    /// The path the page was on when the sign-in ended (`save_guard::path_of`:
    /// never the host or the query), when the browser said. Process-internal
    /// like `harness`: the words that matter are in `detail`.
    #[serde(skip)]
    #[specta(skip)]
    pub landed: Option<String>,
    /// The site gave the password back: the marker never came and the login
    /// form is still showing, which is what a wrong password looks like (a
    /// slow site, a stopped step and a browser that died do not leave it).
    /// Process-internal like `harness`.
    #[serde(skip)]
    #[specta(skip)]
    pub wrong_password: bool,
}

pub fn redact(text: &str, account: &Account) -> String {
    if account.password.is_empty() {
        text.to_string()
    } else {
        text.replace(&account.password, "(hidden)")
    }
}

/// The recipe as it runs in the active environment, and the account, or
/// the sentence that says what to add.
pub fn prepare(root: &Path, org: &str, project: &str, account_key: &str) -> Result<(SignInRecipe, Account), String> {
    let recipe = load_effective_recipe(root, org, project)?;
    let account = find_account(root, account_key)?.ok_or_else(|| {
        format!("there is no account \"{account_key}\" on this machine - add it in Auto Test, Accounts")
    })?;
    Ok((recipe, account))
}

struct Run<'a> {
    /// `None` only for `run_after_sign_in`: those steps hold no login.
    account: Option<&'a Account>,
    steps: Vec<ActionOutcome>,
    appeared: Vec<String>,
    landed: Option<String>,
    /// The run's Stop ended it (`SignInOutcome::stopped`).
    stopped: bool,
    /// The recipe's pop-ups, set while `after_sign_in` runs: a prompt's
    /// click there may close an error message, which is then counted.
    popups: &'a [ClosePopup],
}

impl Run<'_> {
    fn hide(&self, text: &str) -> String {
        match self.account {
            Some(a) => redact(text, a),
            None => text.to_string(),
        }
    }
    fn keep(&mut self, mut out: ActionOutcome) -> bool {
        out.detail = self.hide(&out.detail);
        let ok = out.ok;
        self.steps.push(out);
        ok
    }
    fn done(self, ok: bool, detail: String, used_saved_session: bool, harness: bool) -> SignInOutcome {
        SignInOutcome {
            closed_errors: Default::default(),
            ok,
            detail: self.hide(&detail),
            used_saved_session,
            steps: self.steps,
            harness,
            appeared: self.appeared,
            landed: self.landed,
            stopped: self.stopped,
            wrong_password: false,
        }
    }
}

/// What a failed `session::clear` means, in words - not just "the browser
/// did not answer". `clear` runs `Network.clearBrowserCookies` first, then
/// `Storage.clearDataForOrigin` per origin, so a failure anywhere in it can
/// leave some, or all, of the previous account's state still live: the
/// person has to be told to open a fresh browser rather than trust this one.
fn clear_failed(e: CdpError) -> String {
    format!(
        "the browser did not answer while the last sign-in was being cleared, so someone may still be signed in in that window - open a fresh browser before going on: {e}"
    )
}

/// Why the application refused the session a page was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionRefusal {
    /// PeoplesHR's "Cookie has been tampered. Reason [EMPUSERID] dont match
    /// current context user." error page (`SecureCookieModule`): the
    /// browser holds one person's sign-in and another person's PeoplesHR
    /// cookie, or the server's context for the user has moved on.
    Tampered,
    /// A page answered 400 with nothing in it: the application refused the
    /// request before reading it, as it does for a session it no longer
    /// knows.
    EmptyBadRequest,
    /// A save was answered 419 or 440: the session had expired.
    Expired,
}

impl SessionRefusal {
    /// The refusal in words, for the application log.
    pub fn words(self) -> &'static str {
        match self {
            SessionRefusal::Tampered => "the session was tampered with",
            SessionRefusal::EmptyBadRequest => "an empty Bad Request",
            SessionRefusal::Expired => "the session had expired",
        }
    }
}

/// What the application log calls a browser when the caller did not say
/// which one it is (`sign_in_in`).
pub const UNNAMED_BROWSER: &str = "an Auto Test browser";

/// The application log's line for a session the application refused, in
/// `browser`: the account (by key, never a login), the refusal in words and
/// the saved session's age in minutes, when one was on file. No cookie, no
/// address.
pub fn session_refused_line(browser: &str, key: &str, refusal: SessionRefusal, age_minutes: Option<u64>) -> String {
    let age = match age_minutes {
        Some(m) => format!("the saved session was {m} min old"),
        None => "no saved session was on file".to_string(),
    };
    format!("the application refused the session for {key} in {browser} ({}; {age})", refusal.words())
}

/// An expression this app wrote, with no input in it: `tampered` for the
/// PeoplesHR error page, `empty400` for an empty 400 page, else empty. It
/// hands back a word, never the page's text.
///
/// The error page is ASP.NET's own: its title is the message, and its body
/// says "Server Error in '/hr' Application." above it. Either the title
/// holding "Cookie has been tampered", or the body holding both that phrase
/// and "Server Error in", counts - a page that only mentions the phrase
/// does not. The top document is read, then each same-origin frame (an
/// error page loaded into one); a frame of another origin cannot be read
/// and says nothing.
pub const SESSION_REFUSED_JS: &str = r#"(() => {
  const PHRASE = 'Cookie has been tampered';
  const tampered = (doc) => {
    try {
      const t = (doc.body && doc.body.innerText) || '';
      return (doc.title || '').includes(PHRASE) || (t.includes(PHRASE) && t.includes('Server Error in'));
    } catch (e) { return false; }
  };
  try {
    if (tampered(document)) return 'tampered';
    for (const f of Array.from(document.querySelectorAll('iframe, frame'))) {
      let inner = null;
      try { inner = f.contentDocument; } catch (e) { inner = null; }
      if (inner && tampered(inner)) return 'tampered';
    }
    const t = (document.body && document.body.innerText) || '';
    const nav = (performance.getEntriesByType('navigation') || [])[0];
    if (nav && nav.responseStatus === 400 && t.trim() === '') return 'empty400';
    return '';
  } catch (e) { return ''; }
})()"#;

/// Does the page say the application no longer accepts the session it was
/// given (`SessionRefusal`)? A page that cannot be read says nothing.
pub async fn session_refused<D: Driver>(d: &mut D) -> Option<SessionRefusal> {
    match crate::browser::page::eval_value(d, SESSION_REFUSED_JS).await.ok()?.as_str()? {
        "tampered" => Some(SessionRefusal::Tampered),
        "empty400" => Some(SessionRefusal::EmptyBadRequest),
        _ => None,
    }
}

/// The longest look `already_signed_in` takes for the recipe's signed-in
/// marker: a page that is signed in already shows it, and one that does not
/// is signed in as it always was.
pub const SIGNED_IN_LOOK_MS: u64 = 2_000;

/// Is the browser `d`, signed in as `signed_in_as` (the account key its
/// session holds; `None` when nobody is, as after a setup made way), already
/// signed in as `wanted`, so a replay may skip the sign-in? Only when it is
/// that same account, the page does not say the application refused the
/// session (`session_refused`), and the recipe's signed-in marker shows
/// within a short look (`SIGNED_IN_LOOK_MS`, never longer than
/// `timing.expect_ms`). Nothing is loaded, cleared or clicked: the browser
/// is only looked at, and not at all for another account. A browser that
/// does not answer is not signed in.
pub async fn already_signed_in<D: Driver>(
    d: &mut D,
    recipe: &SignInRecipe,
    signed_in_as: Option<&str>,
    wanted: &str,
    timing: &Timing,
) -> bool {
    already_signed_in_why(d, recipe, signed_in_as, wanted, timing, timing.expect_ms.min(SIGNED_IN_LOOK_MS)).await.is_ok()
}

/// `already_signed_in`, saying why not (`NotSignedIn`), and looking for the
/// marker for `look_ms` at most.
pub async fn already_signed_in_why<D: Driver>(
    d: &mut D,
    recipe: &SignInRecipe,
    signed_in_as: Option<&str>,
    wanted: &str,
    timing: &Timing,
    look_ms: u64,
) -> Result<(), super::replay_to::NotSignedIn> {
    use super::replay_to::NotSignedIn;
    match signed_in_as {
        None => return Err(NotSignedIn::NoAccount),
        Some(a) if a != wanted => return Err(NotSignedIn::OtherAccount),
        Some(_) => {}
    }
    if session_refused(d).await.is_some() {
        return Err(NotSignedIn::SessionRefused);
    }
    let seen = expect(d, &recipe.signed_in, recipe.signed_in_check(), look_ms, timing.poll_ms).await.ok;
    if seen {
        // Signed in, on the application's own page.
        d.confirm_capture_site();
        Ok(())
    } else {
        Err(NotSignedIn::MarkerNotShown(look_ms))
    }
}

/// Said when the application refused an account's session again after a
/// fresh sign-in. Names the account by its key, never its login.
pub fn session_refused_again(account_key: &str) -> String {
    format!(
        "the application refused the session for account \"{account_key}\" again after a fresh sign-in (\"Cookie has been tampered\": the sign-in and the application's own cookie name different users) - sign that account out wherever else it is signed in, then run again"
    )
}

/// Whether a captured session is complete enough to save. The site gives
/// no reliable way to read the signed-in user off the page (the recipe
/// names only a signed-in marker, and the header's name is the person's,
/// not the account key), so completeness is judged by what the sign-in
/// leaves behind: some cookie at all, and the PeoplesHR pair whole - its
/// sign-in cookie (`.ASPXAUTH`) and its own cookie (`ehrm85`, which carries
/// the user the server checks the sign-in against) both there, or neither
/// (a site that uses neither). One without the other is a sign-in caught
/// halfway, which every restore would then meet as "Cookie has been
/// tampered". Only names are looked at, never values.
///
/// The pair rule is PeoplesHR's own: a site that sets `.ASPXAUTH` but never
/// `ehrm85` is never saved by it, and signs in through its form every time.
/// That costs time, never a wrong session, and is accepted.
pub fn session_complete(s: &crate::browser::session::SavedSession) -> bool {
    let has = |name: &str| s.cookies.iter().any(|c| c["name"].as_str() == Some(name));
    !s.cookies.is_empty() && has(".ASPXAUTH") == has("ehrm85")
}

/// How `sign_in`'s words begin when the start address would not open.
pub const PAGE_DID_NOT_OPEN: &str = "the sign-in page did not open: ";
/// How long a cold site's first sign-in page is waited for in all: every
/// try, wait and load counted.
pub const FIRST_PAGE_BUDGET_MS: u64 = 120_000;
/// The wait before the second, third and fourth try of the first page.
pub const FIRST_PAGE_WAITS_MS: [u64; 3] = [5_000, 15_000, 30_000];
/// What the failure says when the first page never opened in that time and
/// the browser kept answering: the site's doing, not the browser's.
pub const SITE_SLOW_TO_START: &str = "the site is slow to start - its sign-in page did not open within about 2 minutes";
/// Logged for each wait-and-try-again of the first page (no address).
pub const FIRST_PAGE_RETRY: &str = "the sign-in page did not open; waiting and opening it again (the site may be slow to start)";
/// How long the browser is given to answer `1` before a failed first page
/// is put down to the site.
const BROWSER_ANSWER_MS: u64 = 2_000;
/// What a page that timed out on its load says.
const NAVIGATE_TIMEOUT: &str = "did not answer Page.navigate";
/// Chrome's prefix for a request that failed at the network level.
const NET_ERR: &str = "net::ERR_";
/// How often the wait for a slow site looks for a Stop.
const STOP_SLICE: Duration = Duration::from_millis(50);
/// What the sign-in says when a Stop ended it while the first page was
/// waited for.
pub const SIGN_IN_STOPPED: &str = "the run was stopped while the sign-in page was being waited for";

/// The wait before the next try of the sign-in's first page, or `None` when
/// it is not to be tried again: the browser stopped answering, the failure
/// is not the load timing out or failing at the network level (`net::ERR_`,
/// which a cold VPN or a waking site gives too), the tries are used up, or
/// the wait and one more load would pass the budget. `nav_ms` is how long
/// one load is given.
pub fn slow_start_wait(tries_so_far: u32, elapsed_ms: u64, detail: &str, browser_answers: bool, nav_ms: u64) -> Option<u64> {
    if !browser_answers || tries_so_far == 0 {
        return None;
    }
    if !detail.contains(NAVIGATE_TIMEOUT) && !detail.contains(NET_ERR) {
        return None;
    }
    let wait = *FIRST_PAGE_WAITS_MS.get(tries_so_far as usize - 1)?;
    (elapsed_ms.saturating_add(wait).saturating_add(nav_ms) <= FIRST_PAGE_BUDGET_MS).then_some(wait)
}

/// `detail` with every address in it cut to its path.
fn without_addresses(detail: &str) -> String {
    detail
        .split(' ')
        .map(|w| {
            if w.starts_with("http://") || w.starts_with("https://") {
                crate::browser::save_guard::path_of(w)
            } else {
                w.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether a sign-in's words say the site was slow to start.
pub fn is_site_slow(detail: &str) -> bool {
    detail.contains(SITE_SLOW_TO_START)
}
/// What `sign_in`'s words hold when the sign-in worked and `after_sign_in`
/// did not.
pub const AFTER_SIGN_IN_STOPPED: &str = ", but after_sign_in step ";
/// How `sign_in`'s words begin when the steps ran and the marker never
/// showed.
pub const MARKER_NEVER_APPEARED: &str = "the recipe ran, but ";
/// Logged when the signed-in marker did not show after the sign-in's steps,
/// the login form is gone from the page (the site took it and moved on) and
/// the sign-in's address was opened once more: a site that is slow to come
/// up. The form is never sent again, and the page is never reloaded - a
/// reload of the page a form was posted to posts it again.
pub const COLD_SITE_RETRY: &str =
    "the signed-in marker did not show and the login form is gone; opened the sign-in address once more (a slow site)";

/// How `sign_in`'s words begin when the site sent the account to its
/// password reset page (`SignInRecipe::password_reset`) instead of home: its
/// own failure, not a signed-in marker that never appeared. The words go on
/// with where the browser ended, by path.
pub const PASSWORD_EXPIRED: &str = "password expired - the site sent the account to its password reset page";

/// How `sign_in`'s words begin when the app tried to reset the expired
/// password (`Environment::reset_expired_passwords`) and the reset did not
/// go through. The short reason follows. The stored password is unchanged.
pub const PASSWORD_RESET_FAILED: &str = "password expired - the reset did not go through: ";

/// How the stop begins when the site may have taken a new password that no
/// sign-in has proved: the old one stays stored and the new one is held.
pub const PASSWORD_RESET_MAYBE: &str = "password expired - the reset may have gone through: ";

/// Did a sign-in stop because a reset may have gone through but is not
/// proved? The held password is the one the site may expect.
pub fn is_reset_unconfirmed(detail: &str) -> bool {
    detail.starts_with(PASSWORD_RESET_MAYBE)
}

/// The rest of that stop.
const PENDING_WORDS: &str = "the site may now expect the other test password; check it in Accounts";

/// What the plain "password expired" stop adds: the way to let the app reset
/// it. Names the switch, never a password.
pub const RESET_SWITCH_HINT: &str = "to let the app reset it, mark the environment as a test environment and turn on Reset expired passwords in the Environments dialog";

/// The same hint while the app's Basic mode is on: the switch is hidden and
/// always on, so only the test-environment mark is the person's to give.
pub const RESET_SWITCH_HINT_SIMPLE: &str = "to let the app reset it, mark the environment as a test environment in the Environments dialog";

/// The hint that fits the app's mode.
pub fn reset_switch_hint(app_simple: bool) -> &'static str {
    if app_simple {
        RESET_SWITCH_HINT_SIMPLE
    } else {
        RESET_SWITCH_HINT
    }
}

/// Whether the app's own Basic mode is on now.
fn app_simple_now() -> bool {
    crate::app_settings::current().app_simple_mode == Some(true)
}

/// The new passwords a reset tries: the backlog's own, simple ones. Two, so
/// that the site's rule that a new password is not the last one can always
/// be met by the other.
pub const RESET_PASSWORDS: [&str; 2] = ["Abc@123", "Test@1234"];

/// The first of `RESET_PASSWORDS` that is neither the account's current
/// password nor one the site already refused; `None` when none is left.
pub fn next_password(current: &str, refused: &[String]) -> Option<&'static str> {
    RESET_PASSWORDS.iter().copied().find(|p| *p != current && !refused.iter().any(|r| r == p))
}

/// The sign-in ended on a page with two or more password fields that the
/// recipe's `password_reset` does not describe: a change-password page.
pub const CHANGE_PASSWORD_UNKNOWN: &str = "password expired - the site showed a change-password page this sign-in does not describe";

/// Did a sign-in fail as `PASSWORD_EXPIRED` (or as a reset of it that did not
/// go through, or as a change-password page the recipe does not describe)?
/// Read from where the words start, never searched for: a page can say
/// anything.
pub fn is_password_expired(detail: &str) -> bool {
    detail.starts_with(PASSWORD_EXPIRED) || detail.starts_with(PASSWORD_RESET_FAILED) || detail.starts_with(CHANGE_PASSWORD_UNKNOWN)
}

/// The longest page title `landing_words` says.
const TITLE_MAX: usize = 80;

/// Where the browser ended, in words: the path only (never the host, the
/// query or a session token in the path: `save_guard::path_of`), and the
/// page's title when it has one, trimmed to `TITLE_MAX` characters - on
/// PeoplesHR both sides of the site share their paths, so the title is what
/// tells a home from the other.
pub fn landing_words(current_url: &str, title: Option<&str>) -> String {
    let mut words = format!("the browser ended on {}", crate::browser::save_guard::path_of(current_url));
    let title = title.map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
    if !title.is_empty() {
        let cut: String = title.chars().take(TITLE_MAX).collect();
        words.push_str(&format!(" (page title: {cut})"));
    }
    words
}

/// Where a page stands, for a walk that stopped: `stopped at <path> (page
/// title: <title>)`, the path with no host or query and the title trimmed
/// as `landing_words` trims it.
pub fn stopped_at_words(current_url: &str, title: Option<&str>) -> String {
    let landing = landing_words(current_url, title);
    format!("stopped at {}", landing.trim_start_matches("the browser ended on "))
}

/// Where the browser stands now, in `stopped_at_words`; `None` when it does
/// not say.
pub async fn where_it_stands<D: Driver>(d: &mut D) -> Option<String> {
    let href = page_address(d).await?;
    let title = crate::browser::page::eval_value(d, "document.title").await.ok().and_then(|v| v.as_str().map(str::to_string));
    Some(stopped_at_words(&href, title.as_deref()))
}

/// The page the browser stands on now when it is one of the app's own
/// (`origins`): what a sign-in that just finished landed on, kept in memory
/// for a reset to go back to (`Held::note_landing`). None for any other
/// origin or a browser that does not say.
pub async fn landing_page<D: Driver>(d: &mut D, origins: &[String]) -> Option<String> {
    let href = page_address(d).await?;
    let origin = super::recipe::origin_of(&href)?;
    // Kept whole, query and fragment too: an app routed by them lands
    // somewhere else without them. The address is held in memory and never
    // said; a page that will not open again is dropped by the reset.
    origins.contains(&origin).then_some(href)
}

/// The address the page is on now, if the browser says.
async fn page_address<D: Driver>(d: &mut D) -> Option<String> {
    let v = crate::browser::page::eval_value(d, "location.href").await.ok()?;
    v.as_str().filter(|s| !s.is_empty()).map(str::to_string)
}

impl Run<'_> {
    /// Notes where the page is (its path) and, with `title`, says it in
    /// words; `None` when the browser did not say.
    async fn land<D: Driver>(&mut self, d: &mut D, title: bool) -> Option<String> {
        let href = page_address(d).await?;
        self.landed = Some(crate::browser::save_guard::path_of(&href));
        let name = if title {
            crate::browser::page::eval_value(d, "document.title").await.ok().and_then(|v| v.as_str().map(str::to_string))
        } else {
            None
        };
        Some(landing_words(&href, name.as_deref()))
    }

    /// The sign-in ended on a change-password page the recipe does not
    /// describe (`CHANGE_PASSWORD_UNKNOWN`), with where the browser is.
    async fn change_password_unknown<D: Driver>(self, d: &mut D, hint: bool) -> SignInOutcome {
        self.ended_on(d, hint, CHANGE_PASSWORD_UNKNOWN).await
    }

    /// The sign-in ended on the site's password reset page.
    async fn password_expired<D: Driver>(self, d: &mut D, hint: bool) -> SignInOutcome {
        self.ended_on(d, hint, PASSWORD_EXPIRED).await
    }

    /// An expired-password stop: `prefix`, where the browser is, and with
    /// `hint` the way to let the app reset it.
    async fn ended_on<D: Driver>(mut self, d: &mut D, hint: bool, prefix: &str) -> SignInOutcome {
        let mut said = match self.land(d, true).await {
            Some(w) => format!("{prefix} - {w}"),
            None => prefix.to_string(),
        };
        if hint {
            said.push_str(&format!(" - {}", reset_switch_hint(app_simple_now())));
        }
        self.done(false, said, false, false)
    }
}

/// The reset page's words: the recipe's, or the built-in one for a recipe
/// recorded without one. Its fields the recipe leaves out are the built-in
/// ones.
pub(crate) fn reset_page(recipe: &SignInRecipe) -> Option<super::recipe::PasswordResetPage> {
    let page = match &recipe.password_reset {
        Some(page) => page.clone(),
        None => super::recipe::builtin_recipe().password_reset?,
    };
    Some(with_builtin_fields(page))
}

/// `page` with the built-in new password field, confirmation field and
/// submit button filled in wherever it names none: PeoplesHR's own
/// `#txtNewPassword`, `#txtConfirmPassword` and the submit input
/// `#btnsubmit` - never `#btnreset`, which clears the form.
pub(crate) fn with_builtin_fields(mut page: super::recipe::PasswordResetPage) -> super::recipe::PasswordResetPage {
    let css = |c: &str| -> Option<Target> { serde_json::from_value(serde_json::json!({ "css": c })).ok() };
    page.new = page.new.or_else(|| css("#txtNewPassword"));
    page.confirm = page.confirm.or_else(|| css("#txtConfirmPassword"));
    page.submit = page.submit.or_else(|| css("#btnsubmit"));
    page
}

/// The environment the app may reset an expired password in: the active
/// one, when it is marked a test environment AND "Reset expired passwords"
/// is on (or the app's Basic mode, which keeps it on without changing the
/// saved switch). Its id. `None` anywhere else - and when the environments cannot be
/// read, which is never a reason to change a password.
fn reset_environment(root: &Path) -> Option<String> {
    reset_environment_with(root, app_simple_now())
}

/// `reset_environment` with the app's Basic mode given.
pub fn reset_environment_with(root: &Path, app_simple: bool) -> Option<String> {
    let env = crate::environments::read_active(root).ok().flatten()?;
    (env.test_environment && (env.reset_expired_passwords || app_simple)).then_some(env.id)
}

/// May the app reset an expired password in the active environment now.
pub fn reset_enabled(root: &Path) -> bool {
    reset_environment(root).is_some()
}

/// `reset_enabled` with the app's Basic mode given.
pub fn reset_enabled_with(root: &Path, app_simple: bool) -> bool {
    reset_environment_with(root, app_simple).is_some()
}

/// Is the browser somewhere that is NOT the reset page, positively: it said
/// where it is and the path no longer holds the reset page's words. A
/// browser that does not answer is not that.
async fn left_reset_page<D: Driver>(d: &mut D, page: &super::recipe::PasswordResetPage, timing: &Timing) -> bool {
    let deadline = Instant::now() + Duration::from_millis(u64::from(timing.expect_ms));
    loop {
        if let Some(href) = page_address(d).await {
            let path = crate::browser::save_guard::path_of(&href).to_lowercase();
            if !path.contains(&page.path_contains.trim().to_lowercase()) {
                return true;
            }
        }
        if Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(u64::from(timing.poll_ms.max(1)))).await;
    }
}

/// Words about a failed reset step: short, with no password in them.
fn short_reason(why: &str, secrets: &[&str]) -> String {
    let mut text = why.split_whitespace().collect::<Vec<_>>().join(" ");
    for s in secrets.iter().filter(|s| !s.is_empty()) {
        text = text.replace(s, "(hidden)");
    }
    text.chars().take(160).collect()
}

/// Resets refused or left unconfirmed in this app session, by data folder and
/// account: the site said no (password history, a style rule), and every
/// case that signs in as that account would only submit the same form
/// again. Memory only; a reset that works, or a person's own change of the
/// password, lets it go.
static REFUSED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn refused_marker(root: &Path, key: &str) -> String {
    format!("{}|{key}", root.display())
}

fn reset_refused(root: &Path, key: &str) -> bool {
    REFUSED.lock().unwrap_or_else(|e| e.into_inner()).contains(&refused_marker(root, key))
}

fn remember_refused(root: &Path, key: &str) {
    let mut held = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
    let marker = refused_marker(root, key);
    if !held.contains(&marker) {
        held.push(marker);
    }
}

fn forget_refused(root: &Path, key: &str) {
    REFUSED.lock().unwrap_or_else(|e| e.into_inner()).retain(|m| *m != refused_marker(root, key));
}

/// The reset form, filled but not sent: the old (current) password, the new
/// one and its confirmation. `Err` is a short reason with no password in it.
async fn fill_reset_form<D: Driver>(
    d: &mut D,
    recipe: &SignInRecipe,
    account: &Account,
    new: &str,
    timing: &Timing,
    policy: &Policy,
) -> Result<super::recipe::PasswordResetPage, String> {
    let Some(page) = reset_page(recipe) else {
        return Err("this site's reset page is not known".to_string());
    };
    let (Some(new_field), Some(confirm_field)) = (page.new.clone(), page.confirm.clone()) else {
        return Err("the reset page's fields are not known".to_string());
    };
    let secrets = [account.password.as_str(), RESET_PASSWORDS[0], RESET_PASSWORDS[1]];
    let fill = |selector: &Target, value: &str| Action::Fill { selector: selector.clone(), value: value.to_string(), sensitive: true };
    let mut actions = Vec::with_capacity(3);
    if !page.no_current_password {
        actions.push(fill(&page.field, &account.password));
    }
    actions.push(fill(&new_field, new));
    actions.push(fill(&confirm_field, new));
    for action in actions {
        let out = execute_in(d, &action, timing, &policy.as_runner()).await;
        if !out.ok {
            return Err(short_reason(&out.detail, &secrets));
        }
    }
    Ok(page)
}

/// Presses the form's submit button - never the one that clears it - ONCE.
/// `Ok(true)` is that the browser then left the reset page, which says only
/// that the site did something: whether the new password works is for a
/// sign-in with it to say. `Ok(false)` is that it did not leave in time (a
/// refusal, or a slow redirect: the site may still have taken it). `Err` is
/// that the click itself did not finish, so the form may or may not have
/// been sent. Nothing is stored here.
async fn send_reset<D: Driver>(
    d: &mut D,
    page: &super::recipe::PasswordResetPage,
    timing: &Timing,
    policy: &Policy,
) -> Result<bool, String> {
    let Some(submit) = page.submit.clone() else {
        return Err("the reset page's submit button is not known".to_string());
    };
    let out = execute_in(d, &Action::Click { selector: submit }, timing, &policy.as_runner()).await;
    if !out.ok {
        return Err(short_reason(&out.detail, &[]));
    }
    Ok(left_reset_page(d, page, timing).await)
}

/// Which sign-in `sign_in_core` is making. `First` may reset an expired
/// password; `AfterReset` is the one that follows a reset (or a held password)
/// and cannot; `Trial` tries a recipe the assistant proposed: it never sends
/// the change-password form, never keeps a session and never touches a held
/// password.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Attempt {
    First,
    AfterReset,
    Trial,
}

/// `expired_at_reset_page` on the heap, built in a frame of its own: the
/// future is large (it holds a whole form fill), and building it inside
/// `sign_in_core` would put room for all of it in every poll of every
/// sign-in - which is on the stack of anything that signs in, a test thread's
/// 2 MB included.
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn expired_boxed<'a, D: Driver>(
    run: Run<'a>,
    d: &'a mut D,
    root: &'a Path,
    recipe: &'a SignInRecipe,
    account: &'a Account,
    timing: &'a Timing,
    policy: &'a Policy,
    browser: &'a str,
    attempt: Attempt,
) -> impl std::future::Future<Output = SignInOutcome> + 'a {
    Box::pin(expired_at_reset_page(run, d, root, recipe, account, timing, policy, browser, attempt))
}

/// The unconfirmed-reset stop: the site may now expect the held password.
fn maybe_reset(why: &str) -> String {
    format!("{PASSWORD_RESET_MAYBE}{why}{PENDING_WORDS}")
}

/// The sign-in ended on the site's password reset page. On a test
/// environment with "Reset expired passwords" on, and only in the first
/// sign-in (`Attempt::First`), the app resets the password. The new password is
/// written down BEFORE the form is sent, so that nothing that happens after
/// (a cancel, a browser that dies, a slow redirect) can lose it. It becomes
/// the account's only when a sign-in with it reaches the signed-in marker
/// (`confirm_pending`). Anywhere else, or switched off, it is the plain
/// "password expired" stop.
#[allow(clippy::too_many_arguments)]
async fn expired_at_reset_page<D: Driver>(
    run: Run<'_>,
    d: &mut D,
    root: &Path,
    recipe: &SignInRecipe,
    account: &Account,
    timing: &Timing,
    policy: &Policy,
    browser: &str,
    attempt: Attempt,
) -> SignInOutcome {
    // A trial never sends the change-password form, wherever it is.
    if attempt == Attempt::Trial {
        return run.password_expired(d, !reset_enabled(root)).await;
    }
    let Some(env_id) = reset_environment(root) else {
        return run.password_expired(d, true).await;
    };
    if attempt != Attempt::First {
        let said = format!("{PASSWORD_RESET_FAILED}the site sent the account to its reset page again, so it was not tried a second time");
        return run.done(false, said, false, false);
    }
    if reset_refused(root, &account.key) {
        let said = format!("{PASSWORD_RESET_FAILED}the site did not take a reset of this account earlier, so it was not tried again");
        return run.done(false, said, false, false);
    }
    let Some(new) = next_password(&account.password, &[]) else {
        return run.done(false, format!("{PASSWORD_RESET_FAILED}no new password to try"), false, false);
    };
    let page = match fill_reset_form(d, recipe, account, new, timing, policy).await {
        Ok(page) => page,
        Err(why) => {
            crate::applog::info(format!("Auto Test: the expired password of {} was not reset: {why}", account.key));
            return run.done(false, format!("{PASSWORD_RESET_FAILED}{why}"), false, false);
        }
    };
    // Held first, then sent: the submit is the point of no return.
    if let Err(e) = super::accounts::set_pending_password(root, &env_id, &account.key, new) {
        crate::applog::warn(format!("Auto Test: the new password of {} could not be held, so the reset was not sent: {e}", account.key));
        let said = format!("{PASSWORD_RESET_FAILED}the new password could not be held first, so nothing was sent");
        return run.done(false, said, false, false);
    }
    match send_reset(d, &page, timing, policy).await {
        Ok(true) => {}
        Ok(false) => {
            remember_refused(root, &account.key);
            crate::applog::info(format!("Auto Test: the reset of the expired password of {} is unconfirmed", account.key));
            let said = maybe_reset("the page did not move on after the form was sent; ");
            return run.done(false, said, false, false);
        }
        Err(why) => {
            crate::applog::info(format!("Auto Test: the reset of the expired password of {} may have been sent: {why}", account.key));
            let said = maybe_reset("the form may have been sent; ");
            return run.done(false, said, false, true);
        }
    }
    drop(run);
    let renewed = Account { password: new.to_string(), ..account.clone() };
    // Once: the sign-in that follows cannot reset again.
    let out = Box::pin(sign_in_core(d, root, recipe, &renewed, timing, false, browser, Attempt::AfterReset, None)).await;
    confirm_pending(root, &env_id, account, new, out)
}

/// The sign-in made with a pending password has ended as `out`. Reached the
/// marker: the pending password becomes the account's, keeping the session
/// that sign-in saved, and is let go. The site said the password is wrong
/// (the login form is still showing): it is let go and the old one stays.
/// Anything else (a slow site, a step that stopped): the old one stays
/// stored, the pending one stays held, and the stop says the reset may have
/// gone through. A harness failure is the browser, not the password.
fn confirm_pending(root: &Path, env_id: &str, account: &Account, new: &str, mut out: SignInOutcome) -> SignInOutcome {
    if out.ok {
        match super::accounts::commit_pending_password(root, env_id, &account.key, new) {
            Ok(()) => {
                forget_refused(root, &account.key);
                crate::applog::info(format!("Auto Test: the expired password of {} was reset", account.key));
            }
            Err(e) => {
                crate::applog::warn(format!("Auto Test: the reset password of {} worked but could not be saved: {e}", account.key));
                out.ok = false;
                out.detail = maybe_reset("the new password works but could not be saved on the account; ");
            }
        }
    } else if out.wrong_password {
        let _ = super::accounts::clear_pending_password(root, env_id, &account.key);
        remember_refused(root, &account.key);
        out.detail = format!("{PASSWORD_RESET_FAILED}the site did not take the new password, so the stored password is unchanged");
    } else if !out.harness {
        crate::applog::info(format!("Auto Test: the reset of the expired password of {} is unconfirmed", account.key));
        out.detail = maybe_reset(&format!("the sign-in with the new password did not finish ({}); ", short_reason(&out.detail, &[])));
    }
    out
}

/// A pending password from an earlier reset, tried as the CURRENT password
/// before anything else in the next sign-in: the account's stored one may be
/// the old one the site no longer expects. One password per attempt: while
/// one is held, this attempt types only that one and the stored password is
/// never typed beside it. `None` when none is held (or the environment
/// cannot be read). It is let go only when the site said it is wrong; any
/// other failure keeps it and stops.
async fn try_pending<D: Driver>(
    d: &mut D,
    root: &Path,
    recipe: &SignInRecipe,
    account: &Account,
    timing: &Timing,
    browser: &str,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> Option<SignInOutcome> {
    let env_id = crate::environments::active_id(root).ok()?;
    let pending = super::accounts::pending_password_for(root, &env_id, &account.key)?;
    if pending == account.password {
        let _ = super::accounts::clear_pending_password(root, &env_id, &account.key);
        return None;
    }
    let renewed = Account { password: pending.clone(), ..account.clone() };
    let mut out = Box::pin(sign_in_core(d, root, recipe, &renewed, timing, false, browser, Attempt::AfterReset, cancel)).await;
    if out.ok || out.harness {
        return Some(confirm_pending(root, &env_id, account, &pending, out));
    }
    if out.wrong_password {
        let _ = super::accounts::clear_pending_password(root, &env_id, &account.key);
        out.detail = "the password held from a reset was not accepted and has been let go - sign in again to use the account's stored password".to_string();
        return Some(out);
    }
    Some(confirm_pending(root, &env_id, account, &pending, out))
}

#[inline(never)]
fn try_pending_boxed<'a, D: Driver>(
    d: &'a mut D,
    root: &'a Path,
    recipe: &'a SignInRecipe,
    account: &'a Account,
    timing: &'a Timing,
    browser: &'a str,
    cancel: Option<&'a std::sync::atomic::AtomicBool>,
) -> impl std::future::Future<Output = Option<SignInOutcome>> + 'a {
    Box::pin(try_pending(d, root, recipe, account, timing, browser, cancel))
}

/// Is the browser on the recipe's password reset page: its path holds the
/// recipe's words and the field only that page has is showing. False when
/// the recipe names no such page.
async fn on_reset_page<D: Driver>(d: &mut D, recipe: &SignInRecipe, timing: &Timing) -> bool {
    // A recipe recorded before the setting existed names no reset page: the
    // built-in one applies. It needs the path AND the field, so a site that
    // is not PeoplesHR cannot match it by accident.
    let Some(page) = reset_page(recipe) else { return false };
    let Some(href) = page_address(d).await else { return false };
    let path = crate::browser::save_guard::path_of(&href).to_lowercase();
    if !path.contains(&page.path_contains.trim().to_lowercase()) {
        return false;
    }
    let look = timing.expect_ms.min(SIGNED_IN_LOOK_MS);
    expect(d, &page.field, Check::Visible, look, timing.poll_ms).await.ok
}

/// Does the page still show the sign-in's form - any field the recipe fills
/// (its prompts' too)? Then the site did not take the form and move on: a
/// wrong password, a locked account and a reset page all look like this, and
/// none of them is slowness.
async fn login_form_showing<D: Driver>(d: &mut D, steps: &[RecipeStep], timing: &Timing) -> bool {
    let mut fields: Vec<&Target> = vec![];
    for s in steps {
        let actions: Vec<&Action> = match s {
            RecipeStep::Do(a) => vec![a],
            RecipeStep::WhenVisible(w) => w.then.iter().collect(),
        };
        for a in actions {
            if let Action::Fill { selector, .. } = a {
                fields.push(selector);
            }
        }
    }
    for f in fields {
        let look = timing.expect_ms.min(SIGNED_IN_LOOK_MS);
        if expect(d, f, Check::Visible, look, timing.poll_ms).await.ok {
            return true;
        }
    }
    false
}


/// Sign in, trying the account's saved session first.
pub async fn sign_in<D: Driver>(
    d: &mut D,
    root: &Path,
    recipe: &SignInRecipe,
    account: &Account,
    timing: &Timing,
) -> SignInOutcome {
    sign_in_in(d, root, recipe, account, timing, UNNAMED_BROWSER).await
}

/// `sign_in` in the browser `browser` names (`lease::Held::browser_words`),
/// which is what the log says if the application refuses the saved session.
pub async fn sign_in_in<D: Driver>(
    d: &mut D,
    root: &Path,
    recipe: &SignInRecipe,
    account: &Account,
    timing: &Timing,
    browser: &str,
) -> SignInOutcome {
    sign_in_with(d, root, recipe, account, timing, true, browser, None).await
}

/// `sign_in_in` that ends at once, with `SIGN_IN_STOPPED`, when `cancel` is
/// set while it waits for a slow site's first page (nothing on the page has
/// been touched then).
pub async fn sign_in_in_stoppable<D: Driver>(
    d: &mut D,
    root: &Path,
    recipe: &SignInRecipe,
    account: &Account,
    timing: &Timing,
    browser: &str,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> SignInOutcome {
    sign_in_with(d, root, recipe, account, timing, true, browser, cancel).await
}

/// The supervised browser's sign-in as `account_key`: its account lease
/// first (`lease`), then `sign_in`, and the browser's signed-in account
/// (`signed_in`) set from how it went. `Err` is the sentence for an account
/// that cannot be signed in at all - none on this machine, no recipe, or
/// one something else holds - and then the browser is left as it was. The
/// account is this browser's from the lease on, whichever way the sign-in
/// goes: one that fails partway may still have signed it in. Shared by the
/// pane's own sign-in and a replay to a step.
#[allow(clippy::too_many_arguments)]
pub async fn sign_in_leased<D: Driver>(
    d: &mut D,
    root: &Path,
    org: &str,
    project: &str,
    account_key: &str,
    lease: &mut super::lease::Held,
    signed_in: &mut Option<String>,
    timing: &Timing,
) -> Result<SignInOutcome, String> {
    let (recipe, account) = prepare(root, org, project, account_key)?;
    lease.hold(root, &account.key).await?;
    let out = sign_in_in(d, root, &recipe, &account, timing, &lease.browser_words()).await;
    *signed_in = out.ok.then(|| account.key.clone());
    // The sign-in as its cookies left it, for a later replay to know the
    // browser still holds it (`replay_to`): memory only, never said.
    let print = match out.ok {
        true => session::cookie_print(d, &recipe.origins()).await,
        false => None,
    };
    lease.note_sign_in(print);
    lease.note_landing(landing_page(d, &recipe.origins()).await);
    crate::applog::info(format!("Auto-run sign-in as {}: {}", account.key, if out.ok { "ok" } else { "failed" }));
    Ok(out)
}

/// Sign in through the recipe's own steps, never a saved session: the
/// check a recorded recipe must pass has to prove the steps themselves
/// work. A session that works is still saved afterwards, as any sign-in's
/// is.
pub async fn sign_in_fresh<D: Driver>(
    d: &mut D,
    root: &Path,
    recipe: &SignInRecipe,
    account: &Account,
    timing: &Timing,
) -> SignInOutcome {
    sign_in_with(d, root, recipe, account, timing, false, UNNAMED_BROWSER, None).await
}

/// A trial of a proposed recipe: signs in with no saved session, never resets
/// an expired password (it stops at the reset page, as a switched-off reset
/// does), never saves the session it makes and leaves a held password alone.
pub async fn sign_in_trial<D: Driver>(
    d: &mut D,
    root: &Path,
    recipe: &SignInRecipe,
    account: &Account,
    timing: &Timing,
) -> SignInOutcome {
    let errors_before = d.page_error_book().map(|b| b.len());
    let out = sign_in_core(d, root, recipe, account, timing, false, UNNAMED_BROWSER, Attempt::Trial, None).await;
    if let (Some(n), Some(book)) = (errors_before, d.page_error_book()) {
        book.drop_after(n);
    }
    d.hold_saves(false);
    out
}

/// A no-save case's guard is held from the moment the sign-in has arrived
/// on its start page (`open_start`) until it ends, on every path out: from
/// there on the sign-in is the runner's own, and what it sends (a login
/// form, the home page's own requests) is not the script's shared draft.
/// Leaving the page the case was on is NOT held: a save that page sends as
/// it goes (a beacon or a keepalive request on pagehide) is still stopped.
async fn sign_in_with<D: Driver>(
    d: &mut D,
    root: &Path,
    recipe: &SignInRecipe,
    account: &Account,
    timing: &Timing,
    try_saved_session: bool,
    browser: &str,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> SignInOutcome {
    // What the page met while the run signed in is the run's doing, not a
    // step's: let go of it once the sign-in is over.
    let errors_before = d.page_error_book().map(|b| b.len());
    let out = sign_in_held(d, root, recipe, account, timing, try_saved_session, browser, cancel).await;
    if let (Some(n), Some(book)) = (errors_before, d.page_error_book()) {
        book.drop_after(n);
    }
    d.hold_saves(false);
    // Where a sign-in arrives is the application's home (`home_ready`).
    if out.ok && recipe.home_ready.is_some() {
        if let Ok(v) = crate::browser::page::eval_value(d, "location.href").await {
            let href = v.as_str().unwrap_or("");
            if crate::autorun::recipe::origin_of(href).is_some() {
                d.note_home_path(super::nav::path_of(href));
            }
        }
    }
    out
}

/// `notes` in brackets after a sentence; nothing for none.
fn bracketed(notes: &[String]) -> String {
    if notes.is_empty() {
        String::new()
    } else {
        format!(" ({})", notes.join("; "))
    }
}

/// The sign-in's way to its start page. Only once it has arrived there -
/// the page the case was on is gone, with whatever it sent on the way out -
/// is a no-save case's guard held.
///
/// A site that is waking up does not answer its first page at once: when the
/// load times out or fails at the network level while the browser still
/// answers, ONLY the navigation is repeated (after 5, 15 and 30 seconds,
/// inside `FIRST_PAGE_BUDGET_MS`) - nothing is filled, typed or clicked
/// here, so the form is never sent twice. If it never opens, the failure is
/// the site's (`SITE_SLOW_TO_START`), not the browser's.
async fn open_start<D: Driver>(
    d: &mut D,
    go: &Action,
    timing: &Timing,
    policy: &Policy,
    cancel: Option<&std::sync::atomic::AtomicBool>,
    retry_net_errors: bool,
) -> ActionOutcome {
    let stopped = || cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::SeqCst));
    let started = Instant::now();
    let mut tries: u32 = 0;
    loop {
        tries += 1;
        let arrived = execute_in(d, go, timing, &policy.as_runner()).await;
        if arrived.ok {
            d.hold_saves(true);
            return arrived;
        }
        if stopped() {
            return ActionOutcome::failed(SIGN_IN_STOPPED);
        }
        if !arrived.detail.contains(NAVIGATE_TIMEOUT) && !(retry_net_errors && arrived.detail.contains(NET_ERR)) {
            return arrived;
        }
        let answers = d
            .call_within("Runtime.evaluate", serde_json::json!({ "expression": "1" }), Duration::from_millis(BROWSER_ANSWER_MS))
            .await
            .is_ok();
        let elapsed = started.elapsed().as_millis() as u64;
        match slow_start_wait(tries, elapsed, &arrived.detail, answers, timing.nav_ms) {
            Some(wait) => {
                crate::applog::info(format!(
                    "Auto Test: {FIRST_PAGE_RETRY} (try {} after {} s)",
                    tries + 1,
                    wait / 1000
                ));
                let mut left = Duration::from_millis(wait);
                while !stopped() && !left.is_zero() {
                    let slice = STOP_SLICE.min(left);
                    d.idle(slice).await;
                    left -= slice;
                }
                if stopped() {
                    return ActionOutcome::failed(SIGN_IN_STOPPED);
                }
            }
            None if !answers => return arrived,
            None => {
                let mut out = ActionOutcome::failed(format!(
                    "{SITE_SLOW_TO_START} ({tries} tries; last: {})",
                    without_addresses(&arrived.detail)
                ));
                out.harness = false;
                return out;
            }
        }
    }
}

async fn sign_in_held<D: Driver>(
    d: &mut D,
    root: &Path,
    recipe: &SignInRecipe,
    account: &Account,
    timing: &Timing,
    try_saved_session: bool,
    browser: &str,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> SignInOutcome {
    if let Some(done) = try_pending_boxed(d, root, recipe, account, timing, browser, cancel).await {
        return done;
    }
    sign_in_core(d, root, recipe, account, timing, try_saved_session, browser, Attempt::First, cancel).await
}

/// `sign_in_held`; `attempt` says whether an expired password may be reset
/// in this sign-in (`First` only: never in the one that follows a reset, and
/// never in a trial) and whether the session it makes is kept.
#[allow(clippy::too_many_arguments)]
async fn sign_in_core<D: Driver>(
    d: &mut D,
    root: &Path,
    recipe: &SignInRecipe,
    account: &Account,
    timing: &Timing,
    try_saved_session: bool,
    browser: &str,
    attempt: Attempt,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> SignInOutcome {
    let origins = recipe.origins();
    let policy = Policy::only(origins.clone());
    // The application's site, which a supervised browser's capture keeps
    // requests to - never the identity provider's.
    d.set_capture_site(Some(&recipe.start_url));
    let mut run = Run { account: Some(account), steps: vec![], appeared: vec![], landed: None, stopped: false, popups: &[] };
    let go = Action::Navigate { url: recipe.start_url.clone() };
    let who = if account.label.trim().is_empty() { account.key.clone() } else { account.label.clone() };

    if let Err(e) = session::clear(d, &origins).await {
        return run.done(false, clear_failed(e), false, true);
    }

    let saved = if try_saved_session {
        load_fresh_session(root, &account.key, recipe.session_minutes, now_ms())
    } else {
        None
    };
    if let Some(saved) = saved {
        match session::restore(d, &saved).await {
            Ok(ids) => {
                let arrived = open_start(d, &go, timing, &policy, cancel, false).await;
                // A site that never woke says nothing about the saved
                // session: it is kept, and the sign-in stops there.
                if is_site_slow(&arrived.detail) || arrived.detail == SIGN_IN_STOPPED {
                    let why = arrived.detail.clone();
                    run.stopped = why == SIGN_IN_STOPPED;
                    let _ = session::clear(d, &origins).await;
                    run.keep(arrived);
                    return run.done(false, format!("{PAGE_DID_NOT_OPEN}{why}"), false, false);
                }
                // The application's own word that this session is no
                // longer good ("Cookie has been tampered", an empty 400):
                // dropped and signed in fresh below, without waiting for a
                // marker that cannot come.
                let refused = if arrived.ok { session_refused(d).await } else { None };
                if let Some(refusal) = refused {
                    let age = now_ms().saturating_sub(saved.saved_at_ms) / 60_000;
                    crate::applog::info(format!(
                        "Auto Test: {}; it is dropped and the account signed in fresh",
                        session_refused_line(browser, &account.key, refusal, Some(age))
                    ));
                }
                // Short-circuit exactly like the plain `&&` this replaces:
                // the marker is never even asked for once the navigate
                // itself has already failed.
                let marker = if arrived.ok && refused.is_none() {
                    Some(expect(d, &recipe.signed_in, recipe.signed_in_check(), timing.expect_ms, timing.poll_ms).await)
                } else {
                    None
                };
                let seen = marker.as_ref().is_some_and(|m| m.ok);
                if seen {
                    d.confirm_capture_site();
                }
                session::unseed(d, &ids).await;
                if seen {
                    // The recipe's own steps are skipped here; these are
                    // not. The page was signed in before it loaded, so its
                    // prompts come with the marker: the short window.
                    let prompts = Prompts::Together { window_ms: PROMPT_WINDOW_MS };
                    let wrong = match after_sign_in(d, &mut run, recipe, prompts, timing, &policy).await {
                        Ok(wrong) => wrong,
                        Err((n, why, harness_failure)) => {
                            return run.done(
                                false,
                                format!("signed in as {who} from a saved session, but after_sign_in step {n} stopped: {why}"),
                                true,
                                harness_failure,
                            );
                        }
                    };
                    run.land(d, false).await;
                    let said = bracketed(&wrong);
                    return run.done(true, format!("signed in as {who} from a saved session{said}"), true, false);
                }
                // The BROWSER, not the saved session, may be what just
                // failed (the navigate or the marker check stopped
                // answering) - that says nothing about whether the saved
                // session is still good, so it must not be thrown away the
                // way an ordinary "this session no longer works" is below.
                let harness_failure = arrived.harness || marker.as_ref().is_some_and(|m| m.harness);
                if harness_failure {
                    let why = if arrived.harness { arrived.detail } else { marker.expect("checked above").detail };
                    // Best effort, same reason as the sibling arm below:
                    // `Network.setCookies` already put the saved session's
                    // cookies live before this failed, and they must not be
                    // left that way just because the browser then stopped
                    // answering.
                    let _ = session::clear(d, &origins).await;
                    return run.done(false, why, false, true);
                }
            }
            Err(e) if !e.is_transient() => {
                // Best effort: `Network.setCookies` may already have put the
                // saved session's cookies live before this failed, and they
                // must not be left that way just because the browser then
                // stopped answering. The session file itself is kept - a
                // browser that stopped answering says nothing about whether
                // the saved session is still good.
                let _ = session::clear(d, &origins).await;
                return run.done(false, format!("the browser did not answer: {e}"), false, true);
            }
            Err(_) => {}
        }
        forget_session(root, &account.key);
        if let Err(e) = session::clear(d, &origins).await {
            return run.done(false, clear_failed(e), false, true);
        }
    }

    let opened = open_start(d, &go, timing, &policy, cancel, true).await;
    run.stopped = opened.detail == SIGN_IN_STOPPED;
    if !run.keep(opened) {
        let last = run.steps.last();
        let why = last.map(|s| s.detail.clone()).unwrap_or_default();
        let harness_failure = last.is_some_and(|s| s.harness);
        return run.done(false, format!("{PAGE_DID_NOT_OPEN}{why}"), false, harness_failure);
    }
    let steps = for_account(&recipe.steps, account);
    let prompts = Prompts::SignIn { login_field: login_field(&steps), written: &recipe.steps };
    if let Err((n, why, harness_failure)) = run_steps(d, &mut run, &steps, prompts, timing, &policy).await {
        // The recipe's own wait for the signed-in marker is the step that
        // stops on a login sent to the reset page.
        if !harness_failure && on_reset_page(d, recipe, timing).await {
            return expired_boxed(run, d, root, recipe, account, timing, &policy, browser, attempt).await;
        }
        if !harness_failure && visible_password_fields(d).await >= 2 {
            return run.change_password_unknown(d, !reset_enabled(root)).await;
        }
        return run.done(false, format!("sign-in stopped at step {n}: {why}"), false, harness_failure);
    }

    let mut marker = expect(d, &recipe.signed_in, recipe.signed_in_check(), timing.nav_ms, timing.poll_ms).await;
    let mut retried = false;
    let mut form_still_there = false;
    // The reset page is no slow site and no wrong password: said as what it
    // is, before anything is tried again.
    if !marker.ok && !marker.harness && on_reset_page(d, recipe, timing).await {
        return expired_boxed(run, d, root, recipe, account, timing, &policy, browser, attempt).await;
    }
    // Two password fields the recipe does not describe: a change-password
    // page, never a wrong password. Only reported; nothing is typed or sent.
    if !marker.ok && !marker.harness && visible_password_fields(d).await >= 2 {
        return run.change_password_unknown(d, !reset_enabled(root)).await;
    }
    if !marker.ok && !marker.harness && session_refused(d).await.is_none() {
        if login_form_showing(d, &recipe.steps, timing).await {
            // The form is still on screen: a wrong password, a locked
            // account or a reset page, not a slow site. Nothing is tried
            // again - another go is another failed attempt on the account.
            form_still_there = true;
        } else {
            // The site took the form and moved on, but its home is slow: the
            // sign-in's address is opened ONCE more (a plain GET - never a
            // reload, which posts a form again) and the marker waited for.
            // Never for a refused session or a browser that stopped
            // answering (both excluded above).
            crate::applog::info(format!("Auto Test: {COLD_SITE_RETRY}"));
            retried = true;
            let again = execute_in(d, &go, timing, &policy.as_runner()).await;
            let why = again.detail.clone();
            if again.harness {
                run.keep(again);
                return run.done(
                    false,
                    format!(
                        "{MARKER_NEVER_APPEARED}{} never appeared, and opening the sign-in address again stopped: {why}",
                        recipe.signed_in.describe()
                    ),
                    false,
                    true,
                );
            }
            // An address that did not finish loading in time is not the
            // end: the marker is still waited for, and the failure below
            // names where the page is.
            run.keep(again);
            marker = expect(d, &recipe.signed_in, recipe.signed_in_check(), timing.nav_ms, timing.poll_ms).await;
        }
    }
    if !marker.ok && !marker.harness && session_refused(d).await.is_some() {
        // Refused again, with a session made just now: not the password.
        if attempt != Attempt::Trial {
            forget_session(root, &account.key);
        }
        return run.done(false, session_refused_again(&account.key), false, false);
    }
    if marker.ok {
        // Arrived: the page the marker shows on is the application's.
        d.confirm_capture_site();
    }
    if !marker.ok {
        let harness_failure = marker.harness;
        let mut said = format!(
            "{MARKER_NEVER_APPEARED}{} never appeared - check the username and password for \"{}\", and the recipe's signed_in locator",
            recipe.signed_in.describe(),
            account.key
        );
        if form_still_there {
            said.push_str(" (the login form is still on the page, so it was not tried again)");
        }
        if retried {
            said.push_str(" (the sign-in address was opened once more first)");
        }
        if !harness_failure {
            if let Some(w) = run.land(d, true).await {
                said = format!("{said} - {w}");
            }
        }
        let mut out = run.done(false, said, false, harness_failure);
        out.wrong_password = form_still_there && !harness_failure;
        return out;
    }
    run.land(d, false).await;

    // A fresh login: PeoplesHR's "another active session" modal can come a
    // moment after the shell does, so the longer window.
    let prompts = Prompts::Together { window_ms: FRESH_LOGIN_WINDOW_MS };
    let after = after_sign_in(d, &mut run, recipe, prompts, timing, &policy).await;

    // Refused even now, after a fresh sign-in: said plainly, never saved.
    if session_refused(d).await.is_some() {
        if attempt != Attempt::Trial {
            forget_session(root, &account.key);
        }
        return run.done(false, session_refused_again(&account.key), false, false);
    }

    // Saving is a convenience for next time. Failing to save is not a
    // failure to sign in. Saved only once the sign-in is complete: the
    // marker showed, every after_sign_in step finished, the page is not a
    // refusal, and the captured cookies are whole (`session_complete`). A
    // session caught partway would be refused on every restore.
    if after.is_ok() && attempt != Attempt::Trial {
        if let Ok(captured) = session::capture(d, &origins, now_ms()).await {
            if session_complete(&captured) {
                let _ = save_session(root, &account.key, &captured);
            } else {
                crate::applog::info(format!(
                    "Auto Test: the session for {} was not saved - its sign-in cookies were not complete yet",
                    account.key
                ));
            }
        }
    }
    let wrong = match after {
        Ok(wrong) => wrong,
        Err((n, why, harness_failure)) => {
            return run.done(
                false,
                format!("signed in as {who}{AFTER_SIGN_IN_STOPPED}{n} stopped: {why}"),
                false,
                harness_failure,
            );
        }
    };
    run.done(true, format!("signed in as {who}{}", bracketed(&wrong)), false, false)
}

/// The recipe's `after_sign_in` again, on a page that is already signed
/// in but was just loaded afresh. Going home by address reloads the
/// application (`nav::go_home`), and a reload can undo what these steps
/// did: PeoplesHR draws its menu closed on every load (2026-09-30). No
/// account, because `after_sign_in` holds no login - a placeholder there
/// is refused - so there is no password to hide. Its prompts get the home
/// window (`HOME_PROMPT_WINDOW_MS`): the page was signed in before it
/// loaded, and the late session modal only follows a fresh login. `Err`
/// is the step number, why it stopped, and whether the browser was the
/// cause. `Ok` carries the pop-ups that would not close, for the outcome
/// that reports the load.
pub async fn run_after_sign_in<D: Driver>(
    d: &mut D,
    steps: &[RecipeStep],
    popups: &[ClosePopup],
    timing: &Timing,
    policy: &Policy,
) -> Result<Vec<String>, (usize, String, bool)> {
    let mut run = Run { account: None, steps: vec![], appeared: vec![], landed: None, stopped: false, popups };
    let prompts = Prompts::Together { window_ms: HOME_PROMPT_WINDOW_MS };
    run_steps(d, &mut run, steps, prompts, timing, policy).await?;
    let mut wrong = Vec::new();
    super::popups::close_listed(d, popups, &[], timing, policy, "after signing in").await.failures_into(&mut wrong);
    Ok(wrong)
}

/// The recipe's `after_sign_in`, then each listed pop-up still up: the steps
/// close one message box at most, and there may be several.
async fn after_sign_in<'a, D: Driver>(
    d: &mut D,
    run: &mut Run<'a>,
    recipe: &'a SignInRecipe,
    prompts: Prompts<'_>,
    timing: &Timing,
    policy: &Policy,
) -> Result<Vec<String>, (usize, String, bool)> {
    run.popups = &recipe.close_when_shown;
    run_steps(d, run, &recipe.after_sign_in, prompts, timing, policy).await?;
    let mut wrong = Vec::new();
    let closed = super::popups::close_listed(d, &recipe.close_when_shown, &[], timing, policy, "after signing in").await;
    closed.failures_into(&mut wrong);
    Ok(wrong)
}

/// How a run of recipe steps treats its optional (`when_visible`) steps.
#[derive(Clone, Copy)]
enum Prompts<'a> {
    /// The sign-in's own steps. While the login field is already showing
    /// the page has loaded, so a prompt is looked for once, not waited for.
    /// Otherwise (no login field, or the form is gone) it is waited for up
    /// to its own `within_ms`, as written. `written` are the same steps as
    /// the recipe wrote them, placeholders and all, beside the ones
    /// `for_account` filled in: a fill whose written value is a placeholder
    /// types the account name or password, and the page it is typed on is
    /// a login page, whose site the capture never takes for the
    /// application's (`Driver::note_capture_login_site`).
    SignIn { login_field: Option<&'a Target>, written: &'a [RecipeStep] },
    /// `after_sign_in`: each run of consecutive prompts is watched together
    /// in one window of this many ms (`watch_together`).
    Together { window_ms: u64 },
}

/// The sign-in's login field: the first thing its steps fill in.
fn login_field(steps: &[RecipeStep]) -> Option<&Target> {
    steps.iter().find_map(|s| match s {
        RecipeStep::Do(Action::Fill { selector, .. }) => Some(selector),
        _ => None,
    })
}

/// Does the action at this place in the steps as `written` type the
/// account name or password - a fill whose written value is a
/// placeholder? The place is step `i`, and within a `when_visible` step
/// its `then` action `k`; `for_account` keeps every place as written.
fn types_login(written: &[RecipeStep], i: usize, k: Option<usize>) -> bool {
    let action = match (written.get(i), k) {
        (Some(RecipeStep::Do(a)), None) => Some(a),
        (Some(RecipeStep::WhenVisible(w)), Some(k)) => w.then.get(k),
        _ => None,
    };
    matches!(action, Some(Action::Fill { value, .. }) if super::recipe::has_placeholder(value))
}

/// Recipe steps in order, each outcome kept. `Err` is the step number,
/// why it stopped, and whether the browser (not the page) was the cause.
/// Shared by the recipe's own steps and `after_sign_in`, so a
/// `when_visible` reads the same wherever it is written; `prompts` says
/// how long one is watched for.
async fn run_steps<D: Driver>(
    d: &mut D,
    run: &mut Run<'_>,
    steps: &[RecipeStep],
    prompts: Prompts<'_>,
    timing: &Timing,
    policy: &Policy,
) -> Result<(), (usize, String, bool)> {
    let mut i = 0;
    while i < steps.len() {
        let n = i + 1;
        match (&steps[i], prompts) {
            (RecipeStep::Do(a), _) => {
                run_action(d, run, n, a, timing, policy).await?;
                // Typed on this page: a login page's site, never the
                // application's. Noted once the fill has found its field,
                // on the page it found it on.
                if let Prompts::SignIn { written, .. } = prompts {
                    if types_login(written, i, None) {
                        d.note_capture_login_site();
                    }
                }
                i += 1;
            }
            (RecipeStep::WhenVisible(_), Prompts::Together { window_ms }) => {
                let end = steps[i..]
                    .iter()
                    .position(|s| !matches!(s, RecipeStep::WhenVisible(_)))
                    .map_or(steps.len(), |k| i + k);
                let group: Vec<(usize, &WhenVisible)> = steps[i..end]
                    .iter()
                    .enumerate()
                    .filter_map(|(k, s)| match s {
                        RecipeStep::WhenVisible(w) => Some((i + k + 1, w)),
                        RecipeStep::Do(_) => None,
                    })
                    .collect();
                watch_together(d, run, &group, window_ms, timing, policy).await?;
                i = end;
            }
            (RecipeStep::WhenVisible(w), Prompts::SignIn { login_field, written }) => {
                let shown = match sign_in_prompt_shown(d, w, login_field, timing).await {
                    Ok(shown) => shown,
                    Err(silent) => return Err(silent_at(run, n, silent)),
                };
                if shown {
                    let seen = run.hide(&w.selector.describe());
                    run.appeared.push(seen);
                    for (k, action) in w.then.iter().enumerate() {
                        run_action(d, run, n, action, timing, policy).await?;
                        // A password prompt that comes after the account
                        // name: typed on this page too.
                        if types_login(written, i, Some(k)) {
                            d.note_capture_login_site();
                        }
                    }
                } else {
                    carried_past(run, n, w);
                }
                i += 1;
            }
        }
    }
    Ok(())
}

/// One action of step `n`, its outcome kept.
async fn run_action<D: Driver>(
    d: &mut D,
    run: &mut Run<'_>,
    n: usize,
    action: &Action,
    timing: &Timing,
    policy: &Policy,
) -> Result<(), (usize, String, bool)> {
    if run.keep(execute_in(d, action, timing, &policy.as_runner()).await) {
        return Ok(());
    }
    let last = run.steps.last();
    let why = last.map(|s| s.detail.clone()).unwrap_or_default();
    let harness_failure = last.is_some_and(|s| s.harness);
    Err((n, why, harness_failure))
}

/// Step `n` stopped because the browser did not answer a look for its
/// prompt: `silent` is kept, and the browser is the cause.
fn silent_at(run: &mut Run<'_>, n: usize, silent: ActionOutcome) -> (usize, String, bool) {
    let why = silent.detail.clone();
    run.keep(silent);
    (n, why, true)
}

fn carried_past(run: &mut Run<'_>, n: usize, w: &WhenVisible) {
    run.keep(ActionOutcome::passed(format!("step {n}: {} did not appear, carried on", w.selector.describe())));
}

/// Is a sign-in step's prompt there? Looked for once when the login field
/// is already showing - the page has loaded - and waited for up to its own
/// `within_ms` otherwise.
async fn sign_in_prompt_shown<D: Driver>(
    d: &mut D,
    w: &WhenVisible,
    login_field: Option<&Target>,
    timing: &Timing,
) -> Result<bool, ActionOutcome> {
    if let Some(field) = login_field {
        if shown_now(d, field).await? == Some(true) {
            if let Some(shown) = shown_now(d, &w.selector).await? {
                return Ok(shown);
            }
        }
    }
    shows_up(d, &w.selector, w.within_ms, timing).await
}

/// The window a run of consecutive prompts is watched for: `window_ms`,
/// unless the prompts' own waits added up are shorter. One by one, each
/// prompt was watched for its own `within_ms` (never less than
/// `WHEN_VISIBLE_FLOOR_MS`) after the ones before it, so that sum is the
/// latest any of them was ever looked for: a shared window that long
/// never misses what the old waits caught, and a recipe with short waits
/// stays short.
fn shared_window(group: &[(usize, &WhenVisible)], window_ms: u64) -> u64 {
    let one_by_one: u64 = group.iter().map(|(_, w)| u64::from(w.within_ms.max(WHEN_VISIBLE_FLOOR_MS))).sum();
    window_ms.min(one_by_one)
}

/// How long one attempt at a prompt's action may take inside the window:
/// a few polls (120 ms at the default 40), and no more, so a prompt that
/// something else is sitting on does not hold up the others. It is never
/// too short to see the element: the wait always finishes the look it has
/// started, a look sees whether the element holds still by itself (at
/// least 2 frames and 50 ms inside one probe), and no call in it is given less
/// than `cdp::MIN_CALL_TIMEOUT`.
fn attempt_timing(timing: &Timing) -> Timing {
    Timing { action_ms: timing.poll_ms * 3, ..timing.clone() }
}

/// Was the action refused only because something sat over its element or
/// moved it - another prompt arriving, which this same watch will handle?
fn in_the_way(out: &ActionOutcome) -> bool {
    !out.ok && !out.harness && [COVERED_BY, MOVED_BEFORE_CLICK, STILL_MOVING].iter().any(|s| out.detail.contains(s))
}

/// Where one prompt of a watched group stands.
#[derive(Default)]
struct Watched {
    /// Every `then` action has been carried out.
    handled: bool,
    /// It has shown at least once (and is named in `appeared`).
    seen: bool,
    /// How many of its `then` actions are done.
    done: usize,
    /// The last attempt something else was in the way of, while it waits
    /// for another look.
    blocked: Option<ActionOutcome>,
}

/// One go at a showing prompt's remaining `then` actions, each with the
/// short attempt budget. `Ok(true)` when all are done; `Ok(false)` when one
/// waits for the next look (kept in `blocked`, not as a step): something
/// was in the way of it; or the browser did not answer within the short
/// budget, which a page busy for longer than one short attempt does and
/// which must not hold up the other prompts for a full action's wait (a
/// browser truly gone fails the next look, and one still blocked when the
/// window ends gets one full try there); or the prompt no longer matches
/// after its first action failed. Any other failure is given the full
/// action budget, as an action outside the watch would be. So is a later
/// action's failure after an earlier one of the same prompt put it away:
/// that is the action failing, not the prompt going away by itself.
async fn attempt_prompt<D: Driver>(
    d: &mut D,
    run: &mut Run<'_>,
    n: usize,
    w: &WhenVisible,
    state: &mut Watched,
    timing: &Timing,
    policy: &Policy,
) -> Result<bool, (usize, String, bool)> {
    let short = attempt_timing(timing);
    let mut cleared = false;
    while let Some(action) = w.then.get(state.done) {
        // An error message up as the prompt's click is made may be the box
        // it closes (`after_sign_in` closes one of any text): looked at
        // before, counted if it went.
        let up = super::popups::errors_up(d, run.popups).await;
        let was_up = !up.is_empty();
        // Only a message the click is on can go because of it.
        let up = super::popups::only_on(d, &action.targets(), up).await;
        let out = execute_in(d, action, &short, &policy.as_runner()).await;
        if out.ok {
            super::popups::count_gone(d, up, timing).await;
        }
        if in_the_way(&out) || (!out.ok && out.harness) {
            state.blocked = Some(out);
            return Ok(false);
        }
        if out.ok {
            run.keep(out);
        } else if state.done == 0
            && shown_now(d, &w.selector).await.map_err(|silent| silent_at(run, n, silent))? == Some(false)
        {
            // The prompt went away between the look and the attempt: it
            // waits for the next look like a covered one, and the window's
            // end carries it past if it stays gone.
            state.blocked = Some(out);
            return Ok(false);
        } else if state.done == 0 && !cleared && was_up {
            // Several messages at once, which the step's own click cannot
            // tell apart: the listed ones are closed, and what is left of
            // the step is looked at again. Once; then it fails as before.
            cleared = true;
            super::popups::close_listed(d, run.popups, &[], timing, policy, "after signing in").await;
            if shown_now(d, &w.selector).await.map_err(|silent| silent_at(run, n, silent))? == Some(false) {
                run.keep(ActionOutcome::passed(format!("step {n}: closed the error messages that were up")));
                break;
            }
            continue;
        } else {
            run_action(d, run, n, action, timing, policy).await?;
        }
        state.done += 1;
    }
    state.blocked = None;
    Ok(true)
}

/// Watch a run of consecutive prompts together, for one window
/// (`shared_window`). Each look takes in every prompt not yet handled, and
/// a prompt that shows has its `then` tried there and then, in recipe
/// order among those showing at the same look. A prompt counts as handled
/// only once its actions have succeeded: one that another prompt is
/// covering (the session modal arriving over the menu toggle) is tried
/// again on a later look, after the one on top has been dealt with. The
/// watch ends as soon as every prompt has been handled, or when the
/// window does. A prompt still in the way at the end gets one last try
/// with the full action budget; one that never showed is carried past, as
/// a single `when_visible` is. A page so busy that no look finishes within
/// the window is looked at for up to an ordinary action's wait before it
/// is called the browser gone silent.
async fn watch_together<D: Driver>(
    d: &mut D,
    run: &mut Run<'_>,
    group: &[(usize, &WhenVisible)],
    window_ms: u64,
    timing: &Timing,
    policy: &Policy,
) -> Result<(), (usize, String, bool)> {
    let window = shared_window(group, window_ms);
    let deadline = Instant::now() + Duration::from_millis(window);
    // How long a window in which no look finishes is kept looking at: a
    // busy page, not a silent browser, until an ordinary action's wait.
    let silence = window.max(timing.action_ms);
    let silent_end = Instant::now() + Duration::from_millis(silence);
    let mut idled = 0u64;
    let mut states: Vec<Watched> = group.iter().map(|_| Watched::default()).collect();
    // Whether any look completed: a window that ends without one is the
    // browser not answering, not a page with nothing to show.
    let mut looked = false;
    loop {
        let mut showing = vec![];
        d.set_deadline(Some(if looked { deadline } else { silent_end }));
        for (k, (n, w)) in group.iter().enumerate() {
            if states[k].handled {
                continue;
            }
            match shown_now(d, &w.selector).await {
                Ok(Some(shown)) => {
                    looked = true;
                    if shown {
                        showing.push(k);
                    }
                }
                Ok(None) => {}
                Err(silent) => {
                    d.set_deadline(None);
                    return Err(silent_at(run, *n, silent));
                }
            }
        }
        d.set_deadline(None);
        for k in showing {
            let (n, w) = group[k];
            if !states[k].seen {
                states[k].seen = true;
                let seen = run.hide(&w.selector.describe());
                run.appeared.push(seen);
            }
            states[k].handled = attempt_prompt(d, run, n, w, &mut states[k], timing, policy).await?;
        }
        if states.iter().all(|s| s.handled) {
            return Ok(());
        }
        // The clock, or the idles alone, whichever says so first. In a
        // real browser an idle takes the time it says, so the clock always
        // gets there first; a test's fake clock idles without sleeping.
        let window_over = Instant::now() >= deadline || idled >= window;
        let silence_over = Instant::now() >= silent_end || idled >= silence;
        if window_over && (looked || silence_over) {
            break;
        }
        d.idle(Duration::from_millis(timing.poll_ms)).await;
        idled += timing.poll_ms;
    }
    if !looked {
        let (n, w) = group[0];
        return Err(silent_at(run, n, harness_timeout(silence, &w.selector.describe())));
    }
    for (k, (n, w)) in group.iter().enumerate() {
        let state = &mut states[k];
        if state.handled {
            continue;
        }
        if state.blocked.take().is_some() {
            // Still in the way when the window closed. If none of its
            // actions ran and it no longer matches, the page put it away
            // itself: nothing left to do. Once one has run, the rest are
            // still owed.
            if state.done == 0 {
                match shown_now(d, &w.selector).await {
                    Ok(Some(false)) => {
                        run.keep(ActionOutcome::passed(format!(
                            "step {n}: {} went away before it could be used, carried on",
                            w.selector.describe()
                        )));
                        continue;
                    }
                    Ok(_) => {}
                    Err(silent) => return Err(silent_at(run, *n, silent)),
                }
            }
            // Otherwise the last try is an ordinary action's, with its
            // full wait and its own failure.
            for action in &w.then[state.done..] {
                // As `attempt_prompt`: a message this click closes counts.
                let up = super::popups::errors_up(d, run.popups).await;
                let up = super::popups::only_on(d, &action.targets(), up).await;
                run_action(d, run, *n, action, timing, policy).await?;
                super::popups::count_gone(d, up, timing).await;
            }
        } else {
            carried_past(run, *n, w);
        }
    }
    Ok(())
}
