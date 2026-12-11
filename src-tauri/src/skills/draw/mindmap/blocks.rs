//! Reusable step blocks in the test design layout. A layout may hold
//! `"blocks": { NAME: [steps] }`; a case's `steps` then say `{"use": NAME}`
//! (optionally with `"expect"`, which replaces the last step's expected
//! result). This runs on the parsed layout before it is checked, and leaves
//! the layout in the plain format: no `blocks` key, no `use` item.

use serde_json::{Map, Value};

/// The most steps one case may have once its blocks are expanded.
pub const MAX_EXPANDED_STEPS: usize = 200;
const MAX_NAME: usize = 40;
const MAX_TOPIC_DEPTH: usize = 40;

type Blocks = Map<String, Value>;

fn name_ok(n: &str) -> bool {
    let len = n.chars().count();
    (1..=MAX_NAME).contains(&len) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Replaces every `use` item in every case's steps. On any error nothing is
/// changed.
pub fn expand_blocks(v: &mut Value) -> Result<(), Vec<String>> {
    let Some(root) = v.as_object() else { return Ok(()) };
    let mut errors = Vec::new();
    let empty = Blocks::new();
    let blocks: &Blocks = match root.get("blocks") {
        None => &empty,
        Some(Value::Object(m)) => m,
        Some(_) => return Err(vec!["blocks must be an object whose values are lists of steps".to_string()]),
    };
    for (name, b) in blocks {
        if !name_ok(name) {
            errors.push(format!(
                "block \"{name}\": a block name is 1 to {MAX_NAME} letters, digits, _ or -"
            ));
        }
        match b {
            Value::Array(a) if a.is_empty() => errors.push(format!("block {name} is empty")),
            Value::Array(_) => {}
            _ => errors.push(format!("block {name} must be a list of steps")),
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut work = v.clone();
    if let Some(topics) = work.get_mut("topics").and_then(Value::as_array_mut) {
        for t in topics {
            walk(t, blocks, 1, &mut errors);
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    if let Some(o) = work.as_object_mut() {
        o.remove("blocks");
    }
    *v = work;
    Ok(())
}

fn walk(node: &mut Value, blocks: &Blocks, depth: usize, errors: &mut Vec<String>) {
    if depth > MAX_TOPIC_DEPTH {
        return;
    }
    if let Some(kids) = node.get_mut("children").and_then(Value::as_array_mut) {
        for k in kids {
            walk(k, blocks, depth + 1, errors);
        }
    }
    let Some(cases) = node.get_mut("cases").and_then(Value::as_array_mut) else { return };
    for c in cases {
        let id = c.get("id").and_then(Value::as_str).unwrap_or("a test case").to_string();
        let Some(steps) = c.get_mut("steps").and_then(Value::as_array_mut) else { continue };
        if !steps.iter().any(|s| s.get("use").is_some()) {
            continue;
        }
        let mut out = Vec::new();
        let mut chain = Vec::new();
        match add(steps, blocks, &id, &mut chain, &mut out) {
            Ok(()) => *steps = out,
            Err(e) => errors.push(e),
        }
    }
}

fn add(items: &[Value], blocks: &Blocks, id: &str, chain: &mut Vec<String>, out: &mut Vec<Value>) -> Result<(), String> {
    for item in items {
        let Some(obj) = item.as_object().filter(|o| o.contains_key("use")) else {
            out.push(item.clone());
            check_len(out, id)?;
            continue;
        };
        let name = match obj.get("use") {
            Some(Value::String(s)) => s.as_str(),
            _ => return Err(format!("{id}: a use item must name a block as text")),
        };
        if let Some(k) = obj.keys().find(|k| *k != "use" && *k != "expect") {
            return Err(format!("{id}: use {name} has \"{k}\"; a use item takes only use and expect"));
        }
        let expect = match obj.get("expect") {
            None => None,
            Some(Value::String(s)) => Some(s.clone()),
            Some(_) => return Err(format!("{id}: the expect of use {name} must be text")),
        };
        let Some(block) = blocks.get(name).and_then(Value::as_array) else {
            return Err(format!("{id}: the block {name} is not defined under blocks"));
        };
        if chain.iter().any(|c| c == name) {
            let mut path = chain.clone();
            path.push(name.to_string());
            let from = path.iter().position(|c| c == name).unwrap_or(0);
            return Err(format!("{id}: blocks use themselves: {}", path[from..].join(" -> ")));
        }
        let before = out.len();
        chain.push(name.to_string());
        add(block, blocks, id, chain, out)?;
        chain.pop();
        if let (Some(e), true) = (expect, out.len() > before) {
            match out.last_mut().and_then(Value::as_object_mut) {
                Some(last) => {
                    last.insert("expect".to_string(), Value::String(e));
                }
                None => return Err(format!("{id}: the last step of {name} is not an object, so its expect cannot be replaced")),
            }
        }
    }
    Ok(())
}

fn check_len(out: &[Value], id: &str) -> Result<(), String> {
    if out.len() > MAX_EXPANDED_STEPS {
        return Err(format!("{id}: more than {MAX_EXPANDED_STEPS} steps once its blocks are expanded"));
    }
    Ok(())
}
