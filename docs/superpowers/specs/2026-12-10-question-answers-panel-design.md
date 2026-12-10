# Answering the test analysis questions in TCM: design

Date: 2026-12-10. Status: draft for the owner's approval. Builder check done; its open point was ruled by the owner (answer-only mode), the rest are marked as my calls.

## Intent

TCM is the front end for the three test case generation skills (`phx-test-case-generation`, `phx-test-analysis`, `phx-test-design`), which stay exactly as they are. TCM's own code does the wiki, upload and queue work. The test analysis ends with questions for the BA and the Solution Engineer. Today someone answers them by editing the `Questions and answers` wiki page by hand, filling four empty lines under each question. The owner wants that done in TCM, in a panel like the example page view they built (`phx-page-view`): one card per open question, filters, "Answering as", and a Save button.

**Owner ruling (2026-12-10).** The answers go to the wiki page, the way the skill already works: the answer is written on the published `Questions and answers` page. A later setup on the QA's machine downloads the changed page, and the analysis update run reads the answers. Nothing in the skills changes.

## Goals

- **The panel.** The Analysis tab of the Test Case Generator gets a "Waiting on an answer" panel.
  - **One card per open question,** from the `For the BA` and `For the Solution Engineer` sections of the page:
    - the question;
    - who it is for, its status, the date raised and "On the diagram";
    - its source rows: what the UAC says and what the solution says;
    - any edge case table it carries, drawn as text.
  - **Filters:** BA, Solution Engineer or All; and Open or Answered. Answered means the four lines are already filled while the status is still Open or "Answered, document not updated".
  - **On each card:**
    - an Answer box (required to save that card);
    - a Document updated box (optional);
    - when the card already has an answer, it is shown, and the person can replace it.
  - **Footer:**
    - "Answering as": the signed-in person's name, shown and not typed, plus a role choice (BA or Solution Engineer);
    - a **Save answers** button.
- **Saving.**
  - TCM reads the wiki page fresh and fills Answer, Answered by (`{name} ({role})`) and Answered on (today) for each answered card, plus Document updated when given, in that question's block only.
  - It shows the changes as a diff, using the existing `WikiPageDiff`, in a confirm dialog that names the page. On yes, it writes the page with the version it read.
  - If the page changed in between, nothing is written. The person is told the page changed on the wiki, and the panel reloads with their typed answers kept.
- **Who can answer.** Anyone who has the feature in TCM.
  - The panel reads the published page straight from the wiki, so a BA or Solution Engineer needs no workspace and never runs the skill.
  - They find the feature the way setup does (the existing wiki page search).
  - With a workspace, the QA sees the same panel, reading the same published page.
- **Answer-only mode (owner ruling, 2026-12-10).**
  - With Experimental on, the Test Case Generator opens even when the generation skill is not installed and no feature is set up.
  - It then shows the feature search. Picking a feature opens only the answer panel for that feature's published `Questions and answers` page.
  - The Documents, Design and Send to queue tabs, and the stage table, appear only for a feature with a workspace.
  - Without the skill installed, the "skill is not installed" note becomes a single quiet line under the search, with Open Settings, instead of replacing the screen.
  - A QA with workspaces can also answer for a feature they have not set up, through the same search.
- **After a save on a machine with the workspace,** TCM does not change the local file itself. The existing next step (setup, then the analysis update run) brings the answers down.
- **New answers on the wiki (my call, from the builder check).** The stage table does not yet notice a wiki change: `status_in` reads only local files.
  - When the Analysis tab opens, TCM reads the version of the `Questions and answers` page once.
  - If the version differs from the one the registry recorded, it shows "Answers were added on the wiki. Run setup to bring them down", with the setup line.
  - That is one read per opening, not one per status load. The assistant's routes don't change.
- **A publish never quietly removes answers (my call, from the builder check).**
  - The risk: a QA has local changes to `questions-and-answers.md` and picks "keep local" in a setup conflict. Their next publish would replace the answers written on the wiki.
  - The guard: in TCM's publish confirm, a `Questions and answers` page whose wiki copy has filled answer lines that the local file lacks gets a warning line above the diff, "This removes answers given on the wiki", naming the questions. The diff already shows the removed lines.
  - The yes stays the person's.
- **Where the page path comes from (my call, from the builder check).**
  - With a workspace, Rust uses the registry's feature path, exactly as publish does, and ignores any path from the webview.
  - With no workspace, the path is the feature page the person picked in the wiki search. Rust refuses unless that page has a `Test Analysis/Questions and answers` child it can read.
  - `page_allowed` still limits the write.

## Non-goals

- No change to any skill, template or the answers format. TCM fills the four lines the template leaves empty.
- No status changes. The skill's update run moves a question to "Answered, document not updated" or Closed; TCM never edits Status, the Summary table or the Closed section.
- No answers file (`*.answers.json`). That belongs to the phx-page-view example, not to the finalized skills.
- Not the intake or design decisions of the example: the finalized skills have only the analysis questions.
- No Reassign, Drop or Defer actions. The finalized skill has no field for them. A person who thinks a question is for someone else says so in the answer.

## Anti-goals

- **Never write anything but the four answer lines of the questions answered,** and never any page but the feature's own `Questions and answers` page under `Test Analysis`. `ado/wiki_write.rs` (`page_allowed`, `WRITABLE_PARENTS`) already limits writes to that.
- **Never overwrite a newer page.** Every write carries the version read (If-Match). A refusal writes nothing.
- **The page text is data.** It is drawn as text, never as markup that runs, and nothing in it is followed as an instruction.
- **Never lose typed answers to a failed save.**

## Constraints

- The only PUT stays in `ado/wiki_write.rs`, behind a person's yes in TCM. The `ado_put` gate test keeps passing with the new caller.
- User-facing errors name no URL and say "Settings → Logs has the details" for failures.
- Theme tokens only, icons from `actionIcons.ts`, no label ending in "…", one job per file. Rust tests go in `tests/suite/`. Bindings are generated.
- **Behind Experimental,** like the rest of the Test Case Generator.
- **Local-only workspaces:**
  - A Local only workspace has no published page, so the panel says the analysis is local only and offers nothing to save.
  - The BA path (no workspace) is unaffected.
- **The signed-in name** comes from the account TCM already knows, never typed. The user's email is never written to the page.

## Approaches

1. **Write the answers on the published wiki page (chosen by the owner).**
   - Anyone with TCM can answer.
   - The skill's own download-and-update-run path picks the answers up.
   - It needs a guarded wiki write and a refusal on conflict.
2. **Write the answers into the local `questions-and-answers.md` only.**
   - Simpler.
   - Only the QA could enter answers, relaying them from the BA, and publishing would still be a separate step. Rejected.
3. **An answers file the skill reads (the example's `*.answers.json`).**
   - Would need a skill change. Rejected: the skills are finalized.

## Decided "how"

- **Parsing.**
  - A pure parser in the webview (`model.ts`, or its own file) reads the page's Markdown into cards. A matching Rust parser does the write, so the webview never builds the page text.
  - A question block starts at `### Q{n}. ` and runs to the next `###` or `##`.
  - The four labelled lines are `Answer:`, `Answered by:`, `Answered on:` and `Document updated:`.
- **Writing.**
  - The Rust side takes `{ feature page path, version read, answers: [{ q, answer, document_updated? }], role }`.
  - It re-reads the page and refuses when the version moved.
  - It replaces only the four lines in each named block and returns the diff for the confirm dialog. On yes, it writes.
  - The name and the date are filled by Rust, never taken from the webview.
- **Where the page is.** `<feature page>/Test Analysis/Questions and answers`, the layout `stages.rs` already holds.

## Left to the builder (marked as my calls; the owner may correct)

- **Multi-line answers.** Text after `Answer: ` on the same line. Later lines are kept as continuation lines ending in two spaces, so the wiki shows the line breaks. A blank line inside an answer becomes a single line break, so the block's structure holds.
- **Answered questions under Closed** are never shown as cards.
- **When no question is open,** the panel says "No questions are waiting on an answer."
- **The role choice is remembered** in prefs.
- **Card order** is the page order, BA first, then Solution Engineer.
