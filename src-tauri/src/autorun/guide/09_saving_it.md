## Saving it

Before every save:

- Probe every final locator with `probe_autorun_locator`, exactly as it is
  written in the script, immediately before saving. A chain is probed as
  its list, and is seen as a whole. A locator changed
  after its last probe is a guess.
- A step is either `unchecked` (no checks at all, and the reason) or
  checked, never both. A checked step lists what its checks leave out in an `unchecked` list of { item, why }. A step whose `unchecked` is one sentence and that also checks
  something is refused.
- Check a ticked box with `expect_checked` on the element you saw (a
  checkbox, radio or switch): it reads the box's live state, which
  follows clicks. Never `expect_attribute` with `checked`: the `checked`
  attribute does not follow a click, it only says how the box started.
  Check any other state with `expect_attribute`, never by adding a state
  to its selector.
  Whether a control can be used is `expect_enabled` or `expect_disabled`,
  which read the `disabled` property, `aria-disabled` on it or around it,
  and a disabled fieldset around a form control, together. When the case
  says clicking a disabled control does nothing, check `expect_disabled`
  and then `expect_no_change` on it: a `click` on a disabled control is
  refused. An attribute that must not be there is
  `expect_attribute` with `"absent": true` instead of `equals`.
- A `{{fixture.*}}` or `{{setup.*}}` placeholder may stand in a name or a
  text (`{ "text": "Draft {{setup.cycle_name}} Pending" }`), in a quoted
  attribute value (`div[data-cycle-id="{{setup.cycle_id}}"]`), or next to
  fixed text in an id or class (`#cycle-{{setup.cycle_id}}`). Anything
  else is refused: `{{prefix}}` and `{{now:...}}`, a whole id or class
  (`#{{setup.x}}`), and any other place in a selector. The save accepts it
  when something seen there fits around it; the value's shape is checked
  once the run has filled it in. When such a locator is still refused,
  open the fixture's draft by its unique name instead. A `{{record.*}}`
  placeholder stands in the same places.
- `"dry_run": true` checks a save, writing and recording nothing: it runs
  every check a save makes, the seen check included, and answers "Dry
  run: nothing was saved." with what it would save, or the refusal a
  save would give (every locator never seen, listed at once). Only an
  answer starting "saved" saved.
- Every check's literal value is compared with the case's steps, expected results and preconditions:
  the numbers of `expect_count` and `expect_row_count` (`equals`, `at_least`, `at_most`) and
  `expect_each` (`min`), how many `texts` an `expect_order` lists, and the text of `check_text`,
  `expect_text` (`equals`), `expect_contains_text`, `expect_order`'s `texts`, `expect_each` (`equals`,
  `contains`), `expect_dialog` and each cell value of `expect_row` and `expect_no_row`. A pattern
  (`matches`), an attribute's or a style's value, `true` and `false` (`expect_checked`, and an attribute
  such as `aria-pressed`), a count of 0 or 1, a number written as text, the `name` or `text` an
  `expect_visible` locator ends with, and what an `expect_download` holds (`contains_text`, `headers`,
  `cells`, a PDF's phrases and page counts) are compared too, exactly as text is: one the case does not hold and
  no `because` covers is refused, so give it a `because`. A pattern is from the case when every word of 3
  or more letters or digits written in it is the case's, an optional letter or group counting in either
  form (`participants?` is held by "participant" or "participants"). `true` and `false`, 0 and 1 are from the
  case when the step's own words say so. True: checked, ticked, selected, enabled, pressed, expanded,
  shown, visible, active, or "is on", "turned on", "switched on". False: unchecked, unticked, disabled,
  collapsed, hidden, inactive, or "is off", "turned off", "switched off". "not", "isn't" or "no longer" just
  before a state word flips it, so "is not selected" says false only. Zero: 0, zero, none, nothing, or "no"
  and a noun. One: 1, one, "a single". Words such as open, on, current, no and only say nothing alone.
  A repair keeps every one of these values the case gives, and a value it changes is held like a new one.
  An address and a response are not compared, nor are a downloaded file's name and sheet, an
  `expect_sorted` column or a tab's address, which say where to look. Exempt: `at_least` 0 or 1 and `min` 1, text
  under 3 characters that is not a number, anything holding a `{{placeholder}}`, text starting with the
  environment's test name prefix, a value the script types or uploads, and a precondition's value. A
  range the case gives ("Level 1 to Level 4") counts each of its members.
  A value the case does not contain needs a `because` on its step saying where it comes from, one
  line of at most 200 characters, never what the app shows, with its `provenance`: `assumed` (the
  default: the case defines it indirectly,
  `"because": [{ "value": "6", "why": "one row per DEF level the precondition lists" }]`) or
  `invented` (you chose it where the case leaves it free,
  `{ "value": "USD", "why": "one currency the case leaves free", "provenance": "invented" }`). A
  value the case holds is `from_case`, which the save works out; a value the script types or uploads
  is invented by the script. The save answer gives each case's sources (`case N: check values: 5 from
  the case, 1 assumed, 1 invented, 2 exempt`) and lists every assumed and invented value
  (`case N: assumed: step S "6" - ...`): repeat them in your report before you say the work is done.
  A count the case states differently is refused naming both, and no `because` lifts it.
  A value chosen by clicking an option is not typed, so a check on it needs a `because` unless the case states it.
- A script is checked (`checked` in its JSON) only while it is proven: a run or replay of the case
  that fails or is Blocked clears it, a pass of the whole case sets it again, and a save of a case
  with a divergence waiting for a ruling leaves it off. A script that is not checked does not vouch
  for its locators. A case is done only when its script is checked.
- A save refused during a discovery only because some locators were never
  seen checks those locators on the discovery's current page once, on its
  own: each one found there visible is recorded with how many elements it
  matched, and the save is checked again. The answer then starts with
  `Recorded on the current page:` and the locators it recorded, with
  `(matched N elements)` after one that matched several. A check that can
  pass with several matches may use such a locator; an action still needs
  one that matched exactly one. A locator holding a placeholder is not
  checked this way, and nothing is clicked or typed.
- Every locator must have been seen on the live app. An action needs one
  seen matching exactly one element; a check that can pass with several
  matches (`expect_hidden`, `expect_count`, `wait_for`) may use one seen
  matching several, and for those a part (at least 3 characters) of a
  seen name in the same role counts too. Every other use needs the full
  name as seen. A `when_visible`'s own locator may have been seen in any
  area. The whole rule is "What a save checks", under "Discovering the
  app".
- Changing a script that already exists is a repair, with `edits` beside
  `scripts`: one entry per case, `{ case_id, steps, why, area?, quirk?,
  precondition? }`. `steps` is every step number you changed; `area` is
  true when you changed the script's area, leaving out one it had
  included; `quirk` is something you learned about the application; and
  `precondition` adds, removes or changes ONE precondition (`{ op, flow,
  stage, to, reason }`), and `gives_up` names each check the repair drops.
  Steps you leave out of `edits` must stay exactly as they were; a declared
  step keeps the script's checks unless `gives_up` names each one dropped,
  and never moves a check's value away from the case. A precondition removed
  or changed without a precondition edit is refused. A repair may send `patch_steps` in place of `steps`, changing or adding a step.
  "Repairing a script that failed" has the shapes and every refusal.

An absence check (`expect_hidden`, or `expect_count` of 0) whose locator was
only ever seen matching nothing is refused, because it could pass with the
locator wrong. This applies only to new or changed steps; "Checking
thoroughly" gives the three ways through. One named by the case's own words
is saved and listed as `from_case`: repeat it in your report. Other things a save notices come back
as `case N: note: ...` lines after the answer: a loose name also seen inside a
longer one, or a record named with no precondition declared. A note never
refuses a save.

`save_autorun_script` does NOT take the steps array on its own - it takes
a LIST of scripts, one entry per case, so a whole PBI can be saved in one
call. Every field below is required; there are no defaults, including
`wait_for`'s `timeout_ms` - leave it out and the save is rejected, not
defaulted to something reasonable. `account` is the one field that is
optional - leave it out for a case that signs nobody in.

For the case above (id 501, say):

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
            { "kind": "click", "selector": "text=Objectives" },
            { "kind": "expect_visible", "selector": { "role": "heading", "name": "Objectives" } }
          ]
        }
      ]
    }
  ]
}

One case is a bundle of one - it still goes through `scripts` as a
one-entry list, not the array of steps by itself.

A case id must be a real, positive Azure DevOps work item id, cannot
repeat within the same call, and its `steps` cannot be empty - a script
with nothing to run does not earn a "Script ready" badge.

The Auto Test screen shows what you save at once: every save, repair,
mark and delete is read again there without a reload.

`get_autorun_script` with a case id answers that case's saved script,
whole, as one entry of `scripts` takes it. Read it before you repair a
script you have not just written.

`delete_autorun_script` with a case id deletes a case's script when the
case no longer needs one. It is kept aside on this machine for 30 days
and then purged, and it is refused while that case is being replayed or
run. Never delete a script to write it again: a change is a repair, with
`edits`.

