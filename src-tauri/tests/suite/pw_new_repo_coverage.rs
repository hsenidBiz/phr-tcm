//! The new repo's overview, specs look and coverage (`pw_repo::new_repo::{
//! overview, coverage}`). Every repo, id, title and name here is made up.
//!
//! Playwright never runs here: a listing goes through a real
//! `Launch::new_repo` whose node is cmd.exe typing a saved listing.
//!
//! LOCKS: `held_browsers` then `pw_repo`, for every test that lists (one run
//! slot and one kept listing per process) or sets the reports folder.

use std::cell::RefCell;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use v2_lib::cache::{keys, Store};
use v2_lib::pw_repo::new_repo::coverage::{self, CaseStatus, CaseTest, Coverage, CoverageCase, InEnvironment};
use v2_lib::pw_repo::new_repo::{environments, listing, overview};
use v2_lib::pw_repo::process::{self, Launch, Program, Resolved, RunEvent, Sink};
use v2_lib::pw_repo::runner::LIST_STOPPED;
use v2_lib::pw_repo::specs_status;
use v2_lib::pw_repo::structure::HealthIssue;

use crate::pw_new_repo_run::{cmd, collect, entry, home, listing_json, repo, write, Entry};

const HERE: &str = "specs/sl/admin/area-one/widgets.spec.ts";
const THERE: &str = "specs/ph/self/area-two/gadgets.spec.ts";
const MAP: &str = "test-cases/coverage-map.json";

macro_rules! locks {
    () => {
        let _h = crate::serial::held_browsers();
        let _g = crate::serial::pw_repo();
    };
}

/// A test with no environment asked.
fn test_of(file: &str, title: &str) -> CaseTest {
    CaseTest { file: file.to_string(), title: title.to_string(), here: None }
}

/// A test and where it is.
fn at(file: &str, title: &str, here: InEnvironment) -> CaseTest {
    CaseTest { here: Some(here), ..test_of(file, title) }
}

/// A test as the map records it: its file under the repo's root.
fn recorded(file: &str, title: &str) -> Value {
    json!({"file": format!("tests/{file}"), "title": title})
}

fn case(status: &str, title: &str, tests: Vec<Value>) -> Value {
    json!({"moduleFile": "sl/admin/area-one/widgets.json", "title": title, "status": status, "reasons": [], "tests": tests, "recordedAgainst": null})
}

fn map(cases: Value, untracked: Value) -> String {
    json!({"schemaVersion": 1, "summary": {}, "cases": cases, "untracked": untracked}).to_string()
}

fn tagged(file: &'static str, title: &'static str, tags: &'static [&'static str], project: &'static [&'static str]) -> Entry {
    Entry { tags, ..entry(file, title, project, "x") }
}

const CHROMIUM: &[&str] = &["chromium"];
const SETTINGS: &[&str] = &["sys-param"];

/// Types `here` for the environment's listing and `every` for the one of
/// every release.
struct Fake {
    clone: PathBuf,
    env: String,
    dir: tempfile::TempDir,
    /// The variables of each start, with its arguments.
    asked: RefCell<Vec<(Vec<String>, Vec<(String, OsString)>)>>,
}

impl Fake {
    fn new(clone: &Path, env: &str, here: &[Entry], every: &[Entry]) -> Fake {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("here.json"), listing_json(here).to_string()).unwrap();
        fs::write(dir.path().join("every.json"), listing_json(every).to_string()).unwrap();
        Fake { clone: clone.to_path_buf(), env: env.to_string(), dir, asked: RefCell::new(vec![]) }
    }

    fn launch(&self, args: &[String], extra: Vec<(String, OsString)>) -> Result<Launch, String> {
        self.asked.borrow_mut().push((args.to_vec(), extra.clone()));
        let name = if extra.is_empty() { "here.json" } else { "every.json" };
        let words: Vec<OsString> = vec!["/D".into(), "/C".into(), "type".into(), self.dir.path().join(name).into(), "&rem".into()];
        Launch::new_repo(&self.clone, &self.env, args, extra, move |_: Program| Some(Resolved { exe: cmd(), lead: words }))
    }

    fn starts(&self) -> usize {
        self.asked.borrow().len()
    }

    fn read(&self) -> Result<Coverage, String> {
        self.read_as(false)
    }

    fn read_as(&self, refresh: bool) -> Result<Coverage, String> {
        let (show, _rx) = collect();
        coverage::read(&self.clone, Some(&self.env), refresh, None, &show, &|a, e| self.launch(a, e))
    }

    /// What one of the two listings answers from now on.
    fn answers(&self, file: &str, listing: &Value) {
        fs::write(self.dir.path().join(file), listing.to_string()).unwrap();
    }
}

/// The record alone: any start is a failure of the test.
fn record_of(clone: &Path) -> Result<Coverage, String> {
    let (show, _rx) = collect();
    coverage::read(clone, None, false, None, &show, &|_, _| panic!("nothing is started without an environment"))
}

fn case_of<'a>(cases: &'a [CoverageCase], id: i32) -> &'a CoverageCase {
    cases.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("no case {id}"))
}

fn ids(cases: &[CoverageCase]) -> Vec<i32> {
    cases.iter().map(|c| c.id).collect()
}

// ---- The record alone -----------------------------------------------------

#[test]
fn the_record_alone_is_read_with_nothing_started() {
    let d = repo();
    let blocked = json!({"moduleFile": "ph/self/area-two/deeper/gadgets.json", "title": "Blocked one", "status": "Not automated",
        "tests": [], "dev": {"blockedReason": "waits for a made-up thing", "status": "Blocked"}});
    let automated_with_reason = {
        let mut c = case("Automated", "Done one", vec![recorded(HERE, "makes a widget")]);
        c["dev"] = json!({"blockedReason": "old reason"});
        c
    };
    write(d.path(), MAP, &map(
        json!({"100": automated_with_reason, "9": blocked, "20": case("Stale", "Changed one", vec![recorded(HERE, "b")]),
               "30": case("Not automated", "Plain one", vec![])}),
        json!([{"caseId": 500, "file": format!("tests/{THERE}"), "title": "first title"},
               {"caseId": 500, "file": format!("tests/{HERE}"), "title": "second title"},
               {"caseId": 500, "file": format!("tests/{THERE}"), "title": "first title"}]),
    ));
    let c = record_of(d.path()).unwrap();
    assert!(!c.listed);
    assert_eq!(c.skipped, 0);
    let (show, _rx) = collect();
    let empty = coverage::read(d.path(), Some(""), true, None, &show, &|_, _| panic!("an empty name is no environment"));
    assert_eq!(empty, Ok(c.clone()));
    assert_eq!(ids(&c.cases), [9, 20, 30, 100], "by number");
    let done = case_of(&c.cases, 100);
    assert_eq!((done.status, done.title.as_str(), done.here, done.out_of_date), (CaseStatus::Automated, "Done one", None, false));
    assert_eq!(done.module, ["sl", "admin", "area-one"]);
    assert_eq!(done.tests, [test_of(HERE, "makes a widget")], "named as the Runner's tree names files");
    assert_eq!(done.blocked_reason, "", "only a case with no test has one");
    let blocked = case_of(&c.cases, 9);
    assert_eq!((blocked.status, blocked.blocked_reason.as_str()), (CaseStatus::NotAutomated, "waits for a made-up thing"));
    assert_eq!(blocked.module, ["ph", "self", "area-two", "deeper"]);
    assert_eq!(case_of(&c.cases, 20).status, CaseStatus::ChangedSince);
    assert_eq!(case_of(&c.cases, 30).blocked_reason, "");

    assert_eq!(ids(&c.unrecorded), [500]);
    let u = &c.unrecorded[0];
    assert_eq!((u.title.as_str(), u.status, u.here, u.out_of_date), ("first title", CaseStatus::Automated, None, false));
    assert_eq!(u.tests, [test_of(THERE, "first title"), test_of(HERE, "second title")]);
}

#[test]
fn a_map_that_cannot_be_read_is_named() {
    let d = repo();
    let r = d.path();
    let refused = || record_of(r).unwrap_err();
    for text in ["", "{", "[1,2]", "\"text\"", r#"{"schemaVersion":1}"#, r#"{"schemaVersion":1,"cases":[]}"#,
                 r#"{"schemaVersion":1,"cases":{},"untracked":{}}"#] {
        write(r, MAP, text);
        assert_eq!(refused(), coverage::MAP_UNREADABLE, "{text}");
    }
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    write(r, MAP, &deep);
    assert_eq!(refused(), coverage::MAP_UNREADABLE);
    for version in [r#""schemaVersion":2,"#, r#""schemaVersion":"1","#, ""] {
        write(r, MAP, &format!(r#"{{{version}"cases":{{}}}}"#));
        assert_eq!(refused(), coverage::MAP_NEWER, "{version}");
    }
    write(r, MAP, &" ".repeat(coverage::MAP_LIMIT as usize + 1));
    assert_eq!(refused(), coverage::MAP_TOO_LARGE);
    fs::remove_file(r.join(MAP)).unwrap();
    assert_eq!(refused(), coverage::MAP_MISSING);
    for sentence in [coverage::MAP_UNREADABLE, coverage::MAP_NEWER, coverage::MAP_TOO_LARGE, coverage::MAP_MISSING] {
        // The branch's name has a slash and is no path.
        let rest = sentence.replace("framework/restructure", "");
        assert!(sentence.contains("coverage-map.json") && !rest.contains(['/', '\\']), "{sentence}");
    }
    assert!(coverage::MAP_NEWER.contains("Update TCM"));
    assert!(coverage::MAP_MISSING.contains("framework/restructure"));
}

#[test]
fn entries_of_odd_shapes_are_skipped_and_counted_in_the_log() {
    let _log = crate::serial::log_tail();
    let d = repo();
    let ok = case("Automated", "Kept", vec![recorded(HERE, "a"), json!("not a test"), json!({"file": 3, "title": "x"})]);
    let text = map(
        json!({
            "1": ok, "01": case("Automated", "A second of the same number", vec![]),
            "2": "text", "3": null, "4": case("Finished", "Unknown status", vec![]),
            "five": case("Automated", "Not a number", vec![]),
            "-6": case("Automated", "Negative", vec![]),
            "99999999999": case("Automated", "Too large a number", vec![]),
            "7": {"title": "No module", "status": "Automated", "tests": []},
            "8": {"moduleFile": "sl/a.json", "title": 8, "status": "Automated", "tests": []},
            "9": {"moduleFile": "sl/a.json", "title": "No tests", "status": "Automated", "tests": {}},
            "10": {"moduleFile": "sl/a.json", "title": "Odd reason", "status": "Not automated", "tests": [], "dev": {"blockedReason": 5}},
        }),
        json!(["text", {"caseId": "12", "file": "a", "title": "b"}, {"caseId": 13, "title": "no file"}, {"caseId": 14, "file": "tests/specs/a.spec.ts", "title": "kept"}]),
    );
    // A leading byte order mark is not a fault.
    write(d.path(), MAP, &format!("\u{feff}{text}"));
    let c = record_of(d.path()).unwrap();
    // Of two keys with one number, the first in the file is kept.
    assert_eq!(ids(&c.cases), [1, 10]);
    // Two bad tests of case 1, ten bad cases, three bad untracked entries.
    assert_eq!(c.skipped, 15);
    assert_eq!(case_of(&c.cases, 10).blocked_reason, "");
    assert_eq!(ids(&c.unrecorded), [14]);
    let log: Vec<String> = v2_lib::applog::recent(500).into_iter().map(|l| l.message).collect();
    let log = log.join("\n");
    assert!(log.contains("entries of coverage-map.json were skipped"), "{log}");
    for secret in ["Unknown status", "No module", "A second of the same number", "Odd reason"] {
        assert!(!log.contains(secret), "no title is logged: {secret}");
    }
}

#[test]
fn a_very_large_map_is_read() {
    let d = repo();
    let cases: serde_json::Map<String, Value> = (1..=20_000)
        .map(|i| (i.to_string(), case("Automated", &format!("Made up case {i} {}", "x".repeat(200)), vec![recorded(HERE, "a")])))
        .collect();
    write(d.path(), MAP, &map(Value::Object(cases), json!([])));
    assert_eq!(record_of(d.path()).unwrap().cases.len(), 20_000);
}

// ---- With an environment ----------------------------------------------------

#[test]
fn one_listing_answers_when_every_recorded_test_is_listed() {
    locks!();
    let (d, _home) = (repo(), home());
    write(d.path(), MAP, &map(
        json!({"12": case("Automated", "Runs", vec![recorded(HERE, "makes a widget")]),
               "30": case("Automated", "Setting", vec![recorded(THERE, "flips a setting")]),
               "40": case("Stale", "Changed", vec![recorded(HERE, "makes a widget")]),
               "50": case("Not automated", "Has none", vec![]),
               "60": case("Not automated", "Has one after all", vec![])}),
        json!([{"caseId": 70, "file": format!("tests/{HERE}"), "title": "makes a widget"}]),
    ));
    let here = [
        tagged(HERE, "makes a widget", &["tc-12", "tc-40", "tc-70"], CHROMIUM),
        tagged(THERE, "flips a setting", &["sys-param", "tc-30"], SETTINGS),
        tagged(THERE, "a new one", &["tc-60", "tc-80"], CHROMIUM),
    ];
    let fake = Fake::new(d.path(), "qa_alpha", &here, &[]);
    let c = fake.read().unwrap();
    assert_eq!(fake.starts(), 1, "nothing recorded is missing, so no second listing");
    assert!(fake.asked.borrow()[0].1.is_empty());
    assert!(c.listed);
    let of = |id| {
        let c = case_of(&c.cases, id);
        (c.here, c.out_of_date)
    };
    assert_eq!(of(12), (Some(InEnvironment::Yes), false));
    assert_eq!(of(30), (Some(InEnvironment::SettingsTest), false));
    assert_eq!(of(40), (Some(InEnvironment::Yes), false));
    assert_eq!(of(50), (Some(InEnvironment::Missing), false), "a case with no test is not out of date");
    assert_eq!(of(60), (Some(InEnvironment::Yes), true));
    assert_eq!(case_of(&c.cases, 60).tests, [at(THERE, "a new one", InEnvironment::Yes)]);
    assert_eq!(case_of(&c.cases, 12).tests, [at(HERE, "makes a widget", InEnvironment::Yes)], "the record's tests");
    assert_eq!(case_of(&c.cases, 30).tests, [at(THERE, "flips a setting", InEnvironment::SettingsTest)]);
    // Unrecorded, once each: the map's untracked and the listing's.
    assert_eq!(ids(&c.unrecorded), [70, 80]);
    assert_eq!(c.unrecorded[0].tests, [at(HERE, "makes a widget", InEnvironment::Yes)], "the same test in both is one");
    assert_eq!((c.unrecorded[0].here, c.unrecorded[0].out_of_date), (Some(InEnvironment::Yes), false));
    assert_eq!(c.unrecorded[1].title, "a new one");
}

#[test]
fn a_recorded_test_that_is_not_listed_is_looked_for_in_every_release() {
    locks!();
    let (d, _home) = (repo(), home());
    write(d.path(), MAP, &map(
        json!({"12": case("Automated", "Runs", vec![recorded(HERE, "makes a widget")]),
               "13": case("Automated", "Another release", vec![recorded(THERE, "later")]),
               "14": case("Stale", "Gone", vec![recorded(THERE, "removed")]),
               "15": case("Not automated", "Has none", vec![])}),
        json!([]),
    ));
    let here = [tagged(HERE, "makes a widget", &["tc-12"], CHROMIUM)];
    let every = [
        tagged(HERE, "makes a widget", &["tc-12"], CHROMIUM),
        tagged(THERE, "later", &["tc-13", "tc-15"], CHROMIUM),
    ];
    let fake = Fake::new(d.path(), "qa_alpha", &here, &every);
    let c = fake.read().unwrap();
    assert_eq!(fake.starts(), 2);
    let asked = fake.asked.borrow().clone();
    assert_eq!(asked[1].0, asked[0].0, "the same listing");
    assert_eq!(asked[1].1, vec![("RELEASE".to_string(), OsString::from("all"))]);
    let of = |id| {
        let c = case_of(&c.cases, id);
        (c.here, c.out_of_date)
    };
    assert_eq!(of(12), (Some(InEnvironment::Yes), false));
    assert_eq!(of(13), (Some(InEnvironment::OtherRelease), false));
    assert_eq!(of(14), (Some(InEnvironment::Missing), true));
    assert_eq!(of(15), (Some(InEnvironment::Missing), false), "a case recorded with no test is not asked about there");
    assert_eq!(case_of(&c.cases, 13).tests, [at(THERE, "later", InEnvironment::OtherRelease)]);
    assert!(c.unrecorded.is_empty(), "only the environment's listing adds cases");

    // Both listings are kept: asking again starts nothing.
    assert_eq!(fake.read().unwrap(), c);
    assert_eq!(fake.starts(), 2);
}

#[test]
fn the_listing_of_every_release_is_evicted_with_the_clone_only() {
    let store = Store::open(None);
    let kept = |k: &str| store.get::<u32>(k).is_some();
    let all = [
        keys::pw_new_list("C:/new", "qa_alpha"),
        keys::pw_new_list_all("C:/new", "qa_alpha"),
        keys::pw_new_list("C:/new", "qa_beta"),
        keys::pw_new_list_all("C:/new", "qa_beta"),
    ];
    for k in &all {
        store.put(k, &1u32);
    }
    assert!(all.iter().all(|k| kept(k)), "one clone keeps every environment's");
    assert!(all.iter().collect::<std::collections::HashSet<_>>().len() == 4);
    // The marker is in the environment's part, so the clone's is all that is
    // left of the last separator.
    let marked = keys::pw_new_list_all("C:/new", "qa_alpha");
    let env = marked.rsplit_once('\u{1f}').unwrap().1;
    assert!(env.contains(':'), "{env}");
    store.put(&keys::pw_new_list_all("C:/other", "qa_alpha"), &1u32);
    assert!(all.iter().all(|k| !kept(k)), "another clone's replaces them all");
}

#[test]
fn tests_that_do_not_load_are_a_failure_not_an_empty_answer() {
    locks!();
    let (d, _home) = (repo(), home());
    write(d.path(), MAP, &map(json!({"12": case("Automated", "Runs", vec![recorded(HERE, "a")])}), json!([])));
    let fake = Fake::new(d.path(), "qa_alpha", &[], &[]);
    let broken = json!({"suites": [], "errors": [{"message": "two tests have one title"}]});
    fs::write(fake.dir.path().join("here.json"), broken.to_string()).unwrap();
    assert_eq!(fake.read().unwrap_err(), coverage::NOT_LOADED);
    assert!(coverage::NOT_LOADED.ends_with("is not known. Refresh to try again."));
    // Tests beside the errors change nothing: what is missing is not known.
    let mut some = listing_json(&[tagged(HERE, "a", &["tc-12"], CHROMIUM)]);
    some["errors"] = json!([{"message": "a file does not compile"}]);
    fake.answers("here.json", &some);
    assert_eq!(fake.read_as(true).unwrap_err(), coverage::NOT_LOADED);
}

#[test]
fn an_environment_that_is_not_ready_is_refused_before_anything_starts() {
    let d = repo();
    write(d.path(), MAP, &map(json!({}), json!([])));
    let fake = Fake::new(d.path(), "qa_gamma", &[], &[]);
    assert_eq!(fake.read().unwrap_err(), environments::UNKNOWN);
    assert_eq!(fake.starts(), 0);
}

// ---- The overview -------------------------------------------------------------

#[test]
fn the_overview_counts_specs_by_module_and_says_what_is_missing() {
    let d = repo();
    let r = d.path();
    write(r, "tests/specs/sl/admin/area-one/deeper/more.spec.ts", "//");
    write(r, "tests/specs/sl/loose.spec.ts", "//");
    write(r, "tests/specs/sl/admin/area-one/helper.ts", "//");
    let o = overview::read(r, "qa_alpha", true).unwrap();
    let modules: Vec<(Vec<String>, u32)> = o.modules.iter().map(|m| (m.path.clone(), m.specs)).collect();
    let path = |p: &str| p.split('/').map(String::from).collect::<Vec<_>>();
    assert_eq!(modules, [(path("ph/self/area-two"), 1), (path("sl"), 1), (path("sl/admin/area-one"), 2)]);
    assert_eq!((o.specs, o.environments), (4, 2));
    assert_eq!(o.health, []);

    fs::remove_dir(r.join("node_modules")).unwrap();
    let health = |env: &str, node| overview::read(r, env, node).unwrap().health;
    assert_eq!(health("", false), [HealthIssue::NoNodeModules, HealthIssue::NoNode, HealthIssue::NoEnvironment]);
    // A chosen environment that can no longer be used is none.
    assert_eq!(health("qa_gamma", true), [HealthIssue::NoNodeModules, HealthIssue::NoEnvironment]);

    fs::remove_file(r.join(MAP)).unwrap();
    assert_eq!(overview::read(r, "qa_alpha", true).unwrap_err(), v2_lib::pw_repo::kind::WRONG_BRANCH);
}

// ---- The specs look ------------------------------------------------------------

#[test]
fn the_specs_look_takes_the_new_repos_tests_and_no_pipeline() {
    let d = repo();
    let r = d.path();
    let read = || specs_status::read_new(r).unwrap();
    let first = read();
    assert_eq!(first.count, 2);
    assert!(first.pipeline.found.is_empty() && first.pipeline.missing.is_empty());
    let mut last = first.fingerprint.clone();
    for rel in ["specs/releases.json", "playwright.config.ts", "tests/specs/sl/added.spec.ts"] {
        write(r, rel, "changed, and longer than before");
        let now = read().fingerprint;
        assert_ne!(now, last, "{rel}");
        last = now;
    }
    write(r, "profiles/qa_alpha/profile.json", r#"{"appVersion":"11.0"}"#);
    write(r, "tests/utils/helper.ts", "// helper");
    assert_eq!(read().fingerprint, last, "an environment's profile is no part of it");
    fs::remove_dir_all(r.join("tests/specs")).unwrap();
    assert_eq!(specs_status::read_new(r).unwrap_err(), v2_lib::pw_repo::kind::WRONG_BRANCH);
    assert_eq!(specs_status::read_new(&r.join("gone")).unwrap_err(), specs_status::CLONE_MISSING);
}

// ---- Each recorded test ------------------------------------------------------

#[test]
fn a_recorded_test_is_judged_by_its_own_file_and_title() {
    locks!();
    let (d, _home) = (repo(), home());
    write(d.path(), MAP, &map(
        json!({"12": case("Automated", "Moved", vec![recorded(HERE, "moved away")]),
               "13": case("Automated", "Renamed", vec![recorded(HERE, "old name"), recorded(HERE, "kept")]),
               "14": case("Automated", "Half here", vec![recorded(HERE, "kept too"), recorded(THERE, "later")])}),
        json!([]),
    ));
    let here = [
        tagged(THERE, "moved away", &["tc-12"], CHROMIUM),
        tagged(HERE, "new name", &["tc-13"], CHROMIUM),
        tagged(HERE, "kept", &["tc-13"], CHROMIUM),
        tagged(HERE, "kept too", &["tc-14"], CHROMIUM),
    ];
    let every = [tagged(THERE, "later", &["tc-14"], CHROMIUM), tagged(THERE, "moved away", &["tc-12"], CHROMIUM)];
    let fake = Fake::new(d.path(), "qa_alpha", &here, &every);
    let c = fake.read().unwrap();
    assert_eq!(fake.starts(), 2, "a recorded test is missing though its case is listed");
    let of = |id| {
        let c = case_of(&c.cases, id);
        (c.here, c.out_of_date, c.tests.clone())
    };
    let yes = Some(InEnvironment::Yes);
    assert_eq!(of(12), (yes, true, vec![at(HERE, "moved away", InEnvironment::Missing)]));
    assert_eq!(of(13), (yes, true, vec![at(HERE, "old name", InEnvironment::Missing), at(HERE, "kept", InEnvironment::Yes)]));
    assert_eq!(of(14), (yes, false, vec![at(HERE, "kept too", InEnvironment::Yes), at(THERE, "later", InEnvironment::OtherRelease)]));
}

#[test]
fn an_untracked_number_is_looked_for_in_every_release() {
    locks!();
    let (d, _home) = (repo(), home());
    write(d.path(), MAP, &map(
        json!({}),
        json!([{"caseId": 70, "file": format!("tests/{THERE}"), "title": "later"},
               {"caseId": 71, "file": format!("tests/{THERE}"), "title": "removed"}]),
    ));
    let fake = Fake::new(d.path(), "qa_alpha", &[], &[tagged(THERE, "later", &["tc-70"], CHROMIUM)]);
    let c = fake.read().unwrap();
    assert_eq!(fake.starts(), 2);
    let of: Vec<(i32, Option<InEnvironment>, bool)> = c.unrecorded.iter().map(|c| (c.id, c.here, c.out_of_date)).collect();
    assert_eq!(of, [(70, Some(InEnvironment::OtherRelease), false), (71, Some(InEnvironment::Missing), true)]);
}

#[test]
fn a_tag_of_case_nought_is_no_case() {
    locks!();
    let (d, _home) = (repo(), home());
    write(d.path(), MAP, &map(json!({}), json!([])));
    let fake = Fake::new(d.path(), "qa_alpha", &[tagged(HERE, "a", &["tc-0", "tc-5"], CHROMIUM)], &[]);
    assert_eq!(ids(&fake.read().unwrap().unrecorded), [5]);
}

#[test]
fn a_map_that_is_not_a_plain_file_is_refused() {
    let d = repo();
    let path = d.path().join(MAP);
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert_eq!(record_of(d.path()).unwrap_err(), coverage::MAP_UNREADABLE);
    fs::remove_dir(&path).unwrap();
    // A link needs a right the machine may not give; the folder above covers
    // the rule then.
    let target = d.path().join("elsewhere.json");
    fs::write(&target, map(json!({}), json!([]))).unwrap();
    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_file(&target, &path);
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(&target, &path);
    if linked.is_ok() {
        assert_eq!(record_of(d.path()).unwrap_err(), coverage::MAP_UNREADABLE);
    }
}

// ---- Keeping and refreshing ---------------------------------------------------

/// A case recorded with a test that only every release lists.
fn needs_every_release(root: &Path) -> (Vec<Entry>, Vec<Entry>) {
    write(root, MAP, &map(json!({"13": case("Automated", "Later", vec![recorded(THERE, "later")])}), json!([])));
    (vec![tagged(HERE, "a", &["tc-12"], CHROMIUM)], vec![tagged(THERE, "later", &["tc-13"], CHROMIUM)])
}

fn starts_of_every(fake: &Fake) -> usize {
    fake.asked.borrow().iter().filter(|a| !a.1.is_empty()).count()
}

#[test]
fn a_listing_of_every_release_that_did_not_load_is_not_kept() {
    locks!();
    let (d, _home) = (repo(), home());
    let (here, every) = needs_every_release(d.path());
    let fake = Fake::new(d.path(), "qa_alpha", &here, &every);
    let mut broken = listing_json(&every);
    broken["errors"] = json!([{"message": "a helper is broken"}]);
    fake.answers("every.json", &broken);
    assert_eq!(fake.read().unwrap_err(), coverage::NOT_LOADED);
    assert_eq!(fake.starts(), 2);
    // Mended, with the fingerprint as it was.
    fake.answers("every.json", &listing_json(&every));
    let c = fake.read().unwrap();
    assert_eq!(case_of(&c.cases, 13).here, Some(InEnvironment::OtherRelease));
    assert_eq!((fake.starts(), starts_of_every(&fake)), (3, 2), "only the one that failed is made again");
}

#[test]
fn a_refresh_makes_both_listings_of_that_environment_again() {
    locks!();
    let (d, _home) = (repo(), home());
    let r = d.path();
    let (here, every) = needs_every_release(r);
    let alpha = Fake::new(r, "qa_alpha", &here, &every);
    let beta = Fake::new(r, "qa_beta", &here, &every);
    alpha.read().unwrap();
    beta.read().unwrap();
    assert_eq!((alpha.starts(), beta.starts()), (2, 2));

    alpha.read_as(true).unwrap();
    assert_eq!((alpha.starts(), starts_of_every(&alpha)), (4, 2));
    // The Runner's Refresh forgets the listing of every release too.
    let (show, _rx) = collect();
    listing::list(r, "qa_alpha", true, None, &show, &|a, e| alpha.launch(a, e)).unwrap();
    assert_eq!(alpha.starts(), 5);
    alpha.read().unwrap();
    assert_eq!((alpha.starts(), starts_of_every(&alpha)), (6, 3));
    beta.read().unwrap();
    assert_eq!(beta.starts(), 2, "another environment keeps its own");
}

/// Reads coverage with the listing numbered `hang` (from 0) stopped while it
/// runs.
#[cfg(windows)]
fn stopped_at(fake: &Fake, hang: usize) -> Result<Coverage, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let show: Sink = std::sync::Arc::new(move |e| {
        if let RunEvent::Output { run, line } = e {
            if line.contains("waiting") {
                let _ = tx.lock().unwrap().send(run);
            }
        }
    });
    let stopper = std::thread::spawn(move || {
        let run = rx.recv_timeout(std::time::Duration::from_secs(30)).expect("the listing starts");
        process::stop(run).unwrap();
    });
    let started = std::cell::Cell::new(0);
    let answer = coverage::read(&fake.clone, Some(&fake.env), false, None, &show, &|args, extra| {
        let n = started.replace(started.get() + 1);
        if n != hang {
            return fake.launch(args, extra);
        }
        let words = ["/D", "/C", "echo", "waiting", "1>&2", "&", "ping", "-n", "30", "127.0.0.1", "&rem"].map(OsString::from).to_vec();
        Launch::new_repo(&fake.clone, &fake.env, args, extra, move |_: Program| Some(Resolved { exe: cmd(), lead: words }))
    });
    stopper.join().unwrap();
    answer
}

#[cfg(windows)]
#[test]
fn a_stopped_listing_keeps_nothing() {
    locks!();
    for hang in [0, 1] {
        let (d, _home) = (repo(), home());
        let (here, every) = needs_every_release(d.path());
        let fake = Fake::new(d.path(), "qa_alpha", &here, &every);
        assert_eq!(stopped_at(&fake, hang).unwrap_err(), LIST_STOPPED, "{hang}");
        let before = fake.starts();
        fake.read().unwrap();
        // The one stopped is made again; one that ended before it is kept.
        assert_eq!(fake.starts() - before, 2 - hang, "{hang}");
    }
}

#[test]
fn a_busy_slot_is_said_as_busy() {
    locks!();
    let (d, _home) = (repo(), home());
    let (here, every) = needs_every_release(d.path());
    let fake = Fake::new(d.path(), "qa_alpha", &here, &every);
    let _held = process::hold("Renaming a folder").unwrap();
    assert_eq!(fake.read().unwrap_err(), process::busy_sentence("Renaming a folder"));
}
