use std::cell::RefCell;
use v2_lib::ai_tools::{project_command_dir, with_experimental_asking, COMMAND_MARKER, SKILL_COMMANDS};
use v2_lib::commands::skill_folder_sync::{apply_change, sync_all};
use v2_lib::commands::skill_folders::{FILES_FAILED, SAVE_FAILED};
use v2_lib::skill_folders::SkillFolder;

fn eff() -> Vec<String> { with_experimental_asking(vec![], true, true) }
fn sf(p: &std::path::Path, enabled: bool) -> SkillFolder { SkillFolder { path: p.to_string_lossy().into(), enabled } }
fn cmd(root: &std::path::Path, stem: &str) -> std::path::PathBuf { project_command_dir(&root.to_string_lossy()).join(format!("{stem}.md")) }

#[test]
fn switching_on_registers_then_writes() {
    let d = tempfile::tempdir().unwrap();
    let calls = RefCell::new(Vec::<String>::new());
    let reg = |p: &str| { calls.borrow_mut().push(p.to_string()); Ok(()) };
    apply_change(&[], &[sf(d.path(), true)], Some(&eff()), &reg).unwrap();
    assert_eq!(*calls.borrow(), vec![d.path().to_string_lossy().to_string()]);
    for s in SKILL_COMMANDS { assert!(cmd(d.path(), s).exists(), "{s}"); }
}

#[test]
fn a_failed_registration_writes_no_command_there_and_carries_on() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let bad = a.path().to_string_lossy().to_string();
    let reg = |p: &str| if p == bad { Err("cli failed".to_string()) } else { Ok(()) };
    let got = apply_change(&[], &[sf(a.path(), true), sf(b.path(), true)], Some(&eff()), &reg);
    assert!(got.is_err());
    assert!(!cmd(a.path(), "generate-test-cases").exists());
    assert!(cmd(b.path(), "generate-test-cases").exists());
}

#[test]
fn switching_off_or_removing_takes_only_tcms_skill_files() {
    let d = tempfile::tempdir().unwrap();
    let ok = |_: &str| Ok(());
    apply_change(&[], &[sf(d.path(), true)], Some(&eff()), &ok).unwrap();
    let dir = project_command_dir(&d.path().to_string_lossy());
    std::fs::write(dir.join("begin-test-case-writing.md"), COMMAND_MARKER).unwrap();
    std::fs::write(dir.join("mine.md"), "mine").unwrap();
    apply_change(&[sf(d.path(), true)], &[sf(d.path(), false)], None, &ok).unwrap();
    for s in SKILL_COMMANDS { assert!(!cmd(d.path(), s).exists(), "{s}"); }
    assert!(dir.join("begin-test-case-writing.md").exists() && dir.join("mine.md").exists());
    apply_change(&[], &[sf(d.path(), true)], Some(&eff()), &ok).unwrap();
    apply_change(&[sf(d.path(), true)], &[], None, &ok).unwrap();
    for s in SKILL_COMMANDS { assert!(!cmd(d.path(), s).exists(), "removed: {s}"); }
}

#[test]
fn without_the_bridge_only_removals_happen() {
    let d = tempfile::tempdir().unwrap();
    let reg = |_: &str| Ok(());
    apply_change(&[], &[sf(d.path(), true)], None, &reg).unwrap();
    assert!(!cmd(d.path(), "generate-test-cases").exists(), "written at the next sync, not on a guess");
}

#[test]
fn a_folder_gone_from_disk_is_not_made_again() {
    let d = tempfile::tempdir().unwrap();
    let gone = d.path().join("gone");
    sync_all(&[sf(&gone, true)], &eff()).unwrap();
    assert!(!gone.exists());
    let reg = |_: &str| panic!("a missing folder is not registered");
    apply_change(&[], &[sf(&gone, true)], Some(&eff()), &reg).unwrap();
    apply_change(&[sf(&gone, true)], &[], None, &reg).unwrap();
    assert!(!gone.exists());
}

#[test]
fn sync_all_writes_only_switched_on_folders() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    sync_all(&[sf(a.path(), true), sf(b.path(), false)], &eff()).unwrap();
    assert!(cmd(a.path(), "generate-test-cases").exists());
    assert!(!cmd(b.path(), "generate-test-cases").exists());
}

#[test]
fn every_skill_folder_command_checks_experimental_and_the_build() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/commands/skill_folders.rs")).unwrap();
    for f in ["pub async fn skill_folders_add(", "pub async fn skill_folders_remove(", "pub async fn skill_folders_set_enabled("] {
        let at = src.find(f).unwrap_or_else(|| panic!("{f}"));
        let body = &src[at..(at + 600).min(src.len())];
        assert!(body.contains("experimental::require()") && body.contains("not_in_dev()"), "{f}");
    }
    for s in [SAVE_FAILED, FILES_FAILED] {
        assert!(s.ends_with("Settings → Logs has the details.") && !s.contains(":\\"), "{s}");
    }
}
