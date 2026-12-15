//! Does the installed copy of a skill still match what Test Case Manager
//! replaces? Read-only: the skill's `SKILL.md`, `references/` and
//! `templates/` are scanned for script calls and checked against the
//! built-in map (`tcm_map`), and the example data the skill ships is run
//! through the validators TCM draws with. Nothing in a skill is run.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use super::local::{read_capped, ReadError};
use super::tcm_map::{has_commands, host_of, tool_for, SkillMap};
use super::workspace::is_link;
use super::SKILL_FILE;

/// Largest file the check reads.
const MAX_FILE_BYTES: u64 = 512 * 1024;
const MAX_MD_FILES: usize = 200;
const MAX_DEPTH: usize = 6;
/// Entries looked at in the walk, files or not.
const MAX_ENTRIES: usize = 2000;
/// Longest script or command word kept from a call (a sentence names it, so it stays short).
const MAX_WORD: usize = 40;

const TOO_MANY: &str = "The skill has more files than Test Case Manager can check.";
const BAD_FILE: &str = "A file in the skill could not be read as text, so Test Case Manager cannot check it.";
const NO_FOLDER: &str = "The skill's folder could not be read.";
/// Shown for a skill copy from before the Area was dropped (12 December 2026).
pub const OLD_SKILL: &str = "This copy of the skill is from before 12 December 2026: it still names an Area. Update the skill to use it with Test Case Manager.";
const BAD_FORMAT: &str = "The skill's example diagram data no longer matches what Test Case Manager draws.";

#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum TcmState {
    Ready,
    NotReady { reason: String },
    NoTools,
}

fn not_ready(reason: &str) -> TcmState {
    TcmState::NotReady { reason: reason.to_string() }
}

/// `scripts/<file>.py`, an optional closing quote, then one space and a word.
static FULL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"scripts/([A-Za-z0-9_-]+)\.py\b["']?(?:[ \t]+([A-Za-z][A-Za-z0-9_-]*))?"#).unwrap());
/// The short form a skill defines for itself: `workspace.py <command> ...` in backticks.
static SHORT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"`([A-Za-z0-9_-]+)\.py[ \t]+([A-Za-z][A-Za-z0-9_-]*)[^`\n]*`").unwrap());

fn word(s: &str) -> String {
    s.chars().take(MAX_WORD).collect()
}

/// Every script call in `text`, in order: (`scripts/<file>.py`, command).
fn calls_in(text: &str) -> Vec<(String, Option<String>)> {
    let mut found: Vec<(usize, String, Option<String>)> = Vec::new();
    for c in FULL.captures_iter(text) {
        let at = c.get(0).map_or(0, |m| m.start());
        found.push((at, format!("scripts/{}.py", word(&c[1])), c.get(2).map(|m| word(m.as_str()))));
    }
    for c in SHORT.captures_iter(text) {
        let at = c.get(0).map_or(0, |m| m.start());
        found.push((at, format!("scripts/{}.py", word(&c[1])), Some(word(&c[2]))));
    }
    found.sort_by_key(|(at, _, _)| *at);
    found.into_iter().map(|(_, s, c)| (s, c)).collect()
}

/// The first call the map does not cover, written the way the skill names it.
fn uncovered(map: &SkillMap, text: &str) -> Option<String> {
    for (script, command) in calls_in(text) {
        if has_commands(map, &script) {
            // A call with no command word (`<command>`, a flag) cannot be told apart: left alone.
            let Some(c) = command else { continue };
            if tool_for(map, &script, Some(&c)).is_none() {
                return Some(format!("{script} {c}"));
            }
        } else if tool_for(map, &script, None).is_none() {
            return Some(script);
        }
    }
    None
}

/// `.md` files under `dir`, sorted, never through a link.
pub(crate) fn markdown_under(dir: &Path, depth: usize, seen: &mut usize, out: &mut Vec<PathBuf>) -> Result<(), &'static str> {
    // The folder itself may be a link out of the skill: left alone, like every link below it.
    match std::fs::symlink_metadata(dir) {
        Ok(m) if m.is_dir() && !is_link(&m) => {}
        _ => return Ok(()),
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return Ok(()) };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        *seen += 1;
        if *seen > MAX_ENTRIES {
            return Err(TOO_MANY);
        }
        let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
        if is_link(&meta) {
            continue;
        }
        if meta.is_dir() {
            if depth < MAX_DEPTH {
                markdown_under(&p, depth + 1, seen, out)?;
            }
        } else if meta.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("md")) {
            if out.len() >= MAX_MD_FILES {
                return Err(TOO_MANY);
            }
            out.push(p);
        }
    }
    Ok(())
}

/// The text of a file inside the skill's folder, read up to `max` bytes; None
/// when it is not there or any folder or file between `root` and it is a link.
pub(crate) fn read_inside_capped(root: &Path, path: &Path, max: u64) -> Result<Option<String>, ReadError> {
    let Ok(rel) = path.strip_prefix(root) else { return Ok(None) };
    let mut cur = root.to_path_buf();
    let parts: Vec<_> = rel.components().collect();
    for (i, part) in parts.iter().enumerate() {
        cur.push(part);
        match std::fs::symlink_metadata(&cur) {
            Ok(m) if is_link(&m) => return Ok(None),
            Ok(m) if i + 1 == parts.len() && !m.is_file() => return Ok(None),
            Ok(_) => {}
            Err(_) => return Ok(None),
        }
    }
    read_capped(path, max)
}

fn read_inside(root: &Path, path: &Path) -> Result<Option<String>, &'static str> {
    read_inside_capped(root, path, MAX_FILE_BYTES).map_err(|_| BAD_FILE)
}

/// Whether the example data a skill ships passes TCM's validator for it.
fn example_ok(skill_dir: &Path, name: &str) -> Result<(), String> {
    let text = match read_inside(skill_dir, &skill_dir.join("scripts").join("example.json")) {
        Ok(Some(t)) => t,
        Ok(None) => return Ok(()),
        Err(e) => return Err(e.to_string()),
    };
    let ok = |spec: &serde_json::Value| -> bool {
        if name.eq_ignore_ascii_case("phx-test-analysis") {
            super::draw::journeys::validate(spec).is_ok()
        } else if name.eq_ignore_ascii_case("phx-test-design") {
            super::draw::mindmap::check(spec, true).is_ok()
        } else {
            true
        }
    };
    match serde_json::from_str(&text) {
        Ok(spec) if ok(&spec) => Ok(()),
        _ => Err(BAD_FORMAT.to_string()),
    }
}

/// A copy from before 12 December 2026: its SKILL.md still passes `--area`, or
/// its example data still has an `area` or `area_slug`. A missing file is not older.
fn older_than_12_dec(skill_dir: &Path) -> bool {
    if let Ok(Some(t)) = read_inside(skill_dir, &skill_dir.join(SKILL_FILE)) {
        if t.contains("--area") {
            return true;
        }
    }
    if let Ok(Some(t)) = read_inside(skill_dir, &skill_dir.join("scripts").join("example.json")) {
        if let Ok(serde_json::Value::Object(o)) = serde_json::from_str::<serde_json::Value>(&t) {
            return o.contains_key("area") || o.contains_key("area_slug");
        }
    }
    false
}

/// `check` that also looks at the example data of the skills the host uses,
/// found by `used` (their installed folders).
pub fn check_with(skill_dir: &Path, name: &str, used: &dyn Fn(&str) -> Option<PathBuf>) -> TcmState {
    let Some(map) = host_of(name) else { return TcmState::NoTools };

    let skill_text = match read_inside(skill_dir, &skill_dir.join(SKILL_FILE)) {
        Ok(Some(t)) => t,
        Ok(None) => return not_ready(NO_FOLDER),
        Err(e) => return not_ready(e),
    };
    let mut files: Vec<PathBuf> = Vec::new();
    let mut seen = 0usize;
    for sub in ["references", "templates"] {
        if let Err(e) = markdown_under(&skill_dir.join(sub), 0, &mut seen, &mut files) {
            return not_ready(e);
        }
    }
    let mut texts = vec![skill_text];
    for f in &files {
        match read_inside(skill_dir, f) {
            Ok(Some(t)) => texts.push(t),
            Ok(None) => {}
            Err(e) => return not_ready(e),
        }
    }
    for text in &texts {
        if let Some(call) = uncovered(map, text) {
            return TcmState::NotReady {
                reason: format!("The skill calls {call}, which Test Case Manager does not replace yet."),
            };
        }
    }

    if older_than_12_dec(skill_dir) {
        return not_ready(OLD_SKILL);
    }
    if let Err(reason) = example_ok(skill_dir, name) {
        return TcmState::NotReady { reason };
    }
    if map.skill.eq_ignore_ascii_case(name) {
        for other in map.uses {
            if let Some(dir) = used(other) {
                if older_than_12_dec(&dir) {
                    return not_ready(OLD_SKILL);
                }
                if let Err(reason) = example_ok(&dir, other) {
                    return TcmState::NotReady { reason };
                }
            }
        }
    }
    TcmState::Ready
}

pub fn check(skill_dir: &Path, name: &str) -> TcmState {
    check_with(skill_dir, name, &|_| None)
}
