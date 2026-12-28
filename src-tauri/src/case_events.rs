//! Reading test case text as Markdown: the one parser call everything that
//! converts, shows or checks case text goes through, so they all agree on
//! what is formatting.
//!
//! One thing differs from CommonMark: `(*)` is always what was typed. Two
//! `COUNT(*)` in one text would otherwise pair up as emphasis, and the query
//! would reach Azure DevOps as `COUNT()` twice with italics between. Nobody
//! writes emphasis as a lone asterisk in brackets.
//!
//! The webview does the same in `src/lib/markdown.ts`.

use pulldown_cmark::{Event, Parser};
use std::ops::Range;

use crate::case_markdown::CASE_MARKDOWN_OPTIONS;

/// Stands in for the asterisk of `(*)` while the parser runs. One byte, as
/// `*` is, so every range still fits the source; a control character that
/// XML cannot hold, so no text from Azure DevOps has it.
const STAR: char = '\u{1a}';

/// `src`'s Markdown events with their ranges in `src`, in the dialect of
/// test case text.
pub(crate) fn case_events(src: &str) -> impl Iterator<Item = (Event<'static>, Range<usize>)> {
    // Text that already holds the stand-in is read as plain CommonMark.
    let hidden = !src.contains(STAR) && src.contains("(*)");
    let text = if hidden { src.replace("(*)", &format!("({STAR})")) } else { src.to_string() };
    let events: Vec<_> = Parser::new_ext(&text, CASE_MARKDOWN_OPTIONS)
        .into_offset_iter()
        .map(|(event, range)| (if hidden { shown(event) } else { event.into_static() }, range))
        .collect();
    events.into_iter()
}

/// `event` with the asterisks back in its text. A link's address keeps the
/// stand-in: case text shows no addresses.
fn shown(event: Event) -> Event<'static> {
    let back = |t: &str| t.replace(STAR, "*").into();
    match event {
        Event::Text(t) => Event::Text(back(&t)),
        Event::Code(t) => Event::Code(back(&t)),
        Event::Html(t) => Event::Html(back(&t)),
        Event::InlineHtml(t) => Event::InlineHtml(back(&t)),
        other => other.into_static(),
    }
}
