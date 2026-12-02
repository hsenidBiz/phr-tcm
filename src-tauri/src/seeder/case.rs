//! Scripts that opt in to cycle clean-up (`CaseScript::cleanup`): the two
//! placeholders they may use, the save gate, the tag a case run (or a replay)
//! issues before its steps, and the clean-up after them.
//!
//! The runner calls two functions, `prepare_case` once the case is signed in
//! and `finish_case` once its steps are over; everything else the feature
//! needs of a run lives here. A script without `cleanup` never reaches any
//! of it, so it makes no seeder call and reads no file.

use super::cleanup::clean_up_tag;
use super::client::SeederApi;
use super::session::{context_for_slot, open_api, trace_lock, SeederCx};
use super::trace::{load, save, trace_path, Leftover, Owner};
use crate::applog;
use crate::autorun::{CaseRecord, CaseScript, CleanupKind, StepRecord};
use crate::browser::actions::ActionOutcome;
use crate::browser::cdp::Driver;
use crate::modules::Module;
use serde_json::Value;
use std::collections::BTreeMap;

/// The placeholder for the tag a run issued: the end of a cycle's name.
pub const RUN_TAG: &str = "run.tag";
/// The placeholder for the site's cycle name prefix.
pub const CYCLE_PREFIX: &str = "seeder.cycle_prefix";

/// The start of the Blocked sentence of a case that cannot clean up: the
/// reason follows, its first letter lowered.
pub const CLEANS_UP: &str = "This case cleans up its performance cycles through the PMS seeder, and ";

/// The Blocked sentence while the module is locked: names no module.
pub const NOT_ON_THIS_MACHINE: &str = "This case needs a module that is not available on this machine.";

/// Said when a script uses the placeholders without opting in.
pub const PLACEHOLDERS_NEED_OPT_IN: &str =
    "{{run.tag}} and {{seeder.cycle_prefix}} work only in a script with cleanup pms_cycles.";

/// Said when a script opts in and never puts the tag in a name.
pub const OPT_IN_NEEDS_TAG: &str = "A script with cleanup pms_cycles must use {{run.tag}} in the cycle's name.";

/// Said by a component save that carries `cleanup`, or a run placeholder.
pub const COMPONENTS_REFUSE: &str =
    "A component cannot clean up performance cycles or use {{run.tag}} or {{seeder.cycle_prefix}}: they belong to a script that opts in with cleanup pms_cycles.";

/// Said when a supervised step needs a tag no replay has issued yet.
pub const NO_TAG_YET: &str =
    "{{run.tag}} has no value yet - replay the case to a step first, so it gets a tag, or start the case again";

/// Said when an opted-in case finds no environment to read.
const NO_ENVIRONMENT: &str = "no environment is selected yet.";

/// Said when the trace could not be saved, so no tag could be recorded.
const TRACE_UNSAVED: &str = "its record of cycles could not be saved - see Settings, Logs.";

/// Whether `name` (between the braces, trimmed) is one of the two run
/// placeholders.
pub fn is_run_placeholder(name: &str) -> bool {
    name == RUN_TAG || name == CYCLE_PREFIX
}

/// What a run knows to clean up with: the environment and its key, and who
/// the tag is issued to.
pub struct CaseSeeder {
    pub cx: SeederCx,
    pub owner: Owner,
}

/// The seeder of a case of unattended run `run`, or `None` while the module
/// is off or no environment can be read. Resolved only for a script that
/// opted in.
pub fn seeder_for_case(run: &str, case_id: i32) -> Option<Box<CaseSeeder>> {
    let cx = context_for_slot(0)?;
    Some(Box::new(CaseSeeder { cx, owner: Owner::CaseRun { run: run.to_string(), case_id } }))
}

/// The Blocked sentence for `why`, the seeder's own sentence.
pub fn blocked(why: &str) -> String {
    if why == crate::modules::NOT_AVAILABLE {
        return NOT_ON_THIS_MACHINE.to_string();
    }
    // The module's own name stays capitalised: it is a proper name.
    if why.starts_with(Module::Seeder.name()) {
        return format!("{CLEANS_UP}{why}");
    }
    let mut chars = why.chars();
    let lowered: String = match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    };
    format!("{CLEANS_UP}{lowered}")
}

/// Why a case that opted in has no seeder to use.
fn unavailable() -> String {
    if crate::modules::on(Module::Seeder) {
        blocked(NO_ENVIRONMENT)
    } else {
        blocked(&Module::Seeder.off_sentence())
    }
}

/// An issued tag, and what is needed to delete what carries it.
pub struct CaseCleanup {
    cx: SeederCx,
    tag: String,
    by: Owner,
}

impl CaseCleanup {
    pub fn tag(&self) -> &str {
        &self.tag
    }
}

/// What a case's start comes to (`start_case`). Boxed, so the run's own
/// frame stays as small as it was: a whole case's state is already near what
/// the stack holds.
pub enum Start {
    /// A stop was asked for: nothing was issued.
    Stopped,
    /// The seeder is not there: the runner's own line before step 1, a failed
    /// outcome that Blocks the case.
    Blocked(Box<StepRecord>),
    Ready(Box<Prepared>),
}

/// `prepare_case` for the runner: a stop asked for first (nothing is
/// issued), then the outcome as the line the case records.
pub async fn start_case<D: Driver>(d: &mut D, seeder: Option<&CaseSeeder>, script: &CaseScript, cancel: &std::sync::atomic::AtomicBool) -> Start {
    if cancel.load(std::sync::atomic::Ordering::SeqCst) {
        return Start::Stopped;
    }
    match prepare_case(d, seeder, script).await {
        Ok(prepared) => Start::Ready(Box::new(prepared)),
        Err(why) => Start::Blocked(Box::new(StepRecord {
            step_number: crate::autorun::replay::MODULE_STEP,
            outcomes: vec![ActionOutcome::failed(why)],
            screenshot: None,
            downloads: Vec::new(),
            tab: None,
            dialog: None,
            components: Vec::new(),
            duration_ms: None,
        })),
    }
}

/// The boxed future of `start_case`, made here so the (large) future is built
/// in this frame and not in the runner's. The type stays concrete, so the
/// future is `Send` whenever the driver's is.
pub fn start_boxed<'a, D: Driver + 'a>(
    d: &'a mut D,
    seeder: Option<&'a CaseSeeder>,
    script: &'a CaseScript,
    cancel: &'a std::sync::atomic::AtomicBool,
) -> std::pin::Pin<Box<impl std::future::Future<Output = Start> + 'a>> {
    Box::pin(start_case(d, seeder, script, cancel))
}

/// The boxed future of `finish_case`, for the same reason.
pub fn finish_boxed<'a, D: Driver + 'a>(
    d: &'a mut D,
    cleanup: Box<CaseCleanup>,
) -> std::pin::Pin<Box<impl std::future::Future<Output = Vec<String>> + 'a>> {
    Box::pin(finish_case(d, cleanup))
}

/// The boxed future of `prepare_case`, for the same reason.
pub fn prepare_boxed<'a, D: Driver + 'a>(
    d: &'a mut D,
    seeder: Option<&'a CaseSeeder>,
    script: &'a CaseScript,
) -> std::pin::Pin<Box<impl std::future::Future<Output = Result<Prepared, String>> + 'a>> {
    Box::pin(prepare_case(d, seeder, script))
}

/// A case ready to run: its script with the two placeholders filled in (the
/// saved script is never changed), and the clean-up its tag needs.
pub struct Prepared {
    pub script: CaseScript,
    pub cleanup: Box<CaseCleanup>,
    /// The site's cycle name prefix the placeholder took.
    pub prefix: String,
}

/// The values the two placeholders take.
fn run_vars(tag: &str, prefix: &str) -> BTreeMap<String, Value> {
    BTreeMap::from([
        (RUN_TAG.to_string(), Value::String(tag.to_string())),
        (CYCLE_PREFIX.to_string(), Value::String(prefix.to_string())),
    ])
}

/// For a script that opted in, signed in in `d`: check that the seeder is
/// there (module, test environment, key, health), issue a tag to
/// `seeder.owner` and fill the placeholders into a copy of the script. `Err`
/// is the Blocked sentence; nothing was issued then.
pub async fn prepare_case<D: Driver>(d: &mut D, seeder: Option<&CaseSeeder>, script: &CaseScript) -> Result<Prepared, String> {
    let Some(seeder) = seeder else { return Err(unavailable()) };
    let cx = &seeder.cx;
    let api = open_api(d, &cx.env, &*cx.store).await.map_err(|why| blocked(&why))?;
    let health = api.health().await.map_err(|e| blocked(&e.sentence()))?;
    let tag = {
        let _held = trace_lock().await;
        let file = trace_path(&cx.data_dir, &cx.env.id);
        let mut trace = load(&file);
        let tag = trace.issue(seeder.owner.clone(), crate::cache::now_ms());
        if let Err(e) = save(&file, &trace) {
            applog::warn(format!("PMS seeder trace could not be saved: {e}"));
            return Err(blocked(TRACE_UNSAVED));
        }
        tag
    };
    let vars = run_vars(&tag, &health.name_prefix);
    let steps = match crate::autorun::setup::substitute_steps(&script.steps, &vars) {
        Ok(steps) => steps,
        Err(why) => {
            // Nothing will run with this tag: close it, so it is not listed as never cleaned up.
            let _held = trace_lock().await;
            let file = trace_path(&cx.data_dir, &cx.env.id);
            let mut trace = load(&file);
            trace.close(&tag, crate::cache::now_ms());
            if let Err(e) = save(&file, &trace) {
                applog::warn(format!("PMS seeder trace could not be saved: {e}"));
            }
            return Err(blocked(&why));
        }
    };
    if let Owner::CaseRun { case_id, .. } = &seeder.owner {
        applog::info(format!("PMS seeder: case {case_id} has a tag for its cycles"));
    }
    Ok(Prepared {
        script: CaseScript { steps, ..script.clone() },
        cleanup: Box::new(CaseCleanup { cx: cx.clone(), tag, by: seeder.owner.clone() }),
        prefix: health.name_prefix,
    })
}

/// Delete what the tag made, while `d`'s cookies still work, and say what
/// happened, one line per cycle deleted and one per cycle (or listing) that
/// could not be. Never an error: a failure is the line and the trace's
/// leftover, with the tag closed so the Leftovers panel can reach it.
pub async fn finish_case<D: Driver>(d: &mut D, cleanup: Box<CaseCleanup>) -> Vec<String> {
    let CaseCleanup { cx, tag, by } = *cleanup;
    let tag_for_close = tag.clone();
    let _held = trace_lock().await;
    let file = trace_path(&cx.data_dir, &cx.env.id);
    let mut trace = load(&file);
    let now = crate::cache::now_ms();
    let mut said = Vec::new();
    match open_api(d, &cx.env, &*cx.store).await {
        Ok(api) => {
            let out = clean_up_tag(&api, &mut trace, &tag, by, now).await;
            for deletion in &out.deleted {
                said.push(format!("Deleted cycle {} ({} rows)", deletion.name, deletion.total_rows));
            }
            for left in &out.leftovers {
                said.push(left_line(left));
            }
            applog::info(format!(
                "PMS seeder clean-up for a case: {} cycle(s) deleted, {} left",
                out.deleted.len(),
                out.leftovers.len()
            ));
        }
        Err(why) => {
            let left = Leftover { cycle_id: None, name: String::new(), tag, reason: why, at_ms: now };
            said.push(left_line(&left));
            trace.leftovers.push(left);
            trace.trim();
            applog::warn("PMS seeder clean-up for a case could not start");
        }
    }
    // The case is over whatever came of the clean-up: close the tag, so a
    // cycle left behind shows in Find leftovers and can be deleted from there.
    trace.close(&tag_for_close, now);
    if let Err(e) = save(&file, &trace) {
        applog::warn(format!("PMS seeder trace could not be saved: {e}"));
    }
    said
}

/// A leftover as a journal line.
fn left_line(left: &Leftover) -> String {
    if left.name.is_empty() {
        format!("Could not delete this case's performance cycles: {}", left.reason)
    } else {
        format!("Could not delete cycle {}: {}", left.name, left.reason)
    }
}

/// The step number of the journal record a case gets when its script has no
/// clean-up step of its own.
pub const JOURNAL_STEP: i32 = -2;

/// Put the clean-up's lines on the case's record, where what a script's own
/// clean-up step did already goes (`CaseRecord::cleanup`, shown as
/// "Clean-up"). Every line is a passing outcome: the verdict, the reason and
/// the healer's list of failures read failed outcomes only, so a clean-up
/// that could not finish is a line to read, never a defect.
pub fn journal(record: &mut CaseRecord, lines: Vec<String>) {
    if lines.is_empty() {
        return;
    }
    let step = record.cleanup.get_or_insert_with(|| StepRecord {
        step_number: JOURNAL_STEP,
        outcomes: Vec::new(),
        screenshot: None,
        downloads: Vec::new(),
        tab: None,
        dialog: None,
        components: Vec::new(),
        duration_ms: None,
    });
    step.outcomes.extend(lines.into_iter().map(ActionOutcome::passed));
}

/// What a replay in one slot kept for its case's later steps: the tag, the
/// prefix, and where to look the tag up again to see it is still open.
#[derive(Clone)]
struct Kept {
    data_dir: std::path::PathBuf,
    env_id: String,
    tag: String,
    prefix: String,
}

/// Keep the tag and prefix a replay of `case_id` in `slot` issued, for the
/// steps that run after it (`fill_step`). Memory only, per slot and case.
pub fn remember(slot: u16, case_id: i32, data_dir: &std::path::Path, env_id: &str, tag: &str, prefix: &str) {
    use crate::cache::keys::{seeder_run, seeder_run_cases};
    let kept = Kept { data_dir: data_dir.to_path_buf(), env_id: env_id.to_string(), tag: tag.to_string(), prefix: prefix.to_string() };
    crate::cache::session_put(&seeder_run(slot, case_id), Some(kept));
    let mut cases =
        crate::cache::session_fresh::<Vec<i32>>(&seeder_run_cases(slot), crate::cache::keys::SEEDER_RUN_TTL).unwrap_or_default();
    if !cases.contains(&case_id) {
        cases.push(case_id);
    }
    crate::cache::session_put(&seeder_run_cases(slot), cases);
}

/// Keep what a replay's prepared case issued (`remember` with its own slot,
/// data folder and environment).
pub fn remember_prepared(case_id: i32, prepared: &Prepared) {
    let c = &prepared.cleanup;
    remember(c.cx.slot, case_id, &c.cx.data_dir, &c.cx.env.id, &c.tag, &prepared.prefix);
}

/// Let go of what an earlier replay of `case_id` in `slot` kept.
pub fn forget(slot: u16, case_id: i32) {
    crate::cache::session_put(&crate::cache::keys::seeder_run(slot, case_id), None::<Kept>);
}

/// Let go of everything `slot`'s replays kept: its browser's cycles have been
/// cleaned up, and the tags with them.
pub fn forget_slot(slot: u16) {
    use crate::cache::keys::seeder_run_cases;
    let cases =
        crate::cache::session_fresh::<Vec<i32>>(&seeder_run_cases(slot), crate::cache::keys::SEEDER_RUN_TTL).unwrap_or_default();
    for case_id in cases {
        forget(slot, case_id);
    }
    crate::cache::session_put(&seeder_run_cases(slot), Vec::<i32>::new());
}

/// What `slot` kept for `case_id`, as the two placeholders' values, only
/// while its tag is still open in the trace: a closed tag has been cleaned up,
/// and a cycle made with it afterwards would belong to nobody.
fn remembered(slot: u16, case_id: i32) -> Option<BTreeMap<String, Value>> {
    let kept = crate::cache::session_fresh::<Option<Kept>>(
        &crate::cache::keys::seeder_run(slot, case_id),
        crate::cache::keys::SEEDER_RUN_TTL,
    )??;
    let trace = load(&trace_path(&kept.data_dir, &kept.env_id));
    trace.open_tags().iter().any(|t| t.tag == kept.tag).then(|| run_vars(&kept.tag, &kept.prefix))
}

/// Every placeholder written in `v`'s strings.
fn placeholders_in(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.extend(crate::api_templates::exec::placeholders(s)),
        Value::Array(items) => items.iter().for_each(|i| placeholders_in(i, out)),
        Value::Object(map) => map.values().for_each(|i| placeholders_in(i, out)),
        _ => {}
    }
}

fn run_placeholders(script: &CaseScript) -> Vec<String> {
    let steps = crate::browser::actions::with_run_marks(|| serde_json::to_value(&script.steps).unwrap_or(Value::Null));
    let mut all = Vec::new();
    placeholders_in(&steps, &mut all);
    all.into_iter().filter(|p| is_run_placeholder(p)).collect()
}

/// A supervised step with the run placeholders filled in from what the
/// replay of `case_id` in `slot` kept, while its tag is still open. A step with none comes back as it is; one that
/// has them and no kept value is `Err(NO_TAG_YET)`.
pub fn fill_step(slot: u16, case_id: i32, step: &crate::autorun::StepScript) -> Result<crate::autorun::StepScript, String> {
    let value = crate::browser::actions::with_run_marks(|| serde_json::to_value(step).unwrap_or(Value::Null));
    let mut found = Vec::new();
    placeholders_in(&value, &mut found);
    if !found.iter().any(|p| is_run_placeholder(p)) {
        return Ok(step.clone());
    }
    let vars = remembered(slot, case_id).ok_or_else(|| NO_TAG_YET.to_string())?;
    let filled = crate::autorun::setup::substitute_steps(std::slice::from_ref(step), &vars)?;
    filled.into_iter().next().ok_or_else(|| NO_TAG_YET.to_string())
}

/// What one script's save must meet, as a bare sentence: with the module
/// on, a script that opts in or uses a placeholder is fit; the placeholders
/// appear only in a script that opted in; and a script that opted in puts
/// `{{run.tag}}` in a name. A plain script is fit whatever the module says.
pub fn check_saved(script: &CaseScript, module_on: bool, unlocked: bool) -> Result<(), String> {
    let used = run_placeholders(script);
    let opted_in = script.cleanup.contains(&CleanupKind::PmsCycles);
    if !opted_in && used.is_empty() {
        return Ok(());
    }
    if !module_on {
        return Err(Module::Seeder.off_sentence_for(unlocked));
    }
    if !opted_in {
        return Err(PLACEHOLDERS_NEED_OPT_IN.to_string());
    }
    if !used.iter().any(|p| p == RUN_TAG) {
        return Err(OPT_IN_NEEDS_TAG.to_string());
    }
    Ok(())
}

/// `check_saved` for every script of a save, the case named before its
/// sentence, against this process's module switch.
pub fn check_saved_all(scripts: &[CaseScript]) -> Result<(), String> {
    let (module_on, unlocked) = (crate::modules::on(Module::Seeder), crate::extras::unlocked());
    for s in scripts {
        check_saved(s, module_on, unlocked).map_err(|why| format!("case {}: {why}", s.case_id))?;
    }
    Ok(())
}

/// `check_component_for` against this process's module switch.
pub fn check_component(body: &Value) -> Result<(), String> {
    check_component_for(body, crate::modules::on(Module::Seeder), crate::extras::unlocked())
}

/// A component save's body: no `cleanup`, and no run placeholder in its
/// actions or inputs - those belong to a script. With the module off the
/// feature is not named: `cleanup` is an unknown field, and the placeholders
/// get the module's own off sentence.
pub fn check_component_for(body: &Value, module_on: bool, unlocked: bool) -> Result<(), String> {
    if body.get("cleanup").is_some_and(|c| !c.is_null()) {
        return Err(if module_on { COMPONENTS_REFUSE.to_string() } else { "unknown field `cleanup`".to_string() });
    }
    let mut all = Vec::new();
    placeholders_in(body, &mut all);
    if all.iter().any(|p| is_run_placeholder(p)) {
        return Err(if module_on { COMPONENTS_REFUSE.to_string() } else { Module::Seeder.off_sentence_for(unlocked) });
    }
    Ok(())
}
