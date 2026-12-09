use v2_lib::skills::source::{
    list_available, parse_marketplace, skills_in_tree, GithubFoundry, Kit, TreeEntry, LIST_FAILED, RATE_LIMITED,
};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

fn entry(path: &str, kind: &str, sha: &str) -> TreeEntry {
    TreeEntry { path: path.into(), kind: kind.into(), sha: sha.into(), size: None }
}

#[test]
fn the_marketplace_keeps_only_plugin_folders() {
    let text = r#"{"plugins":[
        {"name":"a","source":"./plugins/dev-kit"},
        {"name":"b","source":"./plugins/../x"},
        {"name":"c","source":"https://example.com/x"},
        {"name":"d","source":"./other/y"}]}"#;
    let kits = parse_marketplace(text).unwrap();
    assert_eq!(kits, vec![Kit { name: "dev-kit".into(), dir: "plugins/dev-kit".into() }]);
    assert!(parse_marketplace("not json").is_err());
}

#[test]
fn skills_are_found_one_level_under_each_kit() {
    let kits = vec![Kit { name: "qa-kit".into(), dir: "plugins/qa-kit".into() }];
    let tree = vec![
        entry("plugins/qa-kit/skills/phx-a", "tree", "sha-a"),
        entry("plugins/qa-kit/skills/phx-a/SKILL.md", "blob", "b1"),
        entry("plugins/qa-kit/skills/phx-a/tcm.json", "blob", "b2"),
        entry("plugins/qa-kit/skills/phx-a/references/x.md", "blob", "b3"),
        entry("plugins/qa-kit/skills/phx-b", "tree", "sha-b"),
        entry("plugins/qa-kit/skills/phx-b/README.md", "blob", "b4"),
        entry("plugins/qa-kit/skills/phx-b/deep/skills/z", "tree", "sha-z"),
        entry("plugins/qa-kit/skills/phx-b/deep/skills/z/SKILL.md", "blob", "b5"),
    ];
    let found = skills_in_tree(&kits, &tree);
    assert_eq!(found.len(), 1, "{found:?}");
    let s = &found[0];
    assert_eq!((s.kit.as_str(), s.name.as_str()), ("qa-kit", "phx-a"));
    assert_eq!(s.path, "plugins/qa-kit/skills/phx-a");
    assert!(s.mapped);
    assert_eq!(s.files.len(), 3);
    assert_eq!(s.folder_sha, "sha-a");
    assert_eq!(s.description, None);
}

#[test]
fn the_live_source_points_only_at_github() {
    let live = GithubFoundry::live();
    for url in [live.head_url(), live.tree_url(SHA), live.file_url(SHA, ".claude-plugin/marketplace.json")] {
        assert!(
            url.starts_with("https://api.github.com/repos/hsenidBiz/phr-foundry/")
                || url.starts_with("https://raw.githubusercontent.com/hsenidBiz/phr-foundry/"),
            "{url}"
        );
    }
}

fn port_of(server: &MockServer) -> u16 {
    server.address().port()
}

async fn mount_listing(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/repos/hsenidBiz/phr-foundry/commits/main"))
        .and(header("user-agent", "phr-tcm"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "sha": SHA })))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/repos/hsenidBiz/phr-foundry/git/trees/{SHA}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "sha": SHA, "truncated": false,
            "tree": [
                {"path":"plugins/dev-kit/skills/phx-a","type":"tree","sha":"sha-a"},
                {"path":"plugins/dev-kit/skills/phx-a/SKILL.md","type":"blob","sha":"b1","size":10}
            ]
        })))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/raw/hsenidBiz/phr-foundry/{SHA}/.claude-plugin/marketplace.json")))
        .and(header("user-agent", "phr-tcm"))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"plugins":[{"name":"x","source":"./plugins/dev-kit"}]}"#))
        .mount(server)
        .await;
}

#[tokio::test]
async fn a_listing_is_read_from_a_loopback_github() {
    let server = MockServer::start().await;
    mount_listing(&server).await;
    let listing = list_available(&GithubFoundry::loopback(port_of(&server))).await.unwrap();
    assert_eq!(listing.commit, SHA);
    assert_eq!(listing.skills.len(), 1);
    assert_eq!(listing.skills[0].name, "phx-a");
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 3);
    for r in requests {
        assert!(r.headers.get("user-agent").is_some(), "{r:?}");
    }
}

fn skills_log_lines() -> Vec<String> {
    v2_lib::applog::recent(500)
        .into_iter()
        .filter(|l| l.level == "warn" && l.message.starts_with("skills: "))
        .map(|l| l.message)
        .collect()
}

#[tokio::test]
async fn failures_are_sentences_without_a_url() {
    let _log = crate::serial::log_tail();

    let server = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ResponseTemplate::new(500)).mount(&server).await;
    let err = list_available(&GithubFoundry::loopback(port_of(&server))).await.unwrap_err();
    assert_eq!(err, LIST_FAILED);
    assert!(skills_log_lines().iter().any(|l| l.contains("500")), "{:?}", skills_log_lines());

    let limited = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(403).insert_header("x-ratelimit-remaining", "0"))
        .mount(&limited)
        .await;
    let err = list_available(&GithubFoundry::loopback(port_of(&limited))).await.unwrap_err();
    assert_eq!(err, RATE_LIMITED);

    let dead = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let err = list_available(&GithubFoundry::loopback(dead)).await.unwrap_err();
    assert_eq!(err, LIST_FAILED);
    assert!(skills_log_lines().iter().any(|l| l.contains("127.0.0.1")), "the raw reason belongs in the log");

    for msg in [LIST_FAILED, RATE_LIMITED] {
        assert!(!msg.contains("http") && !msg.contains("127.0.0.1"), "{msg}");
    }
}

#[tokio::test]
async fn a_truncated_tree_is_refused() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/repos/hsenidBiz/phr-foundry/commits/main"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "sha": SHA })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/repos/hsenidBiz/phr-foundry/git/trees/{SHA}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "truncated": true, "tree": [] })))
        .mount(&server)
        .await;
    let err = list_available(&GithubFoundry::loopback(port_of(&server))).await.unwrap_err();
    assert_eq!(err, LIST_FAILED);
}

#[test]
fn file_names_are_percent_encoded_per_segment() {
    let g = GithubFoundry::loopback(1);
    assert_eq!(
        g.file_url(SHA, "plugins/a b/c#d?e%f.md"),
        format!("http://127.0.0.1:1/raw/hsenidBiz/phr-foundry/{SHA}/plugins/a%20b/c%23d%3Fe%25f.md")
    );
}

#[tokio::test]
async fn a_head_commit_that_is_not_40_lowercase_hex_is_refused() {
    use v2_lib::skills::source::{FoundrySource, SourceError};
    for bad in ["abc", "0123456789ABCDEF0123456789abcdef01234567", "../../0123456789abcdef0123456789abcdef0123"] {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/repos/hsenidBiz/phr-foundry/commits/main"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "sha": bad })))
            .mount(&server)
            .await;
        let r = GithubFoundry::loopback(port_of(&server)).head().await;
        assert!(matches!(r, Err(SourceError::Failed(_))), "{bad}: {r:?}");
    }
}
