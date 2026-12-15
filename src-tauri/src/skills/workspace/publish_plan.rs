//! `cmd_publish` of the published `workspace.py` up to `if not a.yes`: what a
//! publish would upload, worked out from the files on disk and a read of the
//! wiki, with nothing written. The wiki paths come only from the registry's
//! feature path (written by setup, never from a request). Stage folders and
//! files that are links are refused before anything is read to be sent.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{json, Value};

use super::links::{attachment_name, link_targets, page_path, page_url, stage_page_links, to_wiki, unknown_links};
use super::registry::{blocked, LOCAL_ONLY, file_sha, read_cases, refresh, stage_files, stage_of, Registry};
use super::setup::folder_candidates;
use super::stages::{StageSpec, ANALYSIS, STAGES};
use crate::skills::answers::guard::answers_removed;
use super::join_no_links;
use crate::ado::wiki_read::{segment_ok, VersionedPage};
use crate::ado::work_item_brief::WorkItemBrief;
use crate::fs_safe::plain_folder_name;
use crate::skills::local::{read_capped, ReadError};

pub use super::comment::{comment_html, comment_lines};

/// The largest page text, on either side, that is shown as a diff.
pub const DIFF_CAP_BYTES: usize = 256 * 1024;
pub const DIFF_OMITTED: &str = "too large to show the changes";
const MAX_PAGE_BYTES: u64 = 4 * 1024 * 1024;
pub const WIKI_NOT_FOUND: &str = "The wiki for this feature was not found.";

/// What the wiki holds now, read by the caller from the paths of `paths_to_read`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Current {
    /// Page path -> the page, or `None` when the wiki answered "no such page".
    /// Every path of `paths_to_read` must be a key.
    pub pages: BTreeMap<String, Option<VersionedPage>>,
    /// Whether the stage's parent page exists. Meaningful only when `wiki_exists`.
    pub parent_exists: bool,
    /// Whether the wiki itself exists. A missing wiki or project answers 404 to
    /// a page read just as a missing page does, so a reader must confirm the
    /// wiki separately (read its root); false refuses the plan.
    pub wiki_exists: bool,
    /// The task to comment on, when one was asked for.
    pub task: Option<WorkItemBrief>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagePlan {
    /// `<stage folder>/<file>`
    pub file: String,
    pub path: String,
    /// The version read, for the write's `If-Match`.
    pub version: Option<String>,
    /// `create`, `update` or `unchanged`.
    pub action: &'static str,
    /// What would be sent (line endings as `\n`).
    pub new_text: String,
    /// The wiki's current text (line endings as `\n`) of an `update` page.
    pub old_text: Option<String>,
    /// Why `old_text` is missing for an `update` page.
    pub diff_omitted: Option<&'static str>,
    /// `Q<n>` labels of answers on the wiki that this page would remove.
    pub answers_removed: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishPlan {
    pub stage: &'static str,
    /// Attachment file -> its name on the wiki.
    pub names: BTreeMap<String, String>,
    /// (attachment file, version number) to upload.
    pub uploads: Vec<(String, u32)>,
    pub pages: Vec<PagePlan>,
    /// (the parent page's path, whether it exists)
    pub parent: (String, bool),
    /// Attachments no page shows: linked in the first page's footer.
    pub data_files: Vec<String>,
    /// Relative links that point at no file of the stage.
    pub loose: Vec<String>,
    /// (task id, comment lines as (text, html))
    pub comment: Option<(i32, Vec<(String, String)>)>,
    /// The task the comment goes to (for showing its title and type).
    pub task: Option<WorkItemBrief>,
    /// False exactly when every page is `unchanged` and every attachment is kept.
    pub changed: bool,
}

struct Prep {
    pages: Vec<String>,
    files: Vec<String>,
}

fn lf(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// A stage's pages and attachments, after refusing a folder or file that is a
/// link and a file name that is not one plain name.
fn checked_files(dir: &Path, spec: &StageSpec) -> Result<(Vec<String>, Vec<String>), String> {
    join_no_links(dir, &[spec.folder])?;
    let (pages, files) = stage_files(dir, spec);
    for f in pages.iter().chain(files.iter()) {
        if !plain_folder_name(f) {
            return Err("A file in the workspace has a name that cannot be published.".to_string());
        }
        join_no_links(dir, &[spec.folder, f])?;
    }
    Ok((pages, files))
}

/// The registry's wiki, as far as a path can be built from it. The record
/// sits in a folder the assistant writes to, so it is bound to its folder: the
/// folder must be the one setup picks for this feature page.
fn check_wiki(dir: &Path, reg: &Registry) -> Result<(), String> {
    let w = &reg.wiki;
    let route_ok = |s: &str| segment_ok(s) && !s.contains("..");
    let segments_ok = w.feature_path.strip_prefix('/').is_some_and(|rest| {
        !rest.is_empty() && rest.split('/').all(|s| !s.is_empty() && s != "." && s != "..")
    }) && !w.feature_path.contains('\\');
    let org_ok = w.organization.trim().starts_with("https://") || !w.organization.contains("://");
    if !(route_ok(&w.project) && route_ok(&w.wiki) && segments_ok && org_ok) {
        return Err("The workspace record names a wiki Test Case Manager cannot use: run skill_setup again.".to_string());
    }
    let folder = dir.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if !folder_candidates(&w.feature_path, &w.feature_id).iter().any(|c| c == folder) {
        return Err("This workspace does not match its feature page: run skill_setup again.".to_string());
    }
    Ok(())
}

/// The checks that come before any read of the wiki: links, the wiki block,
/// the order of the stages and that there is a page to publish.
fn prepare(dir: &Path, reg: &Registry, spec: &StageSpec) -> Result<Prep, String> {
    if reg.local_only {
        return Err(format!("Cannot publish the {}: {LOCAL_ONLY}", spec.what.to_lowercase()));
    }
    // Every stage folder first: the states below hash the files in them.
    let mut mine = None;
    for s in STAGES.iter() {
        let found = checked_files(dir, s)?;
        if s.key == spec.key {
            mine = Some(found);
        }
    }
    let (pages, files) = match mine {
        Some(found) => found,
        None => checked_files(dir, spec)?,
    };
    check_wiki(dir, reg)?;
    // A cases file that is not valid JSON stops either stage, as it does in the published script.
    read_cases(dir)?;
    let mut fresh = reg.clone();
    refresh(dir, &mut fresh);
    if let Some(why) = blocked(&fresh).get(spec.key) {
        return Err(format!("Cannot publish the {}: {why}", spec.what.to_lowercase()));
    }
    if pages.is_empty() {
        return Err(format!("Nothing to publish: {} holds no page", spec.folder));
    }
    Ok(Prep { pages, files })
}

fn title_of(spec: &StageSpec, file: &str) -> &'static str {
    spec.pages.iter().find(|(f, _)| *f == file).map_or("", |(_, t)| t)
}

/// The wiki path of a stage's parent page, from the registry's feature path.
pub fn parent_path(reg: &Registry, spec: &StageSpec) -> String {
    page_path(&reg.wiki.feature_path, spec.parent, None)
}

/// The pages `Current.pages` must hold: one path per page file on disk, in page
/// order. The parent page (`parent_path`) is read without its text.
pub fn paths_to_read(dir: &Path, reg: &Registry, stage: &StageSpec) -> Result<Vec<String>, String> {
    let prep = prepare(dir, reg, stage)?;
    Ok(prep.pages.iter().map(|f| page_path(&reg.wiki.feature_path, stage.parent, Some(title_of(stage, f)))).collect())
}

fn read_text(path: &Path) -> Result<String, String> {
    match read_capped(path, MAX_PAGE_BYTES) {
        Ok(Some(t)) => Ok(lf(&t)),
        Ok(None) => Err("A workspace page could not be read.".to_string()),
        Err(ReadError::TooLarge) => Err("A workspace page is too big to publish.".to_string()),
        Err(ReadError::NotText) => Err("A workspace page is not text.".to_string()),
        Err(ReadError::Io) => Err("A workspace page could not be read.".to_string()),
    }
}

/// What a publish of `stage` would do. Writes nothing.
pub fn plan_publish(dir: &Path, reg: &Registry, stage: &StageSpec, cur: &Current) -> Result<PublishPlan, String> {
    let Prep { pages, files } = prepare(dir, reg, stage)?;
    if !cur.wiki_exists {
        return Err(WIKI_NOT_FOUND.to_string());
    }
    let st = stage_of(reg, stage);
    let folder = dir.join(stage.folder);
    let feature_path = reg.wiki.feature_path.as_str();

    // Attachments: a file whose bytes are as last published keeps its name.
    let mut names = BTreeMap::new();
    let mut uploads = Vec::new();
    for f in &files {
        let sha = file_sha(&folder.join(f))?;
        let kept = st
            .attachments
            .get(f)
            .filter(|rec| rec.sha.as_deref() == Some(sha.as_str()))
            .and_then(|rec| rec.name.as_deref())
            .filter(|name| plain_folder_name(name));
        match kept {
            Some(name) => {
                names.insert(f.clone(), name.to_string());
            }
            None => {
                let n = st.attachments.get(f).map_or(0, |rec| rec.n).saturating_add(1);
                names.insert(f.clone(), attachment_name(&reg.wiki.feature_id, f, n));
                uploads.push((f.clone(), n));
            }
        }
    }

    let links: BTreeMap<String, String> =
        stage_page_links(feature_path, stage).into_iter().filter(|(f, _)| pages.contains(f)).collect();
    let mut texts = BTreeMap::new();
    for f in &pages {
        texts.insert(f.clone(), read_text(&folder.join(f))?);
    }
    let mut shown = BTreeSet::new();
    for t in texts.values() {
        shown.extend(link_targets(t).into_iter().filter(|x| names.contains_key(x)));
    }
    let data_files: Vec<String> = files.iter().filter(|f| !shown.contains(*f)).cloned().collect();
    let known: BTreeSet<String> = links.keys().chain(names.keys()).cloned().collect();
    let loose: Vec<String> =
        texts.values().flat_map(|t| unknown_links(t, &known)).collect::<BTreeSet<_>>().into_iter().collect();

    // Pages: each was read just before, so nothing newer on the wiki is overwritten.
    let mut plans = Vec::new();
    for f in &pages {
        let path = page_path(feature_path, stage.parent, Some(title_of(stage, f)));
        let current = cur
            .pages
            .get(&path)
            .ok_or_else(|| "A wiki page was not read before planning: try again.".to_string())?;
        if let Some(page) = current {
            if st.pages.get(f).is_none_or(|rec| rec.version != page.version) {
                return Err(format!("{path} changed on the wiki since it was read: run skill_setup first"));
            }
        }
        let new_text = to_wiki(&texts[f], &links, &names, if f == &pages[0] { &data_files } else { &[] });
        let answers_removed = match current {
            Some(page) if stage.key == ANALYSIS.key && f == ANALYSIS.pages[1].0 => {
                answers_removed(&lf(&page.content), &new_text)
            }
            _ => Vec::new(),
        };
        let (action, old_text, diff_omitted) = match current {
            None => ("create", None, None),
            Some(page) => {
                let old = lf(&page.content);
                if old == new_text && uploads.is_empty() {
                    ("unchanged", None, None)
                } else if old.len() > DIFF_CAP_BYTES || new_text.len() > DIFF_CAP_BYTES {
                    ("update", None, Some(DIFF_OMITTED))
                } else {
                    ("update", Some(old), None)
                }
            }
        };
        plans.push(PagePlan {
            file: format!("{}/{f}", stage.folder),
            path,
            version: current.as_ref().and_then(|p| p.version.clone()),
            action,
            new_text,
            old_text,
            diff_omitted,
            answers_removed,
        });
    }

    let urls: Vec<(String, String)> = plans
        .iter()
        .zip(&pages)
        .map(|(p, f)| (title_of(stage, f).to_string(), page_url(&reg.wiki, &p.path)))
        .collect();
    let comment = cur.task.as_ref().map(|t| (t.id, comment_lines(dir, stage, &urls)));
    let changed = !uploads.is_empty() || plans.iter().any(|p| p.action != "unchanged");
    Ok(PublishPlan {
        stage: stage.key,
        names,
        uploads,
        pages: plans,
        parent: (parent_path(reg, stage), cur.parent_exists),
        data_files,
        loose,
        comment,
        task: cur.task.clone(),
        changed,
    })
}

/// The dry-run answer of the published script, plus the texts for showing the changes.
pub fn dry_run_json(p: &PublishPlan) -> Value {
    let folder = STAGES.iter().find(|s| s.key == p.stage).map_or("", |s| s.folder);
    let attachments: Vec<Value> = p
        .names
        .iter()
        .map(|(f, name)| {
            let upload = p.uploads.iter().find(|(u, _)| u == f);
            json!({
                "file": format!("{folder}/{f}"),
                "name": name,
                "action": if upload.is_some() { "upload" } else { "keep" },
                "n": upload.map(|(_, n)| *n),
            })
        })
        .collect();
    let pages: Vec<Value> = p
        .pages
        .iter()
        .map(|pg| {
            let withheld = pg.new_text.len() > DIFF_CAP_BYTES;
            json!({
                "file": pg.file,
                "path": pg.path,
                "action": pg.action,
                "new_text": (!withheld).then_some(&pg.new_text),
                "old_text": pg.old_text,
                "diff_omitted": pg.diff_omitted.or(withheld.then_some(DIFF_OMITTED)),
                "answers_removed": pg.answers_removed,
            })
        })
        .collect();
    let comment = match (&p.comment, &p.task) {
        (Some((id, lines)), task) => json!({
            "task": id,
            "title": task.as_ref().map(|t| t.title.as_str()),
            "type": task.as_ref().map(|t| t.work_item_type.as_str()),
            "text": lines.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>().join("\n"),
        }),
        _ => Value::Null,
    };
    json!({
        "dry_run": true,
        "stage": p.stage,
        "parent_page": { "path": p.parent.0, "action": if p.parent.1 { "exists" } else { "create" } },
        "attachments": attachments,
        "pages": pages,
        "links_left_as_they_are": p.loose,
        "comment": comment,
        "changed": p.changed,
    })
}
