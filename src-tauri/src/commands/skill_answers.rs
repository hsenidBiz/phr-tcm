//! The questions-and-answers screen's commands over the answers. The name
//! and the date an answer is signed with come from Rust (the signed-in
//! account and today's date), never from the webview; every one refuses
//! while Experimental features are off.

use std::path::PathBuf;

use crate::ado::AdoClient;
use crate::skills::answers::read::read_questions;
use crate::skills::answers::save::{preview_answers, save_answers, Signer};
use crate::skills::answers::signer::{signer_name, NO_NAME};
use crate::skills::answers::view::{AnswerTarget, AnswersPreview, AnswersRequest, AnswersSaved, QuestionsRead};
use crate::skills::workspace::common::{ado_text, today};

/// The folder workspaces live in, for a workspace target only: a feature
/// page picked on the wiki needs no skill, workspace or skill folder.
fn root_for(target: &AnswerTarget) -> Result<PathBuf, String> {
    match target {
        AnswerTarget::Workspace { .. } => crate::skills::runtime::work_root(),
        AnswerTarget::Wiki { .. } => Ok(PathBuf::new()),
    }
}

async fn client(app: &tauri::AppHandle) -> Result<AdoClient, String> {
    let token = crate::state::get_fresh_token(app).await.map_err(|e| ado_text(&e).1)?;
    Ok(AdoClient::new(token))
}

/// The signed-in account's display name, cleaned for signing.
async fn signed_name(c: &AdoClient, org: &str) -> Option<String> {
    match c.connected_user_cached(org).await {
        Ok(u) => signer_name(&u.display_name),
        Err(e) => {
            crate::applog::warn(format!("skills: the signed-in name could not be read: {e:?}"));
            None
        }
    }
}

async fn signer(c: &AdoClient, org: &str) -> Result<Signer, String> {
    let name = signed_name(c, org).await.ok_or_else(|| NO_NAME.to_string())?;
    Ok(Signer { name, date: today() })
}

/// The feature's published questions page, for answering.
#[tauri::command]
#[specta::specta]
pub async fn skill_questions_read(app: tauri::AppHandle, organization: String, target: AnswerTarget) -> Result<QuestionsRead, String> {
    crate::experimental::require()?;
    let root = root_for(&target)?;
    let c = client(&app).await?;
    let org = organization.trim();
    let answering_as = signed_name(&c, org).await;
    read_questions(&c, &root, org, &target, answering_as).await
}

/// What the questions page would look like with the answers filled in.
#[tauri::command]
#[specta::specta]
pub async fn skill_answers_preview(
    app: tauri::AppHandle,
    organization: String,
    target: AnswerTarget,
    request: AnswersRequest,
) -> Result<AnswersPreview, String> {
    crate::experimental::require()?;
    let root = root_for(&target)?;
    let c = client(&app).await?;
    let org = organization.trim();
    let who = signer(&c, org).await?;
    preview_answers(&c, &root, org, &target, &request, &who).await
}

/// Save the answers to the wiki page, if it is still as the person was shown.
#[tauri::command]
#[specta::specta]
pub async fn skill_answers_save(
    app: tauri::AppHandle,
    organization: String,
    target: AnswerTarget,
    request: AnswersRequest,
    shown: String,
) -> Result<AnswersSaved, String> {
    crate::experimental::require()?;
    let root = root_for(&target)?;
    let c = client(&app).await?;
    let org = organization.trim();
    let who = signer(&c, org).await?;
    save_answers(&c, &root, org, &target, &request, &shown, &who).await
}
