//! Taking the secrets out of a text. Saved passwords and left-out values go
//! first, then addresses and host names, then connection details, then user
//! names, so that a user name never leaves half a host behind.

use super::secrets::{ordinary, stands_alone, Secrets, MIN_SWEPT};
use super::script::screen_secret;
use super::LEFT_OUT;
use crate::autorun::capture_redact::{hide_bearer, hide_jwts};
use crate::browser::actions::path_only;
use regex::{Captures, Regex};
use std::sync::LazyLock;

/// An address with a scheme and a host.
static ADDRESS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\b[a-z][a-z0-9+.\-]*://[^\s"'`<>)\]]*"#).unwrap());
/// The keys that make a `;`-joined run a connection string.
const KEY: &str =
    r"\b(?:data source|initial catalog|user id|trusted_connection|integrated security|server|database|host|user|uid|password|pwd)\s*=";
/// A value with a `;` after it may hold spaces; an unquoted last one ends at
/// whitespace.
const QUOTED: &str = r#""[^"\r\n]*"|'[^'\r\n]*'"#;
static KEYS: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("(?i){KEY}")).unwrap());
static JOINED: LazyLock<Regex> = LazyLock::new(|| {
    let ended = format!(r#"(?:{QUOTED}|[^;"'\r\n]*)\s*;"#);
    let next = r"\s*[a-z][a-z_ ]*?\s*=\s*";
    let last = format!(r#"(?:{QUOTED}|[^;\s"']*)"#);
    Regex::new(&format!(r"(?i){KEY}\s*{ended}(?:{next}{ended})*(?:{next}{last})?")).unwrap()
});
static PASSWORD_PAIR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b((?:password|pwd)[ \t]*=[ \t]*)(?:"[^"\r\n]*"|'[^'\r\n]*'|[^;\s"'&<\x{E100}-\x{F8FF}]+)"#).unwrap()
});
/// `name: value` or `name=value` in a sentence.
static NAMED_VALUE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)\b((?:(?:pin|api)[ _\-]?)?[a-z0-9_.\-]+)(["']?[ \t]*[:=][ \t]*)("[^"\r\n]*"|'[^'\r\n]*'|[^\s;,&"'<>\x{E100}-\x{F8FF}]+)"#,
    )
    .unwrap()
});
/// What follows a name whose value signs somebody in.
const AFTER: &str = r#"["']?[ \t]*[:=][ \t]*["']?"#;
const RUN: &str = r#"[^\s;,"'<>\x{E100}-\x{F8FF}]+"#;
/// The value after `authorization`: whatever follows a scheme word, else the
/// next run (group 2).
static AUTHORIZATION: LazyLock<Regex> = LazyLock::new(|| {
    let scheme = r"(?:basic|digest|negotiate|ntlm|token|apikey|bearer)[ \t]+";
    Regex::new(&format!(r"(?i)\bauthorization{AFTER}(?:{scheme}({RUN})|({RUN}))")).unwrap()
});
/// The parts of a cookie line, each judged on its own.
static COOKIE: LazyLock<Regex> = LazyLock::new(|| {
    let part = r#"[^\s;<>\x{E100}-\x{F8FF}]+"#;
    Regex::new(&format!(r"(?i)\b(?:set-cookie|cookie){AFTER}({part}(?:;[ \t]*{part})*)")).unwrap()
});
static COOKIE_PART: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?:[^;=\s]+=)?["']?([^;"'\s]+)["']?"#).unwrap());
/// A session id by its names, or `session=` written without spaces.
static SESSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(?i)(?:\b(?:asp\.net_sessionid|session[ _]?id){AFTER}|\bsession=)({RUN})")).unwrap()
});
/// A quoted SQL literal.
static LITERAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"'([^'\r\n]*)'").unwrap());
/// What says the next word is a user name.
static CUE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\b(?:as|user name|username|user|login)\s*[:=]?\s*["'`]?\s*$"#).unwrap());

/// Each saved password stands as one private-use character while the rest of
/// a text is swept, so that no other rule can cut it in two.
const HELD: u32 = 0xE100;

/// A user name nobody would write by chance: replaced wherever it stands.
fn distinctive(user: &str) -> bool {
    user.chars().count() >= 4
        && !user.chars().all(|c| c.is_ascii_digit())
        && user.chars().any(|c| c.is_ascii_digit() || matches!(c, '.' | '_' | '\\' | '@'))
}

/// The values of names that say they are secret, in prose. A value that is
/// only punctuation (`*`) is no value.
fn hide_named(s: &str) -> String {
    NAMED_VALUE
        .replace_all(s, |c: &Captures| {
            if screen_secret(&c[1]) && c[3].chars().any(char::is_alphanumeric) {
                format!("{}{}{LEFT_OUT}", &c[1], &c[2])
            } else {
                c[0].to_string()
            }
        })
        .into_owned()
}

/// Whether `value` looks like a credential: a letter and a digit, and at
/// least `least` characters.
fn credential(value: &str, least: usize) -> bool {
    value.chars().count() >= least
        && value.chars().any(char::is_alphabetic)
        && value.chars().any(|c| c.is_ascii_digit())
}

/// What signs somebody in, after `authorization`, a cookie or a session id.
/// For prose and compared text only: in a selector these are its own words.
fn hide_credentials(s: &str) -> String {
    let span = |m: regex::Match| (m.start(), m.end(), LEFT_OUT.to_string());
    let mut found = Vec::new();
    for c in AUTHORIZATION.captures_iter(s) {
        found.extend(c.get(1).map(span));
        found.extend(c.get(2).filter(|m| credential(m.as_str(), 8)).map(span));
    }
    for c in COOKIE.captures_iter(s) {
        let Some(line) = c.get(1) else { continue };
        for part in COOKIE_PART.captures_iter(line.as_str()) {
            if let Some(v) = part.get(1).filter(|v| credential(v.as_str(), 8)) {
                found.push((line.start() + v.start(), line.start() + v.end(), LEFT_OUT.to_string()));
            }
        }
    }
    for c in SESSION.captures_iter(s) {
        found.extend(c.get(1).filter(|m| credential(m.as_str(), 16)).map(span));
    }
    replace(s, found)
}

/// Every rule for a name and its value in a sentence. The bearer token goes
/// first: the name rules would take the word `Bearer` as the value.
fn hide_pairs_in_words(s: &str) -> String {
    hide_named(&hide_credentials(&hide_bearer(s)))
}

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
        let (out, held) = self.base(s);
        let out = self.no_users(&hide_pairs_in_words(&out));
        release(&hide_jwts(&out), &held)
    }

    /// A compared or typed text: a user name goes when it is the whole of it
    /// or distinctive, so that words on screen stay as they are.
    pub(crate) fn compared(&self, s: &str) -> String {
        if let Some(l) = self.whole_login(s) {
            return l;
        }
        let (out, held) = self.base(s);
        let out = self.distinct(&hide_pairs_in_words(&out));
        release(&hide_jwts(&out), &held)
    }

    /// A selector's name, text or string, and a menu link: `name=value` and
    /// `name:state` are part of them.
    pub(crate) fn selector(&self, s: &str) -> String {
        match self.whole_login(s) {
            Some(l) => l,
            None => self.code(s),
        }
    }

    /// CSS and written code, where `password=` is a selector's own words.
    pub(crate) fn code(&self, s: &str) -> String {
        let (out, held) = self.hold(s);
        let out = self.no_joined(&self.no_hosts(&self.no_addresses(&out)));
        release(&hide_jwts(&self.distinct(&out)), &held)
    }

    /// A database query: a login quoted on its own goes, however ordinary.
    pub(super) fn query(&self, s: &str) -> String {
        let (out, held) = self.base(s);
        let out = LITERAL.replace_all(&out, |c: &Captures| match self.login_of(&c[1]) {
            Some(l) => format!("'{}'", l.with),
            None => c[0].to_string(),
        });
        let out = self.distinct(&hide_bearer(&out));
        release(&hide_jwts(&out), &held)
    }

    /// An address field that stays outside: everything but its host.
    pub(super) fn outside(&self, s: &str) -> String {
        let (out, held) = self.hold(s);
        let out = self.no_users(&self.no_pairs(&out));
        release(&hide_jwts(&out), &held)
    }

    /// Saved passwords and left-out values first, then addresses and hosts,
    /// then connection details.
    fn base(&self, s: &str) -> (String, Vec<String>) {
        let (out, held) = self.hold(s);
        (self.no_pairs(&self.no_hosts(&self.no_addresses(&out))), held)
    }

    /// Takes out, in one pass and the longest first, every saved password and
    /// left-out value, so that one inside another leaves no tail.
    pub(super) fn hold(&self, s: &str) -> (String, Vec<String>) {
        let mut held: Vec<String> = Vec::new();
        let mut found = Vec::new();
        for a in &self.accounts {
            if a.password.chars().count() < MIN_SWEPT || !s.contains(&a.password) {
                continue;
            }
            let Some(mark) = char::from_u32(HELD + held.len() as u32) else { break };
            let name = self.password_name(&a.password, None).unwrap_or(&a.name);
            held.push(format!("<password of account {name}>"));
            for (i, _) in s.match_indices(&a.password) {
                found.push((i, i + a.password.len(), mark.to_string()));
            }
        }
        for v in self.left_out.iter().filter(|v| s.contains(v.as_str())) {
            let Some(mark) = char::from_u32(HELD + held.len() as u32) else { break };
            held.push(LEFT_OUT.to_string());
            for (i, _) in s.match_indices(v.as_str()) {
                found.push((i, i + v.len(), mark.to_string()));
            }
        }
        (replace(s, found), held)
    }

    fn whole_login(&self, s: &str) -> Option<String> {
        self.login_of(s).filter(|l| !ordinary(&l.user)).map(|l| l.with.clone())
    }

    fn no_addresses(&self, s: &str) -> String {
        ADDRESS.replace_all(s, |c: &Captures| path_only(&c[0])).into_owned()
    }

    fn no_joined(&self, s: &str) -> String {
        JOINED
            .replace_all(s, |c: &Captures| {
                if KEYS.find_iter(&c[0]).count() > 1 {
                    LEFT_OUT.to_string()
                } else {
                    c[0].to_string()
                }
            })
            .into_owned()
    }

    /// Connection strings and `password=` pairs.
    fn no_pairs(&self, s: &str) -> String {
        PASSWORD_PAIR.replace_all(&self.no_joined(s), format!("${{1}}{LEFT_OUT}")).into_owned()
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
                if distinctive(&l.user) || stands_alone(&user) || CUE.is_match(&s[..i]) {
                    found.push((i, i + user.len(), l.with.clone()));
                }
            }
        }
        found
    }

    fn distinct(&self, s: &str) -> String {
        replace(s, self.user_spans(s, distinctive))
    }

    fn no_users(&self, s: &str) -> String {
        replace(s, self.user_spans(s, |_| true))
    }
}

pub(super) fn release(s: &str, held: &[String]) -> String {
    let mut out = s.to_string();
    for (i, with) in held.iter().enumerate() {
        if let Some(mark) = char::from_u32(HELD + i as u32) {
            out = out.replace(mark, with);
        }
    }
    out
}
