//! Finding Claude Desktop's own copy of Claude Code. Every root is a temp
//! folder passed in: nothing here reads this computer's AppData.

use std::fs;
use std::path::{Path, PathBuf};

use v2_lib::claude_cli::{at_desktop_app, first_of, Found, NOT_FOUND_LOG};

use crate::serial;

fn exe(dir: &Path) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let p = dir.join("claude.exe");
    fs::write(&p, "").unwrap();
    p
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// `appdata`, `localappdata` under one temp folder.
fn roots() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("Roaming");
    let l = tmp.path().join("Local");
    fs::create_dir_all(&a).unwrap();
    fs::create_dir_all(&l).unwrap();
    (tmp, a, l)
}

fn find(a: &Path, l: &Path) -> Option<PathBuf> {
    at_desktop_app(&s(a), &s(l))
}

#[test]
fn nothing_there_is_not_found() {
    let (_t, a, l) = roots();
    assert_eq!(find(&a, &l), None);
    assert_eq!(at_desktop_app("", ""), None);
}

#[test]
fn the_newest_version_wins_in_both_layouts() {
    let (_t, a, l) = roots();
    let code = a.join("Claude").join("claude-code");
    exe(&code.join("2.1.9"));
    let newer = exe(&code.join("2.1.10").join("30b9c0b19dc4"));
    assert_eq!(find(&a, &l), Some(newer), "2.1.10 is newer than 2.1.9");
    let direct = exe(&code.join("2.1.358"));
    exe(&code.join("2.1.358").join("aaaa"));
    assert_eq!(find(&a, &l), Some(direct), "claude.exe in the version folder comes first");
}

#[test]
fn junk_folders_and_a_missing_exe_are_passed_over() {
    let (_t, a, l) = roots();
    let code = a.join("Claude").join("claude-code");
    exe(&code.join("latest"));
    exe(&code.join("9.9.9-not a version"));
    exe(&code.join("9.0.0").join("one").join("two"));
    fs::create_dir_all(code.join("8.0.0").join("empty")).unwrap();
    fs::create_dir_all(code.join("7.0.0").join("claude.exe")).unwrap();
    fs::write(code.join("6.0.0"), "a file, not a folder").unwrap();
    assert_eq!(find(&a, &l), None);
    let real = exe(&code.join("1.0.0"));
    assert_eq!(find(&a, &l), Some(real));
}

#[test]
fn a_packaged_app_keeps_its_own_copy() {
    let (_t, a, l) = roots();
    let packaged = |name: &str| {
        l.join("Packages").join(name).join("LocalCache").join("Roaming").join("Claude").join("claude-code")
    };
    exe(&packaged("Other_abc").join("9.9.9"));
    assert_eq!(find(&a, &l), None, "only Claude_ packages");
    let inside = exe(&packaged("Claude_pzs8sxrjxfjjc").join("2.1.358").join("30b9c0b19dc4"));
    assert_eq!(find(&a, &l), Some(inside));
}

#[test]
fn the_newest_version_wins_across_every_folder() {
    let (_t, a, l) = roots();
    let plain = a.join("Claude").join("claude-code");
    let packaged = |name: &str| {
        l.join("Packages").join(name).join("LocalCache").join("Roaming").join("Claude").join("claude-code")
    };
    exe(&plain.join("2.0.0"));
    let newer = exe(&packaged("Claude_a").join("2.1.358").join("30b9c0b19dc4"));
    assert_eq!(find(&a, &l), Some(newer), "an old copy in APPDATA does not beat a newer packaged one");
    let newest = exe(&packaged("Claude_b").join("2.2.0"));
    assert_eq!(find(&a, &l), Some(newest), "nor does an earlier package");
    let ahead = exe(&plain.join("3.0.0"));
    assert_eq!(find(&a, &l), Some(ahead));
}

#[test]
fn equal_versions_keep_the_appdata_copy() {
    let (_t, a, l) = roots();
    let plain = exe(&a.join("Claude").join("claude-code").join("2.1.0").join("zzzz"));
    exe(&l.join("Packages/Claude_a/LocalCache/Roaming/Claude/claude-code/2.1.0"));
    assert_eq!(find(&a, &l), Some(plain));
}

#[test]
fn a_version_without_claude_falls_back_to_the_next_newest_anywhere() {
    let (_t, a, l) = roots();
    let plain = a.join("Claude").join("claude-code");
    fs::create_dir_all(plain.join("3.0.0").join("empty")).unwrap();
    let older = exe(&plain.join("1.0.0"));
    assert_eq!(find(&a, &l), Some(older));
    let between = exe(&l.join("Packages/Claude_a/LocalCache/Roaming/Claude/claude-code/2.0.0"));
    assert_eq!(find(&a, &l), Some(between));
}

#[cfg(windows)]
#[test]
fn links_are_not_followed() {
    let (t, a, l) = roots();
    let elsewhere = t.path().join("elsewhere");
    exe(&elsewhere);
    let code = a.join("Claude").join("claude-code");
    fs::create_dir_all(&code).unwrap();
    let status = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(code.join("3.0.0"))
        .arg(&elsewhere)
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success(), "the junction was made");
    assert_eq!(find(&a, &l), None);
}

#[test]
fn an_installed_claude_beats_desktop_and_path_does_too() {
    let p = |n: &str| Some(PathBuf::from(n));
    assert_eq!(
        first_of(|| p("native"), || p("path"), || p("desktop")),
        Some(Found { program: "native".into(), desktop: false })
    );
    assert_eq!(
        first_of(|| None, || p("path"), || p("desktop")),
        Some(Found { program: "path".into(), desktop: false })
    );
    assert_eq!(
        first_of(|| None, || None, || p("desktop")),
        Some(Found { program: "desktop".into(), desktop: true })
    );
}

#[test]
fn a_miss_is_logged_with_no_user_path() {
    let _g = serial::log_tail();
    assert_eq!(first_of(|| None, || None, || None), None);
    let tail = v2_lib::applog::recent(50);
    assert!(tail.iter().any(|line| format!("{line:?}").contains(NOT_FOUND_LOG)), "{tail:?}");
    for word in ["install folder", "PATH", "Claude Desktop"] {
        assert!(NOT_FOUND_LOG.contains(word), "{word}");
    }
    assert!(!NOT_FOUND_LOG.contains('\\') && !NOT_FOUND_LOG.contains(":/"));
}

#[test]
fn the_moved_data_folder_is_searched() {
    let (_t, a, l) = roots();
    let moved = exe(&l.join("Claude-Data").join("claude_abc").join("claude-code").join("2.1.0"));
    assert_eq!(find(&a, &l), Some(moved));
}

#[test]
fn a_newer_copy_in_the_moved_folder_beats_the_appdata_one() {
    let (_t, a, l) = roots();
    exe(&a.join("Claude").join("claude-code").join("2.0.0"));
    let newer = exe(&l.join("Claude-Data").join("claude_abc").join("claude-code").join("2.1.0"));
    assert_eq!(find(&a, &l), Some(newer));
}
