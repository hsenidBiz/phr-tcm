## Selectors

A `selector` says which element. The best form is a locator, because it
says it the way the test case does - by what the control IS and what it
is CALLED:

- `{ "role": "button", "name": "Add Method" }`
- `{ "role": "textbox", "name": "Method Name" }`
- `{ "role": "dialog", "name": "Add Rating Method" }`
- `{ "text": "Step 1 of 6" }` - the deepest element showing those words
- `{ "css": "#save" }` - for a real id or data-testid

`role` is the ARIA role (button, link, textbox, checkbox, switch,
combobox, searchbox, dialog, heading, row, cell...) and `name` is the
accessible name: a button's words, a field's label. Both come from the browser's own
accessibility tree, so they match what a screen reader would announce.

Before deleting, find the row by its own name, never by `nth` on a list
others share: another record can sit at that position. The save notes a
delete that picks by `nth`.

A row that one script deletes and applies again comes back at the END of its
list, so every script that picks a row of that list by position (`nth`,
`:nth-child`, `:first-child`) breaks while the app is right. Pick rows by
their text (`has_text`), never by position. The save notes the scripts in the
same area that pick by position beside a script that `changes` something there.

`name` and `text` match loosely - contains, ignoring case and extra
spaces. Add `"exact": true` when a near miss exists ("Save" and "Save as
new"). Use `exact: true` when a name is part of another, such as
"Continue" and "Save & Continue": without it "Continue" matches both.

With `"exact": true`, and in `expect_text` and `expect_contains_text`, a
text CSS draws in other capitals (`text-transform: uppercase` draws
"Duration" as "DURATION") matches the case's words as written in the
page: write the case's words, never the drawn capitals. A check that
matched this way says `as written in the page`.

A list narrows from left to right, each entry searching inside the one
before it:

    [ { "role": "dialog", "name": "Add Rating Method" },
      { "role": "button", "name": "Add Method" } ]

Only what a person could SEE is matched. Applications keep hidden copies
of dialogs and menus in the page; they are ignored unless an entry says
`"visible": false`. A form control drawn at no size under a widget of
its own, such as a toggle switch's input under its slider, counts as
seen when its label can be seen, and a click on it clicks that label.

A locator must end up meaning exactly one element. If it matches several,
the action fails and says how many: narrow it with a list, `"exact"`, or
`"nth"` (zero-based: `{ "css": "tbody tr", "nth": 0 }` is the first row).
`nth` picks from THAT entry's matches across everything the previous
entry matched, taken in page order, not from the matches inside one of
them. Only `expect_count`, `expect_each`, `expect_order`, `expect_hidden` and `wait_for` are
happy with many.

`has_text` keeps only the matches that hold this text (`{ "css": "tr", "has_text": "AutoTest Grp 7" }`),
the way to reach a row or card by the name it holds, instead of `nth`. It reads
the element's text only (not a field's value), ignores case and runs of spaces, and is applied before `nth`.
It is refused when empty.

Use full names, and probe `nth` locators exactly as written. A check that
may match several (`expect_hidden`, `expect_count`, `expect_each`, `expect_order`, `wait_for`) may name
a part of a seen name in the same role, of at least 3 characters, on a
plain locator (one entry, no `nth`, no `"visible": false`, not `"exact"`):
"Reviewer:" for the text "Reviewer: 30%", "Evaluators" for the
progressbar "Step 4 of 9 Evaluators". Every other use needs the full name
as it was seen, and a refusal names the seen one that holds the part. An
`nth` or `has_text` locator is seen only once it was probed with it as written.

A misspelt field is rejected, not ignored. Each entry takes exactly one
of `role`, `text` or `css`.

A plain string still works and means what it always has: a CSS selector
(first match), or `text=Some Words` (last match). It has no visibility
filter, so prefer a locator in anything new.

Prefer, in this order: `role` with `name`, then a `data-testid` or `id`
through `css`, then `text`. Words are the most readable and the most
fragile - they break when the wording changes, which is exactly when a
human would notice anyway.

Every locator comes from the live page: what `get_autorun_page` printed,
what `probe_autorun_locator` matched, or what `discover_autorun_actions`
acted on (see "Discovering the app").

## Seeing the page

Every browser the app drives shows a 1280 x 720 page at scale 1, the same as
Playwright's default, so a layout you see while writing a script is the layout a
run sees.

Three tools let you look before you write, against the Auto Test browser:
the one the person has open on the Auto Test tab, or your own discovery
browser (see "Discovering the app"):

- `get_autorun_page` shows what the accessibility tree calls things, one
  element per line, with the locator that reaches it on the end of the
  line. It answers the first 120 lines, then a line saying how many more
  there are. Ask for more with `limit` (at most 3000), or list one part
  of the page with `within`: a locator, written as a script writes one,
  such as a dialog or a form. Only that element and what is inside it is
  listed; a `within` that matches none is refused; one that matches
  several lists the first and says how many matched. A css string counts
  every visible match. `nth` beside `within` picks one, counting from 0
  as a locator's `nth` does. `query` lists only the lines that contain
  it (case ignored) with the lines they sit under, from the whole page,
  and records nothing as seen. The page a replay,
  `start_autorun_discovery` and `discover_autorun_actions` answer stops
  at 120 lines too; send
  `page: false` to any of them to leave the page out of the answer. Every
  page answer prints the side menu (the navigation landmark) only when it
  changed since your last answer, else one line saying it did not;
  `page: "full"` on any of them (or on `get_autorun_page`) gives the whole
  tree.
  After the first answer, a `discover_autorun_actions` page shows only
  what changed since your last page from that browser: `+` lines that
  appeared and `-` lines that went, under the lines they sit in, or
  `page: unchanged since your last answer`. A new address, or changes
  that are not shorter than the page, gives the usual page.
  `"page": "whole"` asks for the usual page, `"page": "full"` the whole
  tree and `"page": false` none. The other page answers keep their usual
  page.
- Visible text that no line's name already says (a span, a div, a
  paragraph: "Self 20%", a status badge) prints as a `text "..."` line
  with a text locator on its end. A read counts a text line against every
  line of the page whose words hold it, a control's name included: one no
  other line holds counts as matching exactly one element, so a row of
  text read from a table can go straight into an `expect_visible`. A
  read that missed a frame does not count it: probe it then. Past the
  line limit, text lines are left out before any control's line.
- A line with no locator on its end names nothing a script can act on:
  the page itself, a list bullet, and the options of a native list
  (a customizable one included), which a script picks with `fill` on the
  list, by the option's label.
- `probe_autorun_locator` says how many elements a locator matches right
  now, before it goes into a script, and for each the role and name the
  page read gives it (`page read: button "Edit ..."`) when its own text
  is not that name. `matches: N` counts every match; of several, the first
  ten are listed, each as `nth i:` (counting from 0, as a locator's `nth`
  does). A Playwright selector (`:has-text`, `:text-is`, `>>`) is refused:
  use CSS or a role and name. `show: "html"` answers each match's opening
  tag with its attributes (`class` too) and 300 characters of its HTML.
- `try_autorun_action` runs one action in that same browser and says what
  happened - a rehearsal, not a run: no run or step record is kept, but
  what the try found on the page counts as seen. Every try names
  the case it is for, `case_id` beside the `action`, and is refused
  without it: a case marked `no_save` is tried with its saves stopped,
  as in a run.

A failed action, a try and `get_autorun_failures` may point at a picture
of the page. The answer gives its full path, a file in the store's `shots`
folder: open it directly with the file reader. Never search the disk for a
picture, by its name or otherwise - a search of the drive can run for
minutes and stall the work. Prefer `get_autorun_page` (give it a `limit`)
or `probe_autorun_locator`, which answer in text and need no picture.

The person opens their browser and signs in - you cannot do either in
it, except through a replay to a failing step (see "Repairing a script
that failed"), which the app opens and signs in for. To explore on your
own, open a browser of your own with `start_autorun_discovery`. In the
person's browser you never navigate away from where they are unless the
case's own step says to. A `fill` you try really types
into the application, so use test data, not the real thing. Never try
`sign_in`: a tried sign-in is refused, and outside a replay the person
signs in.

## Network, cookies and elements

Look under the page, and test an edge case, in the Auto Test browser. The
network tools (`search_autorun_requests`, `get_autorun_request`,
`autorun_capture`, `autorun_har`, `set_autorun_headers`, `autorun_cookies`)
are there only while the person has switched Network tools on, on the AI
Bridge tab, for the active environment: it is off until they do, so ask them
when you need it. The reads and `autorun_capture` work in the person's
browser too; the header and cookie changes need one you opened (a discovery
or your replay).

- `search_autorun_requests` lists the requests the page made on the
  application's site, newest first and paged; with filters, only those that
  match. `get_autorun_request` reads one by its id: the request, or with
  `part` its response or the response's body. A body comes in pages of
  20 000 characters: pass `offset` for the next.
- `autorun_capture` shows, or with filter fields sets, what the capture
  keeps from now on. Each set replaces the whole filter, and what it leaves
  out is gone: it cannot be brought back. `autorun_har` with `export` or
  `import` saves it as a HAR file in TCM's own captures folder and reads it
  back as a set, by name; read an imported set with `from`.
- Build API templates from captured requests when the API template tools
  are on. Fetch the template guide first (`get_guide` with topic
  `api_templates`, once per session, before the first template), then read
  the real call with `get_autorun_request` (the request, then
  `part: "body"`) instead of guessing its shape, and prove it with
  `prove_api_template` (see "Discovering the app"). When they are off, list
  the request under "API templates to make" in your summary instead.
- Passwords, tokens, session cookies and keys are hidden in everything these
  tools show, and headers are an allow-list: never cookies or authorization.
- Nothing is captured until the app's site is confirmed by a sign-in: a
  replay or a discovery.
- `set_autorun_headers` sends extra headers with every request;
  `autorun_cookies` with `action` "list" lists the app's cookies, "set" sets
  one and "clear" signs out for real. It has no default action.
- Test headers and cookies stay until you remove them, reset the browser
  (`reset_autorun_browser`) or release it, and every answer names them
  ("Changed for testing: ..."). Reset or remove them before proving a fix:
  a pass with one in place proves nothing about the normal page.
- The sign-in's cookies (HttpOnly, `.ASPXAUTH`, `.AspNetCore.*`, the session
  and anti-forgery cookies, names like a secret) and method-override headers
  are refused, and so are `X-Original-URL` and `X-Rewrite-URL`, which send a
  request to another path. A cookie list reads the app's confirmed site, or
  a `url` on it or a parent domain of it; a parent domain's `url` lists only
  the cookies set for that domain or above it, not the app host's own.
- `probe_autorun_locator` with `show` (no switch needed) shows one element's
  styles, listeners, animations and structure, and whether a click at its
  centre reaches it. It also shows the listeners above the element: a
  capture-phase listener above it is the usual reason a click does nothing.
  A script checks a computed style with `expect_style`.

