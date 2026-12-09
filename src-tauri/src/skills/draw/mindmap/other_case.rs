//! mindkit.py's `OTHER_CASE`: finds a precondition that names another test
//! case. The Python pattern is
//!
//! `(?<![\w-])(?:<ids, longest first>|#\d{3,}|ADO \d+|test case \d+)(?![\w-])`
//!
//! with `re.IGNORECASE`. The `regex` crate has no lookbehind, so the same
//! search is written out: at each position whose previous char is not a word
//! char or `-`, try the alternatives in order; the first whose following char
//! is not a word char or `-` wins. A digit run is taken greedily. Giving back
//! digits cannot help, because the char then following would be a digit, which
//! is a word char.

use std::sync::OnceLock;

use regex::Regex;

/// Python `\w` for text: alphanumeric or `_`.
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Python `\d` for text: a decimal digit of any script (category Nd).
fn is_digit(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_digit();
    }
    static ND: OnceLock<Regex> = OnceLock::new();
    let re = ND.get_or_init(|| Regex::new(r"^\p{Nd}$").expect("static pattern"));
    let mut buf = [0u8; 4];
    re.is_match(c.encode_utf8(&mut buf))
}

/// One char folded for a case-insensitive compare.
fn fold(c: char) -> char {
    let mut it = c.to_lowercase();
    match (it.next(), it.next()) {
        (Some(f), None) => f,
        _ => c,
    }
}

/// Does `lit` (already folded) match the text at `at`, ignoring case? Returns
/// the end position.
fn lit_at(text: &[char], at: usize, lit: &[char]) -> Option<usize> {
    let end = at.checked_add(lit.len())?;
    let slice = text.get(at..end)?;
    slice.iter().zip(lit).all(|(t, l)| fold(*t) == *l).then_some(end)
}

/// End of the digit run that starts at `at`, if it holds at least `min`.
fn digits_at(text: &[char], at: usize, min: usize) -> Option<usize> {
    let mut end = at;
    while text.get(end).is_some_and(|c| is_digit(*c)) {
        end += 1;
    }
    (end - at >= min).then_some(end)
}

/// The text of the first place in `text` that names a test case: one of
/// `ids`, `#123`, `ADO 123` or `test case 123`, as a whole word.
pub fn names_a_case(text: &str, ids: &[String]) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut by_len: Vec<Vec<char>> = ids
        .iter()
        .filter(|i| !i.is_empty())
        .map(|i| i.chars().map(fold).collect())
        .collect();
    by_len.sort_by_key(|i| std::cmp::Reverse(i.len()));
    let ado: Vec<char> = "ado ".chars().collect();
    let tc: Vec<char> = "test case ".chars().collect();
    for i in 0..=chars.len() {
        if i > 0 && chars.get(i - 1).is_some_and(|c| is_word(*c) || *c == '-') {
            continue;
        }
        let mut ends = Vec::new();
        for id in &by_len {
            ends.push(lit_at(&chars, i, id));
        }
        ends.push(match chars.get(i) {
            Some('#') => digits_at(&chars, i + 1, 3),
            _ => None,
        });
        ends.push(lit_at(&chars, i, &ado).and_then(|e| digits_at(&chars, e, 1)));
        ends.push(lit_at(&chars, i, &tc).and_then(|e| digits_at(&chars, e, 1)));
        for end in ends.into_iter().flatten() {
            if !chars.get(end).is_some_and(|c| is_word(*c) || *c == '-') {
                return Some(chars.get(i..end)?.iter().collect());
            }
        }
    }
    None
}
