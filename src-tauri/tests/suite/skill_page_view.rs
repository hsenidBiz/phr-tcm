use std::path::Path;

use serde_json::{json, Value};
use v2_lib::skills::page_data::{BlockData, BlockKind};
use v2_lib::skills::page_spec::validate;
use v2_lib::skills::page_store::StoredPage;
use v2_lib::skills::page_view::{missing_files, resolve_workspace, summaries, view, SectionOrigin, WORKSPACE_FILE_MAX};

const OUTSIDE: &str = "This file's location is outside the skill's workspace.";
const MISSING: &str = "This file is not in the skill's workspace yet.";

fn stored(spec: Value) -> StoredPage {
    StoredPage { schema: 1, defined_at: "2026-12-10T00:00:00Z".to_string(), spec }
}

fn page(sections: Value) -> Value {
    json!({ "schema": 1, "id": "p", "title": "A page", "skill": "phx-test-design", "sections": sections })
}

fn file_section(block: &str, path: &str) -> Value {
    json!({ "block": block, "source": { "kind": "workspace_file", "feature": "feat", "path": path } })
}

fn ws() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("feat/analysis")).unwrap();
    d
}

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn make_dir_link(link: &Path, target: &Path) -> bool {
    #[cfg(windows)]
    {
        std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(link).arg(target).output().is_ok_and(|o| o.status.success())
    }
    #[cfg(not(windows))]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
}

#[test]
fn stand_in_and_tool_result_sections_resolve_inline() {
    let d = ws();
    let spec = page(json!([
        { "block": "confirm_dialog", "title": "Sure?", "source": { "kind": "stand_in", "value": { "question": "Publish?", "detail": "Two pages." } } },
        { "block": "stage_table", "source": { "kind": "tool_result", "tool": "skill_status", "result": [{ "stage": "setup", "state": "done", "note": "" }] } }
    ]));
    let v = view(&stored(spec), d.path(), true).unwrap();
    assert_eq!(v.id, "p");
    assert!(v.installed);
    assert_eq!(v.defined_at, "2026-12-10T00:00:00Z");
    assert_eq!(v.sections[0].origin, SectionOrigin::StandIn);
    assert_eq!(v.sections[0].title.as_deref(), Some("Sure?"));
    assert_eq!(v.sections[1].origin, SectionOrigin::ToolResult { tool: "skill_status".to_string() });
    for s in &v.sections {
        assert!(s.data.is_some());
        assert!(s.problem.is_none());
    }
}

#[test]
fn workspace_files_are_read_and_typed() {
    let d = ws();
    write(d.path(), "feat/analysis/j.svg", "<svg xmlns=\"http://www.w3.org/2000/svg\"><rect/></svg>");
    write(d.path(), "feat/req.md", "# Requirements");
    write(d.path(), "feat/cases.json", r#"[{"title":"Login works"}]"#);
    std::fs::create_dir_all(d.path().join("feat/sub")).unwrap();
    let spec = page(json!([
        file_section("diagram_area", "analysis/j.svg"),
        file_section("document_viewer", "req.md"),
        file_section("case_list", "cases.json"),
        file_section("file_picker", ""),
    ]));
    let v = view(&stored(spec), d.path(), false).unwrap();
    assert!(!v.installed);
    assert_eq!(v.sections[0].origin, SectionOrigin::WorkspaceFile { feature: "feat".into(), path: "analysis/j.svg".into() });
    assert!(matches!(&v.sections[0].data, Some(BlockData::DiagramArea { svg }) if svg.starts_with("<svg")));
    assert!(matches!(&v.sections[1].data, Some(BlockData::DocumentViewer { text }) if text == "# Requirements"));
    assert!(matches!(&v.sections[2].data, Some(BlockData::CaseList { cases }) if cases.len() == 1));
    match &v.sections[3].data {
        Some(BlockData::FilePicker { files }) => assert_eq!(files.as_slice(), ["cases.json", "req.md"]),
        other => panic!("{other:?}"),
    }
    assert_eq!(v.sections[3].block, BlockKind::FilePicker);
}

#[test]
fn a_file_picker_on_a_file_says_it_reads_a_folder() {
    let d = ws();
    write(d.path(), "feat/req.md", "x");
    let v = view(&stored(page(json!([file_section("file_picker", "req.md")]))), d.path(), true).unwrap();
    assert_eq!(v.sections[0].problem.as_deref(), Some("This file does not fit a file_picker: a file_picker reads a folder."));
    assert!(v.sections[0].data.is_none());
}

#[test]
fn workspace_paths_that_escape_are_refused() {
    let d = ws();
    let root = d.path();
    for p in ["../other/x.md", "/x.md", "C:/x.md", "a\\..\\..\\x.md", "\\\\srv\\s\\x.md", ".../x.md", "x.md.", "x.md ", "nul", "a/nul.md", "a/.."] {
        assert_eq!(resolve_workspace(root, "feat", p), Err(OUTSIDE.to_string()), "{p:?}");
    }
    for f in ["../x", "..", "A", "a b", "", "feat/../x"] {
        assert_eq!(resolve_workspace(root, f, "x.md"), Err(OUTSIDE.to_string()), "{f:?}");
    }
    assert_eq!(resolve_workspace(root, "feat", "analysis/j.svg"), Ok(root.join("feat").join("analysis").join("j.svg")));
    assert_eq!(resolve_workspace(root, "feat", ""), Ok(root.join("feat")));

    // A junction under the feature that leads outside.
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "secret.md", "secret");
    if make_dir_link(&root.join("feat/escape"), outside.path()) {
        assert_eq!(resolve_workspace(root, "feat", "escape/secret.md"), Err(OUTSIDE.to_string()));
        assert_eq!(resolve_workspace(root, "feat", "escape"), Err(OUTSIDE.to_string()));
        let v = view(&stored(page(json!([file_section("document_viewer", "escape/secret.md")]))), root, true).unwrap();
        assert_eq!(v.sections[0].problem.as_deref(), Some(OUTSIDE));
        assert!(v.sections[0].data.is_none());
    }
    // A feature folder that is itself a junction.
    if make_dir_link(&root.join("linked"), outside.path()) {
        assert_eq!(resolve_workspace(root, "linked", "secret.md"), Err(OUTSIDE.to_string()));
    }
}

#[test]
fn a_file_picker_skips_folders_and_links() {
    let d = ws();
    write(d.path(), "feat/a.md", "x");
    write(d.path(), "feat/sub/deep.md", "x");
    let outside = tempfile::tempdir().unwrap();
    let linked = make_dir_link(&d.path().join("feat/jn"), outside.path());
    let v = view(&stored(page(json!([file_section("file_picker", "")]))), d.path(), true).unwrap();
    match &v.sections[0].data {
        Some(BlockData::FilePicker { files }) => assert_eq!(files.as_slice(), ["a.md"], "linked={linked}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn missing_large_and_misshapen_files_say_so_in_the_section() {
    let d = ws();
    write(d.path(), "feat/big.md", &"a".repeat(600 * 1024));
    write(d.path(), "feat/cases.json", r#"{"x":1}"#);
    write(d.path(), "feat/bad.svg", "<svg><script>alert(1)</script></svg>");
    write(d.path(), "feat/binary.md", "");
    std::fs::write(d.path().join("feat/binary.md"), [0xff, 0xfe, 0x00, 0xc3]).unwrap();
    let spec = page(json!([
        file_section("document_viewer", "gone.md"),
        file_section("document_viewer", "big.md"),
        file_section("case_list", "cases.json"),
        file_section("diagram_area", "bad.svg"),
        file_section("document_viewer", "binary.md"),
    ]));
    let v = view(&stored(spec), d.path(), true).unwrap();
    let problems: Vec<_> = v.sections.iter().map(|s| s.problem.clone().unwrap()).collect();
    assert_eq!(problems[0], MISSING);
    assert_eq!(problems[1], "This file is larger than 512 KB, too large for a preview.");
    assert_eq!(problems[2], "This file does not fit a case_list: a case_list is a list of cases, each with a title.");
    assert_eq!(problems[3], "This file does not fit a diagram_area: the SVG has a script - TCM shows plain drawings only.");
    assert_eq!(problems[4], "This file could not be read. Settings → Logs has the details.");
    assert!(v.sections.iter().all(|s| s.data.is_none()));
    assert_eq!(WORKSPACE_FILE_MAX, 524_288);
}

#[test]
fn a_stored_spec_that_no_longer_validates_is_refused_whole() {
    let d = ws();
    let msg = "This preview no longer matches the page format. Ask the assistant to define it again.";
    assert_eq!(view(&stored(json!({ "schema": 9 })), d.path(), true), Err(msg.to_string()));
    let ok = validate(&page(json!([{ "block": "markdown", "source": { "kind": "stand_in", "value": "hi" } }]))).unwrap();
    assert_eq!(ok.sections.len(), 1);
    let listed = vec![
        ("bad".to_string(), Ok(stored(json!({ "schema": 9 })))),
        ("p".to_string(), Ok(stored(page(json!([{ "block": "markdown", "source": { "kind": "stand_in", "value": "hi" } }]))))),
        ("broken".to_string(), Err("the preview page could not be read - Settings → Logs has the details".to_string())),
    ];
    let s = summaries(listed);
    assert_eq!(s.len(), 3);
    assert_eq!(s[0].id, "bad");
    assert_eq!(s[0].problem.as_deref(), Some(msg));
    assert_eq!(s[1].title, "A page");
    assert_eq!(s[1].sections, 1);
    assert_eq!(s[1].skill, "phx-test-design");
    assert!(s[1].problem.is_none());
    assert_eq!(s[2].problem.as_deref(), Some("the preview page could not be read - Settings → Logs has the details"));
}

#[test]
fn missing_files_are_warnings() {
    let d = ws();
    write(d.path(), "feat/there.md", "x");
    let spec = validate(&page(json!([
        file_section("document_viewer", "req.md"),
        file_section("document_viewer", "there.md"),
    ])))
    .unwrap();
    assert_eq!(
        missing_files(&spec, d.path()),
        vec!["sections[0].source: feat/req.md is not in the workspace yet - the section says so until the skill writes it".to_string()]
    );
}
