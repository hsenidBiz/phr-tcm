//! The test accounts and their saved keys, signing in, and forgetting a saved session.

use super::*;

/// The tester's accounts, passwords included: the Accounts dialog edits
/// them in place. This is the one IPC call that carries a password, by the
/// owner's decision (see `autorun::accounts`). It is never logged.
#[tauri::command(async)]
#[specta::specta]
pub fn auto_run_list_accounts(
    app: tauri::AppHandle,
) -> Result<Vec<crate::autorun::accounts::Account>, String> {
    crate::autorun::accounts::load_accounts(&root(&app)?)
}

/// What the active environment's accounts file looks like now: asked BEFORE
/// the list is read, and sent back with the save, so a save of a list that
/// something else changed in between (a reset by a sign-in check, a run) is
/// refused rather than written over it. It carries no password.
#[tauri::command(async)]
#[specta::specta]
pub fn auto_run_accounts_version(app: tauri::AppHandle) -> Result<String, String> {
    let root = root(&app)?;
    let env_id = crate::environments::active_id(&root)?;
    Ok(crate::autorun::accounts::accounts_version(&root, &env_id))
}

/// The key made for one row that was saved with a blank key: its position in
/// the saved rows and the key. No password.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct MadeKey {
    pub index: u32,
    pub key: String,
}

/// What saving the accounts answers: the keys whose saved session was dropped,
/// and the keys made for blank-key rows. It carries no password: the screen
/// reads the list again through `auto_run_list_accounts`.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct SavedAccounts {
    pub dropped: Vec<String>,
    pub made: Vec<MadeKey>,
}

/// Replace the accounts list. A row with a blank key and a username gets a key
/// made from the username. Answers the keys whose saved session was dropped,
/// so the screen can say so, and the keys made. With `loaded_version`
/// (from `auto_run_accounts_version`) a list that changed since is refused.
#[tauri::command]
#[specta::specta]
pub fn auto_run_save_accounts(
    app: tauri::AppHandle,
    accounts: Vec<crate::autorun::accounts::Account>,
    loaded_version: Option<String>,
    environment: String,
) -> Result<SavedAccounts, String> {
    let root = root(&app)?;
    save_accounts_shown(&root, &environment, accounts, loaded_version.as_deref())
}

/// `auto_run_save_accounts` for the list the person opened in `environment`.
/// The version alone cannot say: two environments with no accounts file have
/// the same one.
pub fn save_accounts_shown(
    root: &std::path::Path,
    environment: &str,
    accounts: Vec<crate::autorun::accounts::Account>,
    loaded_version: Option<&str>,
) -> Result<SavedAccounts, String> {
    let _no_switch = crate::commands::run_environment::hold_for_change()?;
    let env = crate::commands::run_environment::environment_shown(root, environment)?;
    save_accounts_in(root, &env.id, accounts, loaded_version)
}

/// `auto_run_save_accounts` for one environment of one root.
pub fn save_accounts_in(
    root: &std::path::Path,
    env_id: &str,
    accounts: Vec<crate::autorun::accounts::Account>,
    loaded_version: Option<&str>,
) -> Result<SavedAccounts, String> {
    let asked = accounts;
    let accounts = crate::autorun::accounts::fill_blank_keys(&asked);
    let made: Vec<MadeKey> = asked
        .iter()
        .zip(&accounts)
        .enumerate()
        .filter(|(_, (before, after))| before.key.trim().is_empty() && before.key != after.key)
        .map(|(i, (_, after))| MadeKey { index: i as u32, key: after.key.clone() })
        .collect();
    // Where a password came from is the app's to say, not the screen's.
    let before = crate::autorun::accounts::load_accounts_for(root, env_id).unwrap_or_default();
    let accounts = crate::autorun::accounts::with_known_sources(&before, &accounts);
    let dropped = crate::autorun::accounts::save_accounts_checked(root, env_id, &accounts, loaded_version)?;
    crate::applog::info(format!("Auto-run accounts saved ({} account(s))", accounts.len()));
    Ok(SavedAccounts { dropped, made })
}

/// Sign the named account in, in the open browser. Used before a case's
/// first step, and by the `sign_in` action in the middle of one. An account
/// anything else holds (`autorun::lease`) is refused at once, with the
/// sentence that says who has it, and the browser is left as it was.
/// `case_id` is the case the person signs in for: the browser is guarded for
/// it before its first page, and a discovery's browser is refused first, as
/// this guard may lift another.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_sign_in(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    account_key: String,
    case_id: i32,
    environment: String,
) -> Result<crate::autorun::signin::SignInOutcome, String> {
    let root = root(&app)?;
    // Refused before the browser is waited for: no account, no recipe.
    crate::autorun::signin::prepare(&root, &organization, &project, &account_key)?;
    let mut slot = SESSION.lock().await;
    crate::commands::run_environment::refuse_if_moved(&root, &environment)?;
    // One that has gone is let go rather than refused for.
    if slot.as_ref().is_some_and(|s| s.discovery.is_some()) {
        let_go_if_gone(&mut slot).await;
    }
    crate::ai_bridge::refuse_while_discovering(&mut slot)?;
    let session = slot.as_mut().ok_or_else(describe_session_error)?;
    // The person signing in here makes the browser theirs.
    session.make_persons().await?;
    session.used_otherwise();
    note_session_use();
    guard_supervised(session, &root, &organization, &project, case_id, true).await?;
    let (out, closed) = crate::autorun::closed_errors::collecting(crate::autorun::signin::sign_in_leased(
        &mut session.cdp,
        &root,
        &organization,
        &project,
        &account_key,
        &mut session.lease,
        &mut session.account,
        &crate::browser::timing::Timing::supervised(),
    ))
    .await;
    out.map(|mut out| {
        out.closed_errors = closed;
        out
    })
}

/// Throw a saved session away, so the next sign-in goes through the form.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_forget_session(app: tauri::AppHandle, account_key: String, environment: String) -> Result<(), String> {
    let root = root(&app)?;
    // Held over the delete: it takes a moment, and no switch lands in it.
    let Ok(_no_switch) = crate::commands::autorun_slots::opening().try_read() else {
        return Err(crate::commands::autorun_slots::OPEN_WHILE_SWITCHING.to_string());
    };
    crate::commands::run_environment::refuse_if_moved(&root, &environment)?;
    crate::autorun::sessions::forget_session(&root, &account_key);
    Ok(())
}
