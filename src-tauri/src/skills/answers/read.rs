//! Reading a feature's questions for answering: from the wiki page, or from
//! the workspace's own file when the analysis is local only or unpublished.

use std::path::Path;

use super::local::{read_local, LOCAL_PAGE};
use super::store::{locate, Located};
use super::target::READ_FAILED;
use super::view::{AnswerStore, AnswerTarget, QuestionsRead};
use crate::ado::AdoClient;
use crate::skills::workspace::text_sha;

pub async fn read_questions(
    c: &AdoClient,
    work_root: &Path,
    org: &str,
    target: &AnswerTarget,
    answering_as: Option<String>,
) -> Result<QuestionsRead, String> {
    match locate(c, work_root, org, target, READ_FAILED).await? {
        Located::Wiki { r, page_path, content, version } => {
            let newer_on_wiki = r.recorded.as_ref().is_some_and(|rec| *rec != version);
            Ok(QuestionsRead::Page {
                title: r.title,
                page_path,
                text: content.replace("\r\n", "\n"),
                version,
                answering_as,
                newer_on_wiki,
                store: AnswerStore::Wiki,
            })
        }
        Located::Workspace { r, feature, store } => {
            let Some(raw) = read_local(work_root, org.trim(), &feature)? else {
                return Ok(QuestionsRead::NoQuestionsYet);
            };
            Ok(QuestionsRead::Page {
                title: r.title,
                page_path: LOCAL_PAGE.to_string(),
                text: raw.replace("\r\n", "\n"),
                version: text_sha(&raw),
                answering_as,
                newer_on_wiki: false,
                store,
            })
        }
    }
}
