//! The sign-in recipe, quirks, navigation words, address settings and the per-environment migration note.

use crate::autorun::{roots, store};
use super::*;
use crate::commands::run_environment::change_shown;

#[tauri::command(async)]
#[specta::specta]
pub fn auto_run_load_recipe(
    app: tauri::AppHandle,
    organization: String,
    project: String,
) -> Result<Option<crate::autorun::recipe::SignInRecipe>, String> {
    crate::autorun::recipe::load_recipe(&root(&app)?, &organization, &project)
}

#[tauri::command]
#[specta::specta]
pub fn auto_run_save_recipe(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    recipe: crate::autorun::recipe::SignInRecipe,
    environment: String,
) -> Result<(), String> {
    let root = root(&app)?;
    change_shown(&root, &environment, || crate::autorun::recipe::save_recipe(&root, &organization, &project, &recipe))?;
    crate::applog::info("Auto-run sign-in recipe saved");
    Ok(())
}

#[tauri::command(async)]
#[specta::specta]
pub fn auto_run_load_quirks(
    app: tauri::AppHandle,
    organization: String,
    project: String,
) -> Result<Vec<crate::autorun::quirks::Quirk>, String> {
    crate::autorun::quirks::load_quirks(&root(&app)?, &organization, &project)
}

/// What a supervised run just saved says about the project's quirks: the
/// run pane calls this once, after its save; the review screen never does.
#[tauri::command(async)]
#[specta::specta]
pub fn auto_run_count_evidence(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    run_id: String,
) -> Result<bool, String> {
    crate::autorun::quirks::count_saved_run(
        &root(&app)?,
        &organization,
        &project,
        &run_id,
        crate::autorun::sessions::now_ms(),
    )
}

// The Known quirks list's own changes, one per button. Each is saved the
// moment it is made and answers with the whole list as saved, so the
// dialog never shows a list the file does not hold.

/// A note the person types in, added as theirs. Past the active cap it is
/// refused with the notes worth retiring.
#[tauri::command]
#[specta::specta]
pub fn auto_run_add_quirk(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    text: String,
    environment: String,
) -> Result<Vec<crate::autorun::quirks::Quirk>, String> {
    use crate::autorun::quirks::{record_in, update_quirks, FROM_AUTORUN};
    let now = crate::autorun::sessions::now_ms();
    let root = root(&app)?;
    let (_, list) = change_shown(&root, &environment, || {
        update_quirks(&root, &organization, &project, |l| record_in(l, &text, "person", FROM_AUTORUN, Vec::new(), now))
    })?;
    crate::applog::info("Auto Test: a project quirk was added");
    Ok(list)
}

/// A note's text, changed - whoever wrote it.
#[tauri::command]
#[specta::specta]
pub fn auto_run_edit_quirk(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    id: String,
    text: String,
    environment: String,
) -> Result<Vec<crate::autorun::quirks::Quirk>, String> {
    let root = root(&app)?;
    let (_, list) = change_shown(&root, &environment, || {
        crate::autorun::quirks::update_quirks(&root, &organization, &project, |l| crate::autorun::quirks::edit_in(l, &id, &text))
    })?;
    crate::applog::info("Auto Test: a project quirk was edited");
    Ok(list)
}

/// Retired by the person - any note, theirs or an assistant's, with an
/// optional reason. It stays in the file and can be restored.
#[tauri::command]
#[specta::specta]
pub fn auto_run_retire_quirk(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    id: String,
    reason: Option<String>,
    environment: String,
) -> Result<Vec<crate::autorun::quirks::Quirk>, String> {
    let now = crate::autorun::sessions::now_ms();
    let root = root(&app)?;
    let (_, list) = change_shown(&root, &environment, || {
        crate::autorun::quirks::update_quirks(&root, &organization, &project, |l| crate::autorun::quirks::retire_in(l, &id, reason.as_deref(), None, false, now))
    })?;
    crate::applog::info("Auto Test: a project quirk was retired");
    Ok(list)
}

/// A retired note, back on the active list - refused while that is full.
#[tauri::command]
#[specta::specta]
pub fn auto_run_restore_quirk(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    id: String,
    environment: String,
) -> Result<Vec<crate::autorun::quirks::Quirk>, String> {
    let root = root(&app)?;
    let (_, list) = change_shown(&root, &environment, || {
        crate::autorun::quirks::update_quirks(&root, &organization, &project, |l| crate::autorun::quirks::restore_in(l, &id))
    })?;
    crate::applog::info("Auto Test: a project quirk was restored");
    Ok(list)
}

/// A note removed from the file altogether.
#[tauri::command]
#[specta::specta]
pub fn auto_run_delete_quirk(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    id: String,
    environment: String,
) -> Result<Vec<crate::autorun::quirks::Quirk>, String> {
    let root = root(&app)?;
    let (_, list) = change_shown(&root, &environment, || {
        crate::autorun::quirks::update_quirks(&root, &organization, &project, |l| crate::autorun::quirks::delete_in(l, &id))
    })?;
    crate::applog::info("Auto Test: a project quirk was deleted");
    Ok(list)
}

/// The project's areas and its address switch, as the Areas dialog shows
/// them. A project with no file reads as no areas, switch on.
#[tauri::command(async)]
#[specta::specta]
pub fn auto_run_load_nav(
    app: tauri::AppHandle,
    organization: String,
    project: String,
) -> Result<crate::autorun::nav::NavView, String> {
    let nav = crate::autorun::nav::load_nav(&root(&app)?, &organization, &project)?;
    Ok(crate::autorun::nav::view(&nav))
}

/// The project's own save words (Setup, Save words), replaced as a whole
/// list. The built-in words are not in it and cannot be removed.
#[tauri::command]
#[specta::specta]
pub fn auto_run_set_save_words(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    words: Vec<String>,
) -> Result<crate::autorun::nav::NavView, String> {
    let nav = crate::autorun::nav::set_save_words(&root(&app)?, &organization, &project, &words)?;
    crate::applog::info(format!("Auto-run: the project has {} save words of its own", nav.save_words.len()));
    Ok(crate::autorun::nav::view(&nav))
}

/// The project's protected baseline (Setup, Protected records), replaced as
/// a whole list: names trimmed, blank and repeated ones dropped.
#[tauri::command]
#[specta::specta]
pub fn auto_run_set_protected(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    records: Vec<crate::autorun::nav::ProtectedRecord>,
) -> Result<crate::autorun::nav::NavView, String> {
    let nav = crate::autorun::nav::set_protected(&root(&app)?, &organization, &project, &records)?;
    crate::applog::info(format!("Auto-run: the project has {} protected records", nav.protected.len()));
    Ok(crate::autorun::nav::view(&nav))
}

/// The switch cannot be changed while Auto Test is in Basic. When the app's
/// own Basic mode is what holds it there, Advanced is not on offer, so the
/// sentence points at the app setting instead.
pub fn refuse_address_change(simple: bool, app_simple: bool) -> Result<(), String> {
    if app_simple {
        Err(crate::autorun::nav::APP_SIMPLE_NO_ADDRESS_CHANGE.to_string())
    } else if simple {
        Err(crate::autorun::nav::SIMPLE_NO_ADDRESS_CHANGE.to_string())
    } else {
        Ok(())
    }
}

/// "Scripts may open pages by address", saved the moment it is flipped.
#[tauri::command]
#[specta::specta]
pub fn auto_run_set_direct_urls(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    allowed: bool,
    environment: String,
) -> Result<crate::autorun::nav::NavView, String> {
    refuse_address_change(
        crate::autorun::nav::simple_now(),
        crate::app_settings::current().app_simple_mode == Some(true),
    )?;
    let root = root(&app)?;
    let nav = change_shown(&root, &environment, || {
        crate::autorun::nav::set_direct_urls(&root, &organization, &project, allowed)
    })?;
    crate::applog::info(format!(
        "Auto-run: scripts may open pages by address: {}",
        if allowed { "on" } else { "off" }
    ));
    Ok(crate::autorun::nav::view(&nav))
}

/// Forget one area, by name. The module's other areas stay. The dialog
/// asks first.
#[tauri::command]
#[specta::specta]
pub fn auto_run_remove_module_path(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    area: String,
    environment: String,
) -> Result<crate::autorun::nav::NavView, String> {
    let root = root(&app)?;
    let nav = change_shown(&root, &environment, || crate::autorun::nav::remove_path(&root, &organization, &project, &area))?;
    crate::applog::info("Auto-run area removed");
    Ok(crate::autorun::nav::view(&nav))
}

/// Put back the path an assistant's repair replaced, and clear its note
/// (`area_repair::put_old_path_back`). Nothing is replayed: Try checks it.
#[tauri::command]
#[specta::specta]
pub fn auto_run_put_old_area_path_back(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    area: String,
    environment: String,
) -> Result<crate::autorun::nav::NavView, String> {
    let root = root(&app)?;
    let nav = change_shown(&root, &environment, || {
        crate::autorun::area_repair::put_old_path_back(&root, &organization, &project, &area)
    })?;
    crate::applog::info("Auto-run: an area's path from before an assistant's repair was put back");
    Ok(crate::autorun::nav::view(&nav))
}

/// What the per-environment update did, once: the notice it left in the
/// shared root, removed as it is read. `None` when there is none to say.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_migration_note() -> Option<String> {
    let root = store::resolve_root().ok()?;
    roots::take_migration_note(&roots::shared_of(&root))
}
