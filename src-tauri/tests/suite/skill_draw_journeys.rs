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
/// flowkit.py's output. Everything else stays pinned to it: the words and
/// every number on every line must match exactly, except
/// - the legend band is not compared (its entries changed);
/// - the system rectangles' corner radius, and the human nodes' box (a
///   polygon now, so those lines are left out of both sides);
/// - a human node's badge (+9 down), label (+6 down) and left chip (down onto
///   the slope, 0..=13.2, its text moving with it);
/// - when the layout has an `existing` node the legend widens the page, so the
///   page, its background and the lane frames may be wider, all by the same
///   amount, and by nothing else.
/// `<polyline>` lines and the diamonds have no allowance at all.
pub fn same_but_for_shapes(mine: &str, gold: &str) {
    /// Splits a line into its words and its numbers (hex colours are words).
    fn split(l: &str) -> (String, Vec<f64>) {
        let (mut words, mut nums) = (String::new(), Vec::new());
        let c: Vec<char> = l.chars().collect();
        let mut i = 0;
        while i < c.len() {
            if c[i] == '#' {
                while i < c.len() && (c[i] == '#' || c[i].is_ascii_alphanumeric()) {
                    words.push(c[i]);
                    i += 1;
                }
            } else if c[i].is_ascii_digit() || (c[i] == '-' && c.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
                let st = i;
                i += 1;
                while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                    i += 1;
                }
                nums.push(c[st..i].iter().collect::<String>().parse().unwrap());
                words.push('\u{0}');
            } else {
                words.push(c[i]);
                i += 1;
            }
        }
        (words, nums)
    }
    fn rect_of_human(l: &str) -> bool {
        l.contains("fill=\"#DCEBFF\"") && l.contains("stroke-width=\"1.5\"")
    }
    let band = |lines: &[&str]| {
        let from = lines.iter().position(|l| l.contains("stroke-width=\"1.5\"")).unwrap();
        let to = lines.iter().position(|l| l.contains("rx=\"10\"")).unwrap();
        (from, to)
    };
    let (ml, gl): (Vec<&str>, Vec<&str>) = (mine.split('\n').collect(), gold.split('\n').collect());
    let (mb, gb) = (band(&ml), band(&gl));
    let kept = |lines: &[&str], b: (usize, usize)| -> Vec<String> {
        lines
            .iter()
            .enumerate()
            .filter(|(i, l)| !(*i >= b.0 && *i < b.1) && !(l.starts_with("<rect x=") && rect_of_human(l)) && !(l.starts_with("<polygon") && rect_of_human(l)))
            .map(|(_, l)| l.to_string())
            .collect()
    };
    let (m, g) = (kept(&ml, mb), kept(&gl, gb));
    assert_eq!(m.len(), g.len(), "a different number of drawn lines");

    let width_of = |svg_line: &str| { let n = split(svg_line).1; n[n.len() - 4] };
    let delta = width_of(&m[0]) - width_of(&g[0]);
    let widens = gold.contains(">Existing<");
    assert!(if widens { delta >= 0.0 } else { delta == 0.0 }, "the page width changed by {delta}");

    let mut chip_shift = 0.0;
    for (i, (a, b)) in m.iter().zip(&g).enumerate() {
        let (aw, an) = split(a);
        let (bw, bn) = split(b);
        let here = format!("difference at kept line {i}:\n  rust:   {a:?}\n  golden: {b:?}");
        // a system rectangle's corner radius is the one number allowed to change on its own
        if a.starts_with("<rect x=") && a.contains("fill=\"#F1F3F5\"") && a.contains("stroke-width=\"1.5\"") {
            let strip = |w: &str| w.replace("rx=\"\u{0}\"", "");
            assert_eq!(strip(&aw), strip(&bw), "{here}");
            let (mut an2, mut bn2) = (an.clone(), bn.clone());
            an2.remove(4);
            bn2.remove(4);
            assert_eq!(an2, bn2, "{here}");
            continue;
        }
        assert_eq!(aw, bw, "{here}");
        assert_eq!(an.len(), bn.len(), "{here}");
        let diffs: Vec<(usize, f64)> = an.iter().zip(&bn).enumerate().filter(|(_, (x, y))| x != y).map(|(k, (x, y))| (k, x - y)).collect();
        if diffs.is_empty() {
            continue;
        }
        let is_page = a.starts_with("<svg") || a.starts_with("<rect width=") || a.contains("rx=\"10\"");
        if is_page {
            assert!(delta != 0.0 && diffs.iter().all(|(_, d)| *d == delta), "{here}");
        } else if a.starts_with("<g transform=\"translate(") && a.contains("scale(1.0)") {
            assert!(diffs.len() == 1 && diffs[0] == (1, 9.0), "{here}");
        } else if a.starts_with("<text") && diffs.len() == 1 && diffs[0] == (1, 6.0) && a.contains("font-size=\"13\"") {
            // a human node's label
        } else if a.starts_with("<rect x=") && a.contains("height=\"16\"") && diffs.len() == 1 && diffs[0].0 == 1 && (0.0..=13.2).contains(&diffs[0].1) {
            chip_shift = diffs[0].1;
        } else if a.starts_with("<text") && a.contains("font-size=\"10\"") && diffs.len() == 1 && diffs[0] == (1, chip_shift) {
            // the chip's text moves with its chip
        } else {
            panic!("{here}");
        }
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

/// On a User input node the left UAC chip rides the sloped top; the badge
/// circle must sit below it (or beside it), never under it.
#[test]
fn the_chip_on_a_user_input_clears_its_badge() {
    let svg = kinds_svg();
    let node = shapes_with(&svg, "<polygon", "#DCEBFF")
        .into_iter()
        .map(points)
        .find(|p| p[1].0 - p[0].0 == 200.0)
        .expect("the human node polygon");
    let (x0, top) = (node[0].0, node[1].1);
    let chip = svg
        .split('\n')
        .find(|l| l.starts_with("<rect x=") && l.contains("height=\"16\"") && attr(l, "x").unwrap().parse::<f64>().unwrap() == x0 + 6.0)
        .expect("the UAC chip");
    let (cy0, cy1) = {
        let y: f64 = attr(chip, "y").unwrap().parse().unwrap();
        (y, y + 16.0)
    };
    let badge = svg
        .split('\n')
        .find(|l| l.starts_with(&format!("<g transform=\"translate({:?},", x0 + 18.0)) && l.contains("scale(1.0)"))
        .expect("the badge");
    let by: f64 = badge["<g transform=\"translate(".len()..].split(',').nth(1).unwrap().split(')').next().unwrap().parse().unwrap();
    let (b0, b1) = (by - 10.0, by + 10.0);
    assert!(cy1 <= b0 || b1 <= cy0, "chip {cy0}..{cy1} overlaps the badge {b0}..{b1}");
    assert!(b1 <= top + 44.0 && cy0 >= top - 8.0, "everything stays in the box");
}

fn catches(mutate: impl Fn(&str) -> String) -> bool {
    let spec: Value = serde_json::from_str(EXAMPLE).unwrap();
    let svg = draw(&validate(&spec).unwrap()).svg;
    let gold = mutate(GOLDEN_SVG);
    assert_ne!(gold, GOLDEN_SVG, "the mutation changed nothing");
    std::panic::catch_unwind(|| same_but_for_shapes(&svg, &gold)).is_err()
}

#[test]
fn the_golden_comparison_catches_a_changed_word() {
    assert!(catches(|g| g.replacen(">UAC 1.4<", ">UAC 1.5<", 1)));
}

#[test]
fn the_golden_comparison_catches_a_moved_note() {
    assert!(catches(|g| {
        g.split('\n')
            .map(|l| if l.contains(">newest first<") { l.replacen(" y=\"", " y=\"1", 1) } else { l.to_string() })
            .collect::<Vec<_>>()
            .join("\n")
    }));
}

#[test]
fn the_golden_comparison_catches_a_moved_diamond() {
    assert!(catches(|g| {
        let mut done = false;
        g.split('\n')
            .map(|l| {
                if !done && l.starts_with("<polygon") && l.contains("#FFF3CF") && l.contains("stroke-width=\"1.5\"") && !l.contains(",104 ") {
                    done = true;
                    l.replacen("points=\"", "points=\"1", 1)
                } else {
                    l.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }));
}
