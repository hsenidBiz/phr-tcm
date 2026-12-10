//! The publish guard: which answers on the wiki a publish of the local
//! questions page would remove. The texts are compared, never executed.

use super::blocks::{answer_text, is_open, question_blocks};

/// `"Q{n}"` for each open wiki question that has an answer there but none, or
/// a different one, in the local text, in wiki page order, each once.
pub fn answers_removed(wiki_text: &str, local_text: &str) -> Vec<String> {
    let wiki = wiki_text.replace("\r\n", "\n");
    let local = local_text.replace("\r\n", "\n");
    let wiki_lines: Vec<&str> = wiki.lines().collect();
    let local_lines: Vec<&str> = local.lines().collect();
    let local_blocks = question_blocks(&local_lines);
    let mut out: Vec<String> = Vec::new();
    for block in question_blocks(&wiki_lines) {
        if !is_open(block.section) || answer_text(&wiki_lines, &block).trim().is_empty() {
            continue;
        }
        let wiki_answer = same_text(&answer_text(&wiki_lines, &block));
        let kept = local_blocks.iter().any(|b| b.q == block.q && same_text(&answer_text(&local_lines, b)) == wiki_answer);
        let label = format!("Q{}", block.q);
        if !kept && !out.contains(&label) {
            out.push(label);
        }
    }
    out
}

/// An answer with trailing spaces trimmed from each line, for comparing.
fn same_text(answer: &str) -> String {
    answer.lines().map(str::trim_end).collect::<Vec<_>>().join("\n")
}
