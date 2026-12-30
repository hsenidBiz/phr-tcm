//! The second Playwright repo (PHR-QADEV-AUTOMATION): telling a chosen
//! folder apart, its environments, which saved folder a command was asked
//! for, and how a command is started there. Every repo here is made up.
//!
//! LOCKS: the tests that change the settings or start a process take them in
//! the order `app_settings`, `modules`, `held_browsers`, `pw_repo`.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;
use v2_lib::app_settings::{self, AppSettings};
use v2_lib::commands::pw_new_repo::pw_new_environments;
use v2_lib::commands::pw_repo as cmd;
use v2_lib::modules::Module;
use v2_lib::pw_repo::kind::{self, RepoKind, NEITHER, WRONG_BRANCH};
use v2_lib::pw_repo::new_repo::environments::{self, EnvState, RepoEnvironment};
use v2_lib::pw_repo::process::{
    self, Launch, Program, RepoRun, Resolved, RunEvent, RunId, Sink, NO_NODE_MODULES, ONLY_NPX_AND_NPM,
    OUTSIDE_THE_CLONE,
};
use v2_lib::pw_repo::runner::NOT_THE_CHOSEN_CLONE;

const MARKER: &str = "MARKER-7f3a-not-to-be-read";

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A made-up repo of the new layout with no environment yet.
fn new_repo() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "playwright.config.ts", "");
    write(d.path(), "tests/specs/sl/.gitkeep", "");
    write(d.path(), "test-cases/coverage-map.json", "{}");
    write(d.path(), "profiles/_template/profile.json", r#"{"appVersion":"0"}"#);
    d
}

fn profile(root: &Path, name: &str, body: &str) {
    write(root, &format!("profiles/{name}/profile.json"), body);
}

/// A made-up repo of the new layout with `qa_alpha` set up and installed.
fn ready_repo() -> tempfile::TempDir {
    let d = new_repo();
    profile(d.path(), "qa_alpha", r#"{"appVersion":"9.1","data":{"shared":true}}"#);
    write(d.path(), ".env.qa_alpha", &format!("PASSWORD={MARKER}\n"));
    fs::create_dir_all(d.path().join("node_modules")).unwrap();
    d
}

fn current_repo() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    for f in ["playwright.config.ts", "suites/_generated/index.json", "src/navigation.json", "src/users/users.json"] {
        write(d.path(), f, if f == "src/navigation.json" { r#"{"entries":{}}"# } else { "{}" });
    }
    d
}

fn text(p: &Path) -> String {
    p.to_string_lossy().to_string()
}

// ---- Which repo ------------------------------------------------------------

#[test]
fn a_folder_is_told_apart_by_its_files() {
    assert_eq!(kind::detect(current_repo().path()), Ok(RepoKind::Current));
    assert_eq!(kind::detect(new_repo().path()), Ok(RepoKind::New));

    // Another branch: the old config's name and no playwright.config.ts.
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "playwright.qa.config.ts", "");
    assert_eq!(kind::detect(d.path()), Err(WRONG_BRANCH.to_string()));
    // Half pulled: specs and profiles with no coverage map.
    let d = new_repo();
    fs::remove_file(d.path().join("test-cases/coverage-map.json")).unwrap();
    assert_eq!(kind::detect(d.path()), Err(WRONG_BRANCH.to_string()));

    let d = tempfile::tempdir().unwrap();
    assert_eq!(kind::detect(d.path()), Err(NEITHER.to_string()));
    write(d.path(), "playwright.config.ts", "");
    write(d.path(), "playwright.qa.config.ts", "");
    assert_eq!(kind::detect(d.path()), Err(NEITHER.to_string()));
    assert_eq!(kind::detect(Path::new("")), Err(NEITHER.to_string()));
    assert_eq!(kind::detect(&d.path().join("gone")), Err(NEITHER.to_string()));

    assert!(WRONG_BRANCH.contains("framework/restructure"));
    for needed in [
        "PHR-PLAYWRIGHT-AUTOMATION",
        "PHR-QADEV-AUTOMATION",
        "suites/_generated/index.json",
        "tests/specs",
        "profiles",
        "test-cases/coverage-map.json",
    ] {
        assert!(NEITHER.contains(needed), "{needed}");
    }
}

// ---- Environments ----------------------------------------------------------

fn env(name: &str, state: EnvState, version: &str, shared: bool) -> RepoEnvironment {
    RepoEnvironment { name: name.to_string(), state, version: version.to_string(), shared }
}

#[test]
fn the_environments_are_the_profile_folders_with_their_state() {
    let d = new_repo();
    let r = d.path();
    // One for each file name the repo accepts.
    profile(r, "qa_under", r#"{"appVersion":"9.1","data":{"shared":true,"other":1}}"#);
    write(r, ".env.qa_under", "");
    profile(r, "qa_dot", r#"{"appVersion":"9.2","data":{"shared":false}}"#);
    write(r, ".env.qa.dot", "");
    profile(r, "qa_long", r#"{"data":{}}"#);
    write(r, ".env.qa.long.playwright", "");
    // No underscore: the first two names are one file, not two.
    profile(r, "plain", "\u{feff}{}");
    write(r, ".env.plain", "");
    profile(r, "qa_two", "{}");
    write(r, ".env.qa_two", "");
    write(r, ".env.qa.two", "");
    profile(r, "qa_none", r#"{"appVersion":"9.3"}"#);
    profile(r, "qa_bad", "{ not json");
    write(r, ".env.qa_bad", "");
    fs::create_dir_all(r.join("profiles/qa_empty")).unwrap();
    write(r, ".env.qa_empty", "");
    // Not environments.
    for bad in ["_hidden", "Upper", "qa-dash", "qa space"] {
        profile(r, bad, "{}");
    }
    write(r, "profiles/readme", "a file, not a folder");

    assert_eq!(
        environments::list(r),
        vec![
            env("plain", EnvState::Ready, "", false),
            env("qa_bad", EnvState::BadProfile, "", false),
            env("qa_dot", EnvState::Ready, "9.2", false),
            env("qa_empty", EnvState::BadProfile, "", false),
            env("qa_long", EnvState::Ready, "", false),
            env("qa_none", EnvState::NoFile, "9.3", false),
            env("qa_two", EnvState::TwoFiles, "", false),
            env("qa_under", EnvState::Ready, "9.1", true),
        ]
    );
    assert_eq!(environments::list(Path::new("")), vec![]);
    assert_eq!(environments::list(&r.join("gone")), vec![]);
}

#[test]
fn only_a_ready_environment_can_be_used() {
    let d = new_repo();
    let r = d.path();
    profile(r, "qa_ok", "{}");
    write(r, ".env.qa_ok", "");
    profile(r, "qa_none", "{}");
    profile(r, "qa_two", "{}");
    write(r, ".env.qa_two", "");
    write(r, ".env.qa.two", "");
    profile(r, "qa_bad", "[]");
    write(r, ".env.qa_bad", "");

    assert_eq!(environments::ready(r, "qa_ok").unwrap().name, "qa_ok");
    assert_eq!(environments::ready(r, "").unwrap_err(), environments::NONE_CHOSEN);
    for name in ["_template", "qa_missing", "../qa_ok", "QA_OK"] {
        assert_eq!(environments::ready(r, name).unwrap_err(), environments::UNKNOWN, "{name}");
    }
    let mut said = HashSet::new();
    for name in ["qa_none", "qa_two", "qa_bad"] {
        let e = environments::ready(r, name).unwrap_err();
        assert!(e.starts_with(name), "{e}");
        assert!(!e.contains(&text(r)), "{e}");
        said.insert(e.replace(name, ""));
    }
    assert_eq!(said.len(), 3, "each state has its own sentence");
}

#[test]
fn nothing_in_a_settings_file_reaches_a_returned_value() {
    let _s = crate::serial::app_settings();
    let _m = crate::serial::modules();
    let d = ready_repo();
    write(d.path(), ".env.x", MARKER);
    profile(d.path(), "x", "{}");
    write(d.path(), ".env", MARKER);

    let launch = Launch::new_repo(d.path(), "x", &strings(&["playwright", "test"]), vec![], fake_node).unwrap();
    let seen = format!(
        "{:?} {:?} {:?} {:?}",
        environments::list(d.path()),
        environments::ready(d.path(), "x"),
        kind::detect(d.path()),
        launch
    );
    assert!(seen.contains("qa_alpha"));
    assert!(!seen.contains(MARKER), "{seen}");
}

// ---- Which saved folder ----------------------------------------------------

#[test]
fn choosing_a_folder_saves_it_as_the_repo_it_is_and_keeps_the_other() {
    let (current, new, other) = (current_repo(), new_repo(), new_repo());
    let mut s = AppSettings::default();

    let (k, path) = kind::chosen_folder(&format!("  {}  ", text(current.path()))).unwrap();
    assert_eq!(k, RepoKind::Current);
    kind::keep_folder(&mut s, &path, k);
    assert_eq!((s.playwright_clone.as_str(), s.playwright_shown), (text(current.path()).as_str(), RepoKind::Current));

    let (k, path) = kind::chosen_folder(&text(new.path())).unwrap();
    s.playwright_new_env = "qa_old".into();
    kind::keep_folder(&mut s, &path, k);
    assert_eq!(s.playwright_new_clone, text(new.path()));
    assert_eq!(s.playwright_clone, text(current.path()), "the other folder is kept");
    assert_eq!((s.playwright_shown, s.playwright_new_env.as_str()), (RepoKind::New, ""));

    // The same folder written another way keeps the environment.
    s.playwright_new_env = "qa_alpha".into();
    kind::keep_folder(&mut s, &format!("{}/", text(new.path()).replace('\\', "/")), RepoKind::New);
    assert_eq!(s.playwright_new_env, "qa_alpha");
    // Another folder does not.
    kind::keep_folder(&mut s, &text(other.path()), RepoKind::New);
    assert_eq!(s.playwright_new_env, "");

    s.playwright_new_env = "qa_alpha".into();
    kind::keep_folder(&mut s, &text(current.path()), RepoKind::Current);
    assert_eq!((s.playwright_new_env.as_str(), s.playwright_shown), ("qa_alpha", RepoKind::Current));
    assert_eq!(s.playwright_new_clone, text(other.path()));

    // A refusal gives nothing to save.
    let neither = tempfile::tempdir().unwrap();
    assert_eq!(kind::chosen_folder(&text(neither.path())), Err(NEITHER.to_string()));
    assert_eq!(kind::chosen_folder("   "), Err(NEITHER.to_string()));
}

#[test]
fn a_settings_file_from_before_the_new_repo_still_loads() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "app-settings.json", r#"{"playwright_clone":"C:/repo","beta_updates":true}"#);
    let s = app_settings::load(d.path());
    assert_eq!(s.playwright_clone, "C:/repo");
    assert!(s.beta_updates);
    assert_eq!(s.playwright_new_clone, "");
    assert_eq!(s.playwright_new_env, "");
    assert_eq!(s.playwright_shown, RepoKind::Current);
}

#[test]
fn the_kind_is_the_saved_folder_that_was_asked_for() {
    let which = |asked: &str| kind::which(asked, r"C:\old", r"C:\new");
    assert_eq!(which("C:/old/"), Ok((PathBuf::from(r"C:\old"), RepoKind::Current)));
    assert_eq!(which(r"C:\new"), Ok((PathBuf::from(r"C:\new"), RepoKind::New)));
    assert_eq!(which(r"C:\other"), Err(NOT_THE_CHOSEN_CLONE.to_string()));
    assert_eq!(kind::which("", "", ""), Err(NOT_THE_CHOSEN_CLONE.to_string()));
}

/// The settings pointing at `current` and `new`, with the Playwright module
/// on; put back when dropped. Hold `app_settings` and `modules` first.
struct Saved(#[allow(dead_code)] tempfile::TempDir);

impl Saved {
    fn folders(current: &Path, new: &Path) -> Saved {
        let dir = tempfile::tempdir().unwrap();
        app_settings::init(dir.path().to_path_buf());
        app_settings::update(|s| {
            s.playwright_clone = text(current);
            s.playwright_new_clone = text(new);
        })
        .unwrap();
        if !v2_lib::modules::on(Module::Playwright) {
            v2_lib::modules::set(Module::Playwright, true).unwrap();
        }
        Saved(dir)
    }
}

impl Drop for Saved {
    fn drop(&mut self) {
        let _ = app_settings::update(|s| {
            s.playwright_clone.clear();
            s.playwright_new_clone.clear();
        });
    }
}

#[test]
fn the_commands_only_the_current_repo_has_refuse_the_new_folder() {
    let _s = crate::serial::app_settings();
    let _m = crate::serial::modules();
    let (current, new) = (current_repo(), ready_repo());
    let _saved = Saved::folders(current.path(), new.path());
    let clone = text(new.path());
    let refused = |e: String| assert_eq!(e, NOT_THE_CHOSEN_CLONE);

    refused(cmd::pw_repo_structure(clone.clone()).unwrap_err());
    refused(cmd::pw_repo_specs_status(clone.clone()).unwrap_err());
    refused(cmd::pw_repo_create_folder(clone.clone(), "sl/admin/area".into()).unwrap_err());
    refused(cmd::pw_users_list(clone.clone()).unwrap_err());
    refused(cmd::pw_users_password(clone.clone(), "someone".into()).unwrap_err());
    refused(cmd::pw_open_report(clone.clone(), "run".into()).unwrap_err());
    refused(tauri::async_runtime::block_on(cmd::pw_reports(clone.clone())).unwrap_err());
    assert!(!new.path().join("suites").exists());

    // The new repo's own command takes the new folder and no other.
    let names: Vec<String> = pw_new_environments(clone).unwrap().into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["qa_alpha"]);
    refused(pw_new_environments(text(current.path())).unwrap_err());
}

/// The commands that take an app handle cannot be called here, so the source
/// is read: every one reaches the clone through `chosen_current`.
#[test]
fn no_repo_command_takes_either_kind_of_folder() {
    let source = include_str!("../../src/commands/pw_repo.rs");
    let either: Vec<&str> = source
        .lines()
        .filter(|l| l.contains("chosen(") && !l.trim_start().starts_with("//") && !l.contains("fn chosen("))
        .collect();
    assert_eq!(either.len(), 1, "only chosen_current calls chosen: {either:?}");
    assert!(source.contains("fn chosen_current("));
}

// ---- Starting a command ----------------------------------------------------

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn fake_node(_: Program) -> Option<Resolved> {
    Some(Resolved { exe: PathBuf::from("C:/node/node.exe"), lead: vec![OsString::from("C:/node/cli.js")] })
}

/// `cmd /c <words> &rem` in place of node: the arguments that follow are
/// swallowed by `rem`.
#[cfg(windows)]
fn cmd_instead(words: &'static [&'static str]) -> impl FnOnce(Program) -> Option<Resolved> {
    move |_| {
        let mut lead = vec![OsString::from("/c")];
        lead.extend(words.iter().map(OsString::from));
        Some(Resolved { exe: PathBuf::from("cmd.exe"), lead })
    }
}

#[test]
fn a_new_repo_launch_is_npx_playwright_in_its_environment() {
    let d = ready_repo();
    let extra = vec![("PW_RUN_ID".to_string(), OsString::from("20260101T000000Z-abc123"))];
    let l = Launch::new_repo(d.path(), "qa_alpha", &strings(&["playwright", "test", "--list"]), extra, fake_node).unwrap();
    assert_eq!(l.exe(), Path::new("C:/node/node.exe"));
    assert_eq!(l.args(), ["C:/node/cli.js", "--no", "playwright", "test", "--list"].map(OsString::from));
    assert_eq!(l.cwd(), d.path());
    assert_eq!(l.label(), "npx playwright test");
    let set = |v: &str| Some(OsString::from(v));
    assert_eq!(
        l.env(),
        [
            ("APP_ENV".to_string(), set("qa_alpha")),
            ("RELEASE".to_string(), None),
            ("INCLUDE_PENDING".to_string(), None),
            ("DISCOVER_VERIFY".to_string(), None),
            ("PW_RUN_ID".to_string(), set("20260101T000000Z-abc123")),
        ]
    );
}

#[test]
fn a_new_repo_launch_refuses_anything_else() {
    let d = ready_repo();
    let launch = |root: &Path, env: &str, args: &[&str]| Launch::new_repo(root, env, &strings(args), vec![], fake_node);
    for args in [&[][..], &["run", "users", "--", "list"], &["some-package"], &["--yes", "playwright"]] {
        assert_eq!(launch(d.path(), "qa_alpha", args).unwrap_err(), ONLY_NPX_AND_NPM, "{args:?}");
    }
    let test = &["playwright", "test"][..];
    assert_eq!(launch(d.path(), "qa_alpha", &["playwright", "test", "--config=../x.ts"]).unwrap_err(), OUTSIDE_THE_CLONE);
    assert_eq!(launch(d.path(), "", test).unwrap_err(), environments::NONE_CHOSEN);
    assert_eq!(launch(d.path(), "qa_other", test).unwrap_err(), environments::UNKNOWN);
    assert_eq!(launch(current_repo().path(), "qa_alpha", test).unwrap_err(), NEITHER);
    let e = Launch::new_repo(d.path(), "qa_alpha", &strings(test), vec![], |_| None).unwrap_err();
    assert_eq!(e, process::NODE_NOT_FOUND);
    fs::remove_dir(d.path().join("node_modules")).unwrap();
    assert_eq!(launch(d.path(), "qa_alpha", test).unwrap_err(), NO_NODE_MODULES);
}

#[test]
fn the_current_repos_launch_sets_nothing_of_its_own() {
    let d = current_repo();
    fs::create_dir_all(d.path().join("node_modules")).unwrap();
    let l = Launch::repo(d.path(), "npx", &strings(&["playwright", "test"]), fake_node).unwrap();
    assert!(l.env().is_empty());
}

fn collect() -> (Sink, Receiver<RunEvent>) {
    let (tx, rx) = channel();
    let tx = std::sync::Mutex::new(tx);
    let sink: Sink = Arc::new(move |e| {
        let _ = tx.lock().unwrap().send(e);
    });
    (sink, rx)
}

fn output(rx: &Receiver<RunEvent>, run: RunId) -> Vec<String> {
    let mut lines = Vec::new();
    loop {
        match rx.recv_timeout(Duration::from_secs(30)).expect("the run ends") {
            RunEvent::Output { line, .. } => lines.push(line),
            RunEvent::Done { run: done, .. } => {
                assert_eq!(done, run);
                return lines;
            }
        }
    }
}

#[cfg(windows)]
#[test]
fn the_persons_own_variables_do_not_reach_a_new_repo_run() {
    let _h = crate::serial::held_browsers();
    let _g = crate::serial::pw_repo();
    let d = ready_repo();
    let names = ["RELEASE", "INCLUDE_PENDING", "DISCOVER_VERIFY", "APP_ENV"];
    let before: Vec<Option<OsString>> = names.iter().map(std::env::var_os).collect();
    for n in names {
        std::env::set_var(n, "from-the-shell");
    }
    let extra = vec![("TCM_EXTRA".to_string(), OsString::from("yes"))];
    let launch = Launch::new_repo(d.path(), "qa_alpha", &strings(&["playwright", "test"]), extra, cmd_instead(&["set&rem"]));
    let (sink, rx) = collect();
    let run = launch.and_then(|l| process::start(l, sink));
    for (n, v) in names.iter().zip(before) {
        match v {
            Some(v) => std::env::set_var(n, v),
            None => std::env::remove_var(n),
        }
    }
    let lines = output(&rx, run.unwrap());
    let value = |name: &str| {
        lines.iter().find_map(|l| l.split_once('=').filter(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.to_string()))
    };
    assert_eq!(value("APP_ENV").as_deref(), Some("qa_alpha"));
    assert_eq!(value("TCM_EXTRA").as_deref(), Some("yes"));
    for gone in ["RELEASE", "INCLUDE_PENDING", "DISCOVER_VERIFY"] {
        assert_eq!(value(gone), None, "{gone}");
    }
}

#[cfg(windows)]
#[test]
fn the_running_command_says_whose_run_it_is() {
    let _s = crate::serial::app_settings();
    let _m = crate::serial::modules();
    let _h = crate::serial::held_browsers();
    let _g = crate::serial::pw_repo();
    let _saved = Saved::folders(current_repo().path(), new_repo().path());
    const WAIT: &[&str] = &["ping", "-n", "30", "127.0.0.1", "&rem"];
    let whose = RepoRun { run_id: "20260101T000000Z-abc123".into(), env: "qa_alpha".into() };

    let d = ready_repo();
    let launch = Launch::new_repo(d.path(), "qa_alpha", &strings(&["playwright", "test"]), vec![], cmd_instead(WAIT))
        .unwrap()
        .for_run(whose.clone());
    let (sink, rx) = collect();
    let run = process::start(launch, sink).unwrap();
    let now = cmd::pw_repo_running().unwrap().unwrap();
    process::stop(run).unwrap();
    output(&rx, run);
    assert_eq!((now.run, now.kind, now.repo_run), (run, RepoKind::New, Some(whose)));

    let c = current_repo();
    fs::create_dir_all(c.path().join("node_modules")).unwrap();
    let launch = Launch::repo(c.path(), "npx", &strings(&["playwright", "test"]), cmd_instead(WAIT)).unwrap();
    let (sink, rx) = collect();
    let run = process::start(launch, sink).unwrap();
    let now = cmd::pw_repo_running().unwrap().unwrap();
    process::stop(run).unwrap();
    output(&rx, run);
    assert_eq!((now.run, now.kind, now.repo_run), (run, RepoKind::Current, None));
}
