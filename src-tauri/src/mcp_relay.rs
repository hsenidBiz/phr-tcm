//! The running app answering MCP messages a `v2.exe --mcp` connector relays to it (`POST /mcp`), and
//! naming the version of the tool list it would answer (`GET /mcp/list-version`). The answering is
//! the `mcp/` module's own code, run in this process: one `SessionBook` per session the connector names, and
//! the connector's identity in force for the bridge calls the answer makes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};

use crate::autorun::agents::AgentKey;
use crate::autorun::recent_calls;
use crate::mcp::{self, BridgeCall, RelayedIdentity};
use crate::mcp_session::{SessionBook, IDLE_RESET_MS};

pub const RELAY_PATH: &str = "/mcp";
pub const LIST_VERSION_PATH: &str = "/mcp/list-version";

/// What a relay request without the connector's id is answered with.
pub const NEEDS_ID: &str = "a relayed message needs the connector's id";

/// What `GET /mcp/list-version` answers (503) when the tool list could not be read.
pub const NO_TOOL_LIST: &str = "the tool list could not be read just now";

/// What `answer` fails with AFTER the message ran: `route` answers it 500, so it is never taken for one of
/// the 400s that refuse a request before anything runs.
pub const ANSWER_NOT_JSON: &str = "the answer was not JSON";

/// Most sessions kept at once; past that the least recently used goes.
const MAX_SESSIONS: usize = 64;

struct Entry {
    book: Arc<SessionBook>,
    last_used_ms: u64,
}

/// Per-process state of the relay (what each connector session was told), not a cache.
static SESSIONS: Mutex<Option<HashMap<String, Entry>>> = Mutex::new(None);

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// The book of `session`, made on first use. Entries idle for `IDLE_RESET_MS` are dropped first; a new
/// session past `MAX_SESSIONS` takes the place of the least recently used one.
fn book_for(session: &str, now_ms: u64) -> Arc<SessionBook> {
    let mut guard = SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    map.retain(|_, e| now_ms.saturating_sub(e.last_used_ms) < IDLE_RESET_MS);
    if !map.contains_key(session) && map.len() >= MAX_SESSIONS {
        if let Some(oldest) = map.iter().min_by_key(|(_, e)| e.last_used_ms).map(|(k, _)| k.clone()) {
            map.remove(&oldest);
        }
    }
    let entry = map.entry(session.to_string()).or_insert_with(|| Entry { book: Arc::new(SessionBook::new()), last_used_ms: now_ms });
    entry.last_used_ms = now_ms;
    entry.book.clone()
}

fn valid_session(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// A name for the log: lowercase letters, digits, `_` and `/` up to 64, or None. Message text is the
/// assistant's own, so anything else is not named.
pub(crate) fn loggable(name: &str) -> Option<&str> {
    let shaped = !name.is_empty()
        && name.len() <= 64
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'/');
    shaped.then_some(name)
}

/// Answers one relayed message. `body` is `{"session": ..., "message": <json-rpc object>}`; the answer is
/// `{"reply": <the json-rpc reply, or null for a notification>}`. Runs on the calling thread, with `id`
/// in force for every bridge call `call` makes from here.
pub fn answer(body: &str, id: RelayedIdentity, call: BridgeCall) -> Result<String, String> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(|_| "the relay body is not JSON".to_string())?;
    let session = v["session"]
        .as_str()
        .filter(|s| valid_session(s))
        .ok_or("the relay needs a session of 1 to 64 letters, digits and hyphens")?;
    let message = v.get("message").filter(|m| m.is_object()).ok_or("the relay needs a message")?;
    let method = message["method"].as_str().and_then(loggable).unwrap_or("?");
    let tool = (method == "tools/call").then(|| message["params"]["name"].as_str().and_then(loggable)).flatten().unwrap_or("-");
    crate::applog::info(format!("mcp relay: {method} {tool}"));

    let now = now_ms();
    let book = book_for(session, now);
    // As `serve_lines` ticks the session of the agent the message names.
    if let Ok((_, agent)) = mcp::take_agent_arg(&message["params"]["arguments"]) {
        book.tick(agent.as_deref(), now);
    }
    // The card's record begins on the `/tools` answer the message reads before it runs a tool: the
    // same answer that decides what is offered, so a held-back tool's name is never taken in.
    let waiting = std::cell::Cell::new(to_record(message, &id.agent_id));
    let going = std::cell::RefCell::new(None);
    let watched = |m: &str, p: &str, b: &str| {
        let answer = call(m, p, b);
        if p == "/tools" {
            if let Some((key, tool)) = waiting.take() {
                let off = mcp::tool_policy_from(answer.clone()).0;
                if !off.iter().any(|name| name == tool) {
                    *going.borrow_mut() = recent_calls::begin(&key, tool, now);
                }
            }
        }
        answer
    };
    let text = message.to_string();
    let reply = mcp::with_relayed_identity(id, || mcp::handle_message_shared(&text, mcp::PROXY_VERSION, &watched, &book));
    let reply = match reply {
        Some(r) => serde_json::from_str::<serde_json::Value>(&r).map_err(|_| ANSWER_NOT_JSON.to_string())?,
        None => serde_json::Value::Null,
    };
    if let Some(going) = going.take() {
        going.finish(worked(&reply), now_ms());
    }
    Ok(serde_json::json!({ "reply": reply }).to_string())
}

/// The key `agents::note_call` files this caller under, and the tool it names, for a call the
/// Assistants card may list. None for any other message, a notification or a refused `agent` argument.
fn to_record<'a>(message: &'a serde_json::Value, agent_id: &str) -> Option<(AgentKey, &'a str)> {
    if message["method"].as_str() != Some("tools/call") || message["id"].is_null() {
        return None;
    }
    let (_, name) = mcp::take_agent_arg(&message["params"]["arguments"]).ok()?;
    Some((AgentKey { id: agent_id.to_string(), name }, message["params"]["name"].as_str()?))
}

/// Whether a `tools/call` reply reports success: no error, and no text answer that says `"ok": false`
/// (an action that did not pass still answers 200).
fn worked(reply: &serde_json::Value) -> bool {
    reply.get("error").is_none()
        && reply["result"]["isError"] != serde_json::Value::Bool(true)
        && !reply["result"]["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).any(says_not_ok)
}

/// Whether `text` is a JSON object whose own `ok` is `false`. Only that boolean is read, in place.
fn says_not_ok(text: &str) -> bool {
    #[derive(serde::Deserialize)]
    struct Answer {
        ok: Option<bool>,
    }
    // An array would fill the struct by position, so only an object is read.
    text.trim_start().starts_with('{') && serde_json::from_str::<Answer>(text).is_ok_and(|a| a.ok == Some(false))
}

/// 16 lowercase hex digits naming the tool list the app would answer now: a hash of the `result` of a
/// `tools/list` answered with no session and no identity at all (the read is the app's own, so it
/// registers no assistant). Err when the app's `/tools` answer could not be read: a failure is no version.
pub fn list_version(call: BridgeCall) -> Result<String, String> {
    list_version_for(call, None)
}

/// `list_version` for the connector that started in `folder`: the `/tools` read names it (and nobody
/// else), so the version is of the list that folder would be offered.
pub fn list_version_for(call: BridgeCall, folder: Option<&str>) -> Result<String, String> {
    let msg = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    let read = std::cell::Cell::new(false);
    let watched = |m: &str, p: &str, b: &str| {
        let answer = call(m, p, b);
        if p == "/tools" {
            read.set(matches!(answer, Ok((200, _))));
        }
        answer
    };
    let reply = mcp::with_folder_only(folder.map(str::to_string), || mcp::handle_message(msg, mcp::PROXY_VERSION, &watched)).unwrap_or_default();
    if !read.get() {
        return Err(NO_TOOL_LIST.to_string());
    }
    let result = serde_json::from_str::<serde_json::Value>(&reply).map(|v| v["result"].to_string()).unwrap_or_default();
    Ok(Sha256::digest(result.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect())
}

/// The two relay routes, for a request the listener has already token-checked: None for any other
/// path. Blocking, so the listener runs it on a blocking thread. `port` and `token` are the app's own
/// bridge, which the answer's bridge calls loop back to (the routes read the caller from the request's
/// headers, which `send_to_bridge_within` fills from the relayed identity).
pub fn route(
    port: u16,
    token: &str,
    method: &str,
    path: &str,
    body: &str,
    agent: &crate::autorun::agents::AgentHeaders,
    folder: Option<&str>,
) -> Option<(u16, String)> {
    let call = |m: &str, p: &str, b: &str| mcp::send_to_bridge(port, token, m, p, b);
    match (method, path) {
        ("POST", RELAY_PATH) => {
            let Some(agent_id) = agent.id.clone().filter(|i| crate::autorun::agents::valid_id(i)) else {
                return Some((400, serde_json::json!({ "error": NEEDS_ID }).to_string()));
            };
            let id = RelayedIdentity { agent_id, pid: agent.pid.map(|p| p.to_string()), client: agent.client.clone(), folder: folder.map(str::to_string) };
            Some(match answer(body, id, &call) {
                Ok(reply) => (200, reply),
                Err(why) => (if why == ANSWER_NOT_JSON { 500 } else { 400 }, serde_json::json!({ "error": why }).to_string()),
            })
        }
        ("GET", LIST_VERSION_PATH) => Some(match list_version_for(&call, folder) {
            Ok(version) => (200, serde_json::json!({ "version": version }).to_string()),
            Err(why) => (503, serde_json::json!({ "error": why }).to_string()),
        }),
        _ => None,
    }
}
