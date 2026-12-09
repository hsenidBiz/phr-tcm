//! Path checks for anything the app writes from a name it did not choose: zip entries (the guide), and skill files.

/// A record's folder, but only if it is a plain folder name directly under
/// `help/` - never a path that could point elsewhere.
pub fn plain_folder_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':'])
}

/// Whether a zip entry name may be unpacked, and the folder/file names it is
/// made of. Split on BOTH `/` and `\` (some Windows zippers write
/// backslashes); it must not be empty, absolute, name a drive (any `:`), or
/// climb out with `..`.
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
    Some(parts.into_iter().filter(|p| !p.is_empty() && *p != ".").collect())
}

/// `root` joined with the parts of `rel`, only when `rel` passes `safe_entry`
/// and leaves at least one part. The result is always inside `root`.
pub fn join_inside(root: &std::path::Path, rel: &str) -> Option<std::path::PathBuf> {
    let parts = safe_entry(rel)?;
    if parts.is_empty() {
        return None;
    }
    Some(parts.into_iter().fold(root.to_path_buf(), |p, part| p.join(part)))
}
