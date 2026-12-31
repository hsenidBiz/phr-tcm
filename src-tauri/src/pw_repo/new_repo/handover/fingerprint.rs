//! What a case's script says, as one hash: the same on every computer that
//! holds the same script, whatever it ran last. It is the old repo's
//! fingerprint (`pw_repo::sync`) over the saved script alone: shared drafts
//! stay as their `{{...}}` names, the account is the script's own, and this
//! computer's page size and repo mappings are left out.

use crate::autorun::components::{self, ComponentFile};
use crate::autorun::nav::{self, NavFile};
use crate::autorun::quirks::{self, Quirk};
use crate::autorun::{store, CaseScript};
use crate::browser::viewport::DEFAULT_PAGE;
use crate::pw_export::app_quirks::quirk_entries;
use crate::pw_export::handover::{handover_for, order_note, HandoverInput, ORDER_PROPOSAL};
use crate::pw_repo::sync::{self, Fingerprint};
use serde_json::Value;
use std::path::Path;

const SHORT: usize = 16;

/// The first 16 hex characters of the hash: what the test's comment holds.
pub fn short(fp: &Fingerprint) -> String {
    fp.hash.chars().take(SHORT).collect()
}

/// What every fingerprint of a project reads beside the script, read once.
pub struct Loaded {
    pub nav: NavFile,
    quirks: Vec<Quirk>,
    /// Its own failure counts only for a script that uses a component.
    components: Result<ComponentFile, String>,
}

/// The error names what could not be read, never where it is.
pub fn load(root: &Path, org: &str, project: &str) -> Result<Loaded, &'static str> {
    Ok(Loaded {
        nav: nav::load_nav(root, org, project).map_err(|_| "saved areas")?,
        quirks: quirks::load_quirks(root, org, project).map_err(|_| "notes")?,
        components: components::load_components(root, org, project),
    })
}

impl Loaded {
    /// `saved` with every component written out, or why one cannot be.
    pub fn expand(&self, saved: &CaseScript) -> Result<CaseScript, String> {
        let mut script = saved.clone();
        for step in &mut script.steps {
            if !components::uses_a_component(&step.actions) {
                continue;
            }
            step.actions = self
                .components
                .as_ref()
                .map_err(String::clone)
                .and_then(|file| components::expand_step_from(file, &step.actions))
                .map_err(|why| format!("step {}: {why}", step.step_number))?;
        }
        Ok(script)
    }

    /// The fingerprint of `saved`, `expanded` being `expand`'s answer for it.
    /// One that cannot be expanded is fingerprinted with that reason in place
    /// of its steps.
    pub fn fingerprint(&self, saved: &CaseScript, expanded: &Result<CaseScript, String>) -> Fingerprint {
        let (steps, notes) = match expanded {
            Ok(s) => (serde_json::to_value(&s.steps).unwrap_or_default(), notes(saved.case_id, s, &self.quirks)),
            Err(why) => (Value::String(format!("not expandable: {why}")), String::new()),
        };
        let area = saved.area.as_deref().map(str::trim).unwrap_or("");
        let clicks = match nav::find_area(&self.nav, area) {
            Some(a) => serde_json::to_value(&a.clicks).unwrap_or_default(),
            None => Value::Null,
        };
        sync::fingerprint(&sync::FingerprintInput {
            title: saved.title.clone(),
            steps,
            area: area.to_string(),
            area_clicks: clicks,
            // The script's own Runs as: a run's account is not the script's.
            account: saved.account.as_deref().map(str::trim).unwrap_or("").to_string(),
            user_key: None,
            handover: notes,
            page: DEFAULT_PAGE,
        })
    }
}

/// The fingerprint of case `id`'s saved script; `None` when it has none.
pub fn of(root: &Path, org: &str, project: &str, id: i32) -> Result<Option<Fingerprint>, String> {
    let Some(saved) = store::load_script(root, id)? else {
        return Ok(None);
    };
    let loaded = load(root, org, project).map_err(|what| format!("The project's {what} could not be read."))?;
    Ok(Some(loaded.fingerprint(&saved, &loaded.expand(&saved))))
}

/// What the hand-over says of the script beyond its steps, one line each.
fn notes(id: i32, script: &CaseScript, quirks: &[Quirk]) -> String {
    // No shared drafts and no protected records: the lines would name this
    // computer's own records and the old repo's files.
    let h = handover_for(&HandoverInput { script, shared_drafts: &[], protected: &[], needs_ruling: None });
    let order = order_note(&[(id, script)], None).into_iter().filter(|l| l != ORDER_PROPOSAL);
    let held = script.preconditions.iter().map(|p| format!("precondition {} {} = {}", p.flow, p.stage, p.value));
    let setup = script.setup.iter().map(|s| format!("setup {}", s.fixture));
    // The text alone: a quirk's tag is made from the time it was added.
    let mut texts: Vec<String> = quirk_entries(quirks, &[id], None).into_iter().map(|e| e.cause).collect();
    texts.sort();
    h.from_tcm
        .into_iter()
        .chain(h.preconditions)
        .chain(held)
        .chain(setup)
        .chain(h.cleanup)
        .chain(order)
        .chain(texts.into_iter().map(|t| format!("quirk: {t}")))
        .collect::<Vec<_>>()
        .join("\n")
}
