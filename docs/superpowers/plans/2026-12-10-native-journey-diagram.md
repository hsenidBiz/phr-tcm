# Native User-Journey Diagram Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Analysis tab draws the user journeys natively from `test-analysis/journeys.json`: themed React step cards over one SVG connector layer, placed by Rust's existing journeys grid and router. It has badges, hover, fold, a UAC filter and keyboard order, and it falls back to the SVG picture.

**Architecture:** Rust keeps the one layout. `route.rs` (the port of flowkit.py) gains the few helpers `svg.rs` used to compute inline. A new `geometry.rs` calls the same grid, `route()` and `label_at()` and returns node boxes, edge polylines, label anchors, lane boxes and row bands as specta data. A new Experimental-gated command, `skill_journeys_layout`, reads `journeys.json` inside the workspace, runs the existing `validate()`, and returns either that geometry or a reason with the check's own sentences. The webview positions every card and point exactly where Rust put it. The only arithmetic it does is to subtract folded row bands (`shiftY`).

**Tech Stack:** Rust (tauri 2, specta, serde), React 19 + TypeScript, Tailwind v4 tokens, vitest + Testing Library (jsdom).

**Spec:** `docs/superpowers/specs/2026-12-10-native-journey-diagram-design.md`

**Where each task runs:**
- Start only after the running release has finished. Nothing is edited while a release builds from the working tree.
- Branch first, in the main checkout: `git checkout -b feat/native-journeys`.
- Tasks 1-2 (Rust) run in the main checkout.
- After Task 2 is committed, make the webview worktree:
  - `git worktree add ../tcm-native-journeys-web -b feat/native-journeys-web feat/native-journeys`
  - Then, inside it: `cmd /c mklink /J node_modules "<main checkout>\node_modules"`
- Tasks 3-7 run there, one at a time.
- Task 8 merges back in the main checkout.

## Global Constraints

- The new command's body starts with `crate::experimental::require()?;`, like the six beside it in `src-tauri/src/commands/skill_workspace.rs`.
- Errors and reasons are sentences that name no path, local or workspace-relative. Where a raw error exists, it goes to `crate::applog::warn`, and the sentence ends "Settings → Logs has the details."
- `journeys.json` is untrusted assistant output.
  - It is read only through `open_in` → `join_no_links` → `crate::skills::local::read_capped(path, MAX_LAYOUT_BYTES)` (2 MB).
  - It is checked by the existing `journeys::validate` before any geometry is built.
  - Labels, notes, UAC and Q text render as React text only: no `dangerouslySetInnerHTML`, no inline SVG from the file, no links. The only actions are the in-app badge actions.
- `src/bindings.ts` is regenerated with `cd src-tauri && cargo test --test bindings`. It is never hand-edited.
- Rust tests go only in `src-tauri/tests/suite/`, one module per file, plus a `mod` line in `suite/main.rs`.
- The wiki SVG stays byte-for-byte unchanged. `skill_draw_journeys::example_matches_golden` and `routes_example_matches_golden` must pass untouched.
- UI rules:
  - Theme tokens only, e.g. `text-text`, `bg-surface`, `border-border`, and `info`/`success`/`warning`/`danger`/`accent` with `/NN` opacity.
  - Icons come from `src/lib/actionIcons.ts` with `aria-hidden` and no `size=` prop.
  - No button label or aria-label ends in "…".
  - Small label pills carry `label-trim`.
  - One job per file.
  - `tests/ui-consistency.test.ts` is never edited.
- Performance: at least 300 nodes stay smooth.
  - All connectors go in ONE `<svg>` per canvas.
  - Cards are absolutely positioned DOM, wrapped in `React.memo`, with primitive or stable props.
  - The hover state lives in the canvas.
- The pan/zoom minimum scale is `0.05`, as in `DiagramImage`.
- jsdom does no layout and no hit testing. What tests cannot see goes in Task 8's hand-check list.
- Commits use a Bash heredoc: `git commit -F - <<'EOF' … EOF`. Confirm each with `git log -1`. Run one test or build command at a time.

## Review Focus

1. **Tabbing to a card that is off-screen.** A focused element inside an `overflow:hidden` box scrolls that box natively, so the map drifts away from its transform. Expected: the map pans to show the card and never drifts. Pinned in Task 4 (`scroll is reset` and `reveal`) and Task 5 (`focus reveals the card`).
2. **A connector touching a folded lane, or crossing it.**
   - Expected: an edge with a hidden end disappears.
   - An edge that only passes through a folded band bends at the band's top and never crosses a title row.
   - Pinned in Task 3 (`shiftY` clamps inside a band) and Task 5 (`an edge to a folded step is not drawn`).
3. **Duplicate edges (the same from/to twice) and a self-link** (route returns two equal points). Expected: both render with unique keys, there is no NaN, and nothing crashes. Pinned in Task 5.
4. **A Refresh while a lane is folded or full screen is open, and the new layout has fewer lanes.** Expected: fold indexes that no longer exist are ignored, and the view keeps working. Pinned in Task 6.
5. **The questions read is not a page** (local only, not published, or an error), **or a Q value is not a number.** Expected: no dots. A Q badge still switches to the Analysis tab, and the answers panel shows its own state. Pinned in Task 3 (`badgesOf`, `openQuestionNumbers`) and Task 7.

---

### Task 1: Journey geometry from the one router

**Files:**
- Create: `src-tauri/src/skills/draw/journeys/geometry.rs`
- Modify: `src-tauri/src/skills/draw/journeys/route.rs` (add the helpers below)
- Modify: `src-tauri/src/skills/draw/journeys/svg.rs`
  - `draw()` calls those helpers instead of its inline copies at the grid, the width (`w`), the `band_x` and each lane's `y0`/`y1`.
- Modify: `src-tauri/src/skills/draw/journeys/mod.rs` (`pub mod geometry; pub use geometry::{place, ...};`)
- Test: `src-tauri/tests/suite/skill_journeys_geometry.rs`, plus `mod skill_journeys_geometry;` in `suite/main.rs`

**Interfaces:**
- Produces in `route.rs`. These are moved, not new maths, and give the same values svg.rs computes today:
  - `impl Grid<'a> { pub fn of(layout: &'a Layout) -> Grid<'a> }`: `Grid::new(&layout.nodes, &lane first rows)`.
  - `pub fn base_width(g: &Grid) -> i64`: `(X0 + g.ncols * CW + 10).max(1340)`.
  - `pub fn band_x(lanes_from_col: i64) -> i64`: `X0 + lanes_from_col * CW - 16`.
  - `pub fn lane_span(g: &Grid, first: i64, last: i64) -> (f64, f64)`: `(row_at(first) - RH/2 - LANE_HEAD + 6, row_at(last) + RH/2 - 4)`, with svg.rs's clamping `row_at`.
- Produces in `geometry.rs` (all `#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]`):

```rust
pub const ORIGIN_Y: f64 = 116.0; // TOP - 16: the SVG's title and legend band is left off the screen
pub const LANE_TITLE: f64 = 38.0; // LANE_HEAD - 6: a lane's top to its first row's top

#[serde(rename_all = "lowercase")]
pub enum JourneyKind { Human, System, Decision, Outcome, Stop, Question }
pub struct JourneyPoint { pub x: f64, pub y: f64 }
pub struct JourneyRow { pub y: f64, pub h: f64 }            // one per grid row, h = RH (150)
pub struct JourneyLane { pub number: u32, pub title: String, pub x: f64, pub y: f64, pub w: f64, pub h: f64,
                         pub head: f64, pub first_row: u32, pub last_row: u32 }
pub struct JourneyNode { pub id: String, pub kind: JourneyKind, pub label: String,
                         pub x: f64, pub y: f64, pub w: f64, pub h: f64, pub col: u32, pub row: u32,
                         pub lane: Option<u32>, pub uac: Vec<String>, pub q: Vec<String>,
                         pub existing: Option<String>, pub note: Vec<String> }
pub struct JourneyLabel { pub text: String, pub x: f64, pub y: f64, pub anchor: String } // "middle" | "start"
pub struct JourneyEdge { pub from: String, pub to: String, pub points: Vec<JourneyPoint>, pub label: Option<JourneyLabel> }
pub struct JourneyGeometry { pub title: String, pub subtitle: Option<String>, pub width: f64, pub height: f64,
                             pub rows: Vec<JourneyRow>, pub lanes: Vec<JourneyLane>,
                             pub nodes: Vec<JourneyNode>, pub edges: Vec<JourneyEdge> }

pub fn place(layout: &Layout) -> JourneyGeometry
```

- Values `place` pins:
  - Every `y` is the SVG's `y - ORIGIN_Y`. The `x` values are unchanged.
  - `width = base_width`, and `height = (g.y_end + 30) - ORIGIN_Y`.
  - A node box is `(cx-hw, cy-hh, 2hw, 2hh)` from `Placed`.
  - `q` is `py_str` of each value.
  - `lane` is the index of the first lane whose rows hold the node's row, but only when `col >= lanes_from_col`, i.e. inside the drawn band. Otherwise `None`.
  - A lane is `x = band_x`, `w = width - 20 - band_x`, with `y` and `h` from `lane_span`, `head = LANE_TITLE` and `number = index + 1`.
  - Edges keep the layout's order. Points come from `route()` with its warnings discarded, and the label from `label_at()`.
  - **Nodes come in reading order**, sorted by `(rank, row, col)`:
    - Sort the lanes by first row. A row inside lane `i` gets rank `2i+1`.
    - A row in no lane gets rank `2 × (lanes whose first row is above it)`.

- [ ] **Step 1: Write the failing tests** in `skill_journeys_geometry.rs`, using the existing fixtures `journeys-example.json`/`.svg` and `journeys-routes.json`/`.svg`:

```rust
#[test] fn every_connector_is_the_drawn_svgs_polyline() {
    // for EXAMPLE and ROUTES: the golden SVG's `<polyline points="...">` list, in order,
    // equals each geometry edge's points as `f1(x),f1(y + ORIGIN_Y)` joined by " ".
}
#[test] fn every_step_box_is_where_the_svg_draws_it() {
    // non-decision: svg contains `<rect x="{py_float(x)}" y="{py_float(y+ORIGIN_Y)}" width="200" height="44"`
    // decision: svg contains the polygon `x,cy cx,y x+w,cy cx,y+h` (py_float, y + ORIGIN_Y)
    // lanes: svg contains `<rect x="{band_x}" y="{f1(lane.y+ORIGIN_Y)}"` and `height="{f1(lane.h)}"`
}
#[test] fn example_values() {
    let g = place(&validate(&example()).unwrap());
    assert_eq!((g.width, g.height), (1350.0, 584.0));
    assert_eq!(g.lanes[0], JourneyLane { number: 1, title: "Upload a file".into(), x: 284.0, y: 22.0, w: 1046.0, h: 334.0, head: 38.0, first_row: 0, last_row: 1 });
    assert_eq!((g.lanes[1].y, g.lanes[1].h), (366.0, 184.0));
    assert_eq!(g.rows[0], JourneyRow { y: 60.0, h: 150.0 });
    let pick = g.nodes.iter().find(|n| n.id == "pick").unwrap();
    assert_eq!((pick.x, pick.y, pick.w, pick.h, pick.lane), (300.0, 113.0, 200.0, 44.0, Some(0)));
    assert_eq!(g.nodes.iter().find(|n| n.id == "open").unwrap().lane, None); // col 0 < lanes_from_col 1
    let no = g.edges.iter().find(|e| e.from == "check" && e.to == "rejected").unwrap();
    assert_eq!(no.points.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(), vec![(660.0, 177.0), (660.0, 285.0), (820.0, 285.0)]);
    assert_eq!(no.label, Some(JourneyLabel { text: "No".into(), x: 668.0, y: 195.0, anchor: "start".into() }));
    assert_eq!(g.nodes.iter().find(|n| n.id == "rejected").unwrap().q, vec!["1".to_string()]);
}
#[test] fn steps_come_in_reading_order() {
    // EXAMPLE with its nodes array reversed:
    // ids == ["open","pick","check","shown","remove","rejected","kept","history","year","listed"]
    // plus a layout whose lane 1 is declared before lane 0 (by rows) and a row 0 outside every lane:
    // the row-0 node comes first, then lane order by rows.
}
#[test] fn three_hundred_steps_are_placed() {
    // 15 cols x 20 rows of system nodes with uac, one chain of edges: 300 nodes, 299 edges, every coordinate finite
}
```

- [ ] **Step 2: Run them to verify they fail**
  - Run: `cd src-tauri && cargo test --test suite skill_journeys_geometry::`
  - Expected: a compile error, because `place` and `ORIGIN_Y` are not defined.
- [ ] **Step 3: Add the `route.rs` helpers.** Switch `svg.rs` to them, then run `cargo test --test suite skill_draw_journeys::`. Expected: every golden test still passes. That proves the move changed no value.
- [ ] **Step 4: Implement `place()` and the types** in `geometry.rs`. Export them from `journeys/mod.rs`.
- [ ] **Step 5: Run the tests to verify they pass**
  - Run: `cargo test --test suite skill_journeys_geometry::`, then `cargo test --test suite skill_draw_`.
  - Expected: all pass.
- [ ] **Step 6: Commit** with `feat(v2): journeys geometry from the one router (no second layout)`.

---

### Task 2: `skill_journeys_layout` command

**Files:**
- Create: `src-tauri/src/skills/workspace/journeys_read.rs` (add `pub mod journeys_read;` in `skills/workspace/mod.rs`)
- Modify: `src-tauri/src/skills/draw/mod.rs`: make `ANALYSIS_DIR` and `JOURNEYS_JSON` `pub(crate)`.
- Modify: `src-tauri/src/commands/skill_workspace.rs` (the new command, after `skill_workspace_picture`)
- Modify: `src-tauri/src/lib.rs`: add `skill_workspace::skill_journeys_layout,` after `skill_workspace::skill_workspace_picture,`.
- Modify: `src-tauri/tests/suite/skill_workspace_commands.rs`
  - The command count goes from 6 to 7, in both asserts.
  - Add the new command to `the_commands_refuse_while_experimental_is_off`.
- Test: `src-tauri/tests/suite/skill_journeys_layout.rs`, plus its `mod` line
- Regenerate: `src/bindings.ts`

**Interfaces:**
- Consumes: `journeys::{validate, place, JourneyGeometry}` (Task 1), `open_in`, `join_no_links`, `read_capped`, `MAX_LAYOUT_BYTES`.
- Produces:

```rust
// journeys_read.rs
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct SkillJourneys { pub geometry: Option<JourneyGeometry>, pub reason: Option<String>, pub problems: Vec<String> }
pub const NO_LAYOUT: &str = "This workspace has no journeys layout yet, so the drawing is shown as a picture.";
pub const LAYOUT_TOO_LARGE: &str = "The journeys layout is too large to draw here (the limit is 2 MB), so the drawing is shown as a picture.";
pub const LAYOUT_NOT_TEXT: &str = "The journeys layout is not text, so the drawing is shown as a picture.";
pub const LAYOUT_NOT_JSON: &str = "The journeys layout is not valid JSON, so the drawing is shown as a picture.";
pub const LAYOUT_FAILED_CHECKS: &str = "The journeys layout did not pass its checks, so the drawing is shown as a picture.";
pub const LAYOUT_NOT_READ: &str = "The journeys layout could not be read. Settings → Logs has the details.";
pub fn journeys_in(work_root: &Path, org: &str, feature: &str) -> Result<SkillJourneys, String>

// commands/skill_workspace.rs
#[tauri::command] #[specta::specta]
pub async fn skill_journeys_layout(organization: String, feature: String) -> Result<SkillJourneys, String>
// body: require()?; work_root()?; blocking(move || journeys_in(&root, &organization, &feature)).await?
```

- What each outcome returns:
  - **Geometry:** `geometry: Some`, `reason: None`, `problems: []`.
  - **A fallback:** `geometry: None`, `reason: Some(sentence)`. `problems` holds the `validate` errors, or the serde error's own text when the JSON fails to parse.
  - **`Err(_)`** is left for a bad name, another organization, no workspace, a link, or `ReadError::Io`. Io returns `LAYOUT_NOT_READ` after `applog::warn`.
- TS (generated): `commands.skillJourneysLayout(organization, feature)`, types `SkillJourneys`, `JourneyGeometry`, `JourneyNode`, `JourneyEdge`, `JourneyLane`, `JourneyRow`, `JourneyPoint`, `JourneyLabel`, and `JourneyKind = "human" | "system" | "decision" | "outcome" | "stop" | "question"`.

- [ ] **Step 1: Write the failing tests.** Use `skill_upload::{workspace, two_cases}`, a local `put`, and `skill_draw_entry::junction`.

```rust
#[test] fn a_valid_layout_comes_back_as_geometry()     // EXAMPLE at test-analysis/journeys.json → geometry.nodes.len()==10, reason None, problems []
#[test] fn no_layout_is_a_reason_not_an_error()        // → Ok(SkillJourneys { geometry: None, reason: Some(NO_LAYOUT), problems: [] })
#[test] fn a_failed_check_carries_the_checks_own_sentences() // `{"nodes":[]}` → reason LAYOUT_FAILED_CHECKS, problems == ["no nodes"]
#[test] fn bad_json_and_oversized_and_binary_are_reasons()   // "{" → LAYOUT_NOT_JSON + 1 problem; MAX_LAYOUT_BYTES+1 bytes → LAYOUT_TOO_LARGE; [0xff,0xfe] → LAYOUT_NOT_TEXT
#[test] fn another_org_or_a_bad_name_is_refused()      // journeys_in(root,"other","feature") == Err(OTHER_ORG); feature "../x" is Err
#[cfg(windows)] #[test] fn a_junctioned_analysis_folder_is_not_followed() // Err containing "link"
#[test] fn no_sentence_names_a_path()                  // across every case above: no reason/problem/err contains root.display() or ":\\" or "test-analysis"
```

  In `skill_workspace_commands.rs`, add `assert_eq!(skill_journeys_layout("org".into(), "feature".into()).await, Err(NOT_ON.to_string()));`.
- [ ] **Step 2: Run them to verify they fail**
  - Run: `cd src-tauri && cargo test --test suite skill_journeys_layout::`
  - Expected: a compile error, because `journeys_in` is not defined.
- [ ] **Step 3: Implement `journeys_in` and the command, and register it.**
- [ ] **Step 4: Run the tests to verify they pass**
  - Run: `cargo test --test suite skill_journeys_layout::`, then `cargo test --test suite skill_workspace_commands::`.
  - Expected: all pass.
- [ ] **Step 5: Regenerate the bindings and typecheck**
  - Run: `cargo test --test bindings`, then from the root `npx tsc --noEmit`.
  - Expected: `src/bindings.ts` gains `skillJourneysLayout` and the types, and tsc is clean.
- [ ] **Step 6: Commit** with `feat(v2): skill_journeys_layout command (validated geometry or a reason)`, including `src/bindings.ts`. Then create the webview worktree (see "Where each task runs").

---

### Task 3: Journeys model and query (webview, pure)

**Files:**
- Create: `src/screens/TestCaseGenerator/journeys/journeyModel.ts`
- Modify: `src/screens/TestCaseGenerator/queries.ts`
  - `generatorKeys.journeys`.
  - `"skill-journeys"` in `WORKSPACE_READS`.
  - `useJourneys`.
- Test: `tests/screens/TestCaseGenerator/journeys/journeyModel.test.ts`

**Interfaces:**
- Consumes: the generated types (Task 2) and `readQuestions` from `../questions`.
- Produces:

```ts
export type Band = { start: number; end: number };
export type Badge =
  | { kind: "uac"; label: string; text: string }          // text: the chip, with a shared first word shown once ("UAC 1.2", "1.3"), as uac_text does
  | { kind: "question"; q: string; num: number | null };  // num null when q is not a whole number
export type Seek = { kind: "uac"; label: string; n: number } | { kind: "question"; q: number; n: number };
export function hiddenNodes(g: JourneyGeometry, folded: ReadonlySet<number>): Set<string>;   // lane members of folded lanes (by lane index)
export function foldBands(g: JourneyGeometry, folded: ReadonlySet<number>): Band[];          // rows of folded lanes holding no visible node, ascending
export function shiftY(y: number, bands: readonly Band[]): number;                           // minus every band above; inside a band → that band's start (shifted)
export function linkedTo(g: JourneyGeometry, id: string): { edges: Set<number>; steps: Set<string> }; // edge indexes in or out, and their other ends
export function uacOptions(nodes: JourneyNode[]): string[];                                   // unique, localeCompare numeric
export function carriesUac(node: JourneyNode, uac: string | null): boolean;                  // null → true
export function badgesOf(node: JourneyNode): Badge[];                                         // UAC chips, then Q badges; an existing step has none
export function notesTitle(node: JourneyNode): string | undefined;                           // [...note, `In the product today: ${existing}`].join(" · ")
export function uacPattern(label: string): RegExp;                                           // /(?<![\w.])UAC\s*1\.2(?![.\d]*\d)/i for "UAC 1.2"
export function openQuestionNumbers(read: QuestionsRead | undefined): Set<number>;           // page → unanswered q numbers; anything else → empty
// queries.ts
journeys: (org: string, feature: string) => ["skill-journeys", org, feature] as const
export function useJourneys(org: string, feature: string | null, enabled: boolean): UseQueryResult<SkillJourneys, Error>; // staleTime 0, like useWorkspaceFile
```

- [ ] **Step 1: Write the failing tests.** Use a small hand-built `JourneyGeometry` in the test, plus the answers fixture page.
  - `shiftY`:
    - With bands `[{start:100,end:250}]`: `shiftY(50)=50`, `shiftY(100)=100`, `shiftY(180)=100`, `shiftY(250)=100`, `shiftY(300)=150`.
    - With bands `[{100,250},{400,550}]`: `shiftY(450)=250`, `shiftY(600)=300`.
  - `foldBands`: lane 0 spans rows 0-1. Row 0 holds a shared step (`lane: null`) and a member; row 1 holds only a member. Folding lane 0 gives the row-1 band only. `hiddenNodes` gives the two members only.
  - `linkedTo("b")` with edges a→b, b→c and a duplicate b→c gives edges `{0,1,2}` and steps `{a,c}`.
  - `uacOptions` of `["UAC 1.10","UAC 1.2","UAC 2.1","UAC 1.2"]` gives `["UAC 1.2","UAC 1.10","UAC 2.1"]`.
  - `badgesOf`:
    - uac `["UAC 1.2","UAC 1.3"]`, q `["2"]` → `[{uac,"UAC 1.2","UAC 1.2"},{uac,"UAC 1.3","1.3"},{question,"2",2}]`.
    - An existing step → `[]`.
    - A question step with q `["1a"]` → `[{question,"1a",null}]`.
  - `notesTitle`:
    - note `["drop or browse"]` and existing `"Views/History.cshtml"` → `"drop or browse · In the product today: Views/History.cshtml"`.
    - Neither → `undefined`.
  - `uacPattern("UAC 1.2")`:
    - Matches: `"see UAC 1.2."`, `"(uac1.2)"`.
    - Does not match: `"UAC 1.20"`, `"UAC 1.2.1"`, `"XUAC 1.2"`.
    - A label holding regex characters (`"UAC (a)"`) is escaped.
  - `openQuestionNumbers`:
    - The fixture page read → `Set{1,4}`.
    - `{state:"local_only"}` → empty.
    - `undefined` → empty.
  - `WORKSPACE_READS.has("skill-journeys")`.
- [ ] **Step 2: Run them to verify they fail**
  - Run: `npm test -- tests/screens/TestCaseGenerator/journeys/journeyModel.test.ts`
  - Expected: FAIL with a module-not-found error.
- [ ] **Step 3: Implement** `journeyModel.ts` and the `queries.ts` additions.
- [ ] **Step 4: Run them to verify they pass.** Same command. Expected: PASS.
- [ ] **Step 5: Commit** with `feat(v2): journeys model (fold bands, badges, UAC match) and query`.

---

### Task 4: PanZoom reveals a focused element and never scrolls natively

**Files:**
- Modify: `src/components/PanZoom.tsx`
- Test: `tests/components/PanZoom.test.tsx`

**Interfaces:**
- Produces:
  - `export function revealView(v: View, box: { x: number; y: number; w: number; h: number }, viewport: Size, pad = PAD): View`. It makes the smallest pan that puts the scaled box inside the viewport, less `pad`. A box larger than the room aligns to its top-left.
  - `PanZoomController.reveal(box): void` animates and marks the view touched.
  - `PanZoomViewport` puts back any native `scrollLeft`/`scrollTop` to 0 in `onScroll`.

- [ ] **Step 1: Write the failing tests**

```ts
test("revealView pans the least that shows the box", () => {
  const vp = { w: 400, h: 300 };
  expect(revealView({ s: 1, tx: 0, ty: 0 }, { x: 500, y: 10, w: 100, h: 40 }, vp)).toEqual({ s: 1, tx: -216, ty: 0 });
  expect(revealView({ s: 1, tx: -300, ty: 0 }, { x: 100, y: 10, w: 100, h: 40 }, vp)).toEqual({ s: 1, tx: -84, ty: 0 });
  expect(revealView({ s: 0.5, tx: 0, ty: 0 }, { x: 1000, y: 0, w: 200, h: 40 }, vp)).toEqual({ s: 0.5, tx: -216, ty: 0 });
  const seen = { s: 1, tx: 0, ty: 0 };
  expect(revealView(seen, { x: 20, y: 20, w: 50, h: 20 }, vp)).toBe(seen);
});
test("a native scroll of the viewport is put back to 0", () => { /* set scrollTop = 50, fireEvent.scroll → 0 */ });
```

- [ ] **Step 2: Run to verify it fails.** Run: `npm test -- tests/components/PanZoom.test.tsx`. Expected: FAIL, because `revealView` is not exported.
- [ ] **Step 3: Implement** `revealView`, `reveal`, and `onScroll` on the viewport.
- [ ] **Step 4: Run to verify it passes.** Same command, plus `npm test -- tests/screens/ApiTemplates` (FlowMap uses PanZoom). Expected: PASS.
- [ ] **Step 5: Commit** with `feat(v2): PanZoom reveal() and no native scroll inside the viewport`.

---

### Task 5: The journeys canvas (cards, connectors, lanes)

**Files:**
- Modify: `src/lib/actionIcons.ts`. Add these, each `X as IconName,` on its own line with a comment:
  - `User as IconStepHuman`
  - `Monitor as IconStepSystem`
  - `Split as IconStepDecision`
  - `CircleCheckBig as IconStepOutcome`
  - `Ban as IconStepStop`
  - `CircleHelp as IconStepQuestion`
  - `ChevronDown as IconFoldLane`
  - `ChevronRight as IconUnfoldLane`

  The comment says the step icons mark a journey step's kind, and the lane pair folds or opens a lane.
- Create: `src/screens/TestCaseGenerator/journeys/JourneyCard.tsx`: one step, memo.
- Create: `src/screens/TestCaseGenerator/journeys/JourneyEdges.tsx`: the one SVG layer, memo.
- Create: `src/screens/TestCaseGenerator/journeys/JourneyLanes.tsx`: lane bands and fold buttons.
- Create: `src/screens/TestCaseGenerator/journeys/JourneyCanvas.tsx`: owns `usePanZoom`, the hover state, and the viewport.
- Create: `tests/screens/TestCaseGenerator/journeys/geometry.fixture.ts`, with exported `GEOMETRY` and `grid(cols, rows)`:
  - Two lanes.
  - A shared start (`lane: null`).
  - Steps: human, system, decision, outcome, stop, question (q `["1"]`), and an existing step with a note.
  - A labelled edge, a duplicate edge, a self-link, and an edge into lane 2.
- Test: `tests/screens/TestCaseGenerator/journeys/JourneyCanvas.test.tsx`

**Interfaces:**
- Consumes: Task 3's model and Task 4's `reveal`.
- Produces:

```ts
// JourneyCanvas.tsx
export default function JourneyCanvas(props: {
  geometry: JourneyGeometry; label: string;
  folded: ReadonlySet<number>; onToggleLane: (index: number) => void;
  uac: string | null; openQuestions: ReadonlySet<number>;
  onBadge: (b: Badge) => void;
  header?: ReactNode;      // placed left of PanZoomControls in the canvas's own header row
  fill?: boolean;          // full screen
}): JSX.Element
```

- **Size and position:** `usePanZoom({ w: geometry.width, h: shiftY(geometry.height, bands) }, { minScale: 0.05 })`. Each card sits at `left: node.x`, `top: shiftY(node.y, bands)`, with `width: node.w` and `height: node.h`.
- **Step cards:**
  - Each card is `div role="group" tabIndex={0} data-step={id} data-kind={kind}`.
  - Its `aria-label` is `` `${kindWord}: ${label}` ``, its `title` is `notesTitle(node)`, and it is DOM-ordered as Rust sent it (reading order).
  - `data-lit` marks a hovered or focused step's end steps. `data-dim` marks a step that fails `carriesUac`.
- **Kind words and tones:**
  - human: "User action", `border-info bg-info/10`
  - system: "System response", `border-border-strong bg-surface-2`
  - decision: "Decision", `border-warning bg-warning/10`, `data-shape="diamond"` (diamond-cornered)
  - outcome: "Outcome", `border-success bg-success/10`
  - stop: "Not accepted", `border-danger bg-danger/10`
  - question: "Open question", `border-dashed border-warning bg-surface`
  - existing: dashed border, plus a `text-faint` "Existing" pill
- **Badges:**
  - A UAC badge is a `button` with aria-label `` `Open ${label} in the documents` `` and its text as the chip (`bg-accent-soft text-accent`).
  - A Q badge is a `button` with aria-label `` `Show Q${q} in the answers` ``. It gets the ` (open)` suffix and a `bg-warning` dot when `num` is in `openQuestions`. Its chip is `bg-warning/15 text-warning`.
  - Pills use `label-trim`.
- **Hover, focus and keys:**
  - `mouseenter` or `focus` on a card sets hover to that step. Its edges get `data-lit` and the `text-accent` stroke, and its other ends get `data-lit`. Leaving clears it.
  - Focusing a card calls `pz.reveal({x, y: top, w, h})`.
  - Enter on a card, when the target is the card itself, calls `onBadge(badgesOf(node)[0])` if there is one.
- **Connectors:**
  - One `<svg aria-hidden data-journey-edges>`. Its `<defs>` hold two markers, `` `${useId()}-arrow` `` and `` `${…}-arrow-lit` ``: per instance, since inline and full screen can coexist.
  - Each visible edge is one `<polyline data-edge points=…>` (y through `shiftY`), keyed `` `${i}:${from}->${to}` ``, with `stroke="currentColor"` and class `text-faint`, or `text-accent` when lit.
  - When the UAC filter is on, an edge whose two ends are both dimmed gets `data-dim`.
  - A label is an SVG `<text>` child (React text) at `(x, shiftY(y))`, with `textAnchor={anchor}` and a `var(--color-surface)` halo via `paint-order: stroke`.
  - An edge with a hidden end is not rendered.
- **Lanes:**
  - Each lane is an absolute band at `x, shiftY(y), w, shiftY(y+h) - shiftY(y)`, alternating `bg-surface-2/60` and `bg-surface`.
  - The title row holds the number, the title, and a `button` with `aria-expanded`.
  - The button's aria-label and `title` are `` `Fold lane ${number}: ${title}` `` or `` `Unfold lane ${number}: ${title}` ``, with icon IconFoldLane or IconUnfoldLane.

- [ ] **Step 1: Write the failing tests**

```ts
test("one svg layer holds every connector, and each step is a positioned card")   // 1 svg[data-journey-edges]; polylines == visible edges; card style left/top == node.x/y (px)
test("steps come in reading order")                                               // data-step order == GEOMETRY.nodes ids
test("labels are text, never markup")                                             // label "<b>x</b><img src=x>" → getByText(literal); no img/b inside the viewport
test("hover or focus lights the step's connectors and its end steps")             // mouseEnter/focus card → its edges data-lit, end cards data-lit; mouseLeave/blur clears
test("focus reveals the card")                                                    // focus a card far right → the layer's transform tx changes
test("a folded lane hides its steps, keeps its title row and pulls the lanes below up") // fold lane 1 → members gone, shared start stays, lane 2 card top drops by exactly the folded band sum, aria-expanded false; unfold restores
test("an edge to a folded step is not drawn")
test("the UAC filter dims the steps without it")                                  // uac "UAC 1.2" → data-dim on others only
test("Enter opens the step's first badge, and a badge click opens that badge")    // onBadge called with badgesOf(node)[0]; card without badges: not called
test("an open question shows a dot until it is answered")                         // openQuestions {1} → "Show Q1 in the answers (open)"; empty → "Show Q1 in the answers"
test("notes and the existing reference are the card's title, not drawn")          // title == "drop or browse · In the product today: …"; queryByText("drop or browse") null
test("each kind has its own tone and icon")                                       // data-kind per kind; stop card class has "danger"; decision has data-shape="diamond"
test("duplicate edges and a self-link render without a crash")                    // 2 polylines for the duplicate; no "NaN" in any points attribute
test("300 steps render one card each in one connectors layer")                    // grid(15, 20): 300 groups, 1 svg[data-journey-edges]
```

- [ ] **Step 2: Run to verify it fails.** Run: `npm test -- tests/screens/TestCaseGenerator/journeys/JourneyCanvas.test.tsx`. Expected: FAIL with a module-not-found error.
- [ ] **Step 3: Implement** the icons and the four components.
- [ ] **Step 4: Run to verify it passes.** Same command, then `npm test -- tests/ui-consistency.test.ts`. Expected: PASS, with the gate unchanged.
- [ ] **Step 5: Commit** with `feat(v2): native journeys canvas (cards, one connector layer, lanes)`.

---

### Task 6: Journeys view, full screen, and the Analysis tab

**Files:**
- Create: `src/screens/TestCaseGenerator/journeys/JourneysView.tsx`
- Create: `src/screens/TestCaseGenerator/journeys/JourneysFullScreen.tsx`
- Modify: `src/screens/TestCaseGenerator/AnalysisPanel.tsx`
- Test: `tests/screens/TestCaseGenerator/journeys/JourneysView.test.tsx`, `tests/screens/TestCaseGenerator/AnalysisPanel.test.tsx`

**Interfaces:**
- Consumes: `useJourneys`, `useQuestions(org, { kind: "workspace", feature })`, `openQuestionNumbers`, `uacOptions`, `JourneyCanvas`, `DiagramImage`, `useWorkspaceFile`.
- Produces:

```ts
export default function JourneysView(props: { org: string; feature: string; svgPath: string | null; label: string; onBadge: (b: Badge) => void }): JSX.Element | null
export default function JourneysFullScreen(props: { geometry: JourneyGeometry; label: string; folded: ReadonlySet<number>; onToggleLane: (i: number) => void;
  uac: string | null; openQuestions: ReadonlySet<number>; onBadge: (b: Badge) => void; onClose: () => void }): JSX.Element
// AnalysisPanel gains: onBadge?: (b: Badge) => void
```

- **JourneysView state:** `folded: Set<number>`, `uac: string | null` and `full: boolean`. All three are shared with the full screen.
- **With geometry, it renders:**
  - The subtitle, when there is one, as a `text-sm text-muted` line.
  - A legend of the kinds present, in `ul aria-label="Legend"` (kind icon and kind word).
  - A `Select aria-label="Show steps for"`, with "Every UAC" plus `uacOptions`.
  - A "Full screen" button (IconFullScreen) in the canvas `header`.
- **Without geometry:**
  - `reason` as `text-sm text-muted`.
  - `problems` in `ul aria-label="Journeys layout checks"`.
  - The SVG picture via `DiagramImage` when `svgPath` is set.
- **A command error:** the message in `text-danger`, plus the picture.
- **Fold indexes:** an index at or past `lanes.length` is ignored.
- **Full screen:** a badge press first calls `onClose()`, then `onBadge(b)`. The modal title is `label`, with an "Exit full screen" button.
- **AnalysisPanel:**
  - When `files` include `test-analysis/journeys.json`, the chart `test-analysis/journeys.svg` is replaced by `JourneysView`, with `svgPath` set to it, or `null` when absent.
  - Any `journeys-N.svg` parts stay `Chart` images.
  - The "User journeys" section, and the empty-state check, also count the JSON.

- [ ] **Step 1: Write the failing tests**

```ts
// AnalysisPanel.test.tsx (the existing tests stay unchanged and keep passing)
test("with a journeys layout the journeys are drawn natively")                  // skill_journeys_layout → GEOMETRY: groups present, no img "User journeys"
test("a layout that fails its checks shows the picture with the check's sentences") // { geometry:null, reason, problems:["no nodes"] } → reason text, "no nodes" in the checks list, img "User journeys"
// JourneysView.test.tsx
test("the UAC filter lists each UAC once, in number order")
test("full screen shows the same steps, and a badge there closes it first")      // open → dialog has the cards; click a UAC badge → dialog gone, onBadge called once
test("the open-question dot comes from the questions read")                     // skill_questions_read PAGE_READ (fixture): Q1 "(open)", Q2 none
test("a questions read that is not a page shows no dots")                       // { state: "local_only" } → no "(open)"
test("a refresh with fewer lanes keeps a fold that no longer fits harmless")    // fold lane 2, re-resolve with 1 lane → renders, no throw
```

- [ ] **Step 2: Run to verify it fails.** Run: `npm test -- tests/screens/TestCaseGenerator/journeys/JourneysView.test.tsx tests/screens/TestCaseGenerator/AnalysisPanel.test.tsx`. Expected: FAIL.
- [ ] **Step 3: Implement** the two components and the AnalysisPanel wiring.
- [ ] **Step 4: Run to verify it passes.** Same command. Expected: PASS.
- [ ] **Step 5: Commit** with `feat(v2): journeys view with fallback and full screen on the Analysis tab`.

---

### Task 7: Badge actions: Documents at a UAC, the answers panel at a question

**Files:**
- Modify: `src/screens/TestCaseGenerator/index.tsx`
- Modify: `src/screens/TestCaseGenerator/DocumentsPanel.tsx`
- Modify: `src/screens/TestCaseGenerator/AnswersPanel.tsx`
- Modify: `src/screens/TestCaseGenerator/QuestionCard.tsx` (`data-question={item.q}` and `tabIndex={-1}` on the `article`)
- Modify: `src/index.css` (one rule: `[data-seek] { outline: 2px solid var(--color-accent); outline-offset: 2px; border-radius: 4px; }`)
- Test: `tests/screens/TestCaseGenerator/DocumentsPanel.test.tsx`, `AnswersPanel.test.tsx`, `index.test.tsx`

**Interfaces:**
- Consumes: `Badge`, `Seek` and `uacPattern` (Task 3), and AnalysisPanel's `onBadge` (Task 6).
- Produces:
  - `DocumentsPanel` gains `seek?: { label: string; n: number } | null`.
  - `AnswersPanel` gains `focus?: { q: number; n: number } | null`.
- **`index.tsx`:**
  - Holds `seek: Seek | null`, and `n` goes up on every press.
  - A `uac` badge → `setTab("documents")` and `seek = {kind:"uac", label, n}`.
  - A `question` badge → `setTab("analysis")`, with `seek = {kind:"question", q: num, n}` only when `num !== null`.
  - It passes the matching half to each panel.
- **DocumentsPanel:**
  - Reads every input with `useQueries`, using the same `generatorKeys.file` and fetcher as `useWorkspaceFile`.
  - Once per `n`, it picks the first input whose text matches `uacPattern(label)`: requirement first, then solution, in `inputs` order.
  - After that document renders, the first `p, li, td, th, h1-h6` in the markdown container whose `textContent` matches gets `scrollIntoView({ block: "center" })` and `data-seek`. The previous mark is cleared.
  - With no match, the pick is left as it was.
- **AnswersPanel:**
  - Once per `n`, after the items load, it finds the item.
  - If found: `setWho("all")`, `setState(answered ? "answered" : "open")`. Then the card `[data-question="q"]` scrolls into view and its "Answer to Qn" textarea gets `focus({ preventScroll: true })`.
  - If not found: a `text-sm text-muted` line, `` `Q${q} is not on the questions page, or it is closed.` ``

- [ ] **Step 1: Write the failing tests.** Stub `Element.prototype.scrollIntoView = vi.fn()`.

```ts
// DocumentsPanel.test.tsx
test("a UAC seek opens the first document that names it and marks the line")  // 2 inputs; only the 2nd has "UAC 1.2" → it is aria-pressed, scrollIntoView on the element with the text, data-seek set
test("UAC 1.2 does not stop at UAC 1.20, and a label no document names leaves the pick") // doc with only "UAC 1.20" → pick unchanged, no data-seek
// AnswersPanel.test.tsx (fixture page: Q1 open, Q2 answered, Q4 open, Q3 closed)
test("a question focus shows its card and puts the cursor in its answer")       // focus {q:4,n:1} → document.activeElement is "Answer to Q4"
test("a focus on an answered question switches the filter to Answered")         // {q:2} → "Show" select value "answered", article Q2 present
test("a focus on a closed question says so")                                    // {q:3} → "Q3 is not on the questions page, or it is closed."
// index.test.tsx
test("a UAC badge opens the Documents tab and a question badge the Analysis tab at its card")
//   status.files has test-analysis/journeys.json, inputs has a requirement naming "UAC 1.2";
//   click "Open UAC 1.2 in the documents" → tab Documents aria-selected;
//   back to Analysis, click "Show Q1 in the answers (open)" → tab Analysis, activeElement "Answer to Q1"
```

- [ ] **Step 2: Run to verify it fails.** Run: `npm test -- tests/screens/TestCaseGenerator/DocumentsPanel.test.tsx tests/screens/TestCaseGenerator/AnswersPanel.test.tsx tests/screens/TestCaseGenerator/index.test.tsx`. Expected: FAIL.
- [ ] **Step 3: Implement** the seek state, the DocumentsPanel seek, the AnswersPanel focus, and the `data-question` attribute.
- [ ] **Step 4: Run to verify it passes.** Same command. Expected: PASS.
- [ ] **Step 5: Commit** with `feat(v2): journeys badges open Documents at a UAC and the answers at a question`.

---

### Task 8: Merge, full gates, backlog, hand checks

**Files:**
- Modify: `docs/backlog.html` (a `done` entry for the native journeys diagram, with the hand checks below as owed)

- [ ] **Step 1: Leave the worktree and merge, in the main checkout**
  - Inside the worktree, run `cmd /c rmdir node_modules`. That removes the junction only: never `--force` a worktree removal with the junction still in place.
  - Then `git worktree remove ../tcm-native-journeys-web`.
  - Then `git merge --no-ff feat/native-journeys-web`.
- [ ] **Step 2: Run the gates, one at a time.** Each must pass:
  - `npx tsc --noEmit`
  - `npm test`. One App.test flake that passes on a re-run is the known one.
  - `npm run build`
  - `cd src-tauri && cargo test --tests`
  - `cargo test --test bindings`. Then check that `git status` shows no change to `src/bindings.ts`.
- [ ] **Step 3: Add the backlog entry**, and commit it with `docs(v2): backlog entry for the native journeys diagram`.
- [ ] **Step 4: Run the hand checks** in `npm run tauri dev`, with Experimental on and a workspace that has `journeys.json` (or ask the owner). jsdom cannot see any of these:
  1. The canvas lines up:
     - Cards sit exactly on the connector ends at 100%, 50% and 300% zoom.
     - Labels sit beside their line, and arrowheads point into the card edge.
     - Step for step and line for line, it matches the wiki SVG opened beside it.
  2. Pan and zoom:
     - Dragging on a card pans, and dragging on a badge or fold button clicks it instead.
     - Ctrl+wheel zooms about the cursor.
     - Tabbing through 30+ steps keeps each focused card in view, with no drift of the map (Review Focus 1).
  3. Hovering or focusing a decision lights its branches and end steps, and the arrowheads light too.
  4. The notes tooltip:
     - It appears on hover and on keyboard focus.
     - It is text only.
     - A press dismisses it.
  5. Folding:
     - Folding lane 1 of the example keeps the shared "Open the Documents page" step and its row, and pulls lane 2 up.
     - Lines into lane 2 still meet their cards.
     - Unfolding restores the drawing exactly.
  6. The UAC filter dims non-matching steps in light, dark and one seasonal theme. All tones are readable in each.
  7. A UAC badge opens Documents, scrolled to and outlined at the first "UAC 1.2". A UAC no page names opens the tab only.
  8. Question badges:
     - A Q badge on an open question scrolls the Analysis tab up to that card, with the cursor in its answer box.
     - After answering and saving, the dot goes away once the page re-reads.
  9. Full screen:
     - It opens fitted, and fold and filter carry over.
     - A badge there closes it, then acts.
     - Escape returns focus to the Full screen button.
  10. Performance: a 300-step layout (15 × 20) pans, zooms and hovers smoothly, with no visible lag on hover.
  11. Fallback: delete a node's `uac` in `journeys.json` and press Refresh. The picture shows with the check's sentence. Restoring the node and refreshing brings the native view back.
- [ ] **Step 5:** Report the hand-check results to the owner. Merging to `main` and shipping a beta follow the usual "merge and ship" flow.
