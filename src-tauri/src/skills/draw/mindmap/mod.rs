//! The test design mind map: a port of the published `mindkit.py`.

pub mod blocks;
pub mod key;
pub mod layout;
pub mod other_case;
pub mod pages;
pub mod spec;
pub mod svg;
pub mod tree;
pub mod validate;

pub use blocks::expand_blocks;
pub use other_case::{has_should, names_a_case};
pub use pages::{id_list, pages, Pages, CASES_PAGE, DESIGN_PAGE, MAP_FILE};
pub use spec::{common_tags, full_title, own_tags, upload_title, NOT_AUTOMATED, RTM, TAGS, TITLE_MAX};
pub use key::{key_items, MapKeyItem};
pub use tree::{map_tree, MapCase, MapColumns, MapNode, MapTree};
pub use svg::{draw_map, draw_map_keyless, DrawnMap};
pub use validate::{check, Checked};
