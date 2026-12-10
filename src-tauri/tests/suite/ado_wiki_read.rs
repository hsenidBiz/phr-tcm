//! Wiki reads that keep the page version, the tree, attachments, the feature
//! page resolver and the short work item lookup.

use v2_lib::ado::wiki_read::{resolve_feature_page, FeatureRef, WikiRef};
use v2_lib::ado::{AdoClient, AdoError, NET_GENERIC, NET_TIMEOUT, NET_UNREACHABLE};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn wref() -> WikiRef {
    WikiRef { org: "org".into(), project: "HRM".into(), wiki: "HRM.wiki".into() }
}

#[tokio::test]
async fn page_with_etag() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/org/HRM/_apis/wiki/wikis/HRM.wiki/pages"))
        .and(query_param("path", "/F/Requirement"))
        .and(query_param("includeContent", "true"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("ETag", "\"abc\"")
                .set_body_json(serde_json::json!({"id":51,"path":"/F/Requirement","content":"x"})),
        )
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let p = c.wiki_page_versioned(&wref(), "/F/Requirement", true).await.unwrap().unwrap();
    assert_eq!(p.version, Some("\"abc\"".to_string()));
    assert_eq!(p.id, Some(51));
    assert_eq!(p.content, "x");
}

#[tokio::test]
async fn missing_page_is_none() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ResponseTemplate::new(404)).mount(&s).await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    assert_eq!(c.wiki_page_versioned(&wref(), "/Nope", true).await.unwrap(), None);
}

#[tokio::test]
async fn tree_reads_sub_pages() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(query_param("recursionLevel", "full"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "path":"/F","id":1,
            "subPages":[{"path":"/F/A","id":2,"subPages":[{"path":"/F/A/B","id":3}]}]
        })))
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let t = c.wiki_tree(&wref(), "/F").await.unwrap();
    assert_eq!(t.sub_pages.len(), 1);
    assert_eq!(t.sub_pages[0].sub_pages[0].path, "/F/A/B");
    assert_eq!(t.sub_pages[0].sub_pages[0].id, Some(3));
}

#[tokio::test]
async fn page_path_by_id() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/org/HRM/_apis/wiki/wikis/HRM.wiki/pages/123"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"path":"/A/B"})))
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    assert_eq!(c.wiki_page_path_by_id(&wref(), 123).await.unwrap(), "/A/B");
}

#[tokio::test]
async fn attachment_reads_through_the_repository() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/org/HRM/_apis/wiki/wikis/HRM.wiki"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"repositoryId":"r-1"})))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/org/HRM/_apis/git/repositories/r-1/items"))
        .and(query_param("path", "/.attachments/a.png"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![1u8, 2, 3]))
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    assert_eq!(c.wiki_attachment_bytes(&wref(), "a.png").await.unwrap(), vec![1, 2, 3]);
}

#[tokio::test]
async fn attachment_name_must_be_plain() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ResponseTemplate::new(200)).expect(0).mount(&s).await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    for bad in ["../x", "a/b", "a\\b", ""] {
        assert!(c.wiki_attachment_bytes(&wref(), bad).await.is_err(), "{bad}");
    }
    let mut w = wref();
    w.wiki = "a/b".into();
    assert!(c.wiki_page_versioned(&w, "/A", true).await.is_err());
    w.wiki = "..".into();
    assert!(c.wiki_tree(&w, "/A").await.is_err());
}

#[test]
fn resolve_feature_page_forms() {
    let (w, f) = resolve_feature_page(
        "https://dev.azure.com/org/HRM/_wiki/wikis/HRM.wiki/123/Feature-A",
        "org",
        "HRM",
        None,
    )
    .unwrap();
    assert_eq!(w, wref());
    assert_eq!(f, FeatureRef::Id(123));

    let (_, f) = resolve_feature_page(
        "https://dev.azure.com/org/HRM/_wiki/wikis/HRM.wiki?pagePath=%2FA%2FB",
        "org",
        "HRM",
        None,
    )
    .unwrap();
    assert_eq!(f, FeatureRef::Path("/A/B".into()));

    let e = resolve_feature_page(
        "https://dev.azure.com/other/HRM/_wiki/wikis/HRM.wiki/123/Feature-A",
        "org",
        "HRM",
        None,
    )
    .unwrap_err();
    assert_eq!(e, "The page is not in the organization Test Case Manager is signed in to.");

    assert!(resolve_feature_page("/A", "org", "HRM", None).is_err());
    let (w, f) = resolve_feature_page("/A", "org", "HRM", Some("HRM.wiki")).unwrap();
    assert_eq!(w, wref());
    assert_eq!(f, FeatureRef::Path("/A".into()));
    assert!(resolve_feature_page("just words", "org", "HRM", Some("HRM.wiki")).is_err());
}

#[tokio::test]
async fn work_item_brief_reads_fields() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/org/_apis/wit/workitems/77"))
        .and(query_param("fields", "System.Title,System.WorkItemType,System.TeamProject"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id":77,"fields":{"System.Title":"T","System.WorkItemType":"Product Backlog Item","System.TeamProject":"HRM"}
        })))
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let b = c.work_item_brief("org", 77).await.unwrap();
    assert_eq!((b.id, b.title.as_str(), b.work_item_type.as_str(), b.project.as_str()), (77, "T", "Product Backlog Item", "HRM"));
}

#[tokio::test]
async fn work_item_brief_refuses_a_route_moving_org_without_a_request() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ResponseTemplate::new(200)).expect(0).mount(&s).await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    for org in ["..", ".", "", " ", "a/b", r"a\b"] {
        assert!(matches!(c.work_item_brief(org, 77).await, Err(AdoError::NotFound)), "{org:?}");
    }
    assert!(s.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn transport_error_names_no_url() {
    let addr = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap()
    };
    let c = AdoClient::with_base_url("t".into(), format!("http://{addr}"));
    let err = c.wiki_page_versioned(&wref(), "/A", true).await.unwrap_err();
    let AdoError::Network(s) = err else { panic!("{err:?}") };
    assert!([NET_TIMEOUT, NET_UNREACHABLE, NET_GENERIC].contains(&s.as_str()), "{s}");
    assert!(!s.contains("127.0.0.1"));
}

#[tokio::test]
async fn dot_segments_are_refused_before_any_request() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ResponseTemplate::new(200)).expect(0).mount(&s).await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    for (org, project, wiki) in [("org", "HRM", "."), ("org", "..", "W"), ("..", "HRM", "W"), ("org", "HRM", "")] {
        let w = WikiRef { org: org.into(), project: project.into(), wiki: wiki.into() };
        assert!(c.wiki_page_versioned(&w, "/A", true).await.is_err(), "{org}/{project}/{wiki}");
        assert!(c.wiki_tree(&w, "/A").await.is_err());
        assert!(c.wiki_page_path_by_id(&w, 1).await.is_err());
        assert!(c.wiki_attachment_bytes(&w, "a.png").await.is_err());
    }
}

#[test]
fn encoded_dot_segments_in_a_link_are_refused() {
    for url in [
        "https://dev.azure.com/org/%2E%2E/_wiki/wikis/W/1/X",
        "https://dev.azure.com/org/HRM/_wiki/wikis/%2E/1/X",
        "https://dev.azure.com/org/HRM/_wiki/wikis/%2E%2E?pagePath=%2FA",
    ] {
        assert!(resolve_feature_page(url, "org", "HRM", None).is_err(), "{url}");
    }
    assert!(resolve_feature_page("/A", "org", "..", Some("W")).is_err());
}

#[tokio::test]
async fn attachment_over_the_cap_is_refused() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/org/HRM/_apis/wiki/wikis/HRM.wiki"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"repositoryId":"r-1"})))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/org/HRM/_apis/git/repositories/r-1/items"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![0u8; 20 * 1024 * 1024 + 1]))
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let err = c.wiki_attachment_bytes(&wref(), "big.mp4").await.unwrap_err();
    assert!(err.user_text().contains("too large"), "{err:?}");
    assert!(!err.user_text().contains("http"));
}

#[tokio::test]
async fn awkward_characters_arrive_encoded() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/org/HRM/_apis/wiki/wikis/HRM.wiki/pages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id":1,"path":"/A?b#c&d%e","content":""})))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/org/HRM/_apis/wiki/wikis/HRM.wiki"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"repositoryId":"r-1"})))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/org/HRM/_apis/git/repositories/r-1/items"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![9u8]))
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let p = c.wiki_page_versioned(&wref(), "/A?b#c&d%e", true).await.unwrap().unwrap();
    assert_eq!(p.version, None, "no ETag header gives no version");
    c.wiki_attachment_bytes(&wref(), "a?b#c&d%e.png").await.unwrap();
    let reqs = s.received_requests().await.unwrap();
    let raw: Vec<String> = reqs.iter().map(|r| r.url.query().unwrap_or_default().to_string()).collect();
    assert!(raw.iter().any(|q| q.contains("path=/A%3Fb%23c%26d%25e&")), "{raw:?}");
    assert!(raw.iter().any(|q| q.contains("path=/.attachments/a%3Fb%23c%26d%25e.png&")), "{raw:?}");
}

async fn mount_repo(s: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/org/HRM/_apis/wiki/wikis/HRM.wiki"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"repositoryId":"r-1"})))
        .mount(s)
        .await;
}

#[tokio::test]
async fn a_repository_file_is_read_by_its_path_with_a_get() {
    let s = MockServer::start().await;
    mount_repo(&s).await;
    let body = vec![0xffu8, 0xfe, 0x00, 0x25, 0x50];
    Mock::given(method("GET"))
        .and(path("/org/HRM/_apis/git/repositories/r-1/items"))
        .and(query_param("path", "/Docs/rules.pdf"))
        .and(query_param("download", "true"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(body.clone()))
        .expect(1)
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/org/HRM/_apis/git/repositories/r-1/items"))
        .and(query_param("path", "/.attachments/F1-a-v1.svg"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![9u8]))
        .expect(1)
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    assert_eq!(c.wiki_file_bytes(&wref(), "/Docs/rules.pdf").await.unwrap(), body);
    assert_eq!(c.wiki_attachment_bytes(&wref(), "F1-a-v1.svg").await.unwrap(), vec![9]);
    for r in s.received_requests().await.unwrap() {
        assert_eq!(r.method.as_str(), "GET");
    }
}

#[tokio::test]
async fn a_missing_repository_file_is_not_found() {
    let s = MockServer::start().await;
    mount_repo(&s).await;
    Mock::given(method("GET"))
        .and(path("/org/HRM/_apis/git/repositories/r-1/items"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    assert!(matches!(c.wiki_file_bytes(&wref(), "/Docs/gone.pdf").await, Err(AdoError::NotFound)));
}

#[tokio::test]
async fn a_repository_path_with_dot_dot_is_refused_before_any_request() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ResponseTemplate::new(200)).expect(0).mount(&s).await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    for bad in ["../x", "/a/../b", r"/a\b", "a.png", "/a/./b", "/a/\u{7}b", "", "/.."] {
        let err = c.wiki_file_bytes(&wref(), bad).await.unwrap_err();
        assert_eq!(err.user_text(), "That file path is not one Test Case Manager reads.", "{bad:?}");
        assert!(!err.user_text().contains("http"));
    }
}

#[tokio::test]
async fn a_repository_file_over_the_cap_is_refused() {
    let s = MockServer::start().await;
    mount_repo(&s).await;
    Mock::given(method("GET"))
        .and(path("/org/HRM/_apis/git/repositories/r-1/items"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![0u8; 20 * 1024 * 1024 + 1]))
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let err = c.wiki_file_bytes(&wref(), "/big.mp4").await.unwrap_err();
    assert!(err.user_text().contains("too large"), "{err:?}");
}

#[tokio::test]
async fn the_tree_keeps_each_pages_git_item_path() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/org/HRM/_apis/wiki/wikis/HRM.wiki/pages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "path": "/Feature-1", "id": 1, "gitItemPath": "/Feature-1.md",
            "subPages": [
                {"path": "/Feature-1/Doc-Upload", "id": 2, "gitItemPath": "/Feature-1/Doc%2DUpload.md"},
                {"path": "/Feature-1/Plain", "id": 3}
            ]
        })))
        .mount(&s)
        .await;
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let t = c.wiki_tree(&wref(), "/Feature-1").await.unwrap();
    assert_eq!(t.git_item_path.as_deref(), Some("/Feature-1.md"));
    assert_eq!(t.sub_pages[0].git_item_path.as_deref(), Some("/Feature-1/Doc%2DUpload.md"));
    assert_eq!(t.sub_pages[1].git_item_path, None);
}
