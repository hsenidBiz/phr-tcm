//! The `/skills/page-define`, `/skills/pages` and `/skills/page-forget` bridge routes, through their `_in` twins.

use serde_json::{json, Value};
use v2_lib::ai_bridge::{
    experimental_guard_for, module_of_route, skill_page_define_in, skill_page_forget_in, skill_pages_list, skill_pages_list_in, EXPERIMENTAL_OFF,
};
use v2_lib::skills::page_spec::REFUSED_HEADER;

const PATHS: [&str; 3] = ["/skills/page-define", "/skills/pages", "/skills/page-forget"];
const NOW: &str = "2026-12-09T10:00:00Z";

fn parse(answer: &(u16, String)) -> Value {
    serde_json::from_str(&answer.1).unwrap_or(Value::Null)
}

fn body_with_file() -> String {
    json!({ "spec": {
        "schema": 1,
        "id": "demo-page",
        "title": "Demo",
        "skill": "phx-test-design",
        "sections": [
            { "block": "file_picker", "source": { "kind": "workspace_file", "feature": "feat", "path": "notes.md" } },
            { "block": "confirm_dialog", "source": { "kind": "stand_in", "value": { "question": "Publish?", "detail": "Two pages." } } }
        ]
    } })
    .to_string()
}

#[tokio::test]
async fn a_valid_spec_is_saved_and_answers_with_warnings() {
    let tmp = tempfile::tempdir().unwrap();
    let pages = tmp.path().join("skill-pages");
    let work = tmp.path().join("skill-work");
    let first = skill_page_define_in(&pages, &work, &body_with_file(), NOW).await;
    assert_eq!(first.0, 200, "{}", first.1);
    let v = parse(&first);
    assert_eq!(v["id"], "demo-page");
    assert_eq!(v["replaced"], false);
    assert_eq!(v["where"], "TCM: Tools, Skill previews");
    let warnings = v["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].as_str().unwrap().contains("feat/notes.md is not in the workspace yet"));
    assert!(pages.join("demo-page.json").is_file());
    let again = skill_page_define_in(&pages, &work, &body_with_file(), NOW).await;
    assert_eq!(again.0, 200);
    assert_eq!(parse(&again)["replaced"], true);
}

#[tokio::test]
async fn a_refused_spec_saves_nothing_and_lists_every_error() {
    let tmp = tempfile::tempdir().unwrap();
    let pages = tmp.path().join("skill-pages");
    let body = json!({ "spec": { "schema": 2, "id": "Bad Id", "title": "T", "skill": "s", "sections": [] } }).to_string();
    let got = skill_page_define_in(&pages, &tmp.path().join("skill-work"), &body, NOW).await;
    assert_eq!(got.0, 400, "{}", got.1);
    let text = parse(&got)["error"].as_str().unwrap().to_string();
    assert!(text.starts_with(REFUSED_HEADER), "{text}");
    assert!(text.matches("\n- ").count() >= 2, "{text}");
    assert!(!pages.exists() || std::fs::read_dir(&pages).unwrap().next().is_none());
    let unreadable = skill_page_define_in(&pages, tmp.path(), "not json", NOW).await;
    assert_eq!(unreadable.0, 400);
}

#[tokio::test]
async fn a_full_folder_answers_409() {
    let tmp = tempfile::tempdir().unwrap();
    let pages = tmp.path().join("skill-pages");
    std::fs::create_dir_all(&pages).unwrap();
    for i in 0..v2_lib::skills::page_store::MAX_PAGES {
        std::fs::write(pages.join(format!("p{i}.json")), "{}").unwrap();
    }
    let got = skill_page_define_in(&pages, tmp.path(), &body_with_file(), NOW).await;
    assert_eq!(got, (409, json!({ "error": v2_lib::skills::page_store::PAGES_FULL }).to_string()));
}

#[tokio::test]
async fn list_and_forget() {
    let tmp = tempfile::tempdir().unwrap();
    let pages = tmp.path().join("skill-pages");
    assert_eq!(skill_page_define_in(&pages, tmp.path(), &body_with_file(), NOW).await.0, 200);
    let listed = skill_pages_list_in(&pages).await;
    assert_eq!(listed.0, 200);
    let items = parse(&listed);
    assert_eq!(items.as_array().unwrap().len(), 1);
    assert_eq!(items[0]["id"], "demo-page");
    assert_eq!(items[0]["sections"], 2);
    let gone = skill_page_forget_in(&pages, r#"{"id":"demo-page"}"#).await;
    assert_eq!(gone.0, 200);
    assert_eq!(parse(&gone), json!({ "removed": "demo-page" }));
    let twice = skill_page_forget_in(&pages, r#"{"id":"demo-page"}"#).await;
    assert_eq!(twice.0, 404);
    assert_eq!(parse(&twice)["error"], "\"demo-page\" is not a preview page");
    let none = skill_page_forget_in(&pages, "{}").await;
    assert_eq!(none.0, 400);
    assert_eq!(parse(&none)["error"], "give the id of a preview page (list_skill_pages lists them)");
    assert_eq!(skill_pages_list_in(&pages).await.1, "[]");
}

#[test]
fn skill_page_routes_are_refused_while_experimental_is_off() {
    use v2_lib::ai_bridge::smells_like_a_write;
    for path in PATHS {
        assert_eq!(experimental_guard_for(path, false), Some((404, EXPERIMENTAL_OFF.to_string())), "{path}");
        assert_eq!(experimental_guard_for(path, true), None, "{path}");
        assert!(module_of_route(path).is_none(), "{path}");
        assert!(!smells_like_a_write("POST", path), "{path}");
    }
}

#[tokio::test]
async fn page_routes_answer_not_ready_before_setup() {
    let got = skill_pages_list().await;
    assert_eq!(got, (503, json!({ "error": v2_lib::skills::runtime::NOT_READY }).to_string()));
}
