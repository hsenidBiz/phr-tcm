use std::collections::BTreeMap;
use std::path::PathBuf;

use v2_lib::skills::listing::{available_rows, installed_rows};
use v2_lib::skills::manifest::SkillManifest;
use v2_lib::skills::source::{AvailableSkill, Listing};
use v2_lib::skills::{InstalledSkill, SkillSource, LOCAL_KIT};

fn manifest() -> SkillManifest {
    let replaces: BTreeMap<String, String> = [
        ("a.py", "skill_setup"),
        ("b.py", "draw_journeys"),
        ("c.py", "skill_setup"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    let ui: BTreeMap<String, String> = [("q1", "review_panel")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    SkillManifest {
        schema: 1,
        skill: "phx-a".into(),
        screen: None,
        uses: vec![],
        replaces,
        ui,
        formats: BTreeMap::new(),
    }
}

fn available(name: &str, sha: &str, mapped: bool) -> AvailableSkill {
    AvailableSkill {
        kit: "qa-kit".into(),
        name: name.into(),
        path: format!("plugins/qa-kit/skills/{name}"),
        folder_sha: sha.into(),
        mapped,
        description: None,
        files: vec![],
    }
}

#[test]
fn rows_show_the_mapped_tools_and_state() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("SKILL.md"), "---\nname: phx-a\ndescription: Does A\n---\n# a").unwrap();
    let installed = vec![InstalledSkill {
        kit: "qa-kit".into(),
        name: "phx-a".into(),
        source: SkillSource::Foundry,
        commit: Some("a".repeat(40)),
        dir: dir.path().to_path_buf(),
        manifest: Some(manifest()),
        folder_sha: Some("old".into()),
    }];
    let listing = Listing {
        commit: "b".repeat(40),
        skills: vec![available("phx-a", "new", true), available("phx-b", "x", false)],
    };
    let rows = available_rows(&installed, &listing);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].tools, vec!["draw_journeys", "skill_setup"]);
    assert_eq!(rows[0].ui_blocks, vec!["review_panel"]);
    assert!(rows[0].installed && rows[0].update_available && rows[0].mapped && !rows[0].missing);
    assert_eq!(rows[0].description.as_deref(), Some("Does A"));
    assert!(!rows[1].installed && !rows[1].mapped && rows[1].tools.is_empty());
}

#[test]
fn a_local_skill_whose_folder_went_is_missing() {
    let installed = vec![InstalledSkill {
        kit: LOCAL_KIT.into(),
        name: "mine".into(),
        source: SkillSource::LocalFolder,
        commit: None,
        dir: PathBuf::from("Z:/definitely/not/here/mine"),
        manifest: None,
        folder_sha: None,
    }];
    let rows = installed_rows(&installed);
    assert_eq!(rows.len(), 1);
    assert!(rows[0].missing && rows[0].installed && !rows[0].mapped);
}

fn commands_source() -> String {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/commands/skills.rs")).unwrap()
}

#[test]
fn every_skills_command_checks_experimental_first() {
    let src = commands_source();
    let chunks: Vec<&str> = src.split("#[tauri::command]").collect();
    assert_eq!(chunks.len() - 1, 6);
    for chunk in &chunks[1..] {
        let open = chunk.find('{').expect("a body");
        let mut rest = &chunk[open + 1..];
        loop {
            rest = rest.trim_start();
            if let Some(r) = rest.strip_prefix("//") {
                rest = r.split_once('\n').map_or("", |(_, t)| t);
            } else {
                break;
            }
        }
        assert!(rest.starts_with("crate::experimental::require()?;"), "{}", &chunk[..chunk.len().min(120)]);
    }
}

#[test]
fn every_skills_command_is_registered() {
    let lib = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs")).unwrap();
    for c in [
        "skills_list_installed",
        "skills_list_available",
        "skills_install",
        "skills_update",
        "skills_remove",
        "skills_add_local",
    ] {
        assert!(lib.contains(&format!("skills::{c}")), "{c}");
    }
}
