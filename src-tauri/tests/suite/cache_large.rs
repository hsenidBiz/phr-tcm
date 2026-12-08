//! The cache's large-value tier (src/cache): a value of
//! `keys::LARGE_VALUE_MIN` bytes or more lives in a file of its own in the
//! `cache/` folder beside `cache.json`, which keeps only a marker. Every case
//! opens its own `Store` on its own directory.

use std::path::{Path, PathBuf};

use v2_lib::cache::{keys, now_ms, Store};

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("tcm-cache-large-{tag}-{nanos}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Over a megabyte once serialized: the size of the listing that started this.
fn big() -> Vec<String> {
    (0..20_000).map(|i| format!("{i:05} {}", "x".repeat(60))).collect()
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir.join("cache")).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default()
}

fn cache_json_len(dir: &Path) -> u64 {
    std::fs::metadata(dir.join("cache.json")).unwrap().len()
}

#[test]
fn a_big_value_survives_a_restart_and_leaves_cache_json_small() {
    let dir = temp_dir("restart");
    let value = big();
    assert!(serde_json::to_string(&value).unwrap().len() > 1024 * 1024);
    let store = Store::open(Some(&dir));
    store.put(&big_key(), &value);
    store.put("small", &7u32);
    // Read back at once, from its file.
    assert_eq!(store.get::<Vec<String>>(&big_key()).unwrap(), value);
    drop(store);

    assert!(cache_json_len(&dir) < 64 * 1024, "cache.json holds a marker, not the value");
    assert_eq!(files_in(&dir).len(), 1);

    let store = Store::open(Some(&dir));
    assert_eq!(store.get::<Vec<String>>(&big_key()).unwrap(), value);
    assert_eq!(store.get::<u32>("small"), Some(7));
}

#[test]
fn a_big_value_obeys_fresh_and_a_small_one_stays_in_cache_json() {
    let dir = temp_dir("fresh");
    let store = Store::open(Some(&dir));
    store.put(&big_key(), &big());
    store.put("small", &vec!["a".to_string()]);
    store.flush();
    assert_eq!(store.fresh::<Vec<String>>(&big_key(), 60_000).unwrap().len(), 20_000);
    assert!(store.fresh::<Vec<String>>(&big_key(), 0).is_none(), "a zero TTL makes it stale");
    assert_eq!(store.get::<Vec<String>>(&big_key()).unwrap().len(), 20_000, "get still serves it");
    assert!(store.get::<u32>(&big_key()).is_none(), "a wrong shape is a miss");
    assert_eq!(files_in(&dir).len(), 1, "only the big one has a file");
}

#[test]
fn forgetting_or_replacing_a_big_value_removes_its_file() {
    let dir = temp_dir("forget");
    let store = Store::open(Some(&dir));
    store.put(&big_key(), &big());
    assert_eq!(files_in(&dir).len(), 1);
    // Replaced by a small value: the file has no owner.
    store.put(&big_key(), &1u32);
    assert!(files_in(&dir).is_empty());
    assert_eq!(store.get::<u32>(&big_key()), Some(1));

    store.put(&big_key(), &big());
    assert_eq!(files_in(&dir).len(), 1);
    store.forget(&big_key());
    assert!(files_in(&dir).is_empty());
    assert!(store.get::<Vec<String>>(&big_key()).is_none());
}

#[test]
fn clear_removes_the_files() {
    let dir = temp_dir("clear");
    let store = Store::open(Some(&dir));
    store.put(&big_key(), &big());
    store.clear();
    assert!(files_in(&dir).is_empty());
    assert!(store.get::<Vec<String>>(&big_key()).is_none());
    drop(store);
    assert!(Store::open(Some(&dir)).get::<Vec<String>>(&big_key()).is_none());
}

#[test]
fn a_different_account_signing_in_removes_the_files() {
    let dir = temp_dir("claim");
    let store = Store::open(Some(&dir));
    store.claim_for(Some("a@example.com"));
    store.put(&big_key(), &big());
    assert_eq!(files_in(&dir).len(), 1);
    assert!(!store.claim_for(Some("a@example.com")), "the same account keeps it");
    assert_eq!(files_in(&dir).len(), 1);
    assert!(store.claim_for(Some("b@example.com")));
    assert!(files_in(&dir).is_empty());
    assert!(store.get::<Vec<String>>(&big_key()).is_none());

    // So does a sign-in that could not name its account.
    store.put(&big_key(), &big());
    assert!(store.claim_for(None));
    assert!(files_in(&dir).is_empty());
}

#[test]
fn a_second_clones_listing_removes_the_first_ones_file() {
    let dir = temp_dir("evict");
    let store = Store::open(Some(&dir));
    store.put(&keys::pw_list("C:/one"), &big());
    let first = files_in(&dir);
    assert_eq!(first.len(), 1);
    store.put(&keys::pw_list("C:/two"), &big());
    let now = files_in(&dir);
    assert_eq!(now.len(), 1, "one clone's listing on disk at a time");
    assert_ne!(now, first);
    assert!(store.get::<Vec<String>>(&keys::pw_list("C:/one")).is_none());
    assert_eq!(store.get::<Vec<String>>(&keys::pw_list("C:/two")).unwrap().len(), 20_000);
}

#[test]
fn a_marker_whose_file_was_deleted_is_a_miss_not_a_panic() {
    let dir = temp_dir("missing");
    let store = Store::open(Some(&dir));
    store.put(&big_key(), &big());
    store.put("small", &1u32);
    store.flush();
    for f in files_in(&dir) {
        std::fs::remove_file(f).unwrap();
    }
    // While the store is open.
    assert!(store.get::<Vec<String>>(&big_key()).is_none());
    assert!(store.fresh::<Vec<String>>(&big_key(), 60_000).is_none());
    drop(store);
    // And when it loads again: the dead marker is dropped from cache.json.
    let store = Store::open(Some(&dir));
    assert!(store.get::<Vec<String>>(&big_key()).is_none());
    assert_eq!(store.get::<u32>("small"), Some(1));
    store.put(&big_key(), &big());
    assert_eq!(store.get::<Vec<String>>(&big_key()).unwrap().len(), 20_000);
}

#[test]
fn a_file_nothing_points_at_is_removed_as_the_store_loads() {
    let dir = temp_dir("orphan");
    let store = Store::open(Some(&dir));
    store.put(&big_key(), &big());
    store.put("small", &1u32);
    drop(store);
    let folder = dir.join("cache");
    std::fs::write(folder.join("deadbeef.json"), "[1,2,3]").unwrap();
    std::fs::write(folder.join("deadbeef.json.7.tmp"), "[1").unwrap();
    assert_eq!(files_in(&dir).len(), 3);

    let store = Store::open(Some(&dir));
    assert_eq!(files_in(&dir).len(), 1, "only the big value's own file is left");
    assert_eq!(store.get::<Vec<String>>(&big_key()).unwrap().len(), 20_000);

    // With no cache.json at all, every file there is an orphan.
    drop(store);
    std::fs::remove_file(dir.join("cache.json")).unwrap();
    let store = Store::open(Some(&dir));
    assert!(files_in(&dir).is_empty());
    assert!(store.get::<Vec<String>>(&big_key()).is_none());
}

#[test]
fn a_kept_listing_past_its_age_is_dropped_with_its_file() {
    let dir = temp_dir("age");
    let key = keys::pw_list("C:/old");
    let store = Store::open(Some(&dir));
    let day = 24 * 60 * 60 * 1000;
    store.put_at(&key, &big(), now_ms() - 31 * day);
    assert!(store.get::<Vec<String>>(&key).is_none(), "past PW_LIST_MAX_AGE_MS it is no longer kept");
    assert!(files_in(&dir).is_empty());

    store.put_at(&key, &big(), now_ms() - 29 * day);
    assert!(store.fresh::<Vec<String>>(&key, keys::PW_LIST_MAX_AGE_MS).is_some());
    drop(store);
    assert!(Store::open(Some(&dir)).fresh::<Vec<String>>(&key, keys::PW_LIST_MAX_AGE_MS).is_some());
}

#[test]
fn a_memory_only_store_keeps_a_big_value_in_memory() {
    let store = Store::open(None);
    store.put(&big_key(), &big());
    assert_eq!(store.get::<Vec<String>>(&big_key()).unwrap().len(), 20_000);
    store.forget(&big_key());
    assert!(store.get::<Vec<String>>(&big_key()).is_none());
}

fn big_key() -> String {
    keys::pw_list("C:/big")
}

#[test]
fn only_a_key_that_opts_in_goes_to_a_file() {
    let dir = temp_dir("optin");
    let store = Store::open(Some(&dir));
    // Over the threshold, but not a listing: it stays in cache.json, and
    // update works on it as ever.
    store.put("tags:org/project", &big());
    store.flush();
    assert!(files_in(&dir).is_empty());
    assert!(cache_json_len(&dir) > 1024 * 1024);
    store.update::<Vec<String>>("tags:org/project", |v| {
        v.push("new".into());
        true
    });
    assert_eq!(store.get::<Vec<String>>("tags:org/project").unwrap().len(), 20_001);
}

#[test]
fn a_wipe_with_nothing_cached_still_removes_stray_files() {
    let dir = temp_dir("stray");
    let store = Store::open(Some(&dir));
    assert!(store.claim_for(None));
    std::fs::create_dir_all(dir.join("cache")).unwrap();
    std::fs::write(dir.join("cache").join("stray.json"), "[]").unwrap();
    assert!(!store.claim_for(None), "nothing to drop");
    assert!(files_in(&dir).is_empty());
}
