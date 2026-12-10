# Skill Finder Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An Experimental "Skill Finder" screen in TCM that adds phr-foundry kits and the owner's picks to Claude Code at user scope, through the `claude` CLI. It has a profile picker, Recommended badges and "Add recommended skills".

**Architecture:** Rust owns everything that fetches or runs.
- A built-in catalogue (`skill_finder/catalogue.rs`) is the only source of marketplace names, repos, plugin names and the profile table.
- phr-foundry's kit and skill text is read through the existing `skills::source` reader and kept in the session cache for 1 hour.
- Every Claude Code step is one `claude plugin … --json` subprocess, run by `skill_finder/claude_plugins.rs`.
- `skill_finder/install.rs` guards those steps: Experimental, development-build refusal, a one-at-a-time claim, and the version floor.
- The webview screen (`src/screens/SkillFinder/`) only shows rows, confirms, and reports outcomes.

**Tech Stack:** Rust (tokio::process, serde_json, semver, wiremock in tests), tauri-specta bindings, React 19, TanStack Query, vitest/jsdom.

**Spec:** `docs/superpowers/specs/2026-12-10-skill-finder-design.md` (the spec wins any disagreement with this plan).

**Branch:** `feat/skill-finder`, cut from `main`. Never work on `main`.

## Global Constraints

- **Rust tests** go only in `src-tauri/tests/suite/`, one module per file, each with a `mod` line in `suite/main.rs`. Never add a `#[cfg(test)]` module in `src/`.
- **Running Rust tests:** `cd src-tauri && rtk proxy cargo test --test suite <module>:: 2>&1 | grep -E "^test result:|FAILED|panicked at"`.
- **One build or test command at a time.** Never set `CARGO_TARGET_DIR` or `--target-dir`.
- **Bindings:** `src/bindings.ts` is generated (`cd src-tauri && cargo test --test bindings`), never hand-edited. Only Task 5 changes it.
- **Caching:**
  - Rust: session tier only (`cache::session_fresh` / `cache::session_put`), with the key `skill_finder_listing()` and the TTL `SKILL_FINDER_LISTING_TTL` (1 h) in `cache/keys.rs`.
  - Webview: TanStack's in-memory query only, with no `persistentQuery`, like the Skills card.
- **Colours:** theme tokens only. No hex values, no Tailwind palette colours.
- **Icons:** only from `src/lib/actionIcons.ts` (`IconDownload`, `IconRemove`, `IconRefresh`, `IconCancel`, `IconCopy`), always `aria-hidden`, never hand-sized.
- **Labels:** no button label or aria-label ends in "…" or "...". In-progress labels are plain words: "Adding", "Removing", "Refreshing".
- **Errors and logs:**
  - user-facing errors name no URL and no path;
  - raw CLI stdout/stderr and raw GitHub errors go to `crate::applog::warn` only, each capped at 2,000 chars.
- **Development build:** every Claude Code change is refused with `dev_identity::AI_TOOLS_REFUSED`, through `dev_identity::ai_tools_refusal(dev)`. Reads are allowed: `--version`, `plugin list` and `plugin marketplace list`.
- **Experimental:** every Skill Finder command calls `crate::experimental::require()` (or `require_on(experimental)` in an `_in` core) as its first statement.
- **The CLI:**
  - floor for every write: `claude --version` ≥ **2.1.287**;
  - never pass `-y`, `--yes`, `--accept-command` or `--prune`;
  - scope is always `--scope user`;
  - every argument is a fixed literal or a catalogue `&'static str`, never fetched text, never a shell string.
- **Catalogue values** (verified 2026-12-10):

  | Marketplace name | Repo | Plugins |
  |---|---|---|
  | `phr-foundry` | `hsenidBiz/phr-foundry` | `org-standards`, `dev-kit`, `ba-kit`, `dba-kit` |
  | `claude-plugins-official` | `anthropics/claude-plugins-official` | `superpowers` |
  | `ui-ux-pro-max-skill` | `nextlevelbuilder/ui-ux-pro-max-skill` | `ui-ux-pro-max` |
  | `heydamir` | `heydamir/unslop` | `unslop` |
- **Unchanged:** TCM's skill library and the Settings Skills card. `skills/source.rs` only gains `pub` on `MARKETPLACE_CAP`.
- **One job per file.**
- **Commits:** a Bash heredoc, `git commit -F - <<'EOF' … EOF`, subject `feat(v2): …`, ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Stage files by name, and confirm with `git log -1`.
- **Wording:** never name the Settings unlock. Say "Auto Test", never "Auto Run".
- **Changelog:** the release adds the end-user line, not this plan.

## Review Focus

1. **No `claude` on this computer** (not at the install paths, not on PATH). The listing still loads, every Add is disabled with "Claude Code isn't installed on this computer.", and a forced install call returns that sentence with no process started.
   - Tests: Task 3 `probe_without_a_cli_is_missing`; Task 4 `no_cli_refuses_without_running_anything`; Task 7 `missing_claude_disables_every_add`.
2. **An old Claude Code** (2.1.220 is on the owner's machine), where `install --json` and `marketplace add --json` do not exist. It shows "Update Claude Code to add skills from here." with the version line. A forced install never runs `install` or `marketplace add`.
   - Tests: Task 3 `versions_and_the_floor`; Task 4 `too_old_runs_no_write`; Task 7 `too_old_shows_the_version_and_disables_add`.
3. **A plugin that runs its own install command.** TCM never auto-accepts it. The refusal becomes the "runs its own install command" sentence plus a terminal command with a copy button, and stdin is null, so a `[y/N]` prompt cannot hang the app.
   - Tests: Task 3 `the_command_refusal_needs_a_terminal` and `a_hung_claude_times_out`; Task 6 `a_terminal_command_is_shown_with_copy`.
4. **Partial failure in Add recommended.** One kit fails and the others still go in. The marketplace is added once, before the first kit. A failed marketplace add fails only the kits behind it. The screen names the failed kit and lists the ones added.
   - Tests: Task 4 `add_recommended_goes_on_after_one_kit_fails` and `a_failed_marketplace_fails_only_its_kits`; Task 7 `partial_add_names_the_failed_kit`.
5. **A development build.** Every write is refused with `AI_TOOLS_REFUSED` before the claim and before any CLI call, while the list still reads. The screen shows the sentence and disables Add.
   - Tests: Task 4 `a_development_build_refuses_every_write`; Task 5 `a_development_build_lists_with_writes_refused`; Task 7 `a_development_build_disables_add_with_the_sentence`.

---

## File Structure

| File | Job |
|---|---|
| `src-tauri/src/skill_finder/mod.rs` (new) | Module list and shared types (`Profile`, `ClaudeState`, `InstallOutcome`), plus the user-facing sentences |
| `src-tauri/src/skill_finder/catalogue.rs` (new) | The built-in table: profiles, kits, picks, marketplaces |
| `src-tauri/src/skill_finder/describe.rs` (new) | phr-foundry kit and skill text, session-cached |
| `src-tauri/src/claude_cli.rs` (new, pure move) | Where the `claude` CLI is: install paths, then `where claude` |
| `src-tauri/src/skill_finder/claude_plugins.rs` (new) | Running `claude` and reading its answers |
| `src-tauri/src/skill_finder/install.rs` (new) | Planning, the claim, and the guarded add/remove flows |
| `src-tauri/src/skill_finder/listing.rs` (new) | Assembling `FinderListing` rows |
| `src-tauri/src/commands/skill_finder.rs` (new) | The four Tauri commands |
| `src/lib/skillProfile.ts` (new) | The remembered profile |
| `src/screens/SkillFinder/{index.tsx,queries.ts,ProfilePicker.tsx,KitCard.tsx,AddConfirm.tsx,RemoveConfirm.tsx,outcomes.ts}` (new) | The screen and its parts |

---

### Task 1: The catalogue

**Files:**
- Create: `src-tauri/src/skill_finder/mod.rs`, `src-tauri/src/skill_finder/catalogue.rs`
- Modify: `src-tauri/src/lib.rs` (add `pub mod skill_finder;` beside `pub mod skills;`)
- Test: `src-tauri/tests/suite/skill_finder_catalogue.rs`, plus `mod skill_finder_catalogue;` in `suite/main.rs`

**Interfaces:**
- Consumes: nothing.
- Produces, in `skill_finder/mod.rs`:
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)] pub enum Profile { Developer, BusinessAnalyst, Dba, Qa }`
  - `pub const ALL_PROFILES: [Profile; 4]`, in that order.
  - `pub mod catalogue;`. Each later task adds its own `pub mod` line.
- Produces, in `catalogue.rs`:
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct Marketplace { pub name: &'static str, pub repo: &'static str }`
  - the consts `PHR_FOUNDRY`, `OFFICIAL`, `UI_UX_PRO_MAX_SKILL` and `HEYDAMIR`, holding the Global Constraints table's values;
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct Target { pub plugin: &'static str, pub marketplace: Marketplace }` with `pub fn id(&self) -> String` (`"{plugin}@{marketplace.name}"`);
  - `pub const KITS: [&str; 4] = ["org-standards", "dev-kit", "ba-kit", "dba-kit"];` (display order);
  - `pub const QA_PENDING: &str = "Test case generation kit";`
  - `#[derive(Clone, Copy, Debug)] pub struct Pick { pub plugin: &'static str, pub marketplace: Marketplace, pub blurb: &'static str }` and `pub const PICKS: [Pick; 3]`;
  - `pub fn recommended(p: Profile) -> &'static [&'static str]`
  - `pub fn pending(p: Profile) -> &'static [&'static str]`
  - `pub fn profile_label(p: Profile) -> &'static str`
  - `pub fn kit_target(kit: &str) -> Option<Target>`: catalogue kits only, in `PHR_FOUNDRY`;
  - `pub fn target(marketplace: &str, plugin: &str) -> Option<Target>`: kits and picks. It returns the catalogue's own `&'static str`s, never the arguments.
  - `pub fn terminal_command(t: Target) -> String`, which gives `"claude plugin install {id} --scope user"`.

Pinned values:
- **`recommended`:**
  - Developer: `["org-standards", "dev-kit", "dba-kit"]`
  - BusinessAnalyst: `["org-standards", "ba-kit"]`
  - Dba: `["org-standards", "dba-kit"]`
  - Qa: `["org-standards"]`
- **`pending`:** Qa gives `[QA_PENDING]`; every other profile gives `[]`.
- **Labels:** "Developer", "Business Analyst", "DBA", "QA".
- **`PICKS`, in this order:**
  - superpowers / `OFFICIAL`: "A steady way of working in Claude Code: talk the idea through, write a plan, then build it test-first with a review between steps."
  - ui-ux-pro-max / `UI_UX_PRO_MAX_SKILL`: "Design guidance for building screens: styles, colour palettes, font pairings and UX rules for the common web and mobile stacks."
  - unslop / `HEYDAMIR`: "Turns a generic, AI-looking interface into a designed one with its own character: spacing, colour, type, icons and copy."

- [ ] **Step 1: Re-check the marketplace names, read-only.**

  Run `gh api repos/heydamir/unslop/contents/.claude-plugin/marketplace.json -H "Accept: application/vnd.github.raw"` and the same for `nextlevelbuilder/ui-ux-pro-max-skill` and `hsenidBiz/phr-foundry`.

  Expected:
  - the top-level `name` values are `heydamir`, `ui-ux-pro-max-skill` and `phr-foundry`;
  - the plugin names are `unslop`, `ui-ux-pro-max`, and the four kits.

  If a value differs, use what the file says and note it in the commit message.

- [ ] **Step 2: Write the failing tests** in `skill_finder_catalogue.rs`:

```rust
#[test]
fn every_profile_names_only_catalogue_kits() {
    for p in ALL_PROFILES {
        for kit in recommended(p) {
            assert!(KITS.contains(kit), "{p:?} names {kit}");
            assert_eq!(kit_target(kit).unwrap().marketplace, PHR_FOUNDRY);
        }
    }
    assert_eq!(recommended(Profile::Developer), ["org-standards", "dev-kit", "dba-kit"]);
    assert_eq!(recommended(Profile::BusinessAnalyst), ["org-standards", "ba-kit"]);
    assert_eq!(recommended(Profile::Dba), ["org-standards", "dba-kit"]);
    assert_eq!(recommended(Profile::Qa), ["org-standards"]);
    assert_eq!(pending(Profile::Qa), [QA_PENDING]);
    assert!(pending(Profile::Developer).is_empty());
    assert_eq!(profile_label(Profile::BusinessAnalyst), "Business Analyst");
}

#[test]
fn picks_name_their_marketplace_and_repo() {
    let ids: Vec<String> = PICKS.iter().map(|p| Target { plugin: p.plugin, marketplace: p.marketplace }.id()).collect();
    assert_eq!(ids, ["superpowers@claude-plugins-official", "ui-ux-pro-max@ui-ux-pro-max-skill", "unslop@heydamir"]);
    assert_eq!(OFFICIAL.repo, "anthropics/claude-plugins-official");
    assert_eq!(HEYDAMIR.repo, "heydamir/unslop");
    assert!(PICKS.iter().all(|p| !p.blurb.is_empty() && !p.blurb.contains("http")));
}

#[test]
fn target_returns_catalogue_strings_only() {
    assert_eq!(target("phr-foundry", "dev-kit").unwrap().id(), "dev-kit@phr-foundry");
    assert!(target("phr-foundry", "dev-kit; rm").is_none());
    assert!(target("hsenidBiz/phr-foundry", "dev-kit").is_none(), "names, not repos");
    assert!(target("phr-foundry", "superpowers").is_none());
    assert_eq!(terminal_command(target("heydamir", "unslop").unwrap()), "claude plugin install unslop@heydamir --scope user");
}

#[test]
fn every_argument_string_is_plain() {
    let plain = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c));
    for m in [PHR_FOUNDRY, OFFICIAL, UI_UX_PRO_MAX_SKILL, HEYDAMIR] { assert!(plain(m.name) && plain(m.repo)); }
    for k in KITS { assert!(plain(k)); }
    for p in PICKS { assert!(plain(p.plugin)); }
}
```

- [ ] **Step 3: Run the tests and confirm they fail.**

  Run: `cd src-tauri && rtk proxy cargo test --test suite skill_finder_catalogue:: 2>&1 | grep -E "^test result:|FAILED|panicked at|error\["`
  Expected: a compile error (`skill_finder` not found).

- [ ] **Step 4: Implement `mod.rs` and `catalogue.rs`** with the pinned values.
- [ ] **Step 5: Run the tests again.** Same command. Expected: `test result: ok. 4 passed`.
- [ ] **Step 6: Commit:** `feat(v2): skill finder catalogue of profiles, kits and picks`.

---

### Task 2: phr-foundry text: `describe` and the session cache

**Files:**
- Create: `src-tauri/src/skill_finder/describe.rs`
- Modify:
  - `src-tauri/src/skills/source.rs`: `const MARKETPLACE_CAP` becomes `pub const`, nothing else;
  - `src-tauri/src/cache/keys.rs`;
  - `src-tauri/src/skill_finder/mod.rs` (`pub mod describe;`);
  - `src-tauri/tests/suite/serial.rs`.
- Test: `src-tauri/tests/suite/skill_finder_describe.rs`, plus its `mod` line

**Interfaces:**
- Consumes: `KITS` (Task 1). From the existing code: `skills::source::{FoundrySource, GithubFoundry, Listing, list_available, sentence, SourceError, MARKETPLACE, MARKETPLACE_CAP}` and `skills::skill_md::front_matter_value`.
- Produces, in `cache/keys.rs`, next to `skills_listing`:
  - `pub const SKILL_FINDER_LISTING_TTL: Duration = Duration::from_secs(60 * 60);`
  - `pub fn skill_finder_listing() -> String`, which gives `"skill-finder-listing:phr-foundry"`.
- Produces, in `serial.rs`:
  - `pub fn skill_finder() -> MutexGuard<'static, ()>`, doc'd as "the finder's claim and its session cache key; held alone".
- Produces, in `describe.rs`:
  - `#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)] pub struct SkillLine { pub name: String, pub summary: Option<String>, pub description: Option<String> }`
  - `#[derive(Clone, Debug, PartialEq)] pub struct KitText { pub kit: String, pub description: Option<String>, pub skills: Vec<SkillLine> }`
  - `pub const SKILL_MD_CAP: u64 = 64 * 1024;`
  - `pub fn kit_descriptions(text: &str) -> Result<BTreeMap<String, String>, String>`: the name → description of each plugin whose `source` is `./plugins/<name>`, the same rule as `parse_marketplace`;
  - `pub fn clean_description(raw: Option<String>) -> Option<String>`: trimmed. `None` when the text is empty, or is a block-scalar marker (`>`, `|`, `>-`, `|-`, `>+`, `|+`);
  - `pub fn first_sentence(text: &str) -> String`: up to and including the first `.`, `!` or `?` that is followed by whitespace, or the whole trimmed text;
  - `pub async fn describe<S: FoundrySource>(source: &S, listing: &Listing) -> Result<Vec<KitText>, String>`:
    - reads `marketplace.json` once at `listing.commit`;
    - returns one `KitText` per catalogue kit that `marketplace.json` names, in `KITS` order, with skills sorted by name;
    - each skill's `SKILL.md` is read at the listing commit with `SKILL_MD_CAP`. A failed or oversized read logs and leaves that skill's `summary` and `description` as `None`;
    - a plugin `marketplace.json` names that is not in `KITS` is logged (`skill finder: {name} is on phr-foundry but not in TCM's list`) and left out;
    - a failure reading `marketplace.json` returns `Err(sentence(..))`.
  - `pub async fn foundry_text<S: FoundrySource>(source: &S, refresh: bool) -> Result<Vec<KitText>, String>`:
    - when `!refresh` and `session_fresh` has a value, it returns that;
    - otherwise it runs `list_available` then `describe`, and calls `session_put` on success only.

- [ ] **Step 1: Write the failing tests.**

  Use wiremock against `GithubFoundry::loopback(port)`, with the routes `skills_source.rs` uses:
  - the head at `/repos/hsenidBiz/phr-foundry/commits/main`;
  - the tree at `/repos/hsenidBiz/phr-foundry/git/trees/{SHA}`;
  - raw files at `/raw/hsenidBiz/phr-foundry/{SHA}/<path>`.

  Copy its `port_of` helper. The tree holds `plugins/dev-kit/skills/{phx-debugger,hrm-notification}/SKILL.md` and `plugins/ba-kit/skills/phx-write-frd/SKILL.md`. `marketplace.json` names `dev-kit`, `ba-kit` and `stranger-kit`.

  Tests and their assertions:
  - `describes_catalogue_kits_with_their_skills`:
    - the kits come back as `["dev-kit", "ba-kit"]` (KITS order; `stranger-kit` is absent; org-standards and dba-kit are absent because `marketplace.json` does not name them);
    - dev-kit's description comes from `marketplace.json`;
    - dev-kit's skills are sorted `["hrm-notification", "phx-debugger"]`;
    - the `phx-debugger` front matter `description: Fixes a bug end to end. Then writes the RCA.` gives `summary == Some("Fixes a bug end to end.")` and the full text as `description`.
  - `an_oversized_skill_md_blanks_only_that_skill`: one `SKILL.md` body is `SKILL_MD_CAP + 1` bytes. That skill has `summary == None`, and the other skills still have text.
  - `missing_or_block_front_matter_gives_no_text`: a `SKILL.md` with no leading `---`, and one with `description: >`, both give `None`.
  - `first_sentence_cases`, a pure test:
    - `first_sentence("Use when X. Then Y.") == "Use when X."`;
    - `first_sentence("No stop here") == "No stop here"`;
    - `first_sentence("v1.2 works. Next") == "v1.2 works."`.
  - `kit_descriptions_keep_plugin_folders_only`, a pure test: `./plugins/x` is kept; `https://…` and `./plugins/../y` are dropped; `"not json"` gives `Err`.
  - `the_session_copy_is_served_until_refresh`:
    - take `serial::skill_finder()` and `cache::forget(&keys::skill_finder_listing())`, and mount the head with `.expect(2)`;
    - `foundry_text(&src, false)` twice, then `foundry_text(&src, true)` once;
    - the server sees two head requests (wiremock verifies on drop);
    - finish with `cache::forget(&keys::skill_finder_listing())`.
  - `offline_is_a_sentence`: the head answers 500. `foundry_text(&src, true)` is `Err(LIST_FAILED)`, and nothing is cached (a following call with `false` hits the server again).

- [ ] **Step 2: Run the tests and confirm they fail.**

  Run: `cd src-tauri && rtk proxy cargo test --test suite skill_finder_describe:: 2>&1 | grep -E "^test result:|FAILED|panicked at|error\["`
  Expected: compile errors.

- [ ] **Step 3: Implement** `describe.rs`, the key and TTL, the serial lock, and the `pub` on `MARKETPLACE_CAP`.
- [ ] **Step 4: Run the tests again.** Same command. Expected: `test result: ok. 7 passed`. Then run `cd src-tauri && rtk proxy cargo test --test suite skills_source:: 2>&1 | grep -E "^test result:|FAILED|panicked at"` and expect `ok` (source.rs is untouched apart from the `pub`).
- [ ] **Step 5: Commit:** `feat(v2): skill finder reads phr-foundry kit and skill text, session-cached`.

---

### Task 3: Finding and running `claude`

**Files:**
- Create: `src-tauri/src/claude_cli.rs`, `src-tauri/src/skill_finder/claude_plugins.rs`
- Modify:
  - `src-tauri/src/lib.rs` (`pub mod claude_cli;`);
  - `src-tauri/src/commands/ai_tools.rs` (pure move out);
  - `src-tauri/src/skill_finder/mod.rs` (`pub mod claude_plugins;` and `ClaudeState`).
- Test:
  - `src-tauri/tests/suite/fake_claude.rs`, a `pub` helper with `#![cfg(windows)]`;
  - `src-tauri/tests/suite/skill_finder_claude.rs`;
  - `mod` lines for both.

**Interfaces:**
- Consumes: `Marketplace` and `Target` (Task 1).
- Produces, in `claude_cli.rs`, moved from `commands/ai_tools.rs` with the doc comments kept and the behaviour unchanged:
  - `pub fn home_dir() -> String` and `pub fn appdata_dir() -> String`;
  - `pub fn at_install_paths() -> Option<PathBuf>`, which was `claude_cli()`;
  - `pub fn pick_from_where(stdout: &str) -> Option<PathBuf>`: the `.exe`/`.cmd`/`.bat` line filter;
  - `pub fn on_path() -> Option<PathBuf>`: `where claude` with no console window, then `pick_from_where`;
  - `pub fn find() -> Option<PathBuf>`, which is `at_install_paths().or_else(on_path)`.

  `commands/ai_tools.rs` keeps `pub(crate) use crate::claude_cli::home_dir;`, so `skill_folders.rs` and `command_files.rs` compile unchanged. Its `claude_on_path()` becomes `crate::claude_cli::on_path().unwrap_or_else(|| PathBuf::from("claude"))`, and each `claude_cli()` call becomes `crate::claude_cli::at_install_paths()`.
- Produces, in `skill_finder/mod.rs`:
  - `#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)] #[serde(tag = "kind")] pub enum ClaudeState { Missing, TooOld { version: String }, Unreadable, Ready { version: String } }`
- Produces, in `claude_plugins.rs`:
  - `pub const MIN_VERSION: &str = "2.1.287";`
  - `#[derive(Clone, Debug, PartialEq)] pub struct Installed { pub id: String, pub enabled: bool }`
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Action { Done, NeedsTerminal, TimedOut, Failed }`
  - `#[derive(Clone, Debug, PartialEq)] pub struct Probe { pub state: ClaudeState, pub installed: Vec<Installed>, pub marketplaces: Vec<String> }`
  - `pub struct ClaudeCli` holding `program: PathBuf`, `cwd: Option<PathBuf>`, `quick: Duration` and `slow: Duration`:
    - `pub fn find() -> Option<Self>`: `claude_cli::find()`, with `cwd` set to `home_dir()` when that is non-empty;
    - `pub fn at(program: PathBuf) -> Self`: no cwd;
    - `pub fn with_timeouts(self, quick: Duration, slow: Duration) -> Self`;
    - the default timeouts are `quick` 60 s and `slow` 300 s.
  - `impl ClaudeCli`:
    - `pub async fn version(&self) -> Result<semver::Version, String>` runs `--version`;
    - `pub async fn installed(&self) -> Result<Vec<Installed>, String>` runs `plugin list --json` and keeps the entries whose `scope` is `"user"`;
    - `pub async fn marketplaces(&self) -> Result<Vec<String>, String>` runs `plugin marketplace list --json` and keeps each `name`;
    - `pub async fn add_marketplace(&self, m: Marketplace) -> Action` runs `plugin marketplace add <repo> --scope user --json`;
    - `pub async fn install(&self, t: Target) -> Action` runs `plugin install <id> --scope user --json`;
    - `pub async fn uninstall(&self, t: Target) -> Action` runs `plugin uninstall <id> --scope user --json`.
  - `pub async fn probe(cli: Option<&ClaudeCli>) -> Probe`:
    - `None` → `Missing`;
    - an unreadable version → `Unreadable`;
    - a version below `MIN_VERSION` → `TooOld { version }`, with the lists still read (best effort, empty on failure) so installed kits show "Added";
    - otherwise both lists, where either list failing → `Unreadable`, and success → `Ready { version }`.
  - Pure, public for tests:
    - `pub fn parse_version(stdout: &str) -> Option<semver::Version>`: the first whitespace-separated token of the first non-empty line;
    - `pub fn meets_floor(v: &semver::Version) -> bool`;
    - `pub fn last_json_object(stdout: &str) -> Option<serde_json::Map<String, serde_json::Value>>`: the last non-empty line only;
    - `pub fn json_array(stdout: &str) -> Option<Vec<serde_json::Value>>`: from the first line whose trimmed text starts with `[`, to the end;
    - `pub fn read_action(exit_ok: bool, stdout: &str, stderr: &str) -> Action`.

**Run rules.** One private `async fn run(&self, args: &[&str], timeout: Duration)`, mirroring `db/sqlcmd.rs`:
- `tokio::process::Command::new(&self.program)`, with each argument passed separately;
- `stdin(Stdio::null())`, piped stdout and stderr;
- `kill_on_drop(true)`, and `creation_flags(CREATE_NO_WINDOW)` on Windows;
- `current_dir(cwd)` when set;
- `tokio::time::timeout`, with the output decoded by `from_utf8_lossy`.

Every outcome other than `Done` logs one `applog::warn("skill finder: claude {args}: exit {code}, stdout {..}, stderr {..}")`. A timeout returns `TimedOut`.

**`read_action` precedence, first match wins:**
1. When the outcome is not ok (a non-zero exit, or a last-line object whose `outcome` is not `"ok"`), and stdout or stderr contains `Run this command now` or `--accept-command`: `NeedsTerminal`.
2. A last-line object with `outcome == "ok"`, or with `failureCode == "already_in_goal_state"`: `Done`.
3. Any other object: `Failed`.
4. No object: `Done` if `exit_ok`, else `Failed`.

**The fake CLI** (`suite/fake_claude.rs`):
- `pub struct FakeClaude { dir: tempfile::TempDir }` with:
  - `pub fn new() -> Self`;
  - `pub fn path(&self) -> PathBuf` (its `claude.cmd`);
  - `pub fn answer(&self, key: &str, stdout: &str, code: i32)`: writes `<key>.out` and `<key>.code` with `\r\n` line ends;
  - `pub fn hang(&self, key: &str)`;
  - `pub fn calls(&self) -> Vec<String>`: the lines of `calls.txt`, trimmed, or empty when the file is absent;
  - `pub fn cli(&self) -> ClaudeCli`, which is `ClaudeCli::at(self.path())`.
- `new()` writes this script. It is a starting point: if a quoting detail misbehaves, fix the script, not the assertions.

```bat
@echo off
>>"%~dp0calls.txt" echo(%*
set "KEY=%~1"
if not "%~2"=="" set "KEY=%~2"
if "%~2"=="marketplace" set "KEY=marketplace-%~3"
if exist "%~dp0%KEY%-%~3.out" set "KEY=%KEY%-%~3"
if exist "%~dp0%KEY%.hang" ping -n 6 127.0.0.1 >nul
if exist "%~dp0%KEY%.out" type "%~dp0%KEY%.out"
set CODE=0
if exist "%~dp0%KEY%.code" set /p CODE=<"%~dp0%KEY%.code"
exit /b %CODE%
```

The keys are:
- `--version`, `list`, `marketplace-list`, `marketplace-add`;
- `install` and `uninstall`, which can be per plugin, e.g. `install-dev-kit@phr-foundry`.

- [ ] **Step 1: Write the failing tests** in `skill_finder_claude.rs`. Pure tests run everywhere; each process test is `#[cfg(windows)]`.
  - `the_where_filter_keeps_runnable_files`: `pick_from_where("C:\\a\\claude\r\nC:\\a\\claude.cmd\r\n") == Some("C:\\a\\claude.cmd")`, and `""` gives `None`.
  - `versions_and_the_floor`:
    - `2.1.220 (Claude Code)` → `!meets_floor`;
    - `2.1.287 (Claude Code)` and `2.2.0` → `meets_floor`;
    - `"command not found"` → `parse_version` is `None`.
  - `noise_before_the_answer_is_ignored`:
    - `"Update available\n{\"command\":\"plugin install\",\"outcome\":\"ok\",\"message\":\"already installed\"}\n"` → `Done`;
    - an object followed by a trailing text line, with exit 1 → `Failed` (only the last line counts);
    - `failureCode: "already_in_goal_state"` → `Done`;
    - `json_array("warning\n[\n {\"id\":\"a@b\",\"scope\":\"user\"}\n]")` has 1 entry.
  - `the_command_refusal_needs_a_terminal`: `read_action(false, "", "Run this command now? [y/N]") == NeedsTerminal`, and `read_action(false, "{\"outcome\":\"failed\",\"message\":\"use --accept-command <sha256>\"}", "") == NeedsTerminal`.
  - `probe_without_a_cli_is_missing`: `probe(None).await` gives `state == Missing` and empty lists.
  - `lists_read_user_scope_only`:
    - the fake's `list` answers `superpowers@claude-plugins-official` (user, enabled), `dev-kit@phr-foundry` (project) and `ba-kit@phr-foundry` (user, `enabled: false`);
    - `installed()` gives `[Installed{id:"superpowers@…",enabled:true}, Installed{id:"ba-kit@phr-foundry",enabled:false}]`;
    - `marketplaces()` reads `name`s.
  - `install_passes_catalogue_arguments_and_never_auto_accepts`:
    - `install(kit_target("dev-kit"))` gives `Done`;
    - `calls() == ["plugin install dev-kit@phr-foundry --scope user --json"]`;
    - no call contains `-y`, `--yes`, `accept` or `prune`;
    - `add_marketplace(PHR_FOUNDRY)` records `plugin marketplace add hsenidBiz/phr-foundry --scope user --json`.
  - `a_failed_exit_is_failed`: the uninstall answer `{"outcome":"failed","failureCode":"settings_still_on","message":"x"}` with exit 1 gives `Failed`.
  - `a_hung_claude_times_out`: with `hang("install")` and both timeouts at 1 s, the result is `TimedOut`.
  - `probe_states`:
    - `--version` 2.1.220 → `TooOld { version: "2.1.220" }`;
    - 2.1.290 with both lists `[]` → `Ready`;
    - 2.1.290 with `list` answering `not json` and exit 1 → `Unreadable`.
- [ ] **Step 2: Run the tests and confirm they fail.**

  Run: `cd src-tauri && rtk proxy cargo test --test suite skill_finder_claude:: 2>&1 | grep -E "^test result:|FAILED|panicked at|error\["`
  Expected: compile errors.

- [ ] **Step 3: Move the locator** into `claude_cli.rs` as a pure cut and paste. Then run `cd src-tauri && rtk proxy cargo test --test suite ai_tools:: 2>&1 | grep -E "^test result:|FAILED|panicked at"`. Expected: `ok`, the same count as before the move.
- [ ] **Step 4: Implement** `ClaudeState`, `claude_plugins.rs` and `fake_claude.rs`.
- [ ] **Step 5: Run the tests again.** The Step 2 command. Expected: `test result: ok. 10 passed`.
- [ ] **Step 6: Commit:** `feat(v2): one claude CLI locator, and a JSON-reading plugin runner for the skill finder`.

---

### Task 4: Planning, the claim and the guarded flows

**Files:**
- Create: `src-tauri/src/skill_finder/install.rs`
- Modify: `src-tauri/src/skill_finder/mod.rs` (`pub mod install;`, `InstallOutcome`, the sentences)
- Test: `src-tauri/tests/suite/skill_finder_install.rs`, plus its `mod` line

**Interfaces:**
- Consumes: the catalogue (Task 1); `ClaudeCli`, `Action`, `Installed`, `Probe`, `probe` and `ClaudeState` (Task 3); `FakeClaude` (Task 3, tests).
- Produces, in `mod.rs`:
  - `#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)] pub struct InstallOutcome { pub plugin: String, pub marketplace: String, pub ok: bool, pub message: String, pub terminal_command: Option<String> }`
  - The sentences, as `pub const`s or `pub fn`s, worded exactly as in the spec's Copy list:
    - `CLAUDE_MISSING`, `TOO_OLD`, `UNREADABLE`, `BUSY`, `UNKNOWN_TARGET`;
    - `marketplace_failed(repo, plugin)`, `add_failed(plugin)`, `remove_failed(plugin)`, `timed_out(plugin)`, `needs_terminal(plugin)`;
    - `added(plugin)` and `removed(plugin)`, the single-plugin forms;
    - `pub fn too_old_detail(version: &str) -> String`, which gives "You have {version}; 2.1.287 or later is needed.".
- Produces, in `install.rs`:
  - `#[derive(Clone, Debug, PartialEq)] pub struct Plan { pub add: Vec<Marketplace>, pub install: Vec<Target> }`
  - `pub fn plan_profile(p: Profile, installed: &[Installed], known: &[String], absent: &[String]) -> Plan`:
    - goes through `recommended(p)` in order;
    - skips ids installed at user scope, and kits listed in `absent`;
    - puts each needed marketplace into `add` once, if `known` lacks its name.
  - `pub fn plan_one(t: Target, known: &[String]) -> Plan`
  - `pub struct Claim` (released on drop) and `pub fn try_claim() -> Option<Claim>`: one process-wide `AtomicBool`, like `skills/install.rs`;
  - `pub async fn run_plan(cli: &ClaudeCli, plan: &Plan) -> Vec<InstallOutcome>`:
    - adds each marketplace in `plan.add` just before the first target that needs it;
    - a failed add turns every target behind it into `ok: false` with `marketplace_failed`, without trying to install it;
    - each install maps `Action` to an outcome: `Done` → `added`, `Failed` → `add_failed`, `TimedOut` → `timed_out`, and `NeedsTerminal` → `needs_terminal` with `terminal_command: Some(terminal_command(t))`;
    - a failure never stops the next target.
  - `pub async fn install_in(cli: Option<&ClaudeCli>, marketplace: &str, plugin: &str, dev: bool, experimental: bool) -> Result<InstallOutcome, String>`
  - `pub async fn install_profile_in(cli: Option<&ClaudeCli>, profile: Profile, absent: &[String], dev: bool, experimental: bool) -> Result<Vec<InstallOutcome>, String>`
  - `pub async fn uninstall_in(cli: Option<&ClaudeCli>, marketplace: &str, plugin: &str, dev: bool, experimental: bool) -> Result<InstallOutcome, String>`. Its `Action` maps to `removed`, `remove_failed`, `timed_out` (a `NeedsTerminal` here counts as `remove_failed`).

  **Guard order in all three:**
  1. `experimental::require_on(experimental)`;
  2. `dev_identity::ai_tools_refusal(dev)` → `Err(AI_TOOLS_REFUSED)`;
  3. the target lookup through `catalogue::target`, or `UNKNOWN_TARGET` (`install_profile_in` skips this step);
  4. `try_claim()`, or `BUSY`;
  5. `cli`, or `CLAUDE_MISSING`;
  6. `probe`: `TooOld` → `TOO_OLD`, `Unreadable` → `UNREADABLE`;
  7. plan and run.

  A target that is already installed returns `ok: true` with `added` and runs no install.

- [ ] **Step 1: Write the failing tests.** Every test takes `serial::skill_finder()`. Process tests are `#[cfg(windows)]`, and the fake answers `--version` with `2.1.290 (Claude Code)` unless the test says otherwise.
  - `a_development_build_refuses_every_write`: `install_in`, `install_profile_in` and `uninstall_in` with `dev: true` all give `Err(AI_TOOLS_REFUSED)`, and `fake.calls()` is empty.
  - `experimental_off_refuses_every_command`: the same three calls, with `experimental: false`, give `Err(NOT_ON)` and no calls.
  - `unknown_targets_are_refused`: `install_in(.., "evil/repo", "dev-kit", ..)` and `("phr-foundry", "x; y")` give `Err(UNKNOWN_TARGET)` and no calls.
  - `busy_while_claimed`: with `let _c = try_claim().unwrap();`, `install_in` gives `Err(BUSY)`. After `drop(_c)`, `try_claim()` is `Some`.
  - `no_cli_refuses_without_running_anything`: `install_in(None, "phr-foundry", "dev-kit", false, true)` gives `Err(CLAUDE_MISSING)`.
  - `too_old_runs_no_write`: with `--version` at 2.1.220, the result is `Err(TOO_OLD)`, and no call starts with `plugin install` or `plugin marketplace add`.
  - `plan_profile_skips_installed_absent_and_known`:
    - `plan_profile(Developer, [org-standards@phr-foundry user], known: [], absent: ["dba-kit"])` gives `add == [PHR_FOUNDRY]` and `install == [dev-kit]`;
    - with `known: ["phr-foundry"]`, `add` is empty;
    - for `Qa` with org-standards installed, the plan is empty.
  - `known_marketplace_is_not_added_again`: with `marketplace-list` showing `phr-foundry`, `install_in(.., "phr-foundry", "ba-kit", ..)` makes no `marketplace add` call.
  - `the_official_marketplace_is_added_when_missing`: with `marketplace-list` at `[]`, installing superpowers calls `plugin marketplace add anthropics/claude-plugins-official --scope user --json`, then `plugin install superpowers@claude-plugins-official --scope user --json`, in that order.
  - `add_recommended_goes_on_after_one_kit_fails`:
    - the fake answers `install-dev-kit@phr-foundry` failed with exit 1, and every other install ok;
    - `install_profile_in(Developer, [], ..)` gives three outcomes, in order org-standards, dev-kit, dba-kit, with `ok == [true, false, true]`;
    - `outcomes[1].message == add_failed("dev-kit")`;
    - exactly one `marketplace add` call, before the first install.
  - `a_failed_marketplace_fails_only_its_kits`: `marketplace-add` exits 1. Every Developer outcome is `ok: false` with `marketplace_failed("hsenidBiz/phr-foundry", kit)`, and no `plugin install` call is made.
  - `a_command_source_plugin_comes_back_with_its_terminal_command`: the install answers the stdout text `Run this command now? [y/N]` with exit 1 (the fake writes stdout only; `read_action` checks both streams). The result is `ok: false`, `terminal_command == Some("claude plugin install dev-kit@phr-foundry --scope user")`, and `message == needs_terminal("dev-kit")`.
- [ ] **Step 2: Run the tests and confirm they fail.**

  Run: `cd src-tauri && rtk proxy cargo test --test suite skill_finder_install:: 2>&1 | grep -E "^test result:|FAILED|panicked at|error\["`
  Expected: compile errors.

- [ ] **Step 3: Implement** `install.rs` and the `mod.rs` additions.
- [ ] **Step 4: Run the tests again.** Same command. Expected: `test result: ok. 12 passed`.
- [ ] **Step 5: Commit:** `feat(v2): skill finder plans and guards every Claude Code change`.

---

### Task 5: Listing rows, the commands and the bindings

**Files:**
- Create: `src-tauri/src/skill_finder/listing.rs`, `src-tauri/src/commands/skill_finder.rs`
- Modify:
  - `src-tauri/src/skill_finder/mod.rs` (`pub mod listing;`);
  - `src-tauri/src/commands/mod.rs` (`pub mod skill_finder;`);
  - `src-tauri/src/lib.rs`: add the four commands to `collect_commands!`, after `skill_previews::remove_skill_preview`;
  - `src/bindings.ts` (generated).
- Test: `src-tauri/tests/suite/skill_finder_listing.rs`, plus its `mod` line

**Interfaces:**
- Consumes:
  - `KitText`, `SkillLine` and `foundry_text` (Task 2);
  - `ClaudeCli`, `Probe` and `probe` (Task 3);
  - `install_in`, `install_profile_in` and `uninstall_in` (Task 4);
  - `GithubFoundry::live()`, `crate::ai_tools::dev_build()`, `crate::experimental::on()`.
- Produces, in `listing.rs`. Every struct derives `Clone, Debug, PartialEq, Serialize, specta::Type`.
  - `pub struct ProfileInfo { pub profile: Profile, pub label: String, pub kits: Vec<String>, pub pending: Vec<String> }`
  - `pub struct KitRow { pub kit: String, pub marketplace: String, pub repo: String, pub description: Option<String>, pub skills: Vec<SkillLine>, pub on_foundry: bool, pub installed: bool, pub enabled: bool, pub marketplace_known: bool, pub recommended_for: Vec<Profile> }`
  - `pub struct PendingKit { pub label: String, pub recommended_for: Vec<Profile> }`
  - `pub struct PickRow { pub plugin: String, pub marketplace: String, pub repo: String, pub blurb: String, pub installed: bool, pub enabled: bool, pub marketplace_known: bool }`
  - `pub struct FinderListing { pub profiles: Vec<ProfileInfo>, pub kits: Vec<KitRow>, pub pending: Vec<PendingKit>, pub picks: Vec<PickRow>, pub claude: ClaudeState, pub writes_refused: Option<String>, pub text_note: Option<String> }`
  - `pub fn assemble(text: Result<&[KitText], &str>, probe: &Probe, dev: bool) -> FinderListing`:
    - one `KitRow` per `KITS` entry, in that order;
    - `Ok`: `on_foundry` says whether the text has the kit, and text fills description and skills;
    - `Err(note)`: `on_foundry: true`, no text, and `text_note: Some(note)`;
    - `writes_refused` is `dev_identity::ai_tools_refusal(dev)`;
    - `enabled` is false when not installed.
  - `pub fn absent_kits(text: &Result<Vec<KitText>, String>) -> Vec<String>`: the catalogue kits not in `Ok` text, and empty on `Err`.
- Produces, in `commands/skill_finder.rs`. Each command is `#[tauri::command] #[specta::specta]`, async, and starts with `crate::experimental::require()?;`.
  - `pub async fn skill_finder_list(refresh: bool) -> Result<FinderListing, String>`:
    - `foundry_text(&GithubFoundry::live(), refresh)`;
    - `ClaudeCli::find()` → `probe`;
    - `assemble(.., crate::ai_tools::dev_build())`.
  - `pub async fn skill_finder_install(marketplace: String, plugin: String) -> Result<InstallOutcome, String>`
  - `pub async fn skill_finder_install_profile(profile: Profile) -> Result<Vec<InstallOutcome>, String>`: `absent` comes from `absent_kits(&foundry_text(&live, false).await)`.
  - `pub async fn skill_finder_uninstall(marketplace: String, plugin: String) -> Result<InstallOutcome, String>`

  The write commands pass `crate::ai_tools::dev_build()` and `crate::experimental::on()` into the `_in` cores.
- Produces, in `src/bindings.ts`: `skillFinderList`, `skillFinderInstall`, `skillFinderInstallProfile`, `skillFinderUninstall`, and the TS types `FinderListing`, `ProfileInfo`, `KitRow`, `PendingKit`, `PickRow`, `SkillLine`, `ClaudeState`, `InstallOutcome`, `Profile`.

- [ ] **Step 1: Write the failing tests** in `skill_finder_listing.rs`. These are pure, with `Probe` values built in the test.
  - `rows_mark_recommended_installed_and_pending`:
    - text has dev-kit with 2 skills; the probe is `Ready`, with `dev-kit@phr-foundry` installed and enabled, and `superpowers@claude-plugins-official` installed with `enabled: false`;
    - the kits come back as `["org-standards","dev-kit","ba-kit","dba-kit"]`;
    - dev-kit has `installed && enabled`, `recommended_for == [Developer]`, and 2 skills;
    - org-standards has `recommended_for == [Developer, BusinessAnalyst, Dba, Qa]` and `on_foundry == false` (not in text);
    - `pending == [PendingKit{label:"Test case generation kit", recommended_for:[Qa]}]`;
    - the superpowers pick has `installed && !enabled`;
    - `profiles[3].kits == ["org-standards"]` and `profiles[3].pending == ["Test case generation kit"]`.
  - `offline_still_lists_catalogue_kits_and_picks`: with `assemble(Err(LIST_FAILED), ..)`, there are 4 kits, all `on_foundry` with no description, 3 picks, and `text_note == Some(LIST_FAILED)`.
  - `missing_claude_lists_nothing_installed`: with `Probe{state: Missing, ..}`, every row has `installed == false`, and `claude == Missing`.
  - `a_development_build_lists_with_writes_refused`: `assemble(.., dev: true).writes_refused == Some(AI_TOOLS_REFUSED)`, and `dev: false` gives `None`.
  - `absent_kits_only_when_text_is_known`: `Ok` text with org-standards and dev-kit gives `["ba-kit","dba-kit"]`, and `Err` gives `[]`.
- [ ] **Step 2: Run the tests and confirm they fail.**

  Run: `cd src-tauri && rtk proxy cargo test --test suite skill_finder_listing:: 2>&1 | grep -E "^test result:|FAILED|panicked at|error\["`
  Expected: compile errors.

- [ ] **Step 3: Implement** `listing.rs`, the commands and their registration.
- [ ] **Step 4: Run the tests again.** Same command. Expected: `test result: ok. 5 passed`.
- [ ] **Step 5: Regenerate the bindings.**

  Run: `cd src-tauri && rtk proxy cargo test --test bindings 2>&1 | grep -E "^test result:|FAILED|panicked at"`
  Expected: `ok`. Then `git diff --stat src/bindings.ts` shows the file changed, and `grep -c "skillFinder" src/bindings.ts` is 4 or more. The bindings test also fails on a token-shaped field, so a pass proves none was added.
- [ ] **Step 6: Run the typecheck.** `npx tsc --noEmit` passes.
- [ ] **Step 7: Commit:** `feat(v2): skill finder commands and bindings`.

---

### Task 6: Screen parts: the profile memory, ProfilePicker, KitCard, the confirm dialogs and outcomes

The parts come before the screen and its registration, so Task 7 registers a finished screen and nothing ships as a placeholder.

**Files:**
- Create:
  - `src/lib/skillProfile.ts`;
  - `src/screens/SkillFinder/ProfilePicker.tsx`, `KitCard.tsx`, `AddConfirm.tsx`, `RemoveConfirm.tsx` and `outcomes.ts`.
- Test: `tests/lib/skillProfile.test.ts`, `tests/screens/SkillFinder/parts.test.tsx`, `tests/screens/SkillFinder/outcomes.test.ts`

**Interfaces:**
- Consumes: the Task 5 types from `src/bindings.ts` (`Profile`, `ProfileInfo`, `SkillLine`, `InstallOutcome`).
- Produces:
  - **`skillProfile.ts`:**
    - `export const SKILL_PROFILE_KEY = "tcm-v2-skill-profile";`
    - `export function loadSkillProfile(): Profile | null`: `null` for a missing, corrupt or unknown value;
    - `export function saveSkillProfile(p: Profile): void`: swallows storage errors.
  - **`ProfilePicker`:**
    - props `{ profiles: ProfileInfo[]; value: Profile | null; onChange(p: Profile): void }`;
    - a `div role="radiogroup" aria-label="Profile"` of buttons with `role="radio"` and `aria-checked`, labelled from `ProfileInfo.label`.
  - **`KitCard`:**
    - props `{ title: string; source: string; description: string | null; skills?: SkillLine[]; recommended: boolean; state: "add" | "added" | "absent"; enabled: boolean; canChange: boolean; busy: boolean; terminalCommand?: string | null; onAdd(): void; onRemove(): void }`;
    - shows a `Badge` "Recommended" when `recommended`;
    - `state` decides the action:
      - `"add"`: a button "Add" with `aria-label={`Add ${title}`}`, `IconDownload`, disabled when `!canChange || busy`;
      - `"added"`: the text "Added", then a ghost button "Remove" with `aria-label={`Remove ${title}`}` and `IconRemove`, disabled the same way, plus "Turned off in Claude Code" when `!enabled`;
      - `"absent"`: the text "Not on phr-foundry yet", and no button.
    - each skill row shows its name and summary, with a `<details><summary>More</summary>` holding the full description, only when that differs from the summary;
    - all text is plain JSX text, never `dangerouslySetInnerHTML`;
    - `terminalCommand` shows the line in a `<code>` with a button "Copy" (`IconCopy`, `aria-label={`Copy the command for ${title}`}`), which calls `copyText` and then `toast.success("Copied. Paste it into a terminal.")`.
  - **`AddConfirm`:**
    - props `{ items: { plugin: string; marketplace: string; repo: string; marketplaceKnown: boolean }[]; busy: boolean; onConfirm(): void; onClose(): void }`;
    - uses `Modal` from `components/ui/modal`, with the heading "Add to Claude Code?";
    - the text "Each plugin can run code in Claude Code for your user.";
    - one line per item, "{plugin} from {repo}", plus "TCM adds the {marketplace} marketplace first." when `!marketplaceKnown`;
    - the buttons "Cancel" (`IconCancel`, ghost) and "Add" (`IconDownload`), with "Adding" while busy.
  - **`RemoveConfirm`:**
    - props `{ plugin: string; busy: boolean; onConfirm(): void; onClose(): void }`;
    - the heading `Remove ${plugin} from Claude Code?` and the text "It's removed for your user. You can add it again here.";
    - the buttons "Cancel" and "Remove" (`variant="danger"`, `IconRemove`), with "Removing" while busy.
  - **`outcomes.ts`:** `export function summarize(outcomes: InstallOutcome[]): { success: string | null; errors: string[]; terminal: { plugin: string; command: string }[] }`
    - `success` is `"Added a."`, `"Added a and b."` or `"Added a, b and c."` for the outcomes that are ok, and `null` when there are none;
    - `errors` holds the messages of failed outcomes that have no `terminal_command`;
    - `terminal` holds those that have one.

- [ ] **Step 1: Write the failing tests.**
  - `tests/lib/skillProfile.test.ts`:
    - `remembers_a_profile`: save `"Dba"`, then load gives `"Dba"`;
    - `ignores_junk`: the raw value `"Wizard"`, a non-JSON value, and no value all load `null`.
  - `tests/screens/SkillFinder/parts.test.tsx`:
    - `the_picker_marks_the_chosen_profile`: the radio "DBA" has `aria-checked="true"`, and clicking "QA" calls `onChange("Qa")`;
    - `a_card_offers_add_and_shows_recommended`: "Recommended" is visible, and clicking `Add dev-kit` calls `onAdd`;
    - `an_added_card_offers_remove_and_says_turned_off`: `state="added"` with `enabled={false}` shows "Added", the button `Remove dev-kit`, and "Turned off in Claude Code";
    - `an_absent_kit_has_no_button`: `state="absent"` shows "Not on phr-foundry yet", and `queryAllByRole("button")` is empty;
    - `add_is_disabled_when_changes_are_not_allowed`: with `canChange={false}`, `Add dev-kit` is disabled;
    - `more_shows_the_full_description`: with summary "A." and description "A. B.", the `<details>` holds "A. B.";
    - `a_terminal_command_is_shown_with_copy`: the `<code>` shows `claude plugin install x@y --scope user`, and the Copy button calls the mocked `copyText` with that string;
    - `the_add_dialog_names_plugin_repo_and_new_marketplace`: shows "dev-kit from hsenidBiz/phr-foundry" and "TCM adds the phr-foundry marketplace first.", and "Add" calls `onConfirm`;
    - `the_remove_dialog_names_the_plugin`: the heading is "Remove dev-kit from Claude Code?", and "Remove" calls `onConfirm`.
  - `tests/screens/SkillFinder/outcomes.test.ts`:
    - `summarize_splits_success_errors_and_terminal`: three ok outcomes give "Added a, b and c."; one failed message lands in `errors`; one with a `terminal_command` lands in `terminal`, not `errors`; no ok outcomes give `success === null`.
- [ ] **Step 2: Run the tests and confirm they fail.**

  Run: `npx vitest run tests/lib/skillProfile.test.ts tests/screens/SkillFinder/parts.test.tsx tests/screens/SkillFinder/outcomes.test.ts`
  Expected: FAIL (the modules are not found).

- [ ] **Step 3: Implement** the six files.
- [ ] **Step 4: Run the tests again.**

  Same command. Expected: PASS.
  Then run `npx vitest run tests/ui-consistency.test.ts`. Expected: PASS.

- [ ] **Step 5: Commit:** `feat(v2): skill finder screen parts`.

---

### Task 7: The Skill Finder screen, registered behind Experimental

**Files:**
- Create: `src/screens/SkillFinder/index.tsx`, `src/screens/SkillFinder/queries.ts`
- Modify:
  - `src/components/Sidebar.tsx`:
    - add `| "skill-finder"` to `Section`;
    - add a `CASE_ITEMS` row after `skill-previews`: `{ id: "skill-finder", label: "Skill Finder", icon: GlyphSkillFinder, tone: "nav-ico nav-ico-skill-finder", group: "advanced" }`;
    - add it to `NO_SHORTCUT`.
  - `src/components/navGlyphs.tsx`: `export function GlyphSkillFinder(p: GlyphProps)`, with `<Glyph kind="skill-finder">` and parts classed `ng-lens` (and `ng-spark` if it has one).
  - `src/index.css`: the hover motion under `.group:hover .ng-skill-finder …`, beside the Skill previews rules.
  - `src/app/titles.ts`: `"skill-finder": "Skill Finder"` in `TITLES`, and `"skill-finder": "Experimental"` in `TITLE_NOTES`.
  - `src/lib/prefs.ts`: `"skill-finder"` in `SECTIONS`, after `"skill-previews"`.
  - `src/app/lazyScreens.ts`: `export const SkillFinder = lazy(() => import("../screens/SkillFinder"));`
  - `src/app/CaseScreens.tsx`: import it, and add `{experimental && section === "skill-finder" && <SkillFinder />}` after the Skill previews line.
  - `src/lib/experimental.ts`: `EXPERIMENTAL_SECTIONS = ["test-case-generator", "skill-previews", "skill-finder"]`, with its doc comment updated.
  - `docs-site/src/guard.test.ts`: add `/skill finder/i` under the "Experimental: remove when it leaves Experimental." comment.
- Test:
  - `tests/screens/SkillFinder/index.test.tsx`;
  - additions to `tests/components/Sidebar.test.tsx`, `tests/lib/experimental.test.ts` and `tests/lib/modules.test.ts`;
  - `SkillFinder: Stub` in the `lazyScreens` mocks of `tests/app/CaseScreens.generator.test.tsx` and `tests/app/CaseScreens.modeSwitch.test.tsx`.

**Interfaces:**
- Consumes: the bindings (Task 5); `loadSkillProfile` and `saveSkillProfile`, `ProfilePicker`, `KitCard`, `AddConfirm`, `RemoveConfirm` and `summarize` (Task 6).
- Produces, in `queries.ts`:
  - `export const skillFinderKeys = { list: ["skill-finder"] as const };`
  - `useFinderListing()`: a `useQuery` on `unwrapStr(commands.skillFinderList(false))`, with `retry: false`;
  - `useRefreshFinder()`: a mutation on `skillFinderList(true)` that calls `setQueryData`;
  - `useInstall()`, `useInstallProfile()` and `useUninstall()`: mutations that invalidate `skillFinderKeys.list` once settled.
- Produces, in `index.tsx`: `export default function SkillFinder()`. Its behaviour:
  - **Profile:** read once from `loadSkillProfile()`, and saved on change.
  - **Recommended:** a `KitRow` is recommended when `recommended_for` includes the profile.
  - **`toAdd`:** the profile's kits that are `on_foundry && !installed`.
  - **Top of the screen:**
    - no profile → the text "Pick your profile to see what's recommended.";
    - `toAdd.length > 0` → the primary button `Add recommended skills (${n})` with `IconDownload`;
    - nothing left → the text "All recommended skills are added".
  - **`canChange`** is `claude.kind === "Ready" && !writes_refused`. When it is false, one line under the picker says why:
    - `Missing`: "Claude Code isn't installed on this computer.";
    - `TooOld`: "Update Claude Code to add skills from here." and "You have {version}; 2.1.287 or later is needed.";
    - `Unreadable`: the `UNREADABLE` sentence;
    - otherwise, `writes_refused`.

    The copy is the spec's Copy list. The primary button is disabled too.
  - **Sections:**
    - "phr-foundry": the `KitCard`s, where `state` is `"absent"` when `!on_foundry`;
    - the pending kits, as `KitCard state="absent"`, shown only when `recommended_for` includes the profile, or when no profile is picked;
    - "Also worth a look": the picks, with `source={repo}`.
  - **`text_note`** shows above the phr-foundry cards when present.
  - **"Refresh"** is a ghost button with `IconRefresh`, "Refreshing" while it runs.
  - **The footer** is the spec's footer sentence.
  - **Every Add and Add recommended** opens `AddConfirm`, with items from the rows. Remove opens `RemoveConfirm`.
  - **After a change**, `summarize` drives the messages: `toast.success(success)`, a `toast.error` for each error, and the terminal commands as `terminalCommand` on their cards until the next change.
  - **Command errors** (`Err` sentences such as `BUSY`) go to `toast.error`.

- [ ] **Step 1: Write the failing tests.**

  `tests/screens/SkillFinder/index.test.tsx` uses `mockIPC`, the way `tests/screens/SkillPreviews/index.test.tsx` does. It mocks `lib/toast` and `lib/clipboard`, and clears `localStorage` in `beforeEach`. Its fixture is a `FinderListing` with:
  - the four kits, none installed, all `on_foundry`;
  - the pending QA kit;
  - the three picks;
  - `claude: { kind: "Ready", version: "2.1.290" }`.

  Tests and their assertions:
  - `no_profile_asks_for_one`: "Pick your profile to see what's recommended." is visible, and no "Add recommended" button is shown.
  - `switching_profile_moves_badges_and_count`:
    - click radio "Developer": the button is "Add recommended skills (3)", and there are 3 "Recommended" badges;
    - click "Business Analyst": the button is "(2)";
    - `localStorage[SKILL_PROFILE_KEY]` holds `"BusinessAnalyst"`.
  - `installed_kits_lower_the_count_and_all_added_says_so`:
    - with dev-kit installed, Developer shows "(2)";
    - with org-standards, dev-kit and dba-kit all installed, it shows "All recommended skills are added".
  - `qa_shows_the_pending_kit_without_a_button`: radio "QA" shows "Test case generation kit" and "Not on phr-foundry yet". The card holding it has no button, and the count is "(1)".
  - `add_recommended_confirms_then_runs_the_profile`:
    - click the button: the dialog "Add to Claude Code?" lists org-standards, dev-kit and dba-kit;
    - click "Add": one IPC call `skill_finder_install_profile` with `{ profile: "Developer" }`.
  - `add_and_remove_each_confirm_first`:
    - `Add ba-kit` opens the dialog, and no IPC write happens before "Add". Then the write is `skill_finder_install` with `{ marketplace: "phr-foundry", plugin: "ba-kit" }`;
    - an installed pick's `Remove superpowers` opens "Remove superpowers from Claude Code?". Then the write is `skill_finder_uninstall` with `{ marketplace: "claude-plugins-official", plugin: "superpowers" }`.
  - `missing_claude_disables_every_add`: with `claude: { kind: "Missing" }`, the sentence is visible, and every button whose name starts with "Add" is disabled.
  - `too_old_shows_the_version_and_disables_add`: with `{ kind: "TooOld", version: "2.1.220" }`, "Update Claude Code to add skills from here." and "You have 2.1.220; 2.1.287 or later is needed." are visible, and Add is disabled.
  - `a_development_build_disables_add_with_the_sentence`: with `writes_refused` set to the refusal sentence, it is visible and Add is disabled.
  - `partial_add_names_the_failed_kit`: `install_profile` returns `[ok org-standards, failed dev-kit "dev-kit could not be added to Claude Code. Settings → Logs has the details.", ok dba-kit]`. Then `toast.success` is called with "Added org-standards and dba-kit.", and `toast.error` with the dev-kit sentence.
  - `offline_shows_the_note_and_keeps_add`: with `text_note` set, the note is visible and `Add ba-kit` is enabled.

  The registration tests copy the Skill previews ones:
  - `Sidebar.test.tsx`, `the Skill Finder row follows Experimental, sits after Skill previews and takes no Ctrl number`:
    - hidden with Experimental off;
    - with it on, `rows.indexOf("skill-finder") === rows.indexOf("skill-previews") + 1`;
    - `sectionShortcut("skill-finder")` is undefined, and `shortcutOrder()` is unchanged;
    - `TITLE_NOTES["skill-finder"] === "Experimental"`, and the button "Skill Finder" renders.
  - `Sidebar.test.tsx`, `Basic mode never shows the Skill Finder, even with Experimental on`.
  - `experimental.test.ts`: the `EXPERIMENTAL_SECTIONS` equality gains `"skill-finder"`.
  - `modules.test.ts`: the `sectionShown`, `leaveTarget` and `shouldLeaveHidden` assertions for `"skill-finder"`, mirroring the `"skill-previews"` block.
- [ ] **Step 2: Run the tests and confirm they fail.**

  Run: `npx vitest run tests/screens/SkillFinder tests/components/Sidebar.test.tsx tests/lib/experimental.test.ts tests/lib/modules.test.ts tests/app/CaseScreens.generator.test.tsx tests/app/CaseScreens.modeSwitch.test.tsx`
  Expected: FAIL (the screen is missing, and the section is unknown).

- [ ] **Step 3: Implement** the screen, its queries, and every registration edit above.
- [ ] **Step 4: Run the tests again.**

  Same command. Expected: PASS.
  Then run `npx vitest run tests/ui-consistency.test.ts docs-site/src/guard.test.ts` and `npx tsc --noEmit`, one at a time. Expected: PASS, and no type errors.

- [ ] **Step 5: Commit:** `feat(v2): Skill Finder screen under Tools, Experimental only`.

---

### Task 8: The whole gate, the backlog entry and the hand checks

**Files:**
- Modify: `docs/backlog.html`
- Commit together: `docs/superpowers/specs/2026-12-10-skill-finder-design.md` and `docs/superpowers/plans/2026-12-10-skill-finder.md`. If the owner says so, delete the 2026-12-09 spec and plan they supersede, or mark them superseded.

- [ ] **Step 1: The Rust suite, whole.**

  Run: `cd src-tauri && rtk proxy cargo test --tests 2>&1 | grep -E "^test result:|FAILED|panicked at"`
  Expected: every line is `test result: ok`. `#[ignore]` tests stay ignored.

- [ ] **Step 2: Fresh bindings.**

  Run `cd src-tauri && rtk proxy cargo test --test bindings 2>&1 | grep -E "^test result:|FAILED"`, then `git diff --exit-code src/bindings.ts`.
  Expected: `ok` and no diff.

- [ ] **Step 3: The frontend.** Run each of these, one at a time:
  - `npx tsc --noEmit`, which must pass;
  - `npm test`, which must pass. `tests/App.test.tsx` has a documented load flake: one failure that passes on a re-run is that flake, and two different ones are not;
  - `npm run build`, which must succeed.
- [ ] **Step 4: Labels.** Run `git diff main --name-only -- src | xargs grep -nE "(…|\.\.\.)[\"'<]"`.

  Expected: no match inside a button label or aria-label. The ui-consistency gate also checks this.

- [ ] **Step 5: Backlog.** Add an open item to `docs/backlog.html`: "Skill Finder: hand checks on the installed beta". List its checks, and note that "Claude Code must be 2.1.287 or later; the owner's machine had 2.1.220". Add two more items:
  - "Skill Finder: name the test case generation kit for QA once phr-foundry publishes it";
  - "Skill Finder: pin the command-refusal failure code (spec, Left to the builder)".

  Commit all of it with the spec and plan: `docs(v2): Skill Finder backlog entry, spec and plan`.

- [ ] **Step 6: Hand checks (the owner, on the installed beta, after release; a development build refuses writes).** First run `claude --version`, and update Claude Code if it is below 2.1.287. That is the owner's call: TCM never updates it.
  1. **Turn Experimental on**, and open Tools → Skill Finder. The four kits show with skill text, the picks show their blurbs, and the footer note is present.
  2. **Pick Developer**, then "Add recommended skills (3)". The dialog lists org-standards, dev-kit and dba-kit from hsenidBiz/phr-foundry, and says the marketplace is added first. Confirm.
     - The toast says "Added org-standards, dev-kit and dba-kit.";
     - `claude plugin list` in a terminal shows all three at user scope.
  3. **Open a new Claude Code session in a terminal.** `/plugin` or the skill list shows the dev-kit skills. Open the VS Code extension and check that it sees them too, after its reload prompt.
  4. **Remove dba-kit** from the screen and confirm. `claude plugin list` no longer shows it.
  5. **"Also worth a look"**: add superpowers. If the official marketplace was missing, the dialog said so, and it is now listed in `claude plugin marketplace list`.
  6. **Switch Basic mode on.** The Skill Finder row disappears. Switch Experimental off: it disappears too.
  7. **Optional:** with `claude` temporarily renamed, the screen shows "Claude Code isn't installed on this computer." and Add is disabled. Rename it back.

---

## Self-review notes

- **Spec coverage:**
  - Profiles and their table: Task 1.
  - phr-foundry text, first sentence and More: Tasks 2 and 6.
  - Installs through the CLI only, at user scope, with JSON on the last line: Task 3.
  - The floor, the missing, too-old and unreadable states, and the development build: Tasks 3, 4, 5 and 7.
  - The claim, Add recommended order and partial results: Task 4.
  - The command refusal and its terminal command: Tasks 3, 4 and 6.
  - The official marketplace added when missing: Task 4.
  - Offline listing: Tasks 2, 5 and 7.
  - Confirm dialogs: Tasks 6 and 7.
  - Registration behind Experimental, hidden in Basic mode, and kept out of the docs: Task 7.
  - Backlog and hand checks: Task 8.
- **Type consistency:**
  - `Profile`, `Marketplace`, `Target`, `KitText`, `SkillLine`, `Installed`, `Probe`, `Action`, `InstallOutcome` and `FinderListing` keep one name and shape from the task that defines them to every task that uses them.
  - The TS side uses the generated names: `skillFinderList`, `skillFinderInstall`, `skillFinderInstallProfile` and `skillFinderUninstall`.
- **Review Focus:** each of the five lines has its tests named in Tasks 3 to 7.
