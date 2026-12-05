//! The section a script opens: the labels of its opening clicks. The export
//! preview shows them so a person choosing a folder for a case sees which
//! section of the page the script goes to.

use crate::autorun::CaseScript;
use crate::browser::actions::Action;

/// The most labels one script gives.
pub const MAX_SECTION_CLICKS: usize = 3;

/// The labels of the clicks that open the script, in order, until the script
/// first types, chooses, or moves somewhere. Top-level actions only; a
/// conditional or repeating action is passed over whole.
pub fn section_clicks(script: &CaseScript) -> Vec<String> {
    let mut labels: Vec<String> = Vec::new();
    for action in script.steps.iter().flat_map(|s| s.actions.iter()) {
        match action {
            Action::Fill { .. }
            | Action::SelectOption { .. }
            | Action::Navigate { .. }
            | Action::ReturnToArea { .. }
            | Action::OpenTab { .. }
            | Action::SwitchTab { .. }
            | Action::UseComponent { .. } => break,
            Action::WhenVisible { .. } | Action::WhenHidden { .. } | Action::RepeatWhileVisible { .. } => {}
            Action::Click { selector } => {
                if let Some(label) = click_label(selector) {
                    if !labels.iter().any(|l| l.to_lowercase() == label.to_lowercase()) {
                        labels.push(label);
                        if labels.len() == MAX_SECTION_CLICKS {
                            break;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    labels
}

/// The innermost link's name, else its text, else its has_text; none for a
/// link that picks a field (`input`) or has nothing readable.
fn click_label(target: &crate::browser::locator::Target) -> Option<String> {
    let links = target.links();
    let last = links.last()?;
    if last.input.is_some() {
        return None;
    }
    let label = [&last.name, &last.text, &last.has_text]
        .into_iter()
        .flatten()
        .map(|s| s.trim())
        .find(|s| !s.is_empty())
        .map(str::to_string);
    label
}
