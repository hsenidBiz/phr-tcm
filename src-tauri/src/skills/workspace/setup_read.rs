//! The wiki side of `skill_setup` and `skill_status`: read a snapshot, then
//! plan and apply in the pure `setup` module. Everything here reads the wiki
//! (GET) and the workspace; the only writes are the workspace's own files.
//! Sentences carry no URL and no local path.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;
use serde_json::json;
use tokio::sync::Mutex;

use super::registry::{load, new_registry, Registry, WikiBlock};
use super::setup::{
    apply_setup, describe, leaf, normalize_path, pick_folder, plan_setup, Prefer, Snapshot, NO_REQUIREMENT,
};
use super::stages::STAGES;
use super::feature_dir_in;
use crate::ado::endpoints::{percent_decode, percent_encode_segment};
use crate::ado::wiki_read::{resolve_feature_page, FeatureRef, TreeNode, VersionedPage, WikiRef};
use crate::ado::{AdoClient, AdoError};

const SIGN_IN_FIRST: &str = "sign in to Test Case Manager first";
const NO_PAGE: &str = "There is no wiki page at that path.";
const NO_WIKI: &str = "That wiki, or its project, was not found: check the wiki's name.";
const CHANGED_WHILE_RUNNING: &str = "The workspace changed while setup ran: run it again.";
const WIKI_CHANGED_WHILE_READING: &str = "A wiki page changed while it was being read: run setup again.";

/// One setup at a time: two at once would write the same files.
pub(super) static SETUP_LOCK: Mutex<()> = Mutex::const_new(());

pub(super) type Failure = (u16, String);

pub(super) fn fail(code: u16, msg: impl Into<String>) -> Failure {
    (code, msg.into())
}

/// A sentence for a failed wiki call. The raw error goes to the log, never to the person.
pub(super) fn ado_text(e: &AdoError) -> Failure {
    match e {
        AdoError::NotFound => fail(404, "That wiki page, or the wiki, was not found, or its name cannot be used."),
        AdoError::Unauthorized => fail(401, "Azure DevOps did not accept the sign-in: sign in again."),
        AdoError::Forbidden => fail(403, "Your account is not allowed to read that wiki."),
        AdoError::RateLimited { .. } => fail(429, "Azure DevOps is limiting requests: try again in a minute."),
        AdoError::RepositoryUnavailable => fail(404, e.to_string()),
        AdoError::Network(sentence) => fail(502, sentence.clone()),
        AdoError::Http { status, body } => {
            crate::applog::warn(format!("skills: wiki read refused ({status}): {}", body.chars().take(200).collect::<String>()));
            fail(502, format!("Azure DevOps refused the request ({status}). See Settings, Logs."))
        }
    }
}

fn kids(node: &TreeNode) -> &[TreeNode] {
    &node.sub_pages
}

/// The page at `path`, or the sentence for why there is none: the page, or the whole wiki.
async fn page_or_why(c: &AdoClient, w: &WikiRef, path: &str, content: bool) -> Result<VersionedPage, Failure> {
    match c.wiki_page_versioned(w, path, content).await {
        Ok(Some(p)) => Ok(p),
        Ok(None) => {
            // One 404 covers a missing page and a missing wiki: the wiki's root page tells them apart.
            match c.wiki_page_versioned(w, "/", false).await {
                Ok(Some(_)) => Err(fail(404, NO_PAGE)),
                Ok(None) => Err(fail(404, NO_WIKI)),
                Err(e) => Err(ado_text(&e)),
            }
        }
        Err(e) => Err(ado_text(&e)),
    }
}

/// Read the feature page, its tree, the Requirement and Solution documents and the stages' pages.
pub async fn read_snapshot(c: &AdoClient, w: &WikiRef, feature_path: &str) -> Result<Snapshot, String> {
    read_snapshot_in(c, w, feature_path).await.map_err(|(_, m)| m)
}

async fn read_snapshot_in(c: &AdoClient, w: &WikiRef, feature_path: &str) -> Result<Snapshot, Failure> {
    let feature = page_or_why(c, w, feature_path, false).await?;
    if feature.id.is_none() {
        return Err(fail(404, NO_PAGE));
    }
    let tree = c.wiki_tree(w, &feature.path).await.map_err(|e| ado_text(&e))?;
    let mut inputs = Vec::new();
    for kind in ["requirement", "solution"] {
        let node = kids(&tree).iter().find(|k| leaf(&k.path).to_lowercase().starts_with(kind));
        let Some(node) = node else {
            if kind == "requirement" {
                return Err(fail(400, NO_REQUIREMENT));
            }
            continue;
        };
        let docs: Vec<&TreeNode> = if kids(node).is_empty() { vec![node] } else { kids(node).iter().collect() };
        for d in docs {
            let page = read_content(c, w, &d.path).await?;
            let deeper = if std::ptr::eq(d, node) { 0 } else { kids(d).len() };
            inputs.push((kind.to_string(), page, deeper));
        }
    }
    let mut stage_pages = BTreeMap::new();
    for spec in STAGES.iter() {
        let Some(parent) = kids(&tree).iter().find(|k| leaf(&k.path).eq_ignore_ascii_case(spec.parent)) else { continue };
        let mut pages = BTreeMap::new();
        for (file, title) in spec.pages {
            let Some(node) = kids(parent).iter().find(|k| leaf(&k.path).eq_ignore_ascii_case(title)) else { continue };
            pages.insert(file.to_string(), read_content(c, w, &node.path).await?);
        }
        stage_pages.insert(spec.key, pages);
    }
    Ok(Snapshot { feature, tree, inputs, stage_pages })
}

async fn read_content(c: &AdoClient, w: &WikiRef, path: &str) -> Result<VersionedPage, Failure> {
    match c.wiki_page_versioned(w, path, true).await {
        Ok(Some(p)) => Ok(p),
        Ok(None) => Err(fail(409, WIKI_CHANGED_WHILE_READING)),
        Err(e) => Err(ado_text(&e)),
    }
}

#[derive(Deserialize, Default)]
struct SetupBody {
    #[serde(default)]
    wiki_page: Option<String>,
    #[serde(default)]
    wiki: Option<String>,
    #[serde(default)]
    prefer: Option<String>,
    #[serde(default)]
    feature: Option<String>,
}

fn org_name(organization: &str) -> String {
    percent_decode(organization.trim().trim_end_matches('/').rsplit('/').next().unwrap_or(""))
}

fn wiki_ref(reg: &Registry) -> WikiRef {
    WikiRef { org: org_name(&reg.wiki.organization), project: reg.wiki.project.clone(), wiki: reg.wiki.wiki.clone() }
}

pub(super) fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

fn non_empty(s: &Option<String>) -> Option<&str> {
    s.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

/// `skill_setup` with the work root read from the app's settings.
pub async fn skill_setup(c: &AdoClient, org: &str, project: &str, body: &str) -> (u16, String) {
    match crate::skills::runtime::work_root() {
        Ok(root) => skill_setup_in(c, &root, org, project, body).await,
        Err(e) => (503, json!({ "error": e }).to_string()),
    }
}

/// Download a feature's documents and stage pages into its workspace.
pub async fn skill_setup_in(c: &AdoClient, work_root: &Path, org: &str, project: &str, body: &str) -> (u16, String) {
    match setup_inner(c, work_root, org, project, body).await {
        Ok(v) => (200, v.to_string()),
        Err((code, msg)) => (code, json!({ "error": msg }).to_string()),
    }
}

async fn setup_inner(
    c: &AdoClient,
    work_root: &Path,
    org: &str,
    project: &str,
    body: &str,
) -> Result<serde_json::Value, Failure> {
    let _one_at_a_time = SETUP_LOCK.lock().await;
    let req: SetupBody = if body.trim().is_empty() {
        SetupBody::default()
    } else {
        serde_json::from_str(body).map_err(|_| fail(400, "The request is not valid JSON."))?
    };
    let prefer = match non_empty(&req.prefer) {
        None => None,
        Some("wiki") => Some(Prefer::Wiki),
        Some("local") => Some(Prefer::Local),
        Some(_) => return Err(fail(400, "prefer must be \"wiki\" or \"local\".")),
    };

    // An existing workspace named by `feature`: where it points, if no page is given.
    let named = match non_empty(&req.feature) {
        Some(f) => {
            let dir = feature_dir_in(work_root, f).map_err(|e| fail(400, e))?;
            match load(&dir).map_err(|e| fail(400, e))? {
                Some(reg) => Some((f.to_string(), reg)),
                None => return Err(fail(404, "There is no workspace with that name: give the feature page to set one up.")),
            }
        }
        None => None,
    };
    let (w, feature_path) = match non_empty(&req.wiki_page) {
        Some(page) => {
            let (w, target) = resolve_feature_page(page, org, project, non_empty(&req.wiki)).map_err(|m| fail(400, m))?;
            let path = match target {
                FeatureRef::Path(p) => p,
                FeatureRef::Id(id) => c.wiki_page_path_by_id(&w, id).await.map_err(|e| ado_text(&e))?,
            };
            (w, normalize_path(&path))
        }
        None => match &named {
            Some((_, reg)) => {
                if !org_name(&reg.wiki.organization).eq_ignore_ascii_case(org) {
                    return Err(fail(400, "That workspace belongs to another organization."));
                }
                (wiki_ref(reg), normalize_path(&reg.wiki.feature_path))
            }
            None => return Err(fail(400, "Give the feature's wiki page, or the name of a workspace to refresh.")),
        },
    };

    let snap = read_snapshot_in(c, &w, &feature_path).await?;
    let feature_id = snap.feature.id.ok_or_else(|| fail(404, NO_PAGE))?;
    let folder = match &named {
        Some((f, _)) => f.clone(),
        None => pick_folder(work_root, &snap.feature.path, feature_id).map_err(|m| fail(400, m))?,
    };
    let block = WikiBlock {
        organization: format!("https://dev.azure.com/{}", percent_encode_segment(&w.org)),
        project: w.project.clone(),
        wiki: w.wiki.clone(),
        feature_path: normalize_path(&snap.feature.path),
        feature_id,
    };

    // Plan against the files as they are now; the attachments are read next, then the plan is made again.
    let plan = {
        let dir = feature_dir_in(work_root, &folder).map_err(|e| fail(400, e))?;
        let reg = load(&dir).map_err(|e| fail(400, e))?.unwrap_or_else(|| new_registry(block.clone()));
        plan_setup(&dir, &reg, &snap, prefer).map_err(|m| fail(400, m))?
    };
    let mut fetched = BTreeMap::new();
    for (key, name) in &plan.fetch {
        let bytes = c.wiki_attachment_bytes(&w, name).await.map_err(|e| match e {
            AdoError::NotFound => fail(404, "A file attached to a wiki page could not be found."),
            other => ado_text(&other),
        })?;
        fetched.insert(key.clone(), bytes);
    }

    // The path is made again here, right before the writes: a folder could have become a link while we waited.
    let dir = feature_dir_in(work_root, &folder).map_err(|e| fail(400, e))?;
    let mut reg = load(&dir).map_err(|e| fail(400, e))?.unwrap_or_else(|| new_registry(block.clone()));
    let again = plan_setup(&dir, &reg, &snap, prefer).map_err(|m| fail(400, m))?;
    if again.fetch != plan.fetch {
        return Err(fail(409, CHANGED_WHILE_RUNNING));
    }
    reg.wiki = block;
    let mut out = apply_setup(&dir, &mut reg, &snap, &again, &fetched, &today()).map_err(|m| {
        crate::applog::warn(format!("skills: setup stopped while writing: {m}"));
        fail(500, format!("{m} Some workspace files may have been updated before this stopped: run skill_setup again with prefer: wiki."))
    })?;
    out["workspace"] = json!(dir.to_string_lossy());
    crate::skills::events::workspace_changed(&folder);
    Ok(out)
}

/// `skill_status` with the work root read from the app's settings.
pub async fn skill_status(c: Option<&AdoClient>, target: &str) -> (u16, String) {
    match crate::skills::runtime::work_root() {
        Ok(root) => skill_status_in(c, &root, target).await,
        Err(e) => (503, json!({ "error": e }).to_string()),
    }
}

fn query_value(target: &str, key: &str) -> Option<String> {
    let query = target.split_once('?').map_or(target, |(_, q)| q);
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        (percent_decode(k) == key).then(|| percent_decode(v))
    })
}

/// The state of every stage and the next step. With `check_wiki=true` it also
/// reads each document's version (no text) and lists the pages that moved.
pub async fn skill_status_in(c: Option<&AdoClient>, work_root: &Path, target: &str) -> (u16, String) {
    let reply = |code: u16, msg: &str| (code, json!({ "error": msg }).to_string());
    let Some(feature) = query_value(target, "feature").filter(|f| !f.trim().is_empty()) else {
        return reply(400, "Say which workspace: feature=<its folder name>.");
    };
    let check = matches!(query_value(target, "check_wiki").as_deref(), Some("true" | "1"));
    if check && c.is_none() {
        return reply(503, SIGN_IN_FIRST);
    }
    let dir = match feature_dir_in(work_root, feature.trim()) {
        Ok(d) => d,
        Err(e) => return reply(400, &e),
    };
    let mut reg = match load(&dir) {
        Ok(Some(r)) => r,
        Ok(None) => return reply(404, "There is no workspace with that name: run setup first."),
        Err(e) => return reply(400, &e),
    };
    // Read-only: the states are worked out for the answer, and the registry file is left as it is.
    let mut out = describe(&dir, &mut reg);
    if let (true, Some(c)) = (check, c) {
        let w = wiki_ref(&reg);
        let mut moved = Vec::new();
        for i in &reg.inputs {
            match c.wiki_page_versioned(&w, &i.page, false).await {
                Ok(Some(p)) if p.version == i.version => {}
                Ok(_) => moved.push(i.page.clone()),
                Err(e) => {
                    let (code, msg) = ado_text(&e);
                    return reply(code, &msg);
                }
            }
        }
        out["wiki_changed"] = json!(moved);
    }
    (200, out.to_string())
}
