use std::path::Path;

use v2_lib::fs_safe::{join_inside, plain_folder_name, safe_entry};

#[test]
fn unsafe_names_are_refused() {
    for bad in [
        "", "/etc/passwd", "\\x", "../x", "a/../../x", "C:/x", "a/C:x", "..\\x",
        "...", "a/... ", ".. ", "x.", "a/x.md.", "CON", "nul.txt", "a/com1",
    ] {
        assert_eq!(safe_entry(bad), None, "{bad:?}");
        assert_eq!(join_inside(Path::new("root"), bad), None, "{bad:?}");
    }
}

#[test]
fn a_name_with_no_parts_left_joins_to_nothing() {
    assert_eq!(join_inside(Path::new("root"), "."), None);
    assert_eq!(join_inside(Path::new("root"), "./"), None);
}

#[test]
fn both_separators_split_and_dots_drop() {
    assert_eq!(safe_entry("a\\b/c.md"), Some(vec!["a", "b", "c.md"]));
    assert_eq!(safe_entry("a/./b/"), Some(vec!["a", "b"]));
    assert_eq!(
        join_inside(Path::new("root"), "refs/x.md"),
        Some(Path::new("root").join("refs").join("x.md"))
    );
}

#[test]
fn plain_folder_names() {
    assert!(plain_folder_name("phx-test-design"));
    assert!(plain_folder_name("x.md"));
    for bad in ["", ".", "..", "a/b", "a\\b", "c:", "...", ".. ", "x.", "con"] {
        assert!(!plain_folder_name(bad), "{bad:?}");
    }
}

#[test]
fn ordinary_names_still_pass() {
    assert_eq!(safe_entry("x.md"), Some(vec!["x.md"]));
    assert_eq!(safe_entry("a.b/c.d"), Some(vec!["a.b", "c.d"]));
    assert_eq!(safe_entry("com10/console.txt"), Some(vec!["com10", "console.txt"]));
}
