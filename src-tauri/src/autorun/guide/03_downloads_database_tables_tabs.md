## Checking a downloaded file

Some expected results are a file: "the template downloads with the
right columns" (case 137540), "the error log lists the rows that failed"
(case 137537). `expect_download` checks the file the browser saved. It is
a check, so it satisfies a step's expected result like an `expect_`
action. The file stays on this machine with the run and is never sent to
Azure DevOps.

Put the click that starts the download in the same step, just before
the `expect_download`. It looks only at a download that
started during this step: one that started in the step before is never
this step's, even when it finishes during it. The first download the step started is
the one checked, once it has finished.

137540, a template's columns, checked with `headers.exact`:

    { "kind": "click", "selector": { "role": "button", "name": "Download Template" } },
    { "kind": "expect_download", "name": "*Template*.xlsx", "headers": { "exact": ["Employee No", "Name", "Department"] } }

137537, an upload's error log. Use one of these two, whichever fits the
file the application gives; they are alternatives, not two checks on one
download. A .csv or .txt log, checked with `contains_text`:

    { "kind": "click", "selector": { "role": "link", "name": "Download error log" } },
    { "kind": "expect_download", "name": "*Error*.csv", "contains_text": ["Row 4: Department is required"] }

Or a workbook, checked with `cells`:

    { "kind": "click", "selector": { "role": "link", "name": "Download error log" } },
    { "kind": "expect_download", "name": "*Error*.xlsx", "sheet": "Errors", "cells": [ { "ref": "B2", "text": "Department is required", "match": "contains" } ] }

A payslip or report printed to PDF, checked with `pdf`: the employee's
name anywhere, two pages, and the total on the last page:

    { "kind": "click", "selector": { "role": "button", "name": "Download Payslip" } },
    { "kind": "expect_download", "name": "Payslip*.pdf", "pdf": { "contains": ["Ada Lovelace"], "pages": { "equals": 2 }, "on_page": [ { "page": -1, "contains": "Total" } ] } }

The names, buttons and words above are examples: use the file name the
application really gives, with `*` for the part that changes (a date, a
number), and the words the case's expected result names.

- `name` is required. It is matched against the whole file name,
  ignoring case, exactly or with `*` standing for any run of characters.
  End it with the file type (`.xlsx`, `.csv`): the keys below are only
  accepted when the type is known before the file arrives.
- `within_ms` is how long to wait for the download to start and finish:
  15000 when left out, at most 120000.
- `sheet`, `sheet_count`, `headers` and `cells` are only for a name ending in
  .xlsx, .xls or .csv.
  - `sheet` is the sheet by its name; the first sheet when left out. A
    CSV has one sheet and ignores it.
  - `sheet_count` is how many sheets the workbook has, a whole number of
    1 or more (a CSV has one). It reads no cells, so it needs no `sheet`.
  - `headers` is the first row: `{ "exact": [...] }` (exactly these, in
    this order) or `{ "contains": [...] }` (each of these, in any order).
  - `cells` is a list of `{ "ref": "B2", "text": "...", "match": "exact" }`.
    `match` is `exact` (the default) or `contains`, and text is compared
    trimmed. A cell is compared as the value the file stores, not as a
    spreadsheet formats it: a date reads as its serial number and 50% as
    0.5, so check header and text cells, not dates or percentages.
- `contains_text` is only for a name ending in .csv or .txt: each text
  must appear somewhere in the file.
- `pdf` is only for a name ending in .pdf, and never beside `sheet`,
  `headers` or `cells`. Its text is compared ignoring case, with every run
  of spaces and line breaks as one space. It takes any of:
  - `contains`: a text, or a list of texts, each somewhere in the PDF;
  - `pages`: exactly one of `{ "equals": n }`, `{ "at_least": n }` or
    `{ "at_most": n }`;
  - `on_page`: a list of `{ "page": p, "contains": ... }`, where `page`
    counts from 1 and -1 is the last page.

  A PDF that needs a password to open, a scanned PDF with no text in it,
  and a damaged one all fail with `the PDF's text could not be read`; the
  app log says which. A scanned PDF is never read as an image.
- Saving refuses a key the file type cannot carry, a `within_ms` out of
  range, a `ref` that is not a cell like B2, and an empty list.

A passed check says `downloaded "<name>" (<size>)` and what it found; a
failure says what the file held instead, or that no download started
within the time. The content of a file over 50 MB is not read, and a sheet
whose filled part spans over 1,000,000 cells (rows times columns) is
refused with `the spreadsheet is too large to check (over 1,000,000 cells)`.

Tried on its own with `try_autorun_action`, an `expect_download` is a
step of its own: it sees only a download that starts while it waits, so
let the person start the download while it waits. In a watched run or a
try it waits at most 30 seconds, whatever `within_ms` says.

Watched runs list no downloads, because their download folder is emptied
when the browser closes; only an unattended run keeps its files.

## Checking the database

Use `expect_database` after a save, to prove the change reached the
database and not only the page. It reads; it never writes.

- Best: note the id the page shows with `remember_text` (`"as":
  "request"`), then write `{{noted.request}}` in the SQL. The save refuses
  a `{{noted.name}}` that no earlier `remember_text` of the case notes.
- Otherwise match the values the script typed, and add `ORDER BY <the
  newest column> DESC` with `TOP 1`, so the check reads the row the step
  just made and not an older one.
- Keep the SQL narrow: one table, a `WHERE` that names the row. `count`,
  `at_least` and `at_most` count the rows the query returns, so select the
  key column and not `COUNT(*)`, which always returns one row. To check a
  total that `COUNT(*) AS total` computes, use `"column": "total"` with
  `equals`, and give that query an `ORDER BY total`.
- Only a `SELECT` is accepted. A write is refused when the script is saved.
- Never put quotes round a placeholder. `{{noted.request}}`,
  `{{setup.*}}` and `{{fixture.*}}` are filled in as quoted text for you.
- A `column` check needs an `ORDER BY`, so the row it reads is the same
  one each time. `exists` alone needs none.
- It waits for the answer to hold, up to `timeout_ms`, so a slow save does
  not fail it.

It needs the Database Access module on and a database chosen for the
environment on the AI Bridge tab. Without them the step fails and says
which is missing: "This step checks the database, but Database Access is
turned off", or "... no database is chosen for this environment on the AI
Bridge tab". A database that cannot be reached is a failure to try again,
not a finding about the app.

## Tables and grids

Four checks read a table or grid the way a person does - by its column
headers - instead of by cell positions or CSS:

    { "kind": "expect_row", "table": { "role": "grid", "name": "Employees" }, "cells": { "Status": "Active", "Name": "Ann" } },
    { "kind": "expect_no_row", "table": { "role": "grid", "name": "Employees" }, "cells": { "Name": "Ben" }, "exact": true },
    { "kind": "expect_sorted", "table": { "role": "grid", "name": "Employees" }, "column": "Joined", "order": "descending", "as": "date" },
    { "kind": "expect_row_count", "table": { "role": "grid", "name": "Employees" }, "equals": 5 }

- `table` is an ordinary locator (frame chains included) that finds a
  `<table>`, or an element with `role` `grid`, `treegrid` or `table`.
  Anything else fails with "... is not a table or grid".
- Columns are found by their header text, trimmed and ignoring case. An
  unknown column fails and lists the columns the table has.
- `cells` matches each text inside its cell, ignoring case; with
  `"exact": true` the cell must equal it. `expect_row` needs one row with
  every cell; `expect_no_row` fails on the first row that has them all.
- `expect_sorted` passes over blank cells. `as` is `"text"` (the default,
  ignoring case), `"number"` or `"date"` (`yyyy-MM-dd`, `dd/MM/yyyy`,
  `MM/dd/yyyy`, `d MMM yyyy`). When the dates could be day-first or
  month-first and the two readings order them differently, give the
  format: `"as": { "date": "dd/MM/yyyy" }`.
- A number may have `,` between thousands, decimals after a `.`, a
  leading `-`, one `%` at the end, and one currency sign or code at the
  start - `$`, the pound or euro sign, `LKR`, `Rs` or `Rs.` - before or
  after the `-`, with or without a space: `1,234`, `-5`, `40%`,
  `LKR 1,250.50`, `-$5`, `Rs. 900`. A column may mix them. `(5)` is not
  read as a negative number.
- Text is sorted by lowercased character order, which can differ from
  the page's own order for accented letters.
- `expect_row_count` takes exactly one of `equals`, `at_least` and
  `at_most`.

Each check reads the table again until it holds or its `timeout_ms` (the
step's check timeout) runs out, so a grid still loading is waited for.
A check that something is absent - `expect_no_row`, `expect_row_count`
with `"equals": 0` or `at_most` - passes only once the table has stayed
the same for 750 ms, because a grid whose rows have not arrived yet looks
empty. Where the case allows it, put a positive check first (an
`expect_row` for a row that must be there), so the grid has loaded before
the negative check reads it.

Only the rows the page has drawn are read: a grid that shows rows page by
page, or loads them as it scrolls, is checked as it is shown. Filter it or
page to the rows the case is about first. Rows in a table's footer
(`tfoot`) are not read. Column spans are not followed: cells are matched
to headers by their position in the row.

After typing in a search box, wait for the list to settle (the other rows
gone, the target visible) before clicking. A click sent while the list
redraws for the filter is lost: a `wait_for` on the target's own control,
and an `expect_hidden` on the rows the filter removes, come first. For a
debounced search, an `expect_response` on the search request in the step
that types makes it wait for the new results, so a stale list cannot
satisfy the wait; if an unattended run seems stuck there,
`get_autorun_network_wait` says whether it is paused because the company
network is unreachable.

## Browser dialogs

A page's own `alert`, `confirm` and `prompt`, and the browser's "Leave
site?" prompt, are answered the moment they open, so the page never
waits. Without an `expect_dialog`, every one is accepted (OK) and the step
says so: `a confirm dialog was accepted: "..."`.

To check one and choose the answer, put an `expect_dialog` in the step
whose action opens it - anywhere in the step: every `expect_dialog` is
armed when its step starts, claims the next dialog in any tab, and judges
it once the step's other actions are done:

    { "kind": "click", "selector": { "role": "button", "name": "Delete" } },
    { "kind": "expect_dialog", "text": "Delete this cycle?", "answer": "dismiss" }

- `answer` is `accept` (OK) or `dismiss` (Cancel), and is required.
- `text` must equal the message (trimmed); `contains` must appear in it,
  ignoring case. Give one or neither, never both.
- `prompt_text` is typed into a `prompt` before OK; it needs `"answer":
  "accept"`.
- `within_ms` (default 10000, at most 60000) is how long it waits for its
  dialog once the step's other actions are done.

A dialog with the wrong words has still been answered as asked, so the
page carries on; the step fails with `the dialog said "...", not "..."`
or `the dialog said "...", which does not contain "..."`. No dialog fails
it with `no dialog appeared within N seconds`. Two dialogs in one step
need two `expect_dialog`s, in the order the dialogs open.

A case that must notice any dialog it did not expect sets
`"fail_on_unexpected_dialog": true` beside `case_id`. A dialog nobody
expected is then still accepted, so the page can go on, and the step it
appeared in fails with `an unexpected confirm dialog appeared: "..."`.

A dialog that opens between steps, before the next step has started, is
accepted and noted but never fails a step, even with
`fail_on_unexpected_dialog`. A watched run reads `fail_on_unexpected_dialog`
and `page_errors` from the saved script: an edit to them that has not been
saved yet does not apply.

## Tabs

A case's browser has named tabs. The tab a case starts in is `main`, and
every step acts in the current tab: `click`, `fill`, `wait_for`, every
check and `api_request` included. A tab name is 1 to 30 letters, digits,
`-` or `_`. `main` cannot be closed. A step that names a tab that does
not exist fails with `there is no tab <name>`, and so does every action
after the current tab closed by itself, until a `switch_tab`.

Every tab belongs to the same browser and the same signed-in session: no
tab signs in on its own, and a second user in another tab is a job for a
second case with that account. A no-save script's guard covers every tab.
When a case ends, every tab but `main` is closed. A tab the page opens
that no step expects is noted in the log (`a tab opened: <path>`) and
left open; it never fails the case on its own. A replay to step N opens
the tabs again by running steps 1 to N-1.

`expect_tab` and `expect_tab_closed` are checks; the other three are
actions. `expect_tab` takes only a tab the page opened since the previous
step began, never one opened earlier, and fails with
`no new tab opened within <n> seconds`, or, with `url_contains`, with
`the new tab's address does not contain "<text>"`. A tab is named as
soon as it opens, which can be before it has loaded its address: follow
`expect_tab` with `url_contains`, or with an `expect_` check that waits
(`expect_visible` on something the new page shows), before any one-shot
address check such as `check_url`. `open_tab` follows `navigate`'s rules:
the same allowed origins and the same refusals. `expect_tab_closed` on the
current tab makes `main` the current tab again, as `close_tab` does.

**Follow a new tab.** A link with `target=_blank` (or `window.open`)
opens a tab; the script follows it, checks it and comes back:

    { "kind": "click", "selector": { "role": "link", "name": "View report" } },
    { "kind": "expect_tab", "name": "report", "url_contains": "/reports/" },
    { "kind": "switch_tab", "name": "report" },
    { "kind": "expect_visible", "selector": { "role": "heading", "name": "Leave Report" } },
    { "kind": "close_tab", "name": "report" }

**A second tab on the same record.** The script opens the record again in
a second tab, changes it in one, and checks what the other shows:

    { "kind": "open_tab", "name": "second", "url": "/hr/employee/42" },
    { "kind": "click", "selector": { "role": "button", "name": "Deactivate" } },
    { "kind": "switch_tab", "name": "main" },
    { "kind": "click", "selector": { "role": "button", "name": "Save" } },
    { "kind": "expect_visible", "selector": { "role": "alert", "name": "This record was changed in another tab" } }

**One tab ends the session, the other reacts.** There is no action of its
own for this: use `expire_session` in one tab, then `switch_tab` and a
check in the other.

    { "kind": "open_tab", "name": "second", "url": "/hr/home" },
    { "kind": "expire_session" },
    { "kind": "switch_tab", "name": "main" },
    { "kind": "click", "selector": { "role": "button", "name": "Save" } },
    { "kind": "check_url", "contains": "/login" }

A tab the page closes itself (a print preview that closes after
printing) is checked with `expect_tab_closed`:

    { "kind": "expect_tab", "name": "preview" },
    { "kind": "switch_tab", "name": "preview" },
    { "kind": "click", "selector": { "role": "button", "name": "Print" } },
    { "kind": "expect_tab_closed", "name": "preview" }

`open_tab`, `switch_tab` and `close_tab` cannot appear inside a
`when_visible`, and no tab action can appear in a sign-in recipe.

## Which PBI

Call `get_current_pbi` first: it gives the PBI selected in TCM (id, title, project) or says none is.
If the person named a PBI and it is TCM's, continue without searching Azure DevOps; if it differs,
ask which one to use. If they named none and TCM has one, say
"PBI <id>, <title>, is selected in TCM - is that the one?" and wait for their yes before you continue.
If TCM has none, find it with `search_pbis`, or ask the person for the id. You cannot change TCM's
selection. Only the assistant the person talks to asks: a subagent never asks about the PBI, it uses
the PBI id it was given. When `get_current_pbi` names a suite instead (no PBI is selected), the cases
come from that suite: read them with `get_suite_test_cases`, passing the plan and suite ids it gives.

## Basic mode

`get_current_pbi` also says, once the app has told it, whether the person has Auto Test's Basic or
Advanced screen (`autorun_mode`, or "Auto Test mode: simple." when no PBI is selected; the value "simple" is what the person sees as Basic). You can read
it; you cannot change it. The person may be in Basic mode: do not send them
to Discovery, Components, Fixtures or the sign-in recipe; offer to do it, or ask them to switch to
Advanced. Basic also hides Replay to step, Import scripts and Clear scripts, and shows a script
read-only. A person in Basic mode still sees what stops a run, so say what you did about it in
plain words.

## Who the case runs as

Never put a username or a password in a script. Logins belong to the
person running the script: each tester keeps their own accounts in the
app, and the project has one sign-in recipe that knows how to use them.

A script says only WHICH account, by its key:

    { "case_id": 501, "title": "...", "account": "hr.admin", "steps": [ ... ] }

The app signs that account in before step 1, from a saved session when
it has one. If a case changes hands ("the employee submits, then the
supervisor approves"), use `sign_in` at the point where the person
changes. Do not write the login page's fields into a script at all: no
`fill` on a username or password, no click on a Login button.

`get_accounts` lists the keys the active environment has (see
"Environments" below). You can also ask the person which keys they use,
or use the ones already present in the project's other scripts. A key is
lowercase letters, digits, dot, underscore or hyphen.

`check_autorun_sign_in` says which accounts can script a screen before any
case is written for it. Name the accounts (`accounts`, at most 3 per call:
split more across calls, as each sign-in takes as long as one does). It
signs each in once, in a browser of its own (never yours, and never the
person's), one at a time, and with `area` walks the area's menu path the
way a run does. Per account it answers that the account reaches the area,
or where it stopped (the page's path and title), or why the sign-in
failed. An account whose password is expired (the environment's expiry
query) or that someone else is signed in as is not signed in at all, and
neither is one when the environment's active-session query cannot be asked
(fix the query or turn on database read access). It is refused while a
run, a replay or a discovery has the Auto Test browser, and while it goes a
run, a replay or a discovery that starts is refused: reset_autorun_browser
or the person's Cancel ends it. The result stays on the account for that
area; `propose_accounts` with the same `area` lists the logins that
reached it first (a check over 7 days old no longer ranks).

`navigate` is held to the site address and its allowed sites, whether
the sign-in is the project's own recipe or the built-in one. Only with no
site address and no saved recipe is it unrestricted. This covers an authored `navigate` only: a link the page follows, or a
redirect, can still leave those origins, so it is a guard against a
mistyped address, not a sandbox.

