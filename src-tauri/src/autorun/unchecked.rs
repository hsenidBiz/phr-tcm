//! What a script leaves unchecked, counted: every expectation a step's
//! `unchecked` names, in the order the case runs. Pure - the card, the run
//! report and the Playwright export all read this one list.

use super::by_auto_run::done_by_auto_run;
use super::{CaseScript, StepScript, Unchecked};

/// One expectation the script leaves unchecked.
#[derive(Debug, Clone, PartialEq)]
pub struct UncheckedExpectation {
    pub step: i32,
    pub item: String,
    pub why: String,
    pub stand_in: Option<String>,
}

/// The item of a step whose `unchecked` is one sentence: the step checks
/// nothing, so its whole expected result is the one expectation.
pub const WHOLE_STEP_ITEM: &str = "the step's expected result";

/// The most entries one step's `unchecked` list may hold.
pub const MAX_ITEMS: usize = 20;

fn collapsed(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What a step's note is about: an expectation its checks leave out
/// (`Unchecked`), the navigation the run's area does before step 1
/// (`AreaWalk`), or the script's clean-up (`CleanUp`). Only the first is
/// "not checked"; the other two are labelled for what they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteKind {
    Unchecked,
    AreaWalk,
    CleanUp,
}

/// The word a script's own sentence uses for the run's area.
pub const AREA_WORD: &str = "area";

/// Phrases, in lower case with straight quotes, by which a script's own
/// words say a step's expected result is what the run's area does before
/// step 1; found in real scripts. A sentence is an area-walk note when it
/// has `AREA_WORD` and every phrase of one entry. The TypeScript mirror is
/// `src/screens/AutoRun/unchecked.ts` (same list, same cases in both suites).
pub const AREA_WALK_PHRASES: &[&[&str]] = &[
    // "The run's recorded Definition Wizard area does this navigation before step 1, ..."
    // "The run's area does this navigation before step 1; ..."
    // "The recorded Common Configurator area performs this navigation before step 1, ..."
    &["before step 1"],
    // "Opening ... in the host-shell menu is done by the run's recorded area, not by the script."
    &["done by the run's", "not by the script"],
];

/// Words by which a sentence admits something is not checked. Such a
/// sentence stays an unchecked expectation: the area walk covers the
/// navigation, not what the sentence concedes. The bare word "assert" does
/// not count ("nothing further to do or assert here").
pub const CONCESSIONS: &[&str] = &["cannot be asserted", "not asserted", "cannot be checked", "not checked", "unasserted", "cannot be verified", "not verified"];

/// Whether `t` holds `phrase` as whole words (not "before step 10" for "before step 1").
fn has_phrase(t: &str, phrase: &str) -> bool {
    t.match_indices(phrase).any(|(i, _)| !t[i + phrase.len()..].chars().next().is_some_and(char::is_alphanumeric))
}

/// Whether a sentence admits something is not checked (`CONCESSIONS`).
pub fn concedes(sentence: &str) -> bool {
    let t = collapsed(&sentence.to_lowercase().replace('\u{2019}', "'"));
    CONCESSIONS.iter().any(|c| t.contains(c))
}

/// Whether a whole-step sentence says the run's area does what the step
/// expects, and admits nothing else is left unchecked.
pub fn is_area_walk_sentence(sentence: &str) -> bool {
    let t = collapsed(&sentence.to_lowercase().replace('\u{2019}', "'"));
    t.split(|c: char| !c.is_alphanumeric()).any(|w| w == AREA_WORD)
        && !CONCESSIONS.iter().any(|c| t.contains(c))
        && AREA_WALK_PHRASES.iter().any(|all| all.iter().all(|p| has_phrase(&t, p)))
}

/// What the step at `index_in_case` (its place among `script.case_steps()`;
/// any index for the clean-up) is about: the clean-up, a step Auto Test
/// performs itself (`done_by_auto_run`), an opening step with no actions
/// whose one sentence says the area does its navigation, or an unchecked
/// expectation.
pub fn note_kind(step: &StepScript, index_in_case: usize, script: &CaseScript) -> NoteKind {
    if step.cleanup {
        return NoteKind::CleanUp;
    }
    // A step only inferred to be Auto Test's own (no mark) whose sentence
    // admits something is not checked keeps that as an unchecked expectation.
    let admits = !step.by_auto_run && matches!(&step.unchecked, Some(Unchecked::Step(s)) if concedes(s));
    if done_by_auto_run(script).contains(&step.step_number) && !admits {
        return NoteKind::AreaWalk;
    }
    let opening = step.actions.is_empty() && script.case_steps().take(index_in_case).all(|s| s.actions.is_empty());
    match &step.unchecked {
        Some(Unchecked::Step(s)) if opening && is_area_walk_sentence(s) => NoteKind::AreaWalk,
        _ => NoteKind::Unchecked,
    }
}

impl NoteKind {
    /// The tag a note of this kind carries (`Unchecked` has none of its own).
    pub fn label(self) -> &'static str {
        match self {
            NoteKind::CleanUp => "Clean-up",
            NoteKind::AreaWalk => "Covered by the area walk",
            NoteKind::Unchecked => "Not checked",
        }
    }
}

/// A labelled note: the step, what it is, and the script's words.
#[derive(Debug, Clone, PartialEq)]
pub struct LabelledNote {
    pub step: i32,
    pub kind: NoteKind,
    pub text: String,
}

/// The notes of the steps that are not "unchecked": the area walk's and the
/// clean-up's, in run order (case steps, then the clean-up), only those
/// with words. A sentence as it stands; a list as "item - why; item - why".
pub fn labelled_notes(script: &CaseScript) -> Vec<LabelledNote> {
    let mut out = Vec::new();
    for (i, step) in script.in_run_order().enumerate() {
        let kind = note_kind(step, i, script);
        if kind == NoteKind::Unchecked {
            continue;
        }
        // What Auto Test does before step 1 needs no line of its own ("Auto
        // Test opens the app"); only a note that says the area walk does it.
        let says_area = matches!(&step.unchecked, Some(Unchecked::Step(s)) if is_area_walk_sentence(s));
        if kind == NoteKind::AreaWalk && !says_area {
            continue;
        }
        let text = match &step.unchecked {
            Some(Unchecked::Step(s)) => collapsed(s),
            Some(Unchecked::Items(items)) => items
                .iter()
                .filter(|e| !collapsed(&e.item).is_empty())
                .map(|e| format!("{} - {}", collapsed(&e.item), collapsed(&e.why)).trim().to_string())
                .collect::<Vec<_>>()
                .join("; "),
            None => String::new(),
        };
        if !text.is_empty() {
            out.push(LabelledNote { step: step.step_number, kind, text });
        }
    }
    out
}

/// "step 1: why": a labelled note as the report words it.
pub fn note_line(n: &LabelledNote) -> String {
    format!("step {}: {}", n.step, n.text)
}

/// "// Covered by the area walk: why" / "// Clean-up: why": the line Export
/// to Playwright writes in place of "// TODO unchecked:".
pub fn note_comment(n: &LabelledNote) -> String {
    format!("// {}: {}", n.kind.label(), n.text)
}

/// Every expectation the script leaves unchecked, case steps in run order,
/// never the clean-up: a sentence is one (item `WHOLE_STEP_ITEM`), a list is
/// one per entry. Item and why with their whitespace collapsed; a blank
/// sentence or entry is left out. A step Auto Test performs itself
/// (`done_by_auto_run`) or whose note says the area walk covers it
/// (`note_kind`) has none: every reader of this list agrees.
pub fn expectations(script: &CaseScript) -> Vec<UncheckedExpectation> {
    let mut out = Vec::new();
    for (i, step) in script.case_steps().enumerate() {
        let step_number = step.step_number;
        if note_kind(step, i, script) != NoteKind::Unchecked {
            continue;
        }
        match &step.unchecked {
            None => {}
            Some(Unchecked::Step(sentence)) => {
                let why = collapsed(sentence);
                if !why.is_empty() {
                    out.push(UncheckedExpectation { step: step_number, item: WHOLE_STEP_ITEM.to_string(), why, stand_in: None });
                }
            }
            Some(Unchecked::Items(items)) => {
                for entry in items {
                    let item = collapsed(&entry.item);
                    if item.is_empty() {
                        continue;
                    }
                    let stand_in = entry.stand_in.as_deref().map(collapsed).filter(|s| !s.is_empty());
                    out.push(UncheckedExpectation { step: step_number, item, why: collapsed(&entry.why), stand_in });
                }
            }
        }
    }
    out
}

/// "1 expectation unchecked" / "N expectations unchecked".
pub fn count_words(n: usize) -> String {
    if n == 1 {
        "1 expectation unchecked".to_string()
    } else {
        format!("{n} expectations unchecked")
    }
}

/// "// TODO unchecked: no lock icon - why", plus " (stand-in: expect_hidden)"
/// when it has one: the line Export to Playwright writes under the step.
pub fn todo_line(e: &UncheckedExpectation) -> String {
    let mut s = format!("// TODO unchecked: {} - {}", e.item, e.why);
    if let Some(kind) = &e.stand_in {
        s.push_str(&format!(" (stand-in: {kind})"));
    }
    s
}

/// "step 3: no lock icon - why", plus " (stand-in: expect_hidden)" when it has one.
pub fn line(e: &UncheckedExpectation) -> String {
    let mut s = format!("step {}: {} - {}", e.step, e.item, e.why);
    if let Some(kind) = &e.stand_in {
        s.push_str(&format!(" (stand-in: {kind})"));
    }
    s
}
