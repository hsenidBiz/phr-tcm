//! Areas (once "module paths"): how an unattended run gets from the
//! application's home page to the screen a case starts on, and the
//! per-project switch that says whether scripts may open pages by address.
//! A script that names an `area` goes there; one that names none goes to
//! the area named like its test case's Module.
//!
//! One file per project, beside the sign-in recipe:
//! `<autorun root>/projects/<slug>.nav.json`. It is kept on this machine
//! only and never sent to Azure DevOps. A project with no file, or with an
//! empty `modules` list, runs exactly as it did before module paths
//! existed.

use super::accounts::Account;
use super::recipe::{origin_of, project_slug, RecipeStep, SignInRecipe};
use super::timing::QUICK_TRY_MS;
use super::CaseScript;
use crate::browser::actions::{execute_in, failed_by, Action, ActionOutcome, Policy};
use crate::browser::cdp::Driver;
use crate::browser::expect::{expect, Check};
use crate::browser::locator::{resolve, LocatorStep, Target};
use crate::browser::page;
use crate::browser::timing::Timing;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

fn yes() -> bool {
    true
}

/// One area's recorded way in from the home page. An area is a named place
/// inside a test-case Module (PMS has Cycle Setup, Manage Cycle...); a
/// module can have any number of them.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ModulePath {
    /// The area's name, unique per project ignoring case: what a script's
    /// `area` names. Empty in a file written before areas existed; loading
    /// it gives the area its module's name, so a case with no `area` still
    /// goes where it went.
    #[serde(default)]
    pub area: String,
    /// The test-case Module the area belongs to, for grouping. An area
    /// named like a case's Module - or a module's only area, when none is -
    /// is where a script with no `area` goes.
    pub module: String,
    /// In order, the locators a run clicks: the same `Target` every script
    /// click uses.
    pub clicks: Vec<Target>,
    /// The path part of the address the recording ended on, with no query
    /// or fragment: `/hr/leave/apply`.
    pub arrived: String,
    /// When it was recorded, UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    pub recorded: String,
    /// The path part of the page the recording's first click was made on.
    /// A trip that starts right after a sign-in which left the browser
    /// there clicks straight on, instead of going home through a reload.
    /// Empty for a path recorded before this was kept: it goes home as it
    /// always did.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub start: String,
    /// Who made the area. Absent in a file written before this was kept:
    /// such an area is a person's, and a mapping run never changes it.
    #[serde(default)]
    pub made_by: MadeBy,
    /// Set when an assistant repaired the area's menu path (`save_autorun_area`
    /// with `repair`): the path it replaced and why. Only the latest repair is
    /// kept. A person's re-record writes a fresh area without it, and Put old
    /// path back restores the path it holds and clears it. Absent in a file
    /// written before repairs existed, and in every area never repaired.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repaired_by_assistant: Option<AssistantRepair>,
    /// The menu preferences in force when the area was recorded (the
    /// recipe's `menu_preferences`, by name). After a sign-in the app sets
    /// the account's to these, where they differ, before walking the path.
    /// Absent in a file written before this was kept, and where the
    /// project's recipe names none.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub preferences: std::collections::BTreeMap<String, bool>,
    /// The application's mode (by the recipe's `modes` name) the area was
    /// recorded in: every trip to it switches the account to that mode
    /// first. Absent in a file written before this was kept, and where the
    /// project's recipe names no modes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// Other ways in from the home page, one per menu shape the area has
    /// (half of an environment's accounts see the other shape). A walk tries
    /// the primary path above first and these in order only when the
    /// primary meets a click it never found. Absent in a file written
    /// before variants existed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<PathVariant>,
}

/// One more menu path to an area (`ModulePath::variants`): the clicks from
/// the home page and where they end.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PathVariant {
    pub clicks: Vec<Target>,
    /// The path part of the address the clicks end on.
    pub arrived: String,
}

/// An assistant's repair of an area's path: what the area held before, so
/// the person can put it back, the assistant's one-line reason, and when.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AssistantRepair {
    pub previous_clicks: Vec<Target>,
    /// Where the previous clicks arrived, and the page they began on: put
    /// back with them, since a moved menu can move the screen's address too.
    #[serde(default)]
    pub previous_arrived: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub previous_start: String,
    pub reason: String,
    /// When, UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    pub at: String,
}

/// Who made an area: a person (recorded in Areas, or saved by an ordinary
/// discovery the person asked for), or a mapping run walking the menus. A
/// mapping run adds areas and updates only its own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MadeBy {
    #[default]
    Person,
    Mapping,
}

impl ModulePath {
    /// The area's name, trimmed: its own, or - for a path that has none
    /// yet - its module's.
    pub fn name(&self) -> &str {
        match self.area.trim() {
            "" => self.module.trim(),
            a => a,
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NavFile {
    /// Whether a script may open a page by address. Absent means yes, so a
    /// project changes nothing until someone turns it off.
    #[serde(default = "yes")]
    pub direct_urls: bool,
    #[serde(default)]
    pub modules: Vec<ModulePath>,
    /// The project's own save words, beside the built-in ones
    /// (`browser::save_guard`): a no-save script's browser stops a writing
    /// request whose path holds any of them. Kept trimmed and lowercased.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub save_words: Vec<String>,
    /// The records the project's tests must never edit or delete (its
    /// protected baseline). Handed to the Playwright repo on export.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub protected: Vec<ProtectedRecord>,
}

impl Default for NavFile {
    fn default() -> Self {
        NavFile { direct_urls: true, modules: vec![], save_words: vec![], protected: vec![] }
    }
}

/// One record of the protected baseline: what it is, and its name.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct ProtectedRecord {
    pub kind: ProtectedKind,
    pub name: String,
}

/// What a protected record is. The order here is the order the repo's
/// baseline doc lists them in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ProtectedKind {
    GoalGroup,
    RatingMethod,
    ProficiencyScale,
    CompetencyGroup,
    Cycle,
    Other,
}

impl ProtectedKind {
    /// The kind as the baseline doc's section heading says it.
    pub fn label(self) -> &'static str {
        match self {
            ProtectedKind::GoalGroup => "Goal group",
            ProtectedKind::RatingMethod => "Rating method",
            ProtectedKind::ProficiencyScale => "Proficiency scale",
            ProtectedKind::CompetencyGroup => "Competency group",
            ProtectedKind::Cycle => "Cycle",
            ProtectedKind::Other => "Other",
        }
    }
}

/// A protected list as it is kept: names trimmed, blank names dropped, and
/// a second record of the same kind and name (ignoring case) dropped.
pub fn tidy_protected(records: &[ProtectedRecord]) -> Vec<ProtectedRecord> {
    let mut out: Vec<ProtectedRecord> = Vec::new();
    for r in records {
        let name = r.name.trim();
        if name.is_empty() || out.iter().any(|o| o.kind == r.kind && o.name.to_lowercase() == name.to_lowercase()) {
            continue;
        }
        out.push(ProtectedRecord { kind: r.kind, name: name.to_string() });
    }
    out
}

/// A recorded area as the Areas dialog shows it. Every click is already in
/// words (`link "Leave"`), so the webview never keeps a second copy of how
/// a locator reads.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct ModuleView {
    pub area: String,
    pub module: String,
    pub clicks: Vec<String>,
    pub arrived: String,
    pub recorded: String,
    /// The note an assistant's repair left, until the person puts the old
    /// path back or records the area again.
    pub repaired_by_assistant: Option<RepairNote>,
}

/// An assistant's repair as the Areas dialog shows it: why, and when. The
/// old path itself stays in the file for Put old path back.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct RepairNote {
    pub reason: String,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct NavView {
    pub direct_urls: bool,
    pub modules: Vec<ModuleView>,
    /// The project's own save words, which the Setup tab can remove.
    pub save_words: Vec<String>,
    /// The built-in ones, shown beside them and never removable.
    pub built_in_save_words: Vec<String>,
    /// The protected baseline (Setup, Protected records).
    pub protected: Vec<ProtectedRecord>,
}

pub fn view(nav: &NavFile) -> NavView {
    NavView {
        direct_urls: nav.direct_urls,
        modules: nav
            .modules
            .iter()
            .map(|m| ModuleView {
                area: m.name().to_string(),
                module: m.module.clone(),
                clicks: m.clicks.iter().map(Target::describe).collect(),
                arrived: m.arrived.clone(),
                recorded: m.recorded.clone(),
                repaired_by_assistant: m
                    .repaired_by_assistant
                    .as_ref()
                    .map(|r| RepairNote { reason: r.reason.clone(), at: r.at.clone() }),
            })
            .collect(),
        save_words: nav.save_words.clone(),
        protected: nav.protected.clone(),
        built_in_save_words: crate::browser::save_guard::SAVE_WORDS
            .iter()
            .chain(crate::browser::save_guard::WORD_SAVES.iter())
            .map(|w| w.to_string())
            .collect(),
    }
}

/// Why a case in a project WITH paths is not run (design §5).
pub const NO_MODULE: &str = "This case has no Module - set one in Azure DevOps, or record a path for it.";
pub const NO_ACCOUNT: &str = "Choose an account when starting the run, or set Runs as on the script.";
const NO_PATH_START: &str = "No menu path recorded for module \"";
const UNRECORDED_AREA_START: &str = "the area \"";

pub fn no_path(module: &str) -> String {
    format!("{NO_PATH_START}{}\" - record one in Auto Test, Areas.", module.trim())
}

/// Why a case with no `area` is not run when its module has several areas
/// and none is named like it: there is no telling which one it means.
pub fn no_default_area(module: &str, areas: &[&str]) -> String {
    let names = areas.iter().map(|a| format!("\"{a}\"")).collect::<Vec<_>>().join(", ");
    format!(
        "{NO_PATH_START}{}\" by its own name - its areas are {names}: set the script's area to one of them, \
         or record an area named \"{}\" in Auto Test, Areas.",
        module.trim(),
        module.trim()
    )
}

/// Why a case whose script names an area the project has not recorded is
/// not run, and the start of why such a script is not saved (spec §9).
pub fn unrecorded_area(area: &str) -> String {
    format!("{UNRECORDED_AREA_START}{}\" is not recorded - record it in Auto Test, Areas", area.trim())
}

/// How two module (or area) names are compared: trimmed, case ignored.
pub fn module_key(module: &str) -> String {
    // Every run of whitespace is one space - a non-breaking or other
    // Unicode space a page or a paste brought in included
    // (`char::is_whitespace`).
    module.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

pub fn nav_path(root: &Path, org: &str, project: &str) -> PathBuf {
    root.join("projects").join(format!("{}.nav.json", project_slug(org, project)))
}

pub fn load_nav(root: &Path, org: &str, project: &str) -> Result<NavFile, String> {
    load_nav_counted(root, org, project).map(|(nav, _)| nav)
}

/// `load_nav`, with how many areas of the file it left out (`as_areas`):
/// writing what it answers would take those out of the file.
pub(super) fn load_nav_counted(root: &Path, org: &str, project: &str) -> Result<(NavFile, usize), String> {
    match std::fs::read_to_string(nav_path(root, org, project)) {
        Ok(s) => {
            let s = s.strip_prefix('\u{feff}').unwrap_or(&s);
            let nav: NavFile =
                serde_json::from_str(s).map_err(|e| format!("the areas file is not readable: {e}"))?;
            let written = nav.modules.len();
            let nav = as_areas(nav, org, project, &nav_path(root, org, project));
            let dropped = written - nav.modules.len();
            Ok((nav, dropped))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((NavFile::default(), 0)),
        Err(e) => Err(e.to_string()),
    }
}

/// A file as areas: each path without an area name takes its module's
/// (a file written before areas existed), and of two whose names differ
/// only in case the first is kept and the other logged and left out - an
/// old file could hold "Leave" and "LEAVE" as two modules, and two areas
/// one name apart only in case would make a script's `area` ambiguous.
/// The file is read on every run, check and save, so what was left out is
/// logged once per file per process, not once per read.
fn as_areas(mut nav: NavFile, org: &str, project: &str, file: &Path) -> NavFile {
    let mut kept: Vec<ModulePath> = Vec::with_capacity(nav.modules.len());
    let mut dropped: Vec<String> = Vec::new();
    for mut m in std::mem::take(&mut nav.modules) {
        m.area = m.name().to_string();
        let key = module_key(&m.area);
        match kept.iter().find(|k| !key.is_empty() && module_key(&k.area) == key) {
            Some(first) => dropped.push(format!(
                "Auto Test areas for {org} / {project}: \"{}\" differs from \"{}\" only in case - kept the first, left this one out",
                m.area, first.area
            )),
            None => kept.push(m),
        }
    }
    if !dropped.is_empty() && first_warning_for(file) {
        for line in dropped {
            crate::applog::warn(line);
        }
    }
    nav.modules = kept;
    nav
}

/// True the first time it is asked about this file in this process.
fn first_warning_for(file: &Path) -> bool {
    static WARNED: std::sync::Mutex<Option<HashSet<PathBuf>>> = std::sync::Mutex::new(None);
    let mut warned = WARNED.lock().unwrap_or_else(|e| e.into_inner());
    warned.get_or_insert_with(HashSet::new).insert(file.to_path_buf())
}

pub fn validate(nav: &NavFile) -> Result<(), String> {
    let mut seen = HashSet::new();
    for m in &nav.modules {
        if m.module.trim().is_empty() {
            return Err("an area needs the name of the module it belongs to".to_string());
        }
        let name = m.name();
        if !seen.insert(module_key(name)) {
            return Err(format!("area \"{name}\" has two paths - keep one"));
        }
        if m.clicks.is_empty() {
            return Err(format!("area \"{name}\" has no clicks - record it again"));
        }
        for (i, click) in m.clicks.iter().enumerate() {
            click.validate().map_err(|e| format!("area \"{name}\", click {}: {e}", i + 1))?;
        }
        if !m.arrived.starts_with('/') {
            return Err(format!("area \"{name}\": where it ends must be an address path such as /hr/leave/apply"));
        }
        for (n, v) in m.variants.iter().enumerate() {
            let which = n + 2;
            if v.clicks.is_empty() {
                return Err(format!("area \"{name}\", menu path {which} has no clicks"));
            }
            for (i, click) in v.clicks.iter().enumerate() {
                click.validate().map_err(|e| format!("area \"{name}\", menu path {which}, click {}: {e}", i + 1))?;
            }
            if !v.arrived.starts_with('/') {
                return Err(format!("area \"{name}\", menu path {which}: where it ends must be an address path such as /hr/leave/apply"));
            }
        }
    }
    Ok(())
}

/// Replaces the whole file. Validated first, then written to a temporary
/// file and renamed, so a reader never sees half a file and a refused save
/// leaves the earlier one exactly as it was.
pub fn save_nav(root: &Path, org: &str, project: &str, nav: &NavFile) -> Result<(), String> {
    write_nav(root, org, project, nav)?;
    announce_areas(root);
    Ok(())
}

/// Tell the window the areas changed. A caller that holds `nav_lock` while it
/// writes (`write_nav`) releases it first, then calls this.
pub(crate) fn announce_areas(root: &Path) {
    super::data_changed::notify(root, crate::events::AutorunDataKind::Areas);
}

/// `save_nav` without the announcement, for a caller that holds `nav_lock`:
/// a listener must never run under a store lock.
pub(crate) fn write_nav(root: &Path, org: &str, project: &str, nav: &NavFile) -> Result<(), String> {
    validate(nav)?;
    if org.trim().is_empty() || project.trim().is_empty() {
        return Err("pick an organization and a project first".to_string());
    }
    let path = nav_path(root, org, project);
    crate::autorun::roots::create_dir_all(root, path.parent().expect("projects folder")).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(nav).map_err(|e| e.to_string())?;
    crate::autorun::roots::write_file(root, &path, &json)?;
    Ok(())
}

/// The area of this name, trimmed and ignoring case.
pub fn find_area<'a>(nav: &'a NavFile, area: &str) -> Option<&'a ModulePath> {
    let key = module_key(area);
    if key.is_empty() {
        return None;
    }
    nav.modules.iter().find(|m| module_key(m.name()) == key)
}

/// Where a case with no `area` goes: the area named like `module`, or -
/// when nothing is named like it - the module's only area. Recording one
/// area under a module and naming it for its screen ("Manage Cycle" under
/// Performance) is the obvious first thing to do, and every script that
/// names no area should still find it (2026-10-01).
pub fn find_path<'a>(nav: &'a NavFile, module: &str) -> Option<&'a ModulePath> {
    find_area(nav, module).or_else(|| match areas_of(nav, module).as_slice() {
        [only] => Some(*only),
        _ => None,
    })
}

/// Every area recorded under `module`, in the file's order.
fn areas_of<'a>(nav: &'a NavFile, module: &str) -> Vec<&'a ModulePath> {
    let key = module_key(module);
    if key.is_empty() {
        return vec![];
    }
    nav.modules.iter().filter(|m| module_key(&m.module) == key).collect()
}

/// Whether `area` may be recorded under `module`: refused when another
/// module already holds an area of that name (names are unique per
/// project, ignoring case). The same name under the same module is a
/// Re-record and is fine. Asked before a recording opens a browser, and
/// again when the path is saved.
pub fn check_area_free(nav: &NavFile, area: &str, module: &str) -> Result<(), String> {
    match find_area(nav, area) {
        Some(slot) if module_key(&slot.module) != module_key(module) => Err(format!(
            "an area named \"{}\" is already recorded under {} - choose another name",
            slot.name(),
            slot.module.trim()
        )),
        _ => Ok(()),
    }
}

/// A re-recorded area whose menu preferences or mode could not be read keeps
/// what the area already saved had: a read that failed never drops recorded
/// values. Nothing is changed when the project has no such area yet.
pub fn keep_recorded_values(root: &Path, org: &str, project: &str, path: &mut ModulePath) {
    let Ok(nav) = load_nav(root, org, project) else { return };
    let Some(old) = find_area(&nav, path.name()) else { return };
    if path.preferences.is_empty() {
        path.preferences = old.preferences.clone();
    }
    if path.mode.is_none() {
        path.mode = old.mode.clone();
    }
    // Other menu shapes' paths do not depend on the path re-recorded: they
    // stay, except one the new primary path now equals.
    path.variants = old
        .variants
        .iter()
        .filter(|v| !(v.clicks == path.clicks && v.arrived == path.arrived))
        .cloned()
        .collect();
}

/// Add an area, or replace the one already recorded under the same name
/// and module, in any case (Re-record). A new area whose name is taken by
/// one under ANOTHER module is refused: names are unique per project. An
/// area with no name is named after its module. Both are stored trimmed.
pub fn put_path(root: &Path, org: &str, project: &str, path: ModulePath) -> Result<NavFile, String> {
    put_path_if(root, org, project, path, AreaExpect::Any)
}

/// What a save expects the areas file to hold under the area's name when it
/// is written (`put_path_if`).
#[derive(Debug, Clone, Copy)]
pub enum AreaExpect<'a> {
    /// No area of that name: a save that began with none.
    New,
    /// The area as the save read it before its browser trips.
    Was(&'a ModulePath),
    /// Whatever is there: add the area or replace the one of that name.
    Any,
}

/// Said when an area changed (its clicks, where they arrive, or its module)
/// between a save reading it and writing it.
pub fn area_changed(name: &str) -> String {
    format!("area {name} changed while it was being saved - nothing was saved; look at it again")
}

/// Said when a save that began with no area of its name finds one at the
/// write.
pub fn area_taken_meanwhile(name: &str) -> String {
    format!("area {name} was saved by another call while this one was being saved - nothing was saved; look at it again")
}

/// Held around every load-change-save of the areas file, by the public
/// writers only (never by `load_nav` or `save_nav`, never taken again while
/// held, never across an await): two assistants saving areas at once would
/// each read the same file, and the later write would drop the earlier
/// area. It is coordination, not a cache.
pub fn nav_lock() -> std::sync::MutexGuard<'static, ()> {
    static L: std::sync::Mutex<()> = std::sync::Mutex::new(());
    L.lock().unwrap_or_else(|e| e.into_inner())
}

/// `put_path`, but only if the file still holds what `expect` says, checked
/// in the same hold of `nav_lock` as the write. `New` is refused
/// (`area_taken_meanwhile`) when an area of that name exists now; `Was(e)`
/// is refused (`area_changed`) unless an area of that name exists with e's
/// clicks, where they arrive, module, who made it and when it was recorded
/// (so a re-record with the same clicks is caught too); `Any` is `put_path`.
pub fn put_path_if(
    root: &Path,
    org: &str,
    project: &str,
    mut path: ModulePath,
    expect: AreaExpect<'_>,
) -> Result<NavFile, String> {
    path.module = path.module.trim().to_string();
    path.area = path.name().to_string();
    let one_writer = nav_lock();
    let mut nav = load_nav(root, org, project)?;
    let key = module_key(&path.area);
    let now = nav.modules.iter().find(|m| module_key(m.name()) == key);
    match (expect, now) {
        (AreaExpect::New, Some(_)) => return Err(area_taken_meanwhile(&path.area)),
        (AreaExpect::Was(was), Some(now))
            if now.clicks != was.clicks
                || now.arrived != was.arrived
                || module_key(&now.module) != module_key(&was.module)
                || now.made_by != was.made_by
                || now.recorded != was.recorded =>
        {
            return Err(area_changed(&path.area));
        }
        (AreaExpect::Was(_), None) => return Err(area_changed(&path.area)),
        _ => {}
    }
    check_area_free(&nav, &path.area, &path.module)?;
    match nav.modules.iter_mut().find(|m| module_key(m.name()) == key) {
        Some(slot) => *slot = path,
        None => nav.modules.push(path),
    }
    write_nav(root, org, project, &nav)?;
    drop(one_writer);
    announce_areas(root);
    Ok(nav)
}

/// Remove the area of this name, ignoring case. The module's other areas
/// stay.
pub fn remove_path(root: &Path, org: &str, project: &str, area: &str) -> Result<NavFile, String> {
    let one_writer = nav_lock();
    let mut nav = load_nav(root, org, project)?;
    let key = module_key(area);
    nav.modules.retain(|m| module_key(m.name()) != key);
    write_nav(root, org, project, &nav)?;
    drop(one_writer);
    announce_areas(root);
    Ok(nav)
}

/// Replace the project's own save words. Each is checked
/// (`save_guard::check_words`) before the file is touched, so a refused
/// list leaves the words already saved exactly as they were.
pub fn set_save_words(root: &Path, org: &str, project: &str, words: &[String]) -> Result<NavFile, String> {
    let words = crate::browser::save_guard::check_words(words)?;
    let one_writer = nav_lock();
    let mut nav = load_nav(root, org, project)?;
    nav.save_words = words;
    write_nav(root, org, project, &nav)?;
    drop(one_writer);
    announce_areas(root);
    Ok(nav)
}

/// Replace the project's protected baseline, tidied (`tidy_protected`).
pub fn set_protected(root: &Path, org: &str, project: &str, records: &[ProtectedRecord]) -> Result<NavFile, String> {
    let one_writer = nav_lock();
    let mut nav = load_nav(root, org, project)?;
    nav.protected = tidy_protected(records);
    write_nav(root, org, project, &nav)?;
    drop(one_writer);
    announce_areas(root);
    Ok(nav)
}

pub fn set_direct_urls(root: &Path, org: &str, project: &str, allowed: bool) -> Result<NavFile, String> {
    let one_writer = nav_lock();
    let mut nav = load_nav(root, org, project)?;
    nav.direct_urls = allowed;
    write_nav(root, org, project, &nav)?;
    drop(one_writer);
    announce_areas(root);
    Ok(nav)
}

/// Where a case should be taken after sign-in, or why it cannot run.
///
/// A script that names an `area` goes there, and a name the project has
/// not recorded refuses the case - even in a project with no areas at all.
/// With no `area` (or a blank one) it is exactly as before areas existed:
/// `Ok(None)` when the project has no paths, and the case runs as it always
/// has; otherwise the area named like the case's `module`, or its only
/// area when none is (`find_path`), checked in the
/// design's order - the Module, then a path for it. Either way an
/// `account` must apply (the script's own, else the run's).
pub fn route_for<'a>(
    nav: &'a NavFile,
    area: Option<&str>,
    module: Option<&str>,
    account: Option<&str>,
) -> Result<Option<&'a ModulePath>, String> {
    let area = area.map(str::trim).unwrap_or("");
    let path = if !area.is_empty() {
        find_area(nav, area).ok_or_else(|| unrecorded_area(area))?
    } else {
        if nav.modules.is_empty() {
            return Ok(None);
        }
        let module = module.map(str::trim).unwrap_or("");
        if module.is_empty() {
            return Err(NO_MODULE.to_string());
        }
        find_path(nav, module).ok_or_else(|| match areas_of(nav, module).as_slice() {
            [] => no_path(module),
            several => no_default_area(module, &several.iter().map(|m| m.name()).collect::<Vec<_>>()),
        })?
    };
    if account.map_or(true, |a| a.trim().is_empty()) {
        return Err(NO_ACCOUNT.to_string());
    }
    Ok(Some(path))
}

/// The path part of an address: no scheme or host, no query, no fragment.
/// `/` when there is nothing after the host.
pub fn path_of(href: &str) -> String {
    let no_fragment = href.split('#').next().unwrap_or("");
    let no_query = no_fragment.split('?').next().unwrap_or("");
    let rest = match no_query.find("://") {
        Some(i) => &no_query[i + 3..],
        None => no_query,
    };
    match rest.find('/') {
        Some(i) => rest[i..].to_string(),
        None => "/".to_string(),
    }
}

/// Is the page at `href` the recipe's home page? Same origin and same path;
/// a query or fragment does not make it another page.
pub fn same_page(href: &str, start_url: &str) -> bool {
    origin_of(href).is_some() && origin_of(href) == origin_of(start_url) && path_of(href) == path_of(start_url)
}

/// Start of the sentence a case gets when its trip to the module fails.
pub const UNREACHED_PREFIX: &str = "Could not reach module \"";

/// Where home is and how to leave it ready: the recipe's start address,
/// where `navigate` may go, and - for a home reached by address, which is
/// a fresh load - the marker that says the page is signed in and the
/// `after_sign_in` steps a fresh load has to have put back.
#[derive(Debug, Clone, PartialEq)]
pub struct Home {
    pub start_url: String,
    pub origins: Vec<String>,
    pub signed_in: Target,
    /// The marker is kept inside a menu, so it is asked present, not visible.
    pub signed_in_in_menu: bool,
    pub after_sign_in: Vec<RecipeStep>,
    /// The recipe's menu preferences, which `go_to_module` sets after a
    /// sign-in (`menu_setup`).
    pub menu_preferences: Option<super::recipe::MenuPreferences>,
    /// The recipe's modes, which `go_to_module` switches between
    /// (`menu_setup::match_mode`).
    pub modes: Vec<super::recipe::MenuMode>,
    /// The recipe's pop-ups, closed before each click of a trip (`popups`).
    pub popups: Vec<super::recipe::ClosePopup>,
    /// The home page's late content, waited for before a trip's clicks
    /// (`home_ready`).
    pub home_ready: Option<super::recipe::HomeReady>,
    /// The recipe's loading indicators: while one is up an error message
    /// does not end the wait for the home page (`home_ready`).
    pub loaders: Vec<super::recipe::LoadingIndicator>,
}

impl Home {
    pub fn of(recipe: &SignInRecipe) -> Home {
        Home {
            start_url: recipe.start_url.clone(),
            origins: recipe.origins(),
            signed_in: recipe.signed_in.clone(),
            signed_in_in_menu: recipe.signed_in_in_menu,
            after_sign_in: recipe.after_sign_in.clone(),
            menu_preferences: recipe.menu_preferences.clone(),
            modes: recipe.modes.clone(),
            popups: recipe.close_when_shown.clone(),
            home_ready: recipe.home_ready.clone(),
            loaders: recipe.wait_while_shown.clone(),
        }
    }

    /// How `signed_in` is checked: present for one kept inside a menu.
    pub fn signed_in_check(&self) -> Check<'static> {
        super::recipe::signed_in_check(self.signed_in_in_menu)
    }
}

/// Everything a run needs to take a signed-in browser to one module: its
/// home, and the recorded path.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub home: Home,
    pub path: ModulePath,
    /// The areas file the path was read from, when a trip that arrives may
    /// teach the area what it does not know (`area_learning`). `None` for a
    /// check of a path (Try, the sign-in check) and for a recording.
    pub teach: Option<super::area_learning::TeachAt>,
}

impl Route {
    pub fn new(recipe: &SignInRecipe, path: ModulePath) -> Route {
        Route { home: Home::of(recipe), path, teach: None }
    }

    /// This route, its path read from `root`'s areas file of this project:
    /// an arriving trip may save what the area has no value for there.
    pub fn teaching(mut self, root: &Path, org: &str, project: &str) -> Route {
        self.teach = Some(super::area_learning::TeachAt {
            root: root.to_path_buf(),
            org: org.to_string(),
            project: project.to_string(),
            search_for: super::area_learning::SEARCH_LIMIT,
        });
        self
    }
}

/// Where a trip to a module stopped.
#[derive(Debug, Clone, PartialEq)]
pub enum Where {
    Home,
    /// `n` counts from 1; `locator` is the click in words.
    Click { n: usize, locator: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct PathFailure {
    pub at: Where,
    pub reason: String,
    /// The browser failed, not the page: no picture is asked for.
    pub harness: bool,
}

/// What a failed area walk adds when its click never found its target and
/// the account is known: the account's menu does not have the control the
/// area was recorded with. One sentence, never a path per menu shape.
pub fn menu_differs(account: &str, locator: &str) -> String {
    format!(
        "the menu as {account} has no {locator} - this account's menu differs from the one the area was recorded with; script this area as an account whose menu has it, or record this account's path with save_autorun_area and variant: true"
    )
}

impl PathFailure {
    /// The run's sentence (design §5).
    pub fn for_run(&self, module: &str) -> String {
        self.for_run_as(module, None)
    }

    /// `for_run`, for a trip made as `account`: a click that never found its
    /// target also says the account's menu differs (`menu_differs`). Not for
    /// a click that found several elements (`AREA_PATH_NOT_EXACT`: the area
    /// is what to repair), nor one that found its target and could not use
    /// it, nor with no account known.
    pub fn for_run_as(&self, module: &str, account: Option<&str>) -> String {
        let module = module.trim();
        let reason = self.reason.trim_end_matches('.');
        match &self.at {
            // `go_home`'s sentences already name the home page, and a path
            // with no clicks fails its arrival check here too: the reason
            // stands alone.
            Where::Home => format!("{UNREACHED_PREFIX}{module}\": {reason}."),
            Where::Click { n, locator } => {
                let run = format!("{UNREACHED_PREFIX}{module}\": click {n}, {locator} - {reason}");
                match account.map(str::trim).filter(|a| !a.is_empty()) {
                    Some(account) if self.never_found() => format!("{run}; {}.", menu_differs(account, locator)),
                    _ => format!("{run}."),
                }
            }
        }
    }

    /// The failing click found nothing at all: its reason ends in
    /// `input::NOT_FOUND`, and the area-needs-repair sentence is not there.
    fn never_found(&self) -> bool {
        !self.reason.contains(AREA_PATH_NOT_EXACT.trim())
            && self.reason.trim_end_matches('.').ends_with(crate::browser::input::NOT_FOUND)
    }

    /// The Areas dialog's shorter form (design §4).
    pub fn for_dialog(&self) -> String {
        match &self.at {
            Where::Home => self.reason.clone(),
            Where::Click { n, locator } => format!("click {n}, {locator}: {}", self.reason),
        }
    }
}

/// Back to the recipe's home page unless the browser is already there.
/// This is the runner's own navigation: the "no direct addresses" rule is
/// about scripts and does not apply to it.
///
/// Going there is a fresh load, and a fresh load can undo `after_sign_in`
/// (PeoplesHR's recipe starts on its login page, which sends a signed-in
/// visitor on to a home page whose menu is drawn closed). So once there,
/// it waits for the signed-in marker - the redirect may still be in flight
/// when the first load fires - and runs `after_sign_in` again. Already
/// home means nothing was reloaded: the steps are not run twice, since a
/// toggle run twice closes what it opened.
pub async fn go_home<D: Driver>(d: &mut D, home: &Home, timing: &Timing) -> ActionOutcome {
    go_home_said(d, home, timing, &mut Vec::new()).await
}

/// `go_home` as `load_home_said` loads it.
async fn go_home_said<D: Driver>(d: &mut D, home: &Home, timing: &Timing, said: &mut Vec<String>) -> ActionOutcome {
    let href = match page::eval_value(d, "location.href").await {
        Ok(v) => v.as_str().unwrap_or("").to_string(),
        // Right after a sign-in a redirect may still be in flight and the
        // page refuses to say where it is: not home yet, so go there.
        Err(e) if e.is_transient() => String::new(),
        Err(e) => return failed_by(e),
    };
    if same_page(&href, &home.start_url) {
        return ActionOutcome::passed("already on the home page");
    }
    load_home_said(d, home, timing, said).await
}

/// Said by `load_home` when the home page loaded but its signed-in marker
/// never showed: the browser is no longer signed in.
pub const HOME_NEVER_SIGNED_IN: &str = "the home page opened but never showed it was signed in";

/// How `load_home` begins its answer when the home page loaded, signed in,
/// and one of the `after_sign_in` steps then stopped.
pub const AFTER_SIGN_IN_STOPPED_AT_HOME: &str = "went to the home page, but after_sign_in step ";

/// Load the recipe's home page whether or not the browser is on it - a
/// fresh load - and leave it ready: the signed-in marker waited for and
/// `after_sign_in` run again, as `go_home` does once it has to go.
pub async fn load_home<D: Driver>(d: &mut D, home: &Home, timing: &Timing) -> ActionOutcome {
    load_home_said(d, home, timing, &mut Vec::new()).await
}

/// Note where the browser is as the application's home (`Driver::home_path`).
/// Nothing for a recipe with no `home_ready`, which never asks.
async fn note_home<D: Driver>(d: &mut D, home: &Home) {
    if home.home_ready.is_none() {
        return;
    }
    if let Ok(v) = page::eval_value(d, "location.href").await {
        let href = v.as_str().unwrap_or("");
        if origin_of(href).is_some() {
            d.note_home_path(path_of(href));
        }
    }
}

/// `load_home`, with each pop-up that would not close added to `said`.
pub(super) async fn load_home_said<D: Driver>(d: &mut D, home: &Home, timing: &Timing, said: &mut Vec<String>) -> ActionOutcome {
    let policy = Policy::only(home.origins.clone());
    let out = execute_in(d, &Action::Navigate { url: home.start_url.clone() }, timing, &policy).await;
    if !out.ok {
        // The navigate's own words name the address; this sentence reaches
        // the person, so it does not.
        let mut failed = ActionOutcome::failed(if out.harness {
            "the browser did not answer while the home page was opening"
        } else {
            "the home page did not load"
        });
        failed.harness = out.harness;
        return failed;
    }
    if home.after_sign_in.is_empty() {
        note_home(d, home).await;
        return ActionOutcome::passed("went to the home page");
    }
    let marker = expect(d, &home.signed_in, home.signed_in_check(), timing.nav_ms, timing.poll_ms).await;
    if marker.ok {
        // Signed in, on the application's own page.
        d.confirm_capture_site();
    }
    if !marker.ok {
        let mut failed = ActionOutcome::failed(if marker.harness {
            "the browser did not answer while the home page was opening"
        } else {
            HOME_NEVER_SIGNED_IN
        });
        failed.harness = marker.harness;
        return failed;
    }
    match super::signin::run_after_sign_in(d, &home.after_sign_in, &home.popups, timing, &policy).await {
        Ok(wrong) => {
            for n in wrong {
                if !said.contains(&n) {
                    said.push(n);
                }
            }
            note_home(d, home).await;
            ActionOutcome::passed("went to the home page")
        }
        Err((n, why, harness)) => {
            // A step's own words can name an address (a `navigate` in
            // after_sign_in); this sentence reaches the person, so they go
            // to the log instead.
            crate::applog::warn(format!("going home: after_sign_in step {n} stopped: {why}"));
            let mut failed = ActionOutcome::failed(format!("{AFTER_SIGN_IN_STOPPED_AT_HOME}{n} stopped"));
            failed.harness = harness;
            failed
        }
    }
}

/// What happened just before a trip to a module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TripFrom {
    /// A sign-in has just finished: the browser sits where it left it, with
    /// after_sign_in done.
    SignIn,
    /// Anything else - a browser already in use, whose page may be a module
    /// screen however its address reads.
    Elsewhere,
}

/// Is the browser on the page the path's recording began on? Only asked
/// right after a sign-in, and only of a path that knows that page.
async fn on_the_starting_page<D: Driver>(d: &mut D, route: &Route) -> bool {
    if route.path.start.is_empty() {
        return false;
    }
    match page_on_home_origin(d, route).await {
        Some(href) => path_of(&href) == route.path.start,
        None => false,
    }
}

/// The page's address, when it is on one of the application's origins: the
/// home page's, or one the recipe allows (one read of `location.href`).
/// None for any other origin, a page with none (`about:blank`) or one that
/// does not answer.
async fn page_on_home_origin<D: Driver>(d: &mut D, route: &Route) -> Option<String> {
    let v = page::eval_value(d, "location.href").await.ok()?;
    let href = v.as_str().unwrap_or("");
    let origin = origin_of(href)?;
    let ours = Some(&origin) == origin_of(&route.home.start_url).as_ref() || route.home.origins.contains(&origin);
    ours.then(|| href.to_string())
}

/// Added to a failed click's reason when the click now matches more than one
/// element: an area saved before clicks had to match one can come to match
/// two, and the repair is on the area, not on any script.
pub const AREA_PATH_NOT_EXACT: &str = " The area's recorded click now matches more than one element: repair the area (save_autorun_area with repair) with that click scoped to the list it belongs to.";

/// What a pinned click's note says when it was scoped; a mapping run reads it
/// to tell a click that now matches two from one that only got `exact`.
pub const SCOPED_NOTE: &str = ": scoped to #";

/// Ids a framework hands out as it draws, by their start: a scope named like
/// this is another element the next time the page is drawn.
pub const GENERATED_ID_PREFIXES: &[&str] =
    &["ui-id", "ember", "mat-", "cdk-", "rc-", "radix-", "headlessui-", "react-", "select2-", "ng-", "mui-"];

/// Plain words that are an id only until a counter is added to them
/// (`tabs-1`, `menu_2`, `panel3`): with digits after them, the id is generated.
pub const GENERATED_ID_STEMS: &[&str] =
    &["tab", "tabs", "panel", "menu", "popup", "popover", "tooltip", "dropdown", "collapse", "accordion", "modal", "dialog"];

/// `this` is the seen element; the arguments are the other elements the
/// click matches. The first ancestor's id that is stable (`plain`: letters,
/// `_` and `-`, then at most two digits, and neither a framework's prefix
/// nor a plain word with a counter after it), names only that ancestor
/// (`#id` finds one element on the page), and holds none of the others.
/// `plain_id` is the same rule, checked again before an id is put in a
/// selector; the two lists are the ones above.
pub const PIN_ID_JS: &str = r#"function(...others) {
  const prefixes = ['ui-id', 'ember', 'mat-', 'cdk-', 'rc-', 'radix-', 'headlessui-', 'react-', 'select2-', 'ng-', 'mui-'];
  const stems = ['tab', 'tabs', 'panel', 'menu', 'popup', 'popover', 'tooltip', 'dropdown', 'collapse', 'accordion', 'modal', 'dialog'];
  const plain = (id) => {
    if (!/^[A-Za-z][A-Za-z_-]*\d{0,2}$/.test(id)) return false;
    const l = id.toLowerCase();
    if (prefixes.some((p) => l.startsWith(p))) return false;
    const m = l.match(/^(.*?)[-_]?\d+$/);
    return !(m && stems.includes(m[1]));
  };
  for (let a = this.parentElement; a; a = a.parentElement) {
    const id = a.id;
    if (!id || !plain(id)) continue;
    if (document.querySelectorAll('#' + CSS.escape(id)).length !== 1) continue;
    if (others.some((o) => a.contains(o))) continue;
    return id;
  }
  return null;
}"#;

/// Is `id` one a click may be scoped to (`PIN_ID_JS`'s rule)?
pub fn plain_id(id: &str) -> bool {
    let mut chars = id.chars();
    if !chars.next().is_some_and(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    let mut digits = 0;
    for c in chars {
        match c {
            'A'..='Z' | 'a'..='z' | '_' | '-' if digits == 0 => {}
            '0'..='9' if digits < 2 => digits += 1,
            _ => return false,
        }
    }
    let lower = id.to_ascii_lowercase();
    if GENERATED_ID_PREFIXES.iter().any(|p| lower.starts_with(p)) {
        return false;
    }
    if digits > 0 {
        let stem = lower.trim_end_matches(|c: char| c.is_ascii_digit());
        let stem = stem.strip_suffix(['-', '_']).unwrap_or(stem);
        if GENERATED_ID_STEMS.contains(&stem) {
            return false;
        }
    }
    true
}

/// A click rebuilt from `steps`: one step stays one step.
fn target_of(like: &Target, steps: Vec<LocatorStep>) -> Target {
    match (like, steps.as_slice()) {
        (Target::One(_), [only]) => Target::One(only.clone()),
        _ => Target::Chain(steps),
    }
}

/// The clicks of a trip as an area keeps them, and what changed in them.
#[derive(Debug, Default)]
struct Pins {
    clicks: Vec<Target>,
    notes: Vec<String>,
}

/// What `click` must say to find exactly one element, for an area to save:
/// the click to keep, and a note when it changed (or could not be checked).
///
/// The page is given the click's own settle and wait first: a submenu the
/// previous click opened may still be drawing. A click that still shows
/// nothing is kept as it is, with a note saying it was not checked. One that
/// finds more than one seen element is returned as it is too, so the click
/// itself fails and says why. Otherwise it counts what the click matches with
/// the hidden elements too. Only the one: each name or text step is made
/// exact when that still finds that same element alone. More: the click is
/// put inside the nearest ancestor with a stable id of its own that holds
/// none of the others (`PIN_ID_JS`) - as `[#id, last step]` or as the
/// click's own chain with `#id` before its last step - and the first of those
/// that finds exactly the clicked element is kept. With none, the answer is
/// `Err`, the sentence for the person (the caller names the click).
async fn pin_one<D: Driver>(
    d: &mut D,
    n: usize,
    click: &Target,
    timing: &Timing,
) -> Result<(Target, Option<String>), String> {
    let unchanged = || Ok((click.clone(), None));
    if click.is_legacy() {
        return unchanged();
    }
    crate::browser::actions::settle(d, timing).await;
    let deadline = Instant::now() + Duration::from_millis(timing.action_ms);
    let seen = loop {
        match resolve(d, click).await {
            Ok(found) if !found.is_empty() => break found,
            _ if Instant::now() >= deadline => {
                return Ok((
                    click.clone(),
                    Some(format!("click {n}: could not be checked, the page did not show it before it was clicked")),
                ));
            }
            _ => d.idle(Duration::from_millis(timing.poll_ms)).await,
        }
    };
    if seen.len() > 1 {
        return unchanged();
    }
    let Ok(all) = resolve(d, &click.including_hidden()).await else { return unchanged() };
    let can_be_exact = click.links().iter().any(|s| !s.exact && (s.name.is_some() || s.text.is_some()));
    if all.len() <= 1 && !can_be_exact {
        return unchanged();
    }
    // Which element the seen one is, so no other is taken for it.
    let Ok(want) = page::backend_id(d, &seen[0]).await else { return unchanged() };
    let mut others = Vec::new();
    if all.len() > 1 {
        let mut seen_again = false;
        for h in &all {
            match page::backend_id(d, h).await {
                Ok(id) if id == want => seen_again = true,
                Ok(_) => others.push(h.clone()),
                Err(_) => return unchanged(),
            }
        }
        // An `nth` can pick a different element once hidden ones count.
        if !seen_again {
            return unchanged();
        }
    }
    if others.is_empty() {
        return Ok(exact_steps(d, n, click, want).await);
    }
    let matches = all.len();
    let no_list = || {
        format!(
            "it matches {matches} elements on the page, counting hidden ones, and no part of the page with an id holds only the one it clicks - send that click as a chain inside the list it belongs to, or with nth"
        )
    };
    let id = match page::call_value_with_handles(d, &seen[0], PIN_ID_JS, &others).await {
        Ok(v) => v.as_str().filter(|id| plain_id(id)).map(str::to_string),
        Err(e) => {
            crate::applog::warn(format!("pinning click {n}: looking for a part of the page that holds only it failed: {e}"));
            return Err(format!(
                "it matches {matches} elements on the page, counting hidden ones, and the browser could not look for a part of the page that holds only the one it clicks (the click may be inside a frame) - send that click as a chain inside the list it belongs to, or with nth"
            ));
        }
    };
    let Some(id) = id else { return Err(no_list()) };
    let scope = LocatorStep { css: Some(format!("#{id}")), ..LocatorStep::default() };
    let steps = click.links();
    let mut candidates = Vec::new();
    if let Some(last) = steps.last() {
        candidates.push(vec![scope.clone(), last.clone()]);
        if steps.len() > 1 {
            let mut inside = steps[..steps.len() - 1].to_vec();
            inside.push(scope);
            inside.push(last.clone());
            candidates.push(inside);
        }
    }
    for candidate in candidates {
        let chain = Target::Chain(candidate);
        let Ok(found) = resolve(d, &chain.including_hidden()).await else { continue };
        if found.len() == 1 && page::backend_id(d, &found[0]).await.is_ok_and(|id| id == want) {
            return Ok((chain, Some(format!("click {n}{SCOPED_NOTE}{id}"))));
        }
    }
    Err(no_list())
}

/// `click`, each of its name and text steps made exact where the click then
/// still finds the one seen element `want` and no other. Unchanged when no
/// step could be.
async fn exact_steps<D: Driver>(d: &mut D, n: usize, click: &Target, want: i64) -> (Target, Option<String>) {
    let mut steps = click.links();
    let mut changed = false;
    for i in 0..steps.len() {
        if steps[i].exact || (steps[i].name.is_none() && steps[i].text.is_none()) {
            continue;
        }
        let mut trial = steps.clone();
        trial[i].exact = true;
        let Ok(found) = resolve(d, &target_of(click, trial.clone())).await else { continue };
        if found.len() == 1 && page::backend_id(d, &found[0]).await.is_ok_and(|id| id == want) {
            steps = trial;
            changed = true;
        }
    }
    if changed {
        (target_of(click, steps), Some(format!("click {n}: exact name")))
    } else {
        (click.clone(), None)
    }
}

/// A trip to the route's module. Ok carries the address path it reached.
///
/// Anywhere but right after a sign-in, it first tries the path's clicks
/// from wherever the page already is: a module screen usually shows the
/// menu, and going home costs a page load, the signed-in check and
/// `after_sign_in`. A click is skipped when the click after it can
/// already be made, so a toggle never closes a menu that is open. Each of
/// those clicks, and the arrival check after them, gets `QUICK_TRY_MS` at
/// most. If any of it fails, the trip says so once in the log and goes
/// the old way, whose failure is the one reported: `the_old_way` when the
/// quick try clicked nothing, and a reload home (`load_home`) then the
/// full path when it tried any click, one that failed included.
///
/// Right after a sign-in it goes the old way at once, as it always did,
/// and so does a page on another origin than the route's home (a fresh
/// browser's `about:blank`, say): no click of the path is there to make.
pub async fn go_to_module<D: Driver>(
    d: &mut D,
    route: &Route,
    from: TripFrom,
    timing: &Timing,
) -> Result<String, PathFailure> {
    let mut notes = Vec::new();
    let out = go_to_module_noted(d, route, from, timing, &mut notes).await;
    for note in &notes {
        crate::applog::info(note.clone());
    }
    out
}

/// `go_to_module`, with what the trip did besides click the path added to
/// `notes`. Right after a sign-in it first sets the account's menu
/// preferences to what the area was recorded with (`menu_setup`), where they
/// differ: the area's clicks are for that menu. A dialog that cannot be read
/// is a note, and the trip walks on - the path's own click then fails with
/// its own sentence, if the menu really is not the one it knows.
///
/// An area with menu paths for other menu shapes (`ModulePath::variants`)
/// walks the primary path first. When that meets a click that was never
/// found, the home page is loaded afresh and each variant is tried in
/// order; the first to arrive wins, and the notes say which. When none
/// does, the primary path's failure is the answer.
pub async fn go_to_module_noted<D: Driver>(
    d: &mut D,
    route: &Route,
    from: TripFrom,
    timing: &Timing,
    notes: &mut Vec<String>,
) -> Result<String, PathFailure> {
    go_to_module_stoppable(d, route, from, timing, None, notes).await
}

/// `go_to_module_noted` for a run with a Stop (`cancel`): heard while the
/// home page's content is waited for, and the trip then fails with
/// `runner::AFTER_STOP`.
pub async fn go_to_module_stoppable<D: Driver>(
    d: &mut D,
    route: &Route,
    from: TripFrom,
    timing: &Timing,
    cancel: Option<&AtomicBool>,
    notes: &mut Vec<String>,
) -> Result<String, PathFailure> {
    go_within(d, route, from, timing, &mut Trip::new(cancel), notes).await
}

/// Has the browser stopped answering? For a failure that does not say.
pub(super) async fn dead<D: Driver>(d: &mut D) -> bool {
    matches!(page::eval_value(d, "true").await, Err(e) if !e.is_transient())
}

/// What one trip carries through its goes.
pub(super) struct Trip<'a> {
    /// The run's Stop.
    cancel: Option<&'a AtomicBool>,
    /// The last path walked failed as a wrong menu fails: a click found
    /// nothing, or it ended on another address.
    wrong_menu: bool,
    /// Read the account before each path's first click, into `seen`: an area
    /// that does not know everything (`area_learning`).
    looking: bool,
    /// What the last path walked read before its clicks.
    pub(super) seen: super::area_learning::InForce,
    /// The last path walked failed at a click that found nothing.
    found_nothing: bool,
    /// Where the last path walked arrived, and whether the page was there
    /// already before its first click. Only kept while `looking`.
    pub(super) landed: Option<(String, bool)>,
    /// The application did not let the account switch to the area's side.
    pub(super) refused: bool,
    /// What the trip's goes set out to change of the account.
    pub(super) touched: super::menu_setup::Touched,
    /// The side the recorded settings' control was seen on.
    pub(super) control_side: Option<String>,
    /// The settings whose control the side switched to must show; emptied
    /// once it has been looked for.
    pub(super) control_of_side: Vec<String>,
    /// It did not show them: the side was put back.
    pub(super) control_missing: bool,
    /// The home page was waited for in vain once: it is not again.
    gave_up: bool,
    /// The messages that would not close: not tried again at a later click.
    stuck: Vec<super::popups::Stuck>,
}

impl<'a> Trip<'a> {
    fn new(cancel: Option<&'a AtomicBool>) -> Trip<'a> {
        Trip {
            cancel,
            wrong_menu: false,
            looking: false,
            seen: Default::default(),
            found_nothing: false,
            landed: None,
            refused: false,
            touched: Default::default(),
            control_side: None,
            control_of_side: Vec::new(),
            control_missing: false,
            gave_up: false,
            stuck: Vec::new(),
        }
    }

    pub(super) fn stop_asked(&self) -> bool {
        self.cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::SeqCst))
    }

    /// Whether `f`, the go just made, failed as a wrong menu fails.
    pub(super) fn wrong_menu(&self, f: &PathFailure) -> bool {
        self.wrong_menu && !f.harness && matches!(f.at, Where::Click { .. })
    }

    /// Whether it failed so because a click found nothing. A home page whose
    /// content never came proves nothing by that.
    pub(super) fn found_nothing(&self, f: &PathFailure) -> bool {
        self.found_nothing && self.wrong_menu(f) && !self.timed_out()
    }

    /// Whether the home page's content was waited for in vain on this trip.
    pub(super) fn timed_out(&self) -> bool {
        self.gave_up
    }
}

pub(super) async fn go_within<D: Driver>(
    d: &mut D,
    route: &Route,
    from: TripFrom,
    timing: &Timing,
    trip: &mut Trip<'_>,
    notes: &mut Vec<String>,
) -> Result<String, PathFailure> {
    let failure = match walk_primary(d, route, from, timing, trip, notes).await {
        Ok(at) => return Ok(at),
        Err(f) => f,
    };
    if route.path.variants.is_empty() || !failure.never_found() {
        return Err(failure);
    }
    let mut failures = vec![failure];
    let mut wrong = vec![(trip.wrong_menu, trip.found_nothing)];
    for (i, variant) in route.path.variants.iter().enumerate() {
        let home = load_home_said(d, &route.home, timing, notes).await;
        if !home.ok {
            return Err(PathFailure { at: Where::Home, reason: home.detail, harness: home.harness });
        }
        let other = Route {
            teach: None,
            home: route.home.clone(),
            path: ModulePath {
                clicks: variant.clicks.clone(),
                arrived: variant.arrived.clone(),
                start: String::new(),
                variants: Vec::new(),
                ..route.path.clone()
            },
        };
        // A fresh load has run `after_sign_in`: a menu it opened stays open.
        match walk_skipping(d, &other, timing, trip, notes).await {
            Ok(at) => {
                notes.push(format!("reached \"{}\" by its menu path {}", route.path.name(), i + 2));
                return Ok(at);
            }
            // A Stop is the trip's answer, not a path that failed.
            Err(f) if f.harness || f.reason == super::runner::AFTER_STOP => return Err(f),
            Err(f) => {
                failures.push(f);
                wrong.push((trip.wrong_menu, trip.found_nothing));
            }
        }
    }
    // Every path failed. Each failure is logged; the answer is the one that
    // got furthest, so its words point at the path that needs the fix.
    let name = route.path.name().to_string();
    for (i, f) in failures.iter().enumerate() {
        crate::applog::info(format!("area {name}: menu path {} failed: {}", i + 1, f.for_dialog()));
    }
    let clicks_done = |f: &PathFailure| match f.at {
        Where::Home => 0,
        Where::Click { n, .. } => n,
    };
    let mut best = 0;
    for (i, f) in failures.iter().enumerate() {
        if clicks_done(f) > clicks_done(&failures[best]) {
            best = i;
        }
    }
    (trip.wrong_menu, trip.found_nothing) = wrong[best];
    Err(failures.swap_remove(best))
}

/// A walk from home that may leave clicks out (`Skip::WhenNextIsReady`).
/// When it left one out and then failed, the skip may have been wrong (a
/// click that changes the context, not a toggle): home is loaded afresh and
/// the same path walked again with every click made.
async fn walk_skipping<D: Driver>(
    d: &mut D,
    route: &Route,
    timing: &Timing,
    trip: &mut Trip<'_>,
    said: &mut Vec<String>,
) -> Result<String, PathFailure> {
    wait_if_home(d, route, timing, trip).await?;
    let mut skipped = 0;
    match click_path(d, route, timing, Skip::WhenNextIsReady, &mut 0, &mut skipped, None, said, trip).await {
        Err(f) if skipped > 0 && !f.harness => {
            crate::applog::info(format!("went home and walked {} again, every click made", route.path.name()));
            let home = load_home_said(d, &route.home, timing, said).await;
            if !home.ok {
                return Err(PathFailure { at: Where::Home, reason: home.detail, harness: home.harness });
            }
            wait_for_home(d, route, timing, trip, false).await?;
            click_path(d, route, timing, Skip::Never, &mut 0, &mut 0, None, said, trip).await
        }
        other => other,
    }
}

/// `home_ready::wait` as a trip's step: only a Stop ends the trip.
async fn wait_for_home<D: Driver>(
    d: &mut D,
    route: &Route,
    timing: &Timing,
    trip: &mut Trip<'_>,
    after_switch: bool,
) -> Result<(), PathFailure> {
    if trip.gave_up {
        return Ok(());
    }
    trip.gave_up = super::home_ready::wait(d, &route.home, timing, trip.cancel, after_switch)
        .await
        .map_err(|_| PathFailure { at: Where::Home, reason: super::runner::AFTER_STOP.to_string(), harness: false })?;
    Ok(())
}

/// Is the page at `href` the application's home? The recipe's start address,
/// or where a home page last arrived (an application may send its start
/// address elsewhere), or - with none noted - where the path's recording
/// began.
fn is_home<D: Driver>(d: &D, route: &Route, href: &str) -> bool {
    if same_page(href, &route.home.start_url) {
        return true;
    }
    match d.home_path() {
        Some(home) => path_of(href) == home,
        None => !route.path.start.is_empty() && path_of(href) == route.path.start,
    }
}

/// `wait_for_home` when the browser is on the home page.
async fn wait_if_home<D: Driver>(
    d: &mut D,
    route: &Route,
    timing: &Timing,
    trip: &mut Trip<'_>,
) -> Result<(), PathFailure> {
    if route.home.home_ready.is_none() {
        return Ok(());
    }
    match page_on_home_origin(d, route).await {
        Some(href) if is_home(d, route, &href) => wait_for_home(d, route, timing, trip, false).await,
        _ => Ok(()),
    }
}

async fn walk_primary<D: Driver>(
    d: &mut D,
    route: &Route,
    from: TripFrom,
    timing: &Timing,
    trip: &mut Trip<'_>,
    notes: &mut Vec<String>,
) -> Result<String, PathFailure> {
    // The mode the area was recorded in, on every trip, and first: a setting's
    // control may be on one side only. A switch changes the page, so the walk
    // starts as if from elsewhere.
    trip.refused = false;
    let just_signed_in = from == TripFrom::SignIn;
    let mut from = from;
    let mut switched = false;
    let wanted = route.path.mode.as_deref();
    match super::menu_setup::match_mode_noting(d, &route.home, wanted, timing, &mut trip.touched).await {
        Ok(Some(note)) => {
            notes.push(note);
            from = TripFrom::Elsewhere;
            switched = true;
        }
        Ok(None) => {}
        Err(why) => {
            trip.refused = matches!(why, super::menu_setup::ModeError::Refused { .. });
            let harness = !trip.refused && dead(d).await;
            let reason = match harness {
                true => "the browser did not answer while the side was being switched".to_string(),
                false => why.to_string(),
            };
            return Err(PathFailure { at: Where::Home, reason, harness });
        }
    }
    let mut switched_side = switched;
    // A side chosen for a setting's control is kept only if it shows it.
    if switched_side && !trip.control_of_side.is_empty() {
        let controls = std::mem::take(&mut trip.control_of_side);
        let home = load_home_said(d, &route.home, timing, notes).await;
        if !home.ok {
            return Err(PathFailure { at: Where::Home, reason: home.detail, harness: home.harness });
        }
        from = TripFrom::SignIn;
        if super::area_learning::shows_none(d, &route.home, timing, &controls).await {
            notes.pop();
            trip.control_missing = true;
            let was = trip.touched.side.clone();
            match super::menu_setup::match_mode(d, &route.home, was.as_deref(), timing).await {
                Ok(_) => switched_side = false,
                Err(why) => crate::applog::warn(format!("Auto Test: the side was not put back: {why}")),
            }
            let home = load_home_said(d, &route.home, timing, notes).await;
            if !home.ok {
                return Err(PathFailure { at: Where::Home, reason: home.detail, harness: home.harness });
            }
            switched = true;
        }
    }
    let mut preferences_changed = false;
    if just_signed_in && route.home.menu_preferences.is_some() {
        let wanted = &route.path.preferences;
        match super::menu_setup::match_preferences_noting(d, &route.home, wanted, timing, &mut trip.touched).await {
            Ok(done) => {
                preferences_changed = !done.is_empty();
                switched |= preferences_changed;
                notes.extend(done);
            }
            Err(why) => notes.push(format!("menu preferences could not be checked: {why}")),
        }
    }
    // A switch of sides loads the page with the menu closed, and only
    // `after_sign_in` opens it: load home so it runs. A changed preference
    // has done so already (`menu_setup`).
    if switched_side && !preferences_changed && !route.home.after_sign_in.is_empty() {
        let home = load_home_said(d, &route.home, timing, notes).await;
        if !home.ok {
            return Err(PathFailure { at: Where::Home, reason: home.detail, harness: home.harness });
        }
        from = TripFrom::SignIn;
    }
    // A switch empties the content again, wherever its address now reads.
    if switched {
        wait_for_home(d, route, timing, trip, true).await?;
    }
    if let Some(href) = match from {
        TripFrom::Elsewhere => page_on_home_origin(d, route).await,
        TripFrom::SignIn => None,
    } {
        // A trip that starts on the home page waits for its content first.
        if route.home.home_ready.is_some() && is_home(d, route, &href) {
            wait_for_home(d, route, timing, trip, false).await?;
        }
        let quick = Timing {
            action_ms: timing.action_ms.min(QUICK_TRY_MS),
            nav_ms: timing.nav_ms.min(QUICK_TRY_MS),
            ..timing.clone()
        };
        let mut made = 0;
        // Any failure falls back, a browser that seemed silent included:
        // under the 3 s cap a busy page can look silent, which is no proof
        // the browser is gone (`reach_module` still sees a real one).
        if let Ok(at) = click_path(d, route, &quick, Skip::WhenNextIsReady, &mut made, &mut 0, None, notes, trip).await {
            return Ok(at);
        }
        crate::applog::info(format!("went home and tried {} again", route.path.name()));
        if made > 0 {
            // The quick try may have changed the page (a menu opened, a
            // screen left), even by a click that then failed. `go_home` keeps a page whose address reads home, and
            // the full path would then click a toggle on a menu already
            // open: reload, so the page is what `after_sign_in` promises.
            let home = load_home_said(d, &route.home, timing, notes).await;
            if !home.ok {
                return Err(PathFailure { at: Where::Home, reason: home.detail, harness: home.harness });
            }
            wait_for_home(d, route, timing, trip, false).await?;
            return click_path(d, route, timing, Skip::Never, &mut 0, &mut 0, None, notes, trip).await;
        }
    }
    the_old_way(d, route, from, timing, trip, None, notes).await
}

/// `go_to_module` as it goes right after a sign-in, for an area about to be
/// saved: every click first says what it must say to find exactly one
/// element (`pin_one`), and the trip answers with the clicks as they were
/// made and a note for each that changed. A click that cannot be made to
/// find one element fails the trip at that click.
pub async fn go_to_module_pinning<D: Driver>(
    d: &mut D,
    route: &Route,
    timing: &Timing,
) -> Result<(String, Vec<Target>, Vec<String>), PathFailure> {
    let mut pins = Pins::default();
    let mut said = Vec::new();
    let mut trip = Trip::new(None);
    let at = the_old_way(d, route, TripFrom::SignIn, timing, &mut trip, Some(&mut pins), &mut said).await?;
    pins.notes.extend(said);
    Ok((at, pins.clicks, pins.notes))
}

/// Home, then each recorded click with the runner's own click (so each
/// must find exactly one visible element), then wait up to `nav_ms` for
/// the address path to equal `arrived`.
///
/// Right after a sign-in that left the browser on the page the recording
/// began on, there is no going home: that would reload the application -
/// through its login page, for a recipe that starts there - only to land on
/// the same page and run after_sign_in a second time (PeoplesHR,
/// 2026-10-01). Anywhere else it goes home, since an address that reads
/// like home can still be showing a module screen.
async fn the_old_way<D: Driver>(
    d: &mut D,
    route: &Route,
    from: TripFrom,
    timing: &Timing,
    trip: &mut Trip<'_>,
    pins: Option<&mut Pins>,
    said: &mut Vec<String>,
) -> Result<String, PathFailure> {
    let home = if from == TripFrom::SignIn && on_the_starting_page(d, route).await {
        ActionOutcome::passed("already where the path begins")
    } else {
        go_home_said(d, &route.home, timing, said).await
    };
    if !home.ok {
        return Err(PathFailure { at: Where::Home, reason: home.detail, harness: home.harness });
    }
    // A menu already open (a toggle the page remembers, or `after_sign_in`
    // opened) keeps its toggle unclicked - except while pinning, which must
    // keep every click of the path it records.
    match pins {
        Some(pins) => {
            wait_if_home(d, route, timing, trip).await?;
            click_path(d, route, timing, Skip::Never, &mut 0, &mut 0, Some(pins), said, trip).await
        }
        None => walk_skipping(d, route, timing, trip, said).await,
    }
}

/// Whether `click_path` may leave a click out.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Skip {
    Never,
    /// Leave a click out when the click after it can be made right now:
    /// the menu it would open is already open, and a toggle clicked again
    /// would close it. The last click is never left out, and two or more
    /// matches for the next click never count as ready
    /// (`input::clickable_now`).
    WhenNextIsReady,
}

/// Each of the path's clicks from where the page is, then wait up to
/// `nav_ms` for the address path to equal `arrived`. `made` counts the
/// clicks tried, whether or not they went through: a click that failed
/// may still have sent its events. `skipped` counts the clicks left out.
///
/// With `pins`, each click is first made to find exactly one element
/// (`pin_one`) and the clicks made are kept there. Without them, a click
/// that fails while it matches more than one seen element says the area
/// needs repairing (`AREA_PATH_NOT_EXACT`).
async fn click_path<D: Driver>(
    d: &mut D,
    route: &Route,
    timing: &Timing,
    skip: Skip,
    made: &mut usize,
    skipped: &mut usize,
    mut pins: Option<&mut Pins>,
    said: &mut Vec<String>,
    trip: &mut Trip<'_>,
) -> Result<String, PathFailure> {
    trip.wrong_menu = false;
    trip.found_nothing = false;
    trip.landed = None;
    let mut before = None;
    if trip.looking {
        trip.seen = super::area_learning::look(d, &route.home, timing).await;
        let href = page::eval_value(d, "location.href").await.ok().and_then(|v| v.as_str().map(str::to_string));
        before = href.filter(|h| !h.is_empty()).map(|h| path_of(&h));
    }
    let stuck = &mut trip.stuck;
    let policy = Policy::only(route.home.origins.clone());
    let clicks = &route.path.clicks;
    let popups = &route.home.popups;
    for (i, click) in clicks.iter().enumerate() {
        // A pop-up over the menu: closed before it is looked at.
        let closed = super::popups::close_but(d, popups, &[click], timing, &policy, "before a menu click", stuck).await;
        closed.failures_into(said);
        stuck.extend(closed.stuck);
        if skip == Skip::WhenNextIsReady {
            if let Some(next) = clicks.get(i + 1) {
                if crate::browser::input::clickable_now(d, next).await {
                    *skipped += 1;
                    continue;
                }
            }
        }
        *made += 1;
        let mut click = click.clone();
        if let Some(pins) = pins.as_deref_mut() {
            match pin_one(d, i + 1, &click, timing).await {
                Ok((pinned, note)) => {
                    click = pinned;
                    pins.notes.extend(note);
                }
                Err(why) => {
                    return Err(PathFailure {
                        at: Where::Click { n: i + 1, locator: click.describe() },
                        reason: why,
                        harness: false,
                    })
                }
            }
        }
        let own = policy.as_runner();
        let mut out = execute_in(d, &Action::Click { selector: click.clone() }, timing, &own).await;
        // Something drawn over the target (a toast, a loading veil) goes
        // within a moment: wait for it, bounded by the nav wait, and click
        // once more. A cover that stays fails as it always did.
        if !out.ok && !out.harness && out.detail.contains(crate::browser::input::COVERED_BY) {
            // A message that came up meanwhile is closed; anything else,
            // a message that would not close included, is waited out.
            let closed = super::popups::close_but(d, popups, &[&click], timing, &policy, "before a menu click", stuck).await;
            closed.failures_into(said);
            stuck.extend(closed.stuck.iter().cloned());
            if closed.count > 0 || cover_goes(d, &click, timing).await {
                out = execute_in(d, &Action::Click { selector: click.clone() }, timing, &own).await;
            }
        }
        if !out.ok {
            let mut reason = out.detail;
            let matches = match out.harness {
                true => None,
                false => resolve(d, &click).await.ok().map(|found| found.len()),
            };
            trip.wrong_menu = matches == Some(0);
            trip.found_nothing = trip.wrong_menu;
            if pins.is_none() && matches.is_some_and(|n| n > 1) {
                if !reason.ends_with('.') {
                    reason.push('.');
                }
                reason.push_str(AREA_PATH_NOT_EXACT);
            }
            return Err(PathFailure { at: Where::Click { n: i + 1, locator: click.describe() }, reason, harness: out.harness });
        }
        if let Some(pins) = pins.as_deref_mut() {
            pins.clicks.push(click);
        }
    }
    let at = match clicks.last() {
        Some(c) => Where::Click { n: clicks.len(), locator: c.describe() },
        None => Where::Home,
    };
    let deadline = Instant::now() + Duration::from_millis(timing.nav_ms);
    let mut last = String::new();
    loop {
        match page::eval_value(d, "location.href").await {
            Ok(v) => {
                last = path_of(v.as_str().unwrap_or(""));
                if last == route.path.arrived {
                    trip.landed = trip.looking.then(|| (last.clone(), before.as_deref().is_none_or(|b| b == last)));
                    return Ok(last);
                }
            }
            // Between two documents the page refuses; that is an answer.
            Err(e) if e.is_transient() => {}
            Err(e) => {
                let o = failed_by(e);
                return Err(PathFailure { at, reason: o.detail, harness: o.harness });
            }
        }
        if Instant::now() >= deadline {
            trip.wrong_menu = !last.is_empty();
            let seen = if last.is_empty() { "an address it could not read" } else { last.as_str() };
            return Err(PathFailure {
                at,
                reason: format!("the page ended on {seen}, not {}", route.path.arrived),
                harness: false,
            });
        }
        d.idle(Duration::from_millis(timing.poll_ms)).await;
    }
}

/// Wait up to `nav_ms`, looking every `poll_ms`, for `click` to be
/// clickable (its first match, so several matches count as present). False
/// when it never was: the cover stayed.
async fn cover_goes<D: Driver>(d: &mut D, click: &Target, timing: &Timing) -> bool {
    let deadline = Instant::now() + Duration::from_millis(timing.nav_ms);
    loop {
        if crate::browser::input::clickable_first(d, click).await {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        d.idle(Duration::from_millis(timing.poll_ms)).await;
    }
}

/// A trip to a module as the one outcome the run's "Go to X" line shows.
pub fn reached(module: &str, result: Result<String, PathFailure>) -> ActionOutcome {
    reached_noted(module, result, &[], None)
}

/// `reached`, with what the trip did on the way (`go_to_module_noted`) said
/// beside the module: "Go to Leave (Group Menu Items turned off)". For a
/// trip made as `account`, a click that never found its target also says the
/// account's menu differs (`PathFailure::for_run_as`).
pub fn reached_noted(
    module: &str,
    result: Result<String, PathFailure>,
    notes: &[String],
    account: Option<&str>,
) -> ActionOutcome {
    match result {
        Ok(_) if !notes.is_empty() => ActionOutcome::passed(format!("Go to {} ({})", module.trim(), notes.join("; "))),
        Ok(_) => ActionOutcome::passed(format!("Go to {}", module.trim())),
        Err(f) => {
            let mut out = ActionOutcome::failed(f.for_run_as(module, account));
            out.harness = f.harness;
            let stuck: Vec<String> = notes.iter().filter(|n| super::popups::is_close_failure(n)).cloned().collect();
            super::popups::add_notes(&mut out, &stuck);
            out
        }
    }
}

/// Added to a failed trip's sentence when the second go failed too.
pub const TRIED_TWICE: &str = " Tried twice, reloading the start page between.";

/// What the page was doing, from the page log, written to the application
/// log - what a bug report ships - under `who`: a header with `detail`,
/// then one line per entry. Never into the run, where a long list would
/// bury the sentence the person reads. `false` when the log was empty and
/// nothing was written.
pub fn log_page<D: Driver>(d: &D, who: &str, detail: &str) -> bool {
    let lines = d.page_log();
    if lines.is_empty() {
        return false;
    }
    crate::applog::warn(format!("{who}: {detail} What the page was doing:"));
    for line in lines {
        crate::applog::warn(format!("{who}, page: {line}"));
    }
    true
}

/// A run's trip to the module, as the one outcome its "Go to X" line
/// shows, gone once more when it fails (spec §5): the page log of the
/// first go is written under `who` (see `log_page`), the start address is
/// loaded afresh - which waits for it to settle, signed in and with
/// `after_sign_in` done - and the trip is made once more from there. A
/// second failure says `TRIED_TWICE`. One reload, then the answer: never
/// a loop. A browser that stopped answering is not reloaded - it would not
/// answer that either.
pub async fn reach_module<D: Driver>(
    d: &mut D,
    route: &Route,
    from: TripFrom,
    timing: &Timing,
    who: &str,
    account: Option<&str>,
) -> ActionOutcome {
    reach_module_noted(d, route, from, timing, who, account).await.0
}

/// `reach_module` for a run with a Stop (`go_to_module_stoppable`).
pub async fn reach_module_stoppable<D: Driver>(
    d: &mut D,
    route: &Route,
    from: TripFrom,
    timing: &Timing,
    cancel: Option<&AtomicBool>,
    who: &str,
    account: Option<&str>,
) -> ActionOutcome {
    reach_module_noted_stoppable(d, route, from, timing, cancel, who, account).await.0
}

/// `reach_module`, with the notes the trip made (`go_to_module_noted`) as
/// well: they are already in a passed outcome's words, and the replay to a
/// step says them in its own answer. A trip made as `account` whose click
/// never found its target says the account's menu differs (`menu_differs`).
pub async fn reach_module_noted<D: Driver>(
    d: &mut D,
    route: &Route,
    from: TripFrom,
    timing: &Timing,
    who: &str,
    account: Option<&str>,
) -> (ActionOutcome, Vec<String>) {
    reach_module_noted_stoppable(d, route, from, timing, None, who, account).await
}

/// `reach_module_noted` for a run with a Stop. A trip the Stop ended answers
/// `runner::AFTER_STOP` alone and is not tried again.
pub async fn reach_module_noted_stoppable<D: Driver>(
    d: &mut D,
    route: &Route,
    from: TripFrom,
    timing: &Timing,
    cancel: Option<&AtomicBool>,
    who: &str,
    account: Option<&str>,
) -> (ActionOutcome, Vec<String>) {
    // An area that does not know its side or its menu shape may be searched
    // for, and learns from the go that arrives. `route` is the way the goes
    // are walked, which may name a side the area has not.
    let (mut route, mut lesson) = super::area_learning::open(d, route, account, timing).await;
    let module = route.path.name().to_string();
    let module = module.as_str();
    let mut notes = Vec::new();
    let mut trip = Trip::new(cancel);
    trip.looking = lesson.is_some();
    if let Some(lesson) = lesson.as_ref() {
        trip.control_of_side = lesson.control_of_side();
    }
    let mut out = 'trip: {
    let went = go_within(d, &route, from, timing, &mut trip, &mut notes).await;
    note_control(&mut lesson, &mut route, &mut trip);
    if stopped(&went) {
        break 'trip ActionOutcome::failed(super::runner::AFTER_STOP);
    }
    if let Some(lesson) = lesson.as_mut() {
        lesson.went(&trip, &went);
        if went.is_ok() {
            lesson.arrived(&trip, d.home_path(), &mut notes, None);
        }
    }
    let first_wrong = matches!(&went, Err(f) if trip.wrong_menu(f));
    let first = reached_noted(module, went, &notes, account);
    if first.ok || first.harness {
        break 'trip first;
    }
    // A side this account may no longer use is not asked for again.
    if let Some(recorded) = lesson.as_mut().filter(|_| trip.refused).and_then(|l| l.forget_side()) {
        route = recorded;
    }
    log_page(d, &format!("{who}, first try"), &first.detail);
    let reload = load_home_said(d, &route.home, timing, &mut notes).await;
    // Whether the failure is one the area's recorded values may explain.
    let mut explain = false;
    let mut second = if reload.ok {
        // Right after a fresh load the browser sits where a sign-in leaves
        // it: on the path's own first page, there is no going home again.
        let went = go_within(d, &route, TripFrom::SignIn, timing, &mut trip, &mut notes).await;
        note_control(&mut lesson, &mut route, &mut trip);
        if stopped(&went) {
            break 'trip ActionOutcome::failed(super::runner::AFTER_STOP);
        }
        if let Some(lesson) = lesson.as_mut() {
            lesson.went(&trip, &went);
            if went.is_ok() {
                lesson.arrived(&trip, d.home_path(), &mut notes, None);
            }
        }
        let wrong = matches!(&went, Err(f) if trip.wrong_menu(f));
        explain = wrong || trip.refused;
        if let Some(lesson) = lesson.as_mut().filter(|_| wrong) {
            lesson.forget_side();
            // The same way failed twice: now the other ways are tried.
            if first_wrong {
                if let Some(mut out) = lesson.search(d, &mut trip, timing, &first, &mut notes).await {
                    if !stopped_outcome(&out) {
                        super::area_learning::say_used(d, lesson.recorded(), timing, &mut out, false, lesson.first_seen()).await;
                    }
                    break 'trip out;
                }
            }
        }
        reached_noted(module, went, &notes, account)
    } else {
        reached(module, Err(PathFailure { at: Where::Home, reason: reload.detail, harness: reload.harness }))
    };
    if !second.ok {
        second.detail.push_str(TRIED_TWICE);
    }
    if explain {
        // A refused side is named from the way walked.
        let used = lesson.as_ref().filter(|_| !trip.refused).map_or(&route, |l| l.recorded());
        match lesson.as_ref().filter(|_| trip.refused).and_then(|l| l.refused_control()) {
            Some(sentence) => super::area_learning::say(&mut second, &sentence),
            None => super::area_learning::say_used(d, used, timing, &mut second, trip.refused, None).await,
        }
    }
    second
    };
    if let Some(lesson) = lesson.as_ref() {
        lesson.put_back_changed(d, &trip, timing, &mut out).await;
    }
    log_notes(&notes);
    (out, notes)
}

/// Takes in what a go found of the side chosen for a setting's control.
fn note_control(lesson: &mut Option<super::area_learning::Lesson>, route: &mut Route, trip: &mut Trip<'_>) {
    if let Some(lesson) = lesson.as_mut().filter(|_| std::mem::take(&mut trip.control_missing)) {
        *route = lesson.drop_control_side();
    }
    if trip.control_side.is_none() && !trip.seen.settings_seen().is_empty() {
        trip.control_side = trip.seen.side().cloned();
    }
}



fn stopped_outcome(out: &ActionOutcome) -> bool {
    out.detail.starts_with(super::runner::AFTER_STOP)
}

fn stopped(went: &Result<String, PathFailure>) -> bool {
    matches!(went, Err(f) if f.reason == super::runner::AFTER_STOP)
}

fn log_notes(notes: &[String]) {
    for note in notes {
        crate::applog::info(note.clone());
    }
}

/// How a mid-script `sign_in`'s one outcome joins the sign-in to the trip
/// back to the module that follows it, when the trip went well.
pub const THEN: &str = "; then ";

/// How the same outcome reads when the trip back failed: the runner's own
/// sentence first, then the sign-in in brackets closed by `)`. First, so
/// that whether the trip failed is read from where the words sit and never
/// searched for - a sign-in's words can carry a page's dialog, and a page
/// can say anything.
pub const AFTER_SIGN_IN: &str = " (after the sign-in: ";

/// The failed-trip sentence a mid-script `sign_in`'s outcome begins with,
/// when its trip back to the module failed. Only meaningful for an outcome
/// that belongs to a `sign_in` action: anywhere else these words are the
/// page's or the script's (a dialog, a `check_text` value), never the
/// runner's. A failed sign-in's own words always begin with the runner's
/// ("the sign-in page did not open", "sign-in stopped at step"...), so a
/// lookalike further in never counts.
pub fn unreached_after_sign_in(detail: &str) -> Option<&str> {
    detail.starts_with(UNREACHED_PREFIX).then_some(detail)
}

/// A case reason that is about the project's setup (paths, Module field,
/// account), not about the script. A prefix, never a search: a Failed
/// case's reason begins `step N:` and may quote the page, which can say
/// anything.
pub fn is_setup_problem(reason: &str) -> bool {
    reason.starts_with(UNREACHED_PREFIX)
        || reason == NO_MODULE
        || reason == NO_ACCOUNT
        || reason.starts_with(NO_PATH_START)
        || reason.starts_with(UNRECORDED_AREA_START)
}

/// Start of the sentence a saved `navigate` gets while the switch is off.
pub const NO_ADDRESS_PREFIX: &str = "this project does not allow opening pages by address";

pub fn no_address(step: i32) -> String {
    format!(
        "{NO_ADDRESS_PREFIX}: a run starts on the case's module screen - use clicks instead of \"navigate\" (step {step})."
    )
}

/// Whether scripts may open pages by address: the project's saved switch,
/// and never while Auto Test is in Basic mode. The saved value is not
/// changed by Basic, so Advanced brings the person's choice back. Every
/// reader of the switch goes through here.
pub fn direct_urls_allowed(nav: &NavFile, simple: bool) -> bool {
    nav.direct_urls && !simple
}

/// Whether Auto Test is in Basic mode now: its own mode, or the app's Basic
/// mode, which holds Auto Test in Basic.
pub fn simple_now() -> bool {
    let s = crate::app_settings::current();
    s.autorun_mode == Some(crate::app_settings::AutorunMode::Simple) || s.app_simple_mode == Some(true)
}

/// What `auto_run_set_direct_urls` answers while Auto Test is in Basic (the
/// Areas dialog hides the switch there, so a person never sees it).
pub const SIMPLE_NO_ADDRESS_CHANGE: &str = "Switch Auto Test to Advanced to change this.";

/// The same refusal while the app's own Basic mode holds Auto Test in Basic:
/// Advanced is not available then, so the way out is the app setting.
pub const APP_SIMPLE_NO_ADDRESS_CHANGE: &str = "Turn Basic mode off in Settings to change this.";

/// While the switch is off, a script with any `navigate` (absolute or
/// relative) cannot be saved. Names the first case and step it finds.
pub fn check_no_addresses(nav: &NavFile, simple: bool, scripts: &[CaseScript]) -> Result<(), String> {
    if direct_urls_allowed(nav, simple) {
        return Ok(());
    }
    for sc in scripts {
        for step in &sc.steps {
            if step.actions.iter().flat_map(Action::each).any(|a| matches!(a, Action::Navigate { .. } | Action::OpenTab { .. })) {
                return Err(format!("case {}: {}", sc.case_id, no_address(step.step_number)));
            }
        }
    }
    Ok(())
}

/// Every area a script names - its own `area`, and any a `return_to_area`
/// names - must be one the project has recorded: a run
/// would refuse the case anyway, so the script is refused when it is saved,
/// with the names it could have used. No `area`, or a blank one, is "the
/// case's Module" and always passes. Names the first case it finds.
pub fn check_areas(nav: &NavFile, scripts: &[CaseScript]) -> Result<(), String> {
    for sc in scripts {
        // The script's own area, then every area a `return_to_area` in it
        // names - a `when_visible`'s guarded actions included.
        let named = sc.steps.iter().flat_map(|s| s.actions.iter()).flat_map(Action::each).filter_map(Action::area_named);
        for area in sc.area_name().into_iter().chain(named) {
            if find_area(nav, area).is_none() {
                let names: Vec<&str> = nav.modules.iter().map(ModulePath::name).collect();
                let recorded = if names.is_empty() {
                    "no areas are recorded yet".to_string()
                } else {
                    format!("recorded areas: {}", names.join(", "))
                };
                return Err(format!("case {}: {} ({recorded})", sc.case_id, unrecorded_area(area)));
            }
        }
    }
    Ok(())
}

/// The project's rules for a script, against its own file: no address
/// while the switch is off (`check_no_addresses`), only recorded areas
/// (`check_areas`), marks within their limits (`marks::check_saved`), and
/// preconditions that name a flow, a stage and a value the project has
/// (`preconditions::check_saved`), needed records that name saved setups
/// with a database find rule (`needs_records::check_saved`), and a setup and fixture placeholders
/// naming fixtures and outputs the project has (`setup::check_saved`), and the
/// cycle clean-up opt-in with its two placeholders (`seeder::case::check_saved`).
/// The one call every save path makes (the
/// Script editor, a JSON import, the assistant's `save_autorun_script`, a
/// repair included).
pub fn check_project_rules(root: &Path, org: &str, project: &str, scripts: &[CaseScript]) -> Result<(), String> {
    let nav = load_nav(root, org, project)?;
    check_no_addresses(&nav, simple_now(), scripts)?;
    check_areas(&nav, scripts)?;
    super::marks::check_saved(scripts)?;
    super::page_errors::check_saved(scripts)?;
    super::preconditions::check_saved(root, org, project, scripts)?;
    super::needs_records::check_saved(root, org, project, scripts)?;
    super::setup::check_saved_all(root, org, project, scripts)?;
    crate::seeder::case::check_saved_all(scripts)
}

/// What an assistant's guide gains for this project: the module-screen
/// rule while the switch is off, and the recorded areas while there are
/// any. Empty when neither applies.
pub fn guide_section(nav: &NavFile, simple: bool) -> String {
    let mut out = String::new();
    if !direct_urls_allowed(nav, simple) {
        out.push_str(
            "## This project's runs start on the module screen\n\n\
             - The run signs in and goes to the case's module screen before step 1, by the menu path recorded in the app.\n\
             - The script starts there: its first action acts on the module screen.\n\
             - Never use `navigate`. This project refuses to save a script that opens a page by address; reach every other screen with clicks.\n\
             - A `sign_in` action lands on the home page, and the run brings the browser back to the module screen before the next action.\n",
        );
    }
    if !nav.modules.is_empty() {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&areas_section(nav));
    }
    out
}

/// The one rule for a script's `area`, said word for word here and in the
/// guide's "Discovering the app": the save check credits a script only with
/// what was seen in the area it names, so it always names one.
/// `tests/suite/autorun_guide.rs` holds the two texts together.
pub const SET_AREA_RULE: &str = "Set the script's `area` to the area you explored, every time, even when it is the module's default area: a script with no `area` only gets credit for locators not tied to an area.";

/// An area's clicks from the home page in words, in order: its menu path,
/// with no address in it.
pub fn menu_path(clicks: &[Target]) -> String {
    clicks.iter().map(Target::describe).collect::<Vec<_>>().join(", then ")
}

/// The recorded areas, one line each: name - module - the address path it
/// lands on - the menu path from the home page, which a discovery clicks
/// to reach the area.
fn areas_section(nav: &NavFile) -> String {
    let mut out = String::from(
        "## This project's areas\n\n\
         Before step 1 a run signs in and goes to an area by the menu path recorded for it in the app. \
         Each line is one area: its name, the test case Module it belongs to, the address path it lands on, \
         and its menu path: the clicks from the home page, in order. A discovery started with `area` naming a listed area is walked there for you (`at_area`); \r
         to reach another area, or when `at_area` is false, carry out those clicks with `discover_autorun_actions`.\n\n",
    );
    for m in &nav.modules {
        let menu = menu_path(&m.clicks);
        out.push_str(&format!("- {} - {} - {} - menu path: {}\n", m.name(), m.module.trim(), m.arrived, menu));
    }
    out.push_str(&format!(
        "\n- A script with no `area` goes to its module's default area: the area named like the case's Module, or, when none is, the module's only area.\n\
         - {SET_AREA_RULE} Use one of the names above.\n\
         - A script that names an area not listed here is refused when it is saved.\n",
    ));
    out
}

/// `check_path`'s sentence when the browser stopped answering mid sign-in.
pub const SIGN_IN_BROWSER_SILENT: &str =
    "the sign-in did not work: the browser did not respond - try again, and see Settings, Logs if it keeps happening";
/// `check_path`'s sentence when the sign-in itself failed.
pub const SIGN_IN_FAILED: &str =
    "the sign-in did not work: check the account and the sign-in recipe, and see Settings, Logs for the details";

/// The check a path must pass before it is saved, and what Try runs: sign
/// in as `account` in a fresh browser, go home, click each click, and land
/// on `arrived`. Ok carries the path reached; Err is the dialog's sentence.
///
/// The sign-in is cleared with `lease` first (`Held::hold`): an account
/// something else holds is refused at once, with the sentence that says
/// who. The caller keeps `lease` until the check's browser is closed.
///
/// A failed sign-in's own words can name the application's address (a
/// navigate that would not load says which), and the dialog names none: the
/// person gets one of two fixed sentences, chosen by whether the browser or
/// the sign-in failed, and the words go to the log.
pub async fn check_path<D: Driver>(
    d: &mut D,
    root: &Path,
    recipe: &SignInRecipe,
    account: &Account,
    path: &ModulePath,
    timing: &Timing,
    lease: &mut super::lease::Held,
) -> Result<String, String> {
    lease.hold(root, &account.key).await?;
    let signed = super::signin::sign_in(d, root, recipe, account, timing).await;
    if !signed.ok {
        // `sign_in` already hides the password in its detail; hiding it
        // again here keeps the log safe even if that ever changes.
        crate::applog::warn(format!(
            "module path check: signing in as {} did not work: {}",
            account.key,
            super::signin::redact(&signed.detail, account)
        ));
        return Err(if signed.harness { SIGN_IN_BROWSER_SILENT } else { SIGN_IN_FAILED }.to_string());
    }
    go_to_module(d, &Route::new(recipe, path.clone()), TripFrom::SignIn, timing).await.map_err(|f| f.for_dialog())
}
