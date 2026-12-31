//! Everything one hand-over file says, gathered from the case, its script and
//! the project, already redacted (`redact`).

use super::menu::{self, Menu};
use super::redact::Secrets;
use super::fingerprint;
use crate::api_templates::exec::placeholders;
use crate::api_templates::fixture_store;
use crate::autorun::nav::{self, NavFile};
use crate::autorun::quirks::{self, day_of};
use crate::autorun::setups::{self, SavedSetup, SetupFile};
use crate::autorun::{accounts, divergences, recipe, store, CaseScript, LocalRun};
use crate::browser::actions::Action;
use crate::db::credentials::DbDatabase;
use crate::pw_export::app_quirks::quirk_entries;
use crate::pw_export::export::load_expanded_named;
use crate::pw_export::handover::{handover_for, script_warnings, step_effects, EffectKind, HandoverInput};
use crate::pw_export::test_case::CaseDoc;
use crate::pw_export::translate::{step_codes, RawSpecInput, StepCode};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// When the script last passed, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passed {
    pub date: String,
    pub environment: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FactStep {
    /// `None` for the clean-up.
    pub number: Option<i32>,
    /// The case's own step text.
    pub action: String,
    pub expected: String,
    /// Playwright, on the page `cur`; empty when the script has none.
    pub code: String,
    /// What Playwright cannot express, in words.
    pub not_in_code: Vec<String>,
    /// Said instead of code when the script has nothing to run for it.
    pub note: Option<String>,
}

/// What one file says. Every text in it is already redacted.
#[derive(Debug, Default)]
pub struct Facts {
    pub case_id: i32,
    pub title: String,
    pub passed: Option<Passed>,
    pub menu: Option<Menu>,
    /// The area the script names, when it is no longer recorded.
    pub gone_area: Option<String>,
    pub account: Option<String>,
    /// Data needed before step 1.
    pub data: Vec<String>,
    pub steps: Vec<FactStep>,
    /// What the steps' code declares, empty when nothing.
    pub helpers: String,
    pub changes: Vec<String>,
    pub cleanup: Vec<String>,
    pub quirks: Vec<String>,
    pub defect: Vec<String>,
    pub fingerprint: String,
    /// What to know of the case that its script cannot say.
    pub notes: Vec<String>,
}

/// The facts of case `doc`, whose new repo is at `clone`. `databases` is the
/// public view of the saved databases, whose servers and logins are kept out.
/// Reads local files only, and logs nothing of them.
pub fn gather(
    root: &Path,
    org: &str,
    project: &str,
    doc: &CaseDoc,
    clone: &Path,
    databases: &[DbDatabase],
) -> Result<Facts, String> {
    let id = doc.id;
    const NO_SCRIPT: &str = "This case has no script. Record or write one in Auto Test.";
    let runs = store::list_runs(root);
    let (script, _) = load_expanded_named(root, org, project, id, &runs)?.ok_or_else(|| NO_SCRIPT.to_string())?;
    let print = fingerprint::of(root, org, project, id)?.ok_or_else(|| NO_SCRIPT.to_string())?;
    let nav_file = nav::load_nav(root, org, project)?;
    let recipe = recipe::load_effective_recipe_if_any(root, org, project)?;
    let quirks = quirks::load_quirks(root, org, project)?;
    let env_id = crate::environments::active_id(root)?;
    let origins = recipe.as_ref().map(|r| r.origins()).unwrap_or_default();
    // Every environment's accounts and sites, the active one's accounts first.
    let mut environments = crate::environments::load_or_init(root, None)?.environments;
    environments.sort_by_key(|e| e.id != env_id);
    let mut saved = Vec::new();
    let mut hosts = Vec::new();
    for e in environments {
        saved.extend(accounts::load_accounts_for(root, &e.id)?);
        hosts.push(e.start_url);
        hosts.extend(e.allowed_origins);
    }
    let mut secrets = Secrets::new(&saved, &origins);
    secrets.also_hosts(&hosts);
    secrets.also_databases(databases);
    if let Some(key) = script.account.as_deref() {
        secrets.running_as(key.trim());
    }

    // Redacted before any code is made from it.
    let safe = secrets.script(&script)?;
    let after_sign_in = match &recipe {
        Some(r) => secrets.value(&r.after_sign_in)?,
        None => Vec::new(),
    };

    // The area the case starts in, as an unattended run picks it.
    let area = match script.area.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
        Some(named) => nav::find_area(&nav_file, named),
        None => nav::find_path(&nav_file, doc.module.trim()),
    };
    let area_clicks = match area {
        Some(a) => secrets.value(&a.clicks)?,
        None => Vec::new(),
    };
    let mut by_name = BTreeMap::new();
    for a in safe.steps.iter().flat_map(|s| s.actions.iter().flat_map(|a| a.each())) {
        if let Some(n) = a.area_named() {
            if let Some(m) = nav::find_area(&nav_file, n) {
                by_name.insert(n.to_string(), secrets.value(&m.clicks)?);
            }
        }
    }
    let codes = step_codes(&RawSpecInput {
        script: &safe,
        md_path: String::new(),
        feature_title: String::new(),
        after_sign_in: &after_sign_in,
        area_clicks: &area_clicks,
        area_clicks_by_name: &by_name,
        step_texts: &BTreeMap::new(),
        origins: &origins,
        fixme: None,
    });

    let menu = area.map(|a| {
        let mut m = menu::of(clone, a);
        m.links = m.links.iter().map(|l| secrets.selector(l)).collect();
        m
    });
    let account = script
        .account
        .as_deref()
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(|a| secrets.account_line(a));

    let setups = setups::load_setups(root, org, project)?;
    // What the script says is redacted already; what comes from elsewhere is
    // swept where it is read, so the file's own words stay as written.
    let data = data_lines(root, org, project, doc, &safe, &setups, &secrets);
    let (changes, cleanup, mut defect) = effects(&safe, &nav_file, &secrets);
    if let Some(why) = divergences::needs_ruling(root, org, project, id) {
        defect.push(format!("Waiting for a person's ruling in Test Case Manager: {}", secrets.text(&why)));
    }
    let quirk_lines = quirk_entries(&quirks, &[id], recipe.as_ref())
        .into_iter()
        // The project's own notes say what they know; a pop-up or a loading
        // indicator is its name and what closes it.
        .map(|q| secrets.text(&if q.tag.matches(':').count() > 1 { format!("{}: {}", q.title, q.fix) } else { q.cause }))
        .collect::<Vec<_>>();

    Ok(Facts {
        case_id: id,
        title: secrets.text(&doc.title),
        passed: passed(&runs, id).map(|p| Passed { environment: p.environment.map(|e| secrets.text(&e)), ..p }),
        gone_area: script
            .area
            .as_deref()
            .map(str::trim)
            .filter(|a| !a.is_empty() && area.is_none())
            .map(|a| secrets.text(a)),
        menu,
        account,
        data,
        steps: steps(doc, &safe, &codes.steps, &secrets),
        helpers: secrets.code(&codes.helpers),
        changes,
        cleanup,
        quirks: quirk_lines,
        defect,
        fingerprint: fingerprint::short(&print),
        notes: Vec::new(),
    })
}

/// The newest run in which the case passed.
fn passed(runs: &[LocalRun], id: i32) -> Option<Passed> {
    runs.iter()
        .find(|r| r.cases.iter().any(|c| c.case_id == id && c.verdict.trim() == "Passed"))
        .map(|r| Passed { date: day_of(&r.started_at), environment: r.environment.clone() })
}

/// The case's steps, each with its code, then the clean-up.
fn steps(doc: &CaseDoc, script: &CaseScript, codes: &[StepCode], secrets: &Secrets) -> Vec<FactStep> {
    let last = codes.iter().filter(|c| !c.cleanup).map(|c| c.step).max().unwrap_or(0).max(doc.steps.len() as i32);
    let mut out: Vec<FactStep> = (1..=last)
        .map(|n| {
            let (action, expected) = doc.steps.get(n as usize - 1).cloned().unwrap_or_default();
            let code = codes.iter().find(|c| !c.cleanup && c.step == n);
            let by_itself = script.steps.iter().any(|s| s.step_number == n && s.by_auto_run);
            let note = if by_itself {
                Some("Auto Test does this itself before step 1: it signs in and opens the screen.".to_string())
            } else if code.is_none() {
                Some("The script has nothing for this step.".to_string())
            } else {
                None
            };
            FactStep {
                number: Some(n),
                action: secrets.text(&action),
                expected: secrets.text(&expected),
                code: code.map(|c| secrets.code(&c.code)).unwrap_or_default(),
                not_in_code: code.map(|c| c.not_in_code.iter().map(|w| secrets.code(w)).collect()).unwrap_or_default(),
                note,
            }
        })
        .collect();
    out.extend(codes.iter().filter(|c| c.cleanup).map(|c| FactStep {
        number: None,
        code: secrets.code(&c.code),
        not_in_code: c.not_in_code.iter().map(|w| secrets.code(w)).collect(),
        ..FactStep::default()
    }));
    out
}

/// What a setup makes, as its own description and saved records say it.
fn made_by(setups: &SetupFile, name: &str, secrets: &Secrets) -> String {
    let Some(s) = setups::find_setup(setups, name) else { return String::new() };
    let SavedSetup { description, creates, .. } = s;
    let mut out = String::new();
    if !description.trim().is_empty() {
        out.push_str(&format!(" ({})", secrets.text(description.trim())));
    }
    let kinds: BTreeSet<&str> = creates.iter().map(|c| c.kind.as_str()).collect();
    if !kinds.is_empty() {
        out.push_str(&format!(", which makes: {}", secrets.text(&kinds.into_iter().collect::<Vec<_>>().join(", "))));
    }
    out
}

/// A shared draft (an API Templates fixture) by name, and what it makes.
fn draft(root: &Path, org: &str, project: &str, id: &str, secrets: &Secrets) -> String {
    let Some(f) = fixture_store::load(root, org, project, id).ok().flatten() else {
        return format!("\"{id}\"");
    };
    let kinds: BTreeSet<&str> = f.creates.iter().map(|c| c.kind.as_str()).collect();
    if kinds.is_empty() {
        format!("\"{}\"", secrets.text(&f.name))
    } else {
        let kinds = secrets.text(&kinds.into_iter().collect::<Vec<_>>().join(", "));
        format!("\"{}\", which makes: {kinds}", secrets.text(&f.name))
    }
}

/// Records, settings and what Test Case Manager builds itself, in words.
fn data_lines(
    root: &Path,
    org: &str,
    project: &str,
    doc: &CaseDoc,
    script: &CaseScript,
    setups: &SetupFile,
    secrets: &Secrets,
) -> Vec<String> {
    let mut out: Vec<String> = doc
        .preconditions
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| format!("From the test case: {}", secrets.text(l)))
        .collect();
    for p in &script.preconditions {
        let value = match &p.value {
            serde_json::Value::Null => String::new(),
            serde_json::Value::String(s) => format!(" for \"{s}\""),
            other => format!(" for {other}"),
        };
        let why = p.why.as_deref().map(str::trim).filter(|w| !w.is_empty()).map(|w| format!(": {w}")).unwrap_or_default();
        out.push(format!("A record must already be at the \"{}\" stage of the {} flow{value}{why}", p.stage, p.flow));
    }
    for n in &script.needs_records {
        out.push(format!(
            "A record must exist before step 1: {}. Test Case Manager looks for it with its setup \"{}\"{}",
            n.why.trim(),
            n.setup.trim(),
            made_by(setups, &n.setup, secrets)
        ));
    }
    if let Some(s) = &script.setup {
        out.push(format!(
            "Test Case Manager builds a draft of its own for this case before it signs in, with {}. \
             The test has to make that record itself.",
            draft(root, org, project, &s.fixture, secrets)
        ));
    }
    // The placeholders the steps still hold: values only a run fills in.
    let written = serde_json::to_string(&script.steps).unwrap_or_default();
    let mut drafts = BTreeSet::new();
    let mut records = BTreeSet::new();
    for name in placeholders(&written) {
        if let Some(rest) = name.strip_prefix("fixture.") {
            drafts.insert(rest.split_once('.').map_or(rest, |(id, _)| id).to_string());
        } else if let Some(rest) = name.strip_prefix("record.") {
            records.insert(rest.rsplit_once('.').map_or(rest, |(setup, _)| setup).trim().to_string());
        }
    }
    for id in drafts {
        out.push(format!(
            "Values written {{{{fixture.{id}.…}}}} below come from Test Case Manager's shared record {}",
            draft(root, org, project, &id, secrets)
        ));
    }
    for name in records {
        out.push(format!(
            "Values written {{{{record.{name}.…}}}} below are those of the record its setup \"{name}\" looks for{}",
            made_by(setups, &name, secrets)
        ));
    }
    let mut files = BTreeSet::new();
    for a in script.steps.iter().flat_map(|s| s.actions.iter().flat_map(|a| a.each())) {
        if let Action::Upload { file, .. } = a {
            if files.insert(file.clone()) {
                out.push(format!("The file \"{file}\" is one of Test Case Manager's Test files: ask me for it"));
            }
        }
    }
    out.extend(script.needs_unchanged.iter().map(|m| format!("Still as it was, not changed by an earlier case: {m}")));
    out.extend(script.needs_state.iter().map(|(k, v)| format!("Setting \"{}\" must be \"{v}\"", secrets.text(k))));
    out
}

/// What it changes or must not touch, what it cleans up, and any known
/// defect.
fn effects(script: &CaseScript, nav_file: &NavFile, secrets: &Secrets) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut changes = Vec::new();
    if script.no_save {
        changes.push("Look-only: it must not save anything.".to_string());
    }
    let clean_up = script.cleanup_step().map(|s| s.step_number);
    let at = |n: i32| if clean_up == Some(n) { "The clean-up".to_string() } else { format!("Step {n}") };
    for e in step_effects(script) {
        let line = match e.kind {
            EffectKind::Delete => format!("{} appears to delete data (\"{}\")", at(e.step), e.control),
            EffectKind::Save => format!("{} appears to save data (\"{}\")", at(e.step), e.control),
            EffectKind::Publish => format!("{} appears to publish, which cannot be undone", at(e.step)),
        };
        if !changes.contains(&line) {
            changes.push(line);
        }
    }
    // A publish is said above already.
    changes.extend(
        script_warnings(script)
            .into_iter()
            .filter(|w| !w.contains("appears to publish"))
            .map(|w| format!("Take care: {w}")),
    );
    changes.extend(script.changes.iter().map(|c| format!("Leaves changed for later cases: {c}")));
    changes.extend(
        nav_file
            .protected
            .iter()
            .map(|r| format!("Never edit or delete the {} \"{}\"", r.kind.label(), secrets.text(&r.name))),
    );
    let cleanup = handover_for(&HandoverInput { script, shared_drafts: &[], protected: &[], needs_ruling: None }).cleanup;
    let defect = script
        .suspected_defect
        .iter()
        .map(|d| format!("Step {} is a known product defect (marked {}): {}", d.step_number, day_of(&d.marked_at), d.note))
        .collect();
    (changes, cleanup, defect)
}
