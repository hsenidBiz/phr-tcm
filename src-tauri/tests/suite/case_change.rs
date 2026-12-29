//! "Case changed": a script keeps hashes of the test case it was written for,
//! and they are compared with the case as it reads now.

use v2_lib::ado::AdoClient;
use v2_lib::autorun::case_change::{
    after_repair, change, lines, stale_steps, with_old_words, CaseNow, StepChangeKind, WrittenFor, HASH_VERSION,
};
use v2_lib::autorun::replay_to::{run_fingerprint, settings_fingerprint};
use v2_lib::autorun::store::{load_script, save_script, save_scripts_atomically, script_version, set_written_for};
use v2_lib::autorun::{env_copy, store, CaseScript};
use v2_lib::environments::{self, Environment};
use v2_lib::commands::autorun::{
    case_changes_at, case_changes_within, changed_cases_at, old_words_at, save_script_from_editor, save_script_from_editor_for,
    still_fits_at,
};
use v2_lib::steps_xml::Step;
use wiremock::matchers::{method, path, query_param, query_param_is_missing};
use wiremock::{Mock, MockServer, ResponseTemplate};

const PREC: &str = "Custom.Prec";
const THEN: &str = "2026-01-02T03:04:05Z";
const LATER: &str = "2026-05-06T07:08:09Z";

fn step(action: &str, expected: &str) -> Step {
    Step { action: action.into(), expected: expected.into(), ..Default::default() }
}

fn shared(id: i32) -> Step {
    Step { shared: Some(id), ..Default::default() }
}

fn case(steps: &[Step]) -> CaseNow {
    CaseNow { id: 7, steps: steps.to_vec(), preconditions: None }
}

fn with_prec(steps: &[Step], prec: &str) -> CaseNow {
    CaseNow { preconditions: Some(prec.into()), ..case(steps) }
}

fn abc() -> Vec<Step> {
    vec![step("Open the page", "The page shows"), step("Press Save", "Saved"), step("Close", "Closed")]
}

fn written(steps: &[Step]) -> WrittenFor {
    WrittenFor::of(&case(steps), THEN.into())
}

fn kinds(written: &WrittenFor, now: &CaseNow) -> Vec<(StepChangeKind, i32, Option<i32>)> {
    change(written, now).map(|c| c.steps.iter().map(|s| (s.kind, s.step, s.was_step)).collect()).unwrap_or_default()
}

// ---- the comparison --------------------------------------------------------

#[test]
fn an_edited_expected_result_is_one_changed_step() {
    let mut steps = abc();
    steps[1].expected = "Saved successfully".into();
    let c = change(&written(&abc()), &case(&steps)).unwrap();
    assert_eq!(c.case_id, 7);
    assert_eq!(c.steps.len(), 1);
    let s = &c.steps[0];
    assert_eq!((s.kind, s.step, s.was_step), (StepChangeKind::Changed, 2, Some(2)));
    assert_eq!(s.was, None, "the old words are not stored");
    assert_eq!(s.now.as_ref().unwrap().expected, "Saved successfully");
    assert_eq!(c.preconditions, None);
}

#[test]
fn a_step_added_at_the_top_is_one_added_step() {
    let mut steps = abc();
    steps.insert(0, step("Sign in", "Signed in"));
    assert_eq!(kinds(&written(&abc()), &case(&steps)), [(StepChangeKind::Added, 1, None)]);
}

#[test]
fn a_removed_step_keeps_its_old_number() {
    let mut steps = abc();
    steps.remove(1);
    assert_eq!(kinds(&written(&abc()), &case(&steps)), [(StepChangeKind::Removed, 2, None)]);
}

#[test]
fn a_moved_step_says_from_where() {
    let steps = vec![abc()[2].clone(), abc()[0].clone(), abc()[1].clone()];
    assert_eq!(kinds(&written(&abc()), &case(&steps)), [(StepChangeKind::Moved, 1, Some(3))]);
}

#[test]
fn a_swapped_shared_step_counts() {
    let before = vec![step("Open", "Shown"), shared(10)];
    let after = vec![step("Open", "Shown"), shared(11)];
    assert_eq!(kinds(&written(&before), &case(&after)), [(StepChangeKind::Changed, 2, Some(2))]);
    assert_eq!(change(&written(&before), &case(&before)), None);
}

#[test]
fn formatting_and_spacing_do_not_count() {
    let before = [step("Press Save. Then wait", "The <u>draft</u> is saved")];
    let after = [step("Press **Save**.\nThen   *wait*", "The draft is saved")];
    assert_eq!(change(&written(&before), &case(&after)), None);
    let prec = WrittenFor::of(&with_prec(&before, "Signed in as admin."), THEN.into());
    assert_eq!(change(&prec, &with_prec(&before, "Signed  in as **admin**.\n")), None);
}

#[test]
fn letter_case_and_punctuation_count() {
    let before = written(&[step("Press Save", "Saved")]);
    assert_eq!(kinds(&before, &case(&[step("Press save", "Saved")])).len(), 1);
    assert_eq!(kinds(&before, &case(&[step("Press Save", "Saved.")])).len(), 1);
}

#[test]
fn title_tags_and_attachments_do_not_count() {
    let mut full: v2_lib::ado::TestCaseFull = full_case(7, "A title", "smoke");
    let written = WrittenFor::of(&CaseNow::from_case(&full, false), THEN.into());
    full.title = "Another title".into();
    full.tags = "regression".into();
    full.priority = Some(1);
    full.steps[0].attachments =
        vec![serde_json::from_value(serde_json::json!({ "name": "a.png", "url": "https://x/a" })).unwrap()];
    assert_eq!(change(&written, &CaseNow::from_case(&full, false)), None);
}

fn full_case(id: i32, title: &str, tags: &str) -> v2_lib::ado::TestCaseFull {
    v2_lib::ado::TestCaseFull {
        id,
        title: title.into(),
        tags: tags.into(),
        automation_status: "Not Automated".into(),
        steps: vec![step("Open", "Shown")],
        steps_legacy: None,
        step_ids: vec![],
        steps_xml: String::new(),
        module_value: String::new(),
        preconditions: "Signed out".into(),
        preconditions_legacy: None,
        preconditions_stored: None,
        priority: None,
        attachments_read: false,
    }
}

#[test]
fn prerequisites_count_and_an_unset_field_never_does() {
    let before = WrittenFor::of(&with_prec(&abc(), "Signed out"), THEN.into());
    let c = change(&before, &with_prec(&abc(), "Signed in")).unwrap();
    assert!(c.steps.is_empty());
    let p = c.preconditions.unwrap();
    assert_eq!((p.was, p.now.as_str()), (None, "Signed in"));
    // Set but emptied is a change; no field set on the project is not.
    assert!(change(&before, &with_prec(&abc(), "")).is_some());
    assert_eq!(change(&before, &case(&abc())), None);
    // And text never read is never compared.
    assert_eq!(change(&written(&abc()), &with_prec(&abc(), "Signed in")), None);
}

#[test]
fn unknown_text_makes_no_claim() {
    let unread = WrittenFor::unread(THEN.into());
    assert_eq!(change(&unread, &case(&abc())), None);
    assert!(stale_steps(&unread, &case(&abc())).is_empty());
    let older_rules = WrittenFor { version: HASH_VERSION + 1, ..written(&[step("a", "b")]) };
    assert_eq!(change(&older_rules, &case(&abc())), None);
    assert!(stale_steps(&older_rules, &case(&abc())).is_empty());
    assert_eq!(after_repair(&unread, &case(&abc()), &[1, 2, 3], true, LATER.into()), unread);
}

#[test]
fn old_words_are_matched_by_hash() {
    let before = WrittenFor::of(&with_prec(&abc(), "Signed out"), THEN.into());
    let mut steps = abc();
    steps[1].expected = "Saved successfully".into();
    steps.remove(2);
    let now = with_prec(&steps, "Signed in");
    // The case as it read then, with a step in front: the hash is still found.
    let mut then_steps = abc();
    then_steps.insert(0, step("Sign in", "Signed in"));
    let c = with_old_words(change(&before, &now).unwrap(), &before, &with_prec(&then_steps, "Signed out"));
    let changed = c.steps.iter().find(|s| s.kind == StepChangeKind::Changed).unwrap();
    assert_eq!(changed.was.as_ref().unwrap().expected, "Saved");
    let removed = c.steps.iter().find(|s| s.kind == StepChangeKind::Removed).unwrap();
    assert_eq!(removed.was.as_ref().unwrap().action, "Close");
    assert_eq!(c.preconditions.as_ref().unwrap().was.as_deref(), Some("Signed out"));
    assert_eq!(
        lines(&c),
        [
            "step 2 changed: was expected \"Saved\" / now expected \"Saved successfully\"",
            "step 3 removed: was action \"Close\", expected \"Closed\"",
            "prerequisites changed: was \"Signed out\" / now \"Signed in\"",
        ]
    );
}

#[test]
fn words_that_do_not_match_their_hash_are_left_out() {
    let before = WrittenFor::of(&with_prec(&abc(), "Signed out"), THEN.into());
    let mut steps = abc();
    steps[1].expected = "Saved successfully".into();
    let now = with_prec(&steps, "Signed in");
    let wrong = with_prec(&[step("x", "y"), step("Press Save", "Stored")], "Something else");
    let c = with_old_words(change(&before, &now).unwrap(), &before, &wrong);
    assert_eq!(c.steps[0].was, None);
    assert_eq!(c.preconditions.as_ref().unwrap().was, None);
    assert_eq!(
        lines(&c),
        ["step 2 changed: now action \"Press Save\", expected \"Saved successfully\"", "prerequisites changed: now \"Signed in\""]
    );
}

// ---- repairs ---------------------------------------------------------------

#[test]
fn stale_steps_after_an_insert_are_every_later_number() {
    let mut steps = abc();
    steps.insert(1, step("Wait", "Waited"));
    assert_eq!(stale_steps(&written(&abc()), &case(&steps)), [2, 3, 4]);
}

fn two_changed() -> Vec<Step> {
    let mut steps = abc();
    steps[0].expected = "The list shows".into();
    steps[2].action = "Close the page".into();
    steps
}

#[test]
fn a_repair_of_every_changed_step_clears_it() {
    let now = case(&two_changed());
    let kept = after_repair(&written(&abc()), &now, &[1, 3], false, LATER.into());
    assert!(stale_steps(&kept, &now).is_empty());
    assert_eq!(change(&kept, &now), None);
    assert_eq!(kept, WrittenFor::of(&now, LATER.into()));
}

#[test]
fn a_repair_of_one_changed_step_leaves_the_other() {
    let now = case(&two_changed());
    let kept = after_repair(&written(&abc()), &now, &[1], false, LATER.into());
    assert_eq!(stale_steps(&kept, &now), [3]);
    // And the other one later adds up.
    let kept = after_repair(&kept, &now, &[3], false, LATER.into());
    assert_eq!(change(&kept, &now), None);
}

#[test]
fn a_part_repair_keeps_the_time_and_can_still_find_the_old_words() {
    let now = case(&two_changed());
    let kept = after_repair(&written(&abc()), &now, &[1], false, LATER.into());
    assert_eq!(kept.as_of, THEN);
    let c = with_old_words(change(&kept, &now).unwrap(), &kept, &case(&abc()));
    assert_eq!(c.steps.len(), 1);
    assert_eq!(c.steps[0].was.as_ref().unwrap().action, "Close");
}

#[test]
fn a_repair_leaves_changed_prerequisites_unless_it_edited_them() {
    let before = WrittenFor::of(&with_prec(&abc(), "Signed out"), THEN.into());
    let now = with_prec(&two_changed(), "Signed in");
    let kept = after_repair(&before, &now, &[1, 3], false, LATER.into());
    assert!(change(&kept, &now).unwrap().preconditions.is_some());
    assert_eq!(kept.as_of, THEN);
    let kept = after_repair(&before, &now, &[1, 3], true, LATER.into());
    assert_eq!(change(&kept, &now), None);
    assert_eq!(kept.as_of, LATER);
}

#[test]
fn trailing_steps_go_only_when_all_are_declared() {
    let one = case(&abc()[..1]);
    let kept = after_repair(&written(&abc()), &one, &[2], false, LATER.into());
    assert_eq!(stale_steps(&kept, &one), [2, 3], "step 3 was not declared, so step 2 stays too");
    let kept = after_repair(&written(&abc()), &one, &[2, 3], false, LATER.into());
    assert!(stale_steps(&kept, &one).is_empty());
    // New trailing steps need every number before them.
    let short = written(&abc()[..1]);
    let all = case(&abc());
    assert_eq!(stale_steps(&after_repair(&short, &all, &[3], false, LATER.into()), &all), [2, 3]);
    assert!(stale_steps(&after_repair(&short, &all, &[2, 3], false, LATER.into()), &all).is_empty());
}

// ---- what is on disk -------------------------------------------------------

fn script(case_id: i32) -> CaseScript {
    serde_json::from_value(serde_json::json!({
        "case_id": case_id, "title": "Open", "steps": [
            { "step_number": 1, "actions": [ { "kind": "click", "selector": { "css": "#go" } } ] }
        ]
    }))
    .unwrap()
}

/// A script saved before the hashes existed.
fn older(case_id: i32) -> CaseScript {
    CaseScript { saved_at: Some(THEN.into()), organization: Some("org".into()), ..script(case_id) }
}

fn on_disk(root: &std::path::Path, case_id: i32) -> CaseScript {
    load_script(root, case_id).unwrap().unwrap()
}

#[test]
fn an_older_script_reads_and_saves_with_every_other_field_the_same() {
    let dir = tempfile::tempdir().unwrap();
    let old = older(7);
    assert!(!serde_json::to_string(&old).unwrap().contains("written_for"));
    save_script(dir.path(), &old).unwrap();
    assert_eq!(on_disk(dir.path(), 7), old);
    assert!(set_written_for(dir.path(), 7, written(&abc()), true).unwrap());
    assert_eq!(on_disk(dir.path(), 7), CaseScript { written_for: Some(written(&abc())), ..old });
}

#[test]
fn a_re_saved_older_script_keeps_the_time_it_was_written() {
    let dir = tempfile::tempdir().unwrap();
    save_scripts_atomically(dir.path(), &[older(7)]).unwrap();
    let saved = on_disk(dir.path(), 7);
    assert_ne!(saved.saved_at.as_deref(), Some(THEN));
    assert_eq!(saved.written_for, Some(WrittenFor::unread(THEN.into())));
    // A new script, with no time of its own, gets none.
    save_scripts_atomically(dir.path(), &[script(8)]).unwrap();
    assert_eq!(on_disk(dir.path(), 8).written_for, None);
}

#[test]
fn no_case_words_are_in_the_saved_file() {
    let dir = tempfile::tempdir().unwrap();
    let now = with_prec(&[step("Zebra action", "Zebra expected")], "Zebra prerequisite");
    let s = CaseScript { written_for: Some(WrittenFor::of(&now, THEN.into())), ..script(7) };
    save_scripts_atomically(dir.path(), &[s]).unwrap();
    let text = std::fs::read_to_string(dir.path().join("scripts").join("case-7.json")).unwrap();
    assert!(text.contains("written_for"), "{text}");
    assert!(!text.contains("Zebra"), "{text}");
}

#[test]
fn the_text_is_left_out_of_script_version_and_both_fingerprints() {
    let plain = script(7);
    let held = CaseScript { written_for: Some(written(&abc())), ..plain.clone() };
    assert_eq!(script_version(&plain), script_version(&held));
    assert_eq!(run_fingerprint(&plain, 2), run_fingerprint(&held, 2));
    assert_eq!(settings_fingerprint(&plain), settings_fingerprint(&held));
}

#[test]
fn an_editor_save_takes_the_text_it_showed() {
    let dir = tempfile::tempdir().unwrap();
    save_script(dir.path(), &CaseScript { written_for: Some(written(&abc()[..1])), ..older(7) }).unwrap();
    save_script_from_editor_for(dir.path(), "org", "proj", script(7), Some(&case(&abc()))).unwrap();
    let kept = on_disk(dir.path(), 7).written_for.unwrap();
    assert_eq!(change(&kept, &case(&abc())), None);
    assert_ne!(kept.as_of, THEN);
}

#[test]
fn an_editor_save_without_a_case_keeps_the_stored_text() {
    let dir = tempfile::tempdir().unwrap();
    save_script(dir.path(), &CaseScript { written_for: Some(written(&abc())), ..older(7) }).unwrap();
    save_script_from_editor(dir.path(), "org", "proj", script(7)).unwrap();
    assert_eq!(on_disk(dir.path(), 7).written_for, Some(written(&abc())));
    // One with no hashes keeps the time it was written, whatever was sent.
    save_script(dir.path(), &older(8)).unwrap();
    let sent = CaseScript { saved_at: Some(LATER.into()), ..script(8) };
    save_script_from_editor(dir.path(), "org", "proj", sent).unwrap();
    assert_eq!(on_disk(dir.path(), 8).written_for, Some(WrittenFor::unread(THEN.into())));
}

#[test]
fn a_folder_import_and_an_environment_copy_carry_the_text() {
    let from = tempfile::tempdir().unwrap();
    let to = tempfile::tempdir().unwrap();
    save_script(from.path(), &CaseScript { written_for: Some(written(&abc())), ..older(7) }).unwrap();
    save_script(from.path(), &older(8)).unwrap();
    env_copy::import_scripts(from.path(), to.path(), false).unwrap();
    assert_eq!(on_disk(to.path(), 7).written_for, Some(written(&abc())));
    assert_eq!(on_disk(to.path(), 8).written_for, Some(WrittenFor::unread(THEN.into())));
    // Imported before: the same, not different.
    let plan = env_copy::plan_import_scripts(from.path(), to.path()).unwrap();
    assert_eq!(plan.same, [7, 8]);

    // A copy of the whole environment takes the script files as they are.
    let _a = crate::serial::autorun();
    let shared = tempfile::tempdir().unwrap();
    let (a, b) = two_environments(shared.path());
    let source = v2_lib::autorun::roots::env_root(shared.path(), &a);
    // Put there as a file: a store write is refused outside the active
    // environment.
    std::fs::create_dir_all(source.join("scripts")).unwrap();
    let held = CaseScript { written_for: Some(written(&abc())), ..older(7) };
    std::fs::write(source.join("scripts").join("case-7.json"), serde_json::to_string(&held).unwrap()).unwrap();
    env_copy::copy_environment(shared.path(), &source, &b, "B", false, 1).unwrap();
    let target = v2_lib::autorun::roots::env_root(shared.path(), &b);
    assert_eq!(on_disk(&target, 7).written_for, Some(written(&abc())));
}

#[test]
fn fill_does_not_overwrite_known_text() {
    let dir = tempfile::tempdir().unwrap();
    let other = written(&abc()[..1]);
    save_script(dir.path(), &CaseScript { written_for: Some(written(&abc())), ..older(7) }).unwrap();
    assert!(!set_written_for(dir.path(), 7, other.clone(), true).unwrap());
    assert_eq!(on_disk(dir.path(), 7).written_for, Some(written(&abc())));
    // Nor a script written at another time than the one that was read.
    save_script(dir.path(), &CaseScript { saved_at: Some(LATER.into()), ..older(8) }).unwrap();
    assert!(!set_written_for(dir.path(), 8, other.clone(), true).unwrap());
    // The person's own word does replace it.
    assert!(set_written_for(dir.path(), 7, other.clone(), false).unwrap());
    assert_eq!(on_disk(dir.path(), 7).written_for, Some(other));
    assert!(!set_written_for(dir.path(), 9, written(&abc()), false).unwrap());
}

#[test]
fn script_still_fits_takes_the_case_as_shown() {
    let dir = tempfile::tempdir().unwrap();
    save_script(dir.path(), &CaseScript { written_for: Some(written(&abc()[..1])), ..older(7) }).unwrap();
    still_fits_at(dir.path(), &case(&abc())).unwrap();
    let kept = on_disk(dir.path(), 7).written_for.unwrap();
    assert_eq!(change(&kept, &case(&abc())), None);
    // An edit made since the list was read is still flagged.
    assert!(change(&kept, &case(&two_changed())).is_some());
    assert!(still_fits_at(dir.path(), &CaseNow { id: 99, ..case(&abc()) }).is_err());
}

/// A shared root holding two environments, the first one active. Their ids.
fn two_environments(shared: &std::path::Path) -> (String, String) {
    let a = environments::load_or_init(shared, Some("dev-read")).unwrap().active;
    let env: Environment = serde_json::from_value(serde_json::json!({
        "id": "", "name": "B", "start_url": "", "allowed_origins": [], "db_id": "dev-read"
    }))
    .unwrap();
    let b = environments::save_env(shared, env, &["dev-read".to_string()])
        .unwrap()
        .environments
        .into_iter()
        .find(|e| e.name == "B")
        .unwrap()
        .id;
    (a, b)
}

struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        store::set_root(std::env::temp_dir().join("tcm-case-change-restored"));
    }
}

#[test]
fn a_write_after_an_environment_switch_is_refused() {
    let _a = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    let _restore = Restore;
    store::set_shared_root(dir.path().to_path_buf());
    let (first, second) = two_environments(dir.path());
    let a = store::select_environment(&first).unwrap();
    save_script(&a, &older(7)).unwrap();
    store::select_environment(&second).unwrap();
    assert!(set_written_for(&a, 7, written(&abc()), true).is_err());
    assert_eq!(on_disk(&a, 7).written_for, None);
}

// ---- reads from Azure DevOps -----------------------------------------------

fn row(id: i32, expected: &str) -> serde_json::Value {
    let xml = format!(
        "<steps id=\"0\" last=\"2\"><step id=\"2\" type=\"ValidateStep\"><parameterizedString isformatted=\"true\">Open</parameterizedString><parameterizedString isformatted=\"true\">{expected}</parameterizedString></step></steps>"
    );
    serde_json::json!({ "value": [ { "id": id, "fields": { "Microsoft.VSTS.TCM.Steps": xml } } ] })
}

fn now_case(id: i32, expected: &str) -> CaseNow {
    CaseNow { id, steps: vec![step("Open", expected)], preconditions: None }
}

async fn as_of_reads(server: &MockServer) -> usize {
    server.received_requests().await.unwrap().iter().filter(|r| r.url.query().unwrap_or("").contains("asOf=")).count()
}

async fn answer_as_of(server: &MockServer, id: i32, response: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path("/org/_apis/wit/workitems"))
        .and(query_param("ids", id.to_string()))
        .and(query_param("asOf", THEN))
        .respond_with(response)
        .mount(server)
        .await;
}

fn client(server: &MockServer) -> AdoClient {
    AdoClient::with_base_url("tok".into(), server.uri())
}

#[tokio::test]
async fn an_older_script_is_asked_for_once_as_of_its_save() {
    let server = MockServer::start().await;
    answer_as_of(&server, 7, ResponseTemplate::new(200).set_body_json(row(7, "Before"))).await;
    let dir = tempfile::tempdir().unwrap();
    save_script(dir.path(), &older(7)).unwrap();
    let cases = [now_case(7, "After")];
    let c = client(&server);
    for _ in 0..2 {
        let found = case_changes_at(Some(&c), dir.path(), "org", "proj", &cases, None).await.changes;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].steps[0].was, None, "the list never fetches old wording");
    }
    assert_eq!(as_of_reads(&server).await, 1);
    // Signed out, what is known is still compared.
    assert_eq!(case_changes_at(None, dir.path(), "org", "proj", &cases, None).await.changes.len(), 1);
    // Another organization's script is left alone.
    assert!(case_changes_at(None, dir.path(), "elsewhere", "proj", &cases, None).await.changes.is_empty());
}

#[tokio::test]
async fn another_hash_version_is_filled_again() {
    let server = MockServer::start().await;
    answer_as_of(&server, 7, ResponseTemplate::new(200).set_body_json(row(7, "Before"))).await;
    let dir = tempfile::tempdir().unwrap();
    let stale = WrittenFor { version: HASH_VERSION + 1, ..written(&abc()) };
    save_script(dir.path(), &CaseScript { written_for: Some(stale), saved_at: Some(LATER.into()), ..older(7) }).unwrap();
    let found = case_changes_at(Some(&client(&server)), dir.path(), "org", "proj", &[now_case(7, "Before")], None).await;
    assert!(found.changes.is_empty());
    let kept = on_disk(dir.path(), 7).written_for.unwrap();
    assert_eq!((kept.version, kept.as_of.as_str()), (HASH_VERSION, THEN));
}

#[tokio::test]
async fn one_unreadable_case_leaves_the_others_filled() {
    let server = MockServer::start().await;
    answer_as_of(&server, 7, ResponseTemplate::new(200).set_body_json(row(7, "Before"))).await;
    answer_as_of(&server, 8, ResponseTemplate::new(404)).await;
    answer_as_of(&server, 9, ResponseTemplate::new(200).set_body_json(row(9, "Before"))).await;
    let dir = tempfile::tempdir().unwrap();
    for id in [7, 8, 9] {
        save_script(dir.path(), &older(id)).unwrap();
    }
    let cases = [now_case(7, "After"), now_case(8, "After"), now_case(9, "After")];
    let found = case_changes_at(Some(&client(&server)), dir.path(), "org", "proj", &cases, None).await;
    assert_eq!(found.unread, [8]);
    assert!(!found.more);
    assert_eq!(found.changes.iter().map(|c| c.case_id).collect::<Vec<_>>(), [7, 9]);
    assert_eq!(on_disk(dir.path(), 8).written_for, None);
}

#[tokio::test]
async fn a_failed_read_is_tried_again_next_time() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(403))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    answer_as_of(&server, 7, ResponseTemplate::new(200).set_body_json(row(7, "Before"))).await;
    let dir = tempfile::tempdir().unwrap();
    save_script(dir.path(), &older(7)).unwrap();
    let c = client(&server);
    let cases = [now_case(7, "After")];
    assert!(case_changes_at(Some(&c), dir.path(), "org", "proj", &cases, None).await.changes.is_empty());
    assert_eq!(case_changes_at(Some(&c), dir.path(), "org", "proj", &cases, None).await.changes.len(), 1);
}

#[tokio::test]
async fn old_words_are_read_as_of_the_save_and_left_out_when_the_read_fails() {
    let server = MockServer::start().await;
    let mut body = row(7, "Before");
    body["value"][0]["fields"][PREC] = serde_json::json!("<div>Signed out</div>");
    answer_as_of(&server, 7, ResponseTemplate::new(200).set_body_json(body)).await;
    let dir = tempfile::tempdir().unwrap();
    let then = CaseNow { preconditions: Some("Signed out".into()), ..now_case(7, "Before") };
    let s = CaseScript { written_for: Some(WrittenFor::of(&then, THEN.into())), ..older(7) };
    save_script(dir.path(), &s).unwrap();
    let now = CaseNow { preconditions: Some("Signed in".into()), ..now_case(7, "After") };
    let c = client(&server);
    let found = old_words_at(Some(&c), dir.path(), "org", "proj", &now, Some(PREC)).await.unwrap();
    assert_eq!(found.steps[0].was.as_ref().unwrap().expected, "Before");
    assert_eq!(found.preconditions.unwrap().was.as_deref(), Some("Signed out"));
    let without = old_words_at(None, dir.path(), "org", "proj", &now, Some(PREC)).await.unwrap();
    assert_eq!(without.steps[0].was, None);
    let gone = MockServer::start().await;
    let failed = old_words_at(Some(&client(&gone)), dir.path(), "org", "proj", &now, Some(PREC)).await.unwrap();
    assert_eq!(failed, without);
    assert_eq!(old_words_at(Some(&c), dir.path(), "org", "proj", &then, Some(PREC)).await, None);
}

#[tokio::test]
async fn changed_cases_answers_empty_when_the_read_fails() {
    let dir = tempfile::tempdir().unwrap();
    for (id, held) in [(7, true), (8, true), (9, false)] {
        let written_for = held.then(|| WrittenFor::of(&now_case(id, "Before"), THEN.into()));
        save_script(dir.path(), &CaseScript { written_for, ..older(id) }).unwrap();
    }
    let failing = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ResponseTemplate::new(403)).mount(&failing).await;
    assert!(changed_cases_at(&client(&failing), dir.path(), "org", "proj", &[7, 8, 9], None).await.is_empty());

    let server = MockServer::start().await;
    let mut body = row(7, "After");
    body["value"].as_array_mut().unwrap().push(row(8, "Before")["value"][0].clone());
    Mock::given(method("GET"))
        .and(query_param("ids", "7,8"))
        .and(query_param_is_missing("asOf"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(&server)
        .await;
    assert_eq!(changed_cases_at(&client(&server), dir.path(), "org", "proj", &[7, 8, 9], None).await, [7]);
}

#[test]
fn a_fill_announces_nothing_and_still_fits_does() {
    let dir = tempfile::tempdir().unwrap();
    save_script(dir.path(), &older(7)).unwrap();
    // The listeners are the process's own: only this test's folder counts.
    let told = std::sync::Arc::new(std::sync::Mutex::new(Vec::<i32>::new()));
    let (heard, root) = (told.clone(), dir.path().to_path_buf());
    store::on_scripts_changed(move |at, ids| {
        if at == root {
            heard.lock().unwrap().extend_from_slice(ids);
        }
    });
    assert!(set_written_for(dir.path(), 7, written(&abc()), true).unwrap());
    assert!(told.lock().unwrap().is_empty(), "a fill is no change to the script");
    assert_eq!(on_disk(dir.path(), 7).written_for, Some(written(&abc())));
    still_fits_at(dir.path(), &case(&two_changed())).unwrap();
    assert_eq!(*told.lock().unwrap(), [7]);
}

#[tokio::test]
async fn an_old_reading_without_a_format_or_tags_is_read_as_markdown() {
    let text = "- [ ] item\n**bold**\n1. one";
    let row_with = |value: &str, format: Option<&str>| {
        let mut body = row(7, "Before");
        body["value"][0]["fields"][PREC] = serde_json::json!(value);
        if let Some(format) = format {
            body["value"][0]["multilineFieldsFormat"] = serde_json::json!({ PREC: format });
        }
        body
    };
    let read = |body: serde_json::Value| async move {
        let server = MockServer::start().await;
        answer_as_of(&server, 7, ResponseTemplate::new(200).set_body_json(body)).await;
        client(&server).get_test_case_as_of("org", 7, THEN, Some(PREC)).await.unwrap().unwrap()
    };
    let today = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(row_with(text, Some("markdown"))))
        .mount(&today)
        .await;
    let now = client(&today).get_test_cases_by_ids("org", &[7], None, Some(PREC)).await.unwrap();
    let then = read(row_with(text, None)).await;
    assert_eq!(then.preconditions, text);
    let kept = WrittenFor::of(&CaseNow::from_case(&then, true), THEN.into());
    assert_eq!(change(&kept, &CaseNow::from_case(&now[0], true)), None);
    // An HTML value, or a format the answer names, reads as before.
    assert_eq!(read(row_with("<div>Signed out</div>", None)).await.preconditions, "Signed out");
    assert_eq!(read(row_with("Signed &amp; ready", Some("html"))).await.preconditions, "Signed & ready");
    // An entity marks an HTML value too, tags or not; a bare & does not.
    for (value, shown) in [("Q&amp;A", "Q&A"), ("a &lt; b", "a < b"), ("it&#39;s", "it's"), ("it&#x27;s", "it's")] {
        assert_eq!(read(row_with(value, None)).await.preconditions, shown, "{value}");
    }
    assert_eq!(read(row_with("Q&A; R&D\n**bold**", None)).await.preconditions, "Q&A; R&D\n**bold**");
}

#[tokio::test]
async fn cases_that_could_not_be_compared_are_named() {
    let dir = tempfile::tempdir().unwrap();
    // Unread and signed out; no time to read from; compared.
    save_script(dir.path(), &older(7)).unwrap();
    save_script(dir.path(), &CaseScript { saved_at: None, ..older(8) }).unwrap();
    save_script(dir.path(), &CaseScript { written_for: Some(written(&abc())), ..older(9) }).unwrap();
    let cases = [now_case(7, "A"), now_case(8, "A"), now_case(9, "A"), now_case(10, "A")];
    let found = case_changes_at(None, dir.path(), "org", "proj", &cases, None).await;
    assert_eq!(found.unread, [7, 8], "a case with no script is not one that could not be compared");
    assert_eq!(found.changes.iter().map(|c| c.case_id).collect::<Vec<_>>(), [9]);
    assert!(!found.more);
}

#[tokio::test]
async fn older_scripts_are_read_for_a_while_and_the_rest_left_for_the_next_ask() {
    let server = MockServer::start().await;
    answer_as_of(&server, 7, ResponseTemplate::new(200).set_body_json(row(7, "Before"))).await;
    let slow = ResponseTemplate::new(200).set_body_json(row(8, "Before")).set_delay(std::time::Duration::from_secs(30));
    answer_as_of(&server, 8, slow).await;
    let dir = tempfile::tempdir().unwrap();
    for id in [8, 7] {
        save_script(dir.path(), &older(id)).unwrap();
    }
    let cases = [now_case(8, "After"), now_case(7, "After")];
    let c = client(&server);
    let ask = || case_changes_within(Some(&c), dir.path(), "org", "proj", &cases, None, std::time::Duration::from_secs(2));
    // The one that answered is kept though it was asked for after the slow one.
    let first = ask().await;
    assert_eq!(first.changes.iter().map(|c| c.case_id).collect::<Vec<_>>(), [7]);
    assert_eq!((first.unread, first.more), (vec![8], true));
    // Nothing more was filled, so there is no asking again.
    let second = ask().await;
    assert_eq!((second.unread, second.more), (vec![8], false));
}

#[tokio::test]
async fn an_unstamped_script_of_another_organization_is_left_alone() {
    let server = MockServer::start().await;
    answer_as_of(&server, 7, ResponseTemplate::new(200).set_body_json(row(7, "Before"))).await;
    let dir = tempfile::tempdir().unwrap();
    let unstamped = CaseScript { organization: None, project: None, ..older(7) };
    save_script(dir.path(), &unstamped).unwrap();
    let cases = [now_case(7, "After")];
    let c = client(&server);
    let found = case_changes_at(Some(&c), dir.path(), "org", "proj", &cases, None).await;
    assert_eq!(found, Default::default());
    assert!(changed_cases_at(&c, dir.path(), "org", "proj", &[7], None).await.is_empty());
    assert_eq!(as_of_reads(&server).await, 0);
    assert_eq!(on_disk(dir.path(), 7), unstamped);
    // Known hashes make no claim either.
    save_script(dir.path(), &CaseScript { written_for: Some(written(&abc())), ..unstamped.clone() }).unwrap();
    assert!(case_changes_at(None, dir.path(), "org", "proj", &cases, None).await.changes.is_empty());
    assert_eq!(old_words_at(None, dir.path(), "org", "proj", &cases[0], None).await, None);
    // With this the only project that has areas, it can belong to no other.
    let link = v2_lib::browser::locator::LocatorStep { text: Some("Cycles".into()), ..Default::default() };
    let area = v2_lib::autorun::nav::ModulePath {
        area: "Cycles".into(),
        module: "Cycles".into(),
        clicks: vec![v2_lib::browser::locator::Target::One(link)],
        arrived: "/cycles".into(),
        recorded: THEN.into(),
        start: String::new(),
        made_by: v2_lib::autorun::nav::MadeBy::Person,
        repaired_by_assistant: None,
        preferences: Default::default(),
        mode: None,
        variants: Vec::new(),
    };
    v2_lib::autorun::nav::put_path(dir.path(), "org", "proj", area).unwrap();
    assert_eq!(case_changes_at(None, dir.path(), "org", "proj", &cases, None).await.changes.len(), 1);
}
