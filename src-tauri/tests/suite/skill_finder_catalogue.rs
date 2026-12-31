use v2_lib::skill_finder::catalogue::{
    kit_target, pending, profile_label, recommended, target, terminal_command, Target, HEYDAMIR,
    KITS, OFFICIAL, PHR_FOUNDRY, PICKS, QA_PENDING, UI_UX_PRO_MAX_SKILL,
};
use v2_lib::skill_finder::{Profile, ALL_PROFILES};

#[test]
fn every_profile_names_only_catalogue_kits() {
    for p in ALL_PROFILES {
        for kit in recommended(p) {
            assert!(KITS.contains(kit), "{p:?} names {kit}");
            assert_eq!(kit_target(kit).unwrap().marketplace, PHR_FOUNDRY);
        }
    }
    assert_eq!(recommended(Profile::Developer), ["org-standards", "dev-kit", "dba-kit"]);
    assert_eq!(recommended(Profile::BusinessAnalyst), ["org-standards", "ba-kit"]);
    assert_eq!(recommended(Profile::Dba), ["org-standards", "dba-kit"]);
    assert_eq!(recommended(Profile::Qa), ["org-standards"]);
    assert_eq!(pending(Profile::Qa), [QA_PENDING]);
    assert!(pending(Profile::Developer).is_empty());
    assert_eq!(profile_label(Profile::BusinessAnalyst), "Business Analyst");
}

#[test]
fn picks_name_their_marketplace_and_repo() {
    let ids: Vec<String> = PICKS
        .iter()
        .map(|p| Target { plugin: p.plugin.into(), marketplace: p.marketplace }.id())
        .collect();
    assert_eq!(
        ids,
        [
            "superpowers@claude-plugins-official",
            "ui-ux-pro-max@ui-ux-pro-max-skill",
            "unslop@heydamir"
        ]
    );
    assert_eq!(OFFICIAL.repo, "anthropics/claude-plugins-official");
    assert_eq!(HEYDAMIR.repo, "heydamir/unslop");
    assert!(PICKS.iter().all(|p| !p.blurb.is_empty() && !p.blurb.contains("http")));
}

#[test]
fn target_returns_catalogue_strings_only() {
    assert_eq!(target("phr-foundry", "dev-kit").unwrap().id(), "dev-kit@phr-foundry");
    assert!(target("phr-foundry", "dev-kit; rm").is_none());
    assert!(target("hsenidBiz/phr-foundry", "dev-kit").is_none(), "names, not repos");
    assert!(target("phr-foundry", "superpowers").is_none());
    assert_eq!(
        terminal_command(&target("heydamir", "unslop").unwrap()),
        "claude plugin install unslop@heydamir --scope user"
    );
}

#[test]
fn every_argument_string_is_plain() {
    let plain = |s: &str| {
        !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c))
    };
    for m in [PHR_FOUNDRY, OFFICIAL, UI_UX_PRO_MAX_SKILL, HEYDAMIR] {
        assert!(plain(m.name) && plain(m.repo));
    }
    for k in KITS {
        assert!(plain(k));
    }
    for p in PICKS {
        assert!(plain(p.plugin));
    }
}
