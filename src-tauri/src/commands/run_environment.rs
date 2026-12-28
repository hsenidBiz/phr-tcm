//! A run never starts in an environment the person did not choose. The
//! window sends the id of the environment it set the work up in; an
//! assistant's switch can land before the window has caught up, and the
//! command then refuses before a browser opens or anything is written. The
//! assistant's own routes read the environment themselves and do not ask.

use std::path::Path;

pub const ENVIRONMENT_CHANGED: &str =
    "The environment changed after this run was set up, so nothing was started. Set the run up again.";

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
