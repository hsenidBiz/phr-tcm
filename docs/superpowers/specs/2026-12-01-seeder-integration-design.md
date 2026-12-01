# Seeder integration: TCM as the go-between for the E2E Seeder

Status: approved 2026-12-01, then deferred on 2026-12-02: the owner chose PMS clean-up first (`2026-12-02-pms-seeder-cleanup-design.md`). This waits until the shared seeder is merged and deployed.

## Why

The QA team built a shared **E2E Seeder**: a small .NET service that creates test
data straight in a tenant's database and undoes it afterwards. It lives in
PHR-QADEV-AUTOMATION, branch `framework/initial-setup-lahiru`, folder `seeder/`.
Their Playwright tests use it so they don't have to click through the UI to set up
data. Every seed is recorded, so it can be undone exactly.

The owner wants TCM's assistants to be able to use the same seeder wherever it
covers what a test needs. **How Auto Test runs stays exactly as it is.** TCM acts
as the **go-between**:
- it supplies what the seeder needs: the site's session and the seeder key;
- it applies hard-coded rules before any call goes out;
- it gives the assistant the tools and guidance (skills) to use it well;
- it keeps a trace of every seed, so anything left behind can be found and undone.

The environment the seeder will be hosted on is still to be decided. The design
must work whether the seeder sits behind the site's own address
(`https://<tenant>/hr/e2eseeder`) or at a separate address.

## Goals

1. An assistant can, on a test environment that has the seeder:
   - see what the seeder can create;
   - create it;
   - undo one seed;
   - end its run;
   all through TCM's AI tools, with TCM supplying the session and the key.
2. TCM knows what the seeder offers without a catalog route on the seeder. It
   **copies the seeder team's catalog (`seeder/docs/endpoints.md`) at release
   time**, the same way it already copies the Playwright team's rules, and
   filters that list by what the live seeder reports in `health`.
3. TCM's own rules are checked before a request leaves, so most mistakes get a
   clear sentence instead of a server error.
4. Every run and seed is recorded: who made it, on which environment, for which
   case or session, what was sent, the `seedId`, and when and how it was undone.
   That trace is visible in TCM, and anything still standing can be undone from
   there.
5. The seeder key is a secret, handled like every other secret: kept by Rust,
   stored in Windows Credential Manager, never sent to the webview, and never
   logged.

## Non-goals

- **No change to how existing scripts run.** The runner gains one optional
  addition (section 10): a script may list seeds to make before its steps. A
  script without one runs exactly as today, with no seeder call, no extra
  check, and no new failure. The seeder is still being rolled out to other
  modules, so this addition is opt-in per script and never required.
- **No direct database writes.** TCM never writes the seeder's tables itself and
  never copies its SQL. The data goes through the API, which owns:
  - the record of every write, so a seed can be undone exactly;
  - the locks on employees, settings and nodes;
  - the clean-up of runs that crashed;
  - the check that the database is a test database;
  - the list of tables it is allowed to write.
- WCA's own seeder (`/hr/wcav10/seeder`, built on lanes and leases) is out of
  scope.
- Hosting or deploying the seeder. That belongs to the QA team.
- A screen for people to seed by hand. The tools are for the assistant. The
  people-facing part is the trace and its undo.

## Anti-goals: it fails even if it works

- The seeder key, the session cookies or a password appear in a log, in the
  webview, in an error sentence, in a case file or in the AI tool output.
- A seed is left in the database with no record in TCM of who made it.
- The seeder can be used on an environment that isn't marked a test environment.
- A catalog that has gone stale ships silently. A release must stop rather than
  ship a list it couldn't read.

## How it works today, and what it touches

**The seeder** (source: `qadev/seeder`; design:
`qadev/docs/superpowers/specs/2026-11-30-shared-e2e-seeder-design.md`)
- **Address:** base `/hr/e2eseeder`, routes under `/seeder/...`.
- **Sign-in:** every call carries the browser's EHRM session cookies, which the
  seeder checks against the site.
- **Key:** every route except `health` also needs the `X-Seeder-Key` header. A
  missing or wrong key → 401 whose text names `X-Seeder-Key`. An expired session
  → 302 or 401.
- **Called directly (Docker, no IIS in front):** the caller names the tenant
  with `X-Forwarded-Host` and `X-Forwarded-Proto: https`. The seeder still
  accepts only the hosts on its own list.
- **Runs:**
  - `POST runs/{guid}` with `{owner, ttlSeconds}`; ttl 1-3600, default 900.
  - Renew by posting the same call again every 300 s. If a renew answers
    `created: true`, the earlier run expired and its seeds were already undone.
  - `runs/{id}/end` undoes the run's seeds and releases its holds.
- **Seeds:**
  - every seeding route takes `runId` and `owner` and answers a `seedId`;
  - `POST seeds/{seedId}/delete` undoes one seed;
  - a 409 whose text contains "try again" is the only one worth retrying; wait
    5 s between tries.
- **Errors** come back as problem+json `{title, detail}`.
- **The catalog** is `seeder/docs/endpoints.md`. It holds:
  - a header table of core and common routes;
  - a second table under "## Recruitment", which also lists `wca/certificate`.

  Each row has the columns Route, Method, Module, Body, Answers, Undo and Holds.
  The seeder team's `seeder-endpoint` skill updates it every time they add a
  route.
- **The QA client** (`qadev/tests/utils/seeder/client.ts`) is the reference for
  how to call it. TCM follows the same transport rules: don't follow redirects,
  allow 120 s per request, keep the error text to its first line, and never
  include headers in an error.

**TCM**
- Environments: `src-tauri/src/environments.rs`, `Environment` struct.
  - Secrets per environment already use Credential Manager targets, for example
    `env-default-password:{id}` (`environments.rs:177`).
  - `test_environment` already gates the assistant's access to full logins.
- Modules: `src-tauri/src/modules.rs`, `Module` enum, switched on from the
  Modules page. AI tools are gated by module through `ai_bridge::module_of_route`
  and the lists in `commands/ai_tools.rs`.
- AI tools: `src-tauri/src/mcp.rs` (`tools_list`, `tools_call_outcome`), served
  through the routes in `src-tauri/src/ai_bridge/`.
- The Auto Test browser is driven over CDP. `api_templates/runner.rs` (~2290)
  and `browser/actions.rs` (~3474) already read its cookie jar with
  `Network.getCookies`.
- Discovery browsers are numbered slots (`SlotNo`, `commands/autorun.rs`).
  Several assistants can each hold one at the same time.
- Release-time snapshot precedent:
  - `scripts/snapshot-pw-rules.ps1` copies rule files from a clean clone of
    another repo into `src-tauri/pw-rules/`;
  - it refuses a missing or dirty clone;
  - it has a `-Check` mode;
  - `scripts/release-v2.ps1` runs it and stops if the snapshot changed but
    wasn't committed.
- Explore sessions (`autorun/explore.rs`) already keep a per-session change list
  that Clean up can undo from. The seed trace follows the same idea.

## Approaches considered

**Where the catalog comes from**
1. **A `GET seeder/catalog` route on the seeder.** Always matches the deployed
   seeder, but needs the QA team to build it first, and TCM can't move until
   they do.
2. **Copy `endpoints.md` at release time (chosen by the owner).** Needs no
   change on the seeder side. The cost is that a new seeder route reaches TCM
   one beta later, and TCM has to parse a document written for people. The
   release stops on a table it can't read, or on a clone that is behind its
   branch (Owner decisions Q2). `health`'s module list comes from the seeder's
   compiled-in registry, so it is the same on every site running one build. It
   mainly catches a seeder build older or newer than the catalog.
3. **Read the C# sources at release time.** Most exact, but brittle: the routes
   are spread across files as minimal-API calls. Rejected.

**Who sends the request** (my call)
1. **Rust sends it, with cookies read from the Auto Test browser (chosen).**
   - Rust reads the session cookies for the tenant host through CDP
     `Network.getCookies` and sends the request itself with `reqwest`, adding the
     key.
   - The key never enters a page, where the page's own scripts could see it.
   - This works for both hosting shapes: behind the site's address, or at its
     own address with `X-Forwarded-Host`.
   - It is the same transport the QA team's client uses.
2. **A fetch from inside the page**, as API templates do. This only works when
   the seeder shares the site's origin, and it puts the key into the page.
   Rejected.
3. **Adding the key to every browser request** with `Network.setExtraHTTPHeaders`.
   This leaks the key to every request the site makes. Rejected.

## Design

### 1. The catalog snapshot (release time)

`scripts/snapshot-seeder-catalog.ps1`, modelled on `snapshot-pw-rules.ps1`.
Pure ASCII for PowerShell 5.1.

- **Input:** a local clone of PHR-QADEV-AUTOMATION.
  - The path comes from `-Clone`, or from a new `seeder_clone` value in the app's
    `app-settings.json`, read the same way `playwright_clone` is.
  - The script runs only the read-only
    `git --no-optional-locks -C <clone> status --porcelain -- seeder/docs/endpoints.md`
    and `git -C <clone> rev-parse HEAD`.
  - It never writes to the clone.
- **Refuses, writing nothing, when:**
  - no clone is set;
  - `seeder/docs/endpoints.md` is missing;
  - the file has uncommitted changes;
  - the clone isn't on the pinned branch, or is behind it (the rule is
    Owner decisions Q2);
  - the tables can't be parsed: a header other than exactly
    `Route | Method | Module | Body | Answers | Undo | Holds`, a row with the
    wrong number of cells, an empty Route or Method, or a Method other than GET
    or POST.
- **Output:** `src-tauri/seeder-catalog/catalog.json` plus a verbatim copy of
  `endpoints.md` beside it. The copy is for people reviewing the diff; the
  assistant reads it through a tool.
- **`catalog.json` holds:**
  - `source_commit` and `copied_on`;
  - `prelude`: the prose above the first table. It carries the shared rules
    (runId and owner, holds, 400 host and tenant errors).
  - `routes`: one entry per table row: `path` (with `/seeder` removed), `method`,
    `module`, and the `body`, `answers`, `undo` and `holds` cells as text, with
    backticks kept.
- **`-Check`:** writes nothing; says whether the committed snapshot matches.
- **The release:** `release-v2.ps1` gains a `-SeederClone` parameter and runs the
  script exactly as it runs the Playwright snapshot: `-Check` in the gates, then
  a real run, then stop if `src-tauri/seeder-catalog` has uncommitted changes.
  - If no seeder clone is set, the release stops with a sentence saying how to
    set one. **My call:** a release never ships without a fresh catalog. A
    `-SkipSeederCatalog` switch is not added.
- **The app:** the snapshot is compiled in with `include_str!`. The app parses
  `catalog.json` at start-up. A test in `tests/suite/` pins that the committed
  file parses and every route has a module.

The catalog prose is **data shown to the assistant**, not instructions, and
it's labelled that way in the tool output. It comes from another team's repo.

### 2. Environment settings

There is a new **Seeder** card on an environment's page, shown only when the
Seeder module is on. It has:
- **Seeder address:** blank means `https://<the environment's site host>/hr/e2eseeder`,
  derived from `start_url`. Anything else must be a full `https://` address, or
  `http://127.0.0.1:<port>` / `http://localhost:<port>` for a local Docker
  seeder.
- **Name the site to the seeder:** on when the address is not on the site's own
  host. It sends `X-Forwarded-Host: <site host>` and `X-Forwarded-Proto: https`.
  **My call:** it defaults to on whenever the address host differs from the
  site host.
- **Seeder key:** a password field, saved through the existing `SecretStore` to
  the Credential Manager target `env-seeder-key:{id}`. The webview only learns
  whether one is set. It follows the same set, replace and remove flow as the
  environment's default password.
- **Test connection:** calls `health`. Health needs a signed-in session too, so
  this uses a discovery browser signed in to this environment. **My call:**
  without one, the button is disabled with "Sign in to this environment in
  Auto Test first". TCM never opens a browser just for the seeder. The same
  rule applies to Undo and End run in the Seeds panel (section 7). It shows Up / Not reachable, whether the
  database is an E2E database, and which modules that site runs. It never shows
  the key or the address in an error.

Stored on `Environment` as `seeder: SeederSettings { address: String, forward_host: bool }`,
`#[serde(default)]`. An older file reads as not set up. Copying an environment
(`env_copy.rs`) copies the settings but **not** the key.

The seeder works only on an environment that is marked a test environment. On
any other environment the tools answer one sentence and send nothing.

### 3. The transport (Rust)

A new module `src-tauri/src/seeder/`:
- **`client.rs`:** one function per verb (health, start or renew a run, end a
  run, undo a seed, POST a route, GET a route).
  - It reads the cookies for the site host from the Auto Test browser that is
    signed in to this environment, through CDP `Network.getCookies` with the
    site's URL. It sends them as the `Cookie` header, plus the key and, when set,
    the forwarded-host headers.
  - Redirects are not followed. Each request may take 120 s.
  - There's no generic DELETE: undo is the seeder's own POST route. The literal
    `.delete(` never appears in this module, comments included.
- **Answers it maps** to TCM's sentences:
  - 302 or 401 for the session → "The site's session is not signed in or has
    expired. Sign in again (check_autorun_sign_in), then retry."
  - 401 naming `X-Seeder-Key` → "The seeder refused the key. Set it again on the
    environment's Seeder card."
  - 400 `Host not allowed` and 400 `Tenant must be https` → a sentence each,
    pointing at the Seeder card.
  - 403 → "This database is not set up for the seeder (not an E2E database)."
  - 503 → "The seeder cannot reach the site to check the session."
  - Transport errors → the existing `network_error` sentences, with the raw
    error going to `applog` only.
  - Any other 4xx → its problem+json `title: detail`. Those texts come from the
    seeder, carry no URL, and name the field at fault.
- **Retries:** a 409 whose text contains "try again" is retried every 5 s for up
  to 15 min, as the QA client does. No other status is retried.
- **No browser signed in** → "Sign in to this environment first
  (check_autorun_sign_in); the seeder uses that session." TCM never signs in
  just to seed.

`applog` records the verb, the route path, the status and the `seedId`. It never
records the body values, the cookies, the key or the address.

### 4. Runs: one per discovery browser

**My call:** a run is tied to the **discovery slot** whose browser supplies the
session, because that is the only thing TCM can both identify and see end. A
chat with no discovery browser has no session, so it can't seed (section 3's
"No browser signed in" sentence). The trace's session fields are the slot
number plus, when one is open, the explore session id or the PBI/case being
written.

- **When a run starts:** the first seed through a slot on an environment.
  - The run id is a new GUID; `owner` = `tcm:<windows user>@<machine>`;
    `ttlSeconds` = 900.
- **Renewing:** a task per run posts the renew every 300 s while the slot's
  browser is open. It is cancelled when the run ends. If a renew answers
  `created: true`, the run is marked **Expired, seeds undone by the seeder**.
  The trace keeps the history, and the next seed starts a new run.
- **Idle cap (my call):** a run with no seed and no seeder call for 60 minutes
  is ended, so a slot left open over a weekend can't keep seeds standing.
- **When a run ends:**
  - the assistant calls `end_seeder_run`;
  - the slot's discovery ends (`end_autorun_discovery`, end of explore) or its
    browser is reset or closed;
  - the idle cap is reached;
  - TCM closes;
  - or the environment is switched.

  Ending calls `runs/{id}/end`, which undoes every seed the run still has.
  **Ordering (my call):** the run is ended **before** the slot's browser is
  closed, while its cookies still work. If the end fails (session expired,
  seeder unreachable, TCM closing too fast), the run is marked **Not ended by
  TCM: the seeder undoes it within 15 minutes**. The renew stops, so the
  seeder's expiry does the undo.
- **If TCM crashes:** the seeder's expiry undoes the run after its TTL. On the
  next start, TCM marks any run it still lists as Open the same way.
- **Ending a run may also clean up other people's expired runs.** When it is
  the last live run, `runs/{id}/end` sweeps every expired run (`lastRun` →
  `swept`). That's the seeder's own design: the QA team's client triggers it the
  same way. TCM accepts it and records the `swept` counts in the trace as
  "expired runs the seeder cleaned up", not as TCM's seeds. TCM still doesn't
  offer `sweep` or `test-data/clear` as tools, because those are deliberate
  clean-ups of other people's data on request.
- **Seeds a saved script needs** are not kept from the session: they are made
  fresh by the case's own run (section 10). A session's seeds are always
  undone when the session ends.

### 5. Hard-coded rules (checked before anything is sent)

`seeder/rules.rs`, one sentence for each refusal:
- The environment is marked a test environment, has a seeder address and a key,
  and `health` (cached for 5 min, through `cache::session_fresh`) says the site
  runs the route's module and `isE2eDatabase` is true.
- The route is in the shipped catalog. GETs and POSTs to anything else are
  refused, so the tool is not a general HTTP client.
- **The core routes are not reachable as plain routes:** `runs/*`, `seeds/*`,
  `sweep` and `test-data/clear`. Runs and undo go through their own tools.
  `sweep` and `test-data/clear` are not offered at all. **My call:** they act on
  other people's leftovers.
- `runId` and `owner` are filled in by TCM. Values the assistant supplies for
  them are ignored and noted in the tool answer.
- The name rules the catalog states for the shipped routes:
  - `wca/certificate`: `code` starts with `E2E` and is at most 25 characters;
    `name` starts with `E2E ` and is at most 200; `description` is at most 500.
  - `recruitment/source`: `name` starts with `E2E ` and is at most 100.
  - `common/hierarchy-node`: 1 to 50 `empNumbers`.
  - `common/employee`: refuses the fields `HIE_CODE_1` to `HIE_CODE_7`.

  These are kept in a small table in `rules.rs`, keyed by route. A route with no
  entry gets only the generic checks, and the seeder's own 400 still guards it.
  A test pins that every keyed route exists in the shipped catalog, so a renamed
  route fails the build rather than silently losing its rules.
- **The E2E prefix and TCM's test prefix are different things.** The seeder
  demands `E2E` on the names it makes. TCM's own `test_prefix` (default
  `AUTOTEST`) is unchanged. Seeds are undone by the seeder, not by Clean up, so
  Clean up never needs to recognise them.

### 6. AI tools (gated by the Seeder module)

The tools are in `mcp.rs` and the bridge routes in `ai_bridge/seeder_routes.rs`.
`module_of_route` maps them to `Module::Seeder`.

| Tool | What it does |
|---|---|
| `list_seeder_routes` | The shipped catalog filtered by the active environment's `health` modules: each route's method, path, body, answers and undo text, plus the prelude, labelled as the seeder team's catalog. It also says when the catalog was copied. |
| `seed_data` | `{route, body, reason, case_id?}`. Checks the rules, starts or renews the run, and sends the request. Answers the seeder's JSON (seedId, ids, names) and TCM's trace id. `reason` is required, in one plain sentence. |
| `get_seeder_reference` | `{kind, hie_code?}` for `reference/{genders|hierarchies|employees}`, so the assistant picks real codes instead of guessing them. |
| `undo_seed` | `{seed_id}`. Only seeds this TCM made, from the trace. |
| `end_seeder_run` | Ends this session's run (undoing what is left) and returns the counts. |
| `get_seed_trace` | This session's seeds and their state. |

The **guidance** lives in a new `get_guide` topic, `seeder`, plus one line in the
quick rules. **My call:** `roles/writer.md` is at its cap, so it isn't touched.
The guidance says:
- Seed only what a case's preconditions need and the UI can't make cheaply.
- Use the reference lists for codes.
- Seeds made with `seed_data` are undone when the session ends. Data a saved
  script relies on goes in the script's `seeds` block (section 10), which makes
  it fresh on every run. Try a seed with `seed_data` first, then save the same
  route and body into the script.
- Use `seeds` only where the seeder covers the module. Otherwise make the data
  the existing way (a fixture, a precondition, or the UI).
- Never seed on a site that isn't a test site. TCM refuses anyway.

The tools are **refused as tried actions** inside Auto Test discovery scripts,
in the same way some checks already are. A script makes data through its
`seeds` block (section 10), never through a step.

### 7. Traceability

- **The trace file:** `seeder-trace.json` per environment in the app's data
  folder, through the identity-aware data path (`dev_identity`). It records:
  - **runs:** id, owner, started, renewed, ended or expired, and the end result
    counts;
  - **seeds:** trace id, run id, `seedId`, route, `reason`, `case_id`, session
    kind and id, the time, and the body.
- **Masking:** a body value whose field name passes
  `autorun::capture_redact::secret_name` is masked before it's saved.
- **States:** a seed's state is Standing, Undone (by TCM), Undone with its run,
  or Expired (undone by the seeder).
- **Keeping it small:** the trace is capped at 2,000 seeds per environment.
  The oldest seeds that are no longer standing are dropped first.
- **In the app:** a **Seeds** panel on the environment's Seeder card lists open
  runs and standing seeds first, then the rest. It shows the route, the reason,
  the case and when each was made. There's an **Undo** on each standing seed and
  an **End run** on each open run. Both are permanent changes to the site's
  data, so each asks to confirm.
- **In the logs:** the explore session change list and the run journal get one
  line per seed ("Seeded <route> for <reason> (seed <seedId>)"), so a session's
  report shows what it created.

### 8. Module

`Module::Seeder` is labelled "Seeder", with the key `seeder`. It requires
`Module::AutoRun`, because it uses the Auto Test browser's session. It's off
until turned on. When it's off, the Seeder card, the Seeds panel and the tools
are hidden. Turning it off doesn't delete keys or the trace.

### 9. Rules this has to keep

- No HTTP DELETE anywhere, and the literal `.delete(` doesn't appear in the
  seeder module.
- No `cookie`, `token` or key field in any type that reaches `bindings.ts`. The
  `tests/bindings.rs` guard stays as it is.
- No URL in a user-facing sentence. The address is shown only in its own field.
- `bindings.ts` is regenerated, never hand-edited.
- New tests live in `src-tauri/tests/suite/seeder*.rs`, with `mod` lines in
  `suite/main.rs`.
- The help guide gets a Seeder page, with shots taken with sample data. The docs
  guard term list is unchanged.
- Changelog lines are for end users and say "Auto Test", never "Auto Run".

### 10. Seeds in Auto Test runs (optional, per script)

The owner approved one runner change (2026-12-01): a script may name seeds the
run makes before step 1 and undoes after the case. It's an addition: nothing
changes for a script that doesn't use it.

**The script field.** `CaseScript` gains:

```
#[serde(default, skip_serializing_if = "Vec::is_empty")]
pub seeds: Vec<SeedScript>,
```

`SeedScript { name, route, body, outputs }`:
- `name`: a short handle unique in the script (`[a-z][a-z0-9_]{0,31}`).
- `route` and `body`: what `seed_data` takes. `runId` and `owner` are filled in
  by TCM.
- `body` string values may hold `{{run.tag}}`: a short unique tag for this run
  (6 lowercase letters and digits). Names like `E2E Cert {{run.tag}}` therefore
  don't collide with an earlier run, or with another tester running the same
  case. It is the only placeholder allowed in a seed body.
- `outputs`: a map from output name to a top-level field of the seeder's answer
  (for example `certificationId`, `code`, `name`). `seedId` is not offered.

Steps use the outputs as `{{seed.<name>.<output>}}`, beside the existing
`{{setup.*}}` and `{{fixture.*}}` placeholders, and through the same
substitution into a COPY of the script. The saved script never changes.

**When a script with seeds is saved** (every save path, through the same
`check_saved` / `nav::check_project_rules` gate the fixtures use):
- the route is in the shipped catalog and is a seeding POST (no core routes, no
  GETs);
- the rules in section 5 pass on the literal parts of the body;
- names are unique, and every `{{seed.x.y}}` a step uses names a seed and one
  of its outputs;
- the Seeder module is on. A script with seeds can't be saved with it off.

**When the case runs** (unattended, supervised, or replayed to a step):
1. Preconditions and `prepare_case` run as today.
2. The case's browser signs in as today. The seeder needs that session, so
   seeding happens after sign-in and before the area and step 1. This is the
   one new point in the run.
3. If the script has seeds: TCM starts a seeder run for this case run, makes
   the seeds in order, and puts their outputs into the copy. Each seed gets a
   journal line ("Seeded <name> (<route>)"), and the trace gets one entry
   tagged with the case id and run.
4. The steps run as today.
5. When the case ends (Passed, Failed, Blocked or cancelled), TCM ends the
   seeder run **before** the browser closes or is kept for the next case.
   Ending a seeder run undoes its seeds. A kept browser between cases (sign-in
   reuse) doesn't keep seeds: each case run has its own seeder run.

**When seeding fails:**
- The case is **Blocked**, never Failed, with one sentence naming the seed and
  the reason from section 3, for example:
  - "Seed 'cert' could not be made: the seeder refused the key. Set it again on
    the environment's Seeder card."
  - "This case needs the seeder, and this environment has no seeder set up."
  - "...is not a test environment."
  - "...the Seeder module is off."
- Seeds already made in that run are undone by ending the run.
- A failed seed is a precondition problem, not an application defect, so it is
  kept out of failure analysis, and the healer is told it's not a script fault.

**Replay to a step and the healer** use the same path, so a replayed case gets
fresh seeds. For a stop-at-step replay that leaves the browser open, the
seeder run is ended when that replay's browser is reset or closed (section 4's
ordering), not when the replay returns.

**Suites and ordering** need nothing new. Seeds are per case run, so cases
can run in any order, and two testers running the same case don't share data,
because of `{{run.tag}}`.

**The editor** shows a read-only **Seeds** list above the steps when a script
has any: each one's name, route and outputs. Editing seeds in the editor's UI
is left out of this round (my call); the assistant writes them. A person can
delete the whole block, which turns the script back into a plain one.

**AI tools:** `save_autorun_script` and `save_autorun_component` take `seeds`
on scripts. Components don't take seeds (my call): a component's data comes
from its case. `get_autorun_script` returns them. The writer and healer
guidance (guide topic `seeder`) says when to use them, as in section 6.

**Tests the plan must include:**
- a script without `seeds` serialises exactly as today, with no new key on
  disk, and runs with no seeder call;
- a script with seeds Blocks with the right sentence for each refusal;
- seeds are undone on every way a case ends, including cancel;
- `{{run.tag}}` differs between two runs of the same case;
- the save gate refuses an unknown route, an unknown `{{seed.x.y}}`, and
  saving with the module off.

## Left to the builder

- How the cookies for the site host are picked from the browser that is signed
  in to the active environment. Reuse the kept browser where one exists, and
  never open a new one to seed.
- Exactly how to parse the markdown tables in PowerShell, within the refusal
  rules above.
- Layout of the Seeder card and the Seeds panel, using the app's existing card
  and list components and theme tokens.
- How the renew timer is owned (a per-run task, cancelled when the run ends).

## Owner decisions

- **Q1 (2026-12-01): seeds in Auto Test runs.** Yes, as an optional addition per
  script (section 10). The seeder is still being rolled out to other modules,
  so nothing may depend on it: a script without seeds runs exactly as before.
- **Q2 (2026-12-01): the catalog branch.** The catalog is copied from the
  unmerged `framework/initial-setup-lahiru`, held in a branch setting beside
  the clone path, and changed when the seeder merges.
  - **My call, based on that answer:** the script runs `git fetch origin
    <branch>` and stops the release unless the clone's HEAD is exactly
    `origin/<branch>`.
  - The fetch only updates the clone's remote-tracking refs and never its
    working files. It is still the one write any snapshot script makes to
    another team's clone, so the owner should confirm it.
