//! `skill_publish`: read the wiki, work out the dry run, ask the person in
//! Test Case Manager, and only on their yes write the attachments, the pages
//! and the task comment (`cmd_publish` of the published `workspace.py`, after
//! `if not a.yes`). The writes go through `ado/wiki_write.rs`, the one audited
//! PUT module.
//!
//! Where each value comes from:
//! - the organization: only the signed-in one. A registry that names another
//!   one is refused before any request, so an assistant-edited registry cannot
//!   put another host into a task comment's links;
//! - the pages' paths: only the registry's feature path, which the plan bound
//!   to the workspace folder. Nothing path-like is read from the request;
//! - the folder and the files: looked at again right after the person's yes,
//!   and the plan is made again and must be the one they were shown.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};

use super::feature_key::{feature_key, take_own_key};
use super::links::{attachment_link, attachment_name, page_url, stage_page_links};
use super::publish_progress::Progress;
use super::publish_plan::{dry_run_json, parent_path, paths_to_read, plan_publish, Current, PublishPlan};
use super::registry::{file_sha, log, save, LOCAL_ONLY, sha, stage_of, stage_of_mut, AttRec, PageRec, Registry};
use super::setup::{describe, leaf, normalize_path};
use super::common::{ado_text, blocking, fail, today, Failure};
use super::SETUP_LOCK;
use super::stages::{StageSpec, ANALYSIS, DESIGN};
use super::{join_no_links, open_in};
use crate::ado::endpoints::percent_decode;
use crate::ado::wiki_read::{WikiRef, MAX_ATTACHMENT_BYTES};
use crate::ado::wiki_write::{WikiWriteError, MAX_ATTACHMENT_TRIES};
use crate::ado::{AdoClient, AdoError};
use crate::skills::events::PublishStep;
use crate::skills::ask::{ask, AskKind, AskOutcome, NewAsk};

const CHANGED_WHILE_WAITING: &str = "The workspace changed while waiting for an answer: publish again.";
const NOT_THIS_FEATURE: &str = "This workspace does not match its feature page: run skill_setup again.";
const NO_FREE_NAME: &str =
    "Could not find a free name for an attachment on the wiki. Remove its old versions from the wiki or rename the file, then publish again.";
const NOTHING_NEW: &str = "Nothing is new: every page and file is as the wiki holds it.";
const STALE_TITLE: &str = "Nothing changed here. Mark the stage as up to date?";
const ANALYSIS_REPUBLISHED: &str = "the test analysis was published again";
const SAVE_FAILED_AFTER_WRITES: &str =
    "The wiki was updated, but the workspace record could not be saved: run skill_setup before the next publish.";
const MAX_ASKED_FILES: usize = 50;

#[derive(Deserialize)]
struct PublishBody {
    #[serde(default)]
    feature: String,
    #[serde(default)]
    stage: String,
    #[serde(default)]
    task: Option<Value>,
}

/// Whether a registry's `organization` names `signed_in`: the bare name,
/// `https://dev.azure.com/<org>` or `https://<org>.visualstudio.com`, in any case.
pub fn registry_org_is(recorded: &str, signed_in: &str) -> bool {
    let signed_in = signed_in.trim();
    if signed_in.is_empty() {
        return false;
    }
    let recorded = recorded.trim().trim_end_matches('/');
    let name = match recorded.split_once("://") {
        None => recorded.to_string(),
        Some((scheme, rest)) => {
            if !scheme.eq_ignore_ascii_case("https") {
                return false;
            }
            let (host, tail) = rest.split_once('/').map_or((rest, ""), |(h, t)| (h, t));
            let host = host.to_ascii_lowercase();
            if host == "dev.azure.com" {
                percent_decode(tail)
            } else if let Some(org) = host.strip_suffix(".visualstudio.com").filter(|o| !o.is_empty() && !o.contains('.')) {
                if !tail.is_empty() {
                    return false;
                }
                org.to_string()
            } else {
                return false;
            }
        }
    };
    !name.is_empty() && !name.contains(['/', '\\']) && name.eq_ignore_ascii_case(signed_in)
}

fn stage_spec(key: &str) -> Option<StageSpec> {
    match key {
        "analysis" => Some(ANALYSIS),
        "design" => Some(DESIGN),
        _ => None,
    }
}

/// Publish one stage of a feature's workspace. `org` and `project` are the
/// signed-in ones; `confirm` is how long the person has to answer.
pub async fn skill_publish_with(
    c: &AdoClient,
    work_root: &Path,
    org: &str,
    project: &str,
    body: &str,
    confirm: Duration,
) -> (u16, String) {
    match publish_inner(c, work_root, org, project, body, confirm).await {
        Ok(v) => (200, v.to_string()),
        Err((code, msg)) => (code, json!({ "error": msg }).to_string()),
    }
}

/// What the wiki holds now: every page with its text, the parent without, the
/// wiki's own root (a missing wiki answers a page read with "no such page" too)
/// and the task.
async fn read_current(
    c: &AdoClient,
    w: &WikiRef,
    dir: &Path,
    reg: &Registry,
    spec: &StageSpec,
    task: Option<i32>,
) -> Result<Current, Failure> {
    // The checks that come before any request: links, the wiki block, the stage's order.
    let paths = paths_to_read(dir, reg, spec).map_err(|e| fail(400, e))?;
    let mut pages = BTreeMap::new();
    for p in paths {
        let page = c.wiki_page_versioned(w, &p, true).await.map_err(|e| ado_text(&e))?;
        pages.insert(p, page);
    }
    let parent = c.wiki_page_versioned(w, &parent_path(reg, spec), false).await.map_err(|e| ado_text(&e))?;
    // A page that exists proves the wiki does; otherwise ask the wiki's root.
    let wiki_exists = parent.is_some()
        || pages.values().any(Option::is_some)
        || c.wiki_page_versioned(w, "/", false).await.map_err(|e| ado_text(&e))?.is_some();
    let task = match task {
        None => None,
        Some(id) => Some(c.work_item_brief(&w.org, id).await.map_err(|e| match e {
            AdoError::NotFound => fail(404, "That task was not found."),
            other => ado_text(&other),
        })?),
    };
    Ok(Current { pages, parent_exists: parent.is_some(), wiki_exists, task })
}

/// A write's failure as a sentence: the guard and conflict sentences as they are,
/// an Azure DevOps failure as the house sentence (the raw answer goes to the log).
fn write_err(e: WikiWriteError) -> String {
    match e {
        WikiWriteError::Ado(a) => {
            crate::applog::warn(format!("skills: a wiki write failed: {a:?}"));
            ado_text(&a).1
        }
        other => other.to_string(),
    }
}

fn page_title(plan_file: &str, spec: &StageSpec) -> String {
    let name = plan_file.rsplit('/').next().unwrap_or(plan_file);
    spec.pages.iter().find(|(f, _)| *f == name).map_or(name, |(_, t)| t).to_string()
}

/// One line per page, attachment and the comment: what the person is asked to allow.
fn ask_text(plan: &PublishPlan, spec: &StageSpec, reg: &Registry) -> String {
    let mut lines = vec![format!(
        "Wiki {} in project {}, under {}.",
        reg.wiki.wiki, reg.wiki.project, plan.parent.0
    )];
    if !plan.changed {
        lines.push("No page or file changed. The stage will be marked as up to date.".to_string());
        return lines.join("\n");
    }
    if !plan.parent.1 {
        lines.push(format!("Create the page \"{}\".", leaf(&plan.parent.0)));
    }
    for (f, _) in &plan.uploads {
        lines.push(format!("Upload the file {}.", plan.names.get(f).map_or(f.as_str(), String::as_str)));
    }
    for pg in &plan.pages {
        let title = page_title(&pg.file, spec);
        lines.push(match pg.action {
            "create" => format!("Create the page \"{title}\"."),
            "update" => format!("Update the page \"{title}\"."),
            _ => format!("Leave the page \"{title}\" as it is."),
        });
    }
    if let (Some((id, _)), task) = (&plan.comment, &plan.task) {
        // The id can be any kind of work item: say which.
        lines.push(match task {
            Some(t) => {
                let kind = t.work_item_type.trim().to_lowercase();
                let kind = if kind.is_empty() { "work item" } else { kind.as_str() };
                format!("Comment on {kind} {id}: {}.", t.title)
            }
            None => format!("Comment on work item {id}."),
        });
    }
    lines.join("\n")
}

fn not_sent(mut dry: Value, answer: Option<&str>) -> Value {
    dry["sent"] = json!(false);
    if let Some(a) = answer {
        dry["answer"] = json!(a);
    }
    dry
}

async fn publish_inner(
    c: &AdoClient,
    work_root: &Path,
    org: &str,
    project: &str,
    body: &str,
    confirm: Duration,
) -> Result<Value, Failure> {
    let req: PublishBody =
        serde_json::from_str(body).map_err(|_| fail(400, "The request needs a feature, a stage and, if wanted, a task number."))?;
    let spec = stage_spec(req.stage.trim()).ok_or_else(|| fail(400, "stage must be analysis or design."))?;
    let task = match &req.task {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_i64()
                .and_then(|t| i32::try_from(t).ok())
                .filter(|t| *t > 0)
                .ok_or_else(|| fail(400, "task must be a work item number."))?,
        ),
    };
    let feature = req.feature.trim();
    let (dir, reg) = open_in(work_root, feature, Some(org))?;
    // A local-only workspace publishes nothing, whatever the stage's state: refused before any wiki call.
    if reg.local_only {
        return Err(fail(409, format!("Cannot publish the {}: {LOCAL_ONLY}", spec.what.to_lowercase())));
    }
    // Every request below goes to the signed-in organization, to the registry's project and wiki.
    let w = WikiRef { org: org.trim().to_string(), project: reg.wiki.project.clone(), wiki: reg.wiki.wiki.clone() };

    let cur = read_current(c, &w, &dir, &reg, &spec, task).await?;
    // The registry's project and wiki decide where pages go: its feature page must be there. The check is
    // by path: a feature number taken from the path is not a page id.
    let feature_path = normalize_path(&reg.wiki.feature_path);
    let page = match c.wiki_page_versioned(&w, &feature_path, false).await {
        Ok(Some(page)) => page,
        // No page: if the plan finds the wiki itself missing, that is the better answer.
        Ok(None) => {
            return Err(match plan_publish(&dir, &reg, &spec, &cur) {
                Err(e) if e == super::publish_plan::WIKI_NOT_FOUND => fail(404, e),
                _ => fail(400, NOT_THIS_FEATURE),
            })
        }
        Err(e) => return Err(ado_text(&e)),
    };
    // The workspace takes the page's own key while no attachment has a name. Here that is only a
    // picture on a copy: nothing is saved before the person says yes.
    let own = feature_key(&feature_path, page.id);
    let mut planned = reg.clone();
    let notes: Vec<String> = take_own_key(&mut planned, own.clone(), &today()).into_iter().collect();
    let plan = plan_publish(&dir, &planned, &spec, &cur).map_err(|e| {
        if e == super::publish_plan::WIKI_NOT_FOUND {
            fail(404, e)
        } else {
            fail(400, e)
        }
    })?;
    let stale = stage_of(&reg, &spec).stale.as_deref().is_some_and(|s| !s.is_empty());
    let mut dry = dry_run_json(&plan, &notes);
    dry["wiki"] = json!({ "project": reg.wiki.project, "wiki": reg.wiki.wiki, "parent_page": plan.parent.0 });
    if !plan.changed && !stale {
        let mut out = not_sent(dry, None);
        out["note"] = json!(NOTHING_NEW);
        return Ok(out);
    }

    let title = if !plan.changed {
        STALE_TITLE
    } else if spec.key == ANALYSIS.key {
        "Upload the test analysis to the wiki?"
    } else {
        "Upload the test design to the wiki?"
    };
    let files: Vec<String> = plan
        .pages
        .iter()
        .map(|p| p.file.clone())
        .chain(plan.names.keys().map(|f| format!("{}/{f}", spec.folder)))
        .take(MAX_ASKED_FILES)
        .collect();
    let outcome = ask(
        NewAsk {
            feature: Some(feature.to_string()),
            kind: AskKind::Publish,
            title: title.to_string(),
            text: ask_text(&plan, &spec, &reg),
            files,
            payload: dry.clone(),
        },
        confirm,
    )
    .await;
    match outcome {
        AskOutcome::Answered { yes: true, .. } => {}
        AskOutcome::Answered { yes: false, .. } => return Ok(not_sent(dry, Some("no"))),
        AskOutcome::TimedOut => return Ok(not_sent(dry, Some("timed_out"))),
        AskOutcome::Busy => return Ok(not_sent(dry, Some("busy"))),
    }

    // One setup or publish at a time while the files and the registry are read and written.
    let _one_at_a_time = SETUP_LOCK.lock().await;
    // The person said yes to what they were shown. Look at the folder and the files again,
    // and go on only if the plan is the same one.
    let (dir, mut reg_now) = match open_in(work_root, feature, Some(org)) {
        Ok(found) => found,
        Err((404, _)) => return Err(fail(409, CHANGED_WHILE_WAITING)),
        Err(other) => return Err(other),
    };
    let (before, now) = (stage_of(&reg, &spec), stage_of(&reg_now, &spec));
    if reg_now.wiki != reg.wiki || now.pages != before.pages || now.attachments != before.attachments {
        return Err(fail(409, CHANGED_WHILE_WAITING));
    }
    // Only now is the move kept: execute_in saves it, with its line in the ledger.
    let kept_notes: Vec<String> = take_own_key(&mut reg_now, own, &today()).into_iter().collect();
    let again = plan_publish(&dir, &reg_now, &spec, &cur).map_err(|_| fail(409, CHANGED_WHILE_WAITING))?;
    if again != plan {
        return Err(fail(409, CHANGED_WHILE_WAITING));
    }
    // The comment goes to the task's own project (from Azure DevOps), else to the signed-in one.
    let result = execute_in(c, &w, project, &dir, &mut reg_now, &again, &cur, &today()).await;
    crate::skills::events::workspace_changed(feature);
    result
        .map(|mut out| {
            out["notes"] = json!(kept_notes);
            out
        })
        .map_err(|m| {
            crate::applog::warn(format!("skills: publish stopped: {m}"));
            fail(502, m)
        })
}

/// Do what the plan says, in the published script's order: the attachments, the
/// parent page, the pages, the records, the ledger and then the comment. The
/// registry is saved on every way out once anything was attempted.
#[allow(clippy::too_many_arguments)]
async fn execute_in(
    c: &AdoClient,
    w: &WikiRef,
    signed_in_project: &str,
    dir: &Path,
    reg: &mut Registry,
    plan: &PublishPlan,
    cur: &Current,
    today: &str,
) -> Result<Value, String> {
    let spec = stage_spec(plan.stage).ok_or_else(|| "That stage cannot be published.".to_string())?;
    // Everything the writes need from the disk is read before the first write.
    let inputs = {
        let (job_dir, job_plan) = (dir.to_path_buf(), plan.clone());
        blocking(move || read_inputs(&job_dir, &spec, &job_plan)).await.map_err(|(_, m)| m)??
    };
    let mut attempted = false;
    let mut steps = vec![PublishStep::Files; plan.uploads.len()];
    if plan.changed && !plan.parent.1 {
        steps.push(PublishStep::Pages);
    }
    steps.extend(plan.pages.iter().map(|_| PublishStep::Pages));
    if plan.changed && plan.comment.is_some() {
        steps.push(PublishStep::Comment);
    }
    // Dropped when the writes end, whichever way, so the bar never sticks.
    let feature = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut progress = Progress::start(&feature, steps);
    let out = write_all(c, w, signed_in_project, dir, reg, plan, cur, &spec, &inputs, today, &mut attempted, &mut progress).await;
    if attempted {
        if let Err(e) = save(dir, reg) {
            return match out {
                Ok(_) => Err(SAVE_FAILED_AFTER_WRITES.to_string()),
                Err(first) => {
                    crate::applog::warn(format!("skills: the workspace record was not saved after a failed publish: {e}"));
                    Err(first)
                }
            };
        }
    }
    out
}

/// The bytes to upload with their hashes, and each page file's hash, as they are now.
struct Inputs {
    /// attachment file -> (bytes, sha of those bytes)
    attachments: BTreeMap<String, (Vec<u8>, String)>,
    /// page file -> sha
    pages: BTreeMap<String, String>,
}

fn file_name(plan_file: &str) -> &str {
    plan_file.rsplit('/').next().unwrap_or(plan_file)
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    const FAILED: &str = "A workspace file could not be read.";
    let file = std::fs::File::open(path).map_err(|_| FAILED.to_string())?;
    let mut data = Vec::new();
    file.take(MAX_ATTACHMENT_BYTES as u64 + 1).read_to_end(&mut data).map_err(|_| FAILED.to_string())?;
    if data.len() > MAX_ATTACHMENT_BYTES {
        return Err("A workspace file is too big to upload.".to_string());
    }
    Ok(data)
}

fn read_inputs(dir: &Path, spec: &StageSpec, plan: &PublishPlan) -> Result<Inputs, String> {
    let mut attachments = BTreeMap::new();
    for (f, _) in &plan.uploads {
        let path = join_no_links(dir, &[spec.folder, f])?;
        let bytes = read_bytes(&path)?;
        let digest = sha(&bytes);
        attachments.insert(f.clone(), (bytes, digest));
    }
    let mut pages = BTreeMap::new();
    for pg in &plan.pages {
        let f = file_name(&pg.file);
        let path = join_no_links(dir, &[spec.folder, f])?;
        pages.insert(f.to_string(), file_sha(&path)?);
    }
    Ok(Inputs { attachments, pages })
}

/// A page's text with the attachment names that changed on the way (a name was
/// taken) put in the links `to_wiki` wrote for the planned names.
fn with_final_names(text: &str, planned: &BTreeMap<String, String>, now: &BTreeMap<String, String>) -> String {
    let mut out = text.to_string();
    for (f, old) in planned {
        if let Some(new) = now.get(f).filter(|n| *n != old) {
            out = out.replace(&format!("]({})", attachment_link(old)), &format!("]({})", attachment_link(new)));
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
async fn write_all(
    c: &AdoClient,
    w: &WikiRef,
    signed_in_project: &str,
    dir: &Path,
    reg: &mut Registry,
    plan: &PublishPlan,
    cur: &Current,
    spec: &StageSpec,
    inputs: &Inputs,
    today: &str,
    attempted: &mut bool,
    progress: &mut Progress,
) -> Result<Value, String> {
    let feature_path = reg.wiki.feature_path.clone();
    let feature_id = reg.wiki.feature_id.clone();
    let mut wrote = false;
    let mut names = plan.names.clone();
    *attempted = true;

    // Attachments first, each on the first free name.
    for (f, first_n) in &plan.uploads {
        let (bytes, digest) = inputs.attachments.get(f).ok_or_else(|| "A workspace file could not be read.".to_string())?;
        let mut n = *first_n;
        let mut name = names.get(f).cloned().unwrap_or_else(|| attachment_name(&feature_id, f, n));
        let mut landed = false;
        for _ in 0..MAX_ATTACHMENT_TRIES {
            match c.put_wiki_attachment(w, &name, bytes).await {
                Ok(_) => {
                    landed = true;
                    break;
                }
                Err(WikiWriteError::NameTaken) => {
                    n += 1;
                    name = attachment_name(&feature_id, f, n);
                }
                Err(e) => return Err(write_err(e)),
            }
        }
        if !landed {
            return Err(NO_FREE_NAME.to_string());
        }
        names.insert(f.clone(), name.clone());
        stage_of_mut(reg, spec).attachments.insert(f.clone(), AttRec { name: Some(name), n, sha: Some(digest.clone()) });
        wrote = true;
        progress.wrote();
    }
    stage_of_mut(reg, spec).attachments.retain(|f, _| plan.names.contains_key(f));

    // The parent page, when the wiki has none.
    if plan.changed && !plan.parent.1 {
        let links = stage_page_links(&feature_path, spec);
        let items: Vec<String> = plan
            .pages
            .iter()
            .filter_map(|pg| {
                let f = file_name(&pg.file);
                links.get(f).map(|l| format!("- [{}]({l})", page_title(&pg.file, spec)))
            })
            .collect();
        let index = format!(
            "{} for this feature, written by the phx-test-case-generation command.\n\n{}\n",
            spec.what,
            items.join("\n")
        );
        c.put_wiki_page(w, &feature_path, &plan.parent.0, &index, None).await.map_err(write_err)?;
        progress.wrote();
    }

    // The pages: the text as planned, with the names that landed.
    for pg in &plan.pages {
        let f = file_name(&pg.file).to_string();
        let text = with_final_names(&pg.new_text, &plan.names, &names);
        let on_wiki = cur.pages.get(&pg.path).and_then(|p| p.as_ref()).map(|p| p.content.replace("\r\n", "\n"));
        let same = pg.action == "unchanged" || (pg.action == "update" && on_wiki.as_deref() == Some(text.as_str()));
        let version = if same {
            pg.version.clone()
        } else {
            let v = c
                .put_wiki_page(w, &feature_path, &pg.path, &text, pg.version.as_deref())
                .await
                .map_err(write_err)?;
            wrote = true;
            Some(v)
        };
        let page_sha = inputs.pages.get(&f).cloned();
        stage_of_mut(reg, spec).pages.insert(f, PageRec { path: pg.path.clone(), version, sha: page_sha });
        progress.wrote();
    }
    let kept: Vec<String> = plan.pages.iter().map(|p| file_name(&p.file).to_string()).collect();
    let st = stage_of_mut(reg, spec);
    st.pages.retain(|f, _| kept.contains(f));
    st.stale = None;
    if wrote && spec.key == ANALYSIS.key && !reg.stages.design.pages.is_empty() {
        reg.stages.design.stale = Some(ANALYSIS_REPUBLISHED.to_string());
    }
    let line = format!(
        "{}: published {}",
        spec.key,
        if wrote { kept.join(", ") } else { "nothing new".to_string() }
    );
    log(reg, &line, today);

    let published: Vec<Value> =
        plan.pages.iter().map(|pg| json!({ "page": page_title(&pg.file, spec), "url": page_url(&reg.wiki, &pg.path) })).collect();
    let mut result = json!({ "stage": spec.key, "published": published, "changed": wrote });

    // The comment, last: only when every write above went through.
    // A stage marked up to date with nothing new writes nothing to Azure DevOps, comment included.
    if let (true, Some((task, lines))) = (plan.changed, &plan.comment) {
        let project = plan.task.as_ref().map(|t| t.project.as_str()).filter(|p| !p.is_empty()).unwrap_or(signed_in_project);
        let html = super::publish_plan::comment_html(lines);
        let id = c.post_work_item_comment(&w.org, project, *task, &html).await.map_err(write_err)?;
        result["comment_id"] = json!(id);
        progress.wrote();
        stage_of_mut(reg, spec).task = Some(*task);
        log(reg, &format!("{}: commented on task {task}", spec.key), today);
    }
    result["status"] = describe(dir, reg);
    Ok(result)
}
