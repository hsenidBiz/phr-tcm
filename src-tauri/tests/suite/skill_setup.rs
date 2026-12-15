//! `skill_setup` and `skill_status`: the plan and apply on hand-built
//! snapshots, and the whole route against a mock wiki.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;
use v2_lib::ado::wiki_read::{TreeNode, VersionedPage};
use v2_lib::skills::workspace::sorting::{safe_name, Placed};
use v2_lib::ado::AdoClient;
use v2_lib::skills::workspace::setup_read::{skill_setup_in, skill_status_in};
use v2_lib::skills::workspace::{
    apply_setup, load, new_registry, pick_folder, plan_setup, Document, Input, Prefer, Registry, SetupPlan, Snapshot,
    WikiBlock,
    REGISTRY,
};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TODAY: &str = "2026-12-09";

fn vp(path: &str, id: i64, content: &str, version: &str) -> VersionedPage {
    VersionedPage { path: path.into(), id: Some(id), content: content.into(), version: Some(version.into()) }
}

fn block() -> WikiBlock {
    WikiBlock {
        organization: "https://dev.azure.com/org".into(),
        project: "HRM".into(),
        wiki: "HRM.wiki".into(),
        feature_path: "/Feature".into(),
        feature_id: 1234.into(),
    }
}

/// A snapshot of hand-built documents (kind, page path, text, version), named the way setup names them:
/// the page's own name in its kind's folder, with ` (n)` after a name already taken.
fn snap(inputs: &[(&str, &str, &str, &str)]) -> Snapshot {
    let mut taken = std::collections::BTreeSet::new();
    let mut kinds: Vec<&str> = Vec::new();
    let docs = inputs
        .iter()
        .map(|(k, p, c, v)| {
            if !kinds.contains(k) {
                kinds.push(k);
            }
            let name = safe_name(p.rsplit('/').next().unwrap()).unwrap();
            let mut file = format!("{k}/{name}.md");
            let mut n = 2;
            while !taken.insert(file.to_lowercase()) {
                file = format!("{k}/{name} ({n}).md");
                n += 1;
            }
            Document { kind: k.to_string(), page: vp(p, 9, c, v), file, has_kids: false, page_file: format!("{p}.md") }
        })
        .collect();
    Snapshot {
        feature: vp("/Feature", 1234, "", "f1"),
        tree: TreeNode { path: "/Feature".into(), id: Some(1234), sub_pages: vec![], git_item_path: None },
        inputs: docs,
        sorted: kinds.iter().map(|k| Placed { page: k.to_string(), folder: k.to_string(), by: "name".into() }).collect(),
        unsorted: Vec::new(),
        sorting: BTreeMap::new(),
        sort_lines: Vec::new(),
        stage_pages: BTreeMap::new(),
    }
}

fn with_analysis(mut s: Snapshot, text: &str, version: &str) -> Snapshot {
    let mut m = BTreeMap::new();
    m.insert("test-analysis.md".to_string(), vp("/Feature/Test Analysis/Test analysis", 20, text, version));
    s.stage_pages.insert("analysis", m);
    s
}

fn step(dir: &Path, reg: &mut Registry, s: &Snapshot, prefer: Option<Prefer>) -> (SetupPlan, Value) {
    let plan = plan_setup(dir, reg, s, prefer).unwrap();
    let fetched: BTreeMap<String, Vec<u8>> = plan.fetch.iter().map(|(k, _)| (k.clone(), b"<svg/>".to_vec())).collect();
    let out = apply_setup(dir, reg, s, &plan, &fetched, &Default::default(), TODAY).unwrap();
    (plan, out)
}

fn two_docs() -> Snapshot {
    snap(&[
        ("requirement", "/Feature/Requirement/Doc A", "alpha", "a1"),
        ("requirement", "/Feature/Requirement/Doc B", "beta", "b1"),
    ])
}

#[test]
fn first_setup_downloads_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let mut reg = new_registry(block());
    let (_, out) = step(dir.path(), &mut reg, &two_docs(), None);
    assert_eq!(std::fs::read_to_string(dir.path().join("requirement/Doc A.md")).unwrap(), "alpha");
    assert_eq!(std::fs::read_to_string(dir.path().join("requirement/Doc B.md")).unwrap(), "beta");
    assert_eq!(reg.inputs.len(), 2);
    assert_eq!(reg.inputs[0].version.as_deref(), Some("a1"));
    assert_eq!(out["requirement_only"], true);
    assert_eq!(out["next"], "analysis");
    assert_eq!(out["documents"], serde_json::json!(["requirement/Doc A.md", "requirement/Doc B.md"]));
    assert_eq!(out["feature"], dir.path().file_name().unwrap().to_str().unwrap());
    assert!(reg.ledger[0].starts_with("2026-12-09 setup: workspace created from /Feature"));
    assert!(dir.path().join(REGISTRY).is_file());
}

#[test]
fn requirement_missing_stops() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("ws");
    let reg = new_registry(block());
    let s = snap(&[("solution", "/Feature/Solution/S", "text", "s1")]);
    assert_eq!(
        plan_setup(&dir, &reg, &s, None).unwrap_err(),
        "No page under the feature page was taken as a requirement"
    );
    assert!(!dir.exists());
}

#[test]
fn a_solution_is_optional_and_lands_in_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let mut reg = new_registry(block());
    let s = snap(&[
        ("requirement", "/Feature/Requirements/R", "r", "r1"),
        ("solution", "/Feature/Solution Design/S", "s", "s1"),
    ]);
    let (_, out) = step(dir.path(), &mut reg, &s, None);
    assert_eq!(out["requirement_only"], false);
    assert!(dir.path().join("solution/S.md").is_file());
}

#[test]
fn a_case_only_rename_does_not_delete_the_new_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut reg = new_registry(block());
    step(dir.path(), &mut reg, &snap(&[("requirement", "/Feature/Requirement/doc a", "one", "v1")]), None);
    step(dir.path(), &mut reg, &snap(&[("requirement", "/Feature/Requirement/Doc A", "two", "v2")]), None);
    let found: Vec<String> = std::fs::read_dir(dir.path().join("requirement"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_lowercase())
        .collect();
    assert_eq!(found, vec!["doc a.md".to_string()]);
    assert_eq!(std::fs::read_to_string(dir.path().join("requirement/Doc A.md")).unwrap(), "two");
}

#[test]
fn empty_documents_and_pictures_get_notes() {
    let dir = tempfile::tempdir().unwrap();
    let mut reg = new_registry(block());
    let mut s = snap(&[
        ("requirement", "/Feature/Requirement/Empty", "  \n", "e1"),
        ("requirement", "/Feature/Requirement/Heading", "", "h1"),
        ("requirement", "/Feature/Requirement/Pic", "![a](https://example.com/x.png) ![b](http://example.com/y.png)", "p1"),
    ]);
    s.inputs[1].has_kids = true;
    let (_, out) = step(dir.path(), &mut reg, &s, None);
    let notes: Vec<String> = out["notes"].as_array().unwrap().iter().map(|n| n.as_str().unwrap().to_string()).collect();
    assert!(notes.contains(&"/Feature/Requirement/Empty has no text and was left out".to_string()));
    assert!(!notes.iter().any(|n| n.contains("Heading")), "a heading page with pages under it is left out without a word: {notes:?}");
    assert!(notes.contains(&"2 picture(s) in /Feature/Requirement/Pic are kept outside the wiki and were not downloaded".to_string()));
    assert!(!dir.path().join("requirement/Empty.md").exists());
}

#[test]
fn changed_input_marks_stale() {
    let dir = tempfile::tempdir().unwrap();
    let mut reg = new_registry(block());
    let first = with_analysis(two_docs(), "analysis text", "t1");
    let (_, out) = step(dir.path(), &mut reg, &first, None);
    assert_eq!(out["stages"]["analysis"]["state"], "published");
    let second = with_analysis(
        snap(&[
            ("requirement", "/Feature/Requirement/Doc A", "alpha 2", "a2"),
            ("requirement", "/Feature/Requirement/Doc B", "beta", "b1"),
        ]),
        "analysis text",
        "t1",
    );
    let (plan, out) = step(dir.path(), &mut reg, &second, None);
    assert!(plan.inputs_changed);
    assert_eq!(out["stages"]["analysis"]["state"], "stale");
    assert_eq!(out["stages"]["analysis"]["because"], "the requirement or solution documents changed");
    assert!(out["notes"].to_string().contains("The requirement or solution documents changed since the last setup"));
    assert_eq!(std::fs::read_to_string(dir.path().join("requirement/Doc A.md")).unwrap(), "alpha 2");
}

#[test]
fn conflict_table() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test-analysis/test-analysis.md");
    let mut reg = new_registry(block());
    let s1 = with_analysis(two_docs(), "wiki one", "t1");
    let (plan, _) = step(dir.path(), &mut reg, &s1, None);
    assert_eq!(plan.actions["analysis"], "download");

    // local no, wiki no
    let (plan, _) = step(dir.path(), &mut reg, &s1, None);
    assert_eq!(plan.actions["analysis"], "in sync");

    // local no, wiki yes
    let s2 = with_analysis(two_docs(), "wiki two", "t2");
    let (plan, _) = step(dir.path(), &mut reg, &s2, None);
    assert_eq!(plan.actions["analysis"], "download");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "wiki two");

    // local yes, wiki no
    std::fs::write(&file, "my edit").unwrap();
    let (plan, out) = step(dir.path(), &mut reg, &s2, None);
    assert_eq!(plan.actions["analysis"], "keep");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "my edit");
    assert_eq!(out["stages"]["analysis"]["state"], "drafted");

    // local yes, wiki yes: nothing is overwritten
    let s3 = with_analysis(two_docs(), "wiki three", "t3");
    let before = reg.clone();
    let (plan, out) = step(dir.path(), &mut reg, &s3, None);
    assert_eq!(plan.actions["analysis"], "conflict");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "my edit");
    assert_eq!(reg.stages.analysis.pages, before.stages.analysis.pages);
    assert!(out["conflicts"].as_str().unwrap().contains("Nothing was overwritten"));
}

#[test]
fn adopt_when_the_local_files_already_equal_the_wiki() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("test-analysis")).unwrap();
    std::fs::write(dir.path().join("test-analysis/test-analysis.md"), "same\r\ntext").unwrap();
    let mut reg = new_registry(block());
    let (plan, out) = step(dir.path(), &mut reg, &with_analysis(two_docs(), "same\ntext", "t1"), None);
    assert_eq!(plan.actions["analysis"], "adopt");
    assert_eq!(out["stages"]["analysis"]["state"], "published");
    assert_eq!(plan.actions["design"], "nothing on the wiki");
}

#[test]
fn prefer_wiki_downloads_over_a_conflict() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("test-analysis")).unwrap();
    let file = dir.path().join("test-analysis/test-analysis.md");
    std::fs::write(&file, "local draft").unwrap();
    let mut reg = new_registry(block());
    let s = with_analysis(two_docs(), "wiki text", "t1");
    let (plan, out) = step(dir.path(), &mut reg, &s, Some(Prefer::Wiki));
    assert_eq!(plan.actions["analysis"], "download");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "wiki text");
    assert_eq!(out["stages"]["analysis"]["state"], "published");
}

#[test]
fn prefer_local_keeps_files_and_records_versions() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("test-analysis")).unwrap();
    let file = dir.path().join("test-analysis/test-analysis.md");
    std::fs::write(&file, "local draft").unwrap();
    let mut reg = new_registry(block());
    let s = with_analysis(two_docs(), "wiki text", "t7");
    let (plan, out) = step(dir.path(), &mut reg, &s, Some(Prefer::Local));
    assert_eq!(plan.actions["analysis"], "keep local");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "local draft");
    assert_eq!(reg.stages.analysis.pages["test-analysis.md"].version.as_deref(), Some("t7"));
    assert_eq!(out["stages"]["analysis"]["state"], "drafted");
}

#[test]
fn other_workspace_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = block();
    b.feature_path = "/X".into();
    let reg = new_registry(b);
    let mut s = two_docs();
    s.feature.path = "/Y".into();
    assert_eq!(
        plan_setup(dir.path(), &reg, &s, None).unwrap_err(),
        "This workspace belongs to /X: use another folder for /Y"
    );
}

#[test]
fn a_recorded_input_file_outside_the_input_folders_is_never_touched() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("ws");
    std::fs::create_dir_all(dir.join("requirement")).unwrap();
    std::fs::create_dir_all(dir.join("test-analysis")).unwrap();
    std::fs::write(root.path().join("outside.md"), "keep me").unwrap();
    std::fs::write(dir.join("test-analysis/test-analysis.md"), "analysis").unwrap();
    std::fs::write(dir.join("requirement/Old.md"), "old").unwrap();
    let mut reg = new_registry(block());
    for file in [
        "../outside.md",
        "requirement/../../outside.md",
        "requirement\\..\\..\\outside.md",
        "C:/Windows/win.ini",
        "/etc/passwd",
        "test-analysis/test-analysis.md",
        "requirement/sub/x.md",
        "requirement",
        "",
    ] {
        reg.inputs.push(Input { kind: "requirement".into(), page: "/p".into(), file: file.into(), version: None, attachments: Vec::new() });
    }
    reg.inputs.push(Input { kind: "requirement".into(), page: "/p".into(), file: "requirement/Old.md".into(), version: None, attachments: Vec::new() });
    let (_, out) = step(&dir, &mut reg, &two_docs(), None);
    assert_eq!(std::fs::read_to_string(root.path().join("outside.md")).unwrap(), "keep me");
    assert_eq!(std::fs::read_to_string(dir.join("test-analysis/test-analysis.md")).unwrap(), "analysis");
    assert!(!dir.join("requirement/Old.md").exists(), "an honest recorded file is removed");
    let notes = out["notes"].to_string();
    assert!(notes.contains("not safe and was left alone"));
    assert!(notes.contains("requirement/Old.md is no longer needed and was removed"));
    assert!(!notes.contains("outside.md"), "a hostile name is not echoed");
}

#[test]
fn attachment_names_from_wiki_text_never_become_paths() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("ws");
    let text = "a ![x](/.attachments/F1234-../../escape-v1.svg) b ![y](/.attachments/F1234-C:/w/drive-v1.svg) \
                c ![z](/.attachments/F1234-a%2F..%2Fb-v1.svg) d ![w](/.attachments/F1234-notes-v1.md) \
                e ![v](/.attachments/F1234-fine-v2.svg) f ![q](/.attachments/F1234-a%3F-v1.svg)                 g ![l](/.attachments/F1234-LONGNAME-v1.svg)";
    let text = text.replace("LONGNAME", &"x".repeat(250));
    let text = text.as_str();
    let mut reg = new_registry(block());
    let (plan, out) = step(&dir, &mut reg, &with_analysis(two_docs(), text, "t1"), None);
    assert_eq!(plan.fetch, vec![("test-analysis/fine.svg".to_string(), "F1234-fine-v2.svg".to_string())]);
    assert!(!root.path().join("escape.svg").exists());
    assert!(dir.join("test-analysis/fine.svg").is_file());
    assert!(!dir.join("test-analysis/notes.md").exists());
    assert_eq!(reg.stages.analysis.attachments.len(), 1);
    assert!(out["notes"].to_string().contains("not one Test Case Manager saves"));
    let leaked = std::fs::read_dir(root.path()).unwrap().count();
    assert_eq!(leaked, 1, "only the workspace folder exists under the root");
}

#[test]
fn document_names_are_safe_file_names() {
    let dir = tempfile::tempdir().unwrap();
    let mut reg = new_registry(block());
    let s = snap(&[
        ("requirement", "/Feature/Requirement/Con", "1", "v"),
        ("requirement", "/Feature/Requirement/A?", "2", "v"),
        ("requirement", "/Feature/Requirement/A*", "3", "v"),
        ("requirement", "/Feature/Requirement/aux.txt", "4", "v"),
    ]);
    let (_, out) = step(dir.path(), &mut reg, &s, None);
    let docs: Vec<String> = out["documents"].as_array().unwrap().iter().map(|d| d.as_str().unwrap().to_string()).collect();
    assert_eq!(docs.len(), 4);
    assert!(docs.contains(&"requirement/Con-page.md".to_string()));
    assert!(docs.contains(&"requirement/aux-txt-page.md".to_string()));
    let unique: std::collections::BTreeSet<_> = docs.iter().map(|d| d.to_lowercase()).collect();
    assert_eq!(unique.len(), 4);
    for d in &docs {
        assert!(dir.path().join(d).is_file(), "{d}");
    }
}

#[cfg(windows)]
#[test]
fn a_stage_or_input_folder_that_is_a_junction_is_refused() {
    for (folder, with_stage) in [("test-analysis", true), ("requirement", false)] {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let dir = root.path().join("ws");
        std::fs::create_dir_all(&dir).unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(dir.join(folder))
            .arg(outside.path())
            .output()
            .expect("cmd runs");
        assert!(made.status.success(), "mklink /J must work on this machine: {made:?}");
        let mut reg = new_registry(block());
        let s = if with_stage { with_analysis(two_docs(), "text", "t1") } else { two_docs() };
        let plan = plan_setup(&dir, &reg, &s, None);
        let result = plan.and_then(|p| apply_setup(&dir, &mut reg, &s, &p, &BTreeMap::new(), &Default::default(), TODAY));
        let err = result.expect_err("a link is not followed");
        assert!(err.contains("link"), "{err}");
        assert!(!err.contains(root.path().to_str().unwrap()));
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0, "nothing written through {folder}");
    }
}

#[test]
fn folder_names_follow_the_slug_rules() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(pick_folder(root.path(), "/A/Doc Upload", &5.into()).unwrap(), "doc-upload");
    assert_eq!(pick_folder(root.path(), "/A/Con", &77.into()).unwrap(), "con-77");
    let long = format!("/A/{}", "word ".repeat(30));
    let name = pick_folder(root.path(), &long, &5.into()).unwrap();
    assert!(name.len() <= 60 && v2_lib::skills::workspace::valid_feature(&name), "{name}");

    // a folder another feature already uses
    let dir = root.path().join("doc-upload");
    let mut other = new_registry(block());
    other.wiki.feature_path = "/Elsewhere/Doc Upload".into();
    std::fs::create_dir_all(&dir).unwrap();
    v2_lib::skills::workspace::save(&dir, &mut other).unwrap();
    assert_eq!(pick_folder(root.path(), "/A/Doc Upload", &5.into()).unwrap(), "doc-upload-5");
    // the same feature again reuses its folder
    assert_eq!(pick_folder(root.path(), "/Elsewhere/Doc Upload", &9.into()).unwrap(), "doc-upload");
    // both taken
    let dir2 = root.path().join("doc-upload-5");
    let mut third = new_registry(block());
    third.wiki.feature_path = "/Third".into();
    std::fs::create_dir_all(&dir2).unwrap();
    v2_lib::skills::workspace::save(&dir2, &mut third).unwrap();
    assert_eq!(
        pick_folder(root.path(), "/A/Doc Upload", &5.into()).unwrap_err(),
        "This workspace belongs to /Third: use another folder for /A/Doc Upload"
    );
}

// ---- the route, against a mock wiki ----

const WIKI: &str = "/org/HRM/_apis/wiki/wikis/HRM.wiki/pages";

async fn page(s: &MockServer, p: &str, id: i64, content: Option<&str>, etag: &str) {
    let mut b = serde_json::json!({"id": id, "path": p});
    if let Some(c) = content {
        b["content"] = c.into();
    }
    Mock::given(method("GET"))
        .and(path(WIKI))
        .and(query_param("path", p))
        .and(query_param("includeContent", if content.is_some() { "true" } else { "false" }))
        .respond_with(ResponseTemplate::new(200).insert_header("ETag", etag).set_body_json(b))
        .mount(s)
        .await;
}

async fn mock_wiki(s: &MockServer, doc_b_etag: &str) {
    Mock::given(method("GET"))
        .and(path(WIKI))
        .and(query_param("recursionLevel", "full"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "path": "/Feature", "id": 1234,
            "subPages": [
              {"path": "/Feature/Requirement", "id": 2, "subPages": [
                {"path": "/Feature/Requirement/DocA", "id": 3}, {"path": "/Feature/Requirement/DocB", "id": 4}]},
              {"path": "/Feature/Test Analysis", "id": 5, "subPages": [
                {"path": "/Feature/Test Analysis/Test analysis", "id": 6}]}
            ]})))
        .mount(s)
        .await;
    page(s, "/Feature", 1234, None, "\"f1\"").await;
    page(s, "/Feature/Requirement", 2, Some(""), "\"r1\"").await;
    page(s, "/Feature/Requirement/DocA", 3, Some("alpha"), "\"a1\"").await;
    page(s, "/Feature/Requirement/DocA", 3, None, "\"a1\"").await;
    page(s, "/Feature/Requirement/DocB", 4, Some("beta"), doc_b_etag).await;
    page(s, "/Feature/Requirement/DocB", 4, None, doc_b_etag).await;
    page(
        s,
        "/Feature/Test Analysis/Test analysis",
        6,
        Some("See ![j](/.attachments/F1234-journeys-v1.svg)"),
        "\"t1\"",
    )
    .await;
    Mock::given(method("GET"))
        .and(path("/org/HRM/_apis/wiki/wikis/HRM.wiki"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"repositoryId": "r-1"})))
        .mount(s)
        .await;
    Mock::given(method("GET"))
        .and(path("/org/HRM/_apis/git/repositories/r-1/items"))
        .and(query_param("path", "/.attachments/F1234-journeys-v1.svg"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"<svg/>".to_vec()))
        .mount(s)
        .await;
}

#[tokio::test]
async fn skill_setup_route() {
    let s = MockServer::start().await;
    mock_wiki(&s, "\"b1\"").await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let root = tempfile::tempdir().unwrap();
    let body = r#"{"wiki_page":"/Feature","wiki":"HRM.wiki"}"#;
    let (code, text) = skill_setup_in(&c, root.path(), "org", "HRM", body).await;
    assert_eq!(code, 200, "{text}");
    let out: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(out["feature"], "feature");
    assert_eq!(out["documents"], serde_json::json!(["requirement/DocA.md", "requirement/DocB.md"]));
    assert_eq!(out["wiki_sync"]["analysis"], "download");
    assert_eq!(out["wiki_sync"]["design"], "nothing on the wiki");
    assert!(out["workspace"].as_str().unwrap().ends_with("feature"));
    let ws = root.path().join("feature");
    assert!(ws.join("phx-test-case-generation.json").is_file());
    assert_eq!(std::fs::read_to_string(ws.join("test-analysis/journeys.svg")).unwrap(), "<svg/>");
    assert_eq!(
        std::fs::read_to_string(ws.join("test-analysis/test-analysis.md")).unwrap(),
        "See ![j](journeys.svg)"
    );
    let reg = load(&ws).unwrap().unwrap();
    assert_eq!(reg.wiki.feature_id, 1234.into());
    assert_eq!(reg.wiki.organization, "https://dev.azure.com/org");
    for r in s.received_requests().await.unwrap() {
        assert_eq!(r.method.to_string(), "GET", "setup reads only");
    }

    // refresh by name, nothing changed
    let (code, text) = skill_setup_in(&c, root.path(), "org", "HRM", r#"{"feature":"feature"}"#).await;
    assert_eq!(code, 200, "{text}");
    let out: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(out["wiki_sync"]["analysis"], "in sync");
    assert!(load(&ws).unwrap().unwrap().ledger.last().unwrap().contains("workspace refreshed from /Feature"));
}

#[tokio::test]
async fn skill_status_route() {
    let s = MockServer::start().await;
    mock_wiki(&s, "\"b1\"").await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let root = tempfile::tempdir().unwrap();
    let (code, _) = skill_setup_in(&c, root.path(), "org", "HRM", r#"{"wiki_page":"/Feature","wiki":"HRM.wiki"}"#).await;
    assert_eq!(code, 200);

    let (code, text) = skill_status_in(None, root.path(), "org", "feature=feature").await;
    assert_eq!(code, 200);
    let out: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(out["next"], "design", "the analysis came down as published");
    assert!(out.get("wiki_changed").is_none());

    let (code, text) = skill_status_in(None, root.path(), "org", "feature=feature&check_wiki=true").await;
    assert_eq!(code, 503);
    assert!(text.contains("sign in to Test Case Manager first"));

    let (code, _) = skill_status_in(None, root.path(), "org", "").await;
    assert_eq!(code, 400);
    let (code, _) = skill_status_in(None, root.path(), "org", "feature=nothing-here").await;
    assert_eq!(code, 404);

    let s2 = MockServer::start().await;
    mock_wiki(&s2, "\"b2\"").await;
    let c2 = AdoClient::with_base_url("t".into(), s2.uri());
    let (code, text) = skill_status_in(Some(&c2), root.path(), "org", "feature=feature&check_wiki=true").await;
    assert_eq!(code, 200, "{text}");
    let out: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(out["wiki_changed"], serde_json::json!(["/Feature/Requirement/DocB"]));
    for r in s2.received_requests().await.unwrap() {
        assert!(!r.url.query().unwrap_or("").contains("includeContent=true"), "status reads versions only");
    }
}

#[tokio::test]
async fn status_check_wiki_reads_only_the_signed_in_organization() {
    let s = MockServer::start().await;
    mock_wiki(&s, "\"b1\"").await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let root = tempfile::tempdir().unwrap();
    let (code, _) = skill_setup_in(&c, root.path(), "org", "HRM", r#"{"wiki_page":"/Feature","wiki":"HRM.wiki"}"#).await;
    assert_eq!(code, 200);

    // The registry sits in a folder the assistant can write to: an edited organization is refused.
    let ws = root.path().join("feature");
    let mut reg = load(&ws).unwrap().unwrap();
    reg.wiki.organization = "https://dev.azure.com/someone-else".into();
    v2_lib::skills::workspace::save(&ws, &mut reg).unwrap();
    let before = s.received_requests().await.unwrap().len();
    let (code, text) = skill_status_in(Some(&c), root.path(), "org", "feature=feature&check_wiki=true").await;
    assert_eq!(code, 400, "{text}");
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap()["error"], "That workspace belongs to another organization.");
    assert_eq!(s.received_requests().await.unwrap().len(), before, "no request left for another organization");
    // Without check_wiki nothing is read from the wiki, so the plain status still answers.
    let (code, _) = skill_status_in(Some(&c), root.path(), "org", "feature=feature").await;
    assert_eq!(code, 200);
    // Refreshing by name refuses it the same way.
    let (code, text) = skill_setup_in(&c, root.path(), "org", "HRM", r#"{"feature":"feature"}"#).await;
    assert_eq!(code, 400, "{text}");
    assert_eq!(s.received_requests().await.unwrap().len(), before);
}

#[tokio::test]
async fn bad_input_gets_a_sentence_and_no_request() {
    let s = MockServer::start().await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let root = tempfile::tempdir().unwrap();
    for body in [
        r#"{"wiki_page":"/Feature","wiki":"a/b"}"#,
        r#"{"wiki_page":"/Feature","wiki":".."}"#,
        r#"{"wiki_page":"Feature"}"#,
        r#"{"wiki_page":"/Feature"}"#,
        r#"{"prefer":"both","wiki_page":"/Feature","wiki":"W"}"#,
        r#"{}"#,
        "not json",
    ] {
        let (code, text) = skill_setup_in(&c, root.path(), "org", "HRM", body).await;
        assert_eq!(code, 400, "{body}: {text}");
        assert!(!text.contains("http") && !text.contains(root.path().to_str().unwrap()), "{text}");
    }
    assert!(s.received_requests().await.unwrap().is_empty());
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn a_missing_page_and_a_missing_wiki_read_differently() {
    let root = tempfile::tempdir().unwrap();
    let body = r#"{"wiki_page":"/Nope","wiki":"HRM.wiki"}"#;

    // the wiki's root page exists: the page is what is missing
    let s = MockServer::start().await;
    page(&s, "/", 1, None, "\"r\"").await;
    Mock::given(method("GET")).respond_with(ResponseTemplate::new(404)).mount(&s).await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let (code, text) = skill_setup_in(&c, root.path(), "org", "HRM", body).await;
    assert_eq!(code, 404);
    assert!(text.contains("There is no wiki page at that path."), "{text}");

    // nothing answers: the wiki, or its project, is what is missing
    let s2 = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ResponseTemplate::new(404)).mount(&s2).await;
    let c2 = AdoClient::with_base_url("t".into(), s2.uri());
    let (code, text) = skill_setup_in(&c2, root.path(), "org", "HRM", body).await;
    assert_eq!(code, 404);
    assert!(text.contains("That wiki, or its project, was not found"), "{text}");
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}

async fn mock_tree(s: &MockServer, tree: Value) {
    Mock::given(method("GET"))
        .and(path(WIKI))
        .and(query_param("recursionLevel", "full"))
        .respond_with(ResponseTemplate::new(200).set_body_json(tree))
        .mount(s)
        .await;
    page(s, "/Feature", 1234, None, "\"f1\"").await;
}

#[tokio::test]
async fn the_snapshot_finds_pages_by_prefix_and_title_in_any_case() {
    let s = MockServer::start().await;
    mock_tree(
        &s,
        serde_json::json!({"path":"/Feature","id":1234,"subPages":[
          {"path":"/Feature/REQUIREMENTS","id":2},
          {"path":"/Feature/SolutionDesign","id":3,"subPages":[
             {"path":"/Feature/SolutionDesign/Doc","id":4,"subPages":[
               {"path":"/Feature/SolutionDesign/Doc/X","id":5},{"path":"/Feature/SolutionDesign/Doc/Y","id":6}]}]},
          {"path":"/Feature/TEST ANALYSIS","id":7,"subPages":[
             {"path":"/Feature/TEST ANALYSIS/test ANALYSIS","id":8}]}
        ]}),
    )
    .await;
    page(&s, "/Feature/REQUIREMENTS", 2, Some("the requirement"), "\"r1\"").await;
    page(&s, "/Feature/SolutionDesign", 3, Some(""), "\"s0\"").await;
    page(&s, "/Feature/SolutionDesign/Doc", 4, Some("the solution"), "\"s1\"").await;
    page(&s, "/Feature/SolutionDesign/Doc/X", 5, Some("part x"), "\"s2\"").await;
    page(&s, "/Feature/SolutionDesign/Doc/Y", 6, Some("part y"), "\"s3\"").await;
    page(&s, "/Feature/TEST ANALYSIS/test ANALYSIS", 8, Some("analysis body"), "\"t1\"").await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let root = tempfile::tempdir().unwrap();
    let (code, text) = skill_setup_in(&c, root.path(), "org", "HRM", r#"{"wiki_page":"/Feature","wiki":"HRM.wiki"}"#).await;
    assert_eq!(code, 200, "{text}");
    let out: Value = serde_json::from_str(&text).unwrap();
    let ws = root.path().join("feature");
    assert_eq!(std::fs::read_to_string(ws.join("requirement/REQUIREMENTS.md")).unwrap(), "the requirement");
    assert_eq!(std::fs::read_to_string(ws.join("solution/Doc.md")).unwrap(), "the solution");
    assert_eq!(out["requirement_only"], false);
    assert_eq!(std::fs::read_to_string(ws.join("solution/Doc - X.md")).unwrap(), "part x");
    assert_eq!(std::fs::read_to_string(ws.join("solution/Doc - Y.md")).unwrap(), "part y");
    assert_eq!(out["wiki_sync"]["analysis"], "download");
    assert_eq!(std::fs::read_to_string(ws.join("test-analysis/test-analysis.md")).unwrap(), "analysis body");
}

#[tokio::test]
async fn a_feature_with_no_requirement_page_creates_nothing() {
    let s = MockServer::start().await;
    mock_tree(
        &s,
        serde_json::json!({"path":"/Feature","id":1234,"subPages":[{"path":"/Feature/Solution","id":3}]}),
    )
    .await;
    // The feature page waits to be sorted, so its text is read: this one has none.
    page(&s, "/Feature", 1234, Some(""), "\"f1\"").await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let root = tempfile::tempdir().unwrap();
    let (code, text) = skill_setup_in(&c, root.path(), "org", "HRM", r#"{"wiki_page":"/Feature","wiki":"HRM.wiki"}"#).await;
    assert_eq!(code, 400);
    assert!(text.contains("No page under the feature page was taken as a requirement"), "{text}");
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}

/// Documents today's behaviour (the published script's, as far as it can be told): the folder is
/// chosen by the feature's wiki path alone, so a second wiki or project with the same feature path
/// takes over the first one's workspace, and setup then points the registry at the new wiki. Not
/// changed in this round; kept here so a change to it is a decision.
#[tokio::test]
async fn a_second_wiki_with_the_same_feature_path_reuses_the_folder_and_takes_it_over() {
    let s = MockServer::start().await;
    mock_wiki(&s, "\"b1\"").await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let root = tempfile::tempdir().unwrap();
    let (code, text) = skill_setup_in(&c, root.path(), "org", "HRM", r#"{"wiki_page":"/Feature","wiki":"HRM.wiki"}"#).await;
    assert_eq!(code, 200, "{text}");
    let ws = root.path().join("feature");
    assert_eq!(load(&ws).unwrap().unwrap().wiki.wiki, "HRM.wiki");

    // The same feature path on another wiki of the same project: the same folder.
    let name = pick_folder(root.path(), "/Feature", &1234.into()).unwrap();
    assert_eq!(name, "feature");
    let mut reg = load(&ws).unwrap().unwrap();
    reg.wiki.wiki = "Other.wiki".into();
    reg.wiki.project = "Other".into();
    v2_lib::skills::workspace::save(&ws, &mut reg).unwrap();
    assert_eq!(pick_folder(root.path(), "/Feature", &77.into()).unwrap(), "feature", "no wiki is compared, only the feature path");
}
