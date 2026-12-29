# Build missing data before a case runs: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development, task by task. Steps use checkbox syntax.

**Goal:** a case whose declared data is missing has it built before it signs in, instead of ending Blocked.

**Architecture:** the look that runs today (`needs_records`) keeps what it finds and says exactly which record is missing. A new module, `autorun/needs_build.rs`, builds a missing one in a browser of its own by running the saved setup's actions through the same sign-in and step runner a case uses. `setup.rs` gains a third placeholder, `{{record.<setup>.<id|name>}}`, and builds a shared fixture that never ran. All three starts (unattended, watched, replay to a step) call the same function.

**Tech stack:** Rust (tokio, serde, specta), React 19 + TypeScript.

**Spec:** `docs/superpowers/specs/2026-12-29-build-missing-data-design.md`

## Global constraints
- Work on `feat/build-missing-data` in the main checkout. One build or test command at a time. Never set `CARGO_TARGET_DIR`. Never run `cargo fmt`. Keep each file's line endings.
- Rust tests only under `src-tauri/tests/suite/`, with a `mod` line in `suite/main.rs`; locks from `suite/serial.rs`.
- `src/bindings.ts` is generated: `cargo test --test bindings`.
- Test environments only (`Environment::test_environment`). Only names that start with the environment's `test_prefix`.
- Only `DbOutcome::NotFound` starts a build. `CouldNotRun`, `ReadingOff` and `Missing` never do.
- One build per setup, and one per shared fixture, per run. A failed one is not tried again; every case needing it is Blocked, never Failed.
- No sentence, log line or test-made entry carries SQL, a server name, a URL, a login, a password or a step's values. Account keys and setup names may be shown.
- Never add an IPC call that carries a password. No DELETE and no PUT anywhere.
- Commits: `git commit -F - <<'EOF'`, ending `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`.
- Comments and commits say "the gate" for the module gate; never name the Settings unlock.

## Decisions the spec leaves open
- **What "a run that must not save" is:** a script marked `no_save`, and a replay in a browser a no-save discovery is guarding. Neither builds anything. The script's own `setup` still runs for a `no_save` script, as today.
- **The find rule asked again decides.** Finding the record makes the build good even when the save's answer held no id; still nothing there makes it Blocked.
- **Always a browser of its own.** A browser kept from the case before is closed first, so its account lease is free.
- **Database Access off and a step uses `{{record...}}`:** Blocked, because there is no value to put in. Without a placeholder the case goes on with today's notice.
- **"Built before the run" is its own field,** not `notice`: the badge for a notice reads "Not checked".

## Review focus
- A setup whose actions fail halfway: what it already saved is on the Clean up list. (Task 2)
- Stop pressed while a build waits for its account or runs its actions: the case is not run and the browser is closed. (Task 2)
- A setup name with spaces or a dot (`Rating scale v1.2`) in a placeholder. (Task 1)
- A retried case (transient, or run again in a fresh browser) gets the record's values and builds nothing twice. (Task 4)
- A record built for case 1 that case 1's steps removed: case 2 is Blocked with a sentence saying so, and nothing is built twice. (Task 2)

---

### Task 1: the record placeholder and the setup's account

**Files:** modify `autorun/setup.rs`, `autorun/seen_match.rs`, `autorun/setups.rs`, `autorun/needs_records.rs`, `pw_export/export.rs`; tests in `suite/autorun_setup.rs`, `suite/autorun_needs_records.rs`, `suite/autorun_setups.rs`, and the export's suite file.

**Produces:**
- `needs_records::RecordValues { values: BTreeMap<String, FoundRecord> }`, keyed by `nav::module_key(setup name)`; `insert(&mut self, setup: &str, FoundRecord)`, `get(&self, setup: &str) -> Option<&FoundRecord>`; `Default`, `Clone`, `Debug`, `PartialEq`.
- `setup::Ref::Record { setup, field }`, parsed from `record.<setup>.<field>` by splitting at the LAST dot; `field` is `id` or `name`.
- `setup::resolve(script, fixtures, setup_outputs, records: &RecordValues)`.
- `SavedSetup.account: Option<String>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`), set in `setups::build` from the session's `account`, listed as `account` by `list_answer`.

- [ ] Failing tests:
  - `{{record.Rating scale v1.2.id}}` and `.name` are filled from a `RecordValues` holding that setup, matching the name the way `find_setup` does (case and spacing).
  - The record's value inside a `Target` name, a css attribute, a `fill` value and an `expect_database` SQL (as a bound literal).
  - `check_saved` refuses: a setup not in `needs_records` with `{{record.X.id}}: add X to needs_records, so the run looks for its record`; a field other than id/name with `{{record.X.colour}}: a record gives id or name`.
  - A placeholder left with no value is Blocked with `the record of setup "X" gave no id - check its find rule`.
  - `is_data_placeholder("record.X.id")` is true, so the seen check treats it as `fixture.` and `setup.` are treated.
  - A setups file without `account` loads; a new save writes it; re-saving replaces it.
  - The Playwright export refuses a script with a record placeholder: `a step uses the record of setup "X", which only an Auto Test run can look for`.
- [ ] Run them, see them fail. Implement. Run `cargo test --test suite autorun_setup` (it also covers `autorun_setups`), `autorun_needs_records`, the export module.
- [ ] Commit `feat(auto test): steps can use the record a saved setup finds`.

### Task 2: build one missing record

**Files:** create `autorun/needs_build.rs` (`pub mod` in `autorun/mod.rs`), `tests/suite/autorun_needs_build.rs`; modify `autorun/needs_records.rs`, `autorun/setup_run.rs` (visibility only: `values_for`, `ids_of_built`, `recheck_actions`, `filled` as `pub(crate)`), `autorun/cleanup.rs`, `api_templates/fixture_store.rs`, `browser/cdp.rs`.

**Produces:**
- `Driver::start_capture(&mut self)`, default nothing; `Cdp`'s calls `capture_requests`.
- `cleanup::SETUP_MADE: &str = "saved-setup"`, reserved as a fixture id beside `RESERVED_ID`.
- `needs_records::Need { Found(FoundRecord), NotThere, Stop(NeedsOutcome) }` and `look(rows, needed: &NeededRecord, setups, prefix) -> Need`, the one place a find rule is asked; `check_needed` uses it and keeps its behaviour and sentences.
- In `needs_build`:

```rust
pub enum MayBuild { Yes, No(&'static str) }
pub const NOT_A_TEST_ENVIRONMENT: &str = "it is built only on an environment marked as a test environment";
pub const MUST_NOT_SAVE: &str = "this case must not save, so nothing was built";
/// Given the account key just before it signs in: the watched browser lets go of it.
pub trait MakeWay { fn make_way(&mut self, key: String) -> impl Future<Output = ()>; }
pub struct Ready { pub check: PreconditionCheck, pub records: RecordValues }
pub async fn ready_case<B: Browsers, D: StageDb, W: MakeWay>(
    browsers: &mut B, kept: Option<&mut Option<KeptBrowser<B::D>>>, db: &PreconditionDb<D>,
    root: &Path, org: &str, project: &str, script: &CaseScript, run_account: Option<&str>,
    may: MayBuild, memory: &RunMemory, timing: &Timing, cancel: &AtomicBool, way: &mut W,
) -> Ready
```

- `MakeWay` has a blanket impl for `FnMut(String) -> Fut`.
- `PreconditionCheck.built: Vec<String>` (`#[serde(default, skip_serializing_if = "Vec::is_empty")]`): the setups built for THIS case, by name.
- `RunMemory` remembers, per setup key, `Built` or the Blocked sentence of a failed build (a `Mutex<BTreeMap<..>>`).

**How `ready_case` goes:** preconditions, as today; then each needed record in order. Found → kept in `records`. Not there → in this order: already built this run → Blocked `the case needs <why> (setup "X"), which this run built and which is no longer there`; already failed → that sentence again; `may` or the environment says no → today's sentence with the reason added; else build, then look again. Found now → `records`, `built`, remembered. A fixed `preconditions` value that is not met adds: `. A new record gets a new id, so this value cannot be built: give the script a setup`.

**How the build goes:**
1. `values_for` with nothing given. Problems → `the record could not be built: X needs a value for <input>`.
2. `recheck_actions`. The setup's area must still be recorded.
3. Account: the setup's, else `run_account`, else the script's. None → `the record could not be built: setup "X" has no account to sign in as`.
4. Close `kept`. `way.make_way(key)`. `Held::new(Holder::Case{..}, timing.lease_wait())` and `hold`, giving way to `cancel` as `run_case_in` does. `browsers.open()`, `start_capture()`.
5. `signin::prepare` and `sign_in_in_stoppable`.
6. One `StepScript` through `runner::run_step_in_run`: `return_to_area` first when the setup has an area (home, when it has none), then the expanded actions. `InRun.cancel` is set.
7. Whatever happened from step 6 on: read the capture, `ids_of_built`, and record every id found with `test_made::record` (`fixture: SETUP_MADE`, a fresh `store::new_run_id()`, the case's id, status present) BEFORE the browser closes.
8. Close the browser, drop the lease. Always, on every path.
9. `stamp_used`.

After a good build whose returned create was not in the capture, the id the find gave is recorded instead, when the found name starts with the prefix.

- [ ] Failing tests, on the scripted driver, fake `Browsers` and a fake `StageDb` that answers a list of results in turn:
  - found: no browser opened, `records` holds the id and name;
  - missing then found: one browser opened and closed, signed in as the setup's account, the test-made list has the record, `built == ["Rating scale"]`;
  - two needed records, second missing: only the second is built;
  - two cases, one `RunMemory`: the second only looks; if its look says missing, Blocked with the "no longer there" sentence and no second browser;
  - not a test environment, database silent, reading off, no database, `no_save`: no browser opened, today's sentences kept word for word at their start;
  - an action fails after the save: Blocked with `the record could not be built: ...`, the saved record is on the test-made list, the browser closed, the lease free, and the next case gets the same sentence with no browser;
  - still missing after a clean run: Blocked;
  - an old setup without an account uses the run's account, then the script's; none at all is Blocked;
  - an input with no value and no unique name is Blocked naming the input;
  - a stop while waiting for the lease and one between actions: browser closed, lease free, nothing remembered as failed;
  - an action outside the recipe's sites, put into the setups file by hand, is refused before a browser opens;
  - the test-made entry can be deleted by Clean up through the kind's delete template, as a fixture's can, and is not reachable through an explore session's undo.
- [ ] Run, fail, implement, run `cargo test --test suite needs_`, `autorun_setup`, `cleanup`, `fixture`.
- [ ] Commit `feat(auto test): build a missing record before the case that needs it`.

### Task 3: build a shared fixture that never ran

**Files:** modify `autorun/setup.rs`, `autorun/replay_to.rs`, `commands/autorun/setup.rs`; tests in `suite/autorun_setup.rs`.

**Consumes:** `MakeWay`, `RunMemory`, `MayBuild`, `RecordValues`.

**Produces:** `setup::CaseData<'a> { records: &'a RecordValues, memory: &'a RunMemory, may: MayBuild }` with `CaseData::none()` for callers with neither; every `prepare_case*` and `check_supervised` take `data: &CaseData<'_>` after `script`, and `before_run: H` becomes `way: &mut impl MakeWay`. `Prepared` gains `built: Vec<String>` (fixture names). `replay_to` passes a small struct holding its `d`, `account`, `lease`.

**How it goes:** between `fixture_values` and `leftover`, each fixture that is saved, has no outputs and is named by a step is run through the path a setup's fixture takes (claim, `ready_to_run`, the kept browser closed or used as today, `run_fixture_for`), then the values are read again. Allowed by the same `may` and environment rule. A failed one: `not_built(name)` followed by `, and building it failed: <why>`, remembered for the run. Not allowed: today's `not_built`. A fixture that is not saved stays today's sentence.

- [ ] Failing tests: never built → built once, two cases share it; a built one is never run again; fails → Blocked, second case Blocked with no browser; not a test environment and `no_save` → today's sentence, no browser; a shared fixture and the case's own setup in one script, in that order; the watched browser makes way for each account in turn.
- [ ] Implement, run `cargo test --test suite autorun_setup` and `autorun_replay`. Commit `feat(auto test): build a shared fixture the first time a case needs it`.

### Task 4: the three starts, the result and the report

**Files:** modify `autorun/replay.rs`, `autorun/replay_to.rs`, `commands/autorun/setup.rs`, `autorun/mod.rs`, `autorun/report.rs`, `cache/keys.rs`, `src/screens/AutoRun/{RunPane,RunReview,PastRuns}.tsx`; create `src/screens/AutoRun/BuiltBadge.tsx`; tests in `suite/autorun_replay.rs`, `suite/autorun_replay_to.rs`, `suite/autorun_report.rs` (or where the report is tested), `tests/screens/AutoRun/`.

**Produces:** `CaseRecord.built: Vec<String>` (default, skipped when empty): setups and shared fixtures built just before this case.

- Unattended: `ready_case` replaces `check_script_case_in`; its records go into every later `prepare_case*` of that case, the two retries included.
- Watched: `auto_run_check_preconditions` builds through the same function with `RealBrowsers` and `make_way_for_setup`; `setup::CANCEL` stops it. The records are kept for the steps beside the setup's outputs (`setup::remember` / `forget` cover both; a new session key in `cache/keys.rs`), so `resolve_step_in` fills them.
- Replay to a step: the same; `MayBuild::No(MUST_NOT_SAVE)` when `d.is_guarding_saves()` and `may_lift` is false. The remembered records are set as the setup's outputs are.
- All three: `MayBuild::No(MUST_NOT_SAVE)` for a `no_save` script.
- `BuiltBadge`: neutral tone, text `Built data`, title `Built before the run: A, B`. In the watched pane, a line `Built before the run: A, B` where the notice line is. The report: `<p><strong>Built before the run:</strong> A, B</p>`, escaped, beside the notice.
- The webview carries `built` into the case it saves, as it does `notice`.

- [ ] Failing tests: each start on found, missing-then-built, build failed; the steps received the id; a transient retry and a fresh-browser retry build nothing more and keep the values; a watched step after the start resolves `{{record...}}`; the report shows the line and escapes it; the badge and the pane's line show, and nothing shows for an empty list.
- [ ] Implement; `cargo test --test bindings`; the touched Rust modules; `npx tsc --noEmit`; the touched vitest files and `tests/ui-consistency.test.ts`.
- [ ] Commit `feat(auto test): say what was built before a case, in the run and the report`.

### Task 5: the assistant's rules, the guide, the release notes

**Files:** `autorun/guide/04_*.md` (Kept records), `05_*.md` (Records the script relies on), `08_*.md` if it describes setups, `roles/writer.md`, `roles/case-rewriter.md`, `mcp/catalogue.rs` (`save_autorun_script`, `save_setup`), `docs-site/` (the Auto Test data text), `src/lib/changelog.ts`, `docs/backlog.html`, version in `tauri.conf.json`, `Cargo.toml`, `Cargo.lock`.

Rules to state, once in the guide and pointed at elsewhere:
- data the case uses up (it edits, submits or deletes it) comes from the script's own `setup`;
- a record it only reads is declared in `needs_records`, and its steps use `{{record.<setup>.id}}` or `{{record.<setup>.name}}`, never a name typed in;
- the run looks first and builds only what is missing, on a test environment;
- every input of such a setup is `unique`, or a run cannot build it;
- a fixed `preconditions` value is the last choice: it cannot be built.

- [ ] Write them inside the existing size limits (the guide and role tests hold them). Bump to 2.5.3-beta.33. Rebuild the guide with `npm run docs:build` (205 files).
- [ ] `cargo test --test suite guide` and `mcp`, vitest for docs-site and changelog. Commit.

## Finish
Whole-branch review (Opus), one fix round, full Rust and frontend suites, merge `--no-ff`, release 2.5.3-beta.33.
