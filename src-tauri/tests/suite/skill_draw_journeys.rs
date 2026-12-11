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

/// The standard flowchart shapes and the new legend deliberately differ from
/// flowkit.py's output. Everything else stays pinned to it: the header and
/// legend band, the lane frames (their width follows the legend), the node
/// shapes and the page size are left out of the comparison, and a text or chip
/// line may differ only in its numbers (the human node's text, badge and chip
/// sit a little lower inside the sloped top). Lines (`<polyline>`) and every
/// word, colour and font stay byte-for-byte.
pub fn same_but_for_shapes(mine: &str, gold: &str) {
    fn keep(svg: &str) -> Vec<String> {
        let lines: Vec<&str> = svg.split('\n').collect();
        let from = lines.iter().position(|l| l.contains("font-size=\"12\"")).unwrap();
        let to = lines.iter().position(|l| l.contains("rx=\"10\"")).unwrap();
        lines
            .iter()
            .enumerate()
            .filter(|(i, l)| {
                !(*i >= from && *i < to)
                    && !l.starts_with("<svg")
                    && !l.starts_with("<rect width=")
                    && !l.contains("rx=\"10\"")
                    && !(l.starts_with("<rect x=") && l.contains("stroke-width=\"1.5\""))
                    && !l.starts_with("<polygon")
            })
            .map(|(_, l)| l.to_string())
            .collect()
    }
    let digitless = |l: &str| l.chars().filter(|c| !c.is_ascii_digit() && *c != '.' && *c != '-').collect::<String>();
    let (m, g) = (keep(mine), keep(gold));
    assert_eq!(m.len(), g.len(), "a different number of drawn lines");
    for (i, (a, b)) in m.iter().zip(&g).enumerate() {
        let loose = !a.starts_with("<polyline");
        assert!(a == b || (loose && digitless(a) == digitless(b)), "difference at kept line {i}:\n  rust:   {a:?}\n  golden: {b:?}");
    }
}

#[test]
fn example_matches_golden() {
    assert!(!GOLDEN_SVG.contains('\r'));
    let spec: Value = serde_json::from_str(EXAMPLE).unwrap();
    let svg = draw(&validate(&spec).unwrap()).svg;
    same_but_for_shapes(&svg, GOLDEN_SVG);
}

#[test]
fn example_counts_match_script_output() {
    let spec: Value = serde_json::from_str(EXAMPLE).unwrap();
    let d = draw(&validate(&spec).unwrap());
    let mut lines = GOLDEN_OUT.lines();
    let first = lines.next().unwrap();
    // The page is wider than the script's: the legend now has six entries.
    let expect = format!(
        "written journeys-example.svg: {} steps ({} existing), {} lines, ",
        d.steps, d.existing, d.lines
    );
    assert!(first.starts_with(&expect), "{first}");
    assert!(first.ends_with(&format!("x{}", d.height)), "{first}");
    assert!(d.width >= 1464);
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
    same_but_for_shapes(&d.svg, ROUTES_SVG);
    let mut lines = ROUTES_OUT.lines();
    // The page is wider than the script's: the legend now has six entries.
    let first = lines.next().unwrap();
    assert!(first.starts_with(&format!("written journeys-routes.svg: {} steps ({} existing), {} lines, ", d.steps, d.existing, d.lines)), "{first}");
    assert!(first.ends_with(&format!("x{}", d.height)), "{first}");
    assert!(d.width >= 1464);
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


fn kinds_svg() -> String {
    let spec = json!({
        "title": "Kinds",
        "nodes": [
            {"id":"h","kind":"human","col":0,"row":0,"label":"Do it","uac":["U"]},
            {"id":"s","kind":"system","col":1,"row":0,"label":"Reply","uac":["U"]},
            {"id":"d","kind":"decision","col":2,"row":0,"label":"Ok?","uac":["U"]},
            {"id":"o","kind":"outcome","col":3,"row":0,"label":"Done","uac":["U"]},
            {"id":"x","kind":"stop","col":3,"row":1,"label":"Refused","uac":["U"]},
            {"id":"q","kind":"question","col":3,"row":2,"q":[1]}
        ],
        "edges": [
            {"from":"h","to":"s"},{"from":"s","to":"d"},
            {"from":"d","to":"o","label":"Yes"},{"from":"d","to":"x","label":"No"},{"from":"d","to":"q","label":"Maybe"}
        ]
    });
    drawn(spec).svg
}

fn attr(line: &str, name: &str) -> Option<String> {
    let key = format!(" {name}=\"");
    let at = line.find(&key)? + key.len();
    Some(line[at..].split('"').next()?.to_string())
}

/// The drawn lines that carry this fill, with their shape tag.
fn shapes_with<'a>(svg: &'a str, tag: &str, fill: &str) -> Vec<&'a str> {
    let fill = format!("fill=\"{fill}\"");
    svg.split('\n').filter(|l| l.starts_with(tag) && l.contains(&fill)).collect()
}

fn points(line: &str) -> Vec<(f64, f64)> {
    attr(line, "points")
        .unwrap()
        .split(' ')
        .map(|p| {
            let (x, y) = p.split_once(',').unwrap();
            (x.parse().unwrap(), y.parse().unwrap())
        })
        .collect()
}

#[test]
fn user_input_is_a_manual_input_shape_with_a_sloped_top() {
    let svg = kinds_svg();
    let found = shapes_with(&svg, "<polygon", "#DCEBFF");
    assert_eq!(found.len(), 2, "a legend swatch and the human node: {found:?}");
    for l in found {
        let p = points(l);
        assert_eq!(p.len(), 4);
        assert!(p[0].1 > p[1].1, "top-left must sit lower than top-right: {l}");
        assert_eq!(p[0].0, p[3].0);
        assert_eq!(p[1].0, p[2].0);
        assert_eq!(p[2].1, p[3].1, "flat bottom");
    }
    assert!(shapes_with(&svg, "<rect x=", "#DCEBFF").is_empty());
}

#[test]
fn process_is_a_square_cornered_rectangle() {
    let svg = kinds_svg();
    let found = shapes_with(&svg, "<rect x=", "#F1F3F5");
    assert_eq!(found.len(), 2);
    for l in found {
        assert!(matches!(attr(l, "rx").as_deref(), None | Some("0")), "{l}");
    }
}

#[test]
fn decision_is_a_four_point_diamond() {
    let svg = kinds_svg();
    let found = shapes_with(&svg, "<polygon", "#FFF3CF");
    assert_eq!(found.len(), 2);
    for l in found {
        let p = points(l);
        assert_eq!(p.len(), 4);
        assert_eq!(p[0].1, p[2].1);
        assert_eq!(p[1].0, p[3].0);
    }
}

#[test]
fn every_end_kind_is_a_pill() {
    let svg = kinds_svg();
    for fill in ["#DFF3E4", "#FDE7E7", "#FFF4EC"] {
        let found = shapes_with(&svg, "<rect x=", fill);
        assert_eq!(found.len(), 2, "a legend swatch and a node for {fill}");
        for l in found {
            let h: f64 = attr(l, "height").unwrap().parse().unwrap();
            let rx: f64 = attr(l, "rx").unwrap().parse().unwrap();
            assert_eq!(rx, h / 2.0, "{l}");
        }
    }
    let q = shapes_with(&svg, "<rect x=", "#FFF4EC");
    assert!(q.iter().all(|l| l.contains("stroke-dasharray")), "the open question keeps its dash in the legend and on the node");
}

#[test]
fn the_legend_names_every_kind() {
    let svg = kinds_svg();
    for label in ["User input", "Process", "Decision", "Outcome", "Not accepted", "Open question"] {
        assert!(svg.contains(&format!(">{label}</text>")), "legend lacks {label}");
    }
    assert!(!svg.contains(">User action<") && !svg.contains(">System response<"));
}
