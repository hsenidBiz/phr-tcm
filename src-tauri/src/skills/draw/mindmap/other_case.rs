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

/// Python `\w` for text: a letter, a number or `_`. Combining marks are not
/// word chars, which is why `char::is_alphanumeric` is not used.
fn is_word(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphanumeric() || c == '_';
    }
    static W: OnceLock<Regex> = OnceLock::new();
    let re = W.get_or_init(|| Regex::new(r"^[\p{L}\p{N}_]$").expect("static pattern"));
    let mut buf = [0u8; 4];
    re.is_match(c.encode_utf8(&mut buf))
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
        let blocked = |end: usize| chars.get(end).is_some_and(|c| is_word(*c) || *c == '-');
        let found = |end: usize| -> Option<String> {
            (!blocked(end)).then(|| chars.get(i..end).map(|s| s.iter().collect()))?
        };
        // the alternatives in the pattern's order: first one that fits wins
        if let Some(m) = by_len.iter().filter_map(|id| lit_at(&chars, i, id)).find_map(found) {
            return Some(m);
        }
        if chars.get(i) == Some(&'#') {
            if let Some(m) = digits_at(&chars, i + 1, 3).and_then(found) {
                return Some(m);
            }
        }
        for lit in [&ado, &tc] {
            if let Some(m) = lit_at(&chars, i, lit).and_then(|e| digits_at(&chars, e, 1)).and_then(found) {
                return Some(m);
            }
        }
    }
    None
}

/// mindkit's `SHOULD = re.compile(r"\bshould\b", re.IGNORECASE)`: does the
/// text hold the word "should" on its own, in any case? Python's ignore-case
/// also lets the long s (U+017F) stand for `s`.
pub fn has_should(text: &str) -> bool {
    const WORD: [char; 6] = ['s', 'h', 'o', 'u', 'l', 'd'];
    let chars: Vec<char> = text.chars().collect();
    let same = |t: char, w: char| fold(t) == w || (w == 's' && t == '\u{17f}');
    (0..chars.len()).any(|at| {
        let Some(end) = at.checked_add(WORD.len()) else { return false };
        let Some(slice) = chars.get(at..end) else { return false };
        slice.iter().zip(WORD).all(|(t, w)| same(*t, w))
            && !at.checked_sub(1).and_then(|p| chars.get(p)).is_some_and(|c| is_word(*c))
            && !chars.get(end).is_some_and(|c| is_word(*c))
    })
}
