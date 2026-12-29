//! What a run remembers, in memory only, about areas it is still learning
//! (`area_learning`): a search not worth making again, and a side one
//! account proved, which only counts for the others when a second account
//! proves the same.

use super::area_learning::TeachAt;
use super::nav::{self, Home, ModulePath, Route};
use crate::cache::keys;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::time::Duration;

/// Marks, among the proofs, a side an account only arrived on.
const ARRIVED: &str = "arrived:";

/// One area of one environment, as its way in and the recipe's menu are now.
pub(super) struct Place {
    environment: String,
    org: String,
    project: String,
    area: String,
    way: u64,
}

impl Place {
    pub(super) fn of(at: &TeachAt, home: &Home, path: &ModulePath) -> Place {
        let said = serde_json::to_string(&(&path.clicks, &path.start, &path.variants, &home.modes, &home.menu_preferences));
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        said.unwrap_or_default().hash(&mut hash);
        Place {
            environment: at.root.to_string_lossy().into_owned(),
            org: at.org.clone(),
            project: at.project.clone(),
            area: nav::module_key(path.name()),
            way: hash.finish(),
        }
    }

    fn search_key(&self, account: &str) -> String {
        keys::area_search(&self.environment, &self.org, &self.project, &self.area, account, self.way)
    }

    fn side_key(&self, account: &str) -> String {
        keys::area_side(&self.environment, &self.org, &self.project, &self.area, account, self.way)
    }

    fn proofs_key(&self) -> String {
        keys::area_side_proofs(&self.environment, &self.org, &self.project, &self.area, self.way)
    }

    /// A search that is not worth making again: `full` when it tried
    /// everything, which is remembered longer than one that ended early.
    pub(super) fn searched(&self, account: &str, full: bool) {
        crate::cache::session_put(&self.search_key(account), full);
    }

    /// How long the search stays remembered; `None` when it is not.
    pub(super) fn search_remembered(&self, account: &str) -> Option<Duration> {
        let key = self.search_key(account);
        if crate::cache::session_fresh::<bool>(&key, keys::AREA_SEARCH_TTL)? {
            return Some(keys::AREA_SEARCH_TTL);
        }
        crate::cache::session_fresh::<bool>(&key, keys::AREA_SEARCH_SHORT_TTL).map(|_| keys::AREA_SEARCH_SHORT_TTL)
    }

    /// The side this account found the area on. `None` for no account.
    pub(super) fn side_of(&self, account: &str) -> Option<String> {
        if account.is_empty() {
            return None;
        }
        crate::cache::session_fresh(&self.side_key(account), keys::AREA_SIDE_TTL)
    }

    /// Keeps the side this account proved. `true` when another account has
    /// proved the same and none has proved a different one, which is what it
    /// takes to save it with the area. Nothing for no account.
    pub(super) fn proved_side(&self, account: &str, side: &str) -> bool {
        if account.is_empty() {
            return false;
        }
        crate::cache::session_put(&self.side_key(account), side.to_string());
        // Two runs may prove at once; no await is held across.
        let _one_writer = nav::nav_lock();
        let mut proofs = self.proofs();
        proofs.insert(account.to_string(), side.to_string());
        let provers = proofs.keys().filter(|k| !k.starts_with(ARRIVED)).count();
        let agreed = provers > 1 && proofs.values().all(|s| s == side);
        crate::cache::session_put(&self.proofs_key(), proofs);
        agreed
    }

    /// A side this account's next trip goes to, proving nothing to others.
    pub(super) fn keep_side(&self, account: &str, side: &str) {
        if !account.is_empty() {
            crate::cache::session_put(&self.side_key(account), side.to_string());
        }
    }

    /// Any account's arrival, proving or not: one on another side keeps a
    /// side from being saved on the proofs.
    pub(super) fn arrived_on(&self, account: &str, side: &str) {
        let _one_writer = nav::nav_lock();
        let mut proofs = self.proofs();
        proofs.insert(format!("{ARRIVED}{account}"), side.to_string());
        crate::cache::session_put(&self.proofs_key(), proofs);
    }

    /// This account's pages offer no side: the trip does not wait for one.
    pub(super) fn note_no_side(&self, account: &str) {
        crate::cache::session_put(&self.no_side_key(account), true);
    }

    pub(super) fn shows_no_side(&self, account: &str) -> bool {
        crate::cache::session_fresh::<bool>(&self.no_side_key(account), keys::AREA_SIDE_TTL).is_some()
    }

    fn no_side_key(&self, account: &str) -> String {
        keys::area_no_side(&self.environment, &self.org, &self.project, account)
    }

    /// A remembered side that failed: the account's memory and its proof go.
    pub(super) fn forget_side(&self, account: &str) {
        crate::cache::forget(&self.side_key(account));
        let _one_writer = nav::nav_lock();
        let mut proofs = self.proofs();
        if proofs.remove(account).is_some() {
            crate::cache::session_put(&self.proofs_key(), proofs);
        }
    }

    fn proofs(&self) -> BTreeMap<String, String> {
        crate::cache::session_fresh(&self.proofs_key(), keys::AREA_SIDE_TTL).unwrap_or_default()
    }
}

/// How long a search for this area as `account` stays remembered as not worth
/// making again: `None` when it is not remembered.
pub fn remembered_for(route: &Route, account: &str) -> Option<Duration> {
    let at = route.teach.as_ref()?;
    Place::of(at, &route.home, &route.path).search_remembered(account)
}
