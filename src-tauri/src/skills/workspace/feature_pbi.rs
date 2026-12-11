//! Which PBI a feature's cases are queued for: the one recorded after a first
//! upload, else the PBI under the feature's own work item. The feature page is
//! named like `Feature-169813-Employee-Attributes`; 169813 is the Feature item
//! and its PBI is a child. Read only (GET through `ado/`); never chooses for
//! the person when there are several.

use std::path::Path;

use serde::Serialize;

use super::common::{ado_text, blocking};
use super::open_in;
use super::setup::leaf;
use crate::ado::feature_children::WorkItemNode;
use crate::ado::{AdoClient, AdoError, PbiHit};

const PBI_TYPE: &str = "Product Backlog Item";
const FEATURE_TYPE: &str = "Feature";
const REMOVED: &str = "Removed";
const NO_ID: &str = "No PBI was found under the feature: its page name carries no Feature work item number.";
const NOT_FOUND: &str = "No PBI was found under the feature: its work item was not found.";
const NOT_A_FEATURE: &str = "No PBI was found under the feature: the work item in its page name is neither a Feature nor a PBI.";
const NO_PBI: &str = "No PBI was found under the feature's work item.";
const FAILED: &str = "That could not be done. Settings → Logs has the details.";

/// What the upload goes to.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum UploadTarget {
    /// The PBI recorded for this workspace by an earlier upload.
    Recorded { pbi: PbiHit },
    /// The PBI under (or named by) the feature's work item.
    FromFeature { pbi: PbiHit },
    /// Several PBIs under the feature: the person picks, in id order.
    /// `queued` is the candidate whose queue file already exists in the workspace (a pick made earlier), if any.
    Choose { candidates: Vec<PbiHit>, queued: Option<i32> },
    /// None found: the reason, a sentence naming no path or URL.
    NotFound { reason: String },
}

/// The Feature work item number in the leaf of the feature page's path.
pub fn feature_item_id(feature_path: &str) -> Option<i32> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"(?i)^feature[-_ ]?(\d+)").expect("a fixed pattern"));
    re.captures(leaf(feature_path))?.get(1)?.as_str().parse::<i32>().ok().filter(|n| *n > 0)
}

fn hit(n: &WorkItemNode, fallback_project: &str) -> PbiHit {
    PbiHit {
        id: n.brief.id,
        title: n.brief.title.clone(),
        work_item_type: n.brief.work_item_type.clone(),
        project: if n.brief.project.is_empty() { fallback_project.to_string() } else { n.brief.project.clone() },
    }
}

fn said(e: &AdoError) -> String {
    match e {
        AdoError::NotFound => "The feature's work items were not found.".to_string(),
        AdoError::Forbidden => "Your account is not allowed to read that work item.".to_string(),
        AdoError::Http { .. } => ado_text(e).1,
        other => {
            let text = ado_text(other).1;
            if text.contains("http") { FAILED.to_string() } else { text }
        }
    }
}

fn not_found(reason: &str) -> UploadTarget {
    UploadTarget::NotFound { reason: reason.to_string() }
}

/// The PBI the feature's cases go to. Errors are sentences for the person.
pub async fn upload_target(c: &AdoClient, work_root: &Path, org: &str, feature: &str) -> Result<UploadTarget, String> {
    let (root, org_owned, feature_owned) = (work_root.to_path_buf(), org.to_string(), feature.to_string());
    let (dir, reg) = blocking(move || open_in(&root, &feature_owned, Some(&org_owned)))
        .await
        .map_err(|(_, m)| m)?
        .map_err(|(_, m)| m)?;
    let project = reg.wiki.project.clone();

    if let Some(recorded) = reg.stages.upload.pbi {
        return match c.work_item_brief(org, recorded).await {
            Ok(b) => Ok(UploadTarget::Recorded {
                pbi: PbiHit { id: b.id, title: b.title, work_item_type: b.work_item_type, project: if b.project.is_empty() { project } else { b.project } },
            }),
            // The record stays good when the item cannot be read: the id alone is shown.
            Err(AdoError::NotFound) => Ok(UploadTarget::Recorded {
                pbi: PbiHit { id: recorded, title: String::new(), work_item_type: PBI_TYPE.to_string(), project },
            }),
            Err(e) => {
                crate::applog::warn(format!("skills: the recorded PBI could not be read: {e:?}"));
                Err(said(&e))
            }
        };
    }

    let Some(item) = feature_item_id(&reg.wiki.feature_path) else {
        return Ok(not_found(NO_ID));
    };
    let node = match c.work_item_with_children(org, item).await {
        Ok(n) => n,
        Err(AdoError::NotFound) => return Ok(not_found(NOT_FOUND)),
        Err(e) => {
            crate::applog::warn(format!("skills: the feature's work item could not be read: {e:?}"));
            return Err(said(&e));
        }
    };
    match node.brief.work_item_type.as_str() {
        PBI_TYPE => return Ok(UploadTarget::FromFeature { pbi: hit(&node, &project) }),
        FEATURE_TYPE => {}
        _ => return Ok(not_found(NOT_A_FEATURE)),
    }
    if node.children.is_empty() {
        return Ok(not_found(NO_PBI));
    }
    let kids = c.work_items_nodes(org, &node.children).await.map_err(|e| {
        crate::applog::warn(format!("skills: the feature's child items could not be read: {e:?}"));
        said(&e)
    })?;
    let mut pbis: Vec<PbiHit> = kids
        .iter()
        .filter(|k| k.brief.work_item_type == PBI_TYPE && !k.state.eq_ignore_ascii_case(REMOVED))
        .map(|k| hit(k, &project))
        .collect();
    pbis.sort_by_key(|p| p.id);
    pbis.dedup_by_key(|p| p.id);
    Ok(match pbis.len() {
        0 => not_found(NO_PBI),
        1 => UploadTarget::FromFeature { pbi: pbis.remove(0) },
        _ => {
            let queued = pbis.iter().map(|p| p.id).find(|id| dir.join("upload").join(super::upload::queued_name(*id)).is_file());
            UploadTarget::Choose { candidates: pbis, queued }
        }
    })
}
