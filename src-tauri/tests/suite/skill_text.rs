use std::path::Path;

use serde_json::Value;
use v2_lib::skills::skill_text::{preamble, skill_text, SKILL_TEXT_CAP};
use v2_lib::skills::tcm_map::{map_for, KNOWN_TOOLS};
use v2_lib::skills::{index, InstalledSkill, SkillSource};

const HOST: &str = "phx-test-case-generation";
const USED: &str = "phx-test-analysis";

fn install(root: &Path, name: &str) -> std::path::PathBuf {
    let dir = root.join("phx").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("SKILL.md"), format!("# {name}\nrun scripts/workspace.py setup")).unwrap();
    let skill = InstalledSkill {
        kit: "phx".into(),
        name: name.into(),
        source: SkillSource::Foundry,
        commit: Some("c1".into()),
        dir: dir.clone(),
        folder_sha: None,
    };
    index::upsert(root, skill).unwrap();
    dir
}

fn get(root: &Path, name: &str) -> (u16, Value) {
    let (code, text) = skill_text(root, name);
    (code, serde_json::from_str(&text).unwrap())
}

#[test]
fn preamble_lists_replaces_in_order() {
    let map = map_for(HOST).unwrap();
    let p = preamble(map);
    assert!(p.starts_with("# Running this skill in Test Case Manager"));
    assert!(p.contains("- `scripts/flowkit.py` -> `draw_journeys`"), "{p}");
    assert!(p.contains("- `scripts/pairwise.py` -> `pairwise`"), "{p}");
    assert!(p.contains("- `scripts/workspace.py sources` -> `skill_sources`"), "{p}");
    assert!(p.contains("- `scripts/workspace.py names` -> `skill_names`"), "{p}");
    let mut last = 0;
    for (script, tool) in map.replaces {
        let at = p.find(&format!("- `{script}` -> `{tool}`")).unwrap();
        assert!(at >= last, "{script} out of order");
        last = at;
    }
    // `ask_user` takes a review (with files) or a confirm: the preamble names only those two kinds.
    assert!(p.contains("`ask_user` with kind `review` and the files to show for: cases, diagram, documents, review"), "{p}");
    assert!(p.contains("; with kind `confirm` for: confirm"), "{p}");
    assert!(!p.contains("review_panel") && !p.contains("-> case_list"), "{p}");
    assert!(p.ends_with("\n\n---\n"));
}

#[test]
fn references_only_md_never_scripts() {
    let t = tempfile::tempdir().unwrap();
    let dir = install(t.path(), HOST);
    for (rel, text) in [
        ("scripts/workspace.py", "print(1)"),
        ("scripts/notes.md", "not handed over"),
        ("references/registry.md", "registry"),
        ("references/a.md", "a"),
        ("templates/test-analysis.md", "template"),
        ("references/data.json", "{}"),
    ] {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    std::fs::write(dir.join("references/binary.md"), [0xff, 0xfe, 0x00, 0x80]).unwrap();
    let (code, v) = get(t.path(), HOST);
    assert_eq!(code, 200, "{v}");
    let files: Vec<&str> = v["references"].as_array().unwrap().iter().map(|r| r["file"].as_str().unwrap()).collect();
    assert_eq!(files, ["references/a.md", "references/registry.md", "templates/test-analysis.md"]);
    assert_eq!(v["uses"], serde_json::json!(["phx-test-analysis", "phx-test-design"]));
    assert!(v["skill_md"].as_str().unwrap().contains("# phx-test-case-generation"));
    assert!(v.get("note").is_none());
}

#[test]
fn used_skill_gets_hosts_preamble() {
    let t = tempfile::tempdir().unwrap();
    install(t.path(), USED);
    let (code, v) = get(t.path(), USED);
    assert_eq!(code, 200, "{v}");
    assert_eq!(v["preamble"].as_str().unwrap(), preamble(map_for(HOST).unwrap()));
    assert_eq!(v["uses"], serde_json::json!([]));
}

#[test]
fn unmapped_skill_has_a_note() {
    let t = tempfile::tempdir().unwrap();
    install(t.path(), "phx-other");
    let (code, v) = get(t.path(), "phx-other");
    assert_eq!(code, 200);
    assert_eq!(v["preamble"], "");
    let note = v["note"].as_str().unwrap();
    assert!(note.starts_with("This skill has no TCM tool map."), "{note}");
    for t in v2_lib::ai_tools::EXPERIMENTAL_TOOLS {
        assert!(note.contains(t), "{t} missing from {note}");
    }
}

#[test]
fn not_installed_404() {
    let t = tempfile::tempdir().unwrap();
    let (code, v) = get(t.path(), "nope");
    assert_eq!(code, 404);
    assert_eq!(
        v["error"],
        "The skill nope is not installed in Test Case Manager: install it from Settings → Experimental → Skills."
    );
}

#[test]
fn cap_413() {
    let t = tempfile::tempdir().unwrap();
    let dir = install(t.path(), HOST);
    std::fs::create_dir_all(dir.join("references")).unwrap();
    let chunk = "x".repeat(SKILL_TEXT_CAP / 2);
    for n in 0..3 {
        std::fs::write(dir.join(format!("references/r{n}.md")), &chunk).unwrap();
    }
    let (code, v) = get(t.path(), HOST);
    assert_eq!(code, 413);
    assert_eq!(v["error"], "The skill's files are larger than Test Case Manager hands to an assistant.");
}

#[test]
fn known_tools_cover_phase2() {
    for tool in [
        "get_skill",
        "skill_setup",
        "skill_status",
        "skill_publish",
        "skill_upload",
        "skill_sources",
        "skill_names",
        "pairwise",
        "draw_journeys",
        "draw_test_design",
        "ask_user",
        "get_current_pbi",
    ] {
        assert!(KNOWN_TOOLS.contains(&tool), "{tool} missing");
    }
}
