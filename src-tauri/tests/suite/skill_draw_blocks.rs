//! Reusable step blocks in the test design layout: expanded before the layout is checked and saved.

use serde_json::{json, Value};
use v2_lib::skills::draw::draw_test_design_in;
use v2_lib::skills::draw::mindmap::expand_blocks;

fn case(id: &str, steps: Value) -> Value {
    json!({"id": id, "type": "positive", "title": format!("Verify {id}"), "priority": 1,
           "tags": ["functional", "smoke", "regression", "To Be Automated"],
           "technique": "EP", "scenario": "s", "preconditions": [], "steps": steps})
}

fn layout(blocks: Option<Value>, cases: Vec<Value>) -> Value {
    let mut v = json!({
        "root": "R", "uacs": ["UAC 1"],
        "techniques": [{"name": "EP", "gives": "g"}],
        "module": "M", "feature": "F", "feature_slug": "f",
        "topics": [{"label": "L", "uac": ["UAC 1"], "children": [{"label": "S",
            "design": [{"technique": "EP", "how": "h", "why": "w"}], "cases": cases}]}]
    });
    if let Some(b) = blocks {
        v["blocks"] = b;
    }
    v
}

fn st(d: &str, e: &str) -> Value {
    json!({"do": d, "expect": e})
}

fn blocks() -> Value {
    json!({
        "OPEN": [st("Open the module.", "The module should open."), st("Find the employee.", "The employee should show.")],
        "EDIT": [st("Click Edit.", "The form should be editable.")],
        "SAVE": [st("Click Save.", "The record should save.")],
        "REOPEN": [st("Reopen the record.", "The record should show the saved values.")],
    })
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap()
}

fn run(v: &Value) -> (u16, Value, tempfile::TempDir) {
    let d = tempfile::tempdir().unwrap();
    let (s, r) = draw_test_design_in(d.path(), Some(&pretty(v)), true);
    (s, r, d)
}

fn saved(d: &tempfile::TempDir) -> String {
    std::fs::read_to_string(d.path().join("test-design/test-cases.json")).unwrap()
}

fn svg(d: &tempfile::TempDir) -> String {
    std::fs::read_to_string(d.path().join("test-design/test-cases.svg"))
        .or_else(|_| {
            let dir = d.path().join("test-design");
            let f = std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()).find(|e| e.path().extension().is_some_and(|x| x == "svg")).unwrap();
            std::fs::read_to_string(f.path())
        })
        .unwrap()
}

fn with_blocks() -> Value {
    layout(
        Some(blocks()),
        vec![
            case("TC1", json!([{"use": "OPEN"}, {"use": "EDIT"}, st("Type a name.", "It should show."), {"use": "SAVE"}, {"use": "REOPEN"}])),
            case("TC2", json!([{"use": "OPEN"}, {"use": "REOPEN", "expect": "The record should be unchanged."}])),
        ],
    )
}

fn written_out() -> Value {
    layout(
        None,
        vec![
            case("TC1", json!([
                st("Open the module.", "The module should open."), st("Find the employee.", "The employee should show."),
                st("Click Edit.", "The form should be editable."), st("Type a name.", "It should show."),
                st("Click Save.", "The record should save."), st("Reopen the record.", "The record should show the saved values."),
            ])),
            case("TC2", json!([
                st("Open the module.", "The module should open."), st("Find the employee.", "The employee should show."),
                st("Reopen the record.", "The record should be unchanged."),
            ])),
        ],
    )
}

#[test]
fn blocks_give_the_same_file_and_picture_as_the_full_layout() {
    let (s1, r1, d1) = run(&with_blocks());
    assert_eq!(s1, 200, "{r1}");
    let (s2, r2, d2) = run(&written_out());
    assert_eq!(s2, 200, "{r2}");
    assert_eq!(saved(&d1), saved(&d2));
    assert_eq!(saved(&d1), pretty(&written_out()));
    assert_eq!(svg(&d1), svg(&d2));
}

#[test]
fn the_saved_file_has_no_blocks_and_no_use() {
    let (_, _, d) = run(&with_blocks());
    let text = saved(&d);
    assert!(!text.contains("\"blocks\""));
    assert!(!text.contains("\"use\""));
}

#[test]
fn a_layout_without_blocks_is_written_untouched() {
    let text = "{\n    \"root\": \"R\",  \"uacs\": [\"UAC 1\"],\n  \"techniques\": [{\"name\":\"EP\",\"gives\":\"g\"}],\n \"module\":\"M\",\"feature\":\"F\",\"feature_slug\":\"f\",\n\"topics\":[{\"label\":\"L\",\"uac\":[\"UAC 1\"],\"children\":[{\"label\":\"S\",\"design\":[],\"cases\":[]}]}]}";
    let mut v: Value = serde_json::from_str(text).unwrap();
    assert!(expand_blocks(&mut v).is_ok());
    assert_eq!(v, serde_json::from_str::<Value>(text).unwrap());
    // through the tool: odd spacing survives byte for byte
    let ok = pretty(&written_out());
    let spaced = ok.replace("  ", "    ");
    let d = tempfile::tempdir().unwrap();
    let (s, r) = draw_test_design_in(d.path(), Some(&spaced), true);
    assert_eq!(s, 200, "{r}");
    assert_eq!(saved(&d), spaced);
}

#[test]
fn an_expect_override_changes_only_the_last_step() {
    let mut v = with_blocks();
    expand_blocks(&mut v).unwrap();
    let c2 = &v["topics"][0]["children"][0]["cases"][1]["steps"];
    assert_eq!(c2[2]["do"], "Reopen the record.");
    assert_eq!(c2[2]["expect"], "The record should be unchanged.");
    assert_eq!(c2[0], st("Open the module.", "The module should open."));
    // the same block used without an override in another case is unchanged
    let c1 = &v["topics"][0]["children"][0]["cases"][0]["steps"];
    assert_eq!(c1[5]["expect"], "The record should show the saved values.");
    // and the override lands on the last step of a multi-step block only
    let mut w = layout(
        Some(json!({"TWO": [st("a", "It should a."), st("b", "It should b.")]})),
        vec![case("TC1", json!([{"use": "TWO", "expect": "It should c."}]))],
    );
    expand_blocks(&mut w).unwrap();
    let s = &w["topics"][0]["children"][0]["cases"][0]["steps"];
    assert_eq!(s, &json!([st("a", "It should a."), st("b", "It should c.")]));
}

#[test]
fn nested_blocks_expand() {
    let mut v = layout(
        Some(json!({"INNER": [st("i", "It should i.")], "OUTER": [{"use": "INNER"}, st("o", "It should o.")]})),
        vec![case("TC1", json!([{"use": "OUTER"}]))],
    );
    expand_blocks(&mut v).unwrap();
    assert_eq!(v["topics"][0]["children"][0]["cases"][0]["steps"], json!([st("i", "It should i."), st("o", "It should o.")]));
    assert!(v.get("blocks").is_none());
}

fn refused(v: &mut Value) -> Vec<String> {
    expand_blocks(v).unwrap_err()
}

#[test]
fn a_cycle_is_refused_naming_the_chain() {
    let mut v = layout(
        Some(json!({"A": [{"use": "B"}], "B": [{"use": "A"}]})),
        vec![case("TC1", json!([{"use": "A"}]))],
    );
    let e = refused(&mut v);
    assert!(e.iter().any(|m| m.contains("A -> B -> A") && m.contains("TC1")), "{e:?}");
    let mut s = layout(Some(json!({"A": [{"use": "A"}]})), vec![case("TC1", json!([{"use": "A"}]))]);
    assert!(refused(&mut s).iter().any(|m| m.contains("A -> A")));
}

#[test]
fn an_unknown_block_names_the_case_and_the_block() {
    let mut v = layout(Some(blocks()), vec![case("TC7", json!([{"use": "NOPE"}]))]);
    let e = refused(&mut v);
    assert!(e.iter().any(|m| m.contains("TC7") && m.contains("NOPE")), "{e:?}");
    let mut w = layout(None, vec![case("TC8", json!([{"use": "OPEN"}]))]);
    assert!(refused(&mut w).iter().any(|m| m.contains("TC8") && m.contains("OPEN")));
}

#[test]
fn bad_use_items_and_bad_blocks_are_refused() {
    let mut v = layout(Some(blocks()), vec![case("TC1", json!([{"use": "OPEN", "do": "x"}]))]);
    assert!(refused(&mut v).iter().any(|m| m.contains("TC1") && m.contains("OPEN")));
    let mut e = layout(Some(json!({"EMPTY": []})), vec![case("TC1", json!([{"use": "EMPTY"}]))]);
    assert!(refused(&mut e).iter().any(|m| m.contains("EMPTY") && m.contains("empty")));
    let mut n = layout(Some(json!([1])), vec![case("TC1", json!([st("a", "b")]))]);
    assert!(refused(&mut n).iter().any(|m| m.contains("blocks")));
    let mut a = layout(Some(json!({"X": "no"})), vec![]);
    assert!(refused(&mut a).iter().any(|m| m.contains("X")));
    let mut nm = layout(Some(json!({"bad name": [st("a", "b")]})), vec![]);
    assert!(refused(&mut nm).iter().any(|m| m.contains("bad name")));
}

#[test]
fn one_case_may_expand_to_200_steps_and_no_more() {
    let many = |n: usize| (0..n).map(|i| st(&format!("s{i}"), "It should.")).collect::<Vec<_>>();
    let mut ok = layout(Some(json!({"B": many(100)})), vec![case("TC1", json!([{"use": "B"}, {"use": "B"}]))]);
    assert!(expand_blocks(&mut ok).is_ok());
    let mut over = layout(Some(json!({"B": many(100)})), vec![case("TC1", json!([{"use": "B"}, {"use": "B"}, st("x", "y")]))]);
    assert!(refused(&mut over).iter().any(|m| m.contains("TC1") && m.contains("200")));
}

#[test]
fn the_tool_refuses_through_its_error_list_and_writes_nothing() {
    let v = layout(Some(blocks()), vec![case("TC7", json!([{"use": "NOPE"}]))]);
    let (s, r, d) = run(&v);
    assert_eq!(s, 400);
    assert!(r["errors"].to_string().contains("NOPE"));
    assert!(!d.path().join("test-design/test-cases.json").exists());
}

#[test]
fn a_workspace_file_with_blocks_is_expanded_and_written_back_on_success() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("test-design")).unwrap();
    std::fs::write(d.path().join("test-design/test-cases.json"), pretty(&with_blocks())).unwrap();
    let (s, r) = draw_test_design_in(d.path(), None, true);
    assert_eq!(s, 200, "{r}");
    assert_eq!(saved(&d), pretty(&written_out()));
    // a failing draw leaves the file as it was
    let bad = layout(Some(blocks()), vec![case("TC7", json!([{"use": "NOPE"}]))]);
    let d2 = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d2.path().join("test-design")).unwrap();
    std::fs::write(d2.path().join("test-design/test-cases.json"), pretty(&bad)).unwrap();
    let (s2, _) = draw_test_design_in(d2.path(), None, true);
    assert_eq!(s2, 400);
    assert_eq!(saved(&d2), pretty(&bad));
}

#[test]
fn the_tool_description_mentions_blocks_and_use() {
    let resp = v2_lib::mcp::handle_message(
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
        "1.0.0",
        &|_: &str, _: &str, _: &str| Ok::<(u16, String), String>((200, r#"{"disabled":[],"modules":[],"experimental":true,"asking":true}"#.to_string())),
    )
    .unwrap();
    let v: Value = serde_json::from_str(&resp).unwrap();
    let t = v["result"]["tools"].as_array().unwrap().iter().find(|t| t["name"] == "draw_test_design").unwrap();
    let d = t["description"].as_str().unwrap();
    assert!(d.contains("blocks") && d.contains("use"), "{d}");
}
