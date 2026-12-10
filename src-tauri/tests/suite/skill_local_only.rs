//! A local-only workspace: `skill_setup`'s `no_upload` and `upload`, and the refusals of publish and
//! upload while uploads are off. The wiki and the queue's PBI are mock servers.

use std::time::Duration;

use serde_json::{json, Value};
use v2_lib::skills::workspace::publish::skill_publish_with;
use v2_lib::skills::workspace::registry::LOCAL_ONLY;
use v2_lib::skills::workspace::upload::skill_upload_in;
use v2_lib::skills::workspace::load;
use wiremock::MockServer;

use super::skill_setup_sorting::{first_setup, mount, only_workspace, setup, FEATURE, USUAL};
use super::skill_upload::{ctx, mock_pbi, PBI};

fn client(s: &MockServer) -> v2_lib::ado::AdoClient {
    v2_lib::ado::AdoClient::with_base_url("t".into(), s.uri())
}

async fn publish(s: &MockServer, root: &std::path::Path, feature: &str, stage: &str) -> (u16, Value) {
    let body = json!({ "feature": feature, "stage": stage }).to_string();
    let (code, text) = skill_publish_with(&client(s), root, "org", "HRM", &body, Duration::from_millis(50)).await;
    (code, serde_json::from_str(&text).unwrap_or_else(|_| panic!("not JSON: {text}")))
}

#[tokio::test]
async fn a_local_only_workspace_uploads_nothing_until_uploads_are_turned_on() {
    let s = MockServer::start().await;
    mount(&s, FEATURE, Some(9), "", &USUAL).await;
    let root = tempfile::tempdir().unwrap();
    let mut body = first_setup(FEATURE);
    body["no_upload"] = json!(true);
    let (code, out) = setup(&s, root.path(), body).await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(out["local_only"], json!(true));
    let dir = only_workspace(root.path());
    let name = dir.file_name().unwrap().to_str().unwrap().to_string();
    let reg = load(&dir).unwrap().unwrap();
    assert!(reg.local_only);
    assert!(
        reg.ledger.iter().any(|l| l.contains("setup: uploads turned off, the workspace is local only")),
        "{:?}",
        reg.ledger
    );

    // Publish is refused before any wiki call, whatever the stage.
    let seen = s.received_requests().await.unwrap().len();
    for stage in ["analysis", "design"] {
        let (code, out) = publish(&s, root.path(), &name, stage).await;
        let what = if stage == "analysis" { "test analysis" } else { "test design" };
        let want = format!("Cannot publish the {what}: {LOCAL_ONLY}");
        assert_eq!((code, out["error"].as_str()), (409, Some(want.as_str())), "{stage}: {out}");
    }
    let all = s.received_requests().await.unwrap();
    assert_eq!(all.len(), seen, "publish made a request");
    assert!(all.iter().all(|r| r.method.as_str() == "GET"), "a write reached the wiki");

    // Upload is refused too, and the PBI's server hears nothing.
    let (p, c) = mock_pbi(&[]).await;
    let ub = json!({ "feature": name, "pbi": PBI, "module": "Documents" }).to_string();
    let (code, text) = skill_upload_in(&ctx(PBI), &c, root.path(), &ub).await;
    let out: Value = serde_json::from_str(&text).unwrap();
    assert_eq!((code, out["error"].as_str()), (409, Some(format!("Cannot upload the test cases: {LOCAL_ONLY}").as_str())), "{text}");
    assert!(p.received_requests().await.unwrap().is_empty());

    // A refresh with neither switch keeps it local only, and adds no ledger line.
    let (code, out) = setup(&s, root.path(), json!({ "feature": name })).await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(out["local_only"], json!(true));
    let lines = |r: &v2_lib::skills::workspace::Registry| r.ledger.iter().filter(|l| l.contains("uploads turned")).count();
    assert_eq!(lines(&load(&dir).unwrap().unwrap()), 1);

    // Turned on again: the flag clears, with its line, and publish is no longer refused for being local.
    let (code, out) = setup(&s, root.path(), json!({ "feature": name, "upload": true })).await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(out["local_only"], json!(false));
    let reg = load(&dir).unwrap().unwrap();
    assert!(!reg.local_only);
    assert!(reg.ledger.iter().any(|l| l.contains("setup: uploads turned on")), "{:?}", reg.ledger);
    std::fs::create_dir_all(dir.join("test-analysis")).unwrap();
    std::fs::write(dir.join("test-analysis/test-analysis.md"), "# Analysis
").unwrap();
    let before = s.received_requests().await.unwrap().len();
    let (_, out) = publish(&s, root.path(), &name, "analysis").await;
    assert!(s.received_requests().await.unwrap().len() > before, "publish did not reach the wiki");
    assert_ne!(out["error"].as_str(), Some(LOCAL_ONLY), "{out}");
}

#[tokio::test]
async fn no_upload_and_upload_together_are_refused() {
    let s = MockServer::start().await;
    mount(&s, FEATURE, Some(9), "", &USUAL).await;
    let root = tempfile::tempdir().unwrap();
    let mut body = first_setup(FEATURE);
    body["no_upload"] = json!(true);
    body["upload"] = json!(true);
    let (code, out) = setup(&s, root.path(), body).await;
    assert_eq!(code, 400, "{out}");
    assert_eq!(out["error"], json!("argument --upload: not allowed with argument --no-upload"));
    assert!(std::fs::read_dir(root.path()).unwrap().next().is_none(), "nothing is created");
    assert!(s.received_requests().await.unwrap().is_empty());
}
