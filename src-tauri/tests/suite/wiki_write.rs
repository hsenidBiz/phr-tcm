//! The audited wiki writes: guards, If-Match, base64 attachments, the comment.

use base64::Engine;
use v2_lib::ado::wiki_read::WikiRef;
use v2_lib::ado::wiki_write::{attachment_name_allowed, page_allowed, WikiWriteError};
use v2_lib::ado::AdoClient;
use wiremock::matchers::{body_string, header, header_exists, method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

fn wref() -> WikiRef {
    WikiRef { org: "org".into(), project: "HRM".into(), wiki: "HRM.wiki".into() }
}

const PAGE: &str = "/F/Test Analysis/Test analysis";

#[test]
fn refuses_feature_requirement_and_solution_pages() {
    for bad in [
        "/F",
        "/F/Requirement",
        "/F/Requirements/Doc A",
        "/F/solution design",
        "/G/Test Analysis",
        "/F/Test Analysis/x/y",
        "/F/../Test Analysis",
        "/F/./Test Analysis",
        "/F//Test Analysis",
        "/F/Test Analysis/",
        "/F\\Test Analysis",
        "F/Test Analysis",
        "/f/Test Analysis",
        "/F/... /Test Analysis",
        "/F/.../x",
        "/F/ Test Analysis",
        "/F/Test Analysis ",
        "/F/ ../Test Analysis",
    ] {
        assert!(page_allowed("/F", bad).is_err(), "{bad} must be refused");
    }
    assert!(page_allowed("/F", "/F/Test Analysis").is_ok());
    assert!(page_allowed("/F", "/F/test design/Test cases").is_ok());
    assert!(page_allowed("/F/../G", "/F/../G/Test Analysis").is_err());
}

#[test]
fn attachment_names() {
    assert!(attachment_name_allowed("F1234-journeys-v2.svg").is_ok());
    assert!(attachment_name_allowed("F1234-test-cases-v10.json").is_ok());
    for bad in ["journeys.svg", "F12-x-v1.png", "F12-../a-v1.svg", "F-x-v1.svg", "F12-x-v.svg", "F12--v1.svg"] {
        assert!(attachment_name_allowed(bad).is_err(), "{bad} must be refused");
    }
}

#[tokio::test]
async fn update_sends_if_match() {
    let s = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/org/HRM/_apis/wiki/wikis/HRM.wiki/pages"))
        .and(query_param("path", PAGE))
        .and(header("If-Match", "\"v1\""))
        .and(body_string(serde_json::json!({"content":"hello"}).to_string()))
        .respond_with(ResponseTemplate::new(200).insert_header("ETag", "\"v2\""))
        .expect(1)
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let r = c.put_wiki_page(&wref(), "/F", PAGE, "hello", Some("\"v1\"")).await;
    assert_eq!(r, Ok("\"v2\"".to_string()));
}

#[tokio::test]
async fn moved_version_is_changed() {
    for code in [412, 409] {
        // 409 with no version sent (a create) means someone made the page since the read.
        let version = if code == 409 { None } else { Some("\"v1\"") };
        let s = MockServer::start().await;
        Mock::given(method("PUT")).respond_with(ResponseTemplate::new(code)).mount(&s).await;
        let c = AdoClient::with_base_url("t".into(), s.uri());
        let e = c.put_wiki_page(&wref(), "/F", PAGE, "x", version).await.unwrap_err();
        assert_eq!(e, WikiWriteError::Changed { path: PAGE.to_string() });
        assert!(e.to_string().contains("changed on the wiki since it was read"));
    }
}

#[tokio::test]
async fn create_sends_no_if_match() {
    let s = MockServer::start().await;
    let no_if_match = |r: &Request| !r.headers.contains_key("if-match");
    Mock::given(method("PUT"))
        .and(move |r: &Request| no_if_match(r))
        .respond_with(ResponseTemplate::new(201).insert_header("ETag", "\"v1\""))
        .expect(1)
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    assert_eq!(c.put_wiki_page(&wref(), "/F", PAGE, "x", None).await, Ok("\"v1\"".to_string()));
}

#[tokio::test]
async fn saved_without_a_version_is_refused() {
    let s = MockServer::start().await;
    Mock::given(method("PUT")).respond_with(ResponseTemplate::new(200)).mount(&s).await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let e = c.put_wiki_page(&wref(), "/F", PAGE, "x", Some("\"v1\"")).await.unwrap_err();
    assert_eq!(
        e.to_string(),
        "The page was saved but Azure DevOps returned no version: run skill_setup before the next publish."
    );
}

#[tokio::test]
async fn attachment_409_is_name_taken() {
    let s = MockServer::start().await;
    Mock::given(method("PUT")).respond_with(ResponseTemplate::new(409)).mount(&s).await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let e = c.put_wiki_attachment(&wref(), "F1-x-v1.svg", b"a").await.unwrap_err();
    assert_eq!(e, WikiWriteError::NameTaken);
    assert_eq!(e.to_string(), "That attachment name is already taken on the wiki");

    let s = MockServer::start().await;
    Mock::given(method("PUT"))
        .respond_with(ResponseTemplate::new(400).set_body_string("The attachment already exists"))
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    assert_eq!(c.put_wiki_attachment(&wref(), "F1-x-v1.svg", b"a").await.unwrap_err(), WikiWriteError::NameTaken);
}

#[tokio::test]
async fn attachment_body_is_base64() {
    let bytes: Vec<u8> = vec![0, 159, 146, 150, 255, 1, 2, 3];
    let s = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/org/HRM/_apis/wiki/wikis/HRM.wiki/attachments"))
        .and(query_param("name", "F1-x-v1.svg"))
        .and(header("Content-Type", "application/octet-stream"))
        .and(body_string(base64::engine::general_purpose::STANDARD.encode(&bytes)))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "name":"F1-x-v1.svg","path":"/.attachments/F1-x-v1.svg"
        })))
        .expect(1)
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let p = c.put_wiki_attachment(&wref(), "F1-x-v1.svg", &bytes).await.unwrap();
    assert_eq!(p, "/.attachments/F1-x-v1.svg");
}

#[tokio::test]
async fn an_attachment_answer_with_no_path_is_a_sentence_not_a_status() {
    let s = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/org/HRM/_apis/wiki/wikis/HRM.wiki/attachments"))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"name": "F1-x-v1.svg"})))
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let e = c.put_wiki_attachment(&wref(), "F1-x-v1.svg", b"a").await.unwrap_err();
    assert!(matches!(e, WikiWriteError::Refused(_)), "{e:?}");
    assert!(!e.to_string().contains("201") && !e.to_string().contains("200"), "{e}");
}

#[tokio::test]
async fn comment_reads_id_or_comment_id() {
    for body in [serde_json::json!({"id":50,"text":"x"}), serde_json::json!({"commentId":50})] {
        let s = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/org/HRM/_apis/wit/workItems/7/comments"))
            .and(query_param("api-version", "7.1-preview.4"))
            .and(body_string(serde_json::json!({"text":"<p>hi</p>"}).to_string()))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&s)
            .await;
        let c = AdoClient::with_base_url("t".into(), s.uri());
        assert_eq!(c.post_work_item_comment("org", "HRM", 7, "<p>hi</p>").await, Ok(50));
    }
}

#[tokio::test]
async fn refusal_sends_nothing() {
    let s = MockServer::start().await;
    Mock::given(header_exists("authorization")).respond_with(ResponseTemplate::new(200)).expect(0).mount(&s).await;
    let c = AdoClient::with_base_url("t".into(), s.uri());

    for bad in ["/F/Requirement", "/F/Test Analysis/../Requirement", "/F"] {
        assert!(matches!(
            c.put_wiki_page(&wref(), "/F", bad, "x", None).await,
            Err(WikiWriteError::Refused(_))
        ));
    }
    assert!(matches!(
        c.put_wiki_attachment(&wref(), "journeys.svg", b"a").await,
        Err(WikiWriteError::Refused(_))
    ));
    for (org, project, wiki) in [("org", "..", "w"), ("..", "p", "w"), ("org", "p", "."), ("org", "a/b", "w"), ("", "p", "w")] {
        let w = WikiRef { org: org.into(), project: project.into(), wiki: wiki.into() };
        assert!(matches!(
            c.put_wiki_page(&w, "/F", PAGE, "x", None).await,
            Err(WikiWriteError::Refused(_))
        ));
        assert!(matches!(
            c.put_wiki_attachment(&w, "F1-x-v1.svg", b"a").await,
            Err(WikiWriteError::Refused(_))
        ));
    }
    assert!(matches!(
        c.post_work_item_comment("org", "..", 7, "x").await,
        Err(WikiWriteError::Refused(_))
    ));
    assert!(matches!(
        c.post_work_item_comment("org", "HRM", 0, "x").await,
        Err(WikiWriteError::Refused(_))
    ));
    // MockServer verifies expect(0) on drop.
}

#[tokio::test]
async fn a_409_with_a_version_is_changed_too() {
    let s = MockServer::start().await;
    Mock::given(method("PUT")).respond_with(ResponseTemplate::new(409)).mount(&s).await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let e = c.put_wiki_page(&wref(), "/F", PAGE, "x", Some("\"v1\"")).await.unwrap_err();
    assert_eq!(e, WikiWriteError::Changed { path: PAGE.to_string() });
}

#[tokio::test]
async fn does_not_exist_is_not_name_taken() {
    let s = MockServer::start().await;
    Mock::given(method("PUT"))
        .respond_with(ResponseTemplate::new(404).set_body_string("The wiki does not exist"))
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    assert_eq!(
        c.put_wiki_attachment(&wref(), "F1-x-v1.svg", b"a").await.unwrap_err(),
        WikiWriteError::Ado(v2_lib::ado::AdoError::NotFound)
    );
    let s = MockServer::start().await;
    Mock::given(method("PUT"))
        .respond_with(ResponseTemplate::new(400).set_body_string("TF200016: The project does not exist"))
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let e = c.put_wiki_attachment(&wref(), "F1-x-v1.svg", b"a").await.unwrap_err();
    assert!(!matches!(e, WikiWriteError::NameTaken));
}

#[tokio::test]
async fn a_taken_attachment_name_is_seen_whatever_status_the_wiki_gives() {
    let s = MockServer::start().await;
    Mock::given(method("PUT"))
        .respond_with(ResponseTemplate::new(500).set_body_string(
            "The wiki attachment creation failed with message : The path '/.attachments/a.svg' specified in the add operation already exists. Please specify a new path.",
        ))
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let err = c.put_wiki_attachment(&wref(), "F1-x-v1.svg", b"a").await.unwrap_err();
    assert!(matches!(err, WikiWriteError::NameTaken), "{err:?}");
}

#[tokio::test]
async fn a_busy_server_is_still_an_error() {
    let s = MockServer::start().await;
    Mock::given(method("PUT")).respond_with(ResponseTemplate::new(500).set_body_string("The server is busy")).mount(&s).await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let err = c.put_wiki_attachment(&wref(), "F1-x-v1.svg", b"a").await.unwrap_err();
    assert!(!matches!(err, WikiWriteError::NameTaken), "{err:?}");
    let text = err.to_string();
    assert!(!text.contains("http") && !text.contains(&s.uri()), "{text}");
}

#[tokio::test]
async fn comment_without_an_id_is_refused() {
    let s = MockServer::start().await;
    Mock::given(method("POST")).respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({}))).mount(&s).await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    assert_eq!(
        c.post_work_item_comment("org", "HRM", 7, "x").await,
        Err(WikiWriteError::Refused("The comment was posted but Azure DevOps returned no id.".into()))
    );
}
