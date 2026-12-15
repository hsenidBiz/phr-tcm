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
    file_sha, new_registry, AttRec, Input, PageRec, Registry, WikiBlock, ANALYSIS, DESIGN,
};

const A_PAGE: &str = "/Feature/Test Analysis/Test analysis";
const A_QA: &str = "/Feature/Test Analysis/Questions and answers";

fn block() -> WikiBlock {
    WikiBlock {
        organization: "https://dev.azure.com/org".into(),
        project: "HRM".into(),
        wiki: "HRM.wiki".into(),
        feature_path: "/Feature".into(),
        feature_id: 1234.into(),
    }
}

/// A registry that has its requirement document: without one the analysis is blocked.
fn registry() -> Registry {
    let mut reg = new_registry(block());
    reg.inputs.push(Input {
        kind: "requirement".into(),
        page: "/Feature/Requirement".into(),
        file: "requirement/requirement.md".into(),
        version: None,
        attachments: Vec::new(),
    });
    reg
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
    let reg = registry();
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
    let j = dry_run_json(&p, &[]);
    assert_eq!(j["notes"], serde_json::json!([]));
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
    let mut reg = registry();
    let sha = file_sha(&dir.path().join("test-analysis/journeys.svg")).unwrap();
    reg.stages.analysis.attachments.insert(
        "journeys.svg".into(),
        AttRec { name: Some("F1234-journeys-v1.svg".into()), n: 1, sha: Some(sha) },
    );
    let p = plan(dir.path(), &reg, &fresh()).unwrap();
    assert_eq!(p.names["journeys.svg"], "F1234-journeys-v1.svg");
    assert_eq!(p.uploads, vec![("journeys.json".to_string(), 1)]);
    assert_eq!(dry_run_json(&p, &[])["attachments"][1]["action"], "keep");
}

#[test]
fn changed_svg_bumps_n() {
    let dir = ws();
    analysis(dir.path());
    let mut reg = registry();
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
    let mut reg = registry();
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
    let err = plan(dir.path(), &registry(), &cur).unwrap_err();
    assert!(err.contains("changed on the wiki since it was read"), "{err}");
}

#[test]
fn nothing_changed() {
    let dir = ws();
    analysis(dir.path());
    let mut reg = registry();
    let first = plan(dir.path(), &reg, &fresh()).unwrap();
    record_published(dir.path(), &mut reg, &first);
    let p = plan(dir.path(), &reg, &published_current(&first)).unwrap();
    assert!(!p.changed);
    assert!(p.pages.iter().all(|pg| pg.action == "unchanged" && pg.old_text.is_none()));
    assert!(p.uploads.is_empty());
    assert_eq!(p.names["journeys.svg"], "F1234-journeys-v1.svg");
    assert_eq!(dry_run_json(&p, &[])["parent_page"]["action"], "exists");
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
    let mut reg = registry();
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
    let j = dry_run_json(&p, &[]);
    assert_eq!(j["pages"][1]["old_text"], old);
    assert_eq!(j["pages"][1]["new_text"], p.pages[1].new_text);
    assert!(j["pages"][1]["diff_omitted"].is_null());
    assert!(j["pages"][0]["old_text"].is_null());
}

#[test]
fn an_oversized_page_gets_diff_omitted() {
    let dir = ws();
    analysis(dir.path());
    let mut reg = registry();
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
    assert_eq!(dry_run_json(&p, &[])["pages"][1]["diff_omitted"], DIFF_OMITTED);
}

#[test]
fn an_oversized_new_page_gets_diff_omitted() {
    let dir = ws();
    analysis(dir.path());
    put(dir.path(), "test-analysis/questions-and-answers.md", &"y\n".repeat(200 * 1024));
    let mut reg = registry();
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
    assert!(dry_run_json(&p, &[])["pages"][1]["new_text"].is_null(), "a page over the cap is not repeated in the answer");
}

#[test]
fn design_blocked_until_analysis_published() {
    let dir = ws();
    analysis(dir.path());
    put(dir.path(), "test-design/test-design.md", "# Design\n");
    let reg = registry();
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
    let mut reg = registry();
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
    let reg = registry();
    let err = plan(dir.path(), &reg, &fresh()).unwrap_err();
    assert_eq!(err, "Nothing to publish: test-analysis holds no page");
}

#[test]
fn page_paths_come_from_the_registry() {
    let dir = ws_named("other-feature");
    analysis(dir.path());
    let mut reg = registry();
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
        let mut reg = registry();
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
    let reg = registry();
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
    let reg = registry();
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
    let err = plan(dir.path(), &registry(), &fresh()).unwrap_err();
    assert!(err.contains("link"), "{err}");
}

fn task() -> WorkItemBrief {
    WorkItemBrief { id: 42, title: "Do <it>".into(), work_item_type: "Task".into(), project: "HRM".into() }
}

#[test]
fn plan_carries_the_comment_and_the_task() {
    let dir = ws();
    analysis(dir.path());
    let reg = registry();
    let mut cur = fresh();
    cur.task = Some(task());
    let p = plan(dir.path(), &reg, &cur).unwrap();
    let (id, lines) = p.comment.clone().unwrap();
    assert_eq!(id, 42);
    assert_eq!(lines[0].0, "Test analysis uploaded to the wiki.");
    let j = dry_run_json(&p, &[]);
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
    let reg = registry();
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
        let mut reg = registry();
        reg.wiki.feature_path = path.into();
        assert_eq!(paths_to_read(dir.path(), &reg, &ANALYSIS).unwrap_err(), mismatch, "{path}");
        assert_eq!(plan(dir.path(), &reg, &fresh()).unwrap_err(), mismatch);
    }
    // The slug with a key is the other name setup may have picked, whichever key it was then.
    let dir = ws_named("feature-1234");
    analysis(dir.path());
    assert!(paths_to_read(dir.path(), &registry(), &ANALYSIS).is_ok());
    let dir = ws_named("feature-9999");
    analysis(dir.path());
    assert!(paths_to_read(dir.path(), &registry(), &ANALYSIS).is_ok());
    let dir = ws_named("other-1234");
    analysis(dir.path());
    assert_eq!(paths_to_read(dir.path(), &registry(), &ANALYSIS).unwrap_err(), mismatch);
}

#[test]
fn odd_feature_paths_and_organizations_are_refused() {
    let dir = ws_named("x");
    analysis(dir.path());
    for path in ["/", "//x", "/F/", "/F//x", "/F/./x", "/F/../x", ""] {
        let mut reg = registry();
        reg.wiki.feature_path = path.into();
        let err = paths_to_read(dir.path(), &reg, &ANALYSIS).unwrap_err();
        assert!(err.contains("cannot use"), "{path}: {err}");
    }
    let dir = ws();
    analysis(dir.path());
    for org in ["http://dev.azure.com/org", "javascript://x/org", "ftp://h/o"] {
        let mut reg = registry();
        reg.wiki.organization = org.into();
        let err = paths_to_read(dir.path(), &reg, &ANALYSIS).unwrap_err();
        assert!(err.contains("cannot use"), "{org}: {err}");
    }
    let mut reg = registry();
    reg.wiki.organization = "org".into();
    assert!(paths_to_read(dir.path(), &reg, &ANALYSIS).is_ok());
}

#[test]
fn a_withheld_create_page_says_so() {
    let dir = ws();
    analysis(dir.path());
    put(dir.path(), "test-analysis/questions-and-answers.md", &"y
".repeat(200 * 1024));
    let p = plan(dir.path(), &registry(), &fresh()).unwrap();
    assert_eq!(p.pages[1].action, "create");
    let j = dry_run_json(&p, &[]);
    assert!(j["pages"][1]["new_text"].is_null());
    assert_eq!(j["pages"][1]["diff_omitted"], DIFF_OMITTED);
    assert!(j["pages"][0]["diff_omitted"].is_null());
}

#[test]
fn folder_fits_takes_the_slug_or_any_key_suffix() {
    use v2_lib::skills::workspace::folder_fits;
    assert!(folder_fits("geo-fencing", "/X/Geo Fencing"));
    assert!(folder_fits("geo-fencing-135592", "/X/Geo Fencing"));
    assert!(folder_fits("geo-fencing-p0ec3f5f6", "/X/Geo Fencing"));
    assert!(!folder_fits("other-135592", "/X/Geo Fencing"));
    assert!(!folder_fits("geo-fencing-q1", "/X/Geo Fencing"));
    // A leading zero does not survive the key: the folder is not the one setup would name.
    assert!(!folder_fits("geo-fencing-0135592", "/X/Geo Fencing"));
}

/// The whole route: the person's yes in TCM, then the writes, against a mock wiki.
mod publish_run {
    use std::time::Duration;

    use serde_json::{json, Value};
    use v2_lib::ado::AdoClient;
    use v2_lib::skills::ask::{self, answer, AskAnswer};
    use v2_lib::skills::workspace::publish::{registry_org_is, skill_publish_with};
    use v2_lib::skills::workspace::{load, save, REGISTRY};
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, Request, ResponseTemplate};

    use super::*;
    use crate::serial;

    const PAGES: &str = "/org/HRM/_apis/wiki/wikis/HRM.wiki/pages";
    const ATTACH: &str = "/org/HRM/_apis/wiki/wikis/HRM.wiki/attachments";
    const BODY: &str = r#"{"feature":"feature","stage":"analysis"}"#;
    const PARENT: &str = "/Feature/Test Analysis";

    async fn get_page(s: &MockServer, p: &str, content: Option<&str>, etag: &str) {
        get_page_with_id(s, p, content, etag, 5).await;
    }

    async fn get_page_with_id(s: &MockServer, p: &str, content: Option<&str>, etag: &str, id: i64) {
        let mut b = serde_json::json!({"id": id, "path": p});
        if let Some(c) = content {
            b["content"] = c.into();
        }
        Mock::given(method("GET"))
            .and(path(PAGES))
            .and(query_param("path", p))
            .and(query_param("includeContent", if content.is_some() { "true" } else { "false" }))
            .respond_with(ResponseTemplate::new(200).insert_header("ETag", etag).set_body_json(b))
            .mount(s)
            .await;
    }

    async fn put_page(s: &MockServer, p: &str, code: u16, etag: &str) {
        Mock::given(method("PUT"))
            .and(path(PAGES))
            .and(query_param("path", p))
            .respond_with(ResponseTemplate::new(code).insert_header("ETag", etag))
            .mount(s)
            .await;
    }

    /// The feature page is there, found by its path, and its id is `block()`'s key (so no key moves).
    async fn feature_id(s: &MockServer) {
        get_page_with_id(s, "/Feature", None, "\"f\"", 1234).await;
    }

    /// A wiki that has the root page only, takes every write, and knows task 5.
    async fn wiki() -> MockServer {
        wiki_with(200).await
    }

    async fn wiki_with(comment_code: u16) -> MockServer {
        wiki_for_item(comment_code, "Task").await
    }

    /// `wiki_with`, and the work item 5 is of the given type.
    async fn wiki_for_item(comment_code: u16, item_type: &str) -> MockServer {
        let s = MockServer::start().await;
        feature_id(&s).await;
        get_page(&s, "/", None, "\"r\"").await;
        put_page(&s, PARENT, 201, "\"parent1\"").await;
        put_page(&s, A_PAGE, 201, "\"p1\"").await;
        put_page(&s, A_QA, 201, "\"p2\"").await;
        Mock::given(method("PUT"))
            .and(path(ATTACH))
            .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"path": "/.attachments/x"})))
            .mount(&s)
            .await;
        Mock::given(method("GET"))
            .and(path("/org/_apis/wit/workitems/5"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": 5,
                "fields": {"System.Title": "Write tests", "System.WorkItemType": item_type, "System.TeamProject": "HRM"}
            })))
            .mount(&s)
            .await;
        Mock::given(method("POST"))
            .and(path("/org/HRM/_apis/wit/workItems/5/comments"))
            .respond_with(ResponseTemplate::new(comment_code).set_body_json(serde_json::json!({"id": 77})))
            .mount(&s)
            .await;
        s
    }

    fn client(s: &MockServer) -> AdoClient {
        AdoClient::with_base_url("t".into(), s.uri())
    }

    /// A work root holding the analysis workspace, named as setup names it.
    fn root() -> (tempfile::TempDir, std::path::PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("feature");
        std::fs::create_dir_all(&dir).unwrap();
        analysis(&dir);
        save(&dir, &mut registry()).unwrap();
        (t, dir)
    }

    fn label(r: &Request) -> String {
        let q = |k: &str| r.url.query_pairs().find(|(a, _)| a == k).map(|(_, v)| v.to_string()).unwrap_or_default();
        let p = r.url.path();
        if p.ends_with("/attachments") {
            format!("{} attach {}", r.method, q("name"))
        } else if p.ends_with("/pages") {
            format!("{} page {}", r.method, q("path"))
        } else {
            format!("{} {p}", r.method)
        }
    }

    async fn writes(s: &MockServer) -> Vec<String> {
        s.received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|r| r.method.as_str() != "GET")
            .map(label)
            .collect()
    }

    /// Wait for the question, then answer it as the person would in the window.
    fn answer_when_asked(yes: bool) -> tokio::task::JoinHandle<ask::PendingAsk> {
        tokio::spawn(async move {
            for _ in 0..400 {
                if let Some(p) = ask::pending() {
                    answer(p.id, AskAnswer { yes, text: None }).unwrap();
                    return p;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("no question was raised");
        })
    }

    async fn run(s: &MockServer, root: &Path, body: &str, wait: Duration) -> (u16, Value) {
        let (code, text) = skill_publish_with(&client(s), root, "org", "HRM", body, wait).await;
        (code, serde_json::from_str(&text).unwrap_or_else(|_| panic!("not JSON: {text}")))
    }

    #[tokio::test]
    async fn publish_checks_the_feature_page_by_path() {
        let _g = serial::skill_ask();
        let s = wiki().await;
        // The feature number came from the page's path: it is not a page id, and nothing may ask for it as one.
        Mock::given(method("GET"))
            .and(path(format!("{PAGES}/135592")))
            .respond_with(ResponseTemplate::new(404))
            .expect(0)
            .mount(&s)
            .await;
        let (t, dir) = root();
        let mut reg = load(&dir).unwrap().unwrap();
        reg.wiki.feature_id = 135592.into();
        save(&dir, &mut reg).unwrap();
        let (code, out) = run(&s, t.path(), BODY, Duration::from_millis(50)).await;
        assert_eq!(code, 200, "{out}");
        assert_eq!(out["dry_run"], true);
        assert_eq!(out["answer"], "timed_out");
        assert_eq!(out["notes"], json!([MOVE_NOTE]));
    }

    const MOVE_NOTE: &str = "The key in the attachment names changed from 135592 to 1234. No attachment had the old one";

    fn with_key(dir: &Path, key: i64) {
        let mut reg = load(dir).unwrap().unwrap();
        reg.wiki.feature_id = key.into();
        save(dir, &mut reg).unwrap();
    }

    #[tokio::test]
    async fn a_dry_run_shows_the_key_move_and_saves_nothing() {
        let _g = serial::skill_ask();
        let s = wiki().await;
        let (t, dir) = root();
        with_key(&dir, 135592);
        let before = std::fs::read_to_string(dir.join(REGISTRY)).unwrap();
        let (code, out) = run(&s, t.path(), BODY, Duration::from_millis(50)).await;
        assert_eq!(code, 200, "{out}");
        assert_eq!(out["notes"], json!([MOVE_NOTE]));
        assert!(out["attachments"].to_string().contains("F1234-journeys-v1.svg"), "{out}");
        assert_eq!(std::fs::read_to_string(dir.join(REGISTRY)).unwrap(), before);
    }

    #[tokio::test]
    async fn yes_moves_the_key_and_the_result_says_so() {
        let _g = serial::skill_ask();
        let s = wiki().await;
        let (t, dir) = root();
        with_key(&dir, 135592);
        let answerer = answer_when_asked(true);
        let (code, out) = run(&s, t.path(), BODY, Duration::from_secs(5)).await;
        answerer.await.unwrap();
        assert_eq!(code, 200, "{out}");
        assert_eq!(out["notes"], json!([MOVE_NOTE]));
        let w = writes(&s).await;
        assert!(w.contains(&"PUT attach F1234-journeys-v1.svg".to_string()), "{w:?}");
        let reg = load(&dir).unwrap().unwrap();
        assert_eq!(reg.wiki.feature_id, 1234.into());
        assert!(reg.ledger.iter().any(|l| l.contains("attachment key changed from 135592 to 1234")), "{:?}", reg.ledger);
    }

    /// The result's notes are what was saved: a ledger line about the key exists exactly when a note does.
    #[tokio::test]
    async fn yes_result_notes_match_the_ledger() {
        let _g = serial::skill_ask();
        for (named, want_note) in [(false, true), (true, false)] {
            let s = wiki().await;
            let (t, dir) = root();
            let mut reg = load(&dir).unwrap().unwrap();
            reg.wiki.feature_id = 135592.into();
            if named {
                reg.stages.analysis.attachments.insert(
                    "journeys.svg".into(),
                    AttRec { name: Some("F135592-journeys-v1.svg".into()), n: 1, sha: Some("old".into()) },
                );
            }
            save(&dir, &mut reg).unwrap();
            let answerer = answer_when_asked(true);
            let (code, out) = run(&s, t.path(), BODY, Duration::from_secs(5)).await;
            answerer.await.unwrap();
            assert_eq!(code, 200, "{out}");
            let saved = load(&dir).unwrap().unwrap();
            let line = saved.ledger.iter().any(|l| l.contains("attachment key changed"));
            let noted = out["notes"].as_array().is_some_and(|n| !n.is_empty());
            assert_eq!(line, want_note, "{:?}", saved.ledger);
            assert_eq!(noted, line, "{out}");
        }
    }

    #[tokio::test]
    async fn the_key_stays_once_an_attachment_has_its_name() {
        let _g = serial::skill_ask();
        let s = wiki().await;
        let (t, dir) = root();
        let mut reg = load(&dir).unwrap().unwrap();
        reg.wiki.feature_id = 135592.into();
        reg.stages.analysis.attachments.insert(
            "journeys.svg".into(),
            AttRec { name: Some("F135592-journeys-v1.svg".into()), n: 1, sha: Some("old".into()) },
        );
        save(&dir, &mut reg).unwrap();
        let (code, out) = run(&s, t.path(), BODY, Duration::from_millis(50)).await;
        assert_eq!(code, 200, "{out}");
        assert_eq!(out["notes"], json!([]));
        let names = out["attachments"].to_string();
        assert!(names.contains("F135592-journeys-v"), "{names}");
        assert!(!names.contains("F1234-"), "{names}");
    }

    #[tokio::test]
    async fn a_folder_named_with_the_old_key_still_publishes() {
        let _g = serial::skill_ask();
        let s = wiki().await;
        let t = tempfile::tempdir().unwrap();
        let name = v2_lib::skills::workspace::folder_candidates("/Feature", &135592.into())[1].clone();
        assert_eq!(name, "feature-135592");
        let dir = t.path().join(&name);
        std::fs::create_dir_all(&dir).unwrap();
        analysis(&dir);
        let mut reg = registry();
        reg.wiki.feature_id = 135592.into();
        save(&dir, &mut reg).unwrap();
        let body = r#"{"feature":"feature-135592","stage":"analysis"}"#;
        let (code, out) = run(&s, t.path(), body, Duration::from_millis(50)).await;
        assert_eq!(code, 200, "{out}");
        assert!(!out.to_string().contains("does not match"), "{out}");
        assert_eq!(out["notes"], json!([MOVE_NOTE]));
    }

    #[tokio::test]
    async fn no_answer_writes_nothing() {
        let _g = serial::skill_ask();
        let s = wiki().await;
        let (t, dir) = root();
        let before = std::fs::read_to_string(dir.join(REGISTRY)).unwrap();
        let (code, out) = run(&s, t.path(), BODY, Duration::from_millis(50)).await;
        assert_eq!(code, 200, "{out}");
        assert_eq!(out["sent"], false);
        assert_eq!(out["answer"], "timed_out");
        assert_eq!(out["dry_run"], true);
        assert!(writes(&s).await.is_empty());
        assert_eq!(std::fs::read_to_string(dir.join(REGISTRY)).unwrap(), before);
        assert!(ask::pending().is_none());
    }

    #[tokio::test]
    async fn no_writes_nothing() {
        let _g = serial::skill_ask();
        let s = wiki().await;
        let (t, dir) = root();
        let before = std::fs::read_to_string(dir.join(REGISTRY)).unwrap();
        let answerer = answer_when_asked(false);
        let (code, out) = run(&s, t.path(), BODY, Duration::from_secs(5)).await;
        let asked = answerer.await.unwrap();
        assert_eq!(code, 200, "{out}");
        assert_eq!(out["sent"], false);
        assert_eq!(out["answer"], "no");
        assert_eq!(asked.title, "Upload the test analysis to the wiki?");
        assert_eq!(asked.feature.as_deref(), Some("feature"));
        assert_eq!(asked.payload["dry_run"], true);
        assert!(asked.files.contains(&"test-analysis/test-analysis.md".to_string()));
        assert!(writes(&s).await.is_empty());
        assert_eq!(std::fs::read_to_string(dir.join(REGISTRY)).unwrap(), before);
    }

    #[tokio::test]
    async fn busy_writes_nothing() {
        let _g = serial::skill_ask();
        let s = wiki().await;
        let (t, _dir) = root();
        // Someone else's question is waiting.
        let other = tokio::spawn(ask::ask(
            ask::NewAsk {
                feature: None,
                kind: ask::AskKind::Confirm,
                title: "other".into(),
                text: String::new(),
                files: vec![],
                payload: Value::Null,
            },
            Duration::from_millis(400),
        ));
        for _ in 0..100 {
            if ask::pending().is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let (code, out) = run(&s, t.path(), BODY, Duration::from_secs(5)).await;
        assert_eq!((code, &out["answer"]), (200, &Value::from("busy")), "{out}");
        assert!(writes(&s).await.is_empty());
        other.await.unwrap();
    }

    #[tokio::test]
    async fn yes_writes_in_order() {
        let _g = serial::skill_ask();
        let s = wiki().await;
        let (t, dir) = root();
        let answerer = answer_when_asked(true);
        // A feature_path in the request is never read.
        let body = r#"{"feature":"feature","stage":"analysis","task":5,"feature_path":"/Other","organization":"x"}"#;
        let (code, out) = run(&s, t.path(), body, Duration::from_secs(5)).await;
        answerer.await.unwrap();
        assert_eq!(code, 200, "{out}");
        assert_eq!(out["stage"], "analysis");
        assert_eq!(out["changed"], true);
        assert_eq!(out["comment_id"], 77);
        assert_eq!(out["published"][0]["page"], "Test analysis");
        assert!(out["published"][0]["url"].as_str().unwrap().starts_with("https://dev.azure.com/org/HRM/"));
        assert_eq!(out["status"]["stages"]["analysis"]["state"], "published");

        assert_eq!(
            writes(&s).await,
            vec![
                "PUT attach F1234-journeys-v1.json".to_string(),
                "PUT attach F1234-journeys-v1.svg".to_string(),
                format!("PUT page {PARENT}"),
                format!("PUT page {A_PAGE}"),
                format!("PUT page {A_QA}"),
                "POST /org/HRM/_apis/wit/workItems/5/comments".to_string(),
            ]
        );
        let reqs = s.received_requests().await.unwrap();
        // Page reads carry content; the parent is read without it; the wiki root settles whether the wiki exists.
        let reads: Vec<(String, String)> = reqs
            .iter()
            .filter(|r| r.method.as_str() == "GET" && r.url.path().ends_with("/pages"))
            .map(|r| {
                let q = |k: &str| r.url.query_pairs().find(|(a, _)| a == k).map(|(_, v)| v.to_string()).unwrap();
                (q("path"), q("includeContent"))
            })
            .collect();
        for (p, c) in [(A_PAGE, "true"), (A_QA, "true"), (PARENT, "false"), ("/", "false")] {
            assert!(reads.contains(&(p.to_string(), c.to_string())), "{p} {c}: {reads:?}");
        }
        // Creates carry no If-Match; the bodies are the planned text, LF only.
        let planned = plan(&dir, &registry(), &fresh()).unwrap();
        for (r, pg) in reqs.iter().filter(|r| label(r) == format!("PUT page {A_PAGE}") || label(r) == format!("PUT page {A_QA}")).zip(&planned.pages) {
            assert!(!r.headers.contains_key("if-match"));
            let sent: Value = serde_json::from_slice(&r.body).unwrap();
            assert_eq!(sent["content"], pg.new_text.as_str());
            assert!(!sent["content"].as_str().unwrap().contains('\r'));
        }
        let comment = reqs.iter().find(|r| r.method.as_str() == "POST").unwrap();
        let sent: Value = serde_json::from_slice(&comment.body).unwrap();
        let html = sent["text"].as_str().unwrap();
        assert!(html.contains("Test analysis uploaded to the wiki.") && html.contains("Open questions: 2 of 3."), "{html}");

        let reg = load(&dir).unwrap().unwrap();
        let st = &reg.stages.analysis;
        assert_eq!(st.state, "published");
        assert_eq!(st.task, Some(5));
        assert_eq!(st.pages["test-analysis.md"].version.as_deref(), Some("\"p1\""));
        assert_eq!(st.pages["questions-and-answers.md"].version.as_deref(), Some("\"p2\""));
        assert_eq!(st.attachments["journeys.svg"].name.as_deref(), Some("F1234-journeys-v1.svg"));
        assert_eq!(st.attachments["journeys.json"].n, 1);
        assert!(st.stale.is_none());
        let last = reg.ledger.last().unwrap();
        assert!(last.contains("analysis: commented on task 5"), "{last}");
        assert!(reg.ledger.iter().any(|l| l.contains("analysis: published test-analysis.md, questions-and-answers.md")));
    }

    /// Listen for publish progress: every event from now on, in order.
    fn listen() -> std::sync::Arc<std::sync::Mutex<Vec<v2_lib::skills::events::PublishProgress>>> {
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = seen.clone();
        v2_lib::skills::events::on_publish_progress(move |p| sink.lock().unwrap().push(p.clone()));
        seen
    }

    /// The wiki already holds the parent page, so the writes are the two files, two pages and the comment.
    async fn wiki_with_parent() -> MockServer {
        let s = wiki().await;
        get_page(&s, PARENT, None, "\"parent1\"").await;
        s
    }

    #[tokio::test]
    async fn a_publish_reports_how_far_it_has_got() {
        let _e = serial::skill_events();
        let _g = serial::skill_ask();
        let seen = listen();
        let s = wiki_with_parent().await;
        let (t, _dir) = root();
        let answerer = answer_when_asked(true);
        let body = r#"{"feature":"feature","stage":"analysis","task":5}"#;
        let (code, out) = run(&s, t.path(), body, Duration::from_secs(5)).await;
        answerer.await.unwrap();
        assert_eq!(code, 200, "{out}");
        let ev = seen.lock().unwrap().clone();
        let first = &ev[0];
        assert_eq!((first.feature.as_str(), first.done, first.total, first.finished), ("feature", 0, 5, false));
        assert_eq!(first.step, v2_lib::skills::events::PublishStep::Files);
        assert!(ev.windows(2).all(|w| w[1].done > w[0].done || w[1].finished), "{ev:?}");
        let last = ev.last().unwrap();
        assert_eq!((last.done, last.total, last.finished), (5, 5, true));
        assert_eq!(ev.iter().filter(|e| e.finished).count(), 1);
        let steps: Vec<_> = ev.iter().map(|e| e.step).collect();
        use v2_lib::skills::events::PublishStep::{Comment, Done, Files, Pages};
        assert_eq!(steps, vec![Files, Files, Pages, Pages, Comment, Done, Done]);
        // Nothing the wiki or the disk holds is named.
        let text = format!("{ev:?}");
        assert!(!text.contains(&t.path().to_string_lossy().to_string()), "{text}");
        assert!(!text.contains("/Feature") && !text.contains(".svg") && !text.contains(".md"), "{text}");
    }

    #[tokio::test]
    async fn a_failed_page_write_still_ends_the_progress() {
        let _e = serial::skill_events();
        let _g = serial::skill_ask();
        let seen = listen();
        let s = MockServer::start().await;
        feature_id(&s).await;
        get_page(&s, "/", None, "\"r\"").await;
        get_page(&s, PARENT, None, "\"parent1\"").await;
        put_page(&s, A_PAGE, 201, "\"p1\"").await;
        put_page(&s, A_QA, 412, "\"x\"").await;
        Mock::given(method("PUT"))
            .and(path(ATTACH))
            .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"path": "/.attachments/x"})))
            .mount(&s)
            .await;
        let (t, _dir) = root();
        let answerer = answer_when_asked(true);
        let (code, out) = run(&s, t.path(), BODY, Duration::from_secs(5)).await;
        answerer.await.unwrap();
        assert_eq!(code, 502, "{out}");
        let ev = seen.lock().unwrap().clone();
        assert_eq!(ev.iter().filter(|e| e.finished).count(), 1, "{ev:?}");
        let last = ev.last().unwrap();
        assert!(last.finished && last.done < last.total, "{ev:?}");
    }

    #[tokio::test]
    async fn publishing_the_analysis_again_marks_the_design_stale() {
        let _g = serial::skill_ask();
        let s = wiki().await;
        let (t, dir) = root();
        let mut reg = load(&dir).unwrap().unwrap();
        reg.stages.design.pages.insert("test-design.md".into(), PageRec { path: "/Feature/Test Design/Test design".into(), version: None, sha: None });
        save(&dir, &mut reg).unwrap();
        let answerer = answer_when_asked(true);
        let (code, out) = run(&s, t.path(), BODY, Duration::from_secs(5)).await;
        answerer.await.unwrap();
        assert_eq!(code, 200, "{out}");
        let reg = load(&dir).unwrap().unwrap();
        assert_eq!(reg.stages.design.stale.as_deref(), Some("the test analysis was published again"));
    }

    #[tokio::test]
    async fn name_taken_retries() {
        let _g = serial::skill_ask();
        let s = MockServer::start().await;
        feature_id(&s).await;
        get_page(&s, "/", None, "\"r\"").await;
        put_page(&s, PARENT, 201, "\"parent1\"").await;
        put_page(&s, A_PAGE, 201, "\"p1\"").await;
        put_page(&s, A_QA, 201, "\"p2\"").await;
        // The svg's first name is taken; every other upload lands.
        Mock::given(method("PUT"))
            .and(path(ATTACH))
            .and(query_param("name", "F1234-journeys-v1.svg"))
            .respond_with(ResponseTemplate::new(409))
            .up_to_n_times(1)
            .mount(&s)
            .await;
        Mock::given(method("PUT"))
            .and(path(ATTACH))
            .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"path": "/.attachments/x"})))
            .mount(&s)
            .await;
        let (t, dir) = root();
        let answerer = answer_when_asked(true);
        let (code, out) = run(&s, t.path(), BODY, Duration::from_secs(5)).await;
        answerer.await.unwrap();
        assert_eq!(code, 200, "{out}");
        let w = writes(&s).await;
        assert!(w.contains(&"PUT attach F1234-journeys-v1.svg".to_string()));
        assert!(w.contains(&"PUT attach F1234-journeys-v2.svg".to_string()), "{w:?}");
        let reg = load(&dir).unwrap().unwrap();
        let rec = &reg.stages.analysis.attachments["journeys.svg"];
        assert_eq!((rec.name.as_deref(), rec.n), (Some("F1234-journeys-v2.svg"), 2));
        // The page that shows the picture links the name that landed.
        let first = s
            .received_requests()
            .await
            .unwrap()
            .into_iter()
            .find(|r| label(r) == format!("PUT page {A_PAGE}"))
            .unwrap();
        let sent: Value = serde_json::from_slice(&first.body).unwrap();
        let text = sent["content"].as_str().unwrap();
        assert!(text.contains("](/.attachments/F1234-journeys-v2.svg)"), "{text}");
        assert!(!text.contains("journeys-v1.svg"), "{text}");
        assert!(text.contains("[journeys.json](/.attachments/F1234-journeys-v1.json)"), "{text}");
    }

    #[tokio::test]
    async fn moved_on_put_stops_before_comment() {
        let _g = serial::skill_ask();
        let s = MockServer::start().await;
        feature_id(&s).await;
        get_page(&s, "/", None, "\"r\"").await;
        put_page(&s, PARENT, 201, "\"parent1\"").await;
        put_page(&s, A_PAGE, 412, "\"x\"").await;
        Mock::given(method("PUT"))
            .and(path(ATTACH))
            .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"path": "/.attachments/x"})))
            .mount(&s)
            .await;
        Mock::given(method("GET"))
            .and(path("/org/_apis/wit/workitems/5"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": 5, "fields": {"System.Title": "T", "System.WorkItemType": "Task", "System.TeamProject": "HRM"}
            })))
            .mount(&s)
            .await;
        let (t, dir) = root();
        let answerer = answer_when_asked(true);
        let body = r#"{"feature":"feature","stage":"analysis","task":5}"#;
        let (code, out) = run(&s, t.path(), body, Duration::from_secs(5)).await;
        answerer.await.unwrap();
        assert_eq!(code, 502, "{out}");
        assert!(out["error"].as_str().unwrap().contains("changed on the wiki since it was read"), "{out}");
        assert!(!writes(&s).await.iter().any(|w| w.starts_with("POST")));
        // What landed before the failure is recorded.
        let reg = load(&dir).unwrap().unwrap();
        assert_eq!(reg.stages.analysis.attachments.len(), 2);
        assert!(reg.stages.analysis.pages.is_empty());
        assert!(reg.stages.analysis.task.is_none());
        assert_eq!(reg.stages.analysis.state, "drafted");
    }

    /// Everything as the registry records it, and the wiki holds the same.
    async fn published_wiki(dir: &Path) -> (MockServer, Registry) {
        let mut reg = load(dir).unwrap().unwrap();
        let p = plan(dir, &reg, &fresh()).unwrap();
        record_published(dir, &mut reg, &p);
        save(dir, &mut reg).unwrap();
        let s = MockServer::start().await;
        feature_id(&s).await;
        Mock::given(method("GET"))
            .and(path("/org/_apis/wit/workitems/5"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": 5, "fields": {"System.Title": "T", "System.WorkItemType": "Task", "System.TeamProject": "HRM"}
            })))
            .mount(&s)
            .await;
        Mock::given(method("POST"))
            .and(path("/org/HRM/_apis/wit/workItems/5/comments"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 77})))
            .mount(&s)
            .await;
        get_page(&s, "/", None, "\"r\"").await;
        get_page(&s, PARENT, None, "\"parent1\"").await;
        for pg in &p.pages {
            get_page(&s, &pg.path, Some(&pg.new_text), "e1").await;
        }
        (s, reg)
    }

    #[tokio::test]
    async fn nothing_new_asks_nothing() {
        let _g = serial::skill_ask();
        let (t, dir) = root();
        let (s, _) = published_wiki(&dir).await;
        let (code, out) = run(&s, t.path(), BODY, Duration::from_secs(5)).await;
        assert_eq!(code, 200, "{out}");
        assert_eq!(out["dry_run"], true);
        assert_eq!(out["sent"], false);
        assert_eq!(out["note"], "Nothing is new: every page and file is as the wiki holds it.");
        assert!(ask::pending().is_none());
        assert!(writes(&s).await.is_empty());
    }

    #[tokio::test]
    async fn a_stale_stage_asks_to_be_marked_up_to_date() {
        let _g = serial::skill_ask();
        let (t, dir) = root();
        let (s, mut reg) = published_wiki(&dir).await;
        reg.stages.analysis.stale = Some("the requirement or solution documents changed".into());
        save(&dir, &mut reg).unwrap();
        assert_eq!(load(&dir).unwrap().unwrap().stages.analysis.state, "stale");
        let answerer = answer_when_asked(true);
        // Even with a task named, marking the stage up to date writes nothing to Azure DevOps.
        let body = r#"{"feature":"feature","stage":"analysis","task":5}"#;
        let (code, out) = run(&s, t.path(), body, Duration::from_secs(5)).await;
        let asked = answerer.await.unwrap();
        assert_eq!(code, 200, "{out}");
        assert!(out.get("comment_id").is_none());
        assert_eq!(asked.title, "Nothing changed here. Mark the stage as up to date?");
        assert_eq!(out["changed"], false);
        assert!(writes(&s).await.is_empty());
        let reg = load(&dir).unwrap().unwrap();
        assert!(reg.stages.analysis.stale.is_none());
        assert_eq!(reg.stages.analysis.state, "published");
    }

    #[tokio::test]
    async fn the_workspace_changing_during_the_wait_stops_the_publish() {
        let _g = serial::skill_ask();
        let s = wiki().await;
        let (t, dir) = root();
        let edit = dir.join("test-analysis/test-analysis.md");
        let answerer = tokio::spawn(async move {
            for _ in 0..400 {
                if let Some(p) = ask::pending() {
                    // The text the person is shown is not the text on disk any more.
                    std::fs::write(&edit, "# Something else\n").unwrap();
                    answer(p.id, AskAnswer { yes: true, text: None }).unwrap();
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("no question was raised");
        });
        let (code, out) = run(&s, t.path(), BODY, Duration::from_secs(5)).await;
        answerer.await.unwrap();
        assert_eq!(code, 409, "{out}");
        assert_eq!(out["error"], "The workspace changed while waiting for an answer: publish again.");
        assert!(writes(&s).await.is_empty());
    }

    #[tokio::test]
    async fn the_registry_changing_during_the_wait_stops_the_publish() {
        let _g = serial::skill_ask();
        let s = wiki().await;
        let (t, dir) = root();
        let d2 = dir.clone();
        let answerer = tokio::spawn(async move {
            for _ in 0..400 {
                if let Some(p) = ask::pending() {
                    let mut reg = load(&d2).unwrap().unwrap();
                    reg.stages.analysis.attachments.insert(
                        "journeys.svg".into(),
                        AttRec { name: Some("F1234-journeys-v1.svg".into()), n: 1, sha: Some("0".into()) },
                    );
                    save(&d2, &mut reg).unwrap();
                    answer(p.id, AskAnswer { yes: true, text: None }).unwrap();
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("no question was raised");
        });
        let (code, out) = run(&s, t.path(), BODY, Duration::from_secs(5)).await;
        answerer.await.unwrap();
        assert_eq!(code, 409, "{out}");
        assert!(writes(&s).await.is_empty());
    }

    #[tokio::test]
    async fn a_missing_wiki_is_refused_before_anything_is_asked() {
        let _g = serial::skill_ask();
        let s = MockServer::start().await; // every read answers 404
        let (t, _dir) = root();
        let (code, out) = run(&s, t.path(), BODY, Duration::from_secs(5)).await;
        assert_eq!(code, 404, "{out}");
        assert_eq!(out["error"], "The wiki for this feature was not found.");
        assert!(ask::pending().is_none());
        assert!(writes(&s).await.is_empty());
    }

    #[test]
    fn the_registry_org_must_name_the_signed_in_org() {
        for ok in ["org", "ORG", "https://dev.azure.com/org", "https://dev.azure.com/Org/", "https://org.visualstudio.com", "HTTPS://Org.VisualStudio.com/"] {
            assert!(registry_org_is(ok, "org"), "{ok}");
        }
        for bad in [
            "",
            "other",
            "https://evil.example/org",
            "https://evil.example",
            "http://dev.azure.com/org",
            "https://dev.azure.com/org/more",
            "https://dev.azure.com/other",
            "https://org.visualstudio.com.evil.example",
            "https://evil.example/dev.azure.com/org",
            "https://dev.azure.com.evil.example/org",
            "ftp://org.visualstudio.com",
            "org/x",
            "https://x.visualstudio.com",
        ] {
            assert!(!registry_org_is(bad, "org"), "{bad}");
        }
        assert!(!registry_org_is("org", ""));
    }

    #[tokio::test]
    async fn another_host_in_the_registry_sends_nothing() {
        let _g = serial::skill_ask();
        let s = wiki().await;
        let (t, dir) = root();
        let mut reg = load(&dir).unwrap().unwrap();
        reg.wiki.organization = "https://evil.example/org".into();
        save(&dir, &mut reg).unwrap();
        let (code, out) = run(&s, t.path(), r#"{"feature":"feature","stage":"analysis","task":5}"#, Duration::from_secs(5)).await;
        assert_eq!(code, 400, "{out}");
        let msg = out["error"].as_str().unwrap();
        assert_eq!(msg, "That workspace belongs to another organization.");
        assert!(!msg.contains("evil") && !msg.contains("http"));
        assert!(s.received_requests().await.unwrap().is_empty());
        assert!(ask::pending().is_none());
    }

    #[tokio::test]
    async fn bad_requests_are_refused_without_a_request() {
        let _g = serial::skill_ask();
        let s = wiki().await;
        let (t, _dir) = root();
        for (body, code) in [
            ("not json", 400),
            (r#"{"feature":"feature","stage":"upload"}"#, 400),
            (r#"{"feature":"feature","stage":"analysis","task":0}"#, 400),
            (r#"{"feature":"feature","stage":"analysis","task":"x"}"#, 400),
            (r#"{"feature":"../x","stage":"analysis"}"#, 400),
            (r#"{"feature":"nothing-here","stage":"analysis"}"#, 404),
        ] {
            let (c, out) = run(&s, t.path(), body, Duration::from_millis(50)).await;
            assert_eq!(c, code, "{body}: {out}");
        }
        assert!(s.received_requests().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_failed_write_says_no_url_and_logs_the_rest() {
        let _g = serial::skill_ask();
        let s = MockServer::start().await;
        feature_id(&s).await;
        get_page(&s, "/", None, "\"r\"").await;
        put_page(&s, PARENT, 201, "\"parent1\"").await;
        Mock::given(method("PUT"))
            .and(path(ATTACH))
            .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"path": "/.attachments/x"})))
            .mount(&s)
            .await;
        Mock::given(method("PUT"))
            .and(path(PAGES))
            .respond_with(ResponseTemplate::new(500).set_body_string("boom at https://internal.example/secret?token=abc"))
            .mount(&s)
            .await;
        let (t, _dir) = root();
        let answerer = answer_when_asked(true);
        let (code, out) = run(&s, t.path(), BODY, Duration::from_secs(5)).await;
        answerer.await.unwrap();
        assert_eq!(code, 502, "{out}");
        let msg = out["error"].as_str().unwrap();
        assert!(!msg.contains("https://") && !msg.contains("internal") && !msg.contains("token"), "{msg}");
        assert!(msg.contains("500"), "{msg}");
    }

    #[tokio::test]
    async fn the_question_names_the_project_and_wiki() {
        let _g = serial::skill_ask();
        let s = wiki().await;
        let (t, _dir) = root();
        let answerer = answer_when_asked(false);
        let (code, _) = run(&s, t.path(), BODY, Duration::from_secs(5)).await;
        let asked = answerer.await.unwrap();
        assert_eq!(code, 200);
        assert!(asked.text.contains("HRM.wiki") && asked.text.contains("project HRM"), "{}", asked.text);
        assert!(asked.text.contains("/Feature/Test Analysis"), "{}", asked.text);
        assert_eq!(asked.payload["wiki"]["project"], "HRM");
        assert_eq!(asked.payload["wiki"]["wiki"], "HRM.wiki");
        assert_eq!(asked.payload["wiki"]["parent_page"], PARENT);
    }

    #[tokio::test]
    async fn the_question_names_the_kind_of_work_item_it_comments_on() {
        for (kind, line) in [("Bug", "Comment on bug 5: Write tests."), ("Task", "Comment on task 5: Write tests.")] {
            let _g = serial::skill_ask();
            let s = wiki_for_item(200, kind).await;
            let (t, _dir) = root();
            let answerer = answer_when_asked(false);
            let body = r#"{"feature":"feature","stage":"analysis","task":5}"#;
            let (code, _) = run(&s, t.path(), body, Duration::from_secs(5)).await;
            let asked = answerer.await.unwrap();
            assert_eq!(code, 200);
            assert!(asked.text.lines().any(|l| l == line), "{}", asked.text);
        }
    }

    #[tokio::test]
    async fn a_registry_whose_project_was_edited_is_refused() {
        let _g = serial::skill_ask();
        let s = wiki().await;
        // Another project has a wiki of that name with a root page, but not this feature.
        Mock::given(method("GET"))
            .and(path("/org/Other/_apis/wiki/wikis/HRM.wiki/pages"))
            .and(query_param("path", "/"))
            .respond_with(ResponseTemplate::new(200).insert_header("ETag", "\"r\"").set_body_json(serde_json::json!({"id": 1, "path": "/"})))
            .mount(&s)
            .await;
        let (t, dir) = root();
        let mut reg = load(&dir).unwrap().unwrap();
        reg.wiki.project = "Other".into();
        save(&dir, &mut reg).unwrap();
        let (code, out) = run(&s, t.path(), BODY, Duration::from_secs(5)).await;
        assert_eq!(code, 400, "{out}");
        assert_eq!(out["error"], "This workspace does not match its feature page: run skill_setup again.");
        assert!(ask::pending().is_none());
        assert!(writes(&s).await.is_empty());
    }

    #[tokio::test]
    async fn a_large_identical_page_is_not_sent_again() {
        let _g = serial::skill_ask();
        let (t, dir) = root();
        put(&dir, "test-analysis/questions-and-answers.md", &"q\n".repeat(200 * 1024));
        let (s, _) = published_wiki(&dir).await;
        // A new picture: an upload, so every page is an update, and the big one reads as omitted.
        put(&dir, "test-analysis/journeys.svg", "<svg>new</svg>");
        for p in [A_PAGE, A_QA] {
            put_page(&s, p, 201, "\"n\"").await;
        }
        Mock::given(method("PUT"))
            .and(path(ATTACH))
            .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"path": "/.attachments/x"})))
            .mount(&s)
            .await;
        let answerer = answer_when_asked(true);
        let (code, out) = run(&s, t.path(), BODY, Duration::from_secs(5)).await;
        let asked = answerer.await.unwrap();
        assert_eq!(code, 200, "{out}");
        assert_eq!(asked.payload["pages"][1]["action"], "update");
        assert!(!asked.payload["pages"][1]["diff_omitted"].is_null());
        let w = writes(&s).await;
        assert!(w.contains(&format!("PUT page {A_PAGE}")), "{w:?}");
        assert!(!w.contains(&format!("PUT page {A_QA}")), "{w:?}");
        let reg = load(&dir).unwrap().unwrap();
        assert_eq!(reg.stages.analysis.pages["questions-and-answers.md"].version.as_deref(), Some("e1"));
    }

    #[tokio::test]
    async fn a_failed_comment_still_saves_the_page_records() {
        let _g = serial::skill_ask();
        let s = wiki_with(500).await;
        let (t, dir) = root();
        let answerer = answer_when_asked(true);
        let body = r#"{"feature":"feature","stage":"analysis","task":5}"#;
        let (code, out) = run(&s, t.path(), body, Duration::from_secs(5)).await;
        answerer.await.unwrap();
        assert_eq!(code, 502, "{out}");
        let reg = load(&dir).unwrap().unwrap();
        assert_eq!(reg.stages.analysis.pages["test-analysis.md"].version.as_deref(), Some("\"p1\""));
        assert_eq!(reg.stages.analysis.pages["questions-and-answers.md"].version.as_deref(), Some("\"p2\""));
        assert!(reg.stages.analysis.task.is_none());
    }

    #[tokio::test]
    async fn the_wiki_block_changing_during_the_wait_stops_the_publish() {
        let _g = serial::skill_ask();
        let s = wiki().await;
        let (t, dir) = root();
        let d2 = dir.clone();
        let answerer = tokio::spawn(async move {
            for _ in 0..400 {
                if let Some(p) = ask::pending() {
                    let mut reg = load(&d2).unwrap().unwrap();
                    reg.wiki.project = "Elsewhere".into();
                    save(&d2, &mut reg).unwrap();
                    answer(p.id, AskAnswer { yes: true, text: None }).unwrap();
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("no question was raised");
        });
        let (code, out) = run(&s, t.path(), BODY, Duration::from_secs(5)).await;
        answerer.await.unwrap();
        assert_eq!(code, 409, "{out}");
        assert!(writes(&s).await.is_empty());
    }

    #[tokio::test]
    async fn a_refused_plan_after_the_wait_is_a_409() {
        let _g = serial::skill_ask();
        let s = wiki().await;
        let (t, dir) = root();
        let bad = dir.join("test-design");
        let answerer = tokio::spawn(async move {
            for _ in 0..400 {
                if let Some(p) = ask::pending() {
                    std::fs::create_dir_all(&bad).unwrap();
                    std::fs::write(bad.join("test-cases.json"), "{ not json").unwrap();
                    answer(p.id, AskAnswer { yes: true, text: None }).unwrap();
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("no question was raised");
        });
        let (code, out) = run(&s, t.path(), BODY, Duration::from_secs(5)).await;
        answerer.await.unwrap();
        assert_eq!(code, 409, "{out}");
        assert!(writes(&s).await.is_empty());
    }

    #[tokio::test]
    async fn a_page_the_wiki_holds_with_crlf_is_not_sent_again() {
        let _g = serial::skill_ask();
        let (t, dir) = root();
        let (s, _) = published_wiki(&dir).await;
        // The wiki hands the second page back with CRLF line endings; its text is the same.
        let qa = std::fs::read_to_string(dir.join("test-analysis/questions-and-answers.md")).unwrap();
        let qa_crlf = qa.replace("\n", "\r\n");
        assert_ne!(qa, qa_crlf);
        get_page(&s, A_QA, Some(&qa_crlf), "e1").await;
        // A new picture is an upload, so the pages are updates.
        put(&dir, "test-analysis/journeys.svg", "<svg>new</svg>");
        for p in [A_PAGE, A_QA] {
            put_page(&s, p, 201, "\"n\"").await;
        }
        Mock::given(method("PUT"))
            .and(path(ATTACH))
            .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"path": "/.attachments/x"})))
            .mount(&s)
            .await;
        let answerer = answer_when_asked(true);
        let (code, out) = run(&s, t.path(), BODY, Duration::from_secs(5)).await;
        answerer.await.unwrap();
        assert_eq!(code, 200, "{out}");
        let w = writes(&s).await;
        assert!(w.contains(&format!("PUT page {A_PAGE}")), "{w:?}");
        assert!(!w.contains(&format!("PUT page {A_QA}")), "{w:?}");
    }
}
