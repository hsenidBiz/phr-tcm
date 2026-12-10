//! The pictures and files a requirement or solution document links, as a port of
//! `linked_file` and the link rewrite of the published `workspace.py`. Pure text
//! functions: nothing here reads a file or the network. A link target is wiki
//! text, so it is untrusted: a target that climbs out of the wiki's repository,
//! holds a backslash or a control character, or names a drive is never turned
//! into a source, and the name a file is saved under comes from `safe_name`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;

use super::links::{quote, unquote};
use super::sorting::safe_name;

/// The folder beside the documents that holds their pictures and files.
pub const INPUT_FILES: &str = "attachments";

/// A markdown link or image, or an `<img src=`: the lead, then the target.
static LINKED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(!?\[[^\]]*\]\(\s*|<img\b[^>]*?\bsrc=["'])([^)\s"'>]+)"#).expect("linked pattern"));
static FILE_TYPE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.[A-Za-z][A-Za-z0-9]{1,5}$").expect("file type pattern"));
static SCHEME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^[a-z][a-z0-9+.-]*:").expect("scheme pattern"));
static OUTSIDE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"!\[[^\]]*\]\(https?://").expect("outside pattern"));

/// Where a linked file is read from: the wiki's attachment folder by its one name, or any path of its repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkSource {
    Attachment(String),
    Repo(String),
}

impl LinkSource {
    /// The one place a source of a path is told apart: `/.attachments/<one name>` or a repository path.
    pub fn of(path: &str) -> LinkSource {
        match path.strip_prefix(ATTACHMENTS_ROOT) {
            Some(name) if !name.is_empty() && !name.contains('/') => LinkSource::Attachment(name.to_string()),
            _ => LinkSource::Repo(path.to_string()),
        }
    }
}

const ATTACHMENTS_ROOT: &str = "/.attachments/";

/// What setup does with one link target of a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A page, an address, or a link that is not a file: left as it is, with no word said.
    Skip,
    /// A file to download and save as `name`; `source` is its path in the wiki's repository.
    File { name: String, source: String },
    /// Not downloaded, for the reason in the text: the text is what the note names (`x is linked in...`).
    Missed(String),
    /// A name Test Case Manager does not save.
    BadName(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub target: String,
    pub outcome: Outcome,
}

/// `posixpath.dirname`.
fn dirname(path: &str) -> &str {
    match path.rfind('/') {
        Some(i) => {
            let head = &path[..=i];
            let trimmed = head.trim_end_matches('/');
            if trimmed.is_empty() { head } else { trimmed }
        }
        None => "",
    }
}

/// `posixpath.normpath`, except that a path that climbs above its start is `None` (not clamped at the root),
/// and a leading `//` is one `/`.
fn normpath(path: &str) -> Option<String> {
    let rooted = path.starts_with('/');
    let mut out: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                out.pop()?;
            }
            s => out.push(s),
        }
    }
    Some(match (rooted, out.is_empty()) {
        (true, _) => format!("/{}", out.join("/")),
        (false, true) => ".".to_string(),
        (false, false) => out.join("/"),
    })
}

/// The path in the wiki's repository of the file a document links. `Ok(None)`: the link goes to a page or outside
/// the wiki. `Err`: a path no file is read from (it climbs above the repository, or holds a backslash or a control
/// character). `page_file` is the document's own path there.
pub fn link_source(target: &str, picture: bool, page_file: &str) -> Result<Option<String>, ()> {
    let target = target.split(['?', '#']).next().unwrap_or("");
    if target.is_empty() || SCHEME.is_match(target) || target.to_ascii_lowercase().ends_with(".md") {
        return Ok(None);
    }
    if !picture && !FILE_TYPE.is_match(target) {
        return Ok(None);
    }
    // A page name keeps its dashes as %2D in the repository: leave those as they are.
    let target = unquote(&target.replace("%2d", "%252D").replace("%2D", "%252D"));
    let base = if target.starts_with('/') { String::new() } else { format!("{}/", dirname(page_file)) };
    let joined = format!("{base}{target}");
    if joined.contains('\\') || joined.chars().any(char::is_control) {
        return Err(());
    }
    let source = normpath(&joined).ok_or(())?;
    // A relative path (a page file with no leading slash) is read from the repository's root.
    let source = if source.starts_with('/') { source } else { format!("/{source}") };
    Ok(Some(source))
}

/// `linked_file` of `workspace.py`: the source path, or `None` when there is none to read.
pub fn linked_file(target: &str, picture: bool, page_file: &str) -> Option<String> {
    link_source(target, picture, page_file).ok().flatten()
}

/// Every distinct link target of `content`, in order of first appearance, with what to do with it.
/// `taken` is the names (lowercase) already saved in this folder and the source each came from, and is
/// added to: two sources with one name cannot both be saved.
pub fn resolve(content: &str, page_file: &str, taken: &mut BTreeMap<String, String>) -> Vec<Link> {
    let mut seen = BTreeSet::new();
    let mut links = Vec::new();
    for caps in LINKED.captures_iter(content) {
        let target = caps[2].to_string();
        if !seen.insert(target.clone()) {
            continue;
        }
        let picture = caps[1].starts_with(['!', '<']);
        let shown = || unquote(&target);
        let outcome = match link_source(&target, picture, page_file) {
            Ok(None) => Outcome::Skip,
            Err(()) => Outcome::Missed(shown()),
            Ok(Some(source)) => {
                let base = source.rsplit('/').next().unwrap_or("");
                match safe_name(base) {
                    None => Outcome::BadName(shown()),
                    Some(name) => match taken.get(&name.to_lowercase()) {
                        Some(first) if *first != source => {
                            Outcome::Missed(format!("{} (another linked file has the same name)", shown()))
                        }
                        _ => {
                            taken.insert(name.to_lowercase(), source.clone());
                            Outcome::File { name, source }
                        }
                    },
                }
            }
        };
        links.push(Link { target, outcome });
    }
    links
}

/// The local link of a saved file: `attachments/<name>`, percent-encoded.
pub fn local_link(name: &str) -> String {
    format!("{INPUT_FILES}/{}", quote(name, "/"))
}

/// `content` with each target in `swaps` replaced by its local link.
pub fn rewrite(content: &str, swaps: &BTreeMap<String, String>) -> String {
    LINKED
        .replace_all(content, |c: &regex::Captures| format!("{}{}", &c[1], swaps.get(&c[2]).map_or(&c[2], String::as_str)))
        .into_owned()
}

/// How many pictures link an address outside the wiki.
pub fn outside_pictures(content: &str) -> usize {
    OUTSIDE.find_iter(content).count()
}
