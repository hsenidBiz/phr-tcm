//! Listing and running the new repo's tests (`pw_repo::new_repo`): the tree
//! from a made-up listing, the run list and arguments, the confirmation, the
//! reports TCM keeps and their trimming. Every repo and every name here is
//! made up.
//!
//! Playwright never runs here (`pw_new_repo_real` runs it). A run goes through
//! a fake starter: a real `Launch::new_repo` whose node is cmd.exe typing a
//! saved listing, or echoing for the run itself.
//!
//! LOCKS: `held_browsers` then `pw_repo`, for every test: there is one run
//! slot, one reports folder and one kept new-repo listing per process.

use std::cell::RefCell;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use v2_lib::cache::{keys, Store};
use v2_lib::commands::pw_new_repo::pw_cleanup_command;
use v2_lib::modules::Module;
use v2_lib::pw_repo::new_repo::{environments, listing, reports, running};
use v2_lib::pw_repo::process::{Launch, Program, RepoRun, Resolved, RunEvent, RunId, Sink};
use v2_lib::pw_repo::runner::{
    BrowserMode, LastResult, ListedTest, NotRunnable, PwReport, ReportStats, RunAction, RunStart, NOTHING_FAILED,
    NOTHING_PICKED, TestTree, Widened,
};

const ALPHA: &str = "specs/sl/admin/area-one/widgets.spec.ts";
const MIXED: &str = "specs/ph/self/area-two/gadgets.spec.ts";

pub(crate) fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A made-up repo of the new layout, installed, with `qa_alpha` (shared) and
/// `qa_beta` set up.
pub(crate) fn repo() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let r = d.path();
    write(r, "playwright.config.ts", "// config");
    write(r, &format!("tests/{ALPHA}"), "// widgets");
    write(r, &format!("tests/{MIXED}"), "// gadgets");
    write(r, "tests/reporters/run-log.ts", "// reporter");
    write(r, "specs/releases.json", "{}");
    write(r, "test-cases/coverage-map.json", "{}");
    write(r, "profiles/qa_alpha/profile.json", r#"{"appVersion":"9.1","data":{"shared":true}}"#);
    write(r, "profiles/qa_beta/profile.json", r#"{"appVersion":"9.2"}"#);
    write(r, ".env.qa_alpha", "");
    write(r, ".env.qa_beta", "");
    fs::create_dir_all(r.join("node_modules")).unwrap();
    d
}

/// The app's reports folder for one test, set for the process.
pub(crate) fn home() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    reports::set_dir(d.path().join("pw reports"));
    d
}

pub(crate) struct Entry {
    pub(crate) file: &'static str,
    pub(crate) describe: &'static str,
    pub(crate) title: &'static str,
    pub(crate) tags: &'static [&'static str],
    pub(crate) projects: &'static [&'static str],
    pub(crate) id: &'static str,
    pub(crate) line: u32,
}

pub(crate) fn entry(file: &'static str, title: &'static str, projects: &'static [&'static str], id: &'static str) -> Entry {
    Entry { file, describe: "Group", title, tags: &[], projects, id, line: 3 }
}

const CHROMIUM: &[&str] = &["chromium"];

/// A `--list --reporter=json` output holding `entries`, one spec object each.
pub(crate) fn listing_json(entries: &[Entry]) -> Value {
    let suites: Vec<Value> = entries
        .iter()
        .map(|e| {
            let tests: Vec<Value> = e.projects.iter().map(|p| json!({"projectName": p, "status": "skipped"})).collect();
            let spec = json!({"title": e.title, "tags": e.tags, "id": e.id, "file": e.file, "line": e.line, "tests": tests});
            json!({"title": e.file, "file": e.file, "specs": [], "suites": [{"title": e.describe, "specs": [spec]}]})
        })
        .collect();
    json!({"config": {}, "suites": suites, "errors": []})
}

fn made_up() -> Vec<Entry> {
    vec![
        Entry { tags: &["tc-12", "smoke", "tc-7", "tc-12"], line: 3, ..entry(ALPHA, "makes a widget", CHROMIUM, "a-1") },
        Entry { line: 9, ..entry(ALPHA, "removes a widget", CHROMIUM, "a-2") },
        entry(ALPHA, "removes a widget", &["firefox"], "a-2f"),
        Entry { line: 4, ..entry(MIXED, "lists gadgets", CHROMIUM, "m-1") },
        Entry { tags: &["sys-param", "tc-30"], line: 8, ..entry(MIXED, "flips a setting", &["sys-param"], "m-2") },
        Entry { tags: &["sign-in", "sys-param"], line: 12, ..entry(MIXED, "signs in twice", &["sys-param"], "m-3") },
        entry(ALPHA, "only in another browser", &["msedge"], "a-9"),
        entry("stages/auth.setup.ts", "signs in", &["setup"], "s-1"),
        entry("stages/cleanup.teardown.ts", "cleans up", &["cleanup"], "s-2"),
        entry("seed.spec.ts", "seed", CHROMIUM, "s-3"),
    ]
}

fn id_of(file: &str, title: &str) -> String {
    serde_json::to_string(&[file, "Group", title]).unwrap()
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

pub(crate) fn cmd() -> PathBuf {
    std::env::var_os("ComSpec").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32\cmd.exe"))
}

type Asked = (Vec<String>, Vec<(String, OsString)>);

/// Types `list` for a listing, `dry` for a dry count, echoes for a run.
struct Fake {
    clone: PathBuf,
    env: String,
    dir: tempfile::TempDir,
    asked: RefCell<Vec<Asked>>,
    /// The run itself cannot be started.
    broken_run: bool,
}

impl Fake {
    fn new(clone: &Path, env: &str, list: &Value, dry: &Value) -> Fake {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("list.json"), list.to_string()).unwrap();
        fs::write(dir.path().join("dry.json"), dry.to_string()).unwrap();
        Fake { clone: clone.to_path_buf(), env: env.to_string(), dir, asked: RefCell::new(vec![]), broken_run: false }
    }

    fn launch(&self, args: &[String], extra: Vec<(String, OsString)>) -> Result<Launch, String> {
        self.asked.borrow_mut().push((args.to_vec(), extra.clone()));
        let listing = args.iter().any(|a| a == "--list");
        let picked = args.iter().any(|a| a.starts_with("--test-list"));
        let words: Vec<OsString> = if listing {
            let name = if picked { "dry.json" } else { "list.json" };
            vec!["/D".into(), "/C".into(), "type".into(), self.dir.path().join(name).into(), "&rem".into()]
        } else {
            ["/D", "/C", "echo", "ran", "&rem"].map(OsString::from).to_vec()
        };
        let exe = if self.broken_run && !listing { self.dir.path().join("no-such-node.exe") } else { cmd() };
        Launch::new_repo(&self.clone, &self.env, args, extra, move |_: Program| Some(Resolved { exe, lead: words }))
    }

    fn listings(&self) -> usize {
        let is = |a: &Asked| a.0.iter().any(|x| x == "--list") && !a.0.iter().any(|x| x.starts_with("--test-list"));
        self.asked.borrow().iter().filter(|a| is(a)).count()
    }

    fn runs(&self) -> Vec<Asked> {
        self.asked.borrow().iter().filter(|a| !a.0.iter().any(|x| x == "--list")).cloned().collect()
    }
}

pub(crate) fn collect() -> (Sink, Receiver<RunEvent>) {
    let (tx, rx) = channel();
    let tx = Mutex::new(tx);
    let sink: Sink = Arc::new(move |e| {
        let _ = tx.lock().unwrap().send(e);
    });
    (sink, rx)
}

fn wait_for(rx: &Receiver<RunEvent>, run: RunId) {
    loop {
        match rx.recv_timeout(Duration::from_secs(30)).expect("the run ends") {
            RunEvent::Done { run: done, .. } if done == run => return,
            _ => {}
        }
    }
}

/// Every file under `dir` with its content, sorted.
fn snapshot(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for e in fs::read_dir(dir).unwrap().flatten() {
            let name = e.path().strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            if e.path().is_dir() {
                out.push((format!("{name}/"), vec![]));
                walk(root, &e.path(), out);
            } else {
                out.push((name, fs::read(e.path()).unwrap()));
            }
        }
    }
    let mut out = vec![];
    walk(dir, dir, &mut out);
    out.sort();
    out
}

macro_rules! locks {
    () => {
        let _h = crate::serial::held_browsers();
        let _g = crate::serial::pw_repo();
    };
}

fn the_listing(clone: &Path) -> TestTree {
    listing::build(clone, "qa_alpha", &listing_json(&made_up()))
}

fn titles(tests: &[ListedTest]) -> Vec<&str> {
    tests.iter().map(|t| t.title.as_str()).collect()
}

fn find<'a>(tests: &'a [ListedTest], title: &str) -> &'a ListedTest {
    tests.iter().find(|t| t.title == title).unwrap()
}

// ---- The tree ---------------------------------------------------------------

#[test]
fn the_tree_holds_the_specs_with_their_numbers_and_what_cannot_run() {
    locks!();
    let (d, _home) = (repo(), home());
    let l = the_listing(d.path());
    let t = &l.tests;
    // Only what is under specs/, once per file and title, and nothing that
    // runs in another browser only.
    assert_eq!(titles(t), ["lists gadgets", "flips a setting", "signs in twice", "makes a widget", "removes a widget"]);
    assert_eq!(l.projects, ["chromium"]);
    assert!(t.iter().all(|t| t.project == "chromium"));

    let widget = find(t, "makes a widget");
    assert_eq!(widget.path, ["sl", "admin", "area-one"]);
    assert_eq!((widget.spec.as_str(), widget.file.as_str()), ("widgets", ALPHA));
    assert_eq!(widget.title_path, ["Group", "makes a widget"]);
    assert_eq!(widget.id, id_of(ALPHA, "makes a widget"));
    assert_eq!(widget.ado_ids, [12, 7]);
    assert_eq!(widget.not_runnable, None);
    assert_eq!(find(t, "removes a widget").ado_ids, Vec::<i32>::new());
    assert_eq!(find(t, "flips a setting").not_runnable, Some(NotRunnable::SettingsTest));
    assert_eq!(find(t, "signs in twice").not_runnable, Some(NotRunnable::SignInTest));
}

#[test]
fn the_listing_names_no_project_and_is_kept_per_environment() {
    locks!();
    let (d, _home) = (repo(), home());
    let r = d.path();
    let list = listing_json(&made_up());
    let alpha = Fake::new(r, "qa_alpha", &list, &list);
    let beta = Fake::new(r, "qa_beta", &list, &list);
    let (show, _rx) = collect();
    let ask = |fake: &Fake, refresh: bool| {
        listing::list(r, &fake.env, refresh, None, &show, &|a, e| fake.launch(a, e)).unwrap();
        fake.listings()
    };
    assert_eq!(ask(&alpha, false), 1);
    assert_eq!(
        alpha.asked.borrow()[0],
        (strings(&["playwright", "test", "--list", "--reporter=json", "--pass-with-no-tests"]), vec![])
    );
    assert_eq!(ask(&beta, false), 1);
    assert_eq!(ask(&alpha, false), 1, "the other environment's listing did not replace it");
    assert_eq!(ask(&beta, false), 1);

    // What decides the list makes it again.
    let mut expected = 1;
    for (rel, text) in [
        ("profiles/qa_alpha/profile.json", r#"{"appVersion":"10.0","data":{"shared":true}}"#),
        ("specs/releases.json", r#"{"releases":[]}"#),
        ("specs/added.json", "{}"),
        ("playwright.config.ts", "// config, changed"),
        (&format!("tests/{ALPHA}") as &str, "// widgets, changed"),
        ("tests/specs/sl/added.spec.ts", "// added"),
    ] {
        write(r, rel, text);
        expected += 1;
        assert_eq!(ask(&alpha, false), expected, "{rel}");
    }
    // What does not decide it keeps it.
    write(r, "profiles/qa_beta/profile.json", r#"{"appVersion":"9.3"}"#);
    write(r, "tests/utils/helper.ts", "// helper");
    write(r, "specs/deeper/notes.json", "{}");
    assert_eq!(ask(&alpha, false), expected);
    assert_eq!(ask(&alpha, true), expected + 1, "Refresh lists again");
}

#[test]
fn the_two_repos_keep_their_own_listings() {
    let store = Store::open(None);
    let kept = |k: &str| store.get::<u32>(k).is_some();
    let (current, a, b) = (keys::pw_list("C:/one"), keys::pw_new_list("C:/new", "qa_alpha"), keys::pw_new_list("C:/new", "qa_beta"));
    store.put(&current, &1u32);
    store.put(&a, &2u32);
    store.put(&b, &3u32);
    assert!(kept(&current) && kept(&a) && kept(&b));
    store.put(&keys::pw_list("C:/two"), &4u32);
    assert!(!kept(&current) && kept(&a) && kept(&b));
    store.put(&keys::pw_new_list("C:/other", "qa_alpha"), &5u32);
    assert!(kept(&keys::pw_list("C:/two")) && !kept(&a) && !kept(&b));
}

// ---- The run list and the arguments -------------------------------------------

#[test]
fn every_run_is_chromium_with_dependencies() {
    locks!();
    let (d, _home) = (repo(), home());
    let folder = reports::folder(d.path()).unwrap();
    keep(&folder, &at(1), "qa_alpha", &report_json(&[(ALPHA, "makes a widget", "chromium", "unexpected")]));
    let l = the_listing(d.path());
    let picked = vec![id_of(ALPHA, "makes a widget")];
    let list = "C:/app data/run.list";
    let reporter = "--reporter=./tests/reporters/run-log.ts,line,html,json";
    for (action, select) in [
        (RunAction::Picked, format!("--test-list={list}")),
        (RunAction::All, format!("--test-list={list}")),
        (RunAction::Failed, format!("--test-list={list}")),
    ] {
        for (mode, flag) in [(BrowserMode::Hidden, None), (BrowserMode::Shown, Some("--headed")), (BrowserMode::Debug, Some("--debug"))] {
            let p = running::plan(d.path(), "qa_alpha", &l, &picked, action, mode, list).unwrap();
            let mut want = strings(&["test", "--project=chromium", &select]);
            want.extend(flag.map(String::from));
            want.push(reporter.to_string());
            assert_eq!(p.args, want, "{action:?} {mode:?}");
            assert!(!p.args.iter().any(|a| a.contains("last-failed")));
            if let Some(dry) = p.dry_args {
                assert_eq!(
                    dry,
                    strings(&["test", "--project=chromium", &select, "--list", "--reporter=json", "--pass-with-no-tests"])
                );
            }
        }
    }
    // The run list's lines: chromium, no tag.
    let p = running::plan(d.path(), "qa_alpha", &l, &picked, RunAction::Picked, BrowserMode::Hidden, list).unwrap();
    let text = p.run_list.unwrap();
    assert_eq!(
        text.lines().filter(|l| !l.starts_with('#')).collect::<Vec<_>>(),
        [format!("[chromium] > {ALPHA} > Group > makes a widget")]
    );
    assert!(!text.contains('@'));
    assert_eq!(p.expected, 1);
}

#[test]
fn all_is_every_runnable_test_and_a_pick_that_cannot_run_is_refused() {
    locks!();
    let (d, _home) = (repo(), home());
    let l = the_listing(d.path());
    let plan = |picked: &[String], action| running::plan(d.path(), "qa_alpha", &l, picked, action, BrowserMode::Hidden, "C:/run.list");
    let all = plan(&[], RunAction::All).unwrap();
    assert_eq!(all.expected, 3);
    assert_eq!(
        all.run_list.unwrap().lines().filter(|l| !l.starts_with('#')).collect::<Vec<_>>(),
        [format!("[chromium] > {MIXED}"), format!("[chromium] > {ALPHA}")]
    );
    for title in ["flips a setting", "signs in twice"] {
        let picked = vec![id_of(ALPHA, "makes a widget"), id_of(MIXED, title)];
        assert_eq!(plan(&picked, RunAction::Picked).unwrap_err(), running::NOT_RUNNABLE_PICKED, "{title}");
    }
    assert_eq!(plan(&[], RunAction::Picked).unwrap_err(), NOTHING_PICKED);
    assert!(plan(&["[\"gone\"]".to_string()], RunAction::Picked).unwrap_err().starts_with("1 ticked test is no longer"));
    let empty = listing::build(d.path(), "qa_alpha", &listing_json(&[]));
    for action in [RunAction::All, RunAction::Picked] {
        let e = running::plan(d.path(), "qa_alpha", &empty, &[], action, BrowserMode::Hidden, "C:/run.list").unwrap_err();
        assert_eq!(e, running::NO_TESTS_HERE);
    }
}

#[test]
fn a_title_with_a_delimiter_runs_its_spec_without_the_tests_that_cannot_run() {
    locks!();
    let (d, _home) = (repo(), home());
    let entries = vec![
        entry(MIXED, "goes c > d", CHROMIUM, "m-1"),
        entry(MIXED, "rests", CHROMIUM, "m-2"),
        entry(MIXED, "flips a setting", &["sys-param"], "m-3"),
    ];
    let l = listing::build(d.path(), "qa_alpha", &listing_json(&entries));
    let picked = [id_of(MIXED, "goes c > d")];
    let p = running::plan(d.path(), "qa_alpha", &l, &picked, RunAction::Picked, BrowserMode::Hidden, "C:/run.list").unwrap();
    // `chromium` leaves the settings test out of its own spec line.
    assert_eq!(p.expected, 2);
    assert!(p.run_list.unwrap().ends_with(&format!("\n[chromium] > {MIXED}\n")));
    assert_eq!(p.warnings.len(), 1);
}

fn failed_plan(clone: &Path, env: &str) -> Result<v2_lib::pw_repo::runner::Planned, String> {
    let l = listing::build(clone, env, &listing_json(&made_up()));
    running::plan(clone, env, &l, &[], RunAction::Failed, BrowserMode::Hidden, "C:/run.list")
}

/// The run list's lines of a re-run of failures.
fn failed_lines(clone: &Path, env: &str) -> Vec<String> {
    let text = failed_plan(clone, env).unwrap().run_list.unwrap();
    text.lines().filter(|l| !l.starts_with('#')).map(String::from).collect()
}

#[test]
fn re_run_failures_takes_this_environments_newest_report() {
    locks!();
    let (d, _home) = (repo(), home());
    let r = d.path();
    let folder = reports::folder(r).unwrap();
    let line = |title: &str| format!("[chromium] > {ALPHA} > Group > {title}");
    assert_eq!(failed_plan(r, "qa_alpha").unwrap_err(), NOTHING_FAILED);

    // It fails in A, then in B: each asks for its own.
    let a = report_json(&[(ALPHA, "makes a widget", "chromium", "unexpected"), (MIXED, "lists gadgets", "chromium", "flaky")]);
    keep(&folder, &at(1), "qa_alpha", &a);
    assert_eq!(failed_plan(r, "qa_beta").unwrap_err(), NOTHING_FAILED);
    keep(&folder, &at(2), "qa_beta", &report_json(&[(ALPHA, "removes a widget", "chromium", "unexpected")]));
    assert_eq!(failed_lines(r, "qa_alpha"), [line("makes a widget")]);
    assert_eq!(failed_lines(r, "qa_beta"), [line("removes a widget")]);

    // A run in A leaves B's failures, and what Playwright keeps changes nothing.
    write(r, "test-results/.last-run.json", &json!({"status":"failed","failedTests":["m-1"]}).to_string());
    keep(&folder, &at(3), "qa_alpha", &report_json(&[(ALPHA, "makes a widget", "chromium", "expected")]));
    assert_eq!(failed_lines(r, "qa_beta"), [line("removes a widget")]);
    assert_eq!(failed_plan(r, "qa_alpha").unwrap_err(), NOTHING_FAILED);

    // A newest report whose sign-in failed says so.
    let setup = ("stages/auth.setup.ts", "signs in", "setup", "unexpected");
    keep(&folder, &at(4), "qa_beta", &report_json(&[setup, (ALPHA, "removes a widget", "chromium", "skipped")]));
    assert_eq!(failed_plan(r, "qa_beta").unwrap_err(), running::SETUP_FAILED_LAST);
    assert_eq!(
        running::SETUP_FAILED_LAST,
        "What failed last time was sign-in or another setup step, not a test. Use Run picked instead."
    );
}

/// A newest report whose JSON is gone or cut off says nothing about what
/// failed: a re-run says so rather than going back to an older one, and the
/// tree's marks come from the report before it.
#[test]
fn a_newest_report_that_cannot_be_read_is_not_nothing_failed() {
    locks!();
    let (d, _home) = (repo(), home());
    let r = d.path();
    let folder = reports::folder(r).unwrap();
    let failing = report_json(&[(ALPHA, "makes a widget", "chromium", "unexpected")]);
    keep(&folder, &at(1), "qa_alpha", &failing);
    let marks = || {
        let l = the_listing(r);
        (l.last_report.clone(), find(&l.tests, "makes a widget").last_result)
    };
    for (n, json) in [(2, None), (3, Some(&failing[..failing.len() / 2]))] {
        keep(&folder, &at(n), "qa_alpha", json.unwrap_or("{}"));
        if json.is_none() {
            fs::remove_file(folder.join(format!("{}.json", at(n)))).unwrap();
        }
        assert_eq!(failed_plan(r, "qa_alpha").unwrap_err(), running::REPORT_UNREADABLE, "{n}");
        assert_eq!(marks(), (Some(at(1)), Some(LastResult::Failed)), "{n}");
    }
    assert_eq!(
        running::REPORT_UNREADABLE,
        "The last run's report could not be read, so what failed is not known. Use Run picked instead."
    );
}

#[test]
fn failures_that_can_no_longer_run_are_left_out_and_counted() {
    locks!();
    let (d, _home) = (repo(), home());
    let r = d.path();
    let folder = reports::folder(r).unwrap();
    let gone = (ALPHA, "was removed", "chromium", "unexpected");
    let setting = (MIXED, "flips a setting", "chromium", "unexpected");
    keep(&folder, &at(1), "qa_alpha", &report_json(&[gone, setting, (ALPHA, "makes a widget", "chromium", "unexpected")]));
    let p = failed_plan(r, "qa_alpha").unwrap();
    assert_eq!(p.expected, 1);
    assert_eq!(p.warnings, [running::left_out(2)]);
    keep(&folder, &at(2), "qa_alpha", &report_json(&[gone]));
    assert_eq!(failed_plan(r, "qa_alpha").unwrap_err(), running::NONE_CAN_RUN_AGAIN);
    assert!(running::left_out(1).starts_with("1 test that failed last time"), "{}", running::left_out(1));
    assert!(running::left_out(2).starts_with("2 tests that failed last time"), "{}", running::left_out(2));
}

// ---- Running ------------------------------------------------------------------

#[cfg(windows)]
struct Ran {
    asked: Result<RunStart, String>,
    fake: Fake,
    rx: Receiver<RunEvent>,
}

#[cfg(windows)]
fn run_with(clone: &Path, env: &str, picked: &[String], action: RunAction, mode: BrowserMode, confirm: bool, matched: usize) -> Ran {
    let dry: Vec<Entry> = made_up().into_iter().filter(|e| e.projects == CHROMIUM && e.file.starts_with("specs/")).take(matched).collect();
    // The stages a dry count also lists are not counted.
    let mut with_stages = dry;
    with_stages.push(entry("stages/auth.setup.ts", "signs in", &["setup"], "s-1"));
    let fake = Fake::new(clone, env, &listing_json(&made_up()), &listing_json(&with_stages));
    let (show, rx) = collect();
    let asked = running::run(clone, env, picked, action, mode, confirm, None, &show, &|a, e| fake.launch(a, e));
    Ran { asked, fake, rx }
}

#[cfg(windows)]
fn started(r: &Ran) -> (RunId, String, RepoRun) {
    match &r.asked {
        Ok(RunStart::Started { run, summary, repo_run: Some(repo_run), .. }) => {
            wait_for(&r.rx, *run);
            (*run, summary.clone(), repo_run.clone())
        }
        other => panic!("not started: {other:?}"),
    }
}

#[cfg(windows)]
#[test]
fn a_run_asks_first_then_starts_with_reports_of_its_own() {
    locks!();
    let (d, home) = (repo(), home());
    let r = d.path();
    let one = vec![id_of(ALPHA, "makes a widget")];
    let two = vec![id_of(ALPHA, "makes a widget"), id_of(ALPHA, "removes a widget")];
    let ask = |env: &str, count, shared, debug| Ok(RunStart::ConfirmRun { env: env.to_string(), count, shared, debug, widened: None });
    let before = snapshot(r);

    // The first run in this environment since the app opened.
    let first = run_with(r, "qa_alpha", &one, RunAction::Picked, BrowserMode::Hidden, false, 1);
    assert_eq!(first.asked, ask("qa_alpha", 1, true, false));
    assert!(first.fake.runs().is_empty());
    assert_eq!(first.fake.asked.borrow().len(), 1, "only the listing: no dry count, no run");
    assert!(!home.path().join("pw reports").exists(), "nothing is written before the person says yes");

    let yes = run_with(r, "qa_alpha", &one, RunAction::Picked, BrowserMode::Hidden, true, 1);
    let (_, summary, repo_run) = started(&yes);
    assert_eq!(summary, "1 selected · 1 matched");
    assert_eq!(repo_run.env, "qa_alpha");
    assert!(running::is_run_id(&repo_run.run_id), "{}", repo_run.run_id);

    let folder = reports::folder(r).unwrap();
    let id = &repo_run.run_id;
    assert_eq!(fs::read_to_string(folder.join(format!("{id}.meta.json"))).unwrap(), r#"{"env":"qa_alpha"}"#);
    let (args, extra) = yes.fake.runs().pop().unwrap();
    let list = folder.join(format!("{id}.list"));
    assert!(list.is_absolute() && list.is_file());
    assert_eq!(
        args,
        strings(&[
            "playwright",
            "test",
            "--project=chromium",
            &format!("--test-list={}", list.to_string_lossy()),
            "--reporter=./tests/reporters/run-log.ts,line,html,json",
        ])
    );
    let set = |n: &str, v: OsString| (n.to_string(), v);
    assert_eq!(
        extra,
        vec![
            set("PW_RUN_ID", id.into()),
            set("PLAYWRIGHT_HTML_OPEN", "never".into()),
            set("PLAYWRIGHT_HTML_OUTPUT_DIR", folder.join(id).into()),
            set("PLAYWRIGHT_JSON_OUTPUT_FILE", folder.join(format!("{id}.json")).into()),
        ]
    );
    // The listing and the dry count carry none of them.
    assert!(yes.fake.asked.borrow().iter().filter(|a| a.0.iter().any(|x| x == "--list")).all(|a| a.1.is_empty()));

    // Now it is confirmed: a plain run starts, Run all and a long debug ask.
    started(&run_with(r, "qa_alpha", &one, RunAction::Picked, BrowserMode::Shown, false, 1));
    started(&run_with(r, "qa_alpha", &one, RunAction::Picked, BrowserMode::Debug, false, 1));
    let all = run_with(r, "qa_alpha", &[], RunAction::All, BrowserMode::Hidden, false, 3);
    assert_eq!(all.asked, ask("qa_alpha", 3, true, false));
    let debug = run_with(r, "qa_alpha", &two, RunAction::Picked, BrowserMode::Debug, false, 2);
    assert_eq!(debug.asked, ask("qa_alpha", 2, true, true));
    // Another environment is asked about for itself.
    let beta = run_with(r, "qa_beta", &one, RunAction::Picked, BrowserMode::Hidden, false, 1);
    assert_eq!(beta.asked, ask("qa_beta", 1, false, false));
    started(&run_with(r, "qa_alpha", &[], RunAction::All, BrowserMode::Hidden, true, 3));

    assert_eq!(snapshot(r), before, "TCM wrote nothing in the repo");
}

#[cfg(windows)]
#[test]
fn a_refused_run_starts_nothing_and_leaves_the_environment_unconfirmed() {
    locks!();
    let (d, _home) = (repo(), home());
    let r = d.path();
    let two = vec![id_of(ALPHA, "makes a widget"), id_of(ALPHA, "removes a widget")];
    let short = run_with(r, "qa_alpha", &two, RunAction::Picked, BrowserMode::Hidden, true, 1);
    assert_eq!(short.asked, Err(v2_lib::pw_repo::runner::explain_mismatch(2, 1)));
    assert!(short.fake.runs().is_empty());
    let folder = reports::folder(r).unwrap();
    assert_eq!(fs::read_dir(&folder).map(|d| d.count()).unwrap_or(0), 0, "a refused run leaves nothing");
    let next = run_with(r, "qa_alpha", &two, RunAction::Picked, BrowserMode::Hidden, false, 2);
    assert!(matches!(next.asked, Ok(RunStart::ConfirmRun { .. })), "{:?}", next.asked);
}

#[cfg(windows)]
#[test]
fn a_run_that_cannot_start_leaves_no_note_and_stays_unconfirmed() {
    locks!();
    let (d, _home) = (repo(), home());
    let r = d.path();
    let list = listing_json(&made_up());
    let dry = listing_json(&made_up()[..1]);
    let mut fake = Fake::new(r, "qa_alpha", &list, &dry);
    fake.broken_run = true;
    let (show, _rx) = collect();
    let one = [id_of(ALPHA, "makes a widget")];
    let asked = running::run(r, "qa_alpha", &one, RunAction::Picked, BrowserMode::Hidden, true, None, &show, &|a, e| fake.launch(a, e));
    assert_eq!(asked, Err(v2_lib::pw_repo::process::COULD_NOT_START.to_string()));
    assert_eq!(fake.runs().len(), 1, "the dry count passed and the start was tried");
    assert_eq!(fs::read_dir(reports::folder(r).unwrap()).unwrap().count(), 0, "no note and no run list are left");
    let next = run_with(r, "qa_alpha", &one, RunAction::Picked, BrowserMode::Hidden, false, 1);
    assert!(matches!(next.asked, Ok(RunStart::ConfirmRun { .. })), "{:?}", next.asked);
}

#[cfg(windows)]
#[test]
fn each_run_has_its_own_list_and_old_runs_are_trimmed_when_one_starts() {
    locks!();
    let (d, _home) = (repo(), home());
    let r = d.path();
    let folder = reports::folder(r).unwrap();
    for n in 1..=22 {
        keep(&folder, &at(n), "qa_alpha", "{}");
        write(&folder, &format!("{}.list", at(n)), "old");
    }
    let run = |title: &str| {
        let ran = run_with(r, "qa_alpha", &[id_of(ALPHA, title)], RunAction::Picked, BrowserMode::Hidden, true, 1);
        let (_, _, repo_run) = started(&ran);
        let path = folder.join(format!("{}.list", repo_run.run_id));
        assert!(ran.fake.runs()[0].0.contains(&format!("--test-list={}", path.to_string_lossy())));
        (path, ran)
    };
    let (first, _a) = run("makes a widget");
    let text = fs::read_to_string(&first).unwrap();
    // The first run started: every older report past the newest 19 went.
    assert!(!folder.join(at(1)).exists() && !folder.join(format!("{}.list", at(3))).exists());
    assert!(folder.join(at(4)).is_dir() && folder.join(format!("{}.list", at(4))).is_file());
    let (second, _b) = run("removes a widget");
    assert_ne!(first, second);
    assert!(fs::read_to_string(&second).unwrap().contains("removes a widget"));
    // The fake run left no report, so the first run's files went at the second.
    assert!(!first.exists(), "{text}");
}

#[cfg(windows)]
#[test]
fn an_environment_that_cannot_be_used_runs_nothing() {
    locks!();
    let (d, _home) = (repo(), home());
    let r = d.path();
    for env in ["", "qa_gone"] {
        let ran = run_with(r, env, &[], RunAction::All, BrowserMode::Hidden, true, 3);
        let want = if env.is_empty() { environments::NONE_CHOSEN } else { environments::UNKNOWN };
        assert_eq!(ran.asked, Err(want.to_string()));
        assert!(ran.fake.asked.borrow().is_empty());
    }
}

#[cfg(windows)]
#[test]
fn list_preview_and_reports_write_nothing_in_the_repo() {
    locks!();
    let (d, home) = (repo(), home());
    let r = d.path();
    let before = snapshot(r);
    let list = listing_json(&made_up());
    let fake = Fake::new(r, "qa_alpha", &list, &list);
    let (show, _rx) = collect();
    listing::list(r, "qa_alpha", false, None, &show, &|a, e| fake.launch(a, e)).unwrap();
    let p = running::preview(r, "qa_alpha", &[], RunAction::All, BrowserMode::Hidden, None, &show, &|a, e| fake.launch(a, e)).unwrap();
    assert_eq!(p.expected, 3);
    assert!(p.command.starts_with("npx playwright test --project=chromium "), "{}", p.command);
    assert!(p.run_list.unwrap().contains("[chromium] > "));
    assert!(reports::list(r).is_empty());
    assert_eq!(snapshot(r), before);
    assert!(!home.path().join("pw reports").exists(), "a preview writes nothing at all");
}

// ---- Run ids and the clean-up command -----------------------------------------

#[test]
fn run_ids_are_in_the_repos_format() {
    let at = chrono::DateTime::parse_from_rfc3339("2026-03-04T05:06:07.999+02:00").unwrap().with_timezone(&chrono::Utc);
    let id = running::new_run_id(at);
    assert!(id.starts_with("20260304T030607Z-") && id.len() == 23, "{id}");
    assert!(running::is_run_id(&id));
    assert!(running::is_run_id("20260101T000000Z-0a9f3c"));
    for bad in [
        "",
        "20260101T000000Z",
        "20260101T000000Z-0A9F3C",
        "20260101T000000Z-0a9f3",
        "20260101T000000Z-0a9f3c0",
        "20260101T000000Z-0a9f3g",
        "20260101 000000Z-0a9f3c",
        "2026010aT000000Z-0a9f3c",
        "20260101T000000Z_0a9f3c",
        "20260101T000000Z-0a9f3c.json",
        "..\\20260101T000000Z-0a9f3c",
        "20260101T000000Z-0a9f\u{e9}",
    ] {
        assert!(!running::is_run_id(bad), "{bad}");
    }
}

#[test]
fn the_clean_up_command_names_the_run_and_refuses_anything_else() {
    let _m = crate::serial::modules();
    // As a test build starts it: the tab's module is on.
    if !v2_lib::modules::on(Module::Playwright) {
        v2_lib::modules::set(Module::Playwright, true).unwrap();
    }
    let run = RepoRun { run_id: "20260101T000000Z-abc123".into(), env: "qa_alpha".into() };
    let want = "node scripts/setup/cleanup.mjs remove --run 20260101T000000Z-abc123 --apply --env qa_alpha";
    assert_eq!(running::cleanup_command(&run), want);
    assert_eq!(pw_cleanup_command(run.run_id.clone(), run.env.clone()), Ok(want.to_string()));
    for (id, env) in [
        ("20260101T000000Z-abc123 & del", "qa_alpha"),
        ("", "qa_alpha"),
        ("20260101T000000Z-abc123", "qa alpha"),
        ("20260101T000000Z-abc123", "qa_alpha;x"),
        ("20260101T000000Z-abc123", ""),
    ] {
        assert_eq!(pw_cleanup_command(id.into(), env.into()), Err(running::NOT_A_RUN.to_string()), "{id} {env}");
    }
}

// ---- Reports ------------------------------------------------------------------

/// The `n`th run id of a made-up day.
fn at(n: u32) -> String {
    format!("20260101T0000{n:02}Z-0000{n:02}")
}

fn report_json(tests: &[(&str, &str, &str, &str)]) -> String {
    let suites: Vec<Value> = tests
        .iter()
        .map(|(file, title, project, status)| {
            let spec = json!({"title": title, "file": file, "line": 1, "tests": [{"projectName": project, "status": status}]});
            json!({"title": file, "file": file, "specs": [], "suites": [{"title": "Group", "specs": [spec]}]})
        })
        .collect();
    json!({"suites": suites, "stats": {"expected": 9, "unexpected": 9, "duration": 1234.6}}).to_string()
}

fn keep(folder: &Path, id: &str, env: &str, json: &str) {
    write(folder, &format!("{id}/index.html"), "<html></html>");
    write(folder, &format!("{id}.json"), json);
    write(folder, &format!("{id}.meta.json"), &json!({"env": env}).to_string());
}

#[test]
fn a_reports_numbers_count_the_specs_only() {
    locks!();
    let (d, _home) = (repo(), home());
    let r = d.path();
    let folder = reports::folder(r).unwrap();
    let setup = ("stages/auth.setup.ts", "signs in", "setup", "unexpected");
    let cleanup = ("stages/cleanup.teardown.ts", "cleans up", "cleanup", "unexpected");
    keep(
        &folder,
        "20260101T000001Z-000001",
        "qa_alpha",
        &report_json(&[
            ("stages/auth.setup.ts", "signs in", "setup", "expected"),
            (ALPHA, "makes a widget", "chromium", "expected"),
            (ALPHA, "removes a widget", "chromium", "unexpected"),
            (MIXED, "lists gadgets", "chromium", "flaky"),
            (MIXED, "other gadgets", "chromium", "skipped"),
            cleanup,
        ]),
    );
    keep(&folder, "20260101T000002Z-000002", "qa_beta", &report_json(&[setup, (ALPHA, "makes a widget", "chromium", "skipped")]));
    keep(&folder, "20260101T000003Z-000003", "qa_beta", &report_json(&[setup, (ALPHA, "makes a widget", "chromium", "expected")]));
    keep(&folder, "20260101T000004Z-000004", "bad env", &report_json(&[cleanup, (ALPHA, "makes a widget", "chromium", "skipped")]));
    // A stopped run: no report.
    write(&folder, "20260101T000005Z-000005.meta.json", r#"{"env":"qa_alpha"}"#);
    // Not a run's name.
    write(&folder, "latest/index.html", "<html></html>");

    let stats = |passed, failed, flaky, skipped, setup_failed| {
        Some(ReportStats { passed, failed, flaky, skipped, duration_ms: 1234, setup_failed })
    };
    let report = |id: &str, env: Option<&str>, stats| PwReport { run_id: id.to_string(), env: env.map(String::from), stats };
    assert_eq!(
        reports::list(r),
        vec![
            report("20260101T000004Z-000004", None, stats(0, 0, 0, 1, false)),
            report("20260101T000003Z-000003", Some("qa_beta"), stats(1, 0, 0, 0, false)),
            report("20260101T000002Z-000002", Some("qa_beta"), stats(0, 0, 0, 1, true)),
            report("20260101T000001Z-000001", Some("qa_alpha"), stats(1, 1, 1, 1, false)),
        ]
    );

    // Last results come from the newest report of the same environment.
    let result = |env: &str, title: &str| {
        let l = listing::build(r, env, &listing_json(&made_up()));
        (l.last_report.clone(), find(&l.tests, title).last_result)
    };
    assert_eq!(result("qa_alpha", "removes a widget"), (Some("20260101T000001Z-000001".into()), Some(LastResult::Failed)));
    assert_eq!(result("qa_beta", "makes a widget"), (Some("20260101T000003Z-000003".into()), Some(LastResult::Passed)));
    assert_eq!(result("qa_beta", "removes a widget").1, None);

    // A newer report whose sign-in failed hides nothing.
    keep(&folder, &at(6), "qa_alpha", &report_json(&[setup, (ALPHA, "removes a widget", "chromium", "skipped")]));
    assert_eq!(result("qa_alpha", "removes a widget"), (Some("20260101T000001Z-000001".into()), Some(LastResult::Failed)));

    let index = reports::report_index(r, "20260101T000001Z-000001").unwrap();
    assert!(index.ends_with("20260101T000001Z-000001/index.html") && index.is_file());
    for bad in ["20260101T000005Z-000005", "latest", "..", "", "20260101T000001Z-000001/../latest"] {
        assert_eq!(reports::report_index(r, bad), Err(reports::NOT_KEPT.to_string()), "{bad}");
    }
}

#[cfg(windows)]
fn junction(link: &Path, target: &Path) {
    let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(link).arg(target).output().unwrap();
    assert!(made.status.success(), "the junction was not made");
}

#[cfg(windows)]
#[test]
fn only_the_newest_reports_are_kept_and_nothing_else_is_removed() {
    locks!();
    let (d, home) = (repo(), home());
    let folder = reports::folder(d.path()).unwrap();
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "keep.txt", "mine");
    write(outside.path(), "index.html", "mine");
    let id = |n: u32| format!("20260101T0000{n:02}Z-0000{n:02}");
    for n in 1..=22 {
        keep(&folder, &id(n), "qa_alpha", "{}");
    }
    // A run that was stopped, and the one starting now.
    write(&folder, &format!("{}.meta.json", id(30)), "{}");
    let now = id(40);
    write(&folder, &format!("{now}.meta.json"), "{}");
    // Old runs that are links out of the folder.
    junction(&folder.join(id(0)), outside.path());
    // Not run ids.
    for other in ["run.list", "notes.txt", "20260101T000000Z-zzzzzz.json", "latest/index.html"] {
        write(&folder, other, "x");
    }

    assert_eq!(reports::KEPT, 20);
    reports::trim(&folder, &now);

    let mut names: Vec<String> = fs::read_dir(&folder).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
    names.sort();
    let mut want: Vec<String> = (4..=22).flat_map(|n| [id(n), format!("{}.json", id(n)), format!("{}.meta.json", id(n))]).collect();
    want.push(format!("{now}.meta.json"));
    want.extend(["run.list", "notes.txt", "20260101T000000Z-zzzzzz.json", "latest"].map(String::from));
    want.sort();
    assert_eq!(names, want);
    assert!(outside.path().join("keep.txt").is_file() && outside.path().join("index.html").is_file(), "a link was followed");

    // A folder that is itself a link is left alone.
    let linked = home.path().join("linked");
    let elsewhere = tempfile::tempdir().unwrap();
    for n in 1..=22 {
        keep(elsewhere.path(), &id(n), "qa_alpha", "{}");
    }
    junction(&linked, elsewhere.path());
    reports::trim(&linked, &now);
    assert_eq!(fs::read_dir(elsewhere.path()).unwrap().count(), 66);
    fs::remove_dir(&linked).unwrap();
}

// ---- A pick that widens ----------------------------------------------------------

/// The made-up listing with one test whose title no run list can name.
fn with_a_marked_title() -> Vec<Entry> {
    let mut all = made_up();
    all.push(entry(ALPHA, "sets a > b", CHROMIUM, "a-3"));
    all
}

#[cfg(windows)]
#[test]
fn a_widened_pick_or_re_run_asks_every_time_and_says_why() {
    locks!();
    let (d, _home) = (repo(), home());
    let r = d.path();
    let go = |picked: &[String], action, confirm, matched: usize| {
        let all = with_a_marked_title();
        let dry: Vec<Entry> = with_a_marked_title().into_iter().filter(|e| e.projects == CHROMIUM && e.file == ALPHA).take(matched).collect();
        let fake = Fake::new(r, "qa_alpha", &listing_json(&all), &listing_json(&dry));
        let (show, rx) = collect();
        let asked = running::run(r, "qa_alpha", picked, action, BrowserMode::Hidden, confirm, None, &show, &|a, e| fake.launch(a, e));
        Ran { asked, fake, rx }
    };
    let plain = [id_of(ALPHA, "makes a widget")];
    let marked = [id_of(ALPHA, "sets a > b")];
    let asks = |picked: u32, reason: &str| {
        Ok(RunStart::ConfirmRun {
            env: "qa_alpha".to_string(),
            count: 3,
            shared: true,
            debug: false,
            widened: Some(Widened { picked, reason: reason.to_string() }),
        })
    };
    let pick_asks = asks(1, "a picked title contains > and Playwright can only run its whole file");

    // The environment is confirmed by a plain pick.
    started(&go(&plain, RunAction::Picked, true, 1));
    started(&go(&plain, RunAction::Picked, false, 1));

    let first = go(&marked, RunAction::Picked, false, 3);
    assert_eq!(first.asked, pick_asks);
    assert!(first.fake.runs().is_empty());
    started(&go(&marked, RunAction::Picked, true, 3));
    // That yes was for that run only.
    assert_eq!(go(&marked, RunAction::Picked, false, 3).asked, pick_asks);
    // A pick that runs what was picked still does not ask.
    started(&go(&plain, RunAction::Picked, false, 1));

    // Re-running a failure widens the same way.
    keep(&reports::folder(r).unwrap(), "20990101T000000Z-abcdef", "qa_alpha", &report_json(&[(ALPHA, "sets a > b", "chromium", "unexpected")]));
    let failed = go(&[], RunAction::Failed, false, 3);
    assert_eq!(failed.asked, asks(1, "a failed test's title contains > and Playwright can only run its whole file"));
    assert!(failed.fake.runs().is_empty());

    // Preview says it too.
    let all = listing_json(&with_a_marked_title());
    let fake = Fake::new(r, "qa_alpha", &all, &all);
    let preview = |picked: &[String]| {
        let (show, _rx) = collect();
        running::preview(r, "qa_alpha", picked, RunAction::Picked, BrowserMode::Hidden, None, &show, &|a, e| fake.launch(a, e)).unwrap().widened
    };
    assert_eq!(preview(&marked).map(|w| w.picked), Some(1));
    assert_eq!(preview(&plain), None);
    // A whole file picked runs no more than was picked, marked title or not.
    let whole = [id_of(ALPHA, "makes a widget"), id_of(ALPHA, "removes a widget"), id_of(ALPHA, "sets a > b")];
    assert_eq!(preview(&whole), None);
}
