//! Database logins for the assistant: sync the saved accounts' passwords,
//! search the account table's logins and add them as accounts. The same
//! functions the person's buttons use. A password is read from the database
//! and saved here; no answer and no log line carries one.

use super::*;
use crate::autorun::account_lookup::{NoRows, LIST_LIMIT, NOT_TEST};
use crate::autorun::setup_find::RowSource;
use crate::commands::environments::{
    add_logins_in, fill_accounts_in, fill_db_change_in, list_logins_in, SEARCH_LIMIT, SEARCH_TOO_LONG, TOO_MANY_LOGINS,
};
use crate::db::SecretStore;
use crate::environments::Environment;
use crate::events::AutorunDataKind;
use std::path::Path;

/// What each route reads.
const SYNC_SHAPE: &str = "{ \"accounts\"?: [<an account key>] }, every saved account when left out";
const SEARCH_SHAPE: &str = "{ \"search\": \"<part of a login, or empty for the first ones>\" }";
const ADD_SHAPE: &str = "{ \"logins\": [<a login>, at least one] }";

pub(crate) async fn accounts_sync(ctx: &BridgeContext, body: &str) -> (u16, String) {
    let root = match autorun_root() {
        Ok(r) => r,
        Err(refused) => return refused,
    };
    // With no store there is no database either: the store only names them.
    let none = crate::db::credentials::MemoryStore::default();
    let store: &dyn SecretStore = ctx.db_secrets.as_deref().unwrap_or(&none);
    match stage_db(ctx) {
        Ok(db) => accounts_sync_in(&root, store, Ok(&crate::autorun::active_login::StageRows(&db)), body).await,
        Err(refused) => accounts_sync_in::<NoRows>(&root, store, Err(lookup_refusal(refused)), body).await,
    }
}

pub(crate) async fn accounts_db_logins(ctx: &BridgeContext, body: &str) -> (u16, String) {
    let root = match autorun_root() {
        Ok(r) => r,
        Err(refused) => return refused,
    };
    match stage_db(ctx) {
        Ok(db) => accounts_db_logins_in(&root, Ok(&crate::autorun::active_login::StageRows(&db)), body).await,
        Err(refused) => accounts_db_logins_in::<NoRows>(&root, Err(lookup_refusal(refused)), body).await,
    }
}

pub(crate) async fn accounts_db_add(ctx: &BridgeContext, body: &str) -> (u16, String) {
    let root = match autorun_root() {
        Ok(r) => r,
        Err(refused) => return refused,
    };
    match stage_db(ctx) {
        Ok(db) => accounts_db_add_in(&root, Ok(&crate::autorun::active_login::StageRows(&db)), body).await,
        Err(refused) => accounts_db_add_in::<NoRows>(&root, Err(lookup_refusal(refused)), body).await,
    }
}

/// The body as `T`, refused in our own words: serde's would quote a value it
/// could not read, and the value may be a password.
fn read_body<T: serde::de::DeserializeOwned>(body: &str, tool: &str, shape: &str) -> Result<T, (u16, String)> {
    // A call with no arguments arrives as "null".
    serde_json::from_str(if matches!(body.trim(), "" | "null") { "{}" } else { body })
        .map_err(|_| (400, format!("that is not what {tool} reads. Expected {shape}.")))
}

/// The active environment, which these tools work on only when it is a test
/// environment.
fn test_env(root: &Path) -> Result<Environment, (u16, String)> {
    let env = crate::environments::active(root).map_err(|e| (500, e))?;
    if !env.test_environment {
        return Err((400, format!("{NOT_TEST} - mark it in Edit environments first")));
    }
    Ok(env)
}

/// `POST /accounts-sync` with the place the passwords are read given. When the
/// environment's database is not the one the last Sync Database read, the
/// person has to say so, in the app.
pub async fn accounts_sync_in<S: RowSource>(
    root: &Path,
    store: &dyn SecretStore,
    rows: Result<&S, String>,
    body: &str,
) -> (u16, String) {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Asked {
        #[serde(default)]
        accounts: Option<Vec<String>>,
    }
    let asked: Asked = match read_body(body, "sync_account_passwords", SYNC_SHAPE) {
        Ok(a) => a,
        Err(refused) => return refused,
    };
    let env = match test_env(root) {
        Ok(e) => e,
        Err(refused) => return refused,
    };
    let keys = asked.accounts.unwrap_or_default();
    let saved = match crate::autorun::accounts::load_accounts_for(root, &env.id) {
        Ok(a) => a,
        Err(e) => return (500, e),
    };
    let strangers: Vec<String> = keys
        .iter()
        .filter(|k| !saved.iter().any(|a| a.key == k.trim()))
        .map(|k| format!("\"{}\"", k.trim()))
        .collect();
    if !strangers.is_empty() {
        return (
            400,
            format!(
                "no account named {} is saved in the environment {} - get_accounts lists the keys",
                strangers.join(", "),
                env.name
            ),
        );
    }
    match fill_db_change_in(root, store) {
        Ok(None) => {}
        Ok(Some(change)) => {
            return (
                409,
                format!(
                    "this environment now uses {} instead of {}, the database its last Sync Database read. Nothing was changed: the person has to confirm it, so ask them to press Sync Database in Auto Test, Accounts.",
                    change.to, change.from
                ),
            );
        }
        Err(e) => return (500, e),
    }
    match fill_accounts_in(root, rows, &keys).await {
        Ok(counts) => {
            if counts.updated > 0 {
                crate::autorun::data_changed::notify(root, AutorunDataKind::Accounts);
            }
            let mut out = serde_json::json!(counts);
            out["environment"] = serde_json::json!(env.name);
            (200, out.to_string())
        }
        Err(why) => (409, why),
    }
}

/// `POST /accounts-db-logins` with the place the logins are read given.
pub async fn accounts_db_logins_in<S: RowSource>(root: &Path, rows: Result<&S, String>, body: &str) -> (u16, String) {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Asked {
        search: String,
    }
    let asked: Asked = match read_body(body, "search_database_logins", SEARCH_SHAPE) {
        Ok(a) => a,
        Err(refused) => return refused,
    };
    if asked.search.chars().count() > SEARCH_LIMIT {
        return (400, SEARCH_TOO_LONG.to_string());
    }
    if let Err(refused) = test_env(root) {
        return refused;
    }
    match list_logins_in(root, rows, &asked.search).await {
        Ok(list) => (200, serde_json::json!(list).to_string()),
        Err(why) => (409, why),
    }
}

/// `POST /accounts-db-add` with the place the passwords are read given. The
/// answer names each account added, by key and username.
pub async fn accounts_db_add_in<S: RowSource>(root: &Path, rows: Result<&S, String>, body: &str) -> (u16, String) {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Asked {
        logins: Vec<String>,
    }
    let asked: Asked = match read_body(body, "add_database_logins", ADD_SHAPE) {
        Ok(a) => a,
        Err(refused) => return refused,
    };
    let wanted: Vec<String> =
        asked.logins.iter().map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty()).collect();
    if wanted.is_empty() {
        return (400, format!("\"logins\" names no login. Expected {ADD_SHAPE}."));
    }
    if asked.logins.len() > LIST_LIMIT as usize {
        return (400, TOO_MANY_LOGINS.to_string());
    }
    let env = match test_env(root) {
        Ok(e) => e,
        Err(refused) => return refused,
    };
    let load = || crate::autorun::accounts::load_accounts_for(root, &env.id);
    let before: std::collections::HashSet<String> = match load() {
        Ok(list) => list.into_iter().map(|a| a.key).collect(),
        Err(e) => return (500, e),
    };
    let counts = match add_logins_in(root, rows, &asked.logins).await {
        Ok(c) => c,
        Err(why) => return (409, why),
    };
    // `add_logins_in` answers counts: the keys it made are read back from the
    // same environment.
    let added: Vec<serde_json::Value> = match load() {
        Ok(list) => list
            .into_iter()
            .filter(|a| !before.contains(&a.key) && wanted.contains(&a.username.trim().to_lowercase()))
            .map(|a| serde_json::json!({ "key": a.key, "username": a.username }))
            .collect(),
        Err(e) => return (500, e),
    };
    if !added.is_empty() {
        crate::autorun::data_changed::notify(root, AutorunDataKind::Accounts);
    }
    let out = serde_json::json!({
        "environment": env.name,
        "added": added,
        "already_saved": counts.already_saved,
        "not_added": counts.not_added,
    });
    (200, out.to_string())
}
