use std::sync::{Arc, Mutex};

use v2_lib::experimental::offered;
use v2_lib::skills::events;
use v2_lib::skills::runtime::{library_root, work_root, NOT_READY};

use crate::serial;

#[test]
fn skill_tools_are_offered_only_with_experimental_on_and_basic_mode_off() {
    assert!(offered(true, false));
    assert!(!offered(true, true));
    assert!(!offered(false, false));
    assert!(!offered(false, true));
}

#[test]
fn roots_answer_not_ready_until_setup_sets_them() {
    // No test sets the roots (one binary, set once), so this is always the
    // not-set answer.
    assert_eq!(library_root(), Err(NOT_READY.to_string()));
    assert_eq!(work_root(), Err(NOT_READY.to_string()));
}

#[test]
fn a_workspace_change_reaches_a_sink_once() {
    let _g = serial::skill_events();
    let heard = Arc::new(Mutex::new(Vec::<String>::new()));
    let h = heard.clone();
    events::on_workspace_changed(move |f| h.lock().unwrap().push(f.to_string()));
    events::workspace_changed("skill-runtime-test");
    // Other modules may fire other features at the same time: count ours.
    let ours = heard.lock().unwrap().iter().filter(|f| *f == "skill-runtime-test").count();
    assert_eq!(ours, 1);
}

#[test]
fn an_ask_change_reaches_a_sink() {
    let _g = serial::skill_events();
    let n = Arc::new(Mutex::new(0u32));
    let c = n.clone();
    events::on_ask_changed(move || *c.lock().unwrap() += 1);
    let before = *n.lock().unwrap();
    events::ask_changed();
    assert!(*n.lock().unwrap() > before);
}
