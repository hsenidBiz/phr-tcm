# Questions and answers

> How to use this template: every line that starts with ">" is guidance. Follow it, then leave it out. The file you write has no line starting with ">" and no {placeholder} left in it. Keep the headings and their order.

> Versions line: every document read in this run with its version, separated by commas, and the date of the run.

Documents: {file name} {version}, {file name} {version}. Last updated {date}.

Write your answer under each open question and name the document you updated. Leave the question numbers as they are.

## Summary

> One row per question, open and closed, in number order. "For" is "BA" or "Solution Engineer". Status is "Open", "Answered, document not updated" or "Closed". Each row matches its question block below.

| No. | Question | For | Status |
|---|---|---|---|
| Q{number} | {The question, in one sentence} | {owner} | {status} |

## For the BA

> Open questions about what the product should do, lowest number first. Repeat the block below for each one. If there are none, write "No open questions."
>
> The heading is the question in one sentence. The first table holds the fields. "On the diagram" gives the journey and step, or "Not drawn".
>
> The second table has one row per source: a UAC label with what the requirement says, and a Solution section with what the solution design says. Leave the Solution row out when the design is not involved. In a run with code or knowledge, add a row for the Code file or Knowledge page with what the product does today, when the question involves it.
>
> For a question that asks the BA to confirm a journey's derived edge cases, name the journey in the heading. Replace the second table with a table of three columns, "No.", "Edge case" and "UACs", with one row per derived edge case. "No." is the label the edge case has in test-analysis.md, so the BA can answer by label.
>
> Leave the four answer lines empty for the owner. On an update run, keep what the owner wrote there.

### Q{number}. {The question, in one sentence}

| For | Status | Raised | On the diagram |
|---|---|---|---|
| {owner} | {status} | {date} | {journey and step, or Not drawn} |

| Source | What it says |
|---|---|
| {UAC label} | {What the requirement says.} |
| Solution {section id} | {What the solution design says.} |

Answer:

Answered by:

Answered on:

Document updated:

## For the Solution Engineer

> Open questions about something the solution design leaves out or leaves unclear, lowest number first. Use the same block as under "For the BA". If there are none, write "No open questions."

## Closed

> Questions whose answer is now in a document, lowest number first. Move the whole block here as it is, with the owner's answer. Change its Status to "Closed" and add the line below under "Document updated:". If there are none, write "None yet."

Closed on {date}. Now stated in {UAC label, or Solution and the section id}, {file name} {version}.
