//! `needs_records`: the kept records a script relies on and did not make.
//!
//! A script names each one by a saved setup (`setups`) whose database find
//! rule looks for it. Before the case signs in, the run asks that rule
//! (read only, through the active environment's database); a record that is
//! not there makes the case Blocked with one sentence saying what is
//! missing and which setup builds it, instead of failing halfway through
//! the steps. They follow the Database Access module as preconditions do:
//! while it is off nothing is asked and the case goes on, saying so.
//!
//! Every save path validates the declaration through `check_saved`: a name
//! that is not a saved setup, or a setup with no database find rule, is
//! refused. A script that relies on a record without declaring it is never
//! refused; the assistant's save adds a note
//! (`preconditions::undeclared_record_note`).
//!
//! No sentence here carries SQL, a server name or a connection detail.

use super::preconditions::{PreconditionCheck, PreconditionDb};
use super::setup_find::{find_in_database, DbOutcome, FoundRecord, RowSource};
use super::setups::{self, SetupFile};
use super::{CaseScript, NeededRecord};
use crate::api_templates::gate::StageDb;
use std::collections::BTreeMap;
use std::path::Path;

/// Said on the case, never blocking, when the Database Access module is off
/// and its records could not be asked.
pub const NOT_CHECKED: &str = "records not checked: database read access is off";

/// Said when a case declares needed records and no database is chosen.
pub const NEED_DB: &str = "records need a database chosen on the AI Bridge tab";

/// The Blocked sentence for a database that could not be reached.
pub const DID_NOT_ANSWER: &str = "the case's needed records could not be checked: the database did not answer";

/// The records found for one case, for its steps' `{{record.<setup>.<field>}}`
/// placeholders (`setup::resolve`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecordValues {
    /// By `nav::module_key` of the setup's name.
    pub values: BTreeMap<String, FoundRecord>,
}

impl RecordValues {
    pub fn insert(&mut self, setup: &str, record: FoundRecord) {
        self.values.insert(super::nav::module_key(setup), record);
    }

    pub fn get(&self, setup: &str) -> Option<&FoundRecord> {
        self.values.get(&super::nav::module_key(setup))
    }
}

/// What one run remembers about the database: once a check could not reach
/// it, every later case that declares needed records is Blocked at once
/// instead of waiting for the same failure. One per run, dropped with it.
#[derive(Debug, Default)]
pub struct RunMemory {
    unanswered: std::sync::atomic::AtomicBool,
    /// By `nav::module_key` of a setup's name: what this run's one build of
    /// it came to (`needs_build`). Only ever locked inside `build_of` and
    /// `note_build`, never across an await.
    builds: std::sync::Mutex<BTreeMap<String, Build>>,
    /// By a shared fixture's id: what this run's one build of it came to
    /// (`setup`). Apart from `builds`: a fixture's id and a setup's name may
    /// read the same. Locked as `builds` is.
    fixtures: std::sync::Mutex<BTreeMap<String, Build>>,
}

/// What a run's one build of a setup's record, or of a shared fixture, came
/// to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Build {
    Built,
    /// The Blocked sentence, said again to every later case that needs it.
    Failed(String),
}

impl RunMemory {
    pub(crate) fn build_of(&self, key: &str) -> Option<Build> {
        self.builds.lock().unwrap_or_else(|e| e.into_inner()).get(key).cloned()
    }
    pub(crate) fn note_build(&self, key: String, build: Build) {
        self.builds.lock().unwrap_or_else(|e| e.into_inner()).insert(key, build);
    }
    pub(crate) fn fixture_build_of(&self, id: &str) -> Option<Build> {
        self.fixtures.lock().unwrap_or_else(|e| e.into_inner()).get(id).cloned()
    }
    pub(crate) fn note_fixture_build(&self, id: String, build: Build) {
        self.fixtures.lock().unwrap_or_else(|e| e.into_inner()).insert(id, build);
    }
    pub(crate) fn is_unanswered(&self) -> bool {
        self.unanswered.load(std::sync::atomic::Ordering::SeqCst)
    }
    pub(crate) fn note_unanswered(&self) {
        self.unanswered.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

/// What asking for a case's needed records decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NeedsOutcome {
    /// Every record is there.
    Met,
    /// The Blocked sentence: a record is not there, or could not be looked for.
    Missing(String),
    /// Nothing was asked (`NOT_CHECKED`); the case goes on.
    NotChecked(String),
    /// The database could not be reached (`DID_NOT_ANSWER`): blocks the case,
    /// and the rest of the run does not ask again (`RunMemory`).
    Unanswered(String),
}

/// Every problem with a script's declaration against the project's saved
/// setups, one sentence each. Empty means it may be saved.
pub fn check_declared(needed: &[NeededRecord], setups: &SetupFile) -> Vec<String> {
    needed
        .iter()
        .filter_map(|n| {
            let Some(setup) = setups::find_setup(setups, &n.setup) else {
                return Some(format!(
                    "needs_records names \"{}\", which is not a saved setup in this environment - save the setup, or remove the entry",
                    n.setup.trim()
                ));
            };
            setup.find.database.is_none().then(|| {
                format!(
                    "needs_records names \"{}\", which has no database find rule, so a run cannot look for its record before signing in",
                    setup.name
                )
            })
        })
        .collect()
}

/// The save-time check every save path makes: each script's declaration
/// against the project's saved setups. The setups are read only when a
/// script declares any. A refusal names the case, then every problem.
pub fn check_saved(root: &Path, org: &str, project: &str, scripts: &[CaseScript]) -> Result<(), String> {
    if scripts.iter().all(|s| s.needs_records.is_empty()) {
        return Ok(());
    }
    let file = setups::load_setups(root, org, project)?;
    let refused: Vec<String> = scripts
        .iter()
        .filter_map(|s| {
            let found = check_declared(&s.needs_records, &file);
            (!found.is_empty()).then(|| format!("case {}: {}", s.case_id, found.join("; ")))
        })
        .collect();
    if refused.is_empty() {
        Ok(())
    } else {
        Err(refused.join("; "))
    }
}

/// Asks each needed record's setup find rule, in order, and stops at the
/// first that is not there. `database_ready` is whether the database may be
/// read at all; when it may not, nothing is asked.
pub async fn check_needed<S: RowSource>(
    rows: &S,
    needed: &[NeededRecord],
    setups: &SetupFile,
    prefix: &str,
    database_ready: bool,
) -> NeedsOutcome {
    if needed.is_empty() {
        return NeedsOutcome::Met;
    }
    if !database_ready {
        return NeedsOutcome::NotChecked(NOT_CHECKED.to_string());
    }
    for n in needed {
        match look(rows, n, setups, prefix).await {
            Need::Found(_) => {}
            Need::NotThere => {
                let name = setups::find_setup(setups, &n.setup).map_or(n.setup.trim(), |s| s.name.as_str());
                return NeedsOutcome::Missing(not_there(n, name));
            }
            Need::Stop(outcome) => return outcome,
        }
    }
    NeedsOutcome::Met
}

/// The Blocked sentence for a needed record that is not there.
pub(crate) fn not_there(needed: &NeededRecord, setup: &str) -> String {
    format!(
        "the case needs {} (setup \"{setup}\"), which is not there - run_setup {setup} builds it",
        needed.why.trim()
    )
}

/// What one needed record's find rule answered.
#[derive(Debug, Clone, PartialEq)]
pub enum Need {
    Found(FoundRecord),
    /// The rule ran and found nothing: the only answer a build may follow.
    NotThere,
    /// It could not be looked for; the outcome says why.
    Stop(NeedsOutcome),
}

/// Asks one needed record's setup find rule. The one place a find rule is
/// asked for a needed record.
pub async fn look<S: RowSource>(rows: &S, needed: &NeededRecord, setups: &SetupFile, prefix: &str) -> Need {
    // Both can have changed since the script was saved: a setup deleted
    // or its rule dropped is said, never taken for a record that is there.
    let Some(setup) = setups::find_setup(setups, &needed.setup) else {
        return Need::Stop(NeedsOutcome::Missing(format!(
            "needs_records could not be checked: setup \"{}\" is not saved in this environment - remove the entry or save the setup",
            needed.setup.trim()
        )));
    };
    let Some(db) = &setup.find.database else {
        return Need::Stop(NeedsOutcome::Missing(format!(
            "needs_records could not be checked: setup \"{}\" has no database find rule",
            setup.name
        )));
    };
    match find_in_database(rows, db, prefix).await {
        DbOutcome::Found(found) => Need::Found(found),
        DbOutcome::NotFound => Need::NotThere,
        DbOutcome::CouldNotRun(said) => {
            crate::applog::warn(format!("Auto Test needs_records: the find rule of setup {} did not run: {said}", setup.name));
            if crate::api_templates::gate::unreachable(&said) {
                return Need::Stop(NeedsOutcome::Unanswered(DID_NOT_ANSWER.to_string()));
            }
            Need::Stop(NeedsOutcome::Missing(format!(
                "needs_records could not be checked: the find rule of setup \"{}\" did not run - see Settings, Logs",
                setup.name
            )))
        }
    }
}

/// A run's database as a place a find rule's SELECT is asked.
pub(crate) struct Via<'a, D>(pub(crate) &'a D);

impl<D: StageDb> RowSource for Via<'_, D> {
    async fn select(&self, sql: &str) -> Result<String, String> {
        self.0.select(sql).await
    }
}

/// One case's needed records, as the run checks them before its sign-in.
/// Nothing is asked, the database is never looked at, and nothing is said,
/// when the case declares none. While reading is off nothing is asked and
/// the case goes on with `NOT_CHECKED`.
pub async fn check_case_needs<D: StageDb>(
    db: &PreconditionDb<D>,
    root: &Path,
    org: &str,
    project: &str,
    needed: &[NeededRecord],
) -> PreconditionCheck {
    check_case_needs_in(db, root, org, project, needed, &RunMemory::default()).await
}

/// [`check_case_needs`] inside a run: a database that did not answer is
/// remembered in `memory`, and the cases after it are Blocked at once.
pub async fn check_case_needs_in<D: StageDb>(
    db: &PreconditionDb<D>,
    root: &Path,
    org: &str,
    project: &str,
    needed: &[NeededRecord],
    memory: &RunMemory,
) -> PreconditionCheck {
    if needed.is_empty() {
        return PreconditionCheck::default();
    }
    let db = match db {
        PreconditionDb::ReadingOff => {
            return PreconditionCheck { blocked: None, notice: Some(NOT_CHECKED.to_string()), ..Default::default() }
        }
        PreconditionDb::Missing(why) => {
            // The sentence for no database talks about preconditions; this case has none.
            let said = if *why == super::preconditions::NEED_DB { NEED_DB.to_string() } else { why.clone() };
            return PreconditionCheck { blocked: Some(said), notice: None, ..Default::default() };
        }
        PreconditionDb::Ready(db) => db,
    };
    if memory.is_unanswered() {
        return PreconditionCheck { blocked: Some(DID_NOT_ANSWER.to_string()), notice: None, ..Default::default() };
    }
    let file = match setups::load_setups(root, org, project) {
        Ok(f) => f,
        Err(why) => return PreconditionCheck { blocked: Some(format!("needs_records could not be checked: {why}")), notice: None, ..Default::default() },
    };
    let prefix = crate::environments::active(root)
        .map(|e| e.test_prefix)
        .unwrap_or_else(|_| crate::environments::default_test_prefix());
    match check_needed(&Via(db), needed, &file, &prefix, true).await {
        NeedsOutcome::Met => PreconditionCheck::default(),
        NeedsOutcome::Missing(why) => PreconditionCheck { blocked: Some(why), notice: None, ..Default::default() },
        NeedsOutcome::NotChecked(said) => PreconditionCheck { blocked: None, notice: Some(said), ..Default::default() },
        NeedsOutcome::Unanswered(why) => {
            memory.note_unanswered();
            PreconditionCheck { blocked: Some(why), notice: None, ..Default::default() }
        }
    }
}

/// A script's preconditions, then its needed records: what the run asks
/// before the case signs in. The first that blocks decides; the notices of
/// both are kept.
pub async fn check_script_case<D: StageDb>(
    db: &PreconditionDb<D>,
    root: &Path,
    org: &str,
    project: &str,
    script: &CaseScript,
) -> PreconditionCheck {
    check_script_case_in(db, root, org, project, script, &RunMemory::default()).await
}

/// [`check_script_case`] inside a run, sharing the run's `RunMemory`.
pub async fn check_script_case_in<D: StageDb>(
    db: &PreconditionDb<D>,
    root: &Path,
    org: &str,
    project: &str,
    script: &CaseScript,
    memory: &RunMemory,
) -> PreconditionCheck {
    let mut checked = super::preconditions::check_case(db, root, org, project, &script.preconditions).await;
    if checked.blocked.is_some() {
        return checked;
    }
    let needs = check_case_needs_in(db, root, org, project, &script.needs_records, memory).await;
    checked.blocked = needs.blocked;
    checked.notice = match (checked.notice, needs.notice) {
        (Some(a), Some(b)) => Some(format!("{a}; {b}")),
        (a, b) => a.or(b),
    };
    checked
}

/// How many cases a refusal names before it says how many more.
const CASES_SHOWN: usize = 5;

/// The case ids of the saved scripts in this project that name `setup` in
/// `needs_records`, in order.
pub fn cases_naming(root: &Path, org: &str, project: &str, setup: &str) -> Vec<i32> {
    let key = super::nav::module_key(setup);
    let same = |a: &Option<String>, b: &str| a.as_deref().is_none_or(|a| a.trim().eq_ignore_ascii_case(b.trim()));
    let mut ids: Vec<i32> = super::store::list_scripts(root)
        .into_iter()
        .filter(|s| same(&s.organization, org) && same(&s.project, project))
        .filter(|s| s.needs_records.iter().any(|n| super::nav::module_key(&n.setup) == key))
        .map(|s| s.case_id)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// `Err` with a sentence naming the cases (up to 5, then "and N more") when
/// any saved script names `setup` in `needs_records`. `what` finishes
/// "{setup} cannot be ..." (`"removed"`, `"saved without a database find rule"`).
pub fn refuse_while_named(root: &Path, org: &str, project: &str, setup: &str, what: &str) -> Result<(), String> {
    let ids = cases_naming(root, org, project, setup);
    if ids.is_empty() {
        return Ok(());
    }
    let shown: Vec<String> = ids.iter().take(CASES_SHOWN).map(|i| i.to_string()).collect();
    let more = ids.len().saturating_sub(CASES_SHOWN);
    let more = if more > 0 { format!(" and {more} more") } else { String::new() };
    Err(format!(
        "setup \"{}\" cannot be {what} while saved cases name it in needs_records: case {}{more} - take it out of those cases first",
        setup.trim(),
        shown.join(", ")
    ))
}

/// `old` as a repair is held to it: a needed record whose setup is no longer
/// saved here is not one the repair must keep, so a repair (or a re-send)
/// may drop it.
pub fn forgive_stale(mut old: CaseScript, root: &Path, org: &str, project: &str) -> CaseScript {
    if old.needs_records.is_empty() {
        return old;
    }
    if let Ok(file) = setups::load_setups(root, org, project) {
        old.needs_records.retain(|n| setups::find_setup(&file, &n.setup).is_some());
    }
    old
}
