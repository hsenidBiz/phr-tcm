//! Grid, ports and edge routing of `flowkit.py`, line for line. Coordinates
//! stay `f64` where Python holds a float; the grid indexes are ints.

use std::collections::HashMap;

use super::validate::{Edge, Kind, Layout, Node};

pub const X0: i64 = 40;
pub const CW: i64 = 260;
pub const BW: i64 = 200;
pub const BH: i64 = 44;
pub const DH: i64 = 84;
pub const RH: i64 = 150;
pub const LANE_HEAD: i64 = 44;
pub const TOP: i64 = 132;
pub const GAP: i64 = CW - BW;
pub const CHANNEL: i64 = 58;

pub type Pt = (f64, f64);

/// A node placed on the grid (`cx`, `cy`, `hw`, `hh` of the script).
pub struct Placed<'a> {
    pub node: &'a Node,
    pub cx: f64,
    pub cy: f64,
    pub hw: f64,
    pub hh: f64,
}

impl Placed<'_> {
    fn right(&self) -> Pt {
        (self.cx + self.hw, self.cy)
    }
    fn left(&self) -> Pt {
        (self.cx - self.hw, self.cy)
    }
    fn top_of(&self) -> Pt {
        (self.cx, self.cy - self.hh)
    }
    fn bottom(&self) -> Pt {
        (self.cx, self.cy + self.hh)
    }
}

pub struct Grid<'a> {
    pub nodes: Vec<Placed<'a>>,
    index: HashMap<&'a str, usize>,
    cell: HashMap<(i64, i64), &'a str>,
    pub row_y: Vec<f64>,
    pub nrows: i64,
    pub ncols: i64,
    /// `y` after the last row (an int in the script).
    pub y_end: i64,
    /// Each row's height: `RH` for the wiki picture, less on the screen.
    pub rh: i64,
    /// Each column's pitch: `CW` for the wiki picture; the screen widens it to fit its labels.
    pub cw: i64,
}

impl<'a> Grid<'a> {
    /// The grid of a layout: its nodes, with room for each lane's heading.
    pub fn of(layout: &'a Layout) -> Grid<'a> {
        Grid::sized(layout, RH, CW)
    }

    /// The same grid with rows `rh` tall and columns `cw` apart instead of `RH` and `CW`.
    pub fn sized(layout: &'a Layout, rh: i64, cw: i64) -> Grid<'a> {
        let lane_first: Vec<i64> = layout.lanes.iter().map(|l| l.1).collect();
        Grid::new(&layout.nodes, &lane_first, rh, cw)
    }

    pub fn new(nodes: &'a [Node], lane_first: &[i64], rh: i64, cw: i64) -> Grid<'a> {
        let ncols = nodes.iter().map(|n| n.col).max().unwrap_or(0) + 1;
        let nrows = nodes.iter().map(|n| n.row).max().unwrap_or(0) + 1;
        let mut row_y = Vec::new();
        let mut y = TOP;
        for r in 0..nrows {
            if lane_first.contains(&r) {
                y += LANE_HEAD;
            }
            row_y.push(y as f64 + rh as f64 / 2.0);
            y += rh;
        }
        let mut placed = Vec::new();
        let mut index = HashMap::new();
        let mut cell = HashMap::new();
        for (i, n) in nodes.iter().enumerate() {
            placed.push(Placed {
                node: n,
                cx: (X0 + n.col * cw) as f64 + BW as f64 / 2.0,
                cy: row_y
                    .get(n.row.max(0) as usize)
                    .or(row_y.last())
                    .copied()
                    .unwrap_or(0.0),
                hw: BW as f64 / 2.0,
                hh: if n.kind == Kind::Decision {
                    DH as f64 / 2.0
                } else {
                    BH as f64 / 2.0
                },
            });
            index.insert(n.id.as_str(), i);
            cell.insert((n.col, n.row), n.id.as_str());
        }
        Grid {
            nodes: placed,
            index,
            cell,
            row_y,
            nrows,
            ncols,
            y_end: y,
            rh,
            cw,
        }
    }

    fn get(&self, id: &str) -> &Placed<'a> {
        &self.nodes[self.index[id]]
    }

    /// `grid_point(c, r)`: fractions allowed.
    fn grid_point(&self, c: f64, r: f64) -> Pt {
        let last = self.nrows - 1;
        let lo = (r.trunc() as i64).min(last).max(0);
        let hi = (lo + 1).min(last);
        let at = |i: i64| self.row_y.get(i as usize).copied().unwrap_or(0.0);
        let (ylo, yhi) = (at(lo), at(hi));
        (
            (X0 as f64) + c * self.cw as f64 + BW as f64 / 2.0,
            ylo + (yhi - ylo) * (r - lo as f64),
        )
    }

    fn blocked(&self, cells: &[(i64, i64)], e: &Edge) -> Vec<&'a str> {
        cells
            .iter()
            .filter_map(|c| self.cell.get(c).copied())
            .filter(|id| *id != e.from && *id != e.to)
            .collect()
    }
}

/// The picture's width before any legend widens it.
pub fn base_width(g: &Grid) -> i64 {
    (X0 + g.ncols * g.cw + 10).max(1340)
}

/// Where the lanes' band starts.
pub fn band_x(lanes_from_col: i64, cw: i64) -> i64 {
    X0 + lanes_from_col * cw - 16
}

/// A lane's top and bottom, from its first and last row.
pub fn lane_span(g: &Grid, first: i64, last: i64) -> (f64, f64) {
    let last_row = g.row_y.len() as i64 - 1;
    let row_at = |r: i64| {
        g.row_y
            .get(r.clamp(0, last_row.max(0)) as usize)
            .copied()
            .unwrap_or(0.0)
    };
    (
        row_at(first) - g.rh as f64 / 2.0 - LANE_HEAD as f64 + 6.0,
        row_at(last) + g.rh as f64 / 2.0 - 4.0,
    )
}

fn port(n: &Placed, toward: Pt) -> Pt {
    let (dx, dy) = (toward.0 - n.cx, toward.1 - n.cy);
    if dx.abs() * n.hh >= dy.abs() * n.hw {
        if dx >= 0.0 {
            n.right()
        } else {
            n.left()
        }
    } else if dy >= 0.0 {
        n.bottom()
    } else {
        n.top_of()
    }
}

/// `route(e)`: the polyline's points, pushing layout warnings as it goes.
pub fn route(g: &Grid, e: &Edge, warnings: &mut Vec<String>) -> Vec<Pt> {
    let (a, b) = (g.get(&e.from), g.get(&e.to));
    let (ac, ar, bc, br) = (a.node.col, a.node.row, b.node.col, b.node.row);
    let name = format!("edge {} -> {}", e.from, e.to);
    let rows_between: Vec<i64> = (ar.min(br) + 1..ar.max(br)).collect();
    if let Some(via) = &e.via {
        let mid: Vec<Pt> = via.iter().map(|&(c, r)| g.grid_point(c, r)).collect();
        let mut pts = vec![port(a, mid[0])];
        pts.extend(&mid);
        pts.push(port(b, mid[mid.len() - 1]));
        return pts;
    }
    let passes = |hit: &[&str]| hit.join(", ");
    if bc > ac && ar == br {
        let cells: Vec<_> = (ac + 1..bc).map(|c| (c, ar)).collect();
        let hit = g.blocked(&cells, e);
        if !hit.is_empty() {
            warnings.push(format!("{name}: line passes through {}", passes(&hit)));
        }
        return vec![a.right(), b.left()];
    }
    if bc > ac && a.node.kind == Kind::Decision && e.bend.is_none() {
        let mut cells: Vec<_> = rows_between.iter().map(|&r| (ac, r)).collect();
        cells.extend((ac..bc).map(|c| (c, br)));
        let hit = g.blocked(&cells, e);
        if !hit.is_empty() {
            warnings.push(format!("{name}: line passes through {}", passes(&hit)));
        }
        let start = if br > ar { a.bottom() } else { a.top_of() };
        return vec![start, (a.cx, b.cy), b.left()];
    }
    if bc > ac {
        let far_cells: Vec<_> = (ac + 1..bc).map(|c| (c, ar)).collect();
        let near_cells: Vec<_> = (ac + 1..bc).map(|c| (c, br)).collect();
        let far_hit = g.blocked(&far_cells, e);
        let near_hit = g.blocked(&near_cells, e);
        let bend: &str = match e.bend.as_deref() {
            Some(b) => b,
            None if far_hit.is_empty() => "far",
            None if near_hit.is_empty() => "near",
            None => "far",
        };
        let hit = if bend == "far" { &far_hit } else { &near_hit };
        if !hit.is_empty() {
            warnings.push(format!(
                "{name}: line passes through {}. Move a node, set bend, or use via",
                passes(hit)
            ));
        }
        let xm = if bend == "far" {
            b.left().0 - (g.cw - BW) as f64 / 2.0
        } else {
            a.right().0 + (g.cw - BW) as f64 / 2.0
        };
        return vec![a.right(), (xm, a.cy), (xm, b.cy), b.left()];
    }
    if bc == ac && ar != br {
        let cells: Vec<_> = rows_between.iter().map(|&r| (ac, r)).collect();
        let hit = g.blocked(&cells, e);
        if !hit.is_empty() {
            warnings.push(format!("{name}: line passes through {}", passes(&hit)));
        }
        return if br > ar {
            vec![a.bottom(), b.top_of()]
        } else {
            vec![a.top_of(), b.bottom()]
        };
    }
    if bc == ac {
        warnings.push(format!("{name}: a node cannot link to itself"));
        return vec![a.right(), a.right()];
    }
    // the target is to the left: loop back through the channel above the target's row
    let ych = b.cy - CHANNEL as f64;
    let (hit, start) = if ar >= br {
        let cells: Vec<_> = (br..ar).map(|r| (ac, r)).collect();
        (g.blocked(&cells, e), a.top_of())
    } else {
        let cells: Vec<_> = (ar + 1..br).map(|r| (ac, r)).collect();
        (g.blocked(&cells, e), a.bottom())
    };
    if !hit.is_empty() {
        warnings.push(format!(
            "{name}: loop passes through {}. Use via",
            passes(&hit)
        ));
    }
    vec![start, (a.cx, ych), (b.cx, ych), b.top_of()]
}

/// `label_at(pts)`: where an edge's label goes, and its anchor. `gap` is the
/// space between two columns' boxes (`GAP` in the picture).
pub fn label_at(pts: &[Pt], gap: f64) -> (f64, f64, &'static str) {
    let ((x0, y0), (x1, y1)) = (pts[0], pts[1]);
    if pts.len() > 2 && (y1 - y0).abs() < 60.0 && (pts[2].0 - x1).abs() > 120.0 {
        // a short rise into a long channel (a loop back): label the channel
        return ((x1 + pts[2].0) / 2.0, y1 - 7.0, "middle");
    }
    if (x1 - x0).abs() >= (y1 - y0).abs() {
        let sign = if x1 >= x0 { 1.0 } else { -1.0 };
        let step = (gap / 2.0).min((x1 - x0).abs() / 2.0) * sign;
        return (x0 + step, y0 - 7.0, "middle");
    }
    (x0 + 8.0, y0 + if y1 > y0 { 18.0 } else { -10.0 }, "start")
}
