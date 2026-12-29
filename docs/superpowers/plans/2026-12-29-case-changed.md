# "Case changed" check Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development. Steps use checkbox (`- [ ]`) syntax.

**Goal:** Auto Test marks a script whose Azure DevOps test case was edited after the script was written, and lists the steps that differ.

> **Changed 2026-12-29 (owner):** hashes are stored, not case text. Where a task below says the stored "text", read the stored hashes. `WrittenFor { as_of, version, steps: Option<Vec<String>>, preconditions: Option<String> }` holds one hash per step and one for the prerequisites. `change` works on hashes and leaves `was` empty; `with_old_words` and the command `auto_run_case_old_words(organization, project, case, preconditions_ref, environment) -> Option<CaseChange>` read the case as of `as_of` and fill `was` where the hash matches. A part repair keeps the original `as_of`. The assistant's script and failures answers use the old words; `get_test_cases` names step numbers only. The screens show the list at once and add the old words when a card or the editor opens.

**Architecture:** Each `CaseScript` keeps hashes of the case it was written for (`written_for`). One pure Rust module compares it with the case as it reads now; the screen, the run and the assistant all use that module. Older scripts get their text once through Azure DevOps' `asOf`.

**Tech Stack:** Rust (Tauri 2, specta), React 19 + TypeScript, TanStack Query, vitest.

**Spec:** `docs/superpowers/specs/2026-12-29-case-changed-design.md` (approved 2026-12-29). Read both.

## Global Constraints

- Counts as a change: a step's action or expected result, a step added, removed or moved, a different shared step, the prerequisites. Never: title, tags, priority, state, area, formatting only, whitespace only, attachments. Letter case and punctuation DO count.
- A failed or missing Azure DevOps read means no claim and no badge. It never blocks a run and never changes a verdict or anything published.
- Azure DevOps: read only, GET, through `src-tauri/src/ado/`. No DELETE, no PUT.
- Case text never goes to the log. User-facing errors name no URL or path.
- The assistant gets no tool to say "still fits".
- `src/bindings.ts` is generated (`cargo test --test bindings`), never hand-edited.
- Rust tests live in `src-tauri/tests/suite/`, one module per file with a `mod` line in `suite/main.rs`. Never `#[cfg(test)]` in `src/`. Webview tests live in `tests/`.
- Never run `cargo fmt`. Never set `CARGO_TARGET_DIR`. One cargo command at a time.
- Theme tokens only; icons from `src/lib/actionIcons.ts`; no button label ends in dots. Never weaken `tests/ui-consistency.test.ts`.
- Exact words: badge `Case changed`; button `Script still fits`; list heading `The test case changed after this script was written`; feature name `Auto Test`.

## Review Focus

1. A step inserted at the top: the person sees one added step, not every step changed.
2. A project with no prerequisites field set: no "Prerequisites changed" on any case.
3. The environment switched while older text is being fetched: nothing is written into the other environment.
4. Two cases of 400 cannot be read as of their save: the other 398 still get their text.
5. The person presses Script still fits on a list read an hour ago, and the case changed again since: the newest edit is still flagged after the next refresh.

## Files

- Create `src-tauri/src/autorun/case_change.rs`: types, comparison, repair rule. Pure.
- Create `src-tauri/src/commands/autorun/case_change.rs`: the commands and the older-script fill.
- Create `src-tauri/tests/suite/case_change.rs`.
- Create `src/screens/AutoRun/CaseChanged.tsx`: badge, list, filter toggle, run badge.
- Create `tests/screens/AutoRun/CaseChanged.test.tsx`.

---

### Task 1: Comparison, storage, commands (Rust)

**Files:** the three Rust files above; modify `autorun/mod.rs`, `autorun/store.rs`, `autorun/replay_to.rs`, `autorun/env_copy.rs`, `ado/endpoints.rs`, `commands/autorun/scripts.rs`, `commands/autorun/import.rs`, `commands/autorun_replay.rs`, `lib.rs`, `src/bindings.ts` (generated).

**Produces:**

```rust
// autorun/case_change.rs
pub struct WrittenStep { pub action: String, pub expected: String, pub shared: Option<i32> } // plain text, whitespace collapsed
pub struct WrittenFor {
    /// When the script was written (iso_stamp form): what an older script's text is asked for.
    pub as_of: String,
    /// None: not read yet.
    pub steps: Option<Vec<WrittenStep>>,
    /// None: not known, so never compared.
    pub preconditions: Option<String>,
}
/// A case as the caller just read it. preconditions None: the project has no field set.
pub struct CaseNow { pub id: i32, pub steps: Vec<steps_xml::Step>, pub preconditions: Option<String> }
pub enum StepChangeKind { Changed, Added, Removed, Moved }
/// step: the number now, or the old number for Removed. was_step: the old number, for Moved.
pub struct StepChange { pub kind: StepChangeKind, pub step: i32, pub was_step: Option<i32>, pub was: Option<WrittenStep>, pub now: Option<WrittenStep> }
pub struct TextChange { pub was: String, pub now: String }
pub struct CaseChange { pub case_id: i32, pub steps: Vec<StepChange>, pub preconditions: Option<TextChange> }

impl CaseNow { pub fn from_case(case: &ado::TestCaseFull, has_preconditions: bool) -> CaseNow }
impl WrittenFor { pub fn of(case: &CaseNow, as_of: String) -> WrittenFor }
/// None when nothing differs or the text is not known.
pub fn change(written: &WrittenFor, now: &CaseNow) -> Option<CaseChange>;
/// Step numbers whose text at that number differs, by position.
pub fn stale_steps(written: &WrittenFor, now: &CaseNow) -> Vec<i32>;
/// The text after a repair that declared `steps` (and a precondition edit or not).
pub fn after_repair(written: &WrittenFor, now: &CaseNow, steps: &[i32], preconditions: bool, as_of: String) -> WrittenFor;
/// "step 2 changed: was ... / now ..." lines for the assistant.
pub fn lines(c: &CaseChange) -> Vec<String>;

// CaseScript: pub written_for: Option<WrittenFor>   (serde default, skipped when None)
// LocalRun:   pub changed_cases: Vec<i32>           (serde default, skipped when empty)
// ReplaySetUp: pub preconditions_ref: Option<String> (serde default)

// store.rs
/// Changes only written_for. fill: writes only while the text on disk is still unknown.
pub fn set_written_for(root: &Path, case_id: i32, written: WrittenFor, fill: bool) -> Result<bool, String>;

// ado/endpoints.rs
pub async fn get_test_case_as_of(&self, organization: &str, id: i32, as_of: &str, preconditions_ref: Option<&str>) -> Result<Option<TestCaseFull>, AdoError>;

// commands (registered; bindings regenerated)
auto_run_case_changes(organization, project, cases: Vec<CaseNow>, preconditions_ref: Option<String>, environment: String) -> Result<Vec<CaseChange>, String>
auto_run_case_still_fits(organization, project, case: CaseNow, environment: String) -> Result<(), String>
auto_run_changed_cases(organization, project, case_ids: Vec<i32>, preconditions_ref: Option<String>, environment: String) -> Result<Vec<i32>, String>
auto_run_save_script(..., script, case: Option<CaseNow>, environment)   // case: what the editor showed
```

**Rules the signatures do not fix:**

- Text: a step's words through `steps_xml::plain_texts`; prerequisites through the same Markdown-to-plain route; then whitespace collapsed. Keep letter case and punctuation.
- `change`: longest common run over (action, expected, shared). A text both dropped and inserted is `Moved`. Inside a gap, the remaining dropped and inserted steps pair in order as `Changed`; what is left is `Added` or `Removed`. A step that only got a new number is not listed. Ordered by step.
- `after_repair`, by position: a declared number takes the case's text now. A new trailing number is appended only when every number before it exists in the stored text. Old trailing numbers go only when they and all after them are declared. When `stale_steps` is empty afterwards the text equals the case now. Prerequisites take the new text only when `preconditions` is true.
- An unknown text stays unknown after a repair, keeping its `as_of`.
- `write_scripts_held` keeps the caller's `written_for`. When it is `None` and the script carries a `saved_at`, it writes `WrittenFor { as_of: that saved_at, steps: None, preconditions: None }`, so a moved or re-saved older script is asked for as of when it was written, not as of the move.
- `script_version`, `run_fingerprint`, `settings_fingerprint` and `env_copy::without_marks` leave `written_for` out. Environment copy and folder import carry it.
- Editor save: `case` given, `WrittenFor::of(case, now)`; not given, the stored script's. Destructure the field in `save_script_from_editor` like its neighbours. Keep that function's signature for its tests and add `save_script_from_editor_for(root, org, project, script, case: Option<&CaseNow>)`, which it calls with `None`.
- Import from a file: `written_for` in the file is kept; otherwise the `saved_at` rule applies.
- `auto_run_case_changes`: reads the scripts at the shown environment's root. Scripts with unknown text (and a `saved_at` or `as_of`) are asked for one by one, `READ_CONCURRENCY` at a time; one failure affects only its own case. Signed out: compares what is known. A script whose own `organization` is another one is skipped.
- `auto_run_changed_cases`: one batch read, given up after 10 seconds; any failure answers an empty list and logs without case text. `auto_run_replay` uses the same function and sets `run.changed_cases` before the first case.

- [ ] **Step 1: Write the failing tests** in `suite/case_change.rs`: 
  `an_edited_expected_result_is_one_changed_step`, `a_step_added_at_the_top_is_one_added_step`, `a_removed_step_keeps_its_old_number`, `a_moved_step_says_from_where`, `a_swapped_shared_step_counts`, `formatting_and_spacing_do_not_count` (bold, line break, double space), `letter_case_and_punctuation_count`, `title_tags_and_attachments_do_not_count`, `prerequisites_count_and_an_unset_field_never_does`, `unknown_text_makes_no_claim`,
  `stale_steps_after_an_insert_are_every_later_number`, `a_repair_of_every_changed_step_clears_it`, `a_repair_of_one_changed_step_leaves_the_other`, `a_repair_leaves_changed_prerequisites_unless_it_edited_them`, `trailing_steps_go_only_when_all_are_declared`,
  `an_older_script_reads_and_saves_with_every_other_field_the_same`, `a_re_saved_older_script_keeps_the_time_it_was_written`, `the_text_is_left_out_of_script_version_and_both_fingerprints`, `an_editor_save_takes_the_text_it_showed`, `an_editor_save_without_a_case_keeps_the_stored_text`, `a_folder_import_and_an_environment_copy_carry_the_text`, `fill_does_not_overwrite_known_text`, `a_write_after_an_environment_switch_is_refused`,
  and against the loopback Azure DevOps server used in `suite/ado.rs`: `an_older_script_is_asked_for_once_as_of_its_save` (request holds `asOf=`; the second call sends none), `one_unreadable_case_leaves_the_others_filled`, `a_failed_read_is_tried_again_next_time`, `changed_cases_answers_empty_when_the_read_fails`.
- [ ] **Step 2:** Run `cargo test --test suite case_change::`. Expected: does not compile yet.
- [ ] **Step 3:** Implement the above.
- [ ] **Step 4:** Run `cargo test --test suite case_change::`, `cargo test --test bindings`, then `cargo test --tests`. Expected: all pass.
- [ ] **Step 5:** `npx tsc --noEmit` will fail where `autoRunSaveScript`, `ReplaySetUp` or `LocalRun` changed shape; make only the smallest call-site edits (`null` for the new argument) and update affected test expectations. Run `npm test`.
- [ ] **Step 6:** Commit `feat(auto-test): notice when a script's test case changed`.

### Task 2: The assistant (Rust)

**Files:** modify `ai_bridge/autorun_save.rs`, `ai_bridge/autorun_scripts.rs`, `ai_bridge/autorun_review.rs`, `ai_bridge/case_reads.rs`, their routes, `autorun/roles/healer.md`, `autorun/roles/auditor.md`, `autorun/guide/10_repairing_failed_scripts.md`, the tool descriptions if they list what an answer holds; test `suite/case_change_bridge.rs`.

**Consumes:** everything Task 1 produces. **Runs beside Task 3.**

- [ ] **Step 1: Failing tests:** `a_new_script_is_stored_with_its_case_text`, `text_sent_in_a_save_is_ignored`, `a_repair_that_leaves_changed_steps_names_them` (answer line: `case 7: the test case changed after this script was written; still to update: step 2, step 5`), `a_repair_of_every_changed_step_says_nothing_left`, `a_dry_run_stores_nothing`, `reading_a_script_leaves_the_text_out_and_adds_case_changed`, `failures_list_the_changed_steps_of_a_failed_case`, `get_test_cases_marks_a_changed_scripted_case`, `signed_out_reads_answer_as_before`.
- [ ] **Step 2:** Implement. In the save, a new script gets `WrittenFor::of`; a repair gets `after_repair` from its declared `steps` and `precondition`. Prerequisites are known only when `ctx.preconditions_ref` is set. `get_autorun_script` keeps its JSON shape, drops `written_for`, and adds `case_changed` (the `lines`) only when there is a change. `get_autorun_failures` adds one section for failed or blocked cases, before the divergences. `get_test_cases` adds `script_case_changed` to a changed case's record, never in titles-only mode. Reads made for this are bounded to 10 seconds and fail silently into "no claim".
- [ ] **Step 3:** Guides, one rule each. Healer: when the failing step is one the answer lists as changed, update the script to the case as it reads now and declare that step; it is not a suspected application defect. Auditor: check the cases marked changed first. Guide section: what `case_changed` means and that a repair clears a changed step by declaring it. Keep within the size limits the guide tests enforce.
- [ ] **Step 4:** Run `cargo test --test suite case_change`, `cargo test --test suite autorun_guide::`, then `cargo test --tests`. Commit `feat(ai): tell the assistant which steps of a case changed`.

### Task 3: The screens (webview only)

**Files:** create `CaseChanged.tsx` and its test; modify `src/screens/AutoRun/{index,CaseCard,ScriptEditor,RunPane,RunReview,PastRuns}.tsx`, `src/lib/backgroundRun.ts`, `src/lib/environments.ts` and wherever an assistant's save refreshes `["autorun-script", …]`, `src/lib/actionIcons.ts` only if no existing icon fits.

**Consumes:** Task 1's commands and types from `src/bindings.ts`.

- [ ] **Step 1: Failing tests:** `shows_the_badge_and_the_changed_steps`, `added_removed_moved_and_prerequisites_read_plainly`, `script_still_fits_clears_the_badge` (sends the case as shown), `the_filter_shows_only_changed_cases_and_only_when_there_are_any`, `no_badge_when_the_check_fails`, `the_editor_lists_the_changes_and_sends_the_shown_case_on_save`, `a_supervised_run_keeps_which_cases_had_changed`, `review_and_past_runs_show_the_badge`, `an_environment_switch_drops_the_old_answer`, `basic_mode_shows_the_badge_without_the_button`.
- [ ] **Step 2:** Implement.
  - Query key `["autorun-case-changes", org, project, scope key, cases.dataUpdatedAt]`, on once the cases and scripts have been read; its key joins the per-environment list in `environments.ts` and is refreshed wherever scripts are.
  - `CaseNow` from a loaded case: `{ id, steps, preconditions: prefs.preconditionsRef ? c.preconditions : null }`.
  - Badge: same shape as `SuspectedDefectBadge`, warning tone, on the row when closed. Open card: heading, one line per change (`Step 2 expected`, `was`, `now`; `Step 5 added`; `Step 3 removed`; `Step 4 moved from 2`; `Prerequisites changed`), only the half of a step that differs, then `Script still fits`.
  - A shared step shows through `SharedStepLabel`.
  - The editor shows the same list above the script, without the button.
  - A supervised run calls `autoRunChangedCases` when it starts, without waiting for it, and writes `changed_cases` on the saved run. An unattended run sends `preconditions_ref` in its set-up.
- [ ] **Step 3:** Run the new test file, `npx tsc --noEmit`, then `npm test`. Commit `feat(auto-test): Case changed badge, list and filter`.

### Task 4: Finish (controller)

- [ ] Whole-branch review on Opus against the spec; one fix wave.
- [ ] Look at the real screen in the browser preview (badge, open card, editor, light and dark).
- [ ] Changelog entry, `docs/backlog.html` (built, hand checks owed), How To Use text if the screen's page needs it.
- [ ] Merge to `main`, all gates, ship as the next beta.
