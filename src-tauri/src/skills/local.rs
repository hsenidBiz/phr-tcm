//! A folder on the person's machine as a skill source. TCM records the
//! folder in place; nothing is copied into the library and the folder is
//! never changed or deleted.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::manifest::{self, MANIFEST_FILE};
use super::skill_md::front_matter_value;
use super::{index, InstalledSkill, SkillSource, LOCAL_KIT, SKILL_FILE};
use crate::fs_safe::plain_folder_name;

pub const NO_SKILL_FOUND: &str = "That folder has no SKILL.md, and none of the folders directly inside it has one.";
pub const NOT_A_FOLDER: &str = "That is not a folder TCM can read.";

/// A skill file bigger than this is not read from a person's folder.
const MAX_FILE_BYTES: u64 = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)]
pub struct LocalAddAnswer {
    pub added: Vec<String>,
    pub skipped: Vec<SkippedSkill>,
}

#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)]
pub struct SkippedSkill {
    pub name: String,
    pub reason: String,
}

/// The verbatim form of a drive path loses its prefix; any other form is left as it is.
fn plain_path(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        let b = rest.as_bytes();
        if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/') {
            return PathBuf::from(rest);
        }
    }
    p
}

/// Why a file was not read.
#[derive(Debug, PartialEq, Eq)]
pub enum ReadError {
    TooLarge,
    NotText,
    /// Logged already; the file could not be opened or read.
    Io,
}

/// The file's text, or why it was not read. None when it does not exist.
pub fn read_small(path: &Path) -> Result<Option<String>, String> {
    read_capped(path, MAX_FILE_BYTES).map_err(|e| {
        match e {
            ReadError::TooLarge => "a file in it is too big to read",
            ReadError::NotText => "a file in it is not text",
            ReadError::Io => "a file in it could not be read",
        }
        .to_string()
    })
}

/// `read_small` with the cap given: a file over `max` bytes is refused.
pub fn read_capped(path: &Path, max: u64) -> Result<Option<String>, ReadError> {
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            crate::applog::warn(format!("skills: could not open {}: {e}", path.display()));
            return Err(ReadError::Io);
        }
    };
    let mut bytes = Vec::new();
    if let Err(e) = file.take(max + 1).read_to_end(&mut bytes) {
        crate::applog::warn(format!("skills: could not read {}: {e}", path.display()));
        return Err(ReadError::Io);
    }
    if bytes.len() as u64 > max {
        return Err(ReadError::TooLarge);
    }
    String::from_utf8(bytes).map(Some).map_err(|_| ReadError::NotText)
}

fn is_dir(p: &Path) -> bool {
    std::fs::metadata(p).map(|m| m.is_dir()).unwrap_or(false)
}

/// The folders to add: the folder itself when it holds SKILL.md, else each
/// direct child folder that does, sorted by name.
fn candidates(folder: &Path) -> Vec<PathBuf> {
    if folder.join(SKILL_FILE).is_file() {
        return vec![folder.to_path_buf()];
    }
    let mut found: Vec<PathBuf> = match std::fs::read_dir(folder) {
        Ok(rd) => rd.flatten().map(|e| e.path()).filter(|p| is_dir(p) && p.join(SKILL_FILE).is_file()).collect(),
        Err(e) => {
            crate::applog::warn(format!("skills: could not list {}: {e}", folder.display()));
            Vec::new()
        }
    };
    found.sort();
    found
}

fn skip(name: &str, reason: String) -> SkippedSkill {
    SkippedSkill { name: name.to_string(), reason }
}

/// The sentence for a file `read_small` refused: what is wrong and what to try.
fn unreadable(name: &str, why: &str) -> String {
    let logs = if why.contains("could not be read") { " Settings → Logs has the details." } else { "" };
    format!("{name}: {why}, so it was not added. Check the file, then add the folder again.{logs}")
}

pub fn add_local(root: &Path, folder: &Path) -> Result<LocalAddAnswer, String> {
    if !is_dir(folder) {
        return Err(NOT_A_FOLDER.to_string());
    }
    let canonical = std::fs::canonicalize(folder).map(plain_path).map_err(|e| {
        crate::applog::warn(format!("skills: could not resolve {}: {e}", folder.display()));
        NOT_A_FOLDER.to_string()
    })?;
    let dirs = candidates(&canonical);
    if dirs.is_empty() {
        return Err(NO_SKILL_FOUND.to_string());
    }

    let mut answer = LocalAddAnswer { added: Vec::new(), skipped: Vec::new() };
    for dir in dirs {
        let folder_name = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let text = match read_small(&dir.join(SKILL_FILE)) {
            Ok(Some(t)) => t,
            Ok(None) => continue,
            Err(why) => {
                answer.skipped.push(skip(&folder_name, unreadable(&folder_name, &why)));
                continue;
            }
        };
        let name = front_matter_value(&text, "name")
            .filter(|n| plain_folder_name(n))
            .unwrap_or_else(|| folder_name.clone());
        if !plain_folder_name(&name) {
            answer.skipped.push(skip(
                &name,
                format!("{name} is not a name TCM can use for a skill. Rename its folder and add it again."),
            ));
            continue;
        }
        if answer.added.iter().any(|a| a.eq_ignore_ascii_case(&name)) {
            answer.skipped.push(skip(
                &name,
                format!(
                    "Another folder here is also called {name}, so this one was not added. Rename one, then add the folder again."
                ),
            ));
            continue;
        }
        if index::name_taken_by_other_source(root, &name, SkillSource::LocalFolder) {
            answer.skipped.push(skip(
                &name,
                format!("A skill called {name} is already installed from phr-foundry. Remove it first."),
            ));
            continue;
        }
        let manifest = match read_small(&dir.join(MANIFEST_FILE)) {
            Ok(Some(t)) => match manifest::parse(&t, &name) {
                Ok(m) => Some(m),
                Err(why) => {
                    answer.skipped.push(skip(&name, why.replace("so it was not installed", "so it was not added")));
                    continue;
                }
            },
            Ok(None) => None,
            Err(why) => {
                answer.skipped.push(skip(&name, unreadable(&name, &why)));
                continue;
            }
        };
        index::upsert(
            root,
            InstalledSkill {
                kit: LOCAL_KIT.to_string(),
                name: name.clone(),
                source: SkillSource::LocalFolder,
                commit: None,
                dir,
                manifest,
                folder_sha: None,
            },
        )?;
        answer.added.push(name);
    }
    Ok(answer)
}
