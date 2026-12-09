//! The test design mind map: a port of the published `mindkit.py`.

pub mod layout;
pub mod other_case;
pub mod svg;
pub mod validate;

pub use other_case::names_a_case;
pub use svg::{draw_map, DrawnMap};
pub use validate::{check, Checked};
