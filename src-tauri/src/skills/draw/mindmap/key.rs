//! The mind map's key as items: one small picture and one label each, in the
//! legend's order, drawn with the legend's own helpers. The Design tab shows
//! them in its toolbar, so the map itself can be drawn without a legend.

use serde::Serialize;

use super::layout::{tag_w, ADO_W, PRIO_W};
use super::svg::{ado_tag, chip, priority_tag, tag_mark, WHITE};
use crate::skills::draw::palette::{FONT, LAYER, SCENARIO, TYPES};
use crate::skills::draw::pyfmt::{chip_w, text};

/// One entry of the key: a complete small SVG on its own white ground, and what it means.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct MapKeyItem {
    pub swatch: String,
    pub label: String,
}

/// Room kept around a swatch's content, in pixels (half on each side).
const PAD: f64 = 4.0;

/// Wrap drawn parts into a complete SVG sized to `w` x `h` of content plus the padding.
fn swatch(parts: &[String], w: f64, h: f64) -> String {
    let (w, h) = ((w + PAD).ceil() as i64, (h + PAD).ceil() as i64);
    let mut svg = vec![
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\">"),
        format!("<rect width=\"{w}\" height=\"{h}\" fill=\"{WHITE}\"/>"),
    ];
    svg.extend(parts.iter().cloned());
    svg.push("</svg>".to_string());
    svg.join("\n")
}

fn item(label: &str, swatch: String) -> MapKeyItem {
    MapKeyItem { swatch, label: label.to_string() }
}

fn shape(fill: &str, stroke: &str) -> String {
    let half = PAD / 2.0;
    let body = vec![format!(
        "<rect x=\"{half}\" y=\"{half}\" width=\"46\" height=\"24\" rx=\"6\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"1.5\"/>"
    )];
    swatch(&body, 46.0, 24.0)
}

/// A one-row swatch: `draw` puts its marks at the given x and row centre and returns their width.
fn row(draw: impl FnOnce(&mut Vec<String>, f64, f64) -> f64) -> String {
    let half = PAD / 2.0;
    let mut body = Vec::new();
    let w = draw(&mut body, half, half + 8.0);
    swatch(&body, w, 16.0)
}

fn kind(name: &str, fill: &str, stroke: &str) -> String {
    let half = PAD / 2.0;
    let ly = half + 14.0;
    let mut body = vec![format!(
        "<polyline points=\"{half},{ly} {},{ly}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"1.8\"/>",
        half + 64.0
    )];
    text(&mut body, half + 4.0, ly - 5.0, name, "11", "start", "700", stroke, FONT, false);
    body.push(format!(
        "<rect x=\"{}\" y=\"{}\" width=\"30\" height=\"22\" rx=\"6\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"1.2\"/>",
        half + 64.0,
        ly - 11.0
    ));
    swatch(&body, 94.0, 25.0)
}

/// The key, in the legend's order.
pub fn key_items() -> Vec<MapKeyItem> {
    let mut out = vec![
        item("Functional layer", shape(LAYER.0, LAYER.1)),
        item("Test scenario", shape(SCENARIO.0, SCENARIO.1)),
        item(
            "UAC for every test case after that branch",
            row(|b, x, y| {
                chip(b, x, y, "UAC 1.2");
                chip_w("UAC 1.2")
            }),
        ),
        item(
            "Priority of the test case",
            row(|b, x, y| {
                let mut at = x;
                for p in ["1", "2", "3"] {
                    priority_tag(b, at, y, p);
                    at += PRIO_W as f64 + 4.0;
                }
                at - 4.0 - x
            }),
        ),
    ];
    for (name, (fill, stroke)) in TYPES {
        let label = format!("{} test case", name[..1].to_uppercase() + &name[1..]);
        out.push(MapKeyItem { swatch: kind(name, fill, stroke), label });
    }
    out.push(item(
        "Not in ADO yet",
        row(|b, x, y| {
            ado_tag(b, x, y, None);
            ADO_W as f64
        }),
    ));
    out.push(item(
        "Test case ID in ADO",
        row(|b, x, y| {
            ado_tag(b, x, y, Some("12345"));
            ADO_W as f64
        }),
    ));
    out.push(item(
        "Tag of the test case, to its right",
        row(|b, x, y| {
            tag_mark(b, x, y, "smoke");
            tag_w("smoke")
        }),
    ));
    out
}
