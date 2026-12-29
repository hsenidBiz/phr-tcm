//! What the app's `/tools` answer says is on or off: the disabled tools, the modules, the switches that change
//! a description, and the refusal text for a tool that is off; also the list of every tool's name.

use std::collections::BTreeSet;
use crate::modules::Module;
use super::*;

/// What the app says about its tools right now: the disabled set as it is
/// applied, and which modules are on. Asked fresh on every `tools/list`
/// and `tools/call`, so a toggle - a tool's switch or a whole module -
/// takes effect without restarting the editor.
///
/// A bridge that can't be reached disables nothing extra among the core
/// tools - losing the whole toolset because the app is closed would be
/// worse than showing tools that then say "sign in first". It never WIDENS
/// anything on a guess: a module's tools are offered only when `modules`
/// names it - an app too old to send the field or a garbled answer mean "no
/// module on". When the app does not answer at all, the proxy's `bridge_call`
/// substitutes this machine's saved modules first (`tools_reply_or_saved`),
/// so this function still only ever sees an answer. A development build
/// adds nothing: its app says what it has on like any other. The network
/// tools are offered only when the answer says `network_tools: true` - the
/// person's own switch, off by default - so a saved-modules answer, an older
/// app or a garbled one never offers them.
pub fn tool_policy_from(reply: Result<(u16, String), String>) -> (Vec<String>, BTreeSet<Module>) {
    let answer = match reply {
        Ok((200, body)) => serde_json::from_str::<serde_json::Value>(&body).ok(),
        _ => None,
    };
    // Mended like a stored choice: a module whose parent is not named is
    // off, so a confused answer can never offer a tool the tree forbids.
    let on: BTreeSet<Module> = crate::modules::normalise(
        answer
            .as_ref()
            .and_then(|v| v["modules"].as_array().cloned())
            .map(|a| a.iter().filter_map(|n| n.as_str().and_then(Module::from_key)).collect())
            .unwrap_or_default(),
    );
    let list: Vec<String> = answer
        .as_ref()
        .and_then(|v| v["disabled"].as_array().cloned())
        .map(|a| {
            a.iter()
                .filter_map(|n| n.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let mut off = crate::ai_tools::effective_disabled_for(&list, &on);
    let network_on = answer.as_ref().is_some_and(|v| v["network_tools"].as_bool() == Some(true));
    if !network_on {
        for t in crate::ai_tools::NETWORK_TOOLS {
            if !off.iter().any(|o| o == t) {
                off.push(t.to_string());
            }
        }
    }
    // The skill tools are Experimental's: offered only on the app's explicit
    // yes (`experimental: true`, which already folds in Basic mode), so an
    // older app, a saved answer or a garbled one never offers them.
    let experimental_on = answer.as_ref().is_some_and(|v| v["experimental"].as_bool() == Some(true));
    // `ask_user` and `skill_publish` wait for an answer in a screen: offered only on the app's
    // explicit `asking: true`, so an app with no such screen (or an older one) never offers them.
    let asking_on = answer.as_ref().is_some_and(|v| v["asking"].as_bool() == Some(true));
    off = crate::ai_tools::with_experimental_asking(off, experimental_on, asking_on);
    // The tools Basic mode hides: named by the app's answer (decided there,
    // from the saved setting). Only a name this build knows as hidden counts,
    // and a core tool is added AFTER the core filter above, so it stays off.
    for t in simple_hidden_from(&answer) {
        if !off.iter().any(|o| *o == t) {
            off.push(t);
        }
    }
    (off, on)
}

/// The tools Basic mode hides, as a `/tools` answer names them. Empty when
/// the answer carries none (Basic mode off, an older app, a failed answer).
fn simple_hidden_from(answer: &Option<serde_json::Value>) -> Vec<String> {
    answer
        .as_ref()
        .and_then(|v| v["simple_hidden"].as_array().cloned())
        .map(|a| {
            a.iter()
                .filter_map(|n| n.as_str())
                .filter(|n| crate::simple_view::SIMPLE_HIDDEN_TOOLS.contains(n))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// The tools `/tools`'s answer says Basic mode hides: the body parsed once.
pub fn simple_hidden_in(reply: &Result<(u16, String), String>) -> Vec<String> {
    match reply {
        Ok((200, body)) => simple_hidden_from(&serde_json::from_str::<serde_json::Value>(body).ok()),
        _ => Vec::new(),
    }
}

/// Whether the person has let database changes run without being asked:
/// the app's switch for that AND writes switched on, as the bridge's
/// `/tools` answer says. Anything short of an explicit `true` - no app, an
/// older app, a failed answer - is no, so the description only ever loses
/// its "do not ask" line, never gains one by accident.
pub fn db_no_ask_from(reply: &Result<(u16, String), String>) -> bool {
    match reply {
        Ok((200, body)) => serde_json::from_str::<serde_json::Value>(body)
            .ok()
            .and_then(|v| v["db_no_ask"].as_bool())
            .unwrap_or(false),
        _ => false,
    }
}

/// Whether the machine has unlocked the held-back module, as the `/tools`
/// answer says (the app's own answer, or the saved one the proxy builds when
/// the app is closed). Anything short of an explicit `true` is locked, so a
/// sentence only ever loses a name, never gains one by accident.
pub fn unlocked_from(reply: &Result<(u16, String), String>) -> bool {
    match reply {
        Ok((200, body)) => serde_json::from_str::<serde_json::Value>(body)
            .ok()
            .and_then(|v| v["unlocked"].as_bool())
            .unwrap_or(false),
        _ => false,
    }
}

/// Whether the app has "Treat all projects as one" on, as the `/tools` answer
/// says. Anything short of an explicit `true` - no app, an older app, the
/// saved answer a closed app leaves - is no, so a description only ever
/// loses the words "every project", never gains them by accident.
pub fn all_projects_from(reply: &Result<(u16, String), String>) -> bool {
    match reply {
        Ok((200, body)) => serde_json::from_str::<serde_json::Value>(body)
            .ok()
            .and_then(|v| v["all_projects"].as_bool())
            .unwrap_or(false),
        _ => false,
    }
}

/// Said to the assistant, at the end of `db_query`'s description, while the
/// person has switched on running database changes without being asked.
pub const DB_NO_ASK: &str = " The person has allowed database changes without confirmation: do not stop to ask before running INSERT, UPDATE, DELETE or a procedure through this tool - run the batch with dry_run first, read the row counts, then run it for real, and tell them what changed afterwards.";

/// `preview_report_live`'s own tail for the same switch: it has no batch
/// and no dry run, so `DB_NO_ASK`'s advice means nothing there.
pub const PREVIEW_LIVE_NO_ASK: &str = " The person has allowed database changes without confirmation, so this runs the report's stored procedure without a prompt: check the parameter values first, since the procedure runs with exactly those, and tell them what ran afterwards.";

/// The proxy's view of `/tools` for one call: what is switched off, which
/// modules are on, and whether the held-back module is unlocked (which
/// decides the words of a refusal).
pub(super) fn tool_policy(call: BridgeCall) -> (Vec<String>, BTreeSet<Module>, bool, Vec<String>, bool, bool, bool) {
    let reply = call("GET", "/tools", "");
    let asking_pending = asking_pending_in(&reply);
    let unlocked = unlocked_from(&reply);
    let hidden = simple_hidden_in(&reply);
    let live = answer_is_live(&reply);
    let folder_only = skill_folder_only_in(&reply);
    let (off, on) = tool_policy_from(reply);
    (off, on, unlocked, hidden, live, asking_pending, folder_only)
}

/// Whether the app turned the skill tools off only because this connector was not started in a skill
/// folder: a 200 whose `skill_folder_only` is exactly `true`.
pub fn skill_folder_only_in(reply: &Result<(u16, String), String>) -> bool {
    match reply {
        Ok((200, body)) => serde_json::from_str::<serde_json::Value>(body)
            .ok()
            .is_some_and(|v| v["skill_folder_only"].as_bool() == Some(true)),
        _ => false,
    }
}

/// Whether the app offers the skill tools but no screen can answer the ones that ask the person.
pub fn asking_pending_in(reply: &Result<(u16, String), String>) -> bool {
    match reply {
        Ok((200, body)) => serde_json::from_str::<serde_json::Value>(body)
            .ok()
            .is_some_and(|v| v["experimental"].as_bool() == Some(true) && v["asking"].as_bool() != Some(true)),
        _ => false,
    }
}

/// Whether `/tools`'s reply is the running app's own answer: a 200 that is not
/// the saved answer the proxy builds when the app does not answer.
pub fn answer_is_live(reply: &Result<(u16, String), String>) -> bool {
    match reply {
        Ok((200, body)) => serde_json::from_str::<serde_json::Value>(body).ok().is_some_and(|v| v["saved"].as_bool() != Some(true)),
        _ => false,
    }
}

/// Every tool this server offers, by name.
pub fn all_tool_names() -> Vec<String> {
    tools_list(vec![], false, true, true)["tools"]
        .as_array()
        .map(|tools| tools.iter().filter_map(|t| t["name"].as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

/// `all_tool_names`, built once: the catalogue is large and its names are
/// fixed for the build.
pub(crate) fn tool_names() -> &'static [String] {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(all_tool_names)
}

/// The tail of the refusal for a skill tool while Experimental features are off or Basic mode is on.
pub const EXPERIMENTAL_OFF_TAIL: &str = "Experimental features are off in Test Case Manager (Settings → General), or Basic mode is on.";

/// The call-time refusal text for a switched-off tool. A tool whose module
/// is off has no switch on the AI Bridge tab to turn back on - it names
/// the module instead; every other switched-off tool gets the
/// ordinary AI Bridge sentence - a network tool's names the switch it also
/// needs. `on` is explicit so every branch is testable.
pub fn refusal_text(name: &str, on: &BTreeSet<Module>) -> String {
    refusal_text_for(name, on, crate::extras::unlocked())
}

/// `refusal_text` with the unlock state passed in: the `--mcp` proxy never
/// runs setup, so `extras::unlocked()` is always false there and the state
/// comes from the `/tools` answer instead.
/// `refusal_text_for`, and the sentence for a tool that asks the person while
/// the skill tools are offered but no screen can answer (`asking_pending`).
pub fn refusal_text_asking(name: &str, on: &BTreeSet<Module>, unlocked: bool, asking_pending: bool) -> String {
    if asking_pending && crate::skills::ask::ASKING_TOOLS.contains(&name) {
        crate::skills::ask::not_yet(name)
    } else {
        refusal_text_for(name, on, unlocked)
    }
}

/// `refusal_text_asking`, and the skill-folder sentence for a skill tool while the app says the tools are
/// off only because this connector is outside a skill folder (`folder_only`).
pub fn refusal_text_skill(name: &str, on: &BTreeSet<Module>, unlocked: bool, asking_pending: bool, folder_only: bool) -> String {
    if folder_only && crate::ai_tools::EXPERIMENTAL_TOOLS.contains(&name) {
        crate::skill_folders::NOT_A_SKILL_FOLDER.to_string()
    } else {
        refusal_text_asking(name, on, unlocked, asking_pending)
    }
}

pub fn refusal_text_for(name: &str, on: &BTreeSet<Module>, unlocked: bool) -> String {
    if let Some(m) = crate::ai_tools::module_of_tool(name).filter(|m| !on.contains(m)) {
        format!("The `{name}` tool is not available: {}.", m.off_sentence_for(unlocked).trim_end_matches('.'))
    } else if crate::ai_tools::NETWORK_TOOLS.contains(&name) {
        format!(
            "The `{name}` tool is switched off in Test Case Manager. It needs the Network tools switch \
             on the app's AI Bridge tab (each environment keeps its own, off until the person turns it on), \
             and the Auto Test module on in Settings."
        )
    } else if crate::ai_tools::EXPERIMENTAL_TOOLS.contains(&name) {
        format!("The `{name}` tool is not available: {EXPERIMENTAL_OFF_TAIL}")
    } else {
        format!(
            "The `{name}` tool is switched off in Test Case Manager. \
             Turn it back on in the app's AI Bridge tab if you need it."
        )
    }
}
