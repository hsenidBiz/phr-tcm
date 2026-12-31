/**
 * In-app changelog. RELEASE RULE: every release adds its entry here (newest
 * first) BEFORE running release-v2.ps1 - the post-update "What's new" modal
 * only fires when an entry newer than the last-seen version exists, so a
 * release without an entry updates silently.
 *
 * A release build lists releases only (see `changelogFor`), so a release's
 * entry carries the user-facing lines of the betas that led to it.
 */

// The startup helpers live in their own module so App can use them without
// loading the entries below; re-exported so imports from here keep working.
import { compareVersions, isBetaVersion } from "./changelogSeen";
export {
  compareVersions,
  isBetaVersion,
  markChangelogSeen,
  SHOW_CHANGELOG_EVENT,
  updatedFrom,
} from "./changelogSeen";

export type ChangelogEntry = {
  version: string;
  date: string; // YYYY-MM-DD
  items: string[];
};

export const CHANGELOG: ChangelogEntry[] = [
  {
    version: "2.5.4-beta.4",
    date: "2026-12-31",
    items: [
      "Export to Playwright now works with the new PHR-QADEV-AUTOMATION repo: it writes a hand-over file for each ticked case and gives you a prompt to paste into Claude Code, which writes the test",
      "The hand-over file leaves out saved passwords, site addresses and sign-in tokens. Read it before you share it: a secret typed into an ordinary field cannot always be recognised",
      "Playwright, new repo: a Sync tab shows which cases have no test yet, and which tests fell behind their script or their test case",
      "Playwright, current repo: Sync now only updates the tests already there, because new tests go to the new repo. Folder and account choices moved to Areas and accounts on the Sync tab",
      "Skill Finder: each plugin's icon now shows what the plugin is for",
      "AI Bridge and Skill Finder find newer installs of Claude Desktop, which keep their files in a different folder",
    ],
  },
  {
    version: "2.5.4-beta.3",
    date: "2026-12-31",
    items: [
      "Skill Finder (Experimental) has a new look: choose your role at the top for its recommended skills, then search and filter everything else below",
      "Skill Finder also lists the plugins in Anthropic's official list, with a category filter and who publishes each one. Select a card's name for its details, or to remove it",
      "Skill Finder works on a computer that has Claude Desktop but not Claude Code",
      "AI Bridge: API templates and Network tools now share one box, API and network access",
      "Test Case Generator: the pulse on a journey runs round the outline of each shape before it carries on along the line",
    ],
  },
  {
    version: "2.5.4-beta.2",
    date: "2026-12-31",
    items: [
      "Playwright: the tab can now open the new PHR-QADEV-AUTOMATION repo beside the current one. Choose its folder once, then switch between the two at the top",
      "Playwright, new repo: pick an environment, then list, run and stop its tests and open their reports. The app asks before the first run in an environment and before every Run all, because a run signs in to shared test accounts and can create data",
      "Playwright, new repo: a run that was stopped, or cut off by closing the app, is listed with the command that cleans up after it",
      "Playwright, new repo: the Coverage tab shows which test cases have a test, and whether that test runs in the environment you chose",
    ],
  },
  {
    version: "2.5.4-beta.1",
    date: "2026-12-30",
    items: [
      "Auto Test: before a run switches between the Admin and Self Service sides, it waits for the page to finish loading, so a slow answer cannot put the old side back",
      "Run Tests: there is space between the column headings and the first group",
    ],
  },
  {
    version: "2.5.3",
    date: "2026-12-30",
    items: [
      "Auto Test: when data a case needs is missing, the run builds it before the case starts and puts it on the Clean up list. This happens only in an environment marked Test environment, and records also need Database Access to be on. A case whose data could not be built is Blocked with the reason",
      "Auto Test: a run switches to the Admin or Self Service side an area needs, and areas remember whether Group Menu Items was on",
      "Auto Test: PeoplesHR's page loading error is closed during a case, and a run waits for slow pages before clicking",
      "Auto Test: a Case changed badge marks a script whose test case was edited in Azure DevOps after the script was written, and shows which steps differ",
      "Auto Test: a Must not save case you watch is stopped from saving from its sign-in on, and a case you stop while it is opening counts as stopped",
      "Auto Test: the Assistants card lists each assistant's recent tool calls",
      "Pull Requests: the pipeline history and logs are one window. It opens on the step that failed or is running, shows errors and warnings under the log, and keeps itself up to date",
      "Pull Requests: work items and reviewers sit at the side and stay in view while you scroll, and only the first two comment threads show until you choose View more",
      "Pull Requests and Board: rest the pointer on a linked work item or a pull request label to see a short preview",
      "Work board: pick a person on an Area board to see all of their items, and a large area says how many items it is showing out of how many",
      "Work board: one Filters button replaces the Assignee and Type lists, and each choice shows as a chip you can remove",
      "AI assistants can list your environments and switch to one marked Test environment. A message says when they do, and you can turn it off in AI Bridge. Assistants can never create, edit or delete an environment",
      "In a test environment, AI assistants can add test logins from its database to your accounts. The app reads the passwords itself and never shows them to the assistant, and assistant queries that name the password column are refused",
      "Importing test cases: an id in quotes that is not a plain whole number, such as \"1e3\", creates a new test case with a warning instead of updating the wrong work item",
      "Test case text keeps (*) exactly as typed, so a step with two COUNT(*) no longer loses its asterisks in Azure DevOps",
      "Keyboard and screen readers: every action on suite rows, pull request rows and Work board cards can be reached with Tab, and typing a letter in a More menu jumps to an item",
      "Settings → General has a new Experimental features switch, off unless you turn it on, for features that are still being tried out",
      "Experimental: the Test Case Generator follows the test case generation skills for a feature with your AI assistant, from its wiki page to an analysis with user journeys and open questions, a test design with a mind map, and test cases sent to the queue. TCM asks before anything is written to the wiki",
      "Experimental: Skill Finder adds the phr-foundry skills recommended for your role to Claude Code, and Settings → Skills installs and updates the skills TCM uses",
      "Experimental: Skill previews show a skill as a preview page that updates while your assistant changes it",
    ],
  },
  {
    version: "2.5.3-beta.35",
    date: "2026-12-30",
    items: [
      "Auto Test: missing data is now also built for a Must not save case, before it starts; the case itself still cannot save",
      "Auto Test: a Must not save case you watch is now stopped from saving from its sign-in on, not only from its first step",
      "Pull Requests: work items are now above the reviewers",
      "Pull Requests and Board: rest the pointer on a linked work item or a pull request label to see a short preview",
      "Search Suites and Auto Test: the More menus have icons, and typing a letter jumps to an item",
    ],
  },
  {
    version: "2.5.3-beta.34",
    date: "2026-12-29",
    items: [
      "Auto Test: a run now switches to the Admin or Self Service side an area needs, even with a sign-in you saved earlier",
      "Auto Test: areas remember whether Group Menu Items was on, and older areas learn their side and menu setting from runs",
      "Auto Test: a case at an area with no saved side says which side it was opened on; if that screen is wrong, record the area again",
      "Auto Test: PeoplesHR's page loading error is now closed during a case, and the case is marked Error pop-up closed with its result unchanged",
      "Auto Test: before clicking, a run waits for a slow home page to fill and for the busy cover some screens show",
      "Auto Test: when an area cannot be reached, the message says which side and menu setting were used",
      "Auto Test: a case you stop while it is opening or signing in now counts as stopped, no longer suggested as Failed",
    ],
  },
  {
    version: "2.5.3-beta.33",
    date: "2026-12-29",
    items: [
      "Auto Test: when data a case needs is missing, the run now builds it before the case starts, once in a run",
      "Auto Test: the case, the run's review, Past runs and the report show what was built, and it goes on the Clean up list",
      "Auto Test: nothing is built outside a test environment or for a Must not save case, and records are only built while Database Access is on. A case whose data could not be built is Blocked with the reason",
      "Auto Test: a watched case that needs a record is now Blocked when no database is set up, as in an unattended run; before, it ran without the check",
    ],
  },
  {
    version: "2.5.3-beta.32",
    date: "2026-12-29",
    items: [
      "Pull Requests: a pipeline log no longer shows colour codes such as [92m; those lines now appear in the colour the script gave them, and Copy log leaves the codes out",
      "Pull Requests: a pull request shows its first two comment threads, unresolved ones first, with a View more button for the rest",
      "Pull Requests: reviewers moved to the side, above the work items, and both stay in view while you scroll",
    ],
  },
  {
    version: "2.5.3-beta.31",
    date: "2026-12-29",
    items: [
      "Pull Requests: in the pipeline window, a step's issues now sit under its log with a title and the number of errors and warnings",
      "Pull Requests: warnings on a pipeline step show in amber below the errors; before, every issue was red",
    ],
  },
  {
    version: "2.5.3-beta.30",
    date: "2026-12-29",
    items: [
      "Pull Requests: the pipeline history and the logs are now one window, with the runs, stages, jobs and steps on the left and the picked step's log beside them; drag the line between them to resize",
      "Pull Requests: the pipeline window opens on the step that failed or is running, highlights error lines, can wrap or scroll long lines, and keeps itself up to date while a pipeline runs",
      "Pull Requests: a log opened while its step was running no longer stays cut off after the step finishes",
      "Board: one Filters button replaces the Assignee and Type lists, and each choice shows as a chip you can remove",
      "Auto Test: the Assistants card lists each assistant's recent tool calls, with how long each took and whether it worked",
    ],
  },
  {
    version: "2.5.3-beta.29",
    date: "2026-12-29",
    items: [
      "Auto Test: a Case changed badge marks a script whose test case was edited in Azure DevOps after the script was written; open the case to see which steps differ, with the old and new words",
      "Auto Test: a Case changed button above the list shows only those cases, and Script still fits clears the badge when the script needs no change",
      "Auto Test: a run marks the cases that had changed when it ran",
      "AI assistants are told which steps of a test case changed since its script was written, and which are still to update after a repair",
    ],
  },
  {
    version: "2.5.3-beta.28",
    date: "2026-12-28",
    items: [
      "Importing test cases: an id in quotes that is not a plain whole number, such as \"1e3\", creates a new test case with a warning instead of updating the wrong work item",
      "Database queries from an assistant that write the password column with look-alike or invisible characters are refused in more cases",
      "Test case text keeps (*) exactly as typed, so a step with two COUNT(*) no longer loses its asterisks in Azure DevOps",
    ],
  },
  {
    version: "2.5.3-beta.27",
    date: "2026-12-28",
    items: [
      "AI assistants can list your environments and switch to one marked Test environment; a message says which assistant switched and where to",
      "AI Bridge: turn off Let the assistant switch environments in the Environment card to keep switching to yourself; assistants can never create, edit or delete an environment",
      "An assistant's switch is refused while something is running, another assistant is working, or you have unsaved work open, and your own switch always wins",
      "In an environment marked Test environment, AI assistants can search the test logins in its database, add the ones they pick to your accounts, and sync the saved accounts with the database; the app reads the passwords itself and never shows them to the assistant",
      "Database queries from an assistant that name the password column, or select everything from the accounts table, are refused",
      "Auto Test: open dialogs and run setups close when the environment changes, so nothing is saved to or run in the wrong one",
    ],
  },
  {
    version: "2.5.3-beta.26",
    date: "2026-12-28",
    items: [
      "Work board: pick a person on an Area board to see all of their items, not only those among the 500 most recently changed",
      "Work board: the assignee list on a large area offers everyone with items in it, including people who have since left the team",
      "Work board: a large area now says how many items it is showing out of how many, and that search looks only at those",
      "Work board: a column draws 100 cards at a time, with a button to show more",
      "Work board: the board says how many items it found for a chosen person, and how many removed items it is not showing",
    ],
  },
  {
    version: "2.5.3-beta.25",
    date: "2026-12-18",
    items: [
      "Keyboard and screen readers: suite rows in Search Suites and pull request rows now have their actions as real buttons beside the row, and Work board cards open from their title button, so every action can be reached with Tab",
      "A few background tasks that could fail without a trace now note the failure in the log",
      "Some text checks are faster on very long input, and file reads and writes no longer hold up other work while they run",
    ],
  },
  {
    version: "2.5.3-beta.24",
    date: "2026-12-15",
    items: [
      "Test Case Generator follows the 12 December test case generation skills: test case titles carry the functional layer instead of an area, and tags are the module and the feature",
      "Test Case Generator: a feature page with no ID gets its own key for attachment names, and a workspace moves to its own key while no attachment uses the old one, with a note saying so",
      "Test Case Generator: attachments on the wiki are read back whatever key their names carry, and a name the wiki says already exists is taken and the next one is used",
      "Test Case Generator: when no page is chosen as a requirement, the feature page itself waits to be sorted",
      "Test Case Generator: cases already in the queue get the new titles and tags once before upload, and a skill copy from before 12 December is flagged with a request to update it",
    ],
  },
  {
    version: "2.5.3-beta.23",
    date: "2026-12-15",
    items: [
      "Test Case Generator: wiki page names in the feature search show spaces where the wiki stores dashes, the way the wiki itself shows them",
    ],
  },
  {
    version: "2.5.3-beta.22",
    date: "2026-12-15",
    items: [
      "Test Case Generator: wiki page names in the feature search show their hyphens instead of %2D",
      "Test Case Generator: the feature search is wider and shows more of each page's location",
    ],
  },
  {
    version: "2.5.3-beta.21",
    date: "2026-12-15",
    items: [
      "Test Case Generator: click a box or test case on the mind map to keep its branch highlighted; click it again, click the background or press Esc to clear",
      "Test Case Generator: the mind map's show and hide buttons are now an eye, so they no longer look like a dropdown",
      "Test Case Generator: labels on the user journeys' lines no longer run into the next step",
    ],
  },
  {
    version: "2.5.3-beta.20",
    date: "2026-12-15",
    items: [
      "Test Case Generator: the user journeys sit closer together, so more of a journey fits on screen",
      "Test Case Generator: the Analysis tab's count of waiting questions now sits beside the tab name",
    ],
  },
  {
    version: "2.5.3-beta.19",
    date: "2026-12-14",
    items: [
      "Board: on a narrow column, a card's pull request chips and long tags now wrap inside the card instead of being cut off at its right edge",
    ],
  },
  {
    version: "2.5.3-beta.18",
    date: "2026-12-14",
    items: [
      "Test Case Generator (Experimental): the test case mind map on the Design tab is now interactive, in the same style as before - hover a branch to light it up, fold any branch to one line with its test case count, Expand all and Collapse all in the top bar, and the keyboard reaches every branch and test case",
    ],
  },
  {
    version: "2.5.3-beta.17",
    date: "2026-12-14",
    items: [
      "Test Case Generator (Experimental): you answer the analysis questions as one role at a time - pick BA or Solution Engineer at the top and only that role's questions show; with no role chosen every question shows but can't be answered yet",
      "Test Case Generator (Experimental): the questions now sit below the analysis, and the Analysis tab shows how many are waiting, with a link at the top that takes you to them",
      "Test Case Generator (Experimental): the Document updated box is gone; the skill records which document it changed, and an existing note still shows under the answer",
    ],
  },
  {
    version: "2.5.3-beta.16",
    date: "2026-12-14",
    items: [
      "Test Case Generator (Experimental): the user journeys chart is back to its original look, with pale boxes, a diamond for decisions, pill-shaped ends and the UAC labels on each box's edge, in the app and in the picture published to the wiki",
      "Test Case Generator (Experimental): the key for the journeys chart and the test case mind map now sits in the bar above each chart, also in full screen",
      "Test Case Generator (Experimental): the Back button after a UAC link now floats at the bottom left of the window, so it is always in view",
    ],
  },
  {
    version: "2.5.3-beta.15",
    date: "2026-12-11",
    items: [
      "Test Case Generator (Experimental): after you open a UAC reference in Documents, a Back button (or Alt+Left) returns you to where you were in Analysis, with the same sections open, the same place on the page and the link you pressed highlighted",
    ],
  },
  {
    version: "2.5.3-beta.14",
    date: "2026-12-11",
    items: [
      "Test Case Generator (Experimental): Clear no longer gets stuck on test cases that were sent to the queue but never uploaded: it says how many there are and offers to discard them and move the feature to History",
      "Test Case Generator (Experimental): clearing a feature also takes its queued test cases out of Import Test Cases, so they cannot be uploaded afterwards",
    ],
  },
  {
    version: "2.5.3-beta.13",
    date: "2026-12-11",
    items: [
      "Test Case Generator (Experimental): answer the open questions in the app for an analysis that is only on this computer or not yet published; the answers are saved in the feature's workspace",
      "Test Case Generator (Experimental): Send to queue finds the PBI under the feature by itself, offers a choice when there are several, and switches the PBI bar to it",
      "Test Case Generator (Experimental): the assistant can reuse shared steps in a test design instead of writing a script to repeat them",
      "Test Case Generator (Experimental): a progress bar shows while a publish updates the wiki",
      "Test Case Generator (Experimental): journeys use standard flowchart shapes (User input, Process, Decision, Outcome), in the app and in the published picture",
      "Test Case Generator (Experimental): clicking a step in the journeys chart lights only the steps that lead to it, and the pulse moves at an even speed",
      "Test Case Generator (Experimental): a page that a publish will add shows its contents rather than a list of added lines",
      "Test Case Generator (Experimental): the assistant's questions show tables and lists properly",
      "Test Case Generator (Experimental): neater feature search results, with where each page sits in the wiki",
    ],
  },
  {
    version: "2.5.3-beta.12",
    date: "2026-12-11",
    items: [
      "Test Case Generator (Experimental): Clear moves a feature's work into History, where it stays readable",
      "Test Case Generator (Experimental): the journeys chart's step filter and legend are in full screen too",
      "Test Case Generator (Experimental): click a step in the journeys chart to light its path",
      "Test Case Generator (Experimental): click a UAC in the Edge cases table or a question's table to see where it comes from in Documents",
    ],
  },
  {
    version: "2.5.3-beta.11",
    date: "2026-12-11",
    items: [
      "Skill Finder recognises a plugin that has to be added from a terminal more reliably, and shows the command to run",
    ],
  },
  {
    version: "2.5.3-beta.10",
    date: "2026-12-11",
    items: [
      "Skill Finder (Experimental, under Tools): pick your role and add the phr-foundry skills recommended for it to Claude Code in one go, or add and remove any kit on its own",
      "Each skill shows what it does, and TCM asks before adding or removing anything",
      "Also worth a look: superpowers, ui-ux-pro-max and unslop, ready to add",
    ],
  },
  {
    version: "2.5.3-beta.9",
    date: "2026-12-10",
    items: [
      "Test Case Generator (Experimental): the Analysis tab now draws a feature's user journeys in TCM's own style, with step cards, lanes you can fold, a key to the step kinds, and a filter that shows the steps for one acceptance criterion",
      "Open the journeys in full screen; your folded lanes and filter come with you",
      "Press a UAC badge to open the documents at that criterion, or a question badge to answer that question straight away",
    ],
  },
  {
    version: "2.5.3-beta.8",
    date: "2026-12-10",
    items: [
      "Test Case Generator (Experimental): answer the open questions on a feature's Questions and answers wiki page right in TCM, look at the change, then save it to the wiki with your name and today's date filled in",
      "No skill installed? Find the feature's wiki page and choose Answer its questions, with no workspace needed",
      "Publishing a skill's pages now warns when it would remove or change answers already given on the wiki",
    ],
  },
  {
    version: "2.5.3-beta.7",
    date: "2026-12-10",
    items: [
      "Skills (Experimental): the skill tools and the /tcm:generate-test-cases and /tcm:convert-skill commands now work only in the folders you choose in Settings → Skills → Skill folders, instead of everywhere on this computer",
      "Test Case Generator shows which folders it is set up for, with a button to set one up",
    ],
  },
  {
    version: "2.5.3-beta.6",
    date: "2026-12-10",
    items: [
      "Skill previews (Experimental, under Tools): ask your assistant to run /tcm:convert-skill on a skill, and TCM shows the skill as a preview page, with sample data clearly labelled, that updates as the assistant changes it and can be removed",
      "Test Case Generator: wiki headings written in bold right after the # (like #**Description** or ###**1.1 Description**) now show as headings",
      "The user journeys and the test case mind map have a Full screen view; Esc or Exit full screen closes it",
    ],
  },
  {
    version: "2.5.3-beta.5",
    date: "2026-12-10",
    items: [
      "Test Case Generator: document names in the Documents list are readable again, and wiki headings written without a space after # (like #Description) show as headings",
      "The user journeys and the test case mind map can be zoomed and panned, and open zoomed out to show the whole diagram",
      "Set up another feature now folds away behind a button once a feature is set up, and the stage table's notes read as sentences",
    ],
  },
  {
    version: "2.5.3-beta.4",
    date: "2026-12-10",
    items: [
      "The test case generation skills now follow their latest versions, and all three show Ready for TCM in Settings → Skills",
      "Setting up a feature now finds its wiki page more reliably: an empty feature page whose content sits in sub-pages works, sub-pages at any depth are read, and page paths written with dashes for spaces are found",
      "Setup sorts the feature's pages into requirement and solution pages and asks you about any it could not sort. Files and pictures the pages link to are downloaded with them",
      "A feature can be set up as Local only: nothing is published to the wiki or uploaded until you turn uploads back on",
      "Test Case Generator shows the Module, Feature and Area names, a Local only badge and option, pictures inside the requirement and solution pages, and each test case's full title and tags as they will be uploaded",
      "Uploaded test cases now carry the full title (Feature | Area | Verify …) and their requirement tags",
    ],
  },
  {
    version: "2.5.3-beta.3",
    date: "2026-12-10",
    items: [
      "With Experimental features on, a new Test Case Generator screen in Test Case Management follows the test case generation skills for a feature: find the feature's wiki page and copy the setup line for your AI assistant, read the downloaded requirement and solution pages, see the analysis with its journey diagrams, edge cases and open questions, and the test design with its mind map and test cases",
      "Send to queue puts the designed test cases on the selected PBI's queue, ready to review and upload in Import Test Cases",
      "When the assistant asks you to review, confirm or publish, the question appears on the screen. Before anything is written to the wiki, each page shows what will change, line by line, the way test case changes are shown before an upload",
      "The /tcm:generate-test-cases command is now available to your AI assistant while Experimental features are on",
    ],
  },
  {
    version: "2.5.3-beta.2",
    date: "2026-12-10",
    items: [
      "Settings → Skills: each installed skill now shows Ready for TCM, Not ready for TCM with the reason, or No TCM tools, in place of Not mapped for TCM",
      "With Experimental features on, an AI assistant connected to TCM can start the test case generation skills here: set up a workspace from a feature's wiki page, draw the journey and test design diagrams, and send the designed test cases to the selected PBI's queue for you to review and upload in TCM",
      "Publishing the analysis and design to the wiki, and the /tcm:generate-test-cases command, arrive with the Test Case Generator screen in a later update",
    ],
  },
  {
    version: "2.5.3-beta.1",
    date: "2026-12-09",
    items: [
      "Settings → General has a new Experimental features switch. It is off unless you turn it on, and it shows features that are still being tried out",
      "With Experimental features on, Settings has a Skills card: it lists the skills on phr-foundry, the shared skill library on GitHub, and installs, updates and removes them. You can also add skills from a folder on this computer; TCM reads that folder where it is and never changes it",
      "Each skill shows which TCM tools it is set up to use, or Not mapped for TCM when it has no TCM settings yet",
    ],
  },
  {
    version: "2.5.2",
    date: "2026-12-08",
    items: [
      "The Playwright Runner opens much faster after a restart: the test list is kept between sessions however many tests the repo has, so it is listed again only when a spec or the Playwright config changes",
      "When the Runner does list the tests, it lists only the country projects its tree shows, so a large repo no longer runs out of time while listing",
      "In the Pull Requests repository filter, a repository you tick while searching joins the other ticked ones at the top once you clear the search",
      "The Settings button in Auto Test now reads Auto Test Settings, so it is not mistaken for the app's own Settings",
    ],
  },
  {
    version: "2.5.1",
    date: "2026-12-07",
    items: [
      "Auto Test scripts can check the database after a save: a read-only check that the right row was saved with the expected value. It needs Database Access and a database chosen for the environment, and the script editor shows each check as a sentence with its query underneath",
      "Auto Test has new checks: a colour by name, an element centred or aligned with another, how many sheets a downloaded workbook has, text that showed at any point during a step, and that no message or error appeared. A new scroll step brings an element or the end of a page into view",
      "When an assistant writes a script, it can see what is typed in number, date and time inputs and in fields without a label, so it checks a typed value instead of leaving the step unchecked. Password, PIN and other secret fields never show their value",
      "Steps covered by the area walk and clean-up steps are labelled as such instead of Not checked, so the steps that really are unchecked stand out",
      "Export to Playwright needs only a case's latest TCM run to have passed, and an area can go to a group of folders: each case gets a suggested folder from the section its script opens or its title, and Use suggested folders sets them all at once",
      "The Runner tab keeps its list of Playwright scripts until something in the scripts folder changes, so it opens quickly again",
      "Database Read Access is now Database Access. It shows the connection in Basic mode, each database in Manage databases has its own Remove login, and Forget login settings lists exactly what it will clear before it does",
      "Edit in Edit environments opens the environment in its own window with Cancel and Save, and the Site address line shows just the site",
      "Restart to update no longer sits on Preparing forever when GitHub stops answering, and a stalled download fails with a message so you can try again",
      "HRM is chosen as your home project by default when you have it",
      "The test map in View In Browser is a tree again, and counts roll up digit by digit",
      "How To Use has an updated Auto Test page for Basic and Advanced, with new sections on execution order, Auto Test settings and database checks",
      "The holiday theme has a star on the tree, icicles, a robin, snow along the bottom of the page and a little celebration when your test cases upload. Click the snowman to see how many days are left",
    ],
  },
  {
    version: "2.5.1-beta.12",
    date: "2026-12-07",
    items: [
      "Maintenance release. Nothing changes in how the app works.",
    ],
  },
  {
    version: "2.5.1-beta.11",
    date: "2026-12-06",
    items: [
      "Behind-the-scenes tidy-up of the Auto Test and assistant code. Nothing changes in how the app works.",
    ],
  },
  {
    version: "2.5.1-beta.10",
    date: "2026-12-05",
    items: [
      "Export to Playwright: \"Keeps <folder> when you save\" now shows only for a case the repo files in that folder. A case filed elsewhere gets a suggested folder instead.",
      "Export to Playwright: area and folder names match regardless of letter case for accented letters too.",
      "Export to Playwright: the \"no feature folders\" hint waits until a parent folder is picked.",
    ],
  },
  {
    version: "2.5.1-beta.9",
    date: "2026-12-05",
    items: [
      "Export to Playwright: an area can now go to a group of folders. Each case is matched to its folder from the section its script opens or its title, and Use suggested folders sets them all at once. Cases already in the repo keep the folder they are in.",
    ],
  },
  {
    version: "2.5.1-beta.8",
    date: "2026-12-05",
    items: [
      "The Runner tab keeps its list of Playwright scripts until something in the scripts folder changes, so it opens quickly again after a day away.",
      "Exporting a case to Playwright needs only its latest TCM run to have passed, not two passes in a row.",
      "Database Read Access is now called Database Access. In Basic mode it uses the full width and shows the connection: server, database, which environments use it and who it signs in as.",
      "Manage databases moved to the bottom right of the Database Access card, and \"Forget login settings\" is now one clickable line. It asks first and lists exactly what it will clear.",
      "Each database in Manage databases has a Remove login button, to forget just that database's saved login.",
      "Edit in Edit environments now opens the environment in its own window, with Cancel and Save.",
      "The Site address line in the Auto Test Setup panel shows just the site, not the page it opens on.",
      "HRM is chosen as your home project by default when you have it; otherwise you pick one as before.",
      "Counts now roll up digit by digit, like a wheel turning, instead of just changing.",
      "The holiday theme no longer has the northern lights, and its snow runs smoothly from the tree and the snowman into the snow along the bottom.",
    ],
  },
  {
    version: "2.5.1-beta.7",
    date: "2026-12-02",
    items: [
      "The test map in View In Browser is a tree again, as it was before the diagram redesign.",
    ],
  },
  {
    version: "2.5.1-beta.6",
    date: "2026-12-02",
    items: [
      "In the holiday theme, the stockings on the side bar and the footprints are gone, and a light layer of snow now lies along the bottom of the page instead.",
      "Click the snowman to see how many days are left.",
      "The northern lights now look like the real thing: curtains of light that rise from green to magenta and sway slowly behind the page.",
    ],
  },
  {
    version: "2.5.1-beta.5",
    date: "2026-12-02",
    items: [
      "The Christmas theme has more to look at: a star on the tree, icicles, a robin, footprints in the snow, stockings on the side bar, northern lights, a countdown to Christmas, and a little celebration when your test cases upload.",
      "The Christmas tree now stands in front of the page instead of behind it.",
      "How To Use has an updated Auto Test page for both Basic and Advanced, with new sections on execution order and Auto Test settings, database checks, the Areas and Check sign-in windows, and corrections where it no longer matched the app.",
    ],
  },
  {
    version: "2.5.1-beta.4",
    date: "2026-11-30",
    items: [
      "Restart to update no longer sits on Preparing forever when GitHub stops answering: the check before the download gives up after 30 seconds and uses the release the banner already found, and a download that stops making progress fails with the usual message so you can try again.",
      "If a stalled download is still holding on, trying again says so and asks you to close the app completely and reopen it, instead of blaming your internet connection.",
    ],
  },
  {
    version: "2.5.1-beta.3",
    date: "2026-11-30",
    items: [
      "Auto Test has new checks: a colour by name (for example green or red), an element centred or aligned with another, how many sheets a downloaded workbook has, text that showed at any point during a step, and that no message or error appeared. A new scroll step brings an element or the end of a page into view",
      "Position checks hold on pages that settle slowly",
      "Steps covered by the area walk and clean-up steps are labelled as such instead of Not checked, so the steps that really are unchecked stand out",
    ],
  },
  {
    version: "2.5.1-beta.2",
    date: "2026-11-30",
    items: [
      "When an assistant writes an Auto Test script, the page it reads now shows what is typed in number, date and time inputs and in fields without a label, so it can check a typed value instead of leaving the step unchecked. Password, PIN and other secret fields never show their value",
    ],
  },
  {
    version: "2.5.1-beta.1",
    date: "2026-11-28",
    items: [
      "Auto Test scripts can check the database after a save: a read-only check that the right row was saved with the expected value, retrying briefly for values the server fills in a moment later. It needs Database Access and a database chosen for the environment",
      "The script editor shows each database check as a sentence with its query underneath, and a Playwright export marks it as a manual check",
    ],
  },
  {
    version: "2.5.0",
    date: "2026-11-27",
    items: [
      "Watch a failed case's video in a player with its steps marked on the timeline: the failed step shows in red, the step list sits beside the video, and you can jump to any step or action. The run report plays each failed case's video the same way",
      "Auto Test can now work on a test suite as well as a PBI: choose Suite in the top bar, or Auto Test from a suite's More menu in Search Suites. Results go to the suite's own test points",
      "While Auto Test runs a watched case, each step is marked on the page with a box and a short label, green when it worked and red when it failed. Passwords and other hidden values are never shown",
      "When you ask an assistant for evidence while it checks a fix, it can record a video of its checks. Recordings appear under Past runs, where you can play, save or remove them",
      "Videos are recorded at the browser page size you set in the new Auto Test Settings, which also sets how many Auto Test browsers can be open at once",
      "Before sending, TCM checks your cases against the project's field rules and names any required field left empty. If Azure DevOps still refuses a case, its row says why in plain words instead of a generic error",
      "Past runs show one line per case, with small Watch and Download buttons for a failed case's video. Flaky cases start folded",
      "The open test case reads step by step, one line per step, with its assumed values and unchecked parts under it",
      "The script view pairs each test case step with the actions that carry it out",
      "Known quirks have their own row in Setup. The Components and Test files dialogs are grouped, searchable and can be folded",
      "API template flows and the test map are easier to read, and a failed template shows where and why it failed right on the flow",
      "Every account picker has a search box, and Add accounts from the database has Select all",
      "An assistant writing or rewriting a script can move it to another of your saved accounts when it says why. An assistant fixing a failed case never changes the account",
      "On a test environment, your assistant can ask TCM to reset an expired password by signing in as that account. It never types a password",
      "Registering Claude Code from AI Bridge now works with Claude Code for VS Code",
      "Snow falls gently across the app in December. You can turn it off in Settings",
      "No button label ends in three dots any more, and many smaller layout and wording fixes across Auto Test, the run report and the manual run window",
    ],
  },
  {
    version: "2.4.8-beta.11",
    date: "2026-11-27",
    items: [
      "When you ask an assistant for evidence while it checks a fix, it can record a video of its checks. Recordings appear under Auto Test, Past runs, where you can play, save or remove them",
      "Auto Test videos are now recorded at the browser page size you set in Auto Test settings",
      "An assistant writing or rewriting a script can move it to another of your saved accounts when it says why. An assistant fixing a failed case never changes the account",
      "Every account picker has a search box",
      "The open test case reads step by step, with each step's assumed values and unchecked parts shown under it, and rulings on one line each",
      "The manual run window lines up neatly and its Save button no longer drops off a short window",
      "Before a batch, the setup tasks are a checklist you can tick off, and the remaining cases are grouped by area",
      "On the Assistants card, Stop now reads Stop replay",
      "In the run report, a row can be closed again with the keyboard",
    ],
  },
  {
    version: "2.4.8-beta.10",
    date: "2026-11-26",
    items: [
      "Add accounts from the database has a Select all that ticks every login not yet saved, even the ones your search hides. Ticks are kept while you search, and a count shows how many are selected",
    ],
  },
  {
    version: "2.4.8-beta.9",
    date: "2026-11-26",
    items: [
      "API template flows are easier to read: each stage has a coloured edge for what it does, the arrows are plain, and a legend lists what the colours mean",
      "A failed template shows where and why it failed right on the flow, without hovering",
      "The test map reads as an outline, with each area's case count and a NEW or UPDATE tag on every case",
      "Lines and bars in the test map and run report are easier to see in light and dark themes, and the run report labels its first problem step and its history",
    ],
  },
  {
    version: "2.4.8-beta.8",
    date: "2026-11-26",
    items: [
      "The Auto Test browser marks each step again while you write scripts and when Pause before each action is off. That setting now only adds the pause",
      "The step marker also shows on sites with stricter page security",
    ],
  },
  {
    version: "2.4.8-beta.7",
    date: "2026-11-26",
    items: [
      "While Auto Test runs a watched case, each step is marked on the page with a box and a short label saying what it does: blue for a click, green for typing or choosing, amber for a check, grey for hovering",
      "The box turns green when the step worked and red when it failed, so a failed-case video shows where it went wrong",
      "Passwords and other hidden values are never shown in the label or in a check's result",
    ],
  },
  {
    version: "2.4.8-beta.6",
    date: "2026-11-26",
    items: [
      "The line that shows what your assistants are doing is now one short line, with Open Auto Test when you are elsewhere.",
      "Auto Test has its own Settings: the browser page size, and how many Auto Test browsers can be open at once (five by default, up to eight).",
    ],
  },
  {
    version: "2.4.8-beta.5",
    date: "2026-11-26",
    items: [
      "Snow falls gently across the app in December. You can turn it off in Settings.",
      "On a test environment, your assistant now asks TCM to reset an expired password by signing in as that account, instead of refusing. It never types a password.",
    ],
  },
  {
    version: "2.4.8-beta.4",
    date: "2026-11-25",
    items: [
      "Auto Test can work on a test suite, for cases that have no PBI: choose Suite in the top bar, or Auto Test from a suite's More menu in Search Suites.",
      "Script, run and review a suite's own test cases as you would a PBI's. Results go to the suite's own test points, and bugs link to the test case.",
      "Your assistant knows the current suite and can script its cases.",
    ],
  },
  {
    version: "2.4.8-beta.3",
    date: "2026-11-25",
    items: [
      "Registering Claude Code from AI Bridge now works with Claude Code for VS Code: TCM's tools appear after you restart Claude Code or reload VS Code.",
      "TCM keeps Claude Code's registration in your own Claude settings for each repository, and moves it out of the repository's .mcp.json the next time you press Register. If teammates share that repository, they should update TCM too.",
    ],
  },
  {
    version: "2.4.8-beta.2",
    date: "2026-11-23",
    items: [
      "Accounts has Remove all, and Add accounts from the database has Select all shown.",
      "The video of a failed case now shows the whole flow, from the sign-in to the error.",
      "Run no longer offers to run selected cases whose scripts were cleared.",
    ],
  },
  {
    version: "2.4.8-beta.1",
    date: "2026-11-23",
    items: [
      "When the chosen database's login can only read it, AI Bridge no longer shows the Create, update and delete and Run changes without asking switches, just a line saying so.",
      "Basic mode hides Copy Auto Test data in the Environments dialog, and the button no longer ends in three dots.",
    ],
  },
  {
    version: "2.4.7",
    date: "2026-11-23",
    items: [
      "Auto Run is now called Auto Test. It has a Basic and Advanced view: Basic hides the setup and script editing your assistant looks after and still shows anything that stops a run.",
      "Settings has a Basic mode switch for the whole app. It keeps the screens you need for Auto Test (Run Tests, View Test Cases, AI Bridge and Auto Test), keeps every feature working, and turning it off brings everything back as it was.",
      "Auto Test runs sign in far less often: the next case on the same account carries on in the browser the case before signed in, and a case's setup runs there too. A case that fails in a carried-over browser runs once more in a fresh one, and that run is the result you see.",
      "Auto Test can keep a video of failed and blocked cases, and the run report has a new look: failures grouped by cause, a timeline per failed case, trends, history and a comparison with the previous run.",
      "Accounts: Sync Database refreshes your saved accounts' passwords from the environment's database and lets you search the database's logins and add them as accounts. A blank account key is made from the login when you save.",
      "Database changes follow what the database itself allows: the app checks whether the login can create, update and delete. Changing procedures, views and functions still needs the dev login. Saved databases are managed in a Manage databases dialog.",
      "Assistants see TCM's tools change within seconds of an update or a module being switched, without restarting the editor, and can look up bugs on a PBI, a test case or by id before filing a new one.",
      "Assistants exploring the app read only what changed after each action and can fill a whole form in one step, so script writing finishes sooner.",
      "The Work Manager board has open lanes with a coloured line under each column, and a hidden column is a slim strip you click to show again. File a bug is wider, with its fields side by side.",
      "Pull Requests show descriptions and comments like work item text elsewhere, and Completed lists your 25 most recent completed pull requests across repositories.",
      "Smaller changes: Undo for removed and bulk-edited cases in the upload queue, shared steps shown in the Test Runner, Test files grouped by kind, explained terms on hover, and smoother switches.",
    ],
  },
  {
    version: "2.4.7-beta.27",
    date: "2026-11-23",
    items: [
      "A hidden board column now matches the open ones: a slim strip in its colour, with an eye icon to show it again.",
      "File a bug is wider, with its fields side by side, so there is less to scroll.",
    ],
  },
  {
    version: "2.4.7-beta.26",
    date: "2026-11-23",
    items: [
      "Database changes now follow what the database itself allows: the app checks whether the login can create, update and delete, instead of going by its name. Changing procedures, views and functions still needs the dev login.",
      "Saved databases are managed in a new Manage databases dialog, with a filter, each database's status and a Recheck button, so the AI Bridge card stays short.",
    ],
  },
  {
    version: "2.4.7-beta.25",
    date: "2026-11-23",
    items: [
      "The Work Manager board's columns are open lanes, each with a coloured line under its header and a smaller Hide button.",
      "In Auto Test, Expand all no longer shows when no case matches the filter.",
      "The date picker no longer has a line above Today and Clear.",
    ],
  },
  {
    version: "2.4.7-beta.24",
    date: "2026-11-23",
    items: [
      "Basic mode also hides AI Bridge's tool list and AI Tools Breakdown, and Auto Test's Basic and Advanced switch.",
      "In Basic mode, the tools your assistant is shown, such as Test Suites and Run Results, are always on. Turning Basic mode off brings back your own choices.",
    ],
  },
  {
    version: "2.4.7-beta.23",
    date: "2026-11-20",
    items: [
      "In Basic mode, Auto Test sits below AI Bridge in the sidebar again.",
    ],
  },
  {
    version: "2.4.7-beta.22",
    date: "2026-11-19",
    items: [
      "Auto Test runs sign in far less often: the next case on the same account carries on in the browser the case before signed in, after a quick check that it is still signed in.",
      "A case's setup on the same account runs in that browser too, instead of opening and signing in a browser of its own.",
      "A case that fails in a carried-over browser runs once more in a fresh one, and that fresh run is the result you see.",
    ],
  },
  {
    version: "2.4.7-beta.21",
    date: "2026-11-19",
    items: [
      "Simple mode is now called Basic mode, and the Auto Test switch reads Basic and Advanced.",
      "Basic mode now also hides Manual Entry and the Writing style and Working repositories cards, leaves Auto Test first in the sidebar, and connects your AI tools for the whole computer.",
      "Test files are grouped by kind (spreadsheets, documents, images and more), with their sizes lined up.",
    ],
  },
  {
    version: "2.4.7-beta.20",
    date: "2026-11-19",
    items: [
      "Assistants now see TCM's tools change within a few seconds of an update or a module being switched, without restarting the editor (after one more restart once this update is installed).",
      "The account lookup's password column now defaults to USRACC_PASSWORD on every environment that uses the standard account table.",
      "Switches slide smoothly once when turned on or off, and pages have less space under their titles.",
    ],
  },
  {
    version: "2.4.7-beta.19",
    date: "2026-11-19",
    items: [
      "In Simple mode, when an assistant cannot use a tool, it is told the real reason: no environment chosen yet, or the app not running.",
    ],
  },
  {
    version: "2.4.7-beta.18",
    date: "2026-11-19",
    items: [
      "In Simple mode, AI Bridge no longer shows the API templates and Network tools switches; both stay on, and assistants only read your test cases and write Auto Test scripts.",
      "In an Auto Test report, the lists leave out the start every case title shares, so the part that tells cases apart is visible. Hover a name to see it in full.",
    ],
  },
  {
    version: "2.4.7-beta.17",
    date: "2026-11-19",
    items: [
      "Auto Run is now called Auto Test.",
      "The Simple and Advanced switch on Auto Test now sits beside the title, so the screen starts right under it.",
    ],
  },
  {
    version: "2.4.7-beta.16",
    date: "2026-11-19",
    items: [
      "When an assistant fills a form and stops partway, its answer now says which field stopped it and how many were left, and keeps the notes of every field it filled.",
      "Assistants are told more clearly which earlier step showed a message on the page.",
    ],
  },
  {
    version: "2.4.7-beta.15",
    date: "2026-11-18",
    items: [
      "Assistants exploring the app now see only what changed on the page after each action, so they read less and finish sooner.",
      "Assistants can fill a whole form in one step, and get back the exact actions to save in the script.",
      "Running an API template no longer asks you to turn Simple mode off.",
    ],
  },
  {
    version: "2.4.7-beta.14",
    date: "2026-11-18",
    items: [
      "In Simple mode, an environment marked as a test environment resets an expired password by itself, without the separate Reset expired passwords switch. Passwords are still only ever reset in test environments.",
      "In Simple mode, the Environments dialog hides the account lookup, password expiry query and active session query settings. They keep working as before.",
    ],
  },
  {
    version: "2.4.7-beta.13",
    date: "2026-11-18",
    items: [
      "Your assistant can look up bugs: the ones on a PBI and its test cases, on one test case, or by id, with their repro steps and what each is linked to. It checks for an existing bug before filing a new one.",
      "Run Tests: a long group shows all its rows when you close a group above it, instead of leaving a gap until you scroll.",
      "The assistant activity line under the top bar sits level with its Open button.",
    ],
  },
  {
    version: "2.4.7-beta.12",
    date: "2026-11-18",
    items: [
      "In Auto Run's Simple mode, fixtures stay out of sight even when one fails, scripts can never open pages by address, and the More menu and the step-by-step Run buttons are hidden: Simple runs unattended.",
      "App Simple mode also hides the Playwright tab, keeps Auto Run in its Simple mode, and drops the Tools heading when only Auto Run sits under it.",
      "Run Tests: a long group no longer bounces up and down when you scroll to its end.",
      "Group headings sit evenly between groups, and the list toolbars use one text size.",
      "The work items assigned to you and new mentions notifications list each item on its own, neatly separated.",
    ],
  },
  {
    version: "2.4.7-beta.11",
    date: "2026-11-18",
    items: [
      "Settings has a Simple mode switch. It hides Import, Update, Search Suites, Suite Management, API Templates and Modules, keeps every feature switched on, and your assistant can still use API Templates. New installs start in Simple mode; existing installs are unchanged until you switch it on.",
      "In Simple mode, environments you add get the API write switch and the Network tools on, the number shortcuts follow the rows you can see, and the first-run tour skips the hidden screens.",
    ],
  },
  {
    version: "2.4.7-beta.10",
    date: "2026-11-17",
    items: [
      "Auto Run has a Simple mode: a Simple / Advanced switch at the top of Auto Run. Simple hides the setup and script editing your assistant looks after, and still shows anything that stops a run. Switching Auto Run on for the first time starts in Simple and also turns on API Templates, the Network tools and videos of failed cases.",
      "When the case and the app disagree, the question is now which is right: The app is wrong, The app is right, update the case, or I fixed the data.",
      "The open script card is shorter: one header line, steps Auto Run does itself say Done by Auto Run, and the assistant's notes fold away.",
      "The sidebar group with Auto Run, Playwright and API Templates is now called Tools.",
    ],
  },
  {
    version: "2.4.7-beta.9",
    date: "2026-11-17",
    items: [
      "The Auto Run run report has a new look: failures grouped by what stopped them, a step timeline for each failed case, Insights with trends, History and a comparison with the previous run, a gallery, light and dark, search with filters and keyboard shortcuts, and buttons to copy a failure summary or a prompt for an AI assistant.",
    ],
  },
  {
    version: "2.4.7-beta.8",
    date: "2026-11-17",
    items: [
      "Auto Run can keep a video of failed and blocked cases: turn on Keep a video of failed cases when starting a run. Play or download it from Past runs and the run review, and attach it when raising a bug. Needs a recent Edge; with an older one the run says video was not recorded.",
    ],
  },
  {
    version: "2.4.7-beta.7",
    date: "2026-11-17",
    items: [
      "Upload queue: removing cases that came from a watched file now has Undo too; it puts the case back in the file as well.",
      "Words like recipe, fixture, flow, area, component, quirk, divergence and ruling are explained where they first appear: hover or focus the dotted word.",
      "Fill passwords from database tells you when passwords came from a different database than before, and asks to confirm the first time after an environment's database changes.",
      "How To Use opens with the title How to use Test Case Manager.",
    ],
  },
  {
    version: "2.4.7-beta.6",
    date: "2026-11-17",
    items: [
      "Update Guide now just updates How to Use and says so, without opening it.",
      "Test cases: underlined text in a step or in the List of Prerequisites stays underlined when you edit the case in TCM.",
      "Auto Run: a failure on a case marked flaky counts as flaky in the run report and the Test cases tab, and the review and Past runs have a Flaky filter.",
      "Auto Run: a bug you raise from a failed case stays listed with that run after the review closes.",
      "API templates: a sign-in page shown in place, or a sign-in on another site part-way through a step, is recognised as being signed out; a save is never sent twice because of it.",
      "API templates: a saved template is checked for a step that deletes something it was not declared to, as one-off requests already were.",
      "Secrets: more token formats are hidden from captured requests and notes, and every attachment is checked in the same way before it is uploaded.",
      "Playwright: the specs badge no longer turns red while a run is using the Playwright folder.",
      "Settings: What's new shows the latest ten versions, with Show older versions for the rest.",
    ],
  },
  {
    version: "2.4.7-beta.5",
    date: "2026-11-17",
    items: [
      "Auto Run accounts: on a test environment TCM now looks up each proposed login's password in the environment's database itself, so the assistant never reads or sends passwords. The table and columns it reads are set per environment in Edit environments (PeoplesHR's user table by default), and the assistant can change them when they differ.",
      "Accounts: Fill passwords from database, on both the Accounts and Proposed tabs, fetches the current passwords again - for example after a password was reset.",
    ],
  },
  {
    version: "2.4.7-beta.4",
    date: "2026-11-17",
    items: [
      "Pull Requests: descriptions and review comments are shown the same way as work item text everywhere else in the app. Code blocks keep their language label and Copy button, links open in your browser, and pictures in comments show directly.",
    ],
  },
  {
    version: "2.4.7-beta.3",
    date: "2026-11-14",
    items: [
      "Accounts: a password changed elsewhere while the Accounts window is open is no longer overwritten by saving the window, even when the new password is the same length.",
      "Upload queue: removing cases, Remove all and a bulk edit each show Undo for a few seconds. Removing cases that came from a watched file has no Undo yet.",
      "The app fits its smallest window size: the start address fields in Auto Run's site and sign-in dialogs are full width, a dropdown near the right edge opens leftwards instead of pushing the screen sideways, and shortened values show in full on hover.",
    ],
  },
  {
    version: "2.4.7-beta.2",
    date: "2026-11-14",
    items: [
      "Test Runner: a shared step now shows the steps inside it, with their expected results, under its line (read-only).",
    ],
  },
  {
    version: "2.4.7-beta.1",
    date: "2026-11-13",
    items: [
      "Pull Requests: with Completed picked, Your Pull Requests lists your 25 most recently completed pull requests from every repository (every project when they show together), newest first.",
    ],
  },
  {
    version: "2.4.6",
    date: "2026-11-13",
    items: [
      "If an upload is cut off, even by a crash, the cases it may have sent are held as Outcome unknown for a Check with Azure DevOps the next time you open that PBI, and the bell tells you which PBI. A later upload never forgets an earlier one that was not checked.",
      "Waiting for you, at the top of Auto Run, lists what the assistant left for you to decide: the accounts it proposed (one line saying how many, with Open to see them) and a sign-in it proposed. A dot on the Auto Run tab and one bell notice tell you when something new arrives.",
      "While an assistant works, a line above every screen says what it is doing, which browser it uses and the account it is signed in as, with Stop.",
      "Your assistant can work out a sign-in page it does not know: it reads the page's fields and buttons (never what is typed in them), tries a sign-in with one of your accounts and proposes it under the Sign-in row in Auto Run, Setup. Nothing is saved until you approve, a trial only signs in on this environment's own sites and never sends a change-password form, and a change-password page with no current-password field is supported.",
      "Filing a bug works when your organisation's bugs need extra fields: the bug window asks for them, remembers your answers for next time, and if Azure DevOps still refuses, it highlights the fields it named and creates nothing.",
      "In the Test Runner, every attached file has a download button, and Previously uploaded lists every file from the last result, videos included, with its size. Attach file takes several files at once, and you can drop files anywhere on the Test Runner to attach them to the case on screen.",
      "Moving to another screen and back keeps what you had: Manual Entry keeps your unsaved case (per organization and PBI, even after a restart), and View, Update and Run Tests keep their search, filter and selection.",
      "Long lists in Run Tests, View and Update draw only the rows on screen, so suites with thousands of cases scroll and select quickly. Arrow keys move through the rows, and lists show a placeholder while they load.",
      "Reading from Azure DevOps is faster and steadier: a busy or failed read is tried again after a short wait, several reads run at once, and the pace setting now slows only writes.",
      "If an update cannot read the case's current steps just before upload, it stops and asks first. Upload anyway sends the steps as plain text, so their formatting is lost.",
      "Saved data from Azure DevOps has much more room, so large plans no longer crowd out other saved data, and you see a warning if your queue cannot be saved. The log file has a size limit and expired saved data is cleared.",
      "The sidebar marks news with a small dot instead of a number, so nothing is cut off when it is collapsed. Refresh spinners turn in place instead of bobbing, and in Run Tests the Run in runner button slides in and out as you select or clear cases.",
      "In Settings, opening the full changelog on a wide window moves the cards beside it aside instead of growing over them, and a list's search bar goes back to its normal look when you scroll back to the top.",
    ],
  },
  {
    version: "2.4.6-beta.10",
    date: "2026-11-13",
    items: [
      "Filing a bug works when your organisation's bugs need extra fields: the bug window asks for them, remembers your answers for next time, and if Azure DevOps still refuses, it highlights the fields it named and creates nothing.",
      "In the Test Runner, every attached file has a download button, and Previously uploaded lists every file from the last result, videos included, each with its size and a download button.",
      "Attach file takes several files at once, and you can drop files anywhere on the Test Runner to attach them to the case on screen.",
      "In Run Tests, the Run in runner button slides in and out when you select or clear cases, and the search box widens smoothly.",
      "Recent activity is hidden from Auto Run for now.",
    ],
  },
  {
    version: "2.4.6-beta.9",
    date: "2026-11-12",
    items: [
      "Every refresh button's spinner now turns in place instead of bobbing up and down, as on Check for updates.",
    ],
  },
  {
    version: "2.4.6-beta.8",
    date: "2026-11-12",
    items: [
      "Divergences no longer appear in Waiting for you, light the Auto Run dot or raise bell notices; you rule on them in each case's card as before.",
      "The spinner on Check for updates and Restart to update turns in place instead of bobbing up and down.",
    ],
  },
  {
    version: "2.4.6-beta.7",
    date: "2026-11-12",
    items: [
      "Recent activity on Auto Run has a Hide button that folds it down to its heading; Show brings it back, and the app remembers your choice.",
    ],
  },
  {
    version: "2.4.6-beta.6",
    date: "2026-11-12",
    items: [
      "When an assistant proposes accounts, Waiting for you shows one line saying how many are waiting for you to accept, and its Open shows the list. The bell raises one notice for them instead of one per account.",
      "The sidebar marks news with a small dot instead of a number, so nothing is cut off when the sidebar is collapsed.",
      "If an earlier interrupted upload to a PBI was never checked, a later upload that finishes now keeps those cases as Outcome unknown instead of forgetting them.",
    ],
  },
  {
    version: "2.4.6-beta.5",
    date: "2026-11-12",
    items: [
      "A divergence you have not ruled on no longer comes back to the bell each time you switch environment.",
      "Stop on the assistant activity line now ignores extra clicks while the assistant is stopping.",
      "If an earlier interrupted upload was never checked, a new upload to the same PBI keeps its cases in the record instead of replacing them, so Check can still account for all of them.",
      "Signing in as a different account now checks for that account's interrupted uploads.",
    ],
  },
  {
    version: "2.4.6-beta.4",
    date: "2026-11-11",
    items: [
      "If an upload is cut off, even by a crash, the cases it may have sent are held for a Check with Azure DevOps the next time you open that PBI, and the bell tells you which PBI.",
      "Waiting for you, at the top of Auto Run, lists what the assistant left for you to decide: proposed accounts, a proposed sign-in and divergences to rule on. The Auto Run tab shows how many, and the bell tells you when something new arrives.",
      "While an assistant works, a line above every screen says what it is doing, with Stop. Auto Run shows its recent activity for the last seven days.",
    ],
  },
  {
    version: "2.4.6-beta.3",
    date: "2026-11-11",
    items: [
      "Moving to another screen and back keeps what you had: Manual Entry keeps your unsaved case (per organization and PBI, even after a restart), and View, Update and Run Tests keep their search, filter and selection.",
      "Long lists in Run Tests, View and Update draw only the rows on screen, so suites with thousands of cases scroll and select quickly. Arrow keys move through the rows, and lists show a placeholder while they load.",
      "Reading from Azure DevOps is faster and steadier: a busy or failed read is tried again after a short wait, several reads run at once, and the pace setting now slows only writes.",
      "If an update cannot read the case's current steps just before upload, it stops and asks first. Upload anyway sends the steps as plain text, so their formatting is lost.",
      "Saved data from Azure DevOps now has much more room, so large plans no longer crowd out other saved data, and you see a warning if your queue cannot be saved.",
      "The log file has a size limit, expired saved data is cleared, and the log notes how long each start-up step took.",
    ],
  },
  {
    version: "2.4.6-beta.2",
    date: "2026-11-10",
    items: [
      "Your assistant can work out a sign-in page it does not know: it reads the page's fields and buttons (never what is typed in them), tries a sign-in with one of your accounts, and leaves a Proposed by the assistant note under the Sign-in row in Auto Run, Setup. Approve saves it as this environment's sign-in; Reject drops it. Nothing is saved until you approve.",
      "When a sign-in lands on a change-password page the sign-in does not describe, the assistant can propose that page's part too. Once approved, on a test environment with Reset expired passwords on (the note can turn it on), the next sign-in resets the password and saves the new one in Accounts.",
      "Discovery and the assistant's other jobs in the app no longer stop at a sign-in page that does not fit: they propose a fix and wait for your approval. A trial sign-in only signs in on this environment's own site or the saved sign-in's site, never sends a change-password form, and an account gets at most three tries per problem.",
      "A change-password page with no field for the current password is supported.",
    ],
  },
  {
    version: "2.4.6-beta.1",
    date: "2026-11-10",
    items: [
      "In Settings, opening the full changelog no longer grows it over the cards beside it on a wide window: they move aside first.",
      "A list's search bar goes back to its normal look when you scroll back to the top, instead of staying stretched across the page (seen in Run Tests on a scaled display).",
    ],
  },
  {
    version: "2.4.5",
    date: "2026-11-10",
    items: [
      "The search box in Run Tests also finds cases by their tags.",
      "API templates, flows and fixtures are shared by every environment. Each one is marked Unconfirmed here until it has worked on the environment you are on, and Failed here when it has not; the assistant tries what is there first and finds a working version when it fails. Copying Auto Run data from another environment no longer brings them, and never copies accounts. Backups include the shared library.",
      "Recording a sign-in asks you to show how you sign out. If Sign out is inside a menu, such as the one under your name, open the menu and click it; the click does not sign you out, and opening the menu is not recorded. Hold Shift as you click to open a menu the app does not recognise.",
      "A failed case in an Auto Run review has a Raise bug button that opens the bug form filled in with the steps up to the failure, what the page said, the environment, the account and the screenshots, linked to the test case and the PBI. Nothing is filed until you press File.",
      "Auto Run lists flaky cases: those that both passed and failed in their last 10 runs on the same environment. Mark one as flaky and its failures count as flaky rather than failed in Auto Run's own summaries; Azure DevOps still receives them as failed.",
      "A Test plan folder that is not a PBI's suite opens in Run Tests from More > Run Tests on Search Suites, with the same runner, history and report as a PBI's cases.",
      "Search Suites can export a suite's test cases, including its inner folders, as a JSON file from More > Export JSON, and with every project shown it opens on the plans it read last time while it updates them.",
      "When you review the queue before uploading, a case is warned about a step with no expected result, an expected result that says nothing to check, or a first step that refers to an earlier state with no preconditions. The warnings never stop the upload.",
      "Pull requests have a Copy link button beside Open in Azure DevOps, and the project name beside a pull request group's heading shows as one pill again.",
      "Long lists open smoothly to their full height, the changelog in Settings scrolls as one list, and case numbers on the browser page, board cards and the work item panel can be selected and copied.",
    ],
  },
  {
    version: "2.4.5-beta.8",
    date: "2026-11-06",
    items: [
      "Recording a sign-in now asks you to show how you sign out. If Sign out is inside a menu, such as the one under your name, open the menu and click it; the click does not sign you out, and opening the menu is not recorded. Hold Shift as you click to open a menu the app does not recognise.",
    ],
  },
  {
    version: "2.4.5-beta.7",
    date: "2026-11-06",
    items: [
      "API templates, flows and fixtures are now shared by every environment. Each one is marked Unconfirmed here until it has worked on the environment you are on, and Failed here when it has not; the assistant tries what is there first and finds a working version when it fails.",
      "Copying Auto Run data from another environment no longer brings API templates, flows or fixtures, since every environment shares them, and it never copies accounts.",
      "Backups include the shared API library, and restoring an older backup adds its templates, flows and fixtures to it.",
    ],
  },
  {
    version: "2.4.5-beta.6",
    date: "2026-11-06",
    items: [
      "Pull requests have a Copy link button beside Open in Azure DevOps, as work items do.",
      "The project name beside a pull request group's heading shows as one pill again, instead of breaking into pieces.",
    ],
  },
  {
    version: "2.4.5-beta.5",
    date: "2026-11-05",
    items: [
      "Search Suites can export a suite's test cases, including those of the folders inside it, as a JSON file from More > Export JSON. Importing the file again updates those same cases.",
    ],
  },
  {
    version: "2.4.5-beta.4",
    date: "2026-11-05",
    items: [
      "Search Suites with every project shown together opens on the plans it read last time, so you can search straight away, and updates them in the background.",
    ],
  },
  {
    version: "2.4.5-beta.3",
    date: "2026-11-05",
    items: [
      "Opening a long list grows smoothly to its full height, instead of slowing partway and then jumping open.",
    ],
  },
  {
    version: "2.4.5-beta.2",
    date: "2026-11-05",
    items: [
      "A failed case in an Auto Run review has a Raise bug button: it opens the bug form filled in with the steps up to the failure, what the page said, the environment, the account and the failure screenshots, linked to the test case and the PBI. Nothing is filed until you press File.",
      "Auto Run lists flaky cases: those that both passed and failed in their last 10 runs on the same environment, with the pattern and the last failure. Mark one as flaky and its failures are counted as flaky rather than failed in Auto Run's own summaries; Azure DevOps still receives them as failed.",
      "When you review the queue before uploading, a case is warned about a step with no expected result, an expected result that says nothing to check (such as \"Works\"), or a first step that refers to an earlier state while the case has no preconditions. The warnings never stop the upload.",
      "The changelog in Settings scrolls as one list once the earlier versions are open.",
    ],
  },
  {
    version: "2.4.5-beta.1",
    date: "2026-11-05",
    items: [
      "A Test plan folder that is not a Product Backlog Item's suite opens in Run Tests from More > Run Tests on Search Suites: tick the cases you want, set their order and run them in the runner, with the same history and report as a PBI's cases.",
      "Double-clicking a case number on the browser page selects just the number, and the work item number on a board card and in the work item panel can be selected and copied.",
    ],
  },
  {
    version: "2.4.4",
    date: "2026-11-05",
    items: [
      "Every search bar takes commas to look for several things at once: \"1234, 5678\" finds both cases, and \"login error, timeout\" finds rows with both login and error as well as rows with timeout.",
      "The case editors have one Preview button, beside Add Step, that shows the preconditions and every step formatted at once. Attach is now a small paperclip at the end of each step's row, and a step's file list appears only once it has a file.",
      "Labels across the app read in sentence case instead of capitals, and the queue and upload results mark cases New, Update, Updated, Failed or Unknown.",
      "Step numbers 10 and above stay on one line in the steps tables of Run Tests and View Test Cases, and the 1 in the notification bell's badge sits in the middle of its circle.",
      "Auto Run and API Templates no longer show a separate environment pill: the title bar names the environment.",
      "The Halloween theme is no longer offered in Settings. If you were still using it, the app goes back to Light.",
      "Assistants can send a one-off request without saving it as a template, give a slow request more time, keep a long value for later requests without it passing through the conversation, and pick one row out of a list or build a base64 body.",
      "A one-off request that lands on the sign-in page now says it was signed out instead of returning the page, and a request from a page with no security token uses the project's usual token page.",
      "A template check that fails after it has already changed data now says which changes it made, and the assistant's list of changes can cover several calls and remember which routes only read.",
      "In discovery an assistant can take a screenshot, pick an option from a drop-down list in one step, and repeat a key press; a step with a misspelt field is refused instead of quietly ignored.",
      "When an assistant finishes exploring, its browser is closed and the account it used is freed for others; an account in use says who holds it and for how long.",
      "A test exported to Playwright stops before deleting rows that Auto Run would refuse to delete, with the same reason Auto Run gives, and a discovery try that never checked a delete loop's rows no longer clears an earlier warning about that loop.",
      "A database query that returns long text says how to read it in pieces instead of cutting it off silently.",
      "The How To Use screenshots show the current screens, and the Accounts window has a picture of its Proposed tab.",
    ],
  },
  {
    version: "2.4.4-beta.5",
    date: "2026-11-04",
    items: [
      "Step numbers 10 and above stay on one line in the steps tables of Run Tests and View Test Cases.",
      "Auto Run and API Templates no longer show a separate environment pill: the title bar names the environment.",
      "A test exported to Playwright stops before deleting rows that Auto Run would refuse to delete, with the same reason Auto Run gives.",
      "A discovery try that never checked a delete loop's rows no longer clears an earlier warning about that loop.",
      "The How To Use screenshots are retaken for the current screens, and the Accounts window has a picture of its Proposed tab.",
    ],
  },
  {
    version: "2.4.4-beta.4",
    date: "2026-11-04",
    items: [
      "The 1 in the notification bell's badge sits in the middle of its circle.",
    ],
  },
  {
    version: "2.4.4-beta.3",
    date: "2026-11-04",
    items: [
      "The case editors have one Preview button, beside Add Step, that shows the preconditions and every step formatted at once.",
      "Attach is now a small paperclip at the end of each step's row, and a step's file list appears only once it has a file.",
    ],
  },
  {
    version: "2.4.4-beta.2",
    date: "2026-11-03",
    items: [
      "Test case steps can carry attachments, as in stable 2.4.3: add files to a step in the step editor (or ask the assistant to attach one), see them listed with the step, and remove one; files are uploaded with the case, up to 25 MB each, and stay with their step when steps are moved.",
    ],
  },
  {
    version: "2.4.4-beta.1",
    date: "2026-11-03",
    items: [
      "Every search bar takes commas to look for several things at once: \"1234, 5678\" finds both cases, and \"login error, timeout\" finds rows with both login and error as well as rows with timeout.",
      "Assistants can send a one-off request without saving it as a template, give a slow request more time, keep a long value for later requests without it passing through the conversation, and pick one row out of a list or build a base64 body.",
      "A one-off request that lands on the sign-in page now says it was signed out instead of returning the page, and a request from a page with no security token uses the project's usual token page.",
      "A template check that fails after it has already changed data now says which changes it made, and the assistant's list of changes can cover several calls and remember which routes only read.",
      "In discovery an assistant can take a screenshot, pick an option from a drop-down list in one step, and repeat a key press; a step with a misspelt field is refused instead of quietly ignored.",
      "When an assistant finishes exploring, its browser is closed and the account it used is freed for others; an account in use says who holds it and for how long.",
      "A database query that returns long text says how to read it in pieces instead of cutting it off silently.",
    ],
  },
  {
    version: "2.4.3",
    date: "2026-11-03",
    items: [
      "Test case steps can carry attachments: add files to a step in the step editor (or ask the assistant to attach one), see them listed with the step, and remove one; files are uploaded with the case, up to 25 MB each, and stay with their step when steps are moved.",
    ],
  },
  {
    version: "2.4.3-beta.15",
    date: "2026-11-02",
    items: [
      "The Check sign-in tab in the Auto Run Accounts window is tidier: Walk to and a Select all box share one row, each account sits in a list with its key and its last result (or \"Not checked yet\"), and the Check sign-in button sits right under the list. Hover a result to see exactly when it was checked.",
    ],
  },
  {
    version: "2.4.3-beta.14",
    date: "2026-11-02",
    items: [
      "The Auto Run Accounts window has three tabs: Accounts for editing your test accounts, Check sign-in, and Proposed (shown with a count when the assistant has proposed logins). Save and Cancel stay at the bottom of every tab, Check sign-in reminds you to save your changes first, and longer account names now fit.",
    ],
  },
  {
    version: "2.4.3-beta.13",
    date: "2026-11-02",
    items: [
      "API templates can now save through older pages that post the whole form back to themselves. A template step names the page, the button and the fields that matter, and the app carries the page's own state from one step to the next, so a save that takes several round trips (for example Save, then Create, then Save Item) runs as one template.",
      "A step on those pages can check the page that comes back (text that should or should not show, or a row in a table) and read a value from it for later steps.",
      "Assistants can try such a save one request at a time before saving it as a template, and a save that may already have gone through is never sent twice.",
    ],
  },
  {
    version: "2.4.3-beta.12",
    date: "2026-11-02",
    items: [
      "Run Tests' History column now fills for every case: it reads all of each run's results and goes back through older runs until each case has its last five outcomes.",
      "If an outcome you record in the runner does not show in Run Tests straight away, Settings → Logs now says whether it was sent and received.",
      "An assistant asking for a PBI's run results with the id written as text now gets them, and a missing id is refused with a clear sentence instead of a failed lookup.",
      "When Azure DevOps cannot be reached, the log says so once and again when it is back, instead of on every check.",
      "Auto Run scripts can act only when something is NOT on the page (when_hidden), and a guard can hold one more guard inside it.",
      "Auto Run scripts can hover over an element to show what it reveals, such as a tooltip.",
      "A check that a switch is on or off now reads the switch inside a wrapper, and a count can be checked as having gone up or down by a number from a value noted earlier (expect_text_moved).",
      "Saving a script that changes a list now names the scripts in the same area that pick a row of it by position, since a row deleted and added again moves to the end.",
      "A case whose clean-up has a step that only runs when something shows, and has never run, says so on its card until it does.",
      "A repair that adds a guard inside another, or turns one round, now has to say why, like any other new guard.",
    ],
  },
  {
    version: "2.4.3-beta.11",
    date: "2026-11-01",
    items: [
      "A project now keeps up to 100 notes about the app's quirks. When the list is full, a repair that wanted to add one says so at the top of its answer, with the note's text and which old notes are best retired.",
      "A repair that swaps checks for checks of another kind (for example, fixed names for names noted earlier) can say which checks it gave up, and the case keeps a record of what replaced them.",
      "An empty list of unchecked items in a script now simply means there are none.",
      "Resetting an assistant's browser goes back to the page it was on after signing in rather than the sign-in page, so the sign-in is kept more often, and when it is lost the answer says why.",
      "A replay of a whole case always starts from the beginning, so it proves the case from its start.",
      "A clean-up step that clicks something only if it shows can be saved before that button has ever been seen; it is checked the first time it shows. A row picked by the first part of a long name typed earlier in the case no longer has to be found on the page first.",
    ],
  },
  {
    version: "2.4.3-beta.10",
    date: "2026-11-01",
    items: [
      "The first start after the update that gives each environment its own Auto Run data now puts everything already there in the active environment only, and each past run, with its pictures and report, in the environment it was run in. The app says once what it moved; the old folders are kept as a backup.",
      "Import scripts on the Auto Run Setup panel brings Auto Run scripts from a folder into the environment you are in. A case that already has a different script is left as it is unless you tick Replace, and a replaced script is kept with the deleted scripts.",
      "A site that is slow to wake up gets up to two minutes to show its sign-in page, and a run that still cannot open it says the site is slow to start instead of blaming the browser. Stop still ends the wait at once.",
      "A case an assistant could not start working on is let go straight away, and a case held by another assistant now says how long it has been held.",
      "Delete loops are safer: a loop told to spare some rows deletes nothing when it cannot tell which rows those are, and each pass waits for its delete to finish before looking again.",
      "Scripts can pick a row or card by the text it holds, note an element's text and later check it is unchanged, and a repair can add a single step or the clean-up step without resending the whole script.",
      "Assistants no longer see account passwords when they list the accounts.",
    ],
  },
  {
    version: "2.4.3-beta.9",
    date: "2026-10-31",
    items: [
      "A script can list the records it relies on. Before signing in, each one is looked up in the database (read only), and a case whose record is missing is Blocked with what is missing, instead of failing halfway.",
      "An expired password is now seen as such: a sign-in that lands on the password reset page stops with \"password expired\" instead of waiting, and the accounts the assistant proposes are marked when their password has expired or someone else is signed in.",
      "Accounts has a Check sign-in section: it signs each chosen account in, one at a time, and says whether it reaches the area you pick or where it stopped. Run Tests warns about accounts whose password has expired or expires within 7 days.",
      "On a test environment, a new Reset expired passwords switch (off by default, in Environments) lets Auto Run reset an expired password itself and carry on. The new password is kept only once a sign-in with it works.",
    ],
  },
  {
    version: "2.4.3-beta.8",
    date: "2026-10-31",
    items: [
      "Each environment now keeps its own Auto Run scripts, areas, components, quirks and API templates, so you can try things in one environment without touching another's. At this update, your existing scripts are copied into every environment once, so the first start may take a little longer.",
      "Copy a whole environment's Auto Run data from another (Copy Auto Run data… in Environments), or one case's script to or from another environment (Copy to environment… and Copy from environment… in the script). A confirmation shows what will be copied and what the other environment keeps.",
      "Playwright export now runs from one environment you choose on the Playwright tab (it starts as the active one). In any other environment, Export and Sync say which environment to switch to.",
      "Removing an environment keeps its Auto Run data for 30 days, and Copy Auto Run data… can bring it back. You cannot switch environments while a run or an assistant's browser is in use.",
      "Auto Run, API Templates and Playwright show which environment you are looking at, and reload when you switch.",
    ],
  },
  {
    version: "2.4.3-beta.7",
    date: "2026-10-30",
    items: [
      "An assistant's hold on its cases now ends when it finishes or is released, including when you release it on the Auto Run screen.",
      "A save the app refuses now fails a replay the same way it fails a discovery, unless the step (or the first action of the next one) checks the error message. A busy site or an expired session is no longer reported as the app refusing.",
    ],
  },
  {
    version: "2.4.3-beta.6",
    date: "2026-10-30",
    items: [
      "Auto Run's browser no longer shows Chrome's password save prompt or its data-breach warning after signing in.",
      "A stuck Auto Run browser left from an earlier run is closed when a new one starts. A browser another copy of the app is using is never touched.",
      "On a site that has been idle, signing in tries once more, and a failed sign-in says which page the browser ended on. Replaying the same case twice no longer signs in again.",
      "A discovery that promised not to save now stops what a Save, Finish, Next, Delete or similar button sends, and says which request it stopped.",
      "Repairing a step's locator keeps its suspected-defect mark.",
      "Saving a script now warns when it deletes what the case made outside the clean-up step, or picks the row to delete by its position.",
      "An assistant that makes no calls for 10 minutes has its Auto Run browser and cases let go (never a browser you opened yourself), and resetting a browser lists who holds which.",
    ],
  },
  {
    version: "2.4.3-beta.5",
    date: "2026-10-30",
    items: [
      "When you start a writing or Auto Run job with an AI assistant, it first checks the PBI selected in TCM: if you named one, it compares them and asks only if they differ; if you named none, it asks you to confirm TCM's before continuing, instead of searching Azure DevOps.",
    ],
  },
  {
    version: "2.4.3-beta.4",
    date: "2026-10-29",
    items: [
      "On Auto Run's Setup panel, a row's buttons stay at the right edge when they wrap onto a second line.",
    ],
  },
  {
    version: "2.4.3-beta.3",
    date: "2026-10-29",
    items: [
      "Smaller fixes and improvements.",
    ],
  },
  {
    version: "2.4.3-beta.2",
    date: "2026-10-29",
    items: [
      "In a date picker, Today and Clear now sit on the same row.",
    ],
  },
  {
    version: "2.4.3-beta.1",
    date: "2026-10-29",
    items: [
      "Groundwork for seasonal themes.",
    ],
  },
  {
    version: "2.4.2",
    date: "2026-10-29",
    items: [
      "Happy Halloween! A new Halloween theme in orange and black, with pumpkins hanging under the PBI bar, bats flying from place to place, spiders dropping on their threads and a cobweb with a few bugs stuck in it. Click a pumpkin or a spider on an empty part of the page to see what it does.",
      "Updating switches you to the Halloween theme for a week, then your own theme and accent come back. Pick another theme in Settings to change it sooner, or pick Halloween to keep it.",
      "The Assistants card on Auto Run now has a small office: assistants replaying a case sit in the Test lab (a chemistry lab, in lab coats), ones discovering or exploring walk around the Map room with its holographic map, and idle ones relax in the furnished Lounge. Each name walks with its assistant, and an assistant without an Auto Run browser is not shown.",
      "An area can keep a second menu path for accounts whose menu is laid out differently, and Auto Run tries each path before giving up. When an area cannot be reached because the account's menu is different, Auto Run says so and names the account.",
      "Auto Run waits for an overlay to clear before clicking a menu, and no longer closes a menu that is already open.",
      "Several assistants can share a Product Backlog Item's cases: /tcm:gen-tests splits them by what each free account can do, and each assistant leaves its report in a file.",
      "Assistants writing scripts now make the data a case needs, through the app or API templates, instead of holding the case back.",
      "Clearer answers for assistants: an action written wrongly says what it expected and shows an example, every matching element is listed, an element's attributes can be read, and a replay that saved nothing no longer says it did. A wait with no time limit uses 10 seconds, and no call is left waiting.",
      "Resetting an assistant's browser keeps it signed in, a discovery that names a saved area starts in that area, and a reported difference from the case can carry the assistant's proposal.",
      "The number on the notification bell now sits in the middle of its circle.",
    ],
  },
  {
    version: "2.4.2-beta.5",
    date: "2026-10-29",
    items: [
      "Halloween: bats now fly from place to place, spiders let out their thread as they drop, and there are three of them. Click a pumpkin or a spider on an empty part of the page to see what it does. The cobweb has moved to the bottom left and has a few bugs stuck in it.",
    ],
  },
  {
    version: "2.4.2-beta.4",
    date: "2026-10-29",
    items: [
      "Happy Halloween! A new Halloween theme in orange and black, with pumpkins hanging under the PBI bar, bats, a spider and a cobweb. Updating switches you to it for a week, then your own theme and accent come back. Pick another theme in Settings to change it sooner, or pick Halloween to keep it.",
    ],
  },
  {
    version: "2.4.2-beta.3",
    date: "2026-10-29",
    items: [
      "The Assistants office has furnished rooms: the Test lab is a chemistry lab where assistants wear lab coats, the Map room has a holographic map, and the Lounge has a sofa, a bookcase, a lamp and more.",
      "In the Assistants office, each assistant's name now walks with it, and an assistant without an Auto Run browser no longer gets a row or a place in the office.",
      "An area can keep a second menu path for accounts whose menu is laid out differently, and Auto Run tries each path before giving up.",
      "Auto Run waits for an overlay to clear before clicking a menu, and no longer closes a menu that is already open.",
      "Assistants writing scripts now make the data a case needs, through the app or API templates, instead of holding the case back.",
      "Clearer answers for assistants: every matching element is listed, an element's attributes can be read, repeated side menus are left out, and a replay that saved nothing no longer says it did.",
      "Resetting an assistant's browser keeps it signed in, and a reported difference from the case can carry the assistant's proposal.",
    ],
  },
  {
    version: "2.4.2-beta.2",
    date: "2026-10-28",
    items: [
      "A long area name in an Assistants speech bubble now wraps onto another line instead of being cut off.",
      "Assistants writing Auto Run scripts get clearer answers: an action written wrongly says what it expected and shows an example, a wait with no time limit uses 10 seconds, and no call is left waiting.",
      "When an area cannot be reached because the signed-in account's menu is different, Auto Run now says so and names the account.",
      "An assistant's discovery that names a saved area now starts in that area, with the cookie banner already closed.",
      "Several assistants can share a Product Backlog Item's cases: /tcm:gen-tests splits them by what each free account can do, and each assistant leaves its report in a file.",
    ],
  },
  {
    version: "2.4.2-beta.1",
    date: "2026-10-28",
    items: [
      "The Assistants card on Auto Run now has a small office: assistants replaying a case sit in the Test lab, ones discovering or exploring walk around the Map room, and idle ones doze in the Lounge. Each one walks to its new corner when what it is doing changes.",
      "On the Assistants card, each row now has a small square in its assistant's colour, and the browser and activity lines start with a capital letter.",
    ],
  },
  {
    version: "2.4.1",
    date: "2026-10-28",
    items: [
      "When Auto Run's Setup panel says Needs attention, it now says what for, such as no accounts or a test file missing.",
      "The sidebar groups its screens: the test case screens under Test Case Management, and Auto Run, Playwright and API Templates together under Advanced at the bottom. Search Suites, Suite Management and AI Bridge now open with Ctrl+6, Ctrl+7 and Ctrl+8, and Auto Run with Ctrl+9.",
      "The pill beside the Playwright title now counts the files the script pipeline follows (its agents, gen-test, skills and CLAUDE.md) instead of the repo's tests, and names any that are missing.",
      "Areas, components, discovery, quirks, test files, proposed accounts and fixtures that an assistant adds now show on the Auto Run screen straight away, without reloading it.",
    ],
  },
  {
    version: "2.4.0",
    date: "2026-10-28",
    items: [
      "How To Use is up to date with every change in this release, with fresh screenshots of every screen in light and dark.",
      "This release gathers the 2.3.1 betas: projects shown as one, several assistants at once with a small figure each, one toolbar and a wider search on every list, faster test suite lookups, and saved setups for your assistant.",
    ],
  },
  {
    version: "2.3.1-beta.19",
    date: "2026-10-27",
    items: [
      "Your assistant can save the steps that put a test record in place as a named setup, and ask for it again in a later session: it first looks for a suitable record named with your test prefix and uses it, and only builds a new one when there is none. Everything it builds can be undone like any explore change.",
    ],
  },
  {
    version: "2.3.1-beta.18",
    date: "2026-10-27",
    items: [
      "Run Tests finds a PBI's test plan and suite much faster: it asks the PBI's own test cases where their suite is instead of reading every test plan, and remembers what it found for 30 days.",
      "When the app does have to read every test plan, one read serves every screen that asks, each screen shows only its own progress, and a very large plan says which page it is on instead of looking stuck.",
    ],
  },
  {
    version: "2.3.1-beta.17",
    date: "2026-10-27",
    items: [
      "Every list screen has one header line with its actions on the right, and a wide search with its filters beside it. The search toolbar stays at the top while the list scrolls.",
      "Searches find more than names and ids: tags, module, automation status, priority, state, assignee, last outcome, tester and more, wherever a screen shows them. Every word you type must match.",
      "Auto Run: the search moved into the case list's toolbar, Setup shows your API fixtures with a button that opens them, and Save words and Protected records are no longer in Setup (what they held still applies).",
      "Run Tests marks the row under the pointer clearly, Paused and Not Applicable rows included.",
    ],
  },
  {
    version: "2.3.1-beta.16",
    date: "2026-10-27",
    items: [
      "Auto Run: each assistant on the Assistants card has a small figure that walks while it explores, types while it replays a case and dozes when it is idle, and a replay shows how far it has got. The card now shows only while an assistant is working.",
    ],
  },
  {
    version: "2.3.1-beta.15",
    date: "2026-10-27",
    items: [
      "Auto Run: an assistant's own browser closes after 30 minutes without a call; the main browser never does.",
    ],
  },
  {
    version: "2.3.1-beta.14",
    date: "2026-10-27",
    items: [
      "Several assistants can now write scripts at the same time, each in its own browser.",
      "Auto Run: each assistant signs in as an account of its own; get_accounts says which accounts are in use and by whom.",
    ],
  },
  {
    version: "2.3.1-beta.13",
    date: "2026-10-27",
    items: [
      "The How To Use guide explains working across all projects and the Home project setting.",
    ],
  },
  {
    version: "2.3.1-beta.12",
    date: "2026-10-27",
    items: [
      "AI assistants search PBIs, test suites and the wiki across every project.",
    ],
  },
  {
    version: "2.3.1-beta.11",
    date: "2026-10-27",
    items: [
      "Search Suites and Suite Management list the test plans of every project, grouped by project.",
    ],
  },
  {
    version: "2.3.1-beta.10",
    date: "2026-10-27",
    items: [
      "Pull requests, mentions and newly assigned work now come from every project, and opening one takes you straight to it.",
    ],
  },
  {
    version: "2.3.1-beta.9",
    date: "2026-10-27",
    items: [
      "Work Manager's board shows work items from every project; each card names its project when more than one project is on the board.",
    ],
  },
  {
    version: "2.3.1-beta.8",
    date: "2026-10-27",
    items: [
      "Treat all projects as one: find and pick a PBI from any project in one search, and new test cases go to that PBI's own project. It is on by default; turn it off in Settings, under General, to pick a project again. A Home project setting chooses where Auto Run, API templates and Playwright keep their files.",
    ],
  },
  {
    version: "2.3.1-beta.7",
    date: "2026-10-27",
    items: [
      "With only one organization, the organization picker no longer shows: it is chosen for you.",
    ],
  },
  {
    version: "2.3.1-beta.6",
    date: "2026-10-27",
    items: [
      "Manual Entry starts with three steps, and a step with nothing in it is left out.",
      "Import Test Cases: the screen title shows once, the share link box uses the normal font, and attached specs show as compact chips grouped by folder.",
      "Search boxes are bigger, with a clear button, and Find PBI fills the free width of the top bar.",
      "Bulk edit shows every field at once with no checkboxes, says what will change, and can clear the module on every selected case. Move to PBI is bigger, with a full-width search and two-line titles.",
      "Run Tests shows the plan without the suite number.",
      "Auto Run: scripts are written by an assistant, and a case's script opens with View script. The Setup card keeps its status dots when expanded, and its Hide button stays within reach on a short window.",
      "Playwright: make a feature folder from the folder tree's right-click menu; right-click the empty area below the folders for a top-level one.",
      "AI Bridge: tools that belong to a module are on whenever the module is on, with no second switch. Flow and precondition checks that read the database need the Database Access module on.",
      "The Settings gear stays centred in its button.",
    ],
  },
  {
    version: "2.3.1-beta.5",
    date: "2026-10-26",
    items: [
      "Auto Run: an Assistants card shows each assistant connected to the app, which browser it uses and what it is doing, with Stop, End discovery and Release.",
    ],
  },
  {
    version: "2.3.1-beta.4",
    date: "2026-10-24",
    items: [
      "Auto Run: groundwork for several assistants working at once, each in a browser of its own. Nothing changes yet: every assistant still uses the one Auto Run browser.",
    ],
  },
  {
    version: "2.3.1-beta.3",
    date: "2026-10-23",
    items: [
      "Assistants: calls from one assistant session no longer wait for each other, and the app's log names which assistant made each call.",
      "Auto Run: two saves of the same area, run order, test file or API template flow at once no longer lose one of them, and a script save that finds the script changed meanwhile asks for it to be read again.",
    ],
  },
  {
    version: "2.3.1-beta.2",
    date: "2026-10-23",
    items: [
      "Auto Run: a response check can say when its request may start: not before a pause after the last keystroke, or at once, timed by the browser's own clock so a slow server does not fail it. The answer and the run report give the measured start.",
      "Auto Run: a response check can also require that the page did not fully reload, for filters that fetch new data instead of reloading.",
      "Playwright: the header shows whether your repo's specs are found and ready, and refreshes them by itself when they change.",
    ],
  },
  {
    version: "2.3.1-beta.1",
    date: "2026-10-23",
    items: [
      "Settings: the Auto Run card sits with the other cards on the right when there is room, and slides with them.",
      "Playwright: right-click a folder in the Overview to make a new feature folder in it or rename it. Before a rename, TCM lists anything it would break, such as imports, aliases and navigation entries, and updates its own export settings.",
      "Playwright: the tab no longer repeats its title above the repository path.",
      "Pull Requests: a disabled repository is no longer offered, a tracked one that is gone can be cleared with Stop tracking, and a repository Azure DevOps will not open says so instead of Not found.",
    ],
  },
  {
    version: "2.3.0",
    date: "2026-10-23",
    items: [
      "Auto Run: scripts can check every item of a list, the order of a list, where one element sits next to another, an element's style, and that the page address is exact or unchanged since an earlier step.",
      "Auto Run: text can be matched by a pattern for values that vary, counts can be at least or at most, and checks of a list, an order, a position or the address wait until the page has stopped changing.",
      "Auto Run: a new step clicks Next until the cards or rows a case names have shown, for lists where they sit many pages in.",
      "Auto Run: a label drawn in capitals still matches the case's words exactly, and a check that something the case names is not shown can be saved even though the app never shows it.",
      "Auto Run: a new step clicks a control, even a disabled one, and checks that nothing happened: no new address, dialog, message or save.",
      "Auto Run: what a script could not check now shows, as Passed, 1 expectation unchecked on the case card and in the run report.",
      "Auto Run: response checks watch from the start of their step, take its requests in order and say which one matched.",
      "Auto Run: when a case and the app disagree, the assistant reports it instead of bending the check to fit the page, and the case card asks you to rule. Once you have said how in the chat, the assistant can apply your ruling, with your words shown and Undo ruling to take it back.",
      "Auto Run: a product bug the assistant notes is shown on its cases and at the top of the run report, and a Suspected defects button lists only those cases.",
      "Auto Run: checks take their values from the case or say where they come from, a repair cannot drop checks, add page scripts, fixed waits or retries, or quietly ignore errors, and a script stays marked checked only while it passes.",
      "Auto Run: when the same failure comes back after a repair, the assistant stops. A repair can change a precondition or an area's menu path with a reason, and you can put the old one back.",
      "Auto Run: replays no longer sign in again every time, a replay carries on into the next case when both start the same way, and Auto Run waits for the page's loading indicator before each action.",
      "Auto Run: each area remembers whether it was recorded in Admin or Self Service mode and switches to it first, and after signing in the app sets the account's menu preferences to match the area.",
      "Auto Run: when the application refuses a request, the step fails with the application's own message and trace id, and validation rules the application showed are remembered for the assistant.",
      "Auto Run: Setup has a Protected records list of records your tests must never change or delete, the case search takes several ids at once, and Has a script lists only scripted cases.",
      "Auto Run: on a test environment, accounts the assistant proposes come with their passwords, or a reason why there is none.",
      "The assistant: its scripting rules now come from your Playwright repo's own agent files and skills, read fresh each time, with the app's stricter rules first. With no Playwright repo set, it uses a copy shipped with the app and Auto Run tells you one is needed.",
      "The assistant: new /tcm:gen-tests scripts a batch of one PBI's cases from one command, in place of /tcm:script-pbi.",
      "The assistant: new /tcm:explore does a plain task with no test case, such as setting up data and checking what happens, and ends with a written summary.",
      "The assistant: in /tcm:explore it keeps a list of everything it created, changed or deleted, asks before deleting anything, and undoes what it made when you ask, after showing exactly what will be removed.",
      "API templates: the assistant can send one-off API calls from the page it already has open, and every call that works is saved as a template or matched to one you already have. Templates have a new read kind.",
      "Test files: the assistant can make a file a test uploads, such as a spreadsheet with a bad row, and save it to Test files.",
      "Runner: a screenshot pasted before it has fully reached the clipboard, for example from a virtual machine, is retried and never attached broken, in the runner and in bug reports. JPEG and other image types paste too.",
      "Runner: Not Applicable is easy to read on a dark theme.",
      "Test cases: steps can carry bold and italic, and the List of Prerequisites can carry lists, bold, italic and code blocks, shown formatted in TCM and in Azure DevOps.",
      "Test cases: the step and prerequisite editors are multi-line with a Preview, and text you have not edited is never rewritten when you save.",
      "View in Browser: the bookmark on each test case is always shown and much easier to see.",
      "Settings: the page size of every browser the app drives can be changed on the Auto Run card. It ships as 1280 x 720 with no display scaling, the same as Playwright.",
      "AI Bridge: tool switches now belong to each environment, other environments start with the write switches off, and the network, cookie and element tools have their own switch, off by default.",
      "AI Bridge: assistants get fewer, leaner tools, and with Auto Run on, Claude Code and Cursor are told to allow the Auto Run tools without asking. Only the rules the app wrote are ever removed.",
      "Export to Playwright: each case carries what TCM knows about it, such as what it sets up and creates, the components it uses, the order cases run in and the app quirks recorded for it, and Sync shows a case as Out of date when that changes.",
      "Export to Playwright: you are warned before writing when a case seems to delete records or depend on another case, exporting again keeps what the repo added, and a case can go to its own folder or a New folder.",
      "The app is smaller to download and install, opens its first screen a little sooner, and no longer slows down when it saves to its cache.",
    ],
  },
  {
    version: "2.2.3-beta.28",
    date: "2026-10-23",
    items: [
      "View in Browser: the bookmark on each test case is always shown and much easier to see, in light and dark themes.",
    ],
  },
  {
    version: "2.2.3-beta.27",
    date: "2026-10-23",
    items: [
      "Behind-the-scenes fixes from an updated engine.",
    ],
  },
  {
    version: "2.2.3-beta.26",
    date: "2026-10-23",
    items: [
      "Auto Run: what a script could not check now shows. A pass reads \"Passed, 1 expectation unchecked\" on the case card and in the run report, and the Playwright export carries a TODO line for each.",
      "Auto Run: the assistant can no longer save a check whose expected value it took from the page without saying where it came from, for colours, states, patterns, attributes and counts as well as text.",
      "Auto Run: a new expect_no_change step clicks a control, even a disabled one, and checks that nothing happened: no new address, dialog, message or save.",
      "Auto Run: every response check in a step watches from the step's start and takes the step's requests in order, so it catches a request an earlier action in the same step sent, and says which one matched.",
      "Runner and bug reports: a screenshot pasted before it has fully reached the clipboard (for example from a virtual machine) is retried, never attached broken. JPEG and other image types paste too.",
      "Runner: Not Applicable is easy to read on a dark theme.",
    ],
  },
  {
    version: "2.2.3-beta.25",
    date: "2026-10-22",
    items: [
      "Auto Run: the assistant's scripting rules now come from your Playwright repo's own agent files and skills, read fresh each time, with TCM's own stricter rules first. If no Playwright repo is set, the assistant uses a copy shipped with the app and Auto Run tells you a Playwright repo is needed.",
      "Auto Run: /tcm:script-pbi is now /tcm:gen-tests. The old name still works for now and says it was renamed.",
      "Settings: the size of the page in every browser the app drives can be changed (Auto Run card). It ships as 1280 x 720.",
      "AI Bridge: with Auto Run on, Claude Code and Cursor are told to allow the Auto Run tools (and, with API Templates on, the template tools) without asking. Only the rules the app wrote are ever removed; your own stay.",
      "Auto Run: on a test environment, accounts the assistant proposes come with their passwords, or a reason why there is none.",
    ],
  },
  {
    version: "2.2.3-beta.24",
    date: "2026-10-22",
    items: [
      "Auto Run: a new page_until step clicks Next until the cards or rows a case names have shown, for lists where they sit many pages in.",
      "Auto Run: text checks match a label as it is written in the page even when it is drawn in capitals, so Duration matches Duration exactly.",
      "Auto Run: a script can check the page address is exactly a given one, or has not changed since an earlier step.",
      "Auto Run: a check that something the case names is not shown can be saved even though the app never shows it.",
      "Auto Run: once you have told the assistant how to rule on a difference between a case and the app, it can apply that ruling itself. The case card shows your words beside it, with Undo ruling.",
    ],
  },
  {
    version: "2.2.3-beta.23",
    date: "2026-10-22",
    items: [
      "Explore mode: new /tcm:explore command. Give the assistant a plain task with no test case, such as setting up data and checking what happens, and it does it in the Auto Run browser as a saved account, checks the result, and ends with a written summary.",
      "Explore mode: the assistant can send one-off API calls from the page it already has open, with no new sign-in. Every call that works is saved as an API template, or matched to one you already have, so it can be reused later.",
      "Explore mode: the assistant keeps a list of every record it created, every value it changed and every record it deleted. When you ask, it undoes what it made, after showing you exactly what will be removed and waiting for your yes. It also asks before deleting anything as part of a task.",
      "API templates: a new read kind for templates that only look things up.",
    ],
  },
  {
    version: "2.2.3-beta.22",
    date: "2026-10-22",
    items: [
      "Auto Run and API templates: every browser the app drives now shows the page at 1280 x 720 with no display scaling, the same as Playwright, so a page looks the same while a script is written, when it runs and on any screen.",
    ],
  },
  {
    version: "2.2.3-beta.21",
    date: "2026-10-21",
    items: [
      "Auto Run: after signing in, the app sets each account's menu preferences to what the area was recorded with, changing only what differs, once you fill in the Preferences dialog's controls in the sign-in recipe.",
      "Auto Run: each area remembers whether it was recorded in Admin or Self Service mode, and every trip to it switches to that mode first. Re-mapping a module records this for areas you already have.",
      "Auto Run: when two cases start with the same steps, the assistant's replay carries on into the second case instead of starting again, but only when the first case saved nothing and stayed in one tab; otherwise it says why it started over.",
      "Auto Run: in a discovery that must not save, a save that was stopped is now reported as blocked, not as written.",
      "Modules: one module is now offered only on machines where it has been switched on.",
    ],
  },
  {
    version: "2.2.3-beta.20",
    date: "2026-10-21",
    items: [
      "Auto Run: the assistant now follows the same written rules as the Playwright pipeline, for writing, repairing, rewriting and auditing scripts, whatever tools it has, and the main Auto Run answers end with the rules that apply at that moment.",
      "Auto Run: new /tcm:script-pbi command scripts a batch of one PBI's cases from one command.",
      "Auto Run: when a case and the app disagree, the assistant reports it instead of bending the check to fit the page, and the case card asks you to rule whether the case or the app is right. A case waiting for a rewrite is released by editing it, saving its script, or Undo ruling.",
      "Auto Run: checks take their values from the case or say where they come from; a repair cannot drop checks, add page scripts, fixed waits or retries, or quietly ignore errors without a recorded reason; and a script stays marked checked only while it passes.",
      "Auto Run: a product bug the assistant notes is shown on the cases it names and at the top of the run report.",
      "Auto Run: when the same failure comes back after a repair, the assistant stops instead of trying again and again.",
      "Test files: the assistant can make a file a test uploads, such as a spreadsheet with a bad row, and save it to Test files. Test files only hold files a test uploads.",
      "Fixes: the Setup panel's rows no longer overlap; an assistant reset no longer loses your sign-in; area clicks always land on the right item; a long API template list no longer overflows the assistant's answer.",
    ],
  },
  {
    version: "2.2.3-beta.19",
    date: "2026-10-20",
    items: [
      "Auto Run: scripts can check every item of a list (expect_each), for example that every card shows its name and dates, instead of only counting them.",
      "Auto Run: new checks for the order of a list's items (expect_order) and where one element sits next to another (expect_position), plus patterns for text that varies (\"Showing 1-10 of\" any number) and at-least or at-most counts.",
      "Auto Run: a check of the page address now waits like every other check, and a count, list, order or position check waits until the page has stopped changing.",
      "Auto Run: when the assistant saves a script, a \"this is not here\" check that could never fail is refused until the script shows the thing does appear where it should, and loose record names or records without a precondition are pointed out.",
      "Auto Run: no check ever shows the value typed in a password field.",
      "Export to Playwright: the new checks export with the same rules, so the exported test passes and fails the same way.",
    ],
  },
  {
    version: "2.2.3-beta.18",
    date: "2026-10-20",
    items: [
      "AI Bridge: assistants get fewer, leaner tools. Several were merged into one, so each assistant session loads much less, and an assistant still using an old tool name is told the new one.",
      "AI Bridge: the network, cookie and element tools have their own Network tools switch per environment, off by default.",
      "Auto Run: when a menu moves and a run cannot reach an area, the assistant can repair the area's menu path itself, with a reason. Areas shows the repair and can put the old path back.",
      "Auto Run: during discovery, with API Templates on, the assistant builds and proves an API template from the request the page sent.",
      "Settings, Logs: one line for each assistant tool call, with its name and how it ended.",
      "The app is a little smaller: unused code and a screen-capture library are gone.",
    ],
  },
  {
    version: "2.2.3-beta.17",
    date: "2026-10-20",
    items: [
      "Auto Run: when a script's precondition no longer fits, the assistant can add, remove or change it in a repair, with a one-line reason that the save answer shows.",
      "Auto Run: the script editor lists the precondition changes an assistant made, with their reasons, and can put each one back.",
    ],
  },
  {
    version: "2.2.3-beta.16",
    date: "2026-10-20",
    items: [
      "Playwright: the Overview's numbers count up when the tab opens (not when reduced motion is on), and its folders are shown as a tree.",
      "Playwright: List again is now Refresh, and the Accounts tab no longer shows a number.",
      "Auto Run: the environment and the search by ID now sit in Setup, the second Test cases title is gone, and Has a script lists only the cases that already have a script.",
      "Auto Run: a test file a script needs but the folder lacks is named in Setup, open or shut.",
      "AI Bridge: the AI Tools Breakdown is shorter and plainer, and starts with the best way to have an assistant write test cases.",
      "The app is a little smaller and opens its first screen a little sooner.",
    ],
  },
  {
    version: "2.2.3-beta.15",
    date: "2026-10-20",
    items: [
      "Auto Run: a reset, and a replay that finds the browser already signed in, now keep the sign-in. Before, a cookie the application's pages rewrite made every reset sign in again.",
      "Auto Run: a guard on a pop-up (when visible) no longer treats a button that is hidden or off the page as shown, so a cookie banner the run already closed no longer fails the step.",
      "Auto Run: a script may end with one clean-up step that removes what the case made. In an unattended run it runs even after a step failed, and it never turns a passed case failed.",
      "Auto Run: the assistant can stop a replay that is going (stop_autorun_replay), leave the page out of discovery answers, and gets the page when a replay stops at a failing step.",
      "Auto Run: a precondition check that could not reach the database is tried once more before the replay stops.",
      "Auto Run: the save check remembers what discovery saw across sessions, accepts a \"there is none\" check on something a probe found missing, and says which elements a locator matched.",
    ],
  },
  {
    version: "2.2.3-beta.14",
    date: "2026-10-20",
    items: [
      "Auto Run: while the assistant discovers or replays, it can read the requests the application's own pages send and what came back, search them and save them to a file, so it can build API templates from real requests. Passwords, tokens and session values are always hidden.",
      "Auto Run: the assistant can set a test header or cookie to try an edge case. Every answer names what it changed, a passing replay says it passed with those changes in place, and a reset takes them away. The sign-in's own cookies can never be changed.",
      "Auto Run: the assistant can look closely at one element: its styles, the click listeners on it and above it, its animations and its structure. Scripts can also check a style, for example that a button turned red (expect_style).",
    ],
  },
  {
    version: "2.2.3-beta.13",
    date: "2026-10-19",
    items: [
      "Test cases can now carry formatting: bold and italic in steps, and lists, bold, italic and code blocks in the List of Prerequisites. TCM shows it formatted and Azure DevOps shows it the same way.",
      "A query in a step can sit on its own lines, so it is easy to read in Azure DevOps and in TCM; in the prerequisites it shows as a code block.",
      "Steps and prerequisites you have not edited are never rewritten when you save, and existing cases look exactly as before.",
      "The step and prerequisites editors are multi-line, with a Preview.",
      "A Bug filed from a failed step shows the step's formatting, with each step kept separate.",
    ],
  },
  {
    version: "2.2.3-beta.12",
    date: "2026-10-18",
    items: [
      "Auto Run replays no longer sign in again every time: a replay in a browser already signed in as its account goes straight to the case's area. Moving between exploring and replaying keeps the browser and its sign-in.",
      "The assistant has a reset for the Auto Run browser: it closes extra tabs, clears dialogs and goes home without signing out.",
      "A save guard now lasts only as long as the discovery or call that set it, so a later replay that saves is no longer blocked. Your End discovery button on the Setup card still closes the assistant's browser.",
    ],
  },
  {
    version: "2.2.3-beta.11",
    date: "2026-10-18",
    items: [
      "Auto Run discovery tells the assistant what the page showed after each click - a toast, an alert or a field message, including inside a frame - so it learns about a refusal on the same step instead of from a later wait.",
      "When the application refuses a request a click sent, the action fails with the application's own message and its trace id, so the server log can be found. Saved cases that check a refusal on purpose still pass in unattended runs; a failed step now names the refusal that came before it.",
      "Auto Run remembers the validation rules the application showed in each area, and the assistant's guide lists them before it starts, so the next assistant does not hit the same rule again. The assistant can also record or remove one.",
    ],
  },
  {
    version: "2.2.3-beta.10",
    date: "2026-10-18",
    items: [
      "Saving to the app's cache no longer slows the screen down: the app keeps a small list of when each cached item was saved instead of re-reading all of them on every save.",
      "The app's own cache file is written in the background, once for a burst of changes, instead of on every change. Signing in as someone else still clears it at once, and closing the app or restarting to update saves what is pending.",
    ],
  },
  {
    version: "2.2.3-beta.9",
    date: "2026-10-18",
    items: [
      "Export to Playwright now hands over what TCM knows about each case: a From TCM part with what the case sets up, creates and cleans up, the common components it uses, Preconditions rows marked (from TCM), the order cases need to run in, and the app quirks TCM has recorded for it.",
      "Auto Run's Setup panel has a Protected records list: the records your tests must never change or delete. Export to Playwright writes it into the repo so the assistant finishing a spec knows to leave them alone.",
      "Export to Playwright warns before writing when a case appears to delete records, depends on another case, or leans on a position in a list.",
      "Exporting again keeps what the repo added: its own Preconditions rows, Uses lines and notes stay where they are.",
      "Sync shows an exported case as Out of date when what TCM knows about it changes, not only its steps.",
      "The Finish in the repo prompt points the assistant at the new parts of each case.",
      "The app is smaller to download and install.",
      "The Modules screen scrolls with one scrollbar, and the lines in the module tree turn smoothly.",
    ],
  },
  {
    version: "2.2.3-beta.8",
    date: "2026-10-17",
    items: [
      "The AI Bridge switches now belong to each environment: the tools an assistant may use, Create, update and delete, Run database changes without asking, and API templates. Switching environment switches them too. Your current settings stay with the environment that is active when you update; other environments start with the write switches off.",
    ],
  },
  {
    version: "2.2.3-beta.7",
    date: "2026-10-17",
    items: [
      "Export to Playwright suggests a folder for each case from its title, such as the Proficiency Levels folder for a Proficiency Levels case: press Use on the case, or Use suggested folders for all of them.",
      "The folder fields in Export to Playwright and New folder use the app's own dropdown, and a new folder you type is kept even when it starts like an existing one.",
    ],
  },
  {
    version: "2.2.3-beta.6",
    date: "2026-10-17",
    items: [
      "Auto Run has a Suspected defects button beside the last-result filters: it shows only the cases marked as a suspected application defect, and works together with the result buttons.",
    ],
  },
  {
    version: "2.2.3-beta.5",
    date: "2026-10-17",
    items: [
      "Preview notes are now plain: fields with no data, symbols drawn with a fallback font, and anything else under Other notes.",
    ],
  },
  {
    version: "2.2.3-beta.4",
    date: "2026-10-17",
    items: [
      "The database tools now refuse a few more ways of hiding a second statement inside a query.",
      "Auto Run waits for the page's loading indicator to go before each action, so the first case of a run no longer fails while the app is still starting up.",
      "Auto Run scripts can reset a list on every run, removing what an earlier run left while keeping the rows you name.",
    ],
  },
  {
    version: "2.2.3-beta.3",
    date: "2026-10-16",
    items: [
      "The Playwright tab's Overview and the Export to Playwright window have a New folder button: it makes a feature folder in your clone, ready for specs and test cases and kept in git when you commit.",
    ],
  },
  {
    version: "2.2.3-beta.2",
    date: "2026-10-16",
    items: [
      "Export to Playwright accepts any folder name the repo can hold, such as DW-competencies, instead of only lower-case names with hyphens.",
      "In Export to Playwright, one case can go to its own folder apart from the rest of its area: press Own folder beside it.",
    ],
  },
  {
    version: "2.2.3-beta.1",
    date: "2026-10-16",
    items: [
      "In Auto Run, the test case search now takes several cases at once: separate ids or words with commas, for example 135592, 135601.",
    ],
  },
  {
    version: "2.2.2",
    date: "2026-10-16",
    items: [
      "The Modules page fills the window and comes alive: power flows from the core along every module that is on, a newly switched-on module lights up its path, and switching one off drains the power back up its path while its card goes dark at once.",
      "When you switch a module on, its tab in the sidebar is highlighted with a glowing border and a few sparkles until you open it.",
      "With Database Access off, the AI Bridge screen no longer leaves an empty middle column.",
      "The Auto Run tab in the sidebar no longer says In Dev, and the Playwright icon now moves when you point at it, like the others.",
      "When your assistant explores the app for Auto Run, it now notes the API templates it comes across, so the test data they make can be reused instead of set up through the screens again.",
    ],
  },
  {
    version: "2.2.1",
    date: "2026-10-16",
    items: [
      "New Modules page, opened from Settings: switch on only the parts of the app you need, laid out as a tree where a module comes on once the one it needs is on. Database Access, Writing Style, Auto Run, API Templates and Playwright are modules; test case management is always there. It replaces the Enable Advanced Features switch. Updating keeps everything you use today, and switching a module off only hides it: nothing is deleted.",
      "The Playwright tab follows your repo's folders at any depth: the Overview, the Runner's test tree, Export to Playwright and the Finish in the repo prompt all work with features nested however the repo arranges them.",
      "When an action in an Auto Run step fails, the rest of that step is skipped instead of each later action waiting out its own timeout, so a failed step no longer holds a run up for minutes. The skipped actions show as not run.",
      "Export to Playwright and Sync no longer refuse a case whose script has no Runs as: they use the account the case ran as on its newest passing run. A script's own Runs as still wins.",
      "The Playwright tab fills the window: the Runner's test list and output grow to the bottom, and both columns end on the same line.",
    ],
  },
  {
    version: "2.2.1-beta.2",
    date: "2026-10-15",
    items: [
      "When an action in an Auto Run step fails, the rest of that step is skipped instead of each later action waiting out its own timeout, so a failed step no longer holds a run up for minutes. The skipped actions show as not run.",
    ],
  },
  {
    version: "2.2.1-beta.1",
    date: "2026-10-15",
    items: [
      "Export to Playwright and Sync no longer refuse a case whose script has no Runs as: they use the account the case ran as on its newest passing run. A script's own Runs as still wins.",
      "The Playwright tab fills the window: the Runner's test list and output grow to the bottom, and both columns end on the same line.",
    ],
  },
  {
    version: "2.2.0",
    date: "2026-10-15",
    items: [
      "New Playwright tab (with Advanced Features on): point it at your clone of the team's Playwright repo. Overview shows what the repo holds; Runner picks tests from the repo's tree and runs them hidden, shown or in debug with the same count check as npm run qa, live output, Stop and past reports; Accounts adds, edits, renames and deletes the repo's test accounts through npm run users, with a preview first and passwords shown only when you ask; Sync shows which exported cases changed and updates just those, or adds the ones not in the repo yet.",
      "Export to Playwright writes a PBI's passing Auto Run scripts into your clone. It checks the repo first: new cases are ticked, cases already in the repo are skipped unless you tick one to replace it, cases the repo marks as Excluded are never exported, and the repo's own Added by engineer, Also and Assertion floor blocks are kept. Table checks now export too. Nothing is run, committed or pushed in the clone.",
      "After an export, a Finish in the repo card gives a ready-to-copy prompt for Claude Code in your clone that runs the raw specs, then the repo's own refactor, lint and live check, to turn the export into a finished page object and spec.",
      "Test cases now carry a Priority (1 to 4). New cases are created with Priority 2 unless you pick another; updating a case leaves its priority as it is unless you change it. Priority is in Manual Entry, the case editors, bulk edit, and the JSON import and export as \"priority\".",
      "A script's setup now runs whenever its case runs, with no approval step.",
      "Auto Run groups a run into batches wherever it has to pause. Scripts can say which settings they need, such as Approval workflow ON, and Auto Run groups the cases so each batch agrees, tries to keep the pauses few, and pauses before each batch to say what to set and what to put back.",
      "An unattended run waits out a dropped network or VPN instead of failing every case: it pauses, tells you, counts down, and re-runs the case it interrupted once the connection is back. You can stop it at any time.",
      "Auto Run is faster and steadier: trips around the site open menus from where the page already is, screenshots no longer hold up the next step, it waits for a page to finish loading before clicking, closes known pop-ups (such as PeoplesHR's cookie banner) by itself, and opens and refreshes quickly on a PBI with many cases without freezing the window.",
      "Auto Run no longer leaves Edge windows behind, shows one browser window per case when watched, and no longer stops answering on a computer where Edge syncs your account. A Release Auto Run browser button in Setup frees a browser that has gone, and a rejected saved sign-in is dropped and replaced with a fresh one.",
      "Auto Run shows saved, repaired or deleted scripts without reloading the screen, and the Setup panel follows you down the page.",
      "New Auto Run checks: whether a checkbox or switch is ticked, whether a control is enabled or disabled, and whether an attribute is absent. Clicks reach checkboxes and switches drawn behind their label without following a link in it.",
      "API template runs on the same account within two minutes reuse one signed-in browser and skip the sign-in. API fixtures can record the exact name a step gave a draft, so a script can open its own draft by name, and can skip a stage their cycle does not include.",
      "Your assistant writes and repairs Auto Run scripts faster and with fewer mistakes: it explores the site itself before writing, maps menus, reads pages as working locators including their visible text, runs several discovery steps at once, checks a save without saving, sends only the steps a repair changes, gets clearer answers about long replays and failures, and can read or delete a script (a deleted script is kept aside for 30 days). A discovery for a case marked Must not save blocks every save the page sends.",
      "How To Use shows Auto Run, API Templates and Playwright only when Advanced Features is on.",
      "The Playwright tab opens much faster: it no longer freezes the window while reading the repo, keeps the test list across restarts until the specs change, shows accounts straight away, and only loads a tab when you open it. Many other screens no longer freeze the window while reading files, and long lists redraw only the rows that change.",
    ],
  },
  {
    version: "2.1.3-beta.28",
    date: "2026-10-14",
    items: [
      "Every change that undoes a setup's approval now says which cases need approving again: saving a fixture or script, re-proving, removing or importing an API template.",
      "Before a run, Auto Run lists the selected cases whose setup is not approved and offers to run the rest.",
      "When your assistant asks for failures without naming a run, it is told which run it read and which other recent runs had failures.",
    ],
  },
  {
    version: "2.1.3-beta.27",
    date: "2026-10-14",
    items: [
      "API fixtures can now record the exact name a step gave a draft, so scripts can open their own draft by name, and a fixture can skip a stage its cycle does not include (such as Competencies).",
      "Saving a fixture lists the scripts whose setup needs approving again.",
      "Your assistant gets smaller answers when it asks (the guide by section, page reads and template flows left out on request), page reads now include visible text, and a repair can send only the steps it changes.",
      "The Playwright Runner says why when the repo's test list could not be loaded.",
    ],
  },
  {
    version: "2.1.3-beta.26",
    date: "2026-10-14",
    items: [
      "An unattended run now waits out a dropped network or VPN instead of failing every case: it pauses, tells you, counts down, and re-runs the case it interrupted once the connection is back. You can stop it at any time.",
      "The Playwright tab is reorganised into Overview, Runner, Accounts and Sync, with a cleaner header, status badges, tables and an output console.",
      "Export to Playwright no longer lists cases without a script, groups the rest by module, and sums up what will be exported.",
    ],
  },
  {
    version: "2.1.3-beta.25",
    date: "2026-10-14",
    items: [
      "Small improvements.",
    ],
  },
  {
    version: "2.1.3-beta.24",
    date: "2026-10-14",
    items: [
      "Auto Run closes a project's known pop-ups by itself. List them in the sign-in recipe under close_when_shown, and before each click, fill, drag or upload the runner closes any that is showing and notes it in the step. PeoplesHR's cookie banner is listed in the built-in recipe, so scripts no longer need a guard for it.",
    ],
  },
  {
    version: "2.1.3-beta.23",
    date: "2026-10-14",
    items: [
      "Test cases now carry a Priority (1 to 4). New cases are created with Priority 2 unless you pick another; updating a case leaves its priority as it is unless you change it. Priority is in Manual Entry, the case editors, bulk edit, and the JSON import and export as \"priority\".",
    ],
  },
  {
    version: "2.1.3-beta.22",
    date: "2026-10-13",
    items: [
      "After an export to Playwright, a Finish in the repo card gives a ready-to-copy prompt for Claude Code in your clone. It runs the raw specs, then the repo's own refactor, lint and live check, and turns the export into a finished page object and spec.",
    ],
  },
  {
    version: "2.1.3-beta.21",
    date: "2026-10-13",
    items: [
      "A discovery for a case marked Must not save now blocks every save the page sends, not just reports it, and more kinds of save request are recognised.",
      "Before each click or fill, Auto Run waits briefly for the page to finish loading, so a button that appears early no longer sends the page somewhere else.",
      "New check: whether a checkbox or switch is ticked. Links whose text sits outside their own box can now be clicked, and collapsed panels count as hidden.",
      "Your assistant gets clearer answers: what a long replay is doing, every step of a tried component, a shorter fixture list, and more room for notes about the app. A script can now return to its area from inside a when-visible step.",
    ],
  },
  {
    version: "2.1.3-beta.20",
    date: "2026-10-13",
    items: [
      "Auto Run groups a run into batches wherever it has to pause, and shows Batch 1, Batch 2 and so on in the execution order, while it runs, and in past runs.",
      "Scripts can now say which settings they need, such as Approval workflow ON. Auto Run groups the cases so each batch agrees, tries to keep the pauses few, and pauses before each batch to tell you what to set and what to put back.",
    ],
  },
  {
    version: "2.1.3-beta.19",
    date: "2026-10-13",
    items: [
      "Auto Run opens and refreshes much faster on a PBI with many cases, and no longer freezes the window while it loads the scripts.",
    ],
  },
  {
    version: "2.1.3-beta.18",
    date: "2026-10-13",
    items: [
      "Export to Playwright now checks the repo first: new cases are ticked, cases already in the repo are skipped unless you tick one to replace it, and cases the repo marks as Excluded are never exported.",
      "Sync has an Add new button that exports only the cases not in the repo yet, and lists any it could not add with the reason. Cases written in the repo itself are left alone unless you tick them.",
    ],
  },
  {
    version: "2.1.3-beta.17",
    date: "2026-10-13",
    items: [
      "Auto Run in Edge no longer stops answering partway through a run on a computer where Edge syncs your account: steps that find an element by its role kept failing with \"the browser did not answer\" after about ten seconds. Auto Run's browser now starts without syncing, so your extensions no longer open tabs over the page being tested.",
    ],
  },
  {
    version: "2.1.3-beta.16",
    date: "2026-10-13",
    items: [
      "Export to Playwright no longer refuses scripts with table checks: row present, row absent, row count and column order now export, and read the table the same way Auto Run does.",
    ],
  },
  {
    version: "2.1.3-beta.15",
    date: "2026-10-13",
    items: [
      "The Playwright tab now sits right under Auto Run in the sidebar. The other tabs keep their Ctrl+number shortcuts.",
    ],
  },
  {
    version: "2.1.3-beta.14",
    date: "2026-10-13",
    items: [
      "New Playwright tab (with Advanced Features on): point it at your clone of the team's Playwright repo to run its tests, manage its test accounts and keep exported scripts up to date.",
      "Runner: pick tests from the repo's tree and run them hidden, shown or in debug, with the same count check as npm run qa, live output, Stop, and past reports.",
      "Accounts: add, edit, rename and delete the repo's test accounts through npm run users, with a preview before anything is applied. Passwords show only when you ask.",
      "Sync: see which exported cases changed since they were exported and update just those.",
      "Export to Playwright now lives in the Playwright tab, and re-exporting a case keeps the repo's Added by engineer, Also and Assertion floor blocks.",
    ],
  },
  {
    version: "2.1.3-beta.13",
    date: "2026-10-13",
    items: [
      "With Watch on, an unattended run now shows one browser window for each case instead of a second, blank one beside it.",
      "Auto Run now shows scripts you or your assistant save, repair or delete without reloading the screen.",
      "Your assistant can read a saved script and delete one. A deleted script is kept aside for 30 days, and a script cannot be deleted while its case is running.",
      "The Setup panel on Auto Run now follows you down the page.",
      "How To Use shows Auto Run and API Templates only when Advanced Features is on.",
    ],
  },
  {
    version: "2.1.3-beta.12",
    date: "2026-10-13",
    items: [
      "Every line your assistant reads from a page now leads to a working locator, page reads are shorter, and a switch drawn behind its label is no longer seen as hidden. A page with such a switch can now count one more match than before.",
      "New checks: a control is enabled, a control is disabled, and an attribute is absent. A control counts as disabled the same way Playwright counts it, for checks and clicks alike.",
      "Saving a script is stricter about what the assistant has seen: a part of a name it saw is enough only for checks that may match several elements, and a narrowed area must match exactly one element.",
      "Clicking a checkbox or switch through its label no longer follows a link inside that label.",
    ],
  },
  {
    version: "2.1.3-beta.11",
    date: "2026-10-13",
    items: [
      "Replays your assistant starts no longer block it: it can close the browser its own replay left open (starting a discovery does so too), and it is told what stays blocked until then. A browser you are using is never closed by the assistant.",
      "A long replay no longer times out on your assistant: it answers that the replay is still running and picks it up again when asked, and a replay of the same case carries on from the step it stopped at when nothing else has used the browser.",
      "The app no longer asks you to allow a replay of a Must not save script; saves stay blocked during the replay as before.",
      "Your assistant can probe a chained locator, mark a suspected defect straight after a replay, and a dry run's answer always starts with \"Dry run: nothing was saved.\"",
    ],
  },
  {
    version: "2.1.3-beta.10",
    date: "2026-10-12",
    items: [
      "A check that can pass with several matches, such as waiting for something to disappear or counting items, now accepts a locator your assistant saw matching more than one element, so a check like \"no Edit button other than the shared draft's\" saves. Clicks and fills still need a locator seen matching exactly one element.",
      "Auto Run counts how many elements a locator matched more carefully: only the exact locator that matched gets credit, a page read counts duplicates, and older plain-text locators are counted including hidden elements.",
    ],
  },
  {
    version: "2.1.3-beta.9",
    date: "2026-10-11",
    items: [
      "Your assistant can repair an Auto Run script, or change a component, as often as it needs to, and a repair may drop a check that no longer applies. A step it leaves unchecked still says why, and the script editor shows how often a script was repaired since you last saved it.",
    ],
  },
  {
    version: "2.1.3-beta.8",
    date: "2026-10-11",
    items: [
      "When your assistant writes a PBI's Auto Run scripts, it marks the cases that change shared data or need the site in a particular state (for example, no cycles yet), and sets the run order so those cases run without setting up the environment again. It tells you the order and any point where a reset cannot be avoided.",
    ],
  },
  {
    version: "2.1.3-beta.7",
    date: "2026-10-10",
    items: [
      "Your assistant writes Auto Run scripts faster: during discovery, reading a screen counts as seeing it, a refused save lists every problem at once with a suggestion for each, and a save can be checked without saving.",
      "Your assistant can run several discovery steps in one go, and starts repeat work from a short list of rules instead of the whole guide.",
      "Only the application's own pages count as seen, and a screen read only in part no longer forgets what was seen before.",
    ],
  },
  {
    version: "2.1.3-beta.6",
    date: "2026-10-10",
    items: [
      "If the Auto Run browser has gone without the app noticing, it is let go instead of blocking discovery or replays, and a replay always says why it stopped. A new Release Auto Run browser button in Auto Run's Setup clears it and closes only the app's own browsers, so you never need to restart the app.",
      "When the site rejects a saved sign-in (\"Cookie has been tampered\"), Auto Run drops that saved session and signs in fresh, and a sign-in is only saved once it has fully finished.",
      "Your assistant gets clearer hints: how to try a component that is not saved yet, which page the browser was on when a component failed, and suggestions from the same page first.",
    ],
  },
  {
    version: "2.1.3-beta.5",
    date: "2026-10-10",
    items: [
      "Unattended runs no longer leave Edge windows behind. Each browser Auto Run opens is closed with everything it started, a browser that is still running is reused for the next case, and Stop or quitting the app closes them all. A program you open from the Auto Run browser, such as a downloaded file in Excel, is left open.",
      "When your assistant asks to replay a case to a step while it is still exploring the site, the app ends its discovery first and keeps what it mapped, and the request you are asked to allow says so.",
      "Discovery remembers every element it has seen on a screen, and a locator already used by a script the assistant saved for the same screen counts as seen, so a script that saved yesterday is not refused today.",
    ],
  },
  {
    version: "2.1.3-beta.4",
    date: "2026-10-10",
    items: [
      "The box beside Watch the browser is now called Pause before each action. It adds or removes the short wait before each click, fill and drag; the purple outline shows either way.",
    ],
  },
  {
    version: "2.1.3-beta.3",
    date: "2026-10-10",
    items: [
      "Auto Run moves around the site faster: a trip to a screen opens the menu from wherever the page already is instead of reloading the home page first, and after a trip home it waits half a second for pop-ups instead of a second and a half.",
      "Each step's screenshot is taken without holding up the next step, and Must not save cases no longer pause images, styles and scripts, so runs finish sooner. Every request that can save is still stopped.",
      "A new Highlight each action box beside Watch the browser turns off the outline and the short pause before each click, fill and drag, in watched runs and in the Auto Run browser.",
    ],
  },
  {
    version: "2.1.3-beta.2",
    date: "2026-10-10",
    items: [
      "API template runs on the same account within two minutes of each other reuse one signed-in browser, so the second run skips the sign-in and finishes in seconds. The browser closes on its own after two idle minutes, and gives way to anything else that needs the account.",
      "Your assistant makes fewer mistakes with Auto Run: it is told exactly where each screenshot is, saves scripts that open a setup or fixture draft by its id, and is no longer refused for a checked box, a filter, its own uploaded file, a picked date or a dash written differently. When a step is refused it is told the closest thing it did see.",
      "Saving an area during discovery always checks it from a freshly loaded home page, so a menu left closed no longer refuses it.",
    ],
  },
  {
    version: "2.1.3-beta.1",
    date: "2026-10-09",
    items: [
      "Auto Run can export a PBI's passing scripts to your clone of the team's Playwright repo: choose Export to Playwright from the PBI's menu, pick the clone folder, check where each area's tests go, preview, then write. Nothing is run, committed or pushed in the clone.",
    ],
  },
  {
    version: "2.1.2",
    date: "2026-10-09",
    items: [
      "Auto Run can carry on in the background: press Run in background (or Escape) and keep using the app. A pill in the title bar shows how far the run has got, turns amber when a reset is needed, and opens the review when it finishes.",
      "Your assistant can now discover the site itself before writing Auto Run scripts: it opens the browser, signs in and explores the screens, and the app keeps a map of what it saw. A script is only saved when every element it uses was seen on the live site.",
      "Your assistant can map the menus of the modules you name in one go, saving every screen as an area without filling in or saving anything. Areas you recorded are left as they are, and Last menu mapping in the Discovery window shows what the latest mapping found.",
      "Auto Run's Setup has a Discovery row: see what has been explored, which areas need another look, the save requests discovery made, and end a discovery from there.",
      "Auto Run components: steps for a common control, such as picking a date or confirming a dialog, are worked out once and reused by every script, so fixing one fixes them all. They are listed under Components in Auto Run's Setup.",
      "Imported Auto Run scripts are checked against the live site the same way as scripts your assistant saves.",
      "Auto Run runs faster: sign-in pop-ups are watched together in one short window, an unattended run keeps one browser with a fresh session for each case, and waits and clicks check the page more quickly. The run report shows how long each case spent on each part.",
      "The Queue can be grouped by area: turn on Group by area to see cases under nested, foldable groups with counts. View in browser shows the same groups.",
      "Queue cases are now selected by clicking them, as in Update Test Cases: Ctrl-click to add or remove one, Shift-click for a range, and the arrow keys to move between them.",
      "On Import Test Cases, a new case that its file changed shows what changed on its row, until you dismiss the change report.",
      "On the AI Bridge tab, each tool's explanation sits behind an information icon, and the environment shows just its site name.",
      "Uploading to a PBI no longer warns that no test suite could be made when the app goes on to make it the other way, and Share for review explains why Azure DevOps refused to attach the draft.",
    ],
  },
  {
    version: "2.1.2-beta.2",
    date: "2026-10-09",
    items: [
      "Auto Run runs faster: sign-in pop-ups are watched together in one short window instead of waited out one by one, an unattended run keeps one browser with a fresh session for each case, and waits and clicks check the page more quickly.",
      "Each case in an unattended run now records how long it spent opening, signing in, reaching its area and on every step, shown in the run report.",
      "The Queue can be grouped by area: turn on Group by area to see cases under nested, foldable groups with counts. View in browser shows the same groups.",
      "Queue cases are now selected by clicking them, as in Update Test Cases: Ctrl-click to add or remove one, Shift-click for a range, and the arrow keys to move between them. A group's tick box selects every case in it.",
      "On the AI Bridge tab, each tool's explanation sits behind an information icon, and the environment shows just its site name.",
      "Uploading to a PBI no longer warns that no test suite could be made when the app goes on to make it the other way, and remembers which areas need that.",
      "Share for review explains why Azure DevOps refused to attach the draft, and counts an existing link as shared.",
    ],
  },
  {
    version: "2.1.2-beta.1",
    date: "2026-10-09",
    items: [
      "Auto Run can carry on in the background: press Run in background (or Escape) and keep using the app. A pill in the title bar shows how far the run has got, turns amber when a reset is needed, and opens the review when it finishes.",
      "Your assistant can now discover the site itself before writing Auto Run scripts: it opens the browser, signs in and explores the screens, and the app keeps a map of what it saw. A script is only saved when every element it uses was seen on the live site.",
      "Auto Run's Setup has a Discovery row: see what has been explored, which areas need another look, the save requests discovery made, and end a discovery from there.",
      "Imported Auto Run scripts are checked against the live site the same way as scripts your assistant saves.",
      "Auto Run components: steps for a common control, such as picking a date or confirming a dialog, are worked out once and reused by every script, so fixing one fixes them all. They are listed under Components in Auto Run's Setup, and a run shows a component's lines together.",
      "On Import Test Cases, a new case that its file changed shows what changed on its row, until you dismiss the change report.",
    ],
  },
  {
    version: "2.1.1",
    date: "2026-10-08",
    items: [
      "The AI Bridge tab has a Writing style card: write or upload your own test design rules for the assistant and update them whenever your policy changes, without waiting for a new version. Turn them on with Use custom writing style.",
      "Auto Run scripts can do much more: reload the page, press keys and key combinations, drag to reorder a list, answer browser dialogs, work across several tabs, visit another recorded area and come back, and check the focus, tables and grids.",
      "Auto Run can check downloaded files: their name, and the headers, cells or text of spreadsheets, CSV, text and PDF files. A run's downloads show in Past runs, the review and the report, with an Open button.",
      "An Auto Run script can fail or flag a case when the page has a script error or a server error.",
      "A failed or blocked Auto Run case can be replayed to the step where it stopped, from the run review or Past runs.",
      "Auto Run scripts can name shared state a case changes or needs. Auto Run then suggests an execution order, shows where the environment must be reset, and pauses a run there until you choose Continue or Stop. It keeps its own execution order for each PBI.",
      "API Templates has a Fixtures tab. A fixture runs saved templates in order to make a draft the same way every time, and an Auto Run script can get a fresh draft of its own from a fixture before each run, once you approve its setup.",
      "Clean up drafts lists the drafts your test runs made, by name prefix and age, names the delete template for each, and deletes only the ones you tick, after you confirm. Each environment has a test name prefix, AUTOTEST unless you change it.",
      "A case marked Must not save is guarded more closely: a save sent as a sign-in leaves the page, or from a tab the page opens, is stopped.",
      "Auto Run uses the full window. Its cases can be searched by id or title and opened to show their script, steps and files, scripts read as plain sentences with Edit script for the detail, and setup sits beside the list as a short summary.",
      "In Auto Run's Accounts, the logins the assistant proposes can be searched and ticked all at once.",
      "On Import Test Cases, specs can only be Markdown (.md) files or Azure DevOps wiki links.",
      "In the queue, Remove all is now Clear queue, renaming happens from the selection bar when cases are ticked, and Export JSON is in View Test Cases.",
      "Text in buttons, pills and badges sits in the middle of its box, and several buttons have shorter names.",
      "A long stage line on API Templates wraps below the template's title instead of squeezing it.",
      "The app opens faster.",
      "Security updates and small reliability fixes.",
    ],
  },
  {
    version: "2.1.1-beta.16",
    date: "2026-10-07",
    items: [
      "The switch on the Writing style card now reads Use custom writing style.",
    ],
  },
  {
    version: "2.1.1-beta.15",
    date: "2026-10-07",
    items: [
      "The AI Bridge tab has a Writing style card: write or upload your own test design rules for the assistant, and update them whenever your policy changes, without waiting for a new version. Your first style is the risk-tiered rules, switched on if you were using that trial.",
    ],
  },
  {
    version: "2.1.1-beta.14",
    date: "2026-10-07",
    items: [
      "The risk-tiered test design trial on the AI Bridge tab follows the updated testing policy, and the assistant can review a test plan or PBI and propose which cases belong in the Regression suite. It changes no tags until you say yes, and then only through a file you import.",
    ],
  },
  {
    version: "2.1.1-beta.13",
    date: "2026-10-07",
    items: [
      "The status dots in Auto Run's Setup summary line up with their labels.",
    ],
  },
  {
    version: "2.1.1-beta.12",
    date: "2026-10-07",
    items: [
      "Each line in Clean up test-made drafts names the delete template that will remove it.",
      "Steps run by Replay to step say which tab they ran in.",
      "Downloads from a run are removed with the run, and a spreadsheet too large to check is refused instead of read.",
      "Names of areas and shared-state marks, table headers and dialog text treat unusual spaces as ordinary spaces.",
      "A collapsed Auto Run case shows a marker when it has a suspected defect.",
    ],
  },
  {
    version: "2.1.1-beta.11",
    date: "2026-10-07",
    items: [
      "Auto Run scripts can press key combinations such as Ctrl+ArrowUp, press a key several times, and drag items to reorder a list.",
      "Auto Run scripts can check what a browser dialog says and press OK or Cancel, or type into it, and can fail a case on a dialog they did not expect.",
      "Auto Run scripts can check tables and grids: a row with given values, no such row, a column in order, and the number of rows.",
      "An Auto Run script can fail or flag a case when the page has a script error or a server error, and a flagged case shows page errors seen.",
      "Auto Run download checks can read PDFs: their text, their number of pages, and text on a given page.",
      "An Auto Run script can visit another recorded area, such as a settings screen, and come back to its own.",
    ],
  },
  {
    version: "2.1.1-beta.10",
    date: "2026-10-06",
    items: [
      "Auto Run scripts can follow a tab the page opens, open a second tab, switch between tabs and close them, and each step says which tab it ran in.",
      "A tab the page opens during a Must not save case is guarded before it can send anything, and a sign-in in one tab never lets another tab save.",
    ],
  },
  {
    version: "2.1.1-beta.9",
    date: "2026-10-06",
    items: [
      "Auto Run's Script window shows the script in plain sentences, step by step, with Edit script for the full detail.",
      "A case marked Must not save now also stops a save the page sends as a sign-in leaves it, however late it arrives.",
    ],
  },
  {
    version: "2.1.1-beta.8",
    date: "2026-10-06",
    items: [
      "Auto Run's dialogs use most of the window, so scripts, runs and settings are easier to read, and the script editor's steps scroll beside the script instead of in a short box.",
      "Auto Run uses the full width of the window, and its setup sits beside Past runs as well as the test cases.",
      "Expand all and Collapse all are now one floating button at the bottom of Auto Run's list.",
      "The line above Auto Run's test cases shows the environment, and only mentions setup when something needs attention.",
    ],
  },
  {
    version: "2.1.1-beta.7",
    date: "2026-10-06",
    items: [
      "API Templates has a Fixtures tab. A fixture runs saved templates in order to make a draft the same way every time, and Rebuild makes a fresh one when a shared draft is damaged.",
      "An Auto Run script can get a fresh draft of its own from a fixture before each run. You approve its setup once in the script editor, and any change to it needs your approval again.",
      "Clean up test-made drafts lists the drafts your test runs made, by name prefix and age, and deletes only the ones you tick, after you confirm.",
      "Each environment has a test name prefix, AUTOTEST unless you change it, so drafts the tests make are easy to find and clean up.",
    ],
  },
  {
    version: "2.1.1-beta.6",
    date: "2026-10-06",
    items: [
      "Auto Run's test cases can be searched by id or title, and each case opens to show its script, steps and files, with Script and Run inside.",
      "Auto Run's result filters are larger and easier to read, and Expand all and Collapse all open or close every case at once.",
      "Auto Run's setup now sits beside the list of test cases as a short summary that opens to the full settings, in place of the Setup tab.",
    ],
  },
  {
    version: "2.1.1-beta.5",
    date: "2026-10-06",
    items: [
      "A failed or blocked Auto Run case can be replayed to the step where it stopped, from the run review or Past runs, leaving the browser ready for that step. An assistant can ask for the same replay, and for a script that must not save, the app asks you to allow it first.",
      "Auto Run scripts can name shared state a case changes, such as a published cycle, or needs unchanged. Auto Run then suggests an execution order, shows where the environment must be reset, and pauses a run there until you choose Continue or Stop.",
      "Auto Run keeps its own execution order for each PBI. Change it from Execution order in the Test cases tab's More menu, or go back to the suggested order.",
      "The app opens faster, with less to load before the first screen.",
    ],
  },
  {
    version: "2.1.1-beta.4",
    date: "2026-10-05",
    items: [
      "Auto Run scripts can check a downloaded file: its name, and for spreadsheets, CSV and text files, its headers, cells or text. A run's downloads show in Past runs, the review and the report, with an Open button.",
    ],
  },
  {
    version: "2.1.1-beta.3",
    date: "2026-10-05",
    items: [
      "Auto Run scripts can reload the page, go back to the case's area, end the session, press keys such as Tab and Escape, and check which element has the focus.",
    ],
  },
  {
    version: "2.1.1-beta.2",
    date: "2026-10-05",
    items: [
      "On Import Test Cases, specs can only be Markdown (.md) files or Azure DevOps wiki links. Anything else is refused with a reason, and Attach offers Markdown files only.",
      "When a test case's own steps have changed, an Auto Run script repair can now follow the new steps.",
    ],
  },
  {
    version: "2.1.1-beta.1",
    date: "2026-10-05",
    items: [
      "In Auto Run's Accounts, the logins the assistant proposes can be searched and ticked all at once, each on one line saying where its password comes from, with a password field only when you want to set one.",
    ],
  },
  {
    version: "2.1.0",
    date: "2026-10-05",
    items: [
      "Settings has a new Enable Advanced Features option that turns on Auto Run and API Templates, and the How To Use guide now covers both.",
      "Add as many databases of your own as you need under AI Bridge, each with its own name and login.",
      "On the AI Bridge tab, the Company database card is now called Database Read Access.",
      "The AI Bridge tab lays its cards out in columns that fit the window, without gaps between them.",
      "AI assistants now list this app's tools as \"tcm\" instead of \"tcm-testcases\". Tools you had already allowed stay allowed.",
      "With a window open, you can still move, minimise and close the app from its title bar.",
      "Signing in no longer leaves the browser on a connection reset or localhost refused to connect page.",
      "On Import Test Cases, each queued case's checkbox lines up with its arrow and title.",
      "On a wide window, Settings puts the cards that used to sit below the bottom of the window beside Updates. They move back when the full changelog is open or the window is narrower.",
      "Small reliability fixes.",
    ],
  },
  {
    version: "2.0.9-beta.14",
    date: "2026-10-05",
    items: [
      "Signing in no longer leaves the browser on a connection reset or localhost refused to connect page.",
      "On Import Test Cases, each queued case's checkbox lines up with its arrow and title.",
    ],
  },
  {
    version: "2.0.9-beta.13",
    date: "2026-10-03",
    items: [
      "Small reliability fixes.",
    ],
  },
  {
    version: "2.0.9-beta.12",
    date: "2026-10-03",
    items: [
      "Small reliability fixes.",
    ],
  },
  {
    version: "2.0.9-beta.11",
    date: "2026-10-03",
    items: [
      "Small reliability fixes.",
    ],
  },
  {
    version: "2.0.9-beta.10",
    date: "2026-10-03",
    items: [
      "The AI Bridge tab lays its cards out in columns that fit the window, without gaps between them.",
    ],
  },
  {
    version: "2.0.9-beta.9",
    date: "2026-10-03",
    items: [
      "Small reliability fixes.",
    ],
  },
  {
    version: "2.0.9-beta.8",
    date: "2026-10-03",
    items: [
      "Small reliability fixes.",
    ],
  },
  {
    version: "2.0.9-beta.7",
    date: "2026-10-02",
    items: [
      "Small reliability fixes.",
    ],
  },
  {
    version: "2.0.9-beta.6",
    date: "2026-10-02",
    items: [
      "On the AI Bridge tab, the Company database card and its switch in the tool list are now called Database Read Access.",
    ],
  },
  {
    version: "2.0.9-beta.5",
    date: "2026-10-02",
    items: [
      "Add as many databases of your own as you need under AI Bridge, each with its own name and login.",
      "AI assistants now list this app's tools as \"tcm\" instead of \"tcm-testcases\". Tools you had already allowed stay allowed.",
      "With a window open, you can still move, minimise and close the app from its title bar.",
    ],
  },
  {
    version: "2.0.9-beta.4",
    date: "2026-10-02",
    items: [
      "Small reliability fixes.",
    ],
  },
  {
    version: "2.0.9-beta.3",
    date: "2026-10-02",
    items: [
      "Small reliability fixes.",
    ],
  },
  {
    version: "2.0.9-beta.2",
    date: "2026-10-01",
    items: [
      "Small reliability fixes.",
    ],
  },
  {
    version: "2.0.9-beta.1",
    date: "2026-10-01",
    items: [
      "Environments: pick the environment you are working in on the AI Bridge tab, and the website and database your AI tools use switch together. The title bar shows which one is active when you have more than one.",
      "Small reliability fixes.",
    ],
  },
  {
    version: "2.0.8",
    date: "2026-10-01",
    items: [
      "Updates are smaller: the app now downloads only what changed since your version, instead of the whole app each time.",
      "The update progress now shows the size actually being downloaded.",
      "What's new and the changelog in Settings now list release versions only, each one including what its beta builds changed.",
      "Small reliability fixes.",
    ],
  },
  {
    version: "2.0.8-beta.4",
    date: "2026-10-01",
    items: [
      "Small improvements behind the scenes.",
    ],
  },
  {
    version: "2.0.8-beta.3",
    date: "2026-10-01",
    items: [
      "Small reliability fixes.",
    ],
  },
  {
    version: "2.0.8-beta.2",
    date: "2026-10-01",
    items: [
      "Updates are smaller: the app now downloads only what changed since your version, instead of the whole app each time.",
    ],
  },
  {
    version: "2.0.8-beta.1",
    date: "2026-09-30",
    items: [
      "The changelog on a release version now lists release versions only: each one includes what its beta builds changed. Beta builds still list every beta.",
    ],
  },
  {
    version: "2.0.7",
    date: "2026-09-30",
    items: [
      "After you update test cases, their rows now read \"no-op - nothing will change\" instead of still showing the changes that were just made.",
      "Pages opened in your browser no longer flash the app's colour scheme before switching to the one you chose.",
      "AI tools can now read the results of a PBI's test runs for any outcome, not only failures, with a count of every outcome in its suite.",
    ],
  },
  {
    version: "2.0.6",
    date: "2026-09-30",
    items: [
      "The app download is much smaller: How To Use is now downloaded the first time you open it from Settings, and kept through updates.",
      "The Collapse all button at the bottom left no longer covers the last row: every screen that has it now leaves room to scroll the last row clear of it.",
      "Small reliability fixes.",
    ],
  },
  {
    version: "2.0.5-beta.6",
    date: "2026-09-30",
    items: [
      "The Collapse all button at the bottom left no longer covers the last row: every screen that has it now leaves room to scroll the last row clear of it.",
    ],
  },
  {
    version: "2.0.5-beta.5",
    date: "2026-09-29",
    items: [
      "More small improvements behind the scenes.",
    ],
  },
  {
    version: "2.0.5-beta.4",
    date: "2026-09-29",
    items: [
      "Small improvements behind the scenes.",
    ],
  },
  {
    version: "2.0.5-beta.3",
    date: "2026-09-29",
    items: [
      "Further small reliability fixes.",
    ],
  },
  {
    version: "2.0.5-beta.2",
    date: "2026-09-29",
    items: [
      "More small reliability fixes.",
    ],
  },
  {
    version: "2.0.5-beta.1",
    date: "2026-09-29",
    items: [
      "Small reliability fixes.",
    ],
  },
  {
    version: "2.0.4",
    date: "2026-09-29",
    items: [
      "Every database statement your AI tools run is now kept in full in its own activity log, and Settings has an Open activity folder button beside Open log folder. The app log you send with a bug report now only notes that a statement ran.",
      "Large uploads: the spec order is now set for every new test case, even when Azure DevOps takes longer to add them all to the suite.",
      "AI tools that send two database statements in one go are now told how to send them together as one set of changes.",
      "How To Use has a new Review page section: every search option and button on the page that opens with View in browser, and its Test map. It also shows how to ask your AI assistant to address the comments you left on the test cases.",
      "The interface tour no longer opens a second time when you skip it straight after signing in for the first time.",
    ],
  },
  {
    version: "2.0.4-beta.3",
    date: "2026-09-29",
    items: [
      "How To Use has a new Review page section: every search option and button on the page that opens with View in browser, and its Test map. It also shows how to ask your AI assistant to address the comments you left on the test cases.",
      "The interface tour no longer opens a second time when you skip it straight after signing in for the first time.",
    ],
  },
  {
    version: "2.0.4-beta.2",
    date: "2026-09-28",
    items: [
      "A beta build now shows a Beta pill beside the window's title, so you always know which build you are on.",
    ],
  },
  {
    version: "2.0.4-beta.1",
    date: "2026-09-28",
    items: [
      "Large uploads: the spec order is now set for every new test case, even when Azure DevOps takes longer to add them all to the suite.",
      "AI tools that send two database statements in one go are now told how to send them together as one set of changes.",
    ],
  },
  {
    version: "2.0.3",
    date: "2026-09-28",
    items: [
      "Stay signed in: the app now opens straight in while your Microsoft sign-in is still valid, instead of asking you to sign in every time. Settings > General shows the signed-in account with Sign out, and a Stay signed in switch to turn this off.",
      "Toasts now fade away on their own after at most 10 seconds, even while you are working in another window. Pointing at one keeps it until you move away.",
      "Group by title keeps each report in its own group, named in full: cases from two reports that start with the same word are no longer lumped together.",
      "Work items: when Azure DevOps needs a field filled in before the state can change, that field is highlighted, including the Start date and Target date. The date picker now opens in full instead of being cut off.",
      "AI tools can make several database changes as one: all of them are saved, or none is. They can try the changes first and see how many rows each would affect before saving.",
      "AI Bridge: a new Run changes without asking switch lets your AI tools change the database without stopping to ask you first. It is set up for Claude Code and Cursor automatically; for other tools the tab tells you what to allow.",
      "The Alerts bell rings with a swinging clapper, and alert text wraps onto a second line instead of being cut off.",
    ],
  },
  {
    version: "2.0.2",
    date: "2026-09-28",
    items: [
      "Board: point at an area in the My work list and click its pin to keep it at the top of the list, above My work. Pins are kept for each project.",
      "Board: with Swimlanes on, turn on Open lanes only to hide the lanes whose cards are all Done.",
      "Board: Collapse all now stays at the bottom left of the window, like on the test case screens, and turns into Expand all once every lane is folded.",
      "AI tools can sign in to the database again. On some computers every database lookup had been failing with Login failed.",
    ],
  },
  {
    version: "2.0.1",
    date: "2026-09-28",
    items: [
      "View in browser: the search box can match case, whole words only, or a regular expression, and highlights what it finds in each case. Put words in quotes to find them together. The Search in list now matches the page's theme.",
      "View in browser: Options has Show on cards, to hide Automation Status, Module or Tags from every case.",
      "Pull request descriptions now show their headings, lists and spacing the way Azure DevOps does.",
      "On the Board, opening or closing a swimlane now unfolds or folds it smoothly.",
      "The Work Manager sidebar icons, and Update Test Cases, now come to life when you point at them, like the other tabs.",
      "Share links now say they come from a colleague.",
    ],
  },
  {
    version: "2.0.0",
    date: "2026-09-27",
    items: [
      "A new look: the app now opens in Light with a violet accent, and dark mode uses Graphite with violet. You can still pick any theme and accent in Settings.",
      "Closing the window now keeps the app running in the notification area (the ^ on the taskbar), so the tools your AI assistant uses stay available. Click its icon to open the window again, or right-click it and choose Quit. You can turn this off in Settings.",
      "Settings has a Start with Windows switch, and with it Start minimized: the app can start when you sign in, either opening its window or waiting quietly in the notification area.",
      "Beta builds: turn on Download beta builds in Settings to get new features sooner. Turn it off again and your beta build stays until the next regular release.",
      "Settings is organised into cards, one setting per row with its control beside it. Report a bug now sits under Help & support, and when you open the full changelog the cards slide aside to make room.",
      "Import File is now called Import Test Cases.",
      "The separate company database server option is gone: AI tools use the app's own database tools. If an AI tool still had that server registered, the app removes it for you.",
      "In the test runner, each step's marks now read Pass and Fail on bigger buttons, and the verdict buttons are outlined in their colour. The result from the previous run is shown with a soft tint instead of a dot.",
      "Sidebar icons come to life when you point at them, the notification bell swings when clicked, and the Settings gear turns as Settings opens and closes.",
      "Switching Group by title on or off is now one smooth motion.",
      "Suite Management is no longer marked In Development.",
      "The How To Use guide has bigger, sharper screenshots you can open full screen, subsections for the busier screens, labels that point at each part of a screen without covering it, and it says Product Backlog Item in full.",
      "Pull request badges keep updating while the app is running in the notification area.",
    ],
  },
  {
    version: "1.25.30",
    date: "2026-09-26",
    items: [
      "New: Settings has a How To Use button. It opens a guide to every screen and button in your browser, with screenshots you can point at, search and short recipes for common tasks. It works offline.",
      "The Company database card on the AI Bridge screen is simpler: pick a database, then use Manage credentials to enter its login and test the connection before you save. Logins are now kept in Windows Credential Manager, and a login you saved before moves there by itself. Backups never include them.",
      "Buttons that act on a screen now sit in one place: scroll past them on Import File, Suite Management, Update Test Cases or Run Tests and they float at the bottom right of the window.",
      "Run in runner now sits at the right end of the filter row on Run Tests, just above the list.",
      "Opening a large group of test cases is smooth from the first row to the last.",
      "Images in work item comments and pull request threads now show, or say Image unavailable when they cannot be loaded.",
      "In the Pull Requests repository picker, the repositories you ticked are listed first.",
      "Info messages are blue, so they no longer look like a success.",
      "The Logs panel in Settings slides in, How it works on the AI Bridge screen is now called AI Tools Breakdown, the share link box takes one row, and an empty Recent JSON Imports box no longer shows.",
    ],
  },
  {
    version: "1.25.29",
    date: "2026-09-25",
    items: [
      "Moving around the app with Tab now shows a focus outline in your theme's colour, without the white-then-black flash some controls had.",
      "The notification bell's panel now opens with a short animation, like the app's other menus.",
      "Test cases in the same file that share a title now save correctly. Quick edits or removals in a row no longer overwrite each other.",
      "Shared Steps are now named as Shared Steps in the case preview and in bug reports raised from a run.",
      "The review page in your browser copes better with a dropped connection, and a comment that fails to save stays in its box so you can try again.",
      "In Work Manager, the state list on a card's details now shows the states for that item's own type, including a parent shown only as a swimlane.",
      "If you're offline when signing in, the message now says the app couldn't reach Microsoft sign-in.",
      "The check before a test run now says Checking while it works.",
    ],
  },
  {
    version: "1.25.28",
    date: "2026-09-25",
    items: [
      "Work Manager has swimlanes: turn on Swimlanes in the board's toolbar to group cards under the item they belong to, such as tasks under their PBI and PBIs under their Feature. Each lane collapses on its own or with Collapse all, and the board remembers which ones you closed.",
      "The notification bell now tells you when someone @mentions you in a work item's discussion or in a comment on a pull request you're on, with a short preview of what they wrote. Click one to open it in the app.",
      "The notification bell now belongs to whoever is signed in. Signing in as a different account no longer shows the previous person's notifications.",
    ],
  },
  {
    version: "1.25.27",
    date: "2026-09-24",
    items: [
      "Notifications: the Open in Azure DevOps button now sits beside the time, instead of at the end of the title.",
      "In dark themes, notifications at the bottom right, the command palette (Ctrl+K) and the date picker no longer have a white outline.",
    ],
  },
  {
    version: "1.25.26",
    date: "2026-09-24",
    items: [
      "Security: the AI Bridge's database tools no longer let a statement carry the database tool's own commands or variables, on any connection.",
      "The AI Bridge's database query tool can now run a stored procedure on the Dev - dev login connection when writes are switched on, and look-up procedures such as sp_help and sp_columns on any connection.",
      "An AI assistant connected through the AI Bridge is now told when its connection comes from a different version of the app, which can hide newer tools, and Settings, Logs records it too.",
    ],
  },
  {
    version: "1.25.25",
    date: "2026-09-24",
    items: [
      "The loading screen now shows in full while the app starts, with the flask, the name and the progress bar, and stays until the app is ready.",
      "If you are already signed in, the sign-in screen no longer flashes past when the app opens.",
    ],
  },
  {
    version: "1.25.24",
    date: "2026-09-24",
    items: [
      "A fresh look for check boxes, text boxes, the date picker, the command palette (Ctrl+K), keyboard shortcut hints and notifications, all drawn in your theme and accent colours.",
      "Run Tests: how cases are grouped is now chosen in the Set execution order window: Don't group, By title, or By area when the run order carries areas. If you had Group by title on, cases are grouped by title again rather than by area, and the note beside the button is gone.",
      "In a work item, pressing Escape in the date picker now closes only the calendar, not the whole panel with your unsaved changes.",
      "The updater has been brought up to date.",
    ],
  },
  {
    version: "1.25.23",
    date: "2026-09-23",
    items: [
      "Security: the Work Manager now sends your Azure DevOps sign-in only to Azure DevOps itself, and only over https. A specially made image link in a work item could previously point it somewhere else.",
      "A dropped connection, such as a VPN drop, no longer freezes an upload or sign-in until you restart the app. Every request now has a time limit, and large attachments such as screen recordings get more time. A sign-in you abandon in the browser now times out instead of leaving the Sign in button stuck.",
      "If an upload batch fails part way, the app now asks Azure DevOps which cases it actually created before calling them failed, so trying again no longer makes duplicates. Cases it cannot confirm are held, and Upload waits until you use Check, or Release when Azure DevOps has more than one case with that title.",
      "Shared Steps are kept. Editing a test case that uses them no longer removes them in Azure DevOps. They show as a locked row you can move or remove, and saving a case keeps the other steps' formatting and ids, so past step results stay attached.",
      "Text you type in a step, such as <cycleId>, now shows in Azure DevOps exactly as you typed it.",
      "Case files: a file saved with a byte order mark (as PowerShell saves it) keeps its specs and comments; a crash while saving can no longer cut a file short; AI transforms and bulk edits change only what they need to, so unfinished cases and your own field names survive; removing one of two cases with the same title removes the right one; and comments save on cases whose id is written as text.",
      "Queue: edits to a file the app is following are never skipped; a case you typed by hand is never mixed up with a file's case of the same title; removing a single row now updates its file; a comment you clear stays cleared; and a comment written in the browser page reaches only its own row.",
      "An open View in Browser page now updates when the queue or the file changes, keeps the sections you opened or closed, and never replaces a comment you are still saving.",
      "Smaller fixes: an upload can no longer be started twice from a reopened screen, deletes and uploads slow down when Azure DevOps asks them to, the delete check uses the PBI's own area, the browser page fits narrow windows, and saved wiki pages no longer pile up on disk.",
    ],
  },
  {
    version: "1.25.22",
    date: "2026-09-23",
    items: [
      "Run Tests has a Set execution order button, one place to choose the order you run in. Start from the suggested run order, the spec order, your own order, or the tester order of an optimized file the Import tab is following, arrange the cases, then choose Use this order to keep it on this machine or Save for everyone to make it the order every tester starts from.",
      "To keep the screen simple, Run Tests no longer has the Order list, the move buttons and drag handles on each case and group, or Reset: all of that is in the Execution order window now. The Suggested run order section in Suite Management has moved there as well; Suite Management's own Azure DevOps order editor is unchanged.",
      "The runner no longer has Run next. Next already moves past a case, and when you rearrange cases in the Execution order window, an open runner follows.",
    ],
  },
  {
    version: "1.25.21",
    date: "2026-09-23",
    items: [
      "Test cases you uploaded before can now get their tester order too. In Suite Management, the Suggested run order section's Start from list offers \"Tester order from\" followed by the file name, for each optimized file the Import tab is following for that PBI. Pick it, adjust the order if you like, and save it as the order every tester starts from. Each case is grouped by its area from the file.",
    ],
  },
  {
    version: "1.25.20",
    date: "2026-09-23",
    items: [
      "Run Tests now has an Order picker: Suggested run order (the order every tester starts from, when the PBI has one), Spec order (the order Azure DevOps shows) and My order. Drag a case, or use Move up and Move down, to put the cases in your own order. That order is kept on this machine only, so it never changes what other testers or Azure DevOps see.",
      "Uploading a file that creates new test cases now puts the PBI's suite in the order the cases were written against the spec, and saves the file's suggested run order on the PBI for everyone. An upload that only updates cases leaves the order alone.",
      "The runner has Run next: pick which of the remaining cases you want to run next, and Next goes straight to it. Run Tests follows the same order.",
      "Suite Management has a new Suggested run order section for a PBI's suite: start from the saved order, the order in Azure DevOps or your own order, arrange the cases, and save it as the order every tester starts from. The existing editor is now labelled Order in Azure DevOps.",
    ],
  },
  {
    version: "1.25.19",
    date: "2026-09-23",
    items: [
      "AI Bridge: the Company database connection is always shown now, since it is what the app's own database tools use. Switching database takes effect on the assistant's next call, with no need to restart its session.",
      "The connection picker has \"Your own database\": choose it and enter the server, database, user and password of a database the app did not ship with. A connection you enter yourself is read only unless its user is a dev login.",
      "The separate company database server is no longer offered by default; the app's own database tools replace it.",
    ],
  },
  {
    version: "1.25.18",
    date: "2026-09-23",
    items: [
      "Fixed: the AI Bridge database tools could not reach the database. The sqlcmd found on most machines refused the options the app passed, so every table lookup and query failed. They now work with that sqlcmd, and a value that may have been cut short at 256 characters is flagged as such.",
      "Table lookups on large databases are much faster (a few seconds instead of timing out). PeoplesHR is searched first and every schema only when nothing matches there, and asking the same thing again within ten minutes answers instantly.",
      "The database password is no longer passed on sqlcmd's command line, where other programs on the machine could read it.",
      "Statements that chain a second command after a query without a semicolon are now refused, like any other second statement.",
    ],
  },
  {
    version: "1.25.17",
    date: "2026-09-23",
    items: [
      "Faster start: the window now appears the moment you launch the app, showing the loading screen, instead of staying invisible until everything had loaded. The app also loads about half as much at startup; each tab loads the first time you open it.",
      "Clicking a notification now opens it inside the app: a work item opens on the Board with its details showing, and a pull request opens on Pull Requests with its row expanded and highlighted. If it belongs to another project, the app switches project first. The small link button beside it still opens Azure DevOps.",
      "Search Suites: a requirement suite's More menu has Use as current PBI, which makes its PBI the one you are working on without leaving the tab.",
      "View in Browser: bookmark the test case where your review stopped, and Go to bookmark takes you back to it, even after a reload. The bookmark stays in that browser only. The page's buttons are now under one Options menu.",
      "View in Browser: the search can be narrowed to one field (title, ID, prerequisites, steps, tags or module).",
      "View in Browser: following a Spec link in a reviewer note now scrolls only the spec pane, so the test cases and the page title stay where they were.",
      "AI Bridge: an assistant can look up tables and run queries on the chosen company database. Reading has its own switch, and creating, updating or deleting has a separate switch that is off by default and only available on the dev login connection. Every statement is checked before it runs, and each one is recorded in Settings → Logs without the password.",
      "The writing guide asks assistants for edge cases a tester can actually run (for example, opening a page without signing in) and to put the names of buttons, pages and fields in quotation marks.",
      "The tour now shows Suite Management and the review-and-upload part of the queue, and asks you to open Settings to pick a theme, then shows you around there.",
      "Fixed: the PBI kept glowing after an upload that mixed new and updated test cases.",
    ],
  },
  {
    version: "1.25.16",
    date: "2026-09-22",
    items: [
      "When Azure DevOps refuses to create a test suite for your access level, the app now takes the same route the Boards \"Add Test\" button does, so the uploaded cases still land in a requirement suite and appear in Run Tests. If that route ever stops working, the cases are still uploaded, the message says how to create the suite by hand, and Settings → Logs has exactly what Azure DevOps answered.",
      "A refused suite is now asked for once per area instead of once per test plan (the permission is per area), so an upload no longer waits through dozens of refusals. The message names the access level it needs first (Basic + Test Plans), then the area permission.",
      "Every refused call (401, 403, 404) now records what Azure DevOps said in Settings → Logs, so a bug report carries the reason and not just the status.",
    ],
  },
  {
    version: "1.25.15",
    date: "2026-09-22",
    items: [
      "Fixed: when Azure DevOps refused a whole upload, every case in it failed with \"http 0\" and no reason. The failure list now shows the sentence Azure DevOps sent, and Settings → Logs has its full answer.",
    ],
  },
  {
    version: "1.25.14",
    date: "2026-09-18",
    items: [
      "Fixed: the AI tools that rewrite a test case file (transform, optimize in place, merge) dropped the file's specs list and its whole-set comment. They now keep everything in the file except the cases they change, a merged file names every document its slices named, and the intake plan tells the assistant to list the specs.",
    ],
  },
  {
    version: "1.25.13",
    date: "2026-09-18",
    items: [
      "View in Browser now shows the specification beside the test cases. A test case file can list its specs - markdown files, or Azure DevOps wiki pages by their link - and the review page opens them in a pane on the right with a tab per document, like an editor. Drag the pane's edge to resize it, hide it with the Spec button, and it keeps your place when the page refreshes. Wiki pages are read with your own sign-in, so you see exactly what you can open in Azure DevOps.",
      "A reviewer note's Spec citation is now a link: click it and the spec pane opens that document at the cited section.",
      "On the Import File tab, each file lists its specs; Attach spec picks markdown files, Add wiki link takes a pasted wiki page link, and either is saved into the file so it travels with it. AI assistants are asked to fill the list from the documents named at intake.",
    ],
  },
  {
    version: "1.25.12",
    date: "2026-09-17",
    items: [
      "Fixed: test cases whose steps contain quotation marks showed as changed the moment they were uploaded, with the quotes doubled up in the comparison, and would have been rewritten on every upload after. Steps read back from Azure DevOps are now decoded the way Azure DevOps stores them.",
    ],
  },
  {
    version: "1.25.11",
    date: "2026-09-17",
    items: [
      "The Test map is now a tree that grows left to right, like a family tree: every test case has its own row beside its area, so nothing overlaps however many cases there are. Curved branches join areas to what they hold; zoom out for the area names, zoom in for the ids and then the full titles. Click an area to fold it, click a case for its steps.",
      "Hover a test case on the map and its whole chain lights up - from the top-level area down to the case - with a pulse running along the branches to it.",
      "The map reaches the review page: after View in Browser, a View as Tree button opens the map for those cases when at least one of them has an area, and the map links back to the review page. The separate Test map buttons in the app are gone.",
      "On the map, new test cases show their title alone instead of NEW, and the steps panel leads its title with a New or Update chip. The panel can be widened by dragging its left edge; double-click the edge to reset.",
      "In the app, reviewer notes are shown in the same tinted box the browser review page uses.",
      "Power Rename is now called Rename.",
      "Fixed: on a machine where the browser engine draws WebGL in software, the sign-in screen no longer pins the processor at 100% - its animated backdrop stays off there.",
    ],
  },
  {
    version: "1.25.10",
    date: "2026-09-17",
    items: [
      "The Test map is now a graph, the way Obsidian draws one: every area and test case is a dot joined to the area it belongs to, and the whole thing settles into place on its own. Zoomed out you see the area names; zoom in and the test case IDs appear, then their titles. Click an area to fold everything under it, click a test case for its steps, drag a dot to move it, drag the background to pan, and Ctrl + wheel to zoom.",
      "AI assistants can now set or move areas in bulk: transform_cases has a set_area operation and an area filter, so a whole area can be renamed without editing the file by hand.",
      "In the browser review page, the Show findings button is now orange to match the findings it controls, and styled like the reviewer notes button next to it.",
    ],
  },
  {
    version: "1.25.9",
    date: "2026-09-17",
    items: [
      "Test map: a new button on the queue and on View Test Cases opens the test cases in your browser as a tree of the areas they cover, with a count on every branch. Click a branch to fold it, click a test case to see its steps, zoom with the buttons or Ctrl and the mouse wheel, and drag to move around.",
      "Test case files can now give each case an area, a path such as \"Manage Events / Create / Validation\", which is what the Test map draws. It stays in the file and is never sent to Azure DevOps. Cases without one are grouped by their titles, the same way Group by title works.",
      "AI assistants writing test cases are now asked to set an area on every case, so files they write map themselves.",
      "An edit to a case's area in a watched file now shows in the change report.",
    ],
  },
  {
    version: "1.25.8",
    date: "2026-09-17",
    items: [
      "After an upload, Copy changes copies a note for testers: each updated test case by its ID with what changed in it, then the new test cases. Paste it into chat or email so a tester can see whether a case they already ran needs running again. Step type repairs are left out.",
    ],
  },
  {
    version: "1.25.7",
    date: "2026-09-16",
    items: [
      "The command palette (Ctrl+K) now lists every tab, and each one shows the Ctrl+number that actually opens it. Some hints were wrong before - Run Tests showed Ctrl+4, which opens View Test Cases.",
    ],
  },
  {
    version: "1.25.6",
    date: "2026-09-16",
    items: [
      "Folding lists open and close with an animation everywhere, including Run Tests, a suite's cases, pull request details, the pipeline history and the Work Manager history. Taller lists take a little longer, so a big group visibly unfolds.",
      "Run Tests: a case's preview slides open beneath its row.",
      "Settings: the changelog shows the latest version, with Show more for the earlier ones. Backup & transfer and Updates now sit under it.",
      "Settings: the app log is coloured like a log file in VS Code - the level in brackets, and numbers, addresses and ids picked out.",
      "Settings: the request rate now starts at Full speed. If you already chose a level, it is kept.",
      "Suite Management: only one set of Apply order, Reset and Apply order from files buttons shows at a time.",
      "Search Suites: the folder guide lines no longer run through an opened suite's test cases, however deep it is.",
      "Unchecking a checkbox no longer flashes the tick white before it goes.",
      "The glow around the PBI before an upload is calmer and follows the corners of the PBI box.",
    ],
  },
  {
    version: "1.25.5",
    date: "2026-09-16",
    items: [
      "Dialogs now open with a gentle scale-up and close the same way in reverse.",
      "Dropdown lists, including Search Suites' More menu, grow from the edge they open from, and the More menu shrinks away when it closes.",
      "Switches settle with a small bounce when flipped, and checkboxes draw their tick in rather than popping it on.",
      "All of these are turned off when Windows is set to reduce motion.",
    ],
  },
  {
    version: "1.25.4",
    date: "2026-09-15",
    items: [
      "Suite Management: once you scroll past a suite's buttons, Apply order, Reset and Apply order from files follow you at the bottom right of the window, and step aside when you scroll back up to them. Apply order and Reset stay greyed out until you change the order.",
    ],
  },
  {
    version: "1.25.3",
    date: "2026-09-15",
    items: [
      "Search Suites: Manage, Run Tests and Report now sit behind one More button on each suite, next to View and Edit cases. Hover over it or click it to see the options. Run is now called Run Tests.",
      "Suite Management: click a test case to select it, Ctrl+click to add or remove one, and Shift+click to select a range, the same as View Test Cases. The checkboxes are gone.",
      "Suite Management: groups can be collapsed. Click a group's header to fold it, or Ctrl+click it to select the whole group. Collapse groups folds them all, and the app remembers which are folded.",
      "Suite Management: the Apply order and Reset bar now stays at the bottom right of the window while you scroll a long suite.",
      "Group by title now understands titles that start with tags such as [Floor Plan][Navigation], and groups them by those tags. A symbol like > or : partway through a sentence no longer pushes a case into Ungrouped.",
      "The review's step changes panel now lists which steps change type, instead of opening empty when step types were the only change.",
      "Clear results now also removes the Uploaded badges and failure highlights from the queue.",
    ],
  },
  {
    version: "1.25.2",
    date: "2026-09-15",
    items: [
      "Test cases stay in the queue after an upload until you remove them. Before, everything that uploaded disappeared from the list while its JSON file was still being watched, leaving a watched file with nothing to upload.",
      "Cases the upload wrote are marked Uploaded, and newly created ones now show their work item number, so uploading the same queue again updates them instead of creating copies. Cases that failed are still ringed in red.",
      "Editing a watched file after an upload now changes the cases already in the queue rather than adding a second copy of each.",
    ],
  },
  {
    version: "1.25.1",
    date: "2026-09-15",
    items: [
      "Steps that have an Expected Result are now saved as validation steps, the way Azure DevOps' own form saves them. Before, every step went out as a plain action step, which meant a run could not mark it Pass or Fail and execution automation could not check it - and an upload would quietly undo a step someone had already fixed in the browser.",
      "Updating a test case whose steps have the old step type now repairs it, even when nothing else changed: only the step type is corrected, so formatting and screenshots in the steps stay exactly as they are. The review lists these as step types changing. To repair a whole set, export it and import it again.",
    ],
  },
  {
    version: "1.25.0",
    date: "2026-09-15",
    items: [
      "Uploads now create test cases in the order shown on screen. The app used to re-sort by tester order behind the scenes, so a file laid out one way could land in the suite another way. Pick For testing in the Order bar if you want run-sheet order.",
      "Suite Management: tick several test cases and drag any of them to move the whole selection together, keeping their order. The Move up and Move down arrows move the selection too.",
      "Suite Management: a new Group by title switch arranges a suite so each title group sits together, with a header per group you can tick or drag as a block. A-Z groups sorts the groups by name.",
      "Suite Management: Apply order from files replaces the single-file button. Pick several files, arrange them by drag or arrows, and each file becomes a block of cases in the order they appear in that file. Files are never changed.",
      "Suite Management: Apply order and Reset now follow you down a long suite in a bar at the bottom right, one per suite with unsaved changes.",
      "Suite Management: a suite's test cases now appear instantly from what was saved last time and refresh in the background, instead of reloading every time you open a suite.",
      "Suite Management: the Copy to suite picker is wider and searchable, and the New test suite button is hidden when Azure DevOps says you may not create suites in that plan.",
      "Suite Lookup is now called Search Suites, and every suite there has a Manage button that opens it in Suite Management.",
      "In the test cases page that opens in your browser, findings can be hidden: an x on each block, and a Hide findings button that remembers your choice.",
    ],
  },
  {
    version: "1.24.1",
    date: "2026-09-14",
    items: [
      "Run Tests: cases that had been reset to Active showed \"None\" as their last outcome and disappeared when you filtered by Never run. They now show as never run and appear under that filter.",
      "AI Bridge: get_test_cases can now read test cases by their own ids, so an assistant no longer needs to know which PBI a case belongs to. Pass a PBI as well to narrow its cases to those ids.",
      "The organisation, project and team member lists now appear straight away when the app opens, from what was saved last time, instead of loading first.",
      "Signing in with a different account on the same computer now also clears the project tags and suite lookups saved for the previous account.",
    ],
  },
  {
    version: "1.24.0",
    date: "2026-09-14",
    items: [
      "New Suite Management tab, marked In Development while it is finished off. It shows each test plan as a table of its suites and the cases inside them, so you can see a whole plan's layout at once instead of opening suites one by one.",
      "Suite Management: drag cases into the order you want and press Apply to save it. You can also apply the tester order from a file you imported, instead of arranging a long suite by hand.",
      "Suite Management: move cases onto a different PBI, and they land in that PBI's suite in the same plan. Create folders inside a suite and copy selected cases into them.",
      "The Test Suites tab is now called Suite Lookup, to sit clearly apart from Suite Management.",
      "In the cases page that opens in your browser, findings now stand out as a warning, with an amber tint and edge, rather than reading like the rest of the case.",
    ],
  },
  {
    version: "1.23.19",
    date: "2026-09-11",
    items: [
      "The run-sheet optimiser no longer strips arithmetic written in brackets. An expected result such as 0.8800 = (4 / 5 x 0.60) + (5 / 5 x 0.40) used to come back as 0.8800 = +, still readable and no longer testable. Brackets holding numbers and operators are kept, and a bracket inside another bracket no longer leaves a stray one behind.",
      "Assistants can write a case's findings with the bulk-edit tool's new set_findings operation, so an existing set can be moved onto the findings field without restating every case.",
    ],
  },
  {
    version: "1.23.18",
    date: "2026-09-11",
    items: [
      "AI findings now live in the test case file. When an assistant finds a problem in a case, its spec or the code while writing, it records it on that case in the .json, and the browser view of the cases shows it in a block under the case. The separate findings card, the bell entries and the two findings tools from 1.23.17 are gone; nothing is kept outside the file.",
      "Uploads run to the end once confirmed. The Stop button is gone: the case being written could never be taken back, so stopping only ever left a half-done set. Cases go to Azure DevOps in batches of 200, and the same glowing bar the test-suite scan uses shows that the upload is being prepared and then sent.",
      "Uploads no longer re-scan the test plans for a PBI whose suite is already known. The resolved suite is shared between Run Tests, uploads and the AI tools, and remembered across restarts. When a suite does have to be created, only the plans for the PBI's area are searched, which on a large project turns a minute into a few seconds.",
      "The Auto Run slash commands are gone while the feature is in development.",
    ],
  },
  {
    version: "1.23.17",
    date: "2026-09-11",
    items: [
      "AI Findings. When an assistant finds a problem while reading a test case, a spec or the code, it records a finding instead of writing it into the case. Findings appear in a card on the AI Bridge tab, in their own section of the browser report, and on the notification bell. Resolve or dismiss them on the AI Bridge tab. They stay in this app and never go to Azure DevOps.",
      "The comment on a test case is yours. Assistants have no tool that writes it any more, the writing guide says so, and the validator points out a draft that carries one on a new case. Reviewer notes are for where a case came from; a problem reported in one is pointed at the findings instead.",
      "Bulk edits by an assistant now reach every operation the app supports. The tool's description used to list fewer than the app accepted.",
      "Fewer slash commands. /tcm:write is now /tcm:begin-test-case-writing and /tcm:wiki is now /tcm:get-wiki-info. The commands for the guide, examples, suites, tags, PBI search, coverage, validate, transform and Auto Run are gone: the assistant calls those tools on its own when they are needed. Old command files are cleaned up the next time a tool is registered.",
    ],
  },
  {
    version: "1.23.16",
    date: "2026-09-11",
    items: [
      "AI assistants can read test suites. Two new tools under one Test Suites switch on the AI Bridge tab: one finds a suite by plan name, suite name or PBI id, the other reads the cases in it in the suite's own order, with an option to include every suite beneath a folder. Reading only, the same view as the Test Suites tab. Comes with /tcm:suites and /tcm:suite-cases commands.",
    ],
  },
  {
    version: "1.23.15",
    date: "2026-09-11",
    items: [
      "Uploading works again. In 1.23.13 and 1.23.14 the batch upload was refused by Azure DevOps: every update failed with 404, and of every 25 new cases only the first was created. Both are fixed. If you uploaded new cases on those versions, the first case of each batch of 25 was created each time you tried, so check the PBI for duplicate titles.",
      "When Azure DevOps refuses a case, the app log now records the server's full answer, not only the status code.",
      "Fixed the white window after Remove all. Removing every queued case while rows were selected left the screen blank until a reload.",
    ],
  },
  {
    version: "1.23.14",
    date: "2026-09-11",
    items: [
      "Settings: Open log folder works again. It was refused every time and only showed an error toast.",
      "Settings: Report a bug sits beside the Changelog, one click from the gear, instead of behind the Logs panel.",
      "Settings: the log panel shows every line, requests included. The Every request switch is gone.",
      "AI Bridge: whether the bridge is running is a green or red badge beside the tab title, with the port on hover, in place of the Status card. The tool names in the list use the app's normal type.",
      "AI assistants writing test cases follow a plain writing style: short active sentences, exact values, no em dashes, no filler words. The style applies to the test cases only, not to what the assistant says to you.",
    ],
  },
  {
    version: "1.23.13",
    date: "2026-09-10",
    items: [
      "Uploading is now fast. Test cases go to Azure DevOps in batches of 25 - one call per batch, carried out on the server in order - and each new case is linked to its PBI in the same step rather than a second one. Two hundred cases used to take a couple of minutes; expect seconds. A case that Azure DevOps rejects is reported on its own, in Azure DevOps' words, and stays in the queue to retry; nothing is created twice.",
      "Stop still works during a batch upload: it finishes the batch in flight, then stops. The progress bar moves a batch at a time.",
    ],
  },
  {
    version: "1.23.12",
    date: "2026-09-10",
    items: [
      "If a test suite cannot be created for the PBI you are uploading to, the app now says so - which plan refused, and that the cases are linked to the PBI but will not appear in Run Tests until a suite exists. Before this it was a line in the log only: an upload of 197 cases landed with no suite and nothing on screen. It also picks a better plan for the area - the newest one on the sprint rather than the oldest - and tries the next plan when one refuses.",
      "If something goes wrong drawing the screen, the app shows what happened and a Reload button instead of going white, and writes the details to the app log (Settings - Logs) so a bug report carries them.",
      "Uploads are faster: the fixed half-second pause between test cases is gone. The gap is now only what your request-rate setting asks for, and the app still slows down whenever Azure DevOps asks it to.",
      "Test cases are uploaded in tester order when every case in the queue carries one, so the suite - and the runner walking it - read like the run sheet, whatever order the queue shows.",
      "Comments sync both ways between a file and View Test Cases. A case imported for update that has no comment now takes the note kept for its id, on the queue card and in the file it came from. The file's own comment still wins where it has one, and a note typed in View is never overwritten by an import.",
      "Work item comments can be edited, the way Azure DevOps allows: Edit appears on your own comments, opens the same markdown editor the description uses, and Update saves it. Comments render as rich text and say when they were edited, and new comments support markdown too.",
      "A notification bell beside the Work Manager pill collects what happened while you were not looking - work items assigned to you, your PRs that gained merge conflicts or comments to resolve, and PRs waiting for your review. Opening it marks everything read; X dismisses one; Clear all empties it; each item opens in Azure DevOps. The count that used to sit on the Work Manager pill lives on the bell now.",
      "In the PR panel, a work item chip wraps its title instead of cutting it off after a few words.",
      "In the runner, the \"Pasted screenshot\" notice gets out of the way as soon as your pointer reaches it, so it no longer blocks the outcome buttons.",
    ],
  },
  {
    version: "1.23.11",
    date: "2026-09-10",
    items: [
      "A queued update now shows what it will change before you open Review. The \"Click to view N fields changing\" link on an update's row - and the \"nothing will change\" badge on one that would do nothing - used to appear only once Review was open. They now show as soon as the update is in the queue, so you can see what an edit will do while you are still editing, and Review opens without the wait it used to have.",
    ],
  },
  {
    version: "1.23.10",
    date: "2026-09-09",
    items: [
      "Uploading takes one click fewer. The middle button said \"Confirm & create\" and then created nothing - it armed the check-the-PBI step. That step now arrives with the review itself, so it is Review, then the one button that really does write.",
      "Duplicate titles are found when the review opens instead of after you have already confirmed. If a case shares a title with one already on the PBI you are told there and then, and the upload is held until you have looked at it and either removed the case or chosen to create the duplicate anyway. The per-row hints were worked out from a list that could be minutes out of date; they are now checked against Azure DevOps as the review opens.",
      "The upload still refuses to start if a clashing title appears in the meantime - somebody else creating the same case while you read does not slip through.",
      "The review scrolls its buttons into view smoothly rather than jumping there. If your system is set to reduce motion, it moves instantly as before.",
      "AI Bridge: the tool that searches by title is now called Find a PBI. It only ever matched Product Backlog Items, never bugs or tasks, so calling it a work item promised more than it did.",
    ],
  },
  {
    version: "1.23.9",
    date: "2026-09-09",
    items: [
      "AI Bridge: the tool list now shows only the tools you can actually switch. The five that cannot be turned off were rows with no switch on them, which invited you to look for a control that was never there. They still work exactly as before.",
      "AI Bridge: searching the wiki and reading a page from it are now one switch. Reading a page only works on one the search found, so a set-up with one on and the other off could never do anything useful. They turn on and off together.",
    ],
  },
  {
    version: "1.23.8",
    date: "2026-09-09",
    items: [
      "For assistants: optimize_cases takes trim_expected: false, which keeps the navigation, ordering and dedupe work and leaves every expected result exactly as written. On a set whose value is in what each result asserts - arithmetic, formulas, quoted messages - the trimming was the only part that did anything, and the only way to avoid it was to skip the tool and lose the rest with it.",
      "For assistants: when a run rewrites expected results and the reordering saves no environment switches at all, the report now says so as its first line, naming the trade and the flag. A count of rewrites on its own read as tidy-up.",
      "For assistants: an expected result is no longer shortened to something the case title does not mention. Cutting a trailing sentence sometimes took the subject with it and left \"They differ.\", which reads like a passing test and checks nothing.",
      "For assistants: check_spec_coverage credits a sub-heading that a citation names after its parent section, instead of counting it as a gap. Citing precisely used to make the coverage report look worse, which was exactly backwards.",
    ],
  },
  {
    version: "1.23.7",
    date: "2026-09-09",
    items: [
      "Updates now come only from the company repository (hsenidBiz/phr-tcm); the old personal feed was mirrored through 1.23.6 so every install had crossed over. Nothing to do on your side.",
      "Importing a file you had picked before, with new content, now replaces the copy the app follows instead of writing it to a numbered file beside it. The obvious name used to keep the OLDEST content - on a set carrying work item ids, importing it would have silently undone corrections in Azure DevOps. The previous copy is kept under .test-cases/.history.",
      "AI Bridge: begin_test_case_writing, get_writing_guide, get_test_cases, check_spec_coverage and transform_cases are always on - they no longer have switches. The two Auto Run script tools are no longer offered to assistants; the Auto Run screen itself is unchanged.",
      "Settings has a switch to hide the company database section on the AI Bridge tab.",
      "The runner's header now shows the number of the test case on screen instead of the PBI.",
      "Switching to or away from a queue of a hundred cases no longer stalls the window. Each queued row is rendered once and left alone until something about it changes; before, every row was rebuilt on each of the several renders a tab switch triggers.",
      "Pressing Review, and then Confirm, brings the next button to you. Both steps grow the row of controls under a long queue, which used to push the button you needed next below the fold and leave you scrolling for it - the final Yes especially, since its warning is meant to be read and so never had a floating copy.",
      "While an upload runs, the button that started it becomes Stop, and the separate Cancel beside the progress bar is gone. It holds still for a moment first, so a habitual second click on Confirm does not stop the upload it just started. Stopping still finishes the current case and keeps everything unreached in the queue, so pressing submit again carries on from there.",
      "Network problems are reported as what to try - check your connection, restart the app, look in Settings > Logs - instead of the address that failed. The address is in the log, where it always was.",
      "For assistants: optimize_cases no longer trims away a second sentence that carries the assertion; transform_cases gains normalise_citations, replace_in_preconditions and set_comment, and its replace reports now count occurrences; the citation advisories say where a misplaced quote should go; merge_case_files names the slice files it superseded.",
    ],
  },
  {
    version: "1.23.6",
    date: "2026-09-09",
    items: [
      "Default tags moved to Manual Entry, where you actually use them. A Default tags button sits beside the tags box and holds the set for the project you are in, instead of the setting living two screens away where you had to already know it existed.",
      "Those tags now hold. They appear on every new case and cannot be taken off the form, so a case can no longer go up quietly missing the tag the project expects. You can still add as many tags as you like to any single case, and they clear when the case joins the queue while the defaults stay.",
      "The trade is worth knowing: dropping a default for one case means changing the set in the dialog. That dialog is the only place the set changes, which is what makes the rest of it dependable.",
    ],
  },
  {
    version: "1.23.5",
    date: "2026-09-09",
    items: [
      "The wiki tools now take what you actually have. Paste a wiki page's address straight from your browser and it opens; hand back a search result's path exactly as it came out and that works too. Both used to be refused, and the only way through was to rewrite the path by hand, spaces and hyphens and all.",
      "A page whose title really does contain a hyphen still opens as itself. The app tries what you gave it first and only reads it a second way if no such page exists, so it can never quietly hand you a different page.",
    ],
  },
  {
    version: "1.23.4",
    date: "2026-09-09",
    items: [
      "Updates now come from the company's own release page rather than a personal one. There is nothing for you to do: this version already knows the new address, and the old one keeps serving updates until everyone has moved across, so no machine gets left behind on an old version without knowing it.",
    ],
  },
  {
    version: "1.23.3",
    date: "2026-09-09",
    items: [
      "Pull requests: a long description no longer stops mid-sentence. Azure DevOps only hands over the opening few hundred characters when it lists pull requests, so a long one was cut off mid-word with nothing to say so. The end of a clipped description now fades, a View more button sits under it, and the whole body opens in a window.",
      "Pull requests: on a wide window, the related work items now sit in their own panel on the right, the way Azure DevOps arranges them, instead of queueing up underneath everything else. On a narrow window they stack below as before.",
      "Fixed: deleting test cases said they had been \"moved to the recycle bin\", moments after the same dialog warned that deletion cannot be undone. There is no recycle bin and the warning was the true half. The message now says the cases were permanently deleted.",
    ],
  },
  {
    version: "1.23.2",
    date: "2026-09-07",
    items: [
      "Updates come from the same public place they always did. The app no longer looks in the company's Azure DevOps for them first, and the notice about repository access and the Settings switch that went with it are both gone.",
      "Fixed: if the list of available versions came back empty, the app said \"You are on the latest version.\" It had not actually checked, and now says so instead of guessing.",
    ],
  },
  {
    version: "1.23.1",
    date: "2026-09-05",
    items: [
      "Fixed: after uploading a file that both updated existing cases and added new ones, every case in the queue came back highlighted and the queue refilled itself with the cases you had just uploaded. The app writes the new work item ids back into your file, and it was mistaking that write for someone editing the file behind it.",
      "That one was more than untidy: it put cases that had just been created back into the queue, where uploading again would have made a second copy of each in Azure DevOps.",
    ],
  },
  {
    version: "1.23.0",
    date: "2026-09-05",
    items: [
      "The app now looks for updates in the company's Azure DevOps first, using the sign-in you already have, and falls back to the public releases repository if it cannot reach it. Nothing to set up: sign in and it checks.",
      "If you do not have access to the PHR-TCM repository yet, the app tells you so and asks you to raise a Redmine ticket for read access - and keeps updating you from the old place in the meantime, so you are never left behind while that is sorted out.",
      "Settings has a new switch, Only check Azure DevOps for updates. It is for checking that the new path works on its own, and normally stays off.",
      "The report after an upload is now a panel rather than a block of coloured text: it opens with what happened - \"9 test cases uploaded - 3 created, 6 updated\" - and lists each case with its number and title. A case that was written but hit trouble afterwards is counted as uploaded, with its note beside it, because it does exist in Azure DevOps.",
      "A test case that failed to upload now keeps a red outline in the queue. Everything that worked is cleared out, so without it a failed case looked exactly like one you had not uploaded yet.",
      "Recently used items in the PBI search now show their whole name instead of cutting it off - on projects where the names differ only near the end, three entries could look identical.",
    ],
  },
  {
    version: "1.22.1",
    date: "2026-09-03",
    items: [
      "The interface tour now asks you to open each tab yourself instead of switching for you. It stops at each crossing, tells you what to open, and carries on once you have - so you finish the tour knowing where things are rather than having watched them go past. Only the tab it is asking for responds, so the tour cannot be skipped ahead of, and everything else stays locked exactly as before.",
      "Fixed: with the tour waiting for you to open a tab, clicking that tab did nothing. The tour's overlay was still catching every click, so the one thing it asked you to do was the one thing you could not do.",
      "The tour now scrolls each area it is explaining into view, keeps its highlight on that area as you scroll, and re-measures when a screen finishes loading - the highlight on Update Test Cases used to be drawn around an empty list and stay that way.",
      "The sidebar stays open for the length of the tour, so the tab you are asked to click is readable. Your own collapsed or expanded setting is untouched and comes straight back afterwards.",
      "The tour's wording follows the screens it points at: expected result, PBI, tools, and the import step now says what the file actually is - a .json your AI assistant generated.",
    ],
  },
  {
    version: "1.22.0",
    date: "2026-09-03",
    items: [
      "The interface tour now walks the app for you. Instead of pointing at each icon in turn, it moves through the tabs with example data already in place - writing a case, importing a file, updating, running, the test-suite browser, the fuller AI Bridge tab a new user never normally sees, and the Work Manager board - explaining one or two things per screen. The app stays locked while it runs, and Skip tour puts everything back exactly as you left it: the same tab, organisation, project and backlog item, with none of the example data saved anywhere.",
      "The queue's main button now follows you down a long list. Importing a hundred cases used to put Review and Confirm below a screenful of queue, so sending them meant scrolling all the way to the bottom first. A copy of the same button now sits at the bottom of the window while the real one is out of sight, and fades away as soon as you reach it. It stays out of the way of the confirmation step, which is still there to be read.",
      "Changes from a watched file now stay until you close them. When an assistant saved twice in a row, the second save replaced the first in the change panel and the earlier edits could only be seen again at the review stage. Each watched file now keeps its own list of everything it has done since you last closed it, and the X on the panel is the only thing that clears it.",
      "When Azure DevOps asks the app to slow down, you now hear about it. The app has always listened and paced itself, but it only said so in its log, so a rate limit looked like nothing at all - or like your browser being mysteriously slow, since Azure DevOps counts requests per person rather than per program. A short notice now says it is happening and points at the request-rate setting, which is worth turning down while you are working in Azure DevOps yourself.",
    ],
  },
  {
    version: "1.21.2",
    date: "2026-09-02",
    items: [
      "Picking a different Default connection now updates the AI tools that already use the database server, instead of only changing the form. Before this, the tool's config file kept the old connection string until you remembered to press Register again - so the app and the file could quietly disagree about which environment you were querying. The app also reminds you that a coding session already running may need to be restarted before it picks the new connection up.",
    ],
  },
  {
    version: "1.21.1",
    date: "2026-09-02",
    items: [
      "Fixed: a test-case file written by an assistant while the Import File tab was already open did not import itself. The \"Watching …\" notice appeared, but the open tab kept its own list of watched files and only re-read it when opened - so the new file was never watched. The tab now hears the assistant's announced path directly and starts watching at once.",
      "Auto Run is no longer shown in released builds - it is still in development and stays available in the development build only. The number shortcuts close up accordingly (Ctrl+6 is Test Suites, Ctrl+7 is AI Bridge).",
    ],
  },
  {
    version: "1.21.0",
    date: "2026-09-02",
    items: [
      "The AI side of the app now works per repository. Pick a working repository on the AI Bridge tab (the tab asks for one before showing anything else); everything else in the app works as before without one.",
      "Test-case files live in the repository's .test-cases folder: a file picked in Import File is copied there and imported from the copy, and a writing job started through an assistant creates the folder, names the file inside it, and refuses to write anywhere else - the app watches it there.",
      "The /tcm:* skills and the MCP registrations for Claude Code, Cursor and VS Code go into the repository (.claude/commands/tcm, .mcp.json, .cursor/mcp.json, .vscode/mcp.json) instead of your user profile; the app removes its own old global copies when you register a repository. Claude Desktop and Windsurf have no per-repository config and stay global, and say so. The database server's connection string goes into that tool's project config file (.mcp.json, .cursor/mcp.json or .vscode/mcp.json), which the app keeps out of git status for that checkout - and it warns you instead when the file is already tracked by git, or the folder is not a git checkout at all, since in those cases the password would otherwise travel with the repository.",
      "Changing the working repository re-checks what is registered there, so Register is offered again wherever it is needed.",
      "For a machine that doesn't work from a repository, Settings gains \"Allow registering AI tools machine-wide\". With it on, the AI Bridge tab offers \"Register in: This repository / Machine-wide\", and Machine-wide registers the tools the way the app did before - for the whole machine, no repository needed. Writing test cases still needs a repository.",
      "Several working repositories can be saved and switched between: the AI Bridge tab lists them, a dot marks the current one (where files go and what the tools register into), and each has its own AI-tools switch - turn the current one off to pause the tooling without forgetting the folder, or remove it from the list.",
    ],
  },
  {
    version: "1.20.13",
    date: "2026-08-26",
    items: [
      "AI assistants can read a PBI's run failures in a large organization again. Finding the PBI's test suite means scanning every test plan in the project - about a minute here - and the assistant's side gave up at 30 seconds, then blamed the connection: \"Could not reach Test Case Manager\" about an app that was working fine. The app now remembers each PBI's suite once found (so repeat questions answer in seconds), and the assistant waits long enough for a first-time scan to finish.",
      "A work item description that is mostly a table no longer turns to mush in the drawer. Descriptions written as markdown whose only formatting is a pipe table lost their line breaks on the way into the editor - one run-on paragraph of | characters in both Write and Preview, even though Azure DevOps showed the table fine. The table now survives the trip and renders as a table.",
    ],
  },
  {
    version: "1.20.12",
    date: "2026-08-26",
    items: [
      "Static test suites are now runnable: every suite in the Test Suites tab has a Run chip, not just the PBI-backed ones. A sprint's hand-curated story suite opens straight into the runner, walking its cases in suite order. Bugs filed from such a run link the test case (there's no PBI to link).",
      "A test case that sits in a suite without being linked to the PBI no longer silently vanishes from the runner. It showed in the Run Tests list (the suite has it) but the runner fetched cases through the PBI's Tested By links - so \"Run 3\" would quietly walk 2. Cases the link-fetch misses are now fetched by id and run in their proper place.",
    ],
  },
  {
    version: "1.20.11",
    date: "2026-08-26",
    items: [
      "Refreshing Run Tests is fast now: the refresh button refetches the outcomes instead of re-detecting the test suite from scratch, which re-scanned every test plan in the project. Shift-click it if you really do want the suite found again - and if the suite was deleted in Azure DevOps, the tab notices and re-finds it on its own.",
      "The runner opens only for the cases you select. The \"Open runner window\" button - which started a session over every case on the PBI, one mis-click from a 50-case run - is gone; click rows and use the \"Run N in runner\" pill. To make big selections painless, ungrouped mode gains a Select all button and Ctrl+A selects every visible case from anywhere on the tab.",
      "The \"This sprint\" filter on the Work Manager now shows only when an area is selected. \"My work\" is already your personal slice - filtering it by iteration mostly hid items you were looking for, especially when the checkbox was left on from an earlier area visit.",
    ],
  },
  {
    version: "1.20.10",
    date: "2026-08-25",
    items: [
      "When Azure DevOps asks the app to slow down, it now listens. ADO starts delaying requests BEFORE it ever refuses one - and says so in a header on perfectly successful responses - but the app only read that header once a request had already been rejected, so it kept hammering through the entire warning phase. It now backs off the moment it is asked, which should mean noticeably fewer rate-limit banners during big imports.",
      "Removing a tag, following a wiki search hit, and reading a PBI's test cases are all more reliable: several requests were built in ways Azure DevOps' own documentation and Microsoft's reference server disagree with. Org and project names containing spaces or symbols are now encoded properly everywhere, wiki search results open the right page, and a test case linked in the opposite direction can no longer masquerade as a PBI's test case.",
      "Long lists of test plans and points can no longer hang the app: paging is bounded, and a server that repeats itself stops the loop instead of spinning forever behind a \"Loading\" label.",
      "For AI assistants: a mistyped tool name now says so and points at the tool list, instead of claiming Test Case Manager could not be reached - which sent assistants off to debug a perfectly healthy connection.",
    ],
  },
  {
    version: "1.20.9",
    date: "2026-08-24",
    items: [
      "The runner walks test cases in the same order the Run Tests list shows them. The list and the runner read two different things in Azure DevOps (the suite's test points and the PBI's Tested By links), which don't agree on order - so a selective run could open on a different case than the one at the top of your selection. The list's order now travels with the handoff, for full runs and selected runs alike.",
      "The floating \"Run N in runner\" pill breathes: its button sat nearly flush with the pill's edge.",
    ],
  },
  {
    version: "1.20.8",
    date: "2026-08-24",
    items: [
      "An update that couldn't finish now says so. Before, if the installer couldn't swap the app's files - because a browser window opened from the app, or another program, was still using them - the app quietly restarted on the old version and the update banner just reappeared, as if clicking it had done nothing. The app now remembers what it was trying to become, notices on the next launch that it didn't get there, and the banner explains: files were in use, close your browser windows and try again, or restart Windows.",
      "The board's Hide chip sits its label properly: the text was measurably off-centre and the bottom padding thinner than the top. Now padded evenly with the same ink correction the app's other chips use - same chip size.",
      "Pull Requests now tracks as many repositories as you want: the repository picker became a checkbox list, and every ticked repo gets its own titled section with its own Load more. Your previous single-repo choice carries over.",
      "The same picker starts on \"Your Pull Requests\" - by default the panel shows what's waiting on you and what you've authored. Tick repositories to follow them alongside, or untick Your Pull Requests to read a repo's complete list (your own PRs then stay in place there instead of being folded away).",
    ],
  },
  {
    version: "1.20.7",
    date: "2026-08-22",
    items: [
      "Removing a tag now actually removes it - from Import File updates and the editor alike. Azure DevOps quietly merges plain tag writes, so the app now sends the operation that can truly take a tag away.",
      "The runner shows each case's previous verdict as a pulsing dot on the matching button instead of pre-selecting it - so re-passing an already-passed case is one ordinary click, recorded like any other.",
      "The runner's header counts your position (1 of 53) instead of a marked tally that could overshoot; the marked count lives in its tooltip and on the Finish button. And when you snip on a single screen, the runner minimizes out of the way and comes back when the capture lands.",
      "Execution history now carries everything Azure DevOps shows - who ran it, when, which run - plus the screenshots uploaded with each earlier result, as zoomable thumbnails.",
      "Small pills and badges sit dead-centre again: the text-centering nudge overshot by a pixel everywhere. Collapse all now parks bottom-left on every screen, filled with the page background and edged in your accent colour.",
      "Comment modals wrap long titles instead of cutting them off, the evidence card stops saying 'optional' twice, and sign-in from a plain browser tab explains itself instead of throwing an error.",
    ],
  },
  {
    version: "1.20.6",
    date: "2026-08-21",
    items: [
      "Fixed: \"Restart to update\" could restart you straight back into the old version. The installer has to rename the app's folder to swap in the new build, and anything the app had opened - the browser behind \"View in Browser\", Auto Run's Edge window - was started from inside that folder and kept it pinned, so the swap failed and the old version came back. The app now steps out of its install folder the moment it starts, so nothing it launches can hold the update hostage. If you are reading this, the update that brought you here worked; if an earlier one didn't, close your browser windows and try once more.",
    ],
  },
  {
    version: "1.20.5",
    date: "2026-08-19",
    items: [
      "Backup & transfer, in Settings: export your settings and local data - theme, default tags, drafts, cached lists, Auto Run scripts - to a single file, and import it on another machine. Your Microsoft sign-in is never included; you simply sign in again there.",
      "Import is careful by design: it asks before replacing this machine's state, refuses files that aren't Test Case Manager backups, and reloads the app so everything picks up the imported settings.",
    ],
  },
  {
    version: "1.20.4",
    date: "2026-08-19",
    items: [
      "check_spec_coverage honours an elided quote: quote the fragments you need with an ellipsis (`...`) between them, and each fragment is verified verbatim, in order - a rewritten or reordered quote still fails.",
      "A plan's sections scope understands ranges (\"3.1-3.6\", \"3.1 to 3.6\"), letter-suffixed headings (\"3.4a\") are parsed and citable, and a named sub-heading now inherits its parent section's in/out-of-scope verdict instead of drowning the exclusions list.",
      "The optimizer recognises \"As the manager, open the Review step\" as a case that already walks in - no more redundant preamble bolted on top - while \"Open the payment detail\" mid-flow steps still get their walk-in.",
      "get_tags without a query is capped at 300 tags (the note says how to search the rest), and merge_case_files' duplicate-title warning shows the title exactly as its author wrote it.",
    ],
  },
  {
    version: "1.20.3",
    date: "2026-08-19",
    items: [
      "The AI run-sheet optimizer can finally be pointed at a file: optimize_cases takes `path` and `in_place` like the other tools, so a 227-case finished draft no longer has to travel a quarter of a million tokens through the conversation - or skip its ordering entirely, which is what both large sets had been doing.",
      "The optimizer keeps a full stop that legitimately follows a closing quote - the fix for the stray-stop defect had started deleting the real one from 'It reads \"X\".', the commonest expected-result shape there is.",
      "AI coverage checking resolves a citation that stops short of a heading's trailing parenthetical, tells you the closest heading when a citation is nearly right instead of leaving you to probe for it, and honours both halves of a two-document citation joined with ';' - the second half used to vanish without a trace.",
      "A section with test cases against it can no longer also be reported as excluded by the plan - the evidence wins - and scope notes written as slash-lists (\"Audience: Employees / Managers / Reviewers\") now exclude every item named, not just the first.",
      "New coverage finding cited_without_quote: a Spec: line with no quote and no exemption now shows up in the coverage report itself, instead of surfacing one tool later.",
      "The AI writing guide asks for preconditions to be reused word-for-word wherever the setup genuinely is the same - bespoke rewordings of the same setup leave the run-sheet ordering nothing to group.",
    ],
  },
  {
    version: "1.20.2",
    date: "2026-08-18",
    items: [
      "AI coverage checking works on specs whose filenames contain spaces - \"Step9 - FDP.md\" was being cut down to \"FDP.md\" and reported as missing, which blanked the whole coverage report.",
      "The AI can now bulk-edit reviewer notes (find/replace or overwrite) - the one field its cleanup tools could not reach, right after the coverage checker learned to point at problems in it.",
      "Coverage citations that name a heading plus a locator (\"Implementation section 5 ...\") now count toward that heading, and \"out of scope\" notes with ranges like \"sections 4 to 7\" finally move those sections out of the uncovered list.",
      "The run-sheet optimizer stops adding a stray full stop after a closing quote, and no longer prepends a navigation step to cases that already start with one.",
      "Merging fan-out slice files warns when two slices produced the same title - keeping both and naming the files, since one of them usually needs a rename, not deletion.",
      "Bulk edits can target a single case by its position (where.at_index) - the only way to tell apart two cases whose titles ended up identical.",
      "The AI intake now always asks whether there are reference test cases to model on, and tells the assistant to have you review the plan before anything is written. The writing guide gains a quality-over-quantity rule: similar checks combine into one case instead of splitting per field.",
    ],
  },
  {
    version: "1.20.1",
    date: "2026-08-18",
    items: [
      "Group headers across View, Update, Run Tests and Auto Run are left-aligned: chevron, checkbox and title sit at the same spot on every row instead of wandering with the title's length, and the divider now starts solid at the title and fades out instead of running into the window edge.",
      "Fixed: a hidden board column's OPEN label could sit a pixel high after hovering it (or from the moment it collapsed, depending on the machine). The label is now rendered on the same text path as everything else and rotated whole, so it stays put.",
      "The board toolbar shows one spinner, not two - the first pull-request load now spins the refresh icon instead of bringing its own.",
      "The header checkbox is the one selection indicator: a dash for a partly selected group, a tick for the whole group, collapsed or not. The pulsing dot beside collapsed titles is gone - it repeated what the checkbox already said.",
      "The pull-request count no longer rides the mode-switch pill once you are in Work Manager - on a pill reading \"Test Case Manager\" it looked like TCM had notifications.",
      "Selection bars say the count once: \"Run 3 in runner\" already counts, so the \"3 selected\" text beside it is gone - same for Auto Run's bar.",
      "Fixed: the \"Session expired\" prompt could greet you seconds after you signed in. A background request racing the sign-in screen tripped the expiry flag before you had a session at all; the flag now only arms once you are signed in, and every successful sign-in clears it.",
    ],
  },
  {
    version: "1.20.0",
    date: "2026-08-13",
    items: [
      "Auto Run arrives (marked In-Development): a supervised browser runner that drives Edge or Chrome through a test case's scripted actions step by step while you watch and record the verdict. It lists a PBI's drivable cases, runs a selection in one sitting, keeps a local results view of supervised runs, and scripts can be authored by hand, saved by an AI assistant, or imported for a whole PBI from one file.",
      "Group headers across the case screens now fold on click, with selection moved to a checkbox - and Update Test Cases gains the same Collapse all button View and Run already had.",
      "Manual Entry cleaned up: new cases start with your default tags, one plus button instead of two, and the empty queue box is gone until there is a queue.",
      "The execution report can be scoped to the cases you have selected, controls share one height, and accent borders are applied consistently across the app.",
      "Notification badges for PRs and new assignments - and the app no longer announces your own test cases back to you.",
      "When the Azure DevOps session expires you get one re-sign-in prompt, not a pile of them.",
      "Finding a PBI's suite reuses the cached project tree instead of a fresh plan scan, so Run Tests opens noticeably faster.",
      "Review fixes: an edit in progress can no longer be silently discarded, and Auto Run honours the shared header layout.",
    ],
  },
  {
    version: "1.19.18",
    date: "2026-08-13",
    items: [
      "The AI transform_cases tool got a round of honesty and reach: its reports now count the cases an edit actually changed (a find that matches nothing says so), drafts can be edited straight from their file path and written back in place, and anything the tool ignored - unknown options, misspelled keys, dropped fields - is echoed back instead of vanishing.",
      "transform_cases also learned two asked-for edits: insert new cases at an exact position (by index or next to a titled case) and split one overloaded step into several across every case that has it.",
    ],
  },
  {
    version: "1.19.17",
    date: "2026-08-12",
    items: [
      "Update Test Cases can move cases to a different PBI: select them, Move to PBI, search-pick the destination, and every Tested By link moves in one guarded update - reported per case, reversible by moving them back.",
      "New AI tool check_spec_coverage answers which parts of a specification have no test case yet: it parses the document's own sections, joins them against each case's Spec: citations and quotes, and reports gaps as findings to account for - a partial draft is a normal state, not an error.",
      "The writing intake now sizes the job - lines and in-scope sections, with a single-pass / choose / fan-out recommendation - and the writing guide asks every case to quote its source verbatim, with a fan-out recipe and a merge_case_files tool so large specs can be split across slice-writers and merged back through the real importer.",
    ],
  },
  {
    version: "1.19.16",
    date: "2026-08-11",
    items: [
      "Deleting test cases now works - and says what it is. Azure DevOps offers no recoverable deletion for test artifacts, so Delete goes through the Test Management API and is PERMANENT: the dialog opens with the warning, lists every case, and arms only after an explicit I-understand acknowledgement.",
      "The Delete button appears only when Azure DevOps would actually allow the delete: the permission is checked at sign-in and again against the PBI's own area path, since area permissions are per node and a root-level yes proved refutable in the field.",
      "Collapse all now folds everything in one press - open case details and open title groups together - on View Test Cases and Run Tests.",
    ],
  },
  {
    version: "1.19.15",
    date: "2026-08-11",
    items: [
      "Delete on Edit Test Cases now only appears when Azure DevOps would actually allow it: the permission check asks about the test-artifact rights (Manage test plans / Manage test suites) as well as work-item delete, instead of showing a button the service would refuse.",
      "Steps reorder with a drag handle - drag a step and drop it where it goes, target row highlighted. The handle still moves one place per arrow key, so keyboard reordering is not lost.",
      "The Import tab shows Recent JSON Imports alone until something is imported - the empty queue header and its disabled buttons are gone; the queue appears when there are cases in it.",
      "The sticky Collapse all button sits beside the sidebar instead of on top of its collapse control, sliding with it as it opens and closes. The Collapse groups button is removed, and the sidebar's bottom control is now labelled Close.",
    ],
  },
  {
    version: "1.19.14",
    date: "2026-08-11",
    items: [
      "An empty import queue now shows Recent JSON Imports - reopen a recently imported file with one click. A file that has been deleted says so instead of failing, and disappears from the list once its import is attempted anyway.",
      "Fixed: the \"View in browser\" report on View Test Cases opened another browser tab every time you came back to the app. The background rewrite that keeps an open report current shared its command with the button - and the button's command ends by opening the file. The rewrite now has its own, and the tab you already have learns about changes the way it was designed to: by offering you a refresh.",
    ],
  },
  {
    version: "1.19.13",
    date: "2026-08-10",
    items: [
      "Pull request rows now say how many review comments still need resolving - an amber pill beside Conflicts, gone once the conversation is settled.",
      "View Test Cases and Run Tests gain a sticky Collapse groups button that folds every open title group in one press while Group by Title is on.",
      "optimize_cases no longer cuts an expected result inside quotation marks: quoted message text survives whole, a severed clause can no longer end in broken punctuation, and preconditions are left untouched when nothing was actually removed.",
      "The AI bridge now refuses write attempts with a clear reason - creating, updating or deleting in Azure DevOps must be done through the app itself - instead of a bare not-found that invited retries.",
    ],
  },
  {
    version: "1.19.12",
    date: "2026-08-07",
    items: [
      "The AI Bridge ships knowing the company's database environments: a Default connections dropdown fills the form (Dev read-only, Dev dev-login, QA read-only), and a fresh install starts prefilled with the read-only dev connection - registering still takes an explicit click.",
    ],
  },
  {
    version: "1.19.11",
    date: "2026-08-07",
    items: [
      "Registering the database MCP server can no longer write a dead entry: picking the project folder now resolves to the built .exe inside it, a .dll registers through dotnet, and an unbuilt folder or source file is refused with instructions instead of silently failing later.",
    ],
  },
  {
    version: "1.19.10",
    date: "2026-08-07",
    items: [
      "The database MCP server path may now be a folder: separate File and Folder browse buttons, a typeable path field, and validation that only asks the path to exist.",
    ],
  },
  {
    version: "1.19.9",
    date: "2026-08-07",
    items: [
      "The database MCP server browse accepts any file, not just .exe - extension-less binaries and scripts included.",
    ],
  },
  {
    version: "1.19.8",
    date: "2026-08-07",
    items: [
      "Registering the company database MCP for Claude Code works again - the CLI's variadic -e option was swallowing the server name, so registration failed with 'missing required argument'.",
      "The AI writing check no longer flags a contrast as holding both branches when the two sides only share two subjects (a repeated word was double-counted).",
    ],
  },
  {
    version: "1.19.7",
    date: "2026-08-07",
    items: [
      "Work item details and comments are cached on disk: reopening an item paints instantly and refreshes in the background.",
      "Ctrl+V pastes a clipboard screenshot straight into the runner's evidence card - and into the File-a-bug dialog, where pasted images attach to the bug.",
      "New test cases always land in the PBI's own area and iteration; the override dropdowns are gone.",
      "The import queue gains a sticky Collapse all button once rows are unfolded; the View/Run buttons rename from 'Close all' to 'Collapse all' with a fold icon.",
      "Enter in a case editor's title saves it (only when something changed).",
      "Suite search results start collapsed, and every suite row can open in Azure DevOps or copy its link.",
      "PBI search fires as you type; the drawer's dropdowns grew search earlier, now the picker keeps pace.",
      "App log now records navigation and button clicks, so bug reports show what happened before the problem.",
      "Links inside descriptions and comments open in your own browser instead of carrying the app window away.",
    ],
  },
  {
    // Backfill: published from another machine without an entry.
    version: "1.19.6",
    date: "2026-08-06",
    items: [
      "Runner: clicking a lit verdict clears it, for the whole case and for single steps - and clearing a previously-run case resets the point to Active in ADO (its own 'reset test', nothing deleted).",
      "Run Tests follows the runner live: every Next repaints that row's outcome in the table immediately, no refetch.",
      "Runner footer reorganized: comment, capture tools, and attachments live in one Evidence card, with the verdict row pinned below.",
      "Re-importing a shared or renamed draft can no longer duplicate created cases: shared drafts get a real local file for id write-back, single-card edits write through to the owning file, a fresh duplicate check gates the final Create click, and any case whose new id could not be recorded is called out loudly.",
    ],
  },
  {
    version: "1.19.5",
    date: "2026-08-05",
    items: [
      "Work item drawer: saving from the RCA tab (or any tab) stays on that tab instead of bouncing back to Description - write mode and open editors survive the save too.",
      "Dropdown lists grow to fit their longest option, so iteration paths are readable instead of truncating at the box's width.",
      "The update banner stays one row while downloading: the progress bar takes the version text's place next to the disabled button.",
    ],
  },
  {
    version: "1.19.4",
    date: "2026-08-04",
    items: [
      "Target Date now saves to the field Azure DevOps actually shows (Microsoft.VSTS.Scheduling.TargetDate) - before, the drawer wrote FinishDate, which this process never displays, so the edit vanished.",
      "The New Work Item form survives leaving the screen: a trip to the Board and back keeps everything typed. Creating the item clears its content so it cannot be submitted twice by accident.",
      "Save buttons everywhere disable until something actually changed, with a 'Nothing changed yet' hint - no more no-op saves to ADO or needless JSON churn.",
      "Work items gained a Copy link button beside Open in Azure DevOps - in the drawer header and on the just-created panel.",
      "Assigned to in the work item drawer is now a searchable picker, and the board's assignee filter (and every long checkbox dropdown) gets a search box.",
      "Board PR chips are cached on disk: they paint instantly from the last visit while refreshing in the background, and the very first load shows a small loading note in the toolbar.",
      "Run Tests: an expanded case with earlier results gains an Execution history button - each prior run with its outcome, date, run number, and the comment recorded with it.",
      "Work item History shows avatars again - they now load through the app's signed-in session instead of a bare image request ADO refuses.",
      "Reporting a bug has separate Title and Description boxes; a blank title still derives from the description's first line.",
      "With no internet connection the app says so in a banner, pauses reads, and blocks writes with a hint instead of letting them fail - the runner catches up the moment the connection returns.",
    ],
  },
  {
    // Backfill: published from another machine without an entry.
    version: "1.19.3",
    date: "2026-08-04",
    items: [
      "Runner: Esc-ing the Windows snip overlay no longer leaves the runner stuck 'Waiting for snip' - the button stays live as Cancel snip.",
      "Runner: snipped and attached images show as thumbnails that open in the fullscreen viewer, instead of filename-only chips.",
    ],
  },
  {
    version: "1.19.2",
    date: "2026-08-03",
    items: [
      "After uploading, the .json file the cases came from is updated in place: created cases get their new work item IDs and every case holds exactly what was uploaded - so importing the same file again changes nothing instead of creating duplicates. Comments in the file are untouched.",
      "Comments now agree across the app: a comment on an uploaded case appears in View Test Cases under its work item, and importing a file whose cases already carry IDs fills in any comments View did not have. A note typed in View is never overwritten.",
    ],
  },
  {
    version: "1.19.1",
    date: "2026-08-03",
    items: [
      "The runner records each verdict in Azure DevOps the moment you click Next, like ADO's own runner - a session you close half way keeps everything already recorded, with the run left In Progress. Finish still completes the run; a record that fails retries on the next Next and again at Finish.",
      "Every dropdown is now the app's own themed menu instead of the operating system's - same look as the searchable pickers, with a check on the chosen row and full keyboard support.",
    ],
  },
  {
    version: "1.19.0",
    date: "2026-08-03",
    items: [
      "The browser view no longer opens a new tab every time a comment is saved or the queue changes - and it now updates ITSELF in place when the cases change: no refresh, scroll and search kept, never while you are typing a comment.",
      "The browser view badges each draft case NEW or UPDATE (beside the work item id it will write over), so a reviewer can see what importing will do.",
      "Uploading test cases keeps its progress bar when you visit another tab - come back and it is exactly where the upload is. Finishing while you are away still removes the created cases from the queue.",
      "The queue has multi-select: tick cases (shift+click for a range) for bulk edit, Power Rename over just the selection, or bulk remove - every change is also written back into the .json file the cases came from.",
      "Import files can carry BOTH sort orders - one that follows the spec for reviewing, one grouped by setup for testing - and the queue can flip between them. The AI tools stamp both automatically.",
      "The runner offers Paused, like Azure DevOps's own runner, and every case opens with its last outcome pre-selected there too.",
      "View Test Cases and Run Tests can hold several cases open at once, with a sticky Close all bottom-left - and collapsing a group keeps the cases you are reading on screen.",
      "The split-this-case suggestion in validate_cases fires far less often (measured at 15 false warnings on a clean 63-case set; the three failure shapes are now excluded) and moved to a separate 'advisories' channel so real warnings keep their authority.",
      "The company database's connection string is built from fields - host, database, user, password - instead of typed as one long line. A stored string appears already filled in.",
      "Smaller: boards run flush to the bottom, Remove all sits last with a red hover, sidebar icons animate on hover, the collapse button's tooltip no longer goes stale, tabbing through Manual Entry no longer pops the tags list open, Run Tests marks collapsed groups that still hold selected cases, and the one-release-old Re-run failures button is gone - filter by Failed, select, run.",
    ],
  },
  {
    version: "1.18.13",
    date: "2026-08-03",
    items: [
      "The runner's comment box survives short screens and resizes vertically.",
    ],
  },
  {
    version: "1.18.12",
    date: "2026-08-02",
    items: [
      "Run Tests has a \"Re-run N failures\" button whenever cases failed last time - it opens the runner over exactly those cases, so re-testing after a fix no longer means re-selecting them by hand.",
      "The runner opens each case with its last outcome already selected. Only what changed needs a click: pre-selected marks count toward Finish like clicked ones, a never-run case still opens blank, and anything you mark yourself is never overwritten.",
      "Review now warns when a queued title looks like an existing case in different words - it names the case it resembles and how similar it is. It is a warning, never a block, and the one-word-apart siblings (Approve/Reject, PDF/CSV) deliberately stay silent.",
      "AI assistants get a new read-only tool, get_run_failures: the failed cases from a PBI's latest runs with the tester's comments and linked bugs, for drafting regression cases. Comes with a /tcm:failures command and its own switch in the AI Bridge tab.",
    ],
  },
  {
    version: "1.18.11",
    date: "2026-08-01",
    items: [
      "Fixed the update banner failing with a 404. If a newer release went out while the banner was sitting there, the app asked for the version it had been told about at an address that only ever holds the newest one - so the file it wanted was no longer there. Each update is now fetched from its own release, which does not move, and a second route is tried if the first cannot be reached.",
    ],
  },
  {
    version: "1.18.10",
    date: "2026-08-01",
    items: [
      "Downloading an update now shows a progress bar and how much of the package has arrived - \"8.3 MB of 24.8 MB\" - instead of a spinner that told you nothing about whether the wait was five seconds or five minutes. The size is the real one from the release feed; the amount downloaded moves in steps rather than counting smoothly, because that is the resolution the downloader reports.",
    ],
  },
  {
    version: "1.18.9",
    date: "2026-08-01",
    items: [
      "Switching a tool off in the AI Bridge tab now removes its slash command as well, and switching it back on brings the command back. The tool itself was already refused when it was off - it disappeared from the assistant's tool list and was turned down again if it tried anyway - but the command stayed in the picker, which is the one place you would actually look for it.",
    ],
  },
  {
    version: "1.18.8",
    date: "2026-08-01",
    items: [
      "Reviewer notes now lead with what the case actually checks - one or two plain sentences anyone can read - followed by where the requirement lives. They no longer repeat where the set came from or what its scope was: you settle both once when the writing starts, and reading them again on every case only stood between you and the part that was about the case in front of you.",
      "The \"View in browser\" report on View Test Cases now notices when the cases behind it have changed, and offers to refresh - the same bar the Import draft report got last release.",
      "Fixed: that report was written to a file named after how many cases it held, so changing the selection wrote a different file and the tab you already had open never showed it.",
      "The two reports no longer talk over each other: re-exporting the draft used to be able to tell an open View Test Cases page that it was out of date when nothing about it had changed.",
    ],
  },
  {
    version: "1.18.7",
    date: "2026-08-01",
    items: [
      "Registering with Claude Code now installs a slash command for every tool, grouped under \"tcm:\" - /tcm:write to start a job, and /tcm:validate, /tcm:optimize, /tcm:examples, /tcm:wiki and the rest for a single step. Starting a test-case session no longer means remembering a tool name. They are removed again when you unregister.",
      "The AI assistant is now asked how you want the set organised: so that reading the cases walks down the specification, or so that whoever runs them changes environment as little as possible. It is a required question, because the two are different files and only you know which job this one is for.",
      "That answer now does something. The optimizer used to regroup the cases whatever you wanted, so a set meant to be read against a document could not get the navigation and expected-result tidy-up without also being shuffled out of order. It can now be told to leave the order alone and do the rest.",
      "The browser report can hide reviewer notes. The button sits in the search bar that stays on screen as you scroll, because the point at which the notes get in the way is usually halfway down a long page. Your choice is remembered.",
      "The browser report now notices when the test cases behind it have changed. It shows a bar offering to refresh rather than reloading on its own - reloading would cost you your place on a long page, the sections you had opened, and any comment you were still typing.",
      "Fixed: re-opening the report after adding or removing a case wrote a different file, so a tab you already had open never showed the change.",
    ],
  },
  {
    version: "1.18.6",
    date: "2026-07-30",
    items: [
      "Fixed a silent data loss: anything in angle brackets was deleted from a step on the way back from Azure DevOps. A SQL step written as \"WHERE performance_cycle_id = <cycleId>\" came back as \"WHERE performance_cycle_id =\" - a query the tester cannot run, in a step whose whole purpose is to run it. One reported set lost 62 fragments across 20 cases, with the file still valid and the text still reading plausibly enough to skim past. Placeholders, spec quotes naming an element, and a bare less-than in \"start_date < GETUTCDATE()\" all survive now; real formatting markup is still stripped.",
      "Reviewer notes are now shown in the app. Expanding a queued case shows them above the steps, rendered as markdown - the same place and order the browser review page uses. Until now the field existed everywhere except the app, so whoever received a draft for review, which is exactly who it is written for, had to open it in a browser to read it.",
      "A file an AI assistant writes now imports itself. When the assistant asks where the JSON should go, the app starts watching that path straight away, so the finished file lands in the queue with its change report instead of waiting to be imported by hand. The second and later edits already worked this way; the first one was the last manual step.",
      "Fixed: registering the MCP server with Claude Code failed on machines where Claude Code works perfectly well in a terminal or in VS Code. The app looked for the command on the system PATH, and the native installer does not put it there. It is now found where the installers actually place it, and failing that the app writes the configuration itself.",
      "Registering also installs a /tcm-testcases command, so writing test cases starts from the command list rather than from remembering a tool name. It is removed again when you unregister.",
      "The draft checker warns about two more things: text that Azure DevOps will read as markup and drop, and a case that looks like it covers both branches of a condition at once - a negative folded in as an extra step is covered, but invisible to anyone auditing by title.",
      "Fixed: the expected-result trimmer removed short parentheticals, so \"The badge reads Rejected (Edit) in red\" became \"Rejected\" - and \"Rejected (Edit)\" is the literal value from the spec, so the trim did not shorten the assertion, it made it wrong. Longer asides are still trimmed.",
      "Fixed: an AI edit no longer adds an empty \"id\" to every case that did not have one, and reviewer notes written as \"review_notes\" (or a comment written as \"notes\") are now read from an assistant's edit as well as from a file - previously one path accepted them and the other silently dropped them.",
      "The writing guide now teaches two rules: one test case per branch of a condition, and use the tools rather than writing a script to generate cases - and if a tool cannot do what is needed, say so and ask, rather than working around it.",
    ],
  },
  {
    version: "1.18.5",
    date: "2026-07-30",
    items: [
      "Fixed: clicking \"Restart to update\" could fail with an HTTP error. The update feed serves whatever release is newest, and the banner was downloading the exact file it had been told about when the check ran - so if another release went out in between, that file was no longer the newest one and the download failed. The app now re-checks at the moment you click, which takes one request and cannot go stale. This mattered more since the hourly check arrived: the banner used to be clicked seconds after it appeared, and now it can sit there for an hour.",
      "An update that does fail now names the version it was trying to fetch, so the message says which of the two problems it was.",
      "The instructions an AI assistant gets for writing reviewer notes now ask for a pointer rather than an explanation: one or two lines naming the spec section or the code symbol, and nothing else. Asked for the section, the criterion, a quote and the out-of-scope list, assistants wrote a paragraph per case - accurate, and slower to read than the steps it was annotating.",
    ],
  },
  {
    version: "1.18.4",
    date: "2026-07-30",
    items: [
      "The change report for a watched file now lets you read a whole test case, not just the part that changed. Each case has a chevron next to its title; clicking it opens that case's steps in order, numbered, with its preconditions above them - the same view, and now literally the same component, as the button beside a case in Review. Knowing what step 3 said is usually the only way to judge an edit to step 4, and until now the only way to get it was to go and open the file.",
    ],
  },
  {
    version: "1.18.3",
    date: "2026-07-30",
    items: [
      "The app window now runs under a Content-Security-Policy. Text that comes from Azure DevOps was already sanitised before being displayed; this is the layer behind that one, so even markup that got past sanitising cannot run as code or fetch anything remote.",
      "Fixed: in Run Tests, the \"Run N in runner\" button was pinned to the bottom of the scrolling list rather than to the window. Picking a few cases near the top of a long suite left the button to run them somewhere below the fold. It now stays in the bottom-right corner while the list scrolls, which is what it always claimed to do.",
      "The Undo button on a toast is now the app's own button, in your theme and your accent, instead of the white pill it came with.",
    ],
  },
  {
    version: "1.18.2",
    date: "2026-07-30",
    items: [
      "Updating a queue of test cases now skips the ones with nothing to change. Submitting 81 imported cases when 10 had actually been edited still sent all 81 to Azure DevOps, one at a time, with the usual pause between each - roughly forty seconds of waiting for work that was already done. The queue always knew which cases were unchanged; now it acts on it, and the toast tells you how many it skipped.",
      "Finishing an update or a create now clears the watcher, the change report and the comments for the file it came from. That file has been dealt with, and a leftover diff invites you to re-read a report about work that already shipped.",
      "The app checks for a new version every hour instead of only at launch. It is left open for days at a time, so a release could land on Monday and go unnoticed until whenever you next restarted. Nothing appears unless there is genuinely a new version - no toast, no spinner, just the usual banner when there is something to say.",
      "Work item text and reviewer notes are now sanitised before they are displayed. A description written by someone else is somebody else's content, and the app was rendering it as-is.",
      "Fixed: a button whose label changes when you click it - the sidebar collapse, the board's Hide/Open - kept showing the previous label in its tooltip, permanently. It said \"Collapse\" on a collapsed sidebar until you restarted.",
      "Fixed: tabbing off the last control in the comment dialog or the work item drawer walked out of it and into the app behind, which you could then drive without being able to see it. Both now keep the keyboard inside until you close them, and hand focus back to whatever opened them.",
      "Fixed: saving an edit in Update Test Cases while still typing showed a confirmation naming the title you had just typed rather than the one that was saved, and made Discard vanish on the unsaved part.",
      "Reviewer notes written as \"review_notes\", and comments written as \"notes\", are now accepted from an assistant's edit as well as from a file. They were only read from one of the two, and the other silently dropped them.",
      "Fixed: a table in a reviewer note rendered its header row as ordinary cells, and a link the review page refuses now stops at the link instead of dragging the rest of the paragraph into the same greyed-out style.",
      "Fixed: file paths on pull request comments showed their leading slash at the end.",
    ],
  },
  {
    version: "1.18.1",
    date: "2026-07-30",
    items: [
      "The pipeline pill on a pull request now reflects the CURRENT state, not its whole history. It was folding every past run together, so one old failure marked a pull request red forever - fixing the build and re-running it changed nothing. Only the newest run of each pipeline counts now, and a green re-run clears the pill.",
    ],
  },
  {
    version: "1.18.0",
    date: "2026-07-30",
    items: [
      "Reviewer notes. A new optional field in the JSON - \"reviewer_notes\" - for saying where a test case came from: the spec section, the acceptance criterion it covers, what was deliberately left out. It opens automatically in the browser review page, above the steps and alongside the usual comment boxes, and it is written in markdown, so headings, lists, tables and links to the spec all work. Like the in-app comment, it never reaches Azure DevOps.",
      "The AI writing guide now asks for reviewer notes explicitly, so an assistant filling in a draft knows to cite the spec rather than restate the test.",
      "The change report for a watched file now shows what actually changed, word by word, instead of naming the field. It uses the same green-and-red diff as the review gate, so a file edit and a pending update read the same way.",
      "That report no longer disappears on a timer. It was the only place an edit was visible at all - closing it is now your decision.",
      "The action ⇒ expected-result arrow in a step diff is bolder and accent-coloured, so a long step line reads as two halves at a glance.",
      "\"1 field change\" now reads \"Click to view 1 field changing\" - it was always a button that opens the diff, and it did not look like one.",
      "The comment dialog in View Test Cases could open off-screen when you had scrolled down a long list. So could the work item drawer on the board. Both are fixed.",
      "Remove all in Import now also stops watching the files that fed the queue, instead of leaving them armed to refill it.",
    ],
  },
  {
    version: "1.17.10",
    date: "2026-07-30",
    items: [
      "Pull Requests: a pill next to the title says \"Pipeline In Progress\" or \"Pipeline Error\". A pull request whose build passed gets no pill - the list stays quiet so the ones that need you stand out. A pull request with no validation build gets no pill either; that is not the same as passing, and the app does not claim it is.",
      "Tabbing through the app no longer raises the browser's plain tooltip. Keyboard focus now shows the app's own tooltip, which it never did before - it only ever appeared on hover.",
    ],
  },
  {
    version: "1.17.9",
    date: "2026-07-30",
    items: [
      "Pull Requests: open a pull request and you now see its review comments - who said what, on which file and line, and whether the thread is still open. Unresolved threads come first.",
      "You can resolve a thread, or put it back to active, without leaving the app. This is the first thing the pull request panel writes to Azure DevOps; voting, completing, abandoning and replying all still happen there.",
      "Azure DevOps mixes its activity feed into the same place as the comments (\"voted\", \"updated the source branch\"). Those are filtered out, including when they are mixed into a real conversation.",
      "The board card's pull-request chip had its repository name sitting high next to the icons. Fixed by nudging the label alone, so the icons stay where they were.",
    ],
  },
  {
    version: "1.17.8",
    date: "2026-07-30",
    items: [
      "Update Test Cases: an edited case now offers Discard changes next to Save, which puts the loaded values back. It appears only once you have changed something, covers the steps as well as the fields, and the toast that follows has an Undo in case the click was a mistake.",
      "Update Test Cases: a collapsed group holding a highlighted case shows the same pulsing dot View Test Cases got.",
      "Pull Requests: the repository name and the other small labels sat about a pixel and a half high in their pills. Measured at 4x rather than by eye, corrected in one place, and every pill of that size now uses it - Draft, Conflicts, build status, stages, deployments, the board's type badge and the runner's step buttons.",
    ],
  },
  {
    version: "1.17.7",
    date: "2026-07-30",
    items: [
      "A failed delete now tells you what Azure DevOps actually said. It was showing \"http 400\" - the app's own name for the status - while the sentence Azure DevOps sent explaining the refusal was read off the wire and thrown away one line later. The reason is now shown in the failure list and written to the log.",
      "The delete permission check no longer asks Azure DevOps for the administrator bypass. It now gets the literal answer for your account, which is what the check was always described as doing.",
      "The delete confirmation no longer promises that deleted cases can be restored. The app only ever asks for the recoverable delete - that part is guaranteed and enforced by test - but recovery is Azure DevOps' to give, and its own documentation is not consistent about test cases.",
      "Switching organization or project now clears the list of cases handed over from Test Suites. It used to survive the switch, so Update Test Cases could show one project's cases while every action aimed at another.",
      "Power Rename: Cancel keeps your selection instead of clearing it, so backing out no longer means picking every case again.",
      "View Test Cases: a collapsed group that still holds a highlighted case now shows a pulsing dot beside its name.",
      "The refresh icon now spins while it is refreshing, in View Test Cases, Update Test Cases, Run Tests, Test Suites, and when checking for updates. Only three of the eight did before.",
      "Remaining, Original and Completed accept decimals. They were pinned to half-hour steps, so a value like 6.8 raised the browser's own \"enter a valid value\" bubble.",
      "The browser's plain tooltip no longer slips through in place of the app's. Dismissing a tooltip with Escape or a click used to hand the text straight back to the browser while your pointer was still on the control, which drew the old-style one a second later.",
      "Report a bug: the dialog had no padding, so its contents sat against the border.",
    ],
  },
  {
    version: "1.17.6",
    date: "2026-07-30",
    items: [
      "View in Browser now opens in the app's theme, the way the execution report already did - and both pages carry a light/dark switch in the corner, so a tab you left open last night is one click from readable this morning. Your accent colour stays put in either mode.",
      "Settings: the changelog panel now grows into the space on the right instead of stopping halfway and leaving a margin. On a narrow window nothing changes.",
      "Sign in: while waiting for the browser, the button's icon was white and its label was dark. Both are white now.",
      "Work Manager: the button that takes you back to the test cases shows a flask instead of the board icon it was showing in both directions.",
      "Board cards: the dot and tick on a linked pull request sat a little low against the repository name. They are centred now.",
      "Pull Requests: dropped the pull-request icon from each row - every row in that tab is a pull request, so it was only repeating the heading.",
      "Run Tests: with every group collapsed, the Test case / Last outcome / History header no longer sits above an empty table.",
      "Tooltips on large things - a board card, a work item's description - now appear next to the pointer instead of at the middle of whatever you are hovering. Small controls are unchanged.",
    ],
  },
  {
    version: "1.17.5",
    date: "2026-07-30",
    items: [
      "Corrected: the warning shown before creating test cases said \"Created test cases cannot be deleted.\" That stopped being true when delete shipped, and it was shown to the very people who now have a Delete button. It now says what is actually true - removing a case afterwards needs delete permission, and this app can only move it to the recycle bin.",
      "The project's own documentation still claimed the app makes no DELETE calls anywhere. It now describes the single exception accurately: one file, recycle bin only, permission-gated, and the permanent form is absent by test.",
    ],
  },
  {
    version: "1.17.4",
    date: "2026-07-30",
    items: [
      "Fixed: when several queued drafts share a title and only some are created, the wrong one was removed from the queue - the FAILED draft you still had to fix was deleted, and the one already created in Azure DevOps stayed, so the next Create made a duplicate. Introduced in 1.17.3.",
      "This calculation - which drafts to remove after creating - has now been wrong four times in a row, each fix breaking it a different way. It has been moved out of the screen into its own tested piece of code, with all four failures written down as tests. It had no test at all before, which is why it took four goes.",
      "You are now warned if a created case cannot be matched back to the queue at all, rather than it silently staying there ready to be created a second time.",
      "Fixed: when deleting test cases failed for ALL of them, the app still said the others had been moved to the recycle bin, and cleared your selection - so you had to find and re-select them to try again.",
    ],
  },
  {
    version: "1.17.3",
    date: "2026-07-29",
    items: [
      "Fixed: a test case could be created TWICE. If a watched file was saved while the create loop was still running, the case it changed stayed in the queue after being created - so the next Create made a second copy in Azure DevOps. Background edits while you are elsewhere are the whole point of watched files, so this was reachable in normal use.",
      "Fixed: a run where some results could not be recorded showed a second, contradictory message saying \"0 could not be\" with no case names, right after the accurate one. Introduced in 1.17.2 while fixing the message above it.",
      "Fixed: the AI optimiser could turn \"Verify that is shown\" into \"That is shown.\" - it refused to strip the longer opener, then stripped a shorter one that overlapped it and left the connective behind.",
      "Fixed: SVG and WebP images attached to a work item showed as broken. The app works out the image type from the file itself, because Azure DevOps does not say, and it only recognised PNG, JPEG and GIF.",
    ],
  },
  {
    version: "1.17.2",
    date: "2026-07-29",
    items: [
      "Fixed: when some marked cases could not be recorded, the run still said \"The outcomes were recorded, but this did not attach - add it in Azure DevOps.\" Both halves were wrong for a lost result: it was not recorded, and it cannot be added there - it has to be marked again in the runner. Lost results now get their own message saying exactly that. Introduced in 1.17.1 while fixing a related problem in the same code.",
      "Fixed: if NONE of the marked cases could be recorded, the run was completed anyway and reported as saved - leaving an empty run in Azure DevOps. It now refuses, keeps your marks, and says the run is empty.",
      "Fixed: after a run that partly failed, the Finish button re-armed. Clicking it again created a SECOND test run with every outcome recorded twice - and runs cannot be deleted from this app. The button now reads \"Recorded\" and cannot be pressed again; the window still stays open so you can read what failed.",
      "Fixed: the AI optimiser treated \"performance\", \"review\" and \"table\" as places, because it was matching \"form\", \"view\" and \"tab\" inside them. \"At the end of the performance review the rating is locked\" was turned into a navigation step. It now matches whole words.",
      "Fixed: cached Azure DevOps data from a previous account could be read once before being cleared, when a different account signed in on the same machine.",
      "Fixed: a comment that could not be written to its file - because two drafts share a title - failed silently, and the message pointed at the queue card, which uses the same path and could not get round it either. You are now told, and the advice is accurate.",
      "Fixed: a rate limit part-way through loading a result's screenshots discarded the ones already fetched, showing none instead of some.",
      "Fixed: renaming the queue could report success for a draft that was no longer there, if the queue changed while the dialog was open.",
    ],
  },
  {
    version: "1.17.1",
    date: "2026-07-29",
    items: [
      "Fixed: saving a test run threw away EVERY result when any one of the marked cases had no result row in Azure DevOps - and the message then told you not to mark them again. If you marked eight cases and two of them could not be recorded, all eight were lost. The six that can be saved are now saved first, the run is completed, and you are told which ones still need marking. This was introduced in 1.15.0 while fixing a smaller version of the same problem.",
      "Fixed: the Delete button checked the wrong permission, so it stayed hidden from almost everyone. It asked Azure DevOps whether you could delete an AREA PATH rather than whether you could delete work items - a normal Contributor holds the second but not the first. Introduced with the feature in 1.17.0.",
      "Fixed: Undo after a Power Rename could put a title back on the wrong draft, if the rename had made two drafts share a title. Titles ended up attached to the wrong steps while the message said it had worked. Introduced with the feature in 1.16.0.",
      "Fixed: the AI optimiser could delete a navigation step AND the precondition that went with it, leaving a case that tells the tester to start typing before saying where to be. It happened when a case navigated somewhere again later on to check a result. Introduced in 1.16.0.",
      "The sidebar icons are one colour again, following the text beside them, instead of each having its own. The rail was busier than it was useful. The icons themselves are unchanged - including the circular arrow for Update Test Cases.",
    ],
  },
  {
    version: "1.17.0",
    date: "2026-07-29",
    items: [
      "New: you can now delete test cases. Select them in Update Test Cases and a Delete button appears - but only if Azure DevOps says you have permission to delete work items in that project. If it cannot confirm you do, the button is simply not there.",
      "Deleted cases go to the project's RECYCLE BIN in Azure DevOps, where an administrator can restore them. The app has no permanent delete at all, and cannot be made to do one - that is enforced by a test, not by good intentions.",
      "The confirmation lists every case being deleted, by ID and title, with Delete and Cancel. A count is not something you can check, and checking is the entire point of a confirmation.",
      "If some cases cannot be deleted, the others still are, and you are told exactly which ones were left behind and why - the confirmation stays open showing them rather than closing on a number.",
      "Until now this app has never deleted anything anywhere. That is still true of everything else: test plans, suites, runs, attachments, comments, board items and pull requests are all still create-or-update only.",
    ],
  },
  {
    version: "1.16.0",
    date: "2026-07-29",
    items: [
      "New: Power Rename. Select any number of test cases in Update Test Cases and rename them all at once - or rename the whole queue before anything is created. Bulk Edit still leaves titles alone; this is the tool for them.",
      "Find and replace, plain text or a regular expression with capture groups ($1). Toggles for matching case and for replacing only the first occurrence in each title.",
      "Add a prefix or suffix, change capitalisation (Title Case, UPPERCASE, lowercase), and number the cases with ${n} - put it in the replacement, the prefix or the suffix, and set what it counts from and how many digits it pads to. The numbering follows the order shown on screen.",
      "Title Case leaves acronyms alone: a word that already has a capital in it is left exactly as it is, so API, PBI and HRM survive instead of becoming Api, Pbi and Hrm.",
      "Everything shows in a live before-and-after list as you type, and what you see is precisely what gets saved - the preview is not a guess at the result, it IS the result.",
      "A title that would end up empty or longer than the 255 characters Azure DevOps allows is flagged and blocks the rename until you fix the rule. A title that would collide with another one warns but still lets you continue, since duplicates are allowed.",
      "An invalid regular expression shows the actual reason it could not be read, rather than silently doing nothing.",
      "Undo. After a rename, one click puts every title back the way it was - and only the ones that actually saved, so a partly failed rename undoes cleanly too.",
    ],
  },
  {
    version: "1.15.1",
    date: "2026-07-29",
    items: [
      "Fixed: most error messages were replaced by \"Azure DevOps returned HTTP 0.\" The app writes a real explanation for these - which cases could not be recorded, why a move was refused, what to do next - and none of it was reaching the screen.",
      "Fixed: changing a work item's State in the details panel said \"Saved\" even when Azure DevOps refused the change, and the panel went on showing the state you picked. It now tells you the item stayed where it was, and why - the same check the board's drag-and-drop already made.",
      "Fixed: screenshots and step-by-step marks that failed to attach to a test run were never mentioned. The run was reported as saved with its evidence silently missing.",
      "Fixed: a bulk edit that partly failed said only \"2 failed\". It now names which test cases and gives the reason for each.",
      "Fixed: a followed JSON file could silently stop updating the queue. Any other activity in the same folder - a log being written, a sync client, a download - kept resetting the app's wait for the file to settle.",
      "Fixed: two comments saved at almost the same moment could overwrite each other, with the box still showing the one that was lost.",
      "Fixed: importing a shared draft revoked the one-time link BEFORE reading the file, so a draft the importer refused left you with nothing to retry and the sender having to share it again.",
      "Fixed: clicking Submit twice ran two upload loops over the same queue and created every test case twice. These cannot be deleted, so this one mattered.",
      "Fixed: \"Check for updates\" said \"You are on the latest version\" even when it had not managed to check.",
      "Fixed: the AI optimiser mangled some expected results. \"Ensure Check Number is displayed\" became \"Number is displayed\", and \"Approx. 30 results are returned\" became \"Approx\". It also removed a second sentence without saying so - the report now lists every expected result it shortened, with the original.",
      "Fixed: a draft that already began with its own launch/sign-in steps, but not on step 1, had a second set added on top.",
      "Fixed: a comment on a draft case whose title appears twice in the same file was written onto the wrong one.",
      "Fixed: removing every step from a case with an AI transform deleted the case on import. It is now left alone and reported.",
      "Fixed: personal notes in View Test Cases stayed on screen after switching organization, and saving one filed it under the new organization.",
      "Fixed: a bad entry in the watched-file list could blank the Import screen.",
      "Fixed: a test case created without a work item id was reported as \"created #0\".",
      "The app no longer sends your sign-in token anywhere except Azure DevOps' own addresses when loading a profile picture, and cached Azure DevOps data is cleared when a different account signs in on the same machine.",
      "Version numbering: 1.15.0 installed correctly but reported itself as 1.14.1 in the title bar and in bug reports. This release reports its own version, and the release script now refuses to publish one that does not match.",
    ],
  },
  {
    version: "1.15.0",
    date: "2026-07-29",
    items: [
      "Fixed: a work item ID in an imported file that was out of range (\"99999999999\") or not whole (\"12.7\") was rounded into a real, different ID - so the import updated a test case nobody had named. Those IDs are now refused and the case is created instead, with the reason given.",
      "Fixed: a step, title or expected result containing certain letters (the German sharp S, the Turkish dotted I) could crash the AI optimiser outright.",
      "Fixed: a field left holding only spaces counted as content, so importing overwrote real tags with a space and left preconditions that look empty but are not. Spaces now count as blank, the same as an empty box.",
      "Fixed: switching project left the Pull Requests panel showing the previous project's repository, which then failed to load.",
      "Fixed: a test case left open while a bulk edit ran kept its pre-edit values, and saving it put them back over the change you had just made.",
      "Fixed: a comment typed in the runner could be overwritten by the previous run's comment arriving a moment later.",
      "Fixed: screenshots that failed to attach to a bug were never mentioned - the bug was reported as filed with its evidence silently missing. You are now told how many did not attach.",
      "Fixed: results beyond the first 200 test points in a run were not recorded, and the run was still reported as fully saved. Any outcome that cannot be recorded now names the cases it affects.",
      "Fixed: a comment on a draft case whose title appears twice in the same file was written onto the wrong one. It now says which title is ambiguous.",
      "Fixed: preconditions like \"On the second attempt the lockout applies\" were treated as navigation, turned into a nonsense step and dropped from the case's setup - which reordered the whole run sheet.",
      "Line breaks inside an imported step are now folded, with a warning, instead of vanishing on the way to Azure DevOps.",
      "Cached Azure DevOps data is dropped when a different account signs in on the same machine.",
      "Spreadsheet import was removed - the app has taken JSON only for some time and the leftover paths were misleading.",
    ],
  },
  {
    version: "1.14.1",
    date: "2026-07-29",
    items: [
      "Fixed: a test case that was created but could not be linked to the PBI was reported as a failure, so submitting again created a second copy of a case that cannot be deleted. It now reports as created, with the linking problem named.",
      "Fixed: preconditions containing < or & (\"value < 10\", \"Tom & Jerry\") reached Azure DevOps as broken markup.",
      "Fixed: one mistyped key in an AI transform's \"where\" clause matched every case instead of none, so a targeted edit silently rewrote the whole draft and reported success. Unknown keys are now refused by name.",
      "Fixed: a mistyped \"value\" in an AI transform blanked the field on every matched case. Writing an empty value on purpose still clears it.",
      "Fixed: optimising a draft removed cases that shared a title, taking a distinct work item id with them - so an update silently became a new case. Both are kept now, and the clash is reported.",
    ],
  },
  {
    version: "1.14.0",
    date: "2026-07-29",
    items: [
      "Comments now work in the browser view of an imported draft. Every case gets a box - not just the ones that already exist in Azure DevOps - and what you type is saved into the case in the JSON file it came from, so the card in the app, the browser tab and the file all agree.",
      "A collapsible General comments column beside the cases, one box per imported file, for the notes that belong to the whole set rather than to any one case. It lives in the file too, so it travels with it. The same panel is on the Import screen for anyone who never opens the browser view.",
      "Test cases are numbered in the browser view. The numbers do not renumber when you search, so \"case 7\" means the same thing before and after typing in the box.",
      "Buttons across the app now carry an icon beside their label, from one shared set - the same action gets the same icon everywhere.",
      "Editing a title now shows a word-level difference instead of striking out the whole old title and printing the whole new one. The same renderer is used for every before/after in the app, including the work item history.",
      "Fixed: an image attached to a bug would not load. A screenshot pasted in from a failed test run is a test-result attachment, which the app did not recognise as an attachment at all, so it never fetched it.",
      "Fixed: pressing Cancel during an upload could still create one more test case. The pause between items is now checked as well, so only the case already in flight finishes.",
      "Report a bug, in Settings. It opens a prefilled GitHub issue for you to check and submit, with your log attached - and your organization, project and work item names removed from it first.",
      "The app log now records every Azure DevOps request with its result and timing, so \"what was it doing when it broke\" has an answer. Settings hides that detail behind a switch; the file on disk always has all of it.",
      "Only one copy of the app runs now. Opening it again brings the window you already have to the front.",
      "The watched-files list has a Remove all button, and an import that lands while you are in another window now raises a notification.",
      "Pull Requests and New Work Item use the width of the window instead of stopping halfway across it. The work item form becomes two columns when there is room and one when there is not.",
      "The sidebar icons were recoloured, the board's Hide/Open buttons are easier to see, and the sign-in icon matches its label.",
      "Dialogs now keep the keyboard inside them. Tabbing off the last control used to land on the window behind, leaving you driving a screen you could not see.",
      "AI Bridge: begin_test_case_writing asks how you want a set written - where the file goes, which specs decide, what is out of scope - and writes the agreed plan beside the output before anything is drafted.",
      "AI Bridge: get_example_cases is now get_test_cases, since it is useful for more than examples, and every tool can be switched on and off individually.",
      "Fixed: bulk-import updates now write the title.",
    ],
  },
  {
    version: "1.13.0",
    date: "2026-07-27",
    items: [
      "Imported JSON files are now watched: edit one (by hand or with an AI assistant) and the queue updates itself, with a panel showing exactly what was added, changed or removed, and the affected rows tinted. Import several files and each is listed separately - stop watching one and you're asked whether to remove its test cases too.",
      "Work items now have a History tab beside Discussion: a timeline of every change with before/after values, grouped by day, plus a summary of how long the item spent in each state and how many times it came back.",
      "Editing a work item's description is now click-to-edit, with a formatting toolbar and a live preview underneath - like Azure DevOps, without the extra clicks.",
      "AI Bridge: two new tools replace validate_cases. optimize_cases reorganises a finished draft into a run sheet - navigation spelled out as steps, expected results cut to the outcome, and cases ordered so the tester changes environment as few times as possible. transform_cases applies bulk edits (retag, retitle, set module, sort, dedupe) so an assistant never writes its own script.",
      "AI Bridge: you can now switch individual tools off, and register your company's database MCP server alongside this one so an assistant can read the schema and your test cases together.",
      "AI Bridge: assistants can read the tag names your project already uses, so they reuse yours instead of inventing near-duplicates.",
      "You're now notified when a work item is assigned to you - a Windows notification when the app isn't in front of you, a toast when it is.",
      "The execution report opens in the browser using the app's theme instead of a fixed light page.",
      "Test-case pages now label Automation Status, Module and Tags on their own rows instead of one undifferentiated row of chips.",
      "Pipeline step logs open in a wider window that follows your window size, with a copy button pinned in the corner.",
      "The sidebar icons are colour-coded, and the collapsed rail has proper tooltips.",
      "Fixed: the PBI search stayed open when you clicked away from it.",
      "The board's column controls are now Hide/Open buttons instead of an eye icon, with the collapsed column reading vertically.",
      "The app makes fewer Azure DevOps requests: project tags are cached on disk and shared with the AI bridge.",
    ],
  },
  {
    version: "1.12.6",
    date: "2026-07-26",
    items: [
      "Test Suites now remembers the test plan scan between launches - opening the tab is instant instead of re-scanning every time. It refreshes itself in the background when the saved copy is a few hours old, and Refresh still forces a full re-scan.",
      "Run Tests opens instantly too: the test points and run history show straight away, then update in the background so outcomes are never stale.",
      "Scanning test plans now shows a glowing progress bar with the plan count instead of a line of text.",
      "Test Suites rows read properly in a narrow window - long suite names no longer squeeze the buttons or break across lines.",
      "The window can no longer be resized small enough to break the layout.",
    ],
  },
  {
    version: "1.12.5",
    date: "2026-07-26",
    items: [
      "Importing a shared draft that belongs to a different PBI now asks whether to switch to that PBI or stay on yours, and loads the cases into whichever you pick.",
      "Fixed: shared cases could look like they vanished after switching PBI. Queued cases are kept per PBI, so they were sitting under the PBI you imported them on - the new prompt puts them where you expect.",
    ],
  },
  {
    version: "1.12.4",
    date: "2026-07-26",
    items: [
      "Share links now land on your clipboard reliably (every Copy button in the app got the same fix).",
      "Sharing the same unchanged draft twice reuses the existing file on the PBI instead of uploading a duplicate - editing the draft and resharing still creates a fresh link.",
      "The shared draft's filename now shows properly on the PBI's Attachments tab in Azure DevOps.",
    ],
  },
  {
    version: "1.12.3",
    date: "2026-07-26",
    items: [
      "Share a draft for review: \"Share for review\" in the queue creates a one-time link a colleague can paste into their Import File tab. They see your test cases in their own review screen before anything is created in Azure DevOps.",
      "Share links travel through Azure DevOps itself (a file on the PBI), so whoever can see the PBI can review the draft - no extra accounts, nothing public.",
      "Links are one-time use: importing revokes the link and removes the draft file from the PBI automatically.",
    ],
  },
  {
    version: "1.12.2",
    date: "2026-07-26",
    items: [
      "Cached pipeline histories now refresh their deployments automatically - a release created against an older build shows up instead of the cache going stale.",
      "AI Bridge: validate_cases now warns when a Module value is not in your organization's allowed list (needs a signed-in session).",
      "The AI bridge is confirmed to start as soon as you sign in - no need to open the AI Bridge tab first.",
      "Internal: a visual regression suite (screenshots of every screen, diffed per release), plus UI consistency and accessibility gates in the test run.",
    ],
  },
  {
    version: "1.12.1",
    date: "2026-07-26",
    items: [
      "Pull Requests load a page at a time with a Load more button, instead of everything at once.",
      "The app makes far fewer Azure DevOps requests: org, project and team lists are remembered for a day, finished pipeline histories are kept locally forever, and switching back to the app window no longer re-fetches everything.",
      "Step logs open in a wide viewer with coloring - errors red, warnings yellow, passes green - and pressing Escape steps back one view at a time.",
      "Pipeline history polish: the search box no longer cuts off its text, long titles wrap, and the Azure DevOps link is a proper button.",
    ],
  },
  {
    version: "1.12.0",
    date: "2026-07-26",
    items: [
      "Pull Requests: switch between active and completed pull requests on a repository.",
      "Pull Requests: expanding a PR now shows its latest pipeline run - whether it passed, and if it failed, exactly which stage, job and step broke.",
      "New pipeline history view: a timeline of every run for the PR, with stages, jobs and steps, a search box, a failures-only filter, and the environments each build was deployed to.",
      "Click any step to read its log, exactly as Azure DevOps shows it - including live output while a build is still running.",
      "Settings: choose how hard the app hits Azure DevOps (Full speed / Balanced / Gentle). Azure DevOps limits requests per user, so easing off helps when you are working in the browser at the same time.",
      "Settings: the app now keeps its own log - view it beside the changelog, copy it, or open the log folder when reporting a problem.",
    ],
  },
  {
    version: "1.11.2",
    date: "2026-07-25",
    items: [
      "AI Bridge: a Rescan button re-checks which AI tools are installed, so a newly installed one shows up without restarting the app.",
      "AI Bridge: the tool list now says it is scanning instead of briefly claiming no tools were found.",
    ],
  },
  {
    version: "1.11.1",
    date: "2026-07-25",
    items: [
      "AI Bridge: an Unregister button beside each connected tool, so a registration can be removed from the app instead of by hand.",
      "AI Bridge: the six tools AI assistants can use are now listed with what each one does.",
      "Settings: the changelog moves into its own column on wide windows, and stacks as before on narrow ones.",
      "Board: hiding or showing a column now fades its cards out before it collapses (and in after it widens), so card text no longer squishes mid-animation.",
    ],
  },
  {
    version: "1.11.0",
    date: "2026-07-25",
    items: [
      "New AI Bridge tab (Ctrl+7): connect AI assistants to this app over MCP. Installed tools (Claude Code, Claude Desktop, VS Code Copilot, Cursor, Windsurf) are detected and registered with one click; a copyable command and config snippet cover everything else.",
      "AI assistants get six read-only tools: the writing guide with your org's live module list, real example test cases from a PBI, draft validation through the app's real importer, PBI search, and wiki search with full page reads for finding documentation.",
      "Nothing extra to install - the app itself acts as the MCP server. AI can only read; it can never create, change, or delete anything in Azure DevOps through this bridge.",
      "Pull Requests: repo names now show as accent pills, matching the board's PR chips.",
      "Toasts no longer highlight their text when you try to drag them away.",
    ],
  },
  {
    version: "1.10.3",
    date: "2026-07-24",
    items: [
      "Work Manager: new \"New Work Item\" tab - a full creation form (type, title, assignee, area, iteration, priority, tags, description, optional parent PBI) replaces the board's quick-create row.",
      "Runner: screen recording like Azure DevOps's runner - Record, pick a screen, and the video attaches to the result.",
      "Runner: the test case's preconditions now show above the steps, and the pin (always-on-top) toggle is remembered between runs.",
      "Board: each column has its own eye to hide it (at least one always stays visible), replacing the Hide Done checkbox.",
      "Board: when a move is blocked by required fields, the app names them, opens the item, and highlights exactly what to fill.",
      "Iteration pickers show each sprint's dates, like Azure DevOps.",
      "Azure DevOps errors now show the server's real explanation instead of a bare HTTP status.",
    ],
  },
  {
    version: "1.10.2",
    date: "2026-07-23",
    items: [
      "Fixed: your chosen theme (OLED, Midnight, ...) no longer reverts to Slate when switching screens.",
    ],
  },
  {
    version: "1.10.1",
    date: "2026-07-22",
    items: [
      "Board: \"This sprint\" now works on area boards - it reads that team's own sprint (each team has its own here), and falls back to the previous sprint when a new one hasn't been created yet.",
      "Board: hiding Done no longer leaves a long empty scroll, and area boards gained a filter by assignee.",
      "Board: retired teams parked under \"Scrum Archive\" no longer clutter the area picker.",
      "Refreshed styling on pull-request descriptions, empty states, and screenshot previews (now open fullscreen with zoom).",
      "Dialogs now always cover the screen and stay centered, even with a long list behind them.",
    ],
  },
  {
    version: "1.10.0",
    date: "2026-07-21",
    items: [
      "What's new popup after updates (you're looking at it) plus a full changelog history in Settings.",
      "Queued test cases can carry comments - saved in the exported JSON and shown in the queue, never sent to Azure DevOps.",
      "If a PBI has no test plan when you submit, one is created automatically - and the app now tells you.",
      "\"Edit Test Cases\" is now \"Update Test Cases\".",
      "Pull Requests: descriptions render as rich text, expanded PRs list their linked work items, and your own PRs no longer appear twice.",
      "Work Manager screens now glide in when switching, like the rest of the app.",
      "Internal: release builds no longer bundle development demo data.",
    ],
  },
  {
    version: "1.9.0",
    date: "2026-07-20",
    items: [
      "Queued test cases can be edited in place - fix a title, steps, tags or module before submitting, without re-importing.",
    ],
  },
  {
    version: "1.8.0",
    date: "2026-07-18",
    items: [
      "Work Manager: new Pull Requests panel - PRs awaiting your review, your own PRs, and everything active on a chosen repository.",
      "Work Manager gets its own sidebar (Pull Requests and Board).",
      "Board cards show linked pull requests as repo-named chips.",
      "Board scope now uses Areas instead of the stale team list, and can scope to a single PBI.",
      "Stale items (untouched for a week) get a warning edge; a \"This sprint\" filter narrows the board to the current iteration.",
    ],
  },
  {
    version: "1.7.2",
    date: "2026-07-17",
    items: ["Internal restructuring of the backend modules - no visible changes."],
  },
  {
    version: "1.7.1",
    date: "2026-07-16",
    items: [
      "A calmer sign-in screen: animated title, subtle moving background, and a redrawn flask animation.",
      "Small motion polish across screens (counts, transitions, shimmer accents).",
    ],
  },
];

/** The changelog as the build running `current` shows it: a beta build
 * lists every entry, a release build only the releases - their entries
 * already carry what the betas before them changed. */
export function changelogFor(current: string): ChangelogEntry[] {
  return isBetaVersion(current) ? CHANGELOG : CHANGELOG.filter((e) => !isBetaVersion(e.version));
}

/** Entries strictly newer than `seen`, up to and including `current`. */
export function entriesSince(seen: string, current: string): ChangelogEntry[] {
  return changelogFor(current).filter(
    (e) => compareVersions(e.version, seen) > 0 && compareVersions(e.version, current) <= 0,
  );
}
