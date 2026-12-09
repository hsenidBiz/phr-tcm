# Skills, Phase 3: the Test Case Generator screen. Implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to carry out this plan task by task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A normal, coded TCM screen, **Test Case Generator**, that hosts the `phx-test-case-generation` skill. It shows where the skill's workspace stands, what the assistant downloaded and drew, and the review and confirm steps the assistant raises. It hands generated cases to Import Test Cases. It sits in the `cases` group of the rail, behind Experimental.

**Architecture:**
- The webview only reads. All workspace state comes from Phase 2 commands (`skillWorkspaces`, `skillWorkspaceStatus`, `skillWorkspaceFile`, `skillAskPending`) and is re-read when Rust raises `SkillWorkspaceChanged` / `SkillAskChanged`.
- The webview answers asks (`skillAskAnswer`) and queues the design's cases (`skillUpload`). Nothing else writes.
- The screen is `src/screens/TestCaseGenerator/`, one job per file:
  - pure parsing and wording in `model.ts`;
  - query keys and hooks in `queries.ts`;
  - the panels: `FeaturePicker`, `StageTable`, `CommandLine`, `DocumentsPanel`, `AnalysisPanel`, `DesignPanel`, `SendToQueue`, `AskPanels`, `DiagramImage`;
  - the composition in `index.tsx`.
- Diagrams (SVG that Rust drew from assistant-supplied layout JSON) are shown as `<img src="blob:...">`, never as inline markup (ruling R1 below).
- Cases reuse View Test Cases' row (`ViewRow`, moved out of `ViewCases/index.tsx` as a pure move) and `CaseDetail`.

**Tech Stack:** React 19 + TypeScript, TanStack Query, vitest + Testing Library (jsdom), one small Rust command (tauri-specta).

**Spec:** `docs/superpowers/specs/2026-12-09-tcm-skills-design.md`, "Phase 3" and "Shared interfaces". Read both first. The skill this screen mirrors is `phx-test-case-generation` (steps `setup`, `analysis`, `design`, `upload`; registry states in its `references/registry.md`; wiki layout in `references/wiki-layout.md`).

---

## Assumed from Phase 1 (reconcile before starting)

Phase 1 lands first. This plan uses these names exactly. If Phase 1 named one differently, change this plan's use of it, never Phase 1.

- `src/lib/experimental.ts` exports `useExperimental(): boolean`, `isExperimental(): boolean`, `EXPERIMENTAL_SECTIONS: readonly Section[]`, plus the test helpers `setExperimentalForTest(on: boolean): void` and `resetExperimentalStore(): void`.
- `sectionShown(section, modules?, simple?)` in `src/lib/modules.ts` already returns `false` for every id in `EXPERIMENTAL_SECTIONS` while `isExperimental()` is false or Basic mode is on.
- `commands.skillsListInstalled(): Promise<Result<InstalledSkillView[], string>>`, where `InstalledSkillView` has at least `{ kit: string; name: string }`. The screen asks it whether `phx-test-case-generation` is installed.
- Settings → General has the "Experimental features" row, and the Skills card lives under it. The screen links there with `goToSection("settings")`.

## Assumed from Phase 2 (reconcile before starting)

Webview commands. Generated names, snake_case on the wire, `Result<_, String>` unless noted:

| Binding | Wire command and args | Returns |
|---|---|---|
| `commands.skillWorkspaces()` | `skill_workspaces` `{}` | `SkillWorkspaceSummary[]` |
| `commands.skillWorkspaceStatus(feature)` | `skill_workspace_status` `{ feature }` | `SkillWorkspaceStatus` |
| `commands.skillWorkspaceFile(feature, path)` | `skill_workspace_file` `{ feature, path }` | `string` (the file's text; Rust refuses `..`, absolute paths and anything outside the workspace) |
| `commands.skillAskPending()` | `skill_ask_pending` `{}` | `SkillAsk[]` |
| `commands.skillAskAnswer(id, answer)` | `skill_ask_answer` `{ id, answer }` | `null` |
| **Additional, needs reconciling:** `commands.skillUpload(feature, pbiId)` | `skill_upload` `{ feature, pbiId }` | `{ queued: number }`: the webview twin of the `skill_upload` tool (same Rust function). It turns `test-design/test-cases.json` into import JSON and adds it to that PBI's queue. |

**Controller ruling (2026-12-09, after reading the Phase 2 plan):** Phase 2 provides only `skill_ask_pending` and `skill_ask_answer` as webview commands. The other four in the table above (`skill_workspaces`, `skill_workspace_status`, `skill_workspace_file`, `skill_upload`) do NOT exist after Phase 2. Phase 3 therefore starts with **Task 0: webview commands for the workspace**: a new `src-tauri/src/commands/skill_workspace.rs` with those four commands, each a thin wrapper over the Phase 2 Rust functions in `src-tauri/src/skills/workspace/` and the Phase 2 upload mapper (the same functions the MCP routes call: no second implementation), each refusing unless `crate::experimental::on()`, registered in `lib.rs`'s `collect_commands!`, bindings regenerated, with suite tests in `src-tauri/tests/suite/skill_workspace_commands.rs` (refused while Experimental is off; `skill_workspace_file` refuses `..`, absolute paths and paths outside the workspace; `skill_upload` produces the same import JSON as the tool). The implementer of Task 0 reads the Phase 2 plan's workspace and upload tasks for the exact function names. The installed-skill check uses Phase 1's `commands.skillsListInstalled()`.

Events: `events.skillWorkspaceChanged` (`"skill-workspace-changed"`, payload `{ feature: string }`) and `events.skillAskChanged` (`"skill-ask-changed"`, payload ignored by this plan).

Types this plan reads. If Phase 2's differ, adapt `model.ts`'s readers only. The panels take `model.ts` shapes, never raw bindings.

```ts
type SkillStageState = "pending" | "drafted" | "published" | "stale";
type SkillUploadState = "pending" | "stale" | "done";
type SkillWorkspaceSummary = { feature: string; title: string; feature_path: string };
type SkillWorkspaceStatus = {
  feature: string;            // the slug, the workspace folder name
  title: string;              // the feature page's name
  feature_path: string;       // the wiki path of the feature page
  requirement_only: boolean;
  stages: {
    analysis: { state: SkillStageState; stale: string | null };
    design: { state: SkillStageState; stale: string | null };
    upload: { state: SkillUploadState; pbi: number | null };
  };
  next: "analysis" | "design" | "upload" | null;
  blocked: { step: "analysis" | "design" | "upload"; reason: string }[];
  inputs: { kind: "requirement" | "solution"; page: string; file: string; version: string }[];
  files: string[];            // workspace-relative paths that exist, "/" separated
};
type SkillAsk = {
  id: string; feature: string; kind: "review" | "confirm";
  title: string; prompt: string;
  files: string[];                                                 // review: the files to look at
  rows: { label: string; action: string; detail: string | null }[]; // confirm: the dry run
  comment: string | null;                                          // confirm: the exact task comment
};
type SkillAskAnswer = { yes: boolean; note: string | null };
```

The command lines assume that in TCM the skill's `--dir` takes the workspace's feature slug, and that `skill_setup` takes a wiki search hit's `path` (as `get_wiki_page` already does). Phase 2's `get_skill` preamble must say so.

## Rulings made in this plan

- **R1, diagrams:** an `<img>` from a `blob:` URL (`URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }))`), revoked on change and unmount. Not inline SVG, and not a data URL.
  - The SVG is drawn by Rust, but from layout JSON an assistant wrote, so its text labels are assistant-controlled.
  - An SVG loaded as an image runs no script, fires no handlers, and loads no external resources. So even a label that escapes Rust's encoding cannot reach `__TAURI_INTERNALS__`.
  - The CSP already allows `img-src 'self' data: blob:`, so nothing in `tauri.conf.json` changes.
  - Inline SVG would need a second, SVG-profile sanitiser beside `lib/markdown.ts`. It would also inherit the page's CSS, and one missed attribute would be script in the app's origin.
  - A data URL would work too. A blob keeps a large chart out of the DOM attribute and out of React's diffing.
  - The cost: the picture cannot follow theme tokens. Its colours are whatever Phase 2's drawer chose. The frame around it uses `bg-surface-2 border-border`.
- **R2, documents:** read-only through the existing `MarkdownView` (`renderMarkdown`: marked, then DOMPurify). No second renderer. Local image links (`![x](journeys.svg)`) are stripped before rendering (`stripLocalImages`), because the diagram has its own panel and the link would only show a broken image.
- **R3, the rail:** the row goes in the `cases` group, after AI Bridge, and is added to `NO_SHORTCUT`, so switching Experimental on moves no one's Ctrl+number (AI Bridge stays mod+8, Auto Test mod+9). It gets no rail pill: the "Experimental" pill is on the title only (`TITLE_NOTES`). Basic mode never shows it (Phase 1's gate).
- **R4, layout:** a normal scrolling screen. It is **not** added to the full-height lists (`App.tsx` `<main>` class, `CaseScreens` wrapper class). Those are for screens whose panes scroll inside themselves (Playwright, Crystal Reports, Settings' Modules page). This screen's panels stack and the page scrolls.
- **R5, asks:** shown as inline panels pinned above the tabs, not modal. The person is often typing in the assistant's window when one arrives. A modal would also hide the documents they need for a review. An ask that arrives while another screen is open raises one toast with an "Open" action.
- **R6, caching:** no `persistentQuery`. Workspace files are local and change under the assistant's hand, so they are read fresh (in-memory React Query, `staleTime: 0`), and nothing goes to disk. The chosen feature is a preference, stored like `prefs.ts` (`src/lib/generatorFeature.ts`), not in the cache.
- **R7, the PBI:** the screen reuses the context bar's current PBI (`pbi` / `onPickPbi` props, as every case screen does). It never blocks on one: only Send to queue and the `upload` line need it, and they say so.
- **R8, wiki search:** no webview wiki search exists today (only the MCP tool). Task 1 adds one thin command, `search_wiki_pages`, over the existing `AdoClient::search_wiki`. It is a read, and it is ungated like `search_pbis`.
- **R9, docs:** the help site must not name the screen while it is experimental. `/test case generator/i` joins `FORBIDDEN` in `docs-site/src/guard.test.ts`.

## Global Constraints

- Colours come from theme tokens only (`text-text`, `text-muted`, `text-faint`, `bg-surface`, `bg-surface-2`, `border-border`, `text-success`, `text-warning`, `text-danger`, `text-accent`, `bg-accent-soft`, ...). Never hardcode one; the gate checks it.
- Icons come from `src/lib/actionIcons.ts` (`<IconX aria-hidden />`), named for what the button does.
  - A new intent gets a new alias, even when the lucide picture is already exported under another name. This plan adds one: `ListPlus as IconSendToQueue`.
  - No `className` sizes on button icons.
- `tests/ui-consistency.test.ts` is a gate: never weaken it. No button label or aria-label ends in `…` or `...`.
- One job per file. Frontend tests go in `tests/`, mirroring `src/` (`tests/screens/TestCaseGenerator/*.test.tsx`, `tests/lib/generatorFeature.test.ts`).
- `src/bindings.ts` is generated: `cd src-tauri && cargo test --test bindings`. Never hand-edit it. Only Task 1 regenerates it, and Task 14 checks it.
- Caching only through `src/lib/cache.ts`. This plan adds no cache (R6).
- Wording: plain, short sentences. Say "Auto Test", never "Auto Run". Never name the Settings unlock. User-facing errors name no URL: show the command's error string as Rust gave it, and never a transport `toString()`.
- No HTTP DELETE or PUT anywhere in this plan. `.delete(` must not appear, even in comments.
- Run one npm or cargo command at a time, and wait for it. The machine is shared. Never set `CARGO_TARGET_DIR` or `--target-dir`.
- Commits use a Bash heredoc: `git commit -F - <<'EOF' ... EOF`, ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Confirm with `git log -1`. Work on `feat/skills-experimental`, never `main`.
- `tests/App.test.tsx` is slow and has a documented load flake. A single failure there that passes on a re-run is that flake; two different failures are not.

## Review Focus

1. **Diagram SVG never becomes DOM.** No `<svg>` from a workspace file is ever in the document; the only path is an `<img>` with a `blob:` URL. Pinned by Task 4 `the diagram is an image from a blob, never inline markup`.
2. **No ask is answered without a press.** Rendering, re-rendering on events, or switching features must never call `skill_ask_answer`. "No" sends `{ yes: false }`. An ask for another feature is listed, but cannot be answered from this feature's view. Pinned by Task 10 `nothing is answered until a button is pressed`.
3. **Experimental off really hides it, and moves no shortcut.** The row is absent while Experimental is off. With it on, the row has no Ctrl+number and AI Bridge / Auto Test keep theirs. A saved `test-case-generator` tab leaves for Manual Entry once hydrated with Experimental off. Pinned by Task 13 `the generator row follows Experimental and takes no Ctrl number` and `a saved generator tab leaves when Experimental is off`.
4. **The stage table never offers a blocked step.** A step in `blocked` shows its reason and no copyable line; the `next` step is marked. Pinned by Task 5 `a blocked step shows its reason and offers no command`.
5. **Refreshes are scoped.** `SkillWorkspaceChanged { feature: "a" }` re-reads feature `a`'s status and files, plus the workspace list, and never feature `b`'s. `SkillAskChanged` re-reads the pending asks. Pinned by Task 12 `a workspace event re-reads only that feature`.

---

### Task 1: `search_wiki_pages` command (Rust) and bindings

**Files:**
- Modify: `src-tauri/src/commands/discovery.rs` (add the command beside `search_pbis`)
- Modify: `src-tauri/src/lib.rs` (register `discovery::search_wiki_pages` beside `discovery::search_pbis_all`, around line 142)
- Regenerate: `src/bindings.ts`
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
- Produces (TS, generated): `commands.searchWikiPages(organization, project, query): Promise<Result<WikiHit[], AdoError>>`.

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
- [ ] **Step 4: regenerate the bindings**: `cd src-tauri && cargo test --test bindings`. Confirm that `src/bindings.ts` gained `searchWikiPages` and nothing unrelated changed (`git diff --stat src/bindings.ts`).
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

/** Wording and tone of a stage state, for the table's pill. */
export function stageLabel(state: SkillStageState | SkillUploadState): { text: string; tone: StageTone };
// pending -> "Not started"/muted, drafted -> "Drafted"/accent, published -> "Published"/success,
// stale -> "Out of date"/warning, done -> "Done"/success. Upload "stale" -> "Partly uploaded"/warning.

/** The line the person pastes into the assistant. */
export function commandLine(step: Step, ctx: { feature?: string; featurePath?: string; pbiId?: number | null }): string | null;
// setup    -> `/tcm:generate-test-cases setup "<featurePath>"`  (null without featurePath)
// analysis -> `/tcm:generate-test-cases analysis --dir <feature>`
// design   -> `/tcm:generate-test-cases design --dir <feature>`
// upload   -> `/tcm:generate-test-cases upload --pbi <pbiId> --dir <feature>` (null without pbiId)

/** Journey charts in drawing order: journeys.svg, or journeys-1.svg, journeys-2.svg ... */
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
```

- [ ] **Step 1: write the failing tests**

```ts
// tests/screens/TestCaseGenerator/model.test.ts
import { expect, test } from "vitest";
import {
  commandLine, edgeCases, journeyCharts, questionRows, readDesign, stageLabel, stripLocalImages, toCaseRow,
} from "../../../src/screens/TestCaseGenerator/model";

test("each state reads as a plain word with its tone", () => {
  expect(stageLabel("pending")).toEqual({ text: "Not started", tone: "muted" });
  expect(stageLabel("stale")).toEqual({ text: "Out of date", tone: "warning" });
  expect(stageLabel("done")).toEqual({ text: "Done", tone: "success" });
});

test("command lines carry the feature, and upload needs a PBI", () => {
  expect(commandLine("setup", { featurePath: "/HR/Leave" })).toBe('/tcm:generate-test-cases setup "/HR/Leave"');
  expect(commandLine("analysis", { feature: "leave" })).toBe("/tcm:generate-test-cases analysis --dir leave");
  expect(commandLine("upload", { feature: "leave", pbiId: 42 })).toBe("/tcm:generate-test-cases upload --pbi 42 --dir leave");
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
```

- [ ] **Step 2: run them, and expect failures**: `npx vitest run tests/screens/TestCaseGenerator/model.test.ts` (the module is missing).
- [ ] **Step 3: implement** `model.ts` to the interfaces above.
  - Table rows are split on `|`, trimmed, with the outer empty cells dropped.
  - `edgeCases` only reads rows under a `#### Edge cases` heading, until the next heading.
  - `questionRows` only reads under `## Summary`, until the next `## `.
  - `readDesign` treats any missing field as empty (`""`, `[]`, `null`) rather than throwing.
- [ ] **Step 4: run them, and expect a pass**, then run `npx tsc --noEmit`.
- [ ] **Step 5: commit** (`feat(v2): Test Case Generator model: stage wording, command lines, workspace file readers`, same heredoc form and trailer as Task 1).

---

### Task 3: View Test Cases' row, moved out and made reusable

**Files:**
- Create: `src/screens/ViewCases/ViewRow.tsx` (a pure move of `ViewRow` out of `src/screens/ViewCases/index.tsx`, lines ~52-139: the memo, its doc comment and its imports)
- Modify: `src/screens/ViewCases/index.tsx` (`import { ViewRow } from "./ViewRow"`)
- Modify: `src/screens/ViewCases/CaseDetail.tsx` (`onSaveNote` becomes optional)
- Test: `tests/screens/ViewCases/ViewRow.test.tsx`

**Interfaces:**
- `export const ViewRow` keeps every current prop, and gains three optional ones (absent means exactly today's behaviour):
  ```ts
  idLabel?: string;   // shown instead of `#${c.id}`; the expand button's name becomes `Expand ${idLabel}`
  meta?: string;      // shown instead of `${c.steps.length} steps · ${c.automation_status}`
  // onComment and onSaveNote become optional. Without onSaveNote the row passes none to CaseDetail.
  ```
- `CaseDetail({ c, note, onSaveNote }: { c: TestCaseFull; note: string; onSaveNote?: (text: string) => void })`: with no `onSaveNote`, the whole local-comment block (the bottom `border-t` div) is not drawn.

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
  expect(screen.queryByText(/Saved locally|Add a comment/i)).not.toBeInTheDocument();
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
// queries.ts. In-memory React Query only (R6). The keys are exported for useSkillEvents (Task 12).
export const generatorKeys = {
  workspaces: () => ["skill-workspaces"] as const,
  status: (feature: string) => ["skill-status", feature] as const,
  file: (feature: string, path: string) => ["skill-file", feature, path] as const,
  asks: () => ["skill-asks"] as const,
  installed: () => ["skills-installed"] as const,
};
export function useWorkspaces(): UseQueryResult<SkillWorkspaceSummary[], Error>;
export function useWorkspaceStatus(feature: string | null): UseQueryResult<SkillWorkspaceStatus, Error>;      // enabled: !!feature
export function useWorkspaceFile(feature: string | null, path: string | null): UseQueryResult<string, Error>;  // enabled: both
export function usePendingAsks(): UseQueryResult<SkillAsk[], Error>;
export function useGeneratorInstalled(): UseQueryResult<boolean, Error>;   // skillsListInstalled() has name === SKILL_NAME
// Each queryFn goes through unwrapStr(commands.x(...)) from lib/ipc, with staleTime: 0.

// CommandLine.tsx
export default function CommandLine(props: { line: string; label: string }): JSX.Element;
// A read-only mono line, plus a Button `aria-label={`Copy the ${label} command`}` showing <IconCopy aria-hidden /> and "Copy".
// copyText(line) from lib/clipboard; then toast.success("Copied. Paste it into the assistant.") or toast.error("Could not copy to clipboard.").

// StageTable.tsx
export default function StageTable(props: { status: SkillWorkspaceStatus; pbiId: number | null }): JSX.Element;
```
- `StageTable` is a `<table aria-label="Stages">` with rows Test analysis, Test design and Test cases (`upload`). The columns are Stage, State (a `stageLabel` pill: `text-success`, `text-warning`, `text-accent` or `text-muted` on `bg-surface-2`, with `label-trim`) and Next.
- In the Next cell:
  - a stage listed in `blocked` shows its `reason` as text and no `CommandLine`;
  - otherwise it shows `CommandLine` with `commandLine(step, { feature, pbiId })`;
  - the upload row with no PBI says "Pick a PBI in the bar above to upload these.";
  - a `stale` stage shows its `stale` reason under the pill.
- The `next` step's row carries `aria-current="step"` and an "Up next" pill.
- In requirement-only mode, a line above the table says: "Requirement only: this feature has no solution pages."

- [ ] **Step 1: write the failing test**

```tsx
// tests/screens/TestCaseGenerator/StageTable.test.tsx
import { fireEvent, render, screen, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import StageTable from "../../../src/screens/TestCaseGenerator/StageTable";

vi.mock("../../../src/lib/clipboard", () => ({ copyText: vi.fn(() => Promise.resolve()) }));
import { copyText } from "../../../src/lib/clipboard";

const status = (over: Record<string, unknown> = {}) => ({
  feature: "leave", title: "Leave", feature_path: "/HR/Leave", requirement_only: false,
  stages: { analysis: { state: "published", stale: null }, design: { state: "drafted", stale: null }, upload: { state: "pending", pbi: null } },
  next: "design", blocked: [{ step: "upload", reason: "The test design is not published yet." }],
  inputs: [], files: [], ...over,
}) as never;

test("a blocked step shows its reason and offers no command", () => {
  render(<StageTable status={status()} pbiId={42} />);
  const upload = screen.getByRole("row", { name: /Test cases/ });
  expect(within(upload).getByText("The test design is not published yet.")).toBeInTheDocument();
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
    stages: { analysis: { state: "stale", stale: "Requirement page Doc A changed on the wiki." }, design: { state: "published", stale: null }, upload: { state: "pending", pbi: null } },
  })} />);
  expect(screen.getByText("Pick a PBI in the bar above to upload these.")).toBeInTheDocument();
  expect(screen.getByText("Out of date")).toBeInTheDocument();
  expect(screen.getByText("Requirement page Doc A changed on the wiki.")).toBeInTheDocument();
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
  project: string;                       // pbi?.project || project, decided by index.tsx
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
  - picking a hit shows `CommandLine` with `commandLine("setup", { featurePath: hit.path })` and the sentence "Paste this into the assistant. It downloads the feature's requirement and solution pages into a new workspace.";
  - a search error shows `describeAdoError(err)` (lib/ipc), never a URL.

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

test("a wiki hit becomes the setup line to paste", async () => {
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
  expect(screen.getByText('/tcm:generate-test-cases setup "/HR/Leave"')).toBeInTheDocument();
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
export default function DocumentsPanel(props: { feature: string; inputs: SkillWorkspaceStatus["inputs"] }): JSX.Element;
```
- With no inputs: "No documents yet. Run setup to download the requirement and solution pages."
- Otherwise there is a list on the left, grouped under "Requirement" and "Solution". Each document is a button named by its file name without the folder or `.md`, with `aria-pressed` set when it is picked, and the wiki `version` beside it in `text-faint`. The first document is picked by default.
- On the right, `useWorkspaceFile(feature, picked.file)` is rendered through `MarkdownView` with `stripLocalImages`, with a heading "Read only" note: "Downloaded from the wiki. Change it there, then run setup again."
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
  { kind: "solution", page: "/HR/Leave/Solution/Design", file: "solution/Design.md", version: "v3" },
] as const;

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
      <DocumentsPanel feature="leave" inputs={[...inputs]} />
    </QueryClientProvider>,
  );
  return { reads, ...view };
}

test("documents are read from the workspace and drawn sanitised and read only", async () => {
  const { reads, container } = renderPanel();
  expect(await screen.findByRole("heading", { name: "Doc A" })).toBeInTheDocument();
  expect(reads).toEqual([{ feature: "leave", path: "requirement/Doc A.md" }]);
  expect(container.querySelector("[onerror]")).toBeNull();
  expect(screen.getByRole("button", { name: /Doc A/ })).toHaveAttribute("aria-pressed", "true");
  fireEvent.click(screen.getByRole("button", { name: /Design/ }));
  expect(await screen.findByRole("heading", { name: "Design" })).toBeInTheDocument();
  expect(screen.queryByRole("textbox")).toBeNull();
});

test("no documents yet says what to run", () => {
  render(
    <QueryClientProvider client={new QueryClient()}>
      <DocumentsPanel feature="leave" inputs={[]} />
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
export default function AnalysisPanel(props: { feature: string; files: string[] }): JSX.Element;
```
- With no `test-analysis/` file: "No test analysis yet. Copy the analysis command from the table above and paste it into the assistant."
- **User journeys**: one `DiagramImage` per `journeyCharts(files)`, each read through `useWorkspaceFile`. The alt text is "User journeys", or "User journeys, part 2" when there are several.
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
      <AnalysisPanel feature="leave" files={files} />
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
export default function DesignPanel(props: { feature: string; files: string[] }): JSX.Element;
// Mind map: DiagramImage of test-design/test-cases.svg (alt "Mind map of the test cases") when present.
// Cases: readDesign(test-design/test-cases.json). On error, show its sentence. Otherwise a count line
// ("12 test cases, 4 with an Azure DevOps ID.") and, per topic (an h3 with the topic path), a <ul>
// of ViewRow with toCaseRow's full/idLabel/meta, selected={false}, local open state per case
// (keyed by DesignCase.id), onCardClick no-op, onToggleOpen toggling it, and no onComment/onSaveNote.
// No test-design/ file: "No test design yet. It can start once the test analysis is published."

export default function SendToQueue(props: {
  feature: string;
  designState: SkillStageState;
  pbi: PbiHit | null;
  onOpenImport: () => void;
}): JSX.Element;
```
- `SendToQueue` explains: "Adds the test design's cases to the upload queue of the current PBI. You review and upload them in Import Test Cases, as with any import."
- Its button "Send to queue" (`<IconSendToQueue aria-hidden />`):
  - is disabled with `title="Publish the test design first"` unless `designState === "published"`;
  - is disabled with `title="Pick a PBI in the bar above first"` without a PBI;
  - when pressed, `unwrapStr(commands.skillUpload(feature, pbi.id))`, then `toast.success(`${queued} test cases added to the queue of PBI #${pbi.id}.`)`, then `onOpenImport()`;
  - on an error, `toast.error` with the command's error string, and it stays on the screen.
- Under the button: "After you upload them, paste this so the assistant writes the new IDs back into the test design:" followed by `CommandLine` with `commandLine("upload", { feature, pbiId: pbi?.id })` (left out without a PBI).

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
  { id: "TC02", type: "negative", priority: 3, title: "No balance", preconditions: [], steps: [], },
] }] });

function renderPanel(json = JSON_TEXT) {
  const files: Record<string, string> = { "test-design/test-cases.svg": "<svg/>", "test-design/test-cases.json": json };
  mockIPC((cmd, args) => (cmd === "skill_workspace_file" ? files[(args as { path: string }).path] : null));
  return render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <DesignPanel feature="leave" files={Object.keys(files)} />
    </QueryClientProvider>,
  );
}

test("the mind map and the cases, drawn with View Test Cases' rows", async () => {
  renderPanel();
  expect(await screen.findByRole("img", { name: "Mind map of the test cases" })).toBeInTheDocument();
  expect(await screen.findByText("2 test cases, 1 with an Azure DevOps ID.")).toBeInTheDocument();
  expect(screen.getByRole("heading", { name: "Apply" })).toBeInTheDocument();
  expect(screen.getByText("TC01 · #1234")).toBeInTheDocument();
  expect(screen.getByText("P3 · negative · 0 steps")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Expand TC01 · #1234" }));
  expect(await screen.findByText("Open Leave.")).toBeInTheDocument();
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
import SendToQueue from "../../../src/screens/TestCaseGenerator/SendToQueue";

afterEach(() => clearMocks());
const pbi = { id: 42, title: "Leave", work_item_type: "Product Backlog Item", project: "HR" };

test("send to queue queues the design for the PBI, then opens Import Test Cases", async () => {
  const calls: unknown[] = [];
  mockIPC((cmd, args) => { if (cmd === "skill_upload") { calls.push(args); return { queued: 12 }; } return null; });
  const open = vi.fn();
  render(<SendToQueue feature="leave" designState="published" pbi={pbi} onOpenImport={open} />);
  fireEvent.click(screen.getByRole("button", { name: "Send to queue" }));
  await waitFor(() => expect(open).toHaveBeenCalledTimes(1));
  expect(calls).toEqual([{ feature: "leave", pbiId: 42 }]);
  expect(screen.getByText("/tcm:generate-test-cases upload --pbi 42 --dir leave")).toBeInTheDocument();
});

test("it waits for a published design and a PBI", () => {
  const { rerender } = render(<SendToQueue feature="leave" designState="drafted" pbi={pbi} onOpenImport={() => {}} />);
  expect(screen.getByRole("button", { name: "Send to queue" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "Send to queue" })).toHaveAttribute("title", "Publish the test design first");
  rerender(<SendToQueue feature="leave" designState="published" pbi={null} onOpenImport={() => {}} />);
  expect(screen.getByRole("button", { name: "Send to queue" })).toHaveAttribute("title", "Pick a PBI in the bar above first");
});
```

- [ ] **Step 2: run both, and expect failures.**
- [ ] **Step 3: implement** the icon alias, `DesignPanel` and `SendToQueue`.
- [ ] **Step 4: run both, plus `npx vitest run tests/ui-consistency.test.ts`, and expect a pass.**
- [ ] **Step 5: commit**: `feat(v2): Test Case Generator design panel and Send to queue`.

---

### Task 10: `AskPanels`, the review and confirm steps

**Files:**
- Create: `src/screens/TestCaseGenerator/AskPanels.tsx`
- Test: `tests/screens/TestCaseGenerator/AskPanels.test.tsx`

**Interfaces:**
```ts
export default function AskPanels(props: {
  feature: string | null;                 // the feature on screen
  asks: SkillAsk[];
  onShowFeature: (feature: string) => void;
}): JSX.Element | null;
```
- `null` when `asks` is empty.
- Each ask for **this** feature is a `<section aria-label={ask.title}>` with `role="region"`, styled `border-accent bg-accent-soft`. It shows the `ask.prompt` as text.
  - `review`: lists `ask.files` (mono). The buttons are "Looks right" (`<IconConfirm aria-hidden />`, which answers `{ yes: true, note: null }`) and "Needs changes" (`<IconEdit aria-hidden />`). "Needs changes" opens a `Textarea aria-label="What needs to change"` and a "Send" button (`<IconPost aria-hidden />`), which answers `{ yes: false, note }` (or `note: null` when blank).
  - `confirm`: a `<table aria-label="What will be sent">` of `rows` (Item, Action, Detail). When `comment` is set, a "Comment on the task" block shows it as preformatted text. The buttons are "Yes, send it" (`<IconConfirm aria-hidden />`, `{ yes: true, note: null }`) and "No" (`<IconCancel aria-hidden />`, `{ yes: false, note: null }`).
  - Answering calls `unwrapStr(commands.skillAskAnswer(ask.id, answer))` once. While it is in flight, both buttons are disabled. On an error, `toast.error` shows its string, and the panel stays.
- An ask for **another** feature is one line: "A step for <feature> is waiting for you." with a "Show it" button (`<IconGoTo aria-hidden />`) calling `onShowFeature(ask.feature)`. It has no answer buttons.
- Nothing is ever answered from an effect.

- [ ] **Step 1: write the failing test**

```tsx
// tests/screens/TestCaseGenerator/AskPanels.test.tsx
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import AskPanels from "../../../src/screens/TestCaseGenerator/AskPanels";

afterEach(() => clearMocks());

const confirm = {
  id: "a1", feature: "leave", kind: "confirm", title: "Upload the test analysis", prompt: "Upload these to the wiki?",
  files: [], rows: [{ label: "Test analysis", action: "create", detail: "/HR/Leave/Test Analysis/Test analysis" }],
  comment: "Test analysis published.",
} as const;
const review = { id: "a2", feature: "leave", kind: "review", title: "Review the analysis", prompt: "Please review these files.",
  files: ["test-analysis/test-analysis.md"], rows: [], comment: null } as const;
const other = { ...review, id: "a3", feature: "payroll" } as const;

function answers() {
  const sent: unknown[] = [];
  mockIPC((cmd, args) => { if (cmd === "skill_ask_answer") sent.push(args); return null; });
  return sent;
}

test("nothing is answered until a button is pressed", async () => {
  const sent = answers();
  const { rerender } = render(<AskPanels feature="leave" asks={[confirm, other]} onShowFeature={() => {}} />);
  rerender(<AskPanels feature="leave" asks={[confirm, other]} onShowFeature={() => {}} />);
  rerender(<AskPanels feature="payroll" asks={[confirm, other]} onShowFeature={() => {}} />);
  rerender(<AskPanels feature="leave" asks={[confirm, other]} onShowFeature={() => {}} />);
  expect(sent).toEqual([]);
  const panel = screen.getByRole("region", { name: "Upload the test analysis" });
  expect(within(panel).getByRole("table", { name: "What will be sent" })).toHaveTextContent("/HR/Leave/Test Analysis/Test analysis");
  expect(within(panel).getByText("Test analysis published.")).toBeInTheDocument();
  fireEvent.click(within(panel).getByRole("button", { name: "No" }));
  await waitFor(() => expect(sent).toEqual([{ id: "a1", answer: { yes: false, note: null } }]));
});

test("another feature's step is pointed at, never answered here", () => {
  const sent = answers();
  const show = vi.fn();
  render(<AskPanels feature="leave" asks={[other]} onShowFeature={show} />);
  expect(screen.getByText("A step for payroll is waiting for you.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Looks right" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Show it" }));
  expect(show).toHaveBeenCalledWith("payroll");
  expect(sent).toEqual([]);
});

test("a review can ask for changes with a note", async () => {
  const sent = answers();
  render(<AskPanels feature="leave" asks={[review]} onShowFeature={() => {}} />);
  fireEvent.click(screen.getByRole("button", { name: "Needs changes" }));
  fireEvent.change(screen.getByRole("textbox", { name: "What needs to change" }), { target: { value: "EC3 is missing." } });
  fireEvent.click(screen.getByRole("button", { name: "Send" }));
  await waitFor(() => expect(sent).toEqual([{ id: "a2", answer: { yes: false, note: "EC3 is missing." } }]));
});
```

- [ ] **Step 2: run it, and expect a failure.**
- [ ] **Step 3: implement** `AskPanels`.
- [ ] **Step 4: run it, plus the ui-consistency gate, and expect a pass.**
- [ ] **Step 5: commit**: `feat(v2): Test Case Generator review and confirm panels for the assistant's asks`.

---

### Task 11: the screen, `index.tsx`

**Files:**
- Create: `src/screens/TestCaseGenerator/index.tsx`
- Test: `tests/screens/TestCaseGenerator/index.test.tsx`

**Interfaces:**
```ts
export default function TestCaseGenerator(props: {
  org: string;
  project: string;
  pbi: PbiHit | null;
  onOpenImport: () => void;
  onOpenSettings: () => void;
}): JSX.Element;
```
The screen, top to bottom:
1. While `useGeneratorInstalled()` is loading, a `Skeleton`.
2. Not installed: an empty state that says "The test case generation skill is not installed." and "Install it from Settings, under Experimental features, in the Skills card." It has a button "Open Settings" (`<IconSettings aria-hidden />`) that calls `onOpenSettings`. Nothing else is shown.
3. Installed:
   - `feature` is `useGeneratorFeature()` if it is still among the `useWorkspaces()` results; otherwise the only workspace, when there is exactly one; otherwise null.
   - A header line has `FeaturePicker`, with `project` = `pbi?.project || project`. Beside it is the PBI line: "PBI #42 Leave", or "No PBI picked. Pick one in the bar above to send cases to its queue."
   - `AskPanels` for `usePendingAsks().data ?? []`. Its `onShowFeature` is `setGeneratorFeature`.
   - No workspaces: the line "No workspace yet. Find the feature's wiki page above and paste the setup line into the assistant." Nothing below it.
   - With a feature: `StageTable`, then a tablist (`role="tablist" aria-label="Workspace"`, buttons `role="tab"` with `aria-selected`) with the tabs Documents, Analysis, Design and Send to queue. Each is backed by its panel, taking its data from `useWorkspaceStatus(feature)`.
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

const STATUS = {
  feature: "leave", title: "Leave", feature_path: "/HR/Leave", requirement_only: false,
  stages: { analysis: { state: "pending", stale: null }, design: { state: "pending", stale: null }, upload: { state: "pending", pbi: null } },
  next: "analysis", blocked: [], inputs: [], files: [],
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
  const props = renderScreen({ skills_installed: [] });
  expect(await screen.findByText("The test case generation skill is not installed.")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Open Settings" }));
  expect(props.onOpenSettings).toHaveBeenCalledTimes(1);
  expect(screen.queryByRole("table", { name: "Stages" })).toBeNull();
});

test("installed with no workspace says how to start one", async () => {
  renderScreen({ skills_installed: [{ kit: "qa-kit", name: "phx-test-case-generation" }], skill_workspaces: [], skill_ask_pending: [] });
  expect(await screen.findByText("No workspace yet. Find the feature's wiki page above and paste the setup line into the assistant.")).toBeInTheDocument();
});

test("one workspace opens by itself with its stages and tabs", async () => {
  renderScreen({
    skills_installed: [{ kit: "qa-kit", name: "phx-test-case-generation" }],
    skill_workspaces: [{ feature: "leave", title: "Leave", feature_path: "/HR/Leave" }],
    skill_workspace_status: STATUS, skill_ask_pending: [],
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

### Task 12: refresh on `SkillWorkspaceChanged` and `SkillAskChanged`

**Files:**
- Modify: `src/app/useBackendEvents.ts` (add `useSkillEvents`)
- Modify: `src/App.tsx` (call it once, beside `useGlobalBackendEvents()`, around line 218)
- Test: `tests/app/useSkillEvents.test.tsx`

**Interfaces:**
```ts
/** The assistant changed a skill workspace, or raised or settled an ask: the
 *  Test Case Generator's reads go stale. One ask arriving while another
 *  screen is open raises one toast that opens the screen. */
export function useSkillEvents(onGenerator: boolean, openGenerator: () => void): void;
```
- On `events.skillWorkspaceChanged`, invalidate:
  - `generatorKeys.workspaces()`;
  - `generatorKeys.status(feature)`;
  - every query whose key starts with `["skill-file", feature]` (a predicate on `q.queryKey[0] === "skill-file" && q.queryKey[1] === feature`).
- On `events.skillAskChanged`, invalidate `generatorKeys.asks()`. Then, when `!onGenerator`, read `commands.skillAskPending()`. If it holds an id not seen before by this hook (kept in a ref), show `toast.info("A skill step is waiting for your answer", { description: "Open Test Case Generator to answer it.", action: { label: "Open", onClick: openGenerator } })`.
- In `App.tsx`: `useSkillEvents(!workMode && section === "test-case-generator", () => goToSection("test-case-generator"))`. Guard with `useExperimental()`: when it is off, pass `onGenerator = true` so no toast is ever raised. The invalidations stay harmless.

- [ ] **Step 1: write the failing test**

```tsx
// tests/app/useSkillEvents.test.tsx
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { act, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import { useSkillEvents } from "../../src/app/useBackendEvents";
import { generatorKeys } from "../../src/screens/TestCaseGenerator/queries";

afterEach(() => clearMocks());

function Probe({ k, label }: { k: readonly unknown[]; label: string }) {
  const n = { current: 0 };
  const q = useQuery({ queryKey: k, queryFn: async () => `${label}:${Date.now()}-${(n.current += 1)}` });
  return <p data-testid={label}>{q.dataUpdatedAt}</p>;
}
function Host() {
  useSkillEvents(true, () => {});
  return (
    <>
      <Probe k={generatorKeys.status("a")} label="status-a" />
      <Probe k={generatorKeys.status("b")} label="status-b" />
      <Probe k={generatorKeys.file("a", "test-analysis/test-analysis.md")} label="file-a" />
      <Probe k={generatorKeys.asks()} label="asks" />
    </>
  );
}

test("a workspace event re-reads only that feature", async () => {
  mockIPC(() => null, { shouldMockEvents: true });
  render(<QueryClientProvider client={new QueryClient()}><Host /></QueryClientProvider>);
  await waitFor(() => expect(screen.getByTestId("status-a").textContent).not.toBe("0"));
  const before = (id: string) => screen.getByTestId(id).textContent;
  const [a, b, f, asks] = ["status-a", "status-b", "file-a", "asks"].map(before);
  await act(async () => { await emit("skill-workspace-changed", { feature: "a" }); });
  await waitFor(() => expect(before("status-a")).not.toBe(a));
  await waitFor(() => expect(before("file-a")).not.toBe(f));
  expect(before("status-b")).toBe(b);
  expect(before("asks")).toBe(asks);
  await act(async () => { await emit("skill-ask-changed", {}); });
  await waitFor(() => expect(before("asks")).not.toBe(asks));
});
```

- [ ] **Step 2: run it, and expect a failure.**
- [ ] **Step 3: implement** `useSkillEvents`, and wire it in `App.tsx`.
- [ ] **Step 4: run it, and expect a pass.** Then run `npx tsc --noEmit`.
- [ ] **Step 5: commit**: `feat(v2): refresh the Test Case Generator when the assistant changes a workspace or an ask`.

---

### Task 13: register `test-case-generator` everywhere

**Files:**
- Modify: `src/components/Sidebar.tsx`:
  - add `| "test-case-generator"` to `Section`;
  - in `CASE_ITEMS`, after the `ai` row, add `{ id: "test-case-generator", label: "Test Case Generator", icon: GlyphTestCaseGenerator, tone: "nav-ico nav-ico-test-case-generator", group: "cases" }`, with a comment: "Experimental (lib/experimental). Outside the Ctrl+N order, so switching it on renumbers nothing.";
  - add the id to `NO_SHORTCUT`.
- Modify: `src/components/navGlyphs.tsx`. Add `export function GlyphTestCaseGenerator(p: GlyphProps)` with `kind="test-case-generator"`, drawing lucide's **Network** icon geometry (copy the path data from `node_modules/lucide-react/dist/esm/icons/network.js`). Its nodes carry `className="ng-node ng-node-1"`, `-2` and `-3`. Add "Network" to the file's doc comment list.
- Modify: `src/index.css`. In the "Sidebar glyph motion" block, inside `@media (prefers-reduced-motion: no-preference)`, add `.group:hover .ng-test-case-generator .ng-node { animation: ng-node-pop 0.6s ease-out; transform-box: fill-box; transform-origin: center; }`, staggered `animation-delay` for `-2` and `-3`, and `@keyframes ng-node-pop { 0% { transform: scale(0.6); } 60% { transform: scale(1.12); } 100% { transform: scale(1); } }`. No colour values.
- Modify: `src/app/titles.ts`. Add `"test-case-generator": "Test Case Generator"` to `TITLES`, and set `TITLE_NOTES` to `{ "test-case-generator": "Experimental" }`.
- Modify: `src/lib/prefs.ts`. Add `"test-case-generator"` to `SECTIONS`, after `"ai"`.
- Modify: `src/lib/experimental.ts`. Add `"test-case-generator"` to `EXPERIMENTAL_SECTIONS` (a Phase 1 file; only this array changes).
- Modify: `src/lib/modules.ts`, **only if Phase 1 did not already do it**: `shouldLeaveHidden` also returns true for a section in `EXPERIMENTAL_SECTIONS`, so a saved experimental tab leaves once hydrated.
- Modify: `src/app/lazyScreens.ts`. Add `export const TestCaseGenerator = lazy(() => import("../screens/TestCaseGenerator"));` with the comment "Experimental; loaded the first time it is opened."
- Modify: `src/app/CaseScreens.tsx`:
  - import `TestCaseGenerator` and `useExperimental`;
  - render `{experimental && section === "test-case-generator" && <TestCaseGenerator org={org} project={project} pbi={pbi} onOpenImport={() => goToSection("import")} onOpenSettings={() => goToSection("settings")} />}`;
  - do **not** add the section to the full-height wrapper list (R4).
- Do not modify: the `App.tsx` `<main>` full-height list (R4).
- Modify: `tests/app/CaseScreens.modeSwitch.test.tsx`. Add `TestCaseGenerator: Stub` to its `lazyScreens` mock.
- Modify: `docs-site/src/guard.test.ts`. Add `/test case generator/i,` to `FORBIDDEN`, with the comment "Experimental: remove when it leaves Experimental." (R9).
- Test: `tests/components/Sidebar.test.tsx` (new tests), `tests/app/CaseScreens.generator.test.tsx` (new), `tests/lib/modules.test.ts` (one new test). `tests/lib/prefs.test.ts` and `tests/components/navGlyphs.test.tsx` already enumerate `CASE_ITEMS`, so they cover the new row with no edit.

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
import { resetExperimentalStore, setExperimentalForTest } from "../../src/lib/experimental";

test("a saved generator tab leaves when Experimental is off", () => {
  setExperimentalForTest(false);
  const shown = sectionShown("test-case-generator");
  expect(shown).toBe(false);
  expect(leaveTarget("test-case-generator", shown, true, false)).toBe("manual");
  expect(leaveTarget("test-case-generator", shown, false, false)).toBeNull();
  setExperimentalForTest(true);
  expect(sectionShown("test-case-generator")).toBe(true);
  resetExperimentalStore();
});
```

```tsx
// tests/app/CaseScreens.generator.test.tsx
// The generator's heading carries the Experimental pill, and its screen is
// drawn only while Experimental is on.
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
    TestCaseGenerator: (p: { pbi: unknown }) => <p>generator screen {p.pbi ? "with PBI" : "without PBI"}</p>,
  };
});
import CaseScreens from "../../src/app/CaseScreens";

afterEach(() => { clearMocks(); resetExperimentalStore(); });

function renderGenerator() {
  mockIPC(() => null);
  const noop = () => {};
  const props = {
    section: "test-case-generator", org: "acme", project: "HR", homeProject: "HR", allProjects: false, pbi: null, suite: null,
    modules: new Set<Module>(), caseSelection: null, runFolder: null, manageFocus: null, settingsFill: false, startOnModules: false,
    setPbi: noop, setSuite: noop, setCaseSelection: noop, setRunFolder: noop, setManageFocus: noop, setSection: noop,
    setWorkMode: noop, setSettingsFill: noop, setStartOnModules: noop, goToSection: noop, changeHomeProject: noop,
  } as unknown as Parameters<typeof CaseScreens>[0];
  return render(<QueryClientProvider client={new QueryClient()}><CaseScreens {...props} /></QueryClientProvider>);
}

test("the heading says Experimental and the screen shows while Experimental is on", () => {
  setExperimentalForTest(true);
  renderGenerator();
  expect(screen.getByRole("heading", { name: "Test Case Generator" })).toBeInTheDocument();
  expect(screen.getByText("Experimental")).toBeInTheDocument();
  expect(screen.getByText("generator screen without PBI")).toBeInTheDocument();
});

test("with Experimental off the screen is not drawn", () => {
  setExperimentalForTest(false);
  renderGenerator();
  expect(screen.queryByText(/generator screen/)).toBeNull();
});
```

- [ ] **Step 2: run them, and expect failures**: `npx vitest run tests/components/Sidebar.test.tsx tests/lib/modules.test.ts tests/app/CaseScreens.generator.test.tsx`.
- [ ] **Step 3: implement** every registration listed under Files.
- [ ] **Step 4: run the touched and enumerating suites, and expect a pass**: `npx vitest run tests/components tests/lib tests/app tests/tour docs-site/src/guard.test.ts`. Then run `npx tsc --noEmit`, which fails on any `Record<Section, ...>` missing the new id.
- [ ] **Step 5: commit**: `feat(v2): register the Test Case Generator screen behind Experimental`.

---

### Task 14: the whole gate

**Files:** none new.

- [ ] **Step 1:** `npx tsc --noEmit`. Expect a clean result.
- [ ] **Step 2:** `npm test`, the full vitest run. If exactly one `tests/App.test.tsx` failure passes on a re-run, that is the known load flake. Any other failure is real: fix its root cause and never skip it. `tests/ui-consistency.test.ts` must pass unmodified.
- [ ] **Step 3:** `npm run build`. Expect the production build to pass, and the screen to land in its own lazy chunk (`TestCaseGenerator-*.js` in the build output).
- [ ] **Step 4:** `cd src-tauri && cargo test --test bindings`, then `git status --porcelain src/bindings.ts`. Expect no output (the bindings are already current from Task 1).
- [ ] **Step 5:** `cd src-tauri && cargo test --test suite ado::`. This is the DELETE/PUT and network-error source scans. Task 1 touched Rust.
- [ ] **Step 6: hand checks to leave for the owner** (jsdom does no layout or hit testing):
  - with Experimental on in a dev build, the row appears after AI Bridge with no Ctrl number;
  - the diagrams render and scroll inside their frames;
  - an ask panel arriving while the screen is open is clickable, with no overlay covering it;
  - the toast's Open goes to the screen;
  - Send to queue lands on Import Test Cases with the cases in the PBI's queue.
- [ ] **Step 7: commit** any fix from the steps above (`fix(v2): ...`, same heredoc form and trailer). If nothing changed, there is no commit.
