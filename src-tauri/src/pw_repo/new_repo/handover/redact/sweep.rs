//! Taking the secrets out of a text. Addresses and connection strings go
//! first, then passwords and left-out values, then host names, then user
//! names, so that a user name never leaves half a host behind.

use super::secrets::{ordinary, stands_alone, Secrets, MIN_SWEPT};
use super::LEFT_OUT;
use crate::autorun::capture_redact::{hide_assignments, hide_bearer, hide_jwts};
use crate::browser::actions::path_only;
use regex::{Captures, Regex};
use std::sync::LazyLock;

/// An address with a scheme and a host.
static ADDRESS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\b[a-z][a-z0-9+.\-]*://[^\s"'`<>)\]]*"#).unwrap());
/// The keys that make a `;`-joined run a connection string.
const KEY: &str = r"\b(?:data source|initial catalog|user id|server|database|uid|password|pwd)\s*=";
const VALUE: &str = r#"(?:"[^"\r\n]*"|'[^'\r\n]*'|[^;"'\r\n]*)"#;
static KEYS: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("(?i){KEY}")).unwrap());
static JOINED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(?i){KEY}\s*{VALUE}(?:\s*;\s*[a-z][a-z ]*?\s*=\s*{VALUE})+;?")).unwrap()
});
static PASSWORD_PAIR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b((?:password|pwd)\s*=\s*)(?:"[^"\r\n]*"|'[^'\r\n]*'|[^;\s"'&<]+)"#).unwrap()
});
/// What says the next word is a user name.
static CUE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\b(?:as|user name|username|user|login)\s*[:=]?\s*["'`]?\s*$"#).unwrap());

/// Where `word` stands in `text` with no letter, digit or `_` beside it.
pub(super) fn whole_words(text: &str, word: &str) -> Vec<usize> {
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

impl Secrets {
    /// Prose: a case's own words, a note, a description.
    pub fn text(&self, s: &str) -> String {
        let out = self.no_hosts(&self.no_secrets(&self.no_addresses(s)));
        self.no_users(&hide_bearer(&hide_assignments(&out, 0)))
    }

    /// A selector, a menu link or a compared text: a user name goes only when
    /// it is the whole of it, so that names on screen stay as they are.
    pub(crate) fn exact(&self, s: &str) -> String {
        if let Some(l) = self.login_of(s).filter(|l| !ordinary(&l.user)) {
            return l.with.clone();
        }
        let out = self.no_hosts(&self.no_secrets(&self.no_addresses(s)));
        hide_bearer(&hide_assignments(&out, 0))
    }

    /// CSS and written code, whose `name=value` pairs are part of them.
    pub(crate) fn code(&self, s: &str) -> String {
        hide_jwts(&self.no_hosts(&self.no_secrets(&self.no_addresses(s))))
    }

    /// An address field that stays outside: everything but its host.
    pub(super) fn outside(&self, s: &str) -> String {
        hide_jwts(&self.no_users(&self.no_secrets(s)))
    }

    fn no_addresses(&self, s: &str) -> String {
        // A password that looks like an address is taken before it is cut.
        let s = self.spans(s, |p| p.contains("://"));
        ADDRESS.replace_all(&s, |c: &Captures| path_only(&c[0])).into_owned()
    }

    fn spans(&self, s: &str, which: impl Fn(&str) -> bool) -> String {
        let mut found = Vec::new();
        let mut add = |secret: &str, with: String| {
            for (i, _) in s.match_indices(secret) {
                found.push((i, i + secret.len(), with.clone()));
            }
        };
        for a in &self.accounts {
            if a.password.chars().count() >= MIN_SWEPT && which(&a.password) {
                let name = self.password_name(&a.password, None).unwrap_or(&a.name);
                add(&a.password, format!("<password of account {name}>"));
            }
        }
        for v in &self.left_out {
            if which(v) {
                add(v, LEFT_OUT.to_string());
            }
        }
        replace(s, found)
    }

    /// Connection strings, passwords and left-out values.
    fn no_secrets(&self, s: &str) -> String {
        let out = JOINED.replace_all(s, |c: &Captures| {
            if KEYS.find_iter(&c[0]).count() > 1 {
                LEFT_OUT.to_string()
            } else {
                c[0].to_string()
            }
        });
        let out = self.spans(&out, |_| true);
        PASSWORD_PAIR.replace_all(&out, format!("${{1}}{LEFT_OUT}")).into_owned()
    }

    fn no_hosts(&self, s: &str) -> String {
        // A login that is an e-mail address holds a host: taken whole first.
        let found = self.user_spans(s, |u| u.contains('@'));
        let mut out = replace(s, found);
        for host in &self.hosts {
            let low = out.to_ascii_lowercase();
            let at: Vec<usize> = if host.contains(['.', ':']) {
                low.match_indices(host.as_str()).map(|(i, _)| i).collect()
            } else {
                whole_words(&low, host)
            };
            out = replace(&out, at.into_iter().map(|i| (i, i + host.len(), "the site".to_string())).collect());
        }
        out
    }

    fn user_spans(&self, s: &str, which: impl Fn(&str) -> bool) -> Vec<(usize, usize, String)> {
        let low = s.to_ascii_lowercase();
        let mut found = Vec::new();
        for l in self.logins.iter().filter(|l| which(&l.user)) {
            let user = l.user.to_ascii_lowercase();
            for i in whole_words(&low, &user) {
                if stands_alone(&user) || CUE.is_match(&s[..i]) {
                    found.push((i, i + user.len(), l.with.clone()));
                }
            }
        }
        found
    }

    fn no_users(&self, s: &str) -> String {
        replace(s, self.user_spans(s, |_| true))
    }
}
