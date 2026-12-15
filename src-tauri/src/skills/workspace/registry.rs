//! The registry of a skill workspace (`references/registry.md`) and the rules
//! that work out each stage's state from the files and the records.
//! Field names and order follow the published file verbatim.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::stages::{StageSpec, ANALYSIS, ATTACHMENT_TYPES, DESIGN, STAGES};
use super::REGISTRY;
use crate::skills::draw::mindmap::upload_title;
use crate::skills::draw::pyfmt::{py_str, truthy};
use crate::skills::draw::MAX_LAYOUT_BYTES;
use crate::skills::local::{read_capped, ReadError};

const MAX_REGISTRY_BYTES: u64 = 1024 * 1024;
const MAX_HASHED_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_TOPIC_DEPTH: usize = 100;
const CASES_FILE: &str = "test-cases.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WikiBlock {
    pub organization: String,
    pub project: String,
    pub wiki: String,
    pub feature_path: String,
    pub feature_id: super::FeatureKey,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sources {
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub knowledge: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Input {
    pub kind: String,
    pub page: String,
    pub file: String,
    #[serde(default)]
    pub version: Option<String>,
    /// The picture and other files this document links to, as workspace-relative paths
    /// (`requirement/attachments/screen.png`).
    #[serde(default)]
    pub attachments: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageRec {
    pub path: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub sha: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttRec {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub n: u32,
    #[serde(default)]
    pub sha: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stage {
    pub state: String,
    #[serde(default)]
    pub stale: Option<String>,
    #[serde(default)]
    pub task: Option<i32>,
    #[serde(default)]
    pub pages: BTreeMap<String, PageRec>,
    #[serde(default)]
    pub attachments: BTreeMap<String, AttRec>,
}

/// TCM keeps no plan or suite here (its own upload owns them): both are
/// written as `null` so the published skill still reads the file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Upload {
    pub state: String,
    #[serde(default)]
    pub pbi: Option<i32>,
    #[serde(default)]
    pub plan: Option<Value>,
    #[serde(default)]
    pub suite: Option<Value>,
    #[serde(default)]
    pub cases: BTreeMap<String, i64>,
    /// Case id -> the queued file (a TCM addition).
    #[serde(default)]
    pub queued: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stages {
    pub analysis: Stage,
    pub design: Stage,
    pub upload: Upload,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Registry {
    pub version: u32,
    pub wiki: WikiBlock,
    /// True when nothing is published or uploaded from this workspace.
    #[serde(default)]
    pub local_only: bool,
    /// Wiki page path (relative) -> `requirement`, `solution` or `none`.
    #[serde(default)]
    pub sorting: BTreeMap<String, String>,
    #[serde(default)]
    pub sources: Sources,
    #[serde(default)]
    pub module: Option<String>,
    #[serde(default)]
    pub feature: Option<String>,
    #[serde(default)]
    pub inputs: Vec<Input>,
    pub stages: Stages,
    #[serde(default)]
    pub ledger: Vec<String>,
}

fn pending_stage() -> Stage {
    Stage {
        state: "pending".into(),
        stale: None,
        task: None,
        pages: BTreeMap::new(),
        attachments: BTreeMap::new(),
    }
}

pub fn new_registry(wiki: WikiBlock) -> Registry {
    Registry {
        version: 1,
        wiki,
        local_only: false,
        sorting: BTreeMap::new(),
        sources: Sources::default(),
        module: None,
        feature: None,
        inputs: Vec::new(),
        stages: Stages {
            analysis: pending_stage(),
            design: pending_stage(),
            upload: Upload {
                state: "pending".into(),
                pbi: None,
                plan: None,
                suite: None,
                cases: BTreeMap::new(),
                queued: BTreeMap::new(),
            },
        },
        ledger: Vec::new(),
    }
}

fn read_error(e: ReadError, what: &str) -> String {
    match e {
        ReadError::TooLarge => format!("{what} is too big to read."),
        ReadError::NotText => format!("{what} is not text."),
        ReadError::Io => format!("{what} could not be read."),
    }
}

/// The registry in `dir`: None when there is none, an error sentence when it
/// cannot be read or is not the shape this app writes.
pub fn load(dir: &Path) -> Result<Option<Registry>, String> {
    let text = match read_capped(&dir.join(REGISTRY), MAX_REGISTRY_BYTES) {
        Ok(Some(t)) => t,
        Ok(None) => return Ok(None),
        Err(e) => return Err(read_error(e, "The workspace record")),
    };
    serde_json::from_str::<Registry>(&text).map(Some).map_err(|e| {
        crate::applog::warn(format!("skills: the workspace record is not valid: {e}"));
        "The workspace record is damaged: it is not the shape Test Case Manager expects. Run setup again.".to_string()
    })
}

/// Work out the states, then write the registry: atomic, pretty, a trailing newline.
pub fn save(dir: &Path, reg: &mut Registry) -> Result<(), String> {
    refresh(dir, reg);
    let mut text = serde_json::to_string_pretty(reg).map_err(|_| "The workspace record could not be written.".to_string())?;
    text.push('\n');
    std::fs::create_dir_all(dir).map_err(|e| {
        crate::applog::warn(format!("skills: could not create {}: {e}", dir.display()));
        "The workspace folder could not be created.".to_string()
    })?;
    crate::ai_tools::atomic_write(&dir.join(REGISTRY), &text).map_err(|e| {
        crate::applog::warn(format!("skills: could not write the workspace record: {e}"));
        "The workspace record could not be written.".to_string()
    })
}

/// One ledger line: the date, then the text.
pub fn log(reg: &mut Registry, text: &str, today: &str) {
    reg.ledger.push(format!("{today} {text}"));
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn sha(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

/// Hash of a page's text with line endings set aside, since the wiki may store them its own way.
pub fn text_sha(text: &str) -> String {
    sha(text.replace("\r\n", "\n").as_bytes())
}

/// A markdown file by its text (line endings set aside), any other by its bytes.
/// The file is read through a cap, not sized first: a file that grows between
/// a size check and a read is still stopped at the cap.
pub fn file_sha(path: &Path) -> Result<String, String> {
    const FAILED: &str = "A workspace file could not be read.";
    let file = std::fs::File::open(path).map_err(|_| FAILED.to_string())?;
    let mut data = Vec::new();
    file.take(MAX_HASHED_FILE_BYTES + 1).read_to_end(&mut data).map_err(|_| FAILED.to_string())?;
    if data.len() as u64 > MAX_HASHED_FILE_BYTES {
        return Err("A workspace file is too big to read.".to_string());
    }
    if path.extension().and_then(|e| e.to_str()) == Some("md") {
        Ok(text_sha(&String::from_utf8_lossy(&data)))
    } else {
        Ok(sha(&data))
    }
}

pub(crate) fn stage_of<'a>(reg: &'a Registry, spec: &StageSpec) -> &'a Stage {
    if spec.key == ANALYSIS.key {
        &reg.stages.analysis
    } else {
        &reg.stages.design
    }
}

pub(crate) fn stage_of_mut<'a>(reg: &'a mut Registry, spec: &StageSpec) -> &'a mut Stage {
    if spec.key == ANALYSIS.key {
        &mut reg.stages.analysis
    } else {
        &mut reg.stages.design
    }
}

/// (markdown files present, attachment files present), as names inside the stage's folder.
/// Deliberate divergence from the published script: a file named exactly `.svg`
/// or `.json` counts as an attachment here (Python sees no suffix on it).
pub fn stage_files(dir: &Path, spec: &StageSpec) -> (Vec<String>, Vec<String>) {
    let folder = dir.join(spec.folder);
    let pages = spec.pages.iter().filter(|(f, _)| folder.join(f).is_file()).map(|(f, _)| f.to_string()).collect();
    let mut attachments: Vec<String> = match std::fs::read_dir(&folder) {
        Ok(rd) => rd
            .flatten()
            .filter(|e| e.path().is_file())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| {
                let lower = n.to_ascii_lowercase();
                ATTACHMENT_TYPES.iter().any(|t| lower.ends_with(t))
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    attachments.sort();
    (pages, attachments)
}

/// True when a local file differs from what was last published, is new, or is gone.
/// A recorded file that cannot be read counts as changed, whatever was recorded.
pub fn local_changed(dir: &Path, st: &Stage, spec: &StageSpec) -> bool {
    let folder = dir.join(spec.folder);
    let (pages, attachments) = stage_files(dir, spec);
    let same = |names: &[String], recorded: Vec<(&String, &Option<String>)>| {
        if names.len() != recorded.len() || !names.iter().all(|n| recorded.iter().any(|(k, _)| *k == n)) {
            return false;
        }
        recorded
            .iter()
            .all(|(name, sha)| file_sha(&folder.join(name)).ok().is_some_and(|s| Some(&s) == sha.as_ref()))
    };
    let page_recs = st.pages.iter().map(|(k, v)| (k, &v.sha)).collect();
    let att_recs = st.attachments.iter().map(|(k, v)| (k, &v.sha)).collect();
    !(same(&pages, page_recs) && same(&attachments, att_recs))
}

pub(crate) fn case_id(case: &Value) -> Option<String> {
    match case.get("id")? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Deliberate divergence: only a positive whole number (or a string of one)
/// counts as an ADO id. Python's `int()` also takes floats and negatives.
fn ado_id(case: &Value) -> Option<i64> {
    match case.get("ado")? {
        Value::Number(n) => n.as_i64().filter(|i| *i > 0),
        Value::String(s) => s.trim().parse::<i64>().ok().filter(|i| *i > 0),
        _ => None,
    }
}

/// The UACs of a test case are the ones on every branch that leads to it, then its own, once each.
///
/// Deliberate divergence: only a list counts. A `uac` that is a bare string (or any other shape) is ignored,
/// not read as a one-item or character-by-character list.
fn uac_list(v: Option<&Value>) -> Vec<Value> {
    v.and_then(Value::as_array).cloned().unwrap_or_default()
}

fn collect(spec: &Value, topics: Option<&Value>, branch: &[Value], layer: Option<&str>, out: &mut Vec<Value>, depth: usize) {
    let Some(list) = topics.and_then(|t| t.as_array()) else { return };
    if depth > MAX_TOPIC_DEPTH {
        return;
    }
    for topic in list {
        let mut here = branch.to_vec();
        here.extend(uac_list(topic.get("uac")));
        // The functional layer: the label of the top topic, or the first below it that has one.
        let top: Option<String> = layer.map(str::to_string).or_else(|| topic.get("label").filter(|v| truthy(Some(v))).map(py_str));
        if let Some(cases) = topic.get("cases").and_then(|c| c.as_array()) {
            for case in cases.iter().filter(|c| c.is_object()) {
                let mut case = case.clone();
                let mut uacs: Vec<Value> = Vec::new();
                for u in here.iter().cloned().chain(uac_list(case.get("uac"))) {
                    if !uacs.contains(&u) {
                        uacs.push(u);
                    }
                }
                let title = case.as_object().map(|o| upload_title(spec, top.as_deref(), o)).unwrap_or_default();
                if let Some(o) = case.as_object_mut() {
                    o.insert("_uacs".into(), Value::Array(uacs));
                    o.insert("_title".into(), Value::String(title));
                }
                out.push(case);
            }
        }
        collect(spec, topic.get("children"), &here, top.as_deref(), out, depth + 1);
    }
}

/// The test cases of `test-design/test-cases.json` in file order, with the
/// whole file. (None, []) when there is no file.
pub fn read_cases(dir: &Path) -> Result<(Option<Value>, Vec<Value>), String> {
    read_cases_with(dir, false)
}

/// `read_cases`, with shared step blocks written out in full first (as the draw does), so a
/// file still holding `blocks` / `use` reads as the full steps it stands for.
pub fn read_cases_expanded(dir: &Path) -> Result<(Option<Value>, Vec<Value>), String> {
    read_cases_with(dir, true)
}

fn read_cases_with(dir: &Path, expand: bool) -> Result<(Option<Value>, Vec<Value>), String> {
    let path = dir.join(DESIGN.folder).join(CASES_FILE);
    let text = match read_capped(&path, MAX_LAYOUT_BYTES as u64) {
        Ok(Some(t)) => t,
        Ok(None) => return Ok((None, Vec::new())),
        Err(e) => return Err(read_error(e, "test-design/test-cases.json")),
    };
    let mut spec: Value = serde_json::from_str(&text).map_err(|_| "test-design/test-cases.json is not valid JSON.".to_string())?;
    if expand {
        crate::skills::draw::mindmap::expand_blocks(&mut spec)
            .map_err(|_| "test-design/test-cases.json has step blocks that cannot be expanded: draw the test design again.".to_string())?;
    }
    let mut cases = Vec::new();
    collect(&spec, spec.get("topics"), &[], None, &mut cases, 0);
    Ok((Some(spec), cases))
}

/// Test case id -> ADO id, from the `ado` field of test-cases.json and then the registry.
pub fn known_ids(reg: &Registry, cases: &[Value]) -> BTreeMap<String, i64> {
    let mut ids = BTreeMap::new();
    for c in cases {
        if let (Some(id), Some(ado)) = (case_id(c), ado_id(c)) {
            ids.insert(id, ado);
        }
    }
    for (id, wid) in &reg.stages.upload.cases {
        ids.insert(id.clone(), *wid);
    }
    ids
}

/// Work out the state of every stage from the files and the records.
pub fn refresh(dir: &Path, reg: &mut Registry) {
    for spec in STAGES.iter() {
        let (pages, attachments) = stage_files(dir, spec);
        let changed = local_changed(dir, stage_of(reg, spec), spec);
        let st = stage_of_mut(reg, spec);
        st.state = if pages.is_empty() && attachments.is_empty() {
            "pending"
        } else if changed {
            "drafted"
        } else if st.stale.as_deref().is_some_and(|s| !s.is_empty()) {
            "stale"
        } else {
            "published"
        }
        .to_string();
    }
    let cases = read_cases(dir).map(|(_, c)| c).unwrap_or_default();
    // Deliberate divergence: the upload counts only cases with a usable id
    // (Python raises on a case with none).
    let have = known_ids(reg, &cases);
    let ids: Vec<String> = cases.iter().filter_map(case_id).collect();
    let missing = ids.iter().filter(|id| !have.contains_key(*id)).count();
    reg.stages.upload.state = if ids.is_empty() || missing == ids.len() {
        "pending"
    } else if missing > 0 {
        "stale"
    } else {
        "done"
    }
    .to_string();
}

/// Said when the workspace was set up without uploads.
pub const LOCAL_ONLY: &str = "the workspace is local only. Run setup --upload to turn uploads on";

/// True when setup found a requirement document.
pub fn has_requirement(reg: &Registry) -> bool {
    reg.inputs.iter().any(|i| i.kind == "requirement")
}

/// Why a step cannot run yet: no requirement stops the analysis, design waits
/// for the analysis, upload for the design. A local-only workspace uploads
/// nothing, so its design waits only for the analysis files.
pub fn blocked(reg: &Registry) -> BTreeMap<&'static str, String> {
    let mut out = BTreeMap::new();
    if !has_requirement(reg) {
        out.insert("analysis", "no requirement document yet: run setup".to_string());
    }
    if reg.local_only {
        if reg.stages.analysis.state == "pending" {
            out.insert("design", "the test analysis is not written yet: run analysis first".to_string());
        }
        out.insert("upload", LOCAL_ONLY.to_string());
        return out;
    }
    if reg.stages.analysis.state != "published" {
        out.insert("design", format!("the test analysis is {}: publish it first", reg.stages.analysis.state));
    }
    if reg.stages.design.state != "published" {
        out.insert("upload", format!("the test design is {}: publish it first", reg.stages.design.state));
    }
    out
}

/// The first stage that is not finished, in the order analysis, design, upload.
/// `setup` when there is no requirement document yet.
pub fn next_step(reg: &Registry) -> Option<&'static str> {
    if !has_requirement(reg) {
        return Some("setup");
    }
    if reg.local_only {
        return [("analysis", &reg.stages.analysis), ("design", &reg.stages.design)]
            .into_iter()
            .find(|(_, st)| st.state == "pending")
            .map(|(name, _)| name);
    }
    if reg.stages.analysis.state != "published" {
        Some("analysis")
    } else if reg.stages.design.state != "published" {
        Some("design")
    } else if reg.stages.upload.state != "done" {
        Some("upload")
    } else {
        None
    }
}

/// `workspace.py status()`, plus the workspace's own folder.
pub fn status(dir: &Path, reg: &mut Registry) -> Value {
    refresh(dir, reg);
    let mut stages = serde_json::Map::new();
    for (name, state, stale) in [
        ("analysis", &reg.stages.analysis.state, &reg.stages.analysis.stale),
        ("design", &reg.stages.design.state, &reg.stages.design.stale),
    ] {
        let mut entry = serde_json::Map::new();
        entry.insert("state".into(), json!(state));
        if let (Some(why), "stale") = (stale.as_deref().filter(|s| !s.is_empty()), state.as_str()) {
            entry.insert("because".into(), json!(why));
        }
        stages.insert(name.into(), Value::Object(entry));
    }
    stages.insert("upload".into(), json!({ "state": reg.stages.upload.state }));
    let done = format!("nothing: {}", if reg.local_only { LOCAL_ONLY } else { "every stage is published" });
    let mut out = json!({
        "workspace": dir.to_string_lossy(),
        "feature": reg.wiki.feature_path,
        "local_only": reg.local_only,
        "stages": stages,
        "next": next_step(reg).unwrap_or(done.as_str()),
        "blocked": blocked(reg),
        "requirement_only": !reg.inputs.iter().any(|i| i.kind == "solution"),
        "sources": reg.sources,
        "module": reg.module,
        "names": { "module": reg.module, "feature": reg.feature },
    });
    // A cases file that cannot be read must not look like "no cases".
    if let Err(note) = read_cases(dir) {
        out["note"] = json!(note);
    }
    out
}
