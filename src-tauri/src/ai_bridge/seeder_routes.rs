//! The Seeder module's tools: `get_cycle_cleanup`, `list_cleanup_cycles` and
//! `delete_cleanup_cycle`, and the guide topic. Every call speaks to the PMS
//! seeder with the cookies of the caller's own Auto Test browser, and only
//! ever touches cycles whose names end in a tag this machine issued. The
//! `_in` functions take the browser slot and the context explicitly, so a
//! test can bring a fake of each; the thin wrappers below them are what the
//! router calls.

use super::*;
use crate::seeder::names::example_name;
use crate::seeder::session::{delete_and_record, list_tagged, open_api, trace_lock, SeederCx};
use crate::seeder::trace::{load, save, trace_path, Owner};

/// Said when there is no environment to read the seeder settings from.
pub const NO_ENVIRONMENT: &str = "No environment is selected yet - choose one under Environments first.";

/// Said at the end of an answer that says the seeder is not up: nothing was
/// issued, so nothing would be cleaned up.
const NOT_UP_NOTE: &str = "No tag was issued: do not create performance cycles until the status is up.";

/// Said with a tag: how to name the cycles and what happens to them.
const TAG_NOTE: &str = "Give every performance cycle you create a name that matches name_pattern (typing the example name is enough). TCM deletes the cycles that carry this tag when you end the discovery or explore session, close the browser or reset it; delete_cleanup_cycle deletes one earlier, with dry_run true first to see what it would remove.";

/// Said when the tag could not be written down: a tag nobody recorded is a
/// tag nothing would clean up.
const TAG_NOT_KEPT: &str = "TCM could not record the tag, so it did not hand one out. Settings, Logs has the details.";

fn not_up(why: String) -> (u16, String) {
    (200, serde_json::json!({ "status": why, "note": NOT_UP_NOTE }).to_string())
}

/// `get_cycle_cleanup`: the seeder's status for the environment the slot's
/// browser is signed in to, the site's prefix and this session's tag, issued
/// on the first call and the same on every call after it.
pub async fn get_cycle_cleanup_in<B: DiscoveryBrowser>(slot: &mut Option<B>, cx: &SeederCx) -> (u16, String) {
    let answer = match slot.as_mut() {
        None => return (409, NO_SUPERVISED_BROWSER.to_string()),
        Some(b) => cycle_cleanup(b.parts().driver, cx).await,
    };
    let_go_if_silent(slot, answer).await
}

async fn cycle_cleanup<D: crate::browser::cdp::Driver>(d: &mut D, cx: &SeederCx) -> (u16, String) {
    use crate::seeder::client::SeederApi;
    let api = match open_api(d, &cx.env, &*cx.store).await {
        Ok(api) => api,
        Err(why) => return not_up(why),
    };
    let health = match api.health().await {
        Ok(h) => h,
        Err(e) => return not_up(e.sentence()),
    };
    let _held = trace_lock().await;
    let file = trace_path(&cx.data_dir, &cx.env.id);
    let mut trace = load(&file);
    let mine = Owner::Session { slot: cx.slot };
    // An open tag already in this slot is reused, even one an earlier session
    // left behind: intended, it cleans the old cycles sooner.
    let tag = match trace.open_tags().iter().find(|t| t.owner == mine) {
        Some(t) => t.tag.clone(),
        None => {
            let tag = trace.issue(mine, crate::cache::now_ms());
            trace.trim();
            if let Err(e) = save(&file, &trace) {
                crate::applog::warn(format!("PMS seeder trace could not be saved: {e}"));
                return (409, TAG_NOT_KEPT.to_string());
            }
            tag
        }
    };
    let prefix = health.name_prefix;
    let answer = serde_json::json!({
        "status": "up",
        "prefix": prefix,
        "tag": tag,
        "name_pattern": format!("{prefix}TCM <anything> {tag}"),
        "example": example_name(&prefix, &tag),
        "note": TAG_NOTE,
    });
    (200, answer.to_string())
}

/// `list_cleanup_cycles`: the live cycles that carry a TCM tag from this
/// machine's trace, each marked by whose tag it is.
pub async fn list_cleanup_cycles_in<B: DiscoveryBrowser>(slot: &mut Option<B>, cx: &SeederCx) -> (u16, String) {
    let answer = match slot.as_mut() {
        None => return (409, NO_SUPERVISED_BROWSER.to_string()),
        Some(b) => match open_api(b.parts().driver, &cx.env, &*cx.store).await {
            Err(why) => (409, why),
            Ok(api) => match list_tagged(&api, &cx.data_dir, &cx.env.id, cx.slot).await {
                Ok(cycles) => (200, serde_json::json!({ "cycles": cycles }).to_string()),
                Err(e) => (409, e.sentence()),
            },
        },
    };
    let_go_if_silent(slot, answer).await
}

/// `delete_cleanup_cycle`: one cycle, only if its name ends in a tag this
/// machine issued, with the seeder's own report of what it removed (or, with
/// `dry_run`, would remove).
pub async fn delete_cleanup_cycle_in<B: DiscoveryBrowser>(slot: &mut Option<B>, cx: &SeederCx, body: &str) -> (u16, String) {
    const SHAPE: &str = "{ \"cycle_id\": 123, \"dry_run\": true }";
    let parsed = match serde_json::from_str::<serde_json::Value>(if body.trim().is_empty() { "{}" } else { body }) {
        Ok(v) => v,
        Err(e) => return (400, format!("that is not readable JSON: {e}. Expected {SHAPE}.")),
    };
    let cycle_id = match &parsed["cycle_id"] {
        serde_json::Value::Number(n) => n.as_i64(),
        serde_json::Value::String(s) => s.trim().parse().ok(),
        _ => None,
    };
    let Some(cycle_id) = cycle_id else {
        return (400, format!("this call needs a \"cycle_id\" (a whole number). Expected {SHAPE}."));
    };
    let dry_run = parsed["dry_run"].as_bool().unwrap_or(false);
    let answer = match slot.as_mut() {
        None => return (409, NO_SUPERVISED_BROWSER.to_string()),
        Some(b) => match open_api(b.parts().driver, &cx.env, &*cx.store).await {
            Err(why) => (409, why),
            Ok(api) => {
                let by = Owner::Session { slot: cx.slot };
                match delete_and_record(&api, &cx.data_dir, &cx.env.id, cycle_id, dry_run, by, crate::cache::now_ms()).await {
                    Ok(report) => {
                        crate::applog::info(format!(
                            "PMS seeder: the assistant {} cycle {cycle_id} ({} rows)",
                            if dry_run { "tried deleting" } else { "deleted" },
                            report.total_rows
                        ));
                        (200, serde_json::to_string(&report).unwrap_or_default())
                    }
                    Err(why) => (409, why),
                }
            }
        },
    };
    let_go_if_silent(slot, answer).await
}

/// The slot's session lock and the context, refused at once while an
/// unattended run or a replay holds the browser, as every read of it is.
async fn held(
    n: SlotNo,
) -> Result<(tokio::sync::MutexGuard<'static, Option<crate::commands::autorun::Session>>, SeederCx), (u16, String)> {
    if let Some(busy) = unattended_run_is_using_the_browser() {
        return Err(busy);
    }
    if let Some(going) = replay_is_holding_the_browser(n) {
        return Err(going);
    }
    let cx = crate::seeder::session::context_for_slot(n.index() as u16).ok_or((409, NO_ENVIRONMENT.to_string()))?;
    Ok((crate::commands::autorun::session_slot(n).lock().await, cx))
}

/// `/seeder-cleanup`, for the browser in slot `n`.
pub(crate) async fn seeder_cleanup(n: SlotNo) -> (u16, String) {
    let (mut slot, cx) = match held(n).await {
        Ok(held) => held,
        Err(refused) => return refused,
    };
    let answer = get_cycle_cleanup_in(&mut slot, &cx).await;
    crate::commands::autorun::publish_discovery_in(n, &slot);
    answer
}

/// `/seeder-cycles`, for the browser in slot `n`.
pub(crate) async fn seeder_cycles(n: SlotNo) -> (u16, String) {
    let (mut slot, cx) = match held(n).await {
        Ok(held) => held,
        Err(refused) => return refused,
    };
    let answer = list_cleanup_cycles_in(&mut slot, &cx).await;
    crate::commands::autorun::publish_discovery_in(n, &slot);
    answer
}

/// `/seeder-cycle-drop`, for the browser in slot `n`.
pub(crate) async fn seeder_cycle_drop(n: SlotNo, body: &str) -> (u16, String) {
    let (mut slot, cx) = match held(n).await {
        Ok(held) => held,
        Err(refused) => return refused,
    };
    let answer = delete_cleanup_cycle_in(&mut slot, &cx, body).await;
    crate::commands::autorun::publish_discovery_in(n, &slot);
    answer
}

/// `/seeder-guide`: the `seeder` guide topic. A constant, so nothing here can fail.
pub(crate) fn seeder_guide_route() -> (u16, String) {
    (200, crate::autorun::guide::seeder_guide())
}
