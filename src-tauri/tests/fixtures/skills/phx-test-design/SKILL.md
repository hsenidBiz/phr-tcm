---
name: phx-test-design
description: Use when asked for test design from a requirement and its test analysis, a mind map of test cases, test design techniques applied to UACs, test cases with pre-conditions and steps, or an update after ADO IDs, answers or new document versions come in.
argument-hint: "[draft|update] [--requirement <folder>] [--solution <folder>] [--code <folder>] [--knowledge [<source>]] [--module <name>] [--feature <name>]"
---

# Test design: mind map and test cases

Apply the test design techniques to the requirement, draw the test cases on a mind map, and write each test case with its pre-conditions, steps and expected results. Run it again when ADO IDs, answers or new document versions come in.

Every test case is kept in one data file, `test-cases.json`. A script draws the map and writes both pages from it, so the map and the pages always agree. Change the data file and draw again. Never edit the map or the pages by hand.

## Folders and arguments

Run inside one feature folder:

```
requirement/      requirement documents. Read only. Never edit them.
  attachments/    the pictures and files those documents link. May be missing.
solution/         solution design documents. Read only. Never edit them.
  attachments/    the pictures and files those documents link. May be missing.
test-analysis/    from the test analysis. Read only here.
  test-analysis.md
  questions-and-answers.md
test-design/      everything this skill writes
  test-cases.json            every test case. The one file you edit.
  test-cases.svg             the mind map
  test-design.md             the mind map and the techniques table
  test-cases.md              every test case in full
```

Use these file names as they are, with no feature or user story name in them. `test-analysis/` and `test-design/` are always inside the folder where the skill is run.

A run may start with the word `draft` or `update`, followed by up to seven arguments. If nothing follows the colon on the next line, none were given.

Arguments of this run: $ARGUMENTS

The first word chooses the run:

| First word | Run |
|---|---|
| `draft` | the draft run. When `test-design/` holds files from an earlier run, write every one of them again from the start. Carry nothing over from them: the test case numbers start again at TC01 and no ADO ID is kept. |
| `update` | the update run. When there is no `test-design/test-cases.json`, stop and tell the user there is nothing to update. |
| neither | the update run when `test-design/test-cases.json` exists, otherwise the draft run |

Both runs start with the input check.

`--requirement` and `--solution` name other folders to read, as paths from the folder where the skill is run:

| Given | The run reads |
|---|---|
| `--requirement` and `--solution` | the two folders given |
| `--requirement` only | the requirement folder given, in requirement-only mode |
| `--solution` only | nothing. Stop and ask the user for the requirement folder. |
| neither | `requirement/` and `solution/`. When there is no `solution/` folder, `requirement/` in requirement-only mode. |

`--code` and `--knowledge` name where the run looks up what the product does today (see Sources):

| Given | The run uses |
|---|---|
| `--code <folder>` and `--knowledge [<source>]` | the code first, then the knowledge source for what the code does not show |
| `--code <folder>` only | the code. The folder is an absolute path. The run does not look for a knowledge source. |
| `--knowledge [<source>]` only | the knowledge source, such as a connector or a context folder. The value is optional. |
| neither | nothing. The input check stops and asks the user for one. |

`--module <name>` and `--feature <name>` name the Module and the Feature the test cases belong to. Each name is taken from the first of these that gives it:

1. the argument
2. `test-cases.json` of the last run, on an update run
3. the line at the top of `test-analysis.md`

The names go at the top of `test-design.md`, and the tags of every test case are made from them (see Priority and tags).

A run, folder, knowledge source or name the user gives in the request counts the same as its word or argument.

## Input check

Do this before anything else in every run. Show and confirm everything in the chat. Write no file during the check.

1. Read every document in the folders the run reads as a whole: every user story, every UAC and every section. Find the version each document states. A picture or file a document links from the `attachments` folder beside it is part of that document. Look at each picture and read each file at the place where the document links it. They are not inputs of their own: they get no row in the table and need no version. Then read `test-analysis.md` and `questions-and-answers.md`.
2. When `--code` is given, find the branch and commit of the code. When `--knowledge` is given or the user names a source, find the knowledge source (see Sources). Read nothing from either yet.
3. Look for deviations:

| Run | Deviation |
|---|---|
| Both | a folder the run reads is missing or empty |
| Both | a document states no version |
| Both | the run has neither code nor a knowledge source. This is no deviation on an update run that only adds ADO IDs or makes a change the user asked for. |
| Both | `--knowledge` was given and no knowledge source could be found, with or without code |
| Both | the code folder is missing, or is not under version control |
| Both | `test-analysis/test-analysis.md` is missing |
| Both | the Module or the Feature is given by no argument, no earlier run and no line in `test-analysis.md` |
| Both | a document is not listed in `test-analysis.md`, or its version differs from the one recorded there. The same goes for the commit of the code, when `test-analysis.md` records one. The test analysis is behind. |
| Update run | a document listed in `test-cases.json` is not among the inputs of this run |
| Update run | the code folder or the knowledge source is not the one recorded in `test-cases.json`. A new commit of the same code folder is no deviation. |
| Update run | nothing is new: every document and the code have the version recorded in `test-cases.json`, and `test-analysis.md` has had no run since. This is no deviation when the run only adds ADO IDs or makes a change the user asked for. |

4. Say whether this is the draft run or the update run. On a draft run that replaces files from an earlier run, name those files and say that their test case numbers and ADO IDs will be lost.
5. Show the user the inputs of this run in a table: source, file and version. Give `test-analysis.md` with the date of its last run, the code with its branch and commit, and the knowledge source by name. On an update run, add the version recorded in `test-cases.json` and mark each input that is new, the code or the knowledge source included when the last run did not use it. Add a row for the code or the knowledge source the last run used and this run was not given, marked as not used in this run. These two cases are no deviation. When the run is in requirement-only mode, say so above the table and give the reason: no `--solution` argument, or no `solution/` folder. Under the table, give the Module and the Feature as they were given, and beside each the tag of every test case made from it (see Priority and tags): the tag you propose on a draft run, the one recorded in `test-cases.json` on an update run. Then name each picture or file a document links that is missing or that you could not read.
6. With no deviation, ask the user for permission to run with these inputs, and wait for the answer. The permission also confirms the knowledge source, each new input, the proposed tags, and going on without a source the last run used. The Module and the Feature are not put up for confirmation, since the user gave them. A tag the user names instead of a proposed one is used as given.
7. With a deviation, name each one under the table and stop. Ask the user to have a version added to each document that has none, to have the test analysis run again when it is behind, to give the code folder or name a knowledge source when the run has neither or no knowledge source was found, to give the Module or the Feature when none is known, or to put right whatever else deviates. When the run has neither, name the code and the knowledge source that `test-cases.json` or `test-analysis.md` records, if any. Do nothing else in the run.

Go on with a deviation only when the user tells you to. Then put each one in `deviations` when you write `test-cases.json` at the end. The script lists them in the opening section of `test-design.md`.

One deviation cannot be accepted. An update run never changes the code folder or the knowledge source of the last run. Ask the user to give the one the last run used, to leave it out, or to start a draft run.

Two deviations change how the run works when the user accepts them:

| Accepted deviation | How the run works |
|---|---|
| no `test-analysis.md` | List the UACs yourself, check that every UAC has a label and no label appears twice, and leave out the technique "Edge cases from the test analysis". |
| neither code nor a knowledge source | Take the entry point from the solution design. Say in the report that entry points, access and built behaviour were not checked. |

## Requirement-only mode

The run reads no solution document. The rest of the skill applies as written, except:

- Nothing cites a Solution section, and `sources` has no Solution row.
- Labels, messages and limits come from the code and the knowledge source.

## Draft run

1. Do the input check. Note the journeys, the existing steps, the edge cases under each journey with their labels, and the open questions.
2. Put every UAC label in `uacs`, as written.
3. Lay out the functional layers and the test scenarios (see Mind map).
4. Apply the techniques to each test scenario (see Techniques). Give each test case its id, kind, title (see Test case format), technique, UACs and priority (see Priority and tags), and each test scenario its `design`.
5. Draw the map alone and fix what the script reports (see Mind map).
6. Look up the feature in the code and the knowledge source (see Sources).
7. Write each test case: test scenario, steps, pre-conditions, sources and note (see Test case format, Pre-conditions, Notes). Then give it its tags, or the note that says why it cannot be automated (see Priority and tags). Fill `module`, `feature`, `feature_slug`, `common_preconditions` and `sources`. Fill `documents` with every input shown in the input check and its version, the code and the knowledge source included.
8. Draw the map and write both pages. Look at the picture (see Mind map).
9. Report the file paths, the documents and versions used, the code's branch and commit, the knowledge source, whether the run was in requirement-only mode, each deviation the user accepted, the Module and the Feature with their tags, the number of test cases by kind, by technique, by priority and by tag, each test case that is not to be automated with its reason, each UAC and each edge case with no test case, the number of conflicts, and anything you could not check.

## Techniques

For each test scenario, pick the technique by what is under test:

| What is under test | Technique |
|---|---|
| an input with many possible values | Equivalence partitioning |
| an input whose groups are ranges with limits: a length, a size, a date, a count | Equivalence partitioning for the groups, then Boundary value analysis for the limits |
| something whose answer to an action depends on the state it is in | State transition |
| three or more settings that combine freely, with too many combinations to test each one | Pairwise testing |
| a result that rules set for each combination of conditions | Decision table |
| a UAC that lists what a screen shows | Requirement check |
| an edge case listed under a journey in `test-analysis.md` | Edge cases from the test analysis |


### Equivalence partitioning

1. Name the input and the rule on it.
2. Split every value the input can take into groups the system handles in the same way. List the valid groups and the invalid groups. An empty value is a group of its own.
3. Put two values in one group only when the system handles them alike.
4. Take one value from the middle of each group, away from its limits. Write one test case for each group.
5. When the input has only a few possible values, test each value.

### Boundary value analysis

1. Start from the groups equivalence partitioning gave. Each point where one group ends and the next begins is a limit.
2. For each limit take three values: the limit itself, one step below it and one step above it. A step is the smallest change the input allows: one character, one day, one byte, 0.01.
3. Write one test case for the values the system accepts and one for the values it refuses. Each value is a step of its own in the test case.

### State transition

1. List the states the thing under test can be in, and give each a short name.
2. List the actions that can happen in each state.
3. Put them in a table: the state now, the action, the state after, and what is shown.
4. Write one test case for each row a UAC or the solution design states. Add a row where an action must leave the state as it is only when a source mentions it.

### Pairwise testing

1. List the parameters and the values of each.
2. When all combinations come to ten or fewer, write one test case for each and use Decision table as the technique.
3. Otherwise list the combinations with the script. Every value of each parameter appears with every value of each other parameter at least once:

```
python "<this skill's folder>/scripts/pairwise.py" "Size=Small,Medium,Large" "Delivery=Now,Scheduled,Pick-up" "City=A,B,C"
```

4. Write one test case for each row. Take its expected result from the UAC or the solution design.
5. If the screen cannot produce a row, replace it with rows the screen can produce that hold the same pairs.

### Decision table, Requirement check and Edge cases from the test analysis

| Technique | How to apply it |
|---|---|
| Decision table | List the conditions and the values of each. Write every combination with its result from the UAC or the solution design. Write one test case for each combination that has its own result. |
| Requirement check | Write one test case for each area of the screen, checking every item the UAC lists. |
| Edge cases from the test analysis | Write one test case for each edge case, stated or derived, that no other technique already gave. Name the labels in `how`. |

A test case that covers an edge case, from this or any other technique, has the label in `refs`, written as `Edge case EC7`.

### What goes on the design page

List in `techniques` only those that gave a test case, in the order of the table below. Copy the explanation into `gives` as written. It is for a reader who is new to testing.

| Technique | Explanation for `gives` |
|---|---|
| Equivalence partitioning | Inputs that the system handles in the same way are put into one group. There are groups of valid inputs and groups of invalid inputs. If one value from a group works, the rest of that group is expected to work too. So one value from each group is tested, and the number of test cases stays small. |
| Boundary value analysis | Mistakes are most common at the edge of a range, because a limit is easily built one step too low or too high. So the values right at each limit are tested: the limit itself, one step below it and one step above it. A step is the smallest change the input allows. |
| State transition | Some things on a screen can be in different states, and the same action can give a different result depending on the state. The states are listed with the actions that move from one state to another, and each move is tested. |
| Pairwise testing | When several settings can be combined, testing every combination takes too many test cases. A smaller set is chosen in which every value of one setting is tested together with every value of each other setting at least once. |
| Decision table | When a result depends on several conditions together, the conditions are written in a table with every combination and its result. Each combination that has its own result is tested. |
| Requirement check | Some UACs list what a screen must show. Each listed item is looked for on the screen. |
| Edge cases from the test analysis | The test analysis lists the unusual situations of each journey, such as an empty list, a cancelled action or a failed save. Each one is tested. |

On each test scenario, add one `design` entry for each technique its test cases use:

| Field | What it says | Example |
|---|---|---|
| `how` | what the technique found in this test scenario and the test cases that came from it: the groups, the limit and its three values, the states and moves, the parameters and the number of rows, or the conditions | "The limit is 200 characters (Solution 3.5). 199 and 200 characters are accepted in one test case. 201 characters is refused in the other." |
| `why` | what about this test scenario makes the technique the best fit. When another technique was close, say why it was not used. | "The name has a length limit, and a wrong comparison at the limit is the likeliest mistake. A value from the middle of each group would not show it." |

Keep each to two or three short sentences. Technique names are not drawn on the map. The script lists them under it in one table, with the explanation, and with `how` and `why` beside each test scenario.

### Balance and kind

Keep the number of test cases in balance:

- Every UAC has at least one test case.
- Write one test case per group, per side of a limit, per move, per pairwise row or per result. Two test cases never differ only by a value from the same group.
- Values that take the same steps and get the same result share a test case, for example "DOC and DOCX accepted".
- The three values at a limit go into two test cases, never three.
- A group that boundary value analysis already tests from the inside gets no extra test case for a value from its middle.
- A test scenario mostly has one to five test cases. With more, check for repeats or split the scenario. A pairwise set may have more.

Each test case has one technique, the one it came from, and one kind:

| Kind | The test case shows |
|---|---|
| positive | the system accepts the input or shows what the UAC states |
| negative | the system refuses the input or shows an error |
| edge | a limit, or an unusual path the system still has to handle |

## Priority and tags

Read `references/priority-and-tags.md` before you give a test case its priority or its tags. It holds the rule for each one.

| What | Values | Written in |
|---|---|---|
| Priority | 1, 2 or 3, by the risk of the behaviour under test | `priority` of the test case |
| Tags of a test case | `functional`, `smoke`, `regression`, `To Be Automated`, each only when it applies | `tags` of the test case |
| RTM tags | one for each UAC of the test case, such as `RTM/UAC 1.2` | nowhere. The script makes them from the UACs on the map. |
| Tags of every test case | the Module and the Feature slug | `module` and `feature_slug`, at the top of `test-cases.json` |

A test case with no `To Be Automated` tag has a note that says why (see Notes).

## Mind map

The map reads from left to right: the root, the functional layers, the test scenarios, then the test cases.

| Node | What it is | Length |
|---|---|---|
| Root | the feature or user story, in two or three words | about 17 characters |
| Functional layer | one area the user works in: a section of the screen or a stage of a journey | about 21 characters |
| Test scenario | one thing under test in that layer: a field, a rule, a list or a control | about 24 characters |
| Test case | its title from the word "Verify" (see Test case format), for example "Verify a name of 201 characters is rejected" | about 60 characters |

- Put layers and scenarios in the order the user meets them. In a scenario, put the positive test cases first.
- The script puts the name of the functional layer into the title of every test case under it (see Test case format). Give each layer a name that tells its test cases apart in a list of titles.
- Put a UAC label on the branch nearest the root where it holds for every test case after it. A label further out adds to the earlier ones. Do not repeat a label an earlier branch already has.
- Every test case has at least one UAC on the branches that lead to it.
- Number the test cases TC01, TC02, TC03 in the order of the map. An id is never changed or used again.
- The script writes each test case's priority in its box, as P1, P2 or P3, and its tags to the right of the box, one after the other. The RTM tags and the tags of every test case are not drawn.
- Leave `ado` out until the user gives the test case's ID in Azure DevOps.

Draw the map alone while the test cases have no steps and no tags yet:

```
python "<this skill's folder>/scripts/mindkit.py" test-design/test-cases.json test-design/test-cases.svg
```

Draw the map and write both pages once every test case has its steps:

```
python "<this skill's folder>/scripts/mindkit.py" test-design/test-cases.json test-design/test-cases.svg test-design/test-design.md test-design/test-cases.md
```

`scripts/example.json` shows the data format. Fix every error and warning the script prints. Two warnings may stay, each named in the report with its reason:

- A UAC has no test case, when the UAC cannot be tested on the screen.
- A test case has more than seven pre-conditions of its own, when each one passes the check in Pre-conditions.

Then look at the picture yourself. Render `test-cases.svg` to a PNG outside `test-design/` with a browser on the machine (Edge or Chrome, `--headless --screenshot`, `--window-size` set to the width and height the script printed, and a new `--user-data-dir` each time) and open the PNG. Look for a name or title that overflows its shape, a UAC tag that covers text, shapes that overlap, and a tag to the right of a test case that is cut off. Shorten the text in the data file and draw again. If no browser can render it, say in the report that the picture was not checked.

## Sources

| Source | What it gives | Written in `refs` as |
|---|---|---|
| UAC | the expected result | not listed. The UACs are on the map. |
| Solution design | labels, messages and limits | `Solution 3.4` |
| Code | the entry point, who has access, module settings, save rules, and how the built screen behaves | `Code {file path from the code folder}`, for example `Code Leave/Views/Apply.cshtml` |
| Knowledge | the same as the code, where the code does not show it or the run has no code | `Knowledge {page or document title}`, with the statement's id when the source gives one, for example `Knowledge Leave behaviour brief BEH-047` |
| Test analysis | the edge cases of each journey, with their labels | `Edge case EC7` |

When the sources disagree, they count in this order: UAC, solution design, code, knowledge. The expected result follows the first one that states it, and the test case gets a conflict note (see Notes).

`sources` in `test-cases.json` has one row for each source the run used, with what it is: the files and versions, the code folder with its branch and commit, the knowledge source by name, the test analysis with the date of its last run. `documents` has the same inputs with their versions. The script writes them on the pages, so both pages always say which sources the run used.

### Code

Read only. Never edit, build or run anything in the code folder.

- The version of the code is its branch and commit. Find them with `git -C "<code folder>" rev-parse --abbrev-ref HEAD` and `git -C "<code folder>" rev-parse --short HEAD`. Say so when the folder has changes that are not committed.
- Read only the code behind the pages and rules the UACs name. Do not read the whole codebase.
- Write what the tester would see. Leave out class, method and function names.

### Knowledge source

Look for a knowledge source only when `--knowledge` is given or the user names one. Find it during the input check:

1. Look at what the environment has: connectors in the session that search or read product documentation, and folders in the workspace that hold product notes.
2. With a value, look for the connector or folder whose name or path matches it. Without a value, look for any connector of that kind and for folders such as `context/`, `knowledge/` or `docs/`.

| What you find | What to do |
|---|---|
| One source | Show it in the input check. The user's permission confirms it. |
| Several sources | List them and ask the user to choose. |
| No source | The input check stops and asks the user to name one, with or without code. |
| The user declines the one found | With code, use the code alone. Without code, the run has neither and the input check stops. |
| The user names a source | Use that one. It needs no further confirmation. |

Never read from a knowledge source the user has not confirmed or named.

- When the source has several collections, use the one that describes how the built product behaves first, then the user guides for page names, menu paths and roles. Use copies of requirement and design documents last.
- When a copy of a document differs from the file in the folder the run reads, the file in the folder counts.
- Cite each statement by its id when the source gives one.
- Leave out of the pages and the report any status tag the source puts on a statement, such as "unverified".

### What to look up

Look up, for the feature:

- the menu path to each page a journey starts on
- the role, user group or menu a user needs to open it
- the module/service settings that must be on
- inter-module (in modular-monolith architecture) or inter-service (in micorservices architecture) dependencies and connections related to the reqiuirement and design
- the checks a save runs and their order
- the labels, messages and limits of the built screen, where the solution design gives none

Look in the code first. Use the knowledge source for what the code does not show. When the two differ, write what the code shows and cite the code.

## Test case format

Read `references/test-case-format.md` before you write a test case. It holds the rules for the title, the steps and the expected results, with examples.

| Part | Format | Written in |
|---|---|---|
| Title | `{Feature} \| {Functional layer} \| Verify {what is under test and its outcome}`. The script adds the Feature and the functional layer. | `title` of the test case, from the word "Verify" |
| Step | one specific action: a verb, the control by its label, the exact data | `do` of the step |
| Expected result | what the tester sees, written with "should", "should be" or "should have" | `expect` of the step |

## Pre-conditions

A pre-condition is something that must be true before step 1 and that someone has to set up on purpose. Write the steps first. Then list every candidate and sort it:

| What the candidate is | Where it goes |
|---|---|
| It must exist before step 1, someone sets it up on purpose, and a step you can name fails without it | the test case's `preconditions` |
| The tester does it during the test case, or it is met by choosing test data | a step |
| Every test case needs it | `common_preconditions`, once |
| It holds on any working site without anyone acting, for example the employee is not resigned | nowhere. Drop it. |

- Name the step that fails without the pre-condition. If you cannot, drop it.
- A positive test case keeps what its own path needs. A check that only must not block is dropped, unless the test case is about that check.
- A negative test case keeps the condition that causes the refusal and what is needed to reach that check. Checks that run after the refusal are left out.
- Something the test case creates is a step, never its pre-condition.
- Write a property that is true on any site: "a leave type that requires approval is entitled to the employee". Do not write a named record or a value from one test site. The test case has to run on every hosted environment.
- The test cases are written as one batch. When a test case needs what another one produces, say what must exist, in the same words as any other pre-condition: "A leave application of a type that requires approval is pending for the employee." Never name or link another test case, by its id here or its ID in Azure DevOps.
- End a pre-condition that comes from the code or the knowledge source with that source in brackets, written as in `refs`.

Check each test case both ways. Walk the steps and confirm each one can be done with the common pre-conditions, its own pre-conditions and the steps before it. Then take each pre-condition away in turn and name the step that breaks.

The script warns when a test case has more than seven pre-conditions of its own. Check each one again, and split the test case when it covers two things. If every pre-condition is still needed, keep them all, leave the warning, and name the test case in the report.

## Notes

A test case has a `note` only in these cases:

| Note | When |
|---|---|
| `Conflict. {Source} says {this}. {Source} says {that}. Open question Q{number}.` | two sources disagree on what the tester will see |
| `Open question Q{number}.` | an open question in `questions-and-answers.md` affects the expected result |
| `Derived edge case EC{number}, in Q{number}.` | the test case comes from a derived edge case the BA has not confirmed |
| `No source says {what}. The expected result assumes {what}.` | no source gives the result |
| `Not automated. {What stands in the way in this test case}.` | the test case cannot be automated (see Priority and tags) |

Start a conflict note with the word "Conflict." so the script lists it at the top of `test-cases.md`. Leave the question number out when no question covers it.

When a test case has another note and cannot be automated, write the other note first and the "Not automated." part last, in the same `note`. The script reads the reason from the words after "Not automated.".

## Update run

Read `references/update-run.md` before the input check and follow its steps. The sections of this file still apply.

## Wording

Both pages are written from the text in `test-cases.json`. Write it for a tester who has not read the requirement.

- Start with the fact. One point per sentence, in short sentences.
- Use the documents' own names and words. Write UAC labels as written.
- Write every solution design section as `Solution {section id}`, for example `Solution 3.4`. A section number never appears without the word Solution in front. When the run reads more than one solution document, add the file name, as `test-analysis.md` does: `Solution 3.4, Approval-flow.md`.
- A title gives the condition and the outcome: "End date before start date rejected".
- A test scenario is one sentence that says what the test case shows.
- An action starts with what the tester does: open, click, enter, choose, look at. An expected result says what is shown.
- A pre-condition is a sentence that is true before step 1: "At least one performance cycle exists."
- Use plain verbs: is, has, says, shows.
- State each point once. Leave out openers, closing summaries and words that repeat the title.
- Say what is true. Do not set it against something nobody claimed ("not X but Y").
- Use commas and full stops where a dash would go.
- Use no bold text.

Read every title, test scenario, pre-condition, step, note and `design` entry once more before the last draw and rewrite any that breaks these rules.

The drawing script needs Python. If Python is not available, stop and report it.
