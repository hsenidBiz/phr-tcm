//! Mind map validation ported from mindkit.py. Expected messages were
//! confirmed by running `python -I -X utf8 mindkit.py` on the same specs.

use serde_json::{json, Value};
use v2_lib::skills::draw::mindmap::{check, names_a_case};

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
            "None: tag 'smoke' is not known. tags holds only 'regression' and 'To Be Automated', spelled exactly so",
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
            "A1: no test scenario",
            "A1: no steps",
            "R > L1: design needs how and why for the technique 'Nope'",
            "R > L1: design needs how and why for the technique 'EP'",
            "R > L1: a test case has no id",
            "None: type must be positive, negative or edge",
            "None: no title",
            "None: priority must be 1, 2 or 3",
            "None: tag 'smoke' is not known. tags holds only 'regression' and 'To Be Automated', spelled exactly so",
            "None: technique 'Nope' is not in the techniques list",
            "None: no test scenario",
            "None: step 1 needs an action and an expected result",
            "test case id used twice: A1",
            "A1: priority must be 1, 2 or 3",
            "R > Empty: no test cases",
            "a middle node under R has no label",
            "B1: no test scenario",
            "B1: no steps",
            "technique 'EP' has no explanation in gives",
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
        "feature_slug": "f",
        "topics": [{"label": "L", "uac": ["UAC 1"], "children": [{"label": "S",
            "design": design,
            "cases": [{"id": "TC1", "type": "positive", "title": "t", "priority": 1,
                       "technique": "EP", "scenario": "s", "preconditions": pre,
                       "steps": [{"do": "a", "expect": "b"}]}]}]}]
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
        vec!["the map gives more than 100000 UAC references in all; split it into smaller maps"]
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
