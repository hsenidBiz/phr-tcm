//! The environment's Seeder card: test the connection, read the trace, find
//! the cycles a clean-up left behind and delete one. Every command speaks to
//! the PMS seeder with the sign-in of the person's own Auto Test browser, and
//! only ever touches cycles whose names end in a tag this machine issued.
//! Refused while the module is off, and the key's two commands with it.
//!
//! The `_in` and `_with` functions take the module's state, the browser and
//! the data folder explicitly, so a test can bring a fake of each; the thin
//! commands below them are what the webview calls.

use crate::ai_bridge::DiscoveryBrowser;
use crate::db::SecretStore;
use crate::environments::Environment;
use crate::modules::{self, Module};
use crate::seeder::client::{HttpSeeder, SeederApi};
use crate::seeder::errors::SeederError;
use crate::seeder::names::{tag_of, tcm_prefix};
use crate::seeder::session::{delete_and_record, open_api, trace_lock};
use crate::seeder::trace::{load, trace_path, Owner, Trace};
use crate::seeder::types::CycleSummary;
use std::path::Path;
use std::sync::OnceLock;

/// Said when no browser of the person's is signed in to the environment.
pub const SIGN_IN_FIRST: &str = "Sign in to this environment in Auto Test first.";

/// Said for a cycle that is not one TCM left behind: its run is still going,
/// or it is not one TCM made.
pub const NOT_A_LEFTOVER: &str = "That cycle is not a leftover: TCM only deletes the cycles it made, once their run is over.";

/// Said when a cycle number is not a whole number.
const BAD_CYCLE: &str = "That is not a cycle number.";

/// Said when the environment is not in the list.
const NO_SUCH_ENVIRONMENT: &str = "That environment is not there any more.";

/// How many recent deletions the panel is told about.
const RECENT_DELETIONS: usize = 50;

/// What a test of the connection found.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct SeederStatus {
    pub up: bool,
    /// The site's name prefix; empty unless the seeder is up.
    pub prefix: String,
    /// The seeder's version; empty unless it is up.
    pub version: String,
    /// One sentence: what is up, or what to do first.
    pub message: String,
}

/// A tag this app issued that nothing has cleaned up yet.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct OpenTagView {
    pub tag: String,
    /// Whose it is: "a case run", "a browser session" or "you".
    pub owner: String,
    pub issued_ms: f64,
    /// Issued before this launch of the app: whatever it was for is over.
    pub from_earlier_start: bool,
}

/// A cycle, or a tag, that a clean-up could not delete.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct LeftoverView {
    /// Absent for a tag whose clean-up never got as far as the cycles.
    pub cycle_id: Option<f64>,
    pub name: String,
    pub tag: String,
    pub reason: String,
    pub at_ms: f64,
}

/// One cycle that was deleted.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct DeletionView {
    pub cycle_id: f64,
    pub name: String,
    pub total_rows: f64,
    pub at_ms: f64,
    /// Who deleted it: "a case run", "a browser session" or "you".
    pub by: String,
}

/// What the panel shows without asking the seeder anything.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct SeederTraceView {
    pub open_tags: Vec<OpenTagView>,
    pub leftovers: Vec<LeftoverView>,
    /// The latest first, at most 50.
    pub deletions: Vec<DeletionView>,
}

/// A live cycle.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct SeederCycle {
    pub id: f64,
    pub name: String,
    pub status: String,
}

/// Rows one table loses (or would lose) with a cycle.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct SeederTableRows {
    pub table: String,
    pub rows: f64,
}

/// The seeder's own account of a delete, or of what a delete would remove.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct SeederDeleteReport {
    pub cycle_id: f64,
    pub name: String,
    pub dry_run: bool,
    pub total_rows: f64,
    pub tables: Vec<SeederTableRows>,
}

/// When this launch of the app began. Set at start-up (`note_start`), and at
/// the first call if nothing set it, so a tag issued earlier than that reads
/// as left by a previous start.
static STARTED_MS: OnceLock<u64> = OnceLock::new();

pub fn note_start() {
    let _ = STARTED_MS.set(crate::cache::now_ms());
}

fn started_ms() -> u64 {
    *STARTED_MS.get_or_init(crate::cache::now_ms)
}

/// `Err` with the module's refusal sentence unless it is `on`.
fn offered(on: bool) -> Result<(), String> {
    modules::require(Module::Seeder, on)
}

/// Save an environment's seeder key, once the module is on.
pub fn set_key_gated(on: bool, root: &Path, store: &dyn SecretStore, id: &str, key: &str) -> Result<(), String> {
    offered(on)?;
    super::environments::set_seeder_key_with(root, store, id, key)
}

/// Remove an environment's seeder key, once the module is on.
pub fn clear_key_gated(on: bool, root: &Path, store: &dyn SecretStore, id: &str) -> Result<(), String> {
    offered(on)?;
    super::environments::clear_seeder_key_with(root, store, id)
}

fn owner_label(o: &Owner) -> &'static str {
    match o {
        Owner::CaseRun { .. } => "a case run",
        Owner::Session { .. } => "a browser session",
        Owner::Person => "you",
    }
}

/// A whole-number cycle id from the webview's number.
fn cycle_id_of(n: f64) -> Result<i64, String> {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
        Ok(n as i64)
    } else {
        Err(BAD_CYCLE.to_string())
    }
}

fn cycle_view(c: &CycleSummary) -> SeederCycle {
    SeederCycle { id: c.id as f64, name: c.name.clone(), status: c.status.clone() }
}

/// The trace as the panel shows it: open tags, leftovers and the latest
/// deletions, with no cycle body and no secret in it.
pub fn trace_view(trace: &Trace, started_ms: u64) -> SeederTraceView {
    let open_tags = trace
        .open_tags()
        .into_iter()
        .map(|t| OpenTagView {
            tag: t.tag.clone(),
            owner: owner_label(&t.owner).to_string(),
            issued_ms: t.issued_ms as f64,
            from_earlier_start: t.issued_ms < started_ms,
        })
        .collect();
    let leftovers = trace
        .leftovers
        .iter()
        .map(|l| LeftoverView {
            cycle_id: l.cycle_id.map(|i| i as f64),
            name: l.name.clone(),
            tag: l.tag.clone(),
            reason: l.reason.clone(),
            at_ms: l.at_ms as f64,
        })
        .collect();
    let mut deletions: Vec<_> = trace.deletions.iter().collect();
    deletions.sort_by_key(|d| std::cmp::Reverse(d.at_ms));
    let deletions = deletions
        .into_iter()
        .take(RECENT_DELETIONS)
        .map(|d| DeletionView {
            cycle_id: d.cycle_id as f64,
            name: d.name.clone(),
            total_rows: d.total_rows as f64,
            at_ms: d.at_ms as f64,
            by: owner_label(&d.by).to_string(),
        })
        .collect();
    SeederTraceView { open_tags, leftovers, deletions }
}

/// The live cycles among `cycles` that a clean-up left behind: their tag is
/// in this machine's trace and is closed, or is open but was issued before
/// this launch of the app. A tag the trace never issued is left out, and so
/// is one a running case or session still holds.
pub fn leftover_cycles(cycles: &[CycleSummary], site_prefix: &str, trace: &Trace, started_ms: u64) -> Vec<CycleSummary> {
    cycles
        .iter()
        .filter(|c| {
            let Some(tag) = tag_of(&c.name, site_prefix) else { return false };
            trace.tags.iter().any(|t| t.tag == tag && (t.closed_ms.is_some() || t.issued_ms < started_ms))
        })
        .cloned()
        .collect()
}

/// A seeder client for `env` on the person's own browser, which must be
/// signed in to it. Outer `Err`: sign in first. Inner `Err`: the sentence
/// that says what the seeder needs before it can answer.
async fn api_for<B: DiscoveryBrowser>(
    slot: &mut Option<B>,
    env: &Environment,
    active: bool,
    store: &dyn SecretStore,
) -> Result<Result<HttpSeeder, String>, String> {
    if !active {
        return Err(SIGN_IN_FIRST.to_string());
    }
    let Some(browser) = slot.as_mut() else {
        return Err(SIGN_IN_FIRST.to_string());
    };
    let parts = browser.parts();
    if parts.signed_in.is_none() {
        return Err(SIGN_IN_FIRST.to_string());
    }
    Ok(open_api(parts.driver, env, store).await)
}

/// Ask the seeder's health through the signed-in browser. Everything the
/// seeder says (up, not switched on, refused the key) is an answer; only a
/// missing sign-in is an error, so the card can say what to do first.
pub async fn test_connection_in<B: DiscoveryBrowser>(
    on: bool,
    slot: &mut Option<B>,
    env: &Environment,
    active: bool,
    store: &dyn SecretStore,
) -> Result<SeederStatus, String> {
    offered(on)?;
    let api = api_for(slot, env, active, store).await?;
    test_with_api(on, api).await
}

/// `test_connection_in` once the client is built: the browser is let go
/// before this talks to the seeder.
pub async fn test_with_api(on: bool, api: Result<HttpSeeder, String>) -> Result<SeederStatus, String> {
    offered(on)?;
    let down = |why: String| SeederStatus { up: false, prefix: String::new(), version: String::new(), message: why };
    let api = match api {
        Ok(api) => api,
        Err(why) => return Ok(down(why)),
    };
    Ok(match api.health().await {
        Ok(h) => SeederStatus { up: true, prefix: h.name_prefix, version: h.version, message: "The PMS seeder is up.".to_string() },
        Err(e) => down(e.sentence()),
    })
}

/// The trace for `env_id`, read under the trace lock.
pub async fn trace_with(on: bool, data_dir: &Path, env_id: &str, started_ms: u64) -> Result<SeederTraceView, String> {
    offered(on)?;
    known_environment(data_dir, env_id)?;
    let _held = trace_lock().await;
    Ok(trace_view(&load(&trace_path(data_dir, env_id)), started_ms))
}

/// `Err` unless `env_id` is an environment in the list: an id is never put
/// in a path before this has looked at it.
fn known_environment(data_dir: &Path, env_id: &str) -> Result<(), String> {
    let file = crate::environments::load_or_init(data_dir, None)?;
    if file.environments.iter().any(|e| e.id == env_id) {
        Ok(())
    } else {
        Err(NO_SUCH_ENVIRONMENT.to_string())
    }
}

/// The live cycles a clean-up left behind, newest first.
pub async fn find_leftovers_in<B: DiscoveryBrowser>(
    on: bool,
    slot: &mut Option<B>,
    env: &Environment,
    active: bool,
    store: &dyn SecretStore,
    data_dir: &Path,
    started_ms: u64,
) -> Result<Vec<SeederCycle>, String> {
    offered(on)?;
    let api = api_for(slot, env, active, store).await??;
    find_with_api(on, &api, data_dir, &env.id, started_ms).await
}

/// `find_leftovers_in` once the client is built.
pub async fn find_with_api(on: bool, api: &HttpSeeder, data_dir: &Path, env_id: &str, started_ms: u64) -> Result<Vec<SeederCycle>, String> {
    offered(on)?;
    let found = leftovers_of(api, data_dir, env_id, started_ms).await.map_err(|e| e.sentence())?;
    let mut out: Vec<SeederCycle> = found.iter().map(cycle_view).collect();
    out.sort_by(|a, b| b.id.total_cmp(&a.id));
    Ok(out)
}

async fn leftovers_of<S: SeederApi>(api: &S, data_dir: &Path, env_id: &str, started_ms: u64) -> Result<Vec<CycleSummary>, SeederError> {
    let health = api.health().await?;
    let cycles = api.list_cycles(&tcm_prefix(&health.name_prefix)).await?;
    let _held = trace_lock().await;
    let file = trace_path(data_dir, env_id);
    let mut trace = load(&file);
    if reconcile(&mut trace, &cycles, &health.name_prefix, started_ms, crate::cache::now_ms()) {
        if let Err(e) = crate::seeder::trace::save(&file, &trace) {
            crate::applog::warn(format!("PMS seeder trace could not be saved: {e}"));
        }
    }
    Ok(leftover_cycles(&cycles, &health.name_prefix, &trace, started_ms))
}

/// Make the trace agree with the site's live cycles: a recorded leftover whose
/// cycle (or, for a leftover of a whole tag, whose every cycle) is no longer
/// there is settled and dropped, and an open tag from an earlier start with no
/// live cycle is closed. Returns whether anything changed.
fn reconcile(trace: &mut Trace, cycles: &[CycleSummary], site_prefix: &str, started_ms: u64, now_ms: u64) -> bool {
    let live_ids: std::collections::HashSet<i64> = cycles.iter().map(|c| c.id).collect();
    let live_tags: std::collections::HashSet<&str> = cycles.iter().filter_map(|c| tag_of(&c.name, site_prefix)).collect();
    let before = trace.leftovers.len();
    trace.leftovers.retain(|l| match l.cycle_id {
        Some(id) => live_ids.contains(&id),
        None => live_tags.contains(l.tag.as_str()),
    });
    let mut changed = trace.leftovers.len() != before;
    let stale: Vec<String> = trace
        .open_tags()
        .into_iter()
        .filter(|t| t.issued_ms < started_ms && !live_tags.contains(t.tag.as_str()))
        .map(|t| t.tag.clone())
        .collect();
    for tag in stale {
        trace.close(&tag, now_ms);
        changed = true;
    }
    changed
}

/// Delete (or, with `dry_run`, only measure) one leftover cycle, and record
/// the person as the one who deleted it.
#[allow(clippy::too_many_arguments)]
pub async fn delete_cycle_in<B: DiscoveryBrowser>(
    on: bool,
    slot: &mut Option<B>,
    env: &Environment,
    active: bool,
    store: &dyn SecretStore,
    data_dir: &Path,
    started_ms: u64,
    cycle_id: f64,
    dry_run: bool,
    now_ms: u64,
) -> Result<SeederDeleteReport, String> {
    offered(on)?;
    cycle_id_of(cycle_id)?;
    let api = api_for(slot, env, active, store).await??;
    delete_with_api(on, &api, data_dir, &env.id, started_ms, cycle_id, dry_run, now_ms).await
}

/// `delete_cycle_in` once the client is built.
#[allow(clippy::too_many_arguments)]
pub async fn delete_with_api(
    on: bool,
    api: &HttpSeeder,
    data_dir: &Path,
    env_id: &str,
    started_ms: u64,
    cycle_id: f64,
    dry_run: bool,
    now_ms: u64,
) -> Result<SeederDeleteReport, String> {
    offered(on)?;
    let id = cycle_id_of(cycle_id)?;
    let left = leftovers_of(api, data_dir, env_id, started_ms).await.map_err(|e| e.sentence())?;
    if !left.iter().any(|c| c.id == id) {
        return Err(NOT_A_LEFTOVER.to_string());
    }
    let report = delete_and_record(api, data_dir, env_id, id, dry_run, Owner::Person, now_ms).await?;
    crate::applog::info(format!(
        "PMS seeder: a person {} a cycle ({} rows)",
        if dry_run { "measured" } else { "deleted" },
        report.total_rows
    ));
    Ok(SeederDeleteReport {
        cycle_id: report.cycle_id as f64,
        name: report.name,
        dry_run: report.dry_run,
        total_rows: report.total_rows as f64,
        tables: report.deleted.into_iter().map(|t| SeederTableRows { table: t.table, rows: t.rows as f64 }).collect(),
    })
}

/// The data folder, the environment `env_id` and whether it is the active one.
fn environment_of(env_id: &str) -> Result<(std::path::PathBuf, Environment, bool), String> {
    let root = crate::autorun::store::shared_root().ok_or_else(|| super::autorun::NO_DATA_DIRECTORY.to_string())?;
    let file = crate::environments::load_or_init(&root, None)?;
    let active = file.active == env_id;
    let env = file.environments.into_iter().find(|e| e.id == env_id).ok_or_else(|| NO_SUCH_ENVIRONMENT.to_string())?;
    Ok((root, env, active))
}

/// The person's own browser, unless something else is using it.
async fn person_browser(
) -> Result<tokio::sync::MutexGuard<'static, Option<super::autorun::Session>>, String> {
    let main = crate::autorun::slots::SlotNo::MAIN;
    if let Some((_, busy)) = crate::ai_bridge::unattended_run_is_using_the_browser() {
        return Err(busy);
    }
    if let Some((_, going)) = crate::ai_bridge::replay_is_holding_the_browser(main) {
        return Err(going);
    }
    Ok(super::autorun::session_slot(main).lock().await)
}

/// The seeder client for `env`, built from the person's browser while its
/// slot is held and let go of before any request is made.
async fn client_for(env: &Environment, active: bool, store: &dyn SecretStore) -> Result<Result<HttpSeeder, String>, String> {
    let mut slot = person_browser().await?;
    api_for(&mut slot, env, active, store).await
}

/// Whether the seeder answers for this environment, through the browser
/// signed in to it.
#[tauri::command]
#[specta::specta]
pub async fn seeder_test_connection(secrets: tauri::State<'_, crate::db::DbSecrets>, env_id: String) -> Result<SeederStatus, String> {
    offered(modules::on(Module::Seeder))?;
    let (_, env, active) = environment_of(&env_id)?;
    let api = client_for(&env, active, &*secrets.0).await?;
    test_with_api(true, api).await
}

/// The tags still open, the leftovers and the latest deletions for this
/// environment.
#[tauri::command]
#[specta::specta]
pub async fn seeder_trace(env_id: String) -> Result<SeederTraceView, String> {
    offered(modules::on(Module::Seeder))?;
    let root = crate::autorun::store::shared_root().ok_or_else(|| super::autorun::NO_DATA_DIRECTORY.to_string())?;
    trace_with(true, &root, &env_id, started_ms()).await
}

/// The live cycles a clean-up left behind in this environment.
#[tauri::command]
#[specta::specta]
pub async fn seeder_find_leftovers(secrets: tauri::State<'_, crate::db::DbSecrets>, env_id: String) -> Result<Vec<SeederCycle>, String> {
    offered(modules::on(Module::Seeder))?;
    let (root, env, active) = environment_of(&env_id)?;
    let api = client_for(&env, active, &*secrets.0).await?;
    find_with_api(true, &api?, &root, &env.id, started_ms()).await
}

/// Delete one leftover cycle, or with `dry_run` only say what it would
/// remove. The deletion is permanent.
#[tauri::command]
#[specta::specta]
pub async fn seeder_delete_cycle(
    secrets: tauri::State<'_, crate::db::DbSecrets>,
    env_id: String,
    cycle_id: f64,
    dry_run: bool,
) -> Result<SeederDeleteReport, String> {
    offered(modules::on(Module::Seeder))?;
    let (root, env, active) = environment_of(&env_id)?;
    let api = client_for(&env, active, &*secrets.0).await?;
    delete_with_api(true, &api?, &root, &env.id, started_ms(), cycle_id, dry_run, crate::cache::now_ms()).await
}
