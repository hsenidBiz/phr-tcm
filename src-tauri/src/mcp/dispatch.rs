//! `tools_call_outcome`: which bridge route each tool reaches, and how the answer becomes a tool result.

use std::collections::BTreeSet;
use crate::modules::Module;
use super::*;

/// The answer to a tool call, and whether the call reached the app (the dispatch answered, with any status).
pub(super) fn tools_call_outcome(params: &serde_json::Value, call: BridgeCall, healer_keeps_account: bool) -> (serde_json::Value, bool) {
    let name = params["name"].as_str().unwrap_or_default();
    // Every bridge request from here on names the tool, so the app logs the
    // call once: a refusal on the `/tools` read, otherwise the route's answer.
    let _naming = CallingTool::set(name);
    // Before any other check: a malformed `agent` is refused here and never
    // reaches the app. Otherwise every request of this call names the
    // subagent, and nothing below sees the argument.
    let (bare, agent) = match take_agent_arg(&params["arguments"]) {
        Ok(taken) => taken,
        Err(text) => {
            return (serde_json::json!({ "content": [{ "type": "text", "text": text }], "isError": true }), false);
        }
    };
    let _calling = CallingAgent::set(agent);
    let args = &bare;
    // A tool that was merged away answers with where it went, before any
    // name-based refusal can misread it.
    if let Some(text) = retired_tool_answer(name) {
        return (serde_json::json!({ "content": [{ "type": "text", "text": text }], "isError": true }), false);
    }
    // A client's tool list may be older than this app: read its arguments
    // against the schema this build offers.
    let coerced = coerce_args(name, args);
    let args = &coerced;
    // Checked again here, not just in tools/list: a client may be working
    // from a list it cached before the tool was switched off.
    let (off, on, unlocked, simple_hidden, live, asking_pending, folder_only) = tool_policy(call);
    let refused = if !simple_hidden.is_empty()
        && live
        && on.contains(&Module::AutoRun)
        && crate::ai_tools::NETWORK_TOOLS.contains(&name)
        && off.iter().any(|d| d == name)
        && !simple_hidden.iter().any(|d| d == name)
    {
        // Under Basic mode (the answer names hidden tools only then) a network
        // tool is off only for want of an environment; its switch is hidden.
        // Only the running app's own answer says so, and only with Auto Test on;
        // a closed app or Auto Test off keep their own refusals.
        Some(crate::simple_view::SIMPLE_NETWORK_NO_ENVIRONMENT.to_string())
    } else if simple_hidden.iter().any(|d| d == name) {
        // Basic mode's own sentence: the tool has no switch to turn on.
        Some(crate::simple_view::SIMPLE_HIDES_TOOL.to_string())
    } else if off.iter().any(|d| d == name) {
        Some(refusal_text_skill(name, &on, unlocked, asking_pending, folder_only))
    } else if name == "get_guide" && args["topic"].as_str().map(str::trim) == Some("reports") && !simple_hidden.is_empty() {
        // The reports guide rides on the Crystal Reports tools, which Basic
        // mode hides: say so, not that a switch is off.
        Some(crate::simple_view::SIMPLE_HIDES_TOOL.to_string())
    } else if name == "get_guide" {
        guide_refusal_for(args["topic"].as_str(), &off, &on, unlocked)
    } else {
        None
    };
    if let Some(text) = refused {
        return (
            serde_json::json!({
                "content": [{
                    "type": "text",
                    "text": text,
                }],
                "isError": true,
            }),
            false,
        );
    }
    if healer_keeps_account {
        crate::applog::info(format!("mcp relay: refused {name}: a healer's save declares an account change"));
        return (
            serde_json::json!({
                "content": [{ "type": "text", "text": crate::autorun::roles::HEALER_KEEPS_ACCOUNT }],
                "isError": true,
            }),
            false,
        );
    }
    let outcome = match name {
        "begin_test_case_writing" => {
            let feature = args["feature"].as_str().unwrap_or("");
            let target = if feature.is_empty() {
                "/begin".to_string()
            } else {
                format!("/begin?feature={}", urlencoding::encode(feature))
            };
            // Everything except `feature` is an answer. With none of them
            // present this is phase 1 (the questions); with any of them it
            // is phase 2 (check and plan).
            let answers: serde_json::Map<String, serde_json::Value> = args
                .as_object()
                .map(|o| {
                    o.iter()
                        .filter(|(k, _)| k.as_str() != "feature")
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect()
                })
                .unwrap_or_default();
            let body = if answers.is_empty() {
                String::new()
            } else {
                serde_json::Value::Object(answers).to_string()
            };
            call("POST", &target, &body)
        }
        "get_guide"
            if (says(&args["skill"]) && args["topic"].as_str().map(str::trim) != Some("playwright_skills"))
                || ((says(&args["file"]) || says(&args["page"])) && args["topic"].as_str().map(str::trim) != Some("playwright_repo")) =>
        {
            Ok((400, GUIDE_SKILL_FILE_ONLY.to_string()))
        }
        "get_guide"
            if args["topic"].as_str().map(str::trim) != Some("autorun")
                && ["section", "quick", "full", "role"].iter().any(|k| says(&args[*k])) =>
        {
            Ok((400, GUIDE_PARTS_AUTORUN_ONLY.to_string()))
        }
        "get_guide" if args["topic"].as_str().map(str::trim) == Some("autorun") && says(&args["role"]) => {
            role_guide(args, call)
        }
        "get_current_pbi" => call("GET", "/current-pbi", ""),
        "get_guide" => match args["topic"].as_str().map(str::trim).unwrap_or_default() {
            "writing" => call("GET", "/guide", ""),
            "autorun" => autorun_guide_call(args, call),
            "api_templates" => call("GET", "/api-template-guide", ""),
            "reports" => call("GET", "/crystal-guide", ""),
            "seeder" => call("GET", "/seeder-guide", ""),
            "playwright_skills" => call("GET", &pw_route("/autorun-pw-skills", "skill", &args["skill"]), ""),
            "playwright_repo" => call("GET", &pw_repo_route(&args["file"], &args["page"]), ""),
            // Refused before the match by `guide_refusal`; said again here
            // rather than trusted.
            _ => Ok((400, guide_refusal_for(args["topic"].as_str(), &off, &on, unlocked).unwrap_or_default())),
        },
        "get_test_cases" => match list_target(&args, "/test-cases", "case_ids", &[("pbi_id", "pbi")]) {
            Ok(target) => call("GET", &target, ""),
            Err(why) => Ok((400, why)),
        },
        "get_bugs" => match list_target(&args, "/bugs", "bug_ids", &[("pbi_id", "pbi"), ("case_id", "case")]) {
            Ok(target) => call("GET", &target, ""),
            Err(why) => Ok((400, why)),
        },
        "search_test_suites" => {
            let mut params: Vec<String> = vec![];
            if let Some(f) = args["query"].as_str().filter(|f| !f.trim().is_empty()) {
                params.push(format!("q={}", urlencoding::encode(f)));
            }
            if args["refresh"].as_bool().unwrap_or(false) {
                params.push("refresh=true".to_string());
            }
            let target = if params.is_empty() {
                "/suites".to_string()
            } else {
                format!("/suites?{}", params.join("&"))
            };
            call("GET", &target, "")
        }
        "get_suite_test_cases" => (|| -> Result<(u16, String), String> {
            let (plan, suite, offset) = match (
                int_arg(&args, "plan_id"),
                int_arg(&args, "suite_id"),
                int_arg(&args, "offset"),
            ) {
                (Ok(p), Ok(s), Ok(o)) => (p.unwrap_or(0), s.unwrap_or(0), o.unwrap_or(0)),
                (Err(why), _, _) | (_, Err(why), _) | (_, _, Err(why)) => return Ok((400, why)),
            };
            let limit = match int_arg(&args, "limit") {
                Ok(n) => n.unwrap_or(5),
                Err(why) => return Ok((400, why)),
            };
            let mut target = format!("/suite-cases?plan={plan}&suite={suite}&limit={limit}&offset={offset}");
            if args["titles_only"].as_bool().unwrap_or(false) {
                target.push_str("&titles_only=true");
            }
            if args["include_children"].as_bool().unwrap_or(false) {
                target.push_str("&children=true");
            }
            if let Some(p) = args["project"].as_str().filter(|p| !p.trim().is_empty()) {
                target.push_str(&format!("&project={}", urlencoding::encode(p)));
            }
            call("GET", &target, "")
        })(),
        "get_run_results" => (|| -> Result<(u16, String), String> {
            let pbi = match int_arg(&args, "pbi_id") {
                Ok(Some(n)) if n > 0 => n,
                _ => return Ok((400, RUN_RESULTS_NEEDS_PBI.to_string())),
            };
            // One word, or a list: both reach the bridge as one
            // comma-separated `outcome`, which it parses and validates.
            let outcome = match &args["outcome"] {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Array(list) => {
                    list.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(",")
                }
                _ => String::new(),
            };
            let mut target = format!("/run-results?pbi={pbi}");
            if !outcome.trim().is_empty() {
                target.push_str(&format!("&outcome={}", urlencoding::encode(&outcome)));
            }
            call("GET", &target, "")
        })(),
        "check_spec_coverage" => call("POST", "/check-coverage", &args.to_string()),
        // The bridge takes one body, so forwarding the raw arguments object
        // is structurally unable to drop `paths` or `output_path` - the
        // same pattern as `check_spec_coverage` above.
        "merge_case_files" => call("POST", "/merge-cases", &args.to_string()),
        // Any other top-level key is one this dispatch would drop without a
        // word - a declaration under a near name (`edit`, `declarations`,
        // `repair`) never reaches the route, which would then only say
        // "edits" is missing.
        "save_autorun_script" if !others(args, &SAVE_SCRIPT_KEYS).is_empty() => Ok((
            400,
            format!(
                "`save_autorun_script` takes scripts, edits and dry_run - not {}: a repair's declarations go in \"edits\", beside \"scripts\"",
                others(args, &SAVE_SCRIPT_KEYS).join(", ")
            ),
        )),
        "save_autorun_script" => {
            // The bridge takes the bare array, so a caller that wrapped it
            // in {scripts: [...]} and one that sent the list directly both
            // work - the wrapper is a JSON-schema convenience, not a shape
            // the assistant should have to get right twice. Every sibling
            // tool on this server (transform_cases, validate_cases, ...)
            // takes its JSON payload as a STRING, so a caller that follows
            // that pattern here sends {"scripts": "[...]"} - a
            // Value::String, not a Value::Array. `.to_string()` on that
            // would re-quote and escape it into a JSON string literal
            // instead of forwarding the array text, so it is unwrapped
            // first. `edits` travels the same way, and when it is present
            // the body has to be the object shape that carries both.
            //
            // Built with `json!` rather than by pasting text together: a
            // `scripts` string that is not valid JSON would otherwise be
            // spliced in raw and turn the whole body into something the
            // route cannot even parse, so the real complaint ("this is
            // not a list of scripts") would be replaced by a syntax
            // error pointing at nothing.
            let value_of = |key: &str| match args.get(key) {
                Some(serde_json::Value::String(s)) => Some(
                    serde_json::from_str::<serde_json::Value>(s)
                        .unwrap_or_else(|_| serde_json::Value::String(s.clone())),
                ),
                Some(v) => Some(v.clone()),
                None => None,
            };
            // `"edits": null` declares nothing: the same as leaving it out.
            let edits = value_of("edits").filter(|e| !e.is_null());
            let body: Result<String, String> = match (value_of("scripts"), edits) {
                // The guide's whole body, { scripts, edits }, sent AS
                // `scripts` (an object or its text). Wrapping it again
                // would bury its scripts one level down, so it is the
                // body, with any `edits` sent beside it added to its own.
                // Its other keys stay, for the route to name.
                (Some(serde_json::Value::Object(bundle)), beside) if bundle.contains_key("scripts") => {
                    merge_bundle_edits(bundle, beside).map(|b| serde_json::Value::Object(b).to_string())
                }
                // Nothing to declare: the bare array, exactly as before.
                // An unparseable string is forwarded as it was written so
                // the route's own message names what is wrong with it.
                (Some(serde_json::Value::String(s)), None) => Ok(s),
                (Some(scripts), None) => Ok(scripts.to_string()),
                (Some(scripts), Some(edits)) => {
                    Ok(serde_json::json!({ "scripts": scripts, "edits": edits }).to_string())
                }
                (None, _) => Ok(args.to_string()),
            };
            match body {
                Ok(body) => match call("POST", "/autorun-script", &with_dry_run(body, args.get("dry_run"))) {
                    // A repair refused for its missing `edits` says what the
                    // call carried, so the next report is conclusive.
                    Ok((400, text)) if text.contains("\"edits\" is missing") => {
                        let carried: Vec<&str> = args
                            .as_object()
                            .map(|o| o.iter().filter(|(_, v)| !v.is_null()).map(|(k, _)| k.as_str()).collect())
                            .unwrap_or_default();
                        Ok((400, format!("{text} (This call carried: {}.)", carried.join(", "))))
                    }
                    other => other,
                },
                // Refused here, before anything reaches the app, in the
                // same shape as a refusal from the route.
                Err(refused) => Ok((400, refused)),
            }
        }
        "get_autorun_script" => {
            // A number, or a numeric string: anything else is forwarded as
            // written, so the route names what is wrong with it.
            let id = match &args["case_id"] {
                serde_json::Value::Number(n) => n.to_string(),
                serde_json::Value::String(s) => s.trim().to_string(),
                _ => String::new(),
            };
            call("GET", &format!("/autorun-script?case_id={}", urlencoding::encode(&id)), "")
        }
        "delete_autorun_script" => call("POST", "/autorun-script-delete", &args.to_string()),
        "get_autorun_network_wait" => call("GET", "/autorun-network-wait", ""),
        // The network tools: each route reads its own named fields out of
        // the body; a tool that chooses between routes says why in its
        // own function.
        "search_autorun_requests" => requests_call(args, call),
        "get_autorun_request" => request_part_call(args, call),
        "autorun_capture" => capture_call(args, call),
        "autorun_har" => har_call(args, call),
        "set_autorun_headers" => call("POST", "/autorun-headers", &args.to_string()),
        "autorun_cookies" => cookies_call(args, call),
        "get_autorun_page" => {
            let mut params: Vec<String> = Vec::new();
            if let Some(n) = args["limit"].as_u64() {
                params.push(format!("limit={n}"));
            }
            // A locator travels as its JSON text; a css string as itself.
            match &args["within"] {
                serde_json::Value::Null => {}
                serde_json::Value::String(s) => params.push(format!("within={}", urlencoding::encode(s))),
                other => params.push(format!("within={}", urlencoding::encode(&other.to_string()))),
            }
            // Forwarded as written, so the route names what is wrong with it.
            match &args["nth"] {
                serde_json::Value::Null => {}
                serde_json::Value::Number(n) => params.push(format!("nth={n}")),
                serde_json::Value::String(s) => params.push(format!("nth={}", urlencoding::encode(s))),
                other => params.push(format!("nth={}", urlencoding::encode(&other.to_string()))),
            }
            for key in ["query", "page"] {
                if let Some(s) = args[key].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    params.push(format!("{key}={}", urlencoding::encode(s)));
                }
            }
            let target = if params.is_empty() { "/autorun-page".to_string() } else { format!("/autorun-page?{}", params.join("&")) };
            call("GET", &target, "")
        }
        // The bridge reads one named field out of the body, so forwarding
        // the raw arguments object is structurally unable to drop it -
        // the same pattern as `check_spec_coverage`.
        "probe_autorun_locator" => probe_call(args, call),
        "try_autorun_action" => call("POST", "/autorun-try", &args.to_string()),
        "replay_autorun_to_step" => replay_call(args, call),
        // Discovery: each route reads its own named fields out of the body,
        // so the arguments object travels whole.
        "start_autorun_discovery" => call("POST", "/autorun-discover-start", &args.to_string()),
        "discover_autorun_actions" => discover_call(args, call),
        "save_autorun_area" => call("POST", "/autorun-discover-area", &args.to_string()),
        "end_autorun_discovery" => call("POST", "/autorun-discover-end", &args.to_string()),
        "start_autorun_recording" => call("POST", "/autorun-recording-start", &args.to_string()),
        "stop_autorun_recording" => call("POST", "/autorun-recording-stop", &args.to_string()),
        "reset_autorun_browser" => reset_call(args, call),
        // Components: each route reads its own named fields out of the body.
        "save_autorun_component" => component_call(args, call),
        "get_autorun_failures" => (|| -> Result<(u16, String), String> {
            let mut params: Vec<String> = vec![];
            match int_arg(&args, "case_id") {
                Ok(Some(id)) => params.push(format!("case_id={id}")),
                Ok(None) => {}
                Err(why) => return Ok((400, why)),
            }
            if let Some(id) = args["run_id"].as_str().filter(|s| !s.trim().is_empty()) {
                params.push(format!("run_id={}", urlencoding::encode(id.trim())));
            }
            let target = if params.is_empty() {
                "/autorun-failures".to_string()
            } else {
                format!("/autorun-failures?{}", params.join("&"))
            };
            call("GET", &target, "")
        })(),
        "record_quirk" => quirk_call(&with_inferred_from(args, &off), call),
        "record_validation_rule" => call("POST", "/autorun-validation-rule", &args.to_string()),
        "mark_autorun_suspected_defect" => call("POST", "/autorun-defect", &args.to_string()),
        "report_case_divergence" => call("POST", "/autorun-divergence", &args.to_string()),
        "rule_case_divergence" => call("POST", "/autorun-divergence-ruling", &args.to_string()),
        "clear_autorun_suspected_defect" => call("POST", "/autorun-defect-clear", &args.to_string()),
        "set_autorun_order" => call("POST", "/autorun-order", &args.to_string()),
        "propose_accounts" => call("POST", "/accounts-propose", &args.to_string()),
        "set_account_lookup" => call("POST", "/accounts-lookup-set", &args.to_string()),
        "list_environments" => call("GET", "/autorun-environments", ""),
        "switch_environment" => call("POST", "/autorun-environment-switch", &args.to_string()),
        "sync_account_passwords" => call("POST", "/accounts-sync", &args.to_string()),
        "search_database_logins" => call("POST", "/accounts-db-logins", &args.to_string()),
        "add_database_logins" => call("POST", "/accounts-db-add", &args.to_string()),
        "get_accounts" => call("GET", "/accounts", ""),
        "check_autorun_sign_in" => call("POST", "/autorun-check-sign-in", &args.to_string()),
        "inspect_sign_in_page" => call("POST", "/autorun-inspect-sign-in", &args.to_string()),
        "propose_sign_in_recipe" => call("POST", "/autorun-propose-sign-in", &args.to_string()),
        "save_test_file" => call("POST", "/test-file-save", &args.to_string()),
        "list_api_templates"
            if args["kind"].as_str() == Some("fixtures")
                && ["module", "search", "flow", "offset", "limit"].iter().any(|k| says(&args[*k])) =>
        {
            Ok((400, FIXTURES_TAKE_ID_OR_FULL.to_string()))
        }
        "list_api_templates" if args["kind"].as_str() != Some("fixtures") && says(&args["full"]) => {
            Ok((400, FULL_IS_FOR_FIXTURES.to_string()))
        }
        "list_api_templates" if args["kind"].as_str() == Some("fixtures") => {
            match args["id"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                Some(id) => call("GET", &format!("/api-template-fixtures?id={}", urlencoding::encode(id)), ""),
                None if args["full"].as_bool().unwrap_or(false) => call("GET", "/api-template-fixtures?full=true", ""),
                None => call("GET", "/api-template-fixtures", ""),
            }
        }
        // Any other `kind` is refused by name rather than read as templates.
        "list_api_templates" if !matches!(args.get("kind"), None | Some(serde_json::Value::Null)) && args["kind"].as_str() != Some("templates") => {
            Ok((400, LIST_KIND_REFUSED.to_string()))
        }
        "list_api_templates" => {
            // Text filters pass through percent-encoded. Offset and limit
            // may arrive as numbers or as numeric strings; anything else
            // given for them (a boolean, a list, a negative or fractional
            // number) is forwarded as written, so the route refuses it by
            // name rather than this dispatch quietly dropping it.
            let mut params: Vec<String> = vec![];
            // `flow: false` is not a flow id: it leaves the flows and the
            // Test files out of an answer in full.
            if args["flow"] == serde_json::json!(false) {
                params.push("with_flow=false".to_string());
            }
            for key in ["module", "search", "flow", "id", "offset", "limit"] {
                let paging = matches!(key, "offset" | "limit");
                let value = match &args[key] {
                    serde_json::Value::String(s) if !s.trim().is_empty() => s.trim().to_string(),
                    serde_json::Value::Number(n) => n.to_string(),
                    serde_json::Value::Null | serde_json::Value::String(_) => continue,
                    other if paging => other.to_string(),
                    _ => continue,
                };
                params.push(format!("{key}={}", urlencoding::encode(&value)));
            }
            let target = if params.is_empty() {
                "/api-templates".to_string()
            } else {
                format!("/api-templates?{}", params.join("&"))
            };
            call("GET", &target, "")
        }
        // The bridge reads its fields out of the body (a template or
        // values sent as a JSON string included), so the arguments object
        // travels whole - the same pattern as `check_spec_coverage`.
        "prove_api_template" => call("POST", "/api-template-prove", &args.to_string()),
        "run_api_template" => call("POST", "/api-template-run", &args.to_string()),
        "save_api_flow" => call("POST", "/api-template-flow-save", &args.to_string()),
        "get_api_flow_progress" => call("POST", "/api-template-flow-progress", &args.to_string()),
        // The bridge reads the fixture (or the id) out of the body, so the
        // arguments object travels whole.
        "save_api_fixture" => call("POST", "/api-template-fixture-save", &args.to_string()),
        "run_api_fixture" => call("POST", "/api-template-fixture-run", &args.to_string()),
        // The explore tools: each route reads its fields out of the body.
        "send_api_request" => call("POST", "/api-template-send", &args.to_string()),
        "undo_explore_creates" => call("POST", "/api-template-explore-undo", &args.to_string()),
        "record_explore_change" => call("POST", "/autorun-explore-change", &args.to_string()),
        "get_explore_changes" => call("POST", "/autorun-explore-changes", &args.to_string()),
        "get_kept_actions" => call("POST", "/autorun-kept-actions", &args.to_string()),
        "save_setup" => call("POST", "/autorun-setup-save", &args.to_string()),
        "list_setups" => call("POST", "/autorun-setups", &args.to_string()),
        "run_setup" => call("POST", "/autorun-setup-run", &args.to_string()),
        // Both bridge routes read their fields out of the body, so
        // forwarding the raw arguments object is structurally unable to
        // drop one - the same pattern as `check_spec_coverage`.
        "db_lookup" => call("POST", "/db-lookup", &args.to_string()),
        "db_query" => call("POST", "/db-query", &args.to_string()),
        "get_cycle_cleanup" => call("POST", "/seeder-cleanup", "{}"),
        "list_cleanup_cycles" => call("POST", "/seeder-cycles", "{}"),
        "delete_cleanup_cycle" => call("POST", "/seeder-cycle-drop", &args.to_string()),
        // The Crystal Reports routes read their fields out of the body, so
        // the arguments object travels whole, like the database tools'.
        // `create` makes a blank report first: the new route takes the path
        // and the summary fields side by side.
        "open_report" if ["title", "author", "comments"].iter().any(|k| says(&args[*k])) => {
            Ok((400, SUMMARY_GOES_IN_CREATE.to_string()))
        }
        "open_report" => match args.get("create") {
            None | Some(serde_json::Value::Null) | Some(serde_json::Value::Bool(false)) => {
                call("POST", "/crystal-open", &args.to_string())
            }
            Some(serde_json::Value::Bool(true)) => {
                call("POST", "/crystal-new", &serde_json::json!({ "path": args["path"] }).to_string())
            }
            Some(serde_json::Value::Object(summary)) => {
                let mut body = summary.clone();
                body.insert("path".to_string(), args["path"].clone());
                call("POST", "/crystal-new", &serde_json::Value::Object(body).to_string())
            }
            Some(_) => Ok((400, CREATE_REFUSED.to_string())),
        },
        "read_report" => call("POST", "/crystal-read", &args.to_string()),
        "edit_report" => call("POST", "/crystal-change", &args.to_string()),
        "compare_reports" => call("POST", "/crystal-compare", &args.to_string()),
        "check_report" => call("POST", "/crystal-check", &args.to_string()),
        "preview_report" => call("POST", "/crystal-preview", &args.to_string()),
        "preview_report_live" => call("POST", "/crystal-preview-live", &args.to_string()),
        "get_report_parameters" => call("POST", "/crystal-parameters", &args.to_string()),
        "find_in_report" => call("POST", "/crystal-find", &args.to_string()),
        "replace_in_report" => call("POST", "/crystal-replace", &args.to_string()),
        "optimize_cases" => {
            let entry = args["entry"].as_str().unwrap_or("");
            let mut params: Vec<String> = vec![];
            if !entry.is_empty() {
                params.push(format!("entry={}", urlencoding::encode(entry)));
            }
            if args["dry_run"].as_bool().unwrap_or(false) {
                params.push("dry_run=true".to_string());
            }
            // Only sent when explicitly false - the bridge defaults to
            // reordering, and an absent flag has to mean the same thing.
            if args["reorder"].as_bool() == Some(false) {
                params.push("reorder=false".to_string());
            }
            if args["trim_expected"].as_bool() == Some(false) {
                params.push("trim_expected=false".to_string());
            }
            // Round 7 §1: a large draft travels as a file path, like every
            // other tool in the family. Forwarded only when present, so
            // the route can refuse path+json as two sources rather than
            // silently preferring one.
            if let Some(p) = args["path"].as_str().filter(|p| !p.trim().is_empty()) {
                params.push(format!("path={}", urlencoding::encode(p)));
            }
            if args["in_place"].as_bool().unwrap_or(false) {
                params.push("in_place=true".to_string());
            }
            let target = if params.is_empty() {
                "/optimize".to_string()
            } else {
                format!("/optimize?{}", params.join("&"))
            };
            call("POST", &target, args["json"].as_str().unwrap_or(""))
        }
        "validate_cases" => {
            let target = match args["path"].as_str().filter(|p| !p.trim().is_empty()) {
                Some(p) => format!("/validate?path={}", urlencoding::encode(p)),
                None => "/validate".to_string(),
            };
            call("POST", &target, args["json"].as_str().unwrap_or(""))
        }
        "transform_cases" => {
            // The bridge takes one body, so the draft and the ops travel
            // together rather than as a query string. Keys are forwarded
            // only when PRESENT - the old shape hardcoded json+operations,
            // which is precisely how a passed `path` was silently dropped
            // and the result built from an empty inline draft (round 5
            // §10). Absent stays absent so the route can tell "not given"
            // from "given empty".
            let mut body = serde_json::Map::new();
            if let Some(j) = args["json"].as_str() {
                body.insert("test_cases".into(), serde_json::json!(j));
            }
            if let Some(p) = args["path"].as_str() {
                body.insert("path".into(), serde_json::json!(p));
            }
            if let Some(w) = args["in_place"].as_bool() {
                body.insert("in_place".into(), serde_json::json!(w));
            }
            body.insert("operations".into(), args["operations"].clone());
            call("POST", "/transform", &serde_json::Value::Object(body).to_string())
        }
        "get_tags" => {
            let target = match args["query"].as_str().filter(|f| !f.trim().is_empty()) {
                Some(f) => format!("/tags?query={}", urlencoding::encode(f)),
                None => "/tags".to_string(),
            };
            call("GET", &target, "")
        }
        "search_pbis" => {
            let q = args["query"].as_str().unwrap_or("");
            call("GET", &format!("/search-pbis?q={}", urlencoding::encode(q)), "")
        }
        "search_wiki" => {
            let q = args["query"].as_str().unwrap_or("");
            call("GET", &format!("/search-wiki?q={}", urlencoding::encode(q)), "")
        }
        "get_wiki_page" => {
            let wiki_id = args["wiki_id"].as_str().unwrap_or("");
            let path = args["path"].as_str().unwrap_or("");
            let mut target = format!(
                "/wiki-page?wiki={}&path={}",
                urlencoding::encode(wiki_id),
                urlencoding::encode(path)
            );
            if let Some(p) = args["project"].as_str().filter(|p| !p.trim().is_empty()) {
                target.push_str(&format!("&project={}", urlencoding::encode(p)));
            }
            call("GET", &target, "")
        }
        "get_skill" => {
            let name = args["name"].as_str().unwrap_or("");
            call("GET", &format!("/skills/get?name={}", urlencoding::encode(name)), "")
        }
        "skill_status" => {
            let feature = args["feature"].as_str().unwrap_or("");
            let mut target = format!("/skills/status?feature={}", urlencoding::encode(feature));
            if args["check_wiki"].as_bool() == Some(true) {
                target.push_str("&check_wiki=true");
            }
            call("GET", &target, "")
        }
        "skill_setup" => call("POST", "/skills/setup", &args.to_string()),
        "draw_journeys" => call("POST", "/skills/draw-journeys", &args.to_string()),
        "draw_test_design" => call("POST", "/skills/draw-test-design", &args.to_string()),
        "skill_publish" => call("POST", "/skills/publish", &args.to_string()),
        // Named `upload`, not `create`/`update`: the write-word fallback below would never refuse it.
        "skill_upload" => call("POST", "/skills/upload", &args.to_string()),
        "ask_user" => call("POST", "/skills/ask", &args.to_string()),
        "skill_sources" => call("POST", "/skills/sources", &args.to_string()),
        "skill_names" => call("POST", "/skills/names", &args.to_string()),
        "pairwise" => call("POST", "/skills/pairwise", &args.to_string()),
        "define_skill_page" => call("POST", "/skills/page-define", &args.to_string()),
        "list_skill_pages" => call("GET", "/skills/pages", ""),
        "remove_skill_page" => call("POST", "/skills/page-forget", &args.to_string()),
        // An unknown tool whose NAME says the assistant wanted to mutate
        // Azure DevOps gets the refusal sentence, not a bare "unknown" -
        // "unknown tool update_test_case" reads as a spelling problem and
        // invites another guess; the refusal ends the attempt and points
        // at the path that is allowed.
        other
            if ["create", "update", "delete", "edit", "remove", "submit"]
                .iter()
                .any(|w| other.to_ascii_lowercase().contains(w)) =>
        {
            Err(ToolError::WRITE_REFUSED_TAG.to_string())
        }
        other => Err(format!("{}{other}", ToolError::UNKNOWN_TOOL_TAG)),
    };
    let reached = outcome.is_ok();
    let result = match outcome {
        Ok((status, body)) if status < 400 => serde_json::json!({
            "content": [{ "type": "text", "text": body }],
        }),
        Ok((status, body)) => serde_json::json!({
            "isError": true,
            "content": [{ "type": "text", "text": format!("bridge returned {status}: {body}") }],
        }),
        // Each failure says what actually went wrong. Until the 2026-08
        // audit (P-8) every one of these - including a plain typo in the
        // tool name - was reported as "Could not reach Test Case Manager.
        // Start the app and sign in", sending an assistant off to debug a
        // healthy bridge instead of fixing its own call.
        Err(e) => serde_json::json!({
            "isError": true,
            "content": [{ "type": "text", "text": ToolError::message(&e) }],
        }),
    };
    (result, reached)
}

/// Why a tool call could not be answered.
///
/// The dispatch arms above all yield `Result<_, String>` (the bridge's own
/// error type), so the KIND travels as a short internal prefix that this
/// classifier strips. Until the 2026-08 audit (P-8) there was no kind at
/// all: every failure - including a plain typo in the tool name - was
/// reported as "Could not reach Test Case Manager. Start the app and sign
/// in", which sent assistants off to debug a healthy bridge.
struct ToolError;

impl ToolError {
    // U+0001 cannot occur in a tool name or a bridge error message, so a
    // tag can never be produced by accident.
    const UNKNOWN_TOOL_TAG: &'static str = "\u{1}unknown-tool\u{1}";
    const WRITE_REFUSED_TAG: &'static str = "\u{1}write-refused\u{1}";

    /// The user-facing sentence for one failed tool call.
    fn message(raw: &str) -> String {
        if let Some(name) = raw.strip_prefix(Self::UNKNOWN_TOOL_TAG) {
            return format!(
                "Unknown tool: {name}. Call tools/list for the tools this server offers."
            );
        }
        if raw == Self::WRITE_REFUSED_TAG {
            return crate::ai_bridge::WRITE_REFUSAL.to_string();
        }
        format!("Could not reach Test Case Manager ({raw}). Start the app and sign in, then retry.")
    }
}

/// `/tools` as the proxy uses it: the app's answer, or - when the app cannot
/// be reached or does not answer 200 - this machine's saved modules in the
/// same shape. An editor keeps the tool list it got when it connected, so
/// one started before the app must still see the modules the person has on
/// (the app writes them to `modules.json`; "Updates take nothing away").
/// With no saved file (`None`) the original reply stands and no module's
/// tools are offered. The saved set is mended by `tool_policy_from`.
pub fn tools_reply_or_saved(
    reply: Result<(u16, String), String>,
    saved: Option<(BTreeSet<Module>, bool)>,
) -> Result<(u16, String), String> {
    tools_reply_or_saved_simple(reply, saved, false)
}

/// `tools_reply_or_saved` that also knows whether the saved app settings have
/// Basic mode on: then the saved answer names the hidden tools too, so a
/// closed app does not list them.
pub fn tools_reply_or_saved_simple(
    reply: Result<(u16, String), String>,
    saved: Option<(BTreeSet<Module>, bool)>,
    simple: bool,
) -> Result<(u16, String), String> {
    match (&reply, saved) {
        (Ok((200, _)), _) | (_, None) => reply,
        (_, Some((on, unlocked))) => {
            let names: Vec<&str> = Module::ALL.into_iter().filter(|m| on.contains(m)).map(Module::key).collect();
            // `saved` marks this as the machine's saved answer, not the app's own:
            // a refusal worded by what the live app said must not use it.
            let mut answer = serde_json::json!({ "disabled": [], "modules": names, "unlocked": unlocked, "saved": true });
            if simple {
                answer["simple_hidden"] = serde_json::json!(crate::simple_view::SIMPLE_HIDDEN_TOOLS);
            }
            Ok((200, answer.to_string()))
        }
    }
}
