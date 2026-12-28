# Assistant environments and logins: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Five assistant tools (list and switch environments; sync, search and add database logins), a switch to turn switching off, and a guard that keeps the account table's passwords out of assistant SQL.

**Architecture:** Bridge routes call the functions the person's buttons already use (`switch_with`, `fill_accounts_in`, `list_logins_in`, `add_logins_in`). A switch needs the app handle, so the app lends the bridge a host, as `ReplayHost` does. The webview finishes an assistant's switch as it finishes a person's, and the route answers once that has landed.

**Tech Stack:** Rust (Tauri 2, tauri-specta), React 19 + TypeScript, vitest, cargo integration tests.

**Spec:** `docs/superpowers/specs/2026-12-28-agent-environments-design.md`

## Global Constraints

- No tool creates, edits, renames or deletes an environment, or changes the new toggle.
- The assistant switches only to an environment with `test_environment` on. Login tools work only on a test environment (`require_test`).
- No answer, log line, event or error carries a password. Log lines carry counts and environment names, never a login.
- No new IPC command carries a password. Never hand-edit `src/bindings.ts`; regenerate with `cargo test --test bindings`.
- Rust tests go in `src-tauri/tests/suite/` with a `mod` line in `main.rs`, never in `src/`. Use the locks in `suite/serial.rs` for process-wide state. Frontend tests go in `tests/`.
- User-facing text says "Auto Test". No button label ends in "…". Theme tokens only. Errors name no URL or path.
- Never run `cargo fmt`. Never set `CARGO_TARGET_DIR`. One build or test command at a time. Commit with a bash heredoc, `git commit -F - <<'EOF'`.
- Never weaken `tests/ui-consistency.test.ts`, a source-scanning guard, or a pinned tool-list test: add the new names to the pinned lists.
- One job per file: new routes go in new files.

## Review Focus

1. The switch lands but the window never sends the new environment's settings (signed out, slow): the answer says so and does not hang.
2. An idle assistant whose connector only polls `/tools` must not block a switch.
3. The assistant's own open browser blocks its switch: the refusal says how it closes it.
4. The person switches environments while an assistant's sync or add is running: nothing is written to the other environment.
5. SQL that dodges a naive guard: `[USRACC_PASSWORD]`, `"usracc_password"`, `u.*`, a comment between tokens; and SQL that must still pass: `COUNT(*)`, `SELECT * FROM` another table, the column's name inside a plain string.

---

### Task 1: Search, add and sync logins from the bridge

**Files:**
- Create: `src-tauri/src/ai_bridge/login_routes.rs`, `src-tauri/tests/suite/agent_logins.rs`
- Modify: `ai_bridge/mod.rs` (mod and routes), `mcp/catalogue.rs`, `mcp/dispatch.rs`, `ai_tools.rs` (`AUTORUN_TOOLS`), `assistant_activity.rs`, `events.rs` (`AutorunDataKind::Accounts`), `src/hooks/useAutoRunDataSync.ts`, `src/lib/mcpTools.ts`, `src/bindings.ts` (generated), pinned tool lists in `suite/{tcm_mcp,ai_tools}.rs` and `tests/lib/mcpTools.test.ts`

**Interfaces:**
- Consumes: `commands::environments::{fill_accounts_in, fill_db_change_in, list_logins_in, add_logins_in}`, `stage_db`, `lookup_refusal`, `autorun_root`.
- Produces: routes `POST /accounts-sync` `{ accounts?: string[] }`, `POST /accounts-db-logins` `{ search: string }`, `POST /accounts-db-add` `{ logins: string[] }`; tools `sync_account_passwords`, `search_database_logins`, `add_database_logins`; and `pub async fn accounts_sync_in<S: RowSource>(root: &Path, store: &dyn SecretStore, rows: Result<&S, String>, body: &str) -> (u16, String)`, with `accounts_db_logins_in` and `accounts_db_add_in` alike (no `store`).

- [ ] **Step 1: Write failing tests** in `agent_logins.rs`, with a fake `RowSource` as in `suite/account_lookup.rs`:
  - `sync_answers_counts_and_never_a_password`: one changed, one unchanged, one with no row gives `updated 1, unchanged 1, no_row 1`; neither password is in the answer; the accounts file holds the new one.
  - `sync_refuses_an_account_that_is_not_saved`: 400 naming the key; nothing is read or written.
  - `sync_is_left_to_the_person_when_the_database_changed`: `set_last_fill_db` to another id gives 409, containing both database labels and "Sync Database"; no statement is asked.
  - `search_lists_logins_and_marks_saved_ones`: `{ logins: [{ login, saved }], cut_short }`.
  - `a_blank_search_lists_the_first_logins`, as the person's picker does; a search over `SEARCH_LIMIT` gives 400.
  - `add_saves_the_password_and_answers_logins_only`: `{ environment, added: [{ key, username }], already_saved, not_added: [{ login, reason }] }`, with no password anywhere.
  - `add_refuses_an_empty_list`: 400.
  - `each_is_refused_off_a_test_environment`: 400 containing `NOT_TEST`; no statement is asked.
  - `an_unknown_field_is_refused_without_repeating_it`: a body with `password` gives 400 and the value is not echoed.
  - `a_switch_during_the_lookup_writes_nothing_to_the_other_environment`: a fake that selects another environment while it answers; neither environment gains an account in the wrong folder.
- [ ] **Step 2: Run** `cargo test --test suite agent_logins::` and see them fail.
- [ ] **Step 3: Implement.** Parse with `deny_unknown_fields` and never quote serde's error. `add_logins_in` answers counts only, so work out each added `key` by reading the accounts of the same environment id again. Notify `AutorunDataKind::Accounts` after a sync or add that changed something, and map it in `DATA_KIND_KEYS` to the key the Accounts dialog reads. Activity: `/accounts-sync` is `(Saved, "Synced account passwords")` and `/accounts-db-add` is `(Saved, "Added accounts from the database")`; the search is not listed.
- [ ] **Step 4: Catalogue.** Each description says: test environments only; no password is ever shown; TCM reads and saves it. `search_database_logins` says the results are usernames, and to use `db_query` on role or status columns to choose between them. `add_database_logins` says it saves at once with no approval, and to add only what the job needs. Point `propose_accounts` at it for logins the person should choose. `mcpTools.ts` gets a label and summary for each.
- [ ] **Step 5: Run** `cargo test --test bindings`, `cargo test --test suite agent_logins::`, `cargo test --test suite tcm_mcp::`, `cargo test --test suite ai_tools::`, `npx vitest run tests/lib/mcpTools.test.ts`, `npx tsc --noEmit`. All pass.
- [ ] **Step 6: Commit** `feat(auto-test): let the assistant sync and add logins from the database`.

### Task 2: Keep the password column out of assistant SQL

**Files:**
- Create: `src-tauri/src/db/password_guard.rs`, `src-tauri/tests/suite/db_password_guard.rs`
- Modify: `db/mod.rs`, `ai_bridge/db_tools.rs`, `ai_bridge/mod.rs`, `mcp/catalogue.rs` (`db_query`)

**Interfaces:**
- Produces: `pub struct Protected { pub table: String, pub password_column: Option<String> }`; `pub fn protected_in(root: &Path) -> Vec<Protected>`, the shipped default plus every environment's lookup; `pub fn check(sql: &str, protected: &[Protected]) -> Result<(), String>`; `pub const PASSWORD_COLUMN_REFUSED: &str = "TCM does not let an assistant read or change the column that holds the test accounts' passwords - use sync_account_passwords, search_database_logins or add_database_logins, which keep the password inside TCM"`; `pub const NAME_THE_COLUMNS: &str = "name the columns you need from the account table - selecting everything would include its passwords"`.

- [ ] **Step 1: Write failing tests.** With the default lookup:
  - Refused as the column: `SELECT USRACC_PASSWORD FROM PeoplesHR.HS_SM_USER_ACCOUNT`; the same as `[usracc_password]`, `"USRACC_PASSWORD"` and `u.USRACC_PASSWORD`; `UPDATE ... SET USRACC_PASSWORD = 'x'`; `WHERE USRACC_PASSWORD LIKE 'a%'`; the column named in a second CTE.
  - Refused as everything: `SELECT * FROM HS_SM_USER_ACCOUNT`; `SELECT u.* FROM [PeoplesHR].[HS_SM_USER_ACCOUNT] u`; `SELECT TOP (5) /* x */ * FROM ...`; `SELECT a.*, b.USRACC_USER_ID FROM Other a JOIN HS_SM_USER_ACCOUNT b ON ...`.
  - Refused inside a string only when the statement also has `OPENQUERY`, `OPENROWSET` or `OPENDATASOURCE`.
  - Allowed: `SELECT USRACC_USER_ID FROM HS_SM_USER_ACCOUNT`; `SELECT COUNT(*) FROM HS_SM_USER_ACCOUNT`; `SELECT * FROM dbo.LeaveRequest`; `SELECT COLUMN_NAME FROM INFORMATION_SCHEMA.COLUMNS WHERE COLUMN_NAME = 'USRACC_PASSWORD'`; the column named in a comment.
  - With a lookup whose password column is detected (empty), any identifier `password_candidates` would accept is refused in a statement naming that table, and allowed elsewhere (`PASSPORT_NO` from another table).
  - Changing one environment's lookup away from the default leaves the default protected.
  - Through the routes: `/db-query` refuses `sql`, and one bad entry in `statements`, before any connection is looked up.
- [ ] **Step 2: Run** `cargo test --test suite db_password_guard::` and see them fail.
- [ ] **Step 3: Implement** one tokeniser pass: identifiers (bare, bracketed, quoted), literals, comments, punctuation; names compare ignoring case. In a statement naming a protected table refuse every `*` except directly inside `COUNT(` or `COUNT_BIG(`.
- [ ] **Step 4: Apply it to the other SQL an assistant writes.** In `route_as`, before the match, for a POST to an `/autorun-` or `/api-template` path, check every string under a key that holds SQL, at any depth, including bodies that carry JSON as a string. Find the keys from the catalogue and the parsers (`expect_database`'s `sql`, a setup's checks, a flow's check, the id lookup). Bridge only: scripts already saved and the person's own saves are untouched. Test one refusal per kind.
- [ ] **Step 5: Run** the module, then `cargo test --test suite ai_bridge::`, `autorun_bridge::` and `db_guard::`. All pass.
- [ ] **Step 6: Commit** `feat(db): refuse assistant SQL that reads the test accounts' passwords`.

### Task 3: List and switch environments (Rust)

**Files:**
- Create: `src-tauri/src/ai_bridge/environment_routes.rs`, `src-tauri/tests/suite/agent_environments.rs`
- Modify: `ai_bridge/mod.rs` (`SwitchGate.pushed`, routes), `commands/ai_bridge.rs` (host, `push_context_with`), `commands/environments.rs` (shared switch), `commands/app_settings.rs`, `app_settings.rs`, `events.rs`, `commands/{env_copy,misc}.rs` (event fields), `autorun/agents.rs`, `lib.rs`, the catalogue, dispatch, tool lists and pins as in Task 1

**Interfaces:**
- Produces:
  - `AppSettings.assistant_env_switch: bool`, default true, also when missing from the file; command `set_assistant_env_switch(on: bool) -> Result<AppSettings, String>`.
  - `AutorunEnvironmentChanged { env_id, by_assistant: Option<String>, allow_failed: Vec<String> }`; `None` and empty for the person's own.
  - `SwitchGate.pushed: bool`: false when `move_bridge_to` moves the context, true when `push_context_with` takes a push for the active environment.
  - `agents::other_working(caller: &Caller, now_ms: u64) -> Option<String>`: the label of a live assistant with a different `id` that made a real call in the last `OTHER_WORKING_MS = 120_000`.
  - `pub trait EnvSwitchHost: Send + Sync { fn switch(&self, id: String, by: String) -> HostFuture<'_, Result<(), String>>; fn settled(&self, id: &str) -> bool; }`, `set_env_switch_host`, and `pub async fn environment_switch_with(host: &dyn EnvSwitchHost, caller: &Caller, root: &Path, allowed: bool, wait: Duration, body: &str) -> (u16, String)`.
  - `GET /autorun-environments` gives `{ switching_allowed, environments: [{ name, active, test_environment, can_switch }] }`; `POST /autorun-environment-switch` takes `{ name }`. Tools `list_environments` and `switch_environment`.

- [ ] **Step 1: Write failing tests:**
  - `lists_names_and_flags_only`: no id, address, database or account in the answer.
  - `switches_by_name_ignoring_case_and_spaces`: the host is asked once, with the right id and the caller's label.
  - `an_unknown_name_lists_the_real_ones`: 404, and nothing is created.
  - `already_active_is_a_plain_answer`: 200, host not asked, even with the toggle off.
  - `refused_when_the_toggle_is_off`: 409 saying the person turned it off on the AI Bridge tab; host not asked.
  - `refused_for_an_environment_not_marked_test`: 409 naming it and "Test environment"; host not asked.
  - `refused_while_another_assistant_works`: 409 with its label; not refused for the caller's own subagents, for one quiet for over two minutes, or for one that only called `GET /tools` or `/ping`.
  - `a_host_refusal_is_passed_on_with_the_way_out`: `SWITCH_SUPERVISED_OPEN` and `SWITCH_BROWSER_SIGNED_IN` come back as 409, adding that the assistant closes its own browser with `end_autorun_discovery` and that only the person closes theirs.
  - `waits_until_the_window_has_sent_the_new_settings` and `says_so_when_it_has_not_in_time`: both 200; the second says some tools may be off until TCM's window has caught up.
  - `a_push_for_the_new_environment_marks_it_settled_and_a_stale_one_does_not`, with `move_bridge_to` and `push_context_with`.
  - `no_tool_changes_the_toggle_or_creates_an_environment`: scan the catalogue's names and the routes.
  - A settings file from before the toggle reads as on.
- [ ] **Step 2: Run** `cargo test --test suite agent_environments::` and see them fail.
- [ ] **Step 3: Implement.** Move `env_set_active`'s body into one function that both it and the host call, taking `by: Option<String>`; the host passes the context's `working_dir`. The toggle and the test-environment flag are read again immediately before the switch. Wait at most 8 seconds, checking every 100 ms, with no lock held; settled means `pushed`, no holds, and the gate naming that environment. Activity: `(Saved, "Switched the environment")`.
- [ ] **Step 4: Catalogue.** `switch_environment` says it moves the person's whole app and every other assistant; to do it only when the job needs it and to say so in the chat; to finish and close its own browser first; and that it cannot create, edit or delete one. Update guide text that tells an assistant to have the person switch (search `autorun/guide/`, `api_templates/guide.rs`, `slash_commands.rs`).
- [ ] **Step 5: Run** `cargo test --test bindings`, then suite modules `agent_environments::`, `bridge_per_env::`, `environments::`, `agents::`, `tcm_mcp::`, `ai_tools::`. All pass.
- [ ] **Step 6: Commit** `feat(auto-test): let the assistant switch to a test environment`.

### Task 4: The window follows the switch, and the toggle

**Files:**
- Create: `src/components/AssistantEnvSwitch.tsx`, `tests/components/AssistantEnvSwitch.test.tsx`, `tests/hooks/useEnvironmentChangeSync.test.tsx` (extend it if it exists)
- Modify: `src/lib/environments.ts`, `src/hooks/useEnvironmentChangeSync.ts`, `src/screens/AiBridge.tsx`, `src/dev/demo.ts`

**Interfaces:**
- Consumes: Task 3's event fields, `setAssistantEnvSwitch`, `assistant_env_switch`.
- Produces: `adoptEnvironment(view: EnvListView): Promise<{ dbMissing: boolean }>`, the part of `switchEnvironment` after Rust has answered, used by both.

- [ ] **Step 1: Write failing tests:**
  - An event with `by_assistant: "Assistant 2"` reads the list, saves the new environment's database BEFORE the active environment id changes, then forgets the old environment's data and shows one toast: `Assistant 2 switched the environment to QA`.
  - With `allow_failed: ["Claude Code"]` a second, error toast names it, worded as `chooseEnv`'s.
  - An event with `by_assistant: null` behaves as today, with no toast.
  - A failed list read shows an error toast and does not throw.
  - Two events in a row end on the last environment.
  - The toggle shows the saved value, saves on click, goes back with an error toast when saving fails, and is shown in Basic mode.
- [ ] **Step 2: Run** those files and see them fail.
- [ ] **Step 3: Implement.** For an assistant's switch do not invalidate the list before `adoptEnvironment` has run: `loadEnvironments` calls `noteEnvironments`, and a push would then carry the old database for the new environment. The toggle sits in the Environment card, below Edit environments. Label: `Let the assistant switch environments`. Help: `Only to environments marked Test environment. The assistant can't create, edit or delete them.`
- [ ] **Step 4: Run** `npx tsc --noEmit`, `npm test`, `npm run build`. All pass.
- [ ] **Step 5: Commit** `feat(ai-bridge): follow an assistant's environment switch, with a switch to turn it off`.

### Task 5: Records

- [ ] Add owed hand checks and known limits to `docs/backlog.html` (views, procedures and synonyms are not seen by the password guard; a live switch, sync and add on a real database). Bump the three version places to 2.5.3-beta.27, with an end-user changelog entry. Update the How To Use source only if it documents the AI Bridge Environment card; if so re-take that shot with `--only`. Commit.
