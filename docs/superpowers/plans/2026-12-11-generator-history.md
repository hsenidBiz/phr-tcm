# Generator Clear-to-History and Journeys Path Pulse Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Clear button that moves a feature's Generator workspace into a read-only History, a History view of every feature, the journeys UAC filter and legend in full screen, and click-to-light a step's path with the Test map's pulse.

**Architecture:** A cleared workspace moves with one rename to `<app local data>/skill-history/<stamp>/<feature>/`. Each stamp folder is a work root holding exactly one workspace, so every existing read (`status_in`, `file_in`, `design_cases_in`, `picture_in`, `journeys_in`) runs unchanged with that folder as its root. The read commands take one more argument, `cleared: Option<String>` (the stamp), and resolve the root from it. The webview carries the stamp in a React context that the query hooks read, so the panels stay as they are, apart from hiding their actions.

**Tech Stack:** Rust (Tauri 2, tauri-specta, chrono, serde_json), React 19 + TypeScript, TanStack Query, vitest + Testing Library.

**Spec:** `docs/superpowers/specs/2026-12-11-generator-history-design.md`

## Global Constraints

- No path ever reaches the webview: it gets stamps, feature names and views only.
- `skill-history` hangs off `app_local_data_dir()`, beside `skill-work`, so a development build keeps its own (the identifier already differs).
- Nothing writes into `skill-history` except Clear. No MCP tool or AI bridge route takes a stamp, and `workspaces_in` never reads `skill-history`.
- Clear is one `std::fs::rename`. Never a copy followed by a delete.
- Clear touches nothing in Azure DevOps, the wiki or the queue.
- There is no delete from History and no restore. Setup is unchanged: re-setting up a published feature brings its wiki stage pages back.
- A History view makes no network call. A cleared copy's questions come from its own `test-analysis/questions-and-answers.md`, through the existing local table and disclosure in `AnalysisPanel`. `AnswersPanel` (the wiki read) is not rendered for a cleared copy.
- Rust tests go in `src-tauri/tests/suite/`, one new module file plus a `mod` line in `suite/main.rs`. Never under `src/`.
- `src/bindings.ts` is regenerated with `cd src-tauri && cargo test --test bindings`. Never hand-edited.
- Colours come only from theme tokens. Icons come from `src/lib/actionIcons.ts`, named for what the button does. `tests/ui-consistency.test.ts` must pass unweakened.
- The pulse values copy `src-tauri/web/test-map.js`: the accent colour, a stretch 0.18 of a line long, one pass every 1.8 s, 0.25 opacity for what is off the path. No motion under `prefers-reduced-motion`.
- One build or test command at a time. Never set `CARGO_TARGET_DIR`. Commit with `git commit -F - <<'EOF'`, ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- The Test Case Generator is a hidden feature (`docs-site/src/guard.test.ts`), so there are no help-site shots to retake.

## Review Focus

1. **A feature cleared twice in the same second:** the second Clear must not overwrite the first. The stamp folder already holding that feature makes the rename fail cleanly, and the person is told to try again. Test in Task 1.
2. **A crafted stamp** such as `..`, `20261211T093012Z/../x` or an absolute path: refused before any join. Test in Task 2.
3. **A cleared copy whose registry names another organization:** it is left out of that organization's History, exactly as `workspaces_in` does for live workspaces. Test in Task 1.
4. **Selecting a step and then hiding it** (folding its lane or changing the UAC filter): the selection and pulse clear, so no orphaned lit lines are left. Test in Task 6.
5. **A cleared copy open on screen** while the same feature is set up again live: the two never share a query cache entry. The key carries the stamp. Test in Task 3.

---

### Task 1: Clear and the History list in Rust

**Files:**
- Create: `src-tauri/src/skills/workspace/history.rs`
- Modify: `src-tauri/src/skills/workspace/mod.rs` (add `pub mod history;`)
- Modify: `src-tauri/src/skills/runtime.rs` (history root)
- Modify: `src-tauri/src/lib.rs` (about line 727, set the history root)
- Test: `src-tauri/tests/suite/skill_history.rs`, plus `mod skill_history;` in `suite/main.rs`

**Interfaces:**
- Produces:
  - `runtime::set_history_root(dir: PathBuf)`, called once at startup.
  - `runtime::history_root() -> Result<PathBuf, String>`, which answers `NOT_READY` until it has been set. It is stored in its own `OnceLock`, like `PAGES`.
  - `history::valid_stamp(s: &str) -> bool`, which accepts exactly `^\d{8}T\d{6}Z$`.
  - `history::stamp_of(now: chrono::DateTime<chrono::Utc>) -> String`, formatted as `%Y%m%dT%H%M%SZ`.
  - `history::RECORD: &str = "history.json"`.
  - `#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, PartialEq)] pub struct SkillHistoryEntry { feature: String, title: String, feature_path: String, wiki: String, local_only: bool, module: Option<String>, feature_name: Option<String>, area: Option<String>, analysis: String, design: String, upload: String, case_ids: Vec<i64>, cleared: Option<String> }`
    - `cleared` is `None` for a live row and `Some(stamp)` for a cleared copy.
    - `analysis`, `design` and `upload` are the stage `state` strings.
    - `case_ids` are the `Registry.stages.upload.cases` values in key order.
  - `history::clear_in(work_root: &Path, history_root: &Path, org: &str, feature: &str, now: DateTime<Utc>) -> Result<SkillHistoryEntry, String>`
  - `history::history_in(work_root: &Path, history_root: &Path, org: &str) -> Vec<SkillHistoryEntry>`
  - `pub const ASK_WAITING: &str = "The assistant is waiting for your answer on this feature. Answer or cancel it, then clear.";`
  - `pub const IN_USE: &str = "A file of this feature is open in another program. Close it and try again.";`
  - `pub const ALREADY_CLEARED: &str = "This feature was cleared a moment ago. Try again in a second.";`

- [ ] **Step 1: Write the failing tests** in `skill_history.rs`. Build workspaces with the existing helpers in `suite/skill_upload.rs` (`workspace`, `two_cases`), and use `tempfile` roots for work and history.
  - `clear_moves_the_folder_and_writes_the_record`: after `clear_in(.., "org", "feature", t)` with `t = 2026-12-11T09:30:12Z`:
    - `work/feature` no longer exists.
    - `history/20261211T093012Z/feature/phx-test-case-generation.json` exists.
    - `history/20261211T093012Z/feature/history.json` parses to the returned entry, with `cleared == Some("20261211T093012Z")`.
    - Every file under the old folder is present under the new one, compared by relative path and bytes.
  - `clear_refuses_another_org`: `clear_in(.., "other-org", ..)` is `Err(OTHER_ORG)`, and the folder is still in `work`.
  - `clear_of_a_missing_feature_says_so`: the result is `Err(NO_WORKSPACE)`.
  - `clear_twice_in_one_second_keeps_the_first` (Review Focus 1): clear, set the same feature up again in `work`, then clear again with the same `t`. The result is `Err(ALREADY_CLEARED)`, the first copy's bytes are unchanged, and the live folder is still there.
  - `history_lists_live_and_cleared_newest_first`:
    - Setup: live `a`, a cleared `b` at `20261210T…`, and a cleared `a` at `20261211T…`.
    - The order is live rows first, sorted by title, then cleared rows by stamp, newest first.
    - Each cleared row's `cleared` is its stamp.
  - `history_leaves_out_other_orgs_and_junk` (Review Focus 3): leaves out a cleared copy whose registry is another organization's, a stamp folder with a bad name, and a stamp folder holding two features.
  - `history_without_a_record_falls_back_to_the_registry`: delete `history.json` from a copy. The row is still listed, with the title from the registry.

- [ ] **Step 2: Run them to see them fail**

  Run: `cd src-tauri && cargo test --test suite skill_history::`

  Expected: the tests don't compile, because `history` doesn't exist yet.

- [ ] **Step 3: Implement `history.rs` and the runtime root**
  - `clear_in` does these steps in order:
    1. Refuse with `ASK_WAITING` when `crate::skills::ask::pending()` is `Some` with `feature == Some(feature)`.
    2. `open_in(work_root, feature, Some(org))`, mapping the error to its sentence.
    3. Build the entry from `registry::status` plus the registry fields.
    4. Write `history.json` into the live folder.
    5. `create_dir_all(history_root/stamp)`.
    6. If `history_root/stamp/feature` already exists, remove `history.json` and answer `ALREADY_CLEARED`.
    7. `std::fs::rename`. On failure, remove `history.json`, log the raw error with `applog::warn`, and answer `IN_USE` for a `PermissionDenied` or sharing violation (raw OS error 32), or `FAILED` otherwise.
    8. Call `events::workspace_changed(feature)`.
  - `clear_in` is synchronous. The command (Task 2) holds `SETUP_LOCK` around it.
  - `history_in` = `workspaces_in(work_root, org)` mapped to live entries (`cleared: None`, stage states from `status_in`), followed by each valid stamp folder of `history_root`.
    - A stamp folder counts only when it holds exactly one valid feature folder that is not a link and whose registry passes `open_in(stamp_dir, feature, Some(org))`.
    - Each cleared entry comes from `history.json` if it parses, otherwise from the registry.
  - In `lib.rs`, next to `set_roots`, call `skills::runtime::set_history_root(data.join("skill-history"))`.

- [ ] **Step 4: Run the tests**

  Run: `cd src-tauri && cargo test --test suite skill_history::`

  Expected: all 7 tests PASS.

- [ ] **Step 5: Commit**: `feat(v2): clear a Generator workspace into a dated history`

### Task 2: Commands, with reads of a cleared copy

**Files:**
- Create: `src-tauri/src/commands/skill_history.rs` (register it where `skill_workspace` commands are registered)
- Modify: `src-tauri/src/commands/skill_workspace.rs` (the six read commands)
- Modify: `src/bindings.ts` (regenerated only)
- Test: `src-tauri/tests/suite/skill_history.rs` (extend)

**Interfaces:**
- Consumes: Task 1's `history_in`, `clear_in`, `valid_stamp`, `history_root`.
- Produces:
  - `history::read_root(work_root: PathBuf, history_root: &Path, cleared: Option<&str>) -> Result<PathBuf, String>`, which answers `work_root` for `None`, `history_root/stamp` for a valid stamp that exists and is not a link, and `Err(NOT_CLEARED)` otherwise, where `pub const NOT_CLEARED: &str = "That cleared copy is not in History.";`
  - Commands, each gated by `crate::experimental::require()?` and run through `blocking`:
    - `skill_history(organization: String) -> Result<Vec<SkillHistoryEntry>, String>`
    - `skill_workspace_clear(organization: String, feature: String) -> Result<SkillHistoryEntry, String>`, which holds `SETUP_LOCK.lock().await` around a blocking `clear_in(.., chrono::Utc::now())`
  - `skill_workspace_status`, `skill_workspace_file`, `skill_design_cases`, `skill_workspace_picture` and `skill_journeys_layout` gain a last parameter, `cleared: Option<String>`. Each computes `root = read_root(work_root()?, &history_root()?, cleared.as_deref())?`. In TypeScript the generated signature is, for example, `skillWorkspaceFile(org, feature, path, cleared: string | null)`.

- [ ] **Step 1: Write the failing tests**
  - `read_root_refuses_crafted_stamps` (Review Focus 2): `..`, `20261211T093012Z/../x`, `C:\\x`, an empty string and `20261211T093012` all give `Err(NOT_CLEARED)`. A stamp that is valid but missing gives `Err(NOT_CLEARED)` too.
  - `a_cleared_copy_reads_through_the_same_functions`: after `clear_in`, run `status_in(&read_root(..Some(stamp))?, "org", "feature")`. It is `Ok`, and its `files` equal what the live status listed before the clear.

- [ ] **Step 2: Run them to see them fail.** Run: `cd src-tauri && cargo test --test suite skill_history::`

- [ ] **Step 3: Implement `read_root`, the two commands, and the extra parameter.** Register the new commands in the same `collect_commands!` list as `skill_workspaces`, and update every Rust caller of the changed commands.

- [ ] **Step 4: Regenerate the bindings and run the gates**

  Run, one at a time:
  - `cd src-tauri && cargo test --test bindings`
  - `cd src-tauri && cargo test --test suite skill_` (the skill tests, including `skill_workspace_commands`)
  - `npx tsc --noEmit`

  Expected: Rust passes. `tsc` fails only at the TS callers of the five changed commands, which Task 3 fixes.

- [ ] **Step 5: Commit** (bindings included): `feat(v2): history and clear commands; reads of a cleared copy`

### Task 3: The webview reads a cleared copy

**Files:**
- Create: `src/screens/TestCaseGenerator/clearedCopy.ts`
- Modify: `src/screens/TestCaseGenerator/queries.ts`, `pictures.ts`, `DocumentsPanel.tsx`
- Test: `tests/screens/TestCaseGenerator/clearedCopy.test.tsx`

**Interfaces:**
- Produces:
  - `export const ClearedCopy = createContext<string | null>(null)`.
  - `export function useClearedStamp(): string | null`.
  - Every key in `generatorKeys.status/file/designCases/journeys/picture` gains a last element, `cleared: string | null`. For example, `file: (org, feature, path, cleared) => ["skill-file", org, feature, path, cleared]`. `WORKSPACE_READS` and the `[1]` and `[2]` positions are unchanged.
  - `workspaceFileQuery(org, feature, path, cleared: string | null)`.
  - `useWorkspaceStatus`, `useWorkspaceFile`, `useJourneys`, `useDesignCases` and `usePictures` read `useClearedStamp()` and pass it to the key and the command. Callers outside the provider get `null`, which keeps today's behaviour.

- [ ] **Step 1: Write the failing test** `clearedCopy.test.tsx`. Mock `commands.skillWorkspaceFile`, then render `useWorkspaceFile("org","feature","a.md")` twice: once bare and once inside `<ClearedCopy.Provider value="20261211T093012Z">`.
  - The mock is called with `cleared` `null` in the first render and `"20261211T093012Z"` in the second.
  - Each render puts a different query key in the client cache (Review Focus 5).

- [ ] **Step 2: Run it to see it fail.** Run: `npx vitest run tests/screens/TestCaseGenerator/clearedCopy.test.tsx`

- [ ] **Step 3: Implement it**, and update `DocumentsPanel`'s direct `workspaceFileQuery` call and `pictures.ts` to pass the stamp.

- [ ] **Step 4: Run the tests and the typecheck**

  Run: `npx vitest run tests/screens/TestCaseGenerator` then `npx tsc --noEmit`

  Expected: both PASS.

- [ ] **Step 5: Commit**: `feat(v2): Generator reads carry a cleared copy's stamp`

### Task 4: The Clear button, the confirm and the History view

**Files:**
- Create: `src/screens/TestCaseGenerator/ClearConfirm.tsx`, `src/screens/TestCaseGenerator/HistoryView.tsx`
- Modify: `src/screens/TestCaseGenerator/index.tsx`, `queries.ts` (add `generatorKeys.history(org)` and `useHistory(org)`), `src/lib/actionIcons.ts` (only if no icon fits "clear to history" or "history" already)
- Modify, to hide actions when `useClearedStamp() !== null`: `StageTable.tsx` (no `CommandLine`), `DocumentsPanel.tsx` (no refresh line), `DesignPanel.tsx` (no publish or upload controls)
- Test: `tests/screens/TestCaseGenerator/HistoryView.test.tsx`, `ClearConfirm.test.tsx`, and extend `index.test.tsx`

**Interfaces:**
- Consumes: `commands.skillHistory`, `commands.skillWorkspaceClear`, `ClearedCopy`, `SkillHistoryEntry`.
- Produces: `HistoryView({ org, onOpenLive, onOpenCleared, onClose })` and `ClearConfirm({ entry: SkillWorkspaceView, onCleared, onCancel })`.

Copy fixed by the spec, used verbatim:
- Confirm body, every time: `"{title}" moves to History. Its files stay readable there, read-only.`
- Added when `local_only` is true: `This feature was never published: the copy in History is the only one.`
- Added when it is false: `Its wiki pages and uploaded test cases stay where they are. Setting it up again brings the published analysis and design back.`
- Banner on a cleared copy: `Cleared on {date}. Read-only.` The date is shown with `toLocaleString` from the stamp.

- [ ] **Step 1: Write the failing tests**
  - `ClearConfirm` shows the local-only sentence for `local_only: true` and the wiki sentence for `false`. Confirm calls `skillWorkspaceClear(org, feature)` once and then `onCleared`. A command error is shown in the dialog, and `onCleared` is not called.
  - `HistoryView` lists rows newest first, as returned. A live row shows "Live" and a cleared row shows its date. Clicking a cleared row calls `onOpenCleared(entry)`. With no rows it shows `No features yet.`
  - In `index.test.tsx`:
    - Clicking "Clear" and confirming invalidates `generatorKeys.workspaces(org)` and `generatorKeys.history(org)`, and selects the next live feature.
    - Opening a cleared entry shows the banner. It does not render `AnswersPanel`. It shows no `CommandLine`, no "Clear" and no "Send to queue" tab.
    - The Documents, Analysis and Design tabs read through the stamp (check that the mocked command was given the stamp).

- [ ] **Step 2: Run them to see them fail.** Run: `npx vitest run tests/screens/TestCaseGenerator`

- [ ] **Step 3: Implement it**
  - In `index.tsx`, keep `opened: { org, entry: SkillHistoryEntry } | null` for a cleared copy.
  - When it is set, render the banner, `StageTable` and the Documents, Analysis and Design tabs inside `<ClearedCopy.Provider value={entry.cleared}>`. The feature is `entry.feature`, and the tabs read status through `useWorkspaceStatus`.
  - "Clear" and "History" are outline buttons next to "Refresh". Clear shows only for a live, selected feature.
  - On `SkillWorkspaceChanged`, the existing handler already invalidates the workspace reads. Also invalidate `generatorKeys.history(org)` there (`src/app/useBackendEvents.ts`).

- [ ] **Step 4: Run the tests, the typecheck and the UI gate**

  Run: `npx vitest run tests/screens/TestCaseGenerator tests/ui-consistency.test.ts` then `npx tsc --noEmit`

  Expected: PASS.

- [ ] **Step 5: Commit**: `feat(v2): Clear a Generator feature into History, and read it back`

### Task 5: The journeys toolbar in full screen

**Files:**
- Create: `src/screens/TestCaseGenerator/journeys/JourneysToolbar.tsx` (the "Show steps for" select and the `Legend`, moved out of `JourneysView.tsx`)
- Modify: `JourneysView.tsx`, `JourneysFullScreen.tsx`
- Test: extend `tests/screens/TestCaseGenerator/journeys/JourneysView.test.tsx`

**Interfaces:**
- Produces: `JourneysToolbar({ geometry, uacs, uac, onUac })`, which renders the select labelled `Show steps for` and the list labelled `Legend`. `JourneysFullScreen` gains the props `uacs: string[]` and `onUac: (u: string | null) => void`, and renders the toolbar in its header row, before "Exit full screen".

- [ ] **Step 1: Write the failing test** `full_screen_has_the_filter_and_legend`.
  - Open full screen. In the dialog, `getByLabelText("Show steps for")` and `getByRole("list", { name: "Legend" })` exist.
  - Choose `UAC 3.1` there, then press "Exit full screen". The inline select's value is `UAC 3.1`.

- [ ] **Step 2: Run it to see it fail.** Run: `npx vitest run tests/screens/TestCaseGenerator/journeys`

- [ ] **Step 3: Implement it.** The `uac` state stays in `JourneysView`. The inline header keeps its "Full screen" button beside the toolbar.

- [ ] **Step 4: Run the tests.** Run: `npx vitest run tests/screens/TestCaseGenerator/journeys`. Expected: PASS.

- [ ] **Step 5: Commit**: `feat(v2): journeys filter and legend in full screen`

### Task 6: Click a step to light its path, with the pulse

**Files:**
- Modify: `journeys/journeyModel.ts`, `JourneyCanvas.tsx`, `JourneyCard.tsx`, `JourneyEdges.tsx`, `JourneysView.tsx`, `JourneysFullScreen.tsx`, `src/index.css`
- Test: extend `tests/screens/TestCaseGenerator/journeys/journeyModel.test.ts` and `JourneyCanvas.test.tsx` (fixture `geometry.fixture.ts`)

**Interfaces:**
- Produces:
  - `routeThrough(g: JourneyGeometry, id: string): { edges: Set<number>; steps: Set<string>; depth: Map<number, number> }`. It contains every edge and step that is an ancestor or descendant of `id` along directed edges, including `id` itself.
    - `depth` maps each route edge to its distance in edges from the route's earliest start, counting 0 at a start. This number staggers the pulse.
    - It must stop on cycles: it uses visited sets.
  - `JourneyCanvas` gains `selected: string | null` and `onSelect: (id: string | null) => void`. The state lives in `JourneysView` and is passed to both canvases.
  - `JourneyEdges` gains `pulseEdges: ReadonlyMap<number, number>` (edge to depth).
  - CSS classes in `src/index.css`, inside the existing `@media (prefers-reduced-motion: no-preference)` block, after `.flow-pulse`:
    - `.journey-pulse { display: none }` outside the media block.
    - Inside it: `display: inline; stroke: var(--color-accent); stroke-width: 3; stroke-linecap: round; stroke-dasharray: 0.18 1; animation: flow-run 1.8s linear infinite`. This reuses `@keyframes flow-run`.

Behaviour:
- Clicking a card calls `onSelect(id)`, or `onSelect(null)` when it is already selected. A pointer-down on empty canvas that doesn't pan selects nothing. Escape on the viewport selects nothing.
- With a selection, route edges use the lit stroke and arrow, and route cards are `lit`. All other edges and cards get `opacity: 0.25`.
- Each route edge also draws a second polyline with `pathLength="1"`, `class="journey-pulse"` and `style={{ animationDelay: `${depth * 0.6}s` }}`.
- With no selection, hover behaves exactly as today (`linkedTo`).
- When `hidden` (a fold) or `dimmed` (the UAC filter) comes to contain the selected id, call `onSelect(null)` (Review Focus 4).

- [ ] **Step 1: Write the failing tests**
  - In `journeyModel.test.ts`, on the fixture:
    - `routeThrough` of a middle step holds its start-to-end route edges and steps and nothing on a sibling branch.
    - `depth` is 0 on the start's first edge and grows by 1 along the route.
    - A geometry with a cycle (add an edge back from the end to the start) terminates and returns finite results.
  - In `JourneyCanvas.test.tsx`:
    - Clicking a card sets `data-lit` on exactly the route's polylines and renders one `.journey-pulse` per route edge.
    - Clicking it again removes them. Escape removes them.
    - Folding the selected step's lane calls `onSelect(null)`.
    - Choosing a UAC the selected step doesn't carry calls `onSelect(null)`.

- [ ] **Step 2: Run them to see them fail.** Run: `npx vitest run tests/screens/TestCaseGenerator/journeys`

- [ ] **Step 3: Implement it.** A card's existing focus and hover handling stays as it is, and click is added to the card's root element. A badge click calls `stopPropagation` so it doesn't select.

- [ ] **Step 4: Run the tests and the UI gate.** Run: `npx vitest run tests/screens/TestCaseGenerator/journeys tests/ui-consistency.test.ts`. Expected: PASS.

- [ ] **Step 5: Commit**: `feat(v2): click a journey step to light its path with the Test map pulse`

### Task 7: Full gates and a walk-through

**Files:**
- Modify: `src/lib/changelog.ts` (add the lines to the newest unreleased entry; do not bump the version)

- [ ] **Step 1: Add the changelog lines**, all three:
  - "Test Case Generator: Clear moves a feature's work into History, where it stays readable."
  - "The journeys chart's filter and legend are in full screen too."
  - "Click a step to light its path."

- [ ] **Step 2: Run the full suites, one at a time**

  Run each of these, in this order:
  - `npm test`
  - `npx tsc --noEmit`
  - `npm run build`
  - `cd src-tauri && cargo test --tests`
  - `cd src-tauri && cargo test --test bindings`
  - `git diff --exit-code src/bindings.ts`

  Expected: all pass, and the bindings are unchanged.

- [ ] **Step 3: Walk through it by hand in `npm run tauri dev`**, which is a development build with its own data folder:
  1. Set up a local-only test workspace.
  2. Clear it. Check that the confirm shows the local-only sentence, that the folder is under the dev identity's `skill-history`, and that the live list no longer has it.
  3. Open it from History. Every tab renders, and no action is shown.
  4. Open journeys full screen and change the filter there.
  5. Click a step. Its path lights and pulses. With Windows animations turned off, it lights without moving.

  This matters because jsdom does no layout, so the tests can't catch an overlay that covers the chart.

- [ ] **Step 4: Commit**: `docs(v2): changelog for Generator history and the journeys path`

### Task 8: UAC references in tables open their source (spec addendum)

Runs after Task 4 and before Task 7 (it touches `AnalysisPanel.tsx`, `AnswersPanel.tsx` and the workspace view that Task 4 changes).

**Files:**
- Create: `src/screens/TestCaseGenerator/uacParts.ts`, `src/screens/TestCaseGenerator/UacLinks.tsx`
- Modify: `AnalysisPanel.tsx` (the UACs cell), `QuestionCard.tsx` (`TableView`), `AnswersPanel.tsx` (pass `onUac` through), the workspace view (`WorkspaceView.tsx` after Task 4's move, else `index.tsx`) to pass `onUac` for a workspace target only
- Test: `tests/screens/TestCaseGenerator/uacParts.test.ts`, `UacLinks.test.tsx`, extend `AnalysisPanel.test.tsx`, `QuestionCard`'s or `AnswersPanel`'s test, and `index.test.tsx`

**Interfaces:**
- `uacParts(cell: string): Array<{ text: string; label: string | null }>`: the parts, in order, joined back give exactly `cell`. A part with a `label` is one UAC reference, label normalised to `UAC <n>` (e.g. `UAC 7.2`). Rules: `UAC` (any case) followed by optional space and `\d+(\.\d+)*` is a reference; a bare `\d+(\.\d+)*` that follows a reference, separated only by `,` `;` `/` `&` or ` and ` (with spaces), is a reference with the `UAC ` prefix; everything else is text.
- `UacLinks({ text, onUac }: { text: string; onUac?: (label: string) => void })`: plain text when `onUac` is absent; otherwise each labelled part is a `<button type="button">` styled as a link with `aria-label={`Show ${label} in Documents`}`, the rest as text.
- `AnswersPanel` gains `onUac?: (label: string) => void`, passed to each `QuestionCard`, whose `TableView` uses `UacLinks` for cells in a column whose header is `UACs`, `UAC` or `Source` (case-insensitive, trimmed).
- `AnalysisPanel`'s UACs cell renders `<UacLinks text={e.uacs} onUac={(label) => onBadge({ kind: "uac", label, text: label })} />`.
- The workspace view passes `onUac={(label) => onBadge({ kind: "uac", label, text: label })}` to `AnswersPanel` for its workspace target; the answer-only `AnswersPanel` gets none.

- [ ] **Step 1: Write the failing tests**
  - `uacParts`: `"UAC 7.2"` → one labelled part; `"UAC 7.2, UAC 7.3"` → labels `UAC 7.2`, `UAC 7.3` with `", "` text between; `"UAC 7.2, 7.3"` → labels `UAC 7.2`, `UAC 7.3`; `"uac7.2 and 7.4"` → `UAC 7.2`, `UAC 7.4`; `"None"` and `"See 7.2"` → no labels; for every case, joining `text` gives back the input.
  - `UacLinks`: with `onUac`, `"UAC 7.2, 7.3"` renders two buttons named `Show UAC 7.2 in Documents` / `Show UAC 7.3 in Documents`, and clicking the second calls `onUac("UAC 7.3")`; without `onUac`, no button and the text is unchanged.
  - `AnalysisPanel`: clicking `Show UAC 1.2 in Documents` in the Edge cases table calls `onBadge` with `{ kind: "uac", label: "UAC 1.2", text: "UAC 1.2" }`.
  - Question card: a `Source` cell `UAC 1.2` is a link when `onUac` is given, and plain text without; a `Solution 3.1` cell is never a link.
  - `index.test.tsx`: on the Analysis tab of a workspace, clicking an edge-case UAC link switches to the Documents tab (its tab is selected).
- [ ] **Step 2: Run them to see them fail.** Run: `npx vitest run tests/screens/TestCaseGenerator`
- [ ] **Step 3: Implement it.**
- [ ] **Step 4: Run the tests, the UI gate and the typecheck.** Run: `npx vitest run tests/screens/TestCaseGenerator tests/ui-consistency.test.ts` then `npx tsc --noEmit`. Expected: PASS.
- [ ] **Step 5: Commit**: `feat(v2): UAC references in edge case and question tables open their source`
