//! The journeys layout, read for the screen: placed geometry, or the reason
//! the screen shows the picture instead. Reads only inside the feature's
//! workspace, through the same link checks and cap the drawing tool uses.

use std::path::Path;

use serde::Serialize;

use crate::skills::draw::journeys::{place, validate, JourneyGeometry};
use crate::skills::draw::{ANALYSIS_DIR, JOURNEYS_JSON, MAX_LAYOUT_BYTES};
use crate::skills::local::{read_capped, ReadError};

use super::{join_no_links, open_in};

pub const NO_LAYOUT: &str = "This workspace has no journeys layout yet, so the drawing is shown as a picture.";
pub const LAYOUT_TOO_LARGE: &str =
    "The journeys layout is too large to draw here (the limit is 2 MB), so the drawing is shown as a picture.";
pub const LAYOUT_NOT_TEXT: &str = "The journeys layout is not text, so the drawing is shown as a picture.";
pub const LAYOUT_NOT_JSON: &str = "The journeys layout is not valid JSON, so the drawing is shown as a picture.";
pub const LAYOUT_FAILED_CHECKS: &str = "The journeys layout did not pass its checks, so the drawing is shown as a picture.";
pub const LAYOUT_NOT_READ: &str = "The journeys layout could not be read. Settings → Logs has the details.";

/// Either `geometry`, or a `reason` (and the checks' own `problems`, when there are any).
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct SkillJourneys {
    pub geometry: Option<JourneyGeometry>,
    pub reason: Option<String>,
    pub problems: Vec<String>,
}

fn fallback(reason: &str, problems: Vec<String>) -> SkillJourneys {
    SkillJourneys { geometry: None, reason: Some(reason.to_string()), problems }
}

/// `Err` is for a bad name, another organization, no workspace, a link, or a
/// read that failed; every other outcome is a `SkillJourneys`.
pub fn journeys_in(work_root: &Path, org: &str, feature: &str) -> Result<SkillJourneys, String> {
    let (dir, _) = open_in(work_root, feature, Some(org)).map_err(|(_, e)| e)?;
    let path = join_no_links(&dir, &[ANALYSIS_DIR, JOURNEYS_JSON])?;
    let text = match read_capped(&path, MAX_LAYOUT_BYTES as u64) {
        Ok(Some(t)) => t,
        Ok(None) => return Ok(fallback(NO_LAYOUT, Vec::new())),
        Err(ReadError::TooLarge) => return Ok(fallback(LAYOUT_TOO_LARGE, Vec::new())),
        Err(ReadError::NotText) => return Ok(fallback(LAYOUT_NOT_TEXT, Vec::new())),
        // The open or read failure was logged where it happened.
        Err(ReadError::Io) => return Err(LAYOUT_NOT_READ.to_string()),
    };
    let spec: serde_json::Value = match serde_json::from_str(&text.replace("\r\n", "\n")) {
        Ok(v) => v,
        Err(e) => return Ok(fallback(LAYOUT_NOT_JSON, vec![e.to_string()])),
    };
    match validate(&spec) {
        Ok(layout) => Ok(SkillJourneys { geometry: Some(place(&layout)), reason: None, problems: Vec::new() }),
        Err(errors) => Ok(fallback(LAYOUT_FAILED_CHECKS, errors)),
    }
}
