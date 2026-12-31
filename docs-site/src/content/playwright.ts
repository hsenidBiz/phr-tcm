// Playwright: the team's two Playwright repos, each read from a clone on this
// computer, with a switch between them. The current repo has four tabs
// (Overview, Runner, Accounts, Sync). The new repo has four (Overview, Runner,
// Coverage, Sync), an environment to choose, and the Export to Playwright
// window, which opens here from Auto Test's More menu.
//
// Words come from screens/Playwright/index.tsx, HealthLine.tsx, Runner.tsx,
// RunnerTree.tsx, FeatureTree.tsx, Accounts.tsx, Sync.tsx, AreasAndAccounts.tsx,
// NewSync.tsx, NewCaseTable.tsx, PrepareDialog.tsx, PreparedCards.tsx, FinishInRepo.tsx, RepoSwitch.tsx, NewEnvironment.tsx, NewOverview.tsx,
// RunConfirm.tsx, StoppedNote.tsx, Coverage*.tsx and lib/pwCoverage.ts.
// The screen has no shots yet: it needs a clone of the repo, which the
// capture's sample data does not have, so it is described in tips and
// how-tos only. Shown only while the Playwright module is on
// (../modules.ts).

import type { Screen } from "../types";

export const playwright: Screen = {
  id: "playwright",
  title: "Playwright",
  group: "Running tests",
  summary:
    "Work with your clones of the team's Playwright repos without leaving the app. In the current repo you can run its tests, manage its test accounts, and keep its copies of your Auto Test scripts up to date. In the new repo you can run its tests, see which test cases have a test, and hand your Auto Test scripts over for Claude Code to write new ones from. " +
    "The app works through each repo's own tools, in the clone, and never commits, pulls or pushes. " +
    "Playwright is a module: switch it on in Settings, under General, on the **Modules** page (it needs Auto Test), and it appears in the sidebar under Auto Test." +
    " Hidden while Basic mode is on (Settings).",
  shots: [],
  controls: [],
  tips: [
    "With **Treat all projects as one** on, Playwright works in your home project (Settings, under General): the Auto Test scripts it exports and keeps in sync are that project's.",
    "The app knows two repos: the current one, PHR-PLAYWRIGHT-AUTOMATION, and the new one, PHR-QADEV-AUTOMATION. Once you have chosen a folder for each, a switch at the top reads **Current repo** and **New repo**. The app remembers each repo's folder and which one you were on. **Accounts** works with the current repo only, and Export to Playwright with the new repo only: no new tests go to the current one. Unless a tip or a how-to says new repo, it is about the current repo.",
    "The top of the tab shows the clone folder in use. Press **Choose** (or **Change** once one is set) and pick your clone of either repo: the app sees which repo it is and keeps it as that repo's folder. The new repo's folder is the same one Export to Playwright uses, so changing it in one place changes it in both. **Refresh** reads the clone again.",
    "For the current repo, under the folder, a badge reads **All good** when nothing is wrong. Otherwise each badge names what stops the tab working, and pointing at it says what to do: the folder is not a clone of the repo; the clone has no node_modules, so run npm install in it; or Node was not found, so install Node.js and restart the app. Until those are fixed the Runner and Accounts tabs say why instead of showing their lists.",
    "In the current repo, a missing qa-options.json is only a warning: runs use the repo's default options. The app reads that file and never writes it.",
    "For the current repo, the rest of the tab is split into four tabs: **Overview**, **Runner**, **Accounts** and **Sync**. The new repo has **Overview**, **Runner**, **Coverage** and **Sync**. Each repo opens on the tab you chose last.",
    "In the current repo, **Overview** sums up the clone: its features, specs, test cases, raw specs, accounts and navigation entries, then a tree shows what is under the repo's suites folder: each folder beneath its parent, at any depth, and each feature beneath its folder with its specs and test cases. A folder shows the totals of everything under it; fold or unfold it with the arrow beside it, and point at a name to see its full path. Right-click a folder (or press Shift+F10 on it) to make a feature folder inside it (with its specs and test-cases folders) or to rename it; before a rename that would break an import, a path alias, a config path or a navigation entry, the app lists what will break, and it never edits those files for you. common-components cannot be renamed here. To make a folder at the top, directly under suites, right-click the empty space below the tree (or the line that says there are no features yet), or focus it and press Shift+F10.",
    "**New feature folder** makes a feature folder in the clone: choose it from the right-click menu, type the name and press [[Enter]]. It gets test-cases and specs folders, each with a .gitkeep so git keeps them when you commit, and it is listed and offered under **Areas and accounts** straight away. A folder that is already there, or that differs from one there only in capitals, is refused. **Areas and accounts**, on the Sync tab, has a **New folder** button under **Areas** that takes a whole path, such as sl/admin/performance/new-feature.",
    "Export and Sync run in one Auto Test environment, whichever repo they are for, shown as **Exports from** and its name. Change it there; in any other environment they are refused and say which one to switch to. It is separate from the **Environment** list of the new repo, which chooses where its tests run.",
    "Only one repo command runs at a time. While a run, a listing or an account change is going, the buttons that would start another are greyed out. The switch, the environment and **Change** can also be greyed out until it finishes.",
  ],
  howTo: [
    {
      title: "Current repo: pick and run tests",
      steps: [
        "On the **Runner** tab, the tests are listed the way the repo's own console lists them: one level for each folder on the way down (however many the repo has), then the feature, the spec and each test. Fold or unfold a branch with the arrow beside it. Each test shows its Azure DevOps case number and, after a run, whether it passed, failed, was flaky or was skipped.",
        "Tick the tests you want, or tick a branch to take everything under it. **Tick all** ticks every test and **Clear** clears them. The ticks are remembered for this clone.",
        "If the specs changed in the repo, press **Refresh** above the list to read the tests afresh.",
        "Choose how the browser shows: **Browser hidden**, **Browser shown** or **Debug**. Debug pauses at the start of every test, so a debug run of more than one test asks first; press **Run in debug** to go ahead or **Cancel**.",
        "Press **Run picked**, which shows how many are ticked. **Run all** runs every test in the clone, and **Re-run failures** runs again the ones that failed last time.",
        "To check first, press **Preview**: it shows how many tests would run, the run list and the exact command, without running anything.",
      ],
    },
    {
      title: "Current repo: watch a run, stop it, and read the report",
      steps: [
        "Before a run starts, the app counts what Playwright would run. If that count does not match the tests you picked, the run does not start, and the message gives both numbers. Use **Refresh** above the list, then run again.",
        "The output appears in the **Output** panel as it happens, and the panel follows the newest line until you scroll up. **Stop**, at the top of the panel, ends the run and every process it started.",
        "When the run ends, the top of the Output panel says whether it passed, ended with failures or was stopped, and the run's report opens in your browser.",
        "Under **Reports**, every past run is listed by date with its passed and failed counts. Press **Open** beside one to read its report again.",
      ],
    },
    {
      title: "Manage the repo's test accounts",
      steps: [
        "On the **Accounts** tab, a table shows each account's key, username, employee number, display name (with its supervisor), title, and how many specs and other files use it. **Refresh** on the tab reads them afresh.",
        "The eye button at the end of an account's row (**Show password**) shows that account's password; press it again (**Hide password**) to hide it. Passwords are hidden until you ask, and hidden again after any change.",
        "Press **Add account** and fill in its key, username, password and the rest, or use the **Edit**, **Rename** or **Delete** button at the end of an account's row. The form opens in a window. Edit changes one field at a time: pick the field and type the new value, or leave it empty to clear an optional field.",
        "Press **Preview** to see what the repo's npm run users command will change. Nothing is written yet. Press **Apply** to make the change, or **Cancel**. Editing the form again drops the preview, so preview again before you apply.",
        "The repo's own checks apply: a rename rewrites every spec and test case that names the account, an account still in use cannot be deleted, and a changed username or password clears that account's saved session. When the repo refuses, its own message is shown.",
        "While an add or a password change runs, the password is visible in the Windows process list for a few seconds, because the repo's command takes it on its command line. It is never kept in a file or in the app's log.",
      ],
    },
    {
      title: "Current repo: keep its copies of your scripts current",
      steps: [
        "New tests go to the new repo, so the current repo's **Sync** only updates cases it already has.",
        "On the **Sync** tab, every case of the project with an Auto Test script is listed with its state. **Current**: the script has not changed since it was exported. **Out of date**: the script changed after the export, and the line under it says what changed. **Not in this repo**: the clone does not have it, so it cannot be ticked. **In the repo (not from this app)**: the repo has it, but this app did not export it, for example because someone wrote it by hand. **Excluded in the repo**: the team left it out of the repo on purpose, so nothing here ever writes it.",
        "Press **Update out of date** to update every out-of-date case, or tick cases and press **Update ticked**. **Refresh** reads the states again.",
        "Update out of date never touches a case that is in the repo but not from this app. To replace one on purpose, tick it and press **Update ticked**.",
        "Update replaces each case's raw spec and rewrites its section in the test-case file from Azure DevOps. The repo's Added by engineer, Also and Assertion floor blocks stay as they are, and so does every other section and file.",
        "Each updated case is listed with its file. An updated raw spec still needs /gen-test steps 4, 5, 6 and 7 in the repo to become a finished spec: **Finish in the repo**, below the list, gives the prompt for that.",
      ],
    },
    {
      title: "Current repo: say where cases go and who they run as",
      steps: [
        "On the **Sync** tab, press **Areas and accounts**. It lists the cases the repo already has. Nothing in the repo changes until the next Update.",
        "Under **Mappings**, give each area its folder (the feature's folder path under suites; the list offers the repo's own paths as you type, and takes a path that is not listed too) and pick which repo user each of your accounts signs in as.",
        "An area can also be spread over several folders. Under the area's name, change the select that reads **One folder** to **Group of folders**. Pick the parent folder in the box that appears, then tick each folder under it that belongs to the area. Type the start of a name and press **Tick matching** to tick every folder under the parent that starts with it. It only ticks, never unticks, and only the ticked folders count. A ticked folder the clone no longer has is listed as \"not in the clone\" until you untick it. The first time you save an area as a group, each of its cases already in the repo keeps the folder it is in.",
        "Under **Cases**, each case shows the folder it goes to, which is its area's. To send one case somewhere else, press **Own folder** beside it and type or pick its folder; **Area's folder** sends it back with the rest of its area. When a case's title names one of the clone's folders beside its area's folder (or inside it), its folder line reads **Suggested:** with that folder's name, and **Use** sends the case there.",
        "In an area placed as a group, a case reads **Needs a folder** until you pick one from its **Folder for** list, which offers only the group's folders. A case with no folder is not updated.",
        "Press **Save** to keep your choices, or **Close** to leave them as they were.",
      ],
    },
    {
      title: "Current repo: finish updated cases",
      steps: [
        "After an Update, **Finish in the repo** shows a ready-made prompt for each test-case file the cases went to. It asks Claude Code to run steps 4, 5, 6 and 7 of the repo's /gen-test on exactly those cases: run the raw specs (the app never runs them) and fix them in place if they fail, then the refactor, the lint and live check, and the run summary. It tells Claude Code not to fetch the tickets again or regenerate the raw specs.",
        "Before the raw specs run, the prompt has Claude Code set the repo's seed to the user each case was exported to run as, and put the seed back afterwards.",
        "One spec runs as one account, so the card says so instead of giving a prompt when it cannot. When the cases of one file run as different accounts, map them to the same account, or update them separately. When they run as a different account than the spec already uses, map them to the spec's account, then update them again. A case whose account is not in the repo's users.json is refused the same way.",
        "A case a spec already has is left out of the prompt and listed: change that test with /edit-spec in the repo.",
        "Press **Copy**, open Claude Code in your clone and paste the prompt. The app only copies the text: it does not start Claude Code or anything else.",
      ],
    },
    {
      title: "New repo: hand Auto Test scripts over",
      steps: [
        "On **Auto Test**, pick the Product Backlog Item, press **More** and choose **Export to Playwright**. The Playwright tab opens with the export window over it. The window always works with the new repo, whichever repo the tab was showing. If you have not chosen its folder yet, press **Choose folder** and pick your clone of PHR-QADEV-AUTOMATION.",
        "The cases with a script are listed with their state, and the ones the repo has no current test for are ticked. Under a title you see what is worth knowing first, such as a step that publishes, records that must exist, or checks Playwright has no form for. A case that cannot be prepared says why.",
        "A case marked **Case changed** changed in Azure DevOps after its script was written. Bring its script up to date in Auto Test first: until then it cannot be ticked. **Could not check whether the case changed** does not stop you, but read the case before you use the test.",
        "Press **Prepare**, which shows how many cases it takes. For each case the app writes one hand-over file into the clone, under .qa-runs, a folder git ignores. If one file cannot be written, none is. Nothing is run, committed or pushed, and no test is written yet.",
        "A hand-over file holds the case's steps with the script's own steps as Playwright code, the menu path, the name of the account, the data the case needs, and what to clean up. Passwords, user names and connection details are left out, and an address is shortened to its path. A secret typed into an ordinary field, that is no saved account's password, cannot be recognised, so look through the file if a case has one.",
        "Under **Prepared**, each case has a card with **Copy prompt**. Open Claude Code in the new repo and paste the prompts one case at a time: the repo's /qa-test-gen works on one case and asks you questions as it goes. **Open folder** shows the files.",
      ],
    },
    {
      title: "New repo: see which tests fell behind their script",
      steps: [
        "The new repo's **Sync** tab lists every case of the project that has a script or was handed over, with where its test stands.",
        "**Not in the repo**: it has a script and no test. **Handed over**: it was prepared, and there is no test yet. **Up to date**: the test was written from the script as it is now. **Script changed**: the script changed since, and the line under it says what. **Not linked to TCM**: the repo has a test that does not say it came from this app. **No script**: it was handed over and its script is gone.",
        "The app knows this from one comment line above the test, starting with TCM script:, which the prompt asks Claude Code to add. Leave that line in place. A test without it reads **Not linked to TCM**, however good it is.",
        "Tick cases and press **Prepare** to write their hand-over files afresh. **Tick all** leaves out the tests that are up to date and the ones not linked to TCM: tick those yourself. For a case that already has a test, the prompt asks Claude Code to change that test instead of writing a new one.",
        "A prepared case keeps **Copy prompt** in its row for as long as its file matches the script, so you can carry on another day.",
        "**Refresh** reads the repo and the cases again.",
      ],
    },
    {
      title: "New repo: choose the folder and an environment",
      steps: [
        "Press **Choose** or **Change** and pick your clone of PHR-QADEV-AUTOMATION. It has to be on the framework/restructure branch and fully pulled; if it is not, the app says so and keeps what you had.",
        "Choose an environment in the **Environment** list. There is no default, so until you choose one, no tests are listed and nothing runs. The app remembers your choice for this folder.",
        "An environment that cannot be used is listed but cannot be chosen, with the reason in brackets. **not set up here**: the clone has no settings file for it, so set that environment up in the repo first. **two settings files**: the clone has more than one for it, which the repo refuses, so keep one. **profile cannot be read**: check that environment's profile in the repo. The app only checks that a settings file is there and never opens it.",
        "Beside the list, **Shared with other people** means others use that environment's data too, and **Version** shows the application version it is set to.",
        "The badge beside it reads **All good** when nothing stops the tab. **No node_modules**: run npm install in the clone. **Node not found**: install Node.js and restart the app. **No environment chosen**: choose one. Point at a badge in the health line to see what to do.",
        "**Overview** counts the modules, specs and environments, and lists each module with its number of specs.",
      ],
    },
    {
      title: "New repo: run tests",
      steps: [
        "On the **Runner** tab, the tests of the chosen environment are listed as a tree. Which tests appear depends on the environment. A test shows every case number it covers. Tick the tests or branches you want; the ticks are remembered for each environment.",
        "A greyed out test cannot be run from here, and the line under it says why: it changes a setting for the whole environment, or it signs in by itself. **Run all** and the tick boxes of a branch leave these out. Tests that run only in other browsers are not listed.",
        "Press **Run picked** for the ticked tests or **Run all** for every test you could tick. **Preview** shows how many tests would run and the command, without running anything. Choose **Browser hidden**, **Browser shown** or **Debug** as usual.",
        "**Re-run failures** runs what failed in the newest report the app made in this environment. Failures from a run you started in a terminal are not offered. If sign-in or another setup step failed, it says so: use **Run picked** instead. Failed tests that are no longer in the list are left out, with a warning.",
        "A run needs your yes the first time in an environment each time the app is open, every time you press **Run all**, and when **Debug** would run more than one test. The window names the environment and the number of tests. It signs in to the environment's test accounts, which may end other people's sessions on them, and it can create and remove data there. Press **Run in** (followed by the environment's name) or **Cancel**.",
        "A ticked or failed test whose title contains > or \u203A cannot be run on its own, so its whole file runs. The app then asks every time, saying how many you picked, how many will run and why, and **Preview** says the same.",
        "If the sign-in or another setup step fails, the result reads **Sign-in or another setup step failed, so no test ran.** The **Reports** list shows the runs of the chosen environment; press **Open** beside one to read it. The app keeps the newest 20 reports of this folder.",
        "When a run ends while the Runner is open, its report opens in your browser by itself.",
      ],
    },
    {
      title: "New repo: stopped and cut-off runs",
      steps: [
        "Press **Stop** at the top of the **Output** panel.",
        "A stopped run does not reach the repo's clean-up, so records it made may be left, and records it changed may not be put back. A later run does not fix that. A stopped run also leaves no report, so **Re-run failures** uses the run before it.",
        "The Runner shows each stopped run with its clean-up command. Press **Copy**, then run the command in the repo yourself: the app does not run it.",
        "A run cut off by closing the app, by an update or by a crash does not reach the clean-up either. It is listed the same way, with its command, when you come back.",
        "Press **Done** beside a run when you have dealt with it, to remove it from the list. The list is also cleared when a different account signs in, so deal with it first.",
      ],
    },
    {
      title: "New repo: see which test cases have a test",
      steps: [
        "Open the **Coverage** tab. It covers every case in the repo, not only the Product Backlog Item you have open.",
        "The repo keeps its own record of which cases are automated. The totals and the module rows come from that record. With an environment chosen, the app also lists that environment's tests and says beside each case whether its test runs there; the line at the top reads **Checked against the tests of** and the environment. Without one, you see the record only. **Stop** ends the check.",
        "Each case has a state from the record. **Automated**: it has a test. **Not automated**: it has no test; a **Blocked:** line gives the reason when the record has one. **Case changed since**: the case changed after its test was recorded.",
        "With an environment, a case can also read **Runs here** or **Some tests run here**; **Other release**: its test is for another version of the application; **Settings test**: it cannot be run from the app; **No test in this environment's list**; or **Record out of date**: the record and the repo's tests disagree.",
        "Open a module to see its cases and the tests that cover them. A case number opens the case in Azure DevOps. A long module shows the first 50 until you press **Show all**.",
        "Search by case number or title, and press **No test** to show only cases that have no test at all.",
        "**Not in the coverage record**, at the end, lists cases that have a test but are missing from the record. Its titles are test titles. It needs an environment.",
        "**Refresh** reads the record again and lists the environment's tests afresh.",
      ],
    },
  ],
};
