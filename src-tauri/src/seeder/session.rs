//! How a slot's signed-in browser, its environment and the trace come
//! together for a clean-up: the cookies for the site, the seeder client, the
//! one lock every trace change goes through, and the clean-up that runs
//! before a slot's browser goes.

use super::cleanup::{clean_up_tag, delete_one};
use super::client::{HttpSeeder, SeederApi};
use super::errors::SeederError;
use super::names::{tag_of, tcm_prefix};
use super::trace::{load, save, trace_path, Deletion, Leftover, Owner, Trace};
use super::types::DeleteReport;
use crate::applog;
use crate::browser::cdp::Driver;
use crate::db::SecretStore;
use crate::environments::Environment;
use crate::modules::Module;
use std::path::Path;
use std::sync::Arc;

/// Said while the environment is not one tests may change.
pub const NOT_A_TEST_ENVIRONMENT: &str = "The seeder only works on an environment marked as a test environment.";

/// Said while the environment has no seeder key.
pub const NO_KEY: &str = "Set the PMS seeder key on the environment's Seeder card first.";

/// Said when the browser would not tell which cookies it holds.
const COOKIES_UNREADABLE: &str = "The Auto Test browser would not say which cookies it holds. Try again.";

/// Everything a clean-up or a tool needs besides the browser: which slot it
/// is, where the app keeps its data, the environment the browser is signed
/// in to and where that environment's seeder key lives. Built by the
/// browser that owns the slot (`DiscoveryBrowser::seeder_cx`), so a test's
/// fake can bring its own.
#[derive(Clone)]
pub struct SeederCx {
    pub slot: u16,
    pub data_dir: std::path::PathBuf,
    pub env: Environment,
    pub store: Arc<dyn SecretStore>,
}

/// The context for the real app's slot `slot`: the active environment, read
/// from the identity-aware data folder, and the Credential Manager. `None`
/// while the Seeder module is off or there is no environment to read - a
/// slot with nothing to clean up never costs a disk read.
pub fn context_for_slot(slot: u16) -> Option<SeederCx> {
    if !crate::modules::on(Module::Seeder) {
        return None;
    }
    let data_dir = crate::autorun::store::shared_root()?;
    let env = crate::environments::read_active(&data_dir).ok()??;
    Some(SeederCx { slot, data_dir, env, store: Arc::new(crate::db::CredentialManager) })
}

/// Every read-change-save of a trace file happens under this one lock, so a
/// tool's tag, a clean-up and the runner's record never overwrite each other.
/// It may be held across one clean-up's requests.
static TRACE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub async fn trace_lock() -> tokio::sync::MutexGuard<'static, ()> {
    TRACE_LOCK.lock().await
}

/// The cookies the browser holds for `site_url`, as a `Cookie` header:
/// `name=value; name=value`. Read through the browser's own connection and
/// never logged or shown.
pub async fn site_cookie_header<D: Driver>(d: &mut D, site_url: &str) -> Result<String, String> {
    let answer = d
        .call("Network.getCookies", serde_json::json!({ "urls": [site_url] }))
        .await
        .map_err(|e| match e {
            crate::browser::cdp::CdpError::Closed => e.to_string(),
            _ => {
                applog::warn("PMS seeder: the browser would not list its cookies");
                COOKIES_UNREADABLE.to_string()
            }
        })?;
    let parts: Vec<String> = answer["cookies"]
        .as_array()
        .map(|all| {
            all.iter()
                .filter_map(|c| Some(format!("{}={}", c["name"].as_str()?, c["value"].as_str().unwrap_or(""))))
                .collect()
        })
        .unwrap_or_default();
    Ok(parts.join("; "))
}

/// The seeder's base address and key for `env`, or the one sentence that
/// says what to do first. Checked in this order: the module, a test
/// environment, a usable address, a saved key.
pub fn ready(env: &Environment, store: &dyn SecretStore, module_on: bool, unlocked: bool) -> Result<(String, String), String> {
    if !module_on {
        return Err(Module::Seeder.off_sentence_for(unlocked));
    }
    if !env.test_environment {
        return Err(NOT_A_TEST_ENVIRONMENT.to_string());
    }
    let base = super::address::pms_base(&env.start_url, &env.seeder.pms_address)?;
    let key = crate::commands::environments::seeder_key_with(store, &env.id)
        .filter(|k| !k.trim().is_empty())
        .ok_or_else(|| NO_KEY.to_string())?;
    Ok((base, key))
}

/// A seeder client for `env` that speaks with the browser's session: the
/// cookies come from `d`, which must be signed in to the site.
pub async fn open_api<D: Driver>(d: &mut D, env: &Environment, store: &dyn SecretStore) -> Result<HttpSeeder, String> {
    let (base, key) = ready(env, store, crate::modules::on(Module::Seeder), crate::extras::unlocked())?;
    let cookies = site_cookie_header(d, &base).await?;
    Ok(HttpSeeder::new(base, cookies, key))
}

/// Delete what the tags this slot holds made, before its browser goes: its
/// cookies still work now. Nothing to do (and no request made) when the slot
/// holds no open tag. Never fails: the outcome goes to the trace and the log,
/// and a tag that could not be cleaned is closed with its leftover recorded,
/// so the next session in the slot starts with a tag of its own.
pub async fn clean_up_slot<D: Driver>(d: &mut D, root_data: &Path, env: &Environment, store: &dyn SecretStore, slot: u16) {
    // What this slot's replays kept goes with the browser, whether or not
    // there is a tag left to clean.
    super::case::forget_slot(slot);
    let _held = trace_lock().await;
    let file = trace_path(root_data, &env.id);
    let mut trace = load(&file);
    let mine = Owner::Session { slot };
    let tags: Vec<String> = trace.open_tags().iter().filter(|t| t.owner == mine).map(|t| t.tag.clone()).collect();
    if tags.is_empty() {
        return;
    }
    let now = crate::cache::now_ms();
    match open_api(d, env, store).await {
        Ok(api) => {
            for tag in &tags {
                let out = clean_up_tag(&api, &mut trace, tag, mine.clone(), now).await;
                applog::info(format!(
                    "PMS seeder clean-up for a session: {} cycle(s) deleted, {} left",
                    out.deleted.len(),
                    out.leftovers.len()
                ));
            }
        }
        Err(why) => {
            for tag in &tags {
                trace.leftovers.push(Leftover {
                    cycle_id: None,
                    name: String::new(),
                    tag: tag.clone(),
                    reason: why.clone(),
                    at_ms: now,
                });
            }
            trace.trim();
            applog::warn("PMS seeder clean-up for a session could not start");
        }
    }
    for tag in &tags {
        trace.close(tag, now);
    }
    if let Err(e) = save(&file, &trace) {
        applog::warn(format!("PMS seeder trace could not be saved: {e}"));
    }
}

/// Delete (or dry-run) one cycle that carries a tag this trace issued, and
/// keep the trace true: a real delete drops the leftover it was and records
/// who deleted it. `by` is the person (the panel) or the session (a tool).
pub async fn delete_and_record<S: SeederApi>(
    api: &S,
    data_dir: &Path,
    env_id: &str,
    cycle_id: i64,
    dry_run: bool,
    by: Owner,
    now_ms: u64,
) -> Result<DeleteReport, String> {
    let _held = trace_lock().await;
    let file = trace_path(data_dir, env_id);
    let mut trace = load(&file);
    let report = delete_one(api, &trace, cycle_id, dry_run).await?;
    if !dry_run {
        trace.leftovers.retain(|l| l.cycle_id != Some(cycle_id));
        trace.deletions.push(Deletion { cycle_id, name: report.name.clone(), total_rows: report.total_rows, at_ms: now_ms, by });
        trace.trim();
        if let Err(e) = save(&file, &trace) {
            applog::warn(format!("PMS seeder trace could not be saved: {e}"));
        }
    }
    Ok(report)
}

/// One live cycle with a TCM tag from this machine's trace.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct TaggedCycle {
    pub id: i64,
    pub name: String,
    pub status: String,
    pub owner: String,
}

/// The live cycles whose names carry a TCM tag this trace knows, each marked
/// by whose tag it is: `slot`'s (this session), another open tag's, or a
/// closed one. Names with a tag the trace never issued are left out.
pub async fn list_tagged<S: SeederApi>(api: &S, data_dir: &Path, env_id: &str, slot: u16) -> Result<Vec<TaggedCycle>, SeederError> {
    let health = api.health().await?;
    let cycles = api.list_cycles(&tcm_prefix(&health.name_prefix)).await?;
    let _held = trace_lock().await;
    let trace: Trace = load(&trace_path(data_dir, env_id));
    let mine = Owner::Session { slot };
    Ok(cycles
        .into_iter()
        .filter_map(|c| {
            let tag = tag_of(&c.name, &health.name_prefix)?;
            let issued = trace.tags.iter().find(|t| t.tag == tag)?;
            let owner = match (issued.closed_ms, &issued.owner) {
                (Some(_), _) => "closed",
                (None, o) if *o == mine => "this session",
                (None, _) => "another TCM case or session",
            };
            Some(TaggedCycle { id: c.id, name: c.name, status: c.status, owner: owner.to_string() })
        })
        .collect())
}
