//! Typed tauri-specta events the backend streams to the frontend.
//! Every event here must stay listed in `specta_builder()`'s
//! `collect_events![]` — an unregistered event panics on emit.

/// Emitted once per queue item while submit_queue runs.
#[derive(Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct SubmitProgress {
    pub index: u32,
    pub total: u32,
    pub title: String,
    /// "created" | "updated" | "failed"
    pub action: String,
}

/// Emitted when a submit_queue call ends, by any route (finished, refused,
/// failed, panicked), after its running mark is gone.
#[derive(Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct UploadEnded {
    pub organization: String,
    pub pbi_id: i32,
}

/// Emitted by submit_queue when the PBI had NO area-matched test plan and
/// one was created on the fly, before the upload proceeds - the frontend
/// tells the user so plans never appear out of nowhere.
#[derive(Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct PlanCreated {
    pub plan_name: String,
}

/// Emitted by submit_queue when the PBI had no requirement suite and one
/// could not be created - typically no permission on the plan(s) for its
/// area. The cases still upload and link to the PBI; the frontend says
/// so, loudly, because a warning in the log was how 197 cases once landed
/// with no suite and nobody knew.
#[derive(Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct SuiteNotCreated {
    pub reason: String,
}

/// Emitted after an upload when the suite's spec order or the suggested
/// run order could not be saved. The upload itself still succeeded; the
/// reason says which order is missing and that Suite Management can set it.
#[derive(Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct RunOrderNotSaved {
    pub reason: String,
}

/// Which walk a `SuiteScanProgress` belongs to. Two screens listen to the
/// one event, and each wants only its own walk: Run Tests the search for a
/// PBI's suite, Search Suites the read of every plan's suites.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum ScanKind {
    /// Looking for one PBI's requirement suite.
    Suite,
    /// Reading every plan with its suites.
    Plans,
}

/// Which of the data an assistant adds through the AI bridge changed. The
/// Auto Test screen reads each kind from its own queries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum AutorunDataKind {
    Areas,
    Components,
    Map,
    MappingSummary,
    Quirks,
    TestFiles,
    Proposals,
    SignInProposal,
    Divergences,
    /// The environments list: an assistant changed an environment's account
    /// lookup, so an open Edit environments shows it.
    Environments,
    /// The discovery recordings list: one was kept or removed.
    Recordings,
    /// The saved accounts: an assistant synced their passwords or added some.
    Accounts,
}

/// Emitted after a successful write to that data, whoever made it, so the
/// Auto Test screen reads it again without a reload.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct AutorunDataChanged {
    pub kinds: Vec<AutorunDataKind>,
}

/// Emitted once a switch of environment has landed, after Rust's Auto Test
/// folder, the environments file and the bridge all name the new one. Every
/// screen that shows per-environment Auto Test data reads it again, and an
/// editor open on the old environment's data closes.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct AutorunEnvironmentChanged {
    pub env_id: String,
    /// The label of the assistant that switched; `None` when the person did.
    pub by_assistant: Option<String>,
    /// The AI tools whose own "always allow" could not be made to match
    /// after an assistant's switch. Empty for the person's own.
    pub allow_failed: Vec<String>,
}

/// Emitted while test plans are being scanned for suites, so Run Tests and
/// the Suites browser can show "Scanning plans X of Y" instead of a bare
/// skeleton. `kind` says which walk this is. `pages` is set only while the
/// walk is waiting on one large plan alone: how many pages of that plan's
/// suite list have been read so far. `project` is the project the walk is
/// in, and `pbi_id` the PBI a `suite` walk is looking for (none for
/// `plans`): a screen listens only to the walk it is waiting on, since
/// the person can move to another PBI or project while an earlier walk is
/// still running.
#[derive(Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct SuiteScanProgress {
    pub done: u32,
    pub total: u32,
    pub pages: Option<u32>,
    pub kind: ScanKind,
    pub pbi_id: Option<i32>,
    pub project: Option<String>,
}

impl SuiteScanProgress {
    pub fn of(
        kind: ScanKind,
        project: &str,
        pbi_id: Option<i32>,
        p: crate::ado::single_flight::ScanProgress,
    ) -> Self {
        Self {
            done: p.done,
            total: p.total,
            pages: p.pages,
            kind,
            pbi_id,
            project: Some(project.to_string()),
        }
    }
}

/// Emitted when work items have been newly assigned to the signed-in
/// user. The frontend decides how to surface them: a toast when the app
/// has focus, an OS notification when it doesn't.
#[derive(Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct WorkAssigned {
    pub items: Vec<crate::assigned_watch::AssignedItem>,
}

/// Emitted when the JSON file an import is following changes on disk -
/// once per real content change, never on a save that rewrote the same
/// bytes. `stamp` is the new fingerprint (see filewatch.rs).
#[derive(Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct WatchedFileChanged {
    pub path: String,
    pub stamp: String,
}

/// Emitted while an update package downloads, so the banner can show a bar
/// instead of a spinner that says nothing about how long is left.
///
/// `total` is exact - the size the release feed gives. `downloaded` is that
/// share of it implied by `percent`, which Velopack floors to the nearest
/// 5%, so it steps rather than counts. Bytes are f64 because u64 is not
/// exportable over these bindings; an installer is nowhere near the limit
/// where a double stops being exact.
#[derive(Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct UpdateProgress {
    pub percent: i32,
    pub downloaded: f64,
    pub total: f64,
}

/// Emitted when `begin_test_case_writing` settles on where the finished
/// JSON will be written. The frontend starts watching that path straight
/// away, so the file folds into the queue the moment the assistant writes
/// it instead of waiting to be imported by hand.
#[derive(Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct IntakeOutputPath {
    pub path: String,
    /// The PBI the file belongs to when the sender knows it (a queued upload); `None` means the PBI in the bar.
    pub pbi: Option<i32>,
}

/// Emitted when a clear of a feature stopped the file watches inside it. The
/// webview drops each watch and the queue rows it owns, so a case moved to
/// History cannot be uploaded afterwards. `paths` are the watched files as the
/// webview keys them.
#[derive(Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct WatchesStopped {
    pub paths: Vec<String>,
}

/// Emitted when the HTML report's comment box autosaves a note back over
/// the loopback listener - the frontend writes it into local storage.
#[derive(Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct CaseNoteSaved {
    pub org: String,
    pub case_id: i32,
    pub text: String,
}

/// Emitted when a comment typed in the report page has been written into a
/// DRAFT case. The file (when there is one) is already updated; this is
/// what keeps the queue in the app showing the same text.
///
/// `stamp` is the file's new fingerprint, so the frontend can move its
/// watch snapshot forward - the watcher stays silent about our own write,
/// so nothing else would.
#[derive(Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct DraftCommentSaved {
    /// The file it was written into, empty for a case with no file.
    pub path: String,
    pub stamp: String,
    /// Identity, matching the frontend's `caseKey` rule.
    pub id: Option<i32>,
    pub title: String,
    /// The row's occurrence key, as the page had it (see NotePayload::key).
    pub key: String,
    /// The PBI the page was made for.
    pub pbi_id: Option<i32>,
    pub text: String,
}

/// Emitted when the whole-set comment for one file has been written.
#[derive(Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct DraftGeneralCommentSaved {
    pub path: String,
    pub stamp: String,
    pub text: String,
}

/// Emitted when Azure DevOps has asked the app to slow down and
/// `ado::throttle::note_server_delay` has started a fresh hold on it - see
/// that function for why this is not a 429 handler. ADO's limit is per
/// *user*, not per app, so by the time this fires the same slowdown may
/// already be reaching the user's browser tabs and git operations with no
/// explanation. The frontend says so, and points at the Settings pacing
/// control that can hand some of the shared budget back.
///
/// Only fired for a hold that is new or longer than the one already in
/// force - see the `if extend` guard around the emit - so one long import
/// getting repeatedly told to slow down raises this once per hold, not
/// once per response.
#[derive(Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct SlowdownRequested {
    /// Seconds the pacer is holding requests for, after the 30s cap.
    pub secs: u32,
}

/// Emitted as an unattended run moves: once when a case's browser is
/// opening, once per step as it starts, once when the case is done.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct ReplayProgress {
    pub run_id: String,
    /// 0-based position in the selection.
    pub index: u32,
    pub total: u32,
    pub case_id: i32,
    pub title: String,
    /// "opening", "signing_in", "module", "step" or "done"
    pub phase: String,
    /// Meaningful for "step", "signing_in" (0) and "module" (-1).
    pub step_number: i32,
    /// How many steps the script has - the same on every phase of a case.
    pub steps: u32,
    /// Meaningful for "done".
    pub proposed: String,
}

/// Emitted as the supervised browser replays a case to a step: once before
/// each step runs, `step` of `of` (the step before the one replayed to).
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct AutorunReplayProgress {
    pub case_id: i32,
    pub step: i32,
    pub of: i32,
}

/// Emitted when a replay changes the supervised browser under the panes:
/// it opened one (`opened`, nobody signed in yet), or signed it in as
/// `account` - the account's key, never its login. A pane showing another
/// case hears that its own sign-in no longer holds.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct AutorunSessionChanged {
    pub opened: bool,
    pub account: Option<String>,
}

/// Emitted when a discovery starts or ends in the Auto Test browser: while
/// `active`, the assistant is exploring the app there and Auto Test's own
/// runs and Open browser wait for it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct AutorunDiscoveryChanged {
    pub active: bool,
}

/// Emitted when the assistants the Assistants card lists, or what any of
/// them is doing, changed: the whole list, by number, sent at most once a
/// second (`commands::autorun_slots::spawn_agents_watch`). It carries labels
/// and account keys only, never an agent's id or pid, a login, a host or an
/// address.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct AutorunAgentsChanged {
    pub agents: Vec<crate::commands::autorun_slots::AgentView>,
    /// A sign-in trial running in the check browser, by environment name only.
    pub trial: Option<crate::autorun::signin_trial::SignInTrial>,
}

/// Emitted, at most once a second, when an assistant's save, proposal or try
/// was recorded (`commands::assistant_activity::spawn_assistant_activity_watch`):
/// the timeline reloads. It carries nothing.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct AssistantActivityChanged {}

/// Emitted when an unattended run pauses before a batch: before case
/// `before_case_id` runs, which opens batch `batch`, a person sets each
/// setting in `set` to its value and reverts `names` (`changed_by` gives,
/// per name, the cases that changed it), then answers with
/// `auto_run_answer_reset`. `remaining` is every case still to run, the
/// next one first. Case ids, names and values only: never a host, an
/// address or a password. The screen supplies the titles from its own case
/// list.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct AutorunResetNeeded {
    pub run_id: String,
    pub before_case_id: i32,
    pub batch: u32,
    pub set: Vec<(String, String)>,
    pub names: Vec<String>,
    pub changed_by: Vec<(String, Vec<i32>)>,
    pub remaining: Vec<i32>,
}

/// An unattended run started waiting for the company network, or stopped
/// waiting. `waiting: true` when it starts; `waiting: false` with `ended`
/// ("resumed", "stopped" or "gave_up") when it is over. Never the database
/// server's host or port.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct AutorunNetworkWait {
    pub run_id: String,
    pub before_case_id: i32,
    pub waiting: bool,
    pub give_up_after_s: u32,
    pub ended: Option<String>,
}

/// Emitted while a module path or a sign-in is being recorded: one per
/// captured click, one per text field typed into (a sign-in only), one
/// when the signed-in check is picked (a sign-in only), one per click or
/// field that could not be named, and one if the recording browser went
/// away. Carries locator words only, never a login and never anything
/// typed.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct RecordingEvent {
    /// "click", "field", "marker", "unreadable" or "closed"
    pub kind: String,
    /// 1-based position of a captured step ("click" or "field"); 0
    /// otherwise.
    pub index: u32,
    /// The step in words (`link "Leave"`, `textbox "Email"`), for "click",
    /// "field" and "marker".
    pub readable: String,
    /// Why, for "unreadable" and "closed".
    pub detail: String,
    /// A "field" that is a password field. Says which field, never what
    /// was typed into it.
    pub password: bool,
    /// A "marker" picked inside a menu.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub in_menu: bool,
}

/// Emitted when an assistant's prove or run of an API template changed
/// what is saved - the template itself, or its run history - so the API
/// Templates tab reloads its list.
#[derive(Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct ApiTemplatesChanged {
    /// The template's id.
    pub id: String,
}

/// Emitted when the report the Crystal Reports screen shows may have
/// changed: an assistant opened, edited or created one, or drew a new
/// preview. The screen reads the open report again; `path` is the report
/// that is open now, `None` if none is.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct CrystalReportChanged {
    pub path: Option<String>,
}

/// Emitted whenever Auto Test scripts on disk change: saved, edited,
/// repaired, marked, cleared or deleted, by the person, the assistant or a
/// replay. `case_ids` are the cases whose script changed; the Auto Test
/// screen reads those again, so a change shows without a reload.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct AutorunScriptsChanged {
    pub case_ids: Vec<i32>,
}

/// Emitted when a skill's workspace changed (a file written, a stage marked),
/// so a screen showing that feature reads it again. `feature` is the
/// workspace folder name.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct SkillWorkspaceChanged {
    pub feature: String,
}

/// How far a publish to the wiki has got, after the person's yes: `done` of
/// `total` writes, `step` what the next one is. `finished` comes once, last,
/// on success and on every failure. Names no path, file, page text or address.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct SkillPublishProgress {
    pub feature: String,
    pub done: u32,
    pub total: u32,
    pub step: crate::skills::events::PublishStep,
    pub finished: bool,
}

/// Emitted when the question an assistant asked the person appears, is
/// answered, times out or is dropped. `pending` is whether one is waiting.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct SkillAskChanged {
    pub pending: bool,
}

/// A skill preview page was defined, replaced or removed (`id`); Skill previews reads its list again.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct SkillPageChanged {
    pub id: String,
}

/// One line of a Playwright tab repo command's output (`pw_repo::process`),
/// ANSI escapes stripped.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct PwOutput {
    pub run: u32,
    pub line: String,
    /// The ask and environment of the new repo's command; `None` for the
    /// current repo's.
    pub ask: Option<String>,
    pub env: Option<String>,
}

/// A Playwright tab repo command ended, after its last `PwOutput`. `code`
/// is its exit code; `None` when it was stopped, or ended without one.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct PwDone {
    pub run: u32,
    pub code: Option<i32>,
}

/// Emitted while How To Use downloads, so Settings can show "12 of 31 MB".
/// Bytes; u32 because specta refuses u64, and the zip is capped at 200 MB.
/// `total` is the zip's size (the server's, else the release's json).
#[derive(Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct GuideProgress {
    pub received: u32,
    pub total: u32,
}


/// Emitted after each delete of a Clean up of test-made drafts, so the
/// dialog shows each result as it comes: the draft's kind and id (two
/// kinds may share an id), and `outcome`, `deleted` or the sentence the
/// delete failed with.
#[derive(Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct AutorunCleanupProgress {
    pub done: u32,
    pub total: u32,
    pub kind: String,
    pub id: String,
    pub outcome: String,
}
