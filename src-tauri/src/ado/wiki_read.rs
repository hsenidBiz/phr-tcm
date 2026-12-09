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

fn tree_from(v: &Value) -> TreeNode {
    TreeNode {
        path: v["path"].as_str().unwrap_or("/").to_string(),
        id: v["id"].as_i64(),
        sub_pages: v["subPages"].as_array().map(|a| a.iter().map(tree_from).collect()).unwrap_or_default(),
    }
}

impl AdoClient {
    fn wiki_root(&self, w: &WikiRef) -> Result<String, AdoError> {
        if !wiki_name_ok(&w.wiki) {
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

    /// One file from the wiki's `.attachments` folder. `name` is a plain file name.
    pub async fn wiki_attachment_bytes(&self, w: &WikiRef, name: &str) -> Result<Vec<u8>, AdoError> {
        if name.is_empty() || name == "." || !wiki_name_ok(name) {
            return Err(AdoError::NotFound);
        }
        let wiki = self.get_json(format!("{}?api-version=7.1", self.wiki_root(w)?)).await?;
        let repo = wiki["repositoryId"].as_str().filter(|r| !r.is_empty()).ok_or(AdoError::NotFound)?;
        let url = format!(
            "{}/{}/{}/_apis/git/repositories/{}/items?path={}&download=true&api-version=7.1",
            self.base_url,
            percent_encode_segment(&w.org),
            percent_encode_segment(&w.project),
            percent_encode_segment(repo),
            percent_encode_path(&format!("/.attachments/{name}"))
        );
        self.get_bytes(url).await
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
            WikiUrlTarget::Path { wiki, path } => (wiki, FeatureRef::Path(path)),
        };
        return Ok((WikiRef { org: org.to_string(), project: url_project, wiki }, feature));
    }
    if raw.starts_with('/') {
        let wiki = wiki
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .ok_or_else(|| "Say which wiki that page is in.".to_string())?;
        return Ok((
            WikiRef { org: org.to_string(), project: project.to_string(), wiki: wiki.to_string() },
            FeatureRef::Path(raw.to_string()),
        ));
    }
    Err("Give the feature page as a link to it, or as a path that starts with \"/\" and the wiki it is in.".to_string())
}
