//! The assistant's reset and cookie clearing of a browser, and closing every
//! Auto Test browser at exit.

use crate::autorun::replay_to::NotSignedIn;
use crate::autorun::slots::SlotNo;
use crate::browser::cdp::Driver;
use super::*;

/// `/autorun-reset`, the assistant's `reset_autorun_browser`: a clean page
/// in the browser its replay or discovery left, without signing out, so it
/// never has to release and sign in again only to start clean
/// (`reset_in_for_assistant`). Refused while a replay runs (one going holds
/// the lock, and a reset never stops it); a batch of discovery actions is
/// asked to give way first, as release asks.
pub async fn reset_for_assistant(n: SlotNo, organization: &str, project: &str) -> (u16, String) {
    if crate::autorun::replay_to::state(n).is_running() {
        return (409, crate::ai_bridge::replay_running_refusal(n));
    }
    crate::ai_bridge::stop_batch_in(n);
    let Ok(mut slot) = tokio::time::timeout(RELEASE_WAIT, session_slot(n).lock()).await else {
        return (409, BUSY_AT_RESET.to_string());
    };
    // With no browser there is nothing to reset, data directory or not.
    let Some(root) = crate::autorun::store::configured_root() else {
        if slot.is_none() {
            return (404, NO_BROWSER_OPEN.to_string());
        }
        return (503, NO_DATA_DIRECTORY.to_string());
    };
    let held = slot.is_some();
    let account_before = slot.as_ref().and_then(|s| s.account.clone());
    let timing = crate::browser::timing::Timing::supervised();
    let answer = reset_in_for_assistant(&mut slot, &root, organization, project, &timing).await;
    let answer = crate::ai_bridge::let_go_if_silent(&mut slot, answer).await;
    publish_discovery_in(n, &slot);
    publish_overrides_in(n, &slot);
    if held && slot.is_none() {
        tell_panes_closed_in(n);
    } else if let Some(s) = slot.as_ref() {
        // A sign-in the reset found gone is forgotten: the panes hear that
        // nobody is signed in now, as they hear a replay's sign-in.
        tell_panes_in(n, crate::autorun::replay_to::sign_in_forgotten_event(&account_before, &s.account));
    }
    // A guard the browser would not lift pauses every request: the browser
    // is answered between the assistant's calls too.
    if slot.as_ref().is_some_and(|s| s.cdp.is_guarding_saves()) {
        answer_between_commands_in(n);
    }
    crate::applog::info(format!("Auto Test: the assistant's reset: {}", answer.1));
    answer
}

/// The assistant's reset over `slot` (`reset_for_assistant`), for any held
/// browser, a test's fake included. In order: a held browser that has gone
/// is let go and none is open; the person's browser - one they opened, or
/// one holding a guard they set - is never touched; the assistant's
/// discovery is ended as `end_autorun_discovery` ends it (what it mapped
/// kept, its guard lifted, the browser kept); the other tabs are closed;
/// the dialogs a replay expected or saw are forgotten (one opening later is
/// answered as nobody's); the assistant's own guard is lifted - no case is
/// in play to keep one; the replay's stand and last page change are
/// forgotten (`DiscoveryBrowser::taken_over`); and the home page is loaded
/// (`nav::load_home`), cookies kept. The sign-in still stands only when a
/// replay would have reused it before that load (`replay_to::sign_in_stands`:
/// the account, the lease, the sign-in's cookies) and the home page then
/// shows it (the signed-in marker, a session not refused);
/// otherwise - a home page whose marker never shows included - the account
/// and its cookies' print are forgotten, so the next replay signs in again,
/// and the app log says which condition failed (`NotSignedIn`).
///
/// The order matters: the sign-in's cookies are judged BEFORE the home load
/// (`replay_to::sign_in_stands`, on the page the replay left, as a replay's
/// own reuse check judges them), because the home page - the login page on
/// PeoplesHR - may re-issue a session cookie of the very same sign-in. Only
/// the app's own home load runs between that check and the cookie print
/// taken again after it, so a sign-in that stood still stands; the marker
/// and the refusal are looked at after the load.
/// A home page that does not open answers 502 (503 when the browser did not
/// answer), still saying what was cleaned first.
pub async fn reset_in_for_assistant<B: crate::ai_bridge::DiscoveryBrowser>(
    slot: &mut Option<B>,
    root: &std::path::Path,
    organization: &str,
    project: &str,
    timing: &crate::browser::timing::Timing,
) -> (u16, String) {
    if crate::ai_bridge::forget_gone_browser(slot).await {
        return (404, NO_BROWSER_OPEN.to_string());
    }
    let persons = match slot.as_mut() {
        None => return (404, NO_BROWSER_OPEN.to_string()),
        Some(b) => !b.opened_by_assistant() || *b.parts().guard_owner == Some(GuardOwner::Person),
    };
    if persons {
        return (409, PERSONS_BROWSER_OPEN.to_string());
    }
    // Read before anything changes: with no recipe, nothing is touched.
    let recipe = match crate::autorun::recipe::load_effective_recipe(root, organization, project) {
        Ok(recipe) => recipe,
        Err(why) => return (409, why),
    };
    // A held browser that holds a tag but is in no discovery is cleaned too:
    // `end_discovery_keeping` returns before its own clean-up with none going.
    crate::ai_bridge::clean_up_before_it_goes(slot).await;
    let ended = crate::ai_bridge::end_discovery_keeping(slot, true).await;
    let summary = match ended {
        // Its guard would not lift, so its browser was closed.
        Some(ended) if !ended.kept => {
            return crate::ai_bridge::ended_answer(crate::ai_bridge::DISCOVERY_ENDED_CLOSED, ended.summary, ended.explore);
        }
        Some(ended) => Some(ended.summary),
        None => None,
    };
    let Some(b) = slot.as_mut() else {
        return (404, NO_BROWSER_OPEN.to_string());
    };
    let (lifted, left) = {
        let p = b.parts();
        Driver::close_other_tabs(p.driver).await;
        if let Some(book) = Driver::dialog_book(p.driver) {
            book.disarm();
            book.take_seen();
        }
        // What the assistant changed for testing is taken away: its test
        // headers, and the cookies it set - only those.
        let left = match p.overrides {
            Some(o) => crate::autorun::overrides::undo(p.driver, o).await,
            None => Vec::new(),
        };
        (lift_guard_of(p.driver, p.guarded_case, p.guard_owner).await, left)
    };
    b.taken_over();
    let guard = if lifted { "guard lifted" } else { GUARD_STILL_ON_AT_RESET };
    let p = b.parts();
    // The sign-in's cookies, judged before the home load re-issues any.
    let account = p.signed_in.clone();
    let stands = match account.as_deref() {
        Some(key) => {
            crate::autorun::replay_to::sign_in_stands(p.driver, root, organization, project, key, &account, &*p.lease).await
        }
        None => Err(NotSignedIn::NoAccount),
    };
    // While the sign-in stands, the reset goes back to the page the browser
    // landed on after signing in: the recipe's start page is the login page,
    // and loading it can end the session. With no landing page known it
    // loads the start page, as it always did.
    let mut to = crate::autorun::nav::Home::of(&recipe);
    let mut used_landing = false;
    if stands.is_ok() {
        if let Some(landing) = p.lease.landing() {
            to.start_url = landing.to_string();
            used_landing = true;
        }
    }
    let mut home = crate::autorun::nav::load_home(p.driver, &to, timing).await;
    // A landing page that will not load, or whose signed-in marker never
    // shows (the steps after sign-in can end on a page without it), is
    // forgotten and the start page loaded in its place, in this same reset:
    // a reset never sticks on an address that no longer opens. The sign-in
    // is reported gone only if the start page does not show the marker
    // either.
    if used_landing && !home.ok && !home.harness
        && !home.detail.starts_with(crate::autorun::nav::AFTER_SIGN_IN_STOPPED_AT_HOME)
    {
        p.lease.note_landing(None);
        home = crate::autorun::nav::load_home(p.driver, &crate::autorun::nav::Home::of(&recipe), timing).await;
    }
    // The home page loaded, but its signed-in marker never showed: the
    // sign-in has gone. Neither the page failing to load nor the browser
    // not answering says that.
    let marker_gone = !home.ok && !home.harness && home.detail == crate::autorun::nav::HOME_NEVER_SIGNED_IN;
    // An after_sign_in step that stopped came after the marker showed: the
    // browser is home, signed in, and the sign-in is judged below.
    let loaded = home.ok || (!home.harness && home.detail.starts_with(crate::autorun::nav::AFTER_SIGN_IN_STOPPED_AT_HOME));
    if !loaded && !marker_gone {
        // The sign-in is left as it was (the next replay's own check judges
        // it), but a reason found before the load is not lost.
        if let Err(why) = &stands {
            crate::applog::info(format!(
                "Auto Test: the assistant's reset found the sign-in in doubt before the home page failed to open: {}",
                why.reason()
            ));
        }
        let status = if home.harness { 503 } else { 502 };
        return said_at_reset(status, summary, with_changes_left(reset_failed_sentence(guard, &home.detail), &left));
    }
    let verdict: Result<(), NotSignedIn> = match (stands, account.as_deref()) {
        (Err(why), _) => Err(why),
        _ if marker_gone => Err(NotSignedIn::HomeNeverSignedIn),
        (Ok(_), None) => Err(NotSignedIn::NoAccount),
        (Ok(recipe), Some(key)) => {
            // `load_home` waits for the marker itself only when the recipe
            // has `after_sign_in` steps; otherwise it is looked for here.
            let looked = if recipe.after_sign_in.is_empty() {
                crate::autorun::signin::already_signed_in_why(p.driver, &recipe, Some(key), key, timing, timing.nav_ms).await
            } else if crate::autorun::signin::session_refused(p.driver).await.is_some() {
                Err(NotSignedIn::SessionRefused)
            } else {
                Ok(())
            };
            match looked {
                // Only the app's own home load ran since the cookies were
                // judged: what it re-issued belongs to the same sign-in.
                Ok(()) => {
                    crate::autorun::replay_to::retake_sign_in(p.driver, &recipe.origins(), &mut *p.lease, "the home page").await
                }
                Err(why) => Err(why),
            }
        }
    };
    let said = match (verdict, account) {
        (Ok(()), Some(key)) => reset_sentence(&key).replace("guard lifted", guard),
        (verdict, _) => {
            let why = verdict.err().map(|why| why.reason()).unwrap_or_else(|| NotSignedIn::NoAccount.reason());
            crate::applog::info(format!("Auto Test: the assistant's reset found the sign-in gone: {why}"));
            *p.signed_in = None;
            p.lease.forget_sign_in();
            let gone = sign_in_gone_sentence(&why);
            if lifted {
                gone
            } else {
                format!("{gone} {GUARD_STILL_ON_SENTENCE}")
            }
        }
    };
    said_at_reset(200, summary, with_changes_left(said, &left))
}

/// The reset's sentence `said`, saying after it which test changes it
/// could not take away (`overrides::undo`), when any.
fn with_changes_left(said: String, left: &[String]) -> String {
    if left.is_empty() {
        return said;
    }
    format!(
        "{said} These test changes could not be removed yet: {}. Call reset_autorun_browser again, or with release: true.",
        left.join("; ")
    )
}

/// `/autorun-cookies-clear`, the assistant's `autorun_cookies` clear: a
/// real sign-out in its own browser (`clear_cookies_in_for_assistant`).
/// Refused while a replay runs; the browser's lock is waited for 5 s at
/// most. The panes hear that nobody is signed in now, as they hear the
/// reset's sign-in gone (`sign_in_forgotten_event`).
pub async fn clear_cookies_for_assistant(n: SlotNo) -> (u16, String) {
    if crate::autorun::replay_to::state(n).is_running() {
        return (409, crate::ai_bridge::replay_running_refusal(n));
    }
    let Ok(mut slot) = tokio::time::timeout(crate::ai_bridge::CAPTURE_LOCK_WAIT, session_slot(n).lock()).await else {
        return (409, crate::ai_bridge::OVERRIDES_BUSY.to_string());
    };
    let (answer, event) = clear_cookies_in_for_assistant(n, &mut slot).await;
    let answer = crate::ai_bridge::let_go_if_silent(&mut slot, answer).await;
    publish_overrides_in(n, &slot);
    tell_panes_in(n, event);
    crate::applog::info(format!("Auto Test: the assistant's clear of the cookies answered {}", answer.0));
    answer
}

/// `autorun_cookies`' clear over `slot`: a real sign-out. Every cookie of
/// the app's confirmed site (`overrides::confirmed_origin`, never whatever
/// page shows - an identity provider's cookies are never touched) is
/// deleted, its host's and its parent domains' alike, the sign-in's too;
/// with no confirmed site, nothing is (409). Then the browser is
/// signed in as nobody: the account is forgotten, its cookie fingerprint
/// and lease let go, and the panes hear it (`sign_in_forgotten_event`, as
/// the reset tells them). The test headers go too (spec decision 1). A
/// discovery going keeps going, signed out; no replay carries on from where
/// one stood (`DiscoveryBrowser::taken_over`).
pub async fn clear_cookies_in_for_assistant<B: crate::ai_bridge::DiscoveryBrowser>(
    n: SlotNo,
    slot: &mut Option<B>,
) -> ((u16, String), Option<crate::events::AutorunSessionChanged>) {
    use crate::autorun::overrides as ov;
    if let Err(refused) = crate::ai_bridge::refuse_acting(n, slot).await {
        return (refused, None);
    }
    let Some(b) = slot.as_mut() else {
        return ((404, NO_BROWSER_OPEN.to_string()), None);
    };
    let (host, deleted, failed, before) = {
        let p = b.parts();
        let origin = match ov::confirmed_origin(&*p.driver) {
            Ok(origin) => origin,
            Err(refused) => return (refused, None),
        };
        let host = ov::url_host(&origin).unwrap_or_default();
        let cookies = match ov::cookies_for_host(p.driver, &host).await {
            Ok(c) => c,
            Err(e) => return (ov::browser_failed(e), None),
        };
        let (mut deleted, mut failed) = (0usize, 0usize);
        for c in &cookies {
            let params = serde_json::json!({
                "name": c["name"].as_str().unwrap_or(""),
                "domain": c["domain"].as_str().unwrap_or(""),
                "path": c["path"].as_str().unwrap_or("/"),
            });
            match crate::browser::cdp::Driver::call(p.driver, "Network.deleteCookies", params).await {
                Ok(_) => deleted += 1,
                Err(e @ (crate::browser::cdp::CdpError::Closed | crate::browser::cdp::CdpError::Transport(_))) => {
                    return (ov::browser_failed(e), None)
                }
                Err(_) => failed += 1,
            }
        }
        // Signed out for real: nobody is signed in here now, and the
        // account is free for another browser.
        let before = p.signed_in.take();
        p.lease.let_go();
        if let Some(o) = p.overrides {
            o.cookies.retain(|_, set| !crate::browser::session::cookie_belongs(&set.domain, &host));
            if !o.headers.is_empty() {
                if let Err(e) = crate::browser::cdp::Driver::set_extra_headers(p.driver, &Default::default()).await {
                    crate::applog::warn(format!("Auto Test: the test headers could not be removed at the sign-out: {e}"));
                } else {
                    o.headers.clear();
                }
            }
        }
        (host, deleted, failed, before)
    };
    b.taken_over();
    let event = crate::autorun::replay_to::sign_in_forgotten_event(&before, &None);
    let mut said = format!(
        "Signed out: deleted {deleted} cookie{} of {host}; nobody is signed in here now, the account is let go, and the next replay signs in again. A discovery going keeps going, signed out.",
        if deleted == 1 { "" } else { "s" }
    );
    if failed > 0 {
        said.push_str(&format!(" {failed} cookie{} would not delete.", if failed == 1 { "" } else { "s" }));
    }
    let o = b.parts().overrides.as_deref().cloned().unwrap_or_default();
    (crate::ai_bridge::overrides_answer(said, &o), event)
}

/// Said in place of "guard lifted" when the browser would not lift it: saves
/// stay stopped, and a later call lifts it.
pub const GUARD_STILL_ON_AT_RESET: &str = "guard still on (it would not lift yet)";

/// `GUARD_STILL_ON_AT_RESET` as a sentence of its own, after the reset's
/// sign-in-gone sentence.
pub const GUARD_STILL_ON_SENTENCE: &str = "The guard is still on (it would not lift yet).";

/// What the reset says when it cleaned the browser but the home page did not
/// open (`detail`, from `nav::load_home`): what it did first, then why not.
pub fn reset_failed_sentence(guard: &str, detail: &str) -> String {
    format!(
        "Reset: other tabs closed, dialogs cleared, {guard}, but the home page did not open: {detail}. Try reset_autorun_browser again, or with release: true if the browser is stuck."
    )
}

/// The reset's answer `said` with `status`, after the discovery-ended line
/// when it ended one (`summary` is `Some`), as `{detail, summary}` when that
/// was a mapping run.
fn said_at_reset(
    status: u16,
    summary: Option<Option<crate::autorun::mapping_summary::MappingSummary>>,
    said: String,
) -> (u16, String) {
    match summary {
        Some(Some(summary)) => {
            let detail = format!("{DISCOVERY_ENDED_AT_RESET} {said}");
            (status, serde_json::json!({ "detail": detail, "summary": summary }).to_string())
        }
        Some(None) => (status, format!("{DISCOVERY_ENDED_AT_RESET} {said}")),
        None => (status, said),
    }
}

/// Auto Test's browsers go with the app. A recording - or a Start, a check or
/// a Try still going - is ended the way Cancel ends it, which closes the
/// recording browser; then the supervised browser is closed. Each takes its
/// throwaway profile with it (`close_browser`). Called from the app's exit
/// hook in lib.rs and from an update restart, both of which bound it.
///
/// A Try or a check after Stop only sees the cancel at its next 250 ms poll
/// (`CANCEL_POLL`), and its claim is dropped only once its own browser is
/// already closed - so waiting here for the recorder to be let go is what
/// makes "the browser is gone" true for the caller, not just "a cancel was
/// asked for".
///
/// The browsers API template runs kept signed in (`api_templates::held`)
/// go too, closed off the async threads alongside the rest, so the
/// caller's bound covers them. Then every browser still in the registry
/// (`browser::tree`) is ended, an unattended run's included. Windows kills
/// any that are left when the app's job handles close.
///
/// A Playwright tab repo command still running (`pw_repo::process`) is
/// ended first, its whole job with it.
pub async fn close_autorun_browsers() {
    // The recordings' one short budget runs from here, so the stops below
    // cannot spend it and leave the closes without time.
    let recordings_began = std::time::Instant::now();
    // The Playwright tab's repo command goes first: ending its job is
    // immediate, and nothing below can then hold it past the caller's bound.
    crate::pw_repo::process::stop_all();
    let held = tauri::async_runtime::spawn_blocking(crate::api_templates::held::close_all);
    let _ = crate::commands::autorun_record::auto_run_record_cancel().await;
    while crate::commands::autorun_record::recording_is_going() {
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    for n in SlotNo::all() {
        crate::autorun::replay_to::state(n).stop();
    }
    crate::autorun::setup::stop();
    crate::ai_bridge::stop_all_batches();
    // Every slot's browser, taken in slot order, one lock at a time. Each
    // closes on a blocking thread of its own, so the caller's bound is not
    // spent three times over.
    let mut closing = Vec::new();
    let mut writing = Vec::new();
    for n in SlotNo::all() {
        let mut slot = session_slot(n).lock().await;
        // A recording going is stopped and kept, within a short bound of its
        // own: the exit is never held up for a video.
        let video = crate::ai_bridge::finish_recording_at_exit(&mut slot, crate::ai_bridge::budget_left(EXIT_RECORDING_BOUND, recordings_began.elapsed())).await;
        // A mapping run going keeps its summary, as any other ending does.
        crate::ai_bridge::finish_mapping(&mut slot);
        // An explore session going has its change list closed the same way.
        crate::ai_bridge::finish_explore(&mut slot);
        let session = slot.take();
        drop(slot);
        // Closing waits for the browser's processes to go: on a blocking
        // thread, so the caller's bound around this future still holds.
        if let Some(s) = session {
            closing.push(tauri::async_runtime::spawn_blocking(move || close_session(s)));
        }
        // The video is written only now the close is under way, and on a task
        // of its own: the disk (or a held switch lock) never delays a close.
        if let Some(video) = video {
            writing.push(tauri::async_runtime::spawn(crate::ai_bridge::keep_video(video)));
        }
    }
    for done in closing {
        let _ = done.await;
        crate::applog::info("Auto-run browser closed as the app exits");
    }
    let _ = held.await;
    // Last, every browser the app started that is still running: an
    // unattended run's, which nothing above closes, and any other one.
    // Each is ended as a whole tree, and its profile removed.
    let _ = tauri::async_runtime::spawn_blocking(crate::browser::tree::end_all).await;
    // Last, the recordings' files: nothing above waited for them.
    for done in writing {
        let _ = done.await;
    }
}

/// How long a recording's stop and read may take as the app quits.
pub(crate) const EXIT_RECORDING_BOUND: std::time::Duration = std::time::Duration::from_secs(1);
