//! Writing answers into the four answer lines of each named open question.

use super::blocks::{is_open, needs_escape, question_blocks};
use super::view::{AnswerInput, AnswerRole};

pub const NOTHING_TO_SAVE: &str = "Write an answer first.";
pub const EMPTY_ANSWER: &str = "Each answer needs some text.";
pub const MAX_ANSWER_CHARS: usize = 10_000;

pub fn too_long() -> String {
    "An answer is longer than 10,000 characters: shorten it.".to_string()
}
pub fn answered_twice(q: u32) -> String {
    format!("Q{q} is answered twice.")
}
pub fn not_open(q: u32) -> String {
    format!("Q{q} is not an open question on the page any more.")
}
pub fn no_answer_lines(q: u32) -> String {
    format!("Q{q} does not have the four answer lines the questions page gives each question, so it cannot be answered here.")
}
pub fn same_number(q: u32) -> String {
    format!("The page has two open questions numbered Q{q}, so neither is answered here.")
}

/// The typed answer as trimmed, non-empty single lines with control characters gone.
fn clean_lines(answer: &str) -> Vec<String> {
    let kept: String = answer
        .chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .map(|c| if c == '\t' { ' ' } else { c })
        .collect();
    kept.split('\n')
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

fn one_line(s: &str) -> String {
    let spaced: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn answer_block(lines: &[String]) -> Vec<String> {
    let last = lines.len() - 1;
    let mut out: Vec<String> = Vec::with_capacity(lines.len() + 1);
    for (i, l) in lines.iter().enumerate() {
        let mut s = if i == 0 {
            format!("Answer: {l}")
        } else if needs_escape(l) {
            format!("\\{l}")
        } else {
            l.clone()
        };
        if i != last {
            s.push_str("  ");
        }
        out.push(s);
    }
    out.push(String::new());
    out
}

pub fn fill_answers(
    text: &str,
    answers: &[AnswerInput],
    name: &str,
    role: AnswerRole,
    date: &str,
) -> Result<String, String> {
    if answers.is_empty() {
        return Err(NOTHING_TO_SAVE.to_string());
    }
    let mut cleaned: Vec<Vec<String>> = Vec::with_capacity(answers.len());
    for (i, a) in answers.iter().enumerate() {
        if answers[..i].iter().any(|p| p.q == a.q) {
            return Err(answered_twice(a.q));
        }
        let lines = clean_lines(&a.answer);
        if lines.is_empty() {
            return Err(EMPTY_ANSWER.to_string());
        }
        if a.answer.chars().count() > MAX_ANSWER_CHARS {
            return Err(too_long());
        }
        cleaned.push(lines);
    }

    let normal = text.replace("\r\n", "\n");
    let ends_with_newline = normal.ends_with('\n');
    let mut lines: Vec<String> = normal.lines().map(str::to_string).collect();
    let blocks = {
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        question_blocks(&refs)
    };

    // (block start, answer index) so the writes can go bottom block first.
    let mut targets = Vec::with_capacity(answers.len());
    for (i, a) in answers.iter().enumerate() {
        let mut found = blocks.iter().filter(|b| b.q == a.q && is_open(b.section));
        let Some(block) = found.next() else { return Err(not_open(a.q)) };
        if found.next().is_some() {
            return Err(same_number(a.q));
        }
        let Some(l) = block.lines else { return Err(no_answer_lines(a.q)) };
        targets.push((l, i));
    }
    targets.sort_by_key(|(l, _)| std::cmp::Reverse(l.answer));

    let signed = format!("Answered by: {name} ({})", role.label());
    let dated = format!("Answered on: {date}");
    for (l, i) in targets {
        if let Some(doc) = answers[i].document_updated.as_deref().map(one_line).filter(|d| !d.is_empty()) {
            lines[l.document_updated] = format!("Document updated: {doc}");
        }
        lines[l.answered_on] = dated.clone();
        lines[l.answered_by] = signed.clone();
        lines.splice(l.answer..l.answered_by, answer_block(&cleaned[i]));
    }

    let mut out = lines.join("\n");
    if ends_with_newline {
        out.push('\n');
    }
    Ok(out)
}
