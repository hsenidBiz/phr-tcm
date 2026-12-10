//! The Skill previews commands' testable cores, and the events and bindings they ride on.

use std::sync::{Arc, Mutex};

use serde_json::json;
use v2_lib::commands::skill_previews::{list_previews_in, read_preview_in, remove_preview_in};
use v2_lib::experimental::NOT_ON;
use v2_lib::skills::events;
use v2_lib::skills::page_spec::validate;
use v2_lib::skills::page_store::save;

use crate::serial;

fn store(dir: &std::path::Path, id: &str) {
    let spec = json!({
        "schema": 1,
        "id": id,
        "title": "A page",
        "skill": "phx-test-design",
        "sections": [
            { "block": "confirm_dialog", "source": { "kind": "stand_in", "value": { "question": "Publish?", "detail": "Two pages." } } }
        ]
    });
    let page = validate(&spec).expect("valid spec");
    save(dir, &page, &spec, "2026-12-10T01:02:03+00:00").unwrap();
}

#[test]
fn previews_are_refused_while_experimental_is_off() {
    let tmp = tempfile::tempdir().unwrap();
    let (pages, work) = (tmp.path().join("pages"), tmp.path().join("work"));
    store(&pages, "a");
    assert_eq!(list_previews_in(&pages, false).unwrap_err(), NOT_ON);
    assert_eq!(read_preview_in(&pages, &work, "a", false, |_| true).unwrap_err(), NOT_ON);
    assert_eq!(remove_preview_in(&pages, "a", false).unwrap_err(), NOT_ON);
    assert!(pages.join("a.json").is_file());
}

#[test]
fn list_and_read_when_on() {
    let tmp = tempfile::tempdir().unwrap();
    let (pages, work) = (tmp.path().join("pages"), tmp.path().join("work"));
    store(&pages, "a");
    let listed = list_previews_in(&pages, true).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, "a");
    assert_eq!(read_preview_in(&pages, &work, "a", true, |_| false).unwrap().id, "a");
    assert!(read_preview_in(&pages, &work, "nope", true, |_| false).is_err());
}

#[test]
fn read_marks_installed_from_the_lookup() {
    let tmp = tempfile::tempdir().unwrap();
    let (pages, work) = (tmp.path().join("pages"), tmp.path().join("work"));
    store(&pages, "a");
    assert!(read_preview_in(&pages, &work, "a", true, |n| n == "phx-test-design").unwrap().installed);
    assert!(!read_preview_in(&pages, &work, "a", true, |_| false).unwrap().installed);
}

#[test]
fn remove_tells_listeners() {
    let _g = serial::skill_events();
    let heard = Arc::new(Mutex::new(Vec::<String>::new()));
    let h = heard.clone();
    events::on_page_changed(move |id| h.lock().unwrap().push(id.to_string()));
    let tmp = tempfile::tempdir().unwrap();
    store(tmp.path(), "preview-cmd-test");
    remove_preview_in(tmp.path(), "preview-cmd-test", true).unwrap();
    assert!(!tmp.path().join("preview-cmd-test.json").exists());
    let mine = heard.lock().unwrap().iter().filter(|i| *i == "preview-cmd-test").count();
    assert_eq!(mine, 2, "the save and the remove each say so");
}

#[test]
fn the_event_is_in_the_bindings() {
    let bindings = include_str!("../../../src/bindings.ts");
    assert!(bindings.contains(r#"skillPageChanged: makeEvent<SkillPageChanged>("skill-page-changed")"#));
    for name in ["listSkillPreviews", "readSkillPreview", "removeSkillPreview"] {
        assert!(bindings.contains(name), "{name}");
    }
}
