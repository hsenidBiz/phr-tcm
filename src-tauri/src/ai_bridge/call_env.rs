//! The environment a bridge call works on, and the database it reads: one
//! read of the active environment, so the database, the lookup and the
//! accounts are all the same environment's.

use super::*;
use crate::environments::Environment;
use std::path::Path;

/// Said when the environment the call arrived for is no longer the active one.
pub const ENVIRONMENT_MOVED: &str =
    "the environment changed while this call waited - nothing was done; call it again";

/// The active environment, and `ctx` with that environment's own database in
/// it, for `stage_db`: the context's `db_id` is only what the window last
/// sent, and may be another environment's. A context that names an
/// environment is refused when that is not the active one.
pub fn call_environment(ctx: &BridgeContext, root: &Path) -> Result<(Environment, BridgeContext), (u16, String)> {
    let env = crate::environments::active(root).map_err(|e| (500, e))?;
    if ctx.gate.env_id.as_deref().is_some_and(|asked| asked != env.id) {
        return Err((409, ENVIRONMENT_MOVED.to_string()));
    }
    let mut db = ctx.clone();
    db.db_id = Some(env.db_id.clone());
    Ok((env, db))
}
