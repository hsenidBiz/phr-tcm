//! The mind map drawn without its key, the key as items, and the read the Design tab uses.

use std::path::Path;

use serde_json::Value;
use v2_lib::skills::draw::mindmap::{check, draw_map, draw_map_keyless, key_items};
use v2_lib::skills::workspace::mindmap_read::{mindmap_in, CASES_FAILED_CHECKS, CASES_NOT_JSON, NO_CASES};

use super::skill_upload::{two_cases, workspace};

const EXAMPLE: &str = include_str!("../fixtures/skills/test-cases-example.json");
const GOLDEN_SVG: &str = include_str!("../fixtures/skills/test-cases-example.svg");
const WARN_JSON: &str = include_str!("../fixtures/skills/mindmap-warnings.json");
const WARN_SVG: &str = include_str!("../fixtures/skills/mindmap-warnings.svg");

fn spec(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn put(dir: &Path, rel: &str, bytes: &[u8]) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, bytes).unwrap();
}

const LEGEND: [&str; 8] = [
    "Functional layer",
    "Test scenario",
    "UAC for every test case after that branch",
    "Priority of the test case",
    "Kind of test case, written on its branch",
    "Not in ADO yet",
    "Test case ID in ADO",
    "Tag of the test case, to its right",
];

#[test]
fn keyless_has_no_legend_text() {
    let c = check(&spec(EXAMPLE), true).unwrap();
    let keyed = draw_map(&c);
    let bare = draw_map_keyless(&c);
    for s in LEGEND {
        assert!(keyed.svg.contains(s), "the keyed map should hold {s}");
        assert!(!bare.svg.contains(s), "the keyless map holds {s}");
    }
    let title = c.spec["title"].as_str().unwrap();
    assert!(bare.svg.contains(title));
    assert!(bare.height < keyed.height);
    assert_eq!(bare.width, keyed.width);
    assert!(bare.svg.contains(&format!("viewBox=\"0 0 {} {}\"", bare.width, bare.height)));
}

#[test]
fn keyless_starts_the_first_branch_below_the_subtitle() {
    // The subtitle sits at y 72: the legend's 72 pixels (168 - 96) come off the height.
    let c = check(&spec(EXAMPLE), true).unwrap();
    assert!(c.spec.get("subtitle").is_some());
    assert_eq!(draw_map(&c).height - draw_map_keyless(&c).height, 72);
    let mut no_sub = spec(EXAMPLE);
    no_sub.as_object_mut().unwrap().remove("subtitle");
    let c = check(&no_sub, true).unwrap();
    assert_eq!(draw_map(&c).height - draw_map_keyless(&c).height, 98);
}

#[test]
fn keyed_map_still_matches_golden() {
    assert_eq!(draw_map(&check(&spec(EXAMPLE), true).unwrap()).svg, GOLDEN_SVG);
    assert_eq!(draw_map(&check(&spec(EXAMPLE), false).unwrap()).svg, GOLDEN_SVG);
    assert_eq!(draw_map(&check(&spec(WARN_JSON), true).unwrap()).svg, WARN_SVG);
}

#[test]
fn key_items_in_order() {
    let items = key_items();
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Functional layer",
            "Test scenario",
            "UAC for every test case after that branch",
            "Priority of the test case",
            "Positive test case",
            "Negative test case",
            "Edge test case",
            "Not in ADO yet",
            "Test case ID in ADO",
            "Tag of the test case, to its right",
        ]
    );
    for i in &items {
        assert!(i.swatch.starts_with("<svg"), "{}", i.label);
        assert!(i.swatch.contains("viewBox=\"0 0 "), "{}", i.label);
        assert!(i.swatch.ends_with("</svg>"), "{}", i.label);
        assert!(i.swatch.contains("fill=\"#FFFFFF\""), "{} has no white ground", i.label);
    }
    let prio = &items[3].swatch;
    assert!(prio.contains(">P1<") && prio.contains(">P2<") && prio.contains(">P3<"));
}

fn ws(root: &Path) -> std::path::PathBuf {
    workspace(root, &two_cases())
}

#[test]
fn view_reads_workspace() {
    let root = tempfile::tempdir().unwrap();
    let dir = ws(root.path());
    put(&dir, "test-design/test-cases.json", EXAMPLE.as_bytes());
    let got = mindmap_in(root.path(), "org", "feature").unwrap();
    let svg = got.svg.unwrap();
    assert!(!svg.contains("Functional layer"));
    assert_eq!(got.key.len(), 10);
    assert_eq!(got.reason, None);
}

/// A map with no "To Be Automated" tags yet: the pages cannot be drawn, the map can.
fn map_only_json() -> String {
    fn strip(v: &mut Value) {
        match v {
            Value::Object(m) => {
                if let Some(Value::Array(tags)) = m.get_mut("tags") {
                    tags.retain(|t| t != "To Be Automated");
                }
                if let Some(Value::String(n)) = m.get_mut("note") {
                    if let Some(i) = n.find("Not automated.") {
                        n.truncate(i);
                    }
                }
                m.values_mut().for_each(strip);
            }
            Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let mut v = spec(EXAMPLE);
    strip(&mut v);
    v.to_string()
}

#[test]
fn view_draws_a_map_that_is_not_ready_for_pages() {
    let json = map_only_json();
    assert!(check(&spec(&json), true).is_err(), "the fixture should fail the pages check");
    assert!(check(&spec(&json), false).is_ok(), "the fixture should pass the map check");
    let root = tempfile::tempdir().unwrap();
    let dir = ws(root.path());
    put(&dir, "test-design/test-cases.json", json.as_bytes());
    let got = mindmap_in(root.path(), "org", "feature").unwrap();
    assert!(got.svg.is_some(), "{:?}", got.reason);
    assert_eq!(got.reason, None);
}

#[test]
fn view_reason_when_missing_or_invalid() {
    let root = tempfile::tempdir().unwrap();
    let dir = ws(root.path());
    let _ = std::fs::remove_file(dir.join("test-design/test-cases.json"));
    let mut said = Vec::new();
    let got = mindmap_in(root.path(), "org", "feature").unwrap();
    assert_eq!(got.reason.as_deref(), Some(NO_CASES));
    said.push(got);
    put(&dir, "test-design/test-cases.json", b"{");
    let got = mindmap_in(root.path(), "org", "feature").unwrap();
    assert_eq!(got.reason.as_deref(), Some(CASES_NOT_JSON));
    said.push(got);
    put(&dir, "test-design/test-cases.json", br#"{"nodes":[]}"#);
    let got = mindmap_in(root.path(), "org", "feature").unwrap();
    assert_eq!(got.reason.as_deref(), Some(CASES_FAILED_CHECKS));
    said.push(got);
    for g in said {
        assert_eq!(g.svg, None);
        assert!(g.key.is_empty());
        let r = g.reason.unwrap();
        assert!(!r.contains('\\') && !r.contains('/') && !r.contains(".json"), "{r}");
    }
}
