# Interactive mind map on the Design tab (design)

Owner, 14 December 2026: "For the diagrams dont make it fully original. It should look similar but it
should have functions like highlighting on hover, collapsible, etc." — then, on the proposal: "Yes, the
mind map shown in the design page."

## Why

The journeys chart (Analysis) is native and already has hover highlighting, lane folding, zoom, pan and
full screen. The test case mind map (Design) is still a flat picture drawn by Rust (`draw_map_keyless`),
so nothing on it reacts. The owner wants it to look like the original mind map but behave like the
journeys chart.

## Goals

- The Design tab's mind map is drawn natively (React DOM + one SVG connector layer), looking like the
  original: dark root, blue functional layers, grey test scenarios, branch lines, test cases as rows with
  id, title, priority box, ADO id box and tag pills, the kind (positive/negative/edge) written on the
  case's branch line in its colour, UAC chips on branches and cases.
- **Hover** (or keyboard focus) on a node lights its whole branch: the path from the root to it, and
  everything under it (sub-nodes, cases, their lines). On a test case: the path from the root to it.
  Everything else fades (lower opacity). Leaving clears it.
- **Collapsible:** every non-root node with something under it has a fold button (`aria-expanded`). A
  folded node shows one line instead of its subtree: "{n} test cases" (count of all cases under it);
  the map closes up the space. **Expand all** and **Collapse all** in the top bar (Collapse all folds
  every depth-1 node). Folds are kept while the person stays on the feature (state keyed by feature, so
  a tab switch inside the workspace keeps them; another feature starts unfolded).
- **Same controls as journeys:** pan and zoom (`components/PanZoom`), full screen, the key in the top bar.
- **Keyboard:** nodes and cases are reachable with Tab; Enter or Space on a node folds or unfolds it.
- **Key:** a native key in the top bar (theme tokens), replacing the Rust swatch pictures for this view:
  Functional layer, Test scenario, UAC chip, Priority 1/2/3, Positive/Negative/Edge, Not in ADO yet,
  Test case ID in ADO, Tag.

## Non-goals

- The published wiki picture (`test-cases.svg`) does not change.
- No editing of the map, no clicking a case to open it elsewhere (owner did not ask; not offered).
- The journeys chart is not changed.

## Constraints

- Theme tokens only (no hex in the webview). Tones: root `bg-text text-surface`; layer
  `border-info bg-info/10`; scenario `border-border-strong bg-surface-2`; positive `success`,
  negative `danger`, edge `warning` (line and border in the tone, face `/10`); UAC chip
  `bg-accent text-on-accent`; priority 1 solid (`bg-text text-surface`), 2 and 3 outlined; ADO box mono,
  "Not in ADO" muted; tags outlined muted pills. Kind words: "Positive", "Negative", "Edge".
- No file or wiki text is ever rendered as HTML (text nodes only); untrusted SVG is not used by the
  native view at all.
- Rust gives the webview the data, the webview lays it out: Rust returns the checked tree and the column
  geometry (x and width per depth, the leaf column) from the existing `layout.rs`; the webview ports
  `height`/`place` (vertical placement), so a fold re-lays out without a round trip. Row pitch 28,
  node heights from `layout.rs` (root 56, layer 44, scenario 40, leaf 22), gaps as `gap_for`.
- When the tree cannot be given (no file, too large, not JSON, fails checks), the view falls back
  exactly as today: the keyed published picture, or the keyless picture with its reason.
- Large maps: a few hundred cases must hover and fold without visible lag (memoised rows, like
  `JourneyCard`).

## Approaches

1. **Native DOM + SVG lines, layout in the webview from a Rust tree (chosen).** Same pattern as the
   journeys chart, so hover, focus, fold and zoom reuse what exists; fold re-layout is instant.
2. Make the Rust SVG interactive (ids on elements, script-free hover via CSS) — rejected: the SVG is
   shown as an `<img>` (ruling R1, untrusted SVG never inlined), so it cannot react, and folding would
   need Rust to redraw per click.
3. Rust lays out every fold state — rejected: a round trip per click and duplicated fold logic.

## Left to the builder

Component split inside `src/screens/TestCaseGenerator/mindmap/`, exact class names, test names, fade
opacity, the fold button glyph (from `actionIcons`, reuse the lane fold icons).
