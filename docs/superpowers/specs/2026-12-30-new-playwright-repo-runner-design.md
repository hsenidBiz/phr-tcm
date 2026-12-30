# The new Playwright repo in TCM, step 1: Runner and coverage

Date: 2026-12-30
Status: approved by the owner on 2026-12-30, with the five choices at the end.
Builds on: `2026-10-12-playwright-tab-design.md`, `2026-10-18-pw-runner-speed-design.md`.

## Why

PHR-QADEV-AUTOMATION, branch `framework/restructure`, will replace PHR-PLAYWRIGHT-AUTOMATION. TCM's Playwright tab
refuses it today ("not a clone"), because every part of the tab is written for the old repo's folders. The team will
move over time, so TCM has to work with both for a while.

Below, **current repo** means PHR-PLAYWRIGHT-AUTOMATION and **new repo** means PHR-QADEV-AUTOMATION.

## Goal

With a folder of the new repo chosen, a person can:

1. see its tests as a tree, pick some, run them against a chosen environment, stop them, and open the report;
2. see which Azure DevOps test cases have an automated test there, and which do not.

Everything that works with the current repo today keeps working exactly as it does.

## Not in this step

| Left out | When |
|---|---|
| Export to Playwright and Sync for the new repo | Step 2, its own design |
| Accounts for the new repo | Step 3, names only (its `users.json` holds no passwords) |
| Settings and sign-in tests as picked tests (see "Settings tests") | Later, if wanted |
| Any git command, any `/qa-test-gen` or `/env-setup` run, any change to the new repo's files | Not planned |
| The new repo's `main` branch, which still has another layout | Not planned |

## What the new repo is like (checked on 2026-12-30 at `924806d`)

| | Current repo | New repo |
|---|---|---|
| Specs | `suites/<path>/specs/*.spec.ts` | `tests/specs/<sl, ph or in>/<side>/<module>/…/*.spec.ts` |
| Playwright project of a test | the first folder (SL, PH, IN) | `chromium` for nearly all, whatever the folder |
| Link to a test case | `// ADO <id>` above the test | a tag, `@tc-<id>`; a test can have several, and some are built at run time (`@tc-${id}`) |
| Environment | one | `APP_ENV`, one folder per environment in `profiles/` |
| Before every run | nothing | `setup` signs in every account, then `capabilities`, then `pool` (makes shared data) |
| After every run | nothing | `cleanup` removes what the run made |
| Reports | `reports/<run>/`, kept | `playwright-report/`, replaced by every run |
| Record of what is automated | none | `test-cases/coverage-map.json`: 1,109 cases, 863 automated, 246 not. A third status, `Stale`, means the case changed after its test was recorded; none today |

### Tried in a small copy of its project chain (Playwright 1.60; the new repo asks for 1.63 or later)

- Picking tests of `chromium` with a run list runs those tests plus the stages around them, and nothing else. Correct.
  (The copy left out `pool`; in the new repo `pool` runs too, so any run can also make shared data.)
- **Picking one test of `sys-param` runs every `chromium` test first**, because `sys-param` depends on `chromium` and
  Playwright does not filter a project that another one depends on. `--no-deps` avoids that, but skips sign-in and
  clean-up too.
- `--last-failed` works with `--project=chromium`. With `chromium` and `sys-param` together it finds nothing.
- The run list, the HTML report and the JSON results can all be outside the repo, by absolute path.
- When sign-in fails, the picked tests are reported as skipped, not failed.
- `--list --reporter=json` gives each test's finished tags, including the ones built at run time.

These were tried without a browser. The new repo's own tests have not been run, and its folder on this machine has no
`node_modules`.

## Approaches

**A. One folder setting that works out which repo it is.** Smallest change. But the same setting also feeds Export,
Sync, Accounts and the rules the AI tools read, so choosing the new repo would switch all of those off, and the AI
tools would start reading the new repo's own skills as TCM's rules.

**B. Remember a folder for each repo, and switch between them in the tab (recommended).** The current setting is left
alone, so everything that reads it is unchanged. The new repo gets its own setting, used only by the new Runner and
Coverage. When the current repo is retired, its setting and code are removed.

**C. A separate "New Playwright" tab.** Cleanest split, but two near-identical tabs to learn and keep in step, and one
to take away later.

I recommend B.

## The tab

- **Choosing a folder.** Choose/Change stays one button. TCM looks at the folder and saves it as the repo it is:
  - current repo: the four files checked today;
  - new repo: `playwright.config.ts`, `tests/specs/`, `profiles/` and `test-cases/coverage-map.json`;
  - neither: today's refusal, reworded to name both repos. For a folder with the new repo's name but another layout,
    it says to switch to the `framework/restructure` branch.
- **Switching.** With both folders set, a two-way switch in the header shows **Current repo** or **New repo**, and the
  choice is remembered. With one set, there is no switch.
- **Sections for the new repo:** Overview, Runner, Coverage. Accounts and Sync are not shown there. One line in
  Overview says they come later and still work for the current repo.
- **Export to Playwright** always goes to the current repo, whichever is showing.
- **Health line for the new repo:** no `node_modules`, no Node, no environment chosen. No `qa-options.json` warning,
  since the new repo has none.

```
[ C:\…\PHR-QADEV-AUTOMATION                 ]  [Refresh] [Change]
( Current repo | New repo )      Environment [ qa_automation  v ]
 Overview   Runner   Coverage
```

## Environment

- The list is the folder names in `profiles/`, without `_template`. An environment with no settings file is shown as
  "not set up here" and cannot be chosen. The repo accepts three file names for one environment (`.env.qa_x`,
  `.env.qa.x`, `.env.qa.x.playwright`) and refuses two at once, so TCM checks for all three and says so when there are
  two. **TCM only checks that the file exists. It never opens a `.env` file.**
- There is no default. Until one is chosen, nothing runs. The choice is remembered per folder.
- TCM passes it as `APP_ENV`, which the repo lets win over its own root `.env`.
- The name is written on the run buttons' confirmation, in the output and beside each report.
- From `profile.json` TCM reads only the version and `data.shared`, and shows "Shared with other people" when it is set
  (3 of the 4 main environments today). It does **not** show the profile's `dbWrites`: that only limits direct database
  writes, and a run can still create data through the application, so "not writable" would be wrong.

## Runner

The screen stays the same. What changes underneath for the new repo:

- **Tree:** `tests/specs/` folders, down to spec and test. Setup, capabilities, pool and clean-up are never listed.
- **Case numbers:** from the test's tags. A test shows all its case numbers.
- **What is listed** depends on the environment, because the repo leaves out tests for other releases. So the list is
  kept per environment, and is made again when a spec, the config, `specs/` or that environment's `profile.json`
  changes.
- **Run picked / Run all:** always `--project=chromium` with a run list, and the same count check as today: if
  Playwright would run a different number than was picked, nothing starts.
- **Re-run failures:** runs the tests that failed in this environment's newest report in TCM, through the same run list
  and count check as Run picked. (Changed on 2026-12-30 while building, from `--last-failed`: Playwright keeps one record
  for all environments, so it could re-run another environment's failures, and it runs every test when that record is
  missing.) A run started outside TCM does not count. If what failed was sign-in or another setup step, it says so
  and offers Run picked instead.
- **Browser hidden, shown, debug:** as today.
- **Confirmation before a run.** A run opens every account of the environment and signs in those with no working saved
  session, which may end someone else's session on them. It can also create and remove data there. The first run in an environment each time TCM is open, and
  every Run all, asks first and names the environment, the number of tests, that effect, and whether other people share it.
- **Sign-in or setup failed:** the result reads "Sign-in failed, so no test ran", never "passed" or only "skipped".
- **Stop** stops the run as today. The repo's clean-up step then does not run, so records may be left, and records
  it changed may not be put back. A later run does not fix that: its sweep only deletes marked records older than 24
  hours, and restores nothing. So after a Stop, TCM says this and shows the repo's own command for that exact run to
  copy: `node scripts/setup/cleanup.mjs remove --run <id> --apply --env <name>`. TCM does not run it in this step.
- **Reports.** The current repo keeps its own reports and TCM only reads them. The new repo keeps just the last one, so
  TCM keeps them itself (new work): HTML and JSON per run, in TCM's data folder, with the environment. The newest 20 per folder are kept. The run list goes there too, so **TCM writes nothing in the new repo**
  beyond what Playwright itself writes during a run.
- The repo's own run log reporter stays on. TCM gives the run its id (`PW_RUN_ID`), so the repo's log folder and TCM's
  report have the same name, and the clean-up command above can name the run. The id follows the repo's own format.

### Settings tests

Tests tagged `@sys-param` or `@sign-in` change the whole environment or sign in themselves (8 spec files today). Running
one through Playwright's normal route runs every other test first. In this step they are **shown but cannot be
ticked**, with the reason beside them, and Run all leaves them out. That matches the repo's own `npm test`, which also
runs `chromium` only. Tests for Firefox and Edge are left out the same way.

## Coverage

Two sources, each used for what it is good at:

- **`coverage-map.json`**, the repo's own record, gives each case's title, module and status: Automated, Not automated
  or Stale (shown as "Case changed since"). Its totals do not change with the environment.
- **the test list** says which tests the chosen environment would really run.

What the screen shows:

- totals from the record, then one row per module: cases, automated, not automated, changed since. Opening a row lists
  its cases with number, title and the tests that cover it.
- for a case with no test, the blocked reason when the record has one (14 of the 246). The record's `reasons` field is
  empty for every case, so nothing else is known and nothing is made up.
- beside each automated case, whether its test is in the chosen environment's list, and if not why: another release, or
  a settings test.
- a search by case number or title, and a filter for "no test". A case has no test when neither the record nor the list
  has one.
- **when the two disagree** for any other reason, the case is marked "record out of date".
- cases that have a test but are not in the record are counted and listed apart (466 cases on the date above), with the
  test's title where the record has no case title.
- a case number opens the case in Azure DevOps, as elsewhere in TCM.

Coverage can be read with no `node_modules` and no environment: it then shows the recorded status only, and says so.

## Errors

Same rules as the rest of TCM: a sentence that says what to do, no addresses or paths, details in Settings → Logs.
Output shown in the panel is Playwright's own, as today. A map or profile that cannot be read is named, and the rest of
the tab keeps working.

## Privacy and safety

- No `.env` file is opened. `users.json` is not read in this step.
- `profile.json` and `coverage-map.json` are data. Nothing in the repo is taken as an instruction, and its skills and
  agents are not given to TCM's AI tools.
- Case titles are shown, never logged.
- Only the folder saved in settings can be run, as today.

## How it is built

- One description per repo ("layout"): where specs are, how a file maps to the tree, which project runs it, where case
  numbers come from, how reports are found, what the run needs. The run list, count check, process handling, output and
  tree screen are shared and stop naming `suites` themselves.
- The current repo's layout is a pure move of today's code. Its tests must pass unchanged before any new behaviour is
  added.
- A test's single case number becomes a list for both repos.
- New Rust files: the layout, the environments, the coverage map. New screen: Coverage.
- The kept test list uses the existing cache, with the environment in its key.

## Checks

- Tests run on small made-up repos with invented names. None of the new repo's files are copied in.
- One test runs real Playwright on a small copy of the whole project chain, `pool` included, and is not part of the normal suite. It proves
  that picking one test runs only that test and its stages.
- **By hand, before it is called finished**, on the owner's machine with `npm install` done and an environment set up:
  list, run one test, stop one, a failed sign-in, re-run failures, open a report, Coverage; then the same first four on
  the current repo.

## Decisions for the owner

1. **Approach B:** two remembered folders with a switch.
2. **Settings tests** shown but not runnable in this step.
3. **Confirmation** before the first run in an environment and before every Run all.
4. **Coverage** covers every case in the repo, not only the open PBI's, and its totals follow the repo's own record.
5. **After a Stop**, TCM shows the clean-up command to copy rather than running it.

Left to the builder: exact wording, the switch's look, file names, how the 20 kept reports are trimmed.
