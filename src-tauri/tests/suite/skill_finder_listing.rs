use v2_lib::dev_identity::AI_TOOLS_REFUSED;
use v2_lib::skill_finder::claude_plugins::{Installed, Probe};
use v2_lib::skill_finder::describe::{KitText, SkillLine};
use v2_lib::skill_finder::listing::{absent_kits, assemble, PendingKit};
use v2_lib::skill_finder::official::{OfficialPlugin, OFFICIAL_NOTE};
use v2_lib::skill_finder::{ClaudeState, Profile};
use v2_lib::skills::source::LIST_FAILED;

fn line(name: &str) -> SkillLine {
    SkillLine { name: name.to_string(), summary: None, description: None }
}

fn text() -> Vec<KitText> {
    vec![KitText {
        kit: "dev-kit".to_string(),
        description: Some("Developer skills.".to_string()),
        skills: vec![line("a"), line("b")],
    }]
}

fn ready() -> Probe {
    Probe {
        state: ClaudeState::Ready { version: "2.1.290".to_string(), desktop: false },
        installed: vec![
            Installed { id: "dev-kit@phr-foundry".to_string(), enabled: true },
            Installed { id: "superpowers@claude-plugins-official".to_string(), enabled: false },
        ],
        marketplaces: vec!["phr-foundry".to_string()],
    }
}

#[test]
fn rows_mark_recommended_installed_and_pending() {
    let t = text();
    let l = assemble(Ok(&t), Ok(&[]), &ready(), false);
    let names: Vec<&str> = l.kits.iter().map(|k| k.kit.as_str()).collect();
    assert_eq!(names, ["org-standards", "dev-kit", "ba-kit", "dba-kit"]);
    let dev = &l.kits[1];
    assert!(dev.installed && dev.enabled && dev.on_foundry);
    assert_eq!(dev.recommended_for, [Profile::Developer]);
    assert_eq!(dev.skills.len(), 2);
    let org = &l.kits[0];
    assert_eq!(
        org.recommended_for,
        [Profile::Developer, Profile::BusinessAnalyst, Profile::Dba, Profile::Qa]
    );
    assert!(!org.on_foundry);
    assert_eq!(
        l.pending,
        [PendingKit { label: "Test case generation kit".to_string(), recommended_for: vec![Profile::Qa] }]
    );
    let sp = l.picks.iter().find(|p| p.plugin == "superpowers").unwrap();
    assert!(sp.installed && !sp.enabled);
    assert_eq!(l.profiles[3].kits, ["org-standards"]);
    assert_eq!(l.profiles[3].pending, ["Test case generation kit"]);
    assert!(l.writes_refused.is_none() && l.text_note.is_none());
}

#[test]
fn offline_still_lists_catalogue_kits_and_picks() {
    let l = assemble(Err(LIST_FAILED), Ok(&[]), &ready(), false);
    assert_eq!(l.kits.len(), 4);
    assert!(l.kits.iter().all(|k| k.on_foundry && k.description.is_none() && k.skills.is_empty()));
    assert_eq!(l.picks.len(), 3);
    assert_eq!(l.text_note, Some(LIST_FAILED.to_string()));
}

#[test]
fn missing_claude_lists_nothing_installed() {
    let p = Probe { state: ClaudeState::Missing, installed: vec![], marketplaces: vec![] };
    let t = text();
    let l = assemble(Ok(&t), Ok(&[]), &p, false);
    assert!(l.kits.iter().all(|k| !k.installed && !k.enabled));
    assert!(l.picks.iter().all(|k| !k.installed && !k.enabled));
    assert_eq!(l.claude, ClaudeState::Missing);
}

#[test]
fn a_development_build_lists_with_writes_refused() {
    let t = text();
    assert_eq!(assemble(Ok(&t), Ok(&[]), &ready(), true).writes_refused, Some(AI_TOOLS_REFUSED.to_string()));
    assert_eq!(assemble(Ok(&t), Ok(&[]), &ready(), false).writes_refused, None);
}

#[test]
fn absent_kits_only_when_text_is_known() {
    let t: Result<Vec<KitText>, String> = Ok(vec![
        KitText { kit: "org-standards".to_string(), description: None, skills: vec![] },
        KitText { kit: "dev-kit".to_string(), description: None, skills: vec![] },
    ]);
    assert_eq!(absent_kits(&t), ["ba-kit", "dba-kit"]);
    assert!(absent_kits(&Err("x".to_string())).is_empty());
}

#[test]
fn marketplace_known_follows_the_probe() {
    let t = text();
    let l = assemble(Ok(&t), Ok(&[]), &ready(), false);
    assert!(l.kits.iter().all(|k| k.marketplace_known), "phr-foundry is in the probe");
    let sp = l.picks.iter().find(|p| p.plugin == "superpowers").unwrap();
    assert!(!sp.marketplace_known, "claude-plugins-official is not in the probe");
}

#[test]
fn a_kit_that_is_not_installed_is_off_under_a_ready_probe() {
    let t = text();
    let l = assemble(Ok(&t), Ok(&[]), &ready(), false);
    let ba = l.kits.iter().find(|k| k.kit == "ba-kit").unwrap();
    assert!(!ba.installed && !ba.enabled);
}

fn plugin(name: &str) -> OfficialPlugin {
    OfficialPlugin {
        name: name.to_string(),
        title: format!("{name} title"),
        description: "d".to_string(),
        author: Some("Acme".to_string()),
        category: None,
        homepage: None,
    }
}

#[test]
fn anthropics_rows_carry_what_claude_says() {
    let mut probe = ready();
    probe.installed.push(Installed { id: "acme@claude-plugins-official".to_string(), enabled: false });
    probe.installed.push(Installed { id: "other@heydamir".to_string(), enabled: true });
    let l = assemble(Ok(&text()), Ok(&[plugin("acme"), plugin("other")]), &probe, false);
    let acme = &l.official[0];
    assert_eq!((acme.plugin.as_str(), acme.title.as_str()), ("acme", "acme title"));
    assert_eq!(acme.marketplace, "claude-plugins-official");
    assert_eq!(acme.repo, "anthropics/claude-plugins-official");
    assert_eq!(acme.author.as_deref(), Some("Acme"));
    assert!(acme.installed && !acme.enabled && !acme.marketplace_known);
    assert!(!l.official[1].installed, "installed from another marketplace");
    assert!(l.official_note.is_none());
}

#[test]
fn a_list_that_could_not_be_read_leaves_the_rest() {
    let l = assemble(Ok(&text()), Err(OFFICIAL_NOTE), &ready(), false);
    assert!(l.official.is_empty());
    assert_eq!(l.official_note.as_deref(), Some(OFFICIAL_NOTE));
    assert_eq!((l.kits.len(), l.picks.len()), (4, 3));
    assert!(l.text_note.is_none());
}
