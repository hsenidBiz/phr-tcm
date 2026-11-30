# Not checked review round: design

The owner asked on 30 November 2026 to build the backlog item "From a review of every Not checked note" (commit 623e4686). That item is the requirement. This document records how each part is built, and the calls the controller made where the item left a choice. Each call is marked **(call)**.

## Intent

Writers leave cases Not checked for three reasons, and each needs its own fix:
- **They didn't know a check exists.** Fix: say so in the rules they read first.
- **A real check is missing.** Fix: build the missing checks and the one missing action.
- **Not checked shows by design.** The area walk and clean-up steps show as Not checked, which hides the real gaps. Fix: label them for what they are.

## Goals

1. **Quick rules.** `QUICK_RULES` (`autorun/guide.rs`) and `roles/writer.md` name `expect_position` and `expect_style`, with one line each on what they check.

2. **expect_position holds on real layouts.** Reading the code points to three likely causes:
   - the two boxes are read in two separate calls, so a reflow between them gives a mismatch;
   - the 750 ms hold compares every reading against its first one, so slow settling (late fonts or images, animation tails) keeps restarting it;
   - a target that is briefly missing clears the hold.

   **(call)** The fix:
   - both boxes are read in one page call;
   - the hold compares each reading with the one before it (rolling), still within 1 px;
   - one missed reading during a hold restarts the hold but doesn't end the wait.

   Cases 151713, 151733 and 151826 become hand checks.

3. **Colour by name.** `expect_style` gains `colour`, a colour family: `{"kind":"expect_style","selector":..,"property":"color","colour":"green"}`.
   - The families are red, orange, yellow, green, blue, purple, pink, brown, grey, black and white.
   - **(call)** A family is judged from the computed colour's HSL:
     - black, white and grey by lightness and saturation first;
     - then the other families by hue ranges, with brown as a dark orange or red.
     - The thresholds are pinned in code and tests.
   - It is allowed only on colour properties: `color`, any `*-color`, `fill`, `stroke`.
   - It is exactly one of `equals`/`contains`/`not_equals`/`colour`.
   - The failure text is `color is rgb(128, 128, 128) (grey), expected green`.

4. **"No message appeared".** A new check, `expect_no_message`, with optional `within_ms` (default 1500, at most 10 000).
   - It passes when no page message has appeared since the step began, and none appears during `within_ms`.
   - A page message is anything the existing page-message reader (`page_messages.js`) recognises: a toast, an alert, or a validation or field error.
   - It uses the step observer (goal 6), so a toast that came and went is still caught.
   - Its failure names the message seen.
   - It sits after the action it covers.

5. **Centred and aligned.** `expect_position` gains new relations:
   - `centred_in`: horizontal centres within 2 px;
   - `centred_vertically_in`;
   - `left_aligned_with`, `right_aligned_with`, `top_aligned_with`: the edges within 1 px.

   **(call)** "Centred on the page" uses the page's main container as `relative_to`. There is no special page target. The guide says so.

6. **Text seen at any point in the step.** A new check, `expect_text_seen`, with `value` and `contains` (optional bool), plus `selector` (optional; scopes to an element's text).
   - It passes when the text appeared at any time since the step began, or is on the page now.
   - **(call)** The mechanism is a **step observer**:
     - the runner arms a small `MutationObserver` in every same-origin frame when a step begins;
     - it is re-armed after any action that loads a new document;
     - it records the text of added or changed nodes, and of elements the page-message reader recognises.
   - The record is read back before each re-arm and at the check, and is bounded: 500 entries of at most 300 characters each.
   - Input values are never recorded, and nothing recorded is shown unless a check names it.
   - Secrets: a recorded text only ever appears in a failure detail when it is the matched message for `expect_no_message`, and then through `capture_redact::redact_text`.

7. **Scroll.** A new action, `scroll`. Exactly one of:
   - `selector`: scroll that element into view, centred, like the click probe does;
   - `to`: `"top"` or `"bottom"`, with an optional `within` (a scrollable container's locator; otherwise the page).

   It is a driving action, not a check.

8. **Workbook sheet count.** `expect_download` gains `sheet_count: u32` for xlsx and xls only. It fails with `has 2 sheets (Summary, Detail), expected 1`. **(call)** It is a count only; sheet names can be added later if wanted.

9. **Area walk shown as covered.** Steps the area walk does are shown as "Covered by the area walk" instead of Not checked. They are never counted as unchecked, everywhere a step's status shows:
   - the case card;
   - the script editor;
   - the run review;
   - the run report.

   This covers:
   - opening steps marked `by_auto_run`;
   - the legacy shape: leading no-action steps whose whole-step note is about the area walk.
   - **Plus** one more shape, if the builder finds it in real scripts: a step-1 note that says the area walk opened the page, on a step that also has actions. Its note then shows as "Covered by the area walk: <note>".

   **(call)** This is a label only. The walk's arrival does not become step 1's check, because that would change what a pass means.

10. **Clean-up steps labelled.** A step with `cleanup: true` shows "Clean-up: <its note>" instead of Not checked, and is never counted as unchecked. This applies in the same four places, and the Playwright export writes `// Clean-up: ...` instead of `// TODO unchecked: ...`.

## Non-goals

- Colour shades beyond the eleven families, and names in other languages.
- A page-level position target.
- Sheet names in the sheet check.
- Changing what the area walk proves.
- Re-checking the 576 scripts. The repairs already went out.

## Anti-goals

- An input value or password reaching the step observer's record.
- `expect_no_message` passing because a toast vanished before it looked. The observer prevents this.
- A clean-up or area-walk label hiding a real unchecked expectation on a normal step.

## Constraints

- New action kinds follow the usual sites: validate, `is_check`, the exhaustive matches, `ACTION_KINDS` order, `EXAMPLES`, `describeAction.ts`, report wording, highlight and video marks, Playwright export, `case_values` (a literal checked against the case text, for `expect_text_seen.value` and the colour family's name).
- **Playwright export:**
  - `scroll` → `scrollIntoViewIfNeeded()` / `window.scrollTo`.
  - `expect_text_seen` and `expect_no_message` → refused, like `expect_dialog`, with a plain note.
  - The colour family → refused.
  - The new position relations → translated if the existing position export allows it, otherwise refused like other position relations.
- Rust tests go in `src-tauri/tests/suite/`, webview tests in `tests/`. Bindings are regenerated, never hand-edited.
- No hardcoded colours. Say "Auto Test". No button label ends in dots.

## Left to the builder

- The exact HSL thresholds (pinned by tests).
- The observer's script and how it is read back.
- How the legacy area-walk shape is recognised, from real scripts on disk (read-only).
