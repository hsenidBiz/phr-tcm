//! Locks for the process-wide state these tests share.
//!
//! When every file under tests/ was a binary of its own, "process-wide"
//! meant one file's tests: a lock local to that file was enough, and a
//! test that assumed nothing else touched a static was right. In one
//! binary two modules can race on the same static, so the lock for each
//! piece of shared state lives here and every module that touches it takes
//! the same one. Tests that only ever touch their own temp dirs, mock
//! servers and values need none of this.
//!
//! LOCK ORDER. A test that takes two or more of these takes them in this
//! order, always, whatever else it holds:
//!
//!     agents()  ->  log_tail()  ->  autorun()
//!
//! and, for a test that runs an API template or a setup fixture:
//!
//!     api_template_run()  ->  activity_log()  ->  held_browsers()
//!         ->  account_leases()
//!
//! and, for a test of the Playwright tab that changes its settings:
//!
//!     app_settings()  ->  modules()  ->  held_browsers()  ->  pw_repo()
//!
//! The locks are plain blocking mutexes in one binary whose tests run on
//! parallel threads, so two tests that take the same pair in opposite orders
//! can each hold one and wait for the other, and the whole suite hangs with
//! no failure message. A new lock goes into this order, here, before a test
//! takes it beside another.

use std::sync::{Mutex, MutexGuard};

/// A test that fails while holding a lock must fail on its own - not
/// poison every later test that shares the lock and bury the real failure
/// under a dozen `PoisonError`s.
fn hold(lock: &'static Mutex<()>) -> MutexGuard<'static, ()> {
    lock.lock().unwrap_or_else(|e| e.into_inner())
}

/// The Azure DevOps pacer (`ado::throttle`): its level, and the hold a
/// server's Retry-After puts on every request. Taken by the tests that set
/// a hold or the level, and by the ones that time requests - a hold banked
/// by another module would otherwise land in the middle of their timing.
pub fn pacer() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The script store's root (`autorun::store::set_root`), the one-at-a-time
/// run and recording claims, and the supervised browser slot. The bridge's
/// page routes answer from all three, so a claim held by one module's test
/// would change another module's answer.
pub fn autorun() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The agent registry (`autorun::agents`): which assistants are connected,
/// their labels and numbers. Taken by every test that registers a caller and
/// calls `agents::clear()` first, and by every test that releases or ends a
/// browser (`release_autorun_browsers`, `release_for_assistant`, a reset): those
/// unbind slots, and a test that had just bound an assistant to one would find
/// it gone. When a test also needs `autorun()`, take this one first.
pub fn agents() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The bridge's record of which PBI each assistant's writing job named
/// (`ai_bridge::forget_writing_jobs` empties all of it). Taken by the tests
/// that begin a job and read it back through `get_tags`, so the one that
/// forgets every job does not land between another's begin and read. Held on
/// its own, never beside another lock.
pub fn writing_jobs() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The `SQLCMD_OVERRIDE` environment variable, which decides where (or
/// whether) sqlcmd is found for everything in the process.
pub fn sqlcmd_env() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The in-memory log tail (`applog::recent`). One test fills it past its
/// bound on purpose, which pushes out any line another test logged and is
/// about to look for.
pub fn log_tail() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The paths files whose case-only duplicate areas were already logged
/// this process (`autorun::nav`'s warned set). Taken by a test that counts
/// those log lines.
pub fn nav_warnings() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The report revision counters (`note_server::revision`): a bump between
/// reading one and rendering a page from it makes the page one ahead.
pub fn report_revisions() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// `activity_log`'s own directory (`activity_log::init`). Taken by any test
/// that points it at a tempdir and reads that tempdir back, AND by every
/// other test that reaches `db::query`'s `run_query` / `run_batch_query` /
/// `run_lookup` - those call `activity_log::record` too now, and without
/// this lock a record from one test's run can land in another test's
/// tempdir mid-assertion (this raced in practice before every db_tests and
/// db_batch test that calls them took the lock).
pub fn activity_log() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The stored database write verdicts (`db::permissions`, in the
/// process-wide cache). Taken by every test that relies on a verdict for a
/// SHIPPED database's login (the dev login preset), and by every test that
/// calls `credentials::forget_all` or `forget_login`: those rightly drop the
/// verdict of every shipped login, so one of them landing mid-test turned
/// another test's dev login read only. A test with its own unique login
/// needs none of this. Taken LAST, after any other lock the test holds;
/// nothing is taken after it.
pub fn db_write_verdicts() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The one-at-a-time API template run slot (`api_templates::runner::claim`):
/// a claim one test holds would make another test's claim come back `None`.
pub fn api_template_run() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The guide's once-per-run published answer (`guide::forget_published`)
/// and its one-at-a-time download claim: a cached answer from one test
/// would be another test's answer, and a claim held by one would refuse
/// another's download.
pub fn guide() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The account leases (`autorun::lease`): one sign-in per account at a
/// time, process-wide. Taken by every test that takes, waits for or looks
/// at a lease, so a count or a wait in one test never meets another's.
pub fn account_leases() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The held signed-in template browsers (`api_templates::held`): one per
/// (environment, account), process-wide. A test that also takes or reads a
/// lease takes this first, then `account_leases`. Also taken by every test
/// that reaches `held::close_all` (`close_autorun_browsers`, a successful
/// `set_active_with`) or `held::give_way` (a fixture or a cleanup run,
/// through `account_lease`), after `autorun`, `api_template_run` and
/// `activity_log` where it takes those: it would close another test's held
/// browser mid-test.
///
/// Also the registry of live browser trees (`browser::tree`), which
/// `close_autorun_browsers` ends whole: taken by every test that puts a
/// tree in it or reads it, so one test's exit path never ends another's.
pub fn held_browsers() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The machine-wide extras switch
/// (`extras::set_unlocked`), and the folder `extras::init`
/// points them at - set at most once for the whole binary.
pub fn extras() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The machine reads as unlocked while this is held: the extras lock is
/// taken (so the extras test, which needs it locked, waits) and the switch
/// is published in memory, then put back on drop. A test that needs the
/// held-back module takes this FIRST - before `modules()` or `crystal()` -
/// since the extras test takes the extras lock before the modules one.
pub struct Unlocked(#[allow(dead_code)] MutexGuard<'static, ()>);

pub fn crystal_on() -> Unlocked {
    let guard = extras();
    v2_lib::extras::set_unlocked_in_memory(true);
    Unlocked(guard)
}

impl Drop for Unlocked {
    fn drop(&mut self) {
        v2_lib::extras::set_unlocked_in_memory(false);
    }
}

/// Where the writing style lives (`writing_style::set_dir`). Every test that
/// reads the writing guide takes it: a style one test switches on would
/// otherwise replace the standard sections another test is looking for.
pub fn writing_style() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The app's settings (`app_settings::current` / `update`) and the folder
/// `app_settings::init` points them at, set at most once for the whole
/// binary. Taken by every test that turns a setting or reads one a test
/// turns (Pause before each action, through `Timing::supervised` and
/// `replay_timing`), after `autorun` where it takes that.
pub fn app_settings() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The Playwright tab's one run slot (`pw_repo::process`): taken by every
/// test that starts a repo command, or ends one through the exit path, after
/// `held_browsers`: `close_autorun_browsers` ends a running one (`stop_all`).
pub fn pw_repo() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The one-slot registry of the unattended run's wait for the company
/// network (`autorun::network::waits`): a wait one test begins would be
/// another test's `current()`.
pub fn network_waits() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The process-wide module choice (`modules::init` / `set` / `current`).
pub fn modules() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The one open Crystal Reports report (`crystal`'s state): opening one
/// replaces whatever another test had open, mid-test.
pub fn crystal() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// What each browser slot was last told of its side menu (`autorun::page_compact`):
/// a test that compares two answers takes this, and `forget`s its slot first.
/// The route tests that reset, release or start a browser forget the same slots,
/// and they hold `autorun()`: a test that reads the memory takes both, this one first.
pub fn page_menu() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The assistant's sign-in attempt counts (`autorun::signin_attempts`): one
/// count per account per sign-in problem, process-wide. Taken by every test
/// that takes, closes or empties them, so one test's count never meets
/// another's. Taken LAST: a test that holds another lock (`autorun()`,
/// `held_browsers()`, `account_leases()`) takes this one after it, never before.
pub fn sign_in_attempts() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The running mark (`upload_journal::mark_running`): process-wide, keyed by
/// organization and PBI, so a test that reads a journal for a key another
/// test marks as running takes this. Held alone.
pub fn upload_journal() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The running sign-in trial (`autorun::signin_trial`). Held alone.
pub fn sign_in_trial() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The skill install claim (`skills::install`): one install at a time,
/// process-wide, so a claim held by one test would refuse another's install.
/// Taken by every test that installs. Held alone.
pub fn skills() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The skill event sinks (`skills::events`): process-wide lists, so a sink a
/// test adds hears every later fire. Taken by tests that add one. Held alone.
pub fn skill_events() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The one-slot pending question (`skills::ask`): process-wide, so every test
/// that raises or answers one takes this. Held alone.
pub fn skill_ask() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}

/// The Skill Finder's claim and its session cache key
/// (`cache::keys::skill_finder_listing`). Held alone.
pub fn skill_finder() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    hold(&L)
}
