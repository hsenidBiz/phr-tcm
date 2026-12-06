//! The MCP server's source as ONE text, for the source-scan tripwires.
//!
//! `src/mcp/` is a module directory (`mod.rs` holds the re-exports, the
//! sub-modules hold the code). The scans here were written when the server
//! was one file, and what they look for - a tool name, a route a tool
//! reaches, a forbidden word - is the same wherever it now sits, so they
//! read the whole directory as the one text it used to be: `mod.rs` first,
//! then the other files by name, line endings as `\n`.

pub fn mcp_source() -> String {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("mcp");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|n| n.ends_with(".rs") && n != "mod.rs")
        .collect();
    names.sort();
    names.insert(0, "mod.rs".to_string());
    let mut text = String::new();
    for name in names {
        let part = std::fs::read_to_string(dir.join(&name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        text.push_str(&part.replace("\r\n", "\n"));
        text.push('\n');
    }
    text
}

/// Every file with one of `exts` under `src/<rel>`, at any depth, as ONE text:
/// `mod.rs` first (when there is one), then the rest by path, line endings as
/// `\n`. Read at run time, so a file added later is scanned without a list.
pub fn folder_text(rel: &str, exts: &[&str]) -> String {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())).flatten() {
            let path = e.path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.push(path);
            }
        }
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(rel);
    let mut files = Vec::new();
    walk(&dir, &mut files);
    files.retain(|f| f.extension().and_then(|x| x.to_str()).is_some_and(|x| exts.contains(&x)));
    files.sort_by_key(|f| (f.file_name().and_then(|n| n.to_str()) != Some("mod.rs"), f.clone()));
    let mut text = String::new();
    for f in files {
        let part = std::fs::read_to_string(&f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        text.push_str(&part.replace("\r\n", "\n"));
        text.push('\n');
    }
    text
}
