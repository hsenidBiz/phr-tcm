//! The ONLY file in this client permitted to send an HTTP PUT.
//!
//! It writes the skill runtime's own wiki pages (only under a feature's
//! Test Analysis / Test Design page) and wiki attachments, and posts one
//! task comment. Everything else in the client stays GET / POST / PATCH:
//! `tests/suite/ado_put.rs` scans every other source file and fails the
//! build if one issues a PUT. This mirrors the single audited DELETE in
//! `deletion.rs`: one small module for a reviewer to audit.
//!
//! ## The limits, enforced by test rather than discipline
//!
//! 1. **Guard first, a refusal sends nothing.** Every public function checks
//!    its inputs before it builds a request: the organization, project and
//!    wiki segments cannot move the route, the page path is one of the two
//!    writable pages (or one page directly under them), the attachment name
//!    has the fixed `F<digits>-<stem>-v<digits>.(svg|json)` shape.
//! 2. **Never silently normalised.** A path with a dot segment, an empty
//!    segment or a backslash is refused, not tidied into an allowed one.
//! 3. **Updates carry the version read.** An update sends `If-Match`; a page
//!    that moved since is `Changed`, never overwritten.
//! 4. **No work item is created here.** The comment endpoint is the only
//!    work-item route in this file, and it is a POST on an existing item.

use base64::Engine;
use reqwest::header::{HeaderMap, ETAG};

use super::endpoints::{percent_encode_path, percent_encode_segment};
use super::wiki_read::{segment_ok, WikiRef};
use super::{AdoClient, AdoError};

/// A page whose first segment under the feature starts with one of these is never written.
pub const PROTECTED_PREFIXES: [&str; 2] = ["requirement", "solution"];
/// The only two pages under a feature that may be written (or one page directly under either).
pub const WRITABLE_PARENTS: [&str; 2] = ["Test Analysis", "Test Design"];
/// How many `-vN` names an attachment upload tries before it gives up.
pub const MAX_ATTACHMENT_TRIES: u32 = 20;

const NO_VERSION: &str =
    "The page was saved but Azure DevOps returned no version: run skill_setup before the next publish.";

#[derive(Debug, Clone, PartialEq)]
pub enum WikiWriteError {
    /// The page moved on the wiki since it was read.
    Changed { path: String },
    /// An attachment with that name is already on the wiki.
    NameTaken,
    /// A guard refusal; the text is the sentence.
    Refused(String),
    Ado(AdoError),
}

impl std::fmt::Display for WikiWriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WikiWriteError::Changed { path } => {
                write!(f, "{path} changed on the wiki since it was read: run skill_setup first")
            }
            WikiWriteError::NameTaken => write!(f, "That attachment name is already taken on the wiki"),
            WikiWriteError::Refused(s) => write!(f, "{s}"),
            WikiWriteError::Ado(e) => write!(f, "{}", e.user_text()),
        }
    }
}

impl std::error::Error for WikiWriteError {}

impl From<AdoError> for WikiWriteError {
    fn from(e: AdoError) -> Self {
        WikiWriteError::Ado(e)
    }
}

fn refused(s: &str) -> WikiWriteError {
    WikiWriteError::Refused(s.to_string())
}

/// The segments of an absolute wiki path, or `None` when anything in it would
/// have to be normalised: no leading slash, an empty segment (a doubled or
/// trailing slash), a dot segment, or a backslash.
fn strict_segments(p: &str) -> Option<Vec<&str>> {
    let rest = p.strip_prefix('/')?;
    if rest.is_empty() || p.contains('\\') {
        return None;
    }
    let segs: Vec<&str> = rest.split('/').collect();
    if segs
        .iter()
        .any(|s| s.trim() != *s || s.is_empty() || s.chars().all(|c| c == '.'))
    {
        return None;
    }
    Some(segs)
}

/// The feature segments are compared exactly (they come from the wiki itself); only the
/// Test Analysis / Test Design parent is case-insensitive.
/// Ok only for `<feature>/Test Analysis` or `<feature>/Test Design`, or one page directly under
/// either (case-insensitive segment compare). Never the feature page itself, never a page whose
/// first segment under the feature starts with requirement/solution, never anything outside it.
pub fn page_allowed(feature_path: &str, path: &str) -> Result<(), WikiWriteError> {
    const NOT_ALLOWED: &str =
        "Test Case Manager only writes the Test Analysis and Test Design pages under a feature.";
    let (Some(feature), Some(page)) = (strict_segments(feature_path), strict_segments(path)) else {
        return Err(refused(NOT_ALLOWED));
    };
    let n = feature.len();
    if page.len() != n + 1 && page.len() != n + 2 {
        return Err(refused(NOT_ALLOWED));
    }
    if !feature.iter().zip(page.iter()).all(|(a, b)| a == b) {
        return Err(refused(NOT_ALLOWED));
    }
    let parent = page[n].to_ascii_lowercase();
    if PROTECTED_PREFIXES.iter().any(|p| parent.starts_with(p)) {
        return Err(refused(NOT_ALLOWED));
    }
    if !WRITABLE_PARENTS.iter().any(|w| w.eq_ignore_ascii_case(page[n])) {
        return Err(refused(NOT_ALLOWED));
    }
    Ok(())
}

/// `F<digits>-<stem>-v<digits>.(svg|json)`, stem `[A-Za-z0-9._-]+`, nothing else.
pub fn attachment_name_allowed(name: &str) -> Result<(), WikiWriteError> {
    let ok = (|| {
        let base = name.strip_suffix(".svg").or_else(|| name.strip_suffix(".json"))?;
        let rest = base.strip_prefix('F')?;
        let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits == 0 {
            return None;
        }
        let rest = rest[digits..].strip_prefix('-')?;
        let (stem, ver) = rest.rsplit_once("-v")?;
        let stem_ok = !stem.is_empty()
            && !stem.contains("..")
            && stem.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
        let ver_ok = !ver.is_empty() && ver.chars().all(|c| c.is_ascii_digit());
        (stem_ok && ver_ok).then_some(())
    })();
    ok.ok_or_else(|| refused("That attachment name is not one Test Case Manager writes."))
}

fn wiki_segments_ok(w: &WikiRef) -> Result<(), WikiWriteError> {
    if segment_ok(&w.org) && segment_ok(&w.project) && segment_ok(&w.wiki) {
        Ok(())
    } else {
        Err(refused("That organization, project or wiki is not one Test Case Manager can write to."))
    }
}

fn wiki_root(base: &str, w: &WikiRef) -> String {
    format!(
        "{}/{}/{}/_apis/wiki/wikis/{}",
        base,
        percent_encode_segment(&w.org),
        percent_encode_segment(&w.project),
        percent_encode_segment(&w.wiki)
    )
}

/// The status a failed write maps to, the same way the transport maps one.
fn status_error(status: u16, retry_after: u32, body: String) -> AdoError {
    match status {
        401 => AdoError::Unauthorized,
        403 => AdoError::Forbidden,
        404 => AdoError::NotFound,
        429 => AdoError::RateLimited { retry_after_secs: retry_after },
        s => AdoError::Http { status: s, body },
    }
}

/// What `send_put` hands back for the caller to map.
struct Sent {
    status: u16,
    headers: HeaderMap,
    retry_after: u32,
    body: String,
}

fn etag_of(headers: &HeaderMap) -> Option<String> {
    headers
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

impl AdoClient {
    /// Create (version None) or update (version Some). Returns the new ETag. Sends If-Match on update.
    pub async fn put_wiki_page(
        &self,
        w: &WikiRef,
        feature_path: &str,
        path: &str,
        content: &str,
        version: Option<&str>,
    ) -> Result<String, WikiWriteError> {
        wiki_segments_ok(w)?;
        page_allowed(feature_path, path)?;
        let url = format!(
            "{}/pages?path={}&api-version=7.1",
            wiki_root(&self.base_url, w),
            percent_encode_path(path)
        );
        let mut headers = vec![("Content-Type", "application/json".to_string())];
        if let Some(v) = version {
            headers.push(("If-Match", v.to_string()));
        }
        let body = serde_json::json!({ "content": content }).to_string();
        let sent = self.send_put(&url, &headers, body).await?;
        match sent.status {
            200 | 201 => etag_of(&sent.headers).ok_or_else(|| refused(NO_VERSION)),
            // 409 on a create means someone made the page since it was read.
            412 | 409 => Err(WikiWriteError::Changed { path: path.to_string() }),
            s => Err(status_error(s, sent.retry_after, sent.body).into()),
        }
    }

    /// Upload one attachment. Returns the path Azure DevOps gives it.
    ///
    /// The body is the file's bytes base64-encoded. The reference says
    /// "Stream", but base64 text is what the published `ado.py` client sends
    /// and what this endpoint accepts: raw bytes are stored corrupted.
    pub async fn put_wiki_attachment(
        &self,
        w: &WikiRef,
        name: &str,
        bytes: &[u8],
    ) -> Result<String, WikiWriteError> {
        wiki_segments_ok(w)?;
        attachment_name_allowed(name)?;
        let url = format!(
            "{}/attachments?name={}&api-version=7.1",
            wiki_root(&self.base_url, w),
            percent_encode_segment(name)
        );
        let body = base64::engine::general_purpose::STANDARD.encode(bytes);
        let headers = vec![("Content-Type", "application/octet-stream".to_string())];
        let sent = self.send_put(&url, &headers, body).await?;
        let status = sent.status;
        match status {
            200 | 201 => serde_json::from_str::<serde_json::Value>(&sent.body)
                .ok()
                .and_then(|v| v["path"].as_str().map(str::to_string))
                .ok_or_else(|| refused("The file was uploaded but Azure DevOps did not say where it is stored: try publishing again.")),
            // The wiki says "already exists" on more than one status (a 500 has been seen), so the words decide.
            _ if sent.body.to_ascii_lowercase().contains("already exists") => Err(WikiWriteError::NameTaken),
            401 | 403 | 404 | 429 => Err(status_error(status, sent.retry_after, sent.body).into()),
            409 => Err(WikiWriteError::NameTaken),
            s if (400..500).contains(&s) && sent.body.to_ascii_lowercase().contains("already exist") => {
                Err(WikiWriteError::NameTaken)
            }
            s => Err(status_error(s, sent.retry_after, sent.body).into()),
        }
    }

    /// Add a comment (HTML) to an existing work item. A POST, kept here because it is part of
    /// the same audited write set.
    pub async fn post_work_item_comment(
        &self,
        org: &str,
        project: &str,
        id: i32,
        html: &str,
    ) -> Result<i64, WikiWriteError> {
        if !segment_ok(org) || !segment_ok(project) || id <= 0 {
            return Err(refused("That organization, project or work item is not one Test Case Manager can write to."));
        }
        let url = format!(
            "{}/{}/{}/_apis/wit/workItems/{}/comments?api-version=7.1-preview.4",
            self.base_url,
            percent_encode_segment(org),
            percent_encode_segment(project),
            id
        );
        let v = self.post_json(url, &serde_json::json!({ "text": html })).await?;
        v["id"]
            .as_i64()
            .or_else(|| v["commentId"].as_i64())
            .ok_or_else(|| refused("The comment was posted but Azure DevOps returned no id."))
    }

    /// The one PUT sender. Paced and logged like every other call; the body is read before the
    /// status is matched, and logged (capped) when the call failed. It honours the server's
    /// "slow down" as the transport does. Returns status, headers and body for the caller to map.
    async fn send_put(
        &self,
        url: &str,
        headers: &[(&str, String)],
        body: String,
    ) -> Result<Sent, AdoError> {
        super::throttle::pace(true).await;
        let started = std::time::Instant::now();
        let mut req = self
            .http
            .put(url)
            .bearer_auth(&self.token)
            .header("Accept", "application/json");
        for (k, v) in headers {
            req = req.header(*k, v);
        }
        let resp = req.body(body).send().await.map_err(|e| {
            crate::applog::error(format!("PUT {} failed to send: {e}", super::transport::tidy(url)));
            super::transport::network_error(&e)
        })?;
        let status = resp.status().as_u16();
        if let Some(secs) = super::transport::server_delay(&resp) {
            super::throttle::note_server_delay(secs);
        }
        let headers_back = resp.headers().clone();
        let retry_after = super::transport::retry_after(&resp);
        let text = resp.text().await.unwrap_or_default();
        let ms = started.elapsed().as_millis();
        let line = format!("PUT {} -> {status} in {ms} ms", super::transport::tidy(url));
        if (200..=299).contains(&status) {
            crate::applog::info(line);
        } else {
            let mut why = super::transport::said(text.trim()).chars().take(400).collect::<String>();
            if why.is_empty() {
                why = "(no response body)".into();
            }
            crate::applog::warn(format!("{line}: {why}"));
        }
        Ok(Sent { status, headers: headers_back, retry_after, body: text })
    }
}
