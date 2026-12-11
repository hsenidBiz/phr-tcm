//! The window's read-only view of the skill workspaces, and the upload
//! answer as a typed view. Wraps the same functions the AI bridge routes use
//! (`registry::status`, `upload::skill_upload_in`): no second implementation.

use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use super::registry::{blocked, next_step, stage_files, status};
use super::setup::leaf;
use super::stages::STAGES;
use super::{join_no_links, open_in, valid_feature};
use crate::ado::AdoClient;
use crate::ai_bridge::BridgeContext;
use crate::skills::local::{read_capped, ReadError};

pub const BAD_PATH: &str = "That is not a file inside the workspace.";
pub const NO_FILE: &str = "That workspace file does not exist.";
pub const TOO_BIG: &str = "That workspace file is too big to show.";
pub const NOT_TEXT: &str = "That workspace file could not be read as text.";
pub const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
const FAILED: &str = "That could not be done. Settings → Logs has the details.";

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct SkillWorkspaceSummary {
    pub feature: String,
    pub title: String,
    pub feature_path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct SkillStageView {
    pub state: String,
    pub because: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct SkillBlockedStep {
    pub step: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct SkillInputView {
    pub kind: String,
    pub page: String,
    pub file: String,
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct SkillNamesView {
    pub module: Option<String>,
    pub feature: Option<String>,
    pub area: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct SkillWorkspaceView {
    pub feature: String,
    pub title: String,
    pub feature_path: String,
    pub wiki: String,
    pub requirement_only: bool,
    pub analysis: SkillStageView,
    pub design: SkillStageView,
    pub upload: SkillStageView,
    pub upload_pbi: Option<i32>,
    pub next: Option<String>,
    pub blocked: Vec<SkillBlockedStep>,
    pub inputs: Vec<SkillInputView>,
    pub files: Vec<String>,
    pub module: Option<String>,
    pub local_only: bool,
    pub names: SkillNamesView,
    pub note: Option<String>,
}

/// One design case as the upload sends it: the full title and the tags (`upload_map` computes both).
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct SkillDesignCaseView {
    pub id: String,
    pub title: String,
    pub tags: Vec<String>,
    /// The case already has an Azure DevOps id (it is not queued again).
    pub uploaded: bool,
}

/// A picture of a workspace: its mime type and its bytes, base64.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct SkillPicture {
    pub mime: String,
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct SkillUploadView {
    pub done: bool,
    pub queued: u32,
    pub waiting: u32,
    pub ado_ids_text: String,
    pub notes: Vec<String>,
}

/// What `upload_in` answers. Not specta: the queued file stays in Rust (no local path to the webview).
#[derive(Debug, Clone, PartialEq)]
pub struct UploadOutcome {
    pub view: SkillUploadView,
    pub file: Option<String>,
}

/// Every workspace of the organization under the work root, by title then folder name.
/// A folder that is not a workspace (or is another organization's) is left out.
pub fn workspaces_in(work_root: &Path, org: &str) -> Vec<SkillWorkspaceSummary> {
    let Ok(rd) = std::fs::read_dir(work_root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let Ok(name) = entry.file_name().into_string() else { continue };
        if !valid_feature(&name) {
            continue;
        }
        match open_in(work_root, &name, Some(org)) {
            Ok((_, reg)) => out.push(SkillWorkspaceSummary {
                title: leaf(&reg.wiki.feature_path).to_string(),
                feature_path: reg.wiki.feature_path.clone(),
                feature: name,
            }),
            Err((500, _)) => crate::applog::warn(format!("skills: the registry of workspace {name} could not be read")),
            Err(_) => {}
        }
    }
    out.sort_by(|a, b| a.title.cmp(&b.title).then_with(|| a.feature.cmp(&b.feature)));
    out
}

/// One workspace as the window shows it. Read-only: the registry file is not written.
pub fn status_in(work_root: &Path, org: &str, feature: &str) -> Result<SkillWorkspaceView, String> {
    let (dir, mut reg) = open_in(work_root, feature, Some(org)).map_err(|(_, m)| m)?;
    let out = status(&dir, &mut reg);
    let stage = |state: &str, stale: &Option<String>| SkillStageView {
        state: state.to_string(),
        because: stale.clone().filter(|s| state == "stale" && !s.is_empty()),
    };
    let mut files = Vec::new();
    for spec in STAGES.iter() {
        let (pages, attachments) = stage_files(&dir, spec);
        files.extend(pages.into_iter().chain(attachments).map(|n| format!("{}/{n}", spec.folder)));
    }
    Ok(SkillWorkspaceView {
        feature: feature.to_string(),
        title: leaf(&reg.wiki.feature_path).to_string(),
        feature_path: reg.wiki.feature_path.clone(),
        wiki: reg.wiki.wiki.clone(),
        requirement_only: out.get("requirement_only").and_then(Value::as_bool).unwrap_or(true),
        analysis: stage(&reg.stages.analysis.state, &reg.stages.analysis.stale),
        design: stage(&reg.stages.design.state, &reg.stages.design.stale),
        upload: SkillStageView { state: reg.stages.upload.state.clone(), because: None },
        upload_pbi: reg.stages.upload.pbi,
        next: next_step(&reg).map(str::to_string),
        blocked: blocked(&reg).into_iter().map(|(step, reason)| SkillBlockedStep { step: step.to_string(), reason }).collect(),
        inputs: reg
            .inputs
            .iter()
            .map(|i| SkillInputView { kind: i.kind.clone(), page: i.page.clone(), file: i.file.clone(), version: i.version.clone() })
            .collect(),
        files,
        module: reg.module.clone(),
        local_only: reg.local_only,
        names: SkillNamesView { module: reg.module.clone(), feature: reg.feature.clone(), area: reg.area.clone() },
        note: out.get("note").and_then(Value::as_str).map(str::to_string),
    })
}

/// A text file inside the workspace, by its path from the workspace folder.
pub fn file_in(work_root: &Path, org: &str, feature: &str, path: &str) -> Result<String, String> {
    let parts = match crate::fs_safe::safe_entry(path) {
        Some(p) if !p.is_empty() => p,
        _ => return Err(BAD_PATH.to_string()),
    };
    let (dir, _) = open_in(work_root, feature, Some(org)).map_err(|(_, m)| m)?;
    let file = join_no_links(&dir, &parts)?;
    match read_capped(&file, MAX_FILE_BYTES) {
        Ok(Some(text)) => Ok(text),
        Ok(None) => Err(NO_FILE.to_string()),
        Err(ReadError::TooLarge) => Err(TOO_BIG.to_string()),
        Err(ReadError::NotText | ReadError::Io) => Err(NOT_TEXT.to_string()),
    }
}

/// Queue the feature's cases for the selected PBI: the tool's own function, its answer as a view.
pub async fn upload_in(
    ctx: &BridgeContext,
    c: &AdoClient,
    work_root: &Path,
    feature: &str,
    module: Option<&str>,
) -> Result<UploadOutcome, String> {
    let body = serde_json::json!({
        "feature": feature,
        "pbi": ctx.current_pbi.as_ref().map(|p| p.id),
        "module": module,
    })
    .to_string();
    let (code, text) = super::upload::skill_upload_in(ctx, c, work_root, &body).await;
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if code != 200 {
        return Err(v.get("error").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| FAILED.to_string()));
    }
    let count = |k: &str| v.get(k).and_then(Value::as_u64).map(|n| n as u32).unwrap_or(0);
    let module_notes = v.get("notes").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string);
    let notes = ["removed_note", "changed_note", "same_title_note", "unlinked_note"]
        .iter()
        .filter_map(|k| v.get(*k).and_then(Value::as_str).map(str::to_string))
        .chain(module_notes)
        .collect();
    Ok(UploadOutcome {
        view: SkillUploadView {
            done: v.get("done").and_then(Value::as_bool).unwrap_or(false),
            queued: count("queued"),
            waiting: count("waiting"),
            ado_ids_text: v.get("ado_ids_text").and_then(Value::as_str).unwrap_or_default().to_string(),
            notes,
        },
        file: v.get("file").and_then(Value::as_str).map(str::to_string),
    })
}
