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
