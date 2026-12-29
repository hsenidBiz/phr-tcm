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
    /// `why` is the Blocked sentence, said again to every later case that
    /// needs it. `acted`: the build's own actions had started, so it may
    /// have left a half-made record.
    Failed { why: String, acted: bool },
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
    /// A wait for the network ended with it back: the database is asked
    /// again, and a build that failed before any of its actions started may
    /// be tried again. One that had started stays remembered.
    pub fn network_back(&self) {
        self.unanswered.store(false, std::sync::atomic::Ordering::SeqCst);
        for builds in [&self.builds, &self.fixtures] {
            builds
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .retain(|_, b| !matches!(b, Build::Failed { acted: false, .. }));
        }
    }
    pub(crate) fn is_unanswered(&self) -> bool {
        self.unanswered.load(std::sync::atomic::Ordering::SeqCst)
    }
    pub(crate) fn note_unanswered(&self) {
        self.unanswered.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Why a needed record could not be looked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NeedsOutcome {
    /// The Blocked sentence: a record is not there, or could not be looked for.
    Missing(String),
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
