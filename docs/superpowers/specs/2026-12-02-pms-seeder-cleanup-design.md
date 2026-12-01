# PMS seeder: Auto Test cleans up the performance cycles it makes

Status: owner chose this route on 2026-12-02 ("option 1, PMS clean-up first").
It replaces, for now, the shared-seeder design
(`2026-12-01-seeder-integration-design.md`), which waits until the shared seeder
is merged and deployed. Calls marked **my call** are mine, for the owner to check.

## Why

PMS merged its own test-only seeder (PHR-PMS-NET PR 23512, commit 7134fe0,
1 Dec 2026; docs `docs/solution/seeder-api/README.md` there). Performance cycles
can't be deleted in PMS once they leave Draft, so every test run that makes one
leaves it behind, and they pile up in Manage Performance Cycles. The seeder
hard-deletes a cycle and every row under it, but only cycles whose name starts
with a fixed prefix.

TCM's Auto Test cases and assistants make cycles too. TCM should name them so the
seeder can reach them, and delete exactly the ones it made, when the case or
session that made them ends.

**Owner rule (2026-12-02):** the whole feature is held back behind the Settings
unlock, like Crystal Reports. On a machine that hasn't unlocked it, every tool,
screen, setting and guide text for it is hidden, and nothing an assistant or a
person can read names it.

## The seeder (facts from the PR)

- Address: `https://<site host>/hr/pmsv10/seeder` (inside PMS, under its path base).
  Switched on per site; where it's off, every route is 404. On the Dev host
  (hrmmainphdev01) on 2026-12-02 it was 404: not switched on yet.
- Every call needs the signed-in EHRM session cookies. A signed-out call is
  redirected to the sign-in page (302).
- Every route but `health` needs `X-Seeder-Key`. Wrong or missing: 401 problem
  with title `Missing or wrong X-Seeder-Key.`
- Only GET and POST. Errors are problem+json with the reason in `detail`.
- `GET /seeder/health` → `{"status":"ok","version":"…","namePrefix":"QA-AUTO "}`.
- `GET /seeder/cycles?namePrefix=<p>` → `{namePrefix, cycles:[{id, name, status}]}`.
  `p` must start with the configured prefix, or 403.
- `POST /seeder/cycles/{id}/delete?dryRun=<bool>` → `{cycleId, name, status, dryRun,
  totalRows, deleted:[{table, rows}], detached:[{table, column, rows}]}`.
  403 name outside the prefix (or no database claim); 404 no such cycle;
  409 another cycle's row depends on it through a NOT NULL link, or the database
  refused a statement. Nothing changes on 403/404/409.

## Goals

1. A case that makes cycles names them `<prefix>TCM <tag>`, where `<tag>` is unique
   to that one case run. When the case ends, however it ends, TCM deletes every
   cycle carrying that tag.
2. An assistant exploring or writing scripts gets a tag for its session, names the
   cycles it makes with it, and TCM deletes them when the session ends. It can also
   list and delete them itself before then.
3. TCM only ever deletes cycles whose name ends in a tag TCM issued. Other people's
   `QA-AUTO` cycles (the Playwright suite's) are never touched, even though the
   seeder would allow it.
4. Anything TCM couldn't delete is recorded and shown, with a way to retry.
5. The key is a secret: kept by Rust, in Credential Manager, never in the webview,
   a log, an error or a tool answer.

## Non-goals

- The shared E2E Seeder (`/hr/e2eseeder`), its catalog, runs and seeds. Deferred.
- WCA's seeder (`/hr/wcav10/seeder`). Out of scope.
- Making data through the seeder: PMS's only offers clean-up.
- Any change to scripts that don't opt in: they run exactly as today.
- A help guide page. The feature is held back, so the guide never names it.

## Anti-goals

- A cycle is deleted that TCM didn't make.
- The key or cookies show up anywhere outside the request.
- A locked machine can see or reach any part of it.
- A case's verdict changes because clean-up failed (clean-up is housekeeping;
  the leftover is recorded instead).

## Approaches considered

1. **Clean up by run tag, automatically, when the case or session ends (chosen).**
   Exact: TCM knows the tags it issued. Works for every outcome, cancel included.
2. **Delete every cycle with the prefix after a run.** Simple, but it deletes other
   testers' and the Playwright suite's cycles mid-run. Rejected.
3. **Only on request (assistant or person presses Delete).** Safe, but cycles
   still pile up whenever nobody remembers. Kept as an addition to 1, not instead.

Transport (same as the earlier design): Rust sends the request with `reqwest`,
using cookies for the site host read from the Auto Test browser through CDP
`Network.getCookies`. The key never enters a page.

## Design

### 1. Held back behind the unlock

- `modules.rs`: the single `HIDDEN_UNTIL_UNLOCKED` becomes a list,
  `HELD_BACK: [Module::CrystalReports, Module::Seeder]`, with
  `held_back(m) -> bool`. `effective`, `refuse_if_locked`, `off_sentence_for`
  and `simple_mode` use it, so locked behaviour for Crystal Reports is unchanged
  and Seeder gets the same.
- New `Module::Seeder`, key `seeder`, name "Seeder", parent `Module::AutoRun`.
  Off until switched on. Not switched on by `initial()` for any existing install;
  a development build gets it like every module.
- The webview's `UNLOCK_ONLY_MODULE` becomes a list too. Locked: the Modules page
  doesn't show it, the environment's Seeder card and the Leftovers panel don't
  render, nothing in navigation names it.
- AI tools: not in `tools/list`; a call answers the existing "not available"
  sentence. Guide topic `seeder` refused the same way. The quick rules line about
  it is only added to the guide text when it's on.
- A script that opted in (section 5), run on a machine where the module isn't on,
  is Blocked with: "This case needs a module that is not available on this
  machine." (locked) or the module's off sentence (unlocked, switched off). It
  can't be saved either way.
- The docs guard's hidden-term list gains `seeder`, so the help site can never
  name it. The changelog doesn't mention it (my call: a held-back feature has no
  end-user line; the beta's notes describe the other changes only).
- Commits and committed docs never name the unlock itself.

### 2. Environment settings

A **Seeder** card on the environment page (only when the module is on):
- **PMS seeder address:** blank means `https://<site host>/hr/pmsv10/seeder`, from
  `start_url`. Otherwise a full `https://` address, or `http://127.0.0.1:<port>` /
  `http://localhost:<port>` for a local run.
- **Key:** password field → `SecretStore`, target `env-seeder-key:pms:{id}`
  (**my call:** the `pms` part leaves room for the shared seeder's own key later).
  The webview only learns `has_key`. Set, replace and remove like the default
  password.
- **Test connection:** calls `health` through a browser signed in to this
  environment. Shows Up (with the prefix and version), "Not switched on for this
  site" (404), or the mapped sentence. No browser signed in: disabled with "Sign in
  to this environment in Auto Test first."

Stored as `Environment.seeder: SeederSettings { pms_address: String }`,
`#[serde(default)]`. `env_copy` copies the address, never the key.
Works only on an environment marked a test environment; elsewhere every call
answers one sentence and sends nothing.

### 3. Transport and sentences (`src-tauri/src/seeder/`)

- `client.rs`: `health`, `list_cycles(prefix)`, `delete_cycle(id, dry_run)`.
  Cookies for the site host from the signed-in Auto Test browser, as the `Cookie`
  header; plus `X-Seeder-Key`. No redirects followed; 60 s per request.
  The literal `.delete(` never appears in the module, comments included
  (`tests/suite/ado.rs` scans for it). `delete_cycle(` is fine; `.delete(` and
  `Method::DELETE` are not. The seeder's delete is its own POST route.
- Sentences:
  - 302, or 401 without the key title → "The site's session is not signed in or has
    expired. Sign in again, then retry."
  - 401 with the key title → "The PMS seeder refused the key. Set it again on the
    environment's Seeder card."
  - 404 on `health` → "The PMS seeder is not switched on for this site."
  - 404 on delete → the cycle is already gone: counted as deleted, not an error.
  - 403 / 409 → the problem's `detail` (the seeder's own text; no URL in it).
  - transport errors → the existing `network_error` sentences; raw error to applog.
- `applog` records the verb, cycle id, status and row count. Never the key, the
  cookies or the address.

### 4. Tags and clean-up

- **A tag** is 6 characters, a-z and 0-9, random. TCM issues one per case run, and
  one per discovery slot or explore session when the assistant asks for it
  (section 6). Every issued tag is recorded in the trace with its owner.
- **The name rule:** a cycle is TCM's when its name starts with the site's prefix
  (from `health`) and ends with `" " + tag` for a tag TCM issued on this environment.
  Names are compared exactly (ordinal, case-sensitive), as the seeder does.
- **Clean-up of a tag:** `health` (prefix) → `list_cycles(prefix + "TCM ")` → keep
  the names ending `" " + tag` → delete them in descending id order (copies are
  made after their source, so they go first) → any 409 gets one more pass after the
  others → 404 counts as gone. What's still standing is recorded as a leftover
  with the reason.
- **When:** at the end of the case run, and at the end of a discovery slot or
  explore session (`end_autorun_discovery`, explore end, browser reset or close),
  always **before** the browser is closed or kept for the next case, while its
  cookies still work. A kept browser between cases doesn't carry tags: each case
  run has its own.
- **Never blocks the verdict.** A failed clean-up adds one journal line
  ("Could not delete cycle <name>: <reason>"), records the leftover, and the case
  keeps its result.
- **Crash or TCM closed first:** tags still open on the next start are listed as
  "not cleaned up" in the Leftovers panel; nothing is deleted without the panel's
  button or an assistant call.

### 5. Scripts that opt in

`CaseScript` gains:

```
#[serde(default, skip_serializing_if = "Vec::is_empty")]
pub cleanup: Vec<CleanupKind>,   // CleanupKind::PmsCycles, wire "pms_cycles"
```

- A script with `cleanup: ["pms_cycles"]` can use two placeholders in step values:
  `{{run.tag}}` and `{{seeder.cycle_prefix}}`. A cycle name is written
  `{{seeder.cycle_prefix}}TCM {{run.tag}}` (plus anything between, as long as it
  ends in ` {{run.tag}}`). They're filled into the run's COPY of the script, by the
  same substitution the `{{setup.*}}` / `{{fixture.*}}` placeholders use. The saved
  script never changes.
- **When the case runs:** after sign-in and before the module step, TCM issues the
  tag and calls `health`. If that fails (module off, not a test environment, no key,
  seeder off for the site, session, network), the case is **Blocked** with one
  sentence naming the reason, before any step can make a cycle. Then the steps run;
  then clean-up runs as section 4, however the case ended (Passed, Failed, Blocked
  later, or cancelled).
- **Save gate** (every save path, the same gate fixtures go through): the module is
  on; the placeholders appear only in a script that opted in; a script that opted
  in uses `{{run.tag}}` at least once.
- A script without `cleanup` serialises exactly as today, no new key on disk, and
  runs with no seeder call.
- Replay to a step and the healer use the same path. A stop-at-step replay that
  leaves its browser open cleans up when that browser is reset or closed.
- The editor shows a read-only "Cleans up performance cycles" note above the steps
  when a script opted in (**my call:** no editing control this round; the assistant
  sets it, and a person can remove it).
- AI tools: `save_autorun_script` takes `cleanup`; `get_autorun_script` returns it.
  Components don't take it.

### 6. AI tools (Seeder module, held back)

| Tool | What it does |
|---|---|
| `get_cycle_cleanup` | Seeder status for the active environment (up / the sentence), the prefix, and a tag for this session (issued on first call, kept until the session ends). Answers the exact name pattern to use. |
| `list_cleanup_cycles` | Live cycles with the prefix + `TCM `, each marked whether its tag is this session's, another open TCM owner's, or closed. |
| `delete_cleanup_cycle` | `{cycle_id, dry_run?}`. Only cycles whose name ends in a TCM-issued tag on this environment; anything else is refused. Answers the seeder's report (rows per table). |

Guide topic `seeder`: when to opt a script in (it makes performance cycles), the
name pattern, that clean-up is automatic, that it never applies to other modules'
data, and to use `dry_run` before deleting by hand. Tools are refused as tried
actions inside discovery scripts. **My call:** `roles/writer.md` isn't touched (at
its cap); the guidance lives in the topic plus one quick-rules line shown only when
the module is on.

### 7. Trace and Leftovers panel

- `seeder-trace.json` per environment, in the identity-aware data folder: issued
  tags (tag, owner kind and id, case id, issued, closed), deletions (cycle id, name,
  total rows, when, by case run / session / person), leftovers (cycle id, name,
  reason, when). Capped at 2,000 entries, oldest closed ones dropped first.
- **Leftovers panel** on the Seeder card: leftovers and tags never cleaned up first,
  then recent deletions. **Find leftovers** lists live cycles whose names end in a
  tag from this machine's trace that isn't open any more (**my call:** never
  another machine's tags). Each has **Delete**,
  which runs a dry run first and shows the row count in a confirm that says the
  delete is permanent.
- The run journal gets one line per deleted cycle ("Deleted cycle <name>
  (<rows> rows)").

### 8. Rules this keeps

- No HTTP DELETE anywhere; no `.delete(` substring outside `ado/deletion.rs`.
- No `cookie`, `token` or key field in anything that reaches `bindings.ts`.
- No URL in a user-facing sentence.
- New Rust tests in `src-tauri/tests/suite/seeder*.rs`, `mod` lines in `suite/main.rs`.
- `bindings.ts` regenerated, never hand-edited.

## Left to the builder

- How the signed-in browser's cookies are picked (reuse the case's own browser or
  the slot's; never open one to clean up).
- Card and panel layout, with the app's existing components and tokens.

## Hand checks owed (live)

Need DevOps to switch the plugin on in Dev and share the key:
- Test connection shows Up and the prefix.
- A case that makes a cycle named with the pattern leaves no cycle behind, for
  Passed, Failed and cancelled.
- A Playwright-suite `QA-AUTO` cycle is never listed as TCM's or deleted.
- On a locked machine, nothing about it is visible anywhere.
