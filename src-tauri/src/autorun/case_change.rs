//! Whether a test case still reads as it did when its Auto Test script was
//! written. A script keeps a hash of each step and of the prerequisites,
//! never the words; this compares them with the case as it reads now, so the
//! screen, the run and the assistant always agree.
//!
//! Pure: nothing here reads a file, a page or Azure DevOps, and nothing here
//! is logged.

use serde::{Deserialize, Serialize};

use crate::case_markdown::{self, Field};
use crate::steps_xml::{self, collapse_ws};

/// The version of the rules that turn a case into hashes. Hashes made under
/// another version are treated as not known and made again, so a later change
/// to the rules never flags every script.
pub const HASH_VERSION: u32 = 1;

/// One step's words as compared: plain text with whitespace collapsed. Never
/// stored.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct WrittenStep {
    pub action: String,
    pub expected: String,
    pub shared: Option<i32>,
}

/// What a script keeps of the case it was written for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct WrittenFor {
    /// When the script was written (iso_stamp form): what an older script's
    /// hashes, and the old wording of a change, are read as of.
    pub as_of: String,
    /// The [`HASH_VERSION`] the hashes were made with.
    pub version: u32,
    /// One hash per step. None: not read yet.
    pub steps: Option<Vec<String>>,
    /// None: the project has no field set, or it is not known, so it is
    /// never compared.
    pub preconditions: Option<String>,
}

/// A case as the caller just read it. preconditions None: the project has no
/// field set.
#[derive(Debug, Clone, PartialEq, Deserialize, specta::Type)]
pub struct CaseNow {
    pub id: i32,
    pub steps: Vec<steps_xml::Step>,
    pub preconditions: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
pub enum StepChangeKind {
    Changed,
    Added,
    Removed,
    Moved,
}

/// `step`: the number now, or the old number for Removed. `was_step`: the old
/// number, for Moved and Changed. `was` is filled only by [`with_old_words`].
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct StepChange {
    pub kind: StepChangeKind,
    pub step: i32,
    pub was_step: Option<i32>,
    pub was: Option<WrittenStep>,
    pub now: Option<WrittenStep>,
}

/// `was` is filled only by [`with_old_words`].
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct TextChange {
    pub was: Option<String>,
    pub now: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct CaseChange {
    pub case_id: i32,
    pub steps: Vec<StepChange>,
    pub preconditions: Option<TextChange>,
}

/// What comparing a list of cases with their scripts found.
#[derive(Debug, Clone, Default, PartialEq, Serialize, specta::Type)]
pub struct CaseChanges {
    pub changes: Vec<CaseChange>,
    /// Cases with a script here that could not be compared: nothing is known
    /// of them, changed or not.
    pub unread: Vec<i32>,
    /// Older scripts are still to be read and reading them is getting
    /// somewhere: ask again.
    pub more: bool,
}

/// A step's words through `steps_xml::plain_texts`' route. Bold, italic and
/// underline are taken out first: that route turns every tag into a space,
/// which would make bolding the word before a full stop look like an edit.
/// Typed text is escaped by then, so only real formatting is removed.
fn plain_step_text(markdown: &str) -> String {
    let mut html = case_markdown::step_md_to_html(markdown);
    for tag in ["<B>", "</B>", "<I>", "</I>", "<U>", "</U>"] {
        html = html.replace(tag, "");
    }
    collapse_ws(&case_markdown::legacy_text(&html, Field::Step))
}

fn plain_preconditions(markdown: &str) -> String {
    let html = case_markdown::prereq_md_to_html(markdown);
    collapse_ws(&case_markdown::legacy_text(&html, Field::Prereq))
}

fn words(step: &steps_xml::Step) -> WrittenStep {
    WrittenStep { action: plain_step_text(&step.action), expected: plain_step_text(&step.expected), shared: step.shared }
}

/// The same across builds and machines, as it is written to disk.
fn hash(text: &str) -> String {
    crate::filewatch::fingerprint(text.as_bytes())
}

fn step_hash(step: &WrittenStep) -> String {
    let shared = step.shared.map(|id| id.to_string()).unwrap_or_default();
    hash(&format!("{}\u{1f}{}\u{1f}{shared}", step.action, step.expected))
}

impl CaseNow {
    pub fn from_case(case: &crate::ado::TestCaseFull, has_preconditions: bool) -> CaseNow {
        CaseNow {
            id: case.id,
            steps: case.steps.clone(),
            preconditions: has_preconditions.then(|| case.preconditions.clone()),
        }
    }

    fn step_words(&self) -> Vec<WrittenStep> {
        self.steps.iter().map(words).collect()
    }

    fn step_hashes(&self) -> Vec<String> {
        self.step_words().iter().map(step_hash).collect()
    }

    fn plain_preconditions(&self) -> Option<String> {
        self.preconditions.as_deref().map(plain_preconditions)
    }
}

impl WrittenFor {
    pub fn of(case: &CaseNow, as_of: String) -> WrittenFor {
        WrittenFor {
            as_of,
            version: HASH_VERSION,
            steps: Some(case.step_hashes()),
            preconditions: case.plain_preconditions().map(|p| hash(&p)),
        }
    }

    /// Only when the script was written: its hashes are still to be read.
    pub fn unread(as_of: String) -> WrittenFor {
        WrittenFor { as_of, version: HASH_VERSION, steps: None, preconditions: None }
    }

    /// The step hashes, when they were made under the rules in use.
    pub fn known(&self) -> Option<&[String]> {
        if self.version != HASH_VERSION {
            return None;
        }
        self.steps.as_deref()
    }
}

/// The steps that differ: `(kind, old index, new index)`. The longest common
/// run stays; a hash both dropped and inserted is a move; within a gap the
/// rest pair up in order as changes.
fn differences(old: &[String], new: &[String]) -> Vec<(StepChangeKind, Option<usize>, Option<usize>)> {
    let (n, m) = (old.len(), new.len());
    let mut run = vec![vec![0u32; m + 1]; n + 1];
    for a in (0..n).rev() {
        for b in (0..m).rev() {
            run[a][b] = if old[a] == new[b] { run[a + 1][b + 1] + 1 } else { run[a + 1][b].max(run[a][b + 1]) };
        }
    }
    // Each dropped and inserted step with the number of common steps before it.
    let (mut dropped, mut inserted) = (Vec::new(), Vec::new());
    let (mut a, mut b, mut common) = (0, 0, 0);
    while a < n || b < m {
        if a < n && b < m && old[a] == new[b] {
            common += 1;
            a += 1;
            b += 1;
        } else if b >= m || (a < n && run[a + 1][b] >= run[a][b + 1]) {
            dropped.push((a, common));
            a += 1;
        } else {
            inserted.push((b, common));
            b += 1;
        }
    }
    let mut out = Vec::new();
    inserted.retain(|&(j, _)| match dropped.iter().position(|&(i, _)| old[i] == new[j]) {
        Some(at) => {
            out.push((StepChangeKind::Moved, Some(dropped.remove(at).0), Some(j)));
            false
        }
        None => true,
    });
    for (j, gap) in inserted {
        match dropped.iter().position(|&(_, g)| g == gap) {
            Some(at) => out.push((StepChangeKind::Changed, Some(dropped.remove(at).0), Some(j))),
            None => out.push((StepChangeKind::Added, None, Some(j))),
        }
    }
    out.extend(dropped.into_iter().map(|(i, _)| (StepChangeKind::Removed, Some(i), None)));
    out
}

/// None when nothing differs or the hashes are not known.
pub fn change(written: &WrittenFor, now: &CaseNow) -> Option<CaseChange> {
    let old = written.known()?;
    let now_words = now.step_words();
    let new: Vec<String> = now_words.iter().map(step_hash).collect();
    let number = |index: usize| index as i32 + 1;
    let mut steps: Vec<StepChange> = differences(old, &new)
        .into_iter()
        .map(|(kind, i, j)| StepChange {
            kind,
            step: number(j.or(i).unwrap_or_default()),
            was_step: j.and(i).map(number),
            was: None,
            now: j.map(|j| now_words[j].clone()),
        })
        .collect();
    steps.sort_by_key(|s| s.step);
    let preconditions = match (&written.preconditions, now.plain_preconditions()) {
        (Some(was), Some(now)) if *was != hash(&now) => Some(TextChange { was: None, now }),
        _ => None,
    };
    (!steps.is_empty() || preconditions.is_some()).then_some(CaseChange { case_id: now.id, steps, preconditions })
}

/// Fills `was` from the case as it read at `written.as_of`. A step is matched
/// by its stored hash, its old number first; a hash not found leaves `was`
/// empty, so wording that does not match its hash is never shown.
pub fn with_old_words(mut change: CaseChange, written: &WrittenFor, then: &CaseNow) -> CaseChange {
    let Some(old) = written.known() else { return change };
    let then_words = then.step_words();
    let then_hashes: Vec<String> = then_words.iter().map(step_hash).collect();
    for step in &mut change.steps {
        let number = match step.kind {
            StepChangeKind::Removed => Some(step.step),
            StepChangeKind::Changed => step.was_step,
            StepChangeKind::Added | StepChangeKind::Moved => None,
        };
        let Some(index) = number.and_then(|n| usize::try_from(n - 1).ok()) else { continue };
        let Some(wanted) = old.get(index) else { continue };
        let at = if then_hashes.get(index) == Some(wanted) {
            Some(index)
        } else {
            then_hashes.iter().position(|h| h == wanted)
        };
        step.was = at.map(|at| then_words[at].clone());
    }
    if let Some(text) = &mut change.preconditions {
        text.was = then.plain_preconditions().filter(|p| written.preconditions.as_deref() == Some(hash(p).as_str()));
    }
    change
}

/// Step numbers whose hash at that number differs, by position.
pub fn stale_steps(written: &WrittenFor, now: &CaseNow) -> Vec<i32> {
    let Some(old) = written.known() else { return Vec::new() };
    let new = now.step_hashes();
    (0..old.len().max(new.len())).filter(|&i| old.get(i) != new.get(i)).map(|i| i as i32 + 1).collect()
}

/// What is kept after a repair that declared `steps` (and a precondition edit
/// or not). The first `as_of` stays while anything is still stale, as the old
/// wording of what is left is read as of then.
pub fn after_repair(
    written: &WrittenFor,
    now: &CaseNow,
    steps: &[i32],
    preconditions: bool,
    as_of: String,
) -> WrittenFor {
    let Some(mut kept) = written.known().map(<[String]>::to_vec) else { return written.clone() };
    let new = now.step_hashes();
    let declared = |number: usize| steps.iter().any(|&s| s > 0 && s as usize == number);
    for i in 0..kept.len().min(new.len()) {
        if declared(i + 1) {
            kept[i] = new[i].clone();
        }
    }
    // A new trailing step needs every number before it in the list.
    while kept.len() < new.len() && declared(kept.len() + 1) {
        kept.push(new[kept.len()].clone());
    }
    // An old trailing step goes only with every one after it.
    while kept.len() > new.len() && declared(kept.len()) {
        kept.pop();
    }
    let now_preconditions = now.plain_preconditions().map(|p| hash(&p));
    let stored_preconditions = match &now_preconditions {
        Some(now) if preconditions => Some(now.clone()),
        _ => written.preconditions.clone(),
    };
    let preconditions_stale =
        matches!((&stored_preconditions, &now_preconditions), (Some(was), Some(now)) if was != now);
    let as_of = if kept == new && !preconditions_stale { as_of } else { written.as_of.clone() };
    WrittenFor { as_of, version: HASH_VERSION, steps: Some(kept), preconditions: stored_preconditions }
}

fn said(action: Option<&str>, expected: Option<&str>) -> String {
    let parts = [("action", action), ("expected", expected)];
    parts.iter().filter_map(|(name, text)| text.map(|t| format!("{name} \"{t}\""))).collect::<Vec<_>>().join(", ")
}

/// A step's words in one line: only the halves that differ from `other`, when
/// there is an `other`.
fn step_said(step: &WrittenStep, other: Option<&WrittenStep>) -> String {
    if let Some(id) = step.shared {
        return format!("shared step {id}");
    }
    let differs = |half: fn(&WrittenStep) -> &str| match other {
        Some(o) => o.shared.is_some() || half(o) != half(step),
        None => !half(step).is_empty(),
    };
    said(
        differs(|s| &s.action).then_some(step.action.as_str()),
        differs(|s| &s.expected).then_some(step.expected.as_str()),
    )
}

/// Which step, and how: "step 2 changed".
fn step_name(s: &StepChange) -> String {
    match s.kind {
        StepChangeKind::Changed => format!("step {} changed", s.step),
        StepChangeKind::Added => format!("step {} added", s.step),
        StepChangeKind::Removed => format!("step {} removed", s.step),
        StepChangeKind::Moved => format!("step {} moved from step {}", s.step, s.was_step.unwrap_or_default()),
    }
}

/// What differs, with none of the case's words.
pub fn names(c: &CaseChange) -> Vec<String> {
    let preconditions = c.preconditions.is_some().then(|| "prerequisites changed".to_string());
    c.steps.iter().map(step_name).chain(preconditions).collect()
}

/// "step 2 changed: was ... / now ..." lines for the assistant.
pub fn lines(c: &CaseChange) -> Vec<String> {
    let mut out: Vec<String> = c
        .steps
        .iter()
        .map(|s| {
            let was = s.was.as_ref().map(|w| format!("was {}", step_said(w, s.now.as_ref())));
            let now = s.now.as_ref().map(|n| format!("now {}", step_said(n, s.was.as_ref())));
            let both = [was, now].into_iter().flatten().collect::<Vec<_>>().join(" / ");
            let head = step_name(s);
            if both.is_empty() {
                head
            } else {
                format!("{head}: {both}")
            }
        })
        .collect();
    if let Some(p) = &c.preconditions {
        let was = p.was.as_ref().map(|w| format!("was \"{w}\" / ")).unwrap_or_default();
        out.push(format!("prerequisites changed: {was}now \"{}\"", p.now));
    }
    out
}
