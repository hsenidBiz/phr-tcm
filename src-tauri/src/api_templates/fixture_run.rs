//! Running a fixture: its templates in order, in ONE fresh browser signed
//! in ONCE as the fixture's account, under that account's lease - the
//! design doc's "Running a fixture" (section 1).
//!
//! Each step is an ordinary template run (`runner::run_in_session`) whose
//! values are the step's params with their placeholders filled in:
//! `{{steps.<n>.<output>}}` from an earlier step's outputs, `{{now:<format>}}`
//! from the run's start time in local time, and `{{prefix}}` from the active
//! environment's test name prefix. The run stops at the first failed step.
//!
//! Whatever the run made - even when a later step failed - goes into the
//! record of test-made drafts (`autorun::test_made`), so Clean up can find a
//! half-made draft too. A history row is written for every run that
//! starts, failed or not - one refused before it starts (another run holds
//! the slot, or there is no such fixture) writes none. Only a successful
//! run changes the fixture's current outputs.
//!
//! Nothing here formats a password, a cookie, a host or a query string:
//! the step reports are the runner's own sentences, and the app log gets
//! ids and names only.

use super::exec;
use super::fixture::{sent_ref, validate, Fixture, FixtureRun};
use super::fixture_store;
use super::here::{self, HereFailure, TrySource};
use super::runner::{
    account_lease, claim, open_session, open_session_signed_in, preflight, run_in_session, stopped_before_sign_in, Mode,
    RunReport, RunRequest, Session, API_TEMPLATE_BUSY, RETRY_PAUSES, RUN_LIMIT,
};
use super::{store as template_store, ApiTemplate, ParamType};
use crate::applog;
use crate::autorun::replay::Browsers;
use crate::autorun::test_made::{self, TestMade, PRESENT};
use crate::browser::cdp::Driver;
use crate::browser::timing::Timing;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// What a fixture run did.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct FixtureReport {
    pub ok: bool,
    /// The fixture's outputs - only when every step passed.
    #[specta(type = BTreeMap<String, specta_typescript::Unknown>)]
    pub outputs: BTreeMap<String, Value>,
    /// What the run made, as it was recorded as test-made.
    pub made: Vec<TestMade>,
    /// Each step's own report, in order, up to the one that stopped the run.
    pub steps: Vec<RunReport>,
    /// Why the run stopped: `step <n>: <that template's sentence>`, or the
    /// reason it could not start.
    pub failed: Option<String>,
    pub warnings: Vec<String>,
}

impl FixtureReport {
    /// The run in one sentence.
    pub fn message(&self) -> String {
        match &self.failed {
            Some(why) => why.clone(),
            None => format!("every step passed ({} steps)", self.steps.len()),
        }
    }
}

/// The warning of a run whose made things are not on the test-made list.
pub const NOT_RECORDED: &str = "what this run made could not be recorded as test-made - see Settings, Logs";

/// The warning for a made thing whose name does not start with the test
/// prefix: it is recorded all the same.
pub fn prefix_warning(kind: &str, name: &str) -> String {
    format!("{kind} {name} does not start with the test prefix, so Clean up will not find it")
}

/// The warning for a made thing recorded with no name: Clean up matches
/// names against the prefix, so it is recorded all the same but never
/// offered.
pub fn no_name_warning(kind: &str, id: &str) -> String {
    format!("{kind} {id} has no name, so Clean up will not find it")
}

/// Said when a fixture id is not saved for the project.
pub fn no_such_fixture(id: &str) -> String {
    format!("no fixture called \"{id}\" is saved for this project")
}

/// The run's start time, in local time, as `{{now:<format>}}` writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl Clock {
    pub fn now_local() -> Self {
        use chrono::{Datelike, Timelike};
        let t = chrono::Local::now();
        Clock { year: t.year(), month: t.month(), day: t.day(), hour: t.hour(), minute: t.minute(), second: t.second() }
    }
}

/// `format` with `yyyy MM dd HH mm ss` replaced by the clock's year, month,
/// day, hour (24-hour), minute and second; every other character as it is.
pub fn format_now(clock: &Clock, format: &str) -> String {
    let mut out = String::new();
    let mut rest = format;
    while let Some(c) = rest.chars().next() {
        let token = [
            ("yyyy", format!("{:04}", clock.year)),
            ("MM", format!("{:02}", clock.month)),
            ("dd", format!("{:02}", clock.day)),
            ("HH", format!("{:02}", clock.hour)),
            ("mm", format!("{:02}", clock.minute)),
            ("ss", format!("{:02}", clock.second)),
        ]
        .into_iter()
        .find(|(t, _)| rest.starts_with(t));
        match token {
            Some((t, text)) => {
                out.push_str(&text);
                rest = &rest[t.len()..];
            }
            None => {
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    out
}

/// A JSON value as text: a string without its quotes.
fn plain(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// A value that is text where the template's param wants a number, a
/// boolean or a list: a fixture's params are text, so `"5"` for a number
/// param is read as the number 5. Anything that does not read as the
/// wanted type is left as it is, for the run's own check to name.
fn typed(t: &ApiTemplate, name: &str, v: Value) -> Value {
    let Some(kind) = t.params.iter().find(|p| p.name == name).map(|p| p.kind) else { return v };
    let Value::String(s) = &v else { return v };
    let fits: fn(&Value) -> bool = match kind {
        ParamType::Number => Value::is_number,
        ParamType::Boolean => Value::is_boolean,
        ParamType::List => Value::is_array,
        ParamType::String | ParamType::Date => return v,
    };
    match serde_json::from_str::<Value>(s.trim()) {
        Ok(parsed) if fits(&parsed) => parsed,
        _ => v,
    }
}

/// Every `{{...}}` in `raw`, with its inner text as written.
fn inner_texts(raw: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = raw;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else { break };
        out.push(&after[..end]);
        rest = &after[end + 2..];
    }
    out
}

/// Step `n`'s values: its params with every placeholder filled in from
/// `vars` (earlier steps' outputs and the prefix) and the clock. A fixture
/// placeholder with no value - `{{steps.<m>.<output>}}` an earlier step
/// did not give, and so on - is refused rather than sent to the
/// application as text: `step <n>: {{<placeholder>}} has no value - the
/// step that should give it did not`, the placeholder as written.
pub fn step_values(
    n: usize,
    t: &ApiTemplate,
    params: &BTreeMap<String, String>,
    vars: &BTreeMap<String, Value>,
    clock: &Clock,
) -> Result<serde_json::Map<String, Value>, String> {
    let mut values = serde_json::Map::new();
    for (name, raw) in params {
        let mut here = vars.clone();
        for p in exec::placeholders(raw) {
            if let Some(format) = p.strip_prefix("now:") {
                here.insert(p.clone(), Value::String(format_now(clock, format)));
            }
        }
        for inner in inner_texts(raw) {
            let p = inner.trim();
            let ours = p.starts_with("steps.") || p.starts_with("now:") || p == "prefix";
            if ours && !here.contains_key(p) {
                return Err(format!("step {n}: {{{{{inner}}}}} has no value - the step that should give it did not"));
            }
        }
        let v = exec::substitute(&Value::String(raw.clone()), &here);
        values.insert(name.clone(), typed(t, name, v));
    }
    Ok(values)
}

/// Step `n`'s run request, from `step_values`.
#[allow(clippy::too_many_arguments)]
fn step_request(
    n: usize,
    org: &str,
    project: &str,
    account: &str,
    t: &ApiTemplate,
    params: &BTreeMap<String, String>,
    vars: &BTreeMap<String, Value>,
    clock: &Clock,
) -> Result<RunRequest, String> {
    Ok(RunRequest {
        org: org.to_string(),
        project: project.to_string(),
        account: account.to_string(),
        values: step_values(n, t, params, vars, clock)?,
        mode: Mode::Run,
        template: t.clone(),
        step_limit: None,
        keep: Default::default(),
    })
}

/// The value a whole `{{steps.<n>.<output>}}` stands for, if it was captured.
fn resolve(placeholder: &str, vars: &BTreeMap<String, Value>) -> Option<Value> {
    let names = exec::placeholders(placeholder);
    match names.as_slice() {
        [one] => vars.get(one).cloned(),
        _ => None,
    }
}

/// The value an output or a `creates` name stands for: a whole
/// `{{steps.<n>.<output>}}` a step captured, or the text a step SENT for a
/// param (`fixture::sent_ref`, read from that step's own params when
/// `step` is given), as the run recorded it under `steps.<n>.params.<param>`.
fn resolve_value(f: &Fixture, value: &str, vars: &BTreeMap<String, Value>, step: Option<usize>) -> Option<Value> {
    if let Some(v) = resolve(value, vars) {
        return Some(v);
    }
    let (m, param) = sent_ref(f, value, step)?;
    vars.get(&format!("steps.{m}.params.{param}")).cloned()
}

/// Said when a stop (`cancel`) ended a fixture run between its steps.
pub const RUN_STOPPED: &str = "the run was stopped";

/// What a run checks before its lease and its browser: the save rules
/// again, every step's template, and step 1's values and preflight.
struct Start {
    templates: Vec<ApiTemplate>,
    first: RunRequest,
}

/// A run that could not start. `counts` is whether it says anything about
/// whether the fixture works on this environment: a step-1 preflight (a
/// missing account) does; a fixture that does not validate, a template that
/// is gone or never proven, or a placeholder with no value does not.
/// `templates` is the fixture's full set of step templates when `counts`.
#[derive(Debug, Clone, PartialEq)]
pub struct Refused {
    pub step: Option<usize>,
    pub why: String,
    pub counts: bool,
    pub templates: Vec<ApiTemplate>,
}

impl Refused {
    fn uncounted(step: Option<usize>, why: String) -> Self {
        Refused { step, why, counts: false, templates: vec![] }
    }
}

/// The checks before the lease and the browser. A template may have been
/// replaced, re-proven as a delete, or removed since the fixture was
/// saved; with `fixed`, the templates are the ones given (a setup's, as
/// they were read with its fixture), never read from disk again. Step 1's values
/// can only use the prefix and the clock, so it is checked here too, and
/// nothing is opened for a run that cannot start. `Err` is the step (if
/// one), the sentence and whether it counts against the fixture.
fn start(
    root: &Path,
    org: &str,
    project: &str,
    f: &Fixture,
    prefix: &str,
    clock: &Clock,
    fixed: Option<&[Option<ApiTemplate>]>,
) -> Result<Start, Refused> {
    let lookup = |id: &str| match fixed {
        Some(given) => given.iter().flatten().find(|t| t.id == id).cloned(),
        None => template_store::load(root, org, project, id).ok().flatten(),
    };
    let flows = |id: &str| super::flow_store::load(root, org, project, id).ok().flatten();
    validate(f, &lookup, &flows).map_err(|problems| Refused::uncounted(None, problems.join("; ")))?;
    let mut templates = Vec::with_capacity(f.steps.len());
    for (i, step) in f.steps.iter().enumerate() {
        match lookup(&step.template) {
            Some(t) => templates.push(t),
            // `validate` has just found it; gone in between is "not proven".
            None => {
                return Err(Refused::uncounted(Some(i + 1), format!("step {}: template {} is not proven", i + 1, step.template)))
            }
        }
    }
    let vars = BTreeMap::from([("prefix".to_string(), Value::String(prefix.to_string()))]);
    let first = step_request(1, org, project, &f.account, &templates[0], &f.steps[0].params, &vars, clock)
        .map_err(|why| Refused::uncounted(Some(1), why))?;
    preflight(root, &first, None).map_err(|problems| Refused {
        step: Some(1),
        why: format!("step 1: {}", problems.join("; ")),
        counts: true,
        templates: templates.clone(),
    })?;
    Ok(Start { templates, first })
}

/// Whether `f` would start now - the checks a run makes before its lease
/// and its browser (`start`), with `fixed` templates as `run_fixture_for`
/// takes them - without starting it. `Err` is the sentence the run would
/// stop with, and whether it counts against the fixture (`Refused`).
pub fn ready_to_run(
    root: &Path,
    org: &str,
    project: &str,
    f: &Fixture,
    fixed: Option<&[Option<ApiTemplate>]>,
) -> Result<(), Refused> {
    let env = crate::environments::active(root).map_err(|e| {
        applog::warn(format!("fixture {}: the active environment could not be read: {e}", f.id));
        Refused::uncounted(None, "the active environment could not be read - see Settings, Logs".to_string())
    })?;
    start(root, org, project, f, &env.test_prefix, &Clock::now_local(), fixed).map(|_| ())
}

/// What the steps did: each step's report, why the run stopped (with the
/// step, when a step stopped it), and every value a later step, an output
/// or a `creates` entry may read, under `steps.<n>.<output>`.
struct Ran {
    steps: Vec<RunReport>,
    failed: Option<(Option<usize>, String)>,
    vars: BTreeMap<String, Value>,
    /// The templates the steps use, in step order: the full set once the
    /// run could start, empty before that.
    templates: Vec<ApiTemplate>,
    /// The run was refused before it ran and says nothing about whether the
    /// fixture works here: no state is recorded for it.
    refused: bool,
}

/// What `run_steps` and `run_steps_in` share before a browser is involved:
/// the run's start state, the templates and the first request. `Err` is the
/// finished `Ran` of a run that is refused or already stopped.
#[allow(clippy::too_many_arguments)]
fn begin(
    root: &Path,
    org: &str,
    project: &str,
    f: &Fixture,
    prefix: &str,
    clock: &Clock,
    fixed: Option<&[Option<ApiTemplate>]>,
    cancel: Option<&AtomicBool>,
) -> Result<(Vec<ApiTemplate>, RunRequest, Ran), Ran> {
    let mut ran = Ran { steps: vec![], failed: None, vars: BTreeMap::new(), templates: vec![], refused: false };
    ran.vars.insert("prefix".to_string(), Value::String(prefix.to_string()));
    let Start { templates, first } = match start(root, org, project, f, prefix, clock, fixed) {
        Ok(s) => s,
        Err(refusal) => {
            ran.failed = Some((refusal.step, refusal.why));
            ran.refused = !refusal.counts;
            ran.templates = refusal.templates;
            return Err(ran);
        }
    };
    ran.templates = templates.clone();
    if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
        ran.failed = Some((Some(1), RUN_STOPPED.to_string()));
        return Err(ran);
    }
    Ok((templates, first, ran))
}

/// Waits for `work` unless a stop is asked for first: `None` then, with
/// `work` dropped.
async fn unless_stopped<T>(cancel: Option<&AtomicBool>, work: impl std::future::Future<Output = T>) -> Option<T> {
    let Some(cancel) = cancel else { return Some(work.await) };
    let stop = async {
        while !cancel.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    tokio::select! {
        biased;
        () = stop => None,
        done = work => Some(done),
    }
}

/// Every step of `f`, in one browser signed in once. `prefix` stands for
/// `{{prefix}}`. A stop ends the wait for the account, and is heard again
/// before the browser opens and before the sign-in.
#[allow(clippy::too_many_arguments)]
async fn run_steps<B: Browsers>(
    browsers: &mut B,
    root: &Path,
    org: &str,
    project: &str,
    f: &Fixture,
    prefix: &str,
    timing: &Timing,
    limit: Duration,
    retry_pauses: &[Duration],
    clock: &Clock,
    fixed: Option<&[Option<ApiTemplate>]>,
    cancel: Option<&AtomicBool>,
) -> Ran {
    let (templates, first, mut ran) = match begin(root, org, project, f, prefix, clock, fixed, cancel) {
        Ok(x) => x,
        Err(ran) => return ran,
    };

    let stopped = || cancel.is_some_and(|c| c.load(Ordering::SeqCst));
    // One lease for the whole run, held until the browser is closed.
    let waited = unless_stopped(cancel, account_lease(root, &f.account, timing)).await;
    let Some(lease) = waited.filter(|_| !stopped()) else {
        ran.failed = Some((Some(1), RUN_STOPPED.to_string()));
        return ran;
    };
    let _lease = match lease {
        Ok(l) => l,
        Err(why) => {
            let report = stopped_before_sign_in(&first, false, why);
            ran.failed = Some((Some(1), format!("step 1: {}", report.message())));
            // Never reached the site: says nothing about the fixture here.
            ran.refused = report.unreached;
            ran.steps.push(report);
            return ran;
        }
    };
    let mut d = match browsers.open().await {
        Ok(d) => d,
        Err(why) => {
            let report = stopped_before_sign_in(&first, true, why);
            ran.failed = Some((Some(1), format!("step 1: {}", report.message())));
            // Never reached the site: says nothing about the fixture here.
            ran.refused = report.unreached;
            ran.steps.push(report);
            return ran;
        }
    };

    if stopped() {
        ran.failed = Some((Some(1), RUN_STOPPED.to_string()));
        browsers.close(d).await;
        return ran;
    }
    let session = open_session(&mut d, root, &first, timing, limit).await;
    run_template_steps(&mut d, root, org, project, f, timing, limit, retry_pauses, clock, cancel, &templates, &first, session, &mut ran)
        .await;
    d.set_deadline(None);
    browsers.close(d).await;
    ran
}

/// `run_steps` in a browser the caller already signed in as the fixture's
/// account and holds the account's lease for (an Auto Test run's kept
/// browser): no lease, no browser opened or closed, no sign-in.
#[allow(clippy::too_many_arguments)]
async fn run_steps_in<D: Driver>(
    d: &mut D,
    root: &Path,
    org: &str,
    project: &str,
    f: &Fixture,
    prefix: &str,
    timing: &Timing,
    limit: Duration,
    retry_pauses: &[Duration],
    clock: &Clock,
    fixed: Option<&[Option<ApiTemplate>]>,
    cancel: Option<&AtomicBool>,
) -> Ran {
    let (templates, first, mut ran) = match begin(root, org, project, f, prefix, clock, fixed, cancel) {
        Ok(x) => x,
        Err(ran) => return ran,
    };
    let session = open_session_signed_in(root, &first);
    run_template_steps(d, root, org, project, f, timing, limit, retry_pauses, clock, cancel, &templates, &first, session, &mut ran)
        .await;
    d.set_deadline(None);
    ran
}

/// The steps of `f`, one after the other, in the browser `d` that `session`
/// came from (`Err`: it never signed in, and that is the run's first step).
#[allow(clippy::too_many_arguments)]
async fn run_template_steps<D: Driver>(
    d: &mut D,
    root: &Path,
    org: &str,
    project: &str,
    f: &Fixture,
    timing: &Timing,
    limit: Duration,
    retry_pauses: &[Duration],
    clock: &Clock,
    cancel: Option<&AtomicBool>,
    templates: &[ApiTemplate],
    first: &RunRequest,
    session: Result<Session, RunReport>,
    ran: &mut Ran,
) {
    let stopped = || cancel.is_some_and(|c| c.load(Ordering::SeqCst));
    // The 3-minute run limit (`limit`) applies to each template step on its
    // own - and to the sign-in before them - never to the whole fixture: a
    // fixture of several templates may well take longer than one run may.
    match session {
        Err(report) => {
            ran.failed = Some((Some(1), format!("step 1: {}", report.message())));
            ran.steps.push(report);
        }
        Ok(session) => {
            for (i, (step, t)) in f.steps.iter().zip(templates).enumerate() {
                let n = i + 1;
                // A stop is heard between template steps: a step already
                // sent runs to its own end.
                if stopped() {
                    ran.failed = Some((Some(n), RUN_STOPPED.to_string()));
                    break;
                }
                let req = if n == 1 {
                    first.clone()
                } else {
                    // Nothing is sent for a step with a placeholder that
                    // has no value: the run stops here, as at a failed step.
                    let req = match step_request(n, org, project, &f.account, t, &step.params, &ran.vars, clock) {
                        Ok(r) => r,
                        Err(why) => {
                            ran.failed = Some((Some(n), why));
                            break;
                        }
                    };
                    if let Err(problems) = preflight(root, &req, None) {
                        ran.failed = Some((Some(n), format!("step {n}: {}", problems.join("; "))));
                        break;
                    }
                    req
                };
                // What this step sends, as text, for an output or a
                // `creates` name that names it (`fixture::sent_ref`): kept
                // before the step runs, so a step that fails after making
                // something still names it.
                for (name, v) in &req.values {
                    ran.vars.insert(format!("steps.{n}.params.{name}"), Value::String(plain(v)));
                }
                let report = run_in_session(d, root, &req, timing, &session, limit, retry_pauses).await;
                if report.ok {
                    for (name, v) in &report.outputs {
                        ran.vars.insert(format!("steps.{n}.{name}"), v.clone());
                    }
                    ran.steps.push(report);
                    continue;
                }
                // What a failed step had captured under a declared output's
                // name is still what it made.
                for name in &t.outputs {
                    if let Some(v) = report.created.get(name) {
                        ran.vars.insert(format!("steps.{n}.{name}"), v.clone());
                    }
                }
                let why = if stopped() { RUN_STOPPED.to_string() } else { format!("step {n}: {}", report.message()) };
                ran.failed = Some((Some(n), why));
                ran.steps.push(report);
                break;
            }
        }
    }
}

/// Runs `f` and records what it made and the run itself (see the module
/// comment), with the per-step limit, the retry pauses and the clock given -
/// the way a test reaches a short pause or a known date. The caller holds
/// the one-at-a-time template slot (`run_saved` takes it).
#[allow(clippy::too_many_arguments)]
pub async fn run_fixture_within<B: Browsers>(
    browsers: &mut B,
    root: &Path,
    org: &str,
    project: &str,
    f: &Fixture,
    timing: &Timing,
    limit: Duration,
    retry_pauses: &[Duration],
    clock: Clock,
) -> FixtureReport {
    run_fixture_for(browsers, root, org, project, f, timing, limit, retry_pauses, clock, None, None, None, TrySource::Plain)
        .await
}

/// `run_fixture_within` for case `case_id`'s setup (`autorun::setup`):
/// what the run makes is recorded as test-made with that case's id. With
/// `fixed`, the steps run these templates (one per step, `None` for one
/// not saved) rather than reading them from disk again, so a setup runs
/// exactly what was read when its case started. `cancel` stops the run
/// between template steps with `RUN_STOPPED`; what it made by then is
/// still recorded. A run that started and was not stopped confirms the
/// fixture here or records its failure (`here::note_fixture_run`); `source`
/// is who ran it (the retry rule).
#[allow(clippy::too_many_arguments)]
pub async fn run_fixture_for<B: Browsers>(
    browsers: &mut B,
    root: &Path,
    org: &str,
    project: &str,
    f: &Fixture,
    timing: &Timing,
    limit: Duration,
    retry_pauses: &[Duration],
    clock: Clock,
    case_id: Option<i32>,
    fixed: Option<&[Option<ApiTemplate>]>,
    cancel: Option<&AtomicBool>,
    source: TrySource,
) -> FixtureReport {
    let began = Began::now();
    let ran = match active_env(root, f) {
        Some(env) => {
            let ran =
                run_steps(browsers, root, org, project, f, &env.test_prefix, timing, limit, retry_pauses, &clock, fixed, cancel)
                    .await;
            Some((env, ran))
        }
        None => None,
    };
    record_run(root, org, project, f, case_id, source, began, ran)
}

/// `run_fixture_for` in a browser the caller already signed in as the
/// fixture's account (`run_steps_in`): it takes no account lease and opens,
/// signs in and closes no browser. The caller holds the one-at-a-time
/// template slot, as for `run_fixture_for`.
#[allow(clippy::too_many_arguments)]
pub async fn run_fixture_in<D: Driver>(
    d: &mut D,
    root: &Path,
    org: &str,
    project: &str,
    f: &Fixture,
    timing: &Timing,
    limit: Duration,
    retry_pauses: &[Duration],
    clock: Clock,
    case_id: Option<i32>,
    fixed: Option<&[Option<ApiTemplate>]>,
    cancel: Option<&AtomicBool>,
    source: TrySource,
) -> FixtureReport {
    let began = Began::now();
    let ran = match active_env(root, f) {
        Some(env) => {
            let ran = run_steps_in(d, root, org, project, f, &env.test_prefix, timing, limit, retry_pauses, &clock, fixed, cancel)
                .await;
            Some((env, ran))
        }
        None => None,
    };
    record_run(root, org, project, f, case_id, source, began, ran)
}

/// The active environment a run of `f` is recorded against; `None` (and a
/// warning in the app log) when it could not be read.
fn active_env(root: &Path, f: &Fixture) -> Option<crate::environments::Environment> {
    match crate::environments::active(root) {
        Ok(env) => Some(env),
        Err(e) => {
            applog::warn(format!("fixture {}: the active environment could not be read: {e}", f.id));
            None
        }
    }
}

/// When a fixture run began, and its id.
struct Began {
    at: String,
    created_at: String,
    run_id: String,
}

impl Began {
    fn now() -> Self {
        Began { at: applog::stamp(), created_at: applog::iso_stamp(), run_id: crate::autorun::store::new_run_id() }
    }
}

/// What a fixture run's steps did, recorded: its outputs, what it made as
/// test-made, its history row and its state here. `ran` is `None` when the
/// active environment could not be read.
#[allow(clippy::too_many_arguments)]
fn record_run(
    root: &Path,
    org: &str,
    project: &str,
    f: &Fixture,
    case_id: Option<i32>,
    source: TrySource,
    began: Began,
    ran: Option<(crate::environments::Environment, Ran)>,
) -> FixtureReport {
    let Began { at, created_at, run_id } = began;
    let (env, ran) = match ran {
        Some(x) => x,
        None => {
            let failed = "the active environment could not be read - see Settings, Logs".to_string();
            let report = FixtureReport {
                ok: false,
                outputs: BTreeMap::new(),
                made: vec![],
                steps: vec![],
                failed: Some(failed),
                warnings: vec![],
            };
            append(root, org, project, f, &at, &report, None);
            return report;
        }
    };

    let ok = ran.failed.is_none();
    let outputs: BTreeMap<String, Value> = if ok {
        f.outputs.iter().filter_map(|(name, p)| resolve_value(f, p, &ran.vars, None).map(|v| (name.clone(), v))).collect()
    } else {
        BTreeMap::new()
    };

    let mut made = Vec::new();
    let mut warnings = Vec::new();
    for c in &f.creates {
        let Some(id) = resolve(&c.id, &ran.vars).map(|v| plain(&v)).filter(|id| !id.trim().is_empty()) else {
            applog::info(format!(
                "fixture {}: run {run_id}: no {} id was captured, so that {} is not recorded as test-made",
                f.id, c.kind, c.kind
            ));
            continue;
        };
        // A sent name is read from the step that captured the id.
        let id_step = exec::placeholders(&c.id).first().and_then(|p| {
            let rest = p.strip_prefix("steps.")?;
            rest.split_once('.')?.0.parse::<usize>().ok()
        });
        let name = match resolve_value(f, &c.name, &ran.vars, id_step) {
            Some(v) => plain(&v),
            None => {
                applog::info(format!(
                    "fixture {}: run {run_id}: {} {id} was made but no name was captured for it",
                    f.id, c.kind
                ));
                String::new()
            }
        };
        // Compared as Clean up compares it: case ignored.
        if name.is_empty() {
            warnings.push(no_name_warning(&c.kind, &id));
        } else if !name.to_lowercase().starts_with(&env.test_prefix.trim().to_lowercase()) {
            warnings.push(prefix_warning(&c.kind, &name));
        }
        made.push(TestMade {
            environment: env.id.clone(),
            kind: c.kind.clone(),
            id,
            name,
            created_at: created_at.clone(),
            fixture: f.id.clone(),
            run_id: run_id.clone(),
            case_id,
            status: PRESENT.to_string(),
        });
    }
    if let Err(e) = test_made::record(root, &made) {
        applog::warn(format!("fixture {}: run {run_id}: what it made could not be recorded as test-made: {e}", f.id));
        warnings.push(NOT_RECORDED.to_string());
    }

    let (refused, templates) = (ran.refused, ran.templates);
    let (failed_step, failed) = match ran.failed {
        Some((step, why)) => (step, Some(why)),
        None => (None, None),
    };
    let report = FixtureReport { ok, outputs, made, steps: ran.steps, failed, warnings };
    append(root, org, project, f, &at, &report, failed_step);
    if !refused && report.failed.as_deref() != Some(RUN_STOPPED) {
        let failure = HereFailure { at: at.clone(), step: failed_step.map(|n| format!("step {n}")), detail: report.failed.clone(), reason: None };
        here::note_fixture_run(root, org, project, f, &templates, report.ok, Some(failure), source);
    }
    match failed_step {
        _ if report.ok => applog::info(format!(
            "fixture {}: run {run_id} ok, {} steps, {} made",
            f.id,
            report.steps.len(),
            report.made.len()
        )),
        Some(n) => applog::info(format!("fixture {}: run {run_id} failed at step {n}, {} made", f.id, report.made.len())),
        None => applog::info(format!("fixture {}: run {run_id} did not start", f.id)),
    }
    report
}

/// Adds the run to the fixture's history. A history that cannot be written
/// is logged; the run itself stands.
fn append(root: &Path, org: &str, project: &str, f: &Fixture, at: &str, report: &FixtureReport, failed_step: Option<usize>) {
    let run = FixtureRun {
        at: at.to_string(),
        ok: report.ok,
        failed_step: failed_step.and_then(|n| u32::try_from(n).ok()),
        detail: report.failed.clone(),
        outputs: report.outputs.clone(),
    };
    if let Err(e) = fixture_store::append_run(root, org, project, &f.id, run) {
        applog::warn(format!("fixture {}: the run could not be added to its history: {e}", f.id));
    }
}

/// Why a saved fixture did not run at all.
#[derive(Debug, Clone, PartialEq)]
pub enum NotRun {
    /// Another template or fixture run holds the slot.
    Busy,
    /// No such fixture, or its file does not read.
    Refused(String),
}

impl std::fmt::Display for NotRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotRun::Busy => write!(f, "{API_TEMPLATE_BUSY}"),
            NotRun::Refused(why) => write!(f, "{why}"),
        }
    }
}

/// Runs the saved fixture `id` - Run and Rebuild alike - holding the
/// one-at-a-time template slot for the whole run, so no other template run
/// and no environment switch can come between its steps. `may_run` is
/// asked once the slot is held: an assistant's call checks there that what
/// allowed it still holds (`ai_bridge::still_allowed`).
pub async fn run_saved<B: Browsers>(
    browsers: &mut B,
    root: &Path,
    org: &str,
    project: &str,
    id: &str,
    timing: &Timing,
    may_run: impl FnOnce() -> Result<(), String>,
    source: TrySource,
) -> Result<FixtureReport, NotRun> {
    let Some(_claim) = claim() else {
        return Err(NotRun::Busy);
    };
    may_run().map_err(NotRun::Refused)?;
    let f = fixture_store::load(root, org, project, id)
        .map_err(NotRun::Refused)?
        .ok_or_else(|| NotRun::Refused(no_such_fixture(id)))?;
    Ok(run_fixture_for(
        browsers,
        root,
        org,
        project,
        &f,
        timing,
        RUN_LIMIT,
        &RETRY_PAUSES,
        Clock::now_local(),
        None,
        None,
        None,
        source,
    )
    .await)
}
