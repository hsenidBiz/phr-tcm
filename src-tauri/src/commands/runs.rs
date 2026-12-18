//! Test execution: points, runs, results, history, and the HTML
//! execution report.

use crate::state::get_fresh_token;
use crate::{ado, ado_testplan, report};

/// The last run's comment + linked bugs for one test point, so Run Tests can
/// show why a case failed without opening the runner. Read only.
#[derive(serde::Serialize, specta::Type)]
pub struct ResultFailureDetail {
    pub comment: String,
    pub bug_ids: Vec<i32>,
}

#[derive(Clone, serde::Deserialize, specta::Type)]
pub struct RunAttachment {
    pub file_name: String,
    pub b64: String,
}

#[derive(serde::Deserialize, specta::Type)]
pub struct PointOutcome {
    pub point_id: i32,
    /// Passed / Failed / Paused / Blocked / NotApplicable - the verdicts
    /// Azure DevOps's own runner offers, and all real TestOutcome values.
    pub outcome: String,
    pub comment: Option<String>,
    pub duration_ms: Option<i32>,
    /// The case's real step ids (from TestCaseFull.step_ids), aligned with
    /// step_outcomes; both present only when steps were marked individually.
    pub step_ids: Option<Vec<String>>,
    pub step_outcomes: Option<Vec<Option<String>>>,
    /// Files (screenshots or anything else) to attach to this result.
    pub attachments: Option<Vec<RunAttachment>>,
    /// Bug work-item ids to associate with this result.
    pub bug_ids: Option<Vec<i32>>,
}

#[tauri::command]
#[specta::specta]
pub async fn list_test_points(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    plan_id: i32,
    suite_id: i32,
) -> Result<Vec<ado_testplan::TestPoint>, ado::AdoError> {
    let token = get_fresh_token(&app).await?;
    let client = ado::AdoClient::new(token);
    let mut points = client
        .get_test_points(&organization, &project, plan_id, suite_id, &[])
        .await?;
    // Tags make the list searchable, nothing more: a failure here must not
    // cost the tester their points, so they come back with empty tags.
    let case_ids: Vec<Option<i32>> = points.iter().map(|p| p.test_case_id).collect();
    match client.get_test_case_tags(&organization, &case_ids).await {
        Ok(tags) => {
            for p in &mut points {
                if let Some(t) = p.test_case_id.and_then(|id| tags.get(&id)) {
                    p.tags = t.clone();
                }
            }
        }
        Err(e) => crate::applog::warn(format!(
            "test points for suite {suite_id}: tags could not be read, searching by tag will not match: {e}"
        )),
    }
    Ok(points)
}

/// A live run's identity plus every point's result row, so the runner can
/// PATCH one case at a time as the tester advances.
#[derive(serde::Serialize, specta::Type)]
pub struct RunStarted {
    pub run_id: i32,
    pub web_url: String,
    /// point_id -> result_id, flattened to pairs for the bindings.
    pub results: Vec<PointResult>,
    /// Points Azure DevOps created no result row for - marks against these
    /// can NEVER be recorded in this run, and the runner says so up front
    /// instead of discovering it at the end.
    pub unmatched: Vec<i32>,
}

#[derive(serde::Serialize, specta::Type)]
pub struct PointResult {
    pub point_id: i32,
    pub result_id: i32,
}

/// Open a run over the session's points WITHOUT completing it - the
/// incremental half of what submit_test_run did in one shot. The runner
/// calls this lazily on the first recorded outcome, then `record_result`
/// per case as the tester clicks Next, then `finish_test_run`.
///
/// A run left open (window closed mid-session) stays In Progress in Azure
/// DevOps - which is what ADO's own runner does with a paused session,
/// and every already-recorded outcome is already saved.
#[tauri::command]
#[specta::specta]
pub async fn start_test_run(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    plan_id: i32,
    run_name: String,
    point_ids: Vec<i32>,
) -> Result<RunStarted, ado::AdoError> {
    let token = get_fresh_token(&app).await?;
    let client = ado::AdoClient::new(token);
    let run = client
        .create_test_run(&organization, &project, plan_id, &run_name, &point_ids)
        .await?;
    let rows = client.get_run_results(&organization, &project, run.run_id).await?;
    let results: Vec<PointResult> = rows
        .iter()
        .filter_map(|r| r.point_id.map(|p| PointResult { point_id: p, result_id: r.result_id }))
        .collect();
    let unmatched = point_ids
        .iter()
        .copied()
        .filter(|p| !results.iter().any(|r| r.point_id == *p))
        .collect();
    Ok(RunStarted { run_id: run.run_id, web_url: run.web_url, results, unmatched })
}

/// Record ONE case's outcome into a live run - the write behind the Next
/// button. Idempotent by nature: going back and changing a verdict PATCHes
/// the same result row again. Per-step marks and attachments are additive
/// and best-effort exactly as in the batch flow; a failure there never
/// loses the recorded outcome, and the returned list names what did not
/// attach. See `record_point_outcome` for the body - this command is just
/// the token + client wiring around it, shared with Auto Test's publish
/// step (`autorun::publish`), which is the only other caller.
#[tauri::command]
#[specta::specta]
pub async fn record_result(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    run_id: i32,
    result_id: i32,
    outcome: PointOutcome,
) -> Result<Vec<String>, ado::AdoError> {
    let token = get_fresh_token(&app).await?;
    let client = ado::AdoClient::new(token);
    record_point_outcome(&client, &organization, &project, run_id, result_id, &outcome).await
}

/// The write behind `record_result`, and behind every result Auto Test's
/// publish step records: an already-built client, one result row, one
/// outcome. Per-step marks and attachments are additive and best-effort -
/// a failure there never loses the recorded outcome, and the returned list
/// names what did not attach.
pub async fn record_point_outcome(
    client: &ado::AdoClient,
    organization: &str,
    project: &str,
    run_id: i32,
    result_id: i32,
    outcome: &PointOutcome,
) -> Result<Vec<String>, ado::AdoError> {
    client
        .update_run_results(
            organization,
            project,
            run_id,
            &[ado_testplan::OutcomeUpdate {
                id: result_id,
                outcome: outcome.outcome.clone(),
                comment: outcome.comment.clone(),
                duration_ms: outcome.duration_ms,
                bug_ids: outcome.bug_ids.clone(),
            }],
        )
        .await?;

    let mut extras_failed: Vec<String> = vec![];
    if let (Some(ids), Some(step_ocs)) = (&outcome.step_ids, &outcome.step_outcomes) {
        if let Some(details) = ado_testplan::build_iteration_details(ids, step_ocs, &outcome.outcome)
        {
            if let Err(e) = client
                .update_result_steps(organization, project, run_id, result_id, details)
                .await
            {
                crate::applog::warn(format!(
                    "run {run_id}: per-step marks for point {} were not saved: {e}",
                    outcome.point_id
                ));
                extras_failed.push(format!("step-by-step marks for test point {}", outcome.point_id));
            }
        }
    }
    if let Some(files) = &outcome.attachments {
        for att in files {
            // Rust is the boundary: whatever the page let through is checked
            // again, and a refusal names the file, never a path.
            let shown = std::path::Path::new(&att.file_name)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "a file".into());
            if let Err(why) = crate::commands::bugs::refuse_result_attachment(&att.file_name, &att.b64) {
                crate::applog::warn(format!(
                    "run {run_id}: attachment {shown} for point {} was refused: {why}",
                    outcome.point_id
                ));
                extras_failed.push(format!("{shown} (test point {}) - {why}", outcome.point_id));
                continue;
            }
            if let Err(e) = client
                .add_result_attachment(
                    organization,
                    project,
                    run_id,
                    result_id,
                    &att.b64,
                    &att.file_name,
                    "",
                )
                .await
            {
                crate::applog::warn(format!(
                    "run {run_id}: attachment {} for point {} was not saved: {e}",
                    att.file_name, outcome.point_id
                ));
                extras_failed.push(format!("{} (test point {})", att.file_name, outcome.point_id));
            }
        }
    }
    Ok(extras_failed)
}

/// Close a live run. Refused for a run nothing was recorded into - the
/// runner tracks that and never calls this before the first record.
#[tauri::command]
#[specta::specta]
pub async fn finish_test_run(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    run_id: i32,
) -> Result<(), ado::AdoError> {
    let token = get_fresh_token(&app).await?;
    ado::AdoClient::new(token)
        .complete_test_run(&organization, &project, run_id)
        .await
}

/// Reset test points to Active - the write behind DESELECTING a verdict in
/// the runner. ADO's own "reset test" (resetToActive): the point reads as
/// never-run afterwards. PATCH only; past run results are never deleted.
#[tauri::command]
#[specta::specta]
pub async fn reset_test_points(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    plan_id: i32,
    suite_id: i32,
    point_ids: Vec<i32>,
) -> Result<(), ado::AdoError> {
    let token = get_fresh_token(&app).await?;
    ado::AdoClient::new(token)
        .reset_points_to_active(&organization, &project, plan_id, suite_id, &point_ids)
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn get_result_detail(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    run_id: i32,
    result_id: i32,
) -> Result<ado_testplan::ResultDetail, ado::AdoError> {
    let token = get_fresh_token(&app).await?;
    ado::AdoClient::new(token)
        .get_result(&organization, &project, run_id, result_id)
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn result_failure_detail(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    run_id: i32,
    result_id: i32,
) -> Result<ResultFailureDetail, ado::AdoError> {
    let token = get_fresh_token(&app).await?;
    let (comment, bug_ids) = ado::AdoClient::new(token)
        .get_result_report_info(&organization, &project, run_id, result_id)
        .await?;
    Ok(ResultFailureDetail { comment, bug_ids })
}

#[tauri::command]
#[specta::specta]
pub async fn result_screenshots(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    run_id: i32,
    result_id: i32,
) -> Result<Vec<String>, ado::AdoError> {
    let token = get_fresh_token(&app).await?;
    ado::AdoClient::new(token)
        .get_result_screenshots(&organization, &project, run_id, result_id)
        .await
}

/// Every file attached to a result, with a thumbnail for each image.
#[tauri::command]
#[specta::specta]
pub async fn result_attachments(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    run_id: i32,
    result_id: i32,
) -> Result<Vec<ado_testplan::ResultAttachment>, ado::AdoError> {
    let token = get_fresh_token(&app).await?;
    ado::AdoClient::new(token)
        .get_result_attachments(&organization, &project, run_id, result_id)
        .await
}

/// Download one result attachment straight to a path the person chose. The
/// bytes go from Azure DevOps to disk in Rust and never cross IPC.
#[tauri::command]
#[specta::specta]
pub async fn save_result_attachment(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    run_id: i32,
    result_id: i32,
    attachment_id: i32,
    size_bytes: u32,
    dest_path: String,
) -> Result<(), ado::AdoError> {
    let token = get_fresh_token(&app).await?;
    ado::AdoClient::new(token)
        .download_result_attachment(
            &organization,
            &project,
            run_id,
            result_id,
            attachment_id,
            size_bytes,
            std::path::Path::new(&dest_path),
        )
        .await
        .map(|_| ())
}

/// Recent outcome history (last 5, newest first) for the given test
/// cases of a plan - the suite's cases, so the sweep knows when it can
/// stop. An empty list returns every case in the plan's 15 newest runs.
#[tauri::command]
#[specta::specta]
pub async fn run_history(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    plan_id: i32,
    test_case_ids: Vec<i32>,
) -> Result<Vec<ado_testplan::CaseHistory>, ado::AdoError> {
    let token = get_fresh_token(&app).await?;
    ado::AdoClient::new(token)
        .run_history(&organization, &project, plan_id, &test_case_ids)
        .await
}

/// Execution report for one or more suites (a folder passes all its
/// descendants): gathers points + failure details (comments, linked bugs),
/// renders the failures-first HTML to a temp file and opens the browser.
/// GET-only against ADO; writes only the local temp file.
/// `palette` is the app's live theme, so the page opens looking like the
/// app the user just came from rather than a hardcoded light page - and
/// carries the other scheme too, for the switch in the page's corner.
#[tauri::command]
#[specta::specta]
pub async fn view_execution_report(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    plan_id: i32,
    suite_ids: Vec<i32>,
    title: String,
    palette: crate::webtheme::PagePalette,
    /* Scope the report to these test cases; None = the whole suite
     * (Test Suites' folder reports pass None). */
    case_ids: Option<Vec<i32>>,
) -> Result<(), String> {
    let token = get_fresh_token(&app).await.map_err(|e| e.to_string())?;
    let client = ado::AdoClient::new(token);

    // Points per suite (deduped across a folder's overlapping suites).
    // READ_CONCURRENCY suites at a time, answers in the suites' order.
    use futures::stream::{self, StreamExt, TryStreamExt};
    let per_suite: Vec<Vec<ado_testplan::TestPoint>> = stream::iter(suite_ids.iter().copied())
        .map(|sid| client.get_test_points(&organization, &project, plan_id, sid, &[]))
        .buffered(ado::READ_CONCURRENCY)
        .try_collect()
        .await
        .map_err(|e| e.to_string())?;
    let mut points: Vec<ado_testplan::TestPoint> = vec![];
    let mut seen = std::collections::HashSet::new();
    for pts in per_suite {
        for p in pts {
            if seen.insert(p.point_id) {
                points.push(p);
            }
        }
    }
    // Run Tests passes the highlighted cases so the report covers exactly
    // what the tester picked; suite-level reports pass None.
    let points = report::filter_points_to_cases(points, case_ids.as_deref());

    // Failure details (comment + linked bugs) for failed points only.
    let failed: Vec<(i32, i32, i32)> = points
        .iter()
        .filter(|p| p.last_outcome.eq_ignore_ascii_case("failed"))
        .filter_map(|p| Some((p.point_id, p.last_run_id?, p.last_result_id?)))
        .collect();
    let infos: Vec<_> = stream::iter(failed)
        .map(|(point, run, res)| {
            let (client, organization, project) = (&client, &organization, &project);
            async move { (point, client.get_result_report_info(organization, project, run, res).await) }
        })
        .buffered(ado::READ_CONCURRENCY)
        .collect()
        .await;
    let mut failures = std::collections::HashMap::new();
    for (point, info) in infos {
        if let Ok((comment, bug_ids)) = info {
            failures.insert(point, report::FailureInfo { comment, bug_ids });
        }
    }

    let generated_at = {
        use std::time::{SystemTime, UNIX_EPOCH};
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        report::format_epoch_utc(secs)
    };
    let html = report::build_report_html(
        &title,
        &organization,
        &project,
        &points,
        &failures,
        &generated_at,
        &palette,
    );
    let path = std::env::temp_dir().join(format!(
        "execution-report-{}-{}.html",
        std::process::id(),
        points.len()
    ));
    tokio::fs::write(&path, html).await.map_err(|e| e.to_string())?;
    tauri_plugin_opener::open_path(path.to_string_lossy().as_ref(), None::<&str>)
        .map_err(|e| e.to_string())
}
