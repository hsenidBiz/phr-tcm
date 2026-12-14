//! Layout validation ported from flowkit.py. The expected error list was
//! confirmed by running `python -I -X utf8 flowkit.py` on the same spec.

use serde_json::{json, Value};
use v2_lib::skills::draw::journeys::{draw, validate};

const EXAMPLE: &str = include_str!("../fixtures/skills/journeys-example.json");
const GOLDEN_SVG: &str = include_str!("../fixtures/skills/journeys-example.svg");
const GOLDEN_OUT: &str = include_str!("../fixtures/skills/journeys-example.out.txt");

fn errs(spec: Value) -> Vec<String> {
    validate(&spec).unwrap_err()
}

#[test]
fn example_is_valid() {
    let spec: Value = serde_json::from_str(EXAMPLE).unwrap();
    let layout = validate(&spec).unwrap();
    assert_eq!(layout.nodes.len(), 10);
    assert_eq!(layout.edges.len(), 10);
    let rejected = layout.nodes.iter().find(|n| n.id == "rejected").unwrap();
    assert_eq!(rejected.label, "Outcome not stated");
    assert_eq!(rejected.q, vec![json!(1)]);
    assert_eq!(layout.title, "User journeys");
    assert_eq!(layout.lanes_from_col, 1);
    assert_eq!(
        layout.lanes,
        vec![
            ("Upload a file".into(), 0, 1),
            ("View past uploads".into(), 2, 2)
        ]
    );
}

#[test]
fn fixture_has_no_carriage_returns() {
    assert!(!EXAMPLE.contains('\r'));
}

#[test]
fn errors_match_flowkit() {
    let spec = json!({
        "nodes": [
            {"id":"a","kind":"human","col":0,"row":0,"label":"A"},
            {"id":"a","kind":"human","col":1,"row":0,"label":"B","uac":["U"]},
            {"id":"b","kind":"blob","col":2,"row":0},
            {"id":"c","kind":"question","col":0,"row":0},
            {"kind":"human"}
        ],
        "edges": [{"from":"a","to":"zz"}]
    });
    assert_eq!(
        errs(spec),
        vec![
            "node a: no UAC. Draw only steps a UAC states",
            "node id used twice: a",
            "node b: unknown kind 'blob'",
            "node c: a question end needs its question number in q",
            "nodes a and c share column 0, row 0",
            "node None: missing id, col, row",
            "edge a -> zz: unknown node id",
        ]
    );
}

#[test]
fn existing_rules() {
    let both = json!({"nodes":[{"id":"x","kind":"human","col":0,"row":0,"label":"X","uac":["U"],"existing":"f"}]});
    assert_eq!(
        errs(both),
        vec!["node x: has both uac and existing. A step a UAC states is not an existing step"]
    );
    let dec =
        json!({"nodes":[{"id":"d","kind":"decision","col":0,"row":0,"label":"D","existing":"f"}]});
    assert_eq!(
        errs(dec),
        vec!["node d: an existing step is a user action or a system response"]
    );
}

#[test]
fn no_label_and_no_nodes() {
    let spec = json!({"nodes":[{"id":"x","kind":"outcome","col":0,"row":0,"uac":["U"]}]});
    assert_eq!(errs(spec), vec!["node x: no label"]);
    assert_eq!(errs(json!({})), vec!["no nodes"]);
}

#[test]
fn repr_quotes_like_python() {
    let spec = json!({"nodes":[{"kind":"human","id":"it's","col":0}]});
    assert_eq!(errs(spec), vec!["node \"it's\": missing row", "no nodes"]);
}

#[test]
fn falsy_bend_and_empty_via_count_as_absent() {
    let spec = json!({
        "nodes": [
            {"id":"a","kind":"human","col":0,"row":0,"label":"A","uac":["U"]},
            {"id":"b","kind":"outcome","col":1,"row":0,"label":"B","uac":["U"]}
        ],
        "edges": [
            {"from":"a","to":"b","bend":"","via":[]},
            {"from":"a","to":"b","bend":false,"via":[[0.5, 0]]},
            {"from":"a","to":"b","bend":"near"}
        ]
    });
    let layout = validate(&spec).unwrap();
    assert_eq!(layout.edges[0].bend, None);
    assert_eq!(layout.edges[0].via, None);
    assert_eq!(layout.edges[1].bend, None);
    assert_eq!(layout.edges[1].via, Some(vec![(0.5, 0.0)]));
    assert_eq!(layout.edges[2].bend.as_deref(), Some("near"));
}

fn drawn(spec: Value) -> v2_lib::skills::draw::journeys::Drawn {
    draw(&validate(&spec).unwrap())
}

#[test]
fn example_matches_golden() {
    assert!(!GOLDEN_SVG.contains('\r'));
    let spec: Value = serde_json::from_str(EXAMPLE).unwrap();
    let svg = draw(&validate(&spec).unwrap()).svg;
    if svg != GOLDEN_SVG {
        let mine: Vec<&str> = svg.split('\n').collect();
        let gold: Vec<&str> = GOLDEN_SVG.split('\n').collect();
        let at = (0..mine.len().max(gold.len()))
            .find(|&i| mine.get(i) != gold.get(i))
            .unwrap();
        panic!(
            "first difference at line {}:\n  rust:   {:?}\n  golden: {:?}",
            at + 1,
            mine.get(at),
            gold.get(at)
        );
    }
}

#[test]
fn example_counts_match_script_output() {
    let spec: Value = serde_json::from_str(EXAMPLE).unwrap();
    let d = draw(&validate(&spec).unwrap());
    let mut lines = GOLDEN_OUT.lines();
    let first = lines.next().unwrap();
    let expect = format!(
        "written journeys-example.svg: {} steps ({} existing), {} lines, {}x{}",
        d.steps, d.existing, d.lines, d.width, d.height
    );
    assert_eq!(first, expect);
    let bullets: Vec<String> = lines
        .filter_map(|l| l.strip_prefix("  - ").map(str::to_string))
        .collect();
    assert_eq!(d.warnings, bullets);
}

#[test]
fn warnings_match() {
    let d = drawn(json!({
        "nodes": [
            {"id":"a","kind":"human","col":0,"row":0,"label":"A","uac":["U"]},
            {"id":"b","kind":"system","col":1,"row":0,"label":"B","uac":["U"]},
            {"id":"c","kind":"system","col":2,"row":0,"label":"C","uac":["U"]},
            {"id":"d","kind":"decision","col":3,"row":0,"label":"D","uac":["U"]},
            {"id":"x","kind":"human","col":4,"row":0,"label":"X","uac":["U"]}
        ],
        "edges": [
            {"from":"a","to":"c"},
            {"from":"c","to":"d"},
            {"from":"d","to":"x"}
        ]
    }));
    assert_eq!(
        d.warnings,
        vec![
            "edge a -> c: line passes through b",
            "every journey should start from one first point; nodes with no line in: a, b",
            "node b: the flow stops here without an outcome",
            "decision d: needs two or more branches, each with a label",
            "node x: the flow stops here without an outcome",
        ]
    );
}

const ROUTES: &str = include_str!("../fixtures/skills/journeys-routes.json");
const ROUTES_SVG: &str = include_str!("../fixtures/skills/journeys-routes.svg");
const ROUTES_OUT: &str = include_str!("../fixtures/skills/journeys-routes.out.txt");

/// Every route shape, bends, via points, the legend's Existing entry, long
/// labels and notes, escaping: pinned to flowkit's own output.
#[test]
fn routes_example_matches_golden() {
    let spec: Value = serde_json::from_str(ROUTES).unwrap();
    let d = draw(&validate(&spec).unwrap());
    let mine: Vec<&str> = d.svg.split('\n').collect();
    let gold: Vec<&str> = ROUTES_SVG.split('\n').collect();
    let at = (0..mine.len().max(gold.len())).find(|&i| mine.get(i) != gold.get(i));
    assert!(
        at.is_none(),
        "first difference at line {:?}:\n  rust:   {:?}\n  golden: {:?}",
        at.map(|i| i + 1),
        at.and_then(|i| mine.get(i)),
        at.and_then(|i| gold.get(i))
    );
    let mut lines = ROUTES_OUT.lines();
    assert_eq!(
        lines.next().unwrap(),
        format!(
            "written journeys-routes.svg: {} steps ({} existing), {} lines, {}x{}",
            d.steps, d.existing, d.lines, d.width, d.height
        )
    );
    let bullets: Vec<String> = lines
        .filter_map(|l| l.strip_prefix("  - ").map(str::to_string))
        .collect();
    assert_eq!(d.warnings, bullets);
}

fn node(extra: Value) -> Value {
    let mut n = json!({"id":"a","kind":"human","col":0,"row":0,"label":"A","uac":["U"]});
    for (k, v) in extra.as_object().unwrap() {
        n[k] = v.clone();
    }
    n
}

#[test]
fn grid_values_are_refused_not_panicked_on() {
    let msg = "node a: col and row must be whole numbers from 0 to 200";
    for extra in [
        json!({"row": -3}),
        json!({"row": 1e9}),
        json!({"col": 0.5}),
        json!({"col": "x"}),
        json!({"row": 201}),
    ] {
        assert_eq!(errs(json!({"nodes": [node(extra)]})), vec![msg, "no nodes"]);
    }
    // a whole float is fine, as in Python
    assert!(validate(&json!({"nodes": [node(json!({"col": 1.0}))]})).is_ok());
    let n = || node(json!({}));
    assert_eq!(
        errs(json!({"nodes": [n()], "lanes_from_col": -1})),
        vec!["lanes_from_col must be a whole number from 0 to 200"]
    );
    for rows in [json!([-1, 0]), json!([0, 1e9]), json!([0.5, 1]), json!([])] {
        assert_eq!(
            errs(json!({"nodes": [n()], "lanes": [{"title": "L1", "rows": rows}]})),
            vec!["lane L1: rows must be whole numbers from 0 to 200"]
        );
    }
    // an edge to a refused node is not also reported as unknown
    let bad = node(json!({"id":"b","row":-1}));
    assert_eq!(
        errs(json!({"nodes": [n(), bad], "edges": [{"from":"a","to":"b"}]})),
        vec!["node b: col and row must be whole numbers from 0 to 200"]
    );
}

#[test]
fn falsy_notes_draw_nothing() {
    for note in [json!(false), json!(0), json!({}), json!(""), json!([])] {
        let d = drawn(json!({"nodes": [node(json!({"note": note}))]}));
        assert!(
            !d.svg.contains(v2_lib::skills::draw::palette::MONO),
            "note drawn: {note}"
        );
    }
    let d = drawn(json!({"nodes": [node(json!({"note": "hi"}))]}));
    assert!(d.svg.contains(">hi</text>"));
}

#[test]
fn ids_equal_as_text_are_duplicates() {
    let spec = json!({
        "nodes": [
            {"id":1,"kind":"human","col":0,"row":0,"label":"A","uac":["U"]},
            {"id":"1","kind":"human","col":1,"row":0,"label":"B","uac":["U"]}
        ],
        "edges": []
    });
    assert_eq!(errs(spec), vec!["node id used twice: 1"]);
}

#[test]
fn every_kind_uses_the_original_radius() {
    let kinds = ["human", "system", "decision", "outcome", "stop", "question"];
    let nodes: Vec<Value> = kinds
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let mut n = json!({"id": *k, "kind": *k, "col": i, "row": 0, "label": *k, "uac": ["U"]});
            if *k == "question" {
                n["q"] = json!([1]);
            }
            n
        })
        .collect();
    let svg = drawn(json!({ "nodes": nodes, "edges": [] })).svg;
    // A node's rect is 200 x 44; the legend's swatches are 46 x 24.
    let radii: Vec<&str> = svg
        .lines()
        .filter(|l| l.starts_with("<rect") && l.contains("width=\"200\" height=\"44\""))
        .map(|l| l.split("rx=\"").nth(1).unwrap().split('"').next().unwrap())
        .collect();
    assert_eq!(radii, vec!["6", "6", "22", "22", "22"], "human, system, outcome, stop, question");
    // One polygon in the legend's Decision swatch, one for the decision node;
    // each is a four-point diamond.
    let polygons: Vec<&str> = svg.lines().filter(|l| l.starts_with("<polygon")).collect();
    assert_eq!(polygons.len(), 2);
    for p in polygons {
        let pts = p.split("points=\"").nth(1).unwrap().split('"').next().unwrap();
        assert_eq!(pts.split_whitespace().count(), 4);
    }
}
