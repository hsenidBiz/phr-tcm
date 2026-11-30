//! Real input, and the wait that comes before it.
//!
//! The first runner called `el.click()` on whatever `querySelector` found.
//! That clicks things no person could: hidden, disabled, mid-animation, or
//! sitting under a modal. A pass produced that way proves nothing. Here an
//! action waits until the element could genuinely be used, then sends the
//! same mouse and keyboard events a person's hardware would.
//!
//! Typing is the one place where that is not literal: text is delivered
//! as a single text commit (`Input.insertText`, which raises `beforeinput`
//! and `input` and NO key events), and only clearing a field sends a real
//! Backspace, so a page that reacts to keydown (type-ahead search, some
//! autocompletes) will not see keys.

use super::cdp::{browser_silent, CdpError, Driver};
use super::locator::{resolve_explained, Target};
use super::page::{self, Handle};
use super::timing::Timing;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// Why an action did not happen.
#[derive(Debug, Clone, PartialEq)]
pub enum Blocked {
    /// The page's doing, in words for the person watching.
    Page(String),
    /// The browser connection's doing. The app under test did nothing wrong.
    Harness(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ready {
    /// A DevTools object in the shared object group: the next `wait_ready`
    /// call (or any `page::release`) frees every handle in that group, so
    /// a `Ready` must be used before another wait starts.
    pub handle: Handle,
    /// Viewport coordinates of the element's centre, in CSS pixels.
    pub x: f64,
    pub y: f64,
    /// The locator found the element by its text as written in the page, not
    /// as CSS draws it: the action's outcome says so.
    pub as_written: bool,
}

// `PROBE_JS`'s source, as one string literal, so `SHOWN_JS` can carry the
// very same function rather than a second copy of its geometry.
macro_rules! probe_js {
    () => {
        concat!(
    "async function(settle, still, force) {\n  const disabledWhy = ",
    disabled_why_js!(),
    ";\n",
    r#"
  // A control sized to nothing is aimed at through a label a person can
  // see (the usual toggle switch; see `locator::VISIBLE_JS`).
  const sized = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0; };
  const stand = sized(this) || !this.labels ? null
    : Array.from(this.labels).find((l) => l.checkVisibility({ visibilityProperty: true }) && sized(l)) || null;
  const el = stand || this;
  // A link or a button inside that label ("I agree to the <a>terms</a>")
  // takes a click aimed at it: never the control's.
  const BLOCKS = 'a[href],button,input,select,textarea,[role=link],[role=button]';
  const blocker = (e) => {
    const b = e && e.closest ? e.closest(BLOCKS) : null;
    return !!b && b !== this && !!stand && stand.contains(b);
  };
  // An element with no box of its own (a link around a floated or placed
  // icon, or `display: contents`) is aimed at through what it holds: the
  // box of its content (`locator::VISIBLE_JS` counts it seen the same way).
  const seenContent = "#,
    content_box_js!(),
    r#";
  const contentBox = (e) => sized(e) ? null : seenContent(e);
  const seen = "#,
    seen_js!(),
    r#";
  const measure = (scroll) => {
    if (scroll) {
      const into = stand || sized(el) ? el : (Array.from(el.querySelectorAll('*')).find(sized) || el);
      into.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' });
    }
    const b = el.getBoundingClientRect();
    const drawn = Array.from(el.getClientRects()).find((c) =>
      c.width > 0 && c.height > 0 && c.right > 0 && c.left < innerWidth && c.bottom > 0 && c.top < innerHeight);
    const a = drawn || (stand ? null : contentBox(el)) || b;
    const l = Math.max(a.left, 0), r = Math.min(a.right, innerWidth), t = Math.max(a.top, 0), bt = Math.min(a.bottom, innerHeight);
    const onscreen = r > l && bt > t;
    // Inside a same-origin frame everything here is measured in the frame.
    // Walk out to the top window: shift the box by each frame's place on its
    // page (plus its border and padding), and clip it to each frame's visible
    // box. `out` keeps each enclosing page with the offset from this frame's
    // coordinates to that page's, for the cover checks below.
    let w = window, ox = 0, oy = 0;
    let cl = l, cr = r, ct = t, cb = bt;
    const out = [];
    while (w.frameElement) {
      const fe = w.frameElement, fr = fe.getBoundingClientRect(), pw = w.parent;
      // The frame's viewport starts inside its border AND its padding.
      const cs = pw.getComputedStyle(fe);
      const dx = fr.left + fe.clientLeft + (parseFloat(cs.paddingLeft) || 0);
      const dy = fr.top + fe.clientTop + (parseFloat(cs.paddingTop) || 0);
      ox += dx; oy += dy;
      cl = Math.max(cl + dx, fr.left, 0); cr = Math.min(cr + dx, fr.right, pw.innerWidth);
      ct = Math.max(ct + dy, fr.top, 0); cb = Math.min(cb + dy, fr.bottom, pw.innerHeight);
      out.push({ fe, pw, ox, oy });
      w = pw;
    }
    const allOnscreen = onscreen && cr > cl && cb > ct;
    // The point is the middle of what is LEFT once every frame has clipped
    // the box, so a button half hidden by a frame's edge is aimed at in its
    // visible half. `lx`/`ly` is that point in this frame's own coordinates.
    let lx = allOnscreen ? (cl + cr) / 2 - ox : (l + r) / 2;
    let ly = allOnscreen ? (ct + cb) / 2 - oy : (t + bt) / 2;
    // Through a label: the first point of it, middle first, that a link or
    // a button inside it does not take. `nospot` only when every point
    // tried landed in the label and on such a link or button: a point that
    // landed outside it (a backdrop over the label) keeps the middle, so
    // the hit test below says what covers it.
    let nospot = false;
    if (stand && onscreen) {
      const x0 = Math.max(l, cl - ox), x1 = Math.min(r, cr - ox), y0 = Math.max(t, ct - oy), y1 = Math.min(bt, cb - oy);
      let found = null, outside = false;
      for (const fy of [0.5, 0.25, 0.75]) {
        for (const fx of [0.5, 0.25, 0.75, 0.1, 0.9]) {
          if (found) continue;
          const x = x0 + (x1 - x0) * fx, y = y0 + (y1 - y0) * fy;
          const e = document.elementFromPoint(x, y);
          if (e && (e === this || (stand.contains(e) && !blocker(e)))) found = [x, y];
          else if (!e || !stand.contains(e)) outside = true;
        }
      }
      if (found) { lx = found[0]; ly = found[1]; } else if (!outside) { nospot = true; }
    }
    const top = onscreen ? document.elementFromPoint(lx, ly) : null;
    const label = top && top.closest ? top.closest('label') : null;
    // Words that let a click through (pointer-events: none) to the row around
    // them: the row is what the point belongs to, and what a person's click on
    // those words reaches - it is not covering them. Only an ancestor counts;
    // anything else there really is in the way.
    const through = !!top && top !== this && top.contains(this) && getComputedStyle(this).pointerEvents === 'none';
    const hit = onscreen && !!top && !nospot && !blocker(top) &&
      (top === this || this.contains(top) || through || (label && label.control === this) ||
        (!!stand && (top === stand || stand.contains(top))));
    // The point lands on an element AROUND this one (it, or something above it, lets the click through,
    // or its own box is drawn under the container's): where a person's click on it ends up, and not an
    // overlay on it. Only a forced click (`expect_no_change`) goes ahead on it.
    const around = onscreen && !!top && top !== this && !nospot && !stand && top.contains(this);
    const say = (e) => !e ? 'another element' : e.tagName.toLowerCase() + (e.id ? '#' + e.id : '') +
      (typeof e.className === 'string' && e.className.trim() ? '.' + e.className.trim().split(/\s+/).join('.') : '');
    const editable =
      (this instanceof HTMLInputElement && !this.readOnly &&
        !/^(checkbox|radio|file|button|submit|reset|image|hidden)$/.test(this.type)) ||
      (this instanceof HTMLTextAreaElement && !this.readOnly) ||
      this instanceof HTMLSelectElement || this.isContentEditable;
    // Each enclosing page must have that frame on top at the point - an
    // overlay on the page over the frame covers the element too.
    let outer = null;
    for (const o of out) {
      const there = o.pw.document.elementFromPoint(lx + o.ox, ly + o.oy);
      if (!there || (there !== o.fe && !o.fe.contains(there))) { outer = there || false; break; }
    }
    const allHit = hit && allOnscreen && outer === null;
    return {
      visible: seen(this),
      enabled: disabledWhy(this) === '',
      editable: !!editable,
      onscreen: allOnscreen, hit: allHit, around: around && allOnscreen && outer === null, nospot, x: lx + ox, y: ly + oy,
      rect: [a.left + ox, a.top + oy, a.width, a.height],
      covered_by: !allOnscreen || allHit ? '' : (outer !== null ? say(outer || null) : say(top)),
    };
  };
  // `still`: measured where it stands, never scrolled into view - an
  // inspect reads the page and must not move it (`inspect`).
  const first = measure(!still);
  // Only an element the flags already call usable is worth watching
  // across frames: anything else is reported for its flags, not its motion.
  // A forced look (`expect_no_change`) does not hold a disabled element, nor a hit on an element around it.
  if (!settle || !first.visible || !first.onscreen || (!force && !first.enabled) || !(first.hit || (force && first.around))) {
    first.stable = false;
    return first;
  }
  // Watched on every frame for at least two frames and 50 ms, and no
  // longer than the first frame it moves on. A page that paints no frames
  // (a hidden tab) never calls back, so a timer ends the watch instead and
  // the second measurement still comes 100 ms after the first.
  const box = () => { const r = el.getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; };
  const same = (p, q) => p.every((v, i) => v === q[i]);
  const from = box(), start = performance.now();
  let moved = false, over = false;
  await new Promise((done) => {
    const late = setTimeout(() => { over = true; done(); }, 100);
    let frames = 0;
    const tick = () => {
      if (over) return;
      frames += 1;
      moved = !same(box(), from);
      if (moved || (frames >= 2 && performance.now() - start >= 50)) {
        clearTimeout(late);
        done();
      } else {
        requestAnimationFrame(tick);
      }
    };
    requestAnimationFrame(tick);
  });
  const second = measure(false);
  second.stable = !moved && same(second.rect, first.rect);
  return second;
}"#
        )
    };
}

/// `this` is the element. Arguments: `settle`, `still` - measure the
/// element where it stands, without scrolling it into view first (what
/// `inspect` reads: a look that must not move the page) - and `force`: a
/// forced look (`expect_no_change`) still watches a disabled element, or one
/// whose point lands on an element around it (`around`), for stillness,
/// where any other look stops at the first flag that is not ready. The
/// flags are reported as they are either way.
///
/// Without `settle` it is one synchronous measurement (the re-check
/// `click` makes the instant before it acts). With it, an element whose
/// flags already say it is usable is measured, watched on every animation
/// frame, and measured again, and `stable` says whether its `rect` held:
/// whether it is still moving is decided inside ONE round trip, the way
/// Playwright decides it, instead of across two looks a `poll_ms` apart.
///
/// The watch lasts at least two frames AND at least 50 ms, and ends at
/// the first frame that sees it move. Two frames alone are not enough:
/// a page that moves things from a timer moves them in steps, and the
/// live fixture's `#mover` (a step every 40 ms) was seen standing still
/// across two frames and clicked (`browser_live`, 2026-10-09). 50 ms
/// catches anything that takes a step at least every 50 ms.
///
/// A page that paints no frames (a minimised or occluded window, which
/// can also throttle timers) would never call `requestAnimationFrame`
/// back, so a 100 ms timer ends the wait instead. `launch.rs` passes the
/// switches that turn that throttling off for a browser this app starts;
/// a browser the person attached some other way could still throttle,
/// and then one look takes longer, not forever. The click point is the
/// middle of the part of the rect actually inside the viewport - and inside
/// every enclosing frame's visible box, so a button half hidden by a
/// frame's edge is clicked in its visible half - and is only hit-tested
/// when some of it is on screen at all.
///
/// It is aimed at the first box the element is really drawn in
/// (`getClientRects`), not the middle of its bounding box: words that wrap
/// have a box whose middle can sit past the end of a short later line,
/// where only the element around them is (PeoplesHR's "Performance
/// Management System", 2026-10-01). A block element has one box, the same
/// as its bounding box, so for it nothing changes. `rect` stays the
/// bounding box, which is what the holding-still comparison reads. The
/// second measurement does not scroll: re-centring the element would hide
/// the very movement it is looking for.
///
/// A form control sized to nothing, with a label a person can see, is
/// measured, aimed at and hit-tested through that label, the way
/// `locator::VISIBLE_JS` counts it as seen: the usual toggle switch, whose
/// real `<input>` sits at 0 by 0 under a slider drawn in its label. A
/// click there is what a person's click on the slider does.
pub const PROBE_JS: &str = probe_js!();

/// `this` is the element. Is it shown? This is what a script's
/// `when_visible` guard asks of each match (`expect::Check::ShownToClick`),
/// by the rule a click itself waits on: `PROBE_JS`'s `visible` and
/// `onscreen`, never a second definition. The element is measured where it
/// stands. One that is visible but outside the window is scrolled into view
/// the way a click would scroll it, and measured again. Still outside after
/// that (a closed cookie banner moved off the page) means not shown, since
/// a click on it would wait out its whole time with `OFFSCREEN`. An element
/// already in view is never moved. Whether something covers it is not
/// asked.
pub const SHOWN_JS: &str = concat!(
    "async function() {
  if (!(this instanceof Element)) return false;
  const probe = ",
    probe_js!(),
    r#";
  let p = await probe.call(this, false, true);
  if (p.visible && !p.onscreen) p = await probe.call(this, false, false);
  return !!(p.visible && p.onscreen);
}"#
);

/// `this` is the element. Argument: the value.
///
/// A native select is set directly. A contenteditable has its contents put
/// in the selection. Everything else is focused and `select()`ed, so that
/// what is typed next replaces what was there - which is exactly what a
/// person does, and it means the page sees ONE input event carrying the
/// new value, never an intermediate empty one a validator could react to.
///
/// Measured on Edge 153 rather than assumed: `select()` selects in every
/// text-like input, `number` and `email` included. Only `selectionStart`
/// reads back `null` there, and nothing here needs to know the difference,
/// so there is no special case for them. `tests/suite/browser_live.rs` counts
/// the input events the page receives, so a special case cannot come back
/// unnoticed.
///
/// A date-like input is the one exception: typing into it is locale
/// dependent (the field wants its parts in the order the machine's locale
/// puts them, and a script writes `2026-03-05` whatever that order is), so
/// its value is set through the native setter and the page is told with
/// the same two events a person's edit would raise.
pub const FOCUS_JS: &str = r#"function(value) {
  if (this instanceof HTMLSelectElement) {
    const want = String(value).trim();
    const usable = (o) => !o.disabled && !(o.parentElement instanceof HTMLOptGroupElement && o.parentElement.disabled);
    const all = Array.from(this.options);
    const opt = all.find((o) => o.label.trim() === want || o.value === value)
      || all.find((o) => o.label.trim().toLowerCase() === want.toLowerCase());
    if (!opt) return 'select-missing';
    if (!usable(opt)) return 'select-disabled';
    this.value = opt.value;
    this.dispatchEvent(new Event('input', { bubbles: true }));
    this.dispatchEvent(new Event('change', { bubbles: true }));
    return 'select-ok';
  }
  this.focus();
  if (this instanceof HTMLInputElement && /^(date|time|month|week|datetime-local|color|range)$/.test(this.type)) {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(this, value);
    this.dispatchEvent(new Event('input', { bubbles: true }));
    this.dispatchEvent(new Event('change', { bubbles: true }));
    return 'set';
  }
  if (this.isContentEditable) {
    const r = document.createRange();
    r.selectNodeContents(this);
    const s = getSelection();
    s.removeAllRanges();
    s.addRange(r);
    return 'text';
  }
  try { this.select(); } catch (e) { /* typed into as it stands */ }
  return 'text';
}"#;

/// `this` is the element. Arguments: the option's label, or `null`, and its
/// value, or `null` (exactly one is given, `Action::SelectOption`). Chooses the
/// way a person's choice sets a native list: the focus, the new selection, a
/// bubbling `input` and `change`, the blur. After 150 ms the list is read
/// again, since a page whose own script puts the old choice back (a binding
/// that re-renders its list) leaves a choice that looked made and was not.
/// Answers `{ state }`: `ok` (with the `label` chosen), `not-select` (with the
/// `tag`), `missing` (with every option's `labels`), `disabled` (the `label`)
/// or `reset` (what the list `now` shows).
pub const SELECT_OPTION_JS: &str = r#"async function(byLabel, byValue) {
  if (!(this instanceof HTMLSelectElement)) {
    return { state: 'not-select', tag: this.tagName ? this.tagName.toLowerCase() : 'node' };
  }
  const want = byLabel === null ? null : String(byLabel).trim();
  const all = Array.from(this.options);
  const opt = want !== null ? all.find((o) => o.label.trim() === want) : all.find((o) => o.value === byValue);
  if (!opt) return { state: 'missing', labels: all.map((o) => o.label.trim()), values: all.map((o) => o.value) };
  const label = opt.label.trim();
  if (opt.disabled || (opt.parentElement instanceof HTMLOptGroupElement && opt.parentElement.disabled)) {
    return { state: 'disabled', label };
  }
  this.focus();
  this.selectedIndex = opt.index;
  this.dispatchEvent(new Event('input', { bubbles: true }));
  this.dispatchEvent(new Event('change', { bubbles: true }));
  this.blur();
  await new Promise((resolve) => setTimeout(resolve, 150));
  if (this.selectedIndex !== opt.index) {
    const now = this.options[this.selectedIndex];
    return { state: 'reset', now: now ? now.label.trim() : '' };
  }
  return { state: 'ok', label };
}"#;

/// `this` is the element. `FOCUS_JS` focuses it in one round trip, and
/// the text is sent in a SEPARATE one that goes wherever focus is by
/// then - so a page that moves focus in between (an autofocusing dialog,
/// a focus trap) would take the typing and the action would still report
/// "filled <target>", a false pass. This is checked immediately before
/// anything is sent.
pub const HAS_FOCUS_JS: &str = r#"function() {
  const a = document.activeElement;
  return a === this || (this.isContentEditable && this.contains(a));
}"#;

// The words a click, a fill or a wait reports a failure in. Named so the
// one place that reads failures back - `autorun::patterns`, which groups
// the same failure across cases - classifies them by these constants,
// never by a second copy of the wording that could drift away from them.

/// Nothing on the page matches the target.
pub const NOT_FOUND: &str = "not found";
/// The one element is there, and hidden.
pub const NOT_VISIBLE: &str = "is not visible";
/// Drawn, but outside the window even after scrolling it into view.
pub const OFFSCREEN: &str = "is outside the visible part of the page";
/// Said after a failure that ends in `OFFSCREEN`: a page that never comes
/// into view is most often a browser left in a bad state, and a reset gives
/// a clean page without signing in again.
pub const OFFSCREEN_RESET_HINT: &str =
    " If it stays outside the visible part once the page settles, reset_autorun_browser gives a clean page with the sign-in kept.";

/// `detail` with `OFFSCREEN_RESET_HINT` after it, once, when it says the
/// target is outside the visible part. Anything else is unchanged.
pub fn with_offscreen_hint(detail: &str) -> String {
    if detail.contains(OFFSCREEN) && !detail.contains(OFFSCREEN_RESET_HINT) {
        format!("{detail}{OFFSCREEN_RESET_HINT}")
    } else {
        detail.to_string()
    }
}
/// The element (or its fieldset) is disabled.
pub const DISABLED: &str = "is disabled";
/// A fill aimed at something that takes no typing.
pub const NOT_EDITABLE: &str = "cannot be typed into";
/// Followed by what is in the way (`tag#id.class`, or "another element").
pub const COVERED_BY: &str = "is covered by ";
/// A control drawn at no size whose label has no point a link or a button
/// inside it does not take: nothing a click could aim at is the control's.
/// Said only when every point tried was such a link or button; something
/// else over the label is reported as covering it (`COVERED_BY`).
pub const NO_FREE_SPOT: &str =
    "is drawn at no size, and every point of its label is taken by a link or a button inside it, so there is nowhere to click it";
/// It moved within the watch of every look (at least 2 frames and 50 ms).
pub const STILL_MOVING: &str = "is still moving";
/// The tail of [`matched_many`].
pub const MATCHED_MANY_TAIL: &str = " elements - narrow it, or add nth";
/// Followed by the reason the re-check just before the click found.
pub const MOVED_BEFORE_CLICK: &str = "moved or was covered just before the click: ";
/// A fill whose field gave the focus away.
pub const LOST_FOCUS: &str = "lost focus before it could be typed into";
/// A select with no such option (followed by the option, quoted).
pub const NO_OPTION: &str = "the list has no option ";
/// A select whose option is disabled (followed by the option, quoted).
pub const OPTION: &str = "the option ";
/// The most option labels a refused `select_option` lists.
pub const SELECT_LABELS_SHOWN: usize = 10;
/// The page itself refused a protocol call (followed by its message).
pub const PAGE_REFUSED: &str = "the page refused: ";

/// A target that names more than one element.
pub fn matched_many(n: usize) -> String {
    format!("matched {n}{MATCHED_MANY_TAIL}")
}

/// Why a probed element cannot be used right now, from its own flags:
/// visible, onscreen, enabled, and - only when the caller means to type
/// into it - editable, then hit. Shared between `look` (deciding whether
/// a wait is over) and `click` (re-checking the instant before it acts),
/// so the wording can never drift between the two.
///
/// `forced` (the click `expect_no_change` makes) lets a disabled element
/// through, and a hit at its centre that lands on an element AROUND it
/// (`pointer-events: none`): a person's click lands there. Not being
/// visible, in view or free of a spot problem, and being under another
/// element (an overlay), still hold it.
fn reason(p: &Value, need_editable: bool, forced: bool) -> Option<String> {
    let flag = |k: &str| p[k].as_bool().unwrap_or(false);
    if !flag("visible") {
        Some(NOT_VISIBLE.to_string())
    } else if !flag("onscreen") {
        Some(OFFSCREEN.to_string())
    } else if !forced && !flag("enabled") {
        Some(DISABLED.to_string())
    } else if need_editable && !flag("editable") {
        Some(NOT_EDITABLE.to_string())
    } else if flag("nospot") {
        Some(NO_FREE_SPOT.to_string())
    } else if !flag("hit") && !(forced && flag("around")) {
        Some(format!("{COVERED_BY}{}", p["covered_by"].as_str().unwrap_or("another element")))
    } else {
        None
    }
}

enum Look {
    Ready(Ready),
    NotYet(String),
}

async fn look<D: Driver>(d: &mut D, target: &Target, need_editable: bool) -> Result<Look, CdpError> {
    // A legacy css string clicks its first match, as it always did.
    look_with(d, target, need_editable, !target.is_legacy(), false).await
}

/// `look`, with whether two or more matches are refused said outright, and
/// whether the look is `forced` (see `reason`).
async fn look_with<D: Driver>(
    d: &mut D,
    target: &Target,
    need_editable: bool,
    refuse_many: bool,
    forced: bool,
) -> Result<Look, CdpError> {
    let found = resolve_explained(d, target).await?;
    let as_written = found.as_written;
    let handles = found.handles;
    if handles.is_empty() {
        return Ok(Look::NotYet(found.unreachable_frame.unwrap_or_else(|| NOT_FOUND.to_string())));
    }
    if handles.len() > 1 && refuse_many {
        return Ok(Look::NotYet(matched_many(handles.len())));
    }
    let handle = handles.into_iter().next().expect("checked non-empty");
    let p = if forced {
        page::call_value(d, &handle, PROBE_JS, &[json!(true), json!(false), json!(true)]).await?
    } else {
        page::call_value(d, &handle, PROBE_JS, &[json!(true)]).await?
    };
    if let Some(why) = reason(&p, need_editable, forced) {
        return Ok(Look::NotYet(why));
    }
    // Everything the flags alone can say is fine, so the one thing left
    // is whether it is still moving, which the probe itself watched for
    // across at least 2 frames and 50 ms.
    if !p["stable"].as_bool().unwrap_or(false) {
        return Ok(Look::NotYet(STILL_MOVING.to_string()));
    }
    Ok(Look::Ready(Ready {
        handle,
        x: p["x"].as_f64().unwrap_or(0.0),
        y: p["y"].as_f64().unwrap_or(0.0),
        as_written,
    }))
}

/// Could `target` be clicked right now? The readiness rule a click waits
/// for (`wait_ready`), in one look with no waiting, except that two or
/// more matches are always "no", a legacy css string's included: a click
/// may take a legacy string's first match, but a guess is never a reason
/// to leave a click out. A look that fails for any reason is "no".
pub async fn clickable_now<D: Driver>(d: &mut D, target: &Target) -> bool {
    page::release(d).await;
    matches!(look_with(d, target, false, true, false).await, Ok(Look::Ready(_)))
}

/// `clickable_now`, except that two or more matches are fine: the first is
/// looked at. For a wait that only wants to know the target is no longer
/// covered.
pub async fn clickable_first<D: Driver>(d: &mut D, target: &Target) -> bool {
    page::release(d).await;
    matches!(look_with(d, target, false, false, false).await, Ok(Look::Ready(_)))
}

/// What a wait loop says it last saw when its budget ran out inside a
/// call rather than between two of them.
pub(crate) const STILL_LOOKING: &str = "was still being checked when the time ran out";

/// Look, and keep looking, until the element can be used or the action
/// timeout runs out. The last reason seen is the one reported.
///
/// The deadline is pushed down into the driver so no single protocol call
/// can outlive this wait, and cleared on EVERY path out - which is why
/// the loop itself is a separate function rather than an early `return`
/// away from a `set_deadline(None)`.
pub async fn wait_ready<D: Driver>(
    d: &mut D,
    target: &Target,
    need_editable: bool,
    timing: &Timing,
) -> Result<Ready, Blocked> {
    wait_for_look(d, target, need_editable, false, timing).await
}

/// `wait_ready(d, target, false, timing)`, except that being disabled (`DISABLED`, `aria-disabled`) does not
/// hold it, nor a hit at its centre landing on an element AROUND it (`pointer-events: none`); one match,
/// visible, in view, still and not under another element (an overlay) are still waited for.
pub async fn wait_ready_forced<D: Driver>(d: &mut D, target: &Target, timing: &Timing) -> Result<Ready, Blocked> {
    wait_for_look(d, target, false, true, timing).await
}

async fn wait_for_look<D: Driver>(
    d: &mut D,
    target: &Target,
    need_editable: bool,
    forced: bool,
    timing: &Timing,
) -> Result<Ready, Blocked> {
    let deadline = Instant::now() + Duration::from_millis(timing.action_ms);
    d.set_deadline(Some(deadline));
    let out = keep_looking(d, target, need_editable, forced, timing, deadline).await;
    d.set_deadline(None);
    out
}

async fn keep_looking<D: Driver>(
    d: &mut D,
    target: &Target,
    need_editable: bool,
    forced: bool,
    timing: &Timing,
    deadline: Instant,
) -> Result<Ready, Blocked> {
    // Whether any look has actually completed - a page that is merely slow
    // to become usable is not the same failure as a browser that has
    // stopped answering, and the two must not be reported the same way.
    let mut looked = false;
    let mut last = STILL_LOOKING.to_string();
    loop {
        page::release(d).await;
        let seen = if forced {
            look_with(d, target, need_editable, true, true).await
        } else {
            look(d, target, need_editable).await
        };
        match seen {
            Ok(Look::Ready(r)) => return Ok(r),
            Ok(Look::NotYet(why)) => {
                looked = true;
                last = why;
            }
            // The page refusing mid-navigation is the page answering, just
            // between two documents - it counts as a completed look.
            Err(e) if e.is_transient() => {
                looked = true;
                last = e.to_string();
            }
            // No new information about the page: the browser did not
            // answer THIS call. Keep going; only the deadline decides
            // whether that is the wait ending or the browser's silence.
            Err(CdpError::Timeout { .. }) => {}
            Err(e) => return Err(Blocked::Harness(e.to_string())),
        }
        if Instant::now() >= deadline {
            return Err(if looked {
                Blocked::Page(format!("waited {}ms: {} {}", timing.action_ms, target.describe(), last))
            } else {
                Blocked::Harness(browser_silent(timing.action_ms, &target.describe()))
            });
        }
        d.idle(Duration::from_millis(timing.poll_ms)).await;
    }
}

/// A thrown page error or a vanished element is the page's own doing;
/// anything else (a dead socket, a timeout, a failed send) is the
/// browser connection's. Used wherever a `CdpError` needs to become a
/// `Blocked`.
pub(crate) fn blame(e: CdpError) -> Blocked {
    match e {
        CdpError::Protocol { message, .. } => Blocked::Page(format!("{PAGE_REFUSED}{message}")),
        CdpError::Tab(sentence) => Blocked::Page(sentence),
        other => Blocked::Harness(other.to_string()),
    }
}

/// Re-probes `ready.handle` first: the caller pauses for a highlight
/// between `wait_ready` and `click`, so the coordinate `Ready` carries is
/// stale by design. Clicks at the freshly probed point, never the one
/// `wait_ready` returned.
pub async fn click<D: Driver>(d: &mut D, ready: &Ready) -> Result<(), Blocked> {
    click_as(d, ready, false).await
}

/// `click`, re-probing under the same rule as `wait_ready_forced`.
pub async fn click_forced<D: Driver>(d: &mut D, ready: &Ready) -> Result<(), Blocked> {
    click_as(d, ready, true).await
}

/// `ready`'s element probed again, and the point a click would land on.
async fn probe_point<D: Driver>(d: &mut D, ready: &Ready, forced: bool) -> Result<(f64, f64), Blocked> {
    let p = if forced {
        page::call_value(d, &ready.handle, PROBE_JS, &[json!(false), json!(false), json!(true)]).await
    } else {
        page::call_value(d, &ready.handle, PROBE_JS, &[]).await
    }
    .map_err(blame)?;
    if let Some(why) = reason(&p, false, forced) {
        return Err(Blocked::Page(format!("{MOVED_BEFORE_CLICK}{why}")));
    }
    Ok((p["x"].as_f64().unwrap_or(ready.x), p["y"].as_f64().unwrap_or(ready.y)))
}

/// The pointer moved onto the element and nothing pressed: re-probed first,
/// as a click is, so a control that moved or is now covered is refused.
pub async fn hover<D: Driver>(d: &mut D, ready: &Ready) -> Result<(), Blocked> {
    let (x, y) = probe_point(d, ready, false).await?;
    move_to(d, x, y).await
}

async fn move_to<D: Driver>(d: &mut D, x: f64, y: f64) -> Result<(), Blocked> {
    d.call(
        "Input.dispatchMouseEvent",
        json!({ "type": "mouseMoved", "x": x, "y": y, "button": "none", "clickCount": 0, "buttons": 0 }),
    )
    .await
    .map_err(blame)?;
    Ok(())
}

/// The pointer moved to where `click_forced` will click, and no more: what a
/// page does only because the pointer is over the control (a hint, a hover
/// menu) is already showing when `expect_no_change` reads the page before
/// its click, so that is never taken for what the click did.
pub async fn hover_forced<D: Driver>(d: &mut D, ready: &Ready) -> Result<(), Blocked> {
    let (x, y) = probe_point(d, ready, true).await?;
    move_to(d, x, y).await
}

async fn click_as<D: Driver>(d: &mut D, ready: &Ready, forced: bool) -> Result<(), Blocked> {
    let (x, y) = probe_point(d, ready, forced).await?;
    for (kind, button, count, buttons) in [
        ("mouseMoved", "none", 0, 0),
        ("mousePressed", "left", 1, 1),
        ("mouseReleased", "left", 1, 0),
    ] {
        d.call(
            "Input.dispatchMouseEvent",
            json!({ "type": kind, "x": x, "y": y, "button": button, "clickCount": count, "buttons": buttons }),
        )
        .await
        .map_err(blame)?;
    }
    Ok(())
}

pub async fn fill<D: Driver>(d: &mut D, ready: &Ready, value: &str) -> Result<(), Blocked> {
    let kind = page::call_value(d, &ready.handle, FOCUS_JS, &[json!(value)]).await.map_err(blame)?;
    match kind.as_str().unwrap_or("text") {
        "select-ok" | "set" => return Ok(()),
        "select-missing" => {
            return Err(Blocked::Page(format!("{NO_OPTION}\"{value}\"")));
        }
        "select-disabled" => {
            return Err(Blocked::Page(format!("{OPTION}\"{value}\" {DISABLED}")));
        }
        _ => {}
    }
    // Nothing is sent to a field that no longer has the focus: the text
    // would land somewhere else and this would still say "filled".
    let kept = page::call_value(d, &ready.handle, HAS_FOCUS_JS, &[]).await.map_err(blame)?;
    if !kept.as_bool().unwrap_or(false) {
        return Err(Blocked::Page(format!("{LOST_FOCUS} - something else on the page took it")));
    }
    if value.is_empty() {
        for kind in ["keyDown", "keyUp"] {
            d.call(
                "Input.dispatchKeyEvent",
                json!({
                    "type": kind, "key": "Backspace", "code": "Backspace",
                    "windowsVirtualKeyCode": 8, "nativeVirtualKeyCode": 8
                }),
            )
            .await
            .map_err(blame)?;
        }
        return Ok(());
    }
    d.call("Input.insertText", json!({ "text": value })).await.map_err(blame)?;
    Ok(())
}

/// Choose an option of a native list by `label` or by `value` (exactly one;
/// `Action::SelectOption`). Answers the label of the option now chosen. A
/// target that is not a `<select>`, an option that is not there (the list's
/// own options are named, up to `SELECT_LABELS_SHOWN`), a disabled option and
/// a page that puts the old choice back are each said in words.
pub async fn select_option<D: Driver>(
    d: &mut D,
    ready: &Ready,
    label: Option<&str>,
    value: Option<&str>,
) -> Result<String, Blocked> {
    let said = page::call_value(d, &ready.handle, SELECT_OPTION_JS, &[json!(label), json!(value)])
        .await
        .map_err(blame)?;
    let text = |k: &str| said[k].as_str().unwrap_or("").to_string();
    match said["state"].as_str() {
        Some("ok") => Ok(text("label")),
        Some("not-select") => {
            Err(Blocked::Page(format!("select_option works on a native list (<select>); this is a <{}>", text("tag"))))
        }
        Some("missing") => {
            let asked = label.or(value).unwrap_or("");
            let strings = |k: &str| -> Vec<String> {
                said[k].as_array().into_iter().flatten().filter_map(|l| l.as_str().map(str::to_string)).collect()
            };
            // Asked by value, what can be asked is the values, each with its label.
            let labels: Vec<String> = match (label, strings("values")) {
                (None, values) if !values.is_empty() => {
                    values.iter().zip(strings("labels")).map(|(v, l)| format!("{v} ({l})")).collect()
                }
                _ => strings("labels"),
            };
            let has = if labels.is_empty() {
                "it has no options".to_string()
            } else {
                let shown = labels.iter().take(SELECT_LABELS_SHOWN).cloned().collect::<Vec<_>>().join(", ");
                match labels.len().checked_sub(SELECT_LABELS_SHOWN).filter(|n| *n > 0) {
                    Some(more) => format!("it has: {shown}, and {more} more"),
                    None => format!("it has: {shown}"),
                }
            };
            Err(Blocked::Page(format!("{NO_OPTION}\"{asked}\" - {has}")))
        }
        Some("disabled") => Err(Blocked::Page(format!("{OPTION}\"{}\" {DISABLED}", text("label")))),
        Some("reset") => Err(Blocked::Page(format!(
            "the list went back to \"{}\" after the choice - the page's own script reset it",
            text("now")
        ))),
        _ => Err(Blocked::Page("the list could not be read after the choice".to_string())),
    }
}
