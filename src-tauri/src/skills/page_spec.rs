//! The structure of an assistant's preview page spec, checked by hand over
//! JSON so the assistant gets exact messages, every problem at once. One job:
//! turn a spec (or a route body holding one) into a typed `PageSpec`, or say
//! what to fix. Block data itself is `page_data`'s job.

use serde_json::{Map, Value};

use super::page_data::{block_data, BlockData, BlockKind, BLOCKS};
use super::tcm_map::KNOWN_TOOLS;
use super::workspace::valid_feature;

pub const SPEC_SCHEMA: u64 = 1;
pub const MAX_SPEC_BYTES: usize = 524_288;
pub const MAX_SECTIONS: usize = 20;
pub const REFUSED_HEADER: &str =
    "The page was not saved. Fix every error and send the whole spec again:";

const PAGE_KEYS: &[&str] = &["schema", "id", "title", "skill", "summary", "sections"];
const SECTION_KEYS: &[&str] = &["block", "title", "source"];
const MAX_PATH_CHARS: usize = 256;

#[derive(Debug, Clone, PartialEq)]
pub enum PageSource {
    WorkspaceFile { feature: String, path: String },
    ToolResult { tool: String, data: BlockData },
    StandIn { data: BlockData },
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageSection {
    pub block: BlockKind,
    pub title: Option<String>,
    pub source: PageSource,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageSpec {
    pub id: String,
    pub title: String,
    pub skill: String,
    pub summary: Option<String>,
    pub sections: Vec<PageSection>,
}

/// `^[a-z0-9][a-z0-9-]{0,63}$`, and not a Windows device name (`nul`,
/// `com1`...): page ids, which become `<id>.json` on disk.
pub fn is_slug(s: &str) -> bool {
    let b = s.as_bytes();
    crate::fs_safe::plain_folder_name(s)
        && (1..=64).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// A relative workspace path: `/`-separated, no empty, `.` or `..` part, no
/// `\` or `:`, at most 256 characters.
pub fn is_workspace_path(p: &str) -> bool {
    p.chars().count() <= MAX_PATH_CHARS
        && !p.contains(['\\', ':'])
        && p.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

pub fn refusal_text(errors: &[String]) -> String {
    let mut out = REFUSED_HEADER.to_string();
    for e in errors {
        out.push_str("\n- ");
        out.push_str(e);
    }
    out
}

/// `validate` for a route body `{ "spec": <object or JSON string> }`.
pub fn validate_body(body: &str) -> Result<(PageSpec, Value), Vec<String>> {
    let unreadable = || vec!["spec: not readable JSON - send one JSON object".to_string()];
    let parsed: Value = serde_json::from_str(body).map_err(|_| unreadable())?;
    let spec = match parsed.get("spec") {
        Some(Value::String(s)) => serde_json::from_str::<Value>(s).map_err(|_| unreadable())?,
        Some(v) => v.clone(),
        None => Value::Null,
    };
    validate(&spec).map(|page| (page, spec))
}

/// The whole spec, or every error in it (in field order).
pub fn validate(spec: &Value) -> Result<PageSpec, Vec<String>> {
    let Some(obj) = spec.as_object() else {
        return Err(vec!["spec: must be a JSON object".to_string()]);
    };
    let size = serde_json::to_string(spec).map(|s| s.len()).unwrap_or(0);
    if size > MAX_SPEC_BYTES {
        return Err(vec![format!(
            "spec: {size} bytes - a page is at most {MAX_SPEC_BYTES} bytes; put long text in workspace files"
        )]);
    }
    let mut errs = Vec::new();
    if obj.get("schema").and_then(Value::as_u64) != Some(SPEC_SCHEMA) {
        errs.push("schema: must be 1".to_string());
    }
    let id = page_id(obj, &mut errs);
    let title = match obj.get("title").and_then(|t| trimmed_within(t, 120)) {
        Some(t) => t,
        None => {
            errs.push("title: required, 1 to 120 characters".to_string());
            String::new()
        }
    };
    let skill = page_skill(obj, &mut errs);
    let summary = page_summary(obj, &mut errs);
    unknown_keys(obj, PAGE_KEYS, "spec", &mut errs);
    let sections = page_sections(obj, &mut errs);
    if errs.is_empty() {
        Ok(PageSpec { id, title, skill, summary, sections })
    } else {
        Err(errs)
    }
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

/// The trimmed text when it is `1..=max` characters long.
fn trimmed_within(v: &Value, max: usize) -> Option<String> {
    let s = v.as_str()?.trim();
    (1..=max).contains(&chars(s)).then(|| s.to_string())
}

/// The value as the person wrote it, for a message.
fn shown(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn missing(v: Option<&Value>) -> bool {
    matches!(v, None | Some(Value::Null))
}

fn unknown_keys(obj: &Map<String, Value>, allowed: &[&str], field: &str, errs: &mut Vec<String>) {
    for k in obj.keys().filter(|k| !allowed.contains(&k.as_str())) {
        errs.push(format!("{field}: unknown field \"{k}\""));
    }
}

fn page_id(obj: &Map<String, Value>, errs: &mut Vec<String>) -> String {
    match obj.get("id") {
        v if missing(v) => errs.push(
            "id: required - lowercase letters, digits and hyphens, 1 to 64 characters, starting with a letter or digit".to_string(),
        ),
        Some(Value::String(s)) if is_slug(s) => return s.clone(),
        Some(v) => errs.push(format!(
            "id: \"{}\" is not lowercase letters, digits and hyphens (1 to 64, starting with a letter or digit)",
            shown(v)
        )),
        None => {}
    }
    String::new()
}

fn page_skill(obj: &Map<String, Value>, errs: &mut Vec<String>) -> String {
    let required = "skill: required - the skill's folder name, at most 64 characters";
    match obj.get("skill") {
        Some(Value::String(s)) if !s.is_empty() && chars(s) <= 64 => {
            if crate::fs_safe::plain_folder_name(s) {
                return s.clone();
            }
            errs.push(format!("skill: \"{s}\" is not a plain folder name"));
        }
        _ => errs.push(required.to_string()),
    }
    String::new()
}

fn page_summary(obj: &Map<String, Value>, errs: &mut Vec<String>) -> Option<String> {
    match obj.get("summary") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if chars(s) <= 500 => Some(s.clone()),
        Some(_) => {
            errs.push("summary: at most 500 characters".to_string());
            None
        }
    }
}

fn page_sections(obj: &Map<String, Value>, errs: &mut Vec<String>) -> Vec<PageSection> {
    let list = obj.get("sections").and_then(Value::as_array);
    let Some(list) = list.filter(|l| (1..=MAX_SECTIONS).contains(&l.len())) else {
        errs.push("sections: give 1 to 20 sections".to_string());
        return Vec::new();
    };
    list.iter()
        .enumerate()
        .filter_map(|(i, s)| section(s, i, errs))
        .collect()
}

fn section(v: &Value, i: usize, errs: &mut Vec<String>) -> Option<PageSection> {
    let field = format!("sections[{i}]");
    let Some(obj) = v.as_object() else {
        errs.push(format!("{field}: must be an object with block, title and source"));
        return None;
    };
    let block = match obj.get("block").map(|b| (b, b.as_str().and_then(BlockKind::parse))) {
        Some((_, Some(kind))) => Some(kind),
        other => {
            let given = other.map(|(b, _)| shown(b)).unwrap_or_default();
            errs.push(format!(
                "{field}.block: \"{given}\" is not a block - use one of {}",
                BLOCKS.join(", ")
            ));
            None
        }
    };
    let title = match obj.get("title") {
        None | Some(Value::Null) => None,
        Some(t) => {
            let t = trimmed_within(t, 80);
            if t.is_none() {
                errs.push(format!("{field}.title: 1 to 80 characters"));
            }
            t
        }
    };
    unknown_keys(obj, SECTION_KEYS, &field, errs);
    let source = match obj.get("source").and_then(Value::as_object) {
        Some(src) => source(src, block, &field, errs),
        None => {
            errs.push(format!("{field}.source: must be an object with a kind"));
            None
        }
    };
    Some(PageSection { block: block?, title, source: source? })
}

fn source(
    src: &Map<String, Value>,
    block: Option<BlockKind>,
    section: &str,
    errs: &mut Vec<String>,
) -> Option<PageSource> {
    let field = format!("{section}.source");
    let kind = src.get("kind").map(shown).unwrap_or_default();
    let allowed: &[&str] = match kind.as_str() {
        "workspace_file" => &["kind", "feature", "path"],
        "tool_result" => &["kind", "tool", "result"],
        "stand_in" => &["kind", "value"],
        _ => &["kind"],
    };
    let parsed = match kind.as_str() {
        "workspace_file" => workspace_source(src, block, &field, errs),
        "tool_result" => tool_source(src, block, &field, errs),
        "stand_in" => {
            data_for(block, src.get("value"), &format!("{field}.value"), errs)
                .map(|data| PageSource::StandIn { data })
        }
        _ => {
            errs.push(format!(
                "{field}.kind: \"{kind}\" is not a source - use workspace_file, tool_result or stand_in"
            ));
            None
        }
    };
    unknown_keys(src, allowed, &field, errs);
    parsed
}

/// The block's data from inline JSON; `None` when the block itself was wrong
/// (already reported) or the data is.
fn data_for(
    block: Option<BlockKind>,
    value: Option<&Value>,
    field: &str,
    errs: &mut Vec<String>,
) -> Option<BlockData> {
    let kind = block?;
    match block_data(kind, value.unwrap_or(&Value::Null), field) {
        Ok(d) => Some(d),
        Err(mut e) => {
            errs.append(&mut e);
            None
        }
    }
}

fn tool_source(
    src: &Map<String, Value>,
    block: Option<BlockKind>,
    field: &str,
    errs: &mut Vec<String>,
) -> Option<PageSource> {
    let tool = src.get("tool").and_then(Value::as_str).filter(|t| KNOWN_TOOLS.contains(t));
    if tool.is_none() {
        let given = src.get("tool").map(shown).unwrap_or_default();
        errs.push(format!(
            "{field}.tool: \"{given}\" is not a TCM tool - use one of {}",
            KNOWN_TOOLS.join(", ")
        ));
    }
    let data = data_for(block, src.get("result"), &format!("{field}.result"), errs);
    Some(PageSource::ToolResult { tool: tool?.to_string(), data: data? })
}

fn workspace_source(
    src: &Map<String, Value>,
    block: Option<BlockKind>,
    field: &str,
    errs: &mut Vec<String>,
) -> Option<PageSource> {
    let exts = match block.map(|b| (b, b.workspace_exts())) {
        Some((b, None)) => {
            errs.push(format!(
                "{field}: a {} holds its own question - give it as stand_in or tool_result, not workspace_file",
                b.name()
            ));
            return None;
        }
        Some((b, Some(exts))) => Some((b, exts)),
        None => None,
    };
    let feature = src.get("feature").and_then(Value::as_str).filter(|f| valid_feature(f));
    if feature.is_none() {
        errs.push(format!(
            "{field}.feature: the feature's workspace name, lowercase letters, digits and hyphens"
        ));
    }
    let path = src.get("path").and_then(Value::as_str);
    let folder_ok = path == Some("") && matches!(exts, Some((_, [])));
    let path = path.filter(|p| folder_ok || (!p.is_empty() && is_workspace_path(p)));
    match (path, exts) {
        (None, _) => errs.push(format!(
            "{field}.path: a relative path inside the feature's workspace, with / between parts and no . or .."
        )),
        (Some(p), Some((b, wanted))) if !wanted.is_empty() => {
            let low = p.to_ascii_lowercase();
            if !wanted.iter().any(|e| low.ends_with(e)) {
                errs.push(format!("{field}.path: a {} reads {}", b.name(), wanted.join(" or ")));
                return None;
            }
        }
        _ => {}
    }
    Some(PageSource::WorkspaceFile { feature: feature?.to_string(), path: path?.to_string() })
}
