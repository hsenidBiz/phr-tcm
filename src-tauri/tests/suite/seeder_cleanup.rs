//! The seeder trace file and the tag clean-up engine, against a fake seeder.

use std::sync::Mutex;
use v2_lib::seeder::cleanup::{clean_up_tag, delete_one};
use v2_lib::seeder::client::SeederApi;
use v2_lib::seeder::errors::SeederError;
use v2_lib::seeder::trace::{load, save, trace_path, Deletion, IssuedTag, Leftover, Owner, Trace};
use v2_lib::seeder::types::{CycleSummary, DeleteReport, Health};

const PREFIX: &str = "QA-AUTO ";

struct FakeSeeder {
    cycles: Mutex<Vec<CycleSummary>>,
    order: Mutex<Vec<i64>>,
    refuse_once: Mutex<Vec<i64>>,
    refuse_always: Vec<i64>,
    not_found: Vec<i64>,
    health_error: Option<SeederError>,
}

impl FakeSeeder {
    fn new(cycles: &[(i64, &str)]) -> Self {
        FakeSeeder {
            cycles: Mutex::new(
                cycles
                    .iter()
                    .map(|(id, n)| CycleSummary { id: *id, name: n.to_string(), status: "Open".into() })
                    .collect(),
            ),
            order: Mutex::new(vec![]),
            refuse_once: Mutex::new(vec![]),
            refuse_always: vec![],
            not_found: vec![],
            health_error: None,
        }
    }
    fn order(&self) -> Vec<i64> {
        self.order.lock().unwrap().clone()
    }
}

impl SeederApi for FakeSeeder {
    async fn health(&self) -> Result<Health, SeederError> {
        match &self.health_error {
            Some(e) => Err(e.clone()),
            None => Ok(Health { status: "ok".into(), version: "1".into(), name_prefix: PREFIX.into() }),
        }
    }
    async fn list_cycles(&self, name_prefix: &str) -> Result<Vec<CycleSummary>, SeederError> {
        Ok(self.cycles.lock().unwrap().iter().filter(|c| c.name.starts_with(name_prefix)).cloned().collect())
    }
    async fn delete_cycle(&self, cycle_id: i64, dry_run: bool) -> Result<DeleteReport, SeederError> {
        if self.not_found.contains(&cycle_id) {
            return Err(SeederError::NotFound);
        }
        if self.refuse_always.contains(&cycle_id) {
            return Err(SeederError::Refused("still referenced".into()));
        }
        {
            let mut once = self.refuse_once.lock().unwrap();
            if let Some(p) = once.iter().position(|i| *i == cycle_id) {
                once.remove(p);
                return Err(SeederError::Refused("busy".into()));
            }
        }
        let name = self.cycles.lock().unwrap().iter().find(|c| c.id == cycle_id).map(|c| c.name.clone()).unwrap_or_default();
        if !dry_run {
            self.order.lock().unwrap().push(cycle_id);
            self.cycles.lock().unwrap().retain(|c| c.id != cycle_id);
        }
        Ok(DeleteReport {
            cycle_id,
            name,
            status: "Open".into(),
            dry_run,
            total_rows: 12,
            deleted: vec![],
            detached: vec![],
        })
    }
}

fn four() -> FakeSeeder {
    FakeSeeder::new(&[
        (40, "QA-AUTO TCM A t1t1t1"),
        (41, "QA-AUTO TCM B t1t1t1"),
        (42, "QA-AUTO TCM C zzzzzz"),
        (43, "QA-AUTO SO MAIN t1t1t1"),
    ])
}

fn trace_with(tag: &str) -> Trace {
    let mut t = Trace::default();
    t.tags.push(IssuedTag { tag: tag.into(), owner: Owner::Person, issued_ms: 1, closed_ms: None });
    t
}

#[tokio::test]
async fn deletes_only_this_tags_cycles_newest_first() {
    let api = four();
    let mut t = trace_with("t1t1t1");
    let out = clean_up_tag(&api, &mut t, "t1t1t1", Owner::Person, 100).await;
    assert_eq!(api.order(), vec![41, 40]);
    assert_eq!(out.deleted.len(), 2);
    assert!(out.leftovers.is_empty());
    assert_eq!(api.cycles.lock().unwrap().len(), 2);
    assert_eq!(t.deletions.len(), 2);
    assert!(t.open_tags().is_empty());
}

#[tokio::test]
async fn a_409_gets_one_more_pass() {
    let api = four();
    api.refuse_once.lock().unwrap().push(41);
    let mut t = trace_with("t1t1t1");
    let out = clean_up_tag(&api, &mut t, "t1t1t1", Owner::Person, 100).await;
    assert_eq!(api.order(), vec![40, 41]);
    assert!(out.leftovers.is_empty());

    let mut api = four();
    api.refuse_always.push(41);
    let mut t = trace_with("t1t1t1");
    let out = clean_up_tag(&api, &mut t, "t1t1t1", Owner::Person, 100).await;
    assert_eq!(api.order(), vec![40]);
    assert_eq!(out.leftovers.len(), 1);
    assert_eq!(out.leftovers[0].cycle_id, Some(41));
    assert_eq!(out.leftovers[0].reason, "still referenced");
    assert_eq!(t.leftovers.len(), 1);
}

#[tokio::test]
async fn not_found_counts_as_gone() {
    let mut api = four();
    api.not_found.push(41);
    let mut t = trace_with("t1t1t1");
    let out = clean_up_tag(&api, &mut t, "t1t1t1", Owner::Person, 100).await;
    assert!(out.leftovers.is_empty());
    let gone = out.deleted.iter().find(|d| d.cycle_id == 41).unwrap();
    assert_eq!(gone.total_rows, 0);
    assert_eq!(gone.name, "QA-AUTO TCM B t1t1t1");
}

#[tokio::test]
async fn health_failure_closes_the_tag_and_keeps_the_reason() {
    let mut api = four();
    api.health_error = Some(SeederError::NotSwitchedOn);
    let mut t = trace_with("t1t1t1");
    let out = clean_up_tag(&api, &mut t, "t1t1t1", Owner::Person, 100).await;
    assert!(out.deleted.is_empty());
    assert_eq!(out.leftovers.len(), 1);
    assert_eq!(out.leftovers[0].cycle_id, None);
    assert_eq!(out.leftovers[0].reason, SeederError::NotSwitchedOn.sentence());
    assert!(t.open_tags().is_empty(), "the clean-up is over, so the Leftovers panel can reach the tag");
    assert!(api.order().is_empty());
}

#[tokio::test]
async fn no_cycles_closes_the_tag() {
    let api = FakeSeeder::new(&[(42, "QA-AUTO TCM C zzzzzz")]);
    let mut t = trace_with("t1t1t1");
    let out = clean_up_tag(&api, &mut t, "t1t1t1", Owner::Person, 100).await;
    assert!(out.deleted.is_empty() && out.leftovers.is_empty());
    assert!(t.open_tags().is_empty());
    assert_eq!(t.tags[0].closed_ms, Some(100));
}

#[tokio::test]
async fn delete_one_refuses_untagged_and_foreign_tags() {
    let api = FakeSeeder::new(&[
        (40, "QA-AUTO TCM A t1t1t1"),
        (43, "QA-AUTO SO MAIN t1t1t1"),
        (44, "QA-AUTO TCM D q2q2q2"),
    ]);
    let t = trace_with("t1t1t1");
    assert!(delete_one(&api, &t, 40, true).await.is_ok());
    assert_eq!(delete_one(&api, &t, 43, false).await.unwrap_err(), "TCM only deletes the cycles it made.");
    assert_eq!(delete_one(&api, &t, 44, false).await.unwrap_err(), "TCM only deletes the cycles it made.");
    assert_eq!(delete_one(&api, &t, 99, false).await.unwrap_err(), "TCM only deletes the cycles it made.");
    assert!(api.order().is_empty());
}

#[test]
fn issue_never_repeats_and_trace_round_trips() {
    let mut t = Trace::default();
    let owner = Owner::CaseRun { run: "r1".into(), case_id: 7 };
    let tags: Vec<String> = (0..200).map(|i| t.issue(owner.clone(), i)).collect();
    let mut s = tags.clone();
    s.sort();
    s.dedup();
    assert_eq!(s.len(), 200);
    assert!(t.knows(&tags[0]));
    t.close(&tags[0], 500);
    t.issue(Owner::Session { slot: 2 }, 600);
    t.deletions.push(Deletion { cycle_id: 1, name: "n".into(), total_rows: 3, at_ms: 5, by: Owner::Person });
    t.leftovers.push(Leftover { cycle_id: None, name: String::new(), tag: "abc123".into(), reason: "r".into(), at_ms: 6 });

    let dir = tempfile::tempdir().unwrap();
    let path = trace_path(dir.path(), "env-1");
    assert_eq!(path, dir.path().join("seeder-trace").join("env-1.json"));
    save(&path, &t).unwrap();
    let back = load(&path);
    assert_eq!(serde_json::to_value(&back).unwrap(), serde_json::to_value(&t).unwrap());
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"kind\""));
    assert!(load(&dir.path().join("missing.json")).tags.is_empty());
}

#[test]
fn trim_keeps_leftovers_and_open_tags() {
    let mut t = Trace::default();
    for i in 0..2500u64 {
        t.tags.push(IssuedTag { tag: format!("c{i:05}"), owner: Owner::Person, issued_ms: i, closed_ms: Some(i + 1) });
    }
    t.tags.push(IssuedTag { tag: "openop".into(), owner: Owner::Person, issued_ms: 0, closed_ms: None });
    for i in 0..3u64 {
        t.leftovers.push(Leftover { cycle_id: Some(i as i64), name: "n".into(), tag: "x".into(), reason: "r".into(), at_ms: i });
    }
    t.leftovers.push(Leftover { cycle_id: Some(9), name: "n".into(), tag: "c00000".into(), reason: "r".into(), at_ms: 9 });
    t.trim();
    assert!(t.tags.len() + t.deletions.len() + t.leftovers.len() <= 2000);
    assert_eq!(t.leftovers.len(), 4);
    assert!(t.knows("openop"));
    assert!(t.knows("c02499"));
    assert!(t.knows("c00000"));
    assert!(!t.knows("c00001"));
}

#[tokio::test]
async fn a_tag_this_trace_never_issued_is_refused_without_a_call() {
    let api = four();
    api.cycles.lock().unwrap().push(CycleSummary { id: 50, name: "QA-AUTO TCM Z zzzzzz".into(), status: "Open".into() });
    let mut t = trace_with("t1t1t1");
    let out = clean_up_tag(&api, &mut t, "zzzzzz", Owner::Person, 100).await;
    assert!(out.deleted.is_empty());
    assert_eq!(out.leftovers.len(), 1);
    assert_eq!(out.leftovers[0].reason, "TCM only deletes the cycles it made.");
    assert!(api.order().is_empty());
    assert!(t.leftovers.is_empty() && t.deletions.is_empty());
    assert_eq!(t.open_tags().len(), 1);
}

#[tokio::test]
async fn a_repeat_failure_replaces_the_earlier_blank_leftover() {
    let mut api = four();
    api.health_error = Some(SeederError::NotSwitchedOn);
    let mut t = trace_with("t1t1t1");
    clean_up_tag(&api, &mut t, "t1t1t1", Owner::Person, 100).await;
    api.health_error = Some(SeederError::Key);
    clean_up_tag(&api, &mut t, "t1t1t1", Owner::Person, 200).await;
    assert_eq!(t.leftovers.len(), 1);
    assert_eq!(t.leftovers[0].at_ms, 200);
    assert_eq!(t.leftovers[0].reason, SeederError::Key.sentence());
}

#[tokio::test]
async fn a_clean_up_that_succeeds_drops_the_tags_earlier_leftovers() {
    let mut api = four();
    api.refuse_always.push(41);
    let mut t = trace_with("t1t1t1");
    clean_up_tag(&api, &mut t, "t1t1t1", Owner::Person, 100).await;
    t.leftovers.push(Leftover { cycle_id: None, name: String::new(), tag: "t1t1t1".into(), reason: "r".into(), at_ms: 90 });
    t.leftovers.push(Leftover { cycle_id: Some(7), name: "other".into(), tag: "q2q2q2".into(), reason: "r".into(), at_ms: 91 });
    assert_eq!(t.leftovers.len(), 3);
    api.refuse_always.clear();
    let out = clean_up_tag(&api, &mut t, "t1t1t1", Owner::Person, 200).await;
    assert!(out.leftovers.is_empty());
    assert_eq!(t.leftovers.len(), 1, "only another tag's leftover stays");
    assert_eq!(t.leftovers[0].tag, "q2q2q2");
}
