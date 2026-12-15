//! Answering into a workspace's own questions-and-answers.md: a local-only
//! workspace, or one whose questions page is not on the wiki yet.

use std::path::{Path, PathBuf};

use v2_lib::ado::AdoClient;
use v2_lib::skills::answers::fill::fill_answers;
use v2_lib::skills::answers::local::LOCAL_PAGE;
use v2_lib::skills::answers::read::read_questions;
use v2_lib::skills::answers::save::{preview_answers, save_answers, Signer};
use v2_lib::skills::answers::view::{
    AnswerInput, AnswerRole, AnswerStore, AnswerTarget, AnswersPreview, AnswersRequest, AnswersSaved, QuestionsRead,
};
use v2_lib::skills::workspace::{new_registry, save, text_sha, WikiBlock, REGISTRY};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const PAGE: &str = include_str!("../fixtures/answers/questions-page.md");
const QA: &str = "/Feature/Test Analysis/Questions and answers";
const PAGES: &str = "/org/HRM/_apis/wiki/wikis/HRM.wiki/pages";

fn a(q: u32, answer: &str) -> AnswerInput {
    AnswerInput { q, answer: answer.into(), document_updated: None }
}
fn req(version: &str) -> AnswersRequest {
    AnswersRequest {
        version: version.into(),
        answers: vec![a(1, "Half days count as 0.5."), a(4, "Use the leave balance service.")],
        role: AnswerRole::Ba,
    }
}
fn signer() -> Signer {
    Signer { name: "Avin Alwis".into(), date: "2026-12-11".into() }
}
fn filled(text: &str) -> String {
    let r = req("");
    fill_answers(text, &r.answers, "Avin Alwis", AnswerRole::Ba, "2026-12-11").unwrap()
}

/// A workspace named `feature`; `file` is written as its local questions file.
fn workspace(root: &Path, local_only: bool, file: Option<&str>) -> PathBuf {
    let dir = root.join("feature");
    let mut reg = new_registry(WikiBlock {
        organization: "https://dev.azure.com/org".into(),
        project: "HRM".into(),
        wiki: "HRM.wiki".into(),
        feature_path: "/Feature".into(),
        feature_id: 1234.into(),
    });
    reg.local_only = local_only;
    save(&dir, &mut reg).unwrap();
    if let Some(text) = file {
        std::fs::create_dir_all(dir.join("test-analysis")).unwrap();
        std::fs::write(local_file(&dir), text).unwrap();
    }
    dir
}
fn local_file(dir: &Path) -> PathBuf {
    dir.join("test-analysis").join("questions-and-answers.md")
}

fn client(s: &MockServer) -> AdoClient {
    AdoClient::with_base_url("t".into(), s.uri())
}
fn ws() -> AnswerTarget {
    AnswerTarget::Workspace { feature: "feature".into() }
}

async fn wiki_answers(s: &MockServer, status: u16) {
    Mock::given(method("GET"))
        .and(path(PAGES))
        .and(query_param("path", QA))
        .respond_with(ResponseTemplate::new(status))
        .mount(s)
        .await;
}

/// Every file under `dir`, with its bytes, in path order.
fn snapshot(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let b = std::fs::read(&p).unwrap();
                out.push((p, b));
            }
        }
    }
    out.sort();
    out
}

#[tokio::test]
async fn a_local_only_workspace_reads_its_local_file() {
    let s = MockServer::start().await;
    let tmp = tempfile::tempdir().unwrap();
    workspace(tmp.path(), true, Some(PAGE));
    let r = read_questions(&client(&s), tmp.path(), "org", &ws(), Some("Avin Alwis".into())).await.unwrap();
    assert_eq!(
        r,
        QuestionsRead::Page {
            title: "Feature".into(),
            page_path: LOCAL_PAGE.into(),
            text: PAGE.into(),
            version: text_sha(PAGE),
            answering_as: Some("Avin Alwis".into()),
            newer_on_wiki: false,
            store: AnswerStore::WorkspaceLocalOnly,
        }
    );
    assert_eq!(LOCAL_PAGE, "Questions and answers");
}

#[tokio::test]
async fn local_only_never_calls_the_wiki() {
    let s = MockServer::start().await;
    Mock::given(wiremock::matchers::any()).respond_with(ResponseTemplate::new(500)).expect(0).mount(&s).await;
    let tmp = tempfile::tempdir().unwrap();
    let dir = workspace(tmp.path(), true, Some(PAGE));
    let r = read_questions(&client(&s), tmp.path(), "org", &ws(), None).await.unwrap();
    let QuestionsRead::Page { version, .. } = r else { panic!("{r:?}") };
    let p = preview_answers(&client(&s), tmp.path(), "org", &ws(), &req(&version), &signer()).await.unwrap();
    let AnswersPreview::Ready { shown, page_path, .. } = p else { panic!("{p:?}") };
    assert_eq!(page_path, LOCAL_PAGE);
    let saved = save_answers(&client(&s), tmp.path(), "org", &ws(), &req(&version), &shown, &signer()).await;
    assert_eq!(saved, Ok(AnswersSaved::Saved));
    assert_eq!(std::fs::read_to_string(local_file(&dir)).unwrap(), filled(PAGE));
    assert!(s.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn an_unpublished_workspace_reads_its_local_file() {
    let s = MockServer::start().await;
    wiki_answers(&s, 404).await;
    let tmp = tempfile::tempdir().unwrap();
    workspace(tmp.path(), false, Some(PAGE));
    let r = read_questions(&client(&s), tmp.path(), "org", &ws(), None).await.unwrap();
    match r {
        QuestionsRead::Page { store, version, page_path, newer_on_wiki, .. } => {
            assert_eq!(store, AnswerStore::Workspace);
            assert_eq!(version, text_sha(PAGE));
            assert_eq!(page_path, LOCAL_PAGE);
            assert!(!newer_on_wiki);
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn no_local_file_is_no_questions_yet() {
    let s = MockServer::start().await;
    wiki_answers(&s, 404).await;
    for local_only in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        workspace(tmp.path(), local_only, None);
        let r = read_questions(&client(&s), tmp.path(), "org", &ws(), None).await.unwrap();
        assert_eq!(r, QuestionsRead::NoQuestionsYet);
    }
}

#[tokio::test]
async fn a_failed_wiki_read_never_falls_back_to_the_local_file() {
    let s = MockServer::start().await;
    wiki_answers(&s, 500).await;
    let tmp = tempfile::tempdir().unwrap();
    let dir = workspace(tmp.path(), false, Some(PAGE));
    let r = read_questions(&client(&s), tmp.path(), "org", &ws(), None).await;
    assert!(r.is_err(), "{r:?}");
    let sent = req(&text_sha(PAGE));
    assert!(save_answers(&client(&s), tmp.path(), "org", &ws(), &sent, &text_sha(&filled(PAGE)), &signer())
        .await
        .is_err());
    assert!(preview_answers(&client(&s), tmp.path(), "org", &ws(), &sent, &signer()).await.is_err());
    assert_eq!(std::fs::read_to_string(local_file(&dir)).unwrap(), PAGE);
}

#[tokio::test]
async fn a_local_save_fills_the_answer_and_changes_nothing_else() {
    let s = MockServer::start().await;
    wiki_answers(&s, 404).await;
    let tmp = tempfile::tempdir().unwrap();
    let dir = workspace(tmp.path(), false, Some(PAGE));
    std::fs::write(dir.join("test-analysis").join("test-analysis.md"), "# Analysis\n").unwrap();
    let before = snapshot(&dir);
    let r = req(&text_sha(PAGE));
    let p = preview_answers(&client(&s), tmp.path(), "org", &ws(), &r, &signer()).await.unwrap();
    let AnswersPreview::Ready { old_text, new_text, shown, .. } = p else { panic!("{p:?}") };
    assert_eq!(old_text, PAGE);
    assert_eq!(new_text, filled(PAGE));
    assert_eq!(snapshot(&dir), before, "a preview writes nothing");
    let saved = save_answers(&client(&s), tmp.path(), "org", &ws(), &r, &shown, &signer()).await;
    assert_eq!(saved, Ok(AnswersSaved::Saved));
    let after = snapshot(&dir);
    assert_eq!(after.len(), before.len());
    for ((pa, ba), (pb, bb)) in after.iter().zip(before.iter()) {
        assert_eq!(pa, pb);
        if *pa == local_file(&dir) {
            assert_eq!(String::from_utf8(ba.clone()).unwrap(), filled(PAGE));
        } else {
            assert_eq!(ba, bb, "{} changed", pa.display());
        }
    }
    assert!(dir.join(REGISTRY).is_file());
}

#[tokio::test]
async fn a_file_changed_after_preview_is_not_overwritten() {
    let s = MockServer::start().await;
    wiki_answers(&s, 404).await;
    let tmp = tempfile::tempdir().unwrap();
    let dir = workspace(tmp.path(), false, Some(PAGE));
    let r = req(&text_sha(PAGE));
    let AnswersPreview::Ready { shown, .. } =
        preview_answers(&client(&s), tmp.path(), "org", &ws(), &r, &signer()).await.unwrap()
    else {
        panic!()
    };
    let changed = format!("{PAGE}\nAn edit made meanwhile.\n");
    std::fs::write(local_file(&dir), &changed).unwrap();
    let saved = save_answers(&client(&s), tmp.path(), "org", &ws(), &r, &shown, &signer()).await;
    assert_eq!(saved, Ok(AnswersSaved::Changed));
    assert_eq!(std::fs::read_to_string(local_file(&dir)).unwrap(), changed);
}

#[tokio::test]
async fn a_crlf_file_saves() {
    let s = MockServer::start().await;
    let tmp = tempfile::tempdir().unwrap();
    let crlf = PAGE.replace('\n', "\r\n");
    let dir = workspace(tmp.path(), true, Some(&crlf));
    let read = read_questions(&client(&s), tmp.path(), "org", &ws(), None).await.unwrap();
    let QuestionsRead::Page { text, version, .. } = read else { panic!("{read:?}") };
    assert_eq!(text, PAGE);
    assert_eq!(version, text_sha(&crlf));
    let r = req(&version);
    let AnswersPreview::Ready { old_text, shown, .. } =
        preview_answers(&client(&s), tmp.path(), "org", &ws(), &r, &signer()).await.unwrap()
    else {
        panic!()
    };
    assert_eq!(old_text, PAGE);
    let saved = save_answers(&client(&s), tmp.path(), "org", &ws(), &r, &shown, &signer()).await;
    assert_eq!(saved, Ok(AnswersSaved::Saved));
    assert_eq!(std::fs::read_to_string(local_file(&dir)).unwrap(), filled(PAGE));
}

#[tokio::test]
async fn a_cleared_feature_is_not_answered() {
    let s = MockServer::start().await;
    let tmp = tempfile::tempdir().unwrap();
    let r = req("x");
    assert!(read_questions(&client(&s), tmp.path(), "org", &ws(), None).await.is_err());
    assert!(preview_answers(&client(&s), tmp.path(), "org", &ws(), &r, &signer()).await.is_err());
    assert!(save_answers(&client(&s), tmp.path(), "org", &ws(), &r, "x", &signer()).await.is_err());
    assert!(std::fs::read_dir(tmp.path()).unwrap().next().is_none(), "nothing is created");
}

#[tokio::test]
async fn answer_text_is_never_logged() {
    let _log = crate::serial::log_tail();
    let s = MockServer::start().await;
    let tmp = tempfile::tempdir().unwrap();
    let dir = workspace(tmp.path(), true, Some(PAGE));
    let secret = "zebra-quokka-9931 is the answer";
    let r = AnswersRequest { version: text_sha(PAGE), answers: vec![a(1, secret)], role: AnswerRole::Ba };
    let AnswersPreview::Ready { shown, .. } =
        preview_answers(&client(&s), tmp.path(), "org", &ws(), &r, &signer()).await.unwrap()
    else {
        panic!()
    };
    assert_eq!(save_answers(&client(&s), tmp.path(), "org", &ws(), &r, &shown, &signer()).await, Ok(AnswersSaved::Saved));
    assert!(std::fs::read_to_string(local_file(&dir)).unwrap().contains("zebra-quokka-9931"));
    for l in v2_lib::applog::recent(6000) {
        assert!(!l.message.contains("zebra-quokka"), "answer text in the log");
    }
}

fn log_has(needle: &str) -> bool {
    v2_lib::applog::recent(6000).iter().any(|l| l.message.contains(needle))
}

#[tokio::test]
async fn failed_local_reads_and_writes_log_no_path() {
    let _log = crate::serial::log_tail();
    let s = MockServer::start().await;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("pathmarker-zq81");
    std::fs::create_dir_all(&root).unwrap();
    let dir = workspace(&root, true, None);
    // A folder where the file should be: the read fails.
    std::fs::create_dir_all(local_file(&dir)).unwrap();
    assert!(read_questions(&client(&s), &root, "org", &ws(), None).await.is_err());
    std::fs::remove_dir(local_file(&dir)).unwrap();
    // A read-only file: the write fails.
    std::fs::write(local_file(&dir), PAGE).unwrap();
    let mut perm = std::fs::metadata(local_file(&dir)).unwrap().permissions();
    perm.set_readonly(true);
    std::fs::set_permissions(local_file(&dir), perm.clone()).unwrap();
    // Block the temp-file write too: a folder named like the temp target is not portable, so
    // lock the whole folder's file by making the destination read-only and trying to save.
    let r = req(&text_sha(PAGE));
    let _ = save_answers(&client(&s), &root, "org", &ws(), &r, &text_sha(&filled(PAGE)), &signer()).await;
    perm.set_readonly(false);
    std::fs::set_permissions(local_file(&dir), perm).unwrap();
    assert!(!log_has("pathmarker-zq81"), "a workspace path is in the log");
}

#[tokio::test]
async fn save_local_rechecks_the_file_under_the_lock() {
    use v2_lib::skills::answers::local::save_local;
    let tmp = tempfile::tempdir().unwrap();
    let dir = workspace(tmp.path(), true, Some(PAGE));
    let r = save_local(tmp.path(), "org", "feature", "stale-sha", "replaced").await;
    assert_eq!(r, Ok(AnswersSaved::Changed));
    assert_eq!(std::fs::read_to_string(local_file(&dir)).unwrap(), PAGE);

    let tmp = tempfile::tempdir().unwrap();
    let dir = workspace(tmp.path(), true, None);
    let r = save_local(tmp.path(), "org", "feature", &text_sha(PAGE), "replaced").await;
    assert_eq!(r, Ok(AnswersSaved::Changed));
    assert!(!dir.join("test-analysis").exists(), "nothing is created");
}
