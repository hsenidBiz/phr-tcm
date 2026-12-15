//! `skill_upload`: the design's `test-cases.json` as TCM's import JSON, handed
//! to the queue of the selected PBI (the person reviews and uploads there with
//! TCM's own upload), then the ids of the created cases read back
//! (`cmd_upload` of the published `workspace.py`, without its own creating).
//!
//! Where each value comes from:
//! - the organization: only the signed-in one (the registry must agree);
//! - the PBI: the one in the request, which must be the PBI selected in TCM;
//!   without one, the recorded PBI or the one under the feature's work item
//!   (`feature_pbi`). The registry only refuses a different one: it never chooses;
//! - the queued file: written by TCM under the workspace's `upload` folder,
//!   named `pbi-<number>.json` by TCM. No path is ever read from the registry;
//! - which work item belongs to which design case: each entry TCM writes
//!   carries `design_id`, the queue keeps that key and stamps the created
//!   work item's `id` into the same entry. An id is adopted only when the PBI
//!   links it. A title is never a reason to adopt anything.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;
use serde_json::{json, Value};

use super::registry::{blocked, LOCAL_ONLY, case_id, known_ids, log, read_cases_expanded, refresh, save, sha, Registry};
use super::setup::describe;
use super::common::{ado_text, blocking, fail, today, Failure, SIGN_IN_FIRST};
use super::SETUP_LOCK;
use super::upload_map::{case_tags, case_full_title, common_tags, entry_for, import_json, module_note};
use super::upload_restamp::restamp_queued;
use super::{join_no_links, open_in};
use crate::ado::AdoClient;
use crate::ai_bridge::BridgeContext;
use crate::skills::draw::MAX_LAYOUT_BYTES;
use crate::skills::local::{read_capped, ReadError};

pub const SELECT_PBI_FIRST: &str = "Select PBI {pbi} in Test Case Manager first: the queue that receives these cases is the selected PBI's. Then call skill_upload again.";
pub const MODULE_NEEDED: &str = "The Module is needed: call skill_upload again with module, written exactly as Azure DevOps lists it.";

const BAD_REQUEST: &str = "The request needs a feature and the PBI number.";
const NO_CASES: &str = "test-design/test-cases.json holds no test case.";
const SAME_TITLES: &str = "Two test cases in test-design/test-cases.json have the same title: give each its own title, then call skill_upload again.";
const QUEUED_UNREADABLE: &str = "The file queued for this PBI could not be read: it is not valid JSON, or it is too big. Ask the person to fix it or remove it in Test Case Manager, then call skill_upload again.";
const NEXT_QUEUED: &str = "Ask the person to open Import Test Cases, review these cases and upload them; then call skill_upload again for the ids.";
const REMOVED_NOTE: &str = "These cases were queued, and the person removed them from the queue. They are not queued again by this call; call skill_upload again to queue them once more.";
const CHANGED_NOTE: &str = "These cases changed in the design after they were queued, and the queue still holds the old text. Ask the person to edit them in the queue, or to remove them there; then call skill_upload again.";
const SAME_TITLE_NOTE: &str = "These work items on the PBI have the same title as a design case but are not the cases Test Case Manager queued, so they were not taken as its ids. Ask the person to check the queue's duplicate warning before uploading.";
const UNLINKED_NOTE: &str = "These queued entries carry a work item id that the PBI does not link (or another case already has it), so it was not taken as the case's id. Ask the person to check them in the queue.";
const UPLOAD_DIR: &str = "upload";
const MAX_MODULE_CHARS: usize = 200;

#[derive(Deserialize)]
struct UploadBody {
    #[serde(default)]
    feature: String,
    #[serde(default)]
    pbi: Option<Value>,
    #[serde(default)]
    module: Option<String>,
}

/// Queue a feature's test cases for the selected PBI, or read their ids back.
pub async fn skill_upload_in(ctx: &BridgeContext, c: &AdoClient, work_root: &Path, body: &str) -> (u16, String) {
    match upload_inner(ctx, c, work_root, body).await {
        Ok(v) => (200, v.to_string()),
        Err((code, msg)) => (code, json!({ "error": msg }).to_string()),
    }
}

/// "TC01=41871, TC02=41872": the cases that have an id, in the file's order.
pub fn ado_ids_text(cases: &[Value], ids: &BTreeMap<String, i64>) -> String {
    cases
        .iter()
        .filter_map(case_id)
        .filter_map(|id| ids.get(&id).map(|ado| format!("{id}={ado}")))
        .collect::<Vec<_>>()
        .join(", ")
}

fn norm(title: &str) -> String {
    title.trim().to_lowercase()
}

/// The full title (`Feature | functional layer | Title`), lowercased: what two cases are compared by.
fn case_title(spec: &Value, case: &Value) -> String {
    case_full_title(spec, case).to_lowercase()
}

/// The queued file's name for a PBI: TCM's own, never one from a file or a record.
pub(super) fn queued_name(pbi: i32) -> String {
    format!("pbi-{pbi}.json")
}

fn parse_pbi(v: &Option<Value>) -> Option<i32> {
    v.as_ref()?.as_i64().and_then(|n| i32::try_from(n).ok()).filter(|n| *n > 0)
}

/// The PBI when the request names none: the recorded one, or the PBI under the feature.
async fn resolved_pbi(c: &AdoClient, work_root: &Path, org: &str, feature: &str) -> Result<i32, Failure> {
    use super::feature_pbi::{upload_target, UploadTarget};
    // A missing or foreign workspace keeps its own status; the target reads it again.
    open_in(work_root, feature, Some(org))?;
    match upload_target(c, work_root, org, feature).await.map_err(|e| fail(502, e))? {
        UploadTarget::Recorded { pbi } | UploadTarget::FromFeature { pbi } => Ok(pbi.id),
        UploadTarget::Choose { candidates, .. } => {
            let list = candidates.iter().map(|p| format!("#{} {}", p.id, p.title).trim().to_string()).collect::<Vec<_>>().join("; ");
            Err(fail(409, format!("More than one PBI is under the feature: {list}. Do not pick one: ask the person which one, then call skill_upload again with pbi.")))
        }
        UploadTarget::NotFound { reason } => Err(fail(404, format!("{reason} Call skill_upload again with pbi."))),
    }
}

/// The assistant named a PBI: it must be the one the feature's cases go to. Only a feature with no PBI found accepts any.
async fn checked_given(c: &AdoClient, work_root: &Path, org: &str, feature: &str, given: i32) -> Result<(), Failure> {
    use super::feature_pbi::{upload_target, UploadTarget};
    let (_, reg) = open_in(work_root, feature, Some(org))?;
    // A local-only workspace uploads nothing: the later check says so, with no read of the PBI first.
    if reg.local_only {
        return Ok(());
    }
    match upload_target(c, work_root, org, feature).await.map_err(|e| fail(502, e))? {
        UploadTarget::Recorded { pbi } | UploadTarget::FromFeature { pbi } if pbi.id != given => Err(fail(
            409,
            format!("PBI {given} is not the feature's PBI: its cases go to PBI {}. Do not use the PBI in the bar: ask the person, then call skill_upload again without pbi.", pbi.id),
        )),
        UploadTarget::Choose { candidates, .. } if !candidates.iter().any(|p| p.id == given) => {
            let list = candidates.iter().map(|p| format!("#{} {}", p.id, p.title).trim().to_string()).collect::<Vec<_>>().join("; ");
            Err(fail(409, format!("PBI {given} is not one of the PBIs under the feature: {list}. Do not pick one: ask the person which one, then call skill_upload again with pbi.")))
        }
        _ => Ok(()),
    }
}

fn save_registry(dir: &Path, reg: &mut Registry) -> Result<(), Failure> {
    save(dir, reg).map_err(|e| fail(500, e))
}

/// Case id -> work item id, for the cases in the file only, from `have`.
fn ids_in_file(cases: &[Value], have: &BTreeMap<String, i64>) -> BTreeMap<String, i64> {
    cases.iter().filter_map(case_id).filter_map(|id| have.get(&id).map(|a| (id, *a))).collect()
}

/// What the registry records for a queued case: the PBI it was queued for and a
/// hash of the entry TCM wrote, as `<pbi>:<sha>`. It is only ever compared, never used as a path.
pub(crate) fn queued_stamp(pbi: i32, entry: &Value) -> String {
    format!("{pbi}:{}", sha(entry.to_string().as_bytes()))
}

/// The queue file's document, and the work item id stamped into each entry, by `design_id`.
struct QueuedFile {
    doc: Value,
    entries: BTreeMap<String, Option<i64>>,
}

pub(super) fn entries_of(doc: &Value) -> Vec<&Value> {
    match doc {
        Value::Array(a) => a.iter().collect(),
        Value::Object(o) => o.get("test_cases").and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn read_queued(file: &Path) -> Result<Option<QueuedFile>, Failure> {
    let text = match read_capped(file, MAX_LAYOUT_BYTES as u64) {
        Ok(Some(t)) => t,
        Ok(None) => return Ok(None),
        Err(e) => {
            if e != ReadError::TooLarge {
                crate::applog::warn("skills: the queued file could not be read".to_string());
            }
            return Err(fail(400, QUEUED_UNREADABLE));
        }
    };
    let doc: Value = serde_json::from_str(crate::import_parser::strip_bom(&text)).map_err(|_| fail(400, QUEUED_UNREADABLE))?;
    let mut entries = BTreeMap::new();
    for e in entries_of(&doc) {
        let Some(design) = e.get("design_id").and_then(|d| d.as_str().map(str::to_string).or_else(|| d.as_i64().map(|n| n.to_string()))) else {
            continue;
        };
        let id = crate::import_parser::case_id_of(e).map(i64::from);
        entries.entry(design).or_insert(id);
    }
    Ok(Some(QueuedFile { doc, entries }))
}

/// Add `new` entries to the file's own document, keeping every entry already there as it is.
fn appended(existing: Option<Value>, new: Vec<Value>) -> Value {
    match existing {
        Some(Value::Array(mut a)) => {
            a.extend(new);
            Value::Array(a)
        }
        Some(Value::Object(mut o)) => {
            // A `test_cases` that is not a list holds nothing of ours: it is replaced, so the new entries are not lost.
            match o.get_mut("test_cases") {
                Some(Value::Array(a)) => a.extend(new),
                _ => {
                    o.insert("test_cases".to_string(), Value::Array(new));
                }
            }
            Value::Object(o)
        }
        _ => json!({ "test_cases": new }),
    }
}

async fn upload_inner(ctx: &BridgeContext, c: &AdoClient, work_root: &Path, body: &str) -> Result<Value, Failure> {
    let req: UploadBody = serde_json::from_str(body).map_err(|_| fail(400, BAD_REQUEST))?;
    let feature = req.feature.trim();
    let given = match &req.pbi {
        None | Some(Value::Null) => None,
        Some(_) => Some(parse_pbi(&req.pbi).ok_or_else(|| fail(400, BAD_REQUEST))?),
    };
    if ctx.org.trim().is_empty() {
        return Err(fail(503, SIGN_IN_FIRST));
    }
    let pbi = match given {
        Some(pbi) => {
            checked_given(c, work_root, &ctx.org, feature, pbi).await?;
            pbi
        }
        None => resolved_pbi(c, work_root, &ctx.org, feature).await?,
    };
    // The queue that receives the cases is the selected PBI's: nothing is read or written otherwise.
    if ctx.current_pbi.as_ref().map(|p| p.id) != Some(pbi) {
        return Err(fail(409, SELECT_PBI_FIRST.replace("{pbi}", &pbi.to_string())));
    }

    // One setup, publish or upload at a time while the registry is read and written.
    let _one_at_a_time = SETUP_LOCK.lock().await;
    let (dir, mut reg) = open_in(work_root, feature, Some(&ctx.org))?;
    // Hashing the stage files: off the async threads.
    let (job_dir, job_reg) = (dir.clone(), reg);
    reg = blocking(move || {
        let mut reg = job_reg;
        refresh(&job_dir, &mut reg);
        reg
    })
    .await?;
    if reg.local_only {
        return Err(fail(409, format!("Cannot upload the test cases: {LOCAL_ONLY}")));
    }
    if let Some(why) = blocked(&reg).get("upload") {
        return Err(fail(409, format!("Cannot upload the test cases: {why}")));
    }
    let (spec, cases) = read_cases_expanded(&dir).map_err(|e| fail(400, e))?;
    let spec = spec.unwrap_or(Value::Null);
    if cases.is_empty() {
        return Err(fail(400, NO_CASES));
    }
    let mut seen_ids = BTreeSet::new();
    let mut seen_titles = BTreeSet::new();
    for case in &cases {
        match case_id(case) {
            Some(id) if seen_ids.insert(id.clone()) => {}
            Some(_) => return Err(fail(400, "Two test cases in test-design/test-cases.json have the same id.")),
            None => return Err(fail(400, "A test case in test-design/test-cases.json has no id.")),
        }
        if !seen_titles.insert(case_title(&spec, case)) {
            return Err(fail(400, SAME_TITLES));
        }
    }

    let module = req
        .module
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .or_else(|| reg.module.as_deref().map(str::trim).filter(|m| !m.is_empty()))
        .ok_or_else(|| fail(400, MODULE_NEEDED))?
        .to_string();
    if module.chars().count() > MAX_MODULE_CHARS {
        return Err(fail(400, "The Module is too long."));
    }
    // A PBI is held to only once a case was created for it.
    if let Some(old) = reg.stages.upload.pbi.filter(|old| *old != pbi && !reg.stages.upload.cases.is_empty()) {
        return Err(fail(409, format!("This workspace's test cases were uploaded for PBI {old}: use that PBI")));
    }

    let file = join_no_links(&dir, &[UPLOAD_DIR, &queued_name(pbi)]).map_err(|e| fail(400, e))?;
    let mut queued_file = read_queued(&file)?;
    let linked = c.get_pbi_test_cases(&ctx.org, pbi).await.map_err(|e| {
        crate::applog::warn(format!("skills: skill_upload could not read the PBI's test cases: {e:?}"));
        ado_text(&e)
    })?;
    let linked_ids: BTreeSet<i64> = linked.iter().map(|t| i64::from(t.id)).collect();

    // Ids by exact mapping: a stamped entry's id, when the PBI links it and no other case holds it.
    let have_before = known_ids(&reg, &cases);
    let mut adopted = 0usize;
    let mut unlinked: Vec<Value> = Vec::new();
    if let Some(q) = &queued_file {
        for case in &cases {
            let Some(id) = case_id(case) else { continue };
            if have_before.contains_key(&id) {
                continue;
            }
            let Some(Some(stamped)) = q.entries.get(&id) else { continue };
            let taken = known_ids(&reg, &cases).values().any(|v| v == stamped);
            if linked_ids.contains(stamped) && !taken {
                reg.stages.upload.cases.insert(id, *stamped);
                adopted += 1;
            } else {
                unlinked.push(json!({ "case": id, "ado_id": stamped }));
            }
        }
    }
    let have = known_ids(&reg, &cases);
    let every = common_tags(&spec, pbi, &module);
    let notes: Vec<String> = module_note(&spec, &module).into_iter().collect();
    let ids = ids_in_file(&cases, &have);
    // The PBI is recorded once a case exists for it; before that a stale one is dropped.
    reg.stages.upload.pbi = if reg.stages.upload.cases.is_empty() { None } else { Some(pbi) };
    reg.module = Some(module.clone());
    let feature = feature.to_string();

    // What the registry recorded for another PBI is dropped, and so is a case that has its id.
    let prefix = format!("{pbi}:");
    let pending: Vec<&Value> = cases.iter().filter(|c| case_id(c).is_some_and(|id| !have.contains_key(&id))).collect();
    let pending_ids: Vec<String> = pending.iter().filter_map(|c| case_id(c)).collect();
    reg.stages.upload.queued.retain(|id, stamp| pending_ids.contains(id) && stamp.starts_with(&prefix));

    // Cases queued under the old `Feature | Area | Title` take the new entry once, so they do not read as changed.
    if let Some(q) = queued_file.as_mut() {
        let before = q.doc.clone();
        let n = restamp_queued(&mut q.doc, &mut reg.stages.upload.queued, &spec, &pending, pbi, &module);
        if n > 0 {
            if q.doc != before {
                let mut text = serde_json::to_string_pretty(&q.doc).map_err(|_| fail(500, "The test cases could not be written for the queue."))?;
                text.push('\n');
                crate::ai_tools::atomic_write(&file, &text).map_err(|e| {
                    crate::applog::warn(format!("skills: could not write the queued file: {e}"));
                    fail(500, "The test cases could not be written for the queue.")
                })?;
            }
            log(&mut reg, &format!("upload: {n} queued test case(s) took the new title"), &today());
        }
    }

    if pending.is_empty() {
        if adopted > 0 {
            log(&mut reg, &format!("upload: the ids of {adopted} test case(s) of PBI {pbi} were read back"), &today());
        }
        save_registry(&dir, &mut reg)?;
        crate::skills::events::workspace_changed(&feature);
        return Ok(json!({
            "done": true,
            "ado_ids": ids,
            "ado_ids_text": ado_ids_text(&cases, &ids),
            "common_tags": case_tags(&json!({}), &every),
            "notes": notes,
            "status": describe(&dir, &mut reg),
        }));
    }

    // Per case: in the file without an id is waiting; no entry and recorded as queued is removed; else new.
    let in_file = |id: &str| queued_file.as_ref().is_some_and(|q| q.entries.contains_key(id));
    let mut todo: Vec<&Value> = Vec::new();
    let mut waiting: Vec<String> = Vec::new();
    let mut removed: Vec<String> = Vec::new();
    let mut changed: Vec<String> = Vec::new();
    for case in &pending {
        let id = case_id(case).unwrap_or_default();
        if in_file(&id) {
            waiting.push(id.clone());
            let now = queued_stamp(pbi, &entry_for(&spec, case, pbi, &module));
            if reg.stages.upload.queued.get(&id).is_some_and(|was| *was != now) {
                changed.push(id);
            }
        } else if reg.stages.upload.queued.contains_key(&id) {
            removed.push(id);
        } else {
            todo.push(*case);
        }
    }
    for id in &removed {
        reg.stages.upload.queued.remove(id);
    }

    // Titles on the PBI that match a design case but were not mapped: reported, never adopted.
    let held: BTreeSet<i64> = have.values().copied().collect();
    let mut same_title: Vec<Value> = Vec::new();
    for case in &pending {
        let (id, title) = (case_id(case).unwrap_or_default(), case_title(&spec, case));
        for t in linked.iter().filter(|t| norm(&t.title) == title && !held.contains(&i64::from(t.id))) {
            same_title.push(json!({ "case": id, "ado_id": t.id }));
        }
    }

    if !todo.is_empty() {
        // The file's own entries stay exactly as they are; only the new cases are added.
        let fresh: Value = serde_json::from_str(&import_json(&spec, &todo, pbi, &module)).unwrap_or(Value::Null);
        let new_entries: Vec<Value> = fresh.get("test_cases").and_then(Value::as_array).cloned().unwrap_or_default();
        for (case, entry) in todo.iter().zip(&new_entries) {
            if let Some(id) = case_id(case) {
                reg.stages.upload.queued.insert(id, queued_stamp(pbi, entry));
            }
        }
        let doc = appended(queued_file.as_ref().map(|q| q.doc.clone()), new_entries);
        let mut text = serde_json::to_string_pretty(&doc).map_err(|_| fail(500, "The test cases could not be written for the queue."))?;
        text.push('\n');
        if let Err(e) = std::fs::create_dir_all(dir.join(UPLOAD_DIR)) {
            crate::applog::warn(format!("skills: could not create the upload folder: {e}"));
            return Err(fail(500, "The upload folder could not be created."));
        }
        crate::ai_tools::atomic_write(&file, &text).map_err(|e| {
            crate::applog::warn(format!("skills: could not write the queued file: {e}"));
            fail(500, "The test cases could not be written for the queue.")
        })?;
        log(&mut reg, &format!("upload: {} test case(s) queued for PBI {pbi}", todo.len()), &today());
    }
    save_registry(&dir, &mut reg)?;
    if !todo.is_empty() || !waiting.is_empty() {
        crate::ai_bridge::announce_intake_path(&file.to_string_lossy(), Some(pbi));
    }
    crate::skills::events::workspace_changed(&feature);

    let mut out = json!({
        "queued": todo.len(),
        "waiting": waiting.len(),
        "file": file.to_string_lossy(),
        "next": NEXT_QUEUED,
        "ado_ids_text": ado_ids_text(&cases, &ids),
        "common_tags": case_tags(&json!({}), &every),
        "notes": notes,
    });
    let reports: [(&str, &str, &str, Vec<Value>); 4] = [
        ("removed_from_queue", "removed_note", REMOVED_NOTE, removed.iter().map(|s| json!(s)).collect()),
        ("changed_since_queued", "changed_note", CHANGED_NOTE, changed.iter().map(|s| json!(s)).collect()),
        ("same_title_on_pbi", "same_title_note", SAME_TITLE_NOTE, same_title),
        ("unlinked_ids", "unlinked_note", UNLINKED_NOTE, unlinked),
    ];
    for (key, note_key, note, list) in reports {
        if !list.is_empty() {
            out[key] = Value::Array(list);
            out[note_key] = json!(note);
        }
    }
    Ok(out)
}
