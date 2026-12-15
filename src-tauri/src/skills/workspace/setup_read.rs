//! The wiki side of `skill_setup` and `skill_status`: read a snapshot, then
//! plan and apply in the pure `setup` module. Everything here reads the wiki
//! (GET) and the workspace; the only writes are the workspace's own files.
//! Sentences carry no URL and no local path.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;
use serde_json::json;

use super::linked::LinkSource;
use super::links::page_link;
use super::registry::{load, new_registry, Registry, WikiBlock};
use super::setup::{
    apply_setup, check_same_feature, describe, leaf, normalize_path, pick_folder, plan_setup, Document, Prefer,
    Snapshot, NO_REQUIREMENT,
};
use super::sorting::{
    documents, opening, opening_candidates, pages_under, placed, rel_path, sort_choices, sort_pages, Waiting, KINDS,
};
use super::stages::STAGES;
use super::common::{ado_text, blocking, fail, reply, sign_in_first, today, Failure};
use super::{feature_dir_in, open_in, FeatureKey, OTHER_ORG, SETUP_LOCK};
use super::publish::registry_org_is;
use crate::ado::endpoints::{percent_decode, percent_encode_segment, unfile_wiki_path, wiki_page_path};
use crate::ado::wiki_read::{resolve_feature_page, FeatureRef, TreeNode, VersionedPage, WikiRef};
use crate::ado::{AdoClient, AdoError};

const NO_PAGE: &str = "There is no wiki page at that path.";
const NO_WIKI: &str = "That wiki, or its project, was not found: check the wiki's name.";
const CHANGED_WHILE_RUNNING: &str = "The workspace changed while setup ran: run it again.";
const WIKI_CHANGED_WHILE_READING: &str = "A wiki page changed while it was being read: run setup again.";

fn kids(node: &TreeNode) -> &[TreeNode] {
    &node.sub_pages
}

/// The feature page: the path as given (a trailing `.md` dropped), then, if that is missing, the path
/// read as a wiki link or a file path (`-` is a space, `%2D` a hyphen). Never an error for a page with no id.
///
/// `guess` is false for a stored path (a refresh): that is a real page path, never re-read as a link.
pub(crate) async fn find_feature_page(c: &AdoClient, w: &WikiRef, path: &str, guess: bool) -> Result<VersionedPage, Failure> {
    let given = wiki_page_path(path);
    let from_link = if guess { unfile_wiki_path(path) } else { None };
    for p in std::iter::once(&given).chain(from_link.as_ref()) {
        match c.wiki_page_versioned(w, p, false).await {
            Ok(Some(page)) => return Ok(page),
            Ok(None) => {}
            Err(e) => return Err(ado_text(&e)),
        }
    }
    // One 404 covers a missing page and a missing wiki: the wiki's root page tells them apart.
    match c.wiki_page_versioned(w, "/", false).await {
        Ok(Some(_)) => Err(fail(404, match &from_link {
            Some(other) => format!("No wiki page at {given} or at {other}"),
            None => NO_PAGE.to_string(),
        })),
        Ok(None) => Err(fail(404, NO_WIKI)),
        Err(e) => Err(ado_text(&e)),
    }
}

/// The number in a `Feature <number>` page name: the last segment that has one wins.
/// Kept as it was until setup makes a key from the path (replaced then).
fn number_in_path(path: &str) -> Option<i64> {
    static FEATURE_NUMBER: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)Feature[ -]+(\d+)\b").expect("feature number pattern"));
    path.split('/').rev().find_map(|seg| FEATURE_NUMBER.captures(seg).and_then(|c| c[1].parse().ok()))
}

/// The feature's attachment key: the page's id, or the `Feature <number>` in its path.
fn feature_id_of(feature: &VersionedPage) -> Result<FeatureKey, Failure> {
    feature.id.or_else(|| number_in_path(&feature.path)).map(FeatureKey::from).ok_or_else(|| {
        fail(
            400,
            format!(
                "The page {} has no ID in Azure DevOps and its path names no 'Feature <number>' page, so its attachments cannot be named. Give a page under a 'Feature <number>' page",
                feature.path
            ),
        )
    })
}

/// Read the feature page and the tree under it.
/// `stored_id` is the id a refresh already holds: the path is then taken as it is and no id is needed.
async fn read_feature(
    c: &AdoClient,
    w: &WikiRef,
    feature_path: &str,
    stored_id: Option<&FeatureKey>,
) -> Result<(VersionedPage, TreeNode), Failure> {
    let feature = find_feature_page(c, w, feature_path, stored_id.is_none()).await?;
    if stored_id.is_none() {
        feature_id_of(&feature)?;
    }
    let tree = c.wiki_tree(w, &feature.path).await.map_err(|e| ado_text(&e))?;
    Ok((feature, tree))
}

/// Read what the places in `reg` choose: the document pages of every sorted page, the start of
/// every page that waits, and the stages' pages. `sort_lines`: the ledger lines of this setup's choices.
async fn read_snapshot(
    c: &AdoClient,
    w: &WikiRef,
    reg: &Registry,
    feature: VersionedPage,
    tree: TreeNode,
    sort_lines: Vec<String>,
) -> Result<Snapshot, Failure> {
    let (roots, waiting) = sort_pages(reg, &tree);
    if waiting.is_empty() && !roots.iter().any(|r| r.kind == "requirement") {
        return Err(fail(400, NO_REQUIREMENT));
    }
    let mut inputs = Vec::new();
    for kind in KINDS {
        let mut taken = BTreeSet::new();
        let of_kind: Vec<_> = roots.iter().filter(|r| r.kind == kind).collect();
        for (node, name) in documents(reg, &of_kind, &mut taken).map_err(|m| fail(400, m))? {
            let page = read_content(c, w, &node.path).await?;
            let page_file = node.git_item_path.clone().unwrap_or_else(|| format!("{}.md", page_link(&node.path)));
            inputs.push(Document { kind: kind.to_string(), page, file: format!("{kind}/{name}.md"), has_kids: !kids(node).is_empty(), page_file });
        }
    }
    let mut unsorted = Vec::new();
    for node in &waiting {
        // The feature page waits alone: the pages under it are the command's own.
        let is_tree = std::ptr::eq(*node, &tree);
        let candidates = opening_candidates(node, &tree);
        let mut texts = BTreeMap::new();
        for page in &candidates {
            let text = read_content(c, w, &page.path).await?.content;
            let found = !text.trim().is_empty();
            texts.insert(page.path.clone(), text);
            if found {
                break;
            }
        }
        let start = opening(&reg.wiki.feature_path, &candidates, &texts);
        let pages: Vec<String> =
            if is_tree { Vec::new() } else { pages_under(node).iter().map(|k| rel_path(&reg.wiki.feature_path, &k.path)).collect() };
        unsorted.push(Waiting {
            page: rel_path(&reg.wiki.feature_path, &node.path),
            pages,
            read_from: start.read_from,
            starts_with: start.starts_with,
        });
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
    let sorted = placed(&roots);
    Ok(Snapshot { feature, tree, inputs, sorted, unsorted, sorting: reg.sorting.clone(), sort_lines, stage_pages })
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
    /// Pages (full paths or paths under the feature page) to take as requirements, as solutions, or to leave out.
    #[serde(default)]
    requirement: Vec<String>,
    #[serde(default)]
    solution: Vec<String>,
    #[serde(default)]
    leave_out: Vec<String>,
    /// Turn uploads off (the workspace is local only) or back on.
    #[serde(default)]
    no_upload: bool,
    #[serde(default)]
    upload: bool,
}

/// Where the registry's wiki is, in the signed-in organization (never the registry's own).
fn wiki_ref(reg: &Registry, org: &str) -> WikiRef {
    WikiRef { org: org.trim().to_string(), project: reg.wiki.project.clone(), wiki: reg.wiki.wiki.clone() }
}

fn non_empty(s: &Option<String>) -> Option<&str> {
    s.as_deref().map(str::trim).filter(|s| !s.is_empty())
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
    if req.no_upload && req.upload {
        return Err(fail(400, "argument --upload: not allowed with argument --no-upload"));
    }
    let prefer = match non_empty(&req.prefer) {
        None => None,
        Some("wiki") => Some(Prefer::Wiki),
        Some("local") => Some(Prefer::Local),
        Some(_) => return Err(fail(400, "prefer must be \"wiki\" or \"local\".")),
    };

    // An existing workspace named by `feature`: where it points, if no page is given.
    let named = match non_empty(&req.feature) {
        Some(f) => match open_in(work_root, f, None) {
            Ok((_, reg)) => Some((f.to_string(), reg)),
            Err((404, _)) => return Err(fail(404, "There is no workspace with that name: give the feature page to set one up.")),
            Err(other) => return Err(other),
        },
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
                if !registry_org_is(&reg.wiki.organization, org) {
                    return Err(fail(400, OTHER_ORG));
                }
                (wiki_ref(reg, org), normalize_path(&reg.wiki.feature_path))
            }
            None => return Err(fail(400, "Give the feature's wiki page, or the name of a workspace to refresh.")),
        },
    };

    // A refresh by name (no page given) keeps its stored path and id.
    let stored_id = match (non_empty(&req.wiki_page), &named) {
        (None, Some((_, reg))) => Some(reg.wiki.feature_id.clone()),
        _ => None,
    };
    let (feature, tree) = read_feature(c, &w, &feature_path, stored_id.as_ref()).await?;
    let feature_id = match stored_id {
        Some(id) => id,
        None => feature_id_of(&feature)?,
    };
    let folder = match &named {
        Some((f, _)) => f.clone(),
        None => pick_folder(work_root, &feature.path, &feature_id).map_err(|m| fail(400, m))?,
    };
    let block = WikiBlock {
        organization: format!("https://dev.azure.com/{}", percent_encode_segment(&w.org)),
        project: w.project.clone(),
        wiki: w.wiki.clone(),
        feature_path: normalize_path(&feature.path),
        feature_id,
    };

    // The workspace as it is now (or a new one) takes the places just given, and they decide which pages are read.
    let (mut snap, plan) = {
        let dir = feature_dir_in(work_root, &folder).map_err(|e| fail(400, e))?;
        let mut reg = load(&dir).map_err(|e| fail(500, e))?.unwrap_or_else(|| new_registry(block.clone()));
        check_same_feature(&reg, &feature.path).map_err(|m| fail(400, m))?;
        let lines = sort_choices(&mut reg, &tree, &req.requirement, &req.solution, &req.leave_out).map_err(|m| fail(400, m))?;
        let snap = read_snapshot(c, &w, &reg, feature, tree, lines).await?;
        // Plan against the files as they are now; the attachments are read next, then the plan is made again.
        let plan = plan_setup(&dir, &reg, &snap, prefer).map_err(|m| fail(400, m))?;
        (snap, plan)
    };
    let mut fetched = BTreeMap::new();
    for (key, name) in &plan.fetch {
        let bytes = c.wiki_attachment_bytes(&w, name).await.map_err(|e| match e {
            AdoError::NotFound => fail(404, "A file attached to a wiki page could not be found."),
            other => ado_text(&other),
        })?;
        fetched.insert(key.clone(), bytes);
    }
    let mut too_big = BTreeSet::new();
    for (key, from) in &plan.linked {
        // A wiki attachment is a repository file under `/.attachments/`: read by the one path check, so a name with `..` in it still works.
        let got = match from {
            LinkSource::Attachment(name) => c.wiki_file_bytes(&w, &format!("/.attachments/{name}")).await,
            LinkSource::Repo(path) => c.wiki_file_bytes(&w, path).await,
        };
        match got {
            Ok(bytes) => {
                fetched.insert(key.clone(), bytes);
            }
            // A file a document links that the wiki does not hold is a note, not a stop: it is left out of `fetched`.
            Err(AdoError::NotFound) => {}
            // One over the size cap is a note too: the rest of the setup goes on.
            Err(AdoError::Http { status: 413, .. }) => {
                too_big.insert(key.clone());
            }
            Err(other) => return Err(ado_text(&other)),
        }
    }

    // The path is made again here, right before the writes: a folder could have become a link while we waited.
    let dir = feature_dir_in(work_root, &folder).map_err(|e| fail(400, e))?;
    let mut reg = load(&dir).map_err(|e| fail(500, e))?.unwrap_or_else(|| new_registry(block.clone()));
    let again = plan_setup(&dir, &reg, &snap, prefer).map_err(|m| fail(400, m))?;
    if again.fetch != plan.fetch || again.linked != plan.linked {
        return Err(fail(409, CHANGED_WHILE_RUNNING));
    }
    // A workspace that exists keeps the feature number it was set up with, even if the wiki gives the page an id later.
    let kept_id = reg.wiki.feature_id.clone();
    reg.wiki = WikiBlock { feature_id: kept_id, ..block };
    // Uploads on or off: the ledger line comes before the sorting lines, as in v2.
    if (req.no_upload || req.upload) && reg.local_only != req.no_upload {
        reg.local_only = req.no_upload;
        let line = format!("setup: uploads turned {}", if req.no_upload { "off, the workspace is local only" } else { "on" });
        snap.sort_lines.insert(0, line);
    }
    // Hashing and writing files: off the async threads.
    let job_dir = dir.clone();
    let (_, applied) = blocking(move || {
        let applied = apply_setup(&job_dir, &mut reg, &snap, &again, &fetched, &too_big, &today());
        (reg, applied)
    })
    .await?;
    let mut out = applied.map_err(|m| {
        crate::applog::warn(format!("skills: setup stopped while writing: {m}"));
        fail(500, format!("{m} Some workspace files may have been updated before this stopped: run skill_setup again with prefer: wiki."))
    })?;
    out["workspace"] = json!(dir.to_string_lossy());
    crate::skills::events::workspace_changed(&folder);
    Ok(out)
}

fn query_value(target: &str, key: &str) -> Option<String> {
    let query = target.split_once('?').map_or(target, |(_, q)| q);
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        (percent_decode(k) == key).then(|| percent_decode(v))
    })
}

/// The state of every stage and the next step. With `check_wiki=true` it also
/// reads each document's version (no text) and lists the pages that moved: from
/// the signed-in organization `org` only, so the registry must name it.
pub async fn skill_status_in(c: Option<&AdoClient>, work_root: &Path, org: &str, target: &str) -> (u16, String) {
    let Some(feature) = query_value(target, "feature").filter(|f| !f.trim().is_empty()) else {
        return reply(400, "Say which workspace: feature=<its folder name>.");
    };
    let check = matches!(query_value(target, "check_wiki").as_deref(), Some("true" | "1"));
    let (true, Some(c)) = (check, c) else {
        if check {
            return sign_in_first();
        }
        return match open_in(work_root, feature.trim(), None) {
            // Read-only: the states are worked out for the answer, and the registry file is left as it is.
            Ok((dir, mut reg)) => match blocking(move || describe(&dir, &mut reg).to_string()).await {
                Ok(text) => (200, text),
                Err((code, msg)) => reply(code, &msg),
            },
            Err((code, msg)) => reply(code, &msg),
        };
    };
    let (dir, mut reg) = match open_in(work_root, feature.trim(), Some(org)) {
        Ok(found) => found,
        Err((code, msg)) => return reply(code, &msg),
    };
    let (reg, mut out) = match blocking(move || {
        let out = describe(&dir, &mut reg);
        (reg, out)
    })
    .await
    {
        Ok(done) => done,
        Err((code, msg)) => return reply(code, &msg),
    };
    let w = wiki_ref(&reg, org);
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
    (200, out.to_string())
}
