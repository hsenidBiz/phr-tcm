use std::path::{Path, PathBuf};

use v2_lib::skills::index;
use v2_lib::skills::skill_md::front_matter_value;
use v2_lib::skills::{InstalledSkill, SkillSource};

fn skill(root: &Path, name: &str, source: SkillSource, commit: &str) -> InstalledSkill {
    InstalledSkill {
        kit: "phx".into(),
        name: name.into(),
        source,
        commit: Some(commit.into()),
        dir: root.join("phx").join(name),
        manifest: None,
        folder_sha: None,
    }
}

#[test]
fn front_matter_is_read_from_the_head_only() {
    let text = "---\nname: phx-a\ndescription: \"Does x\"\n---\nname: not-this";
    assert_eq!(front_matter_value(text, "name").as_deref(), Some("phx-a"));
    assert_eq!(front_matter_value(text, "description").as_deref(), Some("Does x"));
    assert_eq!(front_matter_value("name: phx-a\n", "name"), None);
}

#[test]
fn the_index_round_trips_and_upsert_replaces_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    index::write(
        root,
        &[skill(root, "phx-a", SkillSource::Foundry, "c1"), skill(root, "phx-b", SkillSource::Foundry, "c1")],
    )
    .unwrap();
    assert_eq!(index::read(root).len(), 2);
    index::upsert(root, skill(root, "phx-a", SkillSource::Foundry, "c2")).unwrap();
    let all = index::read(root);
    assert_eq!(all.len(), 2);
    let a = all.iter().find(|s| s.name == "phx-a").unwrap();
    assert_eq!(a.commit.as_deref(), Some("c2"));
    index::forget(root, "phx-a").unwrap();
    assert_eq!(index::read(root).len(), 1);
}

#[test]
fn a_missing_or_corrupt_index_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    assert!(index::read(dir.path()).is_empty());
    std::fs::write(dir.path().join(index::INDEX_FILE), "{").unwrap();
    assert!(index::read(dir.path()).is_empty());
}

#[test]
fn entries_pointing_outside_the_root_are_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut outside = skill(root, "phx-a", SkillSource::Foundry, "c1");
    outside.dir = PathBuf::from("C:/Windows");
    let bad_name = skill(root, "../x", SkillSource::Foundry, "c1");
    let mut dotted = skill(root, "phx-c", SkillSource::Foundry, "c1");
    dotted.dir = root.join("phx").join("..").join("..").join("x");
    let local = InstalledSkill { kit: "local".into(), dir: PathBuf::from("C:/Windows"), ..skill(root, "mine", SkillSource::LocalFolder, "c1") };
    index::write(root, &[outside, bad_name, dotted, local]).unwrap();
    let read = index::read(root);
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].name, "mine");
}

#[test]
fn names_are_unique_across_sources() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    index::upsert(root, skill(root, "phx-a", SkillSource::Foundry, "c1")).unwrap();
    assert!(index::name_taken_by_other_source(root, "phx-a", SkillSource::LocalFolder));
    assert!(!index::name_taken_by_other_source(root, "phx-a", SkillSource::Foundry));
}

#[test]
fn listing_is_sorted_by_kit_then_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    index::upsert(root, skill(root, "phx-b", SkillSource::Foundry, "c1")).unwrap();
    index::upsert(root, skill(root, "phx-a", SkillSource::Foundry, "c1")).unwrap();
    let names: Vec<_> = v2_lib::skills::list_installed_in(root).into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["phx-a", "phx-b"]);
    assert!(v2_lib::skills::installed_in(root, "phx-b").is_some());
}

#[test]
fn foundry_dirs_must_sit_under_root_kit_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut sibling = skill(root, "phx-a", SkillSource::Foundry, "c");
    sibling.dir = PathBuf::from(format!("{}-evil/phx/phx-a", root.display()));
    let mut at_root = skill(root, "phx-b", SkillSource::Foundry, "c");
    at_root.dir = root.to_path_buf();
    let mut other_kit = skill(root, "phx-c", SkillSource::Foundry, "c");
    other_kit.dir = root.join("otherkit").join("x");
    let good = skill(root, "phx-d", SkillSource::Foundry, "c");
    index::write(root, &[sibling, at_root, other_kit, good]).unwrap();
    let read = index::read(root);
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].name, "phx-d");
}

#[test]
fn one_bad_entry_drops_alone() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let good = serde_json::to_value(skill(root, "phx-a", SkillSource::Foundry, "c")).unwrap();
    let text = serde_json::to_string(&serde_json::json!([good, {"kit": 5}, "junk"])).unwrap();
    std::fs::write(root.join(index::INDEX_FILE), text).unwrap();
    assert_eq!(index::read(root).len(), 1);
}

#[test]
fn an_unparseable_index_is_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join(index::INDEX_FILE);
    std::fs::write(&path, "{ not json").unwrap();
    assert!(index::upsert(root, skill(root, "phx-a", SkillSource::Foundry, "c")).is_err());
    assert!(index::forget(root, "phx-a").is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"{ not json");
}

#[test]
fn a_relative_root_is_refused() {
    let root = Path::new("relative-skills");
    assert!(index::read(root).is_empty());
    assert!(index::write(root, &[]).is_err());
    assert!(!root.join(index::INDEX_FILE).exists());
}

#[test]
fn names_compare_case_insensitively() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    index::upsert(root, skill(root, "phx-a", SkillSource::Foundry, "c1")).unwrap();
    assert!(index::name_taken_by_other_source(root, "PHX-A", SkillSource::LocalFolder));
    index::upsert(root, skill(root, "PHX-A", SkillSource::Foundry, "c2")).unwrap();
    assert_eq!(index::read(root).len(), 1);
    index::forget(root, "Phx-A").unwrap();
    assert!(index::read(root).is_empty());
}

#[test]
fn local_entries_must_use_the_local_kit() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let bad = skill(root, "mine", SkillSource::LocalFolder, "c");
    let ok = InstalledSkill { kit: "local".into(), ..skill(root, "mine2", SkillSource::LocalFolder, "c") };
    index::write(root, &[bad, ok]).unwrap();
    let read = index::read(root);
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].name, "mine2");
}

#[test]
fn front_matter_handles_quotes_bom_and_nested_keys() {
    let text = "\u{feff}---\nmeta:\n  name: nested\nname: 'phx-a'\n---\n";
    assert_eq!(front_matter_value(text, "name").as_deref(), Some("phx-a"));
}

#[test]
fn installed_in_ignores_ascii_case_in_the_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    index::upsert(root, skill(root, "phx-a", SkillSource::Foundry, "c1")).unwrap();
    assert!(v2_lib::skills::installed_in(root, "PHX-A").is_some());
}
