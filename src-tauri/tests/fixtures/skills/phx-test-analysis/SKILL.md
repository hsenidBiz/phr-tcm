---
name: phx-test-analysis
description: Use when asked for test analysis of a requirement, with or without its solution design, a user-journey flow diagram mapped to UACs, a question list for the BA or Solution Engineer, or a re-check after answers or new document versions come back.
argument-hint: "[draft|update] [--requirement <folder>] [--solution <folder>] [--code <folder>] [--knowledge [<source>]] [--module <name>] [--feature <name>] [--area <name>]"
---

# Test analysis: user journeys mapped to UACs

Read the requirement documents, and the solution documents when the run has them. Draw the end-to-end user journeys with every step tied to a UAC, and write the gaps and conflicts as questions for the BA and the Solution Engineer. Run it again when answers come back.

The requirement decides what is drawn. The solution design only helps you see the order of steps and where the flow branches.

## Folders and arguments

Run inside one feature folder:

```
requirement/      requirement documents. Read only. Never edit them.
  attachments/    the pictures and files those documents link. May be missing.
solution/         solution design documents. Read only. Never edit them.
  attachments/    the pictures and files those documents link. May be missing.
test-analysis/    everything this skill writes
  test-analysis.md           diagram, journey steps, edge cases, UAC list, document versions
  questions-and-answers.md   questions for the BA and the Solution Engineer, with their answers
  journeys.svg               the diagram
  journeys.json              the diagram's layout
```

Use these file names as they are, with no feature or user story name in them. `test-analysis/` is always inside the folder where the skill is run.

A run may start with the word `draft` or `update`, followed by up to seven arguments. If nothing follows the colon on the next line, none were given.

Arguments of this run: $ARGUMENTS

The first word chooses the run:

| First word | Run |
|---|---|
| `draft` | the draft run. When `test-analysis/` holds files from an earlier run, write every one of them again from the start. Carry nothing over from them. Start the questions again at Q1 and the edge cases at EC1. |
| `update` | the update run. When `test-analysis/` holds no file from an earlier run, stop and tell the user there is nothing to update. |
| neither | the update run when `test-analysis/test-analysis.md` exists, otherwise the draft run |

If `questions-and-answers.md` exists without `test-analysis.md`, the last run stopped at the label check. Do the draft run. Unless the run started with `draft`, keep the existing questions and continue their numbering.

Both runs start with the input check.

`--requirement` and `--solution` name other folders to read, as paths from the folder where the skill is run:

| Given | The run reads |
|---|---|
| `--requirement` and `--solution` | the two folders given |
| `--requirement` only | the requirement folder given, in requirement-only mode |
| `--solution` only | nothing. Stop and ask the user for the requirement folder. |
| neither | `requirement/` and `solution/`. When there is no `solution/` folder, `requirement/` in requirement-only mode. |

`--code` and `--knowledge` bring in what the product does today:

| Argument | What it names |
|---|---|
| `--code <folder>` | the product's source code, as an absolute path |
| `--knowledge [<source>]` | a knowledge source for the product, such as a connector or a context folder. The value is optional. |

When either is given, or `test-analysis.md` lists code or a knowledge source from an earlier run, read `references/existing-behaviour.md` before the input check and follow it through the run.

`--module <name>`, `--feature <name>` and `--area <name>` name the Module, the Feature and the Area the analysis belongs to. The Area is a part of the feature and is optional. Each name is taken from the argument, or else from the line at the top of `test-analysis.md` from the last run. They are written on that line, as they were given.

A run, folder, knowledge source or name the user gives in the request counts the same as its word or argument.

## Input check

Do this before anything else in every run. Show and confirm everything in the chat. Write no file during the check.

1. Read every document in the folders the run reads as a whole: every user story, every UAC and every section. Find the version each document states. A picture or file a document links from the `attachments` folder beside it is part of that document. Look at each picture and read each file at the place where the document links it. They are not documents of their own: they get no row in the table and need no version.
2. Look for deviations:

| Run | Deviation |
|---|---|
| Both | a folder the run reads is missing or empty |
| Both | a document states no version |
| Both | the Module or the Feature is given by no argument and no earlier run |
| Update run | a document listed in `test-analysis.md` is not among the documents of this run |
| Update run | no document listed in `test-analysis.md` has a different version now |

3. Say whether this is the draft run or the update run. On a draft run that replaces files from an earlier run, name those files and say that their questions and answers will be lost. Then show the user the documents of this run in a table: folder, file and version. On an update run, add the version recorded in `test-analysis.md` and mark each document that is new. When the run is in requirement-only mode, say so above the table and give the reason: no `--solution` argument, or no `solution/` folder. Above the table, give the Module, the Feature and the Area. Under the table, name each picture or file a document links that is missing or that you could not read.
4. With no deviation, ask the user for permission to run with these documents, and wait for the answer.
5. With a deviation, name each one under the table and stop. Ask the user to have a version added to each document that has none, to give the Module or the Feature when none is known, or to put right whatever else deviates. Ask for the Area in the same message, as optional. Do nothing else in the run.

Go on with a deviation only when the user tells you to. Then list each one in the opening section of `test-analysis.md` when you write the file at the end of the run.

In a run with code or knowledge, the check also covers them, as `references/existing-behaviour.md` says.

## Requirement-only mode

The run reads no solution document. The rest of the skill applies as written, except:

- A journey step has no UI, Negative case or Response line.
- Nothing cites a Solution section.
- Edge cases are derived from the UACs alone.
- Every question comes from the requirement and is for the BA. "For the Solution Engineer" says "No open questions."
- The opening section of `test-analysis.md` says the run read requirement documents only.

## Draft run

1. Do the input check.
2. List every UAC with its label and full wording, as written.
3. Check the labels. Every UAC needs a label, and no label may appear twice across the requirement documents. If the check fails, stop: write only `questions-and-answers.md`, with one question for the BA that names each missing or repeated label and where it appears. Draw nothing and do not write `test-analysis.md`.
4. Work out the journeys from the UACs, and each journey's edge cases (see Edge cases).
5. Collect the questions (see Questions).
6. Draw the diagram (see Diagram).
7. Write `test-analysis.md`, with the journey steps and edge cases (see Journey steps, Edge cases), and `questions-and-answers.md` from the files in `templates/` (see Templates).
8. Report the file paths, the documents and versions used, whether the run was in requirement-only mode, each deviation the user accepted, the number of UACs, journeys, steps and edge cases, the open questions per owner, and anything you could not check.

## Diagram

- Put all journeys on one chart, starting from one first point. Journeys that share steps branch at decisions and rejoin. A journey linked to no other gets its own lane from the first point.
- A step is one user action or one system response the user can see. Details of a step, such as field names or limits, go in its `note`.
- Draw only steps a UAC states. Each step shows its UAC labels as written.
- Behaviour found only in the solution design is not drawn.
- When no UAC states a step, do not draw it. Raise a question.
- If a decision has a branch whose outcome no UAC states, end that branch at a question end (`kind: question`) with the question number.
- In a run with code or knowledge, a step the product has today may be drawn as an existing step (see `references/existing-behaviour.md`). Nothing else on the chart may lack a UAC.
- When a question is about a drawn step, put its number on that step (`q`).
- Above about 40 steps, draw one chart per stage in the order the user meets them: `journeys-1`, `journeys-2`.
- Give each shape one short line of text. A user action is `human` and a system response is `system`.
- Write a decision as a question and label every branch. Every branch rejoins the flow or ends at an outcome.

Write the layout in `test-analysis/journeys.json` and draw it:

```
python "<this skill's folder>/scripts/flowkit.py" test-analysis/journeys.json test-analysis/journeys.svg
```

`scripts/example.json` shows the layout format. Fix every error and warning the script prints.

Then look at the picture yourself. Render `journeys.svg` to a PNG outside `test-analysis/` with a browser on the machine (Edge or Chrome, `--headless --screenshot`, with a new `--user-data-dir` each time) and open the PNG. Look for text that overflows its shape, shapes that overlap, and lines that cross. Fix the layout and draw again. If no browser can render it, say in the report that the picture was not checked.

## Journey steps

Under the diagram in `test-analysis.md`, write each journey as a numbered list.

- Each numbered step is a step on the diagram, in the same order, with its UAC labels.
- Under a step, add the lines the solution design supports, in this order:

| Line | What it says |
|---|---|
| UI | what the user does or sees |
| Negative case | what the system rejects, validations included, and the error text shown. One line per case |
| Response | what comes back after the action: a redirect, a file download or a message |

- Take every name from the design and give its section on every line, written as `Solution 3.4`.
- Leave out method, class and function names, how the code works, and where a check runs.
- Leave a line out when the design says nothing about it.
- Leave Response out when the next UI line says the same thing.
- When a line shows something the user would see that no UAC covers, add its question number.

## Edge cases

Under each journey's steps in `test-analysis.md`, list the journey's edge cases in a table with four columns: its label, the edge case, its UACs, and Derived or Stated.

- Label: `EC1`, `EC2`, `EC3`, in one run of numbers across all journeys, in journey order on the draft run. Other files refer to an edge case by its label. Never renumber a label or use it again.
- Stated: a UAC states it. The UACs column gives that UAC.
- Derived: no UAC states it. The UACs column gives the UACs of the steps it affects. If the design describes it, end the edge case with the section, written as `(Solution 3.4)`.
- Under the table, name the question that covers the derived edge cases.

To derive edge cases, check each step for:

- invalid input
- an empty list or no data
- cancel or going back
- a failed save
- coming back to the step later

Derive one only when a UAC or a design section mentions the thing it applies to: a validation rule, a list, a confirmation, a save or a file.

- A derived edge case is not drawn on the diagram.
- For each journey that has derived edge cases, raise one question for the BA that lists them and asks the BA to confirm them. One question covers the whole journey, and an edge case in it gets no other question.

## Questions

Raise a question when:

- the requirement and the design say different things
- a UAC has nothing in the design behind it
- the design describes something the user would see or do that no UAC covers
- a decision has a branch whose outcome no UAC states
- a UAC is unclear, or two UACs contradict each other

Derived edge cases get one question per journey (see Edge cases).

Ask the BA about what the product should do, including every conflict between the requirement and the design. Ask the Solution Engineer when the design is missing or unclear on something the requirement states.

Each question asks one thing and names the UAC label or the design section it comes from, written as `Solution 3.4`. Numbers run Q1, Q2, Q3 across both owners. Never renumber or delete a question.

The Summary table at the top of `questions-and-answers.md` lists every question, open and closed. Update its row whenever a question is added or its status changes.

## Update run

Read `references/update-run.md` before the input check and follow its steps. The sections of this file still apply.

## Templates

In a template, every line that starts with `>` is guidance for the section below it, and `{braces}` mark a value to fill in.

- Follow the guidance, then leave it out. The file you write has no line starting with `>`.
- Replace every `{placeholder}`. None is left in the file you write.
- Keep the headings and their order.

## Wording

Write `test-analysis.md` and `questions-and-answers.md` for a reader who has not seen the diagram.

- Start with the fact. One point per sentence, in short sentences.
- Use the documents' own names and words. Give the UAC label each time.
- Write every solution design section as `Solution {section id}`, for example `Solution 3.4` or `Solution 7.1`. A section number never appears without the word Solution in front. When the run reads more than one solution document, add the file name: `Solution 3.4, Approval-flow.md`.
- A question is the question, what the requirement says, and what the design says. Add nothing else. An edge-case question lists the journey's derived edge cases instead.
- Use plain verbs: is, has, says, shows.
- State each point once. Leave out openers, closing summaries and sentences that repeat the heading.
- Say what is true. Do not set it against something nobody claimed ("not X but Y").
- Use commas and full stops where a dash would go.
- Keep to the headings and fields in the templates, with no bold text in sentences.

Read both files once more before saving and rewrite any sentence that breaks these rules.

The drawing script needs Python. If Python is not available, stop and report it.
