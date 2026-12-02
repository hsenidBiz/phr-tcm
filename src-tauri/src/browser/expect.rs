//! One loop for every expectation: look, and if it does not hold yet, look
//! again until the timeout. Pages settle; a record's name appears a moment
//! after Save. A single look turns that moment into a false failure, and a
//! fixed sleep turns it into a slow test that still fails on a bad day.
//!
//! When time runs out, the detail says what was last seen. "Expected X" is
//! not evidence; "expected X but saw Y" is.

use super::actions::{harness, harness_timeout, ActionOutcome};
use super::cdp::{CdpError, Driver};
use super::input::{SHOWN_JS, STILL_LOOKING};
use super::locator::{resolve, resolve_explained, Target, VISIBLE_JS};
use super::page::{self, Handle};
use serde_json::json;
use std::time::{Duration, Instant};

pub enum Check<'a> {
    Visible,
    /// At least one match is visible - what a `when_visible` asks. Two
    /// visible matches (a dialog's OK and Cancel) are shown, not "not
    /// shown": the ambiguity is for the guarded action to report. Never
    /// moves the page: the runner's own looks (a pop-up, a loader, a
    /// sign-in prompt) ask this one.
    Shown,
    /// `Shown`, as a script's `when_visible` guard asks it: visible the way
    /// the click that follows needs (`input::SHOWN_JS`), so one still
    /// outside the window after it is scrolled into view is not shown. A
    /// match drawn outside the window is scrolled to, as the click would.
    ShownToClick,
    /// At least one element matches at all, shown or not (a `display:none`
    /// one included): what a `when_hidden` asks, so it acts only on a page
    /// that holds nothing of the kind.
    Present,
    Hidden,
    Text(&'a str),
    ContainsText(&'a str),
    Count(u32),
    /// `expect_count` with `at_least` or `at_most` (never `Equals`, which
    /// is `Count`). `AtMost` is passed by too FEW, so it settles in
    /// `keep_looking`; `equals: 0` and `expect_hidden` keep passing on the
    /// first look that holds.
    CountBound(super::table::RowCount),
    /// The one match's text (collapsed) matches `re`; `pattern` is how it
    /// is written. Not anchored unless the pattern is (`pattern`).
    TextMatches { pattern: &'a str, re: &'a regex::Regex },
    Attribute { name: &'a str, equals: &'a str },
    /// The one match has attribute `name` and its value matches `re`.
    AttributeMatches { name: &'a str, pattern: &'a str, re: &'a regex::Regex },
    /// The one match has no attribute `name`.
    NoAttribute { name: &'a str },
    /// The focus is on the one match, or inside it.
    Focused,
    /// The one match is not disabled (`DISABLED_JS`).
    Enabled,
    /// The one match is disabled (`DISABLED_JS`).
    Disabled,
    /// The one match is a paging control that cannot be used: disabled by
    /// `DISABLED_JS`, or carrying a class token `disabled` (`PAGER_DISABLED_JS`).
    /// Only `page_until` asks.
    PagerDisabled,
    /// The one match is ticked (true) or not (false), by `CHECKED_JS`.
    Checked(bool),
    /// The one match's computed style `property`, by `READ_STYLE_JS`,
    /// judged by `style::judge`.
    Style { property: &'a str, want: super::style::Want<'a> },
    /// Every match of the target is an item of a list, and each passes
    /// `want` (`each::look_each`): the item's text, its `attribute`, or the
    /// one element `child` finds inside it. At least `min` items.
    Each { min: u32, child: Option<&'a Target>, attribute: Option<&'a str>, want: super::each::EachWant<'a> },
    /// The matches, in page order, contain these texts in this order, others
    /// between allowed (`order::look_order`).
    Order(&'a [String]),
    /// The one match sits `relation` the one element `relative_to` finds
    /// (`position::holds`).
    Position { relative_to: &'a Target, relation: super::position::Relation },
    /// The one match's text (collapsed) is the one `remember_text` noted as
    /// `name`; `noted` is that text. With `by` (`expect_text_moved`), the
    /// first whole number in it is the noted text's first whole number plus
    /// `by`.
    SameText { name: &'a str, noted: &'a str, by: Option<i64> },
    /// `remember_text`: read the one match's text (collapsed) and whether it
    /// is a password field into the cell.
    /// Passes once the element is found; the sentence never carries the text.
    Capture(&'a std::sync::Mutex<Option<(String, bool)>>),
}

/// `this` is the element. Why it is disabled, in a few words, or `""` when
/// it is not, by the one rule `disabled_why_js!` writes down (its own
/// `disabled` property, `aria-disabled="true"` on it or around it, or a
/// disabled fieldset holding a listed form control outside its first
/// legend). A click waits out the same rule (`input::PROBE_JS`).
pub const DISABLED_JS: &str = concat!("function() { return ", disabled_why_js!(), "(this); }");

/// `DISABLED_JS`, and also a class token `disabled` on the element itself:
/// how most paginators switch their Next off.
pub const PAGER_DISABLED_JS: &str = concat!(
    "function() { const why = ",
    disabled_why_js!(),
    "(this); if (why) return why; return this.classList && this.classList.contains('disabled') ? 'it has the class disabled' : ''; }"
);

/// `expect_enabled` on a disabled element, followed by why: one of
/// "its disabled property is set", "it has aria-disabled=\"true\"", "an
/// element around it has aria-disabled=\"true\"" or "a disabled fieldset
/// holds it".
pub const IS_DISABLED: &str = "is disabled: ";
/// `expect_disabled` on an element that is not.
pub const IS_ENABLED: &str = "is enabled";
/// `expect_attribute` with `absent` on an element that has it, followed by
/// the attribute's name and value.
pub const HAS_ATTRIBUTE: &str = "still has ";

/// `this` is the element. Does it, or something inside it, have the focus
/// in its own document (an element in a frame is asked in that frame)?
/// Open shadow roots are followed, so a control a component draws inside
/// its own root still counts as its host's.
pub const FOCUSED_JS: &str = r#"function() {
  let a = this.ownerDocument.activeElement;
  while (a && a.shadowRoot && a.shadowRoot.activeElement) a = a.shadowRoot.activeElement;
  if (!a) return false;
  if (a === this || this.contains(a)) return true;
  let host = a.getRootNode && a.getRootNode().host;
  while (host) { if (host === this || this.contains(host)) return true; host = host.getRootNode && host.getRootNode().host; }
  return false;
}"#;

/// `this` is the element. Is it ticked: `"true"`, `"false"` or `"mixed"`,
/// or null when it says nothing. A checkbox or radio input answers by its
/// live `checked` property (and `indeterminate` for `"mixed"`), which
/// follows every click; the `checked` ATTRIBUTE is only where it started.
/// Anything else answers by its own `aria-checked`, then a label by the
/// box it is for. Any other element holding exactly one checkbox or radio
/// input (else exactly one `[aria-checked]` element) is a switch drawn as a
/// wrapper: it answers `"inside:"` and that one's state. Holding two or more
/// it is a container, never read for the first one: `"container:N"`.
pub const CHECKED_JS: &str = r#"function() {
  const box = (e) => e instanceof HTMLInputElement && (e.type === 'checkbox' || e.type === 'radio');
  const said = (e) => e.indeterminate ? 'mixed' : (e.checked ? 'true' : 'false');
  if (box(this)) return said(this);
  const aria = (this.getAttribute('aria-checked') || '').trim().toLowerCase();
  if (aria === 'true' || aria === 'false' || aria === 'mixed') return aria;
  if (this instanceof HTMLLabelElement && this.control && box(this.control)) return said(this.control);
  if (!this.querySelectorAll) return null;
  const inputs = this.querySelectorAll('input[type=checkbox],input[type=radio]');
  if (inputs.length === 1) return 'inside:' + said(inputs[0]);
  if (inputs.length > 1) return 'container:' + inputs.length;
  const arias = this.querySelectorAll('[aria-checked]');
  if (arias.length === 0) return null;
  if (arias.length > 1) return 'container:' + arias.length;
  const own = (arias[0].getAttribute('aria-checked') || '').trim().toLowerCase();
  return (own === 'true' || own === 'false' || own === 'mixed') ? 'inside:' + own : null;
}"#;

/// `expect_checked` on a box that is ticked when it should not be.
pub const IS_CHECKED: &str = "is checked";
/// `expect_checked` on a box that is not ticked when it should be.
pub const IS_NOT_CHECKED: &str = "is not checked";
/// `expect_checked` on a box that is partly ticked (`aria-checked="mixed"`
/// or an indeterminate checkbox): neither ticked nor clear.
pub const IS_MIXED: &str = "is partly checked (mixed)";
/// `expect_checked` on an element holding two or more boxes: it is never
/// read for the first one. Followed by the count and `" boxes - point at one"`.
pub const MATCHES_A_CONTAINER: &str = "matches a container holding";
/// Follows the target in an `expect_checked` outcome that read the one box
/// (or `aria-checked` element) inside the matched wrapper.
pub const READ_THE_SWITCH_INSIDE: &str = "read the switch inside";
/// `expect_checked` on an element with no checked state at all.
pub const NOT_CHECKABLE: &str =
    "has no checked state: it is not a checkbox or radio, and has no aria-checked - point it at the box itself";

/// `expect_focused` on an element that does not have the focus.
pub const NOT_FOCUSED: &str = "does not have the focus";

/// `this` is the element. What a person would read: a field's value, a
/// list's chosen option, otherwise the rendered text.
pub const READ_TEXT_JS: &str = r#"function() {
  const norm = (s) => (s || '').replace(/\s+/g, ' ').trim();
  if (this instanceof HTMLSelectElement) return norm(this.selectedOptions[0] ? this.selectedOptions[0].label : '');
  if (this instanceof HTMLInputElement || this instanceof HTMLTextAreaElement) return norm(this.value);
  return norm(this.innerText);
}"#;

/// `this` is the element. What the page holds as written: a field's value, a
/// list's chosen option, otherwise its textContent (CSS text-transform does
/// not change it).
pub const WRITTEN_TEXT_JS: &str = r#"function() {
  const norm = (s) => (s || '').replace(/\s+/g, ' ').trim();
  if (this instanceof HTMLSelectElement) return norm(this.selectedOptions[0] ? this.selectedOptions[0].label : '');
  if (this instanceof HTMLInputElement || this instanceof HTMLTextAreaElement) return norm(this.value);
  return norm(this.textContent);
}"#;

/// Said after a pass on the written text: `Duration (as written in the page;
/// drawn "DURATION")`.
pub const AS_WRITTEN: &str = "as written in the page; drawn ";

/// Said by an action or a check whose locator found its element by the text
/// as written in the page, not as drawn.
pub const MATCHED_AS_WRITTEN: &str = "matched as written in the page";

/// The text a check compares, and whether it is the written one. Inputs are
/// already collapsed. `holds(t)` is `t == want` when `whole`, else
/// `t.contains(want)`. The drawn text when it holds; else the written text
/// when it holds AND `written.to_lowercase() == drawn.to_lowercase()` (hidden
/// words never pass); else the drawn text.
pub fn text_as_case<'a>(drawn: &'a str, written: &'a str, want: &str, whole: bool) -> (&'a str, bool) {
    let holds = |t: &str| if whole { t == want } else { t.contains(want) };
    if holds(drawn) {
        return (drawn, false);
    }
    if written.to_lowercase() == drawn.to_lowercase() && holds(written) {
        return (written, true);
    }
    (drawn, false)
}

/// `this` is the element. Is it a password input? Asked only when a sentence
/// would carry what the element holds, so that sentence can say
/// [`A_PASSWORD_FIELD`] instead.
pub const IS_PASSWORD_JS: &str =
    "function() { return this instanceof HTMLInputElement && String(this.type).toLowerCase() === 'password'; }";

/// What a sentence says in place of what a password input holds. Other
/// fields keep showing their value: a typo is what the sentence is for.
pub const A_PASSWORD_FIELD: &str = "(a password field)";

/// `this` is the element. Argument: the attribute name. null when absent.
pub const READ_ATTR_JS: &str = r#"function(name) { return this.getAttribute(name); }"#;

/// `this` is the element. Argument: a CSS property name. `{ value, moving
/// }`: its computed value, and whether a running transition or finite
/// animation of the element is changing that property right now - a value
/// read then is an in-between one, so `expect_style` looks again. A
/// transition counts when it is of that property, of `all`, or of a
/// shorthand or longhand of it; an animation when a keyframe sets it (or a
/// shorthand or longhand of it). An endless animation (a pulse) never
/// settles and is not waited for.
pub const READ_STYLE_JS: &str = r#"function(prop) {
  const value = String(getComputedStyle(this).getPropertyValue(prop) || '').trim();
  const camel = prop.startsWith('--') ? prop : prop.replace(/-([a-z])/g, (_, c) => c.toUpperCase());
  const related = (a, b) => a === b || a.startsWith(b + '-') || b.startsWith(a + '-');
  const meta = new Set(['offset', 'computedOffset', 'easing', 'composite']);
  const touches = (an) => {
    if (typeof CSSTransition !== 'undefined' && an instanceof CSSTransition) {
      const p = an.transitionProperty || '';
      return p === 'all' || related(p, prop);
    }
    const e = an.effect;
    if (!e || !e.getKeyframes) return false;
    const t = e.getComputedTiming ? e.getComputedTiming() : {};
    if (t.iterations === Infinity) return false;
    return e.getKeyframes().some((k) => Object.keys(k).some((n) => !meta.has(n) && (n === camel || camel.startsWith(n) || n.startsWith(camel))));
  };
  let moving = false;
  try {
    moving = (this.getAnimations ? this.getAnimations() : []).some((an) => an.playState === 'running' && touches(an));
  } catch (_) {}
  return { value, moving };
}"#;

/// The honest answer when the element IS in the page and cannot be seen.
/// This and the constants below are the words an expectation fails in,
/// read back by `autorun::patterns` - see `input`'s own list.
pub const HIDDEN: &str = "is there but cannot be seen";
/// Nothing on the page matches the target.
pub const NOT_ON_PAGE: &str = "is not on the page";
/// `expect_hidden` still sees one of them.
pub const STILL_VISIBLE: &str = "is still visible";
/// `expect_position` when the element it is placed against cannot be found
/// (or is not one element): followed by that element and why.
pub const CANNOT_BE_PLACED: &str = "cannot be placed: ";
/// What follows the element in a `cannot be placed` sentence when it has no
/// size on the page.
pub const DRAWN_AT_NO_SIZE: &str = " is drawn at no size";
/// Leads a text `remember_text` noted from a password field, so a later
/// `same_as` never says it.
pub const NOTED_SECRET: char = '\x01';

/// `expect_text`: followed by the wanted text and what was seen.
pub const EXPECTED_TEXT: &str = "expected text ";
/// `expect_contains_text`: followed by the wanted text and what was seen.
pub const EXPECTED_TO_CONTAIN: &str = "expected it to contain ";
/// `expect_count`: `expected N, counted M`.
pub const COUNTED: &str = ", counted ";
/// `expect_attribute` on an element without it: `has no NAME attribute`.
pub const HAS_NO: &str = "has no ";
/// The tail of [`HAS_NO`]'s sentence.
pub const ATTRIBUTE_TAIL: &str = " attribute";

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

async fn visible<D: Driver>(d: &mut D, h: &Handle) -> Result<bool, CdpError> {
    Ok(page::call_value(d, h, VISIBLE_JS, &[]).await?.as_bool().unwrap_or(false))
}

/// Shown the way a click needs it: visible, and inside the window once
/// scrolled there (`input::SHOWN_JS`).
async fn shown<D: Driver>(d: &mut D, h: &Handle) -> Result<bool, CdpError> {
    Ok(page::call_value(d, h, SHOWN_JS, &[]).await?.as_bool().unwrap_or(false))
}

/// Is the element a password input? Asked only by a check that is about to
/// put what the element holds into a sentence.
pub(crate) async fn is_password<D: Driver>(d: &mut D, h: &Handle) -> Result<bool, CdpError> {
    Ok(page::call_value(d, h, IS_PASSWORD_JS, &[]).await?.as_bool().unwrap_or(false))
}

/// Is `name` the attribute that holds what a field holds?
pub(crate) fn is_value_attribute(name: &str) -> bool {
    name.eq_ignore_ascii_case("value")
}

/// What a sentence says for a value read from the page.
fn shown_value(value: &str, password: bool) -> String {
    if password {
        A_PASSWORD_FIELD.to_string()
    } else {
        format!("{value:?}")
    }
}

fn only(handles: &[Handle]) -> Result<&Handle, String> {
    match handles {
        [] => Err(NOT_ON_PAGE.to_string()),
        [one] => Ok(one),
        many => Err(super::input::matched_many(many.len())),
    }
}

/// What a settling check read besides its sentence: a pass is only the same
/// pass if this is the same too. For `expect_order` the texts of every item
/// (a list re-sorted during the hold is a new list); for `expect_position`
/// the two boxes, which may differ by `position::TOLERANCE_PX` from the
/// look before (a box still moving is not at rest; one settling slowly, a
/// fraction of a pixel a look, is).
#[derive(Debug, Default, Clone)]
pub(crate) struct Read {
    items: String,
    boxes: Vec<f64>,
}

impl Read {
    fn same(&self, then: &Read) -> bool {
        self.items == then.items
            && self.boxes.len() == then.boxes.len()
            && self.boxes.iter().zip(&then.boxes).all(|(a, b)| (a - b).abs() <= super::position::TOLERANCE_PX)
    }
}

/// One look. `Ok(Ok(detail))` holds; `Ok(Err(why))` does not hold yet.
pub(crate) async fn look<D: Driver>(
    d: &mut D,
    target: &Target,
    check: &Check<'_>,
) -> Result<Result<String, String>, CdpError> {
    look_reading(d, target, check, &mut Read::default()).await
}

/// [`look`], also saying in `read` what a settling check read.
async fn look_reading<D: Driver>(
    d: &mut D,
    target: &Target,
    check: &Check<'_>,
    read: &mut Read,
) -> Result<Result<String, String>, CdpError> {
    let what = target.describe();
    let found = resolve_explained(d, target).await?;
    // Nothing found because the chain could not enter a frame is not an
    // answer to ANY check - expect_hidden or a count of 0 would otherwise
    // pass on a page Auto Test never saw.
    if let (true, Some(why)) = (found.handles.is_empty(), found.unreachable_frame) {
        return Ok(Err(why));
    }
    let handles = found.handles;
    let as_written = found.as_written;
    let result: Result<String, String> = match check {
        Check::Visible => match only(&handles) {
            // A locator keeps only what a person could see, so "nothing
            // resolved" cannot on its own tell "not there" from "there
            // but hidden" - and the honest second answer would be
            // unreachable for every structured target. Ask once more
            // including what cannot be seen, and report which it was.
            Err(why) if handles.is_empty() => {
                if resolve(d, &target.including_hidden()).await?.is_empty() {
                    Err(why)
                } else {
                    Err(HIDDEN.to_string())
                }
            }
            Err(why) => Err(why),
            Ok(h) => {
                if visible(d, h).await? {
                    Ok(format!("{what} is visible"))
                } else {
                    Err(HIDDEN.to_string())
                }
            }
        },
        Check::Shown | Check::ShownToClick => {
            let to_click = matches!(check, Check::ShownToClick);
            let mut seen = false;
            for h in &handles {
                let up = if to_click { shown(d, h).await? } else { visible(d, h).await? };
                if up {
                    seen = true;
                    break;
                }
            }
            if seen {
                Ok(format!("{what} is visible"))
            } else if handles.is_empty() {
                Err(NOT_ON_PAGE.to_string())
            } else {
                Err(HIDDEN.to_string())
            }
        }
        Check::Present => {
            if !handles.is_empty() || !resolve(d, &target.including_hidden()).await?.is_empty() {
                Ok(format!("{what} is on the page"))
            } else {
                Err(NOT_ON_PAGE.to_string())
            }
        }
        Check::Hidden => {
            let mut seen = false;
            for h in &handles {
                if visible(d, h).await? {
                    seen = true;
                    break;
                }
            }
            if seen {
                Err(STILL_VISIBLE.to_string())
            } else {
                Ok(format!("{what} is hidden"))
            }
        }
        Check::Count(n) => {
            if handles.len() as u32 == *n {
                Ok(format!("counted {n}: {what}"))
            } else {
                Err(format!("expected {n}{COUNTED}{}", handles.len()))
            }
        }
        Check::CountBound(want) => {
            let n = handles.len() as u32;
            match want {
                super::table::RowCount::AtLeast(k) if n < *k => Err(format!("expected at least {k}{COUNTED}{n}")),
                super::table::RowCount::AtMost(k) if n > *k => Err(format!("expected at most {k}{COUNTED}{n}")),
                super::table::RowCount::Equals(k) if n != *k => Err(format!("expected {k}{COUNTED}{n}")),
                _ => Ok(format!("counted {n}: {what}")),
            }
        }
        Check::TextMatches { pattern, re } => match only(&handles) {
            Err(why) => Err(why),
            Ok(h) => {
                let got = page::call_value(d, h, READ_TEXT_JS, &[]).await?;
                let got = collapse(got.as_str().unwrap_or(""));
                if re.is_match(&got) {
                    // Not the text: it may be a field's, and passes are listed in the report.
                    Ok(format!("{what} matches {}", super::pattern::shown(pattern)))
                } else {
                    let password = is_password(d, h).await?;
                    Err(format!("{EXPECTED_TEXT}to match {} but saw {}", super::pattern::shown(pattern), shown_value(&got, password)))
                }
            }
        },
        Check::AttributeMatches { name, pattern, re } => match only(&handles) {
            Err(why) => Err(why),
            Ok(h) => {
                let got = page::call_value(d, h, READ_ATTR_JS, &[json!(name)]).await?;
                match got.as_str() {
                    None => Err(format!("{HAS_NO}{name}{ATTRIBUTE_TAIL}")),
                    Some(v) => {
                        let password = is_value_attribute(name) && is_password(d, h).await?;
                        let v_shown = shown_value(v, password);
                        if re.is_match(v) {
                            Ok(format!("{what} has {name}={v_shown}, matching {}", super::pattern::shown(pattern)))
                        } else {
                            Err(format!("expected {name}={} but saw {v_shown}", super::pattern::shown(pattern)))
                        }
                    }
                }
            }
        },
        Check::SameText { name, noted, by } => match only(&handles) {
            Err(why) => Err(why),
            Ok(h) => {
                let got = page::call_value(d, h, READ_TEXT_JS, &[]).await?;
                let got = collapse(got.as_str().unwrap_or(""));
                // A text noted from a password field carries `NOTED_SECRET`:
                // neither value is ever said when either side is one.
                let (noted, noted_secret) = match noted.strip_prefix(NOTED_SECRET) {
                    Some(rest) => (rest, true),
                    None => (*noted, false),
                };
                let password = is_password(d, h).await? || noted_secret;
                if let Some(by) = by {
                    // A count is read off the text, which a secret would show: a
                    // secret on either side fails the look, naming neither value.
                    if password {
                        Err(format!("{COUNT_OF_A_SECRET} (noted as \"{name}\")"))
                    } else {
                        count_moved(&got, noted, *by, name, &what)
                    }
                } else if got == noted {
                    Ok(format!("{what} still says what was noted as \"{name}\""))
                } else {
                    Err(format!(
                        "{EXPECTED_TEXT}{} (noted as \"{name}\") but saw {}",
                        shown_value(noted, password),
                        shown_value(&got, password)
                    ))
                }
            }
        },
        Check::Capture(cell) => match only(&handles) {
            Err(why) => Err(why),
            Ok(h) => {
                let got = page::call_value(d, h, READ_TEXT_JS, &[]).await?;
                let password = is_password(d, h).await?;
                *cell.lock().unwrap_or_else(|e| e.into_inner()) = Some((collapse(got.as_str().unwrap_or("")), password));
                Ok(format!("read {what}"))
            }
        },
        Check::Text(want) => match only(&handles) {
            Err(why) => Err(why),
            Ok(h) => {
                let got = page::call_value(d, h, READ_TEXT_JS, &[]).await?;
                let (got, want) = (collapse(got.as_str().unwrap_or("")), collapse(want));
                let password = is_password(d, h).await?;
                if got == want {
                    // On a pass the wanted text IS what the field holds.
                    Ok(format!("{what} says {}", shown_value(&want, password)))
                } else if got.to_lowercase() == want.to_lowercase() && {
                    // Only the letter case differs: CSS may be drawing the
                    // words in capitals. Ask for the written text now.
                    let written = page::call_value(d, h, WRITTEN_TEXT_JS, &[]).await?;
                    let written = collapse(written.as_str().unwrap_or(""));
                    text_as_case(&got, &written, &want, true).1
                } {
                    Ok(format!("{what} says {} ({AS_WRITTEN}{})", shown_value(&want, password), shown_value(&got, password)))
                } else {
                    Err(format!("{EXPECTED_TEXT}{want:?} but saw {}", shown_value(&got, password)))
                }
            }
        },
        Check::ContainsText(want) => match only(&handles) {
            Err(why) => Err(why),
            Ok(h) => {
                let got = page::call_value(d, h, READ_TEXT_JS, &[]).await?;
                let (got, want) = (collapse(got.as_str().unwrap_or("")), collapse(want));
                let password = is_password(d, h).await?;
                if got.contains(&want) {
                    // On a pass the wanted text is part of what the field holds.
                    Ok(format!("{what} contains {}", shown_value(&want, password)))
                } else if got.to_lowercase().contains(&want.to_lowercase()) && {
                    let written = page::call_value(d, h, WRITTEN_TEXT_JS, &[]).await?;
                    let written = collapse(written.as_str().unwrap_or(""));
                    text_as_case(&got, &written, &want, false).1
                } {
                    Ok(format!("{what} contains {} ({AS_WRITTEN}{})", shown_value(&want, password), shown_value(&got, password)))
                } else {
                    Err(format!("{EXPECTED_TO_CONTAIN}{want:?} but saw {}", shown_value(&got, password)))
                }
            }
        },
        Check::Attribute { name, equals } => match only(&handles) {
            Err(why) => Err(why),
            Ok(h) => {
                let got = page::call_value(d, h, READ_ATTR_JS, &[json!(name)]).await?;
                match got.as_str() {
                    None => Err(format!("{HAS_NO}{name}{ATTRIBUTE_TAIL}")),
                    Some(v) => {
                        let password = is_value_attribute(name) && is_password(d, h).await?;
                        if v == *equals {
                            // On a pass the wanted value IS what the field holds.
                            Ok(format!("{what} has {name}={}", shown_value(equals, password)))
                        } else {
                            Err(format!("expected {name}={equals:?} but saw {}", shown_value(v, password)))
                        }
                    }
                }
            }
        },
        Check::NoAttribute { name } => match only(&handles) {
            Err(why) => Err(why),
            Ok(h) => {
                let got = page::call_value(d, h, READ_ATTR_JS, &[json!(name)]).await?;
                match got.as_str() {
                    None => Ok(format!("{what} {HAS_NO}{name}{ATTRIBUTE_TAIL}")),
                    Some(v) => {
                        let password = is_value_attribute(name) && is_password(d, h).await?;
                        Err(format!("{HAS_ATTRIBUTE}{name}={}", shown_value(v, password)))
                    }
                }
            }
        },
        Check::Enabled | Check::Disabled | Check::PagerDisabled => match only(&handles) {
            Err(why) => Err(why),
            Ok(h) => {
                let js = if matches!(check, Check::PagerDisabled) { PAGER_DISABLED_JS } else { DISABLED_JS };
                let why = page::call_value(d, h, js, &[]).await?;
                let why = why.as_str().unwrap_or("");
                match (matches!(check, Check::Enabled), why.is_empty()) {
                    (true, true) => Ok(format!("{what} {IS_ENABLED}")),
                    (true, false) => Err(format!("{IS_DISABLED}{why}")),
                    (false, false) => Ok(format!("{what} {IS_DISABLED}{why}")),
                    (false, true) => Err(IS_ENABLED.to_string()),
                }
            }
        },
        Check::Checked(want) => match only(&handles) {
            Err(why) => Err(why),
            Ok(h) => {
                let got = page::call_value(d, h, CHECKED_JS, &[]).await?;
                let got = got.as_str();
                if let Some(n) = got.and_then(|g| g.strip_prefix("container:")) {
                    Err(format!("{MATCHES_A_CONTAINER} {n} boxes - point at one"))
                } else {
                    // A wrapper with one box inside answers `inside:<state>`: said
                    // so, so a pass on the wrapper is never taken for the box.
                    let (state, note) = match got.and_then(|g| g.strip_prefix("inside:")) {
                        Some(state) => (Some(state), format!(" ({READ_THE_SWITCH_INSIDE} {what})")),
                        None => (got, String::new()),
                    };
                    match (state, *want) {
                        (Some("true"), true) => Ok(format!("{what} {IS_CHECKED}{note}")),
                        (Some("false"), false) => Ok(format!("{what} {IS_NOT_CHECKED}{note}")),
                        (Some("true"), false) => Err(format!("{IS_CHECKED}{note}")),
                        (Some("false"), true) => Err(format!("{IS_NOT_CHECKED}{note}")),
                        (Some("mixed"), _) => Err(format!("{IS_MIXED}{note}")),
                        _ => Err(NOT_CHECKABLE.to_string()),
                    }
                }
            }
        },
        Check::Style { property, want } => match only(&handles) {
            Err(why) => Err(why),
            Ok(h) => {
                let got = page::call_value(d, h, READ_STYLE_JS, &[json!(property)]).await?;
                let value = got["value"].as_str().unwrap_or("");
                if got["moving"].as_bool().unwrap_or(false) {
                    Err(format!("{property} is {} ({} so far)", super::style::STILL_CHANGING, super::style::shown(value)))
                } else {
                    super::style::judge(property, value, *want).map(|ok| format!("{what} {ok}"))
                }
            }
        },
        Check::Each { min, child, attribute, want } => {
            // A look that runs out of time after reading some items is a
            // list too long for the time given (`TOO_SLOW`), which
            // `keep_looking` does not hold against a pass already held.
            return super::each::look_each(d, &what, &handles, *min, *child, *attribute, want).await;
        }
        Check::Order(want) => {
            // As for a list of items.
            return super::order::look_order(d, &what, &handles, want, &mut read.items).await;
        }
        Check::Position { relative_to, relation } => match only(&handles) {
            Err(why) => Err(why),
            Ok(h) => {
                let reference = relative_to.describe();
                let found = resolve_explained(d, relative_to).await?;
                // Nothing found because a frame could not be entered is not
                // "not on the page".
                let placed = match (found.handles.is_empty(), found.unreachable_frame.clone()) {
                    (true, Some(why)) => Err(why),
                    _ => only(&found.handles).map(Handle::clone),
                };
                match placed {
                    Err(why) => Err(format!("{CANNOT_BE_PLACED}{reference} {why}")),
                    Ok(other) => {
                        let (a, b) = super::position::read_boxes(d, h, &other).await?;
                        match (a, b) {
                            // A box of no size (`display: none`, `display:
                            // contents`) is nowhere: `right_of` and `below`
                            // would hold of it against anything.
                            (Some(a), _) if a.w <= 0.0 || a.h <= 0.0 => Err(format!("{CANNOT_BE_PLACED}{what}{DRAWN_AT_NO_SIZE}")),
                            (_, Some(b)) if b.w <= 0.0 || b.h <= 0.0 => Err(format!("{CANNOT_BE_PLACED}{reference}{DRAWN_AT_NO_SIZE}")),
                            (Some(a), Some(b)) if super::position::holds(*relation, a, b) => {
                                read.boxes = vec![a.x, a.y, a.w, a.h, b.x, b.y, b.w, b.h];
                                Ok(format!("{what} is {} {reference}", relation.words()))
                            }
                            (Some(a), Some(b)) => Err(format!(
                                "is not {} {reference}: it is at {}, and {reference} at {}",
                                relation.words(),
                                super::position::shown(&a),
                                super::position::shown(&b)
                            )),
                            _ => Err(format!("{CANNOT_BE_PLACED}{what} has no box on the page")),
                        }
                    }
                }
            }
        },
        Check::Focused => match only(&handles) {
            Err(why) => Err(why),
            Ok(h) => {
                let has = page::call_value(d, h, FOCUSED_JS, &[]).await?;
                if has.as_bool().unwrap_or(false) {
                    Ok(format!("{what} has the focus"))
                } else {
                    // Where it is instead is the evidence a failure needs.
                    Err(format!("{NOT_FOCUSED} - {}", super::actions::focus_now(d).await))
                }
            }
        },
    };
    // A locator that found its element by the words as written in the page
    // (not as CSS draws them) says so on a pass.
    Ok(match result {
        Ok(detail) if as_written && !detail.contains(AS_WRITTEN) => Ok(format!("{detail} ({MATCHED_AS_WRITTEN})")),
        other => other,
    })
}

/// The deadline is pushed down into the driver so no single protocol call
/// can outlive this expectation's budget, and cleared on EVERY path out -
/// which is why the loop is a separate function rather than an early
/// `return` away from a `set_deadline(None)`.
pub fn expect<'a, D: Driver>(
    d: &'a mut D,
    target: &'a Target,
    check: Check<'a>,
    timeout_ms: u64,
    poll_ms: u64,
) -> std::pin::Pin<Box<impl std::future::Future<Output = ActionOutcome> + 'a>> {
    Box::pin(expect_in(d, target, check, timeout_ms, poll_ms))
}

async fn expect_in<D: Driver>(
    d: &mut D,
    target: &Target,
    check: Check<'_>,
    timeout_ms: u64,
    poll_ms: u64,
) -> ActionOutcome {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    d.set_deadline(Some(deadline));
    let out = keep_looking(d, target, check, timeout_ms, poll_ms, deadline).await;
    d.set_deadline(None);
    out
}

async fn keep_looking<D: Driver>(
    d: &mut D,
    target: &Target,
    check: Check<'_>,
    timeout_ms: u64,
    poll_ms: u64,
    deadline: Instant,
) -> ActionOutcome {
    // Whether any look has actually completed - a page that is merely slow
    // to satisfy the check is not the same failure as a browser that has
    // stopped answering, and the two must not be reported the same way.
    let mut looked = false;
    let mut last = STILL_LOOKING.to_string();
    // `at_most` passes on too few, so a page whose rows have not arrived
    // would pass it at once: it passes only once the same pass has held for
    // `table::SETTLE_MS`. The pass held so far, and since when.
    // An `expect_each` is settled the same way: a list still filling in
    // passes on the items drawn so far, so it passes only once its count
    // and its items have held for the same time. An `expect_order` passes
    // only once it kept passing with the very same items read, and an
    // `expect_position` once it kept passing with both boxes at rest
    // (`Read`).
    let settling = matches!(
        check,
        Check::CountBound(super::table::RowCount::AtMost(_)) | Check::Each { .. } | Check::Order(_) | Check::Position { .. }
    );
    let mut held: Option<(String, Read, Instant)> = None;
    loop {
        page::release(d).await;
        let mut read = Read::default();
        match look_reading(d, target, &check, &mut read).await {
            Ok(Ok(detail)) => {
                if !settling {
                    return ActionOutcome::passed(detail);
                }
                looked = true;
                // The hold goes on only while this look matches the one
                // before it: the same sentence and the same reading. It is
                // compared with the look before, not with the first of the
                // hold, so a page easing into place a fraction of a pixel a
                // look is at rest, where a fixed anchor would restart.
                let (read, since) = match &held {
                    Some((before, last_read, t)) if *before == detail && last_read.same(&read) => (read, *t),
                    _ => (read, Instant::now()),
                };
                if since.elapsed() >= Duration::from_millis(super::table::SETTLE_MS) {
                    return ActionOutcome::passed(detail);
                }
                held = Some((detail, read, since));
            }
            // A look the deadline cut short tells nothing new about a list
            // that has kept passing: the pass held so far stands (as it
            // does when `expect_position`'s or `at_most`'s look times out).
            Ok(Err(why)) if held.is_some() && why == super::each::TOO_SLOW => {
                looked = true;
            }
            Ok(Err(why)) => {
                looked = true;
                held = None;
                last = why;
            }
            // The page refusing mid-navigation is the page answering, just
            // between two documents - it counts as a completed look.
            Err(e) if e.is_transient() => {
                looked = true;
                held = None;
                last = e.to_string();
            }
            // No new information about the page: the browser did not
            // answer THIS call. Keep going; only the deadline decides
            // whether that is the wait ending or the browser's silence.
            Err(CdpError::Timeout { .. }) => {}
            Err(e) => return harness(e),
        }
        if Instant::now() >= deadline {
            // Still held when time ran out: what it held is the answer.
            if let Some((detail, _, _)) = held {
                return ActionOutcome::passed(detail);
            }
            return if looked {
                ActionOutcome::failed(format!("waited {timeout_ms}ms: {} {last}", target.describe()))
            } else {
                harness_timeout(timeout_ms, &target.describe())
            };
        }
        let mut poll = Duration::from_millis(poll_ms);
        if settling {
            let left = deadline.saturating_duration_since(Instant::now());
            poll = poll.max(Duration::from_millis(super::table::SETTLE_POLL_MS)).min(left);
        }
        d.idle(poll).await;
    }
}

/// `expect_text_moved` where the text on the page, or the one noted, came
/// from a password field: followed by the note's name.
pub const COUNT_OF_A_SECRET: &str = "expect_text_moved does not count a password field's text";

/// Said when a text `expect_text_moved` counts from holds no whole number: which one.
pub const NO_NUMBER_NOTED: &str = "the noted text has no number to count from";
/// See [`NO_NUMBER_NOTED`].
pub const NO_NUMBER_CURRENT: &str = "the current text has no number to count from";

/// The first whole number in `text`: an optional minus and its digits. A
/// thousands separator ends it (`1,000` reads as 1). ASCII digits only, as the
/// exported JS `/-?\d+/` reads them (a Unicode digit is not one).
pub fn first_integer(text: &str) -> Option<i64> {
    static NUMBER: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = NUMBER.get_or_init(|| regex::Regex::new(r"-?[0-9]+").expect("a fixed pattern"));
    re.find(text).and_then(|m| m.as_str().parse().ok())
}

/// `expect_text_moved`: the first number in `got` is the one in `noted` plus
/// `by`. Neither text is ever said, only the numbers.
fn count_moved(got: &str, noted: &str, by: i64, name: &str, what: &str) -> Result<String, String> {
    let was = first_integer(noted).ok_or_else(|| NO_NUMBER_NOTED.to_string())?;
    let now = first_integer(got).ok_or_else(|| NO_NUMBER_CURRENT.to_string())?;
    match was.checked_add(by) {
        Some(want) if want == now => Ok(format!("{what} counts {now}: {was} noted as \"{name}\", plus {by}")),
        Some(want) => Err(format!("expected {want} ({was} noted as \"{name}\", plus {by}) but saw {now}")),
        None => Err(NO_NUMBER_NOTED.to_string()),
    }
}
