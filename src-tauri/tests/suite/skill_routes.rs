//! The `/skills/` bridge routes: the `_in` twins, which take the folder, so no test touches the process-wide roots.

use super::skill_draw_journeys::same_but_for_shapes;
use std::time::Duration;

use serde_json::{json, Value};
use v2_lib::ai_bridge::{
    skills_ask_in, skills_draw_journeys_in, skills_draw_test_design_in, skills_get_in, skills_names_in, skills_pairwise, skills_publish_in,
    skills_setup_in, skills_sources_in, skills_status_in, skills_upload_in, BridgeContext,
};
use v2_lib::skills::ask::{self, AskAnswer, BUSY, TIMED_OUT};
use v2_lib::skills::workspace::{feature_dir_in, new_registry, save, WikiBlock};
use v2_lib::skills::{index, InstalledSkill, SkillSource};

use crate::serial;

const J_JSON: &str = include_str!("../fixtures/skills/journeys-example.json");
const J_SVG: &str = include_str!("../fixtures/skills/journeys-example.svg");
const T_JSON: &str = include_str!("../fixtures/skills/test-cases-example.json");

/// A workspace as skill_setup leaves it: a folder with a registry.
fn set_up(root: &std::path::Path, feature: &str) -> std::path::PathBuf {
    let dir = feature_dir_in(root, feature).unwrap();
    let mut reg = new_registry(WikiBlock {
        organization: "https://dev.azure.com/org".into(),
        project: "P".into(),
        wiki: "W".into(),
        feature_path: "/Feature".into(),
        feature_id: 12,
    });
    save(&dir, &mut reg).unwrap();
    dir
}

fn parse(answer: &(u16, String)) -> Value {
    serde_json::from_str(&answer.1).unwrap_or(Value::Null)
}

fn ctx() -> BridgeContext {
    BridgeContext { org: "org".into(), project: "proj".into(), ..BridgeContext::default() }
}

#[tokio::test]
async fn bad_feature_400() {
    let d = tempfile::tempdir().unwrap();
    for feature in ["../x", "Demo", "", "a/b", "con"] {
        let b = json!({ "feature": feature }).to_string();
        let got = skills_draw_journeys_in(d.path(), &b).await;
        assert_eq!(got.0, 400, "{feature}: {got:?}");
        assert_eq!(parse(&got)["error"], "feature is the workspace name skill_setup returned");
        assert_eq!(skills_draw_test_design_in(d.path(), &b).await.0, 400, "{feature}");
    }
    let got = skills_draw_journeys_in(d.path(), "[1]").await;
    assert_eq!((got.0, parse(&got)["error"].clone()), (400, json!("the body must be a JSON object")));
    assert_eq!(skills_draw_journeys_in(d.path(), "").await.0, 400);
    // Nothing was made for a refused name.
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn no_client_503() {
    let d = tempfile::tempdir().unwrap();
    let c = ctx();
    for got in [
        skills_setup_in(&c, None, d.path(), "{}").await,
        skills_publish_in(&c, None, d.path(), r#"{"feature":"demo","stage":"analysis"}"#).await,
        skills_upload_in(&c, None, d.path(), r#"{"feature":"demo","pbi":1}"#).await,
    ] {
        assert_eq!(got, (503, json!({ "error": "sign in to Test Case Manager first" }).to_string()));
    }
}

#[tokio::test]
async fn status_asks_for_a_feature() {
    let d = tempfile::tempdir().unwrap();
    assert_eq!(skills_status_in(&ctx(), None, d.path(), "/skills/status").await.0, 400);
    assert_eq!(skills_status_in(&ctx(), None, d.path(), "/skills/status?feature=..%2Fx").await.0, 400);
}

#[tokio::test]
async fn draw_through_route() {
    let d = tempfile::tempdir().unwrap();
    let demo = set_up(d.path(), "demo");
    let got = skills_draw_journeys_in(d.path(), &json!({ "feature": "demo", "json": J_JSON }).to_string()).await;
    assert_eq!(got.0, 200, "{got:?}");
    assert_eq!(parse(&got)["written"], json!(["test-analysis/journeys.svg"]));
    same_but_for_shapes(&std::fs::read_to_string(demo.join("test-analysis/journeys.svg")).unwrap(), J_SVG);

    // `pages` is true unless said otherwise: the map and both page files.
    let got = skills_draw_test_design_in(d.path(), &json!({ "feature": "demo", "json": T_JSON }).to_string()).await;
    assert_eq!(got.0, 200, "{got:?}");
    assert_eq!(parse(&got)["written"].as_array().unwrap().len(), 3, "{got:?}");
    let got = skills_draw_test_design_in(d.path(), &json!({ "feature": "demo", "pages": false }).to_string()).await;
    assert_eq!(parse(&got)["written"].as_array().unwrap().len(), 1, "{got:?}");
    // The layout may be given as an object too.
    let layout: Value = serde_json::from_str(J_JSON).unwrap();
    let got = skills_draw_journeys_in(d.path(), &json!({ "feature": "demo", "json": layout }).to_string()).await;
    assert_eq!(got.0, 200, "{got:?}");
    assert_eq!(skills_draw_journeys_in(d.path(), r#"{"feature":"demo","json":5}"#).await.0, 400);

    // Without json the workspace's own file is drawn.
    let got = skills_draw_journeys_in(d.path(), r#"{"feature":"demo"}"#).await;
    assert_eq!(got.0, 200, "{got:?}");
}

#[tokio::test]
async fn draw_into_a_workspace_nobody_set_up_is_404() {
    let d = tempfile::tempdir().unwrap();
    let b = json!({ "feature": "demo", "json": J_JSON }).to_string();
    for got in [skills_draw_journeys_in(d.path(), &b).await, skills_draw_test_design_in(d.path(), &b).await] {
        assert_eq!(got.0, 404, "{got:?}");
        assert_eq!(parse(&got)["error"], "There is no workspace with that name: run setup first.");
    }
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0, "nothing was created");
}

#[tokio::test]
async fn get_reads_an_installed_skill() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("phx").join("phx-test-analysis");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("SKILL.md"), "# phx-test-analysis\nanalyse").unwrap();
    index::upsert(
        root.path(),
        InstalledSkill {
            kit: "phx".into(),
            name: "phx-test-analysis".into(),
            source: SkillSource::Foundry,
            commit: Some("c1".into()),
            dir,
            folder_sha: None,
        },
    )
    .unwrap();
    let got = skills_get_in(root.path(), "/skills/get?name=phx-test-analysis").await;
    assert_eq!(got.0, 200, "{got:?}");
    assert!(parse(&got).to_string().contains("analyse"));
    assert_eq!(skills_get_in(root.path(), "/skills/get").await.0, 400);
    assert_eq!(skills_get_in(root.path(), "/skills/get?name=%20").await.0, 400);
    assert_eq!(skills_get_in(root.path(), "/skills/get?name=nope").await.0, 404);
}

#[tokio::test]
async fn sources_and_pairwise_reach_their_handlers() {
    let d = tempfile::tempdir().unwrap();
    let got = skills_sources_in(d.path(), r#"{"feature":"../x"}"#).await;
    assert_eq!(got.0, 400, "{got:?}");
    let got = skills_sources_in(d.path(), r#"{"feature":"demo","code":"c"}"#).await;
    assert_eq!(got.0, 404, "no workspace yet: {got:?}");

    let got = skills_names_in(d.path(), r#"{"feature":"../x"}"#).await;
    assert_eq!(got.0, 400, "{got:?}");
    let got = skills_names_in(d.path(), r#"{"feature":"demo","area":"a"}"#).await;
    assert_eq!(got.0, 404, "no workspace yet: {got:?}");
    let got = skills_names_in(d.path(), "nope").await;
    assert_eq!(got.0, 400, "{got:?}");
    set_up(d.path(), "demo");
    let got = skills_names_in(d.path(), r#"{"feature":"demo","area":"a"}"#).await;
    assert_eq!(got.0, 200, "{got:?}");
    assert_eq!(serde_json::from_str::<Value>(&got.1).unwrap(), json!({"module":null,"feature":null,"area":"a"}));

    let got = skills_pairwise(&json!({ "parameters": ["A=1,2", "B=x,y"] }).to_string()).await;
    assert_eq!(got.0, 200, "{got:?}");
    assert!(!parse(&got)["rows"].as_array().expect("rows").is_empty(), "{got:?}");
    assert_eq!(skills_pairwise(r#"{"parameters":["nonsense"]}"#).await.0, 400);
}

fn workspace_with(file: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let dir = set_up(d.path(), "demo");
    let path = dir.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, "text").unwrap();
    d
}

#[tokio::test]
async fn ask_files_must_be_inside() {
    let _g = serial::skill_ask();
    let d = workspace_with("requirement/a.md");
    let ask_with = |files: Value, feature: Option<&str>| {
        let mut b = json!({ "kind": "review", "title": "t", "files": files });
        if let Some(f) = feature {
            b["feature"] = json!(f);
        }
        b.to_string()
    };
    let wait = Duration::from_millis(50);
    for b in [
        ask_with(json!(["requirement/../../etc"]), Some("demo")),
        ask_with(json!(["requirement/missing.md"]), Some("demo")),
        ask_with(json!(["requirement"]), Some("demo")),
        ask_with(json!(["/etc/passwd"]), Some("demo")),
        ask_with(json!(["requirement/a.md"]), None),
        ask_with(json!(["requirement/a.md"]), Some("../x")),
    ] {
        let got = skills_ask_in(d.path(), &b, wait).await;
        assert_eq!(got.0, 400, "{b}: {got:?}");
    }
    assert!(ask::pending().is_none(), "a refused question is never raised");
    // A feature nobody set up: 404, and no question raised.
    let got = skills_ask_in(d.path(), &json!({ "kind": "confirm", "title": "t", "feature": "other" }).to_string(), wait).await;
    assert_eq!(got.0, 404, "{got:?}");
    assert!(ask::pending().is_none());
    // A file that is there goes through to the person, and times out unanswered.
    let got = skills_ask_in(d.path(), &ask_with(json!(["requirement/a.md"]), Some("demo")), wait).await;
    assert_eq!(got, (200, json!({ "answered": false, "reason": TIMED_OUT }).to_string()));
}

#[tokio::test]
async fn ask_route_answered_and_busy() {
    let _g = serial::skill_ask();
    let d = tempfile::tempdir().unwrap();
    let root = d.path().to_path_buf();
    let first = tokio::spawn({
        let root = root.clone();
        async move { skills_ask_in(&root, r#"{"kind":"confirm","title":"go?"}"#, Duration::from_secs(30)).await }
    });
    let mut pending = None;
    for _ in 0..200 {
        pending = ask::pending();
        if pending.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let pending = pending.expect("the question was raised");

    let busy = skills_ask_in(&root, r#"{"kind":"confirm","title":"again?"}"#, Duration::from_millis(50)).await;
    assert_eq!(busy.0, 409, "{busy:?}");
    assert_eq!(parse(&busy)["error"], BUSY);

    // A body cannot answer: the question is still the same one, still waiting.
    let sneaky = r#"{"kind":"confirm","title":"x","answer":{"yes":true}}"#;
    let got = skills_ask_in(&root, sneaky, Duration::from_millis(50)).await;
    assert_eq!(got.0, 409, "{got:?}");
    assert_eq!(ask::pending().map(|p| p.id), Some(pending.id));

    ask::answer(pending.id, AskAnswer { yes: true, text: Some("fine".into()) }).unwrap();
    let got = first.await.unwrap();
    assert_eq!(got, (200, json!({ "answered": true, "yes": true, "text": "fine" }).to_string()));
}

#[tokio::test]
async fn ask_body_errors_are_400() {
    let _g = serial::skill_ask();
    let d = tempfile::tempdir().unwrap();
    for b in ["nonsense", "[]", r#"{"kind":"publish","title":"t"}"#, r#"{"kind":"review"}"#] {
        assert_eq!(skills_ask_in(d.path(), b, Duration::from_millis(10)).await.0, 400, "{b}");
    }
}

/// Every pair the proxy sends reaches a route: none falls through to the unknown-route 404 / write refusal.
#[tokio::test]
async fn every_dispatched_pair_is_routed() {
    use v2_lib::ai_bridge::route;
    let _g = serial::app_settings();
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = v2_lib::app_settings::update(|s| {
                s.experimental = false;
                s.app_simple_mode = None;
            });
        }
    }
    let d = tempfile::tempdir().unwrap();
    let _restore = Restore;
    v2_lib::app_settings::init(d.path().to_path_buf());
    v2_lib::app_settings::update(|s| {
        s.experimental = true;
        s.app_simple_mode = Some(false);
    })
    .unwrap();
    for (method, path) in [
        ("GET", "/skills/get?name=x"),
        ("POST", "/skills/setup"),
        ("GET", "/skills/status?feature=x"),
        ("POST", "/skills/draw-journeys"),
        ("POST", "/skills/draw-test-design"),
        ("POST", "/skills/publish"),
        ("POST", "/skills/upload"),
        ("POST", "/skills/ask"),
        ("POST", "/skills/sources"),
        ("POST", "/skills/names"),
        ("POST", "/skills/pairwise"),
        ("POST", "/skills/page-define"),
        ("GET", "/skills/pages"),
        ("POST", "/skills/page-forget"),
    ] {
        // the answer is whatever the handler says, never the router's empty 404.
        let got = route(&ctx(), None, method, path, "{}", "1").await;
        assert_ne!(got, (404, String::new()), "{method} {path}");
        assert_ne!(got.1, v2_lib::ai_bridge::WRITE_REFUSAL, "{method} {path}");
    }
}

#[tokio::test]
async fn a_damaged_registry_is_a_500_everywhere() {
    use v2_lib::skills::workspace::REGISTRY;
    let d = tempfile::tempdir().unwrap();
    let dir = set_up(d.path(), "demo");
    std::fs::write(dir.join(REGISTRY), "{ not json").unwrap();
    assert_eq!(skills_draw_journeys_in(d.path(), r#"{"feature":"demo"}"#).await.0, 500);
    assert_eq!(skills_draw_test_design_in(d.path(), r#"{"feature":"demo"}"#).await.0, 500);
    assert_eq!(skills_sources_in(d.path(), r#"{"feature":"demo","code":"x"}"#).await.0, 500);
    assert_eq!(skills_status_in(&ctx(), None, d.path(), "/skills/status?feature=demo").await.0, 500);
    let got = skills_ask_in(d.path(), r#"{"title":"t","feature":"demo"}"#, Duration::from_millis(10)).await;
    assert_eq!(got.0, 500);
    assert!(!got.1.contains("not json"), "{}", got.1);
}
