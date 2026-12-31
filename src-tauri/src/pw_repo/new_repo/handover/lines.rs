//! Which tests of the new repo's specs carry which case, and the `TCM script:`
//! line above each. A small scanner, not a parser: it knows comments, strings,
//! template text and regular expressions well enough that a tag in a comment or
//! in another string is no test, and reads each file once.
//!
//! The specs are data. Nothing of them is run, and nothing is logged but
//! counts.

use super::LINE_LABEL;
use crate::skills::workspace::{is_link, join_no_links};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::SystemTime;

/// The most tagged `test.describe` blocks counted one inside another.
const MAX_DESCRIBES: usize = 64;
/// The specs, under the repo's root.
const SPECS: [&str; 2] = ["tests", "specs"];
/// The largest spec file read.
pub const MAX_BYTES: u64 = 4 * 1024 * 1024;
const MAX_DEPTH: usize = 32;

/// One test that carries a case tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecTest {
    /// Its own tags and those of the `test.describe` blocks around it.
    pub ids: BTreeSet<i32>,
    /// The fingerprints of the `TCM script:` lines in the comments above the
    /// test, lowercase: a test of several cases has one for each.
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind<'a> {
    Comment { text: &'a str },
    Str(&'a str),
    Word(&'a str),
    Punct(u8),
}

#[derive(Debug, Clone, Copy)]
struct Token<'a> {
    kind: Kind<'a>,
    line: u32,
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b >= 0x80
}

/// The words after which a `/` starts a regular expression.
const BEFORE_REGEX: [&str; 8] = ["return", "typeof", "case", "of", "in", "await", "yield", "delete"];

/// Where the regular expression starting at `at` ends (past its `/`), or
/// where its line ends when it has no end there.
fn regex_end(b: &[u8], at: usize) -> Result<usize, usize> {
    let (mut i, mut class) = (at + 1, false);
    while i < b.len() && b[i] != b'\n' {
        match b[i] {
            b'\\' if i + 1 < b.len() && b[i + 1] != b'\n' => i += 1,
            b'[' => class = true,
            b']' => class = false,
            b'/' if !class => return Ok(i + 1),
            _ => {}
        }
        i += 1;
    }
    Err(i)
}

/// `source` as tokens. A template's text is `Str` pieces, and each `${…}` in
/// it is a braced group, so its strings sit inside brackets.
fn tokens(source: &str) -> Vec<Token<'_>> {
    let b = source.as_bytes();
    let mut out: Vec<Token> = Vec::new();
    let (mut i, mut line) = (0usize, 1u32);
    // One entry per open `{`: whether it is a template's `${`.
    let mut braces: Vec<bool> = Vec::new();
    let mut in_template = false;
    // No regular expression can end before this byte: a search failed there.
    let mut no_regex_until = 0usize;
    while i < b.len() {
        if in_template {
            let (start, at_line) = (i, line);
            while i < b.len() && b[i] != b'`' && !(b[i] == b'$' && b.get(i + 1) == Some(&b'{')) {
                if b[i] == b'\\' && i + 1 < b.len() {
                    i += 1;
                }
                if b[i] == b'\n' {
                    line += 1;
                }
                i += 1;
            }
            out.push(Token { kind: Kind::Str(source.get(start..i).unwrap_or_default()), line: at_line });
            if i < b.len() {
                if b[i] == b'`' {
                    i += 1;
                } else {
                    out.push(Token { kind: Kind::Punct(b'{'), line });
                    braces.push(true);
                    i += 2;
                }
                in_template = false;
            }
            continue;
        }
        let c = b[i];
        let next = b.get(i + 1).copied();
        match c {
            b'\n' => {
                line += 1;
                i += 1;
            }
            c if c.is_ascii_whitespace() => i += 1,
            b'/' if next == Some(b'/') => {
                let start = i + 2;
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
                let text = source.get(start..i).unwrap_or_default();
                out.push(Token { kind: Kind::Comment { text }, line });
            }
            b'/' if next == Some(b'*') => {
                let (start, at_line) = (i + 2, line);
                i = start;
                while i < b.len() && !(b[i] == b'*' && b.get(i + 1) == Some(&b'/')) {
                    if b[i] == b'\n' {
                        line += 1;
                    }
                    i += 1;
                }
                let text = source.get(start..i).unwrap_or_default();
                out.push(Token { kind: Kind::Comment { text }, line: at_line });
                i = (i + 2).min(b.len());
            }
            b'\'' | b'"' => {
                let start = i + 1;
                i = start;
                while i < b.len() && b[i] != c && b[i] != b'\n' {
                    if b[i] == b'\\' && i + 1 < b.len() {
                        i += 1;
                        if b[i] == b'\n' {
                            line += 1;
                        }
                    }
                    i += 1;
                }
                out.push(Token { kind: Kind::Str(source.get(start..i).unwrap_or_default()), line });
                if b.get(i) == Some(&c) {
                    i += 1;
                }
            }
            b'`' => {
                in_template = true;
                i += 1;
            }
            b'/' => {
                let divides = match out.iter().rev().find(|t| !matches!(t.kind, Kind::Comment { .. })).map(|t| t.kind) {
                    Some(Kind::Word(w)) => !BEFORE_REGEX.contains(&w),
                    Some(Kind::Str(_)) => true,
                    Some(Kind::Punct(p)) => matches!(p, b')' | b']'),
                    _ => false,
                };
                let regex = if divides || i < no_regex_until { None } else { Some(regex_end(b, i)) };
                match regex {
                    Some(Ok(end)) => {
                        out.push(Token { kind: Kind::Str(""), line });
                        i = end;
                    }
                    other => {
                        if let Some(Err(at)) = other {
                            no_regex_until = at;
                        }
                        out.push(Token { kind: Kind::Punct(b'/'), line });
                        i += 1;
                    }
                }
            }
            b'{' => {
                braces.push(false);
                out.push(Token { kind: Kind::Punct(c), line });
                i += 1;
            }
            b'}' => {
                in_template = braces.pop() == Some(true);
                out.push(Token { kind: Kind::Punct(c), line });
                i += 1;
            }
            c if is_word(c) => {
                let start = i;
                while i < b.len() && is_word(b[i]) {
                    i += 1;
                }
                out.push(Token { kind: Kind::Word(source.get(start..i).unwrap_or_default()), line });
            }
            c => {
                out.push(Token { kind: Kind::Punct(c), line });
                i += 1;
            }
        }
    }
    out
}

/// For each opening bracket, where it closes (the end when it never does).
fn closers(tokens: &[Token]) -> Vec<usize> {
    let mut close = vec![tokens.len(); tokens.len()];
    let mut open = Vec::new();
    for (i, t) in tokens.iter().enumerate() {
        match t.kind {
            Kind::Punct(b'(' | b'[' | b'{') => open.push(i),
            Kind::Punct(b')' | b']' | b'}') => {
                if let Some(o) = open.pop() {
                    close[o] = i;
                }
            }
            _ => {}
        }
    }
    close
}

struct Source<'a> {
    tokens: Vec<Token<'a>>,
    close: Vec<usize>,
}

impl<'a> Source<'a> {
    fn kind(&self, i: usize) -> Option<Kind<'a>> {
        self.tokens.get(i).map(|t| t.kind)
    }

    /// The first token at or after `i` that is not a comment.
    fn code(&self, mut i: usize) -> usize {
        while matches!(self.kind(i), Some(Kind::Comment { .. })) {
            i += 1;
        }
        i
    }

    /// The token after `i`, stepping over a whole bracketed group.
    fn after(&self, i: usize) -> usize {
        match self.kind(i) {
            Some(Kind::Punct(b'(' | b'[' | b'{')) => self.close[i].saturating_add(1),
            _ => i + 1,
        }
    }

    /// The end of the argument starting at `i`: its comma, or `end`.
    fn argument_end(&self, mut i: usize, end: usize) -> usize {
        while i < end && self.kind(i) != Some(Kind::Punct(b',')) {
            i = self.after(i);
        }
        i.min(end)
    }

    /// The strings of `from..to` that are inside no bracket.
    fn strings(&self, mut from: usize, to: usize, ids: &mut BTreeSet<i32>) {
        while from < to {
            if let Some(Kind::Str(s)) = self.kind(from) {
                tags_in(s, ids);
            }
            from = self.after(from);
        }
    }

    /// Where the loop line starting at `i` ends: `for (…) {`, or
    /// `list.forEach((x) => {`.
    fn loop_header(&self, i: usize) -> Option<usize> {
        let brace_or = |end: usize| {
            let brace = self.code(end + 1);
            (self.kind(brace) == Some(Kind::Punct(b'{'))).then_some(brace)
        };
        if self.kind(i) == Some(Kind::Word("for")) {
            let mut open = self.code(i + 1);
            if self.kind(open) == Some(Kind::Word("await")) {
                open = self.code(open + 1);
            }
            let header = self.kind(open) == Some(Kind::Punct(b'(')) && self.close[open] < self.tokens.len();
            return header.then(|| brace_or(self.close[open]).unwrap_or(self.close[open]));
        }
        // A name or a written list, then `.names` and calls, the last `.forEach(`.
        if !matches!(self.kind(i), Some(Kind::Word(_) | Kind::Punct(b'['))) {
            return None;
        }
        let (mut at, mut word) = (self.code(self.after(i)), "");
        loop {
            match self.kind(at) {
                Some(Kind::Punct(b'.')) => {
                    let name = self.code(at + 1);
                    let Some(Kind::Word(w)) = self.kind(name) else { return None };
                    word = w;
                    at = self.code(name + 1);
                }
                Some(Kind::Punct(b'(')) if word != "forEach" => at = self.code(self.after(at)),
                _ => break,
            }
        }
        if word != "forEach" || self.kind(at) != Some(Kind::Punct(b'(')) {
            return None;
        }
        let end = self.close[at].min(self.tokens.len());
        let mut j = at + 1;
        while j < end {
            if self.kind(j) == Some(Kind::Punct(b'=')) && self.kind(j + 1) == Some(Kind::Punct(b'>')) {
                return brace_or(j + 1);
            }
            j = self.after(j);
        }
        None
    }

    /// The case tags of the call whose `(` is at `open`: those in its title,
    /// and those of its options' `tag`.
    fn call_tags(&self, open: usize) -> BTreeSet<i32> {
        let mut ids = BTreeSet::new();
        let end = self.close[open].min(self.tokens.len());
        let title = self.code(open + 1);
        let title_end = self.argument_end(title, end);
        // A title that starts as text; a condition is not one.
        if matches!(self.kind(title), Some(Kind::Str(_))) {
            self.strings(title, title_end, &mut ids);
        }
        let options = self.code(title_end + 1);
        if options >= end || self.kind(options) != Some(Kind::Punct(b'{')) {
            return ids;
        }
        let inside = self.close[options].min(end);
        let mut i = self.code(options + 1);
        while i < inside {
            let value_end = self.argument_end(i, inside);
            let colon = self.code(i + 1);
            if matches!(self.kind(i), Some(Kind::Word("tag") | Kind::Str("tag"))) && self.kind(colon) == Some(Kind::Punct(b':')) {
                let value = self.code(colon + 1);
                if self.kind(value) == Some(Kind::Punct(b'[')) {
                    self.strings(value + 1, self.close[value].min(value_end), &mut ids);
                } else {
                    self.strings(value, value_end, &mut ids);
                }
            }
            i = self.code(value_end + 1);
        }
        ids
    }
}

/// Every `@tc-<number>` in `s`.
fn tags_in(s: &str, ids: &mut BTreeSet<i32>) {
    for part in s.split("@tc-").skip(1) {
        let digits = part.len() - part.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let ends = !part[digits..].starts_with(|c: char| c.is_alphanumeric() || c == '_');
        if let Some(id) = part[..digits].parse::<i32>().ok().filter(|id| ends && *id > 0) {
            ids.insert(id);
        }
    }
}

/// The fingerprints a comment names: exactly sixteen hex digits after each label.
fn lines_of(comment: &str) -> impl Iterator<Item = String> + '_ {
    comment.split(LINE_LABEL).skip(1).filter_map(|after| {
        let hex: String = after.trim_start().chars().take_while(char::is_ascii_alphanumeric).take(17).collect();
        (hex.len() == 16 && hex.chars().all(|c| c.is_ascii_hexdigit())).then(|| hex.to_ascii_lowercase())
    })
}

const MODIFIERS: [&str; 5] = ["skip", "fixme", "only", "fail", "slow"];

/// Every fingerprint any comment of `source` names, wherever it stands.
pub fn fingerprints_in(source: &str) -> BTreeSet<String> {
    tokens(source)
        .into_iter()
        .filter_map(|t| match t.kind {
            Kind::Comment { text, .. } => Some(lines_of(text)),
            _ => None,
        })
        .flatten()
        .collect()
}

/// The tagged tests of one spec, in the file's order.
pub fn scan(source: &str) -> Vec<SpecTest> {
    let tokens = tokens(source);
    let close = closers(&tokens);
    let src = Source { tokens, close };
    let mut found = Vec::new();
    // What the comments since the last code name.
    let mut above: Vec<String> = Vec::new();
    let mut last_code_line = 0u32;
    // The tagged `test.describe` calls still open: where each ends, and its tags.
    // Each holds its own tags and those of the blocks around it.
    let mut around: Vec<(usize, Rc<BTreeSet<i32>>)> = Vec::new();
    let mut before: Option<Kind> = None;
    let mut i = 0;
    while i < src.tokens.len() {
        let Token { kind, line } = src.tokens[i];
        if let Kind::Comment { text, .. } = kind {
            // A comment after code on its line is that code's, not the next test's.
            if line > last_code_line {
                above.extend(lines_of(text));
            }
            i += 1;
            continue;
        }
        while around.last().is_some_and(|(end, _)| *end <= i) {
            around.pop();
        }
        // A loop's first line between a comment and its test leaves the comment above.
        if line > last_code_line {
            if let Some(end) = src.loop_header(i) {
                last_code_line = src.tokens[end].line;
                before = src.kind(end);
                i = end + 1;
                continue;
            }
        }
        let lines = std::mem::take(&mut above);
        last_code_line = line;
        if kind == Kind::Word("test") && before != Some(Kind::Punct(b'.')) {
            let mut chain = Vec::new();
            let mut open = src.code(i + 1);
            while src.kind(open) == Some(Kind::Punct(b'.')) {
                let name = src.code(open + 1);
                let Some(Kind::Word(w)) = src.kind(name) else { break };
                chain.push(w);
                open = src.code(name + 1);
            }
            if src.kind(open) == Some(Kind::Punct(b'(')) {
                if chain.first() == Some(&"describe") {
                    let ids = src.call_tags(open);
                    // Past this depth a block's tags are not taken: each new
                    // one copies every tag around it.
                    if !ids.is_empty() && around.len() < MAX_DESCRIBES {
                        let ids = match around.last() {
                            Some((_, outer)) if ids.is_subset(outer) => outer.clone(),
                            Some((_, outer)) => Rc::new(ids.union(outer).copied().collect()),
                            None => Rc::new(ids),
                        };
                        around.push((src.close[open], ids));
                    }
                } else if chain.iter().all(|w| MODIFIERS.contains(w)) {
                    let mut ids = src.call_tags(open);
                    if is_declaration(&src, open) {
                        if let Some((_, outer)) = around.last() {
                            ids.extend(outer.iter());
                        }
                    }
                    if !ids.is_empty() {
                        found.push(SpecTest { ids, lines });
                    }
                }
            }
        }
        before = Some(kind);
        i += 1;
    }
    found
}

/// Whether the call at `open` declares a test: a title and a function among
/// its arguments, as `test.skip(condition, 'why')` does not have.
fn is_declaration(src: &Source, open: usize) -> bool {
    let end = src.close[open].min(src.tokens.len());
    let mut i = src.code(open + 1);
    if !matches!(src.kind(i), Some(Kind::Str(_) | Kind::Word(_))) {
        return false;
    }
    while i < end {
        let arrow = src.kind(i) == Some(Kind::Punct(b'=')) && src.kind(i + 1) == Some(Kind::Punct(b'>'));
        if arrow || src.kind(i) == Some(Kind::Word("function")) {
            return true;
        }
        i = src.after(i);
    }
    false
}

/// Whether a file of this name is a spec: the only files of the repo's tests
/// that are ever opened.
pub(super) fn is_spec_name(name: &str) -> bool {
    let name = name.to_lowercase();
    name.ends_with(".spec.ts") && !name.ends_with(".probe.spec.ts")
}

/// Every spec under `tests/specs`, links not followed.
fn spec_files(clone: &Path) -> Vec<PathBuf> {
    let Ok(top) = join_no_links(clone, &SPECS) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut folders = vec![(top, 0usize)];
    while let Some((folder, depth)) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
            if is_link(&meta) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if meta.is_dir() {
                if depth < MAX_DEPTH && name != "node_modules" {
                    folders.push((path, depth + 1));
                }
            } else if is_spec_name(&name) {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

#[derive(Clone)]
struct Kept {
    size: u64,
    changed: SystemTime,
    tests: Arc<Vec<SpecTest>>,
}

/// The tagged tests of the repo at `clone`, with each file as `tests/specs/…`.
/// A file unchanged since it was last read this session is not read again.
/// One too large or unreadable is left out and counted.
pub fn read(clone: &Path) -> Vec<(String, Arc<Vec<SpecTest>>)> {
    let key = crate::cache::keys::pw_spec_tests(&crate::pw_repo::sync::clone_key(&clone.to_string_lossy()));
    let before: BTreeMap<PathBuf, Kept> =
        crate::cache::session_fresh(&key, crate::cache::keys::PW_SPEC_TESTS_TTL).unwrap_or_default();
    let mut after = BTreeMap::new();
    let mut out = Vec::new();
    let mut skipped = 0usize;
    for path in spec_files(clone) {
        let stamp = std::fs::symlink_metadata(&path).and_then(|m| Ok((m.len(), m.modified()?)));
        let Ok((size, changed)) = stamp else {
            skipped += 1;
            continue;
        };
        if size > MAX_BYTES {
            skipped += 1;
            continue;
        }
        let kept = match before.get(&path).filter(|k| k.size == size && k.changed == changed) {
            Some(k) => k.clone(),
            None => {
                let mut bytes = Vec::new();
                let read = std::fs::File::open(&path).and_then(|f| f.take(MAX_BYTES).read_to_end(&mut bytes));
                if read.is_err() {
                    skipped += 1;
                    continue;
                }
                let text = String::from_utf8_lossy(&bytes);
                let tests = scan(text.strip_prefix('\u{feff}').unwrap_or(&text));
                Kept { size, changed, tests: Arc::new(tests) }
            }
        };
        if !kept.tests.is_empty() {
            let relative = path.strip_prefix(clone).unwrap_or(&path).to_string_lossy().replace('\\', "/");
            out.push((relative, kept.tests.clone()));
        }
        after.insert(path, kept);
    }
    if skipped > 0 {
        crate::applog::warn(format!("pw-repo: {skipped} spec files were not read: too large or unreadable"));
    }
    crate::cache::session_put(&key, after);
    out
}
