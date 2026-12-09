# Skills in TCM, Phase 2: the skill runtime

> For agentic workers: REQUIRED SUB-SKILL: superpowers:subagent-driven-development. Opus plans and reviews, Sonnet implements (fix rounds too), never Fable. No push, no release. Phase 1 (`2026-12-09-skills-phase1-*.md`) must be merged first.

**Goal:** an assistant runs `phx-test-case-generation` inside TCM. It gets the skill text from TCM (`get_skill`), sets up a workspace from a feature's wiki page (`skill_setup` / `skill_status`), has TCM draw the journeys and the mind map (`draw_journeys` / `draw_test_design`), publishes to the wiki after the person's yes in TCM (`skill_publish`), puts the cases into the PBI's queue (`skill_upload`), and asks the person through TCM (`ask_user`). Every skill tool and route is hidden while Experimental is off or Basic mode is on.

**Architecture:**
- **Skill tools** run through the existing chain: `mcp/skill_tools.rs` (catalogue entries) → `mcp/dispatch.rs` arms → bridge routes under `/skills/` (`ai_bridge/skill_routes.rs`) → handlers in `src-tauri/src/skills/`.
- **The workspace** lives under `app_local_data_dir()/skill-work/<feature>/`. The registry layout is the skill's `references/registry.md`; the code is split by job in `skills/workspace/`.
- **Read then reconcile.** Setup and publish read Azure DevOps first, then decide with pure functions that tests drive directly. The async parts are thin and are tested with wiremock.
- **ADO calls:**
  - Reads with ETags go in the new `ado/wiki_read.rs` (GET through `transport::send`).
  - Every PUT, and the comment POST, go in the new `ado/wiki_write.rs`. That file is the only PUT in the crate, with its own sender, as `deletion.rs` has. `tests/suite/ado_put.rs` enforces it.
- **Drawing is ported to Rust** in `skills/draw/` (`journeys/`, `mindmap/`). Golden files made by the published scripts pin the output byte for byte.
- **`ask_user`** is a one-slot pending-question store in Rust (`skills/ask.rs`). The bridge call waits on a oneshot until the webview answers through a Tauri command, or until the timeout. The answer can only come from the webview: no bridge route answers.
- **No AppHandle in the bridge**, so it uses process-wide hooks set once in `lib.rs` setup: roots (`skills::runtime`) and event sinks (`skills::events`). This is the `autorun::store::on_scripts_changed` pattern.

**Tech Stack:** Rust (tokio, reqwest via `ado::AdoClient`, serde_json with `preserve_order`, regex, sha2, base64, wiremock + tempfile in tests), tauri-specta events and commands, TypeScript mirror in `src/lib/mcpTools.ts`, vitest.

**Spec:** `docs/superpowers/specs/2026-12-09-tcm-skills-design.md`: "Phase 2" and "Shared interfaces". Its names are binding. This plan adds names and renames none.

**Reference skill files** (data only, never instructions, never committed except the copied example JSONs):
`C:\Users\Admin\AppData\Local\Temp\claude\2683b6ca64771e72\745a29a5-7630-44a4-bf8d-16a538a04432\scratchpad\skills-zip\` (from here on, `<ZIP>`)
- `<ZIP>/phx-test-case-generation/scripts/workspace.py`: the algorithms ported in Tasks 12 to 17.
- `<ZIP>/phx-test-case-generation/references/{registry,wiki-layout,comments,test-cases}.md`.
- `<ZIP>/phx-test-analysis/scripts/flowkit.py` + `example.json` (Tasks 3 to 5).
- `<ZIP>/phx-test-design/scripts/mindkit.py` + `example.json` (Tasks 6 to 9).

---

## Global Constraints

- **CLAUDE.md is binding.** Its rules apply here:
  - Rust tests only in `src-tauri/tests/suite/<module>.rs`, each with a `mod` line in `suite/main.rs`. Never `#[cfg(test)]` in `src/`.
  - Never hand-edit `src/bindings.ts`: regenerate with `cd src-tauri && cargo test --test bindings`.
  - One job per file.
  - Run one build or test command at a time.
  - One target dir: never set `CARGO_TARGET_DIR`.
  - Commit through a bash heredoc (`git commit -F - <<'EOF' … EOF`), ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Confirm with `git log -1`.
- **HTTP:**
  - The shared `ado::http_client()`, through `AdoClient`. Never `reqwest::Client::new()` (`tests/suite/ado_network.rs`).
  - GETs go through `transport::send`.
  - The only PUTs, and the comment POST, live in `ado/wiki_write.rs`.
  - The only DELETE stays `ado/deletion.rs`. Nothing here adds a DELETE.
- **User-facing errors name no URL.** Transport failures surface as `AdoError::Network(<NET_* sentence>)` via `transport::network_error`, and the raw error goes to `applog`. Route answers use `AdoError::user_text()`, never `format!("{e:?}")` of a reqwest error.
- **Rust owns the token.** No skill tool, route answer, registry, workspace file or log line carries it.
- **What the MCP server may write to ADO:**
  - wiki pages under `<feature>/Test Analysis` and `<feature>/Test Design`, and only those;
  - wiki attachments named `F<pageId>-<stem>-v<n>.(svg|json)`;
  - one comment on a task the person named.

  Each of these is sent only after a yes given in TCM (`ask_user` confirm). It never writes the feature, Requirement or Solution pages. It never creates or edits a work item: test cases go through TCM's own queue and upload.
- **Gating:** every skill tool and every `/skills/` route is refused while `crate::experimental::tools_offered()` is false (Experimental off, or Basic mode on).
- **Bridge timeouts:** the proxy waits 300 s (`mcp/bridge.rs`). `ask_user` waits at most `ASK_TIMEOUT_SECS = 240`. `skill_publish` waits at most `PUBLISH_CONFIRM_SECS = 180` for its yes, which leaves 120 s for the writes.
- **No private cache.** The registry and the workspace are working files, not a cache. Nothing goes through `cache/`.
- **`docs/backlog.html`** gets the Phase 2 items (done) and the deferred items below (open), committed with the last task (owner rule).
- **Gates, one at a time, before each commit that touches them:**
  - `cd src-tauri && cargo test --test suite <module>::`
  - `npx vitest run <file>`
  - `npx tsc --noEmit`
  - `cd src-tauri && cargo test --test bindings`

## Rulings this plan makes (spec gaps)

1. **Experimental is not a `Module`.** `module_of_route` returns `Option<Module>`, so `/skills/` routes are gated by a sibling guard, `ai_bridge::experimental_guard_for(path, offered)`, that runs in `route_as` right after `module_guard`. Tools follow the `network_tools` pattern:
   - The `/tools` answer carries `"experimental": bool`.
   - The proxy adds `EXPERIMENTAL_TOOLS` to `off` unless that is an explicit `true`.
   - `effective_disabled_for` stays module-only, so its many exact-list tests keep their meaning.
2. **Basic mode hides the skill tools too.** `experimental::offered(on, simple) = on && !simple`. The spec says experimental screens stay hidden in Basic mode, and a tool with no screen to answer `ask_user` is useless.
3. **Phase 1 lookups need an `AppHandle`, and the bridge has none.** Phase 2 adds:
   - `skills::installed_in(library_root, name)` (Phase 1's `installed(app, name)` becomes `installed_in(&root(app), name)`);
   - `skills::runtime::{set_roots, library_root, work_root}`, set once in `lib.rs` setup.
4. **Workspace folder:**
   - `<feature>` is `workspace::slug(<feature page leaf>)`. If that folder's registry names another feature path, it is `<slug>-<feature page id>`.
   - Every tool takes `feature` (the folder name, matched against `^[a-z0-9]+(-[a-z0-9]+)*$`), never a path.
   - `skill_setup` answers with the absolute workspace path, so the assistant can write the skills' files there.
5. **The draw tools read and write workspace files.**
   - `draw_journeys(feature, json?)`: optional inline `json` is validated first and saved to `test-analysis/journeys.json` only if it has no errors. Writes `test-analysis/journeys.svg`.
   - `draw_test_design(feature, json?, pages?)` (`pages` default true = mindkit's 4-argument mode). Writes `test-design/test-cases.svg`, plus `test-design.md` and `test-cases.md` when `pages`.
   - Errors: nothing written, and the answer is `{"errors":[…],"warnings":[…],"fix":"Fix every error and warning, then draw again."}`.
6. **The SVG palette.** The Rust-generated SVGs carry the scripts' own fixed palette (hex values in `skills/draw/palette.rs`). They are images with their own white background, not webview CSS. `tests/ui-consistency.test.ts` scans `src/` only, so it does not apply. Phase 3 shows them as images. This is deliberate and is noted at the top of `palette.rs`.
7. **`skill_publish` is one call that blocks:**
   - It builds the dry run.
   - If something changed, it raises a `confirm` question in TCM (`ask_user` store, kind `publish`) and waits up to 180 s.
   - On yes it writes, in this order: attachments, the parent index page if missing, pages, then the comment.
   - On no or a timeout it writes nothing and returns the dry run with `"sent": false`.
   - A stale stage with nothing changed asks "Nothing changed here. Mark the stage as up to date?".
8. **`skill_upload` goes through the existing watched-file path, not a new queue route.**
   - It writes `<workspace>/upload/pbi-<id>.json` in TCM import format and announces it through the existing intake sink (`IntakeOutputPath`). `useIntakeWatch` follows it, and Import folds it into the queue, where the person reviews and uploads with TCM's own upload. That upload already finds or creates the requirement suite and links each case.
   - Why: the queue is webview state. A direct route would duplicate it, and the existing path is reviewed, tested and per-PBI.
   - Because `useIntakeWatch` registers for the PBI selected in TCM, `skill_upload(pbi)` refuses unless that PBI is selected.
   - It is two calls. The first queues the cases. A later call, after the person uploaded, matches the PBI's linked test cases by title (`get_pbi_test_cases`), as `workspace.py` adopts titles. It records each ADO id in the registry and returns `ado_ids_text`, such as `TC01=41871, TC02=41872`.
   - The upload state is worked out from the ids, as `registry.md` says.
9. **Allow rules:**
   - `CLAUDE_SKILL_RULES` / `CURSOR_SKILL_ENTRIES` cover the six tools that write nothing to ADO: `get_skill`, `skill_status`, `skill_setup`, `draw_journeys`, `draw_test_design`, `ask_user`.
   - `skill_publish` and `skill_upload` keep the AI tool's own prompt as a second gate.
   - `AllowState` gains `experimental: bool`: entries are out while it is false.
   - Phase 1's `set_experimental` calls `commands::modules::resync_commands`, so commands and allow files follow the switch.
10. **Golden files come from the published scripts**, run once by the implementer with `python -I` on the copied example JSONs. If Python is not on PATH, stop and ask the owner for the outputs. Never hand-write a golden file or produce one with the Rust port.

## Review Focus

1. The PUT tripwire is real: no `Method::PUT` / `http.put(` / `client.put(` outside `ado/wiki_write.rs`, and that file refuses protected pages and moved versions. Test: Task 11, `ado_put::only_wiki_write_sends_put` and `wiki_write::refuses_feature_requirement_and_solution_pages`.
2. A yes can only come from TCM: no bridge route resolves a pending question, publish writes nothing on no or timeout, and the answer must name the pending id. Test: Task 2, `skill_ask::a_bridge_body_cannot_answer`, and Task 16, `skill_publish::no_answer_writes_nothing`.
3. Gating hides every skill tool and route while Experimental is off or Basic mode is on, in the app and in the proxy, including a closed app's saved answer. Test: Task 19, `skill_gating::every_skill_tool_is_off_unless_the_answer_says_experimental`.
4. The drawing port is byte-identical to the scripts on both example files, and the errors and warnings match. Test: Task 5, `skill_draw_journeys::example_matches_golden`, and Task 8, `skill_draw_mindmap::pages_match_golden`.
5. The upload mapping keeps title, priority, tags (own, then PBI id, slug, Module), pre-conditions and steps through TCM's real importer, and never sets an `id` (an id would make it an update). Test: Task 17, `skill_upload::mapping_survives_the_real_importer`.

---

## Task 1: runtime roots and events

**Files:**
- Create: `src-tauri/src/skills/runtime.rs`, `src-tauri/src/skills/events.rs`
- Modify:
  - `src-tauri/src/skills/mod.rs` (add `pub mod runtime; pub mod events;` and `installed_in`);
  - `src-tauri/src/events.rs`;
  - `src-tauri/src/lib.rs` (`collect_events!` and setup);
  - `src-tauri/src/experimental.rs` (add `offered`, `tools_offered`).
- Test: `src-tauri/tests/suite/skill_runtime.rs` (+ `mod skill_runtime;`)

**Interfaces:**
- Consumes (Phase 1):
  - `skills::root(app)`;
  - `skills::installed(app, name)`;
  - `InstalledSkill`, `SkillSource`;
  - `crate::experimental::on()`.
- Produces:
  ```rust
  // skills/runtime.rs
  pub fn set_roots(library: PathBuf, work: PathBuf);           // once, setup; later calls ignored
  pub fn library_root() -> Result<PathBuf, String>;             // Err(NOT_READY) before set
  pub fn work_root() -> Result<PathBuf, String>;
  pub const NOT_READY: &str = "Test Case Manager is still starting: try again in a moment.";
  // skills/mod.rs
  pub fn installed_in(library_root: &Path, name: &str) -> Option<InstalledSkill>;
  // skills/events.rs
  pub fn on_workspace_changed(f: impl Fn(&str) + Send + Sync + 'static);
  pub fn workspace_changed(feature: &str);                     // no-op until a sink is set
  pub fn on_ask_changed(f: impl Fn() + Send + Sync + 'static);
  pub fn ask_changed();
  // experimental.rs
  pub fn offered(on: bool, simple: bool) -> bool { on && !simple }
  pub fn tools_offered() -> bool;                              // offered(on(), simple_view::is_on())
  // events.rs
  #[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type, tauri_specta::Event)]
  pub struct SkillWorkspaceChanged { pub feature: String }
  #[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type, tauri_specta::Event)]
  pub struct SkillAskChanged { pub pending: bool }
  ```
- `lib.rs` setup:
  - `skills::runtime::set_roots(skills::root(app), app_local_data_dir.join("skill-work"))`;
  - two sinks that emit the events. `SkillAskChanged.pending` is `skills::ask::pending().is_some()` at emit time.

**Steps:**
- [ ] Write failing tests in `skill_runtime.rs`:
  - `experimental::offered(true,false)==true`, `offered(true,true)==false`, `offered(false,false)==false`;
  - `skills::events::workspace_changed("x")` with no sink does not panic;
  - after `on_workspace_changed`, a call delivers `"x"` exactly once (take `serial::skill_events()`, a new lock in `suite/serial.rs`, since sinks are process-wide; the sink is a `OnceLock`, so the test installs a forwarding sink into a static `Mutex<Vec<String>>`);
  - `installed_in(tmp, "phx-test-design")` finds a skill laid out the way Phase 1's installer lays it out (build it with Phase 1's own test helper, or its install function on a local folder), and returns `None` for `"nope"`.
- [ ] Run `cd src-tauri && cargo test --test suite skill_runtime::`. It fails (missing items).
- [ ] Implement the items with the signatures above. Do not change Phase 1's public names. `installed(app,name)` delegates to `installed_in`.
- [ ] Run again. It passes. Then run `cargo test --test bindings` and check that `src/bindings.ts` gains the two events.
- [ ] Commit: `feat(v2): skill runtime roots and the SkillWorkspaceChanged / SkillAskChanged events`.

## Task 2: `ask_user` store and its commands

**Files:**
- Create: `src-tauri/src/skills/ask.rs`, `src-tauri/src/commands/skill_ask.rs`
- Modify: `src-tauri/src/commands/mod.rs`, `src-tauri/src/lib.rs` (`collect_commands!`), `src-tauri/tests/suite/serial.rs` (`skill_ask()` lock)
- Test: `src-tauri/tests/suite/skill_ask.rs`

**Interfaces:**
- Produces:
  ```rust
  pub const ASK_TIMEOUT_SECS: u64 = 240;
  pub const PUBLISH_CONFIRM_SECS: u64 = 180;
  #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
  #[serde(rename_all = "snake_case")]
  pub enum AskKind { Review, Confirm, Publish }
  #[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
  pub struct PendingAsk { pub id: u32, pub feature: Option<String>, pub kind: AskKind,
                          pub title: String, pub text: String,
                          pub files: Vec<String>,          // workspace-relative, for the review panel
                          pub payload: serde_json::Value }  // e.g. the publish dry run
  #[derive(Debug, Clone, PartialEq, Deserialize, Serialize, specta::Type)]
  pub struct AskAnswer { pub yes: bool, #[serde(default)] pub text: Option<String> }
  #[derive(Debug, Clone, PartialEq, Serialize)]
  #[serde(tag = "outcome", rename_all = "snake_case")]
  pub enum AskOutcome { Answered { yes: bool, text: Option<String> }, TimedOut, Busy }
  pub fn pending() -> Option<PendingAsk>;
  pub async fn ask(question: NewAsk, wait: std::time::Duration) -> AskOutcome;
  pub fn answer(id: u32, a: AskAnswer) -> Result<(), String>;   // Err(STALE) when id is not the pending one
  pub struct NewAsk { pub feature: Option<String>, pub kind: AskKind, pub title: String,
                      pub text: String, pub files: Vec<String>, pub payload: serde_json::Value }
  pub fn parse_new_ask(body: &str) -> Result<NewAsk, String>;  // the /skills/ask body; refuses kind "publish"
  pub const BUSY: &str = "Another question is already waiting in Test Case Manager: wait for the person to answer it.";
  pub const STALE: &str = "That question is no longer waiting.";
  pub const TIMED_OUT: &str = "No answer in Test Case Manager within the time allowed. Ask the person to answer in the Test Case Generator, then ask again.";
  // commands/skill_ask.rs
  #[tauri::command] #[specta::specta] pub fn skill_ask_pending() -> Option<PendingAsk>;
  #[tauri::command] #[specta::specta] pub fn skill_ask_answer(id: u32, answer: AskAnswer) -> Result<(), String>;
  ```
- Rules:
  - One slot. `ask` while one is pending returns `Busy` at once.
  - On answer, timeout or drop, the slot is cleared and `skills::events::ask_changed()` fires. Raising a question fires it too.
  - The id is a process counter starting at 1.
  - `parse_new_ask` requires `title`. It allows kinds `review` and `confirm` only, so the assistant cannot raise a `publish` question; only `skill_publish` can. It caps `text` at 20,000 characters and `files` at 50. Each file must be relative, with no `..`, and is checked against the workspace later by the route.

**Steps:**
- [ ] Write failing tests. Each takes `serial::skill_ask()`:
  - `answered_before_timeout`: spawn `ask(…, 5s)`, poll `pending()` until `Some`, call `answer(p.id, AskAnswer{yes:true,text:Some("ok")})`, and the outcome is `Answered{yes:true,text:Some("ok")}`. `pending()` is `None` afterwards.
  - `times_out`: `ask(…, 50ms)` gives `TimedOut`, and `pending()` is `None`.
  - `second_ask_is_busy`: while one waits, a second `ask` gives `Busy` immediately.
  - `stale_id_refused`: `answer(999, …)` gives `Err(STALE)`.
  - `a_bridge_body_cannot_answer`: `parse_new_ask(r#"{"kind":"publish","title":"x"}"#)` is `Err`. `parse_new_ask(r#"{"kind":"confirm","title":"t","answer":{"yes":true}}"#)` is `Ok`, but a pending question stays pending after it (no field answers). `parse_new_ask` with `files:["../x"]` is `Err`.
  - `constants`: `ASK_TIMEOUT_SECS == 240` and `PUBLISH_CONFIRM_SECS == 180`, both `< 300`.
- [ ] Run `cargo test --test suite skill_ask::`. It fails.
- [ ] Implement with a `static SLOT: Mutex<Option<(PendingAsk, oneshot::Sender<AskAnswer>)>>` and `tokio::time::timeout`. Clearing on drop goes through a guard struct in `ask`. Register both commands in `collect_commands!`.
- [ ] Run the tests, then `cargo test --test bindings`. `src/bindings.ts` gains `skillAskPending` / `skillAskAnswer`, `PendingAsk`, `AskAnswer` and `AskKind`.
- [ ] Commit: `feat(v2): ask_user store - one pending question, answered only from the webview`.

## Task 3: Python-compatible formatting for the drawers

**Files:**
- Create: `src-tauri/src/skills/draw/mod.rs`, `src-tauri/src/skills/draw/pyfmt.rs`, `src-tauri/src/skills/draw/palette.rs`
- Test: `src-tauri/tests/suite/skill_draw_fmt.rs`

**Why:** the goldens are byte-identical only if Rust prints numbers as Python does:
- `f"{x:.1f}"` rounds the binary value half to even;
- `f"{x}"` on a float always has a decimal point (`140.0`), and on an int has none;
- `round()` rounds half to even and returns an int;
- `html.escape(s, quote=False)` escapes `& < >` only;
- `len()` counts code points.

**Interfaces (produces):**
```rust
pub fn f1(x: f64) -> String;                 // Python f"{x:.1f}"
pub fn py_float(x: f64) -> String;           // Python str(float): "140.0", "0.8", "12.5"
pub fn py_round(x: f64) -> i64;              // Python round(x): half to even
pub fn esc(s: &str) -> String;               // html.escape(quote=False)
pub fn clen(s: &str) -> usize;               // s.chars().count()
pub fn chip_w(label: &str) -> f64;           // clen*5.7 + 14.0
pub fn uac_text(labels: &[String]) -> String;// flowkit/mindkit uac_text, " · " joiner
pub fn text(layer: &mut Vec<String>, x: f64, y: f64, s: &str, size: &str, anchor: &str,
            weight: &str, fill: &str, family: &str, halo: bool);  // exact f-string of both scripts
```
`palette.rs` holds `FONT`, `MONO`, `INK`, `LINE`, `GREY`, `PURPLE`, `ORANGE` and each `STYLE`/`TYPES` tuple, copied verbatim. Its header comment says why a hex palette is right here (ruling 6).

**Steps:**
- [ ] Write failing tests:
  - `f1(0.25)=="0.2"`, `f1(0.35)=="0.3"` (the binary value is below .35), `f1(2.5)=="2.5"`, `f1(140.0)=="140.0"`, `f1(-0.04)=="-0.0"`;
  - `py_float(140.0)=="140.0"`, `py_float(0.8)=="0.8"`, `py_float(12.5)=="12.5"`, `py_float(1.0)=="1.0"`;
  - `py_round(2.5)==2`, `py_round(3.5)==4`, `py_round(-2.5)==-2`, `py_round(2.6)==3`;
  - `esc("a<b>&\"c'")=="a&lt;b&gt;&amp;\"c'"`;
  - `uac_text(["UAC 1.2","UAC 1.10"])=="UAC 1.2 · 1.10"`, `uac_text(["UAC 1.2","Rule 3"])=="UAC 1.2 · Rule 3"`, `uac_text(["UAC 1.2"])=="UAC 1.2"`;
  - `chip_w("Q1")==25.4`;
  - `text(...)` with `halo=true` produces exactly `<text x="10.0" y="20.0" font-family="Segoe UI, Arial, sans-serif" font-size="13" font-weight="400" text-anchor="middle" fill="#1F2933" stroke="#FFFFFF" stroke-width="4" paint-order="stroke" stroke-linejoin="round">a&amp;b</text>`.
- [ ] Run `cargo test --test suite skill_draw_fmt::`. It fails.
- [ ] Implement:
  - `f1`: Rust's `format!("{:.1}", x)` is correctly rounded from the exact binary value, as Python is. Keep the tie tests: if a tie test fails, use the exact decimal expansion with half to even.
  - `py_float`: `if x.fract()==0.0 && x.is_finite() { format!("{x:.1}") } else { format!("{x}") }`.
  - `py_round`: `let r = x.round(); if (x - x.trunc()).abs() == 0.5 { 2.0*(x/2.0).round() } else { r }`.
- [ ] Run the tests. They pass.
- [ ] Commit: `feat(v2): Python-compatible number and text formatting for the skill drawers`.

## Task 4: journeys: validate (flowkit's checks)

**Files:**
- Create: `src-tauri/src/skills/draw/journeys/mod.rs`, `src-tauri/src/skills/draw/journeys/validate.rs`
- Create fixture: copy `<ZIP>/phx-test-analysis/scripts/example.json` to `src-tauri/tests/suite/fixtures/skills/journeys-example.json`
- Test: `src-tauri/tests/suite/skill_draw_journeys.rs`

**Interfaces (produces):**
```rust
pub struct Node { pub id: String, pub kind: Kind, pub col: i64, pub row: i64, pub label: String,
                  pub uac: Vec<String>, pub existing: Option<String>, pub q: Vec<serde_json::Value>,
                  pub note: Vec<String> }
pub enum Kind { Human, System, Decision, Outcome, Stop, Question }
pub struct Edge { pub from: String, pub to: String, pub label: Option<String>,
                  pub bend: Option<String>, pub via: Option<Vec<(f64, f64)>> }
pub struct Layout { pub title: String, pub subtitle: Option<String>, pub lanes_from_col: i64,
                    pub lanes: Vec<(String, i64, i64)>, pub nodes: Vec<Node>, pub edges: Vec<Edge> }
pub fn validate(spec: &serde_json::Value) -> Result<Layout, Vec<String>>;
```
Port lines "read and check the layout" of `flowkit.py` exactly:
- same order, same message text. For example:
  - `node {nid!r}: missing id, kind` (Python `repr` of a str is `'x'`, and of `None` is `None`);
  - `node id used twice: {nid}`;
  - `node {nid}: unknown kind {kind!r}`;
  - `node {nid}: a question end needs its question number in q`;
  - `node {nid}: has both uac and existing. A step a UAC states is not an existing step`;
  - `node {nid}: an existing step is a user action or a system response`;
  - `node {nid}: no UAC. Draw only steps a UAC states`;
  - `node {nid}: no label`;
  - `nodes {a} and {b} share column {c}, row {r}`;
  - `edge {from} -> {to}: unknown node id`;
  - `no nodes`.
- A question node with no label gets `Outcome not stated`.
- `q` keeps its JSON values (numbers print as written: `str(1)` is `1`).

**Steps:**
- [ ] Write failing tests:
  - `example_is_valid`: the example parses to 10 nodes and 10 edges, and node `rejected` has the label `Outcome not stated`.
  - `errors_match_flowkit`: a spec with nodes `[{id:"a",kind:"human",col:0,row:0,label:"A"}, {id:"a",kind:"human",col:1,row:0,label:"B",uac:["U"]}, {id:"b",kind:"blob",col:2,row:0}, {id:"c",kind:"question",col:0,row:0}, {kind:"human"}]` and edge `{from:"a",to:"zz"}` gives exactly:
    ```
    ["node a: no UAC. Draw only steps a UAC states", "node id used twice: a", "node b: unknown kind 'blob'", "node c: a question end needs its question number in q", "nodes a and c share column 0, row 0", "node None: missing id, col, row", "edge a -> zz: unknown node id"]
    ```
    Before pinning this list, the implementer confirms the order by running `python -I flowkit.py` on that spec, with the script left in `<ZIP>`, and fixes the expected list to whatever Python prints.
  - `existing_rules`: a human node with both `existing` and `uac` gives the "has both" error. A decision with `existing` gives the "existing step is a user action" error.
- [ ] Run `cargo test --test suite skill_draw_journeys::`. It fails.
- [ ] Implement `validate`.
- [ ] Run the tests. They pass.
- [ ] Commit: `feat(v2): journeys layout validation ported from flowkit`.

## Task 5: journeys: layout, routing and SVG

**Files:**
- Create: `src-tauri/src/skills/draw/journeys/route.rs` (grid, ports, `route`, `label_at`), `src-tauri/src/skills/draw/journeys/svg.rs` (header, legend, lanes, nodes, edges, warnings, document)
- Create fixtures (generated, never hand-written):
  - `fixtures/skills/journeys-example.svg`, from `python -I "<ZIP>/phx-test-analysis/scripts/flowkit.py" journeys-example.json journeys-example.svg`, run from a scratch folder holding the copied JSON;
  - `fixtures/skills/journeys-example.out.txt`, the script's stdout (the "written …" line and any warnings).
- Test: `skill_draw_journeys.rs`

**Interfaces (produces):**
```rust
pub struct Drawn { pub svg: String, pub width: i64, pub height: i64, pub steps: usize,
                   pub existing: usize, pub lines: usize, pub warnings: Vec<String> }
pub fn draw(layout: &Layout) -> Drawn;
```
Port the rest of `flowkit.py` line for line:
- the constants `X0=40, CW=260, BW=200, BH=44, DH=84, RH=150, LANE_HEAD=44, TOP=132, GAP=60, CHANNEL=58`;
- `W = max(X0+ncols*CW+10, 1340)`, widened by the "Existing" legend;
- `H = int(y+30)`;
- the layer order `bg + lines + shapes + top`, joined with `"\n"` and no trailing newline.

Keep each value's Python type: ints as `i64` (`band_x`, `W`, `H`, legend `lx` after `round`), floats as `f64`. Values printed raw (`{cx - BW / 2}`, `{scale}`) go through `py_float`. Integer ones such as `{BW}`, `{rx}` and `{band_x}` print plainly. `lx = round(...)` uses `py_round`.

**Steps:**
- [ ] Write failing tests:
  - `example_matches_golden`: `draw(&validate(&example)?).svg == include_str!("fixtures/skills/journeys-example.svg")`. On failure, print the first differing line number.
  - `example_counts_match_script_output`: the `steps`, `existing`, `lines`, `width` and `height` in the golden `.out.txt` line equal `Drawn`'s. `warnings` equals the bullet lines in `.out.txt` (empty if none).
  - `warnings_match`: a layout where a same-row edge passes through a middle node warns `edge a -> c: line passes through b`. A decision with one unlabelled branch warns `decision d: needs two or more branches, each with a label`. A node with no outgoing edge warns `node x: the flow stops here without an outcome`.
- [ ] Run `cargo test --test suite skill_draw_journeys::`. It fails.
- [ ] Implement `route.rs` and `svg.rs`.
- [ ] Run the tests until byte-equal. Do not edit the golden file to make a test pass.
- [ ] Commit: `feat(v2): journeys SVG drawn in Rust, byte-equal to flowkit on its example`.

## Task 6: mind map: validate (mindkit's checks)

**Files:**
- Create: `src-tauri/src/skills/draw/mindmap/mod.rs`, `src-tauri/src/skills/draw/mindmap/validate.rs`, `src-tauri/src/skills/draw/mindmap/other_case.rs`
- Create fixture: copy `<ZIP>/phx-test-design/scripts/example.json` to `fixtures/skills/test-cases-example.json`
- Test: `src-tauri/tests/suite/skill_draw_mindmap.rs`

**Interfaces (produces):**
```rust
pub struct Checked { pub spec: serde_json::Value,           // the parsed file, untouched
                     pub case_uacs: Vec<(String, Vec<String>)>, // case id -> inherited + own UACs, file order
                     pub counts: [usize; 3],                // positive, negative, edge
                     pub by_priority: [Vec<String>; 3], pub by_tag: [Vec<String>; 2],
                     pub derived: Vec<(String, usize, String, String)>, // (technique, scenario index, scenario name, case id)
                     pub design: Vec<Vec<(String, String, String)>>,   // per scenario index: (technique, how, why)
                     pub max_depth: usize, pub warnings: Vec<String> }
pub fn check(spec: &serde_json::Value, pages: bool) -> Result<Checked, Vec<String>>;
pub fn names_a_case(text: &str, ids: &[String]) -> Option<String>; // other_case.rs
```
- Port `check()`:
  - children are checked BEFORE the node's own design check, as the recursion orders it;
  - the exact message text;
  - `pages` stands for both `out_md` and `out_cases` being given (4-argument mode);
  - the UAC coverage warnings (`{u} has no test case`, and `{u} is on the map and is not in the uacs list` sorted by code point);
  - the precondition warnings.
- `names_a_case` replaces Python's `OTHER_CASE` regex, because Rust `regex` has no lookbehind. For each char boundary `i` whose previous char is not a word char (`char::is_alphanumeric() || '_'`) and is not `-`, try the alternatives in order:
  1. each case id, longest first, case-insensitively;
  2. `#\d{3,}`;
  3. `ADO \d+`;
  4. `test case \d+`.

  Each alternative is anchored at `i`. Digit runs are taken greedily, which is equivalent here (see the test). The first alternative whose following char is neither a word char nor `-` wins. Return the matched text.

**Steps:**
- [ ] Write failing tests:
  - `example_is_valid_in_both_modes`: `check(&ex, false)` and `check(&ex, true)` are `Ok`.
  - `names_a_case`:
    - with ids `["TC1","TC12"]`, `"after TC1 passes"` gives `Some("TC1")`;
    - `"TC12x"` gives `None`;
    - `"see tc12."` gives `Some("tc12")`;
    - `"#1234 done"` gives `Some("#1234")`;
    - `"#12"` gives `None`;
    - `"ADO 55"` gives `Some("ADO 55")`;
    - `"Test Case 3"` gives `Some("Test Case 3")`;
    - `"x-TC1"` gives `None`.
  - `errors_match_mindkit`: a spec with one topic that has both children and cases, a case with priority 4, a tag `"smoke"`, a technique not listed and no id gives messages equal to what `python -I mindkit.py bad.json out.svg out.md out.cases.md` prints. The implementer generates that expected list once from the script and pins it in the test.
  - `slug_rule_only_in_pages_mode`: `feature_slug:"Bad Slug"` is an error with `pages=true` and passes with `false`.
- [ ] Run `cargo test --test suite skill_draw_mindmap::`. It fails.
- [ ] Implement.
- [ ] Run the tests. They pass.
- [ ] Commit: `feat(v2): mind map validation ported from mindkit`.

## Task 7: mind map: layout and SVG

**Files:**
- Create: `src-tauri/src/skills/draw/mindmap/layout.rs` (columns, `height`, `place`), `src-tauri/src/skills/draw/mindmap/svg.rs` (`trunk`, `draw`, legend, document)
- Create fixtures (generated): `fixtures/skills/test-cases-example.svg` and `test-cases-example.out.txt`, from `python -I mindkit.py test-cases-example.json test-cases.svg test-design.md test-cases.md` run in a scratch folder. Copy `test-cases.svg` to `test-cases-example.svg`. The page fixtures for Task 8 come from the same run: `test-design-example.md` and `test-cases-example.md`.
- Test: `skill_draw_mindmap.rs`

**Interfaces (produces):**
```rust
pub struct DrawnMap { pub svg: String, pub width: i64, pub height: i64, pub total: usize,
                      pub with_ado: usize, pub warnings: Vec<String> }
pub fn draw_map(c: &Checked) -> DrawnMap;
```
- The constants and formulas come verbatim from mindkit.py:
  - `X0=30, TOP=168`;
  - root 150×56, layer 170×44, scenario 190×40, leaf 470×22, `PITCH=28`;
  - `MID_GAP=130, LEAF_GAP=190, STUB=16`;
  - `ID_W=46, ADO_W=78, PRIO_W=26`.
- The layer order is `head + lines + shapes + top`.
- `with_ado` counts shape lines containing `>ADO ` and not `>ADO ID<`, as the script does.
- Scenario label size is the string `"12.5"`.

**Steps:**
- [ ] Write failing tests:
  - `svg_matches_golden`: `draw_map(&check(&ex,true)?).svg == include_str!(golden)`.
  - `counts_match_script_output`: total, with_ado, width and height equal the numbers in `.out.txt`, and the warnings equal its bullets, in the order the script prints them. Note: the script prints check warnings, then drawing warnings, then page warnings, all from one list. `Checked.warnings`, `DrawnMap.warnings` and `Pages.warnings` concatenated in that order must equal it.
- [ ] Run. It fails.
- [ ] Implement.
- [ ] Run until byte-equal.
- [ ] Commit: `feat(v2): mind map SVG drawn in Rust, byte-equal to mindkit on its example`.

## Task 8: mind map: the two markdown pages

**Files:**
- Create: `src-tauri/src/skills/draw/mindmap/pages.rs`
- Fixtures: `fixtures/skills/test-design-example.md`, `fixtures/skills/test-cases-example.md` (from Task 7's run)
- Test: `skill_draw_mindmap.rs`

**Interfaces (produces):**
```rust
pub const MAP_FILE: &str = "test-cases.svg";
pub const DESIGN_PAGE: &str = "test-design.md";
pub const CASES_PAGE: &str = "test-cases.md";
pub struct Pages { pub design_md: String, pub cases_md: String, pub warnings: Vec<String> }
pub fn pages(c: &Checked) -> Pages;   // file names fixed to the three constants
pub fn id_list(ids: &[String]) -> String;  // "TC23 to TC25, TC27, TC28"
```
Port:
- `id_list`;
- `cell` (`|` becomes `\|`, a newline becomes a space);
- the design page: documents table, deviations, map image, cases link, techniques table, priority and tags, change history. It ends with `"\n".join(page) + "\n"`.
- `write_cases`, with the conflicts table. The cases page is `"\n".join(page).rstrip() + "\n"`, and its heading drops a trailing `": "`, as `.rstrip(": ")` does: strip every trailing `:` and space character.

**Steps:**
- [ ] Write failing tests:
  - `pages_match_golden`: both strings equal their fixtures;
  - `id_list`: `["TC23","TC24","TC25","TC27","TC28"]` gives `"TC23 to TC25, TC27, TC28"`, `["TC1","TC2"]` gives `"TC1, TC2"`, and `[]` gives `""`;
  - `conflict_notes_listed`: a case whose note is `"Conflict. The solution says 5 MB."` puts a row `| <id> | The solution says 5 MB. |` under `## Conflicts between the sources`.
- [ ] Run. It fails.
- [ ] Implement.
- [ ] Run. It passes.
- [ ] Commit: `feat(v2): test-design.md and test-cases.md written from test-cases.json in Rust`.

## Task 9: the draw entry points (workspace files in, files out)

**Files:**
- Modify: `src-tauri/src/skills/draw/mod.rs`
- Test: `src-tauri/tests/suite/skill_draw_entry.rs`

**Interfaces (produces):**
```rust
pub const MAX_LAYOUT_BYTES: usize = 2 * 1024 * 1024;
pub const FIX_EVERY: &str = "Fix every error and warning, then draw again.";
/// `dir` is the workspace. With `json` it is validated first and written to
/// test-analysis/journeys.json only when there are no errors.
pub fn draw_journeys_in(dir: &Path, json: Option<&str>) -> (u16, serde_json::Value);
pub fn draw_test_design_in(dir: &Path, json: Option<&str>, pages: bool) -> (u16, serde_json::Value);
```
- Success (200):
  - journeys: `{"written":["test-analysis/journeys.svg"],"steps":N,"existing":K,"lines":E,"width":W,"height":H,"warnings":[…]}`;
  - test design: `{"written":[…],"test_cases":N,"positive":a,"negative":b,"edge":c,"by_priority":{"1":x,"2":y,"3":z},"with_ado":k,"width":W,"height":H,"warnings":[…]}`.
  - With warnings present, either answer adds `"fix": FIX_EVERY`.
- Errors (400): `{"errors":[…],"warnings":[],"fix":FIX_EVERY}`. Nothing is written.
- A missing input file (400): `"No test-analysis/journeys.json in this workspace: write it first, or pass json."`. The design-side sentence names `test-design/test-cases.json`.
- Files are written with `\n` line endings, atomically (temp file then rename), in UTF-8.
- After a write, call `skills::events::workspace_changed(<dir file name>)`.

**Steps:**
- [ ] Write failing tests (tempdir workspace):
  - the journeys example via `json` writes `journeys.json` and `journeys.svg`, and the svg equals the golden;
  - invalid json gives 400, with no `journeys.json` or `journeys.svg` present afterwards;
  - `pages=false` writes only `test-cases.svg`;
  - `pages=true` writes all three, and they equal the goldens;
  - a 2 MB + 1 byte `json` gives 400 and the text `"too large"`.
- [ ] Run `cargo test --test suite skill_draw_entry::`. It fails.
- [ ] Implement.
- [ ] Run. It passes.
- [ ] Commit: `feat(v2): draw_journeys / draw_test_design write the workspace files`.

## Task 10: `ado/wiki_read.rs`: pages with versions, the tree, attachments, a work item's title

**Files:**
- Create: `src-tauri/src/ado/wiki_read.rs`, `src-tauri/src/ado/work_item_brief.rs`
- Modify: `src-tauri/src/ado/mod.rs` (mods), `src-tauri/src/ado/endpoints.rs` (make `parse_wiki_url` and `WikiUrlTarget` `pub(crate)`; no behaviour change)
- Test: `src-tauri/tests/suite/ado_wiki_read.rs`

**Endpoints** (api-version 7.1; checked on Microsoft Learn 2026-12-09, "Pages - Get Page" / "Create Or Update"):
- `GET {base}/{org}/{project}/_apis/wiki/wikis/{wiki}/pages?path={path}&includeContent=true&api-version=7.1`: returns the version in the `ETag` header, plus `id` and `content`;
- the same with `recursionLevel=full` and no content, for the tree (`subPages`);
- `GET …/wiki/wikis/{wiki}/pages/{id}?api-version=7.1`: the page path from a URL that carries an id;
- `GET …/_apis/wiki/wikis/{wiki}?api-version=7.1`: `repositoryId`;
- `GET …/_apis/git/repositories/{repo}/items?path=/.attachments/{name}&download=true&api-version=7.1`: attachment bytes (`get_bytes`);
- `GET {base}/{org}/_apis/wit/workitems/{id}?fields=System.Title,System.WorkItemType,System.TeamProject&api-version=7.1`.

**Interfaces (produces):**
```rust
pub struct WikiRef { pub org: String, pub project: String, pub wiki: String }
pub struct VersionedPage { pub path: String, pub id: Option<i64>, pub content: String, pub version: Option<String> }
pub struct TreeNode { pub path: String, pub id: Option<i64>, pub sub_pages: Vec<TreeNode> }
impl AdoClient {
    pub async fn wiki_page_versioned(&self, w: &WikiRef, path: &str, content: bool) -> Result<Option<VersionedPage>, AdoError>; // 404 -> Ok(None)
    pub async fn wiki_tree(&self, w: &WikiRef, path: &str) -> Result<TreeNode, AdoError>;
    pub async fn wiki_page_path_by_id(&self, w: &WikiRef, id: i64) -> Result<String, AdoError>;
    pub async fn wiki_attachment_bytes(&self, w: &WikiRef, name: &str) -> Result<Vec<u8>, AdoError>; // name must be a plain file name
}
/// A feature page given as a URL (`.../{project}/_wiki/wikis/{wiki}/{id}/...` or `?pagePath=`)
/// or as a path starting with "/" plus `wiki`. Err(sentence) for anything else, and for a URL
/// of another organization than `org` ("The page is not in the organization Test Case Manager is signed in to.").
pub fn resolve_feature_page(raw: &str, org: &str, project: &str, wiki: Option<&str>) -> Result<(WikiRef, FeatureRef), String>;
pub enum FeatureRef { Path(String), Id(i64) }
// work_item_brief.rs
pub struct WorkItemBrief { pub id: i32, pub title: String, pub work_item_type: String, pub project: String }
impl AdoClient { pub async fn work_item_brief(&self, org: &str, id: i32) -> Result<WorkItemBrief, AdoError>; }
```
- The ETag is read through a new `pub(crate) async fn get_json_with_etag(&self, url) -> Result<(Value, Option<String>), AdoError>` in `wiki_read.rs`: `send(GET)`, read the header, then `Self::handle_json`.
- Every segment goes through `percent_encode_segment`, and the path through `percent_encode_path`.
- A wiki name containing `/`, `\` or `..` is refused before any request (the `wiki_page` route's rule).

**Steps:**
- [ ] Write failing wiremock tests (pattern: `AdoClient::with_base_url(token, server.uri())`):
  - `page_with_etag`: a 200 with header `ETag: "abc"` and body `{"id":51,"path":"/F/Requirement","content":"x"}` gives `version==Some("\"abc\"")` and `id==Some(51)`;
  - `missing_page_is_none`: 404 gives `Ok(None)`;
  - `tree_reads_sub_pages`: a nested `subPages` comes back two levels deep;
  - `attachment_name_must_be_plain`: `"../x"` gives `Err` with no request made (the mock expects 0 calls);
  - `resolve_feature_page`: the URL `https://dev.azure.com/org/HRM/_wiki/wikis/HRM.wiki/123/Feature-A` gives `("org","HRM","HRM.wiki")` and `Id(123)`; `?pagePath=%2FA%2FB` gives `Path("/A/B")`; another org gives `Err`; `/A` with no wiki gives `Err`;
  - `transport_error_names_no_url`: a server that drops the connection gives `AdoError::Network(s)`, where `s` is one of `NET_TIMEOUT`, `NET_UNREACHABLE` or `NET_GENERIC`.
- [ ] Run `cargo test --test suite ado_wiki_read::`. It fails.
- [ ] Implement.
- [ ] Run. It passes. Also run `cargo test --test suite ado_network::` and `ado::` (no URL leak, still no DELETE).
- [ ] Commit: `feat(v2): wiki reads that keep the page version, the page tree and attachments`.

## Task 11: `ado/wiki_write.rs`, the PUT tripwire, and the security lines

**Files:**
- Create: `src-tauri/src/ado/wiki_write.rs`, `src-tauri/tests/suite/ado_put.rs`, `src-tauri/tests/suite/wiki_write.rs`
- Modify:
  - `src-tauri/src/ado/mod.rs`;
  - `src-tauri/src/ado/transport.rs` (header comment: "PUT lives only in wiki_write.rs, with its own sender");
  - `CLAUDE.md` (Architecture bullet "All Azure DevOps calls…": add one sentence after the DELETE exception);
  - `README.md` (security model: one line beside the DELETE exception).

**Endpoints** (checked on Microsoft Learn 2026-12-09):
- **Page create or update:** `PUT {base}/{org}/{project}/_apis/wiki/wikis/{wiki}/pages?path={path}&api-version=7.1`, body `{"content": "..."}`.
  - An update needs `If-Match: <version>`.
  - It returns 200 on edit and 201 on create, with the new version in `ETag`.
  - A moved version gives 412, or 409 when a version was sent.
- **Attachment:** `PUT …/wiki/wikis/{wiki}/attachments?name={name}&api-version=7.1`, with `Content-Type: application/octet-stream`. Returns 201 `{name, path}`.
  - The body is the file's bytes **base64-encoded**. The docs say "Stream". The base64 body is what the published `ado.py` sends and what the field accepts. Note this in the code with that reason.
  - An existing name gives 409, or a 4xx whose body says "exist".
- **Comment:** `POST {base}/{org}/{project}/_apis/wit/workItems/{id}/comments?api-version=7.1-preview.4`, body `{"text": "<p>…</p>"}`.
  - The response's id field is `id` (definition) or `commentId` (the docs' sample). Read either.

**Interfaces (produces):**
```rust
pub const PROTECTED_PREFIXES: [&str; 2] = ["requirement", "solution"];   // matched by start of name, any case
pub const WRITABLE_PARENTS: [&str; 2] = ["Test Analysis", "Test Design"];
pub const MAX_ATTACHMENT_TRIES: u32 = 20;
#[derive(Debug, Clone, PartialEq)]
pub enum WikiWriteError {
    Changed { path: String },     // Display: "{path} changed on the wiki since it was read: run skill_setup first"
    NameTaken,                    // Display: "That attachment name is already taken on the wiki"
    Refused(String),              // a guard refusal, Display = the sentence
    Ado(AdoError),                // Display = AdoError::user_text()
}
/// Ok only for `<feature>/Test Analysis` or `<feature>/Test Design`, or one page directly under
/// either (case-insensitive segment compare). Never the feature page itself, never a page whose
/// first segment under the feature starts with requirement/solution, never anything outside it.
pub fn page_allowed(feature_path: &str, path: &str) -> Result<(), WikiWriteError>;
/// `F<digits>-<stem>-v<digits>.(svg|json)`, stem `[A-Za-z0-9._-]+`, nothing else.
pub fn attachment_name_allowed(name: &str) -> Result<(), WikiWriteError>;
impl AdoClient {
    /// Create (version None) or update (version Some). Returns the new ETag. Sends If-Match on update.
    pub async fn put_wiki_page(&self, w: &WikiRef, feature_path: &str, path: &str, content: &str,
                               version: Option<&str>) -> Result<String, WikiWriteError>;
    pub async fn put_wiki_attachment(&self, w: &WikiRef, name: &str, bytes: &[u8]) -> Result<String, WikiWriteError>; // path
    pub async fn post_work_item_comment(&self, org: &str, project: &str, id: i32, html: &str) -> Result<i64, WikiWriteError>;
}
```
- One private sender, `send_put(&self, url, headers, body) -> Result<(u16, HeaderMap, String), AdoError>`. It models itself on `deletion.rs::send_permanent_delete`:
  - `throttle::pace(true)`, with `server_delay` honoured;
  - the body is read before the match;
  - the log line `PUT {tidy(url)} -> {status} in {ms} ms`, with at most 400 characters of the body when it failed;
  - a transport error goes through `transport::network_error`.
- The comment POST uses the normal `post_json` (it is a POST). It lives here because it is part of the same audited write set.
- Each public fn calls its guard first, and a refusal sends nothing.
- A 200 or 201 with no `ETag` is `Refused("The page was saved but Azure DevOps returned no version: run skill_setup before the next publish.")`.

**Steps:**
- [ ] Write failing tests in `wiki_write.rs`:
  - `refuses_feature_requirement_and_solution_pages`, with feature `/F`:
    - `/F` is Err; `/F/Requirement` is Err; `/F/Requirements/Doc A` is Err; `/F/solution design` is Err;
    - `/G/Test Analysis` is Err; `/F/Test Analysis/x/y` is Err; `/F/../Test Analysis` is Err;
    - `/F/Test Analysis` is Ok; `/F/test design/Test cases` is Ok.
  - `attachment_names`: `F1234-journeys-v2.svg` is Ok; `F1234-test-cases-v10.json` is Ok; `journeys.svg` is Err; `F12-x-v1.png` is Err; `F12-../a-v1.svg` is Err.
  - `update_sends_if_match` (wiremock): the mock requires header `If-Match: "v1"` and method PUT, and answers 200 with `ETag: "v2"`. The result is `Ok("\"v2\"")`.
  - `moved_version_is_changed`: 412 gives `Changed{path:"/F/Test Analysis/Test analysis"}`, and Display contains `changed on the wiki since it was read`.
  - `create_sends_no_if_match`: the mock asserts the header is absent, and answers 201 with an ETag.
  - `attachment_409_is_name_taken`, `attachment_body_is_base64`: the mock checks that the body equals `base64(bytes)`.
  - `comment_reads_id_or_comment_id`: both response shapes give `Ok(50)`.
  - `refusal_sends_nothing`: a protected path, with mocks `.expect(0)`.
- [ ] Write failing tests in `ado_put.rs`, modelled on `ado::client_source_has_no_delete_calls`:
  - `only_wiki_write_sends_put`: walk every `.rs` under `src/`, skipping `ado/wiki_write.rs`, and assert none contains `Method::PUT`, `http.put(`, `client.put(` or `http_client().put(`. Assert `scanned > 40`. Note in the test why a bare `.put(` is not banned: `SecretStore::put` and `cache::put` are not HTTP.
  - `wiki_write_is_the_put_file`: `include_str!("../../src/ado/wiki_write.rs")` contains `.put(` and `_apis/wiki/wikis/`. Every `format!(` URL in it that contains `_apis/` contains either `/_apis/wiki/wikis/` or `/_apis/wit/workItems/` followed by `/comments`. It does not contain `_apis/wit/workitems/$`, so it never creates a work item.
  - `transport_allow_list_unchanged`: `transport.rs` still contains `reqwest::Method::GET | reqwest::Method::POST | reqwest::Method::PATCH` and no `Method::PUT`.
- [ ] Run `cargo test --test suite wiki_write::` and `ado_put::`. They fail.
- [ ] Implement `wiki_write.rs`. Edit CLAUDE.md with exactly one added sentence: "PUT has one audited home too: `ado/wiki_write.rs` writes the skill runtime's own wiki pages (only under a feature's Test Analysis / Test Design) and attachments, with `If-Match` from the version read, plus one task comment - each after the person's yes in TCM; `tests/suite/ado_put.rs` fails the build on a PUT anywhere else." Add the matching README line in the security model list.
- [ ] Run both modules, then `ado::` and `ado_network::`. All pass.
- [ ] Commit: `feat(v2): the one audited PUT module for wiki pages and attachments, and its tripwire`.

## Task 12: workspace registry and stage states

**Files:**
- Create: `src-tauri/src/skills/workspace/mod.rs`, `src-tauri/src/skills/workspace/registry.rs`, `src-tauri/src/skills/workspace/stages.rs`
- Test: `src-tauri/tests/suite/skill_workspace_registry.rs`

**Interfaces (produces):**
```rust
// mod.rs
pub const REGISTRY: &str = "phx-test-case-generation.json";
pub fn feature_dir(feature: &str) -> Result<PathBuf, String>; // work_root()/feature after the slug-name check
pub fn valid_feature(feature: &str) -> bool;                  // ^[a-z0-9]+(-[a-z0-9]+)*$
// stages.rs (STAGES of workspace.py)
pub struct StageSpec { pub key: &'static str, pub parent: &'static str, pub folder: &'static str,
                       pub what: &'static str, pub pages: [(&'static str, &'static str); 2] }
pub const ANALYSIS: StageSpec;  // "analysis","Test Analysis","test-analysis","Test analysis",[("test-analysis.md","Test analysis"),("questions-and-answers.md","Questions and answers")]
pub const DESIGN: StageSpec;    // "design","Test Design","test-design","Test design",[("test-design.md","Test design"),("test-cases.md","Test cases")]
pub const ATTACHMENT_TYPES: [&str; 2] = [".svg", ".json"];
// registry.rs - serde shape of references/registry.md, field names verbatim
pub struct Registry { pub version: u32, pub wiki: WikiBlock, pub sources: Sources, pub module: Option<String>,
                      pub inputs: Vec<Input>, pub stages: Stages, pub ledger: Vec<String> }
pub struct WikiBlock { pub organization: String, pub project: String, pub wiki: String,
                       pub feature_path: String, pub feature_id: i64 }
pub struct PageRec { pub path: String, pub version: Option<String>, pub sha: Option<String> }
pub struct AttRec { pub name: Option<String>, pub n: u32, pub sha: Option<String> }
pub struct Stage { pub state: String, pub stale: Option<String>, pub task: Option<i32>,
                   pub pages: BTreeMap<String, PageRec>, pub attachments: BTreeMap<String, AttRec> }
pub struct Upload { pub state: String, pub pbi: Option<i32>, pub cases: BTreeMap<String, i64>,
                    #[serde(default)] pub queued: BTreeMap<String, String> } // case id -> queued file (TCM addition)
pub fn new_registry(wiki: WikiBlock) -> Registry;
pub fn load(dir: &Path) -> Result<Option<Registry>, String>;
pub fn save(dir: &Path, reg: &mut Registry) -> Result<(), String>;    // refresh() first, atomic write, pretty, trailing "\n"
pub fn log(reg: &mut Registry, text: &str, today: &str);
pub fn text_sha(text: &str) -> String;     // sha256 hex of text with "\r\n" -> "\n"
pub fn file_sha(path: &Path) -> Result<String, String>; // .md via text_sha, else raw bytes
pub fn refresh(dir: &Path, reg: &mut Registry);
pub fn next_step(reg: &Registry) -> Option<&'static str>;
pub fn blocked(reg: &Registry) -> BTreeMap<&'static str, String>;
pub fn status(dir: &Path, reg: &mut Registry) -> serde_json::Value; // workspace.py status(), plus "workspace": abs path
pub fn read_cases(dir: &Path) -> Result<(Option<serde_json::Value>, Vec<serde_json::Value>), String>;
pub fn known_ids(reg: &Registry, cases: &[serde_json::Value]) -> BTreeMap<String, i64>;
```
- Upload deviates from the Python: TCM keeps no `plan` / `suite`, because TCM's own upload owns them. The `queued` map is added. `registry.md`'s plan and suite fields are written as `null` for shape compatibility: keep `pub plan: Option<serde_json::Value>, pub suite: Option<serde_json::Value>`, always `None`.
- The state rules are `refresh` / `local_changed` / `can_run` / `next_step` of workspace.py, with the same strings:
  - `"the test analysis is {state}: publish it first"`;
  - `"nothing: every stage is published"`.

**Steps:**
- [ ] Write failing tests (tempdir):
  - `new_is_pending`: a fresh registry with empty folders has the states pending/pending/pending, `next=="analysis"`, and `blocked` has design and upload.
  - `drafted_then_published`: write `test-analysis/test-analysis.md`, and the state is `drafted`. Record its `PageRec{sha: file_sha}` in `stages.analysis.pages`, and the state is `published`. Set `stale=Some("x")`, and the state is `stale`.
  - `crlf_is_the_same_page`: `text_sha("a\r\nb") == text_sha("a\nb")`.
  - `upload_states`: test-cases.json with 2 cases gives `pending` with no ids, `stale` with one id in the `ado` field, and `done` with both (one from the registry, one from the file).
  - `round_trip_json_shape`: `save` then `load` round-trips. The saved JSON has the top-level keys in the order `version, wiki, sources, module, inputs, stages, ledger`.
  - `feature_name_check`: `valid_feature("doc-upload")` is true; `"../x"`, `"A"`, `"a--b"`, `""` and `"a/b"` are false.
- [ ] Run `cargo test --test suite skill_workspace_registry::`. It fails.
- [ ] Implement.
- [ ] Run. It passes.
- [ ] Commit: `feat(v2): skill workspace registry and stage states`.

## Task 13: wiki links on the way up and down

**Files:**
- Create: `src-tauri/src/skills/workspace/links.rs`
- Test: `src-tauri/tests/suite/skill_workspace_links.rs`

**Interfaces (produces):** the ports of `workspace.py`:
```rust
pub const FOOTER: &str = "\n---\n\nData files: ";
pub fn page_path(feature_path: &str, parent: &str, title: Option<&str>) -> String;
pub fn page_link(path: &str) -> String;          // space -> "-", "-" -> "%2D", quote(safe="%-._~")
pub fn page_url(w: &WikiBlock, path: &str) -> String;
pub fn attachment_name(feature_id: i64, local: &str, n: u32) -> String;  // F<id>-<stem>-v<n><ext>
pub fn attachment_link(name: &str) -> String;    // "/.attachments/" + quote(name, safe="")
pub fn to_wiki(text: &str, page_links: &BTreeMap<String, String>, names: &BTreeMap<String, String>,
               data_files: &[String]) -> String;
pub fn from_wiki(text: &str, feature_id: i64, page_links: &BTreeMap<String, String>)
    -> (String, BTreeMap<String, (String, u32)>);
pub fn unknown_links(text: &str, known: &BTreeSet<String>) -> Vec<String>;
pub fn stage_page_links(feature_path: &str, s: &StageSpec) -> BTreeMap<String, String>;
```
- `LINK` is `\]\(([^)\s]+)\)`.
- The attachment pattern is `/\.attachments/(F<id>-([^)\s]+?)-v(\d+)(\.[A-Za-z0-9]+))(?=[)\s]|$)`. It uses lookahead, which Rust regex lacks. Match without the lookahead, then check that the next char is `)`, whitespace or the end of the text. Because the `+?` is lazy, iterate over candidate `-v` positions so the result equals Python's.
- `quote` / `unquote` follow `urllib.parse` (UTF-8 percent-encoding; the unreserved set is `A-Za-z0-9_.-~` plus `safe`).

**Steps:**
- [ ] Write failing tests:
  - `page_link`: `/F/Test Analysis/Questions and answers` gives `/F/Test-Analysis/Questions-and-answers`, and `/A-B c` gives `/A%252D-B-c`. Before pinning, confirm both with `python -I -c` calling `workspace.page_link` in `<ZIP>`. Python's `quote` keeps `%` (it is in `safe`), so `-` becomes the literal `%2D`; pin whatever Python prints.
  - `up_rewrites`: `![User journeys](journeys.svg)` with names `{journeys.svg: F1234-journeys-v2.svg}` gives `![User journeys](/.attachments/F1234-journeys-v2.svg)`. `[questions-and-answers.md](questions-and-answers.md)` gives the page link. `data_files=["journeys.json"]` appends `\n---\n\nData files: [journeys.json](/.attachments/F1234-journeys-v1.json)\n`.
  - `round_trip`: for the two analysis pages with an svg and a json attachment, `from_wiki(to_wiki(x))` equals `x` for each page. The found map is `{journeys.svg: ("F1234-journeys-v2.svg",2), journeys.json: (…,1)}`. This is the property `wiki-layout.md` promises.
  - `other_features_attachment_left`: `/.attachments/F999-journeys-v1.svg` is not rewritten for feature 1234.
  - `unknown_links`: `[x](notes.md)` is reported; `http://`, `#a` and `/abs` are not.
- [ ] Run. It fails.
- [ ] Implement.
- [ ] Run. It passes.
- [ ] Commit: `feat(v2): skill workspace link rewriting, round-trip tested`.

## Task 14: `skill_setup` and `skill_status`

**Files:**
- Create: `src-tauri/src/skills/workspace/setup.rs` (pure plan and apply), `src-tauri/src/skills/workspace/setup_read.rs` (the async snapshot)
- Test: `src-tauri/tests/suite/skill_setup.rs`

**Interfaces (produces):**
```rust
pub struct Snapshot { pub feature: VersionedPage, pub tree: TreeNode,
                      pub inputs: Vec<(String /*kind*/, VersionedPage, usize /*deeper pages*/ )>,
                      pub stage_pages: BTreeMap<&'static str, BTreeMap<String /*file*/, VersionedPage>> }
pub async fn read_snapshot(c: &AdoClient, w: &WikiRef, feature_path: &str) -> Result<Snapshot, String>;
pub enum Prefer { Wiki, Local }
pub struct SetupPlan { pub actions: BTreeMap<&'static str, String>, // "download","keep","in sync","adopt","conflict","keep local","nothing on the wiki"
                       pub fetch: Vec<(String /*stage folder file*/, String /*attachment name*/)>,
                       pub notes: Vec<String>, pub inputs_changed: bool }
pub fn plan_setup(dir: &Path, reg: &Registry, snap: &Snapshot, prefer: Option<Prefer>) -> Result<SetupPlan, String>;
pub fn apply_setup(dir: &Path, reg: &mut Registry, snap: &Snapshot, plan: &SetupPlan,
                   fetched: &BTreeMap<String, Vec<u8>>, today: &str) -> Result<serde_json::Value, String>;
pub async fn skill_setup(c: &AdoClient, org: &str, project: &str, body: &str) -> (u16, String);
pub async fn skill_status(c: Option<&AdoClient>, target: &str) -> (u16, String); // ?feature=&check_wiki=true
```
- `skill_setup` body: `{"wiki_page": "<URL or /path>", "wiki": "<name, with a path>", "prefer": "wiki"|"local", "feature": "<existing workspace, to refresh>"}`. Either `wiki_page` or `feature` is required.
- The port of `sync_inputs`:
  - `Requirement` / `Solution` are found by case-insensitive name prefix among the feature's sub-pages;
  - a missing Requirement gives `The feature page has no Requirement sub-page`;
  - a missing Solution gives requirement-only mode;
  - a page with no sub-pages is the one document;
  - empty documents are left out with a note, and so are deeper pages and pictures;
  - each document is saved as `requirement/<safe_name(leaf)>.md`;
  - a document gone from the wiki is removed locally with a note;
  - a changed version marks every stage that has pages as stale, with the reason `"a requirement or solution page changed on the wiki"`.
- The port of `sync_stage`: the local × wiki table in `registry.md`, `prefer`, attachments of this feature only, and the version bookkeeping for "keep local".
- `cmd_setup`:
  - refuses `This workspace belongs to {old}: use another folder for {new}`;
  - the ledger line `setup: workspace created|refreshed from <path>`;
  - adopts `ado` ids from test-cases.json;
  - answers `status + {documents, wiki_sync, notes, conflicts?}`;
  - adds `"workspace": "<abs path>"` and `"feature": "<folder name>"`.
- After a save, `skills::events::workspace_changed(feature)`.
- The folder name follows ruling 4.
- `skill_status(check_wiki)` reads only versions (`content=false`) and adds `wiki_changed`. With `check_wiki` and no client, it answers 503 `sign in to Test Case Manager first`.

**Steps:**
- [ ] Write failing tests.
  - Pure, tempdir plus hand-built `Snapshot`s:
    - `first_setup_downloads_inputs`: Requirement with 2 sub-pages and no Solution writes `requirement/Doc A.md` and `requirement/Doc B.md`. The registry has 2 inputs with versions, `requirement_only==true` and `next=="analysis"`.
    - `requirement_missing_stops`: gives `Err("The feature page has no Requirement sub-page")`, and no folder is created.
    - `prefix_match`: `Requirements` and `Solution Design` match, in any case.
    - `changed_input_marks_stale`: a second setup where Doc A has a new version and the analysis is already published gives `stages.analysis.state=="stale"`, plus a note.
    - `conflict_table`: all four rows of registry.md's "A later setup" table, each asserting the action string and that nothing was overwritten on `conflict`.
    - `prefer_wiki_downloads`, and `prefer_local_keeps_files_and_records_versions` (the stage reads `drafted`).
    - `other_workspace_refused`: a registry for `/X` and setup for `/Y` gives the exact refusal.
  - Wiremock end-to-end:
    - `skill_setup_route`: tree, pages and ETags mocked; the answer has `workspace`, `documents` and `wiki_sync`, and `phx-test-case-generation.json` exists. No request in the mock log uses PUT, PATCH, POST or DELETE.
- [ ] Run `cargo test --test suite skill_setup::`. It fails.
- [ ] Implement.
- [ ] Run. It passes.
- [ ] Commit: `feat(v2): skill_setup and skill_status - documents down from the wiki, versions kept`.

## Task 15: publish: the dry-run plan and the task comment

**Files:**
- Create: `src-tauri/src/skills/workspace/publish_plan.rs`, `src-tauri/src/skills/workspace/comment.rs`
- Test: `src-tauri/tests/suite/skill_publish.rs`

**Interfaces (produces):**
```rust
pub struct Current { pub pages: BTreeMap<String /*path*/, Option<VersionedPage>>, pub parent_exists: bool,
                     pub task: Option<WorkItemBrief> }
pub struct PublishPlan { pub stage: &'static str, pub names: BTreeMap<String, String>,
                         pub uploads: Vec<(String, u32)>, pub pages: Vec<PagePlan>,
                         pub parent: (String, bool /*exists*/), pub data_files: Vec<String>,
                         pub loose: Vec<String>, pub comment: Option<(i32, Vec<(String, String)>)>,
                         pub changed: bool }
pub struct PagePlan { pub file: String, pub path: String, pub version: Option<String>,
                      pub action: &'static str /*create|update|unchanged*/, pub new_text: String }
/// The paths `read_current` must read, from the files on disk.
pub fn paths_to_read(dir: &Path, reg: &Registry, stage: &StageSpec) -> Result<Vec<String>, String>;
pub fn plan_publish(dir: &Path, reg: &Registry, stage: &StageSpec, cur: &Current) -> Result<PublishPlan, String>;
pub fn dry_run_json(p: &PublishPlan) -> serde_json::Value;  // workspace.py's dry-run shape, "dry_run": true
pub fn comment_lines(dir: &Path, stage: &StageSpec, urls: &[(String, String)]) -> Vec<(String, String)>; // (text, html)
pub fn comment_html(lines: &[(String, String)]) -> String;  // "<p>…</p>" per line
```
Port `cmd_publish` up to `if not a.yes`:
- the block check: `Cannot publish the test design: the test analysis is drafted: publish it first`;
- `Nothing to publish: test-analysis holds no page`;
- names kept for unchanged bytes, and `n+1` for changed ones;
- a version moved since the record gives `Err("<path> changed on the wiki since it was read: run skill_setup first")`;
- `unchanged` when the wiki text equals the new text and nothing uploads.

`changed` is false exactly when every page is `unchanged` and every attachment is `keep`. The comment text follows `references/comments.md`:
- `Open questions: N of M.` from `test-analysis.md`;
- `Test cases: 12 (7 positive, 5 negative).`, counted by type in file order.

**Steps:**
- [ ] Write failing tests (tempdir and a hand-built `Current`):
  - `first_publish_plans_creates`: the analysis with an svg and a json gives two attachments with action `upload`, named `F1234-journeys-v1.svg` and `F1234-journeys-v1.json`; two pages with action `create`; and the parent `create`. The json is not shown on any page, so it goes in the footer of the first page.
  - `unchanged_svg_keeps_name`: the record's sha equals the file gives the name from the record and no upload.
  - `changed_svg_bumps_n`: a record with `n=2` and a changed file gives `F1234-journeys-v3.svg`.
  - `moved_version_refused`: `Current` gives a page version that differs from the record, and the Err text contains `changed on the wiki since it was read`.
  - `nothing_changed`: `changed==false`, and every page is `unchanged`.
  - `design_blocked_until_analysis_published`: gives the exact block sentence.
  - `comment_text_analysis`: test-analysis.md containing `Open questions: 2 of 3` gives these lines:
    ```
    Test analysis uploaded to the wiki.
    Pages: Test analysis: <url>, Questions and answers: <url>
    Open questions: 2 of 3.
    ```
    The html lines wrap the names in `<a href="…">…</a>`, escaped.
  - `comment_text_design`: with 7 positive and 5 negative cases the last line is `Test cases: 12 (7 positive, 5 negative).`
- [ ] Run `cargo test --test suite skill_publish::`. It fails.
- [ ] Implement.
- [ ] Run. It passes.
- [ ] Commit: `feat(v2): skill_publish dry-run plan and the task comment text`.

## Task 16: publish: confirm in TCM, then write

**Files:**
- Create: `src-tauri/src/skills/workspace/publish.rs`
- Test: `skill_publish.rs`

**Interfaces:**
- Consumes:
  - `ask::ask` and `PUBLISH_CONFIRM_SECS` (Task 2);
  - `put_wiki_page` / `put_wiki_attachment` / `post_work_item_comment` (Task 11);
  - `plan_publish` (Task 15);
  - `wiki_page_versioned` / `work_item_brief` (Task 10).
- Produces:
  ```rust
  pub async fn skill_publish(c: &AdoClient, body: &str) -> (u16, String); // {"feature","stage":"analysis"|"design","task"?:int}
  pub async fn skill_publish_with(c: &AdoClient, body: &str, confirm: std::time::Duration) -> (u16, String); // tests
  pub async fn execute(c: &AdoClient, dir: &Path, reg: &mut Registry, plan: &PublishPlan, today: &str) -> Result<serde_json::Value, String>;
  ```

**Flow:**
1. Read `Current` with `wiki_page_versioned` for each path, the parent with `content=false`, and the task brief.
2. `plan_publish`.
3. If `!changed` and the stage is not stale, answer 200 `{"dry_run":true,…,"sent":false,"note":"Nothing is new: every page and file is as the wiki holds it."}`. No question is asked.
4. Otherwise, raise `ask(NewAsk{kind: Publish, title: "Upload the test analysis to the wiki?" | "Upload the test design to the wiki?", text: <one line per page, attachment and the comment>, payload: dry_run_json, files: [stage files]}, confirm)`. For a stale stage with no change, the title is `Nothing changed here. Mark the stage as up to date?`.
5. On `TimedOut`, `Busy` or `yes:false`, answer 200 with the dry run, `"sent": false` and `"answer": "no"|"timed_out"|"busy"`. Nothing is written.
6. On yes, `execute`, in workspace.py's order:
   - attachments first, each retried on `NameTaken` with `n+1`, up to `MAX_ATTACHMENT_TRIES`, recording `AttRec` as each lands;
   - attachment records for files that are gone are dropped;
   - the parent index page if it is missing (`"{what} for this feature, written by the phx-test-case-generation command.\n\n- [title](link)…\n"`);
   - each page: when its text is unchanged, keep its version; otherwise `put_wiki_page` with the version read, and record the new version;
   - `stale = None`;
   - publishing the analysis with a write marks the design `stale` (`"the test analysis was published again"`);
   - the ledger;
   - then the comment, only when a task was given and every write succeeded.
7. The registry is saved in a `finally`-equivalent: save on every exit path after the first write. A failed write answers 502 with `WikiWriteError`'s Display. Records already made stay.

The answer on success is `{"stage","published":[{"page","url"}],"changed","comment_id"?,"status"}`, and `workspace_changed(feature)` fires.

**Steps:**
- [ ] Write failing wiremock tests (`serial::skill_ask()`, the confirm duration in ms):
  - `no_answer_writes_nothing`: confirm 50 ms with nobody answering gives `"sent":false` and `"answer":"timed_out"`. The mock server received 0 PUT and 0 POST.
  - `no_writes_nothing`: a spawned task answers `yes:false`. No PUT, and the registry is unchanged.
  - `yes_writes_in_order`: a spawned task waits for `pending()` and answers yes. The mock log order is: PUT attachments (svg, json), PUT parent page, PUT page 1 (no If-Match), PUT page 2, POST comment. The registry records the new versions and names, and `stages.analysis.state=="published"`.
  - `name_taken_retries`: the first attachment PUT returns 409, then 201. The recorded name is `F1234-journeys-v2.svg`.
  - `moved_on_put_stops_before_comment`: the page PUT returns 412. The answer is 502 containing `changed on the wiki since it was read`. No comment POST is made, and the attachment records are saved.
  - `nothing_new_asks_nothing`: no question is raised (`pending()` stays `None`), and there are 0 writes.
- [ ] Run. It fails.
- [ ] Implement.
- [ ] Run. It passes.
- [ ] Commit: `feat(v2): skill_publish - the person's yes in TCM, then attachments, pages and the comment`.

## Task 17: `skill_upload`: test-cases.json to TCM's queue, then the ids back

**Files:**
- Create: `src-tauri/src/skills/workspace/upload_map.rs` (pure mapping), `src-tauri/src/skills/workspace/upload.rs` (route logic)
- Modify: `src-tauri/src/ai_bridge/mod.rs` (make `announce_intake_path` `pub(crate)`)
- Test: `src-tauri/tests/suite/skill_upload.rs`

**Interfaces (produces):**
```rust
// upload_map.rs - ports of case_tags / prerequisites / case_priority (references/test-cases.md)
pub fn case_tags(case: &serde_json::Value, pbi: i32, slug: Option<&str>, module: &str) -> Vec<String>;
pub fn preconditions_text(common: &[serde_json::Value], own: &[serde_json::Value]) -> String; // SOURCE_AT_END stripped, blank dropped, joined "\n"
pub fn case_priority(case: &serde_json::Value) -> Option<i64>;      // 1|2|3 integers only
pub fn import_json(spec: &serde_json::Value, cases: &[&serde_json::Value], pbi: i32, module: &str) -> String;
// upload.rs
pub async fn skill_upload(ctx: &BridgeContext, c: &AdoClient, body: &str) -> (u16, String); // {"feature","pbi":int,"module"?}
pub fn ado_ids_text(cases: &[serde_json::Value], ids: &BTreeMap<String, i64>) -> String;     // "TC01=41871, TC02=41872"
pub const SELECT_PBI_FIRST: &str = "Select PBI {pbi} in Test Case Manager first: the queue that receives these cases is the selected PBI's. Then call skill_upload again.";
pub const MODULE_NEEDED: &str = "The Module is needed: call skill_upload again with module, written exactly as Azure DevOps lists it.";
```
- The import entry for one case. It never carries `id`, `test_case_id` or `work_item_id`:
  ```json
  {"title": "...", "priority": 2, "tags": "regression; To Be Automated; 144816; document-upload; Leave Management",
   "module": "Leave Management", "preconditions": "line 1\nline 2",
   "steps": [{"action": "<do>", "expected": "<expect>"}],
   "reviewer_notes": "From the test design: TC01. <scenario>"}
  ```
  `priority` is left out when `case_priority` is `None`. The wrapper is `{"test_cases":[…]}`.
- Flow:
  - Check the design is `published`, or give the block sentence.
  - Check there are cases.
  - The module comes from the arg or the registry; save it to the registry, or answer `MODULE_NEEDED`.
  - `reg.upload.pbi`, when set, must equal `pbi`: `"This workspace's test cases were uploaded for PBI {old}: use that PBI"`.
  - `ctx.current_pbi.id == pbi`, or 409 with `SELECT_PBI_FIRST`.
  - Read `get_pbi_test_cases(org, pbi)`. Adopt ids by normalised title (trim, lowercase), as `cmd_upload` does, and save them.
  - `todo` = the cases with no id and not queued in an earlier call whose file still exists.
  - With `todo` non-empty: write `<ws>/upload/pbi-<pbi>.json` (only the todo cases), record `queued`, call `announce_intake_path(abs path)` and `workspace_changed`. Answer `{"queued": n, "file": "<abs path>", "next": "Ask the person to open Import Test Cases, review these cases and upload them; then call skill_upload again for the ids.", "ado_ids_text": "<partial>"}`.
  - With every case holding an id: answer `{"done": true, "ado_ids": {…}, "ado_ids_text": "…", "status": …}`, and clear `queued`.

**Steps:**
- [ ] Write failing tests:
  - `mapping_survives_the_real_importer`: build `import_json` for the design example's first two cases with pbi 144816 and module `Leave Management`, then run it through `v2_lib::import_parser::parse_json_text`. There are no errors, and each `TestCase` has:
    - the same `title`;
    - `priority == Some(<case priority>)`;
    - `tags` starting with the case's own tags, then `144816`, the slug and `Leave Management`;
    - `module_value=="Leave Management"`;
    - `preconditions` equal to the common preconditions then the own ones, joined with `\n` and with a trailing `(Code …)` stripped;
    - `steps.len()` equal to the case's steps, step 1's action equal to `do` and expected equal to `expect`;
    - `update_id == None`.
  - `tags_sanitised`: a tag `"a;b,c"` becomes `"a b c"`, and duplicates are removed in order.
  - `wrong_pbi_selected`: `ctx.current_pbi = 1` with `pbi = 2` gives 409 `SELECT_PBI_FIRST` with 2, and no file is written.
  - `queues_then_returns_ids` (wiremock `get_pbi_test_cases`):
    - The first call (PBI with no linked cases) writes the file with 2 cases and gives `queued==2`.
    - The second call (mock now returns the two titles with ids 41871 and 41872) gives `done==true` and `ado_ids_text=="TC01=41871, TC02=41872"`, with the registry `upload.cases` recorded and the `upload` state `done`.
  - `ado_ids_text_follows_file_order`.
- [ ] Run `cargo test --test suite skill_upload::`. It fails.
- [ ] Implement.
- [ ] Run. It passes. Also run `cargo test --test suite import_parser::` (unchanged).
- [ ] Commit: `feat(v2): skill_upload - the design's cases into the PBI's queue, ADO ids back by title`.

## Task 18: `get_skill`: the skill text and the TCM preamble

**Files:**
- Create: `src-tauri/src/skills/skill_text.rs`
- Test: `src-tauri/tests/suite/skill_text.rs`

**Interfaces:**
- Consumes: `skills::installed_in`, `runtime::library_root`, `SkillManifest`, `skills::list_installed`-equivalent over the library root (Phase 1; if it needs an app, add `list_installed_in(root)` beside it, as Task 1 did).
- Produces:
  ```rust
  pub const SKILL_TEXT_CAP: usize = 512 * 1024;
  pub fn preamble(manifest: &SkillManifest) -> String;
  pub fn skill_text(library_root: &Path, name: &str) -> (u16, String);
  ```
- The preamble is generated, never hand-written per skill:
  ```
  # Running this skill in Test Case Manager

  In TCM, do not run these scripts; call these tools instead:
  - `scripts/workspace.py setup` -> `skill_setup`
  ...
  The workspace is a TCM folder: pass `feature` (the name skill_setup returned) wherever the skill says --dir; write the skills' files under the `workspace` path skill_setup returned.
  Ask the person in TCM, not in the chat: call `ask_user` for these steps: review -> review_panel, confirm -> confirm_dialog, ...
  `skill_publish` asks for the yes in TCM itself; never ask for that yes in the chat.

  ---
  ```
  - The lines follow `replaces` (BTreeMap order) and `ui`.
- `skill_text` answers JSON `{"name","preamble","skill_md","references":[{"file":"references/registry.md","text":…}],"uses":[…]}`.
  - `references` holds every `.md` under `references/` and `templates/`, sorted by path, and never anything under `scripts/`.
  - A skill with no manifest takes its preamble from the installed manifest whose `uses` names it. With none, the answer carries `"preamble": ""` and `"note": "This skill has no TCM tool map."`.
  - Not installed gives 404 `The skill {name} is not installed in Test Case Manager: install it from Settings → Experimental → Skills.`
  - Over the cap gives 413 `The skill's files are larger than Test Case Manager hands to an assistant.`
- Also assert that `KNOWN_TOOLS` (Phase 1) contains every Phase 2 tool and `get_current_pbi`. If it does not, add them there (allowed: "add, never rename").

**Steps:**
- [ ] Write failing tests (tempdir library, laid out by Phase 1's installer or helper):
  - `preamble_lists_replaces_in_order`: the manifest example from the spec gives a preamble containing `- \`scripts/flowkit.py\` -> \`draw_journeys\``, in BTreeMap order.
  - `references_only_md_never_scripts`: `scripts/workspace.py` is not in `references`; `references/registry.md` and `templates/test-analysis.md` are.
  - `used_skill_gets_hosts_preamble`: `phx-test-analysis`, which has no tcm.json, gets the host's preamble.
  - `not_installed_404`, `cap_413`.
  - `known_tools_cover_phase2`.
- [ ] Run `cargo test --test suite skill_text::`. It fails.
- [ ] Implement.
- [ ] Run. It passes.
- [ ] Commit: `feat(v2): get_skill - the installed skill text with a TCM preamble from its tool map`.

## Task 19: gating: experimental tools in the app, the proxy and the bridge

**Files:**
- Modify:
  - `src-tauri/src/ai_tools.rs` (`EXPERIMENTAL_TOOLS`, `with_experimental`, `effective_disabled`);
  - `src-tauri/src/mcp/policy.rs` (`tool_policy_from`, `refusal_text_for`);
  - `src-tauri/src/mcp/dispatch.rs` (`tools_reply_or_saved_simple` saved answer: `"experimental": false`);
  - `src-tauri/src/ai_bridge/mod.rs` (`/tools` answer, `experimental_guard_for`, call in `route_as`).
- Modify tests that assert exact `off` lists from `tool_policy_from`, found with `grep -n "tool_policy_from(" src-tauri/tests/suite/*.rs`. Known ones: `tcm_mcp.rs::the_proxy_takes_the_modules_from_the_app` and `an_older_absent_or_confused_app_offers_no_module_tools`. Add `"experimental":true` to answers whose expectation has no skill tools, or extend the expected list with `EXPERIMENTAL_TOOLS` where the answer is a failure. Do not weaken any other assertion.
- Test: `src-tauri/tests/suite/skill_gating.rs`

**Interfaces (produces):**
```rust
// ai_tools.rs
pub const EXPERIMENTAL_TOOLS: &[&str] = &["get_skill", "skill_setup", "skill_status", "draw_journeys",
    "draw_test_design", "skill_publish", "skill_upload", "ask_user"];
pub fn with_experimental(mut off: Vec<String>, offered: bool) -> Vec<String>; // appends EXPERIMENTAL_TOOLS (no dupes) when !offered
// effective_disabled(disabled) becomes with_experimental(effective_disabled_under(..), crate::experimental::tools_offered())
// ai_bridge/mod.rs
pub const EXPERIMENTAL_OFF: &str = "This is part of Experimental features, which are off in Test Case Manager (Settings → General) or hidden by Basic mode.";
pub fn experimental_guard_for(path: &str, offered: bool) -> Option<(u16, String)>; // path starts with "/skills/" && !offered -> (404, EXPERIMENTAL_OFF)
// mcp/policy.rs: in tool_policy_from, after the network block:
//   if answer["experimental"] != Some(true) { push every EXPERIMENTAL_TOOLS not already in off }
// refusal_text_for: EXPERIMENTAL_TOOLS.contains(name) -> format!("The `{name}` tool is not available: {}", EXPERIMENTAL_OFF_TAIL)
pub const EXPERIMENTAL_OFF_TAIL: &str = "Experimental features are off in Test Case Manager (Settings → General), or Basic mode is on.";
```
- The `/tools` answer gains `"experimental": crate::experimental::tools_offered()`.
- `route_as` calls `experimental_guard_for(path, crate::experimental::tools_offered())` right after `module_guard`.
- `smells_like_a_write` is untouched. Every skill route name must read as no write (test below).

**Steps:**
- [ ] Write failing tests:
  - `every_skill_tool_is_off_unless_the_answer_says_experimental`: `tool_policy_from` over the answers
    - `{"disabled":[],"modules":[],"experimental":false}`,
    - `{"disabled":[]}`,
    - `Ok((503,…))`,
    - `Err(..)`,
    - the saved answer from `tools_reply_or_saved_simple(Err(..), Some((all, false)), false)`

    has `off` containing all 8 tools in each case. `{"disabled":[],"modules":[],"experimental":true}` has none of them in `off`.
  - `the_list_hides_them`: `tools_list(off, …)` with that `off` names none of the 8 (`mcp::tools_list`).
  - `call_refused_with_the_sentence`: `refusal_text_for("skill_publish", &BTreeSet::new(), false)` equals ``"The `skill_publish` tool is not available: " + EXPERIMENTAL_OFF_TAIL``.
  - `guard`: `experimental_guard_for("/skills/setup", false) == Some((404, EXPERIMENTAL_OFF.into()))`; `experimental_guard_for("/skills/setup", true) == None`; `experimental_guard_for("/wiki-page", false) == None`.
  - `route_refuses_while_off`: take `serial::app_settings()`, with experimental at its default (false). `route(&ctx(), None, "POST", "/skills/publish", "{}", "1")` gives `(404, EXPERIMENTAL_OFF)`.
  - `tools_answer_says_experimental`: take `serial::app_settings()`, init settings in a tempdir as `tests/suite/app_settings.rs` does, set `experimental = true` via `app_settings::update`, with Basic mode off. The `GET /tools` answer has `"experimental": true`. With `simple_mode` on, it is `false`. Restore afterwards.
  - `no_skill_route_smells_like_a_write`: for each of `/skills/get`, `/skills/setup`, `/skills/status`, `/skills/draw-journeys`, `/skills/draw-test-design`, `/skills/publish`, `/skills/upload` and `/skills/ask`, `!smells_like_a_write("POST", p)` and `!smells_like_a_write("GET", p)`.
  - `with_experimental_no_dupes`.
- [ ] Run `cargo test --test suite skill_gating::`. It fails.
- [ ] Implement. Update the existing exact-list tests as described.
- [ ] Run `skill_gating::`, `tcm_mcp::`, `ai_tools::`, `simple_bridge::` and `seeder_tools::`, one at a time. All pass.
- [ ] Commit: `feat(v2): skill tools and /skills/ routes hidden unless Experimental is on and Basic mode off`.

## Task 20: catalogue, dispatch and the TypeScript mirror

**Files:**
- Create: `src-tauri/src/mcp/skill_tools.rs` (entries built apart, as `seeder_tool_entries` is: the main literal is at the macro recursion limit)
- Modify:
  - `src-tauri/src/mcp/mod.rs`;
  - `src-tauri/src/mcp/catalogue.rs` (`list.extend(skill_tool_entries())`);
  - `src-tauri/src/mcp/dispatch.rs` (8 arms, placed before the `other if [...create...]` fallback);
  - `src/lib/mcpTools.ts` (`EXPERIMENTAL_TOOLS`, 8 `MCP_TOOLS` rows, `toolShown` hides them while `!isExperimental()`);
  - `tests/lib/mcpTools.test.ts`.
- Test: `src-tauri/tests/suite/skill_tools.rs`

**Interfaces.** Tool schemas (`schema(props, required)`):
- `get_skill {name: string}` → `GET /skills/get?name=`
- `skill_setup {wiki_page?: string, wiki?: string, feature?: string, prefer?: "wiki"|"local"}` → `POST /skills/setup` (body = args)
- `skill_status {feature: string, check_wiki?: boolean}` → `GET /skills/status?feature=&check_wiki=true`
- `draw_journeys {feature: string, json?: string}` → `POST /skills/draw-journeys`
- `draw_test_design {feature: string, json?: string, pages?: boolean}` → `POST /skills/draw-test-design`
- `skill_publish {feature: string, stage: "analysis"|"design", task?: integer}` → `POST /skills/publish`
- `skill_upload {feature: string, pbi: integer, module?: string}` → `POST /skills/upload`
- `ask_user {kind: "review"|"confirm", title: string, text?: string, files?: string[], feature?: string}` → `POST /skills/ask`

**Descriptions** (plain, each states its write and its gate):
- `skill_publish`: "…Shows the person a dry run in Test Case Manager and writes to the wiki only after their yes there. Never ask for that yes in the chat."
- `skill_upload`: "…Puts the cases into the selected PBI's queue in Test Case Manager; the person reviews and uploads them there. Call again after they uploaded to get the ADO ids."
- `ask_user`: "…Waits up to 4 minutes for the person's answer in Test Case Manager."

**Dispatch:** query values through `urlencoding::encode`. Bodies are `args.to_string()`. No arm builds a path from an argument beyond the encoded query. Notes:
- `skill_upload` contains none of `create, update, delete, edit, remove, submit`, so the fallback would never refuse it. The explicit arm still comes first.
- `with_agent_property` does not add `agent` to skill tools.

**Steps:**
- [ ] Write failing Rust tests:
  - `catalogue_has_the_eight`: `mcp::all_tool_names()` contains each of `EXPERIMENTAL_TOOLS`, and each schema's `required` is as listed above.
  - `dispatch_routes` (a fake `BridgeCall` that records `(method, target, body)` and answers `Ok((200,"{}"))`, called with `/tools` answered `{"disabled":[],"modules":[],"experimental":true}`):
    - `get_skill{name:"a b"}` gives `("GET","/skills/get?name=a%20b","")`;
    - `skill_status{feature:"x",check_wiki:true}` gives `("GET","/skills/status?feature=x&check_wiki=true","")`;
    - `skill_publish{…}` gives `("POST","/skills/publish",<args json>)`, and the same for the others.
  - `dispatch_refuses_while_off`: with `/tools` answering no experimental, `skill_upload` gives `isError` with the Task 19 refusal, and the fake records no call besides `/tools`.
- [ ] Write failing vitest cases in `tests/lib/mcpTools.test.ts`:
  - `extractList("EXPERIMENTAL_TOOLS")` equals `[...EXPERIMENTAL_TOOLS]`;
  - each tool has an `MCP_TOOLS` row;
  - `toolShown("get_skill")` is false while experimental is off and true when on, using Phase 1's experimental store setter as its own tests do;
  - `moduleOfTool` is `null` for all 8.
- [ ] Run `cargo test --test suite skill_tools::`, then `npx vitest run tests/lib/mcpTools.test.ts`. Both fail.
- [ ] Implement.
- [ ] Run both, then `cargo test --test suite tcm_mcp::` (the name mirror), then `npx tsc --noEmit`. All pass.
- [ ] Commit: `feat(v2): the eight skill tools in the catalogue, dispatch and the TS mirror`.

## Task 21: `ai_bridge/skill_routes.rs`: wire the routes to the handlers

**Files:**
- Create: `src-tauri/src/ai_bridge/skill_routes.rs`
- Modify: `src-tauri/src/ai_bridge/mod.rs` (`mod skill_routes; use self::skill_routes::*;` plus 8 arms before `_ if smells_like_a_write`)
- Test: `src-tauri/tests/suite/skill_routes.rs`

**Interfaces (produces):**
```rust
pub(crate) async fn skills_get(target: &str) -> (u16, String);
pub(crate) async fn skills_setup(ctx: &BridgeContext, client: Option<&AdoClient>, body: &str) -> (u16, String);
pub(crate) async fn skills_status(client: Option<&AdoClient>, target: &str) -> (u16, String);
pub(crate) fn skills_draw_journeys(body: &str) -> (u16, String);
pub(crate) fn skills_draw_test_design(body: &str) -> (u16, String);
pub(crate) async fn skills_publish(client: Option<&AdoClient>, body: &str) -> (u16, String);
pub(crate) async fn skills_upload(ctx: &BridgeContext, client: Option<&AdoClient>, body: &str) -> (u16, String);
pub(crate) async fn skills_ask(body: &str) -> (u16, String); // ASK_TIMEOUT_SECS
```
- Each handler:
  - parses its body (400 `"the body must be a JSON object"` otherwise);
  - checks `feature` with `valid_feature` (400 `"feature is the workspace name skill_setup returned"`);
  - resolves the dir with `feature_dir`;
  - for `ask`, checks each `files` entry exists inside the workspace (canonicalised, `workspace::is_inside`).
- An ADO-backed handler with `client == None` answers 503 `sign in to Test Case Manager first`, the bridge's existing sentence.
- `skills_ask` maps the outcome to:
  - `Answered` → 200 `{"answered":true,"yes":…,"text":…}`;
  - `TimedOut` → 200 `{"answered":false,"reason":TIMED_OUT}`;
  - `Busy` → 409 `BUSY`.
- The arms:
  - `("GET","/skills/get")`, `("POST","/skills/setup")`, `("GET","/skills/status")`;
  - `("POST","/skills/draw-journeys")`, `("POST","/skills/draw-test-design")`;
  - `("POST","/skills/publish")`, `("POST","/skills/upload")`, `("POST","/skills/ask")`.
- Draw handlers run on `tokio::task::spawn_blocking` (file IO and string building).

**Steps:**
- [ ] Write failing tests (call the handlers directly; experimental routing is covered by Task 19):
  - `bad_feature_400`: `skills_draw_journeys(r#"{"feature":"../x"}"#)` gives 400.
  - `no_client_503`: `skills_publish(None, …)` gives 503.
  - `draw_through_route`: with the work root set to a tempdir (`runtime::set_roots` in a child-process test if `OnceLock` is already set in this binary; follow `suite/updater.rs`'s child-copy pattern, or give `runtime` a test-only `set_roots_for_test` guarded by `serial::skill_events()`; pick one and say why), a workspace `demo` with the journeys example gives 200, and the svg is written.
  - `ask_files_must_be_inside`: `files:["requirement/../../etc"]` gives 400.
  - `ask_route_busy`: while a question is pending, `skills_ask` gives 409 `BUSY`.
- [ ] Run `cargo test --test suite skill_routes::`. It fails.
- [ ] Implement.
- [ ] Run `skill_routes::`, then `ai_bridge::` and `autorun_bridge::` (the router is shared).
- [ ] Commit: `feat(v2): /skills/ bridge routes for the skill runtime`.

## Task 22: `/tcm:generate-test-cases`, the allow rules, and following the switch

**Files:**
- Modify:
  - `src-tauri/src/ai_tools.rs` (`COMMANDS` entry, `CLAUDE_SKILL_RULES`, `CURSOR_SKILL_ENTRIES`, `AllowState.experimental`, `want_tool`, `plan_allow_with`);
  - `src-tauri/src/commands/ai_tools.rs` (`AllowState { …, experimental: crate::experimental::tools_offered() }`, and `AllowFile` gains a skills list passed to `plan_allow_with`);
  - Phase 1's `commands/app_settings.rs` `set_experimental` (call `crate::commands::modules::resync_commands(&app)` after the save; take `app: tauri::AppHandle` if it does not yet);
  - every test that builds `AllowState { … }` (`grep -rn "AllowState {" src-tauri/tests`): add `experimental: false`, or `true` where the test is about skill rules.
- Test: `src-tauri/tests/suite/skill_commands.rs`

**Interfaces (produces):**
```rust
CommandSpec {
    stem: "generate-test-cases",
    tool: "get_skill",
    desc: "Generate test cases for a feature from its wiki page: setup, analysis, design, upload",
    hint: "[setup <wiki page> | analysis | design | upload <PBI id>] [--task <id>]",
    body: &[
        "Run the test case generation skill in Test Case Manager for: $ARGUMENTS",
        "",
        "Call `get_skill` with name `phx-test-case-generation` and follow what it returns: the preamble first, then the skill.",
        "The preamble names the TCM tools that stand in for the skill's scripts; never run the scripts.",
        "When the skill calls the test analysis or test design skill, call `get_skill` with that name too.",
        "Questions for the person go through `ask_user` in TCM, and the yes to publish is given in TCM, never in the chat.",
    ],
},
pub const CLAUDE_SKILL_RULES: &[&str] = &["mcp__tcm__get_skill", "mcp__tcm__skill_status", "mcp__tcm__skill_setup",
    "mcp__tcm__draw_journeys", "mcp__tcm__draw_test_design", "mcp__tcm__ask_user"];
pub const CURSOR_SKILL_ENTRIES: &[&str] = &["tcm:get_skill", "tcm:skill_status", "tcm:skill_setup",
    "tcm:draw_journeys", "tcm:draw_test_design", "tcm:ask_user"];
pub struct AllowState { pub db: bool, pub modules: BTreeSet<Module>, pub disabled: Option<Vec<String>>, pub experimental: bool }
// want_tool: EXPERIMENTAL_TOOLS.contains(tool) && !self.experimental -> Take (before the module check)
pub fn plan_allow_with(state: &AllowState, db: &[&'static str], autorun: &[&'static str],
                       api_templates: &[&'static str], skills: &[&'static str]) -> AllowPlan;
// plan_allow(...) == plan_allow_with(..., &[])
```
The command file is written only while `get_skill` is not in `effective_disabled(..)`, which now includes the experimental gate (Task 19), so the command follows the switch through `write_commands_in`.

**Steps:**
- [ ] Write failing tests:
  - `command_follows_experimental`: `write_commands_with(tmp, &with_experimental(vec![], false))` writes no `generate-test-cases.md`. With `true`, it writes one containing `get_skill` and `COMMAND_MARKER`.
  - `command_body_never_names_a_script_to_run`: the body contains no `python` or `workspace.py`.
  - `skill_rules_follow_experimental`: `plan_allow_with(&AllowState{experimental:false, disabled:Some(vec![]), ..}, &[], &[], &[], CLAUDE_SKILL_RULES)` puts all 6 in `take`. With `experimental:true`, all 6 go in `put`.
  - `publish_and_upload_never_auto_allowed`: neither `CLAUDE_SKILL_RULES` nor `CURSOR_SKILL_ENTRIES` names `skill_publish` or `skill_upload`.
  - `entries_name_offered_tools`: every `entry_tool(e)` is in `EXPERIMENTAL_TOOLS`, and the Claude and Cursor lists match one to one.
- [ ] Run `cargo test --test suite skill_commands::`. It fails.
- [ ] Implement, and update the `AllowState { … }` test constructions.
- [ ] Run `skill_commands::`, `allow_rules::` and `ai_tools::`, one at a time. All pass.
- [ ] Commit: `feat(v2): /tcm:generate-test-cases and allow rules that follow the Experimental switch`.

## Task 23: whole-suite gates, bindings, backlog

**Files:**
- Modify: `docs/backlog.html` (Phase 2 shipped items; the open items below), `src/bindings.ts` (regenerated only)

**Steps:**
- [ ] Run `cd src-tauri && cargo test --test bindings`, then `git diff --stat src/bindings.ts`. Expect only the Phase 2 events, commands and types.
- [ ] Run, one at a time, waiting for each:
  1. `cd src-tauri && cargo test --tests`
  2. `npm test`
  3. `npx tsc --noEmit`
  4. `npm run build`

  A single `tests/App.test.tsx` failure that passes on a re-run is the documented flake. Two different failures are not: investigate them.
- [ ] `grep -rn "Method::PUT\|http.put(" src-tauri/src` names only `ado/wiki_write.rs`.
- [ ] Update `docs/backlog.html` with the open items (below). Commit: `docs(v2): backlog - skill runtime (phase 2) done, its follow-ups listed`.
- [ ] Report: commits, gates, and the hand checks owed (spec "By hand"; they need the qa-kit in phr-foundry or a local folder).

## Open items left for later (into `docs/backlog.html`)

- Hand checks on a real feature page: setup, analysis draw, publish dry run and yes, design draw, queue and upload, ids back, task comment. These need Phase 3's screen to answer `ask_user`. Until then, `skill_ask_answer` can be called from the dev console.
- `skill_upload` needs the target PBI selected in TCM (ruling 8). A direct queue route, which would remove that need, waits for Phase 3's "Send to queue".
- Two drawers (Python in phr-foundry, Rust in TCM): a change to `flowkit.py` / `mindkit.py` needs the goldens regenerated and the Rust port updated. `formats.journeys` / `formats.test_design` in `tcm.json` stay at 1 until then.
- The attachment body is base64, as the published `ado.py` sends it. Confirm it on the owner's org during the hand check.
