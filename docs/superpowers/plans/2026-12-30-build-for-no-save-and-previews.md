# Data for "Must not save" cases, and previews and menus

**Goal:** a case marked Must not save gets its missing data built like any other case; work items and pull requests show a short preview on hover; the More menus get icons, dividers and type-ahead.
**Approved by the owner, 2026-12-30** ("Yes for both").

## Task 1: build data for a Must not save case (Rust, texts)
Must not save protects shared data from the case itself. Building happens before the case, in a browser of its own that is closed before the case's browser is guarded.
- `case_start.rs`: a script's own `no_save` no longer means `MayBuild::No`. A browser that is ALREADY guarded when the start begins (`guarded`: an assistant's or a person's guard) still builds nothing: that guard is about the session, not the case.
- `needs_build.rs` (`_ if script.no_save`) and `setup.rs` (`&& !script.no_save`): the two other refusals go.
- `MUST_NOT_SAVE` is then said only for a guarded browser; reword it so it is true there: "this browser must not save, so nothing was built".
- Unchanged: test environments only, once per run, never after a failed build, Database Access on, the Clean up list, the "Built data" label. `setup_run.rs` (explore session) unchanged.
- The case itself stays guarded from before its first page to its end, build or no build. A build's browser never becomes the case's browser, and a kept browser is not reused by a no-save case.
- The guard still fails closed: when it cannot be put on, the case is Blocked, build or no build.
- Tests: no-save case, missing record, unattended, watched and replay: built, then a save tried by the case is still stopped; the build's own save goes through; a shared fixture likewise; a guarded browser builds nothing and says the new sentence; not a test environment: nothing built.
- Texts: guide 04 and 05, `MISSING_DATA` and the "Must not save" control in `docs-site/src/content/auto-run.ts` (say that data may be built before the case, on a test environment), the built help.

## Task 2: More menu (webview)
`MoreActionsMenu` keeps its hover and click rules and its trigger. New, all optional per item: `icon` (from actionIcons), `divider` (a line above). New for every menu: type a letter to jump, Home and End. Used by its two places: Search Suites rows, Auto Test's toolbar. The Playwright tab's right-click menu keeps its own component and takes the same type-ahead, Home and End.

## Task 3: hover previews (webview, one read)
One `components/ui/hovercard.tsx`: opens after a 600 ms rest or on keyboard focus, stays while the pointer moves into it, Escape closes it, portalled, flips to stay on screen, never on touch. Everything in it is also on the page it points to. Places: the Work items in a pull request's side panel; the pull request chips on Area Boards cards. The chip's tooltip goes where the card replaces it. Reads happen when a card opens, through `src/ado` commands that exist, cached with the shared cache; a failed read shows what is already known.

**Work item preview:** type, number, full title, state, assigned to. Assigned to comes from `workItemDetail`, read when the card opens, with the cache key and query the work item drawer already uses. **Pull request preview:** title, number, repository, status, reviewers with their votes (`voteDot`). No read on opening.

## Task 4: the board's links carry the reviewers (Rust, then webview; after Tasks 1 to 3)
`PrLink` gets `reviewers: Vec<PrReviewer>`, filled from the pull request lists `board_pr_links` and `board_pr_links_all` already read: no new request. Bindings regenerated. A link kept on disk by an older version has none: the preview leaves the reviewers out until the next read, and never says there are none.

## Done at the owner's request, 2026-12-30
Pull Requests: work items above the reviewers in the side panel (`PrSide`).

## Constraints
Theme tokens only; no new cache; no new DELETE or PUT; tests in `tests/`, `src-tauri/tests/suite/`; end-user changelog lines; version 2.5.3-beta.35.
