//! The PMS seeder's address and key on each environment. The key lives only
//! in the secret store (`MemoryStore` here), never in the file and never in
//! the webview's view.

use std::path::Path;
use v2_lib::commands::environments::{
    clear_seeder_key_with, list_view, save_with, seeder_key_with, set_seeder_key_with, EnvInput,
};
use v2_lib::db::credentials::{MemoryStore, SecretStore};
use v2_lib::environments::{load_or_init, seeder_key_target, SeederSettings};
use v2_lib::seeder::address::pms_base;

fn input(name: &str, id: &str, address: &str) -> EnvInput {
    EnvInput {
        id: id.into(),
        name: name.into(),
        start_url: "https://hrm.example.dev/hr/home/index".into(),
        allowed_origins: vec![],
        db_id: "qa-read".into(),
        test_environment: false,
        test_prefix: None,
        password_expiry_query: None,
        active_session_query: None,
        account_lookup: None,
        seeder: Some(SeederSettings { pms_address: address.into() }),
    }
}

fn first_id(root: &Path) -> String {
    load_or_init(root, None).unwrap().active
}

#[test]
fn blank_address_derives_from_site() {
    assert_eq!(
        pms_base("https://hrm.example.dev/hr/home/index", "").unwrap(),
        "https://hrm.example.dev/hr/pmsv10/seeder"
    );
}

#[test]
fn start_url_without_a_host_is_refused() {
    assert_eq!(pms_base("", "").unwrap_err(), "Set the environment's start address first.");
}

#[test]
fn configured_address_is_trimmed() {
    assert_eq!(pms_base("https://a.dev/", "http://127.0.0.1:5090/seeder/").unwrap(), "http://127.0.0.1:5090/seeder");
    assert_eq!(pms_base("https://a.dev/", "https://x.dev/s/").unwrap(), "https://x.dev/s");
}

#[test]
fn plain_http_elsewhere_is_refused() {
    let why = "The PMS seeder address must start with https://, or be a local http://127.0.0.1 or http://localhost address.";
    assert_eq!(pms_base("https://a.dev/", "http://evil.dev/seeder").unwrap_err(), why);
    assert_eq!(pms_base("https://a.dev/", "http://127.0.0.1.evil.dev/seeder").unwrap_err(), why);
    assert_eq!(pms_base("https://a.dev/", "ftp://a.dev").unwrap_err(), why);
}

#[test]
fn key_is_stored_trimmed_under_its_own_target() {
    let dir = tempfile::tempdir().unwrap();
    let store = MemoryStore::default();
    let id = first_id(dir.path());
    set_seeder_key_with(dir.path(), &store, &id, "  k3y\n").unwrap();
    assert_eq!(store.get(&format!("env-seeder-key:pms:{id}")).unwrap().as_deref(), Some("k3y"));
    assert_eq!(seeder_key_target(&id), format!("env-seeder-key:pms:{id}"));
    assert_eq!(seeder_key_with(&store, &id).as_deref(), Some("k3y"));
    clear_seeder_key_with(dir.path(), &store, &id).unwrap();
    assert_eq!(seeder_key_with(&store, &id), None);
}

#[test]
fn blank_key_is_refused_and_not_stored() {
    let dir = tempfile::tempdir().unwrap();
    let store = MemoryStore::default();
    let id = first_id(dir.path());
    assert_eq!(set_seeder_key_with(dir.path(), &store, &id, "  \n").unwrap_err(), "Enter the PMS seeder key.");
    assert_eq!(seeder_key_with(&store, &id), None);
}

#[test]
fn older_environment_file_reads_with_no_seeder() {
    let dir = tempfile::tempdir().unwrap();
    let id = first_id(dir.path());
    let path = v2_lib::autorun::roots::shared_of(dir.path()).join("environments.json");
    let mut json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    for e in json["environments"].as_array_mut().unwrap() {
        e.as_object_mut().unwrap().remove("seeder");
    }
    std::fs::write(&path, json.to_string()).unwrap();
    let file = load_or_init(dir.path(), None).unwrap();
    let e = file.environments.iter().find(|e| e.id == id).unwrap();
    assert_eq!(e.seeder, SeederSettings::default());
}

#[tokio::test]
async fn a_saved_address_persists_and_a_save_without_one_keeps_it() {
    // These save the active environment's address, which is refused while any
    // test's Auto Test browser, run or account is in use, and which takes the
    // locks the environments tests time: hold what those tests hold.
    let _claims = crate::serial::autorun();
    let _slot = crate::serial::api_template_run();
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let dir = tempfile::tempdir().unwrap();
    let store = MemoryStore::default();
    let id = first_id(dir.path());
    save_with(dir.path(), &store, input("Default", &id, "https://p.dev/seeder")).await.unwrap();
    let mut again = input("Default", &id, "");
    again.seeder = None;
    save_with(dir.path(), &store, again).await.unwrap();
    let file = load_or_init(dir.path(), None).unwrap();
    assert_eq!(file.environments[0].seeder.pms_address, "https://p.dev/seeder");
}

#[tokio::test]
async fn a_new_environment_made_from_another_keeps_the_address_not_the_key() {
    // These save the active environment's address, which is refused while any
    // test's Auto Test browser, run or account is in use, and which takes the
    // locks the environments tests time: hold what those tests hold.
    let _claims = crate::serial::autorun();
    let _slot = crate::serial::api_template_run();
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let dir = tempfile::tempdir().unwrap();
    let store = MemoryStore::default();
    let id = first_id(dir.path());
    save_with(dir.path(), &store, input("Default", &id, "https://p.dev/seeder")).await.unwrap();
    set_seeder_key_with(dir.path(), &store, &id, "k3y").unwrap();
    let copy = save_with(dir.path(), &store, input("Copy", "", "https://p.dev/seeder")).await.unwrap();
    let new_id = copy.environments.iter().find(|e| e.name == "Copy").unwrap().id.clone();
    let file = load_or_init(dir.path(), None).unwrap();
    assert_eq!(file.environments.iter().find(|e| e.id == new_id).unwrap().seeder.pms_address, "https://p.dev/seeder");
    assert_eq!(seeder_key_with(&store, &new_id), None);
}

#[test]
fn public_view_has_flag_but_never_the_key() {
    let dir = tempfile::tempdir().unwrap();
    let store = MemoryStore::default();
    let id = first_id(dir.path());
    set_seeder_key_with(dir.path(), &store, &id, "k3y").unwrap();
    let view = list_view(dir.path(), &store, None).unwrap();
    let json = serde_json::to_string(&view).unwrap();
    assert!(json.contains("\"seeder_has_key\":true"), "{json}");
    assert!(!json.contains("k3y"), "{json}");
}

#[test]
fn an_environment_with_no_seeder_settings_writes_none() {
    let dir = tempfile::tempdir().unwrap();
    first_id(dir.path());
    let path = v2_lib::autorun::roots::shared_of(dir.path()).join("environments.json");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("seeder"), "{text}");
}

#[test]
fn an_unreadable_key_is_logged_without_the_key() {
    struct Broken;
    impl SecretStore for Broken {
        fn get(&self, _: &str) -> Result<Option<String>, String> {
            Err("the vault is locked".into())
        }
        fn put(&self, _: &str, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn remove(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn targets(&self, _: &str) -> Result<Vec<String>, String> {
            Ok(vec![])
        }
    }
    let _log = crate::serial::log_tail();
    assert_eq!(seeder_key_with(&Broken, "env-readfail"), None);
    let lines: Vec<String> = v2_lib::applog::recent(50).into_iter().map(|l| l.message).collect();
    assert!(lines.iter().any(|l| l.contains("could not read the seeder key") && l.contains("vault is locked")), "{lines:?}");
}
