//! The Test Case Generator screen's workspace commands: the window's view
//! agrees with the tool's, the file read stays inside the workspace, and the
//! upload queues exactly what the tool queues.

use std::path::Path;

use serde_json::{json, Value};
use v2_lib::ai_bridge::skills_upload_in;
use v2_lib::experimental::NOT_ON;
use v2_lib::skills::workspace::setup_read::skill_status_in;
use v2_lib::skills::workspace::upload::MODULE_NEEDED;
use v2_lib::skills::workspace::view::{
    file_in, status_in, upload_in, workspaces_in, SkillWorkspaceSummary, BAD_PATH, MAX_FILE_BYTES, NOT_TEXT, NO_FILE, TOO_BIG,
};
use v2_lib::skills::workspace::{load, OTHER_ORG, REGISTRY};

use super::skill_upload::{ctx, mock_pbi, read_queue, two_cases, workspace, MODULE, PBI};

fn put(dir: &Path, rel: &str, bytes: &[u8]) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, bytes).unwrap();
}

/// Puts Experimental back off when the test ends, passed or not.
struct SwitchOff;

impl Drop for SwitchOff {
    fn drop(&mut self) {
        let _ = v2_lib::app_settings::update(|s| s.experimental = false);
    }
}

#[test]
fn every_workspace_command_starts_with_the_experimental_check() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/commands/skill_workspace.rs")).unwrap();
    assert_eq!(src.matches("#[tauri::command]").count(), 9);
    let mut seen = 0;
    for (i, _) in src.match_indices("pub async fn ") {
        let rest = &src[i..];
        let open = rest.find('{').unwrap();
        let body = rest[open + 1..].trim_start();
        assert!(body.starts_with("crate::experimental::require()?;"), "a command does not start with require(): {}", &rest[..open]);
        seen += 1;
    }
    assert_eq!(seen, 9);
}

#[test]
fn every_history_command_starts_with_the_experimental_check() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/commands/skill_history.rs")).unwrap();
    assert_eq!(src.matches("#[tauri::command]").count(), 3);
    // Four public async fns: the three commands and clear_with, which every one starts with the check.
    let mut seen = 0;
    for (i, _) in src.match_indices("pub async fn ") {
        let rest = &src[i..];
        let open = rest.find('{').unwrap();
        let body = rest[open + 1..].trim_start();
        assert!(body.starts_with("crate::experimental::require()?;"), "a command does not start with require(): {}", &rest[..open]);
        seen += 1;
    }
    assert_eq!(seen, 4);
}

#[tokio::test]
async fn the_commands_refuse_while_experimental_is_off() {
    let _g = crate::serial::app_settings();
    let d = tempfile::tempdir().unwrap();
    let _off = SwitchOff;
    v2_lib::app_settings::init(d.path().to_path_buf());
    v2_lib::app_settings::update(|s| s.experimental = false).unwrap();
    use v2_lib::commands::skill_workspace::{
        skill_design_cases, skill_journeys_layout, skill_mindmap_view, skill_workspace_file, skill_workspace_picture, skill_workspace_status, skill_workspaces,
    };
    assert_eq!(skill_workspaces("org".into()).await, Err(NOT_ON.to_string()));
    assert_eq!(v2_lib::commands::skill_history::skill_history("org".into()).await, Err(NOT_ON.to_string()));
    assert_eq!(
        v2_lib::commands::skill_history::clear_with(&v2_lib::filewatch::FileWatchState::default(), "org".into(), "feature".into(), false).await,
        Err(NOT_ON.to_string())
    );
    assert_eq!(v2_lib::commands::skill_history::skill_workspace_clear_check("org".into(), "feature".into()).await, Err(NOT_ON.to_string()));
    assert_eq!(skill_workspace_status("org".into(), "feature".into(), None).await, Err(NOT_ON.to_string()));
    assert_eq!(skill_workspace_file("org".into(), "feature".into(), "x".into(), None).await, Err(NOT_ON.to_string()));
    assert_eq!(skill_design_cases("org".into(), "feature".into(), None, None).await, Err(NOT_ON.to_string()));
    assert_eq!(skill_journeys_layout("org".into(), "feature".into(), None).await, Err(NOT_ON.to_string()));
    assert_eq!(skill_mindmap_view("org".into(), "feature".into(), None).await, Err(NOT_ON.to_string()));
    assert_eq!(
        skill_workspace_picture("org".into(), "feature".into(), "requirement/attachments/a.png".into(), None).await.map(|_| ()),
        Err(NOT_ON.to_string())
    );
}

#[tokio::test]
async fn the_window_view_agrees_with_skill_status() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    let before = std::fs::read(dir.join(REGISTRY)).unwrap();

    let view = status_in(root.path(), "org", "feature").unwrap();
    let (code, text) = skill_status_in(None, root.path(), "org", "/skills/status?feature=feature").await;
    assert_eq!(code, 200, "{text}");
    let json: Value = serde_json::from_str(&text).unwrap();

    assert_eq!(view.analysis.state, json["stages"]["analysis"]["state"].as_str().unwrap());
    assert_eq!(view.design.state, json["stages"]["design"]["state"].as_str().unwrap());
    assert_eq!(view.upload.state, json["stages"]["upload"]["state"].as_str().unwrap());
    assert_eq!(view.next.as_deref(), json["next"].as_str());
    assert_eq!(view.next.as_deref(), Some("analysis"));
    let blocked: Vec<(String, String)> = json["blocked"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect();
    let got: Vec<(String, String)> = view.blocked.iter().map(|b| (b.step.clone(), b.reason.clone())).collect();
    assert_eq!(got, blocked);
    assert_eq!(view.feature, "feature");
    assert_eq!(view.feature_path, "/Feature");
    assert_eq!(view.title, "Feature");
    assert_eq!(view.wiki, "HRM.wiki");
    assert_eq!(view.requirement_only, json["requirement_only"].as_bool().unwrap());
    assert!(view.files.contains(&"test-design/test-cases.json".to_string()), "{:?}", view.files);
    assert_eq!(view.upload.because, None);
    assert_eq!(view.note, None);
    assert_eq!(std::fs::read(dir.join(REGISTRY)).unwrap(), before, "the registry file was written");
}

#[test]
fn the_list_holds_only_this_organizations_workspaces() {
    let root = tempfile::tempdir().unwrap();
    workspace(root.path(), &two_cases());
    assert_eq!(
        workspaces_in(root.path(), "org"),
        vec![SkillWorkspaceSummary { feature: "feature".into(), title: "Feature".into(), feature_path: "/Feature".into() }]
    );
    assert!(workspaces_in(root.path(), "other").is_empty());
    assert_eq!(status_in(root.path(), "other", "feature"), Err(OTHER_ORG.to_string()));
}

#[test]
fn the_list_skips_what_is_not_a_workspace() {
    let root = tempfile::tempdir().unwrap();
    workspace(root.path(), &two_cases());
    std::fs::create_dir_all(root.path().join("Not Valid")).unwrap();
    std::fs::create_dir_all(root.path().join("empty")).unwrap();
    std::fs::write(root.path().join("loose"), "x").unwrap();
    put(&root.path().join("broken"), REGISTRY, b"{");
    let names: Vec<String> = workspaces_in(root.path(), "org").into_iter().map(|s| s.feature).collect();
    assert_eq!(names, vec!["feature".to_string()]);
    assert!(workspaces_in(&root.path().join("missing"), "org").is_empty());
}

#[test]
fn a_workspace_file_is_read_as_text() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    for p in ["test-design/test-cases.json", "test-design\\test-cases.json"] {
        assert_eq!(file_in(root.path(), "org", "feature", p), Ok(two_cases()), "{p}");
    }
    assert_eq!(file_in(root.path(), "org", "feature", "test-design/nope.md"), Err(NO_FILE.to_string()));
    put(&dir, "test-design/big.md", &vec![b'a'; MAX_FILE_BYTES as usize + 1]);
    assert_eq!(file_in(root.path(), "org", "feature", "test-design/big.md"), Err(TOO_BIG.to_string()));
    put(&dir, "test-design/bin.md", &[0xff, 0xfe, 0x00]);
    assert_eq!(file_in(root.path(), "org", "feature", "test-design/bin.md"), Err(NOT_TEXT.to_string()));
}

#[test]
fn a_path_outside_the_workspace_is_refused() {
    let root = tempfile::tempdir().unwrap();
    // `root/../secret.txt`: beside the work root, never reachable.
    let work = root.path().join("work");
    workspace(&work, &two_cases());
    std::fs::write(root.path().join("secret.txt"), "secret").unwrap();
    for p in ["", "/", "..", "../x", "..\\x", "test-design/../../x", "/etc/hosts", "\\x", "C:/Windows/win.ini", "C:x", "CON", "x."] {
        assert_eq!(file_in(&work, "org", "feature", p), Err(BAD_PATH.to_string()), "{p:?}");
    }
    assert_ne!(file_in(&work, "org", "feature", "../secret.txt"), Ok("secret".to_string()));
}

#[cfg(windows)]
#[test]
fn a_file_through_a_junction_is_not_read() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    let outside = tempfile::tempdir().unwrap();
    put(outside.path(), "test-analysis.md", b"outside text");
    super::skill_draw_entry::junction(&dir.join("test-analysis"), outside.path());
    let got = file_in(root.path(), "org", "feature", "test-analysis/test-analysis.md");
    let err = got.expect_err("a file through a junction was read");
    assert!(err.contains("link"), "{err}");
    assert_ne!(err, "outside text");
}

#[tokio::test]
async fn the_window_queues_exactly_what_the_tool_queues() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let dir_a = workspace(a.path(), &two_cases());
    let dir_b = workspace(b.path(), &two_cases());
    let (_server, c) = mock_pbi(&[]).await;

    let body = json!({"feature": "feature", "pbi": PBI, "module": MODULE}).to_string();
    let (code, text) = skills_upload_in(&ctx(PBI), Some(&c), a.path(), &body).await;
    assert_eq!(code, 200, "{text}");

    let out = upload_in(&ctx(PBI), &c, b.path(), "feature", Some(MODULE)).await.unwrap();
    assert_eq!(read_queue(&dir_a), read_queue(&dir_b));
    assert_eq!(out.view.queued, 2);
    assert!(!out.view.done);
    assert!(out.file.as_deref().unwrap().ends_with(&format!("pbi-{PBI}.json")));
    let (ra, rb) = (load(&dir_a).unwrap().unwrap(), load(&dir_b).unwrap().unwrap());
    assert_eq!(ra.stages.upload, rb.stages.upload);
}

#[tokio::test]
async fn send_to_queue_without_a_module_says_what_the_tool_says() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    let (_server, c) = mock_pbi(&[]).await;
    let got = upload_in(&ctx(PBI), &c, root.path(), "feature", None).await;
    assert_eq!(got, Err(MODULE_NEEDED.to_string()));
    assert!(!dir.join("upload").exists());
}
