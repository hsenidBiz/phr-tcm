# Build a case's missing data before it runs

**Why (owner, 2026-12-29):** "the data needs to be built before a case is done since we are not testing that the data is there but a certain thing involving the data." A case that stops as Blocked because a record is missing tells the tester nothing about the product.

**Status:** approved by the owner, 2026-12-29 ("build this and release 33").

## Today
- A script's `setup` runs a fixture before every run of the case and passes its outputs to the steps. This already does what the owner wants and does not change.
- `needs_records` names a saved setup. Its database rule is asked before sign-in. Missing means Blocked (`needs_records.rs`, `check_needed`); found is thrown away, so the steps can only use a name written into the script.
- A saved setup is a list of browser actions. Only an assistant's explore session can run it (`setup_run.rs`), in a browser that is already signed in. The setup does not say which account that was.
- A `{{fixture.<id>.<output>}}` whose fixture was never built means Blocked (`setup.rs`, `not_built`).
- `preconditions` name a stage and a fixed value, such as cycle 11171.

## What changes
1. **A missing needed record is built.** The run looks for it as now. Not there: it opens a browser of its own, signs in, runs the setup's actions, confirms the save, asks the find rule again, closes the browser, then starts the case.
2. **The steps get the record.** `{{record.<setup>.id}}` and `{{record.<setup>.name}}` hold the record found or built. Saving refuses a placeholder whose setup is not in `needs_records`.
3. **A shared fixture that was never built is built** at the first case that needs it, once per run.
4. **A saved setup remembers the account** it was made with (its key, never a login). A setup saved before this has none: the case's own account is used.
5. **The assistant's rules change:** data a case uses up comes from the script's own `setup`; a record it only reads comes from `needs_records` with the placeholders, never a name typed into the script. A fixed `preconditions` value is the last choice.
6. **The result says what was built,** on the case and in the report: "Built before the run: Rating scale".

## Limits
- Test environments only (`test_environment`). Elsewhere a missing record is Blocked, as now.
- Only records named with the test name prefix. Everything built goes on the Clean up list, also when the build stops halfway.
- Only a check that ran and found nothing starts a build. A database that did not answer, or Database Access off, never does.
- One build per setup per run. A failed build is not tried again: every case that needs it is Blocked with the build's reason, never Failed.
- A run that must not save builds nothing. (Changed by the owner, 2026-12-30: a case marked Must not save has its data built like any other case, before it starts; only a browser already held to no saves builds nothing.)
- Account leases are kept: the build takes the account as any run does, and lets go before the case signs in.
- A setup input with no value and no unique name cannot be filled in by a run: Blocked, naming the input.

## Not included
- A fixed `preconditions` value that is missing stays Blocked: a new cycle gets a new id, so building one cannot satisfy "cycle 11171". The message will say to give the script a setup.
- Working out undeclared data. The script still has to say what it needs.
- Changing saved scripts by itself. A script with a typed-in name keeps it until an assistant repairs it.

## Approaches
- **A. Build what is missing, reuse what is there (chosen).** Few records are made and runs stay fast. A reused record may have been changed by an earlier case; the marks (changes / needs unchanged) already cover that.
- **B. Always build fresh for every case.** Cleanest, but slow, and it fills the environment. Already available per script as `setup`.
- **C. Build everything at the start of the run.** Simple to follow, but builds data for cases that are later stopped, and an earlier case can use it up before its owner runs.

## Tests
- Found: nothing built, steps get its id and name. Missing: built once, two cases share it.
- Not a test environment, database silent, database off, no-save run: nothing built.
- Build fails: Blocked with the reason, not retried, partial records on the Clean up list.
- An old setup without an account; a missing input value; a placeholder with no declaration refused at save.
- Supervised, unattended and replay-to-a-step starts behave the same.
