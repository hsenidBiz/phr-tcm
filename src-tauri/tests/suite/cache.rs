//! The app's one Rust-side cache (src/cache). Every case opens its own
//! `Store` on its own directory, so nothing here shares state with the
//! process-global store or with another case - no "whoever initialised
//! first wins" races.

use std::time::Duration;

use v2_lib::cache::{keys, Store};

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("tcm-cache-{tag}-{nanos}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_stored_value_reads_back_fresh_and_stale() {
    let store = Store::open(Some(&temp_dir("fresh")));
    store.put("k", &vec!["smoke".to_string(), "regression".to_string()]);

    assert_eq!(store.fresh::<Vec<String>>("k", 60_000).unwrap(), vec!["smoke", "regression"]);
    // A zero TTL makes everything stale - but `get` still serves it, which
    // is what the AI bridge relies on to never issue a request of its own.
    assert!(store.fresh::<Vec<String>>("k", 0).is_none());
    assert_eq!(store.get::<Vec<String>>("k").unwrap().len(), 2);
}

#[test]
fn any_serde_type_round_trips_and_a_wrong_shape_is_a_miss() {
    #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    struct Suite {
        plan_id: i32,
        name: String,
    }
    let store = Store::open(Some(&temp_dir("typed")));
    store.put("suite", &Suite { plan_id: 9, name: "P".into() });

    assert_eq!(store.get::<Suite>("suite"), Some(Suite { plan_id: 9, name: "P".into() }));
    assert!(store.get::<Vec<String>>("suite").is_none());
}

#[test]
fn an_unknown_key_is_simply_absent() {
    let store = Store::open(Some(&temp_dir("absent")));
    assert!(store.get::<Vec<String>>("nobody").is_none());
    assert!(store.fresh::<Vec<String>>("nobody", 60_000).is_none());
}

#[test]
fn values_survive_a_restart() {
    let dir = temp_dir("restart");
    Store::open(Some(&dir)).put("k", &42u32);
    assert_eq!(Store::open(Some(&dir)).get::<u32>("k"), Some(42));
}

/// Changes land in memory at once and reach the file behind the caller,
/// without a flush or a drop.
#[test]
fn a_change_reaches_the_file_on_its_own() {
    let dir = temp_dir("behind");
    let store = Store::open(Some(&dir));
    store.put("k", &"written-behind");
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let raw = std::fs::read_to_string(dir.join("cache.json")).unwrap_or_default();
        if raw.contains("written-behind") && store.disk_writes() == 1 {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "the writer never wrote the change");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Every change used to rewrite the whole file on the caller's thread. A
/// burst - a sweep caching dozens of suites - is now one write.
#[test]
fn a_burst_of_changes_is_written_once() {
    let dir = temp_dir("burst");
    let store = Store::open(Some(&dir));
    for i in 0..100u32 {
        store.put(&format!("k{i}"), &i);
    }
    store.flush();
    // One write, or two if this machine stalled for a whole window mid-burst.
    assert!(store.disk_writes() <= 2, "{} writes for one burst", store.disk_writes());
    assert_eq!(Store::open(Some(&dir)).get::<u32>("k99"), Some(99));
}

#[test]
fn a_dropped_store_writes_what_is_pending() {
    let dir = temp_dir("drop");
    {
        let store = Store::open(Some(&dir));
        store.put("a", &1u8);
        store.put("b", &2u8);
    }
    let reopened = Store::open(Some(&dir));
    assert_eq!(reopened.get::<u8>("a"), Some(1));
    assert_eq!(reopened.get::<u8>("b"), Some(2));
}

/// A wipe must be on disk before anyone acts on it - including entries
/// still waiting for the writer, which must not land afterwards.
#[test]
fn a_sign_in_wipe_is_on_disk_when_the_claim_returns() {
    let dir = temp_dir("wipe-now");
    let store = Store::open(Some(&dir));
    store.claim_for(Some("first@example.com"));
    store.put("theirs", &"secret-plan");
    store.claim_for(Some("second@example.com"));
    let raw = std::fs::read_to_string(dir.join("cache.json")).unwrap();
    assert!(!raw.contains("secret-plan"), "{raw}");
    std::thread::sleep(Duration::from_millis(600)); // past the write window
    let raw = std::fs::read_to_string(dir.join("cache.json")).unwrap();
    assert!(!raw.contains("secret-plan"), "{raw}");
}

#[test]
fn a_memory_only_store_never_writes() {
    let store = Store::open(None);
    store.put("k", &1u8);
    store.flush();
    assert_eq!(store.disk_writes(), 0);
    assert_eq!(store.get::<u8>("k"), Some(1));
}

#[test]
fn forget_removes_a_value_from_memory_and_disk() {
    let dir = temp_dir("forget");
    let store = Store::open(Some(&dir));
    store.put("k", &1u8);
    store.flush();
    assert_eq!(Store::open(Some(&dir)).get::<u8>("k"), Some(1));
    store.forget("k");
    assert!(store.get::<u8>("k").is_none());
    store.flush();
    assert!(Store::open(Some(&dir)).get::<u8>("k").is_none());
}

/// An update is new knowledge, not a refresh: the entry keeps the age of
/// its last real fetch, so the scheduled refetch still happens.
#[test]
fn update_changes_the_value_but_not_its_age_and_never_seeds_a_cold_key() {
    let dir = temp_dir("update");
    std::fs::write(
        dir.join("cache.json"),
        r#"{"owner":null,"entries":{"k":{"value":["a"],"at_ms":1}}}"#,
    )
    .unwrap();
    let store = Store::open(Some(&dir));

    store.update::<Vec<String>>("cold", |v| {
        v.push("x".into());
        true
    });
    assert!(store.get::<Vec<String>>("cold").is_none(), "a half list must not look authoritative");

    store.update::<Vec<String>>("k", |v| {
        v.push("b".into());
        true
    });
    assert_eq!(store.get::<Vec<String>>("k").unwrap(), vec!["a", "b"]);
    assert!(store.fresh::<Vec<String>>("k", 60_000).is_none(), "still aged from 1970");
    store.flush();
    assert_eq!(Store::open(Some(&dir)).get::<Vec<String>>("k").unwrap(), vec!["a", "b"]);
}

/// The session tier holds values as they are - no serde round trip, so a
/// type with `#[serde(skip)]` fields (TestPlan) loses nothing - and it
/// never reaches the disk.
#[test]
fn session_values_stay_in_memory_whole() {
    #[derive(Clone, Debug, PartialEq)]
    struct Tree(Vec<i32>); // deliberately not serde at all

    let dir = temp_dir("session");
    let store = Store::open(Some(&dir));
    store.session_put("tree", Tree(vec![1, 2]));

    assert_eq!(store.session_fresh::<Tree>("tree", Duration::from_secs(600)), Some(Tree(vec![1, 2])));
    assert!(store.session_fresh::<Tree>("tree", Duration::ZERO).is_none());
    assert!(store.session_fresh::<String>("tree", Duration::from_secs(600)).is_none());
    assert!(Store::open(Some(&dir)).session_fresh::<Tree>("tree", Duration::from_secs(600)).is_none());
}

/// Keys carry org and project, which is not the same as carrying the
/// PERSON: a second account on the same Windows profile must not inherit
/// the first one's tags or suite ids.
#[test]
fn signing_in_as_someone_else_drops_the_previous_accounts_cache() {
    let dir = temp_dir("claim");
    let store = Store::open(Some(&dir));
    store.claim_for(Some("first@example.com"));
    store.put("tags:acme/Web", &vec!["smoke".to_string()]);
    store.session_put("tree", 7u8);

    store.claim_for(Some("first@example.com"));
    assert!(store.get::<Vec<String>>("tags:acme/Web").is_some(), "the same account keeps its cache");
    assert_eq!(store.session_fresh::<u8>("tree", Duration::from_secs(600)), Some(7));

    store.claim_for(Some("second@example.com"));
    assert!(store.get::<Vec<String>>("tags:acme/Web").is_none());
    assert!(store.session_fresh::<u8>("tree", Duration::from_secs(600)).is_none());

    // The owner is remembered across a restart...
    store.put("k", &1u8);
    store.flush();
    let reopened = Store::open(Some(&dir));
    reopened.claim_for(Some("second@example.com"));
    assert_eq!(reopened.get::<u8>("k"), Some(1));
    // ...without the address itself ever reaching the disk.
    let raw = std::fs::read_to_string(dir.join("cache.json")).unwrap();
    assert!(!raw.contains("example.com"), "{raw}");
}

/// The first launch after the guard ships has data but no owner. It was
/// the same person's data in practice; wiping it would cost a one-minute
/// suite scan per PBI for nothing.
#[test]
fn an_unowned_cache_is_adopted_not_wiped() {
    let dir = temp_dir("adopt");
    let store = Store::open(Some(&dir));
    store.put("k", &1u8);
    store.claim_for(Some("first@example.com"));
    assert_eq!(store.get::<u8>("k"), Some(1));
}

#[test]
fn the_old_tag_and_suite_files_are_carried_over_once() {
    let dir = temp_dir("legacy");
    std::fs::write(
        dir.join("reference-cache.json"),
        r#"{"acme/Web/tags":{"values":["smoke"],"at_ms":1},
            "acme/Web/assigned-seen":{"values":["12"],"at_ms":1},
            "mystery":{"values":[],"at_ms":1}}"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("suite-cache.json"),
        r#"{"http://x|acme|Web|42":{"plan_id":9,"plan_name":"P","suite_id":91,"created_plan":false}}"#,
    )
    .unwrap();

    let store = Store::open(Some(&dir));

    assert_eq!(store.get::<Vec<String>>(&keys::tags("acme", "Web")), Some(vec!["smoke".to_string()]));
    assert!(
        store.fresh::<Vec<String>>(&keys::tags("acme", "Web"), 60_000).is_none(),
        "migrated tags keep their original age"
    );
    assert_eq!(
        store.get::<Vec<String>>(&keys::assigned_seen("acme", "Web")),
        Some(vec!["12".to_string()])
    );
    let suite: v2_lib::ado_testplan::EnsuredSuite =
        store.get(&keys::suite("http://x", "acme", "Web", 42)).unwrap();
    assert_eq!((suite.plan_id, suite.suite_id), (9, 91));

    assert!(dir.join("cache.json").exists());
    assert!(!dir.join("reference-cache.json").exists());
    assert!(!dir.join("suite-cache.json").exists());
}

/// Restoring an old backup onto a machine that already has a `cache.json`
/// must not let the legacy files sit there unread - but it also must never
/// clobber an entry the current cache already has.
#[test]
fn lingering_legacy_files_fold_into_an_existing_cache_without_overwriting() {
    let dir = temp_dir("fold");
    std::fs::write(
        dir.join("cache.json"),
        r#"{"owner":null,"entries":{"tags:acme/Web":{"value":["current"],"at_ms":1}}}"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("reference-cache.json"),
        r#"{"acme/Web/tags":{"values":["old"],"at_ms":1},
            "acme/Mobile/tags":{"values":["mobile"],"at_ms":1}}"#,
    )
    .unwrap();

    let store = Store::open(Some(&dir));

    assert_eq!(
        store.get::<Vec<String>>(&keys::tags("acme", "Web")),
        Some(vec!["current".to_string()]),
        "an existing entry must never be overwritten by a legacy one"
    );
    assert_eq!(
        store.get::<Vec<String>>(&keys::tags("acme", "Mobile")),
        Some(vec!["mobile".to_string()])
    );
    assert!(!dir.join("reference-cache.json").exists());
}

/// The cache is an optimisation: a corrupt file or no directory at all
/// degrades to an empty, memory-only cache - never a panic.
#[test]
fn a_corrupt_file_or_no_directory_still_works() {
    let dir = temp_dir("corrupt");
    std::fs::write(dir.join("cache.json"), "{not json").unwrap();
    let store = Store::open(Some(&dir));
    assert!(store.get::<u8>("k").is_none());
    store.put("k", &3u8);
    assert_eq!(store.get::<u8>("k"), Some(3));

    let memory_only = Store::open(None);
    memory_only.put("k", &4u8);
    assert_eq!(memory_only.get::<u8>("k"), Some(4));
}

#[test]
fn keys_separate_projects_and_kinds() {
    assert_ne!(keys::tags("acme", "Web"), keys::tags("acme", "Mobile"));
    assert_ne!(keys::tags("acme", "Web"), keys::assigned_seen("acme", "Web"));
    assert_ne!(keys::suite("http://a", "acme", "Web", 1), keys::suite("http://b", "acme", "Web", 1));
    assert_eq!(keys::tags("acme", "Web"), "tags:acme/Web");
}

/// Tags on cases the app just created provably exist now, so they are
/// folded into the cached list without a round trip - and without
/// passing for a refresh.
#[test]
fn new_tags_merge_case_insensitively_sorted_and_keep_the_age() {
    use v2_lib::commands::discovery::add_new_tags;
    let dir = temp_dir("tags");
    std::fs::write(
        dir.join("cache.json"),
        r#"{"owner":null,"entries":{"tags:acme/Web":{"value":["smoke","regression"],"at_ms":1}}}"#,
    )
    .unwrap();
    let store = Store::open(Some(&dir));
    let key = keys::tags("acme", "Web");

    store.update::<Vec<String>>(&key, |tags| {
        add_new_tags(
            tags,
            &["Login".into(), "SMOKE".into(), "  ".into(), "regression".into()],
        )
    });

    assert_eq!(store.get::<Vec<String>>(&key).unwrap(), vec!["Login", "regression", "smoke"]);
    assert!(store.fresh::<Vec<String>>(&key, 60_000).is_none(), "a merge is not a refresh");

    let mut unchanged = vec!["smoke".to_string()];
    assert!(!add_new_tags(&mut unchanged, &["Smoke".into()]), "nothing new, nothing written");
}

/// The process-wide statics that hold a map and are NOT cached data, each
/// with its reason: (file under src, static name, reason). An allowance is
/// only for state that must not outlive the process and is never refetched
/// - coordination between parts of the app, or live handles - never for
/// data a module wants to remember. Each one is named here so adding one is
/// a reviewed change.
const NOT_CACHES: &[(&str, &str, &str)] = &[
    ("autorun/lease.rs", "TABLE", "process coordination: who holds each account's sign-in right now"),
    ("autorun/lease.rs", "GENERATIONS", "process coordination: how many times each account was taken"),
    ("api_templates/held.rs", "STORE", "live browser processes kept signed in, closed on drain"),
    ("ai_bridge/guide_routes.rs", "WRITING_JOB_PBIS", "process coordination: the PBI each assistant's current writing job named, kept only until its goodbye or another account's sign-in; nothing fetched, so nothing to go stale"),
    ("autorun/signin_attempts.rs", "ATTEMPTS", "process coordination: how many sign-ins the assistant has made per account and problem, kept for this app session only; nothing fetched, so nothing to go stale"),
    ("autorun/closed_errors.rs", "HERE", "a tally for the case being run, held by its task and gone with it; nothing fetched, so nothing to go stale"),
    ("mcp_relay.rs", "SESSIONS", "process coordination: what each connector session has been told (role notes), dropped after 20 idle minutes; nothing fetched, so nothing to go stale"),
    ("mcp/coerce.rs", "TOOL_PROPS","this build's own tool schema, derived once from code: nothing fetched, so nothing to go stale"),
    ("pw_repo/ask.rs", "LIVE", "live handles: the asks a command or a run still holds, removed when the last holder lets go, and the stops that came before their ask, dropped after 60 s or at the cap of 64; nothing fetched, so nothing to go stale"),
    ("pw_repo/new_repo/flight.rs", "ALL", "process coordination: who is making which listing right now, the entry is pruned on the next ask after the last one waiting leaves; the list itself is kept in crate::cache"),
];

/// Every static in `text` whose type holds a `HashMap` or `BTreeMap`,
/// directly or through a `type` alias declared in the same file (an alias
/// of an alias too): (line number, static name).
fn static_maps(text: &str) -> Vec<(usize, String)> {
    const VISIBILITY: [&str; 3] = ["pub(crate) ", "pub(super) ", "pub "];
    let lines: Vec<&str> = text.lines().collect();
    let idents = |s: &str| -> Vec<String> {
        s.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| !w.is_empty()).map(String::from).collect()
    };
    // `type X = ...;` / `pub type X<..> = ...;`, read on to the `;`.
    let mut aliases: Vec<(String, String)> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim_start();
        let t = VISIBILITY.iter().find_map(|p| t.strip_prefix(p)).unwrap_or(t);
        let Some(rest) = t.strip_prefix("type ") else { continue };
        let Some((name, body)) = rest.split_once('=') else { continue };
        let name = name.split('<').next().unwrap_or("").trim().to_string();
        let decl = std::iter::once(body).chain(lines[i + 1..lines.len().min(i + 6)].iter().copied()).collect::<Vec<_>>().join(" ");
        aliases.push((name, decl.split(';').next().unwrap_or("").to_string()));
    }
    let mut maps: Vec<String> = vec!["HashMap".into(), "BTreeMap".into()];
    // An identifier that contains a map's name is that map under another
    // crate's name (`FxHashMap`, `AHashMap`); case counts, so `HASHMAPPED`
    // is not one.
    let names_a_map = |maps: &[String], w: &str| maps.iter().any(|m| w.contains(m.as_str()));
    loop {
        let before = maps.len();
        for (name, body) in &aliases {
            if !maps.contains(name) && idents(body).iter().any(|w| names_a_map(&maps, w)) {
                maps.push(name.clone());
            }
        }
        if maps.len() == before {
            break;
        }
    }
    let mut found = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim_start();
        let t = VISIBILITY.iter().find_map(|p| t.strip_prefix(p)).unwrap_or(t);
        let Some(rest) = t.strip_prefix("static ") else { continue };
        // A static's type can wrap onto following lines: read on to the
        // terminating `;`.
        let decl = lines[i..lines.len().min(i + 6)].join(" ");
        let decl_type = decl.split(';').next().unwrap_or("");
        if idents(decl_type).iter().any(|w| names_a_map(&maps, w)) {
            let name = rest.trim_start_matches("mut ").split(':').next().unwrap_or("").trim().to_string();
            found.push((i + 1, name));
        }
    }
    found
}

/// The capture sets imported for the assistant are a session value under
/// their key in keys.rs, kept for a working session: the same account
/// signing in again keeps them in the cache, a different one drops them
/// (the sign-in and sign-out also forget them outright,
/// `commands::autorun::forget_imported_captures`).
#[test]
fn imported_capture_sets_go_when_another_account_signs_in() {
    use std::collections::BTreeMap;
    use std::sync::Arc;
    use v2_lib::autorun::capture_tools::ImportedSets;
    let store = Store::open(None);
    store.claim_for(Some("first@example.com"));
    let key = keys::imported_captures();
    let sets: ImportedSets = BTreeMap::from([("kept".to_string(), Arc::new(Vec::new()))]);
    store.session_put(&key, sets);
    assert!(keys::IMPORTED_CAPTURES_TTL >= Duration::from_secs(8 * 60 * 60), "a working session");
    let read = || store.session_fresh::<ImportedSets>(&key, keys::IMPORTED_CAPTURES_TTL);
    assert_eq!(read().unwrap().keys().collect::<Vec<_>>(), ["kept"]);
    store.claim_for(Some("first@example.com"));
    assert!(read().is_some(), "the same account keeps them");
    store.claim_for(Some("second@example.com"));
    assert!(read().is_none(), "another account never reads them");
}

/// One cache means one: a module that needs to remember data uses
/// `crate::cache`, not a map of its own in a static. If this fails, move
/// that data onto the cache (a key in cache/keys.rs) instead of allowing it.
/// A static that is not cached data at all (process coordination, live
/// handles) is named in `NOT_CACHES` with its reason; a type alias does not
/// hide a map from this.
#[test]
fn no_module_keeps_a_private_cache_map() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut offenders = Vec::new();
    let mut allowed_seen = Vec::new();
    let mut stack = vec![src.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if path == src.join("cache") {
                    continue;
                }
                stack.push(path);
                continue;
            }
            if !path.extension().is_some_and(|e| e == "rs") {
                continue;
            }
            let rel = path.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
            let text = std::fs::read_to_string(&path).unwrap();
            for (line, name) in static_maps(&text) {
                if NOT_CACHES.iter().any(|(f, s, _)| *f == rel && *s == name) {
                    allowed_seen.push((rel.clone(), name));
                } else {
                    offenders.push(format!("{rel}:{line} {name}"));
                }
            }
        }
    }
    assert!(offenders.is_empty(), "keep cached data in crate::cache, not a private static map: {offenders:?}");
    for (file, name, _) in NOT_CACHES {
        assert!(
            allowed_seen.iter().any(|(f, n)| f == file && n == name),
            "NOT_CACHES names {file} {name}, which no longer holds a map: remove the allowance"
        );
    }
}

/// The scanner itself: a map in a static is found whether it is named
/// outright, under another crate's name, behind an alias, or behind an
/// alias of an alias, and whatever the static's visibility; a static
/// without one is not.
#[test]
fn the_cache_tripwire_sees_a_map_behind_an_alias() {
    let direct = "static SEEN: OnceLock<Mutex<HashMap<String, u8>>> = OnceLock::new();";
    assert_eq!(static_maps(direct), vec![(1, "SEEN".to_string())]);

    let aliased = "type Remembered = BTreeMap<String, Vec<u8>>;
fn f() {
    static KEPT: OnceLock<Mutex<Remembered>> = OnceLock::new();
}";
    assert_eq!(static_maps(aliased), vec![(3, "KEPT".to_string())]);

    let twice = "pub(crate) type Inner<V> =
    HashMap<String, V>;
type Outer = Inner<u8>;
pub static OUTER: Mutex<Option<Outer>> = Mutex::new(None);";
    assert_eq!(static_maps(twice), vec![(4, "OUTER".to_string())]);

    let other_crate = "static F: Mutex<FxHashMap<u8, u8>> = Mutex::new(FxHashMap::default());";
    assert_eq!(static_maps(other_crate), vec![(1, "F".to_string())]);

    let scoped = "pub(crate) static C: Mutex<Option<HashMap<u8, u8>>> = Mutex::new(None);
pub(super) static S: Mutex<Option<BTreeMap<u8, u8>>> = Mutex::new(None);";
    assert_eq!(static_maps(scoped), vec![(1, "C".to_string()), (2, "S".to_string())]);

    let wrapped = "static WRAPPED: OnceLock<
    Mutex<HashMap<u8, u8>>,
> = OnceLock::new();";
    assert_eq!(static_maps(wrapped), vec![(1, "WRAPPED".to_string())]);

    let none = "type Count = u64;
static N: AtomicU64 = AtomicU64::new(0);
static C: Mutex<Count> = Mutex::new(0);
static HASHMAPPED: Mutex<Vec<u8>> = Mutex::new(Vec::new());";
    assert!(static_maps(none).is_empty());
}

/// A sign-in whose account cannot be named is not provably the owner, so
/// it is treated like a different account: nothing of the previous one's
/// is served to it - and, symmetrically, nothing IT cached is later handed
/// to a named account either, the same way two different named accounts
/// never share.
#[test]
fn an_unnamed_account_does_not_inherit_the_cache() {
    let dir = temp_dir("claim-none");
    let store = Store::open(Some(&dir));
    store.claim_for(Some("first@example.com"));
    store.put("tags:acme/Web", &vec!["smoke".to_string()]);
    store.session_put("tree", 7u8);

    store.claim_for(None);
    assert!(store.get::<Vec<String>>("tags:acme/Web").is_none());
    assert!(store.session_fresh::<u8>("tree", Duration::from_secs(600)).is_none());
    assert!(Store::open(Some(&dir)).get::<Vec<String>>("tags:acme/Web").is_none(), "wiped on disk too");

    // A second unnamed sign-in is still not provably anyone - it wipes too.
    store.put("still-unnamed", &1u8);
    store.claim_for(None);
    assert!(store.get::<u8>("still-unnamed").is_none(), "a second unnamed sign-in must wipe as well");

    // A named sign-in afterwards must NOT adopt the unnamed cache as if it
    // already belonged to that person.
    store.put("k", &1u8);
    store.claim_for(Some("first@example.com"));
    assert!(store.get::<u8>("k").is_none(), "an unnamed account's cache must not be inherited by a named one");
}

/// `claim_for` says whether it dropped the cache for another account, which
/// is what the sign-in uses to forget the assistants' writing jobs too.
#[test]
fn claiming_the_cache_says_whether_another_account_took_it() {
    let store = Store::open(None);
    assert!(!store.claim_for(Some("first@example.com")), "an unowned cache is adopted, not dropped");
    assert!(!store.claim_for(Some("first@example.com")), "the same account again drops nothing");
    assert!(store.claim_for(Some("second@example.com")), "another account drops everything");
    assert!(store.claim_for(None), "an account that cannot be named drops everything");
    assert!(!store.claim_for(None), "an unnamed cache with nothing in it has nothing to drop");
}

/// A late background refresh used to `put` a list that lacked the tags an
/// upload had just folded in - and every stale read started another one.
#[test]
fn a_late_tag_refresh_keeps_what_was_learned_meanwhile() {
    use v2_lib::commands::discovery::merge_refreshed_tags;
    let snapshot = vec!["old".to_string(), "smoke".to_string()];
    let current = vec!["New-From-Upload".to_string(), "old".to_string(), "smoke".to_string()];
    let fresh = vec!["regression".to_string(), "smoke".to_string()];
    assert_eq!(
        merge_refreshed_tags(fresh, &snapshot, &current),
        vec!["New-From-Upload", "regression", "smoke"],
        "the upload's tag stays; `old`, deleted in Azure DevOps, goes"
    );
}

/// Wiki page bodies are the one thing that grows with use: every page ever
/// opened in a spec pane. They go after a week, and at most 50 are kept,
/// oldest out first. Nothing else is touched, however old.
#[test]
fn wiki_pages_are_evicted_after_a_week_and_capped_at_fifty() {
    use serde_json::json;
    let dir = temp_dir("wiki-evict");
    let now = v2_lib::cache::now_ms();
    let page = |i: u64| keys::wiki_page(&format!("https://dev.azure.com/o/p/_wiki/wikis/w/{i}/Page"));
    let mut entries = serde_json::Map::new();
    for i in 0..55u64 {
        // i = 0 is the oldest, i = 54 the newest.
        entries.insert(page(i), json!({ "value": format!("body {i}"), "at_ms": now - (55 - i) * 1000 }));
    }
    entries.insert(page(999), json!({ "value": "stale", "at_ms": now - keys::WIKI_PAGE_KEEP_MS - 60_000 }));
    entries.insert("tags:o|p".into(), json!({ "value": ["t"], "at_ms": 1 }));
    std::fs::write(dir.join("cache.json"), json!({ "owner": null, "entries": entries }).to_string()).unwrap();

    let store = Store::open(Some(&dir));
    store.put(&page(1000), &"fresh".to_string());

    assert!(store.get::<String>(&page(999)).is_none(), "a week-old page is gone");
    assert!(store.get::<String>(&page(1000)).is_some(), "the page just stored stays");
    for i in 0..6 {
        assert!(store.get::<String>(&page(i)).is_none(), "page {i} is among the oldest and goes");
    }
    for i in 6..55 {
        assert!(store.get::<String>(&page(i)).is_some(), "page {i} is among the newest 50 and stays");
    }
    assert_eq!(store.get::<Vec<String>>("tags:o|p").unwrap(), vec!["t"], "other keys are never evicted");
    store.flush();
    let reopened = Store::open(Some(&dir));
    assert!(reopened.get::<String>(&page(0)).is_none() && reopened.get::<String>(&page(1000)).is_some(), "the file agrees");
}

#[test]
fn only_one_tag_refresh_runs_per_key() {
    use v2_lib::commands::discovery::claim_tag_refresh;
    let key = "tags:single-flight-test/Web";
    let first = claim_tag_refresh(key).expect("the first stale read gets the refresh");
    assert!(claim_tag_refresh(key).is_none(), "a second stale read must not start another");
    assert!(claim_tag_refresh("tags:single-flight-test/Other").is_some(), "other projects are independent");
    drop(first);
    assert!(claim_tag_refresh(key).is_some(), "finished, so the next stale read may refresh");
}

/// A Playwright listing is kept for one clone at a time: putting one drops
/// every other clone's, and touches nothing else.
#[test]
fn only_the_newest_playwright_listing_is_kept() {
    let dir = temp_dir("pw-list-evict");
    let store = Store::open(Some(&dir));
    store.put("tags:o|p", &vec!["t".to_string()]);
    store.put(&keys::pw_list("C:/one"), &1u32);
    store.put(&keys::pw_list("C:/two"), &2u32);
    assert!(store.get::<u32>(&keys::pw_list("C:/one")).is_none());
    assert_eq!(store.get::<u32>(&keys::pw_list("C:/two")), Some(2));
    assert!(store.get::<Vec<String>>("tags:o|p").is_some(), "other keys stay");
    assert!(Store::open(Some(&dir)).get::<u32>(&keys::pw_list("C:/one")).is_none(), "the file agrees");
}

/// Expired resolved suites and refusals leave cache.json - on load and on a
/// write - and kinds read stale on purpose (tags, assignment baselines)
/// stay whatever their age.
#[test]
fn expired_suites_are_removed_and_kinds_read_stale_stay() {
    let dir = temp_dir("stale");
    let now = v2_lib::cache::now_ms();
    let suite = keys::suite("http://x", "o", "p", 42);
    let refused = keys::suite_refused("http://x", "o", "p", "o\\area");
    {
        let store = Store::open(Some(&dir));
        store.put_at(&suite, &1u32, now - keys::SUITE_TTL_MS - 1);
        store.put_at(&refused, &true, now - keys::SUITE_REFUSED_TTL_MS - 1);
        store.put_at(&keys::tags("o", "p"), &vec!["smoke".to_string()], 1);
        store.put_at(&keys::assigned_seen("o", "p"), &vec!["1".to_string()], 1);
        store.put("fresh", &1u32);
        assert!(store.get::<u32>(&suite).is_none(), "an expired suite goes on a write");
        assert!(store.get::<bool>(&refused).is_none(), "an expired refusal goes on a write");
    }
    let reopened = Store::open(Some(&dir));
    assert!(reopened.get::<u32>(&suite).is_none());
    assert_eq!(reopened.get::<Vec<String>>(&keys::tags("o", "p")).unwrap(), vec!["smoke"]);
    assert_eq!(reopened.get::<Vec<String>>(&keys::assigned_seen("o", "p")).unwrap(), vec!["1"]);
    assert_eq!(reopened.get::<u32>("fresh"), Some(1));
}

/// A suite still inside its month is kept.
#[test]
fn a_suite_inside_its_shelf_life_stays() {
    let store = Store::open(Some(&temp_dir("suite-young")));
    let suite = keys::suite("http://x", "o", "p", 7);
    store.put_at(&suite, &1u32, v2_lib::cache::now_ms() - keys::SUITE_TTL_MS + 60_000);
    store.put("other", &2u32);
    assert_eq!(store.get::<u32>(&suite), Some(1));
}
