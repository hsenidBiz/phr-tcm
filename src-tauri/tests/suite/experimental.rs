use v2_lib::experimental::{on, require_on, NOT_ON};

#[test]
fn off_refuses_with_the_sentence_and_on_passes() {
    assert_eq!(require_on(false), Err(NOT_ON.to_string()));
    assert_eq!(require_on(true), Ok(()));
    assert!(!NOT_ON.contains("http"));
}

#[test]
fn on_reads_the_settings_and_defaults_to_off() {
    let _g = crate::serial::app_settings();
    // Nothing in the suite calls app_settings::init, so this is the default.
    assert!(!on());
}
