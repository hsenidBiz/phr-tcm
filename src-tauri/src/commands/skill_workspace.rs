//! The Test Case Generator screen's own commands over the skill workspaces.
//! Each wraps the functions the AI bridge routes use (`skills::workspace::view`);
//! every one refuses while Experimental features are off.

use crate::skills::workspace::journeys_read::{self, SkillJourneys};
use crate::skills::workspace::mindmap_read::{self, SkillMindmapView};
use crate::skills::workspace::history::read_root;
use crate::skills::workspace::feature_pbi::UploadTarget;
use crate::skills::workspace::screen_reads;
use crate::skills::workspace::view::{self, SkillDesignCaseView, SkillPicture, SkillUploadView, SkillWorkspaceSummary, SkillWorkspaceView};

const FAILED: &str = "That could not be done. Settings → Logs has the details.";

pub(crate) async fn blocking<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tokio::task::spawn_blocking(job).await.map_err(|e| {
        crate::applog::warn(format!("skills: a workspace read stopped: {e}"));
        FAILED.to_string()
    })
}

/// The folder a read looks in: the live workspaces, or a cleared copy's stamp folder.
/// The history folder is only resolved when a stamp is given.
fn read_root_of(cleared: Option<&str>) -> Result<std::path::PathBuf, String> {
    let work = crate::skills::runtime::work_root()?;
    match cleared {
        None => Ok(work),
        Some(_) => read_root(work, &crate::skills::runtime::history_root()?, cleared),
    }
}

/// The organization's workspaces, by title.
#[tauri::command]
#[specta::specta]
pub async fn skill_workspaces(organization: String) -> Result<Vec<SkillWorkspaceSummary>, String> {
    crate::experimental::require()?;
    let root = crate::skills::runtime::work_root()?;
    blocking(move || view::workspaces_in(&root, &organization)).await
}

/// One workspace: its stages, the next step, the steps that wait, its files.
#[tauri::command]
#[specta::specta]
pub async fn skill_workspace_status(organization: String, feature: String, cleared: Option<String>) -> Result<SkillWorkspaceView, String> {
    crate::experimental::require()?;
    let root = read_root_of(cleared.as_deref())?;
    blocking(move || view::status_in(&root, &organization, &feature)).await?
}

/// A text file of a workspace, by its path inside the workspace folder.
#[tauri::command]
#[specta::specta]
pub async fn skill_workspace_file(organization: String, feature: String, path: String, cleared: Option<String>) -> Result<String, String> {
    crate::experimental::require()?;
    let root = read_root_of(cleared.as_deref())?;
    blocking(move || view::file_in(&root, &organization, &feature, &path)).await?
}

/// The design's test cases with the title and tags the upload sends. `pbi` None leaves the PBI tag out.
#[tauri::command]
#[specta::specta]
pub async fn skill_design_cases(organization: String, feature: String, pbi: Option<i32>, cleared: Option<String>) -> Result<Vec<SkillDesignCaseView>, String> {
    crate::experimental::require()?;
    let root = read_root_of(cleared.as_deref())?;
    blocking(move || screen_reads::design_cases_in(&root, &organization, &feature, pbi)).await?
}

/// A picture of a workspace's `requirement|solution/attachments/` folder, for the screen to show.
#[tauri::command]
#[specta::specta]
pub async fn skill_workspace_picture(organization: String, feature: String, path: String, cleared: Option<String>) -> Result<SkillPicture, String> {
    crate::experimental::require()?;
    let root = read_root_of(cleared.as_deref())?;
    blocking(move || screen_reads::picture_in(&root, &organization, &feature, &path)).await?
}

/// The analysis journeys layout as placed geometry, or the reason to show the picture instead.
#[tauri::command]
#[specta::specta]
pub async fn skill_journeys_layout(organization: String, feature: String, cleared: Option<String>) -> Result<SkillJourneys, String> {
    crate::experimental::require()?;
    let root = read_root_of(cleared.as_deref())?;
    blocking(move || journeys_read::journeys_in(&root, &organization, &feature)).await?
}

/// The test design mind map drawn without its key, and the key as items, or the reason to show the picture instead.
#[tauri::command]
#[specta::specta]
pub async fn skill_mindmap_view(organization: String, feature: String, cleared: Option<String>) -> Result<SkillMindmapView, String> {
    crate::experimental::require()?;
    let root = read_root_of(cleared.as_deref())?;
    blocking(move || mindmap_read::mindmap_in(&root, &organization, &feature)).await?
}

/// The PBI the feature's cases go to: the recorded one, or the PBI under the feature's work item.
#[tauri::command]
#[specta::specta]
pub async fn skill_upload_target(app: tauri::AppHandle, organization: String, feature: String) -> Result<UploadTarget, String> {
    crate::experimental::require()?;
    let root = crate::skills::runtime::work_root()?;
    let token = crate::state::get_fresh_token(&app).await.map_err(|e| crate::skills::workspace::common::ado_text(&e).1)?;
    let client = crate::ado::AdoClient::new(token);
    crate::skills::workspace::feature_pbi::upload_target(&client, &root, &organization, &feature).await
}

/// Queue the feature's test cases for the PBI selected in the app, or read their ids back.
#[tauri::command]
#[specta::specta]
pub async fn skill_upload(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    feature: String,
    pbi: crate::ai_bridge::CurrentPbi,
    module: Option<String>,
) -> Result<SkillUploadView, String> {
    crate::experimental::require()?;
    let root = crate::skills::runtime::work_root()?;
    let token = crate::state::get_fresh_token(&app).await.map_err(|e| crate::skills::workspace::common::ado_text(&e).1)?;
    let client = crate::ado::AdoClient::new(token);
    let target_pbi = pbi.id;
    let ctx = crate::ai_bridge::BridgeContext { org: organization, project, current_pbi: Some(pbi), ..Default::default() };
    let out = view::upload_in(&ctx, &client, &root, &feature, module.as_deref()).await?;
    if let Some(path) = out.file.filter(|_| out.view.queued + out.view.waiting > 0) {
        use tauri_specta::Event as _;
        let _ = crate::events::IntakeOutputPath { path, pbi: Some(target_pbi) }.emit(&app);
    }
    Ok(out.view)
}
