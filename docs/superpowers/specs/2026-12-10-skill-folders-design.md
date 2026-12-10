# Skill folders: the generation skill only where it is set up (design)

Date: 2026-12-10. Status: approved by the owner, 2026-12-10.

## Intent

The owner's words: "the skill should only be available in select folders rather than being available across the whole machine. The skill should be restricted to the folder it is set in." It should work like Working Repositories: a list of folders, each with its own switch.

Today `/tcm:generate-test-cases` (and the coming `/tcm:convert-skill`) is written with the other `tcm:*` commands. That means it lands in `~/.claude/commands/tcm/` when TCM registers machine-wide, and the skill tools (`get_skill`, the asking tools, the workspace and page tools) answer in every folder where the `tcm` server runs.

## Goals

- **The skill folders list.** It lives in Settings, in the Skills card (Experimental only), and works like Working Repositories:
  - Add folder (a folder picker) and Remove, plus a switch per folder.
  - The Test Case Generator shows "Set up for: <folder names>", or "No skill folder yet" with a button that opens Settings at the card.
- **Commands only in skill folders.** The skill commands (`generate-test-cases`, `convert-skill`) are written only into `<folder>/.claude/commands/tcm/` of each switched-on skill folder:
  - never into `~/.claude/commands/tcm/`;
  - never into a working repository that is not also a skill folder.
  - Switching a folder off, or removing it, deletes only TCM's own command files there.
  - The next register removes the old machine-wide copy (TCM's own file only).
- **TCM's tools in each skill folder.** Each skill folder gets TCM's tools registered for Claude Code in local scope, the way per-repository registration already works (`register_claude_code_in`), so the command has its tools there even on a machine that registers per repository.
- **The tools themselves are folder-bound, not just the command.**
  - The `tcm` connector already names its caller to the app on every call. It will also send the folder it was started in.
  - The app's tool policy hides the skill tools unless that folder is a switched-on skill folder or inside one.
  - A call from anywhere else gets: "The test case generation skill is set up for chosen folders only. Add this folder in Settings → Skills → Skill folders." The folder path is never logged or shown in the reply.
- **TCM's own screen keeps working.** The Test Case Generator screen in TCM (setup, publish, the answer panel) is not an assistant and needs no folder.

## Non-goals

- Feature workspaces stay in TCM's data folder; they do not move into the skill folder (owner's pick).
- The other `tcm:*` commands and TCM's other tools keep today's registration (repository or machine-wide).
- No change to the skills or to how they are installed.

## Constraints

- **Development builds.** A development build refuses every change to AI-tool settings (`dev_identity.rs`), and that includes skill folders.
- **Where the list lives.** The list is kept on the Rust side, in the app's data folder through the existing persistence, because the tool policy reads it. A key in `localStorage` is not enough.
- **Experimental gating.** Every new command calls `experimental::require()`.
- **Bindings** are generated, never hand-edited.
- **Errors and logs.** Messages name no path. Failures say "Settings → Logs has the details". The connector's folder is never logged.
- **UI rules.** Theme tokens only, icons from `actionIcons.ts`, and no label ending in "…".

## Approaches

1. **A skill folders list, with both the command and the tools folder-bound (chosen).** This is the only option that matches "restricted to the folder it is set in": a copied command file elsewhere still finds no tools.
2. **Write the command only into skill folders, and leave the tools everywhere.** Simpler, but the skill still runs from any folder where an assistant calls `get_skill`. Rejected.
3. **Reuse Working Repositories with a "skills" switch.** This mixes two lists with different jobs: a skill folder does not need `.test-cases`, and a repository may not want the skill. Rejected; the list UI pattern is reused instead.

## Left to the builder

- **Verify the connector's starting folder** for both Claude Code in a terminal and the VS Code extension (Claude Code starts a stdio server in the project folder). If one client doesn't, fall back to the `roots` the client offers, and say so in the plan.
- **Other AI tools.** Which ones get the skill command follows which ones get commands today.
- **What "inside one" means.** Path comparison is case-insensitive and normalises slashes on Windows (`samePath` in `src/lib/workingDir.ts` is the webview twin of it).
