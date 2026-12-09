use v2_lib::experimental::{on, require, require_on, NOT_ON};

#[test]
fn off_refuses_with_the_sentence_and_on_passes() {
    assert_eq!(require_on(false), Err(NOT_ON.to_string()));
    assert_eq!(require_on(true), Ok(()));
    assert!(!NOT_ON.contains("http"));
}

/// Puts the switch back off when the test ends, passed or not, so no other
/// test in this binary sees it on.
struct SwitchOff;

impl Drop for SwitchOff {
    fn drop(&mut self) {
        let _ = v2_lib::app_settings::update(|s| s.experimental = false);
    }
}

#[test]
fn on_and_require_follow_the_saved_setting() {
    let _g = crate::serial::app_settings();
    let d = tempfile::tempdir().unwrap();
    // Declared after `d`, so it drops first and its save still has a folder.
    let _off = SwitchOff;
    std::fs::write(d.path().join("app-settings.json"), r#"{"experimental":true}"#).unwrap();
    v2_lib::app_settings::init(d.path().to_path_buf());

    assert!(on());
    assert_eq!(require(), Ok(()));

    v2_lib::app_settings::update(|s| s.experimental = false).expect("the setting was not saved");
    assert!(!on());
    assert_eq!(require(), Err(NOT_ON.to_string()));
}
