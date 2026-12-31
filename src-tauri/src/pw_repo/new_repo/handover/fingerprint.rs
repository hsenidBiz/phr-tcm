//! What a case's script says, as one hash: the same on every computer that
//! holds the same script, whatever it ran last. It is the old repo's
//! fingerprint (`pw_repo::sync`) over the saved script alone: shared drafts
//! stay as their `{{...}}` names, the account is the script's own, and this
//! computer's page size and repo mappings are left out.

use crate::autorun::nav::{self, NavFile};
use crate::autorun::quirks::{self, Quirk};
use crate::autorun::{store, CaseScript};
use crate::browser::viewport::DEFAULT_PAGE;
use crate::pw_export::app_quirks::quirk_entries;
use crate::pw_export::export::load_expanded_named;
use crate::pw_export::handover::{handover_for, order_note, HandoverInput, ORDER_PROPOSAL};
use crate::pw_repo::sync::{self, Fingerprint};
use serde_json::Value;
use std::path::Path;

const SHORT: usize = 16;

/// The first 16 hex characters of the hash: what the test's comment holds.
pub fn short(fp: &Fingerprint) -> String {
    fp.hash.chars().take(SHORT).collect()
}

/// The fingerprint of case `id`'s saved script; `None` when it has none. A
/// script whose components cannot be expanded is fingerprinted with that
/// reason in place of its steps.
pub fn of(root: &Path, org: &str, project: &str, id: i32) -> Result<Option<Fingerprint>, String> {
    let Some(saved) = store::load_script(root, id)? else {
        return Ok(None);
    };
    let nav_file = nav::load_nav(root, org, project)?;
    let quirks = quirks::load_quirks(root, org, project)?;
    // No runs: a script with no Runs as stays without an account.
    let (steps, notes) = match load_expanded_named(root, org, project, id, &[]) {
        Ok(Some((s, _))) => (serde_json::to_value(&s.steps).unwrap_or_default(), notes(id, &s, &nav_file, &quirks)),
        Ok(None) => return Ok(None),
        Err(why) => (Value::String(format!("not expandable: {why}")), String::new()),
    };
    let area = saved.area.as_deref().map(str::trim).unwrap_or("");
    let clicks = match nav::find_area(&nav_file, area) {
        Some(a) => serde_json::to_value(&a.clicks).unwrap_or_default(),
        None => Value::Null,
    };
    Ok(Some(sync::fingerprint(&sync::FingerprintInput {
        title: saved.title.clone(),
        steps,
        area: area.to_string(),
        area_clicks: clicks,
        account: saved.account.as_deref().map(str::trim).unwrap_or("").to_string(),
        user_key: None,
        handover: notes,
        page: DEFAULT_PAGE,
    })))
}

/// What the hand-over says of the script beyond its steps, one line each.
fn notes(id: i32, script: &CaseScript, nav_file: &NavFile, quirks: &[Quirk]) -> String {
    // No shared drafts and no protected list here: their lines name this
    // computer's records and the old repo's files.
    let h = handover_for(&HandoverInput { script, shared_drafts: &[], protected: &[], needs_ruling: None });
    let order = order_note(&[(id, script)], None).into_iter().filter(|l| l != ORDER_PROPOSAL);
    let held = script.preconditions.iter().map(|p| format!("precondition {} {} = {}", p.flow, p.stage, p.value));
    let setup = script.setup.iter().map(|s| format!("setup {}", s.fixture));
    let protected = nav_file.protected.iter().map(|r| format!("protected {}: {}", r.kind.label(), r.name));
    let mut entries = quirk_entries(quirks, &[id], None);
    entries.sort_by(|a, b| a.tag.cmp(&b.tag));
    h.from_tcm
        .into_iter()
        .chain(h.preconditions)
        .chain(held)
        .chain(setup)
        .chain(h.cleanup)
        .chain(order)
        .chain(protected)
        .chain(entries.into_iter().map(|e| format!("quirk {}: {}", e.tag, e.cause)))
        .collect::<Vec<_>>()
        .join("\n")
}
