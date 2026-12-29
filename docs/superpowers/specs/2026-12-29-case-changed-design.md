# "Case changed" check for Auto Test scripts: design

Status: approved by the owner on 2026-12-29. Changed the same day on the owner's suggestion: a script stores hashes of its case, not the case text.

## Intent

An Auto Test script is written from a test case. When someone later edits that case in Azure DevOps, nothing in TCM says so: the script keeps checking the old wording and can keep passing. A person reading "Passed" cannot tell.

TCM should notice, say which steps changed, and let the person or the assistant deal with it.

## What the person sees

In the case list, a scripted case whose test case changed gets a badge beside its title:

    #141706  Verify the draft is saved            [Case changed]   Passed

The open card shows what changed, old text above new:

    The test case changed after this script was written
      Step 2  expected    was  "Saved" is shown
                          now  "Saved successfully" is shown
      Step 5  added       Open the audit log
      Prerequisites       changed
      [ Script still fits ]

- **Script still fits** is for an edit that needs no script change, such as a typo. It takes the case as it reads now as the new starting point, and the badge goes.
- A **Case changed** filter sits beside the existing Suspected defect filter, shown only when at least one case has the badge.
- In a run's review and in Past runs, a case that ran while changed carries the same badge, so a pass is read with that in mind.

## What counts as a change

| Counts | Does not count |
|---|---|
| A step's action or expected result | Title, tags, priority, state, area, assignee |
| A step added, removed or moved | Formatting only (bold, line breaks, extra spaces) |
| A shared step swapped for another | A file attached to a step |
| The prerequisites | |

Letter case and punctuation count: a case may be edited only to correct those, and a check may depend on them.

**Known limit:** TCM reads a shared step as a reference, without its words. An edit inside a shared step is not noticed.

## How it works

**What is stored.** Each script keeps one short hash per step of the case it was written for, one hash of the prerequisites, the time, and the version of the hashing rules. No case text is stored. It is a new optional field in the script's own file, so an older script still reads. The assistant's script read leaves it out; a save ignores one sent in. Hashes made by other rules count as unknown and are made again, so a later change to the rules never flags every script.

**The old wording.** The hashes alone say which steps changed, were added, removed or moved. When the person opens the card or the editor, or the assistant asks about a case, TCM reads the case from Azure DevOps as it was at the stored time and shows the old words. They are shown only when they match the stored hash. Offline, the list still shows which steps changed, without the old words.

**When it is compared.** When Auto Test loads the case list, TCM compares it with the text just read from Azure DevOps. This needs no extra request. Rust does the comparison (`CaseText` already reduces a case to plain text), so the screen and the assistant always agree.

**Scripts that already exist.** They have no stored text, but every save has stamped its time. For those, TCM asks Azure DevOps once for the case as it read at that time (`asOf`, a read), then stores its hashes. A script with no save time, or a case that cannot be read as of then, gets no badge and no guess. It starts being tracked at its next save.

**When a run starts.** TCM reads the run's cases once and marks any that changed. If the read fails, the run goes on without marks.

**A changed case still runs.** Blocking would stop whole suites over a typo. The badge is a warning and never changes a verdict or what is sent to Azure DevOps.

## What clears the badge

| Action | Effect |
|---|---|
| The person presses Script still fits | Cleared |
| The person saves in the Script editor | Cleared. The editor shows the same list of changes above the script, and the hashes stored are of what it showed |
| The assistant writes a new or whole script | Cleared; it was written from the current case |
| The assistant repairs some steps | Cleared only when the repair declares every changed step. Otherwise it stays, and the answer names the steps left |
| A changed prerequisite, after an assistant's repair | Stays until the person presses Script still fits, unless the repair changed the script's preconditions |
| Import, or copy to another environment | The stored hashes travel with the script, so an old script is still flagged after the move |

The assistant has no tool to say "still fits". Otherwise it could clear a warning without doing the work.

## What the assistant is told

- `get_autorun_script`, `get_autorun_failures` and `get_test_cases` say when a scripted case changed, with the steps and their old and new text.
- The healer's guide gains one rule: when the failing step is one that changed, update the script to the new case; this is not a suspected application defect.
- The auditor's guide lists changed cases first.

## Existing behaviour it must fit

- **Reported mismatches.** When a person rules that a case will be rewritten, TCM already watches that case for an edit. That stays as it is. The card may show both, and the save that closes the mismatch follows the table above for the badge.
- **Export to Playwright** has its own "Out of date" mark for exported files. It is unchanged.
- The stored hashes are left out of the comparisons that ask "is this the same script" (overlapping saves, folder import, replay), so filling it in never looks like an edit.
- Test case text is never written to the log.

## Approaches

1. **Store a hash per step (chosen).** Small files and no second copy of the case. Shows which steps changed without a connection, and the old words with one. Cost: one read when a changed case is opened.
2. **Store one hash for the whole case.** Smallest, but it can only say "something changed", and a repair of one step could not clear just that step.
3. **Store the whole case text.** Shows the old words offline too, but every script file carries a copy of its case.
4. **Store nothing and ask Azure DevOps for the old version every time.** No file growth, but one extra request per script on every load. Used once per script, for those that already exist.
5. **Compare the work item's changed date with the save time.** Simplest, but any edit to a tag or state would raise it, and people would learn to ignore it.

## Not included

- Updating scripts automatically.
- Noticing edits inside shared steps.
- A bell notice. The badge and filter are enough to start with.

## Tests that must exist

- Each row of the "what counts" table, both columns.
- A step inserted at the top reports one added step, not every step changed.
- Each row of the "what clears" table.
- An existing script: the older text is asked for once; a failed read gives no badge and is tried again on the next load.
- A script file from before this change reads and saves unchanged in every other field.
- A run whose case read fails still runs.

By hand on a real project: edit a scripted case in Azure DevOps, refresh Auto Test, and see the right steps listed; the same for a script saved before this release.

## Left to the builder

Internal names, the module split, the step-matching method, and wording not fixed above.
