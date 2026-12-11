//! Previewing the answers and saving them: to the wiki page through the one
//! audited page write, with the version that was read, or into the
//! workspace's own questions file (`local.rs`). No answer text is ever logged.

use std::path::Path;

use super::fill::fill_answers;
use super::local::{read_local, save_local, LOCAL_PAGE};
use super::store::{locate, Located};
use super::target::wiki_failure;
use super::view::{AnswerTarget, AnswersPreview, AnswersRequest, AnswersSaved};
use crate::ado::wiki_write::WikiWriteError;
use crate::ado::{AdoClient, AdoError};
use crate::skills::workspace::text_sha;

pub const NO_QUESTIONS_LOCAL: &str = "The analysis has not written its questions yet.";
pub const SHOWN_MOVED: &str = "The answers changed since they were shown. Look at the changes again, then save.";
pub const SAVE_FAILED: &str = "The answers could not be saved. Settings → Logs has the details.";
pub const FORBIDDEN_WRITE: &str = "Your account is not allowed to change that wiki page.";

/// Who answers and when. Rust's own values: never taken from the webview.
pub struct Signer {
    pub name: String,
    pub date: String,
}

/// Where the filled text goes: a wiki page, or the workspace's own file.
enum Dest {
    Wiki { w: crate::ado::wiki_read::WikiRef, feature_path: String },
    Workspace { feature: String },
}

/// The page as read and the page as it would be.
struct Prepared {
    dest: Dest,
    page_path: String,
    old: String,
    new: String,
}

/// `None` when the text moved since the person read it.
async fn prepare(
    c: &AdoClient,
    work_root: &Path,
    org: &str,
    target: &AnswerTarget,
    req: &AnswersRequest,
    signer: &Signer,
) -> Result<Option<Prepared>, String> {
    let org = org.trim();
    let (dest, page_path, raw, version) = match locate(c, work_root, org, target, SAVE_FAILED).await? {
        Located::Wiki { r, page_path, content, version } => {
            (Dest::Wiki { w: r.w, feature_path: r.feature_path }, page_path, content, version)
        }
        Located::Workspace { feature, .. } => {
            let raw = read_local(work_root, org, &feature)?.ok_or_else(|| NO_QUESTIONS_LOCAL.to_string())?;
            let version = text_sha(&raw);
            (Dest::Workspace { feature }, LOCAL_PAGE.to_string(), raw, version)
        }
    };
    if version != req.version {
        return Ok(None);
    }
    let old = raw.replace("\r\n", "\n");
    let new = fill_answers(&old, &req.answers, &signer.name, req.role, &signer.date)?;
    Ok(Some(Prepared { dest, page_path, old, new }))
}

pub async fn preview_answers(
    c: &AdoClient,
    work_root: &Path,
    org: &str,
    target: &AnswerTarget,
    req: &AnswersRequest,
    signer: &Signer,
) -> Result<AnswersPreview, String> {
    Ok(match prepare(c, work_root, org, target, req, signer).await? {
        None => AnswersPreview::Changed,
        Some(p) => {
            let shown = text_sha(&p.new);
            AnswersPreview::Ready { page_path: p.page_path, old_text: p.old, new_text: p.new, shown }
        }
    })
}

pub async fn save_answers(
    c: &AdoClient,
    work_root: &Path,
    org: &str,
    target: &AnswerTarget,
    req: &AnswersRequest,
    shown: &str,
    signer: &Signer,
) -> Result<AnswersSaved, String> {
    let Some(p) = prepare(c, work_root, org, target, req, signer).await? else {
        return Ok(AnswersSaved::Changed);
    };
    if text_sha(&p.new) != shown {
        return Err(SHOWN_MOVED.to_string());
    }
    let (w, feature_path) = match &p.dest {
        Dest::Wiki { w, feature_path } => (w, feature_path),
        Dest::Workspace { feature } => {
            return save_local(work_root, org.trim(), feature, &req.version, &p.new).await;
        }
    };
    match c.put_wiki_page(w, feature_path, &p.page_path, &p.new, Some(&req.version)).await {
        Ok(_) => {
            crate::applog::info(format!("skills: answers saved for {} question(s)", req.answers.len()));
            Ok(AnswersSaved::Saved)
        }
        Err(WikiWriteError::Changed { .. }) => Ok(AnswersSaved::Changed),
        Err(WikiWriteError::Refused(s)) => Err(s),
        Err(WikiWriteError::Ado(AdoError::Forbidden)) => Err(FORBIDDEN_WRITE.to_string()),
        Err(WikiWriteError::Ado(e)) => Err(wiki_failure(&e, SAVE_FAILED)),
        Err(WikiWriteError::NameTaken) => {
            crate::applog::warn("skills: answers save met a name-taken refusal".to_string());
            Err(SAVE_FAILED.to_string())
        }
    }
}
