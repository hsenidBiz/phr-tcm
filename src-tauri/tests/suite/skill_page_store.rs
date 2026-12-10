use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use v2_lib::skills::page_spec::validate;
use v2_lib::skills::page_store::{list, pages_dir, read, remove, save, Saved, MAX_PAGES, PAGES_FULL};
use v2_lib::skills::runtime::{pages_root, NOT_READY};
use v2_lib::skills::events;

use crate::serial;

fn spec(id: &str) -> Value {
    json!({
        "schema": 1,
        "id": id,
        "title": "A page",
        "skill": "phx-test-design",
        "sections": [
            { "block": "confirm_dialog", "source": { "kind": "stand_in", "value": { "question": "Publish?", "detail": "Two pages." } } }
        ]
    })
}

fn save_id(dir: &std::path::Path, id: &str, now: &str) -> Result<Saved, String> {
    let json = spec(id);
    let page = validate(&json).expect("valid spec");
    save(dir, &page, &json, now)
}

#[test]
fn save_then_list_and_read() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    assert!(matches!(save_id(dir, "one", "2026-12-10T01:02:03+00:00"), Ok(Saved::New)));
    let all = list(dir);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].0, "one");
    let stored = read(dir, "one").unwrap();
    assert_eq!(stored.defined_at, "2026-12-10T01:02:03+00:00");
    assert_eq!(stored.spec, spec("one"));
    assert!(dir.join("one.json").is_file());
}

#[test]
fn same_id_replaces() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    save_id(dir, "one", "2026-12-10T01:00:00+00:00").unwrap();
    assert!(matches!(save_id(dir, "one", "2026-12-10T02:00:00+00:00"), Ok(Saved::Replaced)));
    assert_eq!(list(dir).len(), 1);
    assert_eq!(read(dir, "one").unwrap().defined_at, "2026-12-10T02:00:00+00:00");
}

#[test]
fn the_fiftieth_page_is_the_last_new_one() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    for i in 0..MAX_PAGES {
        save_id(dir, &format!("p{i}"), "t").unwrap();
    }
    assert_eq!(save_id(dir, "p-extra", "t").err(), Some(PAGES_FULL.to_string()));
    assert!(matches!(save_id(dir, "p0", "t2"), Ok(Saved::Replaced)));
    assert_eq!(list(dir).len(), MAX_PAGES);
}

#[test]
fn no_temp_file_is_left() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    save_id(dir, "a", "t").unwrap();
    save_id(dir, "b", "t").unwrap();
    save_id(dir, "a", "t2").unwrap();
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, vec!["a.json", "b.json"]);
}

#[test]
fn remove_deletes_and_refuses_unknown() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("pages");
    std::fs::create_dir_all(&dir).unwrap();
    let outside = tmp.path().join("a.json");
    std::fs::write(&outside, "keep").unwrap();
    save_id(&dir, "x", "t").unwrap();
    remove(&dir, "x").unwrap();
    assert!(!dir.join("x.json").exists());
    assert_eq!(remove(&dir, "x"), Err("\"x\" is not a preview page".to_string()));
    assert_eq!(remove(&dir, "../a"), Err("\"../a\" is not a preview page".to_string()));
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "keep");
}

#[test]
fn a_corrupt_file_lists_as_a_problem() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    std::fs::write(dir.join("bad.json"), "{").unwrap();
    save_id(dir, "good", "t").unwrap();
    let all = list(dir);
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].0, "bad");
    assert!(all[0].1.is_err());
    assert_eq!(all[1].0, "good");
    assert!(all[1].1.is_ok());
}

#[test]
fn listeners_hear_save_and_remove() {
    let _g = serial::skill_events();
    let heard = Arc::new(Mutex::new(Vec::<String>::new()));
    let h = heard.clone();
    events::on_page_changed(move |id| h.lock().unwrap().push(id.to_string()));
    let tmp = tempfile::tempdir().unwrap();
    save_id(tmp.path(), "page-store-test", "t").unwrap();
    remove(tmp.path(), "page-store-test").unwrap();
    let mine: Vec<String> = heard
        .lock()
        .unwrap()
        .iter()
        .filter(|i| *i == "page-store-test")
        .cloned()
        .collect();
    assert_eq!(mine, vec!["page-store-test", "page-store-test"]);
}

#[test]
fn pages_live_in_their_own_folder() {
    let p = std::path::Path::new("somewhere");
    assert_eq!(pages_dir(p), p.join("skill-pages"));
    assert_eq!(pages_root(), Err(NOT_READY.to_string()));
}

#[test]
fn a_device_name_is_refused_before_the_disk() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(read(tmp.path(), "nul").err(), Some("\"nul\" is not a preview page".to_string()));
    assert_eq!(remove(tmp.path(), "com1"), Err("\"com1\" is not a preview page".to_string()));
}

#[test]
fn concurrent_defines_cannot_pass_the_cap() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = Arc::new(tmp.path().to_path_buf());
    let handles: Vec<_> = (0..(MAX_PAGES + 30))
        .map(|i| {
            let dir = dir.clone();
            std::thread::spawn(move || save_id(&dir, &format!("c{i}"), "t").is_ok())
        })
        .collect();
    let saved = handles.into_iter().map(|h| h.join().unwrap()).filter(|ok| *ok).count();
    assert_eq!(saved, MAX_PAGES);
    assert_eq!(list(&dir).len(), MAX_PAGES);
}
