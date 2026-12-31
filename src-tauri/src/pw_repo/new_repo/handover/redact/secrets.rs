//! What is secret on this computer: every environment's accounts, the
//! databases' logins and servers, and the project's host names.

use crate::autorun::account_lookup::key_for_login;
use crate::autorun::accounts::Account;
use crate::db::credentials::DbDatabase;
use std::collections::{BTreeSet, HashSet};

/// A shorter password or secret value is too likely to be part of an
/// ordinary word to be replaced wherever it stands.
pub(super) const MIN_SWEPT: usize = 6;
/// A shorter user name, or an ordinary word, is replaced in prose only right
/// after "as", "user" or "login".
const MIN_FREE_USER: usize = 4;
const ORDINARY: [&str; 10] =
    ["admin", "administrator", "user", "manager", "employee", "supervisor", "demo", "test", "guest", "hr"];
const DATABASE_LOGIN: &str = "<left out: a database login>";

pub(super) fn ordinary(user: &str) -> bool {
    ORDINARY.contains(&user.to_ascii_lowercase().as_str())
}

/// Whether `user` may be replaced wherever it stands as a word of its own.
pub(super) fn stands_alone(user: &str) -> bool {
    user.chars().count() >= MIN_FREE_USER && !ordinary(user) && !user.chars().all(|c| c.is_ascii_digit())
}

pub(super) struct SavedAccount {
    pub key: String,
    pub password: String,
    /// How the hand-over names it: never its user name.
    pub name: String,
    /// The label and the key, each only when it is safe to write.
    shown: String,
    /// The key is a user name, or was made from one.
    pub key_is_user: bool,
}

/// A login, and what is written in its place.
pub(super) struct Login {
    pub user: String,
    pub with: String,
    /// Which account's it is; none for a database login.
    pub account: Option<usize>,
}

/// `Debug` never says any of them.
#[derive(Default)]
pub struct Secrets {
    /// The active environment's first: a shared password is named by it.
    pub(super) accounts: Vec<SavedAccount>,
    pub(super) logins: Vec<Login>,
    /// The sites a script may open by address, as the translator knows them.
    pub(super) sites: Vec<String>,
    /// Host names, longest first, each with its port-less form.
    pub(super) hosts: Vec<String>,
    /// Values typed into a secret field or marked sensitive, so they are
    /// left out everywhere.
    pub(super) left_out: BTreeSet<String>,
    /// The key the case's script runs as.
    runs_as: Option<String>,
}

impl std::fmt::Debug for Secrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secrets(hidden)")
    }
}

impl Secrets {
    /// `accounts` are every environment's, the active one's first; `sites`
    /// the project's own.
    pub fn new(accounts: &[Account], sites: &[String]) -> Secrets {
        let users: Vec<&str> = accounts.iter().map(|a| a.username.trim()).filter(|u| !u.is_empty()).collect();
        let nobody = HashSet::new();
        let user_like: HashSet<String> = users
            .iter()
            .flat_map(|u| [u.to_lowercase(), key_for_login(u, &nobody)])
            .collect();
        let safe = |text: &str| {
            let t = text.trim();
            !t.is_empty()
                && !user_like.contains(&t.to_lowercase())
                && !users
                    .iter()
                    .filter(|u| stands_alone(u))
                    .any(|u| !super::sweep::whole_words(&t.to_ascii_lowercase(), &u.to_ascii_lowercase()).is_empty())
                && !accounts
                    .iter()
                    .map(|a| a.password.as_str())
                    .filter(|p| !p.is_empty())
                    .any(|p| t == p || (p.chars().count() >= MIN_SWEPT && t.contains(p)))
        };
        let mut out = Secrets { sites: sites.to_vec(), ..Secrets::default() };
        for a in accounts {
            let label = safe(&a.label).then(|| a.label.trim().to_string());
            let key = safe(&a.key).then(|| a.key.trim().to_string());
            let name = label.clone().or_else(|| key.clone()).unwrap_or_else(|| "a saved account".to_string());
            let shown = match (&label, &key) {
                (Some(l), Some(k)) if !l.eq_ignore_ascii_case(k) => format!("{l} (`{k}`)"),
                _ => name.clone(),
            };
            if !a.username.trim().is_empty() {
                out.logins.push(Login {
                    user: a.username.trim().to_string(),
                    with: format!("<user name of account {name}>"),
                    account: Some(out.accounts.len()),
                });
            }
            out.accounts.push(SavedAccount {
                key: a.key.clone(),
                password: a.password.clone(),
                name,
                shown,
                key_is_user: user_like.contains(&a.key.trim().to_lowercase()),
            });
        }
        out.add_hosts(sites);
        out
    }

    /// More host names the file must not hold: other environments' sites.
    pub fn also_hosts(&mut self, sites: &[String]) {
        self.add_hosts(sites);
    }

    /// The saved databases' servers and logins, from their public view.
    pub fn also_databases(&mut self, databases: &[DbDatabase]) {
        for d in databases {
            let server = d.server.trim();
            let host = server.split([',', '\\']).next().unwrap_or("").trim_start_matches("tcp:");
            self.add_hosts(&[format!("db://{server}"), format!("db://{host}")]);
            if !d.user.trim().is_empty() {
                let with = DATABASE_LOGIN.to_string();
                self.logins.push(Login { user: d.user.trim().to_string(), with, account: None });
            }
        }
    }

    /// The script's own account: a password two accounts share is named by it
    /// when nobody else was signing in.
    pub fn running_as(&mut self, key: &str) {
        self.runs_as = Some(key.to_string());
    }

    fn add_hosts(&mut self, sites: &[String]) {
        for site in sites {
            let Some(host) = site.split("://").nth(1) else { continue };
            let host = host.split(['/', '?', '#']).next().unwrap_or("").to_ascii_lowercase();
            let bare = host.split(':').next().unwrap_or("").to_string();
            for h in [host, bare] {
                if h.len() > 2 && !self.hosts.contains(&h) {
                    self.hosts.push(h);
                }
            }
        }
        self.hosts.sort_by_key(|h| std::cmp::Reverse(h.len()));
    }

    /// The name of the account whose password `password` is: the one signing
    /// in just before (`last`), else the script's own, else the first.
    pub(super) fn password_name(&self, password: &str, last: Option<usize>) -> Option<&str> {
        let holds = |a: &&SavedAccount| !a.password.is_empty() && a.password == password;
        last.and_then(|i| self.accounts.get(i))
            .filter(holds)
            .or_else(|| self.accounts.iter().filter(holds).find(|a| Some(&a.key) == self.runs_as.as_ref()))
            .or_else(|| self.accounts.iter().find(holds))
            .map(|a| a.name.as_str())
    }

    pub(super) fn login_of(&self, value: &str) -> Option<&Login> {
        self.logins.iter().find(|l| l.user.eq_ignore_ascii_case(value.trim()))
    }

    /// Whether `text` is a login, or the key made from one.
    pub(super) fn user_like(&self, text: &str) -> bool {
        let t = text.trim().to_lowercase();
        let nobody = HashSet::new();
        self.logins.iter().any(|l| t == l.user.to_lowercase() || t == key_for_login(&l.user, &nobody))
    }

    /// How the file names the account `key`: never by a user name.
    pub fn account_line(&self, key: &str) -> String {
        match self.accounts.iter().find(|a| a.key == key) {
            Some(a) => a.shown.clone(),
            None if self.user_like(key) => "a saved account".to_string(),
            None => self.text(key),
        }
    }
}
