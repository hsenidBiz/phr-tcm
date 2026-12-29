//! A run's case is the deepest thing the app does on one thread's stack, and
//! in a debug build (`cargo test`, `tauri dev`) every async function's frame
//! keeps a copy of each future it awaits, so the depth grows with every
//! `.await` on a big future in the chain from `run_selection` down to the
//! browser. A test thread has 2 MiB; once the chain used all of it,
//! `autorun_one_browser::a_run_launches_one_browser_and_a_context_per_case`
//! overflowed now and then (`STATUS_STACK_OVERFLOW`), depending on where the
//! stack began.
//!
//! The cure is in the code, not the harness: the big futures on the path are
//! boxed where they are made (a plain function that returns
//! `Box::pin(the_async_fn(..))`, so the awaiting frame keeps a pointer). The
//! driver call itself is not measured here: `Cdp::call_on` sits below it. These
//! tests hold the rest:
//!
//! - the case's own future stays small, so a field added to the runner's
//!   state cannot quietly double what every level above it carries;
//! - the whole path, from `run_selection` to the driver's call, stays inside
//!   half of a default thread's stack, measured from inside the driver.
//!
//! The second one is the exact thing that overflowed, as a number a failure
//! can name instead of an abort.

use crate::common::{self, stack_mark, ScriptedDriver};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use v2_lib::autorun::db_check::DbSource;
use v2_lib::autorun::lease::{Held, Holder};
use v2_lib::autorun::replay::{run_case_reusing_db, run_selection, Browsers};
use v2_lib::autorun::{store, CaseScript, LocalRun};

/// What a test thread is given when nothing sets `RUST_MIN_STACK`.
const DEFAULT_THREAD_STACK: usize = 2 * 1024 * 1024;

/// The most of it a run's path may use, from `run_selection` to the
/// driver's call. The rest belongs to the test harness, the runtime and
/// whatever a deeper action adds below the driver.
const PATH_BUDGET: usize = DEFAULT_THREAD_STACK / 2;

/// The most the case's own future may be (`run_case_reusing_db`), in bytes.
/// It was about 16 KiB when this was written; the bound leaves room to grow
/// but not to double.
const CASE_FUTURE_BUDGET: usize = 24 * 1024;

fn script() -> CaseScript {
    serde_json::from_value(serde_json::json!({
        "case_id": 1,
        "title": "case 1",
        "steps": [
            { "step_number": 1, "actions": [
                { "kind": "navigate", "url": "https://app.example/page" },
                { "kind": "click", "selector": { "css": "#go" } },
                { "kind": "fill", "selector": { "css": "#name" }, "value": "x" },
                { "kind": "expect_visible", "selector": { "css": "#done" } },
                { "kind": "check_text", "value": "ok" }
            ] },
        ]
    }))
    .unwrap()
}

/// A page that answers the way `FakePage` does, and loads on `navigate`.
fn driver() -> ScriptedDriver {
    let mut d = common::FakePage::default().driver();
    d.on_call_events.push((
        "Page.navigate".into(),
        v2_lib::browser::cdp::Event {
            method: "Page.lifecycleEvent".into(),
            params: serde_json::json!({ "frameId": "F", "loaderId": "L", "name": "load" }),
        },
    ));
    d
}

#[tokio::test]
async fn the_cases_own_future_stays_small() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = driver();
    let mut lease = Held::new(Holder::Case { run: "run-1".into() }, Duration::from_millis(300));
    let script = script();
    let cancel = AtomicBool::new(false);
    let db = DbSource::default();
    let mut on_step = |_: i32| {};
    let timing = common::quick();
    let future = run_case_reusing_db(
        &mut d, dir.path(), "acme", "Web", &mut lease, &script, None, None, &timing, &cancel, false, None, &db, None, &mut on_step,
    );
    let size = std::mem::size_of_val(&future);
    assert!(
        size <= CASE_FUTURE_BUDGET,
        "the case's future is {size} bytes, over its {CASE_FUTURE_BUDGET}: every frame above it in a debug build carries copies of it, so box the new future that grew it where it is made"
    );
}

/// One browser handed out once, and given back.
struct One {
    driver: Option<ScriptedDriver>,
    returned: Option<ScriptedDriver>,
}

impl Browsers for One {
    type D = ScriptedDriver;
    async fn open(&mut self) -> Result<ScriptedDriver, String> {
        self.driver.take().ok_or_else(|| "no browser left".to_string())
    }
    async fn close(&mut self, d: ScriptedDriver) {
        self.returned = Some(d);
    }
}

#[tokio::test]
async fn a_run_stays_inside_half_a_threads_default_stack() {
    let _leases = crate::serial::account_leases();
    let dir = tempfile::tempdir().unwrap();
    store::save_script(dir.path(), &script()).unwrap();
    let mut d = driver();
    d.stack_from = Some(stack_mark());
    let mut browsers = One { driver: Some(d), returned: None };
    let mut run = LocalRun {
        video_unavailable: false, changed_cases: vec![],
        suite: None,
        id: "run-1".into(),
        pbi_id: 42,
        started_at: "1700000000000".into(),
        cases: vec![],
        mode: "unattended".into(),
        published: None,
        environment: None,
        resets: vec![],
        network_pauses: vec![],
    };
    let cases = vec![(1, "case 1".to_string())];
    run_selection(&mut browsers, Path::new(dir.path()), "Acme", "Web", &mut run, &cases, &common::quick(), &AtomicBool::new(false), &mut |_| {})
        .await
        .unwrap();

    let used = browsers.returned.expect("the browser was given back");
    let calls = used.calls.len();
    assert!(calls > 10, "the case reached the browser ({calls} calls), or this measures nothing");
    assert!(
        used.deepest_stack <= PATH_BUDGET,
        "a run's calls were made under {} bytes of stack, over the {PATH_BUDGET} that keeps it at half of a {DEFAULT_THREAD_STACK}-byte thread: a future on the path grew; box it where it is made",
        used.deepest_stack
    );
}
