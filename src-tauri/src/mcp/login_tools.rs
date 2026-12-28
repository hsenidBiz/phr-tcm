//! The database login tools' catalogue entries, built apart from the main list:
//! that literal is already as large as the macro recursion limit allows.

use super::catalogue::schema;

pub(super) fn login_tool_entries() -> Vec<serde_json::Value> {
    serde_json::json!([
        {
            "name": "sync_account_passwords",
            "description": "Read the saved accounts' passwords again from the active environment's account lookup table, and save the ones that changed, as the person's Sync Database button does. Test environments only; no password is ever shown to you - TCM reads and saves it. `accounts` names account keys (get_accounts lists them); left out, every saved account is synced. The answer is counts only - updated, unchanged, no_row, hash_only and other_database (updated passwords that had been read from another database) - with the `environment` name they are of. If the environment's database has changed since the last sync, nothing is done: ask the person to press Sync Database in Accounts. Use it when a sign-in fails because a password is out of date.",
            "inputSchema": schema(serde_json::json!({
                "accounts": { "type": "array", "items": { "type": "string" }, "minItems": 1, "description": "Optional: the keys of the accounts to sync. Left out, every saved account." },
            }), &[]),
        },
        {
            "name": "search_database_logins",
            "description": "Search the logins in the active environment's account lookup table, as the person's \"Add accounts from the database\" picker does. Test environments only; no password is ever shown - TCM reads and saves it. The results are usernames, each marked `saved` when an account with that username already exists; `cut_short` means there are more than were listed, so search for something narrower. To choose between them by role or status, use db_query on the role and status columns (never a password column), then call add_database_logins. An empty search lists the first logins.",
            "inputSchema": schema(serde_json::json!({
                "search": { "type": "string", "description": "Part of a login name, or empty for the first ones." },
            }), &["search"]),
        },
        {
            "name": "add_database_logins",
            "description": "Add logins from the active environment's account lookup table as Auto Test accounts. Test environments only; no password is ever shown to you - TCM reads each one itself and saves it. It saves at once, with no approval, so add only what the job needs; for logins the person should choose, use propose_accounts instead. The answer names each account added (key and username), how many were already saved, and why any was not added (no row, only a hash, no password, or the database login's own password).",
            "inputSchema": schema(serde_json::json!({
                "logins": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 200, "description": "The login names to add, as search_database_logins lists them." },
            }), &["logins"]),
        },
    ])
    .as_array()
    .cloned()
    .unwrap_or_default()
}
