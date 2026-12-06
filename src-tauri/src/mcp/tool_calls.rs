//! How individual tools turn their arguments into a bridge call, and the refusal texts that go with them.

use super::*;

/// Why a `{ scripts, edits }` bundle sent as `scripts` cannot take the
/// `edits` sent beside it: its own `edits` is neither a list nor one entry.
pub const BUNDLE_EDITS_NOT_A_LIST: &str = "the bundle sent as \"scripts\" has an \"edits\" that is not a list, and more \"edits\" were sent beside it - send one \"edits\" list beside \"scripts\", one entry per case";

/// Why the `edits` sent beside a `{ scripts, edits }` bundle cannot be
/// added to the bundle's own: it is neither a list nor one entry.
pub const BESIDE_EDITS_NOT_A_LIST: &str = "the \"edits\" sent beside the bundle in \"scripts\" is not a list - send one \"edits\" list beside \"scripts\", one entry per case";

/// What `dry_run` does on `save_autorun_script`.
pub(super) const DRY_RUN_SCRIPT: &str = "true: run every check a save makes, the seen check included, and answer \"Dry run: nothing was saved.\" with what it would save, or the refusal a save would give (every locator never seen, listed at once), writing nothing and recording nothing.";

/// What `dry_run` does on `save_autorun_component`.
pub(super) const DRY_RUN_COMPONENT: &str = "true: run every rule a save makes and answer would_save or the refusal, writing nothing and recording nothing. It is not a try of the component.";

/// Said when `save_autorun_component` is sent `remove: true` with anything
/// but the name: a removal saves nothing, so a component beside it is a
/// mistake to name, not to drop without a word.
pub const REMOVE_TAKES_ONLY_THE_NAME: &str = "`remove: true` takes only the component's `name` - send the rest without `remove` to save it";

/// Said when `save_autorun_component` is sent a `remove` that is not true or
/// false.
pub const REMOVE_IS_TRUE_OR_FALSE: &str = "`remove` is true or false";

/// `save_autorun_component`: a save, or with `remove: true` (and only the
/// name) the removal of a saved one through its own route.
pub(super) fn component_call(args: &serde_json::Value, call: BridgeCall) -> Result<(u16, String), String> {
    match args.get("remove") {
        Some(serde_json::Value::Bool(true)) => {
            let others = args
                .as_object()
                .map(|o| o.iter().any(|(k, v)| k != "name" && k != "remove" && !v.is_null()))
                .unwrap_or(false);
            if others {
                return Ok((400, REMOVE_TAKES_ONLY_THE_NAME.to_string()));
            }
            call("POST", "/autorun-component-retire", &serde_json::json!({ "name": args["name"] }).to_string())
        }
        None | Some(serde_json::Value::Null) | Some(serde_json::Value::Bool(false)) => {
            let mut body = args.clone();
            if let Some(o) = body.as_object_mut() {
                o.remove("remove");
            }
            call("POST", "/autorun-component-save", &body.to_string())
        }
        Some(_) => Ok((400, REMOVE_IS_TRUE_OR_FALSE.to_string())),
    }
}

/// Whether the arguments carry `key` with a value: a `null` is the same as
/// leaving it out.
pub(super) fn given(args: &serde_json::Value, key: &str) -> bool {
    args.get(key).is_some_and(|v| !v.is_null())
}

/// The top-level keys `save_autorun_script` reads: any other is refused
/// rather than dropped.
pub const SAVE_SCRIPT_KEYS: [&str; 3] = ["scripts", "edits", "dry_run"];

/// The arguments' keys with a value, other than `allowed`.
pub(super) fn others<'a>(args: &'a serde_json::Value, allowed: &[&str]) -> Vec<&'a str> {
    args.as_object()
        .map(|o| {
            o.iter()
                .filter(|(k, v)| !v.is_null() && !allowed.contains(&k.as_str()))
                .map(|(k, _)| k.as_str())
                .collect()
        })
        .unwrap_or_default()
}

/// A boolean switch argument: absent, null or false is no; anything but a
/// boolean is refused by name.
pub(super) fn flag(args: &serde_json::Value, key: &str) -> Result<bool, String> {
    match args.get(key) {
        None | Some(serde_json::Value::Null) | Some(serde_json::Value::Bool(false)) => Ok(false),
        Some(serde_json::Value::Bool(true)) => Ok(true),
        Some(_) => Err(format!("`{key}` is true or false")),
    }
}

/// Said when `discover_autorun_actions` is sent both `action` and
/// `actions`, or neither.
pub const DISCOVER_ACTION_OR_ACTIONS: &str =
    "send `action` (one action) or `actions` (a list of at most 20) - one of them, not both";

/// Said when `discover_autorun_actions` is sent `stop_on_failure` with one
/// `action`: there is nothing after it to stop.
pub const STOP_ON_FAILURE_GOES_WITH_ACTIONS: &str =
    "`stop_on_failure` goes with `actions`: one `action` has nothing after it to stop";

/// Is this raw action a `fill_form`? It has fields after it to stop, so it may
/// carry `stop_on_failure`.
fn is_fill_form(action: &serde_json::Value) -> bool {
    action.get("kind").and_then(|k| k.as_str()) == Some("fill_form")
}

/// `discover_autorun_actions`: one `action` through the one-action route,
/// whose answer is the richer one (dialogs, address change, writes), or
/// `actions` through the batch route. The arguments travel whole either
/// way: each route reads its own named fields.
pub(super) fn discover_call(args: &serde_json::Value, call: BridgeCall) -> Result<(u16, String), String> {
    match (given(args, "action"), given(args, "actions")) {
        (true, false) if given(args, "stop_on_failure") && !is_fill_form(&args["action"]) => {
            Ok((400, STOP_ON_FAILURE_GOES_WITH_ACTIONS.to_string()))
        }
        (true, false) => call("POST", "/autorun-discover-action", &args.to_string()),
        (false, true) => call("POST", "/autorun-discover-actions", &args.to_string()),
        _ => Ok((400, DISCOVER_ACTION_OR_ACTIONS.to_string())),
    }
}

/// The parts of one element `probe_autorun_locator` shows with `show`.
pub const SHOW_PARTS: [&str; 5] = ["styles", "listeners", "animations", "structure", "html"];

/// Said when `probe_autorun_locator` is sent a `show` that is neither true
/// nor a list of parts.
pub const SHOW_IS_TRUE_OR_PARTS: &str =
    "`show` is true (the first four parts) or a list of the parts to show: styles, listeners, animations, structure, html (or \"html\" alone)";

/// Said when `probe_autorun_locator` is sent `properties` without `show`:
/// a plain probe reads no styles.
pub const PROPERTIES_GO_WITH_SHOW: &str =
    "`properties` goes with `show`: a plain probe reads no styles - send `show: [\"styles\"]` (or true) with them";

/// Said when `probe_autorun_locator` is sent `show` without the element's
/// `selector`, or with the retired inspect tool's `locator`.
pub const SHOW_NEEDS_A_SELECTOR: &str =
    "`show` looks at the element `selector` names - send it as `selector` (not `locator`): { \"selector\": \"#save\", \"show\": [\"styles\"] }";

/// `probe_autorun_locator`: a probe through its own route, or with `show`
/// the read-only look at one element (the inspect route, which takes the
/// locator as `locator`; `show: true` is every part, the route's default).
pub(super) fn probe_call(args: &serde_json::Value, call: BridgeCall) -> Result<(u16, String), String> {
    // `show` takes a string too (`"html"`), which leaves it out of the
    // boolean and list reading `coerce_args` gives a text: `"true"`, `"false"`
    // and a list sent as JSON text are read here.
    let given_show = match args.get("show") {
        Some(serde_json::Value::String(text)) => match text.trim().to_ascii_lowercase().as_str() {
            "true" => Some(serde_json::Value::Bool(true)),
            "false" => Some(serde_json::Value::Bool(false)),
            _ => Some(
                serde_json::from_str::<serde_json::Value>(text.trim())
                    .ok()
                    .filter(serde_json::Value::is_array)
                    .unwrap_or_else(|| serde_json::Value::String(text.clone())),
            ),
        },
        other => other.cloned(),
    };
    let show = match given_show {
        None | Some(serde_json::Value::Null) | Some(serde_json::Value::Bool(false)) => None,
        Some(serde_json::Value::Bool(true)) => Some(None),
        Some(serde_json::Value::String(word)) if word.trim().eq_ignore_ascii_case("html") => Some(Some(serde_json::json!(["html"]))),
        Some(serde_json::Value::Array(parts)) if parts.is_empty() => return Ok((400, SHOW_IS_TRUE_OR_PARTS.to_string())),
        Some(parts @ serde_json::Value::Array(_)) => Some(Some(parts)),
        Some(_) => return Ok((400, SHOW_IS_TRUE_OR_PARTS.to_string())),
    };
    let Some(parts) = show else {
        if given(args, "properties") {
            return Ok((400, PROPERTIES_GO_WITH_SHOW.to_string()));
        }
        return call("POST", "/autorun-probe", &args.to_string());
    };
    if !given(args, "selector") || given(args, "locator") {
        return Ok((400, SHOW_NEEDS_A_SELECTOR.to_string()));
    }
    let mut body = serde_json::Map::new();
    body.insert("locator".to_string(), args["selector"].clone());
    if let Some(parts) = parts {
        body.insert("show".to_string(), parts);
    }
    if given(args, "properties") {
        body.insert("properties".to_string(), args["properties"].clone());
    }
    call("POST", "/autorun-inspect", &serde_json::Value::Object(body).to_string())
}

/// Said when `replay_autorun_to_step` is sent `stop: true` with anything
/// else: a stop is of the replay going, whichever it is.
pub const STOP_TAKES_NOTHING_ELSE: &str =
    "`stop: true` takes nothing else - it stops your replay that is going, whichever case and step it is at";

/// The arguments `replay_autorun_to_step` reads: any other (a `step_index`
/// for a `step`) is refused by name rather than dropped, so a replay never
/// runs a step the assistant did not ask for.
pub const REPLAY_KEYS: [&str; 4] = ["case_id", "step", "page", "stop"];

/// `replay_autorun_to_step`: a replay, or with `stop: true` (alone) the stop
/// of the assistant's own replay that is going.
pub(super) fn replay_call(args: &serde_json::Value, call: BridgeCall) -> Result<(u16, String), String> {
    match flag(args, "stop") {
        Err(refused) => Ok((400, refused)),
        Ok(true) if !others(args, &["stop"]).is_empty() => Ok((400, STOP_TAKES_NOTHING_ELSE.to_string())),
        Ok(true) => call("POST", "/autorun-replay-stop", "{}"),
        Ok(false) if !others(args, &REPLAY_KEYS).is_empty() => {
            let stray = others(args, &REPLAY_KEYS).join(", ");
            Ok((400, format!("`replay_autorun_to_step` takes {} - not {stray}", REPLAY_KEYS.map(|k| format!("`{k}`")).join(", "))))
        }
        Ok(false) => {
            let mut body = args.clone();
            if let Some(o) = body.as_object_mut() {
                o.remove("stop");
            }
            call("POST", "/autorun-replay", &body.to_string())
        }
    }
}

/// `reset_autorun_browser`: a reset, or with `release: true` the release of
/// a broken browser.
pub(super) fn reset_call(args: &serde_json::Value, call: BridgeCall) -> Result<(u16, String), String> {
    let stray = others(args, &["release"]);
    if !stray.is_empty() {
        return Ok((400, format!("`reset_autorun_browser` takes only `release` (true, to let a broken browser go) - not {}", stray.join(", "))));
    }
    match flag(args, "release") {
        Err(refused) => Ok((400, refused)),
        Ok(true) => call("POST", "/autorun-release", "{}"),
        Ok(false) => call("POST", "/autorun-reset", "{}"),
    }
}

/// The search filters of `search_autorun_requests`: with none of them it
/// is the plain list.
pub const REQUEST_FILTERS: [&str; 6] = ["path", "method", "status", "type", "request_contains", "response_contains"];

/// `search_autorun_requests`: the plain list (the cheaper read: it takes
/// only the page) when no filter is given, the search otherwise. The
/// arguments travel whole.
pub(super) fn requests_call(args: &serde_json::Value, call: BridgeCall) -> Result<(u16, String), String> {
    if REQUEST_FILTERS.iter().any(|k| given(args, k)) {
        call("POST", "/autorun-requests-search", &args.to_string())
    } else {
        call("POST", "/autorun-requests", &args.to_string())
    }
}

/// Said when `get_autorun_request` is sent a `part` it does not read.
pub const PART_REFUSED: &str = "`part` is \"request\" (the default), \"response\" or \"body\" (the response's body)";

/// Said when `get_autorun_request` is sent an `offset` for the response's
/// part, which has no text to page.
pub const RESPONSE_HAS_NO_OFFSET: &str =
    "`offset` pages a body: it goes with part \"request\" or \"body\", not \"response\"";

/// `get_autorun_request`: one captured exchange - the request, its
/// response or the response's body - through that part's own route, the
/// arguments whole but for `part`.
pub(super) fn request_part_call(args: &serde_json::Value, call: BridgeCall) -> Result<(u16, String), String> {
    let route = match args.get("part") {
        None | Some(serde_json::Value::Null) => "/autorun-request",
        Some(p) => match p.as_str() {
            Some("request") => "/autorun-request",
            Some("response") => "/autorun-response",
            Some("body") => "/autorun-response-body",
            _ => return Ok((400, PART_REFUSED.to_string())),
        },
    };
    if route == "/autorun-response" && given(args, "offset") {
        return Ok((400, RESPONSE_HAS_NO_OFFSET.to_string()));
    }
    let mut body = args.clone();
    if let Some(o) = body.as_object_mut() {
        o.remove("part");
    }
    call("POST", route, &body.to_string())
}

/// The fields `autorun_capture` sets; with none of them it reads.
pub const CAPTURE_FILTER_FIELDS: [&str; 3] = ["include_types", "exclude_types", "path_contains"];

/// `autorun_capture`: the filter read, or - with any filter field, even an
/// empty one - the whole filter set from now on.
pub(super) fn capture_call(args: &serde_json::Value, call: BridgeCall) -> Result<(u16, String), String> {
    let stray = others(args, &CAPTURE_FILTER_FIELDS);
    if !stray.is_empty() {
        return Ok((400, format!("`autorun_capture` takes only the filter fields ({}) - not {}; to read an imported set pass `from` to `search_autorun_requests` or `get_autorun_request`", CAPTURE_FILTER_FIELDS.join(", "), stray.join(", "))));
    }
    if CAPTURE_FILTER_FIELDS.iter().any(|k| given(args, k)) {
        call("POST", "/autorun-capture", &args.to_string())
    } else {
        call("GET", "/autorun-capture", "")
    }
}

/// Said when `autorun_har` is sent both `export` and `import`, or neither.
pub const HAR_EXPORT_OR_IMPORT: &str =
    "send `export` (a name to save the live capture as) or `import` (the name of a file in TCM's captures folder) - one of them, not both";

/// `autorun_har`: the export or the import route, each with the file's
/// name as its own `name`.
pub(super) fn har_call(args: &serde_json::Value, call: BridgeCall) -> Result<(u16, String), String> {
    let stray = others(args, &["export", "import"]);
    if !stray.is_empty() {
        return Ok((400, format!("`autorun_har` takes only `export` or `import`, and the name is its value - not {}: {{ \"export\": \"my-capture\" }}", stray.join(", "))));
    }
    let route = match (given(args, "export"), given(args, "import")) {
        (true, false) => ("/autorun-requests-export", &args["export"]),
        (false, true) => ("/autorun-requests-import", &args["import"]),
        _ => return Ok((400, HAR_EXPORT_OR_IMPORT.to_string())),
    };
    call("POST", route.0, &serde_json::json!({ "name": route.1 }).to_string())
}

/// What `autorun_cookies` takes with each `action`.
pub const COOKIE_LIST_FIELDS: [&str; 1] = ["url"];
pub const COOKIE_SET_FIELDS: [&str; 6] = ["name", "value", "path", "expires", "secure", "same_site"];

/// Said when `autorun_cookies` is sent no `action`, or one it does not take.
/// There is no default: `clear` signs out.
pub const COOKIE_ACTION_REFUSED: &str =
    "`action` is needed: \"list\" (read the cookies), \"set\" (one test cookie) or \"clear\" (a real sign-out) - there is no default";

/// `autorun_cookies`: one route per action, each sent only the fields its
/// action takes - anything else is refused by name, so a `clear` meant for
/// one cookie never signs out the whole site.
pub(super) fn cookies_call(args: &serde_json::Value, call: BridgeCall) -> Result<(u16, String), String> {
    let (route, fields): (&str, &[&str]) = match args.get("action").and_then(|a| a.as_str()) {
        Some("list") => ("/autorun-cookies", &COOKIE_LIST_FIELDS[..]),
        Some("set") => ("/autorun-cookie", &COOKIE_SET_FIELDS[..]),
        Some("clear") => ("/autorun-cookies-clear", &[]),
        _ => return Ok((400, COOKIE_ACTION_REFUSED.to_string())),
    };
    let mut allowed = vec!["action"];
    allowed.extend_from_slice(fields);
    let wrong = others(args, &allowed);
    if !wrong.is_empty() {
        let action = args["action"].as_str().unwrap_or_default();
        let takes = if fields.is_empty() { "nothing else".to_string() } else { fields.join(", ") };
        return Ok((400, format!("`action: \"{action}\"` takes {takes} - not {}", wrong.join(", "))));
    }
    let mut body = args.clone();
    if let Some(o) = body.as_object_mut() {
        o.remove("action");
    }
    call("POST", route, &body.to_string())
}

/// Said when `open_report` is sent a new report's summary fields beside
/// `create` rather than in it - the old `new_report`'s shape.
pub const SUMMARY_GOES_IN_CREATE: &str = "title, author and comments go inside `create`: { \"path\": ..., \"create\": { \"title\", \"author\", \"comments\" } }";

/// Said when `open_report` is sent a `create` that is neither a yes nor the
/// new report's summary information.
pub const CREATE_REFUSED: &str = "`create` is true, or the new report's { title, author, comments }";

/// Said when the fixtures list is sent a template filter.
pub const FIXTURES_TAKE_ID_OR_FULL: &str = "with kind \"fixtures\" only `id` and `full` apply - module, search, flow, offset and limit filter templates";

/// Said when the template list is sent `full`, which only the fixtures list
/// reads.
pub const FULL_IS_FOR_FIXTURES: &str = "`full` is for kind \"fixtures\" - a template list pages with offset and limit, or answers one template in full by `id`";

/// Said when `list_api_templates` is sent a `kind` it does not list.
pub const LIST_KIND_REFUSED: &str = "`kind` is \"templates\" (the default) or \"fixtures\"";

/// Said when `record_quirk` is sent a line to record and a quirk to retire
/// at once: one call does one of them.
pub const QUIRK_RECORD_OR_RETIRE: &str = "send `text` to record a quirk, or `retire` with a quirk's id to retire one - not both (a better line goes in `replacement`)";

/// Said when `record_quirk` is sent an `id` without `retire`: the old retire
/// tool's shape.
pub const QUIRK_ID_WITHOUT_RETIRE: &str = "to retire a quirk, send `retire: <its id>` with a `reason` - `id` is not an argument here; to record one, send `text`";

/// `record_quirk`'s arguments with `from: "api"` filled in when the caller
/// left `from` out and the Auto Test row's own tools are all off: then the
/// API templates row is the only reason the tool is offered, so the note is
/// an API templates assistant's - what the old `record_app_quirk` said for
/// it. A `from` the caller gave is never changed.
pub(super) fn with_inferred_from(args: &serde_json::Value, off: &[String]) -> serde_json::Value {
    let mut args = args.clone();
    if !says(&args["from"]) && args.is_object() && !guide_offered("autorun", off) {
        args["from"] = serde_json::json!(crate::autorun::quirks::FROM_API);
    }
    args
}

/// Said when `record_quirk` retires a quirk without saying why.
pub const QUIRK_RETIRE_NEEDS_REASON: &str = "retiring a quirk needs a `reason`: one sentence on why the note no longer helps";

/// `record_quirk`: with `retire`, the retire route, the id carried as the
/// route's own `id`; otherwise the record route. Either way the arguments
/// travel whole, `from` included, so the bridge still refuses a quirk sent
/// `from: "api"` while API Templates is off (`ai_bridge::module_guard`).
pub(super) fn quirk_call(args: &serde_json::Value, call: BridgeCall) -> Result<(u16, String), String> {
    let Some(id) = args.get("retire").filter(|v| !v.is_null()) else {
        if says(&args["id"]) {
            return Ok((400, QUIRK_ID_WITHOUT_RETIRE.to_string()));
        }
        return call("POST", "/autorun-quirk", &args.to_string());
    };
    if args.get("text").is_some_and(|t| !t.is_null()) {
        return Ok((400, QUIRK_RECORD_OR_RETIRE.to_string()));
    }
    if args.get("reason").is_none_or(|r| r.is_null()) {
        return Ok((400, QUIRK_RETIRE_NEEDS_REASON.to_string()));
    }
    let mut body = args.as_object().cloned().unwrap_or_default();
    body.remove("retire");
    body.insert("id".to_string(), id.clone());
    call("POST", "/autorun-quirk-retire", &serde_json::Value::Object(body).to_string())
}

/// The script save's body with the tool's `dry_run` carried into it: the
/// bare array becomes `{ "scripts": [...], "dry_run": ... }`, and an object
/// body gets the key. Without one, or with a body that is not JSON (the
/// route names what is wrong with it), the body is unchanged.
pub(super) fn with_dry_run(body: String, dry_run: Option<&serde_json::Value>) -> String {
    let Some(flag) = dry_run.filter(|v| !v.is_null()) else { return body };
    match serde_json::from_str::<serde_json::Value>(&body) {
        Ok(scripts @ serde_json::Value::Array(_)) => {
            serde_json::json!({ "scripts": scripts, "dry_run": flag }).to_string()
        }
        Ok(serde_json::Value::Object(mut bundle)) => {
            bundle.insert("dry_run".to_string(), flag.clone());
            serde_json::Value::Object(bundle).to_string()
        }
        _ => body,
    }
}

/// The bundle's own `edits` with the ones sent beside it added, exact
/// duplicates dropped. Either side may be a list, one entry, or a JSON
/// string of either. When both are there and one of them is anything else,
/// the call is refused rather than one side being dropped without a word.
/// With only one side present it is forwarded as it is, and the route
/// says what is wrong with it.
pub(super) fn merge_bundle_edits(
    mut bundle: serde_json::Map<String, serde_json::Value>,
    beside: Option<serde_json::Value>,
) -> Result<serde_json::Map<String, serde_json::Value>, String> {
    let parsed = |v: serde_json::Value| match v {
        serde_json::Value::String(s) => match serde_json::from_str::<serde_json::Value>(&s) {
            Ok(inner @ (serde_json::Value::Array(_) | serde_json::Value::Object(_))) => inner,
            _ => serde_json::Value::String(s),
        },
        other => other,
    };
    let as_list = |v: serde_json::Value| match v {
        serde_json::Value::Array(list) => Some(list),
        one @ serde_json::Value::Object(_) => Some(vec![one]),
        _ => None,
    };
    let own = bundle.remove("edits").filter(|e| !e.is_null()).map(parsed);
    let merged = match (own, beside.map(parsed)) {
        (None, None) => None,
        (Some(one_side), None) | (None, Some(one_side)) => Some(one_side),
        (Some(own), Some(beside)) => {
            let mut list = as_list(own).ok_or_else(|| BUNDLE_EDITS_NOT_A_LIST.to_string())?;
            for e in as_list(beside).ok_or_else(|| BESIDE_EDITS_NOT_A_LIST.to_string())? {
                if !list.contains(&e) {
                    list.push(e);
                }
            }
            Some(serde_json::Value::Array(list))
        }
    };
    if let Some(edits) = merged {
        bundle.insert("edits".to_string(), edits);
    }
    Ok(bundle)
}
