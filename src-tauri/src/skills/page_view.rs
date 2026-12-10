//! A stored preview page, resolved for the webview. One job: re-validate the
//! stored spec and turn every section into data to draw or one sentence to
//! show instead. Workspace files are read through the workspace helpers
//! (`feature_dir_in`, `safe_entry`, `join_no_links`) and never anywhere else.
//! Sentences name no path.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::local::{read_capped, ReadError};
use super::page_data::{block_data, block_data_from_text, BlockData, BlockKind};
use super::page_spec::{validate, PageSource, PageSpec};
use super::page_store::StoredPage;
use super::workspace::{feature_dir_in, is_link, join_no_links};

pub const WORKSPACE_FILE_MAX: u64 = 524_288;

const OUTSIDE: &str = "This file's location is outside the skill's workspace.";
const NOT_YET: &str = "This file is not in the skill's workspace yet.";
const TOO_BIG: &str = "This file is larger than 512 KB, too large for a preview.";
const UNREADABLE: &str = "This file could not be read. Settings → Logs has the details.";
const NO_LONGER_VALID: &str = "This preview no longer matches the page format. Ask the assistant to define it again.";
const FIELD: &str = "file";

#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SectionOrigin {
    WorkspaceFile { feature: String, path: String },
    ToolResult { tool: String },
    StandIn,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct SectionView {
    pub block: BlockKind,
    pub title: Option<String>,
    pub origin: SectionOrigin,
    /// The data to draw, or `None` with the one sentence shown instead in `problem`.
    pub data: Option<BlockData>,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct SkillPageView {
    pub id: String,
    pub title: String,
    pub skill: String,
    pub summary: Option<String>,
    pub installed: bool,
    pub defined_at: String,
    pub sections: Vec<SectionView>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct SkillPageSummary {
    pub id: String,
    pub title: String,
    pub skill: String,
    pub sections: u32,
    pub defined_at: String,
    pub problem: Option<String>,
}

/// The file a workspace source names, inside `<workspace_root>/<feature>/` and
/// nowhere else (`""` is the feature folder). Whether it exists is not asked.
pub fn resolve_workspace(workspace_root: &Path, feature: &str, path: &str) -> Result<PathBuf, String> {
    let dir = feature_dir_in(workspace_root, feature).map_err(|m| refusal(&m))?;
    if path.is_empty() {
        return Ok(dir);
    }
    let parts = crate::fs_safe::safe_entry(path).filter(|p| !p.is_empty()).ok_or_else(|| OUTSIDE.to_string())?;
    join_no_links(&dir, &parts).map_err(|m| refusal(&m))
}

/// The sentence for a helper's refusal: only an unreadable folder is "could not be read".
fn refusal(helper_message: &str) -> String {
    if helper_message.contains("could not be read") {
        UNREADABLE.to_string()
    } else {
        OUTSIDE.to_string()
    }
}

/// Re-validates the stored spec and resolves every section.
pub fn view(stored: &StoredPage, workspace_root: &Path, installed: bool) -> Result<SkillPageView, String> {
    let spec: PageSpec = validate(&stored.spec).map_err(|_| NO_LONGER_VALID.to_string())?;
    let sections = spec.sections.iter().map(|s| section(s, workspace_root)).collect();
    Ok(SkillPageView {
        id: spec.id,
        title: spec.title,
        skill: spec.skill,
        summary: spec.summary,
        installed,
        defined_at: stored.defined_at.clone(),
        sections,
    })
}

fn section(s: &super::page_spec::PageSection, root: &Path) -> SectionView {
    let (origin, outcome) = match &s.source {
        PageSource::StandIn { data } => (SectionOrigin::StandIn, Ok(data.clone())),
        PageSource::ToolResult { tool, data } => (SectionOrigin::ToolResult { tool: tool.clone() }, Ok(data.clone())),
        PageSource::WorkspaceFile { feature, path } => (
            SectionOrigin::WorkspaceFile { feature: feature.clone(), path: path.clone() },
            workspace_data(s.block, root, feature, path),
        ),
    };
    let (data, problem) = match outcome {
        Ok(d) => (Some(d), None),
        Err(p) => (None, Some(p)),
    };
    SectionView { block: s.block, title: s.title.clone(), origin, data, problem }
}

fn workspace_data(block: BlockKind, root: &Path, feature: &str, path: &str) -> Result<BlockData, String> {
    let target = resolve_workspace(root, feature, path)?;
    if block == BlockKind::FilePicker {
        return folder_listing(&target);
    }
    let text = match read_capped(&target, WORKSPACE_FILE_MAX) {
        Ok(Some(t)) => t,
        Ok(None) => return Err(NOT_YET.to_string()),
        Err(ReadError::TooLarge) => return Err(TOO_BIG.to_string()),
        Err(ReadError::NotText | ReadError::Io) => return Err(UNREADABLE.to_string()),
    };
    block_data_from_text(block, &text, FIELD).map_err(|errs| misfit(block, &errs))
}

fn misfit(block: BlockKind, errors: &[String]) -> String {
    let prefix = format!("{FIELD}: ");
    let first = errors.first().map(|e| e.strip_prefix(&prefix).unwrap_or(e).to_string()).unwrap_or_default();
    format!("This file does not fit a {}: {first}.", block.name())
}

/// The plain files directly in a folder, sorted; no folders, links or recursion.
fn folder_listing(dir: &Path) -> Result<BlockData, String> {
    let meta = match std::fs::symlink_metadata(dir) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(NOT_YET.to_string()),
        Err(e) => {
            crate::applog::warn(format!("skills: could not inspect {}: {e}", dir.display()));
            return Err(UNREADABLE.to_string());
        }
    };
    if is_link(&meta) {
        return Err(OUTSIDE.to_string());
    }
    if !meta.is_dir() {
        return Err(misfit(BlockKind::FilePicker, &[format!("{FIELD}: a file_picker reads a folder")]));
    }
    let entries = std::fs::read_dir(dir).map_err(|e| {
        crate::applog::warn(format!("skills: could not list {}: {e}", dir.display()));
        UNREADABLE.to_string()
    })?;
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().symlink_metadata().is_ok_and(|m| m.is_file() && !is_link(&m)))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let value = Value::Array(names.into_iter().map(Value::String).collect());
    block_data(BlockKind::FilePicker, &value, FIELD).map_err(|errs| misfit(BlockKind::FilePicker, &errs))
}

/// One line per stored page: a page that no longer validates, or could not be read, carries its sentence.
pub fn summaries(listed: Vec<(String, Result<StoredPage, String>)>) -> Vec<SkillPageSummary> {
    listed
        .into_iter()
        .map(|(id, page)| match page {
            Err(problem) => SkillPageSummary { id, title: String::new(), skill: String::new(), sections: 0, defined_at: String::new(), problem: Some(problem) },
            Ok(stored) => match validate(&stored.spec) {
                Ok(spec) => SkillPageSummary {
                    id,
                    title: spec.title,
                    skill: spec.skill,
                    sections: spec.sections.len() as u32,
                    defined_at: stored.defined_at,
                    problem: None,
                },
                Err(_) => SkillPageSummary {
                    id,
                    title: String::new(),
                    skill: String::new(),
                    sections: 0,
                    defined_at: stored.defined_at,
                    problem: Some(NO_LONGER_VALID.to_string()),
                },
            },
        })
        .collect()
}

/// Warnings for `define_skill_page`'s answer: workspace files not there yet.
pub fn missing_files(page: &PageSpec, workspace_root: &Path) -> Vec<String> {
    page.sections
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let PageSource::WorkspaceFile { feature, path } = &s.source else { return None };
            let target = resolve_workspace(workspace_root, feature, path).ok()?;
            match std::fs::symlink_metadata(&target) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(format!(
                    "sections[{i}].source: {feature}/{path} is not in the workspace yet - the section says so until the skill writes it"
                )),
                _ => None,
            }
        })
        .collect()
}
