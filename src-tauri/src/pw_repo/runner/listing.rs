//! The listing (`cli/inventory/`): Playwright's `--list` made into the
//! tree of tests, and kept until the clone's specs change.

use super::reports::last_results;
use super::{capture, list_projects, listing_print, ListedTest, Starter, TestTree, LIST_STOPPED, LIST_TIMED_OUT, LIST_UNREADABLE};
use crate::cache::{self, keys};
use crate::pw_repo::layout;
use crate::pw_repo::process::Sink;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The listing's argv after `npx`: limited to `projects` (one `--project=`
/// each), or every project when there are none.
pub fn list_args(projects: &[String]) -> Vec<String> {
    ["playwright", "test", "--list", "--reporter=json", "--pass-with-no-tests"]
        .map(String::from)
        .into_iter()
        .chain(projects.iter().map(|p| format!("--project={p}")))
        .collect()
}

/// The JSON in a `--reporter=json` run's stdout. Anything printed ahead of
/// it (a dotenv banner, which itself holds a `{`) is passed over by trying
/// each `{` in turn.
pub fn parse_list_stdout(raw: &str) -> Result<Value, String> {
    for (tries, (at, _)) in raw.match_indices('{').enumerate() {
        if tries >= 50 {
            break;
        }
        let mut de = serde_json::Deserializer::from_str(&raw[at..]);
        if let Ok(v) = Value::deserialize(&mut de) {
            if v.is_object() {
                return Ok(v);
            }
        }
    }
    Err(LIST_UNREADABLE.to_string())
}

/// One spec of a listing or a report, with the describe chain above it.
#[derive(Debug, Clone)]
pub(crate) struct Spec {
    pub(crate) file: String,
    pub(crate) title: String,
    pub(crate) title_path: Vec<String>,
    pub(crate) line: u32,
    /// The finished tags, without `@`.
    pub(crate) tags: Vec<String>,
    /// Playwright's test id, as `.last-run.json` names it.
    pub(crate) id: String,
    /// `(project, status)` per test entry.
    pub(crate) tests: Vec<(String, String)>,
}

fn str_of(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

/// Every spec under the top-level file suites, each with the describe titles
/// that lead to it (the file suite's own title is not one).
pub(crate) fn specs_of(json: &Value) -> Vec<Spec> {
    fn collect(suite: &Value, chain: &[String], out: &mut Vec<Spec>) {
        for spec in suite.get("specs").and_then(Value::as_array).into_iter().flatten() {
            let title = str_of(spec, "title");
            let tests = spec
                .get("tests")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|t| (str_of(t, "projectName"), str_of(t, "status")))
                .collect();
            out.push(Spec {
                file: str_of(spec, "file"),
                title_path: chain.iter().cloned().chain([title.clone()]).collect(),
                title,
                line: spec.get("line").and_then(Value::as_u64).unwrap_or(0) as u32,
                tags: spec.get("tags").and_then(Value::as_array).into_iter().flatten().filter_map(|t| t.as_str().map(str::to_string)).collect(),
                id: str_of(spec, "id"),
                tests,
            });
        }
        for child in suite.get("suites").and_then(Value::as_array).into_iter().flatten() {
            let mut next = chain.to_vec();
            next.push(str_of(child, "title"));
            collect(child, &next, out);
        }
    }
    let mut out = Vec::new();
    for file_suite in json.get("suites").and_then(Value::as_array).into_iter().flatten() {
        collect(file_suite, &[], &mut out);
    }
    out
}

/// The specs a QA engineer sees: each kept only under the project that owns
/// its folder, which drops duplicates and everything that is not a spec.
pub(super) fn owned(json: &Value) -> Vec<(Spec, layout::SpecLocation, String)> {
    specs_of(json)
        .into_iter()
        .filter_map(|s| {
            let parsed = layout::spec_location(&s.file)?;
            let project = layout::owning_project(&parsed.path);
            s.tests.iter().any(|(p, _)| *p == project).then_some((s, parsed, project))
        })
        .collect()
}

/// How many tests a listing holds under their owning projects: what the
/// dry count compares. Playwright's own total also counts `auth.setup.ts`.
pub fn count_matches(raw: &str) -> Result<usize, String> {
    Ok(owned(&parse_list_stdout(raw)?).len())
}

/// A test's id: its file and title path, JSON-encoded.
pub fn test_id(file: &str, title_path: &[String]) -> String {
    let parts: Vec<&str> = std::iter::once(file).chain(title_path.iter().map(String::as_str)).collect();
    serde_json::to_string(&parts).unwrap_or_default()
}

/// `rating-methods` as `Rating Methods`.
pub fn to_title(segment: &str) -> String {
    segment
        .split('-')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The shown name of a tree level: the first folder uppercased (`SL`),
/// `common-components` as `Common Components`, any other title-cased.
pub fn level_name(index: usize, folder: &str) -> String {
    if folder == layout::SHARED {
        "Common Components".to_string()
    } else if index == 0 {
        folder.to_uppercase()
    } else {
        to_title(folder)
    }
}

/// The tree from a listing: the owned tests, sorted level by level by their
/// shown names, then spec, and tests by line.
pub fn build_tree(clone: &Path, json: &Value) -> TestTree {
    let titles = generated_titles(clone);
    let (last_report, results) = last_results(clone);
    let mut sources: HashMap<String, Vec<String>> = HashMap::new();
    let mut tests: Vec<ListedTest> = owned(json)
        .into_iter()
        .map(|(s, parsed, project)| {
            let layout::SpecLocation { path, stem: spec } = parsed;
            let source = sources.entry(s.file.clone()).or_insert_with(|| {
                std::fs::read_to_string(clone.join("suites").join(&s.file))
                    .map(|t| t.lines().map(str::to_string).collect())
                    .unwrap_or_default()
            });
            let ado_id = marker_above(source, s.line).or_else(|| titles.get(&s.title).copied());
            let id = test_id(&s.file, &s.title_path);
            ListedTest {
                last_result: results.get(&id).copied(),
                id,
                path,
                spec,
                file: s.file,
                title: s.title,
                title_path: s.title_path,
                line: s.line,
                project,
                ado_ids: ado_id.into_iter().collect(),
                not_runnable: None,
            }
        })
        .collect();
    sort_tree(&mut tests);
    let mut projects: Vec<String> = tests.iter().map(|t| t.project.clone()).collect::<HashSet<_>>().into_iter().collect();
    projects.sort();
    TestTree { tests, projects, last_report, load_errors: load_errors(clone, json) }
}

/// The tree's order: level by level by their shown names, then spec, then
/// tests by line.
pub(crate) fn sort_tree(tests: &mut [ListedTest]) {
    let key = |t: &ListedTest| -> Vec<String> {
        let mut k: Vec<String> = t.path.iter().enumerate().map(|(i, f)| level_name(i, f).to_lowercase()).collect();
        k.push(t.spec.to_lowercase());
        k
    };
    tests.sort_by(|a, b| key(a).cmp(&key(b)).then(a.line.cmp(&b.line)).then(a.title.cmp(&b.title)));
}

/// The listing's `errors`, one line each: the message's first line without
/// colour codes, then `(file:line)` - the file relative to the clone when it
/// is inside it. At most 20.
pub(crate) fn load_errors(clone: &Path, json: &Value) -> Vec<String> {
    fn plain(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\u{1b}' {
                // An ANSI colour code: ESC [ ... letter.
                if chars.peek() == Some(&'[') {
                    chars.next();
                    for d in chars.by_ref() {
                        if d.is_ascii_alphabetic() {
                            break;
                        }
                    }
                }
                continue;
            }
            out.push(c);
        }
        out
    }
    let root = clone.to_string_lossy().replace('\\', "/");
    json.get("errors")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let first = plain(&str_of(e, "message")).lines().map(str::trim).find(|l| !l.is_empty())?.to_string();
            let at = e.get("location").and_then(|l| {
                let file = str_of(l, "file").replace('\\', "/");
                if file.is_empty() {
                    return None;
                }
                let file = file.strip_prefix(&format!("{root}/")).map(str::to_string).unwrap_or(file);
                let line = l.get("line").and_then(Value::as_u64).unwrap_or(0);
                Some(if line > 0 { format!("{file}:{line}") } else { file })
            });
            Some(match at {
                Some(at) => format!("{first} ({at})"),
                None => first,
            })
        })
        .take(20)
        .collect()
}

/// The id in a `// ADO <id>` comment in the comment lines right above line
/// `line` (1-based) of `source`, nearest first.
pub fn marker_above(source: &[String], line: u32) -> Option<i32> {
    let mut i = (line as usize).checked_sub(1)?;
    while i > 0 {
        i -= 1;
        let text = source.get(i)?.trim();
        text.strip_prefix("//")?;
        if let Some(id) = marker_in(text) {
            return Some(id);
        }
    }
    None
}

/// The id of a `// ADO <id>` marker line: the comment is exactly that,
/// with any spaces around it and nothing after the digits, the way the
/// repo's specs mark their tests. Prose that mentions a case, such as
/// `// ADO 136431's own deviation`, is not a marker.
pub fn marker_in(line: &str) -> Option<i32> {
    let comment = line.trim().strip_prefix("//")?;
    let rest = comment.trim_start().strip_prefix("ADO")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let digits = rest.trim();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The test titles of the raw specs `index.json` maps, to their ids. A
/// refactored test keeps its raw spec's title; a title two ids share is
/// left out.
fn generated_titles(clone: &Path) -> HashMap<String, i32> {
    let Ok(repo) = crate::pw_export::clone::open(clone) else { return HashMap::new() };
    let mut out: HashMap<String, Option<i32>> = HashMap::new();
    for (id, file) in &repo.index {
        let Ok(id) = id.parse::<i32>() else { continue };
        if file.contains(['/', '\\']) || file.contains("..") {
            continue;
        }
        let text = std::fs::read_to_string(clone.join("suites/_generated").join(file)).unwrap_or_default();
        for title in test_titles(&text) {
            out.entry(title).and_modify(|v| if *v != Some(id) { *v = None }).or_insert(Some(id));
        }
    }
    out.into_iter().filter_map(|(t, id)| id.map(|id| (t, id))).collect()
}

/// The quoted titles of `test('…'` calls in a spec's source.
pub fn test_titles(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = source;
    while let Some(at) = rest.find("test(") {
        let before_ok = rest[..at].chars().last().is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == '.'));
        let after = rest[at + 5..].trim_start();
        rest = &rest[at + 5..];
        if !before_ok {
            continue;
        }
        let Some(quote) = after.chars().next().filter(|c| matches!(c, '\'' | '"' | '`')) else { continue };
        let mut title = String::new();
        let mut chars = after[1..].chars();
        let mut closed = false;
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    if let Some(n) = chars.next() {
                        title.push(n);
                    }
                }
                c if c == quote => {
                    closed = true;
                    break;
                }
                c => title.push(c),
            }
        }
        if closed {
            out.push(title);
        }
    }
    out
}

/// The clone's tests: the kept listing unless `refresh`, else a new one,
/// of the projects the tree shows (`list_projects`).
/// The listing is kept in memory and on disk, whatever its size (it survives
/// a restart; a big one lives in a file of its own, see `cache`), and used
/// only while the clone's `listing_print` is the one it was listed at, and
/// for at most `PW_LIST_MAX_AGE_MS`. Only what the tree reads is kept
/// (`kept_listing`), and the disk keeps one clone's listing at a time
/// (`cache::evict_pw_lists`). The ADO ids and results are read again either
/// way.
pub fn list(clone: &Path, refresh: bool, show: &Sink, launch: Starter) -> Result<TestTree, String> {
    let key = keys::pw_list(&clone.to_string_lossy());
    let projects = list_projects(clone);
    let print = listing_print(clone, &projects);
    let plain = listing_print(clone, &[]);
    let raw = match if refresh { None } else { kept_for(&key, &[&print, &plain]) } {
        Some(v) => v,
        None => {
            let list_once = |projects: &[String]| parse_list_stdout(&capture(&list_args(projects), show, launch)?);
            // A listing limited to projects that fails is made again for
            // every project, and kept under the plain print (which the
            // check above also accepts). A stop or a timeout is not retried.
            let (full, used) = match list_once(&projects) {
                Err(e) if !projects.is_empty() && e != LIST_STOPPED && e != LIST_TIMED_OUT => {
                    crate::applog::warn("pw-repo: listing the projects the tree shows failed, so every project is listed");
                    (list_once(&[])?, plain)
                }
                other => (other?, print),
            };
            keep_listing(&key, used, &full)
        }
    };
    Ok(build_tree(clone, &raw))
}

/// The listing kept under `key`, when it was made at one of the `prints`:
/// from memory, else from disk (read once a session). One on disk made at
/// another print is forgotten: the clone changed since.
pub(crate) fn kept_for(key: &str, prints: &[&str]) -> Option<Arc<Value>> {
    if let Some((was, v)) = cache::session_fresh::<(String, Arc<Value>)>(key, keys::SESSION_MAX_AGE) {
        if prints.contains(&was.as_str()) {
            return Some(v);
        }
    }
    let (was, v) = cache::fresh::<(String, Value)>(key, keys::PW_LIST_MAX_AGE_MS)?;
    if !prints.contains(&was.as_str()) {
        cache::forget(key);
        return None;
    }
    let v = Arc::new(v);
    cache::session_put(key, (was, v.clone()));
    Some(v)
}

/// Keeps the listing `full`, made at `print`, under `key`, on disk and in
/// memory, and answers the part kept.
pub(crate) fn keep_listing(key: &str, print: String, full: &Value) -> Arc<Value> {
    let v = Arc::new(kept_listing(full));
    cache::put(key, &(&print, v.as_ref()));
    cache::session_put(key, (print, v.clone()));
    v
}

/// The part of a `--list` listing the tree reads: its `suites` and its
/// `errors`. Playwright's config and metadata are left out.
pub fn kept_listing(full: &Value) -> Value {
    let mut out = serde_json::Map::new();
    for k in ["suites", "errors"] {
        if let Some(v) = full.get(k) {
            out.insert(k.to_string(), v.clone());
        }
    }
    Value::Object(out)
}

/// A clone's `fingerprint` as kept beside its listing: its SHA-256, hex.
pub fn fingerprint_hash(print: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(print.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// What decides what `--list` returns, as the repo's `cli/inventory/cache.mjs`
/// fingerprints it: every `*.spec.ts` under `suites/` (skipping
/// `node_modules`) and `playwright.config.ts`, each by path, size and
/// modified time, sorted. Adding, editing or deleting a spec changes it.
pub fn fingerprint(clone: &Path) -> String {
    let suites = clone.join("suites");
    let mut found = Vec::new();
    files_under(&suites, ".spec.ts", &mut found);
    let mut parts: Vec<String> = found.iter().map(|f| stamp(f, &suites)).collect();
    parts.push(stamp(&clone.join("playwright.config.ts"), clone));
    parts.sort();
    parts.join("\n")
}

/// One file as a fingerprint holds it: its path under `rel`, size and
/// modified time.
pub(crate) fn stamp(file: &Path, rel: &Path) -> String {
    let name = file.strip_prefix(rel).unwrap_or(file).to_string_lossy().replace('\\', "/");
    match std::fs::metadata(file) {
        Ok(m) => {
            let at = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
            format!("{name}:{}:{at}", m.len())
        }
        Err(_) => format!("{name}:missing"),
    }
}

/// Every file under `dir` whose name ends in `suffix`, skipping
/// `node_modules`.
pub(crate) fn files_under(dir: &Path, suffix: &str, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        if path.is_dir() {
            if e.file_name() != "node_modules" {
                files_under(&path, suffix, out);
            }
        } else if e.file_name().to_string_lossy().ends_with(suffix) {
            out.push(path);
        }
    }
}
