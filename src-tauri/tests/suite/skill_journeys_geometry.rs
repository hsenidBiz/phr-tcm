//! The journeys geometry is the drawn picture's own placement and routing;
//! the screen's only differences are its grid pitch: shorter rows
//! (`SCREEN_RH`) and columns wide enough for their labels (`screen_cw`).

use serde_json::{json, Value};
use v2_lib::skills::draw::journeys::{
    place, place_with, screen_cw, validate, JourneyGeometry, JourneyLabel, JourneyLane,
    JourneyRow, ORIGIN_Y, SCREEN_GAP_MAX, SCREEN_RH,
};
use v2_lib::skills::draw::journeys::route::{BW, CW, GAP, RH};
use v2_lib::skills::draw::pyfmt::{f1, py_float};

const EXAMPLE: &str = include_str!("../fixtures/skills/journeys-example.json");
const EXAMPLE_SVG: &str = include_str!("../fixtures/skills/journeys-example.svg");
const ROUTES: &str = include_str!("../fixtures/skills/journeys-routes.json");
const ROUTES_SVG: &str = include_str!("../fixtures/skills/journeys-routes.svg");

fn example() -> Value {
    serde_json::from_str(EXAMPLE).unwrap()
}

/// At the picture's own row height, so it can be checked against the SVG.
fn geometry(spec: &Value) -> JourneyGeometry {
    place_with(&validate(spec).unwrap(), RH, CW)
}

fn polylines(svg: &str) -> Vec<String> {
    svg.lines()
        .filter_map(|l| l.strip_prefix("<polyline points=\""))
        .map(|l| l[..l.find('"').unwrap()].to_string())
        .collect()
}

#[test]
fn every_connector_is_the_drawn_svgs_polyline() {
    for (json, svg) in [(EXAMPLE, EXAMPLE_SVG), (ROUTES, ROUTES_SVG)] {
        let g = geometry(&serde_json::from_str(json).unwrap());
        let drawn = polylines(svg);
        assert!(!drawn.is_empty());
        let placed: Vec<String> = g
            .edges
            .iter()
            .map(|e| {
                e.points
                    .iter()
                    .map(|p| format!("{},{}", f1(p.x), f1(p.y + ORIGIN_Y)))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        assert_eq!(placed, drawn);
    }
}

#[test]
fn every_step_box_is_where_the_svg_draws_it() {
    for (json, svg) in [(EXAMPLE, EXAMPLE_SVG), (ROUTES, ROUTES_SVG)] {
        let spec: Value = serde_json::from_str(json).unwrap();
        let g = geometry(&spec);
        for n in &g.nodes {
            let (x, y) = (n.x, n.y + ORIGIN_Y);
            let drawn = if n.kind == v2_lib::skills::draw::journeys::JourneyKind::Decision {
                format!(
                    "<polygon points=\"{},{} {},{} {},{} {},{}\"",
                    py_float(x),
                    py_float(y + n.h / 2.0),
                    py_float(x + n.w / 2.0),
                    py_float(y),
                    py_float(x + n.w),
                    py_float(y + n.h / 2.0),
                    py_float(x + n.w / 2.0),
                    py_float(y + n.h)
                )
            } else {
                format!(
                    "<rect x=\"{}\" y=\"{}\" width=\"200\" height=\"44\"",
                    py_float(x),
                    py_float(y)
                )
            };
            assert!(
                svg.contains(&drawn),
                "node {} is not drawn at {drawn}",
                n.id
            );
        }
        let band_x = (40 + validate(&spec).unwrap().lanes_from_col * 260 - 16) as f64;
        for l in &g.lanes {
            assert_eq!(l.x, band_x);
            assert!(svg.contains(&format!(
                "<rect x=\"{}\" y=\"{}\"",
                band_x,
                f1(l.y + ORIGIN_Y)
            )));
            assert!(svg.contains(&format!("height=\"{}\"", f1(l.h))));
        }
    }
}

#[test]
fn example_values() {
    let g = place_with(&validate(&example()).unwrap(), RH, CW);
    assert_eq!((g.width, g.height), (1350.0, 584.0));
    assert_eq!(
        g.lanes[0],
        JourneyLane {
            number: 1,
            title: "Upload a file".into(),
            x: 284.0,
            y: 22.0,
            w: 1046.0,
            h: 334.0,
            head: 38.0,
            first_row: 0,
            last_row: 1
        }
    );
    assert_eq!((g.lanes[1].y, g.lanes[1].h), (366.0, 184.0));
    assert_eq!(g.rows[0], JourneyRow { y: 60.0, h: 150.0 });
    let pick = g.nodes.iter().find(|n| n.id == "pick").unwrap();
    assert_eq!(
        (pick.x, pick.y, pick.w, pick.h, pick.lane),
        (300.0, 113.0, 200.0, 44.0, Some(0))
    );
    assert_eq!(g.nodes.iter().find(|n| n.id == "open").unwrap().lane, None);
    let no = g
        .edges
        .iter()
        .find(|e| e.from == "check" && e.to == "rejected")
        .unwrap();
    assert_eq!(
        no.points.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(),
        vec![(660.0, 177.0), (660.0, 285.0), (820.0, 285.0)]
    );
    assert_eq!(
        no.label,
        Some(JourneyLabel {
            text: "No".into(),
            x: 668.0,
            y: 195.0,
            anchor: "start".into()
        })
    );
    assert_eq!(
        g.nodes.iter().find(|n| n.id == "rejected").unwrap().q,
        vec!["1".to_string()]
    );
}

#[test]
fn the_screen_packs_rows_closer_and_keeps_everything_else() {
    for json in [EXAMPLE, ROUTES] {
        let layout = validate(&serde_json::from_str(json).unwrap()).unwrap();
        let cw = screen_cw(&layout);
        let (screen, picture) = (place(&layout), place_with(&layout, RH, cw));
        assert!(SCREEN_RH < RH);
        assert!(screen.height < picture.height);
        assert_eq!(screen.width, picture.width);
        assert!(screen.rows.iter().all(|r| r.h == SCREEN_RH as f64));
        assert_eq!(screen.nodes.len(), picture.nodes.len());
        assert_eq!(screen.edges.len(), picture.edges.len());
        for (s, p) in screen.nodes.iter().zip(&picture.nodes) {
            assert_eq!((&s.id, s.x, s.w, s.h), (&p.id, p.x, p.w, p.h));
            // every step, the tallest (a decision) included, still sits inside its row
            let row = &screen.rows[s.row as usize];
            assert!(s.y >= row.y && s.y + s.h <= row.y + row.h, "{} leaves its row", s.id);
        }
        // rows stay in order and never overlap
        for w in screen.rows.windows(2) {
            assert!(w[0].y + w[0].h <= w[1].y);
        }
    }
}

#[test]
fn a_long_label_between_columns_opens_the_gap_so_it_clears_both_boxes() {
    let spec = |label: &str| {
        json!({
            "nodes": [
                {"id": "a", "kind": "human", "label": "Start", "col": 0, "row": 0, "uac": ["UAC 1.1"]},
                {"id": "b", "kind": "human", "label": "Next", "col": 1, "row": 0, "uac": ["UAC 1.1"]},
                {"id": "c", "kind": "human", "label": "Below", "col": 1, "row": 1, "uac": ["UAC 1.1"]}
            ],
            "edges": [
                {"from": "a", "to": "b", "label": label},
                {"from": "b", "to": "c", "label": "A very long label on a line straight down"}
            ]
        })
    };
    // a short label keeps the picture's gap; the long label straight down does not count
    assert_eq!(screen_cw(&validate(&spec("Yes")).unwrap()), CW);
    for text in ["Employee record", "Renew certificate", "Clear or switch off"] {
        let g = place(&validate(&spec(text)).unwrap());
        let (a, b) = (&g.nodes[0], &g.nodes[1]);
        let label = g.edges[0].label.as_ref().unwrap();
        let half = text.chars().count() as f64 * 6.2 / 2.0;
        assert!(label.x - half >= a.x + a.w + 12.0, "{text} reaches back into its first box");
        assert!(label.x + half <= b.x - 12.0, "{text} runs into the next box");
    }
    // the widening stops at SCREEN_GAP_MAX
    let huge = screen_cw(&validate(&spec(&"x".repeat(200))).unwrap());
    assert_eq!(huge, BW + SCREEN_GAP_MAX);
    assert!(GAP < SCREEN_GAP_MAX);
}

#[test]
fn steps_come_in_reading_order() {
    let mut spec = example();
    spec["nodes"].as_array_mut().unwrap().reverse();
    let ids: Vec<String> = geometry(&spec).nodes.into_iter().map(|n| n.id).collect();
    assert_eq!(
        ids,
        [
            "open", "pick", "check", "shown", "remove", "rejected", "kept", "history", "year",
            "listed"
        ]
    );

    // lane B (rows 3) is declared before lane A (rows 1-1); row 0 and row 2 are in no lane
    let spec = json!({
        "lanes": [
            {"title": "B", "rows": [3, 3]},
            {"title": "A", "rows": [1, 1]}
        ],
        "nodes": [
            {"id": "b", "kind": "system", "col": 0, "row": 3, "label": "B", "uac": ["UAC 2"]},
            {"id": "gap", "kind": "system", "col": 0, "row": 2, "label": "G", "uac": ["UAC 3"]},
            {"id": "a", "kind": "system", "col": 0, "row": 1, "label": "A", "uac": ["UAC 1"]},
            {"id": "top", "kind": "system", "col": 0, "row": 0, "label": "T", "uac": ["UAC 0"]}
        ],
        "edges": []
    });
    let g = geometry(&spec);
    let ids: Vec<&str> = g.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["top", "a", "gap", "b"]);
    let lane_of = |id: &str| g.nodes.iter().find(|n| n.id == id).unwrap().lane;
    assert_eq!(
        (lane_of("a"), lane_of("b"), lane_of("gap")),
        (Some(1), Some(0), None)
    );
}

#[test]
fn three_hundred_steps_are_placed() {
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    for r in 0..20 {
        for c in 0..15 {
            nodes.push(json!({
                "id": format!("n{r}_{c}"), "kind": "system", "col": c, "row": r,
                "label": "Step", "uac": ["UAC 1.1"]
            }));
        }
    }
    for i in 0..299 {
        edges.push(json!({
            "from": format!("n{}_{}", i / 15, i % 15),
            "to": format!("n{}_{}", (i + 1) / 15, (i + 1) % 15)
        }));
    }
    let g = geometry(&json!({"nodes": nodes, "edges": edges}));
    assert_eq!((g.nodes.len(), g.edges.len()), (300, 299));
    let finite = |v: f64| v.is_finite();
    assert!(finite(g.width) && finite(g.height));
    assert!(g.nodes.iter().all(|n| finite(n.x) && finite(n.y)));
    assert!(g
        .edges
        .iter()
        .all(|e| e.points.iter().all(|p| finite(p.x) && finite(p.y))));
}
