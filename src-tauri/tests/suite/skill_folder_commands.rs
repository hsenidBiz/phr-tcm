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
