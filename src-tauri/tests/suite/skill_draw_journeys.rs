//! Layout validation ported from flowkit.py. The expected error list was
//! confirmed by running `python -I -X utf8 flowkit.py` on the same spec.

use serde_json::{json, Value};
use v2_lib::skills::draw::journeys::validate;

const EXAMPLE: &str = include_str!("../fixtures/skills/journeys-example.json");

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
    assert_eq!(layout.lanes, vec![("Upload a file".into(), 0, 1), ("View past uploads".into(), 2, 2)]);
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
    let dec = json!({"nodes":[{"id":"d","kind":"decision","col":0,"row":0,"label":"D","existing":"f"}]});
    assert_eq!(errs(dec), vec!["node d: an existing step is a user action or a system response"]);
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
