# Skill Finder: profile-based Claude Code skill installs from TCM

## Context

TCM's skills work so far installs skills into TCM's own library, for skills TCM runs itself. Most phr-foundry kits aren't that kind: dev-kit, ba-kit, dba-kit and org-standards are Claude Code plugins that a developer, BA or DBA uses in Claude Code and the VS Code extension. Today a new joiner has to read phr-foundry's README to learn which kits match their role, then type `claude plugin` commands by hand.

The owner wants a **Skill Finder** screen in TCM:
- **Pick a profile** (Developer, Business Analyst, DBA, QA).
- **See every skill** with a plain description of what it does, marked **Recommended** for the chosen profile.
- **"Add recommended skills"** installs the profile's whole set in one go.
- **Any other skill** can still be added on its own.
- **Owner's picks:** a short section of other plugins the owner has found useful: superpowers, ui-ux-pro-max and unslop.

**Owner rulings (2026-12-09):**
- Skills install into **Claude Code**, as plugins through the `claude` CLI. TCM's own library and Skills card stay as they are, for skills TCM runs.
- **The profile → recommended table is built into TCM.** It copies the README's mapping and adds QA. A change needs a TCM release, the same trade-off as dropping tcm.json.
- **Owner's picks:**
  - superpowers: in Anthropic's official marketplace `claude-plugins-official`;
  - ui-ux-pro-max: `nextlevelbuilder/ui-ux-pro-max-skill`;
  - unslop: `heydamir/unslop`.
- **Behind Experimental:** shows only with Experimental on and Basic mode off.

**Facts that shape the design:**
- **phr-foundry** (main, last commit 2026-10-07) has no machine-readable roles.
  - Its `marketplace.json` entries hold only `name`, `source` and `description`.
  - It has 4 kits and 8 skills, at `plugins/<kit>/skills/<skill>/SKILL.md`.
  - Claude Code installs **per kit (plugin), not per skill**, so the screen lists skills grouped under their kit, and Add works on the kit.
- **TCM never writes Claude Code plugin settings today.** Its only writes into `~/.claude` are the `tcm` MCP entry, the `tcm:*` commands, agents and allow rules (`src-tauri/src/ai_tools.rs`, `commands/ai_tools.rs`).
- **A development build refuses AI-tool setting changes:** `dev_identity.rs` `AI_TOOLS_REFUSED`, `not_in_dev()` (`commands/ai_tools.rs:579`). The finder must obey it.
- **The listing already exists.** `skills/source.rs` reads phr-foundry's head commit, tree and marketplace.json. Skill descriptions are `None` for skills that aren't installed (`source.rs:248`), so the finder fetches each `SKILL.md` front matter.

## Approach

### The catalogue, built into TCM: `src-tauri/src/skill_finder/catalogue.rs`
- **Profiles:**
  - **Developer:** org-standards, dev-kit, dba-kit.
  - **Business Analyst:** org-standards, ba-kit.
  - **DBA:** org-standards, dba-kit.
  - **QA:** org-standards, plus the test case generation kit once it's published in phr-foundry. Until then its row reads "Not on phr-foundry yet". It is never a dead button.
- **Owner's picks:** `{ name, marketplace (owner/repo or "claude-plugins-official"), plugin, blurb }`. These are curated sentences, so the screen has a description without fetching anything.
- **Sources:** marketplace ids are fixed strings in the catalogue, never taken from fetched text. The Claude Code commands only ever name these marketplaces.

### Reading phr-foundry
- **Reuse `skills::source::GithubFoundry`.** Add `describe(listing) -> Vec<KitSkills>`, which fetches each `SKILL.md` raw at the listing's commit, capped at 64 KiB each, and parses the front matter with the existing `skills/skill_md.rs`.
- **Each skill row shows its kit, its name and the description's first sentence.** A "More" disclosure shows the full description. Text is rendered as text only, never HTML.
- **Kit description:** from marketplace.json.
- **Caching:** the finder listing (kits, skills and descriptions) goes in the Rust session cache. Key `skill_finder_listing()`, TTL 1 h, both in `cache/keys.rs`. Refresh forces a re-read.

### Installing into Claude Code: `src-tauri/src/skill_finder/claude_plugins.rs`
- **Through the `claude` CLI only, never by editing Claude Code's files or settings.** Each command is a one-shot subprocess. These commands come from code.claude.com/docs/en/plugins/cli-reference:
  - `claude plugin marketplace list --json` / `claude plugin list --json`: what's known and installed. These are the documented read path. The `~/.claude/plugins/*.json` records aren't a stable interface, so TCM doesn't read them.
  - `claude plugin marketplace add <owner/repo> --scope user --json`, only when the marketplace isn't known yet;
  - `claude plugin install <plugin>@<marketplace> --scope user --json`;
  - `claude plugin uninstall <plugin>@<marketplace> --scope user --json`.
- **Reading the answer:** `--json` prints one object on the last line of stdout (`outcome` ok/failed, `message`, `failureCode`). Parse only that line, and treat `already_in_goal_state` as success.
- **Version floor:** `--json` needs Claude Code 2.1.287 or later for the marketplace commands. Read `claude --version` first. Below the floor, the screen says "Update Claude Code to add skills from here" and disables Add.
- **Never pass `-y` or `--accept-command`.** A plugin whose marketplace entry runs its own install command asks `Run this command now?`, and without a terminal the CLI refuses with exit 1. TCM shows that refusal as "This plugin runs its own install command; add it from a terminal with `claude plugin install …`", with a copy button. None of today's catalogue entries are command-source plugins, so this is a guard for later additions.
- **Already-open sessions:** the footer note says open Claude Code sessions need `/reload-plugins`, or a new session. The VS Code extension shares the same plugin state.
- **Finding `claude`:** the same way `ai_tools` finds it for `mcp_add_args`. If there is no `claude`, the screen says "Claude Code isn't installed on this computer" and every Add is disabled.
- **Guards:**
  - `not_in_dev()` refuses every write in a development build;
  - `experimental::require()` gates every command;
  - one install at a time (a claim, like `skills/install.rs`);
  - argument strings come from the catalogue, so nothing is a shell string and nothing is assembled from fetched text;
  - user-facing errors are sentences, with raw stderr sent to `applog` only.
- **Add recommended** runs the profile's kits in order: marketplace once, then each kit not yet installed. It reports per kit, with a partial result if one fails.

### Commands: `src-tauri/src/commands/skill_finder.rs`
- `skill_finder_list(refresh) -> FinderListing { kits: Vec<KitRow>, picks: Vec<PickRow>, profiles, claude: ClaudeState }`
  - `KitRow { marketplace, kit, description, skills: Vec<{name, summary, description}>, installed, recommended_for: Vec<Profile> }`
- `skill_finder_install(marketplace, plugin) -> InstallOutcome`
- `skill_finder_install_profile(profile) -> Vec<InstallOutcome>`
- `skill_finder_uninstall(marketplace, plugin)`
- **Bindings:** regenerated with `cargo test --test bindings`.

### The screen: `src/screens/SkillFinder/`
- **Registration:**
  - Section `skill-finder` in the "advanced" (Tools) group of `Sidebar.tsx`;
  - `navGlyphs.tsx`, plus tone and hover CSS in `index.css`;
  - `TITLES` in `app/titles.ts`;
  - `SECTIONS` in `lib/prefs.ts`;
  - `lazyScreens.ts` and `CaseScreens.tsx`;
  - `EXPERIMENTAL_SECTIONS` in `lib/experimental.ts`.
- **Layout:**
  - **Top:** a profile picker, a segmented control for Developer, Business Analyst, DBA and QA. The choice is remembered in prefs.
  - **"Add recommended skills (N)":** the primary button. It shows "All recommended skills are added" when nothing is left.
  - **"phr-foundry" section:** one card per kit. Each card shows:
    - the kit name, description and Recommended badge;
    - its skills with a one-line summary each, and "More" for the full text;
    - an Add or Remove button, or "Added".
  - **"Also worth a look" section:** the owner's picks, as the same cards with their blurbs.
  - **Footer note:** "Skills install into Claude Code for your user. Start a new Claude Code session, or run /reload-plugins in an open one, to use them."
- **Reuse:**
  - `SkillItem`-style rows;
  - icons from `lib/actionIcons.ts` (`IconDownload`, `IconRemove`, `IconRefresh`);
  - TanStack queries (`persistentQuery` where the Skills card's pattern fits);
  - toasts from `lib/toast`;
  - theme tokens only.
- **No button label ends in "…".**
- **Confirm before install:** a confirm dialog names what will be added (kits, marketplace and source repo), because a plugin can run code in Claude Code. Remove gets its own confirm.

## Critical files
- **New Rust:**
  - `src-tauri/src/skill_finder/{mod,catalogue,listing,claude_plugins}.rs`
  - `src-tauri/src/commands/skill_finder.rs`
  - tests under `src-tauri/tests/suite/skill_finder*.rs`, with their `mod` lines
- **Touched Rust:**
  - `src-tauri/src/lib.rs` (registration)
  - `cache/keys.rs`
  - `skills/source.rs` (`describe`)
- **New webview:**
  - `src/screens/SkillFinder/{index,KitCard,ProfilePicker}.tsx`
  - tests in `tests/screens/SkillFinder*.test.tsx`
- **Touched webview:** the registration files listed above, plus `src/bindings.ts` (generated).
- **Docs:**
  - `docs/superpowers/specs/2026-12-09-skill-finder-design.md` (this plan, committed)
  - the plan `docs/superpowers/plans/2026-12-09-skill-finder.md`
  - `docs/backlog.html`
  - an end-user changelog line

## Order
1. **After the current skills plan.** Phase 2 is in progress, then Phases 3 and 4. The finder is its own small plan, run the same way: Sonnet implements, Opus reviews, then a beta.
2. **Unless the owner says to slot it in sooner:** it touches different files from Phase 2 (only `skills/source.rs`), so it could run between Phase 2 and Phase 3.

## Verification
- **Rust suite:**
  - **Catalogue:** every profile names only kits in the catalogue, and the picks have fixed marketplaces.
  - **`describe`:** works on a loopback GitHub, refuses an oversized SKILL.md, and handles a missing front matter.
  - **Install planning:** "Add recommended" skips installed kits and adds a marketplace once.
  - **Command arguments** come only from catalogue strings.
  - **Development build:** every write is refused.
  - **Experimental off:** every command is refused.
  - **No `claude` on PATH:** gives the "not installed" state.
  - **Install** runs against a fake `claude` executable written by the test, which records its arguments and returns chosen exit codes.
- **vitest:**
  - switching profile changes the Recommended badges and the button count;
  - Add and Remove show the confirm dialog;
  - the Claude-missing state disables Add;
  - the screen is hidden with Experimental off or in Basic mode;
  - `ui-consistency.test.ts` stays green.
- **By hand, on the installed beta** (a dev build refuses writes):
  - pick Developer, then Add recommended;
  - `claude plugin list` shows dev-kit, dba-kit and org-standards;
  - a new Claude Code session has the skills;
  - Remove one, and it's gone;
  - add superpowers from "Also worth a look".
