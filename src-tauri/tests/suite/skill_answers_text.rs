use v2_lib::skills::answers::blocks::{answer_text, question_blocks, Section};
use v2_lib::skills::answers::fill::{
    answered_twice, fill_answers, no_answer_lines, not_open, same_number, too_long, EMPTY_ANSWER,
    MAX_ANSWER_CHARS, NOTHING_TO_SAVE,
};
use v2_lib::skills::answers::signer::signer_name;
use v2_lib::skills::answers::view::{AnswerInput, AnswerRole};

const PAGE: &str = include_str!("../fixtures/answers/questions-page.md");
const FILLED: &str = include_str!("../fixtures/answers/questions-page.filled.md");

fn a(q: u32, answer: &str, doc: Option<&str>) -> AnswerInput {
    AnswerInput { q, answer: answer.into(), document_updated: doc.map(Into::into) }
}
fn fill(page: &str, answers: &[AnswerInput]) -> Result<String, String> {
    fill_answers(page, answers, "Avin Alwis", AnswerRole::Ba, "2026-12-10")
}
fn the_two() -> Vec<AnswerInput> {
    vec![
        a(1, "Half days count as 0.5.\n\n# Not a heading\nSee UAC 1.2.", Some("FRD 4")),
        a(4, "Use the leave balance service.", None),
    ]
}

#[test]
fn blocks_are_found_by_section_in_page_order() {
    let lines: Vec<&str> = PAGE.lines().collect();
    let b = question_blocks(&lines);
    assert_eq!(
        b.iter().map(|x| (x.q, x.section)).collect::<Vec<_>>(),
        vec![(1, Section::Ba), (2, Section::Ba), (4, Section::SolutionEngineer), (3, Section::Closed)]
    );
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
    let typed = r"Yes
| not a table
> not a quote
Answered by: someone
## not a heading
\# already escaped
\\two";
    let out = fill(PAGE, &[a(1, typed, None)]).unwrap();
    for l in [
        r"\| not a table  ",
        r"\> not a quote  ",
        r"\Answered by: someone  ",
        r"\## not a heading  ",
        r"\\# already escaped  ",
        r"\\\two",
    ] {
        assert!(out.lines().any(|x| x == l), "missing {l:?}");
    }
    let lines: Vec<&str> = out.lines().collect();
    let b = question_blocks(&lines);
    assert_eq!(
        b.iter().map(|x| (x.q, x.section)).collect::<Vec<_>>(),
        vec![(1, Section::Ba), (2, Section::Ba), (4, Section::SolutionEngineer), (3, Section::Closed)]
    );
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
    assert_eq!(fill(PAGE, &[a(1, "\u{7}", None)]), Err(EMPTY_ANSWER.to_string()));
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
