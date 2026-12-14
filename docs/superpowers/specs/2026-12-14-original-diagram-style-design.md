# Journeys and mind map in the original picture's style: design

Date: 2026-12-14. Approved by the owner in chat, against a mockup ("That looks great, implement this. This should also apply for the diagram in Design tab as well").

## Intent

The owner prefers the look of the skill's original journeys picture (the `flowkit.py` drawing, `src-tauri/tests/fixtures/skills/journeys-example.svg`) to the standard flowchart shapes 2.5.3-beta.13 introduced. The key may move to a better place than inside the picture. The Design tab's mind map gets the same treatment: its key leaves the picture for the view's top bar.

## Goals

**Analysis tab, native journeys chart** (`src/screens/TestCaseGenerator/journeys/`):

- Each step kind returns to the original look, drawn with theme tokens:

  | Kind | Look |
  |---|---|
  | User action (`human`) | pale info-tinted rounded box, info outline, with the person glyph |
  | System response (`system`) | pale grey rounded box, strong border, no glyph |
  | Decision | amber diamond |
  | Outcome | green pill |
  | Not accepted (`stop`) | red pill |
  | Open question | dashed warning pill |

  An `existing` step keeps a dashed outline. Kinds other than User action draw no icon.
- **Chips sit on the box's top-left edge**, half over the border, as in the original:
  - UAC chips: solid accent fill with on-accent text (the app has no purple token);
  - Q chips: solid warning fill;
  - Existing: solid muted grey.

  They stay buttons with today's names and actions, including the open-question dot.
- **Lanes are separate tinted panels**: rounded, with a tinted fill and a matching soft border, alternating info and success tints. Each panel shows a numbered circle and a bold title, and keeps today's fold button.
- **Connectors are plain grey arrows.** Their labels ("Yes", "No") sit on a halo the colour of the surface.
- **The key** sits in the chart's top bar, right of "Show steps for", both inline and in full screen. Each swatch is drawn in the same shape and tone as the chart. Key entries:
  - the step kinds present;
  - a UAC chip "UAC that states the step";
  - a Q chip "Open question";
  - an Existing chip "In the product today", but only when that kind of chip is present.

**Published journeys picture** (`skills/draw/journeys/svg.rs`): returns to the original style. Revert what 138c086d and fbe3dceb changed in the drawing and the palette radii. The `draw_journeys` tool description keeps naming every kind, in the original words: user action, system response, decision, outcome, not accepted, open question. The wiki picture keeps its key inside, because the wiki has no top bar.

**Design tab mind map:**
- The mind map already has the original look, so it is unchanged.
- In the app, the picture is drawn without its key. The key's items are shown in the view's top bar, inline and in full screen. Each swatch is a small picture Rust draws with the same helpers the map uses, so it matches the map exactly.
- The published `test-cases.svg` is unchanged: it keeps its key, and the goldens stay byte-equal.
- If `test-cases.json` is missing or fails its checks, the tab shows `test-cases.svg` as today, with the key inside it.

## Non-goals

- No change to `journeys.json`, `test-cases.json` or the skills.
- No change to the click, light, pulse, filter, fold, UAC link or Back behaviour.
- No new dependency.

## Constraints

- Theme tokens only in the webview, and the ui-consistency gate untouched.
- Drawings with assistant text are shown only as blob-URL `<img>` (ruling R1). Key swatches contain only fixed text, but they use the same blob-image path anyway, so there is one way to show a Rust SVG.
- One job per file.
- A new command follows `skill_journeys_layout`:
  - it is Experimental-gated;
  - it takes the `cleared` parameter for History;
  - its errors are sentences that name no path;
  - its bindings are generated.

## Approaches

1. **Restyle the native chart, revert the published drawing, draw a keyless mind map for the app (chosen).** The chart and the wiki look alike again, and the key moves only where there is a top bar to hold it.
2. **Show the original SVG image in the Analysis tab.** Rejected: it loses the clicks, the filter, folding and Back.
3. **Crop the key out of the mind map image with a viewBox.** Rejected: the key sits between the title and the map, so cropping cannot remove it cleanly.

## Calls made (mine)

- The published pictures keep their key inside; only the app moves it.
- UAC chips use the accent colour.
- The mind map stays an image: it gets no clicks this round.
