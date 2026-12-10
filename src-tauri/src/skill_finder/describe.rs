//! What phr-foundry says about its kits and skills, for the Skill Finder
//! screen: each kit's line from `marketplace.json` and each skill's
//! `description` from its `SKILL.md` front matter, all read at the listing's
//! commit. The result is kept for the session; a failed read caches nothing.

use std::collections::BTreeMap;

use serde::Serialize;

use super::catalogue::KITS;
use crate::cache::{self, keys};
use crate::fs_safe::plain_folder_name;
use crate::skills::skill_md::front_matter_value;
use crate::skills::source::{
    list_available, sentence, FoundrySource, Listing, SourceError, MARKETPLACE, MARKETPLACE_CAP,
};

/// The most of one `SKILL.md` that is read.
pub const SKILL_MD_CAP: u64 = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)]
pub struct SkillLine {
    pub name: String,
    /// The first sentence of `description`.
    pub summary: Option<String>,
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KitText {
    pub kit: String,
    pub description: Option<String>,
    pub skills: Vec<SkillLine>,
}

/// Every plugin whose `source` is `./plugins/<name>` (the rule
/// `skills::source::parse_marketplace` applies), with its `description`.
/// A plugin without one is still a key, with `None`.
pub fn kit_descriptions(text: &str) -> Result<BTreeMap<String, Option<String>>, String> {
    let value: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("marketplace.json: {e}"))?;
    let plugins = value
        .get("plugins")
        .and_then(|p| p.as_array())
        .ok_or_else(|| "marketplace.json has no plugins list".to_string())?;
    let mut out = BTreeMap::new();
    for plugin in plugins {
        let source = plugin.get("source").and_then(|s| s.as_str()).unwrap_or("");
        let Some(name) = source.strip_prefix("./plugins/") else { continue };
        if !plain_folder_name(name) || name.starts_with('.') {
            continue;
        }
        let description = plugin.get("description").and_then(|d| d.as_str()).map(str::to_string);
        out.insert(name.to_string(), clean_description(description));
    }
    Ok(out)
}

/// Trimmed text; `None` when empty or only a YAML block-scalar marker (the
/// front-matter reader does not follow those onto the next line).
pub fn clean_description(raw: Option<String>) -> Option<String> {
    let text = raw?.trim().to_string();
    if text.is_empty() || matches!(text.as_str(), ">" | "|" | ">-" | "|-" | ">+" | "|+") {
        return None;
    }
    Some(text)
}

/// Up to and including the first `.`, `!` or `?` followed by whitespace, or
/// the whole trimmed text.
pub fn first_sentence(text: &str) -> String {
    let text = text.trim();
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if matches!(c, '.' | '!' | '?') && chars.peek().is_some_and(|(_, n)| n.is_whitespace()) {
            return text[..i + c.len_utf8()].to_string();
        }
    }
    text.to_string()
}

async fn skill_line<S: FoundrySource>(source: &S, commit: &str, kit: &str, name: &str, path: &str) -> SkillLine {
    let file = format!("{path}/SKILL.md");
    let description = match source.file(commit, &file, SKILL_MD_CAP).await {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => clean_description(front_matter_value(&text, "description")),
            Err(_) => {
                crate::applog::warn(format!("skill finder: {kit}/{name} SKILL.md is not text"));
                None
            }
        },
        Err(e) => {
            let _ = sentence(e, &format!("reading {kit}/{name} SKILL.md"));
            None
        }
    };
    SkillLine { name: name.to_string(), summary: description.as_deref().map(first_sentence), description }
}

/// One `KitText` per catalogue kit `marketplace.json` names, in catalogue
/// order, skills sorted by name.
pub async fn describe<S: FoundrySource>(source: &S, listing: &Listing) -> Result<Vec<KitText>, String> {
    let bytes = source
        .file(&listing.commit, MARKETPLACE, MARKETPLACE_CAP)
        .await
        .map_err(|e| sentence(e, "reading marketplace.json"))?;
    let text = String::from_utf8(bytes)
        .map_err(|e| sentence(SourceError::Failed(format!("marketplace.json: {e}")), "reading marketplace.json"))?;
    let descriptions =
        kit_descriptions(&text).map_err(|e| sentence(SourceError::Failed(e), "reading marketplace.json"))?;
    for name in descriptions.keys().filter(|n| !KITS.contains(&n.as_str())) {
        crate::applog::warn(format!("skill finder: {name} is on phr-foundry but not in TCM's list"));
    }
    let mut out = Vec::new();
    for kit in KITS {
        let Some(description) = descriptions.get(kit) else { continue };
        let mut skills = Vec::new();
        for s in listing.skills.iter().filter(|s| s.kit == kit) {
            skills.push(skill_line(source, &listing.commit, kit, &s.name, &s.path).await);
        }
        skills.sort_by(|a, b| a.name.cmp(&b.name));
        out.push(KitText { kit: kit.to_string(), description: description.clone(), skills });
    }
    Ok(out)
}

/// The kit text, from the session copy unless `refresh`; stored on success only.
pub async fn foundry_text<S: FoundrySource>(source: &S, refresh: bool) -> Result<Vec<KitText>, String> {
    let key = keys::skill_finder_listing();
    if !refresh {
        if let Some(hit) = cache::session_fresh::<Vec<KitText>>(&key, keys::SKILL_FINDER_LISTING_TTL) {
            return Ok(hit);
        }
    }
    let listing = list_available(source).await?;
    let text = describe(source, &listing).await?;
    cache::session_put(&key, text.clone());
    Ok(text)
}
