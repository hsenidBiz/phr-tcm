//! A click changes only the environment it was made on: an assistant's switch
//! can land in Rust before the window has read the list again, so what is
//! saved or removed is named by the environment it was read for.

use std::path::PathBuf;
use v2_lib::autorun::accounts::{load_accounts_for, save_accounts_for, Account};
use v2_lib::autorun::divergences::{self, DivergenceKind, DivergenceStatus, Ruling};
use v2_lib::autorun::recipe::load_recipe;
use v2_lib::autorun::roots::env_root;
use v2_lib::autorun::setup_find::RowSource;
use v2_lib::autorun::signin_proposal::{self as sp, StoredSignInProposal};
use v2_lib::autorun::{store, CaseScript, LocalRun};
use v2_lib::commands::autorun::{clear_runs_shown, clear_scripts_shown, save_accounts_shown};
use v2_lib::commands::autorun_divergence::{rule_at, rule_shown, undo_shown};
use v2_lib::commands::autorun_signin_proposal::{approve_shown, proposal_view_with, reject_shown, PROPOSAL_REPLACED};
use v2_lib::commands::autorun_slots::{opening, OPEN_WHILE_SWITCHING};
use v2_lib::commands::environments::{
    add_db_logins_shown, add_proposals_shown, dismiss_proposals_shown, fill_accounts_shown, fill_proposals_shown,
    AccountInput,
};
use v2_lib::commands::run_environment::{change_shown, ENVIRONMENT_CHANGED_NOTHING};
use v2_lib::db::credentials::MemoryStore;
use v2_lib::environments::{self, Environment, StoredProposal};

const ORG: &str = "acme";
const PROJECT: &str = "portal";

struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        store::set_root(std::env::temp_dir().join("tcm-shown-environment-restored"));
    }
}

/// Two test environments in the per-environment layout, each holding the same
/// kinds of data under the same names and ids. `b` is left active: the window
/// still shows `a`.
struct Two {
    a: String,
    b: String,
    root_a: PathBuf,
    root_b: PathBuf,
    dir: tempfile::TempDir,
    _restore: Restore,
}

fn env_named(id: &str, name: &str) -> Environment {
    Environment {
        id: id.to_string(),
        name: name.into(),
        start_url: "https://app.example.test".into(),
        allowed_origins: vec![],
        db_id: "dev-read".into(),
        test_environment: true,
        test_prefix: "AUTOTEST".into(),
        db_auto_approve: false,
        password_expiry_query: String::new(),
        active_session_query: String::new(),
        reset_expired_passwords: false,
        account_lookup: Default::default(),
        seeder: Default::default(),
    }
}

fn account(password: &str) -> Account {
    Account { key: "sup".into(), label: "Sup".into(), username: "sup1".into(), password: password.into(), password_source: None }
}

fn script() -> CaseScript {
    serde_json::from_value(serde_json::json!({
        "case_id": 7, "title": "Open", "steps": [
            { "step_number": 1, "actions": [ { "kind": "click", "selector": { "css": "#go" } } ] }
        ]
    }))
    .unwrap()
}

fn run() -> LocalRun {
    serde_json::from_value(serde_json::json!({ "id": "1000", "pbi_id": 1, "started_at": "1000", "cases": [] })).unwrap()
}

/// The person's or an assistant's switch: the file, then the stores' folder.
fn switch_to(shared: &std::path::Path, id: &str) {
    environments::set_active(shared, id).unwrap();
    store::select_environment(id).unwrap();
}

/// What one environment holds, while it is the active one.
fn fill(shared: &std::path::Path, id: &str, proposed_ms: f64) {
    let root = env_root(shared, id);
    divergences::update(&root, ORG, PROJECT, |l| {
        divergences::report_in(l, 7, 1, "four", "six", DivergenceKind::Data, now())
    })
    .unwrap();
    store::save_script(&root, &script()).unwrap();
    store::save_run(&root, &run()).unwrap();
    let recipe: v2_lib::autorun::recipe::SignInRecipe = serde_json::from_value(serde_json::json!({
        "start_url": "https://app.example.test",
        "steps": [ { "kind": "fill", "selector": { "css": "#user" }, "value": "{{username}}" } ],
        "signed_in": { "css": "#home" }
    }))
    .unwrap();
    let proposal = StoredSignInProposal {
        account: "sup".into(),
        proposed_ms,
        summary: sp::summary(&recipe),
        changes: vec![],
        recipe,
        saved_hash: sp::saved_hash(&root, ORG, PROJECT).unwrap(),
    };
    sp::save(&root, id, ORG, PROJECT, &proposal).unwrap();
    let pick = StoredProposal {
        key: "new".into(),
        label: "New".into(),
        username: "new1".into(),
        role: None,
        password: Some("Proposed-Pw".into()),
        no_password: None,
        marks: vec![],
        proposed_ms: None,
        password_source: None,
    };
    environments::save_proposals(&root, id, &[pick]).unwrap();
}

fn two(accounts: bool) -> Two {
    let dir = tempfile::tempdir().unwrap();
    let t = dir.path();
    store::set_shared_root(t.to_path_buf());
    let a = environments::load_or_init(t, Some("dev-read")).unwrap().active;
    let known = ["dev-read".to_string()];
    environments::save_env(t, env_named(&a, "Default"), &known).unwrap();
    let b = environments::save_env(t, env_named("", "QA"), &known)
        .unwrap()
        .environments
        .into_iter()
        .find(|e| e.name == "QA")
        .unwrap()
        .id;
    store::select_environment(&a).unwrap();
    fill(t, &a, 1.0);
    switch_to(t, &b);
    fill(t, &b, 2.0);
    if accounts {
        save_accounts_for(t, &a, &[account("A-Pw")]).unwrap();
        save_accounts_for(t, &b, &[account("B-Pw")]).unwrap();
    }
    Two { root_a: env_root(t, &a), root_b: env_root(t, &b), a, b, dir, _restore: Restore }
}

fn refused<T: std::fmt::Debug>(answer: Result<T, String>) {
    assert_eq!(answer.unwrap_err(), ENVIRONMENT_CHANGED_NOTHING);
}

#[test]
fn the_sentences_are_the_agreed_ones() {
    assert_eq!(ENVIRONMENT_CHANGED_NOTHING, "The environment changed, so nothing was changed. Look at it again first.");
    assert_eq!(PROPOSAL_REPLACED, "The assistant sent a newer proposal, so nothing was changed. Look at it again first.");
}

#[test]
fn a_change_goes_through_for_the_active_environment_and_for_a_window_that_has_not_read_the_list() {
    let _a = crate::serial::autorun();
    let two = two(false);
    assert_eq!(change_shown(&two.root_b, &two.b, || Ok(1)), Ok(1));
    assert_eq!(change_shown(&two.root_b, "", || Ok(2)), Ok(2));
    // A renamed environment keeps its id.
    environments::save_env(two.dir.path(), env_named(&two.b, "Renamed"), &["dev-read".to_string()]).unwrap();
    assert_eq!(change_shown(&two.root_b, &two.b, || Ok(3)), Ok(3));
}

#[test]
fn a_change_is_refused_while_a_switch_is_in_flight() {
    let _a = crate::serial::autorun();
    let two = two(false);
    let switching = opening().try_write().unwrap();
    let answer: Result<(), String> = change_shown(&two.root_b, &two.b, || panic!("changed during a switch"));
    drop(switching);
    assert_eq!(answer.unwrap_err(), OPEN_WHILE_SWITCHING);
}

#[test]
fn the_proposal_view_says_which_environment_and_which_proposal_it_shows() {
    let _a = crate::serial::autorun();
    let two = two(false);
    let view = proposal_view_with(&two.root_b, ORG, PROJECT).unwrap().unwrap();
    assert_eq!((view.environment.as_str(), view.proposed_ms), (two.b.as_str(), 2.0));
}

#[test]
fn approving_and_rejecting_leave_an_environment_that_was_not_shown() {
    let _a = crate::serial::autorun();
    let two = two(true);
    let kept = |id: &str| sp::load(two.dir.path(), id, ORG, PROJECT).unwrap().map(|p| p.proposed_ms);
    refused(approve_shown(&two.root_b, ORG, PROJECT, false, &two.a, 1.0));
    refused(reject_shown(&two.root_b, ORG, PROJECT, &two.a, 1.0));
    assert_eq!((kept(&two.a), kept(&two.b)), (Some(1.0), Some(2.0)));
    assert!(load_recipe(&two.root_a, ORG, PROJECT).unwrap().is_none());
    assert!(load_recipe(&two.root_b, ORG, PROJECT).unwrap().is_none());
    // The same environment, a proposal sent since the one on screen.
    assert_eq!(approve_shown(&two.root_b, ORG, PROJECT, false, &two.b, 1.0).unwrap_err(), PROPOSAL_REPLACED);
    assert_eq!(reject_shown(&two.root_b, ORG, PROJECT, &two.b, 1.0).unwrap_err(), PROPOSAL_REPLACED);
    assert_eq!(kept(&two.b), Some(2.0));
    assert!(load_recipe(&two.root_b, ORG, PROJECT).unwrap().is_none());
    // And the one on screen goes through.
    approve_shown(&two.root_b, ORG, PROJECT, false, &two.b, 2.0).unwrap();
    assert!(load_recipe(&two.root_b, ORG, PROJECT).unwrap().is_some());
    assert_eq!((kept(&two.a), kept(&two.b)), (Some(1.0), None));
}

fn now() -> u64 {
    v2_lib::autorun::sessions::now_ms()
}

fn statuses(root: &std::path::Path) -> Vec<DivergenceStatus> {
    divergences::load(root, ORG, PROJECT).unwrap().iter().map(|d| d.status.clone()).collect()
}

#[test]
fn a_ruling_leaves_the_other_environments_d1() {
    let _a = crate::serial::autorun();
    let two = two(false);
    refused(rule_shown(&two.root_b, ORG, PROJECT, "d1", Ruling::CaseStands, &two.a, now()));
    assert_eq!(statuses(&two.root_a), [DivergenceStatus::Open]);
    assert_eq!(statuses(&two.root_b), [DivergenceStatus::Open]);
    rule_shown(&two.root_b, ORG, PROJECT, "d1", Ruling::CaseStands, &two.b, now()).unwrap();
    assert_eq!(statuses(&two.root_b), [DivergenceStatus::Ruled]);
    assert_eq!(statuses(&two.root_a), [DivergenceStatus::Open]);
}

#[test]
fn an_undo_leaves_the_other_environments_d1() {
    let _a = crate::serial::autorun();
    let two = two(false);
    rule_at(&two.root_b, ORG, PROJECT, "d1", Ruling::Rewrite, now()).unwrap();
    switch_to(two.dir.path(), &two.a);
    rule_at(&two.root_a, ORG, PROJECT, "d1", Ruling::Rewrite, now()).unwrap();
    switch_to(two.dir.path(), &two.b);
    refused(undo_shown(&two.root_b, ORG, PROJECT, "d1", &two.a, now()));
    assert_eq!(statuses(&two.root_a), [DivergenceStatus::AwaitingRepair]);
    assert_eq!(statuses(&two.root_b), [DivergenceStatus::AwaitingRepair]);
}

#[test]
fn dismissing_leaves_both_environments_proposed_logins() {
    let _a = crate::serial::autorun();
    let two = two(false);
    refused(dismiss_proposals_shown(&two.root_b, &two.a));
    for id in [&two.a, &two.b] {
        assert_eq!(environments::load_proposals(two.dir.path(), id).unwrap().len(), 1);
    }
}

#[test]
fn adding_proposed_logins_leaves_both_environments_accounts() {
    let _a = crate::serial::autorun();
    let two = two(true);
    let pick = AccountInput { key: "new".into(), label: "New".into(), username: "new1".into(), password: "Typed-Pw".into() };
    refused(add_proposals_shown(&two.root_b, &MemoryStore::default(), vec![pick], vec![], &two.a));
    for id in [&two.a, &two.b] {
        assert_eq!(load_accounts_for(two.dir.path(), id).unwrap().len(), 1);
        assert_eq!(environments::load_proposals(two.dir.path(), id).unwrap().len(), 1);
    }
}

/// A database that must not be asked.
struct Unasked;
impl RowSource for Unasked {
    async fn select(&self, _sql: &str) -> Result<String, String> {
        panic!("the database was asked for an environment that was not shown")
    }
}

#[tokio::test]
async fn the_database_add_and_both_syncs_leave_an_environment_that_was_not_shown() {
    let _a = crate::serial::autorun();
    let two = two(true);
    let none = |_: &Environment| -> Result<Unasked, String> { panic!("a database was opened") };
    refused(add_db_logins_shown(&two.root_b, &two.a, &["new2".to_string()], none).await);
    refused(fill_accounts_shown(&two.root_b, &two.a, &[], none).await);
    refused(fill_proposals_shown(&two.root_b, &two.a, none).await);
    for (id, password) in [(&two.a, "A-Pw"), (&two.b, "B-Pw")] {
        let accounts = load_accounts_for(two.dir.path(), id).unwrap();
        assert_eq!(accounts.iter().map(|a| a.password.as_str()).collect::<Vec<_>>(), [password]);
        let proposed = environments::load_proposals(two.dir.path(), id).unwrap();
        assert_eq!(proposed[0].password.as_deref(), Some("Proposed-Pw"));
    }
}

#[test]
fn saving_accounts_is_refused_even_when_neither_environment_has_a_file() {
    let _a = crate::serial::autorun();
    let two = two(false);
    let version = v2_lib::autorun::accounts::accounts_version(two.dir.path(), &two.a);
    refused(save_accounts_shown(&two.root_b, &two.a, vec![account("A-Pw")], Some(&version)));
    for id in [&two.a, &two.b] {
        assert!(load_accounts_for(two.dir.path(), id).unwrap().is_empty());
    }
}

#[test]
fn clearing_runs_and_scripts_leaves_both_environments() {
    let _a = crate::serial::autorun();
    let two = two(false);
    refused(clear_runs_shown(&two.root_b, &two.a));
    refused(clear_scripts_shown(&two.root_b, &[7], &two.a));
    for root in [&two.root_a, &two.root_b] {
        assert_eq!(store::list_runs(root).len(), 1);
        assert!(store::load_script(root, 7).unwrap().is_some());
    }
}

/// The text of `name`'s body in `file`.
fn body(file: &str, name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(file);
    let source = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
    let start = source.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("no {name} in {file}"));
    let rest = &source[start..];
    let end = rest.find("\n}\n").unwrap_or(rest.len());
    rest[..end].to_string()
}

/// The commands take an `AppHandle`, so it is held in the source: each takes
/// the environment and looks at it before it changes anything.
#[test]
fn every_click_that_changes_an_environments_data_names_the_environment() {
    const HELD: &str = "change_shown(";
    let cases: [(&str, &str, &str); 39] = [
        ("commands/autorun_signin_proposal.rs", "auto_run_approve_sign_in_proposal", "approve_shown("),
        ("commands/autorun_signin_proposal.rs", "auto_run_reject_sign_in_proposal", "reject_shown("),
        ("commands/autorun_divergence.rs", "auto_run_rule_divergence", "rule_shown("),
        ("commands/autorun_divergence.rs", "auto_run_undo_divergence_ruling", "undo_shown("),
        ("commands/environments.rs", "env_dismiss_proposals", "dismiss_proposals_shown("),
        ("commands/environments.rs", "env_add_proposals", "add_proposals_shown("),
        ("commands/environments.rs", "env_add_db_logins", "add_db_logins_shown("),
        ("commands/environments.rs", "env_fill_proposal_passwords", "fill_proposals_shown("),
        ("commands/environments.rs", "env_fill_account_passwords", "fill_accounts_shown("),
        ("commands/autorun/accounts.rs", "auto_run_save_accounts", "save_accounts_shown("),
        ("commands/autorun/runs.rs", "auto_run_clear_runs", "clear_runs_shown("),
        ("commands/autorun/runs.rs", "auto_run_clear_scripts", "clear_scripts_shown("),
        ("commands/autorun/runs.rs", "auto_run_save_run", HELD),
        ("commands/autorun/scripts.rs", "auto_run_save_script", HELD),
        ("commands/autorun/scripts.rs", "auto_run_clear_suspected_defect", HELD),
        ("commands/autorun/scripts.rs", "auto_run_set_flaky", HELD),
        ("commands/autorun/case_change.rs", "auto_run_case_still_fits", HELD),
        ("commands/autorun/case_change.rs", "auto_run_case_changes", "environment_shown("),
        ("commands/autorun/case_change.rs", "auto_run_case_old_words", "environment_shown("),
        ("commands/autorun/case_change.rs", "auto_run_changed_cases", "environment_shown("),
        ("commands/autorun/scripts.rs", "auto_run_save_order", HELD),
        ("commands/autorun/scripts.rs", "auto_run_clear_order", HELD),
        ("commands/autorun/settings.rs", "auto_run_save_recipe", HELD),
        ("commands/autorun/settings.rs", "auto_run_add_quirk", HELD),
        ("commands/autorun/settings.rs", "auto_run_edit_quirk", HELD),
        ("commands/autorun/settings.rs", "auto_run_retire_quirk", HELD),
        ("commands/autorun/settings.rs", "auto_run_restore_quirk", HELD),
        ("commands/autorun/settings.rs", "auto_run_delete_quirk", HELD),
        ("commands/autorun/settings.rs", "auto_run_set_direct_urls", HELD),
        ("commands/autorun/settings.rs", "auto_run_remove_module_path", HELD),
        ("commands/autorun/settings.rs", "auto_run_put_old_area_path_back", HELD),
        ("commands/autorun/map.rs", "auto_run_forget_map_area", HELD),
        ("commands/autorun/map.rs", "auto_run_reset_map", HELD),
        ("commands/autorun/map.rs", "auto_run_remove_component", HELD),
        ("commands/autorun/map.rs", "auto_run_reset_components", HELD),
        ("commands/autorun/import.rs", "auto_run_import_scripts", "environment_shown("),
        ("commands/env_copy.rs", "auto_run_import_folder", "refuse_change_if_moved("),
        ("commands/api_templates.rs", "api_templates_remove", HELD),
        ("commands/api_templates.rs", "api_fixture_remove", HELD),
    ];
    for (file, name, look) in cases {
        let body = body(file, name);
        assert!(body.contains("environment: String"), "{name} takes no environment");
        assert!(body.contains(look), "{name}: no {look}");
    }
}

