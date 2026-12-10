//! The `/skills/` routes: the skill tools' door into the skill handlers
//! (`skills::workspace`, `skills::draw`, `skills::ask`...). Each is a thin
//! wrapper: the handler already checks what it owns (the feature name, the
//! sign-in, the organization). What a route adds is the body, the workspace
//! folder and the work off the async threads. Each has an `_in` twin that takes
//! the folder, so a test never touches the process-wide roots.

use super::*;
use crate::skills::ask::{AskOutcome, ASK_TIMEOUT_SECS, BUSY, TIMED_OUT};
use crate::skills::workspace::common::{reply as error, sign_in_first};
use crate::skills::workspace::valid_feature;
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

const BAD_FEATURE: &str = "feature is the workspace name skill_setup returned";
const NOT_AN_OBJECT: &str = "the body must be a JSON object";
const FILES_OUTSIDE: &str = "each file must be a path inside the workspace";

fn work_root() -> Result<std::path::PathBuf, (u16, String)> {
    crate::skills::runtime::work_root().map_err(|e| error(503, &e))
}

fn library_root() -> Result<std::path::PathBuf, (u16, String)> {
    crate::skills::runtime::library_root().map_err(|e| error(503, &e))
}

/// A blocking job run off the async threads. A job that panicked is a 500.
async fn off_thread<F: FnOnce() -> (u16, String) + Send + 'static>(job: F) -> (u16, String) {
    match tokio::task::spawn_blocking(job).await {
        Ok(answer) => answer,
        Err(e) => {
            crate::applog::warn(format!("skills: a route's work stopped: {e}"));
            error(500, "That could not be done. Settings → Logs has the details.")
        }
    }
}

/// `GET /skills/get?name=`: the installed skill's text.
pub async fn skills_get(target: &str) -> (u16, String) {
    match library_root() {
        Ok(root) => skills_get_in(&root, target).await,
        Err(refused) => refused,
    }
}

pub async fn skills_get_in(library_root: &Path, target: &str) -> (u16, String) {
    let Some(name) = q(target, "name").filter(|n| !n.trim().is_empty()) else {
        return error(400, "name is the skill's name, as the installed list shows it");
    };
    let root = library_root.to_path_buf();
    off_thread(move || crate::skills::skill_text::skill_text(&root, name.trim())).await
}

/// `POST /skills/setup`: the signed-in org and project, never the body's.
pub async fn skills_setup(ctx: &BridgeContext, client: Option<&crate::ado::AdoClient>, body: &str) -> (u16, String) {
    match work_root() {
        Ok(root) => skills_setup_in(ctx, client, &root, body).await,
        Err(refused) => refused,
    }
}

pub async fn skills_setup_in(
    ctx: &BridgeContext,
    client: Option<&crate::ado::AdoClient>,
    work_root: &Path,
    body: &str,
) -> (u16, String) {
    match client {
        Some(c) => crate::skills::workspace::setup_read::skill_setup_in(c, work_root, &ctx.org, &ctx.project, body).await,
        None => sign_in_first(),
    }
}

/// `GET /skills/status?feature=[&check_wiki=true]`: with `check_wiki`, the signed-in organization's wiki.
pub async fn skills_status(ctx: &BridgeContext, client: Option<&crate::ado::AdoClient>, target: &str) -> (u16, String) {
    match work_root() {
        Ok(root) => skills_status_in(ctx, client, &root, target).await,
        Err(refused) => refused,
    }
}

pub async fn skills_status_in(
    ctx: &BridgeContext,
    client: Option<&crate::ado::AdoClient>,
    work_root: &Path,
    target: &str,
) -> (u16, String) {
    crate::skills::workspace::setup_read::skill_status_in(client, work_root, &ctx.org, target).await
}

#[derive(serde::Deserialize)]
struct DrawBody {
    #[serde(default)]
    feature: String,
    #[serde(default)]
    json: Option<Value>,
    #[serde(default = "pages_by_default")]
    pages: bool,
}

fn pages_by_default() -> bool {
    true
}

/// The layout as text: a string as given, an object or list written out.
fn layout_text(json: Option<Value>) -> Result<Option<String>, (u16, String)> {
    match json {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(v @ (Value::Object(_) | Value::Array(_))) => Ok(Some(v.to_string())),
        Some(_) => Err(error(400, "json is the layout, as JSON text")),
    }
}

/// The workspace folder a draw body names, with the rest of the body.
fn draw_target(work_root: &Path, body: &str) -> Result<(std::path::PathBuf, DrawBody), (u16, String)> {
    let req: DrawBody = serde_json::from_str(body).map_err(|_| error(400, NOT_AN_OBJECT))?;
    if !valid_feature(&req.feature) {
        return Err(error(400, BAD_FEATURE));
    }
    let dir = crate::skills::workspace::existing_dir_in(work_root, &req.feature).map_err(|(c, e)| error(c, &e))?;
    Ok((dir, req))
}

/// `POST /skills/draw-journeys`.
pub async fn skills_draw_journeys(body: &str) -> (u16, String) {
    match work_root() {
        Ok(root) => skills_draw_journeys_in(&root, body).await,
        Err(refused) => refused,
    }
}

pub async fn skills_draw_journeys_in(work_root: &Path, body: &str) -> (u16, String) {
    let (dir, req) = match draw_target(work_root, body) {
        Ok(t) => t,
        Err(refused) => return refused,
    };
    let json = match layout_text(req.json) {
        Ok(j) => j,
        Err(refused) => return refused,
    };
    off_thread(move || {
        let (code, v) = crate::skills::draw::draw_journeys_in(&dir, json.as_deref());
        (code, v.to_string())
    })
    .await
}

/// `POST /skills/draw-test-design`.
pub async fn skills_draw_test_design(body: &str) -> (u16, String) {
    match work_root() {
        Ok(root) => skills_draw_test_design_in(&root, body).await,
        Err(refused) => refused,
    }
}

pub async fn skills_draw_test_design_in(work_root: &Path, body: &str) -> (u16, String) {
    let (dir, req) = match draw_target(work_root, body) {
        Ok(t) => t,
        Err(refused) => return refused,
    };
    let json = match layout_text(req.json) {
        Ok(j) => j,
        Err(refused) => return refused,
    };
    off_thread(move || {
        let (code, v) = crate::skills::draw::draw_test_design_in(&dir, json.as_deref(), req.pages);
        (code, v.to_string())
    })
    .await
}

/// `POST /skills/publish`: the signed-in org and project, never the body's.
pub async fn skills_publish(ctx: &BridgeContext, client: Option<&crate::ado::AdoClient>, body: &str) -> (u16, String) {
    match work_root() {
        Ok(root) => skills_publish_in(ctx, client, &root, body).await,
        Err(refused) => refused,
    }
}

pub async fn skills_publish_in(
    ctx: &BridgeContext,
    client: Option<&crate::ado::AdoClient>,
    work_root: &Path,
    body: &str,
) -> (u16, String) {
    match client {
        Some(c) => {
            let wait = Duration::from_secs(crate::skills::ask::PUBLISH_CONFIRM_SECS);
            crate::skills::workspace::publish::skill_publish_with(c, work_root, &ctx.org, &ctx.project, body, wait).await
        }
        None => sign_in_first(),
    }
}

/// `POST /skills/upload`.
pub async fn skills_upload(ctx: &BridgeContext, client: Option<&crate::ado::AdoClient>, body: &str) -> (u16, String) {
    match work_root() {
        Ok(root) => skills_upload_in(ctx, client, &root, body).await,
        Err(refused) => refused,
    }
}

pub async fn skills_upload_in(
    ctx: &BridgeContext,
    client: Option<&crate::ado::AdoClient>,
    work_root: &Path,
    body: &str,
) -> (u16, String) {
    match client {
        Some(c) => crate::skills::workspace::upload::skill_upload_in(ctx, c, work_root, body).await,
        None => sign_in_first(),
    }
}

/// `POST /skills/sources`.
pub async fn skills_sources(body: &str) -> (u16, String) {
    match work_root() {
        Ok(root) => skills_sources_in(&root, body).await,
        Err(refused) => refused,
    }
}

pub async fn skills_sources_in(work_root: &Path, body: &str) -> (u16, String) {
    crate::skills::workspace::sources::skill_sources_in(work_root, body).await
}

/// `POST /skills/names`.
pub async fn skills_names(body: &str) -> (u16, String) {
    match work_root() {
        Ok(root) => skills_names_in(&root, body).await,
        Err(refused) => refused,
    }
}

pub async fn skills_names_in(work_root: &Path, body: &str) -> (u16, String) {
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(body) else {
        return crate::skills::workspace::common::reply(400, "Say which workspace: feature, and module, feature_name and/or area as text.");
    };
    let root = work_root.to_path_buf();
    // The names change takes the registry lock with a blocking wait, so it runs off the async threads.
    let done = tokio::task::spawn_blocking(move || crate::skills::workspace::names::skill_names_in(&root, &parsed)).await;
    match done {
        Ok(Ok(v)) => (200, v.to_string()),
        Ok(Err((code, msg))) => crate::skills::workspace::common::reply(code, &msg),
        Err(_) => crate::skills::workspace::common::reply(500, "The names could not be saved."),
    }
}

/// `POST /skills/pairwise`: CPU-bound, so off the async threads.
pub async fn skills_pairwise(body: &str) -> (u16, String) {
    let body = body.to_string();
    off_thread(move || crate::skills::pairwise::pairwise_json(&body)).await
}

/// Each file of a question, resolved inside the workspace's folder: it must
/// exist and, once links are followed, still be inside.
fn files_inside(dir: &Path, files: &[String]) -> bool {
    let Ok(canon_dir) = dir.canonicalize() else { return files.is_empty() };
    files.iter().all(|rel| {
        crate::fs_safe::join_inside(dir, rel)
            .and_then(|p| p.canonicalize().ok())
            .is_some_and(|canon| canon.is_file() && crate::workspace::is_inside(&canon_dir, &canon))
    })
}

/// `POST /skills/ask`: waits for the person, up to `ASK_TIMEOUT_SECS`.
pub async fn skills_ask(body: &str) -> (u16, String) {
    match work_root() {
        Ok(root) => skills_ask_in(&root, body, Duration::from_secs(ASK_TIMEOUT_SECS)).await,
        Err(refused) => refused,
    }
}

/// `wait` is how long the person has: explicit so a test need not wait minutes.
pub async fn skills_ask_in(work_root: &Path, body: &str, wait: Duration) -> (u16, String) {
    let new = match crate::skills::ask::parse_new_ask(body) {
        Ok(n) => n,
        Err(e) => return error(400, &e),
    };
    match new.feature.as_deref() {
        Some(feature) if !valid_feature(feature) => return error(400, BAD_FEATURE),
        Some(feature) => {
            let dir = match crate::skills::workspace::existing_dir_in(work_root, feature) {
                Ok(d) => d,
                Err((code, e)) => return error(code, &e),
            };
            if !files_inside(&dir, &new.files) {
                return error(400, FILES_OUTSIDE);
            }
        }
        None => {}
    }
    match crate::skills::ask::ask(new, wait).await {
        AskOutcome::Answered { yes, text } => {
            (200, serde_json::json!({ "answered": true, "yes": yes, "text": text }).to_string())
        }
        AskOutcome::TimedOut => (200, serde_json::json!({ "answered": false, "reason": TIMED_OUT }).to_string()),
        AskOutcome::Busy => error(409, BUSY),
    }
}
