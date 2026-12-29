//! A case whose needed record is missing has it built before it signs in.
//!
//! `ready_case` is what a run does in front of a case: its preconditions,
//! then each needed record's find rule (`needs_records::look`). A record
//! that is there is kept for the steps' `{{record...}}` placeholders. One
//! that is not is built, once per setup per run, in a browser of its own
//! (`needs_build_run`): the saved setup's account signs in, its actions go
//! through the same sign-in and step runner a case uses, what they made is
//! put on the test-made list, the browser closes, the account is let go, and
//! the find rule is asked again. That answer decides.
//!
//! Only a find rule that ran and found nothing starts a build, and only on a
//! test environment. A build that reached the application and failed is
//! remembered (`RunMemory`): every later case that needs it is Blocked with
//! the same sentence, without looking. A refusal before that (the account
//! busy, no browser) and a stop are not remembered, and a wait for the
//! network forgets a failure before the setup's first action.
//!
//! Only what the build made goes on the test-made list: the ids its saves
//! answered with, or, when the returned record's was not among them, the
//! find rule's record if it is named exactly as the setup names it.
//!
//! A record that may have been made and is not on that list is said on the
//! case: in the Blocked sentence of a build that failed, otherwise in the
//! check's `not_listed`.
//!
//! No sentence, log line or test-made entry here carries SQL, a server name,
//! an address, a login or a password. A failed action is said by its number
//! and kind only: its own words can quote a step's value.

use super::kept_browser::KeptBrowser;
use super::needs_build_run::{build, list_made, Attempt, Left, Looking};
use super::needs_records::{self, Build, Need, NeedsOutcome, RecordValues, RunMemory, Via};
use super::preconditions::{PreconditionCheck, PreconditionDb};
use super::replay::Browsers;
use super::setup_find::{FoundRecord, RowSource};
use super::setups::{self, SavedSetup};
use super::{nav, setup, CaseScript};
use crate::api_templates::gate::StageDb;
use crate::applog;
use crate::browser::timing::Timing;
use std::future::Future;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Whether the run itself may build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MayBuild {
    Yes,
    /// Why not, added to the sentence of a record that is missing.
    No(&'static str),
}

pub const NOT_A_TEST_ENVIRONMENT: &str = "it is built only on an environment marked as a test environment";
pub const MUST_NOT_SAVE: &str = "this case must not save, so nothing was built";

/// The Blocked sentence of a case whose build a stop ended. A run that was
/// stopped treats the case as not run.
pub const STOPPED: &str = "the run was stopped while a record was being built";

/// Added to a failed build's sentence when what it made could not be listed.
pub(super) const MAY_BE_LEFT: &str = " - what it made may still be there and is not on the Clean up list";

/// Added to a fixed `preconditions` value that is not met.
const CANNOT_BUILD_A_VALUE: &str =
    ". A new record gets a new id, so this value cannot be built: give the script a setup";

/// Given the account key just before the build signs in: the watched browser
/// lets go of it.
pub trait MakeWay {
    fn make_way(&mut self, key: String) -> impl Future<Output = ()>;
}

impl<F: FnMut(String) -> Fut, Fut: Future<Output = ()>> MakeWay for F {
    fn make_way(&mut self, key: String) -> impl Future<Output = ()> {
        self(key)
    }
}

/// What a case starts with: the check, and the records its steps may name.
pub struct Ready {
    pub check: PreconditionCheck,
    pub records: RecordValues,
}

/// A script's preconditions, then its needed records, building each missing
/// one where the run may (see the module's notes). `kept` is a browser the
/// case before left open: it is closed before a build, so its account is
/// free. `run_account` is the account the run signs cases in as, and
/// `run_id` the run a build holds that account for.
#[allow(clippy::too_many_arguments)]
pub async fn ready_case<B: Browsers, D: StageDb, W: MakeWay>(
    browsers: &mut B,
    mut kept: Option<&mut Option<KeptBrowser<B::D>>>,
    db: &PreconditionDb<D>,
    root: &Path,
    org: &str,
    project: &str,
    script: &CaseScript,
    run_account: Option<&str>,
    run_id: &str,
    may: MayBuild,
    memory: &RunMemory,
    timing: &Timing,
    cancel: &AtomicBool,
    way: &mut W,
) -> Ready {
    let mut check = super::preconditions::check_case(db, root, org, project, &script.preconditions).await;
    let mut records = RecordValues::default();
    if let Some(said) = &mut check.blocked {
        if said.starts_with("precondition not met:") {
            said.push_str(CANNOT_BUILD_A_VALUE);
        }
        return Ready { check, records };
    }
    let block = |mut check: PreconditionCheck, records, why: String| {
        check.blocked = Some(why);
        Ready { check, records }
    };
    let db = match db {
        PreconditionDb::ReadingOff => {
            if let Some(name) = setup::record_used(&script.steps) {
                let why = format!(
                    "the case uses the record of setup \"{name}\", and records cannot be looked for while Database Access is off"
                );
                return block(check, records, why);
            }
            if !script.needs_records.is_empty() {
                check.notice = Some(match check.notice.take() {
                    Some(said) => format!("{said}; {}", needs_records::NOT_CHECKED),
                    None => needs_records::NOT_CHECKED.to_string(),
                });
            }
            return Ready { check, records };
        }
        _ if script.needs_records.is_empty() => return Ready { check, records },
        PreconditionDb::Missing(why) => {
            // The sentence for no database talks about preconditions.
            let said = if why == super::preconditions::NEED_DB { needs_records::NEED_DB.to_string() } else { why.clone() };
            return block(check, records, said);
        }
        PreconditionDb::Ready(db) => db,
    };
    if memory.is_unanswered() {
        return block(check, records, needs_records::DID_NOT_ANSWER.to_string());
    }
    let file = match setups::load_setups(root, org, project) {
        Ok(f) => f,
        Err(why) => return block(check, records, format!("needs_records could not be checked: {why}")),
    };
    let environment = crate::environments::active(root).ok();
    let prefix = environment
        .as_ref()
        .map_or_else(crate::environments::default_test_prefix, |e| e.test_prefix.clone());
    let rows = Via(db);
    for needed in &script.needs_records {
        let saved = setups::find_setup(&file, &needed.setup);
        let key = saved.map(|s| nav::module_key(&s.name));
        // A failed build answers before the find rule is asked: what it
        // half made must not let a later case through.
        if let Some(Build::Failed { why, .. }) = key.as_deref().and_then(|k| memory.build_of(k)) {
            return block(check, records, why);
        }
        match needs_records::look(&rows, needed, &file, &prefix).await {
            Need::Found(found) => {
                records.insert(&needed.setup, found);
                continue;
            }
            Need::Stop(outcome) => return block(check, records, said_of(outcome, memory)),
            Need::NotThere => {}
        }
        // `look` answers `NotThere` only for a setup it found.
        let (Some(saved), Some(key)) = (saved, key) else {
            return block(check, records, needs_records::not_there(needed, needed.setup.trim()));
        };
        if memory.build_of(&key) == Some(Build::Built) {
            let why = format!(
                "the case needs {} (setup \"{}\"), which this run built and which is no longer there",
                needed.why.trim(),
                saved.name
            );
            return block(check, records, why);
        }
        if let Some(why) = super::divergences::needs_ruling(root, org, project, script.case_id) {
            return block(check, records, why);
        }
        let refused = match (may, &environment) {
            (MayBuild::No(why), _) => Some(why),
            (_, Some(e)) if !e.test_environment => Some(NOT_A_TEST_ENVIRONMENT),
            (_, None) => Some(NOT_A_TEST_ENVIRONMENT),
            _ if script.no_save => Some(MUST_NOT_SAVE),
            _ => None,
        };
        let (None, Some(env)) = (refused, &environment) else {
            let why = refused.unwrap_or(NOT_A_TEST_ENVIRONMENT);
            return block(check, records, format!("{}; {why}", needs_records::not_there(needed, &saved.name)));
        };
        if cancel.load(Ordering::SeqCst) {
            return block(check, records, STOPPED.to_string());
        }
        applog::info(format!(
            "Auto Test setup {}: building the record case {} needs",
            saved.name, script.case_id
        ));
        let looking = Looking { rows: &rows, needed, file: &file, prefix: &prefix };
        // Boxed: the sign-in and the step runner are large futures.
        let left = Box::pin(build(
            browsers,
            kept.as_deref_mut(),
            root,
            org,
            project,
            script,
            run_account,
            run_id,
            saved,
            env,
            &looking,
            timing,
            cancel,
            way,
        ))
        .await;
        match left {
            Left::Tried(attempt) => {
                // Whether the setup's actions made the record, stop or no stop.
                let acted = attempt.started;
                let good = acted && attempt.failed.is_none();
                if let Some(said) = &attempt.said {
                    check.notice = Some(match check.notice.take() {
                        Some(before) => format!("{before}; {said}"),
                        None => said.clone(),
                    });
                }
                let (ran, left) = settle(&looking, root, env, script.case_id, saved, attempt, memory, cancel).await;
                // A stop is nobody's failure: nothing about it is remembered.
                // What was built is still named.
                if cancel.load(Ordering::SeqCst) {
                    if good {
                        check.built.push(saved.name.clone());
                    }
                    if left {
                        check.not_listed.push(saved.name.clone());
                    }
                    return block(check, records, STOPPED.to_string());
                }
                match ran {
                    Settled::Built(found) => {
                        records.insert(&needed.setup, found);
                        check.built.push(saved.name.clone());
                        if left {
                            check.not_listed.push(saved.name.clone());
                        }
                        memory.note_build(key, Build::Built);
                        applog::info(format!("Auto Test setup {}: built the record", saved.name));
                    }
                    // The actions ran clean: the next look decides.
                    Settled::Unconfirmed(said) => {
                        applog::warn(format!("Auto Test setup {}: {said}", saved.name));
                        check.built.push(saved.name.clone());
                        memory.note_build(key, Build::Built);
                        return block(check, records, said);
                    }
                    Settled::Failed(said) => {
                        applog::warn(format!("Auto Test setup {}: {said}", saved.name));
                        memory.note_build(key, Build::Failed { why: said.clone(), acted });
                        return block(check, records, said);
                    }
                }
            }
            _ if cancel.load(Ordering::SeqCst) => return block(check, records, STOPPED.to_string()),
            Left::Found(found) => {
                records.insert(&needed.setup, found);
            }
            Left::Look(outcome) => return block(check, records, said_of(outcome, memory)),
            Left::Refused(why) => {
                applog::warn(format!("Auto Test setup {}: not built for case {}", saved.name, script.case_id));
                return block(check, records, why);
            }
        }
    }
    Ready { check, records }
}

/// What a build that reached the application came to.
enum Settled {
    Built(FoundRecord),
    /// The case's sentence.
    Failed(String),
    /// The actions ran clean and the second look got no answer from the
    /// database: the case's sentence.
    Unconfirmed(String),
}

/// Settles a build, and says whether a record it may have made is not on the
/// test-made list. When its actions started and the returned record was not
/// listed from a save's answer, the find rule is asked once more so that it
/// can be: only a record named exactly as the setup names it is listed.
/// After a clean run that same answer decides.
#[allow(clippy::too_many_arguments)]
async fn settle<S: RowSource>(
    looking: &Looking<'_, S>,
    root: &Path,
    env: &crate::environments::Environment,
    case_id: i32,
    saved: &SavedSetup,
    attempt: Attempt,
    memory: &RunMemory,
    cancel: &AtomicBool,
) -> (Settled, bool) {
    let unlisted = attempt.started && attempt.unlisted.is_some();
    let decides = attempt.failed.is_none() && !cancel.load(Ordering::SeqCst);
    let answer = if unlisted || decides { Some(looking.ask().await) } else { None };
    let mut left = attempt.others_left;
    if let (true, Some((kind, name))) = (unlisted, &attempt.unlisted) {
        let id = match &answer {
            Some(Need::Found(found)) => id_of_what_was_made(found, name),
            _ => None,
        };
        let listed = id.is_some_and(|id| list_made(root, env, case_id, vec![(kind.clone(), id, name.clone())]).is_ok());
        if !listed {
            left = true;
            applog::warn(format!(
                "Auto Test setup {}: what the build made could not be put on the Clean up list",
                saved.name
            ));
        }
    }
    let say = |mut why: String| {
        if left {
            why.push_str(MAY_BE_LEFT);
        }
        why
    };
    if let Some(why) = attempt.failed {
        return (Settled::Failed(say(why)), left);
    }
    let settled = match answer {
        Some(Need::Found(found)) => Settled::Built(found),
        Some(Need::Stop(outcome @ NeedsOutcome::Unanswered(_))) => Settled::Unconfirmed(say(said_of(outcome, memory))),
        Some(Need::Stop(outcome)) => Settled::Failed(say(could_not(said_of(outcome, memory)))),
        _ => Settled::Failed(say(could_not(format!(
            "setup \"{}\" ran, but its record is still not there",
            saved.name
        )))),
    };
    (settled, left)
}

/// The id of `found` when it is the record the build named `name`.
fn id_of_what_was_made(found: &FoundRecord, name: &str) -> Option<String> {
    let id = found.id.as_deref()?.trim();
    let same = !name.trim().is_empty() && found.name.trim().to_lowercase() == name.trim().to_lowercase();
    (same && !id.is_empty() && !id.eq_ignore_ascii_case("NULL")).then(|| id.to_string())
}

/// The sentence of a find rule that could not run.
fn said_of(outcome: NeedsOutcome, memory: &RunMemory) -> String {
    match outcome {
        NeedsOutcome::Unanswered(why) => {
            memory.note_unanswered();
            why
        }
        NeedsOutcome::Missing(why) => why,
    }
}

pub(super) fn could_not(why: impl std::fmt::Display) -> String {
    format!("the record could not be built: {why}")
}
