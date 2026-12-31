//! The rows the Skill Finder screen draws: the catalogue's kits and picks and
//! Anthropic's list, joined with what `claude` says is installed.

use serde::Serialize;

use super::catalogue::{pending, profile_label, recommended, KITS, OFFICIAL, PHR_FOUNDRY, PICKS};
use super::claude_plugins::Probe;
use super::describe::{KitText, SkillLine};
use super::official::OfficialPlugin;
use super::{ClaudeState, Profile, ALL_PROFILES};

#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)]
pub struct ProfileInfo {
    pub profile: Profile,
    pub label: String,
    pub kits: Vec<String>,
    pub pending: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)]
pub struct KitRow {
    pub kit: String,
    pub marketplace: String,
    pub repo: String,
    pub description: Option<String>,
    pub skills: Vec<SkillLine>,
    pub on_foundry: bool,
    pub installed: bool,
    pub enabled: bool,
    pub marketplace_known: bool,
    pub recommended_for: Vec<Profile>,
}

#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)]
pub struct PendingKit {
    pub label: String,
    pub recommended_for: Vec<Profile>,
}

#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)]
pub struct PickRow {
    pub plugin: String,
    pub marketplace: String,
    pub repo: String,
    pub blurb: String,
    pub installed: bool,
    pub enabled: bool,
    pub marketplace_known: bool,
}

/// A plugin of Anthropic's list. All its text is cleaned but untrusted.
#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)]
pub struct OfficialRow {
    pub plugin: String,
    pub title: String,
    pub description: String,
    pub author: Option<String>,
    pub category: Option<String>,
    pub homepage: Option<String>,
    pub marketplace: String,
    pub repo: String,
    pub installed: bool,
    pub enabled: bool,
    pub marketplace_known: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)]
pub struct FinderListing {
    pub profiles: Vec<ProfileInfo>,
    pub kits: Vec<KitRow>,
    pub pending: Vec<PendingKit>,
    pub picks: Vec<PickRow>,
    pub official: Vec<OfficialRow>,
    /// Set when Anthropic's list could not be read.
    pub official_note: Option<String>,
    pub claude: ClaudeState,
    pub writes_refused: Option<String>,
    pub text_note: Option<String>,
}

/// Whether `id` is installed, and whether it is enabled (never when absent).
fn state_of(probe: &Probe, id: &str) -> (bool, bool) {
    match probe.installed.iter().find(|i| i.id == id) {
        Some(i) => (true, i.enabled),
        None => (false, false),
    }
}

fn profiles_where(f: impl Fn(Profile) -> bool) -> Vec<Profile> {
    ALL_PROFILES.iter().copied().filter(|p| f(*p)).collect()
}

pub fn assemble(
    text: Result<&[KitText], &str>,
    official: Result<&[OfficialPlugin], &str>,
    probe: &Probe,
    dev: bool,
) -> FinderListing {
    let known = |m: &str| probe.marketplaces.iter().any(|k| k == m);
    let profiles = ALL_PROFILES
        .iter()
        .map(|p| ProfileInfo {
            profile: *p,
            label: profile_label(*p).to_string(),
            kits: recommended(*p).iter().map(|k| k.to_string()).collect(),
            pending: pending(*p).iter().map(|k| k.to_string()).collect(),
        })
        .collect();
    let kits = KITS
        .iter()
        .map(|kit| {
            let found = text.ok().and_then(|t| t.iter().find(|k| k.kit == *kit));
            let (installed, enabled) = state_of(probe, &format!("{kit}@{}", PHR_FOUNDRY.name));
            KitRow {
                kit: kit.to_string(),
                marketplace: PHR_FOUNDRY.name.to_string(),
                repo: PHR_FOUNDRY.repo.to_string(),
                description: found.and_then(|k| k.description.clone()),
                skills: found.map(|k| k.skills.clone()).unwrap_or_default(),
                on_foundry: text.is_err() || found.is_some(),
                installed,
                enabled,
                marketplace_known: known(PHR_FOUNDRY.name),
                recommended_for: profiles_where(|p| recommended(p).contains(kit)),
            }
        })
        .collect();
    let mut pending_kits: Vec<PendingKit> = vec![];
    for p in ALL_PROFILES {
        for label in pending(p) {
            match pending_kits.iter_mut().find(|k| k.label == *label) {
                Some(k) => k.recommended_for.push(p),
                None => pending_kits
                    .push(PendingKit { label: label.to_string(), recommended_for: vec![p] }),
            }
        }
    }
    let picks = PICKS
        .iter()
        .map(|pick| {
            let (installed, enabled) =
                state_of(probe, &format!("{}@{}", pick.plugin, pick.marketplace.name));
            PickRow {
                plugin: pick.plugin.to_string(),
                marketplace: pick.marketplace.name.to_string(),
                repo: pick.marketplace.repo.to_string(),
                blurb: pick.blurb.to_string(),
                installed,
                enabled,
                marketplace_known: known(pick.marketplace.name),
            }
        })
        .collect();
    let official_rows = official
        .unwrap_or_default()
        .iter()
        .map(|p| {
            let (installed, enabled) = state_of(probe, &format!("{}@{}", p.name, OFFICIAL.name));
            OfficialRow {
                plugin: p.name.clone(),
                title: p.title.clone(),
                description: p.description.clone(),
                author: p.author.clone(),
                category: p.category.clone(),
                homepage: p.homepage.clone(),
                marketplace: OFFICIAL.name.to_string(),
                repo: OFFICIAL.repo.to_string(),
                installed,
                enabled,
                marketplace_known: known(OFFICIAL.name),
            }
        })
        .collect();
    FinderListing {
        profiles,
        kits,
        pending: pending_kits,
        picks,
        official: official_rows,
        official_note: official.err().map(str::to_string),
        claude: probe.state.clone(),
        writes_refused: crate::dev_identity::ai_tools_refusal(dev).map(str::to_string),
        text_note: text.err().map(str::to_string),
    }
}

/// The catalogue kits missing from the foundry text; empty when the text
/// could not be read (nothing is known to be absent then).
pub fn absent_kits(text: &Result<Vec<KitText>, String>) -> Vec<String> {
    match text {
        Ok(t) => KITS
            .iter()
            .filter(|k| !t.iter().any(|x| x.kit == **k))
            .map(|k| k.to_string())
            .collect(),
        Err(_) => vec![],
    }
}
