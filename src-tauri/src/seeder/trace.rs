//! The per-environment record of every tag this app issued, every cycle it
//! deleted and every one it could not. It lives beside the other app data so
//! a clean-up can be finished (or explained) after a restart.

use super::names::new_tag;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const CAP: usize = 2_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Owner {
    CaseRun { run: String, case_id: i32 },
    Session { slot: u16 },
    Person,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IssuedTag {
    pub tag: String,
    pub owner: Owner,
    pub issued_ms: u64,
    pub closed_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Deletion {
    pub cycle_id: i64,
    pub name: String,
    pub total_rows: i64,
    pub at_ms: u64,
    pub by: Owner,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Leftover {
    pub cycle_id: Option<i64>,
    pub name: String,
    pub tag: String,
    pub reason: String,
    pub at_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Trace {
    #[serde(default)]
    pub tags: Vec<IssuedTag>,
    #[serde(default)]
    pub deletions: Vec<Deletion>,
    #[serde(default)]
    pub leftovers: Vec<Leftover>,
}

pub fn trace_path(data_dir: &Path, env_id: &str) -> PathBuf {
    data_dir.join("seeder-trace").join(format!("{env_id}.json"))
}

/// A missing or unreadable file is an empty trace.
pub fn load(path: &Path) -> Trace {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Trace::default();
    };
    serde_json::from_str(&text).unwrap_or_else(|_| {
        crate::applog::warn("seeder trace unreadable; starting empty");
        Trace::default()
    })
}

pub fn save(path: &Path, t: &Trace) -> Result<(), String> {
    let text = serde_json::to_string_pretty(t).map_err(|e| e.to_string())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    crate::ai_tools::atomic_write(path, &text)
}

impl Trace {
    /// A fresh tag, never one this trace has already seen.
    pub fn issue(&mut self, owner: Owner, now_ms: u64) -> String {
        let tag = loop {
            let t = new_tag();
            if !self.knows(&t) {
                break t;
            }
        };
        self.tags.push(IssuedTag { tag: tag.clone(), owner, issued_ms: now_ms, closed_ms: None });
        tag
    }

    pub fn close(&mut self, tag: &str, now_ms: u64) {
        for t in self.tags.iter_mut().filter(|t| t.tag == tag && t.closed_ms.is_none()) {
            t.closed_ms = Some(now_ms);
        }
    }

    pub fn knows(&self, tag: &str) -> bool {
        self.tags.iter().any(|t| t.tag == tag)
    }

    pub fn open_tags(&self) -> Vec<&IssuedTag> {
        self.tags.iter().filter(|t| t.closed_ms.is_none()).collect()
    }

    /// Keep the file bounded: drop the oldest closed tags first, then the
    /// oldest deletions. Open tags and leftovers are what a person still
    /// needs to see, so leftovers go last (in practice, never).
    pub fn trim(&mut self) {
        let total = self.tags.len() + self.deletions.len() + self.leftovers.len();
        let mut over = total.saturating_sub(CAP);
        if over == 0 {
            return;
        }
        let mut closed: Vec<(usize, u64)> = self
            .tags
            .iter()
            .enumerate()
            .filter(|(_, t)| !self.leftovers.iter().any(|l| l.tag == t.tag))
            .filter_map(|(i, t)| t.closed_ms.map(|c| (i, c)))
            .collect();
        closed.sort_by_key(|(_, c)| *c);
        let drop_tags: Vec<usize> = closed.into_iter().take(over).map(|(i, _)| i).collect();
        over -= drop_tags.len().min(over);
        let mut i = 0;
        self.tags.retain(|_| {
            let keep = !drop_tags.contains(&i);
            i += 1;
            keep
        });
        if over > 0 {
            self.deletions.sort_by_key(|d| d.at_ms);
            let n = over.min(self.deletions.len());
            self.deletions.drain(..n);
            over -= n;
        }
        if over > 0 {
            self.leftovers.sort_by_key(|l| l.at_ms);
            let n = over.min(self.leftovers.len());
            self.leftovers.drain(..n);
        }
    }
}
