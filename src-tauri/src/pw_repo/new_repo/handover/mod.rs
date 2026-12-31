//! The hand-over to the new repo: one file per case that says what Auto
//! Test's script knows, the prompts that point Claude Code at it, and the
//! fingerprint that says later whether a test has fallen behind its script.
//!
//! Nothing here holds a password, a user name, a token or a host name
//! (`redact`), and nothing of a case is logged.

pub mod facts;
pub mod file;
pub mod fingerprint;
pub mod found;
pub mod lines;
pub mod menu;
pub mod prepare;
pub mod prompts;
pub mod record;
pub mod redact;
pub mod states;
pub mod write;

pub use facts::Facts;
pub use file::OWN_MARKER;

/// What starts the line, in the comment above a test, that names the script
/// it was written from.
pub const LINE_LABEL: &str = "TCM script:";
