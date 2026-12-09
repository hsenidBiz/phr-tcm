//! `skill_upload`: the design's `test-cases.json` as TCM's import JSON, handed
//! to the queue of the selected PBI (the person reviews and uploads there with
//! TCM's own upload), then the ids of the created cases read back by title
//! (`cmd_upload` of the published `workspace.py`, without its own creating).
//!
//! Where each value comes from:
//! - the organization: only the signed-in one (the registry must agree);
//! - the PBI: the one in the request, which must be the PBI selected in TCM.
//!   The registry only refuses a different one: it never chooses;
//! - the queued file: written by TCM under the workspace's `upload` folder,
//!   named `pbi-<number>.json` by TCM. The registry's `queued` values are read
//!   back only when they are exactly that name: the registry sits where an
//!   assistant can edit it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{json, Value};

use super::registry::{case_id, known_ids, load, log, read_cases, refresh, save, status, blocked, Registry};
use super::setup_read::{ado_text, fail, today, Failure, SETUP_LOCK};
use super::upload_map::import_json;
use super::{feature_dir_in, join_no_links};
use crate::ado::AdoClient;
use crate::ai_bridge::BridgeContext;
use crate::fs_safe::safe_entry;

pub const SELECT_PBI_FIRST: &str = "Select PBI {pbi} in Test Case Manager first: the queue that receives these cases is the selected PBI's. Then call skill_upload again.";
pub const MODULE_NEEDED: &str = "The Module is needed: call skill_upload again with module, written exactly as Azure DevOps lists it.";

const SIGN_IN_FIRST: &str = "sign in to Test Case Manager first";
const BAD_REQUEST: &str = "The request needs a feature and the PBI number.";
const OTHER_ORG: &str = "That workspace belongs to another organization.";
const NO_CASES: &str = "test-design/test-cases.json holds no test case.";
const BAD_QUEUED: &str = "The workspace record names a queued file that is not the one Test Case Manager writes: run skill_setup again.";
const NEXT_QUEUED: &str = "Ask the person to open Import Test Cases, review these cases and upload them; then call skill_upload again for the ids.";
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

/// `skill_upload` with the work root read from the app's settings.
pub async fn skill_upload(ctx: &BridgeContext, c: &AdoClient, body: &str) -> (u16, String) {
    match crate::skills::runtime::work_root() {
        Ok(root) => skill_upload_in(ctx, c, &root, body).await,
        Err(e) => (503, json!({ "error": e }).to_string()),
    }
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

fn case_title(case: &Value) -> String {
    case.get("title").and_then(Value::as_str).map(norm).unwrap_or_default()
}

/// The queued file's name for a PBI: TCM's own, never one from a file or a record.
fn queued_name(pbi: i32) -> String {
    format!("pbi-{pbi}.json")
}

/// A queued file the registry names, as the path TCM wrote it to: only
/// `upload/pbi-<this PBI>.json` is accepted, and a link anywhere on the way is refused.
/// Nothing is read or touched before this passes.
fn queued_path(dir: &Path, recorded: &str, pbi: i32) -> Result<PathBuf, Failure> {
    let name = queued_name(pbi);
    match safe_entry(recorded).as_deref() {
        Some([folder, file]) if *folder == UPLOAD_DIR && *file == name => {
            join_no_links(dir, &[UPLOAD_DIR, &name]).map_err(|e| fail(400, e))
        }
        _ => Err(fail(400, BAD_QUEUED)),
    }
}

fn parse_pbi(v: &Option<Value>) -> Option<i32> {
    v.as_ref()?.as_i64().and_then(|n| i32::try_from(n).ok()).filter(|n| *n > 0)
}

fn save_registry(dir: &Path, reg: &mut Registry) -> Result<(), Failure> {
    save(dir, reg).map_err(|e| fail(500, e))
}

async fn upload_inner(ctx: &BridgeContext, c: &AdoClient, work_root: &Path, body: &str) -> Result<Value, Failure> {
    let req: UploadBody = serde_json::from_str(body).map_err(|_| fail(400, BAD_REQUEST))?;
    let feature = req.feature.trim();
    let pbi = parse_pbi(&req.pbi).ok_or_else(|| fail(400, BAD_REQUEST))?;
    if ctx.org.trim().is_empty() {
        return Err(fail(503, SIGN_IN_FIRST));
    }
    // The queue that receives the cases is the selected PBI's: nothing is read or written otherwise.
    if ctx.current_pbi.as_ref().map(|p| p.id) != Some(pbi) {
        return Err(fail(409, SELECT_PBI_FIRST.replace("{pbi}", &pbi.to_string())));
    }
    let dir = feature_dir_in(work_root, feature).map_err(|e| fail(400, e))?;

    // One setup, publish or upload at a time while the registry is read and written.
    let _one_at_a_time = SETUP_LOCK.lock().await;
    let mut reg = match load(&dir).map_err(|e| fail(400, e))? {
        Some(r) => r,
        None => return Err(fail(404, "There is no workspace with that name: run setup first.")),
    };
    if !super::publish::registry_org_is(&reg.wiki.organization, &ctx.org) {
        return Err(fail(400, OTHER_ORG));
    }
    refresh(&dir, &mut reg);
    if let Some(why) = blocked(&reg).get("upload") {
        return Err(fail(409, format!("Cannot upload the test cases: {why}")));
    }
    let (spec, cases) = read_cases(&dir).map_err(|e| fail(400, e))?;
    let spec = spec.unwrap_or(Value::Null);
    if cases.is_empty() {
        return Err(fail(400, NO_CASES));
    }
    let mut seen = Vec::new();
    for case in &cases {
        match case_id(case) {
            Some(id) if !seen.contains(&id) => seen.push(id),
            Some(_) => return Err(fail(400, "Two test cases in test-design/test-cases.json have the same id.")),
            None => return Err(fail(400, "A test case in test-design/test-cases.json has no id.")),
        }
    }

    let module = match req.module.as_deref().map(str::trim).filter(|m| !m.is_empty()) {
        Some(m) if m.chars().count() > MAX_MODULE_CHARS => return Err(fail(400, "The Module is too long.")),
        Some(m) => m.to_string(),
        None => match reg.module.as_deref().map(str::trim).filter(|m| !m.is_empty()) {
            Some(m) => m.to_string(),
            None => return Err(fail(400, MODULE_NEEDED)),
        },
    };
    if let Some(old) = reg.stages.upload.pbi.filter(|old| *old != pbi) {
        return Err(fail(409, format!("This workspace's test cases were uploaded for PBI {old}: use that PBI")));
    }

    // The cases Azure DevOps already holds for the PBI: adopted by title, as `cmd_upload` does.
    let linked = c.get_pbi_test_cases(&ctx.org, pbi).await.map_err(|e| {
        crate::applog::warn(format!("skills: skill_upload could not read the PBI's test cases: {e:?}"));
        ado_text(&e)
    })?;
    let mut by_title: BTreeMap<String, i64> = BTreeMap::new();
    for t in &linked {
        by_title.entry(norm(&t.title)).or_insert(i64::from(t.id));
    }
    let have_before = known_ids(&reg, &cases);
    for case in &cases {
        let Some(id) = case_id(case) else { continue };
        if have_before.contains_key(&id) {
            continue;
        }
        if let Some(ado) = by_title.get(&case_title(case)) {
            reg.stages.upload.cases.insert(id, *ado);
        }
    }
    let have = known_ids(&reg, &cases);
    reg.module = Some(module.clone());
    reg.stages.upload.pbi = Some(pbi);
    let feature = feature.to_string();

    let pending: Vec<&Value> = cases.iter().filter(|c| case_id(c).is_some_and(|id| !have.contains_key(&id))).collect();
    // A case that has an id needs no queue entry any more, and nor does a name that is no case's.
    let pending_ids: Vec<String> = pending.iter().filter_map(|c| case_id(c)).collect();
    reg.stages.upload.queued.retain(|id, _| pending_ids.contains(id));

    if pending.is_empty() {
        log(&mut reg, &format!("upload: the ids of PBI {pbi}'s test cases are known"), &today());
        save_registry(&dir, &mut reg)?;
        crate::skills::events::workspace_changed(&feature);
        let ids: BTreeMap<String, i64> = cases.iter().filter_map(case_id).filter_map(|id| have.get(&id).map(|a| (id, *a))).collect();
        return Ok(json!({
            "done": true,
            "ado_ids": ids,
            "ado_ids_text": ado_ids_text(&cases, &ids),
            "status": status(&dir, &mut reg),
        }));
    }

    // Queued by an earlier call, and the file is still there: waiting for the person.
    let mut todo = Vec::new();
    let mut waiting = 0usize;
    for case in &pending {
        let id = case_id(case).unwrap_or_default();
        let still_queued = match reg.stages.upload.queued.get(&id) {
            Some(recorded) => queued_path(&dir, recorded, pbi)?.is_file(),
            None => false,
        };
        if still_queued {
            waiting += 1;
        } else {
            todo.push(*case);
        }
    }
    let file = join_no_links(&dir, &[UPLOAD_DIR, &queued_name(pbi)]).map_err(|e| fail(400, e))?;
    let relative = format!("{UPLOAD_DIR}/{}", queued_name(pbi));
    if !todo.is_empty() {
        // The file holds every case still without an id, so a rewrite never drops one that waits.
        let text = import_json(&spec, &pending, pbi, &module);
        if let Err(e) = std::fs::create_dir_all(dir.join(UPLOAD_DIR)) {
            crate::applog::warn(format!("skills: could not create the upload folder: {e}"));
            return Err(fail(500, "The upload folder could not be created."));
        }
        crate::ai_tools::atomic_write(&file, &text).map_err(|e| {
            crate::applog::warn(format!("skills: could not write the queued file: {e}"));
            fail(500, "The test cases could not be written for the queue.")
        })?;
        for case in &pending {
            if let Some(id) = case_id(case) {
                reg.stages.upload.queued.insert(id, relative.clone());
            }
        }
        log(&mut reg, &format!("upload: {} test case(s) queued for PBI {pbi}", pending.len()), &today());
    }
    save_registry(&dir, &mut reg)?;
    if !todo.is_empty() || waiting > 0 {
        crate::ai_bridge::announce_intake_path(&file.to_string_lossy());
    }
    crate::skills::events::workspace_changed(&feature);
    let ids: BTreeMap<String, i64> = cases.iter().filter_map(case_id).filter_map(|id| have.get(&id).map(|a| (id, *a))).collect();
    Ok(json!({
        "queued": pending.len(),
        "file": file.to_string_lossy(),
        "next": NEXT_QUEUED,
        "ado_ids_text": ado_ids_text(&cases, &ids),
    }))
}
