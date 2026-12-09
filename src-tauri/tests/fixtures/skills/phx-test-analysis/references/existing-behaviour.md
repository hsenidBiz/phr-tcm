# Existing behaviour: `--code` and `--knowledge`

Read this file when the run has `--code` or `--knowledge`, or when `test-analysis.md` lists code or a knowledge source from an earlier run. It adds to `SKILL.md`. Everything in `SKILL.md` still applies, in requirement-only mode too.

## What code and knowledge are for

Code and knowledge show what the product does today. They support the journeys. The requirement still decides what is drawn.

| Use | What it means |
|---|---|
| Order and entry points | how the user reaches a screen that exists today, and where the flow branches |
| Existing behaviour line | a line under a journey step that says what the product does today at that step |
| Existing step | a step the journey needs that the product has today and no UAC states |
| Questions | where the requirement or the solution design differs from the product today |

When sources disagree, they count in this order: requirement, solution design, code, knowledge. A knowledge source may hold an older copy of a requirement or design document. The file in the folder counts, and the older copy should be ignored if present.

## `--code`

The value is the absolute path to the product's source code. Read only. Never edit, build or run anything in it.

- The version of the code is its branch and commit. Find them with `git -C "<code folder>" rev-parse --abbrev-ref HEAD` and `git -C "<code folder>" rev-parse --short HEAD`. Say so when the folder has changes that are not committed.
- Read only the code behind the screens and rules the UACs name. Do not read the whole codebase.
- If part of the code already does what the requirement asks for, do not use that part as existing behaviour. Name it in the report.

## `--knowledge`

The argument tells the run to use a knowledge source for the product. Its value is optional. Look for a knowledge source only when `--knowledge` is given or the user names one.

1. Look at what the environment has: connectors in the session that search or read product documentation, and folders in the workspace that hold product notes.
2. With a value, look for the connector or folder whose name or path matches it. Without a value, look for any connector of that kind and for folders such as `context/`, `knowledge/` or `docs/`.
3. Read nothing from a source before the user confirms it.

| What you find | What to do |
|---|---|
| One source | Show it in the input check. The user's permission confirms it. |
| Several sources | List them and ask the user to choose. |
| No source | The input check stops and asks the user to name one, with or without code. |
| The user declines the source | Go on without knowledge. |
| The user names a source | Use that one. It needs no further confirmation. |

Never use a knowledge source the user has not confirmed or named.

## Input check

The input check in `SKILL.md` also covers code and knowledge.

- Add one row to the table for the code: its folder, branch and commit.
- Add one row for the knowledge source: its name, and whether it is a connector or a folder. The version says "Not versioned".
- The same permission covers the documents, the code and the knowledge source. Read the code and the knowledge source only after the user gives it.

More deviations:

| Run | Deviation |
|---|---|
| Both | the code folder is missing, or is not under version control |
| Both | `--knowledge` was given and no knowledge source could be found |
| Update run | the code folder or the knowledge source is not the one recorded in `test-analysis.md`. A new commit of the same code folder is no deviation. |

The last deviation cannot be accepted. An update run never changes the code folder or the knowledge source of the last run. Ask the user to give the one the last run used, to leave it out, or to start a draft run.

## Update run

An update run may leave out a source the last run used, or add one the last run did not use. Neither is a deviation. Show both in the table of the input check. The user's permission confirms them.

| What the input check finds | In the table | What to do in the run |
|---|---|---|
| The code has a different commit | marked as new, with the recorded commit | Check every existing step and every Existing behaviour line against the code again. |
| The code or the knowledge source is used for the first time | marked as new | Go through every journey step with it, as the draft run does. Add its row to the document table. |
| The code or the knowledge source of the last run was not given | a row marked "not used in this run" | Keep the existing steps, the Existing behaviour lines and the citations that came from it as they are. They are not checked in this run. Keep its row in the document table and write "not used in this run" after its version. |

A different commit counts as a different version, and so does a source used for the first time. A knowledge source has no version, so it never counts as new after that.

## Existing steps

A journey may need a step that the product has today and no UAC states, such as opening a page that was already there. Draw it as an existing step when all of these are true:

- The code or the confirmed knowledge source shows the step in the product today.
- It is a user action or a system response.
- It leads to a step a UAC states. A journey never ends on an existing step, a decision is never an existing step, and no journey is made of existing steps alone.
- The reader cannot get from one UAC step to the next without it.

Draw as few as the journey needs. In a run without code or knowledge the rule in `SKILL.md` stands: a step no UAC states is not drawn, and a question is raised.

In `journeys.json`, an existing step has `existing` in place of `uac`. Its value is the source, written as under "Citing sources". The script draws the step with a dashed outline and an "Existing" tag.

- In the journey steps, an existing step is numbered like any other step and ends with `(Existing, {source})` in place of the UAC labels.
- An existing step alone needs no question. When a UAC or the design contradicts it, raise a question and put the number on the step.
- Derive no edge case from an existing step.
- On an update run, an existing step that a UAC now states becomes a normal step with its UAC label.

## Existing behaviour line

Under a journey step, after the UI, Negative case and Response lines, add:

```
- Existing behaviour: {what the product does today at this step} ({source})
```

- Write only what the user would see. Leave out method, class and function names.
- Add the line when it tells the tester something the other lines do not, such as a validation or a default the product has today. Leave it out when it repeats them.
- When the line differs from the UAC or the design, add the question number.
- A derived edge case that code or knowledge describes ends with the source, as it does for a Solution section. Derive none from code or knowledge alone.

## Citing sources

| Source | Written as | Example |
|---|---|---|
| Code | `Code {file path from the code folder}` | `(Code Leave/Views/Apply.cshtml)` |
| Knowledge | `Knowledge {page or document title}` | `(Knowledge Leave application overview)` |

When code and knowledge differ, write what the code shows and cite the code. Then add a sentence that names the knowledge page and says it differs.

## Questions

Besides the list in `SKILL.md`, raise a question when:

- a UAC or a design section describes the product today differently from what code or knowledge shows
- a UAC needs a screen, field or status that the product does not have today and the requirement does not add
- a UAC changes a step and does not say what happens to behaviour the product has there today

Ask the BA about what the product should do. Ask the Solution Engineer when the design describes the product today wrongly. In the question's source table, add a row for the code or knowledge source with what the product does today.

## What the output records

- The document table in `test-analysis.md` has a Code row and a Knowledge row, as shown in the template.
- The change history gives the commit beside the documents of each run.
- The report adds the branch and commit, the knowledge source or that the run went on without one, the number of existing steps, and any code that already does what the requirement asks for.
