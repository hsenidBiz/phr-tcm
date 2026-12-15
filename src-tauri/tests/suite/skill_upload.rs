//! `skill_upload`: the design's cases as the importer's JSON, the queue file,
//! and the ids read back by title. A mock Azure DevOps and a temp work root.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use v2_lib::ado::AdoClient;
use v2_lib::ai_bridge::{BridgeContext, CurrentPbi};
use v2_lib::import_parser::parse_json_text;
use v2_lib::skills::draw::MAX_LAYOUT_BYTES;
use v2_lib::skills::workspace::upload::{ado_ids_text, skill_upload_in, MODULE_NEEDED, SELECT_PBI_FIRST};
use v2_lib::skills::workspace::upload_map::{case_priority, case_tags, common_tags, import_json, preconditions_text};
use v2_lib::skills::workspace::upload_restamp::legacy_entry;
use v2_lib::skills::workspace::{file_sha, load, new_registry, read_cases, read_cases_expanded, save, text_sha, AttRec, WikiBlock};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const EXAMPLE: &str = include_str!("../fixtures/skills/test-cases-example.json");
pub(crate) const PBI: i32 = 144816;
pub(crate) const MODULE: &str = "Leave Management";

fn put(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

pub(crate) fn ctx(current: i32) -> BridgeContext {
    BridgeContext {
        org: "org".into(),
        project: "HRM".into(),
        current_pbi: Some(CurrentPbi { id: current, title: "A PBI".into(), project: "HRM".into() }),
        ..Default::default()
    }
}

pub(crate) fn two_cases() -> String {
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
pub(crate) fn workspace(root: &Path, cases: &str) -> PathBuf {
    let dir = root.join("feature");
    put(&dir, "test-design/test-cases.json", cases);
    let mut reg = new_registry(WikiBlock {
        organization: "https://dev.azure.com/org".into(),
        project: "HRM".into(),
        wiki: "HRM.wiki".into(),
        feature_path: "/Feature".into(),
        feature_id: 12.into(),
    });
    reg.inputs.push(v2_lib::skills::workspace::Input {
        kind: "requirement".into(),
        page: "/Feature/Requirement".into(),
        file: "requirement/requirement.md".into(),
        version: None,
        attachments: Vec::new(),
    });
    let sha = file_sha(&dir.join("test-design/test-cases.json")).unwrap();
    reg.stages.design.attachments.insert("test-cases.json".into(), AttRec { name: Some("test-cases.json".into()), n: 0, sha: Some(sha) });
    save(&dir, &mut reg).unwrap();
    dir
}

/// A mock whose PBI links the given (id, title) test cases. Keep the server while the client is used.
pub(crate) async fn mock_pbi(linked: &[(i64, &str)]) -> (MockServer, AdoClient) {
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
    (s, c)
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
        let feature = spec["feature"].as_str().unwrap();
        let layer = spec["topics"][0]["label"].as_str().unwrap().trim();
        assert_eq!(tc.title, format!("{feature} | {layer} | {}", src["title"].as_str().unwrap().trim()));
        assert_eq!(src["_title"], tc.title.as_str());
        assert_eq!(tc.priority, Some(src["priority"].as_i64().unwrap() as i32));
        let own: Vec<&str> = src["tags"].as_array().map(|t| t.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        let mut want: Vec<String> = own.iter().map(|s| s.to_string()).collect();
        want.extend(src["_uacs"].as_array().unwrap().iter().map(|u| format!("RTM/{}", u.as_str().unwrap())));
        want.push(PBI.to_string());
        want.push(spec["module"].as_str().unwrap_or(MODULE).to_string());
        want.push("document-upload".to_string());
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
fn tags_keep_their_order_and_a_name_cannot_split_one() {
    let case = json!({"tags": ["a;b,c", "a b c", "x", "x"], "_uacs": ["UAC 1.1", "UAC 1.1", "U;2"]});
    let common = common_tags(&json!({"feature_slug": "slug", "area_slug": "area"}), 7, "Mod");
    assert_eq!(common, vec!["7", "Mod", "slug"]);
    assert_eq!(case_tags(&case, &common), vec!["a b c", "x", "RTM/UAC 1.1", "RTM/U 2", "7", "Mod", "slug"]);
    assert_eq!(case_tags(&json!({}), &common_tags(&json!({}), 0, "")), Vec::<String>::new());
    // The test design's Module wins the tag over the workspace's.
    assert_eq!(common_tags(&json!({"module": "Documents"}), 7, "Mod"), vec!["7", "Documents"]);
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

fn queue_file(dir: &Path) -> PathBuf {
    dir.join("upload").join(format!("pbi-{PBI}.json"))
}

pub(crate) fn read_queue(dir: &Path) -> Value {
    parse(&std::fs::read_to_string(queue_file(dir)).unwrap())
}

/// What TCM's queue does after an upload: stamp the created id into the owning entry.
fn stamp(dir: &Path, design_id: &str, id: i64) {
    let mut doc = read_queue(dir);
    for e in doc["test_cases"].as_array_mut().unwrap() {
        if e["design_id"] == design_id {
            e["id"] = json!(id);
        }
    }
    std::fs::write(queue_file(dir), doc.to_string()).unwrap();
}

async fn first_call(root: &Path) -> Value {
    let (_s, c) = mock_pbi(&[]).await;
    let (code, text) = skill_upload_in(&ctx(PBI), &c, root, &body(json!({"module": MODULE}))).await;
    assert_eq!(code, 200, "{text}");
    parse(&text)
}

async fn call(root: &Path, linked: &[(i64, &str)]) -> (u16, Value) {
    let (_s, c) = mock_pbi(linked).await;
    let (code, text) = skill_upload_in(&ctx(PBI), &c, root, &body(json!({}))).await;
    (code, parse(&text))
}

#[tokio::test]
async fn wrong_pbi_selected() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    let (_s, c) = mock_pbi(&[]).await;
    let (code, text) = skill_upload_in(&ctx(1), &c, root.path(), &body(json!({"pbi": 2, "module": MODULE}))).await;
    assert_eq!(code, 409, "{text}");
    assert_eq!(parse(&text)["error"], SELECT_PBI_FIRST.replace("{pbi}", "2"));
    assert!(!dir.join("upload").exists());
    let mut none = ctx(1);
    none.current_pbi = None;
    let (code, _) = skill_upload_in(&none, &c, root.path(), &body(json!({"module": MODULE}))).await;
    assert_eq!(code, 409);
    assert!(!dir.join("upload").exists());
}

#[tokio::test]
async fn queues_then_returns_ids_by_exact_mapping() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    let out = first_call(root.path()).await;
    assert_eq!(out["queued"], 2);
    assert_eq!(out["waiting"], 0);
    assert_eq!(out["ado_ids_text"], "");
    assert_eq!(PathBuf::from(out["file"].as_str().unwrap()), queue_file(&dir));
    let text = std::fs::read_to_string(queue_file(&dir)).unwrap();
    let parsed = parse_json_text(&text).unwrap();
    assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
    assert_eq!(parsed.cases.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["T | First case", "T | Second case"]);
    let doc = parse(&text);
    assert_eq!(doc["test_cases"][0]["design_id"], "TC01");
    assert_eq!(doc["test_cases"][1]["design_id"], "TC02");
    let reg = load(&dir).unwrap().unwrap();
    assert_eq!(reg.module.as_deref(), Some(MODULE));
    assert_eq!(reg.stages.upload.pbi, None, "no case exists yet");
    assert_eq!(reg.stages.upload.queued.len(), 2);

    // The person uploaded; the queue stamped the ids. The titles on the PBI were then edited, which does not matter.
    stamp(&dir, "TC01", 41871);
    stamp(&dir, "TC02", 41872);
    let (code, out) = call(root.path(), &[(41871, "renamed one"), (41872, "renamed two")]).await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(out["done"], true);
    assert_eq!(out["ado_ids_text"], "TC01=41871, TC02=41872");
    assert_eq!(out["ado_ids"], json!({"TC01": 41871, "TC02": 41872}));
    let reg = load(&dir).unwrap().unwrap();
    assert_eq!(reg.stages.upload.cases.get("TC01"), Some(&41871));
    assert_eq!(reg.stages.upload.state, "done");
    assert_eq!(reg.stages.upload.pbi, Some(PBI));
    assert!(reg.stages.upload.queued.is_empty());
}

#[tokio::test]
async fn an_unrelated_same_title_case_is_reported_not_adopted() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    first_call(root.path()).await;
    let (code, out) = call(root.path(), &[(555, "  t | FIRST case ")]).await;
    assert_eq!(code, 200, "{out}");
    assert!(out.get("done").is_none());
    assert_eq!(out["waiting"], 2);
    assert_eq!(out["same_title_on_pbi"], json!([{"case": "TC01", "ado_id": 555}]));
    assert!(out["same_title_note"].as_str().unwrap().contains("duplicate warning"));
    assert!(load(&dir).unwrap().unwrap().stages.upload.cases.is_empty());
}

#[tokio::test]
async fn a_stamped_id_the_pbi_does_not_link_is_not_adopted() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    first_call(root.path()).await;
    stamp(&dir, "TC01", 999);
    let (code, out) = call(root.path(), &[(41872, "x")]).await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(out["unlinked_ids"], json!([{"case": "TC01", "ado_id": 999}]));
    assert!(load(&dir).unwrap().unwrap().stages.upload.cases.is_empty());
}

#[tokio::test]
async fn an_id_held_by_another_case_is_not_adopted_twice() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    first_call(root.path()).await;
    stamp(&dir, "TC01", 41871);
    stamp(&dir, "TC02", 41871);
    let (code, out) = call(root.path(), &[(41871, "x")]).await;
    assert_eq!(code, 200, "{out}");
    let reg = load(&dir).unwrap().unwrap();
    assert_eq!(reg.stages.upload.cases.get("TC01"), Some(&41871));
    assert_eq!(reg.stages.upload.cases.get("TC02"), None);
    assert_eq!(out["unlinked_ids"], json!([{"case": "TC02", "ado_id": 41871}]));
}

#[tokio::test]
async fn design_cases_with_the_same_title_are_refused() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases().replace("Second case", " FIRST Case"));
    let (_s, c) = mock_pbi(&[]).await;
    let (code, text) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({"module": MODULE}))).await;
    assert_eq!(code, 400, "{text}");
    assert!(text.contains("same title"), "{text}");
    assert!(!dir.join("upload").exists());
}

#[tokio::test]
async fn an_edited_entry_survives_and_only_new_cases_are_appended() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    first_call(root.path()).await;
    // The person edits an entry in the queue (written through to the file) and the design gains a case.
    let mut doc = read_queue(&dir);
    doc["test_cases"][0]["title"] = json!("Edited by hand");
    doc["test_cases"][0]["extra_key"] = json!("kept");
    std::fs::write(queue_file(&dir), doc.to_string()).unwrap();
    let three = json!({"feature_slug": "document-upload", "topics": [{"cases": [
        {"id": "TC01", "title": "First case", "steps": [{"do": "a", "expect": "b"}]},
        {"id": "TC02", "title": "Second case", "steps": [{"do": "a", "expect": "b"}]},
        {"id": "TC03", "title": "Third case", "steps": [{"do": "a", "expect": "b"}]}]}]})
    .to_string();
    republish(&dir, &three);
    let (code, out) = call(root.path(), &[]).await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(out["queued"], 1);
    assert_eq!(out["waiting"], 2);
    let doc = read_queue(&dir);
    let list = doc["test_cases"].as_array().unwrap();
    assert_eq!(list.len(), 3);
    assert_eq!(list[0]["title"], "Edited by hand");
    assert_eq!(list[0]["extra_key"], "kept");
    assert_eq!(list[2]["design_id"], "TC03");
}

/// Replace the design's cases and record the new file as published.
fn republish(dir: &Path, cases: &str) {
    put(dir, "test-design/test-cases.json", cases);
    let mut reg = load(dir).unwrap().unwrap();
    let sha = file_sha(&dir.join("test-design/test-cases.json")).unwrap();
    reg.stages.design.attachments.insert("test-cases.json".into(), AttRec { name: Some("test-cases.json".into()), n: 0, sha: Some(sha) });
    save(dir, &mut reg).unwrap();
}

#[tokio::test]
async fn a_removed_entry_is_reported_once_and_not_requeued_by_that_call() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    first_call(root.path()).await;
    let mut doc = read_queue(&dir);
    doc["test_cases"].as_array_mut().unwrap().remove(1);
    std::fs::write(queue_file(&dir), doc.to_string()).unwrap();
    let (_, out) = call(root.path(), &[]).await;
    assert_eq!(out["removed_from_queue"], json!(["TC02"]));
    assert_eq!(out["queued"], 0);
    assert_eq!(out["waiting"], 1);
    assert_eq!(read_queue(&dir)["test_cases"].as_array().unwrap().len(), 1);
    // Called again, it is a new case and goes back in.
    let (_, out) = call(root.path(), &[]).await;
    assert!(out.get("removed_from_queue").is_none());
    assert_eq!(out["queued"], 1);
    assert_eq!(read_queue(&dir)["test_cases"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn a_case_changed_after_queueing_is_reported() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    first_call(root.path()).await;
    let (_, out) = call(root.path(), &[]).await;
    assert!(out.get("changed_since_queued").is_none());
    republish(&dir, &two_cases().replace("Open it.", "Open it differently."));
    let (_, out) = call(root.path(), &[]).await;
    assert_eq!(out["changed_since_queued"], json!(["TC01"]));
    assert!(out["changed_note"].as_str().unwrap().contains("old text"));
    assert_eq!(out["waiting"], 2);
}

#[tokio::test]
async fn an_unreadable_queued_file_gives_one_sentence() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    put(&dir, &format!("upload/pbi-{PBI}.json"), "{ nope");
    let (_s, c) = mock_pbi(&[]).await;
    let (code, text) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({"module": MODULE}))).await;
    assert_eq!(code, 400, "{text}");
    assert!(text.contains("could not be read: it is not valid JSON"), "{text}");
    assert_eq!(std::fs::read_to_string(queue_file(&dir)).unwrap(), "{ nope");
}

#[tokio::test]
async fn a_queued_value_from_the_registry_is_never_a_path() {
    for bad in ["../outside.json", "..\\outside.json", "C:/outside.json", "/etc/x", "upload"] {
        let root = tempfile::tempdir().unwrap();
        let dir = workspace(root.path(), &two_cases());
        put(root.path(), "outside.json", "keep");
        let mut reg = load(&dir).unwrap().unwrap();
        reg.stages.upload.queued.insert("TC01".into(), bad.to_string());
        save(&dir, &mut reg).unwrap();
        let out = first_call(root.path()).await;
        assert_eq!(PathBuf::from(out["file"].as_str().unwrap()), queue_file(&dir), "{bad}");
        assert_eq!(std::fs::read_to_string(root.path().join("outside.json")).unwrap(), "keep");
    }
}

#[tokio::test]
async fn the_registry_cannot_choose_the_pbi() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    let mut reg = load(&dir).unwrap().unwrap();
    reg.stages.upload.pbi = Some(PBI);
    reg.stages.upload.cases.insert("TC01".into(), 5);
    save(&dir, &mut reg).unwrap();
    let (_s, c) = mock_pbi(&[]).await;
    let (code, text) = skill_upload_in(&ctx(7), &c, root.path(), &body(json!({"pbi": 7, "module": MODULE}))).await;
    assert_eq!(code, 409, "{text}");
    assert!(parse(&text)["error"].as_str().unwrap().contains(&format!("its cases go to PBI {PBI}")));
    assert!(!dir.join("upload").exists());
}

#[tokio::test]
async fn a_recorded_pbi_with_no_cases_still_holds_the_queue_to_that_pbi() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    let mut reg = load(&dir).unwrap().unwrap();
    reg.stages.upload.pbi = Some(1);
    reg.stages.upload.queued.insert("TC01".into(), "1:abc".into());
    save(&dir, &mut reg).unwrap();
    let (_s, c) = mock_pbi(&[]).await;
    let (code, text) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({"module": MODULE}))).await;
    assert_eq!(code, 409, "{text}");
    assert!(parse(&text)["error"].as_str().unwrap().contains("its cases go to PBI 1"));
    let reg = load(&dir).unwrap().unwrap();
    assert_eq!(reg.stages.upload.queued.get("TC01").map(String::as_str), Some("1:abc"));
    assert!(!dir.join("upload").exists());
}

#[tokio::test]
async fn a_module_is_needed_and_is_kept() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    let (_s, c) = mock_pbi(&[]).await;
    let (code, text) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({}))).await;
    assert_eq!(code, 400);
    assert_eq!(parse(&text)["error"], MODULE_NEEDED);
    assert!(load(&dir).unwrap().unwrap().module.is_none());
    let (code, _) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({"module": "  Leave Management "}))).await;
    assert_eq!(code, 200);
    assert_eq!(load(&dir).unwrap().unwrap().module.as_deref(), Some(MODULE));
    let (code, _) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({}))).await;
    assert_eq!(code, 200);
    // A long module is refused from the registry too.
    let mut reg = load(&dir).unwrap().unwrap();
    reg.module = Some("m".repeat(201));
    save(&dir, &mut reg).unwrap();
    let (code, _) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({}))).await;
    assert_eq!(code, 400);
}

#[tokio::test]
async fn a_broken_or_oversized_cases_file_gives_one_sentence() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), "{ not json");
    let (_s, c) = mock_pbi(&[]).await;
    let (code, text) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({"module": MODULE}))).await;
    assert_eq!(code, 400, "{text}");
    assert_eq!(parse(&text)["error"], "test-design/test-cases.json is not valid JSON.");
    assert!(!dir.join("upload").exists());

    let root = tempfile::tempdir().unwrap();
    workspace(root.path(), &format!("{}{}", two_cases(), " ".repeat(MAX_LAYOUT_BYTES + 1)));
    let (code, text) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({"module": MODULE}))).await;
    assert_eq!(code, 400, "{text}");
    assert_eq!(parse(&text)["error"], "test-design/test-cases.json is too big to read.");

    let root = tempfile::tempdir().unwrap();
    workspace(root.path(), r#"{"topics": []}"#);
    let (code, text) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({"module": MODULE}))).await;
    assert_eq!(code, 400, "{text}");
}

#[tokio::test]
async fn an_unpublished_design_is_blocked_and_another_org_refused() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    let (_s, c) = mock_pbi(&[]).await;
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
    let (_s, c) = mock_pbi(&[]).await;
    for b in ["not json", r#"{"feature":"feature","pbi":"x"}"#, r#"{"feature":"feature","pbi":-1}"#] {
        let (code, _) = skill_upload_in(&ctx(PBI), &c, root.path(), b).await;
        assert_eq!(code, 400, "{b}");
    }
    let (code, _) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({"feature": "../x"}))).await;
    assert_eq!(code, 400);
    let (code, _) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({}))).await;
    assert_eq!(code, 404);
    // No pbi and no workspace: the same refusal, before any PBI is looked for.
    let (code, _) = skill_upload_in(&ctx(PBI), &c, root.path(), r#"{"feature":"feature"}"#).await;
    assert_eq!(code, 404);
}

#[tokio::test]
async fn a_queued_file_whose_cases_are_not_a_list_gets_the_new_entries_anyway() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    put(&dir, &format!("upload/pbi-{PBI}.json"), r#"{"test_cases": "oops", "other": 1}"#);
    let out = first_call(root.path()).await;
    assert_eq!(out["queued"], 2, "{out}");
    let doc = read_queue(&dir);
    assert_eq!(doc["other"], 1, "the file's own fields stay");
    assert_eq!(doc["test_cases"].as_array().unwrap().len(), 2, "{doc}");
    // The next call sees the entries waiting, not removed from the queue.
    let (_s, c) = mock_pbi(&[]).await;
    let (code, text) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({}))).await;
    assert_eq!(code, 200, "{text}");
    let again = parse(&text);
    assert_eq!(again["waiting"], 2, "{again}");
    assert!(again.get("removed_from_queue").is_none(), "{again}");
}

fn full_cases() -> String {
    json!({
        "module": "Documents", "feature": "Document upload ", "area": "My Documents",
        "feature_slug": "document-upload", "area_slug": "my-documents",
        "topics": [{"label": "T", "uac": ["UAC 1.1"], "cases": [
            {"id": "TC01", "title": " Verify a PDF is accepted", "uac": ["UAC 1.1", "UAC 1.2"],
             "tags": ["functional", "smoke", "regression", "To Be Automated"],
             "steps": [{"do": "Open it.", "expect": "It opens."}]}
        ]}]
    })
    .to_string()
}

#[tokio::test]
async fn no_plan_and_no_suite_creates_both_then_the_linked_test_cases() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &full_cases());
    let out = first_call(root.path()).await;
    assert_eq!(out["queued"], 1);
    let entry = &read_queue(&dir)["test_cases"][0];
    assert_eq!(entry["title"], "Document upload | T | Verify a PDF is accepted");
    assert_eq!(
        entry["tags"],
        format!("functional; smoke; regression; To Be Automated; RTM/UAC 1.1; RTM/UAC 1.2; {PBI}; Documents; document-upload")
    );
    assert_eq!(entry["module"], MODULE);
}

#[tokio::test]
async fn the_same_full_title_on_the_pbi_is_reported_by_full_title() {
    let root = tempfile::tempdir().unwrap();
    workspace(root.path(), &full_cases());
    first_call(root.path()).await;
    // A short title is not the case's title any more; the full one is.
    let (_, out) = call(root.path(), &[(555, "Verify a PDF is accepted")]).await;
    assert!(out.get("same_title_on_pbi").is_none(), "{out}");
    let (_, out) = call(root.path(), &[(556, "  DOCUMENT UPLOAD | t | verify a pdf is accepted ")]).await;
    assert_eq!(out["same_title_on_pbi"], json!([{"case": "TC01", "ado_id": 556}]));
}

#[tokio::test]
async fn the_same_full_title_twice_in_the_design_is_still_refused() {
    let root = tempfile::tempdir().unwrap();
    let cases = json!({"feature": "F", "topics": [{"label": "T", "cases": [
        {"id": "TC01", "title": "Same", "steps": []}, {"id": "TC02", "title": "same", "steps": []}]}]});
    workspace(root.path(), &cases.to_string());
    let (_s, c) = mock_pbi(&[]).await;
    let (code, _) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({"module": MODULE}))).await;
    assert_eq!(code, 400, "the same full title is still refused");
}

#[tokio::test]
async fn the_answer_names_the_common_tags_and_a_module_mismatch() {
    let root = tempfile::tempdir().unwrap();
    workspace(root.path(), &full_cases());
    let out = first_call(root.path()).await;
    assert_eq!(out["common_tags"], json!([PBI.to_string(), "Documents", "document-upload"]));
    let note = out["notes"][0].as_str().unwrap();
    assert_eq!(
        note,
        format!("The test design names the Module Documents and the workspace {MODULE}. The Module field gets the workspace's, the tag gets the test design's")
    );
    // No mismatch, no note.
    let root2 = tempfile::tempdir().unwrap();
    workspace(root2.path(), &full_cases().replace("Documents", MODULE));
    let out = first_call(root2.path()).await;
    assert_eq!(out["notes"], json!([]));
}

#[tokio::test]
async fn a_file_still_holding_step_blocks_uploads_full_steps() {
    let root = tempfile::tempdir().unwrap();
    let cases = json!({
        "feature_slug": "document-upload",
        "blocks": {"OPEN": [{"do": "Open it.", "expect": "It opens."}]},
        "topics": [{"label": "T", "cases": [
            {"id": "TC01", "title": "First case", "scenario": "One.",
             "steps": [{"use": "OPEN"}, {"do": "Close it.", "expect": "It closes."}]}
        ]}]
    })
    .to_string();
    let dir = workspace(root.path(), &cases);
    let (_s, c) = mock_pbi(&[]).await;
    let (code, text) = skill_upload_in(&ctx(PBI), &c, root.path(), &body(json!({"module": MODULE}))).await;
    assert_eq!(code, 200, "{text}");
    let entry = read_queue(&dir)["test_cases"][0].clone();
    let steps = entry["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 2, "{entry}");
    assert_eq!(steps[0]["action"], "Open it.");
    assert_eq!(steps[0]["expected"], "It opens.");
}

/// A design from before the Area left the titles: it still names an Area and an Area slug.
fn design_with_an_area() -> String {
    let mut d: Value = parse(&two_cases());
    d["feature"] = json!("Document upload");
    d["area"] = json!("My Documents");
    d["area_slug"] = json!("my-documents");
    d["topics"][0]["label"] = json!("Uploads");
    d.to_string()
}

/// The stamp the registry holds for an entry: `<pbi>:<sha of its JSON>`.
fn stamp_of(entry: &Value) -> String {
    format!("{PBI}:{}", text_sha(&entry.to_string()))
}

/// Queue file and registry as 2.5.3-beta.23 left them: every case under its old title.
fn queued_the_old_way(dir: &Path) -> Vec<Value> {
    let (spec, cases) = read_cases_expanded(dir).unwrap();
    let spec = spec.unwrap();
    let old: Vec<Value> = cases.iter().map(|c| legacy_entry(&spec, c, PBI, MODULE)).collect();
    put(dir, &format!("upload/pbi-{PBI}.json"), &(serde_json::to_string_pretty(&json!({ "test_cases": old })).unwrap() + "\n"));
    let mut reg = load(dir).unwrap().unwrap();
    reg.module = Some(MODULE.into());
    for (case, entry) in cases.iter().zip(&old) {
        reg.stages.upload.queued.insert(case["id"].as_str().unwrap().into(), stamp_of(entry));
    }
    save(dir, &mut reg).unwrap();
    old
}

#[test]
fn the_legacy_entry_is_what_2_5_3_beta_23_built() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "test-design/test-cases.json", &design_with_an_area());
    let (spec, cases) = read_cases_expanded(dir.path()).unwrap();
    let spec = spec.unwrap();
    let first = legacy_entry(&spec, &cases[0], PBI, MODULE);
    assert_eq!(first["title"], "Document upload | My Documents | First case");
    assert_eq!(first["tags"], "144816; Leave Management; document-upload; my-documents");
    let second = legacy_entry(&spec, &cases[1], PBI, MODULE);
    assert_eq!(second["title"], "Document upload | My Documents | Second case");
    assert_eq!(second["tags"], "regression; 144816; Leave Management; document-upload; my-documents");
    // Only the title and the tags differ from what is built now.
    let now = v2_lib::skills::workspace::upload_map::entry_for(&spec, &cases[0], PBI, MODULE);
    assert_eq!(now["title"], "Document upload | Uploads | First case");
    assert_eq!(now["tags"], "144816; Leave Management; document-upload");
    for key in ["steps", "preconditions", "reviewer_notes", "design_id", "module", "priority"] {
        assert_eq!(first[key], now[key], "{key}");
    }
}

#[tokio::test]
async fn a_case_queued_under_the_old_title_takes_the_new_one_and_is_not_changed() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &design_with_an_area());
    let old = queued_the_old_way(&dir);
    assert_eq!(old[0]["title"], "Document upload | My Documents | First case");

    let (code, out) = call(root.path(), &[]).await;
    assert_eq!(code, 200, "{out}");
    assert!(out["changed_since_queued"].as_array().map_or(true, |a| a.is_empty()), "{out}");
    assert_eq!(out["waiting"], 2);
    let q = read_queue(&dir);
    assert_eq!(q["test_cases"][0]["title"], "Document upload | Uploads | First case");
    assert_eq!(q["test_cases"][1]["title"], "Document upload | Uploads | Second case");
    assert!(!q["test_cases"][0]["tags"].as_str().unwrap().contains("my-documents"));
    assert!(!q["test_cases"][1]["tags"].as_str().unwrap().contains("my-documents"));
    let reg = load(&dir).unwrap().unwrap();
    assert_eq!(reg.stages.upload.queued["TC01"], stamp_of(&q["test_cases"][0]));
    assert!(reg.ledger.iter().any(|l| l.contains("upload: 2 queued test case(s) took the new title")), "{:?}", reg.ledger);

    // It runs once: the next call finds stamps that already match and leaves the file alone.
    let bytes = std::fs::read(queue_file(&dir)).unwrap();
    let (_, again) = call(root.path(), &[]).await;
    assert!(again["changed_since_queued"].as_array().map_or(true, |a| a.is_empty()), "{again}");
    assert_eq!(std::fs::read(queue_file(&dir)).unwrap(), bytes);
}

#[tokio::test]
async fn a_queued_case_edited_after_queueing_is_left_for_the_changed_check() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &design_with_an_area());
    queued_the_old_way(&dir);
    // The person edited TC01's steps in the queue; TC02 is as TCM wrote it.
    let mut doc = read_queue(&dir);
    doc["test_cases"][0]["steps"][0]["action"] = json!("Open it another way.");
    std::fs::write(queue_file(&dir), doc.to_string()).unwrap();

    let (code, out) = call(root.path(), &[]).await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(out["changed_since_queued"], json!(["TC01"]));
    let q = read_queue(&dir);
    assert_eq!(q["test_cases"][0], doc["test_cases"][0], "the edited entry is untouched");
    assert_eq!(q["test_cases"][0]["title"], "Document upload | My Documents | First case");
    assert_eq!(q["test_cases"][1]["title"], "Document upload | Uploads | Second case");
}

#[tokio::test]
async fn a_file_re_stamped_before_its_stamp_was_saved_only_resets_the_stamp() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &design_with_an_area());
    let old = queued_the_old_way(&dir);
    // A call that failed after writing the file: the entries are the new ones, the registry still holds the legacy stamps.
    let (spec, cases) = read_cases_expanded(&dir).unwrap();
    let spec = spec.unwrap();
    let new: Vec<Value> = cases.iter().map(|c| v2_lib::skills::workspace::upload_map::entry_for(&spec, c, PBI, MODULE)).collect();
    put(&dir, &format!("upload/pbi-{PBI}.json"), &(serde_json::to_string_pretty(&json!({ "test_cases": new })).unwrap() + "\n"));
    assert_eq!(load(&dir).unwrap().unwrap().stages.upload.queued["TC01"], stamp_of(&old[0]));
    let bytes = std::fs::read(queue_file(&dir)).unwrap();

    let (code, out) = call(root.path(), &[]).await;
    assert_eq!(code, 200, "{out}");
    assert!(out["changed_since_queued"].as_array().map_or(true, |a| a.is_empty()), "{out}");
    let reg = load(&dir).unwrap().unwrap();
    assert_eq!(reg.stages.upload.queued["TC01"], stamp_of(&new[0]));
    assert_eq!(reg.stages.upload.queued["TC02"], stamp_of(&new[1]));
    assert_eq!(std::fs::read(queue_file(&dir)).unwrap(), bytes, "no file write is needed");
}
