use std::path::Path;

use v2_lib::skills::index;
use v2_lib::skills::local::{add_local, NOT_A_FOLDER, NO_SKILL_FOUND};
use v2_lib::skills::{installed_in, InstalledSkill, SkillSource, LOCAL_KIT};

fn skill(dir: &Path, folder: &str, name: &str) -> std::path::PathBuf {
    let d = dir.join(folder);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("SKILL.md"), format!("---\nname: {name}\ndescription: x\n---\n# {name}\n")).unwrap();
    d
}

#[test]
fn a_folder_of_skills_adds_each() {
    let root = tempfile::tempdir().unwrap();
    let outer = tempfile::tempdir().unwrap();
    skill(outer.path(), "phx-b", "phx-b");
    skill(outer.path(), "phx-a", "phx-a");
    std::fs::create_dir_all(outer.path().join("notes")).unwrap();
    std::fs::write(outer.path().join("notes/readme.md"), "x").unwrap();
    let got = add_local(root.path(), outer.path()).unwrap();
    assert_eq!(got.added, vec!["phx-a", "phx-b"]);
    assert!(got.skipped.is_empty());
    for n in ["phx-a", "phx-b"] {
        let rec = installed_in(root.path(), n).unwrap();
        assert_eq!(rec.source, SkillSource::LocalFolder);
        assert_eq!(rec.kit, LOCAL_KIT);
        assert_eq!(rec.commit, None);
        assert!(rec.dir.join("SKILL.md").is_file());
        assert!(rec.dir.ends_with(n));
        assert!(!rec.dir.to_string_lossy().starts_with(r"\\?\"));
    }
}

#[test]
fn a_single_skill_folder_adds_itself_by_its_front_matter_name() {
    let root = tempfile::tempdir().unwrap();
    let outer = tempfile::tempdir().unwrap();
    skill(outer.path(), "whatever", "phx-c");
    let got = add_local(root.path(), &outer.path().join("whatever")).unwrap();
    assert_eq!(got.added, vec!["phx-c"]);
    assert!(installed_in(root.path(), "phx-c").unwrap().dir.ends_with("whatever"));
}

#[test]
fn nothing_to_add_says_so() {
    let root = tempfile::tempdir().unwrap();
    let empty = tempfile::tempdir().unwrap();
    assert_eq!(add_local(root.path(), empty.path()).unwrap_err(), NO_SKILL_FOUND);
    let file = empty.path().join("f.txt");
    std::fs::write(&file, "x").unwrap();
    assert_eq!(add_local(root.path(), &file).unwrap_err(), NOT_A_FOLDER);
    assert_eq!(add_local(root.path(), &empty.path().join("missing")).unwrap_err(), NOT_A_FOLDER);
}

#[test]
fn a_refused_manifest_or_taken_name_is_skipped_with_its_reason() {
    let root = tempfile::tempdir().unwrap();
    let outer = tempfile::tempdir().unwrap();
    let a = skill(outer.path(), "phx-a", "phx-a");
    std::fs::write(a.join("tcm.json"), r#"{"schema":1,"skill":"phx-a","replaces":{"x":"no_such_tool"}}"#).unwrap();
    skill(outer.path(), "phx-b", "phx-b");
    skill(outer.path(), "phx-c", "phx-c");
    index::upsert(
        root.path(),
        InstalledSkill {
            kit: "qa-kit".into(),
            name: "phx-b".into(),
            source: SkillSource::Foundry,
            commit: Some("c".into()),
            dir: root.path().join("qa-kit/phx-b/c"),
            manifest: None,
            folder_sha: None,
        },
    )
    .unwrap();
    let got = add_local(root.path(), outer.path()).unwrap();
    assert_eq!(got.added, vec!["phx-c"]);
    assert_eq!(got.skipped.len(), 2);
    assert_eq!(got.skipped[0].name, "phx-a");
    assert!(got.skipped[0].reason.contains("no_such_tool"), "{:?}", got.skipped[0]);
    assert!(got.skipped[0].reason.contains("was not added"), "{:?}", got.skipped[0]);
    assert!(!got.skipped[0].reason.contains("not installed"), "{:?}", got.skipped[0]);
    assert_eq!(got.skipped[1].name, "phx-b");
    assert!(got.skipped[1].reason.contains("phr-foundry"), "{:?}", got.skipped[1]);
}

#[test]
fn nothing_is_copied_into_the_library() {
    let root = tempfile::tempdir().unwrap();
    let outer = tempfile::tempdir().unwrap();
    skill(outer.path(), "phx-a", "phx-a");
    add_local(root.path(), outer.path()).unwrap();
    let names: Vec<_> =
        std::fs::read_dir(root.path()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    assert_eq!(names, vec!["index.json"]);
}

#[test]
fn re_adding_replaces_the_earlier_record() {
    let root = tempfile::tempdir().unwrap();
    let one = tempfile::tempdir().unwrap();
    let two = tempfile::tempdir().unwrap();
    skill(one.path(), "x", "phx-a");
    skill(two.path(), "y", "phx-a");
    add_local(root.path(), &one.path().join("x")).unwrap();
    add_local(root.path(), &two.path().join("y")).unwrap();
    let all = index::read(root.path());
    assert_eq!(all.len(), 1);
    assert!(all[0].dir.ends_with("y"));
}

#[test]
fn two_folders_with_one_name_add_the_first_and_skip_the_rest() {
    let root = tempfile::tempdir().unwrap();
    let outer = tempfile::tempdir().unwrap();
    skill(outer.path(), "a-folder", "phx-a");
    skill(outer.path(), "b-folder", "PHX-A");
    let got = add_local(root.path(), outer.path()).unwrap();
    assert_eq!(got.added, vec!["phx-a"]);
    assert_eq!(got.skipped.len(), 1);
    let reason = &got.skipped[0].reason;
    assert!(reason.contains("Another folder here is also called PHX-A"), "{reason}");
    assert!(reason.contains("Rename one, then add the folder again."), "{reason}");
    assert!(installed_in(root.path(), "phx-a").unwrap().dir.ends_with("a-folder"));
}

#[test]
fn a_file_that_is_not_text_says_what_to_try() {
    let root = tempfile::tempdir().unwrap();
    let outer = tempfile::tempdir().unwrap();
    let d = outer.path().join("bin");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("SKILL.md"), [0xff, 0xfe, 0x00, 0xc3, 0x28]).unwrap();
    let got = add_local(root.path(), &d).unwrap();
    assert!(got.added.is_empty());
    let reason = &got.skipped[0].reason;
    assert!(reason.contains("not text") && reason.contains("Check the file, then add the folder again."), "{reason}");
}

#[test]
fn an_unreadable_manifest_points_at_the_logs() {
    let root = tempfile::tempdir().unwrap();
    let outer = tempfile::tempdir().unwrap();
    let d = skill(outer.path(), "phx-a", "phx-a");
    std::fs::create_dir_all(d.join("tcm.json")).unwrap();
    let got = add_local(root.path(), &d).unwrap();
    assert!(got.added.is_empty());
    let reason = &got.skipped[0].reason;
    assert!(reason.contains("could not be read") && reason.contains("Settings → Logs has the details."), "{reason}");
}
