//! The skill tools and `/skills/` routes are hidden and refused unless Experimental features are on
//! and Basic mode is off: in the app's tool list, the proxy's policy and the bridge.

use std::collections::BTreeSet;
use v2_lib::ai_bridge::{experimental_guard_for, route, smells_like_a_write, BridgeContext, EXPERIMENTAL_OFF};
use v2_lib::ai_tools::{with_experimental, EXPERIMENTAL_TOOLS};
use v2_lib::mcp::{refusal_text_for, tool_policy_from, tools_reply_or_saved_simple, EXPERIMENTAL_OFF_TAIL};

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
    let (off, _) = tool_policy_from(Ok((200, r#"{"disabled":[],"modules":[],"experimental":true}"#.into())));
    for t in EXPERIMENTAL_TOOLS {
        assert!(!off.iter().any(|o| o == t), "{t} off with experimental true: {off:?}");
    }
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
    let on = listed_names(&format!(r#"{{"disabled":[],"modules":{all},"experimental":true}}"#));
    assert!(on.len() >= off.len(), "turning it on never removes a tool");
    for t in EXPERIMENTAL_TOOLS {
        assert!(on.iter().any(|n| n == t), "{t} not listed with experimental on: {on:?}");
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
    assert_eq!(said(body), serde_json::json!(true));
    v2_lib::app_settings::update(|s| s.app_simple_mode = Some(true)).unwrap();
    let (_, body) = route(&ctx, None, "GET", "/tools", "", "1").await;
    assert_eq!(said(body), serde_json::json!(false), "Basic mode hides them");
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
        "/skills/pairwise",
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
    assert_eq!(with_experimental(vec!["x".into()], true), vec!["x".to_string()]);
}
