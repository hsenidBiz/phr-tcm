//! Rust ports of the two published drawing scripts (flowkit.py, mindkit.py).
//! Their SVG output must match the Python output byte for byte, so numbers
//! and text are formatted the way Python does it (`pyfmt`).

pub mod journeys;
pub mod mindmap;
pub mod palette;
pub mod pyfmt;

use std::path::Path;

use serde_json::{json, Value};

use mindmap::{CASES_PAGE, DESIGN_PAGE, MAP_FILE};

use super::workspace::join_no_links;

/// The most a layout file (or inline layout) may hold.
pub const MAX_LAYOUT_BYTES: usize = 2 * 1024 * 1024;
pub const FIX_EVERY: &str = "Fix every error and warning, then draw again.";

pub(crate) const ANALYSIS_DIR: &str = "test-analysis";
pub(crate) const DESIGN_DIR: &str = "test-design";
pub(crate) const JOURNEYS_JSON: &str = "journeys.json";
const JOURNEYS_SVG: &str = "journeys.svg";
pub(crate) const CASES_JSON: &str = "test-cases.json";

type Answer = (u16, Value);

fn bad(errors: Vec<String>) -> Answer {
    (400, json!({ "errors": errors, "warnings": [], "fix": FIX_EVERY }))
}

fn too_large() -> Answer {
    bad(vec!["That layout is too large to draw (the limit is 2 MB).".to_string()])
}

fn server_error(what: &str, raw: &str, written: &[String]) -> Answer {
    crate::applog::warn(format!("skills: draw could not be {what}: {raw}"));
    let mut v = json!({ "errors": [format!("The files could not be {what}. Settings → Logs has the details.")] });
    if !written.is_empty() {
        v["written"] = json!(written);
    }
    (500, v)
}

/// The layout text: the inline `json`, else the workspace file.
fn layout_text(dir: &Path, rel_dir: &str, file: &str, json: Option<&str>) -> Result<String, Answer> {
    if let Some(j) = json {
        if j.len() > MAX_LAYOUT_BYTES {
            return Err(too_large());
        }
        return Ok(j.replace("\r\n", "\n"));
    }
    use crate::skills::local::ReadError;
    // A stage folder or file that is a link is not followed, as in setup and publish.
    let path = join_no_links(dir, &[rel_dir, file]).map_err(|e| bad(vec![e]))?;
    match crate::skills::local::read_capped(&path, MAX_LAYOUT_BYTES as u64) {
        Ok(Some(t)) => Ok(t.replace("\r\n", "\n")),
        Ok(None) => Err(bad(vec![format!(
            "No {rel_dir}/{file} in this workspace: write it first, or pass json."
        )])),
        Err(ReadError::TooLarge) => Err(too_large()),
        Err(ReadError::NotText) => Err(bad(vec![format!("{rel_dir}/{file} is not text, so it cannot be drawn.")])),
        Err(ReadError::Io) => Err(server_error("read", "see the earlier log line", &[])),
    }
}

fn parse(text: &str) -> Result<Value, Answer> {
    serde_json::from_str(text).map_err(|e| bad(vec![format!("the layout is not valid JSON: {e}")]))
}

/// Writes each file; the names written are returned. On failure the 500
/// carries the names that did land, and the workspace change is announced.
/// The stage folder and each file are checked for links before they are
/// written, and the folder again after it is created (as `setup` does).
fn write_all(dir: &Path, rel_dir: &str, files: &[(&str, &str)]) -> Result<Vec<String>, Answer> {
    let mut written = Vec::new();
    let fail = |raw: String, written: &[String]| {
        if !written.is_empty() {
            announce(dir);
        }
        server_error("written", &raw, written)
    };
    let refused = |e: String, written: &[String]| {
        if !written.is_empty() {
            announce(dir);
        }
        bad(vec![e])
    };
    let folder = join_no_links(dir, &[rel_dir]).map_err(|e| refused(e, &written))?;
    if let Err(e) = std::fs::create_dir_all(&folder) {
        return Err(fail(format!("{}: {e}", folder.display()), &written));
    }
    for (name, text) in files {
        let target = join_no_links(dir, &[rel_dir, name]).map_err(|e| refused(e, &written))?;
        if let Err(e) = crate::ai_tools::atomic_write(&target, text) {
            return Err(fail(format!("{}: {e}", target.display()), &written));
        }
        written.push(format!("{rel_dir}/{name}"));
    }
    Ok(written)
}

fn announce(dir: &Path) {
    if let Some(name) = dir.file_name() {
        crate::skills::events::workspace_changed(&name.to_string_lossy());
    }
}

fn with_fix(mut v: Value, warnings: &[String]) -> Value {
    if !warnings.is_empty() {
        v["fix"] = json!(FIX_EVERY);
    }
    v
}

/// `dir` is the workspace. With `json` it is validated first and written to
/// test-analysis/journeys.json only when there are no errors.
pub fn draw_journeys_in(dir: &Path, json: Option<&str>) -> (u16, Value) {
    let text = match layout_text(dir, ANALYSIS_DIR, JOURNEYS_JSON, json) {
        Ok(t) => t,
        Err(a) => return a,
    };
    let spec = match parse(&text) {
        Ok(v) => v,
        Err(a) => return a,
    };
    let layout = match journeys::validate(&spec) {
        Ok(l) => l,
        Err(errors) => return bad(errors),
    };
    let drawn = journeys::draw(&layout);
    let svg = drawn.svg.replace("\r\n", "\n");
    // The layout is the assistant's own input: saved, but not reported.
    if json.is_some() {
        if let Err(a) = write_all(dir, ANALYSIS_DIR, &[(JOURNEYS_JSON, &text)]) {
            return a;
        }
    }
    let written = match write_all(dir, ANALYSIS_DIR, &[(JOURNEYS_SVG, &svg)]) {
        Ok(w) => w,
        Err(a) => return a,
    };
    announce(dir);
    let v = json!({
        "written": written,
        "steps": drawn.steps,
        "existing": drawn.existing,
        "lines": drawn.lines,
        "width": drawn.width,
        "height": drawn.height,
        "warnings": drawn.warnings,
    });
    (200, with_fix(v, &drawn.warnings))
}

pub fn draw_test_design_in(dir: &Path, json: Option<&str>, pages: bool) -> (u16, Value) {
    let text = match layout_text(dir, DESIGN_DIR, CASES_JSON, json) {
        Ok(t) => t,
        Err(a) => return a,
    };
    let mut spec = match parse(&text) {
        Ok(v) => v,
        Err(a) => return a,
    };
    // Shared steps written once as blocks are laid out in full; a layout with
    // none is left as it was written.
    let before = spec.clone();
    if let Err(errors) = mindmap::expand_blocks(&mut spec) {
        return bad(errors);
    }
    let expanded = spec != before;
    let text = if expanded {
        serde_json::to_string_pretty(&spec).unwrap_or(text)
    } else {
        text
    };
    let checked = match mindmap::check(&spec, pages) {
        Ok(c) => c,
        Err(errors) => return bad(errors),
    };
    let map = mindmap::draw_map(&checked);
    let mut warnings: Vec<String> = checked.warnings.clone();
    warnings.extend(map.warnings.iter().cloned());
    let page_files = if pages {
        let p = mindmap::pages(&checked);
        warnings.extend(p.warnings.iter().cloned());
        Some(p)
    } else {
        None
    };
    let svg = map.svg.replace("\r\n", "\n");
    if json.is_some() || expanded {
        if let Err(a) = write_all(dir, DESIGN_DIR, &[(CASES_JSON, &text)]) {
            return a;
        }
    }
    let mut files: Vec<(&str, &str)> = vec![(MAP_FILE, &svg)];
    if let Some(p) = &page_files {
        files.push((DESIGN_PAGE, &p.design_md));
        files.push((CASES_PAGE, &p.cases_md));
    }
    let written = match write_all(dir, DESIGN_DIR, &files) {
        Ok(w) => w,
        Err(a) => return a,
    };
    announce(dir);
    let prio = |i: usize| checked.by_priority[i].len();
    let v = json!({
        "written": written,
        "test_cases": map.total,
        "positive": checked.counts[0],
        "negative": checked.counts[1],
        "edge": checked.counts[2],
        "by_priority": { "1": prio(0), "2": prio(1), "3": prio(2) },
        "not_automated": checked.left_out.len(),
        "with_ado": map.with_ado,
        "width": map.width,
        "height": map.height,
        "warnings": warnings,
    });
    (200, with_fix(v, &warnings))
}
