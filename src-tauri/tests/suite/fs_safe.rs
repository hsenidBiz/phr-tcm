use std::path::Path;

use v2_lib::fs_safe::{join_inside, plain_folder_name, safe_entry};

#[test]
fn unsafe_names_are_refused() {
    for bad in ["", "/etc/passwd", "\\x", "../x", "a/../../x", "C:/x", "a/C:x", "..\\x"] {
        assert_eq!(safe_entry(bad), None, "{bad:?}");
        assert_eq!(join_inside(Path::new("root"), bad), None, "{bad:?}");
    }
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
    for bad in ["", ".", "..", "a/b", "a\\b", "c:"] {
        assert!(!plain_folder_name(bad), "{bad:?}");
    }
}
