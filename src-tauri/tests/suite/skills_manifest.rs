use v2_lib::skills::manifest::parse;

const FOLDER: &str = "phx-test-case-generation";

fn example() -> serde_json::Value {
    serde_json::json!({
        "schema": 1,
        "skill": "phx-test-case-generation",
        "screen": "test-case-generator",
        "uses": ["phx-test-analysis", "phx-test-design"],
        "replaces": {
            "scripts/workspace.py setup": "skill_setup",
            "scripts/workspace.py status": "skill_status",
            "scripts/workspace.py publish": "skill_publish",
            "scripts/workspace.py upload": "skill_upload",
            "scripts/ado.py whoami": "get_current_pbi",
            "scripts/flowkit.py": "draw_journeys",
            "scripts/mindkit.py": "draw_test_design"
        },
        "ui": {
            "review": "review_panel",
            "confirm": "confirm_dialog",
            "documents": "document_viewer",
            "diagram": "diagram_area",
            "cases": "case_list"
        },
        "formats": { "journeys": 1, "test_design": 1 }
    })
}

#[test]
fn the_spec_example_parses() {
    let m = parse(&example().to_string(), FOLDER).unwrap();
    assert_eq!(m.replaces["scripts/flowkit.py"], "draw_journeys");
    assert_eq!(m.ui.len(), 5);
    assert_eq!(m.screen.as_deref(), Some("test-case-generator"));
}

#[test]
fn an_unknown_capability_is_refused() {
    let cases: [(&str, serde_json::Value, &str); 5] = [
        ("run_shell", serde_json::json!({"scripts/x.py": "run_shell"}), "replaces"),
        ("html_frame", serde_json::json!({"page": "html_frame"}), "ui"),
        ("nope", serde_json::json!("nope"), "screen"),
        ("journeys", serde_json::json!({"journeys": 2}), "formats"),
        ("flows", serde_json::json!({"flows": 1}), "formats"),
    ];
    for (needle, value, field) in cases {
        let mut v = example();
        v[field] = value;
        let err = parse(&v.to_string(), FOLDER).unwrap_err();
        assert!(err.contains(needle), "{err}");
        assert!(!err.contains("http"), "{err}");
    }
}

#[test]
fn schema_name_and_shape_are_checked() {
    let mut v = example();
    v["schema"] = serde_json::json!(2);
    let err = parse(&v.to_string(), FOLDER).unwrap_err();
    assert!(err.contains("Update TCM and try again."), "{err}");
    v["schema"] = serde_json::json!(0);
    let err = parse(&v.to_string(), FOLDER).unwrap_err();
    assert!(!err.contains("Update TCM"), "{err}");

    assert!(parse(r#"{"schema":1,"skill":"other"}"#, "phx-x").is_err());

    let mut v = example();
    v["extra"] = serde_json::json!(true);
    assert!(parse(&v.to_string(), FOLDER).is_err());

    let err = parse("{", "phx-x").unwrap_err();
    assert!(err.contains("cannot read"), "{err}");
}

#[test]
fn optional_parts_default() {
    let m = parse(r#"{"schema":1,"skill":"phx-x"}"#, "phx-x").unwrap();
    assert!(m.replaces.is_empty() && m.ui.is_empty() && m.formats.is_empty());
    assert!(m.uses.is_empty());
    assert_eq!(m.screen, None);
}
