//! AI-tool detection + registration, pure logic (testable with injected
//! paths). `commands/ai_tools.rs` supplies the real home/appdata dirs and
//! PATH probe, and does the actual file/process I/O.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::claude_cli::desktop_data_dirs;

pub use crate::slash_commands::*;

pub const TOOL_SPECS: &[ToolSpec] = &[
    ToolSpec {
        id: "claude-code",
        name: "Claude Code",
        path_cmd: Some("claude"),
        install_dir: Some(".claude"),
        install_appdata_dir: None,
        // claude-code registers via its own CLI, but detection still reads
        // ~/.claude.json to see whether our server is already there.
        installed_in_local: None,
        config_path: |home, _appdata, _local| PathBuf::from(home).join(".claude.json"),
        entry_key: "mcpServers",
        project_config: Some(|root| PathBuf::from(root).join(".mcp.json")),
    },
    ToolSpec {
        id: "claude-desktop",
        name: "Claude Desktop",
        path_cmd: None,
        install_dir: None,
        install_appdata_dir: Some("Claude"),
        installed_in_local: Some(|local| !desktop_data_dirs(local).is_empty()),
        config_path: |_home, appdata, local| claude_desktop_config(appdata, local),
        entry_key: "mcpServers",
        project_config: None,
    },
    ToolSpec {
        id: "vscode",
        name: "VS Code",
        path_cmd: Some("code"),
        install_dir: None,
        install_appdata_dir: None,
        installed_in_local: None,
        config_path: |_home, appdata, _local| {
            PathBuf::from(appdata).join("Code").join("User").join("mcp.json")
        },
        entry_key: "servers",
        project_config: Some(|root| PathBuf::from(root).join(".vscode").join("mcp.json")),
    },
    ToolSpec {
        id: "cursor",
        name: "Cursor",
        path_cmd: None,
        install_dir: Some(".cursor"),
        install_appdata_dir: None,
        installed_in_local: None,
        config_path: |home, _appdata, _local| PathBuf::from(home).join(".cursor").join("mcp.json"),
        entry_key: "mcpServers",
        project_config: Some(|root| PathBuf::from(root).join(".cursor").join("mcp.json")),
    },
    ToolSpec {
        id: "windsurf",
        name: "Windsurf",
        path_cmd: None,
        install_dir: Some(".codeium/windsurf"),
        install_appdata_dir: None,
        installed_in_local: None,
        config_path: |home, _appdata, _local| {
            PathBuf::from(home).join(".codeium").join("windsurf").join("mcp_config.json")
        },
        entry_key: "mcpServers",
        project_config: None,
    },
];

/// Our own MCP server's key in every tool's config. Assistants show a tool
/// as `<server>: <tool>`, so this is the prefix a person reads on every
/// call - short, and the same `tcm` the slash commands are grouped under.
pub const TCM_SERVER: &str = "tcm";

/// The key our server was registered under until it was renamed to
/// `TCM_SERVER`. Nothing writes it any more; it is named here so detection
/// still reports a registration an earlier version made (the AI Bridge tab
/// shows it as needing an update), and so registering `TCM_SERVER` can take
/// it out of the same config - one server under two names would offer
/// every tool twice. Also the name of the old single-file slash command
/// (`legacy_command_path`) and the prefix of the old permission rules
/// (`migrate_claude_permissions`).
pub const LEGACY_TCM_SERVER: &str = "tcm-testcases";

/// A separate database MCP server that earlier versions could register
/// beside ours. The app's own database tools replaced it and nothing
/// registers it any more; it is named here only so detection still reports
/// an entry an earlier version left behind, and the AI Bridge tab can
/// remove it (`commands::ai_tools::remove_legacy_db_server`).
pub const LEGACY_DB_SERVER: &str = "phr-db-mcp";

/// Every server this app manages, including the one it only ever removes
/// now. Anything else in a config is somebody else's and is never touched.
pub const MANAGED_SERVERS: &[&str] = &[TCM_SERVER, LEGACY_TCM_SERVER, LEGACY_DB_SERVER];

/// The names a registration of `server` replaces: registering it takes
/// these out of the same config and scope. Only our own server replaces
/// anything.
pub fn superseded_by(server: &str) -> &'static [&'static str] {
    if server == TCM_SERVER {
        &[LEGACY_TCM_SERVER]
    } else {
        &[]
    }
}

/// Tools an assistant can always call - the AI Bridge tab shows them
/// without a switch, and a saved disabled-list naming one is ignored.
pub const CORE_TOOLS: &[&str] = &[
    "begin_test_case_writing",
    // One guide tool for every job. A topic whose module is off is refused
    // by topic (`mcp::guide_refusal`), so the tool itself is always there.
    "get_guide",
    // Where the starting commands begin: which PBI TCM has selected. A
    // read of the app's own state, so no module owns it.
    "get_current_pbi",
    "get_test_cases",
    "get_bugs",
    "check_spec_coverage",
    "transform_cases",
    // Finishing a draft is part of writing one. A set that cannot be
    // checked, ordered into a run sheet, or merged back from its slices is
    // a set nobody can ship - switching these off left an assistant able to
    // write cases and unable to hand over anything usable.
    "validate_cases",
    "optimize_cases",
    "merge_case_files",
];

/// The Auto Test tools: the Auto Test module's. Where it is on they are
/// listed, switchable and callable like any other tool; where it is off
/// they are not present at all - not listed, no switch, no skill file, and
/// a direct call is refused (`module_of_tool`).
pub const AUTORUN_TOOLS: &[&str] = &[
    "save_autorun_script",
    "get_autorun_script",
    "delete_autorun_script",
    "get_autorun_page",
    "probe_autorun_locator",
    "try_autorun_action",
    "replay_autorun_to_step",
    "start_autorun_discovery",
    "discover_autorun_actions",
    "save_autorun_area",
    "end_autorun_discovery",
    "start_autorun_recording",
    "stop_autorun_recording",
    "reset_autorun_browser",
    "save_autorun_component",
    "get_autorun_failures",
    "record_quirk",
    "record_validation_rule",
    "mark_autorun_suspected_defect",
    "report_case_divergence",
    "rule_case_divergence",
    "clear_autorun_suspected_defect",
    "set_autorun_order",
    "propose_accounts",
    "set_account_lookup",
    "list_environments",
    "switch_environment",
    "sync_account_passwords",
    "search_database_logins",
    "add_database_logins",
    "get_accounts",
    "check_autorun_sign_in",
    "inspect_sign_in_page",
    "propose_sign_in_recipe",
    "save_test_file",
    "get_autorun_network_wait",
    "search_autorun_requests",
    "get_autorun_request",
    "autorun_capture",
    "autorun_har",
    "set_autorun_headers",
    "autorun_cookies",
    "record_explore_change",
    "get_explore_changes",
    "get_kept_actions",
    "save_setup",
    "list_setups",
    "run_setup",
];

/// The network tools: the Auto Test browser's captured requests, HAR files,
/// test headers and cookies. Auto Test's (they are in `AUTORUN_TOOLS`, and
/// ride in its row), and besides that behind the person's own Network
/// tools switch on the AI Bridge tab, which each environment keeps and
/// which is off until they turn it on (`BridgeContext::network_tools`):
/// the proxy lists them only on the app's explicit yes, and the bridge
/// refuses their routes without it (`ai_bridge::network_guard`).
pub const NETWORK_TOOLS: &[&str] = &[
    "search_autorun_requests",
    "get_autorun_request",
    "autorun_capture",
    "autorun_har",
    "set_autorun_headers",
    "autorun_cookies",
];

/// The API template tools: the API Templates module's. A template runs in
/// the same signed-in browser Auto Test drives, so the module hangs off Auto
/// Run. Proving and running one also need the person's own switch
/// (`BridgeContext::api_writes`), which the bridge checks.
pub const API_TEMPLATE_TOOLS: &[&str] = &[
    "list_api_templates",
    "prove_api_template",
    "run_api_template",
    "save_api_flow",
    "get_api_flow_progress",
    "save_api_fixture",
    "run_api_fixture",
    "send_api_request",
    "undo_explore_creates",
];

/// The database tools: the Database Access module's. What they may do is
/// decided by the connection the person chose and the write switch beside
/// it; whether they are there at all, by the module.
pub const DB_TOOLS: &[&str] = &["db_lookup", "db_query"];

/// The Crystal Reports tools: the Crystal Reports module's. They work on
/// the one report TCM has open (`crystal`), and an accepted edit is saved
/// over the file at once; where the module is off they are not present at
/// all, like every module's tools. `preview_report_live` runs the report's
/// stored procedure, so the bridge also wants Database Access on, writes
/// switched on and the dev login, which the server lets write.
pub const CRYSTAL_TOOLS: &[&str] = &[
    "open_report",
    "read_report",
    "edit_report",
    "compare_reports",
    "check_report",
    "preview_report",
    "preview_report_live",
    "get_report_parameters",
    "find_in_report",
    "replace_in_report",
];

/// The Seeder module's tools (cycle clean-up through the PMS seeder).
pub const SEEDER_TOOLS: &[&str] = &["get_cycle_cleanup", "list_cleanup_cycles", "delete_cleanup_cycle"];

/// The module a tool belongs to; `None` for a tool that is part of Core.
/// One function, read by `tools/list`, the call-time refusal, the skill
/// writer and the `--mcp` proxy, so no path can disagree with another
/// about whose a tool is.
pub fn module_of_tool(name: &str) -> Option<crate::modules::Module> {
    use crate::modules::Module;
    if AUTORUN_TOOLS.contains(&name) {
        Some(Module::AutoRun)
    } else if API_TEMPLATE_TOOLS.contains(&name) {
        Some(Module::ApiTemplates)
    } else if DB_TOOLS.contains(&name) {
        Some(Module::DbAccess)
    } else if CRYSTAL_TOOLS.contains(&name) {
        Some(Module::CrystalReports)
    } else if SEEDER_TOOLS.contains(&name) {
        Some(Module::Seeder)
    } else {
        None
    }
}

/// Every tool that belongs to a module, in the order above.
pub fn module_tools() -> impl Iterator<Item = &'static str> {
    AUTORUN_TOOLS.iter().chain(API_TEMPLATE_TOOLS).chain(DB_TOOLS).chain(CRYSTAL_TOOLS).chain(SEEDER_TOOLS).copied()
}

/// Whether this process is a development build: `cargo test` and
/// `tauri dev` compile with debug assertions on, `tauri build` does not.
/// The one place that reads `cfg!(debug_assertions)`, so every other spot
/// that needs the distinction takes a `dev: bool` instead and stays
/// testable for both values without a release build.
pub fn dev_build() -> bool {
    cfg!(debug_assertions)
}

/// The disabled set as it is actually applied: every tool of a module that
/// is off comes first, always; a tool of a module that is on is added only
/// when `disabled` names it. Then whatever the frontend sent, minus the
/// core tools and duplicates, either way. One function, used by
/// tools/list, the call-time refusal and the skill writer, so no path can
/// disagree with another about what is off. `on` is passed in so every
/// combination is testable.
pub fn effective_disabled_for(disabled: &[String], on: &BTreeSet<crate::modules::Module>) -> Vec<String> {
    let mut out: Vec<String> = module_tools()
        .filter(|t| module_of_tool(t).is_some_and(|m| !on.contains(&m)))
        .map(str::to_string)
        .collect();
    for d in disabled {
        if !CORE_TOOLS.contains(&d.as_str()) && !out.iter().any(|o| o == d) {
            out.push(d.clone());
        }
    }
    out
}

/// `effective_disabled_for`, but while `simple` (app Basic mode) the saved
/// list is ignored - the tools Basic mode shows are on - so only the modules
/// that are off take tools away; then the tools Basic mode hides
/// (`simple_view::SIMPLE_HIDDEN_TOOLS`) are added AFTER the core filter so a
/// core tool (begin_test_case_writing...) can be hidden too.
/// A view: the saved list is never changed.
pub fn effective_disabled_under(simple: bool, disabled: &[String], on: &BTreeSet<crate::modules::Module>) -> Vec<String> {
    let effective = effective_disabled_for(if simple { &[] } else { disabled }, on);
    if simple { crate::simple_view::with_hidden(effective) } else { effective }
}

/// `effective_disabled_under` for this process: the modules on now and the
/// saved Basic mode setting. What the slash commands and agent files follow.
pub fn effective_disabled(disabled: &[String]) -> Vec<String> {
    with_experimental(
        effective_disabled_under(crate::simple_view::is_on(), disabled, &crate::modules::current()),
        crate::experimental::tools_offered(),
    )
}

/// The skill tools: Experimental features' own, offered only while that
/// switch is on and Basic mode is off (`experimental::tools_offered`). The
/// proxy hides them unless the app's answer says `experimental: true`, and
/// the bridge refuses their `/skills/` routes (`ai_bridge::experimental_guard_for`).
pub const EXPERIMENTAL_TOOLS: &[&str] = &[
    "get_skill",
    "skill_setup",
    "skill_status",
    "draw_journeys",
    "draw_test_design",
    "skill_publish",
    "skill_upload",
    "ask_user",
    "skill_sources",
    "skill_names",
    "pairwise",
    "define_skill_page",
    "list_skill_pages",
    "remove_skill_page",
];

/// `off` with every experimental tool added (no duplicates) unless they are
/// `offered`, and the tools that ask the person added too unless a screen can
/// answer them (`skills::ask::SCREEN_READY`).
pub fn with_experimental(off: Vec<String>, offered: bool) -> Vec<String> {
    with_experimental_asking(off, offered, crate::skills::ask::asking_offered(offered, crate::skills::ask::SCREEN_READY))
}

/// `with_experimental` with the asking tools' answer passed in: `asking` is
/// whether a screen can answer them (the app's `/tools` answer says, the proxy
/// cannot read the app's switches). Only meaningful while `offered`.
pub fn with_experimental_asking(mut off: Vec<String>, offered: bool, asking: bool) -> Vec<String> {
    for t in EXPERIMENTAL_TOOLS {
        let hidden = !offered || (!asking && crate::skills::ask::ASKING_TOOLS.contains(t));
        if hidden && !off.iter().any(|o| o == t) {
            off.push((*t).to_string());
        }
    }
    off
}

/// The config file Claude Desktop reads. Newer packaged builds moved it from
/// `%APPDATA%\Claude` to a folder under `%LOCALAPPDATA%\Claude-Data`; where
/// that folder exists it wins even before the file does, so a Register writes
/// where Desktop reads.
pub fn claude_desktop_config(appdata: &str, local: &str) -> PathBuf {
    const FILE: &str = "claude_desktop_config.json";
    let dirs = desktop_data_dirs(local);
    dirs.iter()
        .map(|dir| dir.join(FILE))
        .find(|p| p.is_file())
        .or_else(|| dirs.first().map(|dir| dir.join(FILE)))
        .unwrap_or_else(|| PathBuf::from(appdata).join("Claude").join(FILE))
}

/// Static description of one AI tool: where its MCP config lives, how to
/// tell it's installed, and which JSON key holds its server map.
pub struct ToolSpec {
    pub id: &'static str,
    pub name: &'static str,
    /// Command name to probe on PATH (via `where`), if any.
    pub path_cmd: Option<&'static str>,
    /// Directory under `home` whose presence marks the tool installed
    /// (in addition to / instead of a PATH probe).
    pub install_dir: Option<&'static str>,
    /// Directory under `appdata` whose presence marks the tool installed
    /// (for tools with no `~`-rooted marker, e.g. Claude Desktop).
    pub install_appdata_dir: Option<&'static str>,
    /// A further installed check against `%LOCALAPPDATA%`, for a tool that
    /// keeps its data there under a folder name that varies.
    pub installed_in_local: Option<fn(local: &str) -> bool>,
    /// Builds the absolute config-file path from `home` / `appdata` / `local`.
    pub config_path: fn(home: &str, appdata: &str, local: &str) -> PathBuf,
    /// JSON key the server entry lives under (e.g. "mcpServers", "servers").
    pub entry_key: &'static str,
    /// Where a REPOSITORY's own copy of the config lives, for tools that
    /// read one - `None` for tools that only know a global config.
    pub project_config: Option<fn(root: &str) -> PathBuf>,
}

/// One MCP server as it appears in a tool's config file.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct McpServer {
    /// The config key, e.g. "tcm".
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    /// Environment the tool must set when launching it. BTreeMap so the
    /// written config is byte-stable rather than reordering on every save.
    pub env: std::collections::BTreeMap<String, String>,
}

/// What the frontend needs to render one row of the AI-tools list.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct DetectedTool {
    pub id: String,
    pub name: String,
    pub installed: bool,
    /// Which of `MANAGED_SERVERS` this tool's config currently carries.
    pub registered_servers: Vec<String>,
    /// "project" when this row reflects the working repository's config,
    /// "global" when the tool has none and the machine-wide config was read.
    pub scope: String,
    /// Our own servers still sitting in the tool's MACHINE-WIDE config while
    /// this row reads a repository's. A user-scope entry shadows the project
    /// one in most clients, so a leftover from before per-repo scoping is
    /// worth surfacing - the UI offers to retire it. Always empty for a
    /// "global" row, where it would just repeat `registered_servers`.
    pub global_registered_servers: Vec<String>,
    /// Claude Code only: our own servers found in the repository's shared
    /// `.mcp.json` (project scope, where earlier versions registered) or only
    /// under an old backslash project key of `~/.claude.json`. Claude
    /// Code does not start a project-scope server until it is approved, and
    /// the VS Code extension may never ask, so the next Register moves it to
    /// the person's own local scope. Always empty for every other tool.
    pub project_scope_servers: Vec<String>,
}

/// Shared installed-check used by both `detect` (for every tool) and
/// `register_ai_tool` (to refuse registering a tool that isn't there):
/// PATH probe first, then the home/appdata marker directories.
pub fn is_installed(spec: &ToolSpec, home: &str, appdata: &str, local: &str, on_path: &dyn Fn(&str) -> bool) -> bool {
    spec.path_cmd.is_some_and(on_path)
        || spec.install_dir.is_some_and(|dir| PathBuf::from(home).join(dir).is_dir())
        || spec
            .install_appdata_dir
            .is_some_and(|dir| PathBuf::from(appdata).join(dir).is_dir())
        || spec.installed_in_local.is_some_and(|f| f(local))
}

/// The config a registration for `spec` goes into, and which scope that
/// is. A repository wins for every tool that reads one; the two that do
/// not (Claude Desktop, Windsurf) stay global however the app is set.
pub fn config_for(
    spec: &ToolSpec,
    home: &str,
    appdata: &str,
    local: &str,
    root: Option<&str>,
) -> (PathBuf, &'static str, &'static str) {
    match (root, spec.project_config) {
        (Some(r), Some(f)) => (f(r), spec.entry_key, "project"),
        _ => ((spec.config_path)(home, appdata, local), spec.entry_key, "global"),
    }
}

/// Detects installed/registered state for every known tool, given injected
/// base dirs and a PATH probe (so tests never touch the real filesystem).
pub fn detect(home: &str, appdata: &str, local: &str, on_path: &dyn Fn(&str) -> bool) -> Vec<DetectedTool> {
    detect_in(home, appdata, local, on_path, None)
}

/// Detects installed/registered state for every known tool, reading each
/// tool's REPOSITORY config when `root` is given and the tool has one.
pub fn detect_in(
    home: &str,
    appdata: &str,
    local: &str,
    on_path: &dyn Fn(&str) -> bool,
    root: Option<&str>,
) -> Vec<DetectedTool> {
    TOOL_SPECS
        .iter()
        .map(|spec| {
            let installed = is_installed(spec, home, appdata, local, on_path);
            let (config_path, key, scope) = config_for(spec, home, appdata, local, root);
            let mut registered_servers = managed_servers_in(&config_path, key);
            // Claude Code keeps a repository's registration in the person's
            // own `~/.claude.json` (local scope); the repository's `.mcp.json`
            // is the old project scope, still recognised so a Register can
            // move it.
            let mut project_scope_servers = vec![];
            if spec.id == "claude-code" && scope == "project" {
                if let Some(r) = root {
                    let claude_json = (spec.config_path)(home, appdata, local);
                    project_scope_servers = registered_servers.clone();
                    for name in managed_local_servers_in(&claude_json, r) {
                        if !registered_servers.contains(&name) {
                            registered_servers.push(name);
                        }
                    }
                    // A copy under an old backslash key needs moving too.
                    for name in legacy_local_servers_in(&claude_json, r) {
                        if !project_scope_servers.contains(&name) {
                            project_scope_servers.push(name);
                        }
                    }
                }
            }
            // Only for a repository row: on a global row this is the very
            // config already read above.
            let global_registered_servers = if scope == "project" {
                let (global_path, global_key, _) = config_for(spec, home, appdata, local, None);
                managed_servers_in(&global_path, global_key)
            } else {
                vec![]
            };
            DetectedTool {
                id: spec.id.to_string(),
                name: spec.name.to_string(),
                installed,
                registered_servers,
                scope: scope.to_string(),
                global_registered_servers,
                project_scope_servers,
            }
        })
        .collect()
}

/// The server map under `key` in the config at `path`, or None when the
/// file is missing, unparseable or has no such key.
fn server_entries(path: &std::path::Path, key: &str) -> Option<serde_json::Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.get(key).cloned())
}

/// Which of `MANAGED_SERVERS` the config at `path` carries under `key`.
/// A missing or unparseable config reads as "none" - detection reports
/// state, it never repairs a file it could not understand.
fn managed_servers_in(path: &std::path::Path, key: &str) -> Vec<String> {
    let entries = server_entries(path, key);
    MANAGED_SERVERS
        .iter()
        .filter(|name| entries.as_ref().and_then(|e| e.get(**name)).is_some())
        .map(|name| name.to_string())
        .collect()
}

/// Whether the config at `path` carries `name` under `key` - read the same
/// way detection reads it.
pub fn config_carries(path: &std::path::Path, key: &str, name: &str) -> bool {
    server_entries(path, key).is_some_and(|e| e.get(name).is_some())
}

/// Our own server, as it should appear in a config.
pub fn tcm_server(exe: &str) -> McpServer {
    McpServer {
        name: TCM_SERVER.to_string(),
        command: exe.to_string(),
        args: vec!["--mcp".to_string()],
        env: Default::default(),
    }
}

/// Where the Claude Code CLI actually lives, in the order to try.
///
/// Deliberately NOT a PATH lookup. The native installer drops
/// `claude.exe` in `~/.local/bin` and puts that directory on the PATH of
/// the sessions IT starts - it is written to neither `HKCU\Environment`
/// nor the system Path. This app is launched from Explorer and inherits
/// Explorer's environment, so `cmd /C claude ...` came back
/// "'claude' is not recognized" on machines where Claude Code works
/// perfectly well in a terminal or in VS Code. Detection still said
/// "installed", because `~/.claude` exists - so the tool looked ready and
/// registering it failed.
///
/// Measured on a machine with the native install: the exe is at
/// `~/.local/bin/claude.exe`, and that directory appears in neither
/// persisted PATH.
pub fn claude_cli_candidates(home: &str, appdata: &str) -> Vec<PathBuf> {
    let home = PathBuf::from(home);
    let appdata = PathBuf::from(appdata);
    [
        // Native installer (what the VS Code crowd tends to have).
        home.join(".local").join("bin").join("claude.exe"),
        home.join(".local").join("bin").join("claude.cmd"),
        // npm -g: %APPDATA%\npm is normally on the persisted PATH, so
        // these were the installs that always worked.
        appdata.join("npm").join("claude.cmd"),
        appdata.join("npm").join("claude.exe"),
    ]
    .into_iter()
    // Last: the binary the VS Code extension carries, for people who have
    // only the extension and so no `claude` anywhere else.
    .chain(vscode_extension_claude(&home))
    .collect()
}

/// The `claude.exe` bundled with the newest Claude Code VS Code extension:
/// `~/.vscode/extensions/anthropic.claude-code-<version>-<platform>/resources/
/// native-binary/claude.exe` (layout checked on a real install). The newest
/// version folder wins; a folder without the binary is skipped.
fn vscode_extension_claude(home: &std::path::Path) -> Option<PathBuf> {
    let dir = home.join(".vscode").join("extensions");
    let mut found: Vec<(Vec<u64>, PathBuf)> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let rest = name.strip_prefix("anthropic.claude-code-")?;
            let version: Vec<u64> = rest
                .split('-')
                .next()?
                .split('.')
                .map(|n| n.parse().unwrap_or(0))
                .collect();
            let exe = e.path().join("resources").join("native-binary").join("claude.exe");
            exe.is_file().then_some((version, exe))
        })
        .collect();
    found.sort();
    found.pop().map(|(_, exe)| exe)
}

/// Inserts (or replaces) `server`'s entry under `key` in `existing_json`,
/// preserving every other entry and top-level field. Errors on unparseable
/// JSON rather than clobbering it with a fresh file.
///
/// `type: "stdio"` is written for VS Code (the `servers` key), which is
/// what its schema and the company server's own docs expect; the other
/// tools infer it. `env` is omitted entirely when empty rather than
/// written as `{}`.
pub fn merge_entry(existing_json: &str, key: &str, server: &McpServer) -> Result<String, String> {
    let mut root: serde_json::Value = serde_json::from_str(existing_json)
        .map_err(|e| format!("existing config is not valid JSON: {e}"))?;
    if !root.is_object() {
        return Err("existing config is not a JSON object".to_string());
    }
    let root_obj = root.as_object_mut().unwrap();
    let entries = root_obj
        .entry(key.to_string())
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    if !entries.is_object() {
        return Err(format!("\"{key}\" is not a JSON object"));
    }
    let mut entry = serde_json::Map::new();
    if key == "servers" {
        entry.insert("type".into(), serde_json::json!("stdio"));
    }
    entry.insert("command".into(), serde_json::json!(server.command));
    entry.insert("args".into(), serde_json::json!(server.args));
    if !server.env.is_empty() {
        entry.insert("env".into(), serde_json::json!(server.env));
    }
    let entries = entries.as_object_mut().unwrap();
    entries.insert(server.name.clone(), serde_json::Value::Object(entry));
    // Registering under the current name retires the old one in the same
    // config: both would start the same server and offer every tool twice.
    for old in superseded_by(&server.name) {
        entries.remove(*old);
    }
    serde_json::to_string_pretty(&root).map_err(|e| format!("failed to serialize config: {e}"))
}

/// Removes the named server from the tool's config, preserving everything
/// else. `Ok(None)` = the entry wasn't there (nothing to write);
/// `Ok(Some(json))` = write this back. Errors on unparseable input - never
/// fabricate a config we couldn't read.
pub fn remove_entry(
    existing_json: &str,
    key: &str,
    server_name: &str,
) -> Result<Option<String>, String> {
    let mut root: serde_json::Value = serde_json::from_str(existing_json)
        .map_err(|e| format!("existing config is not valid JSON: {e}"))?;
    let Some(entries) = root.get_mut(key).and_then(|v| v.as_object_mut()) else {
        return Ok(None);
    };
    if entries.remove(server_name).is_none() {
        return Ok(None);
    }
    serde_json::to_string_pretty(&root)
        .map(Some)
        .map_err(|e| format!("failed to serialize config: {e}"))
}

// ---------------------------------------------------------------- local scope

/// A path as Claude Code compares project keys: forward slashes, no trailing
/// slash (a drive root keeps its one: `C:/`), case-folded (Windows paths are
/// case-insensitive).
fn claude_key_form(path: &str) -> String {
    forward_form(path).to_lowercase()
}

fn forward_form(path: &str) -> String {
    let p = path.replace('\\', "/");
    let trimmed = p.trim_end_matches('/');
    // `C:\` is the drive root, `C:/` - not `C:`, which is the drive's
    // current folder.
    if trimmed.len() == 2 && trimmed.ends_with(':') {
        return format!("{trimmed}/");
    }
    trimmed.to_string()
}

/// The keys of `~/.claude.json` -> `projects` that name `root`, as
/// (current forward-slash key, legacy backslash keys). Real files carry both
/// forms for one folder: current Claude Code uses the forward-slash one, and
/// the backslash one is left over from older versions.
fn claude_project_keys(config: &serde_json::Value, root: &str) -> (Option<String>, Vec<String>) {
    let want = claude_key_form(root);
    let mut current = None;
    let mut legacy = vec![];
    if let Some(projects) = config.get("projects").and_then(|p| p.as_object()) {
        for k in projects.keys().filter(|k| claude_key_form(k) == want) {
            if k.contains('\\') {
                legacy.push(k.clone());
            } else if current.is_none() {
                current = Some(k.clone());
            }
        }
    }
    (current, legacy)
}

/// The key a WRITE for `root` goes to: always forward-slash. An existing
/// forward-slash key for the same folder is reused (matched without regard
/// to case, keeping its drive-letter case); a legacy backslash key is never
/// written to.
pub fn claude_project_key(config: &serde_json::Value, root: &str) -> String {
    claude_project_keys(config, root).0.unwrap_or_else(|| forward_form(root))
}

/// Every `mcpServers` object `root` has - the current key's first, then the
/// legacy keys' (read only).
fn local_entries_all(config: &serde_json::Value, root: &str) -> Vec<(bool, serde_json::Value)> {
    let (current, legacy) = claude_project_keys(config, root);
    let mut out = vec![];
    for (is_legacy, key) in current.into_iter().map(|k| (false, k)).chain(legacy.into_iter().map(|k| (true, k))) {
        if let Some(e) = config.get("projects").and_then(|p| p.get(&key)).and_then(|p| p.get("mcpServers")) {
            out.push((is_legacy, e.clone()));
        }
    }
    out
}

fn read_json_file(path: &std::path::Path) -> Option<serde_json::Value> {
    std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok())
}

fn managed_in(entries: &[serde_json::Value]) -> Vec<String> {
    MANAGED_SERVERS
        .iter()
        .filter(|name| entries.iter().any(|e| e.get(**name).is_some()))
        .map(|name| name.to_string())
        .collect()
}

/// Which of `MANAGED_SERVERS` `root`'s local scope in the Claude config at
/// `claude_json` carries, under either key form. Unreadable reads as none.
pub fn managed_local_servers_in(claude_json: &std::path::Path, root: &str) -> Vec<String> {
    let all = read_json_file(claude_json).map(|c| local_entries_all(&c, root)).unwrap_or_default();
    managed_in(&all.into_iter().map(|(_, e)| e).collect::<Vec<_>>())
}

/// Which of `MANAGED_SERVERS` sit only in a LEGACY backslash key for `root`
/// (or also there): left over, and moved by the next Register.
pub fn legacy_local_servers_in(claude_json: &std::path::Path, root: &str) -> Vec<String> {
    let all = read_json_file(claude_json).map(|c| local_entries_all(&c, root)).unwrap_or_default();
    managed_in(&all.into_iter().filter(|(l, _)| *l).map(|(_, e)| e).collect::<Vec<_>>())
}

/// Whether `root`'s local scope in `claude_json` carries `name`.
pub fn local_carries(claude_json: &std::path::Path, root: &str, name: &str) -> bool {
    read_json_file(claude_json)
        .map(|c| local_entries_all(&c, root))
        .is_some_and(|all| all.iter().any(|(_, e)| e.get(name).is_some()))
}

/// Whether `root`'s local scope carries `name` pointing at `command` (the
/// installed exe), so a registration is needed only when it is missing or
/// stale.
pub fn local_carries_command(claude_json: &std::path::Path, root: &str, name: &str, command: &str) -> bool {
    read_json_file(claude_json)
        .map(|c| local_entries_all(&c, root))
        .is_some_and(|all| {
            all.iter()
                .any(|(_, e)| e.get(name).and_then(|s| s.get("command")).and_then(|c| c.as_str()) == Some(command))
        })
}

/// Takes `names` out of every LEGACY backslash key of `root`.
fn drop_from_legacy_keys(config: &mut serde_json::Value, root: &str, names: &[&str]) -> bool {
    let (_, legacy) = claude_project_keys(config, root);
    let mut changed = false;
    for key in legacy {
        if let Some(servers) = config
            .get_mut("projects")
            .and_then(|p| p.get_mut(&key))
            .and_then(|p| p.get_mut("mcpServers"))
            .and_then(|s| s.as_object_mut())
        {
            for n in names {
                changed |= servers.remove(*n).is_some();
            }
        }
    }
    changed
}

/// Inserts `server` under `projects[<forward-slash key>].mcpServers` in the
/// Claude config text, replacing a same-named entry and taking out the names
/// it supersedes - and its own name and those from any legacy backslash key,
/// so the move is complete. Every other key, project and server is kept.
/// Errors on unparseable JSON rather than clobbering it.
pub fn merge_local_entry(existing_json: &str, root: &str, server: &McpServer) -> Result<String, String> {
    let mut config: serde_json::Value = serde_json::from_str(existing_json)
        .map_err(|e| format!("existing config is not valid JSON: {e}"))?;
    if !config.is_object() {
        return Err("existing config is not a JSON object".to_string());
    }
    let key = claude_project_key(&config, root);
    let mut ours: Vec<&str> = vec![server.name.as_str()];
    ours.extend(superseded_by(&server.name).iter().copied());
    drop_from_legacy_keys(&mut config, root, &ours);
    let obj = config.as_object_mut().unwrap();
    let projects = obj
        .entry("projects".to_string())
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    let Some(projects) = projects.as_object_mut() else {
        return Err("\"projects\" is not a JSON object".to_string());
    };
    let project = projects
        .entry(key)
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    let Some(project) = project.as_object_mut() else {
        return Err("the project's entry is not a JSON object".to_string());
    };
    let servers = project
        .entry("mcpServers".to_string())
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    let Some(servers) = servers.as_object_mut() else {
        return Err("\"mcpServers\" is not a JSON object".to_string());
    };
    let mut entry = serde_json::Map::new();
    entry.insert("type".into(), serde_json::json!("stdio"));
    entry.insert("command".into(), serde_json::json!(server.command));
    entry.insert("args".into(), serde_json::json!(server.args));
    entry.insert("env".into(), serde_json::json!(server.env));
    servers.insert(server.name.clone(), serde_json::Value::Object(entry));
    for old in superseded_by(&server.name) {
        servers.remove(*old);
    }
    serde_json::to_string_pretty(&config).map_err(|e| format!("failed to serialize config: {e}"))
}

/// Removes `name` from `root`'s local scope in the Claude config text - the
/// current key and any legacy backslash key. `Ok(None)` = it was not there.
pub fn remove_local_entry(existing_json: &str, root: &str, name: &str) -> Result<Option<String>, String> {
    let mut config: serde_json::Value = serde_json::from_str(existing_json)
        .map_err(|e| format!("existing config is not valid JSON: {e}"))?;
    let (current, legacy) = claude_project_keys(&config, root);
    let mut changed = false;
    for key in current.into_iter().chain(legacy) {
        if let Some(servers) = config
            .get_mut("projects")
            .and_then(|p| p.get_mut(&key))
            .and_then(|p| p.get_mut("mcpServers"))
            .and_then(|s| s.as_object_mut())
        {
            changed |= servers.remove(name).is_some();
        }
    }
    if !changed {
        return Ok(None);
    }
    serde_json::to_string_pretty(&config)
        .map(Some)
        .map_err(|e| format!("failed to serialize config: {e}"))
}

/// Tidies `root`'s entries in the Claude config text after a move off
/// project scope: takes `names` out of the approval lists
/// (`enabledMcpjsonServers`, `disabledMcpjsonServers`) of every key form, and
/// out of any legacy backslash key's `mcpServers`. `Ok(None)` = nothing to
/// change. A stale approval is harmless; this only tidies it.
pub fn clear_mcpjson_approvals(existing_json: &str, root: &str, names: &[&str]) -> Result<Option<String>, String> {
    let mut config: serde_json::Value = serde_json::from_str(existing_json)
        .map_err(|e| format!("existing config is not valid JSON: {e}"))?;
    let (current, legacy) = claude_project_keys(&config, root);
    let mut changed = drop_from_legacy_keys(&mut config, root, names);
    for key in current.into_iter().chain(legacy) {
        let Some(project) = config
            .get_mut("projects")
            .and_then(|p| p.get_mut(&key))
            .and_then(|p| p.as_object_mut())
        else {
            continue;
        };
        for list in ["enabledMcpjsonServers", "disabledMcpjsonServers"] {
            if let Some(items) = project.get_mut(list).and_then(|l| l.as_array_mut()) {
                let before = items.len();
                items.retain(|v| !v.as_str().is_some_and(|s| names.contains(&s)));
                changed |= items.len() != before;
            }
        }
    }
    if !changed {
        return Ok(None);
    }
    serde_json::to_string_pretty(&config)
        .map(Some)
        .map_err(|e| format!("failed to serialize config: {e}"))
}

/// The Claude Code permission rule that lets our `db_query` run without the
/// "Allow this tool?" prompt: one tool of one server, never a wildcard.
pub const CLAUDE_DB_QUERY_RULE: &str = "mcp__tcm__db_query";

/// Claude Code names a server's rules `mcp__<server>__<tool>`, and the
/// server alone `mcp__<server>`.
const CLAUDE_RULE_SERVER: &str = "mcp__tcm";
const LEGACY_CLAUDE_RULE_SERVER: &str = "mcp__tcm-testcases";

/// `rule` under the server's current name when it is one of the OLD name's
/// rules - the whole server, or one of its tools - else None. A server
/// whose name merely starts with the old one (`mcp__tcm-testcases-x__...`)
/// is somebody else's.
fn renamed_claude_rule(rule: &str) -> Option<String> {
    if rule == LEGACY_CLAUDE_RULE_SERVER {
        return Some(CLAUDE_RULE_SERVER.to_string());
    }
    rule.strip_prefix(LEGACY_CLAUDE_RULE_SERVER)
        .and_then(|rest| rest.strip_prefix("__"))
        .map(|tool| format!("{CLAUDE_RULE_SERVER}__{tool}"))
}

/// Rename the old name's rules in one permission list, in place: each takes
/// the old one's position, and one whose new form the list already holds
/// is dropped instead of written twice. `only` limits it to the rule that
/// renames to that. Every other entry stays exactly where it was. Answers
/// whether anything changed.
fn rename_claude_rules(list: &mut Vec<serde_json::Value>, only: Option<&str>) -> bool {
    let original = std::mem::take(list);
    let mut changed = false;
    for v in &original {
        let renamed = v
            .as_str()
            .and_then(renamed_claude_rule)
            .filter(|new| only.is_none_or(|o| o == new));
        let Some(new) = renamed else {
            list.push(v.clone());
            continue;
        };
        changed = true;
        let held = |l: &[serde_json::Value]| l.iter().any(|x| x.as_str() == Some(new.as_str()));
        if !held(&original) && !held(list) {
            list.push(serde_json::Value::String(new));
        }
    }
    changed
}

/// A Claude Code settings file's text with every permission rule for the
/// server's OLD name (`mcp__tcm-testcases`, `mcp__tcm-testcases__<tool>`)
/// carried over to the current one, in `permissions.allow`, `deny` and
/// `ask` - so an "always allow" given before the rename still holds after
/// it. Same position, never a duplicate, nothing else touched. `None` when
/// there is nothing to carry over (including an empty file), so an
/// unchanged file is never rewritten. A file that is not a JSON object is
/// refused, as `set_claude_allow` refuses it.
pub fn migrate_claude_permissions(settings: &str) -> Result<Option<String>, String> {
    if settings.trim().is_empty() {
        return Ok(None);
    }
    let mut root: serde_json::Value =
        serde_json::from_str(settings).map_err(|e| format!("could not read the settings file: {e}"))?;
    let obj = root
        .as_object_mut()
        .ok_or_else(|| "the settings file is not a JSON object".to_string())?;
    let Some(perms) = obj.get_mut("permissions").and_then(|p| p.as_object_mut()) else {
        return Ok(None);
    };
    let mut changed = false;
    for key in ["allow", "deny", "ask"] {
        if let Some(list) = perms.get_mut(key).and_then(|l| l.as_array_mut()) {
            changed |= rename_claude_rules(list, None);
        }
    }
    if !changed {
        return Ok(None);
    }
    pretty_like(settings, &root).map(Some)
}

/// A Claude Code settings file's text with `rule` in `permissions.allow`
/// (`on`) or out of it, and nothing else touched - every other rule, key
/// and value is somebody else's. `None` when the file already says what was
/// asked, so an unchanged file is never rewritten.
///
/// The same rule under the server's old name is the same setting: it
/// counts as `rule` being there, and is rewritten to `rule` where it stood
/// (or taken out with it).
///
/// An empty or missing file reads as `{}`. A file that is not a JSON object
/// is refused rather than replaced: it is the person's own settings, and
/// overwriting what the app cannot read would lose it. Taking the rule out
/// also takes out an `allow` list, and then a `permissions` object, that it
/// leaves empty - so switching on and off again leaves the file as it was.
pub fn set_claude_allow(settings: &str, rule: &str, on: bool) -> Result<Option<String>, String> {
    let text = if settings.trim().is_empty() { "{}" } else { settings };
    let mut root: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("could not read the settings file: {e}"))?;
    let obj = root
        .as_object_mut()
        .ok_or_else(|| "the settings file is not a JSON object".to_string())?;

    let renamed = obj
        .get_mut("permissions")
        .and_then(|p| p.get_mut("allow"))
        .and_then(|a| a.as_array_mut())
        .is_some_and(|a| rename_claude_rules(a, Some(rule)));

    let has = obj
        .get("permissions")
        .and_then(|p| p.get("allow"))
        .and_then(|a| a.as_array())
        .is_some_and(|a| a.iter().any(|r| r == rule));
    if has == on && !renamed {
        return Ok(None);
    }

    // `has == on` here means only the rename is left to write.
    if has != on {
        if on {
            let perms = obj
                .entry("permissions")
                .or_insert_with(|| serde_json::json!({}))
                .as_object_mut()
                .ok_or_else(|| "\"permissions\" in the settings file is not an object".to_string())?;
            let allow = perms
                .entry("allow")
                .or_insert_with(|| serde_json::json!([]))
                .as_array_mut()
                .ok_or_else(|| "\"permissions.allow\" in the settings file is not a list".to_string())?;
            allow.push(serde_json::Value::String(rule.to_string()));
        } else if let Some(perms) = obj.get_mut("permissions").and_then(|p| p.as_object_mut()) {
            if let Some(allow) = perms.get_mut("allow").and_then(|a| a.as_array_mut()) {
                allow.retain(|r| r != rule);
                if allow.is_empty() {
                    perms.remove("allow");
                }
            }
            if perms.is_empty() {
                obj.remove("permissions");
            }
        }
    }
    pretty_like(settings, &root).map(Some)
}

/// `root` as JSON text laid out the way `original` was: its indent (a tab,
/// or the number of spaces its first indented line has; two spaces when it
/// has none), its line endings (CRLF when it has any) and a line break at
/// the end when it had one. Key order is the parsed order. A file the
/// person or Claude Code laid out is not reformatted by the app writing one
/// rule.
pub fn pretty_like(original: &str, root: &serde_json::Value) -> Result<String, String> {
    use serde::Serialize;
    let indent: String = original
        .lines()
        .find(|l| l.starts_with([' ', '\t']) && !l.trim().is_empty())
        .map(|l| l.chars().take_while(|c| *c == ' ' || *c == '\t').collect())
        .unwrap_or_else(|| "  ".to_string());
    let mut out = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(indent.as_bytes());
    let mut ser = serde_json::Serializer::with_formatter(&mut out, formatter);
    root.serialize(&mut ser).map_err(|e| format!("failed to serialize settings: {e}"))?;
    let mut text = String::from_utf8(out).map_err(|e| format!("failed to serialize settings: {e}"))?;
    if original.contains("\r\n") {
        text = text.replace('\n', "\r\n");
    }
    if original.ends_with('\n') {
        text.push_str(if original.contains("\r\n") { "\r\n" } else { "\n" });
    }
    Ok(text)
}

/// Cursor's allowlist entry that lets our `db_query` run without asking:
/// `server:tool`, one tool of one server.
pub const CURSOR_DB_QUERY_ENTRY: &str = "tcm:db_query";

/// What "Run database changes without asking" lets run unasked in Claude
/// Code: `db_query`, and `preview_report_live`, which runs a report's
/// stored procedure and is approved like any other procedure call. One
/// switch, so the entries go in and come out together.
pub const CLAUDE_DB_RULES: &[&str] = &[CLAUDE_DB_QUERY_RULE, "mcp__tcm__preview_report_live"];

/// `CLAUDE_DB_RULES` as Cursor's allowlist entries.
pub const CURSOR_DB_ENTRIES: &[&str] = &[CURSOR_DB_QUERY_ENTRY, "tcm:preview_report_live"];

/// The Auto Test tools Claude Code is told to allow without asking while the
/// Auto Test module is on: the ones that drive and save from the browser an
/// assistant is exploring with (open the discovery, try and run actions,
/// read the page, release the browser, save a script or component). Without
/// them Claude Code stops at "Allow this tool?" in the middle of that work.
///
/// Only names the server offers today (a test pins it): the single-action
/// `discover_autorun_action` is gone, `discover_autorun_actions` takes one
/// action or a list; and `release_autorun_browser` is now
/// `reset_autorun_browser` with `release` true (`mcp::RETIRED_TOOLS`).
/// A rule goes in only while its tool is on - the module on, and the person's
/// own switch for it on the AI Bridge tab - and comes out with it.
pub const CLAUDE_AUTORUN_RULES: &[&str] = &[
    "mcp__tcm__start_autorun_discovery",
    "mcp__tcm__discover_autorun_actions",
    "mcp__tcm__try_autorun_action",
    "mcp__tcm__end_autorun_discovery",
    "mcp__tcm__start_autorun_recording",
    "mcp__tcm__stop_autorun_recording",
    "mcp__tcm__inspect_sign_in_page",
    "mcp__tcm__reset_autorun_browser",
    "mcp__tcm__save_autorun_script",
    "mcp__tcm__save_autorun_component",
    "mcp__tcm__get_autorun_page",
    "mcp__tcm__get_kept_actions",
    "mcp__tcm__save_setup",
    "mcp__tcm__list_setups",
    "mcp__tcm__run_setup",
];

/// The API template tools Claude Code is told to allow without asking while
/// the API Templates module is on (and, as above, the person's own switch
/// for each tool). Proving and running a template still needs the person's
/// API templates switch: the bridge checks that, whatever Claude Code asks.
pub const CLAUDE_API_TEMPLATE_RULES: &[&str] = &[
    "mcp__tcm__run_api_template",
    "mcp__tcm__prove_api_template",
    "mcp__tcm__save_api_flow",
];

/// `CLAUDE_AUTORUN_RULES` as Cursor's allowlist entries.
pub const CURSOR_AUTORUN_ENTRIES: &[&str] = &[
    "tcm:start_autorun_discovery",
    "tcm:discover_autorun_actions",
    "tcm:try_autorun_action",
    "tcm:end_autorun_discovery",
    "tcm:start_autorun_recording",
    "tcm:stop_autorun_recording",
    "tcm:inspect_sign_in_page",
    "tcm:reset_autorun_browser",
    "tcm:save_autorun_script",
    "tcm:save_autorun_component",
    "tcm:get_autorun_page",
    "tcm:get_kept_actions",
    "tcm:save_setup",
    "tcm:list_setups",
    "tcm:run_setup",
];

/// `CLAUDE_API_TEMPLATE_RULES` as Cursor's allowlist entries.
pub const CURSOR_API_TEMPLATE_ENTRIES: &[&str] =
    &["tcm:run_api_template", "tcm:prove_api_template", "tcm:save_api_flow"];

/// The skill tools Claude Code is told to allow without asking while
/// Experimental is on: the ones that only read, compute, or write inside the
/// skill workspace. `skill_publish` and `skill_upload` are never here: each
/// needs the person's own yes in TCM. `ask_user` is in the list but has no entry while no screen
/// can answer it (`skills::ask::SCREEN_READY`).
pub const CLAUDE_SKILL_RULES: &[&str] = &[
    "mcp__tcm__get_skill",
    "mcp__tcm__skill_status",
    "mcp__tcm__skill_setup",
    "mcp__tcm__draw_journeys",
    "mcp__tcm__draw_test_design",
    "mcp__tcm__ask_user",
    "mcp__tcm__pairwise",
    "mcp__tcm__skill_sources",
    "mcp__tcm__skill_names",
];

/// `CLAUDE_SKILL_RULES` as Cursor's allowlist entries.
pub const CURSOR_SKILL_ENTRIES: &[&str] = &[
    "tcm:get_skill",
    "tcm:skill_status",
    "tcm:skill_setup",
    "tcm:draw_journeys",
    "tcm:draw_test_design",
    "tcm:ask_user",
    "tcm:pairwise",
    "tcm:skill_sources",
    "tcm:skill_names",
];

/// The tool an allow entry is for: `mcp__tcm__<tool>` (Claude Code) or
/// `tcm:<tool>` (Cursor). An entry of neither shape is returned whole.
pub fn entry_tool(entry: &str) -> &str {
    entry
        .strip_prefix(&format!("mcp__{TCM_SERVER}__"))
        .or_else(|| entry.strip_prefix(&format!("{TCM_SERVER}:")))
        .unwrap_or(entry)
}

/// What the allow files should say about one entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleWant {
    /// In the file.
    Put,
    /// Out of the file.
    Take,
    /// Neither is known yet: whatever the file holds stays.
    Leave,
}

/// Everything that decides which of our entries the allow files hold: the
/// database switch, the modules that are on, and the tools the person
/// switched off on the AI Bridge tab. `disabled` is `None` until the app
/// has been told that list (the first push of the tab's state): an entry
/// for a tool of a module that is ON is then neither written nor taken out,
/// so a start-up repair never writes a rule for a tool the person has
/// switched off.
#[derive(Debug, Clone)]
pub struct AllowState {
    pub db: bool,
    pub modules: BTreeSet<crate::modules::Module>,
    pub disabled: Option<Vec<String>>,
    /// Experimental features offered (`experimental::tools_offered`): the
    /// skill tools' entries are in only while it is.
    pub experimental: bool,
}

impl AllowState {
    /// `tool`'s entry: out while its module is off or the person switched
    /// the tool off, in otherwise (`Leave` while the person's list is not known).
    pub fn want_tool(&self, tool: &str) -> RuleWant {
        self.want_tool_with(tool, crate::skills::ask::SCREEN_READY)
    }

    /// `want_tool` with whether a screen can answer a question passed in: the
    /// tools that ask the person have no entry while none can.
    pub fn want_tool_with(&self, tool: &str, screen_ready: bool) -> RuleWant {
        if EXPERIMENTAL_TOOLS.contains(&tool) && !self.experimental {
            return RuleWant::Take;
        }
        if crate::skills::ask::ASKING_TOOLS.contains(&tool) && !crate::skills::ask::asking_offered(self.experimental, screen_ready) {
            return RuleWant::Take;
        }
        if effective_disabled_for(&[], &self.modules).iter().any(|t| t == tool) {
            return RuleWant::Take;
        }
        match &self.disabled {
            Some(off) if off.iter().any(|t| t == tool) => RuleWant::Take,
            Some(_) => RuleWant::Put,
            None => RuleWant::Leave,
        }
    }
}

/// The entries of one allow file to write and to take out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AllowPlan {
    pub put: Vec<&'static str>,
    pub take: Vec<&'static str>,
}

/// Which of a file's entries (`db`: the database switch's, `autorun` and
/// `api_templates`: the modules') go in and which come out. The database
/// switch decides its own entries alone; the module entries never depend
/// on it.
pub fn plan_allow(
    state: &AllowState,
    db: &[&'static str],
    autorun: &[&'static str],
    api_templates: &[&'static str],
) -> AllowPlan {
    plan_allow_with(state, db, autorun, api_templates, &[])
}

/// `plan_allow` with the Experimental skill tools' entries as well: in while
/// Experimental is on and the tool is not switched off, out otherwise.
pub fn plan_allow_with(
    state: &AllowState,
    db: &[&'static str],
    autorun: &[&'static str],
    api_templates: &[&'static str],
    skills: &[&'static str],
) -> AllowPlan {
    plan_allow_asking(state, db, autorun, api_templates, skills, crate::skills::ask::SCREEN_READY)
}

/// `plan_allow_with` with whether a screen can answer a question passed in.
pub fn plan_allow_asking(
    state: &AllowState,
    db: &[&'static str],
    autorun: &[&'static str],
    api_templates: &[&'static str],
    skills: &[&'static str],
    screen_ready: bool,
) -> AllowPlan {
    let mut plan = AllowPlan::default();
    for e in db {
        if state.db { plan.put.push(e) } else { plan.take.push(e) }
    }
    for e in autorun.iter().chain(api_templates).chain(skills) {
        match state.want_tool_with(entry_tool(e), screen_ready) {
            RuleWant::Put => plan.put.push(e),
            RuleWant::Take => plan.take.push(e),
            RuleWant::Leave => {}
        }
    }
    plan
}

/// `merge` (`set_claude_allow` / `set_cursor_allow`) for each of `entries`
/// in turn: the text with every one of them in (`on`) or out, or `None`
/// when none of them changed it - so an unchanged file is never rewritten.
pub fn merge_all(
    text: &str,
    entries: &[&str],
    on: bool,
    merge: fn(&str, &str, bool) -> Result<Option<String>, String>,
) -> Result<Option<String>, String> {
    let mut changed: Option<String> = None;
    for entry in entries {
        if let Some(next) = merge(changed.as_deref().unwrap_or(text), entry, on)? {
            changed = Some(next);
        }
    }
    Ok(changed)
}

/// `entry` as it read under the server's old name, when it is one of ours.
fn legacy_cursor_entry(entry: &str) -> Option<String> {
    entry
        .strip_prefix(&format!("{TCM_SERVER}:"))
        .map(|tool| format!("{LEGACY_TCM_SERVER}:{tool}"))
}

/// A Cursor `permissions.json`'s text with every `mcpAllowlist` entry for
/// the server's OLD name (`tcm-testcases:<tool>`) carried over to the
/// current one (`tcm:<tool>`) - the Cursor half of
/// `migrate_claude_permissions`. Cursor compares entries case-insensitively,
/// so this does too: the prefix matches in any case, and an entry whose new
/// form the list already holds in any case is dropped rather than written
/// twice. Same position, nothing else touched, `None` when there is
/// nothing to carry over; a file that is not a JSON object is refused.
pub fn migrate_cursor_permissions(permissions: &str) -> Result<Option<String>, String> {
    if permissions.trim().is_empty() {
        return Ok(None);
    }
    let mut root: serde_json::Value =
        serde_json::from_str(permissions).map_err(|e| format!("could not read the permissions file: {e}"))?;
    let obj = root
        .as_object_mut()
        .ok_or_else(|| "the permissions file is not a JSON object".to_string())?;
    let Some(list) = obj.get_mut("mcpAllowlist").and_then(|a| a.as_array_mut()) else {
        return Ok(None);
    };
    let old_prefix = format!("{LEGACY_TCM_SERVER}:");
    let renamed = |v: &serde_json::Value| -> Option<String> {
        let s = v.as_str()?;
        let head = s.get(..old_prefix.len())?;
        head.eq_ignore_ascii_case(&old_prefix)
            .then(|| format!("{TCM_SERVER}:{}", &s[old_prefix.len()..]))
    };
    let held = |l: &[serde_json::Value], e: &str| {
        l.iter().any(|x| x.as_str().is_some_and(|x| x.eq_ignore_ascii_case(e)))
    };
    let original = std::mem::take(list);
    let mut changed = false;
    for v in &original {
        let Some(new) = renamed(v) else {
            list.push(v.clone());
            continue;
        };
        changed = true;
        if !held(&original, &new) && !held(list, &new) {
            list.push(serde_json::Value::String(new));
        }
    }
    if !changed {
        return Ok(None);
    }
    pretty_like(permissions, &root).map(Some)
}

/// A Cursor `permissions.json`'s text with `entry` in `mcpAllowlist` (`on`)
/// or out of it, nothing else touched. `None` when nothing would change.
/// Same rules as `set_claude_allow`: an unreadable file is refused, never
/// replaced, and a list the entry leaves empty goes with it - and the same
/// entry under the server's old name counts as this one and is rewritten.
pub fn set_cursor_allow(permissions: &str, entry: &str, on: bool) -> Result<Option<String>, String> {
    let text = if permissions.trim().is_empty() { "{}" } else { permissions };
    let mut root: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("could not read the permissions file: {e}"))?;
    let obj = root
        .as_object_mut()
        .ok_or_else(|| "the permissions file is not a JSON object".to_string())?;
    let mut renamed = false;
    if let (Some(old), Some(list)) =
        (legacy_cursor_entry(entry), obj.get_mut("mcpAllowlist").and_then(|a| a.as_array_mut()))
    {
        let matches = |v: &serde_json::Value, e: &str| v.as_str().is_some_and(|r| r.eq_ignore_ascii_case(e));
        let original = std::mem::take(list);
        let already = original.iter().any(|v| matches(v, entry));
        for v in &original {
            if !matches(v, &old) {
                list.push(v.clone());
                continue;
            }
            renamed = true;
            if !already && !list.iter().any(|x| matches(x, entry)) {
                list.push(serde_json::Value::String(entry.to_string()));
            }
        }
    }
    let has = obj
        .get("mcpAllowlist")
        .and_then(|a| a.as_array())
        .is_some_and(|a| a.iter().any(|r| r.as_str().is_some_and(|r| r.eq_ignore_ascii_case(entry))));
    if has == on && !renamed {
        return Ok(None);
    }
    // `has == on` here means only the rename is left to write.
    if has != on {
        if on {
            obj.entry("mcpAllowlist")
                .or_insert_with(|| serde_json::json!([]))
                .as_array_mut()
                .ok_or_else(|| "\"mcpAllowlist\" in the permissions file is not a list".to_string())?
                .push(serde_json::Value::String(entry.to_string()));
        } else if let Some(list) = obj.get_mut("mcpAllowlist").and_then(|a| a.as_array_mut()) {
            list.retain(|r| !r.as_str().is_some_and(|r| r.eq_ignore_ascii_case(entry)));
            if list.is_empty() {
                obj.remove("mcpAllowlist");
            }
        }
    }
    pretty_like(permissions, &root).map(Some)
}

/// Writes `contents` to `path` atomically: write to a sibling temp file in
/// the same directory (so the final `rename` stays on one volume - atomic
/// on NTFS), then rename it over `path`. Cleans up the temp file if the
/// rename fails, so a crash mid-write never leaves a half-written config.
/// A rename blocked by another process holding the file (a sharing
/// violation on Windows) is retried with backoff first - see
/// `atomic_write_with`.
pub fn atomic_write(path: &std::path::Path, contents: &str) -> Result<(), String> {
    atomic_write_with(path, contents, |p, s: &str| std::fs::write(p, s), |a, b| std::fs::rename(a, b), std::thread::sleep)
}

/// `atomic_write` for bytes (a downloaded file): the same temp file and
/// rename, so a crash never leaves half a file.
pub fn atomic_write_bytes(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    atomic_write_with(path, bytes, |p, b: &[u8]| std::fs::write(p, b), |a, b| std::fs::rename(a, b), std::thread::sleep)
}

/// The most times `update_file_safely` re-reads a file that changed under it.
pub const FILE_CHANGED_ATTEMPTS: u32 = 5;

/// Read-modify-write a file another program may be writing too, losing
/// nothing of theirs. The file (empty when missing) is read and `edit` makes
/// the new text from it (`None`: nothing to change). `before_write` is told
/// the new text and may refuse it. The file is then read AGAIN, immediately
/// before writing: if it is not what `edit` was given - Claude Code wrote a
/// rule in the meantime - `abandon` undoes what `before_write` did and the
/// whole thing runs again on the new content, up to `FILE_CHANGED_ATTEMPTS`
/// times. The write is atomic (a temp file and a rename). `Ok(true)` when it
/// wrote, `Ok(false)` when there was nothing to change.
pub fn update_file_safely(
    path: &std::path::Path,
    edit: &mut dyn FnMut(&str) -> Result<Option<String>, String>,
    before_write: &mut dyn FnMut(&str) -> Result<(), String>,
    abandon: &mut dyn FnMut(),
) -> Result<bool, String> {
    let read = || match std::fs::read_to_string(path) {
        Ok(s) => Ok(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("could not read {}: {e}", path.display())),
    };
    for _ in 0..FILE_CHANGED_ATTEMPTS {
        let existing = read()?;
        let Some(next) = edit(&existing)? else { return Ok(false) };
        before_write(&next)?;
        if read()? != existing {
            abandon();
            continue;
        }
        let written = match path.parent() {
            Some(parent) => std::fs::create_dir_all(parent)
                .map_err(|e| format!("could not create {}: {e}", parent.display())),
            None => Ok(()),
        }
        .and_then(|()| atomic_write(path, &next));
        if let Err(e) = written {
            abandon();
            return Err(e);
        }
        return Ok(true);
    }
    Err("the settings file kept changing while the app wrote to it".to_string())
}

/// How long to wait before each retry of a rename another process blocked.
pub const RENAME_RETRY_WAITS_MS: [u64; 5] = [50, 100, 200, 400, 800];

/// A rename Windows refused because another process has the target open -
/// antivirus scanning the file just written, an editor, the search indexer.
/// Usually gone within a moment, so worth waiting out.
fn held_by_another_process(e: &std::io::Error) -> bool {
    // 32 = ERROR_SHARING_VIOLATION, 5 = ERROR_ACCESS_DENIED.
    e.kind() == std::io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(32) | Some(5))
}

/// `rename(from, to)` retried after each of `RENAME_RETRY_WAITS_MS` while
/// another process (antivirus, the indexer) holds something in the way.
/// Any other failure, or the last retry's, is returned as a sentence naming
/// no path.
pub fn rename_retrying(
    from: &std::path::Path,
    to: &std::path::Path,
    rename: &mut dyn FnMut(&std::path::Path, &std::path::Path) -> std::io::Result<()>,
    sleep: &mut dyn FnMut(std::time::Duration),
) -> Result<(), String> {
    rename_retrying_waits(from, to, rename, sleep, &RENAME_RETRY_WAITS_MS)
}

/// `rename_retrying` with its own list of waits (milliseconds), for the
/// rare rename worth a longer patience.
pub fn rename_retrying_waits(
    from: &std::path::Path,
    to: &std::path::Path,
    rename: &mut dyn FnMut(&std::path::Path, &std::path::Path) -> std::io::Result<()>,
    sleep: &mut dyn FnMut(std::time::Duration),
    waits_ms: &[u64],
) -> Result<(), String> {
    let mut result = rename(from, to);
    for &wait in waits_ms {
        match &result {
            Err(e) if held_by_another_process(e) => {
                sleep(std::time::Duration::from_millis(wait));
                result = rename(from, to);
            }
            _ => break,
        }
    }
    result.map_err(|e| format!("a folder could not be moved into place: {e}"))
}

/// `atomic_write` with the file operations and the wait passed in - the
/// seam tests/suite/ai_tools.rs drives. A rename that fails because another
/// process holds the file is retried after each of `RENAME_RETRY_WAITS_MS`;
/// any other failure, or the last retry's, removes the temp file and
/// returns the error. So does a temp write that fails part-way.
pub fn atomic_write_with<C: ?Sized>(
    path: &std::path::Path,
    contents: &C,
    write: impl FnOnce(&std::path::Path, &C) -> std::io::Result<()>,
    mut rename: impl FnMut(&std::path::Path, &std::path::Path) -> std::io::Result<()>,
    mut sleep: impl FnMut(std::time::Duration),
) -> Result<(), String> {
    let parent = path.parent().ok_or_else(|| format!("{} has no parent directory", path.display()))?;
    let file_name = path
        .file_name()
        .ok_or_else(|| format!("{} has no file name", path.display()))?
        .to_string_lossy();
    // Its own name per call: two threads of this process writing one path at
    // once must never share a temp file, or each renames the other's half.
    static NEXT_TEMP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT_TEMP.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let tmp_path = parent.join(format!("{file_name}.tcm-tmp-{}-{n}", std::process::id()));

    if let Err(e) = write(&tmp_path, contents) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("failed to write temp file {}: {e}", tmp_path.display()));
    }

    let mut result = rename(&tmp_path, path);
    for wait in RENAME_RETRY_WAITS_MS {
        match &result {
            Err(e) if held_by_another_process(e) => {
                sleep(std::time::Duration::from_millis(wait));
                result = rename(&tmp_path, path);
            }
            _ => break,
        }
    }
    if let Err(e) = result {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("failed to move temp file into place at {}: {e}", path.display()));
    }
    Ok(())
}
