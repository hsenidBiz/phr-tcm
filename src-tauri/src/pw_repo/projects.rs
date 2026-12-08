//! Which Playwright projects the Runner lists. The tree keeps a spec only
//! under the project that owns its folder (`layout::owning_project`), so the
//! config's other projects (unit tests, generated setup) never reach it, and
//! each one listed costs a compile of everything it matches.
//!
//! The names come from the repo's `playwright.config.ts`, read as text: the
//! `projects: [ ... ]` array, with comments removed first. Nothing is
//! hardcoded, and a name the config does not give literally is never guessed.

use std::collections::BTreeSet;
use std::path::Path;

use super::layout;
use super::runner::{fingerprint, fingerprint_hash};

/// `src` with its `//` and `/* */` comments replaced by blanks (a line
/// comment keeps its newline). A comment marker inside a string literal
/// (`'http://x'`) is not a comment.
pub fn strip_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match (c, chars.peek()) {
            ('/', Some('/')) => {
                while chars.next_if(|n| *n != '\n').is_some() {}
                out.push(' ');
            }
            ('/', Some('*')) => {
                chars.next();
                let mut last = ' ';
                for n in chars.by_ref() {
                    if last == '*' && n == '/' {
                        break;
                    }
                    last = n;
                }
                out.push(' ');
            }
            ('\'' | '"' | '`', _) => {
                quote = Some(c);
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

/// The text between the brackets of the `projects: [ ... ]` array, with
/// bracket depth counted (strings skipped), or `None` without one.
fn projects_array(code: &str) -> Option<&str> {
    let start = regex::Regex::new(r"\bprojects\s*:\s*\[").ok()?.find(code)?.end();
    let mut depth = 1usize;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (at, c) in code[start..].char_indices() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '\'' | '"' | '`' => quote = Some(c),
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&code[start..start + at]);
                }
            }
            _ => {}
        }
    }
    None
}

/// The project names a config gives literally in its `projects` array:
/// `name: 'X'`, `name: "X"` or a backtick string with no `${`.
fn named_projects(config: &str) -> BTreeSet<String> {
    let code = strip_comments(config);
    let Some(array) = projects_array(&code) else { return BTreeSet::new() };
    let Ok(name) = regex::Regex::new(r#"\bname\s*:\s*(?:'([^']*)'|"([^"]*)"|`([^`$]*)`)"#) else { return BTreeSet::new() };
    name.captures_iter(array)
        .filter_map(|c| c.get(1).or_else(|| c.get(2)).or_else(|| c.get(3)))
        .map(|m| m.as_str().to_string())
        .collect()
}

/// The Playwright projects worth listing: the owners of the first-level
/// folders of `suites/` that the tree reads, kept only when the config's
/// `projects` array names such a project (`--project=` of a name Playwright
/// does not know is refused). Sorted. Empty when the config cannot be read
/// or names none of them, which lists every project. An owner the config
/// does not name, while others are named, is left out and logged by name.
pub fn list_projects(clone: &Path) -> Vec<String> {
    let Ok(config) = std::fs::read_to_string(clone.join("playwright.config.ts")) else { return vec![] };
    let named = named_projects(&config);
    let owners: BTreeSet<String> = std::fs::read_dir(clone.join("suites"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|name| !layout::skipped(name))
        .map(|name| layout::owning_project(&[name]))
        .collect();
    let (found, left_out): (Vec<String>, Vec<String>) = owners.into_iter().partition(|p| named.contains(p));
    if !found.is_empty() && !left_out.is_empty() {
        crate::applog::warn(format!(
            "pw-repo: no project in the config is named {}, so they are not listed",
            left_out.join(", ")
        ));
    }
    found
}

/// What a kept listing is checked against: the hash of the clone's
/// `fingerprint`, and of the projects listed when there are any, so a listing
/// made for other projects is not used. With no projects it is the
/// fingerprint's hash alone.
pub fn listing_print(clone: &Path, projects: &[String]) -> String {
    let print = fingerprint(clone);
    if projects.is_empty() {
        fingerprint_hash(&print)
    } else {
        fingerprint_hash(&format!("{print}\nprojects: {}", projects.join(",")))
    }
}
