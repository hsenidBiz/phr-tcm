//! The publish guard: which answers on the wiki a publish would remove.

use std::collections::BTreeMap;
use std::path::Path;

use v2_lib::ado::wiki_read::VersionedPage;
use v2_lib::skills::answers::guard::answers_removed;
use v2_lib::skills::workspace::publish_plan::{dry_run_json, plan_publish, Current};
use v2_lib::skills::workspace::{
    file_sha, new_registry, Input, PageRec, Registry, WikiBlock, ANALYSIS,
};

const PAGE: &str = include_str!("../fixtures/answers/questions-page.md");
const FILLED: &str = include_str!("../fixtures/answers/questions-page.filled.md");

const A_PAGE: &str = "/Feature/Test Analysis/Test analysis";
const A_QA: &str = "/Feature/Test Analysis/Questions and answers";

#[test]
fn answers_on_the_wiki_that_the_local_file_lacks_are_named() {
    assert_eq!(answers_removed(FILLED, PAGE), vec!["Q1", "Q4"]);
    assert_eq!(answers_removed(FILLED, FILLED), Vec::<String>::new());
    let q2_cleared = PAGE.replace("Answer: Yes, both.  \nEC3 only on weekdays.", "Answer:");
    assert_eq!(answers_removed(PAGE, &q2_cleared), vec!["Q2"]);
    // A question the local file no longer has at all counts as removed; a Closed one on the wiki never does.
    let no_q4 = format!("{}{}", &PAGE[..PAGE.find("### Q4.").unwrap()], &PAGE[PAGE.find("## Closed").unwrap()..]);
    assert_eq!(answers_removed(FILLED, &no_q4), vec!["Q1", "Q4"]);
    assert_eq!(answers_removed(PAGE, &PAGE.replace("Answer: Yes.\n", "Answer:\n")), Vec::<String>::new());
}

#[test]
fn crlf_on_either_side_makes_no_difference() {
    let crlf = FILLED.replace('\n', "\r\n");
    assert_eq!(answers_removed(&crlf, &PAGE.replace('\n', "\r\n")), vec!["Q1", "Q4"]);
    assert_eq!(answers_removed(&crlf, FILLED), Vec::<String>::new());
}

#[test]
fn a_reworded_local_answer_is_named() {
    let local = FILLED.replace("Answer: Half days count as 0.5.  \n", "Answer: Half days count as 1.  \n");
    assert_eq!(answers_removed(FILLED, &local), vec!["Q1"]);
}

#[test]
fn whitespace_and_line_endings_alone_are_not_a_change() {
    let local = FILLED.replace("Answer: Half days count as 0.5.  \n", "Answer: Half days count as 0.5.      \n").replace('\n', "\r\n");
    assert_eq!(answers_removed(FILLED, &local), Vec::<String>::new());
}

fn registry() -> Registry {
    let mut reg = new_registry(WikiBlock {
        organization: "https://dev.azure.com/org".into(),
        project: "HRM".into(),
        wiki: "HRM.wiki".into(),
        feature_path: "/Feature".into(),
        feature_id: 1234.into(),
    });
    reg.inputs.push(Input {
        kind: "requirement".into(),
        page: "/Feature/Requirement".into(),
        file: "requirement/requirement.md".into(),
        version: None,
        attachments: Vec::new(),
    });
    reg
}

fn put(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn vp(path: &str, content: &str) -> Option<VersionedPage> {
    Some(VersionedPage { path: path.into(), id: Some(5), content: content.into(), version: Some("e1".into()) })
}

fn workspace() -> (tempfile::TempDir, std::path::PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("feature");
    put(&p, "test-analysis/test-analysis.md", "# Analysis\n");
    put(&p, "test-analysis/questions-and-answers.md", PAGE);
    (t, p)
}

fn current(analysis: Option<VersionedPage>, qa: Option<VersionedPage>) -> Current {
    let mut pages = BTreeMap::new();
    pages.insert(A_PAGE.to_string(), analysis);
    pages.insert(A_QA.to_string(), qa);
    Current { pages, parent_exists: true, wiki_exists: true, task: None }
}

#[test]
fn the_publish_plan_names_them_on_the_questions_page_only() {
    let (_t, dir) = workspace();
    let mut reg = registry();
    let folder = dir.join("test-analysis");
    for (f, path) in [("test-analysis.md", A_PAGE), ("questions-and-answers.md", A_QA)] {
        reg.stages.analysis.pages.insert(
            f.to_string(),
            PageRec { path: path.into(), version: Some("e1".into()), sha: Some(file_sha(&folder.join(f)).unwrap()) },
        );
    }
    let cur = current(vp(A_PAGE, "# Analysis old\n"), vp(A_QA, FILLED));
    let p = plan_publish(&dir, &reg, &ANALYSIS, &cur).unwrap();
    assert_eq!(p.pages[0].answers_removed, Vec::<String>::new());
    assert_eq!(p.pages[1].answers_removed, vec!["Q1", "Q4"]);
    let dry = dry_run_json(&p, &[]);
    assert_eq!(dry["pages"][0]["answers_removed"], serde_json::json!([]));
    assert_eq!(dry["pages"][1]["answers_removed"], serde_json::json!(["Q1", "Q4"]));
}

#[test]
fn a_questions_page_not_on_the_wiki_names_none() {
    let (_t, dir) = workspace();
    let reg = registry();
    let p = plan_publish(&dir, &reg, &ANALYSIS, &current(None, None)).unwrap();
    assert!(p.pages.iter().all(|pg| pg.answers_removed.is_empty()));
    let dry = dry_run_json(&p, &[]);
    assert_eq!(dry["pages"][1]["answers_removed"], serde_json::json!([]));
}
