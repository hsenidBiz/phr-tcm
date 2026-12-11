//! Where a target's answers live: the one choice read and save both make, so
//! they can never disagree.
//!
//! A local-only workspace answers into its own file and never reaches the
//! wiki. Another workspace answers on the wiki when its questions page is
//! there, and into its own file when the wiki says the page does not exist.
//! A wiki read that FAILED is an error, never a reason to use the local file.

use std::path::Path;

use super::target::{questions_path, resolve, wiki_failure, Resolved, NO_QUESTIONS_PAGE, NO_VERSION};
use super::view::{AnswerStore, AnswerTarget};
use crate::ado::AdoClient;

/// The questions' home, with what was read from the wiki when that is it.
pub enum Located {
    Wiki { r: Resolved, page_path: String, content: String, version: String },
    Workspace { r: Resolved, feature: String, store: AnswerStore },
}

pub async fn locate(
    c: &AdoClient,
    work_root: &Path,
    org: &str,
    target: &AnswerTarget,
    fallback: &str,
) -> Result<Located, String> {
    let r = resolve(c, work_root, org, target).await?;
    let local = |r: Resolved, store| match target {
        AnswerTarget::Workspace { feature } => Ok(Located::Workspace { feature: feature.clone(), r, store }),
        AnswerTarget::Wiki { .. } => Err(NO_QUESTIONS_PAGE.to_string()),
    };
    if r.local_only {
        return local(r, AnswerStore::WorkspaceLocalOnly);
    }
    let page_path = questions_path(&r.feature_path);
    match c.wiki_page_versioned(&r.w, &page_path, true).await {
        Ok(Some(p)) => {
            let version = p.version.ok_or_else(|| NO_VERSION.to_string())?;
            Ok(Located::Wiki { r, page_path, content: p.content, version })
        }
        Ok(None) => local(r, AnswerStore::Workspace),
        Err(e) => Err(wiki_failure(&e, fallback)),
    }
}
