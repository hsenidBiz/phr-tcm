# Know the page: sides, menus, pop-ups and loading (2.5.3-beta.34)

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development. Steps use checkboxes.

**Goal:** Auto Test knows which side of the application (Admin, Self Service) and which menu shape an area needs, and is not stopped by pop-ups, late home content or a busy page.

**Owner decisions (2026-12-29):** build the side check and all five additions. The areas already saved were recorded in a mixed way (Group Menu Items on for some, off for others), so nothing may assume one value for all of them.

**Where the facts come from:** the PeoplesHR Playwright repository's page objects, read only. None was checked by us in a live application: every new rule must do nothing, quietly and cheaply, when its element is not there.

## Design

### 1. A saved recipe gets the built-in's missing rules
`effective_recipe` copies `modes`, `close_when_shown`, `wait_while_shown`, `menu_preferences` and `home_ready` from the built-in recipe, each only when the saved recipe has none, and only when the saved recipe's `signed_in` equals the built-in's (the same application). The saved file is never changed, and the editor and a proposal go on reading the raw file. A saved value always wins.

### 2. Built-in rules added
- `modes`: Admin, shown `a.phr-switch-mode[href*="mode=sshr"]`, switch `a.phr-switch-mode[href*="mode=ehrm"]`; Self Service the other way round. The link always offers the OTHER side.
- `wait_while_shown`: "floor plan busy overlay", `#fp-page-busy`.
- `close_when_shown`: "page load error", an error pop-up (4 below): `.bootbox.bootbox-alert` holding the text "while loading the page" (`has_text`), closed by its `.bootbox-accept`. The text keeps every other bootbox message, which a test may be about, untouched.
- `home_ready`: `#pageHtmlContainer:has(> *), #divPageIFrame`, 30 s (5 below). Both are hidden while the page loads; the second holds a landing page shown in a frame.
- `menu_preferences`: "Group Menu Items", control `#SectionWiseMode`, open: the toggle of the dropdown that holds `#toggleBtn`, then `#toggleBtn`; close: the button in `#preferencesOffcanvas` that dismisses it (`[data-bs-dismiss="offcanvas"]`). With the new `read_closed: true`: the control is in the page while the dialog is closed, so it is read there and the dialog is opened only to change it. When it is not in the page, nothing is read, opened or said.

### 3. An area learns its side and its menu shape
An area with no recorded `mode` (while the recipe names modes), or no recorded value for a preference, is "not known yet". An area recorded in October has `start` and no `mode`. For such an area only:

A menu item can also be missing because the account has no right to it (the menu is built from the user's rights) or because the page was slow, and the other side may hold an item of the same name.

The application this is for loads every menu item inside its home page (the address is the home path before and after a trip), draws the menu closed on every load (`after_sign_in` opens it), and shows the link to the other side to nearly everyone, sending an account that may not use it back to the same side.

**The search**
- The first go is made as the account stands (the recorded values are always applied and never tried the other way).
- After a failed go, the home page is loaded and the same go is repeated (today's one retry, nothing changed). Only when both failed because a click found nothing or ended on another address does the search follow: the unknown setting the other way round; then the other side; then the other side with the setting the other way. None after a harness failure or a Stop. When nothing new can be tried it is exactly today's two goes.
- A go on a trip whose home content wait timed out is not a miss: it proves nothing and no other menu is tried.
- A setting's control is on one side only. An area with a recorded or proved setting is on that side: the side is saved with the setting, the other side is never searched, and with a setting recorded and no side the trip goes to the side that shows the control. If that side does not show it either, the side is put back, the path is walked as recorded, and the account is not switched for it again for 30 min.
- After a switch of sides the home page is loaded again with `after_sign_in` before the walk. An ordinary trip that switches does the same (a changed preference already runs `after_sign_in` on its reload).
- No new go starts after 90 s of searching. Putting the account back is not cut by that limit; each of its waits is bounded as on any trip.

**A refused switch** (ordinary trips too): when the page has loaded afresh, is signed in and still shows the old side after about 2 s, it is a typed refusal, said at once. It may be temporary (a user limit). In a search it is not counted as tried, not asked again in the trip, and remembered 10 min. "The other side was tried" is said only when a switch succeeded.

**What may be saved**
- The address proves the screen when `arrived` is not empty, not the home path (the noted home path, the start address's path or the area's `start`), and the page was not already there before the path's first click; a starting address that could not be read proves nothing. Then what was in force before the clicks is saved where the area has no value.
- Otherwise a value is saved only when a contrast proved it: an earlier go of the trip failed because a click found nothing, and the arriving go differs from that go in that one value alone. The side and each setting are judged separately against all such goes. A value a go's page did not show (the grouping control on Self Service) is not a difference. A first go that arrives saves and says nothing.
- A setting that could not be read on the side that shows its control is unknown: no value is proved past it.
- A side found by a search, where the address proves nothing and no setting fixes it, is not saved from one account. It is kept for that account (session, 12 h; environment, project, area, way-hash, account), and its next trip goes straight there. It is saved with the area when a second account proves the same side; accounts that prove opposite sides save nothing, and any account's arrival on the other side, proving or not, counts as disagreeing; a trip with no account never counts as a proof. A remembered side that fails (both goes missed, or refused) is forgotten and the ordinary rule applies.
- A trip that arrives at an area that still has no side always names the side on the case, however it got there: `"Leave Requests" was opened on the Self Service side; the area has no side saved.` Where the account found it by a search, or remembered it, the longer sentence is said instead: `"Leave Requests" was opened on the Self Service side: its menu item was not found on the Admin side. If this is the wrong screen, record the area again.` Where no side could be read: `The side for "Leave Requests" could not be read; the area has no side saved.`, or for an area with a saved side `The side for "Leave Requests" could not be read; the area is saved for the Admin side.` A recorded `read_closed` setting is matched on every trip, not only after a sign-in. A search that arrives past a setting that did not say keeps the side for that account alone, never as a proof. A setup's or a missing-data build's trip keeps the sentence: in the case's notice, or in `run_setup`'s `area_note`.
- A search that arrives and saves nothing says what the account was switched to for the trip.
- Saved once, under the nav file's own write path, only where the area still has no value and its way in is unchanged; never when loading the file left an area out. Any run, watched run, replay or discovery trip may teach. Saving fails quietly into the log.

**Search memory** (session): per environment, area, account and a hash of clicks, `start`, variants and the recipe's modes and preferences. A full search: 30 min. An early end (covered item, failed load, time limit) or a refused switch: 10 min. A Stop or a harness failure: never.

**When a trip does not arrive**, at an area that is not fully known, whatever it changed of the account is put back, however it went (remembered side, side chosen by a control, repeat, search, refusal, Stop). A change counts from just before its click. After a search the failure is the first go's. An area that is fully known keeps the account where the trip took it. One slow answer never ends a switch: a wait ends early only when the browser is really gone. A browser that stops answering, during a switch of sides or a preference change too, is a harness end: nothing more is asked of it, nothing is remembered, and a switch that was clicked counts as possibly made. What could not be put back is said in the outcome (`Group Menu Items could not be put back to on for this account.`).

**The failure says what was used.** A failed trip to an area with a recorded side or setting (click found nothing, wrong address, or a refused switch) ends with `It was opened on the Admin side with Group Menu Items off, as saved with the area. If that is wrong, record the area again.`, naming only what was really in force, or for a refusal `This account could not be switched to the Admin side, which is saved with the area. It may have no access to that side.` (or, for a side chosen for a setting, `..., where Group Menu Items is set. ...`) Once, never for a harness failure, a Stop or a signed-out page. No address, no account name.

### 4. Pop-ups
- `ClosePopup.error: bool` (default false): PeoplesHR's own error message. While it shows it is closed again until none is left, at most 5 times. Others keep "once, never twice" at one place, and are tried again before the next action: only an error pop-up that would not close is left alone for the rest of the step, and only an error pop-up is left alone for a target written another way that sits inside it. A listed pop-up is also closed before a side switch and before a preference change.
- Listed pop-ups are also closed before each click of a trip to an area (`click_path`), and after `after_sign_in`, which today closes only the first of several messages.
- An error pop-up that was closed is SAID ON THE CASE, so it can never hide a defect: `CaseRecord.closed_errors` (count by name), a warning badge "Error pop-up closed" in the pane, run review and Past runs, and a line in the report. Its verdict is not changed. Shown for a failed and a passed case alike.
- An action aimed at the pop-up itself (its close control, or anything inside it) leaves it alone.

### 5. The home page's late content
`home_ready: { shown, within_ms }`: before the first click of a trip that starts on the home page, wait for `shown`, at most `within_ms`. Never a failure: when the time is up the trip goes on, with one log line. Waited for on both sides (Self Service draws its widgets into the same place). It ends at once when a listed `error` pop-up shows: a home page that failed to load never gets its content. Any visible match will do, not exactly one. Never twice for one page load. A stop is heard at every look. A wait that ran out on a trip that still arrived is remembered for the environment and project for 30 min: the next waits are at most 3 s, and running out of those is not giving up: the go counts as an ordinary go (a miss can still be proved), and no second wait is made in that trip. Content seen again forgets it.

## Global constraints
- No new DELETE or PUT. No address, login, password, typed value or page text in a sentence, log line or saved file; a pop-up is named by the recipe's name for it.
- A case that must save nothing: a side or preference switch is let through the guard only for its own stretch (`hold_saves`), as `match_mode` does now. Nothing else is.
- Old files read as before; new fields are absent when empty. A recipe, area or run file written by this version for a project that uses none of this is byte for byte what beta.33 writes.
- A project whose recipe names no modes and no `read_closed` setting behaves exactly as in beta.33.
- One look, no wait, when nothing is up. No std lock over an await. One job per file: learning goes in a new `autorun/area_learning.rs`.
- Rust tests in `src-tauri/tests/suite/` with a `mod` line; locks from `suite/serial.rs`. Never cargo fmt, never CARGO_TARGET_DIR. Regenerate bindings with `cargo test --test bindings`.
- Theme tokens only; no button label ending in dots; no new setting or button.

## Tasks

### Task 1: the recipe
Files: `autorun/recipe.rs`, `builtin_recipe.json`, `autorun/menu_setup.rs` (`read_closed`), tests `autorun_recipe.rs`, `autorun_menu_setup.rs`, `autorun_close_popups.rs`.
- [ ] Failing tests: a saved recipe with the same `signed_in` and none of the rules gets each; its own rule wins; another application's gets none; the saved file is unchanged; the proposal and editor read the raw file; the built-in validates; `read_closed` reads without a click, opens only to change, and is silent when the control is not there; an area with no value is left alone.
- [ ] Implement 1 and 2, with the fields `error`, `home_ready` and `read_closed` and their checks (`home_ready.within_ms` 1,000 to 60,000).
- [ ] Focused modules and bindings pass; commit.

### Task 2: pop-ups and late home content
Files: `autorun/popups.rs`, new `autorun/home_ready.rs`, `autorun/nav.rs`, `autorun/signin.rs`, `autorun/runner.rs`, `autorun/mod.rs`, `replay.rs`, `report.rs`, `src/screens/AutoRun/` (a badge beside `BuiltBadge`), tests.
- [ ] Failing tests: three error messages in a row all closed and counted; the sixth left and said; a cookie banner still tried once; an action inside the message leaves it; a message over a menu click is closed and the trip arrives; one closed during sign-in, trip or step is on the record, the badge and the report; late content waited for, its absence costing only the limit once and never failing; waited for on both sides; ended at once by an error message; a stop heard.
- [ ] Implement 4 and 5. Focused modules, vitest AutoRun and ui-consistency pass; commit.

### Task 3: areas learn
Files: new `autorun/area_learning.rs`, `autorun/nav.rs` (`reach_module_noted` and its callers), tests `autorun_area_learning.rs`.
- [ ] Failing tests: a grouped-on area reached from a grouped-off account and the reverse; an Admin area reached from an account left in Self Service and the reverse; both unknown and both wrong; what is saved and that it is saved once; a known area makes exactly today's goes; no arrival puts both back and gives the first failure; no side link; a harness failure or stop tries nothing more; the area changed meanwhile is not written; a no-save case lets through only the switch; variants (`PathVariant`) still tried in each go.
- [ ] Implement 3. Focused modules pass; commit.

### Task 4: texts and version
- [ ] Guide `01`, `02`, `04` and the roles where they speak of modes, preferences or pop-ups; `docs-site` (Areas, run review badge); `docs/backlog.html`; changelog 2.5.3-beta.34 for testers; version in the three places and the lock file; `npm run docs:build`; commit.

Then one whole-branch review (Opus), one fix round, full suites, merge, release.

## Review focus
- An error message that IS the thing under test must never be closed: only the one text is listed, and an action or check on it still finds it.
- A wrong lesson: an area that arrives by luck in the wrong side. The address must equal `arrived`, and a later failed trip of a learned area must say what was assumed.
- Two runs teaching one area at once.
- An account shared by several runs: the lease covers the switch and the put-back.
- Time: a project with nothing up must not be slower by more than one look per action.
