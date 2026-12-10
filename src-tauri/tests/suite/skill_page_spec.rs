use serde_json::{json, Value};
use v2_lib::skills::page_data::{BlockData, BlockKind};
use v2_lib::skills::page_spec::{
    is_slug, is_workspace_path, refusal_text, validate, validate_body, PageSource, MAX_SPEC_BYTES,
    REFUSED_HEADER,
};
use v2_lib::skills::tcm_map::KNOWN_TOOLS;

fn full() -> Value {
    json!({
        "schema": 1,
        "id": "phx-test-design-preview",
        "title": "Test design, inside TCM",
        "skill": "phx-test-design",
        "summary": "optional",
        "sections": [
            { "block": "document_viewer", "title": "Requirement", "source": { "kind": "workspace_file", "feature": "leave-carry-forward", "path": "requirement.md" } },
            { "block": "stage_table", "source": { "kind": "tool_result", "tool": "skill_status", "result": [ { "stage": "analysis", "state": "drafted" } ] } },
            { "block": "confirm_dialog", "title": "Publish?", "source": { "kind": "stand_in", "value": { "question": "Publish the analysis to the wiki?", "detail": "Two pages and one attachment." } } }
        ]
    })
}

fn one_section(block: &str, source: Value) -> Value {
    let mut spec = full();
    spec["sections"] = json!([{ "block": block, "source": source }]);
    spec
}

fn ws(block: &str, feature: &str, path: &str) -> Vec<String> {
    validate(&one_section(
        block,
        json!({ "kind": "workspace_file", "feature": feature, "path": path }),
    ))
    .err()
    .unwrap_or_default()
}

#[test]
fn a_full_spec_validates() {
    let page = validate(&full()).unwrap();
    assert_eq!(page.id, "phx-test-design-preview");
    assert_eq!(page.skill, "phx-test-design");
    assert_eq!(page.summary.as_deref(), Some("optional"));
    assert_eq!(page.sections.len(), 3);
    assert_eq!(page.sections[0].block, BlockKind::DocumentViewer);
    assert_eq!(page.sections[0].title.as_deref(), Some("Requirement"));
    assert_eq!(
        page.sections[0].source,
        PageSource::WorkspaceFile {
            feature: "leave-carry-forward".into(),
            path: "requirement.md".into()
        }
    );
    assert!(matches!(
        &page.sections[1].source,
        PageSource::ToolResult { tool, data: BlockData::StageTable { stages } }
            if tool == "skill_status" && stages.len() == 1
    ));
    assert!(matches!(
        &page.sections[2].source,
        PageSource::StandIn { data: BlockData::ConfirmDialog { .. } }
    ));
}

#[test]
fn every_error_is_reported_at_once_with_its_field() {
    let spec = json!({
        "schema": 2, "id": "Bad Id", "title": "", "skill": "x",
        "sections": [
            { "block": "chart", "source": { "kind": "stand_in", "value": 1 } },
            { "block": "markdown", "source": { "kind": "url" } }
        ],
        "colour": "red"
    });
    assert_eq!(
        validate(&spec).unwrap_err(),
        vec![
            "schema: must be 1".to_string(),
            "id: \"Bad Id\" is not lowercase letters, digits and hyphens (1 to 64, starting with a letter or digit)".into(),
            "title: required, 1 to 120 characters".into(),
            "spec: unknown field \"colour\"".into(),
            "sections[0].block: \"chart\" is not a block - use one of document_viewer, file_picker, diagram_area, case_list, question_list, stage_table, review_panel, confirm_dialog, markdown".into(),
            "sections[1].source.kind: \"url\" is not a source - use workspace_file, tool_result or stand_in".into(),
        ]
    );
}

#[test]
fn top_level_fields_have_their_messages() {
    let mut spec = full();
    spec["id"] = Value::Null;
    spec["skill"] = json!("Bad/Name");
    spec["summary"] = json!("x".repeat(501));
    spec["sections"][0]["title"] = json!("");
    spec["sections"][0]["extra"] = json!(1);
    spec["sections"][1]["source"]["extra"] = json!(1);
    assert_eq!(
        validate(&spec).unwrap_err(),
        vec![
            "id: required - lowercase letters, digits and hyphens, 1 to 64 characters, starting with a letter or digit".to_string(),
            "skill: \"Bad/Name\" is not a plain folder name".into(),
            "summary: at most 500 characters".into(),
            "sections[0].title: 1 to 80 characters".into(),
            "sections[0]: unknown field \"extra\"".into(),
            "sections[1].source: unknown field \"extra\"".into(),
        ]
    );
    let mut spec = full();
    spec.as_object_mut().unwrap().remove("skill");
    assert_eq!(
        validate(&spec).unwrap_err(),
        vec!["skill: required - the skill's folder name, at most 64 characters".to_string()]
    );
    // Ruling 12: a local-folder skill with capitals is fine.
    let mut spec = full();
    spec["skill"] = json!("My Skill");
    assert!(validate(&spec).is_ok());
}

#[test]
fn workspace_path_rules_are_checked_at_define_time() {
    let bad = "sections[0].source.path: a relative path inside the feature's workspace, with / between parts and no . or ..";
    for p in ["../x.svg", "/x.svg", "C:/x.svg", "a\\b.svg", "a//b.svg", "./a.svg", "\\\\srv\\s\\a.svg"] {
        assert_eq!(ws("diagram_area", "leave-carry-forward", p), vec![bad.to_string()], "{p}");
    }
    assert_eq!(
        ws("diagram_area", "leave-carry-forward", "analysis/journeys.png"),
        vec!["sections[0].source.path: a diagram_area reads .svg".to_string()]
    );
    assert_eq!(
        ws("document_viewer", "f", "a.json"),
        vec!["sections[0].source.path: a document_viewer reads .md or .txt".to_string()]
    );
    assert!(ws("file_picker", "leave-carry-forward", "").is_empty());
    assert!(ws("file_picker", "leave-carry-forward", "analysis").is_empty());
    assert!(!ws("diagram_area", "leave-carry-forward", "").is_empty());
    assert_eq!(
        ws("confirm_dialog", "leave-carry-forward", "x.md"),
        vec!["sections[0].source: a confirm_dialog holds its own question - give it as stand_in or tool_result, not workspace_file".to_string()]
    );
    for f in ["leave--carry", "Leave"] {
        assert_eq!(
            ws("diagram_area", f, "a.svg"),
            vec!["sections[0].source.feature: the feature's workspace name, lowercase letters, digits and hyphens".to_string()],
            "{f}"
        );
    }
}

#[test]
fn tool_results_name_a_known_tool() {
    let spec = one_section("stage_table", json!({ "kind": "tool_result", "tool": "rm_rf", "result": "no" }));
    assert_eq!(
        validate(&spec).unwrap_err(),
        vec![
            format!(
                "sections[0].source.tool: \"rm_rf\" is not a TCM tool - use one of {}",
                KNOWN_TOOLS.join(", ")
            ),
            "sections[0].source.result: a stage_table is a list of { stage, state, note }".to_string(),
        ]
    );
    let spec = one_section("stage_table", json!({ "kind": "stand_in", "value": 3 }));
    assert_eq!(
        validate(&spec).unwrap_err(),
        vec!["sections[0].source.value: a stage_table is a list of { stage, state, note }".to_string()]
    );
}

#[test]
fn size_and_count_limits() {
    let mut spec = full();
    let one = spec["sections"][0].clone();
    spec["sections"] = Value::Array(vec![one.clone(); 21]);
    assert_eq!(validate(&spec).unwrap_err(), vec!["sections: give 1 to 20 sections".to_string()]);
    spec["sections"] = json!([]);
    assert_eq!(validate(&spec).unwrap_err(), vec!["sections: give 1 to 20 sections".to_string()]);

    let mut spec = full();
    spec["sections"][2]["source"]["value"]["detail"] = json!("y".repeat(MAX_SPEC_BYTES));
    spec["id"] = json!("Bad Id");
    let n = serde_json::to_string(&spec).unwrap().len();
    assert_eq!(
        validate(&spec).unwrap_err(),
        vec![format!("spec: {n} bytes - a page is at most 49152 bytes; put long text in workspace files")]
    );
}

#[test]
fn a_proposed_manifest_is_refused_as_unknown() {
    let mut spec = full();
    spec["proposed_manifest"] = json!({ "schema": 1 });
    assert_eq!(
        validate(&spec).unwrap_err(),
        vec!["spec: unknown field \"proposed_manifest\"".to_string()]
    );
}

#[test]
fn body_accepts_object_or_string() {
    let spec = full();
    let as_object = json!({ "spec": spec }).to_string();
    let as_string = json!({ "spec": spec.to_string() }).to_string();
    for body in [as_object, as_string] {
        let (page, raw) = validate_body(&body).unwrap();
        assert_eq!(page.id, "phx-test-design-preview");
        assert_eq!(raw, spec);
    }
    assert_eq!(
        validate_body("nope").unwrap_err(),
        vec!["spec: not readable JSON - send one JSON object".to_string()]
    );
    assert_eq!(
        validate_body(r#"{"spec":"nope"}"#).unwrap_err(),
        vec!["spec: not readable JSON - send one JSON object".to_string()]
    );
    assert_eq!(
        validate_body(r#"{"spec":[1]}"#).unwrap_err(),
        vec!["spec: must be a JSON object".to_string()]
    );
}

#[test]
fn slugs_and_workspace_paths() {
    assert!(is_slug("a") && is_slug("a-b-9") && is_slug(&"a".repeat(64)));
    assert!(!is_slug("") && !is_slug("-a") && !is_slug("A") && !is_slug("a b") && !is_slug(&"a".repeat(65)));
    assert!(is_workspace_path("a/b.md") && !is_workspace_path("a/../b") && !is_workspace_path(&"a".repeat(257)));
}

#[test]
fn refusal_text_lists_each_error() {
    assert_eq!(
        refusal_text(&["a".to_string(), "b".to_string()]),
        format!("{REFUSED_HEADER}\n- a\n- b")
    );
}

#[test]
fn a_source_carries_only_its_own_kind_fields() {
    let spec = one_section(
        "markdown",
        json!({ "kind": "stand_in", "value": "hi", "path": "a.md" }),
    );
    assert_eq!(
        validate(&spec).unwrap_err(),
        vec!["sections[0].source: unknown field \"path\"".to_string()]
    );
    let spec = one_section(
        "markdown",
        json!({ "kind": "workspace_file", "feature": "f", "path": "a.md", "value": "x" }),
    );
    assert_eq!(
        validate(&spec).unwrap_err(),
        vec!["sections[0].source: unknown field \"value\"".to_string()]
    );
}

#[test]
fn a_windows_device_name_is_not_a_page_id() {
    for id in ["nul", "com1", "con", "lpt9"] {
        assert!(!is_slug(id), "{id}");
        let mut spec = full();
        spec["id"] = json!(id);
        let errs = validate(&spec).err().unwrap_or_default();
        assert!(
            errs.contains(&format!("id: \"{id}\" is not lowercase letters, digits and hyphens (1 to 64, starting with a letter or digit)")),
            "{errs:?}"
        );
    }
}

#[test]
fn a_spec_at_the_size_cap_still_fits_the_bridge_request_cap() {
    // The bridge reads at most 64 KiB of body (`ai_bridge/server.rs`, the
    // `65536` buffer; the constant is inline there) and answers 413 with no
    // sentence past it, so the size error must be reachable below it.
    const BRIDGE_BODY_CAP: usize = 65_536;
    let mut spec = full();
    spec["sections"][2]["source"]["value"]["detail"] = json!("");
    let base = serde_json::to_string(&spec).unwrap().len();
    spec["sections"][2]["source"]["value"]["detail"] = json!("y".repeat(MAX_SPEC_BYTES - base));
    assert_eq!(serde_json::to_string(&spec).unwrap().len(), MAX_SPEC_BYTES);
    // The relay's envelope around a tools/call for define_skill_page.
    let message = json!({
        "jsonrpc": "2.0", "id": 123456,
        "method": "tools/call",
        "params": { "name": "define_skill_page", "arguments": { "spec": spec } }
    });
    let body = json!({ "session": "0123456789abcdef0123456789abcdef", "message": message }).to_string();
    assert!(body.len() + 1024 < BRIDGE_BODY_CAP, "{} bytes", body.len());
}
