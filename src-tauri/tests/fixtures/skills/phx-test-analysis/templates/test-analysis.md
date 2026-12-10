# Test analysis

> How to use this template: every line that starts with ">" is guidance. Follow it, then leave it out. The file you write has no line starting with ">" and no {placeholder} left in it. Keep the headings and their order.

> Module, Feature and Area: the names as they were given. Leave the Area part out when there is none.

Module: {module}. Feature: {feature}. Area: {area}.

> Document versions: one row per file read in this run, with the version stated in the document. "File" is the path from the folder where the skill is run, with the folder as given in the argument or the default. For a document the user accepted without a version, write "None stated". In requirement-only mode there is no Solution design row. Keep the Code row only in a run with code, and the Knowledge row only in a run with a confirmed knowledge source.

| Document | File | Version |
|---|---|---|
| Requirement | {requirement folder}/{file name} | {version} |
| Solution design | {solution folder}/{file name} | {version} |
| Code | {code folder} | {branch}, commit {commit} |
| Knowledge | {name of the knowledge source} | Not versioned |

> Run summary: one line. Count the questions in questions-and-answers.md.

Last run: {date}. Open questions: {open} of {total}, in [questions-and-answers.md](questions-and-answers.md).

> Mode: keep this line only when the run was in requirement-only mode.

This run read requirement documents only. Nothing from a solution design is included.

> Deviations: one line per deviation from the input check that the user accepted for this run, naming the file it is about. Leave the paragraph and the list out when the run had none.

This run went ahead with these deviations:

- {What deviates, and the file it is about.}

## User journeys

> Embed the chart here. With one chart per stage, embed journeys-1.svg, journeys-2.svg and so on, in order, each on its own line.

![User journeys](journeys.svg)

> Write one "###" heading per journey, numbered like the lanes on the chart. Under it, write one numbered step for each step on the chart, in the same order, with its UAC labels in brackets.
>
> Under each step, write the lines the solution design supports, in this order: UI, Negative case, Response. Write one line per negative case, with what is rejected and the error text shown. Leave out a line the design says nothing about. End each line with its section as (Solution {section id}). Add (Q{number}) to a step or line that has an open question.
>
> In a run with code or knowledge, the Existing behaviour line comes last and ends with its source as (Code {file}) or (Knowledge {title}). An existing step ends with (Existing, {source}) in place of the UAC label. Leave both out in any other run.
>
> After the steps, list the journey's edge cases in the table under "#### Edge cases", one row each. "No." is the label: EC1, EC2, EC3, in one run of numbers across all journeys, so the first edge case of a journey takes the number after the last one of the journey before. The last column says "Stated" when a UAC states the edge case and "Derived" when none does. For a derived one, the UACs column gives the UACs of the steps it affects, and the edge case ends with (Solution {section id}) when the design describes it.
>
> Under the table, name the question that covers the derived edge cases. Leave that line out when none is derived. If the journey has no edge cases, write "None found." in place of the table.

### 1. {Journey name}

1. {Step as on the chart.} ({UAC label})
    - UI: {what the user does or sees} (Solution {section id})
    - Negative case: {what is rejected, and the error text shown} (Solution {section id})
    - Response: {redirect, file download or message} (Solution {section id})
    - Existing behaviour: {what the product does today at this step} ({source})
2. {Existing step as on the chart.} (Existing, {source})
3. {Next step.} ({UAC label})

#### Edge cases

| No. | Edge case | UACs | Derived or stated |
|---|---|---|---|
| EC{number} | {Edge case.} | {UAC labels} | {Stated or Derived} |

Derived edge cases are in Q{number}.

## UACs

> List every UAC in the requirement documents, in document order, one row each. Copy the wording in full on one line: join line breaks with "; " and write "|" as "\|". "On the diagram" gives the journey and step, or "Not drawn" with the reason.

| UAC | Wording in the requirement | On the diagram |
|---|---|---|
| {label as written} | {full wording} | {journey and step, or Not drawn: reason} |

## Change history

> One row per run, oldest first. Leave earlier rows as they are. "Documents" gives every file read in that run with its version, separated by commas, and the commit when the run had code. The first row says "First analysis." A later row says what changed in that run.

| Date | Documents | What changed |
|---|---|---|
| {date} | {file name} {version}, {file name} {version} | First analysis. |
