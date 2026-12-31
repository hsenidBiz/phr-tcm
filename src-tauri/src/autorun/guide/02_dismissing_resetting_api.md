## Dismissing what may not show up

Some things appear only sometimes: a cookie banner, or PeoplesHR's
"Another active session" prompt when the account is still signed in
somewhere else. A plain `click` on them fails on every run where they do
not appear.

**Pop-ups the runner closes by itself.** The project's sign-in recipe
lists known pop-ups under `close_when_shown` - for PeoplesHR, the cookie
banner. Right before every click, fill, drag or upload, the runner looks
once, without waiting, and if one of them is up it clicks its close
control (the banner's x, never Accept All); the step then says "closed the
cookie banner first". This happens in runs, tries, discoveries and replays
alike. So a script needs NO guard for a listed pop-up - do not add one. A
"covered by div#cookieBanner" failure means the close did not work; the
step says so too. An older script's guard on the banner may stay: once
the runner has closed it, its x is not shown (even when it is still in
the page, outside the visible part of it), so the guard is skipped. The
runner closes a pop-up only before those actions: on a page whose next
action is a check, the banner can still be open, and the page a tool reads
(`get_autorun_page`, a replay's answer) can still list its x:

    { "kind": "when_visible", "selector": { "css": "#btnCookieClose" }, "within_ms": 4000, "then": [ { "kind": "click", "selector": { "css": "#btnCookieClose" } } ] }

**The application's own error message.** A listed entry marked `error` - for
PeoplesHR, the message saying something went wrong "while loading the
page" - is closed like the others, also before each menu click of a trip
and after a sign-in, again while it stays, at most five times at one
place. The case's result does not change, and the case, its report and
your answer (`closed_errors`) say it was closed. So do NOT script closing
it, and tell the person when an answer says it was closed: the
application failed to load something, even where the case passed. When the
message is what the case tests, check it straight after the action that
raises it (a check never closes it) and aim at it: an action on the message
or anything inside it leaves it to your script.

For anything NOT on that list, guard the click with `when_visible`:

    { "kind": "when_visible", "selector": { "role": "button", "name": "Continue here" }, "then": [ { "kind": "click", "selector": { "role": "button", "name": "Continue here" } } ] }

- If the target becomes visible within `within_ms` (default 2000, at
  most 10000), the `then` actions run in order, and the step records what
  they did. Otherwise the step passes with "not shown, skipped" and the
  run moves on. Shown means visible and inside the visible part of the
  page, after the page is scrolled to it: one left in the page outside
  that part is not shown.
- `then` holds plain actions, and one guard (`when_visible` or
  `when_hidden`) at most inside it (see "A guard inside a guard" below);
  no `sign_in`, and no checks (`expect_`, `check_`, `api_request`,
  `expect_response`). A guarded click is a tidy-up, not an assertion, so
  nothing inside it counts toward the expected-result floor. Put the
  check after the guard. No `expire_session` or tab action either.
- `then` may hold `return_to_area`, to recover from a bounce to the home
  page: guard on something only the home page shows, and walk back to the
  case's area (or a named one); the step carries on at its next action.
  Not reaching the area stops the step, as a `return_to_area` of its own
  does.

    { "kind": "when_visible", "selector": { "role": "heading", "name": "Welcome" }, "then": [ { "kind": "return_to_area" } ] }

- A `then` action that fails fails the step, as any action would.
- Close a banner with its own close button, never Accept All, so a run
  records no consent.
- Use it only for something that genuinely may not appear. A step the
  test always expects belongs in the script as a plain action.
- A save checks the `when_visible` selector, and any `then` action on
  that same locator, against what was seen in every area of the project,
  not only the script's: a banner seen on the sign-in page counts. The
  selector is a guard, so it counts seen matching any number of elements,
  or none (a probe that matched nothing); a `then` click on that same
  locator still needs one seen matching exactly one element.
- In the clean-up step only, a `then` action on a locator that was never
  seen (an Activate button that shows only on some days) is not refused:
  the save notes that it is checked the first time its guard fires, and a
  run or replay in which the guard fires and the action works files that
  locator as seen. A locator seen in any way (matching several, say) keeps
  its refusal, as do the guard's own selector and every locator outside a
  clean-up guard's `then`.

**`when_hidden`: act when something is NOT there.** It is `when_visible`
the other way round, for "if it is missing, put it back". It makes the
same wait (`within_ms`, default 2000, at most 10000) and holds the same
kind of `then`. It acts only when the locator matches nothing on the page
(an element that is there but hidden still counts as there): if anything
matches at any point in the wait, the step passes with "on the page,
skipped" and the `then` never runs; only a locator that matched nothing for
the whole wait lets the `then` run, so it never acts on a first empty look at
a page that is still drawing. Use it where a case needs the item to exist
and it may not:

    { "kind": "when_hidden", "selector": { "role": "heading", "name": "Financial" }, "within_ms": 3000,
      "then": [ { "kind": "click", "selector": { "role": "button", "name": "Apply template" } },
                { "kind": "click", "selector": { "role": "menuitem", "name": "Financial" } } ] }

That one reads "if there is no Financial goal group, apply it from the
template". Guard on the thing itself being absent, never on a count or a
badge that only happens to be right today ("1 Active Goal Group").

**A guard inside a guard.** The `then` of a `when_visible` or `when_hidden`
may hold one level of guard: one inside it, not one inside that. Rebuilding
a missing baseline group that a stray extra group may be sitting next to:

    { "kind": "when_hidden", "selector": { "role": "heading", "name": "Core" }, "within_ms": 3000,
      "then": [ { "kind": "when_visible", "selector": { "css": ".goal-group", "has_text": "Extra group" }, "within_ms": 1000,
                  "then": [ { "kind": "click", "selector": [ { "css": ".goal-group", "has_text": "Extra group" },
                                                             { "role": "button", "name": "Delete group" } ] },
                            { "kind": "click", "selector": { "role": "button", "name": "Yes" } } ] },
                { "kind": "click", "selector": { "role": "button", "name": "Apply template" } } ] }

The delete finds its row by the name it holds (`has_text`), never a bare
"Delete group" button that every group has, so a baseline group is never
the one removed. The inner guard runs when the outer one's turn reaches it, makes its own
wait, and is skipped or acts on its own; the step records both. A guard in
the inner guard's `then` is refused ("one level of nesting"). Neither
kind may sit in a `repeat_while_visible`'s `then` beyond a plain
`when_visible`. A save checks the inner guard's selector against every area
as it does the outer's, and in the clean-up step a `then` target there that
was never seen is noted and filed when its guard acts, at either depth. A
`then` target is filed as seen only when the guard around it acted: a
`when_visible` that showed, a `when_hidden` that did not.

In a repair, a new guard needs the edit's `quirk` and `quirk_class` ("Repairing a script that failed").

## Resetting a list to a known state

A case that adds rows must be able to run again: a goal group it created
last time is still there, and a second "Add" fails or adds a duplicate.
Reset the list first with `repeat_while_visible`, which deletes every
leftover row while never touching the baseline rows other modules' data
depends on. Never repeat a `when_visible` several times for this.

    { "kind": "repeat_while_visible", "selector": { "css": ".goal-group .delete" }, "max": 20,
      "except": ["Customer Focus", "Operational Excellence"],
      "then": [
        { "kind": "click", "selector": [ { "css": "[data-autorun-row]" }, { "css": ".delete" } ] },
        { "kind": "click", "selector": [ { "role": "dialog", "name": "Confirm" }, { "role": "button", "name": "Yes" } ] }
      ] }

- Each pass looks ONCE, without waiting, for the visible matches of
  `selector` - usually the delete icon each row has. No match left that
  is not protected: the loop ends and the step carries on.
- A match's ROW is the nearest `tr`, `[role=row]` or `li` holding it (the
  match itself counts); failing that, the nearest element above it with
  a `data-*-id` attribute (`data-id`, `data-goal-id`). A row is PROTECTED
  when it, or anything inside it, reads exactly one of the `except` texts
  (its text, or a field's value), ignoring case and extra spaces:
  "Customer Focus" protects "customer  focus", never "Customer Focus 2".
- The pass works on the FIRST unprotected match. Its row is marked
  `data-autorun-row` while `then` runs, and a `then` locator that starts
  with `{ "css": "[data-autorun-row]" }` is found inside that row only - so
  the click lands on the row being processed, never on a fresh first
  match, and a protected row is never acted on even when it is first in
  the list. Locators that do not start with it (the confirm dialog's Yes)
  are found across the page as usual.
- With `except`, at least one `then` action must start in the row, and no
  `then` action may name the loop's own selector across the whole page:
  both are refused at save. A match that sits in no row then fails the
  action - point `selector` at something inside each row.
- With `except`, the loop first checks that its rows can be told apart:
  when the page shows an `except` text but no match's row reads one, it
  stops before the first pass and says what the row rule found - point
  `selector` inside each row. The save refuses a loop discovery stopped
  that way.
- `max` is required, 1 to 200: the hard cap. Unprotected matches still
  there after `max` passes fail the action, and the step stops:
  "still 3 rows after max 20 passes". Pick a `max` well above the leftovers you
  expect, not 200 by habit.
- After each pass the loop waits for the page's requests to finish, then
  for the row to go, up to `settle_ms` (default 5000, at most 30000) -
  raise it on a slow site. A pass that fails because its row has already
  gone ends quietly.
- `then` holds plain actions, `when_visible` (to confirm a dialog only if
  it shows; plain actions inside it) and `expect_hidden` (to wait for the
  row to go). No other check, no other loop, no `sign_in`,
  `use_component`, tab action or `expire_session`. A `then` action that
  fails (an `expect_hidden` whose row stays included) fails the step,
  unless its row has already gone.
- The step's outcome says how many passes ran and what it kept: "ran 3
  passes, none left; kept 2 protected (Customer Focus, Operational
  Excellence)".
- A save checks `selector` (it may have been seen matching several, one
  per row) and every `then` locator against what was seen. A row-scoped
  locator is checked without its `[data-autorun-row]` link, and may have
  been seen matching several too.
- The selector must be a locator object; a selector string takes only one
  match and is refused. The mark is set in the row's own document, so a
  list inside a frame cannot be scoped this way.
- Never reset a list a case does not own. A list other cases read is
  shared state (see "Shared state a case changes").

## Checking the API

Some expected results are not on the screen at all: "the cycle is saved",
"the rule is stored with the right name". Two actions check the
application's own requests. Both are checks, so either one satisfies a
step's expected result, like an `expect_` action.

`expect_response` checks a request the page made. Do the thing that sends
it (a click, usually) and then check it, in the same step:

    { "kind": "click", "selector": { "role": "button", "name": "Save" } }
    { "kind": "expect_response", "method": "POST", "url_contains": "/PerformanceCycle/Save", "status": 200, "json": { "success": true } }

- It looks only at requests the page started since the step began. A
  request from an earlier step is not seen, so put the check in the step
  that causes the request.
- `url_contains` is required. It is a path fragment such as
  `/PerformanceCycle/Save`, matched against the path and query of the
  request, ignoring case. It is never a full address: the host is never
  part of the match, so an address with `://` in it can never match and
  is refused.
- `method` is optional (any method matches when it is left out). `status`
  defaults to 200. `timeout_ms` defaults to 10 seconds.
- Every `expect_response` of a step is armed when the step starts, so a
  request an earlier action of the step made is caught. Each takes the
  step's oldest matching request that no earlier `expect_response` of the
  step took, passing over one the page cancelled when a later one matches,
  and its answer says which: `the step's matching request 2 of 3, sent
  after action 3 (press_key) began`. A request that never finishes within
  the time fails, and the answer says it had not finished. A timed check
  (below) takes the request that started first instead, and waits for it
  if it is still going.
- When the case says when a request starts, time it from the action before
  the check in its step (the last keystroke, the Enter, the click):
  `not_before_ms` fails a request that started sooner than that ("about
  800 ms after the last keystroke": `"not_before_ms": 600, "timeout_ms":
  2000`), and `started_within_ms` fails one that started later ("at once":
  `"started_within_ms": 300`). The start is the browser's own record of
  when the request was sent, never when it was answered, so a slow server
  does not fail it. The answer gives the measured start, `started 812 ms
  after action 2 (fill)`, so a near miss shows before it turns flaky.
- The time counts from when the action's input was delivered (the last
  key or click), or for an action that sends none (a select or date
  `fill`, `navigate`, `reload`) from when it finished. A highlight or a
  wait for the element never counts. After a `use_component` it counts
  from the component's last action.
- The app's clock and the browser's can differ by a few milliseconds, so
  the start is judged with 25 ms to spare: a request that started up to
  25 ms before the action began counts as starting at it, and each bound
  is met 25 ms early or late.
- `not_before_ms` must be shorter than the time the check waits
  (`timeout_ms`, or the default 10 seconds).
- A timing is a check value. One the case states ("800 ms", "0.8 s",
  "1,000 ms"; a range such as "600 to 900 ms" holds both ends) is held by
  the case; a margin around it (600 for "about 800 ms") needs a because
  naming the duration the case gives.
- `"same_document": true` fails when the page loaded a new document during
  the step (a full reload) instead of fetching again. It looks at the top
  frame only, a moment (300 ms) after the response, so a reload the page
  starts when the response comes is caught. The step's own words hold it
  when they say the page does not reload ("does not refresh", "without a
  full page reload"; a reload of something else, such as "no data
  reload", does not); otherwise it needs a because.
- These three go on an `expect_response` of the step itself (not inside
  `when_visible`), after the action that sends the request (a
  `when_visible` or `repeat_while_visible` between them is refused, and a
  component counts as the actions it runs), in a step that goes to no
  other page. A timed or `same_document` check cannot be tried on its own
  with `try_autorun_action`: it needs the step's earlier action. Try it as
  part of its step with replay_autorun_to_step.
- The Playwright code Export to Playwright writes judges the three as the app does,
  with the same 25 ms to spare. Playwright knows a request's start time only once a
  response arrives, so an unanswered request reports "had not finished"
  there, where the app reports its start. The start is judged before
  "had not finished", and no full reload by comparing the page's document.
- A request the server redirected is judged on the redirect it answered:
  give that status (302, say) to check a form that saves and then moves
  on. Any other status fails, naming the path it was sent to.
- Tried on its own with `try_autorun_action`, an `expect_response` is a
  step of its own: it sees only the requests the page makes while it
  waits. A request made by an action you tried before it has already gone
  by, so trying the click and then the check says no request matched. To
  rehearse it, try it right after telling the person to do the action
  that causes the request, give it a longer `timeout_ms`, and let them do
  that action while it waits.

`api_request` makes the page ask its own site a question, without
touching the screen:

    { "kind": "api_request", "path": "/api/cycles/42", "query": { "include": "rules" }, "expect": { "status": 200, "json": { "name": "Q4 Cycle" } } }

- GET only. Nothing is ever written this way.
- `path` is a path on the site you are testing, starting with one `/`.
  It is never an address, and it has no `?` or `#` in it: put the query in
  the `query` map, which is encoded for you.
- It is sent as the signed-in person, so what it returns is what that
  person is allowed to see. If their session has ended and the site
  redirects to its sign-in page, the check fails and names that page.
- `expect.status` defaults to 200. `expect.json` is optional.

With `json`, the body must be JSON, and only the fields you list are
compared. A nested object is compared the same way, a list or a plain
value must be equal, and any other field in the answer is ignored. List
the few fields the expected result is about, not the whole body. Answers
over 64 KB cannot be checked this way. A failure names the method and the
path (never the query or the host) and shows the start of the body with
anything secret hidden.

A status on its own proves little. A sign-in page or an app shell sent
straight back with 200 and no redirect passes a check on the status
alone, for either kind, so give `json` whenever the answer must be data.

Looking up the real address, path and fields:

- Do not guess endpoints. Call `list_api_templates`: of the API templates
  saved for this project, the ones marked proven have run against this
  site, so they show real paths, methods and response fields. Use it as
  reference only. Copy a path or a field name from a template, but
  never run a template from a script: a script has no action that does,
  and a template writes data.
- What a check asserts comes from the case's expected result, written
  down by a person. If the case says the saved name is "Q4 Cycle", the
  `json` says "Q4 Cycle", whatever the code or a template happens to
  return. If the expected result does not say what the data should be, do
  not invent it: check only what it does say, or mark the step
  `"unchecked"` with the reason.

