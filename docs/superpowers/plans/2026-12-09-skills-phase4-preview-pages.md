# Skills Phase 4: assistant-composed preview pages, for any skill

> For agentic workers: REQUIRED SUB-SKILL: superpowers:subagent-driven-development. Opus plans and reviews, Sonnet implements, never Fable. Steps use checkbox (`- [ ]`) syntax. No push, no release: the beta is cut by the release runbook after review.

**Goal:** an assistant can describe a preview page for ANY skill as a declarative JSON spec (`define_skill_page`), TCM validates and stores it, and the person sees it under Tools → Skill previews (Experimental), drawn only from TCM's own React blocks. `/tcm:convert-skill <skill>` tells an assistant how to get there.

**Spec:** `docs/superpowers/specs/2026-12-09-tcm-skills-design.md` - "Phase 4", "Risks" item 3, "Shared interfaces" (binding names: `define_skill_page`, section id `skill-previews`, event `SkillPageChanged { id: String }`, `EXPERIMENTAL_TOOLS`, `EXPERIMENTAL_SECTIONS`, `KNOWN_UI_BLOCKS`, `crate::experimental::on()`).

**Architecture.** Rust owns the spec: it parses and validates it (`skills/page_data.rs` for the nine block data shapes, `skills/page_spec.rs` for the page structure), stores it (`skills/page_store.rs`, one JSON file per page under app local data), and resolves it for the webview (`skills/page_view.rs`, which reads workspace files read-only and turns every section into a typed `BlockData`). The bridge (`ai_bridge/skill_page_routes.rs`) and MCP layer (`catalogue.rs`, `dispatch.rs`) expose three experimental tools. The webview never sees raw spec JSON: it gets typed `SkillPageView` through generated bindings, and maps each `BlockData` variant to one component in `src/screens/SkillPreviews/blocks/`.

**Tech stack:** Rust (serde_json, specta, tauri-specta events), React 19 + TS, vitest + Testing Library, `@tauri-apps/api/mocks`.

---

## Assumed from earlier phases

Names this plan relies on that are not in the spec's "Shared interfaces". If the merged Phase 1-3 code uses a different name, use the merged name, say so in that task's commit message, and do not rename anything listed in Shared interfaces.

| Assumed name | Phase | Used by |
|---|---|---|
| `src-tauri/src/skills/mod.rs` exists and declares `pub mod manifest;` | 1 | Tasks 1-4 |
| `skills::manifest::parse(text: &str) -> Result<SkillManifest, String>` (the `tcm.json` parser; its `Err` is a sentence) | 1 | Task 2 |
| `crate::fs_safe::safe_entry(name: &str) -> Option<Vec<&str>>` (lifted from `guide.rs`) | 1 | Task 4 |
| `/tools` bridge answer carries `"experimental": bool` beside `"modules"`, and `tools/list` / the call-time refusal hide and refuse every name in `ai_tools::EXPERIMENTAL_TOOLS` while it is false or Basic mode is on | 2 | Tasks 5, 6, 8 |
| `ai_bridge::experimental_guard_for(path: &str, on: bool) -> Option<(u16, String)>`, refusing every `/skills/` path while off (called once in `route_as` beside `module_guard`) | 2 | Task 5 |
| `src-tauri/src/ai_bridge/skill_routes.rs` exists (Phase 2 routes); this plan adds a sibling file | 2 | Task 5 |
| `src/lib/mcpTools.ts` exports `EXPERIMENTAL_TOOLS` (TS mirror of the Rust array) | 2 | Task 6 |
| `src/lib/experimental.ts`: `EXPERIMENTAL_SECTIONS` already holds `"test-case-generator"`; `sectionShown`, `shouldLeaveHidden` and `leaveTarget` in `src/lib/modules.ts` already treat every member as hidden while off / in Basic mode | 1, 3 | Task 9 |
| `TITLE_NOTES` already carries `"test-case-generator": "Experimental"` (pattern to copy) | 3 | Task 9 |

## Global constraints

- **No markup from an assistant is ever loaded.** No `dangerouslySetInnerHTML`, `innerHTML`, `<iframe>`, `srcDoc`, `eval`, `new Function` or `<object>` anywhere under `src/screens/SkillPreviews/`. Markdown goes through `src/components/MarkdownView.tsx` (marked + DOMPurify); SVG goes into an `<img>` as a `data:image/svg+xml;base64,` URL, never into the DOM. (Task 11 holds the scan.)
- **A preview never writes.** Blocks import nothing from `src/bindings.ts`, `@tauri-apps/*`, `src/lib/ipc.ts` or any store that reaches Rust. `review_panel` and `confirm_dialog` answers stay in component state. The only IPC on the screen is in `src/screens/SkillPreviews/index.tsx` / `queries.ts`: list, read, remove a preview (a local file).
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
2. **SVG through `<img src="data:image/svg+xml;base64,...">`, no sanitizer.** The CSP already allows `img-src 'self' data: blob:`; an SVG loaded as an image runs no script, fires no handlers and fetches nothing. Inlining would need a second sanitizer (DOMPurify SVG profile) and a new allowlist to keep right forever - the bet `src/lib/markdown.ts` warns about. As defence in depth, Rust refuses an SVG with `<script`, `<foreignObject`, an `on...=` attribute, or an `href` / `xlink:href` not starting with `#`, so a stored spec stays plain.
3. **Markdown** (`markdown` block and `document_viewer`) is drawn by the existing `MarkdownView`, whose links leave for the system browser.
4. **`tool_result` is a snapshot.** The assistant embeds the answer it got from a named TCM tool (`tool` must be in `KNOWN_TOOLS`). TCM never re-runs a tool to draw a page; the badge reads "From <tool>, as the assistant received it".
5. **`workspace_file` is read when the page is opened**, read-only, only inside `app_local_data_dir()/skill-work/<feature>/`, at most 512 KiB. A file not there yet is a warning at define time (the skill may write it later) and a sentence inside that section when viewed.
6. **`stand_in` data is always labelled** "Stand-in data" in a warning-tone pill on its section.
7. **Rail placement:** `skill-previews` sits in the `advanced` group ("Tools"), after Crystal Reports, in `NO_SHORTCUT` (no Ctrl+number) and not in `BASIC_ORDER`. It is a tool for people building skills, not an everyday case screen.
8. **Storage:** `app_local_data_dir()/skill-pages/<id>.json` (hangs off the identifier, so a dev build keeps its own), written with `ai_tools::atomic_write`. Defining an existing id replaces it. At most 50 pages.
9. **A page's skill need not be installed** (a skill being written may only be a local folder); the screen shows "Installed" / "Not installed" from `skills::installed`.
10. **`proposed_manifest`** (optional): the `tcm.json` the assistant proposes, validated with the Phase 1 parser, shown read-only with a Copy button - the hand-off the spec describes ("copy the `tcm.json` into phr-foundry").
11. **No disk cache** for pages in the webview: they are local files, read with a plain `useQuery` and invalidated by `SkillPageChanged`. `src/lib/cache.ts` is not involved.

## Review Focus

1. A preview never writes or reaches a real question - Task 11 `tests/screens/SkillPreviews/safety.test.ts` ("blocks import no IPC") and Task 10 `ConfirmDialog` / `ReviewPanel` tests ("answering calls no command").
2. No assistant markup reaches the DOM - Task 11 safety scan ("no innerHTML/iframe/srcDoc") + Task 10 `DiagramArea` test (an `<img>` with a base64 data URL, no `<svg>` from the data) + Task 1 `svg_with_script_or_outside_link_is_refused`.
3. Workspace reads cannot leave `skill-work/<feature>/` - Task 4 `workspace_paths_that_escape_are_refused` (`..`, absolute, drive, backslash, UNC) and Task 2 `workspace_path_rules_are_checked_at_define_time`.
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
  "proposed_manifest": { "schema": 1, "skill": "phx-test-design", "uses": [], "replaces": {}, "ui": {}, "formats": {} },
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
| `skill` | required, `^[a-z0-9][a-z0-9-]{0,63}$` (a skill folder name) |
| `summary` | optional string, at most 500 chars |
| `proposed_manifest` | optional object; `skills::manifest::parse(&value.to_string())` must accept it, and its `skill` must equal the page's `skill` |
| `sections` | required array, 1-20 items |
| `sections[i].block` | one of `document_viewer`, `file_picker`, `diagram_area`, `case_list`, `question_list`, `stage_table`, `review_panel`, `confirm_dialog`, `markdown` |
| `sections[i].title` | optional, trimmed, 1-80 chars |
| `sections[i].source.kind` | `workspace_file` (`feature`, `path`), `tool_result` (`tool`, `result`) or `stand_in` (`value`) |
| `source.feature` | `^[a-z0-9][a-z0-9-]{0,63}$` (Phase 2's feature slug) |
| `source.path` | relative, `/`-separated, no empty part, no `.` or `..` part, no `\`, no `:`, at most 256 chars; extension by block (below); `""` allowed only for `file_picker` (the feature folder itself) |
| `source.tool` | a member of `skills::manifest::KNOWN_TOOLS` |
| whole spec | `serde_json::to_string(spec).len()` at most `MAX_SPEC_BYTES = 524_288` |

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
- `spec: <n> bytes - a page is at most 524288 bytes; put long text in workspace files`
- `<field>: unknown field "<k>"`
- `schema: must be 1`
- `id: required - lowercase letters, digits and hyphens, 1 to 64 characters, starting with a letter or digit`
- `id: "<x>" is not lowercase letters, digits and hyphens (1 to 64, starting with a letter or digit)`
- `title: required, 1 to 120 characters`
- `skill: required - the skill's folder name, lowercase letters, digits and hyphens`
- `summary: at most 500 characters`
- `proposed_manifest: <parser sentence>`
- `proposed_manifest.skill: must be "<skill>", the page's skill`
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

---

## Task 1: block data shapes (`skills/page_data.rs`)

**Files:**
- Create: `src-tauri/src/skills/page_data.rs`
- Modify: `src-tauri/src/skills/mod.rs` (`pub mod page_data;`), `src-tauri/src/skills/manifest.rs` only if `KNOWN_UI_BLOCKS` lacks any of the nine (append, never rename)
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
pub struct PreviewCase { pub title: String, pub priority: Option<u8>, pub tags: Vec<String>, pub preconditions: Option<String>, pub steps: Vec<PreviewStep> }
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
    CaseList { cases: Vec<PreviewCase> },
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
  - `blocks_match_the_manifest_ui_blocks`: `BLOCKS` as a set equals `v2_lib::skills::manifest::KNOWN_UI_BLOCKS` as a set; every `BlockKind::parse(name)` round-trips through `.name()`.
  - `stand_in_values_become_typed_data`: one assertion per block, e.g. `block_data(BlockKind::CaseList, &json!({"cases":[{"title":"Carry forward","priority":2,"steps":[{"action":"Open","expected":"Shown"}],"extra":1}]}), "v")` equals `Ok(BlockData::CaseList{cases: vec![PreviewCase{ title:"Carry forward".into(), priority:Some(2), tags:vec![], preconditions:None, steps: vec![PreviewStep{action:"Open".into(), expected:Some("Shown".into())}] }]})` (unknown `extra` ignored); a bare array works the same.
  - `wrong_shapes_name_the_field`: `block_data(BlockKind::QuestionList, &json!("x"), "sections[1].source.value")` is `Err(vec!["sections[1].source.value: a question_list is a list of { question, answer }".into()])`; `CaseList` with `[{"title":""},{"title":"ok","priority":7}]` returns BOTH `...: a case_list is a list of cases, each with a title` and `...: case 2: priority is 1 to 4`.
  - `limits_are_enforced`: 301 cases → `...: at most 300 cases`; a 32 769-char markdown → `...: at most 32768 characters`; 201 file names → `...: at most 200 file names`.
  - `svg_with_script_or_outside_link_is_refused`: `svg_problem` is `None` for `<svg xmlns="http://www.w3.org/2000/svg"><a href="#n1"><rect/></a></svg>` (the xmlns attribute is not an href) and for an `<?xml ...?>` prolog before `<svg`; `Some("a script")` for `<svg><SCRIPT>`, `Some("a foreignObject")`, `Some("an event attribute")` for `<rect onload ="x"/>`, `Some("an outside link")` for `<image href="https://x/y.png"/>` and `xlink:href='file:///c:/a'`. `block_data(DiagramArea, &json!("<svg><script/></svg>"), "f")` is `Err(vec!["f: the SVG has a script - TCM shows plain drawings only"])`; `json!("<div/>")` → `f: a diagram_area is an SVG drawing starting with <svg`.
  - `workspace_exts_per_block`: `DiagramArea` → `Some(&[".svg"])`, `DocumentViewer` → `Some(&[".md", ".txt"])`, `FilePicker` → `Some(&[])`, `ConfirmDialog` / `ReviewPanel` → `None`.
- [ ] **Step 2: run** `cd src-tauri && cargo test --test suite skill_page_data::` → fails (module missing).
- [ ] **Step 3: implement** the interfaces above. Shape checks are hand-written over `serde_json::Value` (no `serde` derive on input) so messages are exact. If `KNOWN_UI_BLOCKS` lacks names, append them in `manifest.rs` (Shared interfaces allow adding).
- [ ] **Step 4: run** the same command → passes.
- [ ] **Step 5: commit**
```bash
git add src-tauri/src/skills/page_data.rs src-tauri/src/skills/mod.rs src-tauri/src/skills/manifest.rs src-tauri/tests/suite/skill_page_data.rs src-tauri/tests/suite/main.rs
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
pub const MAX_SPEC_BYTES: usize = 524_288;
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
    pub proposed_manifest: Option<SkillManifest>,
    /// The manifest exactly as sent, pretty-printed, for the Copy button.
    pub proposed_manifest_text: Option<String>,
    pub sections: Vec<PageSection>,
}

/// The whole spec, or every error in it (in field order).
pub fn validate(spec: &serde_json::Value) -> Result<PageSpec, Vec<String>>;
/// `validate` for a route body `{ "spec": <object or JSON string> }`.
pub fn validate_body(body: &str) -> Result<PageSpec, Vec<String>>;
/// `true` for `^[a-z0-9][a-z0-9-]{0,63}$` - ids, skill names, feature slugs.
pub fn is_slug(s: &str) -> bool;
/// `true` for a relative workspace path per the table (no `.`/`..`/empty part, no `\`, no `:`, at most 256 chars).
pub fn is_workspace_path(p: &str) -> bool;
/// The refusal text: `REFUSED_HEADER` then one "- <error>" line each.
pub fn refusal_text(errors: &[String]) -> String;
```

- [ ] **Step 1: failing tests:**
  - `a_full_spec_validates`: the pinned example above (with `skill_status` in `KNOWN_TOOLS`, and a `proposed_manifest` the Phase 1 parser accepts) gives `Ok`, 3 sections, `PageSource::WorkspaceFile{feature:"leave-carry-forward", path:"requirement.md"}` first, `proposed_manifest_text` is `Some` and parses back to the same JSON.
  - `every_error_is_reported_at_once_with_its_field`: `{"schema":2,"id":"Bad Id","title":"","skill":"x","sections":[{"block":"chart","source":{"kind":"stand_in","value":1}},{"block":"markdown","source":{"kind":"url"}}],"colour":"red"}` → `Err` equal to exactly (order: top-level fields, then sections):
    `schema: must be 1`, `id: "Bad Id" is not lowercase letters, digits and hyphens (1 to 64, starting with a letter or digit)`, `title: required, 1 to 120 characters`, `spec: unknown field "colour"`, `sections[0].block: "chart" is not a block - use one of document_viewer, file_picker, diagram_area, case_list, question_list, stage_table, review_panel, confirm_dialog, markdown`, `sections[1].source.kind: "url" is not a source - use workspace_file, tool_result or stand_in`.
  - `workspace_path_rules_are_checked_at_define_time`: for `diagram_area` with paths `../x.svg`, `/x.svg`, `C:/x.svg`, `a\\b.svg`, `a//b.svg`, `./a.svg`, `\\\\srv\\s\\a.svg` each gives `sections[0].source.path: a relative path inside the feature's workspace, with / between parts and no . or ..`; `analysis/journeys.png` gives `sections[0].source.path: a diagram_area reads .svg`; `file_picker` with `""` is accepted; `confirm_dialog` with any `workspace_file` gives `sections[0].source: a confirm_dialog holds its own question - give it as stand_in or tool_result, not workspace_file`.
  - `tool_results_name_a_known_tool`: `tool:"rm_rf"` → message listing `KNOWN_TOOLS` joined by `", "`; its `result` is checked with the block's shape (`.result` in the field).
  - `size_and_count_limits`: 21 sections → `sections: give 1 to 20 sections`; 0 sections → same; a spec over 524 288 bytes → only `spec: <n> bytes - a page is at most 524288 bytes; put long text in workspace files` (no further checks run past the size error).
  - `manifest_must_parse_and_match`: a `proposed_manifest` the parser refuses → `proposed_manifest: <the parser's own sentence>` (assert with `starts_with("proposed_manifest: ")` and that it contains the parser's `Err` text); skill mismatch → `proposed_manifest.skill: must be "phx-test-design", the page's skill`.
  - `body_accepts_object_or_string`: `validate_body(r#"{"spec":{...}}"#)` and the same spec as a JSON string both `Ok`; `validate_body("nope")` → `Err(vec!["spec: not readable JSON - send one JSON object"])`; `{"spec":[1]}` → `spec: must be a JSON object`.
  - `refusal_text_lists_each_error`: `refusal_text(&["a".into(),"b".into()]) == format!("{REFUSED_HEADER}\n- a\n- b")`.
- [ ] **Step 2: run** `cd src-tauri && cargo test --test suite skill_page_spec::` → fails.
- [ ] **Step 3: implement.** Walk the `Value` by hand (unknown-key check on page / section / source with the allowed key sets), call `page_data::block_data` for inline data with field `sections[<i>].source.value` / `.result`, `skills::manifest::parse` for the manifest.
- [ ] **Step 4: run** → passes.
- [ ] **Step 5: commit** (`feat(v2): validate skill preview page specs, every error at once`), same heredoc form and trailer.

## Task 3: page storage and change listeners (`skills/page_store.rs`)

**Files:**
- Create: `src-tauri/src/skills/page_store.rs`; modify `skills/mod.rs`
- Modify: `src-tauri/tests/suite/serial.rs` (new lock `skill_pages()`, a standalone entry in the LOCK ORDER comment: taken alone)
- Test: `src-tauri/tests/suite/skill_page_store.rs` + `mod` line

**Interfaces:**
```rust
pub const MAX_PAGES: usize = 50;
pub const PAGES_FULL: &str = "There are already 50 preview pages - remove one with remove_skill_page, or ask the person to remove one in Skill previews.";

/// What is kept on disk: the spec as sent (re-validated on every read) and when.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct StoredPage { pub schema: u32, pub defined_at: String /* RFC 3339, chrono */, pub spec: serde_json::Value }

pub enum Saved { New, Replaced }

/// `<local_data>/skill-pages`.
pub fn pages_dir(local_data: &Path) -> PathBuf;
/// `<local_data>/skill-work` (Phase 2's workspace root, by the Shared-interfaces path).
pub fn workspace_dir(local_data: &Path) -> PathBuf;

/// Set once in app setup (the bridge has no AppHandle), or by a test.
pub fn set_root(local_data: PathBuf);
pub fn configured_root() -> Option<PathBuf>;

/// Writes `<id>.json` atomically (`ai_tools::atomic_write`); refuses a NEW id past MAX_PAGES with PAGES_FULL;
/// tells listeners `id`. `spec_json` is the validated spec's original Value.
pub fn save(dir: &Path, page: &PageSpec, spec_json: &serde_json::Value, now: &str) -> Result<Saved, String>;
/// Every `<id>.json`, sorted by id; an unreadable file is logged (applog) and listed with `Err(sentence)`.
pub fn list(dir: &Path) -> Vec<(String, Result<StoredPage, String>)>;
pub fn read(dir: &Path, id: &str) -> Result<StoredPage, String>;
/// Removes `<id>.json` (an id that is not a slug, or not there, is `Err`); tells listeners.
pub fn remove(dir: &Path, id: &str) -> Result<(), String>;

pub fn on_page_changed(f: impl Fn(&str) + Send + Sync + 'static);
```
Messages: `"<id>" is not a preview page` (missing), `the preview page could not be saved - Settings, Logs has the details` (I/O, raw error to `applog::warn`), `the preview page could not be read - Settings, Logs has the details`.

- [ ] **Step 1: failing tests** (each in its own `tempfile::tempdir()`; tests that touch listeners or `set_root` take `serial::skill_pages()`):
  - `save_then_list_and_read`: save a validated page → `Saved::New`, `list` has one entry with that id, `read` returns `defined_at` as given and `spec` equal to the input JSON; the file is `<dir>/<id>.json`.
  - `same_id_replaces`: second save → `Saved::Replaced`, still one entry, new `defined_at`.
  - `the_fiftieth_page_is_the_last_new_one`: 50 saves fine; a 51st new id → `Err(PAGES_FULL)`; re-saving an existing id with 50 present → `Ok(Replaced)`.
  - `no_temp_file_is_left`: after a save, `read_dir` holds only `*.json` names equal to ids.
  - `remove_deletes_and_refuses_unknown`: `remove(dir,"x")` on a missing id → `Err("\"x\" is not a preview page")`; `remove(dir,"../a")` → same form, and no file outside `dir` is touched.
  - `a_corrupt_file_lists_as_a_problem`: write `bad.json` = `{` → `list` returns `("bad", Err(_))` and no panic.
  - `listeners_hear_save_and_remove`: register a listener pushing ids into a `Mutex<Vec<String>>`; save `a`, remove `a` → `["a","a"]`.
  - `roots_are_beside_each_other`: `pages_dir(p) == p.join("skill-pages")`, `workspace_dir(p) == p.join("skill-work")`.
- [ ] **Step 2: run** `cd src-tauri && cargo test --test suite skill_page_store::` → fails.
- [ ] **Step 3: implement** (listener list pattern copied from `autorun/store.rs` `on_scripts_changed`: listeners cloned out before calling, no lock held). Root in a `Mutex<Option<PathBuf>>`.
- [ ] **Step 4: run** → passes.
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
    pub proposed_manifest: Option<String>,
    pub sections: Vec<SectionView>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct SkillPageSummary { pub id: String, pub title: String, pub skill: String, pub sections: u32, pub defined_at: String, pub problem: Option<String> }

/// Re-validates the stored spec and resolves every section. `installed` is passed in (the command asks `skills::installed`).
pub fn view(stored: &StoredPage, workspace_root: &Path, installed: bool) -> Result<SkillPageView, String>;
pub fn summaries(listed: Vec<(String, Result<StoredPage, String>)>) -> Vec<SkillPageSummary>;
/// The file a workspace source names, inside `<workspace_root>/<feature>/` and nowhere else.
pub fn resolve_workspace(workspace_root: &Path, feature: &str, path: &str) -> Result<PathBuf, String>;
/// Warnings for `define_skill_page`'s answer: workspace files not there yet.
pub fn missing_files(page: &PageSpec, workspace_root: &Path) -> Vec<String>;
```
Section sentences (person-facing, no path): `This file is not in the skill's workspace yet.`, `This file is larger than 512 KB, too large for a preview.`, `This file could not be read. Settings, Logs has the details.`, `This file does not fit a <block>: <first shape error without its field prefix>.`, `This file's location is outside the skill's workspace.` A stored spec that no longer validates: `Err("This preview no longer matches the page format. Ask the assistant to define it again.")`.

- [ ] **Step 1: failing tests:**
  - `stand_in_and_tool_result_sections_resolve_inline`: a stored page with one of each → `origin` `StandIn` / `ToolResult{tool:"skill_status"}`, `data` `Some(..)`, `problem` `None`.
  - `workspace_files_are_read_and_typed`: write `<ws>/feat/analysis/j.svg` (plain SVG), `<ws>/feat/req.md`, `<ws>/feat/cases.json`; view → `DiagramArea{svg}`, `DocumentViewer{text}`, `CaseList{..}`; a `file_picker` with path `""` lists the feature folder's files only (no folders, no recursion), sorted: `["cases.json","req.md"]`.
  - `workspace_paths_that_escape_are_refused`: `resolve_workspace(ws,"feat","../other/x.md")`, `"/x.md"`, `"C:/x.md"`, `"a\\..\\..\\x.md"`, `"\\\\srv\\s\\x.md"` → `Err("This file's location is outside the skill's workspace.")`; a feature `"../x"` → same. Where the test can create a directory junction (`std::os::windows::fs::symlink_dir` succeeds without admin only in developer mode, so the test skips that case when creation fails), a junction under `feat/` pointing outside is refused after `canonicalize` (canonical path must start with canonical `<ws>/<feature>`).
  - `missing_large_and_misshapen_files_say_so_in_the_section`: missing → `problem == Some("This file is not in the skill's workspace yet.")`, `data == None`; a 600 KiB `.md` → the 512 KB sentence; `cases.json` = `{"x":1}` → `This file does not fit a case_list: a case_list is a list of cases, each with a title.`; an SVG with `<script>` → `This file does not fit a diagram_area: the SVG has a script - TCM shows plain drawings only.`
  - `a_stored_spec_that_no_longer_validates_is_refused_whole`: `view` on `StoredPage{spec: json!({"schema":9})}` → `Err` with the sentence above; `summaries` lists it with `problem: Some(..)`.
  - `missing_files_are_warnings`: `missing_files` returns `sections[0].source: feat/req.md is not in the workspace yet - the section says so until the skill writes it` for an absent file and nothing for a present one.
- [ ] **Step 2: run** `cd src-tauri && cargo test --test suite skill_page_view::` → fails.
- [ ] **Step 3: implement.** `resolve_workspace` uses `crate::fs_safe::safe_entry` on `feature` and `path`, joins, then (for an existing target) `canonicalize`s both and checks `starts_with`. Reads with a size check from `metadata` before reading. I/O errors logged with `applog::warn` (path allowed in the log, never in the sentence).
- [ ] **Step 4: run** → passes.
- [ ] **Step 5: commit** (`feat(v2): resolve skill preview pages for the screen, reading only the skill workspace`).

## Task 5: bridge routes (`ai_bridge/skill_page_routes.rs`)

**Files:**
- Create: `src-tauri/src/ai_bridge/skill_page_routes.rs`
- Modify: `src-tauri/src/ai_bridge/mod.rs` (`mod skill_page_routes; pub use skill_page_routes::*;` beside `mod skill_routes;`, three arms in the route match next to the Phase 2 `/skills/` arms)
- Test: `src-tauri/tests/suite/skill_page_routes.rs` + `mod` line

**Interfaces:**
```rust
/// POST /skills/page-define  body: { "spec": ... }
pub(crate) fn skill_page_define(body: &str) -> (u16, String);
/// GET /skills/pages -> JSON [{ id, title, skill, sections, defined_at, problem }]
pub(crate) fn skill_pages_list() -> (u16, String);
/// POST /skills/page-forget  body: { "id": "..." }
pub(crate) fn skill_page_forget(body: &str) -> (u16, String);
/// The same three, against explicit roots, for tests.
pub fn skill_page_define_at(local_data: &Path, body: &str, now: &str) -> (u16, String);
pub fn skill_pages_list_at(local_data: &Path) -> (u16, String);
pub fn skill_page_forget_at(local_data: &Path, body: &str) -> (u16, String);
pub const PAGES_NOT_READY: &str = "Skill previews are not ready yet - try again in a moment.";
```
Arms in `route_as`:
```rust
("POST", "/skills/page-define") => skill_page_define(body),
("GET", "/skills/pages") => skill_pages_list(),
("POST", "/skills/page-forget") => skill_page_forget(body),
```
Route names avoid every word in `smells_like_a_write` ("define", "pages", "forget"). The Phase 2 experimental guard covers them by the `/skills/` prefix; no per-arm check.

Answers: define → 400 `refusal_text(errors)`; 409 `PAGES_FULL`; 200 `{"id","replaced","warnings","where":"TCM: Tools, Skill previews"}`. forget → 400 `give the id of a preview page (list_skill_pages lists them)` for a missing id; 404 `"<id>" is not a preview page`; 200 `{"removed":"<id>"}`. No root set → 503 `PAGES_NOT_READY`.

- [ ] **Step 1: failing tests:**
  - `a_valid_spec_is_saved_and_answers_with_warnings`: `skill_page_define_at(tmp, body, "2026-12-09T10:00:00Z")` → `200`, JSON `replaced == false`, `warnings` has the missing-workspace-file warning, `where == "TCM: Tools, Skill previews"`; `<tmp>/skill-pages/<id>.json` exists. Again → `replaced == true`.
  - `a_refused_spec_saves_nothing_and_lists_every_error`: two-error spec → `400`, text starts with `REFUSED_HEADER` and contains both `- ` lines; `skill-pages/` is absent or empty.
  - `list_and_forget`: list after one define → one summary; forget it → `200 {"removed":..}`; forget again → `404 "\"<id>\" is not a preview page"`; forget with `{}` → `400`.
  - `skill_page_routes_are_refused_while_experimental_is_off`: for each of the three paths, `experimental_guard_for(path, false)` is `Some((404, _))` (status per Phase 2) and `experimental_guard_for(path, true)` is `None`; `module_of_route(path)` is `None` (not a module's).
  - `no_skill_page_route_smells_like_a_write`: `!smells_like_a_write("POST"|"GET", path)` for all three.
- [ ] **Step 2: run** `cd src-tauri && cargo test --test suite skill_page_routes::` → fails.
- [ ] **Step 3: implement**; the un-suffixed functions read `page_store::configured_root()` and delegate to the `_at` ones with `chrono::Utc::now().to_rfc3339()`.
- [ ] **Step 4: run** → passes; also `cargo test --test suite ai_bridge::` (the route table tests) → passes.
- [ ] **Step 5: commit** (`feat(v2): bridge routes to define, list and forget skill preview pages`).

## Task 6: MCP tools (catalogue, dispatch, gating, TS mirror)

**Files:**
- Modify: `src-tauri/src/mcp/catalogue.rs` (three entries, beside Phase 2's skill tools), `src-tauri/src/mcp/dispatch.rs` (three arms), `src-tauri/src/ai_tools.rs` (append to `EXPERIMENTAL_TOOLS`), `src/lib/mcpTools.ts` (three `MCP_TOOLS` entries + `EXPERIMENTAL_TOOLS`)
- Test: `src-tauri/tests/suite/skill_page_tools.rs` + `mod` line

**Catalogue entries** (descriptions are the assistant's instructions; keep them to these facts):
```rust
{
  "name": "define_skill_page",
  "description": "Build or replace an Experimental preview page that shows how a skill would look inside TCM, from TCM's own blocks. Give `spec`: { schema: 1, id (lowercase letters, digits, hyphens), title, skill, summary?, proposed_manifest? (the tcm.json you propose), sections: 1 to 20 of { block, title?, source } }. block is one of document_viewer, file_picker, diagram_area, case_list, question_list, stage_table, review_panel, confirm_dialog, markdown. source is { kind: \"workspace_file\", feature, path } (a file the skill writes in its TCM workspace, read when the page is opened), { kind: \"tool_result\", tool, result } (a TCM tool's answer you already have, shown as received), or { kind: \"stand_in\", value } (invented sample data, labelled as such). review_panel and confirm_dialog take stand_in or tool_result only. Data shapes: document_viewer and markdown are markdown text; file_picker a list of file names; diagram_area SVG (no script, foreignObject, event attributes or outside links); case_list a list of { title, priority?, tags?, preconditions?, steps?: [{ action, expected? }] }; question_list [{ question, answer? }]; stage_table [{ stage, state, note? }]; review_panel { prompt, items? }; confirm_dialog { question, detail? }. At most 512 KB per spec and 50 pages. A page only shows data: it runs nothing, and its review and confirm answers stay in TCM. A refusal lists every error: fix them all and send the whole spec again. The same id replaces a page.",
  "inputSchema": schema(json!({ "spec": { "type": "object", "description": "The page spec described above." } }), &["spec"]),
},
{
  "name": "list_skill_pages",
  "description": "The Experimental preview pages TCM holds: id, title, skill, number of sections, when each was defined, and a problem if one no longer matches the page format.",
  "inputSchema": schema(json!({}), &[]),
},
{
  "name": "remove_skill_page",
  "description": "Remove one Experimental preview page by id (list_skill_pages lists them). Only the preview goes; no skill or workspace file is touched.",
  "inputSchema": schema(json!({ "id": { "type": "string", "description": "The page's id." } }), &["id"]),
},
```
**Dispatch arms:**
```rust
"define_skill_page" => call("POST", "/skills/page-define", &args.to_string()),
"list_skill_pages" => call("GET", "/skills/pages", ""),
"remove_skill_page" => call("POST", "/skills/page-forget", &args.to_string()),
```
**`mcpTools.ts`:** `{ name: "define_skill_page", label: "Build a skill preview", summary: "Lays out a preview page from TCM's own blocks, to see how a skill would look inside TCM." }`, `{ name: "list_skill_pages", label: "Skill previews", summary: "The preview pages TCM holds." }`, `{ name: "remove_skill_page", label: "Remove a skill preview", summary: "Removes one preview page; nothing else is touched." }`; the three names appended to `EXPERIMENTAL_TOOLS`.

- [ ] **Step 1: failing tests** (modelled on `save_test_file_is_offered_only_with_auto_run_or_api_templates` in `tcm_mcp.rs`, with the Phase 2 `/tools` answer shape):
  - `page_tools_are_listed_only_with_experimental_on`: `tools/list` with `{"disabled":[],"modules":[],"experimental":false}` has none of the three; with `true` has all three; Basic mode on (Phase 2's Basic-mode answer shape) has none.
  - `page_tools_are_refused_while_off_and_forward_while_on`: off → `isError: true`, nothing past `/tools`; on → `define_skill_page` reaches `("POST","/skills/page-define")` with the arguments whole (`{"spec":{...}}`), `list_skill_pages` → `("GET","/skills/pages","")`, `remove_skill_page` → `("POST","/skills/page-forget", {"id":"a"})`.
  - `page_tools_are_experimental`: each of the three is in `v2_lib::ai_tools::EXPERIMENTAL_TOOLS`; `module_of_tool` returns whatever Phase 2 returns for `get_skill` (assert equal to `module_of_tool("get_skill")`).
  - `the_webview_mirror_lists_the_page_tools`: `include_str!("../../../src/lib/mcpTools.ts")` contains `name: "define_skill_page"` etc., and its `EXPERIMENTAL_TOOLS` block contains all three names.
  - `define_skill_page_names_every_block`: the description contains each of `page_data::BLOCKS` and the words `stand_in`, `512 KB`, `50 pages`.
- [ ] **Step 2: run** `cd src-tauri && cargo test --test suite skill_page_tools::` → fails.
- [ ] **Step 3: implement** the entries, arms and mirrors.
- [ ] **Step 4: run** → passes; then `cargo test --test suite tcm_mcp::` and `cargo test --test suite simple_bridge::` (catalogue parity / Basic-mode tool lists) → pass. If a parity test lists tools per agent role, add the three wherever Phase 2 put `get_skill`.
- [ ] **Step 5: commit** (`feat(v2): define_skill_page, list_skill_pages and remove_skill_page, Experimental only`).

## Task 7: event, webview commands, setup wiring, bindings

**Files:**
- Modify: `src-tauri/src/events.rs` (event), `src-tauri/src/lib.rs` (`collect_events!`, `collect_commands!`, setup: `skills::page_store::set_root(local_data)` and the listener)
- Create: `src-tauri/src/commands/skill_previews.rs`; modify `src-tauri/src/commands/mod.rs`
- Regenerate: `src/bindings.ts`
- Test: `src-tauri/tests/suite/skill_previews_commands.rs` + `mod` line

**Interfaces:**
```rust
// events.rs - Shared interfaces name:
/// A skill preview page was defined, replaced or removed (`id`); Skill previews reads its list again.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct SkillPageChanged { pub id: String }

// commands/skill_previews.rs
pub const PREVIEWS_NEED_EXPERIMENTAL: &str = "Skill previews are part of Experimental features. Turn them on in Settings, General.";
#[tauri::command] #[specta::specta]
pub fn list_skill_previews(app: tauri::AppHandle) -> Result<Vec<SkillPageSummary>, String>;
#[tauri::command] #[specta::specta]
pub fn read_skill_preview(app: tauri::AppHandle, id: String) -> Result<SkillPageView, String>;
#[tauri::command] #[specta::specta]
pub fn remove_skill_preview(app: tauri::AppHandle, id: String) -> Result<(), String>;
/// The testable cores: `experimental` passed in, roots explicit.
pub fn list_previews_in(local_data: &Path, experimental: bool) -> Result<Vec<SkillPageSummary>, String>;
pub fn read_preview_in(local_data: &Path, id: &str, experimental: bool, installed: impl Fn(&str) -> bool) -> Result<SkillPageView, String>;
pub fn remove_preview_in(local_data: &Path, id: &str, experimental: bool) -> Result<(), String>;
```
Setup (lib.rs, beside the `autorun::store::on_scripts_changed` block):
```rust
if let Ok(local) = app.path().app_local_data_dir() { skills::page_store::set_root(local); }
{
    let app = app.handle().clone();
    skills::page_store::on_page_changed(move |id| {
        use tauri_specta::Event as _;
        let _ = events::SkillPageChanged { id: id.to_string() }.emit(&app);
    });
}
```
The Tauri commands pass `crate::experimental::on()` and `|name| crate::skills::installed(&app, name).is_some()`.

- [ ] **Step 1: failing tests:**
  - `previews_are_refused_while_experimental_is_off`: each `_in` function with `experimental: false` → `Err(PREVIEWS_NEED_EXPERIMENTAL)`, and `remove_preview_in` leaves the file in place.
  - `read_marks_installed_from_the_lookup`: `read_preview_in(tmp, "a", true, |n| n == "phx-test-design")` → `installed == true`; with `|_| false` → `false`.
  - `remove_tells_listeners`: under `serial::skill_pages()`, a registered listener hears the id on `remove_preview_in`.
  - `the_event_is_in_the_bindings`: after Step 3's regeneration, `include_str!("../../../src/bindings.ts")` contains `skillPageChanged: makeEvent<SkillPageChanged>("skill-page-changed")`, `listSkillPreviews`, `readSkillPreview`, `removeSkillPreview`.
- [ ] **Step 2: run** `cd src-tauri && cargo test --test suite skill_previews_commands::` → fails.
- [ ] **Step 3: implement**, register in `lib.rs`, then `cd src-tauri && cargo test --test bindings` to regenerate `src/bindings.ts`.
- [ ] **Step 4: run** the module again → passes; `npx tsc --noEmit` → passes.
- [ ] **Step 5: commit** including `src/bindings.ts` (`feat(v2): SkillPageChanged and the Skill previews commands`).

## Task 8: `/tcm:convert-skill` command

**Files:**
- Modify: `src-tauri/src/ai_tools.rs` (`COMMANDS`, after Phase 2's `generate-test-cases`)
- Test: `src-tauri/tests/suite/skill_page_tools.rs` (same module as Task 6)

**The entry (load-bearing text):**
```rust
CommandSpec {
    stem: "convert-skill",
    tool: "define_skill_page",
    desc: "Show how a skill would look inside TCM: propose its tcm.json and build a preview page",
    hint: "[skill name]",
    body: &[
        "Convert this skill into a TCM preview: $ARGUMENTS",
        "",
        "1. Call `get_skill` with that name and read SKILL.md and every reference it returns. If no name was given, or TCM does not have that skill, ask the person which skill they mean (Settings, Experimental, Skills lists the installed ones) and wait for their answer.",
        "2. List each script the skill runs and each question, review or yes/no step it puts to the person in the chat. Map every script to the TCM tool that does the same job, and every step to a TCM block: document_viewer, file_picker, diagram_area, case_list, question_list, stage_table, review_panel, confirm_dialog or markdown. A script with no TCM tool stays unmapped: say so, and never invent a tool.",
        "3. Write the proposed tcm.json: schema 1, skill, uses, replaces (script to TCM tool), ui (step to block), formats. Leave screen out: a preview is not a coded screen.",
        "4. Call `define_skill_page` with one section per step the person would see, in the order the skill runs them, and the proposed tcm.json as proposed_manifest. Bind each section to a file the skill writes in its TCM workspace (workspace_file), to a TCM tool's answer you already have (tool_result), or to invented sample data (stand_in). Prefer real data; TCM labels stand-ins. If it answers with errors, fix every one and send the whole spec again.",
        "5. Tell the person to open Skill previews in TCM, under Tools, and show them the proposed tcm.json. Do not run the skill, publish, upload or change anything else: this is only a preview. Whether the tcm.json goes into phr-foundry is the person's decision.",
    ],
},
```

- [ ] **Step 1: failing tests:**
  - `convert_skill_command_follows_define_skill_page`: `write_commands_in(tmp, &["define_skill_page".into()], ...)` (the existing signature; disabled list naming the tool) writes no `convert-skill.md`; with an empty disabled list it writes `tcm/convert-skill.md` (path per the existing commands test) containing `get_skill`, `define_skill_page`, `proposed_manifest`, `stand_in`, and the `COMMAND_MARKER`.
  - `convert_skill_text_names_every_block`: the joined body contains every name in `page_data::BLOCKS`, and no line ends with `…` or `...`.
- [ ] **Step 2: run** `cd src-tauri && cargo test --test suite skill_page_tools::` → the two new tests fail.
- [ ] **Step 3: implement** the entry.
- [ ] **Step 4: run** → passes; `cargo test --test suite ai_tools::` (existing command tests, e.g. a count of commands) → update only the count/list assertion that enumerates COMMANDS, never a rule.
- [ ] **Step 5: commit** (`feat(v2): /tcm:convert-skill turns a skill into a preview page and a proposed tcm.json`).

## Task 9: register the `skill-previews` section

**Files:**
- Modify: `src/components/Sidebar.tsx` (`Section` union, `CASE_ITEMS`, `NO_SHORTCUT`), `src/components/navGlyphs.tsx` (`GlyphSkillPreviews`), `src/app/titles.ts` (`TITLES`, `TITLE_NOTES`), `src/lib/prefs.ts` (`SECTIONS`), `src/lib/experimental.ts` (`EXPERIMENTAL_SECTIONS`), `src/app/lazyScreens.ts` (`SkillPreviews`), `src/app/CaseScreens.tsx` (render), `src/index.css` (only if other glyphs' hover motion lives there: `.group:hover .ng-skill-previews ...`, motion under `prefers-reduced-motion: no-preference` like the rest)
- Create: `src/screens/SkillPreviews/index.tsx` (placeholder default export rendering the heading-less empty state, filled in Task 12)
- Test: `tests/lib/experimental.test.ts` (Phase 1 file; extend), `tests/components/Sidebar.skillPreviews.test.tsx` (new)

**Values:**
- `CASE_ITEMS` row after Crystal Reports: `{ id: "skill-previews", label: "Skill previews", icon: GlyphSkillPreviews, tone: "nav-ico nav-ico-skill-previews", group: "advanced" }`
- `NO_SHORTCUT`: add `"skill-previews"`; `BASIC_ORDER`: unchanged.
- `TITLES["skill-previews"] = "Skill previews"`; `TITLE_NOTES["skill-previews"] = "Experimental"`.
- `GlyphSkillPreviews`: `<Glyph kind="skill-previews">`, lucide-style paths of a page with blocks (a rectangle with two inner rects), one part named for a hover motion (`ng-block`).
- `CaseScreens`: `{section === "skill-previews" && sectionShown("skill-previews", modules, simple) && <SkillPreviews />}`; the wrapper class joins the `flex min-h-0 flex-1 flex-col` list (the screen fills the height like Crystal Reports).

- [ ] **Step 1: failing tests:**
  - `tests/lib/experimental.test.ts`: `EXPERIMENTAL_SECTIONS` contains `"skill-previews"`; `sectionShown("skill-previews", modules, false)` is false while Experimental is off and true while on (use Phase 1's test helper for the switch); Basic mode on → false either way; `shouldLeaveHidden("skill-previews", false, true)` is true.
  - `tests/components/Sidebar.skillPreviews.test.tsx`: with Experimental on, `visibleCaseItems(new Set(), false)` contains `skill-previews` after `crystal-reports`'s position in the `advanced` group; its row has no Ctrl+number hint (read via the same helper the existing shortcut test uses, `sectionShortcut`); `TITLE_NOTES["skill-previews"] === "Experimental"`.
  - Existing tests that enumerate `CASE_ITEMS` now cover the row automatically: `tests/components/navGlyphs.test.tsx` (expects class `ng-skill-previews`), `tests/lib/prefs.test.ts` (a saved `"skill-previews"` tab survives `loadPrefs`), `tests/tour/tourScript.test.ts`.
- [ ] **Step 2: run** `npm test -- tests/lib/experimental.test.ts tests/components` → new assertions fail.
- [ ] **Step 3: implement** every registration above.
- [ ] **Step 4: run** `npm test -- tests/lib tests/components tests/tour` then `npx tsc --noEmit` (the `Record<Section, string>` in `TITLES` makes a missed place a type error) → pass.
- [ ] **Step 5: commit** (`feat(v2): Skill previews section under Tools, Experimental only`).

## Task 10: the nine blocks

**Files:**
- Create under `src/screens/SkillPreviews/blocks/`: `DocumentViewer.tsx`, `FilePicker.tsx`, `DiagramArea.tsx`, `CaseList.tsx`, `QuestionList.tsx`, `StageTable.tsx`, `ReviewPanel.tsx`, `ConfirmDialog.tsx`, `MarkdownBlock.tsx`, `index.ts`
- Create: `src/screens/SkillPreviews/svgDataUrl.ts`
- Test: `tests/screens/SkillPreviews/blocks.test.tsx`, `tests/screens/SkillPreviews/svgDataUrl.test.ts`

**Interfaces** (types from the generated bindings; each block takes only its own variant's fields and a `label` for accessible names):
```ts
// svgDataUrl.ts - UTF-8 safe: TextEncoder -> base64 (btoa over bytes).
export function svgDataUrl(svg: string): string; // "data:image/svg+xml;base64,..."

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
- `DiagramArea`: `usePanZoom` + `PanZoomViewport` + `PanZoomControls` around `<img alt={label} src={svgDataUrl(data.svg)} draggable={false} />`; natural size read from `img.onLoad`.
- `CaseList`: one row per case (title, `P<priority>` pill with `label-trim`, tags), expandable (`IconShowSteps` / `IconHideSteps`) to preconditions and steps; step text through `CaseText`.
- `QuestionList`: question, then answer or "Not answered yet" in `text-muted`.
- `StageTable`: a `<table>` with Stage / State / Note; state as a `StatusPill`-style token pill.
- `ReviewPanel`: prompt, items list, buttons "Looks right" (`IconConfirm`) and "Needs changes" (`IconEdit`) with a note textarea for the latter; after answering shows "You answered: <answer>. In a preview this answer stays on this screen." and a "Change answer" (`IconUndo`) button.
- `ConfirmDialog`: inline card (not a modal: a preview must not trap focus or cover the screen) with question, detail, "Yes" (`IconConfirm`) / "No" (`IconCancel`); after answering the same stays-on-this-screen sentence.

- [ ] **Step 1: failing tests** (`blocks.test.tsx`, plain render, no IPC mocked):
  - one test per block rendering from a fixture `BlockData` and asserting visible content (e.g. CaseList: `getByText("Carry forward")`, `getByText("P2")`, expanding shows step `Open`; StageTable: a `row` with `analysis` and `drafted`).
  - `DiagramArea draws an image, never the SVG itself`: given `<svg xmlns="http://www.w3.org/2000/svg"><circle id="dot"/></svg>`, `getByRole("img", { name: "Journeys" })` has `src` starting `data:image/svg+xml;base64,`, and `container.querySelector("svg circle#dot")` is null.
  - `ConfirmDialog answering calls no command`: install `mockIPC(spy)`, click "Yes" → text `You answered: Yes. In a preview this answer stays on this screen.` shows and `spy` was never called; same for `ReviewPanel` "Needs changes" with a note.
  - `every block kind has a component`: `Object.keys(BLOCK_COMPONENTS).sort()` equals `[...PREVIEW_BLOCKS].sort()`.
  - `svgDataUrl.test.ts`: round-trip `atob` of the payload decoded as UTF-8 equals the input for a string containing `é` and `→`.
- [ ] **Step 2: run** `npm test -- tests/screens/SkillPreviews` → fails.
- [ ] **Step 3: implement** the blocks.
- [ ] **Step 4: run** `npm test -- tests/screens/SkillPreviews tests/ui-consistency.test.ts` → pass.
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
- `PageRenderer`: heading block (title, `skill` with an "Installed" / "Not installed" pill, summary through `MarkdownView`, "Defined <timeAgo>"), then each section in a `SectionFrame`: `data` → `BLOCK_COMPONENTS[data.block]` (a typed switch, so TS proves exhaustiveness), `problem` → the sentence in `text-muted` inside the frame. A section title falls back to the block's human name ("Document", "Files", "Diagram", "Test cases", "Questions", "Stages", "Review", "Confirm", "Notes").
- `SectionFrame`: bordered `bg-surface` card, title, origin pill; the stand-in pill uses `bg-warning/15 text-warning` + `label-trim`.
- If `proposed_manifest` is set: a "Proposed tcm.json" card, `<pre>` text and a "Copy tcm.json" button (`IconCopy`, `copyText`, toast "tcm.json copied.").

- [ ] **Step 1: failing tests:**
  - `PageRenderer.test.tsx`: a page with a stand-in markdown section, a workspace-file section with `problem: "This file is not in the skill's workspace yet."`, and a tool-result stage table → the texts `Stand-in data`, `This file is not in the skill's workspace yet.`, `From skill_status, as the assistant received it` all show; the section without a title is headed `Notes`; `Not installed` shows for `installed: false`; "Copy tcm.json" copies the manifest text (mock `copyText`).
  - `safety.test.ts` (source scan, like `ui-consistency.test.ts`'s walker, over `src/screens/SkillPreviews/**`):
    - `no assistant markup is loaded`: no file matches `/dangerouslySetInnerHTML|innerHTML|outerHTML|<iframe|srcDoc|\beval\(|new Function|<object|<embed/`.
    - `blocks import no IPC`: no file under `blocks/` (and not `PageRenderer.tsx` / `SectionFrame.tsx` / `svgDataUrl.ts`) has an import from `bindings`, `@tauri-apps/`, `lib/ipc`, or any module whose path contains `skillAsk` / `ask` stores (match `/from ["'][^"']*(bindings|@tauri-apps\/|lib\/ipc|skillAsk)/`).
    - `the only IPC is the screen's own`: the set of files under `src/screens/SkillPreviews/` importing `bindings` is exactly `["index.tsx", "queries.ts"]` (after Task 12; until then the test lists whatever Task 12 will create and fails, which is intended).
- [ ] **Step 2: run** `npm test -- tests/screens/SkillPreviews` → fails.
- [ ] **Step 3: implement.**
- [ ] **Step 4: run** → `PageRenderer` and the first two safety tests pass (the third waits for Task 12).
- [ ] **Step 5: commit** (`feat(v2): skill preview page renderer, with stand-ins labelled`).

## Task 12: the Skill previews screen and its refresh

**Files:**
- Create: `src/screens/SkillPreviews/queries.ts`, `src/screens/SkillPreviews/PageList.tsx`, `src/hooks/useSkillPreviewsSync.ts`
- Modify: `src/screens/SkillPreviews/index.tsx` (replace the Task 9 placeholder)
- Test: `tests/screens/SkillPreviews/index.test.tsx`, `tests/hooks/useSkillPreviewsSync.test.tsx`

**Interfaces:**
```ts
// queries.ts
export const skillPreviewKeys = { list: ["skill-previews"] as const, page: (id: string) => ["skill-previews", id] as const };
export function useSkillPreviewList(): UseQueryResult<SkillPageSummary[], string>;
export function useSkillPreview(id: string | null): UseQueryResult<SkillPageView, string>;
export function useRemoveSkillPreview(): UseMutationResult<void, string, string>;
// useSkillPreviewsSync.ts - events.skillPageChanged -> invalidate list and that page.
export function useSkillPreviewsSync(): void;
// PageList.tsx
export default function PageList(props: { pages: SkillPageSummary[]; selected: string | null; onSelect(id: string): void; onRemove(id: string): void }): JSX.Element;
```
Screen layout: left column `PageList` (title, skill, section count, problem in `text-warning`), right column `PageRenderer` for the selected page (first page selected by default; selection kept while the list refreshes if the id is still there). Above the page: a copyable line `/tcm:convert-skill <skill>` with "Copy command" (`IconCopy`). Remove: "Remove preview" (`IconRemove`) opens the existing `DeleteConfirm` worded "Remove this preview page? The skill and its workspace files stay." (not "permanent"-worded: it is a local preview). Empty state: "No preview pages yet. Ask an assistant: /tcm:convert-skill <skill name>" with the same Copy button. Errors from the commands show as their own sentence.

- [ ] **Step 1: failing tests** (`mockIPC` + `shouldMockEvents`, as `tests/screens/ApiTemplates/index.test.tsx` does):
  - lists two pages and renders the first; clicking the second calls `read_skill_preview` with its id and shows its title.
  - `SkillPageChanged` emitted (`emit("skill-page-changed", { id: "a" })`) refetches `list_skill_previews` (call count rises).
  - "Remove preview" → confirm → `remove_skill_preview` called with the id; cancel calls nothing.
  - empty list shows the empty-state sentence and "Copy command" copies `/tcm:convert-skill ` (mock `copyText`).
  - a command error (`list_skill_previews` rejects with `PREVIEWS_NEED_EXPERIMENTAL`'s text) shows that sentence.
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
- [ ] **Step 2:** update `docs/backlog.html`: "Skills Phase 4: preview pages - built on `feat/skills-experimental`, hand checks owed" with the list below.
- [ ] **Step 3: hand checks** (jsdom cannot see layout; record results in the review, do not tick without doing them): in `npm run tauri dev` with Experimental on, ask an assistant `/tcm:convert-skill phx-test-design` (or any installed / local-folder skill): the page appears under Tools → Skill previews without a reload; stand-in sections carry the pill; the diagram pans and zooms; Yes / No and review answers stay on screen and nothing appears in Settings → Logs as a command; Remove works; turning Experimental off hides the row, bounces an open Skill previews tab, and the assistant's `define_skill_page` is refused.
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
- Any write from a preview, any link from a preview's confirm to the real `ask_user` store, and re-running tools to draw a page.
- How To Use pages for Skill previews (only once it leaves Experimental, per the spec).
- A changelog entry: written with the version at release time by the release runbook (end-user wording).
