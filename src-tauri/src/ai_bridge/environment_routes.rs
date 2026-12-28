//! The environments for an assistant: list them, and switch to one marked
//! Test environment. Nothing here creates, edits or removes one, and nothing
//! changes the person's "Let the assistant switch environments" toggle.
//!
//! The switch is the person's own (`commands::environments::switch_app`), lent
//! to the bridge by the app (`EnvSwitchHost`, as `ReplayHost` is). Both routes
//! read the active environment from disk, so a context from before a switch
//! does not refuse them. They hold no lock and use no browser.

use super::*;
use crate::autorun::agents::{self, Caller};
use crate::commands::environments::{SWITCH_BROWSER_SIGNED_IN, SWITCH_SUPERVISED_OPEN};
use crate::environments::{EnvFile, Environment};
use std::path::Path;
use std::time::Duration;

/// Who asked for a switch, and what the app was when they did: enough for the
/// switch to be refused if, by the time it can happen, it should not.
#[derive(Debug, Clone)]
pub struct SwitchAsked {
    /// The assistant's label, for the window.
    pub by: String,
    pub caller: Caller,
    /// The request's own `SwitchGate::moves`.
    pub moves: u64,
}

/// What the app does for a switch.
pub trait EnvSwitchHost: Send + Sync {
    /// Switch to `id` for an assistant, by the person's own path.
    fn switch(&self, id: String, asked: SwitchAsked) -> HostFuture<'_, Result<(), String>>;
    /// Whether the window has sent `id`'s settings and writes are released.
    fn settled(&self, id: &str) -> bool;
    /// Whether the person has unsaved work a switch would close.
    fn unsaved_work(&self) -> bool;
}

static ENV_SWITCH_HOST: std::sync::OnceLock<Box<dyn EnvSwitchHost>> = std::sync::OnceLock::new();

/// Called once by the app when the bridge starts. Later calls are ignored.
pub fn set_env_switch_host(host: Box<dyn EnvSwitchHost>) {
    let _ = ENV_SWITCH_HOST.set(host);
}

/// Said when a switch is asked for and the app has lent the bridge no host.
const NO_SWITCH_HOST: &str = "the app could not switch environments this session - restart the app";

/// How long the answer waits for the window to send the new settings.
const SWITCH_WAIT: Duration = Duration::from_secs(8);
const SETTLE_POLL: Duration = Duration::from_millis(100);

/// Said when the person's toggle is off.
pub const SWITCHING_TURNED_OFF: &str = "the person turned off switching environments for assistants (\"Let the assistant switch environments\" on the AI Bridge tab) - ask them to switch, or to turn it on";

/// Said when the environment moved between the call and its turn to switch.
pub const SWITCHED_MEANWHILE: &str = "the environment was switched while this call waited - nothing was changed; call list_environments, and switch again only if the job still needs it";

/// Said while the person has something typed that a switch would close.
pub const UNSAVED_WORK: &str = "The person has unsaved work open in Test Case Manager, so the environment was not switched. Ask them to save or close it first.";

/// How the caller gets past a refusal about an open browser.
const CLOSE_YOUR_BROWSER: &str =
    "If the browser is yours, close it with end_autorun_discovery and call this again; only the person closes theirs.";

/// What `switch_environment` reads.
const SWITCH_SHAPE: &str = "{ \"name\": \"<an environment's name, as list_environments gives it>\" }";

fn not_test(env: &Environment) -> String {
    format!(
        "\"{}\" is not marked as a test environment (Test environment in Edit environments), so only the person can switch to it",
        env.name
    )
}

fn read_file(root: &Path) -> Result<EnvFile, (u16, String)> {
    crate::environments::load_or_init(root, None).map_err(|e| (500, e))
}

/// Whether an assistant may switch to `id` now: the toggle (`allowed`) is on
/// and the environment is marked as a test one. The app asks again under the
/// switch's own locks.
pub fn assistant_may_switch(root: &Path, id: &str, allowed: bool) -> Result<(), String> {
    if !allowed {
        return Err(SWITCHING_TURNED_OFF.to_string());
    }
    let file = crate::environments::load_or_init(root, None)?;
    match file.environments.iter().find(|e| e.id == id) {
        Some(env) if env.test_environment => Ok(()),
        Some(env) => Err(not_test(env)),
        None => Err("that environment is not there any more".to_string()),
    }
}

fn other_is_working(caller: &Caller) -> Result<(), String> {
    match agents::other_working(caller, crate::autorun::sessions::now_ms()) {
        Some(other) => Err(format!(
            "{other} is working in TCM and a switch would move it too - try again when it has finished, or ask the person to switch"
        )),
        None => Ok(()),
    }
}

fn nothing_unsaved(unsaved: bool) -> Result<(), String> {
    if unsaved {
        Err(UNSAVED_WORK.to_string())
    } else {
        Ok(())
    }
}

/// An assistant's last check, made with every lock of the switch held, right
/// before anything moves: nobody has switched since the call arrived (the
/// person wins), the toggle and the test flag still allow it, no other
/// assistant has started working, and the person has nothing unsaved
/// (`unsaved`, read by the caller as this is called). `bridge` is locked only to read its count.
pub fn assistant_switch_check(
    root: &Path,
    id: &str,
    allowed: bool,
    asked: &SwitchAsked,
    bridge: Option<&StdMutex<BridgeContext>>,
    unsaved: bool,
) -> Result<(), String> {
    let moves = bridge.map(|b| b.lock().unwrap_or_else(|e| e.into_inner()).gate.moves);
    if moves.is_some_and(|now| now != asked.moves) {
        return Err(SWITCHED_MEANWHILE.to_string());
    }
    assistant_may_switch(root, id, allowed)?;
    other_is_working(&asked.caller)?;
    nothing_unsaved(unsaved)
}

/// `GET /autorun-environments`: names and flags only - no id, address,
/// database or account.
pub fn environments_answer(root: &Path, allowed: bool) -> (u16, String) {
    let file = match read_file(root) {
        Ok(f) => f,
        Err(refused) => return refused,
    };
    let list: Vec<serde_json::Value> = file
        .environments
        .iter()
        .map(|e| {
            let active = e.id == file.active;
            serde_json::json!({
                "name": e.name,
                "active": active,
                "test_environment": e.test_environment,
                "can_switch": allowed && e.test_environment && !active,
            })
        })
        .collect();
    (200, serde_json::json!({ "switching_allowed": allowed, "environments": list }).to_string())
}

/// `POST /autorun-environment-switch`, with the app's side, the toggle and how
/// long to wait for the window given. `moves` is the request's own
/// `SwitchGate::moves`.
pub async fn environment_switch_with(
    host: &dyn EnvSwitchHost,
    caller: &Caller,
    root: &Path,
    allowed: bool,
    moves: u64,
    wait: Duration,
    body: &str,
) -> (u16, String) {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Asked {
        name: String,
    }
    let asked: Asked = match serde_json::from_str(body) {
        Ok(a) => a,
        Err(_) => return (400, format!("that is not what switch_environment reads. Expected {SWITCH_SHAPE}.")),
    };
    let file = match read_file(root) {
        Ok(f) => f,
        Err(refused) => return refused,
    };
    let wanted = asked.name.trim().to_lowercase();
    let Some(env) = file.environments.iter().find(|e| e.name.trim().to_lowercase() == wanted) else {
        let names: Vec<&str> = file.environments.iter().map(|e| e.name.as_str()).collect();
        return (404, format!("no environment is named \"{}\" - the environments are: {}", asked.name.trim(), names.join(", ")));
    };
    let name = env.name.clone();
    if env.id == file.active {
        return (200, serde_json::json!({ "environment": name, "switched": false, "message": format!("{name} is already the active environment") }).to_string());
    }
    if let Err(why) = assistant_may_switch(root, &env.id, allowed) {
        return (409, why);
    }
    if let Err(why) = other_is_working(caller).and_then(|()| nothing_unsaved(host.unsaved_work())) {
        return (409, why);
    }
    let id = env.id.clone();
    let asked = SwitchAsked { by: crate::assistant_activity::caller_label(caller), caller: caller.clone(), moves };
    if let Err(why) = host.switch(id.clone(), asked).await {
        let way_out = why == SWITCH_SUPERVISED_OPEN || why == SWITCH_BROWSER_SIGNED_IN;
        return (409, if way_out { format!("{why}. {CLOSE_YOUR_BROWSER}") } else { why });
    }
    agents::note_landed(caller, crate::autorun::sessions::now_ms());
    let started = std::time::Instant::now();
    let caught_up = loop {
        // Another switch may land while this waits: never answer with an
        // environment the app has left.
        match crate::environments::active(root) {
            Ok(now) if now.id != id => {
                let message = format!(
                    "TCM switched to {name}, but the environment has since been switched to {} - nothing more was done; call list_environments",
                    now.name
                );
                // `switched`: this call's own switch did land (the timeline reads it).
                return (409, serde_json::json!({ "environment": now.name, "switched": true, "message": message }).to_string());
            }
            Ok(_) => {}
            // The switch landed all the same, and the timeline must say so.
            Err(e) => return (500, serde_json::json!({ "switched": true, "message": e }).to_string()),
        }
        if host.settled(&id) {
            break true;
        }
        if started.elapsed() >= wait {
            break false;
        }
        tokio::time::sleep(SETTLE_POLL.min(wait)).await;
    };
    let message = if caught_up {
        format!("TCM is now on {name}")
    } else {
        format!("TCM switched to {name}; some tools may be off until TCM's window has caught up")
    };
    (200, serde_json::json!({ "environment": name, "switched": true, "message": message }).to_string())
}

pub(crate) fn environments_list() -> (u16, String) {
    match autorun_root() {
        Ok(root) => environments_answer(&root, crate::app_settings::current().assistant_env_switch),
        Err(refused) => refused,
    }
}

pub(crate) async fn environment_switch(ctx: &BridgeContext, caller: &Caller, body: &str) -> (u16, String) {
    let root = match autorun_root() {
        Ok(r) => r,
        Err(refused) => return refused,
    };
    let Some(host) = ENV_SWITCH_HOST.get() else { return (503, NO_SWITCH_HOST.to_string()) };
    let allowed = crate::app_settings::current().assistant_env_switch;
    environment_switch_with(&**host, caller, &root, allowed, ctx.gate.moves, SWITCH_WAIT, body).await
}
