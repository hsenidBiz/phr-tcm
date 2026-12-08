# Playwright Runner listing: kept on disk at any size, fewer projects listed

> For agentic workers: REQUIRED SUB-SKILL: superpowers:subagent-driven-development. Opus plans and reviews, Sonnet implements, never Fable. No push, no release.

**Goal:** opening the Runner after a restart reuses the kept listing whatever its size, and a fresh listing compiles only the projects the tree shows.

**Spec:** `docs/superpowers/specs/2026-10-18-pw-runner-speed-design.md`, "Decided" items 1 and 2. The 8-hour TTL is already gone (c6b8c7fb), and `kept_listing` already trims the listing.

**Evidence (owner's laptop, 2026-12-08):**
- `pw-timing: pw_list took 120515 ms`, then `LIST_TIMED_OUT`.
- The log says the listing is 1,367,829 bytes, "kept for this session only", so every restart lists the tests again.
- From the command line, listing all 6 projects takes 91 s cold and 52 s warm. Listing only `--project=SL --project=PH --project=IN` takes 24 s.

## Global constraints

- **One cache per side.** The new storage lives inside `src-tauri/src/cache/` and nowhere else. Every key and TTL goes in `cache/keys.rs`.
- **Same wipe as everything else.** The new files go on `cache::clear()` and on a different account's `claim_for`, the same as `cache.json`.
- **One clone's listing on disk.** `evict_pw_lists` keeps exactly one clone's listing at a time, including its large file.
- **Not a fix:** raising `LIST_TIMEOUT`.
- **Tests:** every Rust test lives in `src-tauri/tests/suite/<module>.rs`, with a `mod` line in `suite/main.rs`. No `#[cfg(test)]` in `src/`.
- **Gates:** run them one at a time.
  1. `cd src-tauri && cargo test --tests`
  2. `npm test`
  3. `npx tsc --noEmit`
- **Messages:** user-facing text names no path or URL.

## Task 1: large values in their own file (Rust cache)

**Approach.** The cache gets a large-value tier.
- **Where:** one file per key, in a `cache/` folder beside `cache.json` (`<dir>/cache/<sha256-of-key hex>.json`).
- **How it is written:** atomically, by writing a temp file and renaming it, as `cache.json` is written.
- **How it is read:** `cache.json` keeps a small entry for the key: its timestamp, the owner and a marker saying the value is in a file. The value itself lives in the file.
- **What the API looks like:** `get`, `put`, `forget` and `evict_pw_lists` behave the same for callers. Either:
  - `put` sends any serialized value of at least `keys::LARGE_VALUE_MIN` (new constant, 256 KiB) to a file; or
  - an explicit `put_large` / `get_large` pair is added.

  The implementer picks one and says why. Prefer whichever keeps `list()` in `pw_repo/runner.rs` simplest.
- **Removal:** forgetting, evicting, or a TTL expiry that drops an entry deletes its file too. So do `clear()` and `claim_for` with a different account, and they also delete any stray files in `cache/`.
- **Startup:** a marker whose file is missing or can't be read counts as a miss. Loading the cache deletes any file in `cache/` that no entry points at.
- **The listing itself:**
  - `list()` puts the listing whatever its size, and the "kept for this session only" branch goes.
  - `PW_LIST_PERSIST_MAX` is removed. Its keys.rs comment is updated to describe the file tier.
  - A kept listing older than 30 days is dropped (spec): add `keys::PW_LIST_MAX_AGE_MS` and read the listing with `fresh` instead of `get`.

**Tests** (in the existing `tests/suite/cache.rs`, or a new `suite/cache_large.rs` with its `mod` line):
- a value over 1 MB put, then the store reloaded from disk (a new `Store` on the same dir, as the existing reload tests do), comes back equal, and `cache.json` stays small (under 64 KiB);
- `clear()` removes the file;
- `claim_for` by a different account removes the file;
- putting a second clone's `pw_list` removes the first clone's file (evict);
- a marker whose file was deleted from outside is a miss, not a panic;
- an orphan file in `cache/` is gone after the store loads.

## Task 2: list only the projects the tree shows

**Facts:**
- The tree keeps a spec only under its owning project (`layout::owning_project`): the uppercased first folder under `suites/`, with `common-components` going to `SL`. Folders starting with `_` are skipped.
- So `unit` (testDir `.`), `generated-setup` and `generated` (`suites/_generated`) never reach the tree. `owned()` drops them.
- `run_args` already passes `--project=` for the projects of the tests being run.
- The fingerprint covers `suites/**/*.spec.ts` and `playwright.config.ts`, which is all that SL, PH and IN read. The `unit` project reads files outside it, so dropping `unit` makes the listing and the fingerprint agree.

**Approach:**
- **Which projects to list:** `pub fn list_projects(clone: &Path) -> Vec<String>`, in `pw_repo/runner.rs` (or a small new `pw_repo/projects.rs` if runner.rs needs it). It works the way the tree works:
  - take each first-level folder under `suites/` that `layout` does not skip;
  - map it through `layout::owning_project`, dedupe and sort;
  - keep only names that appear as a project `name: '<X>'` (single or double quotes) in `playwright.config.ts`, so a folder with no project never produces `--project=X`, which Playwright refuses.

  If nothing is left (the config can't be read, or no names match), return empty. No names are hardcoded.
- **The listing command:** `list_args()` becomes `list_args(projects: &[String])`. It adds `--project=X` per project and lists everything when the list is empty. `list()` calls it with `list_projects(clone)`.
- **The cache key:** the kept listing must be invalidated when the projects listed change. Join the project list into what is hashed: `fingerprint_hash(&format!("{fingerprint}\n{projects}"))`, or an equivalent.
- **Dry count:** no change. It already lists only the run's projects with `--test-list`, and `count_matches` uses `owned()`, which gives the same result for the full listing and the filtered one.

**Tests** (in the existing suite module that covers `list_args` / runner, found by grep):
- `list_projects` on a temp clone with `suites/sl`, `suites/ph`, `suites/in`, `suites/common-components` and `suites/_generated`, plus a config naming unit, SL, PH, IN, generated-setup and generated, gives `[IN, PH, SL]`;
- a `suites/xx` folder with no config project is left out;
- an unreadable or missing config gives `[]`, and `list_args(&[])` has no `--project`;
- `list_args(&["PH","SL"])` holds `--project=PH` and `--project=SL` beside `--list --reporter=json --pass-with-no-tests`;
- the kept listing is relisted when the project set changes.

## Task 3 (only after 1 and 2 are green): show the kept tree while relisting

This is spec "Decided" item 2, bullets 1-3.
- **Rust command:** returns the kept tree without running Playwright, plus whether it matches the clone's current fingerprint and projects.
- **Opening the Runner:**
  - It shows that kept tree at once.
  - When the kept tree is stale, it starts the real listing and shows a line: "Updating the test list. Run, Preview and Debug wait until it is current."
  - Run, Preview and Debug stay disabled while the tree is stale.
  - With no kept tree, the Runner shows "Listing the tests" as today.
- **Rust side:** it never plans a run from a stale tree. That is already the case.
- **Before writing it:** the reviewer re-reads the Runner screen (`src/screens/Playwright/Runner.tsx`, `useSpecsWatch.ts`) and plans this task separately.

## Measuring

The before and after `pw-timing: pw_list` for a first open after a restart.
- **Before:** the owner's laptop, 120515 ms.
- **On this machine:** command-line timings of the full listing and the filtered one against this machine's clone, plus the in-app timing if a dev app run is possible.
