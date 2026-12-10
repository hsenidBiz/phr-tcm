use std::collections::HashSet;

use serde_json::json;
use v2_lib::skills::page_data::{
    block_data, block_data_from_text, svg_problem, BlockData, BlockKind, PageCase,
    PreviewQuestion, PreviewStage, PreviewStep, BLOCKS,
};
use v2_lib::skills::tcm_map::KNOWN_UI_BLOCKS;

fn msgs(r: Result<BlockData, Vec<String>>) -> Vec<String> {
    r.unwrap_err()
}

#[test]
fn blocks_match_the_known_ui_blocks() {
    let a: HashSet<&str> = BLOCKS.iter().copied().collect();
    let b: HashSet<&str> = KNOWN_UI_BLOCKS.iter().copied().collect();
    assert_eq!(a, b);
    for name in BLOCKS {
        let kind = BlockKind::parse(name).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(kind.name(), name);
    }
    assert_eq!(BlockKind::parse("nope"), None);
}

#[test]
fn stand_in_values_become_typed_data() {
    let case = PageCase {
        title: "Carry forward".into(),
        priority: Some(2),
        tags: vec![],
        preconditions: None,
        steps: vec![PreviewStep { action: "Open".into(), expected: Some("Shown".into()) }],
    };
    let value = json!({"cases":[{"title":"Carry forward","priority":2,
        "steps":[{"action":"Open","expected":"Shown"}],"extra":1}]});
    let want = Ok(BlockData::CaseList { cases: vec![case.clone()] });
    assert_eq!(block_data(BlockKind::CaseList, &value, "v"), want);
    let bare = json!([{"title":"Carry forward","priority":2,
        "steps":[{"action":"Open","expected":"Shown"}]}]);
    assert_eq!(block_data(BlockKind::CaseList, &bare, "v"), want);

    assert_eq!(
        block_data(BlockKind::DocumentViewer, &json!("# Hi"), "v"),
        Ok(BlockData::DocumentViewer { text: "# Hi".into() })
    );
    assert_eq!(
        block_data(BlockKind::Markdown, &json!("text"), "v"),
        Ok(BlockData::Markdown { text: "text".into() })
    );
    assert_eq!(
        block_data(BlockKind::FilePicker, &json!(["a.md", "b.json"]), "v"),
        Ok(BlockData::FilePicker { files: vec!["a.md".into(), "b.json".into()] })
    );
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\"><rect/></svg>";
    assert_eq!(
        block_data(BlockKind::DiagramArea, &json!(svg), "v"),
        Ok(BlockData::DiagramArea { svg: svg.into() })
    );
    assert_eq!(
        block_data(BlockKind::QuestionList, &json!([{"question":"Why?","answer":"Because"},{"question":"Who?"}]), "v"),
        Ok(BlockData::QuestionList { questions: vec![
            PreviewQuestion { question: "Why?".into(), answer: Some("Because".into()) },
            PreviewQuestion { question: "Who?".into(), answer: None },
        ] })
    );
    assert_eq!(
        block_data(BlockKind::StageTable, &json!([{"stage":"analysis","state":"drafted","note":"n"}]), "v"),
        Ok(BlockData::StageTable { stages: vec![PreviewStage {
            stage: "analysis".into(), state: "drafted".into(), note: Some("n".into()) }] })
    );
    assert_eq!(
        block_data(BlockKind::ReviewPanel, &json!({"prompt":"Check","items":["a","b"]}), "v"),
        Ok(BlockData::ReviewPanel { prompt: "Check".into(), items: vec!["a".into(), "b".into()] })
    );
    assert_eq!(
        block_data(BlockKind::ConfirmDialog, &json!({"question":"Publish?","detail":"Two pages."}), "v"),
        Ok(BlockData::ConfirmDialog { question: "Publish?".into(), detail: Some("Two pages.".into()) })
    );
}

#[test]
fn workspace_text_becomes_data() {
    assert_eq!(
        block_data_from_text(BlockKind::Markdown, "# T", "f"),
        Ok(BlockData::Markdown { text: "# T".into() })
    );
    assert_eq!(
        block_data_from_text(BlockKind::QuestionList, r#"[{"question":"Q"}]"#, "f"),
        Ok(BlockData::QuestionList { questions: vec![PreviewQuestion { question: "Q".into(), answer: None }] })
    );
    assert_eq!(
        msgs(block_data_from_text(BlockKind::StageTable, "not json", "f")),
        vec!["f: a stage_table is a list of { stage, state, note }".to_string()]
    );
}

#[test]
fn wrong_shapes_name_the_field() {
    assert_eq!(
        msgs(block_data(BlockKind::QuestionList, &json!("x"), "sections[1].source.value")),
        vec!["sections[1].source.value: a question_list is a list of { question, answer }".to_string()]
    );
    assert_eq!(
        msgs(block_data(
            BlockKind::CaseList,
            &json!([{"title":""},{"title":"ok","priority":7}]),
            "f"
        )),
        vec![
            "f: a case_list is a list of cases, each with a title".to_string(),
            "f: case 2: priority is 1 to 4".to_string(),
        ]
    );
    assert_eq!(
        msgs(block_data(BlockKind::DocumentViewer, &json!(3), "f")),
        vec!["f: a document_viewer is markdown text".to_string()]
    );
    assert_eq!(
        msgs(block_data(BlockKind::Markdown, &json!(3), "f")),
        vec!["f: a markdown section is markdown text".to_string()]
    );
    assert_eq!(
        msgs(block_data(BlockKind::FilePicker, &json!(["ok", ""]), "f")),
        vec!["f: a file_picker is a list of file names".to_string()]
    );
    assert_eq!(
        msgs(block_data(BlockKind::ReviewPanel, &json!({"items":[]}), "f")),
        vec!["f: a review_panel is { prompt, items }".to_string()]
    );
    assert_eq!(
        msgs(block_data(BlockKind::ConfirmDialog, &json!({}), "f")),
        vec!["f: a confirm_dialog is { question, detail }".to_string()]
    );
    assert_eq!(
        msgs(block_data(BlockKind::CaseList, &json!([{"title":"t","steps":[{"expected":"x"}]}]), "f")),
        vec!["f: case 1: steps are { action, expected }".to_string()]
    );
}

#[test]
fn limits_are_enforced() {
    let many: Vec<_> = (0..301).map(|i| json!({"title": format!("c{i}")})).collect();
    assert_eq!(
        msgs(block_data(BlockKind::CaseList, &json!(many), "f")),
        vec!["f: at most 300 cases".to_string()]
    );
    assert_eq!(
        msgs(block_data(BlockKind::Markdown, &json!("a".repeat(32_769)), "f")),
        vec!["f: at most 32768 characters".to_string()]
    );
    assert!(block_data(BlockKind::Markdown, &json!("a".repeat(32_768)), "f").is_ok());
    let names: Vec<String> = (0..201).map(|i| format!("n{i}")).collect();
    assert_eq!(
        msgs(block_data(BlockKind::FilePicker, &json!(names), "f")),
        vec!["f: at most 200 file names".to_string()]
    );
    assert_eq!(
        msgs(block_data(BlockKind::DocumentViewer, &json!("a".repeat(65_537)), "f")),
        vec!["f: at most 65536 characters".to_string()]
    );
    let qs: Vec<_> = (0..201).map(|_| json!({"question":"q"})).collect();
    assert_eq!(
        msgs(block_data(BlockKind::QuestionList, &json!(qs), "f")),
        vec!["f: at most 200 questions".to_string()]
    );
    let sts: Vec<_> = (0..51).map(|_| json!({"stage":"s","state":"x"})).collect();
    assert_eq!(
        msgs(block_data(BlockKind::StageTable, &json!(sts), "f")),
        vec!["f: at most 50 stages".to_string()]
    );
    let items: Vec<String> = (0..51).map(|i| i.to_string()).collect();
    assert_eq!(
        msgs(block_data(BlockKind::ReviewPanel, &json!({"prompt":"p","items":items}), "f")),
        vec!["f: at most 50 items".to_string()]
    );
    let steps: Vec<_> = (0..51).map(|_| json!({"action":"a"})).collect();
    assert_eq!(
        msgs(block_data(BlockKind::CaseList, &json!([{"title":"t","steps":steps}]), "f")),
        vec!["f: case 1: at most 50 steps".to_string()]
    );
    let big = format!("<svg>{}</svg>", "a".repeat(262_144));
    assert_eq!(
        msgs(block_data(BlockKind::DiagramArea, &json!(big), "f")),
        vec!["f: at most 262144 bytes".to_string()]
    );
}

#[test]
fn svg_with_script_or_outside_link_is_refused() {
    assert_eq!(svg_problem(r##"<svg xmlns="http://www.w3.org/2000/svg"><a href="#n1"><rect/></a></svg>"##), None);
    assert_eq!(svg_problem(r#"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg"/>"#), None);
    assert_eq!(svg_problem("<svg><SCRIPT>x</SCRIPT></svg>"), Some("a script"));
    assert_eq!(svg_problem("<svg><foreignObject/></svg>"), Some("a foreignObject"));
    assert_eq!(svg_problem(r#"<svg><rect onload ="x"/></svg>"#), Some("an event attribute"));
    assert_eq!(svg_problem(r#"<svg><image href="https://x/y.png"/></svg>"#), Some("an outside link"));
    assert_eq!(svg_problem("<svg><image xlink:href='file:///c:/a'/></svg>"), Some("an outside link"));

    assert_eq!(
        msgs(block_data(BlockKind::DiagramArea, &json!("<svg><script/></svg>"), "f")),
        vec!["f: the SVG has a script - TCM shows plain drawings only".to_string()]
    );
    assert_eq!(
        msgs(block_data(BlockKind::DiagramArea, &json!("<div/>"), "f")),
        vec!["f: a diagram_area is an SVG drawing starting with <svg".to_string()]
    );
}

#[test]
fn workspace_exts_per_block() {
    assert_eq!(BlockKind::DiagramArea.workspace_exts(), Some(&[".svg"][..]));
    assert_eq!(BlockKind::DocumentViewer.workspace_exts(), Some(&[".md", ".txt"][..]));
    assert_eq!(BlockKind::Markdown.workspace_exts(), Some(&[".md"][..]));
    assert_eq!(BlockKind::CaseList.workspace_exts(), Some(&[".json"][..]));
    assert_eq!(BlockKind::FilePicker.workspace_exts(), Some(&[][..]));
    assert_eq!(BlockKind::ConfirmDialog.workspace_exts(), None);
    assert_eq!(BlockKind::ReviewPanel.workspace_exts(), None);
}

#[test]
fn the_webview_blocks_match_rust() {
    let src = include_str!("../../../src/screens/SkillPreviews/blocks/index.ts");
    let after = src.split("PREVIEW_BLOCKS = [").nth(1).expect("PREVIEW_BLOCKS list");
    let list = after.split(']').next().expect("end of list");
    let names: Vec<&str> = list.split('"').skip(1).step_by(2).collect();
    assert_eq!(names, BLOCKS.to_vec());
}
