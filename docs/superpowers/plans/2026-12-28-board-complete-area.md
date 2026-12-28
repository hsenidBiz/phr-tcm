# Work Manager board: every task of a person in an Area

**Problem.** `MAX_ITEMS = 500` (`src-tauri/src/work_board/mod.rs`) is passed as `$top`, so an Area board holds only the 500 most recently changed items and never says so. The assignee filter, its list of names and the search box all work on those 500, so older tasks, and people with no recent ones, are missing.

**Approved by the owner (2026-12-28):** ask Azure DevOps for the chosen person's items; list everyone; say when something is left out. Rejected: loading the whole Area into the board (thousands of cards, re-read on every refresh). The people list comes from the Area's own items, not the project's teams, which miss people who have left.

## Global constraints
- Reads only: WIQL POST through `post_json_query`, GETs through `get_json_all`. No DELETE or PUT. All in `src-tauri/src/work_board/`.
- Every interpolated value goes through `wiql_str`. Never log names or item text.
- `src/bindings.ts` only by `cargo test --test bindings`. Rust tests are modules of `src-tauri/tests/suite/`. Never `cargo fmt`; never set CARGO_TARGET_DIR.
- Theme tokens, shared components, icons from `lib/actionIcons.ts`; no button label ends in an ellipsis. Never weaken `tests/ui-consistency.test.ts`.
- Webview caching only through `lib/cache.ts` (`persistentQuery`, `cacheKeys`, `CACHE`). Existing key strings never change.

## Task 1: Rust
- `QUERY_TOP: u32 = 19_999` replaces `MAX_ITEMS` as the WIQL `$top` (Azure DevOps refuses a query at 20,000). `AREA_CARDS: usize = 500` is how many cards an Area board with no assignee chosen reads.
- One shared helper builds the scope (WHERE clauses, sprint, team or macro context) and returns the ids, for `fetch_board`, `fetch_board_all` and the new people read. Behaviour of the existing scopes stays the same.
- `fetch_board` and `fetch_board_all` (method and command) take a last argument `assignees: Vec<String>` (unique names; `""` means unassigned). It applies to an Area scope only and adds one parenthesised OR group: `[System.AssignedTo] = '<unique name>'`, and `[System.AssignedTo] = ''` for unassigned. Empty list: no clause.
- An Area with no assignee chosen reads the first `AREA_CARDS` ids. An Area with assignees, My work and a PBI read all their ids.
- `BoardData` gains `total: u32` (ids matched) and `total_capped: bool` (`total == QUERY_TOP`).
- New command `board_assignees(organization, project: Option<String>, area, current_sprint) -> Vec<BoardAssignee { display_name, unique_name }>`; `project` None means every project. Reads only `System.AssignedTo` of every matched id in batches of 200, deduplicated by unique name, sorted by name without regard to case. Unassigned items give one entry with both names empty. A person with no unique name uses the display name for both.

Tests (wiremock, existing style): 1,200 ids on an Area give 500 items in WIQL order and `total` 1200; the same with one assignee gives all 1,200; the WIQL text for one, several and unassigned, with an apostrophe escaped; assignees ignored for My work and a PBI; My work over 500 reads all; `total_capped` at 19,999; `board_assignees` finds a person only on the last batch, deduplicates, reports unassigned, works for one project and for all, and fails (never a short list) when a batch fails.

## Task 2: Webview (`src/screens/WorkBoard.tsx`, new code in focused files beside it)
- The base board query stays. It is partial when `total > items.length`.
- Partial and an assignee chosen: a second query, key = base key + the sorted unique names, fetches those people's items and is what the board shows. A complete board keeps filtering in memory with no request.
- Moves, optimistic updates and drawer saves work on whichever query is shown, and invalidating the base key refreshes both.
- While the person's items load, show the board's skeleton, never the 500 filtered. If they fail, show the error, never a short list as if complete. Refresh spins for either query.
- Partial: the names come from `board_assignees` (new `cacheKeys` entry, `CACHE.areas`), merged with the names on the loaded cards. Until it arrives or if it fails, the loaded names are offered, and a failure says so in one plain sentence. Two people with one display name are one option that asks for both.
- Notice on a partial board with nobody chosen: "Showing the 500 most recently changed of 3,240 items. Search looks only at these. Pick an assignee to see all of theirs." Numbers use `toLocaleString()`; capped reads "of more than 19,999". Same notice, without the last sentence, if a person's own list is capped.
- Each column draws 100 cards, then a "Show 100 more" button (or the number left, if fewer). Column counts still count every card. Resets when the scope or filters change.
- `src/dev/demo.ts` and `src/tour/tourBackend.ts` get the new fields and command.

Tests: partial board shows the notice and offers a person who has no loaded card; choosing them sends their unique name and shows a card outside the 500; a complete board sends no second request and shows no notice; unassigned sends `""`; failure of the person's read shows the error and none of the 500; a move on a person's board updates that board; 250 cards draw 100, then 200, then 250; every-project board does the same.

## Task 3: Docs
Changelog entry for 2.5.3-beta.26 and a line in `docs/backlog.html`. Version bump is done at release.

## Hand checks owed (needs a live organization)
Pick a person in the large Area and compare the count with the same query in Azure DevOps; someone who has left; Unassigned; time to first list of names.
