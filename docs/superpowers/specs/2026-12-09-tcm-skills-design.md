# Skills in TCM: Experimental mode, the skill library, and the Test Case Generator

> **Amendment, 9 December 2026 (owner decision): `tcm.json` is dropped.** The script-to-tool map is built into TCM, keyed by skill name, for the three Test Case Generation skills. At install and update TCM checks for drift: a `scripts/… <command>` call in `SKILL.md` or its references that TCM has no ability for, or a skill's own `example.json` that TCM's drawing checks refuse. The Skills card shows Ready for TCM, or Not ready for TCM with the reason. Skills TCM has no map for get a general note listing TCM's tools. Nothing TCM-specific is added to phr-foundry. Trade-off accepted: connecting a new skill needs a TCM release. Every mention of `tcm.json` below (the manifest, `replaces`, `ui`, `formats`, the "Not mapped" label, and Phase 4's proposed manifest) is superseded by this note.

## Context

TCM will carry **skills**: instruction packs that an AI assistant runs, published on a public GitHub repo. That repo is `hsenidBiz/phr-foundry`, a Claude Code plugin marketplace: `.claude-plugin/marketplace.json`, then `plugins/<kit>/skills/<skill>/SKILL.md`.

**The first set** is test case generation:
- `phx-test-analysis`: user journeys and questions;
- `phx-test-design`: test cases and a mind map;
- `phx-test-case-generation`: the orchestrator. It sets up a workspace from a wiki page, publishes to the wiki, comments on the task, and creates test cases under the PBI.

**What TCM should do with them:**
- **Run them inside TCM.** A new Test Case Generator screen, behind a new Experimental switch in Settings.
- **Map each skill's needs onto TCM's own functions and UI.** PBI, wiki and test case lookups, the queue, review and confirm steps, and the diagram should all go through TCM, so the skill works as if it were built into TCM.
- **Let an assistant compose a preview page.** Built from TCM's own building blocks, it shows how a skill would look once it is integrated.

**Owner rulings (2026-12-09):**
- Wiki publishing and task comments are in version 1.
- TCM draws the diagrams. The skill hands over the data and TCM renders it.
- The tool map lives in phr-foundry, next to each skill.
- "UI in the map" means two things:
  - skill steps (fetched documents, review, yes/no, diagram, generated cases) are shown in TCM screens;
  - an assistant can build a preview page in TCM from building blocks, to see the integrated skill.
- **The Test Case Generator is a normal screen, built in code** like any other TCM screen, for the test case generation skills.
- **Assistant-built preview pages are a general tool for ANY future skill.** Someone writes a new skill, an assistant builds a preview page for it, and TCM shows how the skill would look integrated, as an experiment. A preview is not how a skill ships: a skill worth keeping gets a coded screen, as the Test Case Generator does.

## My view

The idea fits TCM well, because most of what the orchestrator does already exists here:

| Orchestrator piece (`workspace.py` / `ado.py`) | In TCM |
|---|---|
| Sign-in through `az login` and a token | TCM's own Entra sign-in. Rust owns the token, and no token reaches the assistant. This is safer than the skill's way. |
| Download the requirement and solution pages | `get_wiki_page` / `search_wiki` already read the wiki |
| Find or create the requirement-based suite, create cases linked to the PBI, priority and tags | TCM's upload queue already does this, with review before upload |
| Module and pre-conditions fields | Already handled by TCM's field rules |
| Draw the diagrams (`flowkit.py`, `mindkit.py`) | New: TCM renders them |
| Publish wiki pages and attachments, comment on the task | New: one audited write module |

**What stays as published:** the two working skills, analysis and design. They read and write local files only. TCM replaces the orchestrator's scripts with its own tools, through the tool map.

**Risks:**
1. **Wiki writes break TCM's "GET/POST/PATCH only" rule.**
   - A wiki page create or update and a wiki attachment are PUTs.
   - This is handled the way DELETE is: one audited module, `ado/wiki_write.rs`, and a suite test that fails the build on PUT anywhere else.
   - Every write is shown as a dry run first, and nothing is sent without the person's yes in TCM.
2. **`mindkit.py` writes more than the picture.** It also writes `test-design.md` and `test-cases.md` from `test-cases.json`. So "TCM draws it" means TCM renders those two pages from the JSON too.
   - The layout formats (`flowkit` `example.json`, `mindkit` `example.json`) become a contract between phr-foundry and TCM, versioned in `tcm.json`.
   - TCM's renderer is then the one used inside TCM. The Python scripts stay the source for people who run the skills in Claude Code outside TCM, so there are two drawers. That is the trade you chose.
3. **Assistant-built pages must not become arbitrary code in the app.** A preview page is a declarative JSON spec that names TCM's own building blocks and binds them to data. TCM never loads HTML or script from an assistant or from GitHub. This keeps CSP, theming and the UI consistency gate intact.
4. **The skills are not in phr-foundry yet.** A new kit (suggested name `qa-kit`) with the three skills and their `tcm.json` files has to be published there. That is a change in another repo, for you or its maintainer.

## Approach (phased; each phase ships as a beta)

### Phase 1: Experimental switch and the skill library
- **The switch:** `AppSettings.experimental: bool`.
  - Add it in `src-tauri/src/app_settings.rs`, add `set_experimental` in `commands/app_settings.rs` and register it in `lib.rs`.
  - In Settings → General, an "Experimental features" row with a switch.
  - A small store, modelled on `src/lib/appSimpleMode.ts`. `sectionShown()` in `src/lib/modules.ts` hides experimental sections while it is off. Experimental screens stay hidden in Basic mode.
- **The skill library:** `src-tauri/src/skills/`, one job per file.
  - `source.rs` reads `marketplace.json` and each kit's skills at a pinned commit of `hsenidBiz/phr-foundry`.
    - It uses the GitHub tree API, with `raw.githubusercontent.com` as the fallback.
    - It uses the shared `ado::http_client()`. No `reqwest::Client::new()`: `tests/suite/ado_network.rs` checks for it.
  - `install.rs` downloads one skill folder into `app_local_data_dir()/skills/<kit>/<skill>/<commit>/`, then swaps it in atomically.
    - It follows `guide.rs`: the size cap, the temp dir, and `safe_entry` / `unpack`-style path checks for every file path. Lift those two helpers into a shared `fs_safe.rs` rather than copy them.
  - `manifest.rs` parses `tcm.json` (below) and refuses a skill that asks for a capability TCM doesn't offer.
  - Updates: "Update available" when phr-foundry's head commit for the skill changed, the same pattern as Update Guide.
  - User-facing network errors are sentences, with the raw error logged through `applog` (rule in `ado/transport.rs`).
- **Skills card** under Experimental: list, install, update, remove, and show which TCM functions each skill uses.

### Phase 2: the skill runtime (tool map, TCM tools, UI steps)
- **`tcm.json`**, next to `SKILL.md` in phr-foundry:

  ```json
  {
    "schema": 1,
    "skill": "phx-test-case-generation",
    "screen": "test-case-generator",
    "uses": ["phx-test-analysis", "phx-test-design"],
    "replaces": {
      "scripts/workspace.py setup": "skill_setup",
      "scripts/workspace.py status": "skill_status",
      "scripts/workspace.py publish": "skill_publish",
      "scripts/workspace.py upload": "skill_upload",
      "scripts/ado.py whoami": "get_current_pbi",
      "scripts/flowkit.py": "draw_journeys",
      "scripts/mindkit.py": "draw_test_design"
    },
    "ui": {
      "review": "review_panel",
      "confirm": "confirm_dialog",
      "documents": "document_viewer",
      "diagram": "diagram_area",
      "cases": "case_list"
    },
    "formats": { "journeys": 1, "test_design": 1 }
  }
  ```

  - `screen` names a coded TCM screen that hosts the skill. Here that is the Test Case Generator.
  - A skill with no coded screen leaves `screen` out. It can still be run with the TCM tools, and given an experimental preview page (Phase 4).
  - `ui` says which TCM UI steps stand in for the skill's chat questions: the hosting screen's panels, or blocks on a preview page.

- **How the assistant gets the skill.**
  - TCM registers a `/tcm:generate-test-cases` command, through the existing `COMMANDS` array in `src-tauri/src/ai_tools.rs` and `write_commands_in`.
  - New MCP tool `get_skill(name)`: returns `SKILL.md` and its references from the installed copy, with a short TCM preamble generated from `replaces`. The preamble says: "In TCM, do not run these scripts; call these tools instead". The skill text itself is never edited.
- **New MCP tools.** Add them to `mcp/catalogue.rs` and `mcp/dispatch.rs`, with routes in `ai_bridge/` (a new `skill_routes.rs`), gated by `experimental` through `ai_tools.rs` (`module_of_tool` / `effective_disabled_for`) and `module_of_route`:
  - `skill_setup(wiki_page)`: makes the workspace folder under `app_local_data_dir()/skill-work/<feature>/` and downloads the Requirement and Solution sub-pages, using the existing wiki read code.
    - It keeps each page's version (eTag) in a registry.
    - It follows `references/wiki-layout.md`: name matching, the requirement-only mode, the "link on the way down" rules.
  - `skill_status`: the state of the stages (pending / drafted / published / stale; upload pending / stale / done), as in `references/registry.md`.
  - `draw_journeys(json)` / `draw_test_design(json)`: TCM validates the layout JSON, renders the SVG, and for the design writes `test-design.md` and `test-cases.md`. Validation errors come back to the assistant in `flowkit`'s style ("fix every error and warning").
  - `skill_publish(stage, task?)`: returns a dry run first. The person's yes is given in TCM's `confirm_dialog`, not in the chat. Then the attachments, the pages and the task comment go out through `ado/wiki_write.rs`.
  - `skill_upload(pbi)`: turns `test-design/test-cases.json` into TCM's import JSON (`import_parser` format, with priority, tags, pre-conditions and steps) and adds it to the queue of that PBI.
    - It goes through the existing watched-file path (`.test-cases` / `useIntakeWatch`), or through a new direct "add to queue" route.
    - The person reviews and uploads with TCM's own upload, which already finds or creates the requirement-based suite and links each case.
    - The ADO ids are then handed back, as `ado_ids_text`, for the design skill's `update` run.
  - `ask_user(kind, payload)`: shows a review or confirm step in the Test Case Generator. It blocks until the person answers there, or until a timeout, and returns the answer.
- **Wiki write module.** `src-tauri/src/ado/wiki_write.rs` holds the only PUTs: a page create or update, with `If-Match` taken from the version read, and an attachment upload. It also holds the work item comment POST. Check each endpoint and api-version on Microsoft Learn before coding.
  - It refuses a page whose version moved: "changed on the wiki since it was read".
  - It never writes the feature page, or the requirement and solution pages.
  - A new suite test, modelled on `tests/suite/ado.rs`, fails the build on `Method::PUT` / `.put(` outside this file. CLAUDE.md and the README security model get one line each, beside the DELETE exception.

### Phase 3: the Test Case Generator screen
This is a normal screen, written in code with TCM's existing components. It does not use the Phase 4 preview blocks.
- **Registering the screen:** `test-case-generator`, in the `cases` group, behind Experimental. It is registered in the places the exploration listed:
  - `Section` and `CASE_ITEMS` in `src/components/Sidebar.tsx`;
  - `navGlyphs.tsx`;
  - `TITLES` and an "Experimental" pill in `TITLE_NOTES` (`src/app/titles.ts`);
  - `SECTIONS` in `src/lib/prefs.ts`;
  - `lazyScreens.ts` and `CaseScreens.tsx`;
  - the gate in `sectionShown()`.
- **What the screen holds:**
  - feature page and PBI pickers (reuse the existing PBI picker and wiki search);
  - the stage table, from `skill_status`;
  - **Documents:** the downloaded requirement and solution pages, read-only;
  - **Analysis:** the journeys diagram, the edge cases, and questions and answers;
  - **Design:** the mind map, and the cases in a list that looks like View Test Cases (reuse its row components);
  - the review and confirm panels raised by `ask_user` and `skill_publish`;
  - a "Send to queue" step that hands over to Import Test Cases.
  - The person starts each step by asking the assistant, and the screen offers a copyable `/tcm:generate-test-cases <step>` line.
- **Updates from the assistant:** a new backend event, `SkillWorkspaceChanged`, defined in `events.rs` and registered in `lib.rs`, so the screen refreshes as the assistant works. This is the same pattern as `AutorunScriptsChanged`.

### Phase 4: assistant-composed preview pages, for any skill
- **Why:** someone writes a new skill, and before anyone builds a screen for it, an assistant can show how it would look and work inside TCM. This works for any skill, installed from phr-foundry or from a local folder. It is an experiment, never how a skill ships.
- **The page format:** `define_skill_page(spec)`, an MCP tool, experimental only. The spec is JSON: a list of sections, each one block from a fixed catalogue bound to a data source. Blocks:
  - `document_viewer`
  - `file_picker`
  - `diagram_area`
  - `case_list`
  - `question_list`
  - `stage_table`
  - `review_panel`
  - `confirm_dialog`
  - `markdown`

  A data source is a workspace file, a tool result, or a stand-in value.
- **Where it shows:** TCM validates the spec (`skills/page_spec.rs`) and shows it under Experimental → Skill previews. Each block is drawn by a TCM React component that uses theme tokens and the `actionIcons` vocabulary.
- **A conversion command:** `/tcm:convert-skill <skill>` tells an assistant to read a skill, propose its `tcm.json` (`replaces`, `ui`), and build a preview page with `define_skill_page`. The person can then look at it in TCM and copy the `tcm.json` into phr-foundry.
- **What a page can't do:** a preview page can't call anything a skill can't. Blocks only read data or raise `ask_user`.

## Critical files (by phase)
- **Settings:**
  - `src-tauri/src/app_settings.rs`
  - `src-tauri/src/commands/app_settings.rs`
  - `src/screens/Settings.tsx`
  - `src/lib/modules.ts`
  - a new `src/lib/experimental.ts`
- **Library:**
  - new `src-tauri/src/skills/{source,install,manifest,page_spec}.rs`
  - a shared `fs_safe.rs`, lifted from `src-tauri/src/guide.rs`
  - cache keys in `src-tauri/src/cache/keys.rs`, if listings are cached
- **Tools:**
  - `src-tauri/src/mcp/catalogue.rs`
  - `src-tauri/src/mcp/dispatch.rs`
  - a new `src-tauri/src/ai_bridge/skill_routes.rs`
  - `src-tauri/src/ai_tools.rs` (gating, plus the new commands in `COMMANDS`)
  - `src/lib/mcpTools.ts` (TS mirror)
- **Writes:**
  - a new `src-tauri/src/ado/wiki_write.rs`
  - a new `src-tauri/tests/suite/ado_put.rs`
  - `CLAUDE.md` and `README.md` security lines
- **Drawing:** a new `src-tauri/src/skills/draw/` (journeys, mind map, and the two markdown pages from `test-cases.json`), ported from the two published scripts' rules and checked against their `example.json` files.
- **Screen:** a new `src/screens/TestCaseGenerator/`, plus the registration files listed in Phase 3.
- **Events:** `src-tauri/src/events.rs`, `src-tauri/src/lib.rs`, `src/app/useBackendEvents.ts`.

## Verification
- **Rust suite** (`cd src-tauri && cargo test --tests`; new modules under `tests/suite/` with `mod` lines):
  - manifest parsing refuses an unknown capability;
  - path checks refuse `..` and absolute entries;
  - install and update swap atomically;
  - the gating hides every skill tool while Experimental is off;
  - `wiki_write` refuses a changed page version and the protected pages;
  - the PUT tripwire;
  - the drawing output for both `example.json` files is checked against expected SVG and pages;
  - the `test-cases.json` → import JSON mapping keeps title, priority, tags, pre-conditions and steps.
- **vitest** (`npm test`) and `npx tsc --noEmit`:
  - the Experimental switch shows and hides the section;
  - Basic mode hides it;
  - the screen's stage table, review and confirm panels;
  - each preview block renders from a spec;
  - `tests/ui-consistency.test.ts` stays green.
- **Bindings:** run `cargo test --test bindings`, then check `src/bindings.ts` is regenerated and committed.
- **By hand, on a real feature page** (needs the kit published in phr-foundry):
  - install the skills;
  - `setup` downloads the documents into the Documents panel;
  - the analysis draws the journeys in TCM;
  - publish shows a dry run, and after Yes the pages appear on the wiki with the attachments;
  - the design draws the mind map;
  - "Send to queue" puts the cases into Import Test Cases, and uploading them creates them under the PBI's suite;
  - the ids flow back into the design;
  - the task gets its comment.
- **How Docs:** How To Use covers the new screen only once it leaves Experimental.

## Order of work
Phase 1 → Phase 2 (the runtime and wiki writes) → Phase 3 (the screen) → Phase 4 (previews). Each phase gets a design doc and a plan per CLAUDE.md, Sonnet implements, Opus reviews, and a beta ships after each. Phase 1 can start right away. Phases 2 to 3 need the `qa-kit` folder, with `tcm.json`, published in phr-foundry, or a local folder TCM can point at while it isn't.

## Shared interfaces (binding across the four phase plans)

These names are fixed so the four plans agree. A plan may add to them, never rename them.

- **Setting.** `AppSettings.experimental: bool` (default false), saved in `app-settings.json`. Command `set_experimental(on: bool) -> Result<(), String>`. Rust read helper `crate::experimental::on() -> bool` (reads `app_settings::current()`).
- **Webview gate.** `src/lib/experimental.ts` exports `useExperimental(): boolean`, `isExperimental(): boolean` and `EXPERIMENTAL_SECTIONS: readonly Section[]`. `sectionShown()` hides every section in `EXPERIMENTAL_SECTIONS` while Experimental is off or Basic mode is on.
- **Section ids.** `test-case-generator` (Phase 3) and `skill-previews` (Phase 4).
- **Skill library (Phase 1).** Rust module `src-tauri/src/skills/`. `skills::root(app) -> PathBuf` is `app_local_data_dir()/skills`. Record `InstalledSkill { kit: String, name: String, source: SkillSource, commit: Option<String>, dir: PathBuf, manifest: Option<SkillManifest> }`, with `SkillSource::{Foundry, LocalFolder}`. Lookup `skills::installed(app, name: &str) -> Option<InstalledSkill>`; listing `skills::list_installed(app) -> Vec<InstalledSkill>`. A local folder can be added as a skill source while the kit is not yet on phr-foundry.
- **Manifest.** `skills::manifest::SkillManifest { schema: u32, skill: String, screen: Option<String>, uses: Vec<String>, replaces: BTreeMap<String, String>, ui: BTreeMap<String, String>, formats: BTreeMap<String, u32> }`, parsed from `tcm.json`. `skills::manifest::KNOWN_TOOLS` and `KNOWN_UI_BLOCKS` are the capability lists a manifest is checked against.
- **MCP gating.** Every skill tool belongs to one experimental tool group in `ai_tools.rs` (`EXPERIMENTAL_TOOLS`), hidden from `tools/list` and refused at call time while Experimental is off. Routes under `/skills/` are gated the same way in `module_of_route`.
- **Skill tools (Phase 2).** `get_skill`, `skill_setup`, `skill_status`, `draw_journeys`, `draw_test_design`, `skill_publish`, `skill_upload`, `ask_user`. **Phase 4:** `define_skill_page`.
- **Workspace (Phase 2).** `app_local_data_dir()/skill-work/<feature-slug>/`, the registry `phx-test-case-generation.json` in it, with the layout in the skill's `references/registry.md`.
- **Events.** `SkillWorkspaceChanged { feature: String }` (Phase 2/3), `SkillAskChanged` (Phase 2/3, a pending `ask_user` question appeared or was answered), `SkillPageChanged { id: String }` (Phase 4).
- **Wiki writes (Phase 2).** `src-tauri/src/ado/wiki_write.rs` is the only file that sends PUT. `tests/suite/ado_put.rs` enforces it.
- **The skill files** for reference live in the owner's zip, unpacked for planners at the scratchpad path given in each brief. They are not committed to TCM.
