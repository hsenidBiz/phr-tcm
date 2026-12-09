//! `tcm.json`: the file beside a skill's `SKILL.md` that maps its scripts to
//! TCM tools and names the TCM screen and UI blocks that stand in for the
//! skill's chat questions. TCM refuses a manifest that names a capability it
//! does not offer.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const MANIFEST_FILE: &str = "tcm.json";

/// Tools a skill's scripts may be replaced by.
pub const KNOWN_TOOLS: &[&str] = &[
    "get_skill",
    "skill_setup",
    "skill_status",
    "draw_journeys",
    "draw_test_design",
    "skill_publish",
    "skill_upload",
    "ask_user",
    "define_skill_page",
    "get_current_pbi",
    "get_wiki_page",
    "search_wiki",
    "search_pbis",
    "get_test_cases",
    "get_suite_test_cases",
];

/// UI blocks that can stand in for a skill's chat questions.
pub const KNOWN_UI_BLOCKS: &[&str] = &[
    "document_viewer",
    "file_picker",
    "diagram_area",
    "case_list",
    "question_list",
    "stage_table",
    "review_panel",
    "confirm_dialog",
    "markdown",
];

/// Coded TCM screens that can host a skill.
pub const KNOWN_SCREENS: &[&str] = &["test-case-generator"];

/// Data formats TCM reads, with the newest version it understands.
pub const KNOWN_FORMATS: &[(&str, u32)] = &[("journeys", 1), ("test_design", 1)];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(deny_unknown_fields)]
pub struct SkillManifest {
    pub schema: u32,
    pub skill: String,
    #[serde(default)]
    pub screen: Option<String>,
    #[serde(default)]
    pub uses: Vec<String>,
    #[serde(default)]
    pub replaces: BTreeMap<String, String>,
    #[serde(default)]
    pub ui: BTreeMap<String, String>,
    #[serde(default)]
    pub formats: BTreeMap<String, u32>,
}

/// Reads `tcm.json` text and checks it against what TCM offers.
pub fn parse(text: &str, folder_name: &str) -> Result<SkillManifest, String> {
    let m: SkillManifest = serde_json::from_str(text).map_err(|e| {
        crate::applog::warn(format!("tcm.json for skill {folder_name} could not be read: {e}"));
        format!("{folder_name} has a tcm.json TCM cannot read, so it was not installed.")
    })?;
    check(&m, folder_name)?;
    Ok(m)
}

/// Refuses a manifest that names a capability TCM does not offer.
pub fn check(m: &SkillManifest, folder_name: &str) -> Result<(), String> {
    if m.schema != 1 {
        let next = if m.schema > 1 { " Update TCM and try again." } else { "" };
        return Err(format!(
            "{folder_name} has a tcm.json for a version of the format TCM does not read (schema {}), so it was not installed.{next}",
            m.schema
        ));
    }
    if m.skill != folder_name {
        return Err(format!(
            "{folder_name} has a tcm.json that names a different skill (\"{}\"), so it was not installed.",
            m.skill
        ));
    }
    for tool in m.replaces.values() {
        if !KNOWN_TOOLS.contains(&tool.as_str()) {
            return Err(format!(
                "{folder_name} asks for the tool \"{tool}\", which TCM does not offer, so it was not installed."
            ));
        }
    }
    for block in m.ui.values() {
        if !KNOWN_UI_BLOCKS.contains(&block.as_str()) {
            return Err(format!(
                "{folder_name} asks for the screen block \"{block}\", which TCM does not offer, so it was not installed."
            ));
        }
    }
    if let Some(screen) = &m.screen {
        if !KNOWN_SCREENS.contains(&screen.as_str()) {
            return Err(format!(
                "{folder_name} asks for the screen \"{screen}\", which TCM does not offer, so it was not installed."
            ));
        }
    }
    for (name, version) in &m.formats {
        match KNOWN_FORMATS.iter().find(|(known, _)| known == name) {
            None => {
                return Err(format!(
                    "{folder_name} uses the format \"{name}\", which TCM does not know, so it was not installed."
                ))
            }
            Some((_, newest)) if version > newest => {
                return Err(format!(
                    "{folder_name} uses version {version} of the format \"{name}\", which is newer than TCM reads (version {newest}), so it was not installed. Update TCM and try again."
                ))
            }
            _ => {}
        }
    }
    Ok(())
}
