//! The app's own settings file (app-settings.json): read before any page
//! loads, so the close handler and the updater can use it. Anything it
//! cannot read is the defaults - never an error.

use v2_lib::app_settings::{load, save, AppSettings};
use v2_lib::pw_repo::kind::RepoKind;
use v2_lib::browser::viewport::{PageSize, DEFAULT_PAGE};

fn dir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[test]
fn a_missing_file_is_the_defaults() {
    let d = dir();
    assert_eq!(
        load(d.path()),
        AppSettings {
            close_to_tray: true,
            close_notice_shown: false,
            beta_updates: false,
            experimental: false,
            start_minimized: true,
            // Letting AI tools change the database unasked is a choice, never a default.
            db_auto_approve: false,
            stay_signed_in: true,
            playwright_clone: String::new(),
            playwright_new_clone: String::new(),
            playwright_new_env: String::new(),
            playwright_shown: RepoKind::Current,
            autorun_highlight: true,
            autorun_failed_video: false,
            autorun_failed_video_set: false,
            api_templates_set: false,
            auto_run_ever_on: false,
            autorun_mode: None,
            app_simple_mode: None,
            switch_markers_migrated: false,
            page_size: DEFAULT_PAGE,
            autorun_browsers: 5,
            skill_folders: Vec::new(),
            assistant_env_switch: true,
        }
    );
}

#[test]
fn an_empty_or_corrupt_file_is_the_defaults() {
    let d = dir();
    for body in ["", "{", "not json", "[]", "null"] {
        std::fs::write(d.path().join("app-settings.json"), body).unwrap();
        assert_eq!(load(d.path()), AppSettings::default(), "body {body:?}");
    }
}

#[test]
fn missing_fields_take_their_defaults_and_unknown_fields_are_ignored() {
    let d = dir();
    std::fs::write(d.path().join("app-settings.json"), r#"{"beta_updates":true,"from_the_future":1}"#).unwrap();
    assert_eq!(
        load(d.path()),
        AppSettings {
            close_to_tray: true,
            close_notice_shown: false,
            beta_updates: true,
            experimental: false,
            start_minimized: true,
            db_auto_approve: false,
            stay_signed_in: true,
            playwright_clone: String::new(),
            playwright_new_clone: String::new(),
            playwright_new_env: String::new(),
            playwright_shown: RepoKind::Current,
            autorun_highlight: true,
            autorun_failed_video: false,
            autorun_failed_video_set: false,
            api_templates_set: false,
            auto_run_ever_on: false,
            autorun_mode: None,
            app_simple_mode: None,
            switch_markers_migrated: false,
            page_size: DEFAULT_PAGE,
            autorun_browsers: 5,
            skill_folders: Vec::new(),
            assistant_env_switch: true,
        }
    );
}

#[test]
fn saved_settings_read_back() {
    let d = dir();
    let s = AppSettings {
        close_to_tray: false,
        close_notice_shown: true,
        beta_updates: true,
        experimental: false,
        start_minimized: false,
        db_auto_approve: true,
        stay_signed_in: false,
        playwright_clone: "C:/clone".into(),
        playwright_new_clone: "C:/new-clone".into(),
        playwright_new_env: "qa_alpha".into(),
        playwright_shown: RepoKind::New,
        autorun_highlight: false,
        autorun_failed_video: true,
        autorun_failed_video_set: false,
        api_templates_set: false,
        auto_run_ever_on: false,
        autorun_mode: None,
        app_simple_mode: None,
        switch_markers_migrated: false,
        page_size: PageSize { width: 1920, height: 1080 },
        autorun_browsers: 3,
        skill_folders: Vec::new(),
        assistant_env_switch: true,
    };
    save(d.path(), &s).unwrap();
    assert_eq!(load(d.path()), s);
}

#[test]
fn save_creates_the_folder() {
    let d = dir();
    let nested = d.path().join("a").join("b");
    save(&nested, &AppSettings::default()).unwrap();
    assert_eq!(load(&nested), AppSettings::default());
}

/// Start with Windows registers the app with the argument that makes it
/// start in the tray - the same one `start_hidden` looks for.
#[test]
fn start_with_windows_asks_for_a_hidden_start() {
    use v2_lib::tray::{start_hidden, AUTOSTART_ARGS};
    let launch = std::iter::once("v2.exe".to_string()).chain(AUTOSTART_ARGS.iter().map(|a| a.to_string()));
    assert!(start_hidden(launch));
}

/// A settings file from before Start minimized existed keeps today's
/// behaviour: the sign-in start stays in the tray.
#[test]
fn an_older_file_starts_minimized() {
    let d = dir();
    std::fs::write(d.path().join("app-settings.json"), r#"{"close_to_tray":true,"close_notice_shown":true,"beta_updates":false}"#).unwrap();
    assert!(load(d.path()).start_minimized);
}

/// Stay signed in arrives on for everyone: a settings file from before it
/// existed turns it on, the same as a fresh install.
#[test]
fn an_older_file_stays_signed_in() {
    let d = dir();
    std::fs::write(d.path().join("app-settings.json"), r#"{"close_to_tray":true,"beta_updates":false,"start_minimized":true}"#).unwrap();
    assert!(load(d.path()).stay_signed_in);
}

#[test]
fn highlight_defaults_on() {
    assert!(AppSettings::default().autorun_highlight);
    // A file written before the setting existed reads as on.
    let d = dir();
    std::fs::write(d.path().join("app-settings.json"), r#"{"beta_updates":true}"#).unwrap();
    assert!(load(d.path()).autorun_highlight);
}

#[test]
fn failed_case_video_defaults_off() {
    assert!(!AppSettings::default().autorun_failed_video);
    // A file written before the setting existed reads as off.
    let d = dir();
    std::fs::write(d.path().join("app-settings.json"), r#"{"beta_updates":true}"#).unwrap();
    assert!(!load(d.path()).autorun_failed_video);
}

#[test]
fn the_browser_limit_defaults_to_five_and_is_held_to_one_to_eight() {
    use v2_lib::app_settings::clamp_autorun_browsers;
    assert_eq!(AppSettings::default().autorun_browsers, 5);
    assert_eq!([0, 1, 5, 8, 9, 255].map(clamp_autorun_browsers), [1, 1, 5, 8, 8, 8]);
    // A hand-edited file with a value out of range still loads; the rest is kept.
    let d = dir();
    std::fs::write(d.path().join("app-settings.json"), r#"{"autorun_browsers": 40, "beta_updates": true}"#).unwrap();
    let loaded = load(d.path());
    assert!(loaded.beta_updates);
    assert_eq!(v2_lib::app_settings::clamp_autorun_browsers(loaded.autorun_browsers), 8);
}

#[test]
fn an_unusable_browser_limit_costs_nothing_else() {
    for bad in ["300", "-1", "\"5\"", "2.5", "null"] {
        let d = dir();
        std::fs::write(d.path().join("app-settings.json"), format!(r#"{{"autorun_browsers": {bad}, "beta_updates": true}}"#)).unwrap();
        let loaded = load(d.path());
        assert!(loaded.beta_updates, "{bad} reset the other settings");
        assert_eq!(v2_lib::app_settings::clamp_autorun_browsers(loaded.autorun_browsers), 5, "{bad}");
    }
}

#[test]
fn experimental_is_off_by_default_and_read_from_the_file() {
    let d = dir();
    assert!(!load(d.path()).experimental);
    std::fs::write(d.path().join("app-settings.json"), r#"{"experimental":true}"#).unwrap();
    assert!(load(d.path()).experimental);
}
