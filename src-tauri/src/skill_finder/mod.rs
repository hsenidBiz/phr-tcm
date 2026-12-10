//! Skill Finder: picks the Claude Code plugins that suit a person's role.
//! The catalogue is built in; later modules read the marketplaces and run
//! the `claude` CLI.

use serde::{Deserialize, Serialize};

pub mod catalogue;
pub mod describe;

/// The roles the Skill Finder asks about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
pub enum Profile {
    Developer,
    BusinessAnalyst,
    Dba,
    Qa,
}

/// Every profile, in the order the screen shows them.
pub const ALL_PROFILES: [Profile; 4] =
    [Profile::Developer, Profile::BusinessAnalyst, Profile::Dba, Profile::Qa];
