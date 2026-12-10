//! `skill_setup` taking the addresses people really have: the URL the browser shows, a path copied from a
//! wiki link or the search form, and a page the wiki gives no id.

use serde_json::{json, Value};
use v2_lib::ado::AdoClient;
use v2_lib::skills::workspace::setup::feature_number;
use v2_lib::skills::workspace::setup_read::skill_setup_in;
use v2_lib::skills::workspace::load;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const WIKI: &str = "/org/HRM/_apis/wiki/wikis/HRM.wiki/pages";

/// One page by path; `id` None answers like a page the wiki gives no id.
async fn page(s: &MockServer, p: &str, id: Option<i64>, content: Option<&str>) {
    let mut b = json!({ "path": p });
    if let Some(id) = id {
        b["id"] = json!(id);
    }
    if let Some(c) = content {
        b["content"] = json!(c);
    }
    Mock::given(method("GET"))
        .and(path(WIKI))
        .and(query_param("path", p))
        .and(query_param("includeContent", if content.is_some() { "true" } else { "false" }))
        .respond_with(ResponseTemplate::new(200).insert_header("ETag", "\"e1\"").set_body_json(b))
        .mount(s)
        .await;
}

/// A feature page at `feature` (with or without an id) that has a Requirement page and a Test Analysis page.
async fn wiki(s: &MockServer, feature: &str, id: Option<i64>, attachment: &str) {
    let req = format!("{feature}/Requirement");
    let ta = format!("{feature}/Test Analysis");
    let ta_page = format!("{ta}/Test analysis");
    Mock::given(method("GET"))
        .and(path(WIKI))
        .and(query_param("recursionLevel", "full"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "path": feature,
            "subPages": [
                {"path": req, "id": 2},
                {"path": ta, "id": 3, "subPages": [{"path": ta_page, "id": 4}]}
            ]
        })))
        .mount(s)
        .await;
    page(s, feature, id, None).await;
    page(s, &req, Some(2), Some("the requirement")).await;
    page(s, &ta_page, Some(4), Some(&format!("See ![j](/.attachments/{attachment})"))).await;
    Mock::given(method("GET"))
        .and(path("/org/HRM/_apis/wiki/wikis/HRM.wiki"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"repositoryId": "r-1"})))
        .mount(s)
        .await;
    Mock::given(method("GET"))
        .and(path("/org/HRM/_apis/git/repositories/r-1/items"))
        .and(query_param("path", format!("/.attachments/{attachment}")))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"<svg/>".to_vec()))
        .mount(s)
        .await;
}

async fn setup(s: &MockServer, root: &std::path::Path, body: Value) -> (u16, Value) {
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let (code, text) = skill_setup_in(&c, root, "org", "HRM", &body.to_string()).await;
    (code, serde_json::from_str(&text).unwrap_or_else(|_| panic!("not JSON: {text}")))
}

/// The one workspace folder under the work root.
fn only_workspace(root: &std::path::Path) -> std::path::PathBuf {
    let mut dirs: Vec<_> = std::fs::read_dir(root).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(dirs.len(), 1, "{dirs:?}");
    dirs.remove(0)
}

fn paths_asked(reqs: &[wiremock::Request]) -> Vec<String> {
    reqs.iter()
        .filter(|r| r.url.path() == WIKI)
        .filter_map(|r| r.url.query_pairs().find(|(k, _)| k == "path").map(|(_, v)| v.to_string()))
        .collect()
}

#[test]
fn feature_number_reads_the_last_segment_that_names_one() {
    assert_eq!(feature_number("/A/Feature 135592/Doc"), Some(135592));
    assert_eq!(feature_number("/A/Feature-135592-Name"), Some(135592));
    assert_eq!(feature_number("/Feature 1/Feature 2"), Some(2));
    assert_eq!(feature_number("/a/feature  77"), Some(77));
    assert_eq!(feature_number("/Features/Plain"), None);
    assert_eq!(feature_number("/Feature 12ab"), None);
}

#[tokio::test]
async fn test_setup_takes_the_url_the_browser_shows_for_a_page_with_a_dash() {
    let s = MockServer::start().await;
    wiki(&s, "/Feature 135592/Doc-Upload", Some(77), "x.svg").await;
    let root = tempfile::tempdir().unwrap();
    let url = "https://dev.azure.com/org/HRM/_wiki/wikis/HRM.wiki?pagePath=%2FFeature%20135592%2FDoc%252DUpload";
    let (code, out) = setup(&s, root.path(), json!({ "wiki_page": url })).await;
    assert_eq!(code, 200, "{out}");
    let reg = load(&only_workspace(root.path())).unwrap().unwrap();
    assert_eq!(reg.wiki.feature_path, "/Feature 135592/Doc-Upload");
    assert_eq!(reg.wiki.feature_id, 77);
}

#[tokio::test]
async fn test_setup_takes_a_path_copied_from_a_wiki_link() {
    let s = MockServer::start().await;
    wiki(&s, "/Feature 135592/Doc-Upload", Some(77), "x.svg").await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) =
        setup(&s, root.path(), json!({ "wiki_page": "/Feature-135592/Doc%2DUpload", "wiki": "HRM.wiki" })).await;
    assert_eq!(code, 200, "{out}");
    let asked = paths_asked(&s.received_requests().await.unwrap());
    assert_eq!(asked[0], "/Feature-135592/Doc%2DUpload", "the path as given goes first");
    assert_eq!(asked[1], "/Feature 135592/Doc-Upload", "then the path read as a link");
    let reg = load(&only_workspace(root.path())).unwrap().unwrap();
    assert_eq!(reg.wiki.feature_path, "/Feature 135592/Doc-Upload");
}

#[tokio::test]
async fn test_a_page_with_no_id_takes_the_feature_number_from_its_path() {
    let s = MockServer::start().await;
    // The wiki answers 200 with a path and no `id` at all.
    wiki(&s, "/Feature 135592", None, "F135592-journeys-v1.svg").await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&s, root.path(), json!({ "wiki_page": "/Feature 135592", "wiki": "HRM.wiki" })).await;
    assert_eq!(code, 200, "{out}");
    let ws = only_workspace(root.path());
    assert_eq!(std::fs::read_to_string(ws.join("test-analysis/journeys.svg")).unwrap(), "<svg/>");
    assert_eq!(load(&ws).unwrap().unwrap().wiki.feature_id, 135592);
}

#[tokio::test]
async fn test_a_missing_page_and_a_page_with_no_id_and_no_feature_number_say_so() {
    let s = MockServer::start().await;
    page(&s, "/", Some(1), None).await;
    wiki(&s, "/Plain", None, "x.svg").await;
    let root = tempfile::tempdir().unwrap();

    let (code, out) = setup(&s, root.path(), json!({ "wiki_page": "/Nope-Page/Here", "wiki": "HRM.wiki" })).await;
    assert_eq!(code, 404);
    assert_eq!(out["error"], "No wiki page at /Nope-Page/Here or at /Nope Page/Here");

    // Only one form to try: the existing sentence.
    let (code, out) = setup(&s, root.path(), json!({ "wiki_page": "/Nope Page", "wiki": "HRM.wiki" })).await;
    assert_eq!(code, 404);
    assert_eq!(out["error"], "There is no wiki page at that path.");

    let (code, out) = setup(&s, root.path(), json!({ "wiki_page": "/Plain", "wiki": "HRM.wiki" })).await;
    assert_eq!(code, 400);
    assert_eq!(
        out["error"],
        "The page /Plain has no ID in Azure DevOps and its path names no 'Feature <number>' page, so its attachments cannot be named. Give a page under a 'Feature <number>' page"
    );
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn test_the_feature_id_stays_when_the_wiki_gives_the_page_an_id_later() {
    let first = MockServer::start().await;
    wiki(&first, "/Feature 135592", None, "F135592-journeys-v1.svg").await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&first, root.path(), json!({ "wiki_page": "/Feature 135592", "wiki": "HRM.wiki" })).await;
    assert_eq!(code, 200, "{out}");
    let folder = out["feature"].as_str().unwrap().to_string();

    let later = MockServer::start().await;
    wiki(&later, "/Feature 135592", Some(777), "F135592-journeys-v1.svg").await;
    let (code, out) = setup(&later, root.path(), json!({ "feature": folder })).await;
    assert_eq!(code, 200, "{out}");
    let reg = load(&only_workspace(root.path())).unwrap().unwrap();
    assert_eq!(reg.wiki.feature_id, 135592);
}

#[tokio::test]
async fn a_page_with_no_id_in_a_deep_path_sets_up_and_reads_its_tree() {
    let s = MockServer::start().await;
    let feature = "/HRMWiki/PD AI Journey Pilot/PD Feature Documentation/Feature 169813 Employee Attributes";
    wiki(&s, feature, None, "F169813-journeys-v1.svg").await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&s, root.path(), json!({ "wiki_page": feature, "wiki": "HRM.wiki" })).await;
    assert_eq!(code, 200, "{out}");
    let ws = only_workspace(root.path());
    assert_eq!(load(&ws).unwrap().unwrap().wiki.feature_id, 169813);
    assert_eq!(std::fs::read_to_string(ws.join("requirement/Requirement.md")).unwrap(), "the requirement");
}

#[tokio::test]
async fn the_search_form_with_hyphens_and_md_finds_the_spaced_page() {
    let s = MockServer::start().await;
    let feature = "/HRMWiki/PD AI Journey Pilot/PD Feature Documentation/Feature 169813 Employee Attributes";
    wiki(&s, feature, None, "F169813-journeys-v1.svg").await;
    let root = tempfile::tempdir().unwrap();
    let given = "/HRMWiki/PD-AI-Journey-Pilot/PD-Feature-Documentation/Feature-169813-Employee-Attributes.md";
    let (code, out) = setup(&s, root.path(), json!({ "wiki_page": given, "wiki": "HRM.wiki" })).await;
    assert_eq!(code, 200, "{out}");
    let asked = paths_asked(&s.received_requests().await.unwrap());
    assert_eq!(asked[0], given.trim_end_matches(".md"), "the as-given path, without .md, goes first");
    assert_eq!(asked[1], feature);
    let reg = load(&only_workspace(root.path())).unwrap().unwrap();
    assert_eq!(reg.wiki.feature_path, feature);
    assert_eq!(reg.wiki.feature_id, 169813);
}

#[tokio::test]
async fn odd_percent_input_never_panics() {
    let s = MockServer::start().await;
    page(&s, "/", Some(1), None).await;
    let root = tempfile::tempdir().unwrap();
    for given in ["/Feature 1/a%€b", "/x%😀", "/y%", "/z%2"] {
        let (code, out) = setup(&s, root.path(), json!({ "wiki_page": given, "wiki": "HRM.wiki" })).await;
        assert_eq!(code, 404, "{given}: {out}");
        assert!(out["error"].as_str().unwrap().contains("wiki page"), "{given}: {out}");
    }
}

#[tokio::test]
async fn a_refresh_keeps_its_stored_path_and_never_rebinds_to_a_spaced_twin() {
    let first = MockServer::start().await;
    wiki(&first, "/Feature 1/Doc-Upload", Some(77), "x.svg").await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&first, root.path(), json!({ "wiki_page": "/Feature 1/Doc%2DUpload", "wiki": "HRM.wiki" })).await;
    assert_eq!(code, 200, "{out}");
    let folder = out["feature"].as_str().unwrap().to_string();

    // The stored page is gone; its spaced twin exists.
    let later = MockServer::start().await;
    page(&later, "/", Some(1), None).await;
    wiki(&later, "/Feature 1/Doc Upload", Some(78), "x.svg").await;
    let (code, out) = setup(&later, root.path(), json!({ "feature": folder })).await;
    assert_eq!(code, 404, "{out}");
    assert_eq!(out["error"], "There is no wiki page at that path.");
    let reg = load(&only_workspace(root.path())).unwrap().unwrap();
    assert_eq!(reg.wiki.feature_path, "/Feature 1/Doc-Upload");
    assert_eq!(reg.wiki.feature_id, 77);
}

#[tokio::test]
async fn a_refresh_uses_the_stored_id_when_the_wiki_gives_none() {
    let first = MockServer::start().await;
    wiki(&first, "/Plainly", Some(55), "x.svg").await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&first, root.path(), json!({ "wiki_page": "/Plainly", "wiki": "HRM.wiki" })).await;
    assert_eq!(code, 200, "{out}");
    let later = MockServer::start().await;
    wiki(&later, "/Plainly", None, "x.svg").await;
    let (code, out) = setup(&later, root.path(), json!({ "feature": out["feature"] })).await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(load(&only_workspace(root.path())).unwrap().unwrap().wiki.feature_id, 55);
}

#[tokio::test]
async fn a_percent_before_a_multibyte_character_in_a_url_query_never_panics() {
    let s = MockServer::start().await;
    page(&s, "/", Some(1), None).await;
    let root = tempfile::tempdir().unwrap();
    for query in ["%€", "%a€", "a%", "%€€", "%+f"] {
        let given = format!("https://dev.azure.com/o/p/_wiki/wikis/HRM.wiki?pagePath={query}");
        let (code, out) = setup(&s, root.path(), json!({ "wiki_page": given, "wiki": "HRM.wiki" })).await;
        assert!((400..500).contains(&code), "{query}: {code} {out}");
    }
}
