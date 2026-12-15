//! The skill workspace: one folder per feature under the work root, holding
//! the registry (`phx-test-case-generation.json`) and the stage folders.
//! A Rust port of the registry and stage-state rules of the published
//! `workspace.py`. Skill files are data; nothing here runs them.

pub mod comment;
pub mod feature_pbi;
pub mod common;
pub mod feature_key;
pub mod history;
pub mod journeys_read;
pub mod mindmap_read;
pub mod linked;
pub mod links;
pub mod names;
pub mod publish;
pub mod publish_plan;
pub mod publish_progress;
pub mod registry;
pub mod screen_reads;
pub mod setup;
pub mod setup_read;
pub mod sorting;
pub mod sources;
pub mod stages;
pub mod upload;
pub mod upload_map;
pub mod upload_restamp;
pub mod view;

use std::path::{Path, PathBuf};

pub use feature_key::FeatureKey;
pub use registry::*;
pub use setup::*;
pub use stages::*;

/// The registry's file name, in the feature's folder.
pub const REGISTRY: &str = "phx-test-case-generation.json";

/// One registry change at a time (setup, publish, upload, sources): two at once would write the same files.
pub(crate) static SETUP_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const MAX_FEATURE_CHARS: usize = 60;

/// A feature folder name: `^[a-z0-9]+(-[a-z0-9]+)*$`, at most 60 characters,
/// and a name Windows takes literally (not `con`, `aux`, `com1`...).
pub fn valid_feature(feature: &str) -> bool {
    feature.len() <= MAX_FEATURE_CHARS
        && feature
            .split('-')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
        && crate::fs_safe::plain_folder_name(feature)
}

/// `work_root/feature`. An invalid name is refused before any join, and so is
/// a folder that is a symlink or junction, which could lead out of the root.
pub fn feature_dir_in(work_root: &Path, feature: &str) -> Result<PathBuf, String> {
    if !valid_feature(feature) {
        return Err("That is not a valid feature name: use lowercase letters, digits and single dashes.".to_string());
    }
    let dir = work_root.join(feature);
    match std::fs::symlink_metadata(&dir) {
        Ok(meta) => {
            if is_link(&meta) {
                return Err("That feature's folder is a link, which is not followed.".to_string());
            }
            Ok(dir)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(dir),
        Err(e) => {
            crate::applog::warn(format!("skills: could not inspect a feature folder ({:?})", e.kind()));
            Err("That feature's folder could not be read.".to_string())
        }
    }
}

/// The said text when a feature has no registry yet.
pub const NO_WORKSPACE: &str = "There is no workspace with that name: run setup first.";

/// Said when a workspace's registry names another organization than the signed-in one.
pub const OTHER_ORG: &str = "That workspace belongs to another organization.";

/// The one way a handler opens a workspace that must already exist: the
/// folder (name and link checks), then its registry, then, when `org` is
/// given, the check that the registry names that organization. The error is
/// the status and sentence a route answers with: 400 for a bad name or
/// another organization, 404 for no workspace, 500 for a damaged registry.
/// Nothing is created.
pub fn open_in(work_root: &Path, feature: &str, org: Option<&str>) -> Result<(PathBuf, Registry), (u16, String)> {
    let dir = feature_dir_in(work_root, feature).map_err(|e| (400, e))?;
    let reg = match load(&dir) {
        Ok(Some(r)) => r,
        Ok(None) => return Err((404, NO_WORKSPACE.to_string())),
        Err(e) => return Err((500, e)),
    };
    if let Some(org) = org {
        if !publish::registry_org_is(&reg.wiki.organization, org) {
            return Err((400, OTHER_ORG.to_string()));
        }
    }
    Ok((dir, reg))
}

/// `open_in` without the organization check, for the folder only.
pub fn existing_dir_in(work_root: &Path, feature: &str) -> Result<PathBuf, (u16, String)> {
    open_in(work_root, feature, None).map(|(dir, _)| dir)
}

pub(crate) fn is_link(meta: &std::fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

const LINK_REFUSED: &str = "A workspace folder or file is a link, which is not followed.";

/// `base` joined with `parts`, when none of those parts that already exist
/// is a symlink or junction, and every part but the last is a folder. The
/// parts are not checked for being plain names: do that first.
pub(crate) fn join_no_links(base: &Path, parts: &[&str]) -> Result<PathBuf, String> {
    let mut cur = base.to_path_buf();
    for (i, part) in parts.iter().enumerate() {
        cur.push(part);
        match std::fs::symlink_metadata(&cur) {
            Ok(meta) => {
                if is_link(&meta) {
                    return Err(LINK_REFUSED.to_string());
                }
                if i + 1 < parts.len() && !meta.is_dir() {
                    return Err("A workspace folder is a file.".to_string());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                crate::applog::warn(format!("skills: could not inspect a workspace path: {:?}", e.kind()));
                return Err("A workspace file could not be read.".to_string());
            }
        }
    }
    Ok(cur)
}
