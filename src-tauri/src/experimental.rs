//! The one Rust read of the Experimental features switch. Every command that
//! belongs to an experimental feature starts with `require()`.

/// Shown to the user when an experimental command is called while it is off.
pub const NOT_ON: &str = "Turn on Experimental features in Settings → General first.";

/// Whether Experimental features are turned on.
pub fn on() -> bool {
    crate::app_settings::current().experimental
}

/// Ok when the given switch value is on, the user-facing sentence otherwise.
pub fn require_on(on: bool) -> Result<(), String> {
    if on {
        Ok(())
    } else {
        Err(NOT_ON.to_string())
    }
}

/// Ok when Experimental features are on.
pub fn require() -> Result<(), String> {
    require_on(on())
}

/// Whether the skill tools and routes are offered: Experimental on, and Basic
/// mode off (no screen to answer a question there).
pub fn offered(on: bool, simple: bool) -> bool {
    on && !simple
}

/// `offered` with the saved switches.
pub fn tools_offered() -> bool {
    offered(on(), crate::simple_view::is_on())
}

/// Whether the tools that ask the person (`ask_user`, `skill_publish`) are
/// offered now: the skill tools are, and a screen can answer a question.
pub fn asking_on() -> bool {
    crate::skills::ask::asking_offered(tools_offered(), crate::skills::ask::SCREEN_READY)
}
