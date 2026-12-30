## Drafts a case needs: fixtures and setups

A fixture is a saved list of API templates that makes a draft the same way
every time (see `get_guide`, topic `api_templates`). A script reaches one in two ways.

A shared draft: a step's value may hold `{{fixture.<id>.<output>}}`. When
the case starts it is replaced with that fixture's current output, the one
its newest successful run gave. Every case that names it uses the same
draft. A fixture that never ran is built by the first case that needs it, once
per run, on a test environment, for a case that must not save too (`no_save`
is about what the case does, not the data it starts with). A run
builds it only when what it creates carries the test prefix and every creating
step is listed in its `creates`; otherwise the case is Blocked until a person
runs it from API Templates, Fixtures. An unknown fixture or output is refused
when the script is saved.

A case's own draft: a script may declare `"setup": { "fixture": "<id>" }`.
The setup runs that fixture on every run of the case, after the
preconditions and before the case's browser signs in, so the case starts
from a fresh draft of its own. Its outputs reach the steps as
`{{setup.<output>}}`. A setup that fails Blocks the case with
`setup failed: ` and the fixture's own sentence. A fixture that has not yet worked on
this environment says `setup failed: this fixture has not worked on this environment yet`
instead; it is an API item to make work here (list_api_templates shows its state on
this environment), not a fault in the case.

Use a setup only when the case needs its own fresh draft, for example
because it changes or uses up the draft. Otherwise use a shared
`{{fixture...}}`: it costs no run per case.

Data a case needs is made, not waited for. When a case's data is missing,
or the case uses up a state, do not hold it back and do not ask: make what
it needs with a proven API template or fixture (`run_api_template`,
`run_api_fixture`), or by hand in the live app in an explore discovery
(`record_explore_change` lists it), then script the case. Never make data
with your own SQL: `db_query` only reads. Give each case that uses up a
state its own record (its own participant, record or cycle), so cases never
fight over one and a saver can replay twice. Name what you make with the
environment's test name prefix and a natural name. Never alter or delete
data the run did not create. A draft stays a draft unless the case needs a
published cycle, and only a cycle the run made may be published. Save what
you made as a fixture (`save_api_fixture`) so it can be rebuilt, and list
it in your report. Hold a case back only when its data cannot be made (no
template and no way in the app), and say why.
Where the script then gets it: "Preconditions", "Where a case's data comes from".

## Shared state a case changes

Some cases change shared state, for example publishing a cycle. Other
cases only work while that change has not happened, or after it is
reverted. A script can say so with two optional lists of names:

- `changes`: this case leaves something changed for the cases after it.
- `needs_unchanged`: this case needs that thing not yet changed (or
  reverted).

Auto Test uses them to order the cases and to stop a run where a person
must reset the environment.

Mark a case only when it really leaves shared state that another case
depends on. Re-runnable cases that clean up after themselves carry no
marks.

The publish example:

- the case that publishes has `"changes": ["cycle published"]`;
- each case that edits the draft cycle has `"needs_unchanged": ["cycle published"]`.

    { "case_id": 503, "title": "...", "changes": ["cycle published"], "steps": [ ... ] }
    { "case_id": 504, "title": "...", "needs_unchanged": ["cycle published"], "steps": [ ... ] }

A case that flips shared state and flips it back should put the flip-back in
its clean-up step, guarded, so a failure partway does not strand the state:
see the example in "Checking thoroughly".

A name is a short phrase, for example "cycle published" or "appraisal
submitted for A001". Reuse one name for one change across the set: names
are compared trimmed and case-insensitively, so "Cycle published" and
"cycle published" are one name, but "cycle publish" is another.

The same name in both lists is allowed. A case that needs X unchanged and
then changes X is the usual shape, for example "publish the cycle".

A name is 1 to 60 characters, and each list holds at most 10 names. Every
save refuses a list that breaks these rules, one sentence per problem:

- `changes: "<name>" is longer than 60 characters`
- `changes holds more than 10 names`
- `changes: a name cannot be empty`
- `changes: "<name>" is listed twice`

and the same four for `needs_unchanged`.

A repair may change these lists. Marking a saved script is not a repair:
it needs no "edits" and is not counted as a repair. When you save a
script that has marks, send its marks back as they are, or the person's
marks are lost.

`set_autorun_order` sets the order Auto Test runs a PBI's cases in, with
each case that needs a name unchanged before the cases that change it, and
does not change Run Tests' order. Without a saved order, Auto Test already
works out a suggested order from the marks. A saved order replaces the
suggestion for every later run until the person picks Use suggested order,
so set one only when a particular order is wanted. When `get_current_pbi` names a suite, omit
`pbi_id`: the order is the suite's.

A case that needs the site in a particular state is marked the same way.
A case that checks an empty list needs no cycles to exist, so it carries
`"needs_unchanged": ["a cycle exists"]`, and every case that creates a
cycle carries `"changes": ["a cycle exists"]`:

    { "case_id": 601, "title": "...", "needs_unchanged": ["a cycle exists"], "steps": [ ... ] }
    { "case_id": 602, "title": "...", "changes": ["a cycle exists"], "steps": [ ... ] }

Then case 601 runs before the cases that create a cycle, and the environment
does not need setting up again. When a case creates, deletes, publishes or
submits shared data, or needs the site in a particular state, mark it
`changes` or `needs_unchanged`, reusing one name for one change across the
PBI. Once its scripts are written, call `set_autorun_order` if an order is
needed and report the order and any reset points and settings to set.
State needed before a run: a precondition, declared in the case's
`preconditions`, not a mark.

## Settings a case needs

Some cases need an application setting at one value, for example an
approval workflow switched on, while other cases need it off. A person
switches such a setting by hand between runs of cases. A script says so
with `needs_state`: each setting the case needs, with the value it needs.

    { "case_id": 701, "title": "...", "needs_state": { "Approval workflow": "ON" }, "steps": [ ... ] }
    { "case_id": 702, "title": "...", "needs_state": { "Approval workflow": "OFF", "Rating scale": "5 point" }, "steps": [ ... ] }
    { "case_id": 703, "title": "...", "steps": [ ... ] }

Auto Test groups the cases into batches whose cases agree on every
setting they name, trying to keep the pauses few, and the run pauses
before each batch for a person to set what changes, for example "Before
Batch 2: Set Approval workflow to OFF". Case 703 names no setting, so it
can run in any batch.

Use `needs_state` for a setting a person switches between values, where a
case needs one of them. Use `changes` with `needs_unchanged` for state a
case uses up or changes as it runs, such as publishing a cycle, that a
person must put back. A case can carry both.

Setting names and values compare like mark names: trimmed, ignoring case,
with spaces inside collapsed.
Each is 1 to 60 characters, and a script names at most 10 settings. One
setting needed at two values in the same script is refused:
`needs_state: "<name>" cannot need both "<value>" and "<value>" - pick one value`.
Like marks, settings are not a repair; when you save a script that has
them, send them back as they are.

## Every expected result is checked

Every step whose test case has a non-empty expected result must be
checked by the script - an `expect_` or `check_` action, or a step
marked `"unchecked"` with a one-sentence reason. `save_autorun_script`
enforces this against the real, live test case every time it is called,
not just the first time a script is written.

The save refuses with one of two sentences when a step falls short:

- `step N expects "..." but the script has no step N` - the case has a step the script never wrote
- `step N expects "..." but the script checks nothing there - add an expect_ action, or say why in "unchecked"` - the step exists but asserts nothing and gives no reason

Some steps are not machine-checkable - "the layout looks correct", "the
report reads sensibly". Do not invent an expectation that only appears
to cover them: leave the step with its navigation actions, mark it
`"unchecked": "<why>"`, and say so in your reply. The person is
watching; an honest gap is worth more than a green tick that means
nothing.

## Checking thoroughly

A check is only as good as what it can catch. A test case that says "each",
"every" or "all" is a claim about a whole list, so check the whole list. A
check that would pass even if the app were broken is worse than none.

**"Each", "every", "all".** Use `expect_each` over the list, never a count
and never just the first item. `min` is the fewest items the list may hold:
when the case says how many at least, say it there, and the check fails on a
shorter list instead of passing on an empty one. The list must hold still for
750 ms, so give it a `timeout_ms` of at least 1500. `selector` is a locator
(a plain string selector is refused), and `child` must be seen inside that
list as a whole chain.

    { "kind": "expect_each", "selector": { "css": "div[data-cycle-id]" },
      "child": { "css": "h3" }, "matches": "^AUTOTEST ", "min": 2, "timeout_ms": 3000 }

**Live data.** Do not copy a number or a date the app showed today into
`equals`: it changes. Use `matches` on `expect_text`, `expect_attribute` or
`expect_each`, a regular expression for the shape of the text:
`"^Showing 1-10 of \\d+$"`. It is case sensitive, matches anywhere in the
text unless written with `^` and `$`, and sees runs of whitespace as one
space. `\w`, `\d`, `\s` and `\b` match English letters and digits only, so a
name with an accent needs an explicit class (`[A-Za-z\\u00C0-\\u00FF]`). The save
refuses a pattern with an inline flag such as `(?i)`, `\A`, `\z`, `\p{...}`, a
`[[:alpha:]]` class or a class inside a class, one over 500 characters, and
one that fits any text. For a count use `at_least` or `at_most` on
`expect_count`, not a hard-coded total. `at_most` passes once the count has
held for 750 ms, so give it a `timeout_ms` of at least 1500.

**Order.** When the case states an order, use `expect_order`, with one text
for each item it names. Others may sit between. Each text only has to be part
of an item, and case matters, so "Published" is not found in "Unpublished"
but "Draft" is found in "Draft (3)": write enough of the text to tell items
apart. Give it a `timeout_ms` of at least 1500. When the case gives the whole list ("Level 1 to Level 4",
"only these options"), add an `expect_count` of the items with the case's number, so an extra item fails:
`expect_order` alone lets others sit between.

**Position.** When the case says where something is ("on the right", "at the
top", "below the title"), use `expect_position` with a relation. Relations
only, no pixel sizes or distances: a layout moves a few pixels without being
wrong. A corner puts the element's centre in that quarter of the other element.
Give it a `timeout_ms` of at least 1500. When the case says "centred" or
"aligned", use `centred_in`, `centred_vertically_in`, `left_aligned_with`,
`right_aligned_with` or `top_aligned_with`. "Centred on the page" means
centred in the page's main container, so name that container in
`relative_to`. An element still moving less than 1 px per look counts as at
rest.

**A colour.** When the case names a colour ("the status is green"), use
`expect_style` with `"colour": "green"` on `color`, a `-color` property,
`fill` or `stroke`, not an `equals` on one shade. `gray` is accepted for
`grey`.

**Scrolling.** To reach something below the fold, or to end of a list, use
`{ "kind": "scroll" }` with a `selector`, or with `"to": "bottom"` (or
`"top"`), and `within` (only together with `to`) to scroll one box. It works on a disabled or covered
target. It checks nothing: check what the end of the list shows after it.

**A message that comes and goes.** When the case says a message or label shows
while something happens (a toast, "Saving...", a submit button's caption
while a request runs), use `expect_text_seen` with the text, after the action
that causes it, in the same step. The step is watched from its start, so it
catches text that came and went, across a page load too. When the case says
nothing is shown, put `expect_no_message` after the action: it fails on a
toast that appeared and left. Use `within_ms` for a longer quiet wait (default 1500, at most 10000). Both stay in saved scripts and run in a replay or a run, but they watch a whole step, so a lone `try_autorun_action` or discovery action refuses them: prove them by replaying the step (`replay_autorun_to_step`).

**A workbook's sheets.** To check how many sheets a downloaded file has, use
`sheet_count` in `expect_download`; a CSV counts as 1.

**A list that pages.** When the case says a list shows something ("All shows every status") and the list is newest first, the cards may be pages in. Walk to them with `page_until` rather than narrowing the list with a search the case does not make: a search proves less than the case says. A thing inside a card is a chain in `until` (the card, then the thing), never two separate targets.

**Everything the expected result names.** Each thing a step's expected result names is checked: a
message, a state, a column, and an icon too. An icon has no accessible name, so reach it by css
inside the element it belongs to: `[ { "role": "row", "name": "Group" }, { "css": "i.fa-sitemap" } ]`.
Having no name is no reason to leave it out; when it truly cannot be reached, say so in your report.
A timing it states ("about 800 ms after the last keystroke", "at once") is checked too, with
`not_before_ms` or `started_within_ms` on the request's `expect_response`, and so is "the page
does not reload", with `same_document`.

**The place the case names.** When the case says where a thing is (in that row, in the dialog,
under Target), chain the check inside that place:
`[ { "role": "row", "name": "Common Automation" }, { "role": "cell", "name": "Pending", "exact": true } ]`.
A page-wide match proves only that it is somewhere. `nth` counts the matches as the page is now, so
`nth: 0` of a button whose caption changes once it is used points at the next row after the first
change: when the case works on one row after another, reach each row by what stays (its name, its
id), not by `nth`.

**An action the page does not allow.** When a step asks for something the page does not allow
(choosing an option that is disabled), check that as the fact (the option is disabled, or not in
the list) and name it in your report. Never put another action in its place without saying so.

**A check that something is absent needs a positive control.** `expect_hidden`
and `expect_count` of 0 pass when the locator matches nothing, so a locator
that is wrong passes forever. The save refuses one whose locator "was only
ever seen matching nothing on the live app". There are three ways through:
probe the locator where it is shown (in any area), or have the script check
the same thing present somewhere else, with the same last part, or, for
something the app never shows anywhere ("no access-denied message"), name it
by the case's own words, as a text or a role with a name: the save lets it
through without a sighting and says so (`from_case`). In a chain, every link
must be the case's own words or have been seen matching something: an unseen
css or role scope still refuses it. A css or a role with no name still needs a
sighting, and the same words in a click are refused. An icon has no words to
name it by: reach it by css, and probe it on a record that shows it. Say a
Draft cycle card has no Unpublish switch. The switch is seen on a Published
card, so check it absent on the Draft card and present on the Published one:

    { "kind": "expect_hidden", "selector": [ { "css": "div[data-cycle-id=\"10749\"]" },
        { "role": "switch", "name": "Unpublish" } ] }
    { "kind": "expect_visible", "selector": [ { "css": "div[data-cycle-id=\"10750\"]" },
        { "role": "switch", "name": "Unpublish" } ] }

A use that passes with nothing there (a guard, a `repeat_while_visible`, an
`at_most`) is no proof. The save judges only the new and changed steps, and
never one unchanged from the saved script.

**Names that can match a second record.** A name matches as a part of the
page's name, so "Open Cycle 7" also finds "Open Cycle 70" as soon as both are
on the page. Put `"exact": true` on every `Open <name>`, and on any name that
is part of a longer one:
`{ "role": "link", "name": "Open AUTOTEST Cycle 7", "exact": true }`. When the
save sees such a name also inside a longer seen one, it adds a note.

**Records the script relies on.** A case that opens a record someone made by
hand (a cycle, a leave type) lists it in `preconditions`, or in `needs_records` when a saved setup finds it, so a run without it
is Blocked before step 1 instead of failing halfway (see "Preconditions").
A record the script makes itself (it types the name and clicks a save button in an earlier step) needs none, and the save adds a note when it finds a test record named with no precondition.

**A search that waits.** A debounced search shows stale rows for a moment
after typing. Wait for it as "Tables and grids" says, with an
`expect_response` on the search request.

**Putting shared state back.** A case that flips a toggle and flips it back
puts the flip-back in the clean-up step, guarded, so a failure partway does
not strand the state for the next case. The guard looks for the state to be
undone and clicks only then. It needs `"exact": true` here, because
"Unpublished" holds "published":

    { "step_number": 7, "cleanup": true, "unchecked": "puts the cycle back to unpublished if a step failed first",
      "actions": [ { "kind": "when_visible",
        "selector": [ { "css": "div[data-cycle-id=\"10750\"]" }, { "text": "Published", "exact": true } ],
        "then": [ { "kind": "click", "selector": [ { "css": "div[data-cycle-id=\"10750\"]" }, { "role": "switch" } ] } ] } ] }

