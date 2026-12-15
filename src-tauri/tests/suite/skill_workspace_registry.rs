use std::path::Path;

use serde_json::{json, Value};
use v2_lib::skills::workspace::view::status_in;
use v2_lib::skills::workspace::{
    blocked, feature_dir_in, file_sha, has_requirement, known_ids, load, log, new_registry, next_step, read_cases, refresh,
    save, status, text_sha, valid_feature, Input, PageRec, Registry, WikiBlock, ATTACHMENT_TYPES, DESIGN, LOCAL_ONLY, REGISTRY,
};

fn wiki() -> WikiBlock {
    WikiBlock {
        organization: "https://dev.azure.com/org".into(),
        project: "P".into(),
        wiki: "W".into(),
        feature_path: "/Feature".into(),
        feature_id: 12.into(),
    }
}

/// A registry that has its requirement document, so the stage rules apply.
fn with_requirement() -> Registry {
    let mut reg = new_registry(wiki());
    reg.inputs.push(Input {
        kind: "requirement".into(),
        page: "/Feature/Requirement".into(),
        file: "requirement/requirement.md".into(),
        version: None,
        attachments: Vec::new(),
    });
    reg
}

fn put(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn cases_file(dir: &Path, body: &str) {
    put(dir, "test-design/test-cases.json", body);
}

const TWO_CASES: &str = r#"{"topics":[{"cases":[{"id":"TC1","title":"a"}],"children":[{"cases":[{"id":"TC2","title":"b"}]}]}]}"#;

#[test]
fn new_is_pending() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("test-analysis")).unwrap();
    let mut reg = with_requirement();
    refresh(dir.path(), &mut reg);
    assert_eq!(reg.stages.analysis.state, "pending");
    assert_eq!(reg.stages.design.state, "pending");
    assert_eq!(reg.stages.upload.state, "pending");
    assert_eq!(next_step(&reg), Some("analysis"));
    let b = blocked(&reg);
    assert_eq!(b.get("design").map(String::as_str), Some("the test analysis is pending: publish it first"));
    assert_eq!(b.get("upload").map(String::as_str), Some("the test design is pending: publish it first"));
    assert!(!b.contains_key("analysis"));
}

#[test]
fn drafted_then_published() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "test-analysis/test-analysis.md", "# A\r\nline\r\n");
    let mut reg = new_registry(wiki());
    refresh(dir.path(), &mut reg);
    assert_eq!(reg.stages.analysis.state, "drafted");
    let sha = file_sha(&dir.path().join("test-analysis/test-analysis.md")).unwrap();
    reg.stages.analysis.pages.insert(
        "test-analysis.md".into(),
        PageRec { path: "/Feature/Test Analysis/Test analysis".into(), version: Some("v1".into()), sha: Some(sha) },
    );
    refresh(dir.path(), &mut reg);
    assert_eq!(reg.stages.analysis.state, "published");
    reg.stages.analysis.stale = Some("x".into());
    refresh(dir.path(), &mut reg);
    assert_eq!(reg.stages.analysis.state, "stale");
    let s = status(dir.path(), &mut reg);
    assert_eq!(s["stages"]["analysis"], json!({"state": "stale", "because": "x"}));
    // an edit makes it drafted again, and an attachment nobody recorded does too
    put(dir.path(), "test-analysis/test-analysis.md", "changed");
    refresh(dir.path(), &mut reg);
    assert_eq!(reg.stages.analysis.state, "drafted");
}

#[test]
fn an_unrecorded_attachment_is_a_draft() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "test-analysis/test-analysis.md", "x");
    let mut reg = new_registry(wiki());
    let sha = file_sha(&dir.path().join("test-analysis/test-analysis.md")).unwrap();
    reg.stages.analysis.pages.insert(
        "test-analysis.md".into(),
        PageRec { path: "/p".into(), version: None, sha: Some(sha) },
    );
    refresh(dir.path(), &mut reg);
    assert_eq!(reg.stages.analysis.state, "published");
    put(dir.path(), "test-analysis/map.svg", "<svg/>");
    refresh(dir.path(), &mut reg);
    assert_eq!(reg.stages.analysis.state, "drafted");
    assert_eq!(ATTACHMENT_TYPES, [".svg", ".json"]);
    assert_eq!(DESIGN.folder, "test-design");
}

#[test]
fn crlf_is_the_same_page() {
    assert_eq!(text_sha("a\r\nb"), text_sha("a\nb"));
    assert_ne!(text_sha("a\nb"), text_sha("a\nc"));
    assert_eq!(text_sha("").len(), 64);
}

#[test]
fn upload_states() {
    let dir = tempfile::tempdir().unwrap();
    cases_file(dir.path(), TWO_CASES);
    let mut reg = new_registry(wiki());
    refresh(dir.path(), &mut reg);
    assert_eq!(reg.stages.upload.state, "pending");
    assert!(known_ids(&reg, &read_cases(dir.path()).unwrap().1).is_empty());

    cases_file(
        dir.path(),
        r#"{"topics":[{"cases":[{"id":"TC1","title":"a","ado":55}],"children":[{"cases":[{"id":"TC2","title":"b"}]}]}]}"#,
    );
    refresh(dir.path(), &mut reg);
    assert_eq!(reg.stages.upload.state, "stale");

    reg.stages.upload.cases.insert("TC2".into(), 77);
    refresh(dir.path(), &mut reg);
    assert_eq!(reg.stages.upload.state, "done");
    let (_, cases) = read_cases(dir.path()).unwrap();
    let ids = known_ids(&reg, &cases);
    assert_eq!((ids["TC1"], ids["TC2"]), (55, 77));
}

#[test]
fn next_step_walks_the_stages() {
    let dir = tempfile::tempdir().unwrap();
    let mut reg = with_requirement();
    for s in [&mut reg.stages.analysis, &mut reg.stages.design] {
        s.state = "published".into();
    }
    reg.stages.upload.state = "stale".into();
    assert_eq!(next_step(&reg), Some("upload"));
    reg.stages.upload.state = "done".into();
    assert_eq!(next_step(&reg), None);
    assert!(blocked(&reg).is_empty());
    // status renders "nothing" only from a recomputed state, so use a real empty folder
    let mut empty = with_requirement();
    let s = status(dir.path(), &mut empty);
    assert_eq!(s["next"], "analysis");
    assert_eq!(s["workspace"], dir.path().to_string_lossy().as_ref());
    assert_eq!(s["requirement_only"], true);
    assert_eq!(s["feature"], "/Feature");
    assert_eq!(s["local_only"], false);
}

#[test]
fn round_trip_json_shape() {
    let dir = tempfile::tempdir().unwrap();
    let mut reg = new_registry(wiki());
    log(&mut reg, "setup: workspace created", "2026-12-09");
    save(dir.path(), &mut reg).unwrap();
    let text = std::fs::read_to_string(dir.path().join(REGISTRY)).unwrap();
    assert!(text.ends_with("}\n"));
    let value: Value = serde_json::from_str(&text).unwrap();
    let keys: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["version", "wiki", "local_only", "sorting", "sources", "module", "feature", "inputs", "stages", "ledger"]);
    let upload: Vec<&str> = value["stages"]["upload"].as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(upload, ["state", "pbi", "plan", "suite", "cases", "queued"]);
    assert!(value["stages"]["upload"]["plan"].is_null() && value["stages"]["upload"]["suite"].is_null());
    let stage: Vec<&str> = value["stages"]["analysis"].as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(stage, ["state", "stale", "task", "pages", "attachments"]);
    assert_eq!(value["ledger"][0], "2026-12-09 setup: workspace created");
    let back = load(dir.path()).unwrap().unwrap();
    assert_eq!(back, reg);
}

#[test]
fn a_python_written_registry_loads() {
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        REGISTRY,
        r#"{"version":1,"wiki":{"organization":"o","project":"p","wiki":"w","feature_path":"/f","feature_id":1},
 "sources":{"code":null,"knowledge":null},"module":null,"inputs":[],
 "stages":{"analysis":{"state":"pending","stale":null,"task":null,"pages":{},"attachments":{}},
 "design":{"state":"pending","stale":null,"task":null,"pages":{},"attachments":{}},
 "upload":{"state":"pending","pbi":null,"plan":null,"suite":null,"cases":{}}},"ledger":[]}"#,
    );
    let reg = load(dir.path()).unwrap().unwrap();
    assert!(reg.stages.upload.queued.is_empty());
}

#[test]
fn load_never_panics_on_odd_files() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(load(dir.path()), Ok(None));
    for bad in ["[]", "null", "{", "{\"version\":\"x\"}", "{\"version\":1}", "\"s\"", "{\"version\":1,\"wiki\":5,\"stages\":[]}"] {
        put(dir.path(), REGISTRY, bad);
        let err = load(dir.path()).unwrap_err();
        assert!(!err.contains(':') || !err.contains('\\'), "no path in: {err}");
    }
    std::fs::write(dir.path().join(REGISTRY), [0xff, 0xfe, 0x00]).unwrap();
    assert!(load(dir.path()).is_err());
    std::fs::write(dir.path().join(REGISTRY), vec![b' '; 1024 * 1024 + 1]).unwrap();
    assert!(load(dir.path()).unwrap_err().contains("too big"));
}

#[test]
fn odd_case_files_do_not_panic() {
    let dir = tempfile::tempdir().unwrap();
    let mut reg: Registry = new_registry(wiki());
    for body in [
        "{",
        "[]",
        "{\"topics\":5}",
        "{\"topics\":[1,null,\"x\",{\"cases\":7}]}",
        "{\"topics\":[{\"cases\":[1,\"x\",null,{\"id\":{}},{\"title\":\"no id\"},{\"id\":3,\"ado\":\"12\"},{\"id\":\"b\",\"ado\":\"abc\"}]}]}",
    ] {
        cases_file(dir.path(), body);
        refresh(dir.path(), &mut reg);
        let s = status(dir.path(), &mut reg);
        assert!(s["stages"]["upload"]["state"].is_string());
    }
    // numeric ids and string ado values count; the last body has ids "3" (ado 12) and "b" (none)
    let (_, cases) = read_cases(dir.path()).unwrap();
    let ids = known_ids(&reg, &cases);
    assert_eq!(ids.get("3"), Some(&12));
    assert_eq!(reg.stages.upload.state, "stale");
}

#[test]
fn a_bad_cases_file_is_an_error_from_read_cases_only() {
    let dir = tempfile::tempdir().unwrap();
    cases_file(dir.path(), "{");
    assert!(read_cases(dir.path()).is_err());
    let mut reg = new_registry(wiki());
    refresh(dir.path(), &mut reg);
    assert_eq!(reg.stages.upload.state, "pending");
}

#[test]
fn feature_name_check() {
    assert!(valid_feature("doc-upload"));
    assert!(valid_feature("a1"));
    assert!(valid_feature(&"a".repeat(60)));
    for bad in ["../x", "A", "a--b", "", "a/b", "-a", "a-", "a_b", "a b", "a\n", "con", "aux", "nul", "com1", "lpt9"] {
        assert!(!valid_feature(bad), "{bad:?} must be refused");
    }
    assert!(!valid_feature(&"a".repeat(61)));
}

#[test]
fn feature_dir_in_joins_only_valid_names() {
    let root = tempfile::tempdir().unwrap();
    let dir = feature_dir_in(root.path(), "doc-upload").unwrap();
    assert_eq!(dir, root.path().join("doc-upload"));
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(feature_dir_in(root.path(), "doc-upload").unwrap(), dir);
    let err = feature_dir_in(root.path(), "../x").unwrap_err();
    assert!(!err.contains(root.path().to_str().unwrap()));
    assert!(feature_dir_in(root.path(), "con").is_err());
}

#[cfg(windows)]
#[test]
fn feature_dir_in_does_not_follow_a_junction() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let link = root.path().join("sneaky");
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&link)
        .arg(outside.path())
        .output()
        .expect("cmd runs");
    assert!(made.status.success(), "mklink /J must work on this machine: {made:?}");
    assert!(link.exists());
    assert!(feature_dir_in(root.path(), "sneaky").is_err());
}

#[test]
fn a_recorded_file_that_cannot_be_read_counts_as_changed() {
    // A file over the read cap cannot be hashed; with no recorded hash it used to read as "unchanged".
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "test-analysis/test-analysis.md", "x");
    let big = std::fs::OpenOptions::new().write(true).open(dir.path().join("test-analysis/test-analysis.md")).unwrap();
    big.set_len(64 * 1024 * 1024 + 1).unwrap();
    drop(big);
    assert!(file_sha(&dir.path().join("test-analysis/test-analysis.md")).is_err());
    let mut reg = new_registry(wiki());
    reg.stages.analysis.pages.insert(
        "test-analysis.md".into(),
        PageRec { path: "/Feature/Test Analysis/Test analysis".into(), version: None, sha: None },
    );
    refresh(dir.path(), &mut reg);
    assert_eq!(reg.stages.analysis.state, "drafted");
}

#[test]
fn a_bad_cases_file_shows_in_status_as_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let mut reg = new_registry(wiki());
    cases_file(dir.path(), "{");
    let s = status(dir.path(), &mut reg);
    assert_eq!(s["note"], "test-design/test-cases.json is not valid JSON.");
    cases_file(dir.path(), TWO_CASES);
    assert!(status(dir.path(), &mut reg).get("note").is_none());
    std::fs::write(dir.path().join("test-design/test-cases.json"), vec![b' '; 3 * 1024 * 1024]).unwrap();
    assert!(status(dir.path(), &mut reg)["note"].as_str().unwrap().contains("too big"));
}

#[test]
fn error_sentences_hold_no_local_path() {
    let dir = tempfile::tempdir().unwrap();
    let here = dir.path().to_str().unwrap().to_string();
    put(dir.path(), REGISTRY, "{");
    assert!(!load(dir.path()).unwrap_err().contains(&here));
    std::fs::write(dir.path().join(REGISTRY), vec![b' '; 1024 * 1024 + 1]).unwrap();
    assert!(!load(dir.path()).unwrap_err().contains(&here));
    cases_file(dir.path(), "{");
    assert!(!read_cases(dir.path()).unwrap_err().contains(&here));
    let missing = dir.path().join("nothing-here");
    assert!(!file_sha(&missing.join("x.md")).unwrap_err().contains(&here));
    assert!(!feature_dir_in(dir.path(), "../x").unwrap_err().contains(&here));
}

#[test]
fn no_requirement_stops_the_analysis_and_next_is_setup() {
    let dir = tempfile::tempdir().unwrap();
    let mut reg = new_registry(wiki());
    assert!(!has_requirement(&reg));
    assert_eq!(next_step(&reg), Some("setup"));
    assert_eq!(blocked(&reg).get("analysis").map(String::as_str), Some("no requirement document yet: run setup"));
    let s = status(dir.path(), &mut reg);
    assert_eq!(s["next"], "setup");
    assert_eq!(s["blocked"]["analysis"], "no requirement document yet: run setup");
    // a solution document alone is not a requirement
    reg.inputs.push(Input {
        kind: "solution".into(),
        page: "/Feature/Solution".into(),
        file: "solution/solution.md".into(),
        version: None,
        attachments: Vec::new(),
    });
    assert!(!has_requirement(&reg));
    assert_eq!(next_step(&reg), Some("setup"));
}

#[test]
fn a_local_only_workspace_uploads_nothing_until_uploads_are_turned_on() {
    let dir = tempfile::tempdir().unwrap();
    let mut reg = with_requirement();
    reg.local_only = true;
    assert_eq!(LOCAL_ONLY, "the workspace is local only. Run setup --upload to turn uploads on");
    // nothing written: design waits for the analysis, upload is refused, and the next step is the analysis
    let b = blocked(&reg);
    assert_eq!(b.get("design").map(String::as_str), Some("the test analysis is not written yet: run analysis first"));
    assert_eq!(b.get("upload").map(String::as_str), Some(LOCAL_ONLY));
    assert_eq!(next_step(&reg), Some("analysis"));
    // an analysis that is drafted (not published) is enough for the design
    put(dir.path(), "test-analysis/test-analysis.md", "x");
    refresh(dir.path(), &mut reg);
    assert_eq!(reg.stages.analysis.state, "drafted");
    let b = blocked(&reg);
    assert!(!b.contains_key("design"));
    assert_eq!(b.get("upload").map(String::as_str), Some(LOCAL_ONLY));
    assert_eq!(next_step(&reg), Some("design"));
    // both written: nothing left, and the done text names the local-only rule
    put(dir.path(), "test-design/test-design.md", "y");
    let s = status(dir.path(), &mut reg);
    assert_eq!(s["local_only"], true);
    assert_eq!(s["next"], format!("nothing: {LOCAL_ONLY}"));
    assert_eq!(s["blocked"]["upload"], LOCAL_ONLY);
    // the requirement check still comes first
    let mut bare = new_registry(wiki());
    bare.local_only = true;
    assert_eq!(next_step(&bare), Some("setup"));
    assert!(blocked(&bare).contains_key("analysis"));
}

#[test]
fn the_names_given_at_setup_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let mut reg = with_requirement();
    let s = status(dir.path(), &mut reg);
    assert_eq!(s["names"], json!({"module": null, "feature": null}));
    reg.module = Some("Leave".into());
    reg.feature = Some("Doc upload".into());
    let s = status(dir.path(), &mut reg);
    assert_eq!(s["names"], json!({"module": "Leave", "feature": "Doc upload"}));
    assert_eq!(s["module"], "Leave");
}

#[test]
fn a_registry_from_before_the_update_loads_with_defaults() {
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        REGISTRY,
        r#"{"version":1,"wiki":{"organization":"o","project":"p","wiki":"w","feature_path":"/f","feature_id":1},
 "sources":{"code":null,"knowledge":null},"module":"Leave",
 "inputs":[{"kind":"requirement","page":"/f/Requirement","file":"requirement/requirement.md","version":"v1"}],
 "stages":{"analysis":{"state":"pending","stale":null,"task":null,"pages":{},"attachments":{}},
 "design":{"state":"pending","stale":null,"task":null,"pages":{},"attachments":{}},
 "upload":{"state":"pending","pbi":null,"plan":null,"suite":null,"cases":{}}},"ledger":[]}"#,
    );
    let mut reg = load(dir.path()).unwrap().unwrap();
    assert!(!reg.local_only);
    assert!(reg.sorting.is_empty());
    assert_eq!(reg.feature.clone(), None);
    assert!(reg.inputs[0].attachments.is_empty());
    assert_eq!(next_step(&reg), Some("analysis"));
    save(dir.path(), &mut reg).unwrap();
    let value: Value = serde_json::from_str(&std::fs::read_to_string(dir.path().join(REGISTRY)).unwrap()).unwrap();
    let keys: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["version", "wiki", "local_only", "sorting", "sources", "module", "feature", "inputs", "stages", "ledger"]);
    assert_eq!(value["inputs"][0]["attachments"], json!([]));
    assert_eq!(value["local_only"], false);
    let again = load(dir.path()).unwrap().unwrap();
    assert_eq!(next_step(&again), Some("analysis"));
    assert_eq!(again, reg);
}

#[test]
fn the_view_carries_local_only_and_the_names() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("doc-upload");
    let mut reg = with_requirement();
    reg.local_only = true;
    reg.module = Some("Leave".into());
    reg.feature = Some("Doc upload".into());
    save(&dir, &mut reg).unwrap();
    let view = status_in(root.path(), "org", "doc-upload").unwrap();
    assert!(view.local_only);
    assert_eq!(view.module.as_deref(), Some("Leave"));
    assert_eq!(view.names.module.as_deref(), Some("Leave"));
    assert_eq!(view.names.feature.as_deref(), Some("Doc upload"));
    assert_eq!(view.next.as_deref(), Some("analysis"));
    assert!(view.blocked.iter().any(|b| b.step == "upload" && b.reason == LOCAL_ONLY));
}

fn titles_of(spec: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    cases_file(dir.path(), spec);
    let (_, cases) = read_cases(dir.path()).unwrap();
    cases.iter().map(|c| c["_title"].as_str().unwrap().to_string()).collect()
}

#[test]
fn a_case_takes_the_functional_layer_above_it() {
    let titles = titles_of(
        r#"{"feature":"Document upload","module":"M","feature_slug":"document-upload","topics":[
        {"label":"Upload area","children":[{"label":"PDF","cases":[{"id":"TC01","title":"Verify a PDF is accepted"}]}]},
        {"label":" File list ","cases":[{"id":"TC02","title":"Verify Remove deletes the file"}]}]}"#,
    );
    assert_eq!(
        titles,
        [
            "Document upload | Upload area | Verify a PDF is accepted",
            "Document upload | File list | Verify Remove deletes the file"
        ]
    );
}

#[test]
fn an_unlabelled_top_topic_hands_its_child_label_down() {
    let titles = titles_of(
        r#"{"feature":"F","topics":[{"label":"","children":[{"label":"Upload","cases":[{"title":"T"}]}]}]}"#,
    );
    assert_eq!(titles, ["F | Upload | T"]);
}

#[test]
fn an_area_in_a_test_design_from_an_earlier_run_is_not_used() {
    let titles = titles_of(
        r#"{"feature":"Document upload","area":"My Documents","area_slug":"my-documents","topics":[
        {"label":"Upload","cases":[{"id":"TC01","title":"Verify a PDF is accepted"}]}]}"#,
    );
    assert_eq!(titles, ["Document upload | Upload | Verify a PDF is accepted"]);
}
