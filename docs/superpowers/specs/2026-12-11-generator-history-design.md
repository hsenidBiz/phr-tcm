# Test Case Generator: clear to history, and the journeys chart's controls

Date: 2026-12-11. Asked for by Avin.

## Why

The Test Case Generator keeps one workspace per feature under the app's
`skill-work` folder. Nothing in TCM removes a workspace, so the Feature
dropdown only grows, and a feature cannot be started again from clean.
Avin wants to clear a feature's work, and still be able to look back at
every feature TCM has generated: which ones, when, where the test cases
went, and the actual files (analysis, journeys, design, cases).

Separately, the journeys chart's UAC filter and legend are missing in full
screen, so changing the filter means leaving full screen and coming back.
And a step on the chart should show its whole path when clicked, with the
same running pulse the Test map ("View as Tree" in View in Browser) shows
on hover.

## Goals

1. A Clear button for the selected feature that moves its work into a
   History, after a confirm. The live Feature list no longer shows it, and
   the same wiki page can be set up again from clean.
2. A History on the Generator listing every feature TCM has generated:
   the live ones and every cleared copy.
3. A cleared copy opens read-only in the same panels the Generator uses
   today (Documents, Analysis with journeys and questions, Design with its
   cases and mind map), with every file as it was when it was cleared.
4. The journeys chart's "Show steps for" UAC dropdown and the legend are in
   full screen too, sharing one state with the inline view.
5. Clicking a step on the journeys chart selects it and lights its path,
   with the Test map's pulse running along it.

## Non-goals

- No delete from History in this round. Losing the copy is what the
  History guards against. (A later round can add it.)
- Setup is unchanged. Setting a published feature up again after Clear
  brings its published Test Analysis and Test Design pages back from the
  wiki, as setup does today (Avin's ruling, 2026-12-11). Only a local-only
  feature starts empty.
- No restore of a cleared copy back to live. Setting the feature up again
  is the way back.
- History is not shared: it stays on this machine, beside the live work.
- No snapshots at every stage (approach 3 below).
- Clear touches nothing in Azure DevOps or the wiki: no work item, wiki
  page, attachment or queue entry is changed or removed.

## Anti-goals (a failure even if it works)

- A cleared copy that can be changed: by the screen, by the assistant
  through any MCP tool, or by a skill run. It is read-only for good.
- Clear losing files: a half-moved workspace, or a copy that is missing
  something the live folder had.
- The assistant's tools seeing History entries as workspaces: `skill_status`,
  `skill_setup` and the rest must keep working on live workspaces only.

## Constraints

- Every workspace path stays in Rust. The webview gets ids and views, never
  a path (the current reads already work this way).
- `skill-work` and the new History folder hang off the app's identifier,
  so a development build keeps its own (see `dev_identity.rs`).
- No new cache: the History list is read from disk like `skill_workspaces`.
- One job per file. The History reads and the clear go in their own files
  under `src-tauri/src/skills/workspace/` and their own command module,
  not on the end of `view.rs` or `skill_workspace.rs`.
- Rust tests go in `src-tauri/tests/suite/` (one module, one `mod` line).
- Theming tokens only. Icons from `src/lib/actionIcons.ts`, named for what
  the button does.
- The motion respects `prefers-reduced-motion`, as the Test map does.

## Approaches

1. **Move to a History folder (chosen).** Clear moves the workspace folder
   into a History folder beside `skill-work`, stamped with when it was
   cleared, and the History list shows live and cleared entries. A cleared
   copy opens in the existing panels, read-only. It keeps the files exactly
   as they were and reuses the screens that already render them.
2. Zip archive: smaller on disk, but every look needs an unpack. Worse for
   referring back.
3. Snapshots at every stage: shows how a feature changed, but is more than
   asked, uses more disk, and still needs Clear on top.

Avin picked 1.

## Design

### Clear

- A "Clear" button on the Generator beside the Feature dropdown, for the
  selected live feature. It opens a confirm that names the feature and
  says what happens: the work moves to History and stays readable there.
  The confirm also says, for a local-only workspace, that History is now
  the only copy; for a published one, that the wiki pages and uploaded
  test cases stay where they are, and that setting it up again brings the
  published analysis and design back.
- Rust moves the folder with one rename into
  `<app local data>/skill-history/<feature>@<UTC stamp>/` (stamp like
  `20261211T093012Z`). One rename on the same volume is atomic; if the
  rename fails, nothing changed and the person is told so. Never a
  copy-then-delete.
- Before the move, the entry's record is written into the folder as
  `history.json`: the title, the wiki feature path, the wiki name, local
  only or not, Module / Feature / Area names, the stage states, the date
  cleared, and the uploaded case ids when the workspace has them. The list
  reads this file, so it never re-derives anything from a moved registry.
- Clear is refused while a question from the assistant is waiting for that
  feature (`ask_user`), with a sentence saying why. The move also holds the
  setup lock (`SETUP_LOCK`), so a setup cannot run halfway across it. If
  Windows refuses the rename because a file is open, nothing has moved and
  the person is told to close it and try again. (Builder's call: there is
  no signal for "an assistant is mid-run", so these two guards are the
  whole check.)
- After the move: the live list re-reads (the workspace-changed event),
  and the Generator selects another live feature or shows the set-up
  search when none is left.

### History

- A "History" view on the Generator, reached from a button beside Clear.
  It lists every feature, newest first: the live ones (marked Live) and
  each cleared copy (marked with the date cleared). Each row shows the
  title, the wiki page, local only or published, the stages reached, and
  the date. A feature cleared twice has two rows.
- Opening a live row selects it as today. Opening a cleared row shows the
  same panels as a live workspace, under a plain banner: "Cleared on
  <date>. Read-only." Every action that changes something is hidden there:
  set up, publish, upload, send to queue, answer questions, Clear. Copy
  buttons for command lines are hidden too, since they name a live
  workspace.
- Reads: the existing reads (`status`, `file`, `design_cases`, `picture`,
  `journeys_layout`, the questions read) learn one more source: a History
  entry id. Rust resolves the id to the folder under `skill-history` and
  runs the same code with that folder as the root. The id is the folder
  name (`<feature>@<stamp>`), checked against its own pattern before any
  join, like `valid_feature`.
- The Questions panel of a cleared copy shows the copy's own
  `test-analysis/questions-and-answers.md` as it was cleared, read-only,
  never the live wiki questions page (that page may by then hold a later
  run's questions). A History view makes no network call. (Builder's call.)
- Nothing writes into `skill-history` except Clear. "Read-only" is enforced
  by TCM's own surfaces (screen and MCP tools), not by file attributes or
  ACLs: the History folder sits outside `skill-work`, the only root the
  skills are given. (Builder's call.) No MCP tool takes a
  History id, and the live `workspaces_in` scan never reads that folder.

### Journeys chart in full screen

- The "Show steps for" dropdown and the legend move into a small toolbar
  that both views render: the inline view above the chart, and full screen
  in its header beside "Exit full screen". State stays in `JourneysView`,
  as `uac` does today, so a change in full screen is there on exit.

### Click a step to light its path

- Clicking a card selects it; clicking it again, clicking empty canvas, or
  pressing Escape clears it. Hover keeps its current neighbour lighting
  when nothing is selected.
- The path is every step and line on a route from a journey start to the
  selected step and on from it to an end: its ancestors and descendants
  along the edges. Those lines draw in the accent at the lit width; other
  lines and cards fade to the Test map's 0.25.
- The pulse: the Test map's (`src-tauri/web/test-map.js`, `drawPulse`). A
  short bright accent stretch, 0.18 of a line long with a round dot at its
  head, runs along the path from the start to the end, one pass every
  1.8 s, until the selection clears. With several routes, each route runs
  its own pulse at the same time. None under reduced motion: the path
  stays lit and still.
- The selection and its pulse work the same in full screen. Folding a lane
  or changing the UAC filter so the selected step is hidden clears the
  selection.

## Left to the builder

- The exact layout of the History view (a list or a table) and its empty
  state, within the app's existing patterns.
- How the read commands carry the extra source (an enum argument or
  separate commands), as long as the webview never sees a path and the
  bindings are regenerated.
- How the pulse is drawn on the journeys SVG (a dashed stroke with an
  animated offset per edge, or a moving marker), as long as it looks and
  times like the Test map's.
- Where the confirm's sentences live, in the app's voice.

## Addendum (2026-12-11): UAC references in tables open their source

Asked for by Avin after the plan was written, from the phx-page-view HTML
example: clicking "UAC 7.2" in an edge case finds where it came from.

- In the Analysis tab's **Edge cases** table, each UAC label in the UACs
  cell is its own link. "UAC 7.2, UAC 7.3" is two links; the shorthand
  "UAC 7.2, 7.3" links both (a bare number after a UAC label takes its
  prefix). Anything else in the cell stays plain text, exactly as written.
- In the question cards of "Waiting on an answer", the same goes for the
  cells of a table column headed `UACs`, `UAC` or `Source` (the source
  rows put the UAC label there; a `Solution …` row stays text).
- Clicking a link does what a journey UAC badge does today: it opens the
  Documents tab, picks the requirement or solution page that names the
  label, scrolls to the first line naming it and marks it.
- Only where a Documents tab exists: a feature with a workspace, live or
  cleared. Answer-only mode (no workspace) keeps the cells as plain text.
- Links are buttons styled as links (theme tokens), with the accessible
  name `Show {label} in Documents`.
