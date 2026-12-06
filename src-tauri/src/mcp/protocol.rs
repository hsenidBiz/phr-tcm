//! The JSON-RPC answer: `handle_message` and its session variants, the role-notes seam, and the
//! `initialize`, `tools/list` and `tools/call` methods.

use super::*;

/// A JSON-RPC error object, for the cases where there is nothing else to
/// say. `id` is null when the message could not be parsed far enough to
/// find one - which is what the protocol prescribes, and is still an
/// answer: returning None left the client waiting on an id forever.
pub(super) fn rpc_error(id: serde_json::Value, code: i32, message: &str) -> String {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message },
    })
    .to_string()
}

/// As the proxy answers, with no session: no role text, no pointer. Tests and every caller but `run_stdio_proxy` use it.
pub fn handle_message(msg: &str, version: &str, call: BridgeCall) -> Option<String> {
    handle_message_in(msg, version, call, &mut crate::mcp_session::Session::untracked())
}

/// `handle_message` with the session the proxy keeps: a role's rules ride ahead of the first answer of the
/// tool that starts the role, a pointer line ahead of later ones.
pub fn handle_message_in(msg: &str, version: &str, call: BridgeCall, session: &mut crate::mcp_session::Session) -> Option<String> {
    answer_with(msg, version, call, session)
}

/// `handle_message_in`, with the session ops going to `book` under the call's agent name; a role's text is
/// fetched (`role_text_via`) after `note_kind` returns, outside the book's lock.
pub fn handle_message_shared(msg: &str, version: &str, call: BridgeCall, book: &crate::mcp_session::SessionBook) -> Option<String> {
    answer_with(msg, version, call, &mut { book })
}

/// What the answering body asks of whatever keeps the role notes: one `Session` (the agent name ignored)
/// or a `SessionBook` (one session per agent name).
trait RoleNotes {
    fn reset_all(&mut self);
    fn mark_read(&mut self, agent: Option<&str>, role: crate::autorun::roles::Role);
    fn note_kind(&mut self, agent: Option<&str>, tool: &str, args: &serde_json::Value) -> Option<crate::mcp_session::Note>;
    /// As `Session::quick_rules_given`.
    fn quick_rules_given(&mut self, agent: Option<&str>) -> bool;
    /// Whether the agent's session has been given `role`'s rules (always false untracked).
    fn delivered(&mut self, agent: Option<&str>, role: crate::autorun::roles::Role) -> bool;
}

impl RoleNotes for crate::mcp_session::Session {
    fn reset_all(&mut self) {
        self.reset();
    }
    fn mark_read(&mut self, _agent: Option<&str>, role: crate::autorun::roles::Role) {
        crate::mcp_session::Session::mark_read(self, role);
    }
    fn note_kind(&mut self, _agent: Option<&str>, tool: &str, args: &serde_json::Value) -> Option<crate::mcp_session::Note> {
        crate::mcp_session::Session::note_kind(self, tool, args)
    }
    fn quick_rules_given(&mut self, _agent: Option<&str>) -> bool {
        crate::mcp_session::Session::quick_rules_given(self)
    }
    fn delivered(&mut self, _agent: Option<&str>, role: crate::autorun::roles::Role) -> bool {
        crate::mcp_session::Session::delivered(self, role)
    }
}

impl RoleNotes for &crate::mcp_session::SessionBook {
    fn reset_all(&mut self) {
        crate::mcp_session::SessionBook::reset_all(self);
    }
    fn mark_read(&mut self, agent: Option<&str>, role: crate::autorun::roles::Role) {
        crate::mcp_session::SessionBook::mark_read(self, agent, role);
    }
    fn note_kind(&mut self, agent: Option<&str>, tool: &str, args: &serde_json::Value) -> Option<crate::mcp_session::Note> {
        crate::mcp_session::SessionBook::note_kind(self, agent, tool, args)
    }
    fn quick_rules_given(&mut self, agent: Option<&str>) -> bool {
        crate::mcp_session::SessionBook::quick_rules_given(self, agent)
    }
    fn delivered(&mut self, agent: Option<&str>, role: crate::autorun::roles::Role) -> bool {
        crate::mcp_session::SessionBook::delivered(self, agent, role)
    }
}

/// Said in place of the Quick rules a `get_guide` section answer opens with
/// when an answer to this session carried them already.
pub const RULES_HOLD: &str =
    "(the rules given earlier in this session still hold; get_guide section \"Quick rules\" repeats them)";

/// A `get_guide` (topic autorun) answer that is going out whole: when it
/// carries the Quick rules, the first such answer of the session marks them
/// given, and a later one has them cut out for `RULES_HOLD` (never the
/// Quick rules section asked for by name, which is nothing else). Only a
/// tracked session leaves anything out.
/// Where the Quick rules sit in `text`, as (start, end). Found by the fixed
/// text alone - this runs in the `--mcp` proxy, which never runs setup and so
/// disagrees with the app about whether the seeder line is there - and the
/// seeder line is taken with them when it follows.
pub fn quick_rules_span(text: &str) -> Option<(usize, usize)> {
    let quick = crate::autorun::guide::quick_rules_with(false);
    let quick = quick.trim_end();
    let at = text.find(quick)?;
    let mut end = at + quick.len();
    let rule = crate::autorun::guide::SEEDER_QUICK_RULE.trim_end();
    if let Some(after) = text[end..].strip_prefix('\n').and_then(|t| t.strip_prefix(rule)) {
        end = text.len() - after.len();
    }
    Some((at, end))
}

fn leave_out_given_rules<N: RoleNotes>(result: &mut serde_json::Value, agent: Option<&str>, session: &mut N) {
    let Some(text) = result["content"][0]["text"].as_str().map(str::to_string) else { return };
    let Some((at, end)) = quick_rules_span(&text) else { return };
    if !session.quick_rules_given(agent) {
        return;
    }
    let rest = format!("{}{}", &text[..at], &text[end..]);
    if rest.trim().is_empty() {
        return;
    }
    let cut = format!("{}{RULES_HOLD}{}", &text[..at], &text[end..]);
    result["content"][0]["text"] = serde_json::Value::String(cut);
}

fn answer_with<N: RoleNotes>(msg: &str, version: &str, call: BridgeCall, session: &mut N) -> Option<String> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(msg) else {
        return Some(rpc_error(serde_json::Value::Null, -32700, "Parse error"));
    };
    let id = v.get("id").cloned();
    // Notifications (no id) never get a response - that part was right.
    id.as_ref()?;
    let id = id.unwrap();
    let Some(method) = v["method"].as_str() else {
        // Has an id, so it is a request and something must come back.
        return Some(rpc_error(id, -32600, "Invalid Request: no method"));
    };

    let result = match method {
        "initialize" => {
            session.reset_all();
            // The client names itself here; the name rides on every later
            // bridge request. Left as it was when this initialize names none.
            if let Some(client) = v["params"]["clientInfo"]["name"].as_str() {
                set_client_name(client);
            }
            // `version` is the RUNNING APP's; serverInfo reports this proxy's
            // own, so the two can be compared at all.
            let mut result = serde_json::json!({
                "protocolVersion": v["params"]["protocolVersion"].as_str().unwrap_or("2024-11-05"),
                "capabilities": { "tools": { "listChanged": true } },
                "serverInfo": { "name": crate::ai_tools::TCM_SERVER, "version": PROXY_VERSION },
            });
            // `instructions` is where an MCP client hands the server's own
            // words to the assistant - the one reader who can act on it.
            if let Some(warning) = version_warning(PROXY_VERSION, version) {
                result["instructions"] = serde_json::Value::String(warning);
            }
            result
        }
        "tools/list" => {
            let reply = call("GET", "/tools", "");
            let no_ask = db_no_ask_from(&reply);
            let unlocked = unlocked_from(&reply);
            let all_projects = all_projects_from(&reply);
            tools_list(tool_policy_from(reply).0, no_ask, unlocked, all_projects)
        }
        "tools/call" => {
            let params = &v["params"];
            let name = params["name"].as_str().unwrap_or_default();
            // The arguments as the call sees them: without `agent`. A refused
            // `agent` is answered by `tools_call_outcome`; here it only means
            // the arguments are left as sent.
            let (bare, agent) = take_agent_arg(&params["arguments"]).unwrap_or_else(|_| (params["arguments"].clone(), None));
            let args = coerce_args(name, &bare);
            // Held through the role text below too, which is fetched for the
            // same subagent.
            let _holding = CallingAgent::set(agent.clone());
            let agent = agent.as_deref();
            // A healer's rules hold the account: its save is refused (after the module checks).
            let healer_keeps_account = name == "save_autorun_script"
                && crate::autorun::roles::declares_account_change(&args)
                && session.delivered(agent, crate::autorun::roles::Role::Healer);
            let (mut result, reached) = tools_call_outcome(params, call, healer_keeps_account);
            if reached && result["isError"] != serde_json::Value::Bool(true) && name == "get_guide" {
                if let Some(role) = args["role"].as_str().and_then(crate::autorun::roles::Role::from_key) {
                    session.mark_read(agent, role);
                }
                if args["topic"].as_str().map(str::trim) == Some("autorun") && says(&args["section"]) && agent.is_some() {
                    leave_out_given_rules(&mut result, agent, session);
                }
            }
            if reached {
                // The note's kind is decided under the book's lock; its text is fetched after it is released.
                let note = session.note_kind(agent, name, &args).map(|kind| match kind {
                    crate::mcp_session::Note::Rules(role) => role_text_via(role, call),
                    crate::mcp_session::Note::Pointer(role) => crate::autorun::roles::pointer(role),
                });
                if let Some(note) = note {
                    if let Some(items) = result["content"].as_array_mut() {
                        items.insert(0, serde_json::json!({ "type": "text", "text": note }));
                    }
                }
            }
            result
        }
        _ => {
            return Some(
                serde_json::json!({
                    "jsonrpc": "2.0", "id": id,
                    "error": { "code": -32601, "message": format!("unknown method {method}") },
                })
                .to_string(),
            )
        }
    };
    Some(serde_json::json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string())
}
