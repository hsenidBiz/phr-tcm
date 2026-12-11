//! The shapes the answers commands share with the webview.

use serde::{Deserialize, Serialize};

/// Which seat the person answers from. Written next to their name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum AnswerRole {
    Ba,
    SolutionEngineer,
}

impl AnswerRole {
    pub fn label(self) -> &'static str {
        match self {
            AnswerRole::Ba => "BA",
            AnswerRole::SolutionEngineer => "Solution Engineer",
        }
    }
}

/// One answer the person wrote for question `q`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct AnswerInput {
    pub q: u32,
    pub answer: String,
    #[serde(default)]
    pub document_updated: Option<String>,
}

/// Where the questions are: a workspace on this machine, or a feature page on the wiki.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AnswerTarget {
    Workspace { feature: String },
    Wiki { project: String, wiki: String, path: String },
}

/// What reading a feature's questions page found.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum QuestionsRead {
    /// A workspace with no local questions file and no questions page on the wiki.
    NoQuestionsYet,
    Page {
        title: String,
        page_path: String,
        text: String,
        version: String,
        answering_as: Option<String>,
        newer_on_wiki: bool,
        store: AnswerStore,
    },
}

/// Where the questions were read from, and so where the answers are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum AnswerStore {
    /// The feature's page on the wiki.
    Wiki,
    /// The workspace's own file, because the wiki has no questions page yet.
    Workspace,
    /// The workspace's own file, because the analysis is local only.
    WorkspaceLocalOnly,
}

/// The answers the person wrote, and the page version they were written against.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct AnswersRequest {
    pub version: String,
    pub answers: Vec<AnswerInput>,
    pub role: AnswerRole,
}

/// What the page would look like with the answers filled in.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum AnswersPreview {
    Ready { page_path: String, old_text: String, new_text: String, shown: String },
    Changed,
}

/// What saving the answers did.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum AnswersSaved {
    Saved,
    Changed,
}
