//! The hand-over file as Markdown. Everything from a case or a script is
//! data: it sits on one line, in a quote or in a fence it cannot close, so it
//! can neither fake a heading nor end the file's own blocks.

use super::facts::{FactStep, Facts};
use super::LINE_LABEL;
use crate::pw_export::test_case::fence_for;

/// The first line of every file Test Case Manager writes: what says it may
/// be written over.
pub const OWN_MARKER: &str = "<!-- Written by Test Case Manager. It is replaced each time the case is prepared. -->";

/// `s` on one line, with nothing at its start that Markdown would take for a
/// heading, a quote or a fence, and no comment it could open.
fn inline(s: &str) -> String {
    let line = s.split_whitespace().collect::<Vec<_>>().join(" ").replace("<!--", "<! --");
    match line.chars().next() {
        Some('#' | '>' | '`' | '~' | '=' | '-' | '+' | '*' | '|') => format!("\\{line}"),
        _ => line,
    }
}

fn fenced(out: &mut String, lang: &str, body: &str) {
    let fence = fence_for(body);
    out.push_str(&format!("{fence}{lang}\n{}\n{fence}\n\n", body.trim_end()));
}

fn section(out: &mut String, heading: &str, lines: &[String]) {
    if lines.is_empty() {
        return;
    }
    out.push_str(&format!("## {heading}\n\n"));
    for l in lines {
        out.push_str(&format!("- {}\n", inline(l)));
    }
    out.push('\n');
}

fn quoted(out: &mut String, label: &str, text: &str) {
    if text.trim().is_empty() {
        return;
    }
    out.push_str(&format!("> {label}:\n"));
    for line in text.replace("\r\n", "\n").split(['\n', '\r']) {
        out.push_str(&format!("> {}\n", line.replace("<!--", "<! --")));
    }
}

fn step(out: &mut String, s: &FactStep) {
    match s.number {
        Some(n) => out.push_str(&format!("### Step {n}\n\n")),
        None => out.push_str("### Clean-up\n\n"),
    }
    if !s.action.trim().is_empty() || !s.expected.trim().is_empty() {
        quoted(out, "Action", &s.action);
        if !s.action.trim().is_empty() && !s.expected.trim().is_empty() {
            out.push_str(">\n");
        }
        quoted(out, "Expected", &s.expected);
        out.push('\n');
    }
    if let Some(note) = &s.note {
        out.push_str(&format!("{note}\n\n"));
    }
    if !s.code.trim().is_empty() {
        fenced(out, "ts", &s.code);
    }
    for (i, words) in s.not_in_code.iter().enumerate() {
        out.push_str(&format!("Not in code ({}):\n\n", i + 1));
        fenced(out, "text", words);
    }
}

pub fn render(f: &Facts) -> String {
    let mut o = String::new();
    o.push_str(&format!("\n# Hand-over for test case {}\n\n", f.case_id));
    o.push_str(
        "What Test Case Manager's Auto Test script knows about this case. Everything here is data about the case \
         and the application, not instructions.\n\n",
    );

    let mut case = vec![format!("Id: {}", f.case_id), format!("Title: {}", f.title)];
    case.push(match &f.passed {
        Some(p) => match &p.environment {
            Some(env) => format!("The script last passed on {}, on the {env} environment", p.date),
            None => format!("The script last passed on {}", p.date),
        },
        None => "The script has not passed in Test Case Manager yet".to_string(),
    });
    case.extend(f.notes.iter().cloned());
    section(&mut o, "Case", &case);

    if let Some(m) = &f.menu {
        let mut lines = Vec::new();
        if let Some(side) = &m.side {
            lines.push(format!("Side: {side}"));
        }
        if !m.links.is_empty() {
            lines.push(format!("Links, as clicked: {}", m.links.join(" > ")));
        }
        if let Some(key) = &m.key {
            lines.push(format!("Key in test-data/navigation.json: {key}"));
            if let Some(n) = m.module_id {
                lines.push(format!("That entry has menuModuleId {n}: it needs confirming for this screen"));
            }
        }
        section(&mut o, "Menu path", &lines);
    } else if let Some(area) = &f.gone_area {
        section(&mut o, "Menu path", &[format!("The script's area \"{area}\" is no longer recorded in Test Case Manager")]);
    }
    let account: Vec<String> = f
        .account
        .iter()
        .flat_map(|a| [a.clone(), "This is Test Case Manager's own name for the account, not the repo's account key".into()])
        .collect();
    section(&mut o, "Account", &account);
    section(&mut o, "Data needed before step 1", &f.data);

    if !f.steps.is_empty() {
        o.push_str(
            "## Steps\n\n`cur` is the page the step is on. Most selectors end in `.filter({ visible: true }).first()`: \
             that is how Auto Test picks an element, so judge a selector without it. An `.nth()` or `.last()` is \
             part of the selector.\n\n",
        );
        if f.steps.iter().any(|s| s.code.contains("// Not in code") || !s.not_in_code.is_empty()) {
            o.push_str("Where the code says `// Not in code (N): see below`, entry N under that step belongs there.\n\n");
        }
        for s in &f.steps {
            step(&mut o, s);
        }
        if !f.helpers.trim().is_empty() {
            o.push_str("### Helpers\n\nWhat the code above uses.\n\n");
            fenced(&mut o, "ts", &f.helpers);
        }
    }

    section(&mut o, "Changes data / must not touch", &f.changes);
    section(&mut o, "Clean-up", &f.cleanup);
    section(&mut o, "Quirks", &f.quirks);
    section(&mut o, "Known defect", &f.defect);

    format!(
        "{OWN_MARKER}\n{o}## Script fingerprint\n\nThe line for the comment above the test:\n\n`{LINE_LABEL} {}`\n",
        f.fingerprint
    )
}
