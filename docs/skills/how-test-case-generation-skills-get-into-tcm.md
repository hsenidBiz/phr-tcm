# How the Test Case Generation skills get into TCM

This page explains how TCM takes in the three Test Case Generation skills, how an assistant runs them through TCM, and how a person reaches them. It covers the Test Case Generator screen only as far as it shows how the skill reaches a person, not its layout.

The full design is in [`docs/superpowers/specs/2026-12-09-tcm-skills-design.md`](../superpowers/specs/2026-12-09-tcm-skills-design.md). The build plans are in `docs/superpowers/plans/2026-12-09-skills-phase1` to `phase4`.

## The three skills

| Skill | What it does | What it touches |
|---|---|---|
| `phx-test-analysis` | Reads the requirement and solution documents and draws the user journeys mapped to UACs. Writes the questions for the BA and the Solution Engineer. | Local files only |
| `phx-test-design` | Applies the test design techniques, writes `test-cases.json`, and draws the mind map. | Local files only |
| `phx-test-case-generation` | Runs the other two for one feature, from the wiki and back to it. It has four steps: setup, analysis, design and upload. | The ADO wiki, the task, test plans, suites and test cases, through its Python scripts |

The first two skills do the thinking. The third does the Azure DevOps work. TCM takes over that Azure DevOps work, and leaves the thinking as it is.

## The idea: the instructions stay in phr-foundry, the abilities are built into TCM

A skill has two parts:

- **Its instructions:** `SKILL.md` and its reference files. This is what the assistant reads: how to analyse a requirement, which test design techniques to apply, what to ask the BA, the order of the steps.
- **What it can do:** the Python scripts that sign in, download wiki pages, draw the diagrams, publish to the wiki and create test cases.

TCM keeps these two parts apart.

**The instructions are never copied into TCM.** They stay in phr-foundry, owned by whoever maintains the skills.
- TCM downloads a copy at a pinned commit into its data folder, and the assistant reads that copy.
- TCM never edits the text and never ships it inside the app.
- When the skill's authors improve the wording or the rules, they change phr-foundry. Each person picks the change up with **Update** in Settings, with no new TCM release.

**What the skill can do is built into TCM, in code.** Each script is replaced by a TCM ability that TCM ships and tests like any other feature:

| What the scripts did | Built into TCM as |
|---|---|
| Sign in, read and write Azure DevOps | TCM's own sign-in and Azure DevOps code |
| Draw the journeys and the mind map | `draw_journeys` and `draw_test_design`, written in Rust |
| Publish to the wiki, comment on the task | `skill_publish`, through the one audited wiki-write file |
| Create the test cases | `skill_upload`, then TCM's existing queue and upload |
| Ask the person a question | `ask_user` and the Test Case Generator screen |

**TCM's own map joins the two parts.** TCM knows, in its own code, which of its abilities takes the place of each script these skills run (section 2). Nothing extra is added to the skills in phr-foundry.
- When the assistant asks for the skill, TCM hands back the unchanged `SKILL.md`, with a short note in front of it built from that map, for example: "In TCM, don't run `scripts/flowkit.py`; call `draw_journeys`."
- The assistant follows the skill's own steps, and calls TCM wherever the skill would have run a script.

So the skill feels built into TCM:
- its steps run on TCM's own screens;
- its writes go through TCM's own sign-in and checks;
- its diagrams are drawn by TCM.

The words that drive it still belong to phr-foundry. The same skill also still works on its own in Claude Code outside TCM, with its Python scripts.

## How a person reaches it

1. **Turn it on.** Settings → General → **Experimental features**. Until this is on, nothing below shows: no screen, no Skills card, no `/tcm:` command and no skill tools.
2. **Install the skills.** The **Skills** card in Settings lists what phr-foundry offers. Installing the Test Case Generation kit downloads all three skills. Or, until they are published, point TCM at a local folder.
3. **Open the screen.** **Test Case Generator** appears in the sidebar, in the test cases group, marked Experimental. It is hidden in Basic mode. On it the person picks:
   - the feature's wiki page;
   - the PBI.
4. **Start a step from the assistant.** The screen shows the next step as a line to copy, for example `/tcm:generate-test-cases analysis`. The person pastes it into Claude Code. TCM writes that command for Claude Code when Experimental is on (section 3).
5. **Watch and answer in TCM.** While the assistant works, the screen updates:
   - the downloaded documents;
   - the journeys diagram;
   - the questions;
   - the mind map;
   - the test cases.

   When the skill needs a decision, such as "publish these pages?" or "upload these cases?", the question appears on the screen and the person answers there, not in the chat.
6. **Upload as usual.** **Send to queue** puts the generated cases into Import Test Cases for that PBI. The person reviews them and uploads them with TCM's normal upload, which creates them under the PBI's suite.

The person never runs a script, never signs in to the Azure CLI, and never handles a token. The assistant never sees the person's sign-in.

## 1. Getting the skills onto the machine

- **Where the skills live.** They are kept on phr-foundry (`hsenidBiz/phr-foundry`), the public Claude Code plugin marketplace, in a kit folder: `plugins/<kit>/skills/<skill>/`.
- **How TCM gets them.** TCM reads the marketplace list through the GitHub API. It downloads one skill folder at a pinned commit into the app's data folder (`skills/<kit>/<skill>/<commit>/`), then swaps it into place in one step. A failed download leaves the old copy as it was.
- **Updates.** "Update available" shows when that skill's own folder changed on phr-foundry. A change to another skill does not flag it.
- **Before they are published.** Until the skills are on phr-foundry, a local folder can be added as a skill source. TCM reads the folder in place and never copies or deletes it.
- **Where to manage them.** The Skills card in Settings lists, installs, updates and removes skills. It shows only while Experimental features is on.

## 2. The map between the skills and TCM

The map lives in TCM's code, not in phr-foundry. Each script these skills run needs a TCM ability written for it, so the map belongs with that code: when TCM changes, its map changes in the same release.

| Where the skill says | TCM calls instead |
|---|---|
| `scripts/workspace.py setup` | `skill_setup` |
| `scripts/workspace.py status` | `skill_status` |
| `scripts/workspace.py publish` | `skill_publish` |
| `scripts/workspace.py upload` | `skill_upload` |
| `scripts/ado.py whoami` | `get_current_pbi` |
| `scripts/ado.py wiki-page` | `get_wiki_page` |
| `scripts/workspace.py names` | `skill_names` |
| `scripts/flowkit.py` | `draw_journeys` |
| `scripts/mindkit.py` | `draw_test_design` |

The map also names the screen that hosts the skills (the Test Case Generator) and the skills `phx-test-case-generation` calls (`phx-test-analysis` and `phx-test-design`), so TCM can check they are installed too.

What TCM does with it:

- **At run time,** `get_skill` turns the map into a note placed in front of the unchanged `SKILL.md`, for example: "In TCM, don't run `scripts/flowkit.py`; call `draw_journeys`."
- **At install and at every update,** TCM checks the skill has not moved away from what TCM supports:
  - It reads the `scripts/… <command>` calls in `SKILL.md` and its reference files. A call TCM has no ability for means the skill changed in a way TCM doesn't cover yet.
  - It runs its own checks on the `example.json` files the skills ship with their drawing scripts. If TCM refuses a skill's own example, the diagram data format has changed and TCM's drawing needs updating.
- **In Settings,** the Skills card shows **Ready for TCM** (all three skills read it against the current v2 copies), or **Not ready for TCM** with the reason from those checks. A skill TCM has no map for shows that it has no TCM tools. An assistant can still read it, with a general note that lists what TCM offers.

The trade-off: connecting a new skill to TCM needs a TCM release, even when it only reuses abilities TCM already has. In return, phr-foundry carries nothing TCM-specific and nobody keeps a second file in step with TCM.

## 3. How the assistant starts it: `/tcm:generate-test-cases`

Two different things make TCM visible to Claude Code:

| What | Where it is written | What it gives |
|---|---|---|
| TCM's tool server | `~/.claude.json`, the `tcm` entry under `mcpServers` (machine-wide), or the project entry for one repository | The tools: `get_skill`, `skill_setup` and the rest |
| The slash commands | `.claude/commands/tcm/<name>.md`, machine-wide in `~/.claude/commands/tcm/` or per repository in `<repo>/.claude/commands/tcm/` | `/tcm:<name>` in the chat |

Slash commands are not in `~/.claude.json`. Claude Code turns each file in a `commands/tcm/` folder into a `/tcm:` command. That is how `/tcm:gen-tests` and `/tcm:begin-test-case-writing` appear today:

- They are defined in the `COMMANDS` list in `src-tauri/src/ai_tools.rs`, and `command_markdown` renders each one.
- `write_commands_in` (`src-tauri/src/commands/ai_tools.rs`) writes them to the folder that matches how Claude Code was registered on the AI Bridge screen.
- Each file carries TCM's "generated by Test Case Manager" marker. A file without the marker is never overwritten, and stale files of TCM's are removed.
- Switching a module runs `resync_commands` (`src-tauri/src/commands/modules.rs`), which rewrites the set.

`/tcm:generate-test-cases` is one more entry in `COMMANDS`, with these differences:

- **It follows the Experimental switch.** Turning Experimental features on writes `generate-test-cases.md`. Turning it off removes it, through the same resync.
- **Its body is short.** It tells the assistant to call `get_skill("phx-test-case-generation")`, then follow what comes back, for the step named after the command (setup, analysis, design or upload).
- **Setup takes the sorting and local-only options.** The setup step accepts `[--no-upload|--upload]` (local only on or off; both together are refused) and the sort arguments `requirement`, `solution` and `leave_out`, which name the pages that belong to each group. The setup line on the screen carries only `--no-upload` (when the workspace is local only); the sort arguments are given to the assistant in the chat.
- **The allow rules follow the switch too.** The read-only skill tools can be allowed automatically. `skill_publish` and `skill_upload` never are.

Two limits carry over from today:

- **Claude Code only.** Like the other `/tcm:` commands, the command file is written for Claude Code. Other assistants still get the tools through the tool server, but no slash command.
- **No command files from a development build.** A development build never writes them (`src-tauri/src/dev_identity.rs`).

## 4. What stays with the skills and what TCM takes over

| Part of the skills | Who does it in TCM |
|---|---|
| Reading the requirement, journeys, edge cases, questions, test design techniques, writing `test-cases.json` | The assistant, following `phx-test-analysis` and `phx-test-design` as written. It writes into a workspace folder TCM gives it: `skill-work/<feature>/` in the app's data folder. |
| `ado.py whoami` and the `az login` token | TCM's own sign-in. No Azure CLI, no token on disk, and nothing reaches the assistant. |
| `workspace.py setup`: download the Requirement and Solution pages, keep each page's version | `skill_setup`, using TCM's existing wiki reading. See below for what setup now does. |
| `workspace.py status`: the registry and the state of each stage | `skill_status` |
| `flowkit.py`: draw `journeys.svg` | `draw_journeys`, rewritten in Rust |
| `mindkit.py`: draw `test-cases.svg` and write `test-design.md` and `test-cases.md` | `draw_test_design`, rewritten in Rust |
| `workspace.py publish`: wiki pages, attachments and the task comment | `skill_publish`: a dry run first, then the person's Yes in TCM, then one audited wiki-write module |
| `workspace.py upload`: the plan, the suite, the test cases and their links | `skill_upload` turns the test cases into TCM's import JSON and puts them in the PBI's queue. TCM's existing upload creates them under the PBI's requirement suite, and the new IDs go back to the design skill. |
| The skill's chat questions, such as "Upload these? (yes / no)" | `ask_user`, which shows the question in TCM and waits for the answer there |

What setup now does:

- **Pages are sorted.** The feature's pages are sorted into requirement, solution and leave out, through the `requirement`, `solution` and `leave_out` arguments. A page the person has not sorted is listed back, and setup waits for the person to sort it. Only a top-level page whose name starts with Requirement or Solution is placed by its name; any other page waits for the person's choice, and a saved choice always wins.
- **A feature page with no content of its own works.** If the page is empty and its sub-pages are, for example, `FRD-<number>`, `SDD-<number>` and `Intake-Summary-<number>`, setup succeeds and lists the three for sorting. The rule for the `FRD-` and `SDD-` names is unchanged.
- **Nested pages at any depth** are taken in and flattened, with " - " between the names.
- **Page paths are forgiven.** A path written with dashes for spaces, with `%2D`, or ending in `.md` finds the page. A page that Azure DevOps gives no id is found by its `Feature <number>` page in the path, and the feature id from the first setup is kept.
- **Linked files are downloaded.** Attachments and repository files that a page links to are saved under `<kind>/attachments/`, and the links in the page are rewritten to point at them. See section 5.
- **Names are kept.** The person's names for the feature and its areas stay across setups, and `skill_names` (map above) gives them back.
- **Local only.** `--no-upload` marks the workspace local only: it refuses publish and upload before anything is sent to Azure DevOps, and the Test Case Generator shows a **Local only** badge. `--upload` turns it back off. Giving both is refused.

Test design follows the v2 skill: the tags `functional`, `smoke`, `regression` and `To Be Automated`, "Not automated." where a case is not automated, a requirement trace on each case, and full titles in the form "Feature | Area | Verify …". `skill_upload` and **Send to queue** use that full title, the case's own tags, `RTM/<uac>` and the common tags. The answer names the common tags and lists notes, including a Module mismatch note.

The result:

- no Python;
- no `az login`;
- no personal access token;
- every write to Azure DevOps goes through TCM.

## 5. Safety rules that come with it

- **Wiki writes.** Updating a wiki page or adding an attachment needs an HTTP PUT. TCM has only sent GET, POST and PATCH until now. The PUTs live in one audited file, `src-tauri/src/ado/wiki_write.rs`, and a suite test fails the build if PUT appears anywhere else. This is the same pattern as the single DELETE in `ado/deletion.rs`.
- **Nothing is overwritten unseen.** A wiki page that changed since it was read is never overwritten ("changed on the wiki since it was read"). The feature page and the Requirement and Solution pages are never written.
- **Dry run first.** Every publish and every upload is shown before anything is sent, and the Yes is given in TCM, not typed in the chat.
- **Linked files are downloaded with GET only.** The files a page links to (attachments and repository files) go only under `<kind>/attachments/` in the workspace, are read with GET, and are never run. A link that climbs out of that folder, has a backslash or has control characters is not downloaded; setup leaves a note instead.
- **Local only is checked first.** A local-only workspace refuses publish and upload before any request is made to Azure DevOps.
- **Skill files are data.** TCM never runs a script from a skill and never loads HTML or script from GitHub.

## 6. Compared with Playwright

**Alike:** in both, TCM uses something maintained in another repository. TCM supplies the plumbing (sign-in, Azure DevOps, the queue and the upload) rather than copying the logic.

**Different:**

| | Playwright | Test Case Generation skills |
|---|---|---|
| When it arrives | The rules snapshot is copied into TCM at release time (the `pw-rules` refresh in the release script). The Runner reads the person's own clone of the test repository. | Fetched at run time from phr-foundry, one skill at a time |
| How a change reaches people | With the next TCM release | A change to a skill's wording or rules reaches everyone without a TCM release, through "Update available" |
| What still needs a TCM release | Any rules change | A skill that needs a tool TCM doesn't have yet. A change to the diagram data formats, because the drawing lives in TCM's Rust. |

The cost of TCM drawing the diagrams is two copies of the drawing logic:

- The Python scripts stay for people who run the skills in Claude Code outside TCM.
- The Rust port is checked byte for byte against what those scripts produce.
- TCM checks each skill's own `example.json` files at install and update, so a change to the data format shows as **Not ready for TCM** instead of a wrong drawing.

## 7. What has to happen outside TCM

The three skills have to be published to phr-foundry as a kit, for example `qa-kit`, exactly as they are: nothing TCM-specific is added to them. That is a change in the phr-foundry repository, for its maintainer. Until then, TCM can use them from a local folder.

One thing to fix in the copy that gets published: the zip of the v2 skills holds `scripts/__pycache__/workspace.cpython-314.pyc`. A compiled cache file does not belong in the kit, so it should not be published to phr-foundry. TCM's own test copies leave it out.
