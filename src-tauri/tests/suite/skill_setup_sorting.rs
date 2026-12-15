//! `skill_setup` sorting the pages under a feature page: which page is a requirement or a solution,
//! the places a person gives, nested pages in one folder, and the pages that wait to be sorted.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{json, Value};
use v2_lib::ado::wiki_read::TreeNode;
use v2_lib::ado::AdoClient;
use v2_lib::skills::workspace::setup_read::skill_setup_in;
use v2_lib::skills::workspace::sorting::{opening, own_page, rel_path, OPENING};
use v2_lib::skills::workspace::{load, FeatureKey};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const WIKI: &str = "/org/HRM/_apis/wiki/wikis/HRM.wiki/pages";
pub(crate) const FEATURE: &str = "/Feature 9 Upload";

/// The nodes of `pages` (path, text) whose parent is `parent`, in the order given.
fn nodes(parent: &str, pages: &[(String, String)]) -> Vec<Value> {
    pages
        .iter()
        .enumerate()
        .filter(|(_, (p, _))| p.rsplit_once('/').map(|(up, _)| up) == Some(parent))
        .map(|(i, (p, _))| {
            let mut n = json!({ "path": p, "id": 100 + i });
            let under = nodes(p, pages);
            if !under.is_empty() {
                n["subPages"] = json!(under);
            }
            n
        })
        .collect()
}

/// A wiki with the feature page `feature` (text `feature_text`, an id or none) and `pages` (path, text)
/// under it, parents before their kids. Every page answers with and without its text.
pub(crate) async fn mount(s: &MockServer, feature: &str, id: Option<i64>, feature_text: &str, pages: &[(&str, &str)]) {
    let pages: Vec<(String, String)> = pages.iter().map(|(p, t)| (format!("{feature}/{p}"), t.to_string())).collect();
    let mut tree = json!({ "path": feature });
    if let Some(id) = id {
        tree["id"] = json!(id);
    }
    let under = nodes(feature, &pages);
    if !under.is_empty() {
        tree["subPages"] = json!(under);
    }
    Mock::given(method("GET"))
        .and(path(WIKI))
        .and(query_param("recursionLevel", "full"))
        .respond_with(ResponseTemplate::new(200).set_body_json(tree))
        .mount(s)
        .await;
    let all = std::iter::once((feature.to_string(), feature_text.to_string(), id)).chain(pages.iter().enumerate().map(|(i, (p, t))| (p.clone(), t.clone(), Some(100 + i as i64))));
    for (p, text, id) in all {
        for with_text in [false, true] {
            let mut body = json!({ "path": p });
            if let Some(id) = id {
                body["id"] = json!(id);
            }
            if with_text {
                body["content"] = json!(text);
            }
            Mock::given(method("GET"))
                .and(path(WIKI))
                .and(query_param("path", p.as_str()))
                .and(query_param("includeContent", if with_text { "true" } else { "false" }))
                .respond_with(ResponseTemplate::new(200).insert_header("ETag", format!("\"{}\"", text.len())).set_body_json(body))
                .mount(s)
                .await;
        }
    }
}

/// The usual feature: a Requirement and a Solution with one page each, and a Test Analysis already on the wiki.
pub(crate) const USUAL: [(&str, &str); 6] = [
    ("Requirement", ""),
    ("Requirement/Limits", "# Limits\n"),
    ("Requirement/Upload requirement", "# Upload\n"),
    ("Solution", ""),
    ("Solution/Upload design", "# Design\n"),
    ("Test Analysis", ""),
];

pub(crate) async fn setup(s: &MockServer, root: &std::path::Path, body: Value) -> (u16, Value) {
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let (code, text) = skill_setup_in(&c, root, "org", "HRM", &body.to_string()).await;
    (code, serde_json::from_str(&text).unwrap_or_else(|_| panic!("not JSON: {text}")))
}

pub(crate) fn first_setup(feature: &str) -> Value {
    json!({ "wiki_page": feature, "wiki": "HRM.wiki" })
}

pub(crate) fn only_workspace(root: &std::path::Path) -> PathBuf {
    let mut dirs: Vec<_> = std::fs::read_dir(root).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(dirs.len(), 1, "{dirs:?}");
    dirs.remove(0)
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()
}

fn sorted_strings(v: &Value) -> Vec<String> {
    let mut out = strings(v);
    out.sort();
    out
}

#[tokio::test]
async fn test_no_requirement_page_stops_and_no_solution_page_is_requirement_only() {
    let s = MockServer::start().await;
    mount(&s, FEATURE, Some(9), "The feature page", &[("Requirement", ""), ("Requirement/Limits", "# Limits\n")]).await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&s, root.path(), first_setup(FEATURE)).await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(out["requirement_only"], true);
    assert!(!only_workspace(root.path()).join("solution").exists());

    // Nothing is under the feature page now, so the page itself waits to be sorted.
    s.reset().await;
    mount(&s, FEATURE, Some(9), "The feature page", &[]).await;
    let (code, out) = setup(&s, root.path(), json!({ "feature": "feature-9-upload" })).await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(out["unsorted"], json!([{ "page": ".", "pages": [], "read_from": ".", "starts_with": "The feature page" }]));
    assert_eq!(out["next"], "setup");
    assert_eq!(out["blocked"]["analysis"], "no requirement document yet: run setup");
    assert_eq!(out["documents"], json!([]));

    let (code, out) = setup(&s, root.path(), json!({ "feature": "feature-9-upload", "leave_out": ["."] })).await;
    assert_eq!(code, 400, "{out}");
    assert!(out["error"].as_str().unwrap().contains("No page under the feature page was taken as a requirement"), "{out}");

    let (code, out) = setup(&s, root.path(), json!({ "feature": "feature-9-upload", "requirement": ["."] })).await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(out["documents"], json!(["requirement/Feature 9 Upload.md"]));
    assert_eq!(out["unsorted"], json!([]));
    assert_eq!(out["next"], "analysis");
}

#[tokio::test]
async fn test_setup_downloads_nested_pages_into_the_one_folder() {
    let s = MockServer::start().await;
    let mut pages = USUAL.to_vec();
    pages.splice(
        3..3,
        [
            ("Requirement/User Story 3", ""),
            ("Requirement/User Story 3/UACs", "# UACs of 3\n"),
            ("Requirement/User Story 3/UACs/Notes", "# Notes\n"),
            ("Requirement/User Story 4", "# Story 4\n"),
            ("Requirement/User Story 4/UACs", "# UACs of 4\n"),
            ("Requirement/User Story 4 - UACs", "# A page with the name a nested page gets\n"),
        ],
    );
    mount(&s, FEATURE, Some(9), "The feature", &pages).await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&s, root.path(), first_setup(FEATURE)).await;
    assert_eq!(code, 200, "{out}");
    // A page keeps its own name. A page nested deeper has the names above it in front.
    assert_eq!(
        sorted_strings(&out["documents"]),
        [
            "requirement/Limits.md",
            "requirement/Requirement - User Story 4 - UACs.md",
            "requirement/Upload requirement.md",
            "requirement/User Story 3 - UACs - Notes.md",
            "requirement/User Story 3 - UACs.md",
            "requirement/User Story 4 - UACs.md",
            "requirement/User Story 4.md",
            "solution/Upload design.md"
        ]
    );
    let ws = only_workspace(root.path());
    assert_eq!(std::fs::read_to_string(ws.join("requirement/User Story 4 - UACs.md")).unwrap(), "# UACs of 4\n");
    assert_eq!(out["unsorted"], json!([]));
    let notes = strings(&out["notes"]);
    assert!(!notes.iter().any(|n| n.contains("no text") || n.contains("not downloaded")), "{notes:?}");
    assert_eq!(
        out["sorted"],
        json!([
            { "page": "Requirement", "folder": "requirement", "by": "name" },
            { "page": "Solution", "folder": "solution", "by": "name" }
        ])
    );
}

#[tokio::test]
async fn two_nested_pages_with_one_flat_name_get_the_top_prefix_then_a_counter() {
    let s = MockServer::start().await;
    mount(
        &s,
        FEATURE,
        Some(9),
        "The feature",
        &[
            ("Requirement", ""),
            ("Requirement/User Story 4", ""),
            ("Requirement/User Story 4/UACs", "nested"),
            ("Requirement/User Story 4 - UACs", "flat inside"),
            ("Requirement - User Story 4 - UACs", "top level"),
        ],
    )
    .await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&s, root.path(), first_setup(FEATURE)).await;
    assert_eq!(code, 200, "{out}");
    let docs = strings(&out["documents"]);
    assert_eq!(docs.len(), 3, "{docs:?}");
    let distinct: std::collections::BTreeSet<_> = docs.iter().map(|d| d.to_lowercase()).collect();
    assert_eq!(distinct.len(), 3, "three files that differ in more than case: {docs:?}");
    let ws = only_workspace(root.path());
    let text = |f: &str| std::fs::read_to_string(ws.join(f)).unwrap();
    assert_eq!(text("requirement/User Story 4 - UACs.md"), "nested");
    assert_eq!(text("requirement/Requirement - User Story 4 - UACs.md"), "flat inside");
    assert_eq!(text("requirement/Requirement - User Story 4 - UACs (2).md"), "top level");
    // A later setup lands on the same names.
    let (code, again) = setup(&s, root.path(), json!({ "feature": "feature-9-upload" })).await;
    assert_eq!(code, 200, "{again}");
    assert_eq!(again["documents"], out["documents"]);
}

#[tokio::test]
async fn test_a_page_no_name_sorts_waits_and_its_place_is_kept() {
    let s = MockServer::start().await;
    let mut pages = USUAL.to_vec();
    pages.extend([
        ("Docs", ""),
        ("Docs/Rules", "# Business rules\n"),
        ("Docs/Screens", "# Screen design\n"),
        ("FRD", ""),
        ("FRD/Stories", "# User stories\n"),
        // A test design page of an earlier feature, nested in the documents: never taken as one.
        ("FRD/Test Design", ""),
        ("FRD/Test Design/Test cases", "# Old test cases\n"),
        ("Meeting notes", "# Notes of 3 May\n"),
    ]);
    mount(&s, FEATURE, Some(9), "The feature", &pages).await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&s, root.path(), first_setup(FEATURE)).await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(
        out["unsorted"],
        json!([
            { "page": "Docs", "pages": ["Docs/Rules", "Docs/Screens"], "read_from": "Docs/Rules", "starts_with": "# Business rules" },
            { "page": "FRD", "pages": ["FRD/Stories"], "read_from": "FRD/Stories", "starts_with": "# User stories" },
            { "page": "Meeting notes", "pages": [], "read_from": "Meeting notes", "starts_with": "# Notes of 3 May" }
        ])
    );
    assert_eq!(out["documents"].as_array().unwrap().len(), 3);
    assert!(strings(&out["notes"]).contains(&"3 page(s) under the feature page are not sorted yet".to_string()));

    let ws = only_workspace(root.path());
    let folder = ws.file_name().unwrap().to_str().unwrap().to_string();
    let (code, err) = setup(&s, root.path(), json!({ "feature": folder, "solution": ["Nope"] })).await;
    assert_eq!(code, 400);
    assert!(err["error"].as_str().unwrap().contains("No page Nope under the feature page"), "{err}");
    let (code, err) = setup(&s, root.path(), json!({ "feature": folder, "solution": ["FRD"], "leave_out": ["frd"] })).await;
    assert_eq!(code, 400);
    assert!(err["error"].as_str().unwrap().contains("given two places"), "{err}");
    assert!(load(&ws).unwrap().unwrap().sorting.is_empty(), "a refused setup saves no place");

    // A place covers the page and the pages under it. A place for a deeper page wins.
    let body = json!({
        "feature": folder,
        "requirement": ["frd", "Docs/Rules"],
        "leave_out": ["Meeting notes", "Docs"],
        "solution": [format!("{FEATURE}/Docs/Screens")],
    });
    let (code, out) = setup(&s, root.path(), body).await;
    assert_eq!(code, 200, "{out}");
    let documents = [
        "requirement/Limits.md",
        "requirement/Rules.md",
        "requirement/Stories.md",
        "requirement/Upload requirement.md",
        "solution/Screens.md",
        "solution/Upload design.md",
    ];
    assert_eq!(sorted_strings(&out["documents"]), documents);
    assert_eq!(out["unsorted"], json!([]));
    assert!(out["sorted"].as_array().unwrap().contains(&json!({ "page": "Docs", "folder": "left out", "by": "choice" })));
    let reg = load(&ws).unwrap().unwrap();
    let want: BTreeMap<String, String> = [
        ("FRD", "requirement"),
        ("Meeting notes", "none"),
        ("Docs", "none"),
        ("Docs/Screens", "solution"),
        ("Docs/Rules", "requirement"),
    ]
    .into_iter()
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .collect();
    assert_eq!(reg.sorting, want);
    assert_eq!(reg.ledger.iter().filter(|l| l.contains("setup: sorted")).count(), 5);

    // A later setup sorts the same way, and only a new page waits.
    s.reset().await;
    pages.push(("Release plan", "# Plan\n"));
    mount(&s, FEATURE, Some(9), "The feature", &pages).await;
    let (code, out) = setup(&s, root.path(), json!({ "feature": folder })).await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(sorted_strings(&out["documents"]), documents);
    assert_eq!(out["unsorted"].as_array().unwrap().iter().map(|u| u["page"].clone()).collect::<Vec<_>>(), vec![json!("Release plan")]);
    for r in s.received_requests().await.unwrap() {
        assert_eq!(r.method.to_string(), "GET", "setup reads only");
    }
}

#[tokio::test]
async fn test_moving_a_page_to_the_other_folder_marks_what_is_written_as_stale() {
    let s = MockServer::start().await;
    let mut pages = vec![("Requirement", ""), ("Requirement/Limits", "# Limits\n"), ("Screens", "# Screen design\n")];
    pages.extend([("Test Analysis", ""), ("Test Analysis/Test analysis", "the analysis")]);
    mount(&s, FEATURE, Some(9), "The feature", &pages).await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&s, root.path(), json!({ "wiki_page": FEATURE, "wiki": "HRM.wiki", "requirement": ["Screens"] })).await;
    assert_eq!(code, 200, "{out}");
    let ws = only_workspace(root.path());
    assert!(ws.join("requirement/Screens.md").is_file());
    assert_eq!(out["stages"]["analysis"]["state"], "published");

    let (code, out) = setup(&s, root.path(), json!({ "feature": "feature-9-upload", "solution": ["Screens"] })).await;
    assert_eq!(code, 200, "{out}");
    assert!(!ws.join("requirement/Screens.md").exists());
    assert!(ws.join("solution/Screens.md").is_file());
    assert!(strings(&out["notes"]).contains(&"requirement/Screens.md is no longer needed and was removed".to_string()), "{out}");
    assert_eq!(out["stages"]["analysis"]["state"], "stale");
    // The pages the command wrote are never taken as documents to sort.
    assert_eq!(out["unsorted"], json!([]));
}

#[tokio::test]
async fn a_sort_choice_for_an_unknown_page_lists_the_sub_pages() {
    let s = MockServer::start().await;
    mount(&s, FEATURE, Some(9), "The feature", &USUAL).await;
    let root = tempfile::tempdir().unwrap();
    let (code, err) = setup(&s, root.path(), json!({ "wiki_page": FEATURE, "wiki": "HRM.wiki", "solution": ["Nope"] })).await;
    assert_eq!(code, 400);
    assert_eq!(
        err["error"],
        "No page Nope under the feature page to sort. Its sub-pages are: Requirement, Solution"
    );
    // A page of the command's own cannot be sorted either, and the refused setup made nothing.
    let (code, err) = setup(&s, root.path(), json!({ "wiki_page": FEATURE, "wiki": "HRM.wiki", "requirement": ["Test Analysis"] })).await;
    assert_eq!(code, 400);
    assert!(err["error"].as_str().unwrap().starts_with("No page Test Analysis under the feature page to sort"), "{err}");
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn a_page_given_two_places_is_refused() {
    let s = MockServer::start().await;
    mount(&s, FEATURE, Some(9), "The feature", &[("Requirement", "x"), ("Screens", "y")]).await;
    let root = tempfile::tempdir().unwrap();
    let body = json!({ "wiki_page": FEATURE, "wiki": "HRM.wiki", "solution": ["Screens"], "leave_out": [format!("{FEATURE}/screens")] });
    let (code, err) = setup(&s, root.path(), body).await;
    assert_eq!(code, 400);
    assert_eq!(err["error"], "The page Screens was given two places: give it one");
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn the_opening_counts_characters_not_bytes() {
    let page: String = "සිංහල😀".repeat(117);
    assert!(page.chars().count() > 700 && page.len() > 1400);
    let s = MockServer::start().await;
    mount(&s, FEATURE, Some(9), "The feature", &[("Requirement", "x"), ("Glossary", &page)]).await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&s, root.path(), first_setup(FEATURE)).await;
    assert_eq!(code, 200, "{out}");
    let shown = out["unsorted"][0]["starts_with"].as_str().unwrap();
    assert_eq!(shown.chars().count(), OPENING);
    assert_eq!(shown, page.chars().take(OPENING).collect::<String>());
}

#[test]
fn the_pure_helpers_name_pages_under_the_feature_page() {
    assert_eq!(rel_path("/F", "/F"), ".");
    assert_eq!(rel_path("/F", "/F/A/B"), "A/B");
    assert!(own_page("/F/test analysis"));
    assert!(own_page("/F/FRD/Test Design"));
    assert!(!own_page("/F/Test Designs"));

    let leaf = |p: &str| TreeNode { path: p.into(), id: None, sub_pages: vec![], git_item_path: None };
    let (a, b) = (leaf("/F/A"), leaf("/F/B"));
    let texts: BTreeMap<String, String> = [("/F/A".to_string(), "  \n".to_string()), ("/F/B".to_string(), "  hello\n".to_string())].into();
    let found = opening("/F", &[&a, &b], &texts);
    assert_eq!((found.read_from.as_deref(), found.starts_with.as_str()), (Some("B"), "hello"));
    let none = opening("/F", &[&a], &texts);
    assert_eq!((none.read_from, none.starts_with.as_str()), (None, ""));
    // Only the first four pages are looked at.
    let rest: Vec<TreeNode> = (0..4).map(|i| leaf(&format!("/F/E{i}"))).collect();
    let fifth = leaf("/F/Late");
    let pages: Vec<&TreeNode> = rest.iter().chain(std::iter::once(&fifth)).collect();
    let texts: BTreeMap<String, String> = [("/F/Late".to_string(), "late text".to_string())].into();
    assert_eq!(opening("/F", &pages, &texts).read_from, None);
}

#[tokio::test]
async fn an_empty_feature_page_with_documents_named_by_number_sets_up_and_waits_for_sorting() {
    let feature = "/HRMWiki/PD AI Journey Pilot/PD Feature Documentation/Feature 169813 Employee Attributes";
    let s = MockServer::start().await;
    mount(
        &s,
        feature,
        None,
        "",
        &[
            ("FRD-169813", "# Functional requirements\n"),
            ("SDD-169813", "# Solution design\n"),
            ("Intake-Summary-169813", "# Intake summary\n"),
        ],
    )
    .await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&s, root.path(), json!({ "wiki_page": feature, "wiki": "HRM.wiki" })).await;
    assert_eq!(code, 200, "{out}");
    let waiting: Vec<String> = out["unsorted"].as_array().unwrap().iter().map(|u| u["page"].as_str().unwrap().to_string()).collect();
    assert_eq!(waiting, ["FRD-169813", "SDD-169813", "Intake-Summary-169813"]);
    assert_eq!(out["documents"], json!([]));
    assert_eq!(out["next"], "setup");
    assert!(strings(&out["notes"]).contains(&"3 page(s) under the feature page are not sorted yet".to_string()));
    let ws = only_workspace(root.path());
    assert_eq!(load(&ws).unwrap().unwrap().wiki.feature_id, FeatureKey::parse("pab1f13a0").unwrap());

    let folder = ws.file_name().unwrap().to_str().unwrap().to_string();
    let body = json!({
        "feature": folder,
        "requirement": ["FRD-169813"],
        "solution": ["SDD-169813"],
        "leave_out": ["Intake-Summary-169813"],
    });
    let (code, out) = setup(&s, root.path(), body).await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(out["unsorted"], json!([]));
    assert_eq!(sorted_strings(&out["documents"]), ["requirement/FRD-169813.md", "solution/SDD-169813.md"]);
    assert_eq!(std::fs::read_to_string(ws.join("requirement/FRD-169813.md")).unwrap(), "# Functional requirements\n");
    assert_eq!(std::fs::read_to_string(ws.join("solution/SDD-169813.md")).unwrap(), "# Solution design\n");
    assert!(!ws.join("requirement/Intake-Summary-169813.md").exists());
    assert_eq!(out["next"], "analysis");
}

#[tokio::test]
async fn test_the_feature_page_waits_when_no_page_is_a_requirement() {
    let feature = "/HRMWiki/PMS Revamp  - Phase 2/Reverse Submission";
    let s = MockServer::start().await;
    mount(
        &s,
        feature,
        None,
        "# User Story 1\n## UAC 1.1\n",
        &[("Solution Design", "# Solution design\n"), ("Solution Design/Effort Estimation", "# Effort\n")],
    )
    .await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&s, root.path(), json!({ "wiki_page": feature, "wiki": "HRM.wiki" })).await;
    assert_eq!(code, 200, "{out}");
    let waiting: Vec<String> = out["unsorted"].as_array().unwrap().iter().map(|u| u["page"].as_str().unwrap().to_string()).collect();
    assert_eq!(waiting, ["."]);
    let ws = only_workspace(root.path());
    assert_eq!(load(&ws).unwrap().unwrap().wiki.feature_id, FeatureKey::parse("p6adc403e").unwrap());

    let folder = ws.file_name().unwrap().to_str().unwrap().to_string();
    let body = json!({ "feature": folder, "requirement": ["."], "leave_out": ["Solution Design/Effort Estimation"] });
    let (code, out) = setup(&s, root.path(), body).await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(out["documents"], json!(["requirement/Reverse Submission.md", "solution/Solution Design.md"]));
    assert!(strings(&out["notes"]).contains(&"solution/Effort Estimation.md is no longer needed and was removed".to_string()), "{out}");
    assert_eq!(out["next"], "analysis");
    assert_eq!(load(&ws).unwrap().unwrap().wiki.feature_id, FeatureKey::parse("p6adc403e").unwrap());
}

#[tokio::test]
async fn test_a_feature_page_with_no_text_and_no_requirement_page_stops() {
    let s = MockServer::start().await;
    mount(&s, FEATURE, Some(9), "", &[("Solution Design", "# Solution design\n")]).await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&s, root.path(), first_setup(FEATURE)).await;
    assert_eq!(code, 400, "{out}");
    assert!(out["error"].as_str().unwrap().contains("No page under the feature page was taken as a requirement"), "{out}");
}
