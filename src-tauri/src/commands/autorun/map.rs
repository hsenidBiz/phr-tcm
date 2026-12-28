//! The area map and the saved components, as the screens read them.

use super::*;
use crate::commands::run_environment::change_shown;

/// One area of the discovery map, as the Discovery card shows it.
#[derive(serde::Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct AreaView {
    /// `""` is the bucket for what belongs to no area.
    pub area: String,
    /// Milliseconds since the epoch; a JavaScript number holds it exactly.
    #[specta(type = Option<f64>)]
    pub explored_at: Option<u64>,
    pub account: Option<String>,
    pub stale: bool,
    /// Why it is stale, as a sentence; `None` when it is not.
    pub stale_reason: Option<String>,
    pub pages: u32,
    pub elements: u32,
    pub writes: Vec<crate::autorun::discovery_map::WriteEntry>,
}

#[derive(serde::Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct MapView {
    pub areas: Vec<AreaView>,
}

/// The project's discovery map at `now`, area by area. The bucket for what
/// belongs to no area is never stale: there is nothing to explore again.
pub fn map_view(root: &std::path::Path, org: &str, project: &str, now: u64) -> Result<MapView, String> {
    use crate::autorun::discovery_map::{load_map, stale_reason};
    let map = load_map(root, org, project)?;
    let areas = map
        .areas
        .into_iter()
        .map(|a| {
            let why = if a.area.is_empty() { None } else { stale_reason(&a, now) };
            AreaView {
                stale: why.is_some(),
                stale_reason: why.map(sentence_case),
                pages: a.pages.len() as u32,
                elements: a.pages.iter().map(|p| p.elements.len() as u32).sum(),
                explored_at: a.explored_at,
                account: a.account,
                writes: a.writes,
                area: a.area,
            }
        })
        .collect();
    Ok(MapView { areas })
}

/// `s` with its first letter capitalised.
fn sentence_case(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// What discovery has mapped of this project, for the Discovery card.
#[tauri::command(async)]
#[specta::specta]
pub fn auto_run_load_map(app: tauri::AppHandle, organization: String, project: String) -> Result<MapView, String> {
    map_view(&root(&app)?, &organization, &project, crate::autorun::sessions::now_ms())
}

/// Forget what discovery mapped of `area`. Saved scripts keep running;
/// new saves there need the area explored again.
#[tauri::command]
#[specta::specta]
pub fn auto_run_forget_map_area(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    area: String,
    environment: String,
) -> Result<(), String> {
    let root = root(&app)?;
    change_shown(&root, &environment, || {
        crate::autorun::discovery_map::forget_area(&root, &organization, &project, &area)
    })
}

/// Reset map in the Discovery window, offered when the map cannot be read:
/// the damaged file is moved aside (never deleted) and discovery starts an
/// empty map. Hands back where it was moved, project-relative.
#[tauri::command]
#[specta::specta]
pub fn auto_run_reset_map(app: tauri::AppHandle, organization: String, project: String, environment: String) -> Result<Option<String>, String> {
    let root = root(&app)?;
    change_shown(&root, &environment, || {
        crate::autorun::discovery_map::reset_map(&root, &organization, &project, crate::autorun::sessions::now_ms())
    })
}

/// The project's last mapping run's summary, for the Discovery dialog:
/// `None` until a mapping run has ended.
#[tauri::command(async)]
#[specta::specta]
pub fn auto_run_load_mapping_summary(
    app: tauri::AppHandle,
    organization: String,
    project: String,
) -> Result<Option<crate::autorun::mapping_summary::MappingSummary>, String> {
    crate::autorun::mapping_summary::load_summary(&root(&app)?, &organization, &project)
}

/// One saved component, as the Components dialog shows it.
#[derive(serde::Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct ComponentView {
    pub name: String,
    pub description: String,
    pub inputs: Vec<crate::autorun::components::ComponentInput>,
    pub tried_area: String,
    /// When it last ran on the live app, milliseconds since the epoch;
    /// `None` when never.
    #[specta(type = Option<f64>)]
    pub tried_at: Option<u64>,
    pub version: u32,
    /// How many times it has been changed so far.
    pub changes: u32,
    /// The saved scripts that use it, by case id. While any do, it stays.
    pub used_by_cases: Vec<i32>,
}

#[derive(serde::Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct ComponentsView {
    pub components: Vec<ComponentView>,
}

/// The project's components, each with the scripts that use it.
pub fn components_view(root: &std::path::Path, org: &str, project: &str) -> Result<ComponentsView, String> {
    use crate::autorun::components::{load_components, users_of};
    let file = load_components(root, org, project)?;
    let components = file
        .components
        .into_iter()
        .map(|c| ComponentView {
            used_by_cases: users_of(root, &c.name).cases,
            tried_at: (c.tried_at > 0).then_some(c.tried_at),
            name: c.name,
            description: c.description,
            inputs: c.inputs,
            tried_area: c.tried_area,
            version: c.version,
            changes: c.changes,
        })
        .collect();
    Ok(ComponentsView { components })
}

/// The project's components, for the Components dialog and its Setup row.
#[tauri::command(async)]
#[specta::specta]
pub fn auto_run_load_components(
    app: tauri::AppHandle,
    organization: String,
    project: String,
) -> Result<ComponentsView, String> {
    components_view(&root(&app)?, &organization, &project)
}

/// Remove a component no saved script uses (`components::remove_unused`,
/// as the assistant's retire): one in use stays, and the refusal names the
/// cases that use it. Hands back its saved name.
#[tauri::command]
#[specta::specta]
pub fn auto_run_remove_component(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    name: String,
    environment: String,
) -> Result<String, String> {
    let root = root(&app)?;
    let removed = change_shown(&root, &environment, || {
        crate::autorun::components::remove_unused(&root, &organization, &project, &name)
    })?;
    crate::applog::info(format!("Auto Test component {removed} removed"));
    Ok(removed)
}

/// Reset in the Components dialog, offered when the file cannot be read:
/// the damaged file is moved aside (never deleted). Hands back where it was
/// moved, project-relative.
#[tauri::command]
#[specta::specta]
pub fn auto_run_reset_components(app: tauri::AppHandle, organization: String, project: String, environment: String) -> Result<String, String> {
    let root = root(&app)?;
    change_shown(&root, &environment, || crate::autorun::components::reset_components(&root, &organization, &project))
}
