//! The environment tools' catalogue entries, built apart from the main list:
//! that literal is already as large as the macro recursion limit allows.

use super::catalogue::schema;

pub(super) fn environment_tool_entries() -> Vec<serde_json::Value> {
    serde_json::json!([
        {
            "name": "list_environments",
            "description": "List the environments set up in Test Case Manager: each one's name, whether it is the active one, whether it is marked Test environment, and whether you can switch to it. Also says whether the person lets assistants switch at all. Addresses, databases and accounts are not included.",
            "inputSchema": schema(serde_json::json!({}), &[]),
        },
        {
            "name": "switch_environment",
            "description": "Switch Test Case Manager to another environment marked Test environment, by name (list_environments). It moves the person's whole app and every other assistant connected to it, so do it only when the job needs it, and say in the chat that you are switching and why. Finish and close your own browser first (end_autorun_discovery). It is refused while something records, runs or holds a browser, while another assistant is working, while the person has unsaved work open in TCM, and when the person has turned switching off. The new environment's own settings and switches apply, so a tool may be on in one and off in another. It cannot create, edit or delete an environment.",
            "inputSchema": schema(serde_json::json!({
                "name": { "type": "string", "description": "The environment's name, as list_environments gives it." },
            }), &["name"]),
        },
    ])
    .as_array()
    .cloned()
    .unwrap_or_default()
}
