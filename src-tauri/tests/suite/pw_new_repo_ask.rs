//! Several asks over one process slot (`pw_repo::ask`, `new_repo::flight`):
//! stopping one wherever it is, and one listing for everyone who asks for it.
//! Every repo and name here is made up.
//!
//! Playwright never runs here: a command is a real `Launch::new_repo` whose
//! node is cmd.exe, which waits a moment and types a saved listing.
//!
//! LOCKS: `held_browsers` then `pw_repo` (one run slot per process).

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use v2_lib::pw_repo::ask::{self, Ask};
use v2_lib::pw_repo::new_repo::{listing, running};
use v2_lib::pw_repo::process::{self, Launch, Program, Resolved, RunEvent};
use v2_lib::pw_repo::runner::{BrowserMode, RunAction, RunStart, TestTree, LIST_STOPPED};

use crate::pw_new_repo_run::{cmd, collect, entry, home, listing_json, repo, write};

const FILE: &str = "specs/sl/admin/area-one/widgets.spec.ts";

macro_rules! locks {
    () => {
        let _h = crate::serial::held_browsers();
        let _g = crate::serial::pw_repo();
    };
}

/// What a command of the repo does here.
#[derive(Clone, Copy, PartialEq)]
enum Does {
    /// Types the listing at once.
    Lists,
    /// Waits about a second first.
    Slowly,
    /// Waits, says why on stderr, and fails.
    Fails,
}

#[derive(Clone)]
struct Fake {
    repo: Arc<(tempfile::TempDir, tempfile::TempDir)>,
    /// The listing and each dry count.
    list: Does,
    dry: Does,
    /// The arguments of every command built.
    asked: Arc<Mutex<Vec<Vec<String>>>>,
}

impl Fake {
    fn new(list: Does) -> Fake {
        let (d, home) = (repo(), home());
        let one = listing_json(&[entry(FILE, "makes a widget", &["chromium"], "a")]);
        write(d.path(), "listing.json", &one.to_string());
        Fake { repo: Arc::new((d, home)), list, dry: Does::Lists, asked: Arc::default() }
    }

    fn clone_dir(&self) -> PathBuf {
        self.repo.0.path().to_path_buf()
    }

    fn launch(&self, env: &str, args: &[String], extra: Vec<(String, OsString)>) -> Result<Launch, String> {
        self.asked.lock().unwrap().push(args.to_vec());
        let listing = args.iter().any(|a| a == "--list");
        let dry = args.iter().any(|a| a.starts_with("--test-list"));
        let does = if dry { self.dry } else { self.list };
        let mut words: Vec<OsString> = vec!["/D".into(), "/C".into()];
        if listing && does != Does::Lists {
            words.extend(["ping", "-n", "2", "127.0.0.1", ">nul", "&"].map(OsString::from));
        }
        if !listing {
            words.extend(["echo", "ran"].map(OsString::from));
        } else if does == Does::Fails {
            words.extend(["echo", "boom", "1>&2", "&", "exit", "/b", "1"].map(OsString::from));
        } else {
            words.extend([OsString::from("type"), self.clone_dir().join("listing.json").into()]);
        }
        words.push("&rem".into());
        Launch::new_repo(&self.clone_dir(), env, args, extra, move |_: Program| Some(Resolved { exe: cmd(), lead: words }))
            .map(|l| l.waiting(process::SLOT_WAIT))
    }

    fn starts(&self) -> usize {
        self.asked.lock().unwrap().len()
    }

    /// `listing::list` on a thread of its own.
    fn list_as(&self, env: &'static str, refresh: bool, ask: Option<Ask>) -> (JoinHandle<Result<TestTree, String>>, Receiver<RunEvent>) {
        let fake = self.clone();
        let (show, rx) = collect();
        let going = thread::spawn(move || {
            listing::list(&fake.clone_dir(), env, refresh, ask.as_ref(), &show, &|a, e| fake.launch(env, a, e))
        });
        (going, rx)
    }

    fn every_release(&self) -> JoinHandle<Result<TestTree, String>> {
        let fake = self.clone();
        let (show, _rx) = collect();
        thread::spawn(move || {
            listing::list_every_release(&fake.clone_dir(), "qa_alpha", None, &show, &|a, e| fake.launch("qa_alpha", a, e))
        })
    }
}

fn until(what: &str, done: impl Fn() -> bool) {
    let from = Instant::now();
    while !done() {
        assert!(from.elapsed() < Duration::from_secs(20), "never happened: {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

fn going() -> bool {
    process::running().is_some()
}

/// Long enough for a thread to reach its wait.
fn settle() {
    thread::sleep(Duration::from_millis(300));
}

fn lines(rx: &Receiver<RunEvent>) -> Vec<String> {
    rx.try_iter().filter_map(|e| match e { RunEvent::Output { line, .. } => Some(line.trim().to_string()), _ => None }).collect()
}

// ---- Stopping one ask -------------------------------------------------------

#[test]
fn a_stopped_ask_waiting_for_the_slot_starts_nothing_when_it_frees() {
    locks!();
    let fake = Fake::new(Does::Lists);
    let held = process::hold("Renaming a folder").unwrap();
    let a = Ask::begin("waits");
    let (listed, rx) = fake.list_as("qa_alpha", false, Some(a));
    until("the command was built", || fake.starts() == 1);
    settle();
    assert!(ask::stop("waits"));
    drop(held);
    assert_eq!(listed.join().unwrap(), Err(LIST_STOPPED.to_string()));
    settle();
    assert!(!going());
    assert!(rx.try_iter().next().is_none(), "no process ran");
}

#[test]
fn stopping_an_ask_in_its_dry_count_starts_no_run() {
    locks!();
    let mut fake = Fake::new(Does::Lists);
    fake.list_as("qa_alpha", false, None).0.join().unwrap().unwrap();
    fake.dry = Does::Slowly;
    let id = serde_json::to_string(&[FILE, "Group", "makes a widget"]).unwrap();
    let a = Ask::begin("runs");
    let theirs = fake.clone();
    let run = thread::spawn(move || {
        let (show, _rx) = collect();
        running::run(&theirs.clone_dir(), "qa_alpha", &[id], RunAction::Picked, BrowserMode::Hidden, true, Some(&a), &show, &|args, extra| {
            theirs.launch("qa_alpha", args, extra)
        })
    });
    until("the dry count", going);
    assert!(ask::stop("runs"));
    assert_eq!(run.join().unwrap(), Err(LIST_STOPPED.to_string()));
    settle();
    assert!(!going());
    assert!(fake.asked.lock().unwrap().iter().all(|a| a.iter().any(|w| w == "--list")), "only listings and the dry count");
}

#[test]
fn stopping_an_ask_ends_the_run_it_started() {
    locks!();
    let a = Ask::begin("long");
    let (show, rx) = collect();
    let run = process::start(long_command().for_ask(Some(&a)), show).unwrap();
    assert!(ask::stop("long"));
    let done = rx.iter().find(|e| matches!(e, RunEvent::Done { .. }));
    assert_eq!(done, Some(RunEvent::Done { run, code: None }));
}

#[test]
fn stopping_one_ask_leaves_the_other_alone() {
    locks!();
    let fake = Fake::new(Does::Lists);
    let held = process::hold("Renaming a folder").unwrap();
    let (a, b) = (Ask::begin("one"), Ask::begin("two"));
    let (first, _r1) = fake.list_as("qa_alpha", false, Some(a));
    let (second, _r2) = fake.list_as("qa_beta", false, Some(b));
    settle();
    assert!(ask::stop("one"));
    drop(held);
    assert_eq!(first.join().unwrap(), Err(LIST_STOPPED.to_string()));
    assert_eq!(second.join().unwrap().unwrap().tests.len(), 1);
}

#[test]
fn a_stop_for_a_finished_ask_leaves_nothing_held() {
    locks!();
    let fake = Fake::new(Does::Lists);
    let a = Ask::begin("done");
    fake.list_as("qa_alpha", false, Some(a)).0.join().unwrap().unwrap();
    until("the ask is forgotten", || ask::known() == 0);
    assert!(!ask::stop("done"));
    // A stopped ask's id, stopped while it was held, is not remembered.
    let first = Ask::begin("again");
    assert!(ask::stop("again"));
    drop(first);
    assert!(!Ask::begin("again").stopped());
    assert_eq!(ask::known(), 0);
}

#[test]
fn a_stop_before_the_command_arrives_starts_no_process() {
    locks!();
    let fake = Fake::new(Does::Lists);
    assert!(!ask::stop("early"));
    let a = Ask::begin("early");
    assert!(a.stopped());
    let (listed, rx) = fake.list_as("qa_alpha", false, Some(a));
    assert_eq!(listed.join().unwrap(), Err(LIST_STOPPED.to_string()));
    assert_eq!(fake.starts(), 0);
    assert!(rx.try_iter().next().is_none() && !going());
    // Used once.
    assert!(!Ask::begin("early").stopped());
}

#[test]
fn early_stops_are_bounded_the_oldest_dropped() {
    locks!();
    for n in 0..ask::EARLY_CAP + 5 {
        ask::stop(&format!("crowd-{n}"));
    }
    assert_eq!(ask::early(), ask::EARLY_CAP);
    assert!(!Ask::begin("crowd-0").stopped(), "the oldest went");
    assert!(Ask::begin(&format!("crowd-{}", ask::EARLY_CAP + 4)).stopped());
}

fn long_command() -> Launch {
    let words = ["/D", "/C", "ping", "-n", "30", "127.0.0.1", ">nul"].map(OsString::from).to_vec();
    Launch::test_program(cmd(), words, std::env::temp_dir(), "npx playwright test")
}

#[test]
fn a_stop_racing_the_start_never_leaves_the_command_running() {
    locks!();
    for round in 0..40u64 {
        let id = format!("race-{round}");
        let a = Ask::begin(&id);
        let theirs = a.clone();
        let (show, rx) = collect();
        let start = thread::spawn(move || process::start(long_command().for_ask(Some(&theirs)), show));
        thread::sleep(Duration::from_millis(round % 8));
        assert!(ask::stop(&id));
        match start.join().unwrap() {
            Err(e) => assert_eq!(e, LIST_STOPPED, "round {round}: {:?}", process::running_details()),
            Ok(run) => {
                let from = Instant::now();
                let done = rx.iter().find(|e| matches!(e, RunEvent::Done { .. }));
                assert_eq!(done, Some(RunEvent::Done { run, code: None }), "round {round}");
                assert!(from.elapsed() < Duration::from_secs(15), "round {round}: it ran on");
            }
        }
    }
}

// ---- One listing for everyone -----------------------------------------------

#[test]
fn two_who_ask_at_once_start_one_listing() {
    locks!();
    let fake = Fake::new(Does::Slowly);
    let (first, _r1) = fake.list_as("qa_alpha", false, None);
    until("the listing", going);
    let (second, _r2) = fake.list_as("qa_alpha", false, None);
    let (a, b) = (first.join().unwrap().unwrap(), second.join().unwrap().unwrap());
    assert_eq!(a, b);
    assert_eq!(fake.starts(), 1);
}

#[test]
fn a_refresh_is_not_answered_by_a_listing_that_began_before_it() {
    locks!();
    let fake = Fake::new(Does::Slowly);
    let (first, _r1) = fake.list_as("qa_alpha", true, None);
    until("the listing", going);
    // A helper file is fixed here, then Refresh is pressed.
    let (second, _r2) = fake.list_as("qa_alpha", true, None);
    first.join().unwrap().unwrap();
    second.join().unwrap().unwrap();
    assert_eq!(fake.starts(), 2);
}

#[test]
fn two_refreshes_both_waiting_share_the_next_listing() {
    locks!();
    let fake = Fake::new(Does::Slowly);
    let (first, _r1) = fake.list_as("qa_alpha", false, None);
    until("the listing", going);
    let (second, _r2) = fake.list_as("qa_alpha", true, None);
    let (third, _r3) = fake.list_as("qa_alpha", true, None);
    for one in [first, second, third] {
        one.join().unwrap().unwrap();
    }
    assert_eq!(fake.starts(), 2);
}

#[test]
fn a_listing_of_every_release_going_at_a_refresh_keeps_and_shares_nothing() {
    locks!();
    let fake = Fake::new(Does::Slowly);
    let older = fake.every_release();
    until("the listing", going);
    // Refresh, while it goes: it forgets the list of every release.
    let (refresh, _r) = fake.list_as("qa_alpha", true, None);
    settle();
    let newer = fake.every_release();
    older.join().unwrap().unwrap();
    newer.join().unwrap().unwrap();
    refresh.join().unwrap().unwrap();
    assert_eq!(fake.starts(), 3, "the one asked after the Refresh listed again");
    fake.every_release().join().unwrap().unwrap();
    assert_eq!(fake.starts(), 3, "and its list is the one kept");
}

#[test]
fn an_older_list_of_every_release_is_not_stored_after_a_refresh() {
    locks!();
    let fake = Fake::new(Does::Slowly);
    let older = fake.every_release();
    until("the listing", going);
    let (refresh, _r) = fake.list_as("qa_alpha", true, None);
    older.join().unwrap().unwrap();
    refresh.join().unwrap().unwrap();
    assert_eq!(fake.starts(), 2);
    fake.every_release().join().unwrap().unwrap();
    assert_eq!(fake.starts(), 3, "nothing older was kept");
}

#[test]
fn one_waiting_for_a_listing_waits_as_long_as_its_maker_may_take() {
    use v2_lib::pw_repo::new_repo::flight::waited_too_long;
    let maker = process::SLOT_WAIT + v2_lib::pw_repo::runner::LIST_TIMEOUT;
    assert!(!waited_too_long(process::SLOT_WAIT + Duration::from_secs(1)));
    assert!(!waited_too_long(maker));
    assert!(waited_too_long(maker + process::OUTPUT_GRACE));
}

#[test]
fn a_failure_is_shared_with_its_output() {
    locks!();
    let fake = Fake::new(Does::Fails);
    let (first, r1) = fake.list_as("qa_alpha", false, None);
    until("the listing", going);
    let (second, r2) = fake.list_as("qa_alpha", false, None);
    let (a, b) = (first.join().unwrap().unwrap_err(), second.join().unwrap().unwrap_err());
    assert_eq!(a, b);
    assert_eq!(fake.starts(), 1);
    assert_eq!(lines(&r1), ["boom"]);
    assert_eq!(lines(&r2), ["boom"], "the one that waited shows it too");
}

#[test]
fn a_stopped_listing_is_not_shared() {
    locks!();
    let fake = Fake::new(Does::Slowly);
    let a = Ask::begin("first");
    let (first, _r1) = fake.list_as("qa_alpha", false, Some(a));
    until("the listing", going);
    let (second, _r2) = fake.list_as("qa_alpha", false, None);
    settle();
    assert!(ask::stop("first"));
    assert_eq!(first.join().unwrap(), Err(LIST_STOPPED.to_string()));
    assert_eq!(second.join().unwrap().unwrap().tests.len(), 1);
    assert_eq!(fake.starts(), 2);
}

#[test]
fn a_stopped_ask_waiting_for_anothers_listing_returns_and_leaves_it_going() {
    locks!();
    let fake = Fake::new(Does::Slowly);
    let (first, _r1) = fake.list_as("qa_alpha", false, None);
    until("the listing", going);
    let b = Ask::begin("follower");
    let (second, _r2) = fake.list_as("qa_alpha", false, Some(b));
    thread::sleep(Duration::from_millis(100));
    assert!(ask::stop("follower"));
    assert_eq!(second.join().unwrap(), Err(LIST_STOPPED.to_string()));
    assert_eq!(first.join().unwrap().unwrap().tests.len(), 1);
    assert_eq!(fake.starts(), 1);
}

#[test]
fn the_environments_list_and_the_one_of_every_release_are_apart() {
    locks!();
    let fake = Fake::new(Does::Slowly);
    let (first, _r1) = fake.list_as("qa_alpha", false, None);
    let second = fake.every_release();
    first.join().unwrap().unwrap();
    second.join().unwrap().unwrap();
    assert_eq!(fake.starts(), 2);
}

#[test]
fn a_run_asked_for_and_not_stopped_still_starts() {
    locks!();
    let fake = Fake::new(Does::Lists);
    let id = serde_json::to_string(&[FILE, "Group", "makes a widget"]).unwrap();
    let a = Ask::begin("kept");
    let (show, rx) = collect();
    let started = running::run(&fake.clone_dir(), "qa_alpha", &[id], RunAction::Picked, BrowserMode::Hidden, true, Some(&a), &show, &|args, extra| {
        fake.launch("qa_alpha", args, extra)
    });
    assert!(matches!(started, Ok(RunStart::Started { .. })), "{started:?}");
    let Ok(RunStart::Started { run, .. }) = started else { unreachable!() };
    assert!(rx.iter().any(|e| matches!(e, RunEvent::Done { run: done, .. } if done == run)));
}
