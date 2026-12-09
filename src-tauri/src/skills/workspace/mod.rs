//! The skill workspace: one folder per feature under the work root, holding
//! the registry (`phx-test-case-generation.json`) and the stage folders.
//! A Rust port of the registry and stage-state rules of the published
//! `workspace.py`. Skill files are data; nothing here runs them.

pub mod links;
pub mod registry;
pub mod stages;

use std::path::{Path, PathBuf};

pub use registry::*;
pub use stages::*;

/// The registry's file name, in the feature's folder.
pub const REGISTRY: &str = "phx-test-case-generation.json";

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

/// `work_root()/feature`, after the name check.
pub fn feature_dir(feature: &str) -> Result<PathBuf, String> {
    feature_dir_in(&crate::skills::runtime::work_root()?, feature)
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
            crate::applog::warn(format!("skills: could not inspect {}: {e}", dir.display()));
            Err("That feature's folder could not be read.".to_string())
        }
    }
}

fn is_link(meta: &std::fs::Metadata) -> bool {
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
