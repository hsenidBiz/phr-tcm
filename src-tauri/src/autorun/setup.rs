//! Scripts that use fixtures: the design doc's section 2.
//!
//! A step's values may hold three kinds of placeholder:
//!
//! - `{{fixture.<id>.<output>}}`: a shared draft, the fixture's current
//!   output (its newest successful run), read when the case starts;
//! - `{{setup.<output>}}`: the case's own draft, an output of the run of
//!   the script's `setup` fixture, made fresh on every run of the case;
//! - `{{record.<setup>.<id|name>}}`: the record a saved setup's find rule
//!   found, for a setup the script names in `needs_records`
//!   (`needs_records::RecordValues`).
//!
//! Every save path checks the names (`check_saved`, by way of
//! `nav::check_project_rules`). When a case starts - unattended,
//! supervised, or replayed to a step - `prepare_case` runs after its
//! preconditions and before its browser signs in: a first build of any
//! shared fixture that never ran (where the run may, `CaseData`), the shared
//! fixtures' outputs, the setup's fixture run (each in a browser of its own,
//! closed and its lease released before it returns, or in the kept browser),
//! then the values put into a COPY of the script. The saved script is never
//! changed. A case that cannot start is Blocked with one sentence, and
//! nothing of it signs in.
//!
//! No sentence here carries a host, a query string or a secret: only
//! fixture ids and names, output names, setup names and the runner's own
//! sentences.

use super::kept_browser::{close_kept, KeptBrowser};
use super::nav::module_key;
use super::needs_build::{MakeWay, MayBuild, STOPPED};
use super::needs_records::{Build, RecordValues, RunMemory};
use super::replay::Browsers;
use super::replay_to::signed_in_here_why;
use crate::api_templates::here::{self, Here, HereFailure, TrySource};
use super::{CaseScript, Setup, StepScript};
use crate::api_templates::fixture::Fixture;
use crate::api_templates::fixture_run::{self, no_such_fixture, run_fixture_for, run_fixture_in, Clock, FixtureReport};
use crate::api_templates::runner::{claim, API_TEMPLATE_BUSY, RETRY_PAUSES, RUN_LIMIT};
use crate::api_templates::{exec, fixture_store, store as template_store, ApiTemplate};
use crate::browser::timing::Timing;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::LazyLock;
use std::time::Duration;

/// The Blocked sentence for a shared fixture with no successful run.
pub fn not_built(name: &str) -> String {
    format!("fixture {name} has not been built - run it from API Templates, Fixtures")
}

/// The Blocked sentence for a shared fixture that never ran and whose
/// first build, for this case or an earlier one of the run, did not work.
fn not_built_because(name: &str, why: &str) -> String {
    format!("{}, and building it failed: {why}", not_built(name))
}

/// The Blocked sentence for a setup whose fixture run failed: the
/// fixture's own failure sentence after it.
pub fn setup_failed(why: &str) -> String {
    format!("setup failed: {why}")
}

/// What the Blocked sentence says of a setup fixture that has not worked on
/// this environment yet.
pub const NOT_WORKED_HERE: &str = "this fixture has not worked on this environment yet";

/// The Blocked sentence for a setup whose fixture is not confirmed on this
/// environment and failed: it points at the assistant, which can make it
/// work here.
pub fn setup_not_worked_here(why: &str) -> String {
    format!("setup failed: {NOT_WORKED_HERE} - ask the assistant to make it work here ({why})")
}

/// The Blocked sentence for a failed setup fixture: today's sentence when
/// the fixture was confirmed here before the setup ran, the not-worked-here
/// one when it was not.
fn setup_blocked(before: &Here, why: &str) -> String {
    match before {
        Here::Confirmed { .. } => setup_failed(why),
        Here::Unconfirmed | Here::Failed { .. } => setup_not_worked_here(why),
    }
}

/// The Blocked sentence for a step that still holds a `{{setup.<output>}}`
/// once the setup has run: its fixture gave no such output.
pub fn setup_gave_none(output: &str) -> String {
    format!("setup gave no {output} - check its fixture's outputs in API Templates, Fixtures")
}

/// The Blocked sentence for a supervised step that still holds a
/// `{{setup.<output>}}`: what the setup gave at the case's start is not
/// kept (the start was Blocked, or someone else signed in since).
pub fn start_again(output: &str) -> String {
    format!("setup gave no {output} - start the case again")
}

/// Save-time: a setup naming a fixture the project does not have.
pub fn no_fixture(id: &str) -> String {
    format!("setup: there is no fixture {id}")
}

/// Save-time: a `{{setup.<output>}}` the setup's fixture has no output for.
pub fn no_setup_output(name: &str, output: &str) -> String {
    format!("{{{{setup.{output}}}}}: fixture {name} has no output {output}")
}

/// Save-time: a `{{setup.<output>}}` in a script with no setup.
pub fn no_setup(output: &str) -> String {
    format!("{{{{setup.{output}}}}}: this script has no setup")
}

/// Save-time: a `{{fixture.<id>.<output>}}` the project does not have.
pub fn no_fixture_output(id: &str, output: &str) -> String {
    format!("{{{{fixture.{id}.{output}}}}}: there is no such fixture output")
}

/// The Blocked sentence for a step still holding a record placeholder: the
/// setup's find rule gave no such value.
pub fn no_record_value(setup: &str, field: &str) -> String {
    format!("the record of setup \"{setup}\" gave no {field} - check its find rule")
}

/// Save-time: a record placeholder whose setup the script does not declare.
pub fn record_not_declared(written: &str, setup: &str) -> String {
    format!("{written}: add {setup} to needs_records, so the run looks for its record")
}

/// Save-time: a record placeholder asking for something a record does not give.
pub fn record_field_unknown(written: &str) -> String {
    format!("{written}: a record gives id or name")
}

/// One placeholder this module owns, by its parts.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Ref {
    Fixture { id: String, output: String },
    Setup { output: String },
    /// `setup` and `field` as written, so the name can be put together again.
    Record { setup: String, field: String },
}

/// The placeholder `name` (inside the braces, trimmed) as one of ours.
fn parse(name: &str) -> Option<Ref> {
    if let Some(rest) = name.strip_prefix("fixture.") {
        let (id, output) = rest.split_once('.').unwrap_or((rest, ""));
        return Some(Ref::Fixture { id: id.to_string(), output: output.to_string() });
    }
    if let Some(rest) = name.strip_prefix("record.") {
        // At the LAST dot: a setup's name may hold one.
        let (setup, field) = rest.rsplit_once('.').unwrap_or((rest, ""));
        return Some(Ref::Record { setup: setup.to_string(), field: field.to_string() });
    }
    name.strip_prefix("setup.").map(|output| Ref::Setup { output: output.to_string() })
}

/// Every string value in `v`, keys left out.
fn strings<'a>(v: &'a Value, out: &mut Vec<&'a str>) {
    match v {
        Value::String(s) => out.push(s),
        Value::Array(items) => items.iter().for_each(|i| strings(i, out)),
        Value::Object(map) => map.values().for_each(|i| strings(i, out)),
        _ => {}
    }
}

/// The steps as JSON: every value an action carries is a string in it.
fn steps_value(steps: &[StepScript]) -> Value {
    // For the run's own passes: the hidden marks stay on the actions.
    crate::browser::actions::with_run_marks(|| serde_json::to_value(steps).unwrap_or(Value::Null))
}

/// Every one of our placeholders in `steps`, in order, each once.
fn refs(steps: &[StepScript]) -> Vec<Ref> {
    let v = steps_value(steps);
    let mut texts = Vec::new();
    strings(&v, &mut texts);
    let mut seen = BTreeSet::new();
    texts
        .into_iter()
        .flat_map(exec::placeholders)
        .filter_map(|n| parse(&n))
        .filter(|r| seen.insert(r.clone()))
        .collect()
}

/// The setup of the first record placeholder in `steps`, if any.
pub fn record_used(steps: &[StepScript]) -> Option<String> {
    refs(steps).into_iter().find_map(|r| match r {
        Ref::Record { setup, .. } => Some(setup.trim().to_string()),
        _ => None,
    })
}

/// The values `records` give for the record placeholders in `steps`, under
/// each name as the step writes it: the setup is matched as `find_setup`
/// matches it. A record with no such value gives nothing.
fn record_vars(steps: &[StepScript], records: &RecordValues) -> BTreeMap<String, Value> {
    refs(steps)
        .into_iter()
        .filter_map(|r| {
            let Ref::Record { setup, field } = r else { return None };
            let found = records.get(&setup)?;
            let value = match field.trim() {
                "id" => found.id.as_deref()?,
                "name" => found.name.as_str(),
                _ => return None,
            };
            (!value.trim().is_empty())
                .then(|| (format!("record.{setup}.{field}"), Value::String(value.to_string())))
        })
        .collect()
}

/// Whether a script uses a fixture or a record at all: a setup, or a
/// placeholder.
pub fn uses_fixtures(script: &CaseScript) -> bool {
    script.setup.is_some() || !refs(&script.steps).is_empty()
}

/// Every problem with one script's fixture names against the project's
/// fixtures, and with its record names against its own `needs_records`, one
/// sentence each, in order: the setup first, then each placeholder. `Ok` is
/// fit to save.
pub fn check_saved(script: &CaseScript, fixtures: &[Fixture]) -> Result<(), Vec<String>> {
    let mut problems = Vec::new();
    let find = |id: &str| fixtures.iter().find(|f| f.id == id);
    // `None`: no setup. `Some(None)`: a setup naming no fixture.
    let setup = script.setup.as_ref().map(|s| find(&s.fixture));
    if let (Some(s), Some(None)) = (&script.setup, &setup) {
        problems.push(no_fixture(&s.fixture));
    }
    for r in refs(&script.steps) {
        match r {
            Ref::Fixture { id, output } => {
                if !find(&id).is_some_and(|f| f.outputs.contains_key(&output)) {
                    problems.push(no_fixture_output(&id, &output));
                }
            }
            Ref::Setup { output } => match setup {
                None => problems.push(no_setup(&output)),
                // Said once, for the setup itself.
                Some(None) => {}
                Some(Some(f)) if !f.outputs.contains_key(&output) => problems.push(no_setup_output(&f.name, &output)),
                Some(Some(_)) => {}
            },
            Ref::Record { setup, field } => {
                let written = match field.as_str() {
                    "" => format!("{{{{record.{setup}}}}}"),
                    field => format!("{{{{record.{setup}.{field}}}}}"),
                };
                if !matches!(field.trim(), "id" | "name") {
                    problems.push(record_field_unknown(&written));
                }
                if !script.needs_records.iter().any(|n| module_key(&n.setup) == module_key(&setup)) {
                    problems.push(record_not_declared(&written, setup.trim()));
                }
            }
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

/// The save-time check every save path makes, for every script. The
/// project's fixtures are read only when a script uses one. A refusal
/// names the case, then every problem.
pub fn check_saved_all(root: &Path, org: &str, project: &str, scripts: &[CaseScript]) -> Result<(), String> {
    if !scripts.iter().any(uses_fixtures) {
        return Ok(());
    }
    let fixtures: Vec<Fixture> = fixture_store::list(root, org, project)
        .map_err(|e| {
            crate::applog::warn(format!("Auto Test setup: the fixtures could not be read: {e}"));
            "the fixtures could not be read to check the script - see Settings, Logs".to_string()
        })?
        .into_iter()
        .map(|s| s.fixture)
        .collect();
    let refused: Vec<String> = scripts
        .iter()
        .filter_map(|s| check_saved(s, &fixtures).err().map(|p| format!("case {}: {}", s.case_id, p.join("; "))))
        .collect();
    if refused.is_empty() {
        Ok(())
    } else {
        Err(refused.join("; "))
    }
}

/// A shared fixture as a case start sees it: its name, for the Blocked
/// sentence, and its current outputs - `None` when it has never run
/// successfully.
#[derive(Debug, Clone, PartialEq)]
pub struct FixtureValues {
    pub name: String,
    pub outputs: Option<BTreeMap<String, Value>>,
}

/// The shared fixtures `steps` name, by id, as they are now. A fixture that
/// is not saved (or does not read) is named by its id and has no outputs.
pub fn fixture_values(root: &Path, org: &str, project: &str, steps: &[StepScript]) -> BTreeMap<String, FixtureValues> {
    let mut out = BTreeMap::new();
    for r in refs(steps) {
        let Ref::Fixture { id, .. } = r else { continue };
        if out.contains_key(&id) {
            continue;
        }
        let name = fixture_store::load(root, org, project, &id).ok().flatten().map(|f| f.name);
        let outputs = name.as_ref().and_then(|_| fixture_store::current_outputs(root, org, project, &id));
        out.insert(id.clone(), FixtureValues { name: name.unwrap_or(id), outputs });
    }
    out
}

/// Is this action (as JSON) one that types or compares a value, and does
/// that value name one of our placeholders by a secret-looking name -
/// `{{setup.password}}`, `{{fixture.api.token}}`? The rule is the one every
/// capture redaction uses (`capture_redact::secret_name`), applied to the
/// placeholder as written. Such an action is marked `sensitive` once the
/// value is filled in, so the Auto Test browser's label never shows it: a
/// `fill`'s value, a `check_text` or `expect_contains_text` value, an
/// `expect_text`'s `equals` or `matches`.
fn holds_secret_placeholder(action: &serde_json::Map<String, Value>) -> bool {
    let fields: &[&str] = match action.get("kind").and_then(Value::as_str) {
        Some("fill" | "check_text" | "expect_contains_text") => &["value"],
        Some("expect_text" | "expect_database") => &["equals", "matches"],
        Some("use_component") => {
            let mut texts = Vec::new();
            if let Some(inputs) = action.get("inputs") {
                strings(inputs, &mut texts);
            }
            return texts.into_iter().any(secret_placeholder_in);
        }
        _ => return false,
    };
    fields.iter().filter_map(|f| action.get(*f).and_then(Value::as_str)).any(secret_placeholder_in)
}

/// Does this text name one of our placeholders by a secret-looking name? A
/// record's never does: it gives only an id or a test-prefixed name, and the
/// name in the placeholder is the setup's.
fn secret_placeholder_in(v: &str) -> bool {
    exec::placeholders(v).into_iter().any(|name| {
        matches!(parse(&name), Some(Ref::Fixture { .. } | Ref::Setup { .. })) && super::capture_redact::secret_name(&name)
    })
}

/// `steps` with every string value's placeholders that `vars` names filled
/// in, as text; everything else as it was.
pub(crate) fn substitute_steps(steps: &[StepScript], vars: &BTreeMap<String, Value>) -> Result<Vec<StepScript>, String> {
    fn walk(v: &Value, vars: &BTreeMap<String, Value>) -> Value {
        match v {
            Value::String(s) => Value::String(exec::substitute_str(s, vars)),
            Value::Array(items) => Value::Array(items.iter().map(|i| walk(i, vars)).collect()),
            Value::Object(map) => {
                // A database check's SQL takes each value as a quoted literal,
                // never as bare text (`db_check::bind`).
                let checks_database = map.get("kind").and_then(Value::as_str) == Some("expect_database");
                let mut out: serde_json::Map<String, Value> = map
                    .iter()
                    .map(|(k, i)| match i {
                        Value::String(sql) if checks_database && k == "sql" => {
                            let bound = super::db_check::bind(sql, |name| vars.get(name).map(exec::var_text));
                            (k.clone(), Value::String(bound.unwrap_or_else(|_| sql.clone())))
                        }
                        _ => (k.clone(), walk(i, vars)),
                    })
                    .collect();
                if holds_secret_placeholder(map) {
                    out.insert("sensitive".to_string(), Value::Bool(true));
                }
                Value::Object(out)
            }
            other => other.clone(),
        }
    }
    if vars.is_empty() {
        return Ok(steps.to_vec());
    }
    serde_json::from_value(walk(&steps_value(steps), vars)).map_err(|e| {
        crate::applog::warn(format!("Auto Test setup: the filled-in steps did not read back: {e}"));
        "the script's fixture values could not be filled in - see Settings, Logs".to_string()
    })
}

/// The values `fixtures` give, under `fixture.<id>.<output>`.
fn fixture_vars(fixtures: &BTreeMap<String, FixtureValues>) -> BTreeMap<String, Value> {
    let mut vars = BTreeMap::new();
    for (id, f) in fixtures {
        for (output, v) in f.outputs.iter().flatten() {
            vars.insert(format!("fixture.{id}.{output}"), v.clone());
        }
    }
    vars
}

/// The Blocked sentence for the first of our placeholders still in
/// `steps`, if any. `setup`: the sentence for a `{{setup.` left over;
/// `None` before the setup has run, when a `{{setup.` does not count yet.
/// `coming`: the shared fixtures about to be built, which do not count yet
/// either.
fn leftover(
    steps: &[StepScript],
    fixtures: &BTreeMap<String, FixtureValues>,
    setup: Option<fn(&str) -> String>,
    coming: &BTreeSet<&str>,
) -> Option<String> {
    refs(steps).into_iter().find_map(|r| match r {
        Ref::Fixture { id, .. } if coming.contains(id.as_str()) => None,
        Ref::Fixture { id, .. } => Some(not_built(fixtures.get(&id).map_or(id.as_str(), |f| f.name.as_str()))),
        Ref::Setup { output } => setup.map(|say| say(&output)),
        Ref::Record { setup, field } => Some(no_record_value(setup.trim(), field.trim())),
    })
}

/// A copy of `script` with every `{{fixture.<id>.<output>}}` replaced by
/// that fixture's current output, every `{{setup.<output>}}` by the setup
/// run's and every `{{record.<setup>.<field>}}` by what `records` holds for
/// that setup, in every string value its steps carry. `Err` is the Blocked
/// sentence for a placeholder left with no value: `not_built` for a
/// fixture, `setup_gave_none` for the setup, `no_record_value` for a record.
pub fn resolve(
    script: &CaseScript,
    fixtures: &BTreeMap<String, FixtureValues>,
    setup_outputs: &BTreeMap<String, Value>,
    records: &RecordValues,
) -> Result<CaseScript, String> {
    let mut vars = fixture_vars(fixtures);
    vars.extend(record_vars(&script.steps, records));
    for (output, v) in setup_outputs {
        vars.insert(format!("setup.{output}"), v.clone());
    }
    let steps = substitute_steps(&script.steps, &vars)?;
    if let Some(why) = leftover(&steps, fixtures, Some(setup_gave_none), &BTreeSet::new()) {
        return Err(why);
    }
    Ok(CaseScript { steps, ..script.clone() })
}

/// A setup's fixture as it is saved now.
pub struct Current {
    pub fixture: Fixture,
    /// One per fixture step, `None` for a template that is not saved.
    pub templates: Vec<Option<ApiTemplate>>,
}

/// The setup's fixture and its step templates as saved now. `Err` is the
/// sentence for a fixture that is not saved or does not read.
pub fn current(root: &Path, org: &str, project: &str, setup: &Setup) -> Result<Current, String> {
    let fixture = fixture_store::load(root, org, project, &setup.fixture)?.ok_or_else(|| no_such_fixture(&setup.fixture))?;
    Ok(with_templates(root, org, project, fixture))
}

/// `fixture` with its step templates as saved now.
fn with_templates(root: &Path, org: &str, project: &str, fixture: Fixture) -> Current {
    let templates: Vec<Option<ApiTemplate>> = fixture
        .steps
        .iter()
        .map(|s| template_store::load(root, org, project, &s.template).ok().flatten())
        .collect();
    Current { fixture, templates }
}

/// The shared fixtures among `fixtures` that have no outputs, as saved now:
/// the ones a start builds first. `Err` is `not_built` for one that is not
/// saved, which nothing can build.
fn never_built(
    root: &Path,
    org: &str,
    project: &str,
    fixtures: &BTreeMap<String, FixtureValues>,
) -> Result<Vec<Current>, String> {
    fixtures
        .iter()
        .filter(|(_, values)| values.outputs.is_none())
        .map(|(id, values)| {
            let saved = fixture_store::load(root, org, project, id).ok().flatten();
            saved.map(|f| with_templates(root, org, project, f)).ok_or_else(|| not_built(&values.name))
        })
        .collect()
}

/// What a case start hands on: its script with every fixture value filled
/// in, and what its setup gave (empty with no setup).
#[derive(Debug, Clone, PartialEq)]
pub struct Prepared {
    pub script: CaseScript,
    pub setup_outputs: BTreeMap<String, Value>,
    /// The names of the shared fixtures this start built.
    pub built: Vec<String>,
}

/// What a case's start has from the run around it.
pub struct CaseData<'a> {
    /// The records found or built for the case's `{{record...}}`.
    pub records: &'a RecordValues,
    /// What the run has built, or failed to.
    pub memory: &'a RunMemory,
    /// Whether this start may build a shared fixture that never ran.
    pub may: MayBuild,
}

static NO_RECORDS: RecordValues = RecordValues { values: BTreeMap::new() };
static NOTHING_REMEMBERED: LazyLock<RunMemory> = LazyLock::new(RunMemory::default);

impl CaseData<'static> {
    /// For a start with no records and no run to remember a build: it
    /// builds nothing.
    pub fn none() -> Self {
        CaseData { records: &NO_RECORDS, memory: &NOTHING_REMEMBERED, may: MayBuild::No("nothing is built here") }
    }
}

/// `prepare_case_within` with the template runner's own limits and no
/// watched browser to make way.
#[allow(clippy::too_many_arguments)]
pub async fn prepare_case<B: Browsers>(
    browsers: &mut B,
    root: &Path,
    org: &str,
    project: &str,
    script: &CaseScript,
    data: &CaseData<'_>,
    timing: &Timing,
    cancel: &AtomicBool,
) -> Result<Prepared, String> {
    let mut way = |_: String| std::future::ready(());
    prepare_case_hooked(browsers, root, org, project, script, data, timing, cancel, &mut way).await
}

/// `prepare_case_within` with the template runner's own limits.
#[allow(clippy::too_many_arguments)]
pub async fn prepare_case_hooked<B: Browsers>(
    browsers: &mut B,
    root: &Path,
    org: &str,
    project: &str,
    script: &CaseScript,
    data: &CaseData<'_>,
    timing: &Timing,
    cancel: &AtomicBool,
    way: &mut impl MakeWay,
) -> Result<Prepared, String> {
    prepare_case_within(
        browsers,
        root,
        org,
        project,
        script,
        data,
        timing,
        cancel,
        way,
        RUN_LIMIT,
        &RETRY_PAUSES,
        Clock::now_local(),
    )
    .await
}

/// `prepare_case_within` for an unattended run's case, with the signed-in
/// browser the case before kept (`kept`, see `kept_browser`) given in:
///
/// - a fixture (the case's setup, or a shared one being built) that runs as
///   the kept browser's account runs IN that browser, under the lease the
///   kept browser already holds and with no sign-in; the one-at-a-time
///   template slot is taken as for any of them. Passing, the browser stays
///   kept for the case; failing, it is closed;
/// - a fixture of another account closes the kept browser first and runs in
///   a browser of its own, as `prepare_case` does;
/// - a kept browser that no longer stands signed in is closed, and the
///   fixture runs in its own;
/// - a case that runs no fixture leaves `kept` as it is. Only a case Blocked
///   IN the browser (its fixture failed there) counts as "Blocked before":
///   that closes it. A case blocked before it touched the browser (a fixture
///   not saved, one not built, the template slot busy, a refused run) leaves
///   it kept for the next case.
#[allow(clippy::too_many_arguments)]
pub async fn prepare_case_kept<B: Browsers>(
    browsers: &mut B,
    kept: &mut Option<KeptBrowser<B::D>>,
    root: &Path,
    org: &str,
    project: &str,
    script: &CaseScript,
    data: &CaseData<'_>,
    timing: &Timing,
    cancel: &AtomicBool,
) -> Result<Prepared, String> {
    let mut way = |_: String| std::future::ready(());
    prepare_case_inside(
        browsers,
        Some(kept),
        root,
        org,
        project,
        script,
        data,
        timing,
        cancel,
        &mut way,
        RUN_LIMIT,
        &RETRY_PAUSES,
        Clock::now_local(),
    )
    .await
}

/// `prepare_case_inside` with no kept browser.
#[allow(clippy::too_many_arguments)]
pub async fn prepare_case_within<B: Browsers>(
    browsers: &mut B,
    root: &Path,
    org: &str,
    project: &str,
    script: &CaseScript,
    data: &CaseData<'_>,
    timing: &Timing,
    cancel: &AtomicBool,
    way: &mut impl MakeWay,
    limit: Duration,
    retry_pauses: &[Duration],
    clock: Clock,
) -> Result<Prepared, String> {
    prepare_case_inside(browsers, None, root, org, project, script, data, timing, cancel, way, limit, retry_pauses, clock).await
}

/// Whether the setup of `account` may run in the kept browser: it is kept
/// for that account and still stands signed in as it. Any other kept
/// browser is closed here (never two signed-in browsers), so the setup runs
/// in one of its own.
async fn kept_serves<B: Browsers>(
    browsers: &mut B,
    kept: &mut Option<KeptBrowser<B::D>>,
    root: &Path,
    org: &str,
    project: &str,
    account: &str,
    timing: &Timing,
) -> bool {
    let Some(k) = kept.as_mut() else { return false };
    if k.ended.account.as_deref() != Some(account) {
        close_kept(browsers, kept).await;
        return false;
    }
    let checked =
        signed_in_here_why(&mut k.driver, root, org, project, account, &Some(account.to_string()), &k.lease, timing).await;
    match checked {
        Ok(()) => true,
        Err(why) => {
            crate::applog::info(format!("the browser the case before kept is not used for a setup: {}", why.reason()));
            close_kept(browsers, kept).await;
            false
        }
    }
}

/// What one fixture run in front of a case came to.
enum BeforeCase {
    /// The one-at-a-time template slot is taken: nothing was looked at.
    Busy,
    /// The run's own checks refused it: no browser. `before` is what was
    /// known of the fixture on this environment.
    Refused { before: Here, why: String },
    /// Stopped before it started.
    Stopped,
    Ran { before: Here, report: Box<FixtureReport> },
}

/// Runs a fixture in front of case `id`: the case's setup, or a shared
/// fixture's first build. It holds the one-at-a-time template slot, makes
/// the run's own checks, then runs in the kept browser when it is the
/// fixture's account and still signed in, and otherwise in a browser of its
/// own, after `way` has let go of the account. A kept browser it failed in
/// is closed. `what` names the fixture in the app log ("setup", "shared"),
/// and `after` what ran in the kept browser.
#[allow(clippy::too_many_arguments)]
async fn run_before_case<B: Browsers>(
    browsers: &mut B,
    kept: Option<&mut Option<KeptBrowser<B::D>>>,
    root: &Path,
    org: &str,
    project: &str,
    now: &Current,
    id: i32,
    what: &str,
    after: &str,
    timing: &Timing,
    cancel: &AtomicBool,
    way: &mut impl MakeWay,
    limit: Duration,
    retry_pauses: &[Duration],
    clock: Clock,
) -> BeforeCase {
    let mut kept = kept;
    let Some(_claim) = claim() else {
        return BeforeCase::Busy;
    };
    // The templates read with the fixture, never read again: what runs is
    // exactly what was checked.
    let f = &now.fixture;
    let state = here::load_state(root, org, project);
    let before = here::fixture_here(&state, f, &|id| now.templates.iter().flatten().find(|t| t.id == id).cloned());
    if let Err(refused) = fixture_run::ready_to_run(root, org, project, f, Some(&now.templates)) {
        if refused.counts {
            let failure = HereFailure { at: crate::applog::stamp(), step: None, detail: Some(refused.why.clone()), reason: None };
            here::note_fixture_run(root, org, project, f, &refused.templates, false, Some(failure), TrySource::Plain);
        }
        return BeforeCase::Refused { before, why: refused.why };
    }
    if cancel.load(Ordering::SeqCst) {
        return BeforeCase::Stopped;
    }
    // The kept browser, when it is the fixture's own account and still
    // signed in; otherwise it is closed here and the fixture opens its own.
    let in_kept = match kept.as_deref_mut() {
        Some(slot) => kept_serves(browsers, slot, root, org, project, &f.account, timing).await,
        None => false,
    };
    let report = match kept.as_deref_mut().and_then(|slot| slot.as_mut()).filter(|_| in_kept) {
        // The lease the kept browser holds is the account's: none is taken
        // again, and nothing signs in.
        Some(k) => {
            Box::pin(run_fixture_in(
                &mut k.driver,
                root,
                org,
                project,
                f,
                timing,
                limit,
                retry_pauses,
                clock,
                Some(id),
                Some(&now.templates),
                Some(cancel),
                TrySource::Plain,
            ))
            .await
        }
        None => {
            way.make_way(f.account.clone()).await;
            Box::pin(run_fixture_for(
                browsers,
                root,
                org,
                project,
                f,
                timing,
                limit,
                retry_pauses,
                clock,
                Some(id),
                Some(&now.templates),
                Some(cancel),
                TrySource::Plain,
            ))
            .await
        }
    };
    if in_kept && !report.ok {
        // A browser a fixture failed in is not kept for the case.
        if let Some(slot) = kept.as_deref_mut() {
            close_kept(browsers, slot).await;
        }
    }
    if in_kept && report.ok {
        // The fixture's pages may have re-issued the sign-in's session
        // cookie: the print is taken again under the same guard a case's
        // steps use, so the case's own check of the browser finds it the
        // same. One that cannot be taken again keeps the old print, and the
        // case's check then opens a fresh browser.
        if let Some(k) = kept.as_deref_mut().and_then(|slot| slot.as_mut()) {
            if let Ok(recipe) = super::recipe::load_effective_recipe(root, org, project) {
                let _ = super::replay_to::retake_if_same_sign_in(&mut k.driver, &recipe, &f.account, &mut k.lease, timing, id, after).await;
            }
        }
    }
    let outcome = if report.ok { "ran" } else { "failed" };
    crate::applog::info(format!("case {id}: {what} fixture {} {outcome}, {} made", f.id, report.made.len()));
    let report = Box::new(report);
    BeforeCase::Ran { before, report }
}

/// Everything a case needs from fixtures before it signs in, in order:
///
/// 1. its setup's fixture as saved now: one that is not saved is
///    `setup_failed`, and nothing opens;
/// 2. its shared fixtures' current outputs: one that is not saved, or that
///    this start may not build (`data.may`, a test environment, a script
///    that may save) and never ran, is `not_built`, and nothing opens. So is
///    a record a step names that `data.records` does not hold, one an earlier
///    case of the run failed to build, and a case awaiting a ruling;
/// 3. a first build of each shared fixture that never ran, once per run
///    (`run_before_case`), then the values are read again. None of it when
///    the case's own setup would be refused. A failed build is `not_built`
///    with why, and is remembered once it reached the application;
/// 4. its setup's fixture run (`run_before_case`): what it makes is recorded
///    as test-made with this case's id. A failed run is `setup_failed`, and
///    one `cancel` stopped between its steps is
///    `setup failed: the run was stopped`;
/// 5. the values into a copy of the script (`resolve`).
///
/// A fixture's browser is closed and its lease released before this returns,
/// unless it is the kept one. `way` is given a fixture's account once every
/// check that can still Block has passed, just before that fixture's browser
/// opens: where a supervised browser makes way (`make_way`). It is never
/// called for a fixture that will not run.
///
/// A script that uses no fixture comes back as it is, and nothing is read.
#[allow(clippy::too_many_arguments)]
async fn prepare_case_inside<B: Browsers>(
    browsers: &mut B,
    mut kept: Option<&mut Option<KeptBrowser<B::D>>>,
    root: &Path,
    org: &str,
    project: &str,
    script: &CaseScript,
    data: &CaseData<'_>,
    timing: &Timing,
    cancel: &AtomicBool,
    way: &mut impl MakeWay,
    limit: Duration,
    retry_pauses: &[Duration],
    clock: Clock,
) -> Result<Prepared, String> {
    let mut built = Vec::new();
    if !uses_fixtures(script) {
        return Ok(Prepared { script: script.clone(), setup_outputs: BTreeMap::new(), built });
    }
    let id = script.case_id;

    let setup = match &script.setup {
        None => None,
        Some(s) => Some(current(root, org, project, s).map_err(|why| setup_failed(&why))?),
    };

    let mut fixtures = fixture_values(root, org, project, &script.steps);
    let may_build = data.may == MayBuild::Yes
        && !script.no_save
        && crate::environments::active(root).is_ok_and(|e| e.test_environment);
    let to_build = if may_build { never_built(root, org, project, &fixtures)? } else { Vec::new() };
    let coming: BTreeSet<&str> = to_build.iter().map(|now| now.fixture.id.as_str()).collect();
    // Before the setup has run: what would Block the case already.
    let blocked_already = |fixtures: &BTreeMap<String, FixtureValues>, coming: &BTreeSet<&str>| {
        let mut known = fixture_vars(fixtures);
        known.extend(record_vars(&script.steps, data.records));
        let shared = substitute_steps(&script.steps, &known)?;
        leftover(&shared, fixtures, None, coming).map_or(Ok(()), Err)
    };
    blocked_already(&fixtures, &coming)?;

    // Nothing is built for a case whose own setup would be refused: it is
    // Blocked with that refusal below.
    let setup_would_start = setup.as_ref().is_none_or(|now| {
        fixture_run::ready_to_run(root, org, project, &now.fixture, Some(&now.templates)).is_ok()
    });
    if !to_build.is_empty() && setup_would_start {
        let failed_before = to_build.iter().find_map(|now| match data.memory.fixture_build_of(&now.fixture.id) {
            Some(Build::Failed(why)) => Some(why),
            _ => None,
        });
        if let Some(why) = failed_before.or_else(|| super::divergences::needs_ruling(root, org, project, id)) {
            return Err(why);
        }
        for now in &to_build {
            let f = &now.fixture;
            // Built already in this run, with no value to show for it.
            if data.memory.fixture_build_of(&f.id).is_some() {
                continue;
            }
            if cancel.load(Ordering::SeqCst) {
                return Err(STOPPED.to_string());
            }
            // Boxed: the sign-in and the template runner are large futures.
            let ran = Box::pin(run_before_case(
                browsers,
                kept.as_deref_mut(),
                root,
                org,
                project,
                now,
                id,
                "shared",
                "the fixture build",
                timing,
                cancel,
                way,
                limit,
                retry_pauses,
                clock,
            ))
            .await;
            // A stop is nobody's failure: nothing about it is remembered.
            if cancel.load(Ordering::SeqCst) {
                return Err(STOPPED.to_string());
            }
            match ran {
                BeforeCase::Busy => return Err(not_built_because(&f.name, API_TEMPLATE_BUSY)),
                BeforeCase::Refused { why, .. } => return Err(not_built_because(&f.name, &why)),
                BeforeCase::Stopped => return Err(STOPPED.to_string()),
                BeforeCase::Ran { report, .. } if report.ok => {
                    data.memory.note_fixture_build(f.id.clone(), Build::Built);
                    built.push(f.name.clone());
                }
                BeforeCase::Ran { report, .. } => {
                    let why = not_built_because(&f.name, &report.message());
                    // One refused before the application was touched (the
                    // account busy, no browser) is tried again.
                    if report.steps.first().is_some_and(|step| !step.unreached) {
                        data.memory.note_fixture_build(f.id.clone(), Build::Failed(why.clone()));
                    }
                    return Err(why);
                }
            }
        }
        fixtures = fixture_values(root, org, project, &script.steps);
        blocked_already(&fixtures, &BTreeSet::new())?;
    }

    let mut setup_outputs = BTreeMap::new();
    if let Some(now) = &setup {
        let ran = Box::pin(run_before_case(
            browsers,
            kept.as_deref_mut(),
            root,
            org,
            project,
            now,
            id,
            "setup",
            "the setup",
            timing,
            cancel,
            way,
            limit,
            retry_pauses,
            clock,
        ))
        .await;
        match ran {
            BeforeCase::Busy => return Err(setup_failed(API_TEMPLATE_BUSY)),
            BeforeCase::Refused { before, why } => return Err(setup_blocked(&before, &why)),
            BeforeCase::Stopped => return Err(setup_failed(fixture_run::RUN_STOPPED)),
            BeforeCase::Ran { before, report } if !report.ok => {
                if report.failed.as_deref() == Some(fixture_run::RUN_STOPPED) {
                    return Err(setup_failed(&report.message()));
                }
                return Err(setup_blocked(&before, &report.message()));
            }
            BeforeCase::Ran { report, .. } => setup_outputs = report.outputs,
        }
    }

    let resolved = resolve(script, &fixtures, &setup_outputs, data.records)?;
    check_filled_inputs(root, org, project, script.area_name(), &script.steps, &[], &script.steps, &resolved.steps)?;
    Ok(Prepared { script: resolved, setup_outputs, built })
}

/// The run-time half of the seen check for every locator that held a data
/// placeholder when the script was saved, a step's own or one a component
/// input gives (`seen_check::check_resolved_inputs`): `saved` as saved,
/// `filled` with
/// the run's values in, checked in the areas of `area` and `area_steps`
/// (the script's own, and those its steps return to). `before` are the
/// steps that ran before `filled`, filled in: what they typed, picked and
/// uploaded is the script's own data, as at save. The map, the components
/// and the project's Test files are read only when a saved step holds such
/// a locator. `Err` is the Blocked sentence, naming the step.
#[allow(clippy::too_many_arguments)]
fn check_filled_inputs(
    root: &Path,
    org: &str,
    project: &str,
    area: Option<&str>,
    area_steps: &[StepScript],
    before: &[StepScript],
    saved: &[StepScript],
    filled: &[StepScript],
) -> Result<(), String> {
    use super::seen_check;
    if !seen_check::has_data_placeholders(saved) {
        return Ok(());
    }
    let map = super::discovery_map::load_map(root, org, project)?;
    let components = super::components::load_components(root, org, project)?;
    let areas = seen_check::script_areas(&components, area, area_steps);
    let areas: Vec<&str> = areas.iter().map(String::as_str).collect();
    // One that cannot be read is logged by `list` and reads as none: then
    // no file name or size is the script's own.
    let files = crate::test_files::list(&crate::test_files::folder(root, org, project)).unwrap_or_default();
    // Deliberately the map alone: saved scripts vouch only at save time.
    seen_check::check_resolved_inputs_with(&map, &components, &areas, before, saved, filled, &files)
}

/// Keeps what case `case_id`'s setup gave at its supervised start (or its
/// replay to a step), replacing what an earlier start gave, for the steps
/// a person then runs one at a time. Memory only, in the cache's session
/// tier: signing in as someone else clears it, and the case is started
/// again.
pub fn remember(case_id: i32, outputs: BTreeMap<String, Value>) {
    crate::cache::session_put(&crate::cache::keys::setup_outputs(case_id), outputs);
}

/// Lets go of what case `case_id`'s setup gave at an earlier supervised
/// start: a start that ends Blocked or in an error leaves nothing stale.
pub fn forget(case_id: i32) {
    remember(case_id, BTreeMap::new());
}

/// What case `case_id`'s setup gave at its last supervised start, if it is
/// still kept.
fn remembered(case_id: i32) -> Option<BTreeMap<String, Value>> {
    crate::cache::session_fresh(&crate::cache::keys::setup_outputs(case_id), crate::cache::keys::SETUP_OUTPUTS_TTL)
}

/// One supervised step with its fixture values filled in: shared fixtures'
/// current outputs, and what the case's setup gave at its start
/// (`remember`). `Err` is the Blocked sentence for a value still missing.
/// A step with none of our placeholders comes back as it is.
pub fn resolve_step(root: &Path, org: &str, project: &str, case_id: i32, step: &StepScript) -> Result<StepScript, String> {
    resolve_step_in(root, org, project, 0, case_id, step)
}

/// `resolve_step` for a step run in browser slot `slot`: the run tag a replay
/// kept is that slot's.
pub fn resolve_step_in(root: &Path, org: &str, project: &str, slot: u16, case_id: i32, step: &StepScript) -> Result<StepScript, String> {
    // The tag and prefix the case's replay issued, in a script that cleans up
    // performance cycles: `{{run.tag}}` and `{{seeder.cycle_prefix}}`.
    let step = &crate::seeder::case::fill_step(slot, case_id, step)?;
    let one = std::slice::from_ref(step);
    let filled = if refs(one).is_empty() {
        step.clone()
    } else {
        let (steps, fixtures) = fill_supervised(root, org, project, case_id, one)?;
        if let Some(why) = leftover(&steps, &fixtures, Some(start_again), &BTreeSet::new()) {
            return Err(why);
        }
        steps.into_iter().next().unwrap_or_else(|| step.clone())
    };
    if super::seen_check::has_data_placeholders(one) {
        // The areas are the saved script's: its own and those it returns to.
        let saved = super::store::load_script(root, case_id).ok().flatten();
        let area = saved.as_ref().and_then(|s| s.area_name());
        let area_steps = saved.as_ref().map_or(one, |s| s.steps.as_slice());
        // The steps before this one, filled in the same way, for what they
        // typed, picked and uploaded; as saved where a value is missing.
        let earlier: Vec<StepScript> =
            area_steps.iter().filter(|s| s.step_number < step.step_number).cloned().collect();
        let before = fill_supervised(root, org, project, case_id, &earlier).map_or(earlier, |(steps, _)| steps);
        check_filled_inputs(root, org, project, area, area_steps, &before, one, std::slice::from_ref(&filled))?;
    }
    Ok(filled)
}

/// `steps` with shared fixtures' current outputs and what case `case_id`'s
/// setup gave at its supervised start (`remember`) put in, and the
/// fixtures they name. A value still missing is left as written.
fn fill_supervised(
    root: &Path,
    org: &str,
    project: &str,
    case_id: i32,
    steps: &[StepScript],
) -> Result<(Vec<StepScript>, BTreeMap<String, FixtureValues>), String> {
    let fixtures = fixture_values(root, org, project, steps);
    let mut vars = fixture_vars(&fixtures);
    if let Some(given) = remembered(case_id) {
        for (output, v) in given {
            vars.insert(format!("setup.{output}"), v.clone());
        }
    }
    Ok((substitute_steps(steps, &vars)?, fixtures))
}

/// Said when a setup is asked to run where no browser is given for it.
pub const NO_SETUP_BROWSER: &str = "no browser is given for a setup here";

/// Browsers for a caller with none to give a setup: every open is refused
/// (`NO_SETUP_BROWSER`), so a setup fails there and its case is
/// Blocked rather than run without its draft.
pub struct NoBrowsers<D>(std::marker::PhantomData<D>);

impl<D> Default for NoBrowsers<D> {
    fn default() -> Self {
        NoBrowsers(std::marker::PhantomData)
    }
}

impl<D: crate::browser::cdp::Driver> Browsers for NoBrowsers<D> {
    type D = D;

    async fn open(&mut self) -> Result<D, String> {
        Err(NO_SETUP_BROWSER.to_string())
    }

    async fn close(&mut self, _d: D) {}
}

/// A case's setup as the script editor shows it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct SetupView {
    pub fixture_name: String,
    /// The Auto Test account the fixture runs as (a key, never a login).
    pub account: String,
    /// Each step as `<template name>: <params>`.
    pub steps: Vec<String>,
    /// What it makes, each as `<kind> <name>`.
    pub creates: Vec<String>,
}

/// One fixture step as the editor shows it: its template's title (or its
/// id, for a template that is not saved) and its params as written.
fn step_line(step: &crate::api_templates::fixture::FixtureStep, t: Option<&ApiTemplate>) -> String {
    let name = t.map_or(step.template.as_str(), |t| t.title.as_str());
    let params: Vec<String> = step.params.iter().map(|(k, v)| format!("{k} = {v}")).collect();
    if params.is_empty() {
        format!("{name}: no params")
    } else {
        format!("{name}: {}", params.join(", "))
    }
}

/// The editor's view of `script`'s setup, or `None` when it has none.
/// `Err` is the sentence for a setup whose fixture is not saved.
pub fn view(root: &Path, org: &str, project: &str, script: &CaseScript) -> Result<Option<SetupView>, String> {
    let Some(s) = &script.setup else { return Ok(None) };
    let now = current(root, org, project, s)?;
    let f = &now.fixture;
    Ok(Some(SetupView {
        fixture_name: f.name.clone(),
        account: f.account.clone(),
        steps: f.steps.iter().zip(&now.templates).map(|(step, t)| step_line(step, t.as_ref())).collect(),
        creates: f.creates.iter().map(|c| format!("{} {}", c.kind, c.name)).collect(),
    }))
}

/// Before a supervised setup signs in as `key`: when the supervised browser
/// is signed in as that account, its session is ended (the
/// `expire_session` action) and its lease let go, so the setup can sign in
/// as it. PeoplesHR keeps one session per user, so the setup's sign-in
/// would end it anyway. The case's own sign-in follows as usual. A browser
/// signed in as another account is left alone. Called only from
/// `prepare_case`'s `before_run`, once the setup will run.
pub async fn make_way<D: crate::browser::cdp::Driver>(
    d: &mut D,
    account: &mut Option<String>,
    lease: &mut super::lease::Held,
    key: &str,
    timing: &Timing,
) {
    if lease.account() != Some(key) && account.as_deref() != Some(key) {
        return;
    }
    let ended = crate::browser::actions::execute_with(d, &crate::browser::actions::Action::ExpireSession, timing).await;
    if !ended.ok {
        crate::applog::info(format!(
            "the Auto Test browser's session as {key} could not be ended before a setup; its lease is let go all the same"
        ));
    }
    *account = None;
    lease.let_go();
    crate::applog::info(format!("the Auto Test browser let go of {key} for a setup"));
}

/// The stop for a supervised start's setup: set by Close (`stop`), heard
/// between the setup's template steps. Each start clears it.
pub static CANCEL: AtomicBool = AtomicBool::new(false);

/// Ask a supervised start's setup that is running, if any, to stop.
pub fn stop() {
    CANCEL.store(true, Ordering::SeqCst);
}

/// The supervised start's part: case `case_id`'s fixtures prepared as an
/// unattended case's are, with what its setup gave kept for its steps
/// (`remember`); what an earlier start gave is let go first (`forget`).
/// `way` is `prepare_case`'s: where the supervised browser makes way
/// (`make_way`), only once a fixture will run. Close stops it between
/// template steps (`stop`). `Some` is the Blocked sentence. A case with no
/// script has nothing to prepare.
#[allow(clippy::too_many_arguments)]
pub async fn check_supervised<B: Browsers>(
    browsers: &mut B,
    root: &Path,
    org: &str,
    project: &str,
    case_id: i32,
    data: &CaseData<'_>,
    timing: &Timing,
    way: &mut impl MakeWay,
    limit: Duration,
    retry_pauses: &[Duration],
) -> Option<String> {
    forget(case_id);
    CANCEL.store(false, Ordering::SeqCst);
    let script = match super::store::load_script(root, case_id) {
        Ok(Some(s)) => s,
        Ok(None) => return None,
        Err(why) => return Some(why),
    };
    let prepared = prepare_case_within(
        browsers,
        root,
        org,
        project,
        &script,
        data,
        timing,
        &CANCEL,
        way,
        limit,
        retry_pauses,
        Clock::now_local(),
    )
    .await;
    match prepared {
        Ok(prepared) => {
            remember(case_id, prepared.setup_outputs);
            None
        }
        Err(why) => Some(why),
    }
}
