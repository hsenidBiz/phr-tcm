//! The proxy's identity: the version and agent headers it names itself and its caller in, the relayed
//! identity, the client and subagent names, the bye message and the version warning.

use super::*;

/// This proxy's own version - the build it was compiled from. The release
/// script refuses to ship unless Cargo.toml and tauri.conf.json agree, so
/// it is the app version this proxy's tool list belongs to.
pub const PROXY_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The header every bridge call carries `PROXY_VERSION` in, so the app can
/// log a proxy that is not its own build.
pub const PROXY_VERSION_HEADER: &str = "x-tcm-proxy-version";

/// The header every bridge request made for a tool call carries the tool's
/// name in, so the app can log one line per call that reaches it
/// (`ai_bridge::tool_call_line`; a call the proxy refuses on its own is not
/// logged). Only the name: never an argument.
pub const TOOL_HEADER: &str = "x-tcm-tool";

/// The headers a proxy names its caller in on every bridge request: an id it
/// made at start, its process id, its client's name, and the calling
/// subagent's `agent` name. The bridge turns them into a `Caller`
/// (`autorun::agents`). The id and the pid are never logged or shown; only
/// the label made from them is. The cleaned client name may be shown later
/// (on the assistants card).
pub const AGENT_HEADER: &str = "x-tcm-agent";
pub const AGENT_PID_HEADER: &str = "x-tcm-agent-pid";
pub const AGENT_CLIENT_HEADER: &str = "x-tcm-agent-client";
pub const AGENT_NAME_HEADER: &str = "x-tcm-agent-name";

/// The header every bridge request carries the connector's starting folder in, percent-encoded so any
/// path is header-safe. The app uses it to know which folder an assistant works in. It is never logged
/// or shown back.
pub const AGENT_FOLDER_HEADER: &str = "x-tcm-agent-folder";

/// The longest encoded folder `encode_folder` will send. A longer one is left out, not cut: a cut path
/// would name a different folder. The listener's read buffer leaves room for it beside a full body.
pub const MAX_FOLDER_HEADER: usize = 1024;

/// `path` as header text: percent-encoded, so only ASCII graphic characters remain. None when the path
/// is blank or the encoded text is longer than `MAX_FOLDER_HEADER`.
pub fn encode_folder(path: &str) -> Option<String> {
    if path.trim().is_empty() {
        return None;
    }
    let encoded = urlencoding::encode(path).into_owned();
    (encoded.len() <= MAX_FOLDER_HEADER).then_some(encoded)
}

/// The path a header value encodes. None for a blank value, one that is not UTF-8 once decoded, or one
/// that holds a NUL.
pub fn decode_folder(value: &str) -> Option<String> {
    let decoded = urlencoding::decode(value.trim()).ok()?.into_owned();
    (!decoded.trim().is_empty() && !decoded.contains('\0')).then_some(decoded)
}

/// The folder this process was started in, which `Relayed::Own` requests name. Per-process state of the
/// proxy, not a cache; a Mutex rather than a OnceLock so a test can set and reset it.
static START_FOLDER: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Keeps the folder this proxy was started in (None clears it).
pub fn set_start_folder(folder: Option<String>) {
    *START_FOLDER.lock().unwrap_or_else(|e| e.into_inner()) = folder;
}

/// The folder this proxy was started in, if known.
pub fn start_folder() -> Option<String> {
    START_FOLDER.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

thread_local! {
    /// The tool `tools_call` is answering on this thread, for `TOOL_HEADER`.
    static CALLING: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Names the tool being called for as long as it lives. A name that is not
/// tool-shaped (lowercase letters, digits and underscores, at most 64) is
/// not named: it would be the assistant's own text, and an invalid header
/// value would fail the request.
pub(super) struct CallingTool;

impl CallingTool {
    pub(super) fn set(name: &str) -> CallingTool {
        let shaped = !name.is_empty()
            && name.len() <= 64
            && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        CALLING.with(|c| *c.borrow_mut() = shaped.then(|| name.to_string()));
        CallingTool
    }
}

impl Drop for CallingTool {
    fn drop(&mut self) {
        CALLING.with(|c| *c.borrow_mut() = None);
    }
}

/// Who a relayed message speaks for: the connector's id, process id, client name and starting folder, as
/// the app read them off the relay request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayedIdentity {
    pub agent_id: String,
    pub pid: Option<String>,
    pub client: Option<String>,
    pub folder: Option<String>,
}

thread_local! {
    /// The identity `with_relayed_identity` has in force on this thread.
    pub(super) static RELAYED: std::cell::RefCell<Relayed> = const { std::cell::RefCell::new(Relayed::Own) };
}

/// Whose agent headers a bridge request on this thread carries.
#[derive(Debug, Clone)]
pub(super) enum Relayed {
    /// This process's own.
    Own,
    /// A connector's, relayed.
    As(RelayedIdentity),
    /// None at all: the default caller, who registers nobody.
    Nobody,
    /// No agent headers, only this folder (or none): a read the app makes for itself on a connector's behalf.
    Folder(Option<String>),
}

/// Puts back what was in force before when it ends, panic included.
struct RelayedGuard(Relayed);

impl Drop for RelayedGuard {
    fn drop(&mut self) {
        RELAYED.with(|r| *r.borrow_mut() = std::mem::replace(&mut self.0, Relayed::Own));
    }
}

/// Runs `f` with `id` named, instead of this process, in `AGENT_HEADER`, `AGENT_PID_HEADER` and
/// `AGENT_CLIENT_HEADER` on every bridge request `send_to_bridge_within` makes on this thread. The
/// app answering a connector's relayed message uses it, so the app's own calls carry the connector's identity.
pub fn with_relayed_identity<T>(id: RelayedIdentity, f: impl FnOnce() -> T) -> T {
    let _guard = RelayedGuard(RELAYED.with(|r| r.replace(Relayed::As(id))));
    f()
}

/// Runs `f` with no agent headers at all on the bridge requests it makes on this thread, so the app
/// registers no assistant for them (a read the app makes for itself).
pub fn with_no_identity<T>(f: impl FnOnce() -> T) -> T {
    let _guard = RelayedGuard(RELAYED.with(|r| r.replace(Relayed::Nobody)));
    f()
}

/// Runs `f` with no agent headers, only `AGENT_FOLDER_HEADER` naming `folder`, on the bridge requests it
/// makes on this thread: a read the app makes for itself that depends on the connector's folder.
pub fn with_folder_only<T>(folder: Option<String>, f: impl FnOnce() -> T) -> T {
    let _guard = RelayedGuard(RELAYED.with(|r| r.replace(Relayed::Folder(folder))));
    f()
}

/// The tool a call on this thread is being answered for, if any.
pub fn calling_tool() -> Option<String> {
    CALLING.with(|c| c.borrow().clone())
}

/// The id this proxy names itself with on every bridge request: made once
/// per process, 32 lower-case hex digits. It is never logged or shown; the
/// app turns it into a label.
pub fn proxy_agent_id() -> &'static str {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(crate::ai_bridge::new_token)
}

/// This proxy's client, as `initialize` named it: kept only as
/// `autorun::agents::clean_client` allows. Per-process state of the proxy,
/// not a cache.
static CLIENT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Keeps the cleaned client name (None when nothing of `raw` is left).
pub fn set_client_name(raw: &str) {
    *CLIENT.lock().unwrap_or_else(|e| e.into_inner()) = crate::autorun::agents::clean_client(raw);
}

/// The client name the proxy sends in `AGENT_CLIENT_HEADER`, if it has one.
pub fn client_name() -> Option<String> {
    CLIENT.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

thread_local! {
    /// The subagent a tool call on this thread is being made for, for
    /// `AGENT_NAME_HEADER`.
    static CALLING_AGENT: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Names the calling subagent for as long as it lives, and puts back what
/// was there before when it ends (a guard inside a guard leaves the outer
/// one in force).
pub(super) struct CallingAgent(Option<String>);

impl CallingAgent {
    pub(super) fn set(name: Option<String>) -> CallingAgent {
        CallingAgent(CALLING_AGENT.with(|c| c.replace(name)))
    }
}

impl Drop for CallingAgent {
    fn drop(&mut self) {
        CALLING_AGENT.with(|c| *c.borrow_mut() = self.0.take());
    }
}

/// The subagent a call on this thread is being made for, if any.
pub fn calling_agent() -> Option<String> {
    CALLING_AGENT.with(|c| c.borrow().clone())
}

/// The argument a tool call names its calling subagent in.
pub const AGENT_ARG: &str = "agent";

/// What a refused `agent` argument is answered with.
pub const AGENT_SHAPE: &str =
    "agent must be 1 to 32 letters, digits, spaces, dots, underscores or hyphens - the name your caller gave you";

/// What the `agent` property of an Auto Test or API template tool says.
pub const AGENT_PROPERTY_DESCRIPTION: &str = "Optional: the name your caller gave you when you are one of several subagents of one session, or one of several chats served by one connection (1 to 32 letters, digits, spaces, dots, underscores or hyphens). Each name gets an Auto Test browser of its own; leave it out when you work alone.";

/// `args` without `agent`, and the name it held. Absent, null or blank gives
/// no name; present but not a string, or a name `agents::clean_name` refuses,
/// is `Err(AGENT_SHAPE)`.
pub fn take_agent_arg(args: &serde_json::Value) -> Result<(serde_json::Value, Option<String>), String> {
    let Some(map) = args.as_object() else {
        return Ok((args.clone(), None));
    };
    let Some(given) = map.get(AGENT_ARG) else {
        return Ok((args.clone(), None));
    };
    let name = match given {
        serde_json::Value::Null => None,
        serde_json::Value::String(s) if s.trim().is_empty() => None,
        serde_json::Value::String(s) => Some(crate::autorun::agents::clean_name(s).ok_or_else(|| AGENT_SHAPE.to_string())?),
        _ => return Err(AGENT_SHAPE.to_string()),
    };
    let mut rest = map.clone();
    rest.remove(AGENT_ARG);
    Ok((serde_json::Value::Object(rest), name))
}

/// Tells the app this proxy's session is over, so its entry can end at once
/// rather than after the sweep. Best effort: an app that is not running, or
/// an answer of any kind, changes nothing. It gives up after two seconds, so
/// a session that is closing is never held by an app that does not answer.
pub fn send_bye() {
    let Ok(text) = std::fs::read_to_string(crate::ai_bridge::handshake_path()) else { return };
    let Ok(hs) = serde_json::from_str::<serde_json::Value>(&text) else { return };
    let (Some(port), Some(token)) = (hs["port"].as_u64().and_then(|p| u16::try_from(p).ok()), hs["token"].as_str()) else {
        return;
    };
    send_bye_to(port, token);
}

/// How long `send_bye` waits, to connect and to be answered.
const BYE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

/// `send_bye` to the bridge on `port`.
pub fn send_bye_to(port: u16, token: &str) {
    let _ = send_to_bridge_within(port, token, "POST", "/agent-bye", "", BYE_TIMEOUT);
}

/// What to say when this proxy and the running app are different builds,
/// or None when they match or the app's version is not known (not running
/// yet is not a mismatch).
///
/// The tool list is compiled into the proxy, not asked of the app, so a
/// stale proxy serves a stale list. That happened for weeks on 2026-09:
/// Claude desktop is a packaged app, Windows kept a private copy of the
/// install folder under its LocalCache from 5 September, and every session
/// started that 1.22.1 proxy against a 1.25.25 app - reporting 1.25.25,
/// because the version then came from the app's handshake file.
pub fn version_warning(proxy: &str, app: &str) -> Option<String> {
    let (proxy, app) = (proxy.trim(), app.trim());
    if proxy.is_empty() || app.is_empty() || app == "unknown" || proxy == app {
        return None;
    }
    Some(format!(
        "The tcm MCP server is version {proxy}, but the running Test Case Manager is {app}. \
         The tools offered here are {proxy}'s: any tool added since is missing. The usual cause is a \
         stale copy of the app that Claude desktop, a packaged app, keeps under \
         %LOCALAPPDATA%\\Packages\\<Claude package>\\LocalCache\\Local\\AzureDevOpsTestCaseManager.V2 - \
         quit Claude, rename or delete that folder, and start a new session. If there is no such \
         folder, the app was updated after this session started: start a new session."
    ))
}
