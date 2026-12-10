//! The skill commands (`generate-test-cases`, `convert-skill`) are not part of the
//! ordinary command set: a skill folder keeps them, the machine-wide and
//! repository sets drop TCM's own copies. Temp folders only.

use v2_lib::ai_tools::{with_experimental, with_experimental_asking, COMMAND_MARKER, SKILL_COMMANDS};
use v2_lib::commands::ai_tools::{
    remove_commands_for, remove_skill_commands_in, write_commands_for, write_skill_commands_with,
};

fn eff_on() -> Vec<String> {
    with_experimental_asking(vec![], true, true)
}

fn has(d: &std::path::Path, stem: &str) -> bool {
    d.join(format!("{stem}.md")).exists()
}

#[test]
fn the_ordinary_set_never_carries_the_skill_commands() {
    let d = tempfile::tempdir().unwrap();
    write_commands_for(d.path(), &eff_on(), false).unwrap();
    assert!(has(d.path(), "begin-test-case-writing"));
    for s in SKILL_COMMANDS {
        assert!(!has(d.path(), s), "{s}");
    }
}

#[test]
fn the_old_machine_wide_copy_goes_but_a_strangers_file_stays() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("generate-test-cases.md"), format!("old\n{COMMAND_MARKER}\n")).unwrap();
    std::fs::write(d.path().join("convert-skill.md"), "mine").unwrap();
    write_commands_for(d.path(), &eff_on(), false).unwrap();
    assert!(!has(d.path(), "generate-test-cases"));
    assert_eq!(std::fs::read_to_string(d.path().join("convert-skill.md")).unwrap(), "mine");
    // Unregistering takes an old skill copy as well, never the stranger's file.
    std::fs::write(d.path().join("generate-test-cases.md"), COMMAND_MARKER).unwrap();
    remove_commands_for(d.path(), false).unwrap();
    assert!(!has(d.path(), "generate-test-cases"));
    assert_eq!(std::fs::read_to_string(d.path().join("convert-skill.md")).unwrap(), "mine");
}

#[test]
fn a_skill_folder_that_is_also_a_repository_keeps_both_sets() {
    let d = tempfile::tempdir().unwrap();
    write_skill_commands_with(d.path(), &eff_on()).unwrap();
    write_commands_for(d.path(), &eff_on(), true).unwrap();
    for s in SKILL_COMMANDS {
        assert!(has(d.path(), s), "the ordinary sync swept {s}");
    }
    remove_skill_commands_in(d.path()).unwrap();
    for s in SKILL_COMMANDS {
        assert!(!has(d.path(), s), "{s}");
    }
    assert!(has(d.path(), "begin-test-case-writing"), "switching the skill off took an ordinary command");
}

#[test]
fn the_skill_set_follows_experimental_and_leaves_a_strangers_file() {
    let d = tempfile::tempdir().unwrap();
    write_skill_commands_with(d.path(), &with_experimental(vec![], false)).unwrap();
    for s in SKILL_COMMANDS {
        assert!(!has(d.path(), s));
    }
    write_skill_commands_with(d.path(), &eff_on()).unwrap();
    for s in SKILL_COMMANDS {
        assert!(has(d.path(), s));
    }
    write_skill_commands_with(d.path(), &with_experimental(vec![], false)).unwrap();
    for s in SKILL_COMMANDS {
        assert!(!has(d.path(), s), "Experimental off takes {s}");
    }
    std::fs::write(d.path().join("generate-test-cases.md"), "mine").unwrap();
    let err = write_skill_commands_with(d.path(), &eff_on()).unwrap_err();
    assert!(err.contains("not written by this app"), "{err}");
    assert_eq!(std::fs::read_to_string(d.path().join("generate-test-cases.md")).unwrap(), "mine");
}

#[test]
fn removing_the_skill_set_keeps_the_folder_when_something_else_is_there() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("tcm");
    write_skill_commands_with(&dir, &eff_on()).unwrap();
    std::fs::write(dir.join("notes.md"), "mine").unwrap();
    remove_skill_commands_in(&dir).unwrap();
    assert!(dir.join("notes.md").exists());
    std::fs::remove_file(dir.join("notes.md")).unwrap();
    write_skill_commands_with(&dir, &eff_on()).unwrap();
    remove_skill_commands_in(&dir).unwrap();
    assert!(!dir.exists(), "an empty tcm folder goes");
}

#[test]
fn an_old_machine_wide_skill_copy_is_swept_by_the_sync_but_never_the_folder_or_a_strangers_file() {
    let home = tempfile::tempdir().unwrap();
    let dir = v2_lib::ai_tools::command_dir(&home.path().to_string_lossy());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("generate-test-cases.md"), format!("old\n{COMMAND_MARKER}\n")).unwrap();
    std::fs::write(dir.join("convert-skill.md"), "mine").unwrap();
    std::fs::write(dir.join("gen-tests.md"), format!("ordinary\n{COMMAND_MARKER}\n")).unwrap();
    v2_lib::commands::ai_tools::sweep_old_global_skill_commands(&home.path().to_string_lossy());
    assert!(!has(&dir, "generate-test-cases"));
    assert_eq!(std::fs::read_to_string(dir.join("convert-skill.md")).unwrap(), "mine");
    assert!(has(&dir, "gen-tests"), "an ordinary command is not this sweep's business");
    // The folder stays even when the sweep empties it: its presence says "registered machine-wide".
    std::fs::remove_file(dir.join("convert-skill.md")).unwrap();
    std::fs::remove_file(dir.join("gen-tests.md")).unwrap();
    v2_lib::commands::ai_tools::sweep_old_global_skill_commands(&home.path().to_string_lossy());
    assert!(dir.is_dir());
    // Nothing there at all is fine too.
    let empty = tempfile::tempdir().unwrap();
    v2_lib::commands::ai_tools::sweep_old_global_skill_commands(&empty.path().to_string_lossy());
}

#[test]
fn removing_the_ordinary_set_with_the_skill_copies_kept_leaves_them() {
    let d = tempfile::tempdir().unwrap();
    write_skill_commands_with(d.path(), &eff_on()).unwrap();
    write_commands_for(d.path(), &eff_on(), true).unwrap();
    remove_commands_for(d.path(), true).unwrap();
    assert!(!has(d.path(), "begin-test-case-writing"), "the ordinary set goes");
    for s in SKILL_COMMANDS {
        assert!(has(d.path(), s), "{s} must stay");
    }
    remove_commands_for(d.path(), false).unwrap();
    assert!(!has(d.path(), "generate-test-cases"));
}

#[test]
fn removing_tcm_from_a_switched_on_skill_folder_keeps_its_registration() {
    use v2_lib::commands::ai_tools::keeps_skill_folder_registration as keeps;
    use v2_lib::skill_folders::SkillFolder;
    let d = tempfile::tempdir().unwrap();
    let root = d.path().to_string_lossy().to_string();
    let on = [SkillFolder { path: root.clone(), enabled: true }];
    let off = [SkillFolder { path: root.clone(), enabled: false }];
    assert!(keeps(&on, &root, "tcm"));
    assert!(!keeps(&off, &root, "tcm"), "a switched-off folder is an ordinary repository");
    assert!(!keeps(&[], &root, "tcm"));
    assert!(!keeps(&on, &root, "something-else"), "only TCM's own server");
    assert!(!keeps(&on, &d.path().join("other").to_string_lossy(), "tcm"));
}

#[test]
fn nothing_wanted_creates_no_folder_and_still_sweeps() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join(".claude").join("commands").join("tcm");
    write_skill_commands_with(&dir, &with_experimental_asking(vec![], false, false)).unwrap();
    assert!(!dir.exists(), "no empty command folder");
    write_skill_commands_with(&dir, &eff_on()).unwrap();
    assert!(has(&dir, "generate-test-cases"));
    write_skill_commands_with(&dir, &with_experimental_asking(vec![], false, false)).unwrap();
    assert!(!has(&dir, "generate-test-cases"), "an old copy still goes");
}

#[test]
fn a_renamed_command_never_stands_in_for_a_skill_command() {
    let d = tempfile::tempdir().unwrap();
    let got = v2_lib::ai_tools::renamed_files_in(d.path(), &[], &[("old-gen", "generate-test-cases"), ("old-conv", "convert-skill"), ("old-gt", "gen-tests")]);
    let names: Vec<_> = got.iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().to_string()).collect();
    assert_eq!(names, vec!["old-gt.md"]);
}

#[test]
fn the_skill_writer_reports_no_path() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("generate-test-cases.md"), "mine").unwrap();
    let e = write_skill_commands_with(d.path(), &eff_on()).unwrap_err();
    assert!(!e.contains(&*d.path().to_string_lossy()) && !e.contains("generate-test-cases"), "{e}");
}
