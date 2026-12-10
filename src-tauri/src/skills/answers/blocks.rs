//! Finding the question blocks on the page and reading their answers back.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Ba,
    SolutionEngineer,
    Closed,
    Other,
}

/// Absolute line indices of the four answer lines of one block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnswerLines {
    pub answer: usize,
    pub answered_by: usize,
    pub answered_on: usize,
    pub document_updated: usize,
}

/// One `### Q<n>. ` block. `start` is the heading line, `end` is exclusive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionBlock {
    pub q: u32,
    pub section: Section,
    pub start: usize,
    pub end: usize,
    pub lines: Option<AnswerLines>,
}

pub const LABELS: [&str; 4] = ["Answer:", "Answered by:", "Answered on:", "Document updated:"];

pub fn is_open(s: Section) -> bool {
    matches!(s, Section::Ba | Section::SolutionEngineer)
}

fn section_of(heading: &str) -> Section {
    match heading.trim().to_lowercase().as_str() {
        "for the ba" => Section::Ba,
        "for the solution engineer" => Section::SolutionEngineer,
        "closed" => Section::Closed,
        _ => Section::Other,
    }
}

fn question_number(line: &str) -> Option<u32> {
    let rest = line.strip_prefix("### Q")?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() || !rest[digits.len()..].starts_with(". ") {
        return None;
    }
    digits.parse().ok()
}

fn find_from(lines: &[&str], from: usize, to: usize, label: &str) -> Option<usize> {
    (from..to).find(|&i| lines[i].trim_start().starts_with(label))
}

fn answer_lines(lines: &[&str], start: usize, end: usize) -> Option<AnswerLines> {
    let answer = find_from(lines, start, end, LABELS[0])?;
    let answered_by = find_from(lines, answer + 1, end, LABELS[1])?;
    let answered_on = find_from(lines, answered_by + 1, end, LABELS[2])?;
    let document_updated = find_from(lines, answered_on + 1, end, LABELS[3])?;
    Some(AnswerLines { answer, answered_by, answered_on, document_updated })
}

pub fn question_blocks(lines: &[&str]) -> Vec<QuestionBlock> {
    let mut out: Vec<QuestionBlock> = Vec::new();
    let mut section = Section::Other;
    let mut open: Option<(u32, Section, usize)> = None;
    let mut close = |open: &mut Option<(u32, Section, usize)>, end: usize, out: &mut Vec<QuestionBlock>| {
        if let Some((q, section, start)) = open.take() {
            out.push(QuestionBlock { q, section, start, end, lines: answer_lines(lines, start, end) });
        }
    };
    for (i, line) in lines.iter().enumerate() {
        if line.starts_with("##") {
            close(&mut open, i, &mut out);
            if let Some(h) = line.strip_prefix("## ") {
                section = section_of(h);
            }
            if let Some(q) = question_number(line) {
                open = Some((q, section, i));
            }
        }
    }
    close(&mut open, lines.len(), &mut out);
    out
}

fn starts_with_label(line: &str) -> bool {
    let low = line.to_lowercase();
    LABELS.iter().any(|l| low.starts_with(&l.to_lowercase()))
}

/// True when a later answer line must be escaped so it cannot read as page structure.
pub fn needs_escape(line: &str) -> bool {
    line.starts_with(['#', '|', '>', '\\']) || starts_with_label(line)
}

fn unescape(line: &str) -> &str {
    match line.strip_prefix('\\') {
        Some(rest) if needs_escape(rest) => rest,
        _ => line,
    }
}

pub fn answer_text(lines: &[&str], block: &QuestionBlock) -> String {
    let Some(l) = block.lines else { return String::new() };
    let first = lines[l.answer].trim_start().strip_prefix(LABELS[0]).unwrap_or("").trim();
    let mut out: Vec<&str> = Vec::new();
    if !first.is_empty() {
        out.push(first);
    }
    for line in &lines[l.answer + 1..l.answered_by] {
        let t = line.trim();
        if !t.is_empty() {
            out.push(unescape(t));
        }
    }
    out.join("\n")
}
