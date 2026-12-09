# Update run

Read this file on an update run. It adds to `SKILL.md`, and the sections it names are sections of `SKILL.md`.

## Steps

1. Do the input check, with `documents` in `test-cases.json` as the record of the last run.
2. Apply what came in:

| What came in | What to do |
|---|---|
| ADO IDs | Put each one in its test case's `ado`. Change nothing else. |
| A UAC is new, dropped or reworded | Apply the techniques again to the test scenarios that UAC covers, and update their `design`. |
| A solution design section changed | Rewrite the steps of the test cases whose `refs` name that section. |
| The code has a different commit, or the knowledge source has new or changed pages | Check the steps and pre-conditions whose `refs` name the code or the knowledge source, and rewrite those that no longer hold. |
| The code or the knowledge source is used for the first time | Look up the feature in it (see Sources). Check every step and pre-condition against it, rewrite those that differ, and add it to their `refs`. |
| The code or the knowledge source of the last run was not given | Keep the steps, pre-conditions and `refs` that cite it as they are. They are not checked in this run. |
| An existing step was added to or removed from a journey | Add it to or remove it from the steps of the test cases that pass through it. |
| An edge case was added, became stated or was rejected | Find its test cases by the label in `refs`. Add, keep or remove its test case. |
| A question was closed | Remove it from the note. Change the expected result when the requirement changed. |
| A test case was added, or its steps were rewritten | Give it its priority and tags, or check the ones it has (see Priority and tags). |
| A test case has no priority, or the file has no `feature_slug` | Give each such test case its priority and tags. Propose the feature slug in the input check. |
| The user asks for a change | Make that change in the data file. |

3. Keep every other test case as it is: its id, its place on the map, its wording, its priority and its tags.
4. Give a new test case the next unused number and put it in its test scenario. Do not renumber.
5. Remove a test case by deleting it from the data file. Do not use its id again.
6. Update the versions and the date in `subtitle`, `sources` and `documents`. Add a row for a source used for the first time. Keep the row of a source this run was not given, and write "not used in this run" after its version. Replace `deviations` with the ones the user accepted in this run, or remove it when there is none.
7. Add one row to `changes` with the date and what changed, naming the test case ids. The draft run writes no `changes`.
8. Draw the map, write both pages and look at the picture, as in the draft run.
9. Report as in the draft run, plus the test cases added, changed and removed. For each changed or removed test case that has an ADO ID, give the ID, so the same change is made in Azure DevOps.

## Rules for an update run only

- An update run never changes the code folder or the knowledge source of the last run. It may leave one out or add one the last run did not use. The input check shows both cases, and the user's permission confirms them.
- When the update run only adds ADO IDs or makes a change the user asked for, it needs neither code nor a knowledge source.
- An update run keeps the feature slug of the last run. It changes only when the user asks.
- When the run turns to requirement-only mode, take the Solution sections out of `refs` and check each label, message and limit against the code and the knowledge source.
- When the run has a solution document for the first time, check each label, message and limit against it and add the Solution sections to `refs`.
