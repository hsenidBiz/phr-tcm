//! What earlier runs left in the clone: the reports, the newest one's
//! results and how many tests failed last time.

use super::listing::{owned, test_id};
use super::{LastResult, PwReport, ReportStats, NO_SUCH_REPORT};
use crate::cache::{self, keys};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// How many tests failed last time (`test-results/.last-run.json`).
pub fn failed_count(clone: &Path) -> usize {
    std::fs::read_to_string(clone.join("test-results/.last-run.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.get("failedTests").and_then(Value::as_array).map(Vec::len))
        .unwrap_or(0)
}

/// The newest report's result for each test it ran, keyed by test id, and
/// that report's run id.
pub(super) fn last_results(clone: &Path) -> (Option<String>, HashMap<String, LastResult>) {
    // Only the newest report is read: no other report's stats.
    let Some(newest) = report_ids(&clone.join("reports")).into_iter().next() else { return (None, HashMap::new()) };
    let json = std::fs::read_to_string(clone.join("reports").join(format!("{newest}.json")))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok());
    let mut out = HashMap::new();
    for (spec, _, project) in json.as_ref().map(owned).unwrap_or_default() {
        let status = spec.tests.iter().find(|(p, _)| *p == project).map(|(_, s)| s.as_str());
        let Some(result) = status.and_then(result_of) else { continue };
        out.insert(test_id(&spec.file, &spec.title_path), result);
    }
    (Some(newest), out)
}

/// A report's status of one test, as the tree shows it.
pub(crate) fn result_of(status: &str) -> Option<LastResult> {
    match status {
        "expected" => Some(LastResult::Passed),
        "unexpected" => Some(LastResult::Failed),
        "flaky" => Some(LastResult::Flaky),
        "skipped" => Some(LastResult::Skipped),
        _ => None,
    }
}

/// The run id of every `reports/<runId>/` under `root` with an
/// `index.html`, newest first (run ids are local timestamps, so their names
/// sort by date).
fn report_ids(root: &Path) -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(root)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_dir() && e.path().join("index.html").is_file())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    ids.sort_by(|a, b| b.cmp(a));
    ids
}

/// Every `reports/<runId>/` with an `index.html`, newest first, each with
/// its stats.
pub fn reports(clone: &Path) -> Vec<PwReport> {
    let root = clone.join("reports");
    report_ids(&root)
        .into_iter()
        .map(|run_id| PwReport { stats: cached_stats(&root.join(format!("{run_id}.json")), stats_of), env: None, run_id })
        .collect()
}

/// A report's top level, read for its `stats` only: serde passes over every
/// other key (`IgnoredAny`) without building it.
#[derive(Deserialize)]
struct ReportTop {
    stats: Option<RawStats>,
}

#[derive(Deserialize)]
struct RawStats {
    #[serde(default, deserialize_with = "count")]
    expected: u32,
    #[serde(default, deserialize_with = "count")]
    unexpected: u32,
    #[serde(default, deserialize_with = "count")]
    flaky: u32,
    #[serde(default, deserialize_with = "count")]
    skipped: u32,
    #[serde(default, deserialize_with = "count")]
    duration: u32,
}

/// A count as a whole number: a fraction is cut, anything not a number is 0.
pub(crate) fn count<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_f64().unwrap_or(0.0).clamp(0.0, u32::MAX as f64) as u32)
}

/// The stats `parse` reads from the report `file`, kept for the session by its path, size
/// and modified time: a report already read is not parsed again until it
/// changes.
pub(crate) fn cached_stats(file: &Path, parse: fn(&str) -> Option<ReportStats>) -> Option<ReportStats> {
    let meta = std::fs::metadata(file).ok()?;
    let at = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    let key = keys::pw_report_stats(&file.to_string_lossy(), meta.len());
    if let Some((was, kept)) = cache::session_fresh::<(u128, Option<ReportStats>)>(&key, keys::PW_REPORT_STATS_TTL) {
        if was == at {
            return kept;
        }
    }
    let read = std::fs::read_to_string(file).ok().and_then(|t| parse(&t));
    cache::session_put(&key, (at, read.clone()));
    read
}

/// The current repo's numbers: Playwright's own totals.
fn stats_of(text: &str) -> Option<ReportStats> {
    let s = serde_json::from_str::<ReportTop>(text).ok()?.stats?;
    Some(ReportStats {
        passed: s.expected,
        failed: s.unexpected,
        flaky: s.flaky,
        skipped: s.skipped,
        duration_ms: s.duration,
        setup_failed: false,
    })
}

/// A listed report's `index.html`. Only a plain folder name under
/// `reports/` holding one.
pub fn report_index(clone: &Path, run_id: &str) -> Result<PathBuf, String> {
    let plain = !run_id.is_empty() && !run_id.contains(['/', '\\', ':']) && run_id != "." && run_id != "..";
    let index = clone.join("reports").join(run_id).join("index.html");
    if plain && index.is_file() {
        Ok(index)
    } else {
        Err(NO_SUCH_REPORT.to_string())
    }
}
