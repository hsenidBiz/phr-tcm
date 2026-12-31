//! phr-foundry's skill list, read through the GitHub API (GET only).
//!
//! Three requests make a listing: the head commit, that commit's whole tree,
//! and `marketplace.json` (which kits exist). Everything after is arithmetic
//! over the tree. A raw error is logged and the person gets a sentence.

use std::future::Future;

use serde::Deserialize;

use crate::fs_safe::plain_folder_name;

pub const REPO: &str = "hsenidBiz/phr-foundry";
pub const BRANCH: &str = "main";
pub const MARKETPLACE: &str = ".claude-plugin/marketplace.json";
pub const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;
pub const MAX_SKILL_BYTES: u64 = 20 * 1024 * 1024;
pub const MAX_SKILL_FILES: usize = 400;
pub const LIST_FAILED: &str =
    "The skill list could not be read from GitHub. Check your connection, then try again. Settings → Logs has the details.";
pub const RATE_LIMITED: &str = "GitHub is limiting requests from this network for now. Try again in an hour.";

pub const MARKETPLACE_CAP: u64 = 1024 * 1024;
const USER_AGENT: &str = "phr-tcm";

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TreeEntry {
    pub path: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub sha: String,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Kit {
    pub name: String,
    /// `plugins/<name>`
    pub dir: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AvailableSkill {
    pub kit: String,
    pub name: String,
    pub path: String,
    pub folder_sha: String,
    pub description: Option<String>,
    pub files: Vec<TreeEntry>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Listing {
    pub commit: String,
    pub skills: Vec<AvailableSkill>,
}

#[derive(Debug)]
pub enum SourceError {
    RateLimited,
    /// The raw reason, for the log only.
    Failed(String),
}

pub trait FoundrySource {
    /// The head commit sha of `BRANCH`.
    fn head(&self) -> impl Future<Output = Result<String, SourceError>>;
    /// Every entry of a commit's tree; a truncated tree is a failure.
    fn tree(&self, commit: &str) -> impl Future<Output = Result<Vec<TreeEntry>, SourceError>>;
    /// One file at a commit; stops reading past `cap` bytes.
    fn file(&self, commit: &str, path: &str, cap: u64) -> impl Future<Output = Result<Vec<u8>, SourceError>>;
}

pub struct GithubFoundry {
    api: String,
    raw: String,
}

impl GithubFoundry {
    pub fn live() -> Self {
        Self { api: "https://api.github.com".into(), raw: "https://raw.githubusercontent.com".into() }
    }

    /// Both hosts on one local server, raw files under `/raw` (tests).
    pub fn loopback(port: u16) -> Self {
        let base = format!("http://127.0.0.1:{port}");
        Self { api: base.clone(), raw: format!("{base}/raw") }
    }

    pub fn head_url(&self) -> String {
        format!("{}/repos/{REPO}/commits/{BRANCH}", self.api)
    }

    pub fn tree_url(&self, commit: &str) -> String {
        format!("{}/repos/{REPO}/git/trees/{commit}?recursive=1", self.api)
    }

    pub fn file_url(&self, commit: &str, path: &str) -> String {
        self.raw_url(REPO, commit, path)
    }

    fn raw_url(&self, repo: &str, commit: &str, path: &str) -> String {
        let encoded: Vec<String> = path.split('/').map(|seg| urlencoding::encode(seg).into_owned()).collect();
        format!("{}/{repo}/{commit}/{}", self.raw, encoded.join("/"))
    }

    /// One file of a public repository at a commit or branch; stops reading
    /// past `cap` bytes.
    pub async fn raw_file(&self, repo: &str, commit: &str, path: &str, cap: u64) -> Result<Vec<u8>, SourceError> {
        let mut resp = self.get(&self.raw_url(repo, commit, path), false).await?;
        let too_big = || SourceError::Failed(format!("{path} is larger than {cap} bytes"));
        if resp.content_length().is_some_and(|n| n > cap) {
            return Err(too_big());
        }
        let mut out = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|e| SourceError::Failed(format!("{e}")))? {
            if out.len() as u64 + chunk.len() as u64 > cap {
                return Err(too_big());
            }
            out.extend_from_slice(&chunk);
        }
        Ok(out)
    }

    fn client(&self) -> reqwest::Client {
        if crate::ado::is_loopback_base(&self.api) {
            crate::ado::unpooled_loopback_client()
        } else {
            crate::ado::http_client()
        }
    }

    async fn get(&self, url: &str, api: bool) -> Result<reqwest::Response, SourceError> {
        let mut req = self.client().get(url).header("User-Agent", USER_AGENT);
        if api {
            req = req.header("Accept", "application/vnd.github+json");
        }
        let resp = req.send().await.map_err(|e| SourceError::Failed(format!("{e}")))?;
        let status = resp.status();
        if status.is_success() {
            return Ok(resp);
        }
        let exhausted = resp.headers().get("x-ratelimit-remaining").and_then(|v| v.to_str().ok()) == Some("0");
        if (status.as_u16() == 403 || status.as_u16() == 429) && exhausted {
            return Err(SourceError::RateLimited);
        }
        Err(SourceError::Failed(format!("{url} answered {status}")))
    }
}

impl FoundrySource for GithubFoundry {
    async fn head(&self) -> Result<String, SourceError> {
        #[derive(Deserialize)]
        struct Head {
            sha: String,
        }
        let resp = self.get(&self.head_url(), true).await?;
        let head: Head = resp.json().await.map_err(|e| SourceError::Failed(format!("head commit: {e}")))?;
        if !is_commit(&head.sha) {
            return Err(SourceError::Failed(format!("head commit {:?} is not a 40-character hex sha", head.sha)));
        }
        Ok(head.sha)
    }

    async fn tree(&self, commit: &str) -> Result<Vec<TreeEntry>, SourceError> {
        #[derive(Deserialize)]
        struct Tree {
            #[serde(default)]
            truncated: bool,
            tree: Vec<TreeEntry>,
        }
        let resp = self.get(&self.tree_url(commit), true).await?;
        let tree: Tree = resp.json().await.map_err(|e| SourceError::Failed(format!("tree: {e}")))?;
        if tree.truncated {
            return Err(SourceError::Failed("GitHub cut the tree short (truncated)".into()));
        }
        Ok(tree.tree)
    }

    async fn file(&self, commit: &str, path: &str, cap: u64) -> Result<Vec<u8>, SourceError> {
        self.raw_file(REPO, commit, path, cap).await
    }
}

/// Whether `s` is exactly 40 lowercase hex characters (a git commit sha).
pub fn is_commit(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The kits `marketplace.json` names whose source is exactly `./plugins/<folder>`.
pub fn parse_marketplace(text: &str) -> Result<Vec<Kit>, String> {
    let value: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("marketplace.json: {e}"))?;
    let plugins = value
        .get("plugins")
        .and_then(|p| p.as_array())
        .ok_or_else(|| "marketplace.json has no plugins list".to_string())?;
    let mut kits = Vec::new();
    for plugin in plugins {
        let source = plugin.get("source").and_then(|s| s.as_str()).unwrap_or("");
        match source.strip_prefix("./plugins/") {
            Some(n) if plain_folder_name(n) && !n.starts_with('.') => {
                kits.push(Kit { name: n.to_string(), dir: format!("plugins/{n}") });
            }
            _ => crate::applog::warn(format!("skills: a marketplace plugin was skipped: source {source:?}")),
        }
    }
    Ok(kits)
}

/// Every `{dir}/skills/<skill>` folder in `tree` that holds a `SKILL.md`.
pub fn skills_in_tree(kits: &[Kit], tree: &[TreeEntry]) -> Vec<AvailableSkill> {
    let mut out = Vec::new();
    for kit in kits {
        let prefix = format!("{}/skills/", kit.dir);
        for folder in tree.iter().filter(|e| e.kind == "tree") {
            let Some(name) = folder.path.strip_prefix(&prefix) else { continue };
            if !plain_folder_name(name) {
                continue;
            }
            let inside = format!("{}/", folder.path);
            let files: Vec<TreeEntry> =
                tree.iter().filter(|e| e.kind == "blob" && e.path.starts_with(&inside)).cloned().collect();
            let has = |file: &str| files.iter().any(|e| e.path == format!("{inside}{file}"));
            if !has("SKILL.md") {
                continue;
            }
            out.push(AvailableSkill {
                kit: kit.name.clone(),
                name: name.to_string(),
                path: folder.path.clone(),
                folder_sha: folder.sha.clone(),
                description: None,
                files: files.clone(),
            });
        }
    }
    out.sort_by(|a, b| (&a.kit, &a.name).cmp(&(&b.kit, &b.name)));
    out
}

/// Logs `skills: {doing}: {raw}` and returns the sentence for the person.
pub fn sentence(e: SourceError, doing: &str) -> String {
    match e {
        SourceError::RateLimited => {
            crate::applog::warn(format!("skills: {doing}: GitHub rate limit reached"));
            RATE_LIMITED.to_string()
        }
        SourceError::Failed(raw) => {
            crate::applog::warn(format!("skills: {doing}: {raw}"));
            LIST_FAILED.to_string()
        }
    }
}

/// The skills phr-foundry's head commit offers. Descriptions stay `None`:
/// they come from the installed copy, not one request per skill.
pub async fn list_available<S: FoundrySource>(source: &S) -> Result<Listing, String> {
    let commit = source.head().await.map_err(|e| sentence(e, "reading the head commit"))?;
    let tree = source.tree(&commit).await.map_err(|e| sentence(e, "reading the file tree"))?;
    let bytes = source
        .file(&commit, MARKETPLACE, MARKETPLACE_CAP)
        .await
        .map_err(|e| sentence(e, "reading marketplace.json"))?;
    let text = String::from_utf8(bytes).map_err(|e| sentence(SourceError::Failed(format!("marketplace.json: {e}")), "reading marketplace.json"))?;
    let kits = parse_marketplace(&text).map_err(|e| sentence(SourceError::Failed(e), "reading marketplace.json"))?;
    Ok(Listing { commit, skills: skills_in_tree(&kits, &tree) })
}
