# SonarQube fix round (2026-12-18)

**Goal:** fix the SonarQube findings that are real, in one beta: keyboard and
screen-reader access on clickable non-controls, promises whose failure goes
nowhere, file work that blocks async tasks, and regular expressions that can
go super-linear. Narrow the analysis to code that ships.

**Owner decisions (2026-12-18):** do the analysis refresh and this fix round;
the shipped database passwords (`db_defaults.rs`) are NOT part of it.

**Findings list:** `.superpowers/sonar/findings-2026-12-18.md` (git-ignored; line
numbers are from the 30 Nov analysis, code has moved since).

## Global constraints

- `CLAUDE.md` is binding. Theme tokens only; icons from `lib/actionIcons.ts`;
  no button label ends in an ellipsis; `tests/ui-consistency.test.ts` is
  never weakened; bindings never hand-edited.
- No behaviour change a user can see beyond what each task names. A
  keyboard fix may add focusability and Enter/Space handling; it must not
  change what a mouse click does.
- Never log wiki, answer, journey or step content; user-facing errors name
  no URL (log the raw error with `applog`, show a sentence).
- One build or test command at a time. Never `cargo fmt`. Never set
  `CARGO_TARGET_DIR`. No compiler or tsc warnings.

## Task 1: Analyse only code that ships

`.sonarcloud.properties`: remove `scripts` from `sonar.sources` and add
`src/dev/**` (development-only demo data and fault injection) to
`sonar.exclusions`. `docs-site/src` stays (it builds the shipped guide).

If `scripts/csp-verify.mjs` and `scripts/e2e-smoke.mjs` are referenced by
nothing (`package.json`, other scripts, docs, CI), delete them; if either is
referenced, keep it and say so in the report.

## Task 2: Keyboard and screen-reader access (S6848, S6852, S6845)

For every listed element that has a click handler on a non-control (a
`div`/`span`/`li`/`tr`): prefer turning it into a real `<button
type="button">` (or a link) styled as before. Where that is not possible
(it contains other controls, it is a table row), give it the right `role`,
`tabIndex={0}` and an `onKeyDown` that runs the same action on Enter and
Space. A `tabIndex` on a non-interactive element with no handler (S6845) is
removed unless it is a deliberate scroll or focus target, in which case it
gets the role that says so. Cover each changed screen with a test that the
element is reachable by role and that Enter runs the action.

## Task 3: Promises that fail silently (S9383)

`src/app/useBridgeContextSync.ts`, `src/app/useWarmCaches.ts`,
`src/lib/audioSpectrum.ts`, `src/components/SplitText.jsx`,
`docs-site/src/render/overview-labels.ts`, plus `src/lib/blob.ts` (S6671:
reject with an `Error`). Each un-awaited promise gets an explicit outcome: a
`.catch` that does what the surrounding code already does with failures
(report through the existing log/toast path, or ignore with `void` and a one
line comment saying why the failure is harmless). Test the failure path where
the module already has tests.

## Task 4: Regular expressions (S8786)

Every listed pattern that can backtrack quadratically on a long run (`/\.+$/`,
`/\\+$/`, `/\n*$/`, `/[\\/]+$/`, `(\s+...)+$`, `(\s+of)?(?:^|\s+)` and the
like): rewrite with the same result in linear time (a loop that trims the
trailing characters, an anchored or possessive-equivalent form, or a split).
Each rewritten function gets a test that pins the old behaviour on normal
input and runs a 100,000-character adversarial input in well under a second.

## Task 5: Blocking file work in async code (S7493)

For each listed site in `src-tauri/src` that runs inside an `async fn` on the
Tokio runtime: move the file work to `tokio::fs` or wrap it in
`tokio::task::spawn_blocking`, keeping the same errors and the same result.
A site that is already inside `spawn_blocking`, or in a sync function only
ever called from one, is left alone and listed in the report as a false
positive. Test files under `src-tauri/tests` are out of scope.

## Verification

`npx tsc --noEmit`, `npm test`, `cd src-tauri && cargo test --tests`, and
`cargo test --test bindings` with `git diff src/bindings.ts` empty - one at a
time.
