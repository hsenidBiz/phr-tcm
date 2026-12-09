//! Install, update and remove skills from phr-foundry. A skill is downloaded
//! into a temp folder beside the library, checked, renamed to
//! `root/<kit>/<name>/<commit>`, recorded, and only then are older commits
//! removed - so a failure at any point leaves the old copy as it was. An
//! existing copy of the same commit is moved aside, not deleted, until the
//! record is saved.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use super::manifest::{self, MANIFEST_FILE};
use super::source::{
    is_commit, sentence, AvailableSkill, FoundrySource, Listing, SourceError, MAX_FILE_BYTES, MAX_SKILL_BYTES,
    MAX_SKILL_FILES,
};
use super::{index, InstalledSkill, SkillSource, SKILL_FILE};
use crate::fs_safe::{join_inside, plain_folder_name};

pub const INSTALL_FAILED: &str =
    "The skill could not be downloaded, so nothing changed. Check your connection, then try again. Settings → Logs has the details.";
pub const DAMAGED: &str = "The skill's files were not safe to keep, so it was not installed. Settings → Logs has the details.";
pub const BUSY: &str = "Another skill is being installed. Try again when it finishes.";
pub const NOT_FOUND: &str = "That skill is no longer on phr-foundry. Refresh the list.";
pub const SAVE_FAILED: &str =
    "The skill could not be saved on this computer, so nothing changed. Settings → Logs has the details.";
pub const REMOVE_FAILED: &str = "The skill's folder could not be removed. Close anything using it, then try again. Settings → Logs has the details.";

pub fn name_taken(name: &str) -> String {
    format!("A skill called {name} is already in the library from a local folder. Remove it first.")
}

static INSTALLING: AtomicBool = AtomicBool::new(false);
static INCOMING: AtomicU32 = AtomicU32::new(0);

/// Holds the one-at-a-time claim; released on drop.
struct Claim;

impl Claim {
    fn take() -> Option<Claim> {
        INSTALLING.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).ok().map(|_| Claim)
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        INSTALLING.store(false, Ordering::Release);
    }
}

/// A folder being filled; removed on drop unless kept.
struct Incoming {
    path: PathBuf,
    keep: bool,
}

impl Drop for Incoming {
    fn drop(&mut self) {
        if !self.keep {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

fn damaged(reason: String) -> String {
    crate::applog::warn(format!("skills: install refused: {reason}"));
    DAMAGED.to_string()
}

/// Every file's destination inside `incoming`, checked before any download.
fn plan(skill: &AvailableSkill, incoming: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    if skill.files.len() > MAX_SKILL_FILES {
        return Err(format!("{} files is more than {MAX_SKILL_FILES}", skill.files.len()));
    }
    let mut total: u64 = 0;
    for f in &skill.files {
        let size = f.size.unwrap_or(0);
        if size > MAX_FILE_BYTES {
            return Err(format!("{} is {size} bytes", f.path));
        }
        total = total.saturating_add(size);
    }
    if total > MAX_SKILL_BYTES {
        return Err(format!("the skill is {total} bytes"));
    }
    let prefix = format!("{}/", skill.path);
    let mut out = Vec::new();
    for f in &skill.files {
        let rel = f.path.strip_prefix(&prefix).ok_or_else(|| format!("{} is outside {}", f.path, skill.path))?;
        let dest = join_inside(incoming, rel).ok_or_else(|| format!("{} is not a safe path", f.path))?;
        out.push((f.path.clone(), dest));
    }
    Ok(out)
}

pub async fn install<S: FoundrySource>(
    root: &Path,
    source: &S,
    listing: &Listing,
    kit: &str,
    name: &str,
) -> Result<InstalledSkill, String> {
    let Some(_claim) = Claim::take() else {
        return Err(BUSY.to_string());
    };
    let skill = listing.skills.iter().find(|s| s.kit == kit && s.name == name).ok_or_else(|| NOT_FOUND.to_string())?;
    if index::name_taken_by_other_source(root, name, SkillSource::Foundry) {
        return Err(name_taken(name));
    }
    let commit = &listing.commit;
    if !is_commit(commit) || !plain_folder_name(kit) || !plain_folder_name(name) || kit.starts_with('.') {
        return Err(damaged(format!("commit {commit:?}, kit {kit:?} or name {name:?} is not usable")));
    }

    std::fs::create_dir_all(root).map_err(|e| {
        crate::applog::warn(format!("skills: could not create the skills folder: {e}"));
        SAVE_FAILED.to_string()
    })?;
    let n = INCOMING.fetch_add(1, Ordering::Relaxed);
    let mut incoming = Incoming { path: root.join(format!(".incoming-{}-{n}", std::process::id())), keep: false };
    let _ = std::fs::remove_dir_all(&incoming.path);
    // Every path is checked before the first download.
    let files = plan(skill, &incoming.path).map_err(damaged)?;
    std::fs::create_dir_all(&incoming.path).map_err(|e| {
        crate::applog::warn(format!("skills: could not create a temp folder: {e}"));
        SAVE_FAILED.to_string()
    })?;

    let doing = format!("installing {name}");
    let mut total: u64 = 0;
    for (remote, dest) in &files {
        let bytes = source.file(commit, remote, MAX_FILE_BYTES).await.map_err(|e| match e {
            SourceError::RateLimited => sentence(e, &doing),
            SourceError::Failed(_) => {
                sentence(e, &doing);
                INSTALL_FAILED.to_string()
            }
        })?;
        total += bytes.len() as u64;
        if total > MAX_SKILL_BYTES {
            return Err(damaged(format!("{name} downloaded past {MAX_SKILL_BYTES} bytes")));
        }
        let write = || -> std::io::Result<()> {
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(dest, &bytes)
        };
        write().map_err(|e| {
            crate::applog::warn(format!("skills: could not write {remote}: {e}"));
            SAVE_FAILED.to_string()
        })?;
    }

    if !incoming.path.join(SKILL_FILE).is_file() {
        return Err(damaged(format!("{name} has no {SKILL_FILE}")));
    }
    let manifest = match std::fs::read_to_string(incoming.path.join(MANIFEST_FILE)) {
        Ok(text) => Some(manifest::parse(&text, name)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(damaged(format!("{MANIFEST_FILE} could not be read: {e}"))),
    };

    let skill_dir = root.join(kit).join(name);
    let target = skill_dir.join(commit);
    std::fs::create_dir_all(&skill_dir).map_err(|e| {
        crate::applog::warn(format!("skills: could not create {}: {e}", skill_dir.display()));
        SAVE_FAILED.to_string()
    })?;
    // A copy of this same commit is the live one: move it aside, never delete it first.
    let mut outgoing = None;
    if target.exists() {
        let m = INCOMING.fetch_add(1, Ordering::Relaxed);
        let aside = Incoming { path: root.join(format!(".outgoing-{}-{m}", std::process::id())), keep: true };
        let _ = std::fs::remove_dir_all(&aside.path);
        std::fs::rename(&target, &aside.path).map_err(|e| {
            crate::applog::warn(format!("skills: could not move the old copy of {name} aside: {e}"));
            SAVE_FAILED.to_string()
        })?;
        outgoing = Some(aside);
    }
    // If the old copy cannot be put back it stays under .outgoing-* rather than be lost.
    let restore = |outgoing: &Option<Incoming>| {
        if let Some(old) = outgoing {
            if let Err(e) = std::fs::rename(&old.path, &target) {
                crate::applog::warn(format!("skills: could not put the old copy of {name} back: {e}"));
            }
        }
    };
    if let Err(e) = std::fs::rename(&incoming.path, &target) {
        crate::applog::warn(format!("skills: could not move {name} into place: {e}"));
        restore(&outgoing);
        return Err(SAVE_FAILED.to_string());
    }
    incoming.keep = true;

    let previous = index::read(root).into_iter().find(|s| s.name.eq_ignore_ascii_case(name));
    let record = InstalledSkill {
        kit: kit.to_string(),
        name: name.to_string(),
        source: SkillSource::Foundry,
        commit: Some(commit.clone()),
        dir: target.clone(),
        manifest,
        folder_sha: Some(skill.folder_sha.clone()),
    };
    if let Err(e) = index::upsert(root, record.clone()) {
        crate::applog::warn(format!("skills: could not record {name}: {e}"));
        let _ = std::fs::remove_dir_all(&target);
        restore(&outgoing);
        return Err(INSTALL_FAILED.to_string());
    }
    if let Some(old) = outgoing {
        let _ = std::fs::remove_dir_all(&old.path);
    }

    // The same name under another kit: the old kit's folder is now unrecorded.
    if let Some(prev) = previous {
        if prev.source == SkillSource::Foundry
            && !prev.kit.eq_ignore_ascii_case(kit)
            && plain_folder_name(&prev.kit)
            && plain_folder_name(&prev.name)
        {
            let old_dir = root.join(&prev.kit).join(&prev.name);
            if let Err(e) = std::fs::remove_dir_all(&old_dir) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    crate::applog::warn(format!("skills: could not remove {}: {e}", old_dir.display()));
                }
            }
        }
    }

    // The new copy is live; older commits are leftovers, harmless if they stay.
    if let Ok(rd) = std::fs::read_dir(&skill_dir) {
        for entry in rd.flatten() {
            if entry.path() != target {
                if let Err(e) = std::fs::remove_dir_all(entry.path()) {
                    crate::applog::warn(format!("skills: could not remove an old copy of {name}: {e}"));
                }
            }
        }
    }
    Ok(record)
}

/// Whether the listing has a different version of an installed Foundry skill.
pub fn update_available(installed: &InstalledSkill, listing: &Listing) -> bool {
    installed.source == SkillSource::Foundry
        && listing
            .skills
            .iter()
            .find(|s| s.kit == installed.kit && s.name == installed.name)
            .is_some_and(|s| installed.folder_sha.as_deref() != Some(s.folder_sha.as_str()))
}

/// Removes a skill from the library. A local folder is only forgotten, never deleted.
pub fn remove(root: &Path, name: &str) -> Result<(), String> {
    let Some(_claim) = Claim::take() else {
        return Err(BUSY.to_string());
    };
    let Some(skill) = super::installed_in(root, name) else {
        return Ok(());
    };
    if skill.source == SkillSource::Foundry {
        if !plain_folder_name(&skill.kit) || !plain_folder_name(&skill.name) {
            crate::applog::warn(format!("skills: refused to remove {name}: unsafe kit or name"));
            return Err(REMOVE_FAILED.to_string());
        }
        let dir = root.join(&skill.kit).join(&skill.name);
        if !dir.starts_with(root) {
            crate::applog::warn(format!("skills: refused to remove {name}: folder is outside the library"));
            return Err(REMOVE_FAILED.to_string());
        }
        match std::fs::remove_dir_all(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                crate::applog::warn(format!("skills: could not remove {}: {e}", dir.display()));
                return Err(REMOVE_FAILED.to_string());
            }
        }
    }
    index::forget(root, name)
}
