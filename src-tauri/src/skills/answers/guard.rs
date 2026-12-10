//! The publish guard: which answers on the wiki a publish of the local
//! questions page would remove. The texts are compared, never executed.

use super::blocks::{answer_text, is_open, question_blocks};

/// `"Q{n}"` for each open wiki question that has an answer there but none in
/// the local text, in wiki page order, each once.
pub fn answers_removed(wiki_text: &str, local_text: &str) -> Vec<String> {
    let wiki = wiki_text.replace("\r\n", "\n");
    let local = local_text.replace("\r\n", "\n");
    let wiki_lines: Vec<&str> = wiki.lines().collect();
    let local_lines: Vec<&str> = local.lines().collect();
    let local_blocks = question_blocks(&local_lines);
    let mut out: Vec<String> = Vec::new();
    for block in question_blocks(&wiki_lines) {
        if !is_open(block.section) || answer_text(&wiki_lines, &block).is_empty() {
            continue;
        }
        let kept = local_blocks.iter().any(|b| b.q == block.q && !answer_text(&local_lines, b).is_empty());
        let label = format!("Q{}", block.q);
        if !kept && !out.contains(&label) {
            out.push(label);
        }
    }
    out
}
