//! The round-5 Part II fixes to `transform_cases`: honest counts, named
//! keys, positions that exist, a draft that can travel as a path, and a
//! report that echoes what it ignored.

use v2_lib::ai_bridge::{route, BridgeContext};
use v2_lib::model::TestCase;
use v2_lib::step_attachments::StepAttachment;
use v2_lib::steps_xml::Step;
use v2_lib::transform::{apply, parse_ops, parse_ops_full};

fn ctx() -> BridgeContext {
    BridgeContext::default()
}

fn step(action: &str) -> Step {
    Step { action: action.into(), expected: "It happens.".into(), shared: None, attachments: vec![] }
}

fn case(title: &str, steps: Vec<Step>) -> TestCase {
    TestCase { title: title.into(), steps, ..Default::default() }
}

struct TempDir(std::path::PathBuf);
impl TempDir {
    fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir()
            .join(format!("tcm-transform-{nanos}-{}", N.fetch_add(1, Ordering::SeqCst)));
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A repository with a `.test-cases` folder and a context that points at it.
/// In-place writes are allowed there (A9), so these tests do not depend on
/// a file watch.
fn repo_draft(dir: &TempDir, name: &str, text: &str) -> (BridgeContext, std::path::PathBuf) {
    let folder = dir.0.join(".test-cases");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(name);
    std::fs::write(&path, text).unwrap();
    let ctx = BridgeContext {
        working_dir: Some(dir.0.to_string_lossy().to_string()),
        ..Default::default()
    };
    (ctx, path)
}

// ---- §12: an op that matched nothing must not read like one that worked

#[test]
fn a_find_that_matches_nothing_says_so_instead_of_counting_the_filter() {
    let cases = vec![case("A", vec![step("Expand the row.")]), case("B", vec![step("Save.")])];
    let ops = parse_ops(&serde_json::json!([
        { "op": "replace_in_steps", "find": "Expand", "replace": "Open" },
        { "op": "replace_in_steps", "find": "ZZZ_NOT_PRESENT_ZZZ", "replace": "Open" },
    ]))
    .unwrap();
    let (_, report) = apply(cases, &ops);

    // The working op reports the case it CHANGED (1), not the two the
    // absent filter selected; the no-op reports zero plus the check-it
    // line - round 5's probe showed both lines identical at "2 case(s)".
    assert!(
        report.applied[0].contains("modified 1 case(s)"),
        "{:?}",
        report.applied
    );
    assert!(report.applied[1].contains("modified 0 case(s)"), "{:?}", report.applied);
    assert!(
        report.applied.iter().any(|l| l.contains("the find matched no text")),
        "the silent no-op line is missing: {:?}",
        report.applied
    );
}

#[test]
fn remove_step_matching_gets_the_same_no_match_honesty_as_remove_cases() {
    let cases = vec![case("A", vec![step("Step one."), step("Step two.")])];
    let ops = parse_ops(&serde_json::json!([
        { "op": "remove_step_matching", "value": "ZZZ_MATCHES_NOTHING" },
    ]))
    .unwrap();
    let (out, report) = apply(cases, &ops);
    assert_eq!(out[0].steps.len(), 2, "steps must be untouched");
    assert!(report.applied[0].contains("modified 0 case(s)"), "{:?}", report.applied);
    assert!(report.applied.iter().any(|l| l.contains("the find matched no text")));
}

// ---- §11: the missing-key error names the accepted keys, and `action`
// ---- is a legal alias because the schema's field list makes it look right

#[test]
fn remove_step_matching_accepts_action_and_its_error_names_every_key() {
    let ok = parse_ops(&serde_json::json!([
        { "op": "remove_step_matching", "action": "Open the page." },
    ]));
    assert!(ok.is_ok(), "the schema advertises `action`; refusing it is a trap: {ok:?}");

    let err = parse_ops(&serde_json::json!([{ "op": "remove_step_matching" }])).unwrap_err();
    for key in ["value", "find", "action"] {
        assert!(err.contains(key), "the error must name '{key}': {err}");
    }
}

// ---- §13: insert at a position, and the direct split_step op ------------

#[test]
fn insert_cases_lands_where_it_was_asked_not_at_the_end() {
    let cases = vec![case("Alpha", vec![step("s")]), case("Zulu", vec![step("s")])];
    let ops = parse_ops(&serde_json::json!([
        { "op": "insert_cases", "after": "Alpha",
          "cases": [{ "title": "Target", "steps": [{ "action": "s", "expected": "e" }] }] },
    ]))
    .unwrap();
    let (out, report) = apply(cases, &ops);
    let titles: Vec<&str> = out.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, vec!["Alpha", "Target", "Zulu"], "spec order is the point");
    assert!(report.applied[0].contains("at index 1"), "{:?}", report.applied);
}

#[test]
fn insert_cases_at_index_and_before_work_and_a_missed_fragment_warns() {
    let cases = vec![case("Alpha", vec![step("s")]), case("Zulu", vec![step("s")])];
    let ops = parse_ops(&serde_json::json!([
        { "op": "insert_cases", "at_index": 0,
          "cases": [{ "title": "First", "steps": [{ "action": "s", "expected": "e" }] }] },
        { "op": "insert_cases", "before": "NO SUCH TITLE",
          "cases": [{ "title": "Lost", "steps": [{ "action": "s", "expected": "e" }] }] },
    ]))
    .unwrap();
    let (out, report) = apply(cases, &ops);
    assert_eq!(out[0].title, "First");
    // The missed fragment appends rather than dropping the case, and SAYS so.
    assert_eq!(out.last().unwrap().title, "Lost");
    assert!(
        report.warnings.iter().any(|w| w.contains("NO SUCH TITLE")),
        "{:?}",
        report.warnings
    );
}

#[test]
fn the_old_position_spellings_fail_loudly_naming_the_real_ones() {
    // `index`/`at`/`position` used to be swallowed whole (§13/§15).
    let err = parse_ops(&serde_json::json!([
        { "op": "insert_cases", "index": 1,
          "cases": [{ "title": "T", "steps": [{ "action": "s", "expected": "e" }] }] },
    ]))
    .unwrap_err();
    assert!(err.contains("at_index"), "the error must point at the real key: {err}");
}

#[test]
fn split_step_replaces_the_matching_step_in_place() {
    // The 18-case edit from round 5, as ONE operation instead of 5-8.
    let cases = vec![case(
        "No Approval Actions Are Offered",
        vec![
            step("Sign in."),
            step("Navigate to Reviews and click the tab."),
            step("Check the summary."),
        ],
    )];
    let ops = parse_ops(&serde_json::json!([
        { "op": "split_step", "find": "Navigate to Reviews and click",
          "into": [
              { "action": "Navigate to Reviews.", "expected": "The hub opens." },
              { "action": "Click the tab.", "expected": "The tab opens." },
          ] },
    ]))
    .unwrap();
    let (out, report) = apply(cases, &ops);
    let actions: Vec<&str> = out[0].steps.iter().map(|s| s.action.as_str()).collect();
    assert_eq!(
        actions,
        vec!["Sign in.", "Navigate to Reviews.", "Click the tab.", "Check the summary."],
        "the split lands at the matched step's own index"
    );
    assert!(report.applied[0].contains("modified 1 case(s)"), "{:?}", report.applied);
}

// ---- §15: echo what you ignored ----------------------------------------

#[test]
fn unknown_operation_keys_and_dropped_case_fields_are_echoed() {
    let (_, ignored) = parse_ops_full(&serde_json::json!([
        // `find` is not read by set_tags - the §15 class in miniature.
        { "op": "set_tags", "value": "smoke", "find": "oops" },
        // The §15 evidence payload: author/notes/step_number were silently
        // deleted by the rebuild - now they are named. `priority` was in
        // that payload too; it is a real case field now, so it is kept.
        { "op": "insert_cases", "cases": [{
            "title": "Probe One", "author": "avin", "priority": 2,
            "steps": [{ "action": "Step A.", "expected": "A happens.",
                        "notes": "step note", "step_number": 1 }],
            "reviewer_notes": "Kept."
        }] },
    ]))
    .unwrap();
    assert!(
        ignored.iter().any(|l| l.contains("\"find\"") && l.contains("set_tags")),
        "{ignored:?}"
    );
    let dropped = ignored.iter().find(|l| l.contains("cases[0]")).expect("dropped-fields line");
    for k in ["author", "steps.notes", "steps.step_number"] {
        assert!(dropped.contains(k), "'{k}' missing from: {dropped}");
    }
    assert!(!dropped.contains("priority"), "priority is kept, not discarded: {dropped}");
}

/// `area` is one of the keys `insert_cases` actually reads (via
/// `AREA_KEYS`), so it must never show up in the discarded-fields echo -
/// and the inserted case must carry it through.
#[test]
fn insert_cases_keeps_area_and_does_not_report_it_discarded() {
    let cases = vec![case("Alpha", vec![step("s")])];
    let (ops, ignored) = parse_ops_full(&serde_json::json!([
        { "op": "insert_cases", "cases": [{
            "title": "Target", "steps": [{ "action": "s", "expected": "e" }],
            "area": "Manage Events / Grid"
        }] },
    ]))
    .unwrap();
    assert!(
        !ignored.iter().any(|l| l.contains("area")),
        "'area' must not be reported as discarded: {ignored:?}"
    );
    let (out, _) = apply(cases, &ops);
    let inserted = out.iter().find(|c| c.title == "Target").expect("inserted case");
    assert_eq!(inserted.area, "Manage Events / Grid");
}

// ---- §10: the draft travels as a path, and both-sources is refused ------

#[tokio::test]
async fn a_draft_can_be_transformed_from_a_path_and_written_back_in_place() {
    let dir = TempDir::new();
    std::fs::create_dir_all(dir.0.join(".test-cases")).unwrap();
    let path = dir.0.join(".test-cases").join("draft.json");
    let ctx = BridgeContext {
        working_dir: Some(dir.0.to_string_lossy().into_owned()),
        ..BridgeContext::default()
    };
    std::fs::write(
        &path,
        serde_json::json!({ "test_cases": [
            { "title": "A", "steps": [{ "action": "Expand the row.", "expected": "Opens." }] }
        ]})
        .to_string(),
    )
    .unwrap();

    let body = serde_json::json!({
        "path": path.to_string_lossy(),
        "in_place": true,
        "operations": [ { "op": "replace_in_steps", "find": "Expand", "replace": "Open" } ],
    })
    .to_string();
    let (status, out) = route(&ctx, None, "POST", "/transform", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");

    // No JSON echo - the write-back IS the result - and the file changed.
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert!(v.get("test_cases").is_none(), "in_place must not echo the draft: {out}");
    assert_eq!(v["cases"], 1);
    let on_disk = std::fs::read_to_string(&path).unwrap();
    assert!(on_disk.contains("Open the row."), "the file was not rewritten: {on_disk}");
    assert!(!std::path::Path::new(&format!("{}.tmp", path.display())).exists());
}

#[tokio::test]
async fn path_and_inline_json_together_is_a_400_not_a_silent_preference() {
    let dir = TempDir::new();
    let path = dir.0.join("draft.json");
    std::fs::write(&path, "[]").unwrap();
    let body = serde_json::json!({
        "path": path.to_string_lossy(),
        "test_cases": "[]",
        "operations": [],
    })
    .to_string();
    let (status, out) = route(&ctx(), None, "POST", "/transform", &body, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
    assert!(out.contains("not both"), "{out}");
}

#[tokio::test]
async fn in_place_without_a_path_is_refused() {
    let body = serde_json::json!({
        "test_cases": "[{\"title\":\"A\",\"steps\":[{\"action\":\"s\",\"expected\":\"e\"}]}]",
        "in_place": true,
        "operations": [],
    })
    .to_string();
    let (status, out) = route(&ctx(), None, "POST", "/transform", &body, "1.0.0").await;
    assert_eq!(status, 400, "{out}");
}

#[tokio::test]
async fn unknown_request_arguments_surface_in_the_reports_ignored_list() {
    let body = serde_json::json!({
        "test_cases": "[{\"title\":\"A\",\"steps\":[{\"action\":\"s\",\"expected\":\"e\"}]}]",
        "dry_run": true, // transform has no dry_run - it must not vanish
        "operations": [],
    })
    .to_string();
    let (status, out) = route(&ctx(), None, "POST", "/transform", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let ignored = v["report"]["ignored"].as_array().unwrap();
    assert!(
        ignored.iter().any(|l| l.as_str().unwrap_or("").contains("dry_run")),
        "{out}"
    );
}

// ---- round 6 §1: reviewer_notes are finally editable --------------------

fn noted(title: &str, notes: &str) -> TestCase {
    TestCase { reviewer_notes: notes.into(), ..case(title, vec![step("s")]) }
}

#[test]
fn replace_in_notes_edits_only_the_notes_and_counts_honestly() {
    // The §1 probe, inverted: the find-string planted in every field, and
    // only reviewer_notes may change.
    let mut c = noted("Has FIND in title: FIND", "Spec: FIND section 5");
    c.preconditions = "FIND".into();
    c.tags = "FIND".into();
    c.steps = vec![step("FIND the row.")];
    let cases = vec![c, noted("Untouched", "nothing to see")];
    let ops = parse_ops(&serde_json::json!([
        { "op": "replace_in_notes", "find": "FIND", "replace": "Step9 - FDP.md" },
    ]))
    .unwrap();
    let (out, report) = apply(cases, &ops);
    assert_eq!(out[0].reviewer_notes, "Spec: Step9 - FDP.md section 5");
    assert_eq!(out[0].title, "Has FIND in title: FIND", "title untouched");
    assert_eq!(out[0].preconditions, "FIND", "preconditions untouched");
    assert_eq!(out[0].tags, "FIND", "tags untouched");
    assert_eq!(out[0].steps[0].action, "FIND the row.", "steps untouched");
    assert!(report.applied[0].contains("modified 1 case(s)"), "{:?}", report.applied);
}

#[test]
fn set_reviewer_notes_overwrites_and_requires_a_value() {
    let cases = vec![noted("A", "old")];
    let ops = parse_ops(&serde_json::json!([
        { "op": "set_reviewer_notes", "value": "new note" },
    ]))
    .unwrap();
    let (out, _) = apply(cases, &ops);
    assert_eq!(out[0].reviewer_notes, "new note");

    let err = parse_ops(&serde_json::json!([{ "op": "set_reviewer_notes" }])).unwrap_err();
    assert!(err.contains("value"), "{err}");
}

fn in_area(title: &str, area: &str) -> TestCase {
    TestCase { area: area.into(), ..case(title, vec![step("s")]) }
}

// ---- set_area / where.area_is -------------------------------------------

#[test]
fn set_area_overwrites_normalises_and_clears() {
    let cases = vec![in_area("A", "Old"), in_area("B", "")];
    let ops = parse_ops(&serde_json::json!([
        { "op": "set_area", "value": "Manage Events/Create /  / Validation " },
    ]))
    .unwrap();
    let (out, report) = apply(cases, &ops);
    assert_eq!(out[0].area, "Manage Events / Create / Validation");
    assert_eq!(out[1].area, "Manage Events / Create / Validation");
    assert!(report.applied[0].starts_with("Set area to 'Manage Events / Create / Validation'"), "{:?}", report.applied);

    let ops = parse_ops(&serde_json::json!([{ "op": "set_area", "value": "" }])).unwrap();
    let (out, report) = apply(out, &ops);
    assert_eq!(out[0].area, "");
    assert!(report.applied[0].starts_with("Cleared area"), "{:?}", report.applied);

    let err = parse_ops(&serde_json::json!([{ "op": "set_area" }])).unwrap_err();
    assert!(err.contains("value"), "{err}");
}

#[test]
fn area_is_selects_one_area_case_insensitively_by_normalised_path() {
    let cases = vec![
        in_area("A", "Manage Events / Create"),
        in_area("B", "manage events/create"),
        in_area("C", "Manage Events / Edit"),
        in_area("D", ""),
    ];
    let ops = parse_ops(&serde_json::json!([
        { "op": "set_area", "value": "Events / Create", "where": { "area_is": "MANAGE EVENTS /CREATE" } },
    ]))
    .unwrap();
    let (out, report) = apply(cases, &ops);
    assert_eq!(out[0].area, "Events / Create");
    assert_eq!(out[1].area, "Events / Create");
    assert_eq!(out[2].area, "Manage Events / Edit", "another area is left alone");
    assert_eq!(out[3].area, "", "a case with no area is not in that area");
    assert!(report.applied[0].contains("modified 2 case(s)"), "{:?}", report.applied);

    // An empty area_is is the way to address the cases that have none.
    let ops = parse_ops(&serde_json::json!([
        { "op": "set_area", "value": "Unsorted", "where": { "area_is": "" } },
    ]))
    .unwrap();
    let (out, _) = apply(out, &ops);
    assert_eq!(out[3].area, "Unsorted");
    assert_eq!(out[0].area, "Events / Create");

    // remove_cases accepts area_is as its required filter.
    let ops = parse_ops(&serde_json::json!([
        { "op": "remove_cases", "where": { "area_is": "Manage Events / Edit" } },
    ]))
    .unwrap();
    let (out, _) = apply(out, &ops);
    assert_eq!(out.len(), 3);
    assert!(out.iter().all(|c| c.title != "C"));
}

#[test]
fn set_area_echoes_keys_it_does_not_read() {
    let (_, ignored) = parse_ops_full(&serde_json::json!([
        { "op": "set_area", "value": "X", "find": "y" },
    ]))
    .unwrap();
    assert!(ignored.iter().any(|s| s.contains("find")), "{ignored:?}");
}

#[test]
fn normalise_area_trims_segments_and_drops_empty_ones() {
    use v2_lib::import_parser::normalise_area;
    assert_eq!(normalise_area(" Manage Events/Create "), "Manage Events / Create");
    assert_eq!(normalise_area("A //  / B"), "A / B");
    assert_eq!(normalise_area("  "), "");
    assert_eq!(normalise_area("/"), "");
}

// ---- round 6 §5: where.at_index addresses one of two title twins --------

#[test]
fn at_index_addresses_exactly_one_of_two_identical_cases() {
    // The fan-out collision: two legitimately different cases whose titles
    // converged. Every text filter matches both; the index picks one.
    let cases = vec![
        case("Alerts - No Notification When Cycle Inactive", vec![step("a")]),
        case("Alerts - No Notification When Cycle Inactive", vec![step("b")]),
    ];
    let ops = parse_ops(&serde_json::json!([
        { "op": "suffix_title", "value": " (SYS_03)", "where": { "at_index": 1 } },
    ]))
    .unwrap();
    let (out, report) = apply(cases, &ops);
    assert_eq!(out[0].title, "Alerts - No Notification When Cycle Inactive");
    assert_eq!(out[1].title, "Alerts - No Notification When Cycle Inactive (SYS_03)");
    assert!(report.applied[0].contains("applied to 1 case(s)"), "{:?}", report.applied);
}

#[test]
fn at_index_composes_with_text_filters_and_validates_its_type() {
    // AND semantics: index 0's module is not "Auth", so nothing matches.
    let mut c = case("A", vec![step("s")]);
    c.module_value = "Payments".into();
    let ops = parse_ops(&serde_json::json!([
        { "op": "set_tags", "value": "x", "where": { "at_index": 0, "module_is": "Auth" } },
    ]))
    .unwrap();
    let (out, report) = apply(vec![c], &ops);
    assert_eq!(out[0].tags, "");
    assert!(
        report.applied.iter().any(|l| l.contains("nothing matched")),
        "{:?}",
        report.applied
    );

    let err = parse_ops(&serde_json::json!([
        { "op": "set_tags", "value": "x", "where": { "at_index": "one" } },
    ]))
    .unwrap_err();
    assert!(err.contains("non-negative integer"), "{err}");
}

#[test]
fn remove_cases_accepts_an_index_only_filter() {
    let cases = vec![case("Keep", vec![step("a")]), case("Drop", vec![step("b")])];
    let ops = parse_ops(&serde_json::json!([
        { "op": "remove_cases", "where": { "at_index": 1 } },
    ]))
    .unwrap();
    let (out, _) = apply(cases, &ops);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].title, "Keep");
}

// ---- round 8 §7.2: normalise_citations ----------------------------------

use v2_lib::transform::{normalise_citation_notes, CitationOutcome};

#[test]
fn a_quote_above_the_pointer_moves_beneath_it_in_quotation_marks() {
    let notes = "Checks the report identifies the right person.\n\n> Report Navigator resolves the context accordingly\n\nSpec: R.md General Requirements\n\nThe counterpart negative is a separate case.";
    let (out, outcome) = normalise_citation_notes(notes);
    assert!(matches!(outcome, CitationOutcome::Normalised));
    assert_eq!(
        out,
        "Checks the report identifies the right person.\n\nSpec: R.md General Requirements\n\n> \"Report Navigator resolves the context accordingly\"\n\nThe counterpart negative is a separate case."
    );
    // And the accepted form is what parse_citations reads as a quote.
    let c = v2_lib::speccov::parse_citations(&out).unwrap();
    assert_eq!(c.specs[0].quote.as_deref(), Some("Report Navigator resolves the context accordingly"));
}

#[test]
fn a_two_line_quote_above_the_pointer_is_joined_with_a_space() {
    let notes = "Checks the report identifies the right person.\n\n> first half\n> second half\n\nSpec: R.md General Requirements";
    let (out, outcome) = normalise_citation_notes(notes);
    assert!(matches!(outcome, CitationOutcome::Normalised));
    assert_eq!(
        out,
        "Checks the report identifies the right person.\n\nSpec: R.md General Requirements\n\n> \"first half second half\""
    );
}

#[test]
fn a_table_row_becomes_an_exemption_and_the_block_is_kept() {
    let notes = "Checks the four fields.\n\n> | Employee Details | Name, ID |\n\nSpec: R.md Report Design";
    let (out, outcome) = normalise_citation_notes(notes);
    assert!(matches!(outcome, CitationOutcome::Exempted("table/diagram")));
    assert_eq!(
        out,
        "Checks the four fields.\n\nSpec: R.md Report Design - no quotable text (table/diagram)\n\n> | Employee Details | Name, ID |"
    );
    let c = v2_lib::speccov::parse_citations(&out).unwrap();
    assert!(c.specs[0].exemption.is_some() && c.specs[0].quote.is_none());
}

#[test]
fn sql_is_code_not_prose() {
    let notes = "Spec: R.md Database Scripts\n\n> SELECT emp_id FROM perf_cycle WHERE stage = 'done'";
    let (_, outcome) = normalise_citation_notes(notes);
    assert!(matches!(outcome, CitationOutcome::Exempted("code-not-prose")));
}

#[test]
fn an_already_correct_note_is_unchanged_and_the_op_is_idempotent() {
    let good = "Checks it.\n\nSpec: R.md 7.1\n\n> \"The list refreshes.\"";
    let (out, outcome) = normalise_citation_notes(good);
    assert!(matches!(outcome, CitationOutcome::Unchanged));
    assert_eq!(out, good);
    let messy = "> The list refreshes.\nSpec: R.md 7.1";
    let (once, _) = normalise_citation_notes(messy);
    let (twice, second) = normalise_citation_notes(&once);
    assert_eq!(once, twice);
    assert!(matches!(second, CitationOutcome::Unchanged));
}

#[test]
fn two_pointers_or_two_blocks_are_left_for_a_person() {
    let (out, outcome) = normalise_citation_notes("> a\nSpec: A.md 1\nSpec: B.md 2");
    assert!(matches!(outcome, CitationOutcome::ByHand(ref why) if why.contains("2 Spec lines")));
    assert_eq!(out, "> a\nSpec: A.md 1\nSpec: B.md 2", "untouched");
    let (_, outcome) = normalise_citation_notes("> a\n\n> b\nSpec: A.md 1");
    assert!(matches!(outcome, CitationOutcome::ByHand(ref why) if why.contains("2 blockquotes")));
    let (_, outcome) = normalise_citation_notes("Spec: A.md 1\nprose only");
    assert!(matches!(outcome, CitationOutcome::Unchanged), "nothing to move");
}

#[test]
fn the_op_reports_per_case() {
    let cases = vec![
        noted("Moves", "> q\nSpec: A.md 1"),
        noted("Table", "> | a |\nSpec: A.md 2"),
        noted("Fine", "Spec: A.md 3\n> \"q\""),
        noted("Skipped", "> q\nSpec: A.md 4"),
    ];
    let ops = parse_ops(&serde_json::json!([
        { "op": "normalise_citations" }
    ]))
    .unwrap();
    let (out, report) = apply(cases, &ops);
    assert_eq!(out[0].reviewer_notes, "Spec: A.md 1\n\n> \"q\"");
    assert!(out[1].reviewer_notes.starts_with("Spec: A.md 2 - no quotable text (table/diagram)"));
    assert_eq!(out[2].reviewer_notes, "Spec: A.md 3\n> \"q\"", "already correct stays byte-identical");
    let line = &report.applied[0];
    assert!(line.contains("2 normalised") && line.contains("1 exempted") && line.contains("1 unchanged"), "{line}");
    assert!(report.warnings.iter().any(|w| w.contains("Table") && w.contains("table/diagram")), "{:?}", report.warnings);
}

// ---- round 8 §10: the fields transform could not reach --------------------

/// The claim in §10 - "replaces only the first occurrence" - is false for
/// this code, and this pins it so the question stays settled.
#[test]
fn replace_in_ops_replace_every_occurrence_and_report_the_count() {
    let mut c = noted("Appraisee and Appraisee", "Appraisee, Appraisee, Appraisee");
    c.steps = vec![step("Appraisee opens; Appraisee saves.")];
    let cases = vec![c, noted("lowercase appraisee only", "an appraisee")];
    let ops = parse_ops(&serde_json::json!([
        { "op": "replace_in_title", "find": "Appraisee", "replace": "Employee" },
        { "op": "replace_in_notes", "find": "Appraisee", "replace": "Employee" },
        { "op": "replace_in_steps", "find": "Appraisee", "replace": "Employee" },
    ]))
    .unwrap();
    let (out, report) = apply(cases, &ops);
    assert_eq!(out[0].title, "Employee and Employee");
    assert_eq!(out[0].reviewer_notes, "Employee, Employee, Employee");
    assert_eq!(out[0].steps[0].action, "Employee opens; Employee saves.");
    assert!(report.applied[0].contains("2 occurrence(s)"), "{:?}", report.applied);
    assert!(report.applied.iter().any(|l| l.contains("3 occurrence(s)")), "{:?}", report.applied);
    // The case-variant hint: what actually left cases behind in the field.
    assert!(
        report.warnings.iter().any(|w| w.contains("different capitalisation") && w.contains("1 case")),
        "{:?}",
        report.warnings
    );
}

/// Review of round 8 §10: `replace_in_steps` counted `variants` once per
/// offending STEP, not once per case, so a case with two case-variant-only
/// steps was reported as "2 case(s)" - contradicting the warning's own
/// text. A case with several such steps is still one case.
#[test]
fn replace_in_steps_counts_a_case_with_several_variant_steps_once() {
    let mut two_step_variant = case("Two-step case", vec![
        step("appraisee opens the form."),
        step("appraisee saves the form."),
    ]);
    two_step_variant.steps[0].expected = "It happens.".into();
    let exact_hit = case("Exact case", vec![step("Appraisee opens the form.")]);
    let cases = vec![two_step_variant, exact_hit];
    let ops = parse_ops(&serde_json::json!([
        { "op": "replace_in_steps", "find": "Appraisee", "replace": "Employee" },
    ]))
    .unwrap();
    let (_out, report) = apply(cases, &ops);
    let variant_warnings: Vec<&String> = report
        .warnings
        .iter()
        .filter(|w| w.contains("different capitalisation"))
        .collect();
    assert_eq!(variant_warnings.len(), 1, "{:?}", report.warnings);
    assert!(variant_warnings[0].contains("1 case"), "{:?}", variant_warnings);
}

/// `comment` is the developer's field. No op writes it, and the op that
/// once did is gone - an assistant asking for it is told so, by name.
#[test]
fn no_op_can_write_the_comment_field() {
    let mut c = noted("A", "n");
    c.preconditions = "Signed in as Appraisee".into();
    c.comment = "Blocked on a decision".into();
    let ops = parse_ops(&serde_json::json!([
        { "op": "replace_in_preconditions", "find": "Appraisee", "replace": "Employee" },
    ]))
    .unwrap();
    let (out, _) = apply(vec![c.clone()], &ops);
    assert_eq!(out[0].preconditions, "Signed in as Employee");
    assert_eq!(out[0].comment, "Blocked on a decision", "the comment is untouched");
    let err = parse_ops(&serde_json::json!([{ "op": "set_comment", "value": "Reviewed" }])).unwrap_err();
    assert!(err.contains("unknown op"), "{err}");
    assert!(err.contains("developer's"), "says why, not just that: {err}");
    let err = parse_ops(&serde_json::json!([{ "op": "replace_in_preconditions", "find": "", "replace": "x" }])).unwrap_err();
    assert!(err.contains("find"), "{err}");
}

/// The op table is one list, used by the server's refusal AND (through
/// mcp/catalogue.rs) by the tool's description. Three ops were reachable but
/// unlisted in the description; this pins that every name the parser
/// accepts is in the list, and every name in the list is accepted.
#[test]
fn supported_ops_is_the_parsers_whole_vocabulary() {
    use v2_lib::transform::SUPPORTED_OPS;
    assert_eq!(SUPPORTED_OPS.len(), 27);
    assert!(!SUPPORTED_OPS.contains(&"set_comment"));
    for name in SUPPORTED_OPS {
        let extra = match name {
            "replace_in_title" | "replace_in_steps" | "replace_in_notes" | "replace_in_preconditions" => {
                r#","find":"a","replace":"b""#
            }
            "prepend_step" | "append_step" => r#","action":"Do it","expected":"Done""#,
            "split_step" => r#","find":"a","into":[{"action":"x","expected":"y"}]"#,
            "remove_cases" => r#","where":{"title_contains":"x"}"#,
            "attach_file" => r#","path":"C:/shots/a.png","step":1,"where":{"at_index":0}"#,
            "remove_attachment" => r#","name":"a.png""#,
            "insert_cases" => r#","cases":[{"title":"T","steps":[{"action":"a","expected":"b"}]}]"#,
            "sort_by" | "group_by" => r#","value":"title""#,
            "set_findings" => r#","value":[{"kind":"spec","title":"AC-3 contradicts the table"}]"#,
            "set_automation_status" => r#","value":"Planned""#,
            _ => r#","value":"x""#,
        };
        let json = format!(r#"[{{"op":"{name}"{extra}}}]"#);
        let ops: serde_json::Value = serde_json::from_str(&json).unwrap();
        let res = parse_ops(&ops);
        assert!(res.is_ok(), "{name}: {res:?}");
    }
    let err = parse_ops(&serde_json::json!([{ "op": "nope" }])).unwrap_err();
    for name in SUPPORTED_OPS {
        assert!(err.contains(name), "the refusal lists {name}: {err}");
    }
}

/// A blanket replace that lands inside a verbatim quote silently breaks the
/// citation contract; the diff does not show it. The report has to.
#[test]
fn a_replacement_inside_a_verbatim_quote_is_reported() {
    let cases = vec![noted("Q", "Checks it.\nSpec: S.md 1\n> \"The Appraisee list refreshes.\"")];
    let ops = parse_ops(&serde_json::json!([
        { "op": "replace_in_notes", "find": "Appraisee", "replace": "Employee" }
    ]))
    .unwrap();
    let (_, report) = apply(cases, &ops);
    assert!(
        report.warnings.iter().any(|w| w.contains("inside a verbatim quote") && w.contains("1 ")),
        "{:?}",
        report.warnings
    );
}

/// Findings ride along: an op that rewrites a case leaves its findings as
/// they were, and none can write them.
#[test]
fn transforms_carry_findings_through_unchanged() {
    let mut c = noted("A", "n");
    c.findings = vec![v2_lib::model::CaseFinding {
        kind: "code".into(),
        subject: "Index.cs".into(),
        title: "Null check".into(),
        detail: String::new(),
    }];
    let ops = parse_ops(&serde_json::json!([{ "op": "prefix_title", "value": "X " }])).unwrap();
    let (out, _) = apply(vec![c], &ops);
    assert_eq!(out[0].title, "X A");
    assert_eq!(out[0].findings.len(), 1);
    assert_eq!(out[0].findings[0].title, "Null check");
}

/// `set_findings` is the one op that writes the assistant's own field: it
/// REPLACES the matched case's findings with the list given, in the
/// file's shape (objects, or bare strings for the case itself). A bad kind
/// or an entry without a title refuses the whole op rather than writing a
/// partial list, and the scope filter applies like any other op.
#[test]
fn set_findings_replaces_the_list_and_validates_it() {
    let mut a = noted("A", "n");
    a.findings = vec![v2_lib::model::CaseFinding { kind: "code".into(), subject: String::new(), title: "old".into(), detail: String::new() }];
    let b = noted("B", "n");
    let ops = parse_ops(&serde_json::json!([{
        "op": "set_findings",
        "where": { "title_contains": "A" },
        "value": [
            { "kind": "spec", "subject": "Orders.md 7.7", "title": "AC-3 contradicts the table", "detail": "Table says **closed**." },
            "Step 3 expects a toast the spec never mentions"
        ]
    }]))
    .unwrap();
    let (out, report) = apply(vec![a, b], &ops);
    assert_eq!(out[0].findings.len(), 2, "replaced, not appended");
    assert_eq!(out[0].findings[0].kind, "spec");
    assert_eq!(out[0].findings[0].subject, "Orders.md 7.7");
    assert_eq!(out[0].findings[1].kind, "test_case", "a bare string is about the case itself");
    assert!(out[1].findings.is_empty(), "the unmatched case is untouched");
    assert!(report.applied.iter().any(|l| l.contains("finding")), "{:?}", report.applied);

    let err = parse_ops(&serde_json::json!([{ "op": "set_findings", "value": [{ "kind": "vibes", "title": "x" }] }])).unwrap_err();
    assert!(err.contains("test_case, spec or code"), "{err}");
    let err = parse_ops(&serde_json::json!([{ "op": "set_findings", "value": [{ "kind": "spec" }] }])).unwrap_err();
    assert!(err.contains("no title"), "{err}");
    let err = parse_ops(&serde_json::json!([{ "op": "set_findings", "value": "not a list" }])).unwrap_err();
    assert!(err.contains("list"), "{err}");
}

#[tokio::test]
async fn an_in_place_transform_of_a_bom_file_keeps_its_specs_and_comments() {
    let dir = TempDir::new();
    let doc = serde_json::json!({
        "specs": ["Spec.md"],
        "comments": "whole-set note",
        "test_cases": [{ "title": "A", "steps": [{ "action": "Expand the row.", "expected": "Opens." }] }]
    });
    let (ctx, path) = repo_draft(&dir, "bom.json", &format!("\u{feff}{doc}"));
    let body = serde_json::json!({
        "path": path.to_string_lossy(),
        "in_place": true,
        "operations": [ { "op": "replace_in_steps", "find": "Expand", "replace": "Open" } ],
    })
    .to_string();
    let (status, out) = route(&ctx, None, "POST", "/transform", &body, "1.0.0").await;
    assert_eq!(status, 200, "{out}");

    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.starts_with('\u{feff}'));
    let written: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(written["specs"], serde_json::json!(["Spec.md"]), "{text}");
    assert_eq!(written["comments"], "whole-set note");
    assert_eq!(written["test_cases"][0]["steps"][0]["action"], "Open the row.");
}

/// A comment autosave holds NOTE_WRITE across its read and its write. An
/// in-place transform that ignored the lock could land between the two and
/// be silently reverted by the comment's write of the older text.
#[test]
fn an_in_place_transform_waits_for_the_draft_write_lock() {
    let dir = TempDir::new();
    let original = serde_json::json!({ "test_cases": [
        { "title": "A", "steps": [{ "action": "Expand the row.", "expected": "Opens." }] }
    ]})
    .to_string();
    let (ctx, path) = repo_draft(&dir, "locked.json", &original);
    let body = serde_json::json!({
        "path": path.to_string_lossy(),
        "in_place": true,
        "operations": [ { "op": "replace_in_steps", "find": "Expand", "replace": "Open" } ],
    })
    .to_string();

    let held = v2_lib::filewatch::NOTE_WRITE.lock().unwrap();
    let worker = std::thread::spawn(move || {
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(route(&ctx, None, "POST", "/transform", &body, "1.0.0"))
    });
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert!(!worker.is_finished(), "the transform ran while a comment save held the file");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);

    drop(held);
    let (status, out) = worker.join().unwrap();
    assert_eq!(status, 200, "{out}");
    assert!(std::fs::read_to_string(&path).unwrap().contains("Open the row."));
}

// ---- review E4/E5: remove_cases' guard and insert_cases' readers --------

#[test]
fn remove_cases_refuses_an_empty_title_filter() {
    for t in ["", "   "] {
        let err = parse_ops(&serde_json::json!([
            { "op": "remove_cases", "where": { "title_contains": t } }
        ]))
        .unwrap_err();
        assert!(err.contains("title_contains"), "{err}");
    }
    // It looks like a filter but is not one, even next to a real one.
    assert!(parse_ops(&serde_json::json!([
        { "op": "remove_cases", "where": { "title_contains": "", "has_tag": "smoke" } }
    ]))
    .is_err());
    assert!(parse_ops(&serde_json::json!([
        { "op": "remove_cases", "where": { "title_contains": "Login" } }
    ]))
    .is_ok());
}

fn insert_one(case: serde_json::Value) -> Result<Vec<v2_lib::transform::Operation>, String> {
    parse_ops(&serde_json::json!([{ "op": "insert_cases", "cases": [case] }]))
}

#[test]
fn insert_cases_reads_ids_the_way_the_importer_does() {
    let ops = insert_one(serde_json::json!({
        "title": "T", "id": "12345", "steps": [{ "action": "s", "expected": "e" }]
    }))
    .unwrap();
    let (out, _) = apply(vec![], &ops);
    assert_eq!(out[0].update_id, Some(12345), "a string id is an UPDATE, as on import");

    for bad in [
        serde_json::json!(4294967419i64),
        serde_json::json!(0),
        serde_json::json!(-5),
        serde_json::json!("abc"),
        serde_json::json!(12.5),
    ] {
        let err = insert_one(serde_json::json!({
            "title": "T", "id": bad.clone(), "steps": [{ "action": "s", "expected": "e" }]
        }))
        .unwrap_err();
        assert!(err.contains("not a valid work item id"), "{bad}: {err}");
    }
}

#[test]
fn insert_cases_joins_a_list_of_tags_like_the_importer() {
    let ops = insert_one(serde_json::json!({
        "title": "T", "tags": ["auth", " smoke ", ""], "steps": [{ "action": "s", "expected": "e" }]
    }))
    .unwrap();
    let (out, _) = apply(vec![], &ops);
    assert_eq!(out[0].tags, "auth; smoke");
}

#[test]
fn insert_cases_refuses_a_case_with_no_step_that_has_an_action() {
    for steps in [
        serde_json::json!([]),
        serde_json::json!([{ "action": "", "expected": "e" }]),
        serde_json::Value::Null,
    ] {
        let err = insert_one(serde_json::json!({ "title": "T", "steps": steps.clone() })).unwrap_err();
        assert!(err.contains("no step with an action"), "{steps}: {err}");
    }
    // A blank step next to a real one is dropped, and the report says so.
    let (ops, ignored) = parse_ops_full(&serde_json::json!([{ "op": "insert_cases", "cases": [{
        "title": "T",
        "steps": [{ "action": "", "expected": "x" }, { "action": "Go.", "expected": "" }]
    }] }]))
    .unwrap();
    let (out, _) = apply(vec![], &ops);
    assert_eq!(out[0].steps.len(), 1);
    assert!(ignored.iter().any(|l| l.contains("step 1 has no action")), "{ignored:?}");
}

/// Carried from Task 11's review: `insert_cases` used to map every step to
/// `{action, expected, shared: None}`, so an AI-inserted case carrying a
/// step `{"shared": N}` lost the reference and became an empty step the
/// importer would drop on the next round trip.
#[test]
fn insert_cases_keeps_a_shared_step_reference() {
    let ops = insert_one(serde_json::json!({
        "title": "T",
        "steps": [{ "shared": 999 }]
    }))
    .unwrap();
    let (out, _) = apply(vec![], &ops);
    assert_eq!(out[0].steps.len(), 1);
    assert_eq!(out[0].steps[0].shared, Some(999));
}

// ---- review round 2: one step reader, shared by the importer and insert_cases ----

/// `case_steps_of` used to be a second copy of the importer's step loop, and
/// it had already drifted: an invalid `shared` next to a real `action` was
/// folded to a plain action step here, while a real import warns and drops
/// the whole step (an invalid Shared Steps reference is a hard failure, not
/// a fallback to the text alongside it). Both paths now go through one
/// reader, so the same steps JSON produces the same steps either way.
#[test]
fn insert_cases_reads_steps_exactly_as_the_importer_does() {
    let steps_json = serde_json::json!([
        { "shared": 0, "action": "Click X" },
        { "step": "Type the password.", "result": "It is masked." },
        { "action": "", "expected": "" },
        { "shared": 42 },
    ]);

    let file = serde_json::json!({ "test_cases": [
        { "title": "T", "steps": steps_json.clone() }
    ]})
    .to_string();
    let imported = v2_lib::import_parser::parse_json_text(&file).unwrap();
    let imported_steps = imported.cases[0].steps.clone();

    let ops = insert_one(serde_json::json!({ "title": "T", "steps": steps_json })).unwrap();
    let (out, _) = apply(vec![], &ops);

    assert_eq!(
        out[0].steps, imported_steps,
        "insert_cases must read steps exactly as a real import does"
    );
    // Sanity: the equality above is not vacuous - the invalid-shared step
    // really was dropped and the "step"/"result" aliases really were read.
    assert_eq!(imported_steps.len(), 2, "{imported_steps:?}");
    assert_eq!(imported_steps[0].action, "Type the password.");
    assert_eq!(imported_steps[0].expected, "It is masked.");
    assert_eq!(imported_steps[1].shared, Some(42));
}

/// The blank-step "dropped" echo used to test `sv["action"]` directly, so a
/// step given under the `"step"` alias was reported dropped even though
/// `insert_cases` kept it.
#[test]
fn insert_cases_does_not_echo_a_dropped_message_for_an_aliased_step() {
    let (ops, ignored) = parse_ops_full(&serde_json::json!([{ "op": "insert_cases", "cases": [{
        "title": "T",
        "steps": [{ "step": "Click X", "result": "Y" }]
    }] }]))
    .unwrap();
    let (out, _) = apply(vec![], &ops);
    assert_eq!(out[0].steps.len(), 1);
    assert!(!ignored.iter().any(|l| l.contains("has no action")), "{ignored:?}");
}

// ---- step attachments ---------------------------------------------------

fn with_attachments(action: &str, atts: Vec<StepAttachment>) -> Step {
    Step { action: action.into(), expected: "".into(), shared: None, attachments: atts }
}

fn existing(id: &str, name: &str) -> StepAttachment {
    StepAttachment { id: Some(id.into()), name: name.into(), ..Default::default() }
}

#[test]
fn attach_file_adds_to_step_and_remove_attachment_moves_existing_to_removed() {
    let cases = vec![case(
        "C",
        vec![with_attachments("One", vec![existing("g1", "old.png")]), step("Two")],
    )];
    let ops = parse_ops(&serde_json::json!([
        { "op": "attach_file", "path": "C:/shots/new.png", "step": 2, "where": { "at_index": 0 } },
        { "op": "remove_attachment", "name": "OLD.png" },
    ]))
    .unwrap();
    let (out, report) = apply(cases, &ops);
    assert_eq!(out[0].steps[1].attachments.len(), 1, "{report:?}");
    let a = &out[0].steps[1].attachments[0];
    assert_eq!((a.path.as_deref(), a.name.as_str()), (Some("C:/shots/new.png"), "new.png"));
    assert!(out[0].steps[0].attachments.is_empty());
    assert_eq!(out[0].removed_attachments, vec!["g1".to_string()]);

    // A new (path) attachment is just dropped: nothing to unlink.
    let ops = parse_ops(&serde_json::json!([{ "op": "remove_attachment", "name": "new.png", "step": 2 }])).unwrap();
    let (out2, _) = apply(out, &ops);
    assert!(out2[0].steps[1].attachments.is_empty());
    assert_eq!(out2[0].removed_attachments, vec!["g1".to_string()]);
}

#[test]
fn attach_file_declines_in_words() {
    let shared = Step { shared: Some(9), ..Default::default() };
    let cases = vec![case("C", vec![step("One"), shared])];
    let ops = parse_ops(&serde_json::json!([
        { "op": "attach_file", "path": "C:/a.png", "step": 5, "where": { "at_index": 0 } },
        { "op": "attach_file", "path": "C:/a.png", "step": 2, "where": { "at_index": 0 } },
        { "op": "remove_attachment", "name": "nothing.png" },
    ]))
    .unwrap();
    let (out, report) = apply(cases, &ops);
    assert!(out[0].steps.iter().all(|s| s.attachments.is_empty()));
    let w = report.warnings.join("
");
    assert!(w.contains("no step 5"), "{w}");
    assert!(w.contains("Shared Steps"), "{w}");
    assert!(w.contains("nothing.png"), "{w}");
    // Bad input is refused at parse time.
    assert!(parse_ops(&serde_json::json!([{ "op": "attach_file", "path": "C:/a.png", "where": { "at_index": 0 } }])).is_err());
    assert!(parse_ops(&serde_json::json!([{ "op": "attach_file", "path": "", "step": 1, "where": { "at_index": 0 } }])).is_err());
    assert!(parse_ops(&serde_json::json!([{ "op": "attach_file", "path": "//srv/share/a.png", "step": 1, "where": { "at_index": 0 } }])).is_err());
    assert!(parse_ops(&serde_json::json!([{ "op": "remove_attachment" }])).is_err());
}

#[test]
fn split_step_keeps_attachments_on_first_part() {
    let cases = vec![case(
        "C",
        vec![with_attachments("Fill and save", vec![existing("g1", "a.png")]), step("Other")],
    )];
    let ops = parse_ops(&serde_json::json!([{
        "op": "split_step", "find": "fill and save",
        "into": [{ "action": "Fill", "expected": "" }, { "action": "Save", "expected": "" }],
    }]))
    .unwrap();
    let (out, _) = apply(cases, &ops);
    assert_eq!(out[0].steps.len(), 3);
    assert_eq!(out[0].steps[0].attachments.len(), 1);
    assert!(out[0].steps[1].attachments.is_empty());
    assert!(out[0].removed_attachments.is_empty());
}

#[test]
fn remove_step_matching_moves_existing_ids_to_removed() {
    let cases = vec![case(
        "C",
        vec![
            with_attachments("Preamble", vec![existing("g1", "a.png"), StepAttachment { path: Some("C:/x.png".into()), name: "x.png".into(), ..Default::default() }]),
            step("Real"),
        ],
    )];
    let ops = parse_ops(&serde_json::json!([{ "op": "remove_step_matching", "value": "preamble" }])).unwrap();
    let (out, _) = apply(cases, &ops);
    assert_eq!(out[0].steps.len(), 1);
    assert_eq!(out[0].removed_attachments, vec!["g1".to_string()], "only existing ids are unlinked");
}

#[test]
fn insert_cases_carries_step_attachments() {
    let ops = parse_ops_full(&serde_json::json!([{
        "op": "insert_cases",
        "cases": [{
            "title": "New",
            "steps": [{ "action": "Open", "expected": "x", "attachments": [{ "path": "C:/shots/a.png" }] }],
            "remove_attachments": ["g9"],
        }],
    }]))
    .unwrap();
    let (ops, ignored) = ops;
    assert!(ignored.iter().all(|i| !i.contains("attachments")), "{ignored:?}");
    let (out, _) = apply(vec![case("Old", vec![step("a")])], &ops);
    let new = out.iter().find(|c| c.title == "New").unwrap();
    assert_eq!(new.steps[0].attachments[0].name, "a.png");
    assert_eq!(new.removed_attachments, vec!["g9".to_string()]);
}

#[test]
fn attach_file_requires_a_where_filter() {
    let err = parse_ops(&serde_json::json!([{ "op": "attach_file", "path": "C:/a.png", "step": 1 }])).unwrap_err();
    assert!(err.contains("where"), "{err}");
    let err = parse_ops(&serde_json::json!([{ "op": "attach_file", "path": "C:/a.png", "step": 1, "where": { "title_contains": " " } }])).unwrap_err();
    assert!(err.contains("where"), "{err}");
    assert!(parse_ops(&serde_json::json!([{ "op": "attach_file", "path": "C:/a.png", "step": 1, "where": { "at_index": 0 } }])).is_ok());
}
