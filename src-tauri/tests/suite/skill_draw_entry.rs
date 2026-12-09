//! The draw entry points: a layout in, files in the workspace out.

use serde_json::json;
use v2_lib::skills::draw::{draw_journeys_in, draw_test_design_in, FIX_EVERY, MAX_LAYOUT_BYTES};

const J_JSON: &str = include_str!("../fixtures/skills/journeys-example.json");
const J_SVG: &str = include_str!("../fixtures/skills/journeys-example.svg");
const T_JSON: &str = include_str!("../fixtures/skills/test-cases-example.json");
const T_SVG: &str = include_str!("../fixtures/skills/test-cases-example.svg");
const T_DESIGN: &str = include_str!("../fixtures/skills/test-design-example.md");
const T_CASES: &str = include_str!("../fixtures/skills/test-cases-example.md");

fn ws() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn read(dir: &tempfile::TempDir, rel: &str) -> String {
    std::fs::read_to_string(dir.path().join(rel)).unwrap()
}

#[test]
fn journeys_inline_writes_json_and_svg() {
    let d = ws();
    let (status, v) = draw_journeys_in(d.path(), Some(J_JSON));
    assert_eq!(status, 200, "{v}");
    assert_eq!(v["written"], json!(["test-analysis/journeys.svg"]));
    assert_eq!((v["steps"].as_u64(), v["existing"].as_u64(), v["lines"].as_u64()), (Some(9), Some(1), Some(10)));
    assert_eq!((v["width"].as_i64(), v["height"].as_i64()), (Some(1464), Some(700)));
    assert!(v.get("fix").is_none());
    assert_eq!(read(&d, "test-analysis/journeys.json"), J_JSON);
    assert_eq!(read(&d, "test-analysis/journeys.svg"), J_SVG);
}

#[test]
fn journeys_from_the_workspace_file() {
    let d = ws();
    std::fs::create_dir_all(d.path().join("test-analysis")).unwrap();
    std::fs::write(d.path().join("test-analysis/journeys.json"), J_JSON).unwrap();
    let (status, _) = draw_journeys_in(d.path(), None);
    assert_eq!(status, 200);
    assert_eq!(read(&d, "test-analysis/journeys.svg"), J_SVG);
}

#[test]
fn journeys_invalid_json_writes_nothing() {
    let d = ws();
    let (status, v) = draw_journeys_in(d.path(), Some(r#"{"nodes":[]}"#));
    assert_eq!(status, 400);
    assert!(!v["errors"].as_array().unwrap().is_empty());
    assert_eq!(v["fix"], FIX_EVERY);
    assert!(!d.path().join("test-analysis/journeys.json").exists());
    assert!(!d.path().join("test-analysis/journeys.svg").exists());
    let (status, _) = draw_journeys_in(d.path(), Some("not json"));
    assert_eq!(status, 400);
}

#[test]
fn missing_file_sentences() {
    let d = ws();
    let (s, v) = draw_journeys_in(d.path(), None);
    assert_eq!(s, 400);
    assert_eq!(v["errors"][0], "No test-analysis/journeys.json in this workspace: write it first, or pass json.");
    let (s, v) = draw_test_design_in(d.path(), None, false);
    assert_eq!(s, 400);
    assert_eq!(v["errors"][0], "No test-design/test-cases.json in this workspace: write it first, or pass json.");
}

#[test]
fn test_design_without_pages_writes_only_the_map() {
    let d = ws();
    let (status, v) = draw_test_design_in(d.path(), Some(T_JSON), false);
    assert_eq!(status, 200, "{v}");
    assert_eq!(v["written"], json!(["test-design/test-cases.svg"]));
    assert_eq!(v["test_cases"], 9);
    assert_eq!((v["positive"].as_u64(), v["negative"].as_u64(), v["edge"].as_u64()), (Some(4), Some(2), Some(3)));
    assert_eq!(v["by_priority"], json!({"1": 1, "2": 4, "3": 4}));
    assert_eq!(v["with_ado"], 1);
    assert_eq!((v["width"].as_i64(), v["height"].as_i64()), (Some(1490), Some(542)));
    assert_eq!(read(&d, "test-design/test-cases.svg"), T_SVG);
    assert!(!d.path().join("test-design/test-design.md").exists());
    assert!(!d.path().join("test-design/test-cases.md").exists());
}

#[test]
fn test_design_with_pages_writes_all_three() {
    let d = ws();
    let (status, v) = draw_test_design_in(d.path(), Some(T_JSON), true);
    assert_eq!(status, 200, "{v}");
    assert_eq!(
        v["written"],
        json!(["test-design/test-cases.svg", "test-design/test-design.md", "test-design/test-cases.md"])
    );
    assert_eq!(read(&d, "test-design/test-cases.svg"), T_SVG);
    assert_eq!(read(&d, "test-design/test-design.md"), T_DESIGN);
    assert_eq!(read(&d, "test-design/test-cases.md"), T_CASES);
}

#[test]
fn warnings_add_the_fix_sentence() {
    let d = ws();
    let w = include_str!("../fixtures/skills/pages-warnings.json");
    let (status, v) = draw_test_design_in(d.path(), Some(w), true);
    assert_eq!(status, 200, "{v}");
    assert!(!v["warnings"].as_array().unwrap().is_empty());
    assert_eq!(v["fix"], FIX_EVERY);
}

#[test]
fn a_layout_over_the_cap_is_refused() {
    let d = ws();
    let big = " ".repeat(MAX_LAYOUT_BYTES + 1);
    for (s, v) in [draw_journeys_in(d.path(), Some(&big)), draw_test_design_in(d.path(), Some(&big), false)] {
        assert_eq!(s, 400);
        assert!(v["errors"][0].as_str().unwrap().contains("too large"), "{v}");
    }
    // and a file over the cap
    std::fs::create_dir_all(d.path().join("test-analysis")).unwrap();
    std::fs::write(d.path().join("test-analysis/journeys.json"), &big).unwrap();
    let (s, v) = draw_journeys_in(d.path(), None);
    assert_eq!(s, 400);
    assert!(v["errors"][0].as_str().unwrap().contains("too large"));
}

#[test]
fn a_write_failure_is_a_500_that_names_no_path() {
    let d = ws();
    // A file where the folder should be: create_dir_all fails on every OS.
    std::fs::write(d.path().join("test-analysis"), "x").unwrap();
    let (s, v) = draw_journeys_in(d.path(), Some(J_JSON));
    assert_eq!(s, 500);
    let text = v.to_string();
    assert!(!text.contains(d.path().to_string_lossy().as_ref()), "{text}");
}
