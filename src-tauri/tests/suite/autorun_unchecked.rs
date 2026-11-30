//! What a step leaves unchecked: the sentence still loads and keeps its
//! signature, a list of entries round-trips, any other shape is refused
//! saying the shape, and the expectations are counted as the shared
//! fixture (which the card's TypeScript mirror reads too) says.

use v2_lib::autorun::unchecked::{count_words, expectations, line};
use v2_lib::autorun::{edits, CaseScript, StepScript, Unchecked, UNCHECKED_SHAPE};

#[test]
fn a_sentence_unchecked_still_loads_and_keeps_its_signature() {
    let json = serde_json::json!({
        "step_number": 1,
        "actions": [{ "kind": "click", "selector": "#a" }],
        "unchecked": "the toast vanishes"
    });
    let step: StepScript = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(step.unchecked, Some(Unchecked::Step("the toast vanishes".to_string())));
    assert_eq!(serde_json::to_value(&step).unwrap(), json);
    // The signature built the old way: the actions' JSON, "|", the sentence.
    let by_hand = format!("{}|the toast vanishes", serde_json::to_string(&step.actions).unwrap());
    assert_eq!(edits::step_signature(&step), by_hand);
}

#[test]
fn a_list_of_entries_loads_and_round_trips() {
    let json = serde_json::json!({
        "step_number": 2,
        "actions": [{ "kind": "expect_hidden", "selector": "#denied" }],
        "unchecked": [
            { "item": "no lock icon", "why": "no check reads an icon" },
            { "item": "no denied message", "why": "no check reads words", "stand_in": "expect_hidden" }
        ]
    });
    let step: StepScript = serde_json::from_value(json.clone()).unwrap();
    let u = step.unchecked.as_ref().unwrap();
    assert_eq!(u.items().len(), 2);
    assert_eq!(u.items()[1].stand_in.as_deref(), Some("expect_hidden"));
    assert_eq!(u.reason(), None);
    assert_eq!(serde_json::to_value(&step).unwrap(), json);
    // An empty list loads as an empty list (the save refuses it).
    let empty: Unchecked = serde_json::from_value(serde_json::json!([])).unwrap();
    assert_eq!(empty, Unchecked::Items(vec![]));
    // A sentence has no entries.
    assert!(Unchecked::from("why").items().is_empty());
}

#[test]
fn an_unchecked_of_another_shape_is_refused_saying_the_shape() {
    for bad in [
        serde_json::json!(5),
        serde_json::json!(["a"]),
        serde_json::json!([{ "item": "x" }]),
        serde_json::json!([{ "item": "x", "why": "y", "reason": "z" }]),
    ] {
        let err = serde_json::from_value::<Unchecked>(bad.clone()).unwrap_err().to_string();
        assert!(err.contains(UNCHECKED_SHAPE), "{bad}: {err}");
    }
}

#[derive(serde::Deserialize)]
struct Entry {
    name: String,
    script: CaseScript,
    lines: Vec<String>,
    words: String,
}

#[test]
fn expectations_follow_the_shared_fixture() {
    let entries: Vec<Entry> = serde_json::from_str(include_str!("../fixtures/unchecked_expectations.json")).unwrap();
    assert!(entries.len() >= 5);
    for e in entries {
        let found = expectations(&e.script);
        let lines: Vec<String> = found.iter().map(line).collect();
        assert_eq!(lines, e.lines, "{}", e.name);
        if !found.is_empty() {
            assert_eq!(count_words(found.len()), e.words, "{}", e.name);
        }
    }
    assert_eq!(count_words(1), "1 expectation unchecked");
    assert_eq!(count_words(3), "3 expectations unchecked");
}

// ---- Area walk and clean-up labels --------------------------------------

use v2_lib::autorun::unchecked::{is_area_walk_sentence, labelled_notes, note_comment, note_kind, NoteKind};

fn script_of(steps: serde_json::Value) -> CaseScript {
    serde_json::from_value(serde_json::json!({ "case_id": 1, "title": "t", "steps": steps })).unwrap()
}

fn kinds(script: &CaseScript) -> Vec<NoteKind> {
    script.in_run_order().enumerate().map(|(i, s)| note_kind(s, i, script)).collect()
}

#[test]
fn cleanup_step_is_cleanup() {
    let s = script_of(serde_json::json!([
        { "step_number": 1, "actions": [{ "kind": "click", "selector": "#a" }] },
        { "step_number": 2, "actions": [{ "kind": "click", "selector": "#d" }], "cleanup": true, "unchecked": "removes what step 1 made" }
    ]));
    assert_eq!(kinds(&s), vec![NoteKind::Unchecked, NoteKind::CleanUp]);
    assert!(expectations(&s).is_empty());
}

#[test]
fn cleanup_items_list_under_cleanup() {
    let s = script_of(serde_json::json!([
        { "step_number": 1, "actions": [{ "kind": "click", "selector": "#a" }] },
        { "step_number": 2, "actions": [{ "kind": "click", "selector": "#d" }], "cleanup": true,
          "unchecked": [{ "item": "the row is gone", "why": "no check reads the grid" }] }
    ]));
    let notes = labelled_notes(&s);
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].kind, NoteKind::CleanUp);
    assert_eq!(notes[0].text, "the row is gone - no check reads the grid");
    assert_eq!(note_comment(&notes[0]), "// Clean-up: the row is gone - no check reads the grid");
}

#[test]
fn by_auto_run_is_area_walk() {
    // The marked shape, and the legacy shape (no step sets the mark).
    let marked = script_of(serde_json::json!([
        { "step_number": 1, "actions": [], "by_auto_run": true },
        { "step_number": 2, "actions": [{ "kind": "click", "selector": "#a" }], "unchecked": "a person checks the colour" }
    ]));
    assert_eq!(kinds(&marked), vec![NoteKind::AreaWalk, NoteKind::Unchecked]);
    let legacy = script_of(serde_json::json!([
        { "step_number": 1, "actions": [], "unchecked": "Auto Test reaches the page" },
        { "step_number": 2, "actions": [{ "kind": "click", "selector": "#a" }], "unchecked": "a person checks the colour" }
    ]));
    assert_eq!(kinds(&legacy), vec![NoteKind::AreaWalk, NoteKind::Unchecked]);
}

/// The phrasings real scripts use for "the run's area does this before step 1".
const AREA_PHRASES: &[&str] = &[
    "The run's recorded Definition Wizard area does this navigation before step 1, so the script starts past it.",
    "The run\u{2019}s recorded Definition Wizard area opens Performance Management > Setup & Configuration and the menu item before step 1, so the script starts past it.",
    "The recorded Common Configurator area performs this navigation before step 1, so there is nothing further to do or assert here.",
    "The menu panel belongs to the host shell, whose markup is not driven by a script; the run's recorded Definition Wizard area opens it before step 1 and a run that cannot find it is stopped there.",
    "Opening Performance Management System in the host-shell menu is done by the run's recorded area, not by the script.",
    "Finding the Definition Wizard menu item is done by the run's recorded area, not by the script; the script checks the page that menu item opens in step 4.",
];

/// Sentences from the same scripts that are real unchecked expectations.
const NOT_AREA_PHRASES: &[&str] = &[
    // Admits something is not checked: stays unchecked.
    "The run's area does this navigation before step 1; the setup resumes on Rating Methods, so the Welcome page cannot be asserted.",
    "The area opens the module before step 1, but the banner is not asserted.",
    "The area does this before step 1; the heading cannot be checked.",
    "The area does this before step 1; the heading is not checked.",
    "The area does this before step 1; the heading cannot be verified.",
    "The area does this before step 1, but the banner is not verified.",
    "The area does this before step 1, leaving the chart unasserted.",
    "The area does this navigation before step 10, so the script starts past it.",
    "Not walked: the shared draft is opened directly on step 3 (see step 3).",
    "No recorded area reaches another Performance Management page (only Definition Wizard and Manage Cycle exist, and a script can only return to its own area), so leaving the wizard cannot be asserted.",
    "The landing page shows only until the shared setup's landing is completed, so the card clicks are guarded.",
    "A person checks the colour before step 1 of the next case.",
];

#[test]
fn phrase_note_on_step_one_is_area_walk() {
    for p in AREA_PHRASES {
        assert!(is_area_walk_sentence(p), "{p}");
        let s = script_of(serde_json::json!([
            { "step_number": 1, "actions": [], "unchecked": p },
            { "step_number": 2, "actions": [{ "kind": "click", "selector": "#a" }] }
        ]));
        assert_eq!(kinds(&s)[0], NoteKind::AreaWalk, "{p}");
        assert!(expectations(&s).is_empty(), "{p}");
        assert_eq!(labelled_notes(&s).len(), 1, "{p}");
    }
    for p in NOT_AREA_PHRASES {
        assert!(!is_area_walk_sentence(p), "{p}");
    }
    // A later step with actions before it is never the area walk, whatever it says.
    let s = script_of(serde_json::json!([
        { "step_number": 1, "actions": [{ "kind": "click", "selector": "#a" }] },
        { "step_number": 2, "actions": [], "unchecked": AREA_PHRASES[0] }
    ]));
    assert_eq!(kinds(&s)[1], NoteKind::Unchecked);
    // An opening step with actions is not either.
    let s = script_of(serde_json::json!([
        { "step_number": 1, "actions": [{ "kind": "click", "selector": "#a" }], "unchecked": AREA_PHRASES[0] }
    ]));
    assert_eq!(kinds(&s)[0], NoteKind::Unchecked);
    // Two opening no-action steps are both the area walk.
    let s = script_of(serde_json::json!([
        { "step_number": 1, "actions": [], "unchecked": AREA_PHRASES[4] },
        { "step_number": 2, "actions": [], "unchecked": AREA_PHRASES[5] },
        { "step_number": 3, "actions": [{ "kind": "click", "selector": "#a" }] }
    ]));
    assert_eq!(kinds(&s)[..2], [NoteKind::AreaWalk, NoteKind::AreaWalk]);
}

#[test]
fn a_sentence_that_admits_something_unchecked_stays_unchecked() {
    let s = script_of(serde_json::json!([
        { "step_number": 1, "actions": [], "unchecked": NOT_AREA_PHRASES[0] },
        { "step_number": 2, "actions": [{ "kind": "click", "selector": "#a" }] }
    ]));
    assert_eq!(kinds(&s)[0], NoteKind::Unchecked);
    assert_eq!(expectations(&s).len(), 1);
    // "or assert here" is no admission.
    assert!(is_area_walk_sentence(AREA_PHRASES[2]));
}

#[test]
fn a_list_note_is_worded_alike_by_every_reader() {
    let s = script_of(serde_json::json!([
        { "step_number": 1, "actions": [{ "kind": "click", "selector": "#a" }] },
        { "step_number": 2, "actions": [], "cleanup": true,
          "unchecked": [{ "item": "  ", "why": "dropped" }, { "item": "the row", "why": "" }, { "item": "a   b", "why": "c" }] }
    ]));
    assert_eq!(labelled_notes(&s)[0].text, "the row -; a b - c");
}

#[test]
fn ordinary_note_stays_unchecked() {
    let s = script_of(serde_json::json!([
        { "step_number": 1, "actions": [{ "kind": "click", "selector": "#a" }], "unchecked": "a person checks the colour" }
    ]));
    assert_eq!(kinds(&s), vec![NoteKind::Unchecked]);
    assert_eq!(expectations(&s).len(), 1);
    assert!(labelled_notes(&s).is_empty());
}
