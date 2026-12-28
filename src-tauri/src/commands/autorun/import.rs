//! Importing scripts from a file.

use crate::autorun::store;
use crate::autorun::CaseScript;
use super::*;

/// Import a BUNDLE of scripts from one file - the shape an assistant
/// writes for a whole PBI, and the shape the Auto Test screen's Import
/// button reads back.
///
/// Takes a PATH, not the file's contents: the frontend used to read the
/// file itself and hand over base64 text, but `atob` decodes base64 to a
/// latin-1 binary string, so any non-ASCII byte (an accent, a curly
/// quote, an em dash) came out mojibake, and a UTF-8 BOM made the JSON
/// look corrupt before it ever reached the parser. Reading here, in Rust,
/// with the same BOM handling `import_parser` already uses, sidesteps
/// both.
///
/// All or nothing, via `store::save_scripts_atomically`: every entry is
/// validated and serialised before a single file is written, so a bad
/// entry - or a filesystem error partway through a big bundle - never
/// leaves the tester unable to tell which cases are current. Returns the
/// case ids that landed, so the screen can say what changed rather than
/// just "done".
///
/// Every script is checked against the live app as an assistant's save is
/// (`seen_check`), in full, before anything is written, so the test cases
/// are read from Azure DevOps first: a case's own words may name what a
/// check looks for. With no way to read them the import is refused, never
/// let through unchecked.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_import_scripts(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    path: String,
    environment: String,
) -> Result<Vec<i32>, String> {
    let root = root(&app)?;
    require_project(&organization, &project)?;
    // A switch after this is refused by the write itself: `root` is then not
    // the active environment's.
    crate::commands::run_environment::environment_shown(&root, &environment)?;
    let scripts = read_import_file(&path)?;
    let cases = import_case_texts(&app, &organization, &scripts).await?;
    import_scripts(&root, &organization, &project, scripts, cases.as_ref())
}

/// The test cases' own text by case id: each step's action and expected
/// result, which the seen check reads.
pub type CaseTexts = std::collections::HashMap<i32, Vec<String>>;

/// Said when an import cannot read its scripts' test cases.
pub const IMPORT_NEEDS_CASES: &str =
    "Imported scripts are checked against the live app and their test cases; sign in and try again.";

/// Closes the list of what an import named that was never seen.
pub const IMPORT_UNSEEN_THEN: &str =
    "Explore the area with discovery so its map holds what these scripts use, then import again.";

/// The text of every case `scripts` are for, read from Azure DevOps (read
/// only). `None` when they cannot be read: signed out or offline.
async fn import_case_texts(
    app: &tauri::AppHandle,
    organization: &str,
    scripts: &[CaseScript],
) -> Result<Option<CaseTexts>, String> {
    let Ok(token) = crate::state::get_fresh_token(app).await else { return Ok(None) };
    let mut ids: Vec<i32> = scripts.iter().map(|s| s.case_id).collect();
    ids.sort_unstable();
    ids.dedup();
    match crate::ado::AdoClient::new(token).get_test_cases_by_ids(organization, &ids, None, None).await {
        Ok(cases) => Ok(Some(
            cases
                .into_iter()
                .map(|c| (c.id, crate::steps_xml::plain_texts(&c.steps)))
                .collect(),
        )),
        // Azure DevOps refuses the whole batch when any id is not a work
        // item, so it cannot say which: the ids are named back instead.
        Err(crate::ado::AdoError::NotFound) => Err(format!(
            "Azure DevOps has no work item for at least one of {}. An imported script is checked against its own test case, so nothing was imported.",
            ids.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(", ")
        )),
        Err(e) => {
            crate::applog::warn(format!("Import scripts: the test cases could not be read: {e:?}"));
            Ok(None)
        }
    }
}

/// The pure half of [`auto_run_import_scripts`]: everything that does not
/// need an `AppHandle`, so it can be exercised directly in tests the same
/// way `autorun::store`'s functions are. `cases` is the scripts' test
/// cases' text, `None` when it could not be read.
pub fn import_scripts_from_path(
    root: &std::path::Path,
    organization: &str,
    project: &str,
    path: &str,
    cases: Option<&CaseTexts>,
) -> Result<Vec<i32>, String> {
    require_project(organization, project)?;
    let scripts = read_import_file(path)?;
    import_scripts(root, organization, project, scripts, cases)
}

/// The scripts an import file holds; refused when it holds none.
fn read_import_file(path: &str) -> Result<Vec<CaseScript>, String> {
    let content =
        std::fs::read_to_string(path).map_err(|e| format!("Could not read {path}: {e}"))?;
    let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
    let scripts: Vec<CaseScript> = serde_json::from_str(content).map_err(|e| {
        format!(
            "that file is not a list of action scripts: {e}. Expected an array of {{ case_id, title, steps }}."
        )
    })?;
    if scripts.is_empty() {
        return Err("that file has no scripts in it".to_string());
    }
    Ok(scripts)
}

/// Checks and writes the scripts an import file held: all or nothing.
fn import_scripts(
    root: &std::path::Path,
    organization: &str,
    project: &str,
    mut scripts: Vec<CaseScript>,
    cases: Option<&CaseTexts>,
) -> Result<Vec<i32>, String> {
    crate::autorun::nav::check_project_rules(root, organization, project, &scripts)?;
    // An import can mark a script Must not save, never unmark one: only a
    // person saving from the editor turns the flag off.
    for sc in scripts.iter_mut() {
        if !sc.no_save && store::load_script(root, sc.case_id)?.is_some_and(|old| old.no_save) {
            sc.no_save = true;
        }
        // Every step of every imported script is checked below, so each
        // vouches for its locators once it lands.
        sc.organization = Some(organization.trim().to_string());
        sc.project = Some(project.trim().to_string());
        sc.checked = crate::autorun::proven::may_be_checked(root, organization, project, sc.case_id);
        sc.checks = crate::autorun::case_values::check_count(sc) as u32;
    }
    // With a component in use, the check and the write hold the components
    // lock, so a component save cannot slip between them.
    let check_and_save = || -> Result<(), String> {
        check_imported_seen(root, organization, project, &scripts, cases)?;
        store::save_scripts_atomically(root, &scripts).map_err(|e| e.to_string())
    };
    if scripts.iter().any(crate::autorun::seen_check::uses_components) {
        crate::autorun::components::with_components_locked(check_and_save)?;
    } else {
        check_and_save()?;
    }
    let ids: Vec<i32> = scripts.iter().map(|sc| sc.case_id).collect();
    crate::applog::info(format!("Imported {} auto-run script(s)", ids.len()));
    Ok(ids)
}

/// The save route's seen check, over every step of every imported script.
/// Every failure is listed, script by script, then what to do.
fn check_imported_seen(
    root: &std::path::Path,
    organization: &str,
    project: &str,
    scripts: &[CaseScript],
    cases: Option<&CaseTexts>,
) -> Result<(), String> {
    let cases = cases.ok_or_else(|| IMPORT_NEEDS_CASES.to_string())?;
    let map = crate::autorun::seen_check::load_checked_map(root, organization, project)?;
    // Read only when a script uses a component.
    let components = if scripts.iter().any(crate::autorun::seen_check::uses_components) {
        crate::autorun::components::load_components(root, organization, project)?
    } else {
        crate::autorun::components::ComponentFile::default()
    };
    // The Test files, so the size the app shows for one a script uploads
    // passes as the script's own data.
    let files = crate::test_files::list(&crate::test_files::folder(root, organization, project)).unwrap_or_else(|e| {
        crate::applog::warn(format!("Import scripts: the Test files could not be listed: {e}"));
        Vec::new()
    });
    let mut lines: Vec<String> = Vec::new();
    for sc in scripts {
        let Some(text) = cases.get(&sc.case_id) else {
            lines.push(format!("Case {}: Azure DevOps has no test case with this id.", sc.case_id));
            continue;
        };
        for (u, hint) in crate::autorun::seen_check::check_seen_all_hinted(&map, &components, sc, text, None, &files) {
            lines.push(match (&u.refused, hint) {
                (Some(why), _) => format!("Case {}, step {}: {why}.", sc.case_id, u.step),
                (None, hint) => format!(
                    "Case {}, step {}: {}",
                    sc.case_id,
                    u.step,
                    crate::autorun::seen_check::never_seen(&u.locator, hint.as_deref())
                ),
            });
        }
    }
    if lines.is_empty() {
        return Ok(());
    }
    crate::applog::info(format!("Import scripts refused: {} unseen locator(s) or missing case(s)", lines.len()));
    lines.push(IMPORT_UNSEEN_THEN.to_string());
    Err(lines.join("\n"))
}
