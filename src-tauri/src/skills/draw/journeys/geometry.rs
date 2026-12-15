//! The journeys layout as data: the same placement and routing that draw the
//! wiki picture (`route.rs`), handed to the screen so it draws the same
//! layout rather than a second one of its own. Only the row height differs:
//! the screen's rows are `SCREEN_RH` tall, the picture's `RH`.

use serde::Serialize;

use super::route::{band_x, base_width, label_at, lane_span, route, Grid};
use super::validate::{Kind, Layout};
use crate::skills::draw::pyfmt::py_str;

/// `TOP - 16`: the picture's title and legend band is left off the screen, so
/// every `y` here is the SVG's `y` less this.
pub const ORIGIN_Y: f64 = 116.0;
/// `LANE_HEAD - 6`: a lane's top to its first row's top.
pub const LANE_TITLE: f64 = 38.0;
/// The screen's row height. The wiki picture keeps `RH` (150), the skill's
/// own spacing; the screen packs rows closer so a journey reads at a glance.
/// A decision (84 tall) plus its chips still fits with room for the edge labels.
pub const SCREEN_RH: i64 = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum JourneyKind {
    Human,
    System,
    Decision,
    Outcome,
    Stop,
    Question,
}

impl From<Kind> for JourneyKind {
    fn from(k: Kind) -> Self {
        match k {
            Kind::Human => JourneyKind::Human,
            Kind::System => JourneyKind::System,
            Kind::Decision => JourneyKind::Decision,
            Kind::Outcome => JourneyKind::Outcome,
            Kind::Stop => JourneyKind::Stop,
            Kind::Question => JourneyKind::Question,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct JourneyPoint {
    pub x: f64,
    pub y: f64,
}

/// One grid row: its top and its height.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct JourneyRow {
    pub y: f64,
    pub h: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct JourneyLane {
    pub number: u32,
    pub title: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub head: f64,
    pub first_row: u32,
    pub last_row: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct JourneyNode {
    pub id: String,
    pub kind: JourneyKind,
    pub label: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub col: u32,
    pub row: u32,
    pub lane: Option<u32>,
    pub uac: Vec<String>,
    pub q: Vec<String>,
    pub existing: Option<String>,
    pub note: Vec<String>,
}

/// An edge's label: `anchor` is "middle" or "start".
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct JourneyLabel {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub anchor: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct JourneyEdge {
    pub from: String,
    pub to: String,
    pub points: Vec<JourneyPoint>,
    pub label: Option<JourneyLabel>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct JourneyGeometry {
    pub title: String,
    pub subtitle: Option<String>,
    pub width: f64,
    pub height: f64,
    pub rows: Vec<JourneyRow>,
    pub lanes: Vec<JourneyLane>,
    pub nodes: Vec<JourneyNode>,
    pub edges: Vec<JourneyEdge>,
}

/// Places a validated layout for the screen. Nodes, rows, lanes and routes are
/// the ones the wiki picture draws with rows `SCREEN_RH` tall, moved up by
/// `ORIGIN_Y`; edges keep the layout's order
/// and nodes come in reading order (lane by lane, then row, then column).
///
/// The width is the picture's before its legend: when an "Existing" step
/// widens the SVG to fit its legend entry, the screen's lanes are narrower
/// than the SVG's, since that band is left off the screen.
pub fn place(layout: &Layout) -> JourneyGeometry {
    place_rows(layout, SCREEN_RH)
}

/// `place` with rows `rh` tall: `route::RH` gives exactly the wiki picture's layout.
pub fn place_rows(layout: &Layout, rh: i64) -> JourneyGeometry {
    let g = Grid::with_rows(layout, rh);
    let width = base_width(&g) as f64;
    let height = (g.y_end + 30) as f64 - ORIGIN_Y;
    let band = band_x(layout.lanes_from_col);

    let rows = g
        .row_y
        .iter()
        .map(|cy| JourneyRow {
            y: cy - rh as f64 / 2.0 - ORIGIN_Y,
            h: rh as f64,
        })
        .collect();

    let lanes = layout
        .lanes
        .iter()
        .enumerate()
        .map(|(i, (title, first, last))| {
            let (y0, y1) = lane_span(&g, *first, *last);
            JourneyLane {
                number: i as u32 + 1,
                title: title.clone(),
                x: band as f64,
                y: y0 - ORIGIN_Y,
                w: width - 20.0 - band as f64,
                h: y1 - y0,
                head: LANE_TITLE,
                first_row: *first as u32,
                last_row: *last as u32,
            }
        })
        .collect();

    // Lanes by first row: a row inside the i-th gets rank 2i+1, a row in none
    // gets twice the number of lanes that start above it.
    let mut by_first: Vec<(i64, i64)> = layout.lanes.iter().map(|l| (l.1, l.2)).collect();
    by_first.sort_by_key(|l| l.0);
    let rank = |row: i64| -> usize {
        match by_first.iter().position(|(a, b)| *a <= row && row <= *b) {
            Some(i) => 2 * i + 1,
            None => 2 * by_first.iter().filter(|l| l.0 < row).count(),
        }
    };

    let mut nodes: Vec<(usize, JourneyNode)> = g
        .nodes
        .iter()
        .map(|p| {
            let n = p.node;
            let lane = if n.col >= layout.lanes_from_col {
                layout
                    .lanes
                    .iter()
                    .position(|l| l.1 <= n.row && n.row <= l.2)
                    .map(|i| i as u32)
            } else {
                None
            };
            (
                rank(n.row),
                JourneyNode {
                    id: n.id.clone(),
                    kind: n.kind.into(),
                    label: n.label.clone(),
                    x: p.cx - p.hw,
                    y: p.cy - p.hh - ORIGIN_Y,
                    w: 2.0 * p.hw,
                    h: 2.0 * p.hh,
                    col: n.col as u32,
                    row: n.row as u32,
                    lane,
                    uac: n.uac.clone(),
                    q: n.q.iter().map(py_str).collect(),
                    existing: n.existing.clone(),
                    note: n.note.clone(),
                },
            )
        })
        .collect();
    nodes.sort_by_key(|(r, n)| (*r, n.row, n.col));
    let nodes = nodes.into_iter().map(|(_, n)| n).collect();

    let edges = layout
        .edges
        .iter()
        .map(|e| {
            let pts = route(&g, e, &mut Vec::new());
            let label = e.label.as_ref().map(|text| {
                let (x, y, anchor) = label_at(&pts);
                JourneyLabel {
                    text: text.clone(),
                    x,
                    y: y - ORIGIN_Y,
                    anchor: anchor.to_string(),
                }
            });
            JourneyEdge {
                from: e.from.clone(),
                to: e.to.clone(),
                points: pts
                    .iter()
                    .map(|&(x, y)| JourneyPoint { x, y: y - ORIGIN_Y })
                    .collect(),
                label,
            }
        })
        .collect();

    JourneyGeometry {
        title: layout.title.clone(),
        subtitle: layout.subtitle.clone(),
        width,
        height,
        rows,
        lanes,
        nodes,
        edges,
    }
}
