//! The skill preview page tools: listed only with Experimental on, refused while off, and relayed to the bridge routes.

use serde_json::{json, Value};
use std::cell::RefCell;
use v2_lib::ai_tools::{module_of_tool, EXPERIMENTAL_TOOLS};
use v2_lib::skills::page_data::BLOCKS;

const PAGE_TOOLS: [&str; 3] = ["define_skill_page", "list_skill_pages", "remove_skill_page"];
const ON: &str = r#"{"disabled":[],"modules":[],"experimental":true}"#;
const OFF: &str = r#"{"disabled":[],"modules":[],"experimental":false}"#;
const BASIC: &str = r#"{"disabled":[],"modules":[],"experimental":false,"app_simple_mode":true}"#;

type Seen = Vec<(String, String, String)>;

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

fn listed(tools: &str) -> Vec<Value> {
    let body = tools.to_string();
    let call = move |_: &str, _: &str, _: &str| Ok::<(u16, String), String>((200, body.clone()));
    let resp = v2_lib::mcp::handle_message(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#, "1.0.0", &call).unwrap();
    let v: Value = serde_json::from_str(&resp).unwrap();
    v["result"]["tools"].as_array().unwrap().clone()
}

#[test]
fn page_tools_are_listed_only_with_experimental_on() {
    let has = |l: &[Value], n: &str| l.iter().any(|t| t["name"] == n);
    for tools in [OFF, BASIC] {
        let l = listed(tools);
        for n in PAGE_TOOLS {
            assert!(!has(&l, n), "{n} listed with {tools}");
        }
    }
    let l = listed(ON);
    for n in PAGE_TOOLS {
        assert!(has(&l, n), "{n} not listed with Experimental on");
    }
}

#[test]
fn page_tools_are_refused_while_off_and_forward_while_on() {
    let bridge = |seen: Seen| -> Seen { seen.into_iter().filter(|(_, t, _)| t != "/tools").collect() };
    for n in PAGE_TOOLS {
        let (result, seen) = call_tool(n, json!({ "id": "a", "spec": {} }), OFF);
        assert_eq!(result["isError"], json!(true), "{n}: {result}");
        assert!(bridge(seen).is_empty(), "{n} reached the bridge while off");
    }
    let spec = json!({ "spec": { "schema": 1, "id": "a", "title": "T", "skill": "s", "sections": [] } });
    let (result, seen) = call_tool("define_skill_page", spec.clone(), ON);
    assert_ne!(result["isError"], json!(true), "{result}");
    let b = bridge(seen);
    assert_eq!(b.len(), 1);
    assert_eq!((b[0].0.as_str(), b[0].1.as_str()), ("POST", "/skills/page-define"));
    assert_eq!(serde_json::from_str::<Value>(&b[0].2).unwrap(), spec);

    let (result, seen) = call_tool("list_skill_pages", json!({}), ON);
    assert_ne!(result["isError"], json!(true), "{result}");
    assert_eq!(bridge(seen), vec![("GET".to_string(), "/skills/pages".to_string(), "".to_string())]);

    let (result, seen) = call_tool("remove_skill_page", json!({ "id": "a" }), ON);
    assert_ne!(result["isError"], json!(true), "{result}");
    let b = bridge(seen);
    assert_eq!(b.len(), 1);
    assert_eq!((b[0].0.as_str(), b[0].1.as_str()), ("POST", "/skills/page-forget"));
    assert_eq!(serde_json::from_str::<Value>(&b[0].2).unwrap(), json!({ "id": "a" }));
}

#[test]
fn page_tools_are_experimental() {
    for n in PAGE_TOOLS {
        assert!(EXPERIMENTAL_TOOLS.contains(&n), "{n} not experimental");
        assert_eq!(module_of_tool(n), module_of_tool("get_skill"), "{n}");
    }
}

#[test]
fn define_skill_page_names_every_block() {
    let l = listed(ON);
    let d = l.iter().find(|t| t["name"] == "define_skill_page").unwrap()["description"].as_str().unwrap().to_string();
    for b in BLOCKS {
        assert!(d.contains(b), "description lacks block {b}");
    }
    for w in ["stand_in", "48 KB", "50 pages"] {
        assert!(d.contains(w), "description lacks {w}");
    }
    assert!(!d.contains("tcm.json") && !d.contains("proposed_manifest"));
}

#[test]
fn convert_skill_command_follows_define_skill_page() {
    use v2_lib::ai_tools::{with_experimental, COMMAND_MARKER};
    use v2_lib::commands::ai_tools::write_skill_commands_with;

    let off = tempfile::tempdir().unwrap();
    write_skill_commands_with(off.path(), &with_experimental(vec![], false)).unwrap();
    assert!(!off.path().join("convert-skill.md").exists());

    let one = tempfile::tempdir().unwrap();
    write_skill_commands_with(one.path(), &["define_skill_page".to_string()]).unwrap();
    assert!(!one.path().join("convert-skill.md").exists());

    let on = tempfile::tempdir().unwrap();
    write_skill_commands_with(on.path(), &with_experimental(vec![], true)).unwrap();
    let text = std::fs::read_to_string(on.path().join("convert-skill.md")).unwrap();
    for needle in ["get_skill", "define_skill_page", "stand_in", COMMAND_MARKER] {
        assert!(text.contains(needle), "{needle}: {text}");
    }
    assert!(!text.contains("proposed_manifest"), "{text}");
}

#[test]
fn convert_skill_text_names_every_block() {
    let c = v2_lib::ai_tools::COMMANDS.iter().find(|c| c.stem == "convert-skill").expect("the command exists");
    let body = c.body.join("\n");
    for b in BLOCKS {
        assert!(body.contains(b), "block {b} missing: {body}");
    }
    for line in c.body {
        assert!(!line.ends_with('…') && !line.ends_with("..."), "{line}");
    }
    assert!(!body.contains('\u{2014}') && !body.contains('\u{2013}'), "{body}");
    let names = v2_lib::mcp::all_tool_names();
    for (i, part) in body.split('`').enumerate() {
        if i % 2 == 1 && part.contains('_') {
            assert!(names.iter().any(|n| n == part), "`{part}` is not a tool");
        }
    }
}
