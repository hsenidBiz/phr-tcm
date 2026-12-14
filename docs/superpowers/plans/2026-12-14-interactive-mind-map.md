# Interactive Mind Map Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Design tab's test case mind map is drawn natively in the original style, with hover highlighting, foldable branches, Expand all / Collapse all, keyboard, zoom, full screen and a native key.

**Architecture:** Rust's `skill_mindmap_view` additionally returns the checked tree and the column geometry; a pure webview model lays it out with folds and answers hover queries; a canvas component renders it inside the shared `PanZoom` viewport, like the journeys chart.

**Tech Stack:** Rust + serde + specta (tauri-specta bindings), React 19 + TS, vitest + jsdom (`fireEvent`).

**Spec:** `docs/superpowers/specs/2026-12-14-interactive-mind-map-design.md`

## Global Constraints

- Theme tokens only in the webview, no hex; icons only from `src/lib/actionIcons.ts`; no button label ends in "…" or "..."; never weaken `tests/ui-consistency.test.ts`.
- Rust tests only under `src-tauri/tests/suite/` (existing module `skill_mindmap_view.rs`); `src/bindings.ts` only regenerated with `cd src-tauri && cargo test --test bindings`, never hand-edited. Never set CARGO_TARGET_DIR.
- File text is rendered as text nodes only, never HTML.
- Geometry constants (from `src-tauri/src/skills/draw/mindmap/layout.rs`): ROOT_H 56, LAYER_H 44, SCEN_H 40, LEAF_H 22, PITCH 28, STUB 16, TOP 168 (the webview starts at a small top margin instead, since the header/legend are not drawn), gaps: 0 under a node holding cases, 26 under the root, 12 below; a node's min height is (depth 1 ? 44 : 40) + 8; a folded node's height is that min.
- Copy: fold buttons "Fold {label}" / "Unfold {label}"; folded line "{n} test cases" ("1 test case"); toolbar "Expand all", "Collapse all"; kind words "Positive", "Negative", "Edge"; key labels "Functional layer", "Test scenario", "UAC for every test case after that branch", "Priority of the test case", "Not in ADO yet", "Test case ID in ADO", "Tag of the test case".
- One job per file; new webview files under `src/screens/TestCaseGenerator/mindmap/`.

## Review Focus

- A map with one huge branch (300 cases): hover and fold stay responsive (memoised rows; hover state lives in the canvas, rows re-render only when their lit/faded state changes).
- Folding the node that holds keyboard focus or the hovered node: focus moves to the fold button that stays visible, hover clears, nothing points at a removed row.
- A node with both `children` and `cases` (the drawer gives cases priority at depth > 0): the model follows `layout.rs` exactly, so the native map and the picture agree.
- Labels and titles with markup characters (`<b>`, `&amp;`) show literally.
- Switching feature resets folds; switching Design ⇄ Analysis inside one feature keeps them.

---

### Task 1: Rust gives the tree and columns

**Files:**
- Modify: `src-tauri/src/skills/workspace/mindmap_read.rs`, `src-tauri/src/skills/draw/mindmap/layout.rs` (only if a `pub` accessor is needed), `src-tauri/src/skills/draw/mindmap/mod.rs` (re-export), `src/bindings.ts` (regenerated)
- Create: `src-tauri/src/skills/draw/mindmap/tree.rs` (the serialisable tree, one job)
- Test: `src-tauri/tests/suite/skill_mindmap_view.rs`

**Interfaces:**
- Produces (specta types):
  - `MapCase { id: String, title: String, kind: String, priority: String, ado: Option<String>, tags: Vec<String>, uac: Vec<String> }` — `kind` is the case `type`; `tags` are `own_tags`; `ado` only when truthy; strings via `py_str` as the drawer does.
  - `MapNode { label: String, uac: Vec<String>, children: Vec<MapNode>, cases: Vec<MapCase> }` — built with `layout::build_root` semantics (root label `root` or "Test cases"; non-objects skipped).
  - `MapColumns { x: Vec<i64>, w: Vec<i64>, leaf_x: i64, leaf_w: i64, width: i64 }` from `layout::columns(max_depth, tags_width)` (leaf_w = LEAF_W 560).
  - `MapTree { root: MapNode, columns: MapColumns, total: u32 }`.
  - `SkillMindmapView` gains `map: Option<MapTree>`, set whenever `svg` is set (same checked spec), `None` on every fallback.
- [ ] Step 1: failing tests in `skill_mindmap_view.rs`: the example workspace's view has `map` with `total` equal to the number of cases in the fixture, the root label, the first topic's label, a case's id/title/kind/priority/tags/uac matching the fixture; `columns.x[0] == 30` and `leaf_w == 560`; every fallback case already tested has `map == None`; a label `"<b>x</b>"` comes back verbatim.
- [ ] Step 2: `cd src-tauri && cargo test --test suite skill_mindmap_view::` fails.
- [ ] Step 3: implement `tree.rs` (`pub fn map_tree(spec: &Value) -> MapTree`), wire it into `mindmap_in`.
- [ ] Step 4: `cargo test --test suite skill_mindmap_view::` and `skill_draw_mindmap` (if present) pass; `cargo test --test bindings` regenerates `src/bindings.ts`; `npx tsc --noEmit` clean.
- [ ] Step 5: commit `feat(v2): the mind map view also gives its tree and columns`.

### Task 2: The webview model

**Files:**
- Create: `src/screens/TestCaseGenerator/mindmap/mindMapModel.ts`
- Test: `tests/screens/TestCaseGenerator/mindmap/mindMapModel.test.ts`

**Interfaces:**
- Consumes `MapTree`, `MapNode`, `MapCase` from `src/bindings.ts`.
- Produces:
  - Node ids are paths: root `"n"`, children `"n.0"`, `"n.0.2"`; case ids `"{nodeId}/c{i}"`.
  - `layoutMap(tree: MapTree, folded: ReadonlySet<string>): MapLayout` with `MapLayout = { nodes: PlacedNode[]; cases: PlacedCase[]; lines: MapLine[]; width: number; height: number }`; `PlacedNode = { id, depth, label, uac, x, w, h, cy, foldable: boolean, folded: boolean, count: number }` (`count` = cases under it, all depths); `PlacedCase = { id, nodeId, case: MapCase, x, cy }`; `MapLine = { id, from: string, to: string, points: [number, number][], kind: "branch" | "positive" | "negative" | "edge" }` (the trunk-and-stub routes of `svg.rs` `trunk`/`draw`).
  - `litBy(layout: MapLayout, id: string | null): ReadonlySet<string> | null` — null when nothing hovered; otherwise the ids (nodes, cases, lines) on the path root→id plus, for a node, everything under it.
  - `foldableIds(tree): string[]` and `depthOneIds(tree): string[]` for Expand all / Collapse all.
- [ ] Step 1: failing tests: positions for a small tree equal the Rust drawer's (port `height`/`place`; assert cy values for a 2-topic, 3-case tree computed by hand from the constants); folding a node removes its descendants from `nodes`/`cases`/`lines`, gives it `count`, and the nodes below move up by the freed height; `litBy` on a case returns its ancestors and their lines but not siblings; `litBy` on a depth-1 node includes its whole subtree; a node with both children and cases lays out its cases only (as `layout.rs`).
- [ ] Step 2: `npx vitest run tests/screens/TestCaseGenerator/mindmap` fails.
- [ ] Step 3: implement (pure functions, no React).
- [ ] Step 4: tests pass; `npx tsc --noEmit` clean.
- [ ] Step 5: commit `feat(v2): a layout model for the native mind map, with folds and hover paths`.

### Task 3: The native mind map view

**Files:**
- Create under `src/screens/TestCaseGenerator/mindmap/`: `MindMapCanvas.tsx` (viewport, hover state, lines layer), `MindMapNodeCard.tsx` and `MindMapCaseRow.tsx` (memoised), `MindMapNativeKey.tsx`, `mindMapTones.ts` (kind → token classes table)
- Modify: `src/screens/TestCaseGenerator/MindMapView.tsx` (native when `map` is present, picture fallbacks as today), the Design tab's parent state for folds keyed by feature (`WorkspaceView.tsx` or `DesignPanel.tsx`, whichever already outlives a tab switch — WorkspaceView does), full screen via the existing `DiagramFullScreen` pattern or a mind-map one mirroring `journeys/JourneysFullScreen.tsx`
- Test: `tests/screens/TestCaseGenerator/mindmap/MindMapCanvas.test.tsx`, update `tests/screens/TestCaseGenerator/MindMapView*.test.tsx` if they assert the picture for the happy path

**Interfaces:** consumes Task 2's model; `MindMapView({ org, feature, fileSvg, folded, setFolded })`.
- [ ] Step 1: failing tests: with `map` present the view renders a "Mind map of the test cases" region with the root label, layer and scenario labels and case titles as text (no `<img>`); hovering (mouseEnter) a scenario marks its cases lit and another scenario's cases faded (data attributes, e.g. `data-lit`/`data-faded`), mouseLeave clears; the fold button "Fold {label}" hides that node's cases, shows "{n} test cases", toggles `aria-expanded`; Enter on a focused node card folds it; "Collapse all" folds every depth-1 node and "Expand all" unfolds all; folds survive switching Design → Analysis → Design and reset on another feature; a label `"<b>x</b>"` renders literally; the key shows every key label from the Global Constraints; without `map` the existing picture fallbacks still render.
- [ ] Step 2: `npx vitest run tests/screens/TestCaseGenerator` fails on the new tests.
- [ ] Step 3: implement. Lines: one `<svg>` layer under the cards (`currentColor` strokes with token text classes). Fade = reduced opacity on non-lit items while something is hovered. The fold button sits on the node's right edge; focus moves to it after folding if the focused element disappeared.
- [ ] Step 4: `npx vitest run tests/screens/TestCaseGenerator tests/ui-consistency.test.ts tests/lib` passes; `npx tsc --noEmit` clean.
- [ ] Step 5: commit `feat(v2): the Design tab's mind map is drawn natively, with hover paths and folding branches`.
