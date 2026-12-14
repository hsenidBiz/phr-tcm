//! The checked test case tree and the column geometry, as data for the
//! webview's own mind map. Reads every field exactly as the drawer does, so
//! the native map and the picture agree.

use serde::Serialize;
use serde_json::Value;

use super::layout::{build_root, columns, tags_width, Mid, LEAF_W};
use super::spec::own_tags;
use crate::skills::draw::pyfmt::{py_str, truthy};

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct MapCase {
    pub id: String,
    pub title: String,
    /// The case's `type`, as written in the file.
    pub kind: String,
    pub priority: String,
    /// Only when the case has an ADO id.
    pub ado: Option<String>,
    pub tags: Vec<String>,
    pub uac: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct MapNode {
    pub label: String,
    pub uac: Vec<String>,
    pub children: Vec<MapNode>,
    pub cases: Vec<MapCase>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct MapColumns {
    pub x: Vec<i32>,
    pub w: Vec<i32>,
    pub leaf_x: i32,
    pub leaf_w: i32,
    pub width: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct MapTree {
    pub root: MapNode,
    pub columns: MapColumns,
    pub total: u32,
}

fn node(m: &Mid) -> MapNode {
    MapNode {
        label: m.label.clone(),
        uac: m.uac.clone(),
        children: m.kids.iter().map(node).collect(),
        cases: m
            .cases
            .iter()
            .map(|c| {
                let o = c.obj;
                let text = |k: &str| o.get(k).map(py_str).unwrap_or_default();
                MapCase {
                    id: text("id"),
                    title: text("title"),
                    kind: text("type"),
                    priority: text("priority"),
                    ado: o.get("ado").filter(|v| truthy(Some(v))).map(py_str),
                    tags: own_tags(o).into_iter().map(String::from).collect(),
                    uac: match o.get("uac") {
                        Some(Value::Array(a)) if truthy(o.get("uac")) => a.iter().map(py_str).collect(),
                        _ => Vec::new(),
                    },
                }
            })
            .collect(),
    }
}

/// `max_depth` and `total` come from the check of the same spec.
pub fn map_tree(spec: &Value, max_depth: usize, total: usize) -> MapTree {
    let root = build_root(spec);
    let cols = columns(max_depth, tags_width(&root));
    MapTree {
        root: node(&root),
        columns: MapColumns {
            x: cols.x.iter().map(|&v| v as i32).collect(),
            w: cols.w.iter().map(|&v| v as i32).collect(),
            leaf_x: cols.leaf_x as i32,
            leaf_w: LEAF_W as i32,
            width: cols.width as i32,
        },
        total: total as u32,
    }
}
