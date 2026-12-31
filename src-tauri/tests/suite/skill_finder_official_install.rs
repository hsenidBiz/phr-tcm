//! Adding and removing a plugin from Anthropic's list. The name is the one
//! thing that did not come from TCM, so these pin what gets through.

use v2_lib::cache::{self, keys};
use v2_lib::dev_identity::AI_TOOLS_REFUSED;
use v2_lib::experimental::NOT_ON;
use v2_lib::skill_finder::install::{listed_for, plan_profile};
use v2_lib::skill_finder::official::{OfficialPlugin, OFFICIAL_NOTE};
use v2_lib::skill_finder::{Profile, ALL_PROFILES, BUSY, UNKNOWN_TARGET};
use v2_lib::skills::source::GithubFoundry;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::serial;

#[cfg(windows)]
use crate::fake_claude::FakeClaude;
#[cfg(windows)]
use v2_lib::skill_finder::install::{install_in, try_claim, uninstall_in};

const MARKET: &str = "claude-plugins-official";

fn listed(names: &[&str]) -> Vec<OfficialPlugin> {
    names
        .iter()
        .map(|n| OfficialPlugin {
            name: n.to_string(),
            title: n.to_string(),
            description: String::new(),
            author: None,
            category: None,
            homepage: None,
        })
        .collect()
}

#[cfg(windows)]
fn ready(fake: &FakeClaude, installed: &str) {
    fake.answer("--version", "2.1.290 (Claude Code)", 0);
    fake.answer("list", installed, 0);
    fake.answer("marketplace-list", r#"[{"name":"claude-plugins-official"}]"#, 0);
}

#[cfg(windows)]
fn writes(fake: &FakeClaude) -> Vec<String> {
    fake.calls()
        .into_iter()
        .filter(|c| !c.ends_with("list --json") && !c.starts_with("--version"))
        .collect()
}

#[cfg(windows)]
#[tokio::test]
async fn a_listed_plugin_runs_exactly_one_install() {
    let _g = serial::skill_finder();
    let fake = FakeClaude::new();
    ready(&fake, "[]");
    fake.answer("install", "{\"outcome\":\"ok\"}", 0);
    let cli = fake.cli();
    let out = install_in(Some(&cli), MARKET, "acme-docs", &listed(&["acme-docs"]), false, true)
        .await
        .unwrap();
    assert!(out.ok);
    assert_eq!((out.plugin.as_str(), out.marketplace.as_str()), ("acme-docs", MARKET));
    assert_eq!(writes(&fake), ["plugin install acme-docs@claude-plugins-official --scope user --json"]);
}

#[cfg(windows)]
#[tokio::test]
async fn what_is_not_in_rusts_list_is_refused() {
    let _g = serial::skill_finder();
    let fake = FakeClaude::new();
    ready(&fake, "[]");
    let cli = fake.cli();
    // A list holding names that would never have been parsed changes nothing.
    let list = listed(&["acme-docs", "-y", "--accept-command", "a b", "x&calc"]);
    for (marketplace, plugin) in [
        (MARKET, "not-listed"),
        (MARKET, "-y"),
        (MARKET, "--accept-command"),
        (MARKET, "a b"),
        (MARKET, "x&calc"),
        ("phr-foundry", "acme-docs"),
        ("heydamir", "acme-docs"),
        ("anthropics/claude-plugins-official", "acme-docs"),
    ] {
        assert_eq!(
            install_in(Some(&cli), marketplace, plugin, &list, false, true).await,
            Err(UNKNOWN_TARGET.to_string()),
            "{marketplace} {plugin}"
        );
    }
    assert!(fake.calls().is_empty(), "{:?}", fake.calls());
}

#[cfg(windows)]
#[tokio::test]
async fn the_guards_hold_for_a_listed_plugin() {
    let _g = serial::skill_finder();
    let fake = FakeClaude::new();
    let cli = fake.cli();
    let list = listed(&["acme"]);
    assert_eq!(
        install_in(Some(&cli), MARKET, "acme", &list, true, true).await,
        Err(AI_TOOLS_REFUSED.to_string())
    );
    assert_eq!(
        install_in(Some(&cli), MARKET, "acme", &list, false, false).await,
        Err(NOT_ON.to_string())
    );
    assert_eq!(
        uninstall_in(Some(&cli), MARKET, "acme", true, true).await,
        Err(AI_TOOLS_REFUSED.to_string())
    );
    let claim = try_claim().unwrap();
    assert_eq!(
        install_in(Some(&cli), MARKET, "acme", &list, false, true).await,
        Err(BUSY.to_string())
    );
    assert_eq!(uninstall_in(Some(&cli), MARKET, "acme", false, true).await, Err(BUSY.to_string()));
    drop(claim);
    assert!(fake.calls().is_empty());
}

#[cfg(windows)]
#[tokio::test]
async fn a_plugin_that_wants_a_terminal_gives_its_command() {
    let _g = serial::skill_finder();
    let fake = FakeClaude::new();
    ready(&fake, "[]");
    fake.answer("install-acme@claude-plugins-official", "Run this command now? [y/N]", 1);
    let cli = fake.cli();
    let out = install_in(Some(&cli), MARKET, "acme", &listed(&["acme"]), false, true).await.unwrap();
    assert_eq!(
        out.terminal_command.as_deref(),
        Some("claude plugin install acme@claude-plugins-official --scope user")
    );
}

#[cfg(windows)]
#[tokio::test]
async fn remove_needs_it_installed_for_the_user() {
    let _g = serial::skill_finder();
    let fake = FakeClaude::new();
    ready(
        &fake,
        r#"[{"id":"acme@claude-plugins-official","scope":"user"},
{"id":"team@claude-plugins-official","scope":"project"},
{"id":"other@heydamir","scope":"user"}]"#,
    );
    fake.answer("uninstall", "{\"outcome\":\"ok\"}", 0);
    let cli = fake.cli();
    for plugin in ["team", "other", "absent", "-y"] {
        assert_eq!(
            uninstall_in(Some(&cli), MARKET, plugin, false, true).await,
            Err(UNKNOWN_TARGET.to_string()),
            "{plugin}"
        );
    }
    assert!(writes(&fake).is_empty(), "{:?}", fake.calls());
    let out = uninstall_in(Some(&cli), MARKET, "acme", false, true).await.unwrap();
    assert!(out.ok);
    assert_eq!(writes(&fake), ["plugin uninstall acme@claude-plugins-official --scope user --json"]);
}

#[test]
fn add_all_recommended_never_holds_one_from_anthropics_list() {
    for p in ALL_PROFILES {
        for t in plan_profile(p, &[], &[], &[]).install {
            assert_eq!(t.marketplace.name, "phr-foundry", "{t:?}");
        }
    }
    assert!(!plan_profile(Profile::Developer, &[], &[], &[]).install.is_empty());
}

#[tokio::test]
async fn rust_reads_the_list_itself_only_when_the_name_could_be_in_it() {
    let _g = serial::skill_finder();
    cache::forget(&keys::skill_finder_official());
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/raw/anthropics/claude-plugins-official/main/.claude-plugin/marketplace.json"))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"plugins":[{"name":"acme"}]}"#))
        .expect(1)
        .mount(&server)
        .await;
    let src = GithubFoundry::loopback(server.address().port());
    for (marketplace, plugin) in [(MARKET, "superpowers"), (MARKET, "-y"), ("heydamir", "acme")] {
        assert_eq!(listed_for(&src, marketplace, plugin).await, Ok(vec![]), "{marketplace} {plugin}");
    }
    assert_eq!(listed_for(&src, MARKET, "acme").await, Ok(listed(&["acme"])));
    assert_eq!(listed_for(&src, MARKET, "acme").await.unwrap().len(), 1, "the session copy");
    drop(server);
    cache::forget(&keys::skill_finder_official());

    let server = MockServer::start().await;
    let src = GithubFoundry::loopback(server.address().port());
    assert_eq!(listed_for(&src, MARKET, "acme").await, Err(OFFICIAL_NOTE.to_string()));
}
