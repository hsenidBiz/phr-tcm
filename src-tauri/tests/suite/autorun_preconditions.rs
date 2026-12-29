//! Auto Test preconditions: the records a case relies on, checked through the
//! flow machinery before the case signs in, and validated on every save.
//! See the design "Auto Test run safety" §2.

use crate::common::{cycle_flow_json, FakeStageDb};
use serde_json::{json, Value};
use std::path::Path;
use v2_lib::api_templates::flow::Flow;
use v2_lib::api_templates::flow_store;
use v2_lib::autorun::preconditions::{
    check_all, check_all_within, check_case, environment_db, for_run, not_met, problems, NoDb, PreconditionCheck,
    PreconditionDb, NEED_DB, NOT_CHECKED,
};
use v2_lib::autorun::{store, CaseScript, Precondition};

fn block<F: std::future::Future>(f: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(f)
}

fn cycle_flow() -> Flow {
    serde_json::from_value(cycle_flow_json()).unwrap()
}

/// A flow whose subject is the cycle's NAME, a string, so a value with
/// quotes in it can be sent through the substitution.
fn named_cycle_flow() -> Flow {
    serde_json::from_value(json!({
        "id": "pms-named-cycle",
        "title": "Named cycle",
        "module": "PMS / Performance Cycle",
        "subject": { "name": "cycleName", "type": "string" },
        "stages": [
            { "id": "setup", "title": "Cycle setup", "creates": true,
              "check": "SELECT 1 FROM PeoplesHR.perf_cycle WHERE cycle_name = {{cycleName}} /*setup*/" }
        ]
    }))
    .unwrap()
}

fn pre(flow: &str, stage: &str, value: Value, why: Option<&str>) -> Precondition {
    Precondition { flow: flow.into(), stage: stage.into(), value, why: why.map(str::to_string) }
}

fn publish(why: Option<&str>) -> Precondition {
    pre("pms-performance-cycle", "publish", json!(274), why)
}

fn script_with(case_id: i32, preconditions: Value) -> Value {
    json!({ "case_id": case_id, "title": "t", "preconditions": preconditions, "steps": [
        { "step_number": 1, "actions": [{ "kind": "check_text", "value": "ok" }] }
    ] })
}

fn save_flows(root: &Path) {
    flow_store::save(root, "acme", "Web", &cycle_flow()).unwrap();
    flow_store::save(root, "acme", "Web", &named_cycle_flow()).unwrap();
}

// ------------------------------------------------------------ at run time

#[test]
fn every_stage_done_lets_the_case_go_on() {
    let _g = crate::serial::activity_log();
    let db = FakeStageDb::new().answer("/*publish*/", Ok(true)).answer("/*rules*/", Ok(true));
    let both = [publish(None), pre("pms-performance-cycle", "rules", json!(274), None)];
    assert_eq!(block(check_all(&db, &[cycle_flow()], &both)), Ok(()));
    assert_eq!(db.calls().len(), 2, "each precondition is asked once");
}

#[test]
fn a_stage_not_done_blocks_the_case_with_the_designs_sentence() {
    let _g = crate::serial::activity_log();
    let db = FakeStageDb::new().answer("/*publish*/", Ok(false));
    assert_eq!(
        block(check_all(&db, &[cycle_flow()], &[publish(None)])),
        Err("precondition not met: Publish for 274 (Performance cycle wizard)".to_string())
    );
    assert_eq!(
        block(check_all(&db, &[cycle_flow()], &[publish(Some("the case opens a published cycle"))])),
        Err(
            "precondition not met: Publish for 274 (Performance cycle wizard) - the case opens a published cycle"
                .to_string()
        )
    );
    // A blank reason is no reason.
    assert_eq!(not_met("Publish", &json!("Q4"), "Wizard", Some("  ")), "precondition not met: Publish for Q4 (Wizard)");
}

#[test]
fn the_first_precondition_not_met_is_the_one_named_and_nothing_after_it_is_asked() {
    let _g = crate::serial::activity_log();
    let db = FakeStageDb::new().answer("/*rules*/", Ok(false)).answer("/*publish*/", Ok(true));
    let both = [pre("pms-performance-cycle", "rules", json!(274), None), publish(None)];
    assert_eq!(
        block(check_all(&db, &[cycle_flow()], &both)),
        Err("precondition not met: Evaluation rules for 274 (Performance cycle wizard)".to_string())
    );
    assert_eq!(db.calls().len(), 1);
}

#[test]
fn a_check_that_could_not_run_blocks_in_the_gates_words_with_no_sql_or_error_text() {
    let _g = crate::serial::activity_log();
    let db = FakeStageDb::new().answer("/*publish*/", Err("Login failed for user sa on tcp:db01".into()));
    let short = std::time::Duration::from_millis(20);
    let out = block(check_all_within(&db, &[cycle_flow()], &[publish(None)], short)).unwrap_err();
    assert_eq!(
        out,
        "precondition could not be checked: the check for Publish could not be run - see the activity folder in Settings, Logs"
    );
    for leak in ["SELECT", "Login failed", "db01", "tcp:"] {
        assert!(!out.contains(leak), "{leak} in {out}");
    }
    // A login refused is an answer, not a database out of reach: it would
    // be refused the same again, so it is never tried once more.
    assert_eq!(db.calls().len(), 1, "a refused login was asked again");
}

/// Only a database out of reach is worth asking again: a connection that
/// could not be made or was lost, or a login or check that timed out. A SQL
/// error, a refused login or an answer with no row count would come back
/// the same.
#[test]
fn only_a_database_out_of_reach_is_asked_again() {
    use v2_lib::api_templates::gate::unreachable;
    for gone in [
        "Sqlcmd: Error: Microsoft ODBC Driver 17 for SQL Server : Login timeout expired.",
        "Sqlcmd: Error: Microsoft ODBC Driver 17 for SQL Server : TCP Provider: No connection could be made because the target machine actively refused it.",
        "Sqlcmd: Error: Microsoft ODBC Driver 17 for SQL Server : A network-related or instance-specific error has occurred while establishing a connection to SQL Server.",
        "Sqlcmd: Error: Microsoft ODBC Driver 17 for SQL Server : Communication link failure.",
        "the check did not answer within 15 seconds",
        "sqlcmd did not answer within 30 s",
    ] {
        assert!(unreachable(gone), "not taken for out of reach: {gone}");
    }
    for answer in [
        "Msg 208, Level 16, State 1, Server db01, Line 1\nInvalid object name 'PeoplesHR.perf_cycle'.",
        "Msg 18456, Level 14, State 1, Server db01, Line 1\nLogin failed for user 'sa'.",
        "Login failed for user sa on tcp:db01",
        "the check's answer carried no row count",
        "sqlcmd could not be started: program not found",
    ] {
        assert!(!unreachable(answer), "taken for out of reach: {answer}");
    }

    let _g = crate::serial::activity_log();
    let short = std::time::Duration::from_millis(20);
    let sql_error = FakeStageDb::new().answer("/*publish*/", Err("Msg 208, Level 16, State 1\nInvalid object name 'x'.".into()));
    assert!(block(check_all_within(&sql_error, &[cycle_flow()], &[publish(None)], short)).is_err());
    assert_eq!(sql_error.calls().len(), 1, "a SQL error was asked again");
    let timed_out = FakeStageDb::new().answer("/*publish*/", Err("sqlcmd did not answer within 30 s".into()));
    assert!(block(check_all_within(&timed_out, &[cycle_flow()], &[publish(None)], short)).is_err());
    assert_eq!(timed_out.calls().len(), 2, "a check that timed out is tried once more");
}

/// A database that cannot be reached for its first `fails` reads (a VPN
/// link that flapped), then answers `then`.
struct Flaky {
    fails: usize,
    then: Result<bool, String>,
    calls: std::sync::Mutex<usize>,
}

impl Flaky {
    fn new(fails: usize, then: Result<bool, String>) -> Self {
        Flaky { fails, then, calls: std::sync::Mutex::new(0) }
    }
    fn calls(&self) -> usize {
        *self.calls.lock().unwrap()
    }
}

impl v2_lib::api_templates::gate::StageDb for Flaky {
    fn label(&self) -> String {
        "flaky-server/flaky-db".to_string()
    }
    async fn read(&self, _sql: &str) -> Result<bool, String> {
        let failing = {
            let mut n = self.calls.lock().unwrap();
            *n += 1;
            *n <= self.fails
        };
        if failing {
            Err("TCP Provider: No connection could be made".to_string())
        } else {
            self.then.clone()
        }
    }
}

/// Row 61: a check that could not be RUN (the database did not answer) is
/// tried once more after the retry wait, and the second answer decides. One
/// that ran and said "not done" is never asked again; a check failing
/// twice still blocks with the could-not-be-checked sentence.
#[test]
fn a_check_that_could_not_run_is_tried_once_more_before_it_blocks() {
    use std::time::{Duration, Instant};
    use v2_lib::autorun::preconditions::RETRY_AFTER;
    let _g = crate::serial::activity_log();
    assert_eq!(RETRY_AFTER, Duration::from_secs(3));
    let short = Duration::from_millis(40);

    let db = Flaky::new(1, Ok(true));
    let began = Instant::now();
    assert_eq!(block(check_all_within(&db, &[cycle_flow()], &[publish(None)], short)), Ok(()));
    assert_eq!(db.calls(), 2, "the second try's answer is the one taken");
    assert!(began.elapsed() >= short, "the second try came before the wait");

    let db = Flaky::new(1, Ok(false));
    assert_eq!(
        block(check_all_within(&db, &[cycle_flow()], &[publish(None)], short)),
        Err("precondition not met: Publish for 274 (Performance cycle wizard)".to_string())
    );
    assert_eq!(db.calls(), 2);

    // Not met is an answer: never tried again.
    let db = Flaky::new(0, Ok(false));
    assert!(block(check_all_within(&db, &[cycle_flow()], &[publish(None)], short)).is_err());
    assert_eq!(db.calls(), 1, "a check that ran and said not done was asked again");

    // Twice unreachable: blocked, in the gate's words.
    let db = Flaky::new(2, Ok(true));
    assert_eq!(
        block(check_all_within(&db, &[cycle_flow()], &[publish(None)], short)),
        Err("precondition could not be checked: the check for Publish could not be run - see the activity folder in Settings, Logs".to_string())
    );
    assert_eq!(db.calls(), 2, "tried once more, never a third time");
}

#[test]
fn each_check_is_recorded_in_the_activity_log_as_a_precondition() {
    let _l = crate::serial::log_tail();
    let _g = crate::serial::activity_log();
    let dir = tempfile::tempdir().unwrap();
    v2_lib::activity_log::init(dir.path().to_path_buf());
    let db = FakeStageDb::new().answer("/*publish*/", Ok(true));
    block(check_all(&db, &[cycle_flow()], &[publish(None)])).unwrap();
    let recs = crate::common::activity_records(dir.path(), "db");
    assert_eq!(recs.len(), 1);
    assert_eq!(recs[0]["purpose"], "precondition");
    assert_eq!(recs[0]["stage"], "publish");
    assert!(recs[0]["template"].is_null());
}

/// Review Focus 4: the value goes through the flow's own typed
/// substitution, quoted and escaped, never pasted into the check.
#[test]
fn a_value_with_quotes_goes_through_the_substitution() {
    let _g = crate::serial::activity_log();
    let db = FakeStageDb::new().answer("/*setup*/", Ok(true));
    let sly = "Q4 O'Brien'; DELETE FROM PeoplesHR.perf_cycle --";
    let p = pre("pms-named-cycle", "setup", json!(sly), None);
    assert_eq!(block(check_all(&db, &[named_cycle_flow()], &[p])), Ok(()));
    let calls = db.calls();
    assert_eq!(calls.len(), 1);
    assert!(
        calls[0].contains("cycle_name = N'Q4 O''Brien''; DELETE FROM PeoplesHR.perf_cycle --'"),
        "the value was not quoted and escaped: {}",
        calls[0]
    );
}

#[test]
fn a_flow_or_stage_gone_since_the_save_blocks_the_case_without_asking() {
    let _g = crate::serial::activity_log();
    let db = FakeStageDb::new();
    assert_eq!(
        block(check_all(&db, &[], &[publish(None)])),
        Err("precondition could not be checked: precondition 1: no flow pms-performance-cycle".to_string())
    );
    assert!(db.calls().is_empty());
}

fn blocked(why: &str) -> PreconditionCheck {
    PreconditionCheck { blocked: Some(why.to_string()), notice: None, ..Default::default() }
}

fn notice() -> PreconditionCheck {
    PreconditionCheck { blocked: None, notice: Some(NOT_CHECKED.to_string()), ..Default::default() }
}

#[test]
fn no_database_blocks_a_case_with_preconditions_and_never_one_without() {
    let dir = tempfile::tempdir().unwrap();
    let no_db: PreconditionDb<NoDb> = PreconditionDb::Missing(NEED_DB.to_string());
    assert_eq!(NEED_DB, "preconditions need a database chosen on the AI Bridge tab");
    assert_eq!(block(check_case(&no_db, dir.path(), "acme", "Web", &[publish(None)])), blocked(NEED_DB));
    assert_eq!(block(check_case(&no_db, dir.path(), "acme", "Web", &[])), PreconditionCheck::default());
}

/// While the Database Access module is off nothing is asked, the case is not
/// Blocked, and it says so - but only a case that has preconditions.
#[test]
fn with_reading_off_nothing_is_asked_and_the_case_goes_on_saying_so() {
    let _g = crate::serial::activity_log();
    assert_eq!(NOT_CHECKED, "preconditions were not checked: the Database Access module is off in Settings");
    let dir = tempfile::tempdir().unwrap();
    // The switch off: no database is resolved at all.
    let off = for_run(dir.path(), None, false);
    assert!(matches!(off, PreconditionDb::ReadingOff));
    assert_eq!(block(check_case(&off, dir.path(), "acme", "Web", &[publish(None)])), notice());
    assert_eq!(block(check_case(&off, dir.path(), "acme", "Web", &[])), PreconditionCheck::default());
}

/// With the switch on, `for_run` is the environment's database, as before.
#[test]
fn with_reading_on_the_environment_database_is_used() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("environments.json"),
        json!({ "active": "env-0000abcd", "environments": [
            { "id": "env-0000abcd", "name": "Default", "start_url": "", "allowed_origins": [],
              "db_id": "gone", "test_environment": false }
        ] })
        .to_string(),
    )
    .unwrap();
    match for_run(dir.path(), None, true) {
        PreconditionDb::Missing(why) => assert_eq!(why, NEED_DB),
        _ => panic!("the switch on with no database is no database"),
    }
}

/// The active environment names a database this build does not know, or
/// there is no store to look it up in: no database is chosen.
#[test]
fn an_environment_with_no_usable_database_is_no_database() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("environments.json"),
        json!({ "active": "env-0000abcd", "environments": [
            { "id": "env-0000abcd", "name": "Default", "start_url": "", "allowed_origins": [],
              "db_id": "gone", "test_environment": false }
        ] })
        .to_string(),
    )
    .unwrap();
    let store = v2_lib::db::MemoryStore::default();
    assert_eq!(environment_db(dir.path(), Some(&store)).err().as_deref(), Some(NEED_DB));
    assert_eq!(environment_db(dir.path(), None).err().as_deref(), Some(NEED_DB));
}

/// What the watched start says of case `id`: it has no setup, so no browser.
async fn watched(root: &Path, id: i32, db: impl FnOnce() -> PreconditionDb<FakeStageDb>) -> PreconditionCheck {
    let mut browsers = v2_lib::autorun::setup::NoBrowsers::<crate::common::ScriptedDriver>::default();
    v2_lib::commands::autorun::supervised_setup(
        &mut browsers, db, root, "acme", "Web", id, &crate::common::quick(), &std::sync::atomic::AtomicBool::new(false), std::time::Duration::from_secs(1), &[],
    )
    .await
}

/// What a missing fixed value adds to its sentence.
const CANNOT_BUILD: &str = ". A new record gets a new id, so this value cannot be built: give the script a setup";

#[test]
fn the_supervised_check_reads_the_script_and_asks_for_a_database_only_when_it_needs_one() {
    let _g = crate::serial::activity_log();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    save_flows(root);
    let go = PreconditionCheck::default();
    let never = || -> PreconditionDb<FakeStageDb> { panic!("the database was looked up for a case with no preconditions") };
    assert_eq!(block(watched(root, 1, never)), go.clone(), "no script");

    let plain: CaseScript = serde_json::from_value(script_with(2, json!([]))).unwrap();
    store::save_script(root, &plain).unwrap();
    assert_eq!(block(watched(root, 2, never)), go.clone(), "no preconditions");
    // No preconditions, no notice, even with reading off.
    let off = || -> PreconditionDb<FakeStageDb> { PreconditionDb::ReadingOff };
    assert_eq!(block(watched(root, 2, off)), go.clone());

    let needs: CaseScript = serde_json::from_value(script_with(3, json!([
        { "flow": "pms-performance-cycle", "stage": "publish", "value": 274 }
    ])))
    .unwrap();
    store::save_script(root, &needs).unwrap();
    let not_done = || PreconditionDb::Ready(FakeStageDb::new().answer("/*publish*/", Ok(false)));
    assert_eq!(
        block(watched(root, 3, not_done)),
        blocked(&format!("precondition not met: Publish for 274 (Performance cycle wizard){CANNOT_BUILD}"))
    );
    let done = || PreconditionDb::Ready(FakeStageDb::new().answer("/*publish*/", Ok(true)));
    assert_eq!(block(watched(root, 3, done)), go);
    let none = || -> PreconditionDb<FakeStageDb> { PreconditionDb::Missing(NEED_DB.to_string()) };
    assert_eq!(block(watched(root, 3, none)), blocked(NEED_DB));
    assert_eq!(block(watched(root, 3, off)), notice(), "reading off: a notice, not a block");
}

// ------------------------------------------------------------- on a save

#[test]
fn a_save_names_every_problem_one_sentence_each() {
    let flows = [cycle_flow()];
    let sent = [
        pre("pms-cycle", "publish", json!(274), None),
        pre("pms-performance-cycle", "published", json!(274), None),
        pre("pms-performance-cycle", "publish", Value::Null, None),
        pre("pms-performance-cycle", "publish", json!("274"), None),
        publish(None),
    ];
    assert_eq!(
        problems(&flows, &sent),
        vec![
            "precondition 1: no flow pms-cycle",
            "precondition 2: flow Performance cycle wizard has no stage published",
            "precondition 3: give the value the flow's checks take",
            "precondition 4: give the value the flow's checks take",
        ]
    );
    // A string subject wants a string that is not blank.
    let named = [named_cycle_flow()];
    assert_eq!(problems(&named, &[pre("pms-named-cycle", "setup", json!("  "), None)]).len(), 1);
    assert!(problems(&named, &[pre("pms-named-cycle", "setup", json!("Q4"), None)]).is_empty());
}

/// Every door a script comes in by - the editor, a file import, the
/// assistant's save and its repair - refuses a precondition the project
/// cannot check, and writes nothing.
#[tokio::test]
async fn every_save_path_refuses_a_precondition_it_cannot_check() {
    use crate::common::route_without_rules as route;
    use v2_lib::ai_bridge::BridgeContext;
    use v2_lib::autorun::store::{load_script, set_root};
    use v2_lib::commands::autorun::{import_scripts_from_path, save_script_from_editor};

    let _root = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("data");
    save_flows(&root);
    let bad = json!([
        { "flow": "pms-cycle", "stage": "publish", "value": 274 },
        { "flow": "pms-performance-cycle", "stage": "published" }
    ]);
    let expected = |id: i32| {
        format!(
            "case {id}: precondition 1: no flow pms-cycle; precondition 2: flow Performance cycle wizard has no stage published; precondition 2: give the value the flow's checks take"
        )
    };

    // The editor.
    let script: CaseScript = serde_json::from_value(script_with(7, bad.clone())).unwrap();
    assert_eq!(save_script_from_editor(&root, "acme", "Web", script).unwrap_err(), expected(7));
    assert!(load_script(&root, 7).unwrap().is_none());

    // A file import: all or nothing.
    let good = json!([{ "flow": "pms-performance-cycle", "stage": "publish", "value": 274 }]);
    let file = dir.path().join("bundle.json");
    std::fs::write(&file, json!([script_with(8, good.clone()), script_with(9, bad.clone())]).to_string()).unwrap();
    assert_eq!(import_scripts_from_path(&root, "acme", "Web", file.to_str().unwrap(), None).unwrap_err(), expected(9));
    assert!(load_script(&root, 8).unwrap().is_none());

    // The assistant's save, refused before it needs Azure DevOps.
    set_root(root.clone());
    let ctx = BridgeContext { org: "acme".into(), project: "Web".into(), ..BridgeContext::default() };
    let (status, out) = route(&ctx, None, "POST", "/autorun-script", &json!([script_with(10, bad.clone())]).to_string(), "1.0.0").await;
    assert_eq!((status, out), (400, expected(10)));
    assert!(load_script(&root, 10).unwrap().is_none());

    // A repair of a saved script cannot bring one in either.
    let saved: CaseScript = serde_json::from_value(script_with(11, good.clone())).unwrap();
    save_script_from_editor(&root, "acme", "Web", saved.clone()).unwrap();
    // As written: every save stamps saved_at.
    let saved = load_script(&root, 11).unwrap().unwrap();
    let body = json!({
        "scripts": [script_with(11, bad.clone())],
        "edits": [{ "case_id": 11, "steps": [], "why": "the cycle changed" }]
    });
    let (status, out) = route(&ctx, None, "POST", "/autorun-script", &body.to_string(), "1.0.0").await;
    assert_eq!((status, out), (400, expected(11)));
    assert_eq!(load_script(&root, 11).unwrap().unwrap(), saved, "the script on disk is unchanged");

    // A good one saves, and is kept on the script.
    assert_eq!(
        load_script(&root, 11).unwrap().unwrap().preconditions,
        vec![pre("pms-performance-cycle", "publish", json!(274), None)]
    );
}

// ------------------------------------------------------- old script files

/// Review Focus 5: a script file from before preconditions loads with none,
/// and a script with none saves exactly as it did.
#[test]
fn an_old_script_loads_unchanged_and_saves_byte_identical() {
    let old = json!({ "case_id": 1, "title": "t", "steps": [
        { "step_number": 1, "actions": [{ "kind": "check_text", "value": "ok" }] }
    ] });
    let sc: CaseScript = serde_json::from_value(old.clone()).unwrap();
    assert!(sc.preconditions.is_empty());
    assert_eq!(serde_json::to_value(&sc).unwrap(), old);
    assert!(!serde_json::to_string(&sc).unwrap().contains("preconditions"));

    let dir = tempfile::tempdir().unwrap();
    store::save_script(dir.path(), &sc).unwrap();
    assert_eq!(store::load_script(dir.path(), 1).unwrap().unwrap(), sc);

    // With some, they are written and read back.
    let with: CaseScript = serde_json::from_value(script_with(2, json!([
        { "flow": "pms-performance-cycle", "stage": "publish", "value": 274, "why": "it opens a published cycle" }
    ])))
    .unwrap();
    let text = serde_json::to_string(&with).unwrap();
    assert!(text.contains("\"preconditions\":[{\"flow\":\"pms-performance-cycle\",\"stage\":\"publish\",\"value\":274,\"why\":\"it opens a published cycle\"}]"), "{text}");
}

// ------------------------------------------------------------- the guide

#[test]
fn the_guide_teaches_preconditions() {
    let g = v2_lib::autorun::guide::autorun_guide();
    let section = g.split_once("## Preconditions").expect("the guide has no preconditions section").1;
    let section = section.split("\n## ").next().unwrap();
    for term in [
        "\"preconditions\"",
        "rely on a record built beforehand",
        "Add a precondition whenever",
        "list_api_templates",
        "precondition not met: Publish for 274 (Performance cycle wizard) - the case opens a published cycle",
        "precondition could not be checked: the check for Publish could not be run - see the activity folder in Settings, Logs",
        "is tried once more after 3 seconds",
        NEED_DB,
        NOT_CHECKED,
        "follow the Database Access module (Settings, Modules)",
        "precondition 1: no flow",
        "has no stage",
        "give the value the flow's checks take",
        "A repair keeps every precondition the script has, and may add new ones",
    ] {
        assert!(section.contains(term), "the preconditions section never says {term:?}");
    }
    assert!(!section.contains('\u{2014}'), "no em dashes in text an assistant reads");
    // The example precondition is one a save would take.
    let at = section.find("{ \"flow\"").unwrap();
    let end = at + section[at..].find('}').unwrap() + 1;
    let p: Precondition = serde_json::from_str(&section[at..end]).unwrap();
    assert!(problems(&[cycle_flow()], &[p]).is_empty());
}

// ------------------------------------------------ the save's note for undeclared records

use v2_lib::autorun::preconditions::{undeclared_record_note, UNDECLARED_RECORD};

fn naming(extra: Value, steps: Value) -> CaseScript {
    let mut v = json!({ "case_id": 7, "title": "t", "steps": steps });
    for (k, val) in extra.as_object().unwrap() {
        v[k] = val.clone();
    }
    serde_json::from_value(v).unwrap()
}

fn clicking(step: i32, selector: Value) -> Value {
    json!({ "step_number": step, "actions": [{ "kind": "click", "selector": selector }] })
}

#[test]
fn a_script_naming_a_test_record_without_preconditions_gets_one_note() {
    let s = naming(
        json!({}),
        json!([
            clicking(1, json!({ "role": "button", "name": "Save" })),
            clicking(3, json!({ "role": "button", "name": "Open AUTOTEST Review FY2026" })),
            clicking(4, json!({ "text": "AUTOTEST Other" })),
            clicking(5, json!({ "text": "AUTOTEST Other" })),
        ]),
    );
    assert_eq!(
        undeclared_record_note(&s, None, "AUTOTEST", &[]),
        Some(format!("names \"Open AUTOTEST Review FY2026\", \"AUTOTEST Other\" (from step 3) {UNDECLARED_RECORD}"))
    );
    // Only the steps a repair declares are read.
    assert_eq!(
        undeclared_record_note(&s, Some(&[4]), "AUTOTEST", &[]),
        Some(format!("names \"AUTOTEST Other\" (from step 4) {UNDECLARED_RECORD}"))
    );
    assert_eq!(undeclared_record_note(&s, Some(&[1]), "AUTOTEST", &[]), None);

    // More than three: three are shown, then how many more.
    let many = naming(
        json!({}),
        json!([
            clicking(1, json!({ "text": "AUTOTEST A" })),
            clicking(2, json!({ "text": "AUTOTEST B" })),
            clicking(3, json!({ "text": "AUTOTEST C" })),
            clicking(4, json!({ "text": "AUTOTEST D" })),
            clicking(5, json!({ "text": "AUTOTEST E" })),
        ]),
    );
    assert_eq!(
        undeclared_record_note(&many, None, "AUTOTEST", &[]),
        Some(format!("names \"AUTOTEST A\", \"AUTOTEST B\", \"AUTOTEST C\" and 2 more (from step 1) {UNDECLARED_RECORD}"))
    );
    assert!(UNDECLARED_RECORD.starts_with("but declares no precondition: "));
}

#[test]
fn no_note_when_a_precondition_or_setup_exists_or_the_record_is_typed() {
    let steps = json!([clicking(1, json!({ "role": "button", "name": "Open AUTOTEST Review FY2026" }))]);
    assert!(undeclared_record_note(&naming(json!({}), steps.clone()), None, "AUTOTEST", &[]).is_some());

    let with_pre = naming(
        json!({ "preconditions": [{ "flow": "pms-performance-cycle", "stage": "publish", "value": 274 }] }),
        steps.clone(),
    );
    assert_eq!(undeclared_record_note(&with_pre, None, "AUTOTEST", &[]), None);
    let with_setup = naming(json!({ "setup": { "fixture": "make-review" } }), steps.clone());
    assert_eq!(undeclared_record_note(&with_setup, None, "AUTOTEST", &[]), None);

    // A record the script typed and saved itself, in an earlier step, is
    // its own.
    let creating = |save: &str, value: &str| {
        naming(
            json!({}),
            json!([
                { "step_number": 1, "actions": [
                    { "kind": "fill", "selector": { "css": "#name" }, "value": value },
                    { "kind": "click", "selector": { "role": "button", "name": save } }
                ] },
                clicking(2, json!({ "role": "button", "name": "Open AUTOTEST Review FY2026" })),
            ]),
        )
    };
    assert_eq!(undeclared_record_note(&creating("Save", "AUTOTEST Review FY2026"), None, "AUTOTEST", &[]), None);
    assert_eq!(undeclared_record_note(&creating("Create review", "AUTOTEST Review FY2026"), None, "AUTOTEST", &[]), None);
    // The run's own prefix placeholder is the prefix.
    assert_eq!(undeclared_record_note(&creating("Save", "{{prefix}} Review FY2026"), None, "AUTOTEST", &[]), None);
    // A button that is no save word is not a save, unless the project says so.
    assert!(undeclared_record_note(&creating("Finish", "AUTOTEST Review FY2026"), None, "AUTOTEST", &[]).is_some());
    assert_eq!(
        undeclared_record_note(&creating("Finish", "AUTOTEST Review FY2026"), None, "AUTOTEST", &["finish".to_string()]),
        None
    );
    // A value that is not a test record of its own does not make one.
    assert!(undeclared_record_note(&creating("Save", "100"), None, "AUTOTEST", &[]).is_some());
    assert!(undeclared_record_note(&creating("Save", "Review"), None, "AUTOTEST", &[]).is_some());

    // Typed into a search box and never saved, or typed after the record
    // was used: the record was there before.
    let searched = naming(
        json!({}),
        json!([
            { "step_number": 1, "actions": [{ "kind": "fill", "selector": { "css": "#search" }, "value": "AUTOTEST Review" }] },
            clicking(2, json!({ "role": "button", "name": "Open AUTOTEST Review FY2026" })),
        ]),
    );
    assert!(undeclared_record_note(&searched, None, "AUTOTEST", &[]).is_some());
    let later = naming(
        json!({}),
        json!([
            clicking(1, json!({ "role": "button", "name": "Open AUTOTEST Review FY2026" })),
            { "step_number": 2, "actions": [
                { "kind": "fill", "selector": { "css": "#name" }, "value": "AUTOTEST Review FY2026" },
                { "kind": "click", "selector": { "role": "button", "name": "Save" } }
            ] },
        ]),
    );
    assert!(undeclared_record_note(&later, None, "AUTOTEST", &[]).is_some());

    // The prefix is a whole word, not the start of a longer one; nothing
    // with a placeholder is a record.
    let longer = naming(json!({}), json!([clicking(1, json!({ "text": "AUTOTESTS Review" }))]));
    assert_eq!(undeclared_record_note(&longer, None, "AUTOTEST", &[]), None);
    let placeholder = naming(json!({}), json!([clicking(1, json!({ "text": "AUTOTEST {{setup.review}}" }))]));
    assert_eq!(undeclared_record_note(&placeholder, None, "AUTOTEST", &[]), None);

    // The environment's own prefix is the one read, in any case.
    let qa = naming(json!({}), json!([clicking(1, json!({ "text": "Open qa-run Review" }))]));
    assert_eq!(undeclared_record_note(&qa, None, "AUTOTEST", &[]), None);
    assert_eq!(
        undeclared_record_note(&qa, None, "QA-RUN", &[]),
        Some(format!("names \"Open qa-run Review\" (from step 1) {UNDECLARED_RECORD}"))
    );
}

#[test]
fn a_literal_record_id_in_a_css_attribute_counts_as_a_record() {
    let literal = naming(json!({}), json!([clicking(2, json!({ "css": "div[data-cycle-id=\"11171\"]" }))]));
    assert_eq!(
        undeclared_record_note(&literal, None, "AUTOTEST", &[]),
        Some(format!("names \"div[data-cycle-id=\\\"11171\\\"]\" (from step 2) {UNDECLARED_RECORD}"))
    );
    let unquoted = naming(json!({}), json!([clicking(1, json!({ "css": "tr[data-cycle-id = 42] button" }))]));
    assert!(undeclared_record_note(&unquoted, None, "AUTOTEST", &[]).is_some());
    // An id attribute, or data-id, is one.
    for css in ["tr[id='42']", "li[data-id=\"7\"]", "li[DATA-Review-ID=\"7\"]"] {
        let s = naming(json!({}), json!([clicking(1, json!({ "css": css }))]));
        assert!(undeclared_record_note(&s, None, "AUTOTEST", &[]).is_some(), "{css}");
    }
    // Attributes that only end in the letters, and column and row ids, are not.
    for css in [
        "div[data-grid=\"3\"]",
        "div[data-valid=\"1\"]",
        "div[data-paid=\"0\"]",
        "th[data-col-id=\"2\"]",
        "th[data-column-id=\"2\"]",
        "tr[data-row-id=\"2\"]",
        "div[aria-id=\"4\"]",
    ] {
        let s = naming(json!({}), json!([clicking(1, json!({ "css": css }))]));
        assert_eq!(undeclared_record_note(&s, None, "AUTOTEST", &[]), None, "{css}");
    }
    let filled = naming(json!({}), json!([clicking(2, json!({ "css": "div[data-cycle-id=\"{{setup.cycle_id}}\"]" }))]));
    assert_eq!(undeclared_record_note(&filled, None, "AUTOTEST", &[]), None);
    // An attribute that is not an id, or an id that is not a number.
    let other = naming(
        json!({}),
        json!([clicking(1, json!({ "css": "div[data-tab=\"3\"]" })), clicking(2, json!({ "css": "div[data-cycle-id=\"abc\"]" }))]),
    );
    assert_eq!(undeclared_record_note(&other, None, "AUTOTEST", &[]), None);
}
