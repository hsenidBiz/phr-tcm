//! IPC surface for the AI-tool detect/register feature: `detect_ai_tools`
//! reads real home/appdata dirs + PATH; `register_ai_tool` writes the real
//! config files (or shells out to the `claude` CLI for claude-code). All
//! parsing/merging logic lives in `crate::ai_tools` and is unit-tested there
//! against injected paths - this file is intentionally thin I/O plumbing.

use std::path::PathBuf;
use std::process::Command;

use tauri::State;

use crate::ai_tools::{
    atomic_write, command_dir, command_files_in, config_carries, config_for, detect_in, is_installed,
    legacy_command_path, merge_entry, migrate_claude_permissions, migrate_cursor_permissions,
    project_command_dir, agent_dir, project_agent_dir, AGENT_PREFIX,
    remove_entry, remove_legacy_command, set_claude_allow, set_cursor_allow, superseded_by,
    tcm_server, plan_allow_with, AllowPlan, AllowState, DetectedTool, McpServer, ToolSpec, CLAUDE_API_TEMPLATE_RULES,
    CLAUDE_AUTORUN_RULES, CLAUDE_DB_RULES, CLAUDE_SKILL_RULES, CURSOR_SKILL_ENTRIES, CURSOR_API_TEMPLATE_ENTRIES, CURSOR_AUTORUN_ENTRIES, CURSOR_DB_ENTRIES,
    COMMAND_MARKER, LEGACY_DB_SERVER, MANAGED_SERVERS, TCM_SERVER, TOOL_SPECS,
};
use crate::ai_tools::{
    clear_mcpjson_approvals, local_carries, merge_local_entry, remove_local_entry,
};
use crate::allow_record::{scope_key, AllowRecord};
use crate::autorun::pw_rules::without_read_dates;
use crate::db::credentials::{self, DbCredentialsForm, DbDatabase, DbSecrets};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn home_dir() -> String {
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_default()
}

fn appdata_dir() -> String {
    std::env::var("APPDATA").unwrap_or_default()
}

/// `where <cmd>` on Windows - exits 0 with a match on stdout, non-zero
/// when nothing is found. Runs with no console window flash.
fn is_on_path(cmd: &str) -> bool {
    let mut command = Command::new("where");
    command.arg(cmd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.output().map(|o| o.status.success()).unwrap_or(false)
}

/// `claude` as PATH resolves it. `where` honours PATHEXT, so this finds the
/// npm `.cmd` shim as well as a native `.exe`; `Command::new("claude")`
/// alone would only look for `claude.exe`. Falls back to the bare name so
/// the spawn fails with "not found" rather than something stranger.
fn claude_on_path() -> PathBuf {
    let mut command = Command::new("where");
    command.arg("claude");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(str::trim)
                .find(|l| {
                    let l = l.to_ascii_lowercase();
                    l.ends_with(".exe") || l.ends_with(".cmd") || l.ends_with(".bat")
                })
                .map(PathBuf::from)
        })
        .unwrap_or_else(|| PathBuf::from("claude"))
}

/// A trimmed, non-empty working directory, or None.
fn root_of(working_dir: Option<&str>) -> Option<&str> {
    working_dir.map(str::trim).filter(|s| !s.is_empty())
}

#[tauri::command(async)]
#[specta::specta]
pub fn detect_ai_tools(working_dir: Option<String>) -> Vec<DetectedTool> {
    detect_in(&home_dir(), &appdata_dir(), &is_on_path, root_of(working_dir.as_deref()))
}

/// `disabled_tools` is the AI Bridge tab's current on/off set: registering
/// writes the repository's command files, and writing them from an empty
/// set would hand back the commands for tools the user has switched off.
///
/// Registering shells out (`claude mcp add`), looks for programs on PATH and
/// writes the tools' settings files, so it runs on a blocking thread, not
/// the main one.
#[tauri::command]
#[specta::specta]
pub async fn register_ai_tool(
    app: tauri::AppHandle,
    id: String,
    working_dir: Option<String>,
    disabled_tools: Vec<String>,
    global: bool,
) -> Result<(), String> {
    not_in_dev()?;
    let root = super::autorun::root(&app).ok();
    let job = tauri::async_runtime::spawn_blocking(move || {
        register_and_allow(&id, working_dir.as_deref(), disabled_tools, global, root.as_deref())
    });
    job.await.unwrap_or_else(|e| {
        crate::applog::warn(format!("registering an AI tool stopped early: {e}"));
        Err("The tool could not be registered. Settings → Logs has the details.".to_string())
    })
}

/// `register_ai_tool`'s work: register, then give the tool its "always
/// allow". `root` is the app's data folder (None: it could not be found, and
/// the allow rules are left for the next sync).
pub fn register_and_allow(
    id: &str,
    working_dir: Option<&str>,
    disabled_tools: Vec<String>,
    global: bool,
    root: Option<&std::path::Path>,
) -> Result<(), String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("failed to resolve current exe: {e}"))?
        .to_string_lossy()
        .to_string();
    // Basic mode's hidden tools lose their commands too, as a switched-off tool does.
    let disabled_tools = crate::simple_view::disabled_now(&disabled_tools);
    register_server(id, &tcm_server(&exe), working_dir, &disabled_tools, global)?;
    // A tool registered gets its own "always allow" for what the app lets
    // run unasked right now - the database tools while the active
    // environment runs changes without asking, the Auto Test and API
    // template tools while their modules are on - the same as the ones
    // registered before. Best-effort: the registration worked.
    if let Some(root) = root {
        log_allow_outcomes(&sync_allow_rules_in(root, working_dir, &ToolHome::real(), Some(disabled_tools)));
    }
    Ok(())
}

/// What switching "Run database changes without asking" did for one
/// registered tool.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct AutoApproveOutcome {
    /// The tool's name as the AI Bridge tab shows it.
    pub tool: String,
    /// The tool's own "always allow" for `db_query` was written (or taken
    /// out, switching off).
    pub applied: bool,
    /// What the person has to do in the tool itself: when the app could
    /// not set it, why a write failed, or - set or not - a setting of the
    /// tool's own it also depends on. Empty when there is nothing to do.
    pub note: String,
}

/// Said when the switch was moved for an environment that is no longer the
/// active one by the time it landed. Nothing is changed.
pub const AUTO_APPROVE_ENV_MOVED: &str =
    "the active environment changed - look at Run changes without asking again for the one now active";

/// Whether the active environment runs database changes without asking.
/// No environment, or one that cannot be read, is no.
pub fn active_auto_approve(root: &std::path::Path) -> bool {
    crate::environments::read_active(root).ok().flatten().is_some_and(|e| e.db_auto_approve)
}

/// Keep "Run database changes without asking" on the environment the tab
/// showed it for, which must still be the active one - checked, saved and
/// told to the bridge under the context's lock, the one a switch holds.
pub fn set_auto_approve_with(
    root: &std::path::Path,
    bridge: Option<&std::sync::Mutex<crate::ai_bridge::BridgeContext>>,
    env_id: &str,
    on: bool,
) -> Result<(), String> {
    let mut held = bridge.map(|b| b.lock().unwrap_or_else(|e| e.into_inner()));
    match crate::environments::read_active(root)? {
        Some(active) if active.id == env_id => {}
        _ => return Err(AUTO_APPROVE_ENV_MOVED.to_string()),
    }
    crate::environments::set_db_auto_approve(root, env_id, on)?;
    if let Some(ctx) = held.as_deref_mut() {
        ctx.db_no_ask = on;
    }
    Ok(())
}

/// One at a time, so two callers can never leave the files saying what an
/// older answer said (a switch taking entries out while a turn-on writes
/// them): each reads the active environment's choice under this lock.
static ALLOW_FILES: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Make each registered tool's own "always allow" for `db_query` say what
/// the active environment says: written while it runs changes without
/// asking, taken out while it does not.
pub fn match_allow_files_to_active(root: &std::path::Path, working_dir: Option<&str>) -> Vec<AutoApproveOutcome> {
    match_allow_files_in(root, working_dir, &ToolHome::real())
}

/// `match_allow_files_to_active` for the tools found under `tools`. The
/// person's list of switched-off tools is not known here, so an entry for a
/// tool of a module that is on stays as the file has it
/// (`sync_allow_files` gives it).
pub fn match_allow_files_in(
    root: &std::path::Path,
    working_dir: Option<&str>,
    tools: &ToolHome,
) -> Vec<AutoApproveOutcome> {
    sync_allow_files(root, working_dir, tools, None)
}

/// The tools the AI Bridge tab has switched off, as the bridge's context has
/// them - `None` until the context has been given an environment's list
/// (a push for it, or a switch), because the context's own list is empty
/// before that and would read as "nothing is switched off".
pub fn told_disabled(bridge: Option<&std::sync::Mutex<crate::ai_bridge::BridgeContext>>) -> Option<Vec<String>> {
    let ctx = bridge?.lock().unwrap_or_else(|e| e.into_inner());
    ctx.gate.env_id.is_some().then(|| crate::simple_view::disabled_now_ctx(&ctx))
}

/// Every tool's own "always allow" made to say what the app says now: the
/// database entries by the active environment, the Auto Test and API template
/// entries by the modules that are on and the tools the person switched off
/// (`bridge`'s list).
pub fn sync_allow_files(
    root: &std::path::Path,
    working_dir: Option<&str>,
    tools: &ToolHome,
    bridge: Option<&std::sync::Mutex<crate::ai_bridge::BridgeContext>>,
) -> Vec<AutoApproveOutcome> {
    sync_allow_rules_in(root, working_dir, tools, told_disabled(bridge))
}

/// `sync_allow_files` with the person's switched-off tools given
/// (`None`: not known).
pub fn sync_allow_rules_in(
    root: &std::path::Path,
    working_dir: Option<&str>,
    tools: &ToolHome,
    disabled: Option<Vec<String>>,
) -> Vec<AutoApproveOutcome> {
    match_allow_files_with(root, |db| {
        let state = AllowState { db, modules: crate::modules::current(), disabled, experimental: crate::experimental::tools_offered() };
        apply_allow_in(tools, &state, working_dir, root)
    })
}

/// The active environment's choice read, and `apply` given it, under one
/// lock: two updates at once can never leave the files saying what the
/// earlier read said.
pub fn match_allow_files_with<R>(root: &std::path::Path, apply: impl FnOnce(bool) -> R) -> R {
    let _held = ALLOW_FILES.lock().unwrap_or_else(|e| e.into_inner());
    apply(active_auto_approve(root))
}

/// The repair the app runs when its bridge starts and on the first list of
/// environments: the allow files made to match the active environment,
/// with every write held off until they do. A switch the app never
/// finished would otherwise leave the last environment's entries behind.
pub fn repair_allow_files(
    bridge: Option<&std::sync::Mutex<crate::ai_bridge::BridgeContext>>,
    root: &std::path::Path,
    working_dir: Option<&str>,
    tools: &ToolHome,
) -> Vec<AutoApproveOutcome> {
    super::ai_bridge::hold_writes_while(bridge, || sync_allow_files(root, working_dir, tools, bridge))
}

/// Into the log, the tools whose settings could not be set.
pub fn log_allow_outcomes(outcomes: &[AutoApproveOutcome]) {
    for o in outcomes {
        if !o.applied && !o.note.is_empty() {
            crate::applog::info(format!("auto-approve for {}: {}", o.tool, o.note));
        }
    }
}

/// Switch "Run database changes without asking" on or off for the active
/// environment (`env_id`, the one the tab showed it for): keep the choice,
/// then write (or take out) each registered tool's own "always allow" for
/// `db_query`. Answers per tool, so the AI Bridge tab can say which tools
/// were set and which the person still has to set themselves.
#[tauri::command]
#[specta::specta]
pub fn set_db_auto_approve(
    app: tauri::AppHandle,
    env_id: String,
    on: bool,
    working_dir: Option<String>,
) -> Result<Vec<AutoApproveOutcome>, String> {
    not_in_dev()?;
    let root = super::autorun::root(&app)?;
    let bridge = super::ai_bridge::running_bridge(&app);
    set_auto_approve_with(&root, bridge.as_deref().map(|b| &b.ctx), &env_id, on)?;
    Ok(match_allow_files_to_active(&root, working_dir.as_deref()))
}

/// Where a tool keeps the "always allow" the app can write: a file per
/// repository and one for the machine, and how an entry goes in or out.
struct AllowFile {
    project: fn(&str) -> PathBuf,
    user: fn(&str) -> PathBuf,
    merge: fn(&str, &str, bool) -> Result<Option<String>, String>,
    /// Every entry the database switch writes: `db_query`'s and the live
    /// report preview's (`ai_tools::CLAUDE_DB_RULES` / `CURSOR_DB_ENTRIES`).
    db: &'static [&'static str],
    /// The Auto Test module's entries, in while it is on
    /// (`ai_tools::CLAUDE_AUTORUN_RULES` / `CURSOR_AUTORUN_ENTRIES`).
    autorun: &'static [&'static str],
    /// The API Templates module's, likewise
    /// (`ai_tools::CLAUDE_API_TEMPLATE_RULES` / `CURSOR_API_TEMPLATE_ENTRIES`).
    api_templates: &'static [&'static str],
    /// The skill tools' entries, in while Experimental is on
    /// (`ai_tools::CLAUDE_SKILL_RULES` / `CURSOR_SKILL_ENTRIES`).
    skills: &'static [&'static str],
    /// Carries the server's old-name entries in this file over to its
    /// current name (`ai_tools::migrate_*_permissions`).
    migrate: fn(&str) -> Result<Option<String>, String>,
}

/// Claude Code: `settings.local.json` in the repository, which Claude Code
/// keeps out of source control - letting a tool run unasked is this
/// person's choice, not the repository's - and the user settings for a
/// machine-wide registration. `permissions.allow` rules.
const CLAUDE_ALLOW: AllowFile = AllowFile {
    project: |root| PathBuf::from(root).join(".claude").join("settings.local.json"),
    user: |home| PathBuf::from(home).join(".claude").join("settings.json"),
    merge: set_claude_allow,
    db: CLAUDE_DB_RULES,
    autorun: CLAUDE_AUTORUN_RULES,
    api_templates: CLAUDE_API_TEMPLATE_RULES,
    skills: CLAUDE_SKILL_RULES,
    migrate: migrate_claude_permissions,
};

/// Cursor: `permissions.json` beside its `mcp.json`, in the repository or
/// the home folder. `mcpAllowlist` entries.
const CURSOR_ALLOW: AllowFile = AllowFile {
    project: |root| PathBuf::from(root).join(".cursor").join("permissions.json"),
    user: |home| PathBuf::from(home).join(".cursor").join("permissions.json"),
    merge: set_cursor_allow,
    db: CURSOR_DB_ENTRIES,
    autorun: CURSOR_AUTORUN_ENTRIES,
    api_templates: CURSOR_API_TEMPLATE_ENTRIES,
    skills: CURSOR_SKILL_ENTRIES,
    migrate: migrate_cursor_permissions,
};

impl AllowFile {
    /// The entries to put in and take out for `state`.
    fn plan(&self, state: &AllowState) -> AllowPlan {
        plan_allow_with(state, self.db, self.autorun, self.api_templates, self.skills)
    }
}

/// The tools whose "always allow" for one tool is a file the app can
/// write. The others keep it only in their own windows - or, for VS Code,
/// only as a switch that approves EVERY tool, which this is not - so for
/// them the app says what to do instead.
fn allow_file(id: &str) -> Option<&'static AllowFile> {
    match id {
        "claude-code" => Some(&CLAUDE_ALLOW),
        "cursor" => Some(&CURSOR_ALLOW),
        _ => None,
    }
}

/// What to tell the person about a tool the app cannot set, or one it set
/// that needs a setting of its own as well.
fn allow_note(id: &str, name: &str) -> String {
    match id {
        "cursor" => "Cursor only uses this outside its ask-every-time run mode - check Cursor Settings > Agents".to_string(),
        "claude-desktop" => "Claude Desktop keeps this in its own window: when it asks about db_query or preview_report_live, choose Always allow".to_string(),
        "vscode" => "VS Code keeps this in its own window: when it asks about db_query or preview_report_live, choose to always allow it (or use Chat: Manage Tool Approval)".to_string(),
        _ => format!("{name} keeps this in its own settings: allow the {TCM_SERVER} db_query and preview_report_live tools there"),
    }
}

/// One settings file to write: where it is, and how the record
/// (`allow_record`) names it.
struct Target {
    path: PathBuf,
    key: String,
}

/// What `write_allow` may take out besides what the app's record holds.
#[derive(Clone, Copy)]
struct Taking<'a> {
    /// The entries the plan takes out.
    take: &'a [&'a str],
    /// Of those, the ones that may go without being on the record: the
    /// database switch's, once, for the first removal after the record began.
    legacy: &'a [&'a str],
}

/// Put `put` into one file and take `take` out of it, in one write. A
/// missing file is created only when there is something to put in; taking
/// entries out of a missing file leaves it missing.
///
/// Only entries the app wrote are ever taken out. An entry `put` finds in the
/// file already is the person's: it is left alone, never put on the record,
/// and so never removed. `record` is told what the app added (before the file
/// is written, so an entry is never in the file without being recorded) and
/// what it removed. Everything else in the person's file is theirs, and a
/// file that is not a JSON object is refused unchanged. The errors carry no
/// path (they reach the log, which a bug report ships): the file is named by
/// its file name alone.
fn write_allow(
    file: &AllowFile,
    target: &Target,
    put: &[&str],
    taking: Taking,
    record: &mut AllowRecord,
    root: &std::path::Path,
) -> Result<(), String> {
    write_allow_inner(file, target, put, taking, record, root).map_err(|e| without_path(&e, &target.path))
}

fn write_allow_inner(
    file: &AllowFile,
    target: &Target,
    put: &[&str],
    taking: Taking,
    record: &mut AllowRecord,
    root: &std::path::Path,
) -> Result<(), String> {
    let path = &target.path;
    // What the app may take out of this file: what it wrote, or (once) the
    // database entries of older versions.
    let removable: Vec<&str> = taking
        .take
        .iter()
        .copied()
        .filter(|e| record.holds(&target.key, e) || taking.legacy.contains(e))
        .collect();
    if put.is_empty() && !path.exists() {
        // Nothing there to take out of.
        record.forget(&target.key, &removable);
        return Ok(());
    }
    // Read, change only this app's entries, read again right before the
    // write, and start over on the new text when something else wrote the
    // file in between (`update_file_safely`). The record is told what was
    // added before the write, and takes it back when the attempt is dropped.
    let added: std::cell::RefCell<Vec<&str>> = std::cell::RefCell::new(Vec::new());
    let record = std::cell::RefCell::new(&mut *record);
    let mut edit = |existing: &str| -> Result<Option<String>, String> {
        let mut text = existing.to_string();
        let mut changed = false;
        let mut now_added: Vec<&str> = Vec::new();
        for entry in put {
            // "Taking it out would change something" is "it is there" - under
            // the server's current name or its old one.
            let there = (file.merge)(&text, entry, false).map_err(|e| format!("{}: {e}", path.display()))?.is_some();
            if let Some(next) = (file.merge)(&text, entry, true).map_err(|e| format!("{}: {e}", path.display()))? {
                text = next;
                changed = true;
                if !there {
                    now_added.push(entry);
                }
            }
        }
        for entry in &removable {
            if let Some(next) = (file.merge)(&text, entry, false).map_err(|e| format!("{}: {e}", path.display()))? {
                text = next;
                changed = true;
            }
        }
        *added.borrow_mut() = now_added;
        Ok(changed.then_some(text))
    };
    let mut before = |_next: &str| -> Result<(), String> {
        let list = added.borrow().clone();
        if !list.is_empty() {
            let mut rec = record.borrow_mut();
            rec.add(&target.key, &list);
            if let Err(e) = rec.save(root) {
                rec.forget(&target.key, &list);
                return Err(e);
            }
        }
        Ok(())
    };
    let mut undo = || {
        let list = added.borrow().clone();
        if !list.is_empty() {
            let mut rec = record.borrow_mut();
            rec.forget(&target.key, &list);
            let _ = rec.save(root);
        }
    };
    crate::ai_tools::update_file_safely(path, &mut edit, &mut before, &mut undo)?;
    let record = record.into_inner();
    // Out of the file (or never in it): off the record.
    record.forget(&target.key, &removable);
    Ok(())
}

/// `message` with the settings file's path (and its folder) taken out, the
/// file name kept.
fn without_path(message: &str, path: &std::path::Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let mut out = message.replace(&path.display().to_string(), &name);
    if let Some(dir) = path.parent().map(|p| p.display().to_string()).filter(|d| !d.is_empty()) {
        out = out.replace(&dir, "the settings folder");
    }
    out
}

/// Carry the server's old-name permission entries over to its current
/// name in the tool's allow files the database switch writes - the
/// repository's (when registering into one) and the machine's - and in no
/// other file. Best-effort: the registration has already worked, and an
/// entry left under the old name only means one more "Allow this tool?".
fn carry_over_rules(file: &AllowFile, root: Option<&str>) {
    let mut paths = Vec::new();
    if let Some(r) = root {
        paths.push((file.project)(r));
    }
    paths.push((file.user)(&home_dir()));
    for path in paths {
        if let Err(e) = carry_over_rules_in(&path, file.migrate) {
            crate::applog::warn(format!("could not carry the old permission rules over: {e}"));
        }
    }
}

/// `migrate` for one file. A missing file stays missing, and a file with
/// nothing to carry over is not rewritten. Public for
/// `tests/suite/ai_tools.rs`.
pub fn carry_over_rules_in(
    path: &std::path::Path,
    migrate: fn(&str) -> Result<Option<String>, String>,
) -> Result<(), String> {
    let existing = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("could not read {}: {e}", path.display())),
    };
    match migrate(&existing).map_err(|e| format!("{}: {e}", path.display()))? {
        Some(updated) => atomic_write(path, &updated),
        None => Ok(()),
    }
}


/// Where the AI tools' settings are read from: this machine's home and
/// app data folders and PATH, or a test's.
#[derive(Clone)]
pub struct ToolHome {
    pub home: String,
    pub appdata: String,
    pub on_path: fn(&str) -> bool,
}

impl ToolHome {
    pub fn real() -> ToolHome {
        Self::for_build(crate::ai_tools::dev_build())
    }

    /// This machine's, or - for a development build, which must not write
    /// the installed app's settings (`dev_identity::AI_TOOLS_REFUSED`) - a
    /// place with no tools in it, so every allow-file sync finds nothing.
    pub fn for_build(dev: bool) -> ToolHome {
        if dev {
            let nowhere = crate::dev_identity::no_ai_tools_home();
            ToolHome { home: nowhere.clone(), appdata: nowhere, on_path: |_| false }
        } else {
            ToolHome { home: home_dir(), appdata: appdata_dir(), on_path: is_on_path }
        }
    }
}

/// The refusal a development build gives for a change to the AI tools'
/// settings, or `Ok` in a release build.
fn not_in_dev() -> Result<(), String> {
    match crate::dev_identity::ai_tools_refusal(crate::ai_tools::dev_build()) {
        Some(why) => Err(why.to_string()),
        None => Ok(()),
    }
}

/// Each installed tool that carries our server, and what was done for it,
/// for the tools found under `tools`; `data_root` is the app's data folder,
/// where the record of what the app wrote is kept (`allow_record`).
///
/// A tool with a writable allow file gets the entries where the server is
/// registered: the working repository's file, the machine's, or both.
/// Entries that are not wanted - the database switch off, a module off, a
/// tool the person switched off - are taken out of both files, registered
/// there or not, but only the ones the app wrote itself: an entry that was in
/// the person's file before the app wanted it is theirs. Each file is handled
/// on its own: one that cannot be read or written (and is logged) does not
/// stop the other. Every other tool that carries the server is named with
/// what the person has to do (for the database switch).
pub fn apply_allow_in(
    tools: &ToolHome,
    state: &AllowState,
    working_dir: Option<&str>,
    data_root: &std::path::Path,
) -> Vec<AutoApproveOutcome> {
    let generation = ALLOW_PASS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    let (out, failed) = apply_allow_pass(tools, state, working_dir, data_root);
    if failed && ALLOW_RETRY_ON.load(std::sync::atomic::Ordering::SeqCst) {
        schedule_allow_retry(tools.clone(), state.clone(), working_dir.map(str::to_string), data_root.to_path_buf(), generation);
    }
    out
}

/// Which pass over the allow files is the newest: a retry belongs to the
/// pass that failed and gives way as soon as another pass has run.
static ALLOW_PASS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Whether a failed pass is retried on a timer. Off until the app turns it
/// on at start (`enable_allow_retry`), so a test never leaves a thread
/// sleeping behind it.
static ALLOW_RETRY_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Turn on the timed retry of an allow file that could not be written.
pub fn enable_allow_retry() {
    ALLOW_RETRY_ON.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// How long to wait before each retry of a failed allow-file write, in
/// milliseconds: bounded, so a file that stays locked stops being tried.
pub const ALLOW_RETRY_WAITS_MS: [u64; 5] = [30_000, 30_000, 60_000, 60_000, 60_000];

fn schedule_allow_retry(
    tools: ToolHome,
    state: AllowState,
    working_dir: Option<String>,
    data_root: PathBuf,
    generation: u64,
) {
    let spawned = std::thread::Builder::new().name("allow-file-retry".into()).spawn(move || {
        retry_allow_writes(
            &tools,
            &state,
            working_dir.as_deref(),
            &data_root,
            &|| ALLOW_PASS.load(std::sync::atomic::Ordering::SeqCst) == generation,
            &ALLOW_RETRY_WAITS_MS,
            &mut std::thread::sleep,
        );
    });
    if let Err(e) = spawned {
        crate::applog::warn(format!("auto-approve: could not schedule a retry: {e}"));
    }
}

/// Try a failed pass again after each wait in `waits_ms`, until one writes
/// everything, another pass has run since (`still_newest` says no: it carries the
/// newer wishes and schedules its own retry if it fails), or the waits run
/// out. The environment's database choice is read again each time, under
/// the files' lock. Every outcome is logged. `true` when the files ended up
/// written.
pub fn retry_allow_writes(
    tools: &ToolHome,
    state: &AllowState,
    working_dir: Option<&str>,
    data_root: &std::path::Path,
    still_newest: &dyn Fn() -> bool,
    waits_ms: &[u64],
    sleep: &mut dyn FnMut(std::time::Duration),
) -> bool {
    for (i, wait) in waits_ms.iter().enumerate() {
        sleep(std::time::Duration::from_millis(*wait));
        // Judged under the files' lock: a newer pass that ran while this one
        // woke and waited for the lock has the newer wishes (rules taken out
        // stay out), so this one stands down.
        let failed = match_allow_files_with(data_root, |db| {
            if !still_newest() {
                return None;
            }
            let state = AllowState { db, experimental: crate::experimental::tools_offered(), ..state.clone() };
            Some(apply_allow_pass(tools, &state, working_dir, data_root).1)
        });
        let Some(failed) = failed else { return true };
        if !failed {
            crate::applog::info(format!("auto-approve: the allow file was written on retry {}", i + 1));
            return true;
        }
        crate::applog::warn(format!("auto-approve: retry {} of {} could not write the allow file", i + 1, waits_ms.len()));
    }
    crate::applog::warn("auto-approve: the allow file could not be written; it is tried again when the tools, repository or modules change");
    false
}

/// One pass over the allow files: what `apply_allow_in` answers, and
/// whether any file could not be written.
fn apply_allow_pass(
    tools: &ToolHome,
    state: &AllowState,
    working_dir: Option<&str>,
    data_root: &std::path::Path,
) -> (Vec<AutoApproveOutcome>, bool) {
    let root = root_of(working_dir);
    let mut record = AllowRecord::load(data_root, state.db);
    // The database switch's older entries may go once, with the switch off.
    let legacy_now = record.legacy_db && !state.db;
    let mut all_applied = true;
    let mut out = Vec::new();
    for t in detect_in(&tools.home, &tools.appdata, &tools.on_path, root) {
        let here = t.registered_servers.iter().any(|s| s == TCM_SERVER);
        let global_too = t.global_registered_servers.iter().any(|s| s == TCM_SERVER);
        let Some(file) = allow_file(&t.id) else {
            if state.db && t.installed && (here || global_too) {
                out.push(AutoApproveOutcome {
                    tool: t.name.clone(),
                    applied: false,
                    note: allow_note(&t.id, &t.name),
                });
            }
            continue;
        };
        let plan = file.plan(state);
        // Where the server is registered: the only files entries go into.
        let user_target = || Target { path: (file.user)(&tools.home), key: scope_key(&t.id, None) };
        let project_target = |r: &str| Target { path: (file.project)(r), key: scope_key(&t.id, Some(r)) };
        let mut put_to = Vec::new();
        if here && t.scope == "project" {
            if let Some(r) = root {
                put_to.push(project_target(r));
            }
        }
        if (here && t.scope == "global") || global_too {
            put_to.push(user_target());
        }
        // Where entries come out of: both files, registered there or not.
        let mut targets: Vec<(Target, bool)> = put_to.into_iter().map(|tg| (tg, true)).collect();
        let mut also = Vec::new();
        if let Some(r) = root {
            also.push(project_target(r));
        }
        also.push(user_target());
        for tg in also {
            if !targets.iter().any(|(have, _)| have.path == tg.path) {
                targets.push((tg, false));
            }
        }
        if !t.installed {
            continue;
        }
        // With the database switch on, a tool the server is registered with
        // nowhere gets nothing put: it is still cleaned of module entries
        // that are off, but it is not reported as set.
        let silent = state.db && !targets.iter().any(|(_, put)| *put);
        let taking = Taking {
            take: &plan.take,
            legacy: if legacy_now { file.db } else { &[] },
        };
        let mut failures: Vec<String> = Vec::new();
        for (target, put_here) in &targets {
            let put: &[&str] = if *put_here { &plan.put } else { &[] };
            if let Err(e) = write_allow(file, target, put, taking, &mut record, data_root) {
                crate::applog::warn(format!("auto-approve for {}: {e}", t.name));
                failures.push(e);
            }
        }
        if !failures.is_empty() {
            all_applied = false;
        }
        if silent {
            continue;
        }
        out.push(if failures.is_empty() {
            AutoApproveOutcome {
                tool: t.name.clone(),
                applied: true,
                // Cursor reads it only in some run modes: say so, even when set.
                note: if state.db && t.id == "cursor" { allow_note(&t.id, &t.name) } else { String::new() },
            }
        } else {
            AutoApproveOutcome { tool: t.name.clone(), applied: false, note: failures.join("; ") }
        });
    }
    // The database switch's older entries had their one removal.
    if legacy_now && all_applied {
        record.end_legacy_db();
    }
    if let Err(e) = record.save(data_root) {
        crate::applog::warn(format!("auto-approve: {e}"));
    }
    (out, !all_applied)
}

/// Every database the Company database card offers, as the public view:
/// who signs in and whether a password is saved, never the password or
/// the connection string.
#[tauri::command]
#[specta::specta]
pub fn db_databases(secrets: State<'_, DbSecrets>) -> Vec<DbDatabase> {
    credentials::databases(&*secrets.0)
}

#[tauri::command]
#[specta::specta]
pub fn save_db_credentials(
    secrets: State<'_, DbSecrets>,
    id: String,
    form: DbCredentialsForm,
) -> Result<DbDatabase, String> {
    credentials::save(&*secrets.0, &id, &form)
}

/// Adds one of the person's own databases under `label`, its login saved
/// from `form`. Answers its public view, new id included.
#[tauri::command]
#[specta::specta]
pub fn db_add_custom(
    secrets: State<'_, DbSecrets>,
    label: String,
    form: DbCredentialsForm,
) -> Result<DbDatabase, String> {
    credentials::add_custom(&*secrets.0, &label, &form)
}

/// A new name for one of the person's own databases.
#[tauri::command]
#[specta::specta]
pub fn db_rename_custom(secrets: State<'_, DbSecrets>, id: String, label: String) -> Result<DbDatabase, String> {
    credentials::rename_custom(&*secrets.0, &id, &label)
}

/// Removes one of the person's own databases - its saved login and its
/// place on the list. Refused while an environment uses it.
#[tauri::command]
#[specta::specta]
pub fn db_remove_custom(app: tauri::AppHandle, secrets: State<'_, DbSecrets>, id: String) -> Result<(), String> {
    remove_custom_with(&super::autorun::root(&app)?, &*secrets.0, &id)
}

/// `db_remove_custom` beneath the Tauri layer: the environments under
/// `root` are asked first, and their file stays locked until the removal
/// is done, so none can start using the database halfway.
pub fn remove_custom_with(
    root: &std::path::Path,
    store: &dyn credentials::SecretStore,
    id: &str,
) -> Result<(), String> {
    let label = credentials::databases(store)
        .into_iter()
        .find(|d| d.id == id)
        .map(|d| d.label)
        .unwrap_or_else(|| id.to_string());
    crate::environments::when_db_unused(
        root,
        id,
        |users| in_use(&label, users),
        || credentials::remove_custom(store, id),
    )
}

/// `"<label>" is used by the environment "<name>" - pick another database
/// for it first`, naming every environment that uses it.
pub fn in_use(label: &str, users: &[String]) -> String {
    let names = users.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>();
    match names.as_slice() {
        [one] => format!("\"{label}\" is used by the environment {one} - pick another database for it first"),
        many => format!(
            "\"{label}\" is used by the environments {} - pick another database for them first",
            many.join(", ")
        ),
    }
}

/// Signs in with what the form holds now (a blank password meaning the
/// saved one), or with the saved login when there is no form, and runs
/// `SELECT 1`. Nothing is saved either way. An empty `id` tests a form for
/// a database not added yet.
#[tauri::command]
#[specta::specta]
pub async fn test_db_connection(
    secrets: State<'_, DbSecrets>,
    id: String,
    form: Option<DbCredentialsForm>,
) -> Result<String, String> {
    let store = &*secrets.0;
    let conn = match form {
        Some(f) if id.trim().is_empty() => credentials::apply_new_form(&f)?,
        Some(f) => credentials::apply_form(store, &id, &f)?,
        None => credentials::resolve(store, &id)?
            .ok_or_else(|| "No login saved for this database yet.".to_string())?,
    };
    // The same lookup, and the same sentence when it fails, as the
    // assistant's database tools: a test that finds sqlcmd means they will.
    let exe = crate::db::sqlcmd_path().ok_or_else(|| crate::db::NOT_INSTALLED.to_string())?;
    credentials::test_connection_with(&crate::db::RealRunner, &exe, &conn).await
}

/// One database's verdict, for the list the webview shows: which database,
/// and what the server said about its current login.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct DbWriteVerdict {
    pub id: String,
    pub check: crate::db::permissions::WriteCheck,
}

/// The verdicts already reached, one per database whose CURRENT login has
/// one. A database with none (never checked, or its login was edited since)
/// is simply absent. Asks no server.
#[tauri::command]
#[specta::specta]
pub fn db_write_verdicts(secrets: State<'_, DbSecrets>) -> Vec<DbWriteVerdict> {
    verdicts_with(&*secrets.0)
}

/// `db_write_verdicts` beneath the Tauri layer.
pub fn verdicts_with(store: &dyn credentials::SecretStore) -> Vec<DbWriteVerdict> {
    credentials::databases(store)
        .into_iter()
        .filter_map(|d| {
            let c = crate::db::query::connection(Some(store), Some(&d.id)).ok()?;
            let stored = crate::db::permissions::stored(&c)?;
            Some(DbWriteVerdict { id: d.id, check: crate::db::permissions::WriteCheck::from_stored(&stored) })
        })
        .collect()
}

/// Asks the server whether database `id`'s login may create, update and
/// delete, and keeps the answer. The answer is a verdict and a sentence;
/// a failed check answers a sentence only and leaves the database with no
/// verdict, which is read only.
#[tauri::command]
#[specta::specta]
pub async fn db_check_write(
    secrets: State<'_, DbSecrets>,
    id: String,
) -> Result<crate::db::permissions::WriteCheck, String> {
    let (conn, exe) = crate::db::query::ready(Some(&*secrets.0), Some(&id))?;
    crate::db::permissions::check(&crate::db::RealRunner, &exe, &conn).await
}

/// A shipped database back to its shipped login.
#[tauri::command]
#[specta::specta]
pub fn reset_db_credentials(secrets: State<'_, DbSecrets>, id: String) -> Result<DbDatabase, String> {
    credentials::reset(&*secrets.0, &id)
}

/// One database's saved login off this machine; the database stays.
#[tauri::command]
#[specta::specta]
pub fn db_forget_login(secrets: State<'_, DbSecrets>, id: String) -> Result<DbDatabase, String> {
    credentials::forget_login(&*secrets.0, &id)
}

/// Every saved login off this machine - part of "Forget login settings".
#[tauri::command]
#[specta::specta]
pub fn forget_db_credentials(secrets: State<'_, DbSecrets>) -> Result<(), String> {
    credentials::forget_all(&*secrets.0)
}

/// The one-time move of a connection string the webview kept before
/// databases had ids. Answers the id the card should now select.
#[tauri::command]
#[specta::specta]
pub fn import_legacy_db_connection(
    secrets: State<'_, DbSecrets>,
    connection_string: String,
) -> Result<String, String> {
    credentials::import_legacy(&*secrets.0, &connection_string)
}

/// Removes the separate database server an earlier version of this app
/// registered (`LEGACY_DB_SERVER`) from the tool's config: the repository's
/// when one is set and the tool has one, else the global one - the same
/// removal `unregister_ai_tool` does for our own server, and nothing else in
/// the config is touched. Nothing registers that server any more; the AI
/// Bridge tab calls this, quietly, for a tool whose scan still lists it.
/// Off the main thread: for Claude Code it runs the `claude` CLI, and it
/// fires on opening the tab rather than on a click, so a slow CLI must not
/// stall the window.
#[tauri::command]
#[specta::specta]
pub async fn remove_legacy_db_server(
    id: String,
    working_dir: Option<String>,
    global: bool,
) -> Result<(), String> {
    not_in_dev()?;
    tauri::async_runtime::spawn_blocking(move || remove_legacy_db_server_now(&id, working_dir.as_deref(), global))
        .await
        .map_err(|e| format!("could not remove the old database server: {e}"))?
}

/// The removal itself, on the calling thread. Public for
/// `tests/suite/ai_tools.rs`.
pub fn remove_legacy_db_server_now(id: &str, working_dir: Option<&str>, global: bool) -> Result<(), String> {
    unregister_server(id, LEGACY_DB_SERVER, working_dir, global)
}

/// The repository a registration for `spec` targets: a tool with a project
/// config needs one and refuses without (the UI never offers that - the
/// AI Bridge tab is gated on the repository); a tool without one ignores it.
/// Public for `tests/suite/ai_tools.rs` - its only caller writes real config files.
pub fn project_root<'a>(
    spec: &ToolSpec,
    working_dir: Option<&'a str>,
    global: bool,
) -> Result<Option<&'a str>, String> {
    // Machine-wide by explicit choice (Settings allows it, the AI Bridge
    // card picked it): every tool goes to its global config, the way
    // registering worked before per-repo scoping. Explicit, so a missing
    // repository can never turn into a global registration by accident.
    if global {
        return Ok(None);
    }
    match (spec.project_config, root_of(working_dir)) {
        (Some(_), Some(r)) => Ok(Some(r)),
        (Some(_), None) => Err(format!(
            "pick a working repository first - {} registers per repository",
            spec.name
        )),
        (None, _) => Ok(None),
    }
}

/// Merge `server` into the JSON config at `path` (created if absent).
fn merge_into_file(path: &std::path::Path, key: &str, server: &McpServer) -> Result<(), String> {
    let existing = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "{}".to_string(),
        Err(e) => return Err(format!("failed to read {}: {e}", path.display())),
    };
    let merged = merge_entry(&existing, key, server)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create {}: {e}", parent.display()))?;
    }
    atomic_write(path, &merged)
}

/// Remove `name` from the JSON config at `path`. Missing file or entry is
/// a clean no-op - the state the caller asked for.
fn remove_from_file(path: &std::path::Path, key: &str, name: &str) -> Result<(), String> {
    let existing = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("failed to read {}: {e}", path.display())),
    };
    match remove_entry(&existing, key, name)? {
        Some(updated) => atomic_write(path, &updated),
        None => Ok(()),
    }
}

/// Refuse a tool that isn't installed, pick the repository or global
/// target, then either shell out to the claude CLI
/// or merge into the tool's JSON config. A repository registration also
/// retires the app's own global copies - a user-scope server of the same
/// name would shadow the project one, and `/tcm:*` twice in the picker is
/// exactly the confusion per-repo scoping removes.
fn register_server(
    id: &str,
    server: &McpServer,
    working_dir: Option<&str>,
    disabled: &[String],
    global: bool,
) -> Result<(), String> {
    let spec = TOOL_SPECS
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| format!("unknown AI tool id: {id}"))?;

    if !is_installed(spec, &home_dir(), &appdata_dir(), &is_on_path) {
        return Err(format!("{} is not installed", spec.name));
    }
    let root = project_root(spec, working_dir, global)?;

    if spec.id == "claude-code" {
        // `project_root` gives None here only for the machine-wide choice:
        // user scope and the global command set, exactly what registering
        // did before per-repo scoping.
        let Some(r) = root else {
            register_claude_code_global(server)?;
            retire_superseded_claude_now(&server.name, "user", None);
            if server.name == TCM_SERVER {
                carry_over_rules(&CLAUDE_ALLOW, None);
                if let Err(e) = write_commands_in(&command_dir(&home_dir()), disabled) {
                    crate::applog::warn(format!("could not write the Claude Code commands: {e}"));
                }
                if let Err(e) = write_agents_in(&agent_dir(&home_dir()), disabled, &clone_now()) {
                    crate::applog::warn(format!("could not write the Claude Code agents: {e}"));
                }
            }
            return Ok(());
        };
        register_claude_code_in(r, server)?;
        retire_superseded_claude_now(&server.name, "local", Some(r));
        // Best-effort: the registration worked. An entry earlier versions
        // wrote to the repository's shared `.mcp.json` is moved, not kept.
        migrate_project_scope(r, &claude_json_path(), &claude_names(&server.name));
        if server.name == TCM_SERVER {
            carry_over_rules(&CLAUDE_ALLOW, Some(r));
            // Best-effort, and deliberately after the server is in: a
            // command pointing at tools that are not registered would be
            // worse than no command. A failure here does not undo a
            // registration that worked.
            if let Err(e) = write_commands_in(&project_command_dir(r), disabled) {
                crate::applog::warn(format!("could not write the Claude Code commands: {e}"));
            }
            if let Err(e) = write_agents_in(&project_agent_dir(r), disabled, &clone_now()) {
                crate::applog::warn(format!("could not write the Claude Code agents: {e}"));
            }
        }
        retire_global_with_superseded(spec, &server.name, r);
        return Ok(());
    }

    // `merge_entry` also takes any name this one supersedes out of the
    // same config.
    let (config_path, key, _scope) = config_for(spec, &home_dir(), &appdata_dir(), root);
    merge_into_file(&config_path, key, server)?;
    if server.name == TCM_SERVER {
        if let Some(file) = allow_file(spec.id) {
            carry_over_rules(file, root);
        }
    }
    if let Some(r) = root {
        retire_global_with_superseded(spec, &server.name, r);
    }
    Ok(())
}

/// `retire_global` for the server just registered into `root`, and for
/// each name it supersedes that the tool's global config still carries -
/// an old-name copy there would shadow the repository's as surely as a
/// current one. Checked first so no CLI runs for a name that is not there.
fn retire_global_with_superseded(spec: &ToolSpec, server_name: &str, root: &str) {
    retire_global(spec, server_name, Some(root));
    let (global_path, key, _) = config_for(spec, &home_dir(), &appdata_dir(), None);
    for old in superseded_by(server_name) {
        if config_carries(&global_path, key, old) {
            retire_global(spec, old, Some(root));
        }
    }
}

/// Take the app's OWN global copy away once the repository carries it.
/// Only managed names ever reach here, and command files are removed only
/// when they carry our marker. Best-effort: the repository registration
/// has already succeeded, and a global leftover is a nuisance, not a fault.
///
/// `root` is the repository just registered, when there is one - needed
/// only to avoid deleting the command set that registration itself wrote.
fn retire_global(spec: &ToolSpec, server_name: &str, root: Option<&str>) {
    let result = if spec.id == "claude-code" {
        // A repository that IS the home directory makes the project and
        // global command dirs the same folder - "retiring the global copy"
        // would then delete the set just written.
        let same_dir = root.is_some_and(|r| project_command_dir(r) == command_dir(&home_dir()));
        if server_name == TCM_SERVER && !same_dir {
            let _ = remove_commands_in(&command_dir(&home_dir()));
            let _ = remove_agents_in(&agent_dir(&home_dir()));
        }
        unregister_claude_code(server_name)
    } else {
        let (path, key, _) = config_for(spec, &home_dir(), &appdata_dir(), None);
        remove_from_file(&path, key, server_name)
    };
    if let Err(e) = result {
        crate::applog::warn(format!("could not retire the global {server_name} registration: {e}"));
    }
}

/// Removes a server from the tool's config. No installed-guard: if a
/// config still carries an entry after the tool was uninstalled, removing
/// it is exactly what the user wants. Missing file/entry is a clean no-op.
#[tauri::command]
#[specta::specta]
pub fn unregister_ai_tool(
    id: String,
    working_dir: Option<String>,
    global: bool,
) -> Result<(), String> {
    not_in_dev()?;
    unregister_server(&id, TCM_SERVER, working_dir.as_deref(), global)?;
    // The server's old name is ours too, so it goes with it - only where
    // that same config still carries it, so no CLI runs for nothing.
    // Best-effort: what was asked for, the current entry, is gone.
    if let Some(spec) = TOOL_SPECS.iter().find(|s| s.id == id) {
        let root = unregister_root(spec, working_dir.as_deref(), global);
        let (path, key, _) = config_for(spec, &home_dir(), &appdata_dir(), root);
        for old in superseded_by(TCM_SERVER) {
            let local = spec.id == "claude-code"
                && root.is_some_and(|r| local_carries(&claude_json_path(), r, old));
            if local || config_carries(&path, key, old) {
                if let Err(e) = unregister_server(&id, old, working_dir.as_deref(), global) {
                    crate::applog::warn(format!("could not remove the old {old} registration: {e}"));
                }
            }
        }
    }
    Ok(())
}

/// Take away every global registration this app made for `id` - the copies
/// `detect_ai_tools` reports in `global_registered_servers`.
///
/// Registering into a repository already retires them, so this exists for
/// the leftovers of a machine that registered globally before per-repo
/// scoping, or of a tool registered from another repository. Same
/// best-effort contract as that automatic retirement: only our own managed
/// names, only marker-stamped command files, and a failure is logged rather
/// than surfaced - the point is to leave nothing shadowing the repository.
#[tauri::command]
#[specta::specta]
pub fn retire_global_registrations(id: String) -> Result<(), String> {
    not_in_dev()?;
    let spec = TOOL_SPECS
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| format!("unknown AI tool id: {id}"))?;
    for name in MANAGED_SERVERS {
        retire_global(spec, name, None);
    }
    Ok(())
}

/// The repository an unregister for `spec` acts on, or None for the global
/// config. The machine-wide choice removes the global entry even when a
/// repository happens to be set - the row the user clicked showed the
/// global state, so that is the one to act on.
fn unregister_root<'a>(spec: &ToolSpec, working_dir: Option<&'a str>, global: bool) -> Option<&'a str> {
    match (global, spec.project_config, root_of(working_dir)) {
        (false, Some(_), Some(r)) => Some(r),
        _ => None,
    }
}

/// Removes a server from the repository's config when one is set and the
/// tool has such a config, else from the global one. No installed-guard:
/// if a config still carries an entry after the tool was uninstalled,
/// removing it is exactly what the user wants.
fn unregister_server(
    id: &str,
    server_name: &str,
    working_dir: Option<&str>,
    global: bool,
) -> Result<(), String> {
    let spec = TOOL_SPECS
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| format!("unknown AI tool id: {id}"))?;
    let root = unregister_root(spec, working_dir, global);

    if spec.id == "claude-code" {
        return match root {
            Some(r) => {
                if server_name == TCM_SERVER {
                    let _ = remove_commands_in(&project_command_dir(r));
                    let _ = remove_agents_in(&project_agent_dir(r));
                }
                unregister_claude_code_in(r, server_name)
            }
            None => {
                if server_name == TCM_SERVER {
                    let _ = remove_commands_in(&command_dir(&home_dir()));
                    let _ = remove_agents_in(&agent_dir(&home_dir()));
                }
                unregister_claude_code(server_name)
            }
        };
    }

    let (config_path, key, _) = config_for(spec, &home_dir(), &appdata_dir(), root);
    remove_from_file(&config_path, key, server_name)
}

/// Bring a command directory into line with which tools are on: the
/// repository's when one is set, else the global one. A no-op unless the
/// directory already exists - somebody who never registered should not
/// acquire a command set because they changed an unrelated setting.
///
/// Public so `set_bridge_context` can call it when the AI Bridge tab's
/// toggles move.
pub fn sync_commands(disabled: &[String], working_dir: Option<&str>) {
    if not_in_dev().is_err() {
        return;
    }
    let (dir, _) = sync_folders(working_dir);
    if !dir.is_dir() {
        return;
    }
    if let Err(e) = write_commands_in(&dir, disabled) {
        crate::applog::warn(format!("could not sync the Claude Code commands: {e}"));
    }
    sync_agents(disabled, working_dir);
}

/// The command folder and the agents folder beside it that a sync picks:
/// the repository's when one is set, else the global ones.
fn sync_folders(working_dir: Option<&str>) -> (PathBuf, PathBuf) {
    match root_of(working_dir) {
        Some(r) => (project_command_dir(r), project_agent_dir(r)),
        None => (command_dir(&home_dir()), agent_dir(&home_dir())),
    }
}

/// The clone set on the Playwright tab, as the app has it now.
fn clone_now() -> String {
    crate::app_settings::current().playwright_clone
}

/// Bring the agents folder beside the command folder `sync_commands` picks
/// into line with the rules as they are now (the Playwright repo's files are
/// read afresh): only a file whose content changed is rewritten. A no-op
/// unless that command folder exists, as `sync_commands` is. A failure is
/// logged, never returned.
pub fn sync_agents(disabled: &[String], working_dir: Option<&str>) {
    if not_in_dev().is_err() {
        return;
    }
    let (dir, agents) = sync_folders(working_dir);
    if !dir.is_dir() {
        return;
    }
    if let Err(e) = write_agents_in(&agents, disabled, &clone_now()) {
        crate::applog::warn(format!("could not sync the Claude Code agents: {e}"));
    }
}

/// An agent file of ours: named `tcm-*.md` and carrying `COMMAND_MARKER`.
/// The agents folder is shared with the person's own agents, so nothing
/// else in it is ever overwritten or removed.
fn is_our_agent_file(path: &std::path::Path) -> bool {
    path.extension().and_then(|e| e.to_str()) == Some("md")
        && path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with(AGENT_PREFIX))
        && matches!(std::fs::read_to_string(path), Ok(t) if t.contains(COMMAND_MARKER))
}

/// Write the role files into `dir` (see `agent_files_in`), sweeping an old
/// one of ours that is no longer wanted. Same refusals as `write_commands_in`
/// for a wanted path holding somebody else's file. A wanted file whose
/// content already equals what is on disk is not written. Ok: the paths
/// written.
pub fn write_agents_in(dir: &std::path::Path, disabled: &[String], clone: &str) -> Result<Vec<PathBuf>, String> {
    write_agents_on(dir, disabled, clone, &chrono::Local::now().format("%Y-%m-%d").to_string())
}

/// `write_agents_in` on `date` (`YYYY-MM-DD`). A file that differs from the
/// wanted one only in the day it says it read the repo is already what it
/// should be, so the date moves only when the rules do.
pub fn write_agents_on(dir: &std::path::Path, disabled: &[String], clone: &str, date: &str) -> Result<Vec<PathBuf>, String> {
    let wanted = crate::ai_tools::agent_files_on(dir, &crate::ai_tools::effective_disabled(disabled), clone, date);

    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let keep = wanted.iter().any(|(p, _)| *p == path);
            if !keep && is_our_agent_file(&path) {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    if wanted.is_empty() {
        // Nothing to write: do not create the folder just to leave it empty.
        return Ok(Vec::new());
    }

    std::fs::create_dir_all(dir).map_err(|e| format!("failed to create {}: {e}", dir.display()))?;
    let mut first_error: Option<String> = None;
    let mut written: Vec<PathBuf> = Vec::new();
    for (path, contents) in wanted {
        match std::fs::read_to_string(&path) {
            Ok(t) if !t.contains(COMMAND_MARKER) => {
                let msg = format!(
                    "{} already exists and was not written by this app - left alone",
                    path.display()
                );
                first_error.get_or_insert(msg);
                continue;
            }
            // Ours, and already what it should be.
            Ok(t) if t == contents || without_read_dates(&t) == without_read_dates(&contents) => continue,
            _ => {}
        }
        match atomic_write(&path, &contents) {
            Ok(()) => written.push(path),
            Err(e) => {
                first_error.get_or_insert(e);
            }
        }
    }
    match first_error {
        Some(e) => Err(e),
        None => Ok(written),
    }
}

/// Take the role files away with the registration. Ours only; the folder
/// goes only if that leaves it empty.
pub fn remove_agents_in(dir: &std::path::Path) -> Result<(), String> {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if is_our_agent_file(&path) {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    let _ = std::fs::remove_dir(dir);
    Ok(())
}

/// Write the command set into `dir`, dropping ours for any tool that is
/// switched off. Refuses to overwrite a file this app did not write - the
/// paths are predictable and shared with whatever else the user keeps
/// there. One failure does not abandon the rest, but the first reason is
/// reported.
pub fn write_commands_in(dir: &std::path::Path, disabled: &[String]) -> Result<(), String> {
    write_commands_with(dir, &crate::ai_tools::effective_disabled(disabled))
}

/// `write_commands_in` for a disabled set already made effective
/// (`ai_tools::effective_disabled_under`), so a caller - a test - can say
/// whether app Basic mode is on without touching the process-wide setting.
pub fn write_commands_with(dir: &std::path::Path, effective: &[String]) -> Result<(), String> {
    // An earlier version wrote one top-level GLOBAL file. Leaving it would
    // put `/tcm-testcases` in the picker beside the namespaced set. Only
    // ours, and only when writing the global set.
    if dir == command_dir(&home_dir()) {
        remove_legacy_command(&home_dir());
    }

    std::fs::create_dir_all(dir).map_err(|e| format!("failed to create {}: {e}", dir.display()))?;

    // A tool switched off loses its command; switched back on, it returns.
    let wanted = command_files_in(dir, effective);

    // Sweep the directory itself, not just the paths `COMMANDS` names
    // today: a command that was renamed or dropped from that const (this
    // branch trimmed 17 down to 7) still has its old `.md` file sitting in
    // every existing install, and a loop bounded by the current `COMMANDS`
    // can never see - let alone remove - a file no longer named by it.
    // Ours only: a file without the marker is somebody else's and is never
    // touched.
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let keep = wanted.iter().any(|(p, _)| *p == path);
            if !keep && matches!(std::fs::read_to_string(&path), Ok(t) if t.contains(COMMAND_MARKER)) {
                let _ = std::fs::remove_file(&path);
            }
        }
    }

    let mut first_error: Option<String> = None;
    for (path, contents) in wanted {
        if matches!(std::fs::read_to_string(&path), Ok(t) if !t.contains(COMMAND_MARKER)) {
            let msg = format!(
                "{} already exists and was not written by this app - left alone",
                path.display()
            );
            first_error.get_or_insert(msg);
            continue;
        }
        if let Err(e) = atomic_write(&path, &contents) {
            first_error.get_or_insert(e);
        }
    }
    match first_error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Take a command set away with its registration - a command pointing at
/// tools that are no longer connected is worse than none. Ours only.
fn remove_commands_in(dir: &std::path::Path) -> Result<(), String> {
    let mut paths: Vec<PathBuf> = command_files_in(dir, &[]).into_iter().map(|(p, _)| p).collect();
    if dir == command_dir(&home_dir()) {
        paths.push(legacy_command_path(&home_dir()));
    }
    for path in paths {
        if matches!(std::fs::read_to_string(&path), Ok(t) if t.contains(COMMAND_MARKER)) {
            let _ = std::fs::remove_file(&path);
        }
    }
    // Only if empty - `remove_dir` refuses otherwise, which is exactly the
    // guard wanted when the user has put something of their own in there.
    let _ = std::fs::remove_dir(dir);
    Ok(())
}

// ------------------------------------------------------------ claude code

/// User scope, as before per-repo scoping: still used to retire the app's
/// old global entry. CLI first, PATH second, the config file last.
fn unregister_claude_code(server_name: &str) -> Result<(), String> {
    match claude_cli() {
        Some(cli) => run_claude_mcp_remove(&cli, server_name, "user", None),
        None => match run_claude_mcp_remove(&claude_on_path(), server_name, "user", None) {
            Ok(()) => Ok(()),
            Err(_) => remove_from_file(
                &PathBuf::from(home_dir()).join(".claude.json"),
                "mcpServers",
                server_name,
            ),
        },
    }
}

/// User scope, by the machine-wide choice: `claude mcp add --scope user`,
/// which applies regardless of cwd. CLI first, PATH second, and
/// `~/.claude.json` - the file that command would have written - last,
/// merged the same way every other tool registers.
fn register_claude_code_global(server: &McpServer) -> Result<(), String> {
    let via_file = || merge_into_file(&PathBuf::from(home_dir()).join(".claude.json"), "mcpServers", server);
    if let Some(cli) = claude_cli() {
        return run_claude_mcp_add(&cli, server, "user", None).or_else(|_| via_file());
    }
    match run_claude_mcp_add(&claude_on_path(), server, "user", None) {
        Ok(()) => Ok(()),
        Err(_) => via_file(),
    }
}

/// Local scope: `claude mcp remove --scope local` run INSIDE the repo (the
/// CLI keys local scope on its cwd), falling back to editing the repository's
/// entry in `~/.claude.json` - what that command would have edited. An old
/// project-scope copy in `<repo>/.mcp.json` goes too: it is ours as well.
fn unregister_claude_code_in(root: &str, server_name: &str) -> Result<(), String> {
    let cwd = std::path::Path::new(root);
    let via_file = || remove_local_from_file(&claude_json_path(), root, server_name);
    let local = match claude_cli() {
        Some(cli) => run_claude_mcp_remove(&cli, server_name, "local", Some(cwd)).or_else(|_| via_file()),
        None => match run_claude_mcp_remove(&claude_on_path(), server_name, "local", Some(cwd)) {
            Ok(()) => Ok(()),
            Err(_) => via_file(),
        },
    };
    // An old project-scope copy goes too, but a `.mcp.json` this app cannot
    // read (somebody's half-edited file) must not fail an unregister that
    // removed the local entry: log it and carry on.
    if let Err(e) = remove_from_file(&cwd.join(".mcp.json"), "mcpServers", server_name) {
        crate::applog::warn(format!("could not remove the old project-scope {server_name} entry: {e}"));
    }
    local
}

/// `~/.claude.json`: user scope, the local scope of every repository, and
/// the project approvals.
fn claude_json_path() -> PathBuf {
    PathBuf::from(home_dir()).join(".claude.json")
}

/// Every name a registration of `name` replaces, itself included.
fn claude_names(name: &str) -> Vec<String> {
    std::iter::once(name).chain(superseded_by(name).iter().copied()).map(str::to_string).collect()
}

/// The refusal for a `~/.claude.json` that is empty or not JSON: Claude Code
/// rewrites it while saving, so the honest answer is to try again. Names no
/// path.
const CLAUDE_JSON_BUSY: &str = "Claude Code was saving its settings. Try again in a moment.";

/// Read-modify-write `~/.claude.json` (`update_file_safely`: it re-reads
/// right before writing and starts over if Claude Code wrote in between, so
/// nothing of theirs is lost). A missing file is a new one; an empty or
/// unparseable one is refused with `CLAUDE_JSON_BUSY`.
fn update_claude_json(
    claude_json: &std::path::Path,
    change: &dyn Fn(&str) -> Result<Option<String>, String>,
) -> Result<(), String> {
    let missing = !claude_json.exists();
    let mut edit = |existing: &str| -> Result<Option<String>, String> {
        let text = if missing && existing.trim().is_empty() {
            "{}"
        } else if serde_json::from_str::<serde_json::Value>(existing).is_ok_and(|v| v.is_object()) {
            existing
        } else {
            return Err(CLAUDE_JSON_BUSY.to_string());
        };
        change(text)
    };
    crate::ai_tools::update_file_safely(claude_json, &mut edit, &mut |_| Ok(()), &mut || {}).map(|_| ())
}

/// Write `server` into `root`'s local scope in the Claude config at
/// `claude_json` (created if absent), keeping everything else in it.
pub fn merge_local_into_file(claude_json: &std::path::Path, root: &str, server: &McpServer) -> Result<(), String> {
    update_claude_json(claude_json, &|text| merge_local_entry(text, root, server).map(Some))
}

/// Take `name` out of `root`'s local scope in the Claude config. A missing
/// file or entry is a clean no-op.
pub fn remove_local_from_file(claude_json: &std::path::Path, root: &str, name: &str) -> Result<(), String> {
    if !claude_json.exists() {
        return Ok(());
    }
    update_claude_json(claude_json, &|text| remove_local_entry(text, root, name))
}

/// Move a repository off project scope once it is registered in local
/// scope: take `names` out of `<root>/.mcp.json` (the file stays, with
/// `mcpServers` left empty if that was all it held; other servers are never
/// touched) and out of the repository's approval lists and old backslash
/// key in the Claude config. Best-effort and logged - the registration
/// itself has worked.
pub fn migrate_project_scope(root: &str, claude_json: &std::path::Path, names: &[String]) {
    let mcp = std::path::Path::new(root).join(".mcp.json");
    for name in names {
        if let Err(e) = remove_from_file(&mcp, "mcpServers", name) {
            crate::applog::warn(format!("could not remove the old project-scope {name} entry: {e}"));
        }
    }
    if !claude_json.exists() {
        return;
    }
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    if let Err(e) = update_claude_json(claude_json, &|text| clear_mcpjson_approvals(text, root, &refs)) {
        crate::applog::warn(format!("could not tidy the old project approvals: {e}"));
    }
}

fn run_claude_mcp_remove(
    cli: &std::path::Path,
    server_name: &str,
    scope: &str,
    cwd: Option<&std::path::Path>,
) -> Result<(), String> {
    let output = mcp_remove_command(cli, server_name, scope, cwd)
        .output()
        .map_err(|e| format!("failed to run `claude mcp remove`: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let msg = stderr.trim();
        // Already gone = the state the user asked for.
        if msg.contains("not found") || msg.contains("No MCP server") {
            return Ok(());
        }
        return Err(format!("`claude mcp remove` failed: {msg}"));
    }
    Ok(())
}

/// The Claude Code CLI's absolute path, or None when it is not where the
/// installers put it. See `ai_tools::claude_cli_candidates` for why this
/// does not simply trust PATH.
fn claude_cli() -> Option<PathBuf> {
    crate::ai_tools::claude_cli_candidates(&home_dir(), &appdata_dir())
        .into_iter()
        .find(|p| p.is_file())
}

/// After `server_name` is registered with Claude Code in `scope`, take out
/// every name it supersedes from that same scope, so nobody is left with
/// one server under two names. Only a name `config` - the file that scope
/// lives in: `<repo>/.mcp.json` or `~/.claude.json` - actually carries, so
/// nothing runs for a name that is not there. Through the CLI at `cli`
/// (run in `cwd`, which project scope is keyed on) when there is one; from
/// `config` itself when there is not, or when the CLI fails. Public for
/// `tests/suite/ai_tools.rs`, which drives it with a probe for the CLI.
pub fn retire_superseded_claude(
    cli: Option<&std::path::Path>,
    server_name: &str,
    scope: &str,
    cwd: Option<&std::path::Path>,
    config: &std::path::Path,
) -> Result<(), String> {
    let mut first_error = None;
    // Local scope lives under the repository's own key inside `config`
    // (`~/.claude.json`), not at its top level.
    let local_root = cwd.and_then(|c| c.to_str()).filter(|_| scope == "local");
    for old in superseded_by(server_name) {
        let carried = match local_root {
            Some(r) => local_carries(config, r, old),
            None => config_carries(config, "mcpServers", old),
        };
        if !carried {
            continue;
        }
        let via_cli = match cli {
            Some(c) => run_claude_mcp_remove(c, old, scope, cwd),
            None => Err("no Claude Code CLI".to_string()),
        };
        let via_file = || match local_root {
            Some(r) => remove_local_from_file(config, r, old),
            None => remove_from_file(config, "mcpServers", old),
        };
        if let Err(e) = via_cli.or_else(|_| via_file()) {
            first_error.get_or_insert(e);
        }
    }
    first_error.map_or(Ok(()), Err)
}

/// `retire_superseded_claude` for the real CLI and config, best-effort:
/// the registration itself has worked.
fn retire_superseded_claude_now(server_name: &str, scope: &str, root: Option<&str>) {
    let (cwd, config) = match root {
        Some(r) => (Some(std::path::Path::new(r)), claude_json_path()),
        None => (None, claude_json_path()),
    };
    let cli = claude_cli().unwrap_or_else(claude_on_path);
    if let Err(e) = retire_superseded_claude(Some(&cli), server_name, scope, cwd, &config) {
        crate::applog::warn(format!("could not remove the old name of the {server_name} registration: {e}"));
    }
}

/// Local scope: `claude mcp add --scope local` run INSIDE the repo - the CLI
/// writes `~/.claude.json` under that repository's key. Private to this
/// person and machine, and Claude Code starts it without asking, which the
/// shared `.mcp.json` (project scope) does not: the VS Code extension never
/// approved a project server, so the slash commands showed and the tools did
/// not. The entry points at this machine's install, so it never belonged in
/// a file that is committed. Prefer the CLI (it owns the schema), try PATH
/// when it is not where the installers put it, and edit `~/.claude.json`
/// ourselves as the last resort - an extension-only install has no CLI on
/// PATH.
fn register_claude_code_in(root: &str, server: &McpServer) -> Result<(), String> {
    let cwd = std::path::Path::new(root);
    let via_file = || merge_local_into_file(&claude_json_path(), root, server);
    if let Some(cli) = claude_cli() {
        return run_claude_mcp_add(&cli, server, "local", Some(cwd)).or_else(|_| via_file());
    }
    match run_claude_mcp_add(&claude_on_path(), server, "local", Some(cwd)) {
        Ok(()) => Ok(()),
        Err(_) => via_file(),
    }
}

/// The argument order for `claude mcp add`, exactly as the CLI's docs
/// show it: NAME first, then the `-e` pairs, then `--` and the command.
///
/// The order is load-bearing, not style. The CLI's `-e/--env` option is
/// VARIADIC - it keeps consuming arguments until something option-like or
/// `--` stops it - so env pairs placed before the name swallowed the name
/// too, and the CLI then bound the server binary to `name` and reported
/// `missing required argument 'commandOrUrl'`. Our own server sends no env
/// pairs today; the order is kept right for any server that does.
///
/// Public for `tests/suite/ai_tools.rs` - its only caller runs the real CLI.
pub fn mcp_add_args(server: &McpServer, scope: &str) -> Vec<String> {
    let mut args = vec![
        "mcp".into(),
        "add".into(),
        "--scope".into(),
        scope.into(),
        server.name.clone(),
    ];
    for (k, v) in &server.env {
        args.push("-e".into());
        args.push(format!("{k}={v}"));
    }
    args.push("--".into());
    args.push(server.command.clone());
    args.extend(server.args.iter().cloned());
    args
}

/// The `claude mcp add` process, run DIRECTLY - not through `cmd /C`.
///
/// cmd.exe parsed the command line itself, so an env value containing
/// `& | ^ < >` ran as syntax and `%VAR%` was expanded. std escapes arguments
/// for a `.cmd`/`.bat` target itself (the npm shim) and for an `.exe` the
/// normal way, and refuses an argument it cannot pass safely.
pub fn mcp_add_command(
    cli: &std::path::Path,
    server: &McpServer,
    scope: &str,
    cwd: Option<&std::path::Path>,
) -> Command {
    let mut command = Command::new(cli);
    command.args(mcp_add_args(server, scope));
    if let Some(dir) = cwd {
        command.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn mcp_remove_command(
    cli: &std::path::Path,
    server_name: &str,
    scope: &str,
    cwd: Option<&std::path::Path>,
) -> Command {
    let mut command = Command::new(cli);
    command.args(["mcp", "remove", "--scope", scope, server_name]);
    if let Some(dir) = cwd {
        command.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn run_claude_mcp_add(
    cli: &std::path::Path,
    server: &McpServer,
    scope: &str,
    cwd: Option<&std::path::Path>,
) -> Result<(), String> {
    let output = mcp_add_command(cli, server, scope, cwd)
        .output()
        .map_err(|e| format!("failed to run `claude mcp add`: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("`claude mcp add` failed: {}", stderr.trim()));
    }
    Ok(())
}
