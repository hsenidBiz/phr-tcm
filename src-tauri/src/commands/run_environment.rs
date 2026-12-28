//! Nothing the person clicks acts on an environment they were not looking
//! at. The window sends the id of the environment it set work up in, or read
//! what it is about to change from; an assistant's switch can land before the
//! window has caught up, and the command then refuses before a browser opens
//! or anything is written. The assistant's own routes read the environment
//! themselves and do not ask.

use crate::environments::Environment;
use std::path::Path;
use tokio::sync::RwLockReadGuard;

pub const ENVIRONMENT_CHANGED: &str =
    "The environment changed, so nothing was started. Check the environment and start again.";

pub const ENVIRONMENT_CHANGED_NOTHING: &str = "The environment changed, so nothing was changed. Look at it again first.";

/// `Ok` while `set_up_in` is still the active environment. The caller holds
/// what a switch waits for or is refused by (a browser slot's lock, the run,
/// recorder or template claim), or the answer can be stale at once.
pub fn refuse_if_moved(root: &Path, set_up_in: &str) -> Result<(), String> {
    if crate::environments::active_id(root)? == set_up_in {
        return Ok(());
    }
    crate::applog::info("Environments: a run set up in another environment was not started");
    Err(ENVIRONMENT_CHANGED.to_string())
}

/// `refuse_if_moved` for a caller whose claim a switch looks at once, under
/// the opening lock: a switch that looked before the claim is waited out
/// here, and one that looks later is refused by it.
pub async fn refuse_if_moved_since(root: &Path, set_up_in: &str) -> Result<(), String> {
    let _no_switch = super::autorun_slots::opening().read().await;
    refuse_if_moved(root, set_up_in)
}

// ---- A click that changes or removes what one environment holds ----------

/// Held over a click's change: no switch lands until it is dropped. Never
/// the switch lock, which the stores' writes take themselves.
pub fn hold_for_change() -> Result<RwLockReadGuard<'static, ()>, String> {
    super::autorun_slots::opening()
        .try_read()
        .map_err(|_| super::autorun_slots::OPEN_WHILE_SWITCHING.to_string())
}

/// The active environment, when it is still the one `shown_in` names. An
/// empty id is a window that has not read the list of environments yet: it
/// shows nothing from another one.
pub fn environment_shown(root: &Path, shown_in: &str) -> Result<Environment, String> {
    let env = crate::environments::active(root)?;
    if shown_in.is_empty() || env.id == shown_in {
        return Ok(env);
    }
    crate::applog::info("Environments: a change to what another environment showed was not made");
    Err(ENVIRONMENT_CHANGED_NOTHING.to_string())
}

/// `environment_shown` for a caller with no use for the environment.
pub fn refuse_change_if_moved(root: &Path, shown_in: &str) -> Result<(), String> {
    environment_shown(root, shown_in).map(drop)
}

/// Makes `change`, the person's click on what `shown_in` showed, with no
/// switch able to land until it is done; refused once another environment
/// is active.
pub fn change_shown<T>(root: &Path, shown_in: &str, change: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let _no_switch = hold_for_change()?;
    refuse_change_if_moved(root, shown_in)?;
    change()
}
