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
    let local = InstalledSkill { dir: PathBuf::from("C:/Windows"), ..skill(root, "mine", SkillSource::LocalFolder, "c1") };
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
