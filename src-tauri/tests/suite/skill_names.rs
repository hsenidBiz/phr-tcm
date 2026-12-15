use serde_json::{json, Value};
use v2_lib::skills::workspace::names::skill_names_in;
use v2_lib::skills::workspace::{feature_dir_in, load, new_registry, save, WikiBlock};

fn workspace(root: &std::path::Path, feature: &str) {
    let dir = feature_dir_in(root, feature).unwrap();
    let mut reg = new_registry(WikiBlock {
        organization: "https://dev.azure.com/org".into(),
        project: "P".into(),
        wiki: "W".into(),
        feature_path: "/Feature".into(),
        feature_id: 12.into(),
    });
    save(&dir, &mut reg).unwrap();
}

fn call(root: &std::path::Path, body: Value) -> Result<Value, (u16, String)> {
    skill_names_in(root, &body)
}

#[test]
fn names_are_set_read_back_and_cleared() {
    let root = tempfile::tempdir().unwrap();
    workspace(root.path(), "my-feature");
    // nothing given reads them, all empty
    assert_eq!(call(root.path(), json!({"feature":"my-feature"})).unwrap(), json!({"module":null,"feature":null}));

    let set = call(
        root.path(),
        json!({"feature":"my-feature","module":" Leave ","feature_name":"Doc upload"}),
    )
    .unwrap();
    assert_eq!(set, json!({"module":"Leave","feature":"Doc upload"}));
    assert_eq!(call(root.path(), json!({"feature":"my-feature"})).unwrap(), set);

    // an empty value clears one, the others stay
    let cleared = call(root.path(), json!({"feature":"my-feature","feature_name":""})).unwrap();
    assert_eq!(cleared, json!({"module":"Leave","feature":null}));
    let reg = load(&feature_dir_in(root.path(), "my-feature").unwrap()).unwrap().unwrap();
    assert_eq!((reg.module.as_deref(), reg.feature.as_deref()), (Some("Leave"), None));
    // whitespace only clears too
    assert_eq!(call(root.path(), json!({"feature":"my-feature","module":"   "})).unwrap()["module"], Value::Null);
}

#[test]
fn each_change_adds_a_ledger_line() {
    let root = tempfile::tempdir().unwrap();
    workspace(root.path(), "my-feature");
    call(root.path(), json!({"feature":"my-feature","module":"Leave","feature_name":"Payroll"})).unwrap();
    call(root.path(), json!({"feature":"my-feature","feature_name":""})).unwrap();
    // reading, and setting what is already there, add nothing
    call(root.path(), json!({"feature":"my-feature"})).unwrap();
    call(root.path(), json!({"feature":"my-feature","module":"Leave"})).unwrap();
    let reg = load(&feature_dir_in(root.path(), "my-feature").unwrap()).unwrap().unwrap();
    let lines: Vec<&str> = reg.ledger.iter().filter_map(|l| l.split_once(' ').map(|(_, t)| t)).filter(|t| t.starts_with("names:")).collect();
    assert_eq!(lines, ["names: module Leave", "names: feature Payroll", "names: feature cleared"]);
}

#[test]
fn a_name_that_is_too_long_or_holds_a_control_character_is_refused() {
    let root = tempfile::tempdir().unwrap();
    workspace(root.path(), "my-feature");
    let long = "m".repeat(1001);
    assert_eq!(call(root.path(), json!({"feature":"my-feature","module":long})).unwrap_err().0, 400);
    assert_eq!(call(root.path(), json!({"feature":"my-feature","feature_name":"a
b"})).unwrap_err().0, 400);
    assert_eq!(call(root.path(), json!({"feature":"my-feature"})).unwrap(), json!({"module":null,"feature":null}));
}

#[test]
fn bad_requests_and_unknown_workspaces_are_refused() {
    let root = tempfile::tempdir().unwrap();
    workspace(root.path(), "my-feature");
    assert_eq!(call(root.path(), json!({"module":"x"})).unwrap_err().0, 400);
    assert_eq!(call(root.path(), json!({"feature":"my-feature","module":7})).unwrap_err().0, 400);
    assert_eq!(call(root.path(), json!({"feature":"../x"})).unwrap_err().0, 400);
    let (code, msg) = call(root.path(), json!({"feature":"absent","module":"x"})).unwrap_err();
    assert_eq!(code, 404);
    assert_eq!(msg, v2_lib::skills::workspace::NO_WORKSPACE);
    // the refused calls recorded nothing
    assert_eq!(call(root.path(), json!({"feature":"my-feature"})).unwrap(), json!({"module":null,"feature":null}));
}

#[test]
fn an_area_sent_is_ignored_and_never_written() {
    let root = tempfile::tempdir().unwrap();
    workspace(root.path(), "my-feature");
    let set = call(root.path(), json!({"feature":"my-feature","module":"Leave","area":"Payroll"})).unwrap();
    assert_eq!(set, json!({"module":"Leave","feature":null}));
    let dir = feature_dir_in(root.path(), "my-feature").unwrap();
    assert!(!std::fs::read_to_string(dir.join(v2_lib::skills::workspace::REGISTRY)).unwrap().contains("\"area\""));
}

#[test]
fn an_area_in_a_registry_from_an_earlier_run_is_not_shown() {
    let root = tempfile::tempdir().unwrap();
    workspace(root.path(), "my-feature");
    let dir = feature_dir_in(root.path(), "my-feature").unwrap();
    let path = dir.join(v2_lib::skills::workspace::REGISTRY);
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    v["area"] = json!("Payroll");
    v["feature"] = json!("Geo Fencing");
    std::fs::write(&path, serde_json::to_string(&v).unwrap()).unwrap();
    assert_eq!(call(root.path(), json!({"feature":"my-feature"})).unwrap(), json!({"module":null,"feature":"Geo Fencing"}));
    let reg = load(&dir).unwrap().unwrap();
    assert_eq!(v2_lib::skills::workspace::status(&dir, &mut reg.clone())["names"], json!({"module":null,"feature":"Geo Fencing"}));
}
