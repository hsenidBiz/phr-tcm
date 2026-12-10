//! The skill tools and `/skills/` routes are offered only to a connector started inside a switched-on
//! skill folder: the guard, the `/tools` answer, the proxy's refusal and the listener that reads the header.

use std::collections::BTreeSet;
use std::sync::Arc;

use v2_lib::ai_bridge::{fold_skill_folder, route_in_folder, skill_folder_guard_for, BridgeContext};
use v2_lib::ai_tools::EXPERIMENTAL_TOOLS;
use v2_lib::autorun::agents::Caller;
use v2_lib::mcp::{
    refusal_text_asking, refusal_text_for, refusal_text_skill, skill_folder_only_in, tool_policy_from, with_folder_only,
    with_no_identity,
};
use v2_lib::skill_folders::{SkillFolder, NOT_A_SKILL_FOLDER};

/// Puts the settings this module changes back, even when a test fails.
struct Restore;

impl Drop for Restore {
    fn drop(&mut self) {
        let _ = v2_lib::app_settings::update(|s| {
            s.experimental = false;
            s.app_simple_mode = None;
            s.skill_folders = Vec::new();
        });
    }
}

#[test]
fn skill_routes_are_refused_outside_a_skill_folder_only_while_offered() {
    assert_eq!(skill_folder_guard_for("/skills/get", true, false), Some((404, NOT_A_SKILL_FOLDER.to_string())));
    assert_eq!(skill_folder_guard_for("/skills/page-define", true, false), Some((404, NOT_A_SKILL_FOLDER.to_string())));
    assert_eq!(skill_folder_guard_for("/skills/pages", true, false), Some((404, NOT_A_SKILL_FOLDER.to_string())));
    assert_eq!(skill_folder_guard_for("/skills/page-forget", true, false), Some((404, NOT_A_SKILL_FOLDER.to_string())));
    assert_eq!(skill_folder_guard_for("/skills/get", true, true), None);
    assert_eq!(skill_folder_guard_for("/skills/get", false, false), None, "Experimental's own sentence answers");
    assert_eq!(skill_folder_guard_for("/wiki-page", true, false), None);
}

#[test]
fn the_tools_answer_offers_the_skill_tools_only_inside() {
    let on = (200, r#"{"disabled":[],"modules":[],"experimental":true,"asking":true}"#.to_string());
    let (s, body) = fold_skill_folder(false, "GET", "/tools", on.clone());
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!((s, v["experimental"].clone(), v["skill_folder_only"].clone()), (200, false.into(), true.into()));
    let (off, _) = tool_policy_from(Ok((s, body)));
    for t in EXPERIMENTAL_TOOLS {
        assert!(off.iter().any(|o| o == t), "{t}");
    }
    assert_eq!(fold_skill_folder(true, "GET", "/tools", on.clone()), on);
    let exp_off = (200, r#"{"disabled":[],"experimental":false}"#.to_string());
    assert_eq!(fold_skill_folder(false, "GET", "/tools", exp_off.clone()), exp_off);
    assert_eq!(fold_skill_folder(false, "GET", "/ping", on.clone()), on);
    assert_eq!(fold_skill_folder(false, "GET", "/tools", (503, "x".into())), (503, "x".into()));
}

#[test]
fn the_proxy_words_the_refusal() {
    let folded = Ok((200, r#"{"disabled":[],"modules":[],"experimental":false,"skill_folder_only":true}"#.to_string()));
    assert!(skill_folder_only_in(&folded));
    assert!(!skill_folder_only_in(&Ok((200, r#"{"skill_folder_only":"true"}"#.into()))));
    assert!(!skill_folder_only_in(&Err("down".into())));
    let none = BTreeSet::new();
    assert_eq!(refusal_text_skill("get_skill", &none, false, false, true), NOT_A_SKILL_FOLDER);
    assert_eq!(refusal_text_skill("get_tags", &none, false, false, true), refusal_text_for("get_tags", &none, false));
    assert_eq!(refusal_text_skill("ask_user", &none, false, true, false), refusal_text_asking("ask_user", &none, false, true));
}

#[test]
fn a_cached_call_from_outside_gets_the_sentence() {
    let body = r#"{"disabled":[],"modules":[],"experimental":false,"skill_folder_only":true}"#.to_string();
    let call = move |_: &str, p: &str, _: &str| {
        Ok::<(u16, String), String>(if p == "/tools" { (200, body.clone()) } else { (500, "reached".into()) })
    };
    let resp = v2_lib::mcp::handle_message(
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"get_skill","arguments":{"name":"x"}}}"#,
        "1.0.0",
        &call,
    )
    .unwrap();
    let v: serde_json::Value = serde_json::from_str(&resp).unwrap();
    assert_eq!(v["result"]["isError"], true);
    assert_eq!(v["result"]["content"][0]["text"], NOT_A_SKILL_FOLDER);
}

/// Inside a switched-on skill folder (or below it) the routes answer; elsewhere the sentence does.
#[tokio::test]
async fn route_in_folder_follows_the_saved_list() {
    let _g = crate::serial::app_settings();
    let d = tempfile::tempdir().unwrap();
    // Declared after `d`, so it drops first and its save still has a folder.
    let _restore = Restore;
    v2_lib::app_settings::init(d.path().to_path_buf());
    let folder = d.path().join("proj");
    std::fs::create_dir_all(folder.join("sub")).unwrap();
    v2_lib::app_settings::update(|s| {
        s.experimental = true;
        s.app_simple_mode = Some(false);
        s.skill_folders = vec![SkillFolder { path: folder.to_string_lossy().into(), enabled: true }];
    })
    .unwrap();
    assert!(v2_lib::skill_folders::here(Some(&folder.join("sub").to_string_lossy())));
    assert!(!v2_lib::skill_folders::here(Some(&d.path().to_string_lossy())));
    assert!(!v2_lib::skill_folders::here(None));
    let ctx = BridgeContext::default();
    let outside = route_in_folder(false, &Caller::Default, &ctx, None, "GET", "/skills/status?feature=x", "", "1").await;
    assert_eq!(outside, (404, NOT_A_SKILL_FOLDER.to_string()));
    let inside = route_in_folder(true, &Caller::Default, &ctx, None, "GET", "/skills/status?feature=x", "", "1").await;
    assert_ne!(inside.1, NOT_A_SKILL_FOLDER);
    assert_ne!(inside.1, v2_lib::ai_bridge::EXPERIMENTAL_OFF, "let through, not stopped by Experimental being off");
    let (_, tools) = route_in_folder(false, &Caller::Default, &ctx, None, "GET", "/tools", "", "1").await;
    assert_eq!(serde_json::from_str::<serde_json::Value>(&tools).unwrap()["skill_folder_only"], true);
}

/// The real listener reads the header: the same /tools read answers differently inside and outside.
#[test]
fn the_listener_reads_the_folder_header() {
    let _g = crate::serial::app_settings();
    let d = tempfile::tempdir().unwrap();
    let _restore = Restore;
    v2_lib::app_settings::init(d.path().to_path_buf());
    let proj = d.path().join("proj");
    std::fs::create_dir_all(proj.join("sub")).unwrap();
    v2_lib::app_settings::update(|s| {
        s.experimental = true;
        s.app_simple_mode = Some(false);
        s.skill_folders = vec![SkillFolder { path: proj.to_string_lossy().into(), enabled: true }];
    })
    .unwrap();
    let shared = v2_lib::ai_bridge::BridgeState::new(BridgeContext::default(), "1".into());
    let (port, token) =
        tauri::async_runtime::block_on(v2_lib::ai_bridge::start_listener(Arc::clone(&shared), None, None)).unwrap();
    let tools = |reply: Result<(u16, String), String>| {
        let (status, body) = reply.unwrap();
        assert_eq!(status, 200);
        serde_json::from_str::<serde_json::Value>(&body).unwrap()
    };
    let read = || v2_lib::mcp::send_to_bridge(port, &token, "GET", "/tools", "");
    // A folder inside the switched-on one: offered, and no folder-only flag.
    let inside = tools(with_folder_only(Some(proj.join("sub").to_string_lossy().into_owned()), read));
    assert_eq!(inside["experimental"], true);
    assert!(inside["skill_folder_only"].is_null(), "{inside}");
    // A folder outside every entry: not offered, and the answer says why.
    let outside = tools(with_folder_only(Some(d.path().to_string_lossy().into_owned()), read));
    assert_eq!(outside["experimental"], false);
    assert_eq!(outside["skill_folder_only"], true);
    // No folder at all (nobody, or a connector that named none): not offered either.
    let nobody = tools(with_no_identity(read));
    assert_eq!(nobody["experimental"], false);
    assert_eq!(nobody["skill_folder_only"], true);
    // A skill route is refused outside with the sentence, and let through inside.
    let (status, body) = with_folder_only(Some(d.path().to_string_lossy().into_owned()), || {
        v2_lib::mcp::send_to_bridge(port, &token, "GET", "/skills/status?feature=x", "")
    })
    .unwrap();
    assert_eq!((status, body.as_str()), (404, NOT_A_SKILL_FOLDER));
    let (_, body) = with_folder_only(Some(proj.to_string_lossy().into_owned()), || {
        v2_lib::mcp::send_to_bridge(port, &token, "GET", "/skills/status?feature=x", "")
    })
    .unwrap();
    assert_ne!(body, NOT_A_SKILL_FOLDER);
    assert_ne!(body, v2_lib::ai_bridge::EXPERIMENTAL_OFF, "let through, not stopped by Experimental being off");
}

/// No log line in the skill-folder code carries a folder path, not even through an error text.
#[test]
fn no_skill_folder_log_line_carries_a_path() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for f in ["src/skill_folders.rs", "src/commands/skill_folders.rs", "src/commands/skill_folder_sync.rs"] {
        let text = std::fs::read_to_string(root.join(f)).unwrap();
        for line in text.lines().filter(|l| l.contains("applog::")) {
            for bad in ["{path", "{dir", "{root", "{folder", "display()", "{p}", "{p:"] {
                assert!(!line.contains(bad), "{f}: {line}");
            }
        }
    }
    // The skill-folder lines of the shared files: the sync, the CLI-free registration and the sentences.
    let ai = std::fs::read_to_string(root.join("src/commands/ai_tools.rs")).unwrap();
    let at = ai.find("pub fn register_tools_in_skill_folder(").unwrap();
    let body = &ai[at..at + 1200];
    assert!(!body.lines().any(|l| l.contains("applog::") && l.contains('{')), "{body}");
    let cf = std::fs::read_to_string(root.join("src/commands/command_files.rs")).unwrap();
    for line in cf.lines().filter(|l| l.contains("applog::") && l.to_lowercase().contains("skill")) {
        assert!(!line.contains("display()") && !line.contains("{dir") && !line.contains("{path"), "{line}");
    }
    // The errors those lines print are path-free by construction: the writer and the sync map them.
    let sync = std::fs::read_to_string(root.join("src/commands/skill_folder_sync.rs")).unwrap();
    assert!(sync.contains("registering TCM's tools in a skill folder failed"));
    let w = &cf[cf.find("pub fn write_skill_commands_with(").unwrap()..];
    let w = &w[..w.find("\n}").unwrap()];
    assert!(!w.contains("display()") && !w.contains("{}: {e}"), "{w}");
}

/// The connector's folder is never logged.
#[test]
fn the_folder_never_reaches_a_log_line() {
    let mut text = crate::mcp_source::folder_text("mcp", &["rs"]);
    for f in ["src/ai_bridge/server.rs", "src/ai_bridge/skill_folder_gate.rs", "src/mcp_relay.rs", "src/skill_folders.rs"] {
        text.push_str(&std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(f)).unwrap());
    }
    for line in text.lines().filter(|l| l.contains("applog::") || l.contains("eprintln!")) {
        assert!(!line.to_lowercase().contains("folder"), "{line}");
    }
}
