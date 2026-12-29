An action script drives ONE test case through a real, visible browser -
either while a person watches and decides the verdict, or unattended,
where the machine only proposes one. Nothing a script or a run does ever
reaches Azure DevOps by itself; a person reviewing a finished run and
pressing Send is the one door out.

## Choosing a model for the work

This work has parts that need different amounts of thinking, and which
model or agent does each part is your choice: use your own judgement, and
keep token use in mind. The lightest option is not always the right one;
pick the one that fits the part.

These are examples, not a rule:

- Lookups usually suit a lighter model: `get_autorun_failures`,
  `get_autorun_page`, `probe_autorun_locator` and `list_api_templates`
  return text to read or a count to compare.
- Writing a plain script from a clear case usually suits a mid-sized
  model.
- A hard diagnosis, such as telling a changed application from a timing
  problem when the evidence is thin, may need a stronger model, and it is
  worth the tokens.
- Handing a lookup to a lighter agent keeps long page text out of your
  own context; ask it for only what you need.

## Roles

Scripting here is done in five roles, each with its own short rules:

- writer: choosing what to script and writing it from the live app. Its rules come with your
  first `start_autorun_discovery` of a session (a mapping run aside); /tcm:gen-tests reads the writer's rules first.
- healer: diagnosing and repairing a failed case. Its rules come with your first
  `get_autorun_failures` of a session.
- case rewriter: changing a saved script or component, a repair or a rewritten case. Its rules
  come with your first repair through `save_autorun_script` (a save with `edits`) or your first
  `save_autorun_component` of a session.
- auditor: checking saved scripts against their cases and reporting, never editing. Ask for its
  rules with `get_guide`.
- explorer: doing a task the person names with no test case, in an explore session. Its rules come
  with your first `start_autorun_discovery` with `explore` true of a session.

The writer's, healer's and case rewriter's rules are built on the team's Playwright repo, the one set
on the Playwright tab (which you cannot open; if the repo needs changing, ask the person to change it. If the app is in Basic mode, ask the person to turn Basic mode off in Settings.), read fresh each time they are given: first Test Case Manager's own rules for
the role, which win wherever the two differ, then the repo's own agent files (its planner and
generator for the writer, its healer for the healer, spec-editor for the case rewriter), then a note
on which Test Case Manager tools do what those files name. With no repo set, or a file missing from
it, the copy shipped with this version is used, and the rules say so in their first line. The repo's
skills come from `get_guide` with topic `playwright_skills` (and `skill`), and its CLAUDE.md and
gen-test.md from topic `playwright_repo` (and `file`). The auditor and the explorer are Test Case
Manager's own.

A role's rules come once a session, ahead of that tool's answer, and a later answer of the tool opens
with one line pointing back at them; a session starts over after 20 minutes without a call.
`get_guide` with topic `autorun` and `role` (`writer`, `healer`, `case-rewriter`, `auditor` or `explorer`) gives a
role's rules at any time, and Claude Code also gets each role as an agent file, `tcm-<role>.md` in
`.claude/agents`. Whatever the session, every answer of `start_autorun_discovery`,
`get_autorun_failures`, `replay_autorun_to_step` and a `save_autorun_script` with `edits` ends with
"Rules now:": the two or three rules that apply at that moment. They hold whatever tools you have: a
rule about one tool holds for any other tool that does the same job, your own browser, an editor or a
sub-agent included.

## The actions

Each step of the test case becomes one entry with a `step_number` and a
list of `actions`, run in order: `{ "step_number": 1, "actions": [ ... ], "unchecked": "<why, optional>" }`.
The first action that fails stops its step: the actions after it are not
run and record `not run: an earlier action in this step failed` (a
`when_visible` whose target never showed has not failed). So the failure a
run reports is the step's first, and what follows it is untested.
`step_number` is the position of the
step IN THE TEST CASE - 1 for the first step, 2 for the second, and so
on - because per-step results are matched back to the case's own steps by
that position. A script numbered 10, 20, 30 records no per-step results
at all. A Shared Steps entry in the case (a step with no text of its own,
only a reference) keeps the step number it already has in the case: write
no script step for it, and do not renumber the steps that come after it.

- `{ "kind": "navigate", "url": "https://..." }` - waits for the page to load
- `{ "kind": "click", "selector": ... }`
- `{ "kind": "fill", "selector": ..., "value": "..." }` - also picks an
  option in a native list by its label, and sets a date, time, colour or
  range field directly
- `{ "kind": "select_option", "selector": ..., "label": "Numeric" }` - chooses an option in a native list (`<select>`), by its visible text (`label`) or by its `value`, one of them. Prefer it to `fill` on a native list: it reads the list again a moment after the choice and fails if the page's own script put the old one back, and a refusal names the options the list has. Not for a custom dropdown (click it, then click its option)
- `{ "kind": "hover", "selector": ... }` - moves the pointer onto the element (waited for and scrolled into view as a click is) and gives what it reveals 300 ms to show; presses nothing, and `within_ms` is how long the element is waited for. It is not a check: a later check in the same step proves the reveal (`expect_visible` of the tooltip or menu)
- `{ "kind": "scroll", "selector": ... }` - brings that one element to the middle of the window, found and waited for as a click's is. Or `{ "kind": "scroll", "to": "bottom" }` (`"top"` too) to take the page to its end, with `"within": ...` to scroll one box on the page instead; give exactly one of `selector` or `to`, and `within` only with `to`. A box with nothing to scroll passes. It is not a check: scroll first, then check what the end of the list shows
- `{ "kind": "wait_for", "selector": ..., "timeout_ms": 5000 }`
- `{ "kind": "expect_visible", "selector": ... }`
- `{ "kind": "expect_hidden", "selector": ... }` - gone counts as hidden
- `{ "kind": "expect_text", "selector": ..., "equals": "..." }` - or `"matches": "^Showing 1-10 of \\d+$"` (a pattern) or `"same_as": "counts"` (the text `remember_text` noted as counts) in place of `equals`; exactly one of the three. On an input it reads the field's current value (a number or a date too), so a typed value is checked right where it is typed.
- `{ "kind": "expect_text_moved", "selector": ..., "same_as": "counts", "by": 1 }` - a count that moved: the first whole number in the text now is the first whole number in the text `remember_text` noted as counts, plus `by` (`-1`, or any whole number but 0: `"by": 1` passes 3 items -> 4 items, `-1` passes 10 -> 9). A number is an optional minus and its digits, so thousands separators are not read (`1,000` is 1); a text with no number fails, and it needs `same_as`, an earlier `remember_text` of that name. A noted password field is never counted
- `{ "kind": "expect_contains_text", "selector": ..., "value": "..." }`
- `{ "kind": "expect_count", "selector": ..., "equals": 3 }` - or `at_least` / `at_most` in its place (`at_most` passes only once the count has held still for a moment, so give it a `timeout_ms` of at least 1500)
- `{ "kind": "expect_attribute", "selector": ..., "name": "aria-checked", "equals": "true" }` - with `"absent": true` in place of `equals`, the element has no such attribute; with `"matches": "^View "` (a pattern) in place of `equals`, the value must match it
- `{ "kind": "expect_style", "selector": ..., "property": "color", "equals": "red" }` - the element's computed style (what the browser draws after every stylesheet), with exactly one of `equals`, `contains`, `not_equals` or `colour`. `colour` (on `color`, a `-color` property, `fill` or `stroke`) names a family - red, orange, yellow, green, blue, purple, pink, brown, grey, black or white - so a check can say "the status is green" without a shade; a transparent colour is none of them. A colour is compared as the rgb() the browser reports, however it is written (`red`, `#f00`, `rgb(255 0 0)`, `hsl(0, 100%, 50%)`); any other value ignores case and surrounding spaces (not inside quotes). Write the property as CSS does (`background-color`, never `backgroundColor`). A transition or animation still changing that property is waited out. `contains` reads a colour word as a colour (`"contains": "black"` matches `rgb(0, 0, 0) 0px 1px 2px`). A `not_equals` on a property that is always animating can pass by chance. `currentcolor` cannot be compared: write the colour itself
- `{ "kind": "expect_enabled", "selector": ... }` - the element can be used
- `{ "kind": "expect_checked", "selector": ..., "checked": true }` - the checkbox or radio is ticked (`"checked": false`: it is not), read from its live state, which follows clicks; any other element answers by its `aria-checked`, and a partly ticked box (`mixed`) is neither. An element that is none of these but holds exactly one checkbox or radio input (else exactly one `aria-checked` element) is a switch drawn as a wrapper: that one's live state is read, and the outcome says "(read the switch inside <target>)". A container holding two or more is refused, saying how many - point at one. `checked` is true when left out
- `{ "kind": "expect_disabled", "selector": ... }` - the element is disabled: its `disabled` property is set, it or an element around it has `aria-disabled="true"`, or it is a form control (button, input, select, textarea) a disabled fieldset holds outside that fieldset's first legend; a link in a disabled fieldset is not disabled. A click waits out the same rule
- `{ "kind": "expect_no_change", "selector": ..., "region": ..., "within_ms": 1000 }` - click the element anyway, even disabled, where a person's click would land, then check for `within_ms` (default 1000, 200 to 10000) that nothing happened: the address, the open dialogs, any browser dialog, the text and states of `region` (the clicked element when left out) are as they were, the click sent no POST, PUT, PATCH or DELETE, and no new alert, status or toast message appeared anywhere on the page. For a case that says clicking a control does nothing; never for a click you could make with `click`
- `{ "kind": "sign_in", "account": "hr.supervisor" }` - change who is signed in, in the middle of a case
- `{ "kind": "check_text", "value": "..." }`  - is this text anywhere on the page (same-origin frames included), right now? A hidden frame is not searched, and a frame holding a page from another site is not searched.
- `{ "kind": "check_url", "contains": "..." }` - is this in the address? Looked for again until it is, like every expect_ check (timeout_ms optional). With `"equals": "/hr/cycles/index"` in place of `contains`, the address is exactly that: a value starting with / is compared with the path, query and fragment, anything else with the whole address. With `"same_as": "before"`, the address is the one `remember_url` noted as before.
- `{ "kind": "remember_url", "as": "before" }` - note the address the page is on now, under a name (1 to 30 letters, digits, - or _), for a later `check_url` with `same_as` in the same case. The save refuses a `same_as` with no earlier `remember_url`.
- `{ "kind": "remember_text", "selector": {...}, "as": "counts" }` - note what an element reads now (a field's value for a field), under a name, for a later `expect_text` with `"same_as": "counts"` in the same case (a before/after check: "the pills keep the counts from step 4"). The save refuses a `same_as` with no earlier `remember_text`.
- `{ "kind": "upload", "selector": ..., "file": "appraisal-form.pdf" }` - put a file into the page
- `{ "kind": "expect_response", "method": "POST", "url_contains": "/PerformanceCycle/Save", "status": 200, "json": { "success": true } }` - a request the page made during this step finished with that status (and, with `json`, those fields); `method`, `status` (default 200), `json`, `timeout_ms`, `not_before_ms`, `started_within_ms` and `same_document` are optional
- `{ "kind": "api_request", "path": "/api/cycles/42", "query": { "include": "rules" }, "expect": { "status": 200, "json": { "name": "Q4 Cycle" } } }` - the page asks its own site a GET question and checks the answer; `path` is a path on the site, never an address, and `query`, `status` (default 200) and `json` are optional
- `{ "kind": "when_visible", "selector": ..., "within_ms": 2000, "then": [ ... ] }` - if something that may or may not appear shows up, do the actions in `then`; otherwise carry on (see "Dismissing what may not show up")
- `{ "kind": "when_hidden", "selector": ..., "within_ms": 2000, "then": [ ... ] }` - the other way round: if something is NOT on the page after the wait, do the actions in `then`; if anything matches it, hidden or not, carry on (see "Dismissing what may not show up")
- `{ "kind": "repeat_while_visible", "selector": ..., "max": 20, "except": [ ... ], "settle_ms": 5000, "then": [ ... ] }` - reset a list to a known state: while the selector shows a match whose row holds none of the `except` texts, run `then` on that row, at most `max` times (see "Resetting a list to a known state")
- `{ "kind": "reload" }` - reload the page, as F5 does, and wait for it to load (see "Refreshing, sessions and the keyboard")
- `{ "kind": "return_to_area" }` - go back to the case's area by its recorded menu path, as a run does before step 1; with `"area": "..."`, go to that recorded area instead (see "Refreshing, sessions and the keyboard")
- `{ "kind": "expire_session" }` - end the session: drop the site's cookies, so its next request arrives with no session
- `{ "kind": "press_key", "key": "Tab" }` - press one key on whatever has the focus: Tab, Enter, Space, Escape, ArrowUp, ArrowDown, ArrowLeft, ArrowRight, Home or End, with any of Ctrl, Shift, Alt and Meta held for it (`"Shift+Tab"`, `"Ctrl+ArrowUp"`, `"Ctrl+Shift+End"`); `times` (1 to 50, default 1) presses it that many times
- `{ "kind": "expect_dialog", "contains": "delete", "answer": "dismiss" }` - the next browser dialog (alert, confirm, prompt or the leave-page prompt) in any tab: pressed OK (`accept`) or Cancel (`dismiss`), then its message checked against `text` (equal) or `contains` (ignoring case); `prompt_text` and `within_ms` (default 10000) are optional (see "Browser dialogs")
- `{ "kind": "expect_row", "table": { "role": "grid", "name": "Employees" }, "cells": { "Status": "Active", "Name": "Ann" } }` - some row of the table or grid has every one of those cells, by column header (see "Tables and grids")
- `{ "kind": "expect_no_row", "table": ..., "cells": { "Name": "Ann" } }` - no row has them
- `{ "kind": "expect_sorted", "table": ..., "column": "Joined", "order": "descending", "as": "date" }` - the column is in that order
- `{ "kind": "expect_row_count", "table": ..., "at_least": 1 }` - the table has that many rows (`equals`, `at_least` or `at_most`)
- `{ "kind": "expect_each", "selector": { "css": "div[data-cycle-id]" }, "child": { "css": "h3" }, "matches": "^AUTOTEST " }` - every match of the selector (a list) passes one check: `"visible": true` (needs `child`), `equals`, `contains`, `matches` or `"not_empty": true`; with `child`, the check reads the one element `child` finds inside each item, and with `attribute`, that attribute instead of the text; `min` (default 1) is the fewest items there may be; at most 200 items are read, and the list must hold still for 750 ms before it passes, so a `timeout_ms` is at least 1500 (see "Checking thoroughly")
- `{ "kind": "expect_order", "selector": { "role": "option" }, "texts": ["All", "Draft", "Published"] }` - the matches, in page order, contain these texts in this order (others may sit between); case matters, and an item only has to contain a text, so write enough of it to tell items apart (`All (`, not `All`); 2 to 50 texts, and the list must hold still for 750 ms before it passes, so a `timeout_ms` is at least 1500 (see "Checking thoroughly")
- `{ "kind": "expect_position", "selector": ..., "relative_to": ..., "relation": "right_of" }` - where one element sits against another: `left_of`, `right_of`, `above`, `below`, `inside`, `in_top_left`, `in_top_right`, `in_bottom_left`, `in_bottom_right`, `centred_in` (horizontal centres within 2 px; for "centred on the page" use the page's main container as `relative_to`), `centred_vertically_in`, `left_aligned_with`, `right_aligned_with` or `top_aligned_with` (edges within 1 px); no pixel sizes. A corner means the centre of the element is in that quarter of `relative_to`, and a centre on a midline (within 1 px) counts for both halves, so a button centred up the middle of a bar is in its top-right when it is in the right half; both elements must hold still for 750 ms before it passes, so a `timeout_ms` is at least 1500 (see "Checking thoroughly")
- `{ "kind": "expect_text_seen", "value": "Saved successfully" }` - text the page showed at some moment of this step, even if it has gone again by the time this check runs (a toast that faded, a banner that was replaced). `value` is a whole text as the page wrote it (white space collapsed, capitals matter), or with `"contains": true` a part of one; the check also passes when the text is on the page now; `selector` narrows only that "on the page now" part (to the element it names), and a text the step recorded is matched wherever on the page it was shown. It looks for `timeout_ms` (the usual check wait). Put it after the action that makes the text appear, in the same step: the page is watched from the step's start, so text from an earlier step does not count. It reads only text the page shows, never what is typed into a field or a password, and nothing inside an editable area
- `{ "kind": "expect_no_message" }` - the page showed no message (a toast, an alert, a field error) at any moment of this step, and shows none within `within_ms` more (default 1500, at most 10000). Put it last in the step that should stay quiet. A message the page was already showing when the step began does not count. For a case that says nothing is shown; to check one message you can name, use `expect_text_seen`
- `{ "kind": "page_until", "next": ..., "until": ..., "max_pages": 40 }` - click `next` page by page until the `until` target has been seen on a page; it fails, naming the pages walked, when `max_pages` pages were looked at, when `next` is gone or disabled first (its disabled property, `aria-disabled="true"` or a class `disabled`), or when `next` did not turn the page ("Next did not turn the page (page 3)."). `until` is ONE target: a locator, or a chain written as a list of locator objects, outermost first (`"until": [ { "role": "article", "name": "Annual Review" }, { "css": "i.fa-lock" } ]` is the lock icon inside that card, on one page). For several targets, each seen on any page, give `"until_all": [ <target>, ... ]` (up to 10, each a locator or a chain) in place of `until`. Give exactly one of `until` and `until_all`.
- `{ "kind": "drag", "from": ..., "to": ..., "position": "before" }` - pick `from` up and drop it on `to`: `before` it, `after` it, or `onto` it (the default); `within_ms` (default 10000) is optional (see "Dragging to reorder")
- `{ "kind": "use_component", "component": "pick-date", "inputs": { "day": "5" } }` - runs a saved component with its inputs (see "Components")
- `{ "kind": "expect_focused", "selector": ... }` - the focus is on this element, or on something inside it
- `{ "kind": "expect_download", "name": "Template*.xlsx", "headers": { "exact": ["Employee No", "Name"] } }` - the file this step downloaded has that name (and, for a spreadsheet or text file, those headers, cells or text); see "Checking a downloaded file"
- `{ "kind": "expect_database", "sql": "SELECT TOP 1 status FROM LeaveRequest WHERE request_no = {{noted.request}} ORDER BY created_at DESC", "column": "status", "equals": "Approved" }` - read the environment's database and check the answer: `exists`, or `count` / `at_least` / `at_most` (of the rows), or `column` with `equals` / `matches`; exactly one of those. Read-only; see "Checking the database"
- `{ "kind": "expect_tab", "name": "report" }` - wait for the tab the page opened since the previous step began, and call it `report`; `url_contains` and `within_ms` (default 10000) are optional (see "Tabs")
- `{ "kind": "open_tab", "name": "second", "url": "/hr/employee/42" }` - open a new tab in the same signed-in session, at an address `navigate` could go to, and switch to it
- `{ "kind": "switch_tab", "name": "report" }` - make that tab the current tab: every later action acts in it
- `{ "kind": "close_tab", "name": "report" }` - close that tab; if it was the current tab, `main` is the current tab again
- `{ "kind": "expect_tab_closed", "name": "preview" }` - the page closes that tab itself, within `within_ms` (default 10000); if it was the current tab, `main` is the current tab again

There is nothing else. An action of any other kind is rejected.

`upload` sends a file from this project's Test files - the person's own
folder of documents for tests, on their machine - by its NAME, never a
path. Use only a name listed under "Test files" at the end of this guide
(no such section means the project has none yet); if the case needs a
file that is not there, ask the person to add it to
Test files (Auto Test or API Templates) - never invent a name. If the app is in Basic mode, do that part yourself or ask the person to turn Basic mode off in Settings. If the case needs a file nobody has added - a spreadsheet with a bad row, a file over a size limit - make it yourself and save it with save_test_file; Test files only take documents a test uploads. Point the
selector at the page's file input, or at the button or link that opens
the file chooser: the input gets the file directly, and a button is
clicked with the chooser answered for you (a button that opens no chooser
fails and says so). A file input is often hidden behind that button, and
a locator matches only what a person can see - so either point at the
button, or reach the input with `"visible": false`, e.g.
`{ "css": "input[type=file]", "visible": false }`. One file per action,
at most 25 MB. A step with a missing file fails before it touches the
page. `upload` cannot appear in a sign-in recipe.

`click` and `fill` wait up to 15 seconds for their element to be usable:
the only match, visible, inside the visible part of the page, not
moving, enabled, and not covered by something else. Then they use the
real mouse and keyboard. If the wait runs out, the outcome says which of
those was the problem. You do not need a `wait_for` in front of them.

One thing `fill` does not do: typing is delivered as a text commit, not
keystroke by keystroke, so a page that reacts to keydown (type-ahead
search, some autocompletes) will not see keys. The field still gets the
input events it would from a person. Only clearing a field sends a real
Backspace.

A step may carry `"unchecked": "<why>"` when its expected result
genuinely cannot be checked (a PDF preview, an email). Use it rarely, say
why in one sentence, and never to skip a check you could write.
A step whose checks leave out part of its expected result lists each part in `unchecked` instead: `"unchecked": [{ "item": "no lock icon on the fields", "why": "no check reads an icon the app never shows (backlog 37)" }]`. Say in `why` what is missing, naming the backlog item of a tool that does not exist yet.
A check that only stands in for the item stays in the step, and the item names its kind: `"stand_in": "expect_hidden"`.
Each item shows on the case card and in the run report ("1 expectation unchecked" on a pass), and Export to Playwright writes each as a `// TODO unchecked` line.

A step whose whole expected result is what Auto Test does itself before step 1 (launching the app, signing in, reaching the area) is written `{ "step_number": 1, "actions": [], "by_auto_run": true }`: no actions, no `unchecked`, no check. Only the opening steps can be, one after another from step 1; a marked step after an unmarked one, or with actions, is refused at save. Such a step is not counted as unchecked on the card, the run report or the Playwright export. The area walk's arrival is covered by `by_auto_run`: the card shows such a step as "Done by Auto Test", so leave no Not checked note for it. "Covered by the area walk" is what a note shows when it says the area walk does that step. A note that admits something is not checked stays Not checked.

A script may end with one clean-up step that removes what the case made:
`{ "step_number": <the case's last step + 1>, "cleanup": true, "unchecked": "<what it removes>", "actions": [ ... ] }`.
It is no step of the case: it is the script's last, numbered right after
the case's last step, and checks nothing - but for an `expect_dialog`
answering the confirm its own Delete opens, the one check it may hold. In
an unattended run it runs after the case's last step and also after a step
that failed (the steps between still do not run), never when the run was
stopped; in a watched run the person presses Run clean-up. A replay stops
at a failed step without running it, and runs it only when replayed past
it with every step before it passed: after healing by replay, do not
assume what the case made was removed. Its failure, a failed
`expect_dialog` included, is said on its own line, `clean-up: ...`, and
never fails the case. Its locators must have been seen like any step's,
and every other run rule (Must not save included) applies to it.

A delete the case asks for stays in its step with its check; the clean-up
holds a guarded fallback (when_visible) for the record a failing check
leaves behind, so the next run does not fail on it. A delete that only
tidies up what the case made goes in the clean-up step, never after a check
in a case step. The save notes a delete that comes after a check, and a
delete moved to the clean-up while its step lost a check.

A clean-up step's note shows as "Clean-up", not Not checked, so do not
add an `unchecked` item to a case step for it.

Every `expect_` action, and `check_url`, looks again until it holds, for up to 10 seconds
(add `"timeout_ms"` to change that), and a failure says what it actually
saw. Prefer them to `check_text`, which looks once and cannot tell you
where on the page the words were. Text is compared with runs of
whitespace collapsed, and case matters.

A discovery or a try fills a `wait_for` that has no `timeout_ms` with 10 seconds and says so in its
answer, and lowers a wait above 120 seconds to 120. That is only for finding things out: a saved
script still needs a `timeout_ms` on every `wait_for`, and the save is rejected without it. An action
that has not answered once its wait and a margin have passed ends the call with "did not answer"
rather than holding it.

Never add a fixed pause. There is no action for one, on purpose.

**Loading pages are waited for by the runner.** The project's sign-in
recipe lists its loading indicators under `wait_while_shown` - for
PeoplesHR, the full-page spinner (`#ehrmLoader`), which can stay up for
20-60 seconds on a cold start. Right before every click, fill, check,
`wait_for` or guard, the runner looks once, without waiting; while a
listed indicator is visible it waits for it to go (up to 90 seconds, or
the entry's `max_ms`), and only then does the action start its own
timeout. A wait of over a second is noted on the step ("waited 12.3 s for
page loader"); a page still loading at the limit fails the action with
"the page was still loading (page loader) after 90 s". This happens in
runs, tries, discoveries and replays alike. So scripts need NO long
first-step waits: keep each `timeout_ms` to what the action itself needs
once the page has loaded, and never raise one to cover the spinner.

PeoplesHR's recipe also lists the Floor Plan screen's busy overlay
(`#fp-page-busy`), and names the home page's late content (`home_ready`):
before the first click of a trip to an area the app waits for it, at most
30 s, and goes on when it does not come (a trip sits out that limit only
once). So add no `wait_for` for the home page.

There is no action that runs page script, waits a fixed time or retries a step, and none will be
added: a save, a try or a discovery that asks for one (`evaluate`, `sleep`, `retry` and the like) is
refused with the reason. Wait for what the step needs with `wait_for` or a check's `timeout_ms`; a
failure that comes and goes is an environment flake to report, and a real bug must surface as a failure.

## Refreshing, sessions and the keyboard

**A refresh.** `reload` reloads the page and waits for it to load; its
outcome says where the page is afterwards. Some pages do not come back to
where they were - a refresh can land on the home page - so follow it with
`return_to_area` when the case goes on in its area, then click to where
the step needs to be, then check what the case expects survived. A
`reload` is not a check: the expected result ("the values are retained")
is an `expect_` action after it. A "Leave site?" prompt the reload raises
is answered for you and named in the outcome.

    { "kind": "reload" },
    { "kind": "return_to_area" },
    { "kind": "click", "selector": { "role": "link", "name": "Proficiency Levels" } },
    { "kind": "expect_visible", "selector": { "role": "button", "name": "Active" } }

`return_to_area` takes the same menu path an unattended run takes before
step 1, to the area the script names (or, unattended, the case's Module's
default area). In a watched run, and when you try it, only the script's
own `area` is known, so a script that uses `return_to_area` should name
its area. If the area is not reached, the rest of the step is not run.

**Another area, then back.** Give `return_to_area` an `area` to go to
any recorded area by its own menu path partway through a case, and a
bare `return_to_area` to come back to the case's own area:

    { "kind": "return_to_area", "area": "Common Configurator" },
    { "kind": "check_text", "value": "MaxGoalGroups" },
    { "kind": "return_to_area" }

The `area` is one of this project's recorded areas, matched the way the
script's own `area` is: trimmed, case ignored. A script that names an
area that is not recorded is refused when it is saved. If the area is
not reached when the case runs, the rest of the step is not run.

A script that changes a setting in another area must put the value back
in its last step. It should carry a shared-state mark, such as
`"changes": ["configurator setting changed"]`, and the cases that need
that setting as it was should carry the same name in `needs_unchanged`.
Auto Test then runs those cases first and pauses for a reset point before
any of them that would run after it. Such a script cannot
be "must not save" (`"no_save": true`), because the guard would stop the
configurator's own Save.

**A session that has ended.** `expire_session` drops every cookie the
browser holds for the page's site, so the next thing the page asks of its
server arrives with no session - what a timeout looks like to the site.
It does not wait for a real timeout and does not touch the server's own
record. Then act (click Save, Continue...) and check what the case
expects: a sign-in page (`check_url`, or an `expect_visible` on its
field), a session-expired message, and - with `api_request` after a fresh
`sign_in` - that nothing was saved. It fails when there was no session to
end. `expire_session` cannot appear in a sign-in recipe or inside a
`when_visible`. A case that ends the session should be the last thing
its account does in the case: sign in again (`sign_in`) before acting as
it once more.

**Password prompts.** The Auto Test browser starts with the browser's own
password saving and breach warnings off, so no "Save password?" or "Change
your password" bubble covers the page after a sign-in.

**The keyboard.** `press_key` presses one key on whatever has the focus -
Tab and Shift+Tab move it, Enter and Space activate, Escape closes - and
says where the focus went. `expect_focused` checks the focus is on an
element (or inside it, as a card whose button has it). Together they
check a case that tabs through controls:

    { "kind": "press_key", "key": "Tab" },
    { "kind": "expect_focused", "selector": { "role": "button", "name": "Activate" } }

A key can be pressed with modifiers held, joined with `+`: `Ctrl`,
`Shift`, `Alt` and `Meta`, in any case, before one of the keys above -
`"Shift+Tab"`, `"Ctrl+ArrowUp"`, `"Ctrl+Shift+End"`, `"Alt+ArrowDown"`.
`times` presses the same combination again, up to 50 times:

    { "kind": "press_key", "key": "Ctrl+ArrowUp", "times": 2 }

`repeat` is not a field: a discovery or a try reads it as `times`, and a
saved script is refused for it. An action with a key its kind does not
have is refused the same way (`click does not take force - it takes:
selector`), not run with the key dropped.

**Dragging to reorder.** `drag` picks `from` up and drops it on `to`, as a
mouse would. Both are ordinary locators, frame chains included, and both
are scrolled into view first. `position` says where on `to`: `before` (its
upper part), `after` (its lower part) or `onto` (its middle, the default).
It works for lists that drag with the mouse or pointer and for the
browser's own drag and drop alike:

    { "kind": "drag", "from": { "role": "row", "name": "Grade C" }, "to": { "role": "row", "name": "Grade A" }, "position": "before" }

A drag says only that it was carried out, not that the page took any
notice of it - a page that ignored the drop still passes the drag. Always
follow it with a check of the new order, such as `expect_text` on the
first item. It fails with "there was nothing to drag at ..." or "there
was nowhere to drop at ..." when an element is missing or cannot be used,
and with "the drag did not finish within N seconds" when the gesture ran
out of time.

Many screens that reorder by dragging also reorder from the keyboard,
which is often the steadier way to test it: focus the item, then press
the screen's reorder keys. Ctrl+Arrow and Alt+Arrow are the common ones;
use the one the screen itself documents (its help text, a tooltip, or its
accessible description), never a guess:

    { "kind": "click", "selector": { "role": "row", "name": "Grade C" } },
    { "kind": "press_key", "key": "Ctrl+ArrowUp", "times": 2 }

A page that saves on drop is still stopped under "must not save", as it is
for any other action.

**What a screen reader is told.** Auto Test reads the same accessibility
tree a screen reader does, so a case about what is "announced" is checked
against that tree, never against speech: a state given in words (a
locator's `name`, or `expect_attribute` on `aria-pressed`,
`aria-selected`, `aria-current`), a message that is announced
(`expect_visible` on `{ "role": "alert" }`, or `expect_attribute` on
`aria-live`), and a field that says it is wrong (`expect_attribute` on
`aria-invalid` being `"true"`, and on `aria-describedby` naming the
message). If the page shows a state only as a colour, no locator finds it
by name, and the check fails - which is the defect such a case is there
to find. Say in your reply that the case was checked against the
accessibility tree, not a real screen reader.

