//! One Auto Test script, as the raw `.spec.ts` the `/gen-test` stage of the
//! PHR-PLAYWRIGHT-AUTOMATION repo starts from - or the reason it cannot be
//! one.
//!
//! The app acts on the FIRST match of a selector while Playwright's strict
//! mode throws when an action or a single-element expectation matches
//! several, so every such locator ends in `.first()` unless the selector
//! already picks one (`nth`, or a Legacy `text=` which ends in `.last()`).
//! Counting (`expect_count`) never gets one.

mod steps;
mod words;

pub use steps::{checks_not_in_code, step_codes, StepCode, StepsCode};

use super::table_ts::tables_ts;
use super::ts::{lit, locator};
use crate::autorun::recipe::{origin_of, RecipeStep};
use crate::autorun::runner::WATCHED_DOWNLOAD_WAIT_MS;
use crate::autorun::CaseScript;
use crate::browser::actions::{page_goals, url_rule, Action, DropAt, TAB_WAIT_MS, WHEN_VISIBLE_FLOOR_MS, WHEN_VISIBLE_MS};
use crate::browser::expect::{READ_TEXT_JS, WRITTEN_TEXT_JS};
use crate::browser::keys;
use crate::browser::locator::Target;
use crate::browser::no_change::{COVERED_JS, DIALOGS_JS, MESSAGES_JS, STATE_JS, WAIT_MS as NO_CHANGE_WAIT_MS};
use crate::browser::position::READ_BOX_JS;
use crate::browser::table::{self, RowCount, SortAs, SortKind, TableCheck, SETTLE_MS, SETTLE_POLL_MS};
use crate::browser::timing::Timing;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Why a case cannot be written in Playwright, as a sentence for the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Untranslatable(pub String);

impl std::fmt::Display for Untranslatable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Untranslatable {}

type Res<T> = Result<T, Untranslatable>;

fn no<T>(s: impl Into<String>) -> Res<T> {
    Err(Untranslatable(s.into()))
}

/// A host the hand-over puts in place of another of the project's sites, so
/// that such an address is said in words and not written into code.
pub(crate) const OTHER_SITE: &str = "another-project-site.invalid";

/// What the hand-over puts in place of an address check that names only the
/// site: with the host gone it would pass on any address.
pub(crate) const SITE_ONLY: &str = "\u{E002}site-only";

pub struct RawSpecInput<'a> {
    pub script: &'a CaseScript,
    /// `suites/<seg>/test-cases/<stem>.md`
    pub md_path: String,
    pub feature_title: String,
    pub after_sign_in: &'a [RecipeStep],
    pub area_clicks: &'a [Target],
    /// For `return_to_area { area }`.
    pub area_clicks_by_name: &'a BTreeMap<String, Vec<Target>>,
    /// The case's own step action text, by step number.
    pub step_texts: &'a BTreeMap<i32, String>,
    /// The project's origins as `Recipe::origins()` gives them: the start
    /// address's first (it is Playwright's baseURL), then the allowed ones.
    pub origins: &'a [String],
    /// Why the case is left as `test.fixme`: a divergence waits for a
    /// person's ruling (`divergences::needs_ruling`). The body is still
    /// written, so the spec can be reviewed.
    pub fixme: Option<String>,
}

/// Every action of the script can be written as Playwright. It does not
/// see the sign-in recipe's `after_sign_in` (the script does not carry it);
/// `raw_spec` checks that too, and the named areas of `return_to_area`.
pub fn check(script: &CaseScript, origins: &[String]) -> Res<()> {
    for step in &script.steps {
        for a in &step.actions {
            check_action(a, origins)?;
        }
    }
    Ok(())
}

/// Text as `//` comment lines: split on every line break TypeScript knows,
/// so no part of it can run on as code.
fn comment_lines(text: &str) -> Vec<&str> {
    text.split(['\n', '\r', '\u{2028}', '\u{2029}']).collect()
}

fn check_action(a: &Action, origins: &[String]) -> Res<()> {
    match a {
        Action::CheckUrl { contains, equals: None, .. } if contains == SITE_ONLY => no(NAMES_ONLY_THE_SITE),
        Action::ExpectResponse { url_contains, .. } if url_contains == SITE_ONLY => no(NAMES_ONLY_THE_SITE),
        Action::ExpectTab { url_contains: Some(u), .. } if u == SITE_ONLY => no(NAMES_ONLY_THE_SITE),
        Action::ApiRequest { path, .. } if path.contains(OTHER_SITE) => no("another of the project's sites"),
        Action::Navigate { url } => goto_target("navigate", url, origins).map(|_| ()),
        Action::CheckText { .. }
        | Action::RememberUrl { .. }
        | Action::Reload
        | Action::ExpireSession
        | Action::ReturnToArea { .. }
        | Action::ExpectTab { .. }
        | Action::SwitchTab { .. }
        | Action::ExpectTabClosed { .. } => Ok(()),
        // An `equals` goes through the same address rules as a navigation.
        Action::CheckUrl { equals: Some(want), .. } => goto_target("check_url", want, origins).map(|_| ()),
        Action::CheckUrl { .. } => Ok(()),
        // Written as a manual check: the export has no database to ask.
        Action::ExpectDatabase { .. } => Ok(()),
        Action::PressKey { key, .. } => key_name(key).map(|_| ()),
        Action::ExpectEach { selector, child, .. } => {
            check_target(selector)?;
            child.as_ref().map_or(Ok(()), check_target)
        }
        Action::ExpectOrder { selector, .. } => check_target(selector),
        Action::Scroll { selector, within, .. } => {
            selector.iter().chain(within.iter()).try_for_each(check_target)
        }
        Action::ExpectStyle { colour: Some(_), .. } => no("expect_style colour cannot be written in Playwright"),
        Action::ExpectTextSeen { .. } => no("expect_text_seen cannot be written in Playwright"),
        Action::ExpectNoMessage { .. } => no("expect_no_message cannot be written in Playwright"),
        Action::ExpectPosition { selector, relative_to, .. } => {
            check_target(selector)?;
            check_target(relative_to)
        }
        Action::ExpectNoChange { selector, region, .. } => {
            check_target(selector)?;
            region.as_ref().map_or(Ok(()), check_target)
        }
        Action::PageUntil { next, until, until_all, .. } => {
            check_target(next)?;
            page_goals(until, until_all).into_iter().try_for_each(check_target)
        }
        Action::Click { selector }
        | Action::Hover { selector, .. }
        | Action::Fill { selector, .. }
        | Action::SelectOption { selector, .. }
        | Action::WaitFor { selector, .. }
        | Action::ExpectVisible { selector, .. }
        | Action::ExpectHidden { selector, .. }
        | Action::ExpectText { selector, .. }
        | Action::ExpectTextMoved { selector, .. }
        | Action::RememberText { selector, .. }
        | Action::ExpectContainsText { selector, .. }
        | Action::ExpectCount { selector, .. }
        | Action::ExpectAttribute { selector, .. }
        | Action::ExpectStyle { selector, .. }
        | Action::ExpectEnabled { selector, .. }
        | Action::ExpectDisabled { selector, .. }
        | Action::ExpectChecked { selector, .. }
        | Action::ExpectFocused { selector, .. } => check_target(selector),
        Action::Drag { from, to, position, .. } => {
            if matches!(position, Some(DropAt::Before | DropAt::After)) {
                return no("drag before/after has no Playwright equivalent");
            }
            check_target(from)?;
            check_target(to)
        }
        Action::WhenVisible { selector, then, .. }
        | Action::WhenHidden { selector, then, .. }
        | Action::RepeatWhileVisible { selector, then, .. } => {
            check_target(selector)?;
            then.iter().try_for_each(|a| check_action(a, origins))
        }
        Action::ExpectResponse { json, .. } => match json {
            Some(v) => match_json(v, "expect_response").map(|_| ()),
            None => Ok(()),
        },
        Action::ApiRequest { expect, .. } => match &expect.json {
            Some(v) => match_json(v, "api_request").map(|_| ()),
            None => Ok(()),
        },
        Action::OpenTab { name, url } => {
            if name == "main" {
                return no("open_tab of the main tab cannot be written in Playwright");
            }
            goto_target("open_tab", url, origins).map(|_| ())
        }
        Action::CloseTab { name } => {
            if name == "main" {
                return no("close_tab of the main tab cannot be written in Playwright");
            }
            Ok(())
        }
        Action::ExpectDownload { sheet, sheet_count, headers, cells, contains_text, pdf, .. } => {
            let field = if sheet.is_some() {
                Some("sheet")
            } else if sheet_count.is_some() {
                Some("sheet_count")
            } else if headers.is_some() {
                Some("headers")
            } else if cells.is_some() {
                Some("cells")
            } else if contains_text.is_some() {
                Some("contains_text")
            } else if pdf.is_some() {
                Some("pdf")
            } else {
                None
            };
            match field {
                Some(f) => no(format!(
                    "expect_download with {f} cannot be written in Playwright: Playwright here checks only the downloaded file's name"
                )),
                None => Ok(()),
            }
        }
        Action::Upload { .. } => no("upload cannot be written in Playwright: the generated spec has no access to the project's Test files"),
        Action::SignIn { .. } => no("sign_in cannot be written in Playwright: the generated spec signs in through the repo's own auth setup"),
        // The export expands every use before translating, as the runner does.
        Action::UseComponent { component, .. } => no(format!("use_component \"{component}\" cannot be written in Playwright unexpanded")),
        Action::ExpectDialog { .. } => {
            no("expect_dialog cannot be written in Playwright: Playwright answers dialogs with a handler, not a check at a place in the steps")
        }
        Action::ExpectRow { table, .. } | Action::ExpectNoRow { table, .. } | Action::ExpectSorted { table, .. } => {
            check_target(table)
        }
        // The app refuses any other mix of the three, so the export does too.
        Action::ExpectRowCount { table, equals, at_least, at_most, .. } => {
            table::row_count(*equals, *at_least, *at_most).map_err(Untranslatable)?;
            check_target(table)
        }
    }
}

const NAMES_ONLY_THE_SITE: &str = "the address check names only the site";

fn check_target(t: &Target) -> Res<()> {
    if matches!(t, Target::Chain(v) if v.is_empty()) {
        return no("an empty selector chain cannot be written in Playwright");
    }
    Ok(())
}

/// The whole raw spec for one case.
pub fn raw_spec(input: &RawSpecInput) -> Res<String> {
    check(input.script, input.origins)?;
    let mut em = Em::new(input);
    let used = every_action(input);
    let tabs = used.iter().any(opens_tabs);

    let _ = write!(em.out, "// spec: {}\n", one_line(&input.md_path));
    em.out.push_str("// seed: suites/_generated/seed.spec.ts\n\n");
    em.out.push_str("import { test, expect } from '@playwright/test';\n\n");
    // The page TCM runs at is 1280 x 720 unless the person changed it; the
    // spec then asks Playwright for the same page, so it sees what TCM saw.
    // At the default Playwright's own page is already that one.
    let page = crate::browser::viewport::current();
    if page != crate::browser::viewport::DEFAULT_PAGE {
        let _ = write!(
            em.out,
            "test.use({{ viewport: {{ width: {}, height: {} }}, deviceScaleFactor: 1 }});\n\n",
            page.width, page.height
        );
    }
    let _ = write!(em.out, "test.describe({}, () => {{\n", lit(&input.feature_title));
    let _ = write!(em.out, "  test({}, async ({{ page }}) => {{\n", lit(&input.script.title));
    // Playwright's conditional form: a single-string `test.fixme('...')`
    // is not a valid call signature in TypeScript.
    if let Some(reason) = &input.fixme {
        em.line(4, &format!("test.fixme(true, {});", lit(reason)));
    }

    em.line(4, "let cur = page;");
    em.preamble(&used);
    em.line(4, "await page.goto('/');");
    em.landing(4, input.area_clicks, "page")?;

    // A clean-up step runs whether the case's steps passed or failed, as
    // the app runs it: the steps go in a `try`, the clean-up in its
    // `finally`, in a `try` of its own whose error is noted, not thrown.
    let cleanup = input.script.cleanup_step();
    let at = if cleanup.is_some() { 6 } else { 4 };
    if cleanup.is_some() {
        em.out.push('\n');
        em.line(4, "try {");
    }
    let mut prev_mark: Option<String> = None;
    let unchecked = crate::autorun::unchecked::expectations(input.script);
    let notes = crate::autorun::unchecked::labelled_notes(input.script);
    for (i, step) in input.script.case_steps().enumerate() {
        if cleanup.is_none() || i > 0 {
            em.out.push('\n');
        }
        let n = step.step_number;
        match input.step_texts.get(&n) {
            Some(t) => em.line(at, &format!("// {n}. {}", one_line(t))),
            None => em.line(at, &format!("// {n}.")),
        }
        em.step_notes(n, at, &unchecked, &notes);
        if tabs {
            em.step_mark(n, at, &mut prev_mark);
        }
        em.block(n.to_string(), &step.actions, &[], at)?;
    }
    if let Some(step) = cleanup {
        let n = step.step_number;
        em.line(4, "} finally {");
        // The note as the report words it, a list's entries too.
        match notes.iter().find(|x| x.kind == crate::autorun::unchecked::NoteKind::CleanUp) {
            Some(note) => em.line(6, &one_line(&crate::autorun::unchecked::note_comment(note))),
            None => em.line(6, "// Clean-up"),
        }
        if tabs {
            // The marks of the steps above are the `try`'s own: the
            // clean-up counts the tabs it claims from its own start.
            em.step_mark(n, 6, &mut None);
        }
        // Its own error never replaces the steps' and never fails a spec
        // whose steps passed: the app never fails a case on its clean-up.
        em.line(6, "try {");
        em.block(n.to_string(), &step.actions, &[], 8)?;
        em.line(6, "} catch (e) {");
        em.line(8, "test.info().annotations.push({ type: 'cleanup-failed', description: String(e) });");
        em.line(6, "}");
        em.line(4, "}");
    }

    em.out.push_str("  });\n});\n");
    Ok(em.out)
}

/// Comment text must stay on its line: a line terminator would end the
/// comment (U+2028 and U+2029 are line terminators in JavaScript).
fn one_line(s: &str) -> String {
    s.chars().map(|c| if matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}') { ' ' } else { c }).collect()
}

/// `a`, and what a guard or a loop holds, in order.
fn walk(a: &Action, out: &mut Vec<Action>) {
    out.push(a.clone());
    if let Action::WhenVisible { then, .. } | Action::WhenHidden { then, .. } | Action::RepeatWhileVisible { then, .. } = a {
        then.iter().for_each(|t| walk(t, out));
    }
}

/// Every action the spec can play: the recipe's `after_sign_in`, then the
/// script's steps, with what a `when_visible` guards included.
fn every_action(input: &RawSpecInput) -> Vec<Action> {
    let mut out = Vec::new();
    for a in input.after_sign_in.iter().map(recipe_action) {
        walk(&a, &mut out);
    }
    for s in &input.script.steps {
        s.actions.iter().for_each(|a| walk(a, &mut out));
    }
    out
}

/// `open_tab` marks its page claimed, so it needs the collector too.
fn opens_tabs(a: &Action) -> bool {
    matches!(a, Action::ExpectTab { .. } | Action::OpenTab { .. })
}

/// The app's own text reader (`READ_TEXT_JS`) as a TypeScript function of
/// the element, one line per entry: the body is the constant's, word for
/// word; only `this` is given a type, so the spec type-checks.
pub fn read_text_ts(indent: usize) -> Vec<String> {
    let typed = READ_TEXT_JS.replacen("function() {", "function (this: HTMLElement) {", 1);
    assert!(typed != READ_TEXT_JS, "READ_TEXT_JS no longer starts with `function() {{`");
    let pad = " ".repeat(indent);
    let mut lines: Vec<String> = typed.lines().map(|l| format!("{pad}{l}")).collect();
    if let Some(first) = lines.first_mut() {
        *first = format!("{pad}const readText = (e: Element) => ({}", first.trim_start());
    }
    if let Some(last) = lines.last_mut() {
        last.push_str(").call(e as HTMLElement);");
    }
    lines
}

/// `noChangeState`, `openDialogs`, `shownMessages`, `coveredBy` and `newTexts`
/// as TypeScript, built from `STATE_JS`, `DIALOGS_JS`, `MESSAGES_JS` and
/// `COVERED_JS` as [`read_text_ts`] builds `readText`: the bodies are the
/// constants', word for word; only `this` is given a type. Emitted once per
/// spec that uses `expect_no_change`.
pub fn no_change_ts(indent: usize) -> Vec<String> {
    let pad = " ".repeat(indent);
    // `const <name> = <head><js body><tail>`; `typed` gives `this` its type.
    let wrap = |js: &str, name: &str, head: &str, tail: &str, typed: bool| -> Vec<String> {
        let body = if typed {
            let t = js.replacen("function() {", "function (this: HTMLElement) {", 1);
            assert!(t != js, "{name}'s source no longer starts with `function() {{`");
            t
        } else {
            assert!(js.starts_with("function() {"), "{name}'s source no longer starts with `function() {{`");
            js.to_string()
        };
        let mut lines: Vec<String> = body.lines().map(|l| format!("{pad}{l}")).collect();
        if let Some(first) = lines.first_mut() {
            *first = format!("{pad}const {name} = {head}{}", first.trim_start());
        }
        if let Some(last) = lines.last_mut() {
            last.push_str(tail);
        }
        lines
    };
    let mut lines = wrap(STATE_JS, "noChangeState", "(e: Element) => (", ").call(e as HTMLElement);", true);
    lines.extend(wrap(DIALOGS_JS, "openDialogs", "() => (", ")();", false));
    lines.extend(wrap(MESSAGES_JS, "shownMessages", "() => (", ")();", false));
    lines.extend(wrap(COVERED_JS, "coveredBy", "(e: Element) => (", ").call(e as HTMLElement);", true));
    // The app's `no_change::new_texts`.
    for l in [
        "const newTexts = (before: string[], after: string[]): string[] => {",
        "  const had = new Map<string, number>();",
        "  for (const t of before) had.set(t, (had.get(t) ?? 0) + 1);",
        "  return after.filter((t) => {",
        "    const n = had.get(t) ?? 0;",
        "    if (n > 0) { had.set(t, n - 1); return false; }",
        "    return true;",
        "  });",
        "};",
    ] {
        lines.push(format!("{pad}{l}"));
    }
    lines
}

/// The text as written in the page (`WRITTEN_TEXT_JS`: textContent, which
/// CSS `text-transform` does not change) as a TypeScript function of the
/// element, built as [`read_text_ts`] builds `readText`.
pub fn read_written_ts(indent: usize) -> Vec<String> {
    let typed = WRITTEN_TEXT_JS.replacen("function() {", "function (this: HTMLElement) {", 1);
    assert!(typed != WRITTEN_TEXT_JS, "WRITTEN_TEXT_JS no longer starts with `function() {{`");
    let pad = " ".repeat(indent);
    let mut lines: Vec<String> = typed.lines().map(|l| format!("{pad}{l}")).collect();
    if let Some(first) = lines.first_mut() {
        *first = format!("{pad}const readWritten = (e: Element) => ({}", first.trim_start());
    }
    if let Some(last) = lines.last_mut() {
        last.push_str(").call(e as HTMLElement);");
    }
    lines
}

/// The app's rule for the text a check compares, in TypeScript
/// (`expect::text_as_case`): the drawn text when it holds; else the text as
/// written in the page when only its letter case differs from the drawn one
/// and it holds; else the drawn text. `want` is already collapsed.
pub const AS_CASE_TS: &str = "const asCase = (drawn: string, written: string, want: string, whole: boolean): string => {\n  const holds = (t: string) => (whole ? t === want : t.includes(want));\n  if (holds(drawn)) return drawn;\n  return written.toLowerCase() === drawn.toLowerCase() && holds(written) ? written : drawn;\n};";

/// The app's own box reader (`READ_BOX_JS`) as a TypeScript function of the
/// element, one line per entry: the body is the constant's, word for word
/// (its frame walk - each frame element's corner, border and padding - is
/// what puts a box in the top window); only `this` and the frame walk's
/// `win` are given a type, so the spec type-checks. Playwright's own
/// `boundingBox()` is not used: it moves a box by the frame element's
/// border box, leaving the frame's border and padding out.
pub fn read_box_ts(indent: usize) -> Vec<String> {
    let typed = READ_BOX_JS.replacen("function() {", "function (this: Element) {", 1);
    assert!(typed != READ_BOX_JS, "READ_BOX_JS no longer starts with `function() {{`");
    let walked = typed.replacen(
        "let win = this.ownerDocument.defaultView;",
        "let win: Window | null = this.ownerDocument.defaultView;",
        1,
    );
    assert!(walked != typed, "READ_BOX_JS no longer starts its frame walk with `let win = ...defaultView;`");
    let pad = " ".repeat(indent);
    let mut lines: Vec<String> = walked.lines().map(|l| format!("{pad}{l}")).collect();
    if let Some(first) = lines.first_mut() {
        *first = format!("{pad}const readBox = (e: Element) => ({}", first.trim_start());
    }
    if let Some(last) = lines.last_mut() {
        last.push_str(").call(e);");
    }
    lines
}

/// `expect_position`'s rule, written once per spec that uses it: the same
/// as `browser::position::holds` and the element checks around it in
/// `browser::expect` - one element each (none and several are different
/// failures), a box of no size is nowhere, a pixel of give (`t`), and a
/// corner is being inside with the centre in that quarter, a centre within
/// a pixel of a midline counting for both halves; the centred relations
/// give two pixels and the aligned ones a pixel. Answers why not, or what
/// it read: both boxes, which `settle` holds against the look before it
/// (a box more than a pixel off it restarts the hold). `CENTRE_TOL` stands
/// for `position::CENTRE_TOLERANCE_PX`, written in when the spec is
/// emitted. Needs `readBox` above it.
pub const PLACED_TS: &str = r#"const placed = async (a: ReturnType<typeof page.locator>, b: ReturnType<typeof page.locator>, relation: string): Promise<string | { read: string; boxes: number[] }> => {
  const found: { x: number; y: number; w: number; h: number }[] = [];
  for (const [who, loc] of [['the element', a], ['the reference element', b]] as const) {
    const n = await loc.count();
    if (n === 0) return `${who} is not on the page`;
    if (n > 1) return `${who} matched ${n} elements, not one`;
    const box = await loc.evaluate(readBox, undefined, { timeout: left() });
    if (box.w <= 0 || box.h <= 0) return `${who} is drawn at no size, so it has no place`;
    found.push(box);
  }
  const [p, q] = found;
  const t = 1;
  const inside = p.x >= q.x - t && p.y >= q.y - t && p.x + p.w <= q.x + q.w + t && p.y + p.h <= q.y + q.h + t;
  const cx = p.x + p.w / 2;
  const cy = p.y + p.h / 2;
  const mx = q.x + q.w / 2;
  const my = q.y + q.h / 2;
  let ok = false;
  switch (relation) {
    case 'left_of':
      ok = p.x + p.w <= q.x + t;
      break;
    case 'right_of':
      ok = p.x >= q.x + q.w - t;
      break;
    case 'above':
      ok = p.y + p.h <= q.y + t;
      break;
    case 'below':
      ok = p.y >= q.y + q.h - t;
      break;
    case 'inside':
      ok = inside;
      break;
    case 'in_top_left':
      ok = inside && cx <= mx + t && cy <= my + t;
      break;
    case 'in_top_right':
      ok = inside && cx >= mx - t && cy <= my + t;
      break;
    case 'in_bottom_left':
      ok = inside && cx <= mx + t && cy >= my - t;
      break;
    case 'in_bottom_right':
      ok = inside && cx >= mx - t && cy >= my - t;
      break;
    case 'centred_in':
      ok = Math.abs(cx - mx) <= CENTRE_TOL;
      break;
    case 'centred_vertically_in':
      ok = Math.abs(cy - my) <= CENTRE_TOL;
      break;
    case 'left_aligned_with':
      ok = Math.abs(p.x - q.x) <= t;
      break;
    case 'right_aligned_with':
      ok = Math.abs(p.x + p.w - (q.x + q.w)) <= t;
      break;
    case 'top_aligned_with':
      ok = Math.abs(p.y - q.y) <= t;
      break;
  }
  if (!ok) {
    const at = (r: { x: number; y: number; w: number; h: number }) => `(${Math.round(r.x)}, ${Math.round(r.y)}) ${Math.round(r.w)}x${Math.round(r.h)}`;
    return `${relation} does not hold: it is at ${at(p)}, and the reference at ${at(q)}`;
  }
  return { read: '', boxes: [p.x, p.y, p.w, p.h, q.x, q.y, q.w, q.h] };
};"#;

/// Whitespace runs as one space, ends trimmed - what the app does to both
/// sides of a text check.
fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn sanitize(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect()
}

fn tab_ref(name: &str) -> String {
    if name == "main" {
        "page".to_string()
    } else {
        format!("tab_{}", sanitize(name))
    }
}

/// Tabs the script or the recipe's `after_sign_in` gives a name to
/// (`expect_tab`, `open_tab`), once each, in the order they first appear.
fn tab_names(used: &[Action]) -> Vec<String> {
    let mut out = Vec::new();
    for a in used {
        if let Action::ExpectTab { name, .. } | Action::OpenTab { name, .. } = a {
            let s = sanitize(name);
            if !out.contains(&s) {
                out.push(s);
            }
        }
    }
    out
}

// ---------------------------------------------------------------------
// Locators

fn wants_first(t: &Target) -> bool {
    match t {
        Target::Legacy(c) => !c.starts_with("text="),
        Target::One(s) => s.nth.is_none(),
        Target::Chain(v) => v.last().is_some_and(|s| s.nth.is_none()),
    }
}

/// A locator for an action or a single-element expectation.
fn one(t: &Target) -> String {
    let base = locator("cur", t);
    if wants_first(t) {
        format!("{base}.first()")
    } else {
        base
    }
}

/// `one`, except that a plain-string selector keeps every match: the app's
/// forced look (`expect_no_change`) refuses a selector that matches several,
/// and so does Playwright's strict mode when the locator is not narrowed.
fn strict_one(t: &Target) -> String {
    match t {
        Target::Legacy(_) => locator("cur", t),
        _ => one(t),
    }
}

/// A selector that also matches what cannot be seen is waited for as
/// merely there.
fn matches_hidden(t: &Target) -> bool {
    match t {
        Target::Legacy(_) => false,
        Target::One(s) => s.visible == Some(false),
        Target::Chain(v) => v.last().is_some_and(|s| s.visible == Some(false)),
    }
}

/// The same selector, with its last step made to match only what can be seen.
fn visible_only(t: &Target) -> Target {
    let mut t = t.clone();
    match &mut t {
        Target::Legacy(_) => {}
        Target::One(s) => s.visible = None,
        Target::Chain(v) => {
            if let Some(s) = v.last_mut() {
                s.visible = None;
            }
        }
    }
    t
}

fn wait_opts(t: &Target, timeout: u32) -> String {
    if matches_hidden(t) {
        format!("{{ state: 'attached', timeout: {timeout} }}")
    } else {
        format!("{{ timeout: {timeout} }}")
    }
}

/// How long an expectation looks: its own `timeout_ms`, else the app's
/// default (`Timing::expect_ms`, what `actions::wait` and `expect_response`
/// fall back to) - never Playwright's shorter 5 s default.
fn expect_timeout(own: Option<u32>) -> u64 {
    own.map(u64::from).unwrap_or_else(|| Timing::default().expect_ms)
}

/// The roles that are a checked state themselves.
const BOX_ROLES: [&str; 5] = ["checkbox", "radio", "switch", "menuitemcheckbox", "menuitemradio"];

/// What `expect_checked` asks `toBeChecked` about. Auto Test reads the one box
/// inside a wrapper (a switch drawn as a label or a div around its input), but
/// Playwright rejects `toBeChecked` on anything that is not a checkbox, a
/// radio or an `aria-checked` widget. The export cannot see the page, so it
/// goes inside only when the locator is positively not a box itself: a role
/// that is not a checked-state role. Text (a `<label for>` is read through
/// its control by the app, and `toBeChecked` retargets it the same way), a
/// css and a plain-string selector give no hint (`#agree` may be the input or
/// its wrapper), so they are asked as written, as before.
fn checkable(t: &Target) -> String {
    let own = one(t);
    let wrapper = t.links().last().is_some_and(|s| match (&s.role, &s.css, &s.text) {
        (Some(role), _, _) => !BOX_ROLES.contains(&role.to_lowercase().as_str()),
        _ => false,
    });
    if wrapper {
        format!("{own}.locator('input[type=checkbox],input[type=radio],[aria-checked]')")
    } else {
        own
    }
}

fn call(name: &str, args: &[String], timeout: Option<u32>) -> String {
    let mut all: Vec<String> = args.to_vec();
    all.push(format!("{{ timeout: {} }}", expect_timeout(timeout)));
    format!("{name}({})", all.join(", "))
}

fn poll_opts(timeout: Option<u32>) -> String {
    format!(", {{ timeout: {} }}", expect_timeout(timeout))
}

/// What `toHaveCSS` compares an `expect_style` value with, as Auto Test
/// compares it (`browser::style`): a colour as the rgb() the browser
/// reports; a quoted value as written; any other value as a pattern that
/// ignores case - the whole value for `equals` and `not_equals`
/// (`whole`), anywhere in it for `contains`. As Auto Test makes each run
/// of spaces one, the pattern takes any run of spaces where the value has
/// one, and any spaces around a comma.
fn css_value(want: &str, whole: bool) -> String {
    let normal = crate::browser::style::normal(want);
    let colour = crate::browser::style::colour(want).is_some();
    if (colour || normal.contains(['"', '\''])) && whole {
        return lit(&normal);
    }
    let mut pattern = String::new();
    let mut after_comma = false;
    for c in normal.chars() {
        match c {
            ',' => pattern.push_str(r"\s*,"),
            ' ' if after_comma => pattern.push_str(r"\s*"),
            ' ' => pattern.push_str(r"\s+"),
            c => pattern.push_str(&escape_regex(&c.to_string())),
        }
        after_comma = c == ',';
    }
    let source = if whole { format!("^{pattern}$") } else { pattern };
    let flags = if normal.contains(['"', '\'']) { "" } else { ", 'i'" };
    format!("new RegExp({}{flags})", lit(&source))
}

/// Escape for a RegExp source built with `new RegExp(<lit>)`.
fn escape_regex(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        if "\\^$.*+?()[]{}|/-".contains(c) {
            o.push('\\');
        }
        o.push(c);
    }
    o
}

fn glob_regex(s: &str) -> String {
    let mut o = String::from("^");
    for c in s.chars() {
        if c == '*' {
            o.push_str(".*");
        } else {
            o.push_str(&escape_regex(&c.to_string()));
        }
    }
    o.push('$');
    o
}

/// A script's address as a page address. A `/` path stays as it is; a full
/// address on the project's start origin (Playwright's baseURL, the first of
/// `origins`) becomes its path, query and hash; one on another allowed origin
/// stays a full address (`page.goto` takes one). Anything else - an origin
/// the project does not list, `//host`, `file:` or another scheme, a bare
/// relative address - would behave differently in the exported spec.
fn goto_target(kind: &str, url: &str, origins: &[String]) -> Res<String> {
    let u = url.trim();
    if u.starts_with('/') && !u.starts_with("//") {
        return Ok(u.to_string());
    }
    if u.contains("://") && !u.starts_with("//") {
        let Some(o) = origin_of(u) else {
            return no(format!("{kind} to \"{u}\" cannot be written in Playwright: it is not an http(s) address"));
        };
        if !origins.contains(&o) {
            return no(format!("{kind} to \"{u}\" cannot be written in Playwright: {o} is not one of the project's origins"));
        }
        if origins.first() != Some(&o) {
            return Ok(u.to_string());
        }
        let rest = &u[u.find("://").unwrap_or(0) + 3..];
        return Ok(match rest.find(['/', '?', '#']) {
            Some(j) if rest[j..].starts_with('/') => rest[j..].to_string(),
            Some(j) => format!("/{}", &rest[j..]),
            None => "/".to_string(),
        });
    }
    if u.starts_with("//") || u.to_ascii_lowercase().starts_with("file:") {
        return no(format!(
            "{kind} to \"{u}\" cannot be written in Playwright: only an http(s) address on the project's origins or a path starting with / can"
        ));
    }
    no(format!("{kind} to \"{u}\" cannot be written in Playwright: only a path starting with / or a full address on the project's origins can"))
}

/// The expected body of a `toMatchObject`, which compares objects and lists
/// only: a single value at the top cannot be written as one.
fn match_json(v: &Value, kind: &str) -> Res<String> {
    if !(v.is_object() || v.is_array()) {
        return no(format!(
            "{kind} json that is a single value ({v}) cannot be written in Playwright: Playwright's toMatchObject compares only objects and lists"
        ));
    }
    ts_json(v, kind)
}

/// A JSON value as a TypeScript object literal; every string through `lit`.
fn ts_json(v: &Value, kind: &str) -> Res<String> {
    Ok(match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => lit(s),
        Value::Array(items) => {
            if items.iter().any(Value::is_object) {
                return no(format!("{kind} json with a list of objects is compared differently by Playwright"));
            }
            let parts: Res<Vec<String>> = items.iter().map(|i| ts_json(i, kind)).collect();
            format!("[{}]", parts?.join(", "))
        }
        Value::Object(m) => {
            if m.is_empty() {
                "{}".into()
            } else {
                let parts: Res<Vec<String>> =
                    m.iter().map(|(k, v)| ts_json(v, kind).map(|t| format!("{}: {t}", lit(k)))).collect();
                format!("{{ {} }}", parts?.join(", "))
            }
        }
    })
}

/// The combination as Playwright names it, read the way the app reads it
/// (`keys::parse`: parts trimmed, modifiers in any case).
fn key_name(key: &str) -> Res<String> {
    let combo = keys::parse(key).map_err(Untranslatable)?;
    let mut parts: Vec<&str> =
        combo.modifiers.iter().map(|m| if m.name() == "Ctrl" { "Control" } else { m.name() }).collect();
    parts.push(combo.key_name());
    Ok(parts.join("+"))
}

// ---------------------------------------------------------------------
// Emission

/// An `expect_response` that judges when its request started (`not_before_ms` or `started_within_ms`).
fn is_timed(a: &Action) -> bool {
    matches!(a, Action::ExpectResponse { not_before_ms, started_within_ms, .. }
        if not_before_ms.is_some() || started_within_ms.is_some())
}

/// An `expect_response` that fails a step whose top frame loaded a new document.
fn is_same_document(a: &Action) -> bool {
    matches!(a, Action::ExpectResponse { same_document: true, .. })
}

/// Whether any of the actions, the ones inside a `when_visible` or `repeat_while_visible` included, holds `pred`.
fn any_in(actions: &[Action], pred: &dyn Fn(&Action) -> bool) -> bool {
    actions.iter().any(|a| match a {
        Action::WhenVisible { then, .. } | Action::WhenHidden { then, .. } | Action::RepeatWhileVisible { then, .. } => any_in(then, pred),
        _ => pred(a),
    })
}

/// How many `expect_response` the actions arm, the ones inside a `when_visible` or `repeat_while_visible`
/// included.
fn responses_in(actions: &[Action]) -> usize {
    actions
        .iter()
        .map(|a| match a {
            Action::ExpectResponse { .. } => 1,
            Action::WhenVisible { then, .. } | Action::WhenHidden { then, .. } | Action::RepeatWhileVisible { then, .. } => responses_in(then),
            _ => 0,
        })
        .sum()
}

#[derive(Default)]
struct Counters {
    resp: usize,
    dl: usize,
    api: usize,
}

struct Em<'a> {
    out: String,
    input: &'a RawSpecInput<'a>,
    /// Names the variables of the block being written: the step number, or
    /// `x<k>` for what is not a step.
    scope: String,
    cnt: Counters,
    blocks: usize,
    /// The mark an `expect_tab` counts opened tabs from: the start of the
    /// step before the current one (the app claims the newest unnamed tab
    /// opened since the PREVIOUS step began), or of the current step for
    /// the first.
    tab_from: String,
}

impl<'a> Em<'a> {
    fn new(input: &'a RawSpecInput<'a>) -> Em<'a> {
        Em { out: String::new(), input, scope: String::new(), cnt: Counters::default(), blocks: 0, tab_from: "0".into() }
    }
}

impl Em<'_> {
    /// What the actions in `used` need declared before the first of them:
    /// the noted addresses and texts, the helpers and the tabs.
    fn preamble(&mut self, used: &[Action]) {
        let uses = |pred: &dyn Fn(&Action) -> bool| used.iter().any(pred);
        // The addresses a `remember_url` notes, for a later `same_as`.
        if uses(&|a| matches!(a, Action::RememberUrl { .. })) {
            self.line(4, "const notedUrls: Record<string, string> = {};");
        }
        // The texts a `remember_text` notes, for a later `same_as`.
        if uses(&|a| matches!(a, Action::RememberText { .. })) {
            self.line(4, "const notedTexts: Record<string, string> = {};");
        }
        // The app's text reader: `expect_text`, `expect_contains_text`, an
        // `expect_each` that reads text and an `expect_order`.
        if uses(&|a| {
            matches!(
                a,
                Action::ExpectText { .. }
                    | Action::ExpectTextMoved { .. }
                    | Action::RememberText { .. }
                    | Action::ExpectContainsText { .. }
                    | Action::ExpectOrder { .. }
                    | Action::ExpectEach { attribute: None, visible: false, .. }
            )
        }) {
            self.read_text();
        }
        // The text as written in the page, for the two checks that accept it
        // when CSS draws the words in other capitals.
        if uses(&|a| matches!(a, Action::ExpectText { equals: Some(_), .. } | Action::ExpectContainsText { .. })) {
            self.read_written();
        }
        if uses(&|a| {
            matches!(a, Action::ExpectRow { .. } | Action::ExpectNoRow { .. } | Action::ExpectSorted { .. } | Action::ExpectRowCount { .. })
        }) {
            for l in tables_ts(4) {
                self.out.push_str(&l);
                self.out.push('\n');
            }
        }
        if uses(&|a| matches!(a, Action::ExpectCount { at_most: Some(_), .. })) {
            self.still_count();
        }
        // The three checks that pass only once they have held still.
        if uses(&|a| matches!(a, Action::ExpectEach { .. } | Action::ExpectOrder { .. } | Action::ExpectPosition { .. })) {
            self.settle_helper();
        }
        if uses(&|a| matches!(a, Action::ExpectEach { attribute: None, visible: false, .. })) {
            self.saw();
        }
        if uses(&|a| matches!(a, Action::ExpectPosition { .. })) {
            self.placed();
        }
        // What `expect_no_change` compares, once.
        if uses(&|a| matches!(a, Action::ExpectNoChange { .. })) {
            for l in no_change_ts(4) {
                self.out.push_str(&l);
                self.out.push('\n');
            }
        }
        if used.iter().any(opens_tabs) {
            self.collector();
        }
        if uses(&|a| matches!(a, Action::ExpectResponse { .. })) {
            self.request_log(uses(&is_timed));
        }
        // When a request started, and which document a page is: only for the checks that ask.
        if uses(&is_timed) {
            self.started_ok();
        }
        if uses(&is_same_document) {
            self.doc_of();
        }
        for name in tab_names(used) {
            self.line(4, &format!("let tab_{name}: typeof page;"));
        }
    }

    /// What a step says above its actions: each expectation the script
    /// leaves unchecked, and its area-walk note.
    fn step_notes(
        &mut self,
        step: i32,
        indent: usize,
        unchecked: &[crate::autorun::unchecked::UncheckedExpectation],
        notes: &[crate::autorun::unchecked::LabelledNote],
    ) {
        for e in unchecked.iter().filter(|e| e.step == step) {
            self.line(indent, &one_line(&crate::autorun::unchecked::todo_line(e)));
        }
        for note in notes.iter().filter(|x| x.step == step && x.kind != crate::autorun::unchecked::NoteKind::CleanUp) {
            self.line(indent, &one_line(&crate::autorun::unchecked::note_comment(note)));
        }
    }

    /// Where the step's own tabs start, and the mark its `expect_tab` counts
    /// from: the previous step's, or this one when `prev` is none.
    fn step_mark(&mut self, step: i32, indent: usize, prev: &mut Option<String>) {
        let mark = format!("mark{step}");
        self.line(indent, &format!("const {mark} = opened.length;"));
        self.tab_from = prev.clone().unwrap_or_else(|| mark.clone());
        *prev = Some(mark);
    }

    fn line(&mut self, indent: usize, s: &str) {
        for _ in 0..indent {
            self.out.push(' ');
        }
        self.out.push_str(s);
        self.out.push('\n');
    }

    /// After a visit of the home page: the URL check, the recipe's
    /// `after_sign_in`, then the area's menu clicks.
    fn landing(&mut self, indent: usize, area: &[Target], on: &str) -> Res<()> {
        self.line(indent, &format!("await expect({on}).toHaveURL(/\\/hr\\/home\\/index/);"));
        let actions: Vec<Action> = self.input.after_sign_in.iter().map(recipe_action).collect();
        self.blocks += 1;
        let scope = format!("x{}", self.blocks);
        self.block(scope, &actions, &[], indent)?;
        for t in area {
            self.line(indent, &format!("await {}.click();", one(t)));
        }
        Ok(())
    }

    /// The app's text reader, for `expect_text` and `expect_contains_text`.
    fn read_text(&mut self) {
        for l in read_text_ts(4) {
            self.out.push_str(&l);
            self.out.push('\n');
        }
    }

    /// The text as written in the page, and the app's rule for choosing
    /// between it and the drawn text, for `expect_text` (equals) and
    /// `expect_contains_text`. `asCase` goes out verbatim (`AS_CASE_TS`).
    fn read_written(&mut self) {
        for l in read_written_ts(4) {
            self.out.push_str(&l);
            self.out.push('\n');
        }
        self.line(4, AS_CASE_TS);
    }

    /// `expect_count` with `at_most` passes on too few, so it is not a poll:
    /// the app's own loop (`expect::keep_looking`) - the count must stay at
    /// or under the bound, the same, for `SETTLE_MS`, or time runs out on a
    /// pass still held - written once as `stillCount`, which answers the
    /// count the spec then compares.
    fn still_count(&mut self) {
        let poll = SETTLE_POLL_MS.to_string();
        let settle = SETTLE_MS.to_string();
        for l in [
            "const stillCount = async (loc: ReturnType<typeof page.locator>, most: number, timeout: number): Promise<number> => {",
            "  const end = Date.now() + timeout;",
            "  let held = -1;",
            "  let since = 0;",
            "  for (;;) {",
            "    const n = await loc.count();",
            "    if (n > most) {",
            "      held = -1;",
            "    } else {",
            "      if (n !== held) {",
            "        held = n;",
            "        since = Date.now();",
            "      }",
            "      if (Date.now() - since >= SETTLE) return n;",
            "    }",
            "    if (Date.now() >= end) return held === -1 ? n : held;",
            "    await new Promise((r) => setTimeout(r, Math.min(POLL, Math.max(0, end - Date.now()))));",
            "  }",
            "};",
        ] {
            self.line(4, &l.replace("SETTLE", &settle).replace("POLL", &poll));
        }
    }

    /// `expect_each`, `expect_order` and `expect_position` pass only once
    /// the same pass has held for `SETTLE_MS` (`expect::keep_looking`), so
    /// they are not a poll: `settle` looks every `SETTLE_POLL_MS`, a look
    /// that fails (or throws, an item re-rendered under it) starts the hold
    /// over, a look that differs from the look before it - the
    /// item count, the texts read, a box more than a pixel off it - restarts
    /// it too, and a pass still held at the deadline passes - also when the
    /// look that reached the deadline was cut off by it, as the app's loop
    /// keeps a pass through a look that ran out of time. It answers why not,
    /// or null. `left` is what every call of a look may take: two seconds,
    /// or what the check has left, so a page that stopped answering cannot
    /// carry a look of many items far past the check's timeout.
    fn settle_helper(&mut self) {
        let poll = SETTLE_POLL_MS.to_string();
        let settle = SETTLE_MS.to_string();
        for l in [
            "let lookEnd = 0;",
            "const left = () => Math.max(1, Math.min(2000, lookEnd - Date.now()));",
            "type Held = { read: string; boxes?: number[] };",
            "const settle = async (look: () => Promise<string | Held>, timeout: number): Promise<string | null> => {",
            "  const end = Date.now() + timeout;",
            "  lookEnd = end;",
            "  let held: Held | null = null;",
            "  let since = 0;",
            "  let last = 'it was not looked at';",
            "  for (;;) {",
            "    let cut = false;",
            "    const got = await look().catch((e: Error) => {",
            "      cut = Date.now() >= end;",
            "      return String(e.message).split('\\n')[0];",
            "    });",
            "    if (typeof got === 'string') {",
            "      if (!(cut && held !== null)) {",
            "        held = null;",
            "        last = got;",
            "      }",
            "    } else {",
            "      const was = held;",
            "      const before = was?.boxes ?? [];",
            "      const boxes = got.boxes ?? [];",
            "      const same = was !== null && was.read === got.read && before.length === boxes.length && before.every((v, i) => Math.abs(v - boxes[i]) <= 1);",
            "      held = got;",
            "      if (!same) since = Date.now();",
            "      if (Date.now() - since >= SETTLE) return null;",
            "    }",
            "    if (Date.now() >= end) return held === null ? last : null;",
            "    await new Promise((r) => setTimeout(r, Math.min(POLL, Math.max(0, end - Date.now()))));",
            "  }",
            "};",
        ] {
            self.line(4, &l.replace("SETTLE", &settle).replace("POLL", &poll));
        }
    }

    /// What a failure of an `expect_each` that reads text shows of the text:
    /// never a form control's value (a password's included) - the run names
    /// such an item by its label instead.
    fn saw(&mut self) {
        for l in [
            "const saw = async (el: ReturnType<typeof page.locator>, got: string | null): Promise<string> =>",
            "  (await el.evaluate((e: Element) => e instanceof HTMLInputElement || e instanceof HTMLTextAreaElement, undefined, { timeout: left() })) ? '(a field)' : JSON.stringify(got);",
        ] {
            self.line(4, l);
        }
    }

    /// The app's box reader, then `expect_position`'s rule.
    fn placed(&mut self) {
        for l in read_box_ts(4) {
            self.out.push_str(&l);
            self.out.push('\n');
        }
        let tolerance = crate::browser::position::CENTRE_TOLERANCE_PX.to_string();
        for l in PLACED_TS.lines() {
            self.line(4, &l.replace("CENTRE_TOL", &tolerance));
        }
    }

    /// The tabs the page opens, as they open, for `expect_tab` to claim.
    fn collector(&mut self) {
        for l in [
            "const opened: (typeof page)[] = [];",
            "const claimed = new Set<typeof page>();",
            "page.context().on('page', p => { opened.push(p); });",
            "const nextTab = async (from: number, timeout: number) => {",
            "  const end = Date.now() + timeout;",
            "  for (;;) {",
            "    const fresh = opened.slice(from).filter(p => !claimed.has(p));",
            "    if (fresh.length > 0) {",
            "      const p = fresh[fresh.length - 1];",
            "      claimed.add(p);",
            "      return p;",
            "    }",
            "    if (Date.now() >= end) {",
            "      throw new Error(`No new tab opened within ${timeout} ms`);",
            "    }",
            "    await page.waitForTimeout(100);",
            "  }",
            "};",
        ] {
            self.line(4, l);
        }
    }

    /// The requests the page sends, in the order they are sent, for `expect_response` to take from:
    /// each with whether it is still going, finished (a redirect's own answer included) or failed, and
    /// the page that sent it. `nextResponse` is the app's `api_checks::pick_in_order`: of the
    /// step's requests that match and that no earlier check took, the OLDEST that has finished (so
    /// the export takes them in the order they were sent, not the order the answers arrive), waiting
    /// only while none has; one the page cancelled is passed over while a later one matches, and a lone
    /// cancelled one is given a second in case the page sends it again. `early`: some check times its request,
    /// so the wait takes a function to judge the request it is about to give up on (see `started_ok`); a timed
    /// check also takes the request that STARTED first (`api_checks::pick_timed`) and waits for it if it is
    /// still going, where an untimed one takes the oldest that has finished.
    fn request_log(&mut self, early: bool) {
        for l in [
            "type Req = Awaited<ReturnType<typeof page.waitForRequest>>;",
            "const sent: { request: Req; from: unknown; state: 'going' | 'done' | 'failed'; error: string }[] = [];",
            "page.context().on('request', r => {",
            "  if (r.redirectedFrom()) { return; }",
            "  let from: unknown = null;",
            "  try { from = r.frame().page(); } catch { from = null; }",
            "  sent.push({ request: r, from, state: 'going', error: '' });",
            "});",
            "page.context().on('requestfinished', r => {",
            "  const s = sent.find(e => e.request === r);",
            "  if (s) { s.state = 'done'; }",
            "});",
            "page.context().on('requestfailed', r => {",
            "  const s = sent.find(e => e.request === r);",
            "  if (s) { s.state = 'failed'; s.error = r.failure()?.errorText ?? ''; }",
            "});",
            "const nextResponse = async (from: number, taken: Set<object>, matches: (r: Req) => boolean, timeout: number, early?: (r: Req) => void) => {",
            "  const end = Date.now() + timeout;",
            "  const cancelled = (e: { state: string; error: string }) => e.state === 'failed' && e.error.includes('ERR_ABORTED');",
            "  const named = (e: { request: Req }) => `${e.request.method()} ${new URL(e.request.url()).pathname}`;",
            "  let cancelledAt = 0;",
            "  for (;;) {",
            "    const mine = sent.slice(from).filter(e => e.from === cur && matches(e.request));",
            "    const left = mine.filter((e, i) => !taken.has(e) && !(cancelled(e) && i < mine.length - 1));",
            "    const pool = early ? left.slice(0, 1) : left;",
            "    const done = left.find(e => e.state === 'done');",
            "    if (done) {",
            "      taken.add(done);",
            "      return (await done.request.response())!;",
            "    }",
            "    const failed = left.find(e => e.state === 'failed');",
            "    if (failed && !left.some(e => e.state === 'going')) {",
            "      cancelledAt = cancelledAt || Date.now();",
            "      if (!cancelled(failed) || Date.now() - cancelledAt >= 1000 || Date.now() >= end) {",
            "        early?.(failed.request);",
            "        throw new Error(`${named(failed)} failed: ${failed.error}`);",
            "      }",
            "    } else {",
            "      cancelledAt = 0;",
            "    }",
            "    if (Date.now() >= end) {",
            "      if (left.length > 0) { early?.(left[0].request); }",
            "      throw new Error(left.length > 0 ? `${named(left[0])} had not finished after ${timeout} ms` : mine.length > 0 ? 'an earlier expect_response of this step took each matching request' : `no matching request in ${timeout} ms`);",
            "    }",
            "    await page.waitForTimeout(100);",
            "  }",
            "};",
        ] {
            // The hook a timed check hands the wait is written only for a script that has one: every other
            // export carries the helper it always did.
            if early {
                // A timed check looks only at the first unclaimed match (`pool`); an untimed one, handed no hook, at all.
                self.line(4, &l.replace("left.find(", "pool.find("));
            } else if !l.contains("early?.(") && !l.contains("const pool") {
                self.line(4, &l.replace(", early?: (r: Req) => void", ""));
            }
        }
    }

    /// `api_checks::judge_start` for `not_before_ms` and `started_within_ms`: `start` is the browser's own start
    /// time of the request (epoch ms, as the app reads it), `began` and `acted` are when the action before the
    /// check began and when its act was done (after the Playwright call returned). A start between them is the
    /// action's own doing, 0 ms after it. `CLOCK_TOLERANCE_MS` is the app's: a start that little before the
    /// action began counts as at it, and the bounds are met with that much to spare.
    fn started_ok(&mut self) {
        let tolerance = format!("const CLOCK_TOLERANCE_MS = {};", crate::autorun::api_checks::CLOCK_TOLERANCE_MS);
        for l in [
            tolerance.as_str(),
            "const startedOk = (start: number, began: number, acted: number, notBefore: number | undefined, within: number | undefined) => {",
            "  if (!(start > 0)) throw new Error('the request has no start time from the browser');",
            "  if (!acted) throw new Error('no action before this check in its step to time the request from');",
            "  const s = Math.round(start);",
            "  if (s + CLOCK_TOLERANCE_MS < began) throw new Error(`the request started ${began - s} ms before the action before it began`);",
            "  const after = Math.max(0, s - acted);",
            "  if (notBefore !== undefined && after + CLOCK_TOLERANCE_MS < notBefore) throw new Error(`the request started ${after} ms after the action before it, sooner than not_before_ms ${notBefore}`);",
            "  if (within !== undefined && after > within + CLOCK_TOLERANCE_MS) throw new Error(`the request started ${after} ms after the action before it, later than started_within_ms ${within}`);",
            "  return after;",
            "};",
        ] {
            self.line(4, l);
        }
    }

    /// `api_checks::judge_document` for `same_document`: a token the window keeps until a new document replaces it.
    fn doc_of(&mut self) {
        self.line(
            4,
            "const docOf = (p: typeof page) => p.evaluate(() => { const w = window as any; return (w.__tcmDocument ??= `${Date.now()}-${Math.random()}`) as string; });",
        );
    }

    /// A list of actions, with what they expect armed first. An action
    /// marked in `left_out` is not written and arms nothing: a numbered
    /// comment stands where it was (`step_codes`).
    fn block(&mut self, scope: String, actions: &[Action], left_out: &[bool], indent: usize) -> Res<()> {
        let out_of = |i: usize| left_out.get(i) == Some(&true);
        let written: Vec<Action> =
            actions.iter().enumerate().filter(|(i, _)| !out_of(*i)).map(|(_, a)| a.clone()).collect();
        let saved_scope = std::mem::replace(&mut self.scope, scope);
        let saved_cnt = std::mem::take(&mut self.cnt);
        let mut armed = Counters::default();
        self.arm(&written, indent, &mut armed);
        // A timed `expect_response` measures from the action before it: when that action began and when it
        // ended (`api_checks::times_from` says which actions count; the latest one counts).
        let timed = any_in(&written, &is_timed);
        let mut r = Ok(());
        let mut not_written = 0;
        for (i, a) in actions.iter().enumerate() {
            let sc = self.scope.clone();
            let marks = timed && crate::autorun::api_checks::times_from(a);
            if marks {
                self.line(indent, &format!("began{sc} = Date.now();"));
            }
            if out_of(i) {
                not_written += 1;
                self.line(indent, &format!("// Not in code ({not_written}): see below"));
            } else {
                r = self.action(a, indent);
            }
            if r.is_err() {
                break;
            }
            if marks {
                self.line(indent, &format!("acted{sc} = Date.now();"));
            }
        }
        self.scope = saved_scope;
        self.cnt = saved_cnt;
        r
    }

    /// Every armed wait gets a no-op rejection handler at once: one whose
    /// check sits in a `when_visible` that is skipped is never awaited, and
    /// its timeout must not surface as an unhandled rejection. Awaiting the
    /// wait itself still rejects when its check does run.
    fn settle(&mut self, indent: usize, var: &str) {
        self.line(indent, &format!("{var}.catch(() => {{}});"));
    }

    fn arm(&mut self, actions: &[Action], indent: usize, n: &mut Counters) {
        // The step's `expect_response` checks all look at the requests the page sent from the
        // step's start (`request_log`) and share the set of those already taken, so each takes the
        // next one, as the app does.
        if responses_in(actions) >= 1 {
            let sc = self.scope.clone();
            self.line(indent, &format!("const sentFrom{sc} = sent.length;"));
            self.line(indent, &format!("const taken{sc} = new Set<object>();"));
        }
        if any_in(actions, &is_timed) {
            let sc = self.scope.clone();
            self.line(indent, &format!("let began{sc} = 0;"));
            self.line(indent, &format!("let acted{sc} = 0;"));
        }
        if any_in(actions, &is_same_document) {
            let sc = self.scope.clone();
            self.line(indent, &format!("const doc{sc} = await docOf(cur);"));
        }
        self.arm_each(actions, indent, n);
    }

    fn arm_each(&mut self, actions: &[Action], indent: usize, n: &mut Counters) {
        for a in actions {
            let sc = self.scope.clone();
            match a {
                Action::ExpectDownload { within_ms, .. } => {
                    let i = n.dl;
                    n.dl += 1;
                    let ms = within_ms.unwrap_or(WATCHED_DOWNLOAD_WAIT_MS);
                    self.line(indent, &format!("const dl{sc}_{i} = cur.waitForEvent('download', {{ timeout: {ms} }});"));
                    self.settle(indent, &format!("dl{sc}_{i}"));
                }
                Action::WhenVisible { then, .. } | Action::WhenHidden { then, .. } | Action::RepeatWhileVisible { then, .. } => {
                    self.arm_each(then, indent, n)
                }
                _ => {}
            }
        }
    }

    /// A `repeat_while_visible` as the same bounded loop: each pass reads
    /// the visible matches once, sets aside the ones whose row (the app's
    /// own `repeat::ROW_OF_JS`) reads a protected text (`repeat::KEPT_OF_JS`),
    /// marks the first other one's row with `data-autorun-row` and runs the
    /// `then` actions, whose row-scoped locators resolve inside it. It ends
    /// when none is left and throws once `max` passes left some.
    fn repeat(&mut self, selector: &Target, max: Option<u32>, except: &[String], then: &[Action], settle_ms: Option<u32>, indent: usize) -> Res<()> {
        use crate::browser::repeat::{EXCEPT_GUARD_MARK, EXCEPT_ON_PAGE_JS, KEPT_OF_JS, ROW_OF_JS, ROW_SCOPE};
        let Some(max) = max else {
            return no("repeat_while_visible without max cannot be written in Playwright");
        };
        let except_js = serde_json::to_string(except).map_err(|e| Untranslatable(e.to_string()))?;
        let all = locator("cur", &visible_only(selector));
        self.line(indent, "{");
        let i = indent + 2;
        self.line(i, &format!("const except = {except_js};"));
        let guarded = !except.is_empty();
        self.line(i, &format!("const pick = (first) => {all}.evaluateAll((els, [except, first]) => {{"));
        let mut js = |name: &str, body: &str| {
            let mut lines = body.lines();
            if let Some(first) = lines.next() {
                self.line(i + 2, &format!("const {name} = {first}"));
            }
            for l in lines {
                self.line(i + 2, l);
            }
        };
        js("rowOf", &format!("{ROW_OF_JS};"));
        js("keptOf", &format!("{KEPT_OF_JS};"));
        if guarded {
            js("onPage", &format!("{EXCEPT_ON_PAGE_JS};"));
        }
        for l in [
            "for (const d of document.querySelectorAll('[data-autorun-row]')) d.removeAttribute('data-autorun-row');",
            "let left = 0;",
            "let first_row = null;",
            "let kept = false;",
            "let noRow = false;",
            "for (const e of els) {",
            "  const row = rowOf(e);",
            "  if (except.length && !row) noRow = true;",
            "  if (row && except.length && keptOf(row, except) !== null) { kept = true; continue; }",
            "  left++;",
            "  if (!first_row) first_row = row;",
            "}",
            "if (first_row) first_row.setAttribute('data-autorun-row', '');",
        ] {
            self.line(i + 2, l);
        }
        if guarded {
            self.line(i + 2, "const shown = [];");
            self.line(
                i + 2,
                "if (first && els.length && !kept) for (const t of [document, ...els].flatMap((e) => onPage.call(e, except))) if (!shown.includes(t)) shown.push(t);",
            );
        }
        self.line(i + 2, if guarded { "return { left, n: els.length, kept, noRow, shown };" } else { "return { left, n: els.length, kept, noRow, shown: [] };" });
        self.line(i, "}, [except, first]);");
        self.line(i, "for (let pass = 0; ; pass++) {");
        self.line(i + 2, "const found = await pick(pass === 0);");
        if guarded {
            // Before the first pass, `repeat::except_guard`'s check, run on the
            // same look as the pass with the app's own scripts: matches found,
            // none of their rows reads an except text, yet one is on the page
            // - the matches' own document (a frame) or the top page `cur` -
            // so a protected row could be among the matches. Nothing is
            // deleted before the throw.
            let why = |s: &str| serde_json::to_string(s).map_err(|e| Untranslatable(e.to_string()));
            let found_but = why(&format!(" found, but {EXCEPT_GUARD_MARK} \""))?;
            let on_page = why("\" is on the page: point selector at something inside each row, so each row holds its own name")?;
            self.line(i + 2, "if (pass === 0 && found.n > 0 && !found.kept) {");
            self.line(i + 4, "const shown = found.shown.slice();");
            self.line(i + 4, "for (const t of await cur.evaluate((except) => {");
            let mut top = |name: &str, body: &str| {
                let mut lines = body.lines();
                if let Some(first) = lines.next() {
                    self.line(i + 6, &format!("const {name} = {first}"));
                }
                for l in lines {
                    self.line(i + 6, l);
                }
            };
            top("onPage", &format!("{EXCEPT_ON_PAGE_JS};"));
            self.line(i + 6, "return onPage.call(document, except);");
            self.line(i + 4, "}, except)) if (!shown.includes(t)) shown.push(t);");
            self.line(
                i + 4,
                &format!(
                    "if (shown.length) throw new Error(found.n + (found.n === 1 ? ' match' : ' matches') + {found_but} + shown[0] + {on_page});"
                ),
            );
            self.line(i + 2, "}");
        }
        self.line(i + 2, "if (found.noRow) throw new Error('a match is not inside a list row');");
        self.line(i + 2, "const left = found.left;");
        self.line(i + 2, "if (left === 0) break;");
        self.line(
            i + 2,
            &format!("if (pass >= {max}) throw new Error('still ' + left + ' rows after max {max} passes');"),
        );
        for a in then {
            self.action(a, i + 2)?;
        }
        self.line(
            i + 2,
            &format!(
                "await expect({}).toHaveCount(0, {{ timeout: {} }}).catch(() => {{}});",
                locator("cur", &Target::Legacy(ROW_SCOPE.to_string())),
                settle_ms.map_or(crate::autorun::runner::ROW_GONE_WAIT_MS, u64::from)
            ),
        );
        self.line(i, "}");
        self.line(
            i,
            "await cur.evaluate(() => document.querySelectorAll('[data-autorun-row]').forEach(e => e.removeAttribute('data-autorun-row')));",
        );
        self.line(indent, "}");
        Ok(())
    }

    /// `expect_each`: the list, then each item, as `each::look_each` reads
    /// them - more than `EACH_MAX` items is a failure, fewer than `min`
    /// too; the `child` is the one element the locator finds in the item;
    /// the text is the app's (`readText`, already collapsed), an attribute
    /// is read raw. What it passes on is the item count, which must hold.
    #[allow(clippy::too_many_arguments)]
    fn each(
        &mut self,
        indent: usize,
        selector: &Target,
        min: Option<u32>,
        child: Option<&Target>,
        attribute: Option<&str>,
        visible: bool,
        equals: &Option<String>,
        contains: &Option<String>,
        matches: &Option<String>,
        not_empty: bool,
        timeout_ms: Option<u32>,
    ) -> Res<()> {
        let min = min.unwrap_or(1);
        let max = crate::browser::each::EACH_MAX;
        let at = |extra: usize| indent + 2 + extra;
        self.line(indent, "expect(await settle(async () => {");
        self.line(at(0), &format!("const items = {};", locator("cur", selector)));
        self.line(at(0), "const n = await items.count();");
        self.line(at(0), &format!("if (n > {max}) return `matched ${{n}} items, more than the {max} expect_each reads`;"));
        self.line(at(0), &format!("if (n < {min}) return `expected at least {min}, counted ${{n}}`;"));
        self.line(at(0), "for (let i = 0; i < n; i++) {");
        self.line(at(2), "const item = items.nth(i);");
        match child {
            Some(c) => {
                self.line(at(2), &format!("const el = {};", locator("item", c)));
                self.line(at(2), "const found = await el.count();");
                self.line(
                    at(2),
                    &format!("if (found !== 1) return `item ${{i + 1}} of ${{n}}: found ${{found}} of ` + {};", lit(&c.describe())),
                );
                // A selector written to match what cannot be seen is judged
                // visible by the run once it has found the one element.
                if visible && matches_hidden(c) {
                    self.line(
                        at(2),
                        &format!(
                            "if (!(await el.isVisible())) return `item ${{i + 1}} of ${{n}}: ` + {};",
                            lit(&format!("{} {}", c.describe(), crate::browser::expect::HIDDEN))
                        ),
                    );
                }
            }
            None => self.line(at(2), "const el = item;"),
        }
        if !visible {
            // `validate` holds the four to exactly one; `want` is how a
            // value fails, collapsed for text as the run collapses it.
            let text = attribute.is_none();
            let fix = |w: &str| if text { collapse(w) } else { w.to_string() };
            let fail = if text {
                "return `item ${i + 1} of ${n}: saw ${await saw(el, got)}`;"
            } else {
                "return `item ${i + 1} of ${n}: saw ${JSON.stringify(got)}`;"
            };
            let judge = match (equals, contains, matches, not_empty) {
                (Some(w), _, _, _) => format!("got !== {}", lit(&fix(w))),
                (_, Some(w), _, _) => format!("got === null || !got.includes({})", lit(&fix(w))),
                (_, _, Some(p), _) => format!("got === null || !new RegExp({}).test(got)", lit(p)),
                (_, _, _, true) => "!got || !got.trim()".to_string(),
                _ => return no("expect_each takes exactly one of visible, equals, contains, matches or not_empty"),
            };
            match attribute {
                Some(name) => self.line(at(2), &format!("const got = await el.getAttribute({}, {{ timeout: left() }});", lit(name))),
                None => self.line(at(2), "const got = await el.evaluate(readText, undefined, { timeout: left() });"),
            }
            self.line(at(2), &format!("if ({judge}) {fail}"));
        }
        self.line(at(0), "}");
        // An item the page took away mid-read says nothing about the page now.
        self.line(at(0), "if ((await items.count()) !== n) return 'the list changed while it was read';");
        self.line(at(0), "return { read: String(n) };");
        self.line(indent, &format!("}}, {})).toBeNull();", expect_timeout(timeout_ms)));
        Ok(())
    }

    /// `expect_order`: every item's text read as the run reads it, then each
    /// wanted text (collapsed) matched by the earliest item after the one
    /// that held the text before it. What it passes on is the texts read.
    /// A failure names the wanted texts only - never what a field holds.
    fn order(&mut self, indent: usize, selector: &Target, texts: &[String], timeout_ms: Option<u32>) {
        let max = crate::browser::order::ORDER_MAX;
        let order = texts.iter().map(|t| lit(&collapse(t))).collect::<Vec<_>>().join(", ");
        let at = |extra: usize| indent + 2 + extra;
        self.line(indent, "expect(await settle(async () => {");
        self.line(at(0), &format!("const items = {};", locator("cur", selector)));
        self.line(at(0), "const n = await items.count();");
        self.line(at(0), &format!("if (n === 0) return {};", lit(crate::browser::expect::NOT_ON_PAGE)));
        self.line(at(0), &format!("if (n > {max}) return `matched ${{n}} items, more than the {max} expect_order reads`;"));
        self.line(at(0), "const texts: string[] = [];");
        self.line(
            at(0),
            "for (let i = 0; i < n; i++) texts.push(await items.nth(i).evaluate(readText, undefined, { timeout: left() }));",
        );
        self.line(at(0), "if ((await items.count()) !== n) return 'the list changed while it was read';");
        self.line(at(0), &format!("const order = [{order}];"));
        self.line(at(0), "let from = 0;");
        self.line(at(0), "for (const want of order) {");
        self.line(at(2), "const at = texts.findIndex((t, i) => i >= from && t.includes(want));");
        self.line(
            at(2),
            "if (at === -1) return `expected text order ${JSON.stringify(order)} but ${JSON.stringify(want)} has no place after the one before it`;",
        );
        self.line(at(2), "from = at + 1;");
        self.line(at(0), "}");
        self.line(at(0), "return { read: texts.join('\\u001f') };");
        self.line(indent, &format!("}}, {})).toBeNull();", expect_timeout(timeout_ms)));
    }

    /// `page_until`, written as the walk the app makes: look for what is
    /// not seen yet, stop when all of it has been, fail at `max_pages` or
    /// when `next` is gone or disabled (its `disabled` property,
    /// `aria-disabled="true"` or a class token `disabled`), otherwise take
    /// the page's text, click it and wait until that text differs (never
    /// `networkidle`, which an in-page click has always reached).
    fn page_until(&mut self, indent: usize, next: &Target, until: &[&Target], max_pages: u32) {
        let locators: Vec<String> = until.iter().map(|u| locator("cur", u)).collect();
        let names: Vec<String> = until.iter().map(|u| lit(&u.describe())).collect();
        self.line(indent, "{");
        self.line(indent + 2, &format!("const until = [{}];", locators.join(", ")));
        self.line(indent + 2, &format!("const names = [{}];", names.join(", ")));
        self.line(indent + 2, "const seen: number[] = until.map(() => 0);");
        self.line(indent + 2, "const signature = () => cur.evaluate(() => { const b = document.body || document.documentElement; return b ? b.innerText : ''; });");
        self.line(indent + 2, "for (let p = 1; ; p++) {");
        self.line(indent + 4, "for (const [k, l] of until.entries()) if (!seen[k] && (await l.count()) > 0) seen[k] = p;");
        self.line(indent + 4, "if (seen.every((s) => s > 0)) break;");
        self.line(indent + 4, "const missing = names.filter((_, k) => !seen[k]).join(' and ');");
        self.line(
            indent + 4,
            &format!("if (p >= {max_pages}) throw new Error('walked ' + p + ' pages and never saw ' + missing);"),
        );
        self.line(indent + 4, &format!("const next = {};", one(next)));
        self.line(
            indent + 4,
            "if (!(await next.isVisible()) || !(await next.isEnabled()) || (await next.evaluate((e) => e.classList.contains('disabled')))) throw new Error('walked ' + p + ' pages and never saw ' + missing + ': the next control is gone or disabled');",
        );
        self.line(indent + 4, "const before = await signature();");
        self.line(indent + 4, "await next.click();");
        self.line(
            indent + 4,
            &format!(
                "await expect.poll(signature, {{ timeout: {} }}).not.toBe(before).catch(() => {{ throw new Error('Next did not turn the page (page ' + p + ').'); }});",
                Timing::default().action_ms
            ),
        );
        self.line(indent + 2, "}");
        self.line(indent, "}");
    }

    fn action(&mut self, a: &Action, indent: usize) -> Res<()> {
        check_action(a, self.input.origins)?;
        let sc = self.scope.clone();
        match a {
            Action::ExpectDatabase { sql, .. } => {
                // The exported spec cannot reach the database: the check is
                // left for a person, with the query beside it. Placeholders
                // stay as written; a secret column's value is hidden by the
                // same words the report uses.
                let words = crate::autorun::report::action_words(a);
                for part in comment_lines(&format!("Manual check (database): {words}")) {
                    self.line(indent, &format!("// {part}"));
                }
                for part in comment_lines(sql) {
                    self.line(indent, &format!("// {part}"));
                }
                self.line(
                    indent,
                    &format!(
                        "test.info().annotations.push({{ type: \"manual-check\", description: {} }});",
                        lit(&words)
                    ),
                );
            }
            Action::Navigate { url } => self.line(indent, &format!("await cur.goto({});", lit(&goto_target("navigate", url, self.input.origins)?))),
            Action::Click { selector } => self.line(indent, &format!("await {}.click();", one(selector))),
            Action::Hover { selector, .. } => self.line(indent, &format!("await {}.hover();", one(selector))),
            Action::Scroll { selector: Some(selector), .. } => {
                self.line(indent, &format!("await {}.scrollIntoViewIfNeeded();", one(selector)))
            }
            Action::Scroll { to: Some(to), within, .. } => {
                let bottom = *to == crate::browser::scroll::ScrollTo::Bottom;
                match within {
                    Some(within) => self.line(
                        indent,
                        &format!("await {}.evaluate((el, bottom) => el.scrollTo(0, bottom ? el.scrollHeight : 0), {bottom});", one(within)),
                    ),
                    None => self.line(
                        indent,
                        &format!("await cur.evaluate((bottom) => {{ const el = document.scrollingElement; el.scrollTo(0, bottom ? el.scrollHeight : 0); }}, {bottom});"),
                    ),
                }
            }
            Action::Scroll { .. } => return no("scroll names neither a selector nor to"),
            Action::ExpectTextSeen { .. } => return no("expect_text_seen cannot be written in Playwright"),
            Action::ExpectNoMessage { .. } => return no("expect_no_message cannot be written in Playwright"),
            Action::Fill { selector, value, .. } => {
                self.line(indent, &format!("await {}.fill({});", one(selector), lit(value)))
            }
            Action::SelectOption { selector, label, value, .. } => {
                let option = match (label, value) {
                    (Some(label), _) => format!("{{ label: {} }}", lit(label.trim())),
                    (None, Some(value)) => format!("{{ value: {} }}", lit(value)),
                    (None, None) => return no("select_option picks by label or by value, one of them"),
                };
                self.line(indent, &format!("await {}.selectOption({option});", one(selector)))
            }
            Action::WaitFor { selector, timeout_ms } => {
                self.line(indent, &format!("await {}.waitFor({});", one(selector), wait_opts(selector, *timeout_ms)))
            }
            Action::CheckText { value, .. } => self.line(
                indent,
                &format!("await expect(cur.locator('body')).toContainText({}, {{ ignoreCase: true, useInnerText: true }});", lit(value)),
            ),
            Action::CheckUrl { equals: Some(want), timeout_ms, .. } => {
                // The same rule the app applies (`UrlRule`): never a full
                // address turned into a path. The address must still be one
                // the export can reach.
                goto_target("check_url", want, self.input.origins)?;
                let rule = url_rule(want);
                let t = expect_timeout(*timeout_ms);
                let origin = if rule.origin.is_some() { "u.origin + " } else { "" };
                let hash = if rule.fragment.is_some() { " + u.hash" } else { "" };
                self.line(
                    indent,
                    &format!(
                        "await expect.poll(() => {{ const u = new URL(cur.url()); return {origin}u.pathname + u.search{hash}; }}, {{ timeout: {t} }}).toBe({});",
                        lit(&rule.expected())
                    ),
                );
            }
            Action::CheckUrl { same_as: Some(name), timeout_ms, .. } => self.line(
                indent,
                &format!(
                    "await expect.poll(() => cur.url(), {{ timeout: {} }}).toBe(notedUrls[{}]);",
                    expect_timeout(*timeout_ms),
                    lit(name)
                ),
            ),
            Action::CheckUrl { contains, timeout_ms, .. } => self.line(
                indent,
                &format!(
                    "await expect(cur).toHaveURL(new RegExp({}), {{ timeout: {} }});",
                    lit(&escape_regex(contains)),
                    expect_timeout(*timeout_ms)
                ),
            ),
            Action::RememberUrl { name } => self.line(indent, &format!("notedUrls[{}] = cur.url();", lit(name))),
            Action::RememberText { selector, name } => self.line(
                indent,
                &format!(
                    "notedTexts[{}] = await {}.evaluate(readText);",
                    lit(name),
                    one(selector)
                ),
            ),
            Action::ExpectVisible { selector, timeout_ms } => {
                self.line(indent, &format!("await expect({}).{};", one(selector), call("toBeVisible", &[], *timeout_ms)))
            }
            Action::ExpectHidden { selector, timeout_ms } => {
                self.line(indent, &format!("await expect({}).{};", one(selector), call("toBeHidden", &[], *timeout_ms)))
            }
            // The app reads a field's value, a list's chosen label, else the
            // rendered text (READ_TEXT_JS), collapses whitespace on both sides
            // and compares case-sensitively: whole, or as a substring.
            Action::ExpectTextMoved { selector, same_as: name, by, timeout_ms } => {
                // The first whole number on each side, as the app reads it
                // (`-?\d+`, no thousands separators): polled until the
                // difference is `by`.
                self.line(
                    indent,
                    &format!(
                        r"await expect.poll(async () => {{ const num = (t: string) => {{ const m = /-?\d+/.exec(t); return m ? Number(m[0]) : null; }}; const now = num(await {}.evaluate(readText)); const was = num(notedTexts[{}]); return now !== null && was !== null ? now - was : null; }}{}).toBe({by});",
                        one(selector),
                        lit(name),
                        poll_opts(*timeout_ms)
                    ),
                );
            }
            Action::ExpectText { selector, equals, matches, same_as, timeout_ms, .. } => {
                // `validate` holds the three to exactly one.
                if let Some(name) = same_as {
                    // Read as the app reads it (`readText`), on both sides.
                    self.line(
                        indent,
                        &format!(
                            "await expect.poll(() => {}.evaluate(readText){}).toBe(notedTexts[{}]);",
                            one(selector),
                            poll_opts(*timeout_ms),
                            lit(name)
                        ),
                    );
                    return Ok(());
                }
                if let Some(equals) = equals {
                    // The drawn text, or the text as written in the page when
                    // only the letter case differs (`asCase`).
                    let w = lit(&collapse(equals));
                    let l = one(selector);
                    self.line(
                        indent,
                        &format!(
                            "await expect.poll(async () => asCase(await {l}.evaluate(readText), await {l}.evaluate(readWritten), {w}, true){}).toBe({w});",
                            poll_opts(*timeout_ms)
                        ),
                    );
                    return Ok(());
                }
                let want = match matches {
                    Some(p) => format!("toMatch(new RegExp({}))", lit(p)),
                    _ => return no("expect_text takes exactly one of equals, matches or same_as"),
                };
                self.line(
                    indent,
                    &format!(
                        "await expect.poll(() => {}.evaluate(readText){}).{want};",
                        one(selector),
                        poll_opts(*timeout_ms)
                    ),
                )
            }
            Action::ExpectContainsText { selector, value, timeout_ms, .. } => {
                let w = lit(&collapse(value));
                let l = one(selector);
                self.line(
                    indent,
                    &format!(
                        "await expect.poll(async () => asCase(await {l}.evaluate(readText), await {l}.evaluate(readWritten), {w}, false){}).toContain({w});",
                        poll_opts(*timeout_ms)
                    ),
                )
            }
            Action::ExpectCount { selector, equals, at_least, at_most, timeout_ms } => {
                match table::row_count(*equals, *at_least, *at_most).map_err(Untranslatable)? {
                    table::RowCount::Equals(n) => self.line(
                        indent,
                        &format!(
                            "await expect({}).{};",
                            locator("cur", selector),
                            call("toHaveCount", &[n.to_string()], *timeout_ms)
                        ),
                    ),
                    table::RowCount::AtMost(n) => self.line(
                        indent,
                        &format!(
                            "expect(await stillCount({}, {n}, {})).toBeLessThanOrEqual({n});",
                            locator("cur", selector),
                            expect_timeout(*timeout_ms)
                        ),
                    ),
                    table::RowCount::AtLeast(n) => self.line(
                        indent,
                        &format!(
                            "await expect.poll(() => {}.count(){}).toBeGreaterThanOrEqual({n});",
                            locator("cur", selector),
                            poll_opts(*timeout_ms)
                        ),
                    ),
                }
            }
            Action::ExpectEach { selector, min, child, attribute, visible, equals, contains, matches, not_empty, timeout_ms } => {
                self.each(indent, selector, *min, child.as_ref(), attribute.as_deref(), *visible, equals, contains, matches, *not_empty, *timeout_ms)?
            }
            Action::ExpectOrder { selector, texts, timeout_ms } => self.order(indent, selector, texts, *timeout_ms),
            Action::PageUntil { next, until, until_all, max_pages } => {
                self.page_until(indent, next, &page_goals(until, until_all), *max_pages)
            }
            Action::ExpectPosition { selector, relative_to, relation, timeout_ms } => {
                // The relation's serde name is what the helper switches on.
                let name = serde_json::to_value(relation).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
                self.line(
                    indent,
                    &format!(
                        "expect(await settle(() => placed({}, {}, {}), {})).toBeNull();",
                        locator("cur", selector),
                        locator("cur", relative_to),
                        lit(&name),
                        expect_timeout(*timeout_ms)
                    ),
                )
            }
            Action::ExpectAttribute { selector, name, matches: Some(p), timeout_ms, .. } => self.line(
                indent,
                &format!(
                    "await expect({}).{};",
                    one(selector),
                    call("toHaveAttribute", &[lit(name), format!("new RegExp({})", lit(p))], *timeout_ms)
                ),
            ),
            Action::ExpectAttribute { selector, name, equals: Some(equals), timeout_ms, .. } => self.line(
                indent,
                &format!(
                    "await expect({}).{};",
                    one(selector),
                    call("toHaveAttribute", &[lit(name), lit(equals)], *timeout_ms)
                ),
            ),
            Action::ExpectAttribute { selector, name, equals: None, timeout_ms, .. } => self.line(
                indent,
                &format!("await expect({}).not.{};", one(selector), call("toHaveAttribute", &[lit(name)], *timeout_ms)),
            ),
            Action::ExpectStyle { selector, property, equals, contains, not_equals, timeout_ms, .. } => {
                // `validate` holds the three to exactly one.
                let picked = match (equals, contains, not_equals) {
                    (Some(w), _, _) => Some(("", css_value(w, true))),
                    (_, Some(w), _) => Some(("", css_value(w, false))),
                    (_, _, Some(w)) => Some((".not", css_value(w, true))),
                    _ => None,
                };
                if let Some((not, arg)) = picked {
                    self.line(
                        indent,
                        &format!(
                            "await expect({}){not}.{};",
                            one(selector),
                            call("toHaveCSS", &[lit(property.trim()), arg], *timeout_ms)
                        ),
                    )
                }
            }
            Action::ExpectEnabled { selector, timeout_ms } => self.line(
                indent,
                &format!("await expect({}).{};", one(selector), call("toBeEnabled", &[], *timeout_ms)),
            ),
            Action::ExpectDisabled { selector, timeout_ms } => self.line(
                indent,
                &format!("await expect({}).{};", one(selector), call("toBeDisabled", &[], *timeout_ms)),
            ),
            // Clear is not partly ticked: a native box reads its own state,
            // and an aria widget saying "mixed" fails, as it does in a run.
            Action::ExpectChecked { selector, checked: true, timeout_ms } => self.line(
                indent,
                &format!("await expect({}).{};", checkable(selector), call("toBeChecked", &[], *timeout_ms)),
            ),
            Action::ExpectChecked { selector, checked: false, timeout_ms } => {
                self.line(indent, &format!("await expect({}).not.{};", checkable(selector), call("toBeChecked", &[], *timeout_ms)));
                self.line(
                    indent,
                    &format!(
                        "await expect({}).not.{};",
                        checkable(selector),
                        call("toHaveAttribute", &[lit("aria-checked"), lit("mixed")], *timeout_ms)
                    ),
                );
            }
            // A forced click, and the same comparisons the app makes
            // (`browser::no_change`) after the same wait. Pass and fail
            // match: the control is waited for (visible) and must not be
            // under another element, the pointer goes onto it before the
            // page is read, and then the address, the open dialogs and any
            // browser dialog, what the click sent (a POST, PUT, PATCH or
            // DELETE), the messages the page shows, and the region's text and
            // states are compared. A selector given as a plain string is
            // never narrowed to its first match: several is a failure here as
            // it is in the app.
            Action::ExpectNoChange { selector, region, within_ms } => {
                let wait = within_ms.unwrap_or(NO_CHANGE_WAIT_MS);
                let covered = format!("{} is covered by ", selector.describe());
                self.line(indent, "{");
                self.line(indent + 2, &format!("const target = {};", strict_one(selector)));
                self.line(indent + 2, &format!("const region = {};", strict_one(region.as_ref().unwrap_or(selector))));
                self.line(indent + 2, &format!("await expect(target).{};", call("toBeVisible", &[], None)));
                self.line(indent + 2, "const covered = await target.evaluate(coveredBy);");
                self.line(indent + 2, &format!("if (covered) {{ throw new Error({} + covered); }}", lit(&covered)));
                self.line(indent + 2, "await target.hover({ force: true });");
                self.line(
                    indent + 2,
                    "const before = { url: cur.url(), dialogs: await cur.evaluate(openDialogs), messages: await cur.evaluate(shownMessages), state: await region.evaluate(noChangeState) };",
                );
                self.line(indent + 2, "let browserDialog = false;");
                self.line(
                    indent + 2,
                    "const onDialog = (d: { dismiss(): Promise<void> }) => { browserDialog = true; d.dismiss().catch(() => {}); };",
                );
                self.line(indent + 2, "const writes: string[] = [];");
                self.line(
                    indent + 2,
                    "const onRequest = (r: Awaited<ReturnType<typeof cur.waitForRequest>>) => { if (/^(POST|PUT|PATCH|DELETE)$/.test(r.method())) { writes.push(`${r.method()} ${new URL(r.url()).pathname}`); } };",
                );
                self.line(indent + 2, "cur.on('dialog', onDialog);");
                self.line(indent + 2, "cur.on('request', onRequest);");
                self.line(indent + 2, "await target.click({ force: true });");
                self.line(indent + 2, &format!("await cur.waitForTimeout({wait});"));
                self.line(indent + 2, "cur.off('dialog', onDialog);");
                self.line(indent + 2, "cur.off('request', onRequest);");
                self.line(indent + 2, "expect(writes, 'what the click sent').toEqual([]);");
                self.line(indent + 2, "expect(cur.url(), 'the address').toBe(before.url);");
                self.line(indent + 2, "expect(browserDialog, 'a browser dialog').toBe(false);");
                self.line(indent + 2, "expect(await cur.evaluate(openDialogs), 'open dialogs').toBe(before.dialogs);");
                self.line(indent + 2, "expect(newTexts(before.messages, await cur.evaluate(shownMessages)), 'new messages').toEqual([]);");
                self.line(indent + 2, "expect(await region.evaluate(noChangeState), 'the region').toEqual(before.state);");
                self.line(indent, "}");
            }
            Action::ExpectFocused { selector, timeout_ms } => {
                self.line(
                    indent,
                    &format!(
                        "await expect({}.and(cur.locator(':focus-within'))).{};",
                        one(selector),
                        call("toHaveCount", &["1".to_string()], *timeout_ms)
                    ),
                )
            }
            Action::WhenVisible { selector, within_ms, then } | Action::WhenHidden { selector, within_ms, then } => {
                let w = within_ms.unwrap_or(WHEN_VISIBLE_MS).max(WHEN_VISIBLE_FLOOR_MS);
                // A `when_visible` needs a VISIBLE match whatever the
                // selector's own visible flag says, and waits at least the
                // floor. A `when_hidden` acts only when NOTHING matches for
                // the whole window - an element that is there but hidden
                // counts as there (`Check::Present`) - so it waits for the
                // selector as written, attached, and runs the `then` only
                // if that wait fails.
                let cond = if matches!(a, Action::WhenHidden { .. }) {
                    format!("!(await {}.waitFor({{ state: 'attached', timeout: {w} }}).then(() => true, () => false))", one(selector))
                } else {
                    format!("await {}.waitFor({{ timeout: {w} }}).then(() => true, () => false)", one(&visible_only(selector)))
                };
                self.line(indent, &format!("if ({cond}) {{"));
                for a in then {
                    self.action(a, indent + 2)?;
                }
                self.line(indent, "}");
            }
            Action::RepeatWhileVisible { selector, max, except, then, settle_ms } => self.repeat(selector, *max, except, then, *settle_ms, indent)?,
            Action::ExpectResponse {
                method, url_contains, status, json, timeout_ms, not_before_ms, started_within_ms, same_document, ..
            } => {
                let i = self.cnt.resp;
                self.cnt.resp += 1;
                // The oldest matching request of the step that has finished and that no earlier
                // check took, waiting only while none has (`nextResponse`): the app's own rule.
                // Url and method are trimmed as the app does.
                let mut test = format!("r.url().toLowerCase().includes({})", lit(&url_contains.trim().to_lowercase()));
                if let Some(m) = method.as_deref().map(str::trim).filter(|m| !m.is_empty()) {
                    let _ = write!(test, " && r.method() === {}", lit(&m.to_uppercase()));
                }
                // A timed check judges when the request started (`startedOk`) before it judges what it
                // answered, and also when the request is still going or failed, as the app does: the
                // wait hands it the request it is about to give up on.
                let timed = not_before_ms.is_some() || started_within_ms.is_some();
                let ms = |v: &Option<u32>| v.map_or("undefined".to_string(), |n| n.to_string());
                let judge = format!("startedOk(START, began{sc}, acted{sc}, {}, {})", ms(not_before_ms), ms(started_within_ms));
                let early = if timed {
                    let early = judge.replace("START", "t");
                    format!(", (r: Req) => {{ const t = r.timing().startTime; if (t > 0) {{ {early}; }} }}")
                } else {
                    String::new()
                };
                self.line(
                    indent,
                    &format!(
                        "const r{sc}_{i} = await nextResponse(sentFrom{sc}, taken{sc}, (r: Req) => {test}, {}{early});",
                        expect_timeout(*timeout_ms)
                    ),
                );
                if timed {
                    let start = format!("r{sc}_{i}.request().timing().startTime");
                    self.line(indent, &format!("{};", judge.replace("START", &start)));
                }
                self.line(indent, &format!("expect(r{sc}_{i}.status()).toBe({status});"));
                if let Some(j) = json {
                    self.line(
                        indent,
                        &format!("expect(await r{sc}_{i}.json()).toMatchObject({});", match_json(j, "expect_response")?),
                    );
                }
                // Judged last, as the app does: the window the step began on is still the one shown.
                if *same_document {
                    // A short settle first, as the app takes, so a reload begun when the response came has committed.
                    self.line(indent, &format!("await cur.waitForTimeout({});", crate::autorun::api_checks::DOCUMENT_SETTLE_MS));
                    self.line(indent, &format!("expect(await docOf(cur), 'the page reloaded during the step').toBe(doc{sc});"));
                }
            }
            Action::ApiRequest { path, query, expect, .. } => {
                let i = self.cnt.api;
                self.cnt.api += 1;
                // maxRedirects 0: the app fails an answer redirected elsewhere
                // (a sign-in page answers 200 too), so a 302 must show as 302.
                let params = if query.is_empty() {
                    ", { maxRedirects: 0 }".to_string()
                } else {
                    let kv: Vec<String> = query.iter().map(|(k, v)| format!("{}: {}", lit(k), lit(v))).collect();
                    format!(", {{ params: {{ {} }}, maxRedirects: 0 }}", kv.join(", "))
                };
                self.line(indent, &format!("const a{sc}_{i} = await cur.request.get({}{params});", lit(path)));
                self.line(indent, &format!("expect(a{sc}_{i}.status()).toBe({});", expect.status));
                if let Some(j) = &expect.json {
                    self.line(
                        indent,
                        &format!("expect(await a{sc}_{i}.json()).toMatchObject({});", match_json(j, "api_request")?),
                    );
                }
            }
            Action::Reload => self.line(indent, "await cur.reload();"),
            Action::ExpireSession => self.line(indent, "await cur.context().clearCookies();"),
            Action::ReturnToArea { .. } => {
                let clicks: Vec<Target> = match a.area_named() {
                    None => self.input.area_clicks.to_vec(),
                    Some(name) => match self.input.area_clicks_by_name.get(name) {
                        Some(c) => c.clone(),
                        None => {
                            return no(format!(
                                "return_to_area names the area \"{name}\", which has no recorded menu path"
                            ))
                        }
                    },
                };
                self.line(indent, "await cur.goto('/');");
                self.landing(indent, &clicks, "cur")?;
            }
            Action::PressKey { key, times } => {
                for _ in 0..times.unwrap_or(1).max(1) {
                    self.line(indent, &format!("await cur.keyboard.press({});", lit(&key_name(key)?)));
                }
            }
            Action::Drag { from, to, .. } => {
                self.line(indent, &format!("await {}.dragTo({});", one(from), one(to)))
            }
            Action::ExpectDownload { name, .. } => {
                let j = self.cnt.dl;
                self.cnt.dl += 1;
                self.line(indent, &format!("const d{sc}_{j} = await dl{sc}_{j};"));
                self.line(
                    indent,
                    &format!("expect(d{sc}_{j}.suggestedFilename()).toMatch(new RegExp({}, 'i'));", lit(&glob_regex(name))),
                );
            }
            Action::ExpectTab { name, url_contains, within_ms } => {
                let t = tab_ref(name);
                let ms = within_ms.unwrap_or(TAB_WAIT_MS);
                let from = self.tab_from.clone();
                self.line(indent, &format!("{t} = await nextTab({from}, {ms});"));
                if let Some(u) = url_contains {
                    self.line(indent, &format!("await expect({t}).toHaveURL(new RegExp({}));", lit(&escape_regex(u))));
                }
            }
            Action::OpenTab { name, url } => {
                let t = tab_ref(name);
                self.line(indent, &format!("{t} = await cur.context().newPage();"));
                self.line(indent, &format!("await {t}.goto({});", lit(&goto_target("open_tab", url, self.input.origins)?)));
                self.line(indent, &format!("claimed.add({t});"));
                self.line(indent, &format!("cur = {t};"));
            }
            Action::SwitchTab { name } => self.line(indent, &format!("cur = {};", tab_ref(name))),
            Action::CloseTab { name } => {
                let t = tab_ref(name);
                self.line(indent, &format!("await {t}.close();"));
                self.line(indent, &format!("if (cur === {t}) {{ cur = page; }}"));
            }
            Action::ExpectTabClosed { name, within_ms } => {
                let t = tab_ref(name);
                let ms = within_ms.unwrap_or(TAB_WAIT_MS);
                self.line(indent, &format!("await {t}.waitForEvent('close', {{ timeout: {ms} }});"));
                self.line(indent, &format!("if (cur === {t}) {{ cur = page; }}"));
            }
            // The table checks poll the `tables` helper, which reads the table
            // the way the app does and answers null when the check holds.
            Action::ExpectRow { table, cells, exact, timeout_ms } => self.line(
                indent,
                &format!(
                    "await expect.poll(() => tables.row({}, {}, {exact}){}).toBeNull();",
                    one(table),
                    ts_cells(&cells.0),
                    poll_opts(*timeout_ms)
                ),
            ),
            // An absence must also hold still, and a table still changing
            // when time runs out is judged on its last read: the helper runs
            // the app's own loop with the step's timeout, once.
            Action::ExpectNoRow { table, cells, exact, timeout_ms } => self.line(
                indent,
                &format!(
                    "expect(await tables.noRow({}, {}, {exact}, {})).toBeNull();",
                    one(table),
                    ts_cells(&cells.0),
                    expect_timeout(*timeout_ms)
                ),
            ),
            Action::ExpectSorted { table, column, order, sort_as, timeout_ms } => self.line(
                indent,
                &format!(
                    "await expect.poll(() => tables.sorted({}, {}, {}, {}){}).toBeNull();",
                    one(table),
                    lit(column),
                    lit(order.word()),
                    ts_sort_as(sort_as.as_ref()),
                    poll_opts(*timeout_ms)
                ),
            ),
            Action::ExpectRowCount { table, equals, at_least, at_most, timeout_ms } => {
                let want = table::row_count(*equals, *at_least, *at_most).map_err(Untranslatable)?;
                let matcher = match want {
                    RowCount::Equals(n) => format!("toBe({n})"),
                    RowCount::AtLeast(n) => format!("toBeGreaterThanOrEqual({n})"),
                    RowCount::AtMost(n) => format!("toBeLessThanOrEqual({n})"),
                };
                let line = if TableCheck::Count(want).needs_settling() {
                    // Passes on too few rows: the app's settling loop, as for
                    // noRow. Only `equals` 0 and `at_most` settle.
                    let most = match want {
                        RowCount::AtMost(n) => n,
                        _ => 0,
                    };
                    format!("expect(await tables.stillRows({}, {most}, {})).{matcher};", one(table), expect_timeout(*timeout_ms))
                } else {
                    format!("await expect.poll(() => tables.rows({}){}).{matcher};", one(table), poll_opts(*timeout_ms))
                };
                self.line(indent, &line)
            }
            // Refused by `check_action` above; written out so that a new
            // action has to be decided here.
            Action::SignIn { .. }
            | Action::UseComponent { .. }
            | Action::Upload { .. }
            | Action::ExpectDialog { .. } => {
                return check_action(a, self.input.origins)
            }
        }
        Ok(())
    }
}

/// The cells a row check looks for, in the script's order, as
/// `[['Column', 'text'], ...]`.
fn ts_cells(cells: &[(String, String)]) -> String {
    let pairs: Vec<String> = cells.iter().map(|(c, t)| format!("[{}, {}]", lit(c), lit(t))).collect();
    format!("[{}]", pairs.join(", "))
}

/// How `expect_sorted` reads the column; text when the script says nothing,
/// as in the app.
fn ts_sort_as(sort_as: Option<&SortAs>) -> String {
    match sort_as {
        None | Some(SortAs::Kind(SortKind::Text)) => "'text'".to_string(),
        Some(SortAs::Kind(SortKind::Number)) => "'number'".to_string(),
        Some(SortAs::Kind(SortKind::Date)) => "'date'".to_string(),
        Some(SortAs::Format { date }) => format!("{{ date: {} }}", lit(date)),
    }
}

fn recipe_action(s: &RecipeStep) -> Action {
    match s {
        RecipeStep::Do(a) => a.clone(),
        RecipeStep::WhenVisible(w) => Action::WhenVisible {
            selector: w.selector.clone(),
            within_ms: Some(w.within_ms),
            then: w.then.clone(),
        },
    }
}
