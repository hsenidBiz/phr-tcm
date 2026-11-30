# Not Checked Review Round Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** close the gaps found by reviewing all 412 Not checked notes:
- writers learn the checks that exist;
- `expect_position` holds on real layouts;
- four new checks or options and one new action fill real gaps;
- the area walk and clean-up steps stop showing as Not checked.

**Architecture:** the spec numbers the changes 1-10.
- New fields on `expect_style`, `expect_position` and `expect_download`.
- New action kinds: `scroll`, `expect_no_message` and `expect_text_seen`.
- A per-step text observer the runner arms in the page.
- Display labels for area-walk and clean-up steps in the webview, the report and the export.

**Tech Stack:** Rust (Tauri 2, serde, specta, calamine), CDP, React 19 + TS (vitest).

**Spec:** `docs/superpowers/specs/2026-11-30-not-checked-review-design.md` (the owner approved its calls on 30 November 2026).

## Global Constraints

- Paths are from the repository root `C:\Users\Admin\Desktop\Main Menu\Software\Personal Projects\Automated Test Cases Creator`. Run npm at the root and cargo in `src-tauri`.
- **Tests.**
  - Rust tests go only in `src-tauri/tests/suite/<module>.rs`, with a `mod` line in `suite/main.rs`.
  - Webview tests go in `tests/`, mirroring `src/`.
- **Running things.** One build or test command at a time. Never set `CARGO_TARGET_DIR`. Never stop processes by image name.
- **Bindings.** `src/bindings.ts` is regenerated with `cargo test --test bindings`, never hand-edited.
  - Any task that adds or changes Action fields regenerates it.
  - The same task adds the `describeAction.ts` case, keeps `npx tsc --noEmit` clean, and commits both.
- **Adding an action kind.** A new action kind is added at every site:
  - `validate`, `is_check` (checks only), `targets`/`targets_mut`;
  - `highlight::kind_of`, `seen_check::takes_many` and `is_check`;
  - `patterns::action_target`, `report::action_words`, `autorun_try::describe_action`;
  - `pw_export::translate::check_action` and the emitter;
  - `runner::changes_the_page` (pure checks are listed as not page-changing);
  - `loading::checks_for_loading` if relevant;
  - `ACTION_KINDS` (order matters, and so does the zipped test in `tests/suite/browser_actions.rs`);
  - an `action_help::EXAMPLES` entry;
  - `case_values::values_of_action` when it carries a literal checked against the case text;
  - `describeAction.ts`.
- **User-facing text.**
  - It says "Auto Test" and names no URL, server or login.
  - No button label ends in `...` or `…`.
  - No colour is hardcoded (use tokens).
  - The `tests/ui-consistency.test.ts` gate is never weakened.
- **Page text.** Never record or show an input's value or a password in anything read from the page by the new observer.
- **Commits** use a bash heredoc ending in `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. Never stage `.superpowers/` or `.test-cases/`.

## Review Focus

1. **A colour with alpha 0** (`rgba(0,0,0,0)`, transparent). It is a family of none, so it fails `colour: "black"` and the failure says `transparent`. Test it in Task 2.
2. **The observer survives a page load in the middle of a step** (a save that reloads), and texts seen before the load are kept. Test it in Task 4 with a fake driver that reports a new document.
3. **`expect_no_message` follows an action whose message appeared and vanished before the check ran.** It must fail and name the message. Test it in Task 4.
4. **`scroll` with `to: "bottom"` on a container that doesn't scroll** passes, as there is nothing to scroll, with a plain detail. A `selector` that matches nothing fails like a click does. Test it in Task 3.
5. **A clean-up step that also has a real expectation note in `Items` form.** The label applies to the step, and its items still list under "Clean-up:", not as Not checked. Test it in Task 6.

---

### Task 1: expect_position holds, plus new relations

**Files:**
- Modify: `src-tauri/src/browser/position.rs`
- Modify: `src-tauri/src/browser/expect.rs` (the `Check::Position` read, and the hold in `keep_looking`)
- Modify: `src/screens/AutoRun/describeAction.ts` (`RELATIONS` table)
- Modify: the `pw_export/translate.rs` position arm
- Test: `src-tauri/tests/suite/browser_position.rs` (or the existing position module), and `tests/screens/AutoRun/describeAction.test.ts`

**Interfaces:**
- `position::Relation` gains `CentredIn`, `CentredVerticallyIn`, `LeftAlignedWith`, `RightAlignedWith` and `TopAlignedWith`. In serde snake_case these are `centred_in`, `centred_vertically_in`, `left_aligned_with`, `right_aligned_with` and `top_aligned_with`.
- `pub const CENTRE_TOLERANCE_PX: f64 = 2.0;` Edges use the existing `TOLERANCE_PX` (1.0).
- `pub fn read_boxes(..) -> (box_a, box_b)`: both boxes from one page evaluation. It replaces the two `read_box` calls in the position look.
- The hold for `Check::Position` is **rolling**. Each reading is compared with the one before it (each box within 1 px), not with the first reading of the hold. A look where a target is briefly missing restarts the hold but doesn't end the wait before the timeout.

**Steps:**

- [ ] **Step 1: Write the failing tests.**
  - `centred_in_holds_within_two_px`: a box of x 100, w 200 (centre 200) inside a box of x 0, w 401 (centre 200.5) holds. The same box inside a box with centre 203 doesn't.
  - `centred_vertically_in_holds`
  - `left_aligned_with_holds_within_one_px`: x 10 against x 10.8 holds; x 10 against x 12 fails.
  - `right_aligned_with_holds`: right edges compared.
  - `top_aligned_with_holds`
  - `failure_text_names_the_new_relation`: the text contains "centred in" or "left-aligned with", as the words table defines.
  - `rolling_hold_passes_slow_settle`: a scripted fake reading sequence where each box moves 0.5 px per poll passes, where the old fixed anchor would have kept restarting. Use the expect module's existing fake-driver test seam.
  - `brief_miss_restarts_hold_but_keeps_waiting`: a reading sequence of [pass, missing, pass, pass, pass, pass] passes before the timeout.
  - In vitest: `describes centred_in` reads "… is centred in …".
- [ ] **Step 2: Run them to make sure they fail.** Run `cargo test --test suite browser_position::`. Expected: they fail to compile, or fail.
- [ ] **Step 3: Implement.** Add words for each relation in the same style as the existing ones. Playwright export:
  - if the existing position translation computes relations from bounding boxes, add the new ones;
  - otherwise refuse with `no("expect_position <relation> cannot be exported")`, consistent with the current position handling.
- [ ] **Step 4: Run them to make sure they pass.** Run the module, then `browser_actions::`, `pw_export_translate::` and `npx vitest run tests/screens/AutoRun/describeAction.test.ts`.
- [ ] **Step 5: Commit.** Regenerate the bindings (the Relation enum changed). The message is `feat(v2): expect_position holds on settling pages; centred and aligned relations`.

### Task 2: Colour by name on expect_style

**Files:**
- Modify: `src-tauri/src/browser/style.rs`
- Modify: `browser/actions.rs` (an `ExpectStyle` field and validate)
- Modify: `expect.rs` (the style look)
- Modify: `case_values.rs` (the family name is a literal)
- Modify: `describeAction.ts`
- Modify: the pw_export style arm
- Test: `src-tauri/tests/suite/browser_style.rs` (or the existing style module)

**Interfaces:**
- `ExpectStyle` gains `#[serde(default, skip_serializing_if = "Option::is_none")] colour: Option<String>`.
- Exactly one of `equals`/`contains`/`not_equals`/`colour` is allowed, using the existing `STYLE_NEEDS_ONE` wording with colour added.
- `pub const FAMILIES: [&str; 11] = ["red","orange","yellow","green","blue","purple","pink","brown","grey","black","white"];`. Validate refuses any other name with a sentence listing them. "gray" is accepted as "grey".
- `pub fn colour_property(p: &str) -> bool`: true for `color`, any name ending in `-color`, `fill` and `stroke`. Validate refuses `colour` on any other property.
- `pub fn family(rgba: (u8,u8,u8,f32)) -> Option<&'static str>`. The order and thresholds are below, pinned by tests; tune only to make the listed tests pass.
  1. alpha < 0.1 → `None`, shown as `transparent`.
  2. Lightness L ≤ 0.12 → black. L ≥ 0.94 → white.
  3. Saturation S < 0.15 → grey.
  4. Hue H in [15,45) with L < 0.45 → brown.
  5. Otherwise by hue:
     - [345,360) or [0,15) → red;
     - [15,45) → orange;
     - [45,70) → yellow;
     - [70,170) → green;
     - [170,260) → blue;
     - [260,300) → purple;
     - [300,345) → pink.
- The failure text is `{property} is {seen} ({family or transparent}), expected {colour}`. The pass text is `has {property} {seen} ({family})`.

**Steps:**

- [ ] **Step 1: Write the failing tests.**
  - `family_basic`:
    - `rgb(0,128,0)` is green;
    - `rgb(40,167,69)` (Bootstrap success) is green;
    - `rgb(220,53,69)` is red;
    - `rgb(255,165,0)` is orange;
    - `rgb(128,128,128)` is grey;
    - `rgb(108,117,125)` is grey;
    - `rgb(0,0,0)` is black;
    - `rgb(255,255,255)` is white;
    - `rgb(0,123,255)` is blue;
    - `rgb(255,193,7)` is yellow;
    - `rgb(139,69,19)` is brown;
    - `rgb(128,0,128)` is purple;
    - `rgb(255,105,180)` is pink.
  - `family_transparent_is_none`: `rgba(0,0,0,0)` gives `None`.
  - `validate_refuses_unknown_family`
  - `validate_refuses_colour_on_non_colour_property`: `font-weight` is refused.
  - `validate_refuses_colour_with_equals`
  - `gray_is_grey`
  - `judge_colour_failure_text`: seen `rgb(128, 128, 128)` against expected green gives `color is rgb(128, 128, 128) (grey), expected green`.
  - `case_values_checks_colour_name`: a colour name not in the case text is flagged like `equals`.
  - In vitest: `describes expect_style colour`.
- [ ] **Step 2: Run them to make sure they fail.**
- [ ] **Step 3: Implement.** A moving colour (`STILL_CHANGING`) behaves as it does today. Playwright export refuses a `colour` check: `no("expect_style colour cannot be exported")`.
- [ ] **Step 4: Run them to make sure they pass.** Run the style module, `browser_actions::`, `autorun_case_values::` and vitest.
- [ ] **Step 5: Commit** with the bindings. The message is `feat(v2): expect_style checks a colour by name`.

### Task 3: Scroll action, and workbook sheet count

**Files:**
- Modify: `browser/actions.rs` (the `Scroll` variant and the `ExpectDownload.sheet_count` field)
- Create: `src-tauri/src/browser/scroll.rs` (the page-side scroll JS and run)
- Modify: `autorun/downloads.rs` (expose the sheet names and count)
- Modify: the exhaustive matches, `ACTION_KINDS`, `EXAMPLES`, `describeAction.ts`, and the pw_export emitter
- Test: `src-tauri/tests/suite/browser_scroll.rs`, the downloads suite module, and vitest

**Interfaces:**
- `Action::Scroll { #[serde(default, skip_serializing_if="Option::is_none")] selector: Option<Target>, #[serde(default, skip_serializing_if="Option::is_none")] to: Option<ScrollTo>, #[serde(default, skip_serializing_if="Option::is_none")] within: Option<Target> }`.
  - The JSON kind is `scroll`.
  - `pub enum ScrollTo { Top, Bottom }` (snake_case).
- Validate requires exactly one of `selector`/`to`. `within` is allowed only with `to`.
- It is not a check. It changes the page (it is not listed in `changes_the_page`'s exclusions).
- Run behaviour:
  - `selector` → `scrollIntoView({block:'center', inline:'nearest', behavior:'instant'})` on the one match, using the same resolution and errors as click.
  - `to` → `scrollTo` top or bottom of `within`'s one match, or of `document.scrollingElement`.
  - A container that can't scroll passes, with the detail `nothing to scroll`.
- The pass detail is `scrolled {target} into view` or `scrolled to the bottom of {the page|target}`.
- Export: `selector` → `await <locator>.scrollIntoViewIfNeeded();`; `to` → `await page.evaluate(...)` (or `<locator>.evaluate`) with `scrollTo`.
- `ExpectDownload` gains `sheet_count: Option<u32>`. It is allowed only with a `SHEET_TYPES` name, and `sheet` isn't needed. It fails with `has {n} sheets ({names}), expected {want}`, or `has 1 sheet (Summary), expected 2`.
  - Export: refused, as other sheet checks are today, or translated if those are translated. Follow the existing sheet handling.

**Steps:**

- [ ] **Step 1: Write the failing tests.**
  - `scroll_validate_needs_one`
  - `scroll_validate_within_only_with_to`
  - `scroll_selector_runs_scrollintoview`: a fake driver records the evaluated JS and the target.
  - `scroll_to_bottom_of_page`
  - `scroll_nothing_to_scroll_passes`
  - `scroll_selector_no_match_fails_like_click`
  - `export_scroll_selector` contains `scrollIntoViewIfNeeded`.
  - `sheet_count_matches`: build a 2-sheet xlsx with the test helper the downloads suite already uses. `sheet_count: 2` passes; `sheet_count: 1` fails with `has 2 sheets (`.
  - `sheet_count_needs_sheet_type`: `report.pdf` with `sheet_count` is refused.
  - In vitest: `describes scroll` and `describes sheet_count`.
- [ ] **Step 2: Run them to make sure they fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run them to make sure they pass.** Run the modules, `browser_actions::`, `autorun_guide::` (`ACTION_KINDS`) and vitest.
- [ ] **Step 5: Commit** with the bindings. The message is `feat(v2): scroll action and workbook sheet count`.

### Task 4: Step observer, expect_text_seen and expect_no_message

**Files:**
- Create: `src-tauri/src/browser/step_observer.rs` (the observer JS, arm, read and merge)
- Modify: `autorun/runner.rs` (arm at step start; read before re-arming after an action that loads a new document; keep a per-step `Seen` record on `InRun` or in the step loop; carry the two new checks like the other runner-carried checks)
- Modify: `browser/actions.rs` (variants and stubs)
- Modify: the exhaustive matches, `ACTION_KINDS`, `EXAMPLES`, `describeAction.ts`, `case_values` (`expect_text_seen.value`), and pw_export (refuse both)
- Test: `src-tauri/tests/suite/step_observer.rs` and vitest

**Interfaces:**
- `pub struct Seen { pub texts: Vec<String>, pub messages: Vec<String>, pub truncated: bool }`.
  - It is bounded: `MAX_SEEN = 500` entries, each at most `MAX_SEEN_CHARS = 300`.
  - `messages` are texts from elements the existing `page_messages.js` class rule matches. Reuse its matcher in the observer script.
- `pub const OBSERVER_JS: &str`. It installs one `MutationObserver` per frame on `document` (childList, subtree, characterData). It records:
  - text of added nodes and changed character data, collapsed whitespace;
  - never `input`/`textarea`/`select` values, nor anything inside `[type=password]` or `contenteditable` fields;
  - into `window.__tcmSeen` (texts, messages, truncated).
  - It is idempotent: arming twice doesn't double-install.
- `pub async fn arm(d) -> ()`, `pub async fn read(d) -> Seen` (from every same-origin frame) and `pub fn merge(a: &mut Seen, b: Seen)`.
- `Action::ExpectTextSeen { value: String, #[serde(default)] contains: bool, #[serde(default, skip_serializing_if="Option::is_none")] selector: Option<Target>, #[serde(default, skip_serializing_if="Option::is_none")] timeout_ms: Option<u32> }`. The JSON kind is `expect_text_seen`.
  - It passes if `value` equals (or, with `contains`, is contained in) any seen text, or the text is on the page now. The "now" part uses `selector`'s text when given, or the page's visible text.
  - The failure text is `"{value}" was not seen during the step`.
- `Action::ExpectNoMessage { #[serde(default, skip_serializing_if="Option::is_none")] within_ms: Option<u32> }`. The JSON kind is `expect_no_message`. The default is `1500` and the maximum `10_000`.
  - It passes if `Seen.messages` and the step's actions' `page_said` are empty, and no message appears within `within_ms`.
  - It fails with `a message appeared: "{text}"`. The text goes through `capture_redact::redact_text` and is cut to 300 characters.
- Both are `is_check`, not page-changing, and not allowed inside guards (the existing rule).
- Export refuses: `no("expect_text_seen cannot be exported")` and `no("expect_no_message cannot be exported")`.

**Steps:**

- [ ] **Step 1: Write the failing tests.** Use a fake driver that answers `read` with scripted `Seen` values and reports a new document after a chosen action.
  - `text_seen_passes_when_seen_then_gone`
  - `text_seen_contains`
  - `text_seen_fails_with_sentence`
  - `observer_record_survives_new_document`: texts from before the load are merged with those after.
  - `no_message_fails_on_vanished_toast`: `Seen.messages` = ["Saved successfully"], so it fails and the detail names it.
  - `no_message_passes_when_quiet`
  - `no_message_within_ms_cap`: 10 001 is refused.
  - `observer_js_never_reads_input_values`: a static check that `OBSERVER_JS` contains no `.value` read and skips `input`/`textarea`/`select`.
  - `seen_is_bounded`: merge past 500 entries sets `truncated`.
  - `case_values_checks_text_seen_value`
  - In vitest: `describes expect_text_seen` and `describes expect_no_message`.
- [ ] **Step 2: Run them to make sure they fail.**
- [ ] **Step 3: Implement.** Arm only in runs and tries (`InRun`), not in discovery's page reads. An arm or read failure is logged and treated as "nothing seen", so the observer never fails a step on its own. It is re-armed after any action the runner already treats as replacing the page (`replaces_the_page` and new-document signals).
- [ ] **Step 4: Run them to make sure they pass.** Run the module, `autorun_runner::`, `browser_actions::`, `autorun_guide::` and vitest. Then run the full `cargo test --tests` once.
- [ ] **Step 5: Commit** with the bindings. The message is `feat(v2): checks for text seen during a step and for no message`.

### Task 5: Area walk and clean-up labels

**Files:**
- Modify: `src-tauri/src/autorun/unchecked.rs` (a classifier)
- Modify: `autorun/report.rs` (~:574 and `result_words`)
- Modify: `pw_export/translate.rs` (~:330-354)
- Modify: `src/screens/AutoRun/unchecked.ts`, `CaseCard.tsx` (~:545-597), `ScriptEditor.tsx` (~:762-780) and `RunReview.tsx` (~:193, 638)
- Test: `src-tauri/tests/suite/autorun_unchecked.rs` (or the existing module), `tests/screens/AutoRun/*.test.tsx`, and `tests/lib/unchecked` if it exists

**Interfaces:**
- `pub enum NoteKind { Unchecked, AreaWalk, CleanUp }` and `pub fn note_kind(step: &StepScript, index_in_case: usize, script: &CaseScript) -> NoteKind`:
  - `cleanup == true` → `CleanUp`;
  - `done_by_auto_run` (including the legacy shape) → `AreaWalk`;
  - a step-1 or opening step whose whole-step `unchecked` sentence is about the area walk → `AreaWalk`. Recognise it by phrases the builder finds in real scripts. Read real case files read-only under the app's Auto Test data folder (find the folder from `autorun/store.rs`'s data root; the release build's identifier, not `.dev`), list the phrases in the report, and pin them in a test. Don't open or print passwords from accounts files; read only `case-*.json`.
  - Otherwise `Unchecked`.
- The webview mirror in `unchecked.ts` is `noteKind(step, index, script)` with the same rules. The phrase list is duplicated with a comment pointing to the Rust one, and a test pins the same phrases.
- Labels:
  - `AreaWalk` → tag `Covered by the area walk`, with the note after it if there is one;
  - `CleanUp` → tag `Clean-up`, with the note.
  - Both are left out of the "N unchecked" counts and out of `result_words`' "expectations unchecked".
  - Report line: `<strong>Clean-up:</strong> step N: …` / `<strong>Covered by the area walk:</strong> step N: …`.
  - Export comment: `// Clean-up: …` / `// Covered by the area walk: …` instead of `// TODO unchecked: …`.
- `expectations()` already skips clean-up and by-auto-run steps. Make sure the new phrase-based `AreaWalk` steps are skipped too.

**Steps:**

- [ ] **Step 1: Write the failing tests.**
  - Rust:
    - `cleanup_step_is_cleanup`
    - `cleanup_items_list_under_cleanup`
    - `by_auto_run_is_area_walk`
    - `phrase_note_on_step_one_is_area_walk`: use one of the found phrases.
    - `ordinary_note_stays_unchecked`
    - `report_writes_cleanup_label`
    - `report_counts_exclude_area_walk_and_cleanup`
    - `export_writes_cleanup_comment`
  - vitest:
    - `case card shows Clean-up instead of Not checked`
    - `case card shows Covered by the area walk`
    - `unchecked count leaves out clean-up and area walk`
    - `script editor tag reads Clean-up`
    - `run review shows Clean-up`
- [ ] **Step 2: Run them to make sure they fail.**
- [ ] **Step 3: Implement.** Use the existing tag component and tokens; add no colour. Keep the CaseCard and ScriptEditor edits small, with bounded reads (the files are large).
- [ ] **Step 4: Run them to make sure they pass.** Run the Rust module, the touched vitest files, `tests/ui-consistency.test.ts`, then `npx tsc --noEmit`.
- [ ] **Step 5: Commit** with the message `feat(v2): area walk and clean-up steps are labelled, not Not checked`.

### Task 6: Guide and quick rules

**Files:**
- Modify: `src-tauri/src/autorun/guide.rs` (`QUICK_RULES` ~:160, the actions section, the Position paragraph ~:1784, clean-up ~:379)
- Test: `src-tauri/tests/suite/autorun_guide.rs`

**What to write.**
- **Quick rules.** Name `expect_position` (placement, now also centred or aligned) and `expect_style` (a colour by name with `colour`).
  - The quick rules are capped at 45 lines. If adding lines breaks the cap, fold the text into existing bullets, as done for the expect_text sentence.
  - `roles/writer.md` is at its character cap: leave it alone.
- **Full guide.** Bullets or paragraphs for:
  - `scroll`;
  - `expect_text_seen` (a label shown only while a request runs);
  - `expect_no_message` (place it after the action; it catches a toast that came and went);
  - `sheet_count`;
  - `colour`;
  - the new relations ("centred on the page" means centred in the page's main container).
- **Clean-up.** The clean-up sentence says a clean-up step's note shows as "Clean-up", not Not checked.
- **Area walk.** One sentence: the area walk's arrival is covered by `by_auto_run`. Don't leave a Not checked note for it.

**Steps:**

- [ ] **Step 1: Write the failing tests.**
  - `quick_rules_name_position_and_style`
  - `guide_describes_new_checks`: the text contains `expect_text_seen`, `expect_no_message`, `"scroll"`, `sheet_count`, `"colour"` and `centred_in`.
  - `guide_says_cleanup_shows_as_cleanup`
- [ ] **Step 2: Run them to make sure they fail.**
- [ ] **Step 3: Write the text.**
- [ ] **Step 4: Run them to make sure they pass.** Run `autorun_guide::` and `autorun_roles::`. Then run the full `cargo test --tests` once.
- [ ] **Step 5: Commit** with the message `docs(v2): guide names the new checks and the position and style rules`.

---

## Release (controller)

1. Merge into main.
2. Update `docs/backlog.html`: the Not checked item becomes a Built line, with hand checks:
   - cases 151713, 151733 and 151826 hold on PeoplesHR;
   - a toast that comes and goes is caught;
   - a reload mid-step keeps the seen texts.
3. Bump to the next 2.5.1-beta. The changelog is end-user facing.
4. Push to origin and personal.
5. Refresh the Playwright clone from PHR-PLAYWRIGHT-AUTOMATION.
6. Run `scripts/release-v2.ps1`.
