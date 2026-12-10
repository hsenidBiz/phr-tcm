use crate::serial;
use v2_lib::cache::{self, keys};
use v2_lib::skill_finder::describe::{
    describe, first_sentence, foundry_text, kit_descriptions, SKILL_MD_CAP,
};
use v2_lib::skills::source::{list_available, GithubFoundry, LIST_FAILED};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
const RAW: &str = "/raw/hsenidBiz/phr-foundry";

fn port_of(server: &MockServer) -> u16 {
    server.address().port()
}

const MARKETPLACE: &str = r#"{"plugins":[
    {"name":"dev-kit","source":"./plugins/dev-kit","description":"Developer skills."},
    {"name":"ba-kit","source":"./plugins/ba-kit"},
    {"name":"stranger-kit","source":"./plugins/stranger-kit","description":"Not ours."}]}"#;

async fn mount_head(server: &MockServer, status: u16, expect: Option<u64>) {
    let mut m = Mock::given(method("GET"))
        .and(path("/repos/hsenidBiz/phr-foundry/commits/main"))
        .respond_with(if status == 200 {
            ResponseTemplate::new(200).set_body_json(serde_json::json!({ "sha": SHA }))
        } else {
            ResponseTemplate::new(status)
        });
    if let Some(n) = expect {
        m = m.expect(n);
    }
    m.mount(server).await;
}

async fn mount_tree(server: &MockServer) {
    let mut tree = Vec::new();
    for (kit, skill) in [("dev-kit", "phx-debugger"), ("dev-kit", "hrm-notification"), ("ba-kit", "phx-write-frd")] {
        let dir = format!("plugins/{kit}/skills/{skill}");
        tree.push(serde_json::json!({"path": dir, "type": "tree", "sha": format!("sha-{skill}")}));
        tree.push(serde_json::json!({"path": format!("{dir}/SKILL.md"), "type": "blob", "sha": "b", "size": 10}));
    }
    Mock::given(method("GET"))
        .and(path(format!("/repos/hsenidBiz/phr-foundry/git/trees/{SHA}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "sha": SHA, "truncated": false, "tree": tree
        })))
        .mount(server)
        .await;
}

async fn mount_file(server: &MockServer, file: &str, body: Vec<u8>) {
    Mock::given(method("GET"))
        .and(path(format!("{RAW}/{SHA}/{file}")))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(body))
        .mount(server)
        .await;
}

/// A valid SKILL.md (front matter with a description) padded with body text to `total` bytes.
fn padded_skill_md(description: &str, total: usize) -> Vec<u8> {
    let mut out = format!("---
name: x
description: {description}
---
").into_bytes();
    out.resize(total, b'a');
    out
}

fn skill_md(description: &str) -> Vec<u8> {
    format!("---\nname: x\ndescription: {description}\n---\nBody\n").into_bytes()
}

async fn mount_foundry(server: &MockServer, head_expect: Option<u64>) {
    mount_head(server, 200, head_expect).await;
    mount_tree(server).await;
    mount_file(server, ".claude-plugin/marketplace.json", MARKETPLACE.as_bytes().to_vec()).await;
    mount_file(
        server,
        "plugins/dev-kit/skills/phx-debugger/SKILL.md",
        skill_md("Fixes a bug end to end. Then writes the RCA."),
    )
    .await;
    mount_file(server, "plugins/dev-kit/skills/hrm-notification/SKILL.md", skill_md("Sends notices.")).await;
    mount_file(server, "plugins/ba-kit/skills/phx-write-frd/SKILL.md", skill_md("Writes an FRD.")).await;
}

#[tokio::test]
async fn describes_catalogue_kits_with_their_skills() {
    let server = MockServer::start().await;
    mount_foundry(&server, None).await;
    let src = GithubFoundry::loopback(port_of(&server));
    let listing = list_available(&src).await.unwrap();
    let kits = describe(&src, &listing).await.unwrap();
    let names: Vec<&str> = kits.iter().map(|k| k.kit.as_str()).collect();
    assert_eq!(names, ["dev-kit", "ba-kit"]);
    assert_eq!(kits[0].description.as_deref(), Some("Developer skills."));
    assert_eq!(kits[1].description, None);
    let dev: Vec<&str> = kits[0].skills.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(dev, ["hrm-notification", "phx-debugger"]);
    let dbg = &kits[0].skills[1];
    assert_eq!(dbg.summary.as_deref(), Some("Fixes a bug end to end."));
    assert_eq!(dbg.description.as_deref(), Some("Fixes a bug end to end. Then writes the RCA."));
}

#[tokio::test]
async fn an_oversized_skill_md_blanks_only_that_skill() {
    let server = MockServer::start().await;
    mount_head(&server, 200, None).await;
    mount_tree(&server).await;
    mount_file(&server, ".claude-plugin/marketplace.json", MARKETPLACE.as_bytes().to_vec()).await;
    mount_file(&server, "plugins/dev-kit/skills/phx-debugger/SKILL.md", padded_skill_md("Fixes a bug.", SKILL_MD_CAP as usize + 1)).await;
    mount_file(&server, "plugins/dev-kit/skills/hrm-notification/SKILL.md", skill_md("Sends notices.")).await;
    mount_file(&server, "plugins/ba-kit/skills/phx-write-frd/SKILL.md", skill_md("Writes an FRD.")).await;
    let src = GithubFoundry::loopback(port_of(&server));
    let listing = list_available(&src).await.unwrap();
    let kits = describe(&src, &listing).await.unwrap();
    let big = &kits[0].skills[1];
    assert_eq!(big.name, "phx-debugger");
    assert_eq!((big.summary.as_deref(), big.description.as_deref()), (None, None));
    assert_eq!(kits[0].skills[0].summary.as_deref(), Some("Sends notices."));
    assert_eq!(kits[1].skills[0].summary.as_deref(), Some("Writes an FRD."));
}

#[tokio::test]
async fn a_valid_skill_md_at_the_cap_still_has_its_description() {
    let server = MockServer::start().await;
    mount_head(&server, 200, None).await;
    mount_tree(&server).await;
    mount_file(&server, ".claude-plugin/marketplace.json", MARKETPLACE.as_bytes().to_vec()).await;
    mount_file(&server, "plugins/dev-kit/skills/phx-debugger/SKILL.md", padded_skill_md("Fixes a bug.", SKILL_MD_CAP as usize)).await;
    mount_file(&server, "plugins/dev-kit/skills/hrm-notification/SKILL.md", skill_md("Sends notices.")).await;
    mount_file(&server, "plugins/ba-kit/skills/phx-write-frd/SKILL.md", skill_md("Writes an FRD.")).await;
    let src = GithubFoundry::loopback(port_of(&server));
    let listing = list_available(&src).await.unwrap();
    let kits = describe(&src, &listing).await.unwrap();
    assert_eq!(kits[0].skills[1].summary.as_deref(), Some("Fixes a bug."));
}

#[tokio::test]
async fn missing_or_block_front_matter_gives_no_text() {
    let server = MockServer::start().await;
    mount_head(&server, 200, None).await;
    mount_tree(&server).await;
    mount_file(&server, ".claude-plugin/marketplace.json", MARKETPLACE.as_bytes().to_vec()).await;
    mount_file(&server, "plugins/dev-kit/skills/phx-debugger/SKILL.md", b"No front matter here.\n".to_vec()).await;
    mount_file(
        &server,
        "plugins/dev-kit/skills/hrm-notification/SKILL.md",
        b"---\nname: x\ndescription: >\n  folded text\n---\n".to_vec(),
    )
    .await;
    mount_file(&server, "plugins/ba-kit/skills/phx-write-frd/SKILL.md", skill_md("Writes an FRD.")).await;
    let src = GithubFoundry::loopback(port_of(&server));
    let listing = list_available(&src).await.unwrap();
    let kits = describe(&src, &listing).await.unwrap();
    for s in &kits[0].skills {
        assert_eq!((s.summary.as_deref(), s.description.as_deref()), (None, None), "{}", s.name);
    }
    assert!(kits[1].skills[0].summary.is_some());
}

#[test]
fn first_sentence_cases() {
    assert_eq!(first_sentence("Use when X. Then Y."), "Use when X.");
    assert_eq!(first_sentence("No stop here"), "No stop here");
    assert_eq!(first_sentence("v1.2 works. Next"), "v1.2 works.");
}

#[test]
fn kit_descriptions_keep_plugin_folders_only() {
    let text = r#"{"plugins":[
        {"name":"a","source":"./plugins/x","description":"  Hello  "},
        {"name":"b","source":"./plugins/z"},
        {"name":"c","source":"https://example.com/x","description":"no"},
        {"name":"d","source":"./plugins/../y","description":"no"}]}"#;
    let map = kit_descriptions(text).unwrap();
    assert_eq!(map.len(), 2, "{map:?}");
    assert_eq!(map["x"].as_deref(), Some("Hello"));
    assert_eq!(map["z"], None);
    assert!(kit_descriptions("not json").is_err());
}

#[tokio::test]
async fn the_session_copy_is_served_until_refresh() {
    let _g = serial::skill_finder();
    cache::forget(&keys::skill_finder_listing());
    let server = MockServer::start().await;
    mount_foundry(&server, Some(2)).await;
    let src = GithubFoundry::loopback(port_of(&server));
    let a = foundry_text(&src, false).await.unwrap();
    let b = foundry_text(&src, false).await.unwrap();
    assert_eq!(a, b);
    foundry_text(&src, true).await.unwrap();
    // wiremock verifies the two head requests when `server` drops.
    drop(server);
    cache::forget(&keys::skill_finder_listing());
}

#[tokio::test]
async fn offline_is_a_sentence() {
    let _g = serial::skill_finder();
    cache::forget(&keys::skill_finder_listing());
    let server = MockServer::start().await;
    mount_head(&server, 500, Some(2)).await;
    let src = GithubFoundry::loopback(port_of(&server));
    assert_eq!(foundry_text(&src, true).await, Err(LIST_FAILED.to_string()));
    assert_eq!(foundry_text(&src, false).await, Err(LIST_FAILED.to_string()));
    drop(server);
    cache::forget(&keys::skill_finder_listing());
}
