# Original diagram style Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Bring back the original look for the journeys chart (in the app and on the wiki), and move the in-app keys of the journeys chart and the mind map into each view's top bar.

**Architecture:** The published journeys SVG reverts to the byte-equal `flowkit.py` drawing. The native chart keeps its geometry and behaviour and changes only its styling. The mind map gets a keyless drawing variant and a list of key items, both from Rust. A new read command serves them, and the Design tab shows its key in its toolbar.

**Tech Stack:** Rust (Tauri 2, tauri-specta), React 19 + TS, Tailwind tokens, vitest + jsdom.

**Spec:** `docs/superpowers/specs/2026-12-14-original-diagram-style-design.md`

## Global Constraints

**Branch and process:**
- Work on branch `feat/original-diagrams` in the main checkout.
- Run one build or test command at a time.
- Never set `CARGO_TARGET_DIR`.

**Rust:**
- Rust tests live only in `src-tauri/tests/suite/<module>.rs`, with a `mod` line in `suite/main.rs`.
- Regenerate the bindings with `cd src-tauri && cargo test --test bindings`, and never hand-edit `src/bindings.ts`.

**Webview:**
- Theme tokens only, never a hex colour. Icons come from `src/lib/actionIcons.ts`.
- No button label ends in "…".
- `tests/ui-consistency.test.ts` must stay green and must not be weakened.
- One job per file.
- A Rust-drawn SVG is shown only as a blob-URL `<img>` via `useSvgImageUrl` (ruling R1), never inline and never a data URL.

**Errors:** user-facing errors are sentences that name no path or URL.

**Unchanged:**
- The published `test-cases.svg`, which must stay byte-equal to `src-tauri/tests/fixtures/skills/test-cases-example.svg` and the other mind map goldens.
- Click, light, pulse, filter, fold, UAC link and Back behaviour.

**Commits** use a bash heredoc ending `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Never stage `.superpowers/`.

## Review Focus

1. **Keyboard focus and the edge chips.**
   - A step's focus ring is still fully visible.
   - The UAC and Q chips on its edge stay clickable buttons.
   - They are not clipped by the card's `overflow-hidden`: the chips must sit outside the clipped face.
2. **Fallbacks keep their key.** A mind map whose `test-cases.json` is missing or invalid still shows `test-cases.svg` with its key inside. A History (cleared) copy reads through `cleared`.
3. **The diamond's label.** A decision's label stays inside the diamond's inscribed rectangle: the b2a503d1 rule, kept.
4. **Dark mode.**
   - Lane panels, chips and swatches use tokens, so they flip with the theme.
   - The mind map's key swatches are pictures with their own white ground, so they read on a dark bar.
5. **No surprise in the published journeys picture.** `journeys-example.svg` and `journeys-routes.svg` match byte for byte again.

---

### Task 1: The published journeys picture returns to the original style

**Files:**
- Modify:
  - `src-tauri/src/skills/draw/journeys/svg.rs`
  - `src-tauri/src/skills/draw/palette.rs`
  - `src-tauri/src/mcp/skill_tools.rs`
- Test:
  - `src-tauri/tests/suite/skill_draw_journeys.rs`
  - `skill_draw_entry.rs`, `skill_routes.rs` and `skill_tools.rs` as they need

**Interfaces:**
- Produces: `journeys::draw(&Layout) -> Drawn`, with output byte-equal to the `flowkit.py` goldens again.

- [ ] **Step 1: Restore the exact golden tests.** In `skill_draw_journeys.rs`:
  - `example_matches_golden` and `routes_example_matches_golden` assert `drawn(...).svg == GOLDEN_SVG` exactly, as they did at `138c086d~1`;
  - remove `same_but_for_shapes`, `split`, `rect_of_human` and the shape-only tests added by 138c086d and fbe3dceb (`kinds_svg`, `shapes_with` and their users);
  - add `fn every_kind_uses_the_original_radius()`. It draws one node of each kind and asserts that human and system rects carry `rx="6"`, outcome, stop and question carry `rx="22"`, the decision is a `<polygon` with 4 points, and no `<polygon` other than the decision appears.
- [ ] **Step 2: Run and see them fail.** Run `cd src-tauri && cargo test --test suite skill_draw_journeys::`. Expected: FAIL, because the shapes differ.
- [ ] **Step 3: Revert the drawing.** Restore `svg.rs` and `palette.rs` to their `138c086d~1` drawing (`git show 138c086d~1:<path>`), keeping any later unrelated change (`git log fbe3dceb..HEAD` shows none for these files).
- [ ] **Step 4: Keep the tool description.** In `skill_tools.rs`, keep the description naming every kind, reworded to the original words: `human` (a user action), `system` (a system response), `decision` (a question with labelled branches, drawn as a diamond), `outcome` (a successful end), `stop` (an end the system does not accept, drawn red as Not accepted) or `question` (an end at an open question). Update any test that pins that string.
- [ ] **Step 5: Run the tests.** Run `cargo test --test suite skill_draw_journeys:: skill_draw_entry:: skill_routes:: skill_tools::`. Expected: PASS.
- [ ] **Step 6: Commit** with `fix(v2): the published journey picture is drawn in its original style again`.

### Task 2: A keyless mind map and its key items, served by one read command

**Files:**
- Modify:
  - `src-tauri/src/skills/draw/mindmap/svg.rs`
  - `src-tauri/src/skills/draw/mindmap/mod.rs` (exports)
  - `src-tauri/src/commands/skill_workspace.rs`
  - `src-tauri/src/lib.rs` (register the command)
  - `src/bindings.ts` (generated)
- Create:
  - `src-tauri/src/skills/draw/mindmap/key.rs`: the key item swatches
  - `src-tauri/src/skills/workspace/mindmap_read.rs`: reads `test-cases.json` like `journeys_read.rs`
- Test: `src-tauri/tests/suite/skill_mindmap_view.rs` (plus its `mod` line)

**Interfaces:**
- Produces:
  - `mindmap::draw_map_keyless(c: &Checked) -> DrawnMap`. It is the same drawing with the title and subtitle kept, the legend left out, and the map moved up by the legend's height, so the first branch starts 24 px below the subtitle (or the title when there is none). `height` shrinks by the same amount. `draw_map(c)` is unchanged and still byte-equal to every mind map golden.
  - `#[derive(Serialize, specta::Type)] pub struct MapKeyItem { pub swatch: String, pub label: String }`. `swatch` is a complete small SVG drawn with the same helpers `legend()` uses (`chip`, `priority_tag`, `ado_tag`, `tag_mark`, the layer and scenario rects, and the `TYPES` branch-and-box marks), on its own white ground, and sized to its content plus 4 px padding.
  - `mindmap::key_items() -> Vec<MapKeyItem>`. In legend order, the labels are exactly:
    - "Functional layer"
    - "Test scenario"
    - "UAC for every test case after that branch"
    - "Priority of the test case" (with all of P1, P2 and P3 in one swatch)
    - "Positive test case"
    - "Negative test case"
    - "Edge test case"
    - "Not in ADO yet"
    - "Test case ID in ADO"
    - "Tag of the test case, to its right"
  - `#[derive(Serialize, specta::Type)] pub struct SkillMindmapView { pub svg: Option<String>, pub key: Vec<MapKeyItem>, pub reason: Option<String> }`. When the json reads and checks, it has `svg: Some(keyless)` and the key. Otherwise it has `svg: None`, an empty key, and `reason` set to one sentence that names no path.
  - Command `skill_mindmap_view(organization: String, feature: String, cleared: Option<String>) -> Result<SkillMindmapView, String>`. It is Experimental-gated, uses `read_root_of(cleared)` and `blocking`, and mirrors `skill_journeys_layout`. The reader runs `expand_blocks`, then `check(spec, <the same pages flag the draw path uses>)`, then `draw_map_keyless`, reading only inside the feature's workspace with the existing read helpers and cap.
- Consumes: `mindmap::{check, expand_blocks, Checked, DrawnMap}`.

- [ ] **Step 1: Write the failing tests** in `skill_mindmap_view.rs`:
  - `keyless_has_no_legend_text`: draws `test-cases-example.json` keyless, and asserts the result contains none of the legend sentences, still contains the title, and has a smaller height than `draw_map`.
  - `keyed_map_still_matches_golden`: `draw_map` equals `test-cases-example.svg` byte for byte.
  - `key_items_in_order`: checks the 10 labels above, and that each swatch starts with `<svg` and has a viewBox.
  - `view_reads_workspace`: a temp work root with `<org>/<feature>/test-design/test-cases.json` gives `svg` Some and 10 key items.
  - `view_reason_when_missing_or_invalid`: a missing file and an invalid file each give `svg` None, and a `reason` that contains no `\\`, `/` or `.json`.
  - `view_refused_when_experimental_off`, if the suite has a helper for it, like the journeys command's test.
- [ ] **Step 2: Run them and see them fail.** Run `cd src-tauri && cargo test --test suite skill_mindmap_view::`. Expected: FAIL (does not compile).
- [ ] **Step 3: Implement** `draw_map_keyless`, `key.rs`, `mindmap_read.rs` and the command, and register it in `lib.rs`.
- [ ] **Step 4: Run the tests.** Run `cargo test --test suite skill_mindmap_view:: skill_draw_mindmap` (and whichever mind map golden modules exist), then `cargo test --test bindings`. Expected: PASS, with `src/bindings.ts` regenerated.
- [ ] **Step 5: Commit** with `feat(v2): the mind map can be drawn without its key, and its key comes as items`.

### Task 3: The native journeys chart in the original style, key in the top bar

**Files:**
- Modify, in `src/screens/TestCaseGenerator/journeys/`:
  - `journeyKinds.ts`
  - `JourneyCard.tsx`
  - `JourneyLanes.tsx`
  - `JourneyEdges.tsx` (arrow colour and label halo only)
  - `JourneysToolbar.tsx`
  - `src/index.css`, only if a lane or halo rule needs it
- Create: `src/screens/TestCaseGenerator/journeys/JourneysKey.tsx`, the key, split out of the toolbar.
- Test: `tests/screens/TestCaseGenerator/journeys/*.test.tsx`, the existing files plus `JourneysKey.test.tsx`.

**Interfaces:**
- Consumes: the `JourneyGeometry` and `JourneyNode` bindings, unchanged.
- Produces:
  - `JourneyShape = "box" | "diamond" | "pill"`;
  - `JOURNEY_KINDS[kind]` = `{ word, shape, tone, edge, Icon: … | null }`.

  The words are:

  | Kind | Word |
  |---|---|
  | human | "User action" |
  | system | "System response" |
  | decision | "Decision" |
  | outcome | "Outcome" |
  | stop | "Not accepted" |
  | question | "Open question" |

  Only `human` has an icon (`IconStepHuman`). Shapes: human and system are `box`, decision is `diamond`, and the rest are `pill`.

- [ ] **Step 1: Update and add tests.**
  - In the existing tests, replace `data-shape` expectations of `manual-input`, `process` and `terminator` with `box`, `diamond` and `pill`, and the words "User input"/"Process" with "User action"/"System response".
  - New assertions:
    - a human card renders the person icon, and a system card renders no `svg[aria-hidden]` icon in its face;
    - UAC and Q chips are rendered outside `[data-face]` (they are not descendants of the face) and still call `onBadge`;
    - each lane panel has a numbered circle element containing the lane number, and keeps its fold button by its accessible name;
    - `JourneysKey` lists the kinds present in the geometry's words. It lists "UAC that states the step" only when some node has a UAC, "Open question" (chip) only when some node has a question badge, and "In the product today" only when some node has `existing`. Its list has `aria-label="Key"`.
    - `JourneysToolbar` renders `JourneysKey` to the right of the filter, in the same row, with `justify-between`.
- [ ] **Step 2: Run and see the new assertions fail.** Run `npx vitest run tests/screens/TestCaseGenerator/journeys`.
- [ ] **Step 3: Implement the styling.**
  - Box: `rounded-md`. Pill: `rounded-full`. The diamond keeps the clip-path and outline SVG, with its content in the inscribed rectangle.
  - Faces carry the tone's pale fill and coloured border: info, border-strong over surface-2, warning, success, danger, and dashed warning for a question.
  - Chips sit in an absolutely positioned row at the card's top-left (`-top-2 left-1.5`, above the face), outside the clipped face. UAC is `bg-accent text-on-accent`, Q is `bg-warning text-on-status`, and Existing is `bg-muted text-on-status`.
  - Lanes are rounded panels (`rounded-lg border`) inset a few px from the lane box, alternating `bg-info/5 border-info/30` and `bg-success/5 border-success/30`, with a number circle `bg-text text-surface` and a bold title.
  - Edges are drawn in `text-muted` grey, and labels get a `paint-order: stroke` halo in the surface colour.
  - Lit, dim and faded states keep today's behaviour.
- [ ] **Step 4: Run the tests.** Run `npx vitest run tests/screens/TestCaseGenerator tests/ui-consistency.test.ts`, then `npx tsc --noEmit`. Expected: PASS, 0 errors.
- [ ] **Step 5: Commit** with `feat(v2): the journeys chart is drawn in the original picture's style, its key in the top bar`.

### Task 4: The Design tab shows the keyless mind map with its key in the top bar

**Files:**
- Modify:
  - `src/screens/TestCaseGenerator/DesignPanel.tsx`
  - `DiagramImage.tsx` and `DiagramFullScreen.tsx` (an optional `toolbar?: ReactNode` slot, shown at the left of the controls row in both views)
  - `src/screens/TestCaseGenerator/queries.ts` (a `useMindmapView` query, keyed in `cacheKeys` if persistent, or a plain `useQuery` like the journeys layout query; follow whatever the journeys layout query does)
- Create:
  - `src/screens/TestCaseGenerator/MindMapKey.tsx`: each item's swatch as `<img>` via `useSvgImageUrl`, beside its label text, in a wrapping list with `aria-label="Key"`;
  - `src/screens/TestCaseGenerator/MindMapView.tsx`
- Test:
  - `tests/screens/TestCaseGenerator/MindMapView.test.tsx`
  - the existing `DesignPanel` tests

**Interfaces:**
- Consumes `commands.skillMindmapView(org, feature, cleared)` from Task 2.
- Produces `MindMapView({ org, feature, fileSvg }: { org: string; feature: string; fileSvg: string | undefined })`:
  - **While the view loads:** shows `fileSvg` as `DiagramImage` with no toolbar, or nothing if `fileSvg` is undefined.
  - **When `svg` is Some:** shows `DiagramImage svg={svg} toolbar={<MindMapKey items={key} />}`.
  - **When `svg` is None or the command fails:** shows `DiagramImage svg={fileSvg}`, which is today's view.

- [ ] **Step 1: Write the failing tests.**
  - With a mocked command returning a keyless svg and 2 key items, a list named "Key" shows both labels, and the image's alt is "Mind map of the test cases".
  - With `svg: null` and a reason, the file svg is shown and no Key list appears.
  - A command rejection falls back the same way.
  - Opening full screen shows the same Key list in the full-screen bar.
  - For a cleared History copy, the command is called with the cleared stamp (`useClearedStamp`).
- [ ] **Step 2: Run and see them fail.** Run `npx vitest run tests/screens/TestCaseGenerator/MindMapView.test.tsx`.
- [ ] **Step 3: Implement.** `DesignPanel` renders `MindMapView` in place of the direct `DiagramImage` and passes `map.data` as `fileSvg`.
- [ ] **Step 4: Run the tests.** Run `npx vitest run tests/screens/TestCaseGenerator tests/ui-consistency.test.ts`, then `npx tsc --noEmit`. Expected: PASS.
- [ ] **Step 5: Commit** with `feat(v2): the Design tab's mind map shows its key in the top bar`.
