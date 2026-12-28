//! Database logins for the assistant: sync the saved accounts' passwords,
//! search the account table's logins and add them as accounts. The same
//! functions the person's buttons use. A password is read from the database
//! and saved here; no answer and no log line carries one.

use super::*;
use crate::autorun::account_lookup::{NoRows, LIST_LIMIT};
use crate::autorun::setup_find::RowSource;
use crate::autorun::account_lookup::FIX_BY_TOOL;
use crate::commands::environments::{
    add_logins_for, fill_accounts_for, fill_db_change_for, list_logins_for, require_test, SEARCH_LIMIT,
    SEARCH_TOO_LONG, TOO_MANY_LOGINS,
};
use crate::db::SecretStore;
use crate::environments::Environment;
use crate::events::AutorunDataKind;
use std::path::Path;

/// What each route reads.
const SYNC_SHAPE: &str = "{ \"accounts\"?: [<an account key>] }, every saved account when left out";
const SEARCH_SHAPE: &str = "{ \"search\": \"<part of a login, or empty for the first ones>\" }";
const ADD_SHAPE: &str = "{ \"logins\": [<a login>, at least one] }";

/// The autorun root, the environment this call works on and `ctx` with that
/// environment's database in it.
fn for_call(ctx: &BridgeContext) -> Result<(std::path::PathBuf, Environment, BridgeContext), (u16, String)> {
    let root = autorun_root()?;
    let (env, db) = call_environment(ctx, &root)?;
    Ok((root, env, db))
}

pub(crate) async fn accounts_sync(ctx: &BridgeContext, body: &str) -> (u16, String) {
    let (root, env, ctx) = match for_call(ctx) {
        Ok(c) => c,
        Err(refused) => return refused,
    };
    // With no store there is no database either: the store only names them.
    let none = crate::db::credentials::MemoryStore::default();
    let store: &dyn SecretStore = ctx.db_secrets.as_deref().unwrap_or(&none);
    match stage_db(&ctx) {
        Ok(db) => sync_for(&root, &env, store, Ok(&crate::autorun::active_login::StageRows(&db)), body).await,
        Err(refused) => sync_for::<NoRows>(&root, &env, store, Err(lookup_refusal(refused)), body).await,
    }
}

pub(crate) async fn accounts_db_logins(ctx: &BridgeContext, body: &str) -> (u16, String) {
    let (root, env, ctx) = match for_call(ctx) {
        Ok(c) => c,
        Err(refused) => return refused,
    };
    match stage_db(&ctx) {
        Ok(db) => logins_for(&root, &env, Ok(&crate::autorun::active_login::StageRows(&db)), body).await,
        Err(refused) => logins_for::<NoRows>(&root, &env, Err(lookup_refusal(refused)), body).await,
    }
}

pub(crate) async fn accounts_db_add(ctx: &BridgeContext, body: &str) -> (u16, String) {
    let (root, env, ctx) = match for_call(ctx) {
        Ok(c) => c,
        Err(refused) => return refused,
    };
    match stage_db(&ctx) {
        Ok(db) => add_for(&root, &env, Ok(&crate::autorun::active_login::StageRows(&db)), body).await,
        Err(refused) => add_for::<NoRows>(&root, &env, Err(lookup_refusal(refused)), body).await,
    }
}

/// The body as `T`, refused in our own words: serde's would quote a value it
/// could not read, and the value may be a password.
fn read_body<T: serde::de::DeserializeOwned>(body: &str, tool: &str, shape: &str) -> Result<T, (u16, String)> {
    // A call with no arguments arrives as "null".
    serde_json::from_str(if matches!(body.trim(), "" | "null") { "{}" } else { body })
        .map_err(|_| (400, format!("that is not what {tool} reads. Expected {shape}.")))
}

/// These tools work only on a test environment.
fn test_only(env: &Environment) -> Result<(), (u16, String)> {
    require_test(env).map_err(|why| (400, why))
}

/// An assistant never reads logins out of a password column, however the
/// lookup came to name one.
fn logins_column(root: &Path, env: &Environment) -> Result<(), (u16, String)> {
    let protected = super::sql_bodies::protected_at(root)?;
    match crate::db::password_guard::username_refusal(&env.account_lookup, &protected) {
        Some(why) => Err((409, why)),
        None => Ok(()),
    }
}

fn active_env(root: &Path) -> Result<Environment, (u16, String)> {
    crate::environments::active(root).map_err(|e| (500, e))
}

/// `POST /accounts-sync` with the place the passwords are read given.
pub async fn accounts_sync_in<S: RowSource>(
    root: &Path,
    store: &dyn SecretStore,
    rows: Result<&S, String>,
    body: &str,
) -> (u16, String) {
    match active_env(root) {
        Ok(env) => sync_for(root, &env, store, rows, body).await,
        Err(refused) => refused,
    }
}

/// When the environment's database is not the one the last Sync Database
/// read, the person has to say so, in the app.
async fn sync_for<S: RowSource>(
    root: &Path,
    env: &Environment,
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
    if let Err(refused) = test_only(env) {
        return refused;
    }
    // Left out means every account; a list that names none does not.
    if asked.accounts.as_ref().is_some_and(|list| list.iter().all(|k| k.trim().is_empty())) {
        return (400, "`accounts` names no account - leave `accounts` out to sync every account".to_string());
    }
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
    if let Some(change) = fill_db_change_for(root, store, env) {
        return (
            409,
            format!(
                "this environment now uses {} instead of {}, the database its last Sync Database read. Nothing was changed: the person has to confirm it, so ask them to press Sync Database in Auto Test, Accounts.",
                change.to, change.from
            ),
        );
    }
    match fill_accounts_for(root, env, rows, &keys, FIX_BY_TOOL).await {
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
    match active_env(root) {
        Ok(env) => logins_for(root, &env, rows, body).await,
        Err(refused) => refused,
    }
}

async fn logins_for<S: RowSource>(root: &Path, env: &Environment, rows: Result<&S, String>, body: &str) -> (u16, String) {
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
    if let Err(refused) = test_only(env).and_then(|_| logins_column(root, env)) {
        return refused;
    }
    match list_logins_for(root, env, rows, &asked.search, FIX_BY_TOOL).await {
        Ok(list) => (200, serde_json::json!(list).to_string()),
        Err(why) => (409, why),
    }
}

/// `POST /accounts-db-add` with the place the passwords are read given. The
/// answer names each account added, by key and username.
pub async fn accounts_db_add_in<S: RowSource>(root: &Path, rows: Result<&S, String>, body: &str) -> (u16, String) {
    match active_env(root) {
        Ok(env) => add_for(root, &env, rows, body).await,
        Err(refused) => refused,
    }
}

async fn add_for<S: RowSource>(root: &Path, env: &Environment, rows: Result<&S, String>, body: &str) -> (u16, String) {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Asked {
        logins: Vec<String>,
    }
    let asked: Asked = match read_body(body, "add_database_logins", ADD_SHAPE) {
        Ok(a) => a,
        Err(refused) => return refused,
    };
    if asked.logins.iter().all(|l| l.trim().is_empty()) {
        return (400, format!("\"logins\" names no login. Expected {ADD_SHAPE}."));
    }
    if asked.logins.len() > LIST_LIMIT as usize {
        return (400, TOO_MANY_LOGINS.to_string());
    }
    if let Err(refused) = test_only(env).and_then(|_| logins_column(root, env)) {
        return refused;
    }
    let (counts, appended) = match add_logins_for(root, env, rows, &asked.logins, FIX_BY_TOOL).await {
        Ok(done) => done,
        Err(why) => return (409, why),
    };
    if !appended.is_empty() {
        crate::autorun::data_changed::notify(root, AutorunDataKind::Accounts);
    }
    let added: Vec<serde_json::Value> =
        appended.into_iter().map(|(key, username)| serde_json::json!({ "key": key, "username": username })).collect();
    let out = serde_json::json!({
        "environment": env.name,
        "added": added,
        "already_saved": counts.already_saved,
        "not_added": counts.not_added,
    });
    (200, out.to_string())
}
