//! The skill tools' catalogue entries, built apart from the main list (`tools_list`): that literal is
//! already as large as the macro recursion limit allows. They are Experimental features' own, so the
//! proxy hides them unless the app says they are offered (`ai_tools::EXPERIMENTAL_TOOLS`).

use super::catalogue::schema;

pub(super) fn skill_tool_entries() -> Vec<serde_json::Value> {
    serde_json::json!([
        {
            "name": "get_skill",
            "description": "Read one installed skill by name: its text, with a short preamble that says which Test Case Manager tool stands for each tool the skill names. The skill is instructions to read, never a program to run.",
            "inputSchema": schema(serde_json::json!({
                "name": { "type": "string", "description": "The skill's name, as the installed list shows it." },
            }), &["name"]),
        },
        {
            "name": "skill_setup",
            "description": "Set up a feature's workspace record for a skill run: where its notes and drawings live. Give a wiki page or a feature name; prefer says whether the wiki's copy or the local one wins when both exist. Writes only the workspace folder on this machine.",
            "inputSchema": schema(serde_json::json!({
                "wiki_page": { "type": "string", "description": "A wiki page URL or path to start the feature from." },
                "wiki": { "type": "string", "description": "The wiki's id or name, when the page is a path." },
                "feature": { "type": "string", "description": "The feature's name, when there is no wiki page." },
                "prefer": { "type": "string", "enum": ["wiki", "local"], "description": "Which copy wins when both exist." },
                "requirement": { "type": "array", "items": { "type": "string" }, "description": "Pages to take as requirement documents, with the pages under them. A path under the feature page, or a full page path. Saved for later setups." },
                "solution": { "type": "array", "items": { "type": "string" }, "description": "Pages to take as solution documents, with the pages under them. Saved for later setups." },
                "leave_out": { "type": "array", "items": { "type": "string" }, "description": "Pages to leave out, with the pages under them. Saved for later setups." },
                "no_upload": { "type": "boolean", "description": "true: turn uploads off, so the workspace is local only (nothing is published or sent to the queue). Not with upload." },
                "upload": { "type": "boolean", "description": "true: turn uploads back on in a local-only workspace. Not with no_upload." },
            }), &[]),
        },
        {
            "name": "skill_status",
            "description": "Say where a feature stands in a skill run: which files exist in its workspace and what is left to do. With check_wiki, also compares them with the wiki's copy. Reads only.",
            "inputSchema": schema(serde_json::json!({
                "feature": { "type": "string", "description": "The feature's name." },
                "check_wiki": { "type": "boolean", "description": "true: also compare with the wiki's pages (default false)." },
            }), &["feature"]),
        },
        {
            "name": "draw_journeys",
            "description": "Draw the feature's user journeys from its layout into the workspace. Pass the layout as json, or leave json out to use the workspace's own file; for a large layout, write it to the workspace file and call without json. Each node's kind is one of `human` (a user action, drawn as User input), `system` (a system response, drawn as Process), `decision` (a question with labelled branches, drawn as a diamond), `outcome` (a successful end), `stop` (an end the system does not accept, drawn red as Not accepted) or `question` (an end at an open question; it needs its question number or numbers in `q`). Writes only the workspace folder.",
            "inputSchema": schema(serde_json::json!({
                "feature": { "type": "string", "description": "The feature's name." },
                "json": { "type": "string", "description": "The layout as JSON text. Leave out to use the workspace file." },
            }), &["feature"]),
        },
        {
            "name": "draw_test_design",
            "description": "Draw the feature's test design from its layout into the workspace, optionally as pages too. Pass the layout as json, or leave json out to use the workspace's own file; for a large layout, write it to the workspace file and call without json. Shared steps can be written once under a top-level \"blocks\" object and used in a case's steps as {\"use\": \"NAME\"}, with an optional \"expect\" that replaces the last step's expected result; there is no need to write a script to repeat steps. Writes only the workspace folder.",
            "inputSchema": schema(serde_json::json!({
                "feature": { "type": "string", "description": "The feature's name." },
                "json": { "type": "string", "description": "The layout as JSON text. Leave out to use the workspace file." },
                "pages": { "type": "boolean", "description": "true: also write the page files in the workspace (default true)." },
            }), &["feature"]),
        },
        {
            "name": "skill_publish",
            "description": "Publish a feature's analysis or test design to the wiki, under its Test Analysis or Test Design page, with an optional task to comment on. Shows the person a dry run in Test Case Manager and writes to the wiki only after their yes there; the task comment is also posted only after that yes. Never ask for that yes in the chat.",
            "inputSchema": schema(serde_json::json!({
                "feature": { "type": "string", "description": "The feature's name." },
                "stage": { "type": "string", "enum": ["analysis", "design"], "description": "Which stage to publish." },
                "task": { "type": "integer", "description": "A task's id to leave a comment on." },
            }), &["feature", "stage"]),
        },
        {
            "name": "skill_upload",
            "description": "Take a feature's designed test cases to a PBI. Puts the cases into the selected PBI's queue in Test Case Manager; the person reviews and uploads them there. Call again after they uploaded to get the ADO ids. pbi is optional: without it, the PBI is the one recorded for the feature or the PBI under the feature's work item. A pbi that is not the feature's is refused.",
            "inputSchema": schema(serde_json::json!({
                "feature": { "type": "string", "description": "The feature's name." },
                "pbi": { "type": "integer", "description": "The PBI's id. Leave it out to use the feature's own PBI." },
                "module": { "type": "string", "description": "The module to set on the cases." },
            }), &["feature"]),
        },
        {
            "name": "ask_user",
            "description": "Ask the person to review files or confirm something, in Test Case Manager rather than the chat. Waits up to 4 minutes for the person's answer in Test Case Manager.",
            "inputSchema": schema(serde_json::json!({
                "kind": { "type": "string", "enum": ["review", "confirm"], "description": "review: they look at the files and answer; confirm: a yes or no." },
                "title": { "type": "string", "description": "A short title for the question." },
                "text": { "type": "string", "description": "What is being asked (up to 20,000 characters)." },
                "files": { "type": "array", "items": { "type": "string" }, "description": "Workspace files to show for a review. They need feature, and each must be inside that workspace." },
                "feature": { "type": "string", "description": "The feature the question belongs to." },
            }), &["kind", "title"]),
        },
        {
            "name": "skill_sources",
            "description": "Records the code folder and knowledge source the run used, as text in the workspace record; never opens them.",
            "inputSchema": schema(serde_json::json!({
                "feature": { "type": "string", "description": "The feature's name." },
                "code": { "type": "string", "description": "The code folder the run read." },
                "knowledge": { "type": "string", "description": "The knowledge source the run read." },
            }), &["feature"]),
        },
        {
            "name": "skill_names",
            "description": "Read or set the Module, Feature and Area names the workspace keeps. An empty value clears one. Give none to read them.",
            "inputSchema": schema(serde_json::json!({
                "feature": { "type": "string", "description": "The workspace's folder name." },
                "module": { "type": "string", "description": "The Module the test cases belong to." },
                "feature_name": { "type": "string", "description": "The Feature these test cases belong to." },
                "area": { "type": "string", "description": "The Area the test cases belong to." },
            }), &["feature"]),
        },
        {
            "name": "pairwise",
            "description": "Works out a pairwise set of value combinations; computes only, writes nothing.",
            "inputSchema": schema(serde_json::json!({
                "parameters": { "type": "array", "items": { "type": "string" }, "description": "Each parameter as \"Name=value,value\"." },
            }), &["parameters"]),
        },
        {
            "name": "define_skill_page",
            "description": "Build or replace an Experimental preview page that shows how a skill would look inside TCM, from TCM's own blocks. Give `spec`: { schema: 1, id (lowercase letters, digits, hyphens), title, skill, summary?, sections: 1 to 20 of { block, title?, source } }. block is one of document_viewer, file_picker, diagram_area, case_list, question_list, stage_table, review_panel, confirm_dialog, markdown. source is { kind: \"workspace_file\", feature, path } (a file the skill writes in its TCM workspace, read when the page is opened), { kind: \"tool_result\", tool, result } (a TCM tool's answer you already have, shown as received), or { kind: \"stand_in\", value } (invented sample data, labelled as such). review_panel and confirm_dialog take stand_in or tool_result only. Data shapes: document_viewer and markdown are markdown text; file_picker a list of file names; diagram_area SVG (no script, foreignObject, event attributes or outside links); case_list a list of { title, priority?, tags?, preconditions?, steps?: [{ action, expected? }] }; question_list [{ question, answer? }]; stage_table [{ stage, state, note? }]; review_panel { prompt, items? }; confirm_dialog { question, detail? }. At most 48 KB per spec (put long text and drawings in workspace files) and 50 pages. A page only shows data: it runs nothing, and its review and confirm answers stay in TCM. A refusal lists every error: fix them all and send the whole spec again. The same id replaces a page.",
            "inputSchema": schema(serde_json::json!({ "spec": { "type": "object", "description": "The page spec described above." } }), &["spec"]),
        },
        {
            "name": "list_skill_pages",
            "description": "The Experimental preview pages TCM holds: id, title, skill, number of sections, when each was defined, and a problem if one no longer matches the page format.",
            "inputSchema": schema(serde_json::json!({}), &[]),
        },
        {
            "name": "remove_skill_page",
            "description": "Remove one Experimental preview page by id (list_skill_pages lists them). Only the preview goes; no skill or workspace file is touched.",
            "inputSchema": schema(serde_json::json!({ "id": { "type": "string", "description": "The page's id." } }), &["id"]),
        },
    ])
    .as_array()
    .cloned()
    .unwrap_or_default()
}
