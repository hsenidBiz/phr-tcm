//! `setup` of the published `workspace.py`, as a plan and an apply: the plan
//! reads the files and a snapshot of the wiki and writes nothing; the apply
//! writes the documents and pages and records what it did. A snapshot is read
//! by `setup_read`. Wiki text and the registry are untrusted: every name that
//! becomes a path is checked here before it is used.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::linked::{local_link, outside_pictures, resolve, rewrite, Link, LinkSource, Outcome, INPUT_FILES};
use super::links::{from_wiki, stage_page_links, unquote};
use super::registry::{
    file_sha, load, local_changed, log, read_cases, save, stage_files, stage_of, stage_of_mut, status, text_sha,
    AttRec, Input, PageRec, Registry,
};
use super::sorting::{Placed, Waiting};
use super::stages::{StageSpec, ATTACHMENT_TYPES, STAGES};
use super::feature_key::{feature_key, no_id_note, take_own_key};
use super::{feature_dir_in, join_no_links, valid_feature, FeatureKey};
use crate::ado::wiki_read::{TreeNode, VersionedPage};
use crate::fs_safe::{plain_folder_name, safe_entry};

pub const NO_REQUIREMENT: &str = "No page under the feature page was taken as a requirement";
pub const STALE_REASON: &str = "the requirement or solution documents changed";
const INPUT_FOLDERS: [&str; 2] = ["requirement", "solution"];
const ATTACHMENTS_FOLDER: &str = INPUT_FILES;
const MAX_ATTACHMENT_NAME_BYTES: usize = 200;
const MAX_FOLDER_CHARS: usize = 60;
const WRITE_FAILED: &str = "A workspace file could not be written.";

/// One document page setup read: its kind (`requirement` or `solution`), the page with its text,
/// the workspace file it goes to (`<kind>/<name>.md`), whether pages lie under it on the wiki, and
/// its own path in the wiki's repository (what its relative links are read against).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    pub kind: String,
    pub page: VersionedPage,
    pub file: String,
    pub has_kids: bool,
    pub page_file: String,
}

/// What setup read from the wiki.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub feature: VersionedPage,
    pub tree: TreeNode,
    pub inputs: Vec<Document>,
    /// Where each sorted page went, and the pages that wait for the person to sort them.
    pub sorted: Vec<Placed>,
    pub unsorted: Vec<Waiting>,
    /// The workspace's saved places after this setup's choices, and the ledger line of each change.
    pub sorting: BTreeMap<String, String>,
    pub sort_lines: Vec<String>,
    /// Stage key -> local file -> the wiki page of it, for the pages that exist.
    pub stage_pages: BTreeMap<&'static str, BTreeMap<String, VersionedPage>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prefer {
    Wiki,
    Local,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetupPlan {
    /// Stage key -> "download", "keep", "in sync", "adopt", "conflict", "keep local" or "nothing on the wiki".
    pub actions: BTreeMap<&'static str, String>,
    /// (`<stage folder>/<file>`, attachment name on the wiki) to read before applying.
    pub fetch: Vec<(String, String)>,
    /// (`<kind>/attachments/<file>`, where it is read from): the files the documents link.
    pub linked: Vec<(String, LinkSource)>,
    pub notes: Vec<String>,
    pub inputs_changed: bool,
}

/// `/` and the path without its outer slashes.
pub fn normalize_path(p: &str) -> String {
    format!("/{}", p.trim().trim_matches('/'))
}

pub fn leaf(path: &str) -> &str {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or("")
}

fn belongs_to(old: &str, new: &str) -> String {
    format!("This workspace belongs to {old}: use another folder for {new}")
}

/// The workspace must be the one of this feature page.
pub fn check_same_feature(reg: &Registry, feature_path: &str) -> Result<(), String> {
    if normalize_path(&reg.wiki.feature_path) == normalize_path(feature_path) {
        Ok(())
    } else {
        Err(belongs_to(&reg.wiki.feature_path, feature_path))
    }
}

struct NewInput<'a> {
    kind: &'a str,
    page: &'a VersionedPage,
    rel: String,
    links: Vec<Link>,
    /// The linked files this document holds, `<kind>/attachments/<name>`, sorted.
    attached: Vec<String>,
}

fn linked_key(kind: &str, name: &str) -> String {
    format!("{kind}/{INPUT_FILES}/{name}")
}

/// The sentence for a link no file could be saved for.
fn missed_note(what: &str, page: &str) -> String {
    format!("{what} is linked in {page}, but the wiki does not hold it. It was not downloaded")
}

/// The sentence for a linked file over the size cap: it stays a link, and the rest of setup goes on.
fn too_big_note(what: &str, page: &str) -> String {
    format!("{what} is linked in {page}, but it is too large to download. It was not downloaded")
}

/// The documents setup keeps, with their local names, and the notes about those it leaves out.
fn plan_inputs(snap: &Snapshot) -> (Vec<NewInput<'_>>, Vec<String>) {
    let mut out = Vec::new();
    let mut notes = Vec::new();
    // The names taken in each kind's attachments folder, across its documents.
    let mut taken: BTreeMap<&str, BTreeMap<String, String>> = BTreeMap::new();
    for doc in &snap.inputs {
        let Some(folder) = INPUT_FOLDERS.iter().find(|f| **f == doc.kind) else { continue };
        let page = &doc.page;
        if page.content.trim().is_empty() {
            // A page with no text and pages under it is only a heading in the wiki.
            if !doc.has_kids {
                notes.push(format!("{} has no text and was left out", page.path));
            }
            continue;
        }
        let links = resolve(&page.content, &doc.page_file, taken.entry(folder).or_default());
        for link in &links {
            match &link.outcome {
                Outcome::Missed(x) => notes.push(missed_note(x, &page.path)),
                Outcome::BadName(x) => notes.push(format!(
                    "{x} is linked in {}, but its name is not one Test Case Manager saves. It was not downloaded",
                    page.path
                )),
                Outcome::Skip | Outcome::File { .. } => {}
            }
        }
        let outside = outside_pictures(&page.content);
        if outside > 0 {
            notes.push(format!("{outside} picture(s) in {} are kept outside the wiki and were not downloaded", page.path));
        }
        let mut attached: Vec<String> = links
            .iter()
            .filter_map(|l| match &l.outcome {
                Outcome::File { name, .. } => Some(linked_key(folder, name)),
                _ => None,
            })
            .collect();
        attached.sort();
        attached.dedup();
        out.push(NewInput { kind: folder, page, rel: doc.file.clone(), links, attached });
    }
    (out, notes)
}

/// `requirement/<name>` or `requirement/attachments/<name>` (the same for `solution`), and
/// nothing else: a recorded file name is data an assistant can write.
pub(super) fn input_parts(file: &str) -> Option<Vec<&str>> {
    let parts = safe_entry(file)?;
    let shape = parts.len() == 2 || (parts.len() == 3 && parts[1] == ATTACHMENTS_FOLDER);
    (shape && INPUT_FOLDERS.contains(&parts[0])).then_some(parts)
}

/// Every file the inputs hold: the documents and the files they link.
fn input_files<'a>(files: impl Iterator<Item = (&'a str, &'a [String])>) -> BTreeSet<String> {
    files.flat_map(|(file, attachments)| std::iter::once(file.to_string()).chain(attachments.iter().cloned())).collect()
}

/// The files of the old inputs that the new ones no longer hold, sorted. Names compare lowercase:
/// a page renamed only in case keeps its file.
fn dropped_files(reg: &Registry, new: &[Input]) -> Vec<String> {
    let kept: BTreeSet<String> =
        input_files(new.iter().map(|i| (i.file.as_str(), i.attachments.as_slice()))).iter().map(|f| f.to_lowercase()).collect();
    input_files(reg.inputs.iter().map(|i| (i.file.as_str(), i.attachments.as_slice())))
        .into_iter()
        .filter(|f| !kept.contains(&f.to_lowercase()))
        .collect()
}

fn new_records(inputs: &[NewInput<'_>]) -> Vec<Input> {
    inputs
        .iter()
        .map(|i| Input {
            kind: i.kind.to_string(),
            page: i.page.path.clone(),
            file: i.rel.clone(),
            version: i.page.version.clone(),
            attachments: i.attached.clone(),
        })
        .collect()
}

/// A local attachment name that is one plain file of a kind the wiki holds,
/// and an attachment name that cannot change the route. Both come from wiki text.
fn attachment_ok(local: &str, name: &str) -> bool {
    let lower = local.to_ascii_lowercase();
    plain_folder_name(local)
        && !local.chars().any(char::is_control)
        && ATTACHMENT_TYPES.iter().any(|t| lower.ends_with(t))
        && !name.is_empty()
        && name != "."
        && !name.contains(['/', '\\'])
        && !name.contains("..")
        && !name.chars().any(char::is_control)
        && !local.contains(['*', '?', '"', '<', '>', '|'])
        && local.len() <= MAX_ATTACHMENT_NAME_BYTES
        && name.len() <= MAX_ATTACHMENT_NAME_BYTES
}

struct ViewPage {
    path: String,
    version: Option<String>,
    text: String,
}

struct StageView {
    pages: BTreeMap<String, ViewPage>,
    attached: BTreeMap<String, (String, u32)>,
    notes: Vec<String>,
}

fn stage_view(feature_path: &str, spec: &StageSpec, snap: &Snapshot) -> StageView {
    let links = stage_page_links(feature_path, spec);
    let mut view = StageView { pages: BTreeMap::new(), attached: BTreeMap::new(), notes: Vec::new() };
    let Some(on_wiki) = snap.stage_pages.get(spec.key) else { return view };
    for (file, _) in spec.pages {
        let Some(page) = on_wiki.get(file) else { continue };
        let (text, found) = from_wiki(&page.content, &links);
        view.pages.insert(file.to_string(), ViewPage { path: page.path.clone(), version: page.version.clone(), text });
        for (local, (name, n)) in found {
            if attachment_ok(&local, &name) {
                view.attached.insert(local, (name, n));
            } else {
                view.notes.push(format!("A file attached to the {} was not downloaded: its name is not one Test Case Manager saves", spec.what.to_lowercase()));
            }
        }
    }
    view
}

fn is_regular_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && !super::is_link(&m))
}

/// The work of `sync_stage` up to the writes: what to do with one stage.
fn stage_action(dir: &Path, reg: &Registry, spec: &StageSpec, view: &StageView, prefer: Option<Prefer>) -> String {
    if view.pages.is_empty() {
        return "nothing on the wiki".to_string();
    }
    let st = stage_of(reg, spec);
    let (have_pages, have_files) = stage_files(dir, spec);
    let folder = dir.join(spec.folder);
    let action = if have_pages.is_empty() && have_files.is_empty() {
        "download"
    } else if !st.pages.is_empty() {
        let mine = local_changed(dir, st, spec);
        let theirs = view.pages.keys().collect::<BTreeSet<_>>() != st.pages.keys().collect::<BTreeSet<_>>()
            || view.pages.iter().any(|(f, p)| st.pages.get(f).and_then(|r| r.version.as_ref()) != p.version.as_ref())
            || view.attached.iter().map(|(f, (n, _))| (f, Some(n))).collect::<BTreeMap<_, _>>()
                != st.attachments.iter().map(|(f, r)| (f, r.name.as_ref())).collect::<BTreeMap<_, _>>();
        match (mine, theirs) {
            (true, true) => "conflict",
            (_, true) => "download",
            (true, false) => "keep",
            (false, false) => "in sync",
        }
    } else {
        let same = view.pages.keys().collect::<BTreeSet<_>>() == have_pages.iter().collect::<BTreeSet<_>>()
            && view.pages.iter().all(|(f, p)| file_sha(&folder.join(f)).ok().is_some_and(|s| s == text_sha(&p.text)));
        if same {
            "adopt"
        } else {
            "conflict"
        }
    };
    match (action, prefer) {
        ("conflict", Some(Prefer::Wiki)) => "download",
        ("conflict", Some(Prefer::Local)) => "keep local",
        (a, _) => a,
    }
    .to_string()
}

/// A wiki attachment already saved here is never replaced under the same name, so one on disk is current.
fn already_here(dir: &Path, kind: &str, name: &str, source: &str) -> bool {
    matches!(LinkSource::of(source), LinkSource::Attachment(_)) && join_no_links(dir, &[kind, INPUT_FILES, name]).is_ok_and(|p| is_regular_file(&p))
}

/// What the documents' links need from the wiki: every linked file not already here, once.
fn linked_fetch(dir: &Path, inputs: &[NewInput<'_>]) -> Vec<(String, LinkSource)> {
    let mut queued = BTreeSet::new();
    let mut fetch = Vec::new();
    for i in inputs {
        for link in &i.links {
            let Outcome::File { name, source } = &link.outcome else { continue };
            let key = linked_key(i.kind, name);
            if !already_here(dir, i.kind, name, source) && queued.insert(key.clone()) {
                fetch.push((key, LinkSource::of(source)));
            }
        }
    }
    fetch
}

/// Work out what setup would do; write nothing.
pub fn plan_setup(dir: &Path, reg: &Registry, snap: &Snapshot, prefer: Option<Prefer>) -> Result<SetupPlan, String> {
    let new_path = normalize_path(&snap.feature.path);
    check_same_feature(reg, &snap.feature.path)?;
    if snap.unsorted.is_empty() && !snap.sorted.iter().any(|p| p.folder == "requirement") {
        return Err(NO_REQUIREMENT.to_string());
    }
    let (inputs, mut notes) = plan_inputs(snap);
    if !snap.unsorted.is_empty() {
        notes.push(format!("{} page(s) under the feature page are not sorted yet", snap.unsorted.len()));
    }
    let before: BTreeSet<(&str, Option<&str>, &str)> =
        reg.inputs.iter().map(|i| (i.page.as_str(), i.version.as_deref(), i.kind.as_str())).collect();
    let now: BTreeSet<(&str, Option<&str>, &str)> =
        inputs.iter().map(|i| (i.page.path.as_str(), i.page.version.as_deref(), i.kind)).collect();
    let inputs_changed = !reg.inputs.is_empty() && before != now;
    for old in dropped_files(reg, &new_records(&inputs)) {
        // A name that is safe is removed, and the apply reports that after it worked.
        if input_parts(&old).is_none() {
            notes.push("A recorded document had a name that was not safe and was left alone".to_string());
        }
    }
    let mut actions = BTreeMap::new();
    let mut fetch = Vec::new();
    let linked = linked_fetch(dir, &inputs);
    for spec in STAGES.iter() {
        let view = stage_view(&new_path, spec, snap);
        notes.extend(view.notes.iter().cloned());
        let action = stage_action(dir, reg, spec, &view, prefer);
        if action == "download" || action == "adopt" {
            for (file, (name, _)) in &view.attached {
                if action == "download" || !dir.join(spec.folder).join(file).is_file() {
                    fetch.push((format!("{}/{file}", spec.folder), name.clone()));
                }
            }
        }
        actions.insert(spec.key, action);
    }
    if inputs_changed {
        notes.push("The requirement or solution documents changed since the last setup".to_string());
    }
    Ok(SetupPlan { actions, fetch, linked, notes, inputs_changed })
}

/// One file in the workspace, written atomically: no part of the way is a
/// link, and a folder on the way is made when missing.
fn write_inside(dir: &Path, parts: &[&str], text: &str) -> Result<(), String> {
    write_with(dir, parts, |t| crate::ai_tools::atomic_write(t, text))
}

/// `write_inside` for bytes: a downloaded file is written as it came.
fn write_inside_bytes(dir: &Path, parts: &[&str], bytes: &[u8]) -> Result<(), String> {
    write_with(dir, parts, |t| crate::ai_tools::atomic_write_bytes(t, bytes))
}

fn write_with(dir: &Path, parts: &[&str], write: impl FnOnce(&Path) -> Result<(), String>) -> Result<(), String> {
    let target = join_no_links(dir, parts)?;
    let folder = target.parent().ok_or_else(|| WRITE_FAILED.to_string())?;
    std::fs::create_dir_all(folder).map_err(|e| {
        crate::applog::warn(format!("skills: could not create {}: {e}", folder.display()));
        WRITE_FAILED.to_string()
    })?;
    // The folder was just made: look again, so a link put there in between is not written through.
    let target = join_no_links(dir, parts)?;
    if std::fs::symlink_metadata(&target).is_ok_and(|m| m.is_dir()) {
        return Err("A workspace file is a folder.".to_string());
    }
    write(&target).map_err(|e| {
        crate::applog::warn(format!("skills: could not write the workspace file: {e}"));
        WRITE_FAILED.to_string()
    })
}

/// `status`, with the folder name as the feature and the page path beside it.
pub fn describe(dir: &Path, reg: &mut Registry) -> Value {
    let mut out = status(dir, reg);
    out["feature_page"] = json!(reg.wiki.feature_path);
    out["feature"] = json!(dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
    out
}

/// Do what the plan says. `fetched`: `<stage folder>/<file>` -> the attachment's bytes.
pub fn apply_setup(
    dir: &Path,
    reg: &mut Registry,
    snap: &Snapshot,
    plan: &SetupPlan,
    fetched: &BTreeMap<String, Vec<u8>>,
    too_big: &BTreeSet<String>,
    today: &str,
) -> Result<Value, String> {
    let new_path = normalize_path(&snap.feature.path);
    check_same_feature(reg, &snap.feature.path)?;
    let first = reg.ledger.is_empty();
    let mut notes = plan.notes.clone();
    std::fs::create_dir_all(dir).map_err(|e| {
        crate::applog::warn(format!("skills: could not create {}: {e}", dir.display()));
        "The workspace folder could not be created.".to_string()
    })?;

    if std::fs::symlink_metadata(dir).is_ok_and(|m| super::is_link(&m)) {
        return Err("That feature's folder is a link, which is not followed.".to_string());
    }

    // The places the person gave pages this time are saved with the workspace.
    for (page, kind) in &snap.sorting {
        reg.sorting.insert(page.clone(), kind.clone());
    }
    for line in &snap.sort_lines {
        log(reg, line, today);
    }

    // Documents: the wiki always wins.
    let (mut inputs, _) = plan_inputs(snap);
    for i in inputs.iter_mut() {
        let parts = input_parts(&i.rel).ok_or_else(|| WRITE_FAILED.to_string())?;
        // The linked files first: a link is pointed at a file only once that file is here.
        let mut swaps = BTreeMap::new();
        let mut attached = BTreeSet::new();
        for link in &i.links {
            let Outcome::File { name, source } = &link.outcome else { continue };
            let key = linked_key(i.kind, name);
            let have = match fetched.get(&key) {
                Some(bytes) => {
                    write_inside_bytes(dir, &[i.kind, INPUT_FILES, name.as_str()], bytes)?;
                    true
                }
                None => already_here(dir, i.kind, name, source),
            };
            if have {
                swaps.insert(link.target.clone(), local_link(name));
                attached.insert(key);
            } else if too_big.contains(&key) {
                notes.push(too_big_note(&unquote(&link.target), &i.page.path));
            } else {
                notes.push(missed_note(&unquote(&link.target), &i.page.path));
            }
        }
        i.attached = attached.into_iter().collect();
        write_inside(dir, &parts, &rewrite(&i.page.content, &swaps))?;
    }
    let new_inputs = new_records(&inputs);
    for old in dropped_files(reg, &new_inputs) {
        if let Some(parts) = input_parts(&old) {
            if let Ok(path) = join_no_links(dir, &parts) {
                if is_regular_file(&path) {
                    match std::fs::remove_file(&path) {
                        Ok(()) => notes.push(format!("{old} is no longer needed and was removed")),
                        Err(_) => notes.push(format!("{old} could not be removed")),
                    }
                }
            }
        }
    }
    reg.inputs = new_inputs;

    // Stages.
    for spec in STAGES.iter() {
        let action = plan.actions.get(spec.key).map(String::as_str).unwrap_or("nothing on the wiki");
        let view = stage_view(&new_path, spec, snap);
        apply_stage(dir, reg, spec, action, &view, fetched, &mut notes)?;
    }
    // Once the stages are synced (each attachment found is recorded with its name): the key.
    match take_own_key(reg, feature_key(&new_path, snap.feature.id), today) {
        Some(note) => notes.push(note),
        None if first && reg.wiki.feature_id.is_made() => notes.push(no_id_note(&reg.wiki.feature_id)),
        None => {}
    }
    if plan.inputs_changed {
        for spec in STAGES.iter() {
            let st = stage_of_mut(reg, spec);
            if !st.pages.is_empty() {
                st.stale = Some(STALE_REASON.to_string());
            }
        }
    }

    // Test cases that already carry an ADO id keep it.
    match read_cases(dir) {
        Ok((_, cases)) => {
            for (id, wid) in super::registry::known_ids(reg, &cases) {
                reg.stages.upload.cases.entry(id).or_insert(wid);
            }
        }
        Err(note) => notes.push(note),
    }
    let line = format!("setup: {} from {}", if first { "workspace created" } else { "workspace refreshed" }, reg.wiki.feature_path);
    log(reg, &line, today);
    save(dir, reg)?;
    let mut out = describe(dir, reg);
    let documents: Vec<&str> = reg.inputs.iter().map(|i| i.file.as_str()).collect();
    out["documents"] = json!(documents);
    let linked: Vec<&str> = reg.inputs.iter().flat_map(|i| i.attachments.iter().map(String::as_str)).collect();
    out["attachments"] = json!(linked);
    out["sorted"] = json!(snap.sorted);
    out["unsorted"] = json!(snap.unsorted);
    out["wiki_sync"] = json!(plan.actions);
    out["notes"] = json!(notes);
    let conflicts: Vec<&str> = plan.actions.iter().filter(|(_, a)| *a == "conflict").map(|(k, _)| *k).collect();
    if !conflicts.is_empty() {
        out["conflicts"] = json!(format!(
            "The local files and the wiki both changed for: {}. Nothing was overwritten. Run setup again with prefer set to \"wiki\" or \"local\".",
            conflicts.join(", ")
        ));
    }
    Ok(out)
}

fn apply_stage(
    dir: &Path,
    reg: &mut Registry,
    spec: &StageSpec,
    action: &str,
    view: &StageView,
    fetched: &BTreeMap<String, Vec<u8>>,
    notes: &mut Vec<String>,
) -> Result<(), String> {
    let folder = dir.join(spec.folder);
    if action == "download" {
        for (file, page) in &view.pages {
            write_inside(dir, &[spec.folder, file.as_str()], &page.text)?;
        }
    }
    if action == "download" || action == "adopt" {
        // Only a file that is the wiki's now, or (adopt) already matched, is recorded.
        let mut recorded: BTreeSet<&String> = BTreeSet::new();
        for file in view.attached.keys() {
            if action == "adopt" && folder.join(file).is_file() {
                recorded.insert(file);
                continue;
            }
            let Some(bytes) = fetched.get(&format!("{}/{file}", spec.folder)) else {
                return Err("A file the wiki holds was not downloaded: run setup again.".to_string());
            };
            match String::from_utf8(bytes.clone()) {
                Ok(text) => {
                    write_inside(dir, &[spec.folder, file.as_str()], &text)?;
                    recorded.insert(file);
                }
                Err(_) => notes.push(format!("A file attached to the {} is not text and was not downloaded", spec.what.to_lowercase())),
            }
        }
        let st = stage_of_mut(reg, spec);
        st.pages = view
            .pages
            .iter()
            .map(|(f, p)| {
                let sha = file_sha(&folder.join(f)).ok();
                (f.clone(), PageRec { path: p.path.clone(), version: p.version.clone(), sha })
            })
            .collect();
        st.attachments = view
            .attached
            .iter()
            .filter(|(f, _)| recorded.contains(f) && folder.join(f).is_file())
            .map(|(f, (name, n))| (f.clone(), AttRec { name: Some(name.clone()), n: *n, sha: file_sha(&folder.join(f)).ok() }))
            .collect();
    } else if action == "keep local" {
        // The person chose the local files over a newer wiki: record the wiki's versions, so the
        // next publish updates those pages. The hashes stay, so the stage reads as drafted.
        let st = stage_of_mut(reg, spec);
        for (f, p) in &view.pages {
            let rec = st.pages.entry(f.clone()).or_insert_with(|| PageRec { path: p.path.clone(), version: None, sha: None });
            rec.version = p.version.clone();
        }
        for (f, (name, n)) in &view.attached {
            let rec = st.attachments.entry(f.clone()).or_insert_with(|| AttRec { name: None, n: 0, sha: None });
            rec.name = Some(name.clone());
            rec.n = *n;
        }
    }
    Ok(())
}

/// The folder names a feature may live in: its slug, then the slug with the page id.
pub fn folder_candidates(feature_path: &str, key: &FeatureKey) -> [String; 2] {
    let base = crate::workspace::slug(leaf(feature_path));
    let cut = |s: &str, room: usize| s.chars().take(room).collect::<String>().trim_end_matches('-').to_string();
    let suffix = format!("-{key}");
    [cut(&base, MAX_FOLDER_CHARS), format!("{}{suffix}", cut(&base, MAX_FOLDER_CHARS.saturating_sub(suffix.len())))]
}

/// The folder is this feature's: the plain slug, or the slug and a key suffix that parses as a
/// FeatureKey. The key a folder was named with may have moved since, so the current key is not asked.
pub fn folder_fits(folder: &str, feature_path: &str) -> bool {
    if folder == folder_candidates(feature_path, &FeatureKey::Id(0))[0] {
        return true;
    }
    folder.rsplit_once('-').is_some_and(|(_, suffix)| {
        FeatureKey::parse(suffix).is_some_and(|k| folder_candidates(feature_path, &k)[1] == folder)
    })
}

/// The feature's folder under the work root: its slug, or the slug with the
/// page id when that name is a Windows device name or another feature's.
pub fn pick_folder(work_root: &Path, feature_path: &str, key: &FeatureKey) -> Result<String, String> {
    let candidates = folder_candidates(feature_path, key);
    let mut owner = None;
    for name in candidates.iter().filter(|n| valid_feature(n)) {
        let dir: PathBuf = feature_dir_in(work_root, name)?;
        match load(&dir) {
            Ok(None) => return Ok(name.clone()),
            Ok(Some(r)) if normalize_path(&r.wiki.feature_path) == normalize_path(feature_path) => return Ok(name.clone()),
            Ok(Some(r)) => owner = Some(r.wiki.feature_path),
            Err(_) => owner = Some("another feature".to_string()),
        }
    }
    Err(belongs_to(&owner.unwrap_or_else(|| "another feature".to_string()), feature_path))
}

