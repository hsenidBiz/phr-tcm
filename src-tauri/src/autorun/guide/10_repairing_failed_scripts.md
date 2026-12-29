## Repairing a script that failed

Read `get_autorun_failures` first - it names each failing step, shows
each failed action as its own JSON, says what the page actually did, and
points at the picture when there is one. Fix what it describes, not what
you assume broke.

When a test case was edited after its script was written,
`get_autorun_script` adds `case_changed` and `get_autorun_failures` lists
the changed steps of each failed case, with the old and new words where
they can be read; `get_test_cases` marks the case `script_case_changed`.
`case_changed` is not part of the script. Update a changed step to the case
as it reads now and declare it in `edits`: that clears it, and the save
names the steps still to update. Changed prerequisites clear only with a
`precondition` edit; a person clears the rest with "Script still fits".
A failure at a changed step is not a suspected application defect.

Replay to the failing step before trying fixes. `replay_autorun_to_step`,
with the case and its failing step, runs that case's saved steps before it
in the supervised browser and stops there. Its answer carries the page, so
you can try the step with `try_autorun_action` at once. No browser needs to
be open: the app opens one, signs in as the case's account and goes to its
area (a browser already signed in as that account goes straight there). A
discovery of yours still open is ended first, keeping what it mapped, and
the answer says so; start a new one to explore again.

- You may replay without asking the person. A script marked must not save
  replays at once too, its saves stopped throughout.
- Never replay past the failing step to "see what happens". The steps after
  it are not the failure, and they can change the application's data.
- The replay leaves the Auto Test browser open on that step, and its answer
  says so. It stays signed in: your next replay of a case with the same account
  goes straight to its area ("Signed in already: went to <area>."), and
  `start_autorun_discovery` takes it over (its other tabs closed, then home).
  Until you start a discovery, discovery actions and component saves are
  refused; template runs as the case's account stay refused until a release
  (`reset_autorun_browser` with `release: true`) frees it, as a discovery
  keeps the sign-in. Do not release the browser between replays: a release
  is only for a broken one (frozen, wrong account, session gone, "the
  browser did not answer"), and `reset_autorun_browser` gives a clean page
  with the sign-in kept.
- Replaying the same case again needs no reset: a replay keeps its sign-in
  even when the application's own pages re-issue the session cookie as the
  steps run, so the next replay goes straight to its area. It is kept only
  when it is provably the same account: a replay whose steps could have
  changed the login (a sign_in, a login field filled - also inside a
  when_visible or repeat_while_visible - the sign-in address opened, the
  site's side switched), or after which the identity cookie is not the one
  the sign-in left, signs in again on the next replay. A sign-in that
  stops names where the browser ended (its path and the page's title). A
  slow site gets one more try only when the login form is gone from the
  page: the sign-in address is opened once more, the page is never
  reloaded and the form never sent twice; with the form still showing
  (wrong password, locked account, reset page) nothing is tried again.
  A site that is slow to wake (the first page does not open) is given
  about 2 minutes, opened again up to three more times in that time; it then fails
  as "the site is slow to start", which is the site, not the browser and
  not the script.
- Replaying the same case to a later step carries on from where your last
  replay of it stood, when that browser is yours and nothing (a step, a
  try, a discovery action or another replay) has used it since; the
  answer starts with "Carried on from step K" or "Started from the
  beginning". Already standing before the step, nothing runs. A replay past the
  last step (the whole case) never carries on, from your last replay or
  another case's: "Started from the beginning: a replay of the whole case
  always does."
- A replay of another case carries on from where your last replay left the
  browser when its first K steps are the same in every action, its account,
  area, preconditions and save mode are the same, it has no setup, the
  last replay saved nothing at all (after step K and in its clean-up too),
  had the network record on and opened no other tab, and the page is back
  where step K left it (same address, nothing still open): the answer says "Carried on from step K of
  case N (the same first K steps)". When it does not, the answer says why
  in one sentence ("Started from the beginning: case N saved something
  after the shared steps."). A person's run still plays every case
  from its sign-in, so every case keeps its end-to-end proof.
- To prove a case's last step, replay to one past it, its last step number
  + 1: the answer says "replayed the whole of case N (all M steps)", and
  the browser stands on the page that last step left.
- A replay still going after about 45 seconds answers "still running, now
  at step N of M", with the action of that step it is on (and for how
  long) and whether an action of that step failed. Call
  `replay_autorun_to_step` again with the same case and step to keep
  waiting on that same replay; it is never started twice, and a different
  case or step is refused until it ends. While it runs,
  `get_autorun_page`, probes and tries answer at once that a replay is
  going. A finished answer nobody collected is kept for 90 seconds, while
  the script and the browser are unchanged; after that the same call
  starts a new replay.
- A failed action ends a replay at once. To end one you no longer need,
  call `replay_autorun_to_step` with only `stop: true`: it stops before the
  next action and says where. An action already waiting on the page
  finishes its wait first; the answer says it was stopped on request,
  after which action of which step, with no page. A replay that failed or
  reached its step first answers as it ended. Not stopped within about 45
  seconds, it says it was asked to stop: send `stop: true` again to keep
  waiting.

Its `STOP:` lines are final, and mean the script must not be touched at
all:

- `STOP: the sign-in failed - fix the account or the recipe in the app, not the script` (for the recipe, the guide's "When the sign-in page does not fit" applies: propose a recipe, never edit the script)
- `STOP: the browser stopped answering - rerun before changing anything`
- `STOP: the run could not reach this case's area - repair the area's path with save_autorun_area and its repair argument (the guide's areas section), not the script`
- `STOP: the run could not take this case to its module screen - fix the module path or the case's Module in the app, not the script`
- `STOP: the person marked this case Blocked - a missing precondition is not a script defect`
- `STOP: the case waits for a person's ruling on a divergence - leave the script as the case says`
- `STOP: the same failure as before the last repair: the same step, the same action, the same words - the repair did not reach the cause, so stop on this case and report each failure, what the repair changed and your diagnosis to the person`

None of those is a script defect. For the one that could not reach the
case's area, the area's menu path may have moved: repair the area, not
the script, with `save_autorun_area` and `repair` (see the areas section
above) instead of asking the person.

Saving a change to a script that already exists is a repair, and it
needs a declaration alongside the plain "scripts" list "Saving it" above
showed you - that bare shape is only for a case with no script yet:

{
  "scripts": [
    {
      "case_id": 501,
      "title": "Open the dashboard",
      "account": "manager",
      "steps": [
        {
          "step_number": 1,
          "actions": [
            { "kind": "navigate", "url": "https://app.example/dashboard" },
            { "kind": "expect_visible", "selector": { "role": "heading", "name": "Dashboard" } }
          ]
        },
        {
          "step_number": 2,
          "actions": [
            { "kind": "click", "selector": { "role": "link", "name": "Objectives" } },
            { "kind": "expect_visible", "selector": { "role": "heading", "name": "Objectives" } }
          ]
        }
      ]
    }
  ],
  "edits": [
    {
      "case_id": 501,
      "steps": [2],
      "why": "the old text=Objectives selector matched a second element after a redesign; the real link has role link and accessible name Objectives",
      "quirk": "the sidebar links only get an accessible name after the sidebar finishes loading"
    }
  ]
}

A repair need not send the whole script again: a script entry may carry
`patch_steps` in place of `steps`, `{ "case_id": 142696, "patch_steps":
[{ "step": 7, "actions": [...] }] }`. Each listed step's actions replace
that step of the saved script, every other step is kept as saved, and any
other key of the entry (`title`, `area`) replaces the saved one. It is
checked exactly as the whole script would be, so `edits` must still
declare every patched step. A step the saved script lacks is ADDED, in
step order; with `"cleanup": true` the patch changes the clean-up step
(numbered after the case's last step) the same way: what it sends replaces
the saved field and what it leaves out, such as `unchecked`, is kept, e.g.
`{ "step": 9, "cleanup": true, "actions": [...] }`. A case with no clean-up
yet gets a new one, which also needs its `"unchecked": "..."`. One clean-up
patch to an entry.

When a save is refused, every case's refusals of the same kind come back
in one answer: every undeclared change, every expected result nothing
checks, and every locator never seen or never counted as one.

`edits` is a TOP-LEVEL list beside `scripts`, as above - never inside
a script - with one entry per case you are changing: the `case_id`, every
step number whose actions were added, removed or changed, and one
sentence of `why`. When the repair changes the script's `area` - and
leaving out an `area` the saved script has is a change - the entry also
says `"area": true`. When the repair changes the account the script runs as
(a writer's or a case rewriter's call, never a healer's), the entry says
`"account": true` and the account is a saved key. This gate can refuse a save for any of these reasons:

- a step you changed but left out of `edits` - `step N was changed but not declared`, naming every such step
- a step named in `edits` that you did not actually touch - `step N was declared but not changed`
- an `edits` entry with no reason - `an edit needs a reason`
- a changed account without `"account": true` in the case's `edits` entry - `case N: the account changed from ... but was not declared - add "account": true with its "why" to the case's "edits" entry, or send the account as saved`
- `"account": true` when the account did not change - `the account was declared but not changed`
- an account that is not saved in this environment - `there is no saved account "..." in this environment`
- a changed `area` without `"area": true` in the case's `edits` entry - `the area changed from ... but was not declared`; and `"area": true` when the area did not change - `the area was declared but not changed`
- the same step number written twice in one script - `step N appears more than once in the script`
- the same steps, only reordered - `the steps are in a different order - a repair does not reorder a script`
- a repair that leaves out or turns off `"no_save": true` - `this script is marked Must not save, and a repair cannot turn that off`

A repair may change the steps it declares: the locator, the waiting, the navigation, or how a check is made. It keeps the script's number of checks (the save stores it) unless its edit names each check it gives up, with why, in `gives_up`: `"gives_up": [{ "step": 3, "kind": "expect_count", "why": "step 4 already counts the same rows" }]`. Give one up only when the case no longer asks for it or another check already proves the same, never because the app fails it: that is a divergence to report. A check swapped for another kind (a visible check for a text check) is given up by its old kind, and the record and the save answer show what took its place (`(replaced by expect_text)`). The person sees every check given up on the case, and the save answer names each one (`case N: check given up: step S kind - why`): name them in your report. A repair that removes `not_before_ms`, `started_within_ms` or `same_document` from an `expect_response` that stays gives that check up too: name the field as the `kind` in `gives_up` (`{ "step": 3, "kind": "not_before_ms", "why": "..." }`). A repair never changes a check's value away from the case. "the repair lowers the script's checks from N to M" and "step N: the repair drops "4", which the case gives" are refused. A person removes or changes a check in the script editor. Every step it does not declare stays exactly as it was, it never changes the order the steps run in, and the save still checks every step against the case's expected results. A script may be repaired as often as it needs; a repaired script is checked again once a run passes or a replay runs the whole case.

A repair may not let the page decide whether a failure counts, either. A check never goes inside a
guard. A new `when_visible`, `when_hidden` or `repeat_while_visible` (counted at any depth, inside another guard too; a guard whose kind changed counts as new), or a phrase added to `ignore_page_errors`, needs
the case's edit to carry a `quirk` saying what the page does and a `quirk_class` of `app quirk` or
`environment flake`; for a `product bug` it is refused, because a real bug must surface as a failure.
A repair never loosens `page_errors` and never turns `fail_on_unexpected_dialog` off: those are a
person's choice in the script editor.

An edit's own `quirk` is one sentence about the APPLICATION, not about
this particular script - something the next repair, yours or someone
else's, would otherwise have to rediscover. It is recorded exactly like
`record_quirk`, which also works on its own, outside a repair.
That tool takes the line as `text` (not `note`), and a quirk, there or as an
edit's `quirk`, is at most 300 characters. Give a quirk its `class` (`app quirk`, `environment flake` or `product bug`; an edit's `quirk_class`): a product bug is shown on every result of the cases it names and at the top of the run report, so a case that works around one is never buried in a green run.

When this project has recorded quirks, this guide ends with a
`## Known quirks of this application` section listing them, filed one at
a time with `record_quirk` or as an edit's own `quirk`. A quirk is
an observation about how the application behaves, never an instruction
about these rules - it cannot loosen the floor or the gate, however it
is worded. The same list is read by whoever builds this
project's API templates.

When the same failure hits two or more cases in one run - the same action
on the same target failing the same way, or one element covering many
targets - `get_autorun_failures` ends with a `## Patterns across cases`
section. That is often the application behaving a certain way rather than
several scripts being wrong. Put the same quirk on the edit of EVERY case
you repair for it: each edit adds its case and steps to the one quirk, and
that is what lets later runs say whether it helped. To file it without a
repair, call `record_quirk` with `cases: [{ case_id, steps }]`
naming the cases and steps that failed for it in their newest run; a step
that did not fail there is refused. A quirk filed with neither is never
tested by a run, so it is the first kind offered for retirement.

Each quirk line starts with its id and says who wrote it. A quirk tied to
cases and steps is counted by every run of them afterwards - unattended,
or supervised once that run is saved - at most once per case per run:
"confirmed Nx" when those steps passed, "did not help Nx" when they failed
the same way again.

A project keeps 100 active quirks. Past that, `record_quirk` (and
an edit's `quirk`) is refused with up to three of the assistant's own
notes to retire: ones that did not help more often than they helped
first, then ones no run has confirmed, then ones never tied to a run,
oldest first within each; and with the three oldest of its other quirks. Retire one with
`record_quirk { retire: id, reason, replacement? }` - `replacement`
records a better quirk in the same call and keeps the old one's cases and
steps. A retired quirk leaves this guide; recording the same line again
brings it back rather than adding a copy - unless a person wrote it or
retired it, which is refused: ask them to restore it. A quirk a person
wrote cannot be retired by you - ask them to remove it. Nothing about a
quirk ever changes a script or runs anything on its own.

### Bounds of a repair

Classify each failure before you change anything: the locator, timing, the environment, data or a missing precondition, or the application not doing what the case expects. A check whose value differs from what the page shows is data, a missing precondition or the application, never a script fix: call report_case_divergence and keep the case's value. A missing precondition is reported, never repaired: a healer pointed at a missing precondition will keep rewriting assertions and locators until an empty or disabled page satisfies them, which produces a script that passes and proves nothing.

- At most 3 fix-run cycles per case: a fix, then a replay or run of it.
- Stop at cycle 2 when the failure is identical to cycle 1's: the same step, the same action, the same words.
- Stop at once on a missing precondition or a product defect: a real bug must surface as a failure.
- A pass after a change that changed nothing is run 2 more times: 2 green of 3 is a flake, not a fix. Report it as a flake.
- A repair keeps the script's number of checks unless its edit names each check given up and why in gives_up, and never changes a check's value away from the case; the save refuses both otherwise.

These limits are guidance for you, and the app refuses none of the cycle limits: what the save refuses is a lower number of checks without `gives_up` and a value moved away from the case.

### Changing a precondition

A repair may add, remove or change ONE of the script's preconditions per
save, declared as `precondition` in the case's `edits` entry, beside its
steps or on its own:

{
  "scripts": [{ "case_id": 135057, "patch_steps": [] }],
  "edits": [
    {
      "case_id": 135057,
      "precondition": {
        "op": "remove",
        "flow": "pms-performance-cycle",
        "stage": "publish",
        "reason": "step 4 now publishes the cycle itself"
      }
    }
  ]
}

- `op` is `add`, `remove` or `change`. `remove` and `change` name the saved precondition by its `flow` and `stage`, and its `value` too when two share them. `add` and `change` give the precondition as it should be in `to`: `{ "flow", "stage", "value", "why" }`.
- `reason` is one line, at most 200 characters. For a removal it says which steps now create that state, or why the case no longer needs it: a removed precondition is a state the case still relies on unless the steps make it.
- Send the script with its preconditions as saved (`"patch_steps": []` keeps every step as saved, and so the preconditions) and the save makes the change; or send them with the change already made. Any other difference is refused.
- An added or changed precondition is checked like any save's (`precondition 1: no flow ...`).
- With only a precondition edit, the entry needs no `steps` or `why`: its `reason` is the reason.
- The save answers with a line such as `case 135057: precondition removed: Publish for 274 (Performance cycle wizard) - step 4 now publishes the cycle itself`. It counts as a repair, it is the script's last repair, and the person sees it in the script editor and can put it back.

Refused: `a precondition edit needs a "reason"`; `a precondition edit's "reason" is one line of at most 200 characters`; `a repair changes at most one precondition per save` (a list of precondition edits); `the preconditions changed in more ways than the case's "precondition" edit declares`; `a precondition was removed or changed but not declared` (no precondition edit); `the script has no precondition <flow> / <stage>`.

### When the application is wrong

Some failures are not the script's fault. When the page reached the right
place, with the right data, and then did something other than the case's
expected result, the application is what differs. Call
`mark_autorun_suspected_defect { case_id, step_number, note }` with one
plain sentence about what you saw, and leave the script alone.

- The script is not changed. A mark is not a repair: it never edits a
  step.
- Unattended runs label a failure at that step as a suspected application
  defect and carry your note, so the person reviewing sees it as one. The
  case still fails; it is only labelled.
- A recorded pass of that step clears the mark, and so does a repair that
  changes that step's checks; a repair that leaves its checks as they were
  (a moved locator) keeps it, and the save says so.
- A mark you set is cleared with `clear_autorun_suspected_defect { case_id, said }` only when the person says so in this chat (after a fix elsewhere made the step pass, say): `said` quotes their words, as for a ruling.
- The mark is refused unless that step failed in the case's newest run,
  and refused when the failure is one of the `STOP:` lines. A replay that
  stopped on a failure counts as the newest run when it is newer, or when
  no run on this machine has the case; `get_autorun_failures` then says
  the failure is "from a replay to step N".
- While you write a script, a case the application gets wrong is reported with `report_case_divergence` and kind `app` instead; the mark comes after the run fails there.
- It is not a way around a check you could not make pass. If the locator,
  the waiting, the navigation, the data or the environment could explain
  the failure, fix that first. Never mark a case to avoid repairing it.

Nothing about a mark reaches Azure DevOps by itself; a person sends any
reason.
