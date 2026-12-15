//! Finding the questions page and reading its questions, against a mock wiki.

use std::path::Path;

use v2_lib::ado::AdoClient;
use v2_lib::skills::answers::read::read_questions;
use v2_lib::skills::answers::target::{NO_FEATURE_PAGE, NO_QUESTIONS_PAGE, NO_VERSION};
use v2_lib::skills::answers::view::{AnswerStore, AnswerTarget, QuestionsRead};
use v2_lib::skills::workspace::{new_registry, save, PageRec, WikiBlock, OTHER_ORG};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const PAGE: &str = include_str!("../fixtures/answers/questions-page.md");
const QA: &str = "/Feature/Test Analysis/Questions and answers";
const PAGES: &str = "/org/HRM/_apis/wiki/wikis/HRM.wiki/pages";

fn workspace(root: &Path, local_only: bool, recorded: Option<&str>) {
    let dir = root.join("feature");
    let mut reg = new_registry(WikiBlock {
        organization: "https://dev.azure.com/org".into(),
        project: "HRM".into(),
        wiki: "HRM.wiki".into(),
        feature_path: "/Feature".into(),
        feature_id: 1234.into(),
    });
    reg.local_only = local_only;
    if let Some(v) = recorded {
        reg.stages.analysis.pages.insert(
            "questions-and-answers.md".into(),
            PageRec { path: QA.into(), version: Some(v.into()), sha: None },
        );
    }
    save(&dir, &mut reg).unwrap();
}

async fn serve_page(s: &MockServer, at: &str, etag: Option<&str>) {
    let mut r = ResponseTemplate::new(200).set_body_json(serde_json::json!({ "path": at, "id": 7, "content": PAGE }));
    if let Some(e) = etag {
        r = r.insert_header("ETag", e);
    }
    Mock::given(method("GET"))
        .and(path(PAGES))
        .and(query_param("path", at))
        .and(query_param("includeContent", "true"))
        .respond_with(r)
        .mount(s)
        .await;
}

async fn serve_found(s: &MockServer, at: &str) {
    Mock::given(method("GET"))
        .and(path(PAGES))
        .and(query_param("path", at))
        .and(query_param("includeContent", "false"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "path": at, "id": 3 })))
        .mount(s)
        .await;
}

fn client(s: &MockServer) -> AdoClient {
    AdoClient::with_base_url("t".into(), s.uri())
}

fn ws() -> AnswerTarget {
    AnswerTarget::Workspace { feature: "feature".into() }
}

fn picked(p: &str) -> AnswerTarget {
    AnswerTarget::Wiki { project: "HRM".into(), wiki: "HRM.wiki".into(), path: p.into() }
}

#[tokio::test]
async fn a_workspace_reads_the_page_its_registry_names() {
    let s = MockServer::start().await;
    serve_page(&s, QA, Some("\"v2\"")).await;
    let tmp = tempfile::tempdir().unwrap();
    workspace(tmp.path(), false, Some("\"v1\""));
    let r = read_questions(&client(&s), tmp.path(), "org", &ws(), Some("Avin Alwis".into())).await.unwrap();
    assert_eq!(
        r,
        QuestionsRead::Page {
            title: "Feature".into(),
            page_path: QA.into(),
            text: PAGE.into(),
            version: "\"v2\"".into(),
            answering_as: Some("Avin Alwis".into()),
            newer_on_wiki: true,
            store: AnswerStore::Wiki
        }
    );
}

#[tokio::test]
async fn the_same_version_as_the_registry_is_not_newer() {
    let s = MockServer::start().await;
    serve_page(&s, QA, Some("\"v2\"")).await;
    let tmp = tempfile::tempdir().unwrap();
    workspace(tmp.path(), false, Some("\"v2\""));
    let r = read_questions(&client(&s), tmp.path(), "org", &ws(), None).await.unwrap();
    assert!(matches!(r, QuestionsRead::Page { newer_on_wiki: false, .. }));
    // No record of the page at all: never newer, and no panic.
    let tmp = tempfile::tempdir().unwrap();
    workspace(tmp.path(), false, None);
    let r = read_questions(&client(&s), tmp.path(), "org", &ws(), None).await.unwrap();
    assert!(matches!(r, QuestionsRead::Page { newer_on_wiki: false, .. }));
}

#[tokio::test]
async fn a_local_only_workspace_with_no_file_has_no_questions_yet() {
    let s = MockServer::start().await;
    let tmp = tempfile::tempdir().unwrap();
    workspace(tmp.path(), true, None);
    let r = read_questions(&client(&s), tmp.path(), "org", &ws(), None).await.unwrap();
    assert_eq!(r, QuestionsRead::NoQuestionsYet);
    assert!(s.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_workspace_with_no_questions_page_anywhere_has_no_questions_yet() {
    let s = MockServer::start().await;
    let tmp = tempfile::tempdir().unwrap();
    workspace(tmp.path(), false, None);
    let r = read_questions(&client(&s), tmp.path(), "org", &ws(), None).await.unwrap();
    assert_eq!(r, QuestionsRead::NoQuestionsYet);
}

#[tokio::test]
async fn another_organizations_workspace_is_refused() {
    let s = MockServer::start().await;
    let tmp = tempfile::tempdir().unwrap();
    workspace(tmp.path(), false, None);
    let e = read_questions(&client(&s), tmp.path(), "other", &ws(), None).await.unwrap_err();
    assert_eq!(e, OTHER_ORG.to_string());
    assert!(s.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_picked_feature_page_reads_its_questions_child() {
    let s = MockServer::start().await;
    serve_found(&s, "/Feature").await;
    serve_page(&s, QA, Some("\"v7\"")).await;
    // Answer-only: no workspace folder exists at all.
    let tmp = tempfile::tempdir().unwrap();
    let r = read_questions(&client(&s), tmp.path(), "org", &picked("/Feature"), None).await.unwrap();
    assert_eq!(
        r,
        QuestionsRead::Page {
            title: "Feature".into(),
            page_path: QA.into(),
            text: PAGE.into(),
            version: "\"v7\"".into(),
            answering_as: None,
            newer_on_wiki: false,
            store: AnswerStore::Wiki
        }
    );
}

#[tokio::test]
async fn picking_the_questions_page_itself_finds_its_feature() {
    for pick in [QA, "/Feature/Test Analysis"] {
        let s = MockServer::start().await;
        serve_found(&s, pick).await;
        serve_page(&s, QA, Some("\"v7\"")).await;
        let tmp = tempfile::tempdir().unwrap();
        let r = read_questions(&client(&s), tmp.path(), "org", &picked(pick), None).await.unwrap();
        match r {
            QuestionsRead::Page { title, page_path, .. } => {
                assert_eq!(title, "Feature");
                assert_eq!(page_path, QA);
            }
            other => panic!("{other:?}"),
        }
    }
}

#[tokio::test]
async fn a_picked_page_with_no_questions_child_is_refused() {
    let s = MockServer::start().await;
    serve_found(&s, "/Feature").await;
    let tmp = tempfile::tempdir().unwrap();
    let e = read_questions(&client(&s), tmp.path(), "org", &picked("/Feature"), None).await.unwrap_err();
    assert_eq!(e, NO_QUESTIONS_PAGE);
}

#[tokio::test]
async fn a_picked_page_that_is_not_there_is_refused() {
    let s = MockServer::start().await;
    serve_found(&s, "/").await;
    let tmp = tempfile::tempdir().unwrap();
    let e = read_questions(&client(&s), tmp.path(), "org", &picked("/Missing"), None).await.unwrap_err();
    assert_eq!(e, NO_FEATURE_PAGE);
    assert!(!e.contains("Missing"));
}

#[tokio::test]
async fn a_page_read_without_a_version_is_refused() {
    let s = MockServer::start().await;
    serve_found(&s, "/Feature").await;
    serve_page(&s, QA, None).await;
    let tmp = tempfile::tempdir().unwrap();
    let e = read_questions(&client(&s), tmp.path(), "org", &picked("/Feature"), None).await.unwrap_err();
    assert_eq!(e, NO_VERSION);
}
