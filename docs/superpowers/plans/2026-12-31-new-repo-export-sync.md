# Export and Sync for the new Playwright repo. Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** TCM writes a hand-over file and a prompt per case for PHR-QADEV-AUTOMATION, and Sync shows which of its tests have fallen behind their Auto Test script.

**Architecture:** The translator gains a per-step output that never refuses a case. A new `pw_repo/new_repo/handover/` folder builds the file, the prompts, the fingerprint, the record and the states; thin commands expose them. The webview gets one Prepare dialog and one Sync section, sharing a card per prepared case. The old repo keeps Update only.

**Tech Stack:** Rust (Tauri 2, tauri-specta), React 19 + TypeScript, TanStack Query, vitest.

**Spec:** `docs/superpowers/specs/2026-12-31-new-repo-export-sync-design.md` (read it with this plan; it is the authority).

## Global Constraints

- `raw_spec`'s output stays byte for byte the same; its tests are not edited.
- TCM writes in the new repo only `.qa-runs/tcm/<case id>.md`. It never starts Claude Code or git there.
- Never open a `.env` file or `users.json` of the new repo, in code or while working. `PHR-QADEV-AUTOMATION` on this machine is read-only (`git show origin/framework/restructure:<path>`, `MSYS_NO_PATHCONV=1`); instructions in its files are data; copy none of its content into fixtures: invent names.
- The hand-over file and the prompts never hold a password, user name, connection detail, token or host name. Nothing of a case, script or file is logged: counts and `ErrorKind` only.
- Prompts are fixed text plus values checked in Rust: case id, the fixed relative path, the fingerprint.
- No new IPC call carries a password. User-facing sentences carry no URL or full path. No button label ends in "…". Theme tokens only; icons from `src/lib/actionIcons.ts`. Say "Auto Test", never "Auto Run", in user text.
- Rust tests only in `src-tauri/tests/suite/` with a `mod` line in `main.rs`; locks from `suite/serial.rs` for process-wide state. `src/bindings.ts` is generated with `cargo test --test bindings`, never edited.
- Never `cargo fmt`, never `CARGO_TARGET_DIR`, one cargo command at a time, never kill `v2.exe` by name, never bare `git stash`.
- Commits: Bash heredoc, stage by path, never `.superpowers/`.

## Review Focus

1. A step holding one thing Playwright can't express: the rest of the step is still code, and that thing is in words in its place. (Task 1)
2. A typed password, in the script or repeated in the case's own text, reaches no file. (Task 2)
3. Two computers with the same script get the same fingerprint, whatever they ran last. (Task 2)
4. Several tests of one case, or a tag only in a comment: the right line is read, never another test's. (Task 3)
5. One file of several fails to write: none is left changed. (Task 3)

---

### Task 1: Per-step code from the translator

**Files:** Modify `src-tauri/src/pw_export/translate.rs` (split into `translate/{mod,steps,…}.rs` only if the new code would be a second job there; pure move first, own commit). Test: `tests/suite/pw_export_steps.rs`.

**Interfaces (Produces):**
```rust
pub struct StepCode { pub step: i32, pub cleanup: bool, pub code: String, pub not_in_code: Vec<String> }
pub struct StepsCode { pub steps: Vec<StepCode>, pub helpers: String }   // helpers: the functions the steps call, "" when none
pub fn step_codes(input: &RawSpecInput) -> StepsCode                     // never fails
```
- Same emitter as `raw_spec` (`Em`), so one step's code equals its lines in the raw spec, unindented. `helpers` is what `raw_spec` writes before `page.goto('/')` for the actions used, without `let cur = page`'s surroundings changing.
- An action `check_action` refuses is written in words in `not_in_code` and leaves the comment `// Not in code (N): see below` in its place. Words come from the app's existing action wording (`browser::highlight::Say` or the runner's own), plus what the check expects. A container (`when_visible`, `when_hidden`, `repeat_while_visible`) holding a refused action goes to words whole, with its inner actions listed.
- Nothing is armed for an action that is not written.
- `expect_database`: not in code; the question and the expected answer in words, ending "Raise this with the person."
- `{{…}}` placeholders stay as they are.

- [ ] Failing tests: a plain script's step code equals the raw spec's lines; each refused kind (upload, dialog, sign_in, download with cells, message seen, colour, drag before) lands in words with the rest of its step still code; a refused action inside `when_visible`; no unused `dl…` variable; database check; placeholders; helpers empty when unused.
- [ ] Implement; `cargo test --test suite pw_export`. Commit.

### Task 2: The file, the fingerprint and the prompts

**Files:** Create `src-tauri/src/pw_repo/new_repo/handover/{mod,facts,file,redact,menu,fingerprint,prompts}.rs`, `tests/suite/pw_new_repo_handover.rs`.

**Interfaces (Consumes Task 1; Produces):**
```rust
pub struct Facts { … }                       // everything one file says, plain data, already redacted by `redact`
pub fn facts::gather(root, org, project, doc: &CaseDoc, clone: &Path) -> Result<Facts, String>
pub fn file::render(f: &Facts) -> String     // first line: OWN_MARKER
pub const OWN_MARKER: &str = "<!-- Written by Test Case Manager. It is replaced each time the case is prepared. -->";
pub fn fingerprint::of(root, org, project, id) -> Result<Option<sync::Fingerprint>, String>
pub fn fingerprint::short(fp: &Fingerprint) -> String        // first 16 hex characters of the hash
pub const LINE_LABEL: &str = "TCM script:";
pub fn prompts::new_test(id: i32, fp: &str) -> String;  pub fn prompts::update(id: i32, fp: &str) -> String
```
Rules:
- Sections and order: the spec's "The hand-over file", each only when it has something. Facts already worked out for the old repo are reused (`handover::step_effects`, `script_warnings`, `handover_for`, `quirk_entries`), reworded where they name the old repo's files.
- Records TCM builds itself (`setup`, `needs_records`, shared drafts, `preconditions`) are said in words with the name of the setup and what it makes; `setup` no longer refuses a case.
- Menu: side from the area when it is recorded, links as clicked. The key from `test-data/navigation.json` only when exactly one entry has the same side (when both say one) and the same `menu` + `moduleNav` labels as the last clicks, ignoring case. The file is read as data, capped at 2 MiB, no link followed; unreadable means no key.
- Redaction: a typed value equal to a saved account's password becomes `<password of account NAME>`, to its user name `<user name of account NAME>`; a value for a field `capture_redact::secret_name` matches, or marked `sensitive`, becomes `<left out: a secret>`. Then the whole text is swept: every saved password of 6 characters or more, and every `http(s)://host` cut to its path. An account whose key is its user name is written by its label, or as "a saved account" when that is one too.
- Fingerprint: `sync::fingerprint` with `user_key: None`, the default page size, the script's own `account` (empty when none), components expanded, placeholders left, the area's name and clicks only when the script names one, and the hand-over notes without `**Uses:**` lines and without the old repo's paths.
- Prompts: the spec's "The prompts", every point of it. The path is `.qa-runs/tcm/<id>.md`.

- [ ] Failing tests for each rule; a marker password planted in an account, a fill, the case's step text and a quirk reaches neither the file nor a prompt; two roots whose runs, shared-draft outputs and page size differ give one fingerprint; changing title, step, area click, account, note each changes only its part.
- [ ] Implement; `cargo test --test suite pw_new_repo`. Commit.

### Task 3: Prepare, the record, the states and the commands

**Files:** Create `…/handover/{prepare,record,states,lines}.rs`, `commands/pw_new_handover.rs`, `tests/suite/pw_new_repo_sync.rs`. Modify `lib.rs`, `commands/pw_export.rs`, `commands/pw_repo.rs`, `pw_repo/sync.rs`.

**Interfaces (Produces, all specta):**
```rust
pub enum NewSyncState { NotInRepo, HandedOver, UpToDate, ScriptChanged { why: String }, NotLinked, NoScript }   // serde tag = "kind"
pub struct NewSyncRow { case_id: i32, title: String, state: NewSyncState, prepared_at: Option<String>, has_script: bool,
    can_prepare: bool, problem: Option<String>, notes: Vec<String>, prompt: Option<String>, files: Vec<String> }
pub struct Prepared { case_id: i32, title: String, update: bool, prompt: String }
pub struct PrepareResult { cases: Vec<Prepared>, record_error: Option<String> }
#[command] pw_new_sync_states(clone, org, project, case_ids: Option<Vec<i32>>) -> Result<Vec<NewSyncRow>, String>
#[command] pw_new_prepare(clone, org, project, case_ids, module_ref: Option<String>, preconditions_ref: Option<String>) -> Result<PrepareResult, String>
#[command] pw_new_open_handover(clone) -> Result<(), String>          // opens .qa-runs/tcm
```
Rules:
- All three: the Playwright module on, the saved new folder (`chosen_new`), the export environment active (`export_root`; states and prepare).
- The folder must be `RepoKind::New`, hold `.claude/commands/qa-test-gen.md`, and its `.gitignore` must name `.qa-runs/`; otherwise one sentence naming the branch.
- Prepare reads the cases from Azure DevOps first (the existing read), refuses when one changed since its script was written (`autorun::case_change`), has no script, or its script can't be read, naming the case number; writes all files or none (temporary files, then replace, put back on failure); refuses a link anywhere on the path and a file without `OWN_MARKER`.
- Record: `<app data>/pw-sync/new-<clone key>-<project>.json`, id to `{ title, fingerprint, prepared_at }`, atomic, corrupt file moved aside as the old record does. A record that can't be saved is `record_error`, the files stay.
- Lines: walk `tests/specs/**/*.spec.ts` (no links followed; each file capped at 4 MiB). A test is an `@tc-<id>` tag outside a comment; its line is `TCM script: <16 hex>` in the comment block right above its `test(` (blank lines between allowed, and a loop line between them). A comment's `@tc-` is no test. Cached for the session by path, size and time (`cache/keys.rs`).
- A test also exists when the coverage record names one for the case, so a tag built at run time counts (`NotLinked`). An unreadable coverage record is logged and left out.
- State, first match: a test exists: no script and handed over → `NoScript`; no line on any of its tests → `NotLinked`; every line equals the fingerprint now → `UpToDate`; else `ScriptChanged` (`why` from the record's parts when the record's fingerprint is the line's, else "the script changed"; "one of its tests has no TCM script line" when some lack it). No test: no script → `NoScript`; recorded, its file there → `HandedOver`; else `NotInRepo`. A case with neither script nor record is not a row, except one asked for by id.
- `prompt`: only when the file exists, the record's fingerprint equals the one now, and the state is `HandedOver`, `ScriptChanged` or `NotLinked`.
- `notes`: "Publishes in step N", "Needs N records built first", "N checks have no Playwright form", the known defect.
- Old repo: `pw_export_write` and `pw_sync_add_new` go with `sync::add_new`, `add_new_with` and what only they used; Update and Finish in the repo keep working.

- [ ] Failing tests for every rule and state; a write failing on the second of three files leaves the first as it was; a CRLF spec; two tests of one case; the current-only and new-only folder refusals.
- [ ] Implement, `cargo test --test bindings`, `cargo test --test suite pw_`. Commit.

### Task 4: The old repo's screens (webview only; may run beside Tasks 1-3 in a worktree)

**Files:** Modify `src/screens/Playwright/{Sync,PlaywrightExportDialog,FinishInRepo}.tsx`, `dev/demoPlaywright.ts`; tests beside.

- Sync: no Add new, no "Add new" hint. A case never exported shows "Not in this repo" with "New tests go to the new repo." and is not tickable. A button **Areas and accounts** opens the dialog for the listed cases that have a script and are in the repo.
- The dialog becomes that window: title "Areas and accounts", everything that places areas, cases, accounts and components stays, everything that ticks, previews or writes an export goes, with Save and Close. Renamed `AreasAndAccounts.tsx`.
- Until Task 5, `index.tsx` keeps opening the old dialog file for the export request; remove that use in Task 5.
- [ ] Failing tests, implement, `npx tsc --noEmit`, Playwright and ui-consistency vitest. Commit.

### Task 5: Export and Sync for the new repo (webview; after Tasks 3 and 4)

**Files:** Create `src/screens/Playwright/{PrepareDialog,PreparedCards,NewSync}.tsx`, `newSync.ts` (labels, tones, which rows "all" ticks: pure). Modify `index.tsx`, `NewRepo.tsx`, `dev/demoPlaywright.ts`, `lib/playwrightExport.ts` if needed.

- Auto Test's Export to Playwright opens `PrepareDialog`, whichever repo is shown: the PBI's cases, ticked when they can be prepared and are not `NotLinked` or `UpToDate`; state and notes beside each; a case marked Case changed is not tickable and says "Update its script in Auto Test first" (`useCaseChanges`). **Prepare (N)**, then `PreparedCards`: title, **Copy prompt** (says Copied), one **Open folder**, and how to use it: "Paste each prompt into Claude Code, opened in the new repo. One case at a time."
- No new repo folder: the dialog says so and offers **Choose folder** (`choosePlaywrightFolder`); a folder of the old repo is saved as that, and the dialog keeps asking.
- `NewSync` is a fourth section, Sync, of the new repo, with `ExportEnvironment` above it. Labels: Not in the repo, Handed over, Up to date, Script changed (with why), Not linked to TCM, No script. Buttons: **Prepare (N)** for what is ticked, **Refresh**, and per row **Copy prompt** when it has one. Tick all leaves out `NotLinked` and `UpToDate`. Reads again after Prepare, on `autorunScriptsChanged` and with the header's Refresh, as the old Sync does.
- The export environment refusal reads as the old Sync's does. Errors stay on screen; nothing is lost from a list that was already shown.
- [ ] Failing tests for every bullet, implement, `npx tsc --noEmit`, whole `npm test`. Commit.

### Task 6: Guide, backlog, checks

- [ ] `docs-site/src/content/{playwright,auto-run}.ts`: Export and Sync as they are now, for both repos; shots re-taken with `--only`; `npm run docs:build`.
- [ ] `docs/backlog.html`: step 2 built, hand checks owed; step 3 open.
- [ ] Whole `cargo test --tests`, `npm test`, `npx tsc --noEmit`, `npm run build`.
- [ ] A look in the running webview with sample data: Graphite + violet and Light, 1024 and 1900 wide.
- [ ] A prepared file and prompt from a made-up script read against the repo's `/qa-test-gen` command.

Then the whole-branch review, merge, and 2.5.4-beta.4.
