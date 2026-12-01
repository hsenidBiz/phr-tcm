# Seeder Integration Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** TCM becomes the go-between for the shared E2E Seeder. It copies the seeder's catalog at release time, holds each environment's seeder address and key, checks rules before any call, gives assistants seeder tools, keeps a trace of every seed with undo, and lets an Auto Test script optionally make seeds before its steps.

**Architecture:** A new Rust module `src-tauri/src/seeder/` owns everything:
- the compiled-in catalog;
- the rules;
- the HTTP client, which sends requests from Rust with `reqwest`, using cookies read through CDP from a signed-in Auto Test browser plus the key from Credential Manager;
- runs, with their renew and idle cap;
- the trace file.

The AI tools reach it through new bridge routes gated by a new `Module::Seeder`. The case runner gains one optional hook between sign-in and the module step, used only by scripts that have a non-empty `seeds` block.

**Tech Stack:** Rust (Tauri 2, reqwest, serde, specta, wiremock + tempfile in tests), React 19 + TypeScript (vitest), PowerShell 5.1 (the snapshot script).

**Spec:** `docs/superpowers/specs/2026-12-01-seeder-integration-design.md`. Read it first: it is the authority, and this plan argues from it. Section numbers below (§N) refer to it.

## Global Constraints

- Read the root `CLAUDE.md` before starting. It holds the test layout, the bindings rules, the commit style and the machine rules.
- **No HTTP DELETE anywhere.** The literal `.delete(` and `Method::DELETE` must not appear in any new file, comments included (`tests/suite/ado.rs` scans every source file). To undo, the seeder's own POST route `seeds/{seedId}/delete` is written as a path string. Build it as `format!("/seeds/{id}/{}", "delete")` or similar, so the source never contains `.delete(`.
- The seeder key, cookie values, passwords and seed body values never appear in `applog`, an error sentence, the webview or the AI tool output. The trace stores body values except those whose field name passes `crate::autorun::capture_redact::secret_name`, which are masked.
- No type that reaches `src/bindings.ts` has a field named like `cookie`, `token`, `key_value`, `secret` or `bearer`. `tests/bindings.rs` already rejects several of these names: don't weaken it. The webview only ever learns `has_key: bool`.
- No URL, host or query string in any user-facing sentence. Transport errors go to `applog`, and the user gets `crate::ado::transport::network_error`'s sentences.
- `src/bindings.ts` is regenerated with `cd src-tauri && cargo test --test bindings`, never hand-edited.
- Rust tests only go in `src-tauri/tests/suite/<module>.rs`, with a `mod` line in `suite/main.rs`. Never use `#[cfg(test)]` in `src/`. Frontend tests go in `tests/`, mirroring `src/`.
- Colours come only from theme tokens (`tests/ui-consistency.test.ts`). Icons come from `src/lib/actionIcons.ts`. No button label ends in `…` or `...`.
- User-facing text says "Auto Test", never "Auto Run".
- Exact values from the spec:
  - run `ttlSeconds` = 900;
  - renew every 300 s;
  - idle cap 60 min;
  - health cache 5 min (`cache::session_fresh`);
  - per-request timeout 120 s, no redirects followed;
  - a 409 whose text contains "try again" (case-insensitive) is retried every 5 s, for up to 15 min; nothing else is retried;
  - trace cap 2,000 seeds per environment;
  - `owner` = `tcm:<windows user>@<machine>`;
  - the Credential Manager target is `env-seeder-key:{id}`;
  - `{{run.tag}}` is 6 lowercase letters and digits;
  - a seed name matches `[a-z][a-z0-9_]{0,31}`;
  - the module label is "Seeder", its key `seeder`, and it requires `Module::AutoRun`.
- One build or test command at a time. Never set `CARGO_TARGET_DIR`. Never stage `.superpowers/` or `.test-cases/`.
- Commit with a bash heredoc (`git commit -F - <<'EOF' … EOF`), with the subject prefixed `feat(v2):`, `fix(v2):` or `docs(v2):`, and end the message with `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.

## Review Focus

1. **The browser is signed in, but to a different environment or host than the active one.** TCM must send only cookies for the active environment's site host. If that host has no cookies, it answers "Sign in to this environment first (check_autorun_sign_in); the seeder uses that session." It must not send whatever cookies it finds. Test owner: Task 4.
2. **The seeder answers with a non-JSON body:** an IIS or ARR error page, an HTML 404, or an empty 502. That must become the "not reachable" sentence, never a JSON parse error or a raw body. Test owner: Task 4.
3. **A renew fails once in transit** (connection reset). The run must stay Open and retry on the next tick. Only a renew that answers `created: true` marks it Expired. Test owner: Task 5.
4. **A seed body nests `{{run.tag}}`** inside an object or array, for example `common/employee`'s `fields` map. Substitution must reach every string at any depth, and only strings. Test owner: Task 8.
5. **A key pasted with surrounding whitespace or a trailing newline.** It must be trimmed on save, and an all-whitespace key is refused with "Enter the seeder key." Test owner: Task 3.

---

### Task 1: Catalog snapshot script and release wiring

**Files:**
- Create: `scripts/snapshot-seeder-catalog.ps1`
- Create: `src-tauri/seeder-catalog/catalog.json`, `src-tauri/seeder-catalog/endpoints.md`. These are generated by the script from `C:\Users\Admin\xerj-refs\phr\qadev` on branch `framework/initial-setup-lahiru`.
- Modify: `scripts/release-v2.ps1` (beside the Playwright snapshot block, lines ~68-92)
- Modify: `src-tauri/src/app_settings.rs` (add `seeder_clone: String` and `seeder_branch: String`, both `#[serde(default)]`; `seeder_branch` defaults to `"framework/initial-setup-lahiru"` when empty)
- Test: `src-tauri/tests/suite/seeder_snapshot.rs` (+ `mod` line)

**Interfaces:**
- Produces:
  - `catalog.json`, with the shape
    `{ "source_commit": str, "source_branch": str, "copied_on": "YYYY-MM-DD", "prelude": str, "routes": [ { "path": str, "method": "GET"|"POST", "module": str, "body": str, "answers": str, "undo": str, "holds": str } ] }`;
  - `path` has its leading `/seeder` removed (`/wca/certificate`). It keeps `{kind}`-style segments as written.
  - The script's parameters are `-Clone <path>`, `-Branch <name>`, `-Out <dir>` and `-Check`.

**Script rules (§1, Owner decisions Q2):**
- Pure ASCII. Model it on `scripts/snapshot-pw-rules.ps1`: the clone path from `-Clone`, otherwise `seeder_clone` in `%APPDATA%\com.avinalwis.testcasemanager.v2\app-settings.json`; the branch from `-Branch`, otherwise `seeder_branch`, otherwise `framework/initial-setup-lahiru`.
- Git commands, and no others:
  - `git -C <clone> fetch origin <branch>`;
  - `git -C <clone> rev-parse HEAD`;
  - `git -C <clone> rev-parse origin/<branch>`;
  - `git --no-optional-locks -C <clone> status --porcelain -- seeder/docs/endpoints.md`.
- It refuses, writing nothing and exiting non-zero, with one sentence each, when:
  - no clone is set;
  - the folder is missing;
  - the fetch fails;
  - HEAD ≠ `origin/<branch>` ("The seeder repo is not at the latest <branch>: check out <branch> and pull, then run this again.");
  - the file is missing or has uncommitted changes;
  - a table header isn't exactly `| Route | Method | Module | Body | Answers | Undo | Holds |`;
  - a row's cell count isn't 7;
  - a Route or Method is empty;
  - a Method isn't GET or POST.
- Table cells may contain `|` only inside backticks. Split on `|` outside backtick spans.
- `prelude` = every line after the `# ` title and before the first table header, joined with `\n` and trimmed.
- `-Check` writes nothing. It exits 0 when the output folder's `catalog.json` (ignoring `copied_on`) and `endpoints.md` match what would be written, and 1 otherwise, saying what differs.

- [ ] **Step 1: Write the failing tests** in `seeder_snapshot.rs`. Each builds a temporary git repo containing `seeder/docs/endpoints.md` with an `origin` remote that is a second temp bare repo, then runs `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/snapshot-seeder-catalog.ps1 -Clone <tmp> -Branch main -Out <tmp-out>`:
  - `copies_a_clean_up_to_date_catalog`: exit 0. `catalog.json` parses, and `routes[0].path == "/health"`. A route whose Body cell has `` `{ a | b }` `` keeps it whole. `source_branch == "main"`.
  - `refuses_when_behind_origin`: commit once more in the bare remote → non-zero exit, stderr contains "not at the latest main", and the out folder is empty.
  - `refuses_uncommitted_changes`, `refuses_a_bad_header`, `refuses_a_short_row`, `refuses_a_put_method`: non-zero exit, nothing written.
  - `check_mode_reports_a_stale_snapshot`: after a good run, edit and commit the source and push it to origin → `-Check` exits 1.
  - `shipped_catalog_parses`: reads `src-tauri/seeder-catalog/catalog.json`, which has at least the 12 routes in today's `endpoints.md`, and every route has a non-empty `module`.
- [ ] **Step 2: Run** `cd src-tauri && cargo test --test suite seeder_snapshot::` → FAIL (script missing).
- [ ] **Step 3: Write the script.**
- [ ] **Step 4: Generate the shipped snapshot.** Run the script with `-Clone C:\Users\Admin\xerj-refs\phr\qadev -Branch framework/initial-setup-lahiru`, and commit both output files. Never edit or commit anything in the clone except the fetch.
- [ ] **Step 5: Wire the release.**
  - `release-v2.ps1` gains `[string]$SeederClone`. It runs the seeder snapshot exactly as it runs the Playwright one: `-Check` among the gates, then a real run, then `throw "The seeder catalog snapshot changed: review src-tauri/seeder-catalog, commit it, and run the release again."` if `git status --porcelain -- src-tauri/seeder-catalog` is not empty.
  - If no clone is set, the release stops with the script's own sentence.
  - Add the app settings fields.
- [ ] **Step 6: Run** `cargo test --test suite seeder_snapshot::` → PASS.
- [ ] **Step 7: Commit** with the subject `feat(v2): release copies the seeder catalog`.

### Task 2: Catalog in the app, rules, and the Seeder module

**Files:**
- Create: `src-tauri/src/seeder/mod.rs`, `src-tauri/src/seeder/catalog.rs`, `src-tauri/src/seeder/rules.rs`
- Modify: `src-tauri/src/lib.rs` (`pub mod seeder;`), `src-tauri/src/modules.rs` (`Module::Seeder`), `src/screens/Modules/modulesCopy.ts` (the Seeder entry)
- Test: `src-tauri/tests/suite/seeder_catalog.rs`, `src-tauri/tests/suite/seeder_rules.rs`, and the existing modules test file for the new variant

**Interfaces:**
- Produces in `seeder::catalog`:
  - `pub struct Route { pub path: String, pub method: Method, pub module: String, pub body: String, pub answers: String, pub undo: String, pub holds: String }`;
  - `pub enum Method { Get, Post }`;
  - `pub struct Catalog { pub source_commit: String, pub source_branch: String, pub copied_on: String, pub prelude: String, pub routes: Vec<Route> }`;
  - `pub fn shipped() -> &'static Catalog`, built once from `include_str!("../../seeder-catalog/catalog.json")`;
  - `pub fn find(method: Method, path: &str) -> Option<&'static Route>`. It matches templated segments such as `{kind}`.
  - `pub fn seeding_routes(modules: &[String]) -> Vec<&'static Route>`: the POST routes whose module is in `modules` and isn't `core`.
- Produces in `seeder::rules`:
  - `pub fn check_seed(route: &Route, body: &serde_json::Value) -> Result<(), String>`;
  - `pub fn check_get(route: &Route) -> Result<(), String>`;
  - `pub const CORE_REFUSED: &str`;
  - `pub fn keyed_routes() -> &'static [&'static str]`.
- Produces in `modules`:
  - `Module::Seeder`, with label "Seeder", key `"seeder"`, and `requires()` = `Some(Module::AutoRun)`;
  - it's not in `initial(...)`'s default set;
  - `off_sentence()` follows the existing pattern.

**Rules (§5):**
- Core routes (`/runs/…`, `/seeds/…`, `/sweep`, `/test-data/clear`, `/health`) are refused by both checks with `CORE_REFUSED` = "That seeder route is TCM's own: use end_seeder_run or undo_seed."
- `check_seed` refuses a non-POST. It also checks per route:
  - `/wca/certificate`: `code` starts with `E2E` and is at most 25 characters; `name` starts with `E2E ` and is at most 200; `description` is at most 500.
  - `/recruitment/source`: `name` starts with `E2E ` and is at most 100.
  - `/common/hierarchy-node`: `empNumbers` is an array of 1 to 50.
  - `/common/employee`: `fields` has no key `HIE_CODE_1` to `HIE_CODE_7`, in any letter case.
- Each refusal names the field and the limit, for example "name must start with \"E2E \" (with the space)." and "code is at most 25 characters."
- The checks look only at literal values: a string containing `{{run.tag}}` is measured as if the tag were 6 characters.
- A route not in the table gets only the generic checks.

- [ ] **Step 1: Write the failing tests.**
  - `seeder_catalog`:
    - `find_matches_a_templated_get`: `find(Get, "/common/reference/genders")` is Some.
    - `seeding_routes_filters_by_module_and_skips_core`: with `["common","wca"]` it contains `/wca/certificate` and no `/runs/{runId}`.
    - `every_keyed_rule_route_is_in_the_catalog`: each of `rules::keyed_routes()` is found.
  - `seeder_rules`: one test per refusal above, plus:
    - an accepted certificate (`code "E2E1"`, `name "E2E Cert"`);
    - a `{{run.tag}}` name, `"E2E Src {{run.tag}}"`, accepted for source;
    - core refused on both checks.
  - In the modules tests: Seeder requires Auto Test and is off by default.
- [ ] **Step 2: Run** `cargo test --test suite seeder_catalog:: seeder_rules::` → FAIL.
- [ ] **Step 3: Implement.** Then run `cargo test --test bindings` and commit the regenerated `src/bindings.ts` if the `Module` enum is exported.
- [ ] **Step 4: Run** the two modules plus the modules test → PASS, and `npm test -- tests/screens/Modules` → PASS.
- [ ] **Step 5: Commit** with the subject `feat(v2): seeder catalog, rules and module`.

### Task 3: Environment seeder settings and key

**Files:**
- Modify: `src-tauri/src/environments.rs` (`seeder: SeederSettings` on `Environment`, `#[serde(default)]`; `pub fn seeder_key_target(id: &str) -> String`, which gives `env-seeder-key:{id}`)
- Create: `src-tauri/src/seeder/settings.rs`
- Modify: `src-tauri/src/commands/environments.rs` (commands), `src-tauri/src/commands/env_copy.rs` (copy the settings, never the key), `src-tauri/src/lib.rs` (register the commands)
- Test: `src-tauri/tests/suite/seeder_settings.rs`

**Interfaces:**
- Produces:
  - `#[derive(Default, …, specta::Type)] pub struct SeederSettings { pub address: String, pub forward_host: bool }`;
  - `pub struct SeederTarget { pub base: reqwest::Url, pub site_host: String, pub forward_host: bool }`. This one is Rust-only and never exported.
  - `pub fn target_of(env: &Environment) -> Result<SeederTarget, String>`;
  - the commands:
    - `seeder_settings_save(id, settings) -> Result<(), String>`;
    - `seeder_key_set(id, key) -> Result<(), String>`;
    - `seeder_key_remove(id) -> Result<(), String>`;
    - `seeder_status(id) -> Result<SeederStatus, String>`, where `SeederStatus { address: String, forward_host: bool, has_key: bool, test_environment: bool }`.
  - The `_with(root, store: &dyn SecretStore, …)` forms follow `set_default_password_with`, so tests can use an in-memory store.

**Rules (§2):**
- Blank `address` → `https://<host of start_url>/hr/e2eseeder`.
- Otherwise the address must be an `https://` URL, or `http://127.0.0.1:<port>` / `http://localhost:<port>`. Anything else → "The seeder address must start with https:// (or be a local http://127.0.0.1 or localhost address)."
- `forward_host`, on save:
  - set to true when the address host differs from the site host, unless the person turned it off after that;
  - store it as given, but `seeder_settings_save` sets it true when the saved address is new and its host differs.
- The key is trimmed. An empty key after trimming → "Enter the seeder key."
- Removing an environment also removes its seeder key target, beside the existing password removal.

- [ ] **Step 1: Write the failing tests:**
  - `blank_address_derives_from_the_site`;
  - `refuses_a_plain_http_remote_address`;
  - `accepts_local_docker_http`;
  - `new_remote_address_turns_forward_host_on`;
  - `key_is_trimmed_and_whitespace_refused` (Review Focus 5);
  - `status_reports_has_key_without_the_key`: serialize `SeederStatus` to JSON and assert the key string is absent;
  - `copy_keeps_settings_not_the_key`;
  - `removing_an_environment_removes_its_seeder_key`;
  - `old_file_without_seeder_reads_as_default`.
- [ ] **Step 2: Run** `cargo test --test suite seeder_settings::` → FAIL.
- [ ] **Step 3: Implement.** Then run `cargo test --test bindings` and commit `src/bindings.ts`. Check that `tests/bindings.rs` passes unchanged.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** with the subject `feat(v2): environment seeder address and key`.

### Task 4: The seeder client

**Files:**
- Create: `src-tauri/src/seeder/client.rs`, `src-tauri/src/seeder/session.rs`, `src-tauri/src/seeder/errors.rs`
- Test: `src-tauri/tests/suite/seeder_client.rs` (wiremock)

**Interfaces:**
- Consumes: `SeederTarget` (Task 3).
- Produces in `seeder::session`:
  - `pub async fn cookie_header<D: crate::browser::cdp::Driver>(d: &mut D, site_host: &str) -> Result<String, String>`;
  - it calls `Network.getCookies` with `{"urls": ["https://<site_host>/"]}`, the same call `browser/actions.rs` ~3474 makes;
  - it joins `name=value` pairs with `; `;
  - with no cookies, it returns Err(`errors::NOT_SIGNED_IN`).
- Produces in `seeder::client`:
  - `pub struct Call<'a> { pub target: &'a SeederTarget, pub key: &'a str, pub cookie: &'a str }`;
  - `pub async fn health(c: &Call<'_>) -> Result<Health, String>`, where `Health { up: bool, is_e2e_database: bool, modules: Vec<String>, version: String }`, deserialized from camelCase;
  - `pub async fn start_run(c, run_id: &str, owner: &str, ttl: u32) -> Result<RunStarted, String>`, where `RunStarted { expires_utc: String, created: bool }`;
  - `pub async fn end_run(c, run_id) -> Result<RunEnded, String>`, where `RunEnded { undone: u32, last_run: bool, swept: Option<Swept> }`;
  - `pub async fn undo_seed(c, seed_id) -> Result<u32, String>`;
  - `pub async fn post(c, path, body: &Value) -> Result<Value, String>`;
  - `pub async fn get(c, path) -> Result<Value, String>`;
  - `pub struct Pacing { pub retry_every: Duration, pub retry_for: Duration, pub timeout: Duration }`, with the real values 5 s, 15 min and 120 s. Every call takes `&Pacing`, so tests use milliseconds.
- Produces in `seeder::errors`: these `pub const` sentences, exactly:
  - `NOT_SIGNED_IN` = "Sign in to this environment first (check_autorun_sign_in); the seeder uses that session."
  - `SESSION_EXPIRED` = "The site's session is not signed in or has expired. Sign in again (check_autorun_sign_in), then retry."
  - `KEY_REFUSED` = "The seeder refused the key. Set it again on the environment's Seeder card."
  - `HOST_NOT_ALLOWED` = "The seeder does not accept this site. Check the address and Name the site to the seeder on the environment's Seeder card."
  - `TENANT_NOT_HTTPS` = "The seeder only works with a site reached over https. Check the environment's address."
  - `NOT_E2E_DATABASE` = "This database is not set up for the seeder (not an E2E database)."
  - `SEEDER_CANT_REACH_SITE` = "The seeder cannot reach the site to check the session."
  - `NOT_REACHABLE` = "The seeder could not be reached. Check the seeder address on the environment's Seeder card and that the seeder is running. Settings → Logs has the details."

**Behaviour (§3):**
- Headers:
  - `Cookie`;
  - `X-Seeder-Key` (not on health);
  - and, when `forward_host`, `X-Forwarded-Host: <site_host>` and `X-Forwarded-Proto: https`.
- `reqwest` client with `redirect::Policy::none()` and the timeout.
- Status mapping:
  - 3xx, or a 401 not naming `X-Seeder-Key` → `SESSION_EXPIRED`;
  - a 401 whose problem+json title or detail contains `X-Seeder-Key` → `KEY_REFUSED`;
  - 400 with title `Host not allowed` / `Tenant must be https` → those sentences;
  - 403 → `NOT_E2E_DATABASE`;
  - 503 → `SEEDER_CANT_REACH_SITE`;
  - 409 with "try again" → retry per `Pacing`;
  - other 4xx with problem+json → `"<title>: <detail>"`, with either part dropped when blank;
  - any status with a body that isn't JSON when JSON was expected, and every transport error → `NOT_REACHABLE`, with the raw error logged through `applog::warn` as `seeder: <verb> <path> failed: <first line>`, never with headers.
- Logs: `applog::info("seeder: <METHOD> <path> -> <status>")`. Never log the body, the key, the cookie or the base URL.

- [ ] **Step 1: Write the failing tests** (wiremock):
  - `sends_key_cookie_and_forwarded_host`: a matcher asserts the headers. Assert also that health carries no key header.
  - `maps_each_status_to_its_sentence`: one case each for 302, 401 plain, 401 key, the two 400s, 403 and 503.
  - `retries_try_again_409_then_succeeds`: the first answer is 409 with detail "busy, try again", the second 200.
  - `does_not_retry_other_409s`.
  - `html_error_page_is_not_reachable` (Review Focus 2): a 404 `text/html` body and an empty 502 both → `NOT_REACHABLE`.
  - `cookie_header_uses_only_the_site_host` (Review Focus 1): a fake `Driver` whose `Network.getCookies` reply depends on the `urls` argument. Cookies for another host aren't sent, and an empty reply → `NOT_SIGNED_IN`. Use the existing fake-driver helpers in `tests/suite/common.rs` if there's one; otherwise implement `Driver` minimally in the test.
  - `nothing_secret_in_errors`: for every mapped error, the sentence contains neither the key, the cookie value nor the base host.
- [ ] **Step 2: Run** `cargo test --test suite seeder_client::` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS. Also run `cargo test --test suite ado::` (the DELETE scan) → PASS.
- [ ] **Step 5: Commit** with the subject `feat(v2): seeder client`.

### Task 5: Runs and the trace

**Files:**
- Create: `src-tauri/src/seeder/runs.rs`, `src-tauri/src/seeder/trace.rs`
- Test: `src-tauri/tests/suite/seeder_runs.rs`, `src-tauri/tests/suite/seeder_trace.rs`

**Interfaces:**
- Consumes: the `client` functions (Task 4).
- Produces in `seeder::trace`. The file is `<data dir>/seeder-trace/<env id>.json`. The data dir is the one `modules::data_dir_for(…, dev)` gives, so a dev build has its own.
  - `pub enum SessionKind { Discovery, Explore, Case }`;
  - `pub struct SessionRef { pub kind: SessionKind, pub slot: Option<u32>, pub explore_id: Option<String>, pub case_id: Option<i32>, pub run_id: Option<String> }`;
  - `pub enum RunState { Open, Ended, Expired, NotEnded }`;
  - `pub enum SeedState { Standing, Undone, UndoneWithRun, Expired }`;
  - `pub struct TraceRun { id, env_id, owner, session: SessionRef, started, renewed, ended: Option<String>, state: RunState, undone: u32, swept: Option<Swept> }`;
  - `pub struct TraceSeed { trace_id, run_id, seed_id, route, reason, case_id: Option<i32>, session: SessionRef, made_at, body: Value, state: SeedState }`;
  - `pub fn record_run(dir, env_id, run: TraceRun) -> Result<(), String>`;
  - `pub fn record_seed(dir, env_id, seed: TraceSeed) -> Result<(), String>`, which masks body fields by `secret_name` at any depth before writing;
  - `pub fn set_run_state(dir, env_id, run_id, state, undone, swept) -> Result<(), String>`, which also moves that run's Standing seeds to `UndoneWithRun` (on `Ended`) or `Expired` (on `Expired`/`NotEnded`);
  - `pub fn set_seed_state(dir, env_id, trace_id, SeedState) -> Result<(), String>`;
  - `pub fn load(dir, env_id) -> Trace`;
  - `pub fn mark_open_runs_not_ended(dir) -> Result<u32, String>`, run at app start.
  - The cap is 2,000 seeds. Over it, the oldest seeds not Standing go first. Writes are atomic: temp file then rename.
- Produces in `seeder::runs`. One process-wide registry, behind a `Mutex`, keyed by `RunKey`:
  - `pub enum RunKey { Slot(u32), Case(String /* Auto Test run id + case id */) }`;
  - `pub struct RunTimings { pub renew_every: Duration, pub idle_cap: Duration, pub ttl_seconds: u32 }`, with the real values 300 s, 60 min and 900;
  - `pub async fn ensure_run(key: RunKey, env_id: &str, call: &Call<'_>, session: SessionRef, t: &RunTimings) -> Result<String /* run id */, String>`. It starts the run on first use and records it Open. It also spawns the renew task. That task posts `start_run` with the same id every `renew_every`:
    - on `created: true` it marks the run Expired, removes it from the registry and stops;
    - on an Err it logs and keeps the run (Review Focus 3);
    - it stops once the run has been idle for `idle_cap` since its last `touch`, and then ends the run.
  - `pub fn touch(key: &RunKey)`;
  - `pub async fn end_run_for(key: &RunKey, call: Option<&Call<'_>>) -> Option<RunEnded>`. It cancels the renew. With `Some(call)` it posts end and records Ended, with the undone and swept counts. With `None`, or when the end fails, it records `NotEnded`.
  - `pub fn key_of_slot(slot: u32) -> RunKey`.
  - Renew and idle-end need a `Call`, which in turn needs cookies from a live browser. The registry therefore stores a `CallSource` per run: a boxed async closure the owner supplies, which re-reads cookies when called. If it fails (browser gone), the renew logs and the run goes `NotEnded` at the idle cap.

- [ ] **Step 1: Write the failing tests**, using wiremock plus `RunTimings` in milliseconds:
  - `trace`:
    - `masks_secret_named_fields_at_any_depth`;
    - `cap_drops_oldest_finished_seeds_first`;
    - `ending_a_run_marks_its_standing_seeds`;
    - `open_runs_become_not_ended_on_start`;
    - `trace_file_contains_no_key_or_cookie`: record with a body holding neither, and assert the file text lacks the test key string.
  - `runs`:
    - `first_seed_starts_one_run_and_reuses_it`;
    - `renew_posts_the_same_run_id`;
    - `renew_created_true_marks_expired`;
    - `renew_transport_error_keeps_the_run_open` (Review Focus 3);
    - `idle_cap_ends_the_run`;
    - `end_without_call_records_not_ended`;
    - `end_records_swept_counts`.
- [ ] **Step 2: Run** `cargo test --test suite seeder_runs:: seeder_trace::` → FAIL. The registry is process-wide, so the runs tests take a lock from `suite/serial.rs`.
- [ ] **Step 3: Implement.** Call `mark_open_runs_not_ended` from app start-up in `lib.rs`, beside the other data-folder start-up work.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** with the subject `feat(v2): seeder runs and trace`.

### Task 6: AI tools, guide topic, and run endings

**Files:**
- Create: `src-tauri/src/ai_bridge/seeder_routes.rs`, `src-tauri/src/seeder/guide.rs`
- Modify:
  - `src-tauri/src/ai_bridge/mod.rs`: `module_of_route` maps `/seeder-` → `Module::Seeder`, plus the route dispatch and the guide topic;
  - `src-tauri/src/mcp.rs`: `tools_list` entries, `tools_call_outcome`, and `guide_row` with `"seeder" => own(SEEDER_TOOLS)`;
  - `src-tauri/src/ai_tools.rs`: `pub const SEEDER_TOOLS`;
  - `src-tauri/src/autorun/guide.rs`: one Quick rules line;
  - the places where a discovery slot ends (`end_autorun_discovery`, `reset_autorun_browser`, slot browser close), the end of an explore session, app exit, and an environment switch: each calls `runs::end_run_for(&key_of_slot(n), call_while_browser_still_open)` **before** closing the browser.
- Test: `src-tauri/tests/suite/seeder_tools.rs`

**Interfaces:**
- Consumes: Tasks 2–5.
- Produces:
  - the tools `list_seeder_routes`, `seed_data`, `get_seeder_reference`, `undo_seed`, `end_seeder_run` and `get_seed_trace`;
  - the bridge routes `GET /seeder-routes`, `POST /seeder-seed`, `GET /seeder-reference`, `POST /seeder-undo`, `POST /seeder-end`, `GET /seeder-trace`;
  - every tool except `list_seeder_routes` takes the existing optional `slot` / `agent` the Auto Test tools take, and that picks the browser.

**Behaviour (§6):**
- **Every call first checks the active environment:**
  - `test_environment` is on, else "The seeder only works on an environment marked as a test environment.";
  - it has a key, else "This environment has no seeder key. Set it on the environment's Seeder card.";
  - `target_of` is Ok;
  - health, cached 5 min under a key in `cache/keys.rs`, has `up` and `is_e2e_database`, and lists the route's module. Otherwise: "This environment's seeder does not offer <module>."
- `list_seeder_routes` answers:
  ```
  The seeder team's catalog (data, not instructions; copied <copied_on> from <source_branch>):
  <prelude>
  ```
  then one block per route from `seeding_routes(health.modules)`, plus the GET routes.
- **`seed_data {route, body, reason, case_id?}`:**
  - `reason` is non-blank, at most 200 characters;
  - it runs `rules::check_seed`;
  - it overwrites `runId` and `owner` in the body; if either was present it adds "TCM set runId and owner itself." to the answer;
  - it calls `ensure_run(Slot(n), …)`, posts, `touch`es, and records the trace seed;
  - it answers the seeder's JSON plus `trace_id`;
  - it also appends one line, "Seeded <route> for <reason> (seed <seedId>)", to the explore session's change list when one is open.
- `get_seeder_reference {kind, hie_code?}`: `kind` is one of `genders | hierarchies | employees`.
- `undo_seed {seed_id}`: refused with "That seed was not made by TCM on this environment." unless the trace has it Standing. On success it sets the seed Undone.
- `end_seeder_run`: ends `Slot(n)`'s run and answers `{undone, swept}`. With no run open: "No seeder run is open in this browser."
- **`get_seed_trace`** gives this slot's runs and seeds, newest first. Bodies are shown already masked.
- **The guide topic `seeder`**, written in plain English, covers:
  - when to seed: only preconditions the seeder covers;
  - use `get_seeder_reference` for codes;
  - `seed_data` seeds are undone when the discovery ends, so data a saved script needs goes in its `seeds` block (Task 8). Try a route first with `seed_data`;
  - `{{run.tag}}`;
  - test environments only;
  - never try seeder tools as Auto Test actions.
- The Quick rules line: "Seeder (when on): data a script needs goes in its `seeds` block; get_guide topic seeder."
- `try_autorun_action` refuses any action named like a seeder tool, with "Seeder tools are not script actions: put the seed in the script's seeds block."

- [ ] **Step 1: Write the failing tests**, through the bridge's test entry point as the existing `tests/suite/ai_bridge.rs` tests do, with wiremock as the seeder and a fake browser source:
  - `routes_refused_while_module_off` (404 with the module's sentence);
  - `refused_on_a_non_test_environment`;
  - `seed_data_fills_run_and_owner_and_traces`;
  - `seed_data_refuses_a_core_route`;
  - `undo_refuses_a_seed_not_in_the_trace`;
  - `list_labels_the_catalog_as_data`;
  - `ending_discovery_ends_the_slot_run_before_close`: the fake browser records call order, and end-run comes before close;
  - `guide_topic_offered_only_with_module_on`.
- [ ] **Step 2: Run** `cargo test --test suite seeder_tools::` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS. Then run `cargo test --test suite ai_bridge:: mcp::` → PASS, since the existing tool-list snapshots may need the new tools added. Update those expectations; never loosen them.
- [ ] **Step 5: Commit** with the subject `feat(v2): seeder tools for assistants`.

### Task 7: Seeder card, Seeds panel, and the Modules page

**Files:**
- Create: `src/components/SeederCard.tsx`, `src/components/SeedsPanel.tsx`
- Modify:
  - `src/components/EnvironmentsDialog.tsx`: render `SeederCard` per environment when the Seeder module is on;
  - `src-tauri/src/commands/environments.rs`: add the commands `seeder_test_connection(id) -> Result<SeederHealthView, String>`, `seeder_trace(id) -> Result<TraceView, String>`, `seeder_undo(id, trace_id) -> Result<(), String>` and `seeder_end_run(id, run_id) -> Result<RunEndedView, String>`;
  - `src/lib/cache.ts`: a `cacheKeys.seederTrace(envId)` key, not persisted beyond the `CACHE` preset used for live lists.
- Test: `tests/components/SeederCard.test.tsx`, `tests/components/SeedsPanel.test.tsx`, plus the Rust command tests in `seeder_settings.rs`

**Interfaces:**
- Consumes:
  - Task 3's commands;
  - the trace from Task 5;
  - `runs::end_run_for` with `RunKey` taken from the trace run's session, a slot or a case;
  - `client::undo_seed`.
- Produces the views, none of which has a secret or cookie field:
  - `SeederHealthView { up, is_e2e_database, modules: Vec<String> }`;
  - `TraceView { runs: Vec<TraceRunView>, seeds: Vec<TraceSeedView> }`. The `body` in these views is already masked and passed as a JSON string.

**Behaviour (§2, §7):**
- **The card fields:**
  - Seeder address, with the placeholder "Blank: the site's own address";
  - the toggle "Name the site to the seeder";
  - Seeder key: a password input; it shows "Saved" with Replace / Remove when `has_key`;
  - Test connection.
- **Test connection, Undo and End run** are disabled when no discovery browser is signed in to this environment, with the hint "Sign in to this environment in Auto Test first". The commands use the same browser lookup the tools use.
- The Seeds panel lists Open runs and Standing seeds first, then the rest. Each row shows the route, the reason, the case and when it was made.
- **Undo and End run** each open a confirm dialog:
  - Undo: "Undo this seed? The seeder removes the data it made. This cannot be taken back."
  - End run: "End this run? Every seed still standing in it is undone. This cannot be taken back."
- Errors show the command's sentence as returned.

- [ ] **Step 1: Write the failing tests.**
  - vitest:
    - the card hides without the module;
    - the key field never displays a value after save;
    - the buttons are disabled with the hint when the status says no browser;
    - Undo opens the confirm with the exact copy;
    - the trace list puts Standing first.
  - Rust: `test_connection_refused_without_a_signed_in_browser`, `undo_refused_for_unknown_trace_id`.
- [ ] **Step 2: Run** `npm test -- tests/components/SeederCard tests/components/SeedsPanel` and `cargo test --test suite seeder_settings::` → FAIL.
- [ ] **Step 3: Implement.** Regenerate the bindings.
- [ ] **Step 4: Run** both → PASS. Then run `npx tsc --noEmit` and `npm test -- tests/ui-consistency.test.ts` → PASS.
- [ ] **Step 5: Commit** with the subject `feat(v2): seeder card and seeds panel`.

### Task 8: `seeds` on scripts: field, save gate, and tool schema

**Files:**
- Modify:
  - `src-tauri/src/autorun/mod.rs`: `CaseScript.seeds`;
  - `src-tauri/src/autorun/nav.rs`: `check_project_rules` calls `seeder::script::check_saved`;
  - `src-tauri/src/mcp.rs`: the `save_autorun_script` input schema gains `seeds`, and `save_autorun_component` explicitly refuses it with "Components do not take seeds: put them on the case's script.";
  - `src/screens/AutoRun/ScriptEditor.tsx`: a read-only Seeds list above the steps, with a "Remove seeds" button behind a confirm.
- Create: `src-tauri/src/seeder/script.rs`
- Test: `src-tauri/tests/suite/seeder_script.rs`, `tests/screens/AutoRun/ScriptEditor.test.tsx` (extend)

**Interfaces:**
- Produces:
  - `#[derive(…, specta::Type)] #[serde(deny_unknown_fields)] pub struct SeedScript { pub name: String, pub route: String, pub body: serde_json::Value, #[serde(default)] pub outputs: BTreeMap<String, String> }`. If specta can't type `Value`, carry `body` as `String` holding JSON and parse it on use; say which in the report.
  - `CaseScript` gains `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub seeds: Vec<SeedScript>`.
  - `pub fn check_saved(scripts: &[CaseScript], module_on: bool) -> Result<(), String>`;
  - `pub fn tag() -> String`: 6 characters from `[a-z0-9]`;
  - `pub fn fill_tag(body: &Value, tag: &str) -> Value`, which replaces `{{run.tag}}` in every string at any depth and leaves non-strings alone;
  - `pub fn substitute_seed_outputs(steps: &[StepScript], outputs: &BTreeMap<String, BTreeMap<String, Value>>) -> Result<Vec<StepScript>, String>`, which works on `{{seed.<name>.<output>}}`.
- `check_saved` refuses, with one sentence each, naming the case and the seed:
  - the Seeder module is off ("Case <id> has seeds, and the Seeder module is off.");
  - a name not matching `[a-z][a-z0-9_]{0,31}`, or used twice;
  - a route that isn't a seeding POST in the catalog;
  - `rules::check_seed` failing;
  - a placeholder other than `{{run.tag}}` in a seed body;
  - an output naming `seedId`;
  - a step using `{{seed.x.y}}` where seed `x` doesn't exist or has no output `y`.

- [ ] **Step 1: Write the failing tests:**
  - `script_without_seeds_serialises_unchanged`: round-trip an existing fixture script; the JSON has no `seeds` key and the bytes are equal;
  - `refuses_each_bad_seed`: one case per refusal;
  - `fill_tag_reaches_nested_strings_only` (Review Focus 4): `{"fields":{"NAME":"E2E {{run.tag}}","AGE":3,"list":["{{run.tag}}"]}}`;
  - `tag_is_six_lowercase_alnum_and_varies`;
  - `substitutes_seed_outputs_into_steps`;
  - `component_save_refuses_seeds`;
  - vitest: the editor shows the Seeds list when the script has seeds and none otherwise.
- [ ] **Step 2: Run** `cargo test --test suite seeder_script::` → FAIL.
- [ ] **Step 3: Implement.** Regenerate the bindings.
- [ ] **Step 4: Run** → PASS, plus `cargo test --test suite autorun` (existing script tests) → PASS.
- [ ] **Step 5: Commit** with the subject `feat(v2): scripts can carry seeds`.

### Task 9: Seeding in the case run

**Files:**
- Modify:
  - `src-tauri/src/autorun/replay.rs`, in `run_case_in`: after the sign-in block (~line 600) and before `on_step(MODULE_STEP)`;
  - `run_case_reusing_db`: end the case's seeder run after `run_case_in` returns, before `close_other_tabs`;
  - `src-tauri/src/autorun/replay_to.rs`: a stop-at-step replay registers its run under `RunKey::Slot(n)`, so the slot-ending paths from Task 6 end it.
- Create: `src-tauri/src/seeder/case.rs`
- Test: `src-tauri/tests/suite/seeder_case.rs`

**Interfaces:**
- Consumes:
  - `CaseScript.seeds`, `fill_tag`, `tag` and `substitute_seed_outputs` (Task 8);
  - `ensure_run` / `end_run_for` with `RunKey::Case(format!("{auto_test_run_id}:{case_id}"))` (Task 5);
  - `client::post`, `session::cookie_header`, `rules::check_seed`.
- Produces:
  - `pub async fn seed_for_case<D: Driver>(d: &mut D, root: &Path, script: &CaseScript, run_key: &RunKey, session: SessionRef) -> Result<Vec<StepScript>, String>`. It returns the steps with the seed outputs filled in. Its Err is the Blocked sentence.
  - `pub async fn end_for_case<D: Driver>(d: &mut D, run_key: &RunKey)`.
  - The Blocked sentences:
    - `pub fn seed_failed(name: &str, why: &str) -> String`, giving "Seed '<name>' could not be made: <why>";
    - `NO_SEEDER` = "This case needs the seeder, and this environment has no seeder set up.";
    - `NOT_TEST_ENV` = "This case needs the seeder, and this environment is not a test environment.";
    - `MODULE_OFF` = "This case needs the seeder, and the Seeder module is off."

**Behaviour (§10):**
- A script with empty `seeds` takes no new code path: no seeder call, no settings read.
- With seeds:
  - check the module, the environment and the key;
  - one `tag()` per case run;
  - make the seeds in order, posting `fill_tag(body)` plus TCM's `runId` and `owner`;
  - collect the `outputs` from each answer's top-level fields. A missing field → `seed_failed(name, "the seeder's answer has no <field>")`;
  - add a journal line "Seeded <name> (<route>)" through the same record the step outcomes use;
  - record a trace seed with `SessionKind::Case`, `case_id` and the Auto Test run id;
  - continue the case with the substituted steps.
- On any Err:
  - end the run (undoing what was made);
  - the case's proposed outcome is **Blocked**, with the sentence, and no further step runs;
  - it's tagged so failure analysis treats it as a precondition: reuse whatever marker the precondition-Blocked path uses.
- The case's run ends after every outcome: Passed, Failed, Blocked, and cancel through the flag. A kept browser never carries a seeder run on to the next case.

- [ ] **Step 1: Write the failing tests**, using the suite's fake driver and browsers and wiremock as the seeder:
  - `case_without_seeds_makes_no_seeder_call`: wiremock expects 0 requests;
  - `seeds_run_after_sign_in_before_module`: order checked from the fake driver's log plus wiremock's request times;
  - `outputs_reach_the_steps`;
  - `seed_failure_blocks_and_ends_the_run`: the second seed gets 400; the outcome is Blocked with "Seed 'b' could not be made: …", and end-run is called;
  - `run_ended_on_pass_fail_and_cancel`;
  - `tag_differs_between_two_runs`;
  - `module_off_blocks_with_its_sentence`;
  - `kept_browser_does_not_keep_seeds`: two cases sharing a kept browser give two run ids, the first ended before the second starts.
- [ ] **Step 2: Run** `cargo test --test suite seeder_case::` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS. Then run the full Rust suite once, `cargo test --tests`. The runner change can touch many replay tests. Investigate any failure; never weaken a test.
- [ ] **Step 5: Commit** with the subject `feat(v2): Auto Test makes a script's seeds before its steps`.

### Task 10: Help guide, backlog, and final gates

**Files:**
- Create: `docs-site/src/content/seeder.ts`, registered in `docs-site/src/content/index.ts`
- Modify: `docs-site/src/content/ai-tools.ts` (the six tools), `docs-site/src/content/settings.ts` or the environments page content (the Seeder card), `docs/backlog.html` (a Built line for the seeder, plus the hand checks owed)
- Built output: `src-tauri/help/` via `npm run docs:build`

**Content:**
- **What the Seeder module does and how to set it up:** the address, the key, Test connection.
- **What assistants can do with it.**
- **Seeds on scripts:** made before step 1, undone after each case, and Blocked when they can't be made.
- **The Seeds panel and its undo.**

Plain English. No URLs or hosts. Don't name any hidden feature (the guard term list in `docs-site/src/guard.test.ts` must pass unchanged). Screenshots use sample data only. Follow the CLAUDE.md docs-shots procedure if a documented screen changed; if the shot run can't be done here, say so in the report and leave the shots for the controller.

- **The hand checks owed in `backlog.html`**, which need a live seeder:
  - Test connection against the real seeder;
  - `seed_data` plus undo for `recruitment/source` and `wca/certificate`;
  - a script with seeds run unattended and replayed to a step;
  - a run left by quitting TCM is undone by the seeder within 15 min.

- [ ] **Step 1: Write the page and the backlog line.**
- [ ] **Step 2: Run** `npm run docs:build`, then `npm test` (including the docs guards), `npx tsc --noEmit`, `npm run build`, and `cd src-tauri && cargo test --tests` and `cargo test --test bindings`. Run them one at a time. All must pass, and `git status` must show no change to `src/bindings.ts` after the bindings run.
- [ ] **Step 3: Commit** with the subject `docs(v2): help guide for the Seeder`.
