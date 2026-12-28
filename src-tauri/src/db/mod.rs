//! The database side of the assistant's tools: what a statement is allowed
//! to do, the one process that runs it, a ranked lookup over the database's
//! own catalogue, and where each database's login is kept.
//!
//! Nothing here is a Tauri command or a route - these are plain functions
//! the MCP bridge calls. The shape is deliberate: `guard::allowed` is the
//! only way a statement becomes runnable, and `sqlcmd::run_sql` asks it
//! again itself, so there is no path to the process that skips the gate.
//! `sqlcmd::run_batch` does the same for every statement of a batch before
//! `batch::compose` wraps them in their transaction.

pub mod batch;
pub mod catalog;
pub mod credentials;
pub mod guard;
pub mod password_guard;
pub mod permissions;
pub mod query;
pub mod schema;
pub mod sqlcmd;

pub use credentials::{
    CredentialManager, DbCredentialsForm, DbDatabase, DbSecrets, MemoryStore, SecretStore, WithList, OWN_ID,
};
pub use batch::{BatchStatement, Ended, MAX_BATCH_STATEMENTS};
pub use guard::{
    access_for, access_for_connection, allowed, allowed_with, classify, objects_need_module, lexically_closed, Access, Verdict,
    MAX_OBJECT_SQL_CHARS, MAX_SQL_CHARS, OBJECTS_NEED_MODULE, READ_ONLY_SENTENCE,
};
pub use schema::{
    describe_sql, detail_sql, lookup_sql, parse_ranked, render_describe, render_lookup, Picked,
};
pub use sqlcmd::{
    cap_cell,
    find_sqlcmd, parse_connection, run_batch, run_sql, sqlcmd_args, sqlcmd_env, sqlcmd_file_args, sqlcmd_path,
    BatchRun, Connection, Output, RealRunner, Runner, CELL_CAP, CHAR_CAP, CUT_AT, LOGIN_TIMEOUT_SECS, NOT_INSTALLED, PASSWORD_ENV,
    ROW_CAP, SQLCMD_OVERRIDE, TIMEOUT_SECS,
};
