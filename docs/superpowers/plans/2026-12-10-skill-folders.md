# Skill Folders Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The test case generation skill (its two slash commands and every skill tool) works only in folders the person lists in Settings → Skills → Skill folders, each with its own switch.

**Architecture:** The list lives in `AppSettings.skill_folders` (`app-settings.json`, Rust-owned). Every `tcm` connector sends the folder it was started in, percent-encoded, in a new `x-tcm-agent-folder` header. Relayed messages carry it in `RelayedIdentity`.
- The bridge listener decides once per request whether that folder is a switched-on skill folder or inside one. If it is not, the `/tools` answer goes out with `experimental: false` and `skill_folder_only: true`, so every connector, old or new, hides the skill tools. `/skills/` routes are refused with the spec's sentence.
- The skill commands leave the ordinary `tcm:*` set. They are written only into `<folder>/.claude/commands/tcm/` of each switched-on skill folder, and that folder also gets TCM's server in Claude Code local scope.
- The webview reads the list from the existing `["app-settings"]` query. It edits the list through three new commands that return `AppSettings`.

**Tech Stack:** Rust (Tauri 2, tauri-specta, serde, reqwest blocking, `urlencoding`), React 19 + TypeScript, TanStack Query, vitest + Testing Library.

**Spec:** `docs/superpowers/specs/2026-12-10-skill-folders-design.md` (approved 2026-12-10).

## Global Constraints

- A development build refuses every change to AI-tool settings (`dev_identity.rs`), and that includes skill folders. Every new write command calls `not_in_dev()`.
- The list is kept on the Rust side in the app's data folder, through the existing persistence (`app_settings`). Never use a `localStorage` key for it.
- Every new command calls `crate::experimental::require()`.
- Bindings are generated (`cd src-tauri && cargo test --test bindings`), never hand-edited. Only Task 2 and Task 6 change them, in that order.
- No path in user-facing errors, and the connector's folder is never logged. Failures say "Settings → Logs has the details".
- Theme tokens only, icons from `src/lib/actionIcons.ts`, and no label ending in "…" or "...". `tests/ui-consistency.test.ts` is never weakened.
- One job per file.
- Rust tests go only in `src-tauri/tests/suite/`, one module per file, with a `mod` line in `suite/main.rs`. Never use `#[cfg(test)]` in `src/`.
- Caching keeps one implementation per side. The webview reuses the `["app-settings"]` query, and no new cache is added.
- Run one build or test command at a time, and never set `CARGO_TARGET_DIR` or `--target-dir`. Another agent may be running cargo in this checkout: wait for it.
- Commits use a bash heredoc, `git commit -F - <<'EOF' … EOF`, and end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Confirm with `git log -1`. Stage files by name.
- Never name the Settings unlock or secret mode. Say "Auto Test", not "Auto Run", in any user-facing text.
- The changelog is not part of this plan. Its entry lands with the release, in end-user words.
- Do not touch `docs/superpowers/plans/2026-12-10-question-answers-panel.md`. Another round may change `src/screens/TestCaseGenerator/index.tsx`, so keep this plan's edit there to one import and one element.

## Rulings this plan makes

- **Starting folder.** The proxy takes it from `std::env::current_dir()` once, at start. Claude Code, in a terminal and in the VS Code extension, starts a stdio server in its project folder. Task 9 checks that by hand for both clients. If either fails, the fallback is the MCP `roots` request, described in Task 9 and not built unless the check fails.
  - Cost if wrong: in that client the skill tools stay hidden, which is the safe direction.
- **Where the decision is made.** The bridge listener (`ai_bridge/server.rs`) decides, through `route_in_folder`. `route_as` does not: TCM's own screen never goes through the bridge, and the existing `route(...)` tests keep their meaning.
  - The `/tools` answer is folded (`experimental: false`, `skill_folder_only: true`), so a connector from before this change also hides the tools.
  - The `/skills/` refusal covers a connector that sends no folder: no folder means the tools are not offered.
- **The header.** It is `x-tcm-agent-folder`, with the value `urlencoding::encode(path)`. An encoded value over 1024 bytes, or an empty one, is not sent, so the caller is treated as outside every skill folder. The listener's head allowance grows from 1 KiB to 2 KiB, so a full 64 KiB body still fits.
- **"Inside one".** A folder is inside a skill folder when it is the same folder or below it. Both paths are trimmed, `/` becomes `\`, a `\\?\` prefix is dropped, trailing separators are ignored, and the comparison is case-insensitive (`to_lowercase`). A sibling that only shares a prefix (`C:\Proj` and `C:\Project`) is not inside.
- **Refused folders.** The home folder and a drive root are refused as skill folders. The home folder's `.claude/commands/tcm` *is* the machine-wide folder, and either one would make the skill available almost everywhere.
- **Other AI tools.** Only Claude Code gets slash commands today, so only Claude Code gets the skill commands and the local-scope registration in a skill folder.
- **Switch off and Remove.** Both delete only TCM's own skill command files (marker-stamped, skill stems) in that folder. The Claude Code local registration stays, because the folder may also be a working repository and the spec names command files only.
- **Failed registration.** When registration in a folder fails, that folder's commands are not written, the same rule as `register_server`: a command without its tools is worse than none. The first error is reported, and the other folders carry on.
- **Allow rules.** Skill folders get no allow-file writes in this round. Claude Code asks once per tool there. This goes on `docs/backlog.html` in Task 9.
- **Pure moves first (one job per file).** This round changes the slash-command job in `ai_tools.rs` (2,389 lines) and the command-file writers in `commands/ai_tools.rs` (1,827 lines), so both move into their own files first. The database-login commands in `commands/ai_tools.rs` are not touched in this round and stay where they are.

## Review Focus

1. **A folder path with spaces or non-ASCII letters** (`C:\Users\Jöhn\My Work`). The request must still go out, and the folder must arrive intact. A raw non-ASCII header value would fail every bridge call. Test: Task 3, `the_folder_header_round_trips_any_path` and `every_request_names_the_folder_in_force`.
2. **The same folder spelled differently** by the folder picker and by Claude Code's working directory (case, `/` against `\`, a trailing `\`, `\\?\`), and a sibling folder sharing a prefix. These must match, and the sibling must not. Test: Task 2, `spellings_of_one_folder_are_the_same` and `inside_means_the_folder_or_below_never_a_sibling`.
3. **A skill folder that is also a working repository.** The ordinary command sync must not sweep the skill commands away, and switching the skill folder off must not take the ordinary commands. Test: Task 5, `a_skill_folder_that_is_also_a_repository_keeps_both_sets`.
4. **Someone else's file named `generate-test-cases.md`**, in a skill folder or in the machine-wide folder. It is never overwritten or removed. Only TCM's marker-stamped copy goes. Test: Task 5, `the_old_machine_wide_copy_goes_but_a_strangers_file_stays`.
5. **A skill folder deleted or renamed on disk after it was added.** A sync must not create it again, and switching it off or removing it must still work. Test: Task 6, `a_folder_gone_from_disk_is_not_made_again`.

---

## File Structure

| File | Job |
|---|---|
| `src-tauri/src/slash_commands.rs` (new, Task 1 move) | The generated slash commands and agent files: `CommandSpec`, `COMMANDS`, the command and agent folders, the markdown builders, `command_files_in`. `ai_tools.rs` re-exports it. |
| `src-tauri/src/commands/command_files.rs` (new, Task 1 move) | Writing and removing TCM's command and agent files in a folder, plus `sync_commands` and `sync_agents`. `commands/ai_tools.rs` re-exports it. |
| `src-tauri/src/skill_folders.rs` (new) | The list model, the path rules (same folder, inside), list changes, and the refusal sentence. |
| `src-tauri/src/app_settings.rs` | Gains the `skill_folders` field and a sanitiser for a bad stored value. |
| `src-tauri/src/mcp/identity.rs`, `mcp/bridge.rs`, `mcp/stdio.rs` | The connector names its folder on every bridge request. |
| `src-tauri/src/ai_bridge/server.rs`, `src-tauri/src/mcp_relay.rs` | Read the folder header, carry it through the relay, and give the list version per folder. |
| `src-tauri/src/ai_bridge/skill_folder_gate.rs` (new) | The listener's decision: the `/skills/` guard, the folded `/tools` answer, and `route_in_folder`. |
| `src-tauri/src/mcp/policy.rs`, `mcp/dispatch.rs` | The proxy words the call-time refusal. |
| `src-tauri/src/commands/skill_folder_sync.rs` (new) | Which skill folders get which files and registrations, after a change and on every sync. |
| `src-tauri/src/commands/skill_folders.rs` (new) | The three Tauri commands. |
| `src/lib/skillFolders.ts` (new) | `useSkillFolders()` and `folderName()`. |
| `src/lib/settingsFocus.ts` (new) | A one-shot "scroll Settings to this section" request. |
| `src/components/settings/SkillFoldersSection.tsx` (new) | The list UI inside the Skills card. |
| `src/screens/TestCaseGenerator/SkillFolderLine.tsx` (new) | "Set up for: …", or "No skill folder yet" with its button. |

---

### Task 1: Pure moves: slash commands and command files get their own files (Rust)

**Files:**
- Create: `src-tauri/src/slash_commands.rs`. It takes from `src-tauri/src/ai_tools.rs`:
  - `COMMAND_MARKER` (about line 125);
  - the `COMMANDS` doc comment and const (about lines 375-954);
  - everything from `pub struct CommandSpec` through `pub fn command_markdown` (about lines 1139-1384): `command_dir`, `project_command_dir`, `agent_dir`, `project_agent_dir`, `AGENT_PREFIX`, `agent_markdown`, `agent_files_in`, `agent_files_on`, `legacy_command_path`, `remove_legacy_command`, `command_files`, `command_files_for`, `command_files_in`, `command_off`, `RENAMED_COMMANDS`, `renamed_line`, `renamed_command_markdown`, `yaml_scalar`, `command_markdown`.
- Create: `src-tauri/src/commands/command_files.rs`. It takes from `src-tauri/src/commands/ai_tools.rs` everything from `pub fn sync_commands` through `fn remove_commands_in` (about lines 1280-1504): `sync_commands`, `sync_folders`, `clone_now`, `sync_agents`, `is_our_agent_file`, `write_agents_in`, `write_agents_on`, `remove_agents_in`, `write_commands_in`, `write_commands_with`, `remove_commands_in`.
- Modify: `src-tauri/src/lib.rs` (add `pub mod slash_commands;`), `src-tauri/src/commands/mod.rs` (add `pub mod command_files;`).
- Modify: `src-tauri/src/ai_tools.rs`: add `pub use crate::slash_commands::*;`.
- Modify: `src-tauri/src/commands/ai_tools.rs`:
  - add `pub use super::command_files::{sync_agents, sync_commands, write_agents_in, write_agents_on, remove_agents_in, write_commands_in, write_commands_with};`;
  - `fn home_dir`, `fn not_in_dev` and `fn register_claude_code_in` become `pub(crate)`;
  - `remove_commands_in` is `pub(crate)` in its new home and imported here.
- Test: `src-tauri/tests/suite/ai_tools.rs` (the `every_place_that_proposes_accounts_names_the_password_lookup_and_the_user_table` places list), `src-tauri/tests/suite/dev_identity.rs` (`a_development_build_does_not_change_the_ai_tools_settings`).

**Interfaces:**
- Produces: every moved item keeps its name, signature and visibility. These paths still resolve through the re-exports: `v2_lib::ai_tools::COMMANDS`, `v2_lib::ai_tools::command_files_in`, `v2_lib::commands::ai_tools::write_commands_with`, and the rest. `crate::commands::ai_tools::{home_dir, not_in_dev, register_claude_code_in}` are `pub(crate)`.

- [ ] **Step 1: Move the code.** Cut and paste only. No line inside a moved item changes, except the `use` lines each new file needs. Doc comments travel with their item.

- [ ] **Step 2: Run the two source scans to see them fail**

Run: `cd src-tauri && cargo test --test suite every_place_that_proposes_accounts`
Expected: FAIL, because the command bodies holding `HS_SM_USER_ACCOUNT` now live in `slash_commands.rs`.
Run: `cd src-tauri && cargo test --test suite a_development_build_does_not_change_the_ai_tools_settings`
Expected: FAIL on `pub fn sync_commands(`.

- [ ] **Step 3: Point the scans at the moved text**

In `ai_tools.rs` (suite), the `"ai_tools.rs"` entry reads both files as one text:

```rust
("ai_tools.rs + slash_commands.rs", flatten(&[include_str!("../../src/ai_tools.rs"), include_str!("../../src/slash_commands.rs")].concat().replace("\",\r\n", " ").replace("\"", ""))),
```

In `dev_identity.rs`, `src` becomes `commands/ai_tools.rs` followed by `commands/command_files.rs`. Both are read with `std::fs::read_to_string` and pushed into one `String`. The list of functions checked does not change.

- [ ] **Step 4: Run the whole Rust suite, the bindings and the frontend suite (one at a time)**

Run: `cd src-tauri && cargo test --tests`
Expected: PASS (the same count as before the move).
Run: `cd src-tauri && cargo test --test bindings && cd .. && git diff --exit-code src/bindings.ts`
Expected: exit 0. A pure move changes no binding.
Run: `npm test`
Expected: PASS. `tests/lib/mcpTools.test.ts` reads tool consts that stay in `ai_tools.rs`.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/slash_commands.rs src-tauri/src/commands/command_files.rs src-tauri/src/ai_tools.rs src-tauri/src/commands/ai_tools.rs src-tauri/src/lib.rs src-tauri/src/commands/mod.rs src-tauri/tests/suite/ai_tools.rs src-tauri/tests/suite/dev_identity.rs
git commit -F - <<'EOF'
refactor(v2): slash commands and command files move to their own files

Pure moves: ai_tools.rs keeps its other jobs and re-exports the slash
command job; commands/ai_tools.rs re-exports the command-file writers.

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 2: The skill folders list and its path rules (Rust, Bindings: yes)

**Files:**
- Create: `src-tauri/src/skill_folders.rs`
- Modify: `src-tauri/src/lib.rs` (`pub mod skill_folders;`), `src-tauri/src/app_settings.rs` (field, default, sanitiser in `load`)
- Generated: `src/bindings.ts`
- Test: `src-tauri/tests/suite/skill_folders.rs` (+ `mod skill_folders;` in `suite/main.rs`)

**Interfaces:**
- Produces (in `crate::skill_folders`):
  - `#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)] pub struct SkillFolder { pub path: String, pub enabled: bool }`
  - `pub enum FolderChange { Add(String), Remove(String), SetEnabled(String, bool) }`
  - `pub const NOT_A_SKILL_FOLDER: &str = "The test case generation skill is set up for chosen folders only. Add this folder in Settings → Skills → Skill folders.";`
  - `pub const NOT_FOUND: &str = "That folder could not be found. Pick it again.";`
  - `pub const TOO_WIDE: &str = "Pick a project folder. Your home folder or a whole drive would make the skill available almost everywhere.";`
  - `pub fn same_path(a: &str, b: &str) -> bool`
  - `pub fn is_within(folder: &str, root: &str) -> bool`
  - `pub fn covers(list: &[SkillFolder], folder: &str) -> bool`: some *enabled* entry with `is_within(folder, entry.path)`.
  - `pub fn here(folder: Option<&str>) -> bool`: `false` for `None`, otherwise `covers(&current(), f)`.
  - `pub fn current() -> Vec<SkillFolder>`: `crate::app_settings::current().skill_folders`.
  - `pub fn changed(list: &[SkillFolder], change: &FolderChange, home: &str) -> Result<Vec<SkillFolder>, String>`
  - `pub fn command_dir_is_on(list: &[SkillFolder], dir: &std::path::Path) -> bool`: some enabled entry whose `crate::ai_tools::project_command_dir(&entry.path)` is `same_path` as `dir`.
- `AppSettings` gains `pub skill_folders: Vec<SkillFolder>`, with default `Vec::new()`.

- [ ] **Step 1: Write the failing tests** in `tests/suite/skill_folders.rs`:

```rust
use v2_lib::skill_folders::{changed, command_dir_is_on, covers, is_within, same_path, FolderChange, SkillFolder, NOT_A_SKILL_FOLDER, NOT_FOUND, TOO_WIDE};

fn on(p: &str) -> SkillFolder { SkillFolder { path: p.into(), enabled: true } }
fn off(p: &str) -> SkillFolder { SkillFolder { path: p.into(), enabled: false } }

#[test]
fn spellings_of_one_folder_are_the_same() {
    assert!(same_path(r"C:\Work\Proj", "c:/work/proj/"));
    assert!(same_path(r"C:\Work\Proj\\", r"\\?\C:\Work\Proj"));
    assert!(same_path(r"C:\Users\Jöhn\My Work", r"c:\users\JÖHN\my work"));
    assert!(!same_path(r"C:\Work\Proj", r"C:\Work\Project"));
}

#[test]
fn inside_means_the_folder_or_below_never_a_sibling() {
    assert!(is_within(r"C:\Work\Proj", r"C:\Work\Proj"));
    assert!(is_within("c:/work/proj/sub/deeper", r"C:\Work\Proj\"));
    assert!(!is_within(r"C:\Work\Project", r"C:\Work\Proj"));
    assert!(!is_within(r"C:\Work", r"C:\Work\Proj"));
}

#[test]
fn only_a_switched_on_folder_covers() {
    let list = vec![on(r"C:\A"), off(r"C:\B")];
    assert!(covers(&list, r"C:\A\x"));
    assert!(!covers(&list, r"C:\B"));
    assert!(!covers(&[], r"C:\A"));
}

#[test]
fn adding_dedupes_by_spelling_and_switches_on() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().to_string_lossy().to_string();
    let home = r"C:\NotHere";
    let once = changed(&[], &FolderChange::Add(p.clone()), home).unwrap();
    assert_eq!(once, vec![on(&p)]);
    let again = changed(&[off(&p.to_uppercase())], &FolderChange::Add(format!("{p}\\")), home).unwrap();
    assert_eq!(again.len(), 1);
    assert!(again[0].enabled);
}

#[test]
fn home_and_a_drive_root_are_refused() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().to_string_lossy().to_string();
    assert_eq!(changed(&[], &FolderChange::Add(home.clone()), &home), Err(TOO_WIDE.to_string()));
    assert_eq!(changed(&[], &FolderChange::Add(r"C:\".into()), &home), Err(TOO_WIDE.to_string()));
}

#[test]
fn a_missing_or_relative_folder_is_refused_without_naming_it() {
    let got = changed(&[], &FolderChange::Add(r"C:\no\such\folder-xyz".into()), r"C:\H");
    assert_eq!(got, Err(NOT_FOUND.to_string()));
    assert_eq!(changed(&[], &FolderChange::Add("relative".into()), r"C:\H"), Err(NOT_FOUND.to_string()));
    for s in [NOT_FOUND, TOO_WIDE, NOT_A_SKILL_FOLDER] {
        assert!(!s.contains(":\\") && !s.contains("http") && !s.ends_with('…'), "{s}");
    }
}

#[test]
fn remove_and_switch_find_the_entry_by_spelling() {
    let list = vec![on(r"C:\A"), on(r"C:\B")];
    assert_eq!(changed(&list, &FolderChange::Remove("c:/a/".into()), "").unwrap(), vec![on(r"C:\B")]);
    assert_eq!(changed(&list, &FolderChange::SetEnabled("C:/B".into(), false), "").unwrap(), vec![on(r"C:\A"), off(r"C:\B")]);
    // An unknown folder changes nothing and is not an error.
    assert_eq!(changed(&list, &FolderChange::Remove(r"C:\Z".into()), "").unwrap(), list);
}

#[test]
fn the_command_dir_of_a_switched_on_folder_is_known() {
    let list = vec![on(r"C:\A"), off(r"C:\B")];
    assert!(command_dir_is_on(&list, std::path::Path::new(r"c:\a\.claude\commands\tcm")));
    assert!(!command_dir_is_on(&list, std::path::Path::new(r"C:\B\.claude\commands\tcm")));
}

#[test]
fn a_bad_stored_list_keeps_the_other_settings() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("app-settings.json"), r#"{"experimental":true,"skill_folders":"C:\\x"}"#).unwrap();
    let s = v2_lib::app_settings::load(d.path());
    assert!(s.experimental);
    assert!(s.skill_folders.is_empty());
    std::fs::write(d.path().join("app-settings.json"), r#"{"experimental":true,"skill_folders":[{"path":"C:\\a","enabled":true},{"path":5},{"path":" ","enabled":true}]}"#).unwrap();
    let s = v2_lib::app_settings::load(d.path());
    assert!(s.experimental);
    assert_eq!(s.skill_folders, vec![on(r"C:\a")]);
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cd src-tauri && cargo test --test suite skill_folders::`
Expected: FAIL to compile (`skill_folders` not found).

- [ ] **Step 3: Implement `src-tauri/src/skill_folders.rs` and the settings field**
  - Every comparison goes through one private `fn norm(p: &str) -> String`: trim, replace `/` with `\`, strip `\\?\`, trim trailing `\`, `to_lowercase()`.
  - `is_within`: `n(f) == n(r) || n(f).starts_with(&format!("{}\\", n(r)))`.
  - `changed(Add)`: the path must be absolute and an existing directory (`NOT_FOUND`), and must not be `same_path` as `home` or have `Path::parent() == None` (`TOO_WIDE`). An entry that already exists keeps its stored spelling and becomes enabled. A new one is appended with the trimmed path.
  - In `app_settings.rs`, add `fn without_unusable_skill_folders(v: Value) -> Value`, chained in `load` beside the two existing sanitisers. A non-array value drops the key. An array keeps only the elements that deserialise to `SkillFolder` with a non-blank path.

- [ ] **Step 4: Run the tests, then regenerate and check the bindings**

Run: `cd src-tauri && cargo test --test suite skill_folders::`
Expected: PASS.
Run: `cd src-tauri && cargo test --test bindings`
Expected: PASS. `src/bindings.ts` now has `SkillFolder` and `AppSettings.skill_folders`.
Run: `npx tsc --noEmit`
Expected: no errors.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/skill_folders.rs src-tauri/src/app_settings.rs src-tauri/src/lib.rs src/bindings.ts src-tauri/tests/suite/skill_folders.rs src-tauri/tests/suite/main.rs
git commit -F - <<'EOF'
feat(v2): skill folders list kept in the app settings, with its path rules

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 3: The connector names its folder on every bridge request (Rust)

**Files:**
- Modify: `src-tauri/src/mcp/identity.rs`: header, encode and decode, the start folder, `RelayedIdentity.folder`, `Relayed::Folder`, `with_folder_only`.
- Modify: `src-tauri/src/mcp/bridge.rs` (`send_to_bridge_typed` sends the header), `src-tauri/src/mcp/stdio.rs` (`run_stdio_proxy` sets the start folder first thing).
- Modify: `src-tauri/src/ai_bridge/server.rs`:
  - `Parsed::Complete` gains `folder: Option<String>`, read with `decode_folder`;
  - the read buffer becomes `vec![0u8; 65536 + 2048]`, with its comment updated.
- Modify: `src-tauri/src/mcp_relay.rs`: `route` gains `folder: Option<&str>` and passes it into `RelayedIdentity` and the list version. The new `list_version_for` runs under `with_folder_only`.
- Test: `src-tauri/tests/suite/mcp_folder.rs` (new, `mod mcp_folder;`). Modify `src-tauri/tests/suite/mcp_relay.rs`:
  - the two `RelayedIdentity { .. }` literals gain `folder: None`;
  - the `mcp_relay::route(...)` call gains `None`;
  - one new test.

**Interfaces:**
- Produces (in `crate::mcp`, re-exported as `v2_lib::mcp::*`):
  - `pub const AGENT_FOLDER_HEADER: &str = "x-tcm-agent-folder";`
  - `pub const MAX_FOLDER_HEADER: usize = 1024;`
  - `pub fn encode_folder(path: &str) -> Option<String>`: `None` when the path is blank or the encoded text is longer than `MAX_FOLDER_HEADER`.
  - `pub fn decode_folder(value: &str) -> Option<String>`: `None` for a blank value, a value that is not UTF-8 once decoded, or one that holds `\0`.
  - `pub fn set_start_folder(folder: Option<String>)` and `pub fn start_folder() -> Option<String>`. These are backed by a `static Mutex<Option<String>>`, not a `OnceLock`, so tests can set and reset them.
  - `RelayedIdentity { agent_id, pid, client, pub folder: Option<String> }`
  - `pub fn with_folder_only<T>(folder: Option<String>, f: impl FnOnce() -> T) -> T`: no agent headers, only the folder header.
  - `send_to_bridge_typed` sends `AGENT_FOLDER_HEADER` with `encode_folder(..)` of:
    - `start_folder()` for `Relayed::Own`;
    - `id.folder` for `Relayed::As(id)`;
    - nothing for `Relayed::Nobody`;
    - the given folder for `Relayed::Folder(f)`.
- Produces (in `crate::mcp_relay`):
  - `pub fn route(port, token, method, path, body, agent: &AgentHeaders, folder: Option<&str>) -> Option<(u16, String)>`
  - `pub fn list_version_for(call: BridgeCall, folder: Option<&str>) -> Result<String, String>`. The existing `list_version(call)` becomes `list_version_for(call, None)`.
- Consumes: nothing from Tasks 1-2.

- [ ] **Step 1: Write the failing tests** in `tests/suite/mcp_folder.rs`:

```rust
use v2_lib::ai_bridge::{parse_http, Parsed};
use v2_lib::mcp::{decode_folder, encode_folder, set_start_folder, with_folder_only, with_no_identity, with_relayed_identity, RelayedIdentity, AGENT_FOLDER_HEADER, MAX_FOLDER_HEADER};

#[test]
fn the_folder_header_round_trips_any_path() {
    for p in [r"C:\Users\Jöhn\My Work", r"D:\proj #1\50% done", r"C:\a", "C:/x y/ü"] {
        let enc = encode_folder(p).expect(p);
        assert!(enc.bytes().all(|b| b.is_ascii_graphic()), "{enc}");
        assert_eq!(decode_folder(&enc).as_deref(), Some(p));
    }
}

#[test]
fn an_overlong_or_empty_folder_is_not_sent() {
    assert_eq!(encode_folder(""), None);
    assert_eq!(encode_folder("   "), None);
    assert!(encode_folder(&"a".repeat(MAX_FOLDER_HEADER)).is_some());
    assert_eq!(encode_folder(&"a".repeat(MAX_FOLDER_HEADER + 1)), None);
    assert_eq!(encode_folder(&"é".repeat(200)), None); // 6 bytes each once encoded
    assert_eq!(decode_folder("%FF"), None);
    assert_eq!(decode_folder(""), None);
}

fn folder_of(raw: &[u8]) -> Option<String> {
    match parse_http(raw) { Parsed::Complete { folder, .. } => folder, _ => panic!("not whole") }
}

#[test]
fn parse_http_reads_the_folder() {
    let with = format!("GET /tools HTTP/1.1\r\n{AGENT_FOLDER_HEADER}: {}\r\nContent-Length: 0\r\n\r\n", encode_folder(r"C:\Wörk").unwrap());
    assert_eq!(folder_of(with.as_bytes()).as_deref(), Some(r"C:\Wörk"));
    assert_eq!(folder_of(b"GET /tools HTTP/1.1\r\nContent-Length: 0\r\n\r\n"), None);
}

/// Every send names the folder in force: the proxy's own start folder, a relayed one, a folder-only read, or none.
#[test]
fn every_request_names_the_folder_in_force() {
    let _agents = crate::serial::agents();
    // A raw listener that hands back each request's bytes (as tcm_mcp.rs's `agent_headers_of` helper does).
    // ...one capture per send; assert with folder_of(..) and parse_http's `agent`:
    // set_start_folder(Some(r"C:\Users\Jöhn\My Work")) -> that folder, and an agent id
    // with_no_identity(..) -> None and no agent id
    // with_relayed_identity(RelayedIdentity { folder: Some(r"D:\R".into()), .. }) -> Some(r"D:\R")
    // with_folder_only(Some(r"E:\F".into()), ..) -> Some(r"E:\F") and agent.id == None
    // set_start_folder(None) at the end (and on panic: a Drop guard).
}

/// A full 64 KiB body still fits beside the longest folder the proxy sends.
#[test]
fn a_full_body_still_fits_beside_the_longest_folder() {
    // start_listener(BridgeState::new(BridgeContext::default(), "1".into()), None, None) on the tauri runtime;
    // with_folder_only(Some("a".repeat(MAX_FOLDER_HEADER)), || send_to_bridge(port, &token, "POST", "/no-such-route", &"x".repeat(65536)))
    // -> Ok((status, _)) with status != 413.
}
```

In `tests/suite/mcp_relay.rs`, add a test that uses its `Listener` helper:

```rust
#[test]
fn the_list_version_asks_for_the_connectors_folder() {
    let _agents = crate::serial::agents();
    let app = Listener::start();
    let _ = mcp_relay::list_version_for(&app.send(), Some(r"C:\Wörk")).unwrap();
    let tools = app.requests().into_iter().find(|r| r.starts_with(b"GET /tools ")).unwrap();
    match v2_lib::ai_bridge::parse_http(&tools) {
        v2_lib::ai_bridge::Parsed::Complete { folder, agent, .. } => {
            assert_eq!(folder.as_deref(), Some(r"C:\Wörk"));
            assert_eq!(agent.id, None, "a read the app makes for itself registers nobody");
        }
        _ => panic!(),
    }
}
```

(Adjust `app.requests()` to the helper's actual accessor, which returns the raw requests it saw.)

- [ ] **Step 2: Run them to see them fail**

Run: `cd src-tauri && cargo test --test suite mcp_folder::`
Expected: FAIL to compile (`encode_folder` not found).

- [ ] **Step 3: Implement the interfaces above.** `run_stdio_proxy` calls `set_start_folder(std::env::current_dir().ok().map(|p| p.to_string_lossy().into_owned()))` before anything else. The folder is never written to stderr, `applog` or a reply.

- [ ] **Step 4: Run the touched modules (one command at a time)**

Run: `cd src-tauri && cargo test --test suite mcp_folder::`
Run: `cd src-tauri && cargo test --test suite mcp_relay::`
Run: `cd src-tauri && cargo test --test suite mcp_relay_connector::`
Run: `cd src-tauri && cargo test --test suite tcm_mcp::`
Run: `cd src-tauri && cargo test --test suite ai_bridge::`
Expected: all PASS.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/mcp/identity.rs src-tauri/src/mcp/bridge.rs src-tauri/src/mcp/stdio.rs src-tauri/src/ai_bridge/server.rs src-tauri/src/mcp_relay.rs src-tauri/tests/suite/mcp_folder.rs src-tauri/tests/suite/mcp_relay.rs src-tauri/tests/suite/main.rs
git commit -F - <<'EOF'
feat(v2): the tcm connector names the folder it was started in

Percent-encoded in x-tcm-agent-folder on every bridge request, carried
through the relay, and the list version is read per folder.

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 4: The app offers the skill tools only in a skill folder (Rust)

**Files:**
- Create: `src-tauri/src/ai_bridge/skill_folder_gate.rs`, with `mod skill_folder_gate;` and `pub use self::skill_folder_gate::*;` in `ai_bridge/mod.rs`.
- Modify: `src-tauri/src/ai_bridge/server.rs`. The non-relay branch calls `route_in_folder(crate::skill_folders::here(folder.as_deref()), &caller, …)` in place of `route_timed(&caller, …)`.
- Modify: `src-tauri/src/mcp/policy.rs`:
  - add `skill_folder_only_in` and `refusal_text_skill`;
  - `tool_policy` returns a 7th value, `folder_only: bool`.
- Modify: `src-tauri/src/mcp/dispatch.rs`. It takes the 7th value, and the `off` branch calls `refusal_text_skill(name, &on, unlocked, asking_pending, folder_only)`.
- Test: `src-tauri/tests/suite/skill_folder_gate.rs` (new, `mod skill_folder_gate;`)

**Interfaces:**
- Consumes: `crate::skill_folders::{here, NOT_A_SKILL_FOLDER, SkillFolder}` (Task 2), `crate::mcp::with_folder_only` (Task 3).
- Produces (in `crate::ai_bridge`):
  - `pub fn skill_folder_guard_for(path: &str, offered: bool, here: bool) -> Option<(u16, String)>` returns `Some((404, NOT_A_SKILL_FOLDER))` only when `offered && !here && path.starts_with("/skills/")`.
  - `pub fn fold_skill_folder(here: bool, method: &str, path: &str, answer: (u16, String)) -> (u16, String)`. For `GET /tools`, a 200 JSON object with `experimental == true` and `!here`, it sets `"experimental": false` and `"skill_folder_only": true`. Every other answer comes back unchanged.
  - `pub async fn route_in_folder(here: bool, caller: &Caller, ctx: &BridgeContext, client: Option<&AdoClient>, method: &str, target: &str, body: &str, version: &str) -> (u16, String)`: the guard, using `crate::experimental::tools_offered()`, then `route_timed`, then `fold_skill_folder`.
- Produces (in `crate::mcp`):
  - `pub fn skill_folder_only_in(reply: &Result<(u16, String), String>) -> bool` is true only for a 200 whose `skill_folder_only` is `true`.
  - `pub fn refusal_text_skill(name: &str, on: &BTreeSet<Module>, unlocked: bool, asking_pending: bool, folder_only: bool) -> String` returns `NOT_A_SKILL_FOLDER` for a name in `EXPERIMENTAL_TOOLS` while `folder_only`, else `refusal_text_asking(name, on, unlocked, asking_pending)`.

- [ ] **Step 1: Write the failing tests** in `tests/suite/skill_folder_gate.rs`:

```rust
use std::collections::BTreeSet;
use v2_lib::ai_bridge::{fold_skill_folder, route_in_folder, skill_folder_guard_for, BridgeContext};
use v2_lib::ai_tools::EXPERIMENTAL_TOOLS;
use v2_lib::autorun::agents::Caller;
use v2_lib::mcp::{refusal_text_asking, refusal_text_for, refusal_text_skill, skill_folder_only_in, tool_policy_from};
use v2_lib::skill_folders::{SkillFolder, NOT_A_SKILL_FOLDER};

#[test]
fn skill_routes_are_refused_outside_a_skill_folder_only_while_offered() {
    assert_eq!(skill_folder_guard_for("/skills/get", true, false), Some((404, NOT_A_SKILL_FOLDER.to_string())));
    assert_eq!(skill_folder_guard_for("/skills/page-define", true, false), Some((404, NOT_A_SKILL_FOLDER.to_string())));
    assert_eq!(skill_folder_guard_for("/skills/get", true, true), None);
    assert_eq!(skill_folder_guard_for("/skills/get", false, false), None, "Experimental's own sentence answers");
    assert_eq!(skill_folder_guard_for("/wiki-page", true, false), None);
}

#[test]
fn the_tools_answer_offers_the_skill_tools_only_inside() {
    let on = (200, r#"{"disabled":[],"modules":[],"experimental":true,"asking":true}"#.to_string());
    let (s, body) = fold_skill_folder(false, "GET", "/tools", on.clone());
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!((s, v["experimental"].clone(), v["skill_folder_only"].clone()), (200, false.into(), true.into()));
    let (off, _) = tool_policy_from(Ok((s, body)));
    for t in EXPERIMENTAL_TOOLS { assert!(off.iter().any(|o| o == t), "{t}"); }
    assert_eq!(fold_skill_folder(true, "GET", "/tools", on.clone()), on);
    let exp_off = (200, r#"{"disabled":[],"experimental":false}"#.to_string());
    assert_eq!(fold_skill_folder(false, "GET", "/tools", exp_off.clone()), exp_off);
    assert_eq!(fold_skill_folder(false, "GET", "/ping", on.clone()), on);
    assert_eq!(fold_skill_folder(false, "GET", "/tools", (503, "x".into())), (503, "x".into()));
}

#[test]
fn the_proxy_words_the_refusal() {
    let folded = Ok((200, r#"{"disabled":[],"modules":[],"experimental":false,"skill_folder_only":true}"#.to_string()));
    assert!(skill_folder_only_in(&folded));
    assert!(!skill_folder_only_in(&Ok((200, r#"{"skill_folder_only":"true"}"#.into()))));
    assert!(!skill_folder_only_in(&Err("down".into())));
    let none = BTreeSet::new();
    assert_eq!(refusal_text_skill("get_skill", &none, false, false, true), NOT_A_SKILL_FOLDER);
    assert_eq!(refusal_text_skill("get_tags", &none, false, false, true), refusal_text_for("get_tags", &none, false));
    assert_eq!(refusal_text_skill("ask_user", &none, false, true, false), refusal_text_asking("ask_user", &none, false, true));
}

#[test]
fn a_cached_call_from_outside_gets_the_sentence() {
    let body = r#"{"disabled":[],"modules":[],"experimental":false,"skill_folder_only":true}"#.to_string();
    let call = move |_: &str, p: &str, _: &str| Ok::<(u16, String), String>(if p == "/tools" { (200, body.clone()) } else { (500, "reached".into()) });
    let resp = v2_lib::mcp::handle_message(r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"get_skill","arguments":{"name":"x"}}}"#, "1.0.0", &call).unwrap();
    let v: serde_json::Value = serde_json::from_str(&resp).unwrap();
    assert_eq!(v["result"]["isError"], true);
    assert_eq!(v["result"]["content"][0]["text"], NOT_A_SKILL_FOLDER);
}

/// The listener decides by the request's folder header: inside a switched-on skill folder (or below it) the tools are offered.
#[tokio::test]
async fn route_in_folder_follows_the_saved_list() {
    let _g = crate::serial::app_settings();
    let d = tempfile::tempdir().unwrap();
    // A Drop guard puts experimental, app_simple_mode and skill_folders back (as skill_gating.rs's `Restore`).
    v2_lib::app_settings::init(d.path().to_path_buf());
    let folder = d.path().join("proj");
    std::fs::create_dir_all(folder.join("sub")).unwrap();
    v2_lib::app_settings::update(|s| {
        s.experimental = true;
        s.app_simple_mode = Some(false);
        s.skill_folders = vec![SkillFolder { path: folder.to_string_lossy().into(), enabled: true }];
    }).unwrap();
    assert!(v2_lib::skill_folders::here(Some(&folder.join("sub").to_string_lossy())));
    assert!(!v2_lib::skill_folders::here(Some(&d.path().to_string_lossy())));
    assert!(!v2_lib::skill_folders::here(None));
    let ctx = BridgeContext::default();
    let outside = route_in_folder(false, &Caller::Default, &ctx, None, "GET", "/skills/status?feature=x", "", "1").await;
    assert_eq!(outside, (404, NOT_A_SKILL_FOLDER.to_string()));
    let inside = route_in_folder(true, &Caller::Default, &ctx, None, "GET", "/skills/status?feature=x", "", "1").await;
    assert_ne!(inside.1, NOT_A_SKILL_FOLDER);
    let (_, tools) = route_in_folder(false, &Caller::Default, &ctx, None, "GET", "/tools", "", "1").await;
    assert_eq!(serde_json::from_str::<serde_json::Value>(&tools).unwrap()["skill_folder_only"], true);
}

/// The real listener reads the header: the same /tools read answers differently inside and outside.
#[test]
fn the_listener_reads_the_folder_header() {
    // Same settings set-up as above (serial::app_settings + Drop guard), then start_listener(.., None, None)
    // on tauri::async_runtime, and from a plain thread:
    // with_folder_only(Some(<proj>\sub), || send_to_bridge(port, &token, "GET", "/tools", "")) -> experimental true
    // with_folder_only(Some(<tempdir>), ...) -> experimental false, skill_folder_only true
    // with_no_identity(...) -> experimental false, skill_folder_only true
}

/// The connector's folder is never logged.
#[test]
fn the_folder_never_reaches_a_log_line() {
    let mut text = crate::mcp_source::folder_text("mcp", &["rs"]);
    for f in ["src/ai_bridge/server.rs", "src/ai_bridge/skill_folder_gate.rs", "src/mcp_relay.rs", "src/skill_folders.rs"] {
        text.push_str(&std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(f)).unwrap());
    }
    for line in text.lines().filter(|l| l.contains("applog::") || l.contains("eprintln!")) {
        assert!(!line.to_lowercase().contains("folder"), "{line}");
    }
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cd src-tauri && cargo test --test suite skill_folder_gate::`
Expected: FAIL to compile (`fold_skill_folder` not found).

- [ ] **Step 3: Implement the interfaces above.** In `server.rs`, `tool_call_line_for` keeps reading the final payload, so a skill tool refused outside a folder is logged as `AI tool get_skill: refused`, with no folder in the line.

- [ ] **Step 4: Run the gate and its neighbours (one command at a time)**

Run: `cd src-tauri && cargo test --test suite skill_folder_gate::`
Run: `cd src-tauri && cargo test --test suite skill_gating::`
Run: `cd src-tauri && cargo test --test suite skill_routes::`
Run: `cd src-tauri && cargo test --test suite ai_bridge::`
Run: `cd src-tauri && cargo test --test suite tcm_mcp::`
Expected: all PASS. The `route(...)` tests are unchanged, because the gate sits in the listener.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/ai_bridge/skill_folder_gate.rs src-tauri/src/ai_bridge/mod.rs src-tauri/src/ai_bridge/server.rs src-tauri/src/mcp/policy.rs src-tauri/src/mcp/dispatch.rs src-tauri/tests/suite/skill_folder_gate.rs src-tauri/tests/suite/main.rs
git commit -F - <<'EOF'
feat(v2): skill tools are offered and answered only inside a skill folder

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 5: The skill commands leave the ordinary command set (Rust)

**Files:**
- Modify: `src-tauri/src/slash_commands.rs`:
  - add `SKILL_COMMANDS` and `skill_command_files_in`;
  - `command_files_in` skips the skill stems;
  - `command_off` keeps the asking-tools rule for `generate-test-cases`.
- Modify: `src-tauri/src/commands/command_files.rs`:
  - add `write_commands_for`, `write_skill_commands_with`, `remove_skill_commands_in`, `remove_commands_for`;
  - `write_commands_with` delegates to `write_commands_for`;
  - `remove_commands_in` delegates to `remove_commands_for`.
- Modify: `src-tauri/tests/suite/skill_slash_command.rs` (the three command tests) and `src-tauri/tests/suite/skill_page_tools.rs` (`convert_skill_command_follows_define_skill_page`). Both call `write_skill_commands_with` in place of `write_commands_with`.
- Test: `src-tauri/tests/suite/skill_folder_commands.rs` (new, `mod skill_folder_commands;`)

**Interfaces:**
- Consumes: `crate::skill_folders::{command_dir_is_on, current}` (Task 2).
- Produces (in `crate::slash_commands`, also `crate::ai_tools::*`):
  - `pub const SKILL_COMMANDS: &[&str] = &["generate-test-cases", "convert-skill"];`
  - `pub fn skill_command_files_in(dir: &Path, disabled: &[String]) -> Vec<(PathBuf, String)>`: the `COMMANDS` entries whose stem is in `SKILL_COMMANDS` and that `command_off` lets through.
- Produces (in `crate::commands::command_files`, re-exported from `commands::ai_tools`):
  - `pub fn write_commands_for(dir: &Path, effective: &[String], keep_skill: bool) -> Result<(), String>`. This is today's `write_commands_with` body. Its sweep removes a marker-stamped skill-stem file unless `keep_skill`.
  - `pub fn write_commands_with(dir: &Path, effective: &[String]) -> Result<(), String>` calls `write_commands_for(dir, effective, command_dir_is_on(&current(), dir))`.
  - `pub fn write_skill_commands_with(dir: &Path, effective: &[String]) -> Result<(), String>`:
    - it creates `dir` and writes `skill_command_files_in(dir, effective)`, refusing a file without `COMMAND_MARKER`;
    - it removes a marker-stamped skill-stem file that is not wanted;
    - it never touches a non-skill file.
  - `pub fn remove_skill_commands_in(dir: &Path) -> Result<(), String>`: only marker-stamped skill-stem files, then `remove_dir(dir)` if it is empty.
  - `pub fn remove_commands_for(dir: &Path, keep_skill: bool) -> Result<(), String>`. This is today's `remove_commands_in`, now also removing marker-stamped skill-stem files unless `keep_skill`. `remove_commands_in(dir)` calls it with `command_dir_is_on(&current(), dir)`.

- [ ] **Step 1: Write the failing tests** in `tests/suite/skill_folder_commands.rs` (temp folders only):

```rust
use v2_lib::ai_tools::{with_experimental, with_experimental_asking, COMMAND_MARKER, SKILL_COMMANDS};
use v2_lib::commands::ai_tools::{remove_commands_for, remove_skill_commands_in, write_commands_for, write_skill_commands_with};

fn eff_on() -> Vec<String> { with_experimental_asking(vec![], true, true) }
fn has(d: &std::path::Path, stem: &str) -> bool { d.join(format!("{stem}.md")).exists() }

#[test]
fn the_ordinary_set_never_carries_the_skill_commands() {
    let d = tempfile::tempdir().unwrap();
    write_commands_for(d.path(), &eff_on(), false).unwrap();
    assert!(has(d.path(), "begin-test-case-writing"));
    for s in SKILL_COMMANDS { assert!(!has(d.path(), s), "{s}"); }
}

#[test]
fn the_old_machine_wide_copy_goes_but_a_strangers_file_stays() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("generate-test-cases.md"), format!("old\n{COMMAND_MARKER}\n")).unwrap();
    std::fs::write(d.path().join("convert-skill.md"), "mine").unwrap();
    write_commands_for(d.path(), &eff_on(), false).unwrap();
    assert!(!has(d.path(), "generate-test-cases"));
    assert_eq!(std::fs::read_to_string(d.path().join("convert-skill.md")).unwrap(), "mine");
    // Unregistering takes an old skill copy as well, never the stranger's file.
    std::fs::write(d.path().join("generate-test-cases.md"), COMMAND_MARKER).unwrap();
    remove_commands_for(d.path(), false).unwrap();
    assert!(!has(d.path(), "generate-test-cases"));
    assert_eq!(std::fs::read_to_string(d.path().join("convert-skill.md")).unwrap(), "mine");
}

#[test]
fn a_skill_folder_that_is_also_a_repository_keeps_both_sets() {
    let d = tempfile::tempdir().unwrap();
    write_skill_commands_with(d.path(), &eff_on()).unwrap();
    write_commands_for(d.path(), &eff_on(), true).unwrap();
    for s in SKILL_COMMANDS { assert!(has(d.path(), s), "the ordinary sync swept {s}"); }
    remove_skill_commands_in(d.path()).unwrap();
    for s in SKILL_COMMANDS { assert!(!has(d.path(), s), "{s}"); }
    assert!(has(d.path(), "begin-test-case-writing"), "switching the skill off took an ordinary command");
}

#[test]
fn the_skill_set_follows_experimental_and_leaves_a_strangers_file() {
    let d = tempfile::tempdir().unwrap();
    write_skill_commands_with(d.path(), &with_experimental(vec![], false)).unwrap();
    for s in SKILL_COMMANDS { assert!(!has(d.path(), s)); }
    write_skill_commands_with(d.path(), &eff_on()).unwrap();
    for s in SKILL_COMMANDS { assert!(has(d.path(), s)); }
    write_skill_commands_with(d.path(), &with_experimental(vec![], false)).unwrap();
    for s in SKILL_COMMANDS { assert!(!has(d.path(), s), "Experimental off takes {s}"); }
    std::fs::write(d.path().join("generate-test-cases.md"), "mine").unwrap();
    let err = write_skill_commands_with(d.path(), &eff_on()).unwrap_err();
    assert!(err.contains("not written by this app"), "{err}");
    assert_eq!(std::fs::read_to_string(d.path().join("generate-test-cases.md")).unwrap(), "mine");
}

#[test]
fn removing_the_skill_set_keeps_the_folder_when_something_else_is_there() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("tcm");
    write_skill_commands_with(&dir, &eff_on()).unwrap();
    std::fs::write(dir.join("notes.md"), "mine").unwrap();
    remove_skill_commands_in(&dir).unwrap();
    assert!(dir.join("notes.md").exists());
    std::fs::remove_file(dir.join("notes.md")).unwrap();
    write_skill_commands_with(&dir, &eff_on()).unwrap();
    remove_skill_commands_in(&dir).unwrap();
    assert!(!dir.exists(), "an empty tcm folder goes");
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cd src-tauri && cargo test --test suite skill_folder_commands::`
Expected: FAIL to compile (`SKILL_COMMANDS` not found).

- [ ] **Step 3: Implement the interfaces above.** Then switch `skill_slash_command.rs` (`command_follows_experimental` and `command_is_not_written_while_no_screen_can_answer`) and `skill_page_tools.rs` (`convert_skill_command_follows_define_skill_page`) to `write_skill_commands_with`. Their assertions stay as they are.

- [ ] **Step 4: Run the command suites (one at a time)**

Run: `cd src-tauri && cargo test --test suite skill_folder_commands::`
Run: `cd src-tauri && cargo test --test suite skill_slash_command::`
Run: `cd src-tauri && cargo test --test suite skill_page_tools::`
Run: `cd src-tauri && cargo test --test suite ai_tools::`
Run: `cd src-tauri && cargo test --test suite agents::`
Expected: all PASS.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/slash_commands.rs src-tauri/src/commands/command_files.rs src-tauri/src/commands/ai_tools.rs src-tauri/tests/suite/skill_folder_commands.rs src-tauri/tests/suite/skill_slash_command.rs src-tauri/tests/suite/skill_page_tools.rs src-tauri/tests/suite/main.rs
git commit -F - <<'EOF'
feat(v2): skill commands are no longer part of the ordinary tcm command set

The machine-wide and repository sets drop generate-test-cases and
convert-skill (TCM's own copies only); a skill folder keeps them.

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 6: Skill folder commands, sync and registration (Rust, Bindings: yes)

**Files:**
- Create: `src-tauri/src/commands/skill_folder_sync.rs`, `src-tauri/src/commands/skill_folders.rs` (both `pub mod` in `commands/mod.rs`)
- Modify:
  - `src-tauri/src/commands/command_files.rs`: `sync_commands` calls `skill_folder_sync::sync_all(&crate::skill_folders::current(), &crate::ai_tools::effective_disabled(disabled))` right after its `not_in_dev` check, before the "no command folder yet" early return, and logs an error with `applog::warn`.
  - `src-tauri/src/commands/ai_tools.rs`: add `register_tools_in_skill_folder`.
  - `src-tauri/src/lib.rs`: register `skill_folders::skill_folders_add`, `skill_folders::skill_folders_remove` and `skill_folders::skill_folders_set_enabled` beside `app_settings::*`.
- Generated: `src/bindings.ts`
- Test: `src-tauri/tests/suite/skill_folder_sync.rs` (new, `mod skill_folder_sync;`)

**Interfaces:**
- Consumes: `SkillFolder`, `FolderChange`, `changed`, `current` (Task 2); `write_skill_commands_with`, `remove_skill_commands_in` (Task 5); `project_command_dir` (Task 1); `not_in_dev`, `home_dir`, `register_claude_code_in` (Task 1, `pub(crate)`).
- Produces (in `crate::commands::skill_folder_sync`):
  - `pub fn apply_change(before: &[SkillFolder], after: &[SkillFolder], effective: Option<&[String]>, register: &dyn Fn(&str) -> Result<(), String>) -> Result<(), String>`. It works in this order:
    1. Every folder enabled in `before` and not enabled in `after` (removed or switched off) whose root is still a directory gets `remove_skill_commands_in(project_command_dir(path))`.
    2. Every folder enabled in `after` and not in `before` whose root is a directory gets `register(path)`. On `Ok`, and only when `effective` is `Some`, it then gets `write_skill_commands_with`.
    3. The first error is returned. Every folder is still tried.
  - `pub fn sync_all(list: &[SkillFolder], effective: &[String]) -> Result<(), String>`: `write_skill_commands_with` for every enabled folder whose root is a directory, never creating a root. The first error is returned.
- Produces (in `crate::commands::ai_tools`):
  - `pub(crate) fn register_tools_in_skill_folder(root: &str) -> Result<(), String>`:
    - `Ok(())`, with an `applog::info` line that names no path, when Claude Code is not installed (`is_installed` on the `claude-code` spec);
    - otherwise `register_claude_code_in(root, &tcm_server(&current_exe))`.
- Produces (Tauri commands in `crate::commands::skill_folders`). Each starts with `crate::experimental::require()?;` then `super::ai_tools::not_in_dev()?;`:
  - `#[tauri::command] #[specta::specta] pub async fn skill_folders_add(app: tauri::AppHandle, path: String) -> Result<AppSettings, String>`
  - `pub async fn skill_folders_remove(app: tauri::AppHandle, path: String) -> Result<AppSettings, String>`
  - `pub async fn skill_folders_set_enabled(app: tauri::AppHandle, path: String, on: bool) -> Result<AppSettings, String>`
  - All three share one private `async fn change_folders(app, change: FolderChange) -> Result<AppSettings, String>`:
    1. `before = current()`, then `after = changed(&before, &change, &home_dir())?`.
    2. Save with `app_settings::update(|s| s.skill_folders = after.clone())`. A failure logs and returns `SAVE_FAILED`.
    3. Copy the bridge's disabled tools with `crate::commands::modules::resync_commands_with(&handle, |_, d, _| …)`: `None` when the bridge is not running, otherwise `crate::ai_tools::effective_disabled(d)`.
    4. Run `apply_change(&before, &after, effective.as_deref(), &register_tools_in_skill_folder)` in `spawn_blocking`. An error logs and returns `FILES_FAILED`.
    5. Return the saved `AppSettings`.
  - `pub const SAVE_FAILED: &str = "The skill folders could not be saved. Settings → Logs has the details.";`
  - `pub const FILES_FAILED: &str = "The skill folder was saved, but its commands could not be updated. Settings → Logs has the details.";`

- [ ] **Step 1: Write the failing tests** in `tests/suite/skill_folder_sync.rs`:

```rust
use std::cell::RefCell;
use v2_lib::ai_tools::{project_command_dir, with_experimental_asking, COMMAND_MARKER, SKILL_COMMANDS};
use v2_lib::commands::skill_folder_sync::{apply_change, sync_all};
use v2_lib::commands::skill_folders::{FILES_FAILED, SAVE_FAILED};
use v2_lib::skill_folders::SkillFolder;

fn eff() -> Vec<String> { with_experimental_asking(vec![], true, true) }
fn sf(p: &std::path::Path, enabled: bool) -> SkillFolder { SkillFolder { path: p.to_string_lossy().into(), enabled } }
fn cmd(root: &std::path::Path, stem: &str) -> std::path::PathBuf { project_command_dir(&root.to_string_lossy()).join(format!("{stem}.md")) }

#[test]
fn switching_on_registers_then_writes() {
    let d = tempfile::tempdir().unwrap();
    let calls = RefCell::new(Vec::<String>::new());
    let reg = |p: &str| { calls.borrow_mut().push(p.to_string()); Ok(()) };
    apply_change(&[], &[sf(d.path(), true)], Some(&eff()), &reg).unwrap();
    assert_eq!(*calls.borrow(), vec![d.path().to_string_lossy().to_string()]);
    for s in SKILL_COMMANDS { assert!(cmd(d.path(), s).exists(), "{s}"); }
}

#[test]
fn a_failed_registration_writes_no_command_there_and_carries_on() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let bad = a.path().to_string_lossy().to_string();
    let reg = |p: &str| if p == bad { Err("cli failed".to_string()) } else { Ok(()) };
    let got = apply_change(&[], &[sf(a.path(), true), sf(b.path(), true)], Some(&eff()), &reg);
    assert!(got.is_err());
    assert!(!cmd(a.path(), "generate-test-cases").exists());
    assert!(cmd(b.path(), "generate-test-cases").exists());
}

#[test]
fn switching_off_or_removing_takes_only_tcms_skill_files() {
    let d = tempfile::tempdir().unwrap();
    let ok = |_: &str| Ok(());
    apply_change(&[], &[sf(d.path(), true)], Some(&eff()), &ok).unwrap();
    let dir = project_command_dir(&d.path().to_string_lossy());
    std::fs::write(dir.join("begin-test-case-writing.md"), COMMAND_MARKER).unwrap();
    std::fs::write(dir.join("mine.md"), "mine").unwrap();
    apply_change(&[sf(d.path(), true)], &[sf(d.path(), false)], None, &ok).unwrap();
    for s in SKILL_COMMANDS { assert!(!cmd(d.path(), s).exists(), "{s}"); }
    assert!(dir.join("begin-test-case-writing.md").exists() && dir.join("mine.md").exists());
    apply_change(&[], &[sf(d.path(), true)], Some(&eff()), &ok).unwrap();
    apply_change(&[sf(d.path(), true)], &[], None, &ok).unwrap();
    for s in SKILL_COMMANDS { assert!(!cmd(d.path(), s).exists(), "removed: {s}"); }
}

#[test]
fn without_the_bridge_only_removals_happen() {
    let d = tempfile::tempdir().unwrap();
    let reg = |_: &str| Ok(());
    apply_change(&[], &[sf(d.path(), true)], None, &reg).unwrap();
    assert!(!cmd(d.path(), "generate-test-cases").exists(), "written at the next sync, not on a guess");
}

#[test]
fn a_folder_gone_from_disk_is_not_made_again() {
    let d = tempfile::tempdir().unwrap();
    let gone = d.path().join("gone");
    sync_all(&[sf(&gone, true)], &eff()).unwrap();
    assert!(!gone.exists());
    let reg = |_: &str| panic!("a missing folder is not registered");
    apply_change(&[], &[sf(&gone, true)], Some(&eff()), &reg).unwrap();
    apply_change(&[sf(&gone, true)], &[], None, &reg).unwrap();
    assert!(!gone.exists());
}

#[test]
fn sync_all_writes_only_switched_on_folders() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    sync_all(&[sf(a.path(), true), sf(b.path(), false)], &eff()).unwrap();
    assert!(cmd(a.path(), "generate-test-cases").exists());
    assert!(!cmd(b.path(), "generate-test-cases").exists());
}

#[test]
fn every_skill_folder_command_checks_experimental_and_the_build() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/commands/skill_folders.rs")).unwrap();
    for f in ["pub async fn skill_folders_add(", "pub async fn skill_folders_remove(", "pub async fn skill_folders_set_enabled("] {
        let at = src.find(f).unwrap_or_else(|| panic!("{f}"));
        let body = &src[at..(at + 600).min(src.len())];
        assert!(body.contains("experimental::require()") && body.contains("not_in_dev()"), "{f}");
    }
    for s in [SAVE_FAILED, FILES_FAILED] {
        assert!(s.ends_with("Settings → Logs has the details.") && !s.contains(":\\"), "{s}");
    }
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cd src-tauri && cargo test --test suite skill_folder_sync::`
Expected: FAIL to compile (`skill_folder_sync` not found).

- [ ] **Step 3: Implement the interfaces above.** Log lines name no folder: say "a skill folder" and pass the error text. Errors that carry a path stay in the log only, and the user sees `FILES_FAILED`.

- [ ] **Step 4: Run the suite and regenerate the bindings (one at a time)**

Run: `cd src-tauri && cargo test --test suite skill_folder_sync::`
Run: `cd src-tauri && cargo test --test suite dev_identity::`
Run: `cd src-tauri && cargo test --tests`
Expected: all PASS.
Run: `cd src-tauri && cargo test --test bindings`
Expected: PASS. `commands.skillFoldersAdd`, `skillFoldersRemove` and `skillFoldersSetEnabled` appear in `src/bindings.ts`.
Run: `npx tsc --noEmit`
Expected: no errors.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/commands/skill_folder_sync.rs src-tauri/src/commands/skill_folders.rs src-tauri/src/commands/mod.rs src-tauri/src/commands/command_files.rs src-tauri/src/commands/ai_tools.rs src-tauri/src/lib.rs src/bindings.ts src-tauri/tests/suite/skill_folder_sync.rs src-tauri/tests/suite/main.rs
git commit -F - <<'EOF'
feat(v2): add, remove and switch skill folders; their commands and tools follow

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 7: Skill folders in the Skills card (webview only)

**Files:**
- Create: `src/lib/skillFolders.ts`, `src/lib/settingsFocus.ts`, `src/components/settings/SkillFoldersSection.tsx`
- Modify: `src/components/settings/SkillsCard.tsx`. It renders `<SkillFoldersSection />` as the first block after the top `SettingRow`.
- Test: `tests/lib/skillFolders.test.ts`, `tests/lib/settingsFocus.test.ts`, `tests/components/settings/SkillFoldersSection.test.tsx`

**Interfaces:**
- Consumes: `commands.getAppSettings`, `commands.skillFoldersAdd(path)`, `commands.skillFoldersRemove(path)`, `commands.skillFoldersSetEnabled(path, on)` and `type SkillFolder` from `src/bindings.ts` (Tasks 2 and 6).
- Produces:
  - `src/lib/skillFolders.ts`:
    - `export function useSkillFolders(): { folders: SkillFolder[]; loaded: boolean }` reads the `["app-settings"]` query. `folders` is `data?.skill_folders ?? []`, and `loaded` is `isSuccess`.
    - `export function folderName(path: string): string` returns the last non-empty segment split on `\` or `/`, or the trimmed path when there is none.
  - `src/lib/settingsFocus.ts`: `export function requestSettingsFocus(id: string): void` and `export function takeSettingsFocus(id: string): boolean`. The second is true once for a pending `id`, then clears.
  - `SkillFoldersSection` (default export, no props): the root carries `data-settings-section="skill-folders"`. On mount, `takeSettingsFocus("skill-folders")` scrolls it into view with `scrollIntoView?.({ block: "start" })`.

Copy (exact):
- Heading `<h3>`: "Skill folders"
- Description: "The test case generation skill works only in these folders. TCM writes its commands into each folder that is switched on, and its tools answer only there."
- Empty: "No skill folder yet. Add the folder you start your assistant in."
- Button: "Add skill folder" (`IconAdd`). The picker is `open({ directory: true, multiple: false })`. A cancel (non-string) does nothing.
- Each row:
  - the path in `id-mono` (`text-text` when on, `text-faint line-through` when off);
  - `<Switch checked onCheckedChange ariaLabel={`Skill in ${path}`} />`;
  - a ghost button "Remove" (`IconRemove`, `aria-label={`Remove ${path}`}`).
- On success: `qc.setQueryData(["app-settings"], answer)`. After adding, also `toast.success(`Added ${folderName(path)}.`)`. On error: `toast.error(String(error))`. Settled: invalidate `["app-settings"]`. While any of the three is pending, every button and switch in the section is disabled.

- [ ] **Step 1: Write the failing tests**

`tests/lib/skillFolders.test.ts`:

```ts
import { expect, test } from "vitest";
import { folderName } from "../../src/lib/skillFolders";

test("folderName is the last segment of either slash style", () => {
  expect(folderName("C:\\Work\\Proj\\")).toBe("Proj");
  expect(folderName("C:/Work/My Proj")).toBe("My Proj");
  expect(folderName("C:\\")).toBe("C:");
});
```

`tests/lib/settingsFocus.test.ts`:

```ts
import { expect, test } from "vitest";
import { requestSettingsFocus, takeSettingsFocus } from "../../src/lib/settingsFocus";

test("a focus request is taken once, and only by its own id", () => {
  requestSettingsFocus("skill-folders");
  expect(takeSettingsFocus("other")).toBe(false);
  expect(takeSettingsFocus("skill-folders")).toBe(true);
  expect(takeSettingsFocus("skill-folders")).toBe(false);
});
```

`tests/components/settings/SkillFoldersSection.test.tsx`, set up like `SkillsCard.test.tsx` (`mockIPC`, a mocked `@tauri-apps/plugin-dialog` `open`, a mocked `toast`, a fresh `QueryClient`). With `get_app_settings` answering `{ skill_folders: [{ path: "C:\\Work\\Proj", enabled: true }, { path: "D:\\Other", enabled: false }] }`:
- `test("lists each folder with its switch")`: the texts "C:\\Work\\Proj" and "D:\\Other" are shown; `getByRole("switch", { name: "Skill in C:\\Work\\Proj" })` is checked, and the other one is not.
- `test("Add skill folder adds the picked folder")`: `open` resolves to `"C:\\New"` → a `skill_folders_add` call with `{ path: "C:\\New" }`; then `toast.success("Added New.")`; the answer's list is shown.
- `test("a cancelled picker adds nothing")`: `open` resolves to `null` → no `skill_folders_add` call.
- `test("the switch and Remove call their commands")`: `skill_folders_set_enabled` gets `{ path: "C:\\Work\\Proj", on: false }`, and `skill_folders_remove` gets `{ path: "D:\\Other" }`.
- `test("a refusal is shown as Rust worded it")`: `skill_folders_add` throws `"That folder could not be found. Pick it again."` → `toast.error` with exactly that text.
- `test("with none it says how to start")`: `get_app_settings` answers `{ skill_folders: [] }` → the empty text. With `undefined` it renders the empty text and does not throw.
- `test("a focus request scrolls the section into view")`: `Element.prototype.scrollIntoView = vi.fn()`; `requestSettingsFocus("skill-folders")` before render → called once on the element with `data-settings-section="skill-folders"`.
- `test("no button label ends in dots")`: no button's text ends in `…` or `...`.

- [ ] **Step 2: Run them to see them fail**

Run: `npx vitest run tests/lib/skillFolders.test.ts tests/lib/settingsFocus.test.ts tests/components/settings/SkillFoldersSection.test.tsx`
Expected: FAIL (the modules are not found).

- [ ] **Step 3: Implement the three files and the one-line `SkillsCard` change.** Use theme tokens only, and import the icons from `src/lib/actionIcons.ts`.

- [ ] **Step 4: Run the tests, the card's suite, the gate and the typecheck (one at a time)**

Run: `npx vitest run tests/lib/skillFolders.test.ts tests/lib/settingsFocus.test.ts tests/components/settings/SkillFoldersSection.test.tsx tests/components/settings/SkillsCard.test.tsx tests/ui-consistency.test.ts`
Expected: PASS.
Run: `npx tsc --noEmit`
Expected: no errors.

- [ ] **Step 5: Commit**

```bash
git add src/lib/skillFolders.ts src/lib/settingsFocus.ts src/components/settings/SkillFoldersSection.tsx src/components/settings/SkillsCard.tsx tests/lib/skillFolders.test.ts tests/lib/settingsFocus.test.ts tests/components/settings/SkillFoldersSection.test.tsx
git commit -F - <<'EOF'
feat(v2): Skill folders list in Settings' Skills card

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 8: The Test Case Generator says where the skill is set up (webview only)

**Files:**
- Create: `src/screens/TestCaseGenerator/SkillFolderLine.tsx`
- Modify: `src/screens/TestCaseGenerator/index.tsx`, with one import and one element: `<SkillFolderLine onOpenSettings={onOpenSettings} />`, right after the header row `div` in the installed view, before `{asks}`.
- Test: `tests/screens/TestCaseGenerator/SkillFolderLine.test.tsx` (new), `tests/screens/TestCaseGenerator/index.test.tsx` (one new test)

**Interfaces:**
- Consumes: `useSkillFolders`, `folderName` (Task 7); `requestSettingsFocus` (Task 7); `IconSettings`.
- Produces: `export default function SkillFolderLine({ onOpenSettings }: { onOpenSettings: () => void })`. It renders nothing until `loaded`. With enabled folders, it renders `<p className="text-sm text-muted">Set up for: {enabled names joined by ", "}</p>`. With none, it renders the text "No skill folder yet" and a small outline button "Set up a skill folder" (`IconSettings`), whose click calls `requestSettingsFocus("skill-folders")` and then `onOpenSettings()`.

- [ ] **Step 1: Write the failing tests**

`tests/screens/TestCaseGenerator/SkillFolderLine.test.tsx` (`mockIPC` for `get_app_settings`, a fresh `QueryClient`):
- `test("names only the switched-on folders")`: `[{C:\\Work\\Proj, on}, {D:\\Other, off}, {E:\\Two, on}]` → `findByText("Set up for: Proj, Two")`.
- `test("with none it offers to set one up")`: `[]` → `findByText("No skill folder yet")`; clicking the button "Set up a skill folder" calls `onOpenSettings` once, and afterwards `takeSettingsFocus("skill-folders")` is `true`.
- `test("says nothing until the settings answer")`: `get_app_settings` returns a never-resolving promise → neither text is in the document.

In `tests/screens/TestCaseGenerator/index.test.tsx`, add:

```tsx
test("the installed screen says where the skill is set up", async () => {
  renderScreen({ skills_list_installed: INSTALLED, skill_workspaces: [], skill_ask_pending: null,
    get_app_settings: { skill_folders: [{ path: "C:\\Work\\Proj", enabled: true }] } });
  expect(await screen.findByText("Set up for: Proj")).toBeInTheDocument();
});
```

- [ ] **Step 2: Run them to see them fail**

Run: `npx vitest run tests/screens/TestCaseGenerator/SkillFolderLine.test.tsx tests/screens/TestCaseGenerator/index.test.tsx`
Expected: FAIL (`SkillFolderLine` not found, and the new index test fails).

- [ ] **Step 3: Implement `SkillFolderLine.tsx` and the two-line `index.tsx` edit.** The existing index tests answer `null` for `get_app_settings`. Treat that as an empty list, so the extra "No skill folder yet" line must not break them. The existing "Open Settings" button keeps its own name.

- [ ] **Step 4: Run the screen's tests, the full frontend suite, the typecheck and the build (one at a time)**

Run: `npx vitest run tests/screens/TestCaseGenerator`
Expected: PASS.
Run: `npm test`
Expected: PASS. `tests/App.test.tsx` has a documented load flake, and one failure that passes on a re-run is that flake.
Run: `npx tsc --noEmit`
Run: `npm run build`
Expected: both succeed.

- [ ] **Step 5: Commit**

```bash
git add src/screens/TestCaseGenerator/SkillFolderLine.tsx src/screens/TestCaseGenerator/index.tsx tests/screens/TestCaseGenerator/SkillFolderLine.test.tsx tests/screens/TestCaseGenerator/index.test.tsx
git commit -F - <<'EOF'
feat(v2): Test Case Generator names the skill folders, or offers to set one up

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 9: Starting-folder check and backlog (manual, owner; not an SDD task)

This is a hand check on the installed build after release, because a development build refuses AI-tool changes. Nothing here is automated.

- [ ] **Step 1: Claude Code in a terminal.** Add folder A as a skill folder and switch it on. Run `claude` in `A\sub`: `/mcp` lists `tcm`, and the tool list holds `get_skill`. `/tcm:generate-test-cases` is in the picker when started in `A`. Run `claude` in a folder B that is a registered working repository and not a skill folder: `get_skill` is absent, and `/tcm:generate-test-cases` is not in the picker.
- [ ] **Step 2: The Claude Code VS Code extension, with only the extension installed.** Repeat Step 1 with the workspace opened at `A` and then at `B`.
- [ ] **Step 3: Switch A off in Settings.** Within about 5 seconds the open session in `A` stops listing `get_skill` (`tools/list_changed`), and `A\.claude\commands\tcm\generate-test-cases.md` is gone.
- [ ] **Step 4: If Step 1 or Step 2 shows a client that does not start the server in its project folder**, stop and bring it to the owner. The fallback is MCP `roots`:
  - when the client's `initialize` declares `capabilities.roots`, the connector sends `{"jsonrpc":"2.0","id":"tcm-roots","method":"roots/list"}` after `notifications/initialized`;
  - it reads the first `file://` root from the response line in `serve_lines_watching`, and uses it in place of `current_dir`;
  - it re-reads on `notifications/roots/list_changed`.

  This is a separate plan, written only if this check fails.
- [ ] **Step 5: Backlog.** Add two open items to `docs/backlog.html` and commit them with the release:
  - "Skill folders: write the skill tools' allow rules into a skill folder's own settings";
  - "Skill folders: roots fallback if a client starts the connector elsewhere" (only if Step 4 found one).

---

## Self-review notes (done while writing)

- **Spec coverage.**
  - List with Add, Remove and a switch: Tasks 2, 6 and 7.
  - "Set up for" and "No skill folder yet" with a button that opens Settings at the card: Tasks 7 and 8.
  - Commands only in switched-on skill folders, never machine-wide or in another repository: Task 5.
  - Off or Remove deletes only TCM's files: Tasks 5 and 6.
  - The old machine-wide copy is removed: Task 5 (sweep and unregister) and Task 6 (`sync_commands`).
  - Local-scope tools in each skill folder: Task 6.
  - Connector folder and tool policy with the exact sentence, never logged: Tasks 3 and 4.
  - TCM's own screen untouched: the gate sits in the bridge listener only.
  - Dev build, Experimental gating, Rust-side persistence, bindings, errors and UI rules: Global Constraints, and each task.
  - Builder checks (starting folder, other AI tools, "inside one"): the Rulings and Task 9.
- **Types used across tasks.**
  - `SkillFolder { path, enabled }`, `FolderChange`, `changed`, `here` and `command_dir_is_on` (Task 2) are used unchanged in Tasks 4-6.
  - `write_skill_commands_with` and `remove_skill_commands_in` (Task 5) are used in Task 6.
  - `with_folder_only` (Task 3) is used in Task 4.
  - `useSkillFolders`, `folderName` and `requestSettingsFocus` (Task 7) are used in Task 8.
