//! The draw entry points: a layout in, files in the workspace out.

use super::skill_draw_journeys::same_but_for_shapes;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use serde_json::json;
use v2_lib::skills::events::on_workspace_changed;

use crate::serial;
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
    assert!(v["width"].as_i64().unwrap() >= 1464);
    assert_eq!(v["height"].as_i64(), Some(700));
    assert!(v.get("fix").is_none());
    assert_eq!(read(&d, "test-analysis/journeys.json"), J_JSON);
    same_but_for_shapes(&read(&d, "test-analysis/journeys.svg"), J_SVG);
}

#[test]
fn journeys_from_the_workspace_file() {
    let d = ws();
    std::fs::create_dir_all(d.path().join("test-analysis")).unwrap();
    std::fs::write(d.path().join("test-analysis/journeys.json"), J_JSON).unwrap();
    let (status, _) = draw_journeys_in(d.path(), None);
    assert_eq!(status, 200);
    same_but_for_shapes(&read(&d, "test-analysis/journeys.svg"), J_SVG);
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
    assert_eq!(v["not_automated"], 0, "the map alone does not read the tags and notes for it");
    assert_eq!((v["width"].as_i64(), v["height"].as_i64()), (Some(1883), Some(542)));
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
    assert_eq!(v["not_automated"], 2);
    assert_eq!(read(&d, "test-design/test-cases.svg"), T_SVG);
    assert_eq!(read(&d, "test-design/test-design.md"), T_DESIGN);
    assert_eq!(read(&d, "test-design/test-cases.md"), T_CASES);
}

#[test]
fn an_old_design_file_without_a_module_draws_the_map_but_not_the_pages() {
    // R5: a file from before the update has no module and no feature
    let mut old: serde_json::Value = serde_json::from_str(T_JSON).unwrap();
    for k in ["module", "feature", "area", "area_slug"] {
        old.as_object_mut().unwrap().remove(k);
    }
    let old = old.to_string();
    let d = ws();
    let (s, v) = draw_test_design_in(d.path(), Some(&old), false);
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["test_cases"], 9);
    let d = ws();
    let (s, v) = draw_test_design_in(d.path(), Some(&old), true);
    assert_eq!(s, 400, "{v}");
    assert_eq!(v["errors"][0], "module is missing: the Module these test cases belong to");
    assert_eq!(v["errors"][1], "feature is missing: the Feature these test cases belong to");
    assert_eq!(v["fix"], FIX_EVERY);
    // nothing is written for a file the pages refuse
    assert!(!d.path().join("test-design").exists());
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
    let sentence = v["errors"][0].as_str().unwrap();
    assert_eq!(sentence, "The files could not be written. Settings → Logs has the details.");
    assert!(!sentence.contains(d.path().to_string_lossy().as_ref()));
    assert!(!sentence.contains(":\\") && !sentence.contains('/'), "{sentence}");
    assert!(v.get("written").is_none());
}

#[test]
fn a_part_way_failure_reports_what_landed_and_announces_it() {
    let _g = serial::skill_events();
    let d = ws();
    let name = d.path().file_name().unwrap().to_string_lossy().to_string();
    let heard = Arc::new(AtomicUsize::new(0));
    let (h, n) = (heard.clone(), name.clone());
    on_workspace_changed(move |f| {
        if f == n {
            h.fetch_add(1, Ordering::SeqCst);
        }
    });
    // A folder where test-design.md should go: that rename fails after the map landed.
    std::fs::create_dir_all(d.path().join("test-design/test-design.md")).unwrap();
    let (s, v) = draw_test_design_in(d.path(), Some(T_JSON), true);
    assert_eq!(s, 500, "{v}");
    assert_eq!(v["written"], json!(["test-design/test-cases.svg"]));
    assert_eq!(heard.load(Ordering::SeqCst), 1);
}

#[test]
fn invalid_utf8_in_the_file_is_a_400() {
    let d = ws();
    std::fs::create_dir_all(d.path().join("test-analysis")).unwrap();
    std::fs::write(d.path().join("test-analysis/journeys.json"), [0xff, 0xfe, 0x00, 0x41]).unwrap();
    let (s, v) = draw_journeys_in(d.path(), None);
    assert_eq!(s, 400);
    assert!(v["errors"][0].as_str().unwrap().contains("not text"), "{v}");
}

#[test]
fn the_workspace_change_is_announced_on_success_only() {
    let _g = serial::skill_events();
    let d = ws();
    let name = d.path().file_name().unwrap().to_string_lossy().to_string();
    let heard = Arc::new(AtomicUsize::new(0));
    let (h, n) = (heard.clone(), name);
    on_workspace_changed(move |f| {
        if f == n {
            h.fetch_add(1, Ordering::SeqCst);
        }
    });
    assert_eq!(draw_journeys_in(d.path(), Some("{}")).0, 400);
    assert_eq!(draw_test_design_in(d.path(), Some("{}"), false).0, 400);
    assert_eq!(heard.load(Ordering::SeqCst), 0);
    assert_eq!(draw_journeys_in(d.path(), Some(J_JSON)).0, 200);
    assert_eq!(heard.load(Ordering::SeqCst), 1);
    assert_eq!(draw_test_design_in(d.path(), Some(T_JSON), false).0, 200);
    assert_eq!(heard.load(Ordering::SeqCst), 2);
}

#[test]
fn inline_design_json_is_saved() {
    let d = ws();
    assert_eq!(draw_test_design_in(d.path(), Some(T_JSON), false).0, 200);
    assert_eq!(read(&d, "test-design/test-cases.json"), T_JSON);
}

#[test]
fn invalid_inline_json_leaves_an_existing_file_untouched() {
    let d = ws();
    std::fs::create_dir_all(d.path().join("test-analysis")).unwrap();
    std::fs::write(d.path().join("test-analysis/journeys.json"), J_JSON).unwrap();
    let (s, _) = draw_journeys_in(d.path(), Some(r#"{"nodes":[]}"#));
    assert_eq!(s, 400);
    assert_eq!(read(&d, "test-analysis/journeys.json"), J_JSON);
}

#[test]
fn journeys_warnings_add_the_fix_sentence() {
    let d = ws();
    let (s, v) = draw_journeys_in(d.path(), Some(include_str!("../fixtures/skills/journeys-routes.json")));
    assert_eq!(s, 200, "{v}");
    assert!(!v["warnings"].as_array().unwrap().is_empty());
    assert_eq!(v["fix"], FIX_EVERY);
}

#[test]
fn a_crlf_file_on_disk_draws_the_golden() {
    let d = ws();
    std::fs::create_dir_all(d.path().join("test-analysis")).unwrap();
    std::fs::write(d.path().join("test-analysis/journeys.json"), J_JSON.replace('\n', "\r\n")).unwrap();
    let (s, v) = draw_journeys_in(d.path(), None);
    assert_eq!(s, 200, "{v}");
    same_but_for_shapes(&read(&d, "test-analysis/journeys.svg"), J_SVG);
}

/// A junction at `link` to `target` (`mklink /J` needs no admin rights). Asserts it was made.
#[cfg(windows)]
pub(crate) fn junction(link: &std::path::Path, target: &std::path::Path) {
    let made = std::process::Command::new("cmd").arg("/C").arg("mklink").arg("/J").arg(link).arg(target).output().unwrap();
    assert!(made.status.success(), "mklink /J failed: {}", String::from_utf8_lossy(&made.stderr));
    assert!(std::fs::symlink_metadata(link).is_ok(), "the junction was not made");
}

#[cfg(windows)]
#[test]
fn a_stage_folder_that_is_a_junction_is_not_written_through_or_read() {
    for (stage, call) in [("test-analysis", 0), ("test-design", 1)] {
        let d = ws();
        let outside = tempfile::tempdir().unwrap();
        junction(&d.path().join(stage), outside.path());
        let (status, v) = if call == 0 {
            draw_journeys_in(d.path(), Some(J_JSON))
        } else {
            draw_test_design_in(d.path(), Some(T_JSON), true)
        };
        assert_eq!(status, 400, "{stage}: {v}");
        assert_eq!(v["errors"][0], "A workspace folder or file is a link, which is not followed.");
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0, "{stage}: nothing written through the link");

        // The layout is not read through it either.
        let layout = if call == 0 { "journeys.json" } else { "test-cases.json" };
        std::fs::write(outside.path().join(layout), if call == 0 { J_JSON } else { T_JSON }).unwrap();
        let (status, _) = if call == 0 { draw_journeys_in(d.path(), None) } else { draw_test_design_in(d.path(), None, false) };
        assert_eq!(status, 400, "{stage}");
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 1, "{stage}: still only the layout");
    }
}

#[cfg(windows)]
#[test]
fn a_layout_file_that_is_a_link_is_not_followed() {
    let d = ws();
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("test-analysis")).unwrap();
    std::fs::write(outside.path().join("elsewhere.json"), J_JSON).unwrap();
    if std::os::windows::fs::symlink_file(outside.path().join("elsewhere.json"), d.path().join("test-analysis/journeys.json")).is_ok() {
        let (status, _) = draw_journeys_in(d.path(), None);
        assert_eq!(status, 400);
        assert!(!d.path().join("test-analysis/journeys.svg").exists());
    }
}
