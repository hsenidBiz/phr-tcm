//! What keeps a secret out of the hand-over: the script is redacted before
//! any code is made from it, and every other text is swept.
//!
//! - A saved account's password of 6 characters or more is replaced
//!   wherever it stands; a shorter one only where it is typed or compared.
//! - A user name of 4 characters or more is replaced where it stands as a
//!   word of its own, so ordinary words are not mangled.
//! - A value typed into a secret field, or marked `sensitive`, is left out,
//!   and left out wherever else it is repeated.
//! - An address becomes its path, and the project's own host names go.

use crate::autorun::account_lookup::key_for_login;
use crate::autorun::accounts::Account;
use crate::autorun::capture_redact::{hide_jwts, secret_name};
use crate::autorun::CaseScript;
use crate::browser::actions::{path_only, with_run_marks};
use crate::browser::locator::Target;
use regex::{Captures, Regex};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashSet};
use std::sync::LazyLock;

/// What stands where a secret value was.
pub const LEFT_OUT: &str = "<left out: a secret>";

/// A shorter password or secret value is too likely to be part of an
/// ordinary word to be replaced wherever it stands.
const MIN_SWEPT: usize = 6;
const MIN_USER: usize = 4;

/// An address with a scheme and a host.
static ADDRESS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\b[a-z][a-z0-9+.\-]*://[^\s"'`<>)\]]*"#).unwrap());
/// A password written into a connection string.
static CONNECTION_PASSWORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\b(password|pwd)=[^;\s"'&<]+"#).unwrap());

struct SavedAccount {
    key: String,
    username: String,
    password: String,
    /// How the hand-over names it: never its user name.
    name: String,
    /// The label and the key, each only when it is safe to write.
    shown: String,
    /// The key is the user name, or was made from it.
    key_is_user: bool,
}

/// The secrets of this computer's accounts and project. `Debug` never says
/// any of them.
#[derive(Default)]
pub struct Secrets {
    accounts: Vec<SavedAccount>,
    /// Values left out of the script, so they are left out everywhere.
    left_out: BTreeSet<String>,
    hosts: Vec<String>,
}

impl std::fmt::Debug for Secrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secrets(hidden)")
    }
}

impl Secrets {
    /// `origins` are the project's own sites.
    pub fn new(accounts: &[Account], origins: &[String]) -> Secrets {
        let users: Vec<String> =
            accounts.iter().map(|a| a.username.trim().to_lowercase()).filter(|u| !u.is_empty()).collect();
        let passwords: Vec<&str> = accounts.iter().map(|a| a.password.as_str()).filter(|p| !p.is_empty()).collect();
        let nobody = HashSet::new();
        let is_user = |a: &Account, text: &str| {
            let t = text.trim().to_lowercase();
            users.contains(&t) || (!a.username.trim().is_empty() && t == key_for_login(&a.username, &nobody))
        };
        let safe = |a: &Account, text: &str| {
            let t = text.trim();
            let low = t.to_lowercase();
            !t.is_empty()
                && !is_user(a, t)
                && !users.iter().any(|u| u.chars().count() >= MIN_USER && !whole_words(&low, u).is_empty())
                && !passwords.iter().any(|p| t == *p || (p.chars().count() >= MIN_SWEPT && t.contains(p)))
        };
        let accounts = accounts
            .iter()
            .map(|a| {
                let label = safe(a, &a.label).then(|| a.label.trim().to_string());
                let key = safe(a, &a.key).then(|| a.key.trim().to_string());
                let name = label.clone().or_else(|| key.clone()).unwrap_or_else(|| "a saved account".to_string());
                let shown = match (&label, &key) {
                    (Some(l), Some(k)) if !l.eq_ignore_ascii_case(k) => format!("{l} (`{k}`)"),
                    _ => name.clone(),
                };
                SavedAccount {
                    key: a.key.clone(),
                    username: a.username.trim().to_string(),
                    password: a.password.clone(),
                    name,
                    shown,
                    key_is_user: is_user(a, &a.key),
                }
            })
            .collect();
        let mut hosts: Vec<String> = origins
            .iter()
            .filter_map(|o| o.split("://").nth(1))
            .map(|h| h.split(['/', '?', '#']).next().unwrap_or("").to_lowercase())
            .filter(|h| h.contains('.') || h.contains(':'))
            .collect();
        hosts.sort_by_key(|h| std::cmp::Reverse(h.len()));
        hosts.dedup();
        Secrets { accounts, left_out: BTreeSet::new(), hosts }
    }

    /// How the file names the account `key`: never by a user name.
    pub fn account_line(&self, key: &str) -> String {
        match self.accounts.iter().find(|a| a.key == key) {
            Some(a) => a.shown.clone(),
            None => self.text(key),
        }
    }

    /// A text of the case, the script or the project, ready for the file.
    pub fn text(&self, s: &str) -> String {
        self.swept(s, true)
    }

    /// The last pass over the finished file: everything but user names, which
    /// were swept from each text and would mangle the file's own words.
    pub fn finished(&self, s: &str) -> String {
        self.swept(s, false)
    }

    fn swept(&self, s: &str, users: bool) -> String {
        // (start, end, what stands there), over `s` as written.
        let mut found: Vec<(usize, usize, String)> = Vec::new();
        let mut add = |secret: &str, with: String| {
            for (i, _) in s.match_indices(secret) {
                found.push((i, i + secret.len(), with.clone()));
            }
        };
        for a in &self.accounts {
            if a.password.chars().count() >= MIN_SWEPT {
                add(&a.password, format!("<password of account {}>", a.name));
            }
        }
        for v in &self.left_out {
            add(v, LEFT_OUT.to_string());
        }
        if users {
            let low = s.to_ascii_lowercase();
            for a in &self.accounts {
                if a.username.chars().count() >= MIN_USER {
                    let user = a.username.to_ascii_lowercase();
                    for i in whole_words(&low, &user) {
                        found.push((i, i + user.len(), format!("<user name of account {}>", a.name)));
                    }
                }
            }
        }
        let out = replace(s, found);
        let out = ADDRESS.replace_all(&out, |c: &Captures| path_only(&c[0]));
        let mut out = CONNECTION_PASSWORD.replace_all(&out, format!("$1={LEFT_OUT}")).into_owned();
        for host in &self.hosts {
            let low = out.to_ascii_lowercase();
            let at: Vec<(usize, usize, String)> =
                low.match_indices(host.as_str()).map(|(i, _)| (i, i + host.len(), "the site".to_string())).collect();
            out = replace(&out, at);
        }
        hide_jwts(&out)
    }

    /// The script with nothing secret left in it: what code is made from.
    /// The values it leaves out are remembered, and swept from every other
    /// text afterwards.
    pub fn script(&mut self, script: &CaseScript) -> Result<CaseScript, String> {
        const UNREADABLE: &str = "The script could not be read for the hand-over. Open it in Auto Test and save it again.";
        let value = with_run_marks(|| serde_json::to_value(script)).map_err(|_| UNREADABLE.to_string())?;
        let value = self.redact(value);
        serde_json::from_value(value).map_err(|_| UNREADABLE.to_string())
    }

    /// `script`'s rules over any other value holding locators or actions.
    pub fn value<T: Serialize + DeserializeOwned + Clone>(&mut self, of: &T) -> T {
        match with_run_marks(|| serde_json::to_value(of)) {
            Ok(v) => serde_json::from_value(self.redact(v)).unwrap_or_else(|_| of.clone()),
            Err(_) => of.clone(),
        }
    }

    fn redact(&mut self, mut v: Value) -> Value {
        self.typed(&mut v);
        self.every_text(&mut v);
        v
    }

    /// First pass: each action's typed and compared values, by what the
    /// field is.
    fn typed(&mut self, v: &mut Value) {
        match v {
            Value::Array(items) => items.iter_mut().for_each(|i| self.typed(i)),
            Value::Object(map) => {
                if map.get("kind").is_some_and(Value::is_string) {
                    self.action(map);
                }
                map.values_mut().for_each(|i| self.typed(i));
            }
            _ => {}
        }
    }

    fn action(&mut self, map: &mut Map<String, Value>) {
        let kind = map.get("kind").and_then(Value::as_str).unwrap_or("").to_string();
        if kind == "sign_in" {
            if let Some(Value::String(key)) = map.get_mut("account") {
                if let Some(a) = self.accounts.iter().find(|a| a.key == *key && a.key_is_user) {
                    *key = a.name.clone();
                }
            }
            return;
        }
        let named = |field: &str| {
            map.get(field)
                .and_then(|t| serde_json::from_value::<Target>(t.clone()).ok())
                .is_some_and(|t| secret_name(&t.describe()))
        };
        let sensitive = map.get("sensitive").and_then(Value::as_bool).unwrap_or(false);
        let secret_query = map
            .get("sql")
            .and_then(Value::as_str)
            .is_some_and(|sql| sql.split(|c: char| !c.is_alphanumeric() && c != '_').any(secret_name));
        let secret_attribute = kind == "expect_attribute"
            && map.get("name").and_then(Value::as_str).is_some_and(secret_name)
            || map.get("attribute").and_then(Value::as_str).is_some_and(secret_name);
        let secret = sensitive || secret_query || secret_attribute || named("selector") || named("child") || named("table");

        // An address part (`check_url`, `expect_response`) is not a typed value.
        let fields: &[&str] = match kind.as_str() {
            "check_url" => &[],
            _ => &["value", "label", "equals", "contains", "matches", "prompt_text", "texts", "sql"],
        };
        for field in fields {
            // A query is only left out whole, and only when it is secret.
            if *field == "sql" && !(sensitive || secret_query) {
                continue;
            }
            // A dialog's own words are not what was typed into it.
            if kind == "expect_dialog" && *field == "contains" {
                continue;
            }
            match map.get_mut(*field) {
                Some(Value::String(s)) => self.typed_value(s, secret),
                Some(Value::Array(items)) => {
                    for i in items {
                        if let Value::String(s) = i {
                            self.typed_value(s, secret);
                        }
                    }
                }
                _ => {}
            }
        }
        for field in ["query", "json", "cells"] {
            let all = field == "cells" && secret;
            if let Some(held) = map.get_mut(field) {
                self.members(held, all);
            }
        }
        if let Some(json) = map.get_mut("expect").and_then(|e| e.get_mut("json")) {
            self.members(json, false);
        }
    }

    /// A body, a query or a row's cells: the members named like a secret.
    fn members(&mut self, v: &mut Value, all: bool) {
        match v {
            Value::Array(items) => items.iter_mut().for_each(|i| self.members(i, all)),
            Value::Object(map) => {
                for (name, held) in map.iter_mut() {
                    let secret = all || secret_name(name);
                    match held {
                        Value::String(s) => self.typed_value(s, secret),
                        Value::Number(_) if secret => *held = Value::String(LEFT_OUT.to_string()),
                        _ => self.members(held, secret),
                    }
                }
            }
            _ => {}
        }
    }

    fn typed_value(&mut self, value: &mut String, secret: bool) {
        // A `{{name}}` alone is a name for a value, never the value.
        let placeholder = value.starts_with("{{") && value.ends_with("}}") && value.matches("{{").count() == 1;
        if value.is_empty() || placeholder {
            return;
        }
        if let Some(a) = self.accounts.iter().find(|a| !a.password.is_empty() && a.password == *value) {
            *value = format!("<password of account {}>", a.name);
        } else if let Some(a) = self.accounts.iter().find(|a| a.username.eq_ignore_ascii_case(value.trim())) {
            *value = format!("<user name of account {}>", a.name);
        } else if secret {
            if value.chars().count() >= MIN_SWEPT {
                self.left_out.insert(value.clone());
            }
            *value = LEFT_OUT.to_string();
        }
    }

    /// Second pass: every other text - selectors, upload names, notes.
    fn every_text(&self, v: &mut Value) {
        match v {
            Value::String(s) => *s = self.text(s),
            Value::Array(items) => items.iter_mut().for_each(|i| self.every_text(i)),
            Value::Object(map) => {
                for (key, held) in map.iter_mut() {
                    // Words the script format itself is made of.
                    if !matches!(key.as_str(), "kind" | "role" | "to" | "how" | "position" | "page_errors" | "provenance" | "op") {
                        self.every_text(held);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Where `word` stands in `text` with no letter, digit or `_` beside it.
fn whole_words(text: &str, word: &str) -> Vec<usize> {
    let joined = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    text.match_indices(word)
        .filter(|(i, _)| !joined(text[..*i].chars().next_back()) && !joined(text[i + word.len()..].chars().next()))
        .map(|(i, _)| i)
        .collect()
}

/// `s` with each found span replaced. Spans that overlap are replaced as
/// one, by what the longest of them says, so no part of either is left.
fn replace(s: &str, mut found: Vec<(usize, usize, String)>) -> String {
    if found.is_empty() {
        return s.to_string();
    }
    found.sort_by_key(|(start, end, _)| (*start, std::cmp::Reverse(*end)));
    let mut out = String::new();
    let mut at = 0;
    let mut i = 0;
    while i < found.len() {
        let (start, mut end, ref first) = found[i];
        let (mut longest, mut with) = (end - start, first.clone());
        i += 1;
        while i < found.len() && found[i].0 < end {
            let (s2, e2, ref w) = found[i];
            if e2 - s2 > longest {
                (longest, with) = (e2 - s2, w.clone());
            }
            end = end.max(e2);
            i += 1;
        }
        out.push_str(&s[at..start]);
        out.push_str(&with);
        at = end;
    }
    out.push_str(&s[at..]);
    out
}
