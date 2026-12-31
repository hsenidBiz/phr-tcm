//! Prepare, the hand-over record and Sync's states for the new repo, and the
//! scanner that reads the `TCM script:` lines. Every name is invented.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use v2_lib::autorun::case_change::{CaseNow, WrittenFor};
use v2_lib::autorun::store;
use v2_lib::pw_repo::new_repo::handover::lines::{self, SpecTest};
use v2_lib::pw_repo::new_repo::handover::prepare::{self, PrepareResult, Request};
use v2_lib::pw_repo::new_repo::handover::states::{self, NewSyncRow, NewSyncState};
use v2_lib::pw_repo::new_repo::handover::{record, OWN_MARKER};
use v2_lib::pw_repo::{presence, sync};

use crate::pw_new_repo_handover::{click, fill, plain_doc, script, steps, Fx, ORG, PROJECT};

const SPEC: &str = "tests/specs/sl/admin/area-one/lamps.spec.ts";
const OLD_LINE: &str = "0123456789abcdef";

// ---- The scanner --------------------------------------------------------------

fn found(source: &str) -> Vec<(Vec<i32>, Option<String>)> {
    lines::scan(source).into_iter().map(|t| (t.ids.into_iter().collect(), t.line)).collect()
}

fn some(line: &str) -> Option<String> {
    Some(line.to_string())
}

#[test]
fn a_line_belongs_to_the_test_directly_under_its_comment() {
    let source = r#"
// TCM script: 1111111111111111
test('the first', { tag: '@tc-101' }, async () => {
  // TCM script: 9999999999999999
});

test('the second', { tag: '@tc-101' }, async () => {});

/**
 * Notes.
 * TCM script: 2222222222222222
 */

test.skip(
  `the third ${name}`,
  {
    annotation: { type: 'note', description: 'see @tc-500' },
    tag: ['@tc-102', "@tc-103"],
  },
  async ({ page }) => { await page.getByText('@tc-600').click(); },
);
const x = 1; // TCM script: 3333333333333333
test.fixme('in the title @tc-104', async () => {});
"#;
    assert_eq!(
        found(source),
        vec![
            (vec![101], some("1111111111111111")),
            (vec![101], None),
            (vec![102, 103], some("2222222222222222")),
            (vec![104], None),
        ]
    );
}

#[test]
fn a_tag_in_a_comment_or_in_other_text_is_no_test() {
    let source = r#"
// test('gone', { tag: '@tc-1' }, async () => {});
/* test('gone', { tag: '@tc-2' }, async () => {}); */
const text = "test('gone', { tag: '@tc-3' }, async () => {})";
const template = `${a ? `test('x @tc-4')` : '}'} /* `;
const quote = /['"`]\/*@tc-5/;
test('real', { tag: '@tc-6' }, async () => {
  test.skip(!found, 'needs @tc-7');
  await test.step('@tc-8', async () => {});
  other.test('@tc-9', async () => {});
  expect('@tc-10').toBe('//');
});
"#;
    assert_eq!(found(source), vec![(vec![6], None)]);
}

#[test]
fn a_loop_line_may_stand_between_and_a_describe_tag_covers_its_tests() {
    let source = r#"
test.describe('Lamps @lamps', { tag: ['@tc-200', '@since-v1'] }, () => {
  // TCM script: aaaaaaaaaaaaaaaa
  for (const size of [1, 2]) {
    test(`size ${size}`, { tag: '@tc-201' }, async () => {
      test.skip(size > 1, 'too big');
    });
  }

  // TCM script: bbbbbbbbbbbbbbbb
  [1, 2].slice(0, 1).forEach((n) => {
    test(`n ${n}`, async () => {});
  });
});
test('outside', { tag: '@tc-202' }, async function () {});
"#;
    assert_eq!(
        found(source),
        vec![
            (vec![200, 201], some("aaaaaaaaaaaaaaaa")),
            (vec![200], some("bbbbbbbbbbbbbbbb")),
            (vec![202], None),
        ]
    );
}

#[test]
fn a_short_or_long_line_and_a_longer_number_are_not_taken() {
    let source = "// TCM script: 123\ntest('a', { tag: '@tc-1010x @tc-12' }, async () => {});\n\
                  // TCM script: 11111111111111112\ntest('b @tc-13', async () => {});\n";
    assert_eq!(found(source), vec![(vec![12], None), (vec![13], None)]);
}

#[test]
fn odd_bytes_and_unclosed_text_never_panic_and_a_large_file_is_read_once() {
    for source in ["'", "`${", "/*", "test(", "test('a @tc-1'", "}}}))", "é@tc-1 \u{fffd}`é${é", "\\", "/", "a = /[/"] {
        lines::scan(source);
    }
    let big = "x = a / b / c ( [ { ` ${ '/' } ` } ] ) ;".repeat(40_000) + &"= /(".repeat(100_000) + &"test(".repeat(20_000);
    let started = std::time::Instant::now();
    lines::scan(&big);
    assert!(started.elapsed() < std::time::Duration::from_secs(20), "{:?}", started.elapsed());
}

// ---- The repo -----------------------------------------------------------------

fn put(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A script's fixture whose clone is the new repo, ready for a hand-over.
struct Repo {
    fx: Fx,
    data: tempfile::TempDir,
}

impl Repo {
    fn new(extra: Value) -> Repo {
        let fx = Fx::new(&script(steps(), extra));
        let clone = fx.clone.path();
        put(clone, "playwright.config.ts", "export default {};\n");
        put(clone, ".gitignore", "node_modules/\n/.qa-runs/\n");
        put(clone, ".claude/commands/qa-test-gen.md", "# gen\n");
        fs::create_dir_all(clone.join("tests/specs")).unwrap();
        fs::create_dir_all(clone.join("profiles")).unwrap();
        put(clone, "test-cases/coverage-map.json", &json!({ "schemaVersion": 1, "cases": {} }).to_string());
        Repo { fx, data: tempfile::tempdir().unwrap() }
    }

    fn clone(&self) -> &Path {
        self.fx.clone.path()
    }

    fn add_script(&self, id: i32, extra: Value) {
        let mut s = script(steps(), extra);
        s.case_id = id;
        s.title = format!("Lamp {id}");
        store::save_script(self.fx.root.path(), &s).unwrap();
    }

    fn prepare_with(&self, ids: &[i32], data: &Path, preconditions: Option<&str>) -> Result<PrepareResult, String> {
        let docs = ids.iter().map(|&id| (id, v2_lib::pw_export::test_case::CaseDoc { id, ..plain_doc() })).collect();
        let now: BTreeMap<i32, CaseNow> = ids
            .iter()
            .map(|&id| (id, CaseNow { id, steps: vec![], preconditions: preconditions.map(str::to_string) }))
            .collect();
        prepare::prepare(&Request {
            root: self.fx.root.path(),
            dir: data,
            clone: self.clone(),
            org: ORG,
            project: PROJECT,
            case_ids: ids,
            docs: &docs,
            now: &now,
            databases: &[],
        })
    }

    fn prepare(&self, ids: &[i32]) -> Result<PrepareResult, String> {
        self.prepare_with(ids, self.data.path(), None)
    }

    fn states(&self, ids: Option<&[i32]>) -> Vec<NewSyncRow> {
        states::states(self.fx.root.path(), self.data.path(), self.clone(), ORG, PROJECT, ids).unwrap()
    }

    fn row(&self) -> NewSyncRow {
        self.states(Some(&[41])).remove(0)
    }

    fn print(&self) -> String {
        v2_lib::pw_repo::new_repo::handover::fingerprint::short(&self.fx.print())
    }

    /// The spec with one test of case 41 per line given.
    fn spec(&self, lines: &[Option<&str>]) {
        let mut text = String::new();
        for (i, line) in lines.iter().enumerate() {
            if let Some(line) = line {
                text.push_str(&format!("// TCM script: {line}\r\n"));
            }
            text.push_str(&format!("test('lamp {i}', {{ tag: '@tc-41' }}, async () => {{}});\r\n\r\n"));
        }
        // A new length each time, so the file is read again.
        text.push_str(&"\n".repeat(lines.len()));
        put(self.clone(), SPEC, &format!("\u{feff}{text}"));
    }

    fn file(&self, id: i32) -> PathBuf {
        self.clone().join(format!(".qa-runs/tcm/{id}.md"))
    }

    fn handover_folder(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.clone().join(".qa-runs/tcm"))
            .map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default();
        names.sort();
        names
    }
}

fn why(text: &str) -> NewSyncState {
    NewSyncState::ScriptChanged { why: text.to_string() }
}

// ---- Prepare ------------------------------------------------------------------

#[test]
fn prepare_writes_one_file_per_case_records_it_and_answers_the_new_test_prompt() {
    let repo = Repo::new(json!({}));
    repo.add_script(42, json!({}));
    let done = repo.prepare(&[41, 42, 41]).unwrap();
    assert_eq!(done.record_error, None);
    assert_eq!(done.cases.iter().map(|c| c.case_id).collect::<Vec<_>>(), vec![41, 42]);
    assert!(!done.cases[0].update);
    assert!(done.cases[0].prompt.contains("/qa-test-gen 41"), "{}", done.cases[0].prompt);
    assert!(done.cases[0].prompt.contains(&repo.print()));
    assert_eq!(repo.handover_folder(), vec!["41.md", "42.md"]);
    let text = fs::read_to_string(repo.file(41)).unwrap();
    assert!(text.starts_with(OWN_MARKER) && text.contains(&repo.print()), "{text}");
    let kept = record::load(&record::path(repo.data.path(), &repo.clone().to_string_lossy(), ORG, PROJECT)).unwrap();
    assert_eq!(kept.cases.keys().copied().collect::<Vec<_>>(), vec![41, 42]);
    assert_eq!(kept.cases[&41].fingerprint, repo.fx.print());

    // A second Prepare writes over its own files, and a test makes it an update.
    repo.spec(&[None]);
    let again = repo.prepare(&[41]).unwrap();
    assert!(again.cases[0].update);
    assert!(again.cases[0].prompt.contains("--mode verify"));
    assert_eq!(repo.handover_folder(), vec!["41.md", "42.md"]);
}

#[test]
fn prepare_refuses_by_case_number_and_writes_nothing() {
    let repo = Repo::new(json!({}));
    let no_script = repo.prepare(&[41, 77]).unwrap_err();
    assert_eq!(no_script, "Case 77 has no script. Record or write one in Auto Test.");

    let written = WrittenFor::of(&CaseNow { id: 42, steps: vec![], preconditions: Some("a lamp".into()) }, "2026-12-01T00:00:00Z".into());
    repo.add_script(42, json!({ "written_for": serde_json::to_value(written).unwrap() }));
    let changed = repo.prepare_with(&[41, 42], repo.data.path(), Some("two lamps")).unwrap_err();
    assert_eq!(
        changed,
        "Case 42 changed since its script was written. Bring the script up to date in Auto Test, then prepare it again."
    );
    repo.add_script(43, json!({}));
    let scripts = find(repo.fx.root.path(), "case-43.json");
    fs::write(&scripts, "not a script").unwrap();
    let unreadable = repo.prepare(&[41, 43]).unwrap_err();
    assert_eq!(unreadable, "The script of case 43 could not be read. Open it in Auto Test.");
    assert!(!repo.clone().join(".qa-runs").exists());
}

fn find(folder: &Path, name: &str) -> PathBuf {
    let mut folders = vec![folder.to_path_buf()];
    while let Some(f) = folders.pop() {
        for e in fs::read_dir(f).unwrap().flatten() {
            if e.path().is_dir() {
                folders.push(e.path());
            } else if e.file_name() == name {
                return e.path();
            }
        }
    }
    panic!("no {name}");
}

#[test]
fn a_file_someone_else_wrote_is_left_and_nothing_is_written() {
    let repo = Repo::new(json!({}));
    repo.add_script(42, json!({}));
    put(repo.clone(), ".qa-runs/tcm/42.md", "my own notes\n");
    let refused = repo.prepare(&[41, 42]).unwrap_err();
    assert!(refused.contains(".qa-runs/tcm/42.md was not written by Test Case Manager"), "{refused}");
    assert_eq!(repo.handover_folder(), vec!["42.md"]);
    assert_eq!(fs::read_to_string(repo.file(42)).unwrap(), "my own notes\n");
}

#[test]
fn a_write_failing_on_the_second_of_three_files_leaves_the_first_as_it_was() {
    let repo = Repo::new(json!({}));
    let first = format!("{OWN_MARKER}\nthe first as it was\n");
    put(repo.clone(), ".qa-runs/tcm/41.md", &first);
    let files: Vec<(i32, String)> = [41, 42, 43].map(|id| (id, format!("{OWN_MARKER}\nnew {id}\n"))).into();
    let failed = prepare::write_files(repo.clone(), &files, &mut |from, to| {
        if to.ends_with("42.md") && from.to_string_lossy().contains("tcm-tmp") {
            return Err(std::io::Error::other("no room"));
        }
        fs::rename(from, to)
    });
    assert_eq!(failed, Err(prepare::NOT_WRITTEN.to_string()));
    assert_eq!(repo.handover_folder(), vec!["41.md"]);
    assert_eq!(fs::read_to_string(repo.file(41)).unwrap(), first);

    // Nothing was there before: the folder made for it goes too.
    let empty = Repo::new(json!({}));
    let failed = prepare::write_files(empty.clone(), &files, &mut |_, _| Err(std::io::Error::other("no")));
    assert!(failed.is_err());
    assert!(!empty.clone().join(".qa-runs").exists());
}

#[cfg(windows)]
fn junction(link: &Path, target: &Path) {
    let done = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(link).arg(target).output().unwrap();
    assert!(done.status.success(), "no junction");
}

#[cfg(windows)]
#[test]
fn a_junction_on_the_way_is_refused_and_specs_behind_one_are_not_read() {
    let repo = Repo::new(json!({}));
    let elsewhere = tempfile::tempdir().unwrap();
    junction(&repo.clone().join(".qa-runs"), elsewhere.path());
    assert_eq!(repo.prepare(&[41]).unwrap_err(), prepare::LINKED);
    assert_eq!(fs::read_dir(elsewhere.path()).unwrap().count(), 0);

    put(elsewhere.path(), "a.spec.ts", "test('a @tc-41', async () => {});\n");
    junction(&repo.clone().join("tests").join("specs").join("linked"), elsewhere.path());
    assert!(lines::read(repo.clone()).is_empty());
}

#[test]
fn the_folder_must_be_the_new_repo_ready_for_a_hand_over() {
    for broken in ["gitignore", "command", "negated", "layout"] {
        let repo = Repo::new(json!({}));
        match broken {
            "gitignore" => put(repo.clone(), ".gitignore", "node_modules/\n# .qa-runs/\n"),
            "negated" => put(repo.clone(), ".gitignore", ".qa-runs/\n!.qa-runs/\n"),
            "command" => fs::remove_file(repo.clone().join(".claude/commands/qa-test-gen.md")).unwrap(),
            _ => fs::remove_file(repo.clone().join("test-cases/coverage-map.json")).unwrap(),
        }
        assert_eq!(repo.prepare(&[41]).unwrap_err(), prepare::NOT_READY, "{broken}");
        let read = states::states(repo.fx.root.path(), repo.data.path(), repo.clone(), ORG, PROJECT, None);
        assert_eq!(read.unwrap_err(), prepare::NOT_READY, "{broken}");
        assert!(!repo.clone().join(".qa-runs").exists());
    }
    assert!(prepare::NOT_READY.contains("framework/restructure"));
}

#[test]
fn a_record_that_cannot_be_saved_keeps_the_files_and_says_so() {
    let repo = Repo::new(json!({}));
    let blocked = repo.data.path().join("a-file");
    fs::write(&blocked, "").unwrap();
    // The record's folder is a file: the record can be neither read nor made.
    let done = repo.prepare_with(&[41], &blocked, None).unwrap();
    assert_eq!(done.record_error.as_deref(), Some(prepare::NOT_NOTED));
    assert_eq!(done.cases.len(), 1);
    assert_eq!(repo.handover_folder(), vec!["41.md"]);
}

#[test]
fn a_record_that_cannot_be_parsed_is_moved_aside() {
    let repo = Repo::new(json!({}));
    let path = record::path(repo.data.path(), &repo.clone().to_string_lossy(), ORG, PROJECT);
    assert!(path.file_name().unwrap().to_string_lossy().starts_with("new-"));
    fs::write(&path, "{ not json").unwrap();
    assert!(record::load(&path).unwrap().cases.is_empty());
    assert!(!path.exists());
    assert_eq!(fs::read_dir(repo.data.path()).unwrap().count(), 1);
}

// ---- States -------------------------------------------------------------------

#[test]
fn not_in_the_repo_then_handed_over_with_its_prompt() {
    let repo = Repo::new(json!({}));
    let row = repo.row();
    assert_eq!((row.state, row.prompt, row.has_script, row.can_prepare), (NewSyncState::NotInRepo, None, true, true));
    repo.prepare(&[41]).unwrap();
    let row = repo.row();
    assert_eq!(row.state, NewSyncState::HandedOver);
    assert!(row.prepared_at.is_some());
    assert!(row.prompt.unwrap().contains("/qa-test-gen 41"));

    // A script changed since is no longer what the file says: no prompt.
    store::save_script(repo.fx.root.path(), &script(json!([{ "step_number": 1, "actions": [click("Other")] }]), json!({}))).unwrap();
    let row = repo.row();
    assert_eq!((row.state, row.prompt), (NewSyncState::HandedOver, None));
    // And a file that is gone leaves it as never handed over.
    fs::remove_file(repo.file(41)).unwrap();
    assert_eq!(repo.row().state, NewSyncState::NotInRepo);
}

#[test]
fn up_to_date_and_each_way_of_being_behind() {
    let repo = Repo::new(json!({}));
    repo.prepare(&[41]).unwrap();
    let first = repo.print();
    repo.spec(&[Some(&first), Some(&first)]);
    let row = repo.row();
    assert_eq!((row.state, row.prompt, row.files), (NewSyncState::UpToDate, None, vec![SPEC.to_string()]));

    repo.spec(&[Some(&first), None]);
    assert_eq!(repo.row().state, why("one of its tests has no TCM script line"));
    repo.spec(&[Some(&first), Some(OLD_LINE)]);
    assert_eq!(repo.row().state, why("the script changed"));

    let changed = json!([{ "step_number": 1, "actions": [fill("Name", "Floor lamp")] }]);
    let mut s = script(changed, json!({}));
    s.title = "Add a floor lamp".into();
    store::save_script(repo.fx.root.path(), &s).unwrap();
    repo.spec(&[Some(&first)]);
    let row = repo.row();
    assert_eq!(row.state, why("changed: title, steps, notes"));
    assert_eq!(row.prompt, None);
    repo.prepare(&[41]).unwrap();
    // Prepared again, the record holds the script as it is now.
    let row = repo.row();
    assert_eq!(row.state, why("the script changed"));
    assert!(row.prompt.unwrap().contains("--mode verify"));
}

#[test]
fn a_test_that_does_not_say_it_came_from_tcm_is_not_linked() {
    let repo = Repo::new(json!({}));
    repo.spec(&[None, None]);
    let row = repo.row();
    assert_eq!((row.state, row.prompt), (NewSyncState::NotLinked, None));
    repo.prepare(&[41]).unwrap();
    assert!(repo.row().prompt.unwrap().contains("--mode verify"));

    // Named by the coverage record alone: a tag built at run time.
    let built = Repo::new(json!({}));
    let map = json!({ "schemaVersion": 1, "cases": { "41": { "moduleFile": "sl/a/b.json", "title": "Add a lamp",
        "status": "Automated", "tests": [{ "file": "tests/specs/sl/a/b.spec.ts", "title": "t" }] } } });
    put(built.clone(), "test-cases/coverage-map.json", &map.to_string());
    let row = built.row();
    assert_eq!((row.state, row.files), (NewSyncState::NotLinked, vec!["tests/specs/sl/a/b.spec.ts".to_string()]));
    // A record that cannot be read is left out, and the tags still count.
    put(built.clone(), "test-cases/coverage-map.json", "{ broken");
    assert_eq!(built.row().state, NewSyncState::NotInRepo);
}

#[test]
fn rows_are_every_script_and_hand_over_and_whatever_is_asked_for() {
    let repo = Repo::new(json!({}));
    repo.add_script(42, json!({}));
    repo.add_script(43, json!({ "project": "Other" }));
    repo.prepare(&[42]).unwrap();
    fs::remove_file(find(repo.fx.root.path(), "case-42.json")).unwrap();
    let rows = repo.states(None);
    assert_eq!(rows.iter().map(|r| r.case_id).collect::<Vec<_>>(), vec![41, 42]);
    assert_eq!((&rows[1].state, rows[1].has_script, rows[1].can_prepare), (&NewSyncState::NoScript, false, false));
    assert_eq!(rows[1].title, "Add a lamp");
    let asked = repo.states(Some(&[99]));
    assert_eq!((asked.len(), &asked[0].state, asked[0].has_script), (1, &NewSyncState::NoScript, false));
    // Handed over, with a test, and no script.
    put(repo.clone(), SPEC, "// TCM script: 0123456789abcdef\ntest('x @tc-42', async () => {});\n");
    assert_eq!(repo.states(Some(&[42]))[0].state, NewSyncState::NoScript);
}

#[test]
fn a_row_says_what_to_know_and_what_stops_the_file() {
    let repo = Repo::new(json!({
        "needs_records": [{ "setup": "old lamp", "why": "one archived lamp" }],
        "suspected_defect": { "step_number": 2, "note": "it keeps the old name", "marked_at": "2026-12-01T00:00:00Z" },
    }));
    let s = script(
        json!([{ "step_number": 1, "actions": [
            click("Publish"),
            json!({ "kind": "expect_database", "database": "shop", "sql": "SELECT 1", "equals": "1" }),
        ] }]),
        json!({ "needs_records": [{ "setup": "old lamp", "why": "one archived lamp" }],
                "suspected_defect": { "step_number": 1, "note": "n", "marked_at": "2026-12-01T00:00:00Z" },
                "area": "Gone Area" }),
    );
    store::save_script(repo.fx.root.path(), &s).unwrap();
    let row = repo.row();
    assert_eq!(
        row.notes,
        vec![
            "Publishes in step 1",
            "Needs 1 record built first",
            "1 check has no Playwright form",
            "Known product defect in step 1",
        ]
    );
    assert_eq!((row.problem.as_deref(), row.can_prepare), (Some(states::GONE_AREA), true));

    let missing = json!([{ "step_number": 1, "actions": [{ "kind": "use_component", "component": "no such part" }] }]);
    store::save_script(repo.fx.root.path(), &script(missing, json!({}))).unwrap();
    let row = repo.row();
    assert_eq!((row.problem.as_deref(), row.can_prepare), (Some(states::BAD_COMPONENT), false));
    assert_eq!(repo.prepare(&[41]).unwrap_err(), format!("Case 41: {}", states::BAD_COMPONENT));
}

#[test]
fn a_changed_spec_is_read_again() {
    let repo = Repo::new(json!({}));
    repo.spec(&[None]);
    assert_eq!(repo.row().state, NewSyncState::NotLinked);
    repo.spec(&[Some(&repo.print())]);
    assert_eq!(repo.row().state, NewSyncState::UpToDate);
    let tests: Vec<SpecTest> = lines::read(repo.clone()).iter().flat_map(|(_, t)| t.to_vec()).collect();
    assert_eq!(tests[0].ids, BTreeSet::from([41]));
}

// ---- The old repo -------------------------------------------------------------

#[test]
fn the_old_repo_takes_no_update_of_a_case_it_no_longer_has() {
    let mut found = presence::Presence::default();
    found.cases.insert(1, Default::default());
    assert_eq!(sync::refuse_gone(&found, &[1]), Ok(()));
    assert_eq!(
        sync::refuse_gone(&found, &[1, 2]).unwrap_err(),
        "Case 2 is no longer in the old Playwright repo, so it cannot be updated there. New tests go to the new repo."
    );
    assert!(sync::refuse_gone(&found, &[2, 3]).unwrap_err().starts_with("Cases 2 and 3 are no longer"));
}
