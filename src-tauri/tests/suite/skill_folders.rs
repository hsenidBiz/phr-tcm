use v2_lib::skill_folders::{changed, command_dir_is_on, covers, is_within, same_path, FolderChange, SkillFolder, NOT_A_SKILL_FOLDER, NOT_FOUND, TOO_WIDE};

fn on(p: &str) -> SkillFolder { SkillFolder { path: p.into(), enabled: true } }
fn off(p: &str) -> SkillFolder { SkillFolder { path: p.into(), enabled: false } }

#[test]
fn spellings_of_one_folder_are_the_same() {
    assert!(same_path(r"C:\Work\Proj", "c:/work/proj/"));
    assert!(same_path(r"C:\Work\Proj\\", r"\\?\C:\Work\Proj"));
    assert!(same_path(r"C:\Users\Jöhn\My Work", r"c:\users\JÖHN\my work"));
    assert!(!same_path(r"C:\Work\Proj", r"C:\Work\Project"));
}

#[test]
fn inside_means_the_folder_or_below_never_a_sibling() {
    assert!(is_within(r"C:\Work\Proj", r"C:\Work\Proj"));
    assert!(is_within("c:/work/proj/sub/deeper", r"C:\Work\Proj\"));
    assert!(!is_within(r"C:\Work\Project", r"C:\Work\Proj"));
    assert!(!is_within(r"C:\Work", r"C:\Work\Proj"));
}

#[test]
fn only_a_switched_on_folder_covers() {
    let list = vec![on(r"C:\A"), off(r"C:\B")];
    assert!(covers(&list, r"C:\A\x"));
    assert!(!covers(&list, r"C:\B"));
    assert!(!covers(&[], r"C:\A"));
}

#[test]
fn adding_dedupes_by_spelling_and_switches_on() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().to_string_lossy().to_string();
    let home = r"C:\NotHere";
    let once = changed(&[], &FolderChange::Add(p.clone()), home).unwrap();
    assert_eq!(once, vec![on(&p)]);
    let again = changed(&[off(&p.to_uppercase())], &FolderChange::Add(format!("{p}\\")), home).unwrap();
    assert_eq!(again.len(), 1);
    assert!(again[0].enabled);
}

#[test]
fn home_and_a_drive_root_are_refused() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().to_string_lossy().to_string();
    assert_eq!(changed(&[], &FolderChange::Add(home.clone()), &home), Err(TOO_WIDE.to_string()));
    assert_eq!(changed(&[], &FolderChange::Add(r"C:\".into()), &home), Err(TOO_WIDE.to_string()));
}

#[test]
fn a_missing_or_relative_folder_is_refused_without_naming_it() {
    let got = changed(&[], &FolderChange::Add(r"C:\no\such\folder-xyz".into()), r"C:\H");
    assert_eq!(got, Err(NOT_FOUND.to_string()));
    assert_eq!(changed(&[], &FolderChange::Add("relative".into()), r"C:\H"), Err(NOT_FOUND.to_string()));
    for s in [NOT_FOUND, TOO_WIDE, NOT_A_SKILL_FOLDER] {
        assert!(!s.contains(":\\") && !s.contains("http") && !s.ends_with('…'), "{s}");
    }
}

#[test]
fn remove_and_switch_find_the_entry_by_spelling() {
    let list = vec![on(r"C:\A"), on(r"C:\B")];
    assert_eq!(changed(&list, &FolderChange::Remove("c:/a/".into()), "").unwrap(), vec![on(r"C:\B")]);
    assert_eq!(changed(&list, &FolderChange::SetEnabled("C:/B".into(), false), "").unwrap(), vec![on(r"C:\A"), off(r"C:\B")]);
    // An unknown folder changes nothing and is not an error.
    assert_eq!(changed(&list, &FolderChange::Remove(r"C:\Z".into()), "").unwrap(), list);
}

#[test]
fn the_command_dir_of_a_switched_on_folder_is_known() {
    let list = vec![on(r"C:\A"), off(r"C:\B")];
    assert!(command_dir_is_on(&list, std::path::Path::new(r"c:\a\.claude\commands\tcm")));
    assert!(!command_dir_is_on(&list, std::path::Path::new(r"C:\B\.claude\commands\tcm")));
}

#[test]
fn a_bad_stored_list_keeps_the_other_settings() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("app-settings.json"), r#"{"experimental":true,"skill_folders":"C:\\x"}"#).unwrap();
    let s = v2_lib::app_settings::load(d.path());
    assert!(s.experimental);
    assert!(s.skill_folders.is_empty());
    std::fs::write(d.path().join("app-settings.json"), r#"{"experimental":true,"skill_folders":[{"path":"C:\\a","enabled":true},{"path":5},{"path":" ","enabled":true}]}"#).unwrap();
    let s = v2_lib::app_settings::load(d.path());
    assert!(s.experimental);
    assert_eq!(s.skill_folders, vec![on(r"C:\a")]);
}

#[test]
fn a_path_with_a_dot_or_dotdot_part_is_refused_before_the_home_check() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().to_string_lossy().to_string();
    for tail in ["\\.", "/.", "\\..", "\\sub\\..", "\\.\\"] {
        std::fs::create_dir_all(d.path().join("sub")).unwrap();
        let got = changed(&[], &FolderChange::Add(format!("{home}{tail}")), &home);
        assert_eq!(got, Err(NOT_FOUND.to_string()), "{tail}");
    }
    assert_eq!(changed(&[], &FolderChange::Add(r"C:\..".into()), &home), Err(NOT_FOUND.to_string()));
}

#[test]
fn windows_strips_trailing_dots_and_spaces_so_such_parts_are_refused() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().to_string_lossy().to_string();
    std::fs::create_dir_all(d.path().join("sub")).unwrap();
    for p in [format!("{home}."), format!("{home}\\sub."), format!("{home}\\sub \\x"), format!("{home}\\sub .")] {
        assert_eq!(changed(&[], &FolderChange::Add(p.clone()), &home), Err(NOT_FOUND.to_string()), "{p}");
    }
    // A trailing space on the whole path is trimmed first, and that is the home folder.
    assert!(changed(&[], &FolderChange::Add(format!("{home} ")), &home).is_err());
    // Dots inside a name are fine.
    for name in ["my.repo", "v1.2"] {
        std::fs::create_dir_all(d.path().join(name)).unwrap();
        let p = d.path().join(name).to_string_lossy().to_string();
        assert!(changed(&[], &FolderChange::Add(p), r"C:\NotHere").is_ok(), "{name}");
    }
}
