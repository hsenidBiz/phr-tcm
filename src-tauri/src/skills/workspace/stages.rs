//! The two stages that have pages (`STAGES` of the published `workspace.py`):
//! the wiki parent page, the local folder, and each markdown file with the
//! name of its wiki sub-page. The first page is the stage's main page.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StageSpec {
    pub key: &'static str,
    pub parent: &'static str,
    pub folder: &'static str,
    pub what: &'static str,
    /// (local file, wiki sub-page title)
    pub pages: [(&'static str, &'static str); 2],
}

pub const ANALYSIS: StageSpec = StageSpec {
    key: "analysis",
    parent: "Test Analysis",
    folder: "test-analysis",
    what: "Test analysis",
    pages: [("test-analysis.md", "Test analysis"), ("questions-and-answers.md", "Questions and answers")],
};

pub const DESIGN: StageSpec = StageSpec {
    key: "design",
    parent: "Test Design",
    folder: "test-design",
    what: "Test design",
    pages: [("test-design.md", "Test design"), ("test-cases.md", "Test cases")],
};

/// Files in a stage's folder that are attached to the wiki, by extension.
pub const ATTACHMENT_TYPES: [&str; 2] = [".svg", ".json"];

/// The stages that have pages, in order.
pub const STAGES: [StageSpec; 2] = [ANALYSIS, DESIGN];
