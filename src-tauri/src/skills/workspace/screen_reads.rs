//! The Test Case Generator screen's two read-only views: the design's cases
//! with the title and tags the upload sends, and a workspace picture. The
//! titles and tags come from `upload_map`, the code `skill_upload` runs, so
//! the screen and the queue never disagree.

use std::path::Path;

use base64::Engine as _;
use serde_json::Value;

use super::registry::{case_id, known_ids, read_cases};
use super::setup::input_parts;
use super::upload_map::{case_full_title, case_tags, common_tags};
use super::view::{SkillDesignCaseView, SkillPicture, BAD_PATH, NO_FILE, TOO_BIG};
use super::{join_no_links, open_in};
use crate::skills::local::{read_bytes_capped, ReadError};

/// The largest picture the screen reads.
pub const MAX_PICTURE_BYTES: u64 = 10 * 1024 * 1024;
pub const NOT_A_PICTURE: &str = "That file is not a picture Test Case Manager shows.";
const NOT_READ: &str = "That picture could not be read.";

/// The design's cases in file order. A workspace with no design has none.
pub fn design_cases_in(work_root: &Path, org: &str, feature: &str, pbi: Option<i32>) -> Result<Vec<SkillDesignCaseView>, String> {
    let (dir, reg) = open_in(work_root, feature, Some(org)).map_err(|(_, m)| m)?;
    let (spec, cases) = read_cases(&dir)?;
    let spec = spec.unwrap_or(Value::Null);
    let common = common_tags(&spec, pbi.unwrap_or(0), reg.module.as_deref().map(str::trim).unwrap_or_default());
    let have = known_ids(&reg, &cases);
    Ok(cases
        .iter()
        .map(|c| SkillDesignCaseView {
            id: case_id(c).unwrap_or_default(),
            title: case_full_title(&spec, c),
            tags: case_tags(c, &common),
            uploaded: case_id(c).is_some_and(|id| have.contains_key(&id)),
        })
        .collect())
}

fn mime_of(name: &str) -> Option<&'static str> {
    let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        _ => return None,
    })
}

/// A picture kept in `requirement|solution/attachments/`, as its mime type and base64 bytes.
pub fn picture_in(work_root: &Path, org: &str, feature: &str, path: &str) -> Result<SkillPicture, String> {
    let parts = input_parts(path).filter(|p| p.len() == 3).ok_or_else(|| BAD_PATH.to_string())?;
    let mime = mime_of(parts[2]).ok_or_else(|| NOT_A_PICTURE.to_string())?;
    let (dir, _) = open_in(work_root, feature, Some(org)).map_err(|(_, m)| m)?;
    let file = join_no_links(&dir, &parts)?;
    let bytes = match read_bytes_capped(&file, MAX_PICTURE_BYTES) {
        Ok(Some(b)) => b,
        Ok(None) => return Err(NO_FILE.to_string()),
        Err(ReadError::TooLarge) => return Err(TOO_BIG.to_string()),
        Err(_) => return Err(NOT_READ.to_string()),
    };
    Ok(SkillPicture { mime: mime.to_string(), data: base64::engine::general_purpose::STANDARD.encode(bytes) })
}
