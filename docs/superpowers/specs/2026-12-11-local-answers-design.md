# Answering questions in a local workspace (short design)

Approved by Avin on 11 December 2026 ("Approved, continue"), after "Yes, it
should work for local only as well".

## Intent

The Test Case Generator's "Waiting on an answer" panel (2.5.3-beta.8) lets a BA or
Solution Engineer answer the analysis skill's open questions inside TCM. It reads
and writes the feature's Questions and answers page on the wiki. When the
workspace is local only, or its analysis is not published yet, there is no wiki
page, so the panel only says so. The owner wants those features answerable too.

The skills already keep the questions in the workspace, in
`test-analysis/questions-and-answers.md`, and the analysis skill's update run
reads the answers from that file (closes a question, marks it "Answered,
document not updated", or raises a follow-up). So that file is where local
answers belong.

## Goals

- A workspace target whose workspace is local only, or whose questions page is
  not on the wiki yet, reads its questions from the workspace's
  `test-analysis/questions-and-answers.md` and saves answers into that file.
- Same panel and steps as the wiki: pick a question, type, review the page before
  and after, save. Name and date filled in by Rust, as today.
- The panel says where answers go:
  - not published yet: "Answers are saved in this feature's workspace on this
    computer. They go to the wiki when the analysis is published."
  - local only: "Answers are saved in this feature's workspace on this computer."
- The next analysis update run picks the answers up; a later publish sends the
  answered file to the wiki with the rest.

## Non-goals

- A published workspace keeps saving to the wiki exactly as today, including
  "Answers were added on the wiki. Run setup to bring them down."
- Answer-only mode (a feature page picked on the wiki, no workspace) is unchanged.
- No merging of local and wiki answers, and no pulling the wiki down.

## Anti-goals

- Never write any other file in the workspace, and never the registry.
- Never write a cleared copy in History (the panel is hidden there, and the
  workspace is opened only through the live `open_in`).
- Never log answer text or a folder path; no path reaches the webview.
- Never overwrite a file that changed after it was read: a change, for example
  the assistant rewriting it during a run, stops the save with the same
  "changed" handling the wiki save uses.

## Approach

Considered:

1. **Answer into the local file whenever there is no wiki page to answer on**
   (chosen). Reuses the existing parser and filler (`skills/answers/fill.rs`,
   `blocks.rs`) and the panel; only the read and write ends change.
2. Hold local answers in TCM and write them at publish time: a second store
   the skills cannot see, so the update run would miss the answers.
3. Publish the questions page on its own so the wiki path works: impossible
   for local only, and publishing is the person's decision.

## Decided

- "Version" for a local file is the sha of its text (`text_sha`), so the
  existing "changed since read" check and the before/after preview carry over.
- The local write is one atomic write (`ai_tools::atomic_write`) under the
  workspace `SETUP_LOCK`, after re-reading the file and checking its sha, then
  `events::workspace_changed(feature)` so the screen re-reads.
- When the local file does not exist yet (the analysis has not written its
  questions), the panel says "The analysis has not written its questions yet."

## Left to the builder

- How the read result says which store it came from (a field on the page
  result, or a separate state), as long as the webview never sees a path.
- The size cap on the local read (reuse the workspace's existing caps).
