//! Environments: one named website, database and default password, one of
//! them active. The store is a plain JSON file under the Auto Test root; the
//! default password lives only in the secret store (`MemoryStore` here -
//! a test must never write to the real Credential Manager).

use std::path::Path;
use v2_lib::commands::autorun_record::RecorderClaim;
use v2_lib::commands::autorun_replay::OneAtATime;
use v2_lib::commands::environments::{
    clear_default_password_with, list_view, refuse_switch, remove_with, save_with, set_active_with,
    set_default_password_with, EnvInput, SWITCH_BUSY, SWITCH_SUPERVISED_OPEN, SWITCH_TEMPLATE_RUNNING,
};
use v2_lib::db::credentials::{MemoryStore, SecretStore};
use v2_lib::environments::*;

fn known() -> Vec<String> {
    ["dev-read", "dev-login", "qa-read", "own"].iter().map(|s| s.to_string()).collect()
}

fn env(id: &str, name: &str, start_url: &str) -> Environment {
    Environment {
        id: id.into(),
        name: name.into(),
        start_url: start_url.into(),
        allowed_origins: vec![],
        db_id: "dev-read".into(),
        test_environment: false,
        test_prefix: "AUTOTEST".into(),
        db_auto_approve: false,
        password_expiry_query: String::new(),
        active_session_query: String::new(),
        reset_expired_passwords: false,
        account_lookup: Default::default(),
        seeder: Default::default(),
    }
}

fn file(envs: Vec<Environment>) -> EnvFile {
    EnvFile { active: envs[0].id.clone(), environments: envs, auto_approve_adopted: false, playwright_export: None }
}

fn input(name: &str) -> EnvInput {
    EnvInput {
        id: String::new(),
        name: name.into(),
        start_url: String::new(),
        allowed_origins: vec![],
        db_id: "qa-read".into(),
        test_environment: false,
        test_prefix: None,
        password_expiry_query: None,
        active_session_query: None,
        account_lookup: None,
        seeder: None,
    }
}

/// A root with Default already made, plus a second environment `QA`.
fn two_envs(root: &Path) -> (String, String) {
    let first = load_or_init(root, Some("dev-read")).unwrap().active;
    let after = save_env(root, env("", "QA", ""), &known()).unwrap();
    let qa = after.environments.iter().find(|e| e.name == "QA").unwrap().id.clone();
    (first, qa)
}

#[test]
fn first_load_creates_default_and_moves_accounts() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let accounts = r#"[{"key":"hr.sup","label":"Supervisor","username":"sup1","password":"pw-Zq9"}]"#;
    std::fs::write(root.join("accounts.json"), accounts).unwrap();

    let f = load_or_init(root, Some("qa-read")).unwrap();
    assert_eq!(f.environments.len(), 1);
    let d = &f.environments[0];
    assert_eq!(d.name, "Default");
    assert_eq!(d.db_id, "qa-read");
    assert_eq!(d.start_url, "");
    assert!(!d.test_environment);
    assert_eq!(f.active, d.id);
    assert!(d.id.starts_with("env-") && d.id.len() == 12, "{}", d.id);
    assert!(d.id[4..].chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)), "{}", d.id);

    let copied = std::fs::read_to_string(root.join("accounts").join(format!("{}.json", d.id))).unwrap();
    assert!(copied.contains("sup1"), "{copied}");

    // The second call reads the file - it does not make another Default.
    let again = load_or_init(root, Some("dev-read")).unwrap();
    assert_eq!(again, f);
    assert_eq!(active_id(root).unwrap(), d.id);
    assert_eq!(active(root).unwrap().name, "Default");
}

/// Once Default holds the copy, the machine-wide list (passwords) and the
/// old session files (live cookies) are dead weight and go. The
/// per-environment session folders are not touched.
#[test]
fn the_move_to_default_removes_the_old_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let accounts = r#"[{"key":"hr.sup","label":"Supervisor","username":"sup1","password":"pw-Zq9"}]"#;
    std::fs::write(root.join("accounts.json"), accounts).unwrap();
    std::fs::create_dir_all(root.join("sessions").join("env-0000000a")).unwrap();
    std::fs::write(root.join("sessions").join("hr.sup.json"), "{}").unwrap();
    std::fs::write(root.join("sessions").join("env-0000000a").join("keep.json"), "{}").unwrap();

    let id = load_or_init(root, Some("qa-read")).unwrap().active;

    let copied = std::fs::read_to_string(root.join("accounts").join(format!("{id}.json"))).unwrap();
    assert!(copied.contains("sup1"), "{copied}");
    assert!(!root.join("accounts.json").exists(), "the old machine-wide list is removed");
    assert!(!root.join("sessions").join("hr.sup.json").exists(), "the old session files are removed");
    assert!(root.join("sessions").join("env-0000000a").join("keep.json").is_file(), "folders are not touched");
}

/// Nothing is removed unless the move happened: a copy that cannot be made
/// leaves the old list where it was, for the next start to try again.
#[test]
fn a_move_that_fails_keeps_the_old_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("accounts.json"), "[]").unwrap();
    std::fs::create_dir_all(root.join("sessions")).unwrap();
    std::fs::write(root.join("sessions").join("hr.sup.json"), "{}").unwrap();
    // A FILE where the accounts folder must go: the copy cannot be made.
    std::fs::write(root.join("accounts"), "not a folder").unwrap();

    assert!(load_or_init(root, None).is_err());
    assert!(!root.join("environments.json").exists());
    assert!(root.join("accounts.json").is_file());
    assert!(root.join("sessions").join("hr.sup.json").is_file());
}

/// Allowed sites are only used together with an environment's address, so
/// saving them without one is refused rather than saved and ignored.
#[test]
fn allowed_sites_need_an_address() {
    let mut e = env("env-00000001", "Dev", "");
    e.allowed_origins = vec!["https://sso.x".into()];
    let err = validate(&file(vec![e.clone()]), &known()).unwrap_err();
    assert_eq!(err, "Also allowed needs a website address - leave both empty to use the sign-in recipe's");

    e.start_url = "https://x/login".into();
    e.allowed_origins = vec!["https://sso.x".into()];
    assert_eq!(validate(&file(vec![e]), &known()), Ok(()));

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let before = load_or_init(root, Some("dev-read")).unwrap();
    let mut d = before.environments[0].clone();
    d.allowed_origins = vec!["https://sso.x".into()];
    assert!(save_env(root, d.clone(), &known()).is_err());
    assert_eq!(load_or_init(root, None).unwrap(), before, "nothing was saved");
    // Blank lines are not sites: they are tidied away before the check.
    d.allowed_origins = vec!["   ".into()];
    assert!(save_env(root, d, &known()).is_ok());
}

#[test]
fn first_load_without_a_chosen_database_uses_the_first_preset() {
    let dir = tempfile::tempdir().unwrap();
    let f = load_or_init(dir.path(), None).unwrap();
    assert_eq!(f.environments[0].db_id, v2_lib::db_defaults::DB_PRESETS[0].id);
    // Nothing to copy: no accounts file appears from nowhere.
    assert!(!dir.path().join("accounts").exists());
}

#[test]
fn two_environments_may_share_an_address() {
    let f = file(vec![
        env("env-00000001", "Local dev", "https://hr.example.com"),
        env("env-00000002", "Hosted dev", "https://hr.example.com"),
    ]);
    assert_eq!(validate(&f, &known()), Ok(()));
}

#[test]
fn names_are_unique_ignoring_case() {
    let f = file(vec![env("env-00000001", "Dev", ""), env("env-00000002", "dev", "")]);
    let err = validate(&f, &known()).unwrap_err();
    assert!(err.contains("already"), "{err}");

    let dir = tempfile::tempdir().unwrap();
    load_or_init(dir.path(), None).unwrap();
    let err = save_env(dir.path(), env("", " default ", ""), &known()).unwrap_err();
    assert!(err.contains("already"), "{err}");
}

#[test]
fn a_name_is_required() {
    let f = file(vec![env("env-00000001", "  ", "")]);
    assert!(validate(&f, &known()).is_err());
}

#[test]
fn bad_address_and_origins_are_refused() {
    let f = file(vec![env("env-00000001", "Dev", "ftp://x")]);
    assert!(validate(&f, &known()).is_err());

    let mut e = env("env-00000001", "Dev", "https://x");
    e.allowed_origins = vec!["https://x/path".into()];
    let err = validate(&file(vec![e.clone()]), &known()).unwrap_err();
    assert!(err.contains("https://x/path"), "{err}");

    e.allowed_origins = vec!["https://login.x".into(), "https://x:8443/".into()];
    assert_eq!(validate(&file(vec![e]), &known()), Ok(()));
}

#[test]
fn an_environment_file_from_before_prefixes_loads_with_the_default() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let old = r#"{"active":"env-00000001","environments":[{"id":"env-00000001","name":"Dev","start_url":"","allowed_origins":[],"db_id":"dev-read","test_environment":false}]}"#;
    std::fs::write(root.join("environments.json"), old).unwrap();
    let f = load_or_init(root, None).unwrap();
    assert_eq!(f.environments[0].test_prefix, "AUTOTEST");
}

#[test]
fn a_new_environment_gets_the_default_test_prefix() {
    let dir = tempfile::tempdir().unwrap();
    let (_, qa) = two_envs(dir.path());
    let f = load_or_init(dir.path(), None).unwrap();
    assert_eq!(f.environments.iter().find(|e| e.id == qa).unwrap().test_prefix, "AUTOTEST");
}

#[test]
fn the_test_prefix_has_limits() {
    for bad in ["AB", "ABCDEFGHIJKLMNOPQRSTU", "AUTO TEST", "AUTO_TEST", ""] {
        let mut e = env("env-00000001", "Dev", "");
        e.test_prefix = bad.into();
        let err = validate(&file(vec![e]), &known()).unwrap_err();
        assert_eq!(err, "the test name prefix is 3 to 20 letters, digits or -", "{bad:?}");
    }
    for good in ["ABC", "QA-run-1", "ABCDEFGHIJKLMNOPQRST"] {
        let mut e = env("env-00000001", "Dev", "");
        e.test_prefix = good.into();
        validate(&file(vec![e]), &known()).unwrap();
    }
}

#[test]
fn old_environment_file_reads_with_empty_queries() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let old = r#"{"active":"env-00000001","environments":[{"id":"env-00000001","name":"Dev","start_url":"","allowed_origins":[],"db_id":"dev-read","test_environment":false,"test_prefix":"AUTOTEST"}]}"#;
    std::fs::write(root.join("environments.json"), old).unwrap();
    let f = load_or_init(root, None).unwrap();
    assert_eq!(f.environments[0].password_expiry_query, "");
    assert_eq!(f.environments[0].active_session_query, "");
}

#[test]
fn save_refuses_a_query_that_writes() {
    for (expiry, active) in [
        ("DELETE FROM t WHERE u IN ({users})", ""),
        ("", "UPDATE t SET a = 1 WHERE u = {user}"),
        ("SELECT 1 FROM t WHERE u IN ({users}); SELECT 2", ""),
        ("SELECT 1 FROM t", ""),
        ("", "SELECT 1 FROM t WHERE u = '{user}'"),
    ] {
        let mut e = env("env-00000001", "Dev", "");
        e.password_expiry_query = expiry.into();
        e.active_session_query = active.into();
        assert!(validate(&file(vec![e]), &known()).is_err(), "{expiry:?} {active:?}");
    }
    let mut e = env("env-00000001", "Dev", "");
    e.password_expiry_query = "SELECT u AS user_id, d AS reset_due FROM t WHERE u IN ({users})".into();
    e.active_session_query = "SELECT s AS since, l AS logged_to FROM a WHERE u = {user} AND f = 1".into();
    validate(&file(vec![e]), &known()).unwrap();
}

#[tokio::test]
async fn a_saved_query_is_kept_and_an_edit_without_one_keeps_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let store = MemoryStore::default();
    list_view(root, &store, None).unwrap();
    let sql = "SELECT u AS user_id, d AS reset_due FROM t WHERE u IN ({users})";
    let view = save_with(root, &store, EnvInput { password_expiry_query: Some(sql.into()), ..input("QA") })
        .await
        .unwrap();
    let qa = view.environments.iter().find(|e| e.name == "QA").unwrap().clone();
    assert_eq!(qa.password_expiry_query, sql);
    // An edit that leaves the field out keeps what is saved.
    let view = save_with(root, &store, EnvInput { id: qa.id.clone(), ..input("QA") }).await.unwrap();
    assert_eq!(view.environments.iter().find(|e| e.id == qa.id).unwrap().password_expiry_query, sql);
    // A query that writes is refused, and nothing changes.
    let bad = EnvInput { id: qa.id.clone(), active_session_query: Some("DELETE FROM t".into()), ..input("QA") };
    assert!(save_with(root, &store, bad).await.is_err());
}

#[test]
fn unknown_database_is_refused() {
    let mut e = env("env-00000001", "Dev", "");
    e.db_id = "gone".into();
    let err = validate(&file(vec![e]), &known()).unwrap_err();
    assert!(err.contains("database"), "{err}");
}

#[test]
fn saving_with_an_id_replaces_and_without_one_adds() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (first, qa) = two_envs(root);
    assert_ne!(first, qa);

    let mut edited = active(root).unwrap();
    edited.name = "Local".into();
    edited.start_url = "https://hr.example.com".into();
    let f = save_env(root, edited, &known()).unwrap();
    assert_eq!(f.environments.len(), 2);
    assert_eq!(active(root).unwrap().name, "Local");

    let mut stale = env("env-deadbeef", "Ghost", "");
    stale.db_id = "qa-read".into();
    assert!(save_env(root, stale, &known()).is_err(), "an id that is not in the file is not an add");
}

#[test]
fn active_and_last_cannot_be_removed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let only = load_or_init(root, None).unwrap().active;
    let err = remove_env(root, &only).unwrap_err();
    assert!(err.contains("last"), "{err}");

    let (first, qa) = two_envs(root);
    let err = remove_env(root, &first).unwrap_err();
    assert!(err.contains("active"), "{err}");

    let f = remove_env(root, &qa).unwrap();
    assert_eq!(f.environments.len(), 1);
    assert_eq!(f.active, first);
}

#[test]
fn removing_deletes_only_that_environments_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (first, qa) = two_envs(root);
    for id in [&first, &qa] {
        std::fs::create_dir_all(root.join("accounts")).unwrap();
        std::fs::write(root.join("accounts").join(format!("{id}.json")), "[]").unwrap();
        std::fs::create_dir_all(root.join("sessions").join(id)).unwrap();
        std::fs::write(root.join("sessions").join(id).join("hr.sup.json"), "{}").unwrap();
        std::fs::create_dir_all(root.join("proposals")).unwrap();
        std::fs::write(root.join("proposals").join(format!("{id}.json")), "[]").unwrap();
    }
    remove_env(root, &qa).unwrap();

    assert!(!root.join("accounts").join(format!("{qa}.json")).exists());
    assert!(!root.join("sessions").join(&qa).exists());
    assert!(!root.join("proposals").join(format!("{qa}.json")).exists());
    assert!(root.join("accounts").join(format!("{first}.json")).exists());
    assert!(root.join("sessions").join(&first).join("hr.sup.json").exists());
    assert!(root.join("proposals").join(format!("{first}.json")).exists());
}

#[test]
fn switching_changes_the_active_environment() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (_, qa) = two_envs(root);
    let f = set_active(root, &qa).unwrap();
    assert_eq!(f.active, qa);
    assert_eq!(active(root).unwrap().name, "QA");
    assert!(set_active(root, "env-deadbeef").is_err());
}

#[test]
fn a_switch_works_when_the_database_is_not_known_any_more() {
    // Review focus 2 is the UI's, but the store must not stand in its way.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (_, qa) = two_envs(root);
    let narrower: Vec<String> = vec!["dev-read".into()];
    assert!(set_active(root, &qa).is_ok());
    // And editing a different environment is not blocked by QA's database.
    let mut first = load_or_init(root, None).unwrap().environments[0].clone();
    first.name = "Renamed".into();
    assert!(save_env(root, first, &narrower).is_ok());
}

#[test]
fn password_target_is_keyed_by_id() {
    assert_eq!(password_target("env-0a1b2c3d"), "env-default-password:env-0a1b2c3d");
}

#[test]
fn an_unknown_current_db_is_never_written_into_default() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let store = MemoryStore::default();
    let view = list_view(root, &store, Some("not-a-database")).unwrap();
    assert_eq!(view.environments.len(), 1);
    assert_eq!(view.environments[0].db_id, v2_lib::db_defaults::DB_PRESETS[0].id);
    let on_disk = std::fs::read_to_string(root.join("environments.json")).unwrap();
    assert!(!on_disk.contains("not-a-database"), "{on_disk}");
}

#[test]
fn a_known_current_db_seeds_default() {
    let dir = tempfile::tempdir().unwrap();
    let store = MemoryStore::default();
    let view = list_view(dir.path(), &store, Some("qa-read")).unwrap();
    assert_eq!(view.environments[0].db_id, "qa-read");
}

#[test]
fn default_password_never_in_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let store = MemoryStore::default();
    let view = list_view(root, &store, Some("qa-read")).unwrap();
    let id = view.active.clone();
    assert!(!view.environments[0].has_default_password);

    set_default_password_with(root, &store, &id, "Pw-Zq9-secret").unwrap();
    assert_eq!(store.get(&password_target(&id)).unwrap().as_deref(), Some("Pw-Zq9-secret"));

    let on_disk = std::fs::read_to_string(root.join("environments.json")).unwrap();
    assert!(!on_disk.contains("Pw-Zq9-secret"), "{on_disk}");

    let view = list_view(root, &store, None).unwrap();
    assert!(view.environments[0].has_default_password);
    let json = serde_json::to_string(&view).unwrap();
    assert!(!json.contains("Pw-Zq9-secret"), "{json}");
    assert!(!json.contains("\"password\""), "{json}");

    assert!(set_default_password_with(root, &store, &id, "").is_err(), "an empty password is not a password");
    assert!(set_default_password_with(root, &store, "env-deadbeef", "x").is_err());

    clear_default_password_with(root, &store, &id).unwrap();
    assert!(!list_view(root, &store, None).unwrap().environments[0].has_default_password);
}

#[tokio::test]
async fn commands_add_edit_and_remove_through_the_store() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let store = MemoryStore::default();
    list_view(root, &store, None).unwrap();

    let view = save_with(root, &store, input("QA")).await.unwrap();
    let qa = view.environments.iter().find(|e| e.name == "QA").unwrap().id.clone();
    assert!(!qa.is_empty());

    let err = save_with(root, &store, EnvInput { db_id: "gone".into(), ..input("Other") }).await.unwrap_err();
    assert!(err.contains("database"), "{err}");

    set_default_password_with(root, &store, &qa, "pw").unwrap();
    let view = remove_with(root, &store, &qa).unwrap();
    assert_eq!(view.environments.len(), 1);
    assert_eq!(store.get(&password_target(&qa)).unwrap(), None, "a removed environment's password goes with it");
}

#[tokio::test]
async fn switching_is_refused_while_recording_or_running() {
    let _claims = crate::serial::autorun();
    let _slot = crate::serial::api_template_run();
    // Reaches `held::close_all`, which closes every held template browser.
    let _held = crate::serial::held_browsers();
    // A switch looks at the leases (a signed-in browser refuses it).
    let _leases = crate::serial::account_leases();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let store = MemoryStore::default();
    let (first, qa) = two_envs(root);

    let rec = RecorderClaim::claim().expect("nothing is recording");
    let err = set_active_with(root, &store, &qa).await.unwrap_err();
    assert_eq!(err, SWITCH_BUSY);
    assert!(err.contains("recorded or run"), "{err}");
    drop(rec);

    let run = OneAtATime::claim().expect("nothing is running");
    assert_eq!(set_active_with(root, &store, &qa).await.unwrap_err(), SWITCH_BUSY);
    drop(run);

    assert_eq!(active_id(root).unwrap(), first, "a refused switch changes nothing");
    // Nothing recording, running or open: the switch goes through.
    let view = set_active_with(root, &store, &qa).await.unwrap();
    assert_eq!(view.active, qa);
}

#[tokio::test]
async fn switching_is_refused_while_an_api_template_runs() {
    let _claims = crate::serial::autorun();
    let _slot = crate::serial::api_template_run();
    // Reaches `held::close_all`, which closes every held template browser.
    let _held = crate::serial::held_browsers();
    // A switch looks at the leases (a signed-in browser refuses it).
    let _leases = crate::serial::account_leases();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let store = MemoryStore::default();
    let (first, qa) = two_envs(root);

    let run = v2_lib::api_templates::runner::claim().expect("no template is running");
    assert!(v2_lib::api_templates::runner::is_running());
    let err = set_active_with(root, &store, &qa).await.unwrap_err();
    assert_eq!(err, SWITCH_TEMPLATE_RUNNING);
    assert!(err.contains("API template"), "{err}");
    assert_eq!(active_id(root).unwrap(), first, "a refused switch changes nothing");
    drop(run);

    assert!(!v2_lib::api_templates::runner::is_running(), "dropping the claim frees the slot");
    assert_eq!(set_active_with(root, &store, &qa).await.unwrap().active, qa);
    // The switch holds the run slot only while it writes: a template can
    // start straight after it.
    assert!(!v2_lib::api_templates::runner::is_running(), "a switch gives the slot back");
    assert!(v2_lib::api_templates::runner::claim().is_some());
}

/// A real supervised browser cannot be opened in a test, so the decision is
/// driven directly: the command passes in whether the slot holds a session
/// (and `switching_is_refused_while_recording_or_running` shows an empty
/// slot lets the switch through).
#[test]
fn switching_is_refused_while_the_supervised_browser_is_open() {
    let _claims = crate::serial::autorun();
    let _slot = crate::serial::api_template_run();
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let err = refuse_switch(true).unwrap_err();
    assert_eq!(err, SWITCH_SUPERVISED_OPEN);
    assert!(err.contains("supervised browser") && err.contains("close it first"), "{err}");
    assert_eq!(refuse_switch(false), Ok(()));
}

/// An open runs under its slot's lock and holds the opening lock for reading
/// while it goes; a switch takes the opening lock for writing and then every
/// slot's. Whichever comes first, neither waits on the other for ever: a
/// switch waits out an open that is under way (bounded here), and a switch
/// that finds an assistant's browser slot taken does not wait for it: main's
/// lock it waits for as ever, slots 1 and 2 it tries briefly, and it is
/// refused at once (the switch-busy sentence) and lets the opening lock go.
#[tokio::test(flavor = "multi_thread")]
async fn a_switch_while_an_extra_browser_is_opening_does_not_hang() {
    use std::time::Duration;
    use v2_lib::autorun::slots::SlotNo;
    use v2_lib::commands::autorun::hold_slot;
    use v2_lib::commands::autorun_slots::opening;
    let _claims = crate::serial::autorun();
    let _slot = crate::serial::api_template_run();
    let _held = crate::serial::held_browsers();
    // A switch looks at the leases (a signed-in browser refuses it).
    let _leases = crate::serial::account_leases();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let store = MemoryStore::default();
    let (first, qa) = two_envs(root);

    // The open is under way: slot 1's lock held, the opening lock read.
    let in_slot = hold_slot(SlotNo(1)).await;
    let reading = opening().try_read().expect("no switch is going");
    let switching = set_active_with(root, &store, &qa);
    tokio::pin!(switching);
    assert!(
        tokio::time::timeout(Duration::from_millis(300), &mut switching).await.is_err(),
        "the switch went through an open that was under way"
    );
    assert_eq!(active_id(root).unwrap(), first, "the switch changed things beside an open");
    drop(in_slot);
    drop(reading);
    let switched = tokio::time::timeout(Duration::from_secs(10), switching).await.expect("the switch hung after the open ended");
    assert_eq!(switched.unwrap().active, qa);

    // The switch is first and finds an assistant's slot taken (a replay, a
    // batch or an open under way). It does not wait for the whole of that: it
    // is refused promptly, with the lock it took given back, and nothing
    // changed.
    for n in SlotNo::extras() {
        let in_slot = hold_slot(n).await;
        let started = std::time::Instant::now();
        let switched = tokio::time::timeout(Duration::from_secs(5), set_active_with(root, &store, &first))
            .await
            .unwrap_or_else(|_| panic!("the switch waited for slot {}", n.0));
        assert_eq!(switched.unwrap_err(), SWITCH_BUSY, "slot {}", n.0);
        assert!(started.elapsed() < Duration::from_secs(2), "the refusal took {:?}", started.elapsed());
        assert_eq!(active_id(root).unwrap(), qa, "a refused switch changes nothing");
        assert!(opening().try_read().is_ok(), "a refused switch still holds the opening lock");
        assert!(!v2_lib::api_templates::runner::is_running(), "a refused switch keeps the template slot");
        drop(in_slot);
    }
    let switched = set_active_with(root, &store, &first).await.expect("with the slots free the switch goes through");
    assert_eq!(switched.active, first);
    assert!(opening().try_read().is_ok(), "a finished switch still holds the opening lock");
}

/// The same for a save that moves the active address: an assistant's slot
/// that is taken is not waited for, the save is refused promptly with the
/// switch's own sentence. Another environment's address moves nothing in use,
/// so it is saved whatever the slots are doing.
#[tokio::test(flavor = "multi_thread")]
async fn an_address_change_beside_an_extra_browser_in_use_does_not_wait_for_it() {
    use std::time::Duration;
    use v2_lib::autorun::slots::SlotNo;
    use v2_lib::commands::autorun::hold_slot;
    use v2_lib::commands::autorun_slots::opening;
    use v2_lib::commands::environments::ADDRESS_CHANGE_REFUSED;
    let _claims = crate::serial::autorun();
    let _slot = crate::serial::api_template_run();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let store = MemoryStore::default();
    let (first, qa) = two_envs(root);

    for n in SlotNo::extras() {
        let in_slot = hold_slot(n).await;
        let started = std::time::Instant::now();
        let saved = tokio::time::timeout(
            Duration::from_secs(5),
            save_with(root, &store, edit(root, &first, "https://moved.example/", &[])),
        )
        .await
        .unwrap_or_else(|_| panic!("the save waited for slot {}", n.0));
        let err = saved.unwrap_err();
        assert!(err.starts_with(ADDRESS_CHANGE_REFUSED) && err.contains("recorded or run"), "slot {}: {err}", n.0);
        assert!(started.elapsed() < Duration::from_secs(2), "the refusal took {:?}", started.elapsed());
        assert_eq!(list(root).iter().find(|e| e.id == first).unwrap().start_url, "", "a refused save changes nothing");
        assert!(opening().try_read().is_ok(), "a refused save still holds the opening lock");
        assert!(!v2_lib::api_templates::runner::is_running(), "a refused save keeps the template slot");

        // The environment that is not active moves freely.
        tokio::time::timeout(Duration::from_secs(5), save_with(root, &store, edit(root, &qa, "https://qa.example/", &[])))
            .await
            .unwrap_or_else(|_| panic!("a save of another environment waited for slot {}", n.0))
            .unwrap();
        assert_eq!(list(root).iter().find(|e| e.id == qa).unwrap().start_url, "https://qa.example/");
        drop(in_slot);
        save_with(root, &store, edit(root, &qa, "", &[])).await.unwrap();
    }

    save_with(root, &store, edit(root, &first, "https://moved.example/", &[])).await.unwrap();
    assert_eq!(list(root).iter().find(|e| e.id == first).unwrap().start_url, "https://moved.example/");
    assert!(opening().try_read().is_ok());
}

fn edit(root: &Path, id: &str, start_url: &str, allowed: &[&str]) -> EnvInput {
    let e = list(root).into_iter().find(|e| e.id == id).unwrap();
    EnvInput {
        id: e.id,
        name: e.name,
        start_url: start_url.into(),
        allowed_origins: allowed.iter().map(|s| s.to_string()).collect(),
        db_id: e.db_id,
        test_environment: e.test_environment,
        test_prefix: None,
        password_expiry_query: None,
        active_session_query: None,
        account_lookup: None,
        seeder: None,
    }
}

/// Moving the ACTIVE environment's address is a switch in all but name:
/// the rest of a run would sign in somewhere else. So it is refused while
/// anything records or runs, with the switch's own reasons.
#[tokio::test]
async fn the_active_address_cannot_move_under_a_run() {
    use v2_lib::commands::environments::ADDRESS_CHANGE_REFUSED;
    let _claims = crate::serial::autorun();
    let _slot = crate::serial::api_template_run();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let store = MemoryStore::default();
    let (first, _qa) = two_envs(root);

    let rec = RecorderClaim::claim().expect("nothing is recording");
    let err = save_with(root, &store, edit(root, &first, "https://moved.example/", &[])).await.unwrap_err();
    assert!(err.starts_with(ADDRESS_CHANGE_REFUSED) && err.contains("recorded or run"), "{err}");
    let err = save_with(root, &store, edit(root, &first, "", &[])).await;
    assert!(err.is_ok(), "the address did not change, so nothing is refused: {err:?}");
    let mut renamed = edit(root, &first, "", &[]);
    renamed.name = "Local".into();
    assert!(save_with(root, &store, renamed).await.is_ok(), "a new name moves nothing");
    drop(rec);

    let run = v2_lib::api_templates::runner::claim().expect("no template is running");
    let err = save_with(root, &store, edit(root, &first, "https://moved.example/", &[])).await.unwrap_err();
    assert!(err.starts_with(ADDRESS_CHANGE_REFUSED) && err.contains("API template"), "{err}");
    drop(run);
    assert_eq!(list(root).iter().find(|e| e.id == first).unwrap().start_url, "", "a refused edit changes nothing");

    save_with(root, &store, edit(root, &first, "https://moved.example/", &["https://sso.moved.example"]))
        .await
        .unwrap();
    assert_eq!(list(root).iter().find(|e| e.id == first).unwrap().start_url, "https://moved.example/");
    assert!(!v2_lib::api_templates::runner::is_running(), "the edit gives the template slot back");
}

/// Another environment is not in use, so its address may change at any
/// time - and whichever environment moves, its saved sessions (made at the
/// old address) go, and only its own.
#[tokio::test]
async fn a_moved_address_drops_that_environments_sessions() {
    let _claims = crate::serial::autorun();
    let _slot = crate::serial::api_template_run();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let store = MemoryStore::default();
    let (first, qa) = two_envs(root);
    for id in [&first, &qa] {
        std::fs::create_dir_all(root.join("sessions").join(id)).unwrap();
        std::fs::write(root.join("sessions").join(id).join("hr.sup.json"), "{}").unwrap();
    }

    let rec = RecorderClaim::claim().expect("nothing is recording");
    save_with(root, &store, edit(root, &qa, "http://localhost:5001/", &[])).await.unwrap();
    drop(rec);
    assert!(!root.join("sessions").join(&qa).exists(), "the moved environment's sessions go");
    assert!(root.join("sessions").join(&first).join("hr.sup.json").is_file(), "the other's stay");

    // Allowed sites alone do not move the sessions' address.
    std::fs::create_dir_all(root.join("sessions").join(&qa)).unwrap();
    std::fs::write(root.join("sessions").join(&qa).join("hr.sup.json"), "{}").unwrap();
    save_with(root, &store, edit(root, &qa, "http://localhost:5001/", &["http://localhost:6001"])).await.unwrap();
    assert!(root.join("sessions").join(&qa).join("hr.sup.json").is_file());
}

/// `add_proposals_with` reads one environment's list by id and writes it
/// back by the same id: `save_accounts_for` writes where it is told, not
/// wherever the active environment happens to be by then.
#[test]
fn accounts_are_saved_to_the_environment_named() {
    use v2_lib::autorun::accounts::{load_accounts, load_accounts_for, save_accounts, save_accounts_for};
    use v2_lib::autorun::sessions::save_session;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (a, b) = two_envs(root);
    save_accounts(root, &[acct("hr.sup", "sup-a")]).unwrap();
    set_active(root, &b).unwrap();
    save_accounts(root, &[acct("hr.sup", "sup-b")]).unwrap();
    save_session(root, "hr.sup", &session(1_000)).unwrap();

    // b is active; a's list is written without touching b's.
    let dropped = save_accounts_for(root, &a, &[acct("hr.sup", "sup-a2")]).unwrap();
    assert!(dropped.is_empty(), "a had no session to drop: {dropped:?}");
    assert_eq!(load_accounts_for(root, &a).unwrap(), vec![acct("hr.sup", "sup-a2")]);
    assert_eq!(load_accounts(root).unwrap(), vec![acct("hr.sup", "sup-b")]);
    assert!(root.join("sessions").join(&b).join("hr.sup.json").is_file(), "b's session is b's business");

    assert!(save_accounts_for(root, "../x", &[]).is_err(), "the id is checked before it is a path");
}

#[test]
fn a_hand_edited_id_that_could_escape_the_folder_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let f = r#"{"active":"../x","environments":[{"id":"../x","name":"D","start_url":"","allowed_origins":[],"db_id":"dev-read"}]}"#;
    std::fs::write(root.join("environments.json"), f).unwrap();
    assert!(load_or_init(root, None).is_err());
    assert!(active_id(root).is_err());
}

#[test]
fn an_unreadable_file_is_never_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("environments.json"), "{ not json").unwrap();
    assert!(load_or_init(root, None).is_err());
    assert_eq!(std::fs::read_to_string(root.join("environments.json")).unwrap(), "{ not json");
}

fn acct(key: &str, user: &str) -> v2_lib::autorun::accounts::Account {
    v2_lib::autorun::accounts::Account {
        key: key.into(),
        label: key.into(),
        username: user.into(),
        password: "pw-Zq9".into(),
        password_source: None,
    }
}

fn session(at: u64) -> v2_lib::browser::session::SavedSession {
    v2_lib::browser::session::SavedSession { saved_at_ms: at, cookies: vec![], local_storage: vec![] }
}

#[test]
fn accounts_follow_the_active_environment() {
    use v2_lib::autorun::accounts::{load_accounts, save_accounts};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (a, b) = two_envs(root);

    save_accounts(root, &[acct("hr.sup", "sup-a")]).unwrap();
    set_active(root, &b).unwrap();
    assert!(load_accounts(root).unwrap().is_empty());

    save_accounts(root, &[acct("hr.emp", "emp-b")]).unwrap();
    assert_eq!(load_accounts(root).unwrap(), vec![acct("hr.emp", "emp-b")]);

    set_active(root, &a).unwrap();
    assert_eq!(load_accounts(root).unwrap(), vec![acct("hr.sup", "sup-a")]);
    assert!(root.join("accounts").join(format!("{a}.json")).is_file());
    assert!(root.join("accounts").join(format!("{b}.json")).is_file());
}

/// Two environments on one address must never trade a signed-in session.
#[test]
fn same_address_different_sessions() {
    use v2_lib::autorun::sessions::{forget_session, load_fresh_session, save_session};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (a, b) = two_envs(root);
    for id in [&a, &b] {
        let mut e = list(root).into_iter().find(|e| &e.id == id).unwrap();
        e.start_url = "https://hr.example.com".into();
        save_env(root, e, &known()).unwrap();
    }

    save_session(root, "hr.sup", &session(1_000)).unwrap();
    assert!(root.join("sessions").join(&a).join("hr.sup.json").is_file());

    set_active(root, &b).unwrap();
    assert!(load_fresh_session(root, "hr.sup", 480, 2_000).is_none());

    set_active(root, &a).unwrap();
    assert!(load_fresh_session(root, "hr.sup", 480, 2_000).is_some());

    // Forgetting in B leaves A's session alone.
    set_active(root, &b).unwrap();
    forget_session(root, "hr.sup");
    set_active(root, &a).unwrap();
    assert!(load_fresh_session(root, "hr.sup", 480, 2_000).is_some());
}

fn list(root: &Path) -> Vec<Environment> {
    load_or_init(root, None).unwrap().environments
}

#[test]
fn legacy_session_files_are_not_read() {
    use v2_lib::autorun::sessions::load_fresh_session;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    load_or_init(root, None).unwrap();
    std::fs::create_dir_all(root.join("sessions")).unwrap();
    std::fs::write(
        root.join("sessions").join("hr.sup.json"),
        serde_json::to_string(&session(1_000)).unwrap(),
    )
    .unwrap();
    assert!(load_fresh_session(root, "hr.sup", 480, 2_000).is_none());
}

/// Changing an account's login drops its session in THIS environment only.
#[test]
fn a_changed_login_drops_the_session_of_the_active_environment_only() {
    use v2_lib::autorun::accounts::save_accounts;
    use v2_lib::autorun::sessions::{load_fresh_session, save_session};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (a, b) = two_envs(root);
    save_accounts(root, &[acct("hr.sup", "sup-a")]).unwrap();
    save_session(root, "hr.sup", &session(1_000)).unwrap();
    set_active(root, &b).unwrap();
    save_accounts(root, &[acct("hr.sup", "sup-b")]).unwrap();
    save_session(root, "hr.sup", &session(1_000)).unwrap();

    let dropped = save_accounts(root, &[acct("hr.sup", "sup-b2")]).unwrap();
    assert_eq!(dropped, vec!["hr.sup".to_string()]);
    assert!(load_fresh_session(root, "hr.sup", 480, 2_000).is_none());
    set_active(root, &a).unwrap();
    assert!(load_fresh_session(root, "hr.sup", 480, 2_000).is_some());
}

#[test]
fn an_unreadable_environments_file_means_no_accounts_and_no_session() {
    use v2_lib::autorun::accounts::{load_accounts, save_accounts};
    use v2_lib::autorun::sessions::{load_fresh_session, save_session};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("environments.json"), "{ not json").unwrap();
    assert!(load_accounts(root).is_err());
    assert!(save_accounts(root, &[acct("hr.sup", "u")]).is_err());
    assert!(save_session(root, "hr.sup", &session(1_000)).is_err());
    assert!(load_fresh_session(root, "hr.sup", 480, 2_000).is_none());
    assert!(!root.join("accounts").exists() && !root.join("sessions").exists());
}

// ---- The effective recipe: where sign-in and navigation go ----

fn signin_recipe(start: &str, allowed: &[&str]) -> v2_lib::autorun::recipe::SignInRecipe {
    let mut r = crate::common::recipe();
    r.start_url = start.into();
    r.allowed_origins = allowed.iter().map(|s| s.to_string()).collect();
    r
}

#[test]
fn empty_address_keeps_the_recipe() {
    use v2_lib::autorun::recipe::effective_recipe;
    let r = signin_recipe("https://a.example/login", &["https://sso.a.example"]);
    let e = env("env-0000000a", "Default", "");
    assert_eq!(effective_recipe(&r, &e), r, "an empty address means the recipe's own");
    let mut with_sites = env("env-0000000a", "Default", "");
    with_sites.allowed_origins = vec!["https://sso.b.example".into()];
    assert_eq!(effective_recipe(&r, &with_sites), r, "allowed sites without an address change nothing");
}

#[test]
fn address_replaces_address_and_allowed_sites() {
    use v2_lib::autorun::recipe::effective_recipe;
    let r = signin_recipe("https://a.example/login", &["https://sso.a.example"]);
    let mut e = env("env-0000000b", "QA", "https://b.example/login");
    e.allowed_origins = vec!["https://sso.b.example".into()];
    let out = effective_recipe(&r, &e);
    assert_eq!(out.start_url, "https://b.example/login");
    assert_eq!(out.allowed_origins, vec!["https://sso.b.example".to_string()]);
    assert_eq!(out.origins(), vec!["https://b.example".to_string(), "https://sso.b.example".to_string()]);
    // Everything else is the recipe's.
    assert_eq!(out.steps, r.steps);
    assert_eq!(out.after_sign_in, r.after_sign_in);
    assert_eq!(out.signed_in, r.signed_in);
    assert_eq!(out.session_minutes, r.session_minutes);
}

#[test]
fn prepare_signs_in_at_the_environment_address() {
    use v2_lib::autorun::accounts::save_accounts;
    use v2_lib::autorun::recipe::{load_effective_recipe, load_recipe, save_recipe};
    use v2_lib::autorun::signin::prepare;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (first, qa) = two_envs(root);
    let mut e = list(root).into_iter().find(|e| e.id == qa).unwrap();
    e.start_url = "https://b".into();
    save_env(root, e, &known()).unwrap();
    save_recipe(root, "Acme", "Web", &signin_recipe("https://a", &[])).unwrap();
    save_accounts(root, &[acct("hr.sup", "sup-a")]).unwrap();

    // Default has no address: the recipe's own.
    assert_eq!(prepare(root, "Acme", "Web", "hr.sup").unwrap().0.start_url, "https://a");

    set_active(root, &qa).unwrap();
    save_accounts(root, &[acct("hr.sup", "sup-b")]).unwrap();
    let (r, who) = prepare(root, "Acme", "Web", "hr.sup").unwrap();
    assert_eq!(r.start_url, "https://b");
    assert_eq!(who.username, "sup-b");
    assert_eq!(load_effective_recipe(root, "Acme", "Web").unwrap().start_url, "https://b");
    assert_eq!(load_recipe(root, "Acme", "Web").unwrap().unwrap().start_url, "https://a", "the saved recipe is untouched");
    // No saved recipe: the built-in, at this environment's address.
    let other = load_effective_recipe(root, "Acme", "Other").unwrap();
    assert_eq!(other.start_url, "https://b");
    assert_eq!(other.steps, v2_lib::autorun::recipe::builtin_recipe().steps);

    set_active(root, &first).unwrap();
    assert_eq!(prepare(root, "Acme", "Web", "hr.sup").unwrap().0.start_url, "https://a");
}

/// The recipe's own address may be read directly only where the recipe is
/// edited; everything that signs in or navigates goes through
/// `load_effective_recipe`, or the active environment's address is ignored.
#[test]
fn only_the_helper_reads_the_recipe_address() {
    fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let p = entry.unwrap().path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![];
    walk(&src, &mut files);
    assert!(files.len() > 20, "the scan found the source tree");
    // autorun_signin_proposal.rs: approving a proposal saves over the SAVED recipe (`for_saving`),
    // compares origins with it and merges the draft over it, so it needs the raw one.
    let allowed = ["autorun/recipe.rs", "commands/autorun/settings.rs", "commands/autorun_record_signin.rs", "commands/autorun_signin_proposal.rs"];
    let mut bad = vec![];
    for f in files {
        let rel = f.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
        if allowed.contains(&rel.as_str()) {
            continue;
        }
        if std::fs::read_to_string(&f).unwrap().contains("load_recipe(") {
            bad.push(rel);
        }
    }
    assert!(bad.is_empty(), "these read the raw sign-in recipe - use recipe::load_effective_recipe: {bad:?}");
}

#[test]
fn old_runs_and_proofs_still_load() {
    use serde_json::json;
    use v2_lib::api_templates::ApiTemplate;
    use v2_lib::autorun::LocalRun;

    let run: LocalRun = serde_json::from_value(json!({
        "id": "run-1", "pbi_id": 7, "started_at": "1", "cases": [], "mode": "unattended"
    }))
    .expect("a run saved before environments still loads");
    assert_eq!(run.environment, None);
    assert!(serde_json::to_value(&run).unwrap().get("environment").is_none());
    let named = LocalRun { video_unavailable: false, changed_cases: vec![], suite: None, environment: Some("QA".into()), ..run };
    assert_eq!(serde_json::to_value(&named).unwrap()["environment"], "QA");

    let mut t = crate::common::template_on_stage("pms-rules", "Rules", "rules");
    t["proven"] = json!({ "at": "2026-09-01 09:00:00", "origin": "https://hr.example.internal", "account": "admin", "outputs": {} });
    let t: ApiTemplate = serde_json::from_value(t).expect("a proof saved before environments still loads");
    let proven = t.proven.clone().unwrap();
    assert_eq!(proven.environment, None);
    let back = serde_json::to_value(&t).unwrap();
    assert!(back["proven"].get("environment").is_none(), "{back}");
    let mut named = t;
    named.proven.as_mut().unwrap().environment = Some("QA".into());
    assert_eq!(serde_json::to_value(&named).unwrap()["proven"]["environment"], "QA");
}

/// A supervised run reaches disk through `auto_run_save_run`: the first save
/// of a new run is stamped with the active environment, and a run already
/// on disk - one saved before environments, say - is never re-stamped.
#[test]
fn a_new_run_records_the_active_environment() {
    use v2_lib::autorun::store::{load_run, save_run};
    use v2_lib::autorun::LocalRun;
    use v2_lib::commands::autorun::save_run_at;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (_, qa) = two_envs(root);
    set_active(root, &qa).unwrap();
    let run = |id: &str| LocalRun { video_unavailable: false, changed_cases: vec![], suite: None,
        id: id.into(),
        pbi_id: 7,
        started_at: "1".into(),
        cases: vec![],
        mode: String::new(),
        published: None,
        environment: None,
        resets: vec![],
        network_pauses: vec![],
    };

    save_run_at(root, run("run-new")).unwrap();
    assert_eq!(load_run(root, "run-new").unwrap().unwrap().environment.as_deref(), Some("QA"));

    save_run(root, &run("run-old")).unwrap();
    save_run_at(root, run("run-old")).unwrap();
    assert_eq!(load_run(root, "run-old").unwrap().unwrap().environment, None, "an existing run is not re-stamped");

    assert!(save_run_at(root, run("../x")).is_err(), "the id is still checked");
}

// ---- Proposed accounts, and what the assistant may read ----

mod accounts_for_the_assistant {
    use super::{acct, known, list};
    use serde_json::{json, Value};
    use std::path::Path;
    use v2_lib::ai_bridge::{route, BridgeContext};
    use v2_lib::autorun::accounts::{load_accounts, save_accounts, Account};
    use v2_lib::commands::environments::{
        add_proposals_with, dismiss_proposals_with, proposals_with, save_with, set_default_password_with, AccountInput,
        EnvInput,
    };
    use v2_lib::db::credentials::MemoryStore;
    use v2_lib::environments::{
        active_id, load_or_init, load_proposals, proposals_path_for, save_env, save_proposals, ProposedAccount,
        StoredProposal, PROPOSED_PASSWORD_NOT_TEST,
    };

    /// A root with Default made, set as the process-wide root the bridge
    /// reads. The caller holds `serial::autorun()`.
    fn bridge_root() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        load_or_init(dir.path(), Some("dev-read")).unwrap();
        v2_lib::autorun::store::set_root(dir.path().to_path_buf());
        dir
    }

    async fn call(method: &str, path: &str, body: &str) -> (u16, String) {
        route(&BridgeContext::default(), None, method, path, body, "1.0.0").await
    }

    fn proposal(key: &str, user: &str) -> Value {
        json!({ "key": key, "label": format!("{key} label"), "username": user, "role": "Supervisor" })
    }

    fn mark_test_environment(root: &Path) {
        let mut e = list(root).into_iter().next().unwrap();
        e.test_environment = true;
        save_env(root, e, &known()).unwrap();
    }

    fn pick(key: &str, user: &str, password: &str) -> AccountInput {
        AccountInput { key: key.into(), label: key.into(), username: user.into(), password: password.into() }
    }

    fn seed_proposals(root: &Path, keys: &[&str]) {
        let with: Vec<(&str, Option<&str>)> = keys.iter().map(|k| (*k, None)).collect();
        seed_proposals_with(root, &with);
    }

    /// Proposals as the bridge keeps them, each with the password the
    /// assistant read for it, if any. Usernames are `<key>-user`.
    fn seed_proposals_with(root: &Path, keys: &[(&str, Option<&str>)]) {
        let list: Vec<StoredProposal> = keys
            .iter()
            .map(|(k, pw)| StoredProposal {
                key: k.to_string(),
                label: k.to_string(),
                username: format!("{k}-user"),
                role: None,
                password: pw.map(str::to_string),
                no_password: None,
                marks: vec![],
                proposed_ms: None,
                password_source: None,
            })
            .collect();
        save_proposals(root, &active_id(root).unwrap(), &list).unwrap();
    }

    fn with_password(key: &str, user: &str, password: &str) -> Value {
        let mut p = proposal(key, user);
        p["password"] = json!(password);
        p
    }

    fn without_password(key: &str, user: &str, why: &str) -> Value {
        let mut p = proposal(key, user);
        p["no_password"] = json!(why);
        p
    }

    /// The proposals file's raw text, or empty when there is none.
    fn proposals_text(root: &Path) -> String {
        std::fs::read_to_string(proposals_path_for(root, &active_id(root).unwrap())).unwrap_or_default()
    }

    #[tokio::test]
    async fn proposing_with_queries_set_and_no_database_marks_nothing_and_says_so_once() {
        let _root = crate::serial::autorun();
        let dir = bridge_root();
        let root = dir.path();
        let mut e = list(root).into_iter().next().unwrap();
        e.password_expiry_query = "SELECT u AS user_id, d AS reset_due FROM t WHERE u IN ({users})".into();
        e.active_session_query = "SELECT s AS since, l AS logged_to FROM a WHERE u = {user} AND f = 1".into();
        save_env(root, e, &known()).unwrap();
        let body = json!({ "accounts": [proposal("hr.sup", "sup1"), proposal("hr.adm", "adm1")] }).to_string();
        let (status, out) = call("POST", "/accounts-propose", &body).await;
        assert_eq!(status, 200, "{out}");
        assert_eq!(out.matches("were not checked").count(), 1, "{out}");
        assert!(!out.contains("Marked:"), "{out}");
        // The proposal itself is kept as given.
        assert!(proposals_text(root).contains("hr.sup"));
    }

    #[tokio::test]
    async fn proposals_replace_and_validate() {
        let _root = crate::serial::autorun();
        let dir = bridge_root();
        let root = dir.path();
        let env_id = active_id(root).unwrap();

        // A key that could not be an account key is refused, and nothing is kept.
        let (status, out) =
            call("POST", "/accounts-propose", &json!({ "accounts": [proposal("Bad Key", "u1")] }).to_string()).await;
        assert_eq!(status, 400, "{out}");
        assert!(out.contains("Bad Key"), "{out}");
        assert!(!proposals_path_for(root, &env_id).exists());

        // A username is required.
        let (status, out) =
            call("POST", "/accounts-propose", &json!({ "accounts": [proposal("hr.sup", "  ")] }).to_string()).await;
        assert_eq!(status, 400, "{out}");

        // A field the shape does not have is still refused.
        let mut extra = proposal("hr.sup", "sup1");
        extra["secret"] = json!("x");
        let (status, out) = call("POST", "/accounts-propose", &json!({ "accounts": [extra] }).to_string()).await;
        assert_eq!(status, 400, "{out}");
        assert!(!proposals_path_for(root, &env_id).exists());

        // 101 is one too many; 100 is fine.
        let many: Vec<Value> = (0..101).map(|i| proposal(&format!("u{i}"), &format!("user{i}"))).collect();
        let (status, out) = call("POST", "/accounts-propose", &json!({ "accounts": many }).to_string()).await;
        assert_eq!(status, 400, "{out}");
        assert!(out.contains("100"), "{out}");
        let hundred: Vec<Value> = (0..100).map(|i| proposal(&format!("u{i}"), &format!("user{i}"))).collect();
        let (status, out) = call("POST", "/accounts-propose", &json!({ "accounts": hundred }).to_string()).await;
        assert_eq!(status, 200, "{out}");
        assert_eq!(load_proposals(root, &env_id).unwrap().len(), 100);

        // Each call REPLACES the last.
        let (status, out) = call(
            "POST",
            "/accounts-propose",
            &json!({ "accounts": [proposal("hr.sup", "sup1"), proposal("hr.emp", "emp1")] }).to_string(),
        )
        .await;
        assert_eq!(status, 200, "{out}");
        let (status, out) =
            call("POST", "/accounts-propose", &json!({ "accounts": [proposal("hr.admin", "adm1")] }).to_string()).await;
        assert_eq!(status, 200, "{out}");
        let kept = proposals_with(root).unwrap();
        assert_eq!(
            kept,
            vec![ProposedAccount {
                key: "hr.admin".into(),
                label: "hr.admin label".into(),
                username: "adm1".into(),
                role: Some("Supervisor".into()),
                has_password: false,
                no_password: None,
                marks: vec![],
            }]
        );
        assert!(proposals_path_for(root, &env_id).is_file(), "stored under the environment's id");

        dismiss_proposals_with(root).unwrap();
        assert!(proposals_with(root).unwrap().is_empty());
        assert!(!proposals_path_for(root, &env_id).exists());
    }

    // ---- A password from the same database lookup (test environments only)

    #[tokio::test]
    async fn a_test_environment_keeps_each_proposed_password() {
        let _log = crate::serial::log_tail();
        let _root = crate::serial::autorun();
        let dir = bridge_root();
        let root = dir.path();
        mark_test_environment(root);

        let body = json!({ "accounts": [with_password("hr.sup", "sup1", "Db-Pw-7731"), without_password("hr.emp", "emp1", "the database holds only a hash")] });
        let (status, out) = call("POST", "/accounts-propose", &body.to_string()).await;
        assert_eq!(status, 200, "{out}");
        assert!(!out.contains("Db-Pw-7731"), "{out}");

        // Kept, for the add to use.
        let stored = load_proposals(root, &active_id(root).unwrap()).unwrap();
        assert_eq!(stored[0].password.as_deref(), Some("Db-Pw-7731"));
        assert_eq!(stored[1].password, None);
        assert!(format!("{stored:?}").find("Db-Pw-7731").is_none(), "Debug hides it");

        // The webview's view says only whether there is one.
        let view = proposals_with(root).unwrap();
        assert_eq!(view.iter().map(|p| p.has_password).collect::<Vec<_>>(), [true, false]);
        let sent = serde_json::to_string(&view).unwrap();
        assert!(!sent.contains("Db-Pw-7731"), "{sent}");
        let fields: Vec<String> = serde_json::from_str::<Value>(&sent).unwrap()[0]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        assert!(!fields.iter().any(|f| f == "password"), "{fields:?}");

        let tail = v2_lib::applog::recent(500);
        assert!(tail.iter().any(|l| l.message.contains("proposed 2 account(s)")), "the proposal is on record: {tail:?}");
        assert!(tail.iter().all(|l| !l.message.contains("Db-Pw-7731")), "{tail:?}");
    }

    #[tokio::test]
    async fn a_proposed_password_outside_a_test_environment_refuses_the_whole_call() {
        let _root = crate::serial::autorun();
        let dir = bridge_root();
        let root = dir.path();

        // Without passwords a proposal works anywhere, as before.
        let (status, out) =
            call("POST", "/accounts-propose", &json!({ "accounts": [proposal("hr.emp", "emp1")] }).to_string()).await;
        assert_eq!(status, 200, "{out}");
        let before = proposals_text(root);

        let body = json!({ "accounts": [with_password("hr.sup", "sup1", "Db-Pw-7731"), proposal("hr.adm", "adm1")] });
        let (status, out) = call("POST", "/accounts-propose", &body.to_string()).await;
        assert_eq!((status, out.as_str()), (400, PROPOSED_PASSWORD_NOT_TEST));
        assert_eq!(
            PROPOSED_PASSWORD_NOT_TEST,
            "passwords can only be proposed for an environment marked as a test environment - mark it in Edit environments, or propose the logins without passwords"
        );
        // Nothing of it is kept: the earlier proposal stands untouched.
        assert_eq!(proposals_text(root), before);
        assert!(!proposals_text(root).contains("Db-Pw-7731"));
    }

    // ---- A test environment: each account has its password, or says why not

    #[tokio::test]
    async fn on_a_test_environment_a_proposal_missing_a_password_is_saved_and_the_failed_lookup_is_named() {
        let _root = crate::serial::autorun();
        let dir = bridge_root();
        let root = dir.path();
        mark_test_environment(root);

        // The app looks passwords up itself, so a proposal need not carry
        // one. Here there is no database to ask: the proposal is saved all the
        // same, and the answer says why nothing was looked up and how to fix it.
        let body = json!({ "accounts": [
            with_password("hr.sup", "sup1", "Db-Pw-7731"),
            proposal("hr.emp", "emp1"),
            proposal("hr.adm", "adm1"),
        ] });
        let (status, out) = call("POST", "/accounts-propose", &body.to_string()).await;
        assert_eq!(status, 200, "{out}");
        assert!(out.contains("the account lookup did not run"), "{out}");
        assert!(out.contains("Edit environments") && out.contains("set_account_lookup"), "{out}");
        assert!(!out.contains("Db-Pw-7731"), "{out}");
        assert!(!out.contains(".."), "{out}");

        let stored = load_proposals(root, &active_id(root).unwrap()).unwrap();
        assert_eq!(stored.len(), 3);
        assert_eq!(stored[0].password.as_deref(), Some("Db-Pw-7731"), "a password the assistant gave still applies");
        assert!(stored[1].password.is_none() && stored[1].no_password.is_none());
    }

    #[tokio::test]
    async fn on_a_test_environment_a_password_or_a_reason_for_each_account_is_accepted() {
        let _root = crate::serial::autorun();
        let dir = bridge_root();
        let root = dir.path();
        mark_test_environment(root);

        let body = json!({ "accounts": [
            with_password("hr.sup", "sup1", "Db-Pw-7731"),
            without_password("hr.emp", "emp1", "the database holds only a hash"),
            without_password("hr.adm", "adm1", &reason_of(200)),
        ] });
        let (status, out) = call("POST", "/accounts-propose", &body.to_string()).await;
        assert_eq!(status, 200, "{out}");
        assert!(!out.contains("Db-Pw-7731"), "{out}");

        let stored = load_proposals(root, &active_id(root).unwrap()).unwrap();
        assert_eq!(stored[1].no_password.as_deref(), Some("the database holds only a hash"));
        assert_eq!(stored[1].password, None);
        assert_eq!(stored[0].no_password, None);

        // The webview learns the reason, and still never a password.
        let view = proposals_with(root).unwrap();
        assert_eq!(view[1].no_password.as_deref(), Some("the database holds only a hash"));
        assert!(!view[1].has_password && view[0].has_password);
        let sent = serde_json::to_string(&view).unwrap();
        assert!(!sent.contains("Db-Pw-7731"), "{sent}");
        assert!(sent.contains("the database holds only a hash"), "{sent}");

        // A reason is at most 200 characters.
        let long = json!({ "accounts": [without_password("hr.emp", "emp1", &reason_of(201))] });
        let (status, out) = call("POST", "/accounts-propose", &long.to_string()).await;
        assert_eq!(status, 400, "{out}");
        assert!(out.contains("hr.emp") && out.contains("200"), "{out}");
    }

    /// A reason in words of exactly `n` characters, spaces inside and none at the ends.
    fn reason_of(n: usize) -> String {
        let mut s = "word ".repeat(n / 5 + 1);
        s.truncate(n - 1);
        s.push('s');
        s
    }

    /// A reason that is a stored value - a hash, a password, one long token -
    /// is refused, nothing is kept, and the answer is the one sentence and
    /// does not repeat the value.
    #[tokio::test]
    async fn a_no_password_reason_that_looks_like_a_value_is_refused() {
        let _root = crate::serial::autorun();
        let dir = bridge_root();
        let root = dir.path();
        mark_test_environment(root);
        let keep = json!({ "accounts": [with_password("hr.old", "old1", "Db-Pw-0")] });
        assert_eq!(call("POST", "/accounts-propose", &keep.to_string()).await.0, 200);
        let before = proposals_text(root);

        for value in [
            "5f4dcc3b5aa765d61d8327deb882cf99",
            "Welcome2024!Welcome",
            "$2a$10$N9qo8uLOickgx2ZMRZoMye",
            "the column holds 5f4dcc3b5aa765d61d8327deb882cf99, a hash",
            "aGVsbG8gd29ybGQgdGhpcyBpcyBhIHRva2Vu+/=",
            "0123456789abcdef",
        ] {
            let body = json!({ "accounts": [without_password("hr.emp", "emp1", value)] });
            let (status, out) = call("POST", "/accounts-propose", &body.to_string()).await;
            assert_eq!(status, 400, "{value}: {out}");
            assert!(out.contains("no_password is a reason in words, not a value."), "{value}: {out}");
            assert!(out.contains("hr.emp"), "names the account: {out}");
            assert!(!out.contains(value), "the answer repeats the value: {out}");
            assert_eq!(proposals_text(root), before, "{value}: nothing of the refused call is saved");
        }

        // Words are fine, including ones that mention a hash.
        for reason in ["the database holds only a hash", "no password column found for this login", "short"] {
            let body = json!({ "accounts": [without_password("hr.emp", "emp1", reason)] });
            let (status, out) = call("POST", "/accounts-propose", &body.to_string()).await;
            assert_eq!(status, 200, "{reason}: {out}");
        }
    }

    /// Outside a test environment a reason is dropped before it is kept, so
    /// its shape is not judged there.
    #[tokio::test]
    async fn outside_a_test_environment_a_reason_that_looks_like_a_value_is_ignored_not_judged() {
        let _root = crate::serial::autorun();
        let dir = bridge_root();
        let root = dir.path();
        let body = json!({ "accounts": [without_password("hr.emp", "emp1", "5f4dcc3b5aa765d61d8327deb882cf99")] });
        let (status, out) = call("POST", "/accounts-propose", &body.to_string()).await;
        assert_eq!(status, 200, "{out}");
        assert!(!proposals_text(root).contains("5f4dcc3b"), "not kept");
    }

    #[tokio::test]
    async fn a_password_and_no_password_together_is_refused() {
        let _root = crate::serial::autorun();
        let dir = bridge_root();
        let root = dir.path();
        for test_env in [false, true] {
            if test_env {
                mark_test_environment(root);
            }
            let mut p = with_password("hr.sup", "sup1", "Db-Pw-7731");
            p["no_password"] = json!("no column");
            let (status, out) = call("POST", "/accounts-propose", &json!({ "accounts": [p] }).to_string()).await;
            assert_eq!(status, 400, "{out}");
            assert!(out.contains("hr.sup") && out.contains("no_password"), "{out}");
            assert!(!out.contains("Db-Pw-7731"), "{out}");
            assert!(proposals_text(root).is_empty());
        }
    }

    #[tokio::test]
    async fn outside_a_test_environment_a_password_is_still_refused_and_no_password_is_ignored() {
        let _root = crate::serial::autorun();
        let dir = bridge_root();
        let root = dir.path();

        let body = json!({ "accounts": [with_password("hr.sup", "sup1", "Db-Pw-7731")] });
        let (status, out) = call("POST", "/accounts-propose", &body.to_string()).await;
        assert_eq!((status, out.as_str()), (400, PROPOSED_PASSWORD_NOT_TEST));

        // Neither is required here, and a reason is accepted without being kept.
        let body = json!({ "accounts": [without_password("hr.sup", "sup1", "no column"), proposal("hr.emp", "emp1")] });
        let (status, out) = call("POST", "/accounts-propose", &body.to_string()).await;
        assert_eq!(status, 200, "{out}");
        assert!(!proposals_text(root).contains("no column"), "ignored, not kept");
        assert!(proposals_with(root).unwrap().iter().all(|p| p.no_password.is_none()));
    }

    #[tokio::test]
    async fn a_proposed_password_is_never_empty_or_over_256_characters() {
        let _root = crate::serial::autorun();
        let dir = bridge_root();
        let root = dir.path();
        mark_test_environment(root);

        let long = "x".repeat(257);
        for bad in ["", long.as_str()] {
            let body = json!({ "accounts": [with_password("hr.sup", "sup1", bad)] });
            let (status, out) = call("POST", "/accounts-propose", &body.to_string()).await;
            assert_eq!(status, 400, "{out}");
            assert!(out.contains("hr.sup"), "names the key: {out}");
            assert!(bad.is_empty() || !out.contains(bad), "never repeats the password: {out}");
            if bad.is_empty() {
                // It points at the two things that are allowed, not at a third that is refused.
                assert!(out.contains("give the password") && out.contains("no_password"), "{out}");
                assert!(!out.contains("leave the password out"), "{out}");
            }
            assert!(proposals_text(root).is_empty());
        }
        let body = json!({ "accounts": [with_password("hr.sup", "sup1", &"y".repeat(256))] });
        let (status, out) = call("POST", "/accounts-propose", &body.to_string()).await;
        assert_eq!(status, 200, "{out}");
    }

    #[tokio::test]
    async fn replacing_or_dismissing_a_proposal_drops_its_passwords() {
        let _root = crate::serial::autorun();
        let dir = bridge_root();
        let root = dir.path();
        mark_test_environment(root);

        let body = json!({ "accounts": [with_password("hr.sup", "sup1", "Db-Pw-1"), with_password("hr.emp", "emp1", "Db-Pw-2")] });
        assert_eq!(call("POST", "/accounts-propose", &body.to_string()).await.0, 200);
        // The next proposal replaces the last one, passwords included.
        let body = json!({ "accounts": [with_password("hr.emp", "emp1", "Db-Pw-3")] });
        assert_eq!(call("POST", "/accounts-propose", &body.to_string()).await.0, 200);
        let text = proposals_text(root);
        assert!(!text.contains("Db-Pw-1") && !text.contains("Db-Pw-2"), "{text}");
        assert!(text.contains("Db-Pw-3"));

        dismiss_proposals_with(root).unwrap();
        assert!(!proposals_path_for(root, &active_id(root).unwrap()).exists());
    }

    #[test]
    fn adding_a_proposal_takes_its_database_password_unless_one_is_typed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        load_or_init(root, Some("dev-read")).unwrap();
        mark_test_environment(root);
        seed_proposals_with(root, &[("hr.sup", Some("Db-Pw-1")), ("hr.emp", Some("Db-Pw-2")), ("hr.adm", None)]);
        let store = MemoryStore::default();

        // No password anywhere for hr.adm, and no default: today's rule, unchanged.
        let err = add_proposals_with(root, &store, vec![pick("hr.adm", "hr.adm-user", "")], vec![]).unwrap_err();
        assert!(err.contains("hr.adm") && err.contains("no default password set - type one"), "{err}");

        let picks = vec![pick("hr.sup", "hr.sup-user", ""), pick("hr.emp", "hr.emp-user", "typed-2")];
        assert!(add_proposals_with(root, &store, picks, vec![]).unwrap().is_empty());
        let now = load_accounts(root).unwrap();
        assert_eq!(now.iter().find(|a| a.key == "hr.sup").unwrap().password, "Db-Pw-1");
        assert_eq!(now.iter().find(|a| a.key == "hr.emp").unwrap().password, "typed-2", "a typed one wins");

        // What was added left the proposal, and its password went with it.
        let left: Vec<String> = proposals_with(root).unwrap().into_iter().map(|p| p.key).collect();
        assert_eq!(left, ["hr.adm"]);
        let text = proposals_text(root);
        assert!(!text.contains("Db-Pw-1") && !text.contains("Db-Pw-2"), "{text}");
    }

    #[test]
    fn a_proposals_password_is_only_for_its_own_username() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        load_or_init(root, Some("dev-read")).unwrap();
        mark_test_environment(root);
        seed_proposals_with(root, &[("hr.sup", Some("Db-Pw-1"))]);
        let store = MemoryStore::default();

        // The pick names another login than the one proposed: the
        // proposal's password is not that login's, so the usual rule applies.
        let err = add_proposals_with(root, &store, vec![pick("hr.sup", "someone-else", "")], vec![]).unwrap_err();
        assert!(err.contains("no default password set - type one"), "{err}");
        assert!(load_accounts(root).unwrap().is_empty());
    }

    #[test]
    fn a_key_waiting_on_replace_keeps_its_database_password() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        load_or_init(root, Some("dev-read")).unwrap();
        mark_test_environment(root);
        save_accounts(root, &[acct("hr.sup", "sup-old")]).unwrap();
        seed_proposals_with(root, &[("hr.sup", Some("Db-Pw-1"))]);
        let store = MemoryStore::default();

        let confirm = add_proposals_with(root, &store, vec![pick("hr.sup", "hr.sup-user", "")], vec![]).unwrap();
        assert_eq!(confirm, ["hr.sup"]);
        assert_eq!(proposals_with(root).unwrap()[0].has_password, true, "still proposed, password and all");

        let confirm =
            add_proposals_with(root, &store, vec![pick("hr.sup", "hr.sup-user", "")], vec!["hr.sup".into()]).unwrap();
        assert!(confirm.is_empty());
        let now = load_accounts(root).unwrap();
        assert_eq!((now[0].username.as_str(), now[0].password.as_str()), ("hr.sup-user", "Db-Pw-1"));
        assert!(proposals_with(root).unwrap().is_empty());
    }

    #[tokio::test]
    async fn get_accounts_never_shows_a_password() {
        let _root = crate::serial::autorun();
        let dir = bridge_root();
        save_accounts(dir.path(), &[acct("hr.sup", "sup1")]).unwrap();

        // Not a test environment, then a test environment: the answer is the same.
        for test_env in [false, true] {
            if test_env {
                mark_test_environment(dir.path());
            }
            let (status, out) = call("GET", "/accounts", "").await;
            assert_eq!(status, 200, "{out}");
            assert!(!out.contains("pw-Zq9"), "{out}");
            let v: Value = serde_json::from_str(&out).unwrap();
            assert_eq!(v["environment"], "Default");
            assert_eq!(v["test_environment"], test_env);
            assert_eq!(v["accounts"][0]["key"], "hr.sup");
            assert_eq!(v["accounts"][0]["label"], "hr.sup");
            assert_eq!(v["accounts"][0]["username"], "sup1");
            assert!(v["accounts"][0].get("password").is_none(), "{out}");
            assert_eq!(v["accounts"][0]["has_password"], true, "{out}");
            assert!(v.get("note").is_none(), "{out}");
        }
    }

    #[tokio::test]
    async fn get_accounts_says_when_an_account_has_no_password() {
        let _root = crate::serial::autorun();
        let dir = bridge_root();
        let mut bare = acct("hr.bare", "bare1");
        bare.password = "  ".into();
        save_accounts(dir.path(), &[acct("hr.sup", "sup1"), bare]).unwrap();

        let (status, out) = call("GET", "/accounts", "").await;
        assert_eq!(status, 200, "{out}");
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["accounts"][0]["has_password"], true, "{out}");
        assert_eq!(v["accounts"][1]["has_password"], false, "{out}");
        assert!(v["accounts"][1].get("password").is_none(), "{out}");
    }

    #[tokio::test]
    async fn get_accounts_is_not_logged() {
        let _log = crate::serial::log_tail();
        let _root = crate::serial::autorun();
        let dir = bridge_root();
        save_accounts(dir.path(), &[acct("hr.sup", "sup1")]).unwrap();
        mark_test_environment(dir.path());

        let (status, out) = call("GET", "/accounts", "").await;
        assert_eq!(status, 200, "{out}");
        assert!(!out.contains("pw-Zq9"), "no password is returned: {out}");
        let tail = v2_lib::applog::recent(500);
        assert!(tail.iter().any(|l| l.message.contains("read the 1 account")), "the read is on record: {tail:?}");
        assert!(tail.iter().all(|l| !l.message.contains("pw-Zq9")), "{tail:?}");
    }

    /// The accounts route checks the person's switch
    /// for it itself, as the database routes do, rather than trusting that
    /// only the MCP proxy (which hides a switched-off tool) ever calls it.
    #[tokio::test]
    async fn get_accounts_is_refused_when_switched_off() {
        let _root = crate::serial::autorun();
        let dir = bridge_root();
        save_accounts(dir.path(), &[acct("hr.sup", "sup1")]).unwrap();
        mark_test_environment(dir.path());

        let off = BridgeContext { disabled_tools: vec!["get_accounts".into()], ..BridgeContext::default() };
        let (status, out) = route(&off, None, "GET", "/accounts", "", "1.0.0").await;
        assert_eq!(status, 409, "{out}");
        assert!(out.contains("switched off"), "{out}");
        assert!(!out.contains("pw-Zq9") && !out.contains("sup1"), "{out}");

        // Another tool switched off changes nothing for this one.
        let other = BridgeContext { disabled_tools: vec!["db_query".into()], ..BridgeContext::default() };
        let (status, out) = route(&other, None, "GET", "/accounts", "", "1.0.0").await;
        assert_eq!(status, 200, "{out}");
    }

    /// The account routes are offered exactly where Auto Test is.
    #[test]
    fn the_account_routes_are_gated_like_auto_run() {
        use v2_lib::ai_bridge::{module_guard_for, smells_like_a_write};
        for path in ["/accounts", "/accounts-propose"] {
            let (status, body) = module_guard_for(path, &Default::default()).unwrap_or_else(|| panic!("{path} was not refused"));
            assert_eq!((status, body.as_str()), (404, "Auto Test is switched off in Modules"), "{path}");
            assert!(module_guard_for(path, &v2_lib::modules::Module::ALL.into_iter().collect()).is_none(), "{path}");
            assert!(!smells_like_a_write("POST", path) && !smells_like_a_write("GET", path), "{path}");
        }
    }

    fn keys(accounts: &[Account]) -> Vec<&str> {
        accounts.iter().map(|a| a.key.as_str()).collect()
    }

    #[test]
    fn adding_an_existing_key_needs_confirmation() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        load_or_init(root, Some("dev-read")).unwrap();
        save_accounts(root, &[acct("hr.sup", "sup-old")]).unwrap();
        seed_proposals(root, &["hr.sup", "hr.emp", "hr.admin"]);
        let store = MemoryStore::default();

        let picks = vec![pick("hr.sup", "sup-new", "pw-new"), pick("hr.emp", "emp1", "pw-emp")];
        let confirm = add_proposals_with(root, &store, picks.clone(), vec![]).unwrap();
        assert_eq!(confirm, vec!["hr.sup".to_string()]);
        let now = load_accounts(root).unwrap();
        assert_eq!(keys(&now), ["hr.sup", "hr.emp"]);
        assert_eq!(now[0], acct("hr.sup", "sup-old"), "not overwritten without confirmation");
        assert_eq!(now[1].password, "pw-emp");
        // What was added leaves the proposals; the rest stays to be decided.
        let left: Vec<String> = proposals_with(root).unwrap().into_iter().map(|p| p.key).collect();
        assert_eq!(left, ["hr.sup", "hr.admin"]);

        // Confirmed, it replaces in place.
        let confirm = add_proposals_with(root, &store, vec![picks[0].clone()], vec!["hr.sup".into()]).unwrap();
        assert!(confirm.is_empty(), "{confirm:?}");
        let now = load_accounts(root).unwrap();
        assert_eq!(keys(&now), ["hr.sup", "hr.emp"]);
        assert_eq!((now[0].username.as_str(), now[0].password.as_str()), ("sup-new", "pw-new"));
        let left: Vec<String> = proposals_with(root).unwrap().into_iter().map(|p| p.key).collect();
        assert_eq!(left, ["hr.admin"]);
    }

    #[test]
    fn empty_password_uses_the_default() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        load_or_init(root, Some("dev-read")).unwrap();
        let store = MemoryStore::default();
        let both = || vec![pick("hr.ok", "ok1", "typed"), pick("hr.sup", "sup1", "")];

        // No default yet: refused for that key, and nothing is written.
        let err = add_proposals_with(root, &store, both(), vec![]).unwrap_err();
        assert!(err.contains("hr.sup") && err.contains("no default password set - type one"), "{err}");
        assert!(load_accounts(root).unwrap().is_empty());

        set_default_password_with(root, &store, &active_id(root).unwrap(), "Default-Pw1").unwrap();
        let confirm = add_proposals_with(root, &store, both(), vec![]).unwrap();
        assert!(confirm.is_empty());
        let now = load_accounts(root).unwrap();
        assert_eq!(now.iter().find(|a| a.key == "hr.sup").unwrap().password, "Default-Pw1");
        assert_eq!(now.iter().find(|a| a.key == "hr.ok").unwrap().password, "typed", "a typed one wins");

        // A pick that is not a usable account is refused as a whole.
        assert!(add_proposals_with(root, &store, vec![pick("Bad Key", "u", "p")], vec![]).is_err());
        assert!(add_proposals_with(root, &store, vec![pick("hr.x", " ", "p")], vec![]).is_err());
        assert_eq!(load_accounts(root).unwrap().len(), 2);
    }

    // ---- Review fixes: nothing echoes a password; the mark takes them away

    #[tokio::test]
    async fn a_password_that_does_not_parse_is_never_echoed() {
        let _root = crate::serial::autorun();
        let dir = bridge_root();
        let root = dir.path();
        mark_test_environment(root);

        let mut p = proposal("hr.sup", "sup1");
        p["password"] = json!(4815162342u64);
        let (status, out) = call("POST", "/accounts-propose", &json!({ "accounts": [p] }).to_string()).await;
        assert_eq!(status, 400, "{out}");
        assert!(!out.contains("4815162342"), "{out}");
        assert!(
            out.contains("each account needs a key, a label and a username as text, and a password as text when one is given"),
            "{out}"
        );
        assert!(proposals_text(root).is_empty());
    }

    #[test]
    fn an_unreadable_proposals_file_is_never_echoed_or_logged() {
        let _log = crate::serial::log_tail();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        load_or_init(root, Some("dev-read")).unwrap();
        let path = proposals_path_for(root, &active_id(root).unwrap());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"[{"key":"hr.sup","label":"x","username":"u","password":98765432}]"#).unwrap();

        let err = proposals_with(root).unwrap_err();
        assert!(!err.contains("98765432"), "{err}");
        let err = add_proposals_with(root, &MemoryStore::default(), vec![pick("hr.sup", "u", "")], vec![]).unwrap_err();
        assert!(!err.contains("98765432"), "{err}");
        let tail = v2_lib::applog::recent(500);
        assert!(tail.iter().any(|l| l.message.contains("proposed accounts")), "the cause is on record: {tail:?}");
        assert!(tail.iter().all(|l| !l.message.contains("98765432")), "{tail:?}");
    }

    fn input_for(root: &Path, test_environment: bool) -> EnvInput {
        let e = list(root).into_iter().next().unwrap();
        EnvInput {
            id: e.id,
            name: e.name,
            start_url: e.start_url,
            allowed_origins: e.allowed_origins,
            db_id: e.db_id,
            test_environment,
            test_prefix: None,
            password_expiry_query: None,
            active_session_query: None,
            account_lookup: None,
            seeder: None,
        }
    }

    #[tokio::test]
    async fn unmarking_a_test_environment_strips_its_proposed_passwords() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        load_or_init(root, Some("dev-read")).unwrap();
        let store = MemoryStore::default();
        save_with(root, &store, input_for(root, true)).await.unwrap();
        seed_proposals_with(root, &[("hr.sup", Some("Db-Pw-1")), ("hr.emp", None)]);
        assert!(proposals_text(root).contains("Db-Pw-1"));

        // Saved again still marked: nothing is touched.
        save_with(root, &store, input_for(root, true)).await.unwrap();
        assert!(proposals_text(root).contains("Db-Pw-1"));

        save_with(root, &store, input_for(root, false)).await.unwrap();
        let text = proposals_text(root);
        assert!(!text.contains("Db-Pw-1"), "{text}");
        let view = proposals_with(root).unwrap();
        assert_eq!(view.iter().map(|p| (p.key.as_str(), p.has_password)).collect::<Vec<_>>(), [("hr.sup", false), ("hr.emp", false)]);

        // And the add after it does not have one to use.
        let err = add_proposals_with(root, &store, vec![pick("hr.sup", "hr.sup-user", "")], vec![]).unwrap_err();
        assert!(err.contains("no default password set - type one"), "{err}");
    }

    /// A password left in the file (a strip that failed, a restored backup)
    /// is not used, or reported, outside a test environment.
    #[test]
    fn a_stored_password_counts_only_in_a_test_environment() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        load_or_init(root, Some("dev-read")).unwrap();
        seed_proposals_with(root, &[("hr.sup", Some("Db-Pw-1"))]);
        let store = MemoryStore::default();
        set_default_password_with(root, &store, &active_id(root).unwrap(), "Default-Pw1").unwrap();

        assert!(!proposals_with(root).unwrap()[0].has_password);
        assert!(add_proposals_with(root, &store, vec![pick("hr.sup", "hr.sup-user", "")], vec![]).unwrap().is_empty());
        assert_eq!(load_accounts(root).unwrap()[0].password, "Default-Pw1");
    }
}

#[test]
fn old_environment_reads_reset_switch_off() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let id = load_or_init(root, Some("dev-read")).unwrap().active;
    let path = v2_lib::autorun::roots::shared_of(root).join("environments.json");
    let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    v["environments"][0].as_object_mut().unwrap().remove("reset_expired_passwords");
    std::fs::write(&path, v.to_string()).unwrap();
    let e = active(root).unwrap();
    assert_eq!(e.id, id);
    assert!(!e.reset_expired_passwords);
}

#[test]
fn the_reset_switch_moves_only_by_its_own_command() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let id = load_or_init(root, Some("dev-read")).unwrap().active;
    assert!(!active(root).unwrap().reset_expired_passwords);
    set_reset_expired_passwords(root, &id, true).unwrap();
    assert!(active(root).unwrap().reset_expired_passwords);
    // A save from a form (which cannot say) keeps what the file holds.
    let mut e = active(root).unwrap();
    e.reset_expired_passwords = false;
    e.name = "Renamed".into();
    save_env_with(root, e, known).unwrap();
    assert!(active(root).unwrap().reset_expired_passwords);
    // A new environment never arrives with it on.
    let mut fresh = env("", "Another", "");
    fresh.reset_expired_passwords = true;
    let file = save_env_with(root, fresh, known).unwrap();
    assert!(file.environments.iter().filter(|e| e.name == "Another").all(|e| !e.reset_expired_passwords));
    set_reset_expired_passwords(root, &id, false).unwrap();
    assert!(!active(root).unwrap().reset_expired_passwords);
    assert!(set_reset_expired_passwords(root, "env-nothere", true).is_err());
}

#[test]
fn removing_an_environment_deletes_its_held_passwords_and_check_marks() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (_first, qa) = two_envs(root);
    let pending = v2_lib::autorun::accounts::pending_path_for(root, &qa);
    std::fs::create_dir_all(pending.parent().unwrap()).unwrap();
    std::fs::write(&pending, r#"{"a":"Abc@123"}"#).unwrap();
    let marks = v2_lib::autorun::roots::shared_of(root).join("sign_in_checks").join(format!("{qa}.json"));
    std::fs::create_dir_all(marks.parent().unwrap()).unwrap();
    std::fs::write(&marks, "{}").unwrap();
    remove_env(root, &qa).unwrap();
    assert!(!pending.exists(), "a held password outlived its environment");
    assert!(!marks.exists());
}
