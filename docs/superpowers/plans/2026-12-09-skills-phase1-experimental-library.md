# Skills Phase 1: Experimental switch and skill library - Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to carry this plan out task by task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add an Experimental features switch (Rust-owned setting, webview store, section gate) and a skill library that lists, installs, updates and removes skills from `hsenidBiz/phr-foundry` or from a local folder, shown in a Skills card in Settings while Experimental is on.

**Architecture:** Rust owns the setting (`AppSettings.experimental`) and every file and network operation. `src-tauri/src/skills/` holds one job per file: `manifest.rs` (tcm.json), `skill_md.rs` (SKILL.md front matter), `index.rs` (the installed-skills record), `source.rs` (phr-foundry through the GitHub API, behind a `FoundrySource` seam), `install.rs` (download into a temp folder, atomic swap), `local.rs` (local folder sources), `listing.rs` (rows for the webview). Path checks are lifted from `guide.rs` into `fs_safe.rs` and shared. Commands in `commands/skills.rs` refuse unless Experimental is on. The webview mirrors the switch in `src/lib/experimental.ts` (modelled on `appSimpleMode.ts`), and `sectionShown()` hides `EXPERIMENTAL_SECTIONS`.

**Tech Stack:** Rust (Tauri 2, reqwest via `ado::http_client()`, serde, tauri-specta, wiremock for loopback tests), React 19 + TypeScript, TanStack Query, vitest + Testing Library.

**Spec:** `docs/superpowers/specs/2026-12-09-tcm-skills-design.md` (Phase 1, and "Shared interfaces", whose names are binding).

---

## Global Constraints

- Rust tests live only in `src-tauri/tests/suite/<module>.rs`, each with a `mod <module>;` line in `src-tauri/tests/suite/main.rs`. Never a `#[cfg(test)]` module in `src/`, never a new file directly under `tests/`.
- A test that touches process-wide state takes its lock from `tests/suite/serial.rs` (`serial::app_settings()` for settings; a new `serial::skills()` for the install claim, added in Task 8).
- Never hand-edit `src/bindings.ts`. After any command or `specta::Type` change: `cd src-tauri && cargo test --test bindings`, then commit the regenerated file.
- HTTP only through `crate::ado::http_client()` (or `crate::ado::unpooled_loopback_client()` for a loopback test base). Never `reqwest::Client::new()` or a new builder. GET only.
- User-facing errors are sentences with no URL. The raw error goes to `crate::applog::warn`. Every new sentence names what to try; network ones end with "Settings → Logs has the details."
- Theme tokens only (`text-text`, `text-muted`, `bg-surface`, `border-border`, `text-danger`, `text-success`, ...). Icons only from `src/lib/actionIcons.ts`, `aria-hidden` inside buttons. No button label or aria-label ends in "…" or "...". Never weaken `tests/ui-consistency.test.ts`.
- One job per file. Do not grow `src/screens/Settings.tsx` beyond the two mount lines and one import each for the new components.
- Skill files are data: never executed, never loaded as HTML or script.
- Do not bump versions or touch `src/lib/changelog.ts`; the controller ships the beta.
- One build or test command at a time; never set `CARGO_TARGET_DIR`.
- Commits use a Bash heredoc, `git commit -F - <<'EOF' … EOF`, ending with the line `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Confirm with `git log -1`.

## Rulings made in this plan (spec gaps)

1. `set_experimental` keeps the spec's `Result<(), String>`; the webview writes `{ ...before, experimental: on }` into `["app-settings"]` itself.
2. Basic mode hides experimental *sections* only. The Experimental row and the Skills card stay visible in Basic mode (the Basic mode description is unchanged). The row and the card are hidden in capture mode, so the How To Use shots never show an experimental feature.
3. The redirect off an experimental section that is no longer shown (`leaveTarget`) waits for Phase 3, which adds the first experimental section.
4. Skill names are unique across the whole library (lookup is by name): installing or adding a skill whose name is already installed from the other source is refused.
5. Local folders are recorded **in place**, not copied: kit `"local"`, `commit: None`, `dir` = the folder. Removing a local skill only forgets it; TCM never deletes the person's folder. A recorded folder that has gone is listed as missing so it can be removed.
6. "Update available" compares the skill folder's **tree sha** (new field `InstalledSkill.folder_sha`), not the repo head commit, so a change elsewhere in phr-foundry does not flag every skill. The install folder is still named by the head commit, per the spec.
7. The available listing marks a skill "mapped" when its folder holds `tcm.json`; the mapped tools are shown for installed skills (read from their manifest), so listing costs no request per skill. A skill whose `tcm.json` is refused cannot be installed or added; a local folder of skills skips it and names the reason.
8. `KNOWN_SCREENS` (added) checks `screen`; `KNOWN_FORMATS` (added) caps each `formats` version. `schema` must be 1 and `skill` must equal the skill's folder name.
9. The listing is kept in the Rust session cache for 10 minutes (`cache::keys::skills_listing`, `SKILLS_LISTING_TTL`); Refresh bypasses it. GitHub's unauthenticated limit is 60 requests an hour.

## Review Focus

1. Path safety: a tree path with `..`, an absolute path or a drive is refused before anything is written - `skills_install::a_tree_path_escaping_the_skill_is_refused` (Task 8), on top of `fs_safe::unsafe_names_are_refused` (Task 4).
2. Atomic swap: a failed download leaves the old version, its index entry and no `.incoming-*` folder - `skills_install::a_failed_download_keeps_the_old_version_and_no_temp_folder` (Task 8).
3. Gate: every skills command checks Experimental before anything else - `skills_commands::every_skills_command_checks_experimental_first` (Task 10).
4. Capability refusal: a manifest naming an unknown tool, UI block, screen or format version is refused - `skills_manifest::an_unknown_capability_is_refused` (Task 5).
5. Network errors: listing and download failures are URL-free sentences with the raw reason logged - `skills_source::failures_are_sentences_without_a_url` (Task 7).

---

### Task 1: The Experimental setting (Rust)

**Files:**
- Modify: `src-tauri/src/app_settings.rs` (field + default)
- Create: `src-tauri/src/experimental.rs`
- Modify: `src-tauri/src/lib.rs` (`pub mod experimental;`, register `app_settings::set_experimental` beside `app_settings::set_close_to_tray` in `collect_commands!`)
- Modify: `src-tauri/src/commands/app_settings.rs` (`set_experimental`)
- Modify: `src-tauri/tests/suite/app_settings.rs` (the three full `AppSettings { .. }` literals gain `experimental: false`)
- Create: `src-tauri/tests/suite/experimental.rs`; Modify: `src-tauri/tests/suite/main.rs`
- Regenerate: `src/bindings.ts`

**Interfaces:**
- Consumes: `app_settings::{current, update}`.
- Produces: `AppSettings.experimental: bool` (default false); `set_experimental(on: bool) -> Result<(), String>`; `crate::experimental::{on() -> bool, require() -> Result<(), String>, require_on(on: bool) -> Result<(), String>, NOT_ON: &str}`.

- [ ] **Step 1: Failing tests.** In `tests/suite/app_settings.rs` add `experimental: false` to the three literals and add:
  ```rust
  #[test]
  fn experimental_is_off_by_default_and_read_from_the_file() {
      let d = dir();
      assert!(!load(d.path()).experimental);
      std::fs::write(d.path().join("app-settings.json"), r#"{"experimental":true}"#).unwrap();
      assert!(load(d.path()).experimental);
  }
  ```
  Create `tests/suite/experimental.rs`:
  ```rust
  use v2_lib::experimental::{on, require_on, NOT_ON};
  #[test]
  fn off_refuses_with_the_sentence_and_on_passes() {
      assert_eq!(require_on(false), Err(NOT_ON.to_string()));
      assert_eq!(require_on(true), Ok(()));
      assert!(!NOT_ON.contains("http"));
  }
  #[test]
  fn on_reads_the_settings_and_defaults_to_off() {
      let _g = crate::serial::app_settings();
      // Nothing in the suite calls app_settings::init, so this is the default.
      assert!(!on());
  }
  ```
  Add `mod experimental;` to `suite/main.rs`.
- [ ] **Step 2: Run** `cd src-tauri && cargo test --test suite app_settings::` and `... experimental::` - expect compile failure (no field / no module).
- [ ] **Step 3: Implement.**
  - `AppSettings`: `/// Experimental features (skills, and later the Test Case Generator) are shown. Off by default.` `pub experimental: bool,` and `experimental: false` in `Default`.
  - `experimental.rs` (module doc: the one Rust read of the switch):
    `pub const NOT_ON: &str = "Turn on Experimental features in Settings → General first.";`
    `pub fn on() -> bool { crate::app_settings::current().experimental }`
    `pub fn require_on(on: bool) -> Result<(), String>` (Err(NOT_ON) when false)
    `pub fn require() -> Result<(), String> { require_on(on()) }`
  - `commands/app_settings.rs`:
    ```rust
    /// Whether experimental features are shown. Hiding them removes nothing:
    /// installed skills stay on disk and come back when it is turned on again.
    #[tauri::command]
    #[specta::specta]
    pub fn set_experimental(on: bool) -> Result<(), String>
    ```
    Body: `app_settings::update(|s| s.experimental = on)`, mapping the error exactly as `set_beta_updates` does (log "saving the experimental setting failed: {e}", return "The setting could not be saved. Settings → Logs has the details."), then `Ok(())`.
- [ ] **Step 4: Run** both modules again - pass. Run `cd src-tauri && cargo test --test bindings`; confirm `src/bindings.ts` gains `experimental: boolean` and `setExperimental`. Run `npx tsc --noEmit`; add `experimental: false` to any TS object literal typed `AppSettings` that tsc names (e.g. test fixtures).
- [ ] **Step 5: Commit.**
  ```bash
  git add src-tauri/src/app_settings.rs src-tauri/src/experimental.rs src-tauri/src/lib.rs src-tauri/src/commands/app_settings.rs src-tauri/tests/suite/app_settings.rs src-tauri/tests/suite/experimental.rs src-tauri/tests/suite/main.rs src/bindings.ts
  git commit -F - <<'EOF'
  feat(v2): Experimental features setting and its Rust gate

  Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
  EOF
  ```
  (Add any TS fixture files tsc required.)

### Task 2: Webview store and the section gate

**Files:**
- Create: `src/lib/experimental.ts`
- Modify: `src/lib/modules.ts` (`sectionShown`)
- Modify: `src/App.tsx` (call `usePublishExperimental()` beside `usePublishAppSimpleMode()`, line ~205)
- Create: `tests/lib/experimental.test.ts`; Modify: `tests/lib/modules.test.ts`

**Interfaces:**
- Consumes: `commands.getAppSettings()`, `type Section` from `src/components/Sidebar.tsx` (type-only import, so no runtime cycle).
- Produces: `useExperimental(): boolean`, `isExperimental(): boolean`, `EXPERIMENTAL_SECTIONS: readonly Section[]` (empty in Phase 1), `publishExperimental(next: boolean, settled: boolean): void`, `usePublishExperimental(): void`, `setExperimentalForTest(next: boolean): void`, `resetExperimentalStore(): void`; `sectionShown(section, modules?, simple?, experimental?, experimentalSections?)`.

- [ ] **Step 1: Failing tests.** `tests/lib/experimental.test.ts`:
  - "reads off until the settings answer": `isExperimental()` is false; `publishExperimental(true, false)` keeps it false; `publishExperimental(true, true)` makes it true.
  - "the hook follows the store": `renderHook(() => useExperimental())`, then `act(() => setExperimentalForTest(true))` → `result.current === true`.
  - "the publisher reads app_settings.experimental": `mockIPC(cmd => cmd === "get_app_settings" ? { experimental: true } : undefined)`, render `usePublishExperimental` inside a `QueryClientProvider`, `await waitFor(() => expect(isExperimental()).toBe(true))`.
  - `expect(EXPERIMENTAL_SECTIONS).toEqual([])`.
  - `afterEach`: `resetExperimentalStore(); clearMocks();`
  In `tests/lib/modules.test.ts` add (and `resetExperimentalStore()` to its `afterEach`):
  ```ts
  test("an experimental section shows only with Experimental on and Basic mode off", () => {
    const stub = ["stub-experimental"] as const;
    const mods = new Set<Module>();
    expect(sectionShown("stub-experimental", mods, false, false, stub)).toBe(false);
    expect(sectionShown("stub-experimental", mods, false, true, stub)).toBe(true);
    expect(sectionShown("stub-experimental", mods, true, true, stub)).toBe(false);
    expect(sectionShown("manual", mods, false, false, stub)).toBe(true);
  });
  test("by default sectionShown reads the Experimental store", () => {
    // EXPERIMENTAL_SECTIONS is empty in Phase 1, so nothing changes for real ids.
    setExperimentalForTest(false);
    expect(sectionShown("manual")).toBe(true);
  });
  ```
- [ ] **Step 2: Run** `npx vitest run tests/lib/experimental.test.ts tests/lib/modules.test.ts` - fail (module missing / extra args ignored).
- [ ] **Step 3: Implement.**
  - `experimental.ts`: copy the shape of `appSimpleMode.ts` (module-scope `on`/`loaded`, listeners, `useSyncExternalStore`); `isExperimental()` returns `loaded && on`; `usePublishExperimental()` reads `useQuery({ queryKey: ["app-settings"], queryFn: () => commands.getAppSettings() })`, `next = data?.experimental === true`, `settled = data !== undefined || isError`. `export const EXPERIMENTAL_SECTIONS: readonly Section[] = [];` with a comment naming the Phase 3/4 ids (`test-case-generator`, `skill-previews`).
  - `modules.ts`: import `{ EXPERIMENTAL_SECTIONS, isExperimental }`; extend the signature:
    ```ts
    export function sectionShown(
      section: string,
      modules: ReadonlySet<Module> = modulesSnapshot(),
      simple: boolean = appSimpleModeSnapshot(),
      experimental: boolean = isExperimental(),
      experimentalSections: readonly string[] = EXPERIMENTAL_SECTIONS,
    ): boolean
    ```
    First line: `if (experimentalSections.includes(section) && (!experimental || simple)) return false;` Update the doc comment.
  - `App.tsx`: `import { usePublishExperimental } from "./lib/experimental";` and call it after `usePublishAppSimpleMode();`.
- [ ] **Step 4: Run** the two files, then `npx tsc --noEmit` - pass.
- [ ] **Step 5: Commit** (`src/lib/experimental.ts src/lib/modules.ts src/App.tsx tests/lib/experimental.test.ts tests/lib/modules.test.ts`), message `feat(v2): Experimental store and the section gate` + Co-Authored-By line.

### Task 3: The Experimental features row in Settings → General

**Files:**
- Create: `src/components/settings/ExperimentalSetting.tsx`
- Modify: `src/screens/Settings.tsx` (one import; render `<ExperimentalSetting />` in the General card right after the Basic mode `SettingRow`, before the Modules row)
- Create: `tests/components/settings/ExperimentalSetting.test.tsx`

**Interfaces:**
- Consumes: `commands.getAppSettings`, `commands.setExperimental`, `SettingRow`, `Switch`, `toast`, `isCaptureMode`.
- Produces: `export default function ExperimentalSetting(): JSX.Element | null`.

- [ ] **Step 1: Failing tests** (render inside a fresh `QueryClientProvider`, `mockIPC`):
  - "shows the switch, off by default": `get_app_settings` → `{ experimental: false }`; `await screen.findByRole("switch", { name: "Experimental features" })` is not checked; text "Experimental features" present.
  - "turning it on saves through Rust and updates the cached settings": record calls; click the switch; expect a `set_experimental` call with `{ on: true }`, and `qc.getQueryData(["app-settings"]).experimental === true`.
  - "a refused save puts the switch back and says why": `set_experimental` throws `"The setting could not be saved. Settings → Logs has the details."`; after click, the switch is unchecked again and `toast.error` was called with that text (mock `../../../src/lib/toast` as `Settings.test.tsx` does).
  - "hidden in capture mode": `localStorage.setItem("tcm-v2-dev-capture", "1")` (check `src/dev/capture.ts` for the exact key/value) → `queryByRole("switch", { name: "Experimental features" })` is null.
- [ ] **Step 2: Run** `npx vitest run tests/components/settings/ExperimentalSetting.test.tsx` - fail.
- [ ] **Step 3: Implement** following `BackgroundSettings.tsx`'s optimistic pattern: set `{ ...before, experimental: on }`, call `commands.setExperimental(on)`; on `status === "error"` or throw, restore `before` and `toast.error(String(e))`. Row: `asLabel`, name "Experimental features", description "Shows features that are still being tried out, starting with skills. They may change or go away. Turning this off hides them and removes nothing.", control `<Switch checked={settings.data?.experimental ?? false} disabled={!settings.data} onCheckedChange={...} ariaLabel="Experimental features" />`. Return `null` when `isCaptureMode()`.
- [ ] **Step 4: Run** the new file and `npx vitest run tests/screens/Settings.test.tsx tests/ui-consistency.test.ts` - pass.
- [ ] **Step 5: Commit** (`src/components/settings/ExperimentalSetting.tsx src/screens/Settings.tsx tests/components/settings/ExperimentalSetting.test.tsx`), message `feat(v2): Experimental features row in Settings` + Co-Authored-By line.

### Task 4: Lift the path checks into `fs_safe.rs` (pure move, then one addition)

**Files:**
- Create: `src-tauri/src/fs_safe.rs`; Modify: `src-tauri/src/lib.rs` (`pub mod fs_safe;`), `src-tauri/src/guide.rs`
- Create: `src-tauri/tests/suite/fs_safe.rs`; Modify: `src-tauri/tests/suite/main.rs`

**Interfaces:**
- Produces: `fs_safe::safe_entry(name: &str) -> Option<Vec<&str>>`, `fs_safe::plain_folder_name(name: &str) -> bool` (both moved verbatim from `guide.rs`, now `pub`), and new `fs_safe::join_inside(root: &Path, rel: &str) -> Option<PathBuf>` (`safe_entry(rel)` then `root.join(parts…)`; None when unsafe or when the parts are empty).

- [ ] **Step 1: Pure move.** Cut `safe_entry` and `plain_folder_name` (with their doc comments) from `guide.rs` into `fs_safe.rs` (module doc: "Path checks for anything the app writes from a name it did not choose: zip entries (the guide), and skill files"). In `guide.rs` replace the uses with `crate::fs_safe::safe_entry` / `crate::fs_safe::plain_folder_name`. Run `cd src-tauri && cargo test --test suite guide::` - all pass unchanged. Commit: `refactor(v2): move the guide's path checks into fs_safe` + Co-Authored-By line.
- [ ] **Step 2: Failing tests** in `tests/suite/fs_safe.rs` (+ `mod fs_safe;`):
  ```rust
  use std::path::Path;
  use v2_lib::fs_safe::{join_inside, plain_folder_name, safe_entry};
  #[test]
  fn unsafe_names_are_refused() {
      for bad in ["", "/etc/passwd", "\\x", "../x", "a/../../x", "C:/x", "a/C:x", "..\\x"] {
          assert_eq!(safe_entry(bad), None, "{bad:?}");
          assert_eq!(join_inside(Path::new("root"), bad), None, "{bad:?}");
      }
  }
  #[test]
  fn both_separators_split_and_dots_drop() {
      assert_eq!(safe_entry("a\\b/c.md"), Some(vec!["a", "b", "c.md"]));
      assert_eq!(safe_entry("a/./b/"), Some(vec!["a", "b"]));
      assert_eq!(join_inside(Path::new("root"), "refs/x.md"), Some(Path::new("root").join("refs").join("x.md")));
  }
  #[test]
  fn plain_folder_names() {
      assert!(plain_folder_name("phx-test-design"));
      for bad in ["", ".", "..", "a/b", "a\\b", "c:"] { assert!(!plain_folder_name(bad), "{bad:?}"); }
  }
  ```
- [ ] **Step 3: Run** `cd src-tauri && cargo test --test suite fs_safe::` - fails (no `join_inside`).
- [ ] **Step 4: Implement** `join_inside`. Run `fs_safe::` and `guide::` - pass.
- [ ] **Step 5: Commit** (`src-tauri/src/fs_safe.rs src-tauri/tests/suite/fs_safe.rs src-tauri/tests/suite/main.rs`), message `feat(v2): fs_safe::join_inside for skill file paths` + Co-Authored-By line.

### Task 5: `skills/manifest.rs` - tcm.json

**Files:**
- Create: `src-tauri/src/skills/mod.rs` (only `pub mod manifest;` for now, module doc), `src-tauri/src/skills/manifest.rs`; Modify: `src-tauri/src/lib.rs` (`pub mod skills;`)
- Create: `src-tauri/tests/suite/skills_manifest.rs`; Modify: `suite/main.rs`

**Interfaces:**
- Produces (binding names from the spec, plus additions):
  ```rust
  #[derive(Clone, Debug, PartialEq, Serialize, Deserialize, specta::Type)]
  pub struct SkillManifest { pub schema: u32, pub skill: String, #[serde(default)] pub screen: Option<String>,
      #[serde(default)] pub uses: Vec<String>, #[serde(default)] pub replaces: BTreeMap<String, String>,
      #[serde(default)] pub ui: BTreeMap<String, String>, #[serde(default)] pub formats: BTreeMap<String, u32> }
  pub const MANIFEST_FILE: &str = "tcm.json";
  pub const KNOWN_TOOLS: &[&str] = &["get_skill", "skill_setup", "skill_status", "draw_journeys", "draw_test_design",
      "skill_publish", "skill_upload", "ask_user", "define_skill_page",
      "get_current_pbi", "get_wiki_page", "search_wiki", "search_pbis", "get_test_cases", "get_suite_test_cases"];
  pub const KNOWN_UI_BLOCKS: &[&str] = &["document_viewer", "file_picker", "diagram_area", "case_list",
      "question_list", "stage_table", "review_panel", "confirm_dialog", "markdown"];
  pub const KNOWN_SCREENS: &[&str] = &["test-case-generator"];
  pub const KNOWN_FORMATS: &[(&str, u32)] = &[("journeys", 1), ("test_design", 1)];
  pub fn parse(text: &str, folder_name: &str) -> Result<SkillManifest, String>;
  pub fn check(m: &SkillManifest, folder_name: &str) -> Result<(), String>;
  ```
  `parse` = serde (unknown top-level fields refused: `#[serde(deny_unknown_fields)]`) then `check`. Errors are sentences naming the skill and the item, e.g. `"phx-x asks for the tool \"run_shell\", which TCM does not offer, so it was not installed."`; a JSON error is `"phx-x has a tcm.json TCM cannot read, so it was not installed."` (the serde reason logged).
  `check` rules: `schema == 1`; `skill == folder_name`; every `replaces` value in `KNOWN_TOOLS`; every `ui` value in `KNOWN_UI_BLOCKS`; `screen` (when set) in `KNOWN_SCREENS`; every `formats` key known and its version `<=` the known one.

- [ ] **Step 1: Failing tests:**
  - `the_spec_example_parses`: the full JSON from the spec's Phase 2 block (folder `phx-test-case-generation`) parses; `m.replaces["scripts/flowkit.py"] == "draw_journeys"`, `m.ui.len() == 5`, `m.screen.as_deref() == Some("test-case-generator")`.
  - `an_unknown_capability_is_refused`: four variants of the example, each with one bad value - a `replaces` value `"run_shell"`, a `ui` value `"html_frame"`, `screen: "nope"`, `formats: {"journeys": 2}` - each `Err` whose text contains the bad name (or "journeys") and no `"http"`.
  - `schema_name_and_shape_are_checked`: `schema: 2` → Err; `skill: "other"` with folder `phx-x` → Err; an extra top-level field → Err; `"{"` → Err containing "cannot read".
  - `optional_parts_default`: `{"schema":1,"skill":"phx-x"}` → Ok with empty maps and `screen: None`.
- [ ] **Step 2: Run** `cd src-tauri && cargo test --test suite skills_manifest::` - fails.
- [ ] **Step 3: Implement** as above.
- [ ] **Step 4: Run** - pass.
- [ ] **Step 5: Commit** (`src-tauri/src/skills/ src-tauri/src/lib.rs src-tauri/tests/suite/skills_manifest.rs src-tauri/tests/suite/main.rs`), message `feat(v2): skill manifest (tcm.json) with capability checks` + Co-Authored-By line.

### Task 6: Library types, SKILL.md front matter and the index file

**Files:**
- Modify: `src-tauri/src/skills/mod.rs` (types, `root`, `installed`, `list_installed`)
- Create: `src-tauri/src/skills/skill_md.rs`, `src-tauri/src/skills/index.rs`
- Create: `src-tauri/tests/suite/skills_index.rs`; Modify: `suite/main.rs`

**Interfaces:**
- Produces:
  ```rust
  // mod.rs
  #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
  pub enum SkillSource { Foundry, LocalFolder }
  #[derive(Clone, Debug, PartialEq, Serialize, Deserialize, specta::Type)]
  pub struct InstalledSkill { pub kit: String, pub name: String, pub source: SkillSource,
      pub commit: Option<String>, pub dir: PathBuf, pub manifest: Option<SkillManifest>,
      /// Foundry only: the git tree sha of the skill's folder when installed (update check).
      #[serde(default)] pub folder_sha: Option<String> }
  pub const LOCAL_KIT: &str = "local";
  pub const SKILL_FILE: &str = "SKILL.md";
  pub fn try_root(app: &tauri::AppHandle) -> Option<PathBuf>;   // app_local_data_dir()/skills, failure logged
  pub fn root(app: &tauri::AppHandle) -> PathBuf;               // try_root(..).unwrap_or_default()
  pub fn installed(app: &tauri::AppHandle, name: &str) -> Option<InstalledSkill>;
  pub fn list_installed(app: &tauri::AppHandle) -> Vec<InstalledSkill>; // empty when try_root is None
  pub fn installed_in(root: &Path, name: &str) -> Option<InstalledSkill>;
  pub fn list_installed_in(root: &Path) -> Vec<InstalledSkill>;
  // skill_md.rs
  pub fn front_matter_value(text: &str, key: &str) -> Option<String>; // between the leading "---" lines; strips quotes
  // index.rs
  pub const INDEX_FILE: &str = "index.json";
  pub fn read(root: &Path) -> Vec<InstalledSkill>;          // missing/corrupt → empty, never an error
  pub fn write(root: &Path, skills: &[InstalledSkill]) -> Result<(), String>; // crate::ai_tools::atomic_write
  pub fn upsert(root: &Path, skill: InstalledSkill) -> Result<(), String>;   // replaces the same name
  pub fn forget(root: &Path, name: &str) -> Result<(), String>;
  pub fn name_taken_by_other_source(root: &Path, name: &str, source: SkillSource) -> bool;
  ```
  `read` drops entries whose `kit`/`name` fail `fs_safe::plain_folder_name`, and Foundry entries whose `dir` is not inside `root` (a hand-edited index must not point removal elsewhere). `list_installed_in` sorts by kit then name.

- [ ] **Step 1: Failing tests** (`tempfile::tempdir()` roots):
  - `front_matter_is_read_from_the_head_only`: `"---\nname: phx-a\ndescription: \"Does x\"\n---\nname: not-this"` → `name` = `phx-a`, `description` = `Does x`; text without a leading `---` → None.
  - `the_index_round_trips_and_upsert_replaces_by_name`: write two skills, `read` returns both; `upsert` one with a new commit → still two, commit updated; `forget` → one.
  - `a_missing_or_corrupt_index_is_empty`: no file → `vec![]`; `"{"` → `vec![]`.
  - `entries_pointing_outside_the_root_are_dropped`: a Foundry entry with `dir: "C:/Windows"` and one with `name: "../x"` → both dropped by `read`.
  - `names_are_unique_across_sources`: a Foundry `phx-a` recorded → `name_taken_by_other_source(root, "phx-a", LocalFolder)` true, `(…, Foundry)` false.
- [ ] **Step 2: Run** `cd src-tauri && cargo test --test suite skills_index::` - fails.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** - pass.
- [ ] **Step 5: Commit** (`src-tauri/src/skills/ src-tauri/tests/suite/skills_index.rs src-tauri/tests/suite/main.rs`), message `feat(v2): skill library record and index file` + Co-Authored-By line.

### Task 7: `skills/source.rs` - phr-foundry through the GitHub API

**Files:**
- Create: `src-tauri/src/skills/source.rs`
- Modify: `src-tauri/src/cache/keys.rs` (`skills_listing()`, `SKILLS_LISTING_TTL`)
- Create: `src-tauri/tests/suite/skills_source.rs`; Modify: `suite/main.rs`

**Interfaces:**
- Consumes: `crate::ado::{http_client, unpooled_loopback_client, is_loopback_base}`, `crate::fs_safe::plain_folder_name`, `crate::applog::warn`.
- Produces:
  ```rust
  pub const REPO: &str = "hsenidBiz/phr-foundry";
  pub const BRANCH: &str = "main";
  pub const MARKETPLACE: &str = ".claude-plugin/marketplace.json";
  pub const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;
  pub const MAX_SKILL_BYTES: u64 = 20 * 1024 * 1024;
  pub const MAX_SKILL_FILES: usize = 400;
  pub const LIST_FAILED: &str = "The skill list could not be read from GitHub. Check your connection, then try again. Settings → Logs has the details.";
  pub const RATE_LIMITED: &str = "GitHub is limiting requests from this network for now. Try again in an hour.";
  #[derive(Clone, Debug, PartialEq, Deserialize)] pub struct TreeEntry { pub path: String, #[serde(rename = "type")] pub kind: String, pub sha: String, #[serde(default)] pub size: Option<u64> }
  #[derive(Clone, Debug, PartialEq)] pub struct Kit { pub name: String, pub dir: String } // dir = "plugins/<name-from-source>"
  #[derive(Clone, Debug, PartialEq)] pub struct AvailableSkill { pub kit: String, pub name: String, pub path: String, pub folder_sha: String, pub mapped: bool, pub description: Option<String>, pub files: Vec<TreeEntry> }
  #[derive(Clone, Debug, PartialEq)] pub struct Listing { pub commit: String, pub skills: Vec<AvailableSkill> }
  pub enum SourceError { RateLimited, Failed(String) } // Failed carries the raw reason for the log
  pub trait FoundrySource {
      fn head(&self) -> impl Future<Output = Result<String, SourceError>>;                       // GET {api}/repos/{REPO}/commits/{BRANCH} → .sha
      fn tree(&self, commit: &str) -> impl Future<Output = Result<Vec<TreeEntry>, SourceError>>;  // GET {api}/repos/{REPO}/git/trees/{commit}?recursive=1; truncated:true → Failed
      fn file(&self, commit: &str, path: &str, cap: u64) -> impl Future<Output = Result<Vec<u8>, SourceError>>; // GET {raw}/{REPO}/{commit}/{path}, stops past cap
  }
  pub struct GithubFoundry { api: String, raw: String }
  impl GithubFoundry { pub fn live() -> Self; /* https://api.github.com + https://raw.githubusercontent.com */ pub fn loopback(port: u16) -> Self; /* both http://127.0.0.1:{port}, raw under /raw */ }
  pub fn parse_marketplace(text: &str) -> Result<Vec<Kit>, String>;
  pub fn skills_in_tree(kits: &[Kit], tree: &[TreeEntry]) -> Vec<AvailableSkill>;
  pub async fn list_available<S: FoundrySource>(source: &S) -> Result<Listing, String>; // sentences out, raw logged
  pub fn sentence(e: SourceError, doing: &str) -> String; // logs "skills: {doing}: {raw}", returns LIST_FAILED / RATE_LIMITED
  ```
  - Every request: `User-Agent: phr-tcm` (GitHub's API refuses requests without one); API requests also `Accept: application/vnd.github+json`. A 403 or 429 whose `x-ratelimit-remaining` is `0` → `RateLimited`. Transport errors → `Failed(format!("{e}"))` (raw reqwest text goes only to the log). The client is `unpooled_loopback_client()` when `is_loopback_base(&self.api)`, else `http_client()`.
  - `parse_marketplace` keeps a plugin only when `source` is exactly `./plugins/<n>` with `plain_folder_name(n)` and `n` not starting with `.`; others are skipped (logged).
  - `skills_in_tree`: for each kit, every `tree` entry whose path is `{dir}/skills/<skill>` (one level, `plain_folder_name`) and whose folder holds `{path}/SKILL.md` as a blob. `files` = blobs under `{path}/`; `mapped` = `{path}/tcm.json` present; `folder_sha` = that tree entry's sha. Sorted by kit, name.
  - `list_available`: `head` → `tree` → `file(MARKETPLACE, 1 MiB)` → `parse_marketplace` → `skills_in_tree`, then for each skill read `description` from its SKILL.md? **No** - leave `description: None` here (one request per skill); it is filled from the installed copy in `listing.rs`.
  - `keys.rs`: `pub const SKILLS_LISTING_TTL: Duration = Duration::from_secs(10 * 60);` and `pub fn skills_listing() -> String { "skills-listing:phr-foundry".to_string() }` (session tier only; documented beside the other session keys).

- [ ] **Step 1: Failing tests:**
  - `the_marketplace_keeps_only_plugin_folders`: JSON with sources `./plugins/dev-kit`, `./plugins/../x`, `https://example.com/x`, `./other/y` → one kit `{ name: "dev-kit", dir: "plugins/dev-kit" }`.
  - `skills_are_found_one_level_under_each_kit`: a tree with `plugins/qa-kit/skills/phx-a/SKILL.md`, `.../phx-a/tcm.json`, `.../phx-a/references/x.md`, `plugins/qa-kit/skills/phx-b/README.md` (no SKILL.md), `plugins/qa-kit/skills/phx-a/deep/skills/z/SKILL.md` → exactly one skill `phx-a`, `mapped == true`, `files.len() == 3`, `folder_sha` = the tree entry's sha.
  - `the_live_source_points_only_at_github`: `GithubFoundry::live()` URLs (expose `pub fn head_url(&self) -> String`, `tree_url`, `file_url` for this test) start with `https://api.github.com/repos/hsenidBiz/phr-foundry/` or `https://raw.githubusercontent.com/hsenidBiz/phr-foundry/`.
  - `a_listing_is_read_from_a_loopback_github` (`#[tokio::test]`, wiremock on 127.0.0.1): mount `GET /repos/hsenidBiz/phr-foundry/commits/main` → `{"sha":"<40 hex>"}`, the tree, and `/raw/hsenidBiz/phr-foundry/<sha>/.claude-plugin/marketplace.json`; assert `list_available(&GithubFoundry::loopback(port))` returns that commit and one skill; assert the requests carried a `user-agent` header.
  - `failures_are_sentences_without_a_url`: wiremock answers the commits call with 500 → `Err(LIST_FAILED)`; with 403 + `x-ratelimit-remaining: 0` → `Err(RATE_LIMITED)`; a dead port → `Err(LIST_FAILED)`; each error string has no `"http"` and no `"127.0.0.1"`. Take `crate::serial::log_tail()` and assert the log tail holds the raw reason (follow how `ado_network.rs` reads the tail).
  - `a_truncated_tree_is_refused`: tree body `{"truncated":true,"tree":[]}` → `Err(LIST_FAILED)`.
- [ ] **Step 2: Run** `cd src-tauri && cargo test --test suite skills_source::` - fails.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `skills_source::`, then `ado_network::` and `cache::` (the tripwires) - pass.
- [ ] **Step 5: Commit** (`src-tauri/src/skills/source.rs src-tauri/src/skills/mod.rs src-tauri/src/cache/keys.rs src-tauri/tests/suite/skills_source.rs src-tauri/tests/suite/main.rs`), message `feat(v2): read the phr-foundry skill list through the GitHub API` + Co-Authored-By line.

### Task 8: `skills/install.rs` - install, update, remove

**Files:**
- Create: `src-tauri/src/skills/install.rs`
- Modify: `src-tauri/tests/suite/serial.rs` (`pub fn skills() -> MutexGuard<'static, ()>` with a doc line: taken by every test that installs, because the install claim is one process-wide flag)
- Create: `src-tauri/tests/suite/skills_install.rs`; Modify: `suite/main.rs`

**Interfaces:**
- Consumes: `FoundrySource`, `AvailableSkill`, `Listing`, `index::{upsert, forget, read, name_taken_by_other_source}`, `manifest::parse`, `fs_safe::{join_inside, plain_folder_name}`, `MAX_*` caps.
- Produces:
  ```rust
  pub const INSTALL_FAILED: &str = "The skill could not be downloaded, so nothing changed. Check your connection, then try again. Settings → Logs has the details.";
  pub const DAMAGED: &str = "The skill's files were not safe to keep, so it was not installed. Settings → Logs has the details.";
  pub const BUSY: &str = "Another skill is being installed. Try again when it finishes.";
  pub const NOT_FOUND: &str = "That skill is no longer on phr-foundry. Refresh the list.";
  pub fn name_taken(name: &str) -> String; // "A skill called {name} is already in the library from a local folder. Remove it first."
  pub async fn install<S: FoundrySource>(root: &Path, source: &S, listing: &Listing, kit: &str, name: &str) -> Result<InstalledSkill, String>;
  pub fn update_available(installed: &InstalledSkill, listing: &Listing) -> bool;
  pub fn remove(root: &Path, name: &str) -> Result<(), String>;
  ```
  - `install` steps, in order: one-at-a-time claim (`static INSTALLING: AtomicBool` + Drop guard, `BUSY` when held) → find `(kit, name)` in `listing` (`NOT_FOUND`) → refuse if `name_taken_by_other_source(root, name, Foundry)` → check `listing.commit` is 40 hex and kit/name are plain names → check `files.len() <= MAX_SKILL_FILES`, each tree `size <= MAX_FILE_BYTES`, sum `<= MAX_SKILL_BYTES` → for every file compute `rel = path.strip_prefix("{skill.path}/")` and `fs_safe::join_inside(&incoming, rel)`; any None refuses the whole skill **before any download** (`DAMAGED`) → create `root/.incoming-<pid>-<n>` (guard removes it unless kept, like `guide::Incoming`) → download each file with `cap = MAX_FILE_BYTES`, keeping a running total against `MAX_SKILL_BYTES` → require `SKILL.md` → if `tcm.json` present, `manifest::parse(text, name)` (its sentence is returned as is) → `target = root/kit/name/commit`; remove a leftover `target`, `rename(incoming, target)`, keep → `index::upsert` (on failure remove `target`, return `INSTALL_FAILED`) → remove every other folder under `root/kit/name/` (failures logged, harmless). Network failures map through `source::sentence(.., "installing {name}")`, but the returned sentence is `INSTALL_FAILED` (or `RATE_LIMITED`).
  - Update = `install` again with a fresh listing; `update_available` is `installed.source == Foundry && installed.folder_sha.as_deref() != Some(&skill.folder_sha)` for the listing entry of the same kit/name (false when the skill is no longer listed).
  - `remove`: Foundry → `remove_dir_all(root/kit/name)` only after checking both are plain names and the path is inside `root`, then `index::forget`; LocalFolder → `index::forget` only. Unknown name → Ok (nothing to do).

- [ ] **Step 1: Failing tests** with a `FakeFoundry { files: HashMap<String, Vec<u8>>, fail_on: Option<String>, calls: Mutex<Vec<String>> }` implementing `FoundrySource` (as `guide.rs`'s tests do with `FakeGuide`), and a helper `listing(commit, &[(path, bytes)])` building a one-skill `Listing` (kit `qa-kit`, name `phx-a`). Each test takes `crate::serial::skills()`.
  - `a_skill_installs_under_its_commit_and_is_recorded`: files `SKILL.md`, `references/x.md`, `tcm.json` (valid, `skill: "phx-a"`) → `root/qa-kit/phx-a/<commit>/references/x.md` exists with its bytes; `installed_in(root, "phx-a")` has `commit == Some(commit)`, `manifest.is_some()`, `folder_sha` set; no `.incoming-*` under `root`.
  - `a_tree_path_escaping_the_skill_is_refused`: a listing file path `plugins/qa-kit/skills/phx-a/../../../evil.md` → `Err(DAMAGED)`; `fake.calls` is empty (nothing downloaded); nothing under `root` but possibly the empty root.
  - `a_failed_download_keeps_the_old_version_and_no_temp_folder`: install commit A; then a listing at commit B whose second file fails → `Err(INSTALL_FAILED)`; `root/qa-kit/phx-a/A/SKILL.md` still there, B absent, index still says A, no `.incoming-*`.
  - `an_update_replaces_the_old_commit`: install A then B (different `folder_sha`) → only `B` remains under `root/qa-kit/phx-a/`; index says B.
  - `update_available_follows_the_folder_sha`: same sha → false; different → true; skill missing from listing → false; a LocalFolder record → false.
  - `oversize_and_too_many_files_are_refused_before_download`: one file `size: Some(MAX_FILE_BYTES + 1)` → `Err(DAMAGED)`, no calls; `MAX_SKILL_FILES + 1` files → `Err(DAMAGED)`.
  - `a_refused_manifest_is_not_installed`: `tcm.json` with `replaces` value `run_shell` → Err containing `run_shell`; nothing recorded, no target folder.
  - `a_missing_skill_md_is_refused`: listing without `SKILL.md` → `Err(DAMAGED)`.
  - `remove_deletes_a_foundry_copy_but_never_a_local_folder`: Foundry install then `remove` → `root/qa-kit/phx-a` gone, not in index. A LocalFolder record whose `dir` is a temp folder holding `SKILL.md` → `remove` → folder and `SKILL.md` still exist, record gone.
  - `a_second_install_while_one_runs_is_busy`: a fake whose `file` waits on a `tokio::sync::Notify`; start one install, then a second returns `Err(BUSY)`; release the first, it succeeds.
  - `names_already_taken_locally_are_refused`: record a LocalFolder `phx-a`, then install Foundry `phx-a` → `Err(name_taken("phx-a"))`.
- [ ] **Step 2: Run** `cd src-tauri && cargo test --test suite skills_install::` - fails.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** - pass.
- [ ] **Step 5: Commit** (`src-tauri/src/skills/install.rs src-tauri/src/skills/mod.rs src-tauri/tests/suite/serial.rs src-tauri/tests/suite/skills_install.rs src-tauri/tests/suite/main.rs`), message `feat(v2): install, update and remove skills with an atomic swap` + Co-Authored-By line.

### Task 9: `skills/local.rs` - a local folder as a skill source

**Files:**
- Create: `src-tauri/src/skills/local.rs`
- Create: `src-tauri/tests/suite/skills_local.rs`; Modify: `suite/main.rs`

**Interfaces:**
- Consumes: `skill_md::front_matter_value`, `manifest::parse`, `index::{upsert, name_taken_by_other_source}`, `fs_safe::plain_folder_name`.
- Produces:
  ```rust
  pub const NO_SKILL_FOUND: &str = "That folder has no SKILL.md, and none of the folders directly inside it has one.";
  pub const NOT_A_FOLDER: &str = "That is not a folder TCM can read.";
  #[derive(Clone, Debug, PartialEq, Serialize, specta::Type)]
  pub struct LocalAddAnswer { pub added: Vec<String>, pub skipped: Vec<SkippedSkill> }
  #[derive(Clone, Debug, PartialEq, Serialize, specta::Type)]
  pub struct SkippedSkill { pub name: String, pub reason: String }
  pub fn add_local(root: &Path, folder: &Path) -> Result<LocalAddAnswer, String>;
  ```
  Rules: `folder` must be an existing directory (`NOT_A_FOLDER`). If it holds `SKILL.md` it is one skill; otherwise each direct child directory holding `SKILL.md` is one (sorted); none → `NO_SKILL_FOUND`. Name = front-matter `name` when it is a plain folder name, else the folder's own name. A skill is skipped (with its reason) when its name is not plain, when a Foundry skill has that name (`name_taken`-style sentence: "A skill called {name} is already installed from phr-foundry. Remove it first."), or when its `tcm.json` is refused (the manifest sentence). Each added skill is upserted as `InstalledSkill { kit: LOCAL_KIT, source: LocalFolder, commit: None, dir: <canonical folder>, manifest, folder_sha: None }`. Nothing is copied. Re-adding replaces the earlier record of that name.

- [ ] **Step 1: Failing tests** (temp folders; copy shapes from the reference skills, never their contents):
  - `a_folder_of_skills_adds_each`: `outer/phx-a/SKILL.md` (front matter `name: phx-a`), `outer/phx-b/SKILL.md`, `outer/notes/readme.md` → `added == ["phx-a","phx-b"]`; both recorded with `dir` = their folders, `source == LocalFolder`, `kit == "local"`.
  - `a_single_skill_folder_adds_itself_by_its_front_matter_name`: `folder/SKILL.md` with `name: phx-c` (folder called `whatever`) → `added == ["phx-c"]`.
  - `nothing_to_add_says_so`: empty folder → `Err(NO_SKILL_FOUND)`; a file path → `Err(NOT_A_FOLDER)`.
  - `a_refused_manifest_or_taken_name_is_skipped_with_its_reason`: `phx-a` with a bad `tcm.json`, and a Foundry `phx-b` already recorded → `added` is empty or holds the others, `skipped` names both with reasons containing the bad capability and "phr-foundry".
  - `nothing_is_copied_into_the_library`: after adding, `root` holds only `index.json`.
- [ ] **Step 2: Run** `cd src-tauri && cargo test --test suite skills_local::` - fails.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** - pass.
- [ ] **Step 5: Commit** (`src-tauri/src/skills/local.rs src-tauri/src/skills/mod.rs src-tauri/tests/suite/skills_local.rs src-tauri/tests/suite/main.rs`), message `feat(v2): add skills from a local folder` + Co-Authored-By line.

### Task 10: Listing rows and the skills commands

**Files:**
- Create: `src-tauri/src/skills/listing.rs`, `src-tauri/src/commands/skills.rs`
- Modify: `src-tauri/src/commands/mod.rs` (`pub mod skills;`), `src-tauri/src/lib.rs` (register the six commands in `collect_commands!`, after `guide::guide_download`)
- Create: `src-tauri/tests/suite/skills_commands.rs`; Modify: `suite/main.rs`
- Regenerate: `src/bindings.ts`

**Interfaces:**
- Produces:
  ```rust
  // listing.rs
  #[derive(Clone, Debug, PartialEq, Serialize, specta::Type)]
  pub struct SkillRow { pub kit: String, pub name: String, pub source: SkillSource, pub commit: Option<String>,
      pub installed: bool, pub update_available: bool, pub mapped: bool, pub missing: bool,
      pub description: Option<String>, pub screen: Option<String>, pub tools: Vec<String>, pub ui_blocks: Vec<String> }
  pub fn installed_rows(installed: &[InstalledSkill]) -> Vec<SkillRow>;
  pub fn available_rows(installed: &[InstalledSkill], listing: &Listing) -> Vec<SkillRow>;
  // commands/skills.rs - each #[tauri::command] #[specta::specta], first statement `crate::experimental::require()?;`
  pub fn skills_list_installed(app: tauri::AppHandle) -> Result<Vec<SkillRow>, String>;
  pub async fn skills_list_available(app: tauri::AppHandle, refresh: bool) -> Result<Vec<SkillRow>, String>;
  pub async fn skills_install(app: tauri::AppHandle, kit: String, name: String) -> Result<Vec<SkillRow>, String>;
  pub async fn skills_update(app: tauri::AppHandle, kit: String, name: String) -> Result<Vec<SkillRow>, String>;
  pub fn skills_remove(app: tauri::AppHandle, name: String) -> Result<Vec<SkillRow>, String>;
  pub fn skills_add_local(app: tauri::AppHandle, path: String) -> Result<LocalAddAnswer, String>;
  ```
  - Row rules: `tools` = the manifest's `replaces` values, deduplicated, sorted; `ui_blocks` = `ui` values likewise; `mapped` = manifest present (installed) or `AvailableSkill.mapped` (available); `missing` = `!dir.join("SKILL.md").is_file()`; `description` = SKILL.md front matter of the installed copy. `available_rows` covers every listed skill (installed or not, `update_available` from `install::update_available`), followed by installed Foundry skills no longer listed.
  - `skills_list_available`: listing from `cache::session_fresh::<Listing>(&keys::skills_listing(), SKILLS_LISTING_TTL)` unless `refresh`; else `source::list_available(&GithubFoundry::live())` then `session_put`. `Listing`/`AvailableSkill`/`TreeEntry` derive `Clone` (already) for this.
  - `skills_install`/`skills_update`: fetch a fresh listing (always `refresh`, so an update installs what is there now; store it in the cache), then `install::install`; return `installed_rows`. `try_root` None → `install::INSTALL_FAILED`.
  - `skills_add_local`: `path.trim()` empty → `local::NOT_A_FOLDER`; runs on `spawn_blocking`.

- [ ] **Step 1: Failing tests:**
  - `rows_show_the_mapped_tools_and_state`: one installed Foundry skill with a manifest (replaces values `skill_setup`, `draw_journeys`, `skill_setup`; ui `review_panel`) and a listing with that skill at a new `folder_sha` plus one unmapped skill → `available_rows` gives 2 rows; the first has `tools == ["draw_journeys","skill_setup"]`, `ui_blocks == ["review_panel"]`, `installed && update_available`; the second `!installed && !mapped && tools.is_empty()`.
  - `a_local_skill_whose_folder_went_is_missing`: LocalFolder record with a deleted dir → `installed_rows` row `missing == true`.
  - `every_skills_command_checks_experimental_first`: read `src/commands/skills.rs` (via `env!("CARGO_MANIFEST_DIR")`); split on `#[tauri::command]`; for every chunk after the first, the first statement inside the fn body (`{` after the signature, skipping whitespace and comments) is `crate::experimental::require()?;`; and the number of chunks is 6.
  - `every_skills_command_is_registered`: `src/lib.rs` contains `skills::skills_list_installed`, `skills::skills_list_available`, `skills::skills_install`, `skills::skills_update`, `skills::skills_remove`, `skills::skills_add_local`.
- [ ] **Step 2: Run** `cd src-tauri && cargo test --test suite skills_commands::` - fails.
- [ ] **Step 3: Implement**, register, then `cd src-tauri && cargo test --test bindings` (check `bindings_never_expose_a_token` passes and `src/bindings.ts` gains `skillsListInstalled` … `skillsAddLocal`, `SkillRow`, `SkillSource`, `LocalAddAnswer`).
- [ ] **Step 4: Run** `skills_commands::`, `skills_install::`, `skills_source::`, then `npx tsc --noEmit` - pass.
- [ ] **Step 5: Commit** (`src-tauri/src/skills/ src-tauri/src/commands/skills.rs src-tauri/src/commands/mod.rs src-tauri/src/lib.rs src-tauri/tests/suite/skills_commands.rs src-tauri/tests/suite/main.rs src/bindings.ts`), message `feat(v2): skills commands behind the Experimental switch` + Co-Authored-By line.

### Task 11: The Skills card in Settings

**Files:**
- Create: `src/components/settings/SkillsCard.tsx` (the card: queries, Refresh, Add a local folder, sections), `src/components/settings/SkillItem.tsx` (one row and its buttons)
- Modify: `src/screens/Settings.tsx` (one import; render `<SkillsCard />` right after the General `SettingsCard`; the card itself returns null while Experimental is off or in capture mode)
- Create: `tests/components/settings/SkillsCard.test.tsx`

**Interfaces:**
- Consumes: `useExperimental`, `isCaptureMode`, `commands.skills*`, `type SkillRow`, `type LocalAddAnswer`, `open` from `@tauri-apps/plugin-dialog`, `SettingsCard`, `SettingRow`, `Button`, `toast`, icons `IconDownload` (Install), `IconRefresh` (Update and Refresh), `IconRemove` (Remove), `IconBrowse` (Add a local folder).
- Produces: `export default function SkillsCard(): JSX.Element | null`; `export default function SkillItem(props: { row: SkillRow; busy: boolean; onInstall(): void; onUpdate(): void; onRemove(): void }): JSX.Element`.

Layout (theme tokens only, `SettingsCard title="Skills" data-settings-card="skills"`):
- A first `SettingRow` description "Skills are instruction packs an assistant runs. They come from phr-foundry on GitHub or from a folder on this computer." with controls `Refresh` (`aria-label="Refresh the skill list"`) and `Add a local folder`.
- "Installed" list (from `skills_list_installed`, `useQuery({ queryKey: ["skills","installed"] })`): each `SkillItem`. Empty: "No skills installed yet."
- "On phr-foundry" list (from `skills_list_available`, key `["skills","available"]`, `refresh=false`; Refresh calls with `true` and `setQueryData`) showing rows with `!installed`. A listing error shows as `<p role="alert" className="text-xs text-danger">` with Rust's sentence; the installed list still shows.
- `SkillItem`: name (`text-sm text-text`), `kit · commit.slice(0,7)` or "Local folder" (`text-xs text-muted`), description when present, then either "Uses: {tools.join(", ")}" (plus "Shows: {ui_blocks.join(", ")}" when any) or "Not mapped for TCM" when `!mapped`; "Folder missing" (`text-danger`) when `missing`. Buttons: `Install` when `!installed`; `Update` when `update_available`; `Remove` when installed. Button aria-labels name the skill: `Install phx-a`, `Update phx-a`, `Remove phx-a`. All disabled while any mutation runs.
- Mutations replace `["skills","installed"]` with the returned rows and invalidate `["skills","available"]`; errors go to `toast.error(String(e))`. Add a local folder: `open({ directory: true })`, cancel does nothing; success toasts "Added {added.join(", ")}." and, when `skipped` is non-empty, `toast.warning` "Not added: {name} - {reason}" per skipped skill.

- [ ] **Step 1: Failing tests** (`setExperimentalForTest`, `mockIPC`, `vi.mock("@tauri-apps/plugin-dialog", ...)`, toast mocked; `afterEach` resets the store and mocks):
  - "hidden while Experimental is off": `setExperimentalForTest(false)` → no heading "Skills".
  - "lists installed skills with the tools their tcm.json maps": `skills_list_installed` → one row `{ name: "phx-a", installed: true, mapped: true, tools: ["draw_journeys","skill_setup"], ui_blocks: ["review_panel"], ... }`; expect text "Uses: draw_journeys, skill_setup" and "Shows: review_panel", and a button `Remove phx-a`.
  - "an unmapped skill says so": row with `mapped: false` → text "Not mapped for TCM".
  - "install calls Rust and shows the new installed list": available row `phx-b` not installed; click `Install phx-b`; expect `skills_install` called with `{ kit: "qa-kit", name: "phx-b" }`; after it answers with a row list holding `phx-b` installed, `Remove phx-b` appears.
  - "update shows only when one is available": row with `update_available: true` → `Update phx-a` button; without → absent.
  - "a listing failure shows Rust's sentence and keeps the installed list": `skills_list_available` throws the `LIST_FAILED` text → `role="alert"` holds it; `Remove phx-a` still present.
  - "Refresh asks again past the cache": click `Refresh the skill list` → a `skills_list_available` call with `{ refresh: true }`.
  - "adding a local folder reports added and skipped": dialog returns `"C:\\skills"`; `skills_add_local` → `{ added: ["phx-c"], skipped: [{ name: "phx-d", reason: "R" }] }`; expect `skills_add_local` called with `{ path: "C:\\skills" }`, `toast.success("Added phx-c.")`, `toast.warning("Not added: phx-d - R")`.
  - "no button label ends in dots": every `getAllByRole("button")` name fails `/(\.\.\.|…)$/`.
- [ ] **Step 2: Run** `npx vitest run tests/components/settings/SkillsCard.test.tsx` - fails.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the new file, `npx vitest run tests/screens/Settings.test.tsx tests/ui-consistency.test.ts`, and `npx tsc --noEmit` - pass.
- [ ] **Step 5: Commit** (`src/components/settings/SkillsCard.tsx src/components/settings/SkillItem.tsx src/screens/Settings.tsx tests/components/settings/SkillsCard.test.tsx`), message `feat(v2): Skills card in Settings under Experimental` + Co-Authored-By line.

### Task 12: Whole-suite verification

**Files:** none new (fix only what the runs show, in the file that owns it).

- [ ] **Step 1:** `cd src-tauri && cargo test --tests` - all pass (ignored tests stay ignored).
- [ ] **Step 2:** `cd src-tauri && cargo test --test bindings`, then `git status --short src/bindings.ts` - no change (bindings were committed with Tasks 1 and 10).
- [ ] **Step 3:** `npm test` - all pass. A single `tests/App.test.tsx` failure that passes on re-run is the documented flake; two different failures are not.
- [ ] **Step 4:** `npx tsc --noEmit` and `npm run build` - pass.
- [ ] **Step 5:** If any fix was needed, commit it with a message naming what was fixed + the Co-Authored-By line. Then report for the hand check owed by the owner: turn Experimental on, Refresh (phr-foundry lists today's kits, all "Not mapped for TCM"), install and remove one skill, Add a local folder pointing at the unpacked reference skills (three skills added, "Not mapped for TCM"), turn Experimental off (the card goes, the files stay).
