# Update run

Read this file on an update run. It adds to `SKILL.md`, and the sections it names are sections of `SKILL.md`.

## Steps

1. Do the input check.
2. List the UACs again and compare them with the UAC table in `test-analysis.md`. Note each UAC that is new, dropped or reworded. Repeat the label check from the draft run, with the same stop rule.
3. If a document changed and its version did not, ask its owner about it.
4. Go through each open question:

| What you find | Result |
|---|---|
| Answer given, and the document now says the same | Move the whole block to Closed, with the date and where the document says it |
| Answer given, document unchanged | Status becomes "Answered, document not updated" |
| Answer and document disagree | Raise a new question |
| No answer | Stays Open |

5. Change the diagram only where the documents changed. An answer that is not in a document changes nothing on the diagram. Keep every other node at its column and row in `journeys.json`, then draw and check again. When the design changed, rewrite the lines under the steps it affects.
6. Look for new questions in what changed and add them with the next numbers.
7. Update the document versions, the accepted deviations, the UAC table, the journey steps, the edge cases and the change history in `test-analysis.md`.
8. Report as in the draft run, plus the questions closed and added.

## Rules for an update run only

- New questions: add each one with the question block from `templates/questions-and-answers.md`.
- Edge cases: a derived edge case the requirement now states becomes stated and keeps its label. One the BA rejected is removed, and its label is not used again. A new edge case gets the next unused number. Add a new derived edge case to the journey's question while that question is open. If it is closed, raise a new question. Name the labels added and removed in the change history row.
- Requirement-only mode: when the run turns to this mode, take out the lines and citations that came from the solution documents. Leave the questions as they are.
- Module and Feature: keep the names of the last run. A name changes only when an argument or the user gives a new one. When the line from an earlier run also names an Area, write the line without it.
- Code and knowledge: `references/existing-behaviour.md` says which sources an update run may add or leave out, and what to check again.
