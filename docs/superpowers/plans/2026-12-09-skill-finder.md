# Skill Finder Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An Experimental "Skill Finder" screen that installs phr-foundry kits and the owner's picks into Claude Code (user scope) through the `claude` CLI, with a profile picker, Recommended badges, and "Add recommended skills".

**Architecture:** Rust owns everything that runs or fetches. A built-in catalogue (`skill_finder/catalogue.rs`) is the only source of marketplace ids, plugin names and profile mappings. phr-foundry skill descriptions come from `skills::source::describe` (session-cached for 1 h). Every Claude Code change is a one-shot `claude plugin … --json` subprocess (`skill_finder/claude_plugins.rs`), behind Experimental, a development-build refusal, and a one-at-a-time claim (`skill_finder/install.rs`). The webview screen (`src/screens/SkillFinder/`) only shows rows and asks for confirmation.

**Tech Stack:** Rust (tokio::process, serde_json, semver, wiremock in tests), tauri-specta bindings, React 19 + TanStack Query + vitest/jsdom.

**Spec:** `docs/superpowers/specs/2026-12-09-skill-finder-design.md` (owner-approved; it wins any disagreement with this plan).

**Branch:** run on its own branch `feat/skill-finder` cut from `main` after skills Phase 2 merges (or wherever the owner slots it in, per the spec's Order section). Never on `main`.

## Global Constraints

- Rust tests only under `src-tauri/tests/suite/`, one module per file, each with a `mod` line in `suite/main.rs`. Never a `#[cfg(test)]` module in `src/`. One suite module: `cd src-tauri && cargo test --test suite <module>::`.
- The machine runs one build or test command at a time. Never set `CARGO_TARGET_DIR` / `--target-dir`.
- `src/bindings.ts` is generated: `cd src-tauri && cargo test --test bindings`. Never hand-edit it.
- Caching: Rust session tier only, through `cache::session_fresh` / `cache::session_put`, key and TTL in `cache/keys.rs`. No webview cache beyond TanStack's in-memory query.
- Colours from theme tokens only (`text-text`, `text-muted`, `bg-surface`, `border-border`, `text-danger`, `bg-accent-soft`, `text-accent`, `bg-warning/15`, `text-warning`). No hex, no Tailwind palette colours.
- Icons only from `src/lib/actionIcons.ts` (`IconDownload`, `IconRemove`, `IconRefresh`, `IconCopy`, `IconCancel`), always `aria-hidden`, never hand-sized.
- No button label or aria-label ends in "…" or "...". In-progress labels are plain words ("Adding", "Removing").
- User-facing errors name no URL and no path. Raw CLI stdout/stderr and raw GitHub errors go to `crate::applog::warn` only.
- A development build refuses every Claude Code change with `dev_identity::AI_TOOLS_REFUSED` (via `dev_identity::ai_tools_refusal(crate::ai_tools::dev_build())`). Reads (`--version`, `plugin list`, `plugin marketplace list`) are allowed in a dev build.
- Every Skill Finder command starts with `crate::experimental::require()?;` as its first statement.
- Claude Code floor for every write: `claude --version` ≥ **2.1.287**. Never pass `-y` or `--accept-command`. Every CLI argument is a `&'static str` from the catalogue or a fixed literal; nothing from fetched text, nothing through a shell string.
- Scope is always `--scope user`. Marketplace ids: `phr-foundry` (repo `hsenidBiz/phr-foundry`), `claude-plugins-official` (never added by TCM), `ui-ux-pro-max-skill` (repo `nextlevelbuilder/ui-ux-pro-max-skill`), `heydamir` (repo `heydamir/unslop`).
- One job per file. TCM's own skill library and the Settings Skills card are not changed.
- Commits: Bash heredoc `git commit -F - <<'EOF' … EOF`, subject `feat(v2): …` / `fix(v2): …`, ending with the line `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Confirm with `git log -1`.

## Review Focus

1. **Noise before the JSON.** Claude Code can print an update notice or warning before its answer. Only the last non-empty stdout line is read for an action; a list's array is read from the first line starting with `[`. Pinned by Task 3's `noise_before_the_answer_is_ignored`.
2. **The npm `claude.cmd` shim.** Most installs are a `.cmd`; it is spawned directly (std escapes arguments for `.cmd`, no `cmd /C`), with no console window, stdin null (so a `[y/N]` prompt reads EOF instead of hanging), and a timeout that kills it. Pinned by Task 3's fake-`.cmd` tests, including `a_hung_claude_times_out`.
3. **Marketplace already known.** phr-foundry added earlier by hand, or the official marketplace: never added again, and added once for several kits. Pinned by Task 4's `known_marketplace_is_not_added_again` and `add_recommended_skips_installed_kits_and_adds_the_marketplace_once`.
4. **A profile kit that is not on phr-foundry.** QA's test case generation kit is not published; a catalogue kit could also vanish from phr-foundry. Never a dead button: a "Not on phr-foundry yet" row, and Add recommended skips it with a sentence. Pinned by Task 4's `an_unpublished_kit_is_skipped_with_a_sentence` and Task 5's `qa_lists_the_pending_kit_and_no_dead_target`.
5. **GitHub unreachable or rate-limited.** The screen still shows every catalogue kit and every pick, with a "descriptions unavailable" note, and Add still works (Claude Code fetches on its own). Pinned by Task 5's `offline_still_lists_catalogue_kits_and_picks` and Task 8's `offline_shows_the_note_and_keeps_add`.

---

## File Structure

New Rust:
- `src-tauri/src/claude_cli.rs` – where the `claude` CLI is (lifted from `commands/ai_tools.rs`, pure move).
- `src-tauri/src/skill_finder/mod.rs` – module list, shared serializable types (`Profile`, `InstallOutcome`, `ClaudeState`), user-facing sentences.
- `src-tauri/src/skill_finder/catalogue.rs` – profiles, kits, picks, marketplaces (built-in table).
- `src-tauri/src/skill_finder/claude_plugins.rs` – the CLI runner and its output parsing.
- `src-tauri/src/skill_finder/install.rs` – install planning, the claim, the guarded add/remove flows.
- `src-tauri/src/skill_finder/listing.rs` – assembling `FinderListing` rows.
- `src-tauri/src/commands/skill_finder.rs` – the four Tauri commands.

Touched Rust: `src-tauri/src/lib.rs`, `src-tauri/src/commands/mod.rs`, `src-tauri/src/commands/ai_tools.rs` (locator moved out), `src-tauri/src/skills/source.rs` (`describe`, `kit_descriptions`), `src-tauri/src/cache/keys.rs`.

Rust tests (all in `src-tauri/tests/suite/`): `fake_claude.rs` (helper), `skill_finder_catalogue.rs`, `skill_finder_describe.rs`, `skill_finder_claude.rs`, `skill_finder_install.rs`, `skill_finder_listing.rs`, `skill_finder_commands.rs`; `serial.rs` gains `skill_finder()`.

New webview: `src/lib/skillProfile.ts`, `src/screens/SkillFinder/{index.tsx,useFinder.ts,ProfilePicker.tsx,KitCard.tsx,PluginConfirm.tsx,outcomes.ts}`.
Webview tests: `tests/lib/skillProfile.test.ts`, `tests/screens/SkillFinder/{parts.test.tsx,outcomes.test.ts}`, `tests/screens/SkillFinder.test.tsx`, plus additions to `tests/components/Sidebar.test.tsx`, `tests/lib/modules.test.ts`, new `tests/app/CaseScreens.skillFinder.test.tsx`.
Touched webview: `Sidebar.tsx`, `navGlyphs.tsx`, `index.css`, `app/titles.ts`, `lib/prefs.ts`, `app/lazyScreens.ts`, `app/CaseScreens.tsx`, `lib/experimental.ts`, `lib/modules.ts` (conditional), `tests/app/CaseScreens.modeSwitch.test.tsx`, `docs-site/src/guard.test.ts`, `src/bindings.ts` (generated). Docs: `docs/backlog.html`.

---

### Task 1: The catalogue

**Files:**
- Create: `src-tauri/src/skill_finder/mod.rs`, `src-tauri/src/skill_finder/catalogue.rs`
- Modify: `src-tauri/src/lib.rs` (add `pub mod skill_finder;` beside `pub mod ai_tools;`)
- Test: `src-tauri/tests/suite/skill_finder_catalogue.rs` (+ `mod skill_finder_catalogue;` in `suite/main.rs`)

**Interfaces:**
- Produces (in `skill_finder/mod.rs`):
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)] pub enum Profile { Developer, BusinessAnalyst, Dba, Qa }`, `pub const ALL_PROFILES: [Profile; 4]` in that order.
  - `pub mod catalogue; pub mod claude_plugins; pub mod install; pub mod listing;` (declare each module in the task that creates it).
- Produces (in `catalogue.rs`):
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct Marketplace { pub id: &'static str, pub repo: Option<&'static str>, pub source: &'static str }` – `repo: None` means TCM never runs `marketplace add` for it; `source` is the text the confirm dialog shows.
  - `pub const PHR_FOUNDRY: Marketplace = { id: "phr-foundry", repo: Some("hsenidBiz/phr-foundry"), source: "hsenidBiz/phr-foundry" }`
  - `pub const OFFICIAL: Marketplace = { id: "claude-plugins-official", repo: None, source: "Anthropic's official marketplace" }`
  - `pub const UI_UX_PRO_MAX: Marketplace = { id: "ui-ux-pro-max-skill", repo: Some("nextlevelbuilder/ui-ux-pro-max-skill"), source: "nextlevelbuilder/ui-ux-pro-max-skill" }`
  - `pub const HEYDAMIR: Marketplace = { id: "heydamir", repo: Some("heydamir/unslop"), source: "heydamir/unslop" }`
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct Target { pub plugin: &'static str, pub marketplace: Marketplace }` with `pub fn id(&self) -> String` returning `"{plugin}@{marketplace.id}"`.
  - `pub const KITS: [&str; 4] = ["org-standards", "dev-kit", "ba-kit", "dba-kit"];` (phr-foundry kits, in display order)
  - `pub const QA_PENDING: &str = "Test case generation kit";`
  - `pub struct Pick { pub name: &'static str, pub plugin: &'static str, pub marketplace: Marketplace, pub blurb: &'static str }`, `pub const PICKS: [Pick; 3]`
  - `pub fn recommended(p: Profile) -> &'static [&'static str]`
  - `pub fn pending(p: Profile) -> &'static [&'static str]`
  - `pub fn profile_label(p: Profile) -> &'static str`
  - `pub fn kit_target(kit: &str) -> Option<Target>` (catalogue kits only, marketplace `PHR_FOUNDRY`)
  - `pub fn target(marketplace: &str, plugin: &str) -> Option<Target>` (catalogue kits and picks; returns the catalogue's `&'static str`s, never the arguments)

Pinned values:
- `recommended`: Developer → `["org-standards", "dev-kit", "dba-kit"]`; BusinessAnalyst → `["org-standards", "ba-kit"]`; Dba → `["org-standards", "dba-kit"]`; Qa → `["org-standards"]`.
- `pending`: Qa → `[QA_PENDING]`; every other profile → `[]`. (The QA kit's plugin name is unknown until it is published; adding it is a catalogue change and a TCM release, the trade-off the spec's owner ruling accepts.)
- Labels: "Developer", "Business Analyst", "DBA", "QA".
- Picks, in this order:
  - `{ name: "superpowers", plugin: "superpowers", marketplace: OFFICIAL, blurb: "A steady way of working for Claude Code: talk the idea through, write a plan, then build it test-first with a review between steps." }`
  - `{ name: "ui-ux-pro-max", plugin: "ui-ux-pro-max", marketplace: UI_UX_PRO_MAX, blurb: "Design guidance for building screens: styles, colour palettes, font pairings and UX rules for the common web and mobile stacks." }`
  - `{ name: "unslop", plugin: "unslop", marketplace: HEYDAMIR, blurb: "Turns a generic, AI-looking interface into a designed one with its own character: spacing, colour, type, icons and copy." }`

- [ ] **Step 1: Re-check the two third-party marketplace ids, read-only.** These values were read on 2026-12-09; confirm they still hold before pinning them:

```bash
gh api repos/heydamir/unslop/contents/.claude-plugin/marketplace.json --jq .content | base64 -d
gh api repos/nextlevelbuilder/ui-ux-pro-max-skill/contents/.claude-plugin/marketplace.json --jq .content | base64 -d
```
Expected: the first has top-level `"name": "heydamir"` and a plugin `"name": "unslop"`; the second has `"name": "ui-ux-pro-max-skill"` and a plugin `"name": "ui-ux-pro-max"`. If either differs, use what the file says (the marketplace id is the top-level `name`, the plugin is `plugins[].name`) and note it in the commit message.

- [ ] **Step 2: Write the failing tests** in `skill_finder_catalogue.rs`:

```rust
use v2_lib::skill_finder::catalogue::*;
use v2_lib::skill_finder::{Profile, ALL_PROFILES};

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
}

#[test]
fn picks_have_fixed_marketplaces() {
    let ids: Vec<String> = PICKS.iter().map(|p| Target { plugin: p.plugin, marketplace: p.marketplace }.id()).collect();
    assert_eq!(ids, ["superpowers@claude-plugins-official", "ui-ux-pro-max@ui-ux-pro-max-skill", "unslop@heydamir"]);
    assert_eq!(OFFICIAL.repo, None, "the official marketplace is never added by TCM");
    for p in PICKS {
        assert!(!p.blurb.is_empty() && !p.blurb.contains("http"));
    }
}

#[test]
fn target_returns_catalogue_strings_only() {
    let t = target("phr-foundry", "dev-kit").unwrap();
    assert_eq!(t.id(), "dev-kit@phr-foundry");
    assert!(target("phr-foundry", "dev-kit; rm").is_none());
    assert!(target("evil/repo", "dev-kit").is_none());
    assert!(target("phr-foundry", "superpowers").is_none(), "a pick lives in its own marketplace");
    assert_eq!(target("heydamir", "unslop").unwrap().marketplace.repo, Some("heydamir/unslop"));
}

#[test]
fn every_argument_string_is_shell_plain() {
    let plain = |s: &str| s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c));
    for kit in KITS { assert!(plain(kit)); }
    for p in PICKS {
        assert!(plain(p.plugin) && plain(p.marketplace.id));
        if let Some(r) = p.marketplace.repo { assert!(plain(r)); }
    }
}
```

- [ ] **Step 3: Run them to verify they fail**: `cd src-tauri && cargo test --test suite skill_finder_catalogue::` → compile error (module missing).
- [ ] **Step 4: Implement** `skill_finder/mod.rs` (Profile, ALL_PROFILES, `pub mod catalogue;`) and `catalogue.rs` with the pinned values.
- [ ] **Step 5: Run them to verify they pass**: same command → 4 passed.
- [ ] **Step 6: Commit** `feat(v2): skill finder catalogue of profiles, kits and picks`.

---

### Task 2: `describe` – skill descriptions from phr-foundry, and the cache key

**Files:**
- Modify: `src-tauri/src/skills/source.rs` (add types + two fns at the end; nothing existing changes – `Kit` and `Listing` keep their fields, because tests construct them)
- Modify: `src-tauri/src/cache/keys.rs` (after `skills_listing`)
- Test: `src-tauri/tests/suite/skill_finder_describe.rs` (+ `mod` line)

**Interfaces:**
- Consumes: `FoundrySource`, `Listing`, `AvailableSkill`, `sentence`, `MARKETPLACE`, `parse_marketplace`, `skill_md::front_matter_value`.
- Produces (in `skills/source.rs`):
  - `pub const MAX_SKILL_MD_BYTES: u64 = 64 * 1024;`
  - `#[derive(Clone, Debug, PartialEq)] pub struct SkillText { pub name: String, pub description: Option<String> }`
  - `#[derive(Clone, Debug, PartialEq)] pub struct KitSkills { pub kit: String, pub description: Option<String>, pub skills: Vec<SkillText> }`
  - `pub fn kit_descriptions(text: &str) -> std::collections::BTreeMap<String, String>` – kit folder name (from `./plugins/<n>`, same filter as `parse_marketplace`) → trimmed non-empty `description`.
  - `pub async fn describe<S: FoundrySource>(source: &S, listing: &Listing) -> Result<Vec<KitSkills>, String>`
- Produces (in `cache/keys.rs`): `pub const SKILL_FINDER_LISTING_TTL: Duration = Duration::from_secs(60 * 60);` and `pub fn skill_finder_listing() -> String` returning `"skill-finder-listing:phr-foundry"`, with a doc line saying it holds `Vec<KitSkills>` in the session tier only.

`describe` rules:
- Reads `MARKETPLACE` once at `listing.commit` (1 MiB cap, as `list_available`); a failure there is the whole result's `Err(sentence(e, "reading marketplace.json"))`.
- One `KitSkills` per kit `parse_marketplace` returns, in marketplace order, including kits with no skills; its skills are `listing.skills` with that `kit`, in listing order.
- Each skill: `source.file(commit, "{path}/SKILL.md", MAX_SKILL_MD_BYTES)`. Any failure (too big, network, rate limit, not UTF-8) → that skill's `description: None` and one `applog::warn("skills: describing {kit}/{name}: {raw}")`; the rest continue.
- `description` = `front_matter_value(text, "description")`, trimmed, `None` when empty or when it is exactly `>`, `>-`, `|` or `|-` (block scalars are not supported).

- [ ] **Step 1: Write the failing tests** (wiremock loopback, following `skills_source.rs`: `GithubFoundry::loopback(server.address().port())`, raw files under `/raw/hsenidBiz/phr-foundry/{SHA}/…`):

```rust
#[test]
fn kit_descriptions_follow_the_plugin_folders() {
    let text = r#"{"plugins":[{"name":"dev-kit","source":"./plugins/dev-kit","description":"  Build tools. "},
        {"name":"x","source":"https://example.com/x","description":"skipped"},{"name":"ba-kit","source":"./plugins/ba-kit"}]}"#;
    let m = kit_descriptions(text);
    assert_eq!(m.get("dev-kit").map(String::as_str), Some("Build tools."));
    assert_eq!(m.len(), 1);
}

#[tokio::test]
async fn describe_reads_each_skill_md_front_matter() {
    // mount: marketplace.json with dev-kit ("Build tools.") and ba-kit (no skills);
    // plugins/dev-kit/skills/phx-a/SKILL.md = "---\nname: phx-a\ndescription: Does A. Then B.\n---\n# a"
    // plugins/dev-kit/skills/phx-b/SKILL.md = "# no front matter"
    let kits = describe(&source, &listing_of(&["phx-a", "phx-b"])).await.unwrap();
    assert_eq!(kits.len(), 2);
    assert_eq!((kits[0].kit.as_str(), kits[0].description.as_deref()), ("dev-kit", Some("Build tools.")));
    assert_eq!(kits[0].skills[0].description.as_deref(), Some("Does A. Then B."));
    assert_eq!(kits[0].skills[1].description, None);
    assert!(kits[1].skills.is_empty());
}

#[tokio::test]
async fn an_oversized_skill_md_is_refused_and_the_rest_still_described() {
    // phx-a SKILL.md body = 65 * 1024 bytes after a valid front matter; phx-b normal
    let kits = describe(&source, &listing_of(&["phx-a", "phx-b"])).await.unwrap();
    assert_eq!(kits[0].skills[0].description, None);
    assert!(kits[0].skills[1].description.is_some());
}

#[tokio::test]
async fn a_folded_description_is_not_shown_as_a_marker() {
    // SKILL.md = "---\ndescription: >\n  long text\n---\n"
    assert_eq!(describe(&source, &listing_of(&["phx-a"])).await.unwrap()[0].skills[0].description, None);
}

#[tokio::test]
async fn marketplace_failure_is_a_sentence_without_a_url() {
    // marketplace.json answers 500
    let err = describe(&source, &listing_of(&["phx-a"])).await.unwrap_err();
    assert_eq!(err, LIST_FAILED);
    assert!(!err.contains("http"));
}
```
(`listing_of` builds a `Listing` with `commit: SHA` and `AvailableSkill { kit: "dev-kit", path: "plugins/dev-kit/skills/<n>", .. }` rows, as `skills_commands.rs` does.)

- [ ] **Step 2: Run** `cargo test --test suite skill_finder_describe::` → compile errors (`describe` undefined).
- [ ] **Step 3: Implement** `kit_descriptions`, `describe`, the two types and the cache key. Add the cache key's doc comment in the style of `skills_listing`.
- [ ] **Step 4: Run** the same command → 5 passed. Then `cargo test --test suite skills_source::` → still green.
- [ ] **Step 5: Commit** `feat(v2): describe phr-foundry skills from their SKILL.md front matter`.

---

### Task 3: Finding and running the `claude` CLI

**Files:**
- Create: `src-tauri/src/claude_cli.rs`; `src-tauri/src/skill_finder/claude_plugins.rs`
- Modify: `src-tauri/src/lib.rs` (`pub mod claude_cli;`), `src-tauri/src/skill_finder/mod.rs` (`pub mod claude_plugins;` + `ClaudeState`), `src-tauri/src/commands/ai_tools.rs` (pure move out)
- Test: `src-tauri/tests/suite/fake_claude.rs` (helper, `pub`), `src-tauri/tests/suite/skill_finder_claude.rs` (+ `mod` lines for both)

**Interfaces:**
- Produces (in `claude_cli.rs`), a pure move from `commands/ai_tools.rs` – behaviour unchanged:
  - `pub fn home_dir() -> String`, `pub fn appdata_dir() -> String` (moved; `commands/ai_tools.rs` imports them)
  - `pub fn at_install_paths() -> Option<PathBuf>` (was `claude_cli()`)
  - `pub fn pick_from_where(stdout: &str) -> Option<PathBuf>` (the `.exe`/`.cmd`/`.bat` line filter that `claude_on_path` used)
  - `pub fn on_path() -> Option<PathBuf>` (`where claude`, no window, then `pick_from_where`)
  - `pub fn find() -> Option<PathBuf>` = `at_install_paths().or_else(on_path)`
  - In `commands/ai_tools.rs`: delete `claude_cli`; `claude_on_path()` stays as the one-line wrapper `crate::claude_cli::on_path().unwrap_or_else(|| PathBuf::from("claude"))`; every `claude_cli()` call becomes `crate::claude_cli::at_install_paths()`. `CREATE_NO_WINDOW` stays where the other commands use it.
- Produces (in `skill_finder/mod.rs`):
  - `#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)] #[serde(tag = "kind")] pub enum ClaudeState { Missing, TooOld { version: String }, Unreadable, Ready { version: String } }`
- Produces (in `claude_plugins.rs`):
  - `pub const MIN_VERSION: &str = "2.1.287";`
  - `pub struct ClaudeCli { program: PathBuf, cwd: Option<PathBuf>, quick: Duration, slow: Duration }`
  - `impl ClaudeCli { pub fn find() -> Option<Self>; pub fn at(program: PathBuf) -> Self; pub fn with_timeouts(self, quick: Duration, slow: Duration) -> Self; pub fn program(&self) -> &Path }` – `find` uses `crate::claude_cli::find()` with `cwd = Some(home_dir())` when that is non-empty; `at` sets no cwd. Defaults: `quick` 60 s (version and lists), `slow` 300 s (add, install, uninstall).
  - `pub async fn version(&self) -> Result<semver::Version, String>` – runs `["--version"]`.
  - `pub async fn installed(&self) -> Result<Vec<String>, String>` – runs `["plugin", "list", "--json"]`; the `id` of every entry whose `scope` is `"user"`.
  - `pub async fn marketplaces(&self) -> Result<Vec<String>, String>` – runs `["plugin", "marketplace", "list", "--json"]`; every entry's `name`.
  - `pub async fn add_marketplace(&self, repo: &'static str) -> Action` – `["plugin", "marketplace", "add", repo, "--scope", "user", "--json"]`
  - `pub async fn install(&self, t: Target) -> Action` – `["plugin", "install", "<id>", "--scope", "user", "--json"]`
  - `pub async fn uninstall(&self, t: Target) -> Action` – `["plugin", "uninstall", "<id>", "--scope", "user", "--json"]`
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Action { Done, AlreadyDone, NeedsTerminal, TimedOut, Failed }`
  - `pub async fn probe(cli: Option<&ClaudeCli>) -> (ClaudeState, Vec<String>)` – Missing for `None`; version unreadable → `Unreadable`; below `MIN_VERSION` → `TooOld { version }`; else `installed()` (failure → `Unreadable`) → `Ready { version }` with the ids.
  - Pure, public for tests: `pub fn parse_version(stdout: &str) -> Option<semver::Version>` (first whitespace token of the first non-empty line), `pub fn meets_floor(v: &semver::Version) -> bool`, `pub fn last_json_object(stdout: &str) -> Option<serde_json::Map<String, serde_json::Value>>` (the LAST non-empty line only), `pub fn json_array(stdout: &str) -> Option<Vec<serde_json::Value>>` (from the first line whose trimmed text starts with `[` to the end), `pub fn read_action(exit_ok: bool, stdout: &str, stderr: &str) -> Action`.

Run rules (one private `async fn run(&self, args: &[&str], timeout: Duration) -> Result<(bool, String, String), RunError>` mirroring `db/sqlcmd.rs`): `tokio::process::Command::new(&self.program)`, args as separate strings, `stdin(Stdio::null())`, piped stdout/stderr, `kill_on_drop(true)`, `creation_flags(CREATE_NO_WINDOW)` on Windows, `current_dir(cwd)` when set, `tokio::time::timeout`. Output decoded with `from_utf8_lossy`. Spawn error, timeout, non-zero exit and every non-`Done` action log one `applog::warn("skill finder: claude {args}: exit {code}, stdout {..}, stderr {..}")` (stdout/stderr trimmed, capped at 2 000 chars each).

`read_action` precedence: stdout or stderr contains `Run this command now` → `NeedsTerminal`; else a last-line object with `failureCode == "already_in_goal_state"` → `AlreadyDone`; else object `outcome == "ok"` → `Done`, other object → `Failed`; no object: `exit_ok` → `Done`, else `Failed`. A timeout is `TimedOut` (decided in the caller of `run`).

- [ ] **Step 1: Write the fake CLI helper** `suite/fake_claude.rs`. `pub struct FakeClaude { dir: tempfile::TempDir }` with `pub fn new() -> Self`, `pub fn path(&self) -> PathBuf` (the `.cmd`), `pub fn answer(&self, key: &str, stdout: &str, code: i32)`, `pub fn calls(&self) -> Vec<String>` (lines of `calls.txt`, trimmed; empty when the file is absent), `pub fn cli(&self) -> ClaudeCli` (`ClaudeCli::at(self.path())`). The script, written by `new()` (Windows only; the whole module is `#![cfg(windows)]`):

```bat
@echo off
>>"%~dp0calls.txt" echo(%*
set KEY=%1
if not "%2"=="" set KEY=%2
if "%2"=="marketplace" set KEY=marketplace-%3
if exist "%~dp0%KEY%.hang" ping -n 6 127.0.0.1 >nul
if exist "%~dp0%KEY%.out" type "%~dp0%KEY%.out"
set CODE=0
if exist "%~dp0%KEY%.code" set /p CODE=<"%~dp0%KEY%.code"
exit /b %CODE%
```
Keys: `--version`, `list`, `marketplace-list`, `marketplace-add`, `install`, `uninstall`. `answer` writes `<key>.out` and `<key>.code`; `pub fn hang(&self, key: &str)` writes an empty `<key>.hang` marker (about 5 s of `ping`, longer than the test's 1 s timeout). Write the files with `\r\n` line ends. This script is a starting point: if a `%`-expansion or quoting detail misbehaves on the runner, fix the script, not the assertions.

- [ ] **Step 2: Write the failing tests** in `skill_finder_claude.rs` (`#[cfg(windows)]` on each process test; the pure ones run everywhere). Imports: `v2_lib::claude_cli::pick_from_where`, `v2_lib::skill_finder::claude_plugins::*`, `v2_lib::skill_finder::catalogue::kit_target`, `v2_lib::skill_finder::ClaudeState`, `crate::fake_claude::FakeClaude`, `std::{path::PathBuf, time::Duration}`.

```rust
#[test]
fn the_where_filter_keeps_runnable_files() {
    assert_eq!(pick_from_where("C:\\a\\claude\r\nC:\\a\\claude.cmd\r\n"), Some(PathBuf::from("C:\\a\\claude.cmd")));
    assert_eq!(pick_from_where(""), None);
}

#[test]
fn versions_and_the_floor() {
    let v = |s| parse_version(s).unwrap();
    assert!(!meets_floor(&v("2.1.220 (Claude Code)")));
    assert!(meets_floor(&v("2.1.287 (Claude Code)")));
    assert!(meets_floor(&v("2.2.0 (Claude Code)")));
    assert_eq!(parse_version("command not found"), None);
}

#[test]
fn noise_before_the_answer_is_ignored() {
    let out = "Update available: 2.1.300\n{\"command\":\"plugin install\",\"outcome\":\"ok\",\"message\":\"Installed\"}\n";
    assert_eq!(read_action(true, out, ""), Action::Done);
    let failed = "{\"outcome\":\"failed\",\"message\":\"x\"}\nsome trailing text\n";
    assert_eq!(read_action(false, failed, ""), Action::Failed, "only the last line counts");
    let goal = "{\"outcome\":\"failed\",\"failureCode\":\"already_in_goal_state\",\"message\":\"x\"}";
    assert_eq!(read_action(false, goal, ""), Action::AlreadyDone);
    assert_eq!(read_action(false, "", "Run this command now? [y/N]"), Action::NeedsTerminal);
    let list = "warning: cache refreshed\n[\n  {\"id\": \"a@b\", \"scope\": \"user\"}\n]\n";
    assert_eq!(json_array(list).unwrap().len(), 1);
}

#[tokio::test]
async fn lists_read_only_user_scope_plugins_and_marketplace_names() {
    let fake = FakeClaude::new();
    fake.answer("list", r#"[{"id":"superpowers@claude-plugins-official","scope":"user","enabled":true},
        {"id":"dev-kit@phr-foundry","scope":"project","enabled":true}]"#, 0);
    fake.answer("marketplace-list", r#"[{"name":"claude-plugins-official","source":"github"},{"name":"phr-foundry","source":"github"}]"#, 0);
    let cli = fake.cli();
    assert_eq!(cli.installed().await.unwrap(), ["superpowers@claude-plugins-official"]);
    assert_eq!(cli.marketplaces().await.unwrap(), ["claude-plugins-official", "phr-foundry"]);
}

#[tokio::test]
async fn install_passes_catalogue_arguments_and_never_auto_accepts() {
    let fake = FakeClaude::new();
    fake.answer("install", r#"{"command":"plugin install","outcome":"ok","message":"ok","pluginId":"dev-kit@phr-foundry"}"#, 0);
    let t = v2_lib::skill_finder::catalogue::kit_target("dev-kit").unwrap();
    assert_eq!(fake.cli().install(t).await, Action::Done);
    assert_eq!(fake.calls(), ["plugin install dev-kit@phr-foundry --scope user --json"]);
    assert!(!fake.calls()[0].contains("-y") && !fake.calls()[0].contains("accept"));
}

#[tokio::test]
async fn a_failed_exit_is_failed() {
    let fake = FakeClaude::new();
    fake.answer("uninstall", r#"{"outcome":"failed","failureCode":"not_found","message":"nope"}"#, 1);
    assert_eq!(fake.cli().uninstall(kit_target("dev-kit").unwrap()).await, Action::Failed);
}

#[tokio::test]
async fn a_hung_claude_times_out() {
    let fake = FakeClaude::new();
    fake.hang("install");
    let cli = fake.cli().with_timeouts(Duration::from_secs(1), Duration::from_secs(1));
    assert_eq!(cli.install(kit_target("dev-kit").unwrap()).await, Action::TimedOut);
}

#[tokio::test]
async fn probe_states() {
    assert_eq!(probe(None).await, (ClaudeState::Missing, vec![]));
    let old = FakeClaude::new();
    old.answer("--version", "2.1.220 (Claude Code)", 0);
    assert_eq!(probe(Some(&old.cli())).await.0, ClaudeState::TooOld { version: "2.1.220".into() });
    let ok = FakeClaude::new();
    ok.answer("--version", "2.1.290 (Claude Code)", 0);
    ok.answer("list", "[]", 0);
    assert_eq!(probe(Some(&ok.cli())).await, (ClaudeState::Ready { version: "2.1.290".into() }, vec![]));
    let broken = FakeClaude::new();
    broken.answer("--version", "2.1.290 (Claude Code)", 0);
    broken.answer("list", "not json", 1);
    assert_eq!(probe(Some(&broken.cli())).await.0, ClaudeState::Unreadable);
}
```

- [ ] **Step 3: Run** `cargo test --test suite skill_finder_claude::` → compile errors.
- [ ] **Step 4: Move the locator** into `claude_cli.rs` (cut/paste, keep the doc comments that explain why it is not a PATH lookup), and point `commands/ai_tools.rs` at it. Run `cargo test --test suite ai_tools::` → still green (this proves the move is pure).
- [ ] **Step 5: Implement** `ClaudeState` and `claude_plugins.rs` as specified.
- [ ] **Step 6: Run** `cargo test --test suite skill_finder_claude::` → all pass.
- [ ] **Step 7: Commit** `feat(v2): one claude CLI locator, and a JSON-reading plugin runner for the skill finder`.

---

### Task 4: Install planning, the claim and the guarded flows

**Files:**
- Create: `src-tauri/src/skill_finder/install.rs`
- Modify: `src-tauri/src/skill_finder/mod.rs` (`pub mod install;`, `InstallOutcome`, sentences)
- Modify: `src-tauri/tests/suite/serial.rs` (add `skill_finder()`)
- Test: `src-tauri/tests/suite/skill_finder_install.rs` (+ `mod` line)

**Interfaces:**
- Consumes: `Target`, `Marketplace`, `kit_target`, `recommended` (Task 1); `ClaudeCli`, `Action`, `parse_version`, `meets_floor` (Task 3).
- Produces (in `skill_finder/mod.rs`):
  - `#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)] pub struct InstallOutcome { pub plugin: String, pub marketplace: String, pub ok: bool, pub message: String, pub terminal_command: Option<String> }`
  - Sentences (exact):
    - `pub const MISSING: &str = "Claude Code isn't installed on this computer.";`
    - `pub const TOO_OLD: &str = "Update Claude Code to add skills from here.";`
    - `pub const UNREADABLE: &str = "Claude Code didn't answer as expected. Refresh to try again. Settings → Logs has the details.";`
    - `pub const BUSY: &str = "Another skill is being added or removed. Try again when it finishes.";`
    - `pub const NOT_IN_CATALOGUE: &str = "TCM can't add that skill. Refresh the list.";`
    - `pub fn too_old_detail(version: &str) -> String` → `"{TOO_OLD} This computer has Claude Code {version}; adding skills here needs {MIN_VERSION} or later."`
    - `added(p)` → `"{p} was added to Claude Code."`; `already_added(p)` → `"{p} was already in Claude Code."`; `removed(p)` → `"{p} was removed from Claude Code."`; `already_removed(p)` → `"{p} was not in Claude Code."`
    - `add_failed(p)` → `"{p} could not be added. Settings → Logs has the details."`; `remove_failed(p)` → `"{p} could not be removed. Settings → Logs has the details."`
    - `marketplace_failed(m, p)` → `"The {m} marketplace could not be added to Claude Code, so {p} was not added. Settings → Logs has the details."`
    - `add_timed_out(p)` → `"Claude Code didn't finish adding {p} in time. Refresh to see whether it was added. Settings → Logs has the details."`; `remove_timed_out(p)` → `"Claude Code didn't finish removing {p} in time. Refresh to see whether it was removed. Settings → Logs has the details."`
    - `terminal_command(t)` → `"claude plugin install {id} --scope user"`; `needs_terminal(t)` → `"This plugin runs its own install command; add it from a terminal with {terminal_command(t)}"`
    - `not_published(kit)` → `"{kit} isn't on phr-foundry yet, so it was skipped."`
- Produces (in `install.rs`):
  - `#[derive(Clone, Debug, PartialEq)] pub enum Step { AddMarketplace(Marketplace), Install(Target), Skip(Target) }` – `Skip` = not on phr-foundry.
  - `pub fn plan_installs(targets: &[Target], known_marketplaces: &[String], installed: &[String], unpublished: &[&str]) -> Vec<Step>`
  - `pub async fn run_plan(cli: &ClaudeCli, steps: &[Step]) -> Vec<InstallOutcome>`
  - `pub async fn add(cli: Option<ClaudeCli>, dev: bool, targets: &[Target], unpublished: &[&str]) -> Result<Vec<InstallOutcome>, String>`
  - `pub async fn remove(cli: Option<ClaudeCli>, dev: bool, target: Target) -> Result<InstallOutcome, String>`

`plan_installs` rules, in target order: a target whose `id()` is in `installed` produces no step; a phr-foundry target whose plugin is in `unpublished` → `Skip`; otherwise, if its marketplace has `repo: Some(_)`, its `id` is not in `known_marketplaces`, and no earlier step added it → `AddMarketplace` first; then `Install`.

`run_plan` rules: steps run one after another; a failed or timed-out `AddMarketplace` makes each later `Install` of that marketplace an outcome `marketplace_failed` without spawning; `Install` maps `Done → added`, `AlreadyDone → already_added` (both `ok: true`), `NeedsTerminal → needs_terminal` + `terminal_command`, `TimedOut → add_timed_out`, `Failed → add_failed` (all `ok: false`); `Skip → not_published` (`ok: false`). `AddMarketplace` itself yields no outcome.

`add` / `remove` guard order (each a single early return): `dev_identity::ai_tools_refusal(dev)` → `Err(AI_TOOLS_REFUSED)`; `Claim::take()` (a private `AtomicBool` claim released on drop, exactly the `skills/install.rs` pattern, its own static) → `Err(BUSY)`; `cli` `None` → `Err(MISSING)`; version unreadable → `Err(UNREADABLE)`; below floor → `Err(TOO_OLD)`; then `add` reads `marketplaces()` and `installed()` (either failing → `Err(UNREADABLE)`), plans and runs. `add` with a single already-installed target returns `vec![already_added outcome]` rather than an empty list. `remove` runs `uninstall`: `Done → removed`, `AlreadyDone → already_removed` (ok), `TimedOut → remove_timed_out`, else `remove_failed`.

- [ ] **Step 1: Add the serial lock** to `suite/serial.rs`:

```rust
/// The Skill Finder claim (`skill_finder::install`): one add or remove at a
/// time, process-wide, so a claim held by one test refuses another's. Taken
/// by every test that calls `add` or `remove`. Held alone.
pub fn skill_finder() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}
```

- [ ] **Step 2: Write the failing tests**:

```rust
fn kit(k: &str) -> Target { kit_target(k).unwrap() }

#[test]
fn add_recommended_skips_installed_kits_and_adds_the_marketplace_once() {
    let targets: Vec<Target> = recommended(Profile::Developer).iter().map(|k| kit(k)).collect();
    let steps = plan_installs(&targets, &[], &["org-standards@phr-foundry".into()], &[]);
    assert_eq!(steps, vec![Step::AddMarketplace(PHR_FOUNDRY), Step::Install(kit("dev-kit")), Step::Install(kit("dba-kit"))]);
}

#[test]
fn known_marketplace_is_not_added_again() {
    let steps = plan_installs(&[kit("ba-kit")], &["phr-foundry".into()], &[], &[]);
    assert_eq!(steps, vec![Step::Install(kit("ba-kit"))]);
    let sp = target("claude-plugins-official", "superpowers").unwrap();
    assert_eq!(plan_installs(&[sp], &[], &[], &[]), vec![Step::Install(sp)], "the official marketplace is never added");
}

#[test]
fn an_unpublished_kit_is_skipped_with_a_sentence() {
    assert_eq!(plan_installs(&[kit("dba-kit")], &["phr-foundry".into()], &[], &["dba-kit"]), vec![Step::Skip(kit("dba-kit"))]);
}

#[test]
fn a_development_build_refuses_before_running_anything() {
    let _g = crate::serial::skill_finder();
    let fake = FakeClaude::new();
    let rt = tokio::runtime::Runtime::new().unwrap();
    assert_eq!(rt.block_on(add(Some(fake.cli()), true, &[kit("dev-kit")], &[])), Err(AI_TOOLS_REFUSED.to_string()));
    assert_eq!(rt.block_on(remove(Some(fake.cli()), true, kit("dev-kit"))), Err(AI_TOOLS_REFUSED.to_string()));
    assert!(fake.calls().is_empty());
}

#[tokio::test]
async fn no_claude_and_old_claude_are_sentences() {
    let _g = crate::serial::skill_finder();
    assert_eq!(add(None, false, &[kit("dev-kit")], &[]).await, Err(MISSING.to_string()));
    let old = FakeClaude::new();
    old.answer("--version", "2.1.268 (Claude Code)", 0);
    assert_eq!(add(Some(old.cli()), false, &[kit("dev-kit")], &[]).await, Err(TOO_OLD.to_string()));
    assert_eq!(old.calls(), ["--version"]);
}

#[tokio::test]
async fn a_partial_result_reports_each_kit() {
    let _g = crate::serial::skill_finder();
    let fake = FakeClaude::new();
    fake.answer("--version", "2.1.290 (Claude Code)", 0);
    fake.answer("list", "[]", 0);
    fake.answer("marketplace-list", r#"[{"name":"phr-foundry"}]"#, 0);
    fake.answer("install", r#"{"outcome":"failed","message":"boom"}"#, 1);
    let out = add(Some(fake.cli()), false, &[kit("org-standards"), kit("ba-kit")], &[]).await.unwrap();
    assert_eq!(out.len(), 2);
    assert!(out.iter().all(|o| !o.ok && o.message == add_failed(&o.plugin)));
    assert!(out.iter().all(|o| !o.message.contains("boom")), "CLI text stays in the log");
}

#[tokio::test]
async fn a_failed_marketplace_add_spawns_no_install() {
    let _g = crate::serial::skill_finder();
    // version ok, list "[]", marketplace-list "[]", marketplace-add exit 1
    let out = add(Some(fake.cli()), false, &[kit("org-standards"), kit("dev-kit")], &[]).await.unwrap();
    assert_eq!(out[0].message, marketplace_failed("phr-foundry", "org-standards"));
    assert!(!fake.calls().iter().any(|c| c.starts_with("plugin install")));
    assert_eq!(fake.calls().iter().filter(|c| c.starts_with("plugin marketplace add hsenidBiz/phr-foundry --scope user --json")).count(), 1);
}

#[tokio::test]
async fn a_command_source_plugin_gets_the_terminal_line() {
    let _g = crate::serial::skill_finder();
    // version ok, lists ok, install stdout "Run this command now? [y/N]" exit 1
    let o = &add(Some(fake.cli()), false, &[kit("dev-kit")], &[]).await.unwrap()[0];
    assert_eq!(o.terminal_command.as_deref(), Some("claude plugin install dev-kit@phr-foundry --scope user"));
    assert!(o.message.starts_with("This plugin runs its own install command; add it from a terminal with "));
}

#[tokio::test]
async fn busy_while_another_add_holds_the_claim() {
    let _g = crate::serial::skill_finder();
    // fake with install hang (ping) and version/lists ok; start add() in a spawned task,
    // wait until calls() shows "plugin install", then a second add() returns Err(BUSY)
}
```

- [ ] **Step 3: Run** `cargo test --test suite skill_finder_install::` → compile errors.
- [ ] **Step 4: Implement** the outcome type, sentences, `plan_installs`, `run_plan`, the claim, `add`, `remove`.
- [ ] **Step 5: Run** the same command → all pass.
- [ ] **Step 6: Commit** `feat(v2): skill finder install plan, claim and guarded add/remove`.

---

### Task 5: The finder listing

**Files:**
- Create: `src-tauri/src/skill_finder/listing.rs`
- Modify: `src-tauri/src/skill_finder/mod.rs` (`pub mod listing;`)
- Test: `src-tauri/tests/suite/skill_finder_listing.rs` (+ `mod` line)

**Interfaces:**
- Consumes: catalogue (Task 1), `KitSkills`/`SkillText` (Task 2), `ClaudeState`, `MIN_VERSION` (Task 3), sentences (Task 4).
- Produces (all `#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)]`):
  - `pub struct FinderSkill { pub name: String, pub summary: Option<String>, pub description: Option<String> }`
  - `pub struct KitRow { pub marketplace: String, pub source: String, pub kit: String, pub description: Option<String>, pub skills: Vec<FinderSkill>, pub installed: bool, pub recommended_for: Vec<Profile>, pub on_foundry: Option<bool>, pub addable: bool }`
  - `pub struct PickRow { pub name: String, pub plugin: String, pub marketplace: String, pub source: String, pub blurb: String, pub installed: bool }`
  - `pub struct ProfileRow { pub profile: Profile, pub label: String, pub kits: Vec<String>, pub pending: Vec<String> }`
  - `pub struct FinderListing { pub kits: Vec<KitRow>, pub picks: Vec<PickRow>, pub profiles: Vec<ProfileRow>, pub claude: ClaudeState, pub claude_note: Option<String>, pub descriptions_note: Option<String> }`
  - `pub fn first_sentence(text: &str) -> String`
  - `pub fn unpublished(foundry: Option<&[KitSkills]>) -> Vec<&'static str>` – catalogue kits absent from `foundry`; empty when `None` (unknown means try).
  - `pub fn build_listing(foundry: Result<&[KitSkills], &str>, installed: &[String], claude: ClaudeState) -> FinderListing`

Rules:
- `first_sentence`: trimmed text up to and including the first `.`, `!` or `?` that is followed by whitespace or the end; the whole trimmed text when there is none.
- Kits: the four catalogue kits first in `KITS` order (`addable: true`), then every other phr-foundry kit from `foundry` in its order (`addable: false`, `recommended_for: []`). `on_foundry`: `Some(found)` when `foundry` is `Ok`, `None` when `Err`. `description`/`skills` from the matching `KitSkills` (none when absent). `recommended_for`: every profile in `ALL_PROFILES` order whose `recommended` names the kit. `installed`: `"{kit}@phr-foundry"` in `installed`. `marketplace: "phr-foundry"`, `source: "hsenidBiz/phr-foundry"`.
- Picks: `PICKS` order, `installed` by `id()`.
- Profiles: `ALL_PROFILES` order with `profile_label`, `recommended`, `pending`.
- `claude_note`: `None` for `Ready`; `MISSING`, `too_old_detail(version)`, `UNREADABLE` for the others.
- `descriptions_note`: `Some(sentence)` when `foundry` is `Err(sentence)`.

- [ ] **Step 1: Write the failing tests** (`fn ready() -> ClaudeState { ClaudeState::Ready { version: "2.1.290".into() } }` at the top of the file):

```rust
#[test]
fn first_sentence_stops_at_the_first_full_stop() {
    assert_eq!(first_sentence(" Does A. Then B."), "Does A.");
    assert_eq!(first_sentence("Ships 4.0 now. More"), "Ships 4.0 now.");
    assert_eq!(first_sentence("No stop here"), "No stop here");
}

#[test]
fn rows_carry_recommendations_installed_state_and_summaries() {
    let foundry = vec![KitSkills { kit: "dev-kit".into(), description: Some("Build tools.".into()),
        skills: vec![SkillText { name: "phx-debugger".into(), description: Some("Fixes a bug. Then more.".into()) }] }];
    let l = build_listing(Ok(&foundry), &["dev-kit@phr-foundry".into(), "unslop@heydamir".into()], ready());
    let names: Vec<&str> = l.kits.iter().map(|k| k.kit.as_str()).collect();
    assert_eq!(names, ["org-standards", "dev-kit", "ba-kit", "dba-kit"]);
    let dev = &l.kits[1];
    assert!(dev.installed && dev.addable && dev.on_foundry == Some(true));
    assert_eq!(dev.recommended_for, [Profile::Developer]);
    assert_eq!(dev.skills[0].summary.as_deref(), Some("Fixes a bug."));
    assert_eq!(l.kits[0].recommended_for, ALL_PROFILES.to_vec());
    assert_eq!(l.kits[2].on_foundry, Some(false));
    assert!(l.picks.iter().find(|p| p.plugin == "unslop").unwrap().installed);
    assert_eq!(l.claude_note, None);
}

#[test]
fn offline_still_lists_catalogue_kits_and_picks() {
    let l = build_listing(Err(LIST_FAILED), &[], ready());
    assert_eq!(l.kits.len(), 4);
    assert!(l.kits.iter().all(|k| k.on_foundry.is_none() && k.addable && k.description.is_none()));
    assert_eq!(l.picks.len(), 3);
    assert_eq!(l.descriptions_note.as_deref(), Some(LIST_FAILED));
    assert!(unpublished(None).is_empty());
}

#[test]
fn qa_lists_the_pending_kit_and_no_dead_target() {
    let l = build_listing(Ok(&[]), &[], ready());
    let qa = l.profiles.iter().find(|p| p.profile == Profile::Qa).unwrap();
    assert_eq!((qa.label.as_str(), qa.kits.clone(), qa.pending.clone()), ("QA", vec!["org-standards".to_string()], vec![QA_PENDING.to_string()]));
    assert!(l.kits.iter().all(|k| k.kit != QA_PENDING));
}

#[test]
fn a_kit_not_in_the_catalogue_is_listed_but_not_addable() {
    let foundry = vec![KitSkills { kit: "new-kit".into(), description: None, skills: vec![] }];
    let l = build_listing(Ok(&foundry), &[], ready());
    let k = l.kits.last().unwrap();
    assert_eq!((k.kit.as_str(), k.addable, k.recommended_for.len()), ("new-kit", false, 0));
    assert_eq!(unpublished(Some(&foundry)), KITS.to_vec());
}

#[test]
fn claude_notes() {
    assert_eq!(build_listing(Ok(&[]), &[], ClaudeState::Missing).claude_note.as_deref(), Some(MISSING));
    assert_eq!(build_listing(Ok(&[]), &[], ClaudeState::TooOld { version: "2.1.220".into() }).claude_note,
        Some(too_old_detail("2.1.220")));
}
```

- [ ] **Step 2: Run** `cargo test --test suite skill_finder_listing::` → compile errors.
- [ ] **Step 3: Implement** `listing.rs`.
- [ ] **Step 4: Run** → all pass.
- [ ] **Step 5: Commit** `feat(v2): skill finder listing rows from catalogue, phr-foundry and Claude Code`.

---

### Task 6: Commands, registration and bindings

**Files:**
- Create: `src-tauri/src/commands/skill_finder.rs`
- Modify: `src-tauri/src/commands/mod.rs` (`pub mod skill_finder;`), `src-tauri/src/lib.rs` (add `skill_finder` to the `use commands::{…}` list in `specta_builder`, and the four commands after `skills::skills_add_local` in `collect_commands!`)
- Regenerate: `src/bindings.ts`
- Test: `src-tauri/tests/suite/skill_finder_commands.rs` (+ `mod` line)

**Interfaces:**
- Consumes: everything above.
- Produces (Tauri commands, each `#[tauri::command] #[specta::specta] pub async fn`, each body starting `crate::experimental::require()?;`):
  - `skill_finder_list(refresh: bool) -> Result<FinderListing, String>`
  - `skill_finder_install(marketplace: String, plugin: String) -> Result<InstallOutcome, String>`
  - `skill_finder_install_profile(profile: Profile) -> Result<Vec<InstallOutcome>, String>`
  - `skill_finder_uninstall(marketplace: String, plugin: String) -> Result<InstallOutcome, String>`
- TS (generated): `commands.skillFinderList(refresh)`, `commands.skillFinderInstall(marketplace, plugin)`, `commands.skillFinderInstallProfile(profile)`, `commands.skillFinderUninstall(marketplace, plugin)`; IPC names `skill_finder_list`, `skill_finder_install`, `skill_finder_install_profile`, `skill_finder_uninstall`.

Bodies:
- A private `async fn foundry_kits(refresh: bool) -> Result<Vec<KitSkills>, String>`: unless `refresh`, `cache::session_fresh(&keys::skill_finder_listing(), keys::SKILL_FINDER_LISTING_TTL)`; else `list_available(&GithubFoundry::live())` then `describe(&GithubFoundry::live(), &listing)`, `session_put` on success only.
- A private `fn cached_unpublished() -> Vec<&'static str>`: `unpublished(session_fresh(...).as_deref())` – never fetches.
- `skill_finder_list`: `tokio::join!(probe(ClaudeCli::find().as_ref()), foundry_kits(refresh))`, then `build_listing(foundry.as_deref().map_err(String::as_str), &ids, state)`. Never `Err` past the Experimental check.
- `skill_finder_install`: `catalogue::target(&marketplace, &plugin)` else `Err(NOT_IN_CATALOGUE)`; `install::add(ClaudeCli::find(), crate::ai_tools::dev_build(), &[t], &cached_unpublished())`; return the first outcome.
- `skill_finder_install_profile`: targets from `recommended(profile)` via `kit_target`; `install::add(…)`.
- `skill_finder_uninstall`: `target(...)` else `Err(NOT_IN_CATALOGUE)`; `install::remove(ClaudeCli::find(), crate::ai_tools::dev_build(), t)`.

- [ ] **Step 1: Write the failing source-scan tests** (mirroring `skills_commands.rs`):

```rust
fn source() -> String {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/commands/skill_finder.rs")).unwrap()
}

#[test]
fn every_skill_finder_command_checks_experimental_first() {
    // same chunk walk as skills_commands::every_skills_command_checks_experimental_first, expecting 4 commands
}

#[test]
fn every_skill_finder_command_is_registered() {
    let lib = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs")).unwrap();
    for c in ["skill_finder_list", "skill_finder_install", "skill_finder_install_profile", "skill_finder_uninstall"] {
        assert!(lib.contains(&format!("skill_finder::{c},")), "{c}");
    }
}

#[test]
fn writes_pass_the_build_kind_and_never_build_arguments_from_input() {
    let src = source();
    assert_eq!(src.matches("crate::ai_tools::dev_build()").count(), 3, "install, install_profile and uninstall");
    assert!(src.contains("catalogue::target(&marketplace, &plugin)"));
    assert!(!src.contains("format!(\"{plugin}") && !src.contains("Command::new"), "arguments come from the catalogue, processes from claude_plugins");
}

#[test]
fn the_skill_finder_never_edits_claude_code_files() {
    let all = crate::mcp_source::folder_text("skill_finder", &["rs"]);
    for bad in [".claude.json", "settings.json", "std::fs::write", "atomic_write", "update_file_safely"] {
        assert!(!all.contains(bad), "{bad}");
    }
    assert!(!all.contains("\"-y\"") && !all.contains("--accept-command"));
}
```
(If `folder_text` rejects a path, check its signature in `suite/mcp_source.rs`; it takes the folder relative to `src/`.)

- [ ] **Step 2: Run** `cargo test --test suite skill_finder_commands::` → fail (file missing).
- [ ] **Step 3: Implement** the commands and registration.
- [ ] **Step 4: Run** the same command → pass. Then `cargo test --test bindings` and check `git diff --stat src/bindings.ts` shows only the four commands and the new types (`Profile`, `InstallOutcome`, `ClaudeState`, `FinderListing`, `KitRow`, `PickRow`, `ProfileRow`, `FinderSkill`).
- [ ] **Step 5: Run** `cargo test --test suite ado::` and `cargo test --test suite ado_put::` and `cargo test --test suite ado_network::` and `cargo test --test suite cache::` → green (source tripwires).
- [ ] **Step 6: Commit** `feat(v2): skill finder commands and bindings` (include `src/bindings.ts`).

---

### Task 7: Screen parts – profile memory, picker, kit card, confirm dialog, outcome toasts

**Files:**
- Create: `src/lib/skillProfile.ts`, `src/screens/SkillFinder/ProfilePicker.tsx`, `src/screens/SkillFinder/KitCard.tsx`, `src/screens/SkillFinder/PluginConfirm.tsx`, `src/screens/SkillFinder/outcomes.ts`
- Test: `tests/lib/skillProfile.test.ts`, `tests/screens/SkillFinder/parts.test.tsx`, `tests/screens/SkillFinder/outcomes.test.ts`

**Interfaces:**
- Consumes: generated types `Profile`, `ProfileRow`, `KitRow`, `PickRow`, `FinderSkill`, `InstallOutcome`.
- Produces:
  - `skillProfile.ts`: `export const SKILL_PROFILE_KEY = "tcm-v2-skill-profile";`, `export function loadSkillProfile(): Profile` (default `"Developer"`; anything not one of the four values reads as `"Developer"`; storage errors read as default), `export function saveSkillProfile(p: Profile): void` (storage errors ignored). Its own key, like `apiTemplates.ts`'s view key: `Prefs` is the App's context object, saved whole by the shell.
  - `ProfilePicker({ profiles, value, onChange }: { profiles: ProfileRow[]; value: Profile; onChange(p: Profile): void })` – the `AutoRun/ModeSwitch.tsx` pattern: `role="group" aria-label="Profile"`, one `aria-pressed` button per profile with `label-trim` text.
  - `PluginCard` props: `{ title: string; source: string; description: string | null; skills?: FinderSkill[]; recommended: boolean; installed: boolean; status?: string; canAdd: boolean; busy: boolean; onAdd?(): void; onRemove?(): void }`, default export from `KitCard.tsx`. Shows title, a "Recommended" badge (`components/ui/badge`) when `recommended`, the description or "Description unavailable.", each skill as name + summary with a "More" / "Less" toggle (`aria-expanded`, `aria-label` "More about {name}" / "Less about {name}") revealing the full description as plain text (every fetched string is a React text child, never `dangerouslySetInnerHTML`); then actions: when `status` is set, that text and no buttons; else installed → text "Added" + ghost `Remove` button (`IconRemove`, aria-label "Remove {title}"); else outline `Add` button (`IconDownload`, aria-label "Add {title}", disabled when `!canAdd || busy`).
  - `PluginConfirm` props: `{ mode: "add" | "remove"; items: { plugin: string; marketplace: string; source: string }[]; busy: boolean; onConfirm(): void; onClose(): void }`, built on `components/ui/modal` `Modal` with `labelledBy` its heading. Add: heading "Add {n} plugin(s) to Claude Code?" ("Add 1 plugin to Claude Code?" / "Add 3 plugins to Claude Code?"), a list line per item "{plugin} · {marketplace} marketplace · {source}", the sentence "A plugin can run code inside Claude Code, so add only plugins from sources you trust.", buttons ghost "Cancel" (`IconCancel`) and primary "Add" (`IconDownload`; label "Adding" while `busy`). Remove: heading "Remove {plugin} from Claude Code?", the sentence "Its skills stop working in new Claude Code sessions. You can add it again here.", buttons "Cancel" and danger "Remove" (`IconRemove`; "Removing" while busy).
  - `outcomes.ts`: `export function reportOutcomes(outcomes: InstallOutcome[]): void` – ok ones together: one `toast.success("Added to Claude Code: {plugins joined by \", \"}.")` (when exactly one ok and nothing failed: `toast.success(outcome.message)`); each failed one with `terminal_command`: `toast.warning(message, { duration: Infinity, action: { label: "Copy command", onClick: () => void copyText(cmd) } })`; each other failed one: `toast.error(message, { duration: 10000 })`. `export function reportRemove(o: InstallOutcome): void` – `toast.success` / `toast.error` with its message.

- [ ] **Step 1: Write the failing tests**:

```ts
// tests/lib/skillProfile.test.ts
test("defaults to Developer and remembers a choice", () => {
  localStorage.removeItem(SKILL_PROFILE_KEY);
  expect(loadSkillProfile()).toBe("Developer");
  saveSkillProfile("Dba");
  expect(loadSkillProfile()).toBe("Dba");
  localStorage.setItem(SKILL_PROFILE_KEY, "Hacker");
  expect(loadSkillProfile()).toBe("Developer");
});
```

```tsx
// tests/screens/SkillFinder/parts.test.tsx
test("the picker presses the chosen profile", () => { /* render ProfilePicker with 4 rows, value "Qa"; QA aria-pressed=true; click "DBA" → onChange("Dba") */ });
test("a card shows Recommended, summaries and More", () => {
  // PluginCard with recommended, one skill { name: "phx-debugger", summary: "Fixes a bug.", description: "Fixes a bug. Then more." }
  // expect "Recommended", "Fixes a bug."; full text absent; click "More about phx-debugger" → full text visible, toggle says "Less about phx-debugger"
});
test("an installed card says Added and offers Remove; a status replaces the buttons", () => { /* installed → "Added" + Remove; status "Not on phr-foundry yet" → no buttons */ });
test("Add is disabled when the card cannot add", () => { /* canAdd false → Add disabled */ });
test("the add confirm names plugin, marketplace and source", () => {
  // items [{plugin:"dev-kit",marketplace:"phr-foundry",source:"hsenidBiz/phr-foundry"}]
  // heading "Add 1 plugin to Claude Code?"; text "dev-kit · phr-foundry marketplace · hsenidBiz/phr-foundry"; click Add → onConfirm
});
test("the remove confirm", () => { /* heading "Remove dev-kit from Claude Code?"; Remove → onConfirm; Cancel → onClose */ });
```

```ts
// tests/screens/SkillFinder/outcomes.test.ts (toast and clipboard mocked)
test("all added: one success", () => { /* two ok → toast.success("Added to Claude Code: org-standards, dev-kit.") */ });
test("partial: a success for the added and an error per failure", () => { /* one ok, one failed → success + error(failed.message) */ });
test("a terminal-only plugin gets a Copy command action", () => {
  // failed with terminal_command → toast.warning(message, { duration: Infinity, action: { label: "Copy command" } }); calling action.onClick copies the command
});
```

- [ ] **Step 2: Run** `npx vitest run tests/lib/skillProfile.test.ts tests/screens/SkillFinder` → fail (modules missing).
- [ ] **Step 3: Implement** the five files. Theme tokens only; the Recommended badge uses the existing `Badge` component.
- [ ] **Step 4: Run** the same command → pass; then `npx vitest run tests/ui-consistency.test.ts` → pass.
- [ ] **Step 5: Commit** `feat(v2): skill finder profile picker, cards, confirm dialog and outcome toasts`.

---

### Task 8: The Skill Finder screen

**Files:**
- Create: `src/screens/SkillFinder/useFinder.ts`, `src/screens/SkillFinder/index.tsx` (default export `SkillFinder`)
- Test: `tests/screens/SkillFinder.test.tsx`

**Interfaces:**
- Consumes: Task 6 commands, Task 7 parts, `unwrapStr` from `lib/ipc`.
- Produces:
  - `useFinder()` returns `{ listing: UseQueryResult<FinderListing>, refresh, addOne, addProfile, remove }` where the query key is `["skill-finder", "list"]` calling `skillFinderList(false)` with `retry: false`; `refresh` is a mutation calling `skillFinderList(true)` and `setQueryData`; `addOne(marketplace, plugin)`, `addProfile(profile)`, `remove(marketplace, plugin)` are mutations whose results go to `reportOutcomes` / `reportRemove`, whose errors go to `toast.error(String(e.message ?? e))`, and which invalidate the list query when settled.
  - `SkillFinder()` – no props.

Layout, top to bottom (normal scrolling page; not in any full-height list):
1. A row: `ProfilePicker` (value from `loadSkillProfile()`, saved with `saveSkillProfile` on change) on the left; on the right an outline "Refresh" button (`IconRefresh`, aria-label "Refresh the skill list").
2. `claude_note`, when present, as `<p role="status" className="text-xs text-warning">`.
3. The primary action. N = catalogue kits recommended for the profile that are not installed and whose `on_foundry` is not `false`. N > 0: primary button "Add recommended skills (N)" (`IconDownload`), disabled when `claude.kind !== "Ready"` or any mutation is pending; clicking opens `PluginConfirm` mode add with those kits; confirming calls `addProfile(profile)`. N = 0: text "All recommended skills are added".
4. Section heading `<h2>` "phr-foundry". `descriptions_note`, when present, as `<p role="status" className="text-xs text-muted">Skill descriptions are unavailable right now. {descriptions_note}</p>`. One `PluginCard` per kit row: `recommended` = `recommended_for` includes the profile; `status` = "Not on phr-foundry yet" when `on_foundry === false`, "TCM can't add this kit yet." when `!addable`; `canAdd` = `claude.kind === "Ready"`. Then one `PluginCard` per pending label of every profile (deduplicated), `status` "Not on phr-foundry yet", `recommended` when the current profile's `pending` lists it, `source` "hsenidBiz/phr-foundry", no skills.
5. Section heading `<h2>` "Also worth a look": one `PluginCard` per pick (`title` = name, `description` = blurb, never recommended).
6. Footer `<p className="text-xs text-muted">`: "Skills install into Claude Code for your user. Start a new Claude Code session, or run /reload-plugins in an open one, to use them."

Single Add opens `PluginConfirm` add with that one item → `addOne`. Remove opens `PluginConfirm` remove → `remove`. The confirm closes when its mutation settles.

While the first load is pending: the existing `components/ui/list-skeleton` (as other screens do). A failed load (only possible when Experimental was switched off meanwhile): `<p role="alert" className="text-xs text-danger">{message}</p>`.

- [ ] **Step 1: Write the failing tests** (pattern of `tests/components/settings/SkillsCard.test.tsx`: `mockIPC`, `QueryClientProvider`, toast mocked, `setExperimentalForTest(true)`; a `listing(over)` fixture shaped like `FinderListing` with the four kits, three picks, the four profiles and `claude: { kind: "Ready", version: "2.1.290" }`):

```tsx
test("switching profile changes the Recommended badges and the button count", async () => {
  // fixture: nothing installed
  // Developer (default): "Add recommended skills (3)"; dev-kit card has Recommended, ba-kit card has not
  // click "Business Analyst": "Add recommended skills (2)"; ba-kit card Recommended, dev-kit not
  // localStorage SKILL_PROFILE_KEY === "BusinessAnalyst"
});

test("installed recommended kits are not counted, and none left says so", async () => {
  // fixture: org-standards and ba-kit installed; pick Business Analyst → "All recommended skills are added", no Add recommended button
});

test("Add recommended confirms first, then installs the profile", async () => {
  // click "Add recommended skills (3)" → dialog "Add 3 plugins to Claude Code?" lists dev-kit, dba-kit, org-standards
  // no skill_finder_install_profile call yet; click "Add" → one call with { profile: "Developer" }; list refetched
});

test("a single Add and a Remove each confirm", async () => {
  // click "Add superpowers" → dialog line "superpowers · claude-plugins-official marketplace · Anthropic's official marketplace"; Add → skill_finder_install { marketplace: "claude-plugins-official", plugin: "superpowers" }
  // installed dev-kit: click "Remove dev-kit" → "Remove dev-kit from Claude Code?" → Remove → skill_finder_uninstall
});

test("the Claude-missing state disables every Add", async () => {
  // claude: { kind: "Missing" }, claude_note: "Claude Code isn't installed on this computer."
  // the note is shown; "Add recommended skills (3)" disabled; every "Add …" button disabled
});

test("offline_shows_the_note_and_keeps_add", async () => {
  // descriptions_note: LIST_FAILED, kits with description null and on_foundry null
  // "Skill descriptions are unavailable right now." shown; cards show "Description unavailable."; Add buttons enabled
});

test("QA shows the pending kit as Not on phr-foundry yet with no button", async () => {
  // pick QA → a "Test case generation kit" card with "Not on phr-foundry yet" and Recommended; "Add recommended skills (1)"
});

test("a partial result toasts each failure", async () => {
  // install_profile returns [ok org-standards, failed dev-kit "dev-kit could not be added. Settings → Logs has the details."]
  // toast.success("org-standards was added to Claude Code.")-or-joined form per reportOutcomes; toast.error(dev-kit message)
});

test("a refused write shows its sentence", async () => {
  // install_profile throws AI_TOOLS_REFUSED text → toast.error with that text
});

test("the footer note is there", async () => { /* exact footer sentence */ });
```

- [ ] **Step 2: Run** `npx vitest run tests/screens/SkillFinder.test.tsx` → fail.
- [ ] **Step 3: Implement** `useFinder.ts` and `index.tsx`.
- [ ] **Step 4: Run** `npx vitest run tests/screens/SkillFinder.test.tsx tests/screens/SkillFinder tests/ui-consistency.test.ts` → pass; `npx tsc --noEmit` → clean.
- [ ] **Step 5: Commit** `feat(v2): the Skill Finder screen`.

---

### Task 9: Register `skill-finder` behind Experimental

**Files:**
- Modify: `src/components/Sidebar.tsx`: add `| "skill-finder"` to `Section`; append to `CASE_ITEMS` after `crystal-reports`: `{ id: "skill-finder", label: "Skill Finder", icon: GlyphSkillFinder, tone: "nav-ico nav-ico-skill-finder", group: "advanced" }` with the comment "Experimental (lib/experimental). Outside the Ctrl+N order, so switching it on renumbers nothing."; add `"skill-finder"` to `NO_SHORTCUT`; if `Sidebar` does not already call `useExperimental()` (Phase 3 may have added it), call it beside `useModules()` so the rail re-renders when the switch changes.
- Modify: `src/components/navGlyphs.tsx`: `export function GlyphSkillFinder(p: GlyphProps)` with `kind="skill-finder"`, drawing lucide's **Blocks** geometry (copy the path/rect data from `node_modules/lucide-react/dist/esm/icons/blocks.js`); the detached top-right square carries `className="ng-block"`. Add "Blocks" to the file's doc-comment list.
- Modify: `src/index.css`: in the "Sidebar glyph motion" block, inside `@media (prefers-reduced-motion: no-preference)`: `.group:hover .ng-skill-finder .ng-block { animation: ng-block-drop 0.6s ease-out; transform-box: fill-box; transform-origin: center; }` and `@keyframes ng-block-drop { 0% { transform: translate(2px, -3px); opacity: 0.4; } 70% { transform: translate(0, 0.5px); opacity: 1; } 100% { transform: translate(0, 0); } }`. No colour values.
- Modify: `src/app/titles.ts`: `"skill-finder": "Skill Finder"` in `TITLES`; `TITLE_NOTES` gains `"skill-finder": "Experimental"` (keep any entry Phase 3 added).
- Modify: `src/lib/prefs.ts`: `"skill-finder"` in `SECTIONS` after `"crystal-reports"`.
- Modify: `src/lib/experimental.ts`: add `"skill-finder"` to `EXPERIMENTAL_SECTIONS` and mention it in the doc comment.
- Modify: `src/lib/modules.ts`, only if `shouldLeaveHidden` does not already handle experimental sections: it also returns `hydrated && !shown` for a section in `EXPERIMENTAL_SECTIONS`, so a saved Skill Finder tab leaves once Experimental is known to be off. Check `leaveTarget` sends it where it sends a module-off tab.
- Modify: `src/app/lazyScreens.ts`: `export const SkillFinder = lazy(() => import("../screens/SkillFinder"));` with the comment "Experimental; loaded the first time it is opened."
- Modify: `src/app/CaseScreens.tsx`: import `SkillFinder` and `useExperimental`; render `{experimental && section === "skill-finder" && <SkillFinder />}`; not added to the full-height wrapper list, and `App.tsx`'s `<main>` full-height list is not touched.
- Modify: `tests/app/CaseScreens.modeSwitch.test.tsx` (and any other `vi.mock("…/app/lazyScreens")` factory present at the time, e.g. Phase 3's `CaseScreens.generator.test.tsx`): add `SkillFinder: Stub`.
- Modify: `docs-site/src/guard.test.ts`: add `/skill finder/i,` to `FORBIDDEN` with the comment "Experimental: remove when it leaves Experimental."
- Test: `tests/components/Sidebar.test.tsx` (append), `tests/lib/modules.test.ts` (append), `tests/app/CaseScreens.skillFinder.test.tsx` (new). `tests/lib/prefs.test.ts` and `tests/components/navGlyphs.test.tsx` already enumerate `CASE_ITEMS`.

- [ ] **Step 1: Write the failing tests**:

```tsx
// tests/components/Sidebar.test.tsx (append; add resetExperimentalStore() to afterEach if missing)
test("the Skill Finder row follows Experimental, sits last under Tools, and takes no Ctrl number", () => {
  setModulesForTest([...ALL_MODULES]);
  setExperimentalForTest(false);
  expect(visibleCaseItems().map((i) => i.id)).not.toContain("skill-finder");
  const before = shortcutOrder();
  setExperimentalForTest(true);
  const rows = visibleCaseItems();
  expect(rows[rows.length - 1].id).toBe("skill-finder");
  expect(sectionShortcut("skill-finder")).toBeUndefined();
  expect(shortcutOrder()).toEqual(before);
  render(<Sidebar section="manual" onSelect={() => {}} />);
  expect(screen.getByRole("button", { name: "Skill Finder" })).toBeInTheDocument();
});

test("Basic mode never shows the Skill Finder, even with Experimental on", () => {
  setExperimentalForTest(true);
  setAppSimpleModeForTest(true);
  expect(visibleCaseItems().map((i) => i.id)).not.toContain("skill-finder");
});
```

```ts
// tests/lib/modules.test.ts (append)
test("a saved Skill Finder tab leaves when Experimental is off", () => {
  setExperimentalForTest(false);
  const shown = sectionShown("skill-finder");
  expect(shown).toBe(false);
  expect(leaveTarget("skill-finder", shown, true, false)).toBe("manual");
  expect(leaveTarget("skill-finder", shown, false, false)).toBeNull();
  setExperimentalForTest(true);
  expect(sectionShown("skill-finder")).toBe(true);
  expect(sectionShown("skill-finder", undefined, true)).toBe(false);
  resetExperimentalStore();
});
```

```tsx
// tests/app/CaseScreens.skillFinder.test.tsx – same harness as Phase 3's CaseScreens.generator test
// (mock lazyScreens with Stubs + SkillFinder: () => <p>skill finder screen</p>)
test("the heading says Experimental and the screen shows while Experimental is on", () => {
  setExperimentalForTest(true);
  renderAt("skill-finder");
  expect(screen.getByRole("heading", { name: "Skill Finder" })).toBeInTheDocument();
  expect(screen.getByText("Experimental")).toBeInTheDocument();
  expect(screen.getByText("skill finder screen")).toBeInTheDocument();
});
test("with Experimental off the screen is not drawn", () => {
  setExperimentalForTest(false);
  renderAt("skill-finder");
  expect(screen.queryByText("skill finder screen")).toBeNull();
});
```
(Copy the props object for `CaseScreens` from `tests/app/CaseScreens.modeSwitch.test.tsx`, which matches the current prop list.)

- [ ] **Step 2: Run** `npx vitest run tests/components/Sidebar.test.tsx tests/lib/modules.test.ts tests/app/CaseScreens.skillFinder.test.tsx` → fail.
- [ ] **Step 3: Implement** every registration listed under Files.
- [ ] **Step 4: Run** `npx vitest run tests/components tests/lib tests/app tests/tour docs-site/src/guard.test.ts` → pass; `npx tsc --noEmit` → clean (it fails on any `Record<Section, …>` missing the id).
- [ ] **Step 5: Commit** `feat(v2): register the Skill Finder screen behind Experimental`.

---

### Task 10: The whole gate, backlog and changelog wording

**Files:**
- Modify: `docs/backlog.html`
- No version bump: `tauri.conf.json`, `Cargo.toml` and `src/lib/changelog.ts` are not touched here.

- [ ] **Step 1:** `npx tsc --noEmit` → clean.
- [ ] **Step 2:** `npm test` → green. One `tests/App.test.tsx` failure that passes on a re-run is the known load flake; anything else is real – find its root cause, never skip. `tests/ui-consistency.test.ts` passes unmodified.
- [ ] **Step 3:** `npm run build` → passes; the screen lands in its own lazy chunk (`SkillFinder-*.js`).
- [ ] **Step 4:** `cd src-tauri && cargo test --tests` → green (the `#[ignore]` tests stay ignored).
- [ ] **Step 5:** `cd src-tauri && cargo test --test bindings` then `git status --porcelain src/bindings.ts` → no output.
- [ ] **Step 6: Backlog.** In `docs/backlog.html`, beside the skills phase entries, add a `<p class="done">` paragraph: built date, "Skill Finder (spec docs/superpowers/specs/2026-12-09-skill-finder-design.md): an Experimental screen under Tools that adds phr-foundry kits and the owner's picks (superpowers, ui-ux-pro-max, unslop) to Claude Code for the user through the claude CLI; profiles Developer, Business Analyst, DBA, QA; QA's test case generation kit shows Not on phr-foundry yet until it is published (a catalogue change and a release); needs Claude Code 2.1.287 or later; a development build refuses every add and remove.", then "Hand checks owed:" with the five checks in Step 8, and an open item "Add the QA test case generation kit to the catalogue once it is published on phr-foundry."
- [ ] **Step 7: Changelog wording, for whoever ships the beta** (do not add it to `changelog.ts` in this plan; the release step adds it under the new version). The end-user line:
  > "With Experimental features on, a new Skill Finder screen under Tools adds Claude Code skills for you: pick your role (Developer, Business Analyst, DBA or QA), add the recommended phr-foundry kits in one go, or add any kit or one of a few other useful plugins on its own. It needs Claude Code 2.1.287 or later."
- [ ] **Step 8: Hand checks to leave for the owner, on the installed beta** (a development build refuses writes; jsdom does no layout or hit testing):
  - Experimental on: the Skill Finder row appears last under Tools with no Ctrl number, and is gone in Basic mode;
  - pick Developer, Add recommended → confirm → `claude plugin list` shows dev-kit, dba-kit and org-standards in user scope;
  - a new Claude Code session (and the VS Code extension after `/reload-plugins`) has the skills;
  - Remove one → it is gone from `claude plugin list`;
  - add superpowers from "Also worth a look";
  - with networking off: the screen still lists every kit and pick with the descriptions note.
- [ ] **Step 9: Commit** `docs(v2): backlog entry for the Skill Finder` (plus any `fix(v2): …` commits from Steps 1-5).
