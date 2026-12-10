//! "columns" and "rows" of `mindkit.py`: where each node and test case sits.
//!
//! The tree is built from a file that passed `check`, but nothing here
//! trusts that: a node that is not an object is skipped, and nothing is
//! indexed unchecked. The canvas grows with the number of test cases and
//! middle nodes in the file, and its width is fixed by the nesting depth,
//! which `check` caps at 32 levels.

use serde_json::{Map, Value};

use super::spec::own_tags;
use crate::skills::draw::pyfmt::{clen, py_round, py_str};

pub const X0: i64 = 30;
pub const TOP: i64 = 168;
pub const ROOT_W: i64 = 150;
pub const ROOT_H: i64 = 56;
pub const LAYER_W: i64 = 170;
pub const LAYER_H: i64 = 44;
pub const SCEN_W: i64 = 190;
pub const SCEN_H: i64 = 40;
pub const LEAF_W: i64 = 560;
pub const LEAF_H: i64 = 22;
pub const PITCH: i64 = 28;
pub const MID_GAP: i64 = 130;
pub const LEAF_GAP: i64 = 190;
pub const STUB: i64 = 16;
pub const ID_W: i64 = 46;
pub const ADO_W: i64 = 78;
pub const PRIO_W: i64 = 26;
/// The gap between a test case's box and its first tag, and between two tags.
pub const TAG_GAP: i64 = 12;
pub const TAG_SEP: i64 = 5;

/// Nodes deeper than this are not built (`check` refuses them anyway).
const MAX_BUILD_DEPTH: usize = 64;

/// The columns: x and width of each depth, the leaf column, the canvas width.
pub struct Columns {
    pub x: Vec<i64>,
    pub w: Vec<i64>,
    pub leaf_x: i64,
    pub width: i64,
}

impl Columns {
    pub fn x_at(&self, depth: usize) -> i64 {
        self.x.get(depth).copied().unwrap_or(X0)
    }

    pub fn w_at(&self, depth: usize) -> i64 {
        self.w.get(depth).copied().unwrap_or(SCEN_W)
    }
}

/// `tag_w`: the width of the pill of one tag.
pub fn tag_w(label: &str) -> f64 {
    clen(label) as f64 * 5.5 + 14.0
}

/// The width the tags of the widest row need: each tag and its separator.
/// The tags follow a test case's box, so the map is as wide as this row.
pub fn tags_width(root: &Mid) -> f64 {
    fn walk(node: &Mid, best: &mut f64) {
        for k in &node.kids {
            walk(k, best);
        }
        for c in &node.cases {
            let w: f64 = own_tags(c.obj).iter().map(|t| tag_w(t) + TAG_SEP as f64).sum();
            if w > *best {
                *best = w;
            }
        }
    }
    let mut best = 0.0;
    walk(root, &mut best);
    best
}

pub fn columns(max_depth: usize, tags_w: f64) -> Columns {
    let mut x = vec![X0];
    let mut w = vec![ROOT_W];
    for d in 1..=max_depth.min(MAX_BUILD_DEPTH) {
        let prev = x.last().copied().unwrap_or(X0) + w.last().copied().unwrap_or(ROOT_W);
        x.push(prev + MID_GAP);
        w.push(if d == 1 { LAYER_W } else { SCEN_W });
    }
    let leaf_x = x.last().copied().unwrap_or(X0) + w.last().copied().unwrap_or(ROOT_W) + LEAF_GAP;
    let room = if tags_w > 0.0 { TAG_GAP as f64 + tags_w - TAG_SEP as f64 } else { 0.0 };
    let width = py_round((leaf_x + LEAF_W) as f64 + room + 30.0).max(1340);
    Columns { x, w, leaf_x, width }
}

pub struct Case<'a> {
    pub obj: &'a Map<String, Value>,
    pub cy: f64,
}

/// A middle node (or the root).
pub struct Mid<'a> {
    pub label: String,
    /// The node's own `uac`, as text; empty when the key is missing or falsy.
    pub uac: Vec<String>,
    pub kids: Vec<Mid<'a>>,
    pub cases: Vec<Case<'a>>,
    inner: f64,
    pub h: f64,
    pub cy: f64,
}

fn objects(v: Option<&Value>) -> Vec<&Map<String, Value>> {
    match v {
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_object).collect(),
        _ => Vec::new(),
    }
}

fn build_node<'a>(obj: &'a Map<String, Value>, depth: usize) -> Mid<'a> {
    let label = obj.get("label").map(py_str).unwrap_or_else(|| "?".into());
    let uac = match obj.get("uac") {
        Some(Value::Array(a)) => a.iter().map(py_str).collect(),
        _ => Vec::new(),
    };
    let kids = if depth >= MAX_BUILD_DEPTH {
        Vec::new()
    } else {
        objects(obj.get("children"))
            .into_iter()
            .map(|k| build_node(k, depth + 1))
            .collect()
    };
    let cases = objects(obj.get("cases"))
        .into_iter()
        .map(|obj| Case { obj, cy: 0.0 })
        .collect();
    Mid { label, uac, kids, cases, inner: 0.0, h: 0.0, cy: 0.0 }
}

/// The root of `mindkit.py`: `{"label": spec.get("root", "Test cases"),
/// "children": spec["topics"]}`.
pub fn build_root(spec: &Value) -> Mid<'_> {
    let label = match spec.get("root") {
        Some(v) => py_str(v),
        None => "Test cases".to_string(),
    };
    let kids = objects(spec.get("topics"))
        .into_iter()
        .map(|k| build_node(k, 1))
        .collect();
    Mid { label, uac: Vec::new(), kids, cases: Vec::new(), inner: 0.0, h: 0.0, cy: 0.0 }
}

/// `gap_for`: no gap under a node holding cases; 26 under the root, 12 below.
fn gap_for(node: &Mid, depth: usize) -> f64 {
    if !node.cases.is_empty() {
        0.0
    } else if depth == 0 {
        26.0
    } else {
        12.0
    }
}

/// `height`: fills `inner` and `h` of every node.
pub fn height(node: &mut Mid, depth: usize) -> f64 {
    let inner = if depth > 0 && !node.cases.is_empty() {
        (PITCH * node.cases.len() as i64) as f64
    } else {
        let gap = gap_for(node, depth);
        let n = node.kids.len();
        let mut sum = 0.0;
        for k in node.kids.iter_mut() {
            sum += height(k, depth + 1);
        }
        sum + gap * (n.saturating_sub(1)) as f64
    };
    node.inner = inner;
    let min = (if depth == 1 { LAYER_H } else { SCEN_H } + 8) as f64;
    node.h = inner.max(min);
    node.h
}

/// `place`: fills `cy` of every node and every test case.
pub fn place(node: &mut Mid, depth: usize, y0: f64) {
    let mut y = y0 + (node.h - node.inner) / 2.0;
    let gap = gap_for(node, depth);
    let ys: Vec<f64> = if depth > 0 && !node.cases.is_empty() {
        for c in node.cases.iter_mut() {
            c.cy = y + PITCH as f64 / 2.0;
            y += PITCH as f64;
        }
        node.cases.iter().map(|c| c.cy).collect()
    } else {
        for k in node.kids.iter_mut() {
            place(k, depth + 1, y);
            y += k.h + gap;
        }
        node.kids.iter().map(|k| k.cy).collect()
    };
    node.cy = match (ys.first(), ys.last()) {
        (Some(a), Some(b)) => (a + b) / 2.0,
        _ => y0,
    };
}
