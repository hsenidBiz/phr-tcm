//! The pure step of setup: the wiki tree under the feature page, the places the
//! person gave pages (`sort_choices`), which page goes where (`sort_pages`), and
//! the file name of every document page (`documents`). Nothing here reads the
//! wiki or the disk. Wiki names are untrusted: every name that becomes a file
//! name passes `safe_name`.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::registry::Registry;
use super::setup::leaf;
use super::stages::STAGES;
use crate::ado::wiki_read::TreeNode;
use crate::fs_safe::plain_folder_name;

/// How many characters of a page that waits to be sorted are shown.
pub const OPENING: usize = 600;
/// The document kinds, in the order their files are named.
pub const KINDS: [&str; 2] = ["requirement", "solution"];
const MAX_NAME_CHARS: usize = 100;
/// How many pages of a waiting page are read to find its first text.
const OPENING_PAGES: usize = 4;
const BAD_NAME: &str = "A wiki page has a name that cannot be a file name";

/// `safe_name` of the published script, kept to names Windows takes literally.
pub fn safe_name(name: &str) -> Option<String> {
    let replaced: String = name
        .chars()
        .map(|c| if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() { '-' } else { c })
        .collect();
    let trim = |s: &str| s.trim_matches(|c| c == ' ' || c == '.').to_string();
    let capped: String = trim(&replaced).chars().take(MAX_NAME_CHARS).collect();
    let capped = trim(&capped);
    if capped.is_empty() {
        return None;
    }
    if plain_folder_name(&capped) {
        return Some(capped);
    }
    // A device name (`con`, `con.x`) gets a suffix; its dots go too, since Windows reads `con.x` as the device.
    let fixed = format!("{}-page", capped.replace('.', "-"));
    plain_folder_name(&fixed).then_some(fixed)
}

fn name_of(node: &TreeNode) -> Result<String, String> {
    safe_name(leaf(&node.path)).ok_or_else(|| BAD_NAME.to_string())
}

fn kids(node: &TreeNode) -> &[TreeNode] {
    &node.sub_pages
}

/// A page's path under the feature page; `"."` is the feature page itself.
pub fn rel_path(feature_path: &str, page: &str) -> String {
    let rest = match page.strip_prefix(feature_path) {
        Some(rest) => rest.trim_matches('/'),
        None => page.trim_matches('/'),
    };
    if rest.is_empty() { ".".to_string() } else { rest.to_string() }
}

/// A Test Analysis or Test Design page. Setup writes these itself: never a document.
pub fn own_page(path: &str) -> bool {
    let name = leaf(path);
    STAGES.iter().any(|s| name.eq_ignore_ascii_case(s.parent))
}

/// Every page under a page, at any depth, depth first, without the command's own pages.
pub fn pages_under(node: &TreeNode) -> Vec<&TreeNode> {
    let mut out = Vec::new();
    for k in kids(node) {
        if !own_page(&k.path) {
            out.push(k);
            out.extend(pages_under(k));
        }
    }
    out
}

/// A page and the place it was given: its own tree and the pages under it, until a deeper choice.
#[derive(Clone, Debug)]
pub struct Root<'a> {
    pub node: &'a TreeNode,
    /// The page's path under the feature page.
    pub page: String,
    /// `requirement`, `solution` or `none`.
    pub kind: String,
    /// `choice` or `name`.
    pub by: &'static str,
}

impl Root<'_> {
    /// The folder the page's documents go to, or none for a page that is left out.
    pub fn folder(&self) -> Option<&'static str> {
        KINDS.iter().copied().find(|k| *k == self.kind)
    }
}

/// A root as setup answers it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Placed {
    pub page: String,
    pub folder: String,
    pub by: String,
}

pub fn placed(roots: &[Root<'_>]) -> Vec<Placed> {
    roots
        .iter()
        .map(|r| Placed { page: r.page.clone(), folder: r.folder().unwrap_or("left out").to_string(), by: r.by.to_string() })
        .collect()
}

/// A page that waits to be sorted, with the start of its first text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Waiting {
    pub page: String,
    /// The pages under it; none for the feature page itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pages: Option<Vec<String>>,
    pub read_from: Option<String>,
    pub starts_with: String,
}

/// Save the places given with requirement, solution and leave_out into `reg.sorting`.
/// Returns the ledger line of each change. A place may be a path under the feature page or a full path.
pub fn sort_choices(
    reg: &mut Registry,
    tree: &TreeNode,
    requirement: &[String],
    solution: &[String],
    leave_out: &[String],
) -> Result<Vec<String>, String> {
    let feature_path = reg.wiki.feature_path.clone();
    let mut known: BTreeMap<String, &TreeNode> =
        pages_under(tree).into_iter().map(|n| (rel_path(&feature_path, &n.path).to_lowercase(), n)).collect();
    known.insert(".".to_string(), tree);
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut done = Vec::new();
    for (kind, names) in [("requirement", requirement), ("solution", solution), ("none", leave_out)] {
        for given in names {
            let under = given.strip_prefix(feature_path.as_str()).filter(|rest| rest.is_empty() || rest.starts_with('/'));
            let page = match under {
                Some(_) => rel_path(&feature_path, given),
                None => given.trim_matches('/').to_string(),
            };
            let key = if page.is_empty() { ".".to_string() } else { page.to_lowercase() };
            let node = match known.get(&key) {
                Some(node) if !own_page(&node.path) => *node,
                _ => {
                    let tops: Vec<&str> = kids(tree).iter().filter(|k| !own_page(&k.path)).map(|k| leaf(&k.path)).collect();
                    let list = if tops.is_empty() { "none".to_string() } else { tops.join(", ") };
                    return Err(format!("No page {given} under the feature page to sort. Its sub-pages are: {list}"));
                }
            };
            let page = rel_path(&feature_path, &node.path);
            if !seen.insert(page.clone()) {
                return Err(format!("The page {page} was given two places: give it one"));
            }
            if reg.sorting.get(&page).map(String::as_str) != Some(kind) {
                reg.sorting.insert(page.clone(), kind.to_string());
                done.push(format!("setup: sorted {page} {}", if kind == "none" { "left out".to_string() } else { format!("as {kind}") }));
            }
        }
    }
    Ok(done)
}

/// Give each page under the feature page its place. A saved choice decides first, at any depth;
/// then the start of a top-level page's name. Returns `(roots, unsorted)`: the unsorted pages are
/// the top-level pages nothing sorts, or the feature page itself when nothing lies under it.
pub fn sort_pages<'a>(reg: &Registry, tree: &'a TreeNode) -> (Vec<Root<'a>>, Vec<&'a TreeNode>) {
    fn visit<'a>(reg: &Registry, node: &'a TreeNode, top: bool, roots: &mut Vec<Root<'a>>, unsorted: &mut Vec<&'a TreeNode>) {
        let page = rel_path(&reg.wiki.feature_path, &node.path);
        let name = leaf(&node.path).to_lowercase();
        if let Some(kind) = reg.sorting.get(&page) {
            roots.push(Root { node, page, kind: kind.clone(), by: "choice" });
        } else if let (true, Some(kind)) = (top, KINDS.iter().find(|k| name.starts_with(**k))) {
            roots.push(Root { node, page, kind: kind.to_string(), by: "name" });
        } else if top {
            unsorted.push(node);
        }
        for k in kids(node).iter().filter(|k| !own_page(&k.path)) {
            visit(reg, k, false, roots, unsorted);
        }
    }
    let mut roots = Vec::new();
    let mut unsorted = Vec::new();
    let tops: Vec<&TreeNode> = kids(tree).iter().filter(|k| !own_page(&k.path)).collect();
    for k in &tops {
        visit(reg, k, true, &mut roots, &mut unsorted);
    }
    if let Some(kind) = reg.sorting.get(".") {
        roots.push(Root { node: tree, page: ".".to_string(), kind: kind.clone(), by: "choice" });
    } else if tops.is_empty() {
        // A feature page with nothing under it may be the document itself.
        unsorted.push(tree);
    }
    (roots, unsorted)
}

/// Each page of the given roots' trees with the name of its file (no folder, no extension):
/// the page's own name, with the names above it in front when it is nested deeper. A name that
/// is already taken (compared lowercase) gets the root's name in front when the page is not the
/// root, then ` (2)`, ` (3)`. `taken`: the names used so far in the folder.
pub fn documents<'a>(
    reg: &Registry,
    roots: &[&Root<'a>],
    taken: &mut BTreeSet<String>,
) -> Result<Vec<(&'a TreeNode, String)>, String> {
    fn walk<'a>(
        reg: &Registry,
        node: &'a TreeNode,
        above: &[String],
        out: &mut Vec<(&'a TreeNode, String)>,
    ) -> Result<(), String> {
        let mut chain = above.to_vec();
        chain.push(name_of(node)?);
        out.push((node, chain.join(" - ")));
        for k in kids(node) {
            // A page with a choice of its own is sorted on its own.
            if !reg.sorting.contains_key(&rel_path(&reg.wiki.feature_path, &k.path)) && !own_page(&k.path) {
                walk(reg, k, &chain, out)?;
            }
        }
        Ok(())
    }
    let mut result = Vec::new();
    for root in roots {
        let top = name_of(root.node)?;
        let mut found = vec![(root.node, top.clone())];
        if root.page != "." {
            for k in kids(root.node) {
                if !reg.sorting.contains_key(&rel_path(&reg.wiki.feature_path, &k.path)) && !own_page(&k.path) {
                    walk(reg, k, &[], &mut found)?;
                }
            }
        }
        for (node, name) in found {
            let mut name = safe_name(&name).ok_or_else(|| BAD_NAME.to_string())?;
            if taken.contains(&name.to_lowercase()) && !std::ptr::eq(node, root.node) {
                name = safe_name(&format!("{top} - {name}")).ok_or_else(|| BAD_NAME.to_string())?;
            }
            let base = name.clone();
            let mut n = 2;
            while taken.contains(&name.to_lowercase()) {
                name = format!("{base} ({n})");
                n += 1;
            }
            taken.insert(name.to_lowercase());
            result.push((node, name));
        }
    }
    Ok(result)
}

/// Where a waiting page's text starts: the first of the page and the pages under it (the first
/// four) that has text. `texts`: page path -> its text, for the pages that were read.
pub struct Opening {
    pub read_from: Option<String>,
    pub starts_with: String,
}

pub fn opening(feature_path: &str, page_and_under: &[&TreeNode], texts: &BTreeMap<String, String>) -> Opening {
    for page in page_and_under.iter().take(OPENING_PAGES) {
        let text = texts.get(&page.path).map(|t| t.trim()).unwrap_or("");
        if !text.is_empty() {
            return Opening { read_from: Some(rel_path(feature_path, &page.path)), starts_with: text.chars().take(OPENING).collect() };
        }
    }
    Opening { read_from: None, starts_with: String::new() }
}

/// How many pages of a waiting page the reader may look at: the page and the pages under it.
pub fn opening_candidates<'a>(node: &'a TreeNode, tree: &TreeNode) -> Vec<&'a TreeNode> {
    let mut pages = vec![node];
    if !std::ptr::eq(node, tree) {
        pages.extend(pages_under(node));
    }
    pages.truncate(OPENING_PAGES);
    pages
}
