//! The `get_guide` tool: its topics, which are offered, when one is refused, and how an Auto Test guide or role
//! text is fetched through the bridge.

use std::collections::BTreeSet;
use crate::modules::Module;
use super::*;

/// The topics `get_guide` answers, in the order its description gives them.
pub const GUIDE_TOPICS: [&str; 7] =
    ["writing", "autorun", "api_templates", "reports", "playwright_skills", "playwright_repo", "seeder"];

/// The module a guide topic belongs to - the module its own guide tool had
/// before the four became `get_guide` - or None for Core's writing guide.
/// `Err` for a topic there is no guide for.
pub fn guide_topic_module(topic: &str) -> Result<Option<Module>, ()> {
    match topic {
        "writing" => Ok(None),
        "autorun" | "playwright_skills" | "playwright_repo" => Ok(Some(Module::AutoRun)),
        "api_templates" => Ok(Some(Module::ApiTemplates)),
        "reports" => Ok(Some(Module::CrystalReports)),
        "seeder" => Ok(Some(Module::Seeder)),
        _ => Err(()),
    }
}

/// The tools whose switch decides a topic's guide: the row its old guide
/// tool rode in, less the tools another switch decides (the quirk tool,
/// which two rows share, and the network tools). Empty for Core's writing
/// guide, which nothing switches off.
fn guide_row(topic: &str) -> Vec<&'static str> {
    use crate::ai_tools::{API_TEMPLATE_TOOLS, AUTORUN_TOOLS, CRYSTAL_TOOLS, NETWORK_TOOLS, SEEDER_TOOLS};
    let own = |tools: &'static [&'static str]| -> Vec<&'static str> {
        tools.iter().copied().filter(|t| *t != "record_quirk" && !NETWORK_TOOLS.contains(t)).collect()
    };
    match topic {
        "autorun" | "playwright_skills" | "playwright_repo" => own(AUTORUN_TOOLS),
        "api_templates" => own(API_TEMPLATE_TOOLS),
        "reports" => own(CRYSTAL_TOOLS),
        "seeder" => own(SEEDER_TOOLS),
        _ => Vec::new(),
    }
}

/// Whether `get_guide` offers `topic` while `off` is the disabled set as
/// applied (`tool_policy_from`): the writing guide always; another only
/// while its row's own tools are not all off - which a module that is off
/// makes them. Exactly when the topic's old guide tool was offered.
pub fn guide_offered(topic: &str, off: &[String]) -> bool {
    match topic {
        "writing" => true,
        _ => guide_row(topic).iter().any(|t| !off.iter().any(|o| o == t)),
    }
}

/// The topics `get_guide` offers while `off` is disabled, in order.
pub fn offered_topics(off: &[String]) -> Vec<&'static str> {
    GUIDE_TOPICS.into_iter().filter(|t| guide_offered(t, off)).collect()
}

/// What `get_guide`'s description says about each topic.
fn guide_sentence(topic: &str) -> &'static str {
    match topic {
        "writing" => "\"writing\": Test Case Manager import JSON - format rules, the org's allowed Module values, the workflow and the transform ops; call it first.",
        "autorun" => "\"autorun\": writing an Auto Test action script - the actions and checks, and which source decides what: locators come from the live app, every assertion from the case's own expected result, never from what the code does; read it before writing a script. Alone it answers the Quick rules, this project's live sections and every section title; `section` adds one section, `quick` only the Quick rules and live sections, `full` the whole guide. `role` gives one role's rules.",
        "playwright_skills" => "\"playwright_skills\": the team's Playwright repo's skills, read fresh from the repo set on the Playwright tab (you cannot open it; if the repo needs changing, ask the person. If the app is in Basic mode, ask the person to turn Basic mode off in Settings.): alone it lists them, `skill` gives one, with how its steps map onto Test Case Manager's tools.",
        "playwright_repo" => "\"playwright_repo\": the team's Playwright repo's own files, read fresh: alone its CLAUDE.md (long: in pages, `page` picks one; the first says how many there are), `file` one of its agent files or gen-test.md, the per-case rules /tcm:gen-tests follows.",
        "api_templates" => "\"api_templates\": building an API template - the format, placeholders and captures, the workflow, this project's account keys and sign-in origin; read it before your first prove_api_template.",
        "seeder" => "\"seeder\": getting the performance cycles a script or a discovery creates deleted afterwards - when to opt a script in, how to name the cycles, and what to call in a discovery; read it before you create a performance cycle.",
        "reports" => "\"reports\": working with Crystal Reports - the IR, units (twips), edit ops, the layout plan and the limits; read it before your first edit_report.",
        _ => "",
    }
}

/// `get_guide` as `tools/list` offers it: its `topic` enum and its
/// sentences name only the topics offered, and the autorun guide's own
/// arguments come only with that topic - a guide that is not there is not
/// described, as its old tool was not listed.
pub(super) fn guide_tool(off: &[String]) -> serde_json::Value {
    let topics = offered_topics(off);
    let mut description = String::from("The live guide for one job, by `topic`.");
    for t in &topics {
        description.push(' ');
        description.push_str(guide_sentence(t));
    }
    let mut props = serde_json::json!({
        "topic": { "type": "string", "enum": topics, "description": "Which guide." },
    });
    if topics.contains(&"autorun") {
        props["quick"] = serde_json::json!({ "type": "boolean", "description": "autorun only. true: only the Quick rules and the live sections - the active environment, this project's areas, areas to explore, components and quirks." });
        props["section"] = serde_json::json!({ "type": "string", "description": "autorun only. One section's title, e.g. \"Selectors\" or \"Saving it\" (case ignored): the Quick rules and that section. An unknown title answers the list of titles." });
        props["full"] = serde_json::json!({ "type": "boolean", "description": "autorun only. true: every section - over 100,000 characters; prefer `section`." });
        props["role"] = serde_json::json!({ "type": "string", "enum": ["writer", "healer", "case-rewriter", "auditor", "explorer"], "description": "autorun only. One role's rules, which hold whatever tools you have: writer (choosing what to script and writing it from the live app), healer (diagnosing and repairing a failed case), case-rewriter (changing a saved script or component, a repair or a rewritten case), auditor (checking saved scripts against their cases, reporting only) or explorer (doing a task in the live app with no test case, recording every change). With quick, section or full, the rules come first." });
    }
    if topics.contains(&"playwright_skills") {
        props["skill"] = serde_json::json!({ "type": "string", "description": "playwright_skills only. One skill's name, e.g. \"edit-spec\"; without it the skills are listed." });
    }
    if topics.contains(&"playwright_repo") {
        props["file"] = serde_json::json!({ "type": "string", "enum": crate::autorun::pw_rules::REPO_FILES, "description": "playwright_repo only. One of the repo's files; CLAUDE.md when not given." });
        props["page"] = serde_json::json!({ "type": "integer", "minimum": 1, "description": "playwright_repo only. Which page of a long file (CLAUDE.md), from 1; the first page says how many there are." });
    }
    serde_json::json!({ "name": "get_guide", "description": description, "inputSchema": schema(props, &["topic"]) })
}

/// Why `get_guide` cannot answer `topic`, or None when it can. No topic or
/// an unknown one names the topics offered. A topic not offered is refused
/// in the words its old guide tool was (`refusal_text`): its module off
/// names the module; its row switched off says so.
pub fn guide_refusal(topic: Option<&str>, off: &[String], on: &BTreeSet<Module>) -> Option<String> {
    guide_refusal_for(topic, off, on, crate::extras::unlocked())
}

/// `guide_refusal` with the unlock state passed in (see `refusal_text_for`).
pub fn guide_refusal_for(topic: Option<&str>, off: &[String], on: &BTreeSet<Module>, unlocked: bool) -> Option<String> {
    let topics = offered_topics(off).iter().map(|t| format!("\"{t}\"")).collect::<Vec<_>>().join(", ");
    let Some(topic) = topic.map(str::trim).filter(|t| !t.is_empty()) else {
        return Some(format!("get_guide needs a `topic`: one of {topics}."));
    };
    match guide_topic_module(topic) {
        Err(()) => Some(format!("There is no `{topic}` guide: `topic` is one of {topics}.")),
        Ok(Some(m)) if !on.contains(&m) => Some(format!("The `{topic}` guide is not available: {}.", m.off_sentence_for(unlocked).trim_end_matches('.'))),
        Ok(_) if !guide_offered(topic, off) => Some(format!(
            "The `{topic}` guide is switched off in Test Case Manager. \
             Turn it back on in the app's AI Bridge tab if you need it."
        )),
        Ok(_) => None,
    }
}

/// Said when `skill` comes with a topic other than playwright_skills, or
/// `file` or `page` with one other than playwright_repo.
pub const GUIDE_SKILL_FILE_ONLY: &str = "`skill` is for topic \"playwright_skills\" and `file` and `page` for topic \"playwright_repo\" only";

/// Said when `section`, `quick`, `full` or `role` comes with a topic other
/// than autorun: only that guide is long enough to be read in parts, and
/// only it has roles.
pub const GUIDE_PARTS_AUTORUN_ONLY: &str = "`section`, `quick`, `full` and `role` are for topic \"autorun\" only - send the other topics with `topic` alone";

/// A Playwright route, with `key` set to the trimmed value asked for when there is one.
pub(super) fn pw_route(path: &str, key: &str, value: &serde_json::Value) -> String {
    match value.as_str().map(str::trim).filter(|v| !v.is_empty()) {
        Some(v) => format!("{path}?{key}={}", urlencoding::encode(v)),
        None => path.to_string(),
    }
}

/// `/autorun-pw-repo`, with `file` and `page` set to the trimmed values asked for (a number or a string).
pub(super) fn pw_repo_route(file: &serde_json::Value, page: &serde_json::Value) -> String {
    let page = match page {
        serde_json::Value::Number(n) => Some(n.to_string()),
        other => other.as_str().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()),
    };
    let mut parts: Vec<String> = vec![];
    if let Some(f) = file.as_str().map(str::trim).filter(|f| !f.is_empty()) {
        parts.push(format!("file={}", urlencoding::encode(f)));
    }
    if let Some(p) = page {
        parts.push(format!("page={}", urlencoding::encode(&p)));
    }
    if parts.is_empty() {
        "/autorun-pw-repo".to_string()
    } else {
        format!("/autorun-pw-repo?{}", parts.join("&"))
    }
}

/// The autorun guide as `section`, `quick` and `full` ask for it.
pub(super) fn autorun_guide_call(args: &serde_json::Value, call: BridgeCall) -> Result<(u16, String), String> {
    match args["section"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
        Some(section) => call("GET", &format!("/autorun-guide?section={}", urlencoding::encode(section)), ""),
        None if args["quick"].as_bool().unwrap_or(false) => call("GET", "/autorun-guide?quick=true", ""),
        None if args["full"].as_bool().unwrap_or(false) => call("GET", "/autorun-guide", ""),
        // The whole guide is too long for one answer: the Quick rules,
        // the live sections and the section titles.
        None => call("GET", "/autorun-guide?overview=true", ""),
    }
}

/// A role's rules as the app gives them: only the app knows the Playwright repo that is set, so the
/// proxy asks it each time. When the app does not answer (an older app, or gone mid-session) the
/// shipped copy is used and its first line says the app did not answer.
pub fn role_text_via(role: crate::autorun::roles::Role, call: BridgeCall) -> String {
    let path = format!("/autorun-role?role={}", urlencoding::encode(role.key()));
    match call("GET", &path, "") {
        Ok((200, body)) => body,
        _ => role.shipped_text(crate::autorun::pw_rules::Why::NotRead),
    }
}

/// `get_guide` with a `role`: the role's rules, asked of the app. With `section`, `quick` or `full`
/// too, the rules come first and the guide's answer follows.
pub(super) fn role_guide(args: &serde_json::Value, call: BridgeCall) -> Result<(u16, String), String> {
    let asked = args["role"].as_str().unwrap_or_default();
    let Some(role) = crate::autorun::roles::Role::from_key(asked) else {
        return Ok((400, crate::autorun::roles::unknown_role(asked)));
    };
    if !["section", "quick", "full"].iter().any(|k| says(&args[*k])) {
        return Ok((200, role_text_via(role, call)));
    }
    let mut rest = args.clone();
    if let Some(o) = rest.as_object_mut() {
        o.remove("role");
    }
    match autorun_guide_call(&rest, call)? {
        (status, body) if status < 400 => Ok((status, format!("{}\n\n{}", role_text_via(role, call).trim_end(), body))),
        other => Ok(other),
    }
}

/// Whether an optional argument says anything: absent, null, false and ""
/// all say nothing.
pub(super) fn says(v: &serde_json::Value) -> bool {
    !matches!(v, serde_json::Value::Null | serde_json::Value::Bool(false)) && v.as_str() != Some("")
}
