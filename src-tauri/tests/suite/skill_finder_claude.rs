use v2_lib::skill_finder::catalogue::{kit_target, PHR_FOUNDRY};
use v2_lib::skill_finder::claude_plugins::{
    cap_log, json_array, last_json_object, meets_floor, parse_version, probe, read_action, Action,
};
use v2_lib::skill_finder::ClaudeState;

#[cfg(windows)]
use crate::fake_claude::FakeClaude;
#[cfg(windows)]
use std::time::Duration;
#[cfg(windows)]
use v2_lib::skill_finder::claude_plugins::Installed;

#[test]
fn the_where_filter_keeps_runnable_files() {
    use std::path::PathBuf;
    use v2_lib::claude_cli::pick_from_where;
    assert_eq!(
        pick_from_where("C:\\a\\claude\r\nC:\\a\\claude.cmd\r\n"),
        Some(PathBuf::from("C:\\a\\claude.cmd"))
    );
    assert_eq!(pick_from_where(""), None);
}

#[test]
fn versions_and_the_floor() {
    let v = |s: &str| parse_version(s).unwrap();
    assert!(!meets_floor(&v("2.1.220 (Claude Code)")));
    assert!(meets_floor(&v("2.1.287 (Claude Code)")));
    assert!(meets_floor(&v("2.2.0")));
    assert!(parse_version("command not found").is_none());
}

#[test]
fn noise_before_the_answer_is_ignored() {
    let ok = "Update available\n{\"command\":\"plugin install\",\"outcome\":\"ok\",\"message\":\"already installed\"}\n";
    assert_eq!(read_action(true, ok, ""), Action::Done);
    let trailing = "{\"outcome\":\"ok\"}\nsome text\n";
    assert_eq!(read_action(false, trailing, ""), Action::Failed);
    let goal = "{\"outcome\":\"failed\",\"failureCode\":\"already_in_goal_state\"}";
    assert_eq!(read_action(false, goal, ""), Action::Done);
    assert!(last_json_object("a\n{\"x\":1}\n").is_some());
    let arr = json_array("warning\n[\n {\"id\":\"a@b\",\"scope\":\"user\"}\n]").unwrap();
    assert_eq!(arr.len(), 1);
}

#[test]
fn the_command_refusal_needs_a_terminal() {
    assert_eq!(read_action(false, "", "Run this command now? [y/N]"), Action::NeedsTerminal);
    assert_eq!(
        read_action(false, "{\"outcome\":\"failed\",\"message\":\"use --accept-command <sha256>\"}", ""),
        Action::NeedsTerminal
    );
}

#[test]
fn a_shown_command_refusal_needs_a_terminal() {
    let shown = "{\"command\":\"install\",\"outcome\":\"failed\",\"message\":\"The command was only displayed\",\"shownCommand\":{\"command\":\"npx foo\",\"plugin\":\"x\",\"sha256\":\"abc\"}}";
    assert_eq!(read_action(false, shown, ""), Action::NeedsTerminal);
}

#[test]
fn a_failure_without_shown_command_is_a_plain_failure() {
    let plain = "{\"command\":\"install\",\"outcome\":\"failed\",\"message\":\"boom\"}";
    assert_eq!(read_action(false, plain, ""), Action::Failed);
}

#[test]
fn ok_wins_over_shown_command() {
    let ok = "{\"command\":\"install\",\"outcome\":\"ok\",\"shownCommand\":{\"command\":\"npx foo\",\"sha256\":\"abc\"}}";
    assert_eq!(read_action(true, ok, ""), Action::Done);
}

#[tokio::test]
async fn probe_without_a_cli_is_missing() {
    let p = probe(None).await;
    assert_eq!(p.state, ClaudeState::Missing);
    assert!(p.installed.is_empty());
    assert!(p.marketplaces.is_empty());
}

#[cfg(windows)]
#[tokio::test]
async fn lists_read_user_scope_only() {
    let fake = FakeClaude::new();
    fake.answer(
        "list",
        r#"[{"id":"superpowers@claude-plugins-official","scope":"user","enabled":true},
{"id":"dev-kit@phr-foundry","scope":"project","enabled":true},
{"id":"ba-kit@phr-foundry","scope":"user","enabled":false}]"#,
        0,
    );
    fake.answer(
        "marketplace-list",
        r#"[{"name":"phr-foundry","source":"github"},{"name":"claude-plugins-official"}]"#,
        0,
    );
    let cli = fake.cli();
    assert_eq!(
        cli.installed().await.unwrap(),
        vec![
            Installed { id: "superpowers@claude-plugins-official".into(), enabled: true },
            Installed { id: "ba-kit@phr-foundry".into(), enabled: false },
        ]
    );
    assert_eq!(cli.marketplaces().await.unwrap(), vec!["phr-foundry", "claude-plugins-official"]);
}

#[cfg(windows)]
#[tokio::test]
async fn install_passes_catalogue_arguments_and_never_auto_accepts() {
    let fake = FakeClaude::new();
    fake.answer("install", "{\"outcome\":\"ok\"}", 0);
    fake.answer("marketplace-add", "{\"outcome\":\"ok\"}", 0);
    let cli = fake.cli();
    assert_eq!(cli.install(&kit_target("dev-kit").unwrap()).await, Action::Done);
    assert_eq!(cli.add_marketplace(PHR_FOUNDRY).await, Action::Done);
    let calls = fake.calls();
    assert_eq!(
        calls,
        [
            "plugin install dev-kit@phr-foundry --scope user --json",
            "plugin marketplace add hsenidBiz/phr-foundry --scope user --json",
        ]
    );
    for c in &calls {
        for bad in ["-y", "--yes", "accept", "prune"] {
            assert!(!c.split_whitespace().any(|w| w == bad) && !c.contains(bad), "{c} has {bad}");
        }
    }
}

#[cfg(windows)]
#[tokio::test]
async fn a_failed_exit_is_failed() {
    let fake = FakeClaude::new();
    fake.answer(
        "uninstall",
        r#"{"outcome":"failed","failureCode":"settings_still_on","message":"x"}"#,
        1,
    );
    assert_eq!(fake.cli().uninstall(&kit_target("dev-kit").unwrap()).await, Action::Failed);
}

#[cfg(windows)]
#[tokio::test]
async fn a_hung_claude_times_out() {
    let fake = FakeClaude::new();
    fake.hang("install");
    let cli = fake.cli().with_timeouts(Duration::from_secs(1), Duration::from_secs(1));
    assert_eq!(cli.install(&kit_target("dev-kit").unwrap()).await, Action::TimedOut);
}

#[cfg(windows)]
#[tokio::test]
async fn probe_states() {
    let fake = FakeClaude::new();
    fake.answer("--version", "2.1.220 (Claude Code)", 0);
    let p = probe(Some(&fake.cli())).await;
    assert_eq!(p.state, ClaudeState::TooOld { version: "2.1.220".into(), desktop: false });

    let fake = FakeClaude::new();
    fake.answer("--version", "2.1.290 (Claude Code)", 0);
    fake.answer("list", "[]", 0);
    fake.answer("marketplace-list", "[]", 0);
    let p = probe(Some(&fake.cli())).await;
    assert_eq!(p.state, ClaudeState::Ready { version: "2.1.290".into(), desktop: false });

    let fake = FakeClaude::new();
    fake.answer("--version", "2.1.290 (Claude Code)", 0);
    fake.answer("list", "not json", 1);
    fake.answer("marketplace-list", "[]", 0);
    let p = probe(Some(&fake.cli())).await;
    assert_eq!(p.state, ClaudeState::Unreadable);
}

#[cfg(windows)]
#[tokio::test]
async fn probe_says_when_the_copy_is_desktops() {
    let fake = FakeClaude::new();
    fake.answer("--version", "2.1.358 (Claude Code)", 0);
    fake.answer("list", "[]", 0);
    fake.answer("marketplace-list", "[]", 0);
    let p = probe(Some(&fake.cli().from_desktop())).await;
    assert_eq!(p.state, ClaudeState::Ready { version: "2.1.358".into(), desktop: true });

    fake.answer("--version", "2.1.220 (Claude Code)", 0);
    let p = probe(Some(&fake.cli().from_desktop())).await;
    assert_eq!(p.state, ClaudeState::TooOld { version: "2.1.220".into(), desktop: true });
}

#[test]
fn logged_output_is_capped_on_a_char_boundary() {
    assert_eq!(cap_log("  short  "), "short");
    let long = "\u{e9}".repeat(5000);
    let cut = cap_log(&long);
    assert!(cut.starts_with(&"\u{e9}".repeat(2000)));
    assert!(cut.ends_with("(cut)"));
    assert_eq!(cut.chars().count(), 2000 + "... (cut)".chars().count());
}
