//! Argument shape: the retired tools, the declared property types, and the coercion of an argument to the
//! type its tool declares; also the builder of a list route from a tool's arguments.

use super::*;

/// Tools that were merged or renamed, as `(old name, the new tool and the
/// shape to send)`. A client working from a tool list it cached before an
/// update may still call the old name; it is told the new one rather than
/// "unknown tool" - or, for a name with "remove" in it, the Azure DevOps
/// write refusal. The names mirror `RENAMED_TOOLS` in `src/lib/mcpTools.ts`
/// (a test pins that).
pub const RETIRED_TOOLS: &[(&str, &str)] = &[
    ("get_run_failures", "`get_run_results`."),
    ("record_autorun_quirk", "`record_quirk` with `text` (and `cases`)."),
    ("record_app_quirk", "`record_quirk` with `text` (and `cases`, `from`)."),
    ("retire_autorun_quirk", "`record_quirk` with `retire` (the quirk's id) and `reason`."),
    ("retire_app_quirk", "`record_quirk` with `retire` (the quirk's id) and `reason`."),
    ("get_writing_guide", "`get_guide` with `topic` \"writing\"."),
    ("get_autorun_guide", "`get_guide` with `topic` \"autorun\" (and `section`, `quick` or `full`)."),
    ("get_api_template_guide", "`get_guide` with `topic` \"api_templates\"."),
    ("get_report_guide", "`get_guide` with `topic` \"reports\"."),
    ("list_test_files", "`get_accounts`, whose answer carries the project's `test_files`."),
    ("list_api_fixtures", "`list_api_templates` with `kind` \"fixtures\"."),
    ("new_report", "`open_report` with `path` and `create` (true, or { title, author, comments })."),
    ("remove_autorun_component", "`save_autorun_component` with `name` and `remove` true, nothing else."),
    ("discover_autorun_action", "`discover_autorun_actions` with `action` (one) or `actions` (a list)."),
    ("inspect_autorun_element", "`probe_autorun_locator` with `selector` and `show` (true, or a list of parts)."),
    ("stop_autorun_replay", "`replay_autorun_to_step` with `stop` true, nothing else."),
    ("release_autorun_browser", "`reset_autorun_browser` with `release` true."),
    ("list_autorun_requests", "`search_autorun_requests` (no filter lists them all)."),
    ("get_autorun_response", "`get_autorun_request` with `id` and `part` \"response\"."),
    ("get_autorun_response_body", "`get_autorun_request` with `id` and `part` \"body\"."),
    ("set_autorun_capture", "`autorun_capture` with the filter fields to set."),
    ("get_autorun_capture", "`autorun_capture` with no filter fields."),
    ("export_autorun_requests", "`autorun_har` with `export` (the name to save as)."),
    ("import_autorun_requests", "`autorun_har` with `import` (the name of a file in the captures folder)."),
    ("get_autorun_cookies", "`autorun_cookies` with `action` \"list\"."),
    ("set_autorun_cookie", "`autorun_cookies` with `action` \"set\", `name` and `value`."),
    ("clear_autorun_cookies", "`autorun_cookies` with `action` \"clear\"."),
];

/// What a call to a retired tool is told, or `None` for any other name.
pub fn retired_tool_answer(name: &str) -> Option<String> {
    let (_, now) = RETIRED_TOOLS.iter().find(|(old, _)| *old == name)?;
    Some(format!("`{name}` is now {now} {STALE_TOOL_LIST}"))
}

/// Said after a retired tool's answer: a client keeps the tool list it got
/// when its session began, so a tool the app added or renamed since is
/// missing from it until a new session.
pub const STALE_TOOL_LIST: &str = "Your session's tool list is older than this app, so the tool named here may be missing from it: start a new session to get the current tools.";

/// Each tool's `inputSchema.properties`, from this build's own tool list.
fn tool_properties(name: &str) -> Option<&'static serde_json::Map<String, serde_json::Value>> {
    static TOOL_PROPS: std::sync::OnceLock<std::collections::HashMap<String, serde_json::Map<String, serde_json::Value>>> =
        std::sync::OnceLock::new();
    TOOL_PROPS
        .get_or_init(|| {
            // Combined, so `project` is a known property of the two tools that take it.
            tools_list(vec![], false, true, true)["tools"]
                .as_array()
                .map(|tools| {
                    tools
                        .iter()
                        .filter_map(|t| {
                            let name = t["name"].as_str()?.to_string();
                            let props = t["inputSchema"]["properties"].as_object()?.clone();
                            Some((name, props))
                        })
                        .collect()
                })
                .unwrap_or_default()
        })
        .get(name)
}

/// The kinds a property's `type` declares: a string or an array of strings.
/// Empty for a property with no `type` (an `anyOf` one), which is left alone.
fn declared_types(property: &serde_json::Value) -> Vec<&str> {
    match &property["type"] {
        serde_json::Value::String(t) => vec![t.as_str()],
        serde_json::Value::Array(ts) => ts.iter().filter_map(|t| t.as_str()).collect(),
        _ => vec![],
    }
}

/// The sentence for a `get_run_results` call with no usable `pbi_id`.
pub const RUN_RESULTS_NEEDS_PBI: &str =
    "get_run_results needs pbi_id: the PBI's work item id, a whole number above 0 (find one with search_pbis)";

/// The bridge target of a paged read-by-id tool (`get_test_cases`,
/// `get_bugs`): `route`, then each integer input in `int_keys` (argument name,
/// query key), the id list under `ids_key`, `limit` (default 5) and `offset`,
/// and `titles_only`. A bad number comes back as the sentence to say.
pub(super) fn list_target(args: &serde_json::Value, route: &str, ids_key: &str, int_keys: &[(&str, &str)]) -> Result<String, String> {
    let limit = int_arg(args, "limit")?.unwrap_or(5);
    let offset = int_arg(args, "offset")?.unwrap_or(0);
    let mut params: Vec<String> = vec![];
    for (arg, key) in int_keys {
        if let Some(id) = int_arg(args, arg)? {
            params.push(format!("{key}={id}"));
        }
    }
    // A bare number is taken as a one-id list. Strings pass through as
    // written, so a malformed id reaches the bridge and is refused by name
    // instead of vanishing here.
    let ids: Vec<String> = match &args[ids_key] {
        serde_json::Value::Array(items) => items
            .iter()
            .map(|i| i.as_i64().map(|n| n.to_string()).unwrap_or_else(|| i.as_str().unwrap_or_default().trim().to_string()))
            .collect(),
        serde_json::Value::Number(n) => vec![n.to_string()],
        _ => vec![],
    };
    if !ids.is_empty() {
        params.push(format!("ids={}", ids.iter().map(|i| urlencoding::encode(i)).collect::<Vec<_>>().join(",")));
    }
    params.push(format!("limit={limit}&offset={offset}"));
    let mut target = format!("{route}?{}", params.join("&"));
    if args["titles_only"].as_bool().unwrap_or(false) {
        target.push_str("&titles_only=true");
    }
    Ok(target)
}

/// A whole-number argument: a JSON integer, or text that is only digits
/// (a client that sends ids as strings), is the number. Absent or null is
/// `None`; anything else is refused by name rather than read as 0.
pub fn int_arg(args: &serde_json::Value, key: &str) -> Result<Option<i64>, String> {
    let bad = || format!("`{key}` must be a whole number, e.g. 133443");
    match &args[key] {
        serde_json::Value::Null => Ok(None),
        serde_json::Value::Number(n) => n.as_i64().map(Some).ok_or_else(bad),
        serde_json::Value::String(s) => {
            let t = s.trim();
            if !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()) {
                t.parse::<i64>().map(Some).map_err(|_| bad())
            } else {
                Err(bad())
            }
        }
        _ => Err(bad()),
    }
}

/// `args` read against `name`'s current schema, for a client whose tool
/// list is older than this app: a boolean sent as text is the boolean, and
/// an object or list sent as JSON text (or a list's items sent as JSON text)
/// is that object or list. Only where the schema's `type` leaves text out -
/// a parameter that also takes a string (a flow id, a css selector) is
/// never read as anything else - and only when the text really is one: any
/// other text is left as it was, so the route names what is wrong with it.
pub fn coerce_args(name: &str, args: &serde_json::Value) -> serde_json::Value {
    let (Some(props), Some(given)) = (tool_properties(name), args.as_object()) else {
        return args.clone();
    };
    let mut out = given.clone();
    for (key, value) in out.iter_mut() {
        let Some(property) = props.get(key) else { continue };
        let types = declared_types(property);
        if types.is_empty() || types.contains(&"string") {
            continue;
        }
        if let serde_json::Value::String(text) = value {
            if types.contains(&"boolean") {
                match text.trim().to_ascii_lowercase().as_str() {
                    "true" => *value = serde_json::Value::Bool(true),
                    "false" => *value = serde_json::Value::Bool(false),
                    _ => {}
                }
            } else if types.contains(&"object") || types.contains(&"array") {
                if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(text) {
                    let kind = if parsed.is_object() {
                        "object"
                    } else if parsed.is_array() {
                        "array"
                    } else {
                        ""
                    };
                    if types.contains(&kind) {
                        *value = parsed;
                    }
                }
            }
        }
        if types.contains(&"array") && property["items"]["type"] == "object" {
            if let serde_json::Value::Array(items) = value {
                for item in items.iter_mut() {
                    if let serde_json::Value::String(text) = item {
                        if let Ok(parsed @ serde_json::Value::Object(_)) = serde_json::from_str::<serde_json::Value>(text) {
                            *item = parsed;
                        }
                    }
                }
            }
        }
    }
    serde_json::Value::Object(out)
}
