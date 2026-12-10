//! Reading a feature's published questions page for answering.

use std::path::Path;

use super::target::{questions_path, resolve, wiki_failure, NO_QUESTIONS_PAGE, NO_VERSION, READ_FAILED};
use super::view::{AnswerTarget, QuestionsRead};
use crate::ado::AdoClient;

pub async fn read_questions(
    c: &AdoClient,
    work_root: &Path,
    org: &str,
    target: &AnswerTarget,
    answering_as: Option<String>,
) -> Result<QuestionsRead, String> {
    let r = resolve(c, work_root, org, target).await?;
    if r.local_only {
        return Ok(QuestionsRead::LocalOnly);
    }
    let page_path = questions_path(&r.feature_path);
    let page = match c.wiki_page_versioned(&r.w, &page_path, true).await {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match target {
                AnswerTarget::Workspace { .. } => Ok(QuestionsRead::NotPublished),
                AnswerTarget::Wiki { .. } => Err(NO_QUESTIONS_PAGE.to_string()),
            }
        }
        Err(e) => return Err(wiki_failure(&e, READ_FAILED)),
    };
    let version = page.version.ok_or_else(|| NO_VERSION.to_string())?;
    let newer_on_wiki = r.recorded.as_ref().is_some_and(|rec| *rec != version);
    Ok(QuestionsRead::Page {
        title: r.title,
        page_path,
        text: page.content.replace("\r\n", "\n"),
        version,
        answering_as,
        newer_on_wiki,
    })
}
