//! The HTTP calls to the app's localhost bridge: building the request, the handshake file, and the typed failure.

use super::*;

pub(super) fn bridge_call(method: &str, path: &str, body: &str) -> Result<(u16, String), String> {
    let reply = bridge_request(method, path, body);
    if method == "GET" && path == "/tools" {
        return tools_reply_or_saved_simple(reply, crate::modules::saved_on_this_machine(), crate::simple_view::saved_on_this_machine());
    }
    reply
}

fn bridge_request(method: &str, path: &str, body: &str) -> Result<(u16, String), String> {
    let hs: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(crate::ai_bridge::handshake_path())
            .map_err(|_| "handshake file missing - is the app running?".to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let port = hs["port"].as_u64().ok_or("bad handshake file")? as u16;
    let token = hs["token"].as_str().ok_or("bad handshake file")?;
    send_to_bridge(port, token, method, path, body)
}

/// One request to the app's bridge on `port`: the transport under
/// `bridge_request`, public so a test can drive a listener of its own
/// (the handshake file belongs to a live app). A request made during a
/// tool call carries the tool's name in `TOOL_HEADER`.
pub fn send_to_bridge(port: u16, token: &str, method: &str, path: &str, body: &str) -> Result<(u16, String), String> {
    // 300s, not 30: get_run_results resolves a PBI's suite by
    // scanning every test plan in the project, throttle-paced - ~60s
    // against a large org on a cold cache. At 30s the proxy gave up
    // mid-scan and reported the app as unreachable, which it wasn't.
    send_to_bridge_within(port, token, method, path, body, std::time::Duration::from_secs(300))
}

/// `send_to_bridge` that gives up after `timeout`, for connecting and for
/// the whole exchange.
pub fn send_to_bridge_within(
    port: u16,
    token: &str,
    method: &str,
    path: &str,
    body: &str,
    timeout: std::time::Duration,
) -> Result<(u16, String), String> {
    send_to_bridge_typed(port, token, method, path, body, timeout).map_err(|e| e.0)
}

/// A send that failed: the message, and whether the request may have reached the app (false: it was
/// certainly not sent - nothing was built, or no connection was made).
pub struct SendFailure(pub String, pub bool);

/// `send_to_bridge_within`, saying for a failure whether the request may have reached the app.
pub fn send_to_bridge_typed(
    port: u16,
    token: &str,
    method: &str,
    path: &str,
    body: &str,
    timeout: std::time::Duration,
) -> Result<(u16, String), SendFailure> {
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(timeout.min(std::time::Duration::from_secs(10)))
        .build()
        .map_err(|e| SendFailure(e.to_string(), false))?;
    let url = format!("http://127.0.0.1:{port}{path}");
    let mut req = match method {
        "POST" => client.post(&url).body(body.to_string()),
        _ => client.get(&url),
    };
    if let Some(tool) = calling_tool() {
        req = req.header(TOOL_HEADER, tool);
    }
    // Who is calling: this proxy's id and process, its client, and the
    // subagent this call is for.
    let own = || (Some(proxy_agent_id().to_string()), Some(std::process::id().to_string()), client_name());
    let (agent_id, pid, client, folder) = match RELAYED.with(|r| r.borrow().clone()) {
        Relayed::Own => {
            let (id, pid, client) = own();
            (id, pid, client, start_folder())
        }
        Relayed::As(id) => (Some(id.agent_id), id.pid, id.client, id.folder),
        Relayed::Nobody => (None, None, None, None),
        Relayed::Folder(folder) => (None, None, None, folder),
    };
    // The folder travels percent-encoded; one too long to send is left out. Never logged.
    if let Some(folder) = folder.as_deref().and_then(encode_folder) {
        req = req.header(AGENT_FOLDER_HEADER, folder);
    }
    if let Some(agent_id) = agent_id {
        req = req.header(AGENT_HEADER, agent_id);
    }
    if let Some(pid) = pid {
        req = req.header(AGENT_PID_HEADER, pid);
    }
    if let Some(client) = client {
        req = req.header(AGENT_CLIENT_HEADER, client);
    }
    if let Some(agent) = calling_agent() {
        req = req.header(AGENT_NAME_HEADER, agent);
    }
    let resp = req
        .header("x-bridge-token", token)
        .header(PROXY_VERSION_HEADER, PROXY_VERSION)
        .timeout(timeout)
        .send()
        .map_err(|e| SendFailure(e.to_string(), !e.is_connect()))?;
    let status = resp.status().as_u16();
    let text = resp.text().map_err(|e| SendFailure(e.to_string(), true))?;
    Ok((status, text))
}
