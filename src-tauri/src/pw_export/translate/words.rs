//! What is not in a step's code, in words a tester can follow. The wording is
//! the run report's (`report::action_words`), with what a check expects added,
//! an address cut to its path, and a secret value never printed. The
//! emitter's own reason is not used: it quotes addresses and values.

use super::{goto_target, RawSpecInput};
use crate::autorun::capture_redact::secret_name;
use crate::autorun::report::action_words;
use crate::browser::actions::{path_only, Action, CellMatch, HeadersSpec, PdfSpec, Phrases, HIDDEN_VALUE};
use crate::browser::highlight::marks_secret;
use crate::browser::locator::Target;
use crate::browser::table::Cells;
use serde_json::Value;

const RAISE: &str = "Raise this with the person.";

/// One entry of `StepCode::not_in_code`.
pub(super) fn sentence(input: &RawSpecInput, a: &Action) -> String {
    let phrase = phrase(input, a);
    let mut chars = phrase.chars();
    let mut out: String = chars.next().into_iter().flat_map(char::to_uppercase).chain(chars).collect();
    if !out.ends_with(['.', ';']) {
        out.push('.');
    }
    if asks_database(a) {
        out.push(' ');
        out.push_str(RAISE);
    }
    out
}

fn asks_database(a: &Action) -> bool {
    match a {
        Action::ExpectDatabase { .. } => true,
        Action::WhenVisible { then, .. } | Action::WhenHidden { then, .. } | Action::RepeatWhileVisible { then, .. } => {
            then.iter().any(asks_database)
        }
        _ => false,
    }
}

fn element(t: &Target) -> String {
    let d = t.describe();
    if d.is_empty() {
        "an element the script does not name".to_string()
    } else {
        d
    }
}

fn list(input: &RawSpecInput, then: &[Action]) -> String {
    then.iter().map(|a| phrase(input, a)).collect::<Vec<_>>().join("; then ")
}

/// The path of an address, with a note when it is not one the project knows.
fn address(input: &RawSpecInput, url: &str) -> (String, &'static str) {
    let known = goto_target("navigate", url, input.origins).is_ok();
    (path_only(url), if known { "" } else { " (the address is outside the sites this project knows)" })
}

fn is_secret(t: &Target) -> bool {
    secret_name(&t.describe())
}

/// A value the step types or chooses, as words.
fn value_words(value: &str, field: &Target, sensitive: bool) -> String {
    if sensitive || marks_secret(value, &field.describe()) {
        HIDDEN_VALUE.to_string()
    } else {
        format!("\"{value}\"")
    }
}

fn phrase(input: &RawSpecInput, a: &Action) -> String {
    match a {
        Action::WhenVisible { selector, then, .. } => {
            format!("if {} shows up: {}", element(selector), list(input, then))
        }
        Action::WhenHidden { selector, then, .. } => {
            format!("if {} is not on the page: {}", element(selector), list(input, then))
        }
        Action::RepeatWhileVisible { selector, max, except, then, .. } => {
            let keep = if except.is_empty() { String::new() } else { format!(" (keeping {})", except.join(", ")) };
            let most = max.map_or_else(|| "with no limit set".to_string(), |m| format!("at most {m} times"));
            format!("while {} shows{keep}, {most}: {}", element(selector), list(input, then))
        }
        Action::ExpectDatabase { sql, sensitive, .. } => {
            let want = action_words(a);
            // A query can compare with a secret written into it.
            let secret = *sensitive
                || sql.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| !w.is_empty() && secret_name(w));
            if secret {
                format!("{want}. The query is left out because it reads a secret")
            } else {
                format!("{want}. Query: {}", sql.trim())
            }
        }
        Action::Navigate { url } => {
            let (path, note) = address(input, url);
            format!("go to {path}{note}")
        }
        Action::CheckUrl { equals: Some(want), .. } => {
            let (path, note) = address(input, want);
            format!("expect the address to be \"{path}\"{note}")
        }
        Action::OpenTab { name, url } => {
            let (path, note) = address(input, url);
            format!("open a new tab \"{name}\" at {path}{note}")
        }
        Action::Fill { selector, value, sensitive } => {
            format!("fill in {} with {}", element(selector), value_words(value, selector, *sensitive))
        }
        Action::SelectOption { selector, label, value, .. } => match label.as_ref().or(value.as_ref()) {
            Some(v) => format!("choose {} in {}", value_words(v, selector, false), element(selector)),
            None => format!("choose an option in {}", element(selector)),
        },
        Action::Upload { selector, file } => {
            let name = file.rsplit(['/', '\\']).next().unwrap_or(file);
            format!("upload {name} into {}", element(selector))
        }
        Action::ApiRequest { path, expect, .. } => {
            let path = path_only(path);
            let body = expect.json.as_ref().map(|j| body_words(j, &path)).unwrap_or_default();
            format!("ask {path} and expect {}{body}", expect.status)
        }
        Action::ExpectResponse { url_contains, json, .. } => {
            let body = json.as_ref().map(|j| body_words(j, url_contains)).unwrap_or_default();
            format!("{}{body}", action_words(&masked(a)))
        }
        Action::ExpectDownload { sheet, sheet_count, headers, cells, contains_text, pdf, .. } => {
            let mut parts = Vec::new();
            if let Some(s) = sheet {
                parts.push(format!("it reads the sheet \"{s}\""));
            }
            if let Some(n) = sheet_count {
                parts.push(format!("the workbook has {n} sheets"));
            }
            match headers {
                Some(HeadersSpec::Exact(h)) => parts.push(format!("the first row is exactly {}", quoted(h))),
                Some(HeadersSpec::Contains(h)) => parts.push(format!("the first row holds {}", quoted(h))),
                None => {}
            }
            for c in cells.iter().flatten() {
                let how = if c.how == CellMatch::Contains { "contains" } else { "is" };
                parts.push(format!("{} {how} \"{}\"", c.at, c.text));
            }
            if let Some(t) = contains_text {
                parts.push(format!("the file holds {}", quoted(t)));
            }
            if let Some(p) = pdf {
                pdf_words(p, &mut parts);
            }
            if parts.is_empty() {
                action_words(a)
            } else {
                format!("{}, where {}", action_words(a), parts.join(", and "))
            }
        }
        Action::ReturnToArea { .. } if a.area_named().is_some_and(|n| !input.area_clicks_by_name.contains_key(n)) => {
            format!("{} (it has no recorded menu path)", action_words(a))
        }
        _ => {
            let words = action_words(&masked(a));
            if a.targets().iter().any(|t| t.describe().is_empty()) {
                format!("{words} (the script names no element)")
            } else {
                words
            }
        }
    }
}

fn quoted(texts: &[String]) -> String {
    texts.iter().map(|t| format!("\"{t}\"")).collect::<Vec<_>>().join(", ")
}

fn phrases(p: &Phrases) -> String {
    match p {
        Phrases::One(t) => format!("\"{t}\""),
        Phrases::Many(t) => quoted(t),
    }
}

fn pdf_words(p: &PdfSpec, parts: &mut Vec<String>) {
    if let Some(t) = &p.contains {
        parts.push(format!("the PDF holds {}", phrases(t)));
    }
    if let Some(n) = &p.pages {
        let count = [("", n.equals), ("at least ", n.at_least), ("at most ", n.at_most)];
        for (how, n) in count.into_iter().filter_map(|(how, n)| n.map(|n| (how, n))) {
            parts.push(format!("the PDF has {how}{n} pages"));
        }
    }
    for page in p.on_page.iter().flatten() {
        let which = match page.page {
            -1 => "the last page".to_string(),
            n => format!("page {n}"),
        };
        parts.push(format!("{which} holds {}", phrases(&page.contains)));
    }
}

/// The body a request must answer with. A member named like a secret is
/// hidden, and so is a whole body asked of an address named like one.
fn body_words(json: &Value, path: &str) -> String {
    fn hide(v: &Value) -> Value {
        match v {
            Value::Object(m) => m
                .iter()
                .map(|(k, v)| {
                    (k.clone(), if secret_name(k) { Value::String(HIDDEN_VALUE.to_string()) } else { hide(v) })
                })
                .collect::<serde_json::Map<_, _>>()
                .into(),
            Value::Array(items) => Value::Array(items.iter().map(hide).collect()),
            other => other.clone(),
        }
    }
    if secret_name(path) {
        format!(" with a body holding {HIDDEN_VALUE}")
    } else {
        format!(" with a body holding {}", hide(json))
    }
}

/// `a` with every value `action_words` would print hidden where it is a
/// secret's, and an address cut to its path.
fn masked(a: &Action) -> Action {
    let mut a = a.clone();
    let hidden = || HIDDEN_VALUE.to_string();
    let hide = |v: &mut Option<String>| {
        if v.is_some() {
            *v = Some(hidden());
        }
    };
    match &mut a {
        Action::CheckText { value, sensitive } => *sensitive |= marks_secret(value, ""),
        Action::CheckUrl { contains, .. } => {
            if secret_name(contains) {
                *contains = hidden();
            } else if contains.contains("://") {
                *contains = path_only(contains);
            }
        }
        Action::ExpectText { selector, equals, matches, sensitive, .. } => {
            if *sensitive || equals.as_deref().is_some_and(|v| marks_secret(v, "")) || is_secret(selector) {
                if equals.is_some() || matches.is_some() {
                    *equals = Some(hidden());
                    *matches = None;
                }
            }
        }
        Action::ExpectContainsText { selector, value, sensitive, .. } => {
            if *sensitive || marks_secret(value, &selector.describe()) {
                *value = hidden();
            }
        }
        Action::ExpectAttribute { selector, name, equals, matches, .. } => {
            if (is_secret(selector) || secret_name(name)) && (equals.is_some() || matches.is_some()) {
                *equals = Some(hidden());
                *matches = None;
            }
        }
        Action::ExpectEach { selector, child, attribute, equals, contains, matches, .. } => {
            if is_secret(selector)
                || child.as_ref().is_some_and(is_secret)
                || attribute.as_deref().is_some_and(secret_name)
            {
                hide(equals);
                hide(contains);
                hide(matches);
            }
        }
        Action::ExpectOrder { selector, texts, .. } => {
            if is_secret(selector) {
                *texts = vec![hidden()];
            }
        }
        Action::ExpectTextSeen { value, selector, .. } => {
            if marks_secret(value, &selector.as_ref().map(Target::describe).unwrap_or_default()) {
                *value = hidden();
            }
        }
        Action::ExpectDialog { text, contains, prompt_text, .. } => {
            if text.iter().chain(contains.iter()).any(|t| secret_name(t)) {
                hide(prompt_text);
            }
        }
        Action::ExpectRow { table, cells, .. } | Action::ExpectNoRow { table, cells, .. } => {
            let all = is_secret(table);
            *cells = Cells(
                cells.0.iter().map(|(c, t)| (c.clone(), if all || secret_name(c) { hidden() } else { t.clone() })).collect(),
            );
        }
        Action::ExpectResponse { url_contains, .. } => {
            if url_contains.contains("://") {
                *url_contains = path_only(url_contains);
            }
        }
        _ => {}
    }
    a
}
