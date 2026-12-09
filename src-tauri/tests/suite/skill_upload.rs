//! `skill_upload`: the design's cases as the importer's JSON, the queue file,
//! and the ids read back by title. A mock Azure DevOps and a temp work root.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use v2_lib::ado::AdoClient;
use v2_lib::ai_bridge::{BridgeContext, CurrentPbi};
use v2_lib::import_parser::parse_json_text;
use v2_lib::skills::workspace::upload::{ado_ids_text, skill_upload_in, MODULE_NEEDED, SELECT_PBI_FIRST};
use v2_lib::skills::workspace::upload_map::{case_priority, case_tags, import_json, preconditions_text};
use v2_lib::skills::workspace::{file_sha, load, new_registry, read_cases, save, AttRec, WikiBlock};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const EXAMPLE: &str = include_str!("../fixtures/skills/test-cases-example.json");
const PBI: i32 = 144816;
const MODULE: &str = "Leave Management";

fn put(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn ctx(current: i32) -> BridgeContext {
    BridgeContext {
        org: "org".into(),
        project: "HRM".into(),
        current_pbi: Some(CurrentPbi { id: current, title: "A PBI".into(), project: "HRM".into() }),
        ..Default::default()
    }
}

fn two_cases() -> String {
    json!({
        "feature_slug": "document-upload",
        "common_preconditions": ["The module is active. (Code a/b.config)"],
        "topics": [{"label": "T", "cases": [
            {"id": "TC01", "title": "First case", "priority": 2, "scenario": "One.",
             "steps": [{"do": "Open it.", "expect": "It opens."}]},
            {"id": "TC02", "title": "Second case", "tags": ["regression"], "scenario": "Two.",
             "steps": [{"do": "Close it.", "expect": "It closes."}]}
        ]}]
    })
    .to_string()
}

/// A workspace folder named `feature` whose design stage is published.
fn workspace(root: &Path, cases: &str) -> PathBuf {
    let dir = root.join("feature");
    put(&dir, "test-design/test-cases.json", cases);
    let mut reg = new_registry(WikiBlock {
        organization: "https://dev.azure.com/org".into(),
        project: "HRM".into(),
        wiki: "HRM.wiki".into(),
        feature_path: "/Feature".into(),
        feature_id: 12,
    });
    let sha = file_sha(&dir.join("test-design/test-cases.json")).unwrap();
    reg.stages.design.attachments.insert("test-cases.json".into(), AttRec { name: Some("test-cases.json".into()), n: 0, sha: Some(sha) });
    save(&dir, &mut reg).unwrap();
    dir
}

/// A mock whose PBI links the given (id, title) test cases.
async fn mock_pbi(linked: &[(i64, &str)]) -> AdoClient {
    let s = MockServer::start().await;
    let relations: Vec<Value> = linked
        .iter()
        .map(|(id, _)| json!({"rel": "Microsoft.VSTS.Common.TestedBy-Forward", "url": format!("https://x/_apis/wit/workItems/{id}")}))
        .collect();
    Mock::given(method("GET"))
        .and(path(format!("/org/_apis/wit/workitems/{PBI}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": PBI, "relations": relations})))
        .mount(&s)
        .await;
    let value: Vec<Value> = linked.iter().map(|(id, t)| json!({"id": id, "fields": {"System.Title": t}})).collect();
    Mock::given(method("GET"))
        .and(path("/org/_apis/wit/workitems"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"value": value})))
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    // The server lives as long as the test needs it: leak it, a test process is short.
    std::mem::forget(s);
    c
}

fn body(extra: Value) -> String {
    let mut b = json!({"feature": "feature", "pbi": PBI});
    for (k, v) in extra.as_object().unwrap() {
        b[k] = v.clone();
    }
    b.to_string()
}

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn mapping_survives_the_real_importer() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "test-design/test-cases.json", EXAMPLE);
    let (spec, cases) = read_cases(dir.path()).unwrap();
    let spec = spec.unwrap();
    let first_two: Vec<&Value> = cases.iter().take(2).collect();
    let text = import_json(&spec, &first_two, PBI, MODULE);
    let parsed = parse_json_text(&text).unwrap();
    assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
    assert_eq!(parsed.cases.len(), 2);
    let common = "The Documents module is active.\nThe tester is signed in as an employee whose user group can see the Documents menu.";
    for (tc, src) in parsed.cases.iter().zip(&first_two) {
        assert_eq!(tc.title, src["title"].as_str().unwrap());
        assert_eq!(tc.priority, Some(src["priority"].as_i64().unwrap() as i32));
        let own: Vec<&str> = src["tags"].as_array().map(|t| t.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        let mut want: Vec<String> = own.iter().map(|s| s.to_string()).collect();
        want.extend([PBI.to_string(), "document-upload".to_string(), MODULE.to_string()]);
        assert_eq!(tc.tags, want.join("; "));
        assert_eq!(tc.module_value, MODULE);
        assert_eq!(tc.preconditions, common);
        let steps = src["steps"].as_array().unwrap();
        assert_eq!(tc.steps.len(), steps.len());
        assert_eq!(tc.steps[0].action, steps[0]["do"].as_str().unwrap());
        assert_eq!(tc.steps[0].expected, steps[0]["expect"].as_str().unwrap());
        assert_eq!(tc.update_id, None);
    }
}

#[test]
fn an_ado_id_in_the_cases_file_never_reaches_the_import() {
    let case = json!({"id": "TC9", "title": "T", "ado": 164210, "work_item_id": 5, "steps": [{"do": "a", "expect": "b"}]});
    let text = import_json(&json!({}), &[&case], PBI, MODULE);
    assert!(!text.contains("164210") && !text.contains("work_item_id"));
    assert_eq!(parse_json_text(&text).unwrap().cases[0].update_id, None);
}

#[test]
fn tags_sanitised() {
    let case = json!({"tags": ["a;b,c", "a b c", "x", "x"]});
    assert_eq!(case_tags(&case, 7, Some("slug"), "Mod"), vec!["a b c", "x", "7", "slug", "Mod"]);
    assert_eq!(case_tags(&json!({}), 0, None, ""), Vec::<String>::new());
}

#[test]
fn priority_is_a_whole_one_two_or_three() {
    for (v, want) in [(json!(1), Some(1)), (json!(3), Some(3)), (json!(4), None), (json!(0), None), (json!(2.0), None), (json!("2"), None)] {
        assert_eq!(case_priority(&json!({"priority": v})), want);
    }
    assert_eq!(case_priority(&json!({})), None);
}

#[test]
fn preconditions_strip_the_source_note_and_blanks() {
    let common = [json!("A. (Code x/y)"), json!("  "), json!("B (Knowledge KB-1 and more)")];
    let own = [json!("C (see below)"), json!(7), json!(null)];
    assert_eq!(preconditions_text(&common, &own), "A.\nB\nC (see below)\n7");
}

#[test]
fn odd_shapes_do_not_panic() {
    let cases = [
        json!({"id": 3, "title": 5, "tags": "one", "priority": 2.5, "steps": "not a list", "preconditions": 9}),
        json!({"title": "T", "steps": [null, 4, "do this", {"do": ["x"]}, {"do": "a", "expect": null}]}),
        json!("a string"),
        json!(null),
    ];
    let refs: Vec<&Value> = cases.iter().collect();
    for spec in [json!({}), json!(null), json!([1]), json!({"common_preconditions": {"a": 1}, "feature_slug": 4})] {
        let text = import_json(&spec, &refs, PBI, MODULE);
        assert!(serde_json::from_str::<Value>(&text).is_ok());
    }
}

#[test]
fn ado_ids_text_follows_file_order() {
    let cases = [json!({"id": "TC02"}), json!({"id": "TC01"}), json!({"id": "TC03"}), json!({"title": "no id"})];
    let ids: BTreeMap<String, i64> = [("TC01".to_string(), 1), ("TC02".to_string(), 2)].into();
    assert_eq!(ado_ids_text(&cases, &ids), "TC02=2, TC01=1");
    assert_eq!(ado_ids_text(&cases, &BTreeMap::new()), "");
}

#[tokio::test]
async fn wrong_pbi_selected() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    let c = mock_pbi(&[]).await;
    let (code, text) = skill_upload_in(&ctx(1), &c, root.path(), &body(json!({"pbi": 2, "module": MODULE}))).await;
    assert_eq!(code, 409, "{text}");
    assert_eq!(parse(&text)["error"], SELECT_PBI_FIRST.replace("{pbi}", "2"));
    assert!(!dir.join("upload").exists());
    // No PBI selected at all gives the same sentence.
    let mut none = ctx(1);
    none.current_pbi = None;
    let (code, _) = skill_upload_in(&none, &c, root.path(), &body(json!({"module": MODULE}))).await;
    assert_eq!(code, 409);
    assert!(!dir.join("upload").exists());
}

#[tokio::test]
async fn queues_then_returns_ids() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());

    // The PBI links no test case yet: both are queued, in a file TCM names.
    let c = mock_pbi(&[]).await;
    let (code, text) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({"module": MODULE}))).await;
    assert_eq!(code, 200, "{text}");
    let out = parse(&text);
    assert_eq!(out["queued"], 2);
    assert_eq!(out["ado_ids_text"], "");
    let file = PathBuf::from(out["file"].as_str().unwrap());
    assert_eq!(file, dir.join("upload").join(format!("pbi-{PBI}.json")));
    let parsed = parse_json_text(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
    assert_eq!(parsed.cases.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["First case", "Second case"]);
    let reg = load(&dir).unwrap().unwrap();
    assert_eq!(reg.module.as_deref(), Some(MODULE));
    assert_eq!(reg.stages.upload.pbi, Some(PBI));
    assert_eq!(reg.stages.upload.queued.len(), 2);
    assert_eq!(reg.stages.upload.state, "pending");

    // The person uploaded: the PBI now links both, found by title (case and spacing ignored).
    let c = mock_pbi(&[(41871, "  FIRST case "), (41872, "Second Case")]).await;
    let (code, text) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({}))).await;
    assert_eq!(code, 200, "{text}");
    let out = parse(&text);
    assert_eq!(out["done"], true);
    assert_eq!(out["ado_ids_text"], "TC01=41871, TC02=41872");
    assert_eq!(out["ado_ids"], json!({"TC01": 41871, "TC02": 41872}));
    let reg = load(&dir).unwrap().unwrap();
    assert_eq!(reg.stages.upload.cases.get("TC01"), Some(&41871));
    assert_eq!(reg.stages.upload.cases.get("TC02"), Some(&41872));
    assert_eq!(reg.stages.upload.state, "done");
    assert!(reg.stages.upload.queued.is_empty());
}

#[tokio::test]
async fn a_waiting_queue_is_not_rewritten_and_a_missing_file_is() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    let c = mock_pbi(&[]).await;
    let (code, _) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({"module": MODULE}))).await;
    assert_eq!(code, 200);
    let file = dir.join("upload").join(format!("pbi-{PBI}.json"));
    put(&dir, &format!("upload/pbi-{PBI}.json"), "marker");

    // Still waiting: the file stays as it is, and the answer says so.
    let (code, text) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({}))).await;
    assert_eq!(code, 200, "{text}");
    assert_eq!(parse(&text)["queued"], 2);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "marker");

    // The person removed the file without uploading: the cases are queued again.
    std::fs::remove_file(&file).unwrap();
    let (code, text) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({}))).await;
    assert_eq!(code, 200, "{text}");
    assert!(parse_json_text(&std::fs::read_to_string(&file).unwrap()).unwrap().cases.len() == 2);
}

#[tokio::test]
async fn a_queued_value_from_the_registry_is_not_trusted() {
    for bad in ["../outside.json", "..\\outside.json", "upload/../../outside.json", "C:/outside.json", "upload/other.json", "upload/pbi-9.json", "/etc/x", "upload"] {
        let root = tempfile::tempdir().unwrap();
        let dir = workspace(root.path(), &two_cases());
        put(root.path(), "outside.json", "keep");
        let mut reg = load(&dir).unwrap().unwrap();
        reg.stages.upload.queued.insert("TC01".into(), bad.to_string());
        save(&dir, &mut reg).unwrap();
        let c = mock_pbi(&[]).await;
        let (code, text) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({"module": MODULE}))).await;
        assert_eq!(code, 400, "{bad}: {text}");
        assert!(!text.contains("outside") && !text.contains(&*root.path().to_string_lossy()), "{text}");
        assert_eq!(std::fs::read_to_string(root.path().join("outside.json")).unwrap(), "keep");
        assert!(!dir.join("upload").exists(), "{bad}");
    }
}

#[tokio::test]
async fn the_registry_cannot_choose_the_pbi() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    let mut reg = load(&dir).unwrap().unwrap();
    reg.stages.upload.pbi = Some(PBI);
    save(&dir, &mut reg).unwrap();
    // Another PBI is selected and asked for: refused, whatever the registry holds.
    let c = mock_pbi(&[]).await;
    let (code, text) = skill_upload_in(&ctx(7), &c, root.path(), &body(json!({"pbi": 7, "module": MODULE}))).await;
    assert_eq!(code, 409, "{text}");
    assert!(parse(&text)["error"].as_str().unwrap().contains(&format!("uploaded for PBI {PBI}: use that PBI")));
    assert!(!dir.join("upload").exists());
}

#[tokio::test]
async fn a_module_is_needed_and_is_kept() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    let c = mock_pbi(&[]).await;
    let (code, text) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({}))).await;
    assert_eq!(code, 400);
    assert_eq!(parse(&text)["error"], MODULE_NEEDED);
    assert!(load(&dir).unwrap().unwrap().module.is_none());
    let (code, _) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({"module": "  Leave Management "}))).await;
    assert_eq!(code, 200);
    assert_eq!(load(&dir).unwrap().unwrap().module.as_deref(), Some(MODULE));
    // Kept: the next call needs no module.
    let (code, _) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({}))).await;
    assert_eq!(code, 200);
}

#[tokio::test]
async fn a_broken_cases_file_gives_one_sentence() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), "{ not json");
    let c = mock_pbi(&[]).await;
    let (code, text) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({"module": MODULE}))).await;
    assert_eq!(code, 400, "{text}");
    assert_eq!(parse(&text)["error"], "test-design/test-cases.json is not valid JSON.");
    assert!(!dir.join("upload").exists());

    // A file with no case in it.
    let root = tempfile::tempdir().unwrap();
    workspace(root.path(), r#"{"topics": []}"#);
    let (code, text) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({"module": MODULE}))).await;
    assert_eq!(code, 400, "{text}");
}

#[tokio::test]
async fn an_unpublished_design_is_blocked_and_another_org_refused() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    let c = mock_pbi(&[]).await;
    put(&dir, "test-design/test-cases.json", &two_cases().replace("First case", "Edited"));
    let (code, text) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({"module": MODULE}))).await;
    assert_eq!(code, 409, "{text}");
    assert!(text.contains("Cannot upload the test cases: the test design is drafted: publish it first"), "{text}");

    let root = tempfile::tempdir().unwrap();
    workspace(root.path(), &two_cases());
    let mut other = ctx(PBI);
    other.org = "another".into();
    let (code, text) = skill_upload_in(&other, &c, root.path(), &body(json!({"module": MODULE}))).await;
    assert_eq!(code, 400, "{text}");
    assert!(text.contains("another organization"), "{text}");
}

#[tokio::test]
async fn bad_requests_and_a_bad_feature_are_refused() {
    let root = tempfile::tempdir().unwrap();
    let c = mock_pbi(&[]).await;
    for b in ["not json", r#"{"feature":"feature"}"#, r#"{"feature":"feature","pbi":"x"}"#, r#"{"feature":"feature","pbi":-1}"#] {
        let (code, _) = skill_upload_in(&ctx(PBI), &c, root.path(), b).await;
        assert_eq!(code, 400, "{b}");
    }
    let (code, _) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({"feature": "../x"}))).await;
    assert_eq!(code, 400);
    let (code, _) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({}))).await;
    assert_eq!(code, 404);
}
