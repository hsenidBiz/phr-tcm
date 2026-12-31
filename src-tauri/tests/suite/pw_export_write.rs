//! Playwright export: the preview (what can be exported and why not) and the
//! all-or-nothing write into the clone.

use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use v2_lib::api_templates::fixture::{Fixture, FixtureRun, FixtureStep};
use v2_lib::api_templates::{fixture_store, store as template_store, ApiTemplate, Proven};
use v2_lib::autorun::accounts::{save_accounts_for, Account};
use v2_lib::autorun::quirks::{save_quirks, Quirk, QuirkSource};
use v2_lib::autorun::{nav, recipe, store, CaseScript, LocalRun};
use v2_lib::pw_export::export::{preview_with, write_with, ExportResult};
use v2_lib::pw_export::mapping::{save, ExportMap, Placement};
use v2_lib::pw_export::test_case::CaseDoc;

pub(crate) const ORG: &str = "org";
pub(crate) const PROJECT: &str = "proj";
const REAL_PASSWORD: &str = "S3cretPw!";
const CLONE_PASSWORD: &str = "clone-pass-9";
pub(crate) const MD_REL: &str = "suites/sl/admin/performance/proficiency-levels/test-cases/proficiency-levels.md";

pub(crate) struct Fx {
    pub(crate) root: tempfile::TempDir,
    pub(crate) clone: tempfile::TempDir,
    /// Each case's Module, as the Auto Test screen passes it.
    pub(crate) modules: std::cell::RefCell<BTreeMap<i32, String>>,
}

pub(crate) fn write(p: PathBuf, s: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, s).unwrap();
}

fn placement() -> Placement {
    Placement { path: "sl/admin/performance/proficiency-levels".into() }
}

impl Fx {
    pub(crate) fn new() -> Fx {
        let fx = Fx {
            root: tempfile::tempdir().unwrap(),
            clone: tempfile::tempdir().unwrap(),
            modules: Default::default(),
        };
        let c = fx.clone.path();
        write(c.join("playwright.config.ts"), "export default {};");
        write(c.join("suites/_generated/index.json"), "{\n  \"1\": \"old.spec.ts\"\n}\n");
        write(c.join("suites/_generated/old.spec.ts"), "// old\n");
        write(c.join("src/navigation.json"), "{ \"entries\": { \"performance/proficiency-levels\": {} } }");
        write(
            c.join("src/users/users.json"),
            &format!("{{\"REPO_KEY\": {{\"username\": \"u\", \"password\": \"{CLONE_PASSWORD}\"}}}}"),
        );

        let r = fx.root.path();
        let env_id = v2_lib::environments::active_id(r).unwrap();
        let acct = |key: &str, user: &str| Account {
            key: key.into(),
            label: key.into(),
            username: user.into(),
            password: REAL_PASSWORD.into(),
            password_source: None,
        };
        save_accounts_for(
            r,
            &env_id,
            &[acct("admin", "hr.admin"), acct("other", "hr.other"), acct("ghost", "hr.ghost")],
        )
        .unwrap();

        let mut rc = recipe::builtin_recipe();
        rc.start_url = "https://app.example/login".into();
        recipe::save_recipe(r, ORG, PROJECT, &rc).unwrap();

        let navjson = json!({ "modules": [
            { "area": "Definition Wizard", "module": "Performance", "clicks": ["a.dw"], "arrived": "/dw", "recorded": "2026-01-01T00:00:00Z" },
            { "area": "Unplaced", "module": "Performance", "clicks": ["a.up"], "arrived": "/up", "recorded": "2026-01-01T00:00:00Z" }
        ]});
        write(nav::nav_path(r, ORG, PROJECT), &navjson.to_string());

        let mut map = ExportMap::default();
        map.areas.insert("Definition Wizard".into(), placement().into());
        let mut accts = BTreeMap::new();
        accts.insert("admin".to_string(), "REPO_KEY".to_string());
        accts.insert("other".to_string(), "MISSING_KEY".to_string());
        map.accounts.insert(env_id, accts);
        save(r, ORG, PROJECT, &map).unwrap();
        fx
    }

    pub(crate) fn script(&self, id: i32, title: &str, account: &str, area: &str, actions: serde_json::Value) {
        let s: CaseScript = serde_json::from_value(json!({
            "case_id": id, "title": title, "account": account, "area": area,
            "steps": [{ "step_number": 1, "actions": actions }]
        }))
        .unwrap();
        store::save_script(self.root.path(), &s).unwrap();
    }

    pub(crate) fn click_script(&self, id: i32, title: &str, account: &str, area: &str) {
        self.script(id, title, account, area, json!([{ "kind": "click", "selector": "#go" }]));
    }

    pub(crate) fn good(&self, id: i32, title: &str) {
        self.click_script(id, title, "admin", "Definition Wizard");
        self.run(&format!("r{id}"), "5", id, "Passed");
    }

    pub(crate) fn run(&self, run_id: &str, started: &str, case: i32, verdict: &str) {
        let run: LocalRun = serde_json::from_value(json!({
            "id": run_id, "pbi_id": 1, "started_at": started,
            "cases": [{ "case_id": case, "title": "t", "verdict": verdict, "note": "", "steps": [] }]
        }))
        .unwrap();
        store::save_run(self.root.path(), &run).unwrap();
    }

    /// Saves shared draft `id` (one proven template, one output called
    /// `name`) and, when `built` is given, a successful run that made it.
    pub(crate) fn shared_draft(&self, id: &str, built: Option<&str>) {
        let r = self.root.path();
        let mut t: ApiTemplate = serde_json::from_value(json!({
            "id": "make-cycle", "title": "Make a cycle", "module": "PMS", "effect": "create",
            "description": "d", "sources": ["x:1"], "antiforgery": { "page": "/hr/x" },
            "params": [{ "name": "cycleName", "type": "string", "required": true }],
            "steps": [{ "name": "Save", "method": "POST", "path": "/hr/x",
                        "form": { "CycleName": "{{cycleName}}" }, "expect": { "status": 200 },
                        "capture": { "cycleName": "$.cycleName" } }],
            "outputs": ["cycleName"]
        }))
        .unwrap();
        t.proven = Some(Proven {
            at: "2026-10-06 09:00:00".into(),
            origin: "https://hr.example.internal".into(),
            account: "admin".into(),
            outputs: BTreeMap::new(),
            environment: None,
            via: None,
        });
        template_store::save(r, ORG, PROJECT, &t).unwrap();
        let f = Fixture {
            id: id.into(),
            name: format!("Draft {id}"),
            account: "admin".into(),
            steps: vec![FixtureStep {
                template: "make-cycle".into(),
                params: [("cycleName".to_string(), "{{prefix}} cycle".to_string())].into(),
            }],
            outputs: [("name".to_string(), "{{steps.1.cycleName}}".to_string())].into(),
            creates: vec![],
            skip_stages: vec![],
        };
        fixture_store::save(r, ORG, PROJECT, &f).unwrap();
        if let Some(name) = built {
            self.shared_draft_run(id, name);
        }
    }

    /// A newer successful run of shared draft `id`, which made `name`.
    pub(crate) fn shared_draft_run(&self, id: &str, name: &str) {
        let run = FixtureRun {
            at: "2026-10-06 10:00:00".into(),
            ok: true,
            failed_step: None,
            detail: None,
            outputs: [("name".to_string(), json!(name))].into(),
        };
        fixture_store::append_run(self.root.path(), ORG, PROJECT, id, run).unwrap();
    }

    /// A case that passed, whose one step fills `value`.
    pub(crate) fn fill_case(&self, id: i32, title: &str, value: &str) {
        self.script(id, title, "admin", "Definition Wizard", json!([{ "kind": "fill", "selector": "#name", "value": value }]));
        self.run(&format!("r{id}"), "5", id, "Passed");
    }

    pub(crate) fn clone_path(&self) -> String {
        self.clone.path().to_string_lossy().to_string()
    }

    pub(crate) fn read_clone(&self, rel: &str) -> String {
        fs::read_to_string(self.clone.path().join(rel)).unwrap()
    }

    fn exists(&self, rel: &str) -> bool {
        self.clone.path().join(rel).exists()
    }
}

pub(crate) fn doc(id: i32, title: &str) -> CaseDoc {
    CaseDoc {
        id,
        title: title.into(),
        state: "Ready".into(),
        area_path: "P\\A".into(),
        iteration_path: "P\\I".into(),
        project: PROJECT.into(),
        module: "Performance".into(),
        tags: "t1".into(),
        preconditions: "pre".into(),
        steps: vec![("Click go".into(), "It goes".into())],
        folder: String::new(),
        navigation_captured: false,
        feature_title: String::new(),
        handover: Default::default(),
    }
}

pub(crate) fn docs(list: &[(i32, &str)]) -> BTreeMap<i32, CaseDoc> {
    list.iter().map(|(i, t)| (*i, doc(*i, t))).collect()
}

/// A write with every case chosen to replace: what these tests check is the
/// write itself. The guard on cases the repo has is `pw_repo_presence`'s.
fn export(fx: &Fx, ids: &[i32], d: &BTreeMap<i32, CaseDoc>) -> Result<ExportResult, String> {
    export_from(fx, ids, d, None)
}

/// `export`, as the cases of PBI `pbi_id` (whose saved order the notes repeat).
fn export_from(fx: &Fx, ids: &[i32], d: &BTreeMap<i32, CaseDoc>, pbi_id: Option<i32>) -> Result<ExportResult, String> {
    write_with(fx.root.path(), ORG, PROJECT, ids, &fx.clone_path(), &fx.modules.borrow(), d, ids, pbi_id)
}

#[test]
fn preview_lists_each_reason() {
    let fx = Fx::new();
    // 10: no script.
    // 11: newest run Failed (an older run passed).
    fx.click_script(11, "Eleven", "admin", "Definition Wizard");
    fx.run("a", "1", 11, "Passed");
    fx.run("b", "2", 11, "Failed");
    // 12: never reviewed.
    fx.click_script(12, "Twelve", "admin", "Definition Wizard");
    fx.run("c", "3", 12, "");
    // 13: area recorded but not placed.
    fx.click_script(13, "Thirteen", "admin", "Unplaced");
    fx.run("d", "3", 13, "Passed");
    // 14: account not mapped.
    fx.click_script(14, "Fourteen", "ghost", "Definition Wizard");
    fx.run("e", "3", 14, "Passed");
    // 15: account mapped to a key the clone lacks.
    fx.click_script(15, "Fifteen", "other", "Definition Wizard");
    fx.run("f", "3", 15, "Passed");
    // 16: cannot translate.
    fx.script(
        16,
        "Sixteen",
        "admin",
        "Definition Wizard",
        json!([{ "kind": "expect_response", "url_contains": "x", "json": { "rows": [{ "a": 1 }] } }]),
    );
    fx.run("g", "3", 16, "Passed");
    // 17: exportable.
    fx.good(17, "Seventeen");
    // 18: area not recorded.
    fx.click_script(18, "Eighteen", "admin", "Nowhere");
    fx.run("h", "3", 18, "Passed");

    let ids = [10, 11, 12, 13, 14, 15, 16, 17, 18];
    let p = preview_with(fx.root.path(), ORG, PROJECT, &ids, &fx.clone_path(), &fx.modules.borrow()).unwrap();
    assert!(p.clone_ok, "{:?}", p.clone_problem);
    assert!(!p.environment.is_empty());
    assert_eq!(p.user_keys, vec!["REPO_KEY"]);
    assert!(p.areas.contains(&"Definition Wizard".to_string()));
    assert!(p.accounts.contains(&"admin".to_string()));
    let by: BTreeMap<i32, _> = p.cases.iter().map(|c| (c.case_id, c)).collect();
    let reason = |id: i32| by[&id].reason.clone().unwrap_or_default();

    assert!(!by[&10].exportable);
    assert!(reason(10).contains("no script"), "{}", reason(10));
    assert_eq!(reason(11), "latest run: Failed");
    assert_eq!(reason(12), "latest run: not reviewed");
    assert!(reason(13).contains("Unplaced"), "{}", reason(13));
    assert!(reason(14).contains("ghost"), "{}", reason(14));
    assert!(by[&14].add_user_command.is_none());
    assert!(reason(15).contains("MISSING_KEY"), "{}", reason(15));
    let cmd = by[&15].add_user_command.clone().unwrap();
    assert_eq!(cmd, "npm run users -- add \"MISSING_KEY\" --username \"hr.other\" --password <password> --apply");
    assert!(!cmd.contains(REAL_PASSWORD));
    assert!(!reason(16).is_empty() && !by[&16].exportable);
    assert!(reason(18).contains("Nowhere"), "{}", reason(18));

    let ok = by[&17];
    assert!(ok.exportable, "{:?}", ok.reason);
    assert_eq!(ok.reason, None);
    assert_eq!(ok.seg.as_deref(), Some("sl/admin/performance/proficiency-levels"));
    assert_eq!(ok.user_key.as_deref(), Some("REPO_KEY"));
    let json = serde_json::to_string(&p).unwrap();
    assert!(!json.contains(REAL_PASSWORD) && !json.contains(CLONE_PASSWORD));
}

#[test]
fn write_creates_raw_spec_index_and_section() {
    let fx = Fx::new();
    fx.good(20, "Pasting newlines is sanitized");
    let r = export(&fx, &[20], &docs(&[(20, "Pasting newlines is sanitized")])).unwrap();
    assert_eq!(r.cases, vec![(20, "pasting-newlines-is-sanitized.spec.ts".to_string())]);
    assert!(r.files.contains(&"suites/_generated/pasting-newlines-is-sanitized.spec.ts".to_string()));
    assert!(r.files.contains(&"suites/_generated/index.json".to_string()));
    assert!(r.files.contains(&MD_REL.to_string()));
    assert!(r.missing_navigation.is_empty());

    let spec = fx.read_clone("suites/_generated/pasting-newlines-is-sanitized.spec.ts");
    assert!(
        spec.starts_with(&format!(
            "// spec: suites/sl/admin/performance/proficiency-levels/test-cases/proficiency-levels.md\n// seed: suites/_generated/seed.spec.ts\n\n"
        )),
        "{spec}"
    );
    assert!(spec.contains("test.describe('Proficiency Levels'"));
    assert!(!spec.contains(CLONE_PASSWORD) && !spec.contains(REAL_PASSWORD));
    assert_eq!(
        fx.read_clone("suites/_generated/index.json"),
        "{\n  \"1\": \"old.spec.ts\",\n  \"20\": \"pasting-newlines-is-sanitized.spec.ts\"\n}\n"
    );

    let md = fx.read_clone(MD_REL);
    assert!(md.starts_with("# Test Case Set: Proficiency Levels"));
    assert!(md.contains("**User:** REPO_KEY"));
    assert!(md.contains("## 20 \u{2014} Pasting newlines is sanitized"));
    assert!(!fx.exists("suites/_generated/index.json.tcm-export-tmp"));
}

#[test]
fn several_cases_land_in_one_feature_file_with_unique_names() {
    let fx = Fx::new();
    fx.good(30, "Same title");
    fx.good(31, "Same title");
    let r = export(&fx, &[30, 31], &docs(&[(30, "Same title"), (31, "Same title")])).unwrap();
    assert_eq!(r.cases, vec![(30, "same-title.spec.ts".to_string()), (31, "same-title-2.spec.ts".to_string())]);
    let md = fx.read_clone(MD_REL);
    assert!(md.contains("## 30 \u{2014} Same title") && md.contains("## 31 \u{2014} Same title"));
    assert_eq!(md.matches("**User:**").count(), 1);
}

#[test]
fn reexport_reuses_the_file_and_replaces_the_section() {
    let fx = Fx::new();
    fx.good(40, "First title");
    export(&fx, &[40], &docs(&[(40, "First title")])).unwrap();
    let mut d = docs(&[(40, "First title")]);
    d.get_mut(&40).unwrap().steps = vec![("Brand new action".into(), "x".into())];
    let r = export(&fx, &[40], &d).unwrap();
    assert_eq!(r.cases, vec![(40, "first-title.spec.ts".to_string())]);
    let md = fx.read_clone(MD_REL);
    assert_eq!(md.matches("## 40 \u{2014}").count(), 1);
    assert!(md.contains("Brand new action") && !md.contains("Click go"));
    assert_eq!(fx.read_clone("suites/_generated/index.json").matches("\"40\"").count(), 1);
    assert!(!fx.exists("suites/_generated/first-title-2.spec.ts"));
}

#[test]
fn other_sections_and_index_entries_are_untouched() {
    let fx = Fx::new();
    let existing =
        "# Test Case Set: Proficiency Levels\n\n**User:** SOMEONE_ELSE\n\n## 7 \u{2014} Hand written\n\n**Assertion floor:** 3\n\nbody\n\n";
    write(fx.clone.path().join(MD_REL), existing);
    fx.good(50, "Fifty");
    export(&fx, &[50], &docs(&[(50, "Fifty")])).unwrap();
    let md = fx.read_clone(MD_REL);
    assert!(md.starts_with(existing), "{md}");
    assert!(md.contains("**User:** SOMEONE_ELSE") && !md.contains("**User:** REPO_KEY"));
    assert!(md.contains("## 50 \u{2014} Fifty"));
    assert!(fx.read_clone("suites/_generated/index.json").starts_with("{\n  \"1\": \"old.spec.ts\",\n"));
    assert_eq!(fx.read_clone("suites/_generated/old.spec.ts"), "// old\n");
}

#[test]
fn missing_navigation_is_reported_not_written() {
    let fx = Fx::new();
    let nav_path = fx.clone.path().join("src/navigation.json");
    write(nav_path.clone(), "{ \"entries\": { \"admin/users\": {} } }");
    let before = fs::read(&nav_path).unwrap();
    fx.good(60, "Sixty");
    fx.good(61, "Sixty one");
    let r = export(&fx, &[60, 61], &docs(&[(60, "Sixty"), (61, "Sixty one")])).unwrap();
    assert_eq!(r.missing_navigation, vec!["performance/proficiency-levels"]);
    assert_eq!(fs::read(&nav_path).unwrap(), before);
}

#[test]
fn users_json_is_never_written() {
    let fx = Fx::new();
    let users = fx.clone.path().join("src/users/users.json");
    let before = fs::read(&users).unwrap();
    fx.good(70, "Seventy");
    export(&fx, &[70], &docs(&[(70, "Seventy")])).unwrap();
    assert_eq!(fs::read(&users).unwrap(), before);
}

#[test]
fn an_unexportable_case_refuses_the_whole_export() {
    let fx = Fx::new();
    fx.good(80, "Eighty");
    let before = fx.read_clone("suites/_generated/index.json");
    let e = export(&fx, &[80, 81], &docs(&[(80, "Eighty"), (81, "x")])).unwrap_err();
    assert!(e.contains("81"), "{e}");
    assert_eq!(fx.read_clone("suites/_generated/index.json"), before);
    assert!(!fx.exists("suites/_generated/eighty.spec.ts"));
    assert!(!fx.exists("suites/sl"));
}

fn stray_temps(p: &Path, out: &mut Vec<String>) {
    for e in fs::read_dir(p).unwrap().flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n.ends_with(".tcm-export-tmp") {
            out.push(n);
        }
        if e.path().is_dir() {
            stray_temps(&e.path(), out);
        }
    }
}

#[test]
fn a_failed_write_changes_nothing() {
    let fx = Fx::new();
    fx.good(90, "Ninety");
    // The test-case file's target is a directory: its rename must fail.
    fs::create_dir_all(fx.clone.path().join(MD_REL)).unwrap();
    let before = fx.read_clone("suites/_generated/index.json");
    assert!(export(&fx, &[90], &docs(&[(90, "Ninety")])).is_err());
    assert!(!fx.exists("suites/_generated/ninety.spec.ts"));
    assert_eq!(fx.read_clone("suites/_generated/index.json"), before);
    let mut stray = vec![];
    stray_temps(fx.clone.path(), &mut stray);
    assert!(stray.is_empty(), "{stray:?}");
}

#[test]
fn directories_created_for_a_failed_write_are_removed() {
    let fx = Fx::new();
    fx.good(91, "Ninety one");
    // The raw spec's temp file cannot be created (a directory sits at its
    // path), after the test-case file's directories and temp were made.
    fs::create_dir_all(fx.clone.path().join("suites/_generated/ninety-one.spec.ts.tcm-export-tmp")).unwrap();
    assert!(export(&fx, &[91], &docs(&[(91, "Ninety one")])).is_err());
    assert!(!fx.exists("suites/sl"), "created dirs left behind");
}

fn preview_of(fx: &Fx, id: i32) -> v2_lib::pw_export::export::PreviewCase {
    preview_with(fx.root.path(), ORG, PROJECT, &[id], &fx.clone_path(), &fx.modules.borrow()).unwrap().cases.remove(0)
}

#[test]
fn a_return_to_area_name_resolves_like_auto_run_in_preview_and_write() {
    let fx = Fx::new();
    fx.script(
        100,
        "Hundred",
        "admin",
        "Definition Wizard",
        json!([{ "kind": "return_to_area", "area": "  definition   wizard " }]),
    );
    fx.run("r100", "5", 100, "Passed");
    let pc = preview_of(&fx, 100);
    // Only an exact-after-normalisation match may pass; whichever way
    // find_area rules, the preview and the write must agree.
    let wrote = export(&fx, &[100], &docs(&[(100, "Hundred")]));
    assert_eq!(pc.exportable, wrote.is_ok(), "{:?} vs {:?}", pc.reason, wrote.as_ref().err());
    fx.script(
        101,
        "Hundred one",
        "admin",
        "Definition Wizard",
        json!([{ "kind": "return_to_area", "area": "DEFINITION WIZARD" }]),
    );
    fx.run("r101", "5", 101, "Passed");
    let pc = preview_of(&fx, 101);
    assert!(pc.exportable, "{:?}", pc.reason);
    assert!(export(&fx, &[101], &docs(&[(101, "Hundred one")])).is_ok());
    fx.script(102, "x", "admin", "Definition Wizard", json!([{ "kind": "return_to_area", "area": "Nope" }]));
    fx.run("r102", "5", 102, "Passed");
    assert!(preview_of(&fx, 102).reason.unwrap().contains("Nope"));
}

#[test]
fn an_untranslatable_sign_in_step_shows_in_the_preview() {
    let fx = Fx::new();
    let mut rc = recipe::builtin_recipe();
    rc.start_url = "https://app.example/login".into();
    rc.after_sign_in = serde_json::from_value(json!([
        { "kind": "drag", "from": "#card", "to": "#lane", "position": "before" }
    ]))
    .unwrap();
    recipe::save_recipe(fx.root.path(), ORG, PROJECT, &rc).unwrap();
    fx.good(110, "One ten");
    let pc = preview_of(&fx, 110);
    assert!(!pc.exportable && pc.reason.is_some(), "{:?}", pc);
    assert!(export(&fx, &[110], &docs(&[(110, "One ten")])).is_err());
}

#[test]
fn an_index_entry_that_leaves_the_folder_is_refused() {
    let fx = Fx::new();
    write(
        fx.clone.path().join("suites/_generated/index.json"),
        "{
  \"123\": \"../../evil.spec.ts\"
}
",
    );
    fx.good(123, "One two three");
    let pc = preview_of(&fx, 123);
    assert!(!pc.exportable && pc.reason.unwrap().contains("../../evil.spec.ts"));
    assert!(export(&fx, &[123], &docs(&[(123, "One two three")])).is_err());
    assert!(!fx.clone.path().join("evil.spec.ts").exists());
    assert!(!fx.clone.path().parent().unwrap().join("evil.spec.ts").exists());
    assert!(!fx.exists("suites/sl"));
}

#[test]
fn two_cases_resolving_to_one_file_are_refused_and_fresh_names_avoid_the_index() {
    let fx = Fx::new();
    write(
        fx.clone.path().join("suites/_generated/index.json"),
        "{
  \"130\": \"shared.spec.ts\",
  \"131\": \"shared.spec.ts\",
  \"9\": \"fresh.spec.ts\"
}
",
    );
    fx.good(130, "A");
    fx.good(131, "B");
    let e = export(&fx, &[130, 131], &docs(&[(130, "A"), (131, "B")])).unwrap_err();
    assert!(e.contains("130") && e.contains("131"), "{e}");
    assert!(!fx.exists("suites/sl"));
    // "fresh" is only in the index (no file on disk): a new case must not take it.
    fx.good(132, "Fresh");
    let r = export(&fx, &[132], &docs(&[(132, "Fresh")])).unwrap();
    assert_eq!(r.cases, vec![(132, "fresh-2.spec.ts".to_string())]);
}

#[test]
fn an_unreadable_accounts_file_is_an_error_not_a_clone_problem() {
    let fx = Fx::new();
    let env_id = v2_lib::environments::active_id(fx.root.path()).unwrap();
    write(v2_lib::autorun::accounts::accounts_path_for(fx.root.path(), &env_id), "not json");
    let e = preview_with(fx.root.path(), ORG, PROJECT, &[1], &fx.clone_path(), &BTreeMap::new());
    assert!(e.is_err());
}

fn spec_of(fx: &Fx, r: &ExportResult, id: i32) -> String {
    let file = &r.cases.iter().find(|(i, _)| *i == id).unwrap().1;
    fx.read_clone(&format!("suites/_generated/{file}"))
}

#[test]
fn a_script_with_no_area_goes_where_auto_run_takes_it_by_the_cases_module() {
    let fx = Fx::new();
    // Named like an area: that area, as an unattended run picks it.
    fx.click_script(140, "One forty", "admin", "");
    fx.run("r140", "5", 140, "Passed");
    fx.modules.borrow_mut().insert(140, " definition wizard ".into());
    let pc = preview_of(&fx, 140);
    assert!(pc.exportable, "{:?}", pc.reason);
    let r = export(&fx, &[140], &docs(&[(140, "One forty")])).unwrap();
    assert!(spec_of(&fx, &r, 140).contains("cur.locator('a.dw')"));

    // A Module with several areas and none named like it: Auto Test's own refusal.
    fx.click_script(141, "One forty one", "admin", "");
    fx.run("r141", "5", 141, "Passed");
    fx.modules.borrow_mut().insert(141, "Performance".into());
    let want = v2_lib::autorun::nav::route_for(
        &v2_lib::autorun::nav::load_nav(fx.root.path(), ORG, PROJECT).unwrap(),
        None,
        Some("Performance"),
        Some("admin"),
    )
    .unwrap_err();
    assert_eq!(preview_of(&fx, 141).reason.as_deref(), Some(want.as_str()));
    assert!(export(&fx, &[141], &docs(&[(141, "One forty one")])).unwrap_err().contains(&want));

    // No Module at all.
    fx.click_script(142, "One forty two", "admin", "");
    fx.run("r142", "5", 142, "Passed");
    assert_eq!(preview_of(&fx, 142).reason.as_deref(), Some(v2_lib::autorun::nav::NO_MODULE));
}

#[test]
fn a_project_with_no_areas_exports_with_no_menu_clicks_placed_by_module() {
    let fx = Fx::new();
    write(nav::nav_path(fx.root.path(), ORG, PROJECT), &json!({ "modules": [] }).to_string());
    fx.click_script(150, "One fifty", "admin", "");
    fx.run("r150", "5", 150, "Passed");
    fx.modules.borrow_mut().insert(150, "Performance".into());

    // The Module is what the dialog places, and it is not placed yet.
    let p = preview_with(fx.root.path(), ORG, PROJECT, &[150], &fx.clone_path(), &fx.modules.borrow()).unwrap();
    assert_eq!(p.areas, vec!["Performance".to_string()]);
    assert!(p.cases[0].reason.as_deref().unwrap_or("").contains("\"Performance\" is not placed"), "{:?}", p.cases[0]);

    let mut map = v2_lib::pw_export::mapping::load(fx.root.path(), ORG, PROJECT).unwrap();
    map.areas.insert("Performance".into(), placement().into());
    save(fx.root.path(), ORG, PROJECT, &map).unwrap();
    let pc = preview_of(&fx, 150);
    assert!(pc.exportable, "{:?}", pc.reason);
    let r = export(&fx, &[150], &docs(&[(150, "One fifty")])).unwrap();
    let spec = spec_of(&fx, &r, 150);
    // Home, the recipe's steps, then straight into step 1: no area clicks.
    assert!(!spec.contains("a.dw") && !spec.contains("a.up"), "{spec}");
    assert!(spec.contains("await cur.locator('#go').first().click();"), "{spec}");

    // A bare return_to_area has nowhere to go - as in Auto Test.
    fx.script(151, "One fifty one", "admin", "", json!([{ "kind": "return_to_area" }]));
    fx.run("r151", "5", 151, "Passed");
    fx.modules.borrow_mut().insert(151, "Performance".into());
    assert_eq!(preview_of(&fx, 151).reason.as_deref(), Some(v2_lib::autorun::runner::NO_AREA_IN_RUN));

    // No Module and no areas: nothing says where it goes.
    fx.click_script(152, "One fifty two", "admin", "");
    fx.run("r152", "5", 152, "Passed");
    let why = preview_of(&fx, 152).reason.unwrap();
    assert!(why.contains("no areas recorded") && why.contains("Module"), "{why}");
}

#[test]
fn an_area_not_placed_yet_comes_with_a_suggestion_from_its_name() {
    let fx = Fx::new();
    fx.good(160, "One sixty");
    // The only case starts in "Definition Wizard", which is placed: no guess,
    // not even for the project's other, unplaced area.
    let p = preview_with(fx.root.path(), ORG, PROJECT, &[160], &fx.clone_path(), &fx.modules.borrow()).unwrap();
    assert!(p.suggested.is_empty(), "{:?}", p.suggested);
    assert!(p.areas.contains(&"Unplaced".to_string()));
    // A case that starts in "Unplaced" - here by its Module, as Auto Test picks
    // it for a script with no area - brings the guess.
    fx.click_script(161, "One sixty one", "admin", "");
    fx.run("r161", "5", 161, "Passed");
    fx.modules.borrow_mut().insert(161, "unplaced".into());
    // No feature of that name in the clone: no guess.
    let p = preview_with(fx.root.path(), ORG, PROJECT, &[160, 161], &fx.clone_path(), &fx.modules.borrow()).unwrap();
    assert!(p.suggested.is_empty(), "{:?}", p.suggested);
    write(fx.clone.path().join("suites/sl/admin/performance/unplaced/specs/a.spec.ts"), "");
    let p = preview_with(fx.root.path(), ORG, PROJECT, &[160, 161], &fx.clone_path(), &fx.modules.borrow()).unwrap();
    assert_eq!(p.suggested.len(), 1, "{:?}", p.suggested);
    assert_eq!(
        p.suggested.get("Unplaced"),
        Some(&Placement { path: "sl/admin/performance/unplaced".into() })
    );
    // A guess is never saved by the preview.
    let saved = v2_lib::pw_export::mapping::load(fx.root.path(), ORG, PROJECT).unwrap();
    assert!(!saved.areas.contains_key("Unplaced"));
}

#[test]
fn the_seed_spec_is_never_a_raw_specs_name() {
    let fx = Fx::new();
    // A title that kebabs to "seed" takes the next free name instead.
    fx.good(170, "Seed");
    let r = export(&fx, &[170], &docs(&[(170, "Seed")])).unwrap();
    assert_eq!(r.cases, vec![(170, "seed-2.spec.ts".to_string())]);
    assert_eq!(r.user_keys, vec![(170, "REPO_KEY".to_string())]);
    assert!(!fx.exists("suites/_generated/seed.spec.ts"));
    // An index entry that points at it, in any case, refuses the case.
    write(fx.clone.path().join("suites/_generated/index.json"), "{\n  \"171\": \"Seed.Spec.ts\"\n}\n");
    fx.good(171, "One seventy one");
    let pc = preview_of(&fx, 171);
    assert!(!pc.exportable && pc.reason.as_deref().unwrap_or("").contains("seed spec"), "{:?}", pc.reason);
    assert!(export(&fx, &[171], &docs(&[(171, "One seventy one")])).is_err());
    assert!(!fx.exists("suites/_generated/Seed.Spec.ts"));
}

#[test]
fn a_component_is_exported_as_the_actions_it_runs() {
    let fx = Fx::new();
    let c: v2_lib::autorun::components::Component = serde_json::from_value(json!({
        "name": "Open the cycle", "description": "", "inputs": [],
        "actions": [{ "kind": "click", "selector": { "css": "#open-cycle" } }]
    }))
    .unwrap();
    v2_lib::autorun::components::put(fx.root.path(), ORG, PROJECT, c).unwrap();
    fx.script(120, "Uses a component", "admin", "Definition Wizard", json!([{ "kind": "use_component", "component": "Open the cycle" }]));
    fx.run("r120", "5", 120, "Passed");
    assert!(preview_of(&fx, 120).exportable);
    let r = export(&fx, &[120], &docs(&[(120, "Uses a component")])).unwrap();
    let spec = spec_of(&fx, &r, 120);
    assert!(spec.contains("#open-cycle"), "{spec}");
    assert!(!spec.contains("use_component"), "{spec}");

    fx.script(121, "Uses a missing one", "admin", "Definition Wizard", json!([{ "kind": "use_component", "component": "Gone" }]));
    fx.run("r121", "5", 121, "Passed");
    let pc = preview_of(&fx, 121);
    assert!(!pc.exportable);
    assert!(pc.reason.unwrap().starts_with("step 1:"));
}

#[test]
fn the_preview_says_which_cases_have_a_script() {
    let fx = Fx::new();
    fx.good(120, "One twenty");
    assert!(preview_of(&fx, 120).has_script);
    // No script on this machine: listed, but marked so the dialog can leave it out.
    let none = preview_of(&fx, 121);
    assert!(!none.has_script);
    assert!(!none.exportable);
}

/// A run saved with the account each case ran as.
fn run_as(fx: &Fx, run_id: &str, started: &str, case: i32, verdict: &str, account: Option<&str>) {
    let run: LocalRun = serde_json::from_value(json!({
        "id": run_id, "pbi_id": 1, "started_at": started,
        "cases": [{ "case_id": case, "title": "t", "verdict": verdict, "note": "", "steps": [], "account": account }]
    }))
    .unwrap();
    store::save_run(fx.root.path(), &run).unwrap();
}

/// A script with no Runs as has only ever run under the account chosen when
/// its run started; the export takes the account its newest passing run
/// used, so the case is exportable and mapped like any other.
#[test]
fn a_script_with_no_runs_as_takes_its_passing_runs_account() {
    let fx = Fx::new();
    fx.click_script(130, "No runs as", "", "Definition Wizard");
    run_as(&fx, "r130", "5", 130, "Passed", Some("admin"));
    let pc = preview_of(&fx, 130);
    assert!(pc.exportable, "{:?}", pc.reason);
    assert_eq!(pc.user_key.as_deref(), Some("REPO_KEY"));
}

#[test]
fn the_scripts_own_runs_as_wins_over_the_runs() {
    let fx = Fx::new();
    fx.click_script(131, "Own runs as", "other", "Definition Wizard");
    run_as(&fx, "r131", "5", 131, "Passed", Some("admin"));
    // "other" maps to a key the clone does not have: refused for that, not
    // exported as "admin".
    let pc = preview_of(&fx, 131);
    assert!(!pc.exportable);
    assert_ne!(pc.user_key.as_deref(), Some("REPO_KEY"));
}

#[test]
fn no_runs_as_and_no_account_on_the_run_is_still_refused() {
    let fx = Fx::new();
    fx.click_script(132, "Nobody", "", "Definition Wizard");
    run_as(&fx, "r132", "5", 132, "Passed", None);
    let pc = preview_of(&fx, 132);
    assert!(!pc.exportable);
    assert!(pc.reason.unwrap_or_default().contains("Runs as"));
}

const GROUPED: &str = "suites/sl/admin/performance/definition-wizard/competencies/test-cases/competencies.md";

fn place_grouped(fx: &Fx) {
    let mut map = v2_lib::pw_export::mapping::load(fx.root.path(), ORG, PROJECT).unwrap();
    map.areas.insert(
        "Definition Wizard".into(),
        Placement { path: "sl/admin/performance/definition-wizard/competencies".into() }.into(),
    );
    save(fx.root.path(), ORG, PROJECT, &map).unwrap();
}

#[test]
fn a_case_placed_in_a_grouped_feature_goes_to_its_folder() {
    let fx = Fx::new();
    place_grouped(&fx);
    let nav = fx.clone.path().join("src/navigation.json");
    fs::write(&nav, "{ \"entries\": { \"definition-wizard/competencies\": {} } }").unwrap();
    fx.good(70, "Grouped case");
    let r = export(&fx, &[70], &docs(&[(70, "Grouped case")])).unwrap();
    assert!(r.files.contains(&GROUPED.to_string()), "{:?}", r.files);
    assert!(r.missing_navigation.is_empty(), "{:?}", r.missing_navigation);
    let md = fx.read_clone(GROUPED);
    assert!(md.contains("## 70 \u{2014} Grouped case"));
    assert!(md.contains("**Folder:** sl/admin/performance/definition-wizard/competencies"), "{md}");
    assert!(md.contains("**Navigation:** captured in src/navigation.json."));
    assert!(!fx.exists("suites/sl/admin/performance/competencies"));
}

const OWN: &str = "suites/sl/admin/performance/definition-wizard/DW-competencies/test-cases/DW-competencies.md";

#[test]
fn a_case_with_its_own_folder_goes_there_and_the_rest_of_its_area_does_not() {
    let fx = Fx::new();
    let mut map = v2_lib::pw_export::mapping::load(fx.root.path(), ORG, PROJECT).unwrap();
    map.cases.insert(81, Placement { path: "sl/admin/performance/definition-wizard/DW-competencies".into() });
    save(fx.root.path(), ORG, PROJECT, &map).unwrap();
    fx.good(80, "Area case");
    fx.good(81, "Own folder case");

    assert_eq!(preview_of(&fx, 81).seg.as_deref(), Some("sl/admin/performance/definition-wizard/DW-competencies"));
    assert_eq!(preview_of(&fx, 80).seg.as_deref(), Some("sl/admin/performance/proficiency-levels"));
    let r = export(&fx, &[80, 81], &docs(&[(80, "Area case"), (81, "Own folder case")])).unwrap();
    assert!(r.files.contains(&OWN.to_string()), "{:?}", r.files);
    assert!(r.files.contains(&MD_REL.to_string()), "{:?}", r.files);
    assert!(fx.read_clone(OWN).contains("## 81 "));
    assert!(!fx.read_clone(OWN).contains("## 80 "));
    assert!(fx.read_clone(MD_REL).contains("## 80 "));

    // A case's own folder is used even when its area is not placed at all,
    // and one that is not valid says so for the case.
    fx.click_script(82, "Unplaced area", "admin", "Unplaced");
    fx.run("r82", "5", 82, "Passed");
    assert!(!preview_of(&fx, 82).exportable);
    map.cases.insert(82, Placement { path: "sl/admin/up".into() });
    map.cases.insert(80, Placement { path: "sl/_x".into() });
    save(fx.root.path(), ORG, PROJECT, &map).unwrap();
    assert!(preview_of(&fx, 82).exportable);
    let bad = preview_of(&fx, 80);
    assert!(!bad.exportable);
    assert!(bad.reason.unwrap_or_default().starts_with("this case's own folder is not valid"));
}

#[test]
fn a_grouped_feature_without_its_navigation_entry_is_reported() {
    let fx = Fx::new();
    place_grouped(&fx);
    fx.good(71, "Grouped case");
    let r = export(&fx, &[71], &docs(&[(71, "Grouped case")])).unwrap();
    assert_eq!(r.missing_navigation, vec!["definition-wizard/competencies"]);
}

#[test]
fn update_rewrites_a_grouped_file_in_place() {
    let fx = Fx::new();
    place_grouped(&fx);
    fx.good(72, "Grouped case");
    export(&fx, &[72], &docs(&[(72, "Grouped case")])).unwrap();
    let mut d = docs(&[(72, "Grouped case")]);
    d.get_mut(&72).unwrap().steps = vec![("Second pass".into(), "x".into())];
    export(&fx, &[72], &d).unwrap();
    let md = fx.read_clone(GROUPED);
    assert_eq!(md.matches("## 72 \u{2014}").count(), 1);
    assert!(md.contains("Second pass") && !md.contains("Click go"));
    assert!(!fx.exists("suites/sl/admin/performance/competencies/test-cases/competencies.md"));
}

const OLD_FOUR: &str = "suites/sl/admin/performance/proficiency-levels/test-cases/proficiency-levels.md";
const MOVED: &str = "suites/sl/admin/performance/definition-wizard/proficiency-levels/test-cases/proficiency-levels.md";

#[test]
fn an_update_after_the_repo_moved_the_feature_rewrites_it_where_it_is() {
    let fx = Fx::new();
    fx.good(80, "Moved case");
    export(&fx, &[80], &docs(&[(80, "Moved case")])).unwrap();
    // The repo moves the feature under a group; the saved placement stays old.
    let from = fx.clone.path().join("suites/sl/admin/performance/proficiency-levels");
    let to = fx.clone.path().join("suites/sl/admin/performance/definition-wizard/proficiency-levels");
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    fs::rename(&from, &to).unwrap();
    let mut d = docs(&[(80, "Moved case")]);
    d.get_mut(&80).unwrap().steps = vec![("Second pass".into(), "x".into())];
    let r = export(&fx, &[80], &d).unwrap();
    let md = fx.read_clone(MOVED);
    assert_eq!(md.matches("## 80 \u{2014}").count(), 1, "{md}");
    assert!(md.contains("Second pass") && !md.contains("Click go"), "{md}");
    assert!(!fx.exists("suites/sl/admin/performance/proficiency-levels"), "old folder re-created");
    assert!(!fx.exists(OLD_FOUR));
    assert!(r.files.contains(&MOVED.to_string()), "{:?}", r.files);
    assert!(!r.files.contains(&OLD_FOUR.to_string()), "{:?}", r.files);
}

#[test]
fn a_case_with_sections_in_two_test_case_files_is_refused_on_update() {
    let fx = Fx::new();
    fx.good(81, "Twice case");
    export(&fx, &[81], &docs(&[(81, "Twice case")])).unwrap();
    let a = fx.read_clone(OLD_FOUR);
    write(fx.clone.path().join(MOVED), &a);
    let e = export(&fx, &[81], &docs(&[(81, "Twice case")])).unwrap_err();
    assert!(e.starts_with("Case 81 has a section in more than one test-case file: "), "{e}");
    assert!(e.contains(OLD_FOUR) && e.contains(MOVED), "{e}");
}

fn only_case(fx: &Fx, id: i32) -> v2_lib::pw_export::export::PreviewCase {
    let p = preview_with(fx.root.path(), ORG, PROJECT, &[id], &fx.clone_path(), &fx.modules.borrow()).unwrap();
    p.cases.into_iter().find(|c| c.case_id == id).unwrap()
}

#[test]
fn a_case_with_a_setup_is_refused_and_says_it_stays_in_tcm() {
    let fx = Fx::new();
    fx.good(90, "Own draft");
    let mut s = store::load_script(fx.root.path(), 90).unwrap().unwrap();
    s.setup = Some(v2_lib::autorun::Setup { fixture: "f1".into() });
    store::save_script(fx.root.path(), &s).unwrap();
    let pc = only_case(&fx, 90);
    assert!(!pc.exportable);
    assert_eq!(
        pc.reason,
        Some("builds its own draft with TCM fixture `f1`; Playwright has no fixture mechanism - stays TCM-only".to_string())
    );
    let e = export(&fx, &[90], &docs(&[(90, "Own draft")])).unwrap_err();
    assert!(e.contains("stays TCM-only") && e.ends_with("Nothing was written."), "{e}");
}

#[test]
fn a_shared_draft_value_is_written_into_the_spec() {
    let fx = Fx::new();
    fx.shared_draft("f2", Some("Shared FY26 Draft"));
    fx.fill_case(91, "Uses a shared draft", "{{fixture.f2.name}}");
    let pc = only_case(&fx, 91);
    assert!(pc.exportable, "{:?}", pc.reason);
    let r = export(&fx, &[91], &docs(&[(91, "Uses a shared draft")])).unwrap();
    let spec = fx.read_clone(&format!("suites/_generated/{}", r.cases[0].1));
    assert!(spec.contains("Shared FY26 Draft"), "{spec}");
    assert!(!spec.contains("{{"), "{spec}");
    // What is saved in Auto Test is untouched: it still holds the placeholder.
    let saved = store::load_script(fx.root.path(), 91).unwrap().unwrap();
    assert!(serde_json::to_string(&saved.steps).unwrap().contains("{{fixture.f2.name}}"));
}

#[test]
fn a_shared_draft_with_no_current_output_is_refused() {
    let fx = Fx::new();
    fx.shared_draft("f2", None);
    fx.fill_case(92, "Draft not built", "{{fixture.f2.name}}");
    let pc = only_case(&fx, 92);
    assert!(!pc.exportable);
    assert!(pc.reason.clone().unwrap_or_default().contains("f2"), "{:?}", pc.reason);
    assert!(export(&fx, &[92], &docs(&[(92, "Draft not built")])).is_err());
    assert!(!fx.read_clone("suites/_generated/index.json").contains("\"92\""));
}

#[test]
fn a_leftover_placeholder_is_refused_never_written() {
    let fx = Fx::new();
    fx.fill_case(93, "Odd placeholder", "{{something.x}}");
    let pc = only_case(&fx, 93);
    assert!(!pc.exportable);
    assert!(pc.reason.clone().unwrap_or_default().contains("{{something.x}}"), "{:?}", pc.reason);
    let before = fx.read_clone("suites/_generated/index.json");
    let e = export(&fx, &[93], &docs(&[(93, "Odd placeholder")])).unwrap_err();
    assert!(e.contains("{{something.x}}") && e.ends_with("Nothing was written."), "{e}");
    assert_eq!(fx.read_clone("suites/_generated/index.json"), before);
    assert!(!fx.exists(MD_REL));
}

#[test]
fn the_section_hands_over_what_tcm_knows() {
    let fx = Fx::new();
    fx.shared_draft("f2", Some("Shared FY26 Draft"));
    fx.fill_case(94, "Look-only on a shared draft", "{{fixture.f2.name}}");
    let mut s = store::load_script(fx.root.path(), 94).unwrap().unwrap();
    s.no_save = true;
    store::save_script(fx.root.path(), &s).unwrap();
    export(&fx, &[94], &docs(&[(94, "Look-only on a shared draft")])).unwrap();
    let md = fx.read_clone(MD_REL);
    assert!(md.contains("**From TCM:**\n\n- Look-only: must not save anything.\n\n### Preconditions\n"), "{md}");
    assert!(
        md.contains("| 1 | pre |\n| 2 | shared draft \"Draft f2\", rebuilt by TCM fixture `f2` (from TCM) |\n"),
        "{md}"
    );
}

const BASELINE_REL: &str = "docs/tcm-protected-baseline.md";

fn protect(fx: &Fx, list: &[(nav::ProtectedKind, &str)]) {
    let records: Vec<nav::ProtectedRecord> =
        list.iter().map(|(kind, name)| nav::ProtectedRecord { kind: *kind, name: name.to_string() }).collect();
    nav::set_protected(fx.root.path(), ORG, PROJECT, &records).unwrap();
}

#[test]
fn an_export_writes_the_baseline_doc_and_each_case_points_at_it() {
    use nav::ProtectedKind::*;
    let fx = Fx::new();
    fx.good(95, "Looks at a goal group");
    protect(&fx, &[(Cycle, "FY2026 (published)"), (GoalGroup, "Customer Focus"), (GoalGroup, "Operational Excellence")]);
    let r = export(&fx, &[95], &docs(&[(95, "Looks at a goal group")])).unwrap();
    assert_eq!(
        fx.read_clone(BASELINE_REL),
        "# Protected baseline (from TCM)\n\nTests must never edit or delete these records. \
         TCM rewrites this file on every Update.\n\n\
         ## Goal group\n\n- Customer Focus\n- Operational Excellence\n\n\
         ## Cycle\n\n- FY2026 (published)\n"
    );
    // Written before index.json, so the index is still the last file.
    let at = |rel: &str| r.files.iter().position(|f| f == rel).unwrap();
    assert!(at(BASELINE_REL) < at("suites/_generated/index.json"), "{:?}", r.files);
    let md = fx.read_clone(MD_REL);
    assert!(
        md.contains("**From TCM:**\n\n- must never touch the protected records in docs/tcm-protected-baseline.md\n"),
        "{md}"
    );
    // Rewritten whole on the next export.
    protect(&fx, &[(RatingMethod, "5-Point Scale")]);
    export(&fx, &[95], &docs(&[(95, "Looks at a goal group")])).unwrap();
    assert!(fx.read_clone(BASELINE_REL).ends_with("## Rating method\n\n- 5-Point Scale\n"));
    assert!(!fx.read_clone(BASELINE_REL).contains("Customer Focus"));
}

#[test]
fn an_empty_baseline_writes_nothing() {
    let fx = Fx::new();
    fx.good(96, "No baseline here");
    let r = export(&fx, &[96], &docs(&[(96, "No baseline here")])).unwrap();
    assert!(!fx.exists(BASELINE_REL) && !r.files.iter().any(|f| f == BASELINE_REL), "{:?}", r.files);
    assert!(!fx.read_clone(MD_REL).contains("protected records"));
    // A file from an earlier export is left as it is, never deleted.
    write(fx.clone.path().join(BASELINE_REL), "from before\n");
    export(&fx, &[96], &docs(&[(96, "No baseline here")])).unwrap();
    assert_eq!(fx.read_clone(BASELINE_REL), "from before\n");
}

const QUIRKS_REL: &str = "docs/app-quirks.md";
const REPO_QUIRKS: &str = "# Known application quirks\n\nIntro.\n\n---\n\n### The repo's own\n\n**Class:** app quirk\n";

pub(crate) fn file_quirk(fx: &Fx, id: &str, text: &str, cases: &[i32]) {
    let mut q = Quirk::new(text, "assistant", "autorun", 1_760_000_000_000);
    q.id = id.into();
    q.sources = cases.iter().map(|c| QuirkSource { case_id: *c, steps: vec![1], class: None }).collect();
    save_quirks(fx.root.path(), ORG, PROJECT, &[q]).unwrap();
}

#[test]
fn an_export_with_a_quirk_updates_app_quirks_in_the_same_commit() {
    let fx = Fx::new();
    fx.good(97, "Needs a quirk");
    write(fx.clone.path().join(QUIRKS_REL), REPO_QUIRKS);
    file_quirk(&fx, "qabc123", "The grid pages after fifty rows. Scroll to load the rest.", &[97]);
    let r = export(&fx, &[97], &docs(&[(97, "Needs a quirk")])).unwrap();
    let at = |rel: &str| r.files.iter().position(|f| f == rel).unwrap();
    assert!(at(QUIRKS_REL) < at("suites/_generated/index.json"), "{:?}", r.files);
    let quirks = fx.read_clone(QUIRKS_REL);
    assert!(quirks.starts_with(REPO_QUIRKS), "{quirks}");
    assert!(quirks.contains("### The grid pages after fifty rows\n<!-- tcm:qabc123 -->\n"), "{quirks}");
    assert!(quirks.contains("**Established live:** 2025-10-09"), "{quirks}");
    // Again, unchanged: the file is not rewritten (nothing new to say).
    let r = export(&fx, &[97], &docs(&[(97, "Needs a quirk")])).unwrap();
    assert!(!r.files.iter().any(|f| f == QUIRKS_REL), "{:?}", r.files);
    assert_eq!(fx.read_clone(QUIRKS_REL), quirks);
}

/// A recipe signed in some other way than the built-in's, which therefore
/// gets none of the built-in's pop-ups or loading indicators.
fn another_application(rc: &mut recipe::SignInRecipe) {
    rc.signed_in = serde_json::from_value(json!({ "css": "#user-menu" })).unwrap();
}

/// A sign-in saved before the built-in's rules existed runs with them, so an
/// export hands them over too - and the saved file stays as it was.
#[test]
fn a_recipe_with_no_lists_of_the_built_ins_application_exports_the_built_ins() {
    let fx = Fx::new();
    fx.good(97, "Old sign-in");
    let mut rc = recipe::load_recipe(fx.root.path(), ORG, PROJECT).unwrap().unwrap();
    rc.close_when_shown.clear();
    rc.wait_while_shown.clear();
    recipe::save_recipe(fx.root.path(), ORG, PROJECT, &rc).unwrap();
    export(&fx, &[97], &docs(&[(97, "Old sign-in")])).unwrap();
    let quirks = fx.read_clone(QUIRKS_REL);
    for tag in ["popup:cookie banner", "popup:page load error", "loading:page loader", "loading:floor plan busy overlay"] {
        assert!(quirks.contains(&format!("<!-- tcm:{tag} -->")), "{tag}: {quirks}");
    }
    assert_eq!(recipe::load_recipe(fx.root.path(), ORG, PROJECT).unwrap().unwrap(), rc);
}

#[test]
fn an_export_without_quirks_or_popups_leaves_app_quirks_alone() {
    let fx = Fx::new();
    fx.good(98, "No quirks");
    // A recipe with no pop-up and no loading indicator of its own.
    let mut rc = recipe::load_recipe(fx.root.path(), ORG, PROJECT).unwrap().unwrap();
    rc.close_when_shown.clear();
    rc.wait_while_shown.clear();
    another_application(&mut rc);
    recipe::save_recipe(fx.root.path(), ORG, PROJECT, &rc).unwrap();
    file_quirk(&fx, "qabc123", "Belongs to another case.", &[12345]);
    let r = export(&fx, &[98], &docs(&[(98, "No quirks")])).unwrap();
    assert!(!r.files.iter().any(|f| f == QUIRKS_REL) && !fx.exists(QUIRKS_REL), "{:?}", r.files);
    write(fx.clone.path().join(QUIRKS_REL), REPO_QUIRKS);
    export(&fx, &[98], &docs(&[(98, "No quirks")])).unwrap();
    assert_eq!(fx.read_clone(QUIRKS_REL), REPO_QUIRKS);
}

#[test]
fn the_recipes_popups_reach_app_quirks_even_with_no_quirk() {
    let fx = Fx::new();
    fx.good(99, "Pop-up case");
    let mut rc = recipe::load_recipe(fx.root.path(), ORG, PROJECT).unwrap().unwrap();
    rc.close_when_shown = serde_json::from_value(json!([
        { "name": "cookie banner", "shown": { "css": "#cb" }, "close": { "css": "#cbx" } }
    ]))
    .unwrap();
    recipe::save_recipe(fx.root.path(), ORG, PROJECT, &rc).unwrap();
    export(&fx, &[99], &docs(&[(99, "Pop-up case")])).unwrap();
    let quirks = fx.read_clone(QUIRKS_REL);
    assert!(quirks.contains("### cookie banner pops up and blocks the page\n<!-- tcm:popup:cookie banner -->\n"), "{quirks}");
    assert!(quirks.contains("close it with #cbx whenever #cb is visible"), "{quirks}");
}

#[test]
fn a_quirk_retired_in_tcm_leaves_the_repo_file_on_the_next_export() {
    let fx = Fx::new();
    fx.good(94, "Retires a quirk");
    let mut rc = recipe::load_recipe(fx.root.path(), ORG, PROJECT).unwrap().unwrap();
    rc.close_when_shown.clear();
    rc.wait_while_shown.clear();
    another_application(&mut rc);
    recipe::save_recipe(fx.root.path(), ORG, PROJECT, &rc).unwrap();
    write(fx.clone.path().join(QUIRKS_REL), REPO_QUIRKS);
    file_quirk(&fx, "qabc123", "The grid pages after fifty rows.", &[94]);
    export(&fx, &[94], &docs(&[(94, "Retires a quirk")])).unwrap();
    assert!(fx.read_clone(QUIRKS_REL).contains("<!-- tcm:qabc123 -->"));
    // Retired by a person in TCM.
    let mut q = v2_lib::autorun::quirks::load_quirks(fx.root.path(), ORG, PROJECT).unwrap().remove(0);
    q.status = "retired".into();
    save_quirks(fx.root.path(), ORG, PROJECT, &[q]).unwrap();
    let r = export(&fx, &[94], &docs(&[(94, "Retires a quirk")])).unwrap();
    assert!(r.files.iter().any(|f| f == QUIRKS_REL), "{:?}", r.files);
    assert_eq!(fx.read_clone(QUIRKS_REL), REPO_QUIRKS);
}

/// A passed case in the Definition Wizard whose one step clicks `button`,
/// with `extra` (marks, look-only) merged into the saved script.
fn marked_case(fx: &Fx, id: i32, title: &str, button: &str, extra: serde_json::Value) {
    fx.script(
        id,
        title,
        "admin",
        "Definition Wizard",
        json!([{ "kind": "click", "selector": { "role": "button", "name": button } }]),
    );
    fx.run(&format!("r{id}"), "5", id, "Passed");
    let mut v = serde_json::to_value(store::load_script(fx.root.path(), id).unwrap().unwrap()).unwrap();
    for (k, val) in extra.as_object().unwrap() {
        v[k] = val.clone();
    }
    store::save_script(fx.root.path(), &serde_json::from_value(v).unwrap()).unwrap();
}

/// The part of the md between the `## <id>` heading and the next one.
fn section_of<'a>(md: &'a str, id: i32) -> &'a str {
    let start = md.find(&format!("## {id} ")).unwrap();
    let rest = &md[start + 3..];
    &md[start..start + 3 + rest.find("\n## ").map_or(rest.len(), |p| p + 1)]
}

#[test]
fn two_cases_in_one_file_keep_their_own_facts() {
    let fx = Fx::new();
    // 101 looks only, and needs the cycle unchanged; 102 publishes it.
    marked_case(&fx, 101, "Looks at the cycle", "Open", json!({ "no_save": true, "needs_unchanged": ["cycle published"] }));
    marked_case(&fx, 102, "Publishes the cycle", "Publish", json!({ "changes": ["cycle published"] }));
    let d = docs(&[(101, "Looks at the cycle"), (102, "Publishes the cycle")]);
    export(&fx, &[101, 102], &d).unwrap();
    let md = fx.read_clone(MD_REL);
    let (look, publish) = (section_of(&md, 101), section_of(&md, 102));
    assert!(look.contains("Look-only: must not save anything.") && !look.contains("appears to publish"), "{look}");
    assert!(publish.contains("appears to publish") && !publish.contains("Look-only"), "{publish}");
    // The header's order block names both, right after the User line.
    let header = &md[..md.find("\n## 101 ").unwrap()];
    assert!(
        header.contains("<!-- assumed -->\n\n<!-- tcm:order -->\n**Order (from TCM):**\n\n"),
        "{header}"
    );
    for line in [
        "- run 101 before 102 (101 needs cycle published unchanged and 102 changes it)",
        "- run 102 alone and last: it publishes",
        "- suggested group: 101, 102 (run together, in this order)",
        "- Proposed for the repo owner: tag publishing cases @publishes and destructive ones @destructive",
    ] {
        assert!(header.contains(line), "{line}\n{header}");
    }
    // Again: the block is replaced, never added to.
    export(&fx, &[101, 102], &d).unwrap();
    let again = fx.read_clone(MD_REL);
    assert_eq!(again.matches("<!-- tcm:order -->").count(), 1, "{again}");
    assert_eq!(again, md);
}

#[test]
fn an_existing_file_gets_the_order_block_after_its_user_line() {
    let fx = Fx::new();
    marked_case(&fx, 103, "Looks", "Open", json!({ "needs_unchanged": ["rating scale"] }));
    marked_case(&fx, 104, "Changes", "Open", json!({ "changes": ["rating scale"] }));
    write(
        fx.clone.path().join(MD_REL),
        "# Test Case Set: Proficiency Levels\n\n**User:** REPO_KEY  <!-- from-tcm -->\n\nRepo notes.\n\n",
    );
    export(&fx, &[103, 104], &docs(&[(103, "Looks"), (104, "Changes")])).unwrap();
    let md = fx.read_clone(MD_REL);
    assert!(
        md.starts_with("# Test Case Set: Proficiency Levels\n\n**User:** REPO_KEY  <!-- assumed -->\n\n<!-- tcm:order -->\n"),
        "{md}"
    );
    assert!(md.contains("<!-- /tcm:order -->\n\nRepo notes.\n\n## 103 "), "{md}");
    // Exporting only one of them afterwards keeps what the other adds to the notes.
    export(&fx, &[103], &docs(&[(103, "Looks")])).unwrap();
    let md = fx.read_clone(MD_REL);
    assert_eq!(md.matches("<!-- tcm:order -->").count(), 1, "{md}");
    assert!(md.contains("- run 103 before 104 (103 needs rating scale unchanged and 104 changes it)\n"), "{md}");
    assert!(md.contains("- run 104 alone and last: it changes shared state (rating scale)\n"), "{md}");
    assert!(md.contains("Repo notes.\n\n## 103 "), "{md}");
    // A sibling whose script is gone is left out of the notes, not an error.
    store::delete_script(fx.root.path(), 104, 1).unwrap();
    export(&fx, &[103], &docs(&[(103, "Looks")])).unwrap();
    let md = fx.read_clone(MD_REL);
    assert!(!md.contains("tcm:order") && md.contains("## 104 "), "{md}");
}

#[test]
fn the_saved_order_of_the_pbi_reaches_the_notes() {
    let fx = Fx::new();
    fx.good(105, "First listed");
    fx.good(106, "Second listed");
    let d = docs(&[(105, "First listed"), (106, "Second listed")]);
    // No PBI, or a PBI with no saved order: two independent cases say nothing.
    export_from(&fx, &[105, 106], &d, None).unwrap();
    assert!(!fx.read_clone(MD_REL).contains("tcm:order"));
    export_from(&fx, &[105, 106], &d, Some(7)).unwrap();
    assert!(!fx.read_clone(MD_REL).contains("tcm:order"));
    store::save_order(fx.root.path(), 7, &[106, 99, 105]).unwrap();
    export_from(&fx, &[105, 106], &d, Some(7)).unwrap();
    let md = fx.read_clone(MD_REL);
    assert!(md.contains("- saved TCM order: 106, 105\n"), "{md}");
    assert!(!md.contains("99"), "{md}");
}

#[test]
fn no_order_block_for_independent_cases_in_an_export() {
    let fx = Fx::new();
    fx.good(107, "Alone");
    export(&fx, &[107], &docs(&[(107, "Alone")])).unwrap();
    assert!(!fx.read_clone(MD_REL).contains("tcm:order"));
}

/// Saves TCM component `name` (one click) in the project.
pub(crate) fn component(fx: &Fx, name: &str) {
    let c: v2_lib::autorun::components::Component = serde_json::from_value(json!({
        "name": name, "description": "", "inputs": [],
        "actions": [{ "kind": "click", "selector": { "css": "#in-component" } }]
    }))
    .unwrap();
    v2_lib::autorun::components::put(fx.root.path(), ORG, PROJECT, c).unwrap();
}

/// Maps TCM component `tcm` to the repo's common component `repo` (a blank
/// `repo` is kept as such: the map holds whatever was saved).
pub(crate) fn map_component(fx: &Fx, tcm: &str, repo: &str) {
    let mut map = v2_lib::pw_export::mapping::load(fx.root.path(), ORG, PROJECT).unwrap();
    map.components.insert(tcm.into(), repo.into());
    save(fx.root.path(), ORG, PROJECT, &map).unwrap();
}

/// A passing case whose one step uses the TCM components in `names`.
pub(crate) fn uses_components(fx: &Fx, id: i32, names: &[&str]) {
    let actions: Vec<_> = names.iter().map(|n| json!({ "kind": "use_component", "component": n })).collect();
    fx.script(id, "Uses components", "admin", "Definition Wizard", json!(actions));
    fx.run(&format!("r{id}"), "5", id, "Passed");
}

#[test]
fn a_mapped_component_writes_a_uses_line() {
    let fx = Fx::new();
    component(&fx, "Employee search");
    component(&fx, "Pick a date");
    component(&fx, "Unmapped one");
    map_component(&fx, "Employee search", "employee-search");
    map_component(&fx, "Pick a date", "employee-search"); // two TCM components, one repo component
    uses_components(&fx, 130, &["Employee search", "Pick a date", "Unmapped one", "Employee search"]);
    export(&fx, &[130], &docs(&[(130, "Uses components")])).unwrap();
    let md = fx.read_clone(MD_REL);
    let sec = section_of(&md, 130);
    // Once, right after Navigation and before anything else of TCM's.
    assert_eq!(sec.matches("**Uses:**").count(), 1, "{sec}");
    assert!(
        sec.contains("**Navigation:** captured in src/navigation.json.\n\n**Uses:** common-components/employee-search\n\n"),
        "{sec}"
    );
    assert!(md.contains("**User:** REPO_KEY  <!-- assumed -->\n"), "{md}");
    // A re-export keeps the line even when the component is unmapped now: TCM
    // cannot tell the lines it wrote from the repo's own.
    let mut map = v2_lib::pw_export::mapping::load(fx.root.path(), ORG, PROJECT).unwrap();
    map.components.clear();
    save(fx.root.path(), ORG, PROJECT, &map).unwrap();
    export(&fx, &[130], &docs(&[(130, "Uses components")])).unwrap();
    let kept = fx.read_clone(MD_REL);
    assert_eq!(section_of(&kept, 130).matches("**Uses:** common-components/employee-search\n").count(), 1, "{kept}");
}

#[test]
fn a_component_used_inside_a_when_visible_is_still_mapped() {
    let fx = Fx::new();
    component(&fx, "Employee search");
    map_component(&fx, "Employee search", "employee-search");
    fx.script(
        131,
        "Nested use",
        "admin",
        "Definition Wizard",
        json!([{ "kind": "when_visible", "selector": "#x", "then": [{ "kind": "use_component", "component": "Employee search" }] }]),
    );
    fx.run("r131", "5", 131, "Passed");
    export(&fx, &[131], &docs(&[(131, "Nested use")])).unwrap();
    assert!(section_of(&fx.read_clone(MD_REL), 131).contains("**Uses:** common-components/employee-search\n"));
}

#[test]
fn an_unmapped_component_writes_none() {
    let fx = Fx::new();
    component(&fx, "Employee search");
    uses_components(&fx, 132, &["Employee search"]);
    export(&fx, &[132], &docs(&[(132, "Uses components")])).unwrap();
    assert!(!fx.read_clone(MD_REL).contains("**Uses:**"));
    // A blank value, or a name that is no folder, is not a mapping either.
    for bad in ["", "  ", "../outside", "a\nb"] {
        map_component(&fx, "Employee search", bad);
        export(&fx, &[132], &docs(&[(132, "Uses components")])).unwrap();
        assert!(!fx.read_clone(MD_REL).contains("**Uses:**"), "{bad:?}");
    }
}

#[test]
fn the_preview_lists_the_components_used_and_the_repos_common_components() {
    let fx = Fx::new();
    component(&fx, "Employee search");
    component(&fx, "Pick a date");
    uses_components(&fx, 133, &["Pick a date", "Employee search", "Pick a date"]);
    fx.good(134, "Uses none");
    let c = fx.clone.path();
    write(c.join("suites/common-components/README.md"), "# Common\n");
    write(c.join("suites/common-components/employee-search/pages/employee-search.page.ts"), "");
    write(c.join("suites/common-components/date-picker/specs/date-picker.spec.ts"), "");
    write(c.join("suites/common-components/empty-folder/notes.txt"), "");
    write(c.join("suites/common-components/_hidden/pages/x.page.ts"), "");
    let p = preview_with(fx.root.path(), ORG, PROJECT, &[133, 134], &fx.clone_path(), &fx.modules.borrow()).unwrap();
    assert_eq!(p.components, vec!["Pick a date".to_string(), "Employee search".to_string()]);
    assert_eq!(p.common_components, vec!["date-picker".to_string(), "employee-search".to_string()]);
    // No clone, no list.
    let p = preview_with(fx.root.path(), ORG, PROJECT, &[133], "", &fx.modules.borrow()).unwrap();
    assert!(p.common_components.is_empty());
    assert_eq!(p.components.len(), 2);
}

// ---- warnings shown before writing (they never refuse a case) ----

/// A script whose steps are `steps` (each `[number, actions]`), passed twice.
fn warn_case(fx: &Fx, id: i32, steps: serde_json::Value, extra: serde_json::Value) {
    let mut v = json!({
        "case_id": id, "title": "Warned", "account": "admin", "area": "Definition Wizard", "steps": steps
    });
    for (k, val) in extra.as_object().unwrap() {
        v[k] = val.clone();
    }
    store::save_script(fx.root.path(), &serde_json::from_value::<CaseScript>(v).unwrap()).unwrap();
    fx.run(&format!("w{id}a"), "5", id, "Passed");
    fx.run(&format!("w{id}b"), "6", id, "Passed");
}

fn click_named(button: &str) -> serde_json::Value {
    json!({ "kind": "click", "selector": { "role": "button", "name": button } })
}

fn warnings_of(fx: &Fx, ids: &[i32], id: i32) -> Vec<String> {
    preview_with(fx.root.path(), ORG, PROJECT, ids, &fx.clone_path(), &fx.modules.borrow())
        .unwrap()
        .cases
        .into_iter()
        .find(|c| c.case_id == id)
        .unwrap()
        .warnings
}

#[test]
fn a_delete_that_picks_a_row_by_position_warns() {
    let fx = Fx::new();
    let pick = json!({ "kind": "click", "selector": { "role": "button", "name": "Delete", "nth": 0 } });
    warn_case(&fx, 200, json!([
        { "step_number": 1, "actions": [click_named("Delete")] },
        { "step_number": 2, "actions": [pick, click_named("Save")] }
    ]), json!({}));
    assert_eq!(warnings_of(&fx, &[200], 200), vec!["step 2 appears to delete a row it did not name".to_string()]);
    // A position on something that does not delete says nothing.
    let save = json!({ "kind": "click", "selector": { "role": "button", "name": "Save", "nth": 1 } });
    warn_case(&fx, 201, json!([{ "step_number": 1, "actions": [save] }]), json!({}));
    assert!(warnings_of(&fx, &[201], 201).is_empty());
}

#[test]
fn a_loop_with_no_protected_rows_warns_and_one_with_them_does_not() {
    let fx = Fx::new();
    let looped = |except: serde_json::Value| {
        json!([{ "step_number": 3, "actions": [{
            "kind": "repeat_while_visible", "selector": { "role": "row" }, "max": 5,
            "except": except, "then": [click_named("Remove")]
        }] }])
    };
    warn_case(&fx, 202, looped(json!([])), json!({}));
    assert_eq!(
        warnings_of(&fx, &[202], 202),
        vec!["step 3 appears to delete every matching row (no protected rows listed)".to_string()]
    );
    warn_case(&fx, 203, looped(json!(["Admin"])), json!({}));
    assert!(warnings_of(&fx, &[203], 203).is_empty());
}

#[test]
fn a_publish_warns_once_per_step() {
    let fx = Fx::new();
    warn_case(&fx, 204, json!([
        { "step_number": 1, "actions": [click_named("Publish")] },
        { "step_number": 4, "actions": [click_named("Save & Publish"), click_named("Publish all")] }
    ]), json!({}));
    assert_eq!(
        warnings_of(&fx, &[204], 204),
        vec![
            "step 1 appears to publish - irreversible".to_string(),
            "step 4 appears to publish - irreversible".to_string()
        ]
    );
}

#[test]
fn a_case_that_needs_what_another_listed_case_changes_says_so() {
    let fx = Fx::new();
    let open = json!([{ "step_number": 1, "actions": [click_named("Open")] }]);
    warn_case(&fx, 205, open.clone(), json!({ "needs_unchanged": ["Cycle  published"] }));
    warn_case(&fx, 206, open.clone(), json!({ "changes": ["cycle published"] }));
    warn_case(&fx, 207, open, json!({ "changes": ["something else"] }));
    let w = warnings_of(&fx, &[205, 206, 207], 205);
    assert_eq!(w, vec!["needs Cycle  published, which #206 changes".to_string()]);
    // The case that changes it is not warned about its own change, and a case
    // that is not listed changes nothing here.
    assert!(warnings_of(&fx, &[205, 206, 207], 206).is_empty());
    assert!(warnings_of(&fx, &[205, 207], 205).is_empty());
}

#[test]
fn quirks_that_travel_with_a_case_are_counted_by_the_export_rule() {
    let fx = Fx::new();
    warn_case(&fx, 208, json!([{ "step_number": 1, "actions": [click_named("Open")] }]), json!({}));
    warn_case(&fx, 209, json!([{ "step_number": 1, "actions": [click_named("Open")] }]), json!({}));
    assert!(warnings_of(&fx, &[208], 208).is_empty());
    let mk = |id: &str, cases: &[i32]| {
        let mut q = Quirk::new(&format!("A pop-up {id} covers the grid"), "assistant", "autorun", 1_760_000_000_000);
        q.id = id.into();
        q.sources = cases.iter().map(|c| QuirkSource { case_id: *c, steps: vec![1], class: None }).collect();
        q
    };
    let mut retired = mk("q3", &[208]);
    retired.status = v2_lib::autorun::quirks::STATUS_RETIRED.into();
    save_quirks(fx.root.path(), ORG, PROJECT, &[mk("q1", &[208, 209]), retired, mk("q4", &[999])]).unwrap();
    assert_eq!(warnings_of(&fx, &[208, 209], 208), vec!["1 TCM quirk travels with this case".to_string()]);
    // Another case of the export reads the shared quirk too.
    assert_eq!(warnings_of(&fx, &[208, 209], 209), vec!["1 TCM quirk travels with this case".to_string()]);
    save_quirks(fx.root.path(), ORG, PROJECT, &[mk("q1", &[208]), mk("q2", &[208])]).unwrap();
    assert_eq!(warnings_of(&fx, &[208], 208), vec!["2 TCM quirks travel with this case".to_string()]);
    // A quirk whose source is not among the listed cases does not travel.
    assert!(warnings_of(&fx, &[209], 209).is_empty());
}

#[test]
fn a_case_whose_newest_run_did_not_pass_warns() {
    let fx = Fx::new();
    let open = json!([{ "step_number": 1, "actions": [click_named("Open")] }]);
    let case = |id: i32| store::save_script(
        fx.root.path(),
        &serde_json::from_value::<CaseScript>(json!({
            "case_id": id, "title": "T", "account": "admin", "area": "Definition Wizard",
            "steps": open.clone()
        })).unwrap(),
    ).unwrap();
    let note = "not yet passed in TCM".to_string();
    // No run at all.
    case(210);
    // (The latest-run rule, `verdict_fails`, is what refuses such a case; the
    // warning itself never does.)
    assert_eq!(warnings_of(&fx, &[210], 210), vec![note.clone()]);
    // One Passed run is enough: no warning, and it exports.
    case(211);
    fx.run("t211a", "5", 211, "Passed");
    assert!(warnings_of(&fx, &[211], 211).is_empty());
    assert!(preview_of(&fx, 211).exportable);
    // The newest failed, an older one passed.
    case(212);
    fx.run("t212a", "5", 212, "Passed");
    fx.run("t212b", "6", 212, "Failed");
    assert_eq!(warnings_of(&fx, &[212], 212), vec![note.clone()]);
    // The newest passed, an older one failed.
    case(213);
    fx.run("t213a", "5", 213, "Failed");
    fx.run("t213b", "6", 213, "Passed");
    assert!(warnings_of(&fx, &[213], 213).is_empty());
    assert!(preview_of(&fx, 213).exportable);
}

#[test]
fn a_refused_case_with_a_script_still_carries_its_warnings_and_one_without_has_none() {
    let fx = Fx::new();
    warn_case(&fx, 213, json!([{ "step_number": 1, "actions": [click_named("Publish")] }]), json!({}));
    fx.run("t213c", "7", 213, "Failed");
    let pc = preview_of(&fx, 213);
    assert!(!pc.exportable, "the Failed verdict refuses it");
    assert!(pc.warnings.contains(&"step 1 appears to publish - irreversible".to_string()), "{:?}", pc.warnings);
    let none = preview_of(&fx, 214);
    assert!(!none.has_script && none.warnings.is_empty());
}

#[test]
fn a_loop_warns_only_when_it_appears_to_delete() {
    let fx = Fx::new();
    let looped = |button: &str| {
        json!([{ "step_number": 2, "actions": [{
            "kind": "repeat_while_visible", "selector": { "role": "row" }, "max": 5,
            "except": [], "then": [click_named(button)]
        }] }])
    };
    warn_case(&fx, 215, looped("Open"), json!({}));
    assert!(warnings_of(&fx, &[215], 215).is_empty());
    warn_case(&fx, 216, looped("Remove"), json!({}));
    assert_eq!(
        warnings_of(&fx, &[216], 216),
        vec!["step 2 appears to delete every matching row (no protected rows listed)".to_string()]
    );
    // A delete inside a guard inside the loop counts too.
    let guarded = json!([{ "step_number": 2, "actions": [{
        "kind": "repeat_while_visible", "selector": { "role": "row" }, "max": 5, "except": [],
        "then": [{ "kind": "when_visible", "selector": { "role": "row" }, "then": [click_named("Delete")] }]
    }] }]);
    warn_case(&fx, 217, guarded, json!({}));
    assert_eq!(warnings_of(&fx, &[217], 217).len(), 1);
}

#[test]
fn a_css_link_that_takes_the_first_or_nth_child_counts_as_a_position() {
    let fx = Fx::new();
    for (i, css) in ["tr:first-child", "li:first-of-type", "tr:nth-child(2)", "tr:NTH-of-type(3)"].iter().enumerate() {
        let id = 218 + i as i32;
        let del = json!({ "kind": "click", "selector": [{ "css": css }, { "role": "button", "name": "Delete" }] });
        warn_case(&fx, id, json!([{ "step_number": 1, "actions": [del] }]), json!({}));
        assert_eq!(warnings_of(&fx, &[id], id), vec!["step 1 appears to delete a row it did not name".to_string()], "{css}");
    }
    // A css link that names no position does not.
    let named = json!({ "kind": "click", "selector": [{ "css": "tr.selected" }, { "role": "button", "name": "Delete" }] });
    warn_case(&fx, 230, json!([{ "step_number": 1, "actions": [named] }]), json!({}));
    assert!(warnings_of(&fx, &[230], 230).is_empty());
}

#[test]
fn an_excluded_case_has_no_warnings_but_one_in_the_repo_keeps_them() {
    let fx = Fx::new();
    warn_case(&fx, 231, json!([{ "step_number": 1, "actions": [click_named("Publish")] }]), json!({}));
    warn_case(&fx, 232, json!([{ "step_number": 1, "actions": [click_named("Publish")] }]), json!({}));
    write(
        fx.clone.path().join(MD_REL),
        "# Proficiency Levels\n\n## Excluded 231 \u{2014} Left out\n\nOn purpose.\n\n## 232 \u{2014} In the repo\n\nHere.\n",
    );
    let p = preview_with(fx.root.path(), ORG, PROJECT, &[231, 232], &fx.clone_path(), &fx.modules.borrow()).unwrap();
    let (excluded, present) = (&p.cases[0], &p.cases[1]);
    assert!(excluded.excluded && excluded.warnings.is_empty(), "{:?}", excluded.warnings);
    assert!(present.in_repo && !present.excluded, "{present:?}");
    assert_eq!(present.warnings, vec!["step 1 appears to publish - irreversible".to_string()]);
}

fn group_area(fx: &Fx) {
    let mut map = v2_lib::pw_export::mapping::load(fx.root.path(), ORG, PROJECT).unwrap();
    map.areas.insert(
        "Definition Wizard".into(),
        v2_lib::pw_export::mapping::AreaPlacement::Group(v2_lib::pw_export::mapping::FolderGroup {
            parent: "sl/admin/performance".into(),
            members: vec!["proficiency-levels".into(), "DW-goal-groups".into()],
        }),
    );
    save(fx.root.path(), ORG, PROJECT, &map).unwrap();
}

fn set_case_folder(fx: &Fx, id: i32, path: &str) {
    let mut map = v2_lib::pw_export::mapping::load(fx.root.path(), ORG, PROJECT).unwrap();
    map.cases.insert(id, Placement { path: path.into() });
    save(fx.root.path(), ORG, PROJECT, &map).unwrap();
}

#[test]
fn a_case_in_a_grouped_area_needs_a_folder_and_is_never_written() {
    let fx = Fx::new();
    group_area(&fx);
    fx.good(90, "Goal groups - add");
    let pc = preview_of(&fx, 90);
    assert!(!pc.exportable && pc.needs_folder);
    assert_eq!(
        pc.reason.as_deref(),
        Some("area \"Definition Wizard\" is a group of folders - choose which of its folders this case goes to")
    );
    assert_eq!(pc.seg, None);
    assert_eq!(pc.area.as_deref(), Some("Definition Wizard"));
    let e = export(&fx, &[90], &docs(&[(90, "Goal groups - add")])).unwrap_err();
    assert!(e.starts_with("case 90 cannot be updated: area \"Definition Wizard\" is a group of folders"), "{e}");
    assert!(e.ends_with("Nothing was written."), "{e}");
    assert!(!fx.exists("suites/sl/admin/performance/DW-goal-groups"));
}

#[test]
fn a_grouped_case_with_its_own_folder_goes_there() {
    let fx = Fx::new();
    group_area(&fx);
    fx.good(91, "Proficiency levels");
    fx.good(92, "Elsewhere");
    set_case_folder(&fx, 91, "sl/admin/performance/proficiency-levels");
    set_case_folder(&fx, 92, "sl/admin/other-place");
    let pc = preview_of(&fx, 91);
    assert!(pc.exportable && !pc.needs_folder, "{:?}", pc.reason);
    assert_eq!(pc.seg.as_deref(), Some("sl/admin/performance/proficiency-levels"));
    let pc = preview_of(&fx, 92);
    assert!(pc.exportable, "{:?}", pc.reason);
    assert_eq!(pc.seg.as_deref(), Some("sl/admin/other-place"));
    export(&fx, &[91], &docs(&[(91, "Proficiency levels")])).unwrap();
    assert!(fx.read_clone(MD_REL).contains("## 91 "));
}

#[test]
fn the_area_is_named_even_when_the_case_fails_for_another_reason() {
    let fx = Fx::new();
    fx.click_script(93, "t", "admin", "Definition Wizard");
    fx.run("r93", "5", 93, "Failed");
    let pc = preview_of(&fx, 93);
    assert!(!pc.exportable && !pc.needs_folder);
    assert_eq!(pc.area.as_deref(), Some("Definition Wizard"));
}

fn grouped_map(fx: &Fx) -> v2_lib::pw_export::mapping::ExportMap {
    use v2_lib::pw_export::mapping::{AreaPlacement, FolderGroup};
    let mut map = v2_lib::pw_export::mapping::load(fx.root.path(), ORG, PROJECT).unwrap();
    map.areas.insert(
        "Definition Wizard".into(),
        AreaPlacement::Group(FolderGroup {
            parent: "sl/admin/performance".into(),
            members: vec!["proficiency-levels".into(), "DW-goal-groups".into()],
        }),
    );
    map
}

#[test]
fn saving_a_group_pins_the_areas_exported_cases_and_they_export_again() {
    use v2_lib::pw_export::export::save_map_checked;
    let fx = Fx::new();
    fx.good(96, "Exported before");
    export(&fx, &[96], &docs(&[(96, "Exported before")])).unwrap();
    fx.good(97, "Never exported");
    let map = grouped_map(&fx);
    save_map_checked(fx.root.path(), ORG, PROJECT, &fx.clone_path(), &map).unwrap();
    let saved = v2_lib::pw_export::mapping::load(fx.root.path(), ORG, PROJECT).unwrap();
    assert_eq!(saved.cases[&96].path, "sl/admin/performance/proficiency-levels");
    assert!(!saved.cases.contains_key(&97));
    let pc = preview_of(&fx, 96);
    assert!(!pc.needs_folder && pc.seg.as_deref() == Some("sl/admin/performance/proficiency-levels"));
    assert!(preview_of(&fx, 97).needs_folder);
}

#[test]
fn saving_a_group_without_a_readable_clone_is_refused_and_writes_nothing() {
    use v2_lib::pw_export::export::save_map_checked;
    let fx = Fx::new();
    let map = grouped_map(&fx);
    let file = v2_lib::pw_export::mapping::path(fx.root.path(), ORG, PROJECT);
    let before = fs::read(&file).ok();
    let err = save_map_checked(fx.root.path(), ORG, PROJECT, "", &map).unwrap_err();
    assert_eq!(
        err,
        "The Playwright clone could not be read, so the cases the repo already has for \"Definition Wizard\" could not be kept in their folders. Choose the clone folder and save again."
    );
    assert_eq!(fs::read(&file).ok(), before);
    // A save that keeps the area a folder does not read the clone.
    let kept = v2_lib::pw_export::mapping::load(fx.root.path(), ORG, PROJECT).unwrap();
    save_map_checked(fx.root.path(), ORG, PROJECT, "", &kept).unwrap();
}

#[test]
fn a_bad_placement_still_refuses_the_whole_save() {
    use v2_lib::pw_export::export::save_map_checked;
    let fx = Fx::new();
    let mut map = v2_lib::pw_export::mapping::load(fx.root.path(), ORG, PROJECT).unwrap();
    let file = v2_lib::pw_export::mapping::path(fx.root.path(), ORG, PROJECT);
    let before = fs::read(&file).ok();
    map.cases.insert(5, Placement { path: "sl/_x".into() });
    let err = save_map_checked(fx.root.path(), ORG, PROJECT, &fx.clone_path(), &map).unwrap_err();
    assert!(err.starts_with("Case 5: "), "{err}");
    assert_eq!(fs::read(&file).ok(), before);
}

#[test]
fn the_preview_carries_each_cases_section_clicks() {
    let fx = Fx::new();
    fx.script(95, "Edit", "admin", "Definition Wizard", json!([{ "kind": "click", "selector": { "role": "tab", "name": "Goal groups" } }]));
    fx.run("r95", "5", 95, "Passed");
    assert_eq!(preview_of(&fx, 95).section_clicks, vec!["Goal groups".to_string()]);
}

#[test]
fn a_case_in_the_repo_lists_the_folders_it_is_filed_under() {
    let fx = Fx::new();
    fx.good(241, "In a folder");
    fx.good(242, "Not in the repo");
    write(fx.clone.path().join("suites/a/b/test-cases/x.md"), "# X\n\n## 241 \u{2014} In a folder\n\nHere.\n");
    let p = preview_with(fx.root.path(), ORG, PROJECT, &[241, 242], &fx.clone_path(), &fx.modules.borrow()).unwrap();
    assert_eq!(p.cases[0].repo_folders, vec!["a/b".to_string()]);
    assert!(p.cases[1].repo_folders.is_empty());
}

#[test]
fn a_record_of_a_saved_setup_is_refused_by_the_export() {
    let fx = Fx::new();
    fx.fill_case(95, "Uses a found record", "{{record.Rating scale.name}}");
    let want = "a step uses the record of setup \"Rating scale\", which only an Auto Test run can look for";
    let pc = only_case(&fx, 95);
    assert!(!pc.exportable);
    assert!(pc.reason.clone().unwrap_or_default().contains(want), "{:?}", pc.reason);
    let e = export(&fx, &[95], &docs(&[(95, "Uses a found record")])).unwrap_err();
    assert!(e.contains(want) && e.ends_with("Nothing was written."), "{e}");
}
