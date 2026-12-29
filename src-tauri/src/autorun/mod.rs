//! The supervised runner's own data: the action script for a case, and
//! the record of a run.
//!
//! Both live on THIS machine only. Driving the browser and recording what
//! happened (`runner`, `replay`, the `commands/autorun*.rs` IPC surface)
//! never reach Azure DevOps. The one door out is `publish`, used only when
//! a person has reviewed a run and presses Send.

pub mod account_lookup;
pub mod accounts;
pub mod active_login;
pub mod action_help;
pub mod agents;
pub mod api_checks;
pub mod area_learning;
pub mod area_memory;
pub mod area_repair;
pub mod capture_redact;
pub mod capture_tools;
pub mod case_text;
pub mod claims;
pub mod case_values;
pub mod case_start;
pub mod by_auto_run;
pub mod case_change;
pub mod cleanup;
pub mod closed_errors;
pub mod tallying;
pub mod defects;
pub mod divergences;
pub mod components;
pub mod data_changed;
pub mod db_check;
pub mod discovery_map;
pub mod downloads;
pub mod edits;
pub mod explore;
pub mod failures;
pub mod fixture_build;
pub mod flaky;
pub mod floor;
pub mod forbidden_fixes;
pub mod guide;
pub mod har;
pub mod kept;
pub mod kept_browser;
pub mod lease;
pub mod mapping_summary;
pub mod marks;
pub mod menu_setup;
pub mod nav;
pub mod needs_build;
mod needs_build_run;
pub mod needs_records;
pub mod proven;
pub mod recommended;
pub mod roles;
pub mod network;
pub mod one_browser;
pub mod overrides;
pub mod page_changes;
pub mod page_compact;
pub mod password_expiry;
pub mod page_errors;
pub mod patterns;
pub mod plan;
pub mod loading;
pub mod home_ready;
pub mod popups;
pub mod preconditions;
pub mod script_notes;
pub mod publish;
pub mod pw_rules;
pub mod quirks;
pub mod recent_calls;
pub mod recipe;
pub mod backup_import;
pub mod env_copy;
pub mod recordings;
pub mod roots;
pub mod recorder;
pub mod refusals;
pub mod replay;
pub mod reset_wait;
pub mod replay_record;
pub mod replay_to;
pub mod report;
pub mod report_smart;
pub mod report_view;
pub mod run_files;
pub mod runner;
pub mod seen_check;
pub mod seen_match;
pub mod sessions;
pub mod setup;
pub mod setup_find;
pub mod setup_run;
pub mod setups;
pub mod sign_in_check;
pub mod signin;
pub mod signin_attempts;
pub mod signin_inspect;
pub mod signin_proposal;
pub mod signin_trial;
pub mod signin_recorder;
pub mod slots;
pub mod store;
pub mod test_made;
pub mod timing;
pub mod transient;
pub mod unchecked;
pub mod video_marks;

use crate::browser::actions::{Action, ActionOutcome};

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// What a step does not check: one sentence (the step checks nothing, and
/// why; the clean-up's "what it removes"), or each item its checks leave
/// out. Kept as written, so a file round-trips unchanged.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
#[serde(untagged)]
pub enum Unchecked {
    Step(String),
    Items(Vec<UncheckedItem>),
}

/// Said when an `unchecked` is neither a sentence nor a list of entries.
pub const UNCHECKED_SHAPE: &str = "\"unchecked\" is one sentence (the step checks nothing, and why) or a list of { \"item\", \"why\" } entries, each with an optional \"stand_in\"";

/// Hand-written, as `Target`'s is: the JSON shape is decided first, so a
/// shape of neither kind gets one sentence, never serde's untagged "did not
/// match any variant".
impl<'de> serde::Deserialize<'de> for Unchecked {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        use serde::de::Error as _;
        let value: serde_json::Value = serde::Deserialize::deserialize(deserializer)?;
        match value {
            serde_json::Value::String(s) => Ok(Unchecked::Step(s)),
            serde_json::Value::Array(items) if items.iter().all(serde_json::Value::is_object) => items
                .into_iter()
                .map(serde_json::from_value::<UncheckedItem>)
                .collect::<Result<Vec<_>, _>>()
                .map(Unchecked::Items)
                .map_err(|_| D::Error::custom(UNCHECKED_SHAPE)),
            _ => Err(D::Error::custom(UNCHECKED_SHAPE)),
        }
    }
}

/// A step's `unchecked` as read: an empty list means none, as `null` does,
/// so a save, a patch and the edit gate all see a step with no list.
fn unchecked_or_none<'de, D>(deserializer: D) -> Result<Option<Unchecked>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let read: Option<Unchecked> = serde::Deserialize::deserialize(deserializer)?;
    Ok(read.filter(|u| !matches!(u, Unchecked::Items(items) if items.is_empty())))
}

impl From<&str> for Unchecked {
    fn from(s: &str) -> Self {
        Unchecked::Step(s.to_string())
    }
}

impl From<String> for Unchecked {
    fn from(s: String) -> Self {
        Unchecked::Step(s)
    }
}

impl Unchecked {
    /// The sentence of a step that checks nothing; `None` for a list.
    pub fn reason(&self) -> Option<&str> {
        match self {
            Unchecked::Step(s) => Some(s),
            Unchecked::Items(_) => None,
        }
    }

    /// The entries of a list; none for a sentence.
    pub fn items(&self) -> &[UncheckedItem] {
        match self {
            Unchecked::Items(v) => v,
            Unchecked::Step(_) => &[],
        }
    }

    /// What `step_signature` folds in: a sentence exactly as written (so
    /// every step signed before lists existed is signed the same), a list as
    /// its JSON.
    pub fn signature(&self) -> String {
        match self {
            Unchecked::Step(s) => s.clone(),
            Unchecked::Items(v) => serde_json::to_string(v).unwrap_or_default(),
        }
    }
}

/// One part of a step's expected result that its checks leave out.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(deny_unknown_fields)]
pub struct UncheckedItem {
    pub item: String,
    pub why: String,
    /// The kind of the step's check that stands in for the item (`expect_hidden`), when one does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stand_in: Option<String>,
}

/// The actions that carry out one numbered step of a test case.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct StepScript {
    pub step_number: i32,
    pub actions: Vec<Action>,
    /// What this step's script does not check, when anything: one sentence
    /// (the step checks nothing, and why) or each part of the expected
    /// result its checks leave out. The floor accepts a step with an
    /// expected result and no check only when this says why, and the app
    /// shows it.
    #[serde(default, deserialize_with = "unchecked_or_none", skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<Unchecked>)]
    pub unchecked: Option<Unchecked>,
    /// The script's clean-up: no step of the case, but what removes what
    /// the case made. At most one, the script's last, numbered right after
    /// the case's last step and `unchecked`. It runs after the case's last
    /// step and after a failed one, never when the run was stopped, and its
    /// failures are said on their own (`CaseRecord::cleanup`), never
    /// failing the case. Written only when true.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cleanup: bool,
    /// Each value a check of this step uses that the case does not hold as
    /// written, with where the case defines it (`case_values`). Written only
    /// when there are any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub because: Vec<Because>,
    /// The step's whole expected result is what Auto Test does itself before
    /// step 1: launching the app, signing in, reaching the area. Only the
    /// opening steps can be (`by_auto_run::done_by_auto_run`); such a step
    /// has no actions and needs no `unchecked`. Written only when true.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_auto_run: bool,
}

/// Where a check's value comes from when the case does not hold it word for word.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct Because {
    pub value: String,
    pub why: String,
    /// assumed or invented; absent reads as assumed. from_case is never
    /// written: the save works it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<Provenance>,
}

/// Where a check's value comes from: the case as written (from_case, worked
/// out by the save), the case read indirectly (assumed: "one per DEF row"),
/// or chosen where the case leaves it free (invented).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum Provenance {
    FromCase,
    Assumed,
    Invented,
}

impl Provenance {
    pub fn word(self) -> &'static str {
        match self {
            Provenance::FromCase => "from_case",
            Provenance::Assumed => "assumed",
            Provenance::Invented => "invented",
        }
    }
}

/// How one test case is driven. Keyed by the Azure DevOps case id so a
/// script and its case stay together, but the script never leaves here.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct CaseScript {
    pub case_id: i32,
    pub title: String,
    /// The account this case runs as: a key from the tester's own accounts
    /// list, never a login. Absent means the script signs nobody in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// The recorded area the run takes this case to before step 1, by name
    /// (`nav::find_area`). Absent or blank means the module's default area
    /// (`nav::find_path`): the one named like the case's Module, or its
    /// only area when none is. A name the project has not recorded is refused when
    /// the script is saved, and refuses the case at run time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<String>,
    pub steps: Vec<StepScript>,
    /// How many times an assistant has repaired this script since a person
    /// last saved it from the editor. Absent when 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub repairs: u32,
    /// The `why` of the most recent repair, so a person opening the editor
    /// can see what an assistant changed without having to find the applog
    /// line. Set alongside `repairs` on a repair, cleared to `None` by the
    /// editor's own save - together with `repairs`, so a person saving
    /// from the app always starts from a clean slate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_repair: Option<String>,
    /// An assistant's finding that the script is right and the application
    /// did not do what the case expects, at one step. Set only through
    /// `store::set_suspected_defect` (the assistant's
    /// `mark_autorun_suspected_defect`); every save keeps the one already
    /// on disk and ignores whatever it was sent. Never changes `steps`,
    /// `repairs` or `last_repair`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suspected_defect: Option<SuspectedDefect>,
    /// The case works on a shared draft and must never change it: while it
    /// runs, its browser stops every save the page tries to send
    /// (`browser::save_guard`) and the case fails. Set in the editor (Must
    /// not save), by an assistant's save or through import; only a person
    /// saving from the editor can turn it off (`edits::check_edits`).
    /// Written only when true.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_save: bool,
    /// Records the case relies on, built beforehand: each one a stage of an
    /// API template flow that must be done for a value before step 1. The
    /// run checks every one before it signs in (`preconditions`) and
    /// blocks the case when one is not met. Every save validates them.
    /// Written only when there are any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preconditions: Vec<Precondition>,
    /// Each precondition an assistant's repair added, removed or changed
    /// since a person last saved the script from the editor, oldest first,
    /// with its reason (`edits::PreconditionEdit`), so the editor can show
    /// it and put it back. Set only by the assistant's save, whatever was
    /// sent; cleared by the editor's save, as `repairs` is. Written only
    /// when there are any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub precondition_repairs: Vec<PreconditionRepair>,
    /// Kept records the case relies on and did not make, each one named by a
    /// saved setup whose database find rule looks for it. The run asks
    /// every one before it signs in (`needs_records`) and blocks the case,
    /// naming what is missing, when one is not there. Every save validates
    /// them. Written only when there are any, so an older script reads
    /// exactly as it always did.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs_records: Vec<NeededRecord>,
    /// The draft this case makes for itself before it signs in: a fixture
    /// the run performs on every run of the case. Its outputs reach
    /// the steps as `{{setup.<output>}}` (`setup`). A repair can never
    /// add, change or remove it. Written only when there is one, so a
    /// script without one reads exactly as it always did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<Setup>,
    /// Shared state this case leaves changed for the cases after it, by
    /// name (`"cycle published"`). Names compare by `marks::normalise`, and
    /// every save validates them (`marks::check_marks`). Written only when
    /// there are any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<String>,
    /// Shared state this case needs not yet changed, or reverted, by the
    /// same names as `changes`. Written only when there are any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs_unchanged: Vec<String>,
    /// Settings this case needs, by name, each with the value it needs:
    /// `{"Approval workflow": "ON"}`. A case that does not name a setting
    /// does not care about it. The planner groups cases into batches that
    /// agree on every setting they name, and the run pauses between
    /// batches for a person to set what changes (`plan`). Names and values
    /// compare by `marks::normalise`; every save validates them
    /// (`marks::check_state`). Written only when there are any.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub needs_state: std::collections::BTreeMap<String, String>,
    /// When the script was last saved, UTC "YYYY-MM-DDTHH:MM:SSZ" - set by
    /// every save (`store::save_scripts_atomically`), whatever was sent.
    /// Absent on scripts saved before it existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_at: Option<String>,
    /// A browser dialog no `expect_dialog` claimed fails the step it
    /// appeared in (`an unexpected <kind> dialog appeared: ...`). Off, it
    /// is accepted and said on the step, as always. Written only when true.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fail_on_unexpected_dialog: bool,
    /// Whether the page's own errors - uncaught script errors and 5xx
    /// answers - fail the step they appear in (`fail`) or are counted on
    /// the case (`flag`). Absent: they are not looked at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_errors: Option<PageErrors>,
    /// Phrases whose page errors are not counted: found, ignoring case, in
    /// a script error's message or a request's path. At most 10. Written
    /// only when there are any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ignore_page_errors: Vec<String>,
    /// The organization and project the script was saved in, stamped by
    /// every save whatever was sent. Absent on scripts saved before the
    /// stamp existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub organization: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// Whether the saves that wrote it checked its steps against the live
    /// app (the assistant's save and an import), so its own locators count
    /// as seen in its area (`seen_check::load_checked_map`). A save from
    /// the editor clears it. Set by the save, whatever was sent; written
    /// only when true. Cleared when a run or replay of the case fails or is Blocked (`proven`), and
    /// set again by a pass of the whole case; never set while a divergence of the case waits for a
    /// ruling. A script that is not checked does not vouch for its locators.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub checked: bool,
    /// The script's number of checks (`case_values::check_count`), stamped by every save: the floor a
    /// repair may not go under unless its edit names each check it gives up. 0 = not stamped yet.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub checks: u32,
    /// Clean-up guard targets nobody has seen on the live app: one entry per target, "step N: <locator>",
    /// as the save's note words it. Set by every save from what the save defers (a later save that no
    /// longer defers one drops it), never from what was sent; removed when a run or replay in which the
    /// guard fires files the target as seen. Not part of what makes a save a change. Written only when
    /// there are any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unfired_guards: Vec<String>,
    /// Every check a repair gave up, oldest first. Set by the save from the edits, never from what was sent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub given_up: Vec<GivenUp>,
    /// The suspected-defect mark the assistant cleared on the person's words (`clear_autorun_suspected_defect`),
    /// kept so the case card can show what the person said. Set only by `store::clear_suspected_defect_with_words`;
    /// gone when a mark is set again. Every save keeps the one on disk, like the mark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cleared_defect: Option<ClearedDefect>,
    /// Hashes of the test case the script was written for (`case_change`):
    /// a record of the script's own, never its words. Not part of what makes
    /// a save a change. Absent on a script saved before it existed, until it
    /// is read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written_for: Option<case_change::WrittenFor>,
    /// The person's "Flaky" mark: the case passes and fails on its own from run to run, so Auto Test's
    /// summaries count its failures apart (`flaky`). Set only by `store::set_flaky`; every save keeps the one
    /// on disk, like the defect mark. Changes nothing that is published to Azure DevOps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flaky: Option<FlakyMark>,
    /// What the case cleans up after itself, besides the data the steps and
    /// a setup make: `pms_cycles` deletes the performance cycles the steps
    /// make, through the PMS seeder, once the case is over (`seeder::case`).
    /// Set by the assistant (or an import); a person can remove it in the
    /// editor. Written only when there is one, so a script without it reads
    /// and serialises exactly as it always did.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cleanup: Vec<CleanupKind>,
}

/// One kind of clean-up a script can opt in to (`CaseScript::cleanup`). Not to
/// be confused with `StepScript::cleanup`, the flag that makes one step the
/// script's own clean-up step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum CleanupKind {
    PmsCycles,
}

/// A check a repair gave up, with why: shown to the person on the case. The person's own save in
/// the script editor clears the list (their save is the acceptance).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct GivenUp {
    pub step: i32,
    pub kind: String,
    pub why: String,
    pub at: String,
    /// The kinds of check the repair added on that step, so the person sees what took its place.
    /// Empty when it added none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replaced_by: Vec<String>,
}

/// What a script does with the page's own errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum PageErrors {
    /// The step fails.
    Fail,
    /// The step is judged as usual; the case counts them.
    Flag,
}

/// One record a case relies on: `stage` of `flow` must be done for `value`,
/// the flow's subject as its checks take it (a cycle's id, or its name).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct Precondition {
    pub flow: String,
    pub stage: String,
    /// Absent reads as null, so a save can say the value is missing rather
    /// than fail to parse. See `FlowSaved::sample` on why this is declared
    /// to TypeScript as `unknown`.
    #[serde(default)]
    #[specta(type = specta_typescript::Unknown)]
    pub value: serde_json::Value,
    /// One sentence on why the case needs it, said after the Blocked
    /// sentence when the precondition is not met.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// One kept record a case relies on: the saved `setup` whose database find
/// rule looks for it, and `why`, what the case needs it for (said in the
/// Blocked sentence when it is not there).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct NeededRecord {
    pub setup: String,
    pub why: String,
}

/// What a repair's precondition edit does to one precondition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum PreconditionOp {
    Add,
    Remove,
    Change,
}

/// One precondition an assistant's repair added, removed or changed, as
/// the script keeps it for the editor: the precondition before (absent
/// for an add) and after (absent for a remove), and the reason given.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct PreconditionRepair {
    pub op: PreconditionOp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Precondition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Precondition>,
    pub reason: String,
}

/// A script's setup: the saved fixture whose run makes this case's own
/// draft, by id.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    pub fixture: String,
}

/// One case's suspected application defect: the step, and what the
/// application did against what the case expects. One per case; a new
/// mark replaces the old one.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct SuspectedDefect {
    pub step_number: i32,
    /// At most 300 characters, stored after the address and token scrub
    /// API-check excerpts get (`defects::check_mark`).
    pub note: String,
    /// Epoch milliseconds as a string, like `LocalRun::started_at`.
    pub marked_at: String,
}

/// A case the person marked as flaky, and when.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct FlakyMark {
    /// Epoch milliseconds as a string, like `SuspectedDefect::marked_at`.
    pub marked_at: String,
}

/// A suspected-defect mark the assistant cleared because the person said so in the chat: the step it was on,
/// their words (scrubbed, never written to the app log), the assistant's own note, and when.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct ClearedDefect {
    pub step_number: i32,
    pub said: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Epoch milliseconds as a string, like `SuspectedDefect::marked_at`.
    pub cleared_at: String,
}

/// What a clean-up step is called wherever a step's number would be.
pub const CLEANUP_LABEL: &str = "Clean-up";

/// Whether `action` is a check a clean-up step may not hold: every check
/// but `expect_dialog`, which answers the confirm the clean-up's own Delete
/// opens and asserts nothing the case expects. A failing one still fails
/// only the clean-up, never the case.
pub fn checks_in_cleanup(action: &Action) -> bool {
    action.is_check() && !matches!(action, Action::ExpectDialog { .. })
}

impl CaseRecord {
    /// `clean-up: <what failed>` when the case's clean-up ran and failed;
    /// `None` when it passed, did not run, or the script has none.
    pub fn cleanup_line(&self) -> Option<String> {
        let failed = self
            .cleanup
            .as_ref()?
            .outcomes
            .iter()
            .find(|o| !o.ok && !o.detail.starts_with("not run:"))?;
        Some(format!("clean-up: {}", failed.detail))
    }
}

impl CaseScript {
    /// The script's clean-up step, if it has one.
    pub fn cleanup_step(&self) -> Option<&StepScript> {
        self.steps.iter().find(|s| s.cleanup)
    }

    /// The steps of the case itself, in the script's order: every step but
    /// the clean-up.
    pub fn case_steps(&self) -> impl Iterator<Item = &StepScript> {
        self.steps.iter().filter(|s| !s.cleanup)
    }

    /// The case's steps, then its clean-up: the order a run plays them in.
    pub fn in_run_order(&self) -> impl Iterator<Item = &StepScript> {
        self.case_steps().chain(self.cleanup_step())
    }

    /// The area this script names, trimmed; `None` when it names none or a
    /// blank one - both mean the module's default area (`nav::find_path`).
    pub fn area_name(&self) -> Option<&str> {
        self.area.as_deref().map(str::trim).filter(|a| !a.is_empty())
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct StepRecord {
    pub step_number: i32,
    pub outcomes: Vec<ActionOutcome>,
    /// A picture of the page when the step ended (unattended runs only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screenshot: Option<String>,
    /// The files the browser saved during the step, by the names they are
    /// kept under in the run's download folder (`store::downloads_dir`):
    /// names only, never a path (unattended runs only).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub downloads: Vec<String>,
    /// The tab the step ran in, when that was not `main` (see
    /// `runner::InRun::tab`). Left out for a step in `main`, so a run file
    /// from before tabs reads the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<String>,
    /// The browser dialog the step met, when it met one: the first it
    /// claimed with an `expect_dialog`, else the first nobody expected.
    /// Left out when there was none, so older run files read the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dialog: Option<StepDialog>,
    /// Each component the step used, in order, with the version it had
    /// when the step ran. Left out when there was none, so older run files
    /// read the same.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<components::ComponentUse>,
    /// How long the step took, in milliseconds: from the moment it was asked
    /// for to the moment its outcomes were in (its picture included). Left
    /// out for a step that did not run and for runs from before timings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<f64>)]
    pub duration_ms: Option<u64>,
}

/// A browser dialog a step met: its kind (`alert`, `confirm`, `prompt`,
/// `beforeunload`) and its message, cut to 200 characters. Page text,
/// never a secret.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct StepDialog {
    pub kind: String,
    pub message: String,
}

/// One file in a run's download folder, as Past runs and the review list
/// it: its name and size, read from disk when asked (`store::download_files`),
/// never kept in the run file.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct DownloadFile {
    pub name: String,
    /// Bytes. A `u32` (specta refuses a 64-bit number across IPC); a file
    /// over 4 GB reads as `u32::MAX`.
    pub size: u32,
}

/// One case in a run. `verdict` is the HUMAN's word - "", "Passed",
/// "Failed", "Blocked". The machine never fills it in: the action
/// outcomes are evidence shown to the person, not a vote. `proposed` is
/// what the machine WOULD say, for an unattended run - a suggestion the
/// review screen shows, never a substitute for `verdict`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct CaseRecord {
    pub case_id: i32,
    pub title: String,
    pub verdict: String,
    pub note: String,
    pub steps: Vec<StepRecord>,
    /// What the machine would say: "", "Passed", "Failed" or "Blocked".
    /// A proposal, never a verdict.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub proposed: String,
    /// One sentence on why it proposes that.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<i32>,
    /// The account the case ran as (a key, never a login).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// Set when an unattended case failed in a way that looked transient
    /// and was run once more (`transient`): the first try's failure
    /// sentence. The steps above are the final try's only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retried: Option<String>,
    /// Something the run did not do for this case and the case went on
    /// without, said so a person reviewing it knows: today only that its
    /// preconditions were not checked while the Database Access module was off
    /// (`preconditions::NOT_CHECKED`). Never a reason to block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
    /// What was built just before this case, by name: the needed records'
    /// setups, then the shared fixtures. Left out when nothing was, so older
    /// run files read the same.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub built: Vec<String>,
    /// The setups and shared fixtures whose build for this case may have left
    /// a record that is not on the Clean up list, though the build did not
    /// Block the case (a failed one says so in its sentence). Not a `notice`:
    /// nothing went unchecked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_listed: Vec<String>,
    /// The application's own error messages that were closed while this case
    /// was prepared and run, counted by the recipe's name for each
    /// (`closed_errors`), a retry included. Said so that a closed message
    /// never hides a defect; the verdict is not changed by it.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub closed_errors: closed_errors::ClosedErrors,
    /// The product bugs (quirks of that class) this case works around, each
    /// `id: text`, copied from the project's quirks when the case was run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub product_bugs: Vec<String>,
    /// How many page errors a script with `"page_errors": "flag"` met in
    /// this case (`page_errors`). Written only when there were any.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub page_errors_seen: u32,
    /// Where an unattended case's time went. Left out for a supervised case
    /// and for runs from before timings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phases: Option<CasePhases>,
    /// What the script's clean-up step did (`StepScript::cleanup`): kept
    /// apart from `steps` because it is no step of the case - it is never
    /// sent to Azure DevOps and never changes what is proposed. Left out
    /// for a script without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cleanup: Option<StepRecord>,
    /// Bugs filed for this case from the run's review (Raise bug), so the
    /// review and Past runs still show "Bug #123" after the review closes.
    /// Only what Raise bug already made in Azure DevOps is recorded: the
    /// id, and the organization and project it was filed in, which are
    /// what opening it needs. Left out of a record that has none, and a
    /// record saved before this field reads as having none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bugs: Vec<CaseBug>,
    /// The video of the case's steps, kept only for a case that failed or
    /// was blocked and only when "Keep a video of failed cases" was on
    /// (`browser::recording`): its name in the shots folder, never a path.
    /// Left out when there is none, so older run files read the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<String>,
    /// When each step and action of the case began, as offsets from the
    /// video's own start, so the player can mark them. Written only with a
    /// video; left out otherwise and for runs from before markers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_marks: Option<VideoMarks>,
}

/// One marker on a video: where it is (milliseconds from the video's start)
/// and what to call it. Never a secret: the words come from the step
/// highlight's own label (`video_marks::mark_label`).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct VideoMark {
    pub at_ms: u32,
    pub label: String,
}

/// One step's place on the video.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct VideoStep {
    pub step_number: i32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cleanup: bool,
    pub at_ms: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub failed: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<VideoMark>,
}

/// The timings of a case's video: its length when the recording was
/// stopped, and each step's start, in the order the steps ran.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct VideoMarks {
    pub length_ms: u32,
    #[serde(default)]
    pub steps: Vec<VideoStep>,
}

/// A bug filed from a run's review for one case (`CaseRecord::bugs`).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct CaseBug {
    /// The bug's work item id.
    pub id: i32,
    /// The organization and project it was filed in, so it can be opened
    /// later without guessing which one the review was in.
    pub org: String,
    pub project: String,
}

/// Where an unattended case's wall time went, in milliseconds. `total_ms`
/// runs from opening the browser to giving it back; the other five are
/// parts of it, so their sum is at most the total (the rest is bookkeeping
/// between them). A phase the case never had (no account to sign in, no
/// route to an area) is 0.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct CasePhases {
    /// Opening the case's browser.
    #[serde(default)]
    #[specta(type = f64)]
    pub open_ms: u64,
    /// Signing in as the case's account.
    #[serde(default)]
    #[specta(type = f64)]
    pub sign_in_ms: u64,
    /// The trip to the module and area before step 1.
    #[serde(default)]
    #[specta(type = f64)]
    pub area_ms: u64,
    /// Every scripted step, together.
    #[serde(default)]
    #[specta(type = f64)]
    pub steps_ms: u64,
    /// Giving the browser back.
    #[serde(default)]
    #[specta(type = f64)]
    pub close_ms: u64,
    /// Open to close.
    #[serde(default)]
    #[specta(type = f64)]
    pub total_ms: u64,
}

impl CasePhases {
    /// The one line a report and the app log show for a case:
    /// `Took 41.2 s: open 1.1, sign-in 12.4, area 3.0, steps 23.9, close 0.8`.
    pub fn line(&self) -> String {
        let s = |ms: u64| format!("{:.1}", ms as f64 / 1000.0);
        format!(
            "Took {} s: open {}, sign-in {}, area {}, steps {}, close {}",
            s(self.total_ms),
            s(self.open_ms),
            s(self.sign_in_ms),
            s(self.area_ms),
            s(self.steps_ms),
            s(self.close_ms)
        )
    }
}

/// Recorded once a run has been sent to Azure DevOps, so a stale review
/// screen can never erase the fact that it happened.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct PublishedRun {
    pub run_id: i32,
    pub web_url: String,
    /// Epoch milliseconds as a string, like `started_at`.
    pub at: String,
}

/// A test suite a run (or its order) belongs to, instead of a PBI. Named
/// `AutoRunSuiteRef` in the generated TypeScript: `ado_testplan::SuiteRef`
/// (a suite in the plan tree) already has the other name.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename = "AutoRunSuiteRef")]
pub struct SuiteRef {
    pub plan_id: i32,
    pub suite_id: i32,
    #[serde(default)]
    pub title: String,
}

/// What an Auto Test run is over: a PBI's cases, or one test suite's own
/// cases. On the wire `{"kind":"pbi","pbi_id":N}` or
/// `{"kind":"suite","plan_id":..,"suite_id":..,"title":..}`.
#[derive(Debug, Clone, PartialEq)]
pub enum RunScope {
    Pbi(i32),
    Suite(SuiteRef),
}

/// The shape `RunScope` has across IPC and on disk (a tuple variant cannot
/// carry an internal tag). It lives in its own module so the generated
/// TypeScript names it `RunScope`.
mod run_scope_wire {
    #[derive(serde::Serialize, serde::Deserialize, specta::Type)]
    #[serde(tag = "kind", rename_all = "snake_case")]
    pub enum RunScope {
        Pbi { pbi_id: i32 },
        Suite { plan_id: i32, suite_id: i32, title: String },
    }
}
use run_scope_wire::RunScope as RunScopeWire;

impl From<RunScope> for RunScopeWire {
    fn from(s: RunScope) -> Self {
        match s {
            RunScope::Pbi(pbi_id) => RunScopeWire::Pbi { pbi_id },
            RunScope::Suite(r) => RunScopeWire::Suite { plan_id: r.plan_id, suite_id: r.suite_id, title: r.title },
        }
    }
}

impl From<RunScopeWire> for RunScope {
    fn from(w: RunScopeWire) -> Self {
        match w {
            RunScopeWire::Pbi { pbi_id } => RunScope::Pbi(pbi_id),
            RunScopeWire::Suite { plan_id, suite_id, title } => RunScope::Suite(SuiteRef { plan_id, suite_id, title }),
        }
    }
}

impl serde::Serialize for RunScope {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        RunScopeWire::from(self.clone()).serialize(s)
    }
}

impl<'de> serde::Deserialize<'de> for RunScope {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        RunScopeWire::deserialize(d).map(RunScope::from)
    }
}

impl specta::Type for RunScope {
    fn definition(types: &mut specta::Types) -> specta::datatype::DataType {
        <RunScopeWire as specta::Type>::definition(types)
    }
}

impl From<i32> for RunScope {
    fn from(pbi_id: i32) -> Self {
        RunScope::Pbi(pbi_id)
    }
}

impl RunScope {
    /// A stable key: `pbi:<id>` or `suite:<plan>:<suite>`.
    pub fn key(&self) -> String {
        match self {
            RunScope::Pbi(id) => format!("pbi:{id}"),
            RunScope::Suite(r) => format!("suite:{}:{}", r.plan_id, r.suite_id),
        }
    }

    /// The `pbi_id` and `suite` a `LocalRun` of this scope carries
    /// (`pbi_id` is 0 for a suite run).
    pub fn run_fields(&self) -> (i32, Option<SuiteRef>) {
        match self {
            RunScope::Pbi(id) => (*id, None),
            RunScope::Suite(r) => (0, Some(r.clone())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct LocalRun {
    pub id: String,
    pub pbi_id: i32,
    /// Set when the run was over a test suite (then `pbi_id` is 0). Left out
    /// otherwise, so a PBI run reads and writes exactly as it always did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suite: Option<SuiteRef>,
    /// Epoch milliseconds as a string - specta forbids u64 across IPC,
    /// and the frontend formats it anyway.
    pub started_at: String,
    pub cases: Vec<CaseRecord>,
    /// "" for a supervised run (as always), "unattended" for a replay.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mode: String,
    /// Set once the run has been sent to Azure DevOps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published: Option<PublishedRun>,
    /// The name of the environment the run was made in, as it was then.
    /// `None` for a run saved before environments existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,
    /// Each pause the run made between batches (and before Batch 1, when it
    /// needs settings), in run order, with how it ended (`reset_wait`).
    /// Written only when there are any, so a run without pauses reads
    /// exactly as it always did.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resets: Vec<ResetRecord>,
    /// Each wait for the company network the run made, in run order, with
    /// how it ended. Written only when there are any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub network_pauses: Vec<NetworkPauseRecord>,
    /// "Keep a video of failed cases" was on, but the browser cannot record
    /// (`browser::recording::NOT_AVAILABLE`): said once for the run, not on
    /// any case. Left out when false, so older run files read the same.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub video_unavailable: bool,
    /// The cases whose test case had changed since their script was written
    /// when the run started. Left out when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed_cases: Vec<i32>,
}

impl LocalRun {
    /// What this run was over.
    pub fn scope(&self) -> RunScope {
        match &self.suite {
            Some(r) => RunScope::Suite(r.clone()),
            None => RunScope::Pbi(self.pbi_id),
        }
    }
}

/// One wait for the company network: the run found it gone before
/// `before_case_id` (or after that case failed) and waited `waited_ms`.
/// `outcome` is "resumed", "stopped" or "gave_up". Never a host or port.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct NetworkPauseRecord {
    pub before_case_id: i32,
    /// Milliseconds. A `u32` (specta refuses a 64-bit number across IPC).
    #[serde(default)]
    pub waited_ms: u32,
    #[serde(default)]
    pub outcome: String,
}

/// One pause a run made: before `before_case_id` ran, which opens batch
/// `batch`, a person was asked to set `set` (setting, value) and revert
/// `names` (`changed_by` gives, per name, the cases that changed it).
/// `waited_ms` is the wall time spent paused; `outcome` is "continued" or
/// "stopped". `batch` is 0 on a run saved before batches existed.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct ResetRecord {
    pub before_case_id: i32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub batch: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub set: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed_by: Vec<(String, Vec<i32>)>,
    /// Milliseconds. A `u32` (specta refuses a 64-bit number across IPC);
    /// a pause past 49 days reads as `u32::MAX`.
    #[serde(default)]
    pub waited_ms: u32,
    /// "continued" or "stopped".
    #[serde(default)]
    pub outcome: String,
}

/// `ResetRecord::outcome` when the person pressed Continue.
pub const RESET_CONTINUED: &str = "continued";
/// `ResetRecord::outcome` when the run ended at the reset point.
pub const RESET_STOPPED: &str = "stopped";
