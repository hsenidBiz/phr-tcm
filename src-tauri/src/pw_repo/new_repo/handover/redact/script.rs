//! A script with nothing secret left in it: what each of an action's texts is
//! (a typed value, an address, a compared text, a selector, a note), and so
//! how it is redacted.

use super::secrets::Secrets;
use super::LEFT_OUT;
use crate::autorun::capture_redact::{hide_assignments, redact_path_query, secret_name, segments};
use crate::autorun::recipe::origin_of;
use crate::autorun::CaseScript;
use crate::browser::actions::with_run_marks;
use crate::browser::locator::Target;
use crate::pw_export::translate::{OTHER_SITE, SITE_ONLY};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{Map, Value};

/// Keys that hold a person's own words.
const PROSE: [&str; 10] = [
    "why", "note", "unchecked", "reason", "last_repair", "title", "changes", "needs_unchanged", "needs_state", "item",
];

/// Whether a name on screen says its field holds a secret. Narrower than
/// `secret_name`, which reads "session" and "secretary" as secrets too.
pub(super) fn screen_secret(name: &str) -> bool {
    let plain: String = name.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect();
    if ["password", "passcode", "passphrase", "passwd", "apikey", "pincode"].iter().any(|w| plain.contains(w)) {
        return true;
    }
    segments(name).iter().any(|w| matches!(w.as_str(), "token" | "secret" | "otp" | "pwd"))
}

/// The address fields of an action of this kind.
fn address_fields(kind: &str) -> &'static [&'static str] {
    match kind {
        "navigate" | "open_tab" => &["url"],
        "check_url" => &["contains", "equals"],
        "expect_response" | "expect_tab" => &["url_contains"],
        "api_request" => &["path"],
        _ => &[],
    }
}

/// The fields of an action that hold a text typed or compared, not a selector.
const COMPARED: [&str; 7] = ["value", "label", "equals", "contains", "matches", "prompt_text", "texts"];

/// What a text is, and so how it is swept.
#[derive(Clone, Copy, PartialEq)]
enum Held {
    Selector,
    Compared,
    Prose,
    Query,
}

/// A word the script format itself is made of.
fn format_word(key: &str, value: &str) -> bool {
    let of = |words: &[&str]| words.contains(&value);
    match key {
        "kind" | "stand_in" => value.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
        "role" => value.chars().all(|c| c.is_ascii_lowercase()),
        "to" => of(&["top", "bottom"]),
        "match" => of(&["exact", "contains"]),
        "position" => of(&["before", "after", "onto"]),
        "page_errors" => of(&["fail", "flag"]),
        "provenance" => of(&["from_case", "assumed", "invented"]),
        "op" => of(&["added", "removed", "changed"]),
        "answer" => of(&["accept", "dismiss"]),
        "order" => of(&["ascending", "descending"]),
        _ => false,
    }
}

impl Secrets {
    /// The script with nothing secret left in it: what code is made from.
    /// The values it leaves out are remembered, and swept from every other
    /// text afterwards.
    pub fn script(&mut self, script: &CaseScript) -> Result<CaseScript, String> {
        const UNREADABLE: &str = "The script could not be read for the hand-over. Open it in Auto Test and save it again.";
        let value = with_run_marks(|| serde_json::to_value(script)).map_err(|_| UNREADABLE.to_string())?;
        let mut value = value;
        self.named_values(&mut value);
        let value = self.redact(value);
        serde_json::from_value(value).map_err(|_| UNREADABLE.to_string())
    }

    /// A setting the case needs, or a precondition's value, under a secret's
    /// name: left out, and swept from everything else.
    fn named_values(&mut self, script: &mut Value) {
        if let Some(state) = script.get_mut("needs_state") {
            self.under_secret_names(state);
        }
        for p in script.get_mut("preconditions").and_then(Value::as_array_mut).into_iter().flatten() {
            if let Some(value) = p.get_mut("value") {
                self.under_secret_names(value);
            }
        }
    }

    fn under_secret_names(&mut self, v: &mut Value) {
        match v {
            Value::Array(items) => items.iter_mut().for_each(|i| self.under_secret_names(i)),
            Value::Object(map) => {
                for (name, held) in map.iter_mut() {
                    if screen_secret(name) {
                        self.leave_out(held);
                    } else {
                        self.under_secret_names(held);
                    }
                }
            }
            _ => {}
        }
    }

    /// Every value under `v`, remembered and left out.
    fn leave_out(&mut self, v: &mut Value) {
        match v {
            Value::String(s) => self.typed_value(s, true, true, false, &mut None),
            Value::Number(n) => {
                let text = n.to_string();
                if text.chars().count() >= super::secrets::MIN_SWEPT {
                    self.left_out.insert(text);
                }
                *v = Value::String(LEFT_OUT.to_string());
            }
            Value::Array(items) => items.iter_mut().for_each(|i| self.leave_out(i)),
            Value::Object(map) => map.values_mut().for_each(|i| self.leave_out(i)),
            _ => {}
        }
    }

    /// `script`'s rules over any other value holding locators or actions.
    pub fn value<T: Serialize + DeserializeOwned + Clone>(&mut self, of: &T) -> Result<T, String> {
        const UNREADABLE: &str = "The sign-in or the menu path could not be read for the hand-over.";
        let value = with_run_marks(|| serde_json::to_value(of)).map_err(|_| UNREADABLE.to_string())?;
        serde_json::from_value(self.redact(value)).map_err(|_| UNREADABLE.to_string())
    }

    fn redact(&mut self, mut v: Value) -> Value {
        let mut last_user = None;
        self.typed(&mut v, &mut last_user);
        self.every_text(&mut v, "", Held::Selector);
        v
    }

    /// First pass: each action's typed and compared values, in the order a
    /// run meets them, by what the field is.
    fn typed(&mut self, v: &mut Value, last_user: &mut Option<usize>) {
        match v {
            Value::Array(items) => items.iter_mut().for_each(|i| self.typed(i, last_user)),
            Value::Object(map) => {
                if map.get("kind").is_some_and(Value::is_string) {
                    self.action(map, last_user);
                }
                map.values_mut().for_each(|i| self.typed(i, last_user));
            }
            _ => {}
        }
    }

    fn action(&mut self, map: &mut Map<String, Value>, last_user: &mut Option<usize>) {
        let kind = map.get("kind").and_then(Value::as_str).unwrap_or("").to_string();
        if kind == "sign_in" {
            if let Some(Value::String(key)) = map.get_mut("account") {
                *last_user = self.accounts.iter().position(|a| a.key == *key);
                let as_user = self.accounts.iter().find(|a| a.key == *key).map(|a| (a.key_is_user, a.name.clone()));
                match as_user {
                    Some((true, name)) => *key = name,
                    None if self.user_like(key) => *key = "a saved account".to_string(),
                    _ => {}
                }
            }
            return;
        }
        for field in address_fields(&kind) {
            if let Some(Value::String(s)) = map.get_mut(*field) {
                *s = self.address(&kind, field, s);
            }
        }
        let named = |field: &str| {
            map.get(field)
                .and_then(|t| serde_json::from_value::<Target>(t.clone()).ok())
                .is_some_and(|t| screen_secret(&t.describe()))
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

        // Only what was typed into a secret field, or marked, is taken out
        // of everything else: a compared text is a word the page shows.
        let remember = sensitive || (matches!(kind.as_str(), "fill" | "select_option") && secret);
        // Filling in a user name is signing in with it, however ordinary it
        // is; an option chosen from a list is not.
        let typed = kind == "fill";
        let fields: &[&str] = match kind.as_str() {
            "check_url" => &[],
            // A dialog's own words are not what was typed into it.
            "expect_dialog" => &["prompt_text"],
            _ => &["value", "label", "equals", "contains", "matches", "prompt_text", "texts", "sql"],
        };
        for field in fields {
            // A query is only left out whole, and only when it is secret.
            if *field == "sql" && !(sensitive || secret_query) {
                continue;
            }
            match map.get_mut(*field) {
                Some(Value::String(s)) => self.typed_value(s, secret, remember, typed, last_user),
                Some(Value::Array(items)) => {
                    for i in items {
                        if let Value::String(s) = i {
                            self.typed_value(s, secret, remember, typed, last_user);
                        }
                    }
                }
                _ => {}
            }
        }
        // A row's cells are named by the table's headings, a body or a query
        // by the application's own member names.
        if let Some(cells) = map.get_mut("cells") {
            self.members(cells, secret, &screen_secret);
        }
        if let Some(query) = map.get_mut("query") {
            self.members(query, false, &secret_name);
        }
        if let Some(json) = map.get_mut("json") {
            self.members(json, false, &secret_name);
        }
        if let Some(json) = map.get_mut("expect").and_then(|e| e.get_mut("json")) {
            self.members(json, false, &secret_name);
        }
    }

    /// A body, a query or a row's cells: the members named like a secret.
    fn members(&mut self, v: &mut Value, all: bool, named: &dyn Fn(&str) -> bool) {
        match v {
            Value::Array(items) => items.iter_mut().for_each(|i| self.members(i, all, named)),
            Value::Object(map) => {
                for (name, held) in map.iter_mut() {
                    let secret = all || named(name);
                    match held {
                        Value::String(s) => self.typed_value(s, secret, false, false, &mut None),
                        Value::Number(_) if secret => *held = Value::String(LEFT_OUT.to_string()),
                        _ => self.members(held, secret, named),
                    }
                }
            }
            _ => {}
        }
    }

    fn typed_value(
        &mut self,
        value: &mut String,
        secret: bool,
        remember: bool,
        typed: bool,
        last_user: &mut Option<usize>,
    ) {
        // A `{{name}}` alone is a name for a value, never the value.
        let placeholder = value.starts_with("{{") && value.ends_with("}}") && value.matches("{{").count() == 1;
        if value.is_empty() || placeholder {
            return;
        }
        if let Some(name) = self.password_name(value, *last_user) {
            *value = format!("<password of account {name}>");
            return;
        }
        // Typing a user name is signing in with it, however ordinary it is.
        if typed {
            if let Some((with, account)) = self.login_of(value).map(|l| (l.with.clone(), l.account)) {
                *last_user = account;
                *value = with;
                return;
            }
        }
        if secret {
            if remember && value.chars().count() >= super::secrets::MIN_SWEPT {
                self.left_out.insert(value.clone());
            }
            *value = LEFT_OUT.to_string();
        }
    }

    /// An address. One on the start address's own origin becomes its path,
    /// query and fragment; one on another of the project's sites keeps a
    /// stand-in host, and any other keeps its host, so the translator says
    /// both in words, which name no host. A part of an address never names
    /// one, and one that names only the site is said in words too.
    fn address(&self, kind: &str, field: &str, url: &str) -> String {
        let (url, held) = self.hold(url.trim());
        let part = !(matches!(kind, "navigate" | "open_tab" | "api_request") || field == "equals");
        let scheme = url.find("://").map(|i| i + 3).or_else(|| url.starts_with("//").then_some(2));
        let (head, rest) = match scheme {
            Some(from) => {
                let end = url[from..].find(['/', '?', '#']).map_or(url.len(), |j| from + j);
                let host = url[from..end].rsplit('@').next().unwrap_or("");
                let origin = origin_of(&url);
                let same = |s: &String| origin.is_some() && origin_of(s) == origin;
                let low = host.to_ascii_lowercase();
                let head = if part || self.sites.first().is_some_and(same) {
                    String::new()
                } else if self.sites.iter().any(same) || self.hosts.contains(&low) {
                    format!("{}{OTHER_SITE}", &url[..from])
                } else {
                    format!("{}{host}", &url[..from])
                };
                (head, url[end..].to_string())
            }
            None if part => (String::new(), self.without_host(&url)),
            None => (String::new(), url.clone()),
        };
        let mut rest = redact_path_query(&rest);
        if part {
            rest = hide_assignments(&rest, 0);
            // Nothing left, or only the `/` every address holds.
            if !url.is_empty() && (rest.is_empty() || (rest == "/" && url != "/")) {
                return SITE_ONLY.to_string();
            }
        }
        // An address with nothing after its host is the home page.
        if rest.is_empty() && scheme.is_some() {
            rest = "/".to_string();
        }
        let out = if head.is_empty() { self.code(&rest) } else { format!("{head}{}", self.outside(&rest)) };
        super::sweep::release(&out, &held)
    }

    /// A part of an address that starts with a host and no scheme, without it.
    fn without_host(&self, part: &str) -> String {
        let low = part.to_ascii_lowercase();
        for host in &self.hosts {
            if low.starts_with(host.as_str()) {
                let rest = &part[host.len()..];
                if rest.is_empty() || rest.starts_with(['/', '?', '#', ':']) {
                    let at = rest.find(['/', '?', '#']).map_or(rest.len(), |j| j);
                    return rest[at..].to_string();
                }
            }
        }
        // `name.tld/...`: a host this project does not know.
        match part.split_once('/') {
            Some((first, _))
                if first.contains(['.', ':'])
                    && !first.starts_with('.')
                    && !first.contains(['?', '=', '#'])
                    && ![".aspx", ".ashx", ".html", ".htm", ".php", ".js", ".json"]
                        .iter()
                        .any(|e| first.to_ascii_lowercase().ends_with(e)) =>
            {
                part[first.len()..].to_string()
            }
            _ => part.to_string(),
        }
    }

    /// Second pass: every other text - selectors, compared texts, queries,
    /// upload names, notes. A body, a query or cells are compared texts, where
    /// no word is the format's own.
    fn every_text(&self, v: &mut Value, key: &str, what: Held) {
        match v {
            Value::String(s) => {
                *s = match what {
                    Held::Selector if key == "css" => self.code(s),
                    Held::Selector => self.selector(s),
                    Held::Compared => self.compared(s),
                    Held::Prose => self.text(s),
                    Held::Query => self.query(s),
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|i| self.every_text(i, key, what)),
            Value::Object(map) => {
                let kind = map.get("kind").and_then(Value::as_str);
                let action = kind.is_some();
                let done = kind.map_or(&[][..], address_fields);
                for (name, held) in map.iter_mut() {
                    let data = what == Held::Compared;
                    let ours = !data && held.as_str().is_some_and(|s| format_word(name, s));
                    if ours || (!data && done.contains(&name.as_str())) {
                        continue;
                    }
                    let under = match name.as_str() {
                        // Inside a person's own words, every key is theirs.
                        _ if what != Held::Selector => what,
                        n if PROSE.contains(&n) => Held::Prose,
                        "sql" => Held::Query,
                        "json" | "query" | "cells" => Held::Compared,
                        n if action && (COMPARED.contains(&n) || n == "text") => Held::Compared,
                        _ => Held::Selector,
                    };
                    self.every_text(held, name, under);
                }
            }
            _ => {}
        }
    }
}
