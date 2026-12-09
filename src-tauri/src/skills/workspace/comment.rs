//! The task comment of a publish (`comment_for` of the published
//! `workspace.py`, and `references/comments.md`): what was uploaded, and
//! nothing else. Lines are (plain text, HTML); the HTML goes through the app's
//! one escaper.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::registry::read_cases;
use super::stages::{StageSpec, ANALYSIS, DESIGN};
use crate::html_escape::esc;
use crate::skills::local::read_capped;

const MAX_ANALYSIS_BYTES: u64 = 4 * 1024 * 1024;

static OPEN_QUESTIONS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"Open questions: (\d+) of (\d+)").expect("open questions pattern"));

/// The comment as lines of (text, html). `urls`: (page title, page address).
/// A file that cannot be read leaves its line out, as a file with no such line does.
pub fn comment_lines(dir: &Path, stage: &StageSpec, urls: &[(String, String)]) -> Vec<(String, String)> {
    let intro = format!("{} uploaded to the wiki.", stage.what);
    let plain = urls.iter().map(|(t, u)| format!("{t}: {u}")).collect::<Vec<_>>().join(", ");
    let rich = urls
        .iter()
        .map(|(t, u)| format!("<a href=\"{}\">{}</a>", esc(u), esc(t)))
        .collect::<Vec<_>>()
        .join(", ");
    let mut lines = vec![(intro.clone(), intro), (format!("Pages: {plain}"), format!("Pages: {rich}"))];
    let extra = if stage.key == ANALYSIS.key {
        open_questions(dir)
    } else if stage.key == DESIGN.key {
        case_counts(dir)
    } else {
        None
    };
    if let Some(extra) = extra {
        let html = esc(&extra);
        lines.push((extra, html));
    }
    lines
}

fn open_questions(dir: &Path) -> Option<String> {
    let text = read_capped(&dir.join(ANALYSIS.folder).join("test-analysis.md"), MAX_ANALYSIS_BYTES).ok()??;
    let m = OPEN_QUESTIONS.captures(&text)?;
    Some(format!("Open questions: {} of {}.", &m[1], &m[2]))
}

/// `Test cases: 12 (7 positive, 5 negative).`, the kinds in the order they first appear.
/// A case with no text `type` counts as `other`.
fn case_counts(dir: &Path) -> Option<String> {
    let (_, cases) = read_cases(dir).ok()?;
    if cases.is_empty() {
        return None;
    }
    let mut kinds: Vec<(String, usize)> = Vec::new();
    for c in &cases {
        let kind = c.get("type").and_then(|t| t.as_str()).unwrap_or("other");
        match kinds.iter_mut().find(|(k, _)| k == kind) {
            Some((_, n)) => *n += 1,
            None => kinds.push((kind.to_string(), 1)),
        }
    }
    let parts: Vec<String> = kinds.iter().map(|(k, n)| format!("{n} {k}")).collect();
    Some(format!("Test cases: {} ({}).", cases.len(), parts.join(", ")))
}

/// `<p>…</p>` per line, from the HTML half.
pub fn comment_html(lines: &[(String, String)]) -> String {
    lines.iter().map(|(_, html)| format!("<p>{html}</p>")).collect()
}
