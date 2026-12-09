//! `skill_publish`'s dry-run plan and the task comment: hand-built wiki
//! snapshots and files in a temp folder. Nothing here writes to a wiki.

use std::collections::BTreeMap;
use std::path::Path;

use v2_lib::ado::wiki_read::VersionedPage;
use v2_lib::ado::work_item_brief::WorkItemBrief;
use v2_lib::skills::workspace::comment::{comment_html, comment_lines};
use v2_lib::skills::workspace::publish_plan::{
    dry_run_json, paths_to_read, plan_publish, Current, PublishPlan, DIFF_OMITTED,
};
use v2_lib::skills::workspace::{
    file_sha, new_registry, AttRec, PageRec, Registry, WikiBlock, ANALYSIS, DESIGN,
};

const A_PAGE: &str = "/Feature/Test Analysis/Test analysis";
const A_QA: &str = "/Feature/Test Analysis/Questions and answers";

fn block() -> WikiBlock {
    WikiBlock {
        organization: "https://dev.azure.com/org".into(),
        project: "HRM".into(),
        wiki: "HRM.wiki".into(),
        feature_path: "/Feature".into(),
        feature_id: 1234,
    }
}

/// A temp folder holding a workspace folder named as setup names this feature's.
struct Ws {
    _t: tempfile::TempDir,
    p: std::path::PathBuf,
}

impl Ws {
    fn path(&self) -> &Path {
        &self.p
    }
}

fn ws_named(name: &str) -> Ws {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join(name);
    std::fs::create_dir_all(&p).unwrap();
    Ws { _t: t, p }
}

fn ws() -> Ws {
    ws_named("feature")
}

fn put(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// An analysis with a picture the page shows and a data file it does not.
fn analysis(dir: &Path) {
    put(dir, "test-analysis/test-analysis.md", "# Analysis\n\n![journeys](journeys.svg)\n\nOpen questions: 2 of 3\n");
    put(dir, "test-analysis/questions-and-answers.md", "# Questions\n\nSee [the analysis](test-analysis.md).\n");
    put(dir, "test-analysis/journeys.svg", "<svg/>");
    put(dir, "test-analysis/journeys.json", "{\"a\":1}");
}

fn fresh() -> Current {
    let mut pages = BTreeMap::new();
    pages.insert(A_PAGE.to_string(), None);
    pages.insert(A_QA.to_string(), None);
    Current { pages, parent_exists: false, wiki_exists: true, task: None }
}

fn vp(path: &str, content: &str, version: &str) -> Option<VersionedPage> {
    Some(VersionedPage { path: path.into(), id: Some(5), content: content.into(), version: Some(version.into()) })
}

fn plan(dir: &Path, reg: &Registry, cur: &Current) -> Result<PublishPlan, String> {
    plan_publish(dir, reg, &ANALYSIS, cur)
}

/// Record what a first publish of the analysis would have left in the registry.
fn record_published(dir: &Path, reg: &mut Registry, p: &PublishPlan) {
    let folder = dir.join("test-analysis");
    for pg in &p.pages {
        let f = pg.file.rsplit('/').next().unwrap().to_string();
        reg.stages.analysis.pages.insert(
            f.clone(),
            PageRec { path: pg.path.clone(), version: Some("e1".into()), sha: Some(file_sha(&folder.join(&f)).unwrap()) },
        );
    }
    for (f, name) in &p.names {
        reg.stages.analysis.attachments.insert(
            f.clone(),
            AttRec { name: Some(name.clone()), n: 1, sha: Some(file_sha(&folder.join(f)).unwrap()) },
        );
    }
}

fn published_current(p: &PublishPlan) -> Current {
    let mut cur = fresh();
    for pg in &p.pages {
        cur.pages.insert(pg.path.clone(), vp(&pg.path, &pg.new_text, "e1"));
    }
    cur.parent_exists = true;
    cur
}

#[test]
fn first_publish_plans_creates() {
    let dir = ws();
    analysis(dir.path());
    let reg = new_registry(block());
    let p = plan(dir.path(), &reg, &fresh()).unwrap();
    assert_eq!(p.stage, "analysis");
    assert_eq!(p.names["journeys.svg"], "F1234-journeys-v1.svg");
    assert_eq!(p.names["journeys.json"], "F1234-journeys-v1.json");
    assert_eq!(p.uploads, vec![("journeys.json".to_string(), 1), ("journeys.svg".to_string(), 1)]);
    assert_eq!(p.pages.len(), 2);
    assert!(p.pages.iter().all(|pg| pg.action == "create" && pg.old_text.is_none() && pg.diff_omitted.is_none()));
    assert_eq!(p.pages[0].file, "test-analysis/test-analysis.md");
    assert_eq!(p.pages[0].path, A_PAGE);
    assert_eq!(p.parent, ("/Feature/Test Analysis".to_string(), false));
    // The json is on no page, so it goes in the first page's footer only.
    assert_eq!(p.data_files, vec!["journeys.json".to_string()]);
    assert!(p.pages[0].new_text.contains("](/.attachments/F1234-journeys-v1.svg)"));
    assert!(p.pages[0].new_text.contains("Data files: [journeys.json](/.attachments/F1234-journeys-v1.json)"));
    assert!(!p.pages[1].new_text.contains("Data files"));
    assert!(p.pages[1].new_text.contains("](/Feature/Test-Analysis/Test-analysis)"));
    assert!(p.changed);
    assert!(p.comment.is_none());
    let j = dry_run_json(&p);
    assert_eq!(j["dry_run"], true);
    assert_eq!(j["parent_page"]["action"], "create");
    assert_eq!(j["attachments"][1]["file"], "test-analysis/journeys.svg");
    assert_eq!(j["attachments"][1]["action"], "upload");
    assert_eq!(j["pages"][0]["action"], "create");
    assert!(j["pages"][0]["old_text"].is_null());
    assert!(j["comment"].is_null());
}

#[test]
fn unchanged_svg_keeps_name() {
    let dir = ws();
    analysis(dir.path());
    let mut reg = new_registry(block());
    let sha = file_sha(&dir.path().join("test-analysis/journeys.svg")).unwrap();
    reg.stages.analysis.attachments.insert(
        "journeys.svg".into(),
        AttRec { name: Some("F1234-journeys-v1.svg".into()), n: 1, sha: Some(sha) },
    );
    let p = plan(dir.path(), &reg, &fresh()).unwrap();
    assert_eq!(p.names["journeys.svg"], "F1234-journeys-v1.svg");
    assert_eq!(p.uploads, vec![("journeys.json".to_string(), 1)]);
    assert_eq!(dry_run_json(&p)["attachments"][1]["action"], "keep");
}

#[test]
fn changed_svg_bumps_n() {
    let dir = ws();
    analysis(dir.path());
    let mut reg = new_registry(block());
    reg.stages.analysis.attachments.insert(
        "journeys.svg".into(),
        AttRec { name: Some("F1234-journeys-v2.svg".into()), n: 2, sha: Some("old".into()) },
    );
    let p = plan(dir.path(), &reg, &fresh()).unwrap();
    assert_eq!(p.names["journeys.svg"], "F1234-journeys-v3.svg");
    assert!(p.uploads.contains(&("journeys.svg".to_string(), 3)));
}

#[test]
fn moved_version_refused() {
    let dir = ws();
    analysis(dir.path());
    let mut reg = new_registry(block());
    reg.stages.analysis.pages.insert(
        "test-analysis.md".into(),
        PageRec { path: A_PAGE.into(), version: Some("v1".into()), sha: None },
    );
    let mut cur = fresh();
    cur.pages.insert(A_PAGE.to_string(), vp(A_PAGE, "older", "v2"));
    let err = plan(dir.path(), &reg, &cur).unwrap_err();
    assert!(err.contains("changed on the wiki since it was read"), "{err}");
    assert!(err.contains(A_PAGE));
    // A page the record never saw is just as refused.
    let err = plan(dir.path(), &new_registry(block()), &cur).unwrap_err();
    assert!(err.contains("changed on the wiki since it was read"), "{err}");
}

#[test]
fn nothing_changed() {
    let dir = ws();
    analysis(dir.path());
    let mut reg = new_registry(block());
    let first = plan(dir.path(), &reg, &fresh()).unwrap();
    record_published(dir.path(), &mut reg, &first);
    let p = plan(dir.path(), &reg, &published_current(&first)).unwrap();
    assert!(!p.changed);
    assert!(p.pages.iter().all(|pg| pg.action == "unchanged" && pg.old_text.is_none()));
    assert!(p.uploads.is_empty());
    assert_eq!(p.names["journeys.svg"], "F1234-journeys-v1.svg");
    assert_eq!(dry_run_json(&p)["parent_page"]["action"], "exists");
    // The wiki holding CRLF is the same text.
    let mut cur = published_current(&first);
    let crlf = first.pages[0].new_text.replace('\n', "\r\n");
    cur.pages.insert(A_PAGE.to_string(), vp(A_PAGE, &crlf, "e1"));
    assert!(!plan(dir.path(), &reg, &cur).unwrap().changed);
}

#[test]
fn an_edited_page_is_an_update_with_the_old_text() {
    let dir = ws();
    analysis(dir.path());
    let mut reg = new_registry(block());
    let first = plan(dir.path(), &reg, &fresh()).unwrap();
    record_published(dir.path(), &mut reg, &first);
    let mut cur = published_current(&first);
    let old = first.pages[1].new_text.replace("See", "Look at");
    cur.pages.insert(A_QA.to_string(), vp(A_QA, &old.replace('\n', "\r\n"), "e1"));
    let p = plan(dir.path(), &reg, &cur).unwrap();
    assert!(p.changed);
    assert_eq!(p.pages[0].action, "unchanged");
    assert_eq!(p.pages[1].action, "update");
    assert_eq!(p.pages[1].version.as_deref(), Some("e1"));
    assert_eq!(p.pages[1].old_text.as_deref(), Some(old.as_str()), "the wiki's text, line endings as LF");
    assert!(p.pages[1].diff_omitted.is_none());
    assert_ne!(p.pages[1].old_text.as_deref(), Some(p.pages[1].new_text.as_str()));
    let j = dry_run_json(&p);
    assert_eq!(j["pages"][1]["old_text"], old);
    assert_eq!(j["pages"][1]["new_text"], p.pages[1].new_text);
    assert!(j["pages"][1]["diff_omitted"].is_null());
    assert!(j["pages"][0]["old_text"].is_null());
}

#[test]
fn an_oversized_page_gets_diff_omitted() {
    let dir = ws();
    analysis(dir.path());
    let mut reg = new_registry(block());
    let first = plan(dir.path(), &reg, &fresh()).unwrap();
    record_published(dir.path(), &mut reg, &first);
    // The wiki's text is over the cap.
    let mut cur = published_current(&first);
    cur.pages.insert(A_QA.to_string(), vp(A_QA, &"x\n".repeat(200 * 1024), "e1"));
    let p = plan(dir.path(), &reg, &cur).unwrap();
    assert_eq!(p.pages[1].action, "update");
    assert!(p.pages[1].old_text.is_none());
    assert_eq!(p.pages[1].diff_omitted, Some(DIFF_OMITTED));
    assert_eq!(DIFF_OMITTED, "too large to show the changes");
    assert_eq!(dry_run_json(&p)["pages"][1]["diff_omitted"], DIFF_OMITTED);
}

#[test]
fn an_oversized_new_page_gets_diff_omitted() {
    let dir = ws();
    analysis(dir.path());
    put(dir.path(), "test-analysis/questions-and-answers.md", &"y\n".repeat(200 * 1024));
    let mut reg = new_registry(block());
    reg.stages.analysis.pages.insert(
        "questions-and-answers.md".into(),
        PageRec { path: A_QA.into(), version: Some("e1".into()), sha: None },
    );
    let mut cur = fresh();
    cur.pages.insert(A_QA.to_string(), vp(A_QA, "small", "e1"));
    let p = plan(dir.path(), &reg, &cur).unwrap();
    assert_eq!(p.pages[1].action, "update");
    assert!(p.pages[1].old_text.is_none());
    assert_eq!(p.pages[1].diff_omitted, Some(DIFF_OMITTED));
    assert!(dry_run_json(&p)["pages"][1]["new_text"].is_null(), "a page over the cap is not repeated in the answer");
}

#[test]
fn design_blocked_until_analysis_published() {
    let dir = ws();
    analysis(dir.path());
    put(dir.path(), "test-design/test-design.md", "# Design\n");
    let reg = new_registry(block());
    let err = plan_publish(dir.path(), &reg, &DESIGN, &fresh()).unwrap_err();
    assert_eq!(err, "Cannot publish the test design: the test analysis is drafted: publish it first");
    assert_eq!(
        paths_to_read(dir.path(), &reg, &DESIGN).unwrap_err(),
        "Cannot publish the test design: the test analysis is drafted: publish it first"
    );
}

#[test]
fn design_plans_once_analysis_is_published() {
    let dir = ws();
    analysis(dir.path());
    put(dir.path(), "test-design/test-design.md", "# Design\n");
    let mut reg = new_registry(block());
    let first = plan(dir.path(), &reg, &fresh()).unwrap();
    record_published(dir.path(), &mut reg, &first);
    let paths = paths_to_read(dir.path(), &reg, &DESIGN).unwrap();
    assert_eq!(paths, vec!["/Feature/Test Design/Test design".to_string()]);
    let mut cur = Current { wiki_exists: true, ..Default::default() };
    cur.pages.insert(paths[0].clone(), None);
    let p = plan_publish(dir.path(), &reg, &DESIGN, &cur).unwrap();
    assert_eq!(p.stage, "design");
    assert_eq!(p.pages.len(), 1);
    assert_eq!(p.pages[0].file, "test-design/test-design.md");
}

#[test]
fn nothing_to_publish_without_a_page() {
    let dir = ws();
    let reg = new_registry(block());
    let err = plan(dir.path(), &reg, &fresh()).unwrap_err();
    assert_eq!(err, "Nothing to publish: test-analysis holds no page");
}

#[test]
fn page_paths_come_from_the_registry() {
    let dir = ws_named("other-feature");
    analysis(dir.path());
    let mut reg = new_registry(block());
    reg.wiki.feature_path = "/Other Feature".into();
    let paths = paths_to_read(dir.path(), &reg, &ANALYSIS).unwrap();
    assert_eq!(
        paths,
        vec!["/Other Feature/Test Analysis/Test analysis".to_string(), "/Other Feature/Test Analysis/Questions and answers".to_string()]
    );
    let mut cur = Current { wiki_exists: true, ..Default::default() };
    for p in &paths {
        cur.pages.insert(p.clone(), None);
    }
    let p = plan(dir.path(), &reg, &cur).unwrap();
    assert!(p.pages.iter().all(|pg| pg.path.starts_with("/Other Feature/Test Analysis/")));
    assert_eq!(p.parent.0, "/Other Feature/Test Analysis");
    // A page the reader did not read is not planned from nothing.
    assert!(plan(dir.path(), &reg, &fresh()).is_err());
}

#[test]
fn an_unusable_registry_wiki_is_refused() {
    let dir = ws();
    analysis(dir.path());
    for (project, wiki, path) in [
        ("..", "HRM.wiki", "/Feature"),
        ("HRM", "a/b", "/Feature"),
        ("HRM", "HRM.wiki", "/../Feature"),
        ("HRM", "HRM.wiki", "Feature"),
        ("", "HRM.wiki", "/Feature"),
    ] {
        let mut reg = new_registry(block());
        reg.wiki.project = project.into();
        reg.wiki.wiki = wiki.into();
        reg.wiki.feature_path = path.into();
        assert!(paths_to_read(dir.path(), &reg, &ANALYSIS).is_err(), "{project} {wiki} {path}");
        assert!(plan(dir.path(), &reg, &fresh()).is_err());
    }
}

#[test]
fn a_missing_wiki_plans_no_creates() {
    let dir = ws();
    analysis(dir.path());
    let reg = new_registry(block());
    let mut cur = fresh();
    cur.wiki_exists = false;
    assert_eq!(plan(dir.path(), &reg, &cur).unwrap_err(), "The wiki for this feature was not found.");
}

fn make_link(link: &Path, target: &Path) {
    #[cfg(windows)]
    {
        let out = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(link).arg(target).output().unwrap();
        assert!(out.status.success(), "{out:?}");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[test]
fn a_linked_stage_folder_is_refused() {
    let dir = ws();
    let outside = ws();
    put(outside.path(), "test-analysis.md", "# Secret\n");
    make_link(&dir.path().join("test-analysis"), outside.path());
    let reg = new_registry(block());
    let err = plan(dir.path(), &reg, &fresh()).unwrap_err();
    assert!(err.contains("link"), "{err}");
    assert!(paths_to_read(dir.path(), &reg, &ANALYSIS).is_err());
}

#[test]
fn another_stages_linked_folder_is_refused_too() {
    // The states hash every stage's files, so a link anywhere stops the plan before that.
    let dir = ws();
    analysis(dir.path());
    let outside = ws();
    put(outside.path(), "test-design.md", "# Elsewhere\n");
    make_link(&dir.path().join("test-design"), outside.path());
    let err = plan(dir.path(), &new_registry(block()), &fresh()).unwrap_err();
    assert!(err.contains("link"), "{err}");
}

fn task() -> WorkItemBrief {
    WorkItemBrief { id: 42, title: "Do <it>".into(), work_item_type: "Task".into(), project: "HRM".into() }
}

#[test]
fn plan_carries_the_comment_and_the_task() {
    let dir = ws();
    analysis(dir.path());
    let reg = new_registry(block());
    let mut cur = fresh();
    cur.task = Some(task());
    let p = plan(dir.path(), &reg, &cur).unwrap();
    let (id, lines) = p.comment.clone().unwrap();
    assert_eq!(id, 42);
    assert_eq!(lines[0].0, "Test analysis uploaded to the wiki.");
    let j = dry_run_json(&p);
    assert_eq!(j["comment"]["task"], 42);
    assert_eq!(j["comment"]["title"], "Do <it>");
    assert_eq!(j["comment"]["type"], "Task");
    assert_eq!(j["comment"]["text"].as_str().unwrap().lines().count(), 3);
}

#[test]
fn comment_text_analysis() {
    let dir = ws();
    put(dir.path(), "test-analysis/test-analysis.md", "# A\n\nOpen questions: 2 of 3\n");
    let urls = vec![
        ("Test analysis".to_string(), "https://x/a?pagePath=%2FF&b=1".to_string()),
        ("Questions and answers".to_string(), "https://x/b".to_string()),
    ];
    let lines = comment_lines(dir.path(), &ANALYSIS, &urls);
    let text: Vec<&str> = lines.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(
        text,
        [
            "Test analysis uploaded to the wiki.",
            "Pages: Test analysis: https://x/a?pagePath=%2FF&b=1, Questions and answers: https://x/b",
            "Open questions: 2 of 3.",
        ]
    );
    assert_eq!(
        lines[1].1,
        "Pages: <a href=\"https://x/a?pagePath=%2FF&amp;b=1\">Test analysis</a>, <a href=\"https://x/b\">Questions and answers</a>"
    );
    assert_eq!(lines[0].1, lines[0].0);
    assert_eq!(lines[2].1, lines[2].0);
    let html = comment_html(&lines);
    assert!(html.starts_with("<p>Test analysis uploaded to the wiki.</p><p>Pages: <a href="));
    assert!(html.ends_with("<p>Open questions: 2 of 3.</p>"));
    // No such line, no such file: the line is left out.
    put(dir.path(), "test-analysis/test-analysis.md", "# A\n");
    assert_eq!(comment_lines(dir.path(), &ANALYSIS, &urls).len(), 2);
    std::fs::remove_file(dir.path().join("test-analysis/test-analysis.md")).unwrap();
    assert_eq!(comment_lines(dir.path(), &ANALYSIS, &urls).len(), 2);
}

#[test]
fn comment_text_design() {
    let dir = ws();
    let mut cases = Vec::new();
    for i in 0..12 {
        let kind = if i % 12 < 7 { "positive" } else { "negative" };
        cases.push(serde_json::json!({"id": format!("TC{i}"), "type": kind}));
    }
    let spec = serde_json::json!({"topics": [{"title": "T", "cases": cases, "children": []}]});
    put(dir.path(), "test-design/test-cases.json", &spec.to_string());
    let urls = vec![("Test design".to_string(), "https://x/a".to_string()), ("Test cases".to_string(), "https://x/b".to_string())];
    let lines = comment_lines(dir.path(), &DESIGN, &urls);
    assert_eq!(lines[0].0, "Test design uploaded to the wiki.");
    assert_eq!(lines.last().unwrap().0, "Test cases: 12 (7 positive, 5 negative).");
    assert_eq!(lines.len(), 3);
    // Not valid JSON: no counts line.
    put(dir.path(), "test-design/test-cases.json", "{");
    assert_eq!(comment_lines(dir.path(), &DESIGN, &urls).len(), 2);
}

#[test]
fn design_counts_follow_first_seen_order() {
    let dir = ws();
    let cases = serde_json::json!([
        {"id": "a", "type": "negative"}, {"id": "b", "type": "positive"}, {"id": "c", "type": "negative"},
        {"id": "d", "type": "edge"}
    ]);
    let spec = serde_json::json!({"topics": [{"title": "T", "cases": cases}]});
    put(dir.path(), "test-design/test-cases.json", &spec.to_string());
    let lines = comment_lines(dir.path(), &DESIGN, &[("Test design".to_string(), "https://x/a".to_string())]);
    assert_eq!(lines.last().unwrap().0, "Test cases: 4 (2 negative, 1 positive, 1 edge).");
}

#[test]
fn an_invalid_cases_file_stops_either_stage() {
    let dir = ws();
    analysis(dir.path());
    put(dir.path(), "test-design/test-design.md", "# Design
");
    put(dir.path(), "test-design/test-cases.json", "{");
    let reg = new_registry(block());
    let want = "test-design/test-cases.json is not valid JSON.";
    assert_eq!(plan(dir.path(), &reg, &fresh()).unwrap_err(), want);
    assert_eq!(plan_publish(dir.path(), &reg, &DESIGN, &fresh()).unwrap_err(), want);
    assert_eq!(paths_to_read(dir.path(), &reg, &ANALYSIS).unwrap_err(), want);
}

#[test]
fn the_registry_is_bound_to_its_folder() {
    let dir = ws();
    analysis(dir.path());
    let mismatch = "This workspace does not match its feature page: run skill_setup again.";
    for path in ["/Other", "/F/Requirements", "/Feature/Sub"] {
        let mut reg = new_registry(block());
        reg.wiki.feature_path = path.into();
        assert_eq!(paths_to_read(dir.path(), &reg, &ANALYSIS).unwrap_err(), mismatch, "{path}");
        assert_eq!(plan(dir.path(), &reg, &fresh()).unwrap_err(), mismatch);
    }
    // The slug with the page id is the other name setup may have picked.
    let dir = ws_named("feature-1234");
    analysis(dir.path());
    assert!(paths_to_read(dir.path(), &new_registry(block()), &ANALYSIS).is_ok());
    let dir = ws_named("feature-9999");
    analysis(dir.path());
    assert_eq!(paths_to_read(dir.path(), &new_registry(block()), &ANALYSIS).unwrap_err(), mismatch);
}

#[test]
fn odd_feature_paths_and_organizations_are_refused() {
    let dir = ws_named("x");
    analysis(dir.path());
    for path in ["/", "//x", "/F/", "/F//x", "/F/./x", "/F/../x", ""] {
        let mut reg = new_registry(block());
        reg.wiki.feature_path = path.into();
        let err = paths_to_read(dir.path(), &reg, &ANALYSIS).unwrap_err();
        assert!(err.contains("cannot use"), "{path}: {err}");
    }
    let dir = ws();
    analysis(dir.path());
    for org in ["http://dev.azure.com/org", "javascript://x/org", "ftp://h/o"] {
        let mut reg = new_registry(block());
        reg.wiki.organization = org.into();
        let err = paths_to_read(dir.path(), &reg, &ANALYSIS).unwrap_err();
        assert!(err.contains("cannot use"), "{org}: {err}");
    }
    let mut reg = new_registry(block());
    reg.wiki.organization = "org".into();
    assert!(paths_to_read(dir.path(), &reg, &ANALYSIS).is_ok());
}

#[test]
fn a_withheld_create_page_says_so() {
    let dir = ws();
    analysis(dir.path());
    put(dir.path(), "test-analysis/questions-and-answers.md", &"y
".repeat(200 * 1024));
    let p = plan(dir.path(), &new_registry(block()), &fresh()).unwrap();
    assert_eq!(p.pages[1].action, "create");
    let j = dry_run_json(&p);
    assert!(j["pages"][1]["new_text"].is_null());
    assert_eq!(j["pages"][1]["diff_omitted"], DIFF_OMITTED);
    assert!(j["pages"][0]["diff_omitted"].is_null());
}
