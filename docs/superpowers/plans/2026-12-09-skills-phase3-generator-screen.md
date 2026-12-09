# Skills, Phase 3: the Test Case Generator screen. Implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to carry out this plan task by task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A normal, coded TCM screen, **Test Case Generator**, that hosts the `phx-test-case-generation` skill. It shows where the skill's workspace stands, what the assistant downloaded and drew, and the review, confirm and publish questions the assistant raises, with a line-by-line diff of every wiki page a publish would create or change. It hands generated cases to Import Test Cases. It sits in the `cases` group of the rail, behind Experimental. Its last task switches on the two tools that wait for the person (`ask_user`, `skill_publish`) and the `/tcm:generate-test-cases` command, which Phase 2 held back until a screen could answer them.

**Architecture:**
- The webview reads the workspace through four thin commands added in Task 0 (`skill_workspaces`, `skill_workspace_status`, `skill_workspace_file`, `skill_upload`), each a wrapper over the same Phase 2 functions the bridge routes call. It reads the one waiting question through Phase 2's `skill_ask_pending`. Everything is re-read when Rust raises `SkillWorkspaceChanged` / `SkillAskChanged`.
- The webview writes only by answering the question (`skill_ask_answer`) and by queueing the design's cases (`skill_upload`, pressed as "Send to queue").
- The screen is `src/screens/TestCaseGenerator/`, one job per file:
  - pure parsing and wording in `model.ts`;
  - query keys and hooks in `queries.ts`;
  - the panels: `FeaturePicker`, `StageTable`, `CommandLine`, `DocumentsPanel`, `AnalysisPanel`, `DesignPanel`, `SendToQueue`, `AskPanels`, `PublishConfirm`, `WikiPageDiff`, `DiagramImage`;
  - the composition in `index.tsx`.
- The line diff is a pure `src/lib/lineDiff.ts`, beside `src/lib/wordDiff.ts`, whose `inlineWordDiff` it reuses for changed lines.
- Diagrams (SVG that Rust drew from assistant-supplied layout JSON) are shown as `<img src="blob:...">`, never as inline markup (ruling R1 below).
- Cases reuse View Test Cases' row (`ViewRow`, moved out of `ViewCases/index.tsx` as a pure move) and `CaseDetail`.

**Tech Stack:** React 19 + TypeScript, TanStack Query, vitest + Testing Library (jsdom), Rust commands (tauri-specta) with suite tests.

**Spec:** `docs/superpowers/specs/2026-12-09-tcm-skills-design.md`, "Phase 3" and "Shared interfaces". Read both first. The skill this screen mirrors is `phx-test-case-generation` (steps `setup`, `analysis`, `design`, `upload`). Phase 2's Rust is the truth for every name below; this plan was reconciled against it on 2026-12-10.

---

## What Phase 1 and Phase 2 shipped (checked against the code, 2026-12-10)

### Phase 1 (webview gate and skill library)

- `src/lib/experimental.ts` exports `EXPERIMENTAL_SECTIONS: readonly Section[]` (empty today), `isExperimental()`, `publishExperimental(next, settled)`, `useExperimental()`, `usePublishExperimental()`, and the test helpers `setExperimentalForTest(on)` and `resetExperimentalStore()`. The store reads as off while the settings are loading (`loaded` is internal; Task 14 exports it).
- `sectionShown(section, modules?, simple?, experimental?, experimentalSections?)` in `src/lib/modules.ts` returns `false` for an id in `EXPERIMENTAL_SECTIONS` while Experimental is off or Basic mode is on.
- **Not done by Phase 1:** `shouldLeaveHidden(section, shown, hydrated)` only leaves a section that has a module (`sectionModule(section) !== null`), and `useShellEffects` does not re-run when Experimental changes. A saved `test-case-generator` tab would therefore stay open over a blank body. Task 14 fixes both.
- `commands.skillsListInstalled(): Promise<Result<SkillRow[], string>>`. `SkillRow` has `{ kit, name, source, commit, installed, update_available, tcm, missing, description, screen, tools, ui_blocks }`. The screen asks whether a row with `name === "phx-test-case-generation"` and `installed` exists.
- Settings → General has the "Experimental features" row (`ExperimentalSetting`); the `SkillsCard` ("Skills") is the next card on the page. The screen links there with `goToSection("settings")`.
- Rust: `crate::experimental::require() -> Result<(), String>` (error `NOT_ON`, "Turn on Experimental features in Settings → General first."), `on()`, `tools_offered()` (Experimental on and Basic mode off), `asking_on()` (`tools_offered() && SCREEN_READY`).

### Phase 2 (skill runtime)

Webview commands that exist today:

| Binding | Wire command and args | Returns |
|---|---|---|
| `commands.skillAskPending()` | `skill_ask_pending` `{}` | `PendingAsk \| null`, **not** a `Result`. `null` while the skill tools are not offered (Experimental off or Basic mode on). |
| `commands.skillAskAnswer(id, answer)` | `skill_ask_answer` `{ id, answer }` | `Result<null, string>`. `Err("That question is no longer waiting.")` when `id` is not the waiting one. |

There is **one** waiting question at a time (`skills::ask` holds a single slot; a second `ask` gets `Busy`). Its generated types:

```ts
type AskKind = "review" | "confirm" | "publish";
type PendingAsk = {
  id: number;
  feature: string | null;   // the workspace folder name; null for an ask_user question with no files
  kind: AskKind;
  title: string;
  text: string;             // the question, as the assistant (or skill_publish) wrote it
  files: string[];          // workspace-relative; for review (and the publish's own files)
  payload: unknown;         // null, except for kind "publish": the dry run (below)
};
type AskAnswer = { yes: boolean; text?: string | null };
```

- `review` and `confirm` come from `ask_user` (`/skills/ask`). They carry `text` and, for review, `files`. A confirm has no rows and no comment: it is a yes or no to `text`.
- `publish` comes only from `skill_publish`, after it has read the wiki. Its `payload` is `dry_run_json` (`skills/workspace/publish_plan.rs`) plus a `wiki` block:

```ts
type PublishPayload = {
  dry_run: true;
  stage: "analysis" | "design";
  parent_page: { path: string; action: "exists" | "create" };
  attachments: { file: string; name: string; action: "upload" | "keep"; n: number | null }[];
  pages: {
    file: string;                       // "<stage folder>/<file>"
    path: string;                       // the wiki page path
    action: "create" | "update" | "unchanged";
    new_text: string | null;            // what would be sent (LF); null when over the cap
    old_text: string | null;            // the wiki's text now (LF), "update" pages only
    diff_omitted: string | null;        // "too large to show the changes" when either side is over 256 KiB
  }[];
  links_left_as_they_are: string[];
  comment: { task: number; title: string | null; type: string | null; text: string } | null;
  changed: boolean;
  wiki: { project: string; wiki: string; parent_page: string };
};
```

  `DIFF_CAP_BYTES` is 256 KiB. `diff_omitted` is set for an `update` whose old or new text is over the cap, and for any page (a `create` too) whose new text is over it; then `new_text` is `null` as well.
- Timeouts: `ask_user` waits 240 s (`ASK_TIMEOUT_SECS`), a publish confirm 150 s (`PUBLISH_CONFIRM_SECS`).

Events (registered in `lib.rs`, sinks installed in `run()`):
- `events.skillWorkspaceChanged` (`"skill-workspace-changed"`), payload `{ feature: string }`: the workspace folder name. Raised by setup, publish, upload and sources.
- `events.skillAskChanged` (`"skill-ask-changed"`), payload `{ pending: boolean }`: whether a question is waiting now.
- `events.intakeOutputPath` (`"intake-output-path"`), payload `{ path }`: a file the queue should follow (`useIntakeWatch`). `skill_upload` announces its queued file through the bridge's intake sink, which is installed only once the bridge has started.

What the assistant is told (`skills/skill_text.rs` preamble, `skills/tcm_map.rs`, the `generate-test-cases` entry of `ai_tools.rs` `COMMANDS`):
- The slash command is `/tcm:generate-test-cases`, argument hint `[setup <wiki page> | analysis | design | upload <PBI id>] [--task <id>]`. Its body calls `get_skill` for `phx-test-case-generation` and never runs a script.
- The preamble maps each script to a TCM MCP tool (`workspace.py setup` → `skill_setup`, `status` → `skill_status`, `publish` → `skill_publish`, `upload` → `skill_upload`, `sources` → `skill_sources`, `flowkit.py` → `draw_journeys`, `mindkit.py` → `draw_test_design`, `pairwise.py` → `pairwise`, `ado.py whoami` → `get_current_pbi`). It says: "pass `feature` (the name skill_setup returned) wherever the skill says --dir". So `--dir <feature>` on a pasted line is understood.
- `skill_setup` takes `{ wiki_page, wiki, prefer, feature }`. `wiki_page` is a wiki link, or a path starting with "/" **plus** `wiki` (`resolve_feature_page` refuses a bare path: "Say which wiki that page is in."). A path is resolved in the bridge context's project. `feature` alone refreshes an existing workspace.
- `skill_upload` queues for the PBI **selected in TCM**: the route refuses another (`SELECT_PBI_FIRST`). It needs a Module, from the request or the registry (`MODULE_NEEDED`). It asks the person nothing.

What the Phase 2 functions return, which Task 0 wraps:
- `workspace::open_in(work_root, feature, org)` and `existing_dir_in(work_root, feature)`: the folder plus its registry, `(u16, String)` failures (`NO_WORKSPACE` 404, `OTHER_ORG` 400, a bad name 400, a damaged registry 500).
- `registry::status(dir, &mut reg)` / `setup::describe(dir, &mut reg)`: JSON `{ workspace /* absolute path */, feature /* folder name */, feature_page, stages: { analysis: { state, because? }, design: { state, because? }, upload: { state } }, next /* "analysis" | "design" | "upload" | "nothing: every stage is published" */, blocked /* { design?: sentence, upload?: sentence } */, requirement_only, sources, module, note? }`. Analysis and design states are `pending | drafted | stale | published`; upload is `pending | stale | done`. A blocked sentence reads "the test design is drafted: publish it first". **No title, no inputs and no file list**; the screen needs all three, so Task 0's view adds them from the registry and `stage_files`.
- There is **no** workspace list in Phase 2. Task 0's list is a `read_dir` over `open_in`.
- `upload::skill_upload_in(ctx, client, work_root, body)` → `(u16, JSON)`: `{ queued, waiting, file, next, ado_ids_text, removed_note?, changed_note?, same_title_note?, unlinked_note? }`, or `{ done: true, ado_ids, ado_ids_text, status }` once every case has its id. Errors are `{ error }`.
- Path helpers: `fs_safe::safe_entry(rel)` (refuses empty, absolute, drive, `..`, Windows-odd names; splits on `/` and `\`), `workspace::join_no_links(base, parts)` (refuses a link or junction on the way), `skills::local::read_capped(path, max)`.
- `skills::ask::SCREEN_READY` is `false`. While false it holds back `ask_user`, `skill_publish` and `/tcm:generate-test-cases` everywhere: `/tools`'s `asking` key (`experimental::asking_on`), the bridge guard (`asking_guard_for`), the proxy (`with_experimental_asking`, `refusal_text_asking`), the slash command (`command_off`), the allow rules (`plan_allow_with`), and the webview mirror (`mcpTools.ts` `SCREEN_READY`, `askingToolHidden`, `toolShown`). Task 14 flips it.

## Rulings made in this plan

- **R1, diagrams:** an `<img>` from a `blob:` URL (`URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }))`), revoked on change and unmount. Not inline SVG, and not a data URL.
  - The SVG is drawn by Rust, but from layout JSON an assistant wrote, so its text labels are assistant-controlled.
  - An SVG loaded as an image runs no script, fires no handlers, and loads no external resources. So even a label that escapes Rust's encoding cannot reach `__TAURI_INTERNALS__`.
  - The CSP already allows `img-src 'self' data: blob:`, so nothing in `tauri.conf.json` changes.
  - Inline SVG would need a second, SVG-profile sanitiser beside `lib/markdown.ts`. It would also inherit the page's CSS, and one missed attribute would be script in the app's origin.
  - A data URL would work too. A blob keeps a large chart out of the DOM attribute and out of React's diffing.
  - The cost: the picture cannot follow theme tokens. Its colours are Phase 2's fixed palette (`skills/draw/palette.rs`). The frame around it uses `bg-surface-2 border-border`.
- **R2, documents:** read-only through the existing `MarkdownView` (`renderMarkdown`: marked, then DOMPurify). No second renderer. Local image links (`![x](journeys.svg)`) are stripped before rendering (`stripLocalImages`), because the diagram has its own panel and the link would only show a broken image.
- **R3, the rail:** the row goes in the `cases` group, after AI Bridge, and is added to `NO_SHORTCUT`, so switching Experimental on moves no one's Ctrl+number (AI Bridge stays mod+8, Auto Test mod+9; checked against `CASE_ITEMS` today). It gets no rail pill: the "Experimental" pill is on the title only (`TITLE_NOTES`). Basic mode never shows it (Phase 1's gate).
- **R4, layout:** a normal scrolling screen. It is **not** added to the full-height lists (`App.tsx` `<main>` class, `CaseScreens` wrapper class).
- **R5, questions:** shown as an inline panel pinned above the tabs, not modal. The person is often typing in the assistant's window when one arrives, and a modal would hide the documents they need for a review. A question that arrives while another screen is open raises one toast with an "Open" action.
- **R6, caching:** no `persistentQuery`. Workspace files are local and change under the assistant's hand, so they are read fresh (in-memory React Query, `staleTime: 0`), and nothing goes to disk. The chosen feature is a preference, stored like `prefs.ts` (`src/lib/generatorFeature.ts`), not in the cache.
- **R7, the PBI:** the screen reuses the context bar's current PBI (`pbi` prop, as every case screen does). It never blocks on one: only Send to queue and the `upload` line need it, and they say so.
- **R8, wiki search:** no webview wiki search exists today (only the MCP tool). Task 1 adds one thin command, `search_wiki_pages`, over the existing `AdoClient::search_wiki`. It is a read, and it is ungated like `search_pbis`.
- **R9, docs:** the help site must not name the screen while it is experimental. `/test case generator/i` joins `FORBIDDEN` in `docs-site/src/guard.test.ts`.
- **R10, the window's workspace view (Task 0):** Phase 2's `status` JSON lacks the title, inputs and files and gives `next` as a sentence when done and `blocked` as a map. Task 0 returns a typed `SkillWorkspaceView` built after the **same** `registry::status` call (`refresh`, `next_step`, `blocked`, `stage_files`, the registry's own fields). No state rule is written twice; `the_window_view_agrees_with_skill_status` pins it. The view carries no absolute path (`status`'s `workspace` key is left out): the webview never needs one. Panels take the generated types directly, because Task 0 shapes them for the screen; `model.ts` keeps the readers of file contents and of the publish payload.
- **R11, the organization:** every Task 0 command opens a workspace with `open_in(.., Some(org))`, so the window lists, reads and queues only the signed-in organization's workspaces. `organization` (and `project` for upload) come from the webview as every other command's do (`search_pbis` style), and the token is the signed-in account's (`get_fresh_token`).
- **R12, Send to queue is the person's yes:** Phase 2's `skill_upload` asks nothing (it writes the workspace's own `upload/pbi-<n>.json` and the registry). The webview `skill_upload` builds a `BridgeContext` whose `current_pbi` is the PBI on screen, so pressing the button for that PBI is the selection the route requires. Because the bridge's intake sink exists only while the bridge runs, the command itself emits `IntakeOutputPath` for the queued file; `useIntakeWatch` ignores a path it already follows, so the bridge's own announcement is harmless. A Module is required by the tool, so Send to queue shows `ModuleField`, prefilled from the workspace's module.
- **R13, command lines:** they follow the command's argument hint and the preamble's `--dir` rule. `setup "<path>" --wiki "<wiki>"` (a path needs its wiki), `setup --dir <feature>` (refresh), `analysis --dir <feature>`, `design --dir <feature>`, `upload <PBI id> --dir <feature>`.
- **R14, the wiki search's project:** the feature picker searches the **bridge's** project (`allProjects ? homeProject : project`), not the PBI's. `skill_setup` resolves a path in the bridge context's project, so a page from any other project would not be found. `CaseScreens` passes that value as the screen's `project`.
- **R15, one question:** `AskPanels` takes `ask: PendingAsk | null`, not a list. An ask with `feature: null` names no workspace and is answerable whatever feature is on screen. An ask for another feature is pointed at, never answered from this view.
- **R16, the wiki diff (owner decision, 2026-12-09):** every page a publish would create or change shows its line diff in the publish panel before the yes, in the queue's visual language (`StepDiffLines`: `+` on `bg-success/10 text-success`, `-` on `bg-danger/10 text-danger`, `±` on `bg-surface-2/60` with only the moved words marked by `inlineWordDiff`). A new page is all added lines. A page with `diff_omitted` shows a sentence instead. A publish whose payload cannot be read offers only "No": never a yes to something not shown. The diff gets its own task (Task 10) before AskPanels (Task 11), because `lineDiff` is a pure algorithm with its own tests and `WikiPageDiff` is one component; folding both into AskPanels would give that task three jobs.
- **R17, the diff's size bound:** `lineDiff` trims the common prefix and suffix, then runs an LCS on the middle only while `n × m ≤ 2,000,000` cells. Past that, the middle is shown as removed lines, then added lines (still correct, coarser). Rust already caps each side at 256 KiB, so this only bounds the worst case of many short lines.
- **R18, the asking switch:** `SCREEN_READY` flips to `true` in Task 14, the registration task, as its own step. Before Task 14 no person can open the screen, so flipping earlier would offer tools whose questions no window could answer: the exact state the flag exists to prevent. Only the constant (Rust and its TS mirror) and the tests that pinned "held back" change. Every function that takes the flag as a parameter keeps its "no screen" branch and its tests.
- **R19, query keys carry the organization:** `["skill-workspaces", org]`, `["skill-status", org, feature]`, `["skill-file", org, feature, path]`, `["skill-ask"]`. A switch of organization never shows the last one's workspace. Event invalidation matches the feature at index 2.

## Global Constraints

- Colours come from theme tokens only (`text-text`, `text-muted`, `text-faint`, `bg-surface`, `bg-surface-2`, `border-border`, `text-success`, `text-warning`, `text-danger`, `text-accent`, `bg-accent-soft`, ..., with opacity modifiers as `StepDiffLines` uses them). Never hardcode one; the gate checks it.
- Icons come from `src/lib/actionIcons.ts` (`<IconX aria-hidden />`), named for what the button does.
  - A new intent gets a new alias, even when the lucide picture is already exported under another name. This plan adds one: `ListPlus as IconSendToQueue`.
  - No `className` sizes on button icons.
- `tests/ui-consistency.test.ts` is a gate: never weaken it. No button label or aria-label ends in `…` or `...`.
- One job per file. Frontend tests go in `tests/`, mirroring `src/` (`tests/screens/TestCaseGenerator/*.test.tsx`, `tests/lib/*.test.ts`). Rust tests go in `src-tauri/tests/suite/`, one module per file, with a `mod` line in `suite/main.rs`; never a `#[cfg(test)]` module.
- `src/bindings.ts` is generated: `cd src-tauri && cargo test --test bindings`. Never hand-edit it. Tasks 0 and 1 regenerate it; Task 15 checks it is current.
- Caching only through `src/lib/cache.ts` (webview) and `src-tauri/src/cache/` (Rust). This plan adds no cache (R6).
- Wording: plain, short sentences. Say "Auto Test", never "Auto Run". Never name the Settings unlock. User-facing errors name no URL: show the command's error string as Rust gave it, and never a transport `toString()`.
- No HTTP DELETE anywhere, and no PUT outside `ado/wiki_write.rs`. This plan adds no network call of its own except Task 1's search POST. `.delete(` must not appear, even in comments.
- Skill files are data: nothing here runs one. The screen reads workspace files as text and shows diagrams as images.
- Run one npm or cargo command at a time, and wait for it. The machine is shared. Never set `CARGO_TARGET_DIR` or `--target-dir`.
- Commits use a Bash heredoc: `git commit -F - <<'EOF' ... EOF`, ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Confirm with `git log -1`. Work on `feat/skills-generator`, never `main`.
- `tests/App.test.tsx` is slow and has a documented load flake. A single failure there that passes on a re-run is that flake; two different failures are not.

## Review Focus

1. **Diagram SVG never becomes DOM.** No `<svg>` from a workspace file is ever in the document; the only path is an `<img>` with a `blob:` URL. Pinned by Task 4 `the diagram is an image from a blob, never inline markup`.
2. **No question is answered without a press.** Rendering, re-rendering on events, or switching features must never call `skill_ask_answer`. "No" sends `{ yes: false, text: null }`. A question for another feature is pointed at, but cannot be answered from this feature's view. Pinned by Task 11 `nothing is answered until a button is pressed` and `another feature's question is pointed at, never answered here`.
3. **No wiki yes without its diff.** Every `create` or `update` page of a publish question shows its diff (or the too-large sentence) in the panel that holds the yes; an unreadable payload offers only No. Pinned by Task 11 `the publish question shows every page's changes before the yes` and `a publish question whose details cannot be read offers only No`, and Task 10's diff tests.
4. **Experimental off really hides it, and moves no shortcut.** The row is absent while Experimental is off. With it on, the row has no Ctrl+number and AI Bridge / Auto Test keep theirs. A saved `test-case-generator` tab leaves for Manual Entry once both settings have loaded with Experimental off, and never before. Pinned by Task 14 `the generator row follows Experimental and takes no Ctrl number`, `a saved generator tab leaves when Experimental is off`, `a saved generator tab waits for the settings`.
5. **The stage table never offers a blocked step.** A step in `blocked` shows its reason and no copyable line; the `next` step is marked. Pinned by Task 5 `a blocked step shows its reason and offers no command`.
6. **Refreshes are scoped.** `SkillWorkspaceChanged { feature: "a" }` re-reads feature `a`'s status and files, plus the workspace list, and never feature `b`'s. `SkillAskChanged` re-reads the waiting question. Pinned by Task 13 `a workspace event re-reads only that feature`.
7. **Task 0 is a wrapper, not a second implementation.** Its view agrees with `skill_status`, its upload writes exactly what the tool writes, its file read refuses anything outside the workspace, and every command starts with `require()`. Pinned by Task 0's suite tests.
8. **The asking switch loosens only itself.** After Task 14, `ask_user`, `skill_publish` and the command are offered with Experimental on and Basic mode off, and still hidden otherwise; a switched-off tool stays off; publish and upload are still never auto-allowed. Pinned by the Task 14 Step 5 test list.

---

### Task 0: webview commands for the workspace (Rust) and bindings

**Files:**
- Create: `src-tauri/src/skills/workspace/view.rs` (one job: the window's read-only view of the workspaces, and the upload answer as a typed view)
- Modify: `src-tauri/src/skills/workspace/mod.rs` (`pub mod view;`)
- Create: `src-tauri/src/commands/skill_workspace.rs` (the four commands)
- Modify: `src-tauri/src/commands/mod.rs` (`pub mod skill_workspace;`, beside `pub mod skill_ask;`)
- Modify: `src-tauri/src/lib.rs` (register the four after `skill_ask::skill_ask_answer`, around line 442)
- Regenerate: `src/bindings.ts`
- Modify: `src-tauri/tests/suite/skill_upload.rs` (make `PBI`, `MODULE`, `ctx`, `two_cases`, `workspace`, `mock_pbi` and `read_queue` `pub(crate)`; no other change)
- Modify: `src-tauri/tests/suite/skill_draw_entry.rs` (make `junction` `pub(crate)`; no other change)
- Create: `src-tauri/tests/suite/skill_workspace_commands.rs`; Modify: `src-tauri/tests/suite/main.rs` (`mod skill_workspace_commands;`, in alphabetical place among the `skill_*` lines)
- Test (TS): `tests/screens/TestCaseGenerator/workspaceCommands.test.ts`

**Interfaces (Rust):**

```rust
// skills/workspace/view.rs. Every struct derives Debug, Clone, PartialEq, Serialize, specta::Type.
pub struct SkillWorkspaceSummary { pub feature: String, pub title: String, pub feature_path: String }
pub struct SkillStageView { pub state: String, pub because: Option<String> }
pub struct SkillBlockedStep { pub step: String, pub reason: String }
pub struct SkillInputView { pub kind: String, pub page: String, pub file: String, pub version: Option<String> }
pub struct SkillWorkspaceView {
    pub feature: String,           // the folder name
    pub title: String,             // setup::leaf(&reg.wiki.feature_path)
    pub feature_path: String,      // reg.wiki.feature_path
    pub wiki: String,              // reg.wiki.wiki, for the setup line
    pub requirement_only: bool,
    pub analysis: SkillStageView,
    pub design: SkillStageView,
    pub upload: SkillStageView,    // because: always None
    pub upload_pbi: Option<i32>,   // reg.stages.upload.pbi
    pub next: Option<String>,      // registry::next_step: "analysis" | "design" | "upload"; None when all done
    pub blocked: Vec<SkillBlockedStep>, // registry::blocked, in its map order (design, upload)
    pub inputs: Vec<SkillInputView>,    // reg.inputs
    pub files: Vec<String>,        // per STAGES spec: stage_files pages then attachments, as "<folder>/<name>"
    pub module: Option<String>,    // reg.module
    pub note: Option<String>,      // status's "note" (an unreadable test-cases.json)
}
pub struct SkillUploadView { pub done: bool, pub queued: u32, pub waiting: u32, pub ado_ids_text: String, pub notes: Vec<String> }
/// Not specta: the queued file stays in Rust (R10, no local path to the webview).
pub struct UploadOutcome { pub view: SkillUploadView, pub file: Option<String> }

pub const BAD_PATH: &str = "That is not a file inside the workspace.";
pub const NO_FILE: &str = "That workspace file does not exist.";
pub const TOO_BIG: &str = "That workspace file is too big to show.";
pub const NOT_TEXT: &str = "That workspace file could not be read as text.";
pub const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

pub fn workspaces_in(work_root: &Path, org: &str) -> Vec<SkillWorkspaceSummary>;
pub fn status_in(work_root: &Path, org: &str, feature: &str) -> Result<SkillWorkspaceView, String>;
pub fn file_in(work_root: &Path, org: &str, feature: &str, path: &str) -> Result<String, String>;
pub async fn upload_in(ctx: &BridgeContext, c: &AdoClient, work_root: &Path, feature: &str, module: Option<&str>)
    -> Result<UploadOutcome, String>;
```

- `workspaces_in`: `read_dir(work_root)` (a missing root is an empty list). For each entry whose name passes `valid_feature`, `open_in(work_root, name, Some(org))`; `Ok` becomes a summary, any `Err` is skipped (a 500 is logged with `applog::warn`, folder name only). Sorted by title, then feature.
- `status_in`: `open_in(work_root, feature, Some(org)).map_err(|(_, m)| m)?`, then `let out = registry::status(&dir, &mut reg)` (it refreshes the states in memory; the registry file is not written, exactly as `skill_status_in` without `check_wiki`). The states come from `reg.stages` after that call; `because` is the stage's `stale` when its state is `"stale"` (status's own rule); `requirement_only` and `note` are read from `out`.
- `file_in`: `fs_safe::safe_entry(path)` → `None` or no parts → `Err(BAD_PATH)`. Then `open_in(.., Some(org))`, `join_no_links(&dir, &parts)` (its sentence on a link), `read_capped(&p, MAX_FILE_BYTES)`: `Ok(Some(t))` → `t`; `Ok(None)` → `NO_FILE`; `TooLarge` → `TOO_BIG`; `NotText | Io` → `NOT_TEXT`.
- `upload_in`: body `{"feature": feature, "pbi": ctx.current_pbi's id, "module": module}`, then `upload::skill_upload_in(ctx, c, work_root, &body)`. A 200 becomes the view (`done` from `done`; `queued`/`waiting` default 0; `notes` = whichever of `removed_note`, `changed_note`, `same_title_note`, `unlinked_note` are present, in that order) and `file` from `file`. Any other status becomes `Err(<the answer's "error">)`, or "That could not be done. Settings → Logs has the details." when it has none.

```rust
// commands/skill_workspace.rs
#[tauri::command] #[specta::specta]
pub async fn skill_workspaces(organization: String) -> Result<Vec<SkillWorkspaceSummary>, String>;
#[tauri::command] #[specta::specta]
pub async fn skill_workspace_status(organization: String, feature: String) -> Result<SkillWorkspaceView, String>;
#[tauri::command] #[specta::specta]
pub async fn skill_workspace_file(organization: String, feature: String, path: String) -> Result<String, String>;
#[tauri::command] #[specta::specta]
pub async fn skill_upload(app: tauri::AppHandle, organization: String, project: String, feature: String,
    pbi: crate::ai_bridge::CurrentPbi, module: Option<String>) -> Result<SkillUploadView, String>;
```

- Every body's first statement is `crate::experimental::require()?;`, then `let root = crate::skills::runtime::work_root()?;` (the same root the bridge routes use).
- The three reads run their `_in` function in `tokio::task::spawn_blocking`; a join failure is logged and answered "That could not be done. Settings → Logs has the details."
- `skill_upload`: `get_fresh_token(&app).await` (an `AdoError` becomes `workspace::common::ado_text(&e).1`), `AdoClient::new(token)`, `BridgeContext { org: organization, project, current_pbi: Some(pbi), ..Default::default() }`, then `upload_in(&ctx, &client, &root, &feature, module.as_deref())`. When `file` is `Some` and `queued + waiting > 0`, emit `crate::events::IntakeOutputPath { path: file }` (R12). Return the view.
- TS (generated): `commands.skillWorkspaces(organization)`, `commands.skillWorkspaceStatus(organization, feature)`, `commands.skillWorkspaceFile(organization, feature, path)`, `commands.skillUpload(organization, project, feature, pbi, module)`, each `Promise<Result<_, string>>`; types `SkillWorkspaceSummary`, `SkillWorkspaceView`, `SkillStageView`, `SkillBlockedStep`, `SkillInputView`, `SkillUploadView`.

- [ ] **Step 1: write the failing Rust tests** in `suite/skill_workspace_commands.rs`. They use `skill_upload`'s helpers (`workspace(root, &two_cases())` makes folder `feature`, org `org`, feature page `/Feature`, design published) and `skill_draw_entry::junction`. Tests that set Experimental take `crate::serial::app_settings()` and restore it with a drop guard, as `skill_gating.rs` does.

| Test | Assertions |
|---|---|
| `every_workspace_command_starts_with_the_experimental_check` | Reads `src/commands/skill_workspace.rs`. Exactly 4 `#[tauri::command]`s; the first statement inside each `pub async fn` body is `crate::experimental::require()?;`. |
| `the_commands_refuse_while_experimental_is_off` | Experimental off: `skill_workspaces("org".into())`, `skill_workspace_status("org".into(), "feature".into())` and `skill_workspace_file("org".into(), "feature".into(), "x".into())` each `== Err(NOT_ON.to_string())`. |
| `the_window_view_agrees_with_skill_status` | `status_in(root, "org", "feature")` against `skill_status_in(None, root, "org", "/skills/status?feature=feature")`: `analysis.state`, `design.state`, `upload.state` equal the JSON's; `next == Some(json["next"])` (here `"analysis"`); `blocked` holds the same steps and sentences as the JSON's map; `feature == "feature"`, `feature_path == "/Feature"`, `title == "Feature"`, `wiki == "HRM.wiki"`; `files` contains `"test-design/test-cases.json"`. The registry file's bytes are unchanged by the call. |
| `the_list_holds_only_this_organizations_workspaces` | `workspaces_in(root, "org")` is `[SkillWorkspaceSummary { feature: "feature", title: "Feature", feature_path: "/Feature" }]`; `workspaces_in(root, "other")` is empty; `status_in(root, "other", "feature") == Err(OTHER_ORG)`. |
| `the_list_skips_what_is_not_a_workspace` | Beside the workspace: a folder `Not Valid`, a folder `empty` with no registry, a plain file `loose`, a folder `broken` with `phx-test-case-generation.json` = `"{"`. The list is only `feature`. A missing root lists nothing. |
| `a_workspace_file_is_read_as_text` | `file_in(root, "org", "feature", "test-design/test-cases.json")` equals the written text; so does `"test-design\\test-cases.json"`. A missing file is `Err(NO_FILE)`; a file of 4 MiB + 1 byte is `Err(TOO_BIG)`; bytes `[0xff, 0xfe, 0x00]` are `Err(NOT_TEXT)`. |
| `a_path_outside_the_workspace_is_refused` | For each of `""`, `"/"`, `".."`, `"../x"`, `"..\\x"`, `"test-design/../../x"`, `"/etc/hosts"`, `"\\x"`, `"C:/Windows/win.ini"`, `"C:x"`, `"CON"`, `"x."`: `file_in(..) == Err(BAD_PATH)`. A file written beside `root` (`root/../secret.txt`) is never returned. |
| `a_file_through_a_junction_is_not_read` | `junction(dir/"test-analysis", outside)` with `outside/test-analysis.md` present: `file_in(.., "test-analysis/test-analysis.md")` is `Err` with the `join_no_links` link sentence, and is not the outside file's text. |
| `the_window_queues_exactly_what_the_tool_queues` | Two temp roots, each `workspace(root, &two_cases())`; one `mock_pbi(&[])`. Route: `skills_upload_in(&ctx(PBI), Some(&c), root_a, &body)` with `module: MODULE`. Window: `upload_in(&ctx(PBI), &c, root_b, "feature", Some(MODULE))`. `read_queue(dir_a) == read_queue(dir_b)`; `view.queued == 2`, `view.done == false`; `file` ends with `format!("pbi-{PBI}.json")`. The two registries' `stages.upload` are equal. |
| `send_to_queue_without_a_module_says_what_the_tool_says` | No module in the request or the registry: `upload_in(..) == Err(MODULE_NEEDED.to_string())`, and no `upload/` folder was made. |

- [ ] **Step 2: write the failing TS wire test**

```ts
// tests/screens/TestCaseGenerator/workspaceCommands.test.ts
// The screen's four workspace commands: their wire names and arguments.
test("the workspace commands carry the organization and the feature", async () => {
  const calls: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => { calls.push({ cmd, args }); return cmd === "skill_workspaces" ? [] : null; });
  await commands.skillWorkspaces("acme");
  await commands.skillWorkspaceStatus("acme", "leave");
  await commands.skillWorkspaceFile("acme", "leave", "test-analysis/test-analysis.md");
  await commands.skillUpload("acme", "HR", "leave", { id: 42, title: "Leave", project: "HR" }, null);
  expect(calls).toEqual([
    { cmd: "skill_workspaces", args: { organization: "acme" } },
    { cmd: "skill_workspace_status", args: { organization: "acme", feature: "leave" } },
    { cmd: "skill_workspace_file", args: { organization: "acme", feature: "leave", path: "test-analysis/test-analysis.md" } },
    { cmd: "skill_upload", args: { organization: "acme", project: "HR", feature: "leave", pbi: { id: 42, title: "Leave", project: "HR" }, module: null } },
  ]);
});
```

- [ ] **Step 3: run them, and expect failures**: `cd src-tauri && cargo test --test suite skill_workspace_commands::` (does not compile), then `npx vitest run tests/screens/TestCaseGenerator/workspaceCommands.test.ts` (`commands.skillWorkspaces is not a function`).
- [ ] **Step 4: implement** `view.rs`, the commands, the module lines and the registration. Make the helpers `pub(crate)` in the two suites.
- [ ] **Step 5: regenerate the bindings**: `cd src-tauri && cargo test --test bindings`. Confirm with `git diff --stat src/bindings.ts` that only the four commands and six types were added. The token-shape check in `tests/bindings.rs` must still pass.
- [ ] **Step 6: run, one at a time, and expect a pass**: `cargo test --test suite skill_workspace_commands::`, `cargo test --test suite skill_upload::`, `cargo test --test suite skill_draw_entry::`, `cargo test --test suite ado::` (DELETE/PUT and network-error scans), then `npx vitest run tests/screens/TestCaseGenerator/workspaceCommands.test.ts`.
- [ ] **Step 7: commit**

```bash
git add src-tauri/src/skills/workspace/view.rs src-tauri/src/skills/workspace/mod.rs src-tauri/src/commands/skill_workspace.rs src-tauri/src/commands/mod.rs src-tauri/src/lib.rs src/bindings.ts src-tauri/tests/suite/skill_workspace_commands.rs src-tauri/tests/suite/main.rs src-tauri/tests/suite/skill_upload.rs src-tauri/tests/suite/skill_draw_entry.rs tests/screens/TestCaseGenerator/workspaceCommands.test.ts
git commit -F - <<'EOF'
feat(v2): webview commands for the skill workspace: list, view, file, send to queue

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
git log -1
```

---

### Task 1: `search_wiki_pages` command (Rust) and bindings

**Files:**
- Modify: `src-tauri/src/commands/discovery.rs` (add the command beside `search_pbis`)
- Modify: `src-tauri/src/lib.rs` (register `discovery::search_wiki_pages` beside `discovery::search_pbis_all`, around line 147)
- Regenerate: `src/bindings.ts` (`WikiHit` already derives `specta::Type`; it enters the bindings with this command)
- Test: `tests/screens/TestCaseGenerator/wikiSearch.test.ts`

**Interfaces:**
- Produces (Rust), mirroring `search_pbis` exactly:
  ```rust
  /// The project's wiki pages matching `query`, for the Test Case Generator's
  /// feature page picker. A read-only search POST, like `search_pbis`' WIQL.
  #[tauri::command]
  #[specta::specta]
  pub async fn search_wiki_pages(
      app: tauri::AppHandle,
      organization: String,
      project: String,
      query: String,
  ) -> Result<Vec<ado::WikiHit>, ado::AdoError>
  ```
  The body is `get_fresh_token(&app).await?`, then `ado::AdoClient::new(token).search_wiki(&organization, &project, &query, 20).await`.
- Produces (TS, generated): `commands.searchWikiPages(organization, project, query): Promise<Result<WikiHit[], AdoError>>`; `WikiHit = { file_name, path, wiki_name, wiki_id, project, highlights }`.

- [ ] **Step 1: write the failing test**

```ts
// tests/screens/TestCaseGenerator/wikiSearch.test.ts
// The feature page picker searches the wiki through its own command, scoped
// to one project, and gets WikiHit rows back.
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, expect, test } from "vitest";
import { commands } from "../../../src/bindings";

afterEach(() => clearMocks());

test("searchWikiPages asks Rust for one project's pages", async () => {
  const calls: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    return [{ file_name: "Leave.md", path: "/HR/Leave", wiki_name: "HR.wiki", wiki_id: "w1", project: "HR", highlights: "" }];
  });
  const r = await commands.searchWikiPages("acme", "HR", "leave");
  expect(calls).toEqual([{ cmd: "search_wiki_pages", args: { organization: "acme", project: "HR", query: "leave" } }]);
  expect(r).toEqual({ status: "ok", data: [expect.objectContaining({ path: "/HR/Leave", wiki_name: "HR.wiki" })] });
});
```

- [ ] **Step 2: run it, and expect a failure**: `npx vitest run tests/screens/TestCaseGenerator/wikiSearch.test.ts`. It fails because `commands.searchWikiPages is not a function`.
- [ ] **Step 3: implement** the command above, and register it in `lib.rs`.
- [ ] **Step 4: regenerate the bindings**: `cd src-tauri && cargo test --test bindings`. Confirm that `src/bindings.ts` gained `searchWikiPages` and `WikiHit` and nothing unrelated changed (`git diff --stat src/bindings.ts`).
- [ ] **Step 5: run it, and expect a pass**: `npx vitest run tests/screens/TestCaseGenerator/wikiSearch.test.ts`. Then run `cd src-tauri && cargo test --test suite ado::` (the source scans: no new DELETE or PUT, no `reqwest::Client::new()`).
- [ ] **Step 6: commit**

```bash
git add src-tauri/src/commands/discovery.rs src-tauri/src/lib.rs src/bindings.ts tests/screens/TestCaseGenerator/wikiSearch.test.ts
git commit -F - <<'EOF'
feat(v2): search_wiki_pages command for the Test Case Generator's feature picker

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
git log -1
```

---

### Task 2: `model.ts`, the screen's pure readers and wording

**Files:**
- Create: `src/screens/TestCaseGenerator/model.ts`
- Test: `tests/screens/TestCaseGenerator/model.test.ts`

**Interfaces (all exported from `model.ts`):**
```ts
export const SKILL_NAME = "phx-test-case-generation";
export type Step = "setup" | "analysis" | "design" | "upload";
export type StageTone = "muted" | "accent" | "success" | "warning";

/** Wording and tone of a stage state (SkillStageView.state), for the table's pill. */
export function stageLabel(state: string, upload?: boolean): { text: string; tone: StageTone };
// pending -> "Not started"/muted, drafted -> "Drafted"/accent, published -> "Published"/success,
// stale -> "Out of date"/warning, done -> "Done"/success. With upload: stale -> "Partly uploaded"/warning.
// Any other string -> { text: state, tone: "muted" }.

/** The line the person pastes into the assistant (R13). */
export function commandLine(
  step: Step,
  ctx: { feature?: string; featurePath?: string; wiki?: string; pbiId?: number | null },
): string | null;
// setup with featurePath and wiki -> `/tcm:generate-test-cases setup "<featurePath>" --wiki "<wiki>"`
// setup with feature only        -> `/tcm:generate-test-cases setup --dir <feature>`   (refresh)
// analysis -> `/tcm:generate-test-cases analysis --dir <feature>`
// design   -> `/tcm:generate-test-cases design --dir <feature>`
// upload   -> `/tcm:generate-test-cases upload <pbiId> --dir <feature>`
// null when what the line needs is missing.

/** Journey charts in drawing order: journeys.svg, or journeys-1.svg, journeys-2.svg ... (Phase 2 draws journeys.svg). */
export function journeyCharts(files: string[]): string[];

export type EdgeCase = { no: string; journey: string; text: string; uacs: string; kind: string };
/** Rows of every "#### Edge cases" table in test-analysis.md, each tagged with the "### " journey heading above it. */
export function edgeCases(md: string): EdgeCase[];

export type QuestionRow = { no: string; question: string; owner: string; status: string };
/** Rows of the "## Summary" table in questions-and-answers.md. */
export function questionRows(md: string): QuestionRow[];

/** Removes markdown images whose target is a bare local file name (no scheme, no leading "/"). */
export function stripLocalImages(md: string): string;

export type DesignCase = {
  id: string; title: string; type: string; priority: number | null; technique: string;
  topic: string;              // the topic path, joined with " / "
  preconditions: string[]; steps: { do: string; expect: string }[]; ado: number | null;
};
export type DesignRead =
  | { ok: true; title: string; commonPreconditions: string[]; cases: DesignCase[] }
  | { ok: false; error: string };
/** Reads test-design/test-cases.json, walking topics -> children -> ... -> cases at any depth. Never throws. */
export function readDesign(json: string): DesignRead;
// A parse failure gives { ok: false, error: "test-cases.json could not be read: <JSON.parse message>" }.

/** A design case in the shape View Test Cases' row draws (TestCaseFull), plus what the row shows in place of "#id". */
export function toCaseRow(c: DesignCase, common: string[]): { full: TestCaseFull; idLabel: string; meta: string };
// full.id = c.ado ?? 0; steps map do->action, expect->expected; preconditions = common + own, one "- " line each;
// priority = c.priority; tags/module_value/steps_xml = ""; step_ids = []; automation_status = "".
// idLabel = "TC01", or "TC01 · #1234" with an ADO id. meta = "P2 · positive · 3 steps" (the priority part only when there is one).

export type PublishPage = {
  file: string; path: string; action: "create" | "update" | "unchanged";
  newText: string | null; oldText: string | null; omitted: string | null;
};
export type PublishView = {
  stage: string;
  parent: { path: string; action: "exists" | "create" };
  pages: PublishPage[];
  attachments: { file: string; name: string; action: "upload" | "keep" }[];
  loose: string[];
  comment: { task: number; title: string | null; type: string | null; text: string } | null;
};
/** The publish question's payload (Phase 2's dry run). Null when it is not that shape: a page without a
 *  string path or a known action, or no pages array. Never throws. */
export function readPublishPlan(payload: unknown): PublishView | null;
```

- [ ] **Step 1: write the failing tests**

```ts
// tests/screens/TestCaseGenerator/model.test.ts
import { expect, test } from "vitest";
import {
  commandLine, edgeCases, journeyCharts, questionRows, readDesign, readPublishPlan, stageLabel, stripLocalImages, toCaseRow,
} from "../../../src/screens/TestCaseGenerator/model";

test("each state reads as a plain word with its tone", () => {
  expect(stageLabel("pending")).toEqual({ text: "Not started", tone: "muted" });
  expect(stageLabel("stale")).toEqual({ text: "Out of date", tone: "warning" });
  expect(stageLabel("stale", true)).toEqual({ text: "Partly uploaded", tone: "warning" });
  expect(stageLabel("done", true)).toEqual({ text: "Done", tone: "success" });
  expect(stageLabel("odd")).toEqual({ text: "odd", tone: "muted" });
});

test("command lines follow the command's hint and the --dir rule", () => {
  expect(commandLine("setup", { featurePath: "/HR/Leave", wiki: "HR.wiki" }))
    .toBe('/tcm:generate-test-cases setup "/HR/Leave" --wiki "HR.wiki"');
  expect(commandLine("setup", { featurePath: "/HR/Leave" })).toBeNull();
  expect(commandLine("setup", { feature: "leave" })).toBe("/tcm:generate-test-cases setup --dir leave");
  expect(commandLine("analysis", { feature: "leave" })).toBe("/tcm:generate-test-cases analysis --dir leave");
  expect(commandLine("upload", { feature: "leave", pbiId: 42 })).toBe("/tcm:generate-test-cases upload 42 --dir leave");
  expect(commandLine("upload", { feature: "leave", pbiId: null })).toBeNull();
  expect(commandLine("setup", {})).toBeNull();
});

test("journey charts come in drawing order", () => {
  expect(journeyCharts(["test-analysis/journeys-2.svg", "test-analysis/journeys.json", "test-analysis/journeys-10.svg", "test-analysis/journeys-1.svg"]))
    .toEqual(["test-analysis/journeys-1.svg", "test-analysis/journeys-2.svg", "test-analysis/journeys-10.svg"]);
  expect(journeyCharts(["test-analysis/journeys.svg"])).toEqual(["test-analysis/journeys.svg"]);
});

const ANALYSIS = `### Apply for leave
1. Open the form (UAC 1.1)
#### Edge cases
| No. | Edge case | UACs | Derived or stated |
|---|---|---|---|
| EC1 | No leave balance left. | UAC 1.2 | Stated |
### Cancel leave
#### Edge cases
| No. | Edge case | UACs | Derived or stated |
|---|---|---|---|
| EC2 | Cancelled after approval. | UAC 2.1 | Derived |`;

test("edge cases are read from every journey's table", () => {
  expect(edgeCases(ANALYSIS)).toEqual([
    { no: "EC1", journey: "Apply for leave", text: "No leave balance left.", uacs: "UAC 1.2", kind: "Stated" },
    { no: "EC2", journey: "Cancel leave", text: "Cancelled after approval.", uacs: "UAC 2.1", kind: "Derived" },
  ]);
  expect(edgeCases("no tables here")).toEqual([]);
});

test("the questions summary is read row by row", () => {
  const md = `## Summary\n\n| No. | Question | For | Status |\n|---|---|---|---|\n| Q1 | Is half a day allowed? | BA | Open |\n\n## For the BA\n| Q9 | not in summary | BA | Open |`;
  expect(questionRows(md)).toEqual([{ no: "Q1", question: "Is half a day allowed?", owner: "BA", status: "Open" }]);
});

test("local image links are dropped, web ones kept", () => {
  expect(stripLocalImages("A\n![User journeys](journeys.svg)\nB ![x](https://example.com/a.png)"))
    .toBe("A\n\nB ![x](https://example.com/a.png)");
});

const DESIGN = JSON.stringify({
  title: "Test design: Leave",
  common_preconditions: ["Leave module is on."],
  topics: [{ label: "Apply", children: [{ label: "Form", cases: [
    { id: "TC01", type: "positive", priority: 2, title: "Form opens", technique: "Requirement check",
      preconditions: ["Signed in as an employee."], steps: [{ do: "Open Leave.", expect: "The form opens." }], ado: 1234 },
  ] }] }],
});

test("design cases are found at any depth, with their topic path", () => {
  const r = readDesign(DESIGN);
  if (!r.ok) throw new Error(r.error);
  expect(r.commonPreconditions).toEqual(["Leave module is on."]);
  expect(r.cases).toEqual([expect.objectContaining({ id: "TC01", topic: "Apply / Form", ado: 1234, priority: 2 })]);
});

test("a broken test-cases.json is a sentence, not a crash", () => {
  const r = readDesign("{ nope");
  expect(r.ok).toBe(false);
  if (!r.ok) expect(r.error).toMatch(/^test-cases\.json could not be read: /);
});

test("a design case becomes a View Test Cases row", () => {
  const r = readDesign(DESIGN);
  if (!r.ok) throw new Error(r.error);
  const row = toCaseRow(r.cases[0], r.commonPreconditions);
  expect(row.idLabel).toBe("TC01 · #1234");
  expect(row.meta).toBe("P2 · positive · 1 steps");
  expect(row.full.id).toBe(1234);
  expect(row.full.steps).toEqual([{ action: "Open Leave.", expected: "The form opens." }]);
  expect(row.full.preconditions).toBe("- Leave module is on.\n- Signed in as an employee.");
});

const DRY = {
  dry_run: true, stage: "analysis",
  parent_page: { path: "/HR/Leave/Test Analysis", action: "create" },
  attachments: [{ file: "test-analysis/journeys.svg", name: "journeys-1a2b.svg", action: "upload", n: 1 }],
  pages: [
    { file: "test-analysis/test-analysis.md", path: "/HR/Leave/Test Analysis/Test analysis", action: "create", new_text: "# A\nB", old_text: null, diff_omitted: null },
    { file: "test-analysis/questions-and-answers.md", path: "/HR/Leave/Test Analysis/Questions and answers", action: "update", new_text: null, old_text: null, diff_omitted: "too large to show the changes" },
  ],
  links_left_as_they_are: [], comment: { task: 77, title: "Analyse leave", type: "Task", text: "Test analysis published." },
  changed: true, wiki: { project: "HR", wiki: "HR.wiki", parent_page: "/HR/Leave/Test Analysis" },
};

test("the publish dry run is read page by page", () => {
  const v = readPublishPlan(DRY);
  expect(v?.parent).toEqual({ path: "/HR/Leave/Test Analysis", action: "create" });
  expect(v?.pages[0]).toEqual({ file: "test-analysis/test-analysis.md", path: "/HR/Leave/Test Analysis/Test analysis", action: "create", newText: "# A\nB", oldText: null, omitted: null });
  expect(v?.pages[1].omitted).toBe("too large to show the changes");
  expect(v?.attachments).toEqual([{ file: "test-analysis/journeys.svg", name: "journeys-1a2b.svg", action: "upload" }]);
  expect(v?.comment).toEqual({ task: 77, title: "Analyse leave", type: "Task", text: "Test analysis published." });
});

test("a payload that is not the dry run reads as null", () => {
  expect(readPublishPlan(null)).toBeNull();
  expect(readPublishPlan({ pages: "x" })).toBeNull();
  expect(readPublishPlan({ ...DRY, pages: [{ path: 3, action: "create" }] })).toBeNull();
  expect(readPublishPlan({ ...DRY, pages: [{ path: "/p", action: "remove" }] })).toBeNull();
});
```

- [ ] **Step 2: run them, and expect failures**: `npx vitest run tests/screens/TestCaseGenerator/model.test.ts` (the module is missing).
- [ ] **Step 3: implement** `model.ts` to the interfaces above.
  - Table rows are split on `|`, trimmed, with the outer empty cells dropped.
  - `edgeCases` only reads rows under a `#### Edge cases` heading, until the next heading.
  - `questionRows` only reads under `## Summary`, until the next `## `.
  - `readDesign` treats any missing field as empty (`""`, `[]`, `null`) rather than throwing.
  - `readPublishPlan` reads `parent_page` (missing → `{ path: "", action: "exists" }`), `attachments` and `links_left_as_they_are` leniently (bad entries dropped), and `comment` (`null` unless `task` is a number and `text` a string). Only the pages are strict, because they are what the yes is given to.
- [ ] **Step 4: run them, and expect a pass**, then run `npx tsc --noEmit`.
- [ ] **Step 5: commit** (`feat(v2): Test Case Generator model: stage wording, command lines, workspace and publish readers`, same heredoc form and trailer as Task 0).

---

### Task 3: View Test Cases' row, moved out and made reusable

**Files:**
- Create: `src/screens/ViewCases/ViewRow.tsx` (a pure move of `ViewRow` out of `src/screens/ViewCases/index.tsx`, lines 55-139: the memo, its doc comment and its imports)
- Modify: `src/screens/ViewCases/index.tsx` (`import { ViewRow } from "./ViewRow"`)
- Modify: `src/screens/ViewCases/CaseDetail.tsx` (`onSaveNote` becomes optional)
- Test: `tests/screens/ViewCases/ViewRow.test.tsx`

**Interfaces:**
- `export const ViewRow` keeps every current prop, and gains two optional ones (absent means exactly today's behaviour):
  ```ts
  idLabel?: string;   // shown instead of `#${c.id}`; the expand button's name becomes `Expand ${idLabel}`
  meta?: string;      // shown instead of `${c.steps.length} steps · ${c.automation_status}`
  // onComment and onSaveNote become optional. Without onSaveNote the row passes none to CaseDetail.
  ```
- `CaseDetail({ c, note, onSaveNote }: { c: TestCaseFull; note: string; onSaveNote?: (text: string) => void })`: with no `onSaveNote`, the whole local-comment block (the bottom `border-t` div) is not drawn.
- `onToggleOpen(id)` still receives `c.id`. A caller whose cases share an id (Task 9: un-uploaded design cases are all `0`) passes a per-row closure that ignores the argument.

- [ ] **Step 1: do the pure move first.** Cut `ViewRow` into `ViewRow.tsx` unchanged, with a named export, and import it back.
  - Run `npx vitest run tests/screens/ViewCases.test.tsx`: green, with no assertion changed.
  - Commit: `refactor(v2): move View Test Cases' row into its own file`.
- [ ] **Step 2: write the failing test**

```tsx
// tests/screens/ViewCases/ViewRow.test.tsx
// The row View Test Cases draws, reused by the Test Case Generator for cases
// that have no work item yet: a label instead of "#id", its own summary,
// and no local comment.
import { fireEvent, render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import type { TestCaseFull } from "../../../src/bindings";
import { ViewRow } from "../../../src/screens/ViewCases/ViewRow";

const c = {
  id: 0, title: "Form opens", tags: "", automation_status: "", steps: [{ action: "Open Leave.", expected: "The form opens." }],
  step_ids: [], steps_xml: "", module_value: "", preconditions: "", priority: 2,
} as unknown as TestCaseFull;
const noop = () => {};

test("a label and a summary replace the id and the status, and no comment is offered", () => {
  render(
    <ul>
      <ViewRow c={c} selected={false} open note="" idLabel="TC01" meta="P2 · positive · 1 steps" onCardClick={noop} onToggleOpen={noop} />
    </ul>,
  );
  expect(screen.getByText("TC01")).toBeInTheDocument();
  expect(screen.queryByText("#0")).not.toBeInTheDocument();
  expect(screen.getByText("P2 · positive · 1 steps")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Expand TC01" })).toBeInTheDocument();
  expect(screen.getByText("Open Leave.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /comment/i })).toBeNull();
  expect(screen.queryByRole("textbox")).toBeNull();
});

test("without the new props the row reads as it always has", () => {
  const toggled: number[] = [];
  render(
    <ul>
      <ViewRow c={{ ...c, id: 77, automation_status: "Not Automated" } as TestCaseFull} selected={false} open={false} note=""
        onCardClick={noop} onToggleOpen={(id) => toggled.push(id)} onComment={noop} onSaveNote={noop} />
    </ul>,
  );
  expect(screen.getByText("#77")).toBeInTheDocument();
  expect(screen.getByText("1 steps · Not Automated")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Expand #77" }));
  expect(toggled).toEqual([77]);
});
```

- [ ] **Step 3: run it, and expect a failure** (it does not compile: the new props are missing).
- [ ] **Step 4: implement** the optional props and the optional `onSaveNote` in `CaseDetail`.
- [ ] **Step 5: run it plus `tests/screens/ViewCases.test.tsx`, and expect a pass.** Then run `npx tsc --noEmit`.
- [ ] **Step 6: commit**: `feat(v2): View Test Cases' row takes a label and summary and can leave out the comment`.

---

### Task 4: `DiagramImage`, a safe diagram picture

**Files:**
- Create: `src/screens/TestCaseGenerator/DiagramImage.tsx`
- Test: `tests/screens/TestCaseGenerator/DiagramImage.test.tsx`

**Interfaces:**
```ts
export default function DiagramImage(props: {
  svg: string;     // the SVG text read from the workspace
  label: string;   // the img's alt text, e.g. "User journeys" or "Mind map of the test cases"
}): JSX.Element;
```
- `useMemo`/`useEffect`: `URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }))`, and `URL.revokeObjectURL` on change and on unmount.
- It renders `<figure className="overflow-auto rounded-md border border-border bg-surface-2 p-2"><img src={url} alt={label} className="max-w-none" /></figure>`.
- The doc comment states ruling R1 in three lines.

- [ ] **Step 1: write the failing test**

```tsx
// tests/screens/TestCaseGenerator/DiagramImage.test.tsx
// The diagram is drawn from layout JSON an assistant wrote, so its text is
// not ours. It is shown as an image (no script, no handlers, no external
// loads) and never put into the page as markup.
import { render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import DiagramImage from "../../../src/screens/TestCaseGenerator/DiagramImage";

const HOSTILE = `<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script><text onclick="alert(2)">Step</text></svg>`;
let made: Blob[] = [];
const revoked: string[] = [];

beforeEach(() => {
  made = [];
  revoked.length = 0;
  vi.stubGlobal("URL", Object.assign(URL, {
    createObjectURL: vi.fn((b: Blob) => { made.push(b); return `blob:tcm/${made.length}`; }),
    revokeObjectURL: vi.fn((u: string) => { revoked.push(u); }),
  }));
});
afterEach(() => vi.unstubAllGlobals());

test("the diagram is an image from a blob, never inline markup", () => {
  const { container, unmount } = render(<DiagramImage svg={HOSTILE} label="User journeys" />);
  const img = screen.getByRole("img", { name: "User journeys" });
  expect(img.getAttribute("src")).toBe("blob:tcm/1");
  expect(made[0].type).toBe("image/svg+xml");
  expect(container.querySelector("svg, script, [onclick]")).toBeNull();
  expect(container.innerHTML).not.toContain("alert");
  unmount();
  expect(revoked).toEqual(["blob:tcm/1"]);
});

test("a new picture revokes the old address", () => {
  const { rerender } = render(<DiagramImage svg="<svg/>" label="Mind map" />);
  rerender(<DiagramImage svg="<svg><g/></svg>" label="Mind map" />);
  expect(screen.getByRole("img", { name: "Mind map" }).getAttribute("src")).toBe("blob:tcm/2");
  expect(revoked).toEqual(["blob:tcm/1"]);
});
```

- [ ] **Step 2: run it, and expect a failure** (the module is missing).
- [ ] **Step 3: implement** `DiagramImage` as above.
- [ ] **Step 4: run it, and expect a pass.**
- [ ] **Step 5: commit**: `feat(v2): DiagramImage shows a drawn diagram as a blob image`.

---

### Task 5: `queries.ts`, `CommandLine` and `StageTable`

**Files:**
- Create: `src/screens/TestCaseGenerator/queries.ts`
- Create: `src/screens/TestCaseGenerator/CommandLine.tsx`
- Create: `src/screens/TestCaseGenerator/StageTable.tsx`
- Test: `tests/screens/TestCaseGenerator/StageTable.test.tsx`

**Interfaces:**
```ts
// queries.ts. In-memory React Query only (R6). The keys are exported for useSkillEvents (Task 13). R19.
export const generatorKeys = {
  workspaces: (org: string) => ["skill-workspaces", org] as const,
  status: (org: string, feature: string) => ["skill-status", org, feature] as const,
  file: (org: string, feature: string, path: string) => ["skill-file", org, feature, path] as const,
  ask: () => ["skill-ask"] as const,
  installed: () => ["skills-installed"] as const,
};
export function useWorkspaces(org: string): UseQueryResult<SkillWorkspaceSummary[], Error>;                    // enabled: !!org
export function useWorkspaceStatus(org: string, feature: string | null): UseQueryResult<SkillWorkspaceView, Error>; // enabled: !!org && !!feature
export function useWorkspaceFile(org: string, feature: string | null, path: string | null): UseQueryResult<string, Error>; // enabled: all three
export function usePendingAsk(): UseQueryResult<PendingAsk | null, Error>;   // queryFn: () => commands.skillAskPending() (no Result to unwrap)
export function useGeneratorInstalled(): UseQueryResult<boolean, Error>;    // skillsListInstalled() has { name: SKILL_NAME, installed: true }
// The workspace queryFns go through unwrapStr(commands.x(...)) from lib/ipc, all with staleTime: 0.

// CommandLine.tsx
export default function CommandLine(props: { line: string; label: string }): JSX.Element;
// A read-only mono line, plus a Button `aria-label={`Copy the ${label} command`}` showing <IconCopy aria-hidden /> and "Copy".
// copyText(line) from lib/clipboard; then toast.success("Copied. Paste it into the assistant.") or toast.error("Could not copy to clipboard.").

// StageTable.tsx
export default function StageTable(props: { status: SkillWorkspaceView; pbiId: number | null }): JSX.Element;
```
- `StageTable` is a `<table aria-label="Stages">` with rows Test analysis (`analysis`), Test design (`design`) and Test cases (`upload`). The columns are Stage, State (a `stageLabel(state, step === "upload")` pill: `text-success`, `text-warning`, `text-accent` or `text-muted` on `bg-surface-2`, with `label-trim`) and Next.
- In the Next cell:
  - a stage listed in `status.blocked` shows its `reason` as Rust wrote it, and no `CommandLine`;
  - otherwise it shows `CommandLine` with `commandLine(step, { feature: status.feature, pbiId })`;
  - the upload row with no PBI says "Pick a PBI in the bar above to upload these.";
  - a stage with `because` shows it under the pill.
- The `status.next` step's row carries `aria-current="step"` and an "Up next" pill. With `next === null`: a line under the table, "Every stage is done."
- In requirement-only mode, a line above the table says: "Requirement only: this feature has no solution pages."
- `status.note` (an unreadable cases file) shows above the table in `text-warning`.

- [ ] **Step 1: write the failing test**

```tsx
// tests/screens/TestCaseGenerator/StageTable.test.tsx
import { fireEvent, render, screen, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import type { SkillWorkspaceView } from "../../../src/bindings";
import StageTable from "../../../src/screens/TestCaseGenerator/StageTable";

vi.mock("../../../src/lib/clipboard", () => ({ copyText: vi.fn(() => Promise.resolve()) }));
import { copyText } from "../../../src/lib/clipboard";

const status = (over: Partial<SkillWorkspaceView> = {}): SkillWorkspaceView => ({
  feature: "leave", title: "Leave", feature_path: "/HR/Leave", wiki: "HR.wiki", requirement_only: false,
  analysis: { state: "published", because: null }, design: { state: "drafted", because: null }, upload: { state: "pending", because: null },
  upload_pbi: null, next: "design", blocked: [{ step: "upload", reason: "the test design is drafted: publish it first" }],
  inputs: [], files: [], module: null, note: null, ...over,
});

test("a blocked step shows its reason and offers no command", () => {
  render(<StageTable status={status()} pbiId={42} />);
  const upload = screen.getByRole("row", { name: /Test cases/ });
  expect(within(upload).getByText("the test design is drafted: publish it first")).toBeInTheDocument();
  expect(within(upload).queryByRole("button", { name: /Copy/ })).toBeNull();
  const design = screen.getByRole("row", { name: /Test design/ });
  expect(design).toHaveAttribute("aria-current", "step");
  expect(within(design).getByText("Drafted")).toBeInTheDocument();
  expect(within(design).getByText("/tcm:generate-test-cases design --dir leave")).toBeInTheDocument();
});

test("copying a step puts its exact line on the clipboard", () => {
  render(<StageTable status={status()} pbiId={42} />);
  fireEvent.click(screen.getByRole("button", { name: "Copy the Test design command" }));
  expect(copyText).toHaveBeenCalledWith("/tcm:generate-test-cases design --dir leave");
});

test("upload without a PBI says how to get one, and stale says why", () => {
  render(<StageTable pbiId={null} status={status({
    blocked: [], next: "upload",
    analysis: { state: "stale", because: "Requirement page Doc A changed on the wiki." },
    design: { state: "published", because: null },
  })} />);
  expect(screen.getByText("Pick a PBI in the bar above to upload these.")).toBeInTheDocument();
  expect(screen.getByText("Out of date")).toBeInTheDocument();
  expect(screen.getByText("Requirement page Doc A changed on the wiki.")).toBeInTheDocument();
});

test("with every stage done nothing is marked next", () => {
  render(<StageTable pbiId={42} status={status({ next: null, blocked: [], design: { state: "published", because: null }, upload: { state: "done", because: null } })} />);
  expect(screen.getByText("Every stage is done.")).toBeInTheDocument();
  expect(document.querySelector('[aria-current="step"]')).toBeNull();
});
```

- [ ] **Step 2: run it, and expect a failure.**
- [ ] **Step 3: implement** `queries.ts`, `CommandLine` and `StageTable`.
- [ ] **Step 4: run it, and expect a pass.** Then run `npx vitest run tests/ui-consistency.test.ts` and `npx tsc --noEmit`.
- [ ] **Step 5: commit**: `feat(v2): Test Case Generator stage table with copyable assistant commands`.

---

### Task 6: `generatorFeature` store and `FeaturePicker`

**Files:**
- Create: `src/lib/generatorFeature.ts`
- Create: `src/screens/TestCaseGenerator/FeaturePicker.tsx`
- Test: `tests/lib/generatorFeature.test.ts`, `tests/screens/TestCaseGenerator/FeaturePicker.test.tsx`

**Interfaces:**
```ts
// lib/generatorFeature.ts: the last feature the person looked at, remembered per machine like prefs.ts.
export const GENERATOR_FEATURE_KEY = "tcm-v2-generator-feature";
export function generatorFeatureSnapshot(): string | null;
export function setGeneratorFeature(feature: string | null): void;   // writes localStorage, notifies
export function useGeneratorFeature(): string | null;                // useSyncExternalStore

// FeaturePicker.tsx
export default function FeaturePicker(props: {
  org: string;
  project: string;                       // the bridge's project (R14), as the screen receives it
  workspaces: SkillWorkspaceSummary[];
  feature: string | null;
  onFeature: (feature: string) => void;
}): JSX.Element;
```
- When `workspaces.length > 0`: a `Combobox` (`ariaLabel="Feature"`, `items` = `{ value: feature, label: title }`), set to `feature`.
- Under it, the "Set up another feature" part:
  - a `SearchInput aria-label="Find the feature's wiki page"`, debounced 250 ms like `PbiPicker`;
  - a plain `useQuery` keyed `["wiki-pages", org, project, query]`, fetching through `unwrap(commands.searchWikiPages(org, project, query))`, enabled when there is a query, an org and a project;
  - each hit is a button named by its `file_name` (without `.md`), with its `path` in `text-faint`;
  - picking a hit shows `CommandLine` with `commandLine("setup", { featurePath: hit.path, wiki: hit.wiki_name })` and the sentence "Paste this into the assistant. It downloads the feature's requirement and solution pages into a new workspace.";
  - a search error shows `describeAdoError`'s text through `unwrap`'s `Error.message` (lib/ipc), never a URL.

- [ ] **Step 1: write the failing tests**

```ts
// tests/lib/generatorFeature.test.ts
import { afterEach, expect, test } from "vitest";
import { GENERATOR_FEATURE_KEY, generatorFeatureSnapshot, setGeneratorFeature } from "../../src/lib/generatorFeature";

afterEach(() => { localStorage.clear(); setGeneratorFeature(null); });

test("the chosen feature survives a reload and can be cleared", () => {
  setGeneratorFeature("leave");
  expect(localStorage.getItem(GENERATOR_FEATURE_KEY)).toBe("leave");
  expect(generatorFeatureSnapshot()).toBe("leave");
  setGeneratorFeature(null);
  expect(localStorage.getItem(GENERATOR_FEATURE_KEY)).toBeNull();
});
```

```tsx
// tests/screens/TestCaseGenerator/FeaturePicker.test.tsx
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import FeaturePicker from "../../../src/screens/TestCaseGenerator/FeaturePicker";

afterEach(() => clearMocks());

test("a wiki hit becomes the setup line to paste, with its wiki", async () => {
  const asked: unknown[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "search_wiki_pages") {
      asked.push(args);
      return [{ file_name: "Leave.md", path: "/HR/Leave", wiki_name: "HR.wiki", wiki_id: "w", project: "HR", highlights: "" }];
    }
    return null;
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <FeaturePicker org="acme" project="HR" workspaces={[]} feature={null} onFeature={() => {}} />
    </QueryClientProvider>,
  );
  expect(screen.queryByRole("combobox", { name: "Feature" })).toBeNull();
  fireEvent.change(screen.getByRole("searchbox", { name: "Find the feature's wiki page" }), { target: { value: "leave" } });
  fireEvent.click(await screen.findByRole("button", { name: /^Leave/ }, { timeout: 2000 }));
  expect(asked).toEqual([{ organization: "acme", project: "HR", query: "leave" }]);
  expect(screen.getByText('/tcm:generate-test-cases setup "/HR/Leave" --wiki "HR.wiki"')).toBeInTheDocument();
});
```

(If `SearchInput` does not expose the `searchbox` role, query it with `getByLabelText("Find the feature's wiki page")`. Check `tests/components/PbiPicker*.test.tsx` for the existing pattern before writing it.)

- [ ] **Step 2: run both, and expect failures.**
- [ ] **Step 3: implement** the store (copy the `sidebarState.ts` shape) and `FeaturePicker`.
- [ ] **Step 4: run both, and expect a pass.** Then run `npx vitest run tests/lib/cache.test.ts tests/ui-consistency.test.ts`.
- [ ] **Step 5: commit**: `feat(v2): Test Case Generator feature picker over workspaces and wiki search`.

---

### Task 7: `DocumentsPanel`

**Files:**
- Create: `src/screens/TestCaseGenerator/DocumentsPanel.tsx`
- Test: `tests/screens/TestCaseGenerator/DocumentsPanel.test.tsx`

**Interfaces:**
```ts
export default function DocumentsPanel(props: { org: string; feature: string; inputs: SkillInputView[] }): JSX.Element;
```
- With no inputs: "No documents yet. Run setup to download the requirement and solution pages."
- Otherwise there is a list on the left, grouped under "Requirement" and "Solution" (by `kind`). Each document is a button named by its file name without the folder or `.md`, with `aria-pressed` set when it is picked, and the wiki `version` beside it in `text-faint` (left out when `null`). The first document is picked by default.
- On the right, `useWorkspaceFile(org, feature, picked.file)` is rendered through `MarkdownView` with `stripLocalImages`, under a "Read only" note: "Downloaded from the wiki. Change it there, then run setup again." followed by `CommandLine` with `commandLine("setup", { feature })` (label "refresh").
- A read error shows the command's error string.

- [ ] **Step 1: write the failing test**

```tsx
// tests/screens/TestCaseGenerator/DocumentsPanel.test.tsx
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import DocumentsPanel from "../../../src/screens/TestCaseGenerator/DocumentsPanel";

afterEach(() => clearMocks());

const inputs = [
  { kind: "requirement", page: "/HR/Leave/Requirement/Doc A", file: "requirement/Doc A.md", version: "v7" },
  { kind: "solution", page: "/HR/Leave/Solution/Design", file: "solution/Design.md", version: null },
];

function renderPanel() {
  const reads: unknown[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "skill_workspace_file") {
      reads.push(args);
      const path = (args as { path: string }).path;
      return path.startsWith("requirement") ? "# Doc A\n\nUAC 1.1 <img src=x onerror=alert(1)>" : "# Design";
    }
    return null;
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const view = render(
    <QueryClientProvider client={qc}>
      <DocumentsPanel org="acme" feature="leave" inputs={inputs} />
    </QueryClientProvider>,
  );
  return { reads, ...view };
}

test("documents are read from the workspace and drawn sanitised and read only", async () => {
  const { reads, container } = renderPanel();
  expect(await screen.findByRole("heading", { name: "Doc A" })).toBeInTheDocument();
  expect(reads).toEqual([{ organization: "acme", feature: "leave", path: "requirement/Doc A.md" }]);
  expect(container.querySelector("[onerror]")).toBeNull();
  expect(screen.getByRole("button", { name: /Doc A/ })).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByText("/tcm:generate-test-cases setup --dir leave")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: /Design/ }));
  expect(await screen.findByRole("heading", { name: "Design" })).toBeInTheDocument();
  expect(screen.queryByRole("textbox")).toBeNull();
});

test("no documents yet says what to run", () => {
  render(
    <QueryClientProvider client={new QueryClient()}>
      <DocumentsPanel org="acme" feature="leave" inputs={[]} />
    </QueryClientProvider>,
  );
  expect(screen.getByText("No documents yet. Run setup to download the requirement and solution pages.")).toBeInTheDocument();
});
```

- [ ] **Step 2: run it, and expect a failure.**
- [ ] **Step 3: implement** `DocumentsPanel`.
- [ ] **Step 4: run it, and expect a pass.**
- [ ] **Step 5: commit**: `feat(v2): Test Case Generator documents panel`.

---

### Task 8: `AnalysisPanel`

**Files:**
- Create: `src/screens/TestCaseGenerator/AnalysisPanel.tsx`
- Test: `tests/screens/TestCaseGenerator/AnalysisPanel.test.tsx`

**Interfaces:**
```ts
export default function AnalysisPanel(props: { org: string; feature: string; files: string[] }): JSX.Element;
```
- With no `test-analysis/` file: "No test analysis yet. Copy the analysis command from the table above and paste it into the assistant."
- **User journeys**: one `DiagramImage` per `journeyCharts(files)`, each read through `useWorkspaceFile`. The alt text is "User journeys", or "User journeys, part N" for the second and later when there are several.
- **Edge cases**: a `<table aria-label="Edge cases">` from `edgeCases(test-analysis.md)`, with the columns No., Journey, Edge case, UACs and Stated or derived. If there are none: "No edge cases listed."
- **Questions**: a `<table aria-label="Questions">` from `questionRows(questions-and-answers.md)`, with a count line such as "3 open questions: 2 for the BA, 1 for the Solution Engineer." (counting the rows whose status is "Open"). Below it, a "Show the questions and answers in full" disclosure button (`aria-expanded`) renders the whole file through `MarkdownView`.
- **Full test analysis**: a disclosure "Show the full test analysis" renders `stripLocalImages(test-analysis.md)` through `MarkdownView`.

- [ ] **Step 1: write the failing test**

```tsx
// tests/screens/TestCaseGenerator/AnalysisPanel.test.tsx
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import AnalysisPanel from "../../../src/screens/TestCaseGenerator/AnalysisPanel";

beforeEach(() => {
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: vi.fn(() => "blob:tcm/x"), revokeObjectURL: vi.fn() }));
});
afterEach(() => { clearMocks(); vi.unstubAllGlobals(); });

const FILES: Record<string, string> = {
  "test-analysis/journeys-1.svg": "<svg/>",
  "test-analysis/journeys-2.svg": "<svg/>",
  "test-analysis/test-analysis.md": "### Apply\n#### Edge cases\n| No. | Edge case | UACs | Derived or stated |\n|---|---|---|---|\n| EC1 | No balance. | UAC 1.2 | Stated |\n\n![User journeys](journeys-1.svg)",
  "test-analysis/questions-and-answers.md": "## Summary\n\n| No. | Question | For | Status |\n|---|---|---|---|\n| Q1 | Half days? | BA | Open |\n| Q2 | Which API? | Solution Engineer | Closed |\n",
};

function renderPanel(files = Object.keys(FILES)) {
  mockIPC((cmd, args) => (cmd === "skill_workspace_file" ? FILES[(args as { path: string }).path] : null));
  return render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <AnalysisPanel org="acme" feature="leave" files={files} />
    </QueryClientProvider>,
  );
}

test("journeys, edge cases and questions come from the analysis files", async () => {
  renderPanel();
  expect(await screen.findByRole("img", { name: "User journeys, part 2" })).toBeInTheDocument();
  expect(screen.getByRole("img", { name: "User journeys" })).toBeInTheDocument();
  const edge = await screen.findByRole("table", { name: "Edge cases" });
  expect(within(edge).getByText("No balance.")).toBeInTheDocument();
  expect(within(edge).getByText("Apply")).toBeInTheDocument();
  expect(await screen.findByText("1 open question: 1 for the BA.")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Show the full test analysis" }));
  expect(screen.getByRole("button", { name: "Show the full test analysis" })).toHaveAttribute("aria-expanded", "true");
});

test("no analysis yet says what to do", () => {
  renderPanel([]);
  expect(screen.getByText("No test analysis yet. Copy the analysis command from the table above and paste it into the assistant.")).toBeInTheDocument();
});
```

- [ ] **Step 2: run it, and expect a failure.**
- [ ] **Step 3: implement** `AnalysisPanel`. The plural rule: "1 open question" / "N open questions", owners in the order BA then Solution Engineer, and an owner with none is left out. With no open question: "No open questions."
- [ ] **Step 4: run it, and expect a pass.**
- [ ] **Step 5: commit**: `feat(v2): Test Case Generator analysis panel: journeys, edge cases, questions`.

---

### Task 9: `DesignPanel` and `SendToQueue`

**Files:**
- Modify: `src/lib/actionIcons.ts`. Add `ListPlus as IconSendToQueue,` under "Getting data in and out", with a one-line comment: "Putting generated cases into a PBI's upload queue."
- Create: `src/screens/TestCaseGenerator/DesignPanel.tsx`
- Create: `src/screens/TestCaseGenerator/SendToQueue.tsx`
- Test: `tests/screens/TestCaseGenerator/DesignPanel.test.tsx`, `tests/screens/TestCaseGenerator/SendToQueue.test.tsx`

**Interfaces:**
```ts
export default function DesignPanel(props: { org: string; feature: string; files: string[] }): JSX.Element;
// Mind map: DiagramImage of test-design/test-cases.svg (alt "Mind map of the test cases") when present.
// Cases: readDesign(test-design/test-cases.json). On error, show its sentence. Otherwise a count line
// ("12 test cases, 4 with an Azure DevOps ID.") and, per topic (an h3 with the topic path), a <ul>
// of ViewRow with toCaseRow's full/idLabel/meta, selected={false}, local open state per case
// (keyed by DesignCase.id), onCardClick no-op, onToggleOpen={() => toggle(dc.id)} (a per-row closure:
// every un-uploaded case has full.id 0), and no onComment/onSaveNote.
// No test-design/ file: "No test design yet. It can start once the test analysis is published."

export default function SendToQueue(props: {
  org: string;
  project: string;                 // the bridge's project (R14)
  status: SkillWorkspaceView;
  pbi: PbiHit | null;
  onOpenImport: () => void;
}): JSX.Element;
```
- `SendToQueue` explains: "Adds the test design's cases to the upload queue of the current PBI. You review and upload them in Import Test Cases, as with any import."
- A `ModuleField` (`org`, `project`, local state prefilled from `status.module ?? ""`), because the tool needs a Module (R12).
- Its button "Send to queue" (`<IconSendToQueue aria-hidden />`):
  - is disabled with `title` = the upload's `blocked` reason while `status.blocked` has an `upload` entry (the same rule Rust applies);
  - is disabled with `title="Pick a PBI in the bar above first"` without a PBI;
  - is disabled with `title="Pick the Module first"` while the module is blank;
  - when pressed, `unwrapStr(commands.skillUpload(org, project, status.feature, { id: pbi.id, title: pbi.title, project: pbi.project }, module))`, then:
    - `done`: `toast.success("Every test case has its Azure DevOps ID.")`;
    - `queued > 0`: `toast.success(`${queued} test cases added to the queue of PBI #${pbi.id}.`)`, then `onOpenImport()`;
    - `queued === 0 && waiting > 0`: `toast.info(`These test cases are already in the queue of PBI #${pbi.id}.`)`, then `onOpenImport()`;
    - each of `notes` is listed under the button in a `role="status"` list, in `text-warning`;
  - on an error, `toast.error` with the command's error string, and it stays on the screen.
- Under the button: "After you upload them, paste this so the assistant writes the new IDs back into the test design:" followed by `CommandLine` with `commandLine("upload", { feature: status.feature, pbiId: pbi?.id })` (left out without a PBI). Pressing Send to queue again after the upload reads the ids back the same way (the same Rust function).

- [ ] **Step 1: write the failing tests**

```tsx
// tests/screens/TestCaseGenerator/DesignPanel.test.tsx
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import DesignPanel from "../../../src/screens/TestCaseGenerator/DesignPanel";

beforeEach(() => vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: vi.fn(() => "blob:tcm/m"), revokeObjectURL: vi.fn() })));
afterEach(() => { clearMocks(); vi.unstubAllGlobals(); });

const JSON_TEXT = JSON.stringify({ title: "Test design: Leave", common_preconditions: [], topics: [{ label: "Apply", cases: [
  { id: "TC01", type: "positive", priority: 2, title: "Form opens", preconditions: [], steps: [{ do: "Open Leave.", expect: "The form opens." }], ado: 1234 },
  { id: "TC02", type: "negative", priority: 3, title: "No balance", preconditions: [], steps: [{ do: "Apply with none left.", expect: "It is refused." }] },
  { id: "TC03", type: "negative", priority: 3, title: "Half day", preconditions: [], steps: [] },
] }] });

function renderPanel(json = JSON_TEXT) {
  const files: Record<string, string> = { "test-design/test-cases.svg": "<svg/>", "test-design/test-cases.json": json };
  mockIPC((cmd, args) => (cmd === "skill_workspace_file" ? files[(args as { path: string }).path] : null));
  return render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <DesignPanel org="acme" feature="leave" files={Object.keys(files)} />
    </QueryClientProvider>,
  );
}

test("the mind map and the cases, drawn with View Test Cases' rows", async () => {
  renderPanel();
  expect(await screen.findByRole("img", { name: "Mind map of the test cases" })).toBeInTheDocument();
  expect(await screen.findByText("3 test cases, 1 with an Azure DevOps ID.")).toBeInTheDocument();
  expect(screen.getByRole("heading", { name: "Apply" })).toBeInTheDocument();
  expect(screen.getByText("TC01 · #1234")).toBeInTheDocument();
  expect(screen.getByText("P3 · negative · 0 steps")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Expand TC01 · #1234" }));
  expect(await screen.findByText("Open Leave.")).toBeInTheDocument();
});

test("two cases with no Azure DevOps ID open one at a time", async () => {
  renderPanel();
  fireEvent.click(await screen.findByRole("button", { name: "Expand TC02" }));
  expect(await screen.findByText("Apply with none left.")).toBeInTheDocument();
  expect(screen.queryByText("This test case has no steps.")).toBeNull();
});

test("a broken test-cases.json says so instead of crashing", async () => {
  renderPanel("{ nope");
  expect(await screen.findByText(/^test-cases\.json could not be read: /)).toBeInTheDocument();
});
```

```tsx
// tests/screens/TestCaseGenerator/SendToQueue.test.tsx
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import type { SkillWorkspaceView } from "../../../src/bindings";
import SendToQueue from "../../../src/screens/TestCaseGenerator/SendToQueue";

vi.mock("../../../src/components/ModuleField", () => ({
  default: ({ value, onChange }: { value: string; onChange: (v: string) => void }) => (
    <input aria-label="Module" value={value} onChange={(e) => onChange(e.target.value)} />
  ),
}));

afterEach(() => clearMocks());
const pbi = { id: 42, title: "Leave", work_item_type: "Product Backlog Item", project: "HR" };
const status = (over: Partial<SkillWorkspaceView> = {}): SkillWorkspaceView => ({
  feature: "leave", title: "Leave", feature_path: "/HR/Leave", wiki: "HR.wiki", requirement_only: false,
  analysis: { state: "published", because: null }, design: { state: "published", because: null }, upload: { state: "pending", because: null },
  upload_pbi: null, next: "upload", blocked: [], inputs: [], files: [], module: "Leave Management", note: null, ...over,
});

test("send to queue queues the design for the PBI, then opens Import Test Cases", async () => {
  const calls: unknown[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "skill_upload") { calls.push(args); return { done: false, queued: 12, waiting: 0, ado_ids_text: "", notes: [] }; }
    return null;
  });
  const open = vi.fn();
  render(<SendToQueue org="acme" project="HR" status={status()} pbi={pbi} onOpenImport={open} />);
  fireEvent.click(screen.getByRole("button", { name: "Send to queue" }));
  await waitFor(() => expect(open).toHaveBeenCalledTimes(1));
  expect(calls).toEqual([{ organization: "acme", project: "HR", feature: "leave", pbi: { id: 42, title: "Leave", project: "HR" }, module: "Leave Management" }]);
  expect(screen.getByText("/tcm:generate-test-cases upload 42 --dir leave")).toBeInTheDocument();
});

test("it waits for a published design, a PBI and a Module", () => {
  const blocked = status({ design: { state: "drafted", because: null }, blocked: [{ step: "upload", reason: "the test design is drafted: publish it first" }] });
  const { rerender } = render(<SendToQueue org="acme" project="HR" status={blocked} pbi={pbi} onOpenImport={() => {}} />);
  expect(screen.getByRole("button", { name: "Send to queue" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "Send to queue" })).toHaveAttribute("title", "the test design is drafted: publish it first");
  rerender(<SendToQueue org="acme" project="HR" status={status()} pbi={null} onOpenImport={() => {}} />);
  expect(screen.getByRole("button", { name: "Send to queue" })).toHaveAttribute("title", "Pick a PBI in the bar above first");
  rerender(<SendToQueue org="acme" project="HR" status={status({ module: null })} pbi={pbi} onOpenImport={() => {}} />);
  expect(screen.getByRole("button", { name: "Send to queue" })).toHaveAttribute("title", "Pick the Module first");
});

test("the tool's notes are listed and an error keeps the screen", async () => {
  mockIPC((cmd) => {
    if (cmd === "skill_upload") return { done: false, queued: 0, waiting: 2, ado_ids_text: "", notes: ["These cases changed in the design after they were queued."] };
    return null;
  });
  const open = vi.fn();
  render(<SendToQueue org="acme" project="HR" status={status()} pbi={pbi} onOpenImport={open} />);
  fireEvent.click(screen.getByRole("button", { name: "Send to queue" }));
  expect(await screen.findByText("These cases changed in the design after they were queued.")).toBeInTheDocument();
  expect(open).toHaveBeenCalledTimes(1);
});
```

- [ ] **Step 2: run both, and expect failures.**
- [ ] **Step 3: implement** the icon alias, `DesignPanel` and `SendToQueue`.
- [ ] **Step 4: run both, plus `npx vitest run tests/ui-consistency.test.ts`, and expect a pass.**
- [ ] **Step 5: commit**: `feat(v2): Test Case Generator design panel and Send to queue`.

---

### Task 10: `lineDiff` and `WikiPageDiff`, the wiki changes before a publish

Owner decision, 2026-12-09: "when updating the wiki can we show a git diff of the changes to the wiki before upload? Similar like how we do for the test cases, that way a user knows what will change before changing it." The queue shows a case's changes with `CaseChangeDetail` → `StepDiffLines` → `InlineDiff` → `inlineWordDiff` (`src/lib/wordDiff.ts`). This task gives a wiki page the same look, one line per row (R16, R17).

**Files:**
- Create: `src/lib/lineDiff.ts`
- Modify: `src/components/InlineDiff.tsx` (export its internal `Segments` as a named export `InlineSegments`; no other change)
- Create: `src/screens/TestCaseGenerator/WikiPageDiff.tsx`
- Test: `tests/lib/lineDiff.test.ts`, `tests/screens/TestCaseGenerator/WikiPageDiff.test.tsx`

**Interfaces:**
```ts
// lib/lineDiff.ts: a line-level diff (LCS) whose changed lines carry a word diff (inlineWordDiff). Pure.
import type { InlineSegment } from "./wordDiff";
export type LineRow =
  | { kind: "same"; text: string; oldNo: number; newNo: number }
  | { kind: "removed"; text: string; oldNo: number }
  | { kind: "added"; text: string; newNo: number }
  | { kind: "changed"; old: string; new: string; oldNo: number; newNo: number; segments: InlineSegment[] };
export type DiffLine = LineRow | { kind: "fold"; count: number; rows: LineRow[] };
export const MAX_LCS_CELLS = 2_000_000;
/** Lines split on "\n" after "\r\n" -> "\n". An empty text has no lines. Common prefix and suffix are "same";
 *  the middle is an LCS while n*m <= maxCells, else every middle line removed then every one added. In each run
 *  of removed lines followed by added lines, the i-th removed and i-th added pair into one "changed" row when both
 *  are non-blank; the rest stay removed/added. */
export function lineDiff(oldText: string, newText: string, maxCells?: number): LineRow[];
/** Runs of more than 2*context "same" rows keep `context` rows at each edge (at the start or end of the page,
 *  only the edge next to a change) and fold the rest into one { kind: "fold" } holding them. */
export function foldUnchanged(rows: LineRow[], context?: number): DiffLine[];   // context default 3
export function diffCounts(rows: LineRow[]): { added: number; removed: number; changed: number };

// InlineDiff.tsx
export function InlineSegments(props: { segments: InlineSegment[] }): JSX.Element;   // the existing Segments

// WikiPageDiff.tsx
export default function WikiPageDiff(props: { page: PublishPage }): JSX.Element;
```
- `WikiPageDiff`, by case:
  - `page.omitted` set (any action): "The changes to this page are too large to show here." and no rows.
  - `action === "unchanged"`: "No change." and no rows.
  - `action === "create"`: `lineDiff("", page.newText ?? "")`, under a summary "New page, N lines."
  - `action === "update"`: `lineDiff(page.oldText ?? "", page.newText ?? "")`, under a summary "N lines added, M removed, K changed." (parts with 0 left out; all 0: "No change.").
- Rows (each a `div` with `data-kind`), in a `font-mono text-xs` block that scrolls inside itself (`max-h-96 overflow-auto`):
  - `added`: `+` on `bg-success/10 text-success`;
  - `removed`: `-` on `bg-danger/10 text-danger`;
  - `changed`: `±` on `bg-surface-2/60 text-text`, the line drawn with `<InlineSegments segments={row.segments} />`;
  - `same`: a space, `text-muted`;
  - `fold`: a ghost button "Show N unchanged lines" that replaces itself with its rows.
  - Each row shows its line number (new number, or old for a removed line) in `text-faint tabular-nums`, `select-none`.

- [ ] **Step 1: write the failing tests**

| `tests/lib/lineDiff.test.ts` test | Assertions |
|---|---|
| `a new page is every line added` | `lineDiff("", "a\nb")` is `[{ kind: "added", text: "a", newNo: 1 }, { kind: "added", text: "b", newNo: 2 }]`. `lineDiff("", "")` is `[]`. |
| `the same text has no changes` | `diffCounts(lineDiff("a\nb", "a\nb"))` is `{ added: 0, removed: 0, changed: 0 }`; so is `lineDiff("a\r\nb", "a\nb")`. |
| `an inserted line is one added row between unchanged ones` | `lineDiff("a\nc", "a\nb\nc").map(r => r.kind)` is `["same", "added", "same"]`; the added row has `newNo: 2`. |
| `a removed line is one removed row` | `lineDiff("a\nb\nc", "a\nc").map(r => r.kind)` is `["same", "removed", "same"]`, the removed row `oldNo: 2`. |
| `a changed line is one row with only the moved words marked` | `lineDiff("Leave is approved by HR.", "Leave is approved by the manager.")` is one `changed` row; its `segments` equal `inlineWordDiff("Leave is approved by HR.", "Leave is approved by the manager.")` and contain `{ kind: "removed", text: "HR." }` and `{ kind: "added", text: "the manager." }`. |
| `a blank line is never paired as a change` | `lineDiff("a\n\nc", "a\nx\nc").map(r => r.kind)` is `["same", "removed", "added", "same"]`. |
| `past the size bound the middle is removed then added` | `lineDiff("a\nx\nb", "a\ny\nz\nb", 1).map(r => r.kind)` is `["same", "changed", "added", "same"]` (x paired with y). |
| `long unchanged stretches fold, keeping three lines either side` | 20 same lines with line 10 changed: `foldUnchanged(rows)` has a fold of 6 before the change (lines 1-6, start of page keeps only the 3 next to the change) and a fold of 7 after it (lines 14-20); the fold's `rows` hold the hidden rows. A run of 6 same rows between two changes is not folded. |

| `tests/screens/TestCaseGenerator/WikiPageDiff.test.tsx` test | Assertions |
|---|---|
| `a new page shows every line as added` | `page = { action: "create", newText: "# Leave\nApply here.", oldText: null, omitted: null, ... }`: text "New page, 2 lines."; `getByText("# Leave").closest("[data-kind]")` has `data-kind="added"`; no `[data-kind="removed"]`. |
| `an update shows only the moved words` | `oldText "A\nApproved by HR.\nC"`, `newText "A\nApproved by the manager.\nC"`: "1 changed." summary; exactly one `[data-kind="changed"]`; inside it `getByText("HR.")` has class `line-through` and `getByText("the manager.")` has class `text-success`; lines "A" and "C" are `data-kind="same"`. |
| `a page too large to diff says so instead` | `{ action: "update", omitted: "too large to show the changes", oldText: null, newText: null }`: "The changes to this page are too large to show here."; `container.querySelector("[data-kind]")` is null. Same for `action: "create"` with `omitted` set. |
| `an unchanged page shows no diff` | `action: "unchanged"`: "No change."; no `[data-kind]`. |
| `a long unchanged stretch can be opened` | 20 lines, line 10 changed: a button "Show 6 unchanged lines"; pressing it shows line 1's text and removes the button. |

- [ ] **Step 2: run them, and expect failures**: `npx vitest run tests/lib/lineDiff.test.ts tests/screens/TestCaseGenerator/WikiPageDiff.test.tsx`.
- [ ] **Step 3: implement** `lineDiff.ts` (no React import), the `InlineSegments` export and `WikiPageDiff`. The LCS table is `Uint32Array`-backed over the trimmed middle only.
- [ ] **Step 4: run them plus `tests/components/InlineDiff.test.tsx`, `tests/components/StepDiffLines.test.tsx` and `tests/ui-consistency.test.ts`, and expect a pass.** Then `npx tsc --noEmit`.
- [ ] **Step 5: commit**: `feat(v2): line diff of a wiki page, drawn like the queue's case changes`.

---

### Task 11: `AskPanels` and `PublishConfirm`, the questions the assistant raises

**Files:**
- Create: `src/screens/TestCaseGenerator/AskPanels.tsx` (which panel a question gets, the answer call, the other-feature pointer)
- Create: `src/screens/TestCaseGenerator/PublishConfirm.tsx` (the publish question's body: parent page, each page's `WikiPageDiff`, attachments, comment)
- Test: `tests/screens/TestCaseGenerator/AskPanels.test.tsx`

**Interfaces:**
```ts
export default function AskPanels(props: {
  feature: string | null;                 // the feature on screen
  ask: PendingAsk | null;                 // R15: one question at a time
  onShowFeature: (feature: string) => void;
}): JSX.Element | null;

export default function PublishConfirm(props: { plan: PublishView }): JSX.Element;
```
- `null` when `ask` is null.
- A question whose `feature` is this feature, or `null`, is a `<section role="region" aria-label={ask.title}>` styled `border-accent bg-accent-soft`. It shows `ask.text` as preformatted text (`whitespace-pre-wrap`; never markdown, never HTML).
  - `review`: lists `ask.files` (mono). The buttons are "Looks right" (`<IconConfirm aria-hidden />`, answers `{ yes: true, text: null }`) and "Needs changes" (`<IconEdit aria-hidden />`). "Needs changes" opens a `Textarea aria-label="What needs to change"` and a "Send" button (`<IconPost aria-hidden />`), which answers `{ yes: false, text }` (or `text: null` when blank).
  - `confirm`: the buttons are "Yes" (`<IconConfirm aria-hidden />`, `{ yes: true, text: null }`) and "No" (`<IconCancel aria-hidden />`, `{ yes: false, text: null }`).
  - `publish`: `readPublishPlan(ask.payload)`.
    - Readable: `<PublishConfirm plan={...} />`, then "Yes, upload to the wiki" (`<IconConfirm aria-hidden />`, `{ yes: true, text: null }`) and "No" (`<IconCancel aria-hidden />`, `{ yes: false, text: null }`).
    - Not readable: "The details of this upload could not be read, so it cannot be checked here." and only "No" (R16).
  - Answering calls `unwrapStr(commands.skillAskAnswer(ask.id, answer))` once. While it is in flight, every answer button is disabled. On an error, `toast.error` shows its string and the panel stays (the next `SkillAskChanged` re-reads it).
- `PublishConfirm`:
  - `parent.action === "create"`: "Creates the page <path> to hold them."
  - one `<section aria-label={`Changes to ${page.path}`}>` per page, in order, each with the page path, a pill ("New page" / "Changes" / "No change") and `<WikiPageDiff page={page} />`;
  - when there are attachments, a `<table aria-label="Files attached">` (File, Name on the wiki, Upload or Keep);
  - when `loose` is non-empty: "These links are left as they are: " and the list;
  - when `comment` is set: "Comment on task #<task> <title>" and the comment text, preformatted.
- A question for **another** feature is one line: "A step for <feature> is waiting for you." with a "Show it" button (`<IconGoTo aria-hidden />`) calling `onShowFeature(ask.feature)`. It has no answer buttons.
- Nothing is ever answered from an effect.

- [ ] **Step 1: write the failing test**

```tsx
// tests/screens/TestCaseGenerator/AskPanels.test.tsx
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import type { PendingAsk } from "../../../src/bindings";
import AskPanels from "../../../src/screens/TestCaseGenerator/AskPanels";

vi.mock("../../../src/lib/toast", () => ({ toast: { error: vi.fn(), success: vi.fn(), info: vi.fn() } }));
import { toast } from "../../../src/lib/toast";

afterEach(() => { clearMocks(); vi.clearAllMocks(); });

const DRY = {
  dry_run: true, stage: "analysis", parent_page: { path: "/HR/Leave/Test Analysis", action: "exists" },
  attachments: [{ file: "test-analysis/journeys.svg", name: "journeys-1a2b.svg", action: "upload", n: 1 }],
  pages: [
    { file: "test-analysis/test-analysis.md", path: "/HR/Leave/Test Analysis/Test analysis", action: "create", new_text: "# Analysis\nEC1", old_text: null, diff_omitted: null },
    { file: "test-analysis/questions-and-answers.md", path: "/HR/Leave/Test Analysis/Questions and answers", action: "update", new_text: "Q1 open\nQ2 closed", old_text: "Q1 open\nQ2 open", diff_omitted: null },
  ],
  links_left_as_they_are: [], comment: { task: 77, title: "Analyse leave", type: "Task", text: "Test analysis published." },
  changed: true, wiki: { project: "HR", wiki: "HR.wiki", parent_page: "/HR/Leave/Test Analysis" },
};
const publish: PendingAsk = { id: 7, feature: "leave", kind: "publish", title: "Upload the test analysis to the wiki?", text: "2 pages, 1 file.", files: [], payload: DRY };
const review: PendingAsk = { id: 8, feature: "leave", kind: "review", title: "Review the analysis", text: "Please review these files.", files: ["test-analysis/test-analysis.md"], payload: null };
const other: PendingAsk = { ...review, id: 9, feature: "payroll" };
const general: PendingAsk = { id: 10, feature: null, kind: "confirm", title: "Use the newer page?", text: "The wiki has a newer page.", files: [], payload: null };

function answers(fail?: string) {
  const sent: unknown[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "skill_ask_answer") { sent.push(args); if (fail) throw fail; }
    return null;
  });
  return sent;
}

test("nothing is answered until a button is pressed", async () => {
  const sent = answers();
  const { rerender } = render(<AskPanels feature="leave" ask={publish} onShowFeature={() => {}} />);
  rerender(<AskPanels feature="leave" ask={publish} onShowFeature={() => {}} />);
  rerender(<AskPanels feature="payroll" ask={publish} onShowFeature={() => {}} />);
  rerender(<AskPanels feature="leave" ask={publish} onShowFeature={() => {}} />);
  expect(sent).toEqual([]);
  fireEvent.click(within(screen.getByRole("region", { name: publish.title })).getByRole("button", { name: "No" }));
  await waitFor(() => expect(sent).toEqual([{ id: 7, answer: { yes: false, text: null } }]));
});

test("the publish question shows every page's changes before the yes", () => {
  answers();
  render(<AskPanels feature="leave" ask={publish} onShowFeature={() => {}} />);
  const created = screen.getByRole("region", { name: "Changes to /HR/Leave/Test Analysis/Test analysis" });
  expect(within(created).getByText("New page, 2 lines.")).toBeInTheDocument();
  expect(within(created).getByText("# Analysis").closest("[data-kind]")).toHaveAttribute("data-kind", "added");
  const updated = screen.getByRole("region", { name: "Changes to /HR/Leave/Test Analysis/Questions and answers" });
  expect(updated.querySelectorAll('[data-kind="changed"]')).toHaveLength(1);
  expect(screen.getByRole("table", { name: "Files attached" })).toHaveTextContent("journeys-1a2b.svg");
  expect(screen.getByText("Test analysis published.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Yes, upload to the wiki" })).toBeEnabled();
});

test("a publish question whose details cannot be read offers only No", () => {
  answers();
  render(<AskPanels feature="leave" ask={{ ...publish, payload: null }} onShowFeature={() => {}} />);
  expect(screen.getByText("The details of this upload could not be read, so it cannot be checked here.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Yes, upload to the wiki" })).toBeNull();
  expect(screen.getByRole("button", { name: "No" })).toBeEnabled();
});

test("another feature's question is pointed at, never answered here", () => {
  const sent = answers();
  const show = vi.fn();
  render(<AskPanels feature="leave" ask={other} onShowFeature={show} />);
  expect(screen.getByText("A step for payroll is waiting for you.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Looks right" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Show it" }));
  expect(show).toHaveBeenCalledWith("payroll");
  expect(sent).toEqual([]);
});

test("a question that names no feature is answered from any feature", async () => {
  const sent = answers();
  render(<AskPanels feature="leave" ask={general} onShowFeature={() => {}} />);
  fireEvent.click(screen.getByRole("button", { name: "Yes" }));
  await waitFor(() => expect(sent).toEqual([{ id: 10, answer: { yes: true, text: null } }]));
});

test("a review can ask for changes with a note", async () => {
  const sent = answers();
  render(<AskPanels feature="leave" ask={review} onShowFeature={() => {}} />);
  fireEvent.click(screen.getByRole("button", { name: "Needs changes" }));
  fireEvent.change(screen.getByRole("textbox", { name: "What needs to change" }), { target: { value: "EC3 is missing." } });
  fireEvent.click(screen.getByRole("button", { name: "Send" }));
  await waitFor(() => expect(sent).toEqual([{ id: 8, answer: { yes: false, text: "EC3 is missing." } }]));
});

test("a stale answer says so and the panel stays", async () => {
  answers("That question is no longer waiting.");
  render(<AskPanels feature="leave" ask={general} onShowFeature={() => {}} />);
  fireEvent.click(screen.getByRole("button", { name: "Yes" }));
  await waitFor(() => expect(toast.error).toHaveBeenCalledWith("That question is no longer waiting."));
  expect(screen.getByRole("region", { name: general.title })).toBeInTheDocument();
});
```

- [ ] **Step 2: run it, and expect a failure.**
- [ ] **Step 3: implement** `AskPanels` and `PublishConfirm`.
- [ ] **Step 4: run it, plus the ui-consistency gate, and expect a pass.**
- [ ] **Step 5: commit**: `feat(v2): Test Case Generator review, confirm and publish panels, with the wiki diff before the yes`.

---

### Task 12: the screen, `index.tsx`

**Files:**
- Create: `src/screens/TestCaseGenerator/index.tsx`
- Test: `tests/screens/TestCaseGenerator/index.test.tsx`

**Interfaces:**
```ts
export default function TestCaseGenerator(props: {
  org: string;
  project: string;            // the bridge's project (R14): CaseScreens passes allProjects ? homeProject : project
  pbi: PbiHit | null;
  onOpenImport: () => void;
  onOpenSettings: () => void;
}): JSX.Element;
```
The screen, top to bottom:
1. While `useGeneratorInstalled()` is loading, a `Skeleton`.
2. Not installed: an empty state that says "The test case generation skill is not installed." and "Install it from Settings, in the Skills card under Experimental features." It has a button "Open Settings" (`<IconSettings aria-hidden />`) that calls `onOpenSettings`. Nothing else is shown.
3. Installed:
   - `feature` is `useGeneratorFeature()` if it is still among the `useWorkspaces(org)` results; otherwise the only workspace, when there is exactly one; otherwise null.
   - A header line has `FeaturePicker` (`project` passed through). Beside it is the PBI line: "PBI #42 Leave", or "No PBI picked. Pick one in the bar above to send cases to its queue."
   - `AskPanels` with `usePendingAsk().data ?? null`. Its `onShowFeature` is `setGeneratorFeature`.
   - No workspaces: the line "No workspace yet. Find the feature's wiki page above and paste the setup line into the assistant." Nothing below it.
   - With a feature: `StageTable`, then a tablist (`role="tablist" aria-label="Workspace"`, buttons `role="tab"` with `aria-selected`) with the tabs Documents, Analysis, Design and Send to queue, backed by `DocumentsPanel` (`inputs`), `AnalysisPanel` (`files`), `DesignPanel` (`files`) and `SendToQueue` (`status`), all from `useWorkspaceStatus(org, feature)`.
   - A status read error shows its string with a "Try again" button (`<IconRefresh aria-hidden />`, which refetches).
   - The tab choice is local state, Documents by default.

- [ ] **Step 1: write the failing test**

```tsx
// tests/screens/TestCaseGenerator/index.test.tsx
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import TestCaseGenerator from "../../../src/screens/TestCaseGenerator";
import { setGeneratorFeature } from "../../../src/lib/generatorFeature";

afterEach(() => { clearMocks(); localStorage.clear(); setGeneratorFeature(null); });

const INSTALLED = [{ kit: "qa-kit", name: "phx-test-case-generation", source: "Foundry", commit: null, installed: true,
  update_available: false, tcm: null, missing: false, description: null, screen: "test-case-generator", tools: [], ui_blocks: [] }];
const STATUS = {
  feature: "leave", title: "Leave", feature_path: "/HR/Leave", wiki: "HR.wiki", requirement_only: false,
  analysis: { state: "pending", because: null }, design: { state: "pending", because: null }, upload: { state: "pending", because: null },
  upload_pbi: null, next: "analysis", blocked: [], inputs: [], files: [], module: null, note: null,
};

function renderScreen(answers: Record<string, unknown>, over: Partial<Parameters<typeof TestCaseGenerator>[0]> = {}) {
  mockIPC((cmd) => (cmd in answers ? answers[cmd] : null));
  const props = { org: "acme", project: "HR", pbi: null, onOpenImport: vi.fn(), onOpenSettings: vi.fn(), ...over };
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TestCaseGenerator {...props} />
    </QueryClientProvider>,
  );
  return props;
}

test("with the skill not installed it points to Settings", async () => {
  const props = renderScreen({ skills_list_installed: [] });
  expect(await screen.findByText("The test case generation skill is not installed.")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Open Settings" }));
  expect(props.onOpenSettings).toHaveBeenCalledTimes(1);
  expect(screen.queryByRole("table", { name: "Stages" })).toBeNull();
});

test("installed with no workspace says how to start one", async () => {
  renderScreen({ skills_list_installed: INSTALLED, skill_workspaces: [], skill_ask_pending: null });
  expect(await screen.findByText("No workspace yet. Find the feature's wiki page above and paste the setup line into the assistant.")).toBeInTheDocument();
});

test("one workspace opens by itself with its stages and tabs", async () => {
  renderScreen({
    skills_list_installed: INSTALLED,
    skill_workspaces: [{ feature: "leave", title: "Leave", feature_path: "/HR/Leave" }],
    skill_workspace_status: STATUS, skill_ask_pending: null,
  });
  expect(await screen.findByRole("table", { name: "Stages" })).toBeInTheDocument();
  expect(screen.getByRole("tab", { name: "Documents" })).toHaveAttribute("aria-selected", "true");
  fireEvent.click(screen.getByRole("tab", { name: "Analysis" }));
  expect(screen.getByText(/No test analysis yet/)).toBeInTheDocument();
  expect(screen.getByText("No PBI picked. Pick one in the bar above to send cases to its queue.")).toBeInTheDocument();
  expect(document.body.textContent).not.toMatch(/Auto Run/);
});
```

- [ ] **Step 2: run it, and expect a failure.**
- [ ] **Step 3: implement** `index.tsx`. It composes the panels only; parsing stays in `model.ts`.
- [ ] **Step 4: run it plus every `tests/screens/TestCaseGenerator/*` test, and expect a pass.** Then run `npx tsc --noEmit`.
- [ ] **Step 5: commit**: `feat(v2): Test Case Generator screen`.

---

### Task 13: refresh on `SkillWorkspaceChanged` and `SkillAskChanged`

**Files:**
- Modify: `src/app/useBackendEvents.ts` (add `useSkillEvents`)
- Modify: `src/App.tsx` (call it once, beside `useGlobalBackendEvents()`, around line 220)
- Test: `tests/app/useSkillEvents.test.tsx`

**Interfaces:**
```ts
/** The assistant changed a skill workspace, or raised or settled a question:
 *  the Test Case Generator's reads go stale. A question arriving while another
 *  screen is open raises one toast that opens the screen. */
export function useSkillEvents(onGenerator: boolean, openGenerator: () => void): void;
```
- On `events.skillWorkspaceChanged` (`{ feature }`), invalidate:
  - every query whose key starts with `"skill-workspaces"`;
  - every `"skill-status"` query with `queryKey[2] === feature`;
  - every `"skill-file"` query with `queryKey[2] === feature`.
- On `events.skillAskChanged` (`{ pending }`), invalidate `generatorKeys.ask()`. Then, when `pending && !onGenerator`, read `commands.skillAskPending()`. If it returns a question whose `id` this hook has not toasted before (kept in a ref), show `toast.info("The assistant is waiting for your answer", { description: "Open Test Case Generator to answer it.", action: { label: "Open", onClick: openGenerator } })`.
- In `App.tsx`: `useSkillEvents(!workMode && section === "test-case-generator", () => goToSection("test-case-generator"))`. Guard with `useExperimental()`: when it is off, pass `onGenerator = true` so no toast is ever raised. The invalidations stay harmless. `"test-case-generator"` joins `Section` only in Task 14, so here write it as `"test-case-generator" as Section` in both places; Task 14 removes the casts.

- [ ] **Step 1: write the failing test**

```tsx
// tests/app/useSkillEvents.test.tsx
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { act, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { useSkillEvents } from "../../src/app/useBackendEvents";
import { generatorKeys } from "../../src/screens/TestCaseGenerator/queries";

vi.mock("../../src/lib/toast", () => ({ toast: { info: vi.fn(), error: vi.fn(), success: vi.fn() } }));
import { toast } from "../../src/lib/toast";

afterEach(() => { clearMocks(); vi.clearAllMocks(); });

let n = 0;
function Probe({ k, label }: { k: readonly unknown[]; label: string }) {
  const q = useQuery({ queryKey: k, queryFn: async () => `${label}:${(n += 1)}` });
  return <p data-testid={label}>{q.data ?? ""}</p>;
}
function Host({ onGenerator = true }: { onGenerator?: boolean }) {
  useSkillEvents(onGenerator, () => {});
  return (
    <>
      <Probe k={generatorKeys.status("acme", "a")} label="status-a" />
      <Probe k={generatorKeys.status("acme", "b")} label="status-b" />
      <Probe k={generatorKeys.file("acme", "a", "test-analysis/test-analysis.md")} label="file-a" />
      <Probe k={generatorKeys.ask()} label="ask" />
    </>
  );
}

test("a workspace event re-reads only that feature", async () => {
  mockIPC(() => null, { shouldMockEvents: true });
  render(<QueryClientProvider client={new QueryClient()}><Host /></QueryClientProvider>);
  await waitFor(() => expect(screen.getByTestId("status-a").textContent).not.toBe(""));
  const now = (id: string) => screen.getByTestId(id).textContent;
  const [a, b, f, ask] = ["status-a", "status-b", "file-a", "ask"].map(now);
  await act(async () => { await emit("skill-workspace-changed", { feature: "a" }); });
  await waitFor(() => expect(now("status-a")).not.toBe(a));
  await waitFor(() => expect(now("file-a")).not.toBe(f));
  expect(now("status-b")).toBe(b);
  expect(now("ask")).toBe(ask);
  await act(async () => { await emit("skill-ask-changed", { pending: false }); });
  await waitFor(() => expect(now("ask")).not.toBe(ask));
});

test("a question raises one toast while another screen is open", async () => {
  mockIPC((cmd) => (cmd === "skill_ask_pending"
    ? { id: 3, feature: "a", kind: "review", title: "Review", text: "", files: [], payload: null } : null), { shouldMockEvents: true });
  render(<QueryClientProvider client={new QueryClient()}><Host onGenerator={false} /></QueryClientProvider>);
  await act(async () => { await emit("skill-ask-changed", { pending: true }); });
  await act(async () => { await emit("skill-ask-changed", { pending: true }); });
  await waitFor(() => expect(toast.info).toHaveBeenCalledTimes(1));
  expect(vi.mocked(toast.info).mock.calls[0][0]).toBe("The assistant is waiting for your answer");
});
```

- [ ] **Step 2: run it, and expect a failure.**
- [ ] **Step 3: implement** `useSkillEvents`, and wire it in `App.tsx`.
- [ ] **Step 4: run it, and expect a pass.** Then run `npx tsc --noEmit`.
- [ ] **Step 5: commit**: `feat(v2): refresh the Test Case Generator when the assistant changes a workspace or a question`.

---

### Task 14: register `test-case-generator` everywhere, then switch on the asking tools

**Files:**
- Modify: `src/components/Sidebar.tsx`:
  - add `| "test-case-generator"` to `Section`;
  - in `CASE_ITEMS`, after the `ai` row, add `{ id: "test-case-generator", label: "Test Case Generator", icon: GlyphTestCaseGenerator, tone: "nav-ico nav-ico-test-case-generator", group: "cases" }`, with a comment: "Experimental (lib/experimental). Outside the Ctrl+N order, so switching it on renumbers nothing.";
  - add the id to `NO_SHORTCUT`;
  - then remove the two `as Section` casts Task 13 left in `App.tsx`.
- Modify: `src/components/navGlyphs.tsx`. Add `export function GlyphTestCaseGenerator(p: GlyphProps)` with `kind="test-case-generator"`, drawing lucide's **Network** icon geometry (copy the path data from `node_modules/lucide-react/dist/esm/icons/network.js`). Its nodes carry `className="ng-node ng-node-1"`, `-2` and `-3`. Add "Network" to the file's doc comment list.
- Modify: `src/index.css`. In the "Sidebar glyph motion" block, inside `@media (prefers-reduced-motion: no-preference)`, add `.group:hover .ng-test-case-generator .ng-node { animation: ng-node-pop 0.6s ease-out; transform-box: fill-box; transform-origin: center; }`, staggered `animation-delay` for `-2` and `-3`, and `@keyframes ng-node-pop { 0% { transform: scale(0.6); } 60% { transform: scale(1.12); } 100% { transform: scale(1); } }`. No colour values.
- Modify: `src/app/titles.ts`. Add `"test-case-generator": "Test Case Generator"` to `TITLES`, and set `TITLE_NOTES` to `{ "test-case-generator": "Experimental" }`.
- Modify: `src/lib/prefs.ts`. Add `"test-case-generator"` to `SECTIONS`, after `"ai"`.
- Modify: `src/lib/experimental.ts` (a Phase 1 file):
  - add `"test-case-generator"` to `EXPERIMENTAL_SECTIONS` and drop "(phase 3)" from its doc comment;
  - add `export function experimentalSettled(): boolean` (the store's `loaded`) and `export function useExperimentalSettled(): boolean` (`useSyncExternalStore`).
- Modify: `src/lib/modules.ts`. `shouldLeaveHidden` also leaves a section in `EXPERIMENTAL_SECTIONS`: `hydrated && !shown && (sectionModule(section) !== null || EXPERIMENTAL_SECTIONS.includes(section as Section))`. Phase 1 did not do this.
- Modify: `src/app/useShellEffects.ts`. Read `useExperimental()` and `useExperimentalSettled()`; pass `sectionShown(section, modules, simple, experimental)`; the `hydrated` argument becomes `modulesHydrated && simpleLoaded && (experimentalSettled || !EXPERIMENTAL_SECTIONS.includes(section))`; add both values to the effect's dependencies.
- Modify: `src/app/lazyScreens.ts`. Add `export const TestCaseGenerator = lazy(() => import("../screens/TestCaseGenerator"));` with the comment "Experimental; loaded the first time it is opened."
- Modify: `src/app/CaseScreens.tsx`:
  - import `TestCaseGenerator` and `useExperimental`;
  - render `{experimental && section === "test-case-generator" && <TestCaseGenerator org={org} project={allProjects ? homeProject : project} pbi={pbi} onOpenImport={() => goToSection("import")} onOpenSettings={() => goToSection("settings")} />}`;
  - do **not** add the section to the full-height wrapper list (R4).
- Do not modify: the `App.tsx` `<main>` full-height list (R4).
- Modify: `tests/app/CaseScreens.modeSwitch.test.tsx`. Add `TestCaseGenerator: Stub` to its `lazyScreens` mock.
- Modify: `docs-site/src/guard.test.ts`. Add `/test case generator/i,` to `FORBIDDEN`, with the comment "Experimental: remove when it leaves Experimental." (R9).
- **The asking switch (Step 5):** Modify `src-tauri/src/skills/ask.rs` (`SCREEN_READY` → `true`, doc comment), `src/lib/mcpTools.ts` (`SCREEN_READY` → `true`, doc comment), `src-tauri/tests/suite/skill_gating.rs`, `src-tauri/tests/suite/skill_slash_command.rs`, `tests/lib/mcpTools.test.ts`.
- Test: `tests/components/Sidebar.test.tsx` (new tests), `tests/app/CaseScreens.generator.test.tsx` (new), `tests/lib/modules.test.ts` (new tests). `tests/lib/prefs.test.ts` and `tests/components/navGlyphs.test.tsx` already enumerate `CASE_ITEMS`, so they cover the new row with no edit.

- [ ] **Step 1: write the failing tests**

```tsx
// tests/components/Sidebar.test.tsx (append)
import { resetExperimentalStore, setExperimentalForTest } from "../../src/lib/experimental";
// add resetExperimentalStore() to the file's afterEach.

/// Experimental's screen: in the Test Case Management group after AI Bridge,
/// only while Experimental is on, and outside the Ctrl+number order so
/// switching it on moves no one else's number.
test("the generator row follows Experimental and takes no Ctrl number", () => {
  setModulesForTest([...ALL_MODULES]);
  setExperimentalForTest(false);
  expect(visibleCaseItems().map((i) => i.id)).not.toContain("test-case-generator");
  const before = shortcutOrder();

  setExperimentalForTest(true);
  const rows = visibleCaseItems().map((i) => i.id);
  expect(rows.indexOf("test-case-generator")).toBe(rows.indexOf("ai") + 1);
  expect(sectionShortcut("test-case-generator")).toBeUndefined();
  expect(shortcutOrder()).toEqual(before);
  expect(sectionShortcut("ai")).toBe("mod+8");
  expect(sectionShortcut("autorun")).toBe("mod+9");
  render(<Sidebar section="manual" onSelect={() => {}} />);
  expect(screen.getByRole("button", { name: "Test Case Generator" })).toBeInTheDocument();
});

test("Basic mode never shows the generator, even with Experimental on", () => {
  setExperimentalForTest(true);
  setAppSimpleModeForTest(true);
  expect(visibleCaseItems().map((i) => i.id)).not.toContain("test-case-generator");
});
```

```ts
// tests/lib/modules.test.ts (append)
test("a saved generator tab leaves when Experimental is off", () => {
  setExperimentalForTest(false);
  const shown = sectionShown("test-case-generator");
  expect(shown).toBe(false);
  expect(leaveTarget("test-case-generator", shown, true, false)).toBe("manual");
  expect(leaveTarget("test-case-generator", shown, false, false)).toBeNull();
  setExperimentalForTest(true);
  expect(sectionShown("test-case-generator")).toBe(true);
  expect(leaveTarget("test-case-generator", true, true, false)).toBeNull();
  resetExperimentalStore();
});

test("a saved generator tab waits for the settings", () => {
  resetExperimentalStore();
  expect(experimentalSettled()).toBe(false);
  setExperimentalForTest(false);
  expect(experimentalSettled()).toBe(true);
  resetExperimentalStore();
});
```

(The wait itself lives in `useShellEffects`' `hydrated` argument; `tests/app/useShellEffects*.test.tsx`, if one exists, gains the case "a saved generator tab is not moved while Experimental is still loading": `resetExperimentalStore()`, render with `section="test-case-generator"`, expect `setSection` not called; then `setExperimentalForTest(false)`, expect `setSection("manual")`. If no such test file exists, add it as `tests/app/useShellEffects.generator.test.tsx`.)

```tsx
// tests/app/CaseScreens.generator.test.tsx
// The generator's heading carries the Experimental pill, and its screen is
// drawn only while Experimental is on, with the bridge's project.
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { resetExperimentalStore, setExperimentalForTest } from "../../src/lib/experimental";
import type { Module } from "../../src/lib/modules";

vi.mock("../../src/app/lazyScreens", () => {
  const Stub = () => null;
  return {
    AiBridge: Stub, ApiTemplates: Stub, AutoRun: Stub, CrystalReports: Stub, EditCases: Stub, ImportFile: Stub,
    ManageCases: Stub, ManualEntry: Stub, Playwright: Stub, RunTests: Stub, Settings: Stub, Suites: Stub, ViewCases: Stub,
    TestCaseGenerator: (p: { pbi: unknown; project: string }) => <p>generator screen {p.project} {p.pbi ? "with PBI" : "without PBI"}</p>,
  };
});
import CaseScreens from "../../src/app/CaseScreens";

afterEach(() => { clearMocks(); resetExperimentalStore(); });

function renderGenerator(over: Record<string, unknown> = {}) {
  mockIPC(() => null);
  const noop = () => {};
  const props = {
    section: "test-case-generator", org: "acme", project: "HR", homeProject: "HR", allProjects: false, pbi: null, suite: null,
    modules: new Set<Module>(), caseSelection: null, runFolder: null, manageFocus: null, settingsFill: false, startOnModules: false,
    setPbi: noop, setSuite: noop, setCaseSelection: noop, setRunFolder: noop, setManageFocus: noop, setSection: noop,
    setWorkMode: noop, setSettingsFill: noop, setStartOnModules: noop, goToSection: noop, changeHomeProject: noop, ...over,
  } as unknown as Parameters<typeof CaseScreens>[0];
  return render(<QueryClientProvider client={new QueryClient()}><CaseScreens {...props} /></QueryClientProvider>);
}

test("the heading says Experimental and the screen shows while Experimental is on", () => {
  setExperimentalForTest(true);
  renderGenerator();
  expect(screen.getByRole("heading", { name: "Test Case Generator" })).toBeInTheDocument();
  expect(screen.getByText("Experimental")).toBeInTheDocument();
  expect(screen.getByText("generator screen HR without PBI")).toBeInTheDocument();
});

test("with all projects on, the screen works in the home project, as the bridge does", () => {
  setExperimentalForTest(true);
  renderGenerator({ project: "Payroll", homeProject: "HR", allProjects: true });
  expect(screen.getByText("generator screen HR without PBI")).toBeInTheDocument();
});

test("with Experimental off the screen is not drawn", () => {
  setExperimentalForTest(false);
  renderGenerator();
  expect(screen.queryByText(/generator screen/)).toBeNull();
});
```

- [ ] **Step 2: run them, and expect failures**: `npx vitest run tests/components/Sidebar.test.tsx tests/lib/modules.test.ts tests/app/CaseScreens.generator.test.tsx`.
- [ ] **Step 3: implement** every registration listed under Files, except the asking switch.
- [ ] **Step 4: run the touched and enumerating suites, and expect a pass**: `npx vitest run tests/components tests/lib tests/app tests/tour docs-site/src/guard.test.ts`. Then run `npx tsc --noEmit`, which fails on any `Record<Section, ...>` missing the new id. Commit: `feat(v2): register the Test Case Generator screen behind Experimental`.
- [ ] **Step 5: switch on the asking tools (R18).** The screen can now be opened, and it answers review, confirm and publish questions, so `ask_user`, `skill_publish` and `/tcm:generate-test-cases` are offered with it.
  1. **Change the tests first** (they fail until the flip):

     | File and test | Change |
     |---|---|
     | `skill_gating.rs` `the_screen_is_not_ready_in_this_build` | Rename `the_screen_is_ready_in_this_build`; `assert!(std::hint::black_box(SCREEN_READY));`; doc comment: "The Test Case Generator screen answers questions, so the asking tools, their slash command and their allow rules are on." |
     | `skill_gating.rs` `the_ask_and_publish_routes_are_refused_with_the_sentence_while_no_screen_can_answer` | Rename `the_ask_and_publish_routes_pass_the_guard_once_a_screen_can_answer`. Same setup (Experimental on, Basic off). `route(.., "POST", "/skills/ask", r#"{"kind":"other","title":"t"}"#, ..)`: `assert_ne!(got, (404, not_yet("ask_user")))` and `assert_ne!(got.1, EXPERIMENTAL_OFF)`. `route(.., "POST", "/skills/publish", "{}", ..)` with no client: `assert_ne!(got, (404, not_yet("skill_publish")))`. The ask body is invalid on purpose (`kind`), so the route answers at once and never waits 240 s for a person, whether or not the runtime roots are set in this process. |
     | `skill_gating.rs` `tools_answer_says_experimental` | `asking` is `json!(true)` ("the Test Case Generator screen answers questions"); after Basic mode is switched on, also assert `asking == json!(false)`. |
     | `skill_slash_command.rs` `command_is_not_written_while_no_screen_can_answer` | Keep the explicit `with_experimental_asking(.., true, false)` and single-tool cases unchanged. The last block becomes `assert!(d.path().join("generate-test-cases.md").exists(), "the screen can answer: the command is written")`; fix the comment. |
     | `skill_slash_command.rs` `ask_user_is_never_auto_allowed_while_no_screen_can_answer` | Keep the explicit `plan_allow_asking(.., false)` case unchanged. The production line becomes `assert!(prod.put.iter().any(\|e\| e.contains("ask_user")))`; fix the comment. |
     | `tests/lib/mcpTools.test.ts` "the skill tools are shown only while Experimental is on, and the two that ask the person only with a screen to answer" | Rename "the skill tools, the two that ask the person included, are shown only while Experimental is on". With it on: `expect(toolShown(name), name).toBe(true)` for every `EXPERIMENTAL_TOOLS` name; off: all `false`. |
     | `tests/lib/mcpTools.test.ts` "a screen that can answer shows the tools that ask the person" | `expect(SCREEN_READY).toBe(true)`; each `ASKING_TOOLS` name: `askingToolHidden(name)` is `false` and `askingToolHidden(name, false)` is `true`; the two `skill_setup` / `get_skill` lines stay. |

  2. **Unchanged, and must stay green after the flip** (they pin that nothing else loosened): `skill_gating::the_asking_tools_are_offered_only_with_experimental_and_a_screen`, `the_list_hides_them`, `an_asking_tool_with_no_screen_gets_the_later_sentence`, `the_asking_routes_wait_for_a_screen`, `route_refuses_while_off`, `with_experimental_no_dupes`, `the_webviews_asking_rule_is_the_rust_one`; `skill_tools::a_call_to_a_tool_that_asks_the_person_says_it_comes_later_while_no_screen_can_answer` and `dispatch_refuses_while_off`; `skill_slash_command::command_follows_experimental`, `skill_rules_follow_experimental`, `a_tool_the_person_switched_off_stays_out_even_with_experimental_on`, `publish_and_upload_never_auto_allowed`, `entries_name_offered_tools`.
  3. **Run, one at a time, and expect the changed ones to fail**: `cd src-tauri && cargo test --test suite skill_gating::`, then `cargo test --test suite skill_slash_command::`, then `npx vitest run tests/lib/mcpTools.test.ts`.
  4. **Flip** `pub const SCREEN_READY: bool = true;` in `skills/ask.rs` (doc comment: "The Test Case Generator screen answers questions (Phase 3). `asking_offered` still needs the skill tools offered: Experimental on and Basic mode off.") and `export const SCREEN_READY = true;` in `mcpTools.ts` (same sentence). Change nothing else: `asking_offered`, `with_experimental_asking`, `asking_guard_for`, `refusal_text_asking`, `command_off` and `plan_allow_asking` keep their parameters and their "no screen" branches, which an older app's `/tools` answer (no `asking: true`) still reaches through the proxy.
  5. **Run, one at a time, and expect a pass**: `cargo test --test suite skill_gating::`, `cargo test --test suite skill_slash_command::`, `cargo test --test suite skill_tools::`, `cargo test --test suite ai_tools::`, `cargo test --test suite tcm_mcp::`, then `npx vitest run tests/lib/mcpTools.test.ts`.
  6. **Commit**:

```bash
git add src-tauri/src/skills/ask.rs src/lib/mcpTools.ts src-tauri/tests/suite/skill_gating.rs src-tauri/tests/suite/skill_slash_command.rs tests/lib/mcpTools.test.ts
git commit -F - <<'EOF'
feat(v2): offer ask_user, skill_publish and /tcm:generate-test-cases now the screen answers them

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
git log -1
```

---

### Task 15: the whole gate

**Files:** none new.

- [ ] **Step 1:** `npx tsc --noEmit`. Expect a clean result.
- [ ] **Step 2:** `npm test`, the full vitest run. If exactly one `tests/App.test.tsx` failure passes on a re-run, that is the known load flake. Any other failure is real: fix its root cause and never skip it. `tests/ui-consistency.test.ts` must pass unmodified.
- [ ] **Step 3:** `npm run build`. Expect the production build to pass, and the screen to land in its own lazy chunk (`TestCaseGenerator-*.js` in the build output).
- [ ] **Step 4:** `cd src-tauri && cargo test --test bindings`, then `git status --porcelain src/bindings.ts`. Expect no output (the bindings are current from Tasks 0 and 1).
- [ ] **Step 5:** `cd src-tauri && cargo test --tests`, the whole Rust suite (Task 0 and the asking switch touched Rust). This includes the DELETE/PUT scans (`ado::`, `ado_put::`), the network-error scan (`ado_network::`) and the cache tripwire. The tests marked `#[ignore]` stay out, as in CI.
- [ ] **Step 6: hand checks to leave for the owner** (jsdom does no layout or hit testing; these need a dev build with Experimental on and the kit installed):
  - the row appears after AI Bridge with no Ctrl number, and a saved generator tab leaves for Manual Entry when Experimental is switched off;
  - the diagrams render and scroll inside their frames;
  - a question panel arriving while the screen is open is clickable, with no overlay covering it; the toast's Open goes to the screen;
  - a publish question shows each page's diff (a new page all green; a changed page with only the moved words marked), and "No" leaves the wiki untouched;
  - `/tcm:generate-test-cases` is written into the assistant's commands once Experimental is on, and `ask_user` / `skill_publish` appear in the assistant's tool list;
  - the setup line from a wiki hit works pasted as is (its `--wiki` part is read as `skill_setup`'s `wiki`);
  - Send to queue lands on Import Test Cases with the cases in the PBI's queue, with the AI bridge both running and stopped.
- [ ] **Step 7: commit** any fix from the steps above (`fix(v2): ...`, same heredoc form and trailer). If nothing changed, there is no commit.
