//! The app's own settings (`crate::app_settings`), for the Settings screen.

use crate::app_settings::{self, AppSettings};
use crate::browser::viewport::{self, PageSize, DEFAULT_PAGE};

/// The settings as the app is using them now.
#[tauri::command]
#[specta::specta]
pub fn get_app_settings() -> AppSettings {
    app_settings::current()
}

/// Whether closing the main window keeps the app running in the tray.
#[tauri::command]
#[specta::specta]
pub fn set_close_to_tray(on: bool) -> Result<AppSettings, String> {
    app_settings::update(|s| s.close_to_tray = on).map_err(|e| {
        crate::applog::warn(format!("saving the close-to-tray setting failed: {e}"));
        "The setting could not be saved. Settings → Logs has the details.".to_string()
    })
}

/// Whether an assistant may switch to a test environment. Read when it asks.
#[tauri::command]
#[specta::specta]
pub fn set_assistant_env_switch(on: bool) -> Result<AppSettings, String> {
    app_settings::update(|s| s.assistant_env_switch = on).map_err(|e| {
        crate::applog::warn(format!("saving the environment switching setting failed: {e}"));
        "The setting could not be saved. Settings → Logs has the details.".to_string()
    })
}

/// The folder of the Playwright automation clone scripts export into.
#[tauri::command]
#[specta::specta]
pub async fn set_playwright_clone(app: tauri::AppHandle, path: String) -> Result<AppSettings, String> {
    let path = crate::pw_repo::kind::current_folder(&path)?;
    save_playwright(app, move |s| {
        s.playwright_clone = path;
        true
    })
    .await
}

/// Saves a change to the Playwright settings, off the main thread. When
/// `change` answers true the agent files catch up: they carry the current
/// repo's rules, so a different clone gives different text.
pub(crate) async fn save_playwright(
    app: tauri::AppHandle,
    change: impl FnOnce(&mut AppSettings) -> bool + Send + 'static,
) -> Result<AppSettings, String> {
    let job = tauri::async_runtime::spawn_blocking(move || {
        let mut resync = false;
        let saved = app_settings::update(|s| resync = change(s)).map_err(|e| {
            crate::applog::warn(format!("saving the Playwright setting failed: {e}"));
            "The setting could not be saved. Settings → Logs has the details.".to_string()
        })?;
        if resync {
            crate::commands::modules::resync_agents(&app);
        }
        Ok::<AppSettings, String>(saved)
    });
    job.await.unwrap_or_else(|e| {
        crate::applog::warn(format!("saving the Playwright setting stopped early: {e}"));
        Err("The setting could not be saved. Settings → Logs has the details.".to_string())
    })
}

/// Whether the app is registered to start at sign-in. Read from the
/// registry each time, so the switch always shows the truth.
#[tauri::command]
#[specta::specta]
pub fn get_autostart(app: tauri::AppHandle) -> bool {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().unwrap_or_else(|e| {
        crate::applog::warn(format!("reading Start with Windows failed, showing it as off: {e}"));
        false
    })
}

/// Register or unregister the start at sign-in. Answers the state after.
#[tauri::command]
#[specta::specta]
pub fn set_autostart(app: tauri::AppHandle, on: bool) -> Result<bool, String> {
    use tauri_plugin_autostart::ManagerExt;
    let launcher = app.autolaunch();
    let done = if on { launcher.enable() } else { launcher.disable() };
    done.map_err(|e| {
        crate::applog::warn(format!("changing Start with Windows failed: {e}"));
        "Start with Windows could not be changed. Settings → Logs has the details.".to_string()
    })?;
    Ok(launcher.is_enabled().unwrap_or(on))
}

/// Whether update checks include beta builds. Turning it off on a beta
/// build keeps that build until a newer stable one ships - the updater
/// never downgrades.
#[tauri::command]
#[specta::specta]
pub fn set_beta_updates(on: bool) -> Result<AppSettings, String> {
    app_settings::update(|s| s.beta_updates = on).map_err(|e| {
        crate::applog::warn(format!("saving the beta updates setting failed: {e}"));
        "The setting could not be saved. Settings → Logs has the details.".to_string()
    })
}

/// Whether experimental features are shown. Hiding them removes nothing:
/// installed skills stay on disk and come back when it is turned on again.
#[tauri::command]
#[specta::specta]
pub async fn set_experimental(app: tauri::AppHandle, on: bool) -> Result<(), String> {
    app_settings::update(|s| s.experimental = on).map_err(|e| {
        crate::applog::warn(format!("saving the experimental setting failed: {e}"));
        "The setting could not be saved. Settings → Logs has the details.".to_string()
    })?;
    // The slash command and the allow rules follow the switch: files and a
    // PATH search, so on a blocking thread.
    crate::commands::modules::resync_commands_blocking(&app).await;
    Ok(())
}

/// Whether a start at sign-in stays hidden in the tray (on) or opens the
/// window (off). Read at start-up, so the Windows startup entry itself never
/// changes with it.
#[tauri::command]
#[specta::specta]
pub fn set_start_minimized(on: bool) -> Result<AppSettings, String> {
    app_settings::update(|s| s.start_minimized = on).map_err(|e| {
        crate::applog::warn(format!("saving the start minimized setting failed: {e}"));
        "The setting could not be saved. Settings → Logs has the details.".to_string()
    })
}

/// Whether Auto Test outlines and pauses before each action, in a watched run
/// and in the supervised browser. Read when a run or a supervised step starts.
#[tauri::command]
#[specta::specta]
pub fn set_autorun_highlight(on: bool) -> Result<AppSettings, String> {
    app_settings::update(|s| s.autorun_highlight = on).map_err(|e| {
        crate::applog::warn(format!("saving the highlight setting failed: {e}"));
        "The setting could not be saved. Settings → Logs has the details.".to_string()
    })
}

/// Whether an unattended Auto Test run keeps a video of each case that fails
/// or is blocked. Read when a run starts.
#[tauri::command]
#[specta::specta]
pub fn set_autorun_failed_video(on: bool) -> Result<AppSettings, String> {
    app_settings::update(|s| {
        s.autorun_failed_video = on;
        s.autorun_failed_video_set = true;
    }).map_err(|e| {
        crate::applog::warn(format!("saving the failed-case video setting failed: {e}"));
        "The setting could not be saved. Settings → Logs has the details.".to_string()
    })
}

/// Pick Basic or Advanced Auto Test. Advanced is refused while the app's
/// Basic mode is on.
#[tauri::command]
#[specta::specta]
pub fn set_autorun_mode(mode: app_settings::AutorunMode) -> Result<AppSettings, String> {
    if let Some(why) = crate::simple_mode::autorun_mode_refusal(app_settings::current().app_simple_mode, mode) {
        return Err(why.to_string());
    }
    app_settings::update(|s| s.autorun_mode = Some(mode)).map_err(|e| {
        crate::applog::warn(format!("saving the Auto Test mode failed: {e}"));
        "The setting could not be saved. Settings → Logs has the details.".to_string()
    })
}

/// Turn the app-wide Basic mode on or off. On saves the choice, then
/// switches every module on (never the held-back one) so nothing Basic mode
/// hides stops working; a module that fails is named and the choice stays
/// saved. Off saves the choice and changes no module.
#[tauri::command]
#[specta::specta]
pub async fn set_app_simple_mode(app: tauri::AppHandle, on: bool) -> Result<crate::simple_mode::SimpleModeAnswer, String> {
    let before = crate::modules::current();
    let simple_before = crate::simple_view::is_on();
    let not_switched_on = crate::simple_mode::set_app_simple_mode_via(
        &mut (),
        on,
        |_, on| {
            app_settings::update(|s| crate::simple_mode::apply_simple_choice(s, on)).map(|_| ()).map_err(|e| {
                crate::applog::warn(format!("saving the Basic mode setting failed: {e}"));
                "The setting could not be saved. Settings → Logs has the details.".to_string()
            })
        },
        |_| crate::simple_mode::switch_all_on(),
    )?;
    // Basic mode hides tools from the assistants (and their slash commands),
    // so a change of it re-syncs the files just as a module change does.
    if crate::modules::current() != before || crate::simple_view::is_on() != simple_before {
        crate::commands::modules::resync_commands_blocking(&app).await;
    }
    Ok(crate::simple_mode::SimpleModeAnswer { settings: app_settings::current(), not_switched_on })
}

/// Record that the old per-screen switch markers have been looked at.
#[tauri::command]
#[specta::specta]
pub fn set_switch_markers_migrated() -> Result<AppSettings, String> {
    app_settings::update(|s| s.switch_markers_migrated = true).map_err(|e| {
        crate::applog::warn(format!("saving the switch marker migration failed: {e}"));
        "The setting could not be saved. Settings → Logs has the details.".to_string()
    })
}

/// The page size every browser the app drives shows.
#[tauri::command]
#[specta::specta]
pub fn get_page_size() -> PageSize {
    viewport::current()
}

/// Save the page size. A size outside `viewport::MIN_PAGE..=MAX_PAGE` is
/// refused and nothing is saved. A browser already open keeps its size; the
/// next one the app opens uses this one.
#[tauri::command]
#[specta::specta]
pub fn set_page_size(size: PageSize) -> Result<PageSize, String> {
    let size = viewport::validate(size)?;
    app_settings::update(|s| s.page_size = size).map_err(|e| {
        crate::applog::warn(format!("saving the page size failed: {e}"));
        "The setting could not be saved. Settings → Logs has the details.".to_string()
    })?;
    Ok(size)
}

/// Put the page size back to what the app ships with. A save that fails says
/// so, in the sentence a failed `set_page_size` uses.
#[tauri::command]
#[specta::specta]
pub fn reset_page_size() -> Result<PageSize, String> {
    app_settings::update(|s| s.page_size = DEFAULT_PAGE).map_err(|e| {
        crate::applog::warn(format!("resetting the page size failed: {e}"));
        "The setting could not be saved. Settings → Logs has the details.".to_string()
    })?;
    Ok(viewport::current())
}

/// How many Auto Test browsers may be open at once.
#[tauri::command]
#[specta::specta]
pub fn get_autorun_browsers() -> u8 {
    app_settings::autorun_browser_limit()
}

/// Save how many Auto Test browsers may be open at once. A value outside
/// 1 to 8 is held to that range. Lowering it closes no browser; it only stops
/// new ones until the count falls below it. Answers what was saved.
#[tauri::command]
#[specta::specta]
pub fn set_autorun_browsers(count: u8) -> Result<u8, String> {
    let count = app_settings::clamp_autorun_browsers(count);
    app_settings::update(|s| s.autorun_browsers = count).map_err(|e| {
        crate::applog::warn(format!("saving the browser limit failed: {e}"));
        "The setting could not be saved. Settings → Logs has the details.".to_string()
    })?;
    Ok(count)
}

/// Stay signed in. Off removes the kept sign-in from Credential Manager at
/// once; on keeps the current one, so the very next launch goes straight in.
#[tauri::command]
#[specta::specta]
pub fn set_stay_signed_in(app: tauri::AppHandle, on: bool) -> Result<AppSettings, String> {
    let settings = app_settings::update(|s| s.stay_signed_in = on).map_err(|e| {
        crate::applog::warn(format!("saving the stay signed in setting failed: {e}"));
        "The setting could not be saved. Settings → Logs has the details.".to_string()
    })?;
    crate::saved_session::keep_for_next_launch(&app);
    Ok(settings)
}
