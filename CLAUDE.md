# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

This repository is a Tauri 2 desktop app (Rust backend, React 19 +
TypeScript frontend) for bulk-creating and editing Azure DevOps **Test
Case** work items against a Product Backlog Item, plus a Work Manager
board. Users sign in with Microsoft (Entra ID), pick an org/project/PBI,
build test cases by hand / by importing JSON / by editing existing ones,
review a queue, then upload them — each linked to the PBI and surfaced on
the board via a requirement-based test suite.

Read `README.md` for the feature set, security model and architecture.

**The old PyQt5 app (v1) is frozen on the `v1` branch** and is no longer
developed. It is not on `main` and takes no further updates; that
branch's own `CLAUDE.md` still describes it. v1 installs update themselves
through Velopack from their own public releases repo, so they are
unaffected by anything here.

## Commands

All of these run from the repository root:

```bash
npm install                  # install frontend deps
npm run tauri dev            # run the app
npm test                     # vitest (jsdom) - the frontend suite
                             # frontend tests live in tests/, mirroring src/
npx tsc --noEmit             # typecheck
npm run build                # production frontend build (tsc + vite)
npm run tauri build          # build the desktop binary
cd src-tauri && cargo test --tests   # the Rust suite
```

**Every Rust test in this crate is an integration test under
`src-tauri/tests/`** — never a `#[cfg(test)]` module inside `src/`.
Only integration-test binaries get the Common-Controls v6 manifest link
args, and a test binary that links tauri dies at startup without them
(`STATUS_ENTRYPOINT_NOT_FOUND`). See the note at the top of
`tests/bindings.rs`.

**They are all ONE binary**: `src-tauri/tests/suite/`, one module per
file, declared in `suite/main.rs`. A new test file goes in that folder
and gets a `mod` line there - never a new file directly under `tests/`,
which would be one more full link of the crate plus Tauri. Only
`tests/bindings.rs` stays separate (it is the generator). One module's
tests: `cargo test --test suite <module>::`. One binary is one process,
so a test that sets or reads process-wide state (a static, an env var,
the log tail, the pacer) takes its lock from `suite/serial.rs`, and one
that must move the working directory runs in a child copy of the binary
(see `suite/updater.rs`).

`src/bindings.ts` is **generated** by `cargo test --test bindings` from the
Rust command signatures via tauri-specta. Never hand-edit it; change the
Rust and regenerate.

CI: `.github/workflows/ci.yml` runs on push and pull requests to `main`
in `hsenidBiz/phr-tcm` only (the private copy skips it - its Windows
minutes are billed; SonarQube Cloud analyses that copy automatically)
(Windows runner): `tsc --noEmit`, `npm test`, `npm run build`,
`cargo test --tests`, then fails if `src/bindings.ts` is stale. It does
not run the tests marked `#[ignore]`: they need a real Edge browser or the
network (`suite/updater.rs` reaches github.com). Run the suites above
before pushing anyway.

## Architecture

`README.md` has the full picture. The essentials:

- **Rust owns every secret, and no token crosses the IPC boundary.** The
  access token lives in `AuthState` in memory only. The refresh token is
  kept in Windows Credential Manager (per user, encrypted by Windows) while
  Stay signed in is on - `saved_session.rs`; sign-out or turning it off
  removes it. Database logins also live there (`db/credentials.rs`, behind
  `SecretStore`) and only their public view reaches the webview.
  `tests/bindings.rs` fails the build if a token-shaped field ever appears
  in the generated TypeScript. Rust owns every other secret. The one
  deliberate exception is Auto Test test-account passwords: stored on disk
  in a plain JSON file beside the scripts, and sent to the webview by one
  IPC call (`autoRunListAccounts`) for the Accounts dialog, because
  `Account` in `autorun/accounts.rs` derives `specta::Type`. Proposed
  accounts keep their database-read passwords in plain JSON too (the
  proposals file) until accepted or dismissed; the webview only learns
  whether one exists. Never log
  them, and never add a second call that carries a password.
- **All Azure DevOps calls go through `src-tauri/src/ado/`.** The client
  issues GET / POST / PATCH only, with ONE audited exception:
  `ado/deletion.rs` permanently deletes a Test Case (permission-checked,
  fails closed, confirm dialog says "permanent"). `tests/suite/ado.rs`
  scans every other source file and fails the build on `.delete(` or
  `Method::DELETE`. Preserve that: never add another DELETE anywhere.
  PUT has one audited home too: `ado/wiki_write.rs` writes the skill
  runtime's own wiki pages (only under a feature's Test Analysis / Test
  Design) and attachments, with `If-Match` from the version read, plus one
  task comment - each after the person's yes in TCM;
  `tests/suite/ado_put.rs` fails the build on a PUT anywhere else.
- **Commands live in `src-tauri/src/commands/`**, one module per area,
  exposed to the frontend through the generated bindings.
- **Screens live in `src/screens/`**, shared UI in `src/components/`,
  module-scope stores (`useSyncExternalStore`) in `src/lib/`.
- **Updates** come from this repository's GitHub Releases
  (`hsenidBiz/phr-tcm`), checked at launch and hourly. `updater/mod.rs`
  tries the GitHub API first and the `latest/download` mirror second - the
  comment there explains why that order matters. The old personal feed was
  mirrored through 1.23.6 so every install crossed over; from 1.23.7 only
  phr-tcm is published. Source is pushed to BOTH repositories - `origin` (phr-tcm)
  and `personal` (AvinAlwis/azure-devops-test-case-creator) hold the same
  `main`.

## Testing notes that have cost real time

- **jsdom does no layout and no hit testing.** A full-screen overlay once
  swallowed every click while 655 tests passed, because `fireEvent.click`
  reaches an element a real browser has completely covered. Tests cannot
  catch that class of bug — a manual walk-through can.
- `tests/App.test.tsx` mounts the whole app and is slow; it raises both
  vitest's `testTimeout` and Testing Library's `asyncUtilTimeout`, and it
  still has a documented load-induced flake. One failure that passes on a
  re-run is usually that; two different ones are not.
- `tests/ui-consistency.test.ts` is a gate on this app's own UI
  conventions. Never weaken it to make code pass.

## Important conventions

- **Import/export format** is JSON (`src-tauri/src/import_parser/`). A
  populated case id flags an **update** of that exact work item; a blank
  one creates. This is the only reliable way to update — title matching is
  treated as a duplicate warning, never an update.
- **Steps XML.** Azure DevOps stores steps as a specific
  `Microsoft.VSTS.TCM.Steps` blob — always build/parse it via
  `src-tauri/src/steps_xml.rs`, where step ids start at 2.
- **Theming.** Colours come from CSS custom properties and Tailwind tokens
  (`text-text`, `bg-surface`, `border-border`, `text-success`…). Never
  hardcode a colour; the consistency gate checks this.
- **Caching has exactly one implementation per side** - never add another.
  Webview: `src/lib/cache.ts`. Spread `persistentQuery({ key:
  cacheKeys.x(...), fetcher, ...CACHE.preset })` into `useQuery`; reach for
  `cacheRead`/`cacheWrite` only for merge logic a query can't express. New
  keys go in `cacheKeys` (existing strings are what users already have on
  disk - never change one), new shelf lives in `CACHE`. Rust:
  `src-tauri/src/cache/` - `cache::get/fresh/put/update/forget` for data
  that survives a restart, `session_fresh/session_put` for memory-only
  values; every key and TTL in `cache/keys.rs`. Both wipe themselves when a
  different account signs in. `tests/lib/cache.test.ts` and
  `tests/suite/cache.rs` catch the common ways of adding a private cache - they
  are a tripwire, not proof.
- **A development build has its own identity** (`src-tauri/src/dev_identity.rs`,
  applied to the config in `run()`): identifier + `.dev` (every data folder, the
  WebView2 profile, the single-instance lock), its own Credential Manager
  targets, handshake file and Start with Windows value, `(dev)` on the window
  title. A dev build also refuses every change to the AI tools' settings
  (`~/.claude.json`, commands, agents, allow files: shared names with the installed
  app). A new place the app keeps data must either hang off the identifier or
  go through that module; a release build's names never change.
- **Icons** come from the shared vocabulary in `src/lib/actionIcons.ts`,
  named for what the button DOES, not what it looks like.
- **User-facing errors name no URL.** `reqwest`'s `Display` is `error
  sending request for url (https://dev.azure.com/...?$top=500)` - the
  endpoint and its query string, and nothing anyone can act on. Never pass
  a transport error's `to_string()` to the user: log the raw error
  (`applog`, which is what a bug report ships) and return one of the
  sentences in `ado/transport.rs` via `network_error`. Each says what to
  try and points at Settings → Logs. `tests/suite/ado_network.rs` enforces it.
- **Seeing an error state** is what `src/dev/faults.ts` is for: the dev
  panel's "Force a failure" arms the next command - or every command - to
  come back as a chosen `AdoError`. It patches the bindings rather than
  raising a toast, so the failure travels the real path and the screen's
  own handling is what you are looking at.
- **Help site (How To Use).** `docs-site/` is the source; it builds to
  `src-tauri/help/` (committed). It is NOT in the exe: each release
  publishes it beside the app (`scripts/publish-guide.ps1`, see Releases),
  and Settings downloads it on demand into the app's local data folder
  (`src-tauri/src/guide.rs`), keeps it across updates, and offers Update
  Guide when the running version's guide changed. Development builds open
  `src-tauri/help/index.html` straight from the repository. After a UI or accessible-name change on a documented screen: close
  `tauri dev`, run `npm run docs:dev` (starts the dev app with CDP on
  9333 - leave it signed out, the screenshots use sample data), then
  `npm run docs:shots -- --dry-run`, then `npm run docs:shots` (or
  `--only <shot-id>` to re-take a few shots), then `npm run docs:build`,
  and commit the shots, positions and built site together. `--restore`
  puts the owner's real settings back if a capture run is interrupted
  partway. The guard tests fail the build if the built page is stale or a
  hidden feature is named (the term list lives in `docs-site/src/guard.test.ts`).

## Working conventions (this machine)

- **Commits: use a Bash heredoc — `git commit -F - <<'EOF' … EOF` — never
  PowerShell message flags.** All four PS 5.1 failure modes have happened
  here: embedded quotes in `-m` split into pathspecs; a here-string piped
  to `-F -` puts a UTF-8 BOM in the subject; a here-string as an argument
  parses as a pathspec; and a failing cleanup command later in the same
  block aborts it so the commit silently never lands. Confirm with
  `git log -1`.
- **Releases: run `scripts/release-v2.ps1 -Version X.Y.Z`.** It builds the
  frontend, compiles the app in the background while the gates (cargo
  test + vitest) run, pushes source **first** once they pass, waits for
  the app build, packs with Velopack, and publishes to `hsenidBiz/phr-tcm`.
  Never publish without the source pushed. A failed upload is
  fatal — half-published is what strands people — and the fix is to re-run
  the one named upload, never the whole release. A version `X.Y.Z-beta.N`
  is published as a GitHub prerelease that only installs with Download
  beta builds on receive; its changelog entry uses the same version
  string. Right after the app's phr-tcm upload it runs
  `scripts/publish-guide.ps1`, which uploads the How To Use guide
  (`how-to-use.zip` + `how-to-use.json`) to the same release - the app
  downloads the guide from its own version's release, so a release without
  them cannot open How To Use. If that upload fails, re-run just
  `scripts/publish-guide.ps1 -Version X.Y.Z` (it replaces the assets).
- **The version lives in three places** and the release script refuses if
  they disagree: `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`,
  and a matching entry in `src/lib/changelog.ts`.
- **Big modules** (`QueueSection.tsx`, `App.tsx`, `ImportFile.tsx`,
  `Settings.tsx`) are large: Grep for the region, then a bounded Read —
  don't re-read whole files repeatedly.
- **One job per file.** Put new code in a focused file, not on the end of
  the biggest one nearby. When a round touches a file that has grown a
  second job, split it by job in that same round, as a pure move before the
  feature work. A file holding one connected algorithm stays whole, and a
  stable file nobody is editing is left alone. Size alone is no reason;
  past about 1,000 lines, look for the second job. Source-scanning tests
  read a split folder with `folder_text` (`tests/suite/mcp_source.rs`).
- **The machine is shared with the user.** Run one build or test command at
  a time and wait for it; never run two suites at once.
- **One build cache: `src-tauri/target`.** Never set `CARGO_TARGET_DIR` or
  `--target-dir` (older plans used `target/gate`; that second cache reached
  170 GB). Cargo never deletes what it built, and `target` once reached
  600 GB: `scripts/trim-cargo-cache.ps1` trims it (the release script runs it
  first), and running it by hand after a long stretch of test runs is fine.
