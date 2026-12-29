//! What an assistant is told when a test case changed after its Auto Test
//! script was written. Every read made here is bounded and fails silently
//! into no claim; the script's own record (`written_for`) is never told.

use std::path::Path;
use std::time::Duration;

use futures::stream::{self, StreamExt};

use super::*;
use crate::ado::{AdoClient, TestCaseFull, READ_CONCURRENCY};
use crate::autorun::case_change::{self, CaseChange, CaseNow, WrittenFor};
use crate::autorun::seen_check::legacy_scripts_count;
use crate::commands::autorun::{script_here, with_words_from_then};

/// How long an answer may wait on each read made for this.
const READ_WITHIN: Duration = Duration::from_secs(10);

/// What `case_id`'s script keeps of its case, when there is something to
/// compare with.
fn known_record(root: &Path, ctx: &BridgeContext, legacy: bool, case_id: i32) -> Option<WrittenFor> {
    script_here(root, &ctx.org, legacy, case_id)?.written_for.filter(|w| w.known().is_some())
}

/// What changed in each of `case_ids` since its script was written, with the
/// old wording where it can be read. Nothing when signed out.
async fn changes(ctx: &BridgeContext, client: Option<&AdoClient>, root: &Path, case_ids: &[i32]) -> Vec<CaseChange> {
    let Some(client) = client else { return Vec::new() };
    let legacy = legacy_scripts_count(root, &ctx.org, &ctx.project);
    let written: Vec<(i32, WrittenFor)> =
        case_ids.iter().filter_map(|&id| Some((id, known_record(root, ctx, legacy, id)?))).collect();
    if written.is_empty() {
        return Vec::new();
    }
    let ids: Vec<i32> = written.iter().map(|(id, _)| *id).collect();
    let preconditions_ref = ctx.preconditions_ref.as_deref();
    let read = client.get_test_cases_by_ids(&ctx.org, &ids, None, preconditions_ref);
    let Ok(Ok(cases)) = tokio::time::timeout(READ_WITHIN, read).await else {
        crate::applog::warn("Auto Test: cases could not be checked for changes since their scripts were written");
        return Vec::new();
    };
    let found: Vec<(&WrittenFor, CaseChange)> = written
        .iter()
        .filter_map(|(id, w)| {
            let case = cases.iter().find(|c| c.id == *id)?;
            Some((w, case_change::change(w, &CaseNow::from_case(case, preconditions_ref.is_some()))?))
        })
        .collect();
    // Built before they are streamed, so the future stays `Send`.
    let reads: Vec<_> = found
        .iter()
        .map(|(w, change)| with_words_from_then(client, &ctx.org, w, change.clone(), preconditions_ref))
        .collect();
    let with_words = stream::iter(reads).buffered(READ_CONCURRENCY).collect::<Vec<_>>();
    match tokio::time::timeout(READ_WITHIN, with_words).await {
        Ok(with_words) => with_words,
        Err(_) => found.into_iter().map(|(_, change)| change).collect(),
    }
}

/// The `case_changed` lines of one script's read.
pub(crate) async fn script_change_lines(
    ctx: &BridgeContext,
    client: Option<&AdoClient>,
    root: &Path,
    case_id: i32,
) -> Option<Vec<String>> {
    changes(ctx, client, root, &[case_id]).await.first().map(case_change::lines)
}

/// The section of a failures answer for the stopped cases that changed.
pub(crate) async fn failures_section(
    ctx: &BridgeContext,
    client: Option<&AdoClient>,
    root: &Path,
    stopped: &[i32],
) -> Option<String> {
    let found = changes(ctx, client, root, stopped).await;
    if found.is_empty() {
        return None;
    }
    let mut out = "## Test cases changed since their scripts were written".to_string();
    for change in &found {
        out.push_str(&format!("\ncase {}:", change.case_id));
        for line in case_change::lines(change) {
            out.push_str(&format!("\n  {line}"));
        }
    }
    Some(out)
}

/// Add `script_case_changed`, naming what differs, to each record of `page`
/// whose case changed since its script was written. From the cases already
/// read: nothing is fetched.
pub(crate) fn mark_changed_records(ctx: &BridgeContext, cases: &[TestCaseFull], page: &mut serde_json::Value) {
    if !crate::modules::on(crate::modules::Module::AutoRun) {
        return;
    }
    let (Ok(root), Some(records)) = (autorun_root(), page["test_cases"].as_array_mut()) else { return };
    let legacy = legacy_scripts_count(&root, &ctx.org, &ctx.project);
    for record in records {
        let Some(case) = cases.iter().find(|c| record["id"].as_i64() == Some(i64::from(c.id))) else { continue };
        let Some(written) = known_record(&root, ctx, legacy, case.id) else { continue };
        let now = CaseNow::from_case(case, ctx.preconditions_ref.is_some());
        if let Some(change) = case_change::change(&written, &now) {
            record["script_case_changed"] = serde_json::json!(case_change::names(&change));
        }
    }
}

/// The save's line for a script whose case still differs from what it was
/// written for.
pub(crate) fn still_to_update(written: &WrittenFor, now: &CaseNow) -> Option<String> {
    let change = case_change::change(written, now)?;
    let mut left: Vec<String> =
        case_change::stale_steps(written, now).iter().map(|step| format!("step {step}")).collect();
    if change.preconditions.is_some() {
        left.push("the prerequisites".to_string());
    }
    Some(format!(
        "case {}: the test case changed after this script was written; still to update: {}",
        now.id,
        left.join(", ")
    ))
}
