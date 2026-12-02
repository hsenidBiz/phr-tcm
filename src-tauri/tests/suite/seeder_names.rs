//! Cycle names the seeder client creates and recognises.

use v2_lib::seeder::names::{example_name, is_tag, new_tag, tag_of, tcm_prefix};

#[test]
fn tags_are_six_lowercase_alnum_and_differ() {
    let a = new_tag();
    let b = new_tag();
    assert!(is_tag(&a) && is_tag(&b) && a != b);
}

#[test]
fn tag_of_reads_only_a_spaced_suffix() {
    assert_eq!(tag_of("QA-AUTO TCM Cycle abc123", "QA-AUTO "), Some("abc123"));
    assert_eq!(tag_of("QA-AUTO TCM Cycleabc123", "QA-AUTO "), None);
    assert_eq!(tag_of("QA-AUTO SO MAIN abc123", "QA-AUTO "), None);
    assert_eq!(tag_of("QA-AUTO TCM Cycle ABC123", "QA-AUTO "), None);
    assert_eq!(tag_of("qa-auto TCM Cycle abc123", "QA-AUTO "), None);
}

#[test]
fn prefix_and_example_name_follow_the_site_prefix() {
    assert_eq!(tcm_prefix("QA-AUTO "), "QA-AUTO TCM ");
    assert_eq!(example_name("QA-AUTO ", "abc123"), "QA-AUTO TCM Cycle abc123");
    assert_eq!(tag_of(&example_name("QA-AUTO ", "abc123"), "QA-AUTO "), Some("abc123"));
}
