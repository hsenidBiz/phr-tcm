//! Test cases out to a JSON file and back, on generated cases: every field
//! returns as it left, and an id updates exactly the work item it names. The
//! examples are in `import_parser` and `draft_merge`.

use crate::property::{config, damaged};
use proptest::option;
use proptest::prelude::*;
use proptest::sample::select;
use serde_json::{json, Value};
use v2_lib::import_parser::{merge_cases_into_draft, parse_json_text, queue_to_json_string};
use v2_lib::model::{CaseFinding, SourceIndex, TestCase};
use v2_lib::steps_xml::Step;

/// Any text the app can hold, trimmed as the importer trims it.
fn text() -> impl Strategy<Value = String> {
    prop_oneof![
        3 => "[ -~]{0,20}",
        1 => "\\PC{0,12}",
        1 => "[a-z]{1,5}\n[a-z\t\"\\\\]{0,5}",
    ]
    .prop_map(|s: String| s.trim().to_string())
}

fn some_text() -> impl Strategy<Value = String> {
    ("[A-Za-z]", text()).prop_map(|(a, b)| a + &b)
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        4 => (some_text(), text()).prop_map(|(action, expected)| Step { action, expected, ..Default::default() }),
        1 => (1..=i32::MAX).prop_map(|id| Step { shared: Some(id), ..Default::default() }),
    ]
}

fn finding() -> impl Strategy<Value = CaseFinding> {
    (select(&["test_case", "spec", "code"][..]), text(), some_text(), text())
        .prop_map(|(kind, subject, title, detail)| CaseFinding { kind: kind.into(), subject, title, detail })
}

fn case() -> impl Strategy<Value = TestCase> {
    let words = (some_text(), "[a-z]{0,5}(; [a-z]{1,5}){0,2}", text(), text(), text(), text(), text());
    let numbers = (option::of(1..=i32::MAX), option::of(1..=4i32), option::of(1..=u32::MAX), option::of(1..=u32::MAX));
    let lists = (
        proptest::collection::vec(step(), 1..5),
        proptest::collection::vec(finding(), 0..3),
        proptest::collection::btree_set("[a-f0-9]{8}", 0..3),
    );
    (words, numbers, lists, any::<bool>()).prop_map(
        |(
            (title, tags, module_value, preconditions, comment, reviewer_notes, area),
            (update_id, priority, spec_order, tester_order),
            (steps, findings, removed),
            planned,
        )| TestCase {
            title,
            steps,
            tags: tags.trim_start_matches("; ").to_string(),
            automation_status: if planned { "Planned" } else { "Not Automated" }.into(),
            module_value,
            preconditions,
            update_id,
            priority,
            comment,
            reviewer_notes,
            area,
            spec_order,
            tester_order,
            findings,
            removed_attachments: removed.into_iter().collect(),
            ..Default::default()
        },
    )
}

/// The cases as the importer would number them.
fn numbered(cases: &[TestCase]) -> Vec<TestCase> {
    cases.iter().enumerate().map(|(i, c)| TestCase { source: SourceIndex(Some(i)), ..c.clone() }).collect()
}

/// An id as a file may hold it, and the work item it plainly names, if any.
fn raw_id() -> impl Strategy<Value = (Value, Option<i32>)> {
    let named = |n: i64| i32::try_from(n).ok().filter(|n| *n > 0);
    prop_oneof![
        any::<i32>().prop_map(move |n| (json!(n), named(n.into()))),
        any::<i64>().prop_map(move |n| (json!(n), named(n))),
        (1..=i32::MAX).prop_map(|n| (json!(n.to_string()), Some(n))),
        (1..=i32::MAX).prop_map(|n| (json!(f64::from(n)), Some(n))),
        (1..=i32::MAX, "0{1,3}").prop_map(|(n, z)| (json!(format!("{n}.{z}")), Some(n))),
        (1..100_000i32, 1..10u8).prop_map(|(n, d)| (json!(format!("{n}.{d}")), None)),
        (1..=i32::MAX, 17..25usize).prop_map(|(n, z)| (json!(format!("{n}.{}1", "0".repeat(z))), None)),
        (1..10i32, 1..9u8).prop_map(|(n, e)| (json!(format!("{n}e{e}")), None)),
        "[0-9]{11,20}".prop_map(|s| (json!(format!("9{s}")), None)),
        "[A-Za-z#-][A-Za-z0-9 ]{0,6}".prop_map(|s| (json!(s), None)),
        any::<bool>().prop_map(|b| (json!(b), None)),
    ]
}

proptest! {
    #![proptest_config(config(600))]

    #[test]
    fn a_file_reads_back_as_the_cases_that_were_written(cases in proptest::collection::vec(case(), 0..5)) {
        let read = parse_json_text(&queue_to_json_string(&cases).unwrap()).unwrap();
        prop_assert_eq!(read.warnings, Vec::<String>::new());
        prop_assert_eq!(read.cases, numbered(&cases));
    }

    #[test]
    fn writing_unchanged_cases_back_leaves_the_file_alone(cases in proptest::collection::vec(case(), 1..5)) {
        let file = queue_to_json_string(&cases).unwrap();
        let read = parse_json_text(&file).unwrap().cases;
        prop_assert_eq!(merge_cases_into_draft(&file, &read).unwrap(), file);
    }

    /// An id is an update of that one work item or it is a new case, never a
    /// near miss: a wrong one would overwrite somebody else's work item.
    #[test]
    fn an_id_updates_the_work_item_it_names_or_none((id, named) in raw_id()) {
        let file = json!([{ "id": id, "title": "T", "steps": [{ "action": "Go" }] }]).to_string();
        let read = parse_json_text(&file).unwrap();
        prop_assert_eq!(read.cases[0].update_id, named);
        prop_assert_eq!(read.warnings.is_empty(), named.is_some(), "{:?}", read.warnings);
    }

    #[test]
    fn no_damaged_file_breaks_the_reader(
        cases in proptest::collection::vec(case(), 1..3), at: prop::sample::Index, take in 0..12usize,
        put in "[{}\\[\\],:\"0a]{0,3}",
    ) {
        let _ = parse_json_text(&damaged(&queue_to_json_string(&cases).unwrap(), at, take, &put));
    }

    /// Whole JSON of the wrong shape: every field holding any kind of value.
    #[test]
    fn no_field_of_the_wrong_kind_breaks_the_reader(
        kinds in proptest::collection::vec(0..8usize, 8), step_kinds in proptest::collection::vec(0..8usize, 4),
    ) {
        let any = [json!(null), json!(true), json!(-1), json!(1.5), json!("x"), json!([]), json!([1, "x", null, {}]), json!({ "a": 1 })];
        let of = |k: &[usize], i: usize| any[k[i]].clone();
        let step = json!({ "action": of(&step_kinds, 0), "expected": of(&step_kinds, 1), "shared": of(&step_kinds, 2), "attachments": of(&step_kinds, 3) });
        let file = json!({ "specs": of(&kinds, 0), "test_cases": [
            { "title": of(&kinds, 1), "id": of(&kinds, 2), "tags": of(&kinds, 3), "priority": of(&kinds, 4), "findings": of(&kinds, 5), "steps": of(&kinds, 6), "area": of(&kinds, 7) },
            { "title": "T", "remove_attachments": of(&kinds, 0), "steps": [step, { "action": "Go" }] },
        ] });
        let read = parse_json_text(&file.to_string()).unwrap();
        prop_assert_eq!(&read.cases.last().unwrap().title, "T");
    }
}
