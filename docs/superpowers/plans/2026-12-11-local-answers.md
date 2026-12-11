# Local answers Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let the Generator's answers panel answer a local-only or not-yet-published workspace's questions by reading and writing the workspace's `test-analysis/questions-and-answers.md`.

**Architecture:** `skills/answers/` today resolves a target to a wiki page, fills the answer lines (`fill.rs`) and writes through `ado/wiki_write.rs`. A new `skills/answers/local.rs` reads and writes the workspace file. `read.rs` and `save.rs` choose the store: the wiki when the workspace is published and its questions page exists, the local file when the workspace is local only or that page is missing. The read result tells the panel which store it came from. The panel shows one line about where answers go.

**Tech Stack:** Rust (Tauri 2, tauri-specta, wiremock in tests), React 19 + TypeScript, vitest.

**Spec:** `docs/superpowers/specs/2026-12-11-local-answers-design.md`

## Global Constraints

- A published workspace (not local only, questions page found on the wiki) behaves exactly as today. That includes `newer_on_wiki` and "Answers were added on the wiki. Run setup to bring them down."
- An answer-only target (`AnswerTarget::Wiki`) is unchanged.
- The local store writes only `<live workspace>/test-analysis/questions-and-answers.md`. It never writes another file or the registry. The workspace is opened only with `open_in(work_root, feature, Some(org))`, so History is never reached.
- The local "version" is `text_sha(raw file text)`. A save re-reads the file under `SETUP_LOCK` and answers `AnswersSaved::Changed` when the sha differs. On `Changed` the file is left untouched.
- The local write is one `crate::ai_tools::atomic_write`. After it, `crate::skills::events::workspace_changed(feature)` fires.
- No answer text and no folder path is logged. No path reaches the webview: for the local store, `page_path` is the literal `"Questions and answers"`.
- Panel copy, exactly:
  - not published yet: "Answers are saved in this feature's workspace on this computer. They go to the wiki when the analysis is published."
  - local only: "Answers are saved in this feature's workspace on this computer."
  - no local file: "The analysis has not written its questions yet."
- Every command still starts with `experimental::require()`. `src/bindings.ts` is regenerated with `cd src-tauri && cargo test --test bindings`, never hand-edited.
- Theme tokens only. No button label ends in "…". Rust tests live only in `src-tauri/tests/suite/`.

## Review Focus

1. **A wiki read that fails** (network, sign-in, 5xx) for a published workspace must return that error. It must never fall back to the local file, which would put answers where nobody looks. Task 1 test: `a_failed_wiki_read_never_falls_back_to_the_local_file`.
2. **The file changes between preview and save**, for example when the assistant rewrites it during a run. The save answers `Changed` and the file is byte-for-byte unchanged. Task 1 test: `a_file_changed_after_preview_is_not_overwritten`.
3. **A local-only workspace whose questions page still exists on the wiki** (it was published before going local only) answers into the local file, and the wiki is never called. Task 1 test: `local_only_never_calls_the_wiki`.
4. **A CRLF file:** preview and fill work on LF text, and the version is the sha of the raw text as read, so an unchanged CRLF file still saves. Task 1 test: `a_crlf_file_saves`.
5. **A cleared feature name**, one moved to History, gives the existing not-found error and writes nothing. Task 1 test: `a_cleared_feature_is_not_answered`.

---

### Task 1: The local store in Rust

**Files:**
- Create: `src-tauri/src/skills/answers/local.rs`
- Modify: `src-tauri/src/skills/answers/mod.rs` (add `pub mod local;`)
- Modify: `src-tauri/src/skills/answers/view.rs`
- Modify: `src-tauri/src/skills/answers/read.rs`
- Modify: `src-tauri/src/skills/answers/save.rs`
- Modify: `src/bindings.ts` (regenerated)
- Modify: `src/screens/TestCaseGenerator/AnswersPanel.tsx`. Only what `tsc` needs: replace the `local_only` and `not_published` branches with one `no_questions_yet` branch showing "The analysis has not written its questions yet." Task 2 adds the store line.
- Test: `src-tauri/tests/suite/skill_answers_local.rs` (new; add `mod skill_answers_local;` to `suite/main.rs`)
- Test: update `skill_answers_read.rs` and `skill_answers_save.rs`, plus `tests/screens/TestCaseGenerator/AnswersPanel.test.tsx`, where they assert `local_only` or `not_published`.

**Interfaces:**
- Produces, in `view.rs`:
  - `QuestionsRead` loses `LocalOnly` and `NotPublished` and gains `NoQuestionsYet`.
  - `QuestionsRead::Page` gains `store: AnswerStore`.
  - New `#[serde(rename_all = "snake_case")] enum AnswerStore { Wiki, Workspace, WorkspaceLocalOnly }`, deriving the same traits as `AnswerRole`.
- Produces, in `local.rs`:
  - `pub const LOCAL_PAGE: &str = "Questions and answers";`
  - `pub fn read_local(work_root: &Path, org: &str, feature: &str) -> Result<Option<String>, String>`. Returns `Ok(None)` when the file is missing. Uses `open_in`, then `read_capped` with a 4 MiB cap. An oversized or unreadable file gives `READ_FAILED`, with the error kind logged.
  - `pub async fn save_local(work_root: &Path, org: &str, feature: &str, version: &str, new_text: &str) -> Result<AnswersSaved, String>`. Order of work: take `SETUP_LOCK`, run the blocking work (re-read, compare sha, then atomic write, or `Changed`), then fire `workspace_changed` on `Saved`. A write failure gives `SAVE_FAILED`, with the error kind logged.
- Store choice, used by both `read.rs` and `save.rs`:
  - workspace target with `local_only` → local (`WorkspaceLocalOnly`), with no wiki call;
  - workspace target where the wiki read returns `Ok(None)` → local (`Workspace`);
  - otherwise the wiki, as today.
- In the local branch:
  - read: no file → `NoQuestionsYet`;
  - text: LF-normalised for display and fill;
  - version: `text_sha(raw)`;
  - `newer_on_wiki`: false.

- [ ] **Step 1: Write the failing tests.** Put them in `skill_answers_local.rs`, using the `workspace(...)` and wiremock helpers from `skill_answers_read.rs` (copy them in). Each test:
  - `a_local_only_workspace_reads_its_local_file`: the page has `store == WorkspaceLocalOnly`, `page_path == "Questions and answers"`, `version == text_sha(file)` and `newer_on_wiki == false`.
  - `local_only_never_calls_the_wiki`: a wiremock server with `.expect(0)` on every wiki route; read, preview and save all succeed locally.
  - `an_unpublished_workspace_reads_its_local_file`: the wiki answers 404 for the questions page, so the store is `Workspace`.
  - `no_local_file_is_no_questions_yet`.
  - `a_failed_wiki_read_never_falls_back_to_the_local_file`: the wiki answers 500 and the read gives an `Err`. A save attempt also gives an `Err`, and the local file is unchanged.
  - `a_local_save_fills_the_answer_and_changes_nothing_else`: one answer is saved. The file then equals what `fill_answers` gives for that text, and every other file in the workspace (including the registry) is byte-identical.
  - `a_file_changed_after_preview_is_not_overwritten`: preview, then change the file, then save. The save answers `Changed`, and the file holds the changed bytes.
  - `a_crlf_file_saves`.
  - `a_cleared_feature_is_not_answered`: a feature folder missing from the live root gives an `Err`, and nothing is created.
  - `answer_text_is_never_logged`: use the log-tail pattern from `skill_answers_save.rs`, if that file has one.

  Where a test needs `read_questions`, `preview_answers` or `save_answers` with a `Signer`, use the signatures in `read.rs` and `save.rs` as they are.
- [ ] **Step 2: Run them and see them fail.** Run `cd src-tauri && rtk proxy cargo test --test suite skill_answers 2>&1 | grep -E "^test result:|FAILED|panicked at|error\["`. Expected: a compile error, or failures on the new tests.
- [ ] **Step 3: Implement** `local.rs`, the `view.rs` changes, and the store choice in `read.rs` and `save.rs`. In `save.rs`, `prepare` returns either the wiki parts or the local parts, and `preview_answers` and `save_answers` branch on that. The local `shown` check is the same `text_sha(new)` check. Update the existing tests that asserted `LocalOnly` or `NotPublished`.
- [ ] **Step 4: Regenerate the bindings and fix the panel's compile.**
  1. Run `cd src-tauri && cargo test --test bindings`.
  2. Edit the `AnswersPanel.tsx` branches as listed under Files, and update the matching `AnswersPanel.test.tsx` cases.
  3. Run `npx tsc --noEmit` and `npx vitest run tests/screens/TestCaseGenerator`.
- [ ] **Step 5: Run the answers suite and the bindings check.** Run `cd src-tauri && rtk proxy cargo test --test suite skill_answers 2>&1 | grep -E "^test result:|FAILED|panicked at"`, then `git diff --stat src/bindings.ts`. The suite must pass, and the bindings diff must show only the `QuestionsRead` / `AnswerStore` changes.
- [ ] **Step 6: Commit.** Message: `feat(v2): answer a local or unpublished workspace's questions in its local file`.

### Task 2: The panel says where answers go

**Files:**
- Create: `src/screens/TestCaseGenerator/AnswerStoreLine.tsx`. It holds `AnswerStoreLine({ store }: { store: AnswerStore })`, which renders the line for each store (nothing for `wiki`) as `<p className="text-sm text-muted">`.
- Modify: `src/screens/TestCaseGenerator/AnswersPanel.tsx`. Render `<AnswerStoreLine store={read.store} />` above the list. The "Answers were added on the wiki" block still shows only when `read.store === "wiki"`.
- Test: `tests/screens/TestCaseGenerator/AnswersPanel.test.tsx`

**Interfaces:**
- Consumes: `QuestionsRead` (state `page` with `store`, and `no_questions_yet`) and `AnswerStore` from `src/bindings.ts`, as Task 1 produced them.

- [ ] **Step 1: Write the failing tests.**
  - `a local-only workspace says answers stay on this computer`: the exact local-only sentence shows, and the not-published sentence and the setup command line do not.
  - `an unpublished workspace says answers go to the wiki on publish`: the exact not-published sentence shows.
  - `a published workspace shows no store line`: neither sentence shows.
  - `answering a local workspace saves through the same preview and save`: mock a `skill_answers_preview` ready result and a `skill_answers_save` saved result for a `workspace` store. Type an answer, preview, then save. Assert the save invoke carries the `shown` sha, and that the saved toast or message the panel already uses appears.
- [ ] **Step 2: Run** `npx vitest run tests/screens/TestCaseGenerator/AnswersPanel.test.tsx` and see them fail.
- [ ] **Step 3: Implement** `AnswerStoreLine.tsx` and its use in the panel.
- [ ] **Step 4: Run, one at a time:**
  1. `npx vitest run tests/screens/TestCaseGenerator tests/app tests/ui-consistency.test.ts`
  2. `npx tsc --noEmit`

  All must pass.
- [ ] **Step 5: Commit.** Message: `feat(v2): the answers panel says where local answers are saved`.

### Task 3: Full gates

- [ ] **Step 1: Run each of these, one at a time, in this order:**
  1. `npm test`
  2. `npx tsc --noEmit`
  3. `npm run build`
  4. `cd src-tauri && cargo test --tests`
  5. `cd src-tauri && cargo test --test bindings`
  6. `git diff --exit-code src/bindings.ts`

  All must pass. No commit: the controller writes the changelog line at bump time.

### Tasks 4-12: owner additions (built in this round)

Each had its own brief in the plan workspace and its own task review; see
the spec's addendum for what each delivers.

- Task 4: neater feature search (webview).
- Task 5: assistant questions rendered as markdown (webview).
- Task 6: clicking a step lights only the steps before it (webview).
- Task 7: flowchart shapes and a constant-speed pulse on the Journeys tab (webview).
- Task 8: flowchart shapes in the published picture; the drawing tool names every kind (Rust).
- Task 9: a new wiki page shows its contents, not a diff (webview).
- Task 10: a progress bar while a publish writes (Rust event + webview).
- Task 11: reusable step blocks in the test-design layout (Rust).
- Task 12: Send to queue finds the PBI under the feature (Rust + webview).
