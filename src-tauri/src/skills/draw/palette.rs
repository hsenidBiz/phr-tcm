//! The drawing scripts' fixed colours and fonts, copied verbatim from
//! flowkit.py and mindkit.py (the two agree on every constant they share).
//!
//! Hex values are right here, and the UI theming rule ("never hardcode a
//! colour") does not apply: the generated SVG is a standalone artifact
//! published to the wiki, with its own white background, not webview CSS.
//! It must look the same wherever it is opened, so it cannot follow the
//! app's theme. `tests/ui-consistency.test.ts` scans `src/` only.

pub const FONT: &str = "Segoe UI, Arial, sans-serif";
pub const MONO: &str = "Consolas, 'Courier New', monospace";
pub const INK: &str = "#1F2933";
pub const LINE: &str = "#4B5563";
pub const GREY: &str = "#5B6570";
pub const PURPLE: &str = "#6D28D9";
pub const ORANGE: &str = "#E8590C";

/// mindkit.py `LAYER`: (fill, stroke).
pub const LAYER: (&str, &str) = ("#DCEBFF", "#2F6FDE");
/// mindkit.py `SCENARIO`: (fill, stroke).
pub const SCENARIO: (&str, &str) = ("#F1F3F5", "#7B848E");

/// mindkit.py `TYPES`: case type -> (fill, stroke).
pub const TYPES: [(&str, (&str, &str)); 3] = [
    ("positive", ("#DFF3E4", "#2E8B57")),
    ("negative", ("#FDE7E7", "#C94A4A")),
    ("edge", ("#FFF3CF", "#C6951A")),
];

/// flowkit.py `STYLE`: node kind -> (fill, stroke, corner radius), in the
/// script's order. The radii are the published picture's, not the script's:
/// standard flowchart shapes (the Journeys tab draws the same), so a Process is
/// square cornered, a User input is a polygon (its radius is unused) and every
/// end is a pill (radius = half the box height).
pub const STYLE: [(&str, (&str, &str, i64)); 5] = [
    ("human", ("#DCEBFF", "#2F6FDE", 0)),
    ("system", ("#F1F3F5", "#7B848E", 0)),
    ("outcome", ("#DFF3E4", "#2E8B57", 22)),
    ("stop", ("#FDE7E7", "#C94A4A", 22)),
    ("question", ("#FFF4EC", ORANGE, 22)),
];
