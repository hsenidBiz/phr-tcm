//! The questions file in a workspace's own folder: read it, and write the
//! answers into it. Used when the analysis is local only, or its questions
//! page is not on the wiki yet. No answer text and no path is ever logged.

use std::path::Path;

use super::save::SAVE_FAILED;
use super::target::READ_FAILED;
use super::view::AnswersSaved;
use crate::skills::local::{read_capped, ReadError};
use crate::skills::workspace::common::blocking;
use crate::skills::workspace::{join_no_links, open_in, text_sha, ANALYSIS, SETUP_LOCK};

/// What the preview calls a workspace file's page, in place of a wiki path.
pub const LOCAL_PAGE: &str = "Questions and answers";

const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// The file's path inside a workspace folder, with no link on the way.
fn file_in(dir: &Path) -> Result<std::path::PathBuf, String> {
    join_no_links(dir, &[ANALYSIS.folder, ANALYSIS.pages[1].0]).map_err(|e| {
        crate::applog::warn(format!("skills: the local questions file is not reachable: {e}"));
        READ_FAILED.to_string()
    })
}

fn read_in(dir: &Path) -> Result<Option<String>, String> {
    let path = file_in(dir)?;
    read_capped(&path, MAX_BYTES).map_err(|e| {
        let kind = match e {
            ReadError::TooLarge => "too large",
            ReadError::NotText => "not text",
            ReadError::Io => "unreadable",
        };
        crate::applog::warn(format!("skills: the local questions file is {kind}"));
        READ_FAILED.to_string()
    })
}

/// The workspace's questions file exactly as written, or `None` when it is not there.
pub fn read_local(work_root: &Path, org: &str, feature: &str) -> Result<Option<String>, String> {
    let (dir, _) = open_in(work_root, feature, Some(org)).map_err(|f| f.1)?;
    read_in(&dir)
}

/// Write `new_text` over the file, if it is still the one `version` names.
pub async fn save_local(
    work_root: &Path,
    org: &str,
    feature: &str,
    version: &str,
    new_text: &str,
) -> Result<AnswersSaved, String> {
    let _one_at_a_time = SETUP_LOCK.lock().await;
    let (root, org_s, feat, version_s, text) =
        (work_root.to_path_buf(), org.to_string(), feature.to_string(), version.to_string(), new_text.to_string());
    let saved = blocking(move || -> Result<AnswersSaved, String> {
        let (dir, _) = open_in(&root, &feat, Some(&org_s)).map_err(|f| f.1)?;
        let Some(now) = read_in(&dir)? else { return Ok(AnswersSaved::Changed) };
        if text_sha(&now) != version_s {
            return Ok(AnswersSaved::Changed);
        }
        let path = file_in(&dir)?;
        crate::ai_tools::atomic_write(&path, &text).map_err(|e| {
            crate::applog::warn(format!("skills: the local questions file could not be written: {e}"));
            SAVE_FAILED.to_string()
        })?;
        Ok(AnswersSaved::Saved)
    })
    .await
    .map_err(|f| f.1)??;
    if saved == AnswersSaved::Saved {
        crate::applog::info("skills: answers saved to the workspace file".to_string());
        crate::skills::events::workspace_changed(feature);
    }
    Ok(saved)
}
