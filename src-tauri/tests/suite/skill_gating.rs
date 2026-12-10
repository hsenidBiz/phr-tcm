//! The skill tools and `/skills/` routes are hidden and refused unless Experimental features are on
//! and Basic mode is off: in the app's tool list, the proxy's policy and the bridge.

use std::collections::BTreeSet;
use v2_lib::ai_bridge::{asking_guard_for, experimental_guard_for, route, smells_like_a_write, BridgeContext, EXPERIMENTAL_OFF};
use v2_lib::ai_tools::{with_experimental, with_experimental_asking, EXPERIMENTAL_TOOLS};
use v2_lib::skills::ask::{asking_offered, not_yet, ASKING_TOOLS, SCREEN_READY};
use v2_lib::mcp::{refusal_text_asking, refusal_text_for, tool_policy_from, tools_reply_or_saved_simple, EXPERIMENTAL_OFF_TAIL};

fn assert_all_off(off: &[String], shown: &str) {
    for t in EXPERIMENTAL_TOOLS {
        assert!(off.iter().any(|o| o == t), "{t} offered: {shown}");
    }
}

#[test]
fn every_skill_tool_is_off_unless_the_answer_says_experimental() {
    let saved = tools_reply_or_saved_simple(Err("down".into()), Some((v2_lib::modules::Module::ALL.into_iter().collect(), false)), false);
    let replies: Vec<Result<(u16, String), String>> = vec![
        Ok((200, r#"{"disabled":[],"modules":[],"experimental":false}"#.into())),
        Ok((200, r#"{"disabled":[]}"#.into())),
        Ok((200, r#"{"disabled":[],"modules":[],"experimental":"true"}"#.into())),
        Ok((503, String::new())),
        Err("connection refused".into()),
        saved,
    ];
    for reply in replies {
        let shown = format!("{reply:?}");
        let (off, _) = tool_policy_from(reply);
        assert_all_off(&off, &shown);
    }
    let (off, _) = tool_policy_from(Ok((200, r#"{"disabled":[],"modules":[],"experimental":true,"asking":true}"#.into())));
    for t in EXPERIMENTAL_TOOLS {
        assert!(!off.iter().any(|o| o == t), "{t} off with experimental and asking true: {off:?}");
    }
    // The two tools that wait for a screen's answer need the app's explicit `asking: true` as well.
    for reply in [
        r#"{"disabled":[],"modules":[],"experimental":true}"#,
        r#"{"disabled":[],"modules":[],"experimental":true,"asking":false}"#,
        r#"{"disabled":[],"modules":[],"experimental":true,"asking":"true"}"#,
    ] {
        let (off, _) = tool_policy_from(Ok((200, reply.into())));
        for t in EXPERIMENTAL_TOOLS {
            assert_eq!(off.iter().any(|o| o == t), ASKING_TOOLS.contains(t), "{t}: {reply}");
        }
    }
    // Asking without Experimental offers nothing.
    let (off, _) = tool_policy_from(Ok((200, r#"{"disabled":[],"modules":[],"experimental":false,"asking":true}"#.into())));
    assert_all_off(&off, "asking alone");
}

fn listed_names(answer: &str) -> Vec<String> {
    let body = answer.to_string();
    let call = move |_: &str, _: &str, _: &str| Ok::<(u16, String), String>((200, body.clone()));
    let resp = v2_lib::mcp::handle_message(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#, "1.0.0", &call).unwrap();
    let v: serde_json::Value = serde_json::from_str(&resp).unwrap();
    v["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect()
}

#[test]
fn the_list_hides_them() {
    let all = r#"["db_access","writing_style","auto_run","api_templates","playwright","crystal_reports","seeder"]"#;
    let off = listed_names(&format!(r#"{{"disabled":[],"modules":{all},"experimental":false}}"#));
    for t in EXPERIMENTAL_TOOLS {
        assert!(!off.iter().any(|n| n == t), "{t} listed: {off:?}");
    }
    let on = listed_names(&format!(r#"{{"disabled":[],"modules":{all},"experimental":true,"asking":true}}"#));
    assert!(on.len() >= off.len(), "turning it on never removes a tool");
    for t in EXPERIMENTAL_TOOLS {
        assert!(on.iter().any(|n| n == t), "{t} not listed with experimental on: {on:?}");
    }
    // No screen to answer: the tools that ask the person stay out of the list.
    let no_screen = listed_names(&format!(r#"{{"disabled":[],"modules":{all},"experimental":true}}"#));
    for t in EXPERIMENTAL_TOOLS {
        assert_eq!(no_screen.iter().any(|n| n == t), !ASKING_TOOLS.contains(t), "{t}: {no_screen:?}");
    }
}

#[test]
fn call_refused_with_the_sentence() {
    assert_eq!(
        refusal_text_for("skill_publish", &BTreeSet::new(), false),
        format!("The `skill_publish` tool is not available: {EXPERIMENTAL_OFF_TAIL}")
    );
}

#[test]
fn an_asking_tool_with_no_screen_gets_the_later_sentence() {
    let sentence = "The `ask_user` tool arrives with the Test Case Generator screen in a later update.";
    assert_eq!(not_yet("ask_user"), sentence);
    assert!(!sentence.contains("http"));
    for t in ASKING_TOOLS {
        assert_eq!(refusal_text_asking(t, &BTreeSet::new(), false, true), not_yet(t));
        // Experimental itself being off keeps its own sentence.
        assert_eq!(refusal_text_asking(t, &BTreeSet::new(), false, false), refusal_text_for(t, &BTreeSet::new(), false));
    }
    // Another skill tool is never given the "later" sentence.
    assert_eq!(
        refusal_text_asking("skill_setup", &BTreeSet::new(), false, true),
        refusal_text_for("skill_setup", &BTreeSet::new(), false)
    );
}

#[test]
fn the_asking_routes_wait_for_a_screen() {
    for (path, tool) in [("/skills/ask", "ask_user"), ("/skills/publish", "skill_publish")] {
        assert_eq!(asking_guard_for(path, false), Some((404, not_yet(tool))), "{path}");
        assert_eq!(asking_guard_for(path, true), None, "{path}");
    }
    for path in ["/skills/setup", "/skills/upload", "/skills/get", "/wiki-page"] {
        assert_eq!(asking_guard_for(path, false), None, "{path}");
    }
}

#[test]
fn the_asking_tools_are_offered_only_with_experimental_and_a_screen() {
    for (experimental, screen, want) in [(false, false, false), (true, false, false), (false, true, false), (true, true, true)] {
        assert_eq!(asking_offered(experimental, screen), want, "experimental {experimental}, screen {screen}");
    }
}

/// The Test Case Generator screen answers questions, so the asking tools, their slash command and their allow rules are on.
#[test]
fn the_screen_is_ready_in_this_build() {
    assert!(std::hint::black_box(SCREEN_READY));
}

#[tokio::test]
async fn the_ask_and_publish_routes_pass_the_guard_once_a_screen_can_answer() {
    let _g = crate::serial::app_settings();
    let d = tempfile::tempdir().unwrap();
    let _restore = Restore;
    v2_lib::app_settings::init(d.path().to_path_buf());
    v2_lib::app_settings::update(|s| {
        s.experimental = true;
        s.app_simple_mode = Some(false);
    })
    .unwrap();
    let ctx = BridgeContext::default();
    // The ask body is invalid on purpose (`kind`), so the route answers at once and never waits for a person.
    let got = route(&ctx, None, "POST", "/skills/ask", r#"{"kind":"other","title":"t"}"#, "1").await;
    assert_ne!(got, (404, not_yet("ask_user")));
    assert_ne!(got.1, EXPERIMENTAL_OFF);
    let got = route(&ctx, None, "POST", "/skills/publish", "{}", "1").await;
    assert_ne!(got, (404, not_yet("skill_publish")));
    // The rest of the skill routes are answered.
    let got = route(&ctx, None, "GET", "/skills/status?feature=x", "", "1").await;
    assert_ne!(got.1, v2_lib::ai_bridge::EXPERIMENTAL_OFF);
}

#[test]
fn guard() {
    assert_eq!(experimental_guard_for("/skills/setup", false), Some((404, EXPERIMENTAL_OFF.to_string())));
    assert_eq!(experimental_guard_for("/skills/setup", true), None);
    assert_eq!(experimental_guard_for("/wiki-page", false), None);
}

#[tokio::test]
async fn route_refuses_while_off() {
    let _g = crate::serial::app_settings();
    assert!(!v2_lib::experimental::tools_offered(), "experimental is off by default");
    let got = route(&BridgeContext::default(), None, "POST", "/skills/publish", "{}", "1").await;
    assert_eq!(got, (404, EXPERIMENTAL_OFF.to_string()));
}

/// Puts both switches back when the test ends, passed or not.
struct Restore;

impl Drop for Restore {
    fn drop(&mut self) {
        let _ = v2_lib::app_settings::update(|s| {
            s.experimental = false;
            s.app_simple_mode = None;
        });
    }
}

#[tokio::test]
async fn tools_answer_says_experimental() {
    let _g = crate::serial::app_settings();
    let d = tempfile::tempdir().unwrap();
    // Declared after `d`, so it drops first and its save still has a folder.
    let _restore = Restore;
    v2_lib::app_settings::init(d.path().to_path_buf());
    v2_lib::app_settings::update(|s| {
        s.experimental = true;
        s.app_simple_mode = Some(false);
    })
    .unwrap();
    let ctx = BridgeContext::default();
    let said = |body: String| serde_json::from_str::<serde_json::Value>(&body).unwrap()["experimental"].clone();
    let (status, body) = route(&ctx, None, "GET", "/tools", "", "1").await;
    assert_eq!(status, 200);
    assert_eq!(said(body.clone()), serde_json::json!(true));
    let asking = serde_json::from_str::<serde_json::Value>(&body).unwrap()["asking"].clone();
    assert_eq!(asking, serde_json::json!(true), "the Test Case Generator screen answers questions");
    v2_lib::app_settings::update(|s| s.app_simple_mode = Some(true)).unwrap();
    let (_, body) = route(&ctx, None, "GET", "/tools", "", "1").await;
    let asking = serde_json::from_str::<serde_json::Value>(&body).unwrap()["asking"].clone();
    assert_eq!(said(body), serde_json::json!(false), "Basic mode hides them");
    assert_eq!(asking, serde_json::json!(false), "Basic mode hides the asking tools too");
}

#[test]
fn no_skill_route_smells_like_a_write() {
    for p in [
        "/skills/get",
        "/skills/setup",
        "/skills/status",
        "/skills/draw-journeys",
        "/skills/draw-test-design",
        "/skills/publish",
        "/skills/upload",
        "/skills/ask",
        "/skills/sources",
        "/skills/names",
        "/skills/pairwise",
        "/skills/page-define",
        "/skills/pages",
        "/skills/page-forget",
    ] {
        assert!(!smells_like_a_write("POST", p), "{p}");
        assert!(!smells_like_a_write("GET", p), "{p}");
    }
}

#[test]
fn with_experimental_no_dupes() {
    let off = with_experimental(vec!["get_skill".into(), "x".into()], false);
    assert_eq!(off.iter().filter(|o| *o == "get_skill").count(), 1);
    assert!(off.contains(&"x".to_string()));
    assert_all_off(&off, "appended");
    assert_eq!(with_experimental_asking(vec!["x".into()], true, true), vec!["x".to_string()]);
    // Offered, but no screen: only the tools that ask the person are added.
    let no_screen = with_experimental_asking(vec!["x".into()], true, false);
    assert_eq!(no_screen, vec!["x".to_string(), "skill_publish".to_string(), "ask_user".to_string()]);
    // The production answer follows SCREEN_READY.
    assert_eq!(with_experimental(vec!["x".into()], true), with_experimental_asking(vec!["x".into()], true, SCREEN_READY));
}

/// The webview's copy of the asking-tools rule is the Rust one: the flag and the two names.
#[test]
fn the_webviews_asking_rule_is_the_rust_one() {
    let ts = include_str!("../../../src/lib/mcpTools.ts");
    assert!(ts.contains(&format!("export const SCREEN_READY = {SCREEN_READY};")), "SCREEN_READY differs from skills/ask.rs");
    let line = ts.lines().find(|l| l.starts_with("export const ASKING_TOOLS")).unwrap();
    for t in ASKING_TOOLS {
        assert!(line.contains(&format!("\"{t}\"")), "{t} missing from the webview's ASKING_TOOLS: {line}");
    }
    assert_eq!(line.matches('"').count(), ASKING_TOOLS.len() * 2, "{line}");
}
