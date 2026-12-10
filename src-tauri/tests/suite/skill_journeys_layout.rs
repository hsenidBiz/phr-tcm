//! The journeys layout read for the screen: validated geometry, or a reason
//! sentence that names no path, and an error only for a workspace that cannot be opened.

use std::path::Path;

use v2_lib::skills::draw::MAX_LAYOUT_BYTES;
use v2_lib::skills::workspace::journeys_read::{
    journeys_in, LAYOUT_FAILED_CHECKS, LAYOUT_NOT_JSON, LAYOUT_NOT_TEXT, LAYOUT_TOO_LARGE, NO_LAYOUT,
};
use v2_lib::skills::workspace::OTHER_ORG;

use super::skill_upload::{two_cases, workspace};

const EXAMPLE: &str = include_str!("../fixtures/skills/journeys-example.json");

fn put(dir: &Path, rel: &str, bytes: &[u8]) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, bytes).unwrap();
}

fn ws(root: &Path) -> std::path::PathBuf {
    workspace(root, &two_cases())
}

#[test]
fn a_valid_layout_comes_back_as_geometry() {
    let root = tempfile::tempdir().unwrap();
    let dir = ws(root.path());
    put(&dir, "test-analysis/journeys.json", EXAMPLE.as_bytes());
    let got = journeys_in(root.path(), "org", "feature").unwrap();
    assert_eq!(got.geometry.unwrap().nodes.len(), 10);
    assert_eq!(got.reason, None);
    assert!(got.problems.is_empty());
}

#[test]
fn no_layout_is_a_reason_not_an_error() {
    let root = tempfile::tempdir().unwrap();
    ws(root.path());
    let got = journeys_in(root.path(), "org", "feature").unwrap();
    assert_eq!(got.geometry, None);
    assert_eq!(got.reason.as_deref(), Some(NO_LAYOUT));
    assert!(got.problems.is_empty());
}

#[test]
fn a_failed_check_carries_the_checks_own_sentences() {
    let root = tempfile::tempdir().unwrap();
    let dir = ws(root.path());
    put(&dir, "test-analysis/journeys.json", br#"{"nodes":[]}"#);
    let got = journeys_in(root.path(), "org", "feature").unwrap();
    assert_eq!(got.geometry, None);
    assert_eq!(got.reason.as_deref(), Some(LAYOUT_FAILED_CHECKS));
    assert_eq!(got.problems, vec!["no nodes".to_string()]);
}

#[test]
fn bad_json_and_oversized_and_binary_are_reasons() {
    let root = tempfile::tempdir().unwrap();
    let dir = ws(root.path());
    put(&dir, "test-analysis/journeys.json", b"{");
    let got = journeys_in(root.path(), "org", "feature").unwrap();
    assert_eq!(got.reason.as_deref(), Some(LAYOUT_NOT_JSON));
    assert_eq!(got.problems.len(), 1);
    assert_eq!(got.geometry, None);

    put(&dir, "test-analysis/journeys.json", &vec![b' '; MAX_LAYOUT_BYTES + 1]);
    let got = journeys_in(root.path(), "org", "feature").unwrap();
    assert_eq!(got.reason.as_deref(), Some(LAYOUT_TOO_LARGE));
    assert!(got.problems.is_empty());

    put(&dir, "test-analysis/journeys.json", &[0xff, 0xfe]);
    let got = journeys_in(root.path(), "org", "feature").unwrap();
    assert_eq!(got.reason.as_deref(), Some(LAYOUT_NOT_TEXT));
    assert!(got.problems.is_empty());
}

#[test]
fn another_org_or_a_bad_name_is_refused() {
    let root = tempfile::tempdir().unwrap();
    ws(root.path());
    assert_eq!(journeys_in(root.path(), "other", "feature").unwrap_err(), OTHER_ORG);
    assert!(journeys_in(root.path(), "org", "../x").is_err());
    assert!(journeys_in(root.path(), "org", "missing").is_err());
}

#[cfg(windows)]
#[test]
fn a_junctioned_analysis_folder_is_not_followed() {
    let root = tempfile::tempdir().unwrap();
    let dir = ws(root.path());
    let elsewhere = tempfile::tempdir().unwrap();
    put(elsewhere.path(), "journeys.json", EXAMPLE.as_bytes());
    super::skill_draw_entry::junction(&dir.join("test-analysis"), elsewhere.path());
    let err = journeys_in(root.path(), "org", "feature").unwrap_err();
    assert!(err.contains("link"), "{err}");
}

#[test]
fn no_sentence_names_a_path() {
    let root = tempfile::tempdir().unwrap();
    let dir = ws(root.path());
    let shown = root.path().display().to_string();
    let mut said: Vec<String> = Vec::new();
    let mut collect = |r: Result<v2_lib::skills::workspace::journeys_read::SkillJourneys, String>| match r {
        Ok(j) => {
            said.extend(j.reason);
            said.extend(j.problems);
        }
        Err(e) => said.push(e),
    };
    collect(journeys_in(root.path(), "org", "feature"));
    for body in [&br#"{"nodes":[]}"#[..], b"{", &[0xff, 0xfe], &vec![b' '; MAX_LAYOUT_BYTES + 1]] {
        put(&dir, "test-analysis/journeys.json", body);
        collect(journeys_in(root.path(), "org", "feature"));
    }
    collect(journeys_in(root.path(), "other", "feature"));
    collect(journeys_in(root.path(), "org", "../x"));
    collect(journeys_in(root.path(), "org", "missing"));
    assert!(said.len() >= 7);
    for s in &said {
        assert!(!s.contains(&shown) && !s.contains(":\\") && !s.contains("test-analysis"), "{s}");
    }
}
