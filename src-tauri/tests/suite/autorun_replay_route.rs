//! An assistant's replay to a step (`POST /autorun-replay`).
//!
//! The browser side is a fake host (`ReplayHost`): the replay it runs and
//! the page it reads are recorded, so these tests see exactly when the
//! replay runs. The engine itself is `autorun_replay_to`'s.

use serde_json::{json, Value};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;
use v2_lib::ai_bridge::{
    after_ended_discovery, module_guard_for, autorun_replay_as, autorun_replay_with, route, AssistantReplay,
    BridgeContext, DiscoveryEnded, HostFuture, ReplayHost, ENDED_DISCOVERY_FIRST,
};
use v2_lib::autorun::agents::AgentKey;
use v2_lib::autorun::mapping_summary::MappingSummary;
use v2_lib::autorun::accounts::save_accounts;
use v2_lib::autorun::nav::{save_nav, ModulePath, NavFile};
use v2_lib::autorun::recipe::save_recipe;
use v2_lib::autorun::replay_to::{OneReplay, ReplayEnd, ReplayRequest, ALREADY_RUNNING};
use v2_lib::autorun::slots::SlotNo;
use v2_lib::autorun::{store, CaseScript};

const ID: i32 = 77;

fn leave_area() -> ModulePath {
    serde_json::from_value(json!({
        "module": "Leave",
        "area": "Leave",
        "clicks": [ { "role": "link", "name": "Leave", "exact": true } ],
        "arrived": "/hr/leave",
        "recorded": "2026-10-05T10:00:00Z"
    }))
    .unwrap()
}

/// Case 77: three one-click steps in the Leave area, run as `admin`.
fn script(no_save: bool) -> CaseScript {
    serde_json::from_value(json!({
        "case_id": ID,
        "title": "Leave request",
        "account": "admin",
        "area": "Leave",
        "no_save": no_save,
        "steps": [
            { "step_number": 1, "actions": [ { "kind": "click", "selector": { "css": "#s1" } } ] },
            { "step_number": 2, "actions": [ { "kind": "click", "selector": { "css": "#s2" } } ] },
            { "step_number": 3, "actions": [ { "kind": "click", "selector": { "css": "#s3" } } ] }
        ]
    }))
    .unwrap()
}

/// The project, its sign-in, its account, the Leave area and `script`.
fn project(root: &Path, script: &CaseScript) {
    save_nav(root, "acme", "Web", &NavFile { direct_urls: false, modules: vec![leave_area()], save_words: vec![], protected: vec![] })
        .unwrap();
    save_recipe(root, "acme", "Web", &common_recipe()).unwrap();
    save_accounts(root, &[crate::common::account()]).unwrap();
    store::save_script(root, script).unwrap();
}

fn common_recipe() -> v2_lib::autorun::recipe::SignInRecipe {
    crate::common::menu_recipe()
}

fn ctx() -> BridgeContext {
    BridgeContext { org: "acme".into(), project: "Web".into(), ..BridgeContext::default() }
}

/// What the app ran and what the page said.
struct FakeHost {
    replays: Mutex<Vec<(String, String, ReplayRequest)>>,
    /// The slot each replay was asked for, and each page read.
    slots: Mutex<Vec<SlotNo>>,
    /// The assistant each replay was asked for (`None`: the default caller).
    holders: Mutex<Vec<Option<AgentKey>>>,
    page_slots: Mutex<Vec<SlotNo>>,
    end: ReplayEnd,
    /// A discovery holds the browser: the replay ends it first.
    discovering: bool,
    /// The ended discovery was a mapping run with this summary.
    summary: Option<MappingSummary>,
    /// The ended discovery must not save: its guard stays on.
    no_save: bool,
    /// The browser would not open: the replay answers this `Err`.
    open_failed: Option<String>,
    /// The replay runs on until this is notified (a slow replay), holding
    /// the one replay slot as the assistant's, as the app's does; `None`
    /// ends it at once.
    release: Option<tokio::sync::Notify>,
    /// The page read after the replay ends waits until this is notified:
    /// the gap between the replay freeing its slot and its answer.
    hold_page: Option<tokio::sync::Notify>,
    /// The page it reads has a side menu, collapsed as the renderer collapses what the
    /// reader already has (`page_compact::collapse`).
    menu_page: bool,
    /// The replay holds the one replay slot, as the app's does, and runs
    /// on action 1 of step 2 until it is asked to stop (its slot's
    /// `replay_to::state(..).cancel`);
    /// then it ends as stopped at step 2.
    until_stopped: bool,
    /// The browser the replay leaves open, as the app says it.
    left_open: Option<v2_lib::autorun::replay_to::LeftOpen>,
    /// Where the app says the replay started.
    from: v2_lib::autorun::replay_to::ReplayFrom,
    /// What the replay made of a browser already signed in as the case's
    /// account, as the app says it.
    reuse: v2_lib::autorun::replay_to::Reuse,
    /// What the assistant had changed for testing when the replay ended.
    overrides: v2_lib::autorun::overrides::Overrides,
    /// What the replay built before its case.
    built: Vec<String>,
    /// The error messages it closed.
    closed: std::collections::BTreeMap<String, u32>,
    /// What the replay could not put back.
    lost: Vec<String>,
}

impl FakeHost {
    fn ending(end: ReplayEnd) -> Self {
        FakeHost {
            replays: Mutex::new(vec![]),
            slots: Mutex::new(vec![]),
            holders: Mutex::new(vec![]),
            page_slots: Mutex::new(vec![]),
            end,
            discovering: false,
            summary: None,
            no_save: false,
            open_failed: None,
            release: None,
            hold_page: None,
            menu_page: false,
            until_stopped: false,
            left_open: None,
            from: v2_lib::autorun::replay_to::ReplayFrom::Beginning,
            reuse: Default::default(),
            overrides: Default::default(),
            built: vec![],
            closed: Default::default(),
            lost: Vec::new(),
        }
    }
    fn ready() -> Self {
        Self::ending(ReplayEnd::Ready { case_id: ID, step: 3, notice: None, whole: None, cleanup: None })
    }
    fn replays(&self) -> Vec<ReplayRequest> {
        self.replays.lock().unwrap().iter().map(|r| r.2.clone()).collect()
    }
    fn slots(&self) -> Vec<SlotNo> {
        self.slots.lock().unwrap().clone()
    }
}

impl ReplayHost for FakeHost {
    fn replay(
        &self,
        slot: SlotNo,
        holder: Option<AgentKey>,
        organization: String,
        project: String,
        req: ReplayRequest,
    ) -> HostFuture<'_, Result<AssistantReplay, String>> {
        Box::pin(async move {
            self.replays.lock().unwrap().push((organization, project, req));
            self.slots.lock().unwrap().push(slot);
            self.holders.lock().unwrap().push(holder);
            if self.until_stopped {
                use std::sync::atomic::Ordering;
                use v2_lib::autorun::replay_to::{state, OneReplay};
                let _one = OneReplay::claim_for_assistant_in(slot).expect("a replay was already going");
                state(slot).note_progress(2, 2);
                let action: v2_lib::browser::actions::Action =
                    serde_json::from_value(json!({ "kind": "click", "selector": { "css": "#s2" } })).unwrap();
                state(slot).actions.began(1, 1, &action);
                while !state(slot).cancel.load(Ordering::SeqCst) {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                state(slot).actions.ended(true);
                return Ok(AssistantReplay {
                    end: ReplayEnd::Stopped { step: 2 },
                    discovery: DiscoveryEnded::default(),
                    left_open: self.left_open.clone(),
                    from: self.from,
                    reuse: self.reuse.clone(),
                    overrides: self.overrides.clone(),
                    built: self.built.clone(),
                    not_listed: vec![],
                    closed_errors: self.closed.clone(),
                    not_put_back: self.lost.clone(),
                });
            }
            if let Some(release) = &self.release {
                let _one = OneReplay::claim_for_assistant_in(slot).expect("a replay was already going");
                v2_lib::autorun::replay_to::state(slot).note_progress(2, 2);
                release.notified().await;
            }
            // As `replay_supervised` says a browser that would not open
            // after it ended the discovery.
            if let Some(why) = &self.open_failed {
                return Err(after_ended_discovery(self.discovering, why));
            }
            let discovery = DiscoveryEnded { ended: self.discovering, summary: self.summary.clone(), no_save: self.no_save, explore: None };
            Ok(AssistantReplay {
                end: self.end.clone(),
                discovery,
                left_open: self.left_open.clone(),
                from: self.from,
                reuse: self.reuse.clone(),
                overrides: self.overrides.clone(),
                built: self.built.clone(),
                not_listed: vec![],
                closed_errors: self.closed.clone(),
                not_put_back: self.lost.clone(),
            })
        })
    }
    fn page(&self, slot: SlotNo, _organization: String, _project: String) -> HostFuture<'_, (u16, String)> {
        Box::pin(async move {
            self.page_slots.lock().unwrap().push(slot);
            if let Some(hold) = &self.hold_page {
                hold.notified().await;
            }
            if self.menu_page {
                let page = "RootWebArea \"x\"
 navigation \"Side menu\"
  link \"Home\"
 main \"\"
  button \"Submit\"";
                let lines = page.lines().map(|l| (l.to_string(), ())).collect();
                let kept = v2_lib::autorun::page_compact::collapse(lines);
                return (200, kept.into_iter().map(|(t, _)| t).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("
"));
            }
            (200, "- button \"Submit\" [role=button name=\"Submit\"]".to_string())
        })
    }
}

/// A host for the detached replay, which outlives the call that started it.
fn leak(host: FakeHost) -> &'static FakeHost {
    Box::leak(Box::new(host))
}

/// How long a call waits for its replay in these tests.
const WAIT: Duration = Duration::from_secs(5);

fn body(step: i32) -> String {
    json!({ "case_id": ID, "step": step }).to_string()
}

// ---- the route ----------------------------------------------------------------

/// The assistant whose call it is travels to the host with its replay, so
/// the browser the replay opens is bound to it and nobody else; the default
/// caller (an older proxy, a test) passes none.
#[tokio::test]
async fn the_callers_key_reaches_the_host() {
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let key = AgentKey { id: "e".repeat(32), name: Some("writer".to_string()) };
    let host = leak(FakeHost::ready());
    let (status, text) = autorun_replay_as(Some(&key), &ctx(), SlotNo(1), &body(3), host, WAIT).await;
    assert_eq!(status, 200, "{text}");
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(2), host, WAIT).await;
    assert_eq!(status, 200, "{text}");
    assert_eq!(*host.holders.lock().unwrap(), vec![Some(key), None]);
    assert_eq!(host.slots(), vec![SlotNo(1), SlotNo::MAIN]);
}

/// A script marked must not save replays at once: nobody is asked, and its
/// no-save guard is what stops its saves (`guard_for_case`).
#[tokio::test]
async fn a_must_not_save_script_replays_without_asking() {
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(true));
    let host = leak(FakeHost::ready());
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    assert_eq!(status, 200, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["sentence"], "Started from the beginning. Replayed case 77 to step 3 - the browser is on the page before step 3 runs");
    assert_eq!(v["page"], "- button \"Submit\" [role=button name=\"Submit\"]");
    assert_eq!(host.replays(), vec![ReplayRequest { case_id: ID, step: 3, db_read_access: true }]);
    let replays = host.replays.lock().unwrap();
    assert_eq!((replays[0].0.as_str(), replays[0].1.as_str()), ("acme", "Web"));
}

/// Nothing of the old Allow prompt is left: no request registry, no event
/// and no command to answer it.
#[test]
fn nothing_asks_the_person_before_a_replay() {
    let norm = |s: &str| s.replace("
", "
");
    let lib = norm(include_str!("../../src/lib.rs"));
    let events = norm(include_str!("../../src/events.rs"));
    let bridge = norm(&crate::bridge_source::ai_bridge_source());
    for gone in ["AutorunReplayRequest", "auto_run_answer_replay_request", "replay_ask"] {
        assert!(!lib.contains(gone), "lib.rs still names {gone}");
        assert!(!events.contains(gone), "events.rs still names {gone}");
        assert!(!bridge.contains(gone), "ai_bridge.rs still names {gone}");
    }
}

#[tokio::test]
async fn a_normal_script_runs_without_asking() {
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let host = leak(FakeHost::ready());
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    assert_eq!(status, 200, "{text}");
    assert_eq!(host.replays().len(), 1);
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(v["page"].is_string(), "{v}");
}

/// A replay in a browser already signed in as its case's account says so
/// where a sign-in would have been, after where it started - on a stop
/// too, and never on a refusal (nothing ran).
#[tokio::test]
async fn a_replay_that_skipped_the_sign_in_says_it_went_straight_to_the_area() {
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let mut ready = FakeHost::ready();
    ready.reuse.went = Some("Leave".into());
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), leak(ready), WAIT).await;
    assert_eq!(status, 200, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        v["sentence"],
        "Started from the beginning. Signed in already: went to Leave. Replayed case 77 to step 3 - the browser is on the page before step 3 runs"
    );
    let mut stopped = FakeHost::ending(ReplayEnd::StoppedAt {
        phase: v2_lib::autorun::replay_to::ReplayPhase::Step,
        step: 2,
        why: "nothing matched #s2".into(),
        outcomes: vec![],
    });
    stopped.reuse.went = Some("Leave".into());
    let (_, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), leak(stopped), WAIT).await;
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["sentence"], "Started from the beginning. Signed in already: went to Leave. Replay stopped at step 2: nothing matched #s2");
}

/// A save the guard stopped while a signed-in browser went to the area is
/// said in the answer, before the replay's own sentence.
#[tokio::test]
async fn a_save_stopped_on_the_way_to_the_area_is_said() {
    use v2_lib::autorun::replay_to::save_stopped_line;
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let sentence = v2_lib::browser::save_guard::blocked("POST", "https://hr.example.internal/api/leave/save");
    let mut ready = FakeHost::ready();
    ready.reuse.save_stopped = Some(save_stopped_line("Leave", &sentence));
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), leak(ready), WAIT).await;
    assert_eq!(status, 200, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        v["sentence"],
        format!("Started from the beginning. Signed in already, but on the way to Leave: {sentence}. Signed in again and went once more. Replayed case 77 to step 3 - the browser is on the page before step 3 runs")
    );
}

/// A replay that stopped at a failure answers the page where it stopped,
/// as a replay that reached its step does, and `page: false` leaves it out
/// the same way.
#[tokio::test]
async fn a_replay_that_stops_at_a_failure_answers_the_page_there() {
    use v2_lib::ai_bridge::{without_page, PAGE_LEFT_OUT};
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let host = leak(FakeHost::ending(ReplayEnd::StoppedAt {
        phase: v2_lib::autorun::replay_to::ReplayPhase::Step,
        step: 2,
        why: "waited 15000ms and never saw heading \"Ready to Publish\"".into(),
        outcomes: vec![],
    }));
    let answer = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    assert_eq!(answer.0, 200, "{}", answer.1);
    let v: Value = serde_json::from_str(&answer.1).unwrap();
    assert_eq!(
        v,
        json!({
            "sentence": "Started from the beginning. Replay stopped at step 2: waited 15000ms and never saw heading \"Ready to Publish\"",
            "page": "- button \"Submit\" [role=button name=\"Submit\"]",
        })
    );
    let (_, text) = without_page(answer, &json!({ "case_id": ID, "step": 3, "page": false }).to_string());
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(v.get("page").is_none(), "{v}");
    assert_eq!(v["page_left_out"], PAGE_LEFT_OUT);
}

/// A replay that stopped while signing in answers its sentence alone: the
/// sign-in page's username field shows the account's login, and accounts
/// are named by key, never by login.
#[tokio::test]
async fn a_replay_that_stops_signing_in_answers_no_page() {
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let host = leak(FakeHost::ending(ReplayEnd::StoppedAt {
        phase: v2_lib::autorun::replay_to::ReplayPhase::SignIn,
        step: 1,
        why: "the signed-in marker never appeared".into(),
        outcomes: vec![],
    }));
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    assert_eq!(status, 200, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        v,
        json!({ "sentence": "Started from the beginning. Replay stopped while signing in: the signed-in marker never appeared" })
    );
}

/// A replay that was stopped, or whose browser closed under it, answers
/// its sentence alone: there is no page to read.
#[tokio::test]
async fn a_replay_that_stops_answers_its_sentence_without_a_page() {
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    for (end, sentence) in [
        (ReplayEnd::Stopped { step: 2 }, "Started from the beginning. The replay was stopped at step 2: it was asked to stop (Stop, Close browser or Release Auto Test browser)"),
        // The browser closing under it says so, and why, at step 1 too.
        (
            ReplayEnd::BrowserGone { step: 1, why: None, outcomes: vec![] },
            "Started from the beginning. Replay stopped at step 1: the Auto Test browser closed before the step finished (its window was closed, or it stopped answering), so the app let it go - replay again and a new browser opens",
        ),
    ] {
        let host = leak(FakeHost::ending(end));
        let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
        assert_eq!(status, 200, "{text}");
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v, json!({ "sentence": sentence }));
    }
    // A refusal the engine itself gives is the usual refusal.
    let host = leak(FakeHost::ending(ReplayEnd::Refused(ALREADY_RUNNING.into())));
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    assert_eq!((status, text.as_str()), (409, ALREADY_RUNNING));
}

#[tokio::test]
async fn refusals_before_running_never_ask_or_run() {
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());

    // No saved script.
    let host = leak(FakeHost::ready());
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    assert_eq!((status, text.as_str()), (409, "case 77 has no saved script"));

    // A step outside the script, on a must-not-save one: refused before
    // the person is asked.
    project(dir.path(), &script(true));
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(5), host, WAIT).await;
    assert_eq!((status, text.as_str()), (409, "step 5 is not in case 77's script (it has steps 1 to 3)"));

    // A replay already running.
    let one = OneReplay::claim().unwrap();
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    assert_eq!((status, text.as_str()), (409, ALREADY_RUNNING));
    drop(one);

    // A body without its fields.
    for bad in [json!({ "step": 3 }), json!({ "case_id": ID }), json!({ "case_id": "x", "step": 3 })] {
        let (status, _) = autorun_replay_with(&ctx(), SlotNo::MAIN, &bad.to_string(), host, WAIT).await;
        assert_eq!(status, 400, "{bad}");
    }

    assert!(host.replays().is_empty());
}

#[tokio::test]
async fn database_read_access_follows_the_db_query_switch() {
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let off = BridgeContext { disabled_tools: vec!["db_lookup".into(), "db_query".into()], ..ctx() };
    let host = leak(FakeHost::ready());
    let (status, _) = autorun_replay_with(&off, SlotNo::MAIN, &body(2), host, WAIT).await;
    assert_eq!(status, 200);
    assert_eq!(host.replays(), vec![ReplayRequest { case_id: ID, step: 2, db_read_access: false }]);
}

/// The route is an Auto Test one: gated with the others, and with no app
/// behind the bridge (a test, or before setup) it says so rather than
/// running anything.
#[tokio::test]
async fn the_route_is_gated_with_the_auto_run_routes() {
    assert!(module_guard_for("/autorun-replay", &Default::default()).is_some());
    assert!(module_guard_for("/autorun-replay", &v2_lib::modules::Module::ALL.into_iter().collect()).is_none());
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let (status, text) = route(&ctx(), None, "POST", "/autorun-replay", &body(2), "test").await;
    assert_eq!(status, 503, "{text}");
}

// ---- a discovery holding the browser ---------------------------------------

/// A replay that ended the assistant's discovery says so first; one that
/// found none answers as before.
#[tokio::test]
async fn the_replay_answer_says_the_discovery_was_ended() {
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    assert_eq!(
        ENDED_DISCOVERY_FIRST,
        "Ended your discovery first (what it mapped is kept); start a new one to explore again."
    );
    let ready = "Started from the beginning. Replayed case 77 to step 3 - the browser is on the page before step 3 runs";

    let host = leak(FakeHost { discovering: true, ..FakeHost::ready() });
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    assert_eq!(status, 200, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["sentence"], format!("{ENDED_DISCOVERY_FIRST} {ready}"));
    assert!(v["page"].is_string(), "{v}");
    assert_eq!(host.replays().len(), 1, "the replay did not run");

    // A stop after the end still says the discovery is over.
    let stopped = ReplayEnd::Stopped { step: 2 };
    let host = leak(FakeHost { discovering: true, ..FakeHost::ending(stopped) });
    let (_, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["sentence"], format!("{ENDED_DISCOVERY_FIRST} Started from the beginning. The replay was stopped at step 2: it was asked to stop (Stop, Close browser or Release Auto Test browser)"));

    let host = leak(FakeHost::ready());
    let (_, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["sentence"], ready);
}

/// What a replay built before its case is one line of the answer.
#[tokio::test]
async fn the_replay_answer_says_what_was_built() {
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let host = leak(FakeHost { built: vec!["Rating scale".into(), "Grade band".into()], ..FakeHost::ready() });
    let (_, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    let v: Value = serde_json::from_str(&text).unwrap();
    let sentence = v["sentence"].as_str().unwrap();
    assert!(sentence.ends_with("\nBuilt before the run: Rating scale, Grade band"), "{sentence}");

    let host = leak(FakeHost::ready());
    let (_, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    assert!(!text.contains("Built before the run"), "{text}");
}

/// So is an error message it closed.
#[tokio::test]
async fn the_replay_answer_says_an_error_message_was_closed() {
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let host = leak(FakeHost { closed: [("page load error".to_string(), 1)].into(), ..FakeHost::ready() });
    let (_, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    let v: Value = serde_json::from_str(&text).unwrap();
    let sentence = v["sentence"].as_str().unwrap();
    let said = "\nThe application's own error message was closed during the run: page load error. The result was not changed";
    assert!(sentence.ends_with(said), "{sentence}");
}

/// A replay that ended a no_save discovery says its guard stayed on for
/// this replay, and why, and that the next replay that may save is not
/// guarded.
#[tokio::test]
async fn the_replay_answer_says_a_no_save_discoverys_guard_stays_on() {
    use v2_lib::ai_bridge::DISCOVERY_GUARD_KEPT;
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    assert_eq!(
        DISCOVERY_GUARD_KEPT,
        "Its save guard stayed on for this replay, because the discovery was started without saving; your next replay of a case that may save is not guarded."
    );
    let ready = "Started from the beginning. Replayed case 77 to step 3 - the browser is on the page before step 3 runs";
    let host = leak(FakeHost { discovering: true, no_save: true, ..FakeHost::ready() });
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    assert_eq!(status, 200, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["sentence"], format!("{ENDED_DISCOVERY_FIRST} {DISCOVERY_GUARD_KEPT} {ready}"));
}

/// A mapping run the replay ended hands back its summary beside the
/// sentence, as `end_autorun_discovery` does; an ordinary one adds none.
#[tokio::test]
async fn a_replay_that_ended_a_mapping_run_answers_its_summary() {
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let summary: MappingSummary = serde_json::from_value(json!({
        "ran_at": 1, "modules": ["Leave"], "added": ["Leave Apply"], "updated": [], "unchanged": [], "unreached": [], "blocked_writes": 0
    }))
    .unwrap();
    let host = leak(FakeHost { discovering: true, summary: Some(summary.clone()), ..FakeHost::ready() });
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    assert_eq!(status, 200, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(v["sentence"].as_str().unwrap().starts_with(ENDED_DISCOVERY_FIRST), "{v}");
    assert_eq!(v["summary"], serde_json::to_value(&summary).unwrap());
    assert!(v["page"].is_string(), "{v}");

    // A stop after the end carries it too.
    let stopped = ReplayEnd::Stopped { step: 2 };
    let host = leak(FakeHost { discovering: true, summary: Some(summary.clone()), ..FakeHost::ending(stopped) });
    let (_, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["summary"], serde_json::to_value(&summary).unwrap());

    let host = leak(FakeHost { discovering: true, ..FakeHost::ready() });
    let (_, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(v.get("summary").is_none(), "{v}");
}

/// A browser that would not open after the replay ended the discovery
/// still says the discovery was ended; with none ended, it says only why.
#[tokio::test]
async fn a_browser_that_would_not_open_after_the_end_still_says_the_discovery_was_ended() {
    const WOULD_NOT_OPEN: &str = "the browser would not open - try again";
    assert_eq!(after_ended_discovery(true, WOULD_NOT_OPEN), format!("{ENDED_DISCOVERY_FIRST} {WOULD_NOT_OPEN}"));
    assert_eq!(after_ended_discovery(false, WOULD_NOT_OPEN), WOULD_NOT_OPEN);

    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    for (discovering, said) in
        [(true, format!("{ENDED_DISCOVERY_FIRST} {WOULD_NOT_OPEN}")), (false, WOULD_NOT_OPEN.to_string())]
    {
        let host = leak(FakeHost { discovering, open_failed: Some(WOULD_NOT_OPEN.into()), ..FakeHost::ready() });
        let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
        assert_eq!((status, text), (503, said));
    }

    // The app's own replay says it the same way.
    let source = crate::mcp_source::folder_text("commands/autorun", &["rs"]);
    let replay = &source[source.find("pub(crate) async fn replay_supervised").unwrap()..];
    let open = &replay[replay.find("open_if_none(app, &mut slot, n, by.opens_as())").unwrap()..];
    let open = &open[..open.len().min(300)];
    assert!(open.contains("after_ended_discovery(discovery.ended, &why)"), "{open}");
}

// ---- a replay that outlasts the call ----------------------------------------

/// A slow replay: one that runs until `host.release` is notified.
fn slow() -> &'static FakeHost {
    leak(FakeHost { release: Some(tokio::sync::Notify::new()), ..FakeHost::ready() })
}

/// The 202 a call answers while its replay still runs.
fn still_running_answer(text: &str) -> Value {
    let v: Value = serde_json::from_str(text).unwrap();
    assert_eq!(v["status"], "running", "{v}");
    v
}

/// Wait, up to 2 s in 5 ms steps, until `claimed` holds: the detached task a
/// call spawned has taken its slot and noted where it is. A fixed pause
/// passes on an idle machine and fails when the task is not polled for a
/// while, and the call answers 202 either way.
async fn until(what: &str, mut claimed: impl FnMut() -> bool) {
    for _ in 0..400 {
        if claimed() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(claimed(), "{what} did not happen within 2 s");
}

/// The call times out, says where the replay is, and a second call for the
/// same case and step waits on that same replay and takes its answer: the
/// replay ran once, and is never refused as already running.
#[tokio::test]
async fn a_replay_past_the_wait_answers_still_running_and_a_second_call_attaches() {
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    assert_eq!(v2_lib::ai_bridge::REPLAY_ANSWER_WAIT, Duration::from_secs(45));
    let host = slow();
    let short = Duration::from_millis(50);
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, short).await;
    assert_eq!(status, 202, "{text}");
    // The 202 above was given after `short`, whether or not the replay's task
    // had run by then. Once it has claimed the slot and noted where it is,
    // asking again attaches to it and says where it is now.
    until("the replay claiming its slot", || {
        v2_lib::autorun::replay_to::assistants_replay_running() && v2_lib::autorun::replay_to::progress() == (2, 2)
    })
    .await;
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, short).await;
    assert_eq!(status, 202, "{text}");
    let v = still_running_answer(&text);
    assert_eq!(
        v["sentence"],
        "still running, now at step 2 of 2 - call replay_autorun_to_step again with the same case (77) and step (3) to keep waiting"
    );
    assert_eq!((v["step"].as_i64(), v["of"].as_i64()), (Some(2), Some(2)));

    // Asked again: still running, still the same replay.
    let (status, _) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, short).await;
    assert_eq!(status, 202);

    // Asked again while it ends: this call takes its answer.
    let (c, b) = (ctx(), body(3));
    let (answered, ()) = tokio::join!(autorun_replay_with(&c, SlotNo::MAIN, &b, host, WAIT), async {
        tokio::time::sleep(Duration::from_millis(30)).await;
        host.release.as_ref().unwrap().notify_one();
    });
    assert_eq!(answered.0, 200, "{}", answered.1);
    let v: Value = serde_json::from_str(&answered.1).unwrap();
    assert!(v["sentence"].as_str().unwrap().starts_with("Started from the beginning. Replayed case 77 to step 3"), "{v}");
    assert_eq!(host.replays().len(), 1, "the second call started another replay");
}

/// While the assistant's replay runs, a replay of another case or step is
/// refused, naming what is running.
#[tokio::test]
async fn a_replay_of_another_step_while_one_runs_is_refused() {
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let host = slow();
    let (status, _) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, Duration::from_millis(30)).await;
    assert_eq!(status, 202);
    until("the replay claiming its slot", || v2_lib::autorun::replay_to::assistants_replay_running()).await;
    let other = leak(FakeHost::ready());
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(2), other, WAIT).await;
    assert_eq!((status, text.as_str()), (409, v2_lib::ai_bridge::replay_running_elsewhere(77, 3).as_str()));
    assert!(text.contains("case 77 to step 3"), "{text}");
    assert!(other.replays().is_empty(), "a second replay ran beside the first");

    // Let it end, and take its answer, so the slot is free again.
    host.release.as_ref().unwrap().notify_one();
    let (status, _) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    assert_eq!(status, 200);
    let (status, _) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(2), other, WAIT).await;
    assert_eq!(status, 200, "the slot was not freed once the answer was taken");
}

/// A replay asked for in a slot runs in that slot: the host is handed the
/// slot, the slot's own replay is the one claimed, kept and stopped, and
/// another slot's replay, stop and answer are not touched by it.
#[tokio::test]
async fn an_assistant_replay_runs_and_answers_in_its_own_slot() {
    use v2_lib::ai_bridge::{assistant_replay_of, autorun_replay_stop_with, NO_REPLAY_RUNNING};
    use v2_lib::autorun::replay_to::state;
    let _a = crate::serial::autorun();
    let _l = crate::serial::account_leases();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let one = SlotNo(1);
    // An answer an earlier test left in main is taken first.
    let _ = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), leak(FakeHost::ready()), WAIT).await;
    assert_eq!(assistant_replay_of(SlotNo::MAIN), None);

    let main_progress = v2_lib::autorun::replay_to::progress();
    let host = slow();
    let (status, text) = autorun_replay_with(&ctx(), one, &body(3), host, Duration::from_millis(50)).await;
    assert_eq!(status, 202, "{text}");
    // The 202 was given after 50 ms whether or not the replay's task had run;
    // wait for it to claim slot 1 and note where it is, then ask again for the
    // 202 that says so. Every check below is unchanged.
    until("slot 1's replay claiming its slot", || state(one).assistants_replay_running() && state(one).progress() == (2, 2)).await;
    let (status, text) = autorun_replay_with(&ctx(), one, &body(3), host, Duration::from_millis(50)).await;
    assert_eq!(status, 202, "{text}");
    assert_eq!(host.slots(), vec![one], "the host was not handed the slot");
    assert_eq!(assistant_replay_of(one), Some((ID, 3)));
    assert_eq!(assistant_replay_of(SlotNo::MAIN), None, "main keeps slot 1's replay");
    assert!(state(one).assistants_replay_running());
    assert!(!v2_lib::autorun::replay_to::is_running(), "main reads slot 1's replay as its own");
    assert_eq!(state(one).progress(), (2, 2));
    assert_eq!(v2_lib::autorun::replay_to::progress(), main_progress, "main's progress moved with slot 1's");
    // The 202 says where slot 1's replay is.
    let v = still_running_answer(&text);
    assert_eq!((v["step"].as_i64(), v["of"].as_i64()), (Some(2), Some(2)));

    // Main has nothing to stop, and slot 1's replay is not asked to.
    assert_eq!(autorun_replay_stop_with(SlotNo::MAIN, WAIT).await, (404, NO_REPLAY_RUNNING.to_string()));
    assert!(!state(one).cancel.load(std::sync::atomic::Ordering::SeqCst), "main's stop reached slot 1");

    // Main replays beside it: not refused for the other slot's replay.
    let beside = slow();
    let (status, _) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(2), beside, Duration::from_millis(50)).await;
    assert_eq!(status, 202);
    until("main's replay claiming its slot", || {
        v2_lib::autorun::replay_to::is_running() && v2_lib::autorun::replay_to::progress() == (2, 2)
    })
    .await;
    assert_eq!(beside.slots(), vec![SlotNo::MAIN]);
    assert!(v2_lib::autorun::replay_to::is_running() && state(one).is_running());

    // Each ends and answers in its own slot.
    host.release.as_ref().unwrap().notify_one();
    beside.release.as_ref().unwrap().notify_one();
    let (status, text) = autorun_replay_with(&ctx(), one, &body(3), host, WAIT).await;
    assert_eq!(status, 200, "{text}");
    assert!(text.contains("Replayed case 77 to step 3"), "{text}");
    assert_eq!(host.page_slots.lock().unwrap().clone(), vec![one], "the page was read in another slot");
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(2), beside, WAIT).await;
    assert_eq!(status, 200, "{text}");
    assert!(text.contains("Replayed case 77 to step"), "{text}");
    assert_eq!(beside.page_slots.lock().unwrap().clone(), vec![SlotNo::MAIN]);
    assert_eq!(assistant_replay_of(one), None, "the answer was taken");
    assert_eq!(autorun_replay_stop_with(one, WAIT).await, (404, NO_REPLAY_RUNNING.to_string()));
}

/// A refusal for a replay going in a slot other than main names THAT slot's
/// case and step, and a slot with no replay is refused for nothing: the
/// sentences read the run kept in the slot of the browser asked about.
#[tokio::test]
async fn a_refusal_for_a_replay_in_another_slot_names_that_slots_case_and_step() {
    use v2_lib::ai_bridge::{
        assistant_replay_going, replay_going_for_a_page_read, replay_going_for_a_release, replay_is_holding_the_browser,
        replay_running_refusal, supervised_page_within_in, REPLAY_GOING,
    };
    use v2_lib::autorun::replay_to::state;
    let _ag = crate::serial::agents(); // a release unbinds slots: agents first, as serial.rs orders them
    let _a = crate::serial::autorun();
    let _l = crate::serial::account_leases();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let one = SlotNo(1);
    // An answer an earlier test left in main is taken first.
    let _ = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), leak(FakeHost::ready()), WAIT).await;

    let host = slow();
    let (status, text) = autorun_replay_with(&ctx(), one, &body(3), host, Duration::from_millis(50)).await;
    assert_eq!(status, 202, "{text}");
    assert!(state(one).is_running() && !state(SlotNo::MAIN).is_running());

    // The page read, in slot 1, waits on slot 1's replay: its case and step.
    let (status, said) = supervised_page_within_in(one, "acme", "Web", 50, None).await;
    assert_eq!(status, 409, "{said}");
    assert_eq!(said, replay_going_for_a_page_read(one));
    assert!(said.contains(&format!("call replay_autorun_to_step with case {ID} and step 3")), "{said}");
    // Main has no replay: nothing is refused for slot 1's, and its sentence
    // names no case.
    assert!(replay_going_for_a_page_read(SlotNo::MAIN).contains("with the same case and step"));
    let (_, said) = supervised_page_within_in(SlotNo::MAIN, "acme", "Web", 50, None).await;
    assert_ne!(said, replay_going_for_a_page_read(SlotNo::MAIN), "main was refused for slot 1's replay");

    // The release and the reset, in slot 1: the same case and step, and the
    // assistant's own stop.
    let (status, said) = v2_lib::commands::autorun::release_for_assistant(one).await;
    assert_eq!((status, said.as_str()), (409, replay_going_for_a_release(one).as_str()));
    assert!(said.contains(&format!("case {ID} and step 3")) && said.contains("stop: true"), "{said}");
    assert!(assistant_replay_going(one) && !assistant_replay_going(SlotNo::MAIN));
    assert!(replay_running_refusal(one).ends_with("Or stop it first with replay_autorun_to_step and stop: true."));
    assert_eq!(replay_running_refusal(SlotNo::MAIN), v2_lib::commands::autorun::REPLAY_RUNNING_AT_RESET);
    let (status, said) = v2_lib::commands::autorun::reset_for_assistant(one, "acme", "Web").await;
    assert_eq!((status, said.as_str()), (409, replay_running_refusal(one).as_str()));
    // Main's release is not refused for slot 1's replay.
    let (status, said) = v2_lib::commands::autorun::release_for_assistant(SlotNo::MAIN).await;
    assert_eq!(status, 200, "{said}");

    // The probe-style refusal is slot 1's too.
    assert_eq!(replay_is_holding_the_browser(one), Some((409, REPLAY_GOING.to_string())));
    assert_eq!(replay_is_holding_the_browser(SlotNo::MAIN), None);

    host.release.as_ref().unwrap().notify_one();
    let (status, text) = autorun_replay_with(&ctx(), one, &body(3), host, WAIT).await;
    assert_eq!(status, 200, "{text}");
}

/// A replay that ends while no call is waiting keeps its answer for the
/// next call with the same case and step, which gets it at once; it is
/// handed over once.
#[tokio::test]
async fn the_answer_of_a_replay_that_ended_unwatched_goes_to_the_next_call() {
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let host = slow();
    let (status, _) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, Duration::from_millis(30)).await;
    assert_eq!(status, 202);
    host.release.as_ref().unwrap().notify_one();
    // Nobody waits while it ends.
    tokio::time::sleep(Duration::from_millis(50)).await;
    let (c, b) = (ctx(), body(3));
    let (status, text) = tokio::time::timeout(Duration::from_millis(500), autorun_replay_with(&c, SlotNo::MAIN, &b, host, WAIT))
        .await
        .expect("the kept answer was not handed over at once");
    assert_eq!(status, 200, "{text}");
    assert!(text.contains("Replayed case 77 to step 3"), "{text}");
    assert_eq!(host.replays().len(), 1);
}

// ---- stopping a replay (replay_autorun_to_step with stop: true) -------------

/// Row 33: the assistant's replay still going is stopped on request. The
/// call sets the replay's own stop (the one the person's Stop sets), waits
/// for it to end, and answers its sentence alone - stopped on request,
/// after which action of which step - with no page. The slot is free
/// again: the next replay starts afresh.
#[tokio::test]
async fn a_replay_going_is_stopped_on_request_and_says_where() {
    use v2_lib::ai_bridge::autorun_replay_stop_with;
    let _ag = crate::serial::agents(); // a release unbinds slots: agents first, as serial.rs orders them
    let _a = crate::serial::autorun();
    // The replay's step and action are process-wide: a replay of
    // `autorun_replay_to` (under the leases lock) would move them.
    let _l = crate::serial::account_leases();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    use v2_lib::autorun::replay_to::{left_open_line, LeftOpen};
    let left = LeftOpen { account: Some("admin".into()), by_assistant: true };
    let host = leak(FakeHost { until_stopped: true, left_open: Some(left.clone()), ..FakeHost::ready() });
    let (status, _) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, Duration::from_millis(50)).await;
    assert_eq!(status, 202, "the replay should still be going");

    // While the assistant's own replay goes, a reset and a release that
    // refuse name the stop tool.
    let (status, said) = v2_lib::commands::autorun::reset_for_assistant(v2_lib::autorun::slots::SlotNo::MAIN, "acme", "Web").await;
    assert_eq!(status, 409, "{said}");
    assert!(said.ends_with("Or stop it first with replay_autorun_to_step and stop: true."), "{said}");
    let (status, said) = v2_lib::commands::autorun::release_for_assistant(v2_lib::autorun::slots::SlotNo::MAIN).await;
    assert_eq!(status, 409, "{said}");
    assert!(said.contains("or replay_autorun_to_step with stop: true to stop it"), "{said}");

    let (status, text) = autorun_replay_stop_with(SlotNo::MAIN, WAIT).await;
    assert_eq!(status, 200, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    // The browser stays open, holding its account: said, as after any
    // replay that leaves it open.
    assert_eq!(
        v,
        json!({ "sentence": format!(
            "Started from the beginning. The replay of case 77 was stopped on request after action 1 of step 2
{}",
            left_open_line(&left)
        ) })
    );
    assert!(!v2_lib::autorun::replay_to::is_running());

    // Nothing runs now, and the answer was taken: the next replay is new.
    let (status, _) = autorun_replay_stop_with(SlotNo::MAIN, WAIT).await;
    assert_eq!(status, 404);
    let again = leak(FakeHost::ready());
    let (status, _) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), again, WAIT).await;
    assert_eq!(status, 200);
    assert_eq!(again.replays().len(), 1, "the stopped replay's answer was handed over again");
}

/// Where the stop was heard, said from the step and action the replay was
/// on: after an action, before a step's first action, or before step 1.
#[test]
fn a_stop_on_request_says_after_which_action_of_which_step() {
    use v2_lib::autorun::replay_to::stopped_on_request;
    assert_eq!(stopped_on_request(77, 2, 3, false, None), "the replay of case 77 was stopped on request after action 3 of step 2");
    // Heard inside action 3's own wait: it never finished.
    assert_eq!(
        stopped_on_request(77, 2, 3, true, None),
        "the replay of case 77 was stopped on request at action 3 of step 2, inside its wait"
    );
    assert_eq!(stopped_on_request(77, 2, 0, false, None), "the replay of case 77 was stopped on request before step 2's first action");
    assert_eq!(
        stopped_on_request(77, 0, 0, false, None),
        "the replay of case 77 was stopped on request before step 1, while the case was made ready (its preconditions, sign-in or trip to its area)"
    );
}

/// With no replay going there is nothing to stop: 404, and nothing is
/// asked to stop. A replay that already ended says how to collect its
/// answer.
#[tokio::test]
async fn stopping_with_no_replay_going_answers_404() {
    use v2_lib::ai_bridge::{autorun_replay_stop_with, NO_REPLAY_RUNNING};
    use v2_lib::autorun::replay_to::state;
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    // A replay of another test may have left its answer: taken first.
    let _ = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), leak(FakeHost::ready()), WAIT).await;
    state(SlotNo::MAIN).cancel.store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(autorun_replay_stop_with(SlotNo::MAIN, WAIT).await, (404, NO_REPLAY_RUNNING.to_string()));
    assert!(!state(SlotNo::MAIN).cancel.load(std::sync::atomic::Ordering::SeqCst), "a stop was asked with nothing going");
    assert_eq!(NO_REPLAY_RUNNING, "no replay is running - there is nothing to stop");
    // Through the bridge's route table too.
    let answer = route(&ctx(), None, "POST", "/autorun-replay-stop", "{}", "1.0.0").await;
    assert_eq!(answer.0, 404, "{}", answer.1);

    // Ended, its answer not yet collected: said, and kept for the replay call.
    let host = slow();
    let (status, _) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, Duration::from_millis(30)).await;
    assert_eq!(status, 202);
    host.release.as_ref().unwrap().notify_one();
    tokio::time::sleep(Duration::from_millis(50)).await;
    let (status, text) = autorun_replay_stop_with(SlotNo::MAIN, WAIT).await;
    assert_eq!(status, 404, "{text}");
    assert!(text.contains("call replay_autorun_to_step with case 77 and step 3 for its answer"), "{text}");
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    assert_eq!(status, 200, "{text}");
    assert_eq!(host.replays().len(), 1);
}

/// The person's own replay is theirs to stop: refused, and never asked to
/// stop.
#[tokio::test]
async fn the_persons_replay_is_not_stopped_by_the_assistant() {
    use v2_lib::ai_bridge::{autorun_replay_stop_with, PERSONS_REPLAY_GOING};
    use v2_lib::autorun::replay_to::state;
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let _ = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), leak(FakeHost::ready()), WAIT).await;
    let persons = OneReplay::claim().unwrap();
    assert_eq!(autorun_replay_stop_with(SlotNo::MAIN, WAIT).await, (409, PERSONS_REPLAY_GOING.to_string()));
    assert!(!state(SlotNo::MAIN).cancel.load(std::sync::atomic::Ordering::SeqCst), "the person's replay was asked to stop");
    drop(persons);
}

/// Between the assistant's replay freeing its slot and its answer (its page
/// still being read) nothing of the assistant's runs: a stop then asks
/// nothing to stop - not a replay the person starts in that gap, which
/// would otherwise end at once as stopped though they pressed nothing -
/// and waits for the answer, which is the finished replay's, with its page.
#[tokio::test]
async fn a_stop_between_the_replays_end_and_its_answer_stops_nothing() {
    use std::sync::atomic::Ordering;
    use v2_lib::ai_bridge::autorun_replay_stop_with;
    use v2_lib::autorun::replay_to::{is_running, state, stop_was_requested};
    let _a = crate::serial::autorun();
    let _l = crate::serial::account_leases();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let host = leak(FakeHost { hold_page: Some(tokio::sync::Notify::new()), ..FakeHost::ready() });
    let (status, _) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, Duration::from_millis(50)).await;
    assert_eq!(status, 202, "the answer should still be on its way");
    assert!(!is_running(), "the replay itself has ended");
    state(SlotNo::MAIN).cancel.store(false, Ordering::SeqCst);

    // Nothing runs: nothing is asked to stop.
    let (status, text) = autorun_replay_stop_with(SlotNo::MAIN, Duration::from_millis(30)).await;
    assert_eq!(status, 202, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["status"], "not_stopped", "{v}");
    assert_eq!(
        v["sentence"],
        "not asked to stop: the replay of case 77 to step 3 was not running a step (it was starting, or had ended and its answer was being made ready) - send replay_autorun_to_step stop: true again to stop it, or replay_autorun_to_step with case 77 and step 3 for its answer"
    );
    assert!(!state(SlotNo::MAIN).cancel.load(Ordering::SeqCst), "a stop was asked with nothing of the assistant's going");

    // The person presses Replay in that gap: their replay never hears it.
    let persons = OneReplay::claim().unwrap();
    let (status, _) = autorun_replay_stop_with(SlotNo::MAIN, Duration::from_millis(30)).await;
    assert_eq!(status, 202);
    assert!(!state(SlotNo::MAIN).cancel.load(Ordering::SeqCst), "the person's replay was asked to stop");
    assert!(!stop_was_requested(), "the person's replay would say it was stopped on request");
    drop(persons);

    // The page read ends: the stop call collects the finished answer.
    let (got, ()) = tokio::join!(autorun_replay_stop_with(SlotNo::MAIN, WAIT), async {
        tokio::time::sleep(Duration::from_millis(30)).await;
        host.hold_page.as_ref().unwrap().notify_one();
    });
    let (status, text) = got;
    assert_eq!(status, 200, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(v["sentence"].as_str().unwrap().contains("Replayed case 77 to step 3"), "{v}");
    assert!(v["page"].is_string(), "{v}");
}

/// A replay that has not heard the stop within the call's wait (an action
/// still waiting on the page) answers 202: asked to stop, where it is, and
/// how to keep waiting. Asked again once it ends, the call takes its answer.
#[tokio::test]
async fn a_stop_not_heard_within_the_wait_says_it_was_asked_and_how_to_wait() {
    use v2_lib::ai_bridge::autorun_replay_stop_with;
    let _a = crate::serial::autorun();
    // The replay's step and action are process-wide: a replay of
    // `autorun_replay_to` (under the leases lock) would move them.
    let _l = crate::serial::account_leases();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let host = slow();
    let (status, _) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, Duration::from_millis(30)).await;
    assert_eq!(status, 202);
    let (status, text) = autorun_replay_stop_with(SlotNo::MAIN, Duration::from_millis(50)).await;
    assert_eq!(status, 202, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["status"], "stopping", "{v}");
    assert_eq!(
        v["sentence"],
        "asked to stop: the replay of case 77 to step 3 ends once the action it is on finishes (now at step 2 of 2) - send replay_autorun_to_step stop: true again to wait for it"
    );
    assert!(v2_lib::autorun::replay_to::state(SlotNo::MAIN).cancel.load(std::sync::atomic::Ordering::SeqCst));
    host.release.as_ref().unwrap().notify_one();
    let (status, text) = autorun_replay_stop_with(SlotNo::MAIN, WAIT).await;
    assert_eq!(status, 200, "{text}");
    assert!(text.contains("Replayed case 77 to step 3"), "{text}");
}

/// An answer the stop tool collects honours the page choice of the replay
/// call that started it: `page: false` leaves the page out there too.
#[tokio::test]
async fn an_answer_collected_by_the_stop_keeps_the_replay_calls_page_choice() {
    use v2_lib::ai_bridge::{autorun_replay_stop_with, PAGE_LEFT_OUT};
    let _a = crate::serial::autorun();
    let _l = crate::serial::account_leases();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let host = slow();
    let no_page = json!({ "case_id": ID, "step": 3, "page": false }).to_string();
    let (status, _) = autorun_replay_with(&ctx(), SlotNo::MAIN, &no_page, host, Duration::from_millis(30)).await;
    assert_eq!(status, 202);
    let (status, _) = autorun_replay_stop_with(SlotNo::MAIN, Duration::from_millis(30)).await;
    assert_eq!(status, 202);
    host.release.as_ref().unwrap().notify_one();
    let (status, text) = autorun_replay_stop_with(SlotNo::MAIN, WAIT).await;
    assert_eq!(status, 200, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(v.get("page").is_none(), "{v}");
    assert_eq!(v["page_left_out"], PAGE_LEFT_OUT);
    assert!(v["sentence"].as_str().unwrap().contains("Replayed case 77 to step 3"), "{v}");
}

// ---- the browser a replay leaves open ---------------------------------------

/// A replay that leaves the browser open says so on a line of its own:
/// what that blocks for its account, and how to free it - the release and
/// a discovery for the assistant's own browser, the person for theirs. A
/// refused replay says nothing of it.
#[tokio::test]
async fn a_replay_that_leaves_the_browser_open_says_what_it_blocks() {
    use v2_lib::autorun::replay_to::{left_open_line, LeftOpen};
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let mine = LeftOpen { account: Some("admin".into()), by_assistant: true };
    assert_eq!(
        left_open_line(&mine),
        "The Auto Test browser stays open on this step, signed in: discovery actions and component saves are refused until start_autorun_discovery takes it over, and template runs as admin until a release (reset_autorun_browser) frees it (a discovery keeps its sign-in). Do not release it between replays: reset_autorun_browser's release is for a broken browser."
    );
    let nobody = LeftOpen { account: None, by_assistant: true };
    assert_eq!(
        left_open_line(&nobody),
        "The Auto Test browser stays open on this step: discovery actions and component saves are refused until start_autorun_discovery takes it over. Do not release it between replays: reset_autorun_browser's release is for a broken browser."
    );
    let theirs = LeftOpen { account: None, by_assistant: false };
    assert_eq!(
        left_open_line(&theirs),
        "The person's Auto Test browser stays open on this step: discovery actions and component saves are refused until the person closes it."
    );

    let host = leak(FakeHost { left_open: Some(mine.clone()), ..FakeHost::ready() });
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    assert_eq!(status, 200, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        v["sentence"],
        format!("Started from the beginning. Replayed case 77 to step 3 - the browser is on the page before step 3 runs\n{}", left_open_line(&mine))
    );

    let stopped = ReplayEnd::StoppedAt {
        phase: v2_lib::autorun::replay_to::ReplayPhase::Step,
        step: 2,
        why: "nothing matched #s2".into(),
        outcomes: vec![],
    };
    let host = leak(FakeHost { left_open: Some(theirs.clone()), ..FakeHost::ending(stopped) });
    let (_, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(v["sentence"].as_str().unwrap().ends_with(&left_open_line(&theirs)), "{v}");

    let host = leak(FakeHost { left_open: Some(mine), ..FakeHost::ending(ReplayEnd::Refused("no".into())) });
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    assert_eq!((status, text.as_str()), (409, "no"));
    // A replay that was stopped (Stop, Close, Release) says nothing of a
    // browser that may be closing behind the answer.
    let host = leak(FakeHost { left_open: Some(left_open_mine()), ..FakeHost::ending(ReplayEnd::Stopped { step: 2 }) });
    let (_, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(!v["sentence"].as_str().unwrap().contains("stays open"), "{v}");
}

/// A stopped replay has no words of its trip: what it could not put back is
/// added to what the assistant is told.
#[tokio::test]
async fn a_stopped_replay_tells_the_assistant_what_could_not_be_put_back() {
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let lost = vec!["the side could not be put back".to_string()];
    let host = leak(FakeHost { lost, ..FakeHost::ending(ReplayEnd::Stopped { step: 2 }) });
    let (_, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(v["sentence"].as_str().unwrap().contains(". the side could not be put back"), "{v}");
}

fn left_open_mine() -> v2_lib::autorun::replay_to::LeftOpen {
    v2_lib::autorun::replay_to::LeftOpen { account: Some("admin".into()), by_assistant: true }
}

// ---- carrying on from where the last replay stood ---------------------------

/// The answer says where the replay started: carried on from step K, or
/// from the beginning; already standing before the step, it says so and
/// that nothing ran, with the page.
#[tokio::test]
async fn the_answer_says_where_the_replay_started() {
    use v2_lib::autorun::replay_to::ReplayFrom;
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));

    let host = leak(FakeHost { from: ReplayFrom::CarriedOn(2), ..FakeHost::ready() });
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    assert_eq!(status, 200, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        v["sentence"],
        "Carried on from step 2. Replayed case 77 to step 3 - the browser is on the page before step 3 runs"
    );

    let host = leak(FakeHost { from: ReplayFrom::AlreadyThere, ..FakeHost::ready() });
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    assert_eq!(status, 200, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        v["sentence"],
        "The browser is already standing before step 3 of case 77: nothing ran. To run it again from the beginning, call reset_autorun_browser first."
    );
    assert!(v["page"].is_string(), "{v}");
}

// ---- an answer nobody took ---------------------------------------------------

/// A slow replay asked for once with a short wait, so it answers 202, then
/// let end while nobody waits.
async fn ended_unwatched(wait: Duration) -> &'static FakeHost {
    let host = slow();
    let (status, _) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, wait).await;
    assert_eq!(status, 202);
    host.release.as_ref().unwrap().notify_one();
    tokio::time::sleep(Duration::from_millis(20)).await;
    host
}

/// An answer nobody took is handed over only while it is fresh: no older
/// than twice the call's wait (90 s with `REPLAY_ANSWER_WAIT`), the script
/// not saved since the replay started, and the browser not used since it
/// ended. Otherwise the old answer is dropped and a new replay starts.
#[tokio::test]
async fn an_answer_nobody_took_is_handed_over_only_while_fresh() {
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let short = Duration::from_millis(30);

    // Too old: past twice the wait.
    let first = ended_unwatched(short).await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    let again = leak(FakeHost::ready());
    let (status, _) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), again, short).await;
    assert_eq!(status, 200);
    assert_eq!((first.replays().len(), again.replays().len()), (1, 1), "an old answer was handed over");

    // The script saved since the replay started.
    let first = ended_unwatched(short).await;
    let mut resaved = script(false);
    resaved.saved_at = Some("2026-10-13T00:00:00Z".into());
    store::save_script(dir.path(), &resaved).unwrap();
    let again = leak(FakeHost::ready());
    let (status, _) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), again, WAIT).await;
    assert_eq!(status, 200);
    assert_eq!((first.replays().len(), again.replays().len()), (1, 1), "an answer from before a save was handed over");

    // The browser used since it ended.
    let first = ended_unwatched(short).await;
    v2_lib::commands::autorun::note_session_use();
    let again = leak(FakeHost::ready());
    let (status, _) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), again, WAIT).await;
    assert_eq!(status, 200);
    assert_eq!((first.replays().len(), again.replays().len()), (1, 1), "an answer from before a use was handed over");

    // Fresh: handed over, and nothing new runs.
    let first = ended_unwatched(short).await;
    let again = leak(FakeHost::ready());
    let (status, _) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), again, WAIT).await;
    assert_eq!(status, 200);
    assert_eq!((first.replays().len(), again.replays().len()), (1, 0));
}

/// While a replay holds the browser, a page read, a probe, a try and the
/// assistant's End discovery answer 409 at once rather than wait on it.
#[tokio::test]
async fn calls_that_need_the_browser_are_refused_at_once_while_a_replay_runs() {
    use v2_lib::ai_bridge::REPLAY_GOING;
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    let one = OneReplay::claim().unwrap();
    let probe = json!({ "selector": "#x" }).to_string();
    let try_body = json!({ "case_id": ID, "action": { "kind": "click", "selector": { "css": "#x" } } }).to_string();
    for (method, path, body) in [
        ("GET", "/autorun-page", String::new()),
        ("POST", "/autorun-probe", probe),
        ("POST", "/autorun-try", try_body),
        ("POST", "/autorun-discover-end", "{}".to_string()),
    ] {
        let answer = tokio::time::timeout(Duration::from_secs(2), route(&ctx(), None, method, path, &body, "test"))
            .await
            .unwrap_or_else(|_| panic!("{path} waited on the replay"));
        if path == "/autorun-page" {
            // A page read says what to call instead, and why it is not read.
            assert_eq!(answer, (409, v2_lib::ai_bridge::replay_going_for_a_page_read(v2_lib::autorun::slots::SlotNo::MAIN)), "{path}");
            assert!(answer.1.contains("call replay_autorun_to_step"), "{}", answer.1);
            assert!(answer.1.contains("hands back the page"), "{}", answer.1);
            continue;
        }
        assert_eq!(answer, (409, REPLAY_GOING.to_string()), "{path}");
    }
    drop(one);
    assert_eq!(REPLAY_GOING, "a replay is going - call replay_autorun_to_step with the same case and step to wait for it");
}

/// While a step runs, the 202 says which action it is on, for how long, and
/// that its action failed and the replay ends at that step (a step stops
/// at its first failed action, so there is never a second); a replay never
/// retries.
/// Before any action has begun it says only the step, as before.
#[test]
fn still_running_names_the_action_and_the_failures_so_far() {
    use v2_lib::ai_bridge::replay_still_running_answer;
    use v2_lib::autorun::runner::ActionNow;
    let on = ActionNow {
        index: 2,
        of: 4,
        kind: "click".into(),
        target: "button \"Save\"".into(),
        since: Some(std::time::Instant::now() - Duration::from_secs(12)),
        failed: 1,
        stopped_inside: false,
    };
    let v = replay_still_running_answer(77, 3, 2, 2, &on, None);
    assert_eq!(v["status"], "running");
    assert_eq!(
        v["sentence"],
        "still running, now at step 2 of 2, on action 2 of 4 (click button \"Save\") for 12 s, action 2 failed - the replay ends at this step - call replay_autorun_to_step again with the same case (77) and step (3) to keep waiting"
    );
    assert_eq!(v["action"]["index"], 2);
    assert_eq!(v["action"]["of"], 4);
    assert_eq!(v["action"]["kind"], "click");
    assert_eq!(v["action"]["seconds"], 12);
    assert_eq!(v["failed_in_step"], 1);
    assert_eq!(v["retries"], false);

    let none = replay_still_running_answer(77, 3, 0, 0, &ActionNow::default(), None);
    assert_eq!(
        none["sentence"],
        "still running, now signing in and going to the case's area - call replay_autorun_to_step again with the same case (77) and step (3) to keep waiting"
    );
    assert!(none.get("action").is_none());
}
// ---- what the assistant changed for testing --------------------------------

/// Review Focus 5: a replay that passes while test headers and cookies are
/// in place says it passed with them, naming them, so it is never taken for
/// a normal run; one that stops says what is changed; once the reset has
/// taken them away (`overrides::undo`, what `reset_autorun_browser` runs)
/// the answer is plain again.
#[tokio::test]
async fn a_replay_that_passes_with_test_changes_says_so_and_after_a_reset_is_plain() {
    use v2_lib::autorun::overrides::{undo, Overrides};
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let mut changed = Overrides::default();
    changed.headers.insert("X-Feature".into(), "beta".into());
    changed.cookies.insert(
        "culture".into(),
        v2_lib::autorun::overrides::SetCookie { domain: "hr.example.internal".into(), path: "/".into(), value: "fr-FR".into() },
    );

    let mut ready = FakeHost::ready();
    ready.overrides = changed.clone();
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), leak(ready), WAIT).await;
    assert_eq!(status, 200, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    let sentence = v["sentence"].as_str().unwrap();
    assert!(
        sentence.ends_with("\nPassed with these changes in place: header X-Feature; cookie culture."),
        "{sentence}"
    );

    // A replay that stopped names the changes too, as every answer does.
    let mut stopped = FakeHost::ending(ReplayEnd::StoppedAt {
        phase: v2_lib::autorun::replay_to::ReplayPhase::Step,
        step: 2,
        why: "nothing matched #s2".into(),
        outcomes: vec![],
    });
    stopped.overrides = changed.clone();
    let (_, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(2), leak(stopped), WAIT).await;
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        v["sentence"],
        "Started from the beginning. Replay stopped at step 2: nothing matched #s2\nChanged for testing: header X-Feature; cookie culture."
    );

    // A replay the app refused names them too, read under its lock.
    let mut refused = FakeHost::ending(ReplayEnd::Refused("the person's Auto Test browser is open".into()));
    refused.overrides = changed.clone();
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(4), leak(refused), WAIT).await;
    assert_eq!(status, 409);
    assert_eq!(text, "the person's Auto Test browser is open\nChanged for testing: header X-Feature; cookie culture.");

    // A refusal before the replay took the browser names them as last
    // published.
    v2_lib::commands::autorun::show_overrides(&changed);
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &json!({ "case_id": 999, "step": 1 }).to_string(), leak(FakeHost::ready()), WAIT).await;
    v2_lib::commands::autorun::show_overrides(&Overrides::default());
    assert_eq!(status, 409, "{text}");
    assert!(text.ends_with("\nChanged for testing: header X-Feature; cookie culture."), "{text}");

    // The reset takes them away; the next replay's answer is plain.
    let mut d = crate::common::ScriptedDriver::new(|_, _| Ok(json!({})));
    let mut after = changed;
    assert!(undo(&mut d, &mut after).await.is_empty());
    assert!(after.is_empty(), "{after:?}");
    let mut ready = FakeHost::ending(ReplayEnd::Ready { case_id: ID, step: 1, notice: None, whole: None, cleanup: None });
    ready.overrides = after;
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(1), leak(ready), WAIT).await;
    assert_eq!(status, 200, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["sentence"], "Started from the beginning. Replayed case 77 to step 1 - the browser is on the page before step 1 runs");
}

/// A replay that starts from the beginning because the browser's last
/// replay was another case's and did something carrying on could not
/// trust says why, in one sentence.
#[tokio::test]
async fn the_answer_says_why_it_did_not_carry_on_from_another_case() {
    use v2_lib::autorun::replay_to::{ReplayFrom, Reuse};
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let reuse = Reuse { not_carried: Some("case 12 saved something after the shared steps.".into()), ..Reuse::default() };
    let host = leak(FakeHost { from: ReplayFrom::Beginning, reuse, ..FakeHost::ready() });
    let (status, text) = autorun_replay_with(&ctx(), SlotNo::MAIN, &body(3), host, WAIT).await;
    assert_eq!(status, 200, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        v["sentence"],
        "Started from the beginning: case 12 saved something after the shared steps. Replayed case 77 to step 3 - the browser is on the page before step 3 runs"
    );
}

/// The page a replay answers goes through the page compaction for the
/// assistant that asked: the same reader is told an unchanged side menu in
/// one line, another reader or `page: "full"` gets it whole.
#[tokio::test]
async fn a_replays_page_is_compacted_for_its_reader_and_page_full_gives_it_whole() {
    let _m = crate::serial::page_menu();
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    store::set_root(dir.path().to_path_buf());
    project(dir.path(), &script(false));
    let slot = SlotNo(1);
    v2_lib::autorun::page_compact::forget(slot);
    let key = AgentKey { id: "e".repeat(32), name: Some("writer".to_string()) };
    let other = AgentKey { id: "f".repeat(32), name: None };
    let host = leak(FakeHost { menu_page: true, ..FakeHost::ready() });
    let page = |answer: (u16, String)| -> String {
        assert_eq!(answer.0, 200, "{}", answer.1);
        serde_json::from_str::<Value>(&answer.1).unwrap()["page"].as_str().unwrap().to_string()
    };
    async fn ask(who: &AgentKey, body: String, host: &'static FakeHost) -> (u16, String) {
        autorun_replay_as(Some(who), &ctx(), SlotNo(1), &body, host, WAIT).await
    }
    assert!(page(ask(&key, body(3), host).await).contains("link \"Home\""), "the first answer is whole");
    let again = page(ask(&key, body(2), host).await);
    assert!(again.contains("unchanged since the last answer") && !again.contains("link \"Home\""), "{again}");
    let whole = page(ask(&key, json!({ "case_id": ID, "step": 3, "page": "full" }).to_string(), host).await);
    assert!(whole.contains("link \"Home\""), "page full: {whole}");
    assert!(page(ask(&other, body(2), host).await).contains("link \"Home\""), "another reader was told nothing");
    v2_lib::autorun::page_compact::forget(slot);
}
