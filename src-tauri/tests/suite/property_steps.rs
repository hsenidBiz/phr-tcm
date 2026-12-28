//! Steps on their way to Azure DevOps and back, on generated steps: nothing
//! typed is lost, and a save touches only what was edited. The examples are
//! in `steps_xml` and `case_markdown`.

use crate::property::{config, damaged};
use proptest::prelude::*;
use proptest::sample::select;
use std::collections::HashSet;
use v2_lib::steps_xml::{
    build_steps_xml, merge_steps_xml, parse_step_ids, parse_step_types, parse_steps_xml, step_type, steps_unchanged, Step,
};

/// A word of a real test step: a query, a placeholder, a quote, an accent.
fn word() -> impl Strategy<Value = String> {
    prop_oneof![
        4 => "[A-Za-z][a-z0-9]{0,6}",
        1 => "[A-Za-z]{1,4}[.,:;!?%]",
        1 => select(&[
            "<cycleId>", "<next stage>", "COUNT(*)", "a < b", "x > 5", "R&D", "it's", "\"Save\"", "=", "C:/x/y.txt",
            "first_name", "é", "日本語", "🙂", "(optional)", "50%", "#12", "/",
        ][..]).prop_map(str::to_string),
    ]
}

/// Lines of words that Markdown reads as exactly those words. At most one
/// `COUNT(*)` in a text: two are emphasis (`two_count_stars_from_ado_are_...`
/// in `case_markdown`), on neighbouring lines as well.
fn plain_text() -> impl Strategy<Value = String> {
    let line = ("[A-Z][a-z]{1,5}", proptest::collection::vec(word(), 0..6));
    proptest::collection::vec(line, 1..4).prop_map(|lines| {
        let mut starred = false;
        let lines = lines.into_iter().map(|(first, rest)| {
            rest.into_iter().filter(|w| !w.contains('*') || !std::mem::replace(&mut starred, true)).fold(first, |l, w| format!("{l} {w}"))
        });
        lines.collect::<Vec<_>>().join("\n")
    })
}

/// Text with Markdown and markup in it, whole or broken.
fn any_text() -> impl Strategy<Value = String> {
    let piece = prop_oneof![
        3 => word(),
        2 => select(&[
            "**", "*", "_", "`", "\n", "\n\n", "- ", "1. ", "# ", "> ", "[", "](x)", "\\", "&lt;", "&amp;", "&nbsp;",
            "<b>", "</b>", "<u>", "</u>", "<br>", "<p", "]]>", "```", "~~", "  ", "|",
        ][..]).prop_map(str::to_string),
    ];
    proptest::collection::vec((piece, any::<bool>()), 0..10)
        .prop_map(|v| v.into_iter().map(|(p, space)| if space { p + " " } else { p }).collect())
}

fn local(action: String, expected: String) -> Step {
    Step { action, expected, ..Default::default() }
}

fn steps(text: BoxedStrategy<String>) -> impl Strategy<Value = Vec<Step>> {
    let expected = prop_oneof![Just(String::new()), text.clone()];
    let one = prop_oneof![
        5 => (text, expected).prop_map(|(a, e)| local(a, e)),
        1 => (1..5i32).prop_map(|id| Step { shared: Some(id), ..Default::default() }),
    ];
    proptest::collection::vec(one, 1..7)
}

/// Each `<step>` and `<compref>` of a document this module's builder wrote.
fn nodes(xml: &str) -> Vec<&str> {
    let body = &xml[xml.find('>').unwrap() + 1..xml.rfind("</steps>").unwrap()];
    let mut starts: Vec<usize> = body.match_indices("<step ").chain(body.match_indices("<compref ")).map(|(i, _)| i).collect();
    starts.sort_unstable();
    starts.iter().enumerate().map(|(k, &s)| &body[s..starts.get(k + 1).copied().unwrap_or(body.len())]).collect()
}

/// One edit a person makes to a list of steps.
#[derive(Debug, Clone)]
enum Edit {
    Remove(prop::sample::Index),
    Insert(prop::sample::Index, Step),
    Retext(prop::sample::Index, String),
    Swap(prop::sample::Index, prop::sample::Index),
}

fn edit() -> impl Strategy<Value = Edit> {
    let at = any::<prop::sample::Index>;
    prop_oneof![
        at().prop_map(Edit::Remove),
        (at(), plain_text(), plain_text()).prop_map(|(i, a, e)| Edit::Insert(i, local(a, e))),
        (at(), plain_text()).prop_map(|(i, t)| Edit::Retext(i, t)),
        (at(), at()).prop_map(|(a, b)| Edit::Swap(a, b)),
    ]
}

fn apply(steps: &mut Vec<Step>, edit: Edit) {
    match edit {
        Edit::Remove(i) if steps.len() > 1 => {
            steps.remove(i.index(steps.len()));
        }
        Edit::Remove(_) => {}
        Edit::Insert(i, s) => steps.insert(i.index(steps.len() + 1), s),
        Edit::Retext(i, t) => {
            let i = i.index(steps.len());
            if steps[i].shared.is_none() {
                steps[i].action = t;
            }
        }
        Edit::Swap(a, b) => {
            let (a, b) = (a.index(steps.len()), b.index(steps.len()));
            steps.swap(a, b);
        }
    }
}

proptest! {
    #![proptest_config(config(400))]

    #[test]
    fn plain_steps_come_back_exactly_as_typed(steps in steps(plain_text().boxed())) {
        prop_assert_eq!(parse_steps_xml(&build_steps_xml(&steps)), steps);
    }

    /// Any text at all: every step is still there, and what is read back is
    /// settled - saving it again changes nothing more.
    #[test]
    fn what_is_read_back_does_not_change_again(steps in steps(any_text().boxed())) {
        let read = parse_steps_xml(&build_steps_xml(&steps));
        let shared = |v: &[Step]| v.iter().map(|s| s.shared).collect::<Vec<_>>();
        prop_assert_eq!(shared(&read), shared(&steps));
        prop_assert_eq!(parse_steps_xml(&build_steps_xml(&read)), read);
    }

    #[test]
    fn saving_untouched_steps_changes_nothing(steps in steps(any_text().boxed())) {
        let xml = build_steps_xml(&steps);
        let read = parse_steps_xml(&xml);
        prop_assert!(steps_unchanged(&xml, &read));
        let saved = merge_steps_xml(&xml, &read).unwrap();
        prop_assert_eq!(parse_steps_xml(&saved), read);
        // Only a step's type may be put right; its words stay as they were.
        let untyped = |x: &str| x.replace("\"ValidateStep\"", "\"ActionStep\"");
        prop_assert_eq!(untyped(&saved), untyped(&xml));
    }

    #[test]
    fn an_edit_saves_what_was_typed_and_reuses_no_id(
        before in steps(plain_text().boxed()), edits in proptest::collection::vec(edit(), 1..5),
    ) {
        let original = build_steps_xml(&before);
        let mut after = before.clone();
        for e in edits {
            apply(&mut after, e);
        }
        let saved = merge_steps_xml(&original, &after).unwrap();
        prop_assert_eq!(parse_steps_xml(&saved), after.clone());

        // An untouched step keeps its node, id included: its run results hang on that id.
        let old: HashSet<&str> = nodes(&original).into_iter().collect();
        for s in &after {
            let kept = before.iter().filter(|b| *b == s).count();
            if kept > 0 {
                let of_text = |xml: &str| -> Vec<usize> {
                    parse_steps_xml(xml).iter().enumerate().filter(|(_, x)| *x == s).map(|(i, _)| i).collect()
                };
                let new_nodes = nodes(&saved);
                let same = of_text(&saved).into_iter().filter(|&i| old.contains(new_nodes[i])).count();
                let wanted = after.iter().filter(|a| *a == s).count().min(kept);
                prop_assert_eq!(same, wanted, "untouched copies of {:?} in {}", s, saved);
            }
        }

        // No id twice and none above `last`, which never goes down.
        let ids: Vec<i32> = nodes(&saved).iter().map(|n| n.split('"').nth(1).unwrap().parse().unwrap()).collect();
        prop_assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len(), "{}", saved);
        let last: i32 = saved.split("last=\"").nth(1).unwrap().split('"').next().unwrap().parse().unwrap();
        prop_assert!(ids.iter().all(|&i| i <= last) && last > before.len() as i32);
        // A step added at the end of the saved list is new, so its id is above
        // every id that document ever had.
        let mut longer = after.clone();
        longer.push(local("Quite new".into(), String::new()));
        let again = merge_steps_xml(&saved, &longer).unwrap();
        prop_assert_eq!(parse_step_ids(&again).last().cloned(), Some((last + 1).to_string()), "{}", again);

        // The lists a run result is built from still line up with the steps.
        let (step_ids, types) = (parse_step_ids(&saved), parse_step_types(&saved));
        prop_assert_eq!((step_ids.len(), types.len()), (after.len(), after.len()));
        for ((s, id), ty) in after.iter().zip(&step_ids).zip(&types) {
            prop_assert_eq!(id.is_empty(), s.shared.is_some());
            prop_assert_eq!(ty.as_str(), if s.shared.is_some() { "" } else { step_type(&s.expected) });
        }
    }

    #[test]
    fn no_damaged_document_breaks_the_reader(
        original in steps(any_text().boxed()), steps in steps(any_text().boxed()),
        at: prop::sample::Index, take in 0..12usize, put in "[<>/&;\"a]{0,3}",
    ) {
        let xml = damaged(&build_steps_xml(&original), at, take, &put);
        let _ = parse_steps_xml(&xml);
        let _ = merge_steps_xml(&xml, &steps);
    }
}
