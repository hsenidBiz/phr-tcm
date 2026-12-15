//! The key a feature's attachments are named with: the wiki page's id, or, when the
//! wiki gave the page none, `p` and eight hex digits made from the page's path.
//! The registry keeps it as a JSON number or a JSON string, the way the Python skill does.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::registry::{log, sha, stage_of, Registry};
use super::stages::STAGES;

/// A key made from a path: `^p[0-9a-f]{8}$`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct MadeKey(String);

impl TryFrom<String> for MadeKey {
    type Error = String;

    fn try_from(s: String) -> Result<Self, String> {
        let b = s.as_bytes();
        let ok = b.len() == 9 && b[0] == b'p' && b[1..].iter().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c));
        if ok {
            Ok(MadeKey(s))
        } else {
            Err(format!("`{s}` is not an attachment key: expected a page id or p and eight lower-case hex digits"))
        }
    }
}

impl From<MadeKey> for String {
    fn from(k: MadeKey) -> String {
        k.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FeatureKey {
    Id(i64),
    Made(MadeKey),
}

impl From<i64> for FeatureKey {
    fn from(id: i64) -> Self {
        FeatureKey::Id(id)
    }
}

impl fmt::Display for FeatureKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FeatureKey::Id(n) => write!(f, "{n}"),
            FeatureKey::Made(k) => f.write_str(&k.0),
        }
    }
}

impl FeatureKey {
    pub fn is_made(&self) -> bool {
        matches!(self, FeatureKey::Made(_))
    }

    /// A decimal id or a made key.
    pub fn parse(s: &str) -> Option<FeatureKey> {
        if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
            return s.parse().ok().map(FeatureKey::Id);
        }
        MadeKey::try_from(s.to_string()).ok().map(FeatureKey::Made)
    }
}

/// The page's id, else `p` and the first eight hex digits of the SHA-256 of the lowercased path.
pub fn feature_key(path: &str, page_id: Option<i64>) -> FeatureKey {
    match page_id {
        Some(id) => FeatureKey::Id(id),
        None => FeatureKey::Made(MadeKey(format!("p{}", &sha(path.to_lowercase().as_bytes())[..8]))),
    }
}

/// The key `reg` would take: `own`, when no stage records an attachment with a name and the key differs.
pub fn own_key_move(reg: &Registry, own: &FeatureKey) -> Option<FeatureKey> {
    let named = STAGES.iter().any(|spec| stage_of(reg, spec).attachments.values().any(|a| a.name.is_some()));
    (!named && *own != reg.wiki.feature_id).then(|| own.clone())
}

/// workspace.py take_own_key: None when any stage records an attachment with a name, or the key is already `own`.
/// Otherwise sets reg.wiki.feature_id = own, logs "attachment key changed from {old} to {own}", returns the note.
pub fn take_own_key(reg: &mut Registry, own: FeatureKey, today: &str) -> Option<String> {
    let own = own_key_move(reg, &own)?;
    let old = std::mem::replace(&mut reg.wiki.feature_id, own.clone());
    log(reg, &format!("attachment key changed from {old} to {own}"), today);
    Some(format!("The key in the attachment names changed from {old} to {own}. No attachment had the old one"))
}

pub fn no_id_note(key: &FeatureKey) -> String {
    format!("Azure DevOps gave the feature page no ID. Its attachments are named with the key {key}")
}
