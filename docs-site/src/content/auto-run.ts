// Auto Test: the app drives a real browser through a test case's steps from
// a script, with a person watching (one case or a selection) or unattended,
// and keeps the results on this computer until they are reviewed and sent.
// Two tabs, Test cases and Past runs, with the Setup panel beside the
// cases. A case's View script and Run buttons are on its card once it is open.
// One screen covers both views: Basic is the first group, with shots of its
// own, and every control Basic hides says "Not shown in Basic." in its text.
//
// Locates come from screens/AutoRun/index.tsx, ScriptEditor.tsx,
// RunPane.tsx, ReplayPane.tsx, PastRuns.tsx, RunReview.tsx,
// SiteAddressDialog.tsx, AccountsDialog.tsx, SetupPanel.tsx and
// SuspectedDefectMark.tsx. The sample data (src/dev/demo.ts) gives the
// first Product Backlog Item's cases scripts: #5001 has a setup, #5002
// carries a suspected defect, #5003 a precondition and a database check, #5004 is marked Must not save, and #5005 has no script. One unattended run holds a case of each result, one of them
// retried. No route sends anything: every shot stops before Save, Start or
// Send.

import type { Screen, Step } from "../types";

const CASES = "auto-run-cases";
const SELECTED = "auto-run-selected";
const SCRIPT = "auto-run-script";
const SCRIPT_JSON = "auto-run-script-json";
const SCRIPT_SETUP = "auto-run-script-setup";
const WATCH = "auto-run-watch";
const UNATTENDED = "auto-run-unattended";
const RUNS = "auto-run-past-runs";
const RECORDINGS = "auto-run-recordings";
const REVIEW = "auto-run-review";
const PLAYER = "auto-run-video-player";
const SETUP = "auto-run-setup";
const SETUP_END = "auto-run-setup-end";
const SITE = "auto-run-site-address";
/** Taller than the main window's 900px: the selection bar and the Setup
 * panel's Accounts and Areas rows sit below that line. */
const TALL = { w: 1440, h: 1100 };
/** The Basic selection shot also has a case open, which pushes the bar lower. */
const TALLER = { w: 1440, h: 1300 };
const ACCOUNTS = "auto-run-accounts";
const ACCOUNTS_PROPOSED = "auto-run-accounts-proposed";
const ASSISTANTS = "auto-run-assistants";
const MODE = "auto-run-mode";
const BASIC_CASES = "auto-run-basic-cases";
const BASIC_SETUP = "auto-run-basic-setup";
const BASIC_SCRIPT = "auto-run-basic-script";
const SETTINGS = "auto-run-settings";
const ORDER = "auto-run-order";
const AREAS = "auto-run-areas";
const ACCOUNTS_CHECK = "auto-run-accounts-check";

const NAV: Step = { nav: "Auto Test" };

/** Said under both ways of running: a setup that cannot start blocks the case. */
const BLOCKED_BY_SETUP =
  "A case whose script has a setup runs that setup first, every time, before it signs in. The case is **Blocked** when the setup fails. If the setup's fixture has not worked on this environment yet, the case says so: ask the assistant to make it work here.";
/** Said under both ways of running: what the run builds before a case. */
const MISSING_DATA =
  "**Missing data is built first.** When a record or a fixture the case needs is not there, the run builds it before the case signs in, once in a run. The case then says **Built before the run** with what was built, and carries the label **Built data** in the run's review and in **Past runs**. " +
  "Data is built only on an environment marked as a test environment. A **Must not save** case has its data built the same way, before it starts, and is then stopped from saving. Records are looked for and built only while the Database Access module is on; a case whose steps use such a record is **Blocked** while it is off. " +
  "A case whose data could not be built is **Blocked** with the reason. Once a build has reached the application, it is not tried again in that run. Some fixtures cannot be built safely by a run: run those yourself on the API Templates tab, under **Fixtures**. What a run builds is listed under **Clean up drafts** on that tab; when something it made may be missing from that list, the case says so.";
/** Said on the run's review and on Past runs. */
const ERROR_POPUP =
  "A case that says **Error pop-up closed** met PeoplesHR's own message that something went wrong while loading a page. The app closed it, however often it came back, up to five times in one place, and did not change the case's result. Point at the label to read which message and how often; the run's report says it too. Check such a case even when it passed: the site failed to load something.";
const READY: Step = { waitFor: { role: "checkbox", name: "Select #5001" } };
/** Switches to Basic and waits until the switch shows it: every shot starts
 * in Advanced, because the sample app keeps the mode in memory. */
const BASIC: Step[] = [
  { click: { role: "button", name: "Basic" } },
  { waitFor: { css: '[aria-label="Auto Test mode"] [aria-pressed="true"]' } },
];
/** Opens #5003's script, which opens on the script in sentences. */
const TO_SCRIPT: Step[] = [
  NAV,
  READY,
  { click: { role: "button", name: "Show details for #5003" } },
  { waitFor: { role: "button", name: "Hide details for #5003" } },
  { click: { role: "button", name: "View script for #5003" } },
  { waitFor: { role: "region", name: "Step 1" } },
];
/** Opens a case's card, where its View script and Run buttons are. */
const OPEN_CARD = (id: number): Step[] => [
  { click: { role: "button", name: `Show details for #${id}` } },
  { waitFor: { role: "button", name: `Hide details for #${id}` } },
];
const PICK_TWO: Step[] = [
  { click: { role: "checkbox", name: "Select #5001" } },
  { click: { role: "checkbox", name: "Select #5004" } },
];
const TO_RUNS: Step[] = [NAV, READY, { click: { role: "tab", nameRe: "^Past runs" } }, { waitFor: { role: "button", name: "Clear results" } }];
const TO_SETUP: Step[] = [
  NAV,
  READY,
  { click: { role: "button", name: "Show setup details" } },
  { waitFor: { role: "button", name: "Edit site address" } },
];

export const autoRun: Screen = {
  id: "auto-run",
  title: "Auto Test",
  group: "Running tests",
  summary:
    "Let the app run a test case for you. A script tells it what to do at each step, and the app does it in a real browser: with you watching and deciding the result, or unattended while you work on something else. " +
    "Results stay on this computer until you review a run and send it to Azure DevOps. " +
    "Auto Test is a module: switch it on in Settings, under General, on the **Modules** page (it needs Database Access), and it appears in the group at the bottom of the sidebar.",
  shots: [
    {
      id: CASES,
      route: [NAV, READY, ...OPEN_CARD(5002), ...OPEN_CARD(5005), { waitFor: { role: "button", name: "Run #5002" } }],
      alt: "Auto Test on its Test cases tab: the result filters, the search and its toolbar, the cases with their last results, two of them open, and the Setup panel beside them",
    },
    {
      id: MODE,
      route: [NAV, READY, { click: { role: "button", name: "Basic" } }, { waitFor: { css: '[aria-label="Auto Test mode"] [aria-pressed="true"]' } }, { waitFor: { role: "list", name: "Setup summary" } }],
      alt: "The top of Auto Test in Basic mode, with the Basic and Advanced switch at the right, above the Assistants and the cases",
    },
    {
      id: BASIC_CASES,
      route: [NAV, READY, ...BASIC, ...OPEN_CARD(5002), ...PICK_TWO],
      size: TALLER,
      alt: "Auto Test in Basic with a case open and two cases selected: View script on the case, and Run 2 unattended as the way to run them, with no Run button and no More menu",
    },
    {
      id: BASIC_SETUP,
      route: [NAV, READY, ...BASIC, { click: { role: "button", name: "Show setup details" } }, { waitFor: { role: "button", name: "Edit site address" } }],
      size: TALL,
      alt: "The Setup panel in Basic: the sign-in line reads Ready, the Discovery, Components, Known quirks and Fixtures rows are left out, and Release Auto Test browser is still there",
    },
    {
      id: BASIC_SCRIPT,
      route: [NAV, READY, ...BASIC, ...OPEN_CARD(5003), { click: { role: "button", name: "View script for #5003" } }, { waitFor: { role: "region", name: "Step 1" } }],
      alt: "A script opened in Basic: the steps to read, the account and the area as plain text, and Switch to Advanced to edit. beside Close",
    },
    { id: SELECTED, route: [NAV, READY, ...PICK_TWO], size: TALL, alt: "Two scripted cases selected, with the buttons that run them" },
    {
      id: SCRIPT,
      route: TO_SCRIPT,
      alt: "The script of a case with a precondition, in plain sentences beside the case's own steps",
    },
    {
      id: SCRIPT_JSON,
      route: [
        ...TO_SCRIPT,
        { click: { role: "button", name: "Edit script" } },
        { waitFor: { role: "textbox", name: "Action script JSON" } },
      ],
      alt: "The same script as JSON, after Edit script",
    },
    {
      id: SCRIPT_SETUP,
      route: [
        NAV,
        READY,
        ...OPEN_CARD(5001),
        { click: { role: "button", name: "View script for #5001" } },
        { waitFor: { role: "list", name: "Setup steps" } },
        { scrollTo: { role: "list", name: "Setup steps" } },
      ],
      alt: "The script of a case with a setup: the fixture it builds its data from",
    },
    {
      id: WATCH,
      route: [
        NAV,
        READY,
        ...OPEN_CARD(5004),
        { click: { role: "button", name: "Run #5004" } },
        { click: { role: "button", name: "Open browser" } },
        { waitFor: { role: "button", name: "Sign in again" } },
        { click: { role: "button", name: "Run step 1" } },
        { waitFor: { text: 'Check the "Dashboard" heading is showing' } },
        { click: { role: "button", name: "Passed" } },
      ],
      alt: "Running one case while you watch: signed in, the first step run, and Passed chosen",
    },
    {
      id: UNATTENDED,
      route: [NAV, READY, ...PICK_TWO, { click: { role: "button", name: "Run 2 unattended" } }, { waitFor: { role: "button", name: "Start" } }],
      alt: "The Unattended run window, before it starts",
    },
    {
      id: ORDER,
      route: [NAV, READY, { click: { role: "button", name: "More" } }, { click: { role: "menuitem", name: "Execution order" } }, { waitFor: { role: "button", name: "Save order" } }],
      alt: "The Execution order window: the cases in the order Auto Test will run them, in batches with the setting to change before the second one, and Use suggested order and Save order",
    },
    { id: RUNS, route: TO_RUNS, alt: "Past runs: an unattended run with a passed, a failed, a blocked and a retried case" },
    {
      id: RECORDINGS,
      route: [...TO_RUNS, { scrollTo: { role: "heading", name: "Recordings" } }],
      alt: "The Recordings card under Past runs, with one recording an assistant made",
    },
    {
      id: PLAYER,
      route: [...TO_RUNS, { click: { role: "button", name: "Watch the failure video" } }, { waitFor: { role: "list", name: "Steps" } }],
      alt: "The video player over Past runs: step markers on the timeline, the failed step in red and the step list beside the video",
    },
    {
      id: REVIEW,
      route: [...TO_RUNS, { click: { role: "button", name: "Review" } }, { waitFor: { role: "button", name: "Accept all" } }],
      alt: "Reviewing an unattended run before sending it to Azure DevOps",
    },
    { id: SETUP, route: TO_SETUP, size: TALL, alt: "The Setup panel opened beside the cases: the environment, site address, sign-in, accounts, areas, discovery and components" },
    {
      id: SETUP_END,
      route: [...TO_SETUP, { scrollTo: { role: "button", name: "Manage test files" } }],
      alt: "The bottom of the Setup panel, scrolled into view: the test files row",
    },
    {
      id: SITE,
      route: [...TO_SETUP, { click: { role: "button", name: "Edit site address" } }, { waitFor: { role: "textbox", name: "Start address" } }],
      alt: "The Site address window",
    },
    {
      id: AREAS,
      route: [...TO_SETUP, { click: { role: "button", name: "Edit areas" } }, { waitFor: { role: "switch", name: "Scripts may open pages by address" } }],
      alt: "The Areas window: each module's areas with the clicks that reach them, the switch for scripts that open pages by address, and Record and try as",
    },
    {
      id: ACCOUNTS,
      route: [...TO_SETUP, { click: { role: "button", name: "Edit accounts" } }, { waitFor: { role: "button", name: "Save accounts" } }],
      alt: "The Accounts window, on its Accounts tab with the rows to fill in",
    },
    {
      id: ACCOUNTS_CHECK,
      route: [
        ...TO_SETUP,
        { click: { role: "button", name: "Edit accounts" } },
        { waitFor: { role: "button", name: "Save accounts" } },
        { click: { role: "tab", name: "Check sign-in" } },
        { waitFor: { role: "combobox", name: "Walk to" } },
      ],
      alt: "The Accounts window on its Check sign-in tab: the area to walk to, the accounts to tick and the Check sign-in button",
    },
    {
      id: ACCOUNTS_PROPOSED,
      route: [...TO_SETUP, { click: { role: "button", name: "Edit accounts" } }, { waitFor: { role: "button", name: "Save accounts" } }, { click: { role: "tab", nameRe: "^Proposed" } }, { waitFor: { role: "button", name: "Dismiss" } }],
      alt: "The Accounts window on its Proposed tab, with a login the assistant proposed",
    },
    // The Assistants card shows above the tabs while an assistant is working.
    {
      id: ASSISTANTS,
      route: [NAV, READY, { waitFor: { role: "heading", name: "Assistants" } }],
      alt: "The Assistants card at the top of Auto Test: the office, with one assistant replaying a case in the Test lab and one discovering the Profile area in the Map room, and below it their rows, each signed in as a different account",
    },
    {
      id: SETTINGS,
      route: [NAV, READY, { click: { role: "button", name: "Auto Test settings" } }, { waitFor: { role: "heading", name: "Auto Test settings" } }],
      alt: "The Auto Test settings window: the browser page size, with its width and height, and how many browsers can be open at once",
    },
  ],
  groups: [
    { id: "mode", title: "Basic and Advanced", summary: "Which Auto Test you see: the everyday path, or every tool." },
    { id: "cases", title: "Choose what to run", summary: "The Product Backlog Item's test cases, which of them have a script, and how each one did last time." },
    { id: "scripts", title: "Read a script", summary: "What the app does at each step, and the rules the case runs under. Only **Advanced** edits it." },
    { id: "watch", title: "Run while you watch", summary: "Not shown in Basic. The app does the steps; you see them happen and decide the result." },
    { id: "unattended", title: "Run unattended", summary: "The app runs the selection by itself and proposes a result for each case, while you carry on with other work if you like." },
    { id: "order", title: "Choose the run order", summary: "The order runs follow, and where they pause to change settings." },
    { id: "runs", title: "Past runs and reviews", summary: "What came of each run, and sending the results you confirm to Azure DevOps." },
    { id: "setup", title: "Set up", summary: "The site, the sign-in, your test accounts, the areas of the site and how runs reach each one, and the files scripts upload." },
    { id: "settings", title: "Auto Test settings", summary: "The browser page size and how many browsers can be open at once." },
    { id: "assistants", title: "Assistants at work", summary: "Who is connected, which browser each one uses and what it is doing, with the buttons that stop it." },
  ],
  controls: [
    // --- Mode ------------------------------------------------------------------
    {
      id: "mode-switch",
      shot: MODE,
      group: "mode",
      locate: { role: "group", name: "Auto Test mode" },
      name: "Basic and Advanced",
      does:
        "Chooses how much of Auto Test you see, at the top right beside **Auto Test Settings**. **Basic** keeps to the everyday path: choosing cases, running them unattended, reading the results and deciding on a difference. " +
        "It hides the Discovery, Components, Known quirks and Fixtures rows of the Setup panel (a failed fixture stays hidden too: the assistant works that out on its own), the sign-in **Record** and **Edit** buttons, the **More** menu, **Run** on a case, **Run N selected**, **Replay to step** in Past runs and the review, **Copy between environments** in the script window, and the **Scripts may open pages by address** switch in the Areas window, because Basic never lets a script open a page by address. " +
        "A script opens to read only: the account, the area and **Must not save** show as plain text, nothing that adds or removes a part of it is there, and the window ends with **Switch to Advanced to edit.** and **Close**. " +
        "Basic keeps **Auto Test Settings**, **Release Auto Test browser**, **Import scripts** on the Environment row, Past runs and the review, and the question **The case and the app disagree at step N. Which is right?**. The sign-in line reads **Ready** once one is saved. " +
        "The case card is the same in both modes; Basic only leaves out its **Run** button. " +
        "**Advanced** shows everything. Nothing is deleted by switching, and the choice is kept for next time. The switch waits while an unattended run is going: point at it to read why. While **Basic mode** is on in Settings, the switch is not shown and Auto Test stays in Basic; turn Basic mode off to pick **Advanced**.",
      tips: [
        "If the Discovery row or the sign-in recipe tools are what stops a run, Auto Test shows them anyway, with the note **Shown because a run needs it. Ask the assistant to sort it out, or switch to Advanced.** Fixtures never come back in Basic.",
        "An assistant can see which mode you are in but cannot change it. In Basic it offers to do the hidden work for you, or asks you to switch to Advanced.",
      ],
    },
    {
      id: "basic-view-script",
      shot: BASIC_CASES,
      group: "mode",
      locate: { role: "button", name: "View script for #5002" },
      name: "View script (Basic)",
      does:
        "The same button as in **Advanced**. In Basic it opens the script to read only.",
    },
    {
      id: "basic-run-unattended",
      shot: BASIC_CASES,
      group: "mode",
      locate: { role: "button", nameRe: "^Run \\d+ unattended$" },
      name: "Run N unattended (Basic)",
      does:
        "How selected cases run in Basic: it opens the Unattended run window. A case has no **Run** button there and there is no **Run N selected**, because Basic does not run a case while you watch.",
    },
    {
      id: "basic-sign-in",
      shot: BASIC_SETUP,
      group: "mode",
      locate: { role: "group", name: "Sign-in" },
      name: "Sign-in (Basic)",
      does:
        "The sign-in line reads **Ready** in place of **Recipe saved** or **Built-in**. **Record** and **Edit** are not shown here, and neither are the Discovery, Components, Known quirks and Fixtures rows. A row a run needs comes back with a note that says so.",
    },
    {
      id: "basic-release-browser",
      shot: BASIC_SETUP,
      group: "mode",
      locate: { role: "button", name: "Release Auto Test browser" },
      name: "Release Auto Test browser",
      does:
        "Stays in Basic when the Discovery row is hidden. When Auto Test says a browser is still open after it has closed, press it: it lets go of that browser and closes only the browsers Test Case Manager opened.",
    },
    {
      id: "basic-read-only",
      shot: BASIC_SCRIPT,
      group: "mode",
      locate: { text: "Switch to Advanced to edit." },
      name: "Switch to Advanced to edit.",
      does:
        "Where a script's **Save script** and **Edit script** buttons would be, a script in Basic says this, beside **Close**. The account, the area and **Must not save** read as plain text above it, and nothing that adds or removes a part of the script is shown. Opening a script here never changes it.",
    },
    // --- Test cases ------------------------------------------------------------
    {
      id: "tab-cases",
      shot: CASES,
      group: "cases",
      locate: { role: "tab", nameRe: "^Test cases" },
      name: "Test cases",
      does:
        "The Product Backlog Item's test cases, with how many there are, and the Setup panel beside them. While the filters or the search hide some, the tab says how many show, such as **5 of 60**. Auto Test always opens here.",
    },
    {
      id: "tab-runs",
      shot: CASES,
      group: "runs",
      locate: { role: "tab", nameRe: "^Past runs" },
      name: "Past runs",
      does: "Every run saved on this computer, with how many there are.",
    },
    {
      id: "setup-summary",
      shot: CASES,
      group: "setup",
      locate: { role: "list", name: "Setup summary" },
      name: "Setup",
      does:
        "What a run needs before it can start, one line each: the environment runs go to, the site address, the sign-in, the accounts, the areas, what discovery has mapped, the test files and the database. " +
        "With API templates switched on there is a **Fixtures** line too: how many fixtures you have and when one last ran. **Open** beside it takes you to the Fixtures tab of the API Templates screen. " +
        "A green dot means that part is ready, a red one that it is missing, and an amber one that it is worth a look. " +
        "In Basic the sign-in line reads **Ready**. The panel opens by itself when something a run needs is missing, and says **Needs attention:** with the reasons. It says that too when a script uploads a file the Test files folder does not hold, and names the file. In **Advanced** it does so when a fixture failed on its last run here, too, and when one failed here and needs the assistant: ask the assistant to make it work on this environment. Basic leaves fixtures out of this. Under the full rows a note says that an assistant's **/tcm:setup** command can walk you through the setup.",
    },
    {
      id: "setup-details",
      shot: CASES,
      group: "setup",
      locate: { role: "button", name: "Show setup details" },
      name: "Show setup details",
      does: "Opens the panel's full rows, each with the button that changes it. **Hide setup details** goes back to the summary.",
    },
    {
      id: "search",
      shot: CASES,
      group: "cases",
      locate: { role: "textbox", name: "Search test cases" },
      name: "Search",
      does:
        "At the left of the toolbar above the case list, on the Test cases tab; the toolbar stays at the top while the list scrolls. Shows only the cases whose id, title, tags, module, area or automation status hold what you type, with or without the **#** before an id. Several words narrow it: every word must be found. It works together with the result filters. " +
        "Going to Past runs empties it, because it only narrows the case list. Press [[Escape]] or the clear button to show every case again.",
    },
    {
      id: "expand-all",
      shot: SELECTED,
      group: "cases",
      locate: { role: "button", name: "Expand all" },
      name: "Expand all",
      does:
        "Stuck at the bottom left of the window, so it is there however far you scroll. While no case is open it reads **Expand all** and opens every case the list shows, to read their scripts at once.",
    },
    {
      id: "collapse-all",
      shot: CASES,
      group: "cases",
      locate: { role: "button", name: "Collapse all" },
      name: "Collapse all",
      does: "The same button once a case is open: it reads **Collapse all** and closes every open case, the ones the search or a filter hides too.",
    },
    {
      id: "group-by-title",
      shot: CASES,
      group: "cases",
      locate: { role: "switch", name: "Group by title" },
      name: "Group by title",
      does: "Groups the cases whose titles start the same way, as the other test case screens do. Each group can be folded and selected as a whole.",
    },
    {
      id: "select-all-shown",
      shot: CASES,
      group: "cases",
      locate: { role: "checkbox", name: "Select all shown" },
      name: "Select all shown",
      does: "Selects every case the list shows, after the search and the filters, that has a script. Cases without a script cannot be selected.",
    },
    {
      id: "last-result-filter",
      shot: CASES,
      group: "cases",
      locate: { role: "group", name: "Filter by last result" },
      name: "Last result",
      does:
        "Each case shows its last result beside its title: how it did in the newest run that reached it. " +
        "These buttons show only the cases whose last result was **Passed**, **Failed**, **Blocked** or **Not run**, with how many there are of each. Press more than one to see them together, and press one again to drop it.",
      tips: [
        "To run the failed cases again: press **Failed**, then **Select all shown**.",
        "While any case is marked as a suspected defect, a **Suspected defects** button sits beside them and shows only those cases. It works together with the result buttons: **Suspected defects** and **Failed** show the marked cases that failed last time.",
        "**Case changed** on a case means its test case was edited in Azure DevOps after the script was written. Open the case to see which steps differ, then ask an assistant to update the script, change it yourself, or press **Script still fits** when nothing needs changing. A **Case changed** button above the list shows only those cases.",
        "When an assistant finds that a case and the application disagree (a divergence), the case shows **Needs a ruling** and waits. The card asks which is right, the case or the app. Choose **The app is wrong**, **The app is right, update the case** or, when the environment's data was the difference, **I fixed the data**; the case runs again, or waits for its script to be repaired. When you have told the assistant in the chat how to rule, it can apply your ruling itself: the card then shows it on its step, and **Details** says **Ruled by the assistant** with your words, while **Undo ruling** puts the case back to needing a ruling.",
        "**Has a script**, after them, shows only the cases that already have a script, with how many there are. It works together with the result buttons, and the app remembers it for each project.",
      ],
    },
    {
      id: "more",
      shot: CASES,
      group: "scripts",
      locate: { role: "button", name: "More" },
      name: "More",
      does:
        "Not shown in Basic. **Import scripts** reads one JSON file of scripts. Each one is checked the way an assistant's save is: every element it names must have been seen on the live app, and its test case is read from Azure DevOps, so sign in first. " +
        "If any script fails, nothing is imported and the message lists each element that was never seen. " +
        "**Clear scripts** removes the scripts of the listed cases from this computer, after asking. Nothing in Azure DevOps changes. " +
        "**Execution order** opens the window that sets the order runs follow; it is greyed out until a listed case has a script, and **Choose the run order** below describes it. " +
        "**Export to Playwright** opens the Playwright tab, where this Product Backlog Item's scripts can be handed over to your clone of the team's new Playwright repo.",
    },
    {
      id: "select-case",
      shot: CASES,
      group: "cases",
      locate: { role: "checkbox", name: "Select #5001" },
      name: "Select",
      does: "Adds the case to the selection. Only a case with a script has this box.",
    },
    {
      id: "case-details",
      shot: CASES,
      group: "cases",
      locate: { role: "button", name: "Hide details for #5002" },
      name: "Show details",
      does:
        "Opens the case, as a click on its title does. Closed, a case shows only its id, its title and its last result. " +
        "Open, it shows what its script does as a line of chips (how many steps, the account it signs in as, its area, and **Must not save** when set), then its rules, its setup, its steps (each one line, with the rulings, assumed values and unchecked expectations folded under it), a **Rulings** list only for a ruling that belongs to no step, the files it uploads and checks, and the last run's downloads, each with **Open**; the assistant's notes are folded at the bottom. " +
        "The rules can include a **Needs records** line (the records a setup has to make for the case) and an **Invented values** line (values the assistant made up, with why). A section **Clean-up guard never fired** lists the parts of a clean-up step the assistant saved without seeing them on the live site, each as its step and what it looks for. Each goes once a run or replay uses it. The assistant's notes hold **Changes**, **Needs unchanged**, **Last repair**, **Checks given up**, **Page errors** and what it left out of that check. A case with no script says **No script yet. An assistant writes it.** The card is the same in Basic and Advanced; Basic leaves out only its **Run** button. " +
        "A case that passed although its script leaves expectations unchecked says how many beside its result (**1 expectation unchecked**), and open, shows each under its own step as **Not checked**, with why, once you open that step. " +
        "The case's buttons are at the bottom. The cases you open stay open while you stay on Auto Test.",
    },
    {
      id: "card-steps",
      shot: CASES,
      group: "cases",
      locate: { role: "list", name: "Script steps of #5002" },
      name: "Steps",
      does: "The script's steps, numbered, each with the case's own words for it. Each step is one line, with its action count on the row when it has nothing to open and inside the opened step otherwise; the small tags on it (**Ruled**, **assumed**, **invented**, **unchecked**) count what it carries, and its arrow opens them: the ruling with **Details** and **Undo ruling**, each value with why, and each **Not checked** expectation. **Expand all steps** opens every one. An opened step that Auto Test covers on its own shows its note under the neutral tag **Covered by the area walk** or **Clean-up**, and neither counts as unchecked; a step whose ruling is waiting for the assistant to repair the script carries **Waits for a repair** in place of **Ruled**. Read only: change them with **Script**.",
    },
    {
      id: "suspected-defect",
      shot: CASES,
      group: "cases",
      locate: { text: "Suspected defect" },
      name: "Suspected defect",
      does:
        "An assistant looked at a failure and found the script was right and the site did not do what the case expects. The open case says at which step and why. " +
        "Worth checking by hand, and worth a bug if it holds.",
    },
    {
      id: "clear-suspected-defect",
      shot: CASES,
      group: "cases",
      locate: { role: "button", name: "Clear suspected defect for #5002" },
      name: "Clear",
      does: "Removes the suspected defect mark once you have looked into it. It asks first; the script itself does not change.",
    },
    {
      id: "edit-script",
      shot: CASES,
      group: "scripts",
      locate: { role: "button", name: "View script for #5002" },
      name: "View script",
      does: "Opens the case's script, in plain sentences. In Basic it opens to read only. A case without a script has no button: only an assistant writes one, and until it has one the case cannot be run or selected.",
    },
    {
      id: "run-one",
      shot: CASES,
      group: "watch",
      locate: { role: "button", name: "Run #5002" },
      name: "Run",
      does: "Not shown in Basic. Runs this one case while you watch. Only a case with a script has it. Basic runs cases unattended.",
      tips: [BLOCKED_BY_SETUP, MISSING_DATA],
    },

    // --- A selection -------------------------------------------------------------
    {
      id: "run-selected",
      shot: SELECTED,
      group: "watch",
      locate: { role: "button", nameRe: "^Run \\d+ selected$" },
      name: "Run N selected",
      does:
        "Not shown in Basic. Runs the selected cases one after another while you watch, in the order Auto Test has saved for this Product Backlog Item, or the one it suggests until you save one, and not in the order the list shows them. Each case starts in a fresh browser, so one case never passes only because the one before it signed in. " +
        "When the list scrolls away, these buttons float at the bottom right.",
    },
    {
      id: "run-unattended",
      shot: SELECTED,
      group: "unattended",
      locate: { role: "button", nameRe: "^Run \\d+ unattended$" },
      name: "Run N unattended",
      does: "Opens the Unattended run window for the selected cases.",
      tips: [BLOCKED_BY_SETUP, MISSING_DATA],
    },
    {
      id: "clear-selection",
      shot: SELECTED,
      group: "cases",
      locate: { role: "button", name: "Clear selection" },
      name: "Clear selection (x)",
      does: "Clears the selection.",
    },

    // --- The script --------------------------------------------------------------
    {
      id: "case-steps",
      shot: SCRIPT,
      group: "scripts",
      locate: { role: "heading", name: "Steps" },
      name: "Steps",
      does:
        "Each of the test case's steps and its expected result on the left, and what the script does for it on the right, with the parts it leaves unchecked under it behind a **Not checked** tag. " +
        "The header sums up how many steps are checked and how many parts are not; past three steps the rest fold behind a **N more steps** button that lists their numbers, and a step that is not checked, or has a divergence waiting, is never folded away. " +
        "The case's own text is read from Azure DevOps and does not change here.",
    },
    {
      id: "runs-as",
      shot: SCRIPT,
      group: "scripts",
      locate: { role: "combobox", name: "Runs as" },
      name: "Runs as",
      does:
        "Not shown in Basic, where it reads as plain text beside **Runs as**. The account the case signs in as before step 1, picked from your own accounts. A script names an account by its key, so the same script works for every tester with their own login. " +
        "**No sign-in** starts the case signed out.",
    },
    {
      id: "area",
      shot: SCRIPT,
      group: "scripts",
      locate: { role: "combobox", name: "Area" },
      name: "Area",
      does: "Not shown in Basic, where it reads as plain text beside **Area**. The recorded area of the site the case starts in. Left on **the case's Module**, it starts in the area named like the case's Module.",
    },
    {
      id: "must-not-save",
      shot: SCRIPT,
      group: "scripts",
      locate: { role: "checkbox", name: "Must not save" },
      name: "Must not save",
      does:
        "Not shown in Basic, which says **Must not save: a save the page tries to send is stopped.** in plain text when it is set. For a case that works on shared data and must never change it. While the case runs, any save the page tries to send is stopped before it reaches the site, and the case fails. Data the case needs may still be built before it starts, on a test environment. When you watch a script that names no account and sign in yourself, saves are stopped from the first step you run. " +
        "Only you can turn it off, here. The (i) beside it reads the same explanation as a tooltip.",
    },
    {
      id: "readable-script",
      shot: SCRIPT,
      group: "scripts",
      locate: { role: "region", name: "Action script" },
      name: "Action script",
      does:
        "What the app does at each step, in plain sentences beside each of the case's steps: open a page, click, type, upload a test file, and check what the page shows. " +
        "A step whose expected result is not checked says why. A password is never shown: it reads **the account's password**. " +
        "A **Clean-up** at the end removes what the case made, and its failure never fails the case. " +
        "An unattended run plays it even after a step fails; in a watched run you press **Run clean-up**, and a replay runs it only when replayed past it. " +
        "Most scripts are written by an assistant from the case's steps. It finds each element on the live app and saves the script itself.",
      tips: [
        "An element the script finds only by its code shows that code in a smaller type. Point at it to see all of it.",
        "Tabs: a script can wait for a link to open a new tab, open one itself, switch between tabs and close one. " +
          "The sentences read, for example, **Wait for a new tab and call it \"report\"** and **Close the \"report\" tab**. " +
          "A step that ran outside the first tab says **in tab** and its name, here and in a saved run.",
        "Keys: a script can press a key with Ctrl, Shift, Alt or Meta held, and press it more than once. It reads, for example, **Press Ctrl+ArrowUp 3 times**.",
        "Drag: a script can drag one item before, after or onto another, for example **Drag the \"Grade C\" row before the \"Grade A\" row**. It is followed by a check of the new order.",
        "Dialogs: a script can check what a browser dialog says, then press OK or Cancel, or type into it first: **Expect a dialog containing \"saved\" and press OK**. A dialog the script does not expect is accepted, and the step says so.",
        "Tables: a script can check that a table or grid has a row, has no such row, is sorted by a column, or has a number of rows: **Check the \"Employees\" table has a row with Status \"Active\"**. Only the rows on screen are read, so filter first.",
        "Thorough checks: a script can check every item of a list (**Check each match of the row: it matches /^AUTOTEST /**), a text by pattern, a count with a lower or upper bound, that a list shows its items in a given order, and where one element sits against another (**Check the \"New Cycle\" button is in the top-right of the element #bar**).",
        "Page errors: a script can fail a step when the page has a script error or a server error, or only count them. A case that counted some shows **page errors seen** and the number.",
        "PDF downloads: a download check can look for text in a PDF, its number of pages, or text on one page, for example **with the text \"Total\", 2 pages**. A PDF that is locked, scanned or damaged fails the check.",
        "Workbooks: a download check can also look at a spreadsheet's sheets, for example **on the sheet \"Totals\"** or **with 3 sheets**.",
        "Looks and positions: a script can check a colour by its name, for example **has color that is grey**, and that one element sits **centred in**, **centred vertically in**, **left-aligned with**, **right-aligned with** or **top-aligned with** another.",
        "Scrolling: a script can scroll an element into view (**Scroll the \"Totals\" row into view**) or to the top or bottom of the page or of a panel (**Scroll to the bottom of the page**).",
        "Messages: a script can check that the page showed a message at any moment during a step, even one that has gone by now (**Check the page showed the text \"Saved\" during the step**), or that it showed none (**Check the page showed no message during the step**).",
        "Database checks: a script can check the company database after a step, for example **Check the database: a row**, **no row**, **3 rows**, **at least 2 rows**, **at most 5 rows**, **status is 'Locked'** or **status matches 'Lock'**. The query is shown read-only under the sentence. A script with one needs the Database Access module, and a database chosen for the environment.",
        "Steps Auto Test covers on its own are tagged **Covered by the area walk** (the walk to the area does it) or **Clean-up**. They are not counted as unchecked, on the card, in this window or in a review.",
      ],
    },
    {
      id: "database-check",
      shot: SCRIPT,
      group: "scripts",
      locate: { text: "Check the database: status is 'Locked'" },
      name: "Database check",
      does:
        "A check of the company database after the steps above it: here the **status** column must read **Locked**. The sentence says only what is wanted; the query sits read-only under it. A script with a database check needs the Database Access module and a database chosen for the environment.",
    },
    {
      id: "show-json",
      shot: SCRIPT,
      group: "scripts",
      locate: { role: "button", name: "Edit script" },
      name: "Edit script",
      does: "Not shown in Basic. At the top right of the window: shows the script as JSON in place of the steps, with every detail, to change it. The window always opens on the sentences.",
    },
    {
      id: "script-json",
      shot: SCRIPT_JSON,
      group: "scripts",
      locate: { role: "textbox", name: "Action script JSON" },
      name: "Action script JSON",
      does:
        "Not shown in Basic. The script as JSON, the way an assistant writes it. **Save script** saves what is here, from this view or from the sentences.",
    },
    {
      id: "back-to-readable",
      shot: SCRIPT_JSON,
      group: "scripts",
      locate: { role: "button", name: "Back to readable view" },
      name: "Back to readable view",
      does: "Not shown in Basic. Shows the script in sentences again, your changes included. While the JSON is not valid it says what is wrong and stays on the JSON.",
    },
    {
      id: "checks",
      shot: SCRIPT,
      group: "scripts",
      locate: { text: "Checks" },
      name: "Checks",
      does:
        "Whether the script checks each step's expected result, updated as you type. A step whose expected result is not checked says why, or reads **NOT CHECKED**. It shows only while some step is not checked: when every step is, the Steps line, above the sentences and above the JSON, reads **all N checked** instead.",
    },
    {
      id: "preconditions",
      shot: SCRIPT,
      group: "scripts",
      locate: { role: "list", name: "Preconditions" },
      name: "Preconditions",
      does:
        "Records the case relies on, each one a stage of a flow on the API Templates tab that must be done for a value. The run checks them before it signs in, and a case whose precondition is not met is **Blocked** and runs no step. A value named in a precondition is never built for you, because a new record gets a new id. " +
        "Preconditions are checked in the company database, so they are skipped, and the case says **Not checked**, while the Database Access module is off.",
      tips: [
        "When an assistant has repaired the script since you last saved it, the window says so under the header: **Repaired 2 times by an assistant since you last saved.** and **Last reason:** with why.",
        "A precondition an assistant changed is listed under **Precondition changes by an assistant**, each with its reason. **Put back** undoes that change when you press **Save script**, and then reads **Put back on Save**. A change that a later one changed again has to be put back newest first.",
        "**Needed records** lists the records a setup says the case needs, each with **Remove**, which takes it off the script when you press **Save script**. In Basic these lists show and the buttons do not.",
      ],
    },
    {
      id: "remove-precondition",
      shot: SCRIPT,
      group: "scripts",
      locate: { role: "button", name: "Remove precondition 1" },
      name: "Remove",
      does: "Not shown in Basic. Takes the precondition off the script when you press **Save script**. Preconditions are added by an assistant, not here.",
    },
    {
      id: "script-setup",
      shot: SCRIPT_SETUP,
      group: "scripts",
      locate: { role: "list", name: "Setup steps" },
      name: "Setup",
      does:
        "The fixture the case builds its data from before it signs in: its name, the account it runs as, its steps and what it creates. " +
        "Your assistant writes the setup into the script and you read it here. The setup runs every time the case runs. Saving the script keeps the setup as the assistant wrote it.",
    },
    {
      id: "save-script",
      shot: SCRIPT,
      group: "scripts",
      locate: { role: "button", name: "Save script" },
      name: "Save script",
      does: "Not shown in Basic, where the window ends with **Switch to Advanced to edit.** and **Close**. Saves the script on this computer. Scripts never go to Azure DevOps.",
    },

    // --- Watching a run ------------------------------------------------------------
    {
      id: "signed-in",
      shot: WATCH,
      group: "watch",
      locate: { text: "Signed in as portal.tester" },
      name: "Sign-in",
      does:
        "The account the case signed in as, once the browser opened. A case with preconditions has them checked first; one that is not met says **Blocked before step 1** and why.",
    },
    {
      id: "sign-in-again",
      shot: WATCH,
      group: "watch",
      locate: { role: "button", name: "Sign in again" },
      name: "Sign in again",
      does: "Forgets the saved sign-in for this account and signs in afresh.",
    },
    {
      id: "run-step",
      shot: WATCH,
      group: "watch",
      locate: { role: "button", name: "Run step 1" },
      name: "Run step N",
      does:
        "Does that step's actions in the browser and lists what each one did. A failed action is shown in red, with **Screenshot** when the browser took one. Run the steps in order, and look at the browser as they run. " +
        "Before step 1 the window says **Checking and preparing the data this case needs** when the script has preconditions or data to prepare, and Save waits until it is done, and lists **Going to the area** when the script starts in an area. " +
        "When you replay a failed case from Past runs or its review, the window reads **replaying step 2 of 3** with **Stop replay**, then marks the steps the replay ran **replayed** and the one to do next **next**.",
      tips: [
        "When the app closed PeoplesHR's own page loading error during the case, the window says so in a warning line, and the saved result carries **Error pop-up closed**. The result stays yours to choose.",
      ],
    },
    {
      id: "your-verdict",
      shot: WATCH,
      group: "watch",
      locate: { role: "group", name: "Your verdict" },
      name: "Your verdict",
      does:
        "**Passed**, **Failed** or **Blocked**: the result is yours to decide. Nothing is chosen for you, because a green step can still hide a problem you saw, and a red one can be the script's fault rather than the site's.",
    },
    {
      id: "result-note",
      shot: WATCH,
      group: "watch",
      locate: { role: "textbox", name: "Result note" },
      name: "Result note",
      does: "What you saw, if you want to say. It is saved with the result.",
    },
    {
      id: "save-result",
      shot: WATCH,
      group: "watch",
      locate: { role: "button", name: "Save result" },
      name: "Save result",
      does:
        "Saves the result on this computer and closes the browser. Running a selection, it reads **Save and next case** until the last case, and the whole selection is saved as one run.",
    },
    {
      id: "close-run",
      shot: WATCH,
      group: "watch",
      locate: { role: "button", name: "Close" },
      name: "Close",
      does: "Stops here and closes the browser. Results you already chose are kept.",
    },

    // --- Unattended ----------------------------------------------------------------
    {
      id: "run-plan",
      shot: UNATTENDED,
      group: "unattended",
      locate: { css: '[aria-label="Run plan"]' },
      name: "Run plan",
      does:
        "Shown when the run will pause between batches. Lists the batches the run will go in, each with its number of cases, and under a batch the pause before it: the settings to change, such as **Set Approval workflow to OFF**, and the data to put back. It follows the saved execution order, or the suggested one when none is saved, and the batches are the ones **Choose the run order** shows.",
    },
    {
      id: "sign-in-as",
      shot: UNATTENDED,
      group: "unattended",
      locate: { role: "combobox", name: "Sign in as" },
      name: "Sign in as",
      does:
        "**Each script's own account** signs every case in as its script says. Pick one of your accounts instead, and that account signs in every case, over the account a script names.",
    },
    {
      id: "browser",
      shot: UNATTENDED,
      group: "unattended",
      locate: { role: "combobox", name: "Browser to run in" },
      name: "Browser",
      does: "Microsoft Edge or Google Chrome. The app remembers your choice.",
    },
    {
      id: "watch-browser",
      shot: UNATTENDED,
      group: "unattended",
      locate: { role: "checkbox", name: "Watch the browser" },
      name: "Watch the browser",
      does: "Off: the browser runs out of sight and you can keep working. On: a window opens for every case. In a window you can see, each step is marked on the page: a box over the element it is about to use and a short label saying what it does, blue for a click, green for typing or choosing, amber for a check and grey for a hover. When the step ends the box turns green if it worked and red if it failed. A hidden value is never shown in a label. **Pause before each action**, beside it, only adds a short wait before each step so you can follow along; turn it off to keep the box without the wait, here and in a case you watch.",
    },
    {
      id: "pause-before",
      shot: UNATTENDED,
      group: "unattended",
      locate: { role: "checkbox", name: "Pause before each action" },
      name: "Pause before each action",
      does:
        "Adds a short wait before each step of a case you can see, so you can follow along. The box over the element is drawn either way: turn this off to keep the box without the wait.",
    },
    {
      id: "keep-video",
      shot: UNATTENDED,
      group: "unattended",
      locate: { role: "checkbox", name: "Keep a video of failed cases" },
      name: "Keep a video of failed cases",
      does:
        "Records a video of each case that fails or is blocked, to watch afterwards under Past runs and in the run's report. A case that passes leaves none.",
    },
    {
      id: "retry-transient",
      shot: UNATTENDED,
      group: "unattended",
      locate: { role: "checkbox", name: "Retry transient failures once" },
      name: "Retry transient failures once",
      does:
        "A case that fails on something passing, such as a gateway error, a dropped connection or a browser that stops answering, runs once more. Its result is labelled **Retried**.",
    },
    {
      id: "start",
      shot: UNATTENDED,
      group: "unattended",
      locate: { role: "button", name: "Start" },
      name: "Start",
      does:
        "Starts the run. The window follows it case by case, and each case can be opened to see its steps as they go, with the lines of a component grouped under its name; **Stop** ends the run after the step it is on. A case stopped while it is being opened or is signing in counts as stopped, with no result proposed. " +
        "**Run in background** (or Escape) closes the window and the run carries on: a pill in the window's title bar shows how far it has got, such as **Auto Test 3 of 8**, and clicking it opens the window again from any part of the app. " +
        "When the run pauses before a batch the pill turns amber and reads, for example, **Paused before Batch 2**; click it to Continue or Stop. " +
        "When the run finishes with its window open, its review opens. Finished in the background, a message and the pill say **Run finished, Review**: click either to open the review on **Past runs**. " +
        "While a run is going, the other Run buttons wait for it. " +
        "While your assistant's discovery is using the Auto Test browser and no run is going, the pill reads **Discovering**, and no run can start until **End discovery** (or the assistant) ends it. " +
        "Scroll the case list while a run goes and the window stops following it: **Follow the run** takes you back to the case that is running. The step being done reads **Checking now**, a step the run never got to reads **Not reached**, and after you press **Stop** the button reads **Stopping after this step** until the step ends. " +
        "When the company network stops answering, the window says **Paused - the company network is unreachable** and **Reconnect the VPN; the run carries on by itself.** It counts **Waited** and says when it gives up, and its own **Stop** ends the run there. Past runs then say how many network pauses a run had, and its review lists each wait for the network.",
    },

    // --- The run order -------------------------------------------------------------
    {
      id: "order-list",
      shot: ORDER,
      group: "order",
      locate: { role: "list", name: "Auto Test execution order" },
      name: "Execution order",
      does:
        "The order Auto Test uses for this Product Backlog Item on this computer. Run Tests keeps its own order; the two never share one. It lists the selected cases, or every case with a script when none is selected. Drag a case onto another to move it; selected cases move together. " +
        "Runs follow this order, whether you watch or not, and not the order of the list. Until you save one, they follow the order Auto Test suggests. " +
        "The list is split into batches, each headed like **Batch 2 (3 cases)**, and under a heading the pause before it: the settings to set and the data to put back. When your order needs more pauses than the suggested one, the window says so, for example **this order needs 3 pauses; the suggested order needs 2**.",
    },
    {
      id: "use-suggested",
      shot: ORDER,
      group: "order",
      locate: { role: "button", name: "Use suggested order" },
      name: "Use suggested order",
      does:
        "Shown once an order has been saved. Forgets it, so runs follow the suggested order again.",
    },
    {
      id: "save-order",
      shot: ORDER,
      group: "order",
      locate: { role: "button", name: "Save order" },
      name: "Save order",
      does:
        "Saves the order on this computer for this Product Backlog Item. Nothing in Azure DevOps changes, and a run already going is not affected.",
    },

    // --- Past runs -----------------------------------------------------------------
    {
      id: "clear-results",
      shot: RUNS,
      group: "runs",
      locate: { role: "button", name: "Clear results" },
      name: "Clear results",
      does: "Removes every run and screenshot saved on this computer, after asking. Runs already sent stay in Azure DevOps.",
    },
    {
      id: "runs-filter",
      shot: RUNS,
      group: "runs",
      locate: { role: "group", name: "Filter by result" },
      name: "Filter by result",
      does: "Shows only the runs with a case of that result, and in each of them only those cases. The numbers count runs.",
    },
    {
      id: "run-kind",
      shot: RUNS,
      group: "runs",
      locate: { text: "unattended" },
      name: "Kind of run",
      does: "**supervised** for a run you watched, **unattended** for one the app ran by itself, then the environment it ran in.",
    },
    {
      id: "to-review",
      shot: RUNS,
      group: "runs",
      locate: { text: "3 to review" },
      name: "To review",
      does: "How many cases of an unattended run still need your verdict. A run already sent says **Sent** instead.",
    },
    {
      id: "review",
      shot: RUNS,
      group: "runs",
      locate: { role: "button", name: "Review" },
      name: "Review",
      does: "Opens the run's review, where you confirm each case's result and send the run to Azure DevOps. A supervised run needs no review: you decided each result as it ran.",
    },
    {
      id: "report",
      shot: RUNS,
      group: "runs",
      locate: { role: "button", nameRe: "^Open a report of the run from" },
      name: "Report",
      does: "Opens a report of the run in your browser: each case, its steps, what failed, the screenshots, and each failed case's video in a player with its steps marked. It changes nothing.",
    },
    {
      id: "watch-video",
      shot: RUNS,
      group: "runs",
      locate: { role: "button", name: "Watch the failure video" },
      name: "Watch and Download",
      does: "The two small buttons beside a failed or blocked case. Watch (the play button) opens its video in a player over the app, with its steps marked. Download saves the file. In the review the same buttons read **Watch video** and **Download video**.",
    },
    {
      id: "video-timeline",
      shot: PLAYER,
      group: "runs",
      locate: { role: "slider", name: "Position" },
      name: "Timeline",
      does: "A mark for each step of the case (hover one for its name). The failed step is red from where it started to the end of the video. Click anywhere to go there.",
    },
    {
      id: "video-steps",
      shot: PLAYER,
      group: "runs",
      locate: { role: "list", name: "Steps" },
      name: "Steps",
      does: "The case's steps beside the video, the one playing now highlighted. Click a step to go to it, or open it to see its actions (\"Click Save\", \"Type 'Smith'\") and click one. The failed step is marked and opens first. Passwords and other secret values read **Type a hidden value**.",
    },
    {
      id: "video-controls",
      shot: PLAYER,
      group: "runs",
      locate: { role: "group", name: "Speed" },
      name: "Play, speed and save",
      does: "**Play** and **Pause**, the speed (0.5x, 1x, 2x) and **Save video**. Keys: [[Space]] plays or pauses, [[Left]] and [[Right]] skip 5 seconds, [[[]] and [[]]] go to the previous or next step, [[Escape]] closes the player.",
    },
    {
      id: "run-results",
      shot: RUNS,
      group: "runs",
      locate: { role: "group", name: "Results" },
      name: "Results",
      does: "How many cases of the run passed, failed, were blocked or did not run, with **N flaky** beside them when failed cases are marked as flaky. The **Flaky** filter above shows only the runs that have one.",
    },
    {
      id: "retried",
      shot: RUNS,
      group: "runs",
      locate: { text: "Retried" },
      name: "Retried",
      does: "The case failed on something passing and was run once more. Hover it to see why the first try failed. A case that says **Not checked** went on without its preconditions being checked. A case an application bug explains says **Product bug**; hover it for the bugs. A failed case marked flaky says **Flaky**, and a bug filed from its review shows as **Bug #N**, which opens it. A run that was started for another Product Backlog Item or suite says **for PBI #N** or **for suite** and its name, instead of offering a review. Once every case is confirmed, **Review** reads **Open review**. A run that paused between batches shows a heading for each batch, and **N setup tasks done before this batch** opens the pause's lines.",
      tips: [ERROR_POPUP],
    },

    {
      id: "replay-to-step",
      shot: RUNS,
      group: "runs",
      locate: { role: "button", name: "Replay to step 2 for case 5002" },
      name: "Replay to step N",
      does:
        "Not shown in Basic. On a failed or blocked case, in Past runs and in its review: opens the case in the watch window and runs it as far as the failed step, so you can look at the page there. The window reads **replaying step x of y** with **Stop replay**. It is not on the case's card.",
    },
    {
      id: "recordings-card",
      shot: RECORDINGS,
      group: "runs",
      locate: { role: "heading", name: "Recordings" },
      name: "Recordings",
      does: "Videos an assistant recorded of its checks while discovering, when you asked it for evidence, each with its title, date and length: **Play** opens it in the player, with a mark for each action the assistant tried, **Save** copies it where you choose, and **Remove** deletes it from this computer.",
    },

    // --- Review --------------------------------------------------------------------
    {
      id: "review-case",
      shot: REVIEW,
      group: "runs",
      locate: { role: "listitem", name: "Case #5002 Login - wrong password shows an error" },
      name: "Case",
      does:
        "One case of the run, with what the app proposes and why: **Proposed: Failed**, and the step that failed. A proposal is never a result until you confirm it. **Show steps** lists what each step did, with any screenshot. A failed case also has **Raise bug**. Steps Auto Test covered itself carry the neutral tags **Covered by the area walk** or **Clean-up**, and a failure in a case's clean-up reads **Clean-up:** and why, and never fails the case.",
      tips: [ERROR_POPUP],
    },
    {
      id: "raise-bug",
      shot: REVIEW,
      group: "runs",
      locate: { role: "button", name: "Raise bug for case 5002" },
      name: "Raise bug",
      does:
        "On a failed case: opens the bug form already filled in from the run (the steps up to the failing one, what the page said, and the failure screenshots). Nothing is filed until you press **File bug**.",
    },
    {
      id: "review-verdict",
      shot: REVIEW,
      group: "runs",
      locate: { role: "group", name: "Verdict for #5002" },
      name: "Verdict",
      does: "Confirms the case's result. Press the chosen one again to clear it.",
    },
    {
      id: "review-note",
      shot: REVIEW,
      group: "runs",
      locate: { role: "textbox", name: "Note for #5002" },
      name: "Note",
      does: "What you saw, sent with the result.",
    },
    {
      id: "accept-all",
      shot: REVIEW,
      group: "runs",
      locate: { role: "button", name: "Accept all" },
      name: "Accept all",
      does: "Confirms every case's proposed result in one press. Beside it, how many cases are confirmed so far. When a result filter hides some cases, a note says that the filter only changes what is listed: **Accept all**, **Save review** and **Send to Azure DevOps** act on every case of the run. A note also says how many failed cases are marked flaky, which are still sent as failed.",
    },
    {
      id: "save-review",
      shot: REVIEW,
      group: "runs",
      locate: { role: "button", name: "Save review" },
      name: "Save review",
      does: "Saves your verdicts and notes on this computer, to finish the review later.",
    },
    {
      id: "send",
      shot: REVIEW,
      group: "runs",
      locate: { role: "button", name: "Send to Azure DevOps" },
      name: "Send to Azure DevOps",
      does:
        "Creates one test run in Azure DevOps for the Product Backlog Item with the results you confirmed. It asks first, and says how many cases are left out. Save the review before sending. " +
        "Nothing in Azure DevOps is deleted or overwritten, and this is the only way a result leaves this computer. " +
        "Afterwards the window reads **Sent: N results recorded**, with **Open the run** to see it in Azure DevOps and the cases that were left out, each with why.",
    },

    // --- Setup ---------------------------------------------------------------------
    {
      id: "site-address-row",
      shot: SETUP,
      group: "setup",
      locate: { role: "group", name: "Site address" },
      name: "Site address",
      does:
        "Where runs go: the address of the site you test, in the active environment. The **Environment** row above it names that environment and its database. Environments, each with its own site, accounts and saved sign-ins, are chosen on the AI Bridge tab.",
    },
    {
      id: "edit-site-address",
      shot: SETUP,
      group: "setup",
      locate: { role: "button", name: "Edit site address" },
      name: "Edit (site address)",
      does: "Opens the Site address window.",
    },
    {
      id: "import-scripts-env",
      shot: SETUP,
      group: "setup",
      locate: { role: "button", name: "Import scripts into this environment" },
      name: "Import scripts",
      does:
        "On the Environment row, in Basic too: picks a folder of scripts and brings them into the active environment. The **Import scripts into** window with its name counts how many are new, how many are already the same and how many cases already have a different script there, which are left as they are. " +
        "Tick **Replace those N scripts (the ones here are kept as deleted scripts)** to replace them, then press **Import**.",
    },
    {
      id: "record-sign-in",
      shot: SETUP,
      group: "setup",
      locate: { role: "button", name: "Record sign-in" },
      name: "Record",
      does:
        "Not shown in Basic unless a run needs it. For a site whose sign-in page the app does not know: a browser opens, you sign in once by hand, and the app saves how to do it. **Built-in** means the app's own sign-in is used. When the dialog asks you to show how you sign out, a click that opens a menu is carried out and not recorded, so you can open the menu under your name and pick **Sign out**; hold **Shift** as you click to open a menu the app does not recognise. A check picked inside a menu is marked **(inside a menu)**, and a sign-in then only asks that it is on the page. Your assistant can also work out a sign-in page it does not know: it tries a sign-in with one of your accounts and, if it works, a **Proposed by the assistant** note appears under this row with the steps, the signed-in check and any change-password part. **Approve** saves it as this environment's sign-in; **Reject** drops it. Nothing is saved until you approve. On a test environment the note can also offer **Also turn on Reset expired passwords**.",
    },
    {
      id: "edit-recipe",
      shot: SETUP,
      group: "setup",
      locate: { role: "button", name: "Edit sign-in recipe" },
      name: "Edit (sign-in)",
      does: "Not shown in Basic unless a run needs it. The saved sign-in (the recipe) as JSON, for what a recording cannot capture. The notes kept about how the site behaves have their own row, **Known quirks**.",
    },
    {
      id: "edit-accounts",
      shot: SETUP,
      group: "setup",
      locate: { role: "button", name: "Edit accounts" },
      name: "Edit (accounts)",
      does: "Opens the Accounts window. The row says how many accounts this computer has for the environment.",
    },
    {
      id: "edit-areas",
      shot: SETUP,
      group: "setup",
      locate: { role: "button", name: "Edit areas" },
      name: "Edit (areas)",
      does:
        "Opens the Areas window, where the areas of the site a case can start in are kept. When a run can no longer reach an area because the site's menu moved, your assistant can repair its path; the area then reads **Path repaired by an assistant** with its reason, and **Put old path back** restores the path it had before.",
      tips: [
        "An area keeps the side of the site it was recorded on (Admin or Self Service) and whether **Group Menu Items** was on. A run sets the account that way before it goes there. When it cannot get there, the failure says which side and setting it used: if that is wrong, record the area again.",
        "An area recorded before the app kept these learns them from runs. When its menu item is not there, the run tries the same way again, then the other **Group Menu Items** setting, then the other side of the site, starting no new try after 90 seconds. It saves only what it can prove. A side it had to search for is kept for that account until the app closes, or for 12 hours, and is saved with the area once a second account finds the same.",
        "Until an area's side is saved, each case that goes there says which side it was opened on, such as **“Leave Requests” was opened on the Self Service side**. If that is the wrong screen, **Re-record** the area: recording it again always settles it. When a run tries other ways and none works, it puts the account back as it was, or says on the case that it could not.",
        "Before its first click a run waits, at most 30 seconds, for the home page to finish loading, and it waits out the busy cover some screens show.",
      ],
    },
    {
      id: "view-discovery",
      shot: SETUP_END,
      group: "setup",
      locate: { role: "button", name: "View discovery" },
      name: "View (discovery)",
      does:
        "The Discovery row is not shown in Basic unless a run needs it. What your assistant has found out about the live site, area by area. Before it writes a script, the assistant opens the Auto Test browser, signs in and looks through the site itself, so a script is built from what is really on the page. " +
        "The **Discovery** window lists each area with when it was explored and as which account, how many pages and elements were seen, and a **Stale** mark when the map is out of date. " +
        "An area goes stale 30 days after it was explored, or when a script failed there. Expand **save requests** to see the requests the site made when it saved. " +
        "**Forget map** (it asks first) clears one area's map; scripts keep running, and new saves there need the area explored again. " +
        "A script save is refused when it points at something the assistant never saw on the live page. The exceptions are a name that contains, as whole words, something the script typed in an earlier step (typing **AutoTest Leave 7** covers a row **AutoTest Leave 7 Pending**, but not a **Leave** button), a check whose text is a whole word or phrase from the case, and a repair, which is held only to the steps it names. " +
        "As it explores, your assistant also keeps the messages the site gave when it refused something, such as a required field or a total that must reach 100, area by area, and reads them before it writes a script there, so a case that provokes a refusal on purpose can check for it, and a refusal the case never expected is reported to you as a sign the case or its preconditions look wrong. " +
        "While discovery runs, **Open browser** and the Run buttons are greyed out, and hovering one shows **Discovery is using the Auto Test browser**. They come back when your assistant ends discovery. " +
        "If your assistant stopped without ending it, **End discovery** appears beside **View** while discovery runs: it closes the assistant's browser, and what was mapped is kept. " +
        "If Auto Test still says a browser is open after it has closed (a discovery or replay is refused with **close the supervised browser first**), press **Release Auto Test browser** in the same row: it lets go of that browser and closes only the browsers Test Case Manager opened, so you never need to restart the app. Closing the first tab of the Auto Test browser counts as closing it: the whole browser is let go, other tabs included. " +
        "If the map cannot be read, the window offers **Reset map**, which moves the damaged file aside (it is kept, never deleted) and starts an empty map. " +
        "Your assistant can also map the menus of the modules you name in one go: it opens every screen, saves each as an area, and never fills in or saves anything; areas you recorded are left as they are, and **Last menu mapping** shows what the latest mapping added, updated, left unchanged or could not reach.",
      tips: ["In your assistant, **/tcm:discover** starts this for a case, and **/tcm:map-menus** maps the menus. The row reads **Not explored yet** until an area has been explored."],
    },
    {
      id: "view-components",
      shot: SETUP_END,
      group: "setup",
      locate: { role: "button", name: "View components" },
      name: "View (components)",
      does:
        "Not shown in Basic. The reusable steps your assistant has made for the site, such as picking a date in a date picker or confirming a dialog. A component takes text and target inputs, and every script that uses it gets its fixes. " +
        "The assistant makes a component during discovery, and only after it has tried the component live on the site. A component cannot use another component. " +
        "The **Components** window groups them by the area each was tried in, with one line per component showing how many cases use it, its version and **Unused** when no script does; **Search components** narrows the list by name, description, input or case number. " + "Open a component to see what it does, the inputs it takes, when it was tried, how many times it has been changed so far and the first cases that use it, and use **Expand all** or **Collapse all** to open or fold every line. A change is tried on the live app first, and it is checked against every script that uses it. " +
        "**Remove**, at the bottom of an open component, is greyed out while any script uses the component, and asks first otherwise; the scripts that use it have to be changed first. " +
        "If the components file cannot be read, the window offers **Reset components**, which moves the damaged file aside (it is kept, never deleted) and starts with none. " +
        "The row reads **None yet** until the assistant has made one. Fixtures and delete templates do not use components.",
      tips: ["In your assistant, **/tcm:discover** is where components get made. In a run and in its review, the lines a component ran are grouped under its name."],
    },
    {
      id: "view-quirks",
      shot: SETUP_END,
      group: "setup",
      locate: { role: "button", name: "View known quirks" },
      name: "View (known quirks)",
      does:
        "Not shown in Basic. The notes kept about how this site behaves, so the next script or API template does not have to rediscover them. The **Known quirks** window lists each note with who wrote it and when, adds your own, and lets you edit, retire (and restore) or delete one, each change saved as you make it; closing with a note you typed and have not saved asks first. " +
        "The row reads **N notes**, with **M retired** beside it when some are, and **None yet** until there is one.",
    },
    {
      id: "manage-test-files",
      shot: SETUP_END,
      group: "setup",
      locate: { role: "button", name: "Manage test files" },
      name: "Manage (test files)",
      does: "The documents and pictures scripts and API templates upload, kept on this computer and named in a script by file name. Add, remove or open their folder; the list folds by type, searches by file name, and shows how many of the listed cases upload each file.",
    },

    // --- Areas ---------------------------------------------------------------------
    {
      id: "direct-urls",
      shot: AREAS,
      group: "setup",
      locate: { role: "switch", name: "Scripts may open pages by address" },
      name: "Scripts may open pages by address",
      does:
        "Not shown in Basic, which never lets a script open a page by address. Off, a script with a step that goes to a page by its address cannot be saved, and every run starts on the case's module screen: it has to reach the page through an area. On, such a step is allowed.",
    },
    {
      id: "record-as",
      shot: AREAS,
      group: "setup",
      locate: { role: "combobox", name: "Record and try as" },
      name: "Record and try as",
      does:
        "The account that signs in when you record an area, re-record one or press **Try**.",
    },
    {
      id: "try-area",
      shot: AREAS,
      group: "setup",
      locate: { role: "button", name: "Try Profile" },
      name: "Try",
      does:
        "Each module is a heading with its areas under it: the clicks that reach the area and the page it **ends on**. Record one by clicking through the site's menu once in a browser the app opens; it is saved only if it works again in a fresh browser. **Try** walks a recorded area again in a fresh browser to check it. " +
        "**Re-record** records it again and **Remove** drops it.",
    },

    // --- Site address --------------------------------------------------------------
    {
      id: "start-address",
      shot: SITE,
      group: "setup",
      locate: { role: "textbox", name: "Start address" },
      name: "Start address",
      does: "The page runs sign in on and start from. Changing it forgets the environment's saved sign-ins, so the next run signs in afresh.",
    },
    {
      id: "also-allowed",
      shot: SITE,
      group: "setup",
      locate: { role: "textbox", name: "Also allowed" },
      name: "Also allowed",
      does: "Other sites a script may open, such as a separate sign-in page, one per line. A script cannot open anything else.",
    },
    {
      id: "save-site",
      shot: SITE,
      group: "setup",
      locate: { role: "button", name: "Save" },
      name: "Save",
      does: "Saves the address for the environment named at the top.",
    },

    // --- Accounts ------------------------------------------------------------------
    {
      id: "account-key",
      shot: ACCOUNTS,
      group: "setup",
      locate: { role: "textbox", name: "Key for account 1" },
      name: "Key",
      does: "The name a script uses for the account. Keep the keys your team's scripts use, and fill in your own login beside them. Leave it empty and the app makes one from the login when you save.",
    },
    {
      id: "account-password",
      shot: ACCOUNTS,
      group: "setup",
      // A password field has no role of its own: found by its label.
      locate: { label: "Password for account 1" },
      name: "Password",
      does: "Your password for the test site, kept on this computer only. **Show passwords** below shows what you typed.",
    },
    {
      id: "walk-to",
      shot: ACCOUNTS_CHECK,
      group: "setup",
      locate: { role: "combobox", name: "Walk to" },
      name: "Walk to",
      does:
        "**Sign-in only** checks whether each login gets in. Pick an area to check whether it also reaches that area, or where it stopped.",
    },
    {
      id: "check-select-all",
      shot: ACCOUNTS_CHECK,
      group: "setup",
      locate: { role: "checkbox", name: "Select all accounts to check" },
      name: "Select all",
      does:
        "Ticks every saved account to check. Beside it, how many are ticked, such as **2 of 3 ticked**. The check uses the saved accounts, so the tab says **Save your changes on the Accounts tab first** when there are unsaved changes.",
    },
    {
      id: "check-sign-in",
      shot: ACCOUNTS_CHECK,
      group: "setup",
      locate: { role: "button", nameRe: "^Check sign-in \\(\\d+\\)$" },
      name: "Check sign-in",
      does:
        "Tries the ticked accounts one after another, each in its own hidden browser. Each line says what happened, and an account that is expired or already signed in elsewhere is named as such. While it works the button reads **Checking** and **Cancel check** stops it. The last result of each account shows with its date, and **(stale)** once it is a week old. It cannot run while a run, a replay or a discovery is going. What it learns moves the accounts that reached the area to the top of the assistant's proposals.",
    },
    {
      id: "proposed",
      shot: ACCOUNTS_PROPOSED,
      group: "setup",
      locate: { role: "heading", nameRe: "^Proposed by the assistant" },
      name: "Proposed by the assistant",
      does:
        "Logins an assistant found for this environment. **Search logins** narrows the list and **Select all shown** ticks what it shows. Each login says where its password stands: **Password set**, **From database**, **Default password** or **Needs a password**. Tick the ones you want and press **Add selected**: leave the password empty to use the one the app read from the environment's database, or type one. On a test environment the app looks each password up itself, so a password never passes through the assistant, and **Sync Database** reads them again, for example after a reset. The **Accounts** tab has the same button for the accounts you have saved: it changes only the passwords that differ, then opens **Add accounts from the database**, where you search the environment's logins, tick the ones you want (**Select all** ticks every login in the database that is not yet saved, even those a search hides) and press **Add selected** to make an account of each. **Dismiss** drops the list.",
    },
    {
      id: "search-proposed",
      shot: ACCOUNTS_PROPOSED,
      group: "setup",
      locate: { label: "Search proposed logins" },
      name: "Search logins",
      does:
        "Narrows the proposed logins to those that match what you type. **Select all shown** then ticks only those.",
    },
    {
      id: "add-account",
      shot: ACCOUNTS,
      group: "setup",
      locate: { role: "button", name: "Add account" },
      name: "Add account",
      does: "Adds an empty row for another account. **Remove all** next to it takes every row away after you confirm, and nothing is removed until you press **Save accounts**.",
    },
    {
      id: "save-accounts",
      shot: ACCOUNTS,
      group: "setup",
      locate: { role: "button", name: "Save accounts" },
      name: "Save accounts",
      does: "Saves the accounts for the active environment. A changed login forgets that account's saved sign-in.",
    },

    // --- Settings ------------------------------------------------------------------
    {
      id: "page-size",
      shot: SETTINGS,
      group: "settings",
      locate: { label: "Width" },
      name: "Browser page size",
      does:
        "Opened by **Auto Test Settings**, at the top right of Auto Test, beside the Basic and Advanced switch; it is there in Basic too. **Width** and **Height** set the page every browser the app drives shows, from 800 x 600 to 3840 x 2160; the default is 1280 x 720. " +
        "**Save** keeps the size for the next browser the app opens, and **Reset to default** puts 1280 x 720 back. Videos of failed cases are recorded at this size.",
    },
    {
      id: "browsers-at-once",
      shot: SETTINGS,
      group: "settings",
      locate: { label: "Browsers at once" },
      name: "Browsers at once",
      does:
        "How many Auto Test browsers can be open at the same time, from 1 to 8; five by default. Each one uses memory. Lowering the number closes no browser: it only stops new ones from opening until the count falls below it. **Save** keeps it.",
    },

    // --- Assistants ------------------------------------------------------------
    {
      id: "assistants-card",
      shot: ASSISTANTS,
      group: "assistants",
      locate: { role: "heading", name: "Assistants" },
      name: "Assistants",
      does:
        "Shows at the top of the Auto Test screen while an assistant is working (discovering, mapping menus, exploring or replaying a case), even before you pick a Product Backlog Item, and goes away when every assistant is idle. Above the rows is a small office with three corners: assistants replaying a case sit at the bench in the Test lab, assistants discovering, mapping menus or exploring pace in the Map room, and idle ones doze in the Lounge. An assistant walks to its new corner when what it is doing changes. Each assistant also has a row, marked with its own colour: its name, which browser it uses, the account it is signed in as and what it is doing.",
    },
    {
      id: "assistants-main-browser",
      shot: ASSISTANTS,
      group: "assistants",
      locate: { text: "Main Auto Test browser, Edge, signed in as hr_admin" },
      name: "Main Auto Test browser",
      does:
        "The browser Auto Test opens when you press **Open browser** and the one an assistant uses first. A row reads **Main Auto Test browser** while its assistant works in it.",
    },
    {
      id: "assistants-stop",
      shot: ASSISTANTS,
      group: "assistants",
      locate: { role: "button", name: "Stop Assistant 1's replay" },
      name: "Stop replay",
      does: "Ends the replay or the run of actions that assistant is in the middle of. Its browser stays open.",
    },
    {
      id: "assistants-release-main",
      shot: ASSISTANTS,
      group: "assistants",
      locate: { role: "button", name: "Release Assistant 1's browser" },
      name: "Release",
      does: "Lets go of that assistant's browser, so another assistant can use it. A browser you opened yourself stays open.",
    },
    {
      id: "assistants-own-browser",
      shot: ASSISTANTS,
      group: "assistants",
      locate: { text: "Its own browser, Edge, signed in as portal.tester" },
      name: "Its own browser",
      does:
        "As many assistants as the number set in **Auto Test Settings** at the top of Auto Test (five by default) can work at once, each in its own browser and signed in as an account of its own. A second assistant opens a browser of its own when the main one is in use, and its row says **Its own browser**.",
      tips: [
        "An unattended run does not start while any assistant's browser is open: wait for them to finish, or press **Release Auto Test browser** on the Setup card, which closes them all.",
      ],
    },
    {
      id: "assistants-end-discovery",
      shot: ASSISTANTS,
      group: "assistants",
      locate: { role: "button", name: "End discovery for Assistant 2" },
      name: "End discovery",
      does: "Ends the exploring that assistant is doing and keeps what it saw. It shows only while an assistant is exploring the site.",
    },
    {
      id: "assistants-release-own",
      shot: ASSISTANTS,
      group: "assistants",
      locate: { role: "button", name: "Release Assistant 2's browser" },
      name: "Release its own browser",
      does: "Closes the browser that assistant opened for itself and frees the account it was signed in as, so another assistant can use it.",
    },
  ],
  tips: [
    "**Before you pick anything.** Until a Product Backlog Item or a suite is picked, Auto Test can still show **Waiting for you**, the Assistants card and Recordings, each when it has something, with a line asking you to pick one in the bar above. A suite with no cases of its own says **Open one of its child suites.**",
    "**Work from a suite.** Instead of a Product Backlog Item you can work from a test suite: switch the bar at the top from **PBI** to **Suite** and search for it, or choose **More > Auto Test** on a suite in Search Suites. Auto Test then lists the suite's own cases (not those of the suites inside it). You run and review them the same way; results go to the suite's own test points, and a bug you raise is linked to the failed case only. Past runs say **for suite** and its name. Choosing a Product Backlog Item clears the suite, and choosing a suite clears the Product Backlog Item.",
    "**Waiting for you**, at the top of Auto Test, lists what an assistant left for you to decide: the accounts it proposed (one line saying how many are waiting, however many there are) and a sign-in it proposed. It shows only while something waits. **Open** on a row takes you to where the decision is made: the Proposed tab of the Accounts window, or the sign-in proposal. A divergence is not listed here; you rule on it in its own case's card. The **Auto Test** tab in the sidebar shows a red dot while something is waiting, and the bell tells you when something new arrives.",
    "While an assistant works, a thin line above whichever screen you are on says so in a few words (**Discovery is running** and the screen's name while one is discovering, otherwise how many assistants are working); hover it for each assistant's detail. While a sign-in is being tried it says **Trying a sign-in**. **Open Auto Test** on the line goes to Auto Test, and each assistant's **Stop replay** is in the Assistants card there. The line takes up no room while no assistant is working.",
    "**What an assistant has just done.** In the Assistants card, each assistant has a line such as **Last 5 tool calls**. Press it to see the last five tools it used, how long each took, and whether it is **Running**, **Done** or **Failed**. Only the tool's name is shown, never what was sent or what came back, and the list is gone when the assistant leaves.",
    "Nothing a script or a run does reaches Azure DevOps by itself. Results go there only when you review a run and press **Send to Azure DevOps**.",
    "A run you start unattended keeps its browser between cases on the same account: the next case carries on signed in, after a quick check that it still is, and a setup on that account runs in the same browser. A case that fails or is blocked in a carried-over browser runs once more in a fresh one, and that second run is its result. A case you watch always starts in a fresh browser with a clean profile.",
    "Scripts, runs, accounts and test files are kept on this computer. Each tester keeps their own accounts; scripts name them by key.",
    "Each environment keeps its own scripts, areas, components, quirks, saved setups and run history, because each can run a different version of the app. API templates, flows and fixtures are shared by every environment. What you see in Auto Test is the active environment's, and it changes when you switch environment. To bring another environment's in, use **Copy Auto Test data** in Edit environments on the AI Bridge tab, or copy one case from its script.",
    "**Check sign-in** is a tab of the Accounts window, between **Accounts** and **Proposed**. It tries the accounts you tick one after another, each in its own hidden browser, and keeps what it learns for a week.",
    "When the environment has a **Password expiry query**, the run window warns, before you start, about any account the run would use whose password has expired or is due within a week. A sign-in that is sent to the site's password reset page fails as \"password expired\" rather than as a missing page.",
    "Playwright is needed: once each time the app starts, while no Playwright repo is set, Auto Test says so. The assistant then writes with the rules that come with the app until one is set. While **Basic mode** is on in Settings, the message says to turn it off to set one.",
    "Auto Test works in your home project (Settings, under General), because its scripts, areas, runs and test files belong to one project. That holds with **Treat all projects as one** on or off; with it off the home project is the project you pick in the bar. When you send a reviewed run, the results go to the project of the Product Backlog Item the cases belong to.",
    "An assistant connected on the AI Bridge tab can write scripts for a whole Product Backlog Item, repair one that broke, and walk you through the setup.",
    "When a step fails and the reason is not on the page, your assistant can inspect one element and, once you switch **Network tools** on, on the AI Bridge tab, look at the requests the page made and try a header or cookie of its own; passwords, tokens and session cookies are always hidden from it. Each environment keeps its own Network tools switch, off until you turn it on.",
  ],
  howTo: [
    {
      title: "Switch between Basic and Advanced",
      steps: [
        "At the top of Auto Test, press **Basic** or **Advanced**.",
        "In Basic, the Setup panel leaves out Discovery, Components, Known quirks and Fixtures, and a script opens to read only. **Auto Test Settings**, **Import scripts** and Past runs stay. Press **Advanced** when you want to edit a script, run one case or a selection while you watch, use the More menu, replay a failed case to a step, or let scripts open pages by address.",
        "If a run is stopped by Discovery or the sign-in recipe, Basic shows it with the note to ask the assistant or switch to Advanced. A failed fixture is not shown in Basic.",
      ],
    },
    {
      title: "Turn Auto Test on",
      steps: [
        "Open Settings with the gear at the top right.",
        "Under **General**, press **Modules**. Switch on **Database Access** if it is off, then **Auto Test**.",
        "**Auto Test** appears in the group at the bottom of the sidebar. The first time you switch it on, it also turns on **API Templates**, the Network tools and videos of failed cases; each can be switched off again. Switch on **Playwright** on the same page when you need it: it joins them in that group.",
      ],
    },
    {
      title: "Set up for the first run",
      steps: [
        "Pick the Product Backlog Item and open **Auto Test**. The Setup panel is beside the cases, and opens by itself when something a run needs is missing; otherwise press **Show setup details**.",
        "Press **Edit** beside **Site address**, type the address of the site you test, and save.",
        "Press **Edit** beside **Accounts** and add your test accounts with the keys your team's scripts use, or add the ones the assistant proposed.",
        "Press **Edit** beside **Areas** and record the areas of the site your cases start in.",
        "Ask your assistant to discover the site before it writes scripts. **View** beside **Discovery** shows what it has mapped.",
        "If your scripts upload files, add them with **Manage** beside **Test files**.",
      ],
    },
    {
      title: "Write or import scripts",
      steps: [
        "Ask an assistant to write the scripts for the whole Product Backlog Item. It explores the site with discovery and saves each script itself.",
        "To bring in a file of scripts, press **More**, **Import scripts** and pick it. The scripts are checked against the live app and their test cases the same way, so sign in first.",
        "A script whose case needs a draft of its own has a setup, which runs every time the case runs. Open the script to read its **Setup**.",
      ],
    },
    {
      title: "Run one case while you watch",
      steps: [
        "Open the case with the arrow beside it, or by clicking its title, and press **Run**.",
        "Pick the browser and press **Open browser**. The app signs in as the script's account.",
        "Press **Run step 1**, watch the browser, then the next step, and so on.",
        "Choose **Passed**, **Failed** or **Blocked**, add a note if you want, and press **Save result**.",
      ],
    },
    {
      title: "Run a selection unattended",
      steps: [
        "Select the cases, or filter the list and press **Select all shown**.",
        "Press **Run N unattended**.",
        "Choose who to sign in as and whether to watch, then press **Start**.",
        "To carry on with other work, press **Run in background**. The pill in the title bar shows how far the run has got; click it to open the run again.",
        "If the pill turns amber and reads **Paused before Batch 2** (or another batch), click it, do what the window lists under **Set up** (tick each one off as you go) and **Put back**, and press **Continue**.",
        "When the run finishes its review opens (from the background, click **Review** on the message or the pill): confirm each case, or press **Accept all**, then **Send to Azure DevOps**.",
      ],
    },
    {
      title: "Run cases that need different settings",
      steps: [
        "In the case's script, under **Before it runs** (the buttons are in **Advanced**; Basic shows what is already there), press **Setting** (**Add a setting** to a screen reader), type the setting and the value the case needs, such as **Approval workflow** and **ON**, and press **Add**. A case that does not name a setting runs with it either way.",
        "In the same place, press **Change** or **Needs unchanged** and name shared data a case changes, such as a published cycle, and the cases that need it as it was. What you add shows as a chip you can remove.",
        "Run the selection, in the order set under **More**, **Execution order**. Auto Test puts cases that need the same settings together, in as few batches as it can, and shows each one as **Batch 1 (6 cases)**, **Batch 2 (4 cases)** and so on.",
        "Before each batch the run pauses: under **Set** it lists the settings to change, such as **Set Approval workflow to OFF**, and under **Put back** the data to put back. Do them in the app you test and press **Continue**, or **Stop** to end the run there.",
        "The run window says which batch is running, with a **Batch** label and a tab per batch, the current one tinted, such as **2 of 3**. The review and the report list the cases under their batches, with each pause and whether the run continued.",
      ],
    },
    {
      title: "Copy a script to another environment",
      steps: [
        "In **Advanced**, open the case's script. This needs two or more environments and a saved script.",
        "Press **Copy between environments** and choose **Copy to another environment**, then choose the environment, and read what the dialog says it brings: the areas, components and sign-in address the script uses, and anything the other environment lacks, such as an account.",
        "Press **Copy**. If that environment already has a script for the case, the dialog says so and the button reads **Replace** with its name; nothing is replaced until you press it. To pull a script the other way, open the case in the environment that lacks it and press **Copy between environments** and choose **Copy from another environment**; save or discard your changes to the open script first.",
      ],
    },
    {
      title: "Read past runs",
      steps: [
        "Open **Past runs** and filter by result if you want.",
        "Press **Review** on an unattended run to confirm its results and send them, or **Report** to read the run in your browser.",
        "When a case has both passed and failed in its recent runs on an environment, **Flaky cases** lists it with how it went run by run and its last failure; the section starts folded, so press its header to open it. Press **Mark flaky** to have Auto Test count its failures as flaky rather than failed; it is still sent to Azure DevOps as failed.",
      ],
    },
  ],
};
