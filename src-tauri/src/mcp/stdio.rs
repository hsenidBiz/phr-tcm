//! The stdio transport: `run_stdio_proxy`, the line loop, the calls in flight, and the response writer.

use std::io::{BufRead, Write};
use super::*;

/// The running app's version from the handshake file it already writes for
/// port/token - compared against `PROXY_VERSION`, never reported as this
/// proxy's own. "unknown" when the app isn't running yet; the proxy must
/// still answer `initialize`.
fn read_version() -> String {
    std::fs::read_to_string(crate::ai_bridge::handshake_path())
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v["version"].as_str().map(str::to_string))
        .unwrap_or_else(|| "unknown".to_string())
}

/// Entry point for `v2.exe --mcp`: MCP stdio bridge to a RUNNING Test Case
/// Manager. Reads the handshake file for the port + token, proxies each
/// tool call over localhost, and never sees credentials. Register in an AI
/// tool as: `claude mcp add tcm -- "<install dir>\v2.exe" --mcp`
pub fn run_stdio_proxy() {
    // First: every bridge request from here on names the folder this connector was started in.
    set_start_folder(std::env::current_dir().ok().map(|p| p.to_string_lossy().into_owned()));
    let version = read_version();
    // stderr is the MCP client's log: the same sentence the assistant gets
    // in `instructions`, where a person reading the client's logs finds it.
    // Said only when this connector answers for itself: an app that relays gives its own list.
    // The app is asked only when there is a warning to drop.
    if let Some(warning) = version_warning(PROXY_VERSION, &version) {
        if !matches!(read_list(), Some(ListSeen::Version(_))) {
            eprintln!("{warning}");
        }
    }
    let stdin = std::io::stdin();
    serve_lines_watching(
        stdin.lock(),
        std::sync::Arc::new(std::sync::Mutex::new(std::io::stdout())),
        version,
        std::sync::Arc::new(bridge_call),
        std::sync::Arc::new(crate::mcp_session::SessionBook::new()),
        Some(std::sync::Arc::new(relay_to_app)),
        Some(Watch::real()),
    );
    // The client closed the pipe and every call has answered: this session is over.
    send_bye();
}

/// A bridge call that several tool-call threads can share.
pub type SharedCall = std::sync::Arc<dyn Fn(&str, &str, &str) -> Result<(u16, String), String> + Send + Sync>;

/// How many tool calls one proxy answers at once. Each costs two threads and a connection and task in the
/// app (and a `db_query` its own sqlcmd), so a burst from a client waits on stdin instead.
pub const MAX_CALLS_IN_FLIGHT: usize = 8;

/// How many tool calls are being answered, so the end of the input can wait for them.
#[derive(Default)]
struct InFlight {
    count: std::sync::Mutex<usize>,
    idle: std::sync::Condvar,
}

/// One tool call in flight: counted from `enter` until it is dropped, answered or not.
struct InFlightCall(std::sync::Arc<InFlight>);

impl InFlight {
    fn enter(this: &std::sync::Arc<InFlight>) -> InFlightCall {
        *this.count.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        InFlightCall(this.clone())
    }

    /// Blocks until fewer than `MAX_CALLS_IN_FLIGHT` calls are running.
    fn wait_for_room(&self) {
        let mut count = self.count.lock().unwrap_or_else(|e| e.into_inner());
        while *count >= MAX_CALLS_IN_FLIGHT {
            count = self.idle.wait(count).unwrap_or_else(|e| e.into_inner());
        }
    }

    fn wait_idle(&self) {
        let mut count = self.count.lock().unwrap_or_else(|e| e.into_inner());
        while *count > 0 {
            count = self.idle.wait(count).unwrap_or_else(|e| e.into_inner());
        }
    }
}

impl Drop for InFlightCall {
    fn drop(&mut self) {
        *self.0.count.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        self.0.idle.notify_all();
    }
}

/// One response, as one whole line: written and flushed with `output` locked, so two threads' answers never mix.
pub fn write_response_line<W: Write>(output: &std::sync::Mutex<W>, resp: &str) {
    let mut out = output.lock().unwrap_or_else(|e| e.into_inner());
    let _ = writeln!(out, "{resp}");
    let _ = out.flush();
}

/// One line's answer: the app's when `relay` is there and can give it, else the connector's own.
fn answer_line(
    line: &str,
    version: &str,
    call: &SharedCall,
    book: &crate::mcp_session::SessionBook,
    relay: &Option<SharedRelay>,
    session: &str,
) -> Option<String> {
    let local = |m: &str| handle_message_shared(m, version, &**call, book);
    match relay {
        Some(relay) => relay_or_local(line, session, &**relay, &local),
        None => local(line),
    }
}

/// Answers one `tools/call` line and writes the response. A panic in the call is answered as an internal
/// error with the call's own id, so the client is never left waiting on it.
#[allow(clippy::too_many_arguments)]
fn answer_call_line<W: Write>(
    line: &str,
    id: Option<serde_json::Value>,
    version: &str,
    call: &SharedCall,
    book: &crate::mcp_session::SessionBook,
    relay: &Option<SharedRelay>,
    session: &str,
    output: &std::sync::Mutex<W>,
) {
    let answered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| answer_line(line, version, call, book, relay, session)));
    let resp = match answered {
        Ok(resp) => resp,
        Err(_) => id.map(|id| rpc_error(id, -32603, "Internal error")),
    };
    if let Some(resp) = resp {
        write_response_line(output, &resp);
    }
}

/// The proxy's loop over its input. Every `tools/call` line runs on its own thread, with blocking sends (the
/// calling agent is thread-local, so a call must never move between threads); every other line is answered
/// inline, in order. Each response is one line, written whole with `output` locked. Returns at the end of
/// the input once every call has answered. Reading the next line waits while `MAX_CALLS_IN_FLIGHT` calls are
/// running, so a burst of calls is back-pressure on the client's pipe, not a pile of threads.
pub fn serve_lines<R: BufRead, W: Write + Send + 'static>(
    input: R,
    output: std::sync::Arc<std::sync::Mutex<W>>,
    version: String,
    call: SharedCall,
    book: std::sync::Arc<crate::mcp_session::SessionBook>,
) {
    serve_lines_with(input, output, version, call, book, None);
}

/// `serve_lines`, answering through the running app (`relay_or_local`) under a session id of its own that
/// every `initialize` renews. `relay` None answers every line here.
pub fn serve_lines_with<R: BufRead, W: Write + Send + 'static>(
    input: R,
    output: std::sync::Arc<std::sync::Mutex<W>>,
    version: String,
    call: SharedCall,
    book: std::sync::Arc<crate::mcp_session::SessionBook>,
    relay: Option<SharedRelay>,
) {
    serve_lines_watching(input, output, version, call, book, relay, None);
}

/// `serve_lines_with`, and with `watch` set, a thread that tells the client when the app's tool list
/// changed. It starts once the first `initialize` has been answered and stops with the input.
pub fn serve_lines_watching<R: BufRead, W: Write + Send + 'static>(
    input: R,
    output: std::sync::Arc<std::sync::Mutex<W>>,
    version: String,
    call: SharedCall,
    book: std::sync::Arc<crate::mcp_session::SessionBook>,
    relay: Option<SharedRelay>,
    watch: Option<Watch>,
) {
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut listed: Option<std::sync::mpsc::Sender<Option<ListSeen>>> = None;
    let mut session = crate::ai_bridge::new_token();
    let version = std::sync::Arc::new(version);
    let in_flight = std::sync::Arc::new(InFlight::default());
    let mut lines = input.lines();
    loop {
        in_flight.wait_for_room();
        let Some(Ok(line)) = lines.next() else { break };
        if line.trim().is_empty() {
            continue;
        }
        let parsed = serde_json::from_str::<serde_json::Value>(&line).ok();
        // The session that hears of this line is the agent's it names; a refused `agent` ticks none.
        let ticked = match &parsed {
            Some(v) => take_agent_arg(&v["params"]["arguments"]).ok().map(|(_, agent)| agent),
            None => Some(None),
        };
        if let Some(agent) = ticked {
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            book.tick(agent.as_deref(), now_ms);
        }
        let is_call = parsed.as_ref().is_some_and(|v| v["method"].as_str() == Some("tools/call"));
        let method = parsed.as_ref().and_then(|v| v["method"].as_str().map(str::to_string));
        if method.as_deref() == Some("initialize") {
            session = crate::ai_bridge::new_token();
        }
        if !is_call {
            // The reading that goes with a list is taken BEFORE the list is answered, so a change that
            // lands while it is built is announced on the next poll instead of being recorded as seen.
            let before_list = match (method.as_deref(), &listed, &watch) {
                (Some("tools/list"), Some(_), Some(watch)) => Some((watch.read)()),
                _ => None,
            };
            // The "tools offered here are the connector's" warning is true only when the connector answers
            // for itself: with an app that relays, the list is the app's own.
            // Asked only when there is a warning to drop: matching versions make no request here.
            let relaying = method.as_deref() == Some("initialize")
                && version_warning(PROXY_VERSION, &version).is_some()
                && watch.as_ref().is_some_and(|w| matches!((w.read)(), Some(ListSeen::Version(_))));
            let said = if relaying { PROXY_VERSION } else { version.as_str() };
            if let Some(resp) = answer_line(&line, said, &call, &book, &relay, &session) {
                write_response_line(&output, &resp);
            }
            match (method.as_deref(), &listed, &watch) {
                // The first initialize is answered: the watcher starts.
                (Some("initialize"), None, Some(watch)) => {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let (watch, out, stop) = (watch.clone(), output.clone(), stop.clone());
                    if std::thread::Builder::new().name("tcm-mcp-watch".into()).spawn(move || run_watcher(watch, out, rx, stop)).is_ok() {
                        listed = Some(tx);
                    }
                }
                (Some("tools/list"), Some(tx), _) => {
                    if let Some(taken) = before_list {
                        let _ = tx.send(taken);
                    }
                }
                _ => {}
            }
            continue;
        }
        let id = parsed.as_ref().and_then(|v| v.get("id").cloned());
        let job = {
            let (line, id, version, call, book, output) = (line.clone(), id.clone(), version.clone(), call.clone(), book.clone(), output.clone());
            let (relay, session) = (relay.clone(), session.clone());
            let counted = InFlight::enter(&in_flight);
            move || {
                let _counted = counted;
                answer_call_line(&line, id, &version, &call, &book, &relay, &session, &output);
            }
        };
        // A thread that cannot be made drops the job (and its count); the call is then answered here.
        if std::thread::Builder::new().name("tcm-mcp-call".into()).spawn(job).is_err() {
            answer_call_line(&line, id, &version, &call, &book, &relay, &session, &output);
        }
    }
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    drop(listed);
    in_flight.wait_idle();
}
