// AI Bridge: connecting AI coding assistants to this app - the working
// repository, which assistants have its tools, which tools they may use,
// and the company database those tools read.
//
// Locates come from screens/AiBridge.tsx, components/DbCredentialsModal.tsx
// and components/BridgeStatusBadge.tsx. In capture mode the sample data
// seeds one working repository, two detected tools (one registered, one
// with a machine-wide copy left over) and two databases with the dev one
// chosen (src/dev/demo.ts). The options shot turns on the Settings switch
// that changes this tab; every capture boot turns it off again.

import type { Screen, Step } from "../types";

const TAB = "ai-bridge-tab";
const OTHER = "ai-bridge-other-tools";
const SWITCHED_OFF = "ai-bridge-switched-off";
const CREDENTIALS = "ai-bridge-credentials";
const OPTIONS = "ai-bridge-options";
const API = "ai-bridge-api-templates";

const NAV: Step = { nav: "AI Bridge" };
const REPO = "C:\\Projects\\customer-portal";

export const aiBridge: Screen = {
  id: "ai-bridge",
  title: "AI Bridge",
  group: "AI tools",
  summary:
    "Connect an AI coding assistant, such as Claude Code or VS Code, to this app. The assistant can then read your test cases, suites, " +
    "run results, tags, Product Backlog Items and wiki pages, and check the drafts it writes, while you stay in charge of what reaches Azure DevOps: " +
    "none of these tools can write to it. The tools are registered per working repository; the other settings here apply to the whole app.",
  shots: [
    { id: TAB, route: [NAV, { waitFor: { role: "button", name: "Unregister" } }], alt: "The AI Bridge tab with a working repository, the AI tools and the cards of the modules that are on" },
    {
      id: OTHER,
      route: [NAV, { click: { text: "Other tools" } }, { waitFor: { role: "button", name: "Copy command" } }],
      alt: "Other tools opened, with the command line and the config to copy",
    },
    {
      id: SWITCHED_OFF,
      route: [
        NAV,
        { click: { role: "switch", name: "Run results" } },
        { scrollTo: { role: "button", name: "Turn all on" } },
      ],
      alt: "One tool switched off, with Turn all on under the list",
    },
    {
      id: CREDENTIALS,
      route: [
        NAV,
        { click: { role: "button", nameRe: "^Manage databases" } },
        { click: { role: "button", name: "Edit Dev - dev login" } },
        { waitFor: { role: "button", name: "Test connection" } },
      ],
      alt: "The credentials window of a database, opened from Manage databases",
    },
    {
      id: API,
      route: [
        NAV,
        { scrollTo: { role: "switch", name: "Change data with API templates" } },
        { scrollTo: { role: "heading", name: "AI Tools Breakdown" } },
      ],
      alt: "Further down the AI Bridge tab, down to the AI Tools Breakdown",
    },
    {
      id: OPTIONS,
      route: [
        { click: { role: "button", name: "Settings" } },
        { click: { role: "switch", name: "Allow registering AI tools machine-wide" } },
        NAV,
        { waitFor: { role: "button", name: "Machine-wide" } },
      ],
      alt: "AI Bridge with the machine-wide choice switched on in Settings",
    },
  ],
  groups: [
    { id: "repositories", title: "Working repositories", summary: "The folders your test cases belong to, and whether the bridge is running." },
    { id: "connect", title: "Connect your AI tools", summary: "Register the bridge with the AI tools installed on this computer." },
    { id: "tools", title: "Tools an assistant may use", summary: "Switch off any tool you do not want an assistant to call. Each environment keeps its own list." },
    {
      id: "environment",
      title: "Environment",
      summary:
        "The site and database Auto Test and API Templates work against. Shown while the Auto Test module is on, in Settings, under General, on the **Modules** page. " +
        "So is the **Network tools** switch, on the **API and network access** card: off until you turn it on, it lets a connected assistant read the requests the Auto Test browser's page made, with secrets hidden, save and load them as HAR files, and set test headers and cookies in a browser it opened. " +
        "With **Basic mode** on in Settings, the **API and network access** card is hidden and both its switches are on for assistants once an environment is chosen; assistants can read test cases and write Auto Test scripts, and the test-case writing tools, Find a PBI and the wiki are hidden from them. The **Tools an assistant may use** and **AI Tools Breakdown** cards are not shown either, and every tool Basic mode leaves them is on there, whatever those switches said (turn Basic mode off and each switch is as you left it).",
    },
    {
      id: "api-templates",
      title: "API templates",
      summary: "Whether an assistant may create and change test data on your site with API templates. Shown while the API Templates module is on, in Settings, under General, on the **Modules** page.",
    },
    { id: "company-database", title: "Database Access", summary: "The one database the assistants' tools work with, and how they sign in to it." },
    { id: "tools-breakdown", title: "AI Tools Breakdown", summary: "What each tool does, in plain words." },
  ],
  controls: [
    // --- The tab --------------------------------------------------------------
    {
      id: "status",
      shot: TAB,
      group: "repositories",
      locate: { role: "status", nameRe: "^Bridge listening" },
      name: "Running",
      does:
        "Beside the title: whether the bridge the assistants connect to is up. It runs only while this app is open and you are signed in; " +
        "when it is not, it reads **Not running**. Hover it to see the port it listens on.",
    },
    {
      id: "repository",
      shot: TAB,
      group: "repositories",
      locate: { role: "radio", name: `Use ${REPO}` },
      name: "Working repository",
      does:
        "The repositories your test cases belong to. The dot marks the current one: files written or imported for it go to its **.test-cases** folder, and the AI tools register into it. Click another dot to make that one current.",
      tips: [
        "Until a repository is added, this card is all the tab shows.",
        "With **Basic mode** on in Settings, this card is not shown and your AI tools register for the whole machine instead, so no repository is needed.",
      ],
    },
    {
      id: "repository-switch",
      shot: TAB,
      group: "repositories",
      locate: { role: "switch", name: `AI tools for ${REPO}` },
      name: "AI tools switch",
      does: "Turns the AI tools on or off for that repository. Switching off the current one turns them off without forgetting the folder.",
    },
    {
      id: "remove-repository",
      shot: TAB,
      group: "repositories",
      locate: { role: "button", name: `Remove ${REPO}` },
      name: "Remove (x)",
      does: "Takes the repository off the list. Nothing in the folder is changed.",
    },
    {
      id: "add-repository",
      shot: TAB,
      group: "repositories",
      locate: { role: "button", name: "Add repository" },
      name: "Add repository",
      does: "Opens a folder picker. The folder you pick is added to the list and becomes the current repository.",
    },
    {
      id: "rescan",
      shot: TAB,
      group: "connect",
      locate: { role: "button", name: "Rescan" },
      name: "Rescan",
      does: "Looks again for the AI tools installed on this computer and says how many it found. Use it after installing one, without restarting the app.",
    },
    {
      id: "registered",
      shot: TAB,
      group: "connect",
      locate: { text: "Registered ✓" },
      name: "Installed AI tools",
      does:
        "Each AI tool found on this computer, with where its settings are read from (**in this repo**, or **global** for machine-wide) and whether this app's tools are registered with it.",
    },
    {
      id: "unregister",
      shot: TAB,
      group: "connect",
      locate: { role: "button", name: "Unregister" },
      name: "Unregister",
      does: "Removes this app's tools from that AI tool's settings.",
    },
    {
      id: "register",
      shot: TAB,
      group: "connect",
      locate: { role: "button", name: "Register" },
      name: "Register",
      does:
        "Adds this app's tools to that AI tool's settings, in the current repository (or machine-wide, when you chose that). An assistant that is already running may need its session restarted to see them.",
    },
    {
      id: "retire-global",
      shot: TAB,
      group: "connect",
      locate: { role: "button", name: "Retire global copies" },
      name: "Retire global copies",
      does:
        "Shown under a tool that still has this app's tools registered machine-wide from before. A machine-wide copy can hide the repository's own in most assistants; this removes it.",
    },
    {
      id: "other-tools",
      shot: TAB,
      group: "connect",
      locate: { text: "Other tools" },
      name: "Other tools",
      does: "For an assistant the app does not detect: opens a command line and a settings snippet you can copy and add yourself.",
    },
    {
      id: "tool-count",
      shot: TAB,
      group: "tools",
      locate: { css: '[data-tour="ai-toolset"] > div > span.text-faint' },
      name: "Tools an assistant may use",
      does:
        "How many of the tools below are switched on. The tools every writing job needs (the writing guide, reading cases, checking a draft and similar) are always on and not listed. The tools that belong to a module are not listed either: they are on while the module is. " +
        "The list belongs to the active environment, whose name shows beside the heading: each environment keeps its own.",
    },
    {
      id: "tool-switch",
      shot: TAB,
      group: "tools",
      locate: { role: "switch", name: "Test Suites" },
      name: "Tool switch",
      does:
        "Switch a tool off to keep it out of an assistant's reach: Test Suites, Run results, Project tags, Find a Product Backlog Item and Project wiki. A connected assistant sees the change without being restarted. " +
        "With **Treat all projects as one** on in Settings, the tools that find Product Backlog Items, test suites and wiki pages search every project, and each hit names its project; the other tools, including Auto Test, API Templates and Playwright, work in your home project. " +
        "The tools of a module you switched on in Settings (Auto Test, API Templates and Database Access) have no switch here: the module being on is what gives an assistant those tools, and switching the module off takes them away. " +
        "The switch is for the active environment only, and so is **Turn all on** under the list. A new environment starts with every tool on.",
    },
    {
      id: "environment-pick",
      shot: TAB,
      group: "environment",
      locate: { role: "combobox", name: "Environment" },
      name: "Environment",
      does:
        "The environment Auto Test and API Templates work in: a site address, the company database below, and its own accounts and saved sign-ins. " +
        "Switching moves the **Database** below with it, and the environment's name shows in the title bar. " +
        "Each environment also keeps its own **Tools an assistant may use**, **Create, update and delete**, **Run changes without asking**, **Change data with API templates** and **Network tools** switches. Switching shows the new environment's, and they apply to every call an assistant makes from then on; an assistant's own list of tools refreshes when it next asks for it, or when it is restarted. " +
        "Each environment also keeps its own Auto Test scripts, areas and components, so switching shows that environment's; API templates, flows and fixtures are shared by every environment. " +
        "The working repositories, their AI tools switches and the list of databases are the same in every environment.",
    },
    {
      id: "assistant-env-switch",
      shot: TAB,
      group: "environment",
      locate: { role: "switch", name: "Let the assistant switch environments" },
      name: "Let the assistant switch environments",
      does:
        "On to begin with. A connected assistant can then change the active environment, only to one marked **Test environment**, and a message says which assistant switched and where to. It can never create, edit or delete an environment. " +
        "The switch is refused while something is running, while another assistant is working, or while you have unsaved work open. Turn this off to keep switching to yourself.",
    },
    {
      id: "edit-environments",
      shot: TAB,
      group: "environment",
      locate: { role: "button", name: "Edit environments" },
      name: "Edit environments",
      does:
        "Adds, renames or removes environments, and sets each one's site address, database and test name prefix. " +
        "**Copy Auto Test data** brings another environment's scripts, areas, components, quirks and sign-in recording into this one (never its accounts; API templates, flows and fixtures are shared already); a removed environment's stay available there for 30 days. Hidden while Basic mode is on (Settings). " +
        "The **Test name prefix**, **AUTOTEST** unless you change it, starts the name of every draft a fixture or a script makes in that environment, so **Clean up drafts** can tell the tests' drafts from yours. It is 3 to 20 letters, digits or -. " +
        "**Password expiry query** and **Active session query** are two read-only SELECTs you write for your site's database, each with a placeholder for the logins asked about; leave one empty and that check is skipped. The first tells Auto Test when each account's password runs out, so the account list, the proposals and the run window can warn before a sign-in is stopped. The second tells it whether someone is already signed in as an account, and a discovery will not start as an account in use elsewhere. Both need database access on. Hidden while Basic mode is on (Settings). " +
        "The **Account table**, **Username column** and **Password column** say where the environment keeps its test logins (PeoplesHR's own table unless you change it); on a test environment the app reads each login's password from there itself. Leave the password column empty and the app finds it, or says which columns it could not tell apart. Hidden while Basic mode is on (Settings). " +
        "On an environment marked **Test environment**, **Reset expired passwords** (off until you switch it on) lets a sign-in that reaches the password reset page set a new password itself and carry on. The new password is kept for the account only after a sign-in with it works, and an environment that is not a test one never resets. Hidden while Basic mode is on (Settings); in Basic mode a test environment resets expired passwords by itself.",
    },
    {
      id: "api-templates-switch",
      shot: API,
      group: "api-templates",
      locate: { role: "switch", name: "Change data with API templates" },
      name: "Change data with API templates",
      does:
        "Lets a connected assistant prove and run API templates: build a template for the test data a case needs, prove it end to end on your site, and run a saved one for the records it creates. " +
        "Proving and running write real test data through the site's own requests, as your Auto Test accounts, against the active environment's site address, so this is off until you turn it on. " +
        "It is on the **API and network access** card, shown while the **API Templates** module is on, in Settings, under General, on the **Modules** page. The templates themselves are listed on the API Templates tab. " +
        "The switch is the active environment's own, named on the card; in a new environment it starts off. Hidden while Basic mode is on (Settings), which keeps it on.",
    },
    {
      id: "database",
      shot: TAB,
      group: "company-database",
      locate: { role: "combobox", name: "Database" },
      name: "Database",
      does:
        "The company database this app's own database tools read, while the Database Access module is on. The x clears the choice.",
    },
    {
      id: "signs-in-as",
      shot: TAB,
      group: "company-database",
      locate: { text: "Signs in as portal_devlogin" },
      name: "Signs in as",
      does:
        "The user the chosen database signs in as, or **No login saved**. The password is never shown. " +
        "In Basic mode the card also lists the chosen database's connection details under **Connection**: its server and port, its database, the environments that use it (**Used by**) and who it signs in as.",
    },
    {
      id: "manage-databases",
      shot: TAB,
      group: "company-database",
      locate: { role: "button", nameRe: "^Manage databases" },
      name: "Manage databases",
      does:
        "Opens the list of every saved database, with the number saved in brackets. Filter it by name or server. **Edit** opens that database's login, and **Recheck** asks the server again what the login may do (the row says **Can write**, **Read only** or **Not checked**, and the time of the last check shows when you point at it). " +
        "**Add database** adds one of your own, which can be deleted again; the ones that come with the app cannot be deleted. " +
        "**Remove login** on a row that has a login asks first, then clears that one database's saved user and password and keeps the database, so you can save a login again. It turns **Create, update and delete** off in every environment that uses that database. For a database that comes with the app, **Reset** in its credentials window brings its built-in login back.",
    },
    {
      id: "writes",
      shot: TAB,
      group: "company-database",
      locate: { role: "switch", name: "Create, update and delete" },
      name: "Create, update and delete",
      does:
        "Lets an assistant change data in the chosen database, not only read it. Writes need a login the server lets create, update and delete, and the switch on: the app asks the server once after a login is saved, when a database is chosen that has not been checked, and when you press Recheck, and this switch and **Run changes without asking** show only for a login the server lets write. For a login that can only read, while the check is running, or when it failed, the card shows one line saying which instead, and your saved choices come back when the login can write. It is off until you turn it on, and every statement is written to the app's log. " +
        "The switch is the active environment's own, named above it; in a new environment it starts off.",
    },
    {
      id: "no-ask",
      shot: TAB,
      group: "company-database",
      locate: { role: "switch", name: "Run database changes without asking" },
      name: "Run changes without asking",
      does:
        "Lets your AI tools change the database without stopping to ask you first. Available while **Create, update and delete** is on. " +
        "The app sets each registered tool's own \"always allow\" for the database tool where that tool keeps it in a file (Claude Code and Cursor), and names below the switch any tool you need to allow it in yourself. " +
        "Assistants still try each set of changes as a dry run before saving it. Off until you turn it on. " +
        "Each environment keeps its own, and the \"always allow\" follows the active environment: switching to one that has it off takes it out again.",
    },
    {
      id: "forget",
      shot: TAB,
      group: "company-database",
      locate: { role: "button", name: "Forget login settings" },
      name: "Forget login settings",
      does:
        "Asks first, and the window lists what will change: the databases you added (these are removed, with their logins, and any environment that used one will need a database picked again), your own database (its server, database and login are cleared), and the built-in databases you saved a login over (their login goes back to the built-in one). Built-in databases nobody changed are left alone. " +
        "Forgetting also clears the card's settings and the chosen database, and turns **Create, update and delete** and **Run changes without asking** off in every environment. It cannot be undone. The line is greyed out when there is nothing to forget.",
    },
    {
      id: "breakdown",
      shot: API,
      group: "tools-breakdown",
      locate: { role: "heading", name: "AI Tools Breakdown" },
      name: "AI Tools Breakdown",
      does: "What each tool you can switch does, and the recommended way to have an assistant write test cases for a Product Backlog Item.",
    },

    // --- Other tools ------------------------------------------------------------
    {
      id: "copy-command",
      shot: OTHER,
      group: "connect",
      locate: { role: "button", name: "Copy command" },
      name: "Copy (command line)",
      does: "Copies the command that registers this app's tools with Claude Code. Run it inside the repository.",
    },
    {
      id: "copy-config",
      shot: OTHER,
      group: "connect",
      locate: { role: "button", name: "Copy config" },
      name: "Copy (config)",
      does: "Copies the settings snippet to paste into another assistant's tool settings.",
    },

    // --- A tool switched off ------------------------------------------------------
    {
      id: "switched-off",
      shot: SWITCHED_OFF,
      group: "tools",
      locate: { role: "switch", name: "Run results" },
      name: "A switched-off tool",
      does: "Its name is greyed out and the count above drops by one.",
    },
    {
      id: "turn-all-on",
      shot: SWITCHED_OFF,
      group: "tools",
      locate: { role: "button", name: "Turn all on" },
      name: "Turn all on",
      does: "Switches every tool on again. It shows while any tool is off.",
    },

    // --- Credentials --------------------------------------------------------------
    {
      id: "credentials",
      shot: CREDENTIALS,
      group: "company-database",
      locate: { role: "dialog", name: "Credentials for Dev - dev login" },
      name: "Credentials window",
      does:
        "For the databases that come with the app, the server and database are shown and cannot be changed. For any other database you can edit the server, port and database, and choose whether to trust the server certificate.",
    },
    {
      id: "user",
      shot: CREDENTIALS,
      group: "company-database",
      locate: { role: "textbox", name: "User" },
      name: "User",
      does: "Who the database signs in as.",
    },
    {
      id: "password",
      shot: CREDENTIALS,
      group: "company-database",
      locate: { role: "textbox", name: "Password" },
      name: "Password",
      does: "Type a new password, or leave it blank to keep the saved one. A saved password is never shown back.",
    },
    {
      id: "test-connection",
      shot: CREDENTIALS,
      group: "company-database",
      locate: { role: "button", name: "Test connection" },
      name: "Test connection",
      does: "Tries to sign in with what is in the form, without saving it, and shows the result under the fields.",
    },
    {
      id: "reset-default",
      shot: CREDENTIALS,
      group: "company-database",
      locate: { role: "button", name: "Reset to default" },
      name: "Reset to default",
      does: "Puts back the login the database came with. It shows only on a database that comes with the app, once its login has been changed.",
    },
    {
      id: "credentials-cancel",
      shot: CREDENTIALS,
      group: "company-database",
      locate: { role: "button", name: "Cancel" },
      name: "Cancel",
      does: "Closes the window without saving.",
    },
    {
      id: "credentials-save",
      shot: CREDENTIALS,
      group: "company-database",
      // The writing style card behind the window has a Save of its own.
      locate: { css: `xpath=//*[@role="dialog"]//button[normalize-space(.) = "Save"]` },
      name: "Save",
      does: "Saves the login in Windows Credential Manager on this computer and closes the window.",
    },

    // --- Options from Settings ------------------------------------------------------
    {
      id: "register-in-repository",
      shot: OPTIONS,
      group: "connect",
      locate: { role: "button", name: "This repository" },
      name: "Register in: This repository",
      does: "Registers the AI tools into the current repository. The choice shows only when **Allow registering AI tools machine-wide** is on in Settings.",
    },
    {
      id: "register-machine-wide",
      shot: OPTIONS,
      group: "connect",
      locate: { role: "button", name: "Machine-wide" },
      name: "Register in: Machine-wide",
      does: "Registers the AI tools for the whole computer instead, for a machine that does not work from a repository. Writing test cases still needs a repository.",
    },
  ],
  tips: [
    "An assistant can attach a file to a step of a case it writes or updates by naming the file. The file is uploaded with the case when you upload it, up to 25 MB each; a copied case does not carry the originals' attachments.",
    "None of the tools an assistant gets through this app can create, update or delete anything in Azure DevOps. You import what it writes yourself, on Import Test Cases.",
    "The AI Bridge only works while this app is open and signed in.",
  ],
  howTo: [
    {
      title: "Connect an AI assistant",
      steps: [
        "Press **Add repository** and pick the repository your test cases belong to.",
        "Under **Connect your AI tools**, press **Register** beside your assistant.",
        "Start (or restart) the assistant's session in that repository. It can now use this app's tools while the app is open.",
      ],
    },
    {
      title: "Let an assistant read the company database",
      steps: [
        "Pick the database in **Database**. If it has no login yet, press **Edit** beside it in the list, fill it in, **Test connection**, then **Save**.",
        "Make sure **Database Access** is switched on in Settings, under General, on the **Modules** page. There is no separate switch for its tools.",
      ],
    },
    {
      title: "Use your own writing style",
      steps: [
        "In the **Writing style** card (it is not shown while **Basic mode** is on in Settings), type your team's rules for designing test cases in Markdown, or press **Upload .md** to load them from a file.",
        "Switch on **Use custom writing style**. If you have changed the text, press **Save** to apply both. **Discard changes** goes back to what you saved last.",
        "The assistant follows your style the next time it reads the writing guide. It replaces the standard advice on how many cases to write and which edge cases to cover. The case format and import rules always apply.",
      ],
    },
  ],
};
