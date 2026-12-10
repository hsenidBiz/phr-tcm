//! Which wiki page the answers go to: the one a workspace's registry names,
//! or the one found from a feature page the person picked. Answer-only: a
//! wiki pick needs no skill and no workspace folder.

use std::path::Path;

use super::view::AnswerTarget;
use crate::ado::wiki_read::WikiRef;
use crate::ado::{AdoClient, AdoError};
use crate::skills::workspace::common::{ado_text, blocking};
use crate::skills::workspace::links::page_path;
use crate::skills::workspace::setup::{leaf, normalize_path};
use crate::skills::workspace::setup_read::find_feature_page;
use crate::skills::workspace::{open_in, ANALYSIS};

pub const NO_FEATURE_PAGE: &str = "That feature page was not found on the wiki.";
pub const NO_QUESTIONS_PAGE: &str = "This feature has no Questions and answers page under Test Analysis on the wiki yet.";
pub const NO_VERSION: &str =
    "The questions page was read without its version, so answers cannot be saved to it. Try again. Settings → Logs has the details.";
pub const READ_FAILED: &str = "The questions could not be read. Settings → Logs has the details.";

/// A target resolved to the wiki and the feature it names.
pub struct Resolved {
    pub w: WikiRef,
    pub feature_path: String,
    pub title: String,
    pub local_only: bool,
    /// The registry's version of `questions-and-answers.md` (a workspace only).
    pub recorded: Option<String>,
}

/// The wiki path of a feature's questions page.
pub fn questions_path(feature_path: &str) -> String {
    page_path(feature_path, ANALYSIS.parent, Some(ANALYSIS.pages[1].1))
}

/// A sentence for a failed wiki call: sign-in, permission and rate-limit
/// sentences and network sentences are said as they are; the rest is logged.
pub(crate) fn wiki_failure(e: &AdoError, fallback: &str) -> String {
    match e {
        AdoError::Network(s) => s.clone(),
        AdoError::Unauthorized | AdoError::Forbidden | AdoError::RateLimited { .. } => ado_text(e).1,
        other => {
            crate::applog::warn(format!("skills: answers wiki call failed: {other:?}"));
            fallback.to_string()
        }
    }
}

/// The feature page's path from a page under it: drop `Test Analysis` and
/// `Questions and answers`, or `Test Analysis` alone. `None` when nothing is left.
fn feature_of(page: &str) -> Option<String> {
    let mut segs: Vec<&str> = page.trim_matches('/').split('/').filter(|s| !s.is_empty()).collect();
    let n = segs.len();
    let is = |s: &str, want: &str| s.eq_ignore_ascii_case(want);
    if n >= 2 && is(segs[n - 2], ANALYSIS.parent) && is(segs[n - 1], ANALYSIS.pages[1].1) {
        segs.truncate(n - 2);
    } else if n >= 1 && is(segs[n - 1], ANALYSIS.parent) {
        segs.truncate(n - 1);
    }
    if segs.is_empty() {
        None
    } else {
        Some(format!("/{}", segs.join("/")))
    }
}

pub async fn resolve(c: &AdoClient, work_root: &Path, org: &str, target: &AnswerTarget) -> Result<Resolved, String> {
    match target {
        AnswerTarget::Workspace { feature } => {
            let (root, signed_in, feature) = (work_root.to_path_buf(), org.to_string(), feature.clone());
            let opened = blocking(move || open_in(&root, &feature, Some(&signed_in))).await.map_err(|f| f.1)?;
            let (_, reg) = opened.map_err(|f| f.1)?;
            let feature_path = normalize_path(&reg.wiki.feature_path);
            Ok(Resolved {
                w: WikiRef { org: org.trim().to_string(), project: reg.wiki.project.clone(), wiki: reg.wiki.wiki.clone() },
                title: leaf(&feature_path).to_string(),
                feature_path,
                local_only: reg.local_only,
                recorded: reg.stages.analysis.pages.get(ANALYSIS.pages[1].0).and_then(|r| r.version.clone()),
            })
        }
        AnswerTarget::Wiki { project, wiki, path } => {
            let w = WikiRef { org: org.to_string(), project: project.clone(), wiki: wiki.clone() };
            let found = find_feature_page(c, &w, path, true).await.map_err(|(code, s)| {
                if code == 404 {
                    NO_FEATURE_PAGE.to_string()
                } else {
                    s
                }
            })?;
            let feature_path = feature_of(&normalize_path(&found.path)).ok_or_else(|| NO_FEATURE_PAGE.to_string())?;
            Ok(Resolved { w, title: leaf(&feature_path).to_string(), feature_path, local_only: false, recorded: None })
        }
    }
}
