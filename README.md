# Azure DevOps Test Case Manager

A Windows desktop app for writing, importing, editing and running Azure
DevOps test cases against a Product Backlog Item (PBI). A Work Manager
board for your work items and pull requests sits in the same window.

Built with Tauri 2, Rust and React with TypeScript. You sign in with your
own Microsoft account. The app ships as a Velopack installer and updates
on launch.

Internal tool. The version lives in three places: src-tauri/tauri.conf.json,
src-tauri/Cargo.toml and src/lib/changelog.ts. The release script refuses
to ship unless all three agree.

---

## What the app does

Pick a PBI in the context bar - from any project: with Treat all projects
as one on (the default) every project shows together, and the organization
picker shows only when you have more than one. Turn it off in Settings,
General, to pick one project at a time. Every screen scopes to your
choice. The Rust core detects the area and iteration paths
and the PBI's requirement-based test suite, so cases you create appear in
the board's test count.

### Manual Entry
- Write one test case: title, tags, automation status, module,
  preconditions and ordered steps (action and expected result) in a
  numbered step grid.
- Module is a dropdown fed by your organization's picklist. Free entry
  applies when none is configured. Tags autocomplete from the tags your
  project already uses.

### Import Test Cases
- JSON is the import and export format. Export JSON writes the same file
  you import, so an AI assistant edits the same shape you read. A kept id
  updates a work item. A blank id creates a new case.
- Queue cases before writing: View in browser opens an HTML report, Remove
  all clears the queue, and each row has a remove action. To keep or share
  the cases, hand around the JSON file itself.
- Edit queued cases in place. Every queued row opens the same form as the
  case editor and saves back into the queue. A kept id still updates the
  work item on submit.
- Before you write, the review gate shows a diff for every queued item.
  Creates carry a New badge. Updates show each field old and new, with
  word-level diffs per step. No-op updates are flagged. The diff shows as
  soon as the queue holds an update, before you press Review.
- Writing takes two steps. The confirm button spells out create X and
  update Y. A final warning spotlights the target PBI in the context bar
  before anything is sent. Cancel stops the batch after the current chunk.
- Uploads go to Azure DevOps in batches of 25, each new case linked to the
  PBI in the same call. Two hundred cases take seconds. A case Azure
  DevOps rejects stays in the queue with the server's own message.
- If no test suite exists for the PBI and the app fails to create one, a
  message names the plan and explains what to do.
- Comments sync both ways between the file and View Test Cases, keyed by
  case id.

### Update Test Cases
- Pull a PBI's linked cases. Click to select, ctrl or cmd click to toggle,
  shift click for a range.
- A search box filters by title, id or tag. The header shows matched and
  total counts.
- Bulk edit the selected cases: status, module, tags (add or replace) and
  preconditions. Titles and steps are never touched.
- Group by title, refresh, and view or export the selection. Expanded and
  collapsed groups are remembered.

### View Test Cases
- A read-focused list of the PBI's cases with selection, search and View
  in browser for the chosen subset.
- Per-case comments are saved on your machine, per organization. Nothing
  is written to Azure DevOps. A chip marks commented cases.
- The browser report includes a comment box under each case. Comments
  autosave back into the app while the report is open.

### Run Tests and the Runner
- A read-only overview table tinted by last outcome. Filter by name, id or
  outcome. Group by title. Select all with the button or ctrl A. Outcomes
  are recorded only through the runner.
- The History column shows each case's last five outcomes as coloured
  dots, in the table and in the runner.
- Rows expand in place to show steps and, for failures, the latest result
  comment and linked bugs.
- Refresh reloads outcomes and history. Shift click Refresh to detect the
  suite again.
- Execution report: select cases and build a shareable HTML summary with
  pass rate, outcome bar and failure details, opened in your browser.
- Select rows and open the compact always-on-top runner. Mark Passed,
  Failed, Blocked or Not Applicable per step and overall. Snip a region,
  paste a screenshot or attach a file. File a Bug from a failure. Submit
  as a new test run under the existing plan.

### Search Suites
- The plan's suite folder tree with a search box which prunes and expands
  matches.
- View any suite or folder as an HTML report, generate an execution
  report, or hand a folder's cases to Update or Run.
- Plan scans run concurrently and are cached for the session.
- The Manage chip on a suite jumps straight to it in Suite Management.

### Suite Management
- One table per test plan, with every suite and its cases listed
  underneath.
- Tick cases and drag any ticked row to move the whole selection together,
  keeping its order; drag an unticked row to move it alone. Move up / Move
  down do the same, one step at a time, for keyboard use.
- Group by title arranges the cases into contiguous groups by their title,
  each with its own header; a header ticks and drags its whole group like
  any other block. A-Z groups (shown while grouping is on) puts the groups
  in alphabetical order, cases keeping their order inside each one.
  Anything ungrouped trails behind as its own group.
- Apply order from files takes several files at once: a dialog lists them,
  each placing as many of this suite's cases as it names; drag the files
  (or use the arrows) into the order their blocks should take. A file that
  places none of this suite's cases is flagged rather than refused, and a
  case named in two files goes with the first. Applying arranges the list
  on screen — Apply order still has to be pressed to save it.
- Apply order and Reset stay reachable in a sticky bar at the bottom of a
  long suite, so you don't have to scroll back up after dragging.
- Select cases and copy them into another suite, or into a new static
  suite created on the spot. New test suite is hidden only when Azure
  DevOps explicitly says you may not manage suites there — if the check
  itself fails, the button stays and the create call is what tells you.
- Picking a PBI narrows the view down to that PBI's own test plan.

### AI Bridge
- The app runs a local bridge while you are signed in. Coding assistants
  such as Claude Code, VS Code, Cursor and Windsurf register the app as an MCP server
  per repository and read the same live rules the importer uses.
- Tools: find a PBI, read a PBI's cases, read the project's tags, search
  and read the wiki (finding PBIs, test suites and wiki pages looks across
  every project while Treat all projects as one is on), check spec coverage, optimise a draft into a run
  sheet, validate a draft with the real importer, and read the run
  failures a tester recorded.
- A writing guide tells the assistant the exact field contract, the
  allowed module values, the tags in use and the writing style test cases
  follow: short active sentences, exact values, no em dashes.
- A badge beside the tab title shows whether the bridge is running.
- The app's own database tools let an assistant check real data instead
  of guessing: `db_lookup` finds the tables
  and columns behind a topic (or lists one named table's full column
  list), and `db_query` runs a single SQL statement and reads back the
  result. Change the connection in the app and it reaches an assistant on
  its next call - the app pushes the change straight to its own bridge,
  there is no tool config file to keep in step.
- No tool config holds a database login: the login stays in Windows
  Credential Manager and the app's own tools use it from there. A
  separate database server that earlier versions could register beside
  the app is removed from a tool's config by itself the next time the AI
  Bridge tab scans the tools, and the removal is written to the app log.
- The app runs `sqlcmd` itself to reach the database - it is not bundled,
  so the app looks for it on PATH, in the ODBC 17/18 client tools
  folders, and in `C:\Program Files\sqlcmd`, and says so plainly when
  none of those has it.
- Reading and writing are two separate decisions. The Database Access
  module being on turns the two tools on at all - SELECT only - with no
  switch of their own on the AI Bridge tab (the same holds for every
  module's tools). The create/update/delete switch there is off by
  default, greyed out unless
  the chosen connection is a dev login one (a user ending in
  `_devlogin`), and a write still needs both: that switch on AND that
  connection, or it is refused.
- Every statement is classified before it is allowed anywhere near
  sqlcmd. DROP, TRUNCATE, ALTER, CREATE, EXEC, a backup or a restore, and
  anything that reaches another server or process (OPENROWSET,
  OPENQUERY, OPENDATASOURCE) are refused outright, on every connection,
  no exceptions. A result is capped at 200 rows and 60,000 characters,
  and a statement gets 30 seconds before it is stopped.
- Every statement the assistant sends is logged - whether it ran or was
  refused, a write kept whole and a read shortened - and never with
  credentials. The password reaches `sqlcmd` through its own
  `SQLCMDPASSWORD` environment variable rather than a command-line
  argument, so it does not appear in this machine's process list. That is
  not the same as saying nothing else in your Windows session can read it:
  the saved login sits in your own Credential Manager, so anything running
  as your Windows account can read it.

### Work Manager
- A To Do, In Progress and Done board of your work items, or a team's,
  with drag and drop between columns and a Hide Done toggle. A This
  sprint filter appears when you pick an area.
- Moves are checked against what Azure DevOps saved. If a rule blocks a
  transition, the card rolls back and the rule message shows.
- Opening a card shows a full-window editor laid out like Azure DevOps:
  title, State, Assigned and Activity on top, description and discussion
  on the left, Planning and Classification on the right. Save writes only
  the fields you touched.
- Every process tab comes from your organization's own process layout.
  Text, HTML and picklist fields are editable.
- Rich text renders as markdown with GFM tables and inline attached
  images. Comments support markdown, and you edit your own comments in
  place.
- Pull Requests lists your PRs and the ones waiting for your review, with
  conflicts and unresolved comments called out.
- With Treat all projects as one on, the board, Pull Requests, mentions,
  assigned work and the notification bell cover every project; an item
  names its project when more than one is shown, and a change is written
  to the item's own project.
- A notification bell collects what happened while you were away: new
  assignments, PRs with conflicts or comments to resolve, and PRs waiting
  for your review. Opening the bell marks everything read.

### Modules
- Core is always on: test cases, suites, runs and the board. The rest of
  the app is split into optional modules, chosen per machine on the Modules
  page (Settings, General, Modules): Database Access, Writing Style, Auto
  Run, API Templates and Playwright.
- Modules form a tree. Auto Test needs Database Access, and API Templates and
  Playwright need Auto Test. A module whose parent is off shows Locked;
  switching a module off switches off everything under it.
- Off only hides. Scripts, runs, templates and settings stay on this
  computer for when the module comes back, and a module's assistant tools
  appear and disappear with it.

### Auto Test
- The app drives a real browser (Edge or Chrome, over the DevTools
  protocol) through a test case's steps from a script, either with you
  watching and deciding each result or unattended while you work on
  something else. An assistant writes the scripts, from the live site,
  through the AI Bridge tools.
- Setup holds the site address for each environment, the sign-in, your test
  accounts, the areas of the site and the files scripts upload. A script
  names an account by key and never carries a login.
- Results stay on this computer until you review a run and send what you
  confirm to Azure DevOps. Past runs keep every run for review.
- A script's precondition can run an API template to build the data a case
  needs. A case whose setup cannot run is Blocked, not Failed.

### API Templates
- A template is a recipe for creating or changing test data through the
  site's own requests: create a user, lock an account, add an address. An
  assistant builds each one from the application's code. A template that
  is new or imported shows as Unconfirmed until it has worked on the
  active environment, and each environment confirms it separately.
- The screen lists templates by module with what each does and when it
  last ran, shows their parameters, requests and run history, and lets you
  read and remove them. Flows chain templates in the order the application
  allows; fixtures are the drafts a setup builds data from.

### Playwright
- Points the app at your clone of the team's Playwright repo: an overview of
  what the repo holds, a runner for its tests (hidden, shown or debug, with
  a count check before a run, live output and past reports), management of
  the repo's test accounts, and Sync, which updates the specs the repo
  already has from the Auto Test scripts that changed. It adds no new tests
  there.
- It also opens the team's new Playwright repo beside the current one: pick
  an environment, then run that repo's tests, read the reports the app keeps,
  and see under Coverage which test cases have an automated test. New tests
  go there: Export to Playwright writes a hand-over file for each case and
  gives a prompt for Claude Code, which writes the test, and its Sync says
  which tests fell behind their script. Accounts works with the current repo
  only.
- The app runs only the repo's own commands inside the clone. It never
  commits, pulls or pushes.

### Appearance
- Themes: Light, Slate, Midnight, Graphite, Ocean, Onyx and System. Accent
  presets sit on top.
- App-matched scrollbars, a startup splash, a collapsible icon sidebar,
  frameless window chrome, a Ctrl K command palette, Ctrl plus a number for
  the sidebar tabs in order and Ctrl Shift M for Work Manager.
- An animated sign-in screen. Tab bodies fade in on switch. A guided tour
  covers every tab.

### Settings
- Theme, accent and request rate. Backup and restore of app data. Modules
  (see above).
- Treat all projects as one (General, on by default): PBIs, test suites,
  the board and pull requests span every project, and new test cases go to
  the PBI's own project. While it is on and the organization has several
  projects, a Home project picker sets the project that Auto Test, API
  Templates and Playwright use. A new install takes its home project from
  the only project, the one that already has Auto Test files, or the first
  PBI you pick.
- The changelog, the app's own log, Copy log, Open log folder and Report
  a bug. Report a bug opens a prefilled GitHub issue with your log
  attached. Organization, project and work item names are removed from
  the log first.
- Keep running in the tray when closed (on by default): closing the
  window leaves the app running in the notification area so your AI
  assistant's tools stay available; click the tray icon to reopen the
  window, or right-click it and choose Quit to close the app for good.
  Start with Windows (off by default) starts the app in the tray when you
  sign in, without opening its window.
- Download beta builds (off by default): the app also installs beta
  builds, which bring new features sooner. Turn it off and a beta build
  stays until the next stable release arrives.

---

## Security model

The app talks to Azure DevOps with your credentials, so the rules below
are enforced in code and by tests.

- One DELETE, and only one. Every file in the Rust client fails the build
  if it issues a DELETE, with one exception: src/ado/deletion.rs deletes a
  Test Case through the Test Management API. Azure DevOps offers no
  recoverable deletion for test artifacts, so this removes the case and
  its run history for good, and the dialog says so before you proceed.
  The delete is permission-gated and fails closed. Plans, suites, runs,
  attachments, comments, board items and pull requests are never removed.
- One PUT, and only one home for it. src/ado/wiki_write.rs writes the skill
  runtime's own wiki pages (only under a feature's Test Analysis / Test Design)
  and attachments, with If-Match from the version read, after your yes; every
  other file fails the build if it issues a PUT.
- The token never crosses the IPC boundary. Your Microsoft access token
  lives in Rust memory for the session. The app never returns a token to
  the web layer or logs one, and never writes the access token anywhere.
  With Stay signed in on (the default), the refresh token is kept in
  Windows Credential Manager, encrypted to your Windows account, and
  nowhere else. Sign out, or turning the setting off, removes it. A test
  fails the build if a token-shaped field appears in the generated
  bindings.
- Windows Credential Manager holds the refresh token, the database
  logins and each environment's default password. A database password
  never reaches the web layer, only whether one is saved. The exception is
  Auto Test's test-account passwords: they are saved in a plain JSON file
  beside your scripts, on this machine, so every tester can run the same
  scripts with their own logins, and the Accounts dialog receives them
  through one IPC call. Proposed accounts keep the passwords read from the
  database in a plain JSON proposals file until you accept or dismiss
  them. They are never logged.
- Confirm before every write. A review gate precedes any create or update.
  Reads happen freely.
- Rate-limited writes. A pacer spaces writes to the budget you set, and
  every request, reads included, slows down whenever Azure DevOps asks.
  A read that fails on a dropped connection, a 500/502/503/504 or a short
  429 is tried again (three tries in all); a write is never sent twice.
- Blank fields never wipe data. An update skips fields left blank.
- Comments and reviewer notes stay in the app and in your files. The app
  never sends them to Azure DevOps.

## Authentication

Interactive MSAL with PKCE through your system browser, using the Azure
CLI public client. No Personal Access Token and no app registration. The
token refreshes silently. A 401 in the middle of a batch prompts you to
sign in again and resumes the in-flight item.

Stay signed in (Settings → General, on by default) keeps the sign-in
between launches, so a launch goes straight into the app while Microsoft
still accepts it. When it no longer does - about 90 days unused, a
password change, revoked sessions, a sign-in policy that needs you - the
kept sign-in is removed and the browser opens as before. An offline launch
keeps it for next time. Sign out removes it, and the next sign-in asks
which account to use.

---

## Install and update

The app ships as a Velopack installer and updates from this repository's
GitHub Releases. Install once. New versions apply on launch. End users
need no toolchain.

## Develop

```sh
npm install
npm run tauri dev        # run the app (Rust + Vite HMR)

npm test                 # vitest (frontend; tests are in tests/, mirroring src/)
npx tsc --noEmit         # typecheck
npm run build            # type-check + Vite build
cargo test --tests       # Rust (run inside src-tauri/)
npm run docs:build       # build docs-site/ into src-tauri/help/ (the How To Use site)
```

### Continuous integration

`.github/workflows/ci.yml` runs on every push and pull request to `main` of
`hsenidBiz/phr-tcm` (the job is skipped in other copies of the repository),
and by hand from the Actions tab, on a Windows runner (some Rust tests need
Windows). It runs `npx tsc --noEmit`, `npm test`, `npm run build` and
`cargo test --tests`, then fails if `src/bindings.ts` is not what the Rust
now generates. A newer push on the same branch cancels the older run. The
tests marked `#[ignore]` need a real Edge browser or the network and are
not run there; run them on purpose with `cargo test --test suite <module>:: -- --ignored`.

### Dev-only features

`npm run tauri dev` runs the developer version. The title bar shows DEV
and a Developer Panel offers debugging tools: context dump, query cache
refetch and drop, storage clearing, UI triggers and forced failures.
Dev-only code gates on `import.meta.env.DEV` in the frontend and
`#[cfg(debug_assertions)]` in Rust. Both are compile-time constants, so
`tauri build` removes them. Released binaries carry no trace. Put new
debugging tools behind the same gates.

A development build runs beside the installed app. It has its own identity
(`src-tauri/src/dev_identity.rs`): the bundle identifier with `.dev` appended,
which gives it its own settings, cache, Auto Test data, accounts, logs, guide
folder, browser profile and single-instance lock; its own Windows Credential
Manager entries, so a dev sign-in never reads or replaces the installed app's
saved session or database logins; its own handshake file for the AI tools'
proxy; its own Start with Windows entry; and `(dev)` on the window title. A
release build is unchanged. A dev build does not change the AI tools'
settings (register, remove, auto-approve, commands, agents), which live in the
home folder under names the installed app shares; do that in the installed app.
A dev build starts with no data and no sign-in of
its own.

Rust tests live in `src-tauri/tests/` as integration targets. A Windows
manifest quirk crashes tauri-linked unit-test binaries. They are one
binary, `src-tauri/tests/suite/` (one module per file, listed in its
`main.rs`), because every separate test binary is another full link of
the crate and Tauri. Add a test file there, not directly under `tests/`.
Run one module with `cargo test --test suite <module>::`.

`src/bindings.ts` is generated by `cargo test --test bindings`. Change the
Rust and regenerate. Never edit the file by hand.

## Build and release

```powershell
# gates (cargo test + vitest + production build), pushes source FIRST,
# builds, packs with Velopack, publishes to the releases repo:
.\scripts\release-v2.ps1 -Version X.Y.Z
```

Add an entry to `src/lib/changelog.ts` before you run the script. The
post-update What's new dialog only opens when an entry newer than the
last-seen version exists.

Running the script with a version like `X.Y.Z-beta.N` instead publishes a
GitHub prerelease. Only installs with Download beta builds turned on in
Settings receive it.

The How To Use guide (`how-to-use.json` and `how-to-use.zip`) is uploaded
to the phr-tcm release right after the app; if that upload fails, running
just `.\scripts\publish-guide.ps1 -Version X.Y.Z` repeats it.

---

## Architecture

Rust owns I/O, secrets and wire formats. TypeScript owns everything you
see.

```
src-tauri/                  Rust core
  src/
    lib.rs                  Crate root: module tree, specta builder, app wiring
    commands/               The IPC surface, one thin module per domain
                            (auth, discovery, queue, cases, testplan, runs,
                            bugs, board, autorun, api_templates, modules,
                            environments, ai_tools, misc, ...)
    events.rs               Typed tauri-specta events
    state.rs                Managed state and the shared token-refresh helper
    ado/                    Azure DevOps REST client (GET, POST, PATCH,
                            $batch): transport, endpoints, throttle.
                            deletion.rs is the one audited DELETE
    ado_testplan/           Test plans and suites, runs and results, history
    work_board/             Board pipeline, item detail, process layout
    import_parser/          Parsing (golden-tested), exports, HTML report
    ai_bridge/, mcp/        The local bridge and the MCP server the
                            assistants talk to
    db/                     Database Access: sqlcmd, statement guard, logins
    modules.rs              The optional modules and their tree
    autorun/, browser/      Auto Test: scripts, runs, accounts; the browser
                            driver (DevTools protocol)
    api_templates/          API Templates: recipes, fixtures, flows
    pw_repo/, pw_export/    Playwright: the repo's runner and accounts;
                            export and sync of Auto Test scripts
    cache/                  The on-disk cache (data that survives a restart)
    auth.rs                 MSAL PKCE loopback sign-in and in-memory token
    saved_session.rs        Stay signed in: the refresh token kept in
                            Windows Credential Manager
    steps_xml.rs            Steps XML build and parse (golden-tested)
    model.rs                TestCase and Step domain types
    updater/mod.rs          Velopack auto-update
  tests/suite/              Integration tests, one binary (wiremock and
                            golden vectors)
  tests/bindings.rs         Generates src/bindings.ts

src/                        React and TypeScript frontend
  App.tsx                   Shell: title bar, sidebar, context bar, routing
  bindings.ts               Generated typed IPC (tauri-specta)
  screens/                  ManualEntry, ImportFile, ExistingCases,
                            ManageCases, ViewCases, RunPanel, RunnerWindow,
                            Suites, AiBridge, AutoRun, ApiTemplates,
                            Playwright, Modules, WorkBoard, PrPanel,
                            Settings
  components/               TitleBar, Sidebar, ContextBar, PbiPicker,
                            QueueSection, NotificationBell, ErrorBoundary,
                            ui/ (calendar, datefield, button, input, select)
  lib/                      theme, grouping, ipc, notifications, changelog
```

- Typed IPC and events through tauri-specta. Progress streams over typed
  events such as SuiteScanProgress and SubmitProgress.
- TanStack Query holds all server state. No hand-rolled loading flags.
- Tailwind v4 with CSS-variable design tokens. Themes are token sets keyed
  off data-theme and data-accent on the html element. A consistency test
  fails the build on a hardcoded colour.
- Six controls come from XiodUI (`xiod-ui`, pinned to exactly 1.0.3): the
  checkbox, text area, the date picker's calendar, the command palette
  list, keyboard-key hints and toasts. Each sits behind the app's own
  wrapper in `src/components/ui/` (toasts through `src/lib/toast.ts`), and
  its colours are the app's tokens, mapped in `src/xiod-theme.css`.
  `tests/xiod.test.ts` holds the pin, the vetted versions, the import
  allowlist and the licence notices (`public/THIRD-PARTY-NOTICES.txt`).
- Five more (tree, resizable panes, code lines, filter menu, tool calls)
  are adapted from affectUI's MIT source in `src/components/ui/`, rewritten
  for the app's tokens and icons. There is no package to update.
- A render crash shows a fallback with a Reload button and writes the
  stack to the app log.

## Tech stack

Tauri 2, Rust (tokio, reqwest, quick-xml), tauri-specta, React 19, Vite,
TypeScript, Tailwind v4, XiodUI (on Base UI), TanStack Query, Vitest,
Velopack.
