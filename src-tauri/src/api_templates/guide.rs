//! What `get_guide` (topic api_templates) hands the assistant - design doc "API
//! templates" §4 (the format) and §7 (the tool). The format and the
//! authoring workflow are fixed text; the project's account KEYS and the
//! sign-in recipe's origin are added at the end, so the assistant never
//! guesses an account or a host.
//!
//! Only keys ever reach this module: `text` takes the keys, not the
//! accounts, so a username or a password has no way into the guide.

const BASE: &str = r##"# API templates

An API template writes test data through the application's OWN endpoints -
the same requests its pages send - from inside a browser that signed in the
way a person does. Use one when a test needs data set up (a cycle created,
a record moved to a state) and clicking through the screens would be slow.
Every browser the app drives shows a 1280 x 720 page at scale 1, the same as
Playwright's default, so a layout you see while writing a script is the layout
a run sees.

A template is saved ONLY by a proving run in which every step passed. There
is no tool that sends a free-form request, and none that removes a
template: removing one is the person's, on the API Templates tab. If the app is in Basic mode, ask the person to turn Basic mode off in Settings.

## The format

One JSON object:

    {
      "id": "pms-create-draft-cycle",
      "title": "Create a draft performance cycle",
      "module": "PMS / Performance Cycle",
      "effect": "create",
      "description": "Cycle setup + evaluation rules; leaves the cycle in Draft.",
      "sources": ["Pages/PerformanceCycle/Index.CycleSetup.cshtml.cs:95"],
      "antiforgery": { "page": "/hr/pmsv10/performancecycle?mode=create" },
      "params": [
        { "name": "cycleName", "type": "string", "required": true,
          "description": "Shown in the cycle list" },
        { "name": "ratingMethodId", "type": "number", "required": true,
          "lookup": "SELECT Id FROM ... WHERE Name = @ratingMethod" }
      ],
      "steps": [
        { "name": "Cycle setup", "method": "POST",
          "path": "/hr/pmsv10/performancecycle", "query": { "handler": "SaveProgress" },
          "form": { "CycleName": "{{cycleName}}" },
          "expect": { "status": 200, "json": { "success": true } },
          "capture": { "cycleId": "$.cycleId" } },
        { "name": "Evaluation rules", "method": "POST",
          "path": "/hr/pmsv10/performancecycle", "query": { "handler": "SaveEvalRulesProgress" },
          "form": { "CycleId": "{{cycleId}}", "RatingMethodId": "{{ratingMethodId}}" },
          "expect": { "status": 200, "json": { "success": true } } }
      ],
      "outputs": ["cycleId"]
    }

Rules - a draft that breaks any of them is refused before anything runs,
with every problem listed together:

- Unknown fields are refused, at every level.
- `id`: lowercase ASCII letters, digits, `-` and `_`; 1 to 100 characters.
  It is the file name.
- `effect`: `create`, `edit`, `delete` or `read` - what the template does to the
  application's data. You declare it; the tab shows it as a badge. A `read` template changes nothing; a fixture may use one, and nothing it finds counts as made by the tests.
- `sources`: where in the application's code each request comes from, as
  `file:line`.
- `params[].required`: true ONLY when the application refuses the request
  without the value. Check the code, do not guess: the handler's model
  (`[Required]`, `[BindRequired]`, `[MinLength]`, and the like), its
  `ModelState` checks, and the handler's own null or empty checks before
  it saves. The UI always sending a field does not make it required - the
  question is whether validation fails without it. When in doubt, prove
  the template leaving the value out: if the save still succeeds, the
  param is optional.
- An optional param (`required: false`) takes a `default`: exactly what
  the application's UI sends when the person leaves the field empty -
  usually `[]` for a list, `""` for text - of the param's type. A run that
  leaves the param out sends the default. An optional param with no
  default must be given on every run, and a required param has no
  default.
- `params[].type`: `string`, `number`, `boolean`, `date` (`YYYY-MM-DD`) or
  `list` (a JSON array). `lookup` records the query that finds a value; the
  app never runs it - it is there for the next person, or you, to repeat.
- `method`: `GET` or `POST` only. A handler that deletes is still a POST.
- `path`: relative, starting with a single `/` - never a host, never `//`,
  a backslash, a `..` segment, a `?` or a `#` (query parameters go in
  `query`). Every request goes to the origin of this
  project's sign-in recipe, named at the end of this guide. `query` values
  are URL-encoded by the app.
- Write every `path`, and `antiforgery.page`, in exactly the letter case
  the application's own UI requests it - read it from the UI's network
  calls or the app's routing, not from a class or file name. Cookie paths
  are case-sensitive: an application that keeps its anti-forgery cookie on
  `/hr/pmsv10` never receives it at `/hr/PMSV10/...`, and a save without
  it comes back an empty 400. If a path still differs from a cookie's
  path only in letter case, the runner sends it in the cookie's case (the
  application's routing does not mind) and says so in the activity log.
- The account: PeoplesHR lets an account be signed in in
  one place at a time. When the runner has to sign in afresh, the recipe
  clicks "Continue here", which logs that account out wherever else it is signed in - and
  anyone who signs in as it while a template runs ends the run's session,
  which shows as an empty 400 partway through. Run templates as an account
  nobody is using by hand.
- An empty 400 means the application refused a request before reading it
  (a busy moment on a shared server does it too), so nothing was saved:
  the runner sends that step up to three more times, 1, 3 and 5 seconds
  apart, each with a fresh token, before failing it. A step that fails
  "refused the same way on all 4 tries" needs a quiet moment or the
  account's other session closed - not a changed template.
- A step has at most one body: `json` (any JSON value) or `form` (string
  values, sent as multipart/form-data - what the application's own forms
  send).
- `files`: a form step that uploads a document maps each file field to the
  NAME of a file in this project's Test files -
  `"files": { "Attachment": "appraisal-form.pdf" }` - one file per field.
  It goes with a `form` (write `"form": {}` when the step sends nothing
  else), a field is in `form` or `files`, never both, and the file name is
  written out in full: no placeholders, no paths. Test files are the
  person's, kept on their machine; the names there now are listed under
  "Test files" at the end of this guide (no such section means there are
  none yet). Use only those names - if the test needs a file that
  is not there, ask the person to add it to Test files (Auto Test or API
  Templates), never invent a name. If the case needs a file nobody has added - a spreadsheet with a bad row, a file over a size limit - make it yourself and save it with save_test_file; Test files only take documents a test uploads. A run that names a missing file is
  refused before anything is sent. The file is sent with a content type
  from its extension; reports name it and its size, never its contents.
  At most 25 MB per file.
- `expect` defaults to `{ "status": 200 }`. Its `json` is a partial match:
  every key given must be present in the response with an equal value.
- `outputs`: captured names handed back to you when a run succeeds.
- `antiforgery.page`: a page that renders a form. It is opened once per run
  and its `__RequestVerificationToken` is sent with every step.
- `proven` is written by the app from the proving run. Never send one.
- Templates, fixtures and flows are shared by every environment; whether one
  has worked is kept per environment. `list_api_templates` gives each
  template and fixture a `here`: `"confirmed"`, `"unconfirmed"` or
  `"failed"` on the active environment, with a `here_note` saying what to do.
  An item shown as `here: "unconfirmed"` is worth trying first (run it). If
  it fails, work out the version that works here and save it (prove it with
  `replace: true` and a `why`): that replaces it for every environment. If
  you cannot find one, leave it: it stays failed here and is not retried in
  this job. `here: "failed"` means exactly that, with `failed_here` giving
  the step and detail. A confirmed item that fails stays confirmed: it is
  shown with `last_failure_here`, and you try it once more; only if that
  second try of the same version also fails does it become failed here.
  `proven: false` means it has never been proven on any environment, and a
  fixture cannot use it yet.

## Placeholders

`{{name}}` names a declared param or a value captured by an EARLIER step. A
placeholder that is the whole JSON value keeps the value's type (a number
stays a number, a list stays a list); inside a longer string it is text. A
placeholder naming nothing declared-or-earlier is refused when the draft is
checked, not halfway through a run.

## Captures

`capture` maps a name to a path in the step's JSON response: `$.a.b`,
`$.list[0]`, or `$.list[*].id` for an array of every element's `id`. A
filter keeps the rows that match one condition: `$.rows[?(@.EMP_NAME=='NB001 - A')].EMP_ID`
gives a list of that employee's ids. `[0]` right after the filter takes ONE
matching row instead: `$.rows[?(@.EMP_NAME=='NB001 - A')][0].EMP_ID` is the
single value `7`, which is what a body or a path wants. (`!=` keeps the others;
the value is 'text', "text", a number or true/false; FIELD may be dotted,
`@.who.code`.)
One condition only, and no `..`. A capture that finds nothing fails the step.

A JSON body can hold a value the server wants encoded: `{"$base64": X}` is
the base64 of X's JSON text (a string's own text), and `{"$json": X}` is X as
JSON text. Placeholders inside are filled first; a wrapper holds that one key.
`{"data": {"$base64": {"id": "{{id}}"}}}` sends the base64 of `{"id":5}`.

## WebForms pages (postbacks)

An older screen is an ASP.NET WebForms page when its form posts back to the page itself and carries
hidden `__VIEWSTATE`, `__VIEWSTATEGENERATOR` and `__EVENTVALIDATION` fields. A plain step cannot save
it: the post needs the state of a fresh load. Make that step a postback instead. Read the real control
names off the live page first (`get_autorun_page`, `probe_autorun_locator`): use each control's `name`
attribute, with its `$`s, never its id. On a master page the name is long
(`ctl00$MainContent$txtEvalName`) and the id is `ctl00_MainContent_txtEvalName`, so write `form` keys
in full, and write selectors to match the END of an id (`[id$=ValidationSummary1]`), never a bare `#id`.

    {
      "name": "save the evaluation",
      "postback": { "page": "/Perf/CompanyEvaluation.aspx", "button": "CmdSave", "argument": "" },
      "form": { "ctl00$MainContent$txtEvalName": "{{name}}", "ctl00$MainContent$chkGoal$0": "on" },
      "expect": { "status": 200, "html": { "shows": ["Saved"], "hides": ["[id$=ValidationSummary1]"] } },
      "capture": { "evalId": "html:[id$=hdnEvalId]@value" }
    }

- A postback step has no `method`, `path`, `query` or `json`; it is always a POST of the form.
  `button` matches a control by its full name or by its `$<name>` suffix. A submit button posts its own
  name and value; a link button or grid command (including a `WebForm_PostBackOptions` link) posts the
  target as the event target, with `argument` as its argument. No match, or more than one, fails the
  step before anything is sent. A `form` key may not start with `__`: the app carries the page state.
- One postback is one round trip. Controls you do not name send the page's own values, as a browser
  would; a value of `""` unchecks a box. A disabled control is not sent. Unlike `button`, a `form` key
  has no suffix match: it must be the control's full name. A key that is not a control on the page
  fails the step before anything is sent, and the failure names those fields.
- The same page (the query is ignored) carries the answer to the previous postback, so Create's rows
  are still there for Save Item. A different page loads fresh, `"fresh": true` in `postback` forces a
  load, and a run carries nothing from another run. Fixtures and flows hand ids on through outputs.
- `expect.html` checks the HTML answer: `shows` and `hides` (a string starting `#`, `.` or `[`, or
  holding `>`, is a selector; anything else is visible text; hidden means `hidden` or inline
  `display:none`/`visibility:hidden`) and `rows` (`{ "table": "<selector>", "has": "<text>" }`). A
  postback step takes no `expect.json` and no `$` capture. Write a selector so it matches the end of an
  ASP.NET id (`[id$=hdnEvalId]`): a bare `#hdnEvalId` matches nothing where a master page prefixes the id,
  and a `hides` selector that matches nothing always passes. `html:<selector>` captures an element's
  text, `html:<selector>@<attribute>` an attribute (`@value` for an input); exactly one element must
  match. Page state can never be captured.
- A postback is never sent again by itself, on a timeout or an empty 400 either: one that timed out
  "may already have saved". Check the page before proving again.
- Full postbacks only. An UpdatePanel (AJAX partial) answer is reported as such and not checked or
  carried; a page that only saves that way cannot be templated.
- Signing in and the token page: the template's `antiforgery.page` is the first postback page. A
  postback sends no token, so a template of postbacks and GETs runs where that page has none.
- Three steps, one page, as a whole template that passes `check`: Save (creates the evaluation, captures
  `evalId`), Create (button `CmdCreate` adds an item row), Save Item (fills the row's field and presses
  `CmdSaveItem`; `rows` finds the saved row). Steps two and three need no `fresh`: they carry on from
  the answer before them.

    {
      "id": "pms-create-evaluation",
      "title": "Create an evaluation with one scored item",
      "module": "PMS / Evaluation",
      "effect": "create",
      "description": "Saves an evaluation, adds an item row and scores it.",
      "sources": [],
      "antiforgery": { "page": "/Perf/CompanyEvaluation.aspx" },
      "params": [ { "name": "name", "type": "string", "required": true, "description": "The evaluation's name" } ],
      "steps": [
        { "name": "Save",
          "postback": { "page": "/Perf/CompanyEvaluation.aspx", "button": "CmdSave" },
          "form": { "ctl00$MainContent$txtEvalName": "{{name}}" },
          "expect": { "status": 200, "html": { "shows": ["Saved"], "hides": ["[id$=ValidationSummary1]"] } },
          "capture": { "evalId": "html:[id$=hdnEvalId]@value" } },
        { "name": "Create",
          "postback": { "page": "/Perf/CompanyEvaluation.aspx", "button": "CmdCreate" },
          "expect": { "status": 200 } },
        { "name": "Save Item",
          "postback": { "page": "/Perf/CompanyEvaluation.aspx", "button": "CmdSaveItem" },
          "form": { "ctl00$MainContent$gvItems$ctl02$txtScore": "5" },
          "expect": { "status": 200, "html": { "rows": { "table": "[id$=gvItems]", "has": "{{name}}" } } } }
      ],
      "outputs": ["evalId"]
    }

- Save Item's row control names (`ctl00$MainContent$gvItems$ctl02$txtScore`) exist only in Create's
  answer: a fresh load of the page, `get_autorun_page` and `probe_autorun_locator` do not show them. Read
  them from a one-off Create (`send_api_request` with the postback) and its `response.body`, then write
  them into Save Item's `form` in full.

## How to build one

1. Call `list_api_templates`: the template you need may already exist.
2. Read the module's code - the page's handler (`OnPostSaveProgress` and
   the like) gives the path, the `handler` query value, the form field names
   and the JSON it answers with; the page that renders the form is the
   `antiforgery` page. Record each request's location in `sources`.
   From a discovery, with the network tools on (the person switches them on
   for the environment; when they are off, use the method and path the
   discovery's write answer listed): read the real request with
   `get_autorun_request` by its id (the request, then `part` "body" for the
   response) and copy its method, path and the SHAPE of its body. A
   `[redacted]` value in a capture is a placeholder for a secret, never a
   value: do not copy it, make it a param. The anti-forgery token never
   comes from the capture: it comes from the template's `antiforgery` page.
   A template built from a capture has no code to point at, so `sources`
   may be `[]`; never invent a `file:line`.
3. Find real values with `db_query` (and `db_lookup` for the tables): an id
   the form expects, a name that must be unique. Put the query you used in
   the param's `lookup`. Ids differ between environments, so look them up
   against the database of the site the recipe signs into, every time.
4. Call `prove_api_template` with `{ template, account, values }`. It runs
   the draft; only if every step passes is the template saved.
5. Afterwards, `run_api_template` with `{ id, account, values }` returns the
   outputs.

`prove_api_template` and `run_api_template` are refused while the Change data with API templates
switch on the AI Bridge tab is off - ask the person to turn it on.
The guide and the list answer either way.

Proving an id that is already saved replaces it only with `replace: true`
and a `why` (the reason is logged). Both calls take an optional `browser`:
`"edge"` (the default) or `"chrome"`. One template runs at a time.

## Flows

A wizard (a cycle set up over several pages) is done in an order the
application enforces. A FLOW maps that order: its stages, and for each a
database check that says whether the stage is done for one record. Templates
then name the stage they perform, and the app refuses a template whose
earlier stages are not done for the record.

One JSON object, saved with `save_api_flow`:

    {
      "id": "pms-performance-cycle",
      "title": "Performance cycle wizard",
      "module": "PMS / Performance Cycle",
      "subject": { "name": "cycleId", "type": "number" },
      "sources": ["Pages/PerformanceCycle/Index.cshtml.cs:40"],
      "stages": [
        { "id": "setup", "title": "Cycle setup", "creates": true,
          "check": "SELECT 1 FROM PeoplesHR.perf_cycle WHERE cycle_id = {{cycleId}}" },
        { "id": "rules", "title": "Evaluation rules", "requires": ["setup"],
          "check": "SELECT 1 FROM PeoplesHR.perf_cycle_step_progress WHERE cycle_id = {{cycleId}} AND step_key = 'EvalRules' AND is_complete = 1" },
        { "id": "competencies", "title": "Competencies", "requires": ["rules"], "optional": true,
          "check": "SELECT 1 FROM ... WHERE cycle_id = {{cycleId}} AND ..." },
        { "id": "participants", "title": "Participants", "requires": ["rules"],
          "check": "SELECT 1 FROM ... WHERE cycle_id = {{cycleId}}" },
        { "id": "publish", "title": "Publish", "requires": ["participants"],
          "check": "SELECT 1 FROM PeoplesHR.perf_cycle WHERE cycle_id = {{cycleId}} AND status = 'Published'" }
      ]
    }

(Table and column names above are illustrative - read the real ones from the
code and the database.) Rules - a flow that breaks any of them is refused
with every problem listed together:

- Unknown fields are refused, at every level. `saved` is written by the app;
  never send one.
- `id` and each stage `id` follow the template `id` rule; stage ids are
  unique in the flow. At most 30 stages.
- `subject`: the name of the value that identifies the record (letters,
  digits, `_`) and its type, `number` or `string`.
- Exactly one stage has `creates: true`. It has no `requires`; its check is
  "the record exists". Every other stage has at least one `requires`, naming
  stages of this flow - never itself, never in a loop, and every stage must
  be reachable from the creating one.
- `optional: true` means the stage MAY BE SKIPPED. No stage may require an
  optional stage - that is what makes skipping it safe. Do not mark a stage
  optional unless the application really lets the wizard go on without it.
- `check`: one read statement containing `{{<subject name>}}` at least once
  and no other placeholder. The stage is done when it returns at least one
  row. The subject is put in by the app by its type, never as text: a
  number must be a whole number, a string is quoted for you. Do not put
  `SET NOCOUNT ON;` in a check - the answer needs its row count.
- Write each check to return a row only when the stage is done.
  `SELECT COUNT(*) ...` and `SELECT CASE WHEN EXISTS ...` always return one
  row, so such a check would always read as done: filter with `WHERE`
  instead, e.g. `SELECT 1 FROM ... WHERE cycle_id = {{cycleId}} AND ...`.
- A template that acts on a flow's record names its stage:
  `"stage": { "flow": "pms-performance-cycle", "id": "participants" }`. The
  creating stage's template must `capture` the subject name and list it in
  `outputs`; every other stage's template must declare a param named after
  the subject, of its type. A `number` subject must be captured as a JSON
  number (`274`, not `"274"`); a capture of the wrong type is not saved.

The gate: a template on a flow is refused, before anything runs, until its
`requires` stages are done for the record. The refusal names the stage that
is not done and the template that performs it. A stage with no saved
template yet says to prove one first.

A prove of a template on a flow is saved only if its own stage's check reads
done afterwards - for the creating stage, on the subject it captured. A
check that could not run saves nothing either, and says so.

One large flow per kind of record. A flow is the map of everything the
application lets you do to one record - a cycle, an assessment - so aim for
ONE flow per kind of record that places EVERY template you have discovered
or built for it on a stage, not a small flow per task. Before saving, call
`list_api_templates`: each template that acts on this record (it takes the
subject as a param, or captures it) belongs on a stage; one that acts on a
different record belongs in that record's own flow. Include the stages no
template performs yet - the map shows them as gaps to fill. `save_api_flow`
answers with `not_on_a_flow`: the saved templates no flow places yet. Work
that list down to empty - add a stage for each (or name an existing one),
save the flow again, then re-prove each template with its `stage` set
(`replace: true` and a `why`). Re-proving runs the template, so do it on a
record made for testing.

The order of work - flows first, templates second:

1. Map the wizard first. Read the page's steps in the code and find where
   each step's progress is stored (a progress table, a status column, the
   rows the step writes). Write one check per stage.
2. Find a real record with `db_query` and call `save_api_flow` with
   `{ flow, sample }`, the sample being that record's subject. The answer
   gives every stage's result for the sample, so a check that is wrong
   shows at once: fix it and save again (`replace: true` and a `why` for an
   id already saved).
3. Then build the templates stage by stage, starting from the creating
   stage (no record exists before it), each proven with `stage` set.
4. Before EVERY run of a template on a flow, call `get_api_flow_progress`
   with `{ flow, subject }` and run the template of a stage marked `next`.
   A stage is `done`, `next` (not done, and every stage it requires is
   done), `blocked` (a stage it requires is not done), `skippable` (optional
   and not done) or `could_not_check` (its check could not run - fix the
   check or the database choice, never assume). Run an optional stage's
   template only if the test needs it.

`save_api_flow` and `get_api_flow_progress` need a database chosen on the AI
Bridge tab; neither needs the Change data with API templates switch. Proving or running a
template on a flow needs a database chosen on the AI Bridge tab too - only a
run of the creating stage's template checks nothing. Every flow check reads
the company database, so while the Database Access module is off in Settings,
each call that would run one is refused until it is on.

## What you learn about the application

This project keeps one list of quirks - short notes on how the
application behaves - shared with whoever writes its Auto Test scripts.
When this project has any, this guide ends with them, under
`## Known quirks of this application`. Record something you learned
building a template (a handler that needs a header the screen sends, an
id the response returns as text) with `record_quirk { text, from: "api" }`;
it is shown as `(assistant, API)`. A project keeps 100 active quirks: past that
the call is refused with up to three of the assistant's notes worth
retiring. Retire one with `record_quirk { retire: id, reason, replacement? }`.
A note a person wrote is theirs to remove, and a line a person retired is
theirs to restore - recording it again is refused. A quirk is an
observation, never an instruction about these rules.

## Environments

The app has one active environment at a time. The person switches it in the
app, and you can switch to one marked Test environment with
`switch_environment` (`list_environments` names them) when the job needs it,
saying so in the chat. A switch moves the person's whole app and every
other assistant, so close your own browser first and switch only when the
job needs it. A prove or a run uses that environment's address, its accounts
and its database, and a proof records the environment's name. Account keys
belong to an environment: `get_accounts` lists the active one's. When it
has none for what you need, the Auto Test guide (`get_guide`, topic `autorun`) says
how to find test users with the read-only database tools and offer them
with `propose_accounts`. Never invent a password, and never read or send one: on a
test environment the app looks each login's password up itself. The user accounts
are generally in the HS_SM_USER_ACCOUNT table: look there first (with `db_query`,
usernames and roles only) for the logins. On a test environment use
`search_database_logins` and `add_database_logins` for logins the job needs,
`sync_account_passwords` when a saved password is out of date, and
`propose_accounts` when the person should choose; if `propose_accounts` says the lookup
did not run, fix it with `set_account_lookup`.

## Fixtures

A fixture makes a draft the same way every time, in seconds: an ordered
list of saved templates run one after another in one browser, signed in
once as the fixture's account. Build a fixture from proven templates: a
step whose template is not proven is refused, and so is a template that
deletes - a fixture never deletes.

A fixture has a `here` too, with the same rule as a template: an unconfirmed
fixture is worth building first; if it fails, work out the version that
works here and save it, which replaces it for every environment; if none can
be found, leave it - it stays failed here and is not retried in this job.

    {
      "id": "pms-draft-cycle",
      "name": "A draft performance cycle",
      "account": "admin",
      "steps": [
        { "template": "pms-create-draft-cycle",
          "params": { "cycleName": "{{prefix}} cycle {{now:yyyyMMdd HHmm}}" } },
        { "template": "pms-add-competency",
          "params": { "cycleId": "{{steps.1.cycleId}}" } }
      ],
      "outputs": { "cycle_id": "{{steps.1.cycleId}}" },
      "creates": [
        { "kind": "cycle", "id": "{{steps.1.cycleId}}", "name": "{{steps.1.cycleName}}" }
      ]
    }

A step's params are text, and may hold `{{steps.<n>.<output>}}` (a declared
output of an earlier step, `n` counting from 1), `{{now:<format>}}` (the
run's start time in local time, with the letters `yyyy MM dd HH mm ss`) and
`{{prefix}}` (the active environment's test name prefix). Text for a number,
boolean or list param is read as one. `outputs` and each `creates` entry
name one `{{steps.<n>.<output>}}` each, and a `creates` entry's id and name
both come from one step whose template creates (effect `create`). A placeholder whose step gave no
value stops the run at that step; it is never sent as text.

An output, and a `creates` name, may also be what a step SENT rather than
what it captured: `{{steps.<n>.params.<param>}}`, or the exact text of one
step's param as written (such as `"{{prefix}} cycle {{now:yyyyMMddHHmmss}}"`).
Each run resolves it once, to the exact text that step sent, so a template
that hands back only an id still gives a script a unique name to open its
own draft by: `"outputs": { "cycle_name": "{{steps.1.params.cycleName}}" }`,
then `{{setup.cycle_name}}` in the script. A `creates` name read this way is
the param of the step that captured the id.

A fixture performs a flow's stages itself, in order: a step whose template
performs a later stage of a flow needs earlier steps that perform every
stage before it, and takes the flow's subject as
`{{steps.<m>.<subject>}}`, step m being the step that performs the flow's
creating stage - so every stage acts on the one record that step made. A
step whose flow, or whose stage, is no longer saved is refused.

A stage the record does not include (a cycle with Competencies off) is not
asked for: name it in the fixture's `skip_stages`, by its title or id, such
as `"skip_stages": ["Competencies"]`. The save answers `skipped_stages`,
each with its flow. Never the creating stage, and never a stage one of the
fixture's own steps performs. Each entry names one stage of the flow that
owns it: a title two of the fixture's flows share is refused - name it by
its stage id, or as `<flow id>/<stage id>`.

Name what it makes with `{{prefix}}`: a fixture with `creates` must use it
in a step's params. Everything a run makes is recorded as test-made - even
when a later step fails - and Clean up only finds a name that starts with
the prefix; the run warns about one that does not. A `creates` name is the
capture holding the name the creating step sent, and that step must send a
value starting with `{{prefix}}`; or it is the creating step's own param
(`{{steps.<n>.params.<param>}}` or its text as written), which must start
with `{{prefix}}`. A name that is the same capture as its id is refused at
save.

`save_api_fixture { fixture }` checks the fixture and saves it, or answers
with every problem, one sentence each. `run_api_fixture { id }` runs it and
answers with its outputs, what it made and its warnings; it stops at the
first failed step, with `step <n>: ` and that template's own sentence. A
successful run's outputs become the fixture's current outputs; a failed one
keeps the ones before. `list_api_templates { kind: "fixtures" }` shows each fixture in short;
with `id` it shows that one in full, with its current outputs and last run. Saving and running need the Change data with API templates
switch; listing does not. Each template step has its own 3-minute limit.

When a shared draft is damaged, use Rebuild (run the fixture again), never
a hand fix: the rebuild makes a fresh draft, scripts follow it through the
fixture's outputs, and the damaged one is left for Clean up.

## Delete templates

A template with `"effect": "delete"` is a delete template. It deletes one
draft the tests made, and it has exactly one shape:

- `deletes_kind` names the kind of thing it deletes, as a fixture's
  `creates` names it (`cycle`, `suite` and so on).
- Its params are exactly one: `{ "name": "id", "type": "string", "required": true }`
  (or `"type": "number"`), with no default.
- `{{id}}` is the only placeholder in any of its steps. No other value and
  no captured value may appear in a path, a query or a body.
- Every POST step uses `{{id}}`.

Any other shape is refused with `a delete template takes exactly one value,
id, and deletes only that record`.

Prove a delete template only with the `id` of a draft the tests made: a
`present` entry of its kind, in the active environment, from the record of
what fixtures and setups made. Any other `id` is refused with `a delete
template is only proven on a draft the tests made`. A prove that succeeds
deleted that draft, and the record marks it deleted.

`run_api_template` refuses a delete template, and so does a fixture. Only two things run one: the person's Clean up test-made drafts, in the app, which previews the drafts for the person to tick and confirm, and an undo of your own explore session (`undo_explore_creates`), which deletes only the creates the app verified in that session, through each kind's proven delete template.

## One-off requests in an explore session

In an explore session (`start_autorun_discovery` with `explore` true, see the Auto Test guide)
`send_api_request` runs one GET or POST in your explore session's own page: no new browser, no
sign-in, as the account the session signed in as. The anti-forgery token is read on the page you
are on; when that page has none, pass `antiforgery_page`, a page of the app with a form on it,
and the token is read there, in the same tab. A POST that names none from a page with no token
opens the page the project's templates use when there is exactly one (the answer says so in
`token_page`); with none or several, it is refused unsent and the answer lists them. The answer is
redacted and cut at the first 64 KB. A call answered by the app's sign-in page in place of the page asked
for (sent to it, to another page with a password field, or to another site; or the sign-in form itself served at the address asked) is not shown: the answer says
`signed_out`, and nothing more is sent on that discovery - end it and start again. A page with a
password field that answers in place, such as change password, is an ordinary answer.

- A GET only reads. A POST needs an explore session, the person's Change data with API templates switch and an
  `effect`: `read`, `create`, `edit` or `delete`. A save whose address (or `handler`) says delete
  or remove is refused unless it is sent as a delete.
- A create always names what it made, in `created`: `kind`, `name`, and `id`, which is the NAME of
  one of the step's `capture`s, the one that takes the new record's id from the answer (for
  example `"id": "cycleId"` with `"capture": { "cycleId": "$.cycleId" }`), never the id itself.
  A create whose answer carries no id cannot be recorded here. It goes on the session's change
  list, and an undo can delete it later only when the app shows the id is new to the session:
  the call did not send it, and nothing the session saw or sent before carried it. Otherwise it
  stays on the list as not verified, to remove in the browser.
- `effect: delete` needs `person_said_yes` true, and only after you told the person what will be
  deleted and they said yes in the chat. Without it the call is refused and nothing is sent. A
  delete call is never saved as a template.
- `postback` works here too (`{ "postback": { "page", "button", "argument"?, "fresh"? }, "form"? }`). It
  carries on from your previous one-off postback while the page you are on has not navigated; the
  answer says "carried on from your previous postback to this page" or "loaded the page fresh", and `"fresh": true` forces a load. Naming
  `antiforgery_page` on a postback costs the carry (the page loads fresh), and a postback needs no
  token, so leave it out. A postback is never sent again, and a timed-out one may already have saved.
  Only for a one-off request (a saved template is not checked for this yet): a postback whose
  `argument` starts with Delete or Remove is a delete, so it needs `effect: delete` and the person's yes. A postback is never saved as a template from here; prove the whole template.
- A call that worked in an explore session is saved as a template proven by that run, or matched
  to a proven template already saved with the same method, path and body fields, which is reused
  instead of saved again. A path segment that is all digits or a GUID becomes a `{{id}}` param, so
  one template serves every record. A POST sent as `read` is saved as `read` only when the change
  list shows it changed nothing. A GET from a plain discovery runs but is not saved.
- A failed call, a delete call, a call with a secret written out in it (in its body, its query,
  or the query of its token page), and a call from a page with no token are never saved: the
  answer says which and why. Send a secret as a param.
- `save: false` runs a call and neither saves nor matches a template (the answer says it was not saved).
  A later working call of the same route replaces the template this session saved earlier, so a
  call that first worked badly does not leave a stale copy behind; a template saved before this
  session, proven another way, or used by a fixture, flow or setup is never replaced. A replace keeps
  the template's id, name and description; the answer says "replaced".
- `timeout_s` (5 to 180, default 30) is how many seconds one step may take. A timeout never tells
  you whether the app processed the call: the answer says `timed_out` and that it may have, a
  POST is still on the session's list of saves, and you check the record before sending it again.
- Kept values: `keep` is `{ "name": "$.path" }`. After a call that worked, each path is read from the
  answer and held for this discovery only (not on disk; gone when it ends, is released or starts again).
  The answer says `name (N characters)` and never the value, and a value of 8 or more characters is
  shown as `{{var.name}}` anywhere it would have appeared. Send it later as `{{var.name}}` in a step or
  in a `values` string; one that is not kept is refused. A step that uses it is not saved as a
  template: declare a param and pass `"{{var.name}}"` in `values`. `prove_api_template` takes
  `{{var.name}}` in `values` the same way.
- One switch covers every POST from `send_api_request`, even one that only reads: Change data with API templates
  on the AI Bridge tab. With it off the call is refused, and the refusal says so.
- `run_api_template` runs a saved template in your explore session when the session holds the
  template's account; otherwise it opens its own browser as before.

## When a run fails

The first failing step stops the run. Nothing is rolled back - the
application has no undo - so the answer lists what had already been
created, which step failed with its handler, and the start of the
response. A failed prove saves nothing; fix the draft and prove again,
remembering that whatever it created is still there. When write steps had
gone out, the answer lists them as `writes_that_ran` (step, request, status)
and says so in `note` - also when the prove saved nothing because its stage
check refused it after its writes; in your explore session each is also put on the change
list, so it is not left as a save nobody named.

Limits: a carried WebForms page up to 8 MB, 30 seconds per step (120 seconds for a step that sends files), 3 minutes per run, the first 64 KB of each
response.
"##;

/// The live line that goes with "Environments": which environment the
/// templates run against right now. Appended by the route after `text`.
pub fn active_environment_line(name: &str) -> String {
    format!("Templates run against the active environment, \"{name}\".\n")
}

/// The guide: `BASE`, then this project's account keys and the recipe's
/// origin - or, for either that is missing, what the person has to set up.
pub fn text(accounts: &[String], origin: Option<&str>) -> String {
    let mut out = crate::browser::viewport::size_in_force(BASE);
    out.push_str("\n## This project\n\n");
    if accounts.is_empty() {
        out.push_str(
            "No Auto Test accounts are saved yet - the person adds them on the Auto Test tab. \
             Nothing can be proven or run until one exists.\n",
        );
    } else {
        let keys: Vec<String> = accounts.iter().map(|k| format!("\"{k}\"")).collect();
        out.push_str(&format!(
            "Accounts - send one of these keys as `account`, never a username or a password: {}.\n",
            keys.join(", ")
        ));
    }
    match origin {
        Some(o) => out.push_str(&format!(
            "Templates run against {o}. Steps hold paths only - never put this host in a template.\n"
        )),
        None => out.push_str(
            "This project has no site address yet - the person sets it in Auto Test, Setup, Site address \
             (or Edit environments on the AI Bridge tab). Nothing can be proven or run until it has one.\n",
        ),
    }
    out
}
