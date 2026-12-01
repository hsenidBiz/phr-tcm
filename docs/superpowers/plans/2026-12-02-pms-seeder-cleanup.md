# PMS Seeder Cycle Clean-up Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Auto Test cases and assistant sessions tag the performance cycles they make, and TCM deletes exactly those through the PMS seeder when the case or session ends. The whole feature is held back behind the Settings unlock.

**Architecture:** A new held-back `Module::Seeder`. A Rust `seeder/` module holds the HTTP client (reqwest, cookies from the Auto Test browser, key from Credential Manager), the pure tag and name rules, the per-environment trace, and a clean-up engine written against a `SeederApi` trait so it can be tested with a fake. The runner, the discovery-end path, the AI tools and one environment card call into that engine.

**Tech Stack:** Rust (Tauri 2, reqwest, tokio, wiremock in tests), React 19 + TypeScript, vitest.

**Spec:** `docs/superpowers/specs/2026-12-02-pms-seeder-cleanup-design.md`

## Global Constraints

- Every Rust test is an integration test in `src-tauri/tests/suite/<module>.rs` with a `mod` line in `suite/main.rs`. Never `#[cfg(test)]` in `src/`. Frontend tests in `tests/`, mirroring `src/`.
- No HTTP DELETE anywhere. The substring `.delete(` and `Method::DELETE` never appear outside `ado/deletion.rs`, comments included (`tests/suite/ado.rs`). The seeder's delete is a POST to `/cycles/{id}/delete`.
- No field named or holding a cookie, token or key in any type that reaches `src/bindings.ts`. Regenerate with `cargo test --test bindings`; never hand-edit.
- No URL, key, cookie or address in a user-facing sentence, a tool answer, or `applog`.
- Key target: `env-seeder-key:pms:{id}`. Default address: `https://<site host>/hr/pmsv10/seeder`, site host taken from the environment's `start_url`.
- Tag: 6 characters from `a-z0-9`. Cycle name pattern: `<prefix>TCM <...> <tag>` — starts with `prefix + "TCM "`, ends with `" " + tag`. Exact, ordinal, case-sensitive comparisons.
- Held back: on a locked machine nothing names the feature. The "not available" sentence is `modules::NOT_AVAILABLE` ("That module is not available on this machine."). Commits, the changelog, the README and committed docs never name the Settings unlock.
- Colours from theme tokens only; icons from `src/lib/actionIcons.ts`; no button label ends in `…` or `...` (`tests/ui-consistency.test.ts`).
- One build or test command at a time. Never set `CARGO_TARGET_DIR`. Never stop processes by image name. Never stage `.superpowers/` or `.test-cases/`.
- Commit with a bash heredoc (`git commit -F - <<'EOF' … EOF`), message ending `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.
- User-facing text says "Auto Test", never "Auto Run".

## Review Focus

1. **A site redirect to sign-in (302) from `health` or `list_cycles`**: must read as the session sentence, never be followed, never parsed as JSON. Test in Task 3.
2. **A tag glued to the word before it** (`"QA-AUTO TCM Cycleabc123"`), in upper case, or under the Playwright suite's `QA-AUTO SO` names: must not match; only `" " + tag` at the end of a `prefix + "TCM "` name counts. Test in Task 3.
3. **Clean-up when the case was cancelled before any step ran, or the sign-in failed**: no seeder call at all when no tag was issued; with a tag issued, clean-up still runs. Test in Task 6.
4. **A key pasted with surrounding spaces or a trailing newline**: stored trimmed; an all-blank key is refused, not stored. Test in Task 2.
5. **The seeder answering 200 with an HTML page (a proxy or the PMS app instead of the plugin)**: a clear "not switched on" sentence, never a JSON panic. Test in Task 3.

---

### Task 1: Held-back module list and `Module::Seeder`

**Files:**
- Modify: `src-tauri/src/modules.rs`, `src-tauri/src/simple_mode.rs`, `src-tauri/src/ai_tools.rs` (add an empty `SEEDER_TOOLS: &[&str] = &[]` mapped to `Module::Seeder` in `module_of_tool` and chained in `module_tools`), `src-tauri/src/ai_bridge/mod.rs` (`module_of_route`: `path.starts_with("/seeder-")` → `Module::Seeder`)
- Modify: `src/lib/modules.ts`, `src/screens/Modules/ModuleTree.tsx` (position + icon for `seeder`), `src/screens/Modules/modulesCopy.ts`, `src/lib/newNav.ts`, `src/dev/demo.ts`, `docs-site/src/guard.test.ts` (add `/\bseeder\b/i` to the hidden-term list)
- Test: `src-tauri/tests/suite/modules.rs` (existing), `src-tauri/tests/suite/simple_mode.rs` (existing), `tests/lib/modules.test.ts`

**Interfaces:**
- Produces: `Module::Seeder` (key `"seeder"`, name `"Seeder"`, parent `Some(Module::AutoRun)`); `pub const HELD_BACK: [Module; 2] = [Module::CrystalReports, Module::Seeder]`; `pub fn held_back(m: Module) -> bool`. `HIDDEN_UNTIL_UNLOCKED` is removed; every user switches to `held_back`. TS: `export const UNLOCK_ONLY_MODULES: readonly Module[] = ["crystal_reports", "seeder"]` replaces `UNLOCK_ONLY_MODULE`.

- [ ] **Step 1: Write the failing tests** (Rust, in `suite/modules.rs`)

```rust
#[test] fn seeder_hangs_off_auto_test() { assert_eq!(Module::Seeder.parent(), Some(Module::AutoRun)); assert_eq!(Module::Seeder.key(), "seeder"); assert_eq!(Module::from_key("seeder"), Some(Module::Seeder)); }
#[test] fn both_held_back_modules_vanish_while_locked() {
    let all: BTreeSet<Module> = Module::ALL.into_iter().collect();
    let eff = effective(&all, false);
    assert!(!eff.contains(&Module::Seeder) && !eff.contains(&Module::CrystalReports));
    assert_eq!(effective(&all, true), all);
}
#[test] fn switching_seeder_on_while_locked_is_refused() { assert_eq!(refuse_if_locked(Module::Seeder, true, false), Err(NOT_AVAILABLE.to_string())); assert!(refuse_if_locked(Module::Seeder, false, false).is_ok()); }
#[test] fn locked_off_sentence_names_nothing() { assert_eq!(Module::Seeder.off_sentence_for(false), NOT_AVAILABLE); assert_eq!(Module::Seeder.off_sentence_for(true), "Seeder is switched off in Modules"); }
#[test] fn no_existing_install_starts_with_seeder() { assert!(!initial(true, true, true, false).contains(&Module::Seeder)); assert!(initial(false, false, false, true).contains(&Module::Seeder)); }
#[test] fn seeder_routes_belong_to_seeder() { assert_eq!(v2_lib::ai_bridge::module_of_route("/seeder-cycles"), Some(Module::Seeder)); }
```

In `suite/simple_mode.rs`, replace each `HIDDEN_UNTIL_UNLOCKED` use with `held_back(..)` and add: `assert!(!modules_to_switch_on(&BTreeSet::new()).contains(&Module::Seeder));`

In `tests/lib/modules.test.ts`: `UNLOCK_ONLY_MODULES` contains both; the offered set for a locked machine excludes `"seeder"`.

- [ ] **Step 2: Run them to verify they fail**

Run: `cd src-tauri && cargo test --test suite modules::` then `npx vitest run tests/lib/modules.test.ts`
Expected: compile error, `no variant Seeder`; vitest import error.

- [ ] **Step 3: Implement.** Add the variant everywhere `Module::ALL` / the `match`es list modules (the array becomes `[Module; 7]`). Webview: every `UNLOCK_ONLY_MODULE` comparison becomes `UNLOCK_ONLY_MODULES.includes(m)`. Modules page copy for Seeder: title "Seeder", one line "Deletes the performance cycles Auto Test makes, through the PMS seeder." (shown only when unlocked). Bump the docs guard term list. Search for other exhaustive matches on `Module` (`grep -rn "Module::CrystalReports" src-tauri/src src`) and add the arm.

- [ ] **Step 4: Run tests**

Run: `cd src-tauri && cargo test --test suite modules::` then `cargo test --test suite simple_mode::`, then `npx vitest run tests/lib tests/screens/Modules docs-site` and `npx tsc --noEmit`.
Expected: PASS.

- [ ] **Step 5: Regenerate bindings** — `cd src-tauri && cargo test --test bindings`; `src/bindings.ts` gains `"seeder"` in `Module`.

- [ ] **Step 6: Commit** — `feat(v2): Seeder module, held back like Crystal Reports`

---

### Task 2: Environment seeder settings and key

**Files:**
- Modify: `src-tauri/src/environments.rs` (`Environment.seeder: SeederSettings`, `pub fn seeder_key_target(id: &str) -> String`)
- Create: `src-tauri/src/seeder/mod.rs`, `src-tauri/src/seeder/address.rs`; register `pub mod seeder;` in `lib.rs`
- Modify: `src-tauri/src/commands/environments.rs` (key set/clear commands), `src-tauri/src/env_copy.rs` (copy address, never key)
- Test: `src-tauri/tests/suite/seeder_settings.rs`

**Interfaces:**
- Produces:
  - `#[derive(Default, Clone, Serialize, Deserialize, specta::Type, PartialEq, Debug)] pub struct SeederSettings { #[serde(default)] pub pms_address: String }` on `Environment` as `#[serde(default)] pub seeder: SeederSettings`.
  - `environments::seeder_key_target(id) -> String` = `format!("env-seeder-key:pms:{id}")`.
  - `seeder::address::pms_base(start_url: &str, configured: &str) -> Result<String, String>`: blank `configured` → `https://<host of start_url>/hr/pmsv10/seeder`; else `https://…`, `http://127.0.0.1:<port>…` or `http://localhost:<port>…` accepted with any trailing `/` trimmed; anything else `Err("The PMS seeder address must start with https://, or be a local http://127.0.0.1 or http://localhost address.")`. A `start_url` without a host → `Err("Set the environment's start address first.")`.
  - `commands::environments::set_seeder_key_with(root, store: &dyn SecretStore, id, key) -> Result<(), String>` (trims; blank → `Err("Enter the PMS seeder key.")`), `clear_seeder_key_with(root, store, id)`, and `seeder_key_with(store, id) -> Option<String>` (Rust-only, never a command). Tauri commands `env_set_seeder_key(id, key)` and `env_clear_seeder_key(id)` following `env_set_default_password` / `env_clear_default_password`. The environment's public view gains `seeder_has_key: bool` (find the struct the webview receives for environments, where the default password's `has_…` flag lives).
  - A `seeder.pms_address` change goes through the same environment save command as the other fields.

- [ ] **Step 1: Write the failing tests** (`suite/seeder_settings.rs`, using the in-memory `SecretStore` the default-password tests use)

```rust
#[test] fn blank_address_derives_from_site() { assert_eq!(pms_base("https://hrm.example.dev/hr/home/index", "").unwrap(), "https://hrm.example.dev/hr/pmsv10/seeder"); }
#[test] fn configured_address_is_trimmed() { assert_eq!(pms_base("https://a.dev/", "http://127.0.0.1:5090/seeder/").unwrap(), "http://127.0.0.1:5090/seeder"); }
#[test] fn plain_http_elsewhere_is_refused() { assert!(pms_base("https://a.dev/", "http://evil.dev/seeder").is_err()); }
#[test] fn key_is_stored_trimmed_under_its_own_target() { /* set "  k3y\n" → store holds "k3y" at "env-seeder-key:pms:<id>" */ }
#[test] fn blank_key_is_refused_and_not_stored() { /* set "  \n" → Err("Enter the PMS seeder key."), store empty */ }
#[test] fn older_environment_file_reads_with_no_seeder() { /* JSON without "seeder" → SeederSettings::default() */ }
#[test] fn copying_an_environment_keeps_the_address_not_the_key() { /* env_copy result: same pms_address; store has no key for the copy's id */ }
#[test] fn public_view_has_flag_but_never_the_key() { /* serialise the webview view: contains "seeder_has_key":true, not "k3y" */ }
```

- [ ] **Step 2: Run** `cd src-tauri && cargo test --test suite seeder_settings::` — Expected: compile errors.
- [ ] **Step 3: Implement** the struct, target, `pms_base` (parse with `url::Url` or the crate's existing URL parsing), the three `_with` functions, the two commands registered with specta, and env_copy.
- [ ] **Step 4: Run** `cargo test --test suite seeder_settings::` then `cargo test --test suite environments::` and `cargo test --test bindings` — Expected: PASS; `bindings.ts` gains the commands and `seeder` / `seeder_has_key`, and the bindings guard stays green.
- [ ] **Step 5: Commit** — `feat(v2): seeder address and key on each environment`

---

### Task 3: Seeder client, names and tags

**Files:**
- Create: `src-tauri/src/seeder/types.rs`, `src-tauri/src/seeder/client.rs`, `src-tauri/src/seeder/names.rs`, `src-tauri/src/seeder/errors.rs`
- Test: `src-tauri/tests/suite/seeder_client.rs` (wiremock), `src-tauri/tests/suite/seeder_names.rs`

**Interfaces:**
- Produces:
  - `types.rs`: `Health { status: String, version: String, name_prefix: String }`, `CycleSummary { id: i64, name: String, status: String }`, `DeleteReport { cycle_id: i64, name: String, status: String, dry_run: bool, total_rows: i64, deleted: Vec<TableRows>, detached: Vec<DetachedRows> }`, `TableRows { table: String, rows: i64 }`, `DetachedRows { table: String, column: String, rows: i64 }`. Serde `rename_all = "camelCase"` for the wire.
  - `errors.rs`: `pub enum SeederError { Session, Key, NotSwitchedOn, NotFound, Refused(String), Network(String) }` with `pub fn sentence(&self) -> String`:
    - `Session` → "The site's session is not signed in or has expired. Sign in again, then retry."
    - `Key` → "The PMS seeder refused the key. Set it again on the environment's Seeder card."
    - `NotSwitchedOn` → "The PMS seeder is not switched on for this site."
    - `NotFound` → "That cycle no longer exists."
    - `Refused(d)` → `d` (the problem's `detail`, first line only, at most 300 characters)
    - `Network(raw)` → `crate::ado::transport::network_error`'s sentence for the raw error (raw goes to `applog::warn` only)
  - `client.rs`:
    ```rust
    #[allow(async_fn_in_trait)]
    pub trait SeederApi {
        async fn health(&self) -> Result<Health, SeederError>;
        async fn list_cycles(&self, name_prefix: &str) -> Result<Vec<CycleSummary>, SeederError>;
        async fn delete_cycle(&self, cycle_id: i64, dry_run: bool) -> Result<DeleteReport, SeederError>;
    }
    pub struct HttpSeeder { base: String, cookie_header: String, key: String, http: reqwest::Client }
    impl HttpSeeder { pub fn new(base: String, cookie_header: String, key: String) -> Self }
    ```
    Requests: `GET {base}/health`, `GET {base}/cycles?namePrefix=<urlencoded>`, `POST {base}/cycles/{id}/delete?dryRun=<true|false>`, each with `Cookie: <cookie_header>`, `X-Seeder-Key: <key>`, `Accept: application/json`; `redirect::Policy::none()`; 60 s timeout. Mapping: 302/303/307 → `Session`; 401 whose body title contains `X-Seeder-Key` → `Key`, other 401 → `Session`; 404 on health → `NotSwitchedOn`, on delete → `NotFound`; 403/409/other 4xx-5xx with problem+json → `Refused(detail or title)`; a 200 whose content type isn't JSON or doesn't parse → `NotSwitchedOn`; transport error → `Network`. `Debug` for `HttpSeeder` prints neither cookie nor key.
  - `names.rs`: `pub fn new_tag() -> String` (6 chars `a-z0-9`, from `rand` or the crate's existing random source); `pub fn is_tag(s: &str) -> bool`; `pub fn tcm_prefix(site_prefix: &str) -> String` = `format!("{site_prefix}TCM ")`; `pub fn tag_of(name: &str, site_prefix: &str) -> Option<&str>`: the last 6 characters when `name` starts with `tcm_prefix(site_prefix)`, the character before them is a space, and they pass `is_tag`; `pub fn example_name(site_prefix: &str, tag: &str) -> String` = `format!("{site_prefix}TCM Cycle {tag}")`.

- [ ] **Step 1: Write the failing tests**

`seeder_names.rs`:
```rust
#[test] fn tags_are_six_lowercase_alnum_and_differ() { let a = new_tag(); let b = new_tag(); assert!(is_tag(&a) && is_tag(&b) && a != b); }
#[test] fn tag_of_reads_only_a_spaced_suffix() {
    assert_eq!(tag_of("QA-AUTO TCM Cycle abc123", "QA-AUTO "), Some("abc123"));
    assert_eq!(tag_of("QA-AUTO TCM Cycleabc123", "QA-AUTO "), None);
    assert_eq!(tag_of("QA-AUTO SO MAIN abc123", "QA-AUTO "), None);   // the Playwright suite's
    assert_eq!(tag_of("QA-AUTO TCM Cycle ABC123", "QA-AUTO "), None);
    assert_eq!(tag_of("qa-auto TCM Cycle abc123", "QA-AUTO "), None);
}
```

`seeder_client.rs` (wiremock `MockServer`, `HttpSeeder::new(server.uri(), "a=b".into(), "k".into())`):
```rust
#[tokio::test] async fn health_parses_and_sends_key_and_cookie() { /* mock GET /health matching header X-Seeder-Key=k and Cookie=a=b → 200 {"status":"ok","version":"1","namePrefix":"QA-AUTO "}; assert name_prefix */ }
#[tokio::test] async fn redirect_is_the_session_sentence() { /* 302 Location /hr/security/login → Err(Session) */ }
#[tokio::test] async fn key_401_versus_session_401() { /* 401 problem title "Missing or wrong X-Seeder-Key." → Key; 401 plain → Session */ }
#[tokio::test] async fn health_404_is_not_switched_on() {}
#[tokio::test] async fn html_200_is_not_switched_on() { /* 200 text/html "<html>" → NotSwitchedOn */ }
#[tokio::test] async fn list_sends_encoded_prefix() { /* query namePrefix="QA-AUTO TCM " exactly */ }
#[tokio::test] async fn delete_posts_with_dry_run_and_parses_report() { /* POST /cycles/41/delete?dryRun=true → report total_rows 312 */ }
#[tokio::test] async fn delete_404_is_not_found_and_409_carries_detail() {}
#[test] fn debug_hides_cookie_and_key() { assert!(!format!("{:?}", HttpSeeder::new("x".into(), "SECRETCOOKIE".into(), "SECRETKEY".into())).contains("SECRET")); }
#[test] fn sentences_name_no_url() { for e in [SeederError::Session, SeederError::Key, SeederError::NotSwitchedOn, SeederError::NotFound] { assert!(!e.sentence().contains("http")); } }
```

- [ ] **Step 2: Run** `cd src-tauri && cargo test --test suite seeder_names::` then `seeder_client::` — Expected: compile errors.
- [ ] **Step 3: Implement** the four files. Log one `applog::info` line per call: verb, path without host (`/health`, `/cycles`, `/cycles/{id}/delete`), status.
- [ ] **Step 4: Run** both modules, then `cargo test --test suite ado::` (the DELETE guard) — Expected: PASS.
- [ ] **Step 5: Commit** — `feat(v2): PMS seeder client, cycle names and tags`

---

### Task 4: Trace and the clean-up engine

**Files:**
- Create: `src-tauri/src/seeder/trace.rs`, `src-tauri/src/seeder/cleanup.rs`
- Test: `src-tauri/tests/suite/seeder_cleanup.rs`

**Interfaces:**
- Consumes: Task 3's `SeederApi`, `names::*`, types, `SeederError`.
- Produces:
  - `trace.rs`:
    ```rust
    pub enum Owner { CaseRun { run: String, case_id: i32 }, Session { slot: u16 }, Person }
    pub struct IssuedTag { tag: String, owner: Owner, issued_ms: u64, closed_ms: Option<u64> }
    pub struct Deletion { cycle_id: i64, name: String, total_rows: i64, at_ms: u64, by: Owner }
    pub struct Leftover { cycle_id: Option<i64>, name: String, tag: String, reason: String, at_ms: u64 }
    pub struct Trace { tags: Vec<IssuedTag>, deletions: Vec<Deletion>, leftovers: Vec<Leftover> }
    pub fn trace_path(data_dir: &Path, env_id: &str) -> PathBuf   // <data_dir>/seeder-trace/<env_id>.json
    pub fn load(path: &Path) -> Trace            // missing/unreadable → empty
    pub fn save(path: &Path, t: &Trace) -> Result<(), String>   // via crate::ai_tools::atomic_write
    impl Trace {
      pub fn issue(&mut self, owner: Owner, now_ms: u64) -> String;   // new_tag(), never one already in this trace
      pub fn close(&mut self, tag: &str, now_ms: u64);
      pub fn knows(&self, tag: &str) -> bool;
      pub fn open_tags(&self) -> Vec<&IssuedTag>;
      pub fn trim(&mut self);   // cap 2,000 entries across tags+deletions+leftovers; drop oldest closed tags, then oldest deletions; leftovers kept last
    }
    ```
    All serde-serialisable; `data_dir` is the app data folder that already hangs off the dev identity (the same one `extras.json` uses).
  - `cleanup.rs`:
    ```rust
    pub struct CleanupOutcome { pub deleted: Vec<Deletion>, pub leftovers: Vec<Leftover> }
    pub async fn clean_up_tag<S: SeederApi>(api: &S, trace: &mut Trace, tag: &str, by: Owner, now_ms: u64) -> CleanupOutcome
    pub async fn delete_one<S: SeederApi>(api: &S, trace: &Trace, cycle_id: i64, dry_run: bool) -> Result<DeleteReport, String>
    ```
    `clean_up_tag`: `health` → `list_cycles(tcm_prefix(prefix))` → keep `tag_of(name, prefix) == Some(tag)` → delete in descending `id` → a `Refused` on the first pass is retried once after the rest → `NotFound` counts as deleted with `total_rows: 0` → append deletions and leftovers to `trace` → `trace.close(tag)`. Any error before listing (health or list) → one `Leftover { cycle_id: None, name: "", reason: <sentence> }` and the tag stays **open**, so the panel shows it as not cleaned up.
    `delete_one`: refuses with "TCM only deletes the cycles it made." unless the cycle (looked up by `list_cycles(tcm_prefix)`) has a `tag_of` that `trace.knows`.

- [ ] **Step 1: Write the failing tests** with a `FakeSeeder` (holds a `Mutex<Vec<CycleSummary>>`, records the delete order, can be told to answer `Refused` for an id once, `NotFound` for an id, or fail health)

```rust
#[tokio::test] async fn deletes_only_this_tags_cycles_newest_first() { /* cycles: 40 "QA-AUTO TCM A t1t1t1", 41 "QA-AUTO TCM B t1t1t1", 42 "QA-AUTO TCM C zzzzzz", 43 "QA-AUTO SO MAIN t1t1t1" → order [41,40]; 42 and 43 untouched */ }
#[tokio::test] async fn a_409_gets_one_more_pass() { /* 40 refuses first time → deleted after 41; if it refuses again → Leftover with the detail */ }
#[tokio::test] async fn not_found_counts_as_gone() {}
#[tokio::test] async fn health_failure_leaves_tag_open_with_reason() { /* trace.open_tags() still has it; leftover reason == SeederError::NotSwitchedOn.sentence() */ }
#[tokio::test] async fn no_cycles_closes_the_tag() {}
#[tokio::test] async fn delete_one_refuses_untagged_and_foreign_tags() { /* "QA-AUTO SO MAIN x" and a TCM name with a tag not in the trace → Err */ }
#[test] fn issue_never_repeats_and_trace_round_trips() { /* save then load equal */ }
#[test] fn trim_keeps_leftovers_and_open_tags() { /* 2,500 closed tags + 3 leftovers + 1 open → total ≤ 2,000, leftovers and the open tag kept */ }
```

- [ ] **Step 2: Run** `cd src-tauri && cargo test --test suite seeder_cleanup::` — Expected: compile errors.
- [ ] **Step 3: Implement** the two files.
- [ ] **Step 4: Run** `cargo test --test suite seeder_cleanup::` — Expected: PASS.
- [ ] **Step 5: Commit** — `feat(v2): seeder trace and tag clean-up`

---

### Task 5: Session wiring, AI tools and discovery-end clean-up

**Files:**
- Create: `src-tauri/src/seeder/session.rs`, `src-tauri/src/ai_bridge/seeder_routes.rs`
- Modify: `src-tauri/src/ai_tools.rs` (`SEEDER_TOOLS = &["get_cycle_cleanup", "list_cleanup_cycles", "delete_cleanup_cycle"]`), `src-tauri/src/mcp.rs` (tool schemas + calls), `src-tauri/src/ai_bridge/mod.rs` (routes), `src-tauri/src/ai_bridge/discovery_end.rs` (clean up before the browser goes), `src-tauri/src/autorun/guide.rs` (topic `seeder` + one quick-rules line, both only when `modules::on(Module::Seeder)`), the list of actions refused inside discovery scripts (where `try_autorun_action` refuses tools)
- Test: `src-tauri/tests/suite/seeder_tools.rs`

**Interfaces:**
- Consumes: Tasks 2–4.
- Produces:
  - `session.rs`:
    ```rust
    pub async fn site_cookie_header<D: Driver>(d: &mut D, site_url: &str) -> Result<String, String>
    pub fn ready(env: &Environment, store: &dyn SecretStore, module_on: bool, unlocked: bool) -> Result<(String /*base*/, String /*key*/), String>
    pub async fn open_api<D: Driver>(d: &mut D, env: &Environment, store: &dyn SecretStore) -> Result<HttpSeeder, String>
    pub async fn clean_up_slot<D: Driver>(d: &mut D, root_data: &Path, env: &Environment, store: &dyn SecretStore, slot: u16)
    ```
    `site_cookie_header`: CDP `Network.getCookies` with `urls: [site_url]`, joined `name=value; …` (reuse or add a `Driver` method beside the existing cookie read used by `api_templates/runner.rs` / `browser/actions.rs`). `ready` refusals, in this order: module off → `Module::Seeder.off_sentence_for(unlocked)`; not a test environment → "The seeder only works on an environment marked as a test environment."; address invalid → `pms_base`'s sentence; no key → "Set the PMS seeder key on the environment's Seeder card first." A slot's tag is stored in the trace as `Owner::Session { slot }` and found again with `open_tags`. `clean_up_slot` does nothing when the slot has no open tag; otherwise it runs `clean_up_tag` and saves the trace. It never returns an error (the outcome goes to the trace and `applog`).
  - Tools (all through `/seeder-*` routes, gated by `Module::Seeder`; `active environment` = the one the slot's browser is signed in to; `slot` param as the other discovery tools take it):
    - `get_cycle_cleanup {slot?}` → `{ status: "up" | <sentence>, prefix, tag, name_pattern: "<prefix>TCM <anything> <tag>", example: example_name(prefix, tag), note }`. Issues the slot's tag on first call.
    - `list_cleanup_cycles {slot?}` → `{ cycles: [{id, name, status, owner: "this session" | "another TCM case or session" | "closed" }] }` for names with a TCM tag in this machine's trace; names whose tag isn't in the trace are left out.
    - `delete_cleanup_cycle {cycle_id, dry_run?, slot?}` → `delete_one`'s report or refusal.
  - Discovery end: every end path in `discovery_end.rs` that closes, releases or resets a slot's browser calls `clean_up_slot` **before** it does so (one call site through a shared helper, so no path is missed). End-of-explore goes through the same helper.
  - Guide topic `seeder` (≤ 40 lines): opt a script in with `cleanup: ["pms_cycles"]` when it makes performance cycles; name cycles `{{seeder.cycle_prefix}}TCM <words> {{run.tag}}`; in discovery, call `get_cycle_cleanup` first and type the example name; clean-up is automatic when the case or session ends; `delete_cleanup_cycle` with `dry_run: true` first when deleting by hand; never for other modules' data. Quick-rules line: "Performance cycles you make must carry the tag from get_cycle_cleanup (scripts: cleanup pms_cycles); TCM deletes them when you finish."

- [ ] **Step 1: Write the failing tests** (`suite/seeder_tools.rs`; route tests the way other bridge route tests call `ai_bridge` handlers in a dev-build test process, with a fake driver and wiremock seeder)

```rust
#[test] fn seeder_tools_belong_to_the_module() { for t in ["get_cycle_cleanup","list_cleanup_cycles","delete_cleanup_cycle"] { assert_eq!(module_of_tool(t), Some(Module::Seeder)); } }
#[test] fn locked_machine_lists_none_and_refusal_names_nothing() { /* refusal_text_for("get_cycle_cleanup", &all_but_held_back, false) == NOT_AVAILABLE; tools_list for that set has none of the three */ }
#[test] fn guide_topic_refused_while_locked() { /* guide_refusal_for(Some("seeder"), …, false) is Some(NOT_AVAILABLE) */ }
#[test] fn ready_refusals_in_order() { /* module off, not test env, bad address, no key → exact sentences above */ }
#[tokio::test] async fn get_cycle_cleanup_issues_one_tag_per_slot() { /* two calls → same tag; another slot → different tag */ }
#[tokio::test] async fn ending_discovery_cleans_before_the_browser_closes() { /* fake driver records "cookies read" then "closed"; wiremock saw the delete POST before close */ }
#[tokio::test] async fn ending_discovery_without_a_tag_calls_nothing() { /* wiremock received 0 requests */ }
#[test] fn tools_refused_as_tried_actions() {}
```

- [ ] **Step 2: Run** `cd src-tauri && cargo test --test suite seeder_tools::` — Expected: compile errors.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --test suite seeder_tools::`, then `cargo test --test suite mcp::` and `cargo test --test suite ai_bridge::` (existing tool-count / route-gating tests may need the three tools added to their expected lists — update the lists, never weaken a check). Expected: PASS.
- [ ] **Step 5: Commit** — `feat(v2): assistant tools for performance cycle clean-up`

---

### Task 6: Scripts that opt in — field, placeholders, save gate, runner

**Files:**
- Modify: `src-tauri/src/autorun/mod.rs` (`CaseScript.cleanup`), `src-tauri/src/autorun/replay.rs` (`run_case_in` / `run_case_reusing_db`), the save gate used for fixtures (`check_saved` / `nav::check_project_rules`), the placeholder fill used for `{{setup.*}}` / `{{fixture.*}}`, `src-tauri/src/mcp.rs` (`save_autorun_script` schema takes `cleanup`; components refuse it), the healer's failure analysis (a clean-up journal line is never a defect)
- Modify: `src/screens/AutoRun/` script editor (read-only note "Cleans up performance cycles" above the steps when `cleanup` is non-empty, with a Remove button that clears it through the existing save command)
- Test: `src-tauri/tests/suite/seeder_runner.rs`, `tests/screens/AutoRun/<editor test file>`

**Interfaces:**
- Consumes: Tasks 3–5 (`names::new_tag` via `Trace::issue`, `session::open_api`, `cleanup::clean_up_tag`).
- Produces:
  - `#[derive(…, specta::Type)] #[serde(rename_all = "snake_case")] pub enum CleanupKind { PmsCycles }` and on `CaseScript`: `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub cleanup: Vec<CleanupKind>`.
  - Placeholders `{{run.tag}}` and `{{seeder.cycle_prefix}}`, filled into the run's copy only.
  - Runner, for a script with `PmsCycles`: right after the sign-in block and before `MODULE_STEP`, if nothing set `skip`: `ready` + `open_api` + `health`, then `trace.issue(Owner::CaseRun { run, case_id })`. Any failure → the case is Blocked with "This case cleans up its performance cycles through the PMS seeder, and " + the sentence lowercased at its first letter (e.g. "…, and the PMS seeder is not switched on for this site."); locked → "This case needs a module that is not available on this machine." Then the steps run on the filled copy. At the end of `run_case_reusing_db`, **before** `close_other_tabs` and before the caller may keep or close the browser: if a tag was issued, `clean_up_tag` and save; one journal line per deletion ("Deleted cycle <name> (<rows> rows)") and per leftover ("Could not delete cycle <name>: <reason>"). The verdict is never changed by clean-up.
  - Replay to a step that stops and leaves its discovery browser open: the tag is issued as `Owner::Session { slot }` for that slot instead of `CaseRun`, and `finish_case` is skipped, so Task 5's discovery-end clean-up deletes the cycles when that browser is reset or closed. A replay that runs to the end cleans up like a case.
  - Save gate sentences: module off → off sentence; placeholder without opt-in → "{{run.tag}} and {{seeder.cycle_prefix}} work only in a script with cleanup pms_cycles."; opt-in without `{{run.tag}}` → "A script with cleanup pms_cycles must use {{run.tag}} in the cycle's name."

- [ ] **Step 1: Write the failing tests** (`suite/seeder_runner.rs`, using the replay test harness's fake `Driver` and a wiremock seeder)

```rust
#[test] fn plain_script_serialises_exactly_as_before() { /* a CaseScript JSON fixture without cleanup → round-trips byte-identical; no "cleanup" key */ }
#[tokio::test] async fn plain_script_makes_no_seeder_call() { /* wiremock 0 requests */ }
#[tokio::test] async fn opted_in_case_fills_tag_and_prefix_and_cleans_up_after_pass() { /* step value "{{seeder.cycle_prefix}}TCM X {{run.tag}}" typed as "QA-AUTO TCM X <tag>"; after the case the delete POST for the matching cycle was received */ }
#[tokio::test] async fn cleans_up_after_failed_and_cancelled_cases() {}
#[tokio::test] async fn cancelled_before_sign_in_issues_no_tag_and_calls_nothing() {}
#[tokio::test] async fn seeder_off_blocks_before_any_step() { /* health 404 → Blocked, reason ends "the PMS seeder is not switched on for this site.", no step ran */ }
#[tokio::test] async fn cleanup_failure_keeps_the_verdict() { /* list 500 → case still Passed; journal has "Could not delete"; trace tag still open */ }
#[tokio::test] async fn two_runs_get_different_tags() {}
#[tokio::test] async fn stop_at_step_replay_leaves_cleanup_to_the_slot() { /* no delete POST when the replay returns; the tag is open as Owner::Session { slot } */ }
#[test] fn save_gate_refusals() { /* placeholder without opt-in; opt-in without run.tag; module off */ }
#[test] fn components_refuse_cleanup() {}
```

Editor (vitest): the note renders only when `cleanup` is non-empty; Remove calls the save command with `cleanup: []`.

- [ ] **Step 2: Run** `cd src-tauri && cargo test --test suite seeder_runner::` — Expected: compile errors.
- [ ] **Step 3: Implement.** Keep the new runner code in one helper in `seeder/case.rs` (`pub async fn prepare_case<D: Driver>(…) -> Result<Option<CaseCleanup>, String>` and `pub async fn finish_case<D: Driver>(d, cleanup: CaseCleanup) -> Vec<String /*journal lines*/>`), so `replay.rs` gains two calls and no logic.
- [ ] **Step 4: Run** `cargo test --test suite seeder_runner::`, then `cargo test --test suite replay::` and `cargo test --test bindings`, then `npx vitest run tests/screens/AutoRun` and `npx tsc --noEmit`. Expected: PASS.
- [ ] **Step 5: Commit** — `feat(v2): Auto Test scripts can clean up the cycles they make`

---

### Task 7: Seeder card and Leftovers panel

**Files:**
- Create: `src/components/environments/SeederCard.tsx`, `src/components/environments/SeederLeftovers.tsx`
- Modify: `src/components/EnvironmentsDialog.tsx` (render the card only when `modules.has("seeder")`), `src-tauri/src/commands/seeder.rs` (new) + registration
- Test: `tests/components/environments/SeederCard.test.tsx`, `src-tauri/tests/suite/seeder_commands.rs`

**Interfaces:**
- Consumes: Tasks 2–5.
- Produces commands (each first checks `modules::require(Module::Seeder, modules::on(Module::Seeder))`):
  - `seeder_test_connection(env_id) -> Result<SeederStatus, String>`; `SeederStatus { up: bool, prefix: String, version: String, message: String }`. Uses a discovery browser signed in to that environment; none → `Err("Sign in to this environment in Auto Test first.")`.
  - `seeder_trace(env_id) -> Result<SeederTraceView, String>`: open tags not cleaned up, leftovers, last 50 deletions (no bodies, no key).
  - `seeder_find_leftovers(env_id) -> Result<Vec<CycleSummary>, String>`: live cycles whose tag is in the trace and closed or open-from-a-previous-start.
  - `seeder_delete_cycle(env_id, cycle_id, dry_run) -> Result<DeleteReport, String>` via `delete_one`, recording `Owner::Person`.
- UI:
  - Card "Seeder": PMS seeder address field (placeholder shows the derived default), key field with Set / Replace / Remove like the default password, **Test connection** (disabled with the sign-in sentence when the command says so), result line.
  - Leftovers panel: lists from `seeder_trace`; **Find leftovers**; each row **Delete** → runs `dry_run: true`, then a confirm dialog "Permanently delete <name>? This removes <total_rows> rows and can't be undone." with buttons "Delete" and "Cancel" → real delete.

- [ ] **Step 1: Write the failing tests**

Rust (`seeder_commands.rs`): every command refuses with `NOT_AVAILABLE` while locked and the off sentence while unlocked-but-off; `SeederTraceView` serialised contains no `key`, `cookie` or `http`.
Vitest: card absent when `modules` lacks `"seeder"`; key field never pre-filled; Delete runs the dry run and shows the row count before deleting; confirm text contains "can't be undone"; no button label ends in `…`.

- [ ] **Step 2: Run** `cd src-tauri && cargo test --test suite seeder_commands::`, then `npx vitest run tests/components/environments` — Expected: fail.
- [ ] **Step 3: Implement**; regenerate bindings (`cargo test --test bindings`).
- [ ] **Step 4: Run** the two, then `npx vitest run tests/ui-consistency.test.ts` and `npx tsc --noEmit`. Expected: PASS.
- [ ] **Step 5: Commit** — `feat(v2): Seeder card and leftovers on each environment`

---

### Task 8: Backlog and full gates

**Files:**
- Modify: `docs/backlog.html` (one entry: built, with the hand checks from the spec's "Hand checks owed" list, worded without naming the unlock)

- [ ] **Step 1:** Add the backlog entry.
- [ ] **Step 2:** Run, one at a time: `npx tsc --noEmit`, `npm test`, `npm run build`, `cd src-tauri && cargo test --tests`, `cargo test --test bindings` and confirm `git status` shows `src/bindings.ts` unchanged after it. Expected: all green (one `tests/App.test.tsx` flake that passes on re-run is the known one).
- [ ] **Step 3: Commit** — `docs(v2): backlog entry for performance cycle clean-up`
