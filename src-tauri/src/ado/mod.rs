//! Azure DevOps REST client.
//!
//! SAFETY INVARIANT: this client exposes GET (and later POST/PATCH) only.
//! Never add a DELETE method — enforced by tests/suite/ado.rs, which scans every
//! source file under src/ except ado/deletion.rs.
//!
//! Layout: this file owns the client type, its constructors and the wire
//! DTOs; `transport` owns the HTTP verbs + error mapping; `endpoints` owns
//! the work-item-tracking API calls. Test plans and the Work Manager extend
//! the same client from `ado_testplan` / `work_board`.

pub mod attachments;
pub mod bugs;
pub mod feature_children;
pub mod endpoints;
pub mod fanout;
pub mod field_rules;
pub mod rule_errors;
pub mod wiki_read;
/// The one audited home of HTTP PUT (wiki pages and attachments), plus one task comment.
pub mod wiki_write;
pub mod wit_batch;
pub mod work_item_brief;
pub use endpoints::{tags_write_ops, RelinkOutcome};
/// The single, audited exception to the no-DELETE rule. See its header.
pub mod deletion;
pub mod permissions;
pub mod single_flight;
pub mod throttle;
pub(crate) mod transport;
pub use transport::{network_error, said, NET_GENERIC, NET_TIMEOUT, NET_UNREACHABLE, REPO_UNAVAILABLE};
pub(crate) use transport::tidy;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct Project {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct Org {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct PbiHit {
    pub id: i32,
    pub title: String,
    pub work_item_type: String,
    pub project: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct TestCaseSummary {
    pub id: i32,
    pub title: String,
    pub tags: String,
    pub automation_status: String,
}

/// A test case's state and where it sits, for the Playwright export's
/// Metadata table.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct CaseMeta {
    pub id: i32,
    pub state: String,
    pub area_path: String,
    pub iteration_path: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct FieldRef {
    pub name: String,
    pub reference_name: String,
}

/// One wiki-search hit: enough to let the AI pick a page, then call
/// `get_wiki_page` with `wiki_id` + `path` for the full content.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct WikiHit {
    pub file_name: String,
    pub path: String,
    pub wiki_name: String,
    pub wiki_id: String,
    /// The project the page's wiki belongs to: the argument for a search of
    /// one project, the result's own project for an organization-wide one.
    pub project: String,
    /// Joined highlight fragments from all matched fields (may be empty).
    pub highlights: String,
}

/// A wiki page's full content, fetched after a `WikiHit` narrows the path.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct WikiPage {
    pub path: String,
    pub content: String,
}

/// A fully-loaded Test Case for the editor: steps parsed from the XML blob,
/// preconditions read as Markdown. `id` doubles as update_id when the
/// editor saves.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct TestCaseFull {
    pub id: i32,
    pub title: String,
    pub tags: String,
    pub automation_status: String,
    pub steps: Vec<crate::steps_xml::Step>,
    /// The steps as TCM read them before step text was Markdown - one line,
    /// formatting stripped (`steps_xml::parse_steps_text`) - and only when
    /// that differs from `steps`. A queue draft or cache saved before then
    /// holds this reading; the webview's review counts a step equal to
    /// either as unchanged, as the save itself does (`steps_unchanged`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps_legacy: Option<Vec<crate::steps_xml::Step>>,
    /// Real ADO step ids (document order, aligned with `steps`) - the runner
    /// needs them to build iterationDetails.
    pub step_ids: Vec<String>,
    /// The Steps field EXACTLY as Azure DevOps holds it.
    ///
    /// `steps` above is a lossy read: parse_steps_xml keeps a step's lines,
    /// bold and italic, but links and embedded screenshots do not survive it. Writing that
    /// back would delete them from the work item. Keeping the original
    /// lets a save ask "did the user actually change the steps?" and, when
    /// the answer is no, leave the field out of the patch entirely.
    pub steps_xml: String,
    pub module_value: String,
    /// The List of Prerequisites as Markdown: the field's HTML read back
    /// (`case_markdown::prereq_html_to_md`), or its text as-is when the
    /// work item stores the field as Markdown.
    pub preconditions: String,
    /// The prerequisites as TCM read them before they were Markdown
    /// (`steps_xml::html_to_text`), only when that differs from
    /// `preconditions` - what a draft or cache saved before then holds, and
    /// which a save counts as unchanged (see `steps_legacy`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preconditions_legacy: Option<String>,
    /// The prerequisites field EXACTLY as Azure DevOps holds it, and its
    /// storage format - what a save compares with to leave the field out
    /// when it was not edited. `None` when no prerequisites field was read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preconditions_stored: Option<StoredText>,
    /// `Microsoft.VSTS.Common.Priority`, 1-4; `None` when the work item has
    /// none (or one outside the picklist).
    pub priority: Option<i32>,
    /// True once this case's step attachments were read from Azure DevOps
    /// (`load_step_attachments`). False means "not read", never "none".
    #[serde(default)]
    pub attachments_read: bool,
}

/// A rich-text field as Azure DevOps holds it: its raw value, and whether
/// the work item stores it as Markdown (`multilineFieldsFormat`) rather
/// than HTML.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct StoredText {
    pub value: String,
    pub markdown: bool,
}

/// A test case's own words and the project it is in: each step's action
/// then its expected result, in order (what the Auto Test seen check reads).
#[derive(Debug, Clone, PartialEq)]
pub struct CaseText {
    pub id: i32,
    pub project: String,
    pub text: Vec<String>,
}

/// What a blank value means on an update.
///
/// The two callers genuinely disagree, and conflating them was a bug in both
/// directions. An IMPORT must never erase: a blank column in a file is the
/// absence of an opinion, and letting it through would wipe data the file
/// never mentioned. A FORM the user emptied is the opposite: they deleted
/// the tags on purpose, and skipping the write left the old value in Azure
/// DevOps while the app said "Updated".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlankPolicy {
    /// Imports: a blank leaves whatever Azure DevOps already has.
    Skip,
    /// Editor and Bulk Edit: a blank clears the field.
    Clear,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct BugTypeInfo {
    pub wi_type: String,
    pub repro_field: String,
    pub has_severity: bool,
}

// Clone so a failed operation can be REPORTED as well as returned -
// DeleteOutcome carries the real error per item instead of a flattened
// string, and that struct is Clone.
#[derive(Debug, Clone, PartialEq, thiserror::Error, Serialize, specta::Type)]
#[serde(tag = "kind", content = "detail")]
pub enum AdoError {
    #[error("unauthorized")]
    Unauthorized,
    // u32 (not u64): specta forbids BigInt-style types crossing IPC.
    #[error("rate limited, retry after {retry_after_secs}s")]
    RateLimited { retry_after_secs: u32 },
    #[error("forbidden")]
    Forbidden,
    #[error("not found")]
    NotFound,
    /// A git repository that Azure DevOps answers for with TF401019 /
    /// `GitRepositoryNotFoundException`: it is disabled, or the signed-in
    /// person cannot read it. Azure DevOps uses one 404 for both, so the
    /// sentence says both. Only `transport::handle_json` makes this, from
    /// the body of a 404; the body itself goes to the log, never here.
    #[error("{}", REPO_UNAVAILABLE)]
    RepositoryUnavailable,
    #[error("http {status}")]
    Http { status: u16, body: String },
    #[error("network: {0}")]
    Network(String),
}

impl AdoError {
    /// What to show a person for this error. `Display` of `Http` is the
    /// bare "http 400" - this app's own name for the status - while the
    /// sentence Azure DevOps sent explaining itself sits in `body`. A
    /// failure list built from `to_string()` showed 69 cases refused with
    /// "http 0" and not a word of why (2026-09-22); this is what it should
    /// have shown.
    pub fn user_text(&self) -> String {
        match self {
            AdoError::Http { body, .. } if !body.trim().is_empty() => body.trim().to_string(),
            other => other.to_string(),
        }
    }
}

impl AdoError {
    /// This error with a rule refusal's body replaced by its plain sentence,
    /// for a caller that shows `user_text()` or carries the error to the
    /// screen. Any other error comes back as it was.
    pub fn with_plain_body(self) -> AdoError {
        match self {
            AdoError::Http { status, body } if (400..500).contains(&status) => {
                match rule_errors::plain_reason(&body, &Default::default()) {
                    Some(said) => AdoError::Http { status, body: said },
                    None => AdoError::Http { status, body },
                }
            }
            other => other,
        }
    }

    /// What an editor save or a single create of a Test Case shows. A 400
    /// that names the field a rule refused becomes one plain sentence per
    /// field ("Module is required"), through the same parser the queue's
    /// `$batch` answers use; every other failure reads as it always did.
    pub fn plain_text(&self) -> String {
        if let AdoError::Http { status: 400..=499, body } = self {
            if let Some(said) = rule_errors::plain_reason(body, &Default::default()) {
                return said;
            }
        }
        self.to_string()
    }
}

pub(crate) fn tc_ids_i32(ids: &[i64]) -> Vec<i32> {
    ids.iter().map(|i| *i as i32).collect()
}

/// How long connecting may take before a request gives up.
/// How many requests one read sends at the same time (chunked reads, per
/// item lookups). Every request still goes through the pacer and any hold
/// Azure DevOps asked for.
pub const READ_CONCURRENCY: usize = 4;

pub const HTTP_CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
/// How long any one request may take, start to last byte.
pub const HTTP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);
/// The `$batch` POST alone: up to 200 creates executed server-side in one call.
pub const BATCH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(180);
/// The longest any one attachment upload may take, however large.
pub const UPLOAD_TIMEOUT_CAP: std::time::Duration = std::time::Duration::from_secs(30 * 60);
/// The slowest upload rate an attachment deadline allows for: 128 KiB/s.
const UPLOAD_MIN_BYTES_PER_SEC: usize = 128 * 1024;

/// The deadline for uploading an attachment of `bytes` bytes.
///
/// `HTTP_TIMEOUT` is start-to-last-byte, so a screen recording or a large
/// "Attach file" on a slow link used to be cut off at 60 s however well it
/// was going. One second per 128 KiB, never less than the ordinary
/// deadline and never more than `UPLOAD_TIMEOUT_CAP`. Both upload paths
/// call this, so their deadlines cannot drift apart.
pub fn upload_timeout(bytes: usize) -> std::time::Duration {
    let secs = (bytes / UPLOAD_MIN_BYTES_PER_SEC) as u64;
    std::time::Duration::from_secs(secs)
        .max(HTTP_TIMEOUT)
        .min(UPLOAD_TIMEOUT_CAP)
}

/// The deadline settings every ADO/sign-in HTTP client shares, so the
/// pooled production client and the unpooled loopback-only one below
/// cannot drift apart.
fn client_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .connect_timeout(HTTP_CONNECT_TIMEOUT)
        .timeout(HTTP_TIMEOUT)
}

/// The one HTTP client every Azure DevOps and sign-in request uses.
///
/// reqwest has no timeout by default, so a half-open connection (sleep and
/// resume, a VPN flap, a stalled proxy) used to wait forever - holding the
/// submit claim, or the token refresh every command waits on. One client
/// also keeps the connection pool and TLS sessions, which a client per
/// command threw away.
pub fn http_client() -> reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            client_builder()
                .build()
                .unwrap_or_else(|e| {
                    crate::applog::error(format!("could not build the HTTP client with deadlines: {e}"));
                    // Not `Client::new()`: tests/suite/ado_network.rs scans for it.
                    reqwest::ClientBuilder::new().build().unwrap_or_default()
                })
        })
        .clone()
}

/// True when `url`'s host is loopback (127.0.0.1, localhost, ::1) - the
/// only place a `wiremock::MockServer` ever listens. Parsed with the same
/// `reqwest::Url` reqwest itself will connect with, so a lookalike host
/// (`127.0.0.1.evil.example`) cannot be mistaken for the real thing.
pub fn is_loopback_base(url: &str) -> bool {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        // IPv6 hosts come back bracketed ("[::1]"): strip them before
        // comparing, rather than adding a second literal to keep in sync.
        .is_some_and(|h| matches!(h.trim_start_matches('[').trim_end_matches(']'), "127.0.0.1" | "localhost" | "::1"))
}

/// A client for a loopback base URL: the same deadlines as `http_client()`,
/// but no idle-connection pool.
///
/// `http_client()` is one process-wide, pooled client, and every test in a
/// binary shares its keep-alive pool - while each test's `MockServer` shuts
/// down at the end of that test. A pooled idle connection to a now-dead
/// mock can be handed out to a different, still-running test, which then
/// sees a phantom "connection to Azure DevOps failed". Real Azure DevOps
/// and Entra hosts are never loopback, so this path is test-only.
pub(crate) fn unpooled_loopback_client() -> reqwest::Client {
    client_builder()
        .pool_max_idle_per_host(0)
        .build()
        .unwrap_or_else(|e| {
            crate::applog::error(format!("could not build the loopback HTTP client: {e}"));
            reqwest::ClientBuilder::new().build().unwrap_or_default()
        })
}

/// The right client for a base URL: unpooled on loopback (see
/// `unpooled_loopback_client`), the shared pooled client everywhere else.
fn client_for(base_url: &str) -> reqwest::Client {
    if is_loopback_base(base_url) {
        unpooled_loopback_client()
    } else {
        http_client()
    }
}

#[derive(Clone)]
pub struct AdoClient {
    pub(crate) http: reqwest::Client,
    pub(crate) token: String,
    pub(crate) base_url: String, // "https://dev.azure.com" in prod, mock server in tests
    pub(crate) vssps_base_url: String, // "https://app.vssps.visualstudio.com" in prod
    /// The cache's tag for the account signed in when this client was made
    /// (see `cache::owner`; never a token). Work shared between askers is
    /// keyed by it so one account never joins another's.
    pub(crate) account: String,
}

impl AdoClient {
    pub fn new(access_token: String) -> Self {
        Self::with_base_urls(
            access_token,
            "https://dev.azure.com".to_string(),
            "https://app.vssps.visualstudio.com".to_string(),
        )
    }

    pub fn with_base_url(access_token: String, base_url: String) -> Self {
        let vssps = base_url.clone();
        Self::with_base_urls(access_token, base_url, vssps)
    }

    /// A loopback test client whose ordinary per-request deadline is
    /// `timeout` instead of `HTTP_TIMEOUT`, so a test can show a request
    /// outlasting it without waiting a minute. Refuses a non-loopback base:
    /// production requests always carry the real deadline.
    pub fn with_base_url_and_timeout(
        access_token: String,
        base_url: String,
        timeout: std::time::Duration,
    ) -> Self {
        assert!(is_loopback_base(&base_url), "a shortened deadline is for loopback tests only");
        let mut client = Self::with_base_url(access_token, base_url);
        client.http = client_builder()
            .timeout(timeout)
            .pool_max_idle_per_host(0)
            .build()
            .expect("loopback test client");
        client
    }

    pub fn with_base_urls(access_token: String, base_url: String, vssps_base_url: String) -> Self {
        Self {
            http: client_for(&base_url),
            token: access_token,
            base_url,
            vssps_base_url,
            account: crate::cache::owner(),
        }
    }

    /// The same client acting for the account the cache tags `tag`. Tests
    /// use it to stand in for a second sign-in without touching the
    /// process-wide cache.
    pub fn for_account(mut self, tag: &str) -> Self {
        self.account = tag.to_string();
        self
    }
}
