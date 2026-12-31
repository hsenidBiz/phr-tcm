//! Anthropic's plugin list: everything in it is untrusted text. Reads go to a
//! local server; the real list and the real `claude` are never touched.

use v2_lib::cache::{self, keys};
use v2_lib::skill_finder::official::{
    official_list, parse, valid_plugin_name, OfficialPlugin, MAX_ENTRIES, OFFICIAL_CAP,
    OFFICIAL_NOTE,
};
use v2_lib::skills::source::GithubFoundry;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::serial;

const LIST: &str = "/raw/anthropics/claude-plugins-official/main/.claude-plugin/marketplace.json";

fn list_of(plugins: serde_json::Value) -> Vec<OfficialPlugin> {
    parse(&serde_json::json!({ "plugins": plugins }).to_string()).unwrap()
}

fn names(list: &[OfficialPlugin]) -> Vec<&str> {
    list.iter().map(|p| p.name.as_str()).collect()
}

#[test]
fn the_fields_are_kept() {
    let got = list_of(serde_json::json!([{
        "name": "acme-docs", "displayName": "Acme Docs", "description": "Writes docs.",
        "author": { "name": "Acme" }, "category": "productivity",
        "homepage": "https://example.com/acme", "source": "./plugins/acme-docs"
    }, { "name": "bare" }]));
    assert_eq!(
        got[0],
        OfficialPlugin {
            name: "acme-docs".into(),
            title: "Acme Docs".into(),
            description: "Writes docs.".into(),
            author: Some("Acme".into()),
            category: Some("productivity".into()),
            homepage: Some("https://example.com/acme".into()),
        }
    );
    assert_eq!(
        got[1],
        OfficialPlugin {
            name: "bare".into(),
            title: "bare".into(),
            description: String::new(),
            author: None,
            category: None,
            homepage: None,
        }
    );
}

#[test]
fn a_name_that_could_be_anything_else_is_dropped() {
    let long = "a".repeat(65);
    let bad = [
        "-y", "--accept-command", "-x", ".hidden", "_x", "Upper", "a b", "a;b", "a/b", "a@b",
        "a\nb", "caf\u{e9}", "", long.as_str(),
    ];
    for name in bad {
        assert!(!valid_plugin_name(name), "{name:?}");
    }
    let entries: Vec<_> = bad.iter().map(|n| serde_json::json!({ "name": n })).collect();
    assert!(list_of(serde_json::Value::Array(entries)).is_empty());
    for name in ["a", "0x", "a.b_c-d", "a".repeat(64).as_str()] {
        assert!(valid_plugin_name(name), "{name}");
    }
    let odd = list_of(serde_json::json!([{ "name": 3 }, "text", null, {}, { "name": "ok" }]));
    assert_eq!(names(&odd), ["ok"]);
}

#[test]
fn text_loses_control_and_direction_characters_and_is_cut() {
    let hostile = "  \u{202e}Good\u{0}\u{7} <img src=x>\u{2066}\u{200f}\nline\ttwo\u{9b}  ";
    let got = list_of(serde_json::json!([
        { "name": "h", "displayName": hostile, "description": hostile,
          "author": { "name": hostile }, "category": "\u{202d}" },
        { "name": "l", "displayName": "d".repeat(200), "description": "\u{e9}".repeat(5000),
          "author": { "name": "a".repeat(200) }, "category": "c".repeat(200) },
    ]));
    let clean = "Good <img src=x> line two";
    assert_eq!(got[0].title, clean);
    assert_eq!(got[0].description, clean);
    assert_eq!(got[0].author.as_deref(), Some(clean));
    assert_eq!(got[0].category, None, "nothing left of it");
    assert_eq!(got[1].title.chars().count(), 80);
    assert_eq!(got[1].description.chars().count(), 2000);
    assert_eq!(got[1].author.as_deref().unwrap().chars().count(), 80);
    assert_eq!(got[1].category.as_deref().unwrap().chars().count(), 80);
}

#[test]
fn only_a_valid_https_homepage_is_kept() {
    let pages = [
        "http://example.com", "javascript:alert(1)", "file:///c:/x", "https://", "not a url",
        "//example.com", "https://exa mple.com", "https://example.com/\u{202e}x",
    ];
    for page in pages {
        let got = list_of(serde_json::json!([{ "name": "p", "homepage": page }]));
        assert_eq!(got[0].homepage, None, "{page:?}");
    }
    let got = list_of(serde_json::json!([{ "name": "p", "homepage": "https://example.com/a?b=1" }]));
    assert_eq!(got[0].homepage.as_deref(), Some("https://example.com/a?b=1"));
}

#[test]
fn the_first_of_a_name_wins_and_the_pick_is_left_out() {
    let got = list_of(serde_json::json!([
        { "name": "superpowers", "description": "the pick already shows it" },
        { "name": "twice", "description": "first" },
        { "name": "twice", "description": "second" },
        { "name": "unslop" },
    ]));
    assert_eq!(names(&got), ["twice", "unslop"], "unslop in this marketplace is not the pick");
    assert_eq!(got[0].description, "first");
}

#[test]
fn at_most_two_thousand_entries() {
    let many: Vec<_> = (0..MAX_ENTRIES + 5).map(|i| serde_json::json!({ "name": format!("p{i}") })).collect();
    assert_eq!(list_of(serde_json::Value::Array(many)).len(), MAX_ENTRIES);
}

#[test]
fn what_is_not_the_list_is_an_error() {
    for text in ["not json", "[]", "{}", r#"{"plugins":{}}"#] {
        assert!(parse(text).is_err(), "{text}");
    }
}

async fn serve(server: &MockServer, status: u16, body: Vec<u8>, expect: u64) {
    Mock::given(method("GET"))
        .and(path(LIST))
        .respond_with(ResponseTemplate::new(status).set_body_bytes(body))
        .expect(expect)
        .mount(server)
        .await;
}

#[tokio::test]
async fn the_session_copy_is_served_until_refresh() {
    let _g = serial::skill_finder();
    cache::forget(&keys::skill_finder_official());
    let server = MockServer::start().await;
    serve(&server, 200, br#"{"plugins":[{"name":"one"}]}"#.to_vec(), 2).await;
    let src = GithubFoundry::loopback(server.address().port());
    let a = official_list(&src, false).await.unwrap();
    assert_eq!(names(&a), ["one"]);
    assert_eq!(official_list(&src, false).await.unwrap(), a);
    official_list(&src, true).await.unwrap();
    let request = &server.received_requests().await.unwrap()[0];
    assert_eq!(request.url.query(), None);
    assert!(request.body.is_empty() && !request.headers.contains_key("authorization"));
    drop(server);
    cache::forget(&keys::skill_finder_official());
}

#[tokio::test]
async fn a_failed_read_is_the_note_and_caches_nothing() {
    let _g = serial::skill_finder();
    cache::forget(&keys::skill_finder_official());
    let over = {
        let mut body = br#"{"plugins":[],"pad":""#.to_vec();
        body.resize(OFFICIAL_CAP as usize, b'a');
        body.extend_from_slice(br#""}"#);
        body
    };
    for (status, body) in [(500, vec![]), (200, b"<html>".to_vec()), (200, over)] {
        let server = MockServer::start().await;
        serve(&server, status, body, 2).await;
        let src = GithubFoundry::loopback(server.address().port());
        assert_eq!(official_list(&src, false).await, Err(OFFICIAL_NOTE.to_string()));
        assert_eq!(official_list(&src, false).await, Err(OFFICIAL_NOTE.to_string()));
    }
    assert_eq!(
        OFFICIAL_NOTE,
        "Anthropic's list couldn't be read just now. Choose Refresh to try again."
    );
    assert_eq!(OFFICIAL_CAP, 2 * 1024 * 1024);
}
