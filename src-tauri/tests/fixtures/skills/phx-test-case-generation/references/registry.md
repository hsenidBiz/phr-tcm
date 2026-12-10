# The registry

`phx-test-case-generation.json` sits in the workspace folder. `setup` writes it. Every step reads it first and updates it at the end. Only `workspace.py` writes it.

It answers two questions: where does each stage stand, and what is the next step.

## Fields

```json
{
  "version": 1,
  "wiki": { "organization": "https://dev.azure.com/...", "project": "...", "wiki": "...",
            "feature_path": "/.../Feature page", "feature_id": 1234 },
  "local_only": false,
  "sorting": { "FRD": "requirement", "Meeting notes": "none" },
  "sources": { "code": null, "knowledge": null },
  "module": null, "feature": null, "area": null,
  "inputs": [ { "kind": "requirement", "page": "/.../Requirement/Doc A",
                "file": "requirement/Doc A.md", "version": "<wiki version>",
                "attachments": [ "requirement/attachments/screen.png" ] } ],
  "stages": {
    "analysis": { "state": "pending", "stale": null, "task": null, "pages": {}, "attachments": {} },
    "design":   { "state": "pending", "stale": null, "task": null, "pages": {}, "attachments": {} },
    "upload":   { "state": "pending", "pbi": null, "plan": null, "suite": null, "cases": {} }
  },
  "ledger": [ "2026-12-08 setup: workspace created from /.../Feature page" ]
}
```

| Field | Holds |
|---|---|
| `wiki` | where the feature page is. `feature_id` is the page's ID, used in attachment names. When Azure DevOps returns no ID for the page, it is the number of the nearest `Feature <number>` page in the path. It is set by the first setup and never changes after it. |
| `local_only` | true when the workspace uploads nothing. Set by `setup --no-upload`, cleared by `setup --upload`. A registry without the field counts as false. |
| `sources` | the code folder and the knowledge source the skills were run with |
| `module`, `feature`, `area` | the Module, the Feature and the Area the user gave at setup, asked once and saved by `workspace.py names`. They are passed to both skills. `area` is a part of the feature, not the Area Path of Azure DevOps, and stays empty when there is none. |
| `sorting` | the place of each page that was sorted by choice: its path under the feature page, with `requirement`, `solution` or `none` for left out. `.` is the feature page itself. Set by `setup --requirement`, `--solution` and `--leave-out`. A registry without the field counts as empty. |
| `inputs` | each requirement and solution document: its wiki page, its local file, its wiki version at the last setup, and the pictures and files downloaded with it |
| `stages.*.pages` | per markdown file: its wiki path, the wiki version, and a hash of the local file, all as of the last upload or download |
| `stages.*.attachments` | per SVG or JSON file: its attachment name, its number, and a hash of the local file |
| `stages.*.stale` | the reason the stage is stale, or nothing |
| `stages.upload` | the PBI, the plan, the suite, and the ADO ID of each test case |
| `ledger` | one line per thing done, with its date |

## States

The state of a stage is worked out again on every call, from the local files and the records above. It is never set by hand.

| State | Meaning | How a stage gets there |
|---|---|---|
| `pending` | nothing yet | the stage's folder holds no file |
| `drafted` | local files that the wiki does not hold | the skill wrote or changed a file, so its hash differs from the record |
| `published` | the wiki holds the same files | `publish` finished, or `setup` downloaded the files |
| `stale` | published, but something before it changed | a requirement or solution page changed on the wiki, or the test analysis was published again |

The upload stage has three states, worked out from the ADO IDs:

| State | Meaning |
|---|---|
| `pending` | no test case has an ADO ID |
| `stale` | some test cases have an ADO ID and some do not |
| `done` | every test case has an ADO ID |

An ADO ID counts when it is in the registry or in the `ado` field of `test-cases.json`.

## What moves a stage

| Event | Effect |
|---|---|
| The skill writes files | `pending` or `published` becomes `drafted` |
| `publish` with `--yes` | the stage becomes `published`, and its stale reason is cleared |
| `publish analysis` uploaded a change | the design becomes `stale` |
| `setup` finds a changed requirement or solution page | every stage that has pages becomes `stale` |
| `setup` downloads newer pages from the wiki | the stage becomes `published` |
| `upload` creates a test case | its ADO ID is saved at once |

A stale stage leaves that state when it is run and published again. Publishing it with no change also clears it: that is the user saying the change before it needs nothing here.

## The next step

The first stage that is not `published`, in the order analysis, design, upload. For upload, the first state that is not `done`.

A step is blocked when the stage before it is not `published`: design waits for analysis, upload waits for design.

## A local-only workspace

Nothing is uploaded, so no stage becomes `published` here. The states are still worked out the same way: a stage with files is `drafted`.

- The next step is the first stage with no files yet, analysis then design. When both have files, there is no next step until `setup --upload` is run.
- Design is blocked only while the test analysis has no files.
- `publish` and `upload` are refused.

After `setup --upload` the rules above apply again. The stages are `drafted`, so the next step is analysis, and its files are uploaded as they are.

## A later setup

For the test analysis and the test design, setup compares three things: the local files, the wiki, and the record of the last upload or download.

| Local changed | Wiki changed | Setup does |
|---|---|---|
| no | no | nothing |
| no | yes | downloads the wiki's pages and attachments |
| yes | no | keeps the local files. The stage is `drafted`. |
| yes | yes | nothing. It reports a conflict and asks for `--prefer wiki` or `--prefer local`. |

Requirement and solution documents are download only. The wiki always wins.
