//! One whole feature through the skill routes, against one mock wiki: setup,
//! the drawing tools, status, publish (answered as the window answers),
//! upload, the id stamped into the queued file, upload again. Each module's
//! tests build their own registries; this is where two tools that disagree
//! about a value (the `feature` name, say) are caught.

use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};
use v2_lib::ado::AdoClient;
use v2_lib::ai_bridge::{
    skills_draw_journeys_in, skills_draw_test_design_in, skills_publish_in, skills_setup_in, skills_status_in,
    skills_upload_in, BridgeContext, CurrentPbi,
};
use v2_lib::skills::ask::{self, answer, AskAnswer};
use v2_lib::skills::workspace::load;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::serial;

const J_JSON: &str = include_str!("../fixtures/skills/journeys-example.json");
const T_JSON: &str = include_str!("../fixtures/skills/test-cases-example.json");
const PAGES: &str = "/org/HRM/_apis/wiki/wikis/HRM.wiki/pages";
const ATTACH: &str = "/org/HRM/_apis/wiki/wikis/HRM.wiki/attachments";
const PBI: i32 = 144816;
const MODULE: &str = "Leave Management";

fn ctx() -> BridgeContext {
    BridgeContext {
        org: "org".into(),
        project: "HRM".into(),
        current_pbi: Some(CurrentPbi { id: PBI, title: "A PBI".into(), project: "HRM".into() }),
        ..Default::default()
    }
}

fn parse(answer: &(u16, String)) -> Value {
    serde_json::from_str(&answer.1).unwrap_or_else(|_| panic!("not JSON: {}", answer.1))
}

async fn get_page(s: &MockServer, p: &str, id: i64, content: Option<&str>, etag: &str) {
    let mut b = json!({"id": id, "path": p});
    if let Some(c) = content {
        b["content"] = c.into();
    }
    Mock::given(method("GET"))
        .and(path(PAGES))
        .and(query_param("path", p))
        .and(query_param("includeContent", if content.is_some() { "true" } else { "false" }))
        .respond_with(ResponseTemplate::new(200).insert_header("ETag", etag).set_body_json(b))
        .mount(s)
        .await;
}

/// A wiki with a feature page and one requirement document, that takes every page and file written to it.
async fn wiki() -> MockServer {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(PAGES))
        .and(query_param("recursionLevel", "full"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "path": "/Feature", "id": 1234,
            "subPages": [{"path": "/Feature/Requirement", "id": 2, "subPages": [{"path": "/Feature/Requirement/DocA", "id": 3}]}]
        })))
        .mount(&s)
        .await;
    get_page(&s, "/", 1, None, "\"r\"").await;
    get_page(&s, "/Feature", 1234, None, "\"f1\"").await;
    get_page(&s, "/Feature/Requirement", 2, Some(""), "\"r1\"").await;
    get_page(&s, "/Feature/Requirement/DocA", 3, Some("alpha"), "\"a1\"").await;
    get_page(&s, "/Feature/Requirement/DocA", 3, None, "\"a1\"").await;
    Mock::given(method("GET"))
        .and(path(format!("{PAGES}/1234")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": 1234, "path": "/Feature"})))
        .mount(&s)
        .await;
    Mock::given(method("PUT"))
        .and(path(PAGES))
        .respond_with(ResponseTemplate::new(201).insert_header("ETag", "\"w1\""))
        .mount(&s)
        .await;
    Mock::given(method("PUT"))
        .and(path(ATTACH))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({"path": "/.attachments/x"})))
        .mount(&s)
        .await;
    s
}

/// Answer the one question the way the window does.
fn answer_when_asked() -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        for _ in 0..800 {
            if let Some(p) = ask::pending() {
                answer(p.id, AskAnswer { yes: true, text: None }).unwrap();
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("no question was raised");
    })
}

async fn publish(c: &AdoClient, root: &Path, stage: &str) -> Value {
    let asked = answer_when_asked();
    let got = skills_publish_in(&ctx(), Some(c), root, &json!({"feature": "feature", "stage": stage}).to_string()).await;
    asked.await.unwrap();
    assert_eq!(got.0, 200, "{}", got.1);
    let out = parse(&got);
    assert_eq!(out["changed"], true, "{out}");
    out
}

fn write(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

#[tokio::test]
async fn a_feature_goes_from_setup_to_its_ids_with_one_name() {
    let _g = serial::skill_ask();
    let s = wiki().await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("feature");

    // setup
    let got = skills_setup_in(&ctx(), Some(&c), root.path(), r#"{"wiki_page":"/Feature","wiki":"HRM.wiki"}"#).await;
    assert_eq!(got.0, 200, "{}", got.1);
    let setup = parse(&got);
    let name = setup["feature"].as_str().unwrap().to_string();
    assert_eq!(name, "feature");
    assert_eq!(setup["feature_page"], "/Feature");

    // the analysis: drawn, written, checked
    let got = skills_draw_journeys_in(root.path(), &json!({"feature": name, "json": J_JSON}).to_string()).await;
    assert_eq!(got.0, 200, "{}", got.1);
    write(&dir, "test-analysis/test-analysis.md", "# Analysis\n\n![journeys](journeys.svg)\n");
    write(&dir, "test-analysis/questions-and-answers.md", "# Questions\n\nNone.\n");
    let got = skills_status_in(&ctx(), Some(&c), root.path(), &format!("/skills/status?feature={name}&check_wiki=true")).await;
    assert_eq!(got.0, 200, "{}", got.1);
    let status = parse(&got);
    assert_eq!(status["feature"], name.as_str());
    assert_eq!(status["next"], "analysis");
    assert_eq!(status["wiki_changed"], json!([]));

    // publish the analysis, then draw and publish the design
    let published = publish(&c, root.path(), "analysis").await;
    assert_eq!(published["status"]["feature"], name.as_str());
    assert_eq!(published["status"]["next"], "design");
    let got = skills_draw_test_design_in(root.path(), &json!({"feature": name, "json": T_JSON, "pages": true}).to_string()).await;
    assert_eq!(got.0, 200, "{}", got.1);
    let published = publish(&c, root.path(), "design").await;
    assert_eq!(published["status"]["feature"], name.as_str());
    assert_eq!(published["status"]["next"], "upload");

    // upload: queued for the selected PBI
    s.reset().await;
    mount_pbi(&s, &[]).await;
    let body = json!({"feature": name, "pbi": PBI, "module": MODULE}).to_string();
    let first = parse(&skills_upload_in(&ctx(), Some(&c), root.path(), &body).await);
    let queued = first["queued"].as_u64().unwrap();
    assert!(queued > 0, "{first}");
    let file = dir.join("upload").join(format!("pbi-{PBI}.json"));
    assert!(file.is_file());

    // the person uploads in TCM: the queue stamps each created work item's id into its entry
    let mut doc: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let mut made: Vec<(i64, String)> = Vec::new();
    for (i, e) in doc["test_cases"].as_array_mut().unwrap().iter_mut().enumerate() {
        let id = 9000 + i as i64;
        e["id"] = json!(id);
        made.push((id, e["title"].as_str().unwrap().to_string()));
    }
    assert_eq!(made.len() as u64, queued);
    std::fs::write(&file, doc.to_string()).unwrap();

    // upload again: the ids come back, in the same workspace's name
    s.reset().await;
    mount_pbi(&s, &made).await;
    let second = parse(&skills_upload_in(&ctx(), Some(&c), root.path(), &body).await);
    assert_eq!(second["done"], true, "{second}");
    assert_eq!(second["status"]["feature"], name.as_str(), "the same name in every answer");
    assert_eq!(second["status"]["feature_page"], "/Feature");
    // A case the design file already gave an id (the fixture has one) is not queued but is in the answer too.
    let ids: Vec<i64> = second["ado_ids"].as_object().unwrap().values().filter_map(Value::as_i64).collect();
    for (id, _) in &made {
        assert!(ids.contains(id), "{id} missing from {second}");
    }
    assert!(ids.len() as u64 >= queued);
    let reg = load(&dir).unwrap().unwrap();
    assert_eq!(reg.stages.upload.state, "done");
}

async fn mount_pbi(s: &MockServer, linked: &[(i64, String)]) {
    let relations: Vec<Value> = linked
        .iter()
        .map(|(id, _)| json!({"rel": "Microsoft.VSTS.Common.TestedBy-Forward", "url": format!("https://x/_apis/wit/workItems/{id}")}))
        .collect();
    Mock::given(method("GET"))
        .and(path(format!("/org/_apis/wit/workitems/{PBI}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": PBI, "relations": relations})))
        .mount(s)
        .await;
    let value: Vec<Value> = linked.iter().map(|(id, t)| json!({"id": id, "fields": {"System.Title": t}})).collect();
    Mock::given(method("GET"))
        .and(path("/org/_apis/wit/workitems"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"value": value})))
        .mount(s)
        .await;
}
