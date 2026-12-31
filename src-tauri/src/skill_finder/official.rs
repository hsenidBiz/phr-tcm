//! Anthropic's own plugin list (`anthropics/claude-plugins-official`), read
//! for the Skill Finder to browse. Every field is untrusted text: it is
//! cleaned and capped here, and a plugin's name is the only part that is ever
//! handed to `claude`, which is why it must pass `valid_plugin_name`.

use std::collections::BTreeSet;

use serde_json::Value;

use super::catalogue::{OFFICIAL, PICKS};
use crate::cache::{self, keys};
use crate::skills::source::{GithubFoundry, SourceError, BRANCH, MARKETPLACE};

/// The most of the list that is read. It is about 160 KB today.
pub const OFFICIAL_CAP: u64 = 2 * 1024 * 1024;
/// The most entries that are kept.
pub const MAX_ENTRIES: usize = 2000;
const SHORT_CAP: usize = 80;
const LONG_CAP: usize = 2000;
pub const OFFICIAL_NOTE: &str =
    "Anthropic's list couldn't be read just now. Choose Refresh to try again.";

/// One plugin of the list, cleaned.
#[derive(Clone, Debug, PartialEq)]
pub struct OfficialPlugin {
    pub name: String,
    /// `displayName`, or the name.
    pub title: String,
    pub description: String,
    pub author: Option<String>,
    pub category: Option<String>,
    pub homepage: Option<String>,
}

/// `^[a-z0-9][a-z0-9._-]{0,63}$`. It starts with a letter or digit, so it can
/// never read as a command-line option.
pub fn valid_plugin_name(name: &str) -> bool {
    let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    name.len() <= 64
        && name.bytes().next().is_some_and(plain)
        && name.bytes().all(|b| plain(b) || matches!(b, b'.' | b'_' | b'-'))
}

/// Characters that reorder the text around them on screen.
fn is_bidi(c: char) -> bool {
    matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Without control or direction characters (a line break or tab leaves a
/// space), trimmed and cut to `cap` characters; `None` when nothing is left.
fn clean(value: Option<&Value>, cap: usize) -> Option<String> {
    let text: String = value?
        .as_str()?
        .chars()
        .filter_map(|c| match c {
            '\n' | '\r' | '\t' => Some(' '),
            c if c.is_control() || is_bidi(c) => None,
            c => Some(c),
        })
        .collect();
    let cut: String = text.trim().chars().take(cap).collect();
    let cut = cut.trim_end();
    (!cut.is_empty()).then(|| cut.to_string())
}

fn https_address(value: Option<&Value>) -> Option<String> {
    let raw = value?.as_str()?;
    let odd = |c: char| c.is_control() || c.is_whitespace() || is_bidi(c);
    if !raw.starts_with("https://") || raw.len() > LONG_CAP || raw.chars().any(odd) {
        return None;
    }
    let url = reqwest::Url::parse(raw).ok()?;
    url.host_str()?;
    Some(url.to_string())
}

fn entry(value: &Value) -> Option<OfficialPlugin> {
    let name = value.get("name")?.as_str().filter(|n| valid_plugin_name(n))?.to_string();
    Some(OfficialPlugin {
        title: clean(value.get("displayName"), SHORT_CAP).unwrap_or_else(|| name.clone()),
        description: clean(value.get("description"), LONG_CAP).unwrap_or_default(),
        author: clean(value.get("author").and_then(|a| a.get("name")), SHORT_CAP),
        category: clean(value.get("category"), SHORT_CAP),
        homepage: https_address(value.get("homepage")),
        name,
    })
}

/// The list's plugins: the first of each name, without the ones TCM already
/// shows as a pick.
pub fn parse(text: &str) -> Result<Vec<OfficialPlugin>, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("marketplace.json: {e}"))?;
    let plugins = value
        .get("plugins")
        .and_then(Value::as_array)
        .ok_or_else(|| "marketplace.json has no plugins list".to_string())?;
    let mut seen: BTreeSet<String> =
        PICKS.iter().filter(|p| p.marketplace == OFFICIAL).map(|p| p.plugin.to_string()).collect();
    Ok(plugins
        .iter()
        .filter_map(entry)
        .filter(|p| seen.insert(p.name.clone()))
        .take(MAX_ENTRIES)
        .collect())
}

async fn read(source: &GithubFoundry) -> Result<Vec<OfficialPlugin>, String> {
    let bytes = source
        .raw_file(OFFICIAL.repo, BRANCH, MARKETPLACE, OFFICIAL_CAP)
        .await
        .map_err(|e| match e {
            SourceError::RateLimited => "GitHub rate limit reached".to_string(),
            SourceError::Failed(raw) => raw,
        })?;
    parse(&String::from_utf8(bytes).map_err(|e| format!("marketplace.json: {e}"))?)
}

/// The list, from the session copy unless `refresh`; stored on success only.
pub async fn official_list(source: &GithubFoundry, refresh: bool) -> Result<Vec<OfficialPlugin>, String> {
    let key = keys::skill_finder_official();
    if !refresh {
        if let Some(hit) = cache::session_fresh(&key, keys::SKILL_FINDER_OFFICIAL_TTL) {
            return Ok(hit);
        }
    }
    let list = read(source).await.map_err(|raw| {
        crate::applog::warn(format!("skill finder: reading Anthropic's list: {raw}"));
        OFFICIAL_NOTE.to_string()
    })?;
    cache::session_put(&key, list.clone());
    Ok(list)
}
