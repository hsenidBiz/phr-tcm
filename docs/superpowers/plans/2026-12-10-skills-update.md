# Skills update (phx-* v2) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task by task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Bring TCM's built-in Test Case Generation runtime up to the v2 phx-* skills.
- Setup is forgiving with page addresses and lets the person sort pages.
- Nested pages and the files a page links come down.
- A workspace can be local only.
- The workspace keeps its own module, feature and area names.
- Uploaded test cases carry the full title and RTM tags.
- The Rust mindkit port matches v2 byte for byte.
- The Generator screen shows all of it.

**Architecture:** The v2 `workspace.py` is the behaviour spec, and `test_workspace.py` is its acceptance list (R1). Each Python test that changed or was added gets a Rust port in a suite module.
- Setup stays read → plan (pure) → fetch → plan again → apply under `SETUP_LOCK`.
- A pure sorting step and a document-naming step are new; they run between the tree read and the plan.
- Linked files join the plan's fetch list.
- One new GET-only ADO read: the wiki repository item.
- All writes go through `fs_safe`/`atomic_write` inside the workspace.
- The mindkit port lives in `skills/draw/mindmap/` and is checked against goldens that v2 `mindkit.py` produced.
- The screen reads only through Tauri commands. Two new read-only commands serve the design's titles and tags and a workspace picture.

**Tech Stack:** Rust (tokio, reqwest via `ado/`, serde_json, regex, wiremock in tests), Tauri 2 + tauri-specta bindings, React 19 + TypeScript, vitest + Testing Library, Python 3.12 (`python -I`) only to regenerate goldens.

**Spec:** `docs/superpowers/specs/2026-12-10-skills-update-design.md` (rulings R1–R10 are binding).
- Skill copies (git-ignored): `.superpowers/skill-update/skill-v1/`, `.superpowers/skill-update/skill-v2/`.
- Diffs: `.superpowers/skill-update/diffs/*.diff`.
- Python: `C:/Users/Admin/AppData/Local/Programs/Python/Python312/python`.

---

## Global Constraints

- No new HTTP verb outside GET in `ado/` for this work. The only new ADO call is a GET of a wiki repository item.
- Errors name no URL. Transport errors go through `network_error` (`ado/transport.rs`), and the raw error goes to `applog`.
- Every disk write and removal goes through `fs_safe` inside the workspace. That means `join_no_links`/`write_inside`/`atomic_write*`, never `std::fs::write` on a joined path.
- Downloaded bytes are data and are never executed. Nothing downloaded is opened, run, unpacked or rendered as HTML. Pictures reach the webview only as `data:` URLs through the new picture command.
- Run one build or test command at a time, and never set `CARGO_TARGET_DIR` or `--target-dir`.
- Never hand-edit `src/bindings.ts`; regenerate it with `cd src-tauri && cargo test --test bindings`. Only one task at a time may change the bindings (tasks marked **Bindings: yes** run in order: Task 2, then Task 11).
- Rust tests go only in `src-tauri/tests/suite/`, with a `mod` line in `suite/main.rs`. No `#[cfg(test)]` in `src/`.
- Commits use a bash heredoc, `git commit -F - <<'EOF' … EOF`, and end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Confirm with `git log -1`.
- Never stage `.superpowers/` or `.test-cases/`. Stage files by name, never `git add -A`.
- Experimental gating is unchanged: every new tool, route and command sits behind the same Experimental check as its siblings.
- User-facing sentences that the Python prints are copied verbatim (quoted in each task). An existing TCM sentence that a TCM test already pins is kept unless a ruling below says otherwise.

## Rulings this plan makes

- Ruling: the `%2D`→`-` fix on a URL's `pagePath` goes in `ado/wiki_read.rs::resolve_feature_page` only, not in the shared `endpoints.rs::parse_wiki_url` — why: `parse_wiki_url` also serves `get_wiki_page` and search hits, whose callers already pass real paths — cost if wrong: a page whose real name contains `%2D` literally is misread elsewhere (rare, and easy to move later).
- Ruling: a page that is not found keeps TCM's `NO_PAGE` sentence when only one form was tried. When the as-given path and the from-link path are both missing, the sentence is v2's `No wiki page at X or at Y` — why: the TCM tests pin `NO_PAGE`, and the two-path sentence only arises with the new fallback — cost if wrong: one wording change in two tests.
- Ruling: `publish.rs`'s feature-page check moves from by-id (`wiki_page_path_by_id(reg.wiki.feature_id)`) to by-path (`wiki_page_versioned(feature_path)` exists) — why: a feature id taken from `Feature <number>` in the path (v2 `feature_number`) is not a page id, so the by-id check would refuse every such workspace — cost if wrong: a feature page renamed in the wiki is caught by "page not found" instead of "moved", with the same outcome (publish stops).
- Ruling: TCM's `safe_name` (100-char cap, device names, `-page` suffix) stays the one file-name rule for documents and linked files. v2's `" - "` chaining and `" (n)"` counters replace TCM's `-n` collision suffix — why: TCM's safe_name is stricter than Python's and already tested, while the naming scheme is behaviour the Python tests assert — cost if wrong: a few file names differ from Python on device-name pages only.
- Ruling: name collisions (documents within a folder, linked files within `attachments/`) are compared lowercase — why: Windows file names are case-insensitive — cost if wrong: two links differing only by case get "(another linked file has the same name)" where Linux Python would keep both.
- Ruling: `linked_file`'s `posixpath.normpath` port collapses a leading `//` to `/`, so the result is always one rooted or relative form. A result that is absolute after normpath (starts with `/`) is a repository path. A result that still starts with `..` is dropped as missed — why: Python keeps `//`, but nothing valid on the wiki starts with it, and `..` above the repository root cannot be fetched — cost if wrong: an odd `//x.png` link is fetched as `/x.png`.
- Ruling: an attachment name that `safe_name` cannot turn into a file name gives a note ("not one Test Case Manager saves", the existing sentence) and the link stays as it was; it is never an error — why: one odd link must not stop a setup — cost if wrong: none beyond a missing picture with a note.
- Ruling: the attachments folder is fixed: `<workspace>/<kind>/attachments/<safe name>`. `input_parts` accepts exactly 2 parts (`<kind>/<file>.md`) or exactly 3 (`<kind>/attachments/<file>`), and nothing else is removed — why: R4, plus the existing "recorded file outside the input folders is never touched" guarantee — cost if wrong: a stale file is left on disk (safe direction).
- Ruling: `ai_tools.rs::atomic_write_with` becomes generic over the content (`C: ?Sized`, with the writer taking `&C`). New `atomic_write_bytes(path, &[u8])` sits beside `atomic_write(path, &str)`, and setup's `write_inside` gets a bytes twin — why: one atomic-write implementation for text and binary — cost if wrong: a compile error at call sites, caught at once.
- Ruling: the `LOCAL_ONLY`, `NO REQUIREMENT`, `names` and sorting sentences are copied verbatim from v2, including "Run setup --upload". The slash command's argument is the same flag — why: the assistant reads the Python sentence in SKILL.md — cost if wrong: wording only.
- Ruling: `no_upload` and `upload` together is a 400 whose message contains `not allowed with` (argparse's words): `argument --upload: not allowed with argument --no-upload` — why: ported test parity — cost if wrong: wording only.
- Ruling: TCM's `skill_upload` has no dry run (it fills the queue), so v2's dry-run `common_tags` and `notes` are added to `skill_upload`'s answer JSON. `SkillUploadView.notes` gains the module/test-design mismatch note — why: R8, and the same place the assistant already reads — cost if wrong: an extra key the assistant ignores.
- Ruling: SAME_TITLES and the same-title adoption on the PBI compare the full title (`_title`, `"Feature | Area | Title"`), lowercased — why: v2 adopts by `_title.lower()`, and the queue entry's title is the full title — cost if wrong: two cases with the same short title under different areas are wrongly called duplicates (the old behaviour).
- Ruling: the screen's design titles and tags come from one new Rust read, `skill_design_cases`, which runs the same `upload_map` code as `skill_upload`. The webview never rebuilds titles or tags — why: R7/R8 parity has one source — cost if wrong: none; the alternative is a TS copy that drifts.
- Ruling: pictures reach the screen through `skill_workspace_picture`, limited to `requirement|solution/attachments/<file>` with extension png/jpg/jpeg/gif/webp/bmp/svg, capped at `MAX_PICTURE_BYTES = 10 * 1024 * 1024`, and returned as `{ mime, data }` (base64). `MarkdownView` swaps a matching relative `src` for a `data:` URL after DOMPurify has run — why: CSP allows `data:` and `blob:`, but DOMPurify drops `blob:`, and an SVG as an `<img>` never runs script — cost if wrong: a picture shows a broken image, never a script.
- Ruling: the ADO ` =WxH` size suffix inside an image link (`![a](x.png =400x)`) is stripped before the markdown renders — why: marked would otherwise read the whole thing as the URL — cost if wrong: that one picture does not show.
- Ruling: in a local-only workspace, the Send to queue tab shows the local-only sentence instead of the button. The stage table's done text is v2's `"nothing: " + LOCAL_ONLY` — why: R7 says no publish or upload — cost if wrong: one hidden button.
- Ruling: `test_design` stays `version: 1` (R5). A file without `module` deserializes (`Option`), and the draw in pages mode reports mindkit's "module is missing" error — why: R5 — cost if wrong: an old design file stops loading.
- Ruling: R10 (`scripts/__pycache__/workspace.cpython-314.pyc` in the zip) is a note for the owner in the final report and the how-to doc, not a code change. The fixtures never copy `__pycache__` — why: TCM does not publish to phr-foundry — cost if wrong: none.

## Review Focus

The five likely failures. Each is pinned by a named test in its owning task.

1. **Two nested pages flattening to the same file name.** Example: `Requirement/User Story 4/UACs` and a top-level `Requirement - User Story 4 - UACs`. Pinned by Task 5's `skill_setup_sorting::two_nested_pages_with_one_flat_name_get_the_top_prefix_then_a_counter` and the port of `test_setup_downloads_nested_pages_into_the_one_folder`.
2. **A link target with `..` escaping `attachments/` or the workspace.** Pinned by Task 6's `skill_setup_links::a_link_that_climbs_out_is_never_fetched_or_written` (targets `../../x.png`, `/../x.png`, `a/../../../x.png`, `..%2F..%2Fx.png`, a backslash form, a drive form). It asserts that nothing exists outside `<kind>/attachments/` and that `wiki_file_bytes` refuses a `..` path (Task 1's `ado_wiki_read::a_repository_path_with_dot_dot_is_refused_before_any_request`).
3. **A re-setup after a page is re-sorted leaving stages stale.** Pinned by Task 5's port of `test_moving_a_page_to_the_other_folder_marks_what_is_written_as_stale` (the analysis is marked stale and the old file is removed with "is no longer needed and was removed").
4. **A registry from before the update lacking `local_only`, `sorting`, `feature` or `area`.** Pinned by Task 2's `skill_workspace_registry::a_registry_from_before_the_update_loads_with_defaults` (a v1 JSON with none of the four, and no `attachments` on an input, loads, saves back with them in Python key order, and reports `next` unchanged).
5. **A page path with `%2D`.** Pinned by Task 4's ports of `test_setup_takes_the_url_the_browser_shows_for_a_page_with_a_dash` (URL `pagePath` with `%252D` / `%2D`) and `test_setup_takes_a_path_copied_from_a_wiki_link` (`/Feature-135592/Doc%2DUpload` falls back to `/Feature 135592/Doc-Upload`), plus Task 6's `a_link_with_a_percent_2d_name_is_fetched_by_its_real_name` (`linked_file`'s `%2D`→`%252D` before unquote).

## Facts verified in TCM code (before planning)

- Registry and stages:
  - `skills/workspace/registry.rs`: `Registry { version, wiki: WikiBlock, sources, module, inputs: Vec<Input>, stages, ledger }`, with no `deny_unknown_fields`. `Input { kind, page, file, version }`. `WikiBlock.feature_id: i64`.
  - `blocked()` returns a `BTreeMap`, `next_step() -> Option<&'static str>`, and `status()` returns JSON.
- Setup:
  - `skills/workspace/setup.rs`: `Snapshot { feature, tree, inputs: Vec<(String, VersionedPage, usize)>, stage_pages }`. It holds the `NO_REQUIREMENT` const, the `PICTURE` regex and TCM's `safe_name`.
  - Collisions there use a `-n` suffix. `input_parts` takes 2 parts.
  - `plan_setup`/`apply_setup` use `snap.feature.id.unwrap_or(reg.wiki.feature_id)`.
  - `setup_read.rs`: `read_snapshot` returns `NO_PAGE` when `feature.id` is None and finds requirement/solution by top-level name. `SetupBody { wiki_page, wiki, prefer, feature }`.
  - The 409 `CHANGED_WHILE_RUNNING` comes from comparing `again.fetch != plan.fetch`.
- ADO and links:
  - `ado/wiki_read.rs` (227 lines): `TreeNode { path, id, sub_pages }` (no `gitItemPath`), plus `wiki_page_versioned`, `wiki_tree`, `wiki_attachment_bytes` and `resolve_feature_page`.
  - `wiki_attachment_bytes` reads `repositoryId` and calls `get_bytes_capped` with `MAX_ATTACHMENT_BYTES` (20 MB).
  - `skills/workspace/links.rs`: `page_link(path)` already matches Python (`-`→`%2D`, space→`-`, safe `%-._~`), and private `quote`/`unquote` exist there.
- Publish, upload and the view:
  - `publish.rs:244` verifies the feature page by id. `publish_plan.rs::prepare` uses `blocked()`.
  - `upload_map.rs`: `case_tags(case, pbi: i32, slug: Option<&str>, module: &str)` and `entry_for(spec, case, pbi, module)`, whose title is the case's own title.
  - `upload.rs`: SAME_TITLES and `same_title_on_pbi` compare short titles. It has no dry run.
  - `view.rs`: `SkillWorkspaceView` (fields listed in Task 2), `SkillUploadView.notes`, and `file_in` (text, capped at 4 MB).
  - `commands/skill_workspace.rs`: 4 commands. The test `every_workspace_command_starts_with_the_experimental_check` counts them.
- Drawing:
  - `skills/draw/mindmap/`: `validate.rs`/`pages.rs` use `TAGS` of 2 and `by_tag: [Vec; 2]`. `layout.rs`: `LEAF_W = 470`, width `(leaf_x + LEAF_W + 30).max(1340)`.
  - `skills/draw/pyfmt.rs` has `py_round`, `clen` and `chip_w`, and `palette.rs` has `GREY = "#5B6570"` (same as mindkit).
- Tool wiring and drift:
  - `skill_sources` wiring touches:
    - `skills/workspace/sources.rs`, `mcp/skill_tools.rs`, `mcp/dispatch.rs:602`;
    - `ai_bridge/mod.rs:1288`, `ai_bridge/skill_routes.rs:218-226`;
    - `ai_tools.rs:347` (EXPERIMENTAL_TOOLS), `:1954` (CLAUDE_SKILL_RULES), `:1966` (CURSOR_SKILL_ENTRIES);
    - `skills/tcm_map.rs`, and `src/lib/mcpTools.ts:426` and `:558`.
  - `smells_like_a_write` does not trip on `/skills/names`.
  - `skills/drift.rs` SHORT regex catches `` `ado.py wiki-page `` and `` `workspace.py names ``, the only two new script calls in v2's SKILL.md. `example_ok` runs `mindmap::check(spec, true)`.
- Fixtures and frontend:
  - `tests/fixtures/skills/test-cases-example.json` is byte-identical to v1's `example.json`. Running v2 `mindkit.py` on v2 `example.json` gives a 1883×542 SVG, "2 not to be automated", and no warnings.
  - The mindmap-warnings, pages-warnings and pages-deviations fixtures ERROR under v2: TC01/06/07/09/90/91 have no "To Be Automated" tag and no reason, and module/feature are missing.
  - Frontend: `MarkdownView.tsx` sanitizes with DOMPurify, and CSP `img-src` allows `'self' data: blob:`. `model.ts` has `commandLine`, `stripLocalImages`, `readDesign` and `toCaseRow` (`tags: ""`). `SendToQueue.tsx` calls `commands.skillUpload`.

---

## Task order and dependencies

| # | Task | Bindings | Depends on |
|---|------|----------|------------|
| 1 | ADO repository-item read + byte writes | no | — |
| 2 | Registry fields, stage rules, status names | **yes** | — |
| 3 | `skill_names` tool through every layer | no | 2 |
| 4 | Setup address forgiveness + feature number + publish by path | no | 2 |
| 5 | Setup sorting and nested documents | no | 2, 4 |
| 6 | Linked files: download, rewrite, remove | no | 1, 5 |
| 7 | Local only: setup toggle, publish/upload refusal | no | 2, 5 |
| 8 | mindkit v2 port + fixtures + goldens | no | — |
| 9 | Upload titles, RTM tags, common tags, notes | no | 2, 8 |
| 10 | Drift map, slash hint, Ready | no | 3, 8 |
| 11 | Read commands for the screen | **yes** | 2 (bindings), 6, 9 |
| 12 | Generator screen | no (consumes) | 11 |
| 13 | How-to doc + backlog | no | 1–12 |

Rust tasks run one at a time, because the shared target folder and the machine allow only one cargo command at a time. Task 8 has no Rust dependency on 1–7 and may be done first if a builder is free. Task 12 may run in a worktree once Task 11 has merged its bindings.

Verification after every Rust task: `cd src-tauri && cargo test --test suite <module>::`, then the whole suite `cd src-tauri && cargo test --tests` at the end of the task. Run them one after the other, never two at once.

---

### Task 1: ADO repository-item read and byte writes

**Files:**
- Modify: `src-tauri/src/ado/wiki_read.rs` (new fn; `TreeNode` field; `wiki_attachment_bytes` delegates)
- Modify: `src-tauri/src/ai_tools.rs` (`atomic_write_with` generic; `atomic_write_bytes`)
- Test: `src-tauri/tests/suite/ado_wiki_read.rs` (extend)

**Interfaces:**
- Consumes: `AdoClient::get_bytes_capped`, `MAX_ATTACHMENT_BYTES`, `WikiRef`, `network_error`.
- Produces:
  - `AdoClient::wiki_file_bytes(&self, w: &WikiRef, path: &str) -> Result<Vec<u8>, AdoError>`: a GET of `…/_apis/git/repositories/{repositoryId}/items?path=<path>&download=true` (ado.py `wiki_file`). A 404 maps to `AdoError::NotFound`, and setup reads that as "the wiki does not hold it" (R3).
  - `TreeNode.git_item_path: Option<String>` (serde `gitItemPath`, default None).
  - `pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> io::Result<()>`.

- [ ] **Step 1: Failing tests** in `ado_wiki_read.rs` (wiremock, `AdoClient::with_base_url("t".into(), s.uri())`):
  - `a_repository_file_is_read_by_its_path_with_a_get` covers several things:
    - it asserts method GET and the query `path=/Docs/rules.pdf` and `download=true`;
    - the bytes come back unchanged, including a non-UTF-8 body;
    - `wiki_attachment_bytes("F1-a-v1.svg")` still requests `path=/.attachments/F1-a-v1.svg`.
  - `a_missing_repository_file_is_not_found`: a 404 gives `AdoError::NotFound`.
  - `a_repository_path_with_dot_dot_is_refused_before_any_request` checks `../x`, `/a/../b`, `/a\\b`, `a.png` (not rooted) and a control character. The mock asserts zero requests (`.expect(0)`), and the error names no URL.
  - `a_repository_file_over_the_cap_is_refused`: reuses the attachment cap behaviour.
  - `the_tree_keeps_each_pages_git_item_path`: the `wiki_tree` JSON with `gitItemPath: "/Feature-1/Doc%2DUpload.md"` populates the field, and an entry without it is None.
- [ ] **Step 2: Run** `cd src-tauri && cargo test --test suite ado_wiki_read::`. Expect compile failures (the fn and field are missing).
- [ ] **Step 3: Implement.**
  - Path validation (decision): the path must start with `/`, have no `\`, no control character, and no segment equal to `..` or `.`. Anything else is `AdoError::Invalid`, with the sentence "That file path is not one Test Case Manager reads."
  - The path is passed as a query value through the client's existing query encoding, never by string concatenation.
  - The repository id lookup is the one `wiki_attachment_bytes` already does, moved into a private helper both use.
  - Make `atomic_write_with` generic. The existing `atomic_write` calls it with `str`, and `atomic_write_bytes` with `[u8]`.
  - Run the ado.rs source scan to confirm that no `.delete(`/`put(` is added.
- [ ] **Step 4: Run** `cargo test --test suite ado_wiki_read::`, then `cargo test --test suite ado::` (the verb scans), then `cargo test --test suite ado_network::`.
- [ ] **Step 5: Commit**
  ```bash
  git add src-tauri/src/ado/wiki_read.rs src-tauri/src/ai_tools.rs src-tauri/tests/suite/ado_wiki_read.rs
  git commit -F - <<'EOF'
  feat(v2): read a wiki repository file by path, GET only

  Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
  EOF
  ```

---

### Task 2: Registry fields, stage rules and status names (Bindings: yes)

**Files:**
- Modify: `src-tauri/src/skills/workspace/registry.rs`
- Modify: `src-tauri/src/skills/workspace/view.rs` (`SkillWorkspaceView`, `status_in`)
- Regenerate: `src/bindings.ts`
- Test: `src-tauri/tests/suite/skill_workspace_registry.rs` (extend)

**Interfaces:**
- Produces, on `Registry` (serde defaults so old files load; the key order on save follows `new_registry`: `version, wiki, local_only, sorting, sources, module, feature, area, inputs, stages`, then TCM's `ledger`):
  - `local_only: bool` (default false);
  - `sorting: BTreeMap<String, String>` (rel page path → `"requirement"|"solution"|"none"`; default empty);
  - `feature: Option<String>`, `area: Option<String>`.
- `Input.attachments: Vec<String>` (default empty, serde key `attachments`).
- `pub const LOCAL_ONLY: &str = "the workspace is local only. Run setup --upload to turn uploads on";`
- `pub fn has_requirement(reg: &Registry) -> bool`.
- `blocked()` / `next_step()` / `status()` follow v2 `can_run` / `next_step` / `status`:
  - with no requirement input: analysis gets `"no requirement document yet: run setup"`, and next is `"setup"`;
  - when local_only:
    - design is blocked with `"the test analysis is not written yet: run analysis first"` only while analysis is pending;
    - upload is blocked with `LOCAL_ONLY`, and no other rule is applied (early return);
    - next is the first pending of analysis or design, else None;
  - status JSON gains `"local_only"` and `"names": {"module", "feature", "area"}`; the done text is `"nothing: " + (LOCAL_ONLY if local else "every stage is published")`.
- `SkillWorkspaceView` gains `local_only: bool`, and `names: SkillNamesView { module: Option<String>, feature: Option<String>, area: Option<String> }` (the existing `module` field stays for the current screen and is filled from the same value).

- [ ] **Step 1: Failing tests**, porting the registry parts of:
  - `test_no_requirement_page_stops_and_no_solution_page_is_requirement_only` (the `next == "setup"` and blocked-analysis parts only; the setup half is in Task 5);
  - `test_a_local_only_workspace_uploads_nothing_until_uploads_are_turned_on` (the blocked/next/status parts: upload blocked with `LOCAL_ONLY` and the done text);
  - `test_the_names_given_at_setup_are_kept_and_the_module_is_not_asked_again` (the `status()["names"]` shape).
  - New: `a_registry_from_before_the_update_loads_with_defaults` (Review Focus 4). The v1 JSON fixture string has no `local_only`/`sorting`/`feature`/`area` and no input `attachments`. The test asserts that the file loads, saves back with all keys in the order above, and leaves `next_step` unchanged.
  - New: `the_view_carries_local_only_and_the_names`, through `status_in`.
- [ ] **Step 2: Run** `cd src-tauri && cargo test --test suite skill_workspace_registry::`. Expect failures.
- [ ] **Step 3: Implement** the fields with `#[serde(default)]`. Struct field order sets the save order, so declare the fields in the Python order. Port the rule order exactly (the requirement check first, then the local_only early return, then the existing rules).
- [ ] **Step 4: Regenerate bindings and run.**
  - `cd src-tauri && cargo test --test bindings` (it writes `src/bindings.ts`).
  - Then `cargo test --test suite skill_workspace_registry::`.
  - Then, from the root, `npx tsc --noEmit` and `npm test -- tests/screens/TestCaseGenerator` (the screen's fixtures may need the two new fields added. Add them to the test fixtures only).
- [ ] **Step 5: Commit** `registry.rs`, `view.rs`, `src/bindings.ts`, the test, and any touched screen test fixture. Message: `feat(v2): keep local only, sorting and the names in the skill workspace`, plus the trailer.

---

### Task 3: `skill_names` tool through every layer

**Files:**
- Create: `src-tauri/src/skills/workspace/names.rs` (one job: read or set the names)
- Modify:
  - `skills/workspace/mod.rs` (mod line);
  - `ai_bridge/skill_routes.rs` (`skills_names`, `skills_names_in`) and `ai_bridge/mod.rs` (route `("POST","/skills/names")`);
  - `mcp/skill_tools.rs` (entry), `mcp/dispatch.rs` (arm `"skill_names" => call("POST", "/skills/names", …)`);
  - `ai_tools.rs` (EXPERIMENTAL_TOOLS, CLAUDE_SKILL_RULES, CURSOR_SKILL_ENTRIES), `skills/tcm_map.rs` (KNOWN_TOOLS);
  - `src/lib/mcpTools.ts` (entry + EXPERIMENTAL_TOOLS mirror).
- Test: create `src-tauri/tests/suite/skill_names.rs` (+ `mod skill_names;` in `suite/main.rs`), and extend `skill_gating.rs`, `skill_routes.rs`, `skill_tools.rs`, `skill_tcm_map.rs`, `skill_text.rs`, `skills_commands.rs`, `tests/lib/mcpTools.test.ts`.

**Interfaces:**
- Produces: `pub fn skill_names_in(work_root: &Path, body: &serde_json::Value) -> Result<serde_json::Value, (u16, String)>`. The body is `{ "feature": "<folder>", "module"?: str, "feature_name"?: str, "area"?: str }`.
  - The registry field is `feature`; the body uses `feature_name` because `feature` already names the workspace folder in every skill route. The MCP schema describes it as "the Feature these test cases belong to".
  - A given value is stripped, and empty means clear (None).
  - The answer is `{"module", "feature", "area"}` (verbatim keys from `cmd_names`).
  - It runs under `SETUP_LOCK`, saves, and fires `events::workspace_changed`.
  - Each change appends a ledger line `names: <field> <value or cleared>`.
- MCP tool `skill_names`: description "Read or set the Module, Feature and Area names the workspace keeps. An empty value clears one. Give none to read them."

- [ ] **Step 1: Failing tests.**
  - `skill_names.rs` ports the names half of `test_the_names_given_at_setup_are_kept_and_the_module_is_not_asked_again`: set all three, read them back, clear `area` with `""`, and check that an unknown workspace is a 404 with the existing sentence.
  - Then extend the list tests in the files above (the route list in `skill_gating.rs:215`, the tool count/names in `skill_tools.rs:64/88`, and the text rules in `skill_text.rs:39/136`) so they expect `skill_names` / `/skills/names`.
- [ ] **Step 2: Run** `cargo test --test suite skill_names::`, then each extended module, one at a time.
- [ ] **Step 3: Implement** by mirroring the `skill_sources` wiring exactly (the same gating, the same error mapping).
- [ ] **Step 4: Run** the modules again, then `npm test -- tests/lib/mcpTools.test.ts`.
- [ ] **Step 5: Commit**. Message: `feat(v2): skill_names reads and sets the workspace's names`.

---

### Task 4: Setup address forgiveness, feature number, publish by path

**Files:**
- Modify: `src-tauri/src/ado/wiki_read.rs` (`resolve_feature_page`), `src-tauri/src/skills/workspace/setup_read.rs`, `src-tauri/src/skills/workspace/setup.rs` (feature id), `src-tauri/src/skills/workspace/publish.rs` (by-path check)
- Test: create `src-tauri/tests/suite/skill_setup_address.rs` (+ mod line)

**Interfaces:**
- `resolve_feature_page`: a URL `pagePath` gets `%2[dD]`→`-` after its one decode (v2: `re.sub(r"%2[dD]","-", q["pagePath"][0])`).
- `setup_read.rs`:
  - `fn from_link(path: &str) -> String`: per segment, `-`→space, then `%2[dD]`→`-`.
  - Try the path as given; if it is missing, try `from_link(path)` when that differs; if both are missing: `No wiki page at {given} or at {from_link}`.
  - `pub fn feature_number(path: &str) -> Option<i64>`: regex `(?i)Feature[ -]+(\d+)\b`, segments searched from the last.
  - When the feature page's `id` is None, use `feature_number`. If that is None too, the error is verbatim: `The page {path} has no ID in Azure DevOps and its path names no 'Feature <number>' page, so its attachments cannot be named. Give a page under a 'Feature <number>' page`.
  - On a re-setup of an existing workspace, `reg.wiki.feature_id` is kept (v2: `wiki["feature_id"] = reg["wiki"]["feature_id"]`).
- `publish.rs`: the feature check uses the page path (Ruling 3).

- [ ] **Step 1: Failing tests**, porting:
  - `test_setup_takes_the_url_the_browser_shows_for_a_page_with_a_dash`: a mock URL with `pagePath=%2FFeature%20135592%2FDoc%252DUpload` resolves to `/Feature 135592/Doc-Upload`.
  - `test_setup_takes_a_path_copied_from_a_wiki_link`: given `/Feature-135592/Doc%2DUpload`, the first GET is a 404 and the second is `/Feature 135592/Doc-Upload`.
  - `test_a_page_with_no_id_takes_the_feature_number_from_its_path`: no `id` on the feature page; a stage attachment is named `F135592-journeys-v1.svg`.
  - `test_a_missing_page_and_a_page_with_no_id_and_no_feature_number_say_so`: both sentences above, verbatim.
  - `test_the_feature_id_stays_when_the_wiki_gives_the_page_an_id_later`.
  - New: `publish_checks_the_feature_page_by_path`: a workspace whose `feature_id` came from the path publishes its dry run with no `pages/{id}` request (wiremock `.expect(0)` on the by-id route).
- [ ] **Step 2: Run** `cargo test --test suite skill_setup_address::`. Expect failures.
- [ ] **Step 3: Implement.**
  - `read_snapshot` no longer returns `NO_PAGE` for a missing id when `feature_number` gives one.
  - `plan_setup`/`apply_setup` keep `snap.feature.id.unwrap_or(reg.wiki.feature_id)`. The read sets `reg.wiki.feature_id` from the id, then from `feature_number`, and it is kept on re-setup.
- [ ] **Step 4: Run** the module, then `skill_setup::` and `skill_publish::` (the existing tests still pass, so the `NO_PAGE` sentence is unchanged where one form was tried).
- [ ] **Step 5: Commit**. Message: `feat(v2): setup takes wiki links and page paths with dashes, and a feature number for a page with no id`.

---

### Task 5: Setup sorting and nested documents

**Files:**
- Create: `src-tauri/src/skills/workspace/sorting.rs`. Its one job is the pure tree → roots → documents step (`rel_path`, `own_page`, `pages_under`, `sort_choices`, `sort_pages`, `documents`, `opening`).
- Modify: `setup.rs` (plan/apply take documents, the removals, the new output keys), `setup_read.rs` (read every document page and the opening texts; `SetupBody` gains `requirement`, `solution`, `leave_out: Vec<String>`), `mcp/skill_tools.rs` (the `skill_setup` schema)
- Test: create `src-tauri/tests/suite/skill_setup_sorting.rs` (+ mod line). Update the old-collision expectations in `skill_setup.rs`; `document_names_are_safe_file_names` stays.

**Interfaces (names verbatim from workspace.py):**
- `rel_path(feature_path, page) -> String`: the path under the feature page, and `"."` for the page itself.
- `own_page(path) -> bool`: the leaf equals `Test Analysis` or `Test Design`, case-insensitive.
- `pages_under(node) -> Vec<&TreeNode>`: depth first, skipping own pages.
- `sort_choices(reg, tree, requirement, solution, leave_out) -> Result<Vec<String>, String>`:
  - `known` is pages_under keyed lowercase, plus `"."`. A full path is turned into its rel path.
  - Errors, verbatim:
    - `No page {p} under the feature page to sort. Its sub-pages are: {list}`;
    - `The page {p} was given two places: give it one`.
  - Kind `"none"` means left out. Choices are saved into `reg.sorting`, and each change returns the ledger line `setup: sorted {page} left out|as {kind}`.
- `sort_pages(reg, tree) -> (roots, unsorted)`:
  - A saved choice decides first, at any depth. Otherwise a top-level page whose name starts with a kind sorts by name. Any other top-level page is unsorted.
  - A `"."` choice root is appended last. With no top-level pages, the tree itself waits in unsorted.
  - A root is `{ node, page, kind, by: "choice"|"name" }`.
- `documents(roots_of_kind, taken) -> Vec<(page, file)>`:
  - Names chain with `" - "` for nested pages.
  - On a clash (lowercase, per folder), a non-root gets the `"{top} - {name}"` prefix, then `" ({n})"`.
  - Kids with their own choice, and own pages, are skipped.
  - Every name passes TCM `safe_name` (Ruling 4).
- `opening(page_and_under, texts) -> {"read_from": rel|null, "starts_with": text[..600]}`: the first 4 of [page]+under, then the first non-empty stripped text. `OPENING = 600` counts characters, not bytes.
- Setup output gains:
  - `"sorted": [{"page","folder": kind or "left out","by"}]`;
  - `"unsorted": [{"page","pages","read_from","starts_with"}]`, with no `pages` key for the tree itself.
- Notes, verbatim:
  - `{file} is no longer needed and was removed` (sorted over `input_files(old) - input_files(new)`);
  - `{n} page(s) under the feature page are not sorted yet`;
  - `{page} has no text and was left out` (only for a page with no kids).
- New error, verbatim: `No page under the feature page was taken as a requirement`. It applies when nothing is unsorted and there is no requirement root. With unsorted pages and no requirement, setup succeeds, and `next` stays `"setup"`.
- `skill_setup` body: `requirement: [str]`, `solution: [str]`, `leave_out: [str]` (page paths, full or relative).
- Before/now comparison tuples include the kind, so a page moved between folders marks the stage stale.

- [ ] **Step 1: Failing tests**, porting:
  - `test_no_requirement_page_stops_and_no_solution_page_is_requirement_only`: the tree has only `Overview`, so unsorted is `"."`, next is `"setup"`, and no requirement exists. A tree with Requirement only gives `requirement_only` true.
  - `test_setup_downloads_nested_pages_into_the_one_folder`, which expects `requirement/Requirement - User Story 4 - UACs.md`.
  - `test_a_page_no_name_sorts_waits_and_its_place_is_kept`: `Glossary` waits with `read_from`/`starts_with`; it is sorted with `requirement=["Glossary"]`; the choice is kept on the next setup with no args.
  - `test_moving_a_page_to_the_other_folder_marks_what_is_written_as_stale` (Review Focus 3).
  - New: `two_nested_pages_with_one_flat_name_get_the_top_prefix_then_a_counter` (Review Focus 1). `Requirement/User Story 4/UACs`, plus a top-level `Requirement - User Story 4 - UACs` whose name sorts it as requirement, plus a third clash. The test asserts three distinct files that differ in more than case, and that each file holds its own page's text.
  - New: `a_sort_choice_for_an_unknown_page_lists_the_sub_pages` and `a_page_given_two_places_is_refused`.
  - New: `the_opening_counts_characters_not_bytes`: a 700-character Sinhala/emoji page is cut at 600 characters with no panic.
- [ ] **Step 2: Run** `cargo test --test suite skill_setup_sorting::`. Expect failures.
- [ ] **Step 3: Implement.**
  - Snapshot restructure: the read builds `tree` and loads the registry, then calls `sort_choices` (if given) and `sort_pages`/`documents` (pure), then reads only the chosen document pages and the opening candidates.
  - `Snapshot.inputs` becomes the documents with kind and file.
  - The second plan (CHANGED_WHILE_RUNNING) compares the same lists.
- [ ] **Step 4: Run** `skill_setup_sorting::`, `skill_setup::`, `skill_setup_address::`, then `skill_routes::` and `skill_tools::` (the schema).
- [ ] **Step 5: Commit**. Message: `feat(v2): setup sorts pages, takes nested pages and says which pages wait`.

---

### Task 6: Linked files: download, rewrite, remove

**Files:**
- Create: `src-tauri/src/skills/workspace/linked.rs`. Its one job is `linked_file` and finding links in a page text, plus the rewrite.
- Modify: `setup.rs` (the fetch list gains linked files; apply writes bytes via the `write_inside` bytes twin; `input_parts` takes 3 parts; `Input.attachments`), `setup_read.rs` (fetch via `wiki_file_bytes`; `page_file`)
- Test: create `src-tauri/tests/suite/skill_setup_links.rs` (+ mod line)

**Interfaces (verbatim from workspace.py):**
- `INPUT_FILES = "attachments"`.
- `LINKED = (!?\[[^\]]*\]\(\s*|<img\b[^>]*?\bsrc=["'])([^)\s"'>]+)`.
- `FILE_TYPE = \.[A-Za-z][A-Za-z0-9]{1,5}$`.
- `linked_file(target, picture: bool, page_file) -> Option<String>`:
  - strip from the first `?` or `#`;
  - None if empty, if it matches `(?i)^[a-z][a-z0-9+.-]*:`, or if it ends `.md`;
  - a non-picture needs FILE_TYPE;
  - then `unquote(target.replace(%2[dD] → %252D))`;
  - the base is `""` when the target starts with `/`, else `dirname(page_file) + "/"`;
  - then normpath (Ruling 6).
- `page_file = node.git_item_path or page_link(path) + ".md"`.
- Download:
  - The name is `safe_name(basename)`.
  - A lowercase name collision is missed: `{x} (another linked file has the same name)`.
  - A `/.attachments/` file already on disk is not fetched again; repository files are fetched every setup.
  - A 404 gives missed `unquote(target)`, and the link is left unchanged; any other error aborts the setup.
  - The link is rewritten to `"attachments/" + quote(name)`.
  - `Input.attachments` holds the sorted `{kind}/attachments/{name}`.
- Notes, verbatim:
  - `{x} is linked in {file}, but the wiki does not hold it. It was not downloaded`;
  - `{n} picture(s) in {file} are kept outside the wiki and were not downloaded` (counted over the `![..](http(s)://` links in the rewritten text).
- Setup output gains `"attachments"` (every saved linked file).
- A linked file that is no longer linked is removed with the Task 5 removal note.

- [ ] **Step 1: Failing tests**, porting:
  - `test_setup_downloads_the_pictures_and_files_a_document_links`: `![Screen](attachments/screen%201.png =400x)`, a `/.attachments/` picture, `rules.pdf` linked then unlinked (removed with its note), and an external `https://` picture counted in the note.
  - `test_setup_downloads_files_linked_by_a_path_in_the_wiki_repository`: a relative link resolved against `gitItemPath`.
  - New: `a_link_that_climbs_out_is_never_fetched_or_written` (Review Focus 2). The targets are listed in Review Focus. Wiremock `.expect(0)` on every repository-item request for them; the test asserts that the workspace's parent holds only the workspace and that `requirement/attachments/` holds only legitimate files.
  - New: `a_link_with_a_percent_2d_name_is_fetched_by_its_real_name` (Review Focus 5): a `My%2DFile.png` link requests `path=/…/My%2DFile.png`, not `My-File.png`.
  - New: `two_links_with_one_name_keep_the_first_and_note_the_second` (case-insensitive).
  - New: `a_linked_file_that_comes_back_different_mid_setup_is_changed_while_running`: the fetch list differs on the second plan, which gives a 409.
  - New: `downloaded_bytes_are_written_unchanged`: a PNG header plus invalid UTF-8 survives byte for byte.
- [ ] **Step 2: Run** `cargo test --test suite skill_setup_links::`. Expect failures.
- [ ] **Step 3: Implement.**
  - The linked fetch joins `plan.fetch` as `(local path, LinkSource::Attachment(name) | LinkSource::Repo(path))`; the existing stage-attachment fetch keeps its shape.
  - Every write goes through `join_no_links` + `atomic_write_bytes` under `<kind>/attachments`.
  - The `attachments` folder name passes `plain_folder_name`.
- [ ] **Step 4: Run** `skill_setup_links::`, `skill_setup_sorting::`, `skill_setup::`. Run them in that order, one at a time.
- [ ] **Step 5: Commit**. Message: `feat(v2): setup downloads the pictures and files a document links`.

---

### Task 7: Local only: setup toggle, publish and upload refusal

**Files:**
- Modify: `setup_read.rs` (`SetupBody.no_upload`, `upload: bool`), `setup.rs` (toggle + ledger), `publish_plan.rs` (explicit refusal), `upload.rs` (explicit refusal), `mcp/skill_tools.rs` (schema), `ai_tools.rs` (the `generate-test-cases` CommandSpec hint gains `[--no-upload|--upload]`)
- Test: create `src-tauri/tests/suite/skill_local_only.rs` (+ mod line); extend `skill_slash_command.rs` with the hint

**Interfaces:**
- `no_upload: true` sets `local_only`, with the ledger line `setup: uploads turned off, the workspace is local only`. `upload: true` clears it, with the ledger line `setup: uploads turned on`.
- Both together give 400 `argument --upload: not allowed with argument --no-upload` (Ruling 11).
- Publish and upload in a local-only workspace give a 409 whose message is `LOCAL_ONLY`, checked before any ADO call.

- [ ] **Step 1: Failing tests**, porting the setup/publish/upload halves of `test_a_local_only_workspace_uploads_nothing_until_uploads_are_turned_on`. That means setup with `no_upload`, then publish refused (the wiremock asserts zero write requests), then upload refused, then setup with `upload`, then publish allowed.
  - New: `no_upload_and_upload_together_are_refused`.
  - New: `the_slash_command_names_the_upload_switches`.
- [ ] **Step 2: Run** `cargo test --test suite skill_local_only::`.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `skill_local_only::`, `skill_publish::`, `skill_upload::`, `skill_slash_command::`.
- [ ] **Step 5: Commit**. Message: `feat(v2): a skill workspace can be local only`.

---

### Task 8: mindkit v2 port, fixtures and goldens

**Files:**
- Modify:
  - `src-tauri/src/skills/draw/mindmap/validate.rs`, `pages.rs`, `layout.rs` (`LEAF_W = 560`, width rule) and `svg.rs` (tag pills, legend);
  - the spec types (`module`, `feature`, `area`, `area_slug`, `notes` optional);
  - `skills/draw/mod.rs` (`draw_test_design_in` answer gains `"not_automated"`).
- Replace: `src-tauri/tests/fixtures/skills/test-cases-example.json` (with v2 `example.json`); the `phx-*` fixture trees (SKILL.md, `references/*.md` incl. the new `priority-and-tags.md` and `test-case-format.md`, `templates/*.md`, `scripts/example.json`) from `skill-v2`, never `__pycache__`.
- Fix up: `mindmap-warnings.json`, `pages-warnings.json`, `pages-deviations.json` (add `module` and `feature`, plus a `To Be Automated` tag or a `Not automated. <reason>` note on TC01/06/07/09/90/91, keeping each fixture's original warning/deviation purpose).
- Regenerate: every golden (`test-design-example.md`, `test-cases-example.md`, `.svg`, `.out.txt`; `pages-*.design.md/.cases.md/.svg/.out.txt`; `mindmap-warnings` outputs).
- Test: `src-tauri/tests/suite/skill_draw_mindmap.rs`, `skill_draw_entry.rs` (extend)

**Interfaces (constants verbatim from mindkit.py v2):**
- `LEAF_W = 560`.
- `TAGS = ["functional", "smoke", "regression", "To Be Automated"]`, with `by_tag: [Vec; 4]`.
- `TAG_GAP, TAG_SEP = 12, 5`.
- `RTM = "RTM/"`, `NOT_AUTOMATED = "Not automated."`, `SHOULD = (?i)\bshould\b`, `TITLE_MAX = 255`.
- Tag pill width is `clen(tag) * 5.5 + 14`: a `GREY` outlined rect, rx 8, drawn after the leaf box.
- `W = max(py_round(LEAF_X + LEAF_W + (TAG_GAP + tags_w - TAG_SEP if tags_w else 0) + 30), 1340)`.
- The legend gains the `smoke` pill and `Tag of the test case, to its right`.
- `check(spec, pages)` adds v2's rules. Every sentence is copied from mindkit.py, including:
  - `{cid}: the title does not start with 'Verify'`;
  - the >255 full-title warning;
  - the unknown-tag error listing all four tags;
  - the smoke rules;
  - in pages mode only: the To Be Automated / `Not automated.` conflict and missing errors, the no-smoke warning, `module is missing: the Module these test cases belong to`, the feature twin, and the area/area_slug pairing and slug rule.
  - The step `should` warning applies only when writing the cases page.
- The design page gains:
  - the names line `Module: X. Feature: Y. Area: Z.`;
  - `Every test case also has these tags: …. They are not drawn on the map.`;
  - the not-automated table or `Every test case is to be automated.`;
  - `## Requirement traceability`.
- The cases page uses `full_title` headings and own + RTM + common tags; the conflict note is cut at `Not automated.`.
- The summary line adds `, {n} not to be automated`.

- [ ] **Step 1: Regenerate goldens first (they are the failing tests).**
  - Run in a scratch folder under the session scratchpad, never inside the repository: `cd <scratch> && "C:/Users/Admin/AppData/Local/Programs/Python/Python312/python" -I "<repo>/.superpowers/skill-update/skill-v2/phx-test-design/scripts/mindkit.py" <fixture>.json test-cases.svg test-design.md test-cases.md > <fixture>.out.txt`.
  - For mindmap-warnings, use `w.svg w-design.md w-cases.md`.
  - Copy the outputs onto the fixture names. Copy the v2 skill trees over the `phx-*` fixtures. Then `git diff --stat` the fixture folder: only fixtures change.
- [ ] **Step 2: Run** `cargo test --test suite skill_draw_mindmap::`, then `skill_draw_entry::`. Expect golden mismatches (the 1883 width, tag pills, the new sections).
- [ ] **Step 3: Implement.**
  - Extend the spec types with optional fields; an old file without `module` still deserializes (R5).
  - Port `all_uacs`/`by_uac` (deduped, in order) for the traceability table.
  - `full_title` is `" | ".join(feature, area, title)` over the non-empty stripped parts. It is the same function Task 9 uses, so put it in the spec module as `pub fn full_title`.
  - Add the `not_automated` count to the draw answer.
- [ ] **Step 4: Run** `skill_draw_mindmap::`, `skill_draw_entry::`, `skill_draw_fmt::`. All goldens must match byte for byte.
  - Add a test that an R5 old design file (no `module`) loads, and that a pages-mode draw fails with `module is missing: the Module these test cases belong to`.
- [ ] **Step 5: Commit** the source, the fixtures and the goldens. Message: `feat(v2): port mindkit v2 (tags, not automated, traceability) with fresh goldens`.

---

### Task 9: Upload titles, RTM tags, common tags and notes

**Files:**
- Modify: `src-tauri/src/skills/workspace/upload_map.rs`, `upload.rs`, `view.rs` (`SkillUploadView.notes`)
- Test: `src-tauri/tests/suite/skill_upload.rs` (extend); `tests/screens/TestCaseGenerator/SendToQueue.test.tsx` (the parity assertion)

**Interfaces (from workspace.py):**
- `read_cases` gives each case `_uacs` (branch uacs + its own `uac`, deduped) and `_title` (`full_title`).
- `common_tags(spec, pbi, module) -> Vec<String>` = `[pbi, spec.module or module, spec.feature_slug, spec.area_slug]` (truthy only).
- `case_tags(case, common) -> Vec<String>`:
  - the case's own tags, then `RTM/{uac}` for each `_uacs`, then common;
  - `;` and `,` inside a tag become spaces;
  - deduped, keeping order.
- `entry_for` sets the title to `_title`. The tags join with `"; "`.
- SAME_TITLES and `same_title_on_pbi` compare `_title.to_lowercase()` (Ruling 13).
- The `skill_upload` answer gains:
  - `"common_tags": case_tags({}, common)`;
  - `"notes"`, with the note `The test design names the Module {a} and the workspace {b}. The Module field gets the workspace's, the tag gets the test design's` when the two differ.

- [ ] **Step 1: Failing tests**, porting:
  - `test_tags_keep_their_order_and_a_name_cannot_split_one`;
  - `test_no_plan_and_no_suite_creates_both_then_the_linked_test_cases`, which expects the tags `functional; smoke; regression; To Be Automated; RTM/UAC 1.1; RTM/UAC 1.2; {PBI}; Documents; document-upload; my-documents` and the title `Document upload | My Documents | Verify a PDF is accepted` on the queue entry;
  - the same-title adoption test, by full title.
  - New: `the_answer_names_the_common_tags_and_a_module_mismatch`.
  - Frontend: `SendToQueue.test.tsx` asserts that the queued entry (from the mocked `skillUpload`) is what is shown. Parity is structural, because the screen calls the same command.
- [ ] **Step 2: Run** `cargo test --test suite skill_upload::`.
- [ ] **Step 3: Implement.** Reuse `full_title` from Task 8, and keep `import_json` unchanged apart from the title and tags.
- [ ] **Step 4: Run** `skill_upload::`, `skill_chain::`, then `npm test -- tests/screens/TestCaseGenerator/SendToQueue.test.tsx`.
- [ ] **Step 5: Commit**. Message: `feat(v2): uploaded test cases carry the full title and RTM tags`.

---

### Task 10: Drift map, slash hint, Ready

**Files:**
- Modify: `src-tauri/src/skills/tcm_map.rs` (`TEST_CASE_GENERATION.replaces` gains `("scripts/ado.py wiki-page", "get_wiki_page")` and `("scripts/workspace.py names", "skill_names")`)
- Test: `src-tauri/tests/suite/skill_drift.rs`, `skill_tcm_map.rs`

**Interfaces:** `skills::drift` on the v2 `phx-*` fixtures returns Ready (R6). The `example_ok` check passes because Task 8 ported mindkit.

- [ ] **Step 1: Failing test**: `the_v2_skills_are_ready_for_tcm`, which runs the drift check on the three fixture trees and expects Ready, with no unmapped call. Also extend the `skill_tcm_map` replaces list test.
- [ ] **Step 2: Run** `cargo test --test suite skill_drift::`. Expect Not ready (two unmapped calls).
- [ ] **Step 3: Implement** the two `replaces` entries. `KNOWN_FORMATS` stays as it is (test_design version 1, R5).
- [ ] **Step 4: Run** `skill_drift::`, `skill_tcm_map::`, `skill_text::`.
- [ ] **Step 5: Commit**. Message: `feat(v2): map the v2 skills' new calls so they are ready for TCM`.

---

### Task 11: Read commands for the screen (Bindings: yes)

**Files:**
- Create: `src-tauri/src/skills/workspace/screen_reads.rs` (one job: the screen's two read-only views)
- Modify: `src-tauri/src/commands/skill_workspace.rs` (2 commands, each starting with the Experimental check), `src-tauri/src/lib.rs` (register the commands), `view.rs` (types)
- Regenerate: `src/bindings.ts`
- Test: create `src-tauri/tests/suite/skill_screen_reads.rs` (+ mod line); update `skill_workspace_commands.rs` (`every_workspace_command_starts_with_the_experimental_check`: 4 → 6)

**Interfaces:**
- `skill_design_cases(organization: String, feature: String, pbi: Option<i32>) -> Result<Vec<SkillDesignCaseView>, AdoError>`:
  - `SkillDesignCaseView { id: String, title: String, tags: Vec<String> }`;
  - computed by `upload_map` (`_title`, `case_tags` with `common_tags(spec, pbi, names.module)`);
  - with `pbi` None, the PBI tag is left out.
- `skill_workspace_picture(organization: String, feature: String, path: String) -> Result<SkillPicture, AdoError>`:
  - `SkillPicture { mime: String, data: String }` (base64);
  - `path` must be exactly `requirement|solution/attachments/<name>`, checked with `input_parts` (3 parts) and `join_no_links`;
  - the extension is in png/jpg/jpeg/gif/webp/bmp/svg, which maps to the mime; anything else is Invalid ("That file is not a picture Test Case Manager shows.");
  - the file is read capped at `MAX_PICTURE_BYTES`.

- [ ] **Step 1: Failing tests.**
  - `design_cases_match_what_the_upload_sends`: same title and tags as the `skill_upload` queue entry for the same spec.
  - `a_picture_is_read_only_from_an_attachments_folder`: it refuses `test-analysis/x.png`, `requirement/x.png`, `requirement/attachments/../../x.png`, `requirement/attachments/x.exe`, an over-cap file and a junction (Windows).
  - `a_picture_comes_back_as_its_bytes`.
  - Update the command count test.
- [ ] **Step 2: Run** `cargo test --test suite skill_screen_reads::`.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Regenerate and run**: `cargo test --test bindings`, then `skill_screen_reads::`, `skill_workspace_commands::`, then `npx tsc --noEmit`.
- [ ] **Step 5: Commit** the source, the tests and `src/bindings.ts`. Message: `feat(v2): read the design's titles and tags and a workspace picture for the screen`.

---

### Task 12: Generator screen

**Files:**
- Modify: `src/screens/TestCaseGenerator/model.ts` (`commandLine` setup gains `localOnly` → ` --no-upload`; the size-suffix strip; `stripLocalImages` stays for a picture not under `attachments/`), `StageTable.tsx` (names line above the table; the "Local only" badge; the local-only done text), `FeaturePicker.tsx` (Local only checkbox in the setup line), `DocumentsPanel.tsx` / `AnalysisPanel.tsx` (pictures prop), `DesignPanel.tsx` (full titles and tags, RTM included, from `skillDesignCases`), `SendToQueue.tsx` (local-only message), `queries.ts` (`generatorKeys.designCases`, `generatorKeys.picture`; go through `persistentQuery`/`cacheKeys` only if the query is persisted, otherwise a plain `useQuery` keyed in `generatorKeys`)
- Modify: `src/components/MarkdownView.tsx` (optional `pictures?: (src: string) => Promise<string | null>` prop. After DOMPurify, a `useLayoutEffect` swaps each relative `img` src under `attachments/` for the returned `data:` URL. Other local images are stripped.)
- Test: `tests/screens/TestCaseGenerator/model.test.ts`, `StageTable.test.tsx`, `FeaturePicker.test.tsx`, `DocumentsPanel.test.tsx`, `DesignPanel.test.tsx`, `SendToQueue.test.tsx`; `tests/components/MarkdownView.test.tsx`

**Interfaces:** consumes `SkillWorkspaceView.local_only`, `.names`, `commands.skillDesignCases` and `commands.skillWorkspacePicture`.

**Copy (end-user text; no button ends in an ellipsis):**
- Names line: `Module: {m} · Feature: {f} · Area: {a}`, with an unset name shown as `not set`.
- Badge: `Local only`.
- Checkbox: `Local only (no publish or upload)`.
- Queue tab in local-only mode: the `LOCAL_ONLY` sentence with its first letter capitalised.

- [ ] **Step 1: Failing tests.**
  - `commandLine` with `localOnly` ends in ` --no-upload`.
  - The names line renders the three names, and `not set` for null.
  - A local-only workspace shows the badge, hides Publish/Send to queue, and shows the done text.
  - The setup checkbox changes the copied line.
  - DocumentsPanel calls `skillWorkspacePicture` for `attachments/screen%201.png` and renders `img[src^="data:image/png"]`.
  - A non-attachments local image is stripped, and the ` =400x` suffix is removed.
  - DesignPanel shows `Document upload | My Documents | Verify a PDF is accepted` and an `RTM/UAC 1.1` tag.
  - Each component uses theme tokens only (`tests/ui-consistency.test.ts` stays green).
- [ ] **Step 2: Run** `npm test -- tests/screens/TestCaseGenerator tests/components/MarkdownView.test.tsx`.
- [ ] **Step 3: Implement.** Icons come from `src/lib/actionIcons.ts` (`IconFileImage` for a picture placeholder, if one is needed).
- [ ] **Step 4: Run** `npm test` (the whole frontend suite, once), `npx tsc --noEmit`, `npm run build`.
- [ ] **Step 5: Commit**. Message: `feat(v2): the Test Case Generator shows names, local only, nested documents and pictures, and full titles and tags`.
- [ ] **Hand checks owed** (jsdom does no layout), listed in the backlog by Task 13:
  - pictures render and scale inside a document;
  - the setup line with Local only works pasted as is;
  - the badge and names line fit at narrow widths.

---

### Task 13: How-to doc and backlog

**Files:**
- Modify: `docs/skills/how-test-case-generation-skills-get-into-tcm.md` (sections 2–5, plus section 7, What has to happen outside TCM)
- Modify: `docs/backlog.html`

The changelog (`src/lib/changelog.ts`) is not part of this plan; it lands with the release. The help site is untouched (R9).

- [ ] **Step 1: Update the how-to doc.**
  - Section 2: add the two new map lines (`ado.py wiki-page` → `get_wiki_page`, `workspace.py names` → `skill_names`).
  - Section 3: add `[--no-upload|--upload]` and the sort arguments (`requirement`, `solution`, `leave_out`).
  - Section 4: setup now sorts pages, takes nested pages and linked files, and keeps the names; local only.
  - Section 5: linked files land only under `<kind>/attachments/`, are GET only, and are never run.
  - Section 7: R10 says the zip's `scripts/__pycache__/workspace.cpython-314.pyc` should not be published to phr-foundry.
- [ ] **Step 2: Backlog.** Add one `done` paragraph, "Built 10 December 2026: skills update to the v2 phx-* skills …", with:
  - the hand checks owed: a live feature page with nested pages, a linked PDF and picture, a `%2D` page, a page with no id under `Feature <number>`, local only then `--upload`, the queue tags on a real PBI, and the Task 12 checks;
  - the deferred minors found in review.
- [ ] **Step 3: Check** `npm test -- tests/ui-consistency.test.ts`. The doc has no code gate.
- [ ] **Step 4: Commit** both files. Message: `docs(v2): skills update in the how-to and the backlog`.

---

## Final verification (after Task 13)

One at a time:
1. `cd src-tauri && cargo test --tests`
2. `cargo test --test bindings`, then `git diff --exit-code src/bindings.ts` (no change)
3. From the root: `npx tsc --noEmit`, `npm test`, `npm run build`
4. `git status`: nothing under `.superpowers/` or `.test-cases/` is staged or committed.

## Self-review (writing-plans)

- **Spec coverage:**
  - R1: Tasks 2 and 4–9 port every changed Python test named in the spec.
  - R2: Tasks 3, 5 and 7, plus Task 10 for `get_wiki_page`.
  - R3: Tasks 1 and 6.
  - R4: Tasks 6 and 11.
  - R5: Tasks 8 and 10.
  - R6: Tasks 8 and 10.
  - R7: Tasks 11 and 12.
  - R8: Tasks 9, 11 and 12.
  - R9: Task 13 (changelog excluded by instruction).
  - R10: Task 13 and the report.
  - Non-goals (flowkit, pairwise, a names edit form, the sorted/unsorted tables on screen) are not touched.
- **Placeholders:** none. Every sentence the code must print is quoted, and each test is named.
- **Type consistency:**
  - `full_title` is defined once (Task 8) and used in Tasks 9 and 11.
  - `LOCAL_ONLY` is defined once (Task 2) and used in Tasks 7 and 12.
  - `wiki_file_bytes` is defined in Task 1 and used in Task 6.
  - `atomic_write_bytes` is defined in Task 1 and used in Tasks 6 and 11's tests.
  - `input_parts` gets 3 parts in Task 6 and is reused in Task 11.
- **Bindings:** only Tasks 2 and 11 regenerate, and they are in order.
