use v2_lib::dev_identity::AI_TOOLS_REFUSED;
use v2_lib::experimental::NOT_ON;
use v2_lib::skill_finder::catalogue::{kit_target, PHR_FOUNDRY};
use v2_lib::skill_finder::claude_plugins::Installed;
use v2_lib::skill_finder::install::{plan_profile, try_claim};
use v2_lib::skill_finder::{
    add_failed, marketplace_failed, needs_terminal, Profile, BUSY, CLAUDE_MISSING, TOO_OLD,
    UNKNOWN_TARGET,
};
use v2_lib::skill_finder::{needs_terminal_desktop, TOO_OLD_DESKTOP};

#[cfg(windows)]
use crate::fake_claude::FakeClaude;
use v2_lib::skill_finder::install::{install_in, install_profile_in, uninstall_in};

use crate::serial;

#[cfg(windows)]
fn ready(fake: &FakeClaude, installed: &str, marketplaces: &str) {
    fake.answer("--version", "2.1.290 (Claude Code)", 0);
    fake.answer("list", installed, 0);
    fake.answer("marketplace-list", marketplaces, 0);
}

#[cfg(windows)]
const FOUNDRY_KNOWN: &str = r#"[{"name":"phr-foundry"}]"#;

#[cfg(windows)]
fn writes(fake: &FakeClaude) -> Vec<String> {
    fake.calls()
        .into_iter()
        .filter(|c| c.starts_with("plugin install") || c.starts_with("plugin marketplace add") || c.starts_with("plugin uninstall"))
        .collect()
}

#[cfg(windows)]
#[tokio::test]
async fn a_development_build_refuses_every_write() {
    let _g = serial::skill_finder();
    let fake = FakeClaude::new();
    let cli = fake.cli();
    assert_eq!(
        install_in(Some(&cli), "phr-foundry", "dev-kit", &[], true, true).await,
        Err(AI_TOOLS_REFUSED.to_string())
    );
    assert_eq!(
        install_profile_in(Some(&cli), Profile::Developer, &[], true, true).await,
        Err(AI_TOOLS_REFUSED.to_string())
    );
    assert_eq!(
        uninstall_in(Some(&cli), "phr-foundry", "dev-kit", true, true).await,
        Err(AI_TOOLS_REFUSED.to_string())
    );
    assert!(fake.calls().is_empty());
}

#[cfg(windows)]
#[tokio::test]
async fn experimental_off_refuses_every_command() {
    let _g = serial::skill_finder();
    let fake = FakeClaude::new();
    let cli = fake.cli();
    assert_eq!(
        install_in(Some(&cli), "phr-foundry", "dev-kit", &[], false, false).await,
        Err(NOT_ON.to_string())
    );
    assert_eq!(
        install_profile_in(Some(&cli), Profile::Qa, &[], false, false).await,
        Err(NOT_ON.to_string())
    );
    assert_eq!(
        uninstall_in(Some(&cli), "phr-foundry", "dev-kit", false, false).await,
        Err(NOT_ON.to_string())
    );
    assert!(fake.calls().is_empty());
}

#[cfg(windows)]
#[tokio::test]
async fn unknown_targets_are_refused() {
    let _g = serial::skill_finder();
    let fake = FakeClaude::new();
    let cli = fake.cli();
    assert_eq!(
        install_in(Some(&cli), "evil/repo", "dev-kit", &[], false, true).await,
        Err(UNKNOWN_TARGET.to_string())
    );
    assert_eq!(
        install_in(Some(&cli), "phr-foundry", "x; y", &[], false, true).await,
        Err(UNKNOWN_TARGET.to_string())
    );
    assert_eq!(
        uninstall_in(Some(&cli), "phr-foundry", "x; y", false, true).await,
        Err(UNKNOWN_TARGET.to_string())
    );
    assert!(fake.calls().is_empty());
}

#[cfg(windows)]
#[tokio::test]
async fn busy_while_claimed() {
    let _g = serial::skill_finder();
    let fake = FakeClaude::new();
    let cli = fake.cli();
    let c = try_claim().unwrap();
    assert_eq!(
        install_in(Some(&cli), "phr-foundry", "dev-kit", &[], false, true).await,
        Err(BUSY.to_string())
    );
    assert!(try_claim().is_none());
    drop(c);
    assert!(try_claim().is_some());
    assert!(fake.calls().is_empty());
}

#[tokio::test]
async fn no_cli_refuses_without_running_anything() {
    let _g = serial::skill_finder();
    assert_eq!(
        install_in(None, "phr-foundry", "dev-kit", &[], false, true).await,
        Err(CLAUDE_MISSING.to_string())
    );
    assert!(try_claim().is_some(), "the claim was released");
}

#[cfg(windows)]
#[tokio::test]
async fn too_old_runs_no_write() {
    let _g = serial::skill_finder();
    let fake = FakeClaude::new();
    ready(&fake, "[]", "[]");
    fake.answer("--version", "2.1.220 (Claude Code)", 0);
    let cli = fake.cli();
    assert_eq!(
        install_in(Some(&cli), "phr-foundry", "dev-kit", &[], false, true).await,
        Err(TOO_OLD.to_string())
    );
    assert_eq!(
        uninstall_in(Some(&cli), "phr-foundry", "dev-kit", false, true).await,
        Err(TOO_OLD.to_string())
    );
    assert!(writes(&fake).is_empty(), "{:?}", fake.calls());
}

#[test]
fn plan_profile_skips_installed_absent_and_known() {
    let installed = vec![Installed { id: "org-standards@phr-foundry".into(), enabled: true }];
    let dev_kit = kit_target("dev-kit").unwrap();
    let plan = plan_profile(Profile::Developer, &installed, &[], &["dba-kit".to_string()]);
    assert_eq!(plan.add, vec![PHR_FOUNDRY]);
    assert_eq!(plan.install, vec![dev_kit.clone()]);

    let known = vec!["phr-foundry".to_string()];
    let plan = plan_profile(Profile::Developer, &installed, &known, &["dba-kit".to_string()]);
    assert!(plan.add.is_empty());
    assert_eq!(plan.install, vec![dev_kit]);

    let plan = plan_profile(Profile::Qa, &installed, &[], &[]);
    assert!(plan.add.is_empty() && plan.install.is_empty());
}

#[cfg(windows)]
#[tokio::test]
async fn known_marketplace_is_not_added_again() {
    let _g = serial::skill_finder();
    let fake = FakeClaude::new();
    ready(&fake, "[]", FOUNDRY_KNOWN);
    fake.answer("install", "{\"outcome\":\"ok\"}", 0);
    let cli = fake.cli();
    let out = install_in(Some(&cli), "phr-foundry", "ba-kit", &[], false, true).await.unwrap();
    assert!(out.ok && !out.needs_terminal);
    assert_eq!(writes(&fake), ["plugin install ba-kit@phr-foundry --scope user --json"]);
}

#[cfg(windows)]
#[tokio::test]
async fn an_installed_target_runs_no_install() {
    let _g = serial::skill_finder();
    let fake = FakeClaude::new();
    ready(
        &fake,
        r#"[{"id":"ba-kit@phr-foundry","scope":"user","enabled":true}]"#,
        FOUNDRY_KNOWN,
    );
    let cli = fake.cli();
    let out = install_in(Some(&cli), "phr-foundry", "ba-kit", &[], false, true).await.unwrap();
    assert!(out.ok);
    assert_eq!(out.message, v2_lib::skill_finder::added("ba-kit"));
    assert!(writes(&fake).is_empty(), "{:?}", fake.calls());
}

#[cfg(windows)]
#[tokio::test]
async fn the_official_marketplace_is_added_when_missing() {
    let _g = serial::skill_finder();
    let fake = FakeClaude::new();
    ready(&fake, "[]", "[]");
    fake.answer("install", "{\"outcome\":\"ok\"}", 0);
    fake.answer("marketplace-add", "{\"outcome\":\"ok\"}", 0);
    let cli = fake.cli();
    let out = install_in(Some(&cli), "claude-plugins-official", "superpowers", &[], false, true)
        .await
        .unwrap();
    assert!(out.ok);
    assert_eq!(
        writes(&fake),
        [
            "plugin marketplace add anthropics/claude-plugins-official --scope user --json",
            "plugin install superpowers@claude-plugins-official --scope user --json",
        ]
    );
}

#[cfg(windows)]
#[tokio::test]
async fn add_recommended_goes_on_after_one_kit_fails() {
    let _g = serial::skill_finder();
    let fake = FakeClaude::new();
    ready(&fake, "[]", "[]");
    fake.answer("marketplace-add", "{\"outcome\":\"ok\"}", 0);
    fake.answer("install", "{\"outcome\":\"ok\"}", 0);
    fake.answer("install-dev-kit@phr-foundry", "{\"outcome\":\"failed\",\"message\":\"x\"}", 1);
    let cli = fake.cli();
    let outs = install_profile_in(Some(&cli), Profile::Developer, &[], false, true).await.unwrap();
    let plugins: Vec<&str> = outs.iter().map(|o| o.plugin.as_str()).collect();
    assert_eq!(plugins, ["org-standards", "dev-kit", "dba-kit"]);
    assert_eq!(outs.iter().map(|o| o.ok).collect::<Vec<_>>(), [true, false, true]);
    assert_eq!(outs[1].message, add_failed("dev-kit"));
    let w = writes(&fake);
    assert_eq!(w.iter().filter(|c| c.starts_with("plugin marketplace add")).count(), 1);
    assert!(w[0].starts_with("plugin marketplace add"), "{w:?}");
    assert_eq!(w.len(), 4);
}

#[cfg(windows)]
#[tokio::test]
async fn a_failed_marketplace_fails_only_its_kits() {
    let _g = serial::skill_finder();
    let fake = FakeClaude::new();
    ready(&fake, "[]", "[]");
    fake.answer("marketplace-add", "{\"outcome\":\"failed\"}", 1);
    let cli = fake.cli();
    let outs = install_profile_in(Some(&cli), Profile::Developer, &[], false, true).await.unwrap();
    assert_eq!(outs.len(), 3);
    for o in &outs {
        assert!(!o.ok);
        assert_eq!(o.message, marketplace_failed("hsenidBiz/phr-foundry", &o.plugin));
    }
    assert!(!writes(&fake).iter().any(|c| c.starts_with("plugin install")), "{:?}", fake.calls());
}

#[cfg(windows)]
#[tokio::test]
async fn a_command_source_plugin_comes_back_with_its_terminal_command() {
    let _g = serial::skill_finder();
    let fake = FakeClaude::new();
    ready(&fake, "[]", FOUNDRY_KNOWN);
    fake.answer("install-dev-kit@phr-foundry", "Run this command now? [y/N]", 1);
    let cli = fake.cli();
    let out = install_in(Some(&cli), "phr-foundry", "dev-kit", &[], false, true).await.unwrap();
    assert!(!out.ok);
    assert_eq!(
        out.terminal_command.as_deref(),
        Some("claude plugin install dev-kit@phr-foundry --scope user")
    );
    assert_eq!(out.message, needs_terminal("dev-kit"));
    assert!(out.needs_terminal);
}

#[cfg(windows)]
#[tokio::test]
async fn a_too_old_desktop_copy_says_to_update_claude_desktop() {
    let _g = serial::skill_finder();
    let fake = FakeClaude::new();
    ready(&fake, "[]", "[]");
    fake.answer("--version", "2.1.220 (Claude Code)", 0);
    let cli = fake.cli().from_desktop();
    assert_eq!(
        install_in(Some(&cli), "phr-foundry", "dev-kit", &[], false, true).await,
        Err(TOO_OLD_DESKTOP.to_string())
    );
    assert_eq!(TOO_OLD_DESKTOP, "Update Claude Desktop to add skills from here.");
    assert!(writes(&fake).is_empty(), "{:?}", fake.calls());
}

#[cfg(windows)]
#[tokio::test]
async fn desktops_copy_gives_no_command_to_copy() {
    let _g = serial::skill_finder();
    let fake = FakeClaude::new();
    ready(&fake, "[]", FOUNDRY_KNOWN);
    fake.answer("install-dev-kit@phr-foundry", "Run this command now? [y/N]", 1);
    let cli = fake.cli().from_desktop();
    let out = install_in(Some(&cli), "phr-foundry", "dev-kit", &[], false, true).await.unwrap();
    assert!(!out.ok);
    assert_eq!(out.terminal_command, None);
    assert!(out.needs_terminal, "the screen still opens its details");
    assert_eq!(out.message, needs_terminal_desktop("dev-kit"));
    assert_eq!(
        out.message,
        "dev-kit runs its own install command, so it can only be added from Claude Code in a terminal."
    );
}

#[test]
fn the_missing_sentence_names_both_apps() {
    assert_eq!(
        CLAUDE_MISSING,
        "Neither Claude Code nor Claude Desktop was found on this computer. Install either one, then choose Refresh."
    );
}
