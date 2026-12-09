//! "Read and check the layout" from `flowkit.py`: the same checks, in the same
//! order, with the same message text. Messages format values the way Python
//! does (`{x}` is `str`, `{x!r}` is `repr`).

use std::collections::HashMap;

use serde_json::Value;

use crate::skills::draw::pyfmt::{py_repr_str, py_str};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Human,
    System,
    Decision,
    Outcome,
    Stop,
    Question,
}

impl Kind {
    fn parse(s: &str) -> Option<Kind> {
        Some(match s {
            "human" => Kind::Human,
            "system" => Kind::System,
            "decision" => Kind::Decision,
            "outcome" => Kind::Outcome,
            "stop" => Kind::Stop,
            "question" => Kind::Question,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone)]
pub struct Node {
    pub id: String,
    pub kind: Kind,
    pub col: i64,
    pub row: i64,
    pub label: String,
    pub uac: Vec<String>,
    pub existing: Option<String>,
    pub q: Vec<Value>,
    pub note: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub label: Option<String>,
    pub bend: Option<String>,
    pub via: Option<Vec<(f64, f64)>>,
}

#[derive(Debug, Clone)]
pub struct Layout {
    pub title: String,
    pub subtitle: Option<String>,
    pub lanes_from_col: i64,
    /// (title, first row, last row)
    pub lanes: Vec<(String, i64, i64)>,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

/// Python `repr()` of a JSON value (strings get Python's quoting rules).
fn py_repr(v: &Value) -> String {
    match v {
        Value::String(s) => py_repr_str(s),
        other => py_str(other),
    }
}

/// Python truthiness of a JSON value.
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
        Some(Value::Number(n)) => n.as_f64().map(|f| f != 0.0).unwrap_or(true),
        Some(Value::Bool(true)) => true,
    }
}

/// A whole number from 0 to `GRID_MAX` (1.0 counts as whole, as in Python),
/// or None. Rows and columns come from an assistant, and the grid allocates
/// one entry per row.
fn whole(v: &Value) -> Option<i64> {
    let n = match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64))?,
        _ => return None,
    };
    (0..=GRID_MAX).contains(&n).then_some(n)
}

const GRID_MAX: i64 = 200;

/// The grid counts in whole numbers: a non-integer `col`, `row` or lane row is
/// truncated here where Python would keep the float.
fn as_int(v: &Value) -> i64 {
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).unwrap_or(0)
}

fn strings(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a.iter().map(py_str).collect(),
        Some(Value::Null) | None => Vec::new(),
        Some(other) => vec![py_str(other)],
    }
}

pub fn validate(spec: &Value) -> Result<Layout, Vec<String>> {
    let mut errors: Vec<String> = Vec::new();
    let mut nodes: Vec<Node> = Vec::new();
    // Keyed by the id's Python repr, so ids of different types stay apart.
    let mut seen: HashMap<String, ()> = HashMap::new();
    let mut cell: HashMap<(i64, i64), String> = HashMap::new();

    let empty = Vec::new();
    let raw_nodes = spec.get("nodes").and_then(Value::as_array).unwrap_or(&empty);
    for n in raw_nodes {
        let nid = n.get("id").unwrap_or(&Value::Null);
        let missing: Vec<&str> = ["id", "kind", "col", "row"]
            .into_iter()
            .filter(|k| n.get(*k).is_none())
            .collect();
        if !missing.is_empty() {
            errors.push(format!("node {}: missing {}", py_repr(nid), missing.join(", ")));
            continue;
        }
        let key = py_repr(nid);
        if seen.contains_key(&key) {
            errors.push(format!("node id used twice: {}", py_str(nid)));
            continue;
        }
        let kind_v = &n["kind"];
        let kind = match kind_v.as_str().and_then(Kind::parse) {
            Some(k) => k,
            None => {
                errors.push(format!("node {}: unknown kind {}", py_str(nid), py_repr(kind_v)));
                continue;
            }
        };
        let id = py_str(nid);
        let mut label = n.get("label").map(py_str);
        if kind == Kind::Question {
            if !truthy(n.get("q")) {
                errors.push(format!("node {id}: a question end needs its question number in q"));
            }
            label.get_or_insert_with(|| "Outcome not stated".to_string());
        } else {
            if truthy(n.get("existing")) {
                if truthy(n.get("uac")) {
                    errors.push(format!(
                        "node {id}: has both uac and existing. A step a UAC states is not an existing step"
                    ));
                }
                if !matches!(kind, Kind::Human | Kind::System) {
                    errors.push(format!("node {id}: an existing step is a user action or a system response"));
                }
            } else if !truthy(n.get("uac")) {
                errors.push(format!("node {id}: no UAC. Draw only steps a UAC states"));
            }
            if !truthy(n.get("label")) {
                errors.push(format!("node {id}: no label"));
            }
        }
        let (col, row) = match (whole(&n["col"]), whole(&n["row"])) {
            (Some(c), Some(r)) => (c, r),
            _ => {
                errors.push(format!("node {id}: col and row must be whole numbers from 0 to 200"));
                seen.insert(key, ());
                continue;
            }
        };
        if let Some(other) = cell.get(&(col, row)) {
            errors.push(format!("nodes {other} and {id} share column {col}, row {row}"));
        }
        cell.insert((col, row), id.clone());
        seen.insert(key, ());
        nodes.push(Node {
            id,
            kind,
            col,
            row,
            label: label.unwrap_or_default(),
            uac: strings(n.get("uac")),
            existing: n.get("existing").filter(|v| truthy(Some(v))).map(py_str),
            q: match n.get("q") {
                Some(Value::Array(a)) => a.clone(),
                Some(Value::Null) | None => Vec::new(),
                Some(other) => vec![other.clone()],
            },
            note: if truthy(n.get("note")) { strings(n.get("note")) } else { Vec::new() },
        });
    }

    let mut edges: Vec<Edge> = Vec::new();
    for e in spec.get("edges").and_then(Value::as_array).unwrap_or(&empty) {
        let from = e.get("from").unwrap_or(&Value::Null);
        let to = e.get("to").unwrap_or(&Value::Null);
        if !seen.contains_key(&py_repr(from)) || !seen.contains_key(&py_repr(to)) {
            errors.push(format!("edge {} -> {}: unknown node id", py_str(from), py_str(to)));
        } else {
            edges.push(Edge {
                from: py_str(from),
                to: py_str(to),
                label: e.get("label").filter(|v| truthy(Some(v))).map(py_str),
                // Python `e.get("bend") or ...` and `if e.get("via"):` - falsy is absent.
                bend: e.get("bend").filter(|v| truthy(Some(v))).map(py_str),
                via: e
                    .get("via")
                    .and_then(Value::as_array)
                    .map(|pts| {
                        pts.iter()
                            .filter_map(|p| {
                                let p = p.as_array()?;
                                Some((p.first()?.as_f64()?, p.get(1)?.as_f64()?))
                            })
                            .collect::<Vec<_>>()
                    })
                    .filter(|pts| !pts.is_empty()),
            });
        }
    }

    if let Some(v) = spec.get("lanes_from_col") {
        if whole(v).is_none() {
            errors.push("lanes_from_col must be a whole number from 0 to 200".to_string());
        }
    }
    for ln in spec.get("lanes").and_then(Value::as_array).unwrap_or(&empty) {
        let rows = ln.get("rows").and_then(Value::as_array).unwrap_or(&empty);
        if rows.first().and_then(whole).is_none() || rows.last().and_then(whole).is_none() {
            let name = ln.get("title").map(py_str).unwrap_or_default();
            errors.push(format!("lane {name}: rows must be whole numbers from 0 to 200"));
        }
    }

    if nodes.is_empty() {
        errors.push("no nodes".to_string());
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    let lanes = spec
        .get("lanes")
        .and_then(Value::as_array)
        .unwrap_or(&empty)
        .iter()
        .map(|ln| {
            let rows = ln.get("rows").and_then(Value::as_array).unwrap_or(&empty);
            (
                ln.get("title").map(py_str).unwrap_or_default(),
                rows.first().map(as_int).unwrap_or(0),
                rows.last().map(as_int).unwrap_or(0),
            )
        })
        .collect();

    Ok(Layout {
        title: spec.get("title").map(py_str).unwrap_or_else(|| "User journeys".to_string()),
        subtitle: spec.get("subtitle").filter(|v| truthy(Some(v))).map(py_str),
        lanes_from_col: spec.get("lanes_from_col").map(as_int).unwrap_or(0),
        lanes,
        nodes,
        edges,
    })
}
