use std::path::{Path, PathBuf};

use v2_lib::skills::drift::{check, check_with, TcmState, OLD_SKILL};

const HOST: &str = "phx-test-case-generation";

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/skills").join(name)
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let dest = to.join(e.file_name());
        if e.path().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

/// A copy of a published skill's files in a temp folder.
fn copy_of(name: &str) -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join(name);
    copy_dir(&fixture(name), &dir);
    (t, dir)
}

fn skill_with(text: &str) -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join(HOST);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("SKILL.md"), text).unwrap();
    (t, dir)
}

fn reason(state: TcmState) -> String {
    match state {
        TcmState::NotReady { reason } => reason,
        other => panic!("expected NotReady, got {other:?}"),
    }
}

#[test]
fn the_12_december_skills_are_ready_for_tcm() {
    for name in ["phx-test-case-generation", "phx-test-analysis", "phx-test-design"] {
        assert_eq!(check(&fixture(name), name), TcmState::Ready, "{name}");
    }
    // the host together with the skills it uses
    let used = |n: &str| Some(fixture(n));
    assert_eq!(check_with(&fixture(HOST), HOST, &used), TcmState::Ready);
}

/// The example of phx-test-design with `extra` as its first member.
fn design_with(extra: &str) -> (tempfile::TempDir, PathBuf) {
    let (t, dir) = copy_of("phx-test-design");
    let p = dir.join("scripts/example.json");
    let text = std::fs::read_to_string(&p).unwrap();
    std::fs::write(&p, text.replacen('{', &format!("{{\n  {extra},"), 1)).unwrap();
    (t, dir)
}

#[test]
fn a_skill_whose_example_still_has_an_area_is_older() {
    for extra in [r#""area": "My Documents""#, r#""area_slug": "my-documents""#] {
        let (_t, dir) = design_with(extra);
        assert_eq!(reason(check(&dir, "phx-test-design")), OLD_SKILL, "{extra}");
    }
}

#[test]
fn a_skill_md_that_passes_area_is_older() {
    let (_t, dir) = copy_of(HOST);
    let p = dir.join("SKILL.md");
    let mut text = std::fs::read_to_string(&p).unwrap();
    text.push_str("\n`workspace.py names --area X`\n");
    std::fs::write(&p, text).unwrap();
    assert_eq!(reason(check(&dir, HOST)), OLD_SKILL);
}

#[test]
fn a_host_using_an_older_design_skill_is_not_ready() {
    let (_t, old_design) = design_with(r#""area": "My Documents""#);
    let used = |n: &str| if n == "phx-test-design" { Some(old_design.clone()) } else { Some(fixture(n)) };
    assert_eq!(reason(check_with(&fixture(HOST), HOST, &used)), OLD_SKILL);
}

#[test]
fn uncovered_call_is_not_ready() {
    let (_t, dir) = skill_with("Run `workspace.py rebuild --dir x` first.");
    let r = reason(check(&dir, HOST));
    assert!(r.contains("scripts/workspace.py rebuild"), "{r}");
    assert!(r.contains("does not replace yet"), "{r}");

    // the long form, and a script the map has never heard of
    let (_t, dir) = skill_with("python \"<this skill's folder>/scripts/workspace.py\" nuke --dir x");
    assert!(reason(check(&dir, HOST)).contains("scripts/workspace.py nuke"));
    let (_t, dir) = skill_with("python \"<f>/scripts/evil.py\" a b");
    assert!(reason(check(&dir, HOST)).contains("scripts/evil.py"));
    // a covered call is fine
    let (_t, dir) = skill_with("Run `workspace.py setup \"<page>\"`, then `ado.py whoami`.");
    assert_eq!(check(&dir, HOST), TcmState::Ready);
}

#[test]
fn calls_in_references_and_templates_count_but_other_files_do_not() {
    let (_t, dir) = skill_with("# ok");
    std::fs::create_dir_all(dir.join("references/deep")).unwrap();
    std::fs::write(dir.join("references/deep/a.md"), "see `workspace.py rebuild`").unwrap();
    assert!(reason(check(&dir, HOST)).contains("rebuild"));
    std::fs::remove_file(dir.join("references/deep/a.md")).unwrap();
    std::fs::create_dir_all(dir.join("templates")).unwrap();
    std::fs::write(dir.join("templates/t.md"), "`workspace.py rebuild`").unwrap();
    assert!(reason(check(&dir, HOST)).contains("rebuild"));
    std::fs::remove_file(dir.join("templates/t.md")).unwrap();
    // README and INSTALL are never read
    std::fs::write(dir.join("README.md"), "`workspace.py rebuild` and scripts/ado.py | every call").unwrap();
    std::fs::write(dir.join("INSTALL.md"), "scripts/zzz.py go").unwrap();
    assert_eq!(check(&dir, HOST), TcmState::Ready);
}

#[test]
fn flags_are_not_commands() {
    let (_t, dir) = skill_with(
        "python \"<f>/scripts/flowkit.py\" a.json b.svg\n\
         `workspace.py --help`\n\
         `workspace.py` and `ado.py` stand for these\n\
         Only `workspace.py` writes it.\n\
         python \"<f>/scripts/workspace.py\" <command> --dir \"<workspace>\"\n\
         | `scripts/ado.py` | every call |\n\
         python \"<f>/scripts/pairwise.py\" \"Size=S,M\" \"C=A,B\"\n",
    );
    assert_eq!(check(&dir, HOST), TcmState::Ready);
}

#[test]
fn refused_example_is_not_ready() {
    let (_t, dir) = copy_of("phx-test-analysis");
    assert_eq!(check(&dir, "phx-test-analysis"), TcmState::Ready);
    std::fs::write(dir.join("scripts/example.json"), r#"{"nodes": "not a list"}"#).unwrap();
    assert_eq!(
        reason(check(&dir, "phx-test-analysis")),
        "The skill's example diagram data no longer matches what Test Case Manager draws."
    );
    std::fs::write(dir.join("scripts/example.json"), "not json").unwrap();
    assert!(reason(check(&dir, "phx-test-analysis")).contains("example diagram data"));

    let (_t, dir) = copy_of("phx-test-design");
    std::fs::write(dir.join("scripts/example.json"), "[]").unwrap();
    assert!(reason(check(&dir, "phx-test-design")).contains("example diagram data"));

    // the host reports a used skill's refused example
    let (_t2, bad) = copy_of("phx-test-analysis");
    std::fs::write(bad.join("scripts/example.json"), "{}").unwrap();
    let used = |n: &str| (n == "phx-test-analysis").then(|| bad.clone());
    assert!(reason(check_with(&fixture(HOST), HOST, &used)).contains("example diagram data"));
}

#[test]
fn unknown_skill_has_no_tools() {
    let (_t, dir) = skill_with("`workspace.py rebuild`");
    assert_eq!(check(&dir, "my-own-skill"), TcmState::NoTools);
    // nothing is read for it, so even a missing folder is NoTools
    assert_eq!(check(&dir.join("gone"), "my-own-skill"), TcmState::NoTools);
}

#[test]
fn used_skill_maps_through_host() {
    // a used skill is checked against the host's map: its calls are covered, an unknown one is not
    let (_t, dir) = copy_of("phx-test-design");
    assert_eq!(check(&dir, "phx-test-design"), TcmState::Ready);
    std::fs::write(dir.join("references/extra.md"), "run `mindkit2.py go` or scripts/other.py").unwrap();
    let r = reason(check(&dir, "phx-test-design"));
    assert!(r.contains("scripts/mindkit2.py") && !r.contains("scripts/mindkit2.py go"), "{r}");
}

#[test]
fn a_missing_folder_or_big_file_is_not_ready_not_a_panic() {
    let t = tempfile::tempdir().unwrap();
    assert!(reason(check(&t.path().join("gone"), HOST)).contains("folder"));
    let (_t, dir) = skill_with("# ok");
    std::fs::create_dir_all(dir.join("references")).unwrap();
    std::fs::write(dir.join("references/big.md"), vec![b'a'; 600 * 1024]).unwrap();
    assert!(reason(check(&dir, HOST)).contains("could not be read"));
    std::fs::remove_file(dir.join("references/big.md")).unwrap();
    for i in 0..201 {
        std::fs::write(dir.join(format!("references/f{i}.md")), "x").unwrap();
    }
    assert!(reason(check(&dir, HOST)).contains("more files"));
}

/// A junction (Windows) or symlink at `link` pointing at `target`; asserts it was made.
fn link_dir(link: &Path, target: &Path) {
    #[cfg(windows)]
    {
        let out = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(link.to_string_lossy().replace('/', "\\")).arg(target).output().unwrap();
        assert!(out.status.success(), "mklink failed: {}", String::from_utf8_lossy(&out.stderr));
    }
    #[cfg(not(windows))]
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[test]
fn a_linked_folder_is_not_followed() {
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("x.md"), "`workspace.py rebuild`").unwrap();

    // references/ itself
    let (_t, dir) = skill_with("# ok");
    link_dir(&dir.join("references"), outside.path());
    assert_eq!(check(&dir, HOST), TcmState::Ready);

    // templates/ itself
    let (_t, dir) = skill_with("# ok");
    link_dir(&dir.join("templates"), outside.path());
    assert_eq!(check(&dir, HOST), TcmState::Ready);

    // a folder nested in references/
    let (_t, dir) = skill_with("# ok");
    std::fs::create_dir_all(dir.join("references")).unwrap();
    link_dir(&dir.join("references/deep"), outside.path());
    assert_eq!(check(&dir, HOST), TcmState::Ready);
}

#[test]
fn a_linked_scripts_folder_is_not_read_for_the_example() {
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("example.json"), "{}").unwrap();
    let (_t, dir) = copy_of("phx-test-analysis");
    std::fs::remove_dir_all(dir.join("scripts")).unwrap();
    link_dir(&dir.join("scripts"), outside.path());
    // the refused example outside is never read
    assert_eq!(check(&dir, "phx-test-analysis"), TcmState::Ready);
}

#[test]
fn a_huge_command_word_gives_a_short_reason() {
    let long = "a".repeat(10_000);
    let (_t, dir) = skill_with(&format!("`workspace.py {long}`"));
    let r = reason(check(&dir, HOST));
    assert!(r.len() < 160, "{}", r.len());
    let (_t, dir) = skill_with(&format!("scripts/{long}.py go"));
    let r = reason(check(&dir, HOST));
    assert!(r.len() < 160, "{}", r.len());
}

#[test]
fn too_many_entries_is_not_ready() {
    let (_t, dir) = skill_with("# ok");
    std::fs::create_dir_all(dir.join("references")).unwrap();
    for i in 0..2001 {
        std::fs::write(dir.join(format!("references/f{i}.txt")), "x").unwrap();
    }
    assert!(reason(check(&dir, HOST)).contains("more files"));
}

