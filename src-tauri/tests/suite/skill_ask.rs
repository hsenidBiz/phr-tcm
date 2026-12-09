use std::time::Duration;

use v2_lib::skills::ask::{
    self, ask, answer, parse_new_ask, AskAnswer, AskKind, AskOutcome, NewAsk, ASK_TIMEOUT_SECS,
    PUBLISH_CONFIRM_SECS, STALE, TIMED_OUT,
};

use crate::serial;

fn question(title: &str) -> NewAsk {
    NewAsk {
        feature: None,
        kind: AskKind::Confirm,
        title: title.to_string(),
        text: "Go ahead?".to_string(),
        files: vec![],
        payload: serde_json::Value::Null,
    }
}

async fn wait_pending() -> ask::PendingAsk {
    for _ in 0..200 {
        if let Some(p) = ask::pending() {
            return p;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("no question was raised");
}

#[tokio::test]
async fn answered_before_timeout() {
    let _g = serial::skill_ask();
    let waiter = tokio::spawn(ask(question("t"), Duration::from_secs(5)));
    let p = wait_pending().await;
    assert_eq!(p.title, "t");
    answer(p.id, AskAnswer { yes: true, text: Some("ok".into()) }).unwrap();
    assert_eq!(
        waiter.await.unwrap(),
        AskOutcome::Answered { yes: true, text: Some("ok".into()) }
    );
    assert!(ask::pending().is_none());
}

#[tokio::test]
async fn times_out() {
    let _g = serial::skill_ask();
    let out = ask(question("t"), Duration::from_millis(50)).await;
    assert_eq!(out, AskOutcome::TimedOut);
    assert!(ask::pending().is_none());
}

#[tokio::test]
async fn second_ask_is_busy() {
    let _g = serial::skill_ask();
    let first = tokio::spawn(ask(question("one"), Duration::from_secs(5)));
    let p = wait_pending().await;
    assert_eq!(ask(question("two"), Duration::from_secs(5)).await, AskOutcome::Busy);
    // The first is untouched by the refused second.
    assert_eq!(ask::pending().map(|x| x.id), Some(p.id));
    answer(p.id, AskAnswer { yes: false, text: None }).unwrap();
    assert_eq!(first.await.unwrap(), AskOutcome::Answered { yes: false, text: None });
}

#[tokio::test]
async fn stale_id_refused() {
    let _g = serial::skill_ask();
    let waiter = tokio::spawn(ask(question("t"), Duration::from_secs(5)));
    let p = wait_pending().await;
    assert_eq!(answer(p.id + 1, AskAnswer { yes: true, text: None }), Err(STALE.to_string()));
    assert_eq!(ask::pending().map(|x| x.id), Some(p.id));
    answer(p.id, AskAnswer { yes: true, text: None }).unwrap();
    assert_eq!(waiter.await.unwrap(), AskOutcome::Answered { yes: true, text: None });
}

#[tokio::test]
async fn raising_and_answering_fire_the_sink_without_deadlock() {
    let _g = serial::skill_events();
    let _a = serial::skill_ask();
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let c = calls.clone();
    // Reads the store, as the app's sink does: hangs if a fire happened under the slot lock.
    v2_lib::skills::events::on_ask_changed(move || {
        let _ = ask::pending();
        c.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });
    let waiter = tokio::spawn(ask(question("t"), Duration::from_secs(5)));
    let p = wait_pending().await;
    answer(p.id, AskAnswer { yes: true, text: None }).unwrap();
    waiter.await.unwrap();
    assert!(calls.load(std::sync::atomic::Ordering::SeqCst) >= 2);
}

#[tokio::test]
async fn a_dropped_ask_clears_the_slot() {
    let _g = serial::skill_ask();
    let waiter = tokio::spawn(ask(question("t"), Duration::from_secs(5)));
    let p = wait_pending().await;
    waiter.abort();
    let _ = waiter.await;
    assert!(ask::pending().is_none());
    assert_eq!(answer(p.id, AskAnswer { yes: true, text: None }), Err(STALE.to_string()));
}

#[tokio::test]
async fn ids_increase() {
    let _g = serial::skill_ask();
    let a = tokio::spawn(ask(question("a"), Duration::from_secs(5)));
    let first = wait_pending().await;
    answer(first.id, AskAnswer { yes: true, text: None }).unwrap();
    a.await.unwrap();
    let b = tokio::spawn(ask(question("b"), Duration::from_secs(5)));
    let second = wait_pending().await;
    assert!(first.id >= 1 && second.id > first.id);
    answer(second.id, AskAnswer { yes: true, text: None }).unwrap();
    b.await.unwrap();
}

#[test]
fn the_assistant_cannot_raise_a_publish_question() {
    assert!(parse_new_ask(r#"{"kind":"publish","title":"x"}"#).is_err());
    assert!(parse_new_ask(r#"{"kind":"confirm","title":"t","answer":{"yes":true}}"#).is_ok());
    assert!(parse_new_ask(r#"{"kind":"review","title":"t","text":"x"}"#).is_ok());
    assert!(parse_new_ask(r#"{"kind":"confirm"}"#).is_err());
    assert!(parse_new_ask("not json").is_err());
}

#[test]
fn a_question_names_only_files_inside_a_workspace() {
    let with = |files: &str| format!(r#"{{"kind":"review","title":"t","feature":"f","files":{files}}}"#);
    assert!(parse_new_ask(&with(r#"["../x"]"#)).is_err());
    assert!(parse_new_ask(&with(r#"["/abs/x"]"#)).is_err());
    assert!(parse_new_ask(&with(r#"["C:/x"]"#)).is_err());
    assert!(parse_new_ask(&with(r#"["con.md"]"#)).is_err());
    let ok = parse_new_ask(&with(r#"["a/b.md"]"#)).unwrap();
    assert_eq!(ok.files, vec!["a/b.md".to_string()]);
    // Files need a workspace to be checked against.
    let err = parse_new_ask(r#"{"kind":"review","title":"t","files":["a.md"]}"#).unwrap_err();
    assert_eq!(err, "files need feature, the workspace skill_setup returned");
}

#[test]
fn a_bridge_body_cannot_fill_the_payload() {
    let q = parse_new_ask(r#"{"kind":"review","title":"t","payload":{"a":1}}"#).unwrap();
    assert_eq!(q.payload, serde_json::Value::Null);
}

#[test]
fn a_question_is_capped() {
    let fifty: Vec<String> = (0..50).map(|i| format!("\"f{i}.md\"")).collect();
    let ok = format!(r#"{{"kind":"review","title":"t","feature":"f","files":[{}]}}"#, fifty.join(","));
    assert_eq!(parse_new_ask(&ok).unwrap().files.len(), 50);
    let long = "x".repeat(20_001);
    assert!(parse_new_ask(&format!(r#"{{"kind":"review","title":"t","text":"{long}"}}"#)).is_err());
    let at_cap = "x".repeat(20_000);
    assert!(parse_new_ask(&format!(r#"{{"kind":"review","title":"t","text":"{at_cap}"}}"#)).is_ok());
    let files: Vec<String> = (0..51).map(|i| format!("\"f{i}.md\"")).collect();
    let body = format!(r#"{{"kind":"review","title":"t","feature":"f","files":[{}]}}"#, files.join(","));
    assert!(parse_new_ask(&body).is_err());
}

#[test]
fn constants() {
    // The proxy gives up on a bridge call after 300 s (mcp/bridge.rs): a
    // question must end, and a publish confirm before the ask it sits in.
    const _: () = assert!(ASK_TIMEOUT_SECS < 300 && PUBLISH_CONFIRM_SECS < 300);
    const _: () = assert!(PUBLISH_CONFIRM_SECS < ASK_TIMEOUT_SECS);
    // The reads and writes after the yes (up to 20 tries per attachment, the pages) need room too.
    assert_eq!(PUBLISH_CONFIRM_SECS, 150);
    assert!(TIMED_OUT.contains("answer in Test Case Manager"));
}

/// A yes must come from the person at the window. Nothing but the webview
/// command may answer a question: no route, no tool, no other module.
#[test]
fn only_the_webview_command_answers() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut stack = vec![root.clone()];
    let mut scanned = 0;
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if !path.extension().is_some_and(|e| e == "rs") {
                continue;
            }
            let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
            if rel == "commands/skill_ask.rs" {
                continue;
            }
            scanned += 1;
            let src = std::fs::read_to_string(&path).unwrap();
            let names_answer = src.contains("ask::answer")
                || src.contains("ask::*")
                || src.split("ask::{").skip(1).any(|r| r.split('}').next().unwrap_or("").split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == "answer" || w == "*"));
            assert!(!names_answer, "{rel} must not answer a question - only commands/skill_ask.rs may");
        }
    }
    assert!(scanned > 40, "only {scanned} files scanned - is the walk looking in src/?");
}
