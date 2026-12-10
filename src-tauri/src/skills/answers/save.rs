//! Previewing the answers on the questions page and saving them to the wiki.
//!
//! Nothing here touches a workspace folder: the wiki page is the only thing
//! written, through the one audited page write, with the version that was
//! read. No answer text is ever logged.

use std::path::Path;

use super::fill::fill_answers;
use super::target::{questions_path, resolve, wiki_failure, NO_QUESTIONS_PAGE, NO_VERSION};
use super::view::{AnswerTarget, AnswersPreview, AnswersRequest, AnswersSaved};
use crate::ado::wiki_write::WikiWriteError;
use crate::ado::{AdoClient, AdoError};
use crate::skills::workspace::text_sha;

pub const LOCAL_ONLY_SAVE: &str = "The analysis is local only, so nothing is saved to the wiki.";
pub const SHOWN_MOVED: &str = "The answers changed since they were shown. Look at the changes again, then save.";
pub const SAVE_FAILED: &str = "The answers could not be saved. Settings → Logs has the details.";
pub const FORBIDDEN_WRITE: &str = "Your account is not allowed to change that wiki page.";

/// Who answers and when. Rust's own values: never taken from the webview.
pub struct Signer {
    pub name: String,
    pub date: String,
}

/// The page as read and the page as it would be, or `None` when it moved.
struct Prepared {
    w: crate::ado::wiki_read::WikiRef,
    feature_path: String,
    page_path: String,
    old: String,
    new: String,
}

async fn prepare(
    c: &AdoClient,
    work_root: &Path,
    org: &str,
    target: &AnswerTarget,
    req: &AnswersRequest,
    signer: &Signer,
) -> Result<Option<Prepared>, String> {
    let r = resolve(c, work_root, org.trim(), target).await?;
    if r.local_only {
        return Err(LOCAL_ONLY_SAVE.to_string());
    }
    let page_path = questions_path(&r.feature_path);
    let page = match c.wiki_page_versioned(&r.w, &page_path, true).await {
        Ok(Some(p)) => p,
        Ok(None) => return Err(NO_QUESTIONS_PAGE.to_string()),
        Err(e) => return Err(wiki_failure(&e, SAVE_FAILED)),
    };
    let version = page.version.ok_or_else(|| NO_VERSION.to_string())?;
    if version != req.version {
        return Ok(None);
    }
    let old = page.content.replace("\r\n", "\n");
    let new = fill_answers(&old, &req.answers, &signer.name, req.role, &signer.date)?;
    Ok(Some(Prepared { w: r.w, feature_path: r.feature_path, page_path, old, new }))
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
    match c.put_wiki_page(&p.w, &p.feature_path, &p.page_path, &p.new, Some(&req.version)).await {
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
