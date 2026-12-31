//! What keeps a secret out of the hand-over: the script is redacted before
//! any code is made from it, and every other text is swept. `secrets` says
//! what the secrets are, `sweep` takes them out of a text, `script` knows
//! what each of an action's texts is.

mod script;
mod secrets;
mod sweep;

pub use secrets::Secrets;

/// What stands where a secret value was.
pub const LEFT_OUT: &str = "<left out: a secret>";
