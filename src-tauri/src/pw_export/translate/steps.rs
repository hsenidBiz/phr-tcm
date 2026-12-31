//! The same Playwright as [`super::raw_spec`], one step at a time, for a
//! reader who writes the test themselves. It never refuses a case: an action
//! Playwright cannot express is written in words, and a comment stands where
//! it was.

use super::*;
use std::collections::BTreeSet;

/// One script step as Playwright.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepCode {
    pub step: i32,
    pub cleanup: bool,
    /// The step's lines in the raw spec, unindented. They use `cur`, the page
    /// the step works on (`page` until a tab is switched). A typed value is
    /// written as the script holds it.
    pub code: String,
    /// What is not in `code`, in words: entry N belongs where the code says
    /// `// Not in code (N): see below`. A database query keeps its own lines.
    pub not_in_code: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepsCode {
    /// The case's steps, then its clean-up.
    pub steps: Vec<StepCode>,
    /// The declarations and functions the steps use, empty when none.
    pub helpers: String,
}

/// Each step's code. The sign-in and the walk to the area before step 1 are
/// not part of any step, and `fixme` is not read.
pub fn step_codes(input: &RawSpecInput) -> StepsCode {
    let script = input.script;
    let steps: Vec<&crate::autorun::StepScript> = script.in_run_order().collect();
    let words_for = in_words(input, &steps);
    let left_out: Vec<Vec<bool>> = words_for.iter().map(|s| s.iter().map(Option::is_some).collect()).collect();

    let mut written = Vec::new();
    for (step, out) in steps.iter().zip(&left_out) {
        for (a, _) in step.actions.iter().zip(out).filter(|(_, out)| !**out) {
            walk(a, &mut written);
        }
    }
    // A `return_to_area` plays the recipe's `after_sign_in` again, inside its step.
    let mut used = Vec::new();
    if written.iter().any(|a| matches!(a, Action::ReturnToArea { .. })) {
        input.after_sign_in.iter().for_each(|s| walk(&recipe_action(s), &mut used));
    }
    used.extend(written);

    let mut em = Em::new(input);
    em.preamble(&used);
    let helpers = unindented(&std::mem::take(&mut em.out));
    // The raw spec's walk to the area before step 1 takes the first block name.
    em.blocks = 1;

    let tabs = used.iter().any(opens_tabs);
    let unchecked = crate::autorun::unchecked::expectations(script);
    let notes = crate::autorun::unchecked::labelled_notes(script);
    let mut prev_mark = None;
    let mut out = Vec::new();
    for ((step, left), why) in steps.iter().zip(&left_out).zip(&words_for) {
        let n = step.step_number;
        if step.cleanup {
            if let Some(note) = notes.iter().find(|x| x.kind == crate::autorun::unchecked::NoteKind::CleanUp) {
                em.line(4, &one_line(&crate::autorun::unchecked::note_comment(note)));
            }
            prev_mark = None;
        } else {
            em.step_notes(n, 4, &unchecked, &notes);
        }
        if tabs {
            em.step_mark(n, 4, &mut prev_mark);
        }
        // Every action left in was written once already by `not_in_code`, so
        // this cannot fail; were it to, the step keeps what was written.
        let _ = em.block(n.to_string(), &step.actions, left, 4);
        out.push(StepCode {
            step: n,
            cleanup: step.cleanup,
            code: unindented(&std::mem::take(&mut em.out)),
            not_in_code: step
                .actions
                .iter()
                .zip(why)
                .filter_map(|(a, why)| why.as_ref().map(|missing| words::sentence(input, a, missing.as_deref())))
                .collect(),
        });
    }
    StepsCode { steps: out, helpers }
}

/// For each step's actions, `not_in_code`'s answer.
fn in_words(input: &RawSpecInput, steps: &[&crate::autorun::StepScript]) -> Vec<Vec<Option<Option<String>>>> {
    // In run order: what a step may use depends on what was written before it.
    let mut declared = Declared::default();
    steps.iter().map(|s| s.actions.iter().map(|a| not_in_code(input, &mut declared, a)).collect()).collect()
}

/// How many checks `step_codes` writes in words instead of code.
pub fn checks_not_in_code(input: &RawSpecInput) -> usize {
    let steps: Vec<&crate::autorun::StepScript> = input.script.in_run_order().collect();
    let words = in_words(input, &steps);
    let actions = steps.iter().zip(&words).flat_map(|(s, w)| s.actions.iter().zip(w));
    actions
        .filter(|(a, why)| {
            let mut held = Vec::new();
            walk(a, &mut held);
            why.is_some() && held.iter().any(|a| a.is_check())
        })
        .count()
}

/// Is `a` written in words: a database check, which no spec can ask, an
/// action the emitter refuses (tried on an emitter of its own), or one that
/// uses a tab or a noted value no written code declares. A guard or a loop
/// goes whole when anything it holds does. `None` is written as code, and
/// then adds what it declares to `declared`; `Some` carries what is missing,
/// when that is the reason.
fn not_in_code(input: &RawSpecInput, declared: &mut Declared, a: &Action) -> Option<Option<String>> {
    let mut held = Vec::new();
    walk(a, &mut held);
    if held.iter().any(|a| matches!(a, Action::ExpectDatabase { .. })) || Em::new(input).action(a, 4).is_err() {
        return Some(None);
    }
    let mut after = declared.clone();
    match after.play(input, a) {
        Ok(()) => {
            *declared = after;
            None
        }
        Err(missing) => Some(Some(missing)),
    }
}

/// What the code written so far declares: the tabs it opens (by their
/// variable's name) and the addresses and texts it notes.
#[derive(Default, Clone)]
struct Declared {
    tabs: BTreeSet<String>,
    urls: BTreeSet<String>,
    texts: BTreeSet<String>,
}

impl Declared {
    /// Takes in what `a` declares. `Err` says what it uses and nothing declared.
    fn play(&mut self, input: &RawSpecInput, a: &Action) -> Result<(), String> {
        let noted = |set: &BTreeSet<String>, name: &str| {
            set.contains(name).then_some(()).ok_or_else(|| format!("the code never notes \"{name}\""))
        };
        match a {
            Action::OpenTab { name, .. } | Action::ExpectTab { name, .. } => {
                self.tabs.insert(sanitize(name));
            }
            Action::SwitchTab { name } | Action::CloseTab { name } | Action::ExpectTabClosed { name, .. } => {
                if name != "main" && !self.tabs.contains(&sanitize(name)) {
                    return Err(format!("the code never opens the \"{name}\" tab"));
                }
            }
            Action::RememberUrl { name } => {
                self.urls.insert(name.clone());
            }
            Action::RememberText { name, .. } => {
                self.texts.insert(name.clone());
            }
            Action::CheckUrl { equals: None, same_as: Some(name), .. } => noted(&self.urls, name)?,
            Action::ExpectText { same_as: Some(name), .. } | Action::ExpectTextMoved { same_as: name, .. } => {
                noted(&self.texts, name)?
            }
            Action::WhenVisible { then, .. }
            | Action::WhenHidden { then, .. }
            | Action::RepeatWhileVisible { then, .. } => then.iter().try_for_each(|a| self.play(input, a))?,
            Action::ReturnToArea { .. } => {
                input.after_sign_in.iter().try_for_each(|s| self.play(input, &recipe_action(s)))?
            }
            _ => {}
        }
        Ok(())
    }
}

/// Lines written at the body's indent of 4, without it.
fn unindented(text: &str) -> String {
    text.lines().map(|l| l.strip_prefix("    ").unwrap_or(l)).collect::<Vec<_>>().join("\n")
}
