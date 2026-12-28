//! A run never starts in an environment the person did not choose: what the
//! window set up for one environment is refused once another is active.

use crate::agent_environments::two_environments;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use v2_lib::commands::autorun_slots::opening;
use v2_lib::commands::run_environment::{refuse_if_moved, refuse_if_moved_since, ENVIRONMENT_CHANGED};
use v2_lib::environments::set_active;

#[test]
fn the_sentence_is_the_agreed_one() {
    assert_eq!(
        ENVIRONMENT_CHANGED,
        "The environment changed after this run was set up, so nothing was started. Set the run up again."
    );
}

#[test]
fn only_the_environment_the_run_was_set_up_in_is_let_through() {
    let (dir, qa, live) = two_environments();
    set_active(dir.path(), &qa).unwrap();
    assert_eq!(refuse_if_moved(dir.path(), &qa), Ok(()));
    assert_eq!(refuse_if_moved(dir.path(), &live), Err(ENVIRONMENT_CHANGED.to_string()));
    // A window that does not know which environment it shows chose none.
    assert_eq!(refuse_if_moved(dir.path(), ""), Err(ENVIRONMENT_CHANGED.to_string()));
}

#[tokio::test]
async fn a_switch_in_flight_is_waited_for_before_the_environment_is_read() {
    let _a = crate::serial::autorun();
    let (dir, qa, live) = two_environments();
    set_active(dir.path(), &qa).unwrap();
    // What a switch holds from its own look until the move has landed.
    let switching = opening().write().await;
    let done = AtomicBool::new(false);
    let look = async {
        let answer = refuse_if_moved_since(dir.path(), &qa).await;
        done.store(true, Ordering::SeqCst);
        answer
    };
    let land = async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!done.load(Ordering::SeqCst), "read while a switch was in flight");
        set_active(dir.path(), &live).unwrap();
        drop(switching);
    };
    let (answer, ()) = tokio::join!(look, land);
    assert_eq!(answer, Err(ENVIRONMENT_CHANGED.to_string()));
}

/// The text of `name`'s body in `file`.
fn body(file: &str, name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(file);
    let source = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
    let start = source.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("no {name} in {file}"));
    let rest = &source[start..];
    let end = rest.find("\n}\n").unwrap_or(rest.len());
    rest[..end].to_string()
}

/// The commands take an `AppHandle`, so their order is held in the source:
/// each looks at the environment after what makes a switch wait or be
/// refused, and before what signs in or writes.
#[test]
fn every_start_from_the_window_looks_after_its_hold_and_before_it_acts() {
    let cases: [(&str, &str, &str, &str, &str); 10] = [
        ("commands/autorun_replay.rs", "auto_run_replay", "OneAtATime::claim()", "refuse_if_moved_since(", "open_session_refusal_any"),
        ("commands/autorun/open.rs", "auto_run_open_browser", "let mut slot = SESSION.lock().await;\n    let_go_if_gone(&mut slot).await;\n    crate::ai_bridge", "refuse_if_moved(", "open_into("),
        ("commands/autorun/step.rs", "auto_run_step", "SESSION.lock().await", "refuse_if_moved(", "make_persons()"),
        ("commands/autorun/accounts.rs", "auto_run_sign_in", "SESSION.lock().await", "refuse_if_moved(", "make_persons()"),
        ("commands/autorun/accounts.rs", "auto_run_forget_session", "opening().try_read()", "refuse_if_moved(", "forget_session(&"),
        ("commands/autorun/setup.rs", "auto_run_check_preconditions", "SESSION.lock().await", "refuse_if_moved(", "close_other_tabs()"),
        ("commands/autorun/replay.rs", "replay_supervised", "session_slot(n).lock().await", "refuse_if_moved(", "open_if_none("),
        ("commands/autorun_record.rs", "auto_run_record_start", "claim_the_recorder()", "refuse_if_moved_since(", "open_browser("),
        ("commands/autorun_record.rs", "auto_run_try_module_path", "claim_the_recorder()", "refuse_if_moved_since(", "check_in_fresh_browser("),
        ("commands/autorun_record_signin.rs", "auto_run_record_sign_in_start", "claim_the_recorder()", "refuse_if_moved_since(", "open_browser("),
    ];
    for (file, name, hold, look, act) in cases {
        let body = body(file, name);
        let at = |what: &str| body.find(what).unwrap_or_else(|| panic!("{name}: no {what}"));
        assert!(at(hold) < at(look), "{name} looks before it holds");
        assert!(at(look) < at(act), "{name} acts before it looks");
    }
    // The fixture's look is the run's own check, made under the run slot.
    assert!(body("commands/api_templates.rs", "api_fixture_run").contains("|| crate::commands::run_environment::refuse_if_moved(&root, &environment)"));
    // A replay to a step names the environment; the assistant's names none.
    assert!(body("commands/autorun/replay.rs", "auto_run_replay_to_step").contains("Some(&environment)"));
}
