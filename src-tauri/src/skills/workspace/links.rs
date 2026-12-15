//! Wiki links on the way up and down: a Rust port of the link functions of the
//! published `workspace.py`. Local file links become wiki page and attachment
//! links when a stage is published, and back again when setup downloads pages.
//! Pure text functions: nothing here reads a file or the network, and no input
//! can make them panic.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::{Captures, Regex};

use super::registry::WikiBlock;
use super::FeatureKey;
use super::stages::StageSpec;
use crate::ado::endpoints::percent_encode_segment;

/// What the data-files line is written after.
pub const FOOTER: &str = "\n---\n\nData files: ";

/// `](target)` where the target has no `)` and no whitespace.
static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\]\(([^)\s\x1c-\x1f]+)\)").expect("link pattern"));

/// `urllib.parse.quote`: UTF-8 bytes, `A-Za-z0-9_.-~` and `safe` kept.
pub(super) fn quote(s: &str, safe: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'~') || (b.is_ascii() && safe.as_bytes().contains(&b)) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// `urllib.parse.unquote`: `%XX` bytes read as UTF-8, bad bytes replaced.
pub(super) fn unquote(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The wiki path of a stage's parent page, or of one of its sub-pages.
pub fn page_path(feature_path: &str, parent: &str, title: Option<&str>) -> String {
    let path = format!("{}/{}", feature_path.trim_end_matches('/'), parent);
    match title {
        Some(t) if !t.is_empty() => format!("{path}/{t}"),
        _ => path,
    }
}

/// A wiki page path as the wiki writes it in a link: a space is a dash, a dash is `%2D`.
pub fn page_link(path: &str) -> String {
    let segs: Vec<String> = path
        .trim_matches('/')
        .split('/')
        .map(|s| quote(&s.replace('-', "%2D").replace(' ', "-"), "%-._~"))
        .collect();
    format!("/{}", segs.join("/"))
}

/// The address of a page, for display and comments only. Every segment is
/// percent-encoded; an organization given as a URL keeps its scheme and host.
pub fn page_url(w: &WikiBlock, path: &str) -> String {
    let org = w.organization.trim().trim_end_matches('/');
    let org = match org.split_once("://") {
        Some((scheme, rest)) => {
            let mut parts = rest.split('/');
            let host = parts.next().unwrap_or("");
            let tail: Vec<String> = parts.filter(|s| !s.is_empty()).map(|s| percent_encode_segment(&unquote(s))).collect();
            if tail.is_empty() {
                format!("{scheme}://{host}")
            } else {
                format!("{scheme}://{host}/{}", tail.join("/"))
            }
        }
        None => format!("https://dev.azure.com/{}", percent_encode_segment(org)),
    };
    format!(
        "{org}/{}/_wiki/wikis/{}?pagePath={}",
        percent_encode_segment(&w.project),
        percent_encode_segment(&w.wiki),
        percent_encode_segment(path)
    )
}

/// `F<feature id>-<stem>-v<n><ext>`, the way `pathlib` splits a file name.
pub fn attachment_name(feature_id: &FeatureKey, local: &str, n: u32) -> String {
    let name = local.trim_end_matches(['/', '\\']);
    let name = name.rsplit(['/', '\\']).next().unwrap_or("");
    let (stem, suffix) = match name.rfind('.') {
        Some(i) if i > 0 && i < name.len() - 1 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    format!("F{feature_id}-{stem}-v{n}{suffix}")
}

/// `/.attachments/` and the percent-encoded name.
pub fn attachment_link(name: &str) -> String {
    format!("/.attachments/{}", percent_encode_segment(name))
}

/// A local page as it is sent to the wiki. `page_links`: local file -> link of
/// its page. `names`: local file -> attachment name. `data_files`: the
/// attachments to link at the end (one without a name is left out).
pub fn to_wiki(
    text: &str,
    page_links: &BTreeMap<String, String>,
    names: &BTreeMap<String, String>,
    data_files: &[String],
) -> String {
    let mut out = LINK
        .replace_all(text, |m: &Captures| {
            let target = &m[1];
            if let Some(link) = page_links.get(target) {
                format!("]({link})")
            } else if let Some(name) = names.get(target) {
                format!("]({})", attachment_link(name))
            } else {
                m[0].to_string()
            }
        })
        .into_owned();
    let items: Vec<String> = data_files
        .iter()
        .filter_map(|f| names.get(f).map(|n| format!("[{f}]({})", attachment_link(n))))
        .collect();
    if !items.is_empty() {
        out.push_str(FOOTER);
        out.push_str(&items.join(", "));
        out.push('\n');
    }
    out
}

/// One attachment link of this feature, found in a text.
struct AttachmentHit {
    start: usize,
    end: usize,
    /// `F<id>-<stem>-v<n><ext>`
    name: String,
    stem: String,
    n: u32,
    ext: String,
}

fn python_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

const ATTACHMENTS_DIR: &str = "/.attachments/";

/// The start of an attachment link under any key: `F<digits>-` or
/// `Fp<8 lower-case hex>-`.
static ATTACHMENT_START: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"/\.attachments/F(?:\d+|p[0-9a-f]{8})-").expect("attachment start pattern"));

/// The attachment links of a text, under any key:
/// `/.attachments/F(?:<id>|p<8 hex>)-<stem>-v<n><.ext>` ending at `)`,
/// whitespace or the end of the text. Equal to the Python pattern
/// `/\.attachments/(F(?:\d+|p[0-9a-f]{8})-([^)\s]+?)-v(\d+)(\.[A-Za-z0-9]+))(?=[)\s]|$)`
/// (the `regex` crate has no lookahead, so the tail is done by hand): the link
/// is the whole run of characters up to `)` or whitespace, split at the first
/// `-v` whose rest is digits, a dot and letters or digits.
fn attachment_hits(text: &str) -> Vec<AttachmentHit> {
    let mut hits = Vec::new();
    let mut from = 0;
    while from <= text.len() {
        let Some(m) = ATTACHMENT_START.find_at(text, from) else { break };
        let start = m.start();
        let body = m.end();
        let run_end = text[body..].find(|c: char| c == ')' || python_space(c)).map_or(text.len(), |i| body + i);
        match split_run(&text[body..run_end]) {
            Some((stem, n, ext)) => {
                hits.push(AttachmentHit {
                    start,
                    end: run_end,
                    name: text[start + ATTACHMENTS_DIR.len()..run_end].to_string(),
                    stem: stem.to_string(),
                    n,
                    ext: ext.to_string(),
                });
                from = run_end;
            }
            None => {
                // Python tries the next start, but every later start in this run
                // shares its end and its `-v` candidates are a subset: all fail too.
                from = run_end;
            }
        }
    }
    hits
}

/// `<stem>-v<digits>.<ext>` -> (stem, n, ext); the first `-v` that fits.
fn split_run(run: &str) -> Option<(&str, u32, &str)> {
    for (i, _) in run.match_indices("-v") {
        if i == 0 {
            continue;
        }
        let rest = &run[i + 2..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            continue;
        }
        let after = &rest[digits..];
        let Some(ext) = after.strip_prefix('.') else { continue };
        if ext.is_empty() || !ext.bytes().all(|b| b.is_ascii_alphanumeric()) {
            continue;
        }
        // A version too large for u32 is not an attachment of ours.
        let Ok(n) = rest[..digits].parse::<u32>() else { continue };
        return Some((&run[..i], n, &run[i + 2 + digits..]));
    }
    None
}

/// A wiki page turned back into the local page. Returns the text and
/// `{local file: (attachment name, n)}`. The local names come from wiki text
/// and are untrusted: callers must check each (`fs_safe`) before using it as a path.
pub fn from_wiki(text: &str, page_links: &BTreeMap<String, String>) -> (String, BTreeMap<String, (String, u32)>) {
    let hits = attachment_hits(text);
    let mut found = BTreeMap::new();
    for h in &hits {
        found.insert(format!("{}{}", unquote(&h.stem), h.ext), (unquote(&h.name), h.n));
    }
    // Hits inside the footer are cut with it, so find where the footer starts first.
    let cut = text.rfind(FOOTER).unwrap_or(text.len());
    let mut out = String::with_capacity(cut);
    let mut at = 0;
    for h in hits.iter().filter(|h| h.end <= cut) {
        out.push_str(&text[at..h.start]);
        out.push_str(&unquote(&h.stem));
        out.push_str(&h.ext);
        at = h.end;
    }
    out.push_str(&text[at..cut]);
    for (local, link) in page_links {
        out = out.replace(&format!("]({link})"), &format!("]({local})"));
    }
    (out, found)
}

/// The two pages of a stage and the link each is written as.
pub fn stage_page_links(feature_path: &str, s: &StageSpec) -> BTreeMap<String, String> {
    s.pages
        .iter()
        .map(|(file, title)| ((*file).to_string(), page_link(&page_path(feature_path, s.parent, Some(title)))))
        .collect()
}

/// Every `](target)` link target of a text, in order (`LINK.findall`).
pub fn link_targets(text: &str) -> Vec<String> {
    LINK.captures_iter(text).map(|c| c[1].to_string()).collect()
}

/// Relative links that point at no file of the stage: they are sent as they are.
pub fn unknown_links(text: &str, known: &BTreeSet<String>) -> Vec<String> {
    LINK.captures_iter(text)
        .map(|c| c[1].to_string())
        .filter(|t| {
            !(known.contains(t)
                || ["/", "#", "http://", "https://", "mailto:"].iter().any(|p| t.starts_with(p)))
        })
        .collect()
}
