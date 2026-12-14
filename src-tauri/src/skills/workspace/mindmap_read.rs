//! The test design mind map, read for the screen: the map drawn without its
//! key plus the key as items, or the reason the screen shows the published
//! picture instead. Reads only inside the feature's workspace, through the
//! same link checks and cap the drawing tool uses.

use std::path::Path;

use serde::Serialize;

use crate::skills::draw::mindmap::{check, draw_map_keyless, expand_blocks, key_items, map_tree, MapKeyItem, MapTree};
use crate::skills::draw::{CASES_JSON, DESIGN_DIR, MAX_LAYOUT_BYTES};
use crate::skills::local::{read_capped, ReadError};

use super::{join_no_links, open_in};

pub const NO_CASES: &str = "This workspace has no test case file yet, so the mind map is shown as a picture.";
pub const CASES_TOO_LARGE: &str =
    "The test case file is too large to draw here (the limit is 2 MB), so the mind map is shown as a picture.";
pub const CASES_NOT_TEXT: &str = "The test case file is not text, so the mind map is shown as a picture.";
pub const CASES_NOT_JSON: &str = "The test case file is not valid JSON, so the mind map is shown as a picture.";
pub const CASES_FAILED_CHECKS: &str = "The test case file did not pass its checks, so the mind map is shown as a picture.";
pub const CASES_NOT_READ: &str = "The test case file could not be read. Settings → Logs has the details.";

/// Either `svg` (the map without its key) and the `key`, or a `reason` and an empty key.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct SkillMindmapView {
    pub svg: Option<String>,
    pub key: Vec<MapKeyItem>,
    pub reason: Option<String>,
    /// The checked tree and column geometry, set whenever `svg` is.
    pub map: Option<MapTree>,
}

fn fallback(reason: &str) -> SkillMindmapView {
    SkillMindmapView { svg: None, key: Vec::new(), reason: Some(reason.to_string()), map: None }
}

/// `Err` is for a bad name, another organization, no workspace, a link, or a
/// read that failed; every other outcome is a `SkillMindmapView`.
pub fn mindmap_in(work_root: &Path, org: &str, feature: &str) -> Result<SkillMindmapView, String> {
    let (dir, _) = open_in(work_root, feature, Some(org)).map_err(|(_, e)| e)?;
    let path = join_no_links(&dir, &[DESIGN_DIR, CASES_JSON])?;
    let text = match read_capped(&path, MAX_LAYOUT_BYTES as u64) {
        Ok(Some(t)) => t,
        Ok(None) => return Ok(fallback(NO_CASES)),
        Err(ReadError::TooLarge) => return Ok(fallback(CASES_TOO_LARGE)),
        Err(ReadError::NotText) => return Ok(fallback(CASES_NOT_TEXT)),
        // The open or read failure was logged where it happened.
        Err(ReadError::Io) => return Err(CASES_NOT_READ.to_string()),
    };
    let mut spec: serde_json::Value = match serde_json::from_str(&text.replace("\r\n", "\n")) {
        Ok(v) => v,
        Err(_) => return Ok(fallback(CASES_NOT_JSON)),
    };
    if expand_blocks(&mut spec).is_err() {
        return Ok(fallback(CASES_FAILED_CHECKS));
    }
    // The map is drawn before the test cases have their tags and steps, so it is checked without the pages.
    match check(&spec, false) {
        Ok(checked) => Ok(SkillMindmapView {
            svg: Some(draw_map_keyless(&checked).svg.replace("\r\n", "\n")),
            key: key_items(),
            reason: None,
            map: Some(map_tree(&checked.spec, checked.max_depth, checked.counts.iter().sum())),
        }),
        Err(_) => Ok(fallback(CASES_FAILED_CHECKS)),
    }
}
