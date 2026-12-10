//! Wiki reads that keep a page's version, plus the page tree, attachments and
//! the feature-page resolver. GET only.
//!
//! The version is the `ETag` header of the page response; a later write sends
//! it back so a page changed in between is refused rather than overwritten.

use serde_json::Value;

use super::endpoints::{
    parse_wiki_url, percent_encode_path, percent_encode_segment, wiki_url_org_project, WikiUrlTarget,
};
use super::{AdoClient, AdoError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WikiRef {
    pub org: String,
    pub project: String,
    pub wiki: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionedPage {
    pub path: String,
    pub id: Option<i64>,
    pub content: String,
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeNode {
    pub path: String,
    pub id: Option<i64>,
    pub sub_pages: Vec<TreeNode>,
    /// The page's file path in the wiki's repository (`gitItemPath`), when sent.
    pub git_item_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeatureRef {
    Path(String),
    Id(i64),
}

/// A wiki name that could change the route is refused before any request.
fn wiki_name_ok(wiki: &str) -> bool {
    !wiki.is_empty() && !wiki.contains('/') && !wiki.contains('\\') && !wiki.contains("..")
}

/// One URL segment (organization, project or wiki) that cannot move the route:
/// the URL parser drops a dot segment in any encoding, so `.` and `..` are
/// refused along with anything holding a separator.
pub(crate) fn segment_ok(s: &str) -> bool {
    !s.trim().is_empty() && s != "." && s != ".." && !s.contains('/') && !s.contains('\\')
}

/// The largest attachment read: an assistant can name any `.attachments` file.
pub(crate) const MAX_ATTACHMENT_BYTES: usize = 20 * 1024 * 1024;
const ATTACHMENT_TOO_LARGE: &str = "That attachment is too large to read.";

const BAD_REPOSITORY_PATH: &str = "That file path is not one Test Case Manager reads.";

/// A rooted path with no backslash, control character or `.`/`..` segment.
fn repository_path_ok(path: &str) -> bool {
    path.starts_with('/')
        && !path.contains('\\')
        && !path.chars().any(char::is_control)
        && !path.split('/').skip(1).any(|seg| seg == ".." || seg == ".")
}

fn tree_from(v: &Value) -> TreeNode {
    TreeNode {
        path: v["path"].as_str().unwrap_or("/").to_string(),
        id: v["id"].as_i64(),
        git_item_path: v["gitItemPath"].as_str().map(str::to_string),
        sub_pages: v["subPages"].as_array().map(|a| a.iter().map(tree_from).collect()).unwrap_or_default(),
    }
}

impl AdoClient {
    fn wiki_root(&self, w: &WikiRef) -> Result<String, AdoError> {
        if !segment_ok(&w.org) || !segment_ok(&w.project) || !segment_ok(&w.wiki) || !wiki_name_ok(&w.wiki) {
            return Err(AdoError::NotFound);
        }
        Ok(format!(
            "{}/{}/{}/_apis/wiki/wikis/{}",
            self.base_url,
            percent_encode_segment(&w.org),
            percent_encode_segment(&w.project),
            percent_encode_segment(&w.wiki)
        ))
    }

    /// GET returning the JSON body and the response's `ETag`, if it sent one.
    pub(crate) async fn get_json_with_etag(&self, url: String) -> Result<(Value, Option<String>), AdoError> {
        let resp = self
            .send(reqwest::Method::GET, &url, |r| r.header("Accept", "application/json"))
            .await?;
        let etag = resp
            .headers()
            .get(reqwest::header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let body = Self::handle_json(resp).await?;
        Ok((body, etag))
    }

    /// One page by path, with its version. A page that does not exist is `Ok(None)`.
    pub async fn wiki_page_versioned(
        &self,
        w: &WikiRef,
        path: &str,
        content: bool,
    ) -> Result<Option<VersionedPage>, AdoError> {
        let url = format!(
            "{}/pages?path={}&includeContent={}&api-version=7.1",
            self.wiki_root(w)?,
            percent_encode_path(path),
            content
        );
        match self.get_json_with_etag(url).await {
            Ok((body, version)) => Ok(Some(VersionedPage {
                path: body["path"].as_str().unwrap_or(path).to_string(),
                id: body["id"].as_i64(),
                content: body["content"].as_str().unwrap_or_default().to_string(),
                version,
            })),
            Err(AdoError::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The page and everything under it, without content.
    pub async fn wiki_tree(&self, w: &WikiRef, path: &str) -> Result<TreeNode, AdoError> {
        let url = format!(
            "{}/pages?path={}&recursionLevel=full&api-version=7.1",
            self.wiki_root(w)?,
            percent_encode_path(path)
        );
        Ok(tree_from(&self.get_json(url).await?))
    }

    /// The page path behind a page id (a URL that carries an id).
    pub async fn wiki_page_path_by_id(&self, w: &WikiRef, id: i64) -> Result<String, AdoError> {
        let url = format!("{}/pages/{}?api-version=7.1", self.wiki_root(w)?, id);
        let body = self.get_json(url).await?;
        body["path"].as_str().map(str::to_string).ok_or(AdoError::NotFound)
    }

    /// The wiki's repository id.
    async fn wiki_repository_id(&self, w: &WikiRef) -> Result<String, AdoError> {
        let wiki = self.get_json(format!("{}?api-version=7.1", self.wiki_root(w)?)).await?;
        wiki["repositoryId"].as_str().filter(|r| !r.is_empty()).map(str::to_string).ok_or(AdoError::NotFound)
    }

    /// One repository file's bytes by its rooted path (GET only, capped).
    async fn repository_item_bytes(&self, w: &WikiRef, repo: &str, path: &str) -> Result<Vec<u8>, AdoError> {
        let url = format!(
            "{}/{}/{}/_apis/git/repositories/{}/items?path={}&download=true&api-version=7.1",
            self.base_url,
            percent_encode_segment(&w.org),
            percent_encode_segment(&w.project),
            percent_encode_segment(repo),
            percent_encode_path(path)
        );
        self.get_bytes_capped(url, MAX_ATTACHMENT_BYTES).await
    }

    /// One file from the wiki's `.attachments` folder. `name` is a plain file name.
    pub async fn wiki_attachment_bytes(&self, w: &WikiRef, name: &str) -> Result<Vec<u8>, AdoError> {
        if name.is_empty() || name == "." || !wiki_name_ok(name) {
            return Err(AdoError::NotFound);
        }
        let repo = self.wiki_repository_id(w).await?;
        self.repository_item_bytes(w, &repo, &format!("/.attachments/{name}")).await
    }

    /// One file of the wiki's repository by its rooted path (a linked file).
    /// A 404 is `NotFound`: the wiki does not hold it. A path that is not
    /// rooted, climbs (`.` or `..` segments), holds a backslash or a control
    /// character is refused before any request.
    pub async fn wiki_file_bytes(&self, w: &WikiRef, path: &str) -> Result<Vec<u8>, AdoError> {
        if !repository_path_ok(path) {
            return Err(AdoError::Http { status: 400, body: BAD_REPOSITORY_PATH.to_string() });
        }
        let repo = self.wiki_repository_id(w).await?;
        self.repository_item_bytes(w, &repo, path).await
    }

    /// `get_bytes` that refuses a body over `max` bytes: by `Content-Length`
    /// when sent, and by counting the chunks as they arrive regardless.
    async fn get_bytes_capped(&self, url: String, max: usize) -> Result<Vec<u8>, AdoError> {
        let too_large = || AdoError::Http { status: 413, body: ATTACHMENT_TOO_LARGE.to_string() };
        let mut resp = self
            .send(reqwest::Method::GET, &url, |r| r.header("Accept", "application/octet-stream"))
            .await?;
        if !resp.status().is_success() {
            // Maps the status to its error; a success cannot reach here.
            return Self::handle_json(resp).await.and(Err(AdoError::NotFound));
        }
        if resp.content_length().is_some_and(|n| n > max as u64) {
            return Err(too_large());
        }
        let mut out = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|e| {
            crate::applog::warn(format!("reading {} body failed: {e}", super::tidy(&url)));
            super::network_error(&e)
        })? {
            if out.len() + chunk.len() > max {
                return Err(too_large());
            }
            out.extend_from_slice(&chunk);
        }
        Ok(out)
    }
}

const OTHER_ORG: &str = "The page is not in the organization Test Case Manager is signed in to.";

/// A feature page given as a wiki URL (id or `pagePath`) or as a path starting
/// with "/" plus `wiki`. Anything else is a sentence for the person.
pub fn resolve_feature_page(
    raw: &str,
    org: &str,
    project: &str,
    wiki: Option<&str>,
) -> Result<(WikiRef, FeatureRef), String> {
    let raw = raw.trim();
    let checked = |r: WikiRef, f: FeatureRef| {
        if segment_ok(&r.org) && segment_ok(&r.project) && segment_ok(&r.wiki) && wiki_name_ok(&r.wiki) {
            Ok((r, f))
        } else {
            Err("That link names an organization, project or wiki Test Case Manager cannot read.".to_string())
        }
    };
    if raw.starts_with("http://") || raw.starts_with("https://") {
        let (url_org, url_project) = wiki_url_org_project(raw)
            .ok_or_else(|| "That is not a link to a wiki page.".to_string())?;
        if !url_org.eq_ignore_ascii_case(org) {
            return Err(OTHER_ORG.to_string());
        }
        let target = parse_wiki_url(raw).ok_or_else(|| "That is not a link to a wiki page.".to_string())?;
        let (wiki, feature) = match target {
            WikiUrlTarget::Id { wiki, id } => {
                let id: i64 = id.parse().map_err(|_| "That link's page number is not a number.".to_string())?;
                (wiki, FeatureRef::Id(id))
            }
            // The browser shows a dash in a page name as `%252D`; one decode leaves `%2D`, which is the dash.
            WikiUrlTarget::Path { wiki, path } => (wiki, FeatureRef::Path(dash_from_escape(&path))),
        };
        return checked(WikiRef { org: org.to_string(), project: url_project, wiki }, feature);
    }
    if raw.starts_with('/') {
        let wiki = wiki
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .ok_or_else(|| "Say which wiki that page is in.".to_string())?;
        return checked(
            WikiRef { org: org.to_string(), project: project.to_string(), wiki: wiki.to_string() },
            FeatureRef::Path(raw.to_string()),
        );
    }
    Err("Give the feature page as a link to it, or as a path that starts with \"/\" and the wiki it is in.".to_string())
}

/// `%2D` (any case) read as the hyphen it stands for.
fn dash_from_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        if tail.len() >= 3 && tail.is_char_boundary(3) && tail[1..3].eq_ignore_ascii_case("2d") {
            out.push('-');
            rest = &tail[3..];
        } else {
            out.push('%');
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}
