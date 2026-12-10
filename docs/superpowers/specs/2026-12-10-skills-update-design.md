# TCM follows the 10 December update of the test case generation skills

## Intent

On 10 December 2026 the owner sent an updated copy of the three test case
generation skills (`phx-test-case-generation`, `phx-test-analysis`,
`phx-test-design`) and asked: "The skill has been slightly updated, update
TCM accordingly". TCM replaces the skills' scripts with its own code
(`src-tauri/src/skills/`) and keeps the skill text as the assistant's
instructions. When a skill changes what its scripts do, TCM must do the
same. Otherwise the assistant follows the new text, and TCM's tools answer
in the old way. The install check (`skills/drift.rs`) would also mark the
new skills "Not ready for TCM", because they call commands TCM doesn't map.

The old and new copies are in the git-ignored
`.superpowers/skill-update/skill-v1` and `skill-v2`. Unified diffs of every
changed file are in `.superpowers/skill-update/diffs/`. `flowkit.py` and
`pairwise.py` did not change.

## What changed in the skills

1. **Setup reads more of the wiki** (`workspace.py`, `references/wiki-layout.md`):
   - Every page under a sorted page is downloaded, at any depth. The folders
     stay flat, and the nesting goes into the file names.
   - Any sub-page of the feature page whose name doesn't start with
     Requirement or Solution comes back under `unsorted`, with its opening
     lines. The assistant sorts it with `--requirement`, `--solution` or
     `--leave-out`, and the choices are saved in the registry under
     `sorting`.
   - Pictures and files a document links are downloaded into
     `<kind>/attachments/`, and the links are rewritten to point at them.
     Both wiki attachments and paths in the wiki's repository count.
   - Files that are no longer needed are removed, and setup says so.
   - The page path parsing is more forgiving: `%2D` in a link, and a dash
     standing for a space.
   - When ADO returns no page id, `feature_id` falls back to the nearest
     `Feature <number>` page in the path. After the first setup it never
     changes.
2. **Local-only workspaces:**
   - `setup --no-upload` and `setup --upload` set and clear `local_only`.
   - In a local-only workspace, design waits only for analysis files,
     `publish` and `upload` are refused, and the status carries
     `local_only`.
   - With no requirement document, analysis is blocked and the next step
     is `setup`.
3. **Module, Feature and Area:**
   - A new `workspace.py names` command saves them.
   - The status returns them as `names`.
   - Both skills write them at the top of their main page.
4. **The test design format** (`mindkit.py`, `example.json`):
   - `module`, `feature`, `area` and `area_slug` are new.
   - The tags are now `functional`, `smoke`, `regression` and
     `To Be Automated`, with new rules for `smoke` and for "Not automated."
     notes.
   - Titles start with "Verify". The full title is
     `Feature | Area | Verify ...`.
   - Each UAC gets an RTM tag (`RTM/UAC 1.2`).
   - On the map, tags are drawn to the right of the box, and the leaf box
     is 560 wide.
   - The design page gains a "to be automated" table and a Requirement
     traceability table.
5. **Upload:**
   - The title is the full title, and an existing case is matched by that
     full title.
   - Tags are the case's own, then its RTM tags, then the PBI id, the
     Module (the test design's, or else the workspace's), the feature slug
     and the area slug.
   - The dry run gains `common_tags` and `notes`.
6. **`ado.py`** gains `wiki_file` (a GET of a repository item by path). The
   skill text calls `ado.py wiki-page` to read a page it must sort.

## Rulings (owner absent; each is mine and can be reversed)

- **R1 Full port.** Every behaviour change above is ported into
  `skills/workspace/` and `skills/draw/`. The skills' own
  `tests/test_workspace.py` diff is the behaviour specification for the
  Rust tests, so port its new cases. Python output that TCM mirrors stays
  byte-for-byte, as the golden fixtures already require.
- **R2 Tools:**
  - `scripts/workspace.py names` maps to a new tool, `skill_names`, added
    to `KNOWN_TOOLS`. It is a local registry write and follows the same
    allow and gating policy as `skill_sources`.
  - `scripts/ado.py wiki-page` maps to the existing `get_wiki_page`.
  - `skill_setup` gains `no_upload` and `upload`, which can't both be
    given, and the lists `requirement`, `solution` and `leave_out`.
  - Each new name or argument reaches every layer the existing skill tools
    reach: the MCP tool schema, the bridge route, allow rules, the TS
    mirror and the generated bindings.
- **R3 ADO.** The repository-item read is GET only, lives in `src-tauri/src/ado/`,
  and goes through the existing transport. Errors follow the
  no-URL rule, and a 404 is reported as "the wiki does not hold it".
  Wiki attachment reads reuse it. No new PUT, POST or DELETE.
- **R4 Files on disk:**
  - Downloaded attachments go only under `<workspace>/<kind>/attachments/`,
    named through the same safe-name rule as documents. Every write and
    every removal goes through the existing `fs_safe` checks, so nothing
    outside the workspace is ever written or deleted.
  - Downloaded bytes are data. They are never run or opened by TCM, only
    shown as pictures.
- **R5 Format version.**
  - `test_design` stays version 1. The new fields are additive and the file
    carries no version.
  - An older `test-cases.json` with no `module` still loads. Drawing its
    pages fails with mindkit's own "module is missing" error, as in the
    skill.
- **R6 Fixtures.**
  - `src-tauri/tests/fixtures/skills/phx-*` are replaced with the v2 files.
  - The golden SVG, markdown and out.txt fixtures for the test design are
    regenerated by running the v2 `mindkit.py` with `python -I` on the
    fixture inputs. Fixtures that need the new fields get them.
  - The drift test asserts the v2 skills are Ready for TCM.
- **R7 Generator screen:**
  - The Module, Feature and Area show above the stage table.
  - A local-only workspace shows "Local only" there, and offers no
    publish or upload.
  - The setup line the feature picker gives can carry `--no-upload` through
    a "Local only" checkbox.
  - The Documents panel lists the nested documents, and shows the linked
    pictures from `<kind>/attachments/` through a read command limited to
    that folder, in place of stripping them.
  - The Design panel shows the full title and the tags, the RTM tags
    included, as upload would send them.
- **R8 Send to queue.** Each queue entry carries the same title and tags
  that `skill_upload` would send for that case, the PBI id included.
- **R9 Words.**
  - The changelog gets end-user lines.
  - `docs/backlog.html` gets a done-line.
  - `docs/skills/how-test-case-generation-skills-get-into-tcm.md` is
    updated.
  - The help site is untouched, because the Generator is not documented
    there (the docs guard forbids its name).
- **R10 Note to the owner.** The zip holds
  `scripts/__pycache__/workspace.cpython-314.pyc`, which should not be
  published to phr-foundry.

## Non-goals

- No change to `flowkit.py`'s port or to `pairwise`.
- No editing form for Module, Feature and Area on the screen. The assistant
  asks in chat, as the skill says, and saves them with `skill_names`.
- No showing of the `sorted` or `unsorted` tables on the screen. They are
  setup output for the assistant.
