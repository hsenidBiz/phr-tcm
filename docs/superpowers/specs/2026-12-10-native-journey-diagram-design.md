# Native user-journey diagram in the Test Case Generator: design

Date: 2026-12-10. Status: direction approved by the owner in chat ("Yes, that's wonderful, continue"), 2026-12-10.

## Intent

The Analysis tab shows the user journeys as the SVG that TCM's Rust draws from the skill's `journeys.json`, displayed as an image: no theme, no clicks. The owner wants TCM's own rendering, "with our own custom flair using the UI tools we have", like the API Templates tree view (FlowMap), but for a complex flowchart. TCM becomes the skill's real interface; the wiki keeps getting the SVG exactly as today.

## Goals

- **Drawn from data.** The journeys are drawn natively from `test-analysis/journeys.json`. Steps are themed React cards, and connectors are SVG paths beneath them, inside the existing pan/zoom viewport (`src/components/PanZoom.tsx`), plus the full-screen view.
- **One layout implementation.**
  - Rust's existing placement and routing (`skills/draw/journeys/route.rs` and `validate.rs`, ported from the skill's `flowkit.py`) produce the geometry. The webview receives placed nodes and routed edges as data, and positions nothing itself.
  - The screen and the wiki SVG always agree, and the skill's chosen columns, rows and lanes are kept.
- **Step kinds.** Each kind (human, system, decision, outcome, stop, question) has its own token colour and an icon from `actionIcons.ts`:
  - decisions are drawn as a diamond-cornered card;
  - stops ("Not accepted") get the danger tone;
  - an open question node shows its Q numbers.
- **Interactions:**
  - **UAC badge:** opens the Documents tab at that label. Best effort: it scrolls to the first match in the requirement or solution page. A label with no match opens the tab only.
  - **Question badge (Q3):** opens the Analysis answer panel at that question's card, once the answer panel ships. An open question shows a dot until it is answered.
  - **Hover or focus on a step:** highlights its outgoing and incoming connectors and their end steps.
  - **Notes and `existing` references:** shown on hover and focus, as a popover with text only. They are not drawn permanently.
  - **Lanes (the numbered journeys):** each folds and unfolds. A folded lane keeps its title row.
  - **UAC filter:** dims every step that doesn't carry the chosen UAC.
  - **Keyboard:** steps are focusable in reading order (lane, row, column), and Enter opens their first badge.
- **Fallback.** When `journeys.json` is missing or fails the checks, the tab shows the SVG image as today, with the check's sentence.

## Non-goals

- No editing of the journeys in TCM, and no change to `journeys.json` or the skill.
- The wiki SVG is unchanged: publish still uploads the Rust-drawn SVG.
- The test case mind map is not in this round. It gets the same treatment in a later round, from `test-cases.json`.

## Constraints

- **The JSON is untrusted assistant output.** It is validated by the existing Rust checks before any geometry is returned. Labels are rendered as React text and never as HTML, and links are only the in-app badge actions.
- **The geometry comes from one new command,** `skill_journeys_layout(org, feature)` or equivalent. It reads only inside the feature's workspace, using the existing read helpers and cap, and it is Experimental-gated. Errors are sentences that name no path. The bindings are generated.
- Theme tokens only (works in dark mode and the seasonal themes), icons from `actionIcons.ts`, no label ending in "…", one job per file, and the ui-consistency gate untouched.
- Performance: at least 300 nodes stay smooth. Connectors go in one SVG layer, and cards are absolutely positioned DOM.

## Approaches

1. **Rust computes the geometry, React draws it (chosen).** One layout, the skill's grid kept, interactive and themed.
2. **A webview layout library (dagre or elkjs).** It is a new dependency, ignores the skill's grid and looks different from the wiki. Rejected.
3. **Restyle the SVG.** The SVG is untrusted, so it is only ever an `<img>`: it can't be styled or clicked. Rejected.

## Left to the builder

- The exact card styling within the tokens, the popover component (reuse the app's tooltip or popover), and the fold animation (none, or the app's standard).
- How the geometry type is shaped, as long as it is the route output (node boxes and edge polylines, with label positions) and nothing is recomputed in TypeScript.
