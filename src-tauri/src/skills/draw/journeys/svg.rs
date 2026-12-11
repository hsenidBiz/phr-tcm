//! The drawing half of `flowkit.py`: header, legend, lanes, nodes, edges,
//! warnings and the document, in the script's order with its number formats.

use serde_json::Value;

use super::route::{band_x, base_width, label_at, lane_span, route, Grid, Pt, BH, BW, CW, DH, X0};
use super::validate::{Kind, Layout};
use crate::skills::draw::palette::{FONT, GREY, INK, LINE, MONO, ORANGE, PURPLE, STYLE};
use crate::skills::draw::pyfmt::{chip_w, clen, f1, py_float, py_round, py_str, text, uac_text};

pub struct Drawn {
    pub svg: String,
    pub width: i64,
    pub height: i64,
    pub steps: usize,
    pub existing: usize,
    pub lines: usize,
    pub warnings: Vec<String>,
}

const WHITE: &str = "#FFFFFF";
const DARK: &str = "#374151";

fn style(kind: Kind) -> (&'static str, &'static str, i64) {
    let name = match kind {
        Kind::Human => "human",
        Kind::System => "system",
        Kind::Outcome => "outcome",
        Kind::Stop => "stop",
        Kind::Question => "question",
        Kind::Decision => unreachable!("a decision has no STYLE entry"),
    };
    STYLE
        .iter()
        .find(|(k, _)| *k == name)
        .map(|(_, v)| *v)
        .unwrap()
}

/// `text()` with the script's defaults: size 13, middle, weight 400, INK.
fn t(layer: &mut Vec<String>, x: f64, y: f64, s: &str) {
    text(layer, x, y, s, "13", "middle", "400", INK, FONT, false);
}

/// How far a User input's left top corner sits below its right one, as a
/// share of the box height (the manual-input flowchart shape).
const SLOPE: f64 = 0.3;

/// One box in its flowchart shape: a User input is the manual-input polygon
/// (top edge rising left to right), every other kind a rectangle whose corner
/// radius is the palette's (0 for a Process, half the height for an end).
fn boxed(layer: &mut Vec<String>, kind: Kind, x: f64, y: f64, w: f64, h: f64, dash: &str) {
    let (fill, stroke, rx) = style(kind);
    if kind == Kind::Human {
        let s = h * SLOPE;
        layer.push(format!(
            "<polygon points=\"{},{} {},{} {},{} {},{}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"1.5\"{dash}/>",
            py_float(x),
            py_float(y + s),
            py_float(x + w),
            py_float(y),
            py_float(x + w),
            py_float(y + h),
            py_float(x),
            py_float(y + h)
        ));
    } else {
        let rx = if rx == 0 { 0 } else { (h / 2.0) as i64 };
        layer.push(format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"{fill}\" \
             stroke=\"{stroke}\" stroke-width=\"1.5\"{dash}/>",
            py_float(x),
            py_float(y),
            py_float(w),
            py_float(h),
            rx
        ));
    }
}

fn badge(layer: &mut Vec<String>, x: f64, y: f64, scale: f64) {
    layer.push(format!(
        "<g transform=\"translate({},{}) scale({})\"><circle r=\"10\" fill=\"#2F6FDE\"/>\
         <circle cx=\"0\" cy=\"-3\" r=\"3.2\" fill=\"#FFFFFF\"/>\
         <path d=\"M -5.5 6.5 A 5.5 5 0 0 1 5.5 6.5 Z\" fill=\"#FFFFFF\"/></g>",
        f1(x),
        f1(y),
        py_float(scale)
    ));
}

fn chip(layer: &mut Vec<String>, x: f64, yc: f64, label: &str, fill: &str) -> f64 {
    let w = chip_w(label);
    layer.push(format!(
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"16\" rx=\"8\" fill=\"{fill}\"/>",
        f1(x),
        f1(yc - 8.0),
        f1(w)
    ));
    text(
        layer,
        x + w / 2.0,
        yc + 3.5,
        label,
        "10",
        "middle",
        "700",
        WHITE,
        FONT,
        false,
    );
    w
}

pub fn draw(layout: &Layout) -> Drawn {
    let mut warnings: Vec<String> = Vec::new();
    let (mut bg, mut lines, mut shapes, mut top): (
        Vec<String>,
        Vec<String>,
        Vec<String>,
        Vec<String>,
    ) = (vec![], vec![], vec![], vec![]);

    // ---------- grid ----------
    let g = Grid::of(layout);
    let mut w: i64 = base_width(&g);
    let h: i64 = g.y_end + 30;

    // ---------- header and legend ----------
    text(
        &mut bg,
        X0 as f64,
        46.0,
        &layout.title,
        "24",
        "start",
        "700",
        INK,
        FONT,
        false,
    );
    if let Some(sub) = &layout.subtitle {
        text(
            &mut bg, X0 as f64, 72.0, sub, "13", "start", "400", "#52606D", FONT, false,
        );
    }

    let (mut lx, ly): (i64, i64) = (X0, 104);
    for (kind, label) in [
        (Some(Kind::Human), "User input"),
        (Some(Kind::System), "Process"),
        (None, "Decision"),
        (Some(Kind::Outcome), "Outcome"),
        (Some(Kind::Stop), "Not accepted"),
        (Some(Kind::Question), "Open question"),
    ] {
        match kind {
            None => bg.push(format!(
                "<polygon points=\"{lx},{ly} {},{} {},{ly} {},{}\" fill=\"#FFF3CF\" stroke=\"#C6951A\" stroke-width=\"1.5\"/>",
                lx + 23,
                ly - 13,
                lx + 46,
                lx + 23,
                ly + 13
            )),
            Some(k) => {
                let dash = if k == Kind::Question { " stroke-dasharray=\"5 4\"" } else { "" };
                boxed(&mut bg, k, lx as f64, (ly - 12) as f64, 46.0, 24.0, dash);
                if k == Kind::Human {
                    badge(&mut bg, (lx + 13) as f64, ly as f64 + 2.0, 0.8);
                }
            }
        }
        text(
            &mut bg,
            (lx + 54) as f64,
            ly as f64 + 4.5,
            label,
            "12",
            "start",
            "400",
            DARK,
            FONT,
            false,
        );
        lx = py_round(lx as f64 + 54.0 + clen(label) as f64 * 6.6 + 26.0);
    }
    lx = py_round(lx as f64 + chip(&mut bg, lx as f64, ly as f64, "UAC 1.2", PURPLE) + 8.0);
    text(
        &mut bg,
        lx as f64,
        ly as f64 + 4.5,
        "UAC that states the step",
        "12",
        "start",
        "400",
        DARK,
        FONT,
        false,
    );
    lx = py_round(lx as f64 + 24.0 * 6.6 + 26.0);
    lx = py_round(lx as f64 + chip(&mut bg, lx as f64, ly as f64, "Q1", ORANGE) + 8.0);
    text(
        &mut bg,
        lx as f64,
        ly as f64 + 4.5,
        "Question number",
        "12",
        "start",
        "400",
        DARK,
        FONT,
        false,
    );
    if layout.nodes.iter().any(|n| n.existing.is_some()) {
        lx = py_round(lx as f64 + 15.0 * 6.6 + 26.0);
        lx = py_round(lx as f64 + chip(&mut bg, lx as f64, ly as f64, "Existing", GREY) + 8.0);
        text(
            &mut bg,
            lx as f64,
            ly as f64 + 4.5,
            "In the product today, no UAC",
            "12",
            "start",
            "400",
            DARK,
            FONT,
            false,
        );
        w = w.max(py_round(lx as f64 + 28.0 * 6.6 + 30.0));
    }

    // ---------- lanes ----------
    let band_x = band_x(layout.lanes_from_col);
    for (i, (title, first, last)) in layout.lanes.iter().enumerate() {
        let (y0, y1) = lane_span(&g, *first, *last);
        let (fill, stroke) = [("#F8FAFF", "#C5D6F5"), ("#F8FCF9", "#C4E3CE")][i % 2];
        bg.push(format!(
            "<rect x=\"{band_x}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"10\" fill=\"{fill}\" \
             stroke=\"{stroke}\" stroke-width=\"1.2\"/>",
            f1(y0),
            w - 20 - band_x,
            f1(y1 - y0)
        ));
        bg.push(format!(
            "<circle cx=\"{}\" cy=\"{}\" r=\"10\" fill=\"#374151\"/>",
            band_x + 25,
            f1(y0 + 18.0)
        ));
        text(
            &mut bg,
            (band_x + 25) as f64,
            y0 + 22.0,
            &(i + 1).to_string(),
            "11",
            "middle",
            "700",
            WHITE,
            FONT,
            false,
        );
        text(
            &mut bg,
            (band_x + 42) as f64,
            y0 + 22.5,
            title,
            "13",
            "start",
            "700",
            DARK,
            FONT,
            false,
        );
    }

    // ---------- nodes ----------
    for p in &g.nodes {
        let n = p.node;
        let (cx, cy, kind) = (p.cx, p.cy, n.kind);
        let mut label = n.label.clone();
        let mut room = BW - 16;
        let (bw2, dh2, bh2) = (BW as f64 / 2.0, DH as f64 / 2.0, BH as f64 / 2.0);
        if kind == Kind::Decision {
            shapes.push(format!(
                "<polygon points=\"{},{} {},{} {},{} {},{}\" fill=\"#FFF3CF\" stroke=\"#C6951A\" stroke-width=\"1.5\"/>",
                py_float(cx - bw2),
                py_float(cy),
                py_float(cx),
                py_float(cy - dh2),
                py_float(cx + bw2),
                py_float(cy),
                py_float(cx),
                py_float(cy + dh2)
            ));
            t(&mut shapes, cx, cy + 4.5, &label);
            room = BW - 56;
        } else {
            let dash = if kind == Kind::Question || n.existing.is_some() {
                " stroke-dasharray=\"5 4\""
            } else {
                ""
            };
            boxed(&mut shapes, kind, cx - bw2, cy - bh2, BW as f64, BH as f64, dash);
            if kind == Kind::Human {
                badge(&mut shapes, cx - bw2 + 18.0, cy + 9.0, 1.0);
                t(&mut shapes, cx + 11.0, cy + 10.5, &label);
                room = BW - 46;
            } else if kind == Kind::Question {
                let qs: Vec<String> = n.q.iter().map(py_str).collect();
                label = format!("Q{}  {}", qs.join(", Q"), label);
                text(
                    &mut shapes,
                    cx,
                    cy + 4.5,
                    &label,
                    "13",
                    "middle",
                    "600",
                    "#9A3B05",
                    FONT,
                    false,
                );
            } else {
                t(&mut shapes, cx, cy + 4.5, &label);
            }
        }
        if clen(&label) as f64 * 6.5 > room as f64 {
            warnings.push(format!(
                "node {}: label is too long for the shape ({} characters)",
                n.id,
                clen(&label)
            ));
        }

        for (i, detail) in n.note.iter().enumerate() {
            text(
                &mut shapes,
                cx,
                cy + p.hh + 15.0 + (i as i64 * 14) as f64,
                detail,
                "11",
                "middle",
                "400",
                GREY,
                MONO,
                false,
            );
            if clen(detail) as f64 * 6.1 > (CW - 8) as f64 {
                warnings.push(format!(
                    "node {}: note is too long ({} characters)",
                    n.id,
                    clen(detail)
                ));
            }
        }

        if kind != Kind::Question {
            let u = if n.existing.is_some() {
                "Existing".to_string()
            } else {
                uac_text(&n.uac)
            };
            let limit: f64 = if kind == Kind::Decision {
                chip(&mut top, cx - 30.0 - chip_w(&u), cy - 30.0, &u, PURPLE);
                120.0
            } else {
                let fill = if n.existing.is_some() { GREY } else { PURPLE };
                // A User input's top edge slopes, so its left chip rides the slope.
                let on_slope = if kind == Kind::Human {
                    BH as f64 * SLOPE * (1.0 - (6.0 + chip_w(&u) / 2.0) / BW as f64)
                } else {
                    0.0
                };
                chip(&mut top, cx - bw2 + 6.0, cy - bh2 + on_slope, &u, fill);
                (BW - 12 - 34 * n.q.len() as i64) as f64
            };
            if chip_w(&u) > limit {
                warnings.push(format!("node {}: UAC tag is too wide ({u})", n.id));
            }
            let (mut fx, fy) = if kind == Kind::Decision {
                (cx + 30.0, cy - 30.0)
            } else {
                (cx + bw2 - 6.0, cy - bh2)
            };
            let flags: Vec<&Value> = if kind == Kind::Decision {
                n.q.iter().collect()
            } else {
                n.q.iter().rev().collect()
            };
            for q in flags {
                let tag = format!("Q{}", py_str(q));
                let wq = chip_w(&tag);
                if kind == Kind::Decision {
                    chip(&mut top, fx, fy, &tag, ORANGE);
                    fx += wq + 4.0;
                } else {
                    fx -= wq;
                    chip(&mut top, fx, fy, &tag, ORANGE);
                    fx -= 4.0;
                }
            }
        }
    }

    // ---------- edges ----------
    let mut outgoing: Vec<(&str, Vec<bool>)> = layout
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), vec![]))
        .collect();
    let mut incoming: Vec<usize> = vec![0; layout.nodes.len()];
    let pos = |id: &str| layout.nodes.iter().position(|n| n.id == id).unwrap();
    for e in &layout.edges {
        outgoing[pos(&e.from)].1.push(e.label.is_some());
        incoming[pos(&e.to)] += 1;
        let pts = route(&g, e, &mut warnings);
        let d: Vec<String> = pts
            .iter()
            .map(|&(x, y): &Pt| format!("{},{}", f1(x), f1(y)))
            .collect();
        lines.push(format!(
            "<polyline points=\"{}\" fill=\"none\" stroke=\"{LINE}\" stroke-width=\"1.6\" marker-end=\"url(#arr)\"/>",
            d.join(" ")
        ));
        if let Some(label) = &e.label {
            let (x, y, anchor) = label_at(&pts);
            text(&mut top, x, y, label, "12", anchor, "600", DARK, FONT, true);
        }
    }

    let starts: Vec<&str> = layout
        .nodes
        .iter()
        .zip(&incoming)
        .filter(|(_, c)| **c == 0)
        .map(|(n, _)| n.id.as_str())
        .collect();
    if starts.len() != 1 {
        warnings.push(format!(
            "every journey should start from one first point; nodes with no line in: {}",
            starts.join(", ")
        ));
    }
    for (n, (_, outs)) in layout.nodes.iter().zip(&outgoing) {
        if n.kind == Kind::Decision && (outs.len() < 2 || outs.iter().any(|labelled| !labelled)) {
            warnings.push(format!(
                "decision {}: needs two or more branches, each with a label",
                n.id
            ));
        }
        if !matches!(n.kind, Kind::Outcome | Kind::Stop | Kind::Question) && outs.is_empty() {
            warnings.push(format!(
                "node {}: the flow stops here without an outcome",
                n.id
            ));
        }
    }

    let mut svg: Vec<String> = vec![
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\">"),
        format!(
            "<defs><marker id=\"arr\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"8\" markerHeight=\"8\" \
             orient=\"auto-start-reverse\"><path d=\"M0,0 L10,5 L0,10 Z\" fill=\"{LINE}\"/></marker></defs>"
        ),
        format!("<rect width=\"{w}\" height=\"{h}\" fill=\"#FFFFFF\"/>"),
    ];
    svg.extend(bg);
    svg.extend(lines);
    svg.extend(shapes);
    svg.extend(top);
    svg.push("</svg>".to_string());

    Drawn {
        svg: svg.join("\n"),
        width: w,
        height: h,
        steps: layout
            .nodes
            .iter()
            .filter(|n| n.kind != Kind::Question)
            .count(),
        existing: layout.nodes.iter().filter(|n| n.existing.is_some()).count(),
        lines: layout.edges.len(),
        warnings,
    }
}
