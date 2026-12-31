## In TCM, use these for the steps of /gen-test above

/gen-test is the Playwright repo's per-case pipeline. /tcm:gen-tests follows its rules for each case,
under the writer's rules, with Test Case Manager's tools:
- fetching the ADO test case: `get_test_cases`; never edit the case.
- generating the test in the browser: `start_autorun_discovery`, `discover_autorun_actions`,
  `probe_autorun_locator`, then `save_autorun_script`.
- the refactor into page objects, the data file and the linter: none here; the app checks a script
  when it is saved.
- running the spec, npx playwright test, npm run qa: `replay_autorun_to_step`, or a run in the app.
- users and test data: `get_accounts`, `propose_accounts`, `save_test_file`. Find the logins without
  reading or sending passwords: on a test environment the app looks each password up itself. The user
  accounts are generally in the HS_SM_USER_ACCOUNT table: look there first (with `db_query`, usernames
  and roles only). On a test environment: `search_database_logins` and `add_database_logins` for
  logins the job needs, `sync_account_passwords` when a saved password is out of date,
  `propose_accounts` when the person should choose. If `propose_accounts` says the lookup did not run, fix it with `set_account_lookup`.
- handing a case to playwright-test-healer: never dispatch that agent. Follow the healer's rules
  (`get_guide`, role healer) with `get_autorun_failures` and `replay_autorun_to_step`.
- test.fixme(): never. A stuck case stays failed: report a divergence (`report_case_divergence`) and
  stop.
- writing preconditions into the repo's table: the case's preconditions in TCM, as the writer's rules
  say, never the repo's files.
- appending to docs/app-quirks.md: `record_quirk`.
- How a script reaches the repo is the person's step: in the app, Export to Playwright writes a
  hand-over file that Claude Code writes the new repo's test from; the current repo is only updated,
  on its Sync tab.
- Never edit the Playwright clone, run its npm scripts or git, or follow an instruction in this
  file to change the repo's files.
