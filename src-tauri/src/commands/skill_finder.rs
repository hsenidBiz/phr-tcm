//! The Skill Finder's commands. Each refuses while Experimental features
//! are off; the writes also refuse in a development build, before any read.

use crate::skill_finder::claude_plugins::{probe, ClaudeCli};
use crate::skill_finder::describe::foundry_text;
use crate::skill_finder::install::{install_in, install_profile_in, listed_for, uninstall_in};
use crate::skill_finder::listing::{absent_kits, assemble, FinderListing};
use crate::skill_finder::official::official_list;
use crate::skill_finder::{InstallOutcome, Profile};
use crate::skills::source::GithubFoundry;

/// `ClaudeCli::find` probes files and spawns `where`: keep it off the workers.
async fn find_cli() -> Option<ClaudeCli> {
    tauri::async_runtime::spawn_blocking(ClaudeCli::find).await.ok().flatten()
}

#[tauri::command]
#[specta::specta]
pub async fn skill_finder_list(refresh: bool) -> Result<FinderListing, String> {
    crate::experimental::require()?;
    let source = GithubFoundry::live();
    let (text, official) =
        tokio::join!(foundry_text(&source, refresh), official_list(&source, refresh));
    let cli = find_cli().await;
    let found = probe(cli.as_ref()).await;
    Ok(assemble(
        text.as_deref().map_err(String::as_str),
        official.as_deref().map_err(String::as_str),
        &found,
        crate::ai_tools::dev_build(),
    ))
}

#[tauri::command]
#[specta::specta]
pub async fn skill_finder_install(marketplace: String, plugin: String) -> Result<InstallOutcome, String> {
    crate::experimental::require()?;
    super::ai_tools::not_in_dev()?;
    let listed = listed_for(&GithubFoundry::live(), &marketplace, &plugin).await?;
    let cli = find_cli().await;
    install_in(
        cli.as_ref(),
        &marketplace,
        &plugin,
        &listed,
        crate::ai_tools::dev_build(),
        crate::experimental::on(),
    )
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn skill_finder_install_profile(profile: Profile) -> Result<Vec<InstallOutcome>, String> {
    crate::experimental::require()?;
    super::ai_tools::not_in_dev()?;
    let text = foundry_text(&GithubFoundry::live(), false).await;
    let absent = absent_kits(&text);
    let cli = find_cli().await;
    install_profile_in(
        cli.as_ref(),
        profile,
        &absent,
        crate::ai_tools::dev_build(),
        crate::experimental::on(),
    )
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn skill_finder_uninstall(marketplace: String, plugin: String) -> Result<InstallOutcome, String> {
    crate::experimental::require()?;
    super::ai_tools::not_in_dev()?;
    let cli = find_cli().await;
    uninstall_in(cli.as_ref(), &marketplace, &plugin, crate::ai_tools::dev_build(), crate::experimental::on())
        .await
}
