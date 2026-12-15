//! The skill tools in the catalogue and the proxy's dispatch: which bridge route each reaches.

use serde_json::{json, Value};
use std::cell::RefCell;
use v2_lib::ai_tools::EXPERIMENTAL_TOOLS;

const ON: &str = r#"{"disabled":[],"modules":[],"experimental":true,"asking":true}"#;
const OFF: &str = r#"{"disabled":[],"modules":[],"experimental":false}"#;

type Seen = Vec<(String, String, String)>;

/// Calls `name` through the proxy with a fake bridge: `/tools` answers `tools`, anything else `{}`.
fn call_tool(name: &str, args: Value, tools: &str) -> (Value, Seen) {
    let seen: RefCell<Seen> = RefCell::new(Vec::new());
    let fake = |m: &str, t: &str, b: &str| -> Result<(u16, String), String> {
        seen.borrow_mut().push((m.into(), t.into(), b.into()));
        if t == "/tools" {
            Ok((200, tools.to_string()))
        } else {
            Ok((200, "{}".to_string()))
        }
    };
    let req = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } });
    let resp = v2_lib::mcp::handle_message(&req.to_string(), "1.0.0", &fake).unwrap();
    let v: Value = serde_json::from_str(&resp).unwrap();
    let calls = seen.borrow().clone();
    (v["result"].clone(), calls)
}

fn routed(name: &str, args: Value) -> (String, String, String) {
    let (result, seen) = call_tool(name, args, ON);
    assert_ne!(result["isError"], json!(true), "{name}: {result}");
    let bridge: Vec<_> = seen.into_iter().filter(|(_, t, _)| t != "/tools").collect();
    assert_eq!(bridge.len(), 1, "{name}: {bridge:?}");
    bridge.into_iter().next().unwrap()
}

#[test]
fn catalogue_has_the_skill_tools() {
    let names = v2_lib::mcp::all_tool_names();
    for t in EXPERIMENTAL_TOOLS {
        assert!(names.iter().any(|n| n == t), "{t} missing from the catalogue");
    }
    assert_eq!(EXPERIMENTAL_TOOLS.len(), 14);
    let listed = {
        let body = ON.to_string();
        let call = move |_: &str, _: &str, _: &str| Ok::<(u16, String), String>((200, body.clone()));
        let resp = v2_lib::mcp::handle_message(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#, "1.0.0", &call).unwrap();
        let v: Value = serde_json::from_str(&resp).unwrap();
        v["result"]["tools"].as_array().unwrap().clone()
    };
    let required = |name: &str| -> Vec<String> {
        let t = listed.iter().find(|t| t["name"] == name).unwrap_or_else(|| panic!("{name} not listed"));
        t["inputSchema"]["required"].as_array().unwrap().iter().map(|r| r.as_str().unwrap().to_string()).collect()
    };
    assert_eq!(required("get_skill"), ["name"]);
    assert!(required("skill_setup").is_empty());
    assert_eq!(required("skill_status"), ["feature"]);
    assert_eq!(required("draw_journeys"), ["feature"]);
    assert_eq!(required("draw_test_design"), ["feature"]);
    assert_eq!(required("skill_publish"), ["feature", "stage"]);
    assert_eq!(required("skill_upload"), ["feature"]);
    assert_eq!(required("ask_user"), ["kind", "title"]);
    assert_eq!(required("skill_sources"), ["feature"]);
    assert_eq!(required("skill_names"), ["feature"]);
    assert_eq!(required("pairwise"), ["parameters"]);
    let desc = |name: &str| listed.iter().find(|t| t["name"] == name).unwrap()["description"].as_str().unwrap().to_string();
    assert!(desc("skill_publish").contains("Never ask for that yes in the chat."));
    assert_eq!(desc("skill_setup"), "Set up a feature's workspace record for a skill run from the feature's wiki page URL, as the browser shows it (a page path with wiki is accepted too), or a feature name; prefer says whether the wiki's copy or the local one wins when both exist. Writes only the workspace folder on this machine.");
    assert!(desc("ask_user").contains("Waits up to 4 minutes"));
    assert_eq!(desc("skill_names"), "Read or set the Module and Feature names the workspace keeps. An empty value clears one. Give none to read them.");
    for kind in ["human", "system", "decision", "outcome", "stop", "question"] {
        assert!(desc("draw_journeys").contains(&format!("`{kind}`")), "draw_journeys does not name the kind {kind}");
    }
    assert!(desc("draw_journeys").contains("Not accepted"));
    assert!(desc("skill_upload").contains("Call again after they uploaded to get the ADO ids."));
    assert!(desc("skill_upload").contains("pbi is optional: without it, the PBI is the one recorded for the feature or the PBI under the feature's work item."));
}

#[test]
fn dispatch_routes() {
    let get = |n: &str, a: Value| routed(n, a);
    assert_eq!(get("get_skill", json!({"name": "a b"})), ("GET".into(), "/skills/get?name=a%20b".into(), "".into()));
    assert_eq!(
        get("skill_status", json!({"feature": "x", "check_wiki": true})),
        ("GET".into(), "/skills/status?feature=x&check_wiki=true".into(), "".into())
    );
    assert_eq!(get("skill_status", json!({"feature": "x"})), ("GET".into(), "/skills/status?feature=x".into(), "".into()));
    for (tool, path, args) in [
        ("skill_setup", "/skills/setup", json!({"feature": "f", "prefer": "local"})),
        ("draw_journeys", "/skills/draw-journeys", json!({"feature": "f", "json": "{}"})),
        ("draw_test_design", "/skills/draw-test-design", json!({"feature": "f", "pages": true})),
        ("skill_publish", "/skills/publish", json!({"feature": "f", "stage": "analysis", "task": 7})),
        ("skill_upload", "/skills/upload", json!({"feature": "f", "pbi": 12, "module": "m"})),
        ("ask_user", "/skills/ask", json!({"kind": "confirm", "title": "t"})),
        ("skill_sources", "/skills/sources", json!({"feature": "f", "code": "c", "knowledge": "k"})),
        ("skill_names", "/skills/names", json!({"feature": "f", "module": "m", "feature_name": "n"})),
        ("pairwise", "/skills/pairwise", json!({"parameters": ["A=1,2", "B=x,y"]})),
    ] {
        let (m, t, b) = get(tool, args.clone());
        assert_eq!((m.as_str(), t.as_str()), ("POST", path), "{tool}");
        assert_eq!(serde_json::from_str::<Value>(&b).unwrap(), args, "{tool}");
    }
}

#[test]
fn check_wiki_must_be_a_boolean() {
    // The proxy reads the text "true" as a boolean for a boolean field (`coerce_args`), so that one reaches the
    // bridge as true; anything else that is not a boolean true adds no `check_wiki`.
    let (_, target, _) = routed("skill_status", json!({"feature": "x", "check_wiki": "true"}));
    assert_eq!(target, "/skills/status?feature=x&check_wiki=true");
    for value in [json!("yes"), json!("false"), json!(1), json!(false), json!(null)] {
        let (_, target, _) = routed("skill_status", json!({"feature": "x", "check_wiki": value}));
        assert_eq!(target, "/skills/status?feature=x", "{value}");
    }
}

#[test]
fn dispatch_refuses_while_off() {
    for tool in EXPERIMENTAL_TOOLS {
        let (result, seen) = call_tool(tool, json!({}), OFF);
        assert_eq!(result["isError"], json!(true), "{tool}");
        let text = result["content"][0]["text"].as_str().unwrap();
        assert_eq!(text, v2_lib::mcp::refusal_text_for(tool, &Default::default(), false), "{tool}");
        assert!(seen.iter().all(|(_, t, _)| t == "/tools"), "{tool} reached the bridge: {seen:?}");
    }
}

#[test]
fn a_call_to_a_tool_that_asks_the_person_says_it_comes_later_while_no_screen_can_answer() {
    const NO_SCREEN: &str = r#"{"disabled":[],"modules":[],"experimental":true}"#;
    for (name, args) in [("ask_user", json!({"title": "t"})), ("skill_publish", json!({"feature": "f", "stage": "analysis"}))] {
        let (result, seen) = call_tool(name, args, NO_SCREEN);
        assert_eq!(result["isError"], json!(true), "{name}");
        assert_eq!(result["content"][0]["text"], v2_lib::skills::ask::not_yet(name));
        assert!(seen.iter().all(|(_, t, _)| t == "/tools"), "the route is never reached: {seen:?}");
    }
    // The other skill tools are still reached.
    let (result, _) = call_tool("skill_status", json!({"feature": "f"}), NO_SCREEN);
    assert_ne!(result["isError"], json!(true), "{result}");
}
