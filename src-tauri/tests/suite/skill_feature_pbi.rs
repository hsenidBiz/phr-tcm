//! Send to queue finds the feature's own PBI: the id in the feature page's name,
//! the work item it names, and the PBI under it. A mock Azure DevOps and a temp work root.

use std::path::Path;

use serde_json::{json, Value};
use v2_lib::ado::AdoClient;
use v2_lib::skills::workspace::feature_pbi::{feature_item_id, upload_target, UploadTarget};
use v2_lib::skills::workspace::upload::{skill_upload_in, SELECT_PBI_FIRST};
use v2_lib::skills::workspace::{load, save};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::skill_upload::{ctx, two_cases, workspace};

const FEATURE_ITEM: i32 = 169813;
const PBI_A: i32 = 170204;
const PBI_B: i32 = 170300;

fn forward(id: i32) -> Value {
    json!({"rel": "System.LinkTypes.Hierarchy-Forward", "url": format!("https://x/_apis/wit/workItems/{id}")})
}

fn item(id: i32, kind: &str, state: &str, title: &str) -> Value {
    json!({"id": id, "fields": {"System.Title": title, "System.WorkItemType": kind, "System.State": state, "System.TeamProject": "HRM"}})
}

/// The workspace `feature`, its page path set to `feature_path` and its upload PBI recorded as `recorded`.
fn workspace_at(root: &Path, feature_path: &str, recorded: Option<i32>) {
    let dir = workspace(root, &two_cases());
    let mut reg = load(&dir).unwrap().unwrap();
    reg.wiki.feature_path = feature_path.to_string();
    reg.stages.upload.pbi = recorded;
    save(&dir, &mut reg).unwrap();
}

/// The Feature item with these child links, and the batch read answering with `children`.
async fn mock_feature(links: &[i32], children: Vec<Value>) -> (MockServer, AdoClient) {
    let s = MockServer::start().await;
    let mut feature = item(FEATURE_ITEM, "Feature", "Active", "Employee Attributes");
    feature["relations"] = json!(links.iter().map(|id| forward(*id)).collect::<Vec<_>>());
    Mock::given(method("GET"))
        .and(path(format!("/org/_apis/wit/workitems/{FEATURE_ITEM}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(feature))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/org/_apis/wit/workitems"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"value": children})))
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    (s, c)
}

async fn only_gets(s: &MockServer) {
    for r in s.received_requests().await.unwrap() {
        assert_eq!(r.method.as_str(), "GET", "{}", r.url);
    }
}

#[test]
fn the_feature_work_item_id_is_in_the_page_name() {
    assert_eq!(feature_item_id("/Area/Feature-169813-Employee-Attributes"), Some(169813));
    assert_eq!(feature_item_id("/Feature-169813-Employee-Attributes"), Some(169813));
    assert_eq!(feature_item_id("/a/feature_42 x"), Some(42));
    assert_eq!(feature_item_id("/a/FEATURE 7"), Some(7));
    assert_eq!(feature_item_id("/Employee Attributes"), None);
    assert_eq!(feature_item_id("/Feature-Employee"), None);
    assert_eq!(feature_item_id("/Feature-169813/Requirement"), None, "only the leaf counts");
    assert_eq!(feature_item_id("/Feature-99999999999"), None);
    assert_eq!(feature_item_id(""), None);
}

#[tokio::test]
async fn a_recorded_pbi_wins_with_no_feature_read() {
    let root = tempfile::tempdir().unwrap();
    workspace_at(root.path(), "/Feature-169813-Employee-Attributes", Some(PBI_B));
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("/org/_apis/wit/workitems/{PBI_B}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(item(PBI_B, "Product Backlog Item", "Active", "Recorded one")))
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let UploadTarget::Recorded { pbi } = upload_target(&c, root.path(), "org", "feature").await.unwrap() else { panic!("not recorded") };
    assert_eq!((pbi.id, pbi.title.as_str(), pbi.project.as_str()), (PBI_B, "Recorded one", "HRM"));
    let seen = s.received_requests().await.unwrap();
    assert_eq!(seen.len(), 1, "one work item read, no feature read");
    only_gets(&s).await;
}

#[tokio::test]
async fn one_pbi_under_the_feature_is_the_target() {
    let root = tempfile::tempdir().unwrap();
    workspace_at(root.path(), "/Feature-169813-Employee-Attributes", None);
    let (s, c) = mock_feature(
        &[PBI_A, 170250, 170260],
        vec![
            item(170260, "Task", "Active", "A task"),
            item(PBI_A, "Product Backlog Item", "Active", "Employee list"),
            item(170250, "Product Backlog Item", "Removed", "Gone"),
        ],
    )
    .await;
    let UploadTarget::FromFeature { pbi } = upload_target(&c, root.path(), "org", "feature").await.unwrap() else { panic!("not from feature") };
    assert_eq!((pbi.id, pbi.title.as_str(), pbi.project.as_str(), pbi.work_item_type.as_str()), (PBI_A, "Employee list", "HRM", "Product Backlog Item"));
    only_gets(&s).await;
}

#[tokio::test]
async fn two_pbis_are_a_choice_in_id_order() {
    let root = tempfile::tempdir().unwrap();
    workspace_at(root.path(), "/Feature-169813-Employee-Attributes", None);
    let (_s, c) = mock_feature(
        &[PBI_B, PBI_A],
        vec![item(PBI_B, "Product Backlog Item", "New", "Second"), item(PBI_A, "Product Backlog Item", "Active", "First")],
    )
    .await;
    let UploadTarget::Choose { candidates, .. } = upload_target(&c, root.path(), "org", "feature").await.unwrap() else { panic!("not a choice") };
    assert_eq!(candidates.iter().map(|p| (p.id, p.title.as_str())).collect::<Vec<_>>(), [(PBI_A, "First"), (PBI_B, "Second")]);
}

#[tokio::test]
async fn a_feature_with_no_pbi_is_not_found() {
    let root = tempfile::tempdir().unwrap();
    workspace_at(root.path(), "/Feature-169813-Employee-Attributes", None);
    let (_s, c) = mock_feature(&[170260], vec![item(170260, "Task", "Active", "A task")]).await;
    let UploadTarget::NotFound { reason } = upload_target(&c, root.path(), "org", "feature").await.unwrap() else { panic!("found") };
    assert!(!reason.is_empty() && !reason.contains("http") && !reason.contains(root.path().to_str().unwrap()), "{reason}");
}

#[tokio::test]
async fn the_item_itself_a_pbi_is_the_target() {
    let root = tempfile::tempdir().unwrap();
    workspace_at(root.path(), "/Feature-169813-Employee-Attributes", None);
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("/org/_apis/wit/workitems/{FEATURE_ITEM}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(item(FEATURE_ITEM, "Product Backlog Item", "Active", "Itself")))
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let UploadTarget::FromFeature { pbi } = upload_target(&c, root.path(), "org", "feature").await.unwrap() else { panic!("not from feature") };
    assert_eq!((pbi.id, pbi.title.as_str()), (FEATURE_ITEM, "Itself"));
}

#[tokio::test]
async fn another_type_a_404_or_no_id_is_not_found() {
    let root = tempfile::tempdir().unwrap();
    workspace_at(root.path(), "/Feature-169813-Employee-Attributes", None);
    let s = MockServer::start().await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    // Nothing mounted: wiremock answers 404.
    assert!(matches!(upload_target(&c, root.path(), "org", "feature").await.unwrap(), UploadTarget::NotFound { .. }));
    Mock::given(method("GET"))
        .and(path(format!("/org/_apis/wit/workitems/{FEATURE_ITEM}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(item(FEATURE_ITEM, "Epic", "Active", "An epic")))
        .mount(&s)
        .await;
    assert!(matches!(upload_target(&c, root.path(), "org", "feature").await.unwrap(), UploadTarget::NotFound { .. }));
    let no_id = tempfile::tempdir().unwrap();
    workspace_at(no_id.path(), "/Employee Attributes", None);
    let before = s.received_requests().await.unwrap().len();
    assert!(matches!(upload_target(&c, no_id.path(), "org", "feature").await.unwrap(), UploadTarget::NotFound { .. }));
    assert_eq!(s.received_requests().await.unwrap().len(), before, "no id, no read");
}

#[tokio::test]
async fn a_refused_sign_in_is_a_plain_sentence() {
    let root = tempfile::tempdir().unwrap();
    workspace_at(root.path(), "/Feature-169813-Employee-Attributes", None);
    let s = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ResponseTemplate::new(401)).mount(&s).await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let e = upload_target(&c, root.path(), "org", "feature").await.unwrap_err();
    assert!(e.contains("sign in") && !e.contains("http"), "{e}");
}

/// A mock for the MCP tool: the Feature item with `links`, the batch, and the chosen PBI with no test cases linked.
async fn mock_tool(links: &[i32], children: Vec<Value>) -> (MockServer, AdoClient) {
    let (s, c) = mock_feature(links, children).await;
    for id in [PBI_A, PBI_B] {
        Mock::given(method("GET"))
            .and(path(format!("/org/_apis/wit/workitems/{id}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": id, "relations": []})))
            .mount(&s)
            .await;
    }
    (s, c)
}

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[tokio::test]
async fn the_tool_without_pbi_uses_the_one_under_the_feature_and_still_needs_it_selected() {
    let root = tempfile::tempdir().unwrap();
    workspace_at(root.path(), "/Feature-169813-Employee-Attributes", None);
    let (s, c) = mock_tool(&[PBI_A], vec![item(PBI_A, "Product Backlog Item", "Active", "Employee list")]).await;
    let body = json!({"feature": "feature", "module": "Leave Management"}).to_string();
    let (code, text) = skill_upload_in(&ctx(999), &c, root.path(), &body).await;
    assert_eq!(code, 409, "{text}");
    assert_eq!(parse(&text)["error"], SELECT_PBI_FIRST.replace("{pbi}", &PBI_A.to_string()));
    let (code, text) = skill_upload_in(&ctx(PBI_A), &c, root.path(), &body).await;
    assert_eq!(code, 200, "{text}");
    assert_eq!(parse(&text)["queued"], 2);
    assert!(root.path().join("feature/upload").join(format!("pbi-{PBI_A}.json")).exists());
    only_gets(&s).await;
}

#[tokio::test]
async fn the_tool_without_pbi_and_two_children_lists_both() {
    let root = tempfile::tempdir().unwrap();
    workspace_at(root.path(), "/Feature-169813-Employee-Attributes", None);
    let (_s, c) = mock_tool(
        &[PBI_A, PBI_B],
        vec![item(PBI_A, "Product Backlog Item", "Active", "First"), item(PBI_B, "Product Backlog Item", "New", "Second")],
    )
    .await;
    let body = json!({"feature": "feature", "module": "Leave Management"}).to_string();
    let (code, text) = skill_upload_in(&ctx(PBI_A), &c, root.path(), &body).await;
    assert_eq!(code, 409, "{text}");
    let said = parse(&text)["error"].as_str().unwrap().to_string();
    assert!(said.contains("#170204 First") && said.contains("#170300 Second") && said.contains("ask the person which one"), "{said}");
    assert!(!root.path().join("feature/upload").exists());
}

#[tokio::test]
async fn the_tool_without_pbi_and_none_found_says_to_pass_it() {
    let root = tempfile::tempdir().unwrap();
    workspace_at(root.path(), "/Employee Attributes", None);
    let (_s, c) = mock_tool(&[], vec![]).await;
    let body = json!({"feature": "feature", "module": "Leave Management"}).to_string();
    let (code, text) = skill_upload_in(&ctx(PBI_A), &c, root.path(), &body).await;
    assert_eq!(code, 404, "{text}");
    let said = parse(&text)["error"].as_str().unwrap().to_string();
    assert!(said.contains("No PBI was found under the feature") && said.contains("pbi"), "{said}");
}

#[tokio::test]
async fn a_missing_batch_read_names_work_items_not_the_wiki() {
    let root = tempfile::tempdir().unwrap();
    workspace_at(root.path(), "/Feature-169813-Employee-Attributes", None);
    let s = MockServer::start().await;
    let mut feature = item(FEATURE_ITEM, "Feature", "Active", "F");
    feature["relations"] = json!([forward(PBI_A)]);
    Mock::given(method("GET")).and(path(format!("/org/_apis/wit/workitems/{FEATURE_ITEM}"))).respond_with(ResponseTemplate::new(200).set_body_json(feature)).mount(&s).await;
    Mock::given(method("GET")).and(path("/org/_apis/wit/workitems")).respond_with(ResponseTemplate::new(404)).mount(&s).await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let e = upload_target(&c, root.path(), "org", "feature").await.unwrap_err();
    assert!(!e.to_lowercase().contains("wiki"), "{e}");
}

#[tokio::test]
async fn an_explicit_pbi_other_than_the_features_is_refused() {
    let root = tempfile::tempdir().unwrap();
    workspace_at(root.path(), "/Feature-169813-Employee-Attributes", None);
    let (_s, c) = mock_tool(&[PBI_A], vec![item(PBI_A, "Product Backlog Item", "Active", "Employee list")]).await;
    // The bar holds 999 and the assistant passes it: the feature's PBI is named instead.
    let body = json!({"feature": "feature", "pbi": 999, "module": "Leave Management"}).to_string();
    let (code, text) = skill_upload_in(&ctx(999), &c, root.path(), &body).await;
    assert_eq!(code, 409, "{text}");
    let said = parse(&text)["error"].as_str().unwrap().to_string();
    assert!(said.contains(&PBI_A.to_string()) && said.contains("ask the person"), "{said}");
    assert!(!root.path().join("feature/upload").exists());
    // The feature's own PBI, given explicitly, goes on as before.
    let body = json!({"feature": "feature", "pbi": PBI_A, "module": "Leave Management"}).to_string();
    let (code, text) = skill_upload_in(&ctx(PBI_A), &c, root.path(), &body).await;
    assert_eq!(code, 200, "{text}");
}

#[tokio::test]
async fn an_explicit_pbi_other_than_the_recorded_one_is_refused() {
    let root = tempfile::tempdir().unwrap();
    workspace_at(root.path(), "/Feature-169813-Employee-Attributes", Some(PBI_B));
    let (_s, c) = mock_tool(&[], vec![]).await;
    let body = json!({"feature": "feature", "pbi": PBI_A, "module": "Leave Management"}).to_string();
    let (code, text) = skill_upload_in(&ctx(PBI_A), &c, root.path(), &body).await;
    assert_eq!(code, 409, "{text}");
    assert!(parse(&text)["error"].as_str().unwrap().contains(&PBI_B.to_string()));
    assert!(!root.path().join("feature/upload").exists());
}

#[tokio::test]
async fn an_explicit_pbi_outside_the_candidates_is_refused_and_one_inside_is_taken() {
    let root = tempfile::tempdir().unwrap();
    workspace_at(root.path(), "/Feature-169813-Employee-Attributes", None);
    let (_s, c) = mock_tool(
        &[PBI_A, PBI_B],
        vec![item(PBI_A, "Product Backlog Item", "Active", "First"), item(PBI_B, "Product Backlog Item", "New", "Second")],
    )
    .await;
    let body = json!({"feature": "feature", "pbi": 999, "module": "Leave Management"}).to_string();
    let (code, text) = skill_upload_in(&ctx(999), &c, root.path(), &body).await;
    assert_eq!(code, 409, "{text}");
    let said = parse(&text)["error"].as_str().unwrap().to_string();
    assert!(said.contains("#170204 First") && said.contains("#170300 Second"), "{said}");
    assert!(!root.path().join("feature/upload").exists());
    let body = json!({"feature": "feature", "pbi": PBI_B, "module": "Leave Management"}).to_string();
    let (code, text) = skill_upload_in(&ctx(PBI_B), &c, root.path(), &body).await;
    assert_eq!(code, 200, "{text}");
}

#[tokio::test]
async fn an_explicit_pbi_is_taken_when_the_feature_has_none() {
    let root = tempfile::tempdir().unwrap();
    workspace_at(root.path(), "/Employee Attributes", None);
    let (_s, c) = mock_tool(&[], vec![]).await;
    let body = json!({"feature": "feature", "pbi": PBI_A, "module": "Leave Management"}).to_string();
    let (code, text) = skill_upload_in(&ctx(PBI_A), &c, root.path(), &body).await;
    assert_eq!(code, 200, "{text}");
}

#[tokio::test]
async fn a_choice_marks_the_candidate_whose_queue_file_exists() {
    let root = tempfile::tempdir().unwrap();
    workspace_at(root.path(), "/Feature-169813-Employee-Attributes", None);
    let (_s, c) = mock_feature(
        &[PBI_B, PBI_A],
        vec![item(PBI_B, "Product Backlog Item", "New", "Second"), item(PBI_A, "Product Backlog Item", "Active", "First")],
    )
    .await;
    let UploadTarget::Choose { queued, .. } = upload_target(&c, root.path(), "org", "feature").await.unwrap() else { panic!("not a choice") };
    assert_eq!(queued, None);
    let up = root.path().join("feature/upload");
    std::fs::create_dir_all(&up).unwrap();
    std::fs::write(up.join(format!("pbi-{PBI_B}.json")), "[]").unwrap();
    let UploadTarget::Choose { queued, .. } = upload_target(&c, root.path(), "org", "feature").await.unwrap() else { panic!("not a choice") };
    assert_eq!(queued, Some(PBI_B));
}
