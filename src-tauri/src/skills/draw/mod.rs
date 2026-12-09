//! Rust ports of the two published drawing scripts (flowkit.py, mindkit.py).
//! Their SVG output must match the Python output byte for byte, so numbers
//! and text are formatted the way Python does it (`pyfmt`).

pub mod journeys;
pub mod mindmap;
pub mod palette;
pub mod pyfmt;
