//! Mind map validation ported from mindkit.py. Expected messages were
//! confirmed by running `python -I -X utf8 mindkit.py` on the same specs.

use serde_json::{json, Value};
use v2_lib::skills::draw::mindmap::{Checked, check, draw_map, id_list, names_a_case, pages, CASES_PAGE, DESIGN_PAGE, MAP_FILE};

const EXAMPLE: &str = include_str!("../fixtures/skills/test-cases-example.json");

fn example() -> Value {
    serde_json::from_str(EXAMPLE).unwrap()
}

fn ids(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn errs(spec: &Value, pages: bool) -> Vec<String> {
    check(spec, pages).unwrap_err()
}

#[test]
fn fixture_has_no_carriage_returns() {
    assert!(!EXAMPLE.contains('\r'));
}

#[test]
fn example_is_valid_in_both_modes() {
    let ex = example();
    let a = check(&ex, false).unwrap();
    let b = check(&ex, true).unwrap();
    // mindkit.py on the example: 9 cases (4 positive, 2 negative, 3 edge),
    // priorities 1/4/4, no warnings in either mode.
    for c in [&a, &b] {
        assert_eq!(c.counts, [4, 2, 3]);
        assert_eq!(
            [c.by_priority[0].len(), c.by_priority[1].len(), c.by_priority[2].len()],
            [1, 4, 4]
        );
        assert_eq!(c.case_uacs.len(), 9);
        assert_eq!(c.derived.len(), 9);
        assert!(c.warnings.is_empty(), "{:?}", c.warnings);
        assert_eq!(c.max_depth, 2, "the example nests two levels");
    }
    assert_eq!(a.spec, ex, "the parsed file is untouched");
}

#[test]
fn names_a_case_finds_ids_and_ado_forms() {
    let i = ids(&["TC1", "TC12"]);
    assert_eq!(names_a_case("after TC1 passes", &i), Some("TC1".into()));
    assert_eq!(names_a_case("TC12x", &i), None);
    assert_eq!(names_a_case("see tc12.", &i), Some("tc12".into()));
    assert_eq!(names_a_case("#1234 done", &i), Some("#1234".into()));
    assert_eq!(names_a_case("#12", &i), None);
    assert_eq!(names_a_case("ADO 55", &i), Some("ADO 55".into()));
    assert_eq!(names_a_case("Test Case 3", &i), Some("Test Case 3".into()));
    assert_eq!(names_a_case("x-TC1", &i), None);
    assert_eq!(names_a_case("TC1-b", &i), None, "a hyphen after also blocks");
    assert_eq!(names_a_case("a_TC1", &i), None);
    assert_eq!(names_a_case("TC1", &i), Some("TC1".into()), "whole text");
    assert_eq!(names_a_case("", &i), None);
    assert_eq!(names_a_case("nothing here", &i), None);
    // an id that is a prefix of another: the longer wins when it fits
    assert_eq!(names_a_case("TC12 first", &i), Some("TC12".into()));
    // the second hit is found when the first fails its lookahead
    assert_eq!(names_a_case("TC12x then TC1", &i), Some("TC1".into()));
    // multi-byte text around a match
    assert_eq!(names_a_case("é TC1 é", &i), Some("TC1".into()));
    // a combining mark is not a word char (Python \w), a letter is
    assert_eq!(names_a_case("TC1\u{93e}", &ids(&["TC1"])), Some("TC1".into()));
    assert_eq!(names_a_case("TC1é", &ids(&["TC1"])), None);
}

#[test]
fn errors_match_mindkit() {
    // bad.json of the reference run: one topic with children and cases,
    // priority 4, tag "smoke", an unlisted technique, no id, and more.
    let spec = json!({
        "root": "R",
        "techniques": [{"name": "EP"}, {"name": "BVA", "gives": "g"}],
        "topics": [
            {"label": "L1", "uac": ["U1"],
             "children": [{"label": "S1", "cases": [
                 {"id": "A1", "type": "positive", "title": "t", "priority": 1,
                  "technique": "EP", "uac": ["U2"]}]}],
             "cases": [
                 {"type": "weird", "priority": 4, "tags": ["smoke", "regression", "smoke"],
                  "technique": "Nope", "title": "", "steps": [{"do": "x"}]},
                 {"id": "A1", "type": "edge", "title": "dup", "priority": true,
                  "technique": "EP", "scenario": "s", "steps": [{"do": "a", "expect": "b"}]}],
             "design": [{"technique": "EP", "how": "h"},
                        {"technique": "BVA", "how": "h", "why": "w"}]},
            {"label": "Empty"},
            {"uac": ["U3"], "children": [{"label": "S2",
                "cases": [{"id": "B1", "type": "edge", "title": "t", "priority": 2,
                           "technique": "BVA", "uac": ["U9"]}],
                "design": [{"technique": "BVA", "how": "h", "why": "w"},
                           {"technique": "EP", "how": "h", "why": "w"}]}]}
        ]
    });
    // `python -I -X utf8 mindkit.py bad.json o.svg` (2 arguments)
    assert_eq!(
        errs(&spec, false),
        vec![
            "R > L1: give children or cases, not both",
            "R > L1: a test case has no id",
            "None: type must be positive, negative or edge",
            "None: no title",
            "None: priority must be 1, 2 or 3",
            "None: the tag 'smoke' goes only on a positive test case",
            "None: a test case with the tag 'smoke' has the tag 'functional' too",
            "None: technique 'Nope' is not in the techniques list",
            "test case id used twice: A1",
            "A1: priority must be 1, 2 or 3",
            "R > Empty: no test cases",
            "a middle node under R has no label",
        ]
    );
    // `python -I -X utf8 mindkit.py bad.json o.svg o.md o.cases.md` (4 arguments)
    assert_eq!(
        errs(&spec, true),
        vec![
            "R > L1: give children or cases, not both",
            "R > L1 > S1: design needs how and why for the technique 'EP'",
            "A1: give it the tag 'To Be Automated', or end its note with 'Not automated.' and the reason",
            "A1: no test scenario",
            "A1: no steps",
            "R > L1: design needs how and why for the technique 'Nope'",
            "R > L1: design needs how and why for the technique 'EP'",
            "R > L1: a test case has no id",
            "None: type must be positive, negative or edge",
            "None: no title",
            "None: priority must be 1, 2 or 3",
            "None: the tag 'smoke' goes only on a positive test case",
            "None: a test case with the tag 'smoke' has the tag 'functional' too",
            "None: give it the tag 'To Be Automated', or end its note with 'Not automated.' and the reason",
            "None: technique 'Nope' is not in the techniques list",
            "None: no test scenario",
            "None: step 1 needs an action and an expected result",
            "test case id used twice: A1",
            "A1: priority must be 1, 2 or 3",
            "A1: give it the tag 'To Be Automated', or end its note with 'Not automated.' and the reason",
            "R > Empty: no test cases",
            "a middle node under R has no label",
            "B1: give it the tag 'To Be Automated', or end its note with 'Not automated.' and the reason",
            "B1: no test scenario",
            "B1: no steps",
            "technique 'EP' has no explanation in gives",
            "module is missing: the Module these test cases belong to",
            "feature is missing: the Feature these test cases belong to",
            "feature_slug is missing, or is not lower case words joined with hyphens, such as document-upload",
        ]
    );
}

#[test]
fn slug_rule_only_in_pages_mode() {
    let mut ex = example();
    ex["feature_slug"] = json!("Bad Slug");
    assert!(check(&ex, false).is_ok());
    let e = errs(&ex, true);
    assert_eq!(
        e,
        vec!["feature_slug is missing, or is not lower case words joined with hyphens, such as document-upload"]
    );
    for ok in ["a", "document-upload", "a1-b2-c3"] {
        ex["feature_slug"] = json!(ok);
        assert!(check(&ex, true).is_ok(), "{ok}");
    }
    for bad in ["", "-a", "a-", "a--b", "A", "a_b"] {
        ex["feature_slug"] = json!(bad);
        assert!(check(&ex, true).is_err(), "{bad:?}");
    }
    // Python's `$` accepts one trailing newline
    ex["feature_slug"] = json!("abc\n");
    assert!(check(&ex, true).is_ok());
    ex.as_object_mut().unwrap().remove("feature_slug");
    assert!(check(&ex, true).is_err());
}

fn small(uacs: Value, common: Value, pre: Value, design: Value) -> Value {
    json!({
        "root": "R", "uacs": uacs, "common_preconditions": common,
        "techniques": [{"name": "EP", "gives": "g"}, {"name": "BVA", "gives": "g"}],
        "module": "M", "feature": "F", "feature_slug": "f",
        "topics": [{"label": "L", "uac": ["UAC 1"], "children": [{"label": "S",
            "design": design,
            "cases": [{"id": "TC1", "type": "positive", "title": "Verify t", "priority": 1,
                       "tags": ["functional", "smoke", "regression", "To Be Automated"],
                       "technique": "EP", "scenario": "s", "preconditions": pre,
                       "steps": [{"do": "a", "expect": "It should b"}]}]}]}]
    })
}

#[test]
fn warnings_in_mindkit_order() {
    // Expected list from `mindkit.py` run on the same spec, 4 arguments.
    let pre = json!(["p1","p2","p3","p4","p5","p6","p7","needs TC1 first"]);
    let spec = small(
        json!(["UAC 1", "UAC 9", "UAC 0"]),
        json!(["after test case 7", "fine"]),
        pre,
        json!([{"technique": "EP", "how": "h", "why": "w"}, {"technique": "BVA", "how": "h", "why": "w"}]),
    );
    let c = check(&spec, true).unwrap();
    assert_eq!(
        c.warnings,
        vec![
            "R > L > S: design names 'BVA' and no test case here uses it",
            "UAC 9 has no test case",
            "UAC 0 has no test case",
            "a common precondition names a test case (test case 7): say what must be true instead",
            "TC1: 8 preconditions of its own. Check each is needed, or split the case",
            "TC1: a precondition names a test case (TC1): say what must be true instead",
        ]
    );
    // without pages the design warning does not arise
    let c = check(&spec, false).unwrap();
    assert_eq!(c.warnings[0], "UAC 9 has no test case");
}

#[test]
fn uac_not_in_list_warning_is_sorted() {
    let mut spec = small(json!(["UAC 1"]), json!([]), json!([]), json!([]));
    spec["topics"][0]["children"][0]["cases"][0]["uac"] = json!(["UAC b", "UAC a"]);
    let c = check(&spec, false).unwrap();
    assert_eq!(
        c.warnings,
        vec![
            "UAC a is on the map and is not in the uacs list",
            "UAC b is on the map and is not in the uacs list",
        ]
    );
    assert_eq!(
        c.case_uacs,
        vec![("TC1".to_string(), vec!["UAC 1".to_string(), "UAC b".to_string(), "UAC a".to_string()])]
    );
}

#[test]
fn design_and_derived_follow_the_nodes() {
    let c = check(&example(), true).unwrap();
    assert!(!c.derived.is_empty());
    for (tech, idx, _scenario, id) in &c.derived {
        let d = c.design.get(*idx).unwrap_or_else(|| panic!("{id}: no design for scenario {idx}"));
        assert!(
            d.iter().any(|(t, how, why)| t == tech && !how.is_empty() && !why.is_empty()),
            "{id}: no design entry for {tech}"
        );
    }
}

#[test]
fn uac_references_are_capped() {
    // 400 UACs on one topic x 400 cases = 160,000 references: refused, once.
    let uacs: Vec<String> = (0..400).map(|i| format!("U{i}")).collect();
    let cases: Vec<Value> = (0..400)
        .map(|i| json!({"id": format!("TC{i}"), "type": "positive", "title": "t", "priority": 1, "technique": "EP"}))
        .collect();
    let spec = json!({"root": "R", "techniques": [{"name": "EP"}],
        "topics": [{"label": "L", "uac": uacs, "cases": cases}]});
    assert_eq!(
        errs(&spec, false),
        vec!["the map gives more than 100000 UAC references or 2 MB of UAC text in all; split it into smaller maps"]
    );
    // 250 cases x 400 = 100,000 exactly is allowed
    let mut ok = spec.clone();
    if let Some(a) = ok["topics"][0]["cases"].as_array_mut() {
        a.truncate(250);
    }
    assert!(check(&ok, false).is_ok());
}

#[test]
fn non_list_preconditions_are_an_error() {
    let spec = small(json!(["UAC 1"]), json!([]), json!("one string"), json!([]));
    assert_eq!(errs(&spec, false), vec!["TC1: preconditions must be a list"]);
    let spec = small(json!(["UAC 1"]), json!([]), json!(0), json!([]));
    assert!(check(&spec, false).is_ok(), "falsy counts as none, as in Python");
}

fn nest(depth: usize) -> Value {
    let mut node = json!({"label": "leaf", "cases": [{"id": "TC1", "type": "positive", "title": "t",
        "priority": 1, "technique": "EP", "uac": ["U"]}]});
    for _ in 0..depth {
        node = json!({"label": "n", "children": [node]});
    }
    node
}

#[test]
fn deep_nesting_is_refused_without_overflow() {
    let base = |t: Value| json!({"root": "R", "techniques": [{"name": "EP"}], "topics": [t]});
    // nest(n) is n wrappers around the leaf: n + 1 levels
    assert!(check(&base(nest(31)), false).is_ok(), "32 levels are allowed");
    assert_eq!(check(&base(nest(31)), false).unwrap().max_depth, 32);
    for depth in [32, 40, 200] {
        let e = errs(&base(nest(depth)), false);
        assert_eq!(e, vec!["topics nest deeper than 32 levels"], "depth {depth}");
    }
}

#[test]
fn odd_shapes_give_messages_not_panics() {
    for spec in [
        json!(null), json!([]), json!("x"), json!(5), json!({}),
        json!({"topics": 5, "techniques": 5, "uacs": 5, "common_preconditions": "x"}),
        json!({"topics": [1, null, "x", []], "techniques": [1, null]}),
        json!({"topics": [{"label": 5, "uac": "abc", "children": {}, "cases": "x", "design": 3}],
               "techniques": [{"name": 1}]}),
        json!({"topics": [{"label": "L", "cases": [null, 7,
            {"id": 5, "type": [], "title": 1e308, "priority": 1e308, "tags": "x",
             "technique": {}, "uac": [1, null], "steps": "x", "preconditions": 4}]}],
               "techniques": [{"name": "EP", "gives": 1}], "feature_slug": []}),
        json!({"topics": [{"label": "L", "cases": [{"id": "A", "type": "edge", "title": "t",
            "priority": 18446744073709551615u64, "technique": "EP", "uac": ["U"]}]}],
               "techniques": [{"name": "EP"}]}),
    ] {
        for pages in [false, true] {
            let _ = check(&spec, pages);
        }
    }
    let huge = json!({"topics": [{"label": "L", "cases": [{"id": "A", "type": "edge", "title": "t",
        "priority": 1e308, "technique": "EP", "uac": ["U"]}]}], "techniques": [{"name": "EP"}]});
    assert_eq!(errs(&huge, false), vec!["A: priority must be 1, 2 or 3"]);
}

// ---- the drawing (Task 7): byte-equal to mindkit.py's SVG ----

const GOLDEN_SVG: &str = include_str!("../fixtures/skills/test-cases-example.svg");
const GOLDEN_OUT: &str = include_str!("../fixtures/skills/test-cases-example.out.txt");
const WARN_JSON: &str = include_str!("../fixtures/skills/mindmap-warnings.json");
const WARN_SVG: &str = include_str!("../fixtures/skills/mindmap-warnings.svg");
const WARN_OUT: &str = include_str!("../fixtures/skills/mindmap-warnings.out.txt");
const GOLDEN_DESIGN_PAGE: &str = include_str!("../fixtures/skills/test-design-example.md");
const GOLDEN_CASES_PAGE: &str = include_str!("../fixtures/skills/test-cases-example.md");
// page warnings, conflicts, a table with pipes and newlines, change history
const PW_JSON: &str = include_str!("../fixtures/skills/pages-warnings.json");
const PW_DESIGN: &str = include_str!("../fixtures/skills/pages-warnings.design.md");
const PW_CASES: &str = include_str!("../fixtures/skills/pages-warnings.cases.md");
const PW_SVG: &str = include_str!("../fixtures/skills/pages-warnings.svg");
const PW_OUT: &str = include_str!("../fixtures/skills/pages-warnings.out.txt");
// deviations listed, no subtitle, no change history
const PD_JSON: &str = include_str!("../fixtures/skills/pages-deviations.json");
const PD_DESIGN: &str = include_str!("../fixtures/skills/pages-deviations.design.md");
const PD_CASES: &str = include_str!("../fixtures/skills/pages-deviations.cases.md");
const PD_SVG: &str = include_str!("../fixtures/skills/pages-deviations.svg");
const PD_OUT: &str = include_str!("../fixtures/skills/pages-deviations.out.txt");

/// What the script printed: (total, with_ado, width, height, warnings).
fn script_numbers(out: &str) -> (usize, usize, i64, i64, Vec<String>) {
    let written = out
        .lines()
        .find(|l| l.starts_with("written ") && l.contains(".svg:"))
        .expect("the script's summary line");
    let total = written.split(": ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    let ado = written
        .split(", ")
        .find(|p| p.ends_with("with an ADO ID"))
        .unwrap()
        .split(' ')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let size = written.rsplit(", ").next().unwrap();
    let (w, h) = size.split_once('x').unwrap();
    let warnings = out
        .lines()
        .skip_while(|l| !l.starts_with("WARNINGS"))
        .skip(1)
        .filter_map(|l| l.strip_prefix("  - "))
        .map(str::to_string)
        .collect();
    (total, ado, w.parse().unwrap(), h.parse().unwrap(), warnings)
}

#[test]
fn goldens_have_no_carriage_returns() {
    for g in [GOLDEN_SVG, GOLDEN_OUT, WARN_JSON, WARN_SVG, WARN_OUT, GOLDEN_DESIGN_PAGE, GOLDEN_CASES_PAGE,
        PW_JSON, PW_DESIGN, PW_CASES, PW_SVG, PW_OUT, PD_JSON, PD_DESIGN, PD_CASES, PD_SVG, PD_OUT] {
        assert!(!g.contains('\r'));
    }
}

#[test]
fn svg_matches_golden() {
    let ex = example();
    let drawn = draw_map(&check(&ex, true).unwrap());
    assert_eq!(drawn.svg, GOLDEN_SVG);
    // pages mode only adds checks: the map is the same without it
    assert_eq!(draw_map(&check(&ex, false).unwrap()).svg, GOLDEN_SVG);
}

#[test]
fn counts_match_script_output() {
    for (spec, out) in [(EXAMPLE, GOLDEN_OUT), (WARN_JSON, WARN_OUT)] {
        let spec: Value = serde_json::from_str(spec).unwrap();
        let checked = check(&spec, true).unwrap();
        let drawn = draw_map(&checked);
        let (total, ado, w, h, warnings) = script_numbers(out);
        assert_eq!(drawn.total, total);
        assert_eq!(drawn.with_ado, ado);
        assert_eq!((drawn.width, drawn.height), (w, h));
        assert_warning_lists(&checked, &drawn.warnings, &warnings);
    }
}

/// The script's warning bullets are the check's, then the drawing's, then the
/// pages': compared by position, never by wording.
fn assert_warning_lists(checked: &Checked, drawn: &[String], theirs: &[String]) {
    let mut ours = checked.warnings.clone();
    ours.extend(drawn.iter().cloned());
    let page = pages(checked).warnings;
    assert_eq!(theirs.len(), ours.len() + page.len(), "{theirs:?}");
    assert_eq!(theirs[..ours.len()], ours[..]);
    assert_eq!(theirs[ours.len()..], page[..]);
}

#[test]
fn warnings_fixture_matches_and_has_warnings() {
    let spec: Value = serde_json::from_str(WARN_JSON).unwrap();
    let checked = check(&spec, true).unwrap();
    let drawn = draw_map(&checked);
    assert_eq!(drawn.svg, WARN_SVG);
    assert_eq!(drawn.warnings.len(), 4, "{:?}", drawn.warnings);
    assert_eq!(drawn.with_ado, 3);
    let (_, _, _, _, all) = script_numbers(WARN_OUT);
    // 31 from the check (23 are v2's: each case's title and 'should', and no smoke),
    // 4 from the drawing, none from the pages: 35 bullets
    assert_eq!(checked.warnings.len(), 31, "{:?}", checked.warnings);
    assert_eq!(all.len(), 35);
    assert!(checked.warnings.iter().any(|w| w == "TC01: the title does not start with 'Verify'"));
    assert!(checked.warnings.iter().any(|w| w == "TC01: no 'should' in the expected result of steps 1, 2"));
    assert!(checked.warnings.iter().any(|w| w.starts_with("no test case has the tag 'smoke'")));
    assert_eq!(all.len(), checked.warnings.len() + drawn.warnings.len());
    assert!(pages(&checked).warnings.is_empty());
    assert_warning_lists(&checked, &drawn.warnings, &all);
}

#[test]
fn drawing_never_panics_on_odd_checked_files() {
    // A file that passes check but has odd values: numbers as labels and
    // titles, a falsy ado, a priority given as a plain int (floats fail the check).
    let spec = json!({
        "root": 5,
        "title": null,
        "module": "M", "feature": "F",
        "techniques": [{"name": "T", "gives": "g"}],
        "feature_slug": "x",
        "uacs": ["a"],
        "topics": [{
            "label": 7, "uac": ["a"],
            "design": [{"technique": "T", "how": "h", "why": "w"}],
            "cases": [{"id": "C1", "type": "edge", "priority": 3, "title": 42, "tags": ["To Be Automated"],
                       "technique": "T", "ado": 0, "scenario": "s",
                       "steps": [{"do": "a", "expect": "b"}]}]
        }]
    });
    let checked = check(&spec, true).unwrap();
    let drawn = draw_map(&checked);
    assert!(drawn.svg.starts_with("<svg "));
    assert!(drawn.svg.ends_with("</svg>"));
    assert!(drawn.svg.contains(">None</text>"), "a null title prints as Python's str(None)");
    assert_eq!(drawn.with_ado, 0);
}

#[test]
fn deepest_allowed_nesting_draws() {
    // 32 levels is what check allows; the canvas width is fixed by that.
    let mut node = json!({
        "label": "leaf", "uac": ["a"],
        "design": [{"technique": "T", "how": "h", "why": "w"}],
        "cases": [{"id": "C1", "type": "positive", "priority": 1, "title": "t", "technique": "T",
                   "note": "Not automated. Nothing to drive.",
                   "scenario": "s", "steps": [{"do": "a", "expect": "b"}]}]
    });
    for i in 0..31 {
        node = json!({"label": format!("n{i}"), "children": [node]});
    }
    let spec = json!({"module": "M", "feature": "F", "techniques": [{"name": "T", "gives": "g"}],
                      "feature_slug": "x", "uacs": ["a"], "topics": [node]});
    let drawn = draw_map(&check(&spec, true).unwrap());
    assert_eq!(drawn.total, 1);
    // mindkit.py: no tags to the right of the box, so only LEAF_W (560) counts
    assert_eq!(drawn.width, 11180);
    // one tag, "To Be Automated": 12 + (15 * 5.5 + 14) + 5 - 5 = 108.5 wider, and 11288.5 rounds to even
    let mut tagged = spec.clone();
    let mut at = &mut tagged["topics"][0];
    while at.get("children").is_some() {
        at = &mut at["children"][0];
    }
    at["cases"][0].as_object_mut().unwrap().remove("note");
    at["cases"][0]["tags"] = json!(["To Be Automated"]);
    assert_eq!(draw_map(&check(&tagged, true).unwrap()).width, 11288);
}

// ---- the two pages (Task 8): byte-equal to mindkit.py's markdown ----

#[test]
fn pages_match_golden() {
    let p = pages(&check(&example(), true).unwrap());
    assert_eq!(p.design_md, GOLDEN_DESIGN_PAGE);
    assert_eq!(p.cases_md, GOLDEN_CASES_PAGE);
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    assert_eq!((MAP_FILE, DESIGN_PAGE, CASES_PAGE), ("test-cases.svg", "test-design.md", "test-cases.md"));
}

#[test]
fn pages_with_warnings_conflicts_and_pipes_match_golden() {
    for (json, design, cases, svg, out, n_page) in [
        (PW_JSON, PW_DESIGN, PW_CASES, PW_SVG, PW_OUT, 4),
        (PD_JSON, PD_DESIGN, PD_CASES, PD_SVG, PD_OUT, 0),
    ] {
        let spec: Value = serde_json::from_str(json).unwrap();
        let checked = check(&spec, true).unwrap();
        let p = pages(&checked);
        assert_eq!(p.design_md, design);
        assert_eq!(p.cases_md, cases);
        assert_eq!(p.warnings.len(), n_page, "{:?}", p.warnings);
        let drawn = draw_map(&checked);
        assert_eq!(drawn.svg, svg);
        let (total, ado, w, h, theirs) = script_numbers(out);
        assert_eq!((drawn.total, drawn.with_ado, drawn.width, drawn.height), (total, ado, w, h));
        assert_warning_lists(&checked, &drawn.warnings, &theirs);
    }
}

#[test]
fn id_list_joins_runs() {
    assert_eq!(id_list(&ids(&["TC23", "TC24", "TC25", "TC27", "TC28"])), "TC23 to TC25, TC27, TC28");
    assert_eq!(id_list(&ids(&["TC1", "TC2"])), "TC1, TC2");
    assert_eq!(id_list(&[]), "");
    assert_eq!(id_list(&ids(&["TC1"])), "TC1");
    // another prefix, a name with no number, a number out of order, a repeat
    assert_eq!(id_list(&ids(&["A1", "B2", "B3", "x", "x", "TC5", "TC4"])), "A1, B2, B3, x, x, TC5, TC4");
    assert_eq!(id_list(&ids(&["TC9", "TC10", "TC11"])), "TC9 to TC11");
    // a number too large for any integer is a run of its own
    assert_eq!(
        id_list(&ids(&["T99999999999999999999999", "T100000000000000000000000"])),
        "T99999999999999999999999, T100000000000000000000000"
    );
}

#[test]
fn conflict_notes_listed() {
    let mut spec = example();
    spec["topics"][0]["children"][0]["cases"][0]["note"] = json!("Conflict. The solution says 5 MB.");
    let p = pages(&check(&spec, true).unwrap());
    let at = p.cases_md.find("## Conflicts between the sources").expect("the section");
    assert!(p.cases_md[at..].contains("| TC01 | The solution says 5 MB. |\n"), "{}", &p.cases_md[at..]);
    assert!(p.cases_md.contains("Note: Conflict. The solution says 5 MB.\n"));
}

#[test]
fn cases_heading_drops_trailing_colons_and_spaces() {
    for (root, head) in [("", "# Test cases"), ("X", "# Test cases: X"), ("Up: : ", "# Test cases: Up")] {
        let mut spec = example();
        spec["root"] = json!(root);
        let p = pages(&check(&spec, true).unwrap());
        assert_eq!(p.cases_md.lines().next().unwrap(), head);
    }
}

#[test]
fn pages_never_panic_on_odd_checked_files() {
    let mut spec = example();
    spec["documents"] = json!("not a list");
    spec["sources"] = json!(7);
    spec["changes"] = json!({"a": 1});
    spec["deviations"] = json!(5);
    spec["topics"][0]["children"][0]["cases"][0]["refs"] = json!("ab");
    spec["topics"][0]["children"][0]["cases"][0]["note"] = json!(12);
    spec["title"] = json!(null);
    spec["subtitle"] = json!(3);
    let p = pages(&check(&spec, true).unwrap());
    assert!(p.design_md.starts_with("# None\n\n3\n"));
    assert!(p.cases_md.contains("- Sources: a, b.\n"));
    assert!(p.cases_md.contains("Note: 12\n"));
    assert_eq!(
        p.warnings,
        vec![
            "no documents list: the sources of the run and their versions are not on the design page",
            "no sources list: the test cases page does not say which sources the run used",
        ]
    );
    // pages written for a file checked without the page rules
    let loose = json!({"topics": [{"label": "L", "uac": ["a"], "cases": [{"id": "C1", "type": "edge",
        "priority": 3, "title": "t", "technique": "T"}]}], "techniques": [{"name": "T"}]});
    let p = pages(&check(&loose, false).unwrap());
    assert!(p.cases_md.contains("\n### C1. L | t\n"));
    assert_eq!(p.warnings, [
        "no documents list: the sources of the run and their versions are not on the design page",
        "no sources list: the test cases page does not say which sources the run used",
    ]);
}

#[test]
fn repeated_technique_names_are_refused_once_each() {
    let mut spec = example();
    let techs = spec["techniques"].as_array_mut().unwrap();
    let first = techs[0].clone();
    for _ in 0..3 {
        techs.push(first.clone());
    }
    let second = techs[1].clone();
    techs.push(second);
    assert_eq!(
        errs(&spec, true),
        vec![
            "technique 'Equivalence partitioning' is listed twice",
            "technique 'Boundary value analysis' is listed twice",
        ]
    );
}

#[test]
fn uac_text_is_capped_in_bytes() {
    // one 25 KB UAC inherited by 100 cases = 2.5 MB of text, 100 references
    let big = "u".repeat(25_000);
    let cases: Vec<Value> = (0..100)
        .map(|i| json!({"id": format!("TC{i}"), "type": "positive", "title": "t", "priority": 1, "technique": "EP"}))
        .collect();
    let spec = json!({"root": "R", "techniques": [{"name": "EP"}],
        "topics": [{"label": "L", "uac": [big], "cases": cases}]});
    assert_eq!(
        errs(&spec, false),
        vec!["the map gives more than 100000 UAC references or 2 MB of UAC text in all; split it into smaller maps"]
    );
    let mut ok = spec.clone();
    if let Some(a) = ok["topics"][0]["cases"].as_array_mut() {
        a.truncate(80);
    }
    assert!(check(&ok, false).is_ok());
}

#[test]
fn empty_priority_and_tag_rows_say_none() {
    let mut spec = example();
    // no priority 1 case and no `regression` tag anywhere
    let mut cases = 0;
    for t in spec["topics"].as_array_mut().unwrap() {
        for n in t["children"].as_array_mut().unwrap() {
            for c in n["cases"].as_array_mut().unwrap() {
                cases += 1;
                if c["priority"] == json!(1) {
                    c["priority"] = json!(2);
                }
                if let Some(tags) = c.get_mut("tags") {
                    tags.as_array_mut().unwrap().retain(|t| t == "To Be Automated");
                }
            }
        }
    }
    assert_eq!(cases, 9);
    let md = pages(&check(&spec, true).unwrap()).design_md;
    assert!(md.contains("| Priority 1 | None | 0 |\n"), "{md}");
    assert!(md.contains("| `regression` | None | 0 |\n"), "{md}");
    assert!(md.contains("| `smoke` | None | 0 |\n"), "{md}");
    assert!(md.contains("| `functional` | None | 0 |\n"), "{md}");
}

// ---- mindkit v2: tags, not automated, names, traceability ----

fn v2_case(i: u32, patch: Value) -> Value {
    let mut c = json!({"id": format!("TC{i}"), "type": "positive", "title": "Verify t", "priority": 1,
        "technique": "EP", "scenario": "s", "tags": ["To Be Automated"],
        "steps": [{"do": "a", "expect": "It should b"}]});
    for (k, v) in patch.as_object().unwrap() {
        c[k] = v.clone();
    }
    c
}

/// A small file that passes in both modes, with `cases` in its one scenario.
fn v2_spec(cases: Vec<Value>, top: Value) -> Value {
    let mut s = json!({"root": "R", "module": "M", "feature": "F", "feature_slug": "f",
        "techniques": [{"name": "EP", "gives": "g"}],
        "topics": [{"label": "L", "uac": ["UAC 1"], "children": [{"label": "S",
            "design": [{"technique": "EP", "how": "h", "why": "w"}], "cases": cases}]}]});
    for (k, v) in top.as_object().unwrap() {
        s[k] = v.clone();
    }
    s
}

#[test]
fn v2_errors_match_mindkit() {
    // `python -I -X utf8 mindkit.py errA.json o.svg o.md o.cases.md`, with the module left out
    let cases = vec![
        v2_case(1, json!({"tags": ["x"]})),
        v2_case(2, json!({"type": "negative", "tags": ["smoke", "To Be Automated"]})),
        v2_case(3, json!({"note": "Not automated. r"})),
        v2_case(4, json!({"tags": []})),
        v2_case(5, json!({"tags": [], "note": "Not automated.   "})),
        v2_case(6, json!({"tags": ["smoke", "functional", "To Be Automated"]})),
    ];
    let mut spec = v2_spec(cases, json!({}));
    spec.as_object_mut().unwrap().remove("module");
    assert_eq!(
        errs(&spec, true),
        vec![
            "TC1: tag 'x' is not known. tags holds only 'functional', 'smoke', 'regression', 'To Be Automated', spelled exactly so",
            "TC1: give it the tag 'To Be Automated', or end its note with 'Not automated.' and the reason",
            "TC2: the tag 'smoke' goes only on a positive test case",
            "TC2: a test case with the tag 'smoke' has the tag 'functional' too",
            "TC2: a test case with the tag 'smoke' has the tag 'regression' too",
            "TC3: it has the tag 'To Be Automated' and a note that says 'Not automated.'. Keep one",
            "TC4: give it the tag 'To Be Automated', or end its note with 'Not automated.' and the reason",
            "TC5: the note gives no reason after 'Not automated.'",
            "TC6: a test case with the tag 'smoke' has the tag 'regression' too",
            "module is missing: the Module these test cases belong to",
        ]
    );
    // the map alone has no page rules: the tag, the note and the names stay unchecked
    assert_eq!(
        errs(&spec, false),
        vec![
            "TC1: tag 'x' is not known. tags holds only 'functional', 'smoke', 'regression', 'To Be Automated', spelled exactly so",
            "TC2: the tag 'smoke' goes only on a positive test case",
            "TC2: a test case with the tag 'smoke' has the tag 'functional' too",
            "TC2: a test case with the tag 'smoke' has the tag 'regression' too",
            "TC6: a test case with the tag 'smoke' has the tag 'regression' too",
        ]
    );
}

#[test]
fn v2_names_and_slugs() {
    let one = || vec![v2_case(1, json!({}))];
    let e = errs(&v2_spec(one(), json!({"module": "  ", "feature": ""})), true);
    assert_eq!(
        e,
        vec![
            "module is missing: the Module these test cases belong to",
            "feature is missing: the Feature these test cases belong to",
        ]
    );
    // the map alone asks for none of it
    assert!(check(&v2_spec(one(), json!({"module": ""})), false).is_ok());
}

#[test]
fn area_keys_are_ignored_by_the_check() {
    let one = || vec![v2_case(1, json!({}))];
    assert!(check(&v2_spec(one(), json!({"area_slug": "Bad Slug"})), true).is_ok());
    assert!(check(&v2_spec(one(), json!({"area": "A"})), true).is_ok());
    assert!(check(&v2_spec(one(), json!({"area": "A", "area_slug": "a"})), true).is_ok());
}

#[test]
fn v2_warnings_match_mindkit() {
    // `python -I -X utf8 mindkit.py warnB.json o.svg o.md o.cases.md`
    let steps = json!([{"do": "a", "expect": "b"}, {"do": "a", "expect": "Shoulder"},
        {"do": "a", "expect": "so SHOULD it"}, {"do": "a", "expect": "c"}]);
    let spec = v2_spec(
        vec![v2_case(1, json!({"title": "x".repeat(250)})), v2_case(2, json!({"steps": steps}))],
        json!({}),
    );
    let c = check(&spec, true).unwrap();
    assert_eq!(
        c.warnings,
        vec![
            "TC1: the title does not start with 'Verify'",
            "TC1: the whole title, with the Feature and the functional layer, is longer than 255 characters",
            "TC2: no 'should' in the expected result of steps 1, 2, 4",
            "no test case has the tag 'smoke': the main path of each journey needs one",
        ]
    );
    // the map alone: no 'should' rule and no smoke rule
    let c = check(&spec, false).unwrap();
    assert_eq!(
        c.warnings,
        vec![
            "TC1: the title does not start with 'Verify'",
            "TC1: the whole title, with the Feature and the functional layer, is longer than 255 characters",
        ]
    );
    // one step with no 'should' is the singular
    let one = v2_spec(vec![v2_case(1, json!({"steps": [{"do": "a", "expect": "b"}]}))], json!({}));
    assert_eq!(check(&one, true).unwrap().warnings[0], "TC1: no 'should' in the expected result of step 1");
}

#[test]
fn the_title_a_case_goes_by_joins_feature_layer_and_title() {
    use v2_lib::skills::draw::mindmap::full_title;
    let spec = json!({"feature": "F", "area": "A"});
    let case = |t: Value| t.as_object().unwrap().clone();
    assert_eq!(full_title(&spec, Some("L"), &case(json!({"title": "Verify x"}))), "F | L | Verify x");
    assert_eq!(full_title(&json!({"feature": "F"}), None, &case(json!({"title": "Verify x"}))), "F | Verify x");
    assert_eq!(full_title(&json!({}), None, &case(json!({"title": "Verify x"}))), "Verify x");
    assert_eq!(full_title(&json!({"feature": "F"}), Some(" L "), &case(json!({"title": 5}))), "F | L | 5");
    assert_eq!(full_title(&json!({"feature": "F"}), None, &case(json!({"title": 5}))), "F | 5");
}

#[test]
fn the_pages_carry_the_names_tags_and_traceability() {
    let cases = vec![
        v2_case(1, json!({"tags": ["functional", "smoke", "regression", "To Be Automated"], "uac": ["UAC 2"]})),
        v2_case(2, json!({"tags": [], "note": "Conflict. The solution says 5 MB. Not automated. Needs a person | at the desk."})),
    ];
    let spec = v2_spec(cases, json!({"uacs": ["UAC 1", "UAC 2", "UAC 3"]}));
    let p = pages(&check(&spec, true).unwrap());
    let d = &p.design_md;
    assert!(d.contains("\nModule: M. Feature: F.\n"), "{d}");
    assert!(d.contains("Every test case also has these tags: `M`, `f`. They are not drawn on the map.\n"), "{d}");
    for row in [
        "| `functional` | TC1 | 1 |\n",
        "| `smoke` | TC1 | 1 |\n",
        "| `regression` | TC1 | 1 |\n",
        "| `To Be Automated` | TC1 | 1 |\n",
    ] {
        assert!(d.contains(row), "{row}");
    }
    assert!(d.contains(
        "\n1 of 2 test cases are to be automated.\n\n| Not to be automated | Reason |\n|---|---|\n\
         | TC2 Verify t | Needs a person \\| at the desk. |\n"
    ), "{d}");
    assert!(d.contains(
        "\n## Requirement traceability\n\nEach UAC with the test cases that cover it. A test case has one tag \
         for each of its UACs, such as `RTM/UAC 1`. RTM stands for Requirement Traceability Matrix.\n\n\
         | UAC | Test cases | Total |\n|---|---|---|\n| UAC 1 | TC1, TC2 | 2 |\n| UAC 2 | TC1 | 1 |\n| UAC 3 | None | 0 |\n"
    ), "{d}");
    let c = &p.cases_md;
    assert!(c.contains("\n#### TC1. F | L | Verify t\n"), "{c}");
    assert!(c.contains(
        "- Tags: functional, smoke, regression, To Be Automated, RTM/UAC 1, RTM/UAC 2, M, f.\n"
    ), "{c}");
    // a case with no tags of its own: the UAC and common tags only
    assert!(c.contains("- Tags: RTM/UAC 1, M, f.\n"), "{c}");
    // the conflict stops where the note says the case is not automated
    assert!(c.contains("| TC2 | The solution says 5 MB. |\n"), "{c}");
    // every case automated: the sentence says so and no table follows
    let all = v2_spec(vec![v2_case(1, json!({}))], json!({}));
    let d = pages(&check(&all, true).unwrap()).design_md;
    assert!(d.contains("\nEvery test case is to be automated.\n"), "{d}");
    assert!(!d.contains("Not to be automated"));
}

#[test]
fn the_map_draws_a_grey_pill_for_each_tag_and_a_legend_entry() {
    let tagged = v2_case(1, json!({"tags": ["functional", "smoke", "regression", "To Be Automated"]}));
    let svg = draw_map(&check(&v2_spec(vec![tagged], json!({})), true).unwrap()).svg;
    // mindkit.py on the same file: the pills follow the box (x 990 + 560 + 12), 5 apart, each
    // len * 5.5 + 14 wide, and the legend's smoke pill sits at x 1097
    for (x, y, w, label) in [
        (1562.0, 186.0, 69.0, "functional"),
        (1636.0, 186.0, 41.5, "smoke"),
        (1682.5, 186.0, 69.0, "regression"),
        (1756.5, 186.0, 96.5, "To Be Automated"),
        (1097.0, 128.0, 41.5, "smoke"),
    ] {
        let rect = format!(
            "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"16\" rx=\"8\" fill=\"#FFFFFF\" stroke=\"#5B6570\" stroke-width=\"1\"/>"
        );
        assert!(svg.contains(&rect), "{label}: {rect}");
        assert!(svg.contains(&format!(">{label}</text>")), "{label}");
    }
    assert!(svg.contains(">Tag of the test case, to its right</text>"));
    // 4 pills on the case and the legend's smoke pill
    assert_eq!(svg.matches("rx=\"8\" fill=\"#FFFFFF\" stroke=\"#5B6570\"").count(), 5);
}

#[test]
fn an_old_design_file_without_a_module_still_loads() {
    // R5: a file from before the update has no module, feature or area
    let mut old = example();
    for k in ["module", "feature"] {
        old.as_object_mut().unwrap().remove(k);
    }
    let c = check(&old, false).unwrap();
    assert_eq!(c.counts, [4, 2, 3]);
    assert!(c.common_tags.contains(&"document-upload".to_string()));
    assert!(draw_map(&c).svg.starts_with("<svg "));
    assert_eq!(
        errs(&old, true),
        vec![
            "module is missing: the Module these test cases belong to",
            "feature is missing: the Feature these test cases belong to",
        ]
    );
}

#[test]
fn the_example_counts_what_is_not_automated() {
    let c = check(&example(), true).unwrap();
    assert_eq!(c.left_out.len(), 2);
    assert_eq!(c.by_tag.iter().map(Vec::len).collect::<Vec<_>>(), vec![9, 2, 5, 7]);
    assert_eq!(c.common_tags, vec!["Employee Documents", "document-upload"]);
    assert_eq!(c.by_uac.first().map(|u| u.0.as_str()), Some("UAC 1.1"));
}

#[test]
fn a_long_whole_title_warns_with_the_feature_and_the_functional_layer() {
    use v2_lib::skills::draw::mindmap::TITLE_MAX;
    let spec = v2_spec(vec![v2_case(1, json!({"title": format!("Verify {}", "x".repeat(250))}))], json!({}));
    let c = check(&spec, false).unwrap();
    assert!(c.warnings.contains(&format!(
        "TC1: the whole title, with the Feature and the functional layer, is longer than {TITLE_MAX} characters"
    )), "{:?}", c.warnings);
}
