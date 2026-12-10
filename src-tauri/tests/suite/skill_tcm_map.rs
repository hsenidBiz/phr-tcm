use v2_lib::skills::tcm_map::{
    host_of, map_for, tool_for, KNOWN_FORMATS, KNOWN_SCREENS, KNOWN_TOOLS, KNOWN_UI_BLOCKS,
};
use v2_lib::skills::{index, InstalledSkill, SkillSource};

const HOST: &str = "phx-test-case-generation";

#[test]
fn tools_and_blocks_known() {
    let map = map_for(HOST).unwrap();
    for (key, tool) in map.replaces {
        assert!(KNOWN_TOOLS.contains(tool), "{key} -> {tool}");
    }
    for (name, block) in map.ui {
        assert!(KNOWN_UI_BLOCKS.contains(block), "{name} -> {block}");
    }
    assert!(KNOWN_SCREENS.contains(&map.screen.unwrap()));
    for (name, version) in map.formats {
        assert!(KNOWN_FORMATS.iter().any(|(n, v)| n == name && version <= v));
    }
    assert!(KNOWN_TOOLS.contains(&"pairwise") && KNOWN_TOOLS.contains(&"skill_sources") && KNOWN_TOOLS.contains(&"skill_names"));
}

#[test]
fn the_map_is_the_agreed_one() {
    let map = map_for(HOST).unwrap();
    let keys: Vec<&str> = map.replaces.iter().map(|(k, _)| *k).collect();
    assert_eq!(
        keys,
        [
            "scripts/ado.py whoami",
            "scripts/ado.py wiki-page",
            "scripts/flowkit.py",
            "scripts/mindkit.py",
            "scripts/pairwise.py",
            "scripts/workspace.py names",
            "scripts/workspace.py publish",
            "scripts/workspace.py setup",
            "scripts/workspace.py sources",
            "scripts/workspace.py status",
            "scripts/workspace.py upload",
        ]
    );
    assert_eq!(map.uses, ["phx-test-analysis", "phx-test-design"]);
    assert_eq!(map.formats, [("journeys", 1), ("test_design", 1)]);
    assert_eq!(map.ui.len(), 5);
}

#[test]
fn tool_for_matches_by_command() {
    let map = map_for(HOST).unwrap();
    assert_eq!(tool_for(map, "scripts/workspace.py", Some("setup")), Some("skill_setup"));
    assert_eq!(tool_for(map, "scripts/workspace.py", Some("sources")), Some("skill_sources"));
    assert_eq!(tool_for(map, "scripts/workspace.py", Some("names")), Some("skill_names"));
    assert_eq!(tool_for(map, "scripts/workspace.py", Some("rebuild")), None);
    assert_eq!(tool_for(map, "scripts/workspace.py", None), None);
    assert_eq!(tool_for(map, "scripts/flowkit.py", None), Some("draw_journeys"));
    assert_eq!(tool_for(map, "scripts/pairwise.py", None), Some("pairwise"));
    assert_eq!(tool_for(map, "scripts/ado.py", Some("whoami")), Some("get_current_pbi"));
    assert_eq!(tool_for(map, "scripts/evil.py", None), None);
}

#[test]
fn used_skill_maps_through_host() {
    assert!(map_for("phx-test-analysis").is_none());
    assert_eq!(host_of("phx-test-analysis").unwrap().skill, HOST);
    assert_eq!(host_of("PHX-TEST-DESIGN").unwrap().skill, HOST);
    assert_eq!(host_of(HOST).unwrap().skill, HOST);
}

#[test]
fn unknown_skill_has_no_map() {
    assert!(host_of("my-own-skill").is_none());
    assert!(map_for("").is_none());
}

#[test]
fn old_index_with_manifest_still_loads() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("qa-kit/phx-a/abc");
    let old = serde_json::json!([{
        "kit": "qa-kit", "name": "phx-a", "source": "Foundry", "commit": "abc", "dir": dir,
        "manifest": {"schema": 1, "skill": "phx-a", "replaces": {"scripts/x.py": "skill_setup"}},
        "folder_sha": "sha"
    }]);
    std::fs::write(root.path().join("index.json"), old.to_string()).unwrap();
    let got = index::read(root.path());
    assert_eq!(got.len(), 1);
    assert_eq!((got[0].name.as_str(), got[0].source), ("phx-a", SkillSource::Foundry));
    // rewriting drops the old key and keeps the entry
    let rec: InstalledSkill = got[0].clone();
    index::upsert(root.path(), rec).unwrap();
    let text = std::fs::read_to_string(root.path().join("index.json")).unwrap();
    assert!(!text.contains("manifest"), "{text}");
    assert_eq!(index::read(root.path()).len(), 1);
}
