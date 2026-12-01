//! Names of the cycles Test Case Manager creates: `<site prefix>TCM Cycle <tag>`.
//! The six-character tag is what ties a cycle to the run that made it.

use rand::RngExt;

const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
const TAG_LEN: usize = 6;

pub fn new_tag() -> String {
    let mut rng = rand::rng();
    (0..TAG_LEN)
        .map(|_| ALPHABET[rng.random_range(0..ALPHABET.len())] as char)
        .collect()
}

pub fn is_tag(s: &str) -> bool {
    s.len() == TAG_LEN && s.bytes().all(|b| ALPHABET.contains(&b))
}

pub fn tcm_prefix(site_prefix: &str) -> String {
    format!("{site_prefix}TCM ")
}

/// The tag of a name this app made: it starts with the TCM prefix, ends in a
/// valid tag, and a space sits just before the tag.
pub fn tag_of<'a>(name: &'a str, site_prefix: &str) -> Option<&'a str> {
    let prefix = tcm_prefix(site_prefix);
    if !name.starts_with(prefix.as_str()) {
        return None;
    }
    let cut = name.len().checked_sub(TAG_LEN)?;
    if cut < prefix.len() || !name.is_char_boundary(cut) {
        return None;
    }
    let tag = &name[cut..];
    (is_tag(tag) && name[..cut].ends_with(' ')).then_some(tag)
}

pub fn example_name(site_prefix: &str, tag: &str) -> String {
    format!("{site_prefix}TCM Cycle {tag}")
}
