## Discovering the app

Discover the live app; never read the application's code to write scripts.
A save refuses any locator the app has not seen.

You open and drive a browser of your own to find what a script needs:

- `start_autorun_discovery` opens the Auto Test browser and signs in as a
  saved account, named by its key. The app replays the recorded sign-in
  and types the password; you never see it. It answers the landing page.
  Pass `area` with a saved area's name and the start walks to it the way a
  run does (`at_area: true`) and closes the project's cookie banner if it
  is up, so your first action is never covered. If the walk fails the
  browser stays where it stopped, the discovery goes on, and the answer
  says `at_area: false` with the reason in `area_walk`. An `area` that is
  not saved starts at home and files what you see under that name.
  If the sign-in fails, follow "When the sign-in page does not fit" below; never try again in a loop. It
  is refused while a run, a replay or the person's own browser holds the
  Auto Test browser. Pass `case_id` with the case you explore for: when
  its script is marked `no_save` (or you pass `no_save: true`), every
  save the page tries is blocked, not only reported, until the discovery
  ends. An action whose save was blocked fails with the guard's sentence,
  and its answer names the request in `blocked_writes`. On each
  `discover_autorun_actions` call, name the case (`case_id`) again: a call
  that names a marked case is guarded for that call only, and so is
  `no_save: true` on one action or batch.
- `discover_autorun_actions` with one `action` carries it out and answers
  what it did: the page afterwards, an address change, a dialog or message that
  appeared, and the requests that wrote data. Carry each of the case's
  steps out with it, the way a person would, and write the script from
  what happened. `get_autorun_page` and `probe_autorun_locator` work in
  the discovery browser too. During a discovery with an area,
  `get_autorun_page` records what it shows as seen under that area, and
  its answer ends with how many elements it recorded; with no area named
  it records nothing and says how to name one. Only a read of the whole
  page marks the area explored: a read cut short by its limit, or one
  `within` an element, records what it listed and drops nothing, and
  each line it listed counts the elements its locator matches on the
  whole page.
- `discover_autorun_actions` with `actions` carries out up to 20 actions in
  order, each carried out as one `action` would be, and what each one's page
  showed is recorded as seen. Every action is checked first: if any would
  be refused, none runs and the answer names it, and a `draft` that no
  use_component action names is refused. It answers one line per action,
  ok or failed with the reason, then the page once, after the last action.
  It stops at the first action that fails unless `stop_on_failure` is
  false, and ending the discovery stops it before its next action. Use it
  for steps you already know, such as a menu path or filling a form.
- `{ "kind": "screenshot" }`, or with `"full_page": true`, takes a picture of
  the page in `discover_autorun_actions` and `try_autorun_action` and answers
  its file path. It counts as one of the 20, changes nothing and never
  fails the page. It is never saved: a script holding one is refused, since a
  saved script takes its pictures when a step fails.
- `{ "kind": "fill_form", "within": <locator, optional>, "fields": { "<label>":
  <text, number or true/false>, ... } }` fills up to 30 fields in order
  in `discover_autorun_actions` and `try_autorun_action`; it counts as one
  of the 20. Each label is matched by accessible name to exactly one
  visible form control (exact name first, then a case-insensitive
  contains; several matches fail). It fills text boxes, picks native lists
  by label, and clicks checkboxes, switches and radios only when they need
  it. Password fields, turning a radio off, custom dropdowns (including an
  autocomplete text box) and date or time pickers fail: use explicit
  `fill` actions or a saved component for those. Its answer lists the
  actions it ran: save those, since a script or component never holds
  `fill_form` (a save is refused).
- `save_autorun_area` saves a screen you reached through the menus as an
  area: its name, its test case Module, and the clicks from the home page.
  The app replays the clicks from the home page and saves the area only
  if they arrive where you are. If you cannot reach a screen through the
  menus, ask the person to record the area in Auto Test.
- When a run cannot reach an area ("Could not reach module ..."), repair
  its path yourself instead of asking the person: find the screen through
  the menus, then call `save_autorun_area` with the area's name, its
  module, the new clicks and `repair: { "reason": "..." }` - one line of
  at most 200 characters saying what changed in the menu, with no
  address (any address or token in it is cut out). Any area can be
  repaired, a person's too. The app first takes the saved path from a
  fresh home as a run does, twice with a reload between, and refuses with
  "the area's path still works: nothing to repair" while it arrives, and
  when the browser stops answering. New clicks equal to the saved ones are
  refused too. The new clicks must arrive where you are, as for a new area.
  The area keeps its name and module, so its scripts are unchanged; tell
  the person what you repaired and that they can put the old path back.
- Half of an environment's accounts can see the other menu shape. When a
  walk fails with "the menu as <account> has no ...", reach the same screen
  through this account's menu and call `save_autorun_area` with the area's
  name, its module, those clicks and `variant: true`: the clicks are
  replayed from a fresh home, must arrive where you are, and are added to
  the existing area as another menu path ("saved as menu path 2 of ..."); a
  path the area already has is not added twice. A walk takes the area's first
  path, and only when that meets a click that was never found does it load
  the home page again and try each other path in order.
- A project's recipe may name its menu preferences (`menu_preferences`: how
  to open the dialog, each setting's control and the value its areas need).
  An area records the values in force when it was saved; before walking the
  area's path the app sets them, only where they differ, and the answer says
  what it changed.
- A recipe may name the application's modes, or sides (`modes`: what shows
  in each, and the control that switches to it). An area records the side it
  was saved on, and every trip to it switches to that side first. An account
  whose page offers no switch is left where it is; one the application sends
  back is told it could not be switched. A case that changes such a setting
  (or the side) as its own test, and then uses `return_to_area`, gets it set
  back to the area's own: check the effect before returning.
- A saved recipe with the same `signed_in` check as PeoplesHR's gets the
  built-in's modes, pop-ups, loading indicators, menu preferences and home
  page wait, each only where it has none of its own.
- An area saved without a side or a setting learns it from trips. When its
  menu item is missing, a run or discovery tries the same way again, then
  the other Group Menu Items setting, then the other side; only what that
  proves is saved. Until a side is saved, the answer or the case's notice
  says which side it was opened on ('"Leave Requests" was opened on the Self Service side ...'):
  pass that sentence on to the person. When the screen is the wrong one, or
  a failed trip says "It was opened ..., as saved with the area" and that is
  wrong, ask the person to record the area again in Auto Test (**Re-record**):
  a repair with the same clicks is refused.
- `end_autorun_discovery` ends your discovery: what it mapped is kept, and the
  browser is closed and its account freed. `keep_browser: true` keeps it open
  and signed in for your next replay or discovery. A browser the person opened
  is never closed by it.
- `reset_autorun_browser` gives a clean page and keeps the sign-in: it closes
  the other tabs, forgets any dialog a replay expected or saw, lifts your save
  guard, forgets where your last replay stopped, and loads the page the browser
  landed on when it signed in while that sign-in stands (otherwise, or when none
  is known or it will not open, the home page). Use it
  when you only want a clean page. It ends your own discovery if one is going,
  keeping what it mapped. If the sign-in has gone it says so and says why, and
  the next replay signs in again. It is refused while a replay is running, and for the
  person's own browser.
- `reset_autorun_browser` with `release: true` is only for a broken browser
  (frozen, wrong account, session gone), never between replays: a browser that is signed in and
  answering is kept, and your next replay or discovery uses it. It lets go of an
  Auto Test browser the app still holds after it closed, ends your own discovery
  the way `end_autorun_discovery` does, and closes a browser your replay left
  open (never the person's). Call it when a discovery or a replay is
  refused with "close the supervised browser first", or a page read
  answers "the browser did not answer", while no Auto Test browser is
  really open, and when a template run is refused because the Auto Test
  browser holds its account. It never closes the person's own browser
  while it is open: then it says so, and you ask the person to close it
  or to press Release Auto Test browser. It never stops a replay. Never ask
  the person to restart the app for any of this.
- `start_autorun_discovery` takes over a browser your replay left open (its
  other tabs closed), goes home, and does not sign in again when that browser
  is signed in as the account you name. It says "Took over the browser your
  replay left open (its other tabs closed)." Asking for the other browser
  (`browser`) closes the open one and opens a new one, and it says "Closed the
  browser your replay left open."

Your replays, discovery and resets share your browser and its sign-in. Other
assistants may be working at the same time, each in a browser of its own. A
replay in a browser already signed in as its case's account goes straight to
the area and says "Signed in already: went to <area>."; `end_autorun_discovery`
frees it; `keep_browser: true` keeps it for your next replay or discovery.

When the sign-in fails, the session expires or you reach a cap (a mapping
run's 150 screens), stop and report to the person; never try again in a
loop. A sign-in page that does not fit the recipe is the one exception to
stopping at once: follow "When the sign-in page does not fit".

What the app sees on a live page is kept in this project's map, area by
area: while you explore, in the person's browser, and in replays. A save
is checked against that map.

Name the area you explore, so what you see is filed under it:

- When the case's area is listed in "This project's areas", pass `area`
  with its name to `start_autorun_discovery`. Reach it by carrying out
  its menu path, click by click, with `discover_autorun_actions`.
- When it is not listed, find the screen through the menus and call
  `save_autorun_area` as soon as you are on it. That names the area, and
  what you see after it is filed under it.
- When you move to another area, pass `area` on `discover_autorun_actions`.

What you see with no area named is filed under no area. Starting a
discovery does not mark its area explored; what you see in the area
does.

### Recording your checks

Record only when the person's prompt asks for evidence or a recording, or says
a fix is being verified. Never record by default. With `start_autorun_recording`
and a short `title` ("Bug 4521: leave balance fix"), start just before the checks
that prove the point, never during the sign-in or the trip to the screen, and
call `stop_autorun_recording` right after them. One recording at a time; it stops
by itself when your discovery ends or after 10 minutes. The video stays in the
app: tell the person it is under Auto Test → Recordings, on the Past runs tab.
A browser that cannot record says so: carry on without one.

### What the application refuses

After an action, the answer can carry two more things, each only when
there is one. `page_said` is what the page newly showed after the action:
a banner, a toast, a message under a field, each with where it appeared.
`app_refused` is a request the application turned down, with the words
its own answer gave (never an address or a query); an action's line says
it as "the app refused: ...". Neither is TCM's verdict: `page_said` and
"the app refused" are the app's own words; judge them against the case:

- A success message ("Saved.") is nothing to act on.
- A refusal the case expects is part of the case: check it in the next
  batch with `expect_visible` on its words, so the script proves it. In a
  saved script put that check in the SAME step, after the action (the first
  action of the next step also counts): a step whose upload or save is
  refused fails unless a later action reads the message
  (`expect_visible`/`expect_text`/`expect_contains_text` on the message, or
  `check_text`) or is an `expect_response` for a 4xx; a check of the form's
  own heading does not. An error toast lasts only about 5 seconds. A save
  answered 408 or 429 fails as "the site was busy" and is retried, never
  expected.
- A refusal the case does not expect means the test case or its
  preconditions look wrong (a value it never fills in, a setting not in
  the state it assumes). Report it to the user with the message, and do
  not bend the script until it passes.

The same holds for anything the page shows that the case does not say: a count, a list or a state that
differs from the case is never written into a check. Keep the case's value and call
`report_case_divergence` ("When the case and the app disagree").

TCM keeps what the application refused, area by area, and the live guide
lists it under `## Known validation rules` with the action that caused
each: read it before you write the steps of a case in that area. When a
message the page showed is one you judge to be a rule the application
enforces, and the list does not have it, call `record_validation_rule`
with `message` (the page's own words), `after` (the action that caused
it) and, when the browser is not on the page it belongs to, `area`,
`page` and `step`. Call it with `remove: true` and the message to take
out a rule that no longer holds. Never record words you did not see on
the page.

In Claude's auto mode, reading a delete confirmation (`get_autorun_page`) can be refused as a deletion. A no_save discovery cannot delete anything: ask the person to approve that read rather than working around it.

### Mapping the menus

`/tcm:map-menus` maps whole modules ahead of time. Pass `mapping` as true
and name the `modules` to `start_autorun_discovery`; a mapping run needs
at least one. It is read-only: every save the page attempts is blocked and
counted, never a failed step, and the action's answer says how many were
blocked with `blocked`. It saves only its own areas with
`save_autorun_area`: a new name is saved as made by mapping, an earlier
mapping area is updated when its clicks or arrival changed (and answered
`unchanged` when they did not, which is a success), and an area a person
made is refused and left as it is. A run saves at most 150 screens; end it
and start another for the rest. `end_autorun_discovery` answers a summary
of what was added, updated, unchanged, unreached and blocked, which the
person sees under "Last menu mapping" in the Discovery dialog. A later
`/tcm:discover` uses the areas mapping made, listed in "This project's
areas".

Set the script's `area` to the area you explored, every time, even when
it is the module's default area: a script with no `area` only gets credit
for locators not tied to an area. That is the name `save_autorun_area`
gave it, or the area you started discovery in. A script also gets credit
for what was seen in the areas it goes to with `return_to_area`.

Write the script the way you explored: carry each step's actions out
live with `discover_autorun_actions` as you write them, in order, and fix
a step that does not do what the case says before you go on. Save with
`save_autorun_script` only once every step has been carried out. After
the save you may replay to the last step with `replay_autorun_to_step`
to confirm, but any fix after the save is a repair, declared in `edits`.

What a save checks:

- Every locator in the script must have been seen on the live app: every
  click, fill and check target, each link of a chained locator, the
  actions inside `when_visible`, and the tab actions. A part of a seen
  name counts as described under "Selectors", and a `when_visible`'s own
  locator may have been seen in any area (see "Dismissing what may not
  show up").
- How many elements it was seen matching depends on how it is used. A
  check that can pass with several matches (`expect_hidden`,
  `expect_count`, `wait_for`) may use a locator seen matching several
  elements, and so may the selector a `when_visible` waits for. Every
  other use needs a locator seen matching exactly one: an action (click,
  fill, upload, press_key, drag) and the checks that read one element (`expect_visible`, `expect_text`, `expect_text_moved`,
  `expect_contains_text`, `expect_attribute`, `expect_style`, `expect_enabled`,
  `expect_disabled`, `expect_checked`, `expect_focused`, and the table checks, whose table
  must be one). A locator never seen matching
  anything is refused for every use. A probe that matches nothing counts
  as seen for a check that passes with nothing there: `expect_hidden`, an
  `expect_count` of 0, and a `when_visible`'s own locator. Probe the
  locator as written while what it names is not on the page; every other
  use still needs it seen present, and a saved script that used it only
  that way vouches for nothing else.
- What was seen stays seen: a later discovery that reads the page without
  it (a wizard's earlier step, a dropdown's item, a toast) keeps it. It
  is let go only when the area's map is forgotten, or after 30 days not
  seen. What a `wait_for` or an `expect_text` found counts as seen too,
  tried, in a discovery, or inside a component a replay ran, even when it
  is gone a moment later (a toast).
- A `navigate` or `open_tab` address must be one discovery has visited.
- Three kinds of locator pass without a sighting:
  1. Text the script typed itself: a locator whose text or name contains,
     as a whole word or phrase, a value of at least 3 characters that the
     script typed in an earlier step. Typing "AutoTest Leave 7" lets a row
     "AutoTest Leave 7 Pending" through, but not a "Leave" button. A
     list or grid often cuts a long name short, so a locator whose text
     is the start of such a value counts too, when that start is at
     least 20 characters (after case and spacing are ignored).
  2. Text from the test case: a check (`wait_for` or an `expect_` action)
     whose text appears as a whole word or phrase in the case's own steps
     or expected results, of at least 3 characters.
  3. A repair: a save with `edits` checks only the steps it declares; the
     steps it leaves alone are not checked again.

A new script is checked in full. A script saved before is checked again
only when it is next changed.

A refused save lists every locator never seen, in step order, one to a
line, each with a hint when a close one was seen and what that use needs:
`Step N: <the locator> was never seen on the live app; this click needs
one seen matching exactly one element.` (at most 50, then how many more).
A locator that was seen says instead why it does not count: seen only
matching several elements (naming up to 3 it matched), never counted as one (probe it as written,
with its `nth` when it has one), or used only in saved checks. A part
of a seen name, where the full name is needed, is told to use the full
name as seen. Find each on the page with
`probe_autorun_locator` or `discover_autorun_actions`, then save again.
Never swap in a locator you did not see to get past the check.

Save every script you write with `save_autorun_script`. Do not hand the
person a file to bring in with Import scripts instead: an import is
checked the same way, every step of every script against the live app and
its test case, and is refused whole when any locator was never seen.

Saving while you explore is allowed. Name anything you create with the
environment's test name prefix. Delete only records whose name carries
that prefix. The app logs every write discovery sends.

An area listed under "Areas to explore" has no map yet, or a stale one:
explore it again before you write or repair a script there.

Look out for the API templates a case needs. Every answer that changed
data lists the requests the page sent that wrote it (method and path).
Each one that creates or changes something a case needs ready before it
runs (a cycle, a draft, a record, a setting) is a candidate API template,
so the next script can make that state through the app's own endpoint
instead of clicking through the screens. For each one, call
`list_api_templates` and check whether a template already sends that
method and path; if one does, use it (in a fixture or setup) rather than
scripting the screens again.

A request discovery saw that makes a case's starting state becomes an API
template when the API template tools are on (template guide first, build it
from the captured request, prove it); when they are off, list it under
"API templates to make" in your summary. When the API template tools are on:

- call `get_guide` with topic `api_templates` once per session, before
  the first template, and follow it;
- read the real request: with the network tools on, `get_autorun_request`
  by its id, `part` "request" for its headers and body, then "body" for
  the response the template's outputs come from; with them off, the
  method and path the write answer listed;
- save it by proving it: `prove_api_template` runs the draft and saves it
  only when every step passes.

When the API template tools are off, keep each one on a list instead: the
request's method and path, the case and step that sent it, and what it
made. End your discovery summary with that list under "API templates to
make", so they can be made with the API template tools and reused by
every case that needs the same state. Never make one from a request you
only guessed: only from a request discovery saw.

