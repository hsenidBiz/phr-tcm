# How To Use: Auto Test (Basic and Advanced) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Bring the How To Use page for Auto Test (`docs-site/src/content/auto-run.ts`) up to date with what a normal install shows today, in Basic and in Advanced, then retake and add the screenshots it needs.

**Architecture:** The guide is one `Screen` per app screen (`docs-site/src/types.ts`), built to `src-tauri/help/`. Auto Test stays **one screen, `auto-run`**, regrouped so the Basic view is its own first subsection and every Advanced-only control says so in its text. Shots come from the routes in the content file, captured from the dev app in capture mode with the sample data in `src/dev/demo.ts`. Three sample-data additions make the new shots possible.

**Tech Stack:** TypeScript content files, Vite build of the help site, vitest guards, Playwright capture over WebView2 CDP (`scripts/docs-shots.mjs`).

**Spec:** The owner's request (2026-12-02): document Auto Test's Basic and full views, never name Crystal Reports, the Settings unlock, or anything only that unlock shows (Seeder, Halloween/Christmas themes, games). This plan is the audit that request asked for: the gap list below is the spec the tasks implement.

## Global Constraints

- User-facing text says **Auto Test**, never "Auto Run". Internal ids (`auto-run`, `auto_run`) stay.
- The app's UI word for the simple view is **Basic** (internal name `simple`). Never write "Simple" in guide text.
- The word "advanced" may appear ONLY inside these exact phrases: `Switch to Advanced to edit.`, `Basic and Advanced`, `switch to Advanced`, `**Advanced**` (`docs-site/src/modules.test.ts:161-177`). So a group title can never be "Advanced ..."; say "Not shown in Basic." instead.
- FORBIDDEN anywhere in content source or visible text (`docs-site/src/guard.test.ts:30-50`, plus `/\bdemo\b/i` in visible text and `/demo/i` in the built page and image names): konami, christmas, xmas, unlock, extras, dev panel, demo data, game(s), api_template, save_api_flow, risk-tiered, Test design rules, get_api_flow_progress, crystal report(s), rpt, seeder, in dev / in development.
- Never mention the performance-cycle clean-up ("Cleans up performance cycles", `Remove cycle clean-up`, Leftovers, the Seeder card). It is shown only where the held-back Seeder module is on (`src/screens/AutoRun/ScriptEditor.tsx:173-179,506-523`; `src/lib/modules.ts:30`; `src-tauri/src/modules.rs:289`).
- No em dash (`—`) in any visible text (`guard.test.ts:102-105`).
- Bold (`**Label**`) only for the exact on-screen label; key caps as `[[Ctrl+K]]`. Nothing else is interpreted (`types.ts:4-8`).
- Control ids: kebab-case, unique within the screen, never equal to a group id; every control on this grouped screen names a `group` (`docs-site/src/content.test.ts:83-145`). A shot with more than 12 controls needs groups (already true).
- Every control must have a box on its shot in `positions.json` (written only by the capture script), and every shot an image in both themes at its size x2 (`guard.test.ts:160-219`). No left-over image for a removed shot (`guard.test.ts:166-175`).
- No route may press Save, Start, Send, Import, Confirm or Check sign-in: every shot stops before anything is written.
- "Off means unchanged" (owner rule): describe Basic as hiding things, never as changing or deleting them; Advanced is the full screen.
- Work on a new branch off `main` in its own worktree (`git worktree add ../tcm-guide-auto-test -b docs/guide-auto-test main`). The main checkout is on `feat/pms-seeder-cleanup` with another builder's uncommitted seeder work: never touch, stage or commit those files.
- One build or test command at a time on this machine; never two suites at once. Never set `CARGO_TARGET_DIR`. `npm run docs:dev` starts `tauri dev` (a Rust build): do not start it while another builder runs cargo, and do not start a second vite if the owner's `tauri dev` already holds port 1420.
- Commits with a Bash heredoc: `git commit -F - <<'EOF' ... EOF`, ending with the `Co-Authored-By` line the session gives. Confirm with `git log -1`.
- The changelog (`src/lib/changelog.ts`) is not touched: a guide-only change has no end-user entry unless the owner asks.

## Review Focus

1. A held-back feature leaking into a shot (a Seeder line in the script window, a seasonal decoration, a sidebar row for a held-back module). Expected: none of them in any image. Pinned by Task 6 Step 3 (per-shot visual check list).
2. A shot showing the owner's real data because a command the sample app does not patch answered from the dev profile (plan, sign-in checks, browser limit). Expected: only sample names (`portal.tester`, `#5001`...). Pinned by Task 1's patches and Task 6 Step 3.
3. A locate matching two elements (exact names such as `Settings`, `View script for #5002` in Basic and Advanced shots). Expected: the dry run finds exactly one per control. Pinned by Task 6 Step 2.
4. Text that says "advanced" outside the four allowed phrases, or "Simple". Expected: `modules.test.ts` passes. Pinned by Task 5 Step 2.
5. A Basic shot captured in Advanced because the mode click did not land. Expected: each Basic route waits for `[aria-label="Auto Test mode"] [aria-pressed="true"]` on **Basic** before anything else. Pinned by the routes in Task 3.

---

## 1. Gap list (what the app shows that the guide lacks or says wrongly)

App paths are under `src/` unless noted; guide lines are `docs-site/src/content/auto-run.ts`. The guide page was last edited 2026-11-27 (`e22b1080`); everything after that, and some older things it never covered, are below. (W) = wrong or out of date, (M) = missing.

| # | Gap | App source | Guide |
|---|-----|-----------|-------|
| G1 | (M) **Settings** button in the Auto Test title row (shown in Basic and app Basic mode too) opens **Auto Test settings**: **Browser page size** (Width, Height; 800 x 600 to 3840 x 2160; default 1280 x 720; applies to the next browser; videos use it) and **Browsers at once** (1 to 8, default 5; "Each one uses memory"). | `app/CaseScreens.tsx:107-119`; `screens/AutoRun/AutoRunSettingsDialog.tsx:11-27`; `components/PageSizeSettings.tsx:20,99-141`; `components/BrowserLimitSettings.tsx:14,53-77`; `lib/changelog.ts:69,138` | only an aside at :1041 |
| G2 | (M) **More** > **Execution order**: the order Auto Test uses for this PBI on this machine (Run Tests keeps its own), split into **Batch N (k cases)** with each pause's settings and put-backs; warning "this order needs N pauses; the suggested order needs M"; **Use suggested order** (only once an order is saved), **Save order**. | `screens/AutoRun/index.tsx:1004-1009,1211-1223`; `screens/AutoRun/ExecutionOrderDialog.tsx:119-174` | `more` control :316-319 lists only Import/Clear/Export |
| G3 | (W) Runs follow the saved execution order (else the suggested one), not list order. | `screens/AutoRun/index.tsx:727-755` | :393 "in the order the list shows them" |
| G4 | (W) Unattended runs keep the browser between cases on the same account (after a check it is still signed in) and run a same-account setup there; a case that fails in a carried-over browser runs once more in a fresh one, and that run is the result. Watched runs still open a fresh profile. | `src-tauri/src/autorun/replay.rs:1262-1265`; `src-tauri/src/autorun/setup.rs:429-436`; `lib/changelog.ts:189,244`; `screens/AutoRun/RunPane.tsx:936-939` | tip :1068 "Every case starts in a fresh browser" |
| G5 | (W) Action highlight: a box over the element plus a short label saying what the step does (colour by kind: blue click, green typing/choosing, amber check, grey hover), turning green or red when the step ends; hidden values never shown; always drawn, **Pause before each action** only adds the wait; also in a watched run. | `src-tauri/src/browser/highlight.rs:1-9`; `lib/changelog.ts:67,120,128` | :637 "outlined in purple" |
| G6 | (M) **Keep a video of failed cases** checkbox in the Unattended run window. | `screens/AutoRun/ReplayPane.tsx:432-435` | none |
| G7 | (M) Unattended window details: **Run plan** summary of batches before Start; while running, **Follow the run** after you scroll, steps read **Checking now** / **Not reached**, **Stop** reads **Stopping after this step**. | `screens/AutoRun/ReplayPane.tsx:97-112,357,590-606,677,687` | none |
| G8 | (M) Network pause: **Paused - the company network is unreachable**, "Reconnect the VPN; the run carries on by itself. Gives up in N min.", **Waited m:ss**, **Stop**; Past runs say **N network pauses**; the review lists **Waits for the network**. | `screens/AutoRun/NetworkWaitPanel.tsx`; `index.tsx:1323-1338`; `ReplayPane.tsx:494-500`; `PastRuns.tsx:285-289`; `RunReview.tsx:491-497` | none |
| G9 | (M/W) **Replay to step N** is a button on a failed case in Past runs and in the review (not on a case card), **Advanced** only; the watch window then shows **replaying step x of y** with **Stop replay**, and steps marked **replayed** / **next**. | `PastRuns.tsx:359-371`; `RunReview.tsx:553-565`; `RunPane.tsx:873-891,1010-1011` | only named in the Basic list :203, placed "on a case" |
| G10 | (M) Past runs row labels: **Product bug** (title lists the bugs), **Not checked** notice, page errors, **Flaky** badge and **N flaky** count, filed-bug links **Bug #N**, **proposed X** / **unset**, **Open review** once all confirmed, **for PBI #N** / **for suite ...** on another scope's run, batch headings and **N setup tasks done before this batch**; the Flaky filter. | `PastRuns.tsx:68-72,240-256,273-331,343-358`; `NoticeBadge.tsx`; `ProductBugBadge.tsx`; `FlakyBadge.tsx`; `FiledBugs.tsx` | partial (:686-758) |
| G11 | (M) Review extras: **Raise bug** as its own button; **Clean-up:** failure line; filter note "The filter only changes what is listed..."; flaky note; after sending, **Sent: N results recorded**, **Open the run**, and the skipped list. | `RunReview.tsx:500-504,541-552,568-570,670-703,729-734` | Raise bug only inside `review-case` :778 |
| G12 | (M) Database checks in a script: "Check the database: a row / no row / N rows / at least / at most / <column> is '<value>' / matches", with the query shown read-only under it; needs Database Access and a database for the environment. | `screens/AutoRun/describeAction.ts:755-781`; `ScriptEditor.tsx:746-766`; `lib/changelog.ts:57-58` | none |
| G13 | (M) New checks: colour by name, centred / centred vertically / left-, right-, top-aligned with, scroll an element into view or to the top/bottom, workbook sheet count, text shown at any moment during a step, no message during the step. | `describeAction.ts:274-278,290-293,416-422,520-542,734-744`; `lib/changelog.ts:41` | tips :466-478 predate them |
| G14 | (M) Neutral tags **Covered by the area walk** and **Clean-up** (not counted as unchecked) on the card, the script window and the review. | `screens/AutoRun/unchecked.ts:114-116`; `CaseCard.tsx:567-571`; `ScriptEditor.tsx:906`; `RunReview.tsx:191,646` | none |
| G15 | (M) Card details: **Waits for a repair** tag, **Clean-up guard never fired** section, **Needs records** and **Invented values** lines, assistant-notes contents (Changes, Needs unchanged, Last repair, Checks given up, Page errors...), "No script yet. An assistant writes it." | `CaseCard.tsx:92-118,454-455,542-546,617-628` | partial (:336-347) |
| G16 | (W) The mode text says the one-line card, **Done by Auto Test** and **Assistant notes** are Basic behaviour; the card is the same in both modes, Basic only hides **Run**. | `CaseCard.tsx:229,254,275,516,701` | :204 |
| G17 | (M) Script window in Basic: Runs as / Area as plain text, the Must not save sentence, no **Edit script**, **Copy between environments**, Remove or Before-it-runs adders; footer **Switch to Advanced to edit.** with **Close**. | `ScriptEditor.tsx:355-458,659-685,1170,1211` | one clause :203 |
| G18 | (M) Script window extras: "Repaired N times by an assistant since you last saved. Last reason: ..."; **Precondition changes by an assistant** with **Put back** / **Put back on Save**; **Needed records** with **Remove**. | `ScriptEditor.tsx:461-500,602-624` | none |
| G19 | (M) Setup > Environment row: **Import scripts** (name "Import scripts into this environment") picks a folder; the **Import scripts into <env>** window counts new / already the same / different, offers **Replace those N scripts (the ones here are kept as deleted scripts)**, then **Import**. Shown in Basic too. | `SetupPanel.tsx:747-765`; `ImportScriptsDialog.tsx:83-129` | none |
| G20 | (M) Setup in Basic: Sign-in reads **Ready**; **Release Auto Test browser** stays when the Discovery row is hidden; the header's **Needs attention:** reasons; the panel's note that `/tcm:setup` walks you through it. | `SetupPanel.tsx:383-422,660-667,966-974,1129-1131`; `blocksRun.ts:25-31` | partial |
| G21 | (M) Areas window: modules as headings, each area's clicks and "ends on", **Record and try as**, **Re-record**, **Try**, **Remove**, "saved only if it works again in a fresh browser", **Scripts may open pages by address** switch (not in Basic; off = a script with a navigate step cannot be saved). | `AreasDialog.tsx:372-523` | text only (:873), no shot, switch never a control |
| G22 | (W/M) Accounts window has three tabs: **Accounts**, **Check sign-in** (Walk to, Select all, "N of M ticked", **Check sign-in (N)**, **Cancel check**, last result with date and "(stale)", "Save your changes on the Accounts tab first"), **Proposed** (Search logins, Select all shown, badges **Password set**, **From database**, **Default password**, **Needs a password**). | `AccountsDialog.tsx:550-552,729-860,905-920` | tip :1071 says **Cancel**; no Check sign-in shot |
| G23 | (M) **Playwright is needed** window, once per app start when no Playwright repo is set (in Basic: "Turn Basic mode off in Settings to set one."). | `PlaywrightNeededDialog.tsx:1-8,69-85` | none |
| G24 | (M) Before a PBI or suite is picked: Waiting for you, Assistants and Recordings still show, with "Pick a PBI or a suite in the bar above..."; a suite with no own cases says "Open one of its child suites." | `index.tsx:819-831,1041-1043` | none |
| G25 | (M) Watch window: **Checking the preconditions**, **Going to the area** before step 1. | `RunPane.tsx:944-955,983-988` | none |
| G26 | (W) Basic list of hidden things: Replay to step sits in Past runs and the review; **Settings** stays in Basic. | `PastRuns.tsx:359`; `RunReview.tsx:553`; `CaseScreens.tsx:110-111` | :203, howTo :1082 |

Not documented on purpose: Recent activity (`RecentActivity.tsx` is not rendered anywhere), the Seeder clean-up (held back), the activity strip's look in shots (hidden in capture, `App.tsx:604`).

## 2. Page structure

**Decision: one page, the existing `auto-run` screen, with Basic as its first subsection.** Not two screens, because:

- `docs-site/src/modules.ts:36-40` maps the Auto Test module to exactly `["auto-run"]`, and `modules.test.ts:68` pins it; a second screen means changing the module gate and its tests for no reader gain.
- `types.ts` has no notion of a variant: the unit is a screen, split by `groups` into subsections with their own crops and `#auto-run/<group>` anchors. Basic is a view of the same screen, so it is a group.
- `simple-mode.test.ts` treats app Basic mode as "the guide documents everything and says on each item what Basic hides" (the `HIDDEN` sentence on whole screens). Auto Test is never hidden, so the same pattern applies one level down: each Advanced-only control's `does` starts "Not shown in Basic." and the Basic group says what Basic hides and keeps.
- About 80% of controls are shared; two pages would duplicate them.

Groups, in this order (keep existing ids so anchors survive; new ids marked NEW):

| id | title | summary (house style) |
|----|-------|-----------------------|
| `mode` | Basic and Advanced | Which Auto Test you see: the everyday path, or every tool. |
| `cases` | Choose what to run | (keep) |
| `scripts` | Read a script | What the app does at each step, and the rules the case runs under. Only **Advanced** edits it. |
| `watch` | Run while you watch | Not shown in Basic. The app does the steps; you see them happen and decide the result. |
| `unattended` | Run unattended | (keep) |
| `order` NEW | Choose the run order | The order runs follow, and where they pause to change settings. |
| `runs` | Past runs and reviews | (keep) |
| `setup` | Set up | (keep, add "and how runs reach each area") |
| `settings` NEW | Auto Test settings | The browser page size and how many browsers can be open at once. |
| `assistants` | Assistants at work | (keep) |

Check whether the renderer applies `**...**` in a group `summary` before relying on it (`docs-site/src/render/`); if not, keep summaries plain as above (the word "Advanced" then must not appear in a summary except in "Basic and Advanced").

## 3. Per-section facts

Each bullet is a fact to state, with its source. Wording is the writer's, within the Global Constraints.

### `mode` (Basic and Advanced)
- Rewrite `mode-switch.does` (`auto-run.ts:200-206`): Basic hides the Discovery, Components, Known quirks and Fixtures rows (`blocksRun.ts:25-28`), the sign-in **Record** and **Edit** (`SetupPanel.tsx:644,831`), **More** (`index.tsx:990-992`), **Run** on a card (`index.tsx:810`, `CaseCard.tsx:701`), **Run N selected** (`index.tsx:1119-1132`), **Replay to step** in Past runs and the review (G9), the **Scripts may open pages by address** switch (`AreasDialog.tsx:397`); a script opens to read only (G17). Remove the card sentence (G16).
- Basic keeps: **Settings** (`CaseScreens.tsx:110-117`), **Release Auto Test browser** (`SetupPanel.tsx:966-974`), **Import scripts** on the Environment row (G19), Sign-in reads **Ready** (`SetupPanel.tsx:417-419,818-819`), the divergence question (keep existing sentence).
- A blocked hidden row comes back with the exact note **Shown because a run needs it. Ask the assistant to sort it out, or switch to Advanced.** (`blocksRun.ts:31`); Fixtures never comes back (`blocksRun.ts:27-28`). Note the exact note contains "switch to Advanced" (allowed phrase).
- The switch waits while an unattended run is going: title "Wait for the run that is going to finish before changing mode" (`ModeSwitch.tsx:21-22`). App Basic mode hides the switch and holds Auto Test in Basic (`useAutoRunMode.ts:15-16`, `CaseScreens.tsx:116`).
- New Basic controls (Task 3 shots): `basic-run-unattended`, `basic-view-script`, `basic-sign-in`, `basic-release-browser`, `basic-read-only` (see shot list).
- Update howTo "Switch between Basic and Advanced" (:1079-1085) for G26.

### `cases`
- G15, G14 into `case-details` / `card-steps`; G24 as a tip; keep the rest.
- `run-one` (:376-383) starts "Not shown in Basic."

### `scripts`
- Add to `readable-script` tips: G12 (database check sentence, query shown read-only under it, needs Database Access and a database chosen for the environment, `lib/changelog.ts:57`), G13 (one tip per family, with the sentence forms from `describeAction.ts` quoted in bold, e.g. **Check the page showed no message during the step**), G14.
- New control `database-check` on `auto-run-script` (sample data from Task 1).
- New control `repairs-note`? No: no sample. State G18 in the `readable-script` or `preconditions` tips as prose.
- `show-json`, `script-json`, `back-to-readable`, `save-script`, `remove-precondition`, `runs-as`, `area`, `must-not-save` each start "Not shown in Basic." where Basic replaces them with text (G17), or say what Basic shows instead.
- Fold the **Before it runs** howTo (:1134-1142) note: adders are **Advanced** only (`ScriptEditor.tsx:1211`).

### `watch`
- Group summary says it is not shown in Basic. Add G25 and the replay status lines from G9 to `run-step`/`signed-in`. `run-selected` (:387-395): fix G3, keep "Each case starts in a fresh browser" for watched runs (true: `RunPane.tsx:936-939`).

### `unattended`
- `watch-browser` (:632-638): rewrite per G5. New controls `pause-before` (checkbox **Pause before each action**) and `keep-video` (checkbox **Keep a video of failed cases**) on `auto-run-unattended`.
- `start` (:648-661): add **Follow the run**, **Checking now**/**Not reached**, **Stopping after this step** (G7) and the network pause (G8, prose only; no shot).
- New control `run-plan` (`{ role: "generic"... }` is not a locate shape: use `{ label: "Run plan" }` if Playwright resolves an `aria-label` on a div via getByLabel; otherwise `{ css: '[aria-label="Run plan"]' }`) - confirm in the dry run.
- Replace tip :1068 with G4.

### `order` (NEW)
- Controls on `auto-run-order`: `order-list` (`{ label: "Auto Test execution order" }`, confirm the role of `CaseOrderList` in `src/components/` first and prefer `{ role, name }`), `use-suggested`? Only if the sample plan has `saved: true` (Task 1 sets it so the button shows), `save-order` (`{ role: "button", name: "Save order" }`).
- Facts: G2 and G3; the More item is greyed out until a listed case has a script (`index.tsx:1007`); with cases selected it orders the selection, else every scripted case (`index.tsx:1217-1220`).
- Update `more` (:310-320) to list **Execution order**.

### `runs`
- New control `replay-to-step` on `auto-run-past-runs`: `{ role: "button", name: "Replay to step 2 for case 5002" }` (the sample's failed step; confirm the number in the dry run). Starts "Not shown in Basic."
- New control `raise-bug` on `auto-run-review`: `{ role: "button", name: "Raise bug for case 5002" }`; trim the Raise bug clause from `review-case`.
- Add G10 badges to `run-results`/`retried` tips, G11 to `send`/`accept-all`, G8 lines.
- Keep the Flaky howTo; add the **Flaky** filter button (`PastRuns.tsx:72`).

### `setup`
- New control `import-scripts-env` on `auto-run-setup`: `{ role: "button", name: "Import scripts into this environment" }` (G19).
- New shot `auto-run-areas` with controls `direct-urls` (`{ role: "switch", name: "Scripts may open pages by address" }`, "Not shown in Basic."), `record-as` (`{ role: "combobox", name: "Record and try as" }`), `try-area` (`{ role: "button", name: "Try Profile" }`). Trim `edit-areas.does` to what the row does.
- New shot `auto-run-accounts-check` with controls `walk-to` (`{ role: "combobox", name: "Walk to" }`, confirm the Select's role), `check-select-all` (`{ role: "checkbox", name: "Select all accounts to check" }`), `check-sign-in` (`{ role: "button", nameRe: "^Check sign-in \\(\\d+\\)$" }`). Move the tip at :1071 into these controls; fix **Cancel** to **Cancel check** (G22).
- `proposed` (:974-981): add the search and the four badges; new control `search-proposed` (`{ label: "Search proposed logins" }`) on `auto-run-accounts-proposed`.
- G20 into `setup-summary`/`setup-details`; G23 as a tip.

### `settings` (NEW)
- Shot `auto-run-settings`; controls `page-size` (`{ label: "Width" }`, name "Browser page size"), `browsers-at-once` (`{ label: "Browsers at once" }`). Facts from G1. The Settings button itself is documented in the `page-size` control's text ("**Settings**, at the top right of Auto Test, beside the Basic and Advanced switch"), because its exact name `Settings` may also match the app's own gear (check in the dry run; if it is unique, add a `settings-button` control on `auto-run-cases` instead).
- `assistants-own-browser` (:1041) and `docs-site/src/content/settings.ts:156` already point here: keep them consistent ("five by default").

### Related pages (check, change only if wrong)
- `settings.ts:135,156`, `getting-started.ts:84-87,106`, `search-suites.ts:166-169`, `ai-tools.ts:82-84,223-239`, `run-tests.ts:127` (its own Execution order: make sure neither page implies they share an order), `api-templates.ts` (fixtures), `playwright.ts:4,21-28`. No change is expected; record "checked" in the commit message.

## 4. Shot list

Sizes: 1440 x 900 unless TALL (1440 x 1100, the existing `TALL` const). Every route starts `NAV, READY` as the file does. Basic routes add, right after `READY`:
`{ click: { role: "button", name: "Basic" } }, { waitFor: { css: '[aria-label="Auto Test mode"] [aria-pressed="true"]' } }`.
The capture script reloads the app before every shot (`scripts/docs-shots.mjs:561-567`) and the sample app keeps the mode in memory (`src/dev/demo.ts:1120-1149`), so every shot starts in Advanced.

### New (7)

| id | group | route after NAV, READY | size | controls to place | sample data |
|----|-------|------------------------|------|-------------------|-------------|
| `auto-run-basic-cases` | mode | Basic; `...OPEN_CARD(5002)`; `...PICK_TWO` | TALL | `basic-view-script` (`View script for #5002`), `basic-run-unattended` (`nameRe ^Run \d+ unattended$`) | existing |
| `auto-run-basic-setup` | mode | Basic; click `Show setup details`; waitFor `Edit site address` | TALL | `basic-sign-in` (`{ role: "group", name: "Sign-in" }`), `basic-release-browser` (`{ role: "button", name: "Release Auto Test browser" }`) | existing |
| `auto-run-basic-script` | mode | Basic; `...OPEN_CARD(5003)`; click `View script for #5003`; waitFor `{ region "Step 1" }` | 900 | `basic-read-only` (`{ text: "Switch to Advanced to edit." }`) | existing |
| `auto-run-settings` | settings | click `{ role: "button", name: "Settings" }` (verify unique); waitFor `{ role: "heading", name: "Auto Test settings" }` | 900 | `page-size`, `browsers-at-once` | `getAutorunBrowsers` is unpatched: reads the dev profile (a number only). Acceptable; patch to `5` if the dev value is not the default |
| `auto-run-order` | order | click `More`; click `{ role: "menuitem", name: "Execution order" }`; waitFor `Save order` | 900 | `order-list`, `use-suggested`, `save-order` | ADD: `autoRunPlan` patch (Task 1) |
| `auto-run-areas` | setup | `...TO_SETUP` steps; click `Edit areas`; waitFor `{ role: "switch", name: "Scripts may open pages by address" }` | 900 | `direct-urls`, `record-as`, `try-area` | existing (`demo.ts:590-595`) |
| `auto-run-accounts-check` | setup | `...TO_SETUP`; click `Edit accounts`; waitFor `Save accounts`; click `{ role: "tab", name: "Check sign-in" }`; waitFor `{ role: "combobox", name: "Walk to" }` | 900 | `walk-to`, `check-select-all`, `check-sign-in` | ADD: `autoRunSignInChecks` patch (Task 1) |

### Retake (7)

| id | why | new controls | sample data |
|----|-----|-------------|-------------|
| `auto-run-script` | database check line appears in #5003 | `database-check` (`{ text: "Check the database: status is 'Locked'" }`) | ADD: action on #5003 (Task 1) |
| `auto-run-script-json` | #5003's JSON changes | none | same |
| `auto-run-past-runs` | place Replay to step | `replay-to-step` | existing |
| `auto-run-review` | place Raise bug | `raise-bug` | existing |
| `auto-run-setup` | place Import scripts | `import-scripts-env` | existing |
| `auto-run-unattended` | place two checkboxes; the Run plan now shows | `pause-before`, `keep-video`, `run-plan` | `autoRunPlan` patch |
| `auto-run-accounts-proposed` | place the search | `search-proposed` | existing |

Not retaken: `auto-run-cases`, `-mode`, `-selected`, `-script-setup`, `-watch` (a single run takes no plan: `index.tsx:778-779`), `-recordings`, `-video-player`, `-setup-end`, `-site-address`, `-accounts`, `-assistants`. If the dry run shows any of them changed by Task 1's data, add it to the `--only` list.

Total: 14 shots (7 new, 7 retaken), 2 images each.

## 5. Commands (from CLAUDE.md "Help site (How To Use)")

1. Close any `tauri dev` you started; if the owner's own is on port 1420, stop and ask.
2. `npm run docs:dev` (background; leave the app signed out).
3. `npm run docs:shots -- --dry-run` (light theme, walks every route, finds every control, writes nothing).
4. `npm run docs:shots -- --only auto-run-basic-cases,auto-run-basic-setup,auto-run-basic-script,auto-run-settings,auto-run-order,auto-run-areas,auto-run-accounts-check,auto-run-script,auto-run-script-json,auto-run-past-runs,auto-run-review,auto-run-setup,auto-run-unattended,auto-run-accounts-proposed`
5. If interrupted: `npm run docs:shots -- --restore` with the app open.
6. Stop `docs:dev` by its PID or port, never by image name (`v2.exe` is shared with the installed app).
7. `npm run docs:build`
8. Commit the content, `positions.json`, the shots in `docs-site/shots/{light,dark}/` and the built `src-tauri/help/` together.

Tests that must pass (one at a time): `npx vitest run docs-site` (guard, content, help-site, simple-mode, modules, built), `npx vitest run scripts` (capture-script tests), `npx vitest run tests/dev` (demo coverage and capture), `npx tsc --noEmit`, then `npm test` once. No cargo: nothing in Rust changes.

## 6. Risk list

| Risk | How it could leak | Avoid |
|------|-------------------|-------|
| Seeder clean-up line in the script window | A sample script with `cleanup: ["pms_cycles"]`, or the Seeder module on in capture | Never add `cleanup` to sample scripts. Capture reports every module but `UNLOCK_ONLY_MODULES` (`src/lib/modules.ts:30-34`; `src/dev/demo.ts:51-56,1162`). Check `auto-run-script`/`-basic-script` images for "performance cycles". |
| Christmas theme, lights, tree, snow | Season window opens 7 Dec (`src/lib/season.ts:36-46`); today is 2 Dec | Capture mode blocks the season switch (`season.ts:144`), the theme list (`theme.ts:43,54`), snow (`components/SnowLayer.tsx:20`, `SnowSetting.tsx:18`) and the decor renders only under that theme. Capture before 7 Dec if possible anyway, and look at every image's edges and the PBI bar for lights or snow. |
| Halloween theme | Gated; the dev profile may hold it as the picked theme | The capture pass sets the theme itself (`passStorage`); still inspect the dark set. |
| Held-back module rows in the sidebar or Modules | Every shot shows the sidebar | Same capture rule as above; check no Crystal Reports or Seeder row in any new image. Do not retake Settings shots (its spare-cards list includes the hidden card, `src/screens/Settings.tsx:99`). |
| Owner's real data in a shot | Unpatched commands read the dev profile: `autoRunPlan`, `autoRunSignInChecks`, `getAutorunBrowsers` | Task 1 patches the first two; inspect the third. Only sample names may appear. |
| Report and AI tool lists | Crystal Reports and seeder tools exist in `src/lib/mcpTools.ts:355-382`, gated by module | Not on this page; do not add AI Bridge shots in this work. |
| Words | Copy naming hidden features, "Simple", stray "advanced", em dash | Global Constraints; guard and modules tests (Task 5). |
| A route that writes | Clicking Save order, Check sign-in, Import, Start | Routes stop before them (all listed routes do). |

---

## Tasks

### Task 1: Sample data for the new shots

**Files:**
- Modify: `src/dev/demo.ts:368-375` (script #5003, step 2), and the patch object (four-space keys, near `:1861-2072`)
- Test: `tests/dev/demoCoverage.test.ts`, `tests/dev/demoCapture.test.ts` (existing)

**Interfaces:**
- Produces: #5003 step 2 ends with `{ kind: "expect_database", sql: "SELECT status FROM users WHERE email = 'locked.user@example.test'", column: "status", equals: "Locked" }`, which reads **Check the database: status is 'Locked'** (`describeAction.ts:772-781`).
- Produces: `autoRunPlan` patch with the same parameters as `commands.autoRunPlan` (see `src/screens/AutoRun/plan.ts:22`) returning `ok(PlanView)`: for 2+ ids, `order` = ids, `phases` = first id alone then the rest, one `Pause` `{ batch: 2, before_case_id: <second id>, set: [["Approval workflow", "OFF"]], names: [], changed_by: [] }`, `counts: null`, `saved: true`; for one id, one phase and no pauses.
- Produces: `autoRunSignInChecks` patch returning the empty value of its binding's result type.

- [ ] **Step 1:** Create the worktree and branch (Global Constraints), junction `node_modules` from the main checkout.
- [ ] **Step 2:** Add the action and the two patches.
- [ ] **Step 3:** Run `npx vitest run tests/dev` then `npx tsc --noEmit`. Expected: pass.
- [ ] **Step 4:** Commit `feat(v2): sample data for the Auto Test guide shots`.

### Task 2: Restructure groups and fix wrong text

**Files:** Modify `docs-site/src/content/auto-run.ts` (header comment :1-15, groups :183-192, controls named in Section 3, tips :1063-1076, howTos :1077-1159).

- [ ] **Step 1:** Add groups `order` and `settings`, retitle `scripts`, set `watch` summary (Section 2).
- [ ] **Step 2:** Fix the (W) gaps: G3 (:393), G4 (:1068), G5 (:637), G16 and G26 (:200-206, :1079-1085), G22 (:1071 Cancel check).
- [ ] **Step 3:** Run `npx vitest run docs-site/src/content.test.ts docs-site/src/modules.test.ts docs-site/src/simple-mode.test.ts`. Expected: pass (positions test still passes: no new control yet).
- [ ] **Step 4:** Commit `docs(v2): Auto Test guide follows the run order, sign-in reuse and step marks`.

### Task 3: New shots and controls in content

**Files:** Modify `docs-site/src/content/auto-run.ts`.

- [ ] **Step 1:** Add the 7 new shots of Section 4 with their routes and alt text (alt says what is on screen, no hidden feature).
- [ ] **Step 2:** Add every new control of Sections 3 and 4 with `group`, `locate`, `name`, `does`; Advanced-only ones start "Not shown in Basic.".
- [ ] **Step 3:** Add the (M) facts G1-G2, G6-G15, G17-G21, G23-G25 to the controls and tips named in Section 3.
- [ ] **Step 4:** Run `npm run docs:shots -- --validate`. Expected: content valid; positions problems name only the new controls and shots (they get boxes in Task 6).
- [ ] **Step 5:** Commit `docs(v2): Auto Test guide documents Basic, the run order, settings and the new checks`.

### Task 4: Related pages check

**Files:** read `settings.ts`, `getting-started.ts`, `search-suites.ts`, `ai-tools.ts`, `run-tests.ts`, `playwright.ts`, `api-templates.ts` under `docs-site/src/content/`.

- [ ] **Step 1:** Fix only statements that contradict Section 1 (expected: none; `settings.ts:156` must still match G1).
- [ ] **Step 2:** If anything changed, run `npx vitest run docs-site` and commit `docs(v2): related guide pages agree with Auto Test`.

### Task 5: House-style gate

- [ ] **Step 1:** `npx vitest run docs-site/src/guard.test.ts -t "help content words"`. Expected: pass (no forbidden word, no em dash).
- [ ] **Step 2:** `npx vitest run docs-site/src/modules.test.ts`. Expected: pass (no stray "advanced").
- [ ] **Step 3:** Grep the content file for `Simple`, `Auto Run`, `seeder`, `cycle clean`. Expected: no hits in visible strings.

### Task 6: Capture, build, verify

- [ ] **Step 1:** Section 5 steps 1-2.
- [ ] **Step 2:** `npm run docs:shots -- --dry-run`. Expected: every route walks, every control found once. Fix locates it names (exact `Settings`, `Run plan`, `order-list`, `walk-to`, the replay step number).
- [ ] **Step 3:** Section 5 step 4. Then open each of the 28 new images and check: sample names only; no "performance cycles", no Seeder or Crystal Reports text or sidebar row; no lights, tree or snow; Basic shots show **Basic** pressed and no **Run**/**More**.
- [ ] **Step 4:** Section 5 steps 6-7.
- [ ] **Step 5:** Run the tests of Section 5 in order. Expected: all pass, including `guard.test.ts` "the built page is up to date" and "no image is left over".
- [ ] **Step 6:** Update `docs/backlog.html` (owner rule: keep the open-items list current), then commit content, shots, `positions.json`, `src-tauri/help/` and the backlog together: `docs(v2): How To Use shots for Auto Test Basic and Advanced`. Confirm with `git log -1`. Do not push or merge without the owner.
