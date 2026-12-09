//! The front matter of a `SKILL.md`: the `key: value` lines between its
//! leading `---` lines. Read as plain text; nothing in it is run.

/// The value of `key` in the front matter at the head of `text`, with one
/// pair of surrounding quotes removed. None when the text does not open with
/// a `---` line or the key is absent. Indented lines (nested keys) are
/// skipped; block scalars (`>` and `|`) are not supported.
pub fn front_matter_value(text: &str, key: &str) -> Option<String> {
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    if lines.next()?.trim_end() != "---" {
        return None;
    }
    for line in lines {
        if line.trim_end() == "---" {
            return None;
        }
        if line.starts_with([' ', '\t']) {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.trim() == key {
                let v = v.trim();
                let unquoted = [('"', '"'), ('\'', '\'')]
                    .iter()
                    .find_map(|(a, b)| v.strip_prefix(*a).and_then(|r| r.strip_suffix(*b)))
                    .unwrap_or(v);
                return Some(unquoted.to_string());
            }
        }
    }
    None
}
