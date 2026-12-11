//! Answering the questions a skill left on a feature's wiki page.
//!
//! This module reads the "Questions and answers" page, finds each open
//! question, and fills the four answer lines under it (Answer, Answered by,
//! Answered on, Document updated), and nothing else on the page. The page text
//! is data: it is split and compared, never executed or loaded as markup.

pub mod blocks;
pub mod fill;
pub mod guard;
pub mod local;
pub mod store;
pub mod signer;
pub mod view;
pub mod read;
pub mod save;
pub mod target;
