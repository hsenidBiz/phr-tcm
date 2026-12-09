//! Path checks for anything the app writes from a name it did not choose: zip entries (the guide), and skill files.

/// Whether `name` is one plain folder name - never a path that could point
/// elsewhere. Also refuses what Windows reads as another name: one ending in
/// `.` or a space (`...`, `.. `, `x.`) and reserved device names (`CON`...).
pub fn plain_folder_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':'])
        && !windows_odd(name)
}

/// A name Windows does not take literally: it ends in `.` or a space (the
/// system drops those, so `...` is the parent folder and `x.md.` is `x.md`),
/// or it is a reserved device name, alone or before an extension.
fn windows_odd(part: &str) -> bool {
    if part.ends_with(['.', ' ']) {
        return true;
    }
    let stem = part.split('.').next().unwrap_or("").trim_end_matches(' ');
    let up = stem.to_ascii_uppercase();
    matches!(up.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((up.starts_with("COM") || up.starts_with("LPT"))
            && up.len() == 4
            && matches!(up.as_bytes()[3], b'1'..=b'9'))
}

/// Whether a zip entry name may be unpacked, and the folder/file names it is
/// made of. Split on BOTH `/` and `\` (some Windows zippers write
/// backslashes); it must not be empty, absolute, name a drive (any `:`), or
/// climb out with `..`. A part Windows would read as another name (see
/// `plain_folder_name`) refuses the whole entry.
pub fn safe_entry(name: &str) -> Option<Vec<&str>> {
    let mut parts: Vec<&str> = name.split(['/', '\\']).collect();
    // A trailing separator marks a folder.
    if parts.last() == Some(&"") {
        parts.pop();
    }
    if parts.is_empty() || parts[0].is_empty() {
        return None;
    }
    if parts.iter().any(|p| *p == ".." || p.contains(':')) {
        return None;
    }
    let kept: Vec<&str> = parts.into_iter().filter(|p| !p.is_empty() && *p != ".").collect();
    if kept.iter().any(|p| windows_odd(p)) {
        return None;
    }
    Some(kept)
}

/// `root` joined with the parts of `rel`, only when `rel` passes `safe_entry`
/// and leaves at least one part. The result is inside `root` lexically; symlinks and
/// junctions are not resolved.
pub fn join_inside(root: &std::path::Path, rel: &str) -> Option<std::path::PathBuf> {
    let parts = safe_entry(rel)?;
    if parts.is_empty() {
        return None;
    }
    Some(parts.into_iter().fold(root.to_path_buf(), |p, part| p.join(part)))
}
