//! The rows the Skills card shows: one per skill, installed or on phr-foundry.

use std::collections::BTreeSet;

use serde::Serialize;

use super::install::update_available;
use super::local::read_small;
use super::skill_md::front_matter_value;
use super::source::Listing;
use super::{InstalledSkill, SkillSource, SKILL_FILE};

#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)]
pub struct SkillRow {
    pub kit: String,
    pub name: String,
    pub source: SkillSource,
    pub commit: Option<String>,
    pub installed: bool,
    pub update_available: bool,
    pub mapped: bool,
    pub missing: bool,
    pub description: Option<String>,
    pub screen: Option<String>,
    pub tools: Vec<String>,
    pub ui_blocks: Vec<String>,
}

fn sorted_unique<'a>(values: impl Iterator<Item = &'a String>) -> Vec<String> {
    values.cloned().collect::<BTreeSet<_>>().into_iter().collect()
}

fn row_for(skill: &InstalledSkill, update: bool) -> SkillRow {
    let skill_file = skill.dir.join(SKILL_FILE);
    let description = read_small(&skill_file)
        .ok()
        .flatten()
        .and_then(|text| front_matter_value(&text, "description"))
        .filter(|d| !d.is_empty());
    let manifest = skill.manifest.as_ref();
    SkillRow {
        kit: skill.kit.clone(),
        name: skill.name.clone(),
        source: skill.source,
        commit: skill.commit.clone(),
        installed: true,
        update_available: update,
        mapped: manifest.is_some(),
        missing: !skill_file.is_file(),
        description,
        screen: manifest.and_then(|m| m.screen.clone()),
        tools: manifest.map(|m| sorted_unique(m.replaces.values())).unwrap_or_default(),
        ui_blocks: manifest.map(|m| sorted_unique(m.ui.values())).unwrap_or_default(),
    }
}

pub fn installed_rows(installed: &[InstalledSkill]) -> Vec<SkillRow> {
    installed.iter().map(|s| row_for(s, false)).collect()
}

/// Every listed skill (installed or not), then installed Foundry skills the
/// listing no longer has.
pub fn available_rows(installed: &[InstalledSkill], listing: &Listing) -> Vec<SkillRow> {
    let mut rows = Vec::new();
    for a in &listing.skills {
        let have = installed
            .iter()
            .find(|i| i.source == SkillSource::Foundry && i.kit == a.kit && i.name == a.name);
        match have {
            Some(i) => rows.push(row_for(i, update_available(i, listing))),
            None => rows.push(SkillRow {
                kit: a.kit.clone(),
                name: a.name.clone(),
                source: SkillSource::Foundry,
                commit: None,
                installed: false,
                update_available: false,
                mapped: a.mapped,
                missing: false,
                description: a.description.clone(),
                screen: None,
                tools: Vec::new(),
                ui_blocks: Vec::new(),
            }),
        }
    }
    for i in installed {
        let listed = listing.skills.iter().any(|a| a.kit == i.kit && a.name == i.name);
        if i.source == SkillSource::Foundry && !listed {
            rows.push(row_for(i, false));
        }
    }
    rows
}
