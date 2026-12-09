//! `get_skill`: an installed skill's text for an assistant, with a preamble
//! generated from the built-in tool map that says which TCM tools replace
//! the skill's scripts. Skill files are data: read, never run. Nothing under
//! `scripts/` is handed over, and a link inside the skill is never followed.

use std::path::Path;

use serde_json::json;

use super::drift::{markdown_under, read_inside_capped};
use super::local::ReadError;
use super::tcm_map::{host_of, SkillMap};
use super::{installed_in, SKILL_FILE};

/// Most bytes of skill text handed to an assistant, SKILL.md and references together.
pub const SKILL_TEXT_CAP: usize = 512 * 1024;

const TOO_BIG: &str = "The skill's files are larger than Test Case Manager hands to an assistant.";
const NO_SKILL_MD: &str = "The skill's SKILL.md could not be read as text.";
const NO_MAP: &str = "This skill has no TCM tool map.";

/// The note that opens the text, generated from the map: never written per skill.
pub fn preamble(map: &SkillMap) -> String {
    let mut out = String::from(
        "# Running this skill in Test Case Manager\n\nIn TCM, do not run these scripts; call these tools instead:\n",
    );
    for (script, tool) in map.replaces {
        out.push_str(&format!("- `{script}` -> `{tool}`\n"));
    }
    out.push_str(
        "\nThe workspace is a TCM folder: pass `feature` (the name skill_setup returned) wherever the skill says --dir; \
         write the skills' files under the `workspace` path skill_setup returned.\n",
    );
    if !map.ui.is_empty() {
        let steps: Vec<String> = map.ui.iter().map(|(step, block)| format!("{step} -> {block}")).collect();
        out.push_str(&format!(
            "Ask the person in TCM, not in the chat: call `ask_user` for these steps: {}.\n",
            steps.join(", ")
        ));
    }
    out.push_str("`skill_publish` asks for the yes in TCM itself; never ask for that yes in the chat.\n\n---\n");
    out
}

fn answer(code: u16, v: serde_json::Value) -> (u16, String) {
    (code, v.to_string())
}

fn message(code: u16, text: &str) -> (u16, String) {
    answer(code, json!({ "error": text }))
}

/// The skill `name` from the library under `library_root`, as JSON text.
pub fn skill_text(library_root: &Path, name: &str) -> (u16, String) {
    let Some(skill) = installed_in(library_root, name) else {
        return message(
            404,
            &format!("The skill {name} is not installed in Test Case Manager: install it from Settings → Experimental → Skills."),
        );
    };
    let dir = &skill.dir;
    let cap = SKILL_TEXT_CAP as u64;
    let skill_md = match read_inside_capped(dir, &dir.join(SKILL_FILE), cap) {
        Ok(Some(t)) => t,
        Ok(None) | Err(ReadError::NotText | ReadError::Io) => return message(422, NO_SKILL_MD),
        Err(ReadError::TooLarge) => return message(413, TOO_BIG),
    };
    let mut total = skill_md.len();

    let mut files = Vec::new();
    let mut seen = 0usize;
    for sub in ["references", "templates"] {
        if markdown_under(&dir.join(sub), 0, &mut seen, &mut files).is_err() {
            return message(413, TOO_BIG);
        }
    }
    let mut refs: Vec<(String, String)> = Vec::new();
    for f in &files {
        let Ok(rel) = f.strip_prefix(dir) else { continue };
        let file = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
        match read_inside_capped(dir, f, cap) {
            Ok(Some(text)) => {
                total += text.len();
                if total > SKILL_TEXT_CAP {
                    return message(413, TOO_BIG);
                }
                refs.push((file, text));
            }
            Ok(None) | Err(ReadError::NotText | ReadError::Io) => {}
            Err(ReadError::TooLarge) => return message(413, TOO_BIG),
        }
    }
    refs.sort_by(|a, b| a.0.cmp(&b.0));
    let references: Vec<_> = refs.into_iter().map(|(file, text)| json!({ "file": file, "text": text })).collect();

    let map = host_of(&skill.name);
    let mut out = json!({
        "name": skill.name,
        "preamble": map.map(preamble).unwrap_or_default(),
        "skill_md": skill_md,
        "references": references,
        "uses": map.filter(|m| m.skill.eq_ignore_ascii_case(&skill.name)).map(|m| m.uses.to_vec()).unwrap_or_default(),
    });
    if map.is_none() {
        out["note"] = json!(NO_MAP);
    }
    answer(200, out)
}
