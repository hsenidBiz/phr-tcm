//! Scripts and runs on disk, under the app's own data directory.

use super::slots::SlotNo;
use super::case_change::WrittenFor;
use super::{unchecked, CaseScript, ClearedDefect, FlakyMark, LocalRun, RunScope, StepScript, SuspectedDefect, Unchecked, UncheckedItem};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// A run id is a filename component, never a path: no separators, no
/// traversal, and short enough to be a sane file on any filesystem.
/// `store::new_run_id()` is the only producer today, but this is the rule
/// every id must satisfy before it reaches the filesystem, wherever it
/// came from - an IPC command's argument, or a caller of `load_run`.
pub fn safe_run_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 200
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// How the app's Auto Test files are laid out on disk.
enum Layout {
    /// `set_root` has not run.
    Unset,
    /// One flat folder: tests, and a session whose update to the
    /// per-environment layout failed (retried on the next start).
    Flat(PathBuf),
    /// `shared` holds the shared stores and `envs/<id>/` one environment's.
    /// `active` is that environment's root once one has been selected.
    PerEnv { shared: PathBuf, active: Option<PathBuf> },
}

/// Where scripts and runs live, remembered process-wide.
///
/// Commands get the path from their `AppHandle`, but the AI bridge has no
/// handle - it is a router, not a Tauri command - and still has to write
/// a script an assistant sends. The app sets this once at startup, the
/// same way `/begin` publishes its plan path, and the bridge reads it.
static ROOT: Mutex<Layout> = Mutex::new(Layout::Unset);

fn layout() -> std::sync::MutexGuard<'static, Layout> {
    ROOT.lock().unwrap_or_else(|e| e.into_inner())
}

/// Called once during app setup, or by a test: one flat folder.
pub fn set_root(root: PathBuf) {
    *layout() = Layout::Flat(root);
}

/// Called during app setup once the per-environment layout is in force.
/// No environment is selected yet; `configured_root` picks the active one.
pub fn set_shared_root(shared: PathBuf) {
    *layout() = Layout::PerEnv { shared, active: None };
}

/// The shared root: the flat folder, or the folder `envs/` sits in.
pub fn shared_root() -> Option<PathBuf> {
    match &*layout() {
        Layout::Unset => None,
        Layout::Flat(root) => Some(root.clone()),
        Layout::PerEnv { shared, .. } => Some(shared.clone()),
    }
}

/// Said when the list of environments cannot be read, so no environment's
/// folder can be chosen. Restarting changes nothing; the log says why.
pub const ENVIRONMENTS_UNREADABLE: &str =
    "the environments could not be read, so Auto Test has no folder to use - see Settings, Logs for why";

/// Said when no environment exists yet: the first list of environments
/// makes Default (with the Company database the person chose), and only
/// then is there a folder to use.
pub const NO_ENVIRONMENT_YET: &str =
    "the environments are not loaded yet - they appear a moment after sign-in, so try again shortly";

/// The environment folder for `env_id` under `shared`, made. Takes no lock:
/// a slow disk must not hold every other reader of the root.
fn make_env_root(shared: &Path, env_id: &str) -> Result<PathBuf, String> {
    if !crate::environments::valid_id(env_id) {
        return Err("that environment is not there any more".to_string());
    }
    let root = crate::autorun::roots::env_root(shared, env_id);
    std::fs::create_dir_all(&root).map_err(|e| {
        crate::applog::warn(format!("auto-run: an environment's folder could not be made: {e}"));
        "that environment's folder could not be made - see Settings, Logs".to_string()
    })?;
    Ok(root)
}

/// Make `env_id` the environment whose root `configured_root` returns, and
/// make its folder. Flat keeps its one folder. Only a real environment
/// (not the seed) can be selected. Nothing changes when it fails.
pub fn select_environment(env_id: &str) -> Result<PathBuf, String> {
    select_inner(env_id, false)
}

/// `select_environment`; with `only_if_unset`, an environment already
/// selected (a switch that got there first) is left alone and returned.
fn select_inner(env_id: &str, only_if_unset: bool) -> Result<PathBuf, String> {
    let shared = match &*layout() {
        Layout::Unset => return Err(crate::commands::autorun::NO_DATA_DIRECTORY.to_string()),
        Layout::Flat(root) => return Ok(root.clone()),
        Layout::PerEnv { shared, .. } => shared.clone(),
    };
    let root = make_env_root(&shared, env_id)?;
    let mut held = layout();
    match &mut *held {
        Layout::PerEnv { shared: now, active } if *now == shared => {
            if only_if_unset {
                if let Some(taken) = active {
                    return Ok(taken.clone());
                }
            }
            *active = Some(root.clone());
            Ok(root)
        }
        // The layout was replaced while the folder was made: the choice is moot.
        Layout::Flat(root) => Ok(root.clone()),
        _ => Err(crate::commands::autorun::NO_DATA_DIRECTORY.to_string()),
    }
}

/// The root the stores read and write, or the sentence that says why there
/// is none: the active environment's under the per-environment layout. A
/// caller with no handle must say so rather than guessing a path and
/// writing somewhere nobody reads. Never makes an environment.
pub fn resolve_root() -> Result<PathBuf, String> {
    let shared = {
        let held = layout();
        match &*held {
            Layout::Unset => return Err(crate::commands::autorun::NO_DATA_DIRECTORY.to_string()),
            Layout::Flat(root) => return Ok(root.clone()),
            Layout::PerEnv { active: Some(root), .. } => return Ok(root.clone()),
            Layout::PerEnv { shared, active: None } => shared.clone(),
        }
    };
    // No lock held here: reading the environments takes their own lock.
    match crate::environments::read_active(&shared) {
        Ok(Some(env)) => select_inner(&env.id, true),
        Ok(None) => Err(NO_ENVIRONMENT_YET.to_string()),
        Err(e) => {
            // Said once per distinct reason, not on every call.
            static LAST: Mutex<String> = Mutex::new(String::new());
            let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
            if *last != e {
                crate::applog::warn(format!("auto-run: the environments could not be read: {e}"));
                *last = e;
            }
            Err(ENVIRONMENTS_UNREADABLE.to_string())
        }
    }
}

/// The root that is selected right now, as it is: nothing is resolved,
/// selected or made, and no other lock is taken. For a caller that may hold
/// the environments lock, where `resolve_root` (which reads the active
/// environment from that file) would wait on itself.
pub fn selected_root() -> Option<PathBuf> {
    match &*layout() {
        Layout::Unset => None,
        Layout::Flat(root) => Some(root.clone()),
        Layout::PerEnv { active, .. } => active.clone(),
    }
}

/// `resolve_root` for a caller with no sentence to give.
pub fn configured_root() -> Option<PathBuf> {
    resolve_root().ok()
}

/// Read the active environment from disk again and select it (after the
/// environments file changed under us, such as a backup import).
pub fn reselect_from_disk() -> Result<Option<PathBuf>, String> {
    let shared = {
        let held = layout();
        match &*held {
            Layout::Unset => return Ok(None),
            Layout::Flat(root) => return Ok(Some(root.clone())),
            Layout::PerEnv { shared, .. } => shared.clone(),
        }
    };
    // Never makes Default: that is the list's job, with the chosen database.
    match crate::environments::read_active(&shared)? {
        Some(env) => select_environment(&env.id).map(Some),
        None => Err(NO_ENVIRONMENT_YET.to_string()),
    }
}

fn scripts_dir(root: &Path) -> PathBuf {
    root.join("scripts")
}

/// Told of every change to the scripts on disk: the store's root and the
/// cases whose script was written or removed.
type ChangeListener = std::sync::Arc<dyn Fn(&Path, &[i32]) + Send + Sync>;

/// Everyone told of a change to the scripts (`on_scripts_changed`). The app
/// adds one at startup that says so to the window, so the Auto Test screen
/// reads a script again whoever changed it: the person, the assistant, or
/// a replay.
static LISTENERS: Mutex<Vec<ChangeListener>> = Mutex::new(Vec::new());

/// Be told of every script written or removed from now on, as the store's
/// root and the cases it touched.
pub fn on_scripts_changed(f: impl Fn(&Path, &[i32]) + Send + Sync + 'static) {
    LISTENERS.lock().unwrap_or_else(|e| e.into_inner()).push(std::sync::Arc::new(f));
}

/// `scripts_changed` for a module beside the store whose own files change
/// what the Auto Test screen shows for a case (the divergences file).
pub fn notify_scripts_changed(root: &Path, case_ids: &[i32]) {
    scripts_changed(root, case_ids)
}

/// Tell every listener that these cases' scripts changed. Nothing is said
/// for no case.
fn scripts_changed(root: &Path, case_ids: &[i32]) {
    if case_ids.is_empty() {
        return;
    }
    // Copied out first: a listener runs with no lock of this module held,
    // so one that registers another or reads the store cannot deadlock.
    let listeners: Vec<ChangeListener> = LISTENERS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for listener in listeners {
        listener(root, case_ids);
    }
}

fn runs_dir(root: &Path) -> PathBuf {
    root.join("runs")
}

/// Epoch milliseconds, which sorts and reads as a time.
pub fn new_run_id() -> String {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default();
    format!("run-{ms}")
}

/// Every write of a script file holds this: a bundle save copies the mark
/// already on disk into what it writes, and `set_suspected_defect` reads,
/// changes and writes one file - either landing between the other's read
/// and write would lose a mark or bring back a cleared one.
fn scripts_lock() -> std::sync::MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    L.lock().unwrap_or_else(|e| e.into_inner())
}

/// The mark on the script already on disk for this case, if any. A file
/// that is missing or unreadable has none: the save about to replace it is
/// the only copy that will be left.
fn mark_on_disk(root: &Path, case_id: i32) -> Option<SuspectedDefect> {
    load_script(root, case_id).ok().flatten().and_then(|s| s.suspected_defect)
}

/// The assistant's cleared mark already on disk for this case, kept by every save like the mark itself.
fn cleared_on_disk(root: &Path, case_id: i32) -> Option<ClearedDefect> {
    load_script(root, case_id).ok().flatten().and_then(|s| s.cleared_defect)
}

/// The person's flaky mark already on disk for this case, kept by every save like the defect mark.
fn flaky_on_disk(root: &Path, case_id: i32) -> Option<FlakyMark> {
    load_script(root, case_id).ok().flatten().and_then(|s| s.flaky)
}

/// A raw write of one script, exactly as given - the mark included. The
/// app's own save paths go through `save_scripts_atomically`, which keeps
/// the mark on disk; this one is for setting up a store by hand.
pub fn save_script(root: &Path, script: &CaseScript) -> Result<(), String> {
    let dir = scripts_dir(root);
    super::roots::create_dir_all(root, &dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(script).map_err(|e| e.to_string())?;
    super::roots::write_bytes(root, &dir.join(format!("case-{}.json", script.case_id)), json.as_bytes())?;
    scripts_changed(root, &[script.case_id]);
    Ok(())
}

/// Why a bundle save failed - so a caller with an HTTP status to pick
/// (the AI bridge) can tell "you sent something invalid" from "the disk
/// said no" without parsing the message text.
#[derive(Debug)]
pub enum SaveScriptsError {
    /// The bundle itself is wrong - a bad id, a duplicate, a script with
    /// no steps. A retry with the same bundle will fail the same way.
    Invalid(String),
    /// The filesystem said no. A retry might succeed.
    Io(String),
    /// A script the save was checked against is no longer the one its
    /// gates read ([`save_scripts_checked`]). `saved_at` is the script's
    /// moment NOW; `None` means it is gone. Reading it again and saving
    /// again is the fix.
    Changed { case_id: i32, saved_at: Option<String> },
    /// A script the save was checked against could not be read at check
    /// time (the file is damaged or the disk said no), so nothing can be
    /// said of whether it changed. Nothing is written; a retry might work.
    Unreadable { case_id: i32 },
    /// The environment was switched while the save was being made, so its
    /// root is no longer the active one. Nothing is written.
    EnvironmentSwitched,
}

impl std::fmt::Display for SaveScriptsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveScriptsError::Invalid(s) | SaveScriptsError::Io(s) => write!(f, "{s}"),
            SaveScriptsError::Changed { case_id, saved_at: Some(t) } => write!(
                f,
                "case {case_id} changed while this save was checked (saved at {t}) - read it again and save again"
            ),
            SaveScriptsError::Changed { case_id, saved_at: None } => write!(
                f,
                "case {case_id} changed while this save was checked (it was deleted) - read it again and save again"
            ),
            SaveScriptsError::Unreadable { case_id } => {
                write!(f, "case {case_id} could not be read while this save was checked - try again")
            }
            SaveScriptsError::EnvironmentSwitched => write!(f, "{}", super::roots::ENVIRONMENT_SWITCHED),
        }
    }
}

impl std::error::Error for SaveScriptsError {}

/// The checks [`save_scripts_atomically`] makes of a bundle before it
/// writes anything, in its order: a real case id, each case once, steps,
/// each step once, a usable account key, a reason for every unchecked
/// step, no sign-in placeholder, and every action valid. Reads nothing.
pub fn check_scripts(scripts: &[CaseScript]) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for sc in scripts {
        if sc.case_id <= 0 {
            return Err(format!(
                "case id {} is not a valid Azure DevOps work item id",
                sc.case_id
            ));
        }
        if !seen.insert(sc.case_id) {
            return Err(format!(
                "case {} appears more than once in this bundle",
                sc.case_id
            ));
        }
        if sc.steps.is_empty() {
            return Err(format!(
                "case {} has no steps - a script that runs nothing cannot be saved",
                sc.case_id
            ));
        }
        {
            let mut seen_steps = std::collections::HashSet::new();
            for step in &sc.steps {
                if !seen_steps.insert(step.step_number) {
                    return Err(format!(
                        "case {}: step {} appears more than once",
                        sc.case_id, step.step_number
                    ));
                }
            }
        }
        check_cleanup(sc)?;
        if let Some(key) = &sc.account {
            if !crate::autorun::accounts::valid_key(key) {
                return Err(format!(
                    "case {}: \"{key}\" is not a usable account key",
                    sc.case_id
                ));
            }
        }
        // The addresses a top-level `remember_url` has noted so far, in the
        // order the case runs. One inside a guard or a component does not
        // count: it may never run.
        let mut noted: std::collections::HashSet<&str> = std::collections::HashSet::new();
        // The same for the texts a top-level `remember_text` has noted.
        let mut noted_texts: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for step in &sc.steps {
            match &step.unchecked {
                None => {}
                Some(Unchecked::Step(reason)) => {
                    if reason.trim().is_empty() {
                        return Err(format!(
                            "case {} step {}: unchecked needs a reason, not an empty string",
                            sc.case_id, step.step_number
                        ));
                    }
                }
                Some(Unchecked::Items(items)) => check_unchecked_items(sc.case_id, step, items)?,
            }
            for (i, action) in step.actions.iter().enumerate() {
                let text = serde_json::to_string(action).unwrap_or_default();
                if crate::autorun::recipe::has_placeholder(&text) {
                    return Err(format!(
                        "case {} step {} action {}: {{{{username}}}} and {{{{password}}}} belong in the project's sign-in recipe, not in a script",
                        sc.case_id, step.step_number, i + 1
                    ));
                }
                // A guard's own validation refuses any check inside it; the sharper sentence for a timing
                // key comes first.
                if matches!(
                    action,
                    crate::browser::actions::Action::WhenVisible { .. }
                        | crate::browser::actions::Action::WhenHidden { .. }
                        | crate::browser::actions::Action::RepeatWhileVisible { .. }
                ) {
                    check_response_timings(sc.case_id, step, i, action)?;
                }
                if let Err(why) = action.validate() {
                    return Err(format!(
                        "case {} step {} action {}: {why}",
                        sc.case_id,
                        step.step_number,
                        i + 1
                    ));
                }
                check_response_timings(sc.case_id, step, i, action)?;
                match action {
                    crate::browser::actions::Action::RememberUrl { name } => {
                        noted.insert(name.as_str());
                    }
                    crate::browser::actions::Action::CheckUrl { same_as: Some(name), .. }
                        if !noted.contains(name.as_str()) =>
                    {
                        return Err(format!(
                            "case {} step {} action {}: check_url same_as \"{name}\" names no address an earlier remember_url of this case notes",
                            sc.case_id,
                            step.step_number,
                            i + 1
                        ));
                    }
                    crate::browser::actions::Action::RememberText { name, .. } => {
                        noted_texts.insert(name.as_str());
                    }
                    crate::browser::actions::Action::ExpectText { same_as: Some(name), .. }
                        if !noted_texts.contains(name.as_str()) =>
                    {
                        return Err(format!(
                            "case {} step {} action {}: expect_text same_as \"{name}\" names no text an earlier remember_text of this case notes",
                            sc.case_id,
                            step.step_number,
                            i + 1
                        ));
                    }
                    crate::browser::actions::Action::ExpectTextMoved { same_as: name, .. }
                        if !noted_texts.contains(name.as_str()) =>
                    {
                        return Err(format!(
                            "case {} step {} action {}: expect_text_moved same_as \"{name}\" names no text an earlier remember_text of this case notes",
                            sc.case_id,
                            step.step_number,
                            i + 1
                        ));
                    }
                    crate::browser::actions::Action::ExpectDatabase { sql, .. } => {
                        for name in crate::autorun::db_check::noted_names(sql) {
                            if !noted_texts.contains(name.as_str()) {
                                return Err(format!(
                                    "case {} step {} action {}: expect_database sql {{{{noted.{name}}}}} names no text an earlier remember_text of this case notes",
                                    sc.case_id,
                                    step.step_number,
                                    i + 1
                                ));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(())
}

/// Whether an `expect_response` carries any of the three timing keys.
fn has_timing_key(a: &crate::browser::actions::Action) -> bool {
    use crate::browser::actions::Action;
    matches!(a, Action::ExpectResponse { not_before_ms, started_within_ms, same_document, .. }
        if not_before_ms.is_some() || started_within_ms.is_some() || *same_document)
}

/// Where `not_before_ms`, `started_within_ms` and `same_document` may go: on an `expect_response` of the
/// step itself (a guard may never run), a timing after an action that sends the request, and
/// `same_document` in a step that loads no new page before the check.
fn check_response_timings(case_id: i32, step: &StepScript, i: usize, action: &crate::browser::actions::Action) -> Result<(), String> {
    use crate::browser::actions::Action;
    let n = step.step_number;
    let at = i + 1;
    let (guard, then) = match action {
        Action::WhenVisible { then, .. } => ("when_visible", then),
        Action::WhenHidden { then, .. } => ("when_hidden", then),
        Action::RepeatWhileVisible { then, .. } => ("repeat_while_visible", then),
        Action::ExpectResponse { .. } => {
            let places: Vec<usize> = (0..step.actions.len()).collect();
            return check_placement(case_id, n, &step.actions, &places, i);
        }
        _ => return Ok(()),
    };
    if then.iter().any(has_timing_key) {
        return Err(format!(
            "case {case_id} step {n} action {at}: not_before_ms, started_within_ms and same_document go on an expect_response of the step itself, not inside {guard}"
        ));
    }
    Ok(())
}

/// The placement rules for the `expect_response` at `actions[i]`: `actions` are the step's, as written or with
/// every component expanded, and `places[j]` is the number (from 0) of the written action `actions[j]` came
/// from, which is what a sentence names.
fn check_placement(case_id: i32, n: i32, actions: &[crate::browser::actions::Action], places: &[usize], i: usize) -> Result<(), String> {
    use crate::browser::actions::Action;
    let Action::ExpectResponse { not_before_ms, started_within_ms, same_document, .. } = &actions[i] else { return Ok(()) };
    let at = places[i] + 1;
    if not_before_ms.is_some() || started_within_ms.is_some() {
        // The action it is timed from is the nearest one before it that can send the request; a guard
        // that may not run cannot be it.
        let from = actions[..i].iter().rev().find(|a| crate::autorun::api_checks::times_from(a));
        if from.is_none_or(|a| matches!(a, Action::WhenVisible { .. } | Action::WhenHidden { .. } | Action::RepeatWhileVisible { .. })) {
            return Err(format!(
                "case {case_id} step {n} action {at}: not_before_ms and started_within_ms time the request from the action before it in its step - put the action that sends it (a fill, a click, a press_key) before this expect_response in the same step"
            ));
        }
    }
    if *same_document {
        let loads = actions[..i].iter().enumerate().find(|(_, a)| {
            matches!(
                a,
                Action::Navigate { .. }
                    | Action::Reload
                    | Action::SignIn { .. }
                    | Action::ReturnToArea { .. }
                    | Action::OpenTab { .. }
                    | Action::SwitchTab { .. }
                    | Action::CloseTab { .. }
            )
        });
        if let Some((j, other)) = loads {
            return Err(format!(
                "case {case_id} step {n} action {at}: same_document checks the step loads no new page, and action {} of this step ({}) does",
                places[j] + 1,
                crate::autorun::patterns::action_kind(other)
            ));
        }
    }
    Ok(())
}

/// The placement rules again, on the steps of `script` named in `only` (every step when `None`) that use a
/// component, with each component expanded: a component that navigates, or that holds only checks, counts as
/// what it runs. A component the file does not hold is left to the checks that name it.
pub fn check_expanded_response_timings(
    script: &CaseScript,
    only: Option<&[i32]>,
    file: &crate::autorun::components::ComponentFile,
) -> Result<(), String> {
    for step in &script.steps {
        if only.is_some_and(|o| !o.contains(&step.step_number)) {
            continue;
        }
        let uses_one = step
            .actions
            .iter()
            .flat_map(crate::browser::actions::Action::each)
            .any(|a| matches!(a, crate::browser::actions::Action::UseComponent { .. }));
        if !uses_one {
            continue;
        }
        let Ok((expanded, places)) = crate::autorun::components::expand_actions(file, &step.actions) else { continue };
        for i in 0..expanded.len() {
            check_placement(script.case_id, step.step_number, &expanded, &places, i)?;
        }
    }
    Ok(())
}

/// The entries of a step's `unchecked` list: at least one and at most
/// `MAX_ITEMS`, each `item` and `why` one non-blank line of at most 200
/// characters, and a `stand_in` naming the kind of one of the step's checks.
fn check_unchecked_items(case_id: i32, step: &StepScript, items: &[UncheckedItem]) -> Result<(), String> {
    let n = step.step_number;
    if items.is_empty() {
        return Err(format!("case {case_id} step {n}: an \"unchecked\" list needs at least one {{ \"item\", \"why\" }}"));
    }
    if items.len() > unchecked::MAX_ITEMS {
        return Err(format!("case {case_id} step {n}: at most {} \"unchecked\" entries", unchecked::MAX_ITEMS));
    }
    let one_line = |s: &str| {
        let t = s.trim();
        !t.is_empty() && t.chars().count() <= 200 && !t.contains(['\n', '\r'])
    };
    if items.iter().any(|e| !one_line(&e.item) || !one_line(&e.why)) {
        return Err(format!(
            "case {case_id} step {n}: each \"unchecked\" entry is {{ \"item\", \"why\" }}, each one line of at most 200 characters"
        ));
    }
    let kinds = super::case_values::check_kinds_of_step(step);
    for e in items {
        if let Some(kind) = &e.stand_in {
            if !kinds.iter().any(|k| k == kind.trim()) {
                return Err(format!(
                    "case {case_id} step {n}: \"stand_in\": \"{kind}\" names no check of this step - name the kind of the check that stands in for \"{}\"",
                    e.item.trim()
                ));
            }
        }
    }
    Ok(())
}

/// A script's clean-up step, if it has one: at most one, the script's last
/// and numbered after every other step, after at least one step of the
/// case, `unchecked` with the reason and checking nothing - its failures
/// never fail the case - but for an `expect_dialog` answering its own
/// Delete's confirm (`checks_in_cleanup`). That it comes right after the
/// case's last step is the floor's (`floor::check_floor`), which knows the
/// case.
fn check_cleanup(sc: &CaseScript) -> Result<(), String> {
    let marked: Vec<i32> = sc.steps.iter().filter(|s| s.cleanup).map(|s| s.step_number).collect();
    if let [first, second, ..] = marked[..] {
        return Err(format!(
            "case {}: steps {first} and {second} are both marked \"cleanup\" - a script has at most one clean-up step",
            sc.case_id
        ));
    }
    let Some(step) = sc.steps.iter().find(|s| s.cleanup) else {
        return Ok(());
    };
    let (id, n) = (sc.case_id, step.step_number);
    if sc.steps.len() == 1 {
        return Err(format!(
            "case {id} step {n}: a script with only a clean-up step runs none of the case - write the case's steps first"
        ));
    }
    let last = sc.steps.last().is_some_and(|s| s.cleanup);
    if !last || sc.steps.iter().any(|s| !s.cleanup && s.step_number >= n) {
        return Err(format!(
            "case {id} step {n}: the clean-up must be the script's last step, numbered after every other step"
        ));
    }
    match &step.unchecked {
        None => {
            return Err(format!(
                "case {id} step {n}: a clean-up step checks nothing, so it needs \"unchecked\" with the reason (what it removes)"
            ));
        }
        Some(Unchecked::Items(_)) => {
            return Err(format!("case {id} step {n}: a clean-up's \"unchecked\" is one sentence saying what it removes"));
        }
        Some(Unchecked::Step(_)) => {}
    }
    if step.actions.iter().any(|a| a.judging().iter().any(|e| super::checks_in_cleanup(e))) {
        return Err(format!(
            "case {id} step {n}: a clean-up step checks nothing - its failures never fail the case, so move the check to a case step (an expect_dialog answering a confirm its own Delete opens is the one it may hold)"
        ));
    }
    Ok(())
}

/// Save a whole bundle of scripts as one unit: every entry lands, or none
/// does. Used by both the AI bridge's `save_autorun_script` and the Auto
/// Run screen's file import - the two places a batch of scripts can
/// arrive from outside the app, and the two places a half-applied batch
/// would leave a tester unable to tell which cases are current.
///
/// Three passes, each touching more than the last, so a bad bundle is
/// caught before the disk sees any of it:
///
/// 1. Validate and serialise every entry. Pure in-memory work - a
///    nonsense case id, a duplicate id, or a script with no steps
///    rejects the whole call without a single byte written.
/// 2. Confirm every target path is actually free to become a file. Still
///    nothing written - this is what keeps an EARLIER entry from landing
///    just because it happened to be processed before a later one that
///    cannot be written (e.g. its filename is already a directory).
/// 3. Write each entry to a temp sibling and rename it into place
///    (`ai_tools::atomic_write`). Each rename is a single filesystem operation - no reader
///    ever sees a half-written case file - and by the time we reach it,
///    pass 2 has already ruled out the one failure mode this bundle
///    format can detect ahead of time.
///
/// Every entry is written with the suspected-defect mark the case's script
/// already has on disk, whatever the entry itself carried: only
/// `set_suspected_defect` changes a mark, so a stale copy from the editor
/// or a file can neither drop one nor bring back one that was cleared.
pub fn save_scripts_atomically(root: &Path, scripts: &[CaseScript]) -> Result<(), SaveScriptsError> {
    let held = scripts_lock();
    write_scripts_held(&held, root, scripts)
}

/// [`save_scripts_atomically`] for a save whose gates read the scripts on
/// disk first (the AI bridge's): under `scripts_lock`, every `(case id,
/// version)` in `read` must still be that script's [`script_version`] -
/// `None` meaning there was no script then, and none now. The first that
/// differs is `Changed` (with the script's `saved_at` now, `None` once it
/// is gone) and nothing is written; a script that cannot be read now is
/// `Unreadable`, also with nothing written. Otherwise it is written exactly
/// as `save_scripts_atomically` writes it.
///
/// Two saves of one case can overlap now that one session's tool calls are
/// answered together: both read the script, both pass their gates against
/// it, and the second to write would replace the first unseen. The gates
/// ran without the lock (they await), so this is the one place that can
/// close that. `scripts_lock` is coordination, not a cache, and is never
/// held across an `.await`.
pub fn save_scripts_checked(
    root: &Path,
    scripts: &[CaseScript],
    read: &[(i32, Option<String>)],
) -> Result<(), SaveScriptsError> {
    save_scripts_settled(root, scripts, read, &[])
}

/// What a bundle save does with what a script on disk keeps of its case,
/// which [`script_version`] leaves out and may have moved since the gates read
/// it: "Script still fits", or a fill.
#[derive(Debug, Clone)]
pub enum RecordRule {
    /// Nothing of the script changes: what is on disk now stays.
    Keep,
    /// A repair worked from this record: refused when it is no longer there.
    Unmoved(Option<WrittenFor>),
}

/// [`save_scripts_checked`], settling each named case's record under the same lock.
pub fn save_scripts_settled(
    root: &Path,
    scripts: &[CaseScript],
    read: &[(i32, Option<String>)],
    records: &[(i32, RecordRule)],
) -> Result<(), SaveScriptsError> {
    let held = scripts_lock();
    for (case_id, was) in read {
        let now = load_script(root, *case_id).map_err(|_| SaveScriptsError::Unreadable { case_id: *case_id })?;
        if now.as_ref().map(script_version) != *was {
            return Err(SaveScriptsError::Changed { case_id: *case_id, saved_at: now.and_then(|s| s.saved_at) });
        }
    }
    let mut settled = scripts.to_vec();
    for (case_id, rule) in records {
        let Some(script) = settled.iter_mut().find(|s| s.case_id == *case_id) else { continue };
        let now = load_script(root, *case_id).map_err(|_| SaveScriptsError::Unreadable { case_id: *case_id })?;
        let Some(now) = now else { continue };
        match rule {
            RecordRule::Keep => script.written_for = now.written_for.or(script.written_for.take()),
            RecordRule::Unmoved(was) if now.written_for != *was => {
                return Err(SaveScriptsError::Changed { case_id: *case_id, saved_at: now.saved_at })
            }
            RecordRule::Unmoved(_) => {}
        }
    }
    write_scripts_held(&held, root, &settled)
}

/// A token for one version of a script, to tell whether it changed between
/// a read and a write: its whole content, except the hashes of its test case
/// (filled in after a save, never an edit) and the two defect marks,
/// which a bundle write re-reads from disk anyway (so a mark set meanwhile
/// is kept and is no reason to refuse). Not just `saved_at`: that is whole
/// seconds, and a run's outcome flips `checked` without moving it. In
/// memory only, never stored: equal only within one build of the app.
pub fn script_version(script: &CaseScript) -> String {
    use std::hash::{Hash, Hasher};
    let whole =
        CaseScript { suspected_defect: None, cleared_defect: None, flaky: None, written_for: None, ..script.clone() };
    let json = serde_json::to_string(&whole).unwrap_or_default();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    json.hash(&mut hasher);
    format!("{:016x}:{}", hasher.finish(), json.len())
}

/// The saved scripts one save request read, as the request is parsed: the
/// first read of each case is its [`script_version`] for
/// [`save_scripts_checked`]. A repair's patch is merged onto the saved
/// script when the request is parsed, before the gates read it again; a
/// later read must not stand in for the one the bundle was built from.
/// Coordination for one request, not a cache: its lock is held only inside
/// a method, never across an `.await`.
#[derive(Default)]
pub struct ScriptReads {
    first: Mutex<Vec<(i32, Option<String>)>>,
}

impl ScriptReads {
    pub fn new() -> Self {
        Self::default()
    }

    /// [`load_script`], noting the version of the first read of this case.
    pub fn load(&self, root: &Path, case_id: i32) -> Result<Option<CaseScript>, String> {
        let script = load_script(root, case_id)?;
        let mut first = self.first.lock().unwrap_or_else(|e| e.into_inner());
        if !first.iter().any(|(id, _)| *id == case_id) {
            first.push((case_id, script.as_ref().map(script_version)));
        }
        Ok(script)
    }

    /// The version this case was first read at, or, for a case nothing read
    /// before, the version of `existing` (what the gates read).
    pub fn first_version(&self, case_id: i32, existing: Option<&CaseScript>) -> Option<String> {
        let first = self.first.lock().unwrap_or_else(|e| e.into_inner());
        match first.iter().find(|(id, _)| *id == case_id) {
            Some((_, version)) => version.clone(),
            None => existing.map(script_version),
        }
    }
}

/// A refusal from the roots module as this save reports it.
fn switched_or_io(e: String) -> SaveScriptsError {
    if e == super::roots::ENVIRONMENT_SWITCHED {
        SaveScriptsError::EnvironmentSwitched
    } else {
        SaveScriptsError::Io(e)
    }
}

/// The writing half of a bundle save, for a caller that holds `scripts_lock`
/// (the guard is the proof).
fn write_scripts_held(
    _held: &std::sync::MutexGuard<'static, ()>,
    root: &Path,
    scripts: &[CaseScript],
) -> Result<(), SaveScriptsError> {
    // Refused before anything is made, so a save from before a switch leaves
    // no folder behind either. Each write below is checked again.
    let dir = scripts_dir(root);
    // The folder is made under the guard too, so a save cannot recreate an
    // environment folder a copy has just set aside.
    super::roots::create_dir_all(root, &dir).map_err(|e| switched_or_io(e.to_string()))?;

    // One moment for the whole bundle: it lands as one unit.
    let saved_at = crate::applog::iso_stamp();

    // Pass 1: validate + serialise.
    check_scripts(scripts).map_err(SaveScriptsError::Invalid)?;
    let mut entries: Vec<(PathBuf, String)> = Vec::with_capacity(scripts.len());
    for sc in scripts {
        // The disk's mark stays only while the script still has its step:
        // a mark on a step that is gone could never label a failure or
        // pass, so it would never clear itself.
        let disk_mark = mark_on_disk(root, sc.case_id).filter(|m| {
            let still_there = sc.steps.iter().any(|s| s.step_number == m.step_number);
            if !still_there {
                crate::applog::info(format!(
                    "Auto Test: the suspected defect at step {} of case {} was dropped because a save removed that step",
                    m.step_number, sc.case_id
                ));
            }
            still_there
        });
        // Every save is stamped with when it happened, whatever it was sent:
        // a later repair reads the test case as of this moment.
        let kept = CaseScript {
            suspected_defect: disk_mark,
            cleared_defect: cleared_on_disk(root, sc.case_id),
            flaky: flaky_on_disk(root, sc.case_id),
            saved_at: Some(saved_at.clone()),
            // A script from before the hashes keeps the time it was written,
            // so a move or a re-save never asks as of the move.
            written_for: sc.written_for.clone().or_else(|| sc.saved_at.clone().map(WrittenFor::unread)),
            ..sc.clone()
        };
        let json = serde_json::to_string_pretty(&kept).map_err(|e| SaveScriptsError::Io(e.to_string()))?;
        entries.push((dir.join(format!("case-{}.json", sc.case_id)), json));
    }

    // Pass 2: every target must be a plain file slot, not something else
    // already occupying that name, checked for the WHOLE bundle before
    // any write.
    for (path, _) in &entries {
        if path.is_dir() {
            return Err(SaveScriptsError::Io(format!(
                "{} exists and is a directory, not a script file",
                path.display()
            )));
        }
    }

    // Pass 3: stage then commit. ONE guard across the whole bundle, so a
    // switch waits for it (or refuses it before the first file): the bundle
    // lands wholly in the environment it was made for, or not at all.
    {
        let held = super::roots::guard(root).map_err(switched_or_io)?;
        for (path, json) in &entries {
            super::roots::write_file_held(&held, path, json).map_err(SaveScriptsError::Io)?;
        }
    }
    let ids: Vec<i32> = scripts.iter().map(|s| s.case_id).collect();
    scripts_changed(root, &ids);
    Ok(())
}

/// Set (`Some`) or remove (`None`) one case's suspected-defect mark, and
/// nothing else: the script's steps, repairs and last repair are written
/// back exactly as they were read. The one way a mark changes - the
/// assistant's `mark_autorun_suspected_defect`, its repair of the marked
/// step, and a person's Clear all come through here. Written to a temp
/// sibling and renamed into place, like a bundle save. Refused for a case
/// with no script on this machine.
pub fn set_suspected_defect(root: &Path, case_id: i32, mark: Option<SuspectedDefect>) -> Result<(), String> {
    let _held = scripts_lock();
    let Some(mut script) = load_script(root, case_id)? else {
        return Err(format!("case {case_id} has no script on this machine"));
    };
    if script.suspected_defect == mark {
        return Ok(());
    }
    // A new mark ends the story of the one the assistant cleared.
    if mark.is_some() {
        script.cleared_defect = None;
    }
    script.suspected_defect = mark;
    write_script(root, &script)
}

/// Change only the hashes a case's script keeps of its test case. With
/// `fill` (an older script's, read as of when it was written) nothing is
/// written over hashes that are already known, or when the script on disk was
/// written at another time than the one asked for. False when nothing was
/// written, a case with no script included.
pub fn set_written_for(root: &Path, case_id: i32, written: WrittenFor, fill: bool) -> Result<bool, String> {
    let _held = scripts_lock();
    let Some(mut script) = load_script(root, case_id)? else { return Ok(false) };
    if fill {
        let on_disk = script.written_for.as_ref();
        let as_of = on_disk.map(|w| &w.as_of).or(script.saved_at.as_ref());
        if on_disk.is_some_and(|w| w.known().is_some()) || as_of != Some(&written.as_of) {
            return Ok(false);
        }
    }
    if script.written_for.as_ref() == Some(&written) {
        return Ok(false);
    }
    script.written_for = Some(written);
    if fill {
        // Nothing of the script changed, and telling of each of hundreds
        // would have the screen read them all again for every one.
        write_script_quietly(root, &script)?;
    } else {
        write_script(root, &script)?;
    }
    Ok(true)
}

/// Set or clear the person's flaky mark on a case's script. Touches nothing else, `saved_at` least of all.
/// Marking a case with no script is refused; clearing the mark of one is not an error.
pub fn set_flaky(root: &Path, case_id: i32, mark: Option<FlakyMark>) -> Result<(), String> {
    let _held = scripts_lock();
    let Some(mut script) = load_script(root, case_id)? else {
        return if mark.is_some() { Err(format!("case {case_id} has no script on this machine")) } else { Ok(()) };
    };
    if script.flaky == mark {
        return Ok(());
    }
    script.flaky = mark;
    write_script(root, &script)
}

/// The ids of the cases whose script carries the flaky mark. A script that does not read has none.
pub fn flaky_marked(root: &Path) -> Vec<i32> {
    let mut ids: Vec<i32> = list_scripts(root).into_iter().filter(|s| s.flaky.is_some()).map(|s| s.case_id).collect();
    ids.sort_unstable();
    ids
}

/// Set whether a case's script counts as checked (`proven`). Does nothing for a case with no script
/// or a flag that already has that value; touches nothing else, `saved_at` least of all.
pub fn set_checked(root: &Path, case_id: i32, checked: bool) -> Result<(), String> {
    let _held = scripts_lock();
    let Some(mut script) = load_script(root, case_id)? else {
        return Ok(());
    };
    if script.checked == checked {
        return Ok(());
    }
    script.checked = checked;
    write_script(root, &script)
}

/// Take `entries` off a case's `unfired_guards`, and nothing else: the script is read again under
/// the scripts lock, so another writer's save is never overwritten by a copy read earlier, and
/// only the entries named go. Says whether the script was written; nothing is written when none
/// of them is on the saved script, or the case has no script here.
pub fn remove_unfired_guards(root: &Path, case_id: i32, entries: &[String]) -> Result<bool, String> {
    let _held = scripts_lock();
    let Some(mut script) = load_script(root, case_id)? else {
        return Ok(false);
    };
    let before = script.unfired_guards.len();
    script.unfired_guards.retain(|e| !entries.contains(e));
    if script.unfired_guards.len() == before {
        return Ok(false);
    }
    write_script(root, &script)?;
    Ok(true)
}

/// Remove a case's mark, but only when the mark on disk is on
/// `step_number`, and say whether it was removed. The check and the write
/// happen together under the scripts lock, so a mark that moved to another
/// step since the caller read it is left alone. `Ok(false)` when there is
/// no mark or it is on another step; an error for a case with no script.
pub fn clear_suspected_defect_at(root: &Path, case_id: i32, step_number: i32) -> Result<bool, String> {
    Ok(clear_mark(root, case_id, Some(step_number), None)?.is_some())
}

/// A person's Clear: remove the case's mark whichever step it is on, and
/// say whether there was one to remove.
pub fn clear_suspected_defect_any(root: &Path, case_id: i32) -> Result<bool, String> {
    Ok(clear_mark(root, case_id, None, None)?.is_some())
}

/// The assistant's Clear on the person's words: the mark goes whichever step it is on, and the script keeps a
/// `ClearedDefect` (the step, `said`, the note, `now_ms`) so the case card can show what the person said.
/// `said` and `note` are stored as given: the caller has scrubbed them. Answers the step the mark was on, or
/// `None` when there was no mark (nothing is written then).
pub fn clear_suspected_defect_with_words(
    root: &Path,
    case_id: i32,
    said: &str,
    note: Option<&str>,
    now_ms: u64,
) -> Result<Option<i32>, String> {
    clear_mark(root, case_id, None, Some((said, note, now_ms)))
}

fn clear_mark(
    root: &Path,
    case_id: i32,
    step_number: Option<i32>,
    words: Option<(&str, Option<&str>, u64)>,
) -> Result<Option<i32>, String> {
    let _held = scripts_lock();
    let Some(mut script) = load_script(root, case_id)? else {
        return Err(format!("case {case_id} has no script on this machine"));
    };
    let step = match &script.suspected_defect {
        Some(d) if step_number.is_none_or(|n| n == d.step_number) => d.step_number,
        _ => return Ok(None),
    };
    script.suspected_defect = None;
    if let Some((said, note, now_ms)) = words {
        script.cleared_defect = Some(ClearedDefect {
            step_number: step,
            said: said.to_string(),
            note: note.map(str::to_string),
            cleared_at: now_ms.to_string(),
        });
    }
    write_script(root, &script)?;
    Ok(Some(step))
}

/// Write one script by a temp sibling and a rename. The caller holds the
/// scripts lock.
fn write_script(root: &Path, script: &CaseScript) -> Result<(), String> {
    write_script_quietly(root, script)?;
    scripts_changed(root, &[script.case_id]);
    Ok(())
}

/// [`write_script`] that tells no listener, for a write that changes nothing
/// a person or an assistant reads.
fn write_script_quietly(root: &Path, script: &CaseScript) -> Result<(), String> {
    let json = serde_json::to_string_pretty(script).map_err(|e| e.to_string())?;
    let path = scripts_dir(root).join(format!("case-{}.json", script.case_id));
    super::roots::write_file(root, &path, &json)
}

/// Every saved script that reads; one that does not is skipped, with a
/// warning that names its file and never what is in it.
pub fn list_scripts(root: &Path) -> Vec<CaseScript> {
    let Ok(entries) = std::fs::read_dir(scripts_dir(root)) else {
        return vec![];
    };
    entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_str().filter(|n| n.starts_with("case-") && n.ends_with(".json"))?.to_string();
            let script = std::fs::read_to_string(e.path())
                .ok()
                .and_then(|s| serde_json::from_str::<CaseScript>(&s).ok());
            // Read on every save's check: each damaged file is said once
            // per run of the app, not once per read.
            if script.is_none() && first_warning_for(&name) {
                crate::applog::warn(format!("Auto Test: the script {name} could not be read, so it was skipped"));
            }
            script
        })
        .collect()
}

/// True the first time it is asked about this script file in this process.
fn first_warning_for(name: &str) -> bool {
    static WARNED: Mutex<Option<std::collections::HashSet<String>>> = Mutex::new(None);
    let mut warned = WARNED.lock().unwrap_or_else(|e| e.into_inner());
    warned.get_or_insert_with(std::collections::HashSet::new).insert(name.to_string())
}

/// `Ok(None)` for a case nobody has scripted yet - that is the normal
/// state of most cases, not an error.
pub fn load_script(root: &Path, case_id: i32) -> Result<Option<CaseScript>, String> {
    let path = scripts_dir(root).join(format!("case-{case_id}.json"));
    match std::fs::read_to_string(&path) {
        Ok(s) => serde_json::from_str(&s)
            .map(Some)
            .map_err(|e| format!("{} is not a readable script: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// One case's answer in `load_scripts`: its script, none, or why its file
/// could not be read.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct ScriptLookup {
    pub case_id: i32,
    pub script: Option<CaseScript>,
    pub error: Option<String>,
}

/// `load_script` for many cases at once, in the order asked. The folder is
/// listed once and only the files in it are opened: on a machine where
/// each open costs milliseconds (a scanner looks at every one), a PBI of
/// hundreds of cases, most without a script, would otherwise open a file
/// per case. One unreadable script answers with its own error and never
/// stops the rest.
pub fn load_scripts(root: &Path, case_ids: &[i32]) -> Vec<ScriptLookup> {
    // `None` when the folder could not be listed for any reason but its
    // absence: then every case is opened, so its own error is the answer.
    let present: Option<std::collections::HashSet<std::ffi::OsString>> = match std::fs::read_dir(scripts_dir(root)) {
        Ok(entries) => Some(entries.flatten().map(|e| e.file_name()).collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Default::default()),
        Err(_) => None,
    };
    case_ids
        .iter()
        .map(|&case_id| {
            let name = format!("case-{case_id}.json");
            let worth_opening = present.as_ref().is_none_or(|p| p.contains(std::ffi::OsStr::new(&name)));
            let (script, error) = if worth_opening {
                match load_script(root, case_id) {
                    Ok(s) => (s, None),
                    Err(e) => (None, Some(e)),
                }
            } else {
                (None, None)
            };
            ScriptLookup { case_id, script, error }
        })
        .collect()
}

pub fn save_run(root: &Path, run: &LocalRun) -> Result<(), String> {
    let dir = runs_dir(root);
    super::roots::create_dir_all(root, &dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(run).map_err(|e| e.to_string())?;
    // Atomic, so a run that was linked into place at the update is replaced
    // rather than rewritten through the link, and a crash never half-writes it.
    super::roots::write_file(root, &dir.join(format!("{}.json", run.id)), &json)
}

/// `save_run`, but refuses to overwrite a run that has already been sent
/// to Azure DevOps (`published` set on disk) with a copy that has lost
/// that fact (`published` unset). A stale review screen - one opened
/// before a send and saved after - must never erase the record that the
/// send happened. Saving the run back WITH its `published` block intact
/// (a note edited after sending) is still allowed, and so is a run that
/// was never published in the first place.
///
/// A run file that exists but cannot be READ (corrupt JSON, a partial
/// write) must refuse too, rather than being treated as "nothing to
/// guard against" - failing open here would let exactly the corruption
/// this guard exists for slip an unpublished copy over a published run
/// whose file merely could not be parsed this time.
pub fn save_run_guarded(root: &Path, run: &LocalRun) -> Result<(), String> {
    if !safe_run_id(&run.id) {
        return Err(format!("run id {:?} is not a safe filename", run.id));
    }
    if run.published.is_none() {
        match load_run(root, &run.id) {
            Ok(Some(existing)) if existing.published.is_some() => {
                return Err(
                    "this run has already been sent to Azure DevOps and can no longer be changed"
                        .to_string(),
                );
            }
            Ok(_) => {}
            Err(e) => {
                return Err(format!(
                    "this run's file on disk could not be read, so it was not overwritten: {e}"
                ));
            }
        }
    }
    save_run(root, run)
}

/// `Ok(None)` for a run id nobody has saved yet. The id is checked with
/// the same rule as a save - this is the id's read-side entry point, and
/// a hostile or buggy value must be rejected before it ever reaches the
/// filesystem, not just when writing.
pub fn load_run(root: &Path, id: &str) -> Result<Option<LocalRun>, String> {
    if !safe_run_id(id) {
        return Err(format!("run id {id:?} is not a safe filename"));
    }
    let path = runs_dir(root).join(format!("{id}.json"));
    match std::fs::read_to_string(&path) {
        Ok(s) => serde_json::from_str(&s)
            .map(Some)
            .map_err(|e| format!("{} is not a readable run: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Newest first. An unreadable file is skipped: one corrupt run must
/// never hide every other run from the results view.
pub fn list_runs(root: &Path) -> Vec<LocalRun> {
    let Ok(entries) = std::fs::read_dir(runs_dir(root)) else {
        return vec![];
    };
    let mut out: Vec<LocalRun> = entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .filter_map(|s| serde_json::from_str::<LocalRun>(&s).ok())
        .collect();
    out.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    out
}

/// How many failure screenshots are kept. They are evidence for the run in
/// front of the person, not an archive - but an unattended run of thirty
/// cases with a picture per step passes 200 on its own, and at JPEG
/// quality 60 a thousand pictures is on the order of 100 MB.
const MAX_SHOTS: usize = 1000;

static SHOT_SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn shots_dir(root: &Path) -> PathBuf {
    root.join("shots")
}

/// The full path of a screenshot, for an assistant: a bare name tells it
/// nothing about where to open the picture, and it has been known to search
/// the whole disk for one. Not checked for existence or for a safe name:
/// the run record keeps the bare name, and this only spells it out.
pub fn shot_path(root: &Path, name: &str) -> PathBuf {
    shots_dir(root).join(name)
}

/// Where every Auto Test browser's downloads go, one folder per run.
fn all_downloads_dir(root: &Path) -> PathBuf {
    root.join("downloads")
}

/// The main supervised browser's folder in `downloads/`; the other slots'
/// are this and `-<number>` (`slot_downloads_folder`).
const SUPERVISED_DOWNLOADS: &str = "supervised";

/// The folder in `downloads/` slot `slot`'s browser saves into: today's
/// `supervised` for main, `supervised-<number>` for the others.
fn slot_downloads_folder(slot: SlotNo) -> String {
    if slot.is_main() {
        SUPERVISED_DOWNLOADS.to_string()
    } else {
        format!("{SUPERVISED_DOWNLOADS}-{}", slot.0)
    }
}

/// Whether `name` is the folder of any slot's supervised browser (matched
/// without regard to case, as Windows matches folder names). No run's
/// folder may be one of these: a browser empties its own when it closes.
fn is_supervised_folder(name: &str) -> bool {
    SlotNo::all().iter().any(|s| name.eq_ignore_ascii_case(&slot_downloads_folder(*s)))
}

/// Where an unattended run's browsers save their downloads, beside the
/// run's screenshots. An id that is not a safe file name (`safe_run_id`)
/// never becomes part of a path: it gets a folder of its own inside
/// `downloads/`, never a supervised browser's (matched without regard to
/// case, as Windows matches folder names).
pub fn downloads_dir(root: &Path, run_id: &str) -> PathBuf {
    let ours = safe_run_id(run_id) && !is_supervised_folder(run_id);
    let folder = if ours { run_id } else { "unnamed-run" };
    all_downloads_dir(root).join(folder)
}

/// Said when a download asked for is not a plain name in the run's own
/// download folder (a path, `..`, another run's file, a link out of it).
pub const NOT_THIS_RUNS_DOWNLOAD: &str = "that file is not one of this run's downloads";

/// Said when a download the run recorded is no longer in its folder.
pub const DOWNLOAD_GONE: &str = "that download is no longer on this machine";

/// A download's name as a run records it: a plain file name, with no
/// separator, no drive or stream colon, not absolute, and not `.` or `..`.
/// Two dots inside a name (`report..csv`) are an ordinary name: with no
/// separator they can lead nowhere.
fn plain_download_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':'])
        && !Path::new(name).is_absolute()
}

/// The file `name` in run `run_id`'s own download folder: the only path
/// Open hands to the default app. Refused with [`NOT_THIS_RUNS_DOWNLOAD`]
/// unless the run id is a run's own (never the supervised folder or the
/// fallback for an unsafe id), the name is plain, and the file, links
/// resolved, sits directly in the run's canonical folder as an ordinary
/// file. [`DOWNLOAD_GONE`] when it is not there.
///
/// The canonical paths are for that check only. What comes back is the
/// plain `downloads_dir(root, run_id).join(name)`: on Windows a canonical
/// path is the verbatim `\\?\C:\...` form, which the shell's opener
/// handles unreliably.
pub fn download_file(root: &Path, run_id: &str, name: &str) -> Result<PathBuf, String> {
    let refused = || NOT_THIS_RUNS_DOWNLOAD.to_string();
    if !safe_run_id(run_id) || is_supervised_folder(run_id) || !plain_download_name(name) {
        return Err(refused());
    }
    let dir = downloads_dir(root, run_id);
    let candidate = dir.join(name);
    if std::fs::symlink_metadata(&candidate).is_err() {
        return Err(DOWNLOAD_GONE.to_string());
    }
    let folder = std::fs::canonicalize(&dir).map_err(|_| refused())?;
    let file = std::fs::canonicalize(&candidate).map_err(|_| refused())?;
    if file.parent() != Some(folder.as_path()) || !std::fs::metadata(&file).is_ok_and(|m| m.is_file()) {
        return Err(refused());
    }
    Ok(candidate)
}

/// The size of one of a run's downloads, `None` when it is not one
/// ([`download_file`]) or is gone.
pub fn download_size(root: &Path, run_id: &str, name: &str) -> Option<u64> {
    download_file(root, run_id, name).ok().and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len())
}

/// Every file in a run's download folder that [`download_file`] would open,
/// with its size, sorted by name. Empty for a run with no folder or an id
/// that is not a run's own.
pub fn download_files(root: &Path, run_id: &str) -> Vec<super::DownloadFile> {
    if !safe_run_id(run_id) || is_supervised_folder(run_id) {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(downloads_dir(root, run_id)) else { return Vec::new() };
    let mut out: Vec<super::DownloadFile> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_string();
            let size = download_size(root, run_id, &name)?;
            Some(super::DownloadFile { name, size: u32::try_from(size).unwrap_or(u32::MAX) })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Where the supervised browser saves its downloads. Emptied when that
/// browser opens and when it closes (`empty_supervised_downloads`).
pub fn supervised_downloads_dir(root: &Path) -> PathBuf {
    supervised_downloads_dir_for(root, SlotNo::MAIN)
}

/// Where slot `slot`'s browser saves its downloads: main's is
/// `supervised_downloads_dir`, slot `n`'s is `downloads/supervised-<n>`.
/// Emptied when that browser opens and when it closes.
pub fn supervised_downloads_dir_for(root: &Path, slot: SlotNo) -> PathBuf {
    all_downloads_dir(root).join(slot_downloads_folder(slot))
}

/// Remove the files the supervised browser downloaded, and return how many
/// went. The same sweep as clearing runs: files only, never through a link.
pub fn empty_supervised_downloads(root: &Path) -> Result<usize, String> {
    sweep_slot_downloads(root, SlotNo::MAIN)
}

/// `empty_supervised_downloads` for slot `slot`'s folder: the other slots'
/// files stay.
pub fn empty_supervised_downloads_for(root: &Path, slot: SlotNo) -> Result<(), String> {
    sweep_slot_downloads(root, slot).map(|_| ())
}

fn sweep_slot_downloads(root: &Path, slot: SlotNo) -> Result<usize, String> {
    let mut problems = Vec::new();
    let removed = sweep_files(&supervised_downloads_dir_for(root, slot), None, &mut problems);
    if problems.is_empty() {
        Ok(removed)
    } else {
        Err(problems.join("; "))
    }
}

/// Every run's downloads: the files in each run's folder (the folder goes
/// too once it is empty), and any file directly in `downloads/`. A link is
/// never followed, a folder nested in a run's is left as it is, and the
/// supervised browser's folder is its own to empty: that browser may still
/// be open and saving into it.
fn sweep_downloads(root: &Path, problems: &mut Vec<String>) {
    let dir = all_downloads_dir(root);
    sweep_files(&dir, None, problems);
    // A link, a missing folder or an unreadable one: `sweep_files` has
    // already skipped it or said so.
    if !std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir() && !is_link(&m)) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    for entry in entries.flatten() {
        if is_supervised_folder(&entry.file_name().to_string_lossy()) {
            continue;
        }
        let path = entry.path();
        // Never through a link: `symlink_metadata` does not follow one, and
        // `is_link` catches a junction too.
        if !std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir() && !is_link(&m)) {
            continue;
        }
        sweep_files(&path, None, problems);
        // Only an empty folder goes: one holding a nested folder stays.
        let _ = std::fs::remove_dir(&path);
    }
}

/// Remove the download folders whose run is gone - its file removed some
/// other way than Clear (by hand, or a run that ended before its file was
/// first saved) - the same way Clear sweeps one: the files directly in it,
/// then the folder once it is empty. A folder whose run file is there
/// stays, and so does the supervised browser's (it has its own sweep), a
/// link, and anything that is not a folder. Returns how many folders went.
///
/// Called as the app starts, before any run can be saving into one. What
/// could not be removed is logged as a count, never a path.
pub fn sweep_orphan_downloads(root: &Path) -> usize {
    let dir = all_downloads_dir(root);
    if !std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir() && !is_link(&m)) {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(&dir) else { return 0 };
    let mut problems = Vec::new();
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if is_supervised_folder(&name) {
            continue;
        }
        let path = entry.path();
        if !std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir() && !is_link(&m)) {
            continue;
        }
        let has_run = safe_run_id(&name) && runs_dir(root).join(format!("{name}.json")).is_file();
        if has_run {
            continue;
        }
        sweep_files(&path, None, &mut problems);
        if std::fs::remove_dir(&path).is_ok() {
            removed += 1;
        }
    }
    if removed > 0 {
        crate::applog::info(format!("auto-run: removed {removed} download folder(s) whose run is gone"));
    }
    if !problems.is_empty() {
        crate::applog::warn(format!(
            "auto-run: {} download file(s) whose run is gone could not be removed",
            problems.len()
        ));
    }
    removed
}

/// Where a run's report page is written - beside the shots it links.
pub fn reports_dir(root: &Path) -> PathBuf {
    root.join("reports")
}

/// `shot-<digits>-<digits>.jpg` and nothing else. The name comes back from
/// the webview, so it is checked, not trusted.
pub fn safe_shot_name(name: &str) -> bool {
    let Some(middle) = name.strip_prefix("shot-").and_then(|n| n.strip_suffix(".jpg")) else {
        return false;
    };
    let mut parts = middle.split('-');
    let ok = |p: Option<&str>| p.is_some_and(|s| !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit()));
    ok(parts.next()) && ok(parts.next()) && parts.next().is_none()
}

/// Whether a screenshot of that name is in the shots folder. Only a name
/// `safe_shot_name` accepts is looked up at all - or one `safe_video_name`
/// does: a failed case's video is kept beside the pictures and linked the
/// same way.
/// It must be a regular file: a name that is a link to somewhere else is not
/// a picture of the run and is never linked.
pub fn shot_exists(root: &Path, name: &str) -> bool {
    (safe_shot_name(name) || safe_video_name(name))
        && std::fs::symlink_metadata(shots_dir(root).join(name)).is_ok_and(|m| m.file_type().is_file())
}

/// Write one screenshot and return its name. It does NOT prune: pruning
/// reads and parses every run on disk, and a run takes a picture per step,
/// so doing it here made a long run pay that cost hundreds of times. The
/// run prunes once, when it ends (`prune_old_shots`).
///
/// Names sort by time: epoch milliseconds, then a zero-padded counter for
/// shots in the same millisecond.
pub fn save_shot(root: &Path, bytes: &[u8]) -> Result<String, String> {
    // Held across the write: a switch waits for it.
    let _held = super::roots::guard(root)?;
    let dir = shots_dir(root);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default();
    // Create-new, so a name that is already there (a clock stepping back)
    // is never written through, whatever it is linked to.
    loop {
        let seq = SHOT_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let name = format!("shot-{ms}-{seq:06}.jpg");
        match std::fs::OpenOptions::new().write(true).create_new(true).open(dir.join(&name)) {
            Ok(mut f) => {
                std::io::Write::write_all(&mut f, bytes).map_err(|e| e.to_string())?;
                return Ok(name);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// Drop the oldest screenshots beyond the newest `MAX_SHOTS`, sparing any
/// an unpublished run still references. Called once when a run ends.
pub fn prune_old_shots(root: &Path) {
    prune_shots_to(root, MAX_SHOTS);
    prune_videos_to(root, MAX_VIDEOS);
}

/// `prune_old_shots` with the budget named. Best effort: a folder that
/// grows a little past `keep` until the next prune is better than losing
/// track of a picture that is on disk (antivirus holding a lock on a
/// just-written file is a real event on this machine).
pub fn prune_shots_to(root: &Path, keep: usize) {
    prune_shots(root, &shots_dir(root), keep);
}

/// Every shot name referenced by a run that has NOT been sent to Azure
/// DevOps yet - pictures a person has not had the chance to review and
/// confirm are evidence, not disposable, no matter how old. A run once it
/// is `published` no longer protects its shots: they already made it into
/// the record Azure DevOps holds (or the problem list says they did not),
/// so keeping them here is no longer the only copy that matters.
fn shots_of_unpublished_runs(root: &Path) -> std::collections::HashSet<String> {
    let mut out = std::collections::HashSet::new();
    for run in list_runs(root) {
        if run.published.is_some() {
            continue;
        }
        for case in &run.cases {
            // The clean-up's pictures are the run's evidence too.
            for step in case.steps.iter().chain(case.cleanup.iter()) {
                if let Some(name) = &step.screenshot {
                    out.insert(name.clone());
                }
                for outcome in &step.outcomes {
                    if let Some(name) = &outcome.screenshot {
                        out.insert(name.clone());
                    }
                }
            }
        }
    }
    out
}

/// Drop the oldest shots beyond `keep`, never one still referenced by an
/// unpublished run's own steps - `keep` is the budget for everything
/// else. Entirely best effort: a listing or delete failure here must
/// never lose track of a screenshot that already made it to disk.
fn prune_shots(root: &Path, dir: &Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let protected = shots_of_unpublished_runs(root);
    let mut all: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| safe_shot_name(n))
        .filter(|n| !protected.contains(n))
        .collect();
    all.sort();
    if all.len() > keep {
        for old in &all[..all.len() - keep] {
            let _ = std::fs::remove_file(dir.join(old));
        }
    }
}

/// How many failed-case videos are kept. A video is evidence like a
/// picture, but a minute of one is megabytes, so the budget is smaller.
const MAX_VIDEOS: usize = 100;

/// The most a video may be to be played in the app or read for a bug.
pub const MAX_VIDEO_BYTES: u64 = 200 * 1024 * 1024;

/// `video-<digits>-<digits>.mp4` and nothing else, the shape of a failed
/// case's video (`save_video`). The name comes back from the webview, so it
/// is checked, not trusted.
pub fn safe_video_name(name: &str) -> bool {
    let Some(middle) = name.strip_prefix("video-").and_then(|n| n.strip_suffix(".mp4")) else {
        return false;
    };
    let mut parts = middle.split('-');
    let ok = |p: Option<&str>| p.is_some_and(|s| !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit()));
    ok(parts.next()) && ok(parts.next()) && parts.next().is_none()
}

/// The full path of a video, spelled out for the report and an assistant;
/// not checked for existence or for a safe name (as `shot_path`).
pub fn video_path(root: &Path, name: &str) -> PathBuf {
    shots_dir(root).join(name)
}

/// Write one failed case's video beside the pictures and return its name,
/// created new the way `save_shot` does. Pruned with the pictures
/// (`prune_old_shots`).
pub fn save_video(root: &Path, bytes: &[u8]) -> Result<String, String> {
    let _held = super::roots::guard(root)?;
    let dir = shots_dir(root);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default();
    loop {
        let seq = SHOT_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let name = format!("video-{ms}-{seq:06}.mp4");
        match std::fs::OpenOptions::new().write(true).create_new(true).open(dir.join(&name)) {
            Ok(mut f) => {
                if let Err(e) = std::io::Write::write_all(&mut f, bytes) {
                    drop(f);
                    let _ = std::fs::remove_file(dir.join(&name));
                    return Err(e.to_string());
                }
                return Ok(name);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// A video's bytes, for playing or saving it. Only a name `safe_video_name`
/// accepts, and only a file no larger than `MAX_VIDEO_BYTES`.
pub fn load_video(root: &Path, name: &str) -> Result<Vec<u8>, String> {
    if super::recordings::safe_recording_name(name) {
        return super::recordings::load(root, name);
    }
    if !safe_video_name(name) {
        return Err("that is not a video name".to_string());
    }
    let path = shots_dir(root).join(name);
    let meta = std::fs::symlink_metadata(&path).map_err(|_| "that video is gone".to_string())?;
    if !meta.file_type().is_file() {
        return Err("that video is gone".to_string());
    }
    if meta.len() > MAX_VIDEO_BYTES {
        return Err("that video is too large to open here".to_string());
    }
    std::fs::read(&path).map_err(|_| "that video is gone".to_string())
}

/// A video's size in bytes, or `None` when it is not on this machine.
pub fn video_size(root: &Path, name: &str) -> Option<u64> {
    if super::recordings::safe_recording_name(name) {
        return super::recordings::size(root, name);
    }
    if !safe_video_name(name) {
        return None;
    }
    let meta = std::fs::symlink_metadata(shots_dir(root).join(name)).ok()?;
    meta.file_type().is_file().then_some(meta.len())
}

/// Drop the oldest videos beyond the newest `keep`, never one an
/// unpublished run still names (as `prune_shots`).
pub fn prune_videos_to(root: &Path, keep: usize) {
    let dir = shots_dir(root);
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    let protected: std::collections::HashSet<String> = list_runs(root)
        .into_iter()
        .filter(|r| r.published.is_none())
        .flat_map(|r| r.cases)
        .filter_map(|c| c.video)
        .collect();
    let mut all: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| safe_video_name(n))
        .filter(|n| !protected.contains(n))
        .collect();
    all.sort();
    if all.len() > keep {
        for old in &all[..all.len() - keep] {
            let _ = std::fs::remove_file(dir.join(old));
        }
    }
}

/// Delete a video that was written but is not kept (its case's record does
/// not name it). Best effort.
pub fn discard_video(root: &Path, name: &str) {
    if !safe_video_name(name) {
        return;
    }
    // Held across the removal: a switch waits for it, and a root that has
    // stopped being the active one's is left alone.
    let Ok(_held) = super::roots::guard(root) else { return };
    let _ = std::fs::remove_file(shots_dir(root).join(name));
}

pub fn load_shot(root: &Path, name: &str) -> Result<Vec<u8>, String> {
    if !safe_shot_name(name) {
        return Err(format!("{name:?} is not a screenshot name"));
    }
    std::fs::read(shots_dir(root).join(name)).map_err(|e| format!("that screenshot is gone: {e}"))
}

/// Delete the named cases' scripts from this machine. A case with no
/// script file is not an error - the whole point of "clear scripts" is
/// that a case nobody has scripted yet is left exactly as it was. Returns
/// how many files were actually removed, so the caller can report a
/// truthful count rather than just "done".
///
/// Any other I/O error stops the sweep and is returned as-is, naming the
/// first case that failed - the same shape every other store function
/// here uses, and there is no atomicity to preserve across independent
/// per-case files the way there is for a script bundle.
pub fn clear_scripts(root: &Path, case_ids: &[i32]) -> Result<usize, String> {
    // Under the scripts lock: a mark being set loads, then renames a new
    // file into place, and a delete landing between would be undone.
    let _held = scripts_lock();
    let dir = scripts_dir(root);
    // A clear aimed at a root that stopped being the active environment's
    // removes nothing; each removal below is checked again.
    super::roots::guard(root).map(drop)?;
    let mut removed: Vec<i32> = vec![];
    for id in case_ids {
        let path = dir.join(format!("case-{id}.json"));
        match super::roots::remove_file(root, &path) {
            Ok(()) => removed.push(*id),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                scripts_changed(root, &removed);
                // A refusal is already a sentence; an I/O error names the file.
                if e.raw_os_error().is_none() {
                    return Err(e.to_string());
                }
                return Err(format!("could not remove {}: {e}", path.display()));
            }
        }
        // A replay kept for the case goes with its script.
        super::replay_record::forget(root, *id);
    }
    scripts_changed(root, &removed);
    Ok(removed.len())
}

/// Where a deleted script is kept aside: beside the scripts, never among
/// them, so nothing that lists or runs scripts sees it.
fn deleted_dir(root: &Path) -> PathBuf {
    root.join("deleted-scripts")
}

/// How long a deleted script is kept aside before it is purged.
pub const DELETED_KEPT_DAYS: u64 = 30;

pub const DAY_MS: u64 = 86_400_000;

/// The cases a replay is running right now: a replay to a step, a case of
/// an unattended run, or the case a watched step-by-step run is on. Their
/// scripts are not deleted under them.
static REPLAYING: Mutex<Vec<i32>> = Mutex::new(Vec::new());

/// A case being replayed, for as long as this is held (`replaying`).
pub struct Replaying(i32);

impl Replaying {
    /// The case it holds.
    pub fn case_id(&self) -> i32 {
        self.0
    }
}

/// Note that case `case_id` is being replayed until the value is dropped.
///
/// Taken under the scripts lock, so it and a delete are one after the
/// other: a delete that got in first has already moved the script aside
/// (the replay then finds none), and one that comes after is refused.
/// Take it before the script is read.
pub fn replaying(case_id: i32) -> Replaying {
    let _held = scripts_lock();
    REPLAYING.lock().unwrap_or_else(|e| e.into_inner()).push(case_id);
    Replaying(case_id)
}

impl Drop for Replaying {
    fn drop(&mut self) {
        let mut going = REPLAYING.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(at) = going.iter().position(|id| *id == self.0) {
            going.remove(at);
        }
    }
}

/// Is case `case_id` being replayed right now?
pub fn is_replaying(case_id: i32) -> bool {
    REPLAYING.lock().unwrap_or_else(|e| e.into_inner()).contains(&case_id)
}

/// Said when a delete is asked for while the case is being replayed.
pub fn replaying_refusal(case_id: i32) -> String {
    format!("case {case_id} is being replayed right now - wait for its replay or run to end, then delete its script")
}

/// Said when a delete names a case with no script on this machine.
pub fn no_script(case_id: i32) -> String {
    format!("case {case_id} has no script on this machine")
}

/// Delete case `case_id`'s script: it is moved aside, out of the scripts,
/// into the deleted-scripts folder beside them under a name that carries
/// the deletion time (`now_ms`), and purged from there after
/// `DELETED_KEPT_DAYS` (`purge_deleted_scripts`). A replay kept for the case
/// goes with it, as with Clear scripts. Refused while the case is being
/// replayed (`is_replaying`) and for a case with no script. A local file
/// move only. Answers the name it was kept under.
pub fn delete_script(root: &Path, case_id: i32, now_ms: u64) -> Result<String, String> {
    let _held = scripts_lock();
    if is_replaying(case_id) {
        return Err(replaying_refusal(case_id));
    }
    let from = scripts_dir(root).join(format!("case-{case_id}.json"));
    if !from.is_file() {
        return Err(no_script(case_id));
    }
    let aside = deleted_dir(root);
    super::roots::create_dir_all(root, &aside).map_err(|e| format!("the script could not be kept aside: {e}"))?;
    // Two deletes of one case in the same millisecond still keep both.
    let mut stamp = now_ms;
    let to = loop {
        let to = aside.join(format!("case-{case_id}-deleted-{stamp}.json"));
        if !to.exists() {
            break to;
        }
        stamp += 1;
    };
    {
        let _held = super::roots::guard(root)?;
        std::fs::rename(&from, &to).map_err(|e| format!("the script could not be kept aside: {e}"))?;
    }
    super::replay_record::forget(root, case_id);
    scripts_changed(root, &[case_id]);
    Ok(to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
}

/// When a script kept aside was deleted, read from its name
/// (`case-<id>-deleted-<ms>.json`). `None` for any other name: a file this
/// store did not name is never purged.
pub fn deleted_at(name: &str) -> Option<u64> {
    let rest = name.strip_prefix("case-")?.strip_suffix(".json")?;
    let (id, ms) = rest.split_once("-deleted-")?;
    id.parse::<i32>().ok()?;
    ms.parse().ok()
}

/// Remove every script kept aside more than `DELETED_KEPT_DAYS` before
/// `now_ms`, and say how many went. Run when the app starts and before each
/// delete. Anything else in the folder is left alone.
pub fn purge_deleted_scripts(root: &Path, now_ms: u64) -> usize {
    let Ok(entries) = std::fs::read_dir(deleted_dir(root)) else {
        return 0;
    };
    let kept_for = DELETED_KEPT_DAYS * DAY_MS;
    let mut purged = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(at) = deleted_at(&name) else { continue };
        if now_ms.saturating_sub(at) > kept_for {
            match std::fs::remove_file(entry.path()) {
                Ok(()) => purged += 1,
                Err(e) => crate::applog::warn(format!("Auto Test: the deleted script {name} could not be purged: {e}")),
            }
        }
    }
    purged
}

/// Delete every saved run, and every screenshot and download with it -
/// including runs that were already sent to Azure DevOps. The record Azure DevOps holds
/// is the durable one; the confirm the screen shows before calling this
/// says so. Returns the number of RUN files removed (not shots - a single
/// run's evidence can be many pictures, and that count would not mean
/// anything to the person reading the toast).
///
/// An empty or missing root removes nothing and returns 0, the same as
/// `list_runs` reads nothing back from one - but a directory that exists
/// and cannot be listed (permissions, or a file sitting where `runs/`
/// should be) is a real failure, reported rather than swallowed as zero.
pub fn clear_runs(root: &Path) -> Result<usize, String> {
    // Every pass runs even if an earlier one failed, so a partial clear is
    // finished as far as it can be and then reported - never half done with
    // no sign of it.
    let mut problems: Vec<String> = Vec::new();
    let removed = sweep_files(&runs_dir(root), Some("json"), &mut problems);
    sweep_files(&shots_dir(root), None, &mut problems);
    // The reports opened from those runs go too: they name the cases and
    // link pictures that are now gone.
    sweep_files(&reports_dir(root), None, &mut problems);
    // And the files the runs' browsers downloaded.
    sweep_downloads(root, &mut problems);
    // And the failing replays kept beside the runs: with the runs gone one
    // would become its case's newest word, pointing at a removed picture.
    sweep_files(&super::replay_record::dir(root), None, &mut problems);
    if problems.is_empty() {
        Ok(removed)
    } else {
        Err(problems.join("; "))
    }
}

/// Whether `path` is itself a link (a symlink or, on Windows, a junction or
/// any other reparse point) - never followed.
fn is_link(meta: &std::fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

/// Remove the regular files directly in `dir` (only those with extension
/// `only_ext`, when given) and return how many went. Nothing else is
/// touched: a folder in it, a link (never followed, never removed) and
/// anything outside it stay, and a `dir` that is itself a link is skipped
/// whole - what it points at is not ours to clear. A missing `dir` is
/// nothing to do; one that cannot be read, or a file that cannot be
/// removed, is added to `problems` and the sweep goes on.
fn sweep_files(dir: &Path, only_ext: Option<&str>, problems: &mut Vec<String>) -> usize {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) if is_link(&meta) => return 0,
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return 0,
        Err(e) => {
            problems.push(format!("could not read {}: {e}", dir.display()));
            return 0;
        }
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            problems.push(format!("could not read {}: {e}", dir.display()));
            return 0;
        }
    };
    let mut removed = 0usize;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                problems.push(format!("could not read an entry of {}: {e}", dir.display()));
                continue;
            }
        };
        let path = entry.path();
        // `DirEntry::file_type` does not follow links.
        match entry.file_type() {
            Ok(t) if t.is_file() => {}
            Ok(_) => continue,
            Err(e) => {
                problems.push(format!("could not read {}: {e}", path.display()));
                continue;
            }
        }
        if let Some(ext) = only_ext {
            if !path.extension().is_some_and(|x| x == ext) {
                continue;
            }
        }
        match std::fs::remove_file(&path) {
            Ok(()) => removed += 1,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => problems.push(format!("could not remove {}: {e}", path.display())),
        }
    }
    removed
}

/// The file that remembers the browser last chosen for Auto Test.
const LAST_BROWSER: &str = "last-browser.txt";

/// The browser last chosen for Auto Test - in the supervised pane's Open
/// browser or the unattended run's dialog - by name (`edge` or `chrome`).
/// `edge` when none was chosen yet, or the file cannot be read. A replay
/// to a step that finds no browser open opens this one.
pub fn last_browser(root: &Path) -> String {
    let name = std::fs::read_to_string(crate::autorun::roots::shared_of(root).join(LAST_BROWSER)).unwrap_or_default();
    browser_name(&name)
}

/// Remember `name` as the browser last chosen. Best effort: a choice that
/// cannot be written is logged, and the next replay opens Edge.
pub fn remember_browser(root: &Path, name: &str) {
    let shared = crate::autorun::roots::shared_of(root);
    let written = std::fs::create_dir_all(&shared)
        .map_err(|e| e.to_string())
        .and_then(|()| crate::ai_tools::atomic_write(&shared.join(LAST_BROWSER), &browser_name(name))); // outside the Auto Test root
    if let Err(e) = written {
        crate::applog::warn(format!("auto-run: the browser chosen could not be remembered: {e}"));
    }
}

/// A browser's stored name, as `Browser::from_name` reads it.
fn browser_name(name: &str) -> String {
    match crate::browser::launch::Browser::from_name(name) {
        crate::browser::launch::Browser::Chrome => "chrome",
        crate::browser::launch::Browser::Edge => "edge",
    }
    .to_string()
}

/// Where Auto Test's own order for each run scope lives:
/// `orders/<pbi id>.json` for a PBI (the path orders have always had) and
/// `orders/suite-<plan>-<suite>.json` for a test suite.
fn order_path(root: &Path, scope: &RunScope) -> PathBuf {
    match scope {
        RunScope::Pbi(pbi_id) => root.join("orders").join(format!("{pbi_id}.json")),
        RunScope::Suite(r) => root.join("orders").join(format!("suite-{}-{}.json", r.plan_id, r.suite_id)),
    }
}

/// How a scope reads in a log line (ids only).
fn scope_label(scope: &RunScope) -> String {
    match scope {
        RunScope::Pbi(id) => format!("PBI {id}"),
        RunScope::Suite(r) => format!("suite {} of plan {}", r.suite_id, r.plan_id),
    }
}

/// Auto Test's own order for a PBI, as stored.
#[derive(serde::Serialize, serde::Deserialize)]
struct SavedOrder {
    case_ids: Vec<i32>,
}

/// Auto Test's own execution order for a PBI on this machine, or `None`
/// when there is none. It is separate from Run Tests' order. A file that
/// cannot be read, or holds no cases, is no order: it is logged, and the
/// suggested order is used.
pub fn load_order(root: &Path, scope: impl Into<RunScope>) -> Option<Vec<i32>> {
    let scope: RunScope = scope.into();
    let path = order_path(root, &scope);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            crate::applog::warn(format!("auto-run: the order for {} could not be read: {e}", scope_label(&scope)));
            return None;
        }
    };
    match serde_json::from_str::<SavedOrder>(text.trim_start_matches('\u{feff}')) {
        Ok(saved) if !saved.case_ids.is_empty() => Some(saved.case_ids),
        Ok(_) => None,
        Err(e) => {
            crate::applog::warn(format!("auto-run: the order for {} is not readable: {e}", scope_label(&scope)));
            None
        }
    }
}

/// Save Auto Test's own order for a PBI, each case once where it first
/// appears. Written by a temporary file and a rename, so a reader never
/// sees half of it. An empty order is refused: clearing is `clear_order`.
pub fn save_order(root: &Path, scope: impl Into<RunScope>, case_ids: &[i32]) -> Result<(), String> {
    super::roots::guard(root).map(drop)?;
    let mut ids: Vec<i32> = Vec::with_capacity(case_ids.len());
    for id in case_ids {
        if !ids.contains(id) {
            ids.push(*id);
        }
    }
    if ids.is_empty() {
        return Err("an order needs at least one case".to_string());
    }
    let scope: RunScope = scope.into();
    let path = order_path(root, &scope);
    // The raw error names the profile folder: it goes to the log, and the
    // caller gets a sentence without it.
    let not_saved = |e: String| {
        crate::applog::warn(format!("auto-run: the order for {} could not be saved to {}: {e}", scope_label(&scope), path.display()));
        ORDER_NOT_SAVED.to_string()
    };
    if let Some(dir) = path.parent() {
        // Under the guard: a folder made for a root that stopped being the
        // active one (or while a copy has the environment) is refused.
        match super::roots::create_dir_all(root, dir) {
            Err(e) if e.to_string() == super::roots::ENVIRONMENT_SWITCHED => return Err(e.to_string()),
            other => other.map_err(|e| not_saved(e.to_string()))?,
        }
    }
    let json = serde_json::to_string_pretty(&SavedOrder { case_ids: ids }).map_err(|e| not_saved(e.to_string()))?;
    match super::roots::write_file(root, &path, &json) {
        // Not a disk failure: nothing to look up in the log.
        Err(e) if e == super::roots::ENVIRONMENT_SWITCHED => Err(e),
        other => other.map_err(not_saved),
    }
}

/// Said when an order could not be written; the details are in the log.
pub const ORDER_NOT_SAVED: &str = "the order could not be saved - see Settings, Logs";
/// Said when an order could not be removed; the details are in the log.
pub const ORDER_NOT_CLEARED: &str = "the saved order could not be removed - see Settings, Logs";

/// `ordered` (some of a PBI's cases, in their new order) laid over the
/// order `existing` already holds: the ids `existing` has take the places
/// those ids held in it, in their new order, every other id of `existing`
/// stays where it was, and ids `existing` lacks go at the end. Each id once.
pub fn merge_order(existing: &[i32], ordered: &[i32]) -> Vec<i32> {
    let mut sub: Vec<i32> = Vec::with_capacity(ordered.len());
    for id in ordered {
        if !sub.contains(id) {
            sub.push(*id);
        }
    }
    let mut out: Vec<i32> = Vec::with_capacity(existing.len() + sub.len());
    let mut held = sub.iter().filter(|id| existing.contains(id));
    // A saved order holds each id once (`save_order`); a hand-edited one
    // that repeats one keeps the first place only.
    let mut seen: Vec<i32> = Vec::with_capacity(existing.len());
    for id in existing {
        if seen.contains(id) {
            continue;
        }
        seen.push(*id);
        if sub.contains(id) {
            if let Some(next) = held.next() {
                out.push(*next);
            }
        } else {
            out.push(*id);
        }
    }
    out.extend(sub.iter().filter(|id| !existing.contains(id)));
    out
}

/// `given` first, then every id of `existing` that `given` does not list,
/// in `existing`'s order: what `set_autorun_order` with `mode: "append"`
/// saves. Each id once.
pub fn append_order(existing: &[i32], given: &[i32]) -> Vec<i32> {
    let mut out: Vec<i32> = Vec::with_capacity(existing.len() + given.len());
    for id in given.iter().chain(existing) {
        if !out.contains(id) {
            out.push(*id);
        }
    }
    out
}

/// Save the order the person set in the Execution order dialog, which may
/// be only the cases ticked now: merged into the PBI's saved order
/// (`merge_order`) so the rest of it is kept. With no saved order, it is
/// saved as given.
pub fn save_order_merged(root: &Path, scope: impl Into<RunScope>, case_ids: &[i32]) -> Result<(), String> {
    let scope: RunScope = scope.into();
    with_order_locked(|| match load_order(root, scope.clone()) {
        Some(existing) => save_order(root, scope.clone(), &merge_order(&existing, case_ids)),
        None => save_order(root, scope.clone(), case_ids),
    })
}

/// Every read-change-write of an order file holds this: two assistants (or
/// an assistant and the person) saving the order of one PBI at once would
/// each read the same order, and the later save would drop the earlier
/// one's cases. It is coordination, not a cache, and is never held across an
/// await. Not reentrant: `f` must not call `save_order_merged`.
pub fn with_order_locked<R>(f: impl FnOnce() -> R) -> R {
    static L: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one_at_a_time = L.lock().unwrap_or_else(|e| e.into_inner());
    f()
}

/// Remove Auto Test's own order for a PBI, so the suggested order is used
/// again. Only that one file goes; a PBI with no order is left as it is.
pub fn clear_order(root: &Path, scope: impl Into<RunScope>) -> Result<(), String> {
    let scope: RunScope = scope.into();
    let path = order_path(root, &scope);
    // Under the order lock, so a clear cannot land between an append's read
    // and its write and then be written back over.
    with_order_locked(|| match super::roots::remove_file(root, &path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        // Not a disk failure: nothing to look up in the log.
        Err(e) if e.to_string() == super::roots::ENVIRONMENT_SWITCHED => Err(e.to_string()),
        Err(e) => {
            crate::applog::warn(format!("auto-run: the order for {} could not be removed from {}: {e}", scope_label(&scope), path.display()));
            Err(ORDER_NOT_CLEARED.to_string())
        }
    })
}
