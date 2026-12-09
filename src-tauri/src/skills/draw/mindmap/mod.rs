//! The test design mind map: a port of the published `mindkit.py`.

pub mod layout;
pub mod other_case;
pub mod pages;
pub mod svg;
pub mod validate;

pub use other_case::names_a_case;
pub use pages::{id_list, pages, Pages, CASES_PAGE, DESIGN_PAGE, MAP_FILE};
pub use svg::{draw_map, DrawnMap};
pub use validate::{check, Checked};
