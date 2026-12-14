//! The drawing half of `mindkit.py`: branches, nodes, header, legend and the
//! document, in the script's order with its number formats.
//!
//! The SVG grows with the file: one 28-pixel row per test case, a few more per
//! middle node, and a width fixed by the nesting depth (at most 32 levels).

use serde_json::Value;

use super::layout::{
    build_root, columns, height, place, tag_w, tags_width, Columns, Mid, ADO_W, ID_W, LAYER_H, LEAF_H,
    LEAF_W, PRIO_W, ROOT_H, SCEN_H, STUB, TAG_GAP, TAG_SEP, TOP, X0,
};
use super::spec::own_tags;
use super::validate::Checked;
use crate::skills::draw::palette::{FONT, GREY, INK, LAYER, LINE, MONO, PURPLE, SCENARIO, TYPES};
use crate::skills::draw::pyfmt::{chip_w, clen, f1, py_round, py_str, text, truthy, uac_text};

pub struct DrawnMap {
    pub svg: String,
    pub width: i64,
    pub height: i64,
    pub total: usize,
    pub with_ado: usize,
    /// The drawing warnings only, in the script's order.
    pub warnings: Vec<String>,
}

pub(super) const WHITE: &str = "#FFFFFF";

pub(super) fn chip(layer: &mut Vec<String>, x: f64, yc: f64, label: &str) -> f64 {
    let w = chip_w(label);
    layer.push(format!(
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"16\" rx=\"8\" fill=\"{PURPLE}\" \
         stroke=\"#FFFFFF\" stroke-width=\"2\"/>",
        f1(x),
        f1(yc - 8.0),
        f1(w)
    ));
    text(layer, x + w / 2.0, yc + 3.5, label, "10", "middle", "700", WHITE, FONT, false);
    w
}

/// `tag_mark`: a tag of the test case, an outlined pill in grey, so it stays
/// behind the kind and the UAC colours. Returns the pill's width.
pub(super) fn tag_mark(layer: &mut Vec<String>, x: f64, yc: f64, label: &str) -> f64 {
    let w = tag_w(label);
    layer.push(format!(
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"16\" rx=\"8\" fill=\"#FFFFFF\" stroke=\"{GREY}\" stroke-width=\"1\"/>",
        f1(x),
        f1(yc - 8.0),
        f1(w)
    ));
    text(layer, x + w / 2.0, yc + 3.5, label, "10", "middle", "600", GREY, FONT, false);
    w
}

pub(super) fn priority_tag(layer: &mut Vec<String>, x: f64, yc: f64, priority: &str) {
    let solid = priority == "1";
    layer.push(format!(
        "<rect x=\"{}\" y=\"{}\" width=\"{PRIO_W}\" height=\"16\" rx=\"4\" fill=\"{}\" stroke=\"{INK}\" \
         stroke-width=\"1\"/>",
        f1(x),
        f1(yc - 8.0),
        if solid { INK } else { WHITE }
    ));
    text(
        layer,
        x + PRIO_W as f64 / 2.0,
        yc + 3.5,
        &format!("P{priority}"),
        "10",
        "middle",
        "700",
        if solid { WHITE } else { INK },
        MONO,
        false,
    );
}

pub(super) fn ado_tag(layer: &mut Vec<String>, x: f64, yc: f64, ado: Option<&str>) {
    match ado {
        Some(a) => {
            layer.push(format!(
                "<rect x=\"{}\" y=\"{}\" width=\"{ADO_W}\" height=\"16\" rx=\"4\" fill=\"{INK}\"/>",
                f1(x),
                f1(yc - 8.0)
            ));
            text(
                layer,
                x + ADO_W as f64 / 2.0,
                yc + 3.5,
                &format!("ADO {a}"),
                "10",
                "middle",
                "700",
                WHITE,
                MONO,
                false,
            );
        }
        None => {
            layer.push(format!(
                "<rect x=\"{}\" y=\"{}\" width=\"{ADO_W}\" height=\"16\" rx=\"4\" fill=\"#FFFFFF\" \
                 stroke=\"#9AA5B1\" stroke-width=\"1\" stroke-dasharray=\"3 3\"/>",
                f1(x),
                f1(yc - 8.0)
            ));
            text(layer, x + ADO_W as f64 / 2.0, yc + 3.5, "ADO ID", "10", "middle", "400", "#7B8794", MONO, false);
        }
    }
}

struct Drawer {
    cols: Columns,
    lines: Vec<String>,
    shapes: Vec<String>,
    top: Vec<String>,
    warnings: Vec<String>,
    total: usize,
}

impl Drawer {
    fn trunk(&mut self, x_from: f64, x_trunk: f64, cy: f64, ys: &[f64]) {
        self.lines.push(format!(
            "<polyline points=\"{},{} {},{}\" fill=\"none\" stroke=\"{LINE}\" stroke-width=\"1.6\"/>",
            f1(x_from),
            f1(cy),
            f1(x_trunk),
            f1(cy)
        ));
        let far = ys.first().map(|y| (y - cy).abs() > 0.5).unwrap_or(false);
        if ys.len() > 1 || far {
            let lo = ys.iter().copied().fold(cy, f64::min);
            let hi = ys.iter().copied().fold(cy, f64::max);
            self.lines.push(format!(
                "<polyline points=\"{},{} {},{}\" fill=\"none\" stroke=\"{LINE}\" stroke-width=\"1.6\" \
                 stroke-linecap=\"round\"/>",
                f1(x_trunk),
                f1(lo),
                f1(x_trunk),
                f1(hi)
            ));
        }
    }

    fn draw(&mut self, node: &Mid, depth: usize) {
        let x = self.cols.x_at(depth);
        let w = self.cols.w_at(depth);
        let (xf, wf, cy) = (x as f64, w as f64, node.cy);
        let label = node.label.as_str();
        let room = if depth == 0 {
            self.shapes.push(format!(
                "<rect x=\"{x}\" y=\"{}\" width=\"{w}\" height=\"{ROOT_H}\" rx=\"22\" fill=\"{INK}\"/>",
                f1(cy - ROOT_H as f64 / 2.0)
            ));
            text(&mut self.shapes, xf + wf / 2.0, cy - 1.0, label, "15", "middle", "700", WHITE, FONT, false);
            text(
                &mut self.shapes,
                xf + wf / 2.0,
                cy + 16.0,
                &format!("{} test cases", self.total),
                "11",
                "middle",
                "400",
                "#CBD2D9",
                FONT,
                false,
            );
            w - 24
        } else if depth == 1 {
            self.shapes.push(format!(
                "<rect x=\"{x}\" y=\"{}\" width=\"{w}\" height=\"{LAYER_H}\" rx=\"6\" fill=\"{}\" stroke=\"{}\" \
                 stroke-width=\"1.5\"/>",
                f1(cy - LAYER_H as f64 / 2.0),
                LAYER.0,
                LAYER.1
            ));
            text(&mut self.shapes, xf + wf / 2.0, cy + 4.5, label, "13", "middle", "600", INK, FONT, false);
            w - 16
        } else {
            self.shapes.push(format!(
                "<rect x=\"{x}\" y=\"{}\" width=\"{w}\" height=\"{SCEN_H}\" rx=\"6\" fill=\"{}\" stroke=\"{}\" \
                 stroke-width=\"1.5\"/>",
                f1(cy - SCEN_H as f64 / 2.0),
                SCENARIO.0,
                SCENARIO.1
            ));
            text(&mut self.shapes, xf + wf / 2.0, cy + 4.5, label, "12.5", "middle", "600", INK, FONT, false);
            w - 16
        };
        if clen(label) as f64 * 7.2 > room as f64 {
            self.warnings.push(format!(
                "{label}: name is too long for the shape ({} characters)",
                clen(label)
            ));
        }

        let x_from = xf + wf;
        let x_trunk = x_from + STUB as f64;
        let leaf_x = self.cols.leaf_x;
        if depth > 0 && !node.cases.is_empty() {
            let ys: Vec<f64> = node.cases.iter().map(|c| c.cy).collect();
            self.trunk(x_from, x_trunk, cy, &ys);
            for c in &node.cases {
                let ctype = c.obj.get("type").map(py_str).unwrap_or_default();
                let (fill, stroke) = TYPES
                    .iter()
                    .find(|(n, _)| *n == ctype)
                    .map(|(_, v)| *v)
                    .unwrap_or(("#FFFFFF", INK));
                let y = c.cy;
                let id = c.obj.get("id").map(py_str).unwrap_or_default();
                let title = c.obj.get("title").map(py_str).unwrap_or_default();
                self.lines.push(format!(
                    "<polyline points=\"{},{} {leaf_x},{}\" fill=\"none\" stroke=\"{stroke}\" \
                     stroke-width=\"1.8\"/>",
                    f1(x_trunk),
                    f1(y),
                    f1(y)
                ));
                text(&mut self.top, x_trunk + 8.0, y - 5.0, &ctype, "11", "start", "700", stroke, FONT, true);
                if let Some(Value::Array(own)) = c.obj.get("uac").filter(|v| truthy(Some(v))) {
                    let own: Vec<String> = own.iter().map(py_str).collect();
                    let u = uac_text(&own);
                    chip(&mut self.top, leaf_x as f64 - 10.0 - chip_w(&u), y, &u);
                    if chip_w(&u) > leaf_x as f64 - x_trunk - 70.0 {
                        self.warnings
                            .push(format!("{id}: UAC tag is too wide for the branch ({u})"));
                    }
                }
                self.shapes.push(format!(
                    "<rect x=\"{leaf_x}\" y=\"{}\" width=\"{LEAF_W}\" height=\"{LEAF_H}\" rx=\"6\" fill=\"{fill}\" \
                     stroke=\"{stroke}\" stroke-width=\"1.2\"/>",
                    f1(y - LEAF_H as f64 / 2.0)
                ));
                let lx = leaf_x as f64;
                text(&mut self.shapes, lx + 10.0, y + 4.0, &id, "11", "start", "700", INK, MONO, false);
                text(
                    &mut self.shapes,
                    lx + 10.0 + ID_W as f64,
                    y + 4.2,
                    &title,
                    "12",
                    "start",
                    "400",
                    INK,
                    FONT,
                    false,
                );
                let prio = c.obj.get("priority").map(py_str).unwrap_or_default();
                priority_tag(&mut self.shapes, lx + (LEAF_W - ADO_W - PRIO_W - 8) as f64, y, &prio);
                let ado = c.obj.get("ado").filter(|v| truthy(Some(v))).map(py_str);
                ado_tag(&mut self.shapes, lx + (LEAF_W - ADO_W - 4) as f64, y, ado.as_deref());
                let mut tx = lx + (LEAF_W + TAG_GAP) as f64;
                for t in own_tags(c.obj) {
                    tx += tag_mark(&mut self.shapes, tx, y, t) + TAG_SEP as f64;
                }
                if clen(&title) as f64 * 6.3 > (LEAF_W - ID_W - ADO_W - PRIO_W - 28) as f64 {
                    self.warnings
                        .push(format!("{id}: title is too long ({} characters)", clen(&title)));
                }
            }
        } else {
            let ys: Vec<f64> = node.kids.iter().map(|k| k.cy).collect();
            self.trunk(x_from, x_trunk, cy, &ys);
            let kx = self.cols.x_at(depth + 1);
            for k in &node.kids {
                let y = k.cy;
                self.lines.push(format!(
                    "<polyline points=\"{},{} {kx},{}\" fill=\"none\" stroke=\"{LINE}\" stroke-width=\"1.6\"/>",
                    f1(x_trunk),
                    f1(y),
                    f1(y)
                ));
                if !k.uac.is_empty() {
                    let u = uac_text(&k.uac);
                    chip(&mut self.top, (x_trunk + kx as f64) / 2.0 - chip_w(&u) / 2.0, y, &u);
                    if chip_w(&u) > kx as f64 - x_trunk - 10.0 {
                        self.warnings
                            .push(format!("{}: UAC tag is too wide for the branch ({u})", k.label));
                    }
                }
                self.draw(k, depth + 1);
            }
        }
    }
}

/// `legend_text`: draws the text and returns the x where the next item starts.
fn legend_text(head: &mut Vec<String>, x: f64, y: f64, s: &str) -> f64 {
    text(head, x, y + 4.5, s, "12", "start", "400", "#374151", FONT, false);
    py_round(x + clen(s) as f64 * 6.6 + 26.0) as f64
}

fn legend(head: &mut Vec<String>) {
    let (mut lx, ly) = (X0 as f64, 104.0);
    for ((fill, stroke), label) in [(LAYER, "Functional layer"), (SCENARIO, "Test scenario")] {
        head.push(format!(
            "<rect x=\"{}\" y=\"{}\" width=\"46\" height=\"24\" rx=\"6\" fill=\"{fill}\" stroke=\"{stroke}\" \
             stroke-width=\"1.5\"/>",
            lx as i64,
            (ly - 12.0) as i64
        ));
        lx = legend_text(head, lx + 54.0, ly, label);
    }
    let w = chip(head, lx, ly, "UAC 1.2");
    lx = py_round(lx + w + 8.0) as f64;
    lx = legend_text(head, lx, ly, "UAC for every test case after that branch");
    for p in ["1", "2", "3"] {
        priority_tag(head, lx, ly, p);
        lx += PRIO_W as f64 + 4.0;
    }
    legend_text(head, lx + 4.0, ly, "Priority of the test case");

    let (mut lx, ly) = (X0 as f64, 136.0);
    for (kind, (fill, stroke)) in TYPES {
        head.push(format!(
            "<polyline points=\"{},{} {},{}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"1.8\"/>",
            lx as i64,
            ly as i64,
            lx as i64 + 64,
            ly as i64
        ));
        text(head, lx + 4.0, ly - 5.0, kind, "11", "start", "700", stroke, FONT, false);
        head.push(format!(
            "<rect x=\"{}\" y=\"{}\" width=\"30\" height=\"22\" rx=\"6\" fill=\"{fill}\" stroke=\"{stroke}\" \
             stroke-width=\"1.2\"/>",
            lx as i64 + 64,
            ly as i64 - 11
        ));
        lx += 112.0;
    }
    lx = legend_text(head, lx, ly, "Kind of test case, written on its branch");
    ado_tag(head, lx, ly, None);
    lx = legend_text(head, lx + ADO_W as f64 + 8.0, ly, "Not in ADO yet");
    ado_tag(head, lx, ly, Some("12345"));
    lx = legend_text(head, lx + ADO_W as f64 + 8.0, ly, "Test case ID in ADO");
    lx = py_round(lx + tag_mark(head, lx, ly, "smoke") + 8.0) as f64;
    legend_text(head, lx, ly, "Tag of the test case, to its right");
}

/// Draw the map of a checked test case file, as `mindkit.py` does.
pub fn draw_map(c: &Checked) -> DrawnMap {
    draw_inner(c, true)
}

/// The same drawing without the legend: the title and subtitle stay, and the
/// map moves up by the legend's height, so the first branch starts 24 pixels
/// below the subtitle (or the title when there is none).
pub fn draw_map_keyless(c: &Checked) -> DrawnMap {
    draw_inner(c, false)
}

fn draw_inner(c: &Checked, with_key: bool) -> DrawnMap {
    let has_sub = c.spec.get("subtitle").filter(|v| truthy(Some(v))).is_some();
    let top = match (with_key, has_sub) {
        (true, _) => TOP,
        (false, true) => 72 + 24,
        (false, false) => 46 + 24,
    };
    let mut root = build_root(&c.spec);
    let cols = columns(c.max_depth, tags_width(&root));
    let width = cols.width;
    height(&mut root, 0);
    place(&mut root, 0, top as f64);
    let h = (top as f64 + root.h + 40.0) as i64;
    let total: usize = c.counts.iter().sum();
    let mut d = Drawer {
        cols,
        lines: Vec::new(),
        shapes: Vec::new(),
        top: Vec::new(),
        warnings: Vec::new(),
        total,
    };
    d.draw(&root, 0);

    let mut head = Vec::new();
    let title = c.spec.get("title").map(py_str).unwrap_or_else(|| "Test design".into());
    text(&mut head, X0 as f64, 46.0, &title, "24", "start", "700", INK, FONT, false);
    if let Some(sub) = c.spec.get("subtitle").filter(|v| truthy(Some(v))) {
        text(&mut head, X0 as f64, 72.0, &py_str(sub), "13", "start", "400", "#52606D", FONT, false);
    }
    if with_key {
        legend(&mut head);
    }

    let mut svg = vec![
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {h}\" width=\"{width}\" height=\"{h}\">"),
        format!("<rect width=\"{width}\" height=\"{h}\" fill=\"#FFFFFF\"/>"),
    ];
    svg.extend(head);
    svg.extend(d.lines);
    let with_ado = d
        .shapes
        .iter()
        .filter(|l| l.contains(">ADO ") && !l.contains(">ADO ID<"))
        .count();
    svg.extend(d.shapes);
    svg.extend(d.top);
    svg.push("</svg>".to_string());
    DrawnMap { svg: svg.join("\n"), width, height: h, total, with_ado, warnings: d.warnings }
}
