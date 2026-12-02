//! Deleting the cycles one tag made, and only those.

use super::client::SeederApi;
use super::errors::SeederError;
use super::names::{tag_of, tcm_prefix};
use super::trace::{Deletion, Leftover, Owner, Trace};
use super::types::{CycleSummary, DeleteReport};

#[derive(Debug, Clone, Default)]
pub struct CleanupOutcome {
    pub deleted: Vec<Deletion>,
    pub leftovers: Vec<Leftover>,
}

const NOT_OURS: &str = "TCM only deletes the cycles it made.";

pub async fn clean_up_tag<S: SeederApi>(
    api: &S,
    trace: &mut Trace,
    tag: &str,
    by: Owner,
    now_ms: u64,
) -> CleanupOutcome {
    let mut out = CleanupOutcome::default();
    if !trace.knows(tag) {
        out.leftovers.push(Leftover {
            cycle_id: None,
            name: String::new(),
            tag: tag.to_string(),
            reason: NOT_OURS.to_string(),
            at_ms: now_ms,
        });
        return out;
    }
    let listed = match api.health().await {
        Ok(h) => api
            .list_cycles(&tcm_prefix(&h.name_prefix))
            .await
            .map(|c| (h.name_prefix, c)),
        Err(e) => Err(e),
    };
    let (site_prefix, cycles) = match listed {
        Ok(v) => v,
        Err(e) => {
            out.leftovers.push(Leftover {
                cycle_id: None,
                name: String::new(),
                tag: tag.to_string(),
                reason: e.sentence(),
                at_ms: now_ms,
            });
            trace
                .leftovers
                .retain(|l| !(l.cycle_id.is_none() && l.tag == tag));
            trace.leftovers.extend(out.leftovers.iter().cloned());
            // The attempt is over: closed, the tag's cycles can be found and deleted.
            trace.close(tag, now_ms);
            trace.trim();
            return out;
        }
    };

    let mut mine: Vec<CycleSummary> = cycles
        .into_iter()
        .filter(|c| tag_of(&c.name, &site_prefix) == Some(tag))
        .collect();
    mine.sort_by(|a, b| b.id.cmp(&a.id));

    let mut retry: Vec<CycleSummary> = Vec::new();
    for c in mine {
        match api.delete_cycle(c.id, false).await {
            Err(SeederError::Refused(_)) => retry.push(c),
            r => record(&mut out, &c, tag, &by, now_ms, r),
        }
    }
    for c in retry {
        let r = api.delete_cycle(c.id, false).await;
        record(&mut out, &c, tag, &by, now_ms, r);
    }

    trace.deletions.extend(out.deleted.iter().cloned());
    // This pass is the tag's latest word: what an earlier one left is settled or restated.
    trace.leftovers.retain(|l| l.tag != tag);
    trace.leftovers.extend(out.leftovers.iter().cloned());
    trace.close(tag, now_ms);
    trace.trim();
    out
}

fn record(
    out: &mut CleanupOutcome,
    c: &CycleSummary,
    tag: &str,
    by: &Owner,
    now_ms: u64,
    r: Result<DeleteReport, SeederError>,
) {
    match r {
        Ok(rep) => out.deleted.push(Deletion {
            cycle_id: c.id,
            name: rep.name,
            total_rows: rep.total_rows,
            at_ms: now_ms,
            by: by.clone(),
        }),
        Err(SeederError::NotFound) => out.deleted.push(Deletion {
            cycle_id: c.id,
            name: c.name.clone(),
            total_rows: 0,
            at_ms: now_ms,
            by: by.clone(),
        }),
        Err(e) => out.leftovers.push(Leftover {
            cycle_id: Some(c.id),
            name: c.name.clone(),
            tag: tag.to_string(),
            reason: e.sentence(),
            at_ms: now_ms,
        }),
    }
}

/// Delete (or dry-run) one cycle, only if it carries a tag this trace issued.
pub async fn delete_one<S: SeederApi>(
    api: &S,
    trace: &Trace,
    cycle_id: i64,
    dry_run: bool,
) -> Result<DeleteReport, String> {
    let health = api.health().await.map_err(|e| e.sentence())?;
    let cycles = api
        .list_cycles(&tcm_prefix(&health.name_prefix))
        .await
        .map_err(|e| e.sentence())?;
    let ours = cycles
        .iter()
        .find(|c| c.id == cycle_id)
        .and_then(|c| tag_of(&c.name, &health.name_prefix))
        .is_some_and(|t| trace.knows(t));
    if !ours {
        return Err(NOT_OURS.to_string());
    }
    api.delete_cycle(cycle_id, dry_run).await.map_err(|e| e.sentence())
}
