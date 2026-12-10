//! The skill preview page routes: define, list and forget the pages a skill
//! draws in TCM: Tools, Skill previews. Each is a thin wrapper over
//! `skills::page_spec`, `page_store` and `page_view`, with the file work off
//! the async threads and an `_in` twin that takes the folders, so a test never
//! touches the process-wide roots.

use crate::skills::page_spec::{refusal_text, validate_body};
use crate::skills::page_store::{self, Saved, PAGES_FULL};
use crate::skills::page_view::{missing_files, summaries};
use crate::skills::workspace::common::{blocking, reply};
use std::path::{Path, PathBuf};

const WHERE: &str = "TCM: Tools, Skill previews";
const NEEDS_ID: &str = "give the id of a preview page (list_skill_pages lists them)";
const FAILED: &str = "That could not be done. Settings → Logs has the details.";
const NOT_A_PAGE_TAIL: &str = "is not a preview page";

fn pages_root() -> Result<PathBuf, (u16, String)> {
    crate::skills::runtime::pages_root().map_err(|e| reply(503, &e))
}

fn work_root() -> Result<PathBuf, (u16, String)> {
    crate::skills::runtime::work_root().map_err(|e| reply(503, &e))
}

/// `POST /skills/page-define` body `{ "spec": ... }`.
pub async fn skill_page_define(body: &str) -> (u16, String) {
    match (pages_root(), work_root()) {
        (Ok(pages), Ok(work)) => skill_page_define_in(&pages, &work, body, &chrono::Utc::now().to_rfc3339()).await,
        (Err(refused), _) | (_, Err(refused)) => refused,
    }
}

pub async fn skill_page_define_in(pages_dir: &Path, work_root: &Path, body: &str, now: &str) -> (u16, String) {
    let (page, spec_json) = match validate_body(body) {
        Ok(ok) => ok,
        Err(errors) => return reply(400, &refusal_text(&errors)),
    };
    let (pages, work, now) = (pages_dir.to_path_buf(), work_root.to_path_buf(), now.to_string());
    let done = blocking(move || {
        let saved = page_store::save(&pages, &page, &spec_json, &now)?;
        Ok::<_, String>((page.id.clone(), saved, missing_files(&page, &work)))
    })
    .await;
    match done {
        Err((code, sentence)) => reply(code, &sentence),
        Ok(Err(e)) if e == PAGES_FULL => reply(409, PAGES_FULL),
        Ok(Err(e)) => reply(500, &e),
        Ok(Ok((id, saved, warnings))) => {
            let answer = serde_json::json!({ "id": id, "replaced": saved == Saved::Replaced, "warnings": warnings, "where": WHERE });
            (200, answer.to_string())
        }
    }
}

/// `GET /skills/pages`: one summary per stored page.
pub async fn skill_pages_list() -> (u16, String) {
    match pages_root() {
        Ok(pages) => skill_pages_list_in(&pages).await,
        Err(refused) => refused,
    }
}

pub async fn skill_pages_list_in(pages_dir: &Path) -> (u16, String) {
    let pages = pages_dir.to_path_buf();
    match blocking(move || summaries(page_store::list(&pages))).await {
        Ok(list) => match serde_json::to_string(&list) {
            Ok(text) => (200, text),
            Err(e) => {
                crate::applog::warn(format!("preview page: the list could not be written: {e}"));
                reply(500, FAILED)
            }
        },
        Err((code, sentence)) => reply(code, &sentence),
    }
}

/// `POST /skills/page-forget` body `{ "id": "..." }`.
pub async fn skill_page_forget(body: &str) -> (u16, String) {
    match pages_root() {
        Ok(pages) => skill_page_forget_in(&pages, body).await,
        Err(refused) => refused,
    }
}

pub async fn skill_page_forget_in(pages_dir: &Path, body: &str) -> (u16, String) {
    let id = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("id").and_then(|i| i.as_str()).map(|i| i.trim().to_string()))
        .filter(|i| !i.is_empty());
    let Some(id) = id else { return reply(400, NEEDS_ID) };
    let pages = pages_dir.to_path_buf();
    let target = id.clone();
    match blocking(move || page_store::remove(&pages, &target)).await {
        Err((code, sentence)) => reply(code, &sentence),
        Ok(Ok(())) => (200, serde_json::json!({ "removed": id }).to_string()),
        Ok(Err(e)) if e.ends_with(NOT_A_PAGE_TAIL) => reply(404, &e),
        Ok(Err(e)) => reply(500, &e),
    }
}
