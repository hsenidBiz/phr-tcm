//! Previewing and saving the answers against a mock wiki.

use std::path::Path;

use v2_lib::ado::AdoClient;
use v2_lib::skills::answers::fill::not_open;
use v2_lib::skills::answers::save::{
    preview_answers, save_answers, Signer, FORBIDDEN_WRITE, LOCAL_ONLY_SAVE, SAVE_FAILED, SHOWN_MOVED,
};
use v2_lib::skills::answers::view::{
    AnswerInput, AnswerRole, AnswerTarget, AnswersPreview, AnswersRequest, AnswersSaved,
};
use v2_lib::skills::workspace::{new_registry, save, text_sha, WikiBlock, REGISTRY};
use wiremock::matchers::{body_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const PAGE: &str = include_str!("../fixtures/answers/questions-page.md");
const FILLED: &str = include_str!("../fixtures/answers/questions-page.filled.md");
const QA: &str = "/Feature/Test Analysis/Questions and answers";
const PAGES: &str = "/org/HRM/_apis/wiki/wikis/HRM.wiki/pages";

fn a(q: u32, answer: &str, doc: Option<&str>) -> AnswerInput {
    AnswerInput { q, answer: answer.into(), document_updated: doc.map(Into::into) }
}
fn the_two() -> Vec<AnswerInput> {
    vec![
        a(1, "Half days count as 0.5.\n\n# Not a heading\nSee UAC 1.2.", Some("FRD 4")),
        a(4, "Use the leave balance service.", None),
    ]
}
fn req() -> AnswersRequest {
    AnswersRequest { version: "\"v1\"".into(), answers: the_two(), role: AnswerRole::Ba }
}
fn signer() -> Signer {
    Signer { name: "Avin Alwis".into(), date: "2026-12-10".into() }
}

fn workspace(root: &Path, local_only: bool) {
    let dir = root.join("feature");
    let mut reg = new_registry(WikiBlock {
        organization: "https://dev.azure.com/org".into(),
        project: "HRM".into(),
        wiki: "HRM.wiki".into(),
        feature_path: "/Feature".into(),
        feature_id: 1234,
    });
    reg.local_only = local_only;
    save(&dir, &mut reg).unwrap();
}

async fn serve_page(s: &MockServer, content: &str, etag: &str) {
    Mock::given(method("GET"))
        .and(path(PAGES))
        .and(query_param("path", QA))
        .and(query_param("includeContent", "true"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({ "path": QA, "id": 7, "content": content }))
                .insert_header("ETag", etag),
        )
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

async fn serve_put(s: &MockServer, status: u16, times: u64) {
    let mut r = ResponseTemplate::new(status);
    if status == 200 {
        r = r.insert_header("ETag", "\"v2\"").set_body_json(serde_json::json!({ "path": QA, "id": 7 }));
    }
    Mock::given(method("PUT")).and(path(PAGES)).respond_with(r).expect(times).mount(s).await;
}

async fn no_put(s: &MockServer) -> bool {
    s.received_requests().await.unwrap().iter().all(|r| r.method.as_str() != "PUT")
}

fn client(s: &MockServer) -> AdoClient {
    AdoClient::with_base_url("t".into(), s.uri())
}
fn ws() -> AnswerTarget {
    AnswerTarget::Workspace { feature: "feature".into() }
}

#[tokio::test]
async fn the_preview_shows_the_page_before_and_after() {
    let s = MockServer::start().await;
    serve_page(&s, PAGE, "\"v1\"").await;
    let tmp = tempfile::tempdir().unwrap();
    workspace(tmp.path(), false);
    let p = preview_answers(&client(&s), tmp.path(), "org", &ws(), &req(), &signer()).await.unwrap();
    assert_eq!(
        p,
        AnswersPreview::Ready {
            page_path: QA.into(),
            old_text: PAGE.into(),
            new_text: FILLED.into(),
            shown: text_sha(FILLED)
        }
    );
    assert!(no_put(&s).await);
}

#[tokio::test]
async fn a_crlf_page_previews_with_lf_old_text() {
    let s = MockServer::start().await;
    serve_page(&s, &PAGE.replace('\n', "\r\n"), "\"v1\"").await;
    let tmp = tempfile::tempdir().unwrap();
    workspace(tmp.path(), false);
    match preview_answers(&client(&s), tmp.path(), "org", &ws(), &req(), &signer()).await.unwrap() {
        AnswersPreview::Ready { old_text, new_text, .. } => {
            assert_eq!(old_text, PAGE);
            assert_eq!(new_text, FILLED);
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_page_that_moved_before_the_preview_is_changed() {
    let s = MockServer::start().await;
    serve_page(&s, PAGE, "\"v2\"").await;
    let tmp = tempfile::tempdir().unwrap();
    workspace(tmp.path(), false);
    let p = preview_answers(&client(&s), tmp.path(), "org", &ws(), &req(), &signer()).await.unwrap();
    assert_eq!(p, AnswersPreview::Changed);
    assert!(no_put(&s).await);
}

#[tokio::test]
async fn the_save_writes_with_the_version_read() {
    let s = MockServer::start().await;
    serve_page(&s, PAGE, "\"v1\"").await;
    Mock::given(method("PUT"))
        .and(path(PAGES))
        .and(query_param("path", QA))
        .and(header("If-Match", "\"v1\""))
        .and(body_json(serde_json::json!({ "content": FILLED })))
        .respond_with(ResponseTemplate::new(200).insert_header("ETag", "\"v2\"").set_body_json(serde_json::json!({ "path": QA, "id": 7 })))
        .expect(1)
        .mount(&s)
        .await;
    let tmp = tempfile::tempdir().unwrap();
    workspace(tmp.path(), false);
    let before = std::fs::read(tmp.path().join("feature").join(REGISTRY)).unwrap();
    let r = save_answers(&client(&s), tmp.path(), "org", &ws(), &req(), &text_sha(FILLED), &signer()).await;
    assert_eq!(r, Ok(AnswersSaved::Saved));
    // The workspace folder is untouched.
    let after = std::fs::read(tmp.path().join("feature").join(REGISTRY)).unwrap();
    assert_eq!(before, after);
    assert!(!tmp.path().join("feature").join("test-analysis").exists());
}

#[tokio::test]
async fn a_refused_version_on_write_is_changed() {
    let s = MockServer::start().await;
    serve_page(&s, PAGE, "\"v1\"").await;
    serve_put(&s, 412, 1).await;
    let tmp = tempfile::tempdir().unwrap();
    workspace(tmp.path(), false);
    let r = save_answers(&client(&s), tmp.path(), "org", &ws(), &req(), &text_sha(FILLED), &signer()).await;
    assert_eq!(r, Ok(AnswersSaved::Changed));
}

#[tokio::test]
async fn a_page_that_moved_before_the_save_writes_nothing() {
    let s = MockServer::start().await;
    serve_page(&s, PAGE, "\"v2\"").await;
    serve_put(&s, 200, 0).await;
    let tmp = tempfile::tempdir().unwrap();
    workspace(tmp.path(), false);
    let r = save_answers(&client(&s), tmp.path(), "org", &ws(), &req(), &text_sha(FILLED), &signer()).await;
    assert_eq!(r, Ok(AnswersSaved::Changed));
}

#[tokio::test]
async fn answers_that_differ_from_what_was_shown_are_refused() {
    let s = MockServer::start().await;
    serve_page(&s, PAGE, "\"v1\"").await;
    serve_put(&s, 200, 0).await;
    let tmp = tempfile::tempdir().unwrap();
    workspace(tmp.path(), false);
    let r = save_answers(&client(&s), tmp.path(), "org", &ws(), &req(), &text_sha(PAGE), &signer()).await;
    assert_eq!(r, Err(SHOWN_MOVED.to_string()));
}

#[tokio::test]
async fn a_local_only_workspace_saves_nothing() {
    let s = MockServer::start().await;
    let tmp = tempfile::tempdir().unwrap();
    workspace(tmp.path(), true);
    let r = save_answers(&client(&s), tmp.path(), "org", &ws(), &req(), &text_sha(FILLED), &signer()).await;
    assert_eq!(r, Err(LOCAL_ONLY_SAVE.to_string()));
    let p = preview_answers(&client(&s), tmp.path(), "org", &ws(), &req(), &signer()).await;
    assert_eq!(p, Err(LOCAL_ONLY_SAVE.to_string()));
    assert!(s.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn write_failures_are_house_sentences() {
    for (status, want) in [(403u16, FORBIDDEN_WRITE), (500, SAVE_FAILED)] {
        let s = MockServer::start().await;
        serve_page(&s, PAGE, "\"v1\"").await;
        serve_put(&s, status, 1).await;
        let tmp = tempfile::tempdir().unwrap();
        workspace(tmp.path(), false);
        let e = save_answers(&client(&s), tmp.path(), "org", &ws(), &req(), &text_sha(FILLED), &signer())
            .await
            .unwrap_err();
        assert_eq!(e, want, "status {status}");
        assert!(!e.contains("http"));
    }
}

#[tokio::test]
async fn a_picked_feature_writes_only_its_questions_page() {
    let s = MockServer::start().await;
    serve_found(&s, "/Feature").await;
    serve_page(&s, PAGE, "\"v1\"").await;
    serve_put(&s, 200, 1).await;
    // Answer-only: no workspace folder at all, and an organisation with stray spaces.
    let tmp = tempfile::tempdir().unwrap();
    let target = AnswerTarget::Wiki { project: "HRM".into(), wiki: "HRM.wiki".into(), path: "/Feature".into() };
    let r = save_answers(&client(&s), tmp.path(), " org ", &target, &req(), &text_sha(FILLED), &signer()).await;
    assert_eq!(r, Ok(AnswersSaved::Saved));
    let puts: Vec<_> =
        s.received_requests().await.unwrap().into_iter().filter(|r| r.method.as_str() == "PUT").collect();
    assert_eq!(puts.len(), 1);
    assert!(puts[0].url.path().ends_with("/pages"));
    let q: Vec<_> = puts[0].url.query_pairs().filter(|(k, _)| k == "path").collect();
    assert_eq!(q.len(), 1);
    assert_eq!(q[0].1, QA);
}

#[tokio::test]
async fn a_refusal_from_the_text_writes_nothing() {
    let s = MockServer::start().await;
    serve_page(&s, PAGE, "\"v1\"").await;
    serve_put(&s, 200, 0).await;
    let tmp = tempfile::tempdir().unwrap();
    workspace(tmp.path(), false);
    let mut bad = req();
    bad.answers = vec![a(3, "x", None)];
    let e = save_answers(&client(&s), tmp.path(), "org", &ws(), &bad, &text_sha(FILLED), &signer())
        .await
        .unwrap_err();
    assert_eq!(e, not_open(3));
}
