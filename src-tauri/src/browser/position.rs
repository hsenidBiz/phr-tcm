//! `expect_position`: where one element sits against another.
//!
//! A person says "the New button is in the top-right of the bar", not "it is
//! at x=702". Both elements are measured in the window (an element in a
//! frame is moved into the top window's frame of reference), and the
//! relation is judged with a pixel of give for borders and rounding. No
//! pixel size is ever asked for.

use super::cdp::{CdpError, Driver};
use super::page::{self, Handle};

/// Where the first element sits against the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    LeftOf,
    RightOf,
    Above,
    Below,
    Inside,
    InTopLeft,
    InTopRight,
    InBottomLeft,
    InBottomRight,
    /// Horizontal centres within `CENTRE_TOLERANCE_PX`.
    CentredIn,
    /// Vertical centres within `CENTRE_TOLERANCE_PX`.
    CentredVerticallyIn,
    LeftAlignedWith,
    RightAlignedWith,
    TopAlignedWith,
}

impl Relation {
    /// The relation in words, as a sentence says it: `is {words} {ref}`.
    pub fn words(self) -> &'static str {
        match self {
            Relation::LeftOf => "left of",
            Relation::RightOf => "right of",
            Relation::Above => "above",
            Relation::Below => "below",
            Relation::Inside => "inside",
            Relation::InTopLeft => "in the top-left of",
            Relation::InTopRight => "in the top-right of",
            Relation::InBottomLeft => "in the bottom-left of",
            Relation::InBottomRight => "in the bottom-right of",
            Relation::CentredIn => "centred in",
            Relation::CentredVerticallyIn => "centred vertically in",
            Relation::LeftAlignedWith => "left-aligned with",
            Relation::RightAlignedWith => "right-aligned with",
            Relation::TopAlignedWith => "top-aligned with",
        }
    }
}

/// A box in the top window: its corner, and its size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// How far a relation may be off by: borders, and rounding.
pub const TOLERANCE_PX: f64 = 1.0;

/// How far two centres may be apart and still be one centre: a box whose
/// width is odd cannot be centred to the pixel in a box whose width is even.
pub const CENTRE_TOLERANCE_PX: f64 = 2.0;

macro_rules! read_box_body {
    () => {
        r#"
  const r = this.getBoundingClientRect();
  let x = r.left, y = r.top;
  try {
    let win = this.ownerDocument.defaultView;
    while (win && win.parent && win !== win.parent) {
      const frame = win.frameElement;
      if (!frame) break;
      const f = frame.getBoundingClientRect();
      const cs = win.parent.getComputedStyle(frame);
      x += f.left + (frame.clientLeft || 0) + (parseFloat(cs.paddingLeft) || 0);
      y += f.top + (frame.clientTop || 0) + (parseFloat(cs.paddingTop) || 0);
      win = win.parent;
    }
  } catch (_) {}
  return { x: x, y: y, w: r.width, h: r.height };
"#
    };
}

/// `this` is the element. `{ x, y, w, h }`: its `getBoundingClientRect()`
/// moved into the top window's frame by adding each frame element's own
/// left and top, its border and its padding, up the `parent` chain. A parent
/// from another site cannot be asked: the walk stops there, silently, with
/// what it has. A CSS transform (a scaled or rotated frame or ancestor) is
/// not undone: the box is the one the page draws, measured by the browser,
/// which is right for a scale but is the bounding box of a rotation.
pub const READ_BOX_JS: &str = concat!("function() {", read_box_body!(), "}");

/// [`READ_BOX_JS`] for two elements in one evaluation: `this` and the
/// `other` handed in. Both boxes are read in the same instant, so a page
/// moving between two reads cannot tear one pair of boxes in two.
pub const READ_BOXES_JS: &str = concat!(
    "function(other) { const read = function() {",
    read_box_body!(),
    "}; return { a: read.call(this), b: read.call(other) }; }"
);

/// Does `rel` hold of `a` against `b`? A corner is being inside `b` with
/// the centre of `a` in that quarter of `b`; a centre within
/// `TOLERANCE_PX` of a midline counts for both halves, so a button centred
/// up the middle of a one-row bar is in its top-right when it is in the
/// right half.
pub fn holds(rel: Relation, a: Rect, b: Rect) -> bool {
    let t = TOLERANCE_PX;
    let inside = a.x >= b.x - t && a.y >= b.y - t && a.x + a.w <= b.x + b.w + t && a.y + a.h <= b.y + b.h + t;
    let (cx, cy) = (a.x + a.w / 2.0, a.y + a.h / 2.0);
    let (mx, my) = (b.x + b.w / 2.0, b.y + b.h / 2.0);
    match rel {
        Relation::LeftOf => a.x + a.w <= b.x + t,
        Relation::RightOf => a.x >= b.x + b.w - t,
        Relation::Above => a.y + a.h <= b.y + t,
        Relation::Below => a.y >= b.y + b.h - t,
        Relation::Inside => inside,
        Relation::InTopLeft => inside && cx <= mx + t && cy <= my + t,
        Relation::InTopRight => inside && cx >= mx - t && cy <= my + t,
        Relation::InBottomLeft => inside && cx <= mx + t && cy >= my - t,
        Relation::InBottomRight => inside && cx >= mx - t && cy >= my - t,
        Relation::CentredIn => (cx - mx).abs() <= CENTRE_TOLERANCE_PX,
        Relation::CentredVerticallyIn => (cy - my).abs() <= CENTRE_TOLERANCE_PX,
        Relation::LeftAlignedWith => (a.x - b.x).abs() <= t,
        Relation::RightAlignedWith => ((a.x + a.w) - (b.x + b.w)).abs() <= t,
        Relation::TopAlignedWith => (a.y - b.y).abs() <= t,
    }
}

/// A box in a sentence: `(x, y) WxH`, to whole pixels.
pub fn shown(r: &Rect) -> String {
    format!("({}, {}) {}x{}", r.x.round() as i64, r.y.round() as i64, r.w.round() as i64, r.h.round() as i64)
}

fn rect_of(v: &serde_json::Value) -> Option<Rect> {
    let n = |k: &str| v.get(k).and_then(serde_json::Value::as_f64);
    match (n("x"), n("y"), n("w"), n("h")) {
        (Some(x), Some(y), Some(w), Some(h)) => Some(Rect { x, y, w, h }),
        _ => None,
    }
}

/// The boxes of the element and of the one it is placed against, in the top
/// window, both from one evaluation of the page. A `None` is a box the page
/// did not answer with.
pub(crate) async fn read_boxes<D: Driver>(
    d: &mut D,
    h: &Handle,
    other: &Handle,
) -> Result<(Option<Rect>, Option<Rect>), CdpError> {
    let v = page::call_value_with_handles(d, h, READ_BOXES_JS, std::slice::from_ref(other)).await?;
    Ok((v.get("a").and_then(rect_of), v.get("b").and_then(rect_of)))
}
