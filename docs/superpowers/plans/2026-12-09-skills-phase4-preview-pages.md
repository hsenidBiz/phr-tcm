# Skills Phase 4: assistant-composed preview pages, for any skill

> For agentic workers: REQUIRED SUB-SKILL: superpowers:subagent-driven-development. Opus plans and reviews, Sonnet implements, never Fable. Steps use checkbox (`- [ ]`) syntax. No push, no release: the beta is cut by the release runbook after review.

**Goal:** an assistant can describe a preview page for ANY skill as a declarative JSON spec (`define_skill_page`), TCM validates and stores it, and the person sees it under Tools → Skill previews (Experimental), drawn only from TCM's own React blocks. `/tcm:convert-skill <skill>` tells an assistant how to get there.

**Spec:** `docs/superpowers/specs/2026-12-09-tcm-skills-design.md` - "Phase 4", "Risks" item 3, "Shared interfaces" (binding names: `define_skill_page`, section id `skill-previews`, event `SkillPageChanged { id: String }`, `EXPERIMENTAL_TOOLS`, `EXPERIMENTAL_SECTIONS`, `KNOWN_UI_BLOCKS`, `crate::experimental::on()`). The spec's `tcm.json` / `skills::manifest` was dropped by the owner on 2026-12-09 (Ruling 10); `KNOWN_TOOLS` and `KNOWN_UI_BLOCKS` now live in `skills::tcm_map`.

**Branch:** `feat/skills-phase4-previews`, from `main` (Phases 1-3 and the 2.5.3-beta.4 skills-update round are merged there).

**Architecture.** Rust owns the spec: it parses and validates it (`skills/page_data.rs` for the nine block data shapes, `skills/page_spec.rs` for the page structure), stores it (`skills/page_store.rs`, one JSON file per page under `<app local data>/skill-pages/`, the folder `skills::runtime::pages_root()` answers), and resolves it for the webview (`skills/page_view.rs`, which reads workspace files read-only through the same helpers as `skills::workspace::view::file_in` and turns every section into a typed `BlockData`). The bridge (`ai_bridge/skill_page_routes.rs`) and MCP layer (`mcp/skill_tools.rs`, `mcp/dispatch.rs`) expose three experimental tools. The webview never sees raw spec JSON: it gets typed `SkillPageView` through generated bindings, and maps each `BlockData` variant to one component in `src/screens/SkillPreviews/blocks/`.

**Tech stack:** Rust (serde_json, specta, tauri-specta events), React 19 + TS, vitest + Testing Library, `@tauri-apps/api/mocks`.

---

## Reconciled with merged code (2026-12-10)

This plan was written before Phases 1-3 were built. Every name below was checked against `main` at `8a3ec50e` and the plan uses the real one. Nothing listed in the spec's Shared interfaces is renamed.

| Assumed (2026-12-09) | Real name / path on `main` | Where used |
|---|---|---|
| `skills/mod.rs` declares `pub mod manifest;` | No `manifest` module. `skills/mod.rs` declares `ask, draw, drift, events, index, install, listing, local, pairwise, runtime, skill_md, skill_text, source, tcm_map, workspace`; this plan adds `page_data, page_spec, page_store, page_view` | Tasks 1-4 |
| `skills::manifest::parse` (`tcm.json`) and `proposed_manifest` | Dropped by the owner (2026-12-09): the script→tool map is built in, keyed by skill name (`skills/tcm_map.rs`), and install/update checks flag drift (`skills/drift.rs`). `proposed_manifest` removed everywhere | Ruling 10, page spec, Tasks 2, 4, 6, 8, 11 |
| `skills::manifest::KNOWN_TOOLS` / `KNOWN_UI_BLOCKS` | `skills::tcm_map::KNOWN_TOOLS` (already lists `define_skill_page`) / `skills::tcm_map::KNOWN_UI_BLOCKS` (already all nine; nothing to append) | Tasks 1, 2 |
| `crate::fs_safe::safe_entry` + `canonicalize` / `starts_with` | `crate::fs_safe::safe_entry(name) -> Option<Vec<&str>>` exists; workspace reads use `skills::workspace::feature_dir_in` (name check, feature folder not a link) + `skills::workspace::join_no_links` (`pub(crate)`, refuses any link part) + `skills::local::read_capped(path, max) -> Result<Option<String>, ReadError>`, exactly as `skills::workspace::view::file_in` does | Task 4 |
| Phase 2 feature slug `^[a-z0-9][a-z0-9-]{0,63}$` | `skills::workspace::valid_feature`: `^[a-z0-9]+(-[a-z0-9]+)*$`, at most 60 chars, a name Windows takes literally | Page spec table, Task 2 |
| Workspace root `app_local_data_dir()/skill-work/`, `page_store::workspace_dir` | `skills::runtime::work_root()`, set once in `lib.rs` setup by `skills::runtime::set_roots(library, data.join("skill-work"))`; no second copy | Rulings 5, Tasks 4, 5, 7 |
| `page_store::set_root` / `configured_root` (own `Mutex<Option<PathBuf>>`) | New `skills::runtime::set_pages_root(PathBuf)` / `pages_root() -> Result<PathBuf, String>` beside `set_roots`, answering `runtime::NOT_READY` until set (no test sets the roots) | Tasks 3, 5, 7 |
| `PAGES_NOT_READY` | `skills::runtime::NOT_READY` ("Test Case Manager is still starting: try again in a moment.") | Task 5 |
| `page_store::on_page_changed` (own listener list) | `skills::events::on_page_changed` / `page_changed`, beside `on_workspace_changed` in `skills/events.rs` (same copy-out-then-call shape) | Tasks 3, 7 |
| New `serial::skill_pages()` lock | Existing `serial::skill_events()` ("Held alone"); `serial.rs` unchanged | Tasks 3, 7 |
| `/tools` answer `"experimental": bool` | Real: `"experimental": crate::experimental::tools_offered()` (already false in Basic mode), plus `"asking"` and, once known, `"app_simple_mode"` | Task 6 |
| `ai_bridge::experimental_guard_for(path, on)` | `experimental_guard_for(path: &str, offered: bool) -> Option<(u16, String)>`, refusing every `/skills/` path with `(404, ai_bridge::EXPERIMENTAL_OFF)`; called once in `route_as` | Task 5 |
| `ai_bridge/skill_routes.rs` | Exists: `mod skill_routes;` + `pub use self::skill_routes::*;` in `ai_bridge/mod.rs`; every route is `pub async fn` with an `_in` twin taking the folders; errors are `skills::workspace::common::reply(code, text)` = `{"error": text}`; file work runs in `skills::workspace::common::blocking` | Task 5 (`_at` twins renamed `_in`) |
| Catalogue entries in `mcp/catalogue.rs` | Skill tool entries live in `mcp/skill_tools.rs` `skill_tool_entries()` (the main literal is at the macro recursion limit) | Task 6 |
| `src/lib/mcpTools.ts` `EXPERIMENTAL_TOOLS` | Exists; `tests/lib/mcpTools.test.ts` already checks it equals the Rust list and that each name has an `MCP_TOOLS` row, so no Rust mirror test is added | Task 6 |
| `EXPERIMENTAL_TOOLS` count | 11 today; `tests/suite/skill_tools.rs` `catalogue_has_the_skill_tools` pins `len() == 11` → 14 | Task 6 |
| `write_commands_in(tmp, &[..], ...)` writing `tcm/convert-skill.md` | `v2_lib::commands::ai_tools::write_commands_with(dir, &effective)` writes `<dir>/<stem>.md`; `tests/suite/ai_tools.rs` `every_tool_gets_a_command_and_each_describes_itself` pins the stem list (`[&str; 11]`) | Task 8 |
| "Settings, Experimental, Skills" | `get_skill`'s own sentence: "Settings → Experimental → Skills" | Task 8 |
| `EXPERIMENTAL_SECTIONS` holds `"test-case-generator"` | Yes; `tests/lib/experimental.test.ts` asserts `toEqual(["test-case-generator"])`, so that test is updated | Task 9 |
| `TITLE_NOTES` carries `"test-case-generator": "Experimental"` | Yes | Task 9 |
| `CaseScreens` renders via `sectionShown(...)` | The generator renders `{experimental && section === "test-case-generator" && ...}` (the shell's `leaveTarget` bounces Basic mode); `tests/app/CaseScreens.generator.test.tsx` and `CaseScreens.modeSwitch.test.tsx` mock every `lazyScreens` export | Task 9 |
| New `tests/components/Sidebar.skillPreviews.test.tsx` | The generator's rail tests live in `tests/components/Sidebar.test.tsx` and `tests/lib/modules.test.ts`; extend those | Task 9 |
| `PREVIEWS_NEED_EXPERIMENTAL` | `crate::experimental::require()` / `require_on(on)` with `experimental::NOT_ON` ("Turn on Experimental features in Settings → General first."), as every skill command does | Tasks 7, 12 |
| Sync commands taking `AppHandle`, `skills::installed(&app, name)` | `commands/skill_workspace.rs` pattern: `async`, `crate::experimental::require()?`, roots from `skills::runtime`, work in `skills::workspace::common::blocking`; installed via `skills::installed_in(&runtime::library_root()?, name)` | Task 7 |
| `svgDataUrl.ts` (`data:` URL) | Phase 3 already shows untrusted SVG as an `<img>` from a `blob:` URL (`src/screens/TestCaseGenerator/DiagramImage.tsx`, its ruling R1); its effect moves to `src/hooks/useSvgImageUrl.ts` and both use it | Ruling 2, Tasks 10, 11 |
| `DeleteConfirm` for Remove | `src/components/DeleteConfirm.tsx` is the Azure DevOps Test Case delete dialog (calls `deleteTestCases`); a small `Modal` (`src/components/ui/modal.tsx`) confirm is used instead | Task 12 |
| "Copy command" button | `src/screens/TestCaseGenerator/CommandLine.tsx` (`{ line, label }`, button "Copy the <label> command") is reused | Task 12 |
| Events test pattern from `tests/screens/ApiTemplates/index.test.tsx` | `tests/app/useSkillEvents.test.tsx`: `mockIPC(() => null, { shouldMockEvents: true })` + `emit(...)` | Task 12 |
| Query error type `string` | `UseQueryResult<T, Error>` with `unwrapStr` from `src/lib/ipc`, as `src/screens/TestCaseGenerator/queries.ts` | Task 12 |
| "`skillAsk` stores" in the safety scan | The real ask lives in `src/screens/TestCaseGenerator/` (`queries.ts` `usePendingAsk`, `AskPanels.tsx`); type-only imports from `bindings` are allowed (blocks need the `BlockData` types) | Task 11 |
| Backlog line "built on `feat/skills-experimental`" | `feat/skills-phase4-previews` | Task 13 |

## Global constraints

- **No markup from an assistant is ever loaded.** No `dangerouslySetInnerHTML`, `innerHTML`, `<iframe>`, `srcDoc`, `eval`, `new Function` or `<object>` anywhere under `src/screens/SkillPreviews/`. Markdown goes through `src/components/MarkdownView.tsx` (marked + DOMPurify); SVG goes into an `<img>` as a `blob:` URL from `src/hooks/useSvgImageUrl.ts` (shared with Phase 3's `DiagramImage`), never into the DOM. (Task 11 holds the scan.)
- **A preview never writes.** Blocks import nothing from `src/bindings.ts` (type-only imports excepted), `@tauri-apps/*`, `src/lib/ipc.ts` or any store that reaches Rust. `review_panel` and `confirm_dialog` answers stay in component state. The only IPC on the screen is in `src/screens/SkillPreviews/index.tsx` / `queries.ts`: list, read, remove a preview (a local file).
- **No general skill tools** (owner rule, 2026-12-09): no `publish_wiki_page`, `add_cases_to_queue` or `skill_workspace` tool, nor any other; this phase adds exactly `define_skill_page`, `list_skill_pages`, `remove_skill_page`.
- **Tests:** every Rust test lives in `src-tauri/tests/suite/<module>.rs` with a `mod` line in `suite/main.rs` - never `#[cfg(test)]` in `src/`, never a new file directly under `tests/`. Frontend tests in `tests/` mirroring `src/`.
- **Bindings** are generated: `cd src-tauri && cargo test --test bindings`, then commit `src/bindings.ts`. Never hand-edit it. No `serde_json::Value` crosses IPC (the bindings have no `JsonValue`): the webview gets typed structs only.
- **UI rules:** theme tokens only (`text-text`, `text-muted`, `bg-surface`, `border-border`, `text-warning`, `bg-warning/15`...); icons only from `src/lib/actionIcons.ts`, `aria-hidden` on every button icon, never sized by hand; small pills use `label-trim`; no button label ends in `…` or `...`. `tests/ui-consistency.test.ts` is never weakened.
- **One job per file.** Every new Rust and TS file below has one job, named in its header comment.
- **Messages** to the person name no path or URL; messages to the assistant name the spec field (`sections[2].source.path`), never a disk path.
- **Shared machine:** run one build or test command at a time and wait for it. One cargo cache (`src-tauri/target`); never set `CARGO_TARGET_DIR`.
- **Commits:** Bash heredoc only (`git commit -F - <<'EOF' ... EOF`), every message ending with the line `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Confirm with `git log -1`.
- **Gates** (one at a time, Task 13): `cd src-tauri && cargo test --tests`; `cd src-tauri && cargo test --test bindings`; `npm test`; `npx tsc --noEmit`; `npm run build`.

## Rulings (made here, reviewers check them)

1. **Confirm / review blocks are local only, never the real `ask_user` store.** The real store answers a blocking assistant call, and the assistant may act on a yes (Phase 2's `skill_publish` writes to the wiki after a confirm). A preview has no assistant waiting and must never be able to cause a write, so its answer lives in React state and is shown back with "In a preview this answer stays on this screen." A local answer cannot be mistaken for, or raced into, a pending real question.
2. **SVG through an `<img>` from a `blob:` URL, no sanitizer** - the same path as Phase 3's `DiagramImage` (its ruling R1), through one shared hook, `src/hooks/useSvgImageUrl.ts`. The CSP already allows `img-src 'self' data: blob:`; an SVG loaded as an image runs no script, fires no handlers and fetches nothing. Inlining would need a second sanitizer (DOMPurify SVG profile) and a new allowlist to keep right forever - the bet `src/lib/markdown.ts` warns about. As defence in depth, Rust refuses an SVG with `<script`, `<foreignObject`, an `on...=` attribute, or an `href` / `xlink:href` not starting with `#`, so a stored spec stays plain.
3. **Markdown** (`markdown` block and `document_viewer`) is drawn by the existing `MarkdownView`, whose links leave for the system browser.
4. **`tool_result` is a snapshot.** The assistant embeds the answer it got from a named TCM tool (`tool` must be in `KNOWN_TOOLS`). TCM never re-runs a tool to draw a page; the badge reads "From <tool>, as the assistant received it".
5. **`workspace_file` is read when the page is opened**, read-only, only inside `app_local_data_dir()/skill-work/<feature>/` (`skills::runtime::work_root()` joined with the feature), at most 512 KiB. A file not there yet is a warning at define time (the skill may write it later) and a sentence inside that section when viewed.
6. **`stand_in` data is always labelled** "Stand-in data" in a warning-tone pill on its section.
7. **Rail placement:** `skill-previews` sits in the `advanced` group ("Tools"), after Crystal Reports, in `NO_SHORTCUT` (no Ctrl+number) and not in `BASIC_ORDER`. It is a tool for people building skills, not an everyday case screen.
8. **Storage:** `app_local_data_dir()/skill-pages/<id>.json` (hangs off the identifier, so a dev build keeps its own), written with `ai_tools::atomic_write`. Defining an existing id replaces it. At most 50 pages.
9. **A page's skill need not be installed** (a skill being written may only be a local folder); the screen shows "Installed" / "Not installed" from the installed-skill lookup (`skills::installed_in`).
10. **No manifest, no `proposed_manifest` (owner reversal, 2026-12-09).** TCM reads no `tcm.json`: what TCM does in place of a skill's scripts is built in, keyed by skill name (`skills/tcm_map.rs`), and the install/update checks flag drift (`skills/drift.rs`). Connecting a new skill's scripts to TCM tools is therefore a TCM change (a `tcm_map` entry plus a TCM release), not something an assistant or a page can hand over. A page spec has no `proposed_manifest` field (sent, it is refused as an unknown field), the screen has no Copy hand-off, and `/tcm:convert-skill` tells the assistant exactly that: the preview page is what it can do now, and its script-to-tool list goes into its answer to the person for whoever makes the TCM change.
11. **No disk cache** for pages in the webview: they are local files, read with a plain `useQuery` and invalidated by `SkillPageChanged`. `src/lib/cache.ts` is not involved.
12. **Rulings on the planner's open questions (controller, 2026-12-10).** (a) `define_skill_page` and `list_skill_pages` stay out of `CLAUDE_SKILL_RULES` / `CURSOR_SKILL_ENTRIES`: defining writes a local file, so Claude Code asks each time - cost: one permission prompt per call. (b) Person-facing sentences use the house wording `Settings → Logs has the details`. (c) `skill` accepts any name `crate::fs_safe::plain_folder_name` accepts (at most 64 chars), so a local-folder skill with capitals can have a preview page - cost: none.

## Review Focus

1. A preview never writes or reaches a real question - Task 11 `tests/screens/SkillPreviews/safety.test.ts` ("blocks import no IPC") and Task 10 `ConfirmDialog` / `ReviewPanel` tests ("answering calls no command").
2. No assistant markup reaches the DOM - Task 11 safety scan ("no innerHTML/iframe/srcDoc") + Task 10 `DiagramArea` test (an `<img>` with a `blob:` URL, no `<svg>` from the data) + Task 1 `svg_with_script_or_outside_link_is_refused`.
3. Workspace reads cannot leave `skill-work/<feature>/` - Task 4 `workspace_paths_that_escape_are_refused` (`..`, absolute, drive, backslash, UNC, a junction) and Task 2 `workspace_path_rules_are_checked_at_define_time`.
4. Experimental off hides and refuses all three tools, their routes and the command - Task 6 `page_tools_are_listed_only_with_experimental_on`, Task 5 `skill_page_routes_are_refused_while_experimental_is_off`, Task 8 `convert_skill_command_follows_define_skill_page`.
5. The assistant gets every error at once, in exact words, and nothing is stored on a refusal - Task 2 `every_error_is_reported_at_once_with_its_field` and Task 5 `a_refused_spec_saves_nothing_and_lists_every_error`.

---

## The page spec (pinned)

Sent as `define_skill_page({ "spec": <object> })`. A spec given as a JSON string is parsed first (assistants sometimes stringify). Unknown keys are refused at the page, section and source levels; inside block data (cases, questions...) unknown keys are ignored, because that data may come from a skill's own files.

```json
{
  "schema": 1,
  "id": "phx-test-design-preview",
  "title": "Test design, inside TCM",
  "skill": "phx-test-design",
  "summary": "optional, at most 500 characters",
  "sections": [
    { "block": "document_viewer", "title": "Requirement", "source": { "kind": "workspace_file", "feature": "leave-carry-forward", "path": "requirement.md" } },
    { "block": "stage_table", "source": { "kind": "tool_result", "tool": "skill_status", "result": [ { "stage": "analysis", "state": "drafted" } ] } },
    { "block": "confirm_dialog", "title": "Publish?", "source": { "kind": "stand_in", "value": { "question": "Publish the analysis to the wiki?", "detail": "Two pages and one attachment." } } }
  ]
}
```

| Field | Rule |
|---|---|
| `schema` | required, exactly `1` |
| `id` | required, `^[a-z0-9][a-z0-9-]{0,63}$` |
| `title` | required, trimmed, 1-120 chars |
| `skill` | required, at most 64 chars, `crate::fs_safe::plain_folder_name` (the rule a local-folder skill's name already meets; Ruling 12) |
| `summary` | optional string, at most 500 chars |
| `sections` | required array, 1-20 items |
| `sections[i].block` | one of `document_viewer`, `file_picker`, `diagram_area`, `case_list`, `question_list`, `stage_table`, `review_panel`, `confirm_dialog`, `markdown` |
| `sections[i].title` | optional, trimmed, 1-80 chars |
| `sections[i].source.kind` | `workspace_file` (`feature`, `path`), `tool_result` (`tool`, `result`) or `stand_in` (`value`) |
| `source.feature` | `skills::workspace::valid_feature` (Phase 2's workspace name: lowercase letters and digits in parts joined by single hyphens, at most 60 chars) |
| `source.path` | relative, `/`-separated, no empty part, no `.` or `..` part, no `\`, no `:`, at most 256 chars; extension by block (below); `""` allowed only for `file_picker` (the feature folder itself) |
| `source.tool` | a member of `skills::tcm_map::KNOWN_TOOLS` |
| whole spec | `serde_json::to_string(spec).len()` at most `MAX_SPEC_BYTES = 49_152` |

A top-level `proposed_manifest` key is no longer a field (Ruling 10): it gets the ordinary `spec: unknown field "proposed_manifest"` error.

**Block data** (the shape of `stand_in.value`, `tool_result.result`, and of a workspace file once read):

| Block | Data | Workspace file | Limits |
|---|---|---|---|
| `document_viewer` | string (markdown) | `.md`, `.txt` | 65 536 chars |
| `markdown` | string (markdown) | `.md` | 32 768 chars |
| `file_picker` | array of strings (file names) | a folder (`""` or a folder path): its file names, sorted, no recursion | 200 names, each 1-200 chars |
| `diagram_area` | string starting (after whitespace / an XML prolog) with `<svg` | `.svg` | 262 144 bytes; no `<script`, `<foreignObject`, `on[a-z]+\s*=`, or `href=`/`xlink:href=` whose value does not start with `#` (case-insensitive) |
| `case_list` | array, or `{ "cases": array }`, of `{ title: string (1-256), priority?: 1-4, tags?: string[], preconditions?: string, steps?: [{ action: string, expected?: string }] }` | `.json` | 300 cases, 50 steps each |
| `question_list` | array of `{ question: string (1-500), answer?: string }` | `.json` | 200 |
| `stage_table` | array of `{ stage: string (1-80), state: string (1-40), note?: string }` | `.json` | 50 |
| `review_panel` | `{ prompt: string (1-500), items?: string[] }` | not allowed (`stand_in` / `tool_result` only) | 50 items |
| `confirm_dialog` | `{ question: string (1-300), detail?: string (at most 2000) }` | not allowed | - |

**Exact assistant-facing messages** (constants or `format!` in `page_spec.rs` / `page_data.rs`; `<i>` is the section index, `<x>` the given value, `<field>` the dotted path):

- `spec: not readable JSON - send one JSON object`
- `spec: must be a JSON object`
- `spec: <n> bytes - a page is at most 49152 bytes; put long text in workspace files`
- `<field>: unknown field "<k>"`
- `schema: must be 1`
- `id: required - lowercase letters, digits and hyphens, 1 to 64 characters, starting with a letter or digit`
- `id: "<x>" is not lowercase letters, digits and hyphens (1 to 64, starting with a letter or digit)`
- `title: required, 1 to 120 characters`
- `skill: required - the skill's folder name, at most 64 characters`
- `skill: "<x>" is not a plain folder name`
- `summary: at most 500 characters`
- `sections: give 1 to 20 sections`
- `sections[<i>].block: "<x>" is not a block - use one of document_viewer, file_picker, diagram_area, case_list, question_list, stage_table, review_panel, confirm_dialog, markdown`
- `sections[<i>].title: 1 to 80 characters`
- `sections[<i>].source.kind: "<x>" is not a source - use workspace_file, tool_result or stand_in`
- `sections[<i>].source.feature: the feature's workspace name, lowercase letters, digits and hyphens`
- `sections[<i>].source.path: a relative path inside the feature's workspace, with / between parts and no . or ..`
- `sections[<i>].source.path: a <block> reads <exts>` (e.g. `a diagram_area reads .svg`, `a document_viewer reads .md or .txt`, `a file_picker reads a folder`)
- `sections[<i>].source: a <block> holds its own question - give it as stand_in or tool_result, not workspace_file`
- `sections[<i>].source.tool: "<x>" is not a TCM tool - use one of <KNOWN_TOOLS joined by ", ">`
- `<field>: <shape sentence>` where `<field>` is `sections[<i>].source.value` or `.result`, and the shape sentences are, per block:
  - `a document_viewer is markdown text` / `a markdown section is markdown text`
  - `a file_picker is a list of file names`
  - `a diagram_area is an SVG drawing starting with <svg`
  - `a case_list is a list of cases, each with a title` (and `case <n>: priority is 1 to 4`, `case <n>: steps are { action, expected }`)
  - `a question_list is a list of { question, answer }`
  - `a stage_table is a list of { stage, state, note }`
  - `a review_panel is { prompt, items }`
  - `a confirm_dialog is { question, detail }`
  - `at most <n> <items>` / `at most <n> characters`
- `<field>: the SVG has <what> - TCM shows plain drawings only` (`<what>` is `a script`, `a foreignObject`, `an event attribute` or `an outside link`)
- Refusal header (route, 400): `The page was not saved. Fix every error and send the whole spec again:` then one `- <message>` line per error.
- Page cap (route, 409): `There are already 50 preview pages - remove one with remove_skill_page, or ask the person to remove one in Skill previews.`
- Success (200, JSON): `{ "id": "...", "replaced": bool, "warnings": [string], "where": "TCM: Tools, Skill previews" }` with warnings `sections[<i>].source: <feature>/<path> is not in the workspace yet - the section says so until the skill writes it`.

Route error answers (400, 404, 409, 503) are sent the way every `/skills/` route sends them: `skills::workspace::common::reply(code, text)`, i.e. `{"error": "<text>"}` with the text above.

---

## Task 1: block data shapes (`skills/page_data.rs`)

**Files:**
- Create: `src-tauri/src/skills/page_data.rs`
- Modify: `src-tauri/src/skills/mod.rs` (`pub mod page_data;`). `skills/tcm_map.rs` is NOT modified: its `KNOWN_UI_BLOCKS` already holds all nine.
- Test: `src-tauri/tests/suite/skill_page_data.rs` + `mod skill_page_data;` in `suite/main.rs`

**Interfaces:**
```rust
pub const BLOCKS: [&str; 9] = ["document_viewer", "file_picker", "diagram_area", "case_list",
    "question_list", "stage_table", "review_panel", "confirm_dialog", "markdown"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind { DocumentViewer, FilePicker, DiagramArea, CaseList, QuestionList, StageTable, ReviewPanel, ConfirmDialog, Markdown }

impl BlockKind {
    pub fn parse(s: &str) -> Option<BlockKind>;
    pub fn name(self) -> &'static str;
    /// Extensions a workspace file may have for this block; `None` = workspace files refused (review/confirm);
    /// `Some(&[])` = a folder (file_picker).
    pub fn workspace_exts(self) -> Option<&'static [&'static str]>;
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct PreviewStep { pub action: String, pub expected: Option<String> }
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct PageCase { pub title: String, pub priority: Option<u8>, pub tags: Vec<String>, pub preconditions: Option<String>, pub steps: Vec<PreviewStep> }
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct PreviewQuestion { pub question: String, pub answer: Option<String> }
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct PreviewStage { pub stage: String, pub state: String, pub note: Option<String> }

#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
#[serde(tag = "block", rename_all = "snake_case")]
pub enum BlockData {
    DocumentViewer { text: String },
    FilePicker { files: Vec<String> },
    DiagramArea { svg: String },
    CaseList { cases: Vec<PageCase> },
    QuestionList { questions: Vec<PreviewQuestion> },
    StageTable { stages: Vec<PreviewStage> },
    ReviewPanel { prompt: String, items: Vec<String> },
    ConfirmDialog { question: String, detail: Option<String> },
    Markdown { text: String },
}

/// Data for `kind` from a JSON value; `field` prefixes every message. Every problem, not the first.
pub fn block_data(kind: BlockKind, value: &serde_json::Value, field: &str) -> Result<BlockData, Vec<String>>;
/// Data for `kind` from a workspace file's text (`.json` parsed, `.md/.txt/.svg` taken as text).
pub fn block_data_from_text(kind: BlockKind, text: &str, field: &str) -> Result<BlockData, Vec<String>>;
/// `None` when the SVG is plain; otherwise what it carries ("a script", "a foreignObject", "an event attribute", "an outside link").
pub fn svg_problem(svg: &str) -> Option<&'static str>;
```

- [ ] **Step 1: failing tests** in `skill_page_data.rs`:
  - `blocks_match_the_known_ui_blocks`: `BLOCKS` as a set equals `v2_lib::skills::tcm_map::KNOWN_UI_BLOCKS` as a set; every `BlockKind::parse(name)` round-trips through `.name()`.
  - `stand_in_values_become_typed_data`: one assertion per block, e.g. `block_data(BlockKind::CaseList, &json!({"cases":[{"title":"Carry forward","priority":2,"steps":[{"action":"Open","expected":"Shown"}],"extra":1}]}), "v")` equals `Ok(BlockData::CaseList{cases: vec![PageCase{ title:"Carry forward".into(), priority:Some(2), tags:vec![], preconditions:None, steps: vec![PreviewStep{action:"Open".into(), expected:Some("Shown".into())}] }]})` (unknown `extra` ignored); a bare array works the same.
  - `wrong_shapes_name_the_field`: `block_data(BlockKind::QuestionList, &json!("x"), "sections[1].source.value")` is `Err(vec!["sections[1].source.value: a question_list is a list of { question, answer }".into()])`; `CaseList` with `[{"title":""},{"title":"ok","priority":7}]` returns BOTH `...: a case_list is a list of cases, each with a title` and `...: case 2: priority is 1 to 4`.
  - `limits_are_enforced`: 301 cases → `...: at most 300 cases`; a 32 769-char markdown → `...: at most 32768 characters`; 201 file names → `...: at most 200 file names`.
  - `svg_with_script_or_outside_link_is_refused`: `svg_problem` is `None` for `<svg xmlns="http://www.w3.org/2000/svg"><a href="#n1"><rect/></a></svg>` (the xmlns attribute is not an href) and for an `<?xml ...?>` prolog before `<svg`; `Some("a script")` for `<svg><SCRIPT>`, `Some("a foreignObject")`, `Some("an event attribute")` for `<rect onload ="x"/>`, `Some("an outside link")` for `<image href="https://x/y.png"/>` and `xlink:href='file:///c:/a'`. `block_data(DiagramArea, &json!("<svg><script/></svg>"), "f")` is `Err(vec!["f: the SVG has a script - TCM shows plain drawings only"])`; `json!("<div/>")` → `f: a diagram_area is an SVG drawing starting with <svg`.
  - `workspace_exts_per_block`: `DiagramArea` → `Some(&[".svg"])`, `DocumentViewer` → `Some(&[".md", ".txt"])`, `FilePicker` → `Some(&[])`, `ConfirmDialog` / `ReviewPanel` → `None`.
- [ ] **Step 2: run** `cd src-tauri && cargo test --test suite skill_page_data::` → fails (module missing).
- [ ] **Step 3: implement** the interfaces above. Shape checks are hand-written over `serde_json::Value` (no `serde` derive on input) so messages are exact.
- [ ] **Step 4: run** the same command → passes.
- [ ] **Step 5: commit**
```bash
git add src-tauri/src/skills/page_data.rs src-tauri/src/skills/mod.rs src-tauri/tests/suite/skill_page_data.rs src-tauri/tests/suite/main.rs
git commit -F - <<'EOF'
feat(v2): preview page block data shapes, checked with exact messages

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

## Task 2: page spec validation (`skills/page_spec.rs`)

**Files:**
- Create: `src-tauri/src/skills/page_spec.rs`; modify `skills/mod.rs` (`pub mod page_spec;`)
- Test: `src-tauri/tests/suite/skill_page_spec.rs` + `mod` line

**Interfaces:**
```rust
pub const SPEC_SCHEMA: u64 = 1;
pub const MAX_SPEC_BYTES: usize = 49_152;
pub const MAX_SECTIONS: usize = 20;
pub const REFUSED_HEADER: &str = "The page was not saved. Fix every error and send the whole spec again:";

#[derive(Debug, Clone, PartialEq)]
pub enum PageSource {
    WorkspaceFile { feature: String, path: String },
    ToolResult { tool: String, data: BlockData },
    StandIn { data: BlockData },
}
#[derive(Debug, Clone, PartialEq)]
pub struct PageSection { pub block: BlockKind, pub title: Option<String>, pub source: PageSource }
#[derive(Debug, Clone, PartialEq)]
pub struct PageSpec {
    pub id: String, pub title: String, pub skill: String, pub summary: Option<String>,
    pub sections: Vec<PageSection>,
}

/// The whole spec, or every error in it (in field order).
pub fn validate(spec: &serde_json::Value) -> Result<PageSpec, Vec<String>>;
/// `validate` for a route body `{ "spec": <object or JSON string> }`: the validated page and the spec
/// object it came from (what `page_store::save` keeps).
pub fn validate_body(body: &str) -> Result<(PageSpec, serde_json::Value), Vec<String>>;
/// `true` for `^[a-z0-9][a-z0-9-]{0,63}$` - page ids (skill names use `fs_safe::plain_folder_name`, Ruling 12). Feature names use `skills::workspace::valid_feature`.
pub fn is_slug(s: &str) -> bool;
/// `true` for a relative workspace path per the table (no `.`/`..`/empty part, no `\`, no `:`, at most 256 chars).
pub fn is_workspace_path(p: &str) -> bool;
/// The refusal text: `REFUSED_HEADER` then one "- <error>" line each.
pub fn refusal_text(errors: &[String]) -> String;
```

- [ ] **Step 1: failing tests:**
  - `a_full_spec_validates`: the pinned example above (`skill_status` is in `skills::tcm_map::KNOWN_TOOLS`) gives `Ok`, 3 sections, `PageSource::WorkspaceFile{feature:"leave-carry-forward", path:"requirement.md"}` first.
  - `every_error_is_reported_at_once_with_its_field`: `{"schema":2,"id":"Bad Id","title":"","skill":"x","sections":[{"block":"chart","source":{"kind":"stand_in","value":1}},{"block":"markdown","source":{"kind":"url"}}],"colour":"red"}` → `Err` equal to exactly (order: top-level fields, then sections):
    `schema: must be 1`, `id: "Bad Id" is not lowercase letters, digits and hyphens (1 to 64, starting with a letter or digit)`, `title: required, 1 to 120 characters`, `spec: unknown field "colour"`, `sections[0].block: "chart" is not a block - use one of document_viewer, file_picker, diagram_area, case_list, question_list, stage_table, review_panel, confirm_dialog, markdown`, `sections[1].source.kind: "url" is not a source - use workspace_file, tool_result or stand_in`.
  - `workspace_path_rules_are_checked_at_define_time`: for `diagram_area` with paths `../x.svg`, `/x.svg`, `C:/x.svg`, `a\\b.svg`, `a//b.svg`, `./a.svg`, `\\\\srv\\s\\a.svg` each gives `sections[0].source.path: a relative path inside the feature's workspace, with / between parts and no . or ..`; `analysis/journeys.png` gives `sections[0].source.path: a diagram_area reads .svg`; `file_picker` with `""` is accepted; `confirm_dialog` with any `workspace_file` gives `sections[0].source: a confirm_dialog holds its own question - give it as stand_in or tool_result, not workspace_file`; features `leave--carry` and `Leave` (not `valid_feature`) each give `sections[0].source.feature: the feature's workspace name, lowercase letters, digits and hyphens`.
  - `tool_results_name_a_known_tool`: `tool:"rm_rf"` → message listing `skills::tcm_map::KNOWN_TOOLS` joined by `", "`; its `result` is checked with the block's shape (`.result` in the field).
  - `size_and_count_limits`: 21 sections → `sections: give 1 to 20 sections`; 0 sections → same; a spec over 49 152 bytes → only `spec: <n> bytes - a page is at most 49152 bytes; put long text in workspace files` (no further checks run past the size error).
  - `a_proposed_manifest_is_refused_as_unknown`: the pinned example plus `"proposed_manifest": {"schema":1}` → `Err(vec!["spec: unknown field \"proposed_manifest\"".into()])` (Ruling 10).
  - `body_accepts_object_or_string`: `validate_body(r#"{"spec":{...}}"#)` and the same spec as a JSON string both `Ok`, each returning the spec object as its second value; `validate_body("nope")` → `Err(vec!["spec: not readable JSON - send one JSON object"])`; `{"spec":[1]}` → `spec: must be a JSON object`.
  - `refusal_text_lists_each_error`: `refusal_text(&["a".into(),"b".into()]) == format!("{REFUSED_HEADER}\n- a\n- b")`.
- [ ] **Step 2: run** `cd src-tauri && cargo test --test suite skill_page_spec::` → fails.
- [ ] **Step 3: implement.** Walk the `Value` by hand (unknown-key check on page / section / source with the allowed key sets; the page's set is `schema, id, title, skill, summary, sections`), call `page_data::block_data` for inline data with field `sections[<i>].source.value` / `.result`, `skills::workspace::valid_feature` for `source.feature`, and `skills::tcm_map::KNOWN_TOOLS` for `source.tool`.
- [ ] **Step 4: run** → passes.
- [ ] **Step 5: commit** (`feat(v2): validate skill preview page specs, every error at once`), same heredoc form and trailer.

## Task 3: page storage and change listeners (`skills/page_store.rs`)

**Files:**
- Create: `src-tauri/src/skills/page_store.rs`; modify `skills/mod.rs`
- Modify: `src-tauri/src/skills/runtime.rs` (the pages folder beside the library and workspace folders; header comment now says "the folders"), `src-tauri/src/skills/events.rs` (the page sink, same shape as `on_workspace_changed`)
- Test: `src-tauri/tests/suite/skill_page_store.rs` + `mod` line. `suite/serial.rs` is unchanged: listener tests take the existing `serial::skill_events()`.

**Interfaces:**
```rust
// skills/runtime.rs (added)
/// Set the preview pages folder. Once, at startup; later calls are ignored.
pub fn set_pages_root(dir: PathBuf);
/// The folder holding the preview pages; `NOT_READY` until `set_pages_root` ran.
pub fn pages_root() -> Result<PathBuf, String>;

// skills/events.rs (added)
/// Be told of every preview page defined, replaced or removed, as its id.
pub fn on_page_changed(f: impl Fn(&str) + Send + Sync + 'static);
/// Say that a preview page changed. Nothing happens until a sink is set.
pub fn page_changed(id: &str);

// skills/page_store.rs
pub const MAX_PAGES: usize = 50;
pub const PAGES_FULL: &str = "There are already 50 preview pages - remove one with remove_skill_page, or ask the person to remove one in Skill previews.";

/// What is kept on disk: the spec as sent (re-validated on every read) and when.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct StoredPage { pub schema: u32, pub defined_at: String /* RFC 3339, chrono */, pub spec: serde_json::Value }

pub enum Saved { New, Replaced }

/// `<local_data>/skill-pages` (what `lib.rs` passes to `runtime::set_pages_root`).
pub fn pages_dir(local_data: &Path) -> PathBuf;

/// Writes `<id>.json` atomically (`ai_tools::atomic_write`); refuses a NEW id past MAX_PAGES with PAGES_FULL;
/// then `skills::events::page_changed(id)`. `spec_json` is the validated spec's original Value.
pub fn save(dir: &Path, page: &PageSpec, spec_json: &serde_json::Value, now: &str) -> Result<Saved, String>;
/// Every `<id>.json`, sorted by id; an unreadable file is logged (applog) and listed with `Err(sentence)`.
pub fn list(dir: &Path) -> Vec<(String, Result<StoredPage, String>)>;
pub fn read(dir: &Path, id: &str) -> Result<StoredPage, String>;
/// Removes `<id>.json` (an id that is not a slug, or not there, is `Err`); then `skills::events::page_changed(id)`.
pub fn remove(dir: &Path, id: &str) -> Result<(), String>;
```
Messages: `"<id>" is not a preview page` (missing), `the preview page could not be saved - Settings → Logs has the details` (I/O, raw error to `applog::warn`), `the preview page could not be read - Settings → Logs has the details`.

- [ ] **Step 1: failing tests** (each in its own `tempfile::tempdir()`; tests that add an event sink take `serial::skill_events()` and count only their own ids, since other modules fire too):
  - `save_then_list_and_read`: save a validated page → `Saved::New`, `list` has one entry with that id, `read` returns `defined_at` as given and `spec` equal to the input JSON; the file is `<dir>/<id>.json`.
  - `same_id_replaces`: second save → `Saved::Replaced`, still one entry, new `defined_at`.
  - `the_fiftieth_page_is_the_last_new_one`: 50 saves fine; a 51st new id → `Err(PAGES_FULL)`; re-saving an existing id with 50 present → `Ok(Replaced)`.
  - `no_temp_file_is_left`: after a save, `read_dir` holds only `*.json` names equal to ids.
  - `remove_deletes_and_refuses_unknown`: `remove(dir,"x")` on a missing id → `Err("\"x\" is not a preview page")`; `remove(dir,"../a")` → same form, and no file outside `dir` is touched.
  - `a_corrupt_file_lists_as_a_problem`: write `bad.json` = `{` → `list` returns `("bad", Err(_))` and no panic.
  - `listeners_hear_save_and_remove`: register a sink with `skills::events::on_page_changed` pushing ids into a `Mutex<Vec<String>>`; save `page-store-test`, remove it → the ids heard, filtered to `page-store-test`, are `["page-store-test","page-store-test"]`.
  - `pages_live_in_their_own_folder`: `pages_dir(p) == p.join("skill-pages")`; `skills::runtime::pages_root()` is `Err(NOT_READY)` (no test sets the roots, one binary).
- [ ] **Step 2: run** `cd src-tauri && cargo test --test suite skill_page_store::` → fails.
- [ ] **Step 3: implement.** The sink list goes in `skills/events.rs` copied from `on_workspace_changed` / `workspace_changed` (sinks cloned out before calling, no lock held). The pages root is a `OnceLock<PathBuf>` in `skills/runtime.rs` beside `ROOTS`, answering `NOT_READY` until set.
- [ ] **Step 4: run** → passes; also `cargo test --test suite skill_runtime::` → passes.
- [ ] **Step 5: commit** (`feat(v2): keep skill preview pages on disk, one file each`).

## Task 4: resolving a page for the webview (`skills/page_view.rs`)

**Files:**
- Create: `src-tauri/src/skills/page_view.rs`; modify `skills/mod.rs`
- Test: `src-tauri/tests/suite/skill_page_view.rs` + `mod` line

**Interfaces:**
```rust
pub const WORKSPACE_FILE_MAX: u64 = 524_288;

#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SectionOrigin {
    WorkspaceFile { feature: String, path: String },
    ToolResult { tool: String },
    StandIn,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct SectionView {
    pub block: BlockKind,
    pub title: Option<String>,
    pub origin: SectionOrigin,
    /// The data to draw, or the one sentence shown in the section instead.
    pub data: Option<BlockData>,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct SkillPageView {
    pub id: String, pub title: String, pub skill: String, pub summary: Option<String>,
    pub installed: bool, pub defined_at: String,
    pub sections: Vec<SectionView>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct SkillPageSummary { pub id: String, pub title: String, pub skill: String, pub sections: u32, pub defined_at: String, pub problem: Option<String> }

/// Re-validates the stored spec and resolves every section. `installed` is passed in (the command asks `skills::installed_in`).
pub fn view(stored: &StoredPage, workspace_root: &Path, installed: bool) -> Result<SkillPageView, String>;
pub fn summaries(listed: Vec<(String, Result<StoredPage, String>)>) -> Vec<SkillPageSummary>;
/// The file a workspace source names, inside `<workspace_root>/<feature>/` and nowhere else.
pub fn resolve_workspace(workspace_root: &Path, feature: &str, path: &str) -> Result<PathBuf, String>;
/// Warnings for `define_skill_page`'s answer: workspace files not there yet.
pub fn missing_files(page: &PageSpec, workspace_root: &Path) -> Vec<String>;
```
Section sentences (person-facing, no path): `This file is not in the skill's workspace yet.`, `This file is larger than 512 KB, too large for a preview.`, `This file could not be read. Settings → Logs has the details.`, `This file does not fit a <block>: <first shape error without its field prefix>.`, `This file's location is outside the skill's workspace.` A stored spec that no longer validates: `Err("This preview no longer matches the page format. Ask the assistant to define it again.")`.

- [ ] **Step 1: failing tests:**
  - `stand_in_and_tool_result_sections_resolve_inline`: a stored page with one of each → `origin` `StandIn` / `ToolResult{tool:"skill_status"}`, `data` `Some(..)`, `problem` `None`.
  - `workspace_files_are_read_and_typed`: write `<ws>/feat/analysis/j.svg` (plain SVG), `<ws>/feat/req.md`, `<ws>/feat/cases.json`; view → `DiagramArea{svg}`, `DocumentViewer{text}`, `CaseList{..}`; a `file_picker` with path `""` lists the feature folder's files only (no folders, no links, no recursion), sorted: `["cases.json","req.md"]`. No registry file is needed in `<ws>/feat` (a skill other than the generator keeps none).
  - `workspace_paths_that_escape_are_refused`: `resolve_workspace(ws,"feat","../other/x.md")`, `"/x.md"`, `"C:/x.md"`, `"a\\..\\..\\x.md"`, `"\\\\srv\\s\\x.md"` → `Err("This file's location is outside the skill's workspace.")`; a feature `"../x"` → same. A directory junction made with `cmd /C mklink /J` (no admin rights needed, as `make_dir_link` in `tests/suite/autorun_store.rs` does; the case is skipped only if the command fails) under `feat/` pointing outside is refused with the same sentence, and so is a feature folder that is itself a junction.
  - `missing_large_and_misshapen_files_say_so_in_the_section`: missing → `problem == Some("This file is not in the skill's workspace yet.")`, `data == None`; a 600 KiB `.md` → the 512 KB sentence; `cases.json` = `{"x":1}` → `This file does not fit a case_list: a case_list is a list of cases, each with a title.`; an SVG with `<script>` → `This file does not fit a diagram_area: the SVG has a script - TCM shows plain drawings only.`
  - `a_stored_spec_that_no_longer_validates_is_refused_whole`: `view` on `StoredPage{spec: json!({"schema":9})}` → `Err` with the sentence above; `summaries` lists it with `problem: Some(..)`.
  - `missing_files_are_warnings`: `missing_files` returns `sections[0].source: feat/req.md is not in the workspace yet - the section says so until the skill writes it` for an absent file and nothing for a present one.
- [ ] **Step 2: run** `cd src-tauri && cargo test --test suite skill_page_view::` → fails.
- [ ] **Step 3: implement** with the workspace helpers that already exist - the same steps as `skills::workspace::view::file_in`, minus the registry - never a second copy:
  - `resolve_workspace`: `skills::workspace::feature_dir_in(workspace_root, feature)` (valid name; the feature folder is not a link), then `crate::fs_safe::safe_entry(path)` (`""` means the feature folder itself), then `skills::workspace::join_no_links(&dir, &parts)` (no part that exists is a symlink or junction). A refused name, path or link → the "outside" sentence; `join_no_links`' "could not be read" error → the "could not be read" sentence.
  - Reads: `skills::local::read_capped(&file, WORKSPACE_FILE_MAX)` → `Ok(None)` the "not in the workspace yet" sentence, `ReadError::TooLarge` the 512 KB sentence, `NotText` / `Io` the "could not be read" sentence (`read_bytes_capped` already logs I/O errors with `applog::warn`; the path is allowed in the log, never in the sentence).
  - `file_picker`: `std::fs::read_dir` of the resolved folder, keeping entries whose `symlink_metadata` is a file and not a link (`skills::workspace::is_link`), sorted.
- [ ] **Step 4: run** → passes.
- [ ] **Step 5: commit** (`feat(v2): resolve skill preview pages for the screen, reading only the skill workspace`).

## Task 5: bridge routes (`ai_bridge/skill_page_routes.rs`)

**Files:**
- Create: `src-tauri/src/ai_bridge/skill_page_routes.rs`
- Modify: `src-tauri/src/ai_bridge/mod.rs` (`mod skill_page_routes;` beside `mod skill_routes;`, `pub use self::skill_page_routes::*;` beside `pub use self::skill_routes::*;`, three arms in `route_as`'s match after `("POST", "/skills/pairwise")`)
- Test: `src-tauri/tests/suite/skill_page_routes.rs` + `mod` line; extend the route lists in `tests/suite/skill_gating.rs` (`no_skill_route_smells_like_a_write`) and `tests/suite/skill_routes.rs` (`every_dispatched_pair_is_routed`) with the three paths, as the skills-update round did for `/skills/names`.

**Interfaces** (the house shape of `skill_routes.rs`: `pub async fn`, each with an `_in` twin that takes the folders so a test never touches the process-wide roots):
```rust
/// POST /skills/page-define  body: { "spec": ... }
pub async fn skill_page_define(body: &str) -> (u16, String);
/// GET /skills/pages -> JSON [{ id, title, skill, sections, defined_at, problem }]
pub async fn skill_pages_list() -> (u16, String);
/// POST /skills/page-forget  body: { "id": "..." }
pub async fn skill_page_forget(body: &str) -> (u16, String);
/// The same three, against explicit folders.
pub async fn skill_page_define_in(pages_dir: &Path, work_root: &Path, body: &str, now: &str) -> (u16, String);
pub async fn skill_pages_list_in(pages_dir: &Path) -> (u16, String);
pub async fn skill_page_forget_in(pages_dir: &Path, body: &str) -> (u16, String);
```
Arms in `route_as`:
```rust
("POST", "/skills/page-define") => skill_page_define(body).await,
("GET", "/skills/pages") => skill_pages_list().await,
("POST", "/skills/page-forget") => skill_page_forget(body).await,
```
Route names avoid every word in `smells_like_a_write` ("define", "pages", "forget"). The existing `experimental_guard_for` in `route_as` covers them by the `/skills/` prefix; no per-arm check.

Answers: define → 400 `reply(400, &refusal_text(errors))`; 409 `reply(409, PAGES_FULL)`; 200 `{"id","replaced","warnings","where":"TCM: Tools, Skill previews"}`. forget → 400 `give the id of a preview page (list_skill_pages lists them)` for a missing id; 404 `"<id>" is not a preview page`; 200 `{"removed":"<id>"}`. A folder not set yet (`skills::runtime::pages_root()` / `work_root()` `Err`) → `reply(503, &e)`, i.e. `{"error": NOT_READY}`, exactly as `skill_routes.rs`' `work_root()` helper does. `reply` is `skills::workspace::common::reply`; the file work runs in `skills::workspace::common::blocking` (its `Err((code, sentence))` answered with `reply`).

- [ ] **Step 1: failing tests** (`#[tokio::test]`):
  - `a_valid_spec_is_saved_and_answers_with_warnings`: `skill_page_define_in(&tmp.join("skill-pages"), &tmp.join("skill-work"), body, "2026-12-09T10:00:00Z").await` → `200`, JSON `replaced == false`, `warnings` has the missing-workspace-file warning, `where == "TCM: Tools, Skill previews"`; `<tmp>/skill-pages/<id>.json` exists. Again → `replaced == true`.
  - `a_refused_spec_saves_nothing_and_lists_every_error`: two-error spec → `400`, its `"error"` text starts with `REFUSED_HEADER` and contains both `- ` lines; `skill-pages/` is absent or empty.
  - `list_and_forget`: list after one define → one summary; forget it → `200 {"removed":..}`; forget again → `404` with `"error"` `"\"<id>\" is not a preview page"`; forget with `{}` → `400`.
  - `skill_page_routes_are_refused_while_experimental_is_off`: for each of the three paths, `experimental_guard_for(path, false)` is `Some((404, EXPERIMENTAL_OFF.to_string()))` and `experimental_guard_for(path, true)` is `None`; `module_of_route(path)` is `None` (not a module's).
  - `page_routes_answer_not_ready_before_setup`: `skill_pages_list().await` is `(503, json!({"error": v2_lib::skills::runtime::NOT_READY}).to_string())` (no test sets the roots).
  - Extended, not new: `skill_gating.rs` `no_skill_route_smells_like_a_write` and `skill_routes.rs` `every_dispatched_pair_is_routed` list `/skills/page-define`, `/skills/pages` (GET) and `/skills/page-forget`.
- [ ] **Step 2: run** `cd src-tauri && cargo test --test suite skill_page_routes::` → fails.
- [ ] **Step 3: implement**; the un-suffixed functions read `skills::runtime::pages_root()` / `work_root()` and delegate to the `_in` ones with `chrono::Utc::now().to_rfc3339()`.
- [ ] **Step 4: run** → passes; then, one at a time, `cargo test --test suite skill_gating::`, `cargo test --test suite skill_routes::` and `cargo test --test suite ai_bridge::` (the route table tests) → pass.
- [ ] **Step 5: commit** (`feat(v2): bridge routes to define, list and forget skill preview pages`).

## Task 6: MCP tools (catalogue, dispatch, gating, TS mirror)

**Files:**
- Modify: `src-tauri/src/mcp/skill_tools.rs` (three entries in `skill_tool_entries()`, after `pairwise`), `src-tauri/src/mcp/dispatch.rs` (three arms after `"pairwise"`), `src-tauri/src/ai_tools.rs` (append to `EXPERIMENTAL_TOOLS`), `src/lib/mcpTools.ts` (three `MCP_TOOLS` entries after `pairwise` + `EXPERIMENTAL_TOOLS`)
- Test: `src-tauri/tests/suite/skill_page_tools.rs` + `mod` line; `tests/suite/skill_tools.rs` `catalogue_has_the_skill_tools` count `11` → `14`. `CLAUDE_SKILL_RULES` / `CURSOR_SKILL_ENTRIES` are not changed (Ruling 12a).

**Catalogue entries** (descriptions are the assistant's instructions; keep them to these facts):
```rust
{
  "name": "define_skill_page",
  "description": "Build or replace an Experimental preview page that shows how a skill would look inside TCM, from TCM's own blocks. Give `spec`: { schema: 1, id (lowercase letters, digits, hyphens), title, skill, summary?, sections: 1 to 20 of { block, title?, source } }. block is one of document_viewer, file_picker, diagram_area, case_list, question_list, stage_table, review_panel, confirm_dialog, markdown. source is { kind: \"workspace_file\", feature, path } (a file the skill writes in its TCM workspace, read when the page is opened), { kind: \"tool_result\", tool, result } (a TCM tool's answer you already have, shown as received), or { kind: \"stand_in\", value } (invented sample data, labelled as such). review_panel and confirm_dialog take stand_in or tool_result only. Data shapes: document_viewer and markdown are markdown text; file_picker a list of file names; diagram_area SVG (no script, foreignObject, event attributes or outside links); case_list a list of { title, priority?, tags?, preconditions?, steps?: [{ action, expected? }] }; question_list [{ question, answer? }]; stage_table [{ stage, state, note? }]; review_panel { prompt, items? }; confirm_dialog { question, detail? }. At most 48 KB per spec (put long text and drawings in workspace files) and 50 pages. A page only shows data: it runs nothing, and its review and confirm answers stay in TCM. A refusal lists every error: fix them all and send the whole spec again. The same id replaces a page.",
  "inputSchema": schema(serde_json::json!({ "spec": { "type": "object", "description": "The page spec described above." } }), &["spec"]),
},
{
  "name": "list_skill_pages",
  "description": "The Experimental preview pages TCM holds: id, title, skill, number of sections, when each was defined, and a problem if one no longer matches the page format.",
  "inputSchema": schema(serde_json::json!({}), &[]),
},
{
  "name": "remove_skill_page",
  "description": "Remove one Experimental preview page by id (list_skill_pages lists them). Only the preview goes; no skill or workspace file is touched.",
  "inputSchema": schema(serde_json::json!({ "id": { "type": "string", "description": "The page's id." } }), &["id"]),
},
```
**Dispatch arms:**
```rust
"define_skill_page" => call("POST", "/skills/page-define", &args.to_string()),
"list_skill_pages" => call("GET", "/skills/pages", ""),
"remove_skill_page" => call("POST", "/skills/page-forget", &args.to_string()),
```
**`mcpTools.ts`:** `{ name: "define_skill_page", label: "Build a skill preview", summary: "Lays out a preview page from TCM's own blocks, to see how a skill would look inside TCM." }`, `{ name: "list_skill_pages", label: "Skill previews", summary: "The preview pages TCM holds." }`, `{ name: "remove_skill_page", label: "Remove a skill preview", summary: "Removes one preview page; nothing else is touched." }`; the three names appended to `EXPERIMENTAL_TOOLS` in the same order as the Rust array. `tests/lib/mcpTools.test.ts` already checks that the two lists are equal and that every experimental name has an `MCP_TOOLS` row, so no Rust-side mirror test is added.

- [ ] **Step 1: failing tests** (modelled on `tests/suite/skill_tools.rs`: the proxy driven through `v2_lib::mcp::handle_message` with a fake bridge whose `/tools` answer is the real shape):
  - `page_tools_are_listed_only_with_experimental_on`: `tools/list` with `{"disabled":[],"modules":[],"experimental":false}` has none of the three; with `{"disabled":[],"modules":[],"experimental":true}` (no `asking` needed: none of the three asks the person) has all three; the Basic-mode answer `{"disabled":[],"modules":[],"experimental":false,"app_simple_mode":true}` (the app folds Basic mode into `experimental`) has none.
  - `page_tools_are_refused_while_off_and_forward_while_on`: off → `isError: true`, nothing past `/tools`; on → `define_skill_page` reaches `("POST","/skills/page-define")` with the arguments whole (`{"spec":{...}}`), `list_skill_pages` → `("GET","/skills/pages","")`, `remove_skill_page` → `("POST","/skills/page-forget", {"id":"a"})`.
  - `page_tools_are_experimental`: each of the three is in `v2_lib::ai_tools::EXPERIMENTAL_TOOLS`; `module_of_tool` returns whatever it returns for `get_skill` (assert equal to `module_of_tool("get_skill")`).
  - `define_skill_page_names_every_block`: the description contains each of `page_data::BLOCKS` and the words `stand_in`, `48 KB`, `50 pages`, and does not contain `tcm.json` or `proposed_manifest`.
- [ ] **Step 2: run** `cd src-tauri && cargo test --test suite skill_page_tools::` → fails.
- [ ] **Step 3: implement** the entries, arms and mirrors; update the count in `skill_tools.rs`.
- [ ] **Step 4: run** → passes; then, one at a time, `cargo test --test suite skill_tools::`, `cargo test --test suite skill_gating::`, `cargo test --test suite skill_text::` (the no-map note lists every experimental tool), `cargo test --test suite tcm_mcp::` and `cargo test --test suite simple_bridge::` → pass; then `npm test -- tests/lib/mcpTools.test.ts` → passes.
- [ ] **Step 5: commit** (`feat(v2): define_skill_page, list_skill_pages and remove_skill_page, Experimental only`).

## Task 7: event, webview commands, setup wiring, bindings

**Files:**
- Modify: `src-tauri/src/events.rs` (event, beside `SkillAskChanged`), `src-tauri/src/lib.rs` (`skill_previews` in the `use commands::{...}` list; `events::SkillPageChanged` in `collect_events!` after `events::SkillAskChanged`; the three commands in `collect_commands!` after `skill_workspace::skill_workspace_picture`; setup: the pages root and the page sink, below)
- Create: `src-tauri/src/commands/skill_previews.rs`; modify `src-tauri/src/commands/mod.rs` (`pub mod skill_previews;` between `skill_ask` and `skill_workspace`)
- Regenerate: `src/bindings.ts`
- Test: `src-tauri/tests/suite/skill_previews_commands.rs` + `mod` line

**Interfaces:**
```rust
// events.rs - Shared interfaces name:
/// A skill preview page was defined, replaced or removed (`id`); Skill previews reads its list again.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct SkillPageChanged { pub id: String }

// commands/skill_previews.rs - the commands/skill_workspace.rs pattern: async, Experimental required,
// folders from skills::runtime, the work in skills::workspace::common::blocking.
#[tauri::command] #[specta::specta]
pub async fn list_skill_previews() -> Result<Vec<SkillPageSummary>, String>;
#[tauri::command] #[specta::specta]
pub async fn read_skill_preview(id: String) -> Result<SkillPageView, String>;
#[tauri::command] #[specta::specta]
pub async fn remove_skill_preview(id: String) -> Result<(), String>;
/// The testable cores: `experimental` passed in (checked first with `crate::experimental::require_on`), folders explicit.
pub fn list_previews_in(pages_dir: &Path, experimental: bool) -> Result<Vec<SkillPageSummary>, String>;
pub fn read_preview_in(pages_dir: &Path, work_root: &Path, id: &str, experimental: bool, installed: impl Fn(&str) -> bool) -> Result<SkillPageView, String>;
pub fn remove_preview_in(pages_dir: &Path, id: &str, experimental: bool) -> Result<(), String>;
```
Each Tauri command starts with `crate::experimental::require()?` (the refusal is `experimental::NOT_ON`, the sentence every skill command gives), takes its folders from `skills::runtime::pages_root()?` / `work_root()?` / `library_root()?`, and runs the core in `skills::workspace::common::blocking`, mapping its `Err((_, sentence))` to the sentence. `read_skill_preview` passes `crate::experimental::on()` and `move |name| crate::skills::installed_in(&library, name).is_some()`.

Setup (lib.rs). In the existing roots match:
```rust
(Some(library), Ok(data)) => {
    skills::runtime::set_pages_root(skills::page_store::pages_dir(&data));
    skills::runtime::set_roots(library, data.join("skill-work"));
}
```
and, after the `skills::events::on_workspace_changed` block:
```rust
// A preview page was defined, replaced or removed, whoever did it: say so to the window.
{
    let app = app.handle().clone();
    skills::events::on_page_changed(move |id| {
        use tauri_specta::Event as _;
        let _ = events::SkillPageChanged { id: id.to_string() }.emit(&app);
    });
}
```

- [ ] **Step 1: failing tests:**
  - `previews_are_refused_while_experimental_is_off`: each `_in` function with `experimental: false` → `Err(v2_lib::experimental::NOT_ON.to_string())`, and `remove_preview_in` leaves the file in place.
  - `read_marks_installed_from_the_lookup`: `read_preview_in(&pages, &work, "a", true, |n| n == "phx-test-design")` → `installed == true`; with `|_| false` → `false`.
  - `remove_tells_listeners`: under `serial::skill_events()`, a sink added with `skills::events::on_page_changed` hears the id on `remove_preview_in` (count only that id).
  - `the_event_is_in_the_bindings`: after Step 3's regeneration, `include_str!("../../../src/bindings.ts")` contains `skillPageChanged: makeEvent<SkillPageChanged>("skill-page-changed")`, `listSkillPreviews`, `readSkillPreview`, `removeSkillPreview`.
- [ ] **Step 2: run** `cd src-tauri && cargo test --test suite skill_previews_commands::` → fails.
- [ ] **Step 3: implement**, register in `lib.rs`, then `cd src-tauri && cargo test --test bindings` to regenerate `src/bindings.ts`.
- [ ] **Step 4: run** the module again → passes; `npx tsc --noEmit` → passes.
- [ ] **Step 5: commit** including `src/bindings.ts` (`feat(v2): SkillPageChanged and the Skill previews commands`).

## Task 8: `/tcm:convert-skill` command

**Files:**
- Modify: `src-tauri/src/ai_tools.rs` (`COMMANDS`, after `generate-test-cases`)
- Test: `src-tauri/tests/suite/skill_page_tools.rs` (same module as Task 6); `src-tauri/tests/suite/ai_tools.rs` `every_tool_gets_a_command_and_each_describes_itself` (its `TOOLS` stem list becomes `[&str; 12]` ending `"generate-test-cases", "convert-skill"`)

**The entry (load-bearing text):**
```rust
CommandSpec {
    stem: "convert-skill",
    tool: "define_skill_page",
    desc: "Show how a skill would look inside TCM, as a preview page built from TCM's own blocks",
    hint: "[skill name]",
    body: &[
        "Convert this skill into a TCM preview: $ARGUMENTS",
        "",
        "1. Call `get_skill` with that name and read SKILL.md and every reference it returns. If no name was given, or TCM does not have that skill, ask the person which skill they mean (Settings → Experimental → Skills lists the installed ones) and wait for their answer.",
        "2. List each script the skill runs and each question, review or yes/no step it puts to the person in the chat. Map every step to a TCM block: document_viewer, file_picker, diagram_area, case_list, question_list, stage_table, review_panel, confirm_dialog or markdown. Name the TCM tool that does each script's job; a script with no TCM tool stays unmapped: say so, and never invent a tool.",
        "3. Connecting a skill's scripts to TCM tools is built into TCM, one map per skill, so a new skill's map is a change to TCM that comes with a TCM release. Do not write a tcm.json or any other manifest: TCM reads none. The preview page is what you can do now.",
        "4. Call `define_skill_page` with one section per step the person would see, in the order the skill runs them. Bind each section to a file the skill writes in its TCM workspace (workspace_file), to a TCM tool's answer you already have (tool_result), or to invented sample data (stand_in). Prefer real data; TCM labels stand-ins. If it answers with errors, fix every one and send the whole spec again.",
        "5. Tell the person to open Skill previews in TCM, under Tools, and give them your list of each script and the TCM tool that would replace it, for whoever makes the TCM change. Do not run the skill, publish, upload or change anything else: this is only a preview.",
    ],
},
```

- [ ] **Step 1: failing tests:**
  - `convert_skill_command_follows_define_skill_page`: `v2_lib::commands::ai_tools::write_commands_with(d, &with_experimental(vec![], false))` writes no `convert-skill.md`; `write_commands_with(d, &["define_skill_page".to_string()])` writes none either; `write_commands_with(d, &with_experimental(vec![], true))` writes `<d>/convert-skill.md` (the path `skill_slash_command.rs` uses for `generate-test-cases.md`) containing `get_skill`, `define_skill_page`, `stand_in`, and the `COMMAND_MARKER`, and not containing `proposed_manifest`.
  - `convert_skill_text_names_every_block`: the joined body contains every name in `page_data::BLOCKS`; no line ends with `…` or `...`; it has no em or en dash; every backticked name containing `_` is in `v2_lib::mcp::all_tool_names()`.
- [ ] **Step 2: run** `cd src-tauri && cargo test --test suite skill_page_tools::` → the two new tests fail.
- [ ] **Step 3: implement** the entry and the stem list in `ai_tools.rs`' test.
- [ ] **Step 4: run** → passes; then `cargo test --test suite ai_tools::` and `cargo test --test suite skill_slash_command::` → pass (update only the stem list that enumerates COMMANDS, never a rule).
- [ ] **Step 5: commit** (`feat(v2): /tcm:convert-skill turns a skill into a preview page`).

## Task 9: register the `skill-previews` section

Registered exactly where the Test Case Generator section was.

**Files:**
- Modify: `src/components/Sidebar.tsx` (`Section` union, `CASE_ITEMS`, `NO_SHORTCUT`), `src/components/navGlyphs.tsx` (`GlyphSkillPreviews`), `src/app/titles.ts` (`TITLES`, `TITLE_NOTES`), `src/lib/prefs.ts` (`SECTIONS`, after `"crystal-reports"`), `src/lib/experimental.ts` (`EXPERIMENTAL_SECTIONS` and its doc comment), `src/app/lazyScreens.ts` (`SkillPreviews`), `src/app/CaseScreens.tsx` (import, render, wrapper class), `src/App.tsx` (the `<main>` fill condition beside Crystal Reports; big module - Grep the region, bounded Read), `src/index.css` (`.group:hover .ng-skill-previews ...` inside the existing `@media (prefers-reduced-motion: no-preference)` block, beside the other `ng-` rules)
- Create: `src/screens/SkillPreviews/index.tsx` (placeholder default export rendering the heading-less empty state, filled in Task 12)
- Test: extend `tests/lib/experimental.test.ts`, `tests/lib/modules.test.ts`, `tests/components/Sidebar.test.tsx`; add `SkillPreviews: Stub` to the `lazyScreens` mocks in `tests/app/CaseScreens.generator.test.tsx` and `tests/app/CaseScreens.modeSwitch.test.tsx` (they list every export)

**Values:**
- `CASE_ITEMS` row after Crystal Reports: `{ id: "skill-previews", label: "Skill previews", icon: GlyphSkillPreviews, tone: "nav-ico nav-ico-skill-previews", group: "advanced" }`
- `NO_SHORTCUT`: add `"skill-previews"`; `BASIC_ORDER`: unchanged.
- `TITLES["skill-previews"] = "Skill previews"`; `TITLE_NOTES["skill-previews"] = "Experimental"`.
- `EXPERIMENTAL_SECTIONS = ["test-case-generator", "skill-previews"]`.
- `lazyScreens.ts`: `// Experimental; loaded the first time it is opened.` then `export const SkillPreviews = lazy(() => import("../screens/SkillPreviews"));`
- `GlyphSkillPreviews`: `<Glyph kind="skill-previews">`, lucide-style paths of a page with blocks (a rectangle with two inner rects), one part named for a hover motion (`ng-block`).
- `CaseScreens`: `{experimental && section === "skill-previews" && <SkillPreviews />}` (the generator's pattern; Basic mode is bounced by the shell's `leaveTarget`); `section === "skill-previews"` joins the `flex min-h-0 flex-1 flex-col` wrapper list, and `App.tsx`'s `<main>` fill condition gets `(experimental && section === "skill-previews")` beside Crystal Reports (the screen fills the height like Crystal Reports; `experimental` is already read in `App`).

- [ ] **Step 1: failing tests:**
  - `tests/lib/experimental.test.ts`: the existing "the Test Case Generator is the one experimental section" test becomes "the experimental sections are the generator and Skill previews": `expect(EXPERIMENTAL_SECTIONS).toEqual(["test-case-generator", "skill-previews"])`.
  - `tests/lib/modules.test.ts`: "a saved Skill previews tab leaves when Experimental is off", copied from the generator's: `sectionShown("skill-previews")` false while off, `leaveTarget("skill-previews", false, true, false) === "manual"`, `null` while not hydrated; true once on; `sectionShown("skill-previews", ALL, true)` (Basic mode) false with Experimental on; `shouldLeaveHidden("skill-previews", false, true)` true.
  - `tests/components/Sidebar.test.tsx`: "the Skill previews row follows Experimental, sits after Crystal Reports and takes no Ctrl number": with `setModulesForTest([...ALL_MODULES])`, Experimental off → not in `visibleCaseItems()`; on → `rows.indexOf("skill-previews") === rows.indexOf("crystal-reports") + 1`, `sectionShortcut("skill-previews")` undefined, `shortcutOrder()` unchanged from before, and the rail renders a "Skill previews" button; "Basic mode never shows Skill previews, even with Experimental on". `TITLE_NOTES["skill-previews"] === "Experimental"` is asserted in the first.
  - Existing tests that enumerate `CASE_ITEMS` now cover the row automatically: `tests/components/navGlyphs.test.tsx` (expects class `ng-skill-previews`, and every `ng-` animation inside the no-preference block), `tests/lib/prefs.test.ts` (a saved `"skill-previews"` tab survives `loadPrefs`), `tests/tour/tourScript.test.ts`.
- [ ] **Step 2: run** `npm test -- tests/lib/experimental.test.ts tests/lib/modules.test.ts tests/components/Sidebar.test.tsx` → new assertions fail.
- [ ] **Step 3: implement** every registration above.
- [ ] **Step 4: run** `npm test -- tests/lib tests/components tests/tour tests/app` then `npx tsc --noEmit` (the `Record<Section, string>` in `TITLES` makes a missed place a type error) → pass.
- [ ] **Step 5: commit** (`feat(v2): Skill previews section under Tools, Experimental only`).

## Task 10: the nine blocks

**Files:**
- Create under `src/screens/SkillPreviews/blocks/`: `DocumentViewer.tsx`, `FilePicker.tsx`, `DiagramArea.tsx`, `CaseList.tsx`, `QuestionList.tsx`, `StageTable.tsx`, `ReviewPanel.tsx`, `ConfirmDialog.tsx`, `MarkdownBlock.tsx`, `index.ts`
- Create: `src/hooks/useSvgImageUrl.ts` - a pure move of the blob-URL effect out of `src/screens/TestCaseGenerator/DiagramImage.tsx`, which then calls it (its behaviour and `tests/screens/TestCaseGenerator/DiagramImage.test.tsx` unchanged)
- Test: `tests/screens/SkillPreviews/blocks.test.tsx`

**Interfaces** (types from the generated bindings, imported with `import type`; each block takes only its own variant's fields and a `label` for accessible names):
```ts
// src/hooks/useSvgImageUrl.ts - moved from DiagramImage (Phase 3 ruling R1): a blob: URL for untrusted SVG,
// made and revoked in one effect (on change and unmount), so StrictMode's remount never shows a revoked address.
export function useSvgImageUrl(svg: string): string | null;

// blocks/index.ts
export const PREVIEW_BLOCKS = ["document_viewer", "file_picker", "diagram_area", "case_list",
  "question_list", "stage_table", "review_panel", "confirm_dialog", "markdown"] as const;
export type PreviewBlock = (typeof PREVIEW_BLOCKS)[number];
type DataOf<B extends BlockData["block"]> = Extract<BlockData, { block: B }>;
export const BLOCK_COMPONENTS: { [B in BlockData["block"]]: ComponentType<{ data: DataOf<B>; label: string }> };

// one per file, e.g.
export default function DiagramArea({ data, label }: { data: DataOf<"diagram_area">; label: string }): JSX.Element;
export default function ConfirmDialog({ data, label }: { data: DataOf<"confirm_dialog">; label: string }): JSX.Element;
```
Behaviour:
- `DocumentViewer` / `MarkdownBlock`: `<MarkdownView text={data.text} />` in a bordered `bg-surface` box; DocumentViewer scrolls within a max height.
- `FilePicker`: a list of buttons (`IconFileDocument` etc. via the existing file-kind icons in `actionIcons`), clicking marks one selected (local state, `aria-pressed`); text under it: "In a preview, picking a file opens nothing."
- `DiagramArea`: `usePanZoom` + `PanZoomViewport` + `PanZoomControls` (`src/components/PanZoom.tsx`) around `<img alt={label} src={useSvgImageUrl(data.svg)} draggable={false} />` (drawn once the URL exists); natural size read from `img.onLoad`.
- `CaseList`: one row per case (title, `P<priority>` pill with `label-trim`, tags), expandable (`IconShowSteps` / `IconHideSteps`) to preconditions and steps; step text through `CaseText`.
- `QuestionList`: question, then answer or "Not answered yet" in `text-muted`.
- `StageTable`: a `<table>` with Stage / State / Note; state as a `StatusPill`-style token pill.
- `ReviewPanel`: prompt, items list, buttons "Looks right" (`IconConfirm`) and "Needs changes" (`IconEdit`) with a note textarea for the latter; after answering shows "You answered: <answer>. In a preview this answer stays on this screen." and a "Change answer" (`IconUndo`) button.
- `ConfirmDialog`: inline card (not a modal: a preview must not trap focus or cover the screen) with question, detail, "Yes" (`IconConfirm`) / "No" (`IconCancel`); after answering the same stays-on-this-screen sentence.

- [ ] **Step 1: failing tests** (`blocks.test.tsx`, plain render, no IPC mocked):
  - one test per block rendering from a fixture `BlockData` and asserting visible content (e.g. CaseList: `getByText("Carry forward")`, `getByText("P2")`, expanding shows step `Open`; StageTable: a `row` with `analysis` and `drafted`).
  - `DiagramArea draws an image, never the SVG itself`: with `URL.createObjectURL` / `revokeObjectURL` stubbed as `tests/screens/TestCaseGenerator/DiagramImage.test.tsx` does (`vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: vi.fn(() => "blob:tcm/x"), revokeObjectURL: vi.fn() }))`), given `<svg xmlns="http://www.w3.org/2000/svg"><circle id="dot"/></svg>`, `getByRole("img", { name: "Journeys" })` has `src` `blob:tcm/x`, the Blob handed over has type `image/svg+xml`, and `container.querySelector("svg circle#dot")` is null.
  - `ConfirmDialog answering calls no command`: install `mockIPC(spy)`, click "Yes" → text `You answered: Yes. In a preview this answer stays on this screen.` shows and `spy` was never called; same for `ReviewPanel` "Needs changes" with a note.
  - `every block kind has a component`: `Object.keys(BLOCK_COMPONENTS).sort()` equals `[...PREVIEW_BLOCKS].sort()`.
- [ ] **Step 2: run** `npm test -- tests/screens/SkillPreviews` → fails.
- [ ] **Step 3: implement** the hook move and the blocks.
- [ ] **Step 4: run** `npm test -- tests/screens/SkillPreviews tests/screens/TestCaseGenerator/DiagramImage.test.tsx tests/ui-consistency.test.ts` → pass.
- [ ] **Step 5:** add to `src-tauri/tests/suite/skill_page_data.rs` the test `the_webview_blocks_match_rust`: parse `PREVIEW_BLOCKS` out of `include_str!("../../../src/screens/SkillPreviews/blocks/index.ts")` (split on `PREVIEW_BLOCKS = [`, up to `]`, take the quoted names) and assert equal to `BLOCKS`. Run `cd src-tauri && cargo test --test suite skill_page_data::` → passes.
- [ ] **Step 6: commit** (`feat(v2): the nine skill preview blocks, drawn from TCM's own components`).

## Task 11: page renderer, section frame, safety scan

**Files:**
- Create: `src/screens/SkillPreviews/PageRenderer.tsx`, `src/screens/SkillPreviews/SectionFrame.tsx`
- Test: `tests/screens/SkillPreviews/PageRenderer.test.tsx`, `tests/screens/SkillPreviews/safety.test.ts`

**Interfaces:**
```ts
export default function PageRenderer({ page }: { page: SkillPageView }): JSX.Element;
export default function SectionFrame({ section, index, children }: { section: SectionView; index: number; children?: ReactNode }): JSX.Element;
/** The origin badge's words. */
export function originLabel(origin: SectionOrigin): string;
// "Stand-in data" | "From skill_status, as the assistant received it" | "From the workspace: <feature>, <path>"
```
- `PageRenderer`: heading block (title, `skill` with an "Installed" / "Not installed" pill, summary through `MarkdownView`, "Defined <timeAgo>" via `src/lib/timeAgo.ts`), then each section in a `SectionFrame`: `data` → `BLOCK_COMPONENTS[data.block]` (a typed switch, so TS proves exhaustiveness), `problem` → the sentence in `text-muted` inside the frame. A section title falls back to the block's human name ("Document", "Files", "Diagram", "Test cases", "Questions", "Stages", "Review", "Confirm", "Notes"). There is no manifest card (Ruling 10).
- `SectionFrame`: bordered `bg-surface` card, title, origin pill; the stand-in pill uses `bg-warning/15 text-warning` + `label-trim`.

- [ ] **Step 1: failing tests:**
  - `PageRenderer.test.tsx`: a page with a stand-in markdown section, a workspace-file section with `problem: "This file is not in the skill's workspace yet."`, and a tool-result stage table → the texts `Stand-in data`, `This file is not in the skill's workspace yet.`, `From skill_status, as the assistant received it` all show; the section without a title is headed `Notes`; `Not installed` shows for `installed: false`; nothing on the page says `tcm.json`.
  - `safety.test.ts` (source scan, like `ui-consistency.test.ts`'s walker, over `src/screens/SkillPreviews/**`; an "IPC import" below is a non-type import, i.e. a line matching `/^import (?!type\b)[^;]*from ["'][^"']*(bindings|@tauri-apps\/|lib\/ipc|TestCaseGenerator)/m` - `import type` lines are allowed, the blocks need the `BlockData` types, and `TestCaseGenerator` is where the real ask store lives: `queries.ts` `usePendingAsk`, `AskPanels.tsx`):
    - `no assistant markup is loaded`: no file matches `/dangerouslySetInnerHTML|innerHTML|outerHTML|<iframe|srcDoc|\beval\(|new Function|<object|<embed/`.
    - `blocks import no IPC`: no file under `blocks/`, nor `PageRenderer.tsx` / `SectionFrame.tsx`, has an IPC import.
    - `the only IPC is the screen's own`: the files under `src/screens/SkillPreviews/` with an import from `bindings` (non-type), `@tauri-apps/` or `lib/ipc` are a subset of `["index.tsx", "queries.ts"]` and include `queries.ts` (after Task 12; until then this test fails, which is intended).
- [ ] **Step 2: run** `npm test -- tests/screens/SkillPreviews` → fails.
- [ ] **Step 3: implement.**
- [ ] **Step 4: run** → `PageRenderer` and the first two safety tests pass (the third waits for Task 12).
- [ ] **Step 5: commit** (`feat(v2): skill preview page renderer, with stand-ins labelled`).

## Task 12: the Skill previews screen and its refresh

**Files:**
- Create: `src/screens/SkillPreviews/queries.ts`, `src/screens/SkillPreviews/PageList.tsx`, `src/screens/SkillPreviews/RemovePreviewConfirm.tsx`, `src/hooks/useSkillPreviewsSync.ts`
- Modify: `src/screens/SkillPreviews/index.tsx` (replace the Task 9 placeholder)
- Test: `tests/screens/SkillPreviews/index.test.tsx`, `tests/hooks/useSkillPreviewsSync.test.tsx`

**Interfaces:**
```ts
// queries.ts - plain in-memory React Query (Ruling 11), commands through unwrapStr from src/lib/ipc,
// as src/screens/TestCaseGenerator/queries.ts does.
export const skillPreviewKeys = { list: ["skill-previews"] as const, page: (id: string) => ["skill-previews", id] as const };
export function useSkillPreviewList(): UseQueryResult<SkillPageSummary[], Error>;
export function useSkillPreview(id: string | null): UseQueryResult<SkillPageView, Error>;
export function useRemoveSkillPreview(): UseMutationResult<void, Error, string>;
// useSkillPreviewsSync.ts - events.skillPageChanged -> invalidate list and that page.
export function useSkillPreviewsSync(): void;
// PageList.tsx
export default function PageList(props: { pages: SkillPageSummary[]; selected: string | null; onSelect(id: string): void; onRemove(id: string): void }): JSX.Element;
// RemovePreviewConfirm.tsx - a Modal from src/components/ui/modal.tsx (not DeleteConfirm: that is the Azure DevOps Test Case delete).
export default function RemovePreviewConfirm(props: { title: string; onConfirm(): void; onClose(): void }): JSX.Element;
```
Screen layout: left column `PageList` (title, skill, section count, problem in `text-warning`), right column `PageRenderer` for the selected page (first page selected by default; selection kept while the list refreshes if the id is still there). Above the page: the copyable line `/tcm:convert-skill <skill>` through the existing `src/screens/TestCaseGenerator/CommandLine.tsx` (`line`, `label="convert-skill"`; its button is "Copy the convert-skill command", `IconCopy`). Remove: "Remove preview" (`IconRemove`) opens `RemovePreviewConfirm` worded "Remove this preview page? The skill and its workspace files stay." (not "permanent"-worded: it is a local preview), with "Remove" (`IconRemove`) and "Cancel" (`IconCancel`). Empty state: "No preview pages yet. Ask an assistant: /tcm:convert-skill <skill name>" with the same `CommandLine` (line `/tcm:convert-skill `). Errors from the commands show as their own sentence.

- [ ] **Step 1: failing tests** (`mockIPC(handler, { shouldMockEvents: true })` + `emit` from `@tauri-apps/api/event`, as `tests/app/useSkillEvents.test.tsx` does):
  - lists two pages and renders the first; clicking the second calls `read_skill_preview` with its id and shows its title.
  - `SkillPageChanged` emitted (`emit("skill-page-changed", { id: "a" })`) refetches `list_skill_previews` (call count rises).
  - "Remove preview" → confirm "Remove" → `remove_skill_preview` called with the id; "Cancel" calls nothing.
  - empty list shows the empty-state sentence and "Copy the convert-skill command" copies `/tcm:convert-skill ` (mock `copyText`).
  - a command error (`list_skill_previews` rejects with `experimental::NOT_ON`'s text, "Turn on Experimental features in Settings → General first.") shows that sentence.
  - `useSkillPreviewsSync.test.tsx`: an emitted event invalidates `["skill-previews"]` and `["skill-previews","a"]`.
- [ ] **Step 2: run** `npm test -- tests/screens/SkillPreviews tests/hooks/useSkillPreviewsSync.test.tsx` → fails.
- [ ] **Step 3: implement**; call `useSkillPreviewsSync()` inside the screen (the list only matters while it is open).
- [ ] **Step 4: run** → all `tests/screens/SkillPreviews` pass, including Task 11's third safety test; `npx tsc --noEmit` passes.
- [ ] **Step 5: commit** (`feat(v2): Skill previews screen: list, view, remove, refresh on change`).

## Task 13: full gates, backlog, hand checks

**Files:**
- Modify: `docs/backlog.html` (Phase 4 shipped-to-branch entry; hand checks owed listed below)

- [ ] **Step 1:** run, one at a time, waiting for each:
  1. `cd src-tauri && cargo test --tests`
  2. `cd src-tauri && cargo test --test bindings` then `git status --short src/bindings.ts` (must be clean after the Task 7 commit)
  3. `npm test` (a single `tests/App.test.tsx` failure that passes on re-run is the documented flake; two different failures are not)
  4. `npx tsc --noEmit`
  5. `npm run build`
- [ ] **Step 2:** update `docs/backlog.html`: "Skills Phase 4: preview pages - built on `feat/skills-phase4-previews`, hand checks owed" with the list below.
- [ ] **Step 3: hand checks** (jsdom cannot see layout; record results in the review, do not tick without doing them): in `npm run tauri dev` with Experimental on, ask an assistant `/tcm:convert-skill phx-test-design` (or any installed / local-folder skill): the page appears under Tools → Skill previews without a reload; stand-in sections carry the pill; the diagram pans and zooms; Yes / No and review answers stay on screen and nothing appears in Settings → Logs as a command; Remove works; the assistant writes no tcm.json and names the script-to-tool list as a TCM change; turning Experimental off hides the row, bounces an open Skill previews tab, and the assistant's `define_skill_page` is refused.
- [ ] **Step 4: commit**
```bash
git add docs/backlog.html
git commit -F - <<'EOF'
docs(v2): backlog - skills Phase 4 preview pages built, hand checks owed

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
git log -1
```

## Out of scope

- Turning a preview into a coded screen (a separate design per skill, as Phase 3 did).
- Connecting a new skill's scripts to TCM tools: a `skills/tcm_map.rs` entry, which ships with a TCM release (Ruling 10). No `tcm.json`, manifest parser or Copy hand-off returns.
- General skill tools (`publish_wiki_page`, `add_cases_to_queue`, `skill_workspace` or any other): not yet, by the owner's rule of 2026-12-09.
- Any write from a preview, any link from a preview's confirm to the real `ask_user` store, and re-running tools to draw a page.
- How To Use pages for Skill previews (only once it leaves Experimental, per the spec).
- A changelog entry: written with the version at release time by the release runbook (end-user wording).
