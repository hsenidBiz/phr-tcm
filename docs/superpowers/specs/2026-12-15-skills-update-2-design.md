# Skills update 2 (12 December skills) — design

Date: 2026-12-15. Owner request: "The test case generation skill has been updated, any change we need to do to TCM? Compare it with the previous version." Owner answers on 2026-12-15 are recorded under Decisions.

## Why

The three phx test case generation skills changed on 2026-12-12. TCM keeps the skills' words in the skill and builds their abilities in (tool map, workspace, drawing, wiki writes, queue). Wherever TCM implements or mirrors a rule, it has to follow the new skill, or a person running the skill through TCM gets different titles, tags, keys and sorting than the skill itself.

Baseline: the 10 December copy, kept as `.superpowers/skill-update/skill-v2/` (the same files as the owner's `phx-test-case-generation-skills 1.zip`). New copy: `.superpowers/skill-update/skill-v3/`. The full impact review is `.superpowers/skill-update/impact-2026-12-15.md`: 30 changes, 11 needing TCM work, 7 already handled, 11 wording only.

## Goals

1. **The Area is gone** from the names step (`skill_names`), the status names, the Generator's names line, history display, tags, the validator's area/area_slug pair rule, and the design page's names line.
2. **Titles carry the functional layer**: `Feature | <first node under the root> | Verify …`, with every part trimmed. This covers the mind map, upload titles, validation (`check_case` and its length warning, worded with "the functional layer"), and the design page's case headings. The parity goldens are regenerated with the new `mindkit.py`.
3. **No Area tag**: the common tags are PBI, Module and Feature slug. An old file's `area_slug` is never a tag.
4. **The attachment key** is the page ID, else `p` + the first 8 hex characters of sha256(lowercased page path). Setup never fails for want of an ID; it adds the note the skill adds. The registry's `feature_id` reads an int or a string, so a folder written by the Python skill opens.
5. **Attachments under any key** (`F(\d+|p[0-9a-f]{8})-…-vN.ext`) are recognised on the stage's pages, with the real name kept.
6. **"Already exists" means the name is taken**, whatever the status, in `wiki_write.rs` attachment PUT. Other 5xx stay errors. This adds no new PUT and no DELETE.
7. **Sorting**: the feature page waits whenever no page is taken as a requirement. A waiting feature page with no text is dropped before the no-requirement check.
8. **Key move**: a workspace whose stage pages carry no attachment moves to its page's own key at setup and at publish. The dry run shows the move and saves nothing. The note reads "The key in the attachment names changed from X to Y…". Publish dry run and result gain `notes`, shown in TCM's publish review. The workspace folder name stops being bound to the key, so `check_wiki` no longer ties a `-<id>` suffix to `feature_id`.

## Decisions (owner, 2026-12-15)

- **Setup input**: TCM keeps accepting a URL, or a path plus a wiki name; the Generator's search needs the path. The `skill_setup` tool description leads with the URL.
- **Queued cases**: entries that are queued but not yet uploaded are re-stamped once to the new title, so they don't show "changed in the design after they were queued". Cases already in Azure DevOps keep their old title.
- **Old skill**: TCM switches to the new rules, and the Skills card flags a skill older than 12 December as needing an update (Not ready for TCM, with a reason). Detection uses the skill's own files: an `area` or `area_slug` in phx-test-design's `example.json`, or `--area` in a SKILL.md.
- **Keys**: TCM matches the skill. Workspaces with nothing on the wiki move to their own key, and folders the Python skill wrote open with either key type.

## My calls

- An `area` sent to `skill_names` by an older assistant is ignored, not refused. Old registry and history Area values stay readable (`serde(default)`), are never written and never shown.
- Wording parity: the stale sentence in `setup.rs` becomes "the requirement or solution documents changed".
- The fixture skill copies in `src-tauri/tests/fixtures/skills/phx-*` move to the 12-12 version, so the drift tests check the current skill.

## Non-goals

- No change to TCM accepting a wiki path.
- No renaming of cases already in Azure DevOps.
- No new skill tools, and no tcm.json.
- No change to the DELETE or PUT homes.

## Constraints

- These rules from CLAUDE.md all stand:
  - all ADO calls go through `ado/`;
  - PUT only in `wiki_write.rs`;
  - bindings are regenerated, never hand-edited;
  - user-facing errors name no URL;
  - no answer, wiki or step content is logged;
  - Rust tests live in `tests/suite/`;
  - theme tokens, and no button label ends in "…".
- The changelog is end-user facing.

## Approaches

1. **One round in three ordered groups (chosen).**
   - The groups are: the Area plus the layer (with the goldens regenerated once), then the key plus attachments (the type change first), then sorting.
   - One beta at the end.
2. **Two betas.** Area/layer first, then key. Rejected: between the two releases the titles would match the new skill but the keys would not, and the owner would test twice.
3. **Run the Python scripts from TCM.** Rejected: TCM deliberately builds the abilities in (sign-in, ADO, drawing).

## Left to the builder

- The exact Rust type for the key (an untagged enum or a newtype).
- Where the one-time re-stamp runs (at queue load is acceptable).
- Test names.
