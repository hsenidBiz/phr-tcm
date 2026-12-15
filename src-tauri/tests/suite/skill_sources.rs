use serde_json::{json, Value};
use v2_lib::skills::workspace::sources::skill_sources_in;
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

async fn call(root: &std::path::Path, body: Value) -> (u16, Value) {
    let (code, text) = skill_sources_in(root, &body.to_string()).await;
    (code, serde_json::from_str(&text).unwrap())
}

#[tokio::test]
async fn sources_records_and_answers() {
    let root = tempfile::tempdir().unwrap();
    workspace(root.path(), "my-feature");
    let (code, v) = call(root.path(), json!({"feature":"my-feature","code":"D:\\src\\app","knowledge":"the wiki"})).await;
    assert_eq!(code, 200, "{v}");
    assert_eq!(v, json!({"code":"D:\\src\\app","knowledge":"the wiki"}));
    let reg = load(&feature_dir_in(root.path(), "my-feature").unwrap()).unwrap().unwrap();
    assert_eq!(reg.sources.code.as_deref(), Some("D:\\src\\app"));
    assert_eq!(reg.sources.knowledge.as_deref(), Some("the wiki"));

    // only what is given changes; an empty value clears
    let (_, v) = call(root.path(), json!({"feature":"my-feature","knowledge":""})).await;
    assert_eq!(v, json!({"code":"D:\\src\\app","knowledge":null}));
    let (_, v) = call(root.path(), json!({"feature":"my-feature"})).await;
    assert_eq!(v, json!({"code":"D:\\src\\app","knowledge":null}));
}

#[tokio::test]
async fn sources_refuses_bad_input() {
    let root = tempfile::tempdir().unwrap();
    workspace(root.path(), "my-feature");
    let (code, _) = call(root.path(), json!({"feature":"../x","code":"a"})).await;
    assert_eq!(code, 400);
    let (code, _) = call(root.path(), json!({"feature":"Bad Name"})).await;
    assert_eq!(code, 400);
    let (code, _) = call(root.path(), json!({"feature":"absent"})).await;
    assert_eq!(code, 404);
    let (code, v) = call(root.path(), json!({"feature":"my-feature","code":"x".repeat(1001)})).await;
    assert_eq!(code, 400);
    assert!(v["error"].as_str().unwrap().contains("too long"));
    let (code, _) = call(root.path(), json!({"feature":"my-feature","knowledge":"a\nb"})).await;
    assert_eq!(code, 400);
    let (code, _) = skill_sources_in(root.path(), "nope").await;
    assert_eq!(code, 400);
    // nothing was recorded by the refused calls
    let reg = load(&feature_dir_in(root.path(), "my-feature").unwrap()).unwrap().unwrap();
    assert_eq!((reg.sources.code, reg.sources.knowledge), (None, None));
    // 1000 characters is allowed
    let (code, _) = call(root.path(), json!({"feature":"my-feature","code":"x".repeat(1000)})).await;
    assert_eq!(code, 200);
}
