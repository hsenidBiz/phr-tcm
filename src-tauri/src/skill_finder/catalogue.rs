//! The built-in catalogue: the phr-foundry kits, the profiles that
//! recommend them, and the owner's picks. Every marketplace handed to the
//! `claude` CLI comes from here, and so does every plugin name but one kind:
//! a plugin of Anthropic's list, whose name Rust itself read and checked
//! (`official`). Nothing is ever taken on the caller's word.

use std::borrow::Cow;

use super::Profile;

/// A plugin marketplace: the name `claude` knows it by, and the GitHub
/// repository it is added from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marketplace {
    pub name: &'static str,
    pub repo: &'static str,
}

pub const PHR_FOUNDRY: Marketplace = Marketplace { name: "phr-foundry", repo: "hsenidBiz/phr-foundry" };
pub const OFFICIAL: Marketplace =
    Marketplace { name: "claude-plugins-official", repo: "anthropics/claude-plugins-official" };
pub const UI_UX_PRO_MAX_SKILL: Marketplace = Marketplace {
    name: "ui-ux-pro-max-skill",
    repo: "nextlevelbuilder/ui-ux-pro-max-skill",
};
pub const HEYDAMIR: Marketplace = Marketplace { name: "heydamir", repo: "heydamir/unslop" };

/// One plugin in one marketplace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub plugin: Cow<'static, str>,
    pub marketplace: Marketplace,
}

impl Target {
    /// The `plugin@marketplace` id `claude` takes.
    pub fn id(&self) -> String {
        format!("{}@{}", self.plugin, self.marketplace.name)
    }
}

/// The phr-foundry kits, in display order.
pub const KITS: [&str; 4] = ["org-standards", "dev-kit", "ba-kit", "dba-kit"];

/// The kit QA is still waiting for.
pub const QA_PENDING: &str = "Test case generation kit";

/// A plugin the owner recommends, with a line on what it does.
#[derive(Clone, Copy, Debug)]
pub struct Pick {
    pub plugin: &'static str,
    pub marketplace: Marketplace,
    pub blurb: &'static str,
}

pub const PICKS: [Pick; 3] = [
    Pick {
        plugin: "superpowers",
        marketplace: OFFICIAL,
        blurb: "A steady way of working in Claude Code: talk the idea through, write a plan, then build it test-first with a review between steps.",
    },
    Pick {
        plugin: "ui-ux-pro-max",
        marketplace: UI_UX_PRO_MAX_SKILL,
        blurb: "Design guidance for building screens: styles, colour palettes, font pairings and UX rules for the common web and mobile stacks.",
    },
    Pick {
        plugin: "unslop",
        marketplace: HEYDAMIR,
        blurb: "Turns a generic, AI-looking interface into a designed one with its own character: spacing, colour, type, icons and copy.",
    },
];

/// The kits a profile starts with.
pub fn recommended(p: Profile) -> &'static [&'static str] {
    match p {
        Profile::Developer => &["org-standards", "dev-kit", "dba-kit"],
        Profile::BusinessAnalyst => &["org-standards", "ba-kit"],
        Profile::Dba => &["org-standards", "dba-kit"],
        Profile::Qa => &["org-standards"],
    }
}

/// Kits a profile will get but that are not published yet.
pub fn pending(p: Profile) -> &'static [&'static str] {
    match p {
        Profile::Qa => &[QA_PENDING],
        _ => &[],
    }
}

pub fn profile_label(p: Profile) -> &'static str {
    match p {
        Profile::Developer => "Developer",
        Profile::BusinessAnalyst => "Business Analyst",
        Profile::Dba => "DBA",
        Profile::Qa => "QA",
    }
}

/// A catalogue kit in phr-foundry, or `None` for any other name.
pub fn kit_target(kit: &str) -> Option<Target> {
    KITS.iter()
        .find(|k| **k == kit)
        .map(|k| Target { plugin: Cow::Borrowed(*k), marketplace: PHR_FOUNDRY })
}

/// A catalogue kit or pick by marketplace name and plugin name. The result
/// holds the catalogue's own strings, never the arguments.
pub fn target(marketplace: &str, plugin: &str) -> Option<Target> {
    if marketplace == PHR_FOUNDRY.name {
        return kit_target(plugin);
    }
    PICKS
        .iter()
        .find(|p| p.marketplace.name == marketplace && p.plugin == plugin)
        .map(|p| Target { plugin: p.plugin.into(), marketplace: p.marketplace })
}

/// What to type in a terminal for a plugin that installs itself.
pub fn terminal_command(t: &Target) -> String {
    format!("claude plugin install {} --scope user", t.id())
}
