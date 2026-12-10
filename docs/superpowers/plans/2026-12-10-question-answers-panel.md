# Answering the test analysis questions in TCM: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A "Waiting on an answer" panel in the Test Case Generator lets anyone with the feature in TCM answer the test analysis questions on the published `Questions and answers` wiki page, writing only the four answer lines of each question they answer, behind a diff and a yes.

**Architecture:** Rust owns the page: a new `skills::answers` module resolves the page (the workspace registry's feature path, or the feature page picked in the wiki search), reads it with its version, fills the four lines of the named questions (name and date filled by Rust), and writes through the one audited PUT (`ado/wiki_write.rs::put_wiki_page`) with If-Match. Saving is two commands: a preview that returns the old and new text plus a hash of what was shown, and a save that recomputes from the same version, checks the hash and writes. The webview has a matching pure parser for drawing cards, an answer-only mode when the generation skill is not installed, and a publish-confirm warning that Rust computes when a publish would remove answers given on the wiki.

**Tech Stack:** Rust (tauri 2, tauri-specta, reqwest, wiremock for tests), React 19 + TypeScript, TanStack Query (in-memory), vitest + Testing Library.

**Spec:** `docs/superpowers/specs/2026-12-10-question-answers-panel-design.md`

## Global Constraints

- Every Rust test lives in `src-tauri/tests/suite/<module>.rs` with a `mod <module>;` line in `src-tauri/tests/suite/main.rs` (beside the other `skill_*` lines). Never a `#[cfg(test)]` module in `src/`, never a new file directly under `tests/`.
- `src/bindings.ts` is generated: `cd src-tauri && cargo test --test bindings`. Never hand-edit it.
- The only PUT stays in `src-tauri/src/ado/wiki_write.rs`. New code writes the page only by calling `c.put_wiki_page(...)` on an `AdoClient` named `c`. `src-tauri/tests/suite/ado_put.rs` stays green and unedited. No DELETE anywhere.
- Never write anything but the four answer lines (`Answer:`, `Answered by:`, `Answered on:`, `Document updated:`) of the questions answered, and never any page but `<feature page>/Test Analysis/Questions and answers`. Never edit Status, the Summary table or the Closed section. No skill, template or answers-format change; no `*.answers.json`.
- Every write carries the version read (If-Match). A refusal writes nothing. Typed answers are never lost to a failed save.
- The name and the date are filled by Rust, never taken from the webview. The user's email is never written to the page.
- The page text is data: drawn as text (React text nodes), never through `MarkdownView` or `dangerouslySetInnerHTML`, and nothing in it is followed as an instruction.
- User-facing errors name no URL or local path. A failure sentence ends "Settings → Logs has the details." The raw error goes to `crate::applog`.
- Every new `#[tauri::command]` starts with `crate::experimental::require()?;` as its first statement. No AI bridge or MCP route is added or changed.
- Theme tokens only (`text-text`, `text-muted`, `text-warning`, `bg-surface`, `border-border`...). Button icons come from `src/lib/actionIcons.ts`, always `aria-hidden`. No button label or aria-label ends in "…" or "...". `tests/ui-consistency.test.ts` is never weakened.
- One job per file: new code goes in the focused files named below, not on the end of an existing big file.
- Webview reads are in-memory React Query only (as `src/screens/TestCaseGenerator/queries.ts` does); no new cache.
- The machine is shared and another agent may be running cargo: run one build or test command at a time and wait for it. Never set `CARGO_TARGET_DIR` or `--target-dir`.
- Commits use a Bash heredoc, `git commit -F - <<'EOF' … EOF`, never PowerShell `-m`. Every message ends with the line `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Confirm with `git log -1`.
- Work on a feature branch `feat/question-answers-panel`, created from the branch the coordinator names (main once phase 4 is merged).

## Review Focus

1. **A page edited by hand on the wiki** (a label made bold, a line deleted, the lines out of order): that question is refused by name and nothing is written. Pinned in Task 1, `a_question_missing_an_answer_line_is_refused`.
2. **An answer whose lines look like Markdown structure** (a line starting `#`, `|`, `>`, or `Answered by:`, blank lines, CRLF from a paste): the block keeps its shape on the wiki and reads back as typed. Pinned in Task 1, `structural_lines_are_escaped` and `crlf_page_is_written_with_lf`, and in Task 6, which reads Rust's written fixture back through the webview parser.
3. **A display name that is an email, blank or multi-line:** nothing is signed with it, and Save is unavailable with a sentence that says why. Pinned in Task 1, `signer_names`, and in Task 8, `with_no_name_save_is_unavailable`.
4. **Two blocks with one question number** (two open `### Q1.`, or an open one and a Closed one): an ambiguous open pair is refused, and a Closed namesake is never touched. Pinned in Task 1, `two_open_questions_with_one_number_are_refused`.
5. **A BA picks the `Questions and answers` or `Test Analysis` page itself in the search** instead of the feature page: the feature is still found. Pinned in Task 3, `picking_the_questions_page_itself_finds_its_feature`.

---

## File Structure

Rust (`src-tauri/src/skills/answers/`, a new module, one job per file):

| File | Job |
|---|---|
| `mod.rs` | Module doc and `pub mod` lines |
| `view.rs` | The IPC types: `AnswerRole`, `AnswerInput`, `AnswerTarget`, `QuestionsRead`, `AnswersRequest`, `AnswersPreview`, `AnswersSaved` |
| `blocks.rs` | Pure parser: question blocks, their section, the four answer lines, an answer's text |
| `fill.rs` | Pure writer: fill the four lines of the named questions, with the refusals |
| `signer.rs` | Pure: the signed-in display name made safe to write, or none |
| `guard.rs` | Pure: the answers on the wiki copy that a local file lacks (publish guard) |
| `target.rs` | Resolve a target to its wiki, feature path and questions page path; the failure sentences |
| `read.rs` | Read the questions page for the panel |
| `save.rs` | Preview and save |

Rust changes elsewhere: `skills/mod.rs` (`pub mod answers;`), `skills/workspace/publish_plan.rs` (`PagePlan.answers_removed` and the dry run key), `skills/workspace/setup_read.rs` (`find_feature_page` becomes `pub(crate)`), `commands/skill_answers.rs` (new), `commands/mod.rs`, `lib.rs`.

Webview (`src/screens/TestCaseGenerator/` unless stated):

| File | Job |
|---|---|
| `questions.ts` | Pure parser of the page into `QuestionItem`s, the filters, the wiki-pick target |
| `src/lib/answerRole.ts` | The remembered role (`useSyncExternalStore`, like `generatorFeature.ts`) |
| `QuestionCard.tsx` | One question card with its Answer and Document updated boxes |
| `AnswersConfirm.tsx` | The confirm dialog: page name, `WikiPageDiff`, Yes / No |
| `AnswersPanel.tsx` | Load, filters, cards, footer, the save flow and notices |
| `queries.ts` | Adds the questions read |
| `index.tsx`, `FeaturePicker.tsx` | Answer-only mode and the Analysis tab wiring |
| `model.ts`, `PublishConfirm.tsx` | The publish warning |
| `src/lib/actionIcons.ts` | Adds `IconSave` |

Shared fixtures: `src-tauri/tests/fixtures/answers/questions-page.md` and `questions-page.filled.md`, read by both the Rust and the webview suites so the two parsers cannot drift.

Task order and parallelism: Tasks 1-5 are Rust (run them in order in the main checkout). Task 6 is webview-only with no Rust dependency and may start at once. Tasks 7-9 are webview-only and need Task 5's regenerated bindings. Task 10 is webview-only and needs only Task 2's dry run key. Webview-only tasks can run in a separate worktree (junction `node_modules`) in parallel with the Rust work.

---

### Task 1: Rust question blocks, filling the four lines, and the signer name [Rust]

**Files:**
- Create: `src-tauri/src/skills/answers/mod.rs`, `view.rs`, `blocks.rs`, `fill.rs`, `signer.rs`
- Modify: `src-tauri/src/skills/mod.rs` (add `pub mod answers;`)
- Modify: `.gitattributes` (add `src-tauri/tests/fixtures/answers/** text eol=lf`: the repo runs `core.autocrlf=true`, and without the rule a checkout gives `include_str!` CRLF bytes and the exact-match tests fail)
- Create: `src-tauri/tests/fixtures/answers/questions-page.md`, `src-tauri/tests/fixtures/answers/questions-page.filled.md`
- Test: `src-tauri/tests/suite/skill_answers_text.rs` (+ `mod skill_answers_text;` in `suite/main.rs`)

**Interfaces:**
- Produces (`skills::answers::view`):
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)] #[serde(rename_all = "snake_case")] pub enum AnswerRole { Ba, SolutionEngineer }` with `pub fn label(self) -> &'static str` returning `"BA"` / `"Solution Engineer"`.
  - `#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)] pub struct AnswerInput { pub q: u32, pub answer: String, #[serde(default)] pub document_updated: Option<String> }`
- Produces (`skills::answers::blocks`):
  - `pub enum Section { Ba, SolutionEngineer, Closed, Other }` (Debug, Clone, Copy, PartialEq, Eq)
  - `pub struct AnswerLines { pub answer: usize, pub answered_by: usize, pub answered_on: usize, pub document_updated: usize }` (absolute line indices)
  - `pub struct QuestionBlock { pub q: u32, pub section: Section, pub start: usize, pub end: usize, pub lines: Option<AnswerLines> }` (`start` is the heading line, `end` exclusive)
  - `pub const LABELS: [&str; 4] = ["Answer:", "Answered by:", "Answered on:", "Document updated:"];`
  - `pub fn question_blocks(lines: &[&str]) -> Vec<QuestionBlock>`
  - `pub fn answer_text(lines: &[&str], block: &QuestionBlock) -> String`
  - `pub fn is_open(s: Section) -> bool` (Ba or SolutionEngineer)
- Produces (`skills::answers::fill`):
  - `pub fn fill_answers(text: &str, answers: &[AnswerInput], name: &str, role: AnswerRole, date: &str) -> Result<String, String>`
  - `pub const NOTHING_TO_SAVE: &str = "Write an answer first.";`
  - `pub const EMPTY_ANSWER: &str = "Each answer needs some text.";`
  - `pub const MAX_ANSWER_CHARS: usize = 10_000;`
  - `pub fn too_long() -> String` → `"An answer is longer than 10,000 characters: shorten it."`
  - `pub fn answered_twice(q: u32) -> String` → `"Q{q} is answered twice."`
  - `pub fn not_open(q: u32) -> String` → `"Q{q} is not an open question on the page any more."`
  - `pub fn no_answer_lines(q: u32) -> String` → `"Q{q} does not have the four answer lines the questions page gives each question, so it cannot be answered here."`
  - `pub fn same_number(q: u32) -> String` → `"The page has two open questions numbered Q{q}, so neither is answered here."`
- Produces (`skills::answers::signer`):
  - `pub fn signer_name(display_name: &str) -> Option<String>`
  - `pub const NO_NAME: &str = "Your Azure DevOps account has no display name to sign the answers with. Set one on your Azure DevOps profile, then try again.";`

- [ ] **Step 1: Add the LF rule and write the two fixtures**

Append to `.gitattributes`, after the skill golden fixtures rule:

```
# The answers fixtures are compared byte for byte with what Rust writes (LF),
# and read by the webview suite too, so they stay LF on every checkout.
src-tauri/tests/fixtures/answers/** text eol=lf
```

`src-tauri/tests/fixtures/answers/questions-page.md`, exactly this, ending with one newline. The line `Answer: Yes, both.  ` ends in **two spaces** (a Markdown hard break). Make sure no editor setting strips trailing whitespace when you save it.

```markdown
# Questions and answers

Documents: FRD 3, SDD 2. Last updated 2026-12-01.

Write your answer under each open question and name the document you updated. Leave the question numbers as they are.

## Summary

| No. | Question | For | Status |
|---|---|---|---|
| Q1 | Do half days count against the balance? | BA | Open |
| Q2 | Confirm the derived edge cases of Apply for leave | BA | Answered, document not updated |
| Q3 | Can a manager apply on someone's behalf? | BA | Closed |
| Q4 | Which service returns the leave balance? | Solution Engineer | Open |

## For the BA

### Q1. Do half days count against the balance?

| For | Status | Raised | On the diagram |
|---|---|---|---|
| BA | Open | 2026-12-01 | Apply for leave, step 2 |

| Source | What it says |
|---|---|
| UAC 1.2 | Leave is taken in whole days. |
| Solution 4.1 | The balance is stored in hours. |

Answer:

Answered by:

Answered on:

Document updated:

### Q2. Confirm the derived edge cases of Apply for leave

| For | Status | Raised | On the diagram |
|---|---|---|---|
| BA | Answered, document not updated | 2026-12-01 | Apply for leave |

| No. | Edge case | UACs |
|---|---|---|
| EC3 | A request that starts on a public holiday | UAC 1.3 |
| EC4 | A request longer than the balance | UAC 1.2 |

Answer: Yes, both.  
EC3 only on weekdays.

Answered by: Kim Perera (BA)

Answered on: 2026-12-05

Document updated:

## For the Solution Engineer

### Q4. Which service returns the leave balance?

| For | Status | Raised | On the diagram |
|---|---|---|---|
| Solution Engineer | Open | 2026-12-01 | Not drawn |

| Source | What it says |
|---|---|
| Solution 4.1 | The balance is stored in hours. |

Answer:

Answered by:

Answered on:

Document updated:

## Closed

### Q3. Can a manager apply on someone's behalf?

| For | Status | Raised | On the diagram |
|---|---|---|---|
| BA | Closed | 2026-11-20 | Not drawn |

| Source | What it says |
|---|---|
| UAC 1.4 | A manager applies for their team. |

Answer: Yes.

Answered by: Kim Perera (BA)

Answered on: 2026-11-21

Document updated: FRD 3
Closed on 2026-11-25. Now stated in UAC 1.4, FRD 3.
```

`questions-page.filled.md` is the same file with exactly two regions changed. Q1's seven lines from `Answer:` to `Document updated:` become (the first two lines end in **two spaces**):

```markdown
Answer: Half days count as 0.5.  
\# Not a heading  
See UAC 1.2.

Answered by: Avin Alwis (BA)

Answered on: 2026-12-10

Document updated: FRD 4
```

Q4's become:

```markdown
Answer: Use the leave balance service.

Answered by: Avin Alwis (BA)

Answered on: 2026-12-10

Document updated:
```

- [ ] **Step 2: Write the failing tests** in `skill_answers_text.rs`

```rust
const PAGE: &str = include_str!("../fixtures/answers/questions-page.md");
const FILLED: &str = include_str!("../fixtures/answers/questions-page.filled.md");

fn a(q: u32, answer: &str, doc: Option<&str>) -> AnswerInput {
    AnswerInput { q, answer: answer.into(), document_updated: doc.map(Into::into) }
}
fn fill(page: &str, answers: &[AnswerInput]) -> Result<String, String> {
    fill_answers(page, answers, "Avin Alwis", AnswerRole::Ba, "2026-12-10")
}
fn the_two() -> Vec<AnswerInput> {
    vec![a(1, "Half days count as 0.5.\n\n# Not a heading\nSee UAC 1.2.", Some("FRD 4")), a(4, "Use the leave balance service.", None)]
}

#[test]
fn blocks_are_found_by_section_in_page_order() {
    let lines: Vec<&str> = PAGE.lines().collect();
    let b = question_blocks(&lines);
    assert_eq!(b.iter().map(|x| (x.q, x.section)).collect::<Vec<_>>(),
        vec![(1, Section::Ba), (2, Section::Ba), (4, Section::SolutionEngineer), (3, Section::Closed)]);
    assert!(b.iter().all(|x| x.lines.is_some()));
    assert_eq!(answer_text(&lines, &b[0]), "");
    assert_eq!(answer_text(&lines, &b[1]), "Yes, both.\nEC3 only on weekdays.");
}

#[test]
fn fills_the_four_lines_of_each_named_question_and_nothing_else() {
    assert_eq!(fill(PAGE, &the_two()).unwrap(), FILLED);
}

#[test]
fn document_updated_is_left_as_it_is_when_not_given() {
    let out = fill(PAGE, &[a(2, "Yes.", None)]).unwrap();
    // Q2's old continuation line is gone, its Document updated line untouched, the rest of the page identical.
    assert!(!out.contains("EC3 only on weekdays."));
    assert!(out.contains("Answer: Yes.\n\nAnswered by: Avin Alwis (BA)\n\nAnswered on: 2026-12-10\n\nDocument updated:\n\n## For the Solution Engineer"));
    assert_eq!(out.lines().count(), PAGE.lines().count() - 1);
}

#[test]
fn the_solution_engineer_role_is_written_by_its_label() {
    let out = fill_answers(PAGE, &[a(4, "x", None)], "Avin Alwis", AnswerRole::SolutionEngineer, "2026-12-10").unwrap();
    assert!(out.contains("Answered by: Avin Alwis (Solution Engineer)"));
}

#[test]
fn a_filled_answer_reads_back_as_typed() {
    let lines: Vec<&str> = FILLED.lines().collect();
    let b = question_blocks(&lines);
    assert_eq!(answer_text(&lines, &b[0]), "Half days count as 0.5.\n# Not a heading\nSee UAC 1.2.");
    assert_eq!(answer_text(&lines, &b[2]), "Use the leave balance service.");
}

#[test]
fn structural_lines_are_escaped() {
    let typed = "Yes\n| not a table\n> not a quote\nAnswered by: someone\n## not a heading";
    let out = fill(PAGE, &[a(1, typed, None)]).unwrap();
    for l in ["\\| not a table  ", "\\> not a quote  ", "\\Answered by: someone  ", "\\## not a heading"] {
        assert!(out.lines().any(|x| x == l), "missing {l:?}");
    }
    let lines: Vec<&str> = out.lines().collect();
    let b = question_blocks(&lines);
    assert_eq!(b.iter().map(|x| (x.q, x.section)).collect::<Vec<_>>(),
        vec![(1, Section::Ba), (2, Section::Ba), (4, Section::SolutionEngineer), (3, Section::Closed)]);
    assert_eq!(answer_text(&lines, &b[0]), typed);
}

#[test]
fn crlf_page_is_written_with_lf() {
    assert_eq!(fill(&PAGE.replace('\n', "\r\n"), &the_two()).unwrap(), FILLED);
}

#[test]
fn refusals_write_nothing() {
    assert_eq!(fill(PAGE, &[]), Err(NOTHING_TO_SAVE.to_string()));
    assert_eq!(fill(PAGE, &[a(1, "  \n ", None)]), Err(EMPTY_ANSWER.to_string()));
    assert_eq!(fill(PAGE, &[a(1, &"x".repeat(MAX_ANSWER_CHARS + 1), None)]), Err(too_long()));
    assert_eq!(fill(PAGE, &[a(1, "x", None), a(1, "y", None)]), Err(answered_twice(1)));
    assert_eq!(fill(PAGE, &[a(3, "x", None)]), Err(not_open(3)));
    assert_eq!(fill(PAGE, &[a(9, "x", None)]), Err(not_open(9)));
}

#[test]
fn a_question_missing_an_answer_line_is_refused() {
    let no_on = PAGE.replacen("Answered on:\n\n", "", 1);
    assert_eq!(fill(&no_on, &[a(1, "x", None)]), Err(no_answer_lines(1)));
    let bold = PAGE.replacen("Answer:\n", "**Answer:**\n", 1);
    assert_eq!(fill(&bold, &[a(1, "x", None)]), Err(no_answer_lines(1)));
}

#[test]
fn two_open_questions_with_one_number_are_refused() {
    assert_eq!(fill(&PAGE.replace("### Q4.", "### Q1."), &[a(1, "x", None)]), Err(same_number(1)));
    let closed_namesake = PAGE.replace("### Q3.", "### Q1.");
    let out = fill(&closed_namesake, &[a(1, "x", None)]).unwrap();
    assert!(out.contains("Answer: Yes.\n\nAnswered by: Kim Perera (BA)"), "the Closed block changed");
}

#[test]
fn signer_names() {
    assert_eq!(signer_name("Avin Alwis").as_deref(), Some("Avin Alwis"));
    assert_eq!(signer_name("  Avin\n Alwis ").as_deref(), Some("Avin Alwis"));
    assert_eq!(signer_name("   "), None);
    assert_eq!(signer_name("avin@example.com"), None);
}
```

- [ ] **Step 3: Run the tests to verify they fail**

Run: `cd src-tauri && cargo test --test suite skill_answers_text::`
Expected: FAIL to compile (`skills::answers` does not exist).

- [ ] **Step 4: Implement `blocks.rs`**

The text is split into lines by the caller (`\r\n` normalised to `\n` first, in `fill_answers`). A `## ` heading sets the section: `For the BA` → Ba, `For the Solution Engineer` → SolutionEngineer, `Closed` → Closed, anything else → Other (compare the trimmed heading text case-insensitively). A block starts at a line matching `^### Q(\d+)\. ` and ends before the next line that starts with `##` (so `##`, `###`, `####` all end it) or at the end. Inside a block, `lines` finds, in order, the first line whose `trim_start()` starts with `Answer:`, then the first after it starting with `Answered by:`, then `Answered on:`, then `Document updated:` (labels case-sensitive, exactly as `LABELS`); any missing gives `None`. `answer_text` is the trimmed text after `Answer:` plus each following line up to `answered_by`, each trimmed both ends, empty ones skipped, with one leading `\` removed when it is followed by `#`, `|`, `>` or a label (case-insensitive); joined with `\n`. No block, or `lines` None, gives `""`.

- [ ] **Step 5: Implement `fill_answers` in `fill.rs` and `signer_name` in `signer.rs`**

`fill_answers` checks, in this order, before touching the text: empty list → `NOTHING_TO_SAVE`; per answer, a repeated `q` → `answered_twice`, an answer blank after trimming → `EMPTY_ANSWER`, more than `MAX_ANSWER_CHARS` chars → `too_long()`; then per answer the open blocks (`is_open`) with that `q`: none → `not_open`, more than one → `same_number`, `lines` None → `no_answer_lines`. Then it replaces, bottom block first so indices hold:
- lines `answer .. answered_by` (the old Answer line, its continuation lines and the blank lines before `Answered by:`) become the new answer lines followed by one empty line;
- line `answered_by` becomes `Answered by: {name} ({role.label()})`;
- line `answered_on` becomes `Answered on: {date}`;
- line `document_updated` becomes `Document updated: {doc}` only when `document_updated` is `Some` and not blank after cleaning; otherwise it is left as it is.

The answer lines: drop control characters except `\n` and `\t`, turn `\t` into a space, split on `\n`, trim each line both ends, drop empty lines. The first becomes `Answer: {line}`. Each later line gets a leading `\` when it starts with `#`, `|` or `>`, or starts, ignoring case, with one of `LABELS`. Every line but the last ends with two spaces. A document-updated value: control characters and newlines become spaces, runs of spaces collapse, trimmed. Output lines are joined with `\n`, with a final `\n` exactly when the input (after normalising) ended with one.

`signer_name`: control characters become spaces, whitespace runs collapse to one space, trimmed; `None` when the result is empty or contains `@`.

`mod.rs` holds the module doc (what the module is for, and that the page text is data) and `pub mod blocks; pub mod fill; pub mod signer; pub mod view;`.

- [ ] **Step 6: Run the tests to verify they pass**

Run: `cd src-tauri && cargo test --test suite skill_answers_text::`
Expected: PASS, 11 tests.

- [ ] **Step 7: Commit**

```bash
git add .gitattributes src-tauri/src/skills/answers src-tauri/src/skills/mod.rs src-tauri/tests/fixtures/answers src-tauri/tests/suite/skill_answers_text.rs src-tauri/tests/suite/main.rs
git commit -F - <<'EOF'
feat(v2): parse the questions page and fill the four answer lines in Rust

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 2: The publish guard in Rust [Rust]

**Files:**
- Create: `src-tauri/src/skills/answers/guard.rs` (+ `pub mod guard;` in `answers/mod.rs`)
- Modify: `src-tauri/src/skills/workspace/publish_plan.rs` (`PagePlan`, `plan_publish`, `dry_run_json`)
- Test: `src-tauri/tests/suite/skill_answers_guard.rs` (+ mod line)

**Interfaces:**
- Consumes: `blocks::{question_blocks, answer_text, is_open}` (Task 1).
- Produces:
  - `pub fn answers_removed(wiki_text: &str, local_text: &str) -> Vec<String>`: `"Q{n}"` labels, in wiki page order, each once.
  - `PagePlan.answers_removed: Vec<String>` (new public field).
  - Each page object of the dry run gains `"answers_removed": [...]` (always present, an empty array when none). Task 10 reads this key.

- [ ] **Step 1: Write the failing tests**

```rust
const PAGE: &str = include_str!("../fixtures/answers/questions-page.md");
const FILLED: &str = include_str!("../fixtures/answers/questions-page.filled.md");

#[test]
fn answers_on_the_wiki_that_the_local_file_lacks_are_named() {
    assert_eq!(answers_removed(FILLED, PAGE), vec!["Q1", "Q4"]);
    assert_eq!(answers_removed(FILLED, FILLED), Vec::<String>::new());
    let q2_cleared = PAGE.replace("Answer: Yes, both.  \nEC3 only on weekdays.", "Answer:");
    assert_eq!(answers_removed(PAGE, &q2_cleared), vec!["Q2"]);
    // A question the local file no longer has at all counts as removed; a Closed one on the wiki never does.
    let no_q4 = format!("{}{}", &PAGE[..PAGE.find("### Q4.").unwrap()], &PAGE[PAGE.find("## Closed").unwrap()..]);
    assert_eq!(answers_removed(FILLED, &no_q4), vec!["Q1", "Q4"]);
    assert_eq!(answers_removed(PAGE, &PAGE.replace("Answer: Yes.\n", "Answer:\n")), Vec::<String>::new());
}

#[test]
fn the_publish_plan_names_them_on_the_questions_page_only() {
    // Build the workspace, registry and Current exactly as skill_publish.rs's own "update" test does
    // (its block(), registry(), ws_named("feature"), vp() helpers: copy the ones needed into this file),
    // with these contents: local test-analysis/test-analysis.md = "# Analysis\n" and
    // test-analysis/questions-and-answers.md = PAGE; both pages on the wiki at the recorded version,
    // the analysis page's content "# Analysis old\n" and the questions page's content FILLED.
    let p = plan_publish(dir, &reg, &ANALYSIS, &cur).unwrap();
    assert_eq!(p.pages[0].answers_removed, Vec::<String>::new());
    assert_eq!(p.pages[1].answers_removed, vec!["Q1", "Q4"]);
    let dry = dry_run_json(&p);
    assert_eq!(dry["pages"][0]["answers_removed"], serde_json::json!([]));
    assert_eq!(dry["pages"][1]["answers_removed"], serde_json::json!(["Q1", "Q4"]));
}

#[test]
fn a_questions_page_not_on_the_wiki_names_none() {
    // As above with an empty registry stage and Current pages both None: both pages are "create".
    assert!(p.pages.iter().all(|pg| pg.answers_removed.is_empty()));
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cd src-tauri && cargo test --test suite skill_answers_guard::`
Expected: FAIL to compile (`answers_removed`, `PagePlan.answers_removed` missing).

- [ ] **Step 3: Implement `answers_removed` and wire it into the plan**

`answers_removed`: both texts `\r\n`→`\n`; for each wiki block in an open section with a non-empty `answer_text`, report `Q{q}` unless the local text has a block with the same `q` (any section) whose `answer_text` is non-empty. In `plan_publish`, compute it only for the stage `ANALYSIS`, the file `ANALYSIS.pages[1].0` (`questions-and-answers.md`), and a page that exists on the wiki: `answers_removed(&lf(&page.content), &new_text)`. It is computed whether or not the diff is omitted. `dry_run_json` emits it per page.

- [ ] **Step 4: Run the guard tests and the publish suite**

Run: `cd src-tauri && cargo test --test suite skill_answers_guard:: skill_publish::`
Expected: PASS (the existing `skill_publish` tests are unaffected).

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/skills/answers src-tauri/src/skills/workspace/publish_plan.rs src-tauri/tests/suite/skill_answers_guard.rs src-tauri/tests/suite/main.rs
git commit -F - <<'EOF'
feat(v2): a publish names the answers it would remove from the wiki

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 3: Resolve the page and read the questions [Rust]

**Files:**
- Create: `src-tauri/src/skills/answers/target.rs`, `read.rs` (+ mod lines)
- Modify: `src-tauri/src/skills/answers/view.rs` (add `AnswerTarget`, `QuestionsRead`)
- Modify: `src-tauri/src/skills/workspace/setup_read.rs:43` (`async fn find_feature_page` → `pub(crate) async fn find_feature_page`, nothing else)
- Test: `src-tauri/tests/suite/skill_answers_read.rs` (+ mod line)

**Interfaces:**
- Consumes: `workspace::open_in`, `workspace::setup::{normalize_path, leaf}`, `workspace::links::page_path`, `workspace::stages::ANALYSIS`, `workspace::common::{ado_text, blocking}`, `setup_read::find_feature_page`, `AdoClient::wiki_page_versioned`.
- Produces (`view.rs`):
  - `#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)] #[serde(tag = "kind", rename_all = "snake_case")] pub enum AnswerTarget { Workspace { feature: String }, Wiki { project: String, wiki: String, path: String } }`
  - `#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)] #[serde(tag = "state", rename_all = "snake_case")] pub enum QuestionsRead { LocalOnly, NotPublished, Page { title: String, page_path: String, text: String, version: String, answering_as: Option<String>, newer_on_wiki: bool } }`
- Produces (`target.rs`):
  - `pub struct Resolved { pub w: WikiRef, pub feature_path: String, pub title: String, pub local_only: bool, pub recorded: Option<String> }` (`recorded`: the registry's version of `questions-and-answers.md`, workspace only)
  - `pub fn questions_path(feature_path: &str) -> String` = `page_path(feature_path, ANALYSIS.parent, Some(ANALYSIS.pages[1].1))`
  - `pub async fn resolve(c: &AdoClient, work_root: &Path, org: &str, target: &AnswerTarget) -> Result<Resolved, String>`
  - `pub(crate) fn wiki_failure(e: &AdoError, fallback: &str) -> String`
  - `pub const NO_FEATURE_PAGE: &str = "That feature page was not found on the wiki.";`
  - `pub const NO_QUESTIONS_PAGE: &str = "This feature has no Questions and answers page under Test Analysis on the wiki yet.";`
  - `pub const NO_VERSION: &str = "The questions page was read without its version, so answers cannot be saved to it. Try again. Settings → Logs has the details.";`
  - `pub const READ_FAILED: &str = "The questions could not be read. Settings → Logs has the details.";`
- Produces (`read.rs`): `pub async fn read_questions(c: &AdoClient, work_root: &Path, org: &str, target: &AnswerTarget, answering_as: Option<String>) -> Result<QuestionsRead, String>`

- [ ] **Step 1: Write the failing tests** (wiremock, `AdoClient::with_base_url("t".into(), s.uri())`, pages route `/org/HRM/_apis/wiki/wikis/HRM.wiki/pages`; the workspace is a temp root with a `feature` folder and a registry saved by `save`, organization `https://dev.azure.com/org`, project `HRM`, wiki `HRM.wiki`, feature path `/Feature`)

```rust
const QA: &str = "/Feature/Test Analysis/Questions and answers";

#[tokio::test]
async fn a_workspace_reads_the_page_its_registry_names() {
    // GET pages?path=QA&includeContent=true -> 200, ETag "\"v2\"", content PAGE.
    // The registry records questions-and-answers.md at "\"v1\"".
    let r = read_questions(&c, root, "org", &AnswerTarget::Workspace { feature: "feature".into() }, Some("Avin Alwis".into())).await.unwrap();
    assert_eq!(r, QuestionsRead::Page { title: "Feature".into(), page_path: QA.into(), text: PAGE.into(),
        version: "\"v2\"".into(), answering_as: Some("Avin Alwis".into()), newer_on_wiki: true });
}

#[tokio::test]
async fn the_same_version_as_the_registry_is_not_newer() { /* recorded "\"v2\"" -> newer_on_wiki false; no record -> false */ }

#[tokio::test]
async fn a_local_only_workspace_reads_nothing() {
    // reg.local_only = true -> Ok(QuestionsRead::LocalOnly), s.received_requests() is empty.
}

#[tokio::test]
async fn a_workspace_with_no_questions_page_on_the_wiki_is_not_published() { /* GET QA -> 404; GET "/" not needed -> NotPublished */ }

#[tokio::test]
async fn another_organizations_workspace_is_refused() {
    // read with org "other" -> Err(OTHER_ORG.to_string()), no request.
}

#[tokio::test]
async fn a_picked_feature_page_reads_its_questions_child() {
    // GET pages?path=/Feature&includeContent=false -> 200 {"path":"/Feature"}; GET QA with content -> PAGE, "\"v7\"".
    let t = AnswerTarget::Wiki { project: "HRM".into(), wiki: "HRM.wiki".into(), path: "/Feature".into() };
    // -> Page { title "Feature", page_path QA, version "\"v7\"", newer_on_wiki false, .. }
}

#[tokio::test]
async fn picking_the_questions_page_itself_finds_its_feature() {
    // path QA: GET pages?path=QA&includeContent=false -> 200 {"path": QA}; then QA with content -> Page with page_path QA, title "Feature".
    // Same for "/Feature/Test Analysis".
}

#[tokio::test]
async fn a_picked_page_with_no_questions_child_is_refused() { /* QA -> 404 -> Err(NO_QUESTIONS_PAGE) */ }

#[tokio::test]
async fn a_picked_page_that_is_not_there_is_refused() {
    // every page GET -> 404 except "/" -> 200: Err(NO_FEATURE_PAGE); the sentence names no path.
}

#[tokio::test]
async fn a_page_read_without_a_version_is_refused() { /* QA 200 with no ETag -> Err(NO_VERSION) */ }
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cd src-tauri && cargo test --test suite skill_answers_read::`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `resolve`, `wiki_failure` and `read_questions`**

`resolve`, Workspace: `open_in(work_root, feature, Some(org))` inside `blocking` (an error's sentence is returned as it is); `w` is `{ org, reg.wiki.project, reg.wiki.wiki }`; `feature_path = normalize_path(&reg.wiki.feature_path)`; `local_only = reg.local_only`; `recorded` from `reg.stages.analysis.pages[ANALYSIS.pages[1].0].version`. Any path the webview might hold is never consulted. Wiki: `find_feature_page(c, &w, path, true)`; a failure with code 404 becomes `NO_FEATURE_PAGE`, any other keeps its sentence. Then from the found page's normalised path, drop the last two segments when they are `Test Analysis` / `Questions and answers`, or the last one when it is `Test Analysis` (case-insensitive); if nothing is left (`/`), `NO_FEATURE_PAGE`. `title = leaf(feature_path)`.

`wiki_failure`: `Network(s)` → `s`; `Unauthorized`, `Forbidden`, `RateLimited` → `ado_text(e).1`; anything else is logged with `crate::applog::warn` and gives `fallback`.

`read_questions`: resolve; local only → `LocalOnly` before any page request; read `questions_path` with content; not there → `NotPublished` for a workspace, `Err(NO_QUESTIONS_PAGE)` for a wiki pick; no version → `Err(NO_VERSION)`; text with `\r\n` → `\n`; `newer_on_wiki = recorded.is_some() && recorded != version`. Read failures go through `wiki_failure(e, READ_FAILED)`.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cd src-tauri && cargo test --test suite skill_answers_read:: skill_setup::`
Expected: PASS (setup unaffected by the visibility change).

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/skills/answers src-tauri/src/skills/workspace/setup_read.rs src-tauri/tests/suite/skill_answers_read.rs src-tauri/tests/suite/main.rs
git commit -F - <<'EOF'
feat(v2): read a feature's published questions page for answering

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 4: Preview and save the answers [Rust]

**Files:**
- Create: `src-tauri/src/skills/answers/save.rs` (+ mod line)
- Modify: `src-tauri/src/skills/answers/view.rs` (add `AnswersRequest`, `AnswersPreview`, `AnswersSaved`)
- Test: `src-tauri/tests/suite/skill_answers_save.rs` (+ mod line)

**Interfaces:**
- Consumes: `target::{resolve, questions_path, wiki_failure, NO_QUESTIONS_PAGE, NO_VERSION}` (Task 3), `fill::fill_answers` (Task 1), `workspace::registry::text_sha`, `AdoClient::put_wiki_page`, `WikiWriteError`.
- Produces (`view.rs`):
  - `#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)] pub struct AnswersRequest { pub version: String, pub answers: Vec<AnswerInput>, pub role: AnswerRole }`
  - `#[serde(tag = "state", rename_all = "snake_case")] pub enum AnswersPreview { Ready { page_path: String, old_text: String, new_text: String, shown: String }, Changed }` (Serialize, specta)
  - `#[serde(tag = "state", rename_all = "snake_case")] pub enum AnswersSaved { Saved, Changed }` (Serialize, specta)
- Produces (`save.rs`):
  - `pub struct Signer { pub name: String, pub date: String }` (Rust only, never specta)
  - `pub async fn preview_answers(c: &AdoClient, work_root: &Path, org: &str, target: &AnswerTarget, req: &AnswersRequest, signer: &Signer) -> Result<AnswersPreview, String>`
  - `pub async fn save_answers(c: &AdoClient, work_root: &Path, org: &str, target: &AnswerTarget, req: &AnswersRequest, shown: &str, signer: &Signer) -> Result<AnswersSaved, String>`
  - `pub const LOCAL_ONLY_SAVE: &str = "The analysis is local only, so nothing is saved to the wiki.";`
  - `pub const SHOWN_MOVED: &str = "The answers changed since they were shown. Look at the changes again, then save.";`
  - `pub const SAVE_FAILED: &str = "The answers could not be saved. Settings → Logs has the details.";`
  - `pub const FORBIDDEN_WRITE: &str = "Your account is not allowed to change that wiki page.";`

- [ ] **Step 1: Write the failing tests** (same mock wiki and workspace helpers as Task 3; `req = AnswersRequest { version: "\"v1\"".into(), answers: the_two(), role: AnswerRole::Ba }`, `signer = Signer { name: "Avin Alwis".into(), date: "2026-12-10".into() }`)

```rust
#[tokio::test]
async fn the_preview_shows_the_page_before_and_after() {
    // GET QA -> PAGE, ETag "\"v1\"".
    let p = preview_answers(&c, root, "org", &ws(), &req, &signer).await.unwrap();
    assert_eq!(p, AnswersPreview::Ready { page_path: QA.into(), old_text: PAGE.into(), new_text: FILLED.into(), shown: text_sha(FILLED) });
    assert!(no_put(&s).await);
}

#[tokio::test]
async fn a_page_that_moved_before_the_preview_is_changed() { /* GET -> "\"v2\"" -> Ok(AnswersPreview::Changed), no PUT */ }

#[tokio::test]
async fn the_save_writes_with_the_version_read() {
    // GET QA -> PAGE, "\"v1\""; PUT pages?path=QA with header If-Match "\"v1\"" and body {"content": FILLED}
    // -> 200 ETag "\"v2\"", .expect(1).
    assert_eq!(save_answers(&c, root, "org", &ws(), &req, &text_sha(FILLED), &signer).await, Ok(AnswersSaved::Saved));
    // The workspace is untouched: the registry file and test-analysis/questions-and-answers.md have the same bytes as before.
}

#[tokio::test]
async fn a_refused_version_on_write_is_changed() { /* PUT -> 412 -> Ok(AnswersSaved::Changed) */ }

#[tokio::test]
async fn a_page_that_moved_before_the_save_writes_nothing() { /* GET -> "\"v2\"" -> Ok(Changed), PUT .expect(0) */ }

#[tokio::test]
async fn answers_that_differ_from_what_was_shown_are_refused() {
    // shown = text_sha(PAGE) -> Err(SHOWN_MOVED), PUT .expect(0).
}

#[tokio::test]
async fn a_local_only_workspace_saves_nothing() { /* -> Err(LOCAL_ONLY_SAVE); received_requests empty; same for preview */ }

#[tokio::test]
async fn write_failures_are_house_sentences() {
    // PUT 403 -> Err(FORBIDDEN_WRITE); PUT 500 -> Err(SAVE_FAILED). Neither sentence contains "http".
}

#[tokio::test]
async fn a_picked_feature_writes_only_its_questions_page() {
    // Wiki target "/Feature": every PUT the server received has path() ending "/pages" and query path == QA, exactly one PUT.
}

#[tokio::test]
async fn a_refusal_from_the_text_writes_nothing() {
    // req.answers = [a(3, "x", None)] -> Err(not_open(3)); no PUT.
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cd src-tauri && cargo test --test suite skill_answers_save::`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `preview_answers` and `save_answers`**

Both share one private step: resolve; local only → `Err(LOCAL_ONLY_SAVE)` before any request; read `questions_path` with content (not there → `NO_QUESTIONS_PAGE`, no version → `NO_VERSION`, failure → `wiki_failure(e, SAVE_FAILED)`); a version other than `req.version` → `Changed`; `old` = content with `\r\n`→`\n`; `new = fill_answers(&old, &req.answers, &signer.name, req.role, &signer.date)?`. The preview returns `Ready` with `shown = text_sha(&new)`. The save refuses `text_sha(&new) != shown` with `SHOWN_MOVED`, then `c.put_wiki_page(&r.w, &r.feature_path, &path, &new, Some(&req.version))`: `Ok` → `Saved` (log `skills: answers saved for {n} question(s)` with `applog::info`, never the answer text); `WikiWriteError::Changed` → `Changed`; `Refused(s)` → `Err(s)`; `Ado(Forbidden)` → `FORBIDDEN_WRITE`; any other `Ado(e)` → `wiki_failure(&e, SAVE_FAILED)`. Nothing here touches the workspace folder.

- [ ] **Step 4: Run the tests, then the PUT gate**

Run: `cd src-tauri && cargo test --test suite skill_answers_save:: ado_put::`
Expected: PASS, including `only_wiki_write_sends_put`.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/skills/answers src-tauri/tests/suite/skill_answers_save.rs src-tauri/tests/suite/main.rs
git commit -F - <<'EOF'
feat(v2): preview and save answers on the questions page with If-Match

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 5: The three commands and the bindings [Rust]

**Files:**
- Create: `src-tauri/src/commands/skill_answers.rs`
- Modify: `src-tauri/src/commands/mod.rs` (`pub mod skill_answers;` after `skill_ask`), `src-tauri/src/lib.rs` (add `skill_answers` to the `use commands::{...}` list in `specta_builder`, and the three commands after `skill_workspace::skill_workspace_picture`)
- Regenerate: `src/bindings.ts`
- Test: `src-tauri/tests/suite/skill_answers_commands.rs` (+ mod line)

**Interfaces:**
- Consumes: Tasks 3 and 4; `crate::state::get_fresh_token`, `crate::skills::runtime::work_root`, `AdoClient::connected_user_cached`, `signer::{signer_name, NO_NAME}`, `workspace::common::today`.
- Produces (TypeScript, generated):
  - `commands.skillQuestionsRead(organization: string, target: AnswerTarget): Promise<Result<QuestionsRead, string>>`
  - `commands.skillAnswersPreview(organization: string, target: AnswerTarget, request: AnswersRequest): Promise<Result<AnswersPreview, string>>`
  - `commands.skillAnswersSave(organization: string, target: AnswerTarget, request: AnswersRequest, shown: string): Promise<Result<AnswersSaved, string>>`
  - types `AnswerTarget = { kind: "workspace"; feature: string } | { kind: "wiki"; project: string; wiki: string; path: string }`, `AnswerRole = "ba" | "solution_engineer"`, `AnswerInput`, `AnswersRequest`, `QuestionsRead` (`state: "local_only" | "not_published" | "page"`), `AnswersPreview` (`state: "ready" | "changed"`), `AnswersSaved` (`state: "saved" | "changed"`).

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn every_answers_command_starts_with_the_experimental_check() {
    // As skill_workspace_commands.rs does for its file: src/commands/skill_answers.rs has 3 #[tauri::command],
    // and the body of each `pub async fn` starts with "crate::experimental::require()?;".
}

#[test]
fn no_assistant_route_reaches_the_answers() {
    // Walk src/ai_bridge/, src/mcp/, src/mcp_relay.rs, src/mcp_session.rs: no file text contains
    // "skills::answers", "save_answers" or "preview_answers".
}

#[test]
fn the_answers_module_writes_only_through_wiki_write() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/skills/answers/save.rs")).unwrap();
    assert_eq!(src.matches(".put_wiki_page(").count(), 1);
    assert!(!src.contains("put_wiki_attachment") && !src.contains("post_work_item_comment"));
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cd src-tauri && cargo test --test suite skill_answers_commands::`
Expected: FAIL (the commands file does not exist).

- [ ] **Step 3: Implement the commands in `commands/skill_answers.rs`**

```rust
#[tauri::command] #[specta::specta]
pub async fn skill_questions_read(app: tauri::AppHandle, organization: String, target: AnswerTarget) -> Result<QuestionsRead, String>;
#[tauri::command] #[specta::specta]
pub async fn skill_answers_preview(app: tauri::AppHandle, organization: String, target: AnswerTarget, request: AnswersRequest) -> Result<AnswersPreview, String>;
#[tauri::command] #[specta::specta]
pub async fn skill_answers_save(app: tauri::AppHandle, organization: String, target: AnswerTarget, request: AnswersRequest, shown: String) -> Result<AnswersSaved, String>;
```

Each: `crate::experimental::require()?;`, then `work_root()`, then the token (`get_fresh_token`, an error mapped with `ado_text(&e).1` as `skill_upload` does) and `AdoClient::new(token)`. A private `async fn signed_name(c: &AdoClient, org: &str) -> Option<String>` is `c.connected_user_cached(org)` → `signer_name(&u.display_name)`, logging a failed read. The read passes it as `answering_as`; preview and save need it (`None` → `Err(NO_NAME)`) and build `Signer { name, date: today() }`. Module doc: the screen's commands over the answers; the name and date come from Rust; every one refuses while Experimental is off.

- [ ] **Step 4: Regenerate the bindings and run the tests**

Run: `cd src-tauri && cargo test --test bindings`
Expected: PASS; `src/bindings.ts` now has `skillQuestionsRead`, `skillAnswersPreview`, `skillAnswersSave` and `export type AnswerTarget`.

Run: `cd src-tauri && cargo test --test suite skill_answers_commands:: ado_put:: skill_gating::`
Expected: PASS.

Run (repo root): `npx tsc --noEmit`
Expected: no errors.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/commands/skill_answers.rs src-tauri/src/commands/mod.rs src-tauri/src/lib.rs src/bindings.ts src-tauri/tests/suite/skill_answers_commands.rs src-tauri/tests/suite/main.rs
git commit -F - <<'EOF'
feat(v2): skill_questions_read, skill_answers_preview and skill_answers_save, Experimental only

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 6: The webview parser and the remembered role [webview-only, no Rust dependency]

**Files:**
- Create: `src/screens/TestCaseGenerator/questions.ts`, `src/lib/answerRole.ts`
- Test: `tests/screens/TestCaseGenerator/questions.test.ts`, `tests/lib/answerRole.test.ts`

**Interfaces:**
- Produces (`questions.ts`):
  - `export type QuestionTable = { header: string[]; rows: string[][] };`
  - `export type QuestionItem = { q: number; question: string; section: "ba" | "se"; forWhom: string; status: string; raised: string; onDiagram: string; sources: { source: string; says: string }[]; tables: QuestionTable[]; answer: string; answeredBy: string; answeredOn: string; documentUpdated: string; answered: boolean };`
  - `export function readQuestions(md: string): QuestionItem[]` (never throws)
  - `export type WhoFilter = "all" | "ba" | "se"; export type StateFilter = "open" | "answered";`
  - `export function visibleCards(items: QuestionItem[], who: WhoFilter, state: StateFilter): QuestionItem[]`
- Produces (`answerRole.ts`):
  - `export const ANSWER_ROLE_KEY = "tcm-v2-answer-role";`
  - `export type AnswerRoleChoice = "ba" | "solution_engineer";` (the same strings as the generated `AnswerRole`)
  - `export function answerRoleSnapshot(): AnswerRoleChoice | null`, `export function setAnswerRole(role: AnswerRoleChoice | null): void`, `export function useAnswerRole(): AnswerRoleChoice | null`

- [ ] **Step 1: Write the failing tests**

```ts
// questions.test.ts
const fx = (n: string) => readFileSync(resolve(__dirname, `../../../src-tauri/tests/fixtures/answers/${n}`), "utf8");
const PAGE = fx("questions-page.md");
const FILLED = fx("questions-page.filled.md");

test("cards come from the BA and Solution Engineer sections, never Closed", () => {
  const c = readQuestions(PAGE);
  expect(c.map((x) => [x.q, x.section])).toEqual([[1, "ba"], [2, "ba"], [4, "se"]]);
  expect(c[0]).toMatchObject({ question: "Do half days count against the balance?", forWhom: "BA", status: "Open",
    raised: "2026-12-01", onDiagram: "Apply for leave, step 2", tables: [], answer: "", answered: false });
  expect(c[0].sources).toEqual([
    { source: "UAC 1.2", says: "Leave is taken in whole days." },
    { source: "Solution 4.1", says: "The balance is stored in hours." },
  ]);
});

test("an edge case table and an earlier answer are read", () => {
  const q2 = readQuestions(PAGE)[1];
  expect(q2.sources).toEqual([]);
  expect(q2.tables).toEqual([{ header: ["No.", "Edge case", "UACs"], rows: [
    ["EC3", "A request that starts on a public holiday", "UAC 1.3"], ["EC4", "A request longer than the balance", "UAC 1.2"]] }]);
  expect(q2).toMatchObject({ answer: "Yes, both.\nEC3 only on weekdays.", answeredBy: "Kim Perera (BA)", answeredOn: "2026-12-05", answered: true });
});

test("what Rust writes reads back as typed", () => {
  const [q1, , q4] = readQuestions(FILLED);
  expect(q1).toMatchObject({ answer: "Half days count as 0.5.\n# Not a heading\nSee UAC 1.2.", answeredBy: "Avin Alwis (BA)",
    answeredOn: "2026-12-10", documentUpdated: "FRD 4", answered: true });
  expect(q4).toMatchObject({ answer: "Use the leave balance service.", documentUpdated: "", answered: true });
});

test("CRLF reads the same", () => expect(readQuestions(PAGE.replace(/\n/g, "\r\n"))).toEqual(readQuestions(PAGE)));
test("no open questions gives no cards", () => expect(readQuestions("## For the BA\n\nNo open questions.\n")).toEqual([]));
test("BA cards come first even when the page lists the Solution Engineer first", () => {
  const swapped = "## For the Solution Engineer\n\n### Q4. A?\n\nAnswer:\n\nAnswered by:\n\nAnswered on:\n\nDocument updated:\n\n## For the BA\n\n### Q1. B?\n\nAnswer:\n\nAnswered by:\n\nAnswered on:\n\nDocument updated:\n";
  expect(readQuestions(swapped).map((x) => x.q)).toEqual([1, 4]);
});
test("filters", () => {
  const c = readQuestions(PAGE);
  expect(visibleCards(c, "all", "open").map((x) => x.q)).toEqual([1, 4]);
  expect(visibleCards(c, "ba", "answered").map((x) => x.q)).toEqual([2]);
  expect(visibleCards(c, "se", "open").map((x) => x.q)).toEqual([4]);
  expect(visibleCards(readQuestions(FILLED), "all", "open")).toEqual([]);
});

// answerRole.test.ts
test("the role is remembered, and anything else reads as none", () => {
  expect(answerRoleSnapshot()).toBeNull();
  setAnswerRole("solution_engineer");
  expect(answerRoleSnapshot()).toBe("solution_engineer");
  localStorage.setItem(ANSWER_ROLE_KEY, "admin");
  expect(answerRoleSnapshot()).toBeNull();
  setAnswerRole(null);
  expect(localStorage.getItem(ANSWER_ROLE_KEY)).toBeNull();
});
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `npx vitest run tests/screens/TestCaseGenerator/questions.test.ts tests/lib/answerRole.test.ts`
Expected: FAIL (modules not found).

- [ ] **Step 3: Implement `readQuestions`, `visibleCards` and the role store**

`readQuestions` follows the Rust rules of Task 1 exactly: sections from `## ` headings (`For the BA`, `For the Solution Engineer`, `Closed`, case-insensitive), blocks from `^### Q(\d+)\. ` to the next line starting `##`, the four labels case-sensitive after leading whitespace, the answer's continuation lines trimmed, blanks skipped, one leading `\` removed before `#`, `|`, `>` or a label. Inside a block: the first table (header `For | Status | Raised | On the diagram`) gives the four fields from its first data row by position; a later table whose first header cell is `Source` gives `sources` from cells 0 and 1; any other table goes to `tables`. Cards only from the two open sections, BA cards first, each section in page order. `answered` is `answer !== ""`. `answeredBy`, `answeredOn`, `documentUpdated` are the trimmed text after their label. `visibleCards`: `who` matches `section` (`"all"` passes all), `state` `"answered"` keeps `answered`, `"open"` keeps the rest. `answerRole.ts` mirrors `src/lib/generatorFeature.ts` (listeners set, try/catch around storage), accepting only the two strings.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `npx vitest run tests/screens/TestCaseGenerator/questions.test.ts tests/lib/answerRole.test.ts`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/screens/TestCaseGenerator/questions.ts src/lib/answerRole.ts tests/screens/TestCaseGenerator/questions.test.ts tests/lib/answerRole.test.ts
git commit -F - <<'EOF'
feat(v2): read the questions page into answer cards in the webview

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 7: One question card [webview-only, after Task 6]

**Files:**
- Create: `src/screens/TestCaseGenerator/QuestionCard.tsx`
- Test: `tests/screens/TestCaseGenerator/QuestionCard.test.tsx`

**Interfaces:**
- Consumes: `QuestionItem` (Task 6), `Textarea`, `Input` from `src/components/ui/input`.
- Produces: `export type AnswerDraft = { answer: string; doc: string };` and `export default function QuestionCard({ item, draft, onDraft, disabled }: { item: QuestionItem; draft: AnswerDraft; onDraft: (d: AnswerDraft) => void; disabled: boolean })`.

- [ ] **Step 1: Write the failing tests**

```tsx
test("an open card shows the question, its fields, its sources and the two boxes", () => {
  // item = readQuestions(PAGE)[0]; draft { answer: "", doc: "" }
  const card = screen.getByRole("article", { name: "Q1. Do half days count against the balance?" });
  expect(within(card).getByText("For BA · Open · Raised 2026-12-01 · On the diagram: Apply for leave, step 2")).toBeInTheDocument();
  expect(within(card).getByText("Leave is taken in whole days.")).toBeInTheDocument();
  fireEvent.change(within(card).getByRole("textbox", { name: "Answer to Q1" }), { target: { value: "Yes" } });
  expect(onDraft).toHaveBeenLastCalledWith({ answer: "Yes", doc: "" });
  fireEvent.change(within(card).getByRole("textbox", { name: "Document updated for Q1" }), { target: { value: "FRD 4" } });
  expect(onDraft).toHaveBeenLastCalledWith({ answer: "", doc: "FRD 4" });
});

test("an answered card shows the current answer and who gave it", () => {
  // item = readQuestions(PAGE)[1]
  expect(screen.getByText("Current answer")).toBeInTheDocument();
  expect(screen.getByText("Answered by Kim Perera (BA) on 2026-12-05")).toBeInTheDocument();
  expect(screen.getByRole("table", { name: "Edge cases for Q2" })).toBeInTheDocument();
});

test("Document updated with no answer says what is missing", () => {
  // draft { answer: "", doc: "FRD 4" }
  expect(screen.getByText("Write an answer to save Document updated.")).toBeInTheDocument();
});

test("page text is drawn as text, never as markup", () => {
  // item with question '<img src=x onerror="alert(1)">' and a source saying '<b>bold</b>'
  expect(container.querySelector("img")).toBeNull();
  expect(container.querySelector("b")).toBeNull();
  expect(screen.getByText('<b>bold</b>')).toBeInTheDocument();
});
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `npx vitest run tests/screens/TestCaseGenerator/QuestionCard.test.tsx`
Expected: FAIL (module not found).

- [ ] **Step 3: Implement `QuestionCard`**

An `<article aria-label="Q{q}. {question}">` with `border border-border bg-surface rounded-md p-3`. The meta line joins `For {forWhom}`, `{status}`, `Raised {raised}`, `On the diagram: {onDiagram}` with ` · `, leaving out empty parts. Sources as a two-column list (source, what it says). Each other table as a `<table aria-label="Edge cases for Q{q}">` when its header contains `Edge case`, else `aria-label="Table for Q{q}"`. When `answered`: "Current answer" (text-muted), the answer with `whitespace-pre-wrap`, "Answered by {answeredBy} on {answeredOn}" and, when set, "Document updated: {documentUpdated}". Then `Textarea` labelled `Answer to Q{q}` and `Input` labelled `Document updated for Q{q}`, both `disabled` when `disabled`. The hint "Write an answer to save Document updated." (text-warning) shows when `draft.doc.trim() !== "" && draft.answer.trim() === ""`. Every page string goes in as a text node.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `npx vitest run tests/screens/TestCaseGenerator/QuestionCard.test.tsx tests/ui-consistency.test.ts`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/screens/TestCaseGenerator/QuestionCard.tsx tests/screens/TestCaseGenerator/QuestionCard.test.tsx
git commit -F - <<'EOF'
feat(v2): the answer card for one question

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 8: The answers panel, the confirm dialog and the save flow [webview-only, after Tasks 5-7]

**Files:**
- Create: `src/screens/TestCaseGenerator/AnswersPanel.tsx`, `src/screens/TestCaseGenerator/AnswersConfirm.tsx`
- Modify: `src/screens/TestCaseGenerator/queries.ts` (key, `answerTargetKey`, `useQuestions`), `src/lib/actionIcons.ts` (add `Save as IconSave,` under "Making and changing things", after `Check as IconConfirm`)
- Test: `tests/screens/TestCaseGenerator/AnswersPanel.test.tsx`

**Interfaces:**
- Consumes: generated `commands.skillQuestionsRead / skillAnswersPreview / skillAnswersSave` and types (Task 5); `readQuestions`, `visibleCards` (Task 6); `useAnswerRole`, `setAnswerRole` (Task 6); `QuestionCard`, `AnswerDraft` (Task 7); `WikiPageDiff` and `PublishPage` (existing); `CommandLine`, `commandLine` (existing); `Modal` (`src/components/ui/modal`); `Select`; `toast`; `unwrapStr`.
- Produces:
  - `generatorKeys.questions: (org: string, key: string) => ["skill-questions", org, key]` (not added to `WORKSPACE_READS`: one wiki read per opening, not per workspace change)
  - `export function answerTargetKey(t: AnswerTarget): string` → `workspace:{feature}` or `wiki:{project}|{wiki}|{path}`
  - `export function useQuestions(org: string, target: AnswerTarget): UseQueryResult<QuestionsRead, Error>` (`staleTime: 0`, `refetchOnWindowFocus: false`, enabled when `org`)
  - `export default function AnswersPanel({ org, target }: { org: string; target: AnswerTarget })`
  - `export default function AnswersConfirm({ preview, busy, error, onYes, onNo }: { preview: { page_path: string; old_text: string; new_text: string }; busy: boolean; error: string | null; onYes: () => void; onNo: () => void })`

Copy, exactly:

| Where | Text |
|---|---|
| Panel heading (h3) | `Waiting on an answer` |
| Local only | `The analysis is local only: its questions are not on the wiki, so there is nothing to answer here.` |
| Not published | `The questions are not on the wiki yet. They can be answered here once the analysis is published.` |
| Newer on the wiki (workspace only), then `CommandLine` with `commandLine("setup", { feature })` | `Answers were added on the wiki. Run setup to bring them down.` |
| No open card at all | `No questions are waiting on an answer.` |
| Filters show none | `No questions match these filters.` |
| Filter selects | `aria-label="For"`: All / BA / Solution Engineer; `aria-label="Show"`: Open / Answered (defaults All, Open) |
| Footer | `Answering as {name}`; role `Select aria-label="Role"`: `Choose your role` (value ""), `BA` ("ba"), `Solution Engineer` ("solution_engineer") |
| No name | `Your Azure DevOps account has no display name to sign the answers with, so answers cannot be saved.` |
| Save button | `Save answers` with `IconSave` |
| Changed notice | `The page changed on the wiki since it was opened. It has been read again, and your answers are kept.` |
| Saved toast | `Answers saved to the wiki.` |
| Dialog | title `Save these answers to the wiki?`; line `Page {page_path}` (path in `font-mono`); buttons `Yes, save to the wiki` (`IconConfirm`) and `No` (`IconCancel`) |

- [ ] **Step 1: Write the failing tests** (mockIPC as in `index.test.tsx`; `PAGE_READ = { state: "page", title: "Leave", page_path: "/HR/Leave/Test Analysis/Questions and answers", text: PAGE, version: "\"v1\"", answering_as: "Avin Alwis", newer_on_wiki: false }`; `setAnswerRole("ba")` in `beforeEach` except where stated; `localStorage.clear()` after each)

```tsx
test("open cards show by default, and the filters switch them", async () => { /* Q1 and Q4 articles; Show=Answered -> only Q2; For=Solution Engineer + Open -> only Q4 */ });

test("save previews, asks with the page named, then writes with what was shown", async () => {
  // preview -> { state: "ready", page_path, old_text: PAGE, new_text: FILLED, shown: "abc" }; save -> { state: "saved" }
  // type "Yes" in "Answer to Q1", click Save answers:
  //   skill_answers_preview called with { organization: "acme", target: { kind: "workspace", feature: "leave" },
  //   request: { version: "\"v1\"", answers: [{ q: 1, answer: "Yes", document_updated: null }], role: "ba" } }
  // dialog "Save these answers to the wiki?" shows "/HR/Leave/Test Analysis/Questions and answers" and the diff summary;
  // click "Yes, save to the wiki": skill_answers_save called with the same request and shown "abc";
  // toast "Answers saved to the wiki.", the dialog closes, skill_questions_read called a second time, the Answer box is empty.
});

test("a page that changed keeps the typed answers and reads again", async () => {
  // preview -> { state: "changed" }: the Changed notice shows, skill_questions_read called twice, "Answer to Q1" still holds "Yes".
  // Same when save -> { state: "changed" } after the dialog's yes: the dialog closes and the answer is kept.
});

test("a failed save keeps the typed answers and says why", async () => {
  // save throws "The answers could not be saved. Settings → Logs has the details." -> shown in the dialog, buttons enabled again,
  // after No the Answer box still holds "Yes".
});

test("save waits for an answer and a role, and for Document updated to have its answer", async () => {
  // setAnswerRole(null): Save disabled; choosing BA in the Role select enables it once an answer is typed and stores "ba";
  // a Document updated on Q4 with no answer there disables Save again.
});

test("with_no_name_save_is_unavailable", async () => {
  // answering_as: null -> the No name sentence shows and Save answers is disabled.
});

test("local only, not published and newer on the wiki say so", async () => {
  // { state: "local_only" } -> Local only sentence, no Save button; { state: "not_published" } -> its sentence;
  // newer_on_wiki true with a workspace target -> the Newer sentence and the setup line "/tcm:generate-test-cases setup --dir leave".
});

test("no open questions says so", async () => { /* text FILLED -> "No questions are waiting on an answer." */ });

test("a read error shows its sentence and Try again", async () => { /* read throws "The questions could not be read. Settings → Logs has the details." */ });
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `npx vitest run tests/screens/TestCaseGenerator/AnswersPanel.test.tsx`
Expected: FAIL (module not found).

- [ ] **Step 3: Implement `useQuestions`, `AnswersConfirm` and `AnswersPanel`**

Drafts live in `AnswersPanel` state as `Record<number, AnswerDraft>` keyed by question number, so a re-read never clears them; only a `saved` result clears the drafts it sent. The request's answers are the cards with a non-blank draft answer, in card order, `document_updated` the trimmed doc or `null`. Save is enabled when the read is a page, `answering_as` is set, a role is chosen, at least one draft answer is non-blank, no draft has a doc without an answer, and nothing is in flight. Preview `ready` opens `AnswersConfirm`; `changed` shows the Changed notice and refetches. The dialog's yes calls save with the preview's `shown`; `saved` → toast, clear sent drafts, close, invalidate the questions query; `changed` → close, notice, refetch; an error → the sentence in the dialog, buttons enabled. `AnswersConfirm` is a `Modal` labelled by its title that renders `WikiPageDiff` with `{ file: "", path: page_path, action: "update", newText: new_text, oldText: old_text, omitted: null, answersRemoved: [] }` (the `answersRemoved` field arrives in Task 10; until then leave it out if Task 10 has not landed). The role `Select` writes through `setAnswerRole`. The panel is keyed by the caller on `answerTargetKey(target)`.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `npx vitest run tests/screens/TestCaseGenerator/AnswersPanel.test.tsx tests/ui-consistency.test.ts`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/screens/TestCaseGenerator/AnswersPanel.tsx src/screens/TestCaseGenerator/AnswersConfirm.tsx src/screens/TestCaseGenerator/queries.ts src/lib/actionIcons.ts tests/screens/TestCaseGenerator/AnswersPanel.test.tsx
git commit -F - <<'EOF'
feat(v2): the Waiting on an answer panel with a diff before every save

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 9: Answer-only mode and the Analysis tab [webview-only, after Task 8]

**Files:**
- Modify: `src/screens/TestCaseGenerator/index.tsx`, `src/screens/TestCaseGenerator/FeaturePicker.tsx`, `src/screens/TestCaseGenerator/questions.ts` (add `AnswerPage`, `wikiTarget`)
- Test: `tests/screens/TestCaseGenerator/index.test.tsx` (update the not-installed test and the mocks; add the new tests), `tests/screens/TestCaseGenerator/FeaturePicker.test.tsx`

**Interfaces:**
- Consumes: `AnswersPanel`, `answerTargetKey` (Task 8); `WikiHit` from the bindings.
- Produces:
  - `export type AnswerPage = { project: string; wiki: string; path: string; title: string };` and `export function wikiTarget(p: AnswerPage): AnswerTarget` in `questions.ts`
  - `FeaturePicker` new optional props: `canSetUp?: boolean` (default `true`) and `onAnswer?: (page: AnswerPage) => void`.

Behaviour:
- **Skill not installed** (`installed.data === false`): the screen is no longer replaced. It shows the asks, then `FeaturePicker` with `workspaces={[]}`, `canSetUp={false}` and `onAnswer`, then one row: `<p className="text-sm text-muted">The test case generation skill is not installed.</p>` and an outline `sm` **Open Settings** button (`IconSettings`). After a pick: a section `aria-label="Questions for {title}"` with heading `Questions for {title}` and `<AnswersPanel key={answerTargetKey(t)} org target={wikiTarget(page)} />`. No stage table, no tabs.
- **`canSetUp={false}`**: picking a hit calls `onAnswer({ project: hit.project, wiki: hit.wiki_name, path: hit.path, title: stripMd(hit.file_name) })` at once; the Local only checkbox and the setup line are not shown.
- **`canSetUp` and `onAnswer` given**: under the setup line, an outline `sm` button **Answer its questions** (`IconGoTo`) calls `onAnswer` with the picked hit.
- **Skill installed**: while an answer page is picked, the questions section (as above, plus a **Close** button with `IconCancel` that clears it) replaces the stage table and tabs. Choosing a workspace in the Feature combobox clears it too.
- **Analysis tab** (workspace): `<AnswersPanel key={"ws:" + feature} org target={{ kind: "workspace", feature }} />` above the existing `AnalysisPanel`, in a `space-y-5` wrapper.

- [ ] **Step 1: Write the failing tests**

```tsx
// index.test.tsx: add skill_questions_read: { state: "not_published" } to the answers of the existing workspace tests.
const HIT = { file_name: "Leave.md", path: "/HR/Leave", wiki_name: "HR.wiki", wiki_id: "w", project: "HR", highlights: "" };

test("with the skill not installed it offers the search and a quiet line to Settings", async () => {
  const props = renderScreen({ skills_list_installed: [], skill_ask_pending: null });
  expect(await screen.findByText("The test case generation skill is not installed.")).toBeInTheDocument();
  expect(screen.getByRole("searchbox", { name: "Find the feature's wiki page" })).toBeInTheDocument(); // use the role SearchInput renders
  fireEvent.click(screen.getByRole("button", { name: "Open Settings" }));
  expect(props.onOpenSettings).toHaveBeenCalledTimes(1);
  expect(screen.queryByRole("table", { name: "Stages" })).toBeNull();
});

test("answer-only: picking a page opens only its questions", async () => {
  // search_wiki_pages -> [HIT]; skill_questions_read -> PAGE_READ (as in Task 8)
  // type "Leave", click the hit: region "Questions for Leave" with article "Q1. Do half days count against the balance?";
  // skill_questions_read called with target { kind: "wiki", project: "HR", wiki: "HR.wiki", path: "/HR/Leave" };
  // no tab "Documents", no setup line.
});

test("with workspaces, Answer its questions opens the page in place of the workspace, and Close comes back", async () => {
  // ONE workspace + STATUS; "Set up another feature", pick HIT, the setup line shows, click "Answer its questions":
  // the Stages table is gone, "Questions for Leave" shows; click Close: the Stages table is back.
});

test("the Analysis tab shows the panel for the workspace", async () => {
  // click tab Analysis: heading "Waiting on an answer"; skill_questions_read called with target { kind: "workspace", feature: "leave" }.
});

// FeaturePicker.test.tsx
test("without set up, a pick goes straight to answering", async () => { /* canSetUp={false}, onAnswer spy called with { project: "HR", wiki: "HR.wiki", path: "/HR/Leave", title: "Leave" }; no "Local only" checkbox */ });
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `npx vitest run tests/screens/TestCaseGenerator/index.test.tsx tests/screens/TestCaseGenerator/FeaturePicker.test.tsx`
Expected: FAIL on the new tests.

- [ ] **Step 3: Implement the changes in `FeaturePicker.tsx`, `index.tsx` and `questions.ts`**

The answer page is `useState<AnswerPage | null>` in `index.tsx`; it is not persisted. `useWorkspaces` stays called (hooks order) but its result is unused while the skill is not installed.

- [ ] **Step 4: Run the screen suite**

Run: `npx vitest run tests/screens/TestCaseGenerator tests/ui-consistency.test.ts`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/screens/TestCaseGenerator/index.tsx src/screens/TestCaseGenerator/FeaturePicker.tsx src/screens/TestCaseGenerator/questions.ts tests/screens/TestCaseGenerator/index.test.tsx tests/screens/TestCaseGenerator/FeaturePicker.test.tsx
git commit -F - <<'EOF'
feat(v2): answer the questions with no skill or workspace, and from the Analysis tab

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 10: The publish warning in the webview [webview-only, after Task 2]

**Files:**
- Modify: `src/screens/TestCaseGenerator/model.ts` (`PublishPage`, `readPublishPlan`), `src/screens/TestCaseGenerator/PublishConfirm.tsx`
- Test: `tests/screens/TestCaseGenerator/model.test.ts`, `tests/screens/TestCaseGenerator/AskPanels.test.tsx`, and the `page()` helper in `tests/screens/TestCaseGenerator/WikiPageDiff.test.tsx` (add `answersRemoved: []`)

**Interfaces:**
- Consumes: the dry run key `answers_removed` (Task 2).
- Produces: `PublishPage.answersRemoved: string[]`.

- [ ] **Step 1: Write the failing tests**

```ts
// model.test.ts
test("a page's removed answers are read, and a bad shape fails closed", () => {
  const page = { file: "test-analysis/questions-and-answers.md", path: "/F/Test Analysis/Questions and answers", action: "update", new_text: "a", old_text: "b" };
  expect(readPublishPlan({ ...DRY, pages: [{ ...page, answers_removed: ["Q1", "Q4"] }] })!.pages[0].answersRemoved).toEqual(["Q1", "Q4"]);
  expect(readPublishPlan({ ...DRY, pages: [page] })!.pages[0].answersRemoved).toEqual([]);
  expect(readPublishPlan({ ...DRY, pages: [{ ...page, answers_removed: "Q1" }] })).toBeNull();
  expect(readPublishPlan({ ...DRY, pages: [{ ...page, answers_removed: [1] }] })).toBeNull();
});
```

```tsx
// AskPanels.test.tsx
test("a publish that removes answers given on the wiki says so above that page's changes", async () => {
  // publish ask whose payload has the questions page with answers_removed ["Q1", "Q4"]:
  const section = screen.getByRole("region", { name: "Changes to /F/Test Analysis/Questions and answers" });
  expect(within(section).getByText("This removes answers given on the wiki: Q1, Q4.")).toBeInTheDocument();
  // the Yes button is still there: the yes stays the person's
});
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `npx vitest run tests/screens/TestCaseGenerator/model.test.ts tests/screens/TestCaseGenerator/AskPanels.test.tsx`
Expected: FAIL.

- [ ] **Step 3: Implement**

`readPublishPlan`: `answers_removed` absent or `null` → `[]`; an array of strings → it; anything else → return `null`. `PublishConfirm`: inside each page's section, above `WikiPageDiff`, when `page.answersRemoved.length > 0`, `<p className="text-sm text-warning">This removes answers given on the wiki: {list joined with ", "}.</p>`. If Task 8 left `answersRemoved` out of `AnswersConfirm`'s page, add `answersRemoved: []` there now.

- [ ] **Step 4: Run the screen suite and the typecheck**

Run: `npx vitest run tests/screens/TestCaseGenerator tests/ui-consistency.test.ts`
Expected: PASS.

Run: `npx tsc --noEmit`
Expected: no errors.

- [ ] **Step 5: Commit**

```bash
git add src/screens/TestCaseGenerator/model.ts src/screens/TestCaseGenerator/PublishConfirm.tsx src/screens/TestCaseGenerator/AnswersConfirm.tsx tests/screens/TestCaseGenerator
git commit -F - <<'EOF'
feat(v2): the publish confirm warns when it would remove answers given on the wiki

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

## Branch finish

- [ ] **Run the whole suites, one at a time**

Run, one after the other, waiting for each:
`cd src-tauri && cargo test --tests` (expected: PASS; the `#[ignore]` tests stay ignored),
`npx tsc --noEmit` (expected: no errors),
`npm test` (expected: PASS; one `App.test.tsx` failure that passes on a re-run is its documented flake),
`npm run build` (expected: success),
`cd src-tauri && cargo test --test bindings` then `git status --short src/bindings.ts` (expected: no change).

- [ ] **Update `docs/backlog.html`**

Add a `<p class="done">` paragraph for the round: "Built {date}: answering the test analysis questions in TCM (Experimental). A Waiting on an answer panel in the Test Case Generator writes only the four answer lines on the published Questions and answers page, with the signed-in name and today's date, behind a diff and a yes, refused when the page changed; it opens with no skill or workspace from the feature search; the Analysis tab notes answers added on the wiki; a publish names any answers it would remove. Hand checks owed on a real feature: a BA with no workspace saves an answer; a save after someone else changed the page is refused with the answers kept; setup then the analysis update run picks the answer up; the publish warning after a keep-local conflict; the display name on a guest (MSA) account."

- [ ] **Commit**

```bash
git add docs/backlog.html
git commit -F - <<'EOF'
docs(v2): backlog entry for answering the analysis questions in TCM

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```
