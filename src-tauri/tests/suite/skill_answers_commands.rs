//! The answers commands: Experimental only, no assistant route reaches the
//! answers, and the only wiki write is the one audited page write.

use std::path::Path;

fn commands_src() -> String {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/commands/skill_answers.rs")).unwrap()
}

#[test]
fn every_answers_command_starts_with_the_experimental_check() {
    let src = commands_src();
    assert_eq!(src.matches("#[tauri::command]").count(), 3);
    let mut seen = 0;
    for (i, _) in src.match_indices("pub async fn ") {
        let rest = &src[i..];
        let open = rest.find('{').unwrap();
        let body = rest[open + 1..].trim_start();
        assert!(body.starts_with("crate::experimental::require()?;"), "a command does not start with require(): {}", &rest[..open]);
        seen += 1;
    }
    assert_eq!(seen, 3);
}

#[test]
fn the_signer_is_built_in_rust_and_a_wiki_target_needs_no_work_root() {
    let src = commands_src();
    // The name and the date are Rust's own, built one way for preview and save.
    assert_eq!(src.matches("Signer {").count(), 1);
    assert!(src.contains("signer_name(") && src.contains("today()") && src.contains("NO_NAME"));
    // The work root is read for a workspace target only; the organization is trimmed.
    assert_eq!(src.matches("work_root()").count(), 1);
    assert!(src.contains("AnswerTarget::Workspace"));
    assert!(src.contains("organization.trim()"));
}

fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

#[test]
fn no_assistant_route_reaches_the_answers() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    for dir in ["ai_bridge", "mcp"] {
        walk(&base.join(dir), &mut files);
    }
    files.push(base.join("mcp_relay.rs"));
    files.push(base.join("mcp_session.rs"));
    assert!(files.len() > 10);
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap();
        for needle in ["skills::answers", "save_answers", "preview_answers"] {
            assert!(!text.contains(needle), "{} names {needle}", f.display());
        }
    }
}

#[test]
fn the_answers_module_writes_only_through_wiki_write() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/skills/answers/save.rs")).unwrap();
    assert_eq!(src.matches(".put_wiki_page(").count(), 1);
    assert!(!src.contains("put_wiki_attachment") && !src.contains("post_work_item_comment"));
}
