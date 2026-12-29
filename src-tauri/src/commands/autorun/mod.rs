//! The supervised runner's IPC surface.
//!
//! NOTHING here calls Azure DevOps - sending a reviewed run there is
//! `commands::autorun_publish`, a separate command reached only by the
//! Send button. The browser session lives for as long as the screen keeps
//! it open; steps run against it one at a time, driven by the human
//! clicking through.
//!
//! The code is split by area; every item is re-exported here, so each path
//! `commands::autorun::item` is what it was.

mod session;
mod types;
mod open;
mod activity;
mod map;
mod slots;
mod browser;
mod release;
mod reset;
mod step;
mod replay;
mod setup;
mod recordings;
mod scripts;
mod import;
mod case_change;
mod runs;
mod accounts;
mod settings;

pub use session::*;
pub use types::*;
pub use open::*;
pub use activity::*;
pub use map::*;
pub use slots::*;
pub use browser::*;
pub use release::*;
pub use reset::*;
pub use step::*;
pub use replay::*;
pub use setup::*;
pub use recordings::*;
pub use scripts::*;
pub use import::*;
pub use case_change::*;
pub use runs::*;
pub use accounts::*;
pub use settings::*;
