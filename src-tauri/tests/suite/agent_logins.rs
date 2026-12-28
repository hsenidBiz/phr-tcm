//! The assistant's database logins: sync the saved accounts' passwords,
//! search the account table's logins and add them as accounts. The same
//! functions the person's buttons use, behind bridge routes; no answer ever
//! carries a password.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use v2_lib::ai_bridge::{
    accounts_db_add_in, accounts_db_logins_in, accounts_sync_in, call_environment, route, BridgeContext,
    ENVIRONMENT_MOVED,
};
use v2_lib::autorun::account_lookup::NOT_TEST;
use v2_lib::autorun::accounts::{load_accounts_for, save_accounts, Account};
use v2_lib::autorun::data_changed::on_data_changed;
use v2_lib::autorun::setup_find::RowSource;
use v2_lib::commands::environments::SEARCH_LIMIT;
use v2_lib::db::credentials::{label_of, MemoryStore};
use v2_lib::environments::{
    active_id, last_fill_db, load_or_init, load_proposals, save_env, set_active, set_last_fill_db, Environment,
};
use v2_lib::events::AutorunDataKind;

const OLD: &str = "Old-Pw-1111";
const NEW: &str = "New-Pw-7731";
const SAME: &str = "Same-Pw-2222";

/// A database answering the column list, the login list and the password rows.
struct Fake {
    logins: Vec<String>,
    rows: Vec<(String, String)>,
    asked: Mutex<Vec<String>>,
    /// Selects this environment (id) under this root while it answers.
    switch: Option<(PathBuf, String)>,
    /// Saves these accounts under this root while it answers, as a person
    /// working in the app would.
    meanwhile: Option<(PathBuf, Vec<Account>)>,
}

impl Fake {
    fn new(rows: &[(&str, &str)]) -> Fake {
        Fake {
            logins: rows.iter().map(|r| r.0.to_string()).collect(),
            rows: rows.iter().map(|r| (r.0.to_string(), r.1.to_string())).collect(),
            asked: Mutex::new(vec![]),
            switch: None,
            meanwhile: None,
        }
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

fn table(header: &[&str], body: Vec<String>) -> String {
    let n = body.len();
    let rule = header.iter().map(|h| "-".repeat(h.len())).collect::<Vec<_>>().join("\t");
    format!("{}\n{rule}\n{}\n\n({n} rows affected)\n", header.join("\t"), body.join("\n"))
}

impl RowSource for Fake {
    async fn select(&self, sql: &str) -> Result<String, String> {
        self.asked.lock().unwrap().push(sql.to_string());
        if let Some((root, id)) = &self.switch {
            set_active(root, id).unwrap();
        }
        if let Some((root, accounts)) = &self.meanwhile {
            save_accounts(root, accounts).unwrap();
        }
        Ok(if sql.contains("INFORMATION_SCHEMA") {
            table(&["COLUMN_NAME", "DATA_TYPE"], vec!["USRACC_USER_ID\tnvarchar".into(), "USRACC_PASSWORD\tnvarchar".into()])
        } else if sql.contains("USRACC_PASSWORD") {
            table(&["USRACC_USER_ID", "USRACC_PASSWORD"], self.rows.iter().map(|(u, p)| format!("{u}\t{p}")).collect())
        } else {
            table(&["USRACC_USER_ID"], self.logins.clone())
        })
    }
}

fn known() -> Vec<String> {
    ["dev-read", "dev-login", "qa-read", "own"].iter().map(|s| s.to_string()).collect()
}

fn first_env(root: &Path) -> Environment {
    load_or_init(root, None).unwrap().environments.into_iter().next().unwrap()
}

/// A root whose one environment is (or is not) a test environment.
fn root_with(test: bool) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    load_or_init(dir.path(), Some("dev-read")).unwrap();
    let mut e = first_env(dir.path());
    e.test_environment = test;
    save_env(dir.path(), e, &known()).unwrap();
    let id = active_id(dir.path()).unwrap();
    (dir, id)
}

/// A second test environment beside the first, on another database, not
/// selected.
fn second_env(root: &Path) -> String {
    let mut e = first_env(root);
    e.id = String::new();
    e.name = "QA".into();
    e.db_id = "qa-read".into();
    let file = save_env(root, e, &known()).unwrap();
    file.environments.iter().find(|e| e.name == "QA").unwrap().id.clone()
}

fn account(key: &str, username: &str, password: &str) -> Account {
    Account { key: key.into(), label: key.into(), username: username.into(), password: password.into(), password_source: None }
}

/// How many times the accounts under `root` were said to have changed.
fn watch(root: &Path) -> Arc<Mutex<u32>> {
    let seen = Arc::new(Mutex::new(0));
    let (mine, root) = (seen.clone(), root.to_path_buf());
    on_data_changed(move |at, kinds| {
        if at == root && kinds.contains(&AutorunDataKind::Accounts) {
            *mine.lock().unwrap() += 1;
        }
    });
    seen
}

fn parsed(out: &str) -> Value {
    serde_json::from_str(out).unwrap_or_else(|_| panic!("not JSON: {out}"))
}

fn no_password_in(out: &str) {
    for secret in [OLD, NEW, SAME] {
        assert!(!out.contains(secret), "{out}");
    }
}

#[tokio::test]
async fn sync_answers_counts_and_never_a_password() {
    let (dir, id) = root_with(true);
    let root = dir.path();
    save_accounts(root, &[account("a", "u1", OLD), account("b", "u2", SAME), account("c", "u3", OLD)]).unwrap();
    let changed = watch(root);
    let store = MemoryStore::default();
    let fake = Fake::new(&[("u1", NEW), ("u2", SAME)]);

    let (status, out) = accounts_sync_in(root, &store, Ok(&fake), "{}").await;
    assert_eq!(status, 200, "{out}");
    let v = parsed(&out);
    assert_eq!((&v["updated"], &v["unchanged"], &v["no_row"]), (&json!(1), &json!(1), &json!(1)), "{out}");
    no_password_in(&out);
    let saved = load_accounts_for(root, &id).unwrap();
    assert_eq!(saved.iter().map(|a| a.password.as_str()).collect::<Vec<_>>(), [NEW, SAME, OLD]);
    assert_eq!(*changed.lock().unwrap(), 1);

    // A call with no arguments at all arrives as null: every account.
    let (status, out) = accounts_sync_in(root, &store, Ok(&fake), "null").await;
    assert_eq!(status, 200, "{out}");

    // Nothing left to change: nothing is announced.
    let (status, out) = accounts_sync_in(root, &store, Ok(&fake), r#"{"accounts":["a"]}"#).await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(parsed(&out)["unchanged"], 1, "{out}");
    assert_eq!(*changed.lock().unwrap(), 1);
}

#[tokio::test]
async fn sync_refuses_an_account_that_is_not_saved() {
    let (dir, id) = root_with(true);
    let root = dir.path();
    save_accounts(root, &[account("a", "u1", OLD)]).unwrap();
    let fake = Fake::new(&[("u1", NEW)]);

    let (status, out) = accounts_sync_in(root, &MemoryStore::default(), Ok(&fake), r#"{"accounts":["a","ghost"]}"#).await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("\"ghost\""), "{out}");
    assert!(fake.asked().is_empty(), "{:?}", fake.asked());
    assert_eq!(load_accounts_for(root, &id).unwrap()[0].password, OLD);
}

#[tokio::test]
async fn sync_is_left_to_the_person_when_the_database_changed() {
    let (dir, id) = root_with(true);
    let root = dir.path();
    save_accounts(root, &[account("a", "u1", OLD)]).unwrap();
    set_last_fill_db(root, &id, "qa-read");
    let store = MemoryStore::default();
    let (was, now) = (label_of(&store, "qa-read").unwrap(), label_of(&store, "dev-read").unwrap());
    let fake = Fake::new(&[("u1", NEW)]);

    let (status, out) = accounts_sync_in(root, &store, Ok(&fake), "{}").await;
    assert_eq!(status, 409, "{out}");
    assert!(out.contains(&was) && out.contains(&now) && out.contains("Sync Database"), "{out}");
    assert!(fake.asked().is_empty(), "{:?}", fake.asked());
    assert_eq!(load_accounts_for(root, &id).unwrap()[0].password, OLD);
}

#[tokio::test]
async fn search_lists_logins_and_marks_saved_ones() {
    let (dir, _) = root_with(true);
    let root = dir.path();
    save_accounts(root, &[account("a", "u1", OLD)]).unwrap();
    let fake = Fake::new(&[("u1", NEW), ("u2", SAME)]);

    let (status, out) = accounts_db_logins_in(root, Ok(&fake), r#"{"search":"u"}"#).await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(
        parsed(&out),
        json!({ "logins": [{ "login": "u1", "saved": true }, { "login": "u2", "saved": false }], "cut_short": false })
    );
    no_password_in(&out);
    assert!(fake.asked().iter().all(|q| !q.contains("USRACC_PASSWORD")), "{:?}", fake.asked());
}

#[tokio::test]
async fn a_blank_search_lists_the_first_logins() {
    let (dir, _) = root_with(true);
    let root = dir.path();
    let fake = Fake::new(&[("u1", NEW)]);

    let (status, out) = accounts_db_logins_in(root, Ok(&fake), r#"{"search":""}"#).await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(parsed(&out)["logins"][0]["login"], "u1", "{out}");

    let long = json!({ "search": "x".repeat(SEARCH_LIMIT + 1) }).to_string();
    let (status, out) = accounts_db_logins_in(root, Ok(&fake), &long).await;
    assert_eq!(status, 400, "{out}");
    assert_eq!(fake.asked().len(), 1, "the long search asked nothing");
}

#[tokio::test]
async fn add_saves_the_password_and_answers_logins_only() {
    let (dir, id) = root_with(true);
    let root = dir.path();
    save_accounts(root, &[account("a", "u1", OLD)]).unwrap();
    let changed = watch(root);
    let fake = Fake::new(&[("u2", NEW)]);

    let (status, out) = accounts_db_add_in(root, Ok(&fake), r#"{"logins":["u1","u2","gone"]}"#).await;
    assert_eq!(status, 200, "{out}");
    let v = parsed(&out);
    assert_eq!(v["environment"], first_env(root).name, "{out}");
    assert_eq!(v["added"], json!([{ "key": "u2", "username": "u2" }]), "{out}");
    assert_eq!(v["already_saved"], 1, "{out}");
    assert_eq!(v["not_added"][0]["login"], "gone", "{out}");
    assert!(v["not_added"][0]["reason"].as_str().unwrap().contains("no row"), "{out}");
    no_password_in(&out);
    let saved = load_accounts_for(root, &id).unwrap();
    assert_eq!(saved.iter().find(|a| a.key == "u2").unwrap().password, NEW);
    assert_eq!(*changed.lock().unwrap(), 1);
}

#[tokio::test]
async fn add_refuses_an_empty_list() {
    let (dir, _) = root_with(true);
    let fake = Fake::new(&[]);
    for body in [r#"{"logins":[]}"#, r#"{"logins":["  "]}"#, "{}", ""] {
        let (status, out) = accounts_db_add_in(dir.path(), Ok(&fake), body).await;
        assert_eq!(status, 400, "{body}: {out}");
    }
    assert!(fake.asked().is_empty(), "{:?}", fake.asked());
}

#[tokio::test]
async fn each_is_refused_off_a_test_environment() {
    let (dir, id) = root_with(false);
    let root = dir.path();
    save_accounts(root, &[account("a", "u1", OLD)]).unwrap();
    let fake = Fake::new(&[("u1", NEW)]);

    let answers = [
        accounts_sync_in(root, &MemoryStore::default(), Ok(&fake), "{}").await,
        accounts_db_logins_in(root, Ok(&fake), r#"{"search":""}"#).await,
        accounts_db_add_in(root, Ok(&fake), r#"{"logins":["u2"]}"#).await,
    ];
    for (status, out) in answers {
        assert_eq!(status, 400, "{out}");
        assert!(out.contains(NOT_TEST), "{out}");
    }
    assert!(fake.asked().is_empty(), "{:?}", fake.asked());
    assert_eq!(load_accounts_for(root, &id).unwrap().len(), 1);
}

#[tokio::test]
async fn an_unknown_field_is_refused_without_repeating_it() {
    let (dir, _) = root_with(true);
    let root = dir.path();
    let fake = Fake::new(&[]);
    let body = json!({ "accounts": ["a"], "search": "u", "logins": ["u1"], "password": NEW }).to_string();

    let answers = [
        accounts_sync_in(root, &MemoryStore::default(), Ok(&fake), &body).await,
        accounts_db_logins_in(root, Ok(&fake), &body).await,
        accounts_db_add_in(root, Ok(&fake), &body).await,
    ];
    for (status, out) in answers {
        assert_eq!(status, 400, "{out}");
        no_password_in(&out);
    }
    assert!(fake.asked().is_empty(), "{:?}", fake.asked());
}

#[tokio::test]
async fn a_switch_during_the_lookup_writes_nothing_to_the_other_environment() {
    let (dir, first) = root_with(true);
    let root = dir.path();
    let other = second_env(root);
    save_accounts(root, &[account("a", "u1", OLD)]).unwrap();
    let sources = |id: &str| -> Vec<Option<String>> {
        load_accounts_for(root, id).unwrap().into_iter().map(|a| a.password_source).collect()
    };

    // Sync: the first environment's account is updated from its own
    // database, and the other environment learns nothing.
    let fake = Fake { switch: Some((root.to_path_buf(), other.clone())), ..Fake::new(&[("u1", NEW)]) };
    let (status, out) = accounts_sync_in(root, &MemoryStore::default(), Ok(&fake), "{}").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(active_id(root).unwrap(), other, "the switch happened");
    assert_eq!(load_accounts_for(root, &first).unwrap()[0].password, NEW);
    assert_eq!(sources(&first), [Some("dev-read".to_string())]);
    assert_eq!(last_fill_db(root, &first).as_deref(), Some("dev-read"));
    assert!(load_accounts_for(root, &other).unwrap().is_empty());
    assert_eq!(last_fill_db(root, &other), None);

    // Add: the login goes to the environment it was asked in.
    set_active(root, &first).unwrap();
    let fake = Fake { switch: Some((root.to_path_buf(), other.clone())), ..Fake::new(&[("u2", SAME)]) };
    let (status, out) = accounts_db_add_in(root, Ok(&fake), r#"{"logins":["u2"]}"#).await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(active_id(root).unwrap(), other, "the switch happened");
    assert_eq!(parsed(&out)["added"], json!([{ "key": "u2", "username": "u2" }]), "{out}");
    assert_eq!(sources(&first), [Some("dev-read".to_string()), Some("dev-read".to_string())]);
    assert_eq!(last_fill_db(root, &first).as_deref(), Some("dev-read"));
    assert!(load_accounts_for(root, &other).unwrap().is_empty());
    assert_eq!(last_fill_db(root, &other), None);
}

/// A login the person saved while the lookup ran is not said to be added.
#[tokio::test]
async fn added_names_only_what_the_call_appended() {
    let (dir, _) = root_with(true);
    let root = dir.path();
    let theirs = vec![account("hand", "u1", OLD)];
    let fake = Fake { meanwhile: Some((root.to_path_buf(), theirs)), ..Fake::new(&[("u1", NEW), ("u2", SAME)]) };

    let (status, out) = accounts_db_add_in(root, Ok(&fake), r#"{"logins":["u1","u2"]}"#).await;
    assert_eq!(status, 200, "{out}");
    let v = parsed(&out);
    assert_eq!(v["added"], json!([{ "key": "u2", "username": "u2" }]), "{out}");
    assert_eq!(v["already_saved"], 1, "{out}");
}

/// An empty list is not "every account": leaving it out is.
#[tokio::test]
async fn an_empty_list_of_accounts_syncs_nothing() {
    let (dir, id) = root_with(true);
    let root = dir.path();
    save_accounts(root, &[account("a", "u1", OLD)]).unwrap();
    let fake = Fake::new(&[("u1", NEW)]);

    for body in [r#"{"accounts":[]}"#, r#"{"accounts":[""]}"#, r#"{"accounts":[" ","  "]}"#] {
        let (status, out) = accounts_sync_in(root, &MemoryStore::default(), Ok(&fake), body).await;
        assert_eq!(status, 400, "{body}: {out}");
        assert!(out.contains("leave `accounts` out"), "{body}: {out}");
    }
    assert!(fake.asked().is_empty(), "{:?}", fake.asked());
    assert_eq!(load_accounts_for(root, &id).unwrap()[0].password, OLD);
}

/// The database read is the environment's own, whatever the context still
/// holds; the context's switches stay as they were.
#[test]
fn a_call_reads_the_database_of_the_environment_it_works_on() {
    let (dir, id) = root_with(true);
    let root = dir.path();
    let mut ctx = BridgeContext {
        db_id: Some("qa-read".into()),
        disabled_tools: vec!["db_query".into()],
        ..Default::default()
    };
    ctx.gate.env_id = Some(id.clone());

    let (env, db) = call_environment(&ctx, root).unwrap();
    assert_eq!((env.id.as_str(), db.db_id.as_deref()), (id.as_str(), Some("dev-read")));
    assert_eq!(db.disabled_tools, ["db_query"]);

    // No environment named: the active one.
    ctx.gate.env_id = None;
    assert_eq!(call_environment(&ctx, root).unwrap().0.id, id);

    ctx.gate.env_id = Some("another".into());
    let (status, out) = call_environment(&ctx, root).map(|_| ()).unwrap_err();
    assert_eq!((status, out.as_str()), (409, ENVIRONMENT_MOVED));
}

/// A call that arrived for one environment does nothing in another.
#[tokio::test]
async fn a_call_for_an_environment_that_is_no_longer_active_does_nothing() {
    let _root = crate::serial::autorun();
    let (dir, id) = root_with(true);
    let root = dir.path();
    v2_lib::autorun::store::set_root(root.to_path_buf());
    save_accounts(root, &[account("a", "u1", OLD)]).unwrap();
    let lookup = first_env(root).account_lookup;
    let mut ctx = BridgeContext::default();
    ctx.gate.env_id = Some("another".into());

    for (path, body) in [
        ("/accounts-sync", "{}"),
        ("/accounts-db-logins", r#"{"search":""}"#),
        ("/accounts-db-add", r#"{"logins":["u2"]}"#),
        ("/accounts-propose", r#"{"accounts":[{"key":"hr.sup","username":"sup1"}]}"#),
        ("/accounts-lookup-set", r#"{"table":"dbo.Users","username_column":"Login"}"#),
    ] {
        let (status, out) = route(&ctx, None, "POST", path, body, "1.0.0").await;
        assert_eq!((status, out.as_str()), (409, ENVIRONMENT_MOVED), "{path}");
    }
    assert_eq!(load_accounts_for(root, &id).unwrap().len(), 1);
    assert!(load_proposals(root, &id).unwrap().is_empty());
    assert_eq!(first_env(root).account_lookup, lookup);
}

/// The routes are wired: each answers in its own words, not "no such route".
#[tokio::test]
async fn the_routes_answer_through_the_bridge() {
    let _root = crate::serial::autorun();
    let (dir, _) = root_with(false);
    v2_lib::autorun::store::set_root(dir.path().to_path_buf());

    for (path, body) in [
        ("/accounts-sync", "{}"),
        ("/accounts-db-logins", r#"{"search":""}"#),
        ("/accounts-db-add", r#"{"logins":["u1"]}"#),
    ] {
        let (status, out) = route(&BridgeContext::default(), None, "POST", path, body, "1.0.0").await;
        assert_eq!(status, 400, "{path}: {out}");
        assert!(out.contains(NOT_TEST), "{path}: {out}");
    }
}

// ---- the username column is never a password column ----

use v2_lib::autorun::account_lookup::AccountLookup;
use v2_lib::db::password_guard::username_is_a_password;

/// Set up as an earlier build would have let an assistant set it: the logins
/// listed or added would be the passwords.
#[tokio::test]
async fn logins_are_not_read_from_a_password_column() {
    for (username, password) in [("[usracc_password]", "USRACC_PASSWORD"), ("UserPwd", "Secret"), ("Secret", "secret")] {
        let (dir, id) = root_with(true);
        let lookup = AccountLookup {
            table: "PeoplesHR.HS_SM_USER_ACCOUNT".into(),
            username_column: username.into(),
            password_column: password.into(),
        };
        v2_lib::environments::set_account_lookup(dir.path(), &id, lookup).unwrap();
        let db = Fake::new(&[("u1", NEW)]);
        let want = (409, username_is_a_password(username.trim_matches(['[', ']'])));
        assert_eq!(accounts_db_logins_in(dir.path(), Ok(&db), r#"{"search":""}"#).await, want, "{username}");
        assert_eq!(accounts_db_add_in(dir.path(), Ok(&db), r#"{"logins":["u1"]}"#).await, want, "{username}");
        assert!(db.asked().is_empty(), "{:?}", db.asked());
        assert!(load_accounts_for(dir.path(), &id).unwrap().is_empty());
    }
}

/// Another environment's password column is one too, and so is a name the
/// detection would pick, whatever password column is named beside it.
#[tokio::test]
async fn the_assistant_cannot_set_a_password_column_as_the_username_column() {
    let _root = crate::serial::autorun();
    let (dir, id) = root_with(true);
    let other = second_env(dir.path());
    let theirs = AccountLookup { table: "dbo.Users".into(), username_column: "Login".into(), password_column: "Secret".into() };
    v2_lib::environments::set_account_lookup(dir.path(), &other, theirs).unwrap();
    v2_lib::autorun::store::set_root(dir.path().to_path_buf());
    let before = first_env(dir.path()).account_lookup;
    for body in [
        r#"{"table":"PeoplesHR.HS_SM_USER_ACCOUNT","username_column":"USRACC_PASSWORD"}"#,
        r#"{"table":"dbo.Other","username_column":"[secret]"}"#,
        r#"{"table":"dbo.Other","username_column":"UserPwd","password_column":"Decoy"}"#,
        r#"{"table":"dbo.Other","username_column":"Login2","password_column":"[login2]"}"#,
    ] {
        let (status, out) = route(&BridgeContext::default(), None, "POST", "/accounts-lookup-set", body, "1.0.0").await;
        assert_eq!(status, 400, "{body}: {out}");
        assert!(out.contains("looks like a password column") && out.contains("Edit environments"), "{out}");
    }
    assert_eq!(first_env(dir.path()).account_lookup, before);
    assert_eq!(first_env(dir.path()).id, id);
}
