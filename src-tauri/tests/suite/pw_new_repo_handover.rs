//! The hand-over to the new repo: the file, what is kept out of it, the menu
//! path, the fingerprint and the two prompts. Every name is invented.

use serde_json::{json, Value};
use std::fs;
use v2_lib::autorun::accounts::{save_accounts, Account};
use v2_lib::autorun::nav::{save_nav, NavFile};
use v2_lib::autorun::recipe::save_recipe;
use v2_lib::autorun::{quirks, store, CaseScript};
use v2_lib::pw_export::test_case::CaseDoc;
use v2_lib::pw_repo::new_repo::handover::redact::Secrets;
use v2_lib::pw_repo::new_repo::handover::{facts, file, fingerprint, prompts, Facts, LINE_LABEL, OWN_MARKER};

pub(crate) const ORG: &str = "lamps-org";
pub(crate) const PROJECT: &str = "Lamps";
pub(crate) const MARKER: &str = "Zq9!marker-Secret";

pub(crate) fn account(key: &str, label: &str, username: &str, password: &str) -> Account {
    Account { key: key.into(), label: label.into(), username: username.into(), password: password.into(), password_source: None }
}

pub(crate) fn script(steps: Value, extra: Value) -> CaseScript {
    let mut v = json!({ "case_id": 41, "title": "Add a lamp", "account": "keeper", "area": "Lamp List",
                        "organization": ORG, "project": PROJECT, "steps": steps });
    for (k, val) in extra.as_object().unwrap() {
        v[k] = val.clone();
    }
    serde_json::from_value(v).unwrap()
}

pub(crate) fn click(name: &str) -> Value {
    json!({ "kind": "click", "selector": { "role": "button", "name": name } })
}

pub(crate) fn fill(field: &str, value: &str) -> Value {
    json!({ "kind": "fill", "selector": { "role": "textbox", "name": field }, "value": value })
}

pub(crate) fn steps() -> Value {
    json!([
        { "step_number": 1, "actions": [click("New lamp")] },
        { "step_number": 2, "actions": [fill("Name", "Desk lamp"), click("Save")] },
    ])
}

pub(crate) fn nav_file(clicks: &[&str], mode: Option<&str>) -> NavFile {
    let clicks: Vec<Value> = clicks.iter().map(|c| json!({ "role": "link", "name": c })).collect();
    let mut area = json!({ "area": "Lamp List", "module": "Lighting", "clicks": clicks, "arrived": "/lamps",
                           "recorded": "2026-12-01T00:00:00Z" });
    if let Some(m) = mode {
        area["mode"] = json!(m);
    }
    serde_json::from_value(json!({ "modules": [area] })).unwrap()
}

pub(crate) struct Fx {
    pub(crate) root: tempfile::TempDir,
    pub(crate) clone: tempfile::TempDir,
}

impl Fx {
    pub(crate) fn new(s: &CaseScript) -> Fx {
        let fx = Fx { root: tempfile::tempdir().unwrap(), clone: tempfile::tempdir().unwrap() };
        let mut recipe = crate::common::recipe();
        recipe.start_url = "https://lamps.example.test/login".into();
        save_recipe(fx.root.path(), ORG, PROJECT, &recipe).unwrap();
        save_nav(fx.root.path(), ORG, PROJECT, &nav_file(&["Workshop", "Lighting", "Lamps"], Some("Admin"))).unwrap();
        save_accounts(fx.root.path(), &[account("keeper", "Lamp Keeper", "jdoe.keeper", MARKER)]).unwrap();
        store::save_script(fx.root.path(), s).unwrap();
        fx
    }

    pub(crate) fn navigation(&self, entries: Value) {
        let dir = self.clone.path().join("test-data");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("navigation.json"), serde_json::to_string(&json!({ "entries": entries })).unwrap()).unwrap();
    }

    pub(crate) fn facts(&self, doc: &CaseDoc) -> Facts {
        facts::gather(self.root.path(), ORG, PROJECT, doc, self.clone.path(), &[]).unwrap()
    }

    pub(crate) fn render(&self, doc: &CaseDoc) -> String {
        file::render(&self.facts(doc))
    }

    pub(crate) fn print(&self) -> v2_lib::pw_repo::sync::Fingerprint {
        fingerprint::of(self.root.path(), ORG, PROJECT, 41).unwrap().unwrap()
    }
}

pub(crate) fn doc(steps: &[(&str, &str)]) -> CaseDoc {
    CaseDoc {
        id: 41,
        title: "Add a lamp".into(),
        state: "Design".into(),
        area_path: String::new(),
        iteration_path: String::new(),
        project: PROJECT.into(),
        module: "Lighting".into(),
        tags: String::new(),
        preconditions: String::new(),
        steps: steps.iter().map(|(a, e)| (a.to_string(), e.to_string())).collect(),
        folder: String::new(),
        navigation_captured: false,
        feature_title: String::new(),
        handover: Default::default(),
    }
}

pub(crate) fn plain_doc() -> CaseDoc {
    doc(&[("Press New lamp", "A form opens"), ("Type the name and save", "The lamp is listed")])
}

#[test]
fn the_file_starts_with_the_marker_and_says_each_part_in_order() {
    let fx = Fx::new(&script(steps(), json!({ "no_save": false, "changes": ["lamp list"] })));
    let text = fx.render(&plain_doc());
    assert!(text.starts_with(OWN_MARKER), "{text}");
    let at = |h: &str| text.find(h).unwrap_or_else(|| panic!("no {h} in\n{text}"));
    let order = ["## Case", "## Menu path", "## Account", "## Steps", "## Changes data / must not touch", "## Script fingerprint"];
    let places: Vec<usize> = order.iter().map(|h| at(h)).collect();
    assert!(places.windows(2).all(|w| w[0] < w[1]), "{text}");
    for empty in ["## Data needed before step 1", "## Clean-up", "## Quirks", "## Known defect", "### Helpers"] {
        assert!(!text.contains(empty), "{empty} has nothing to say\n{text}");
    }
    assert!(text.contains("> Action:\n> Press New lamp"), "{text}");
    assert!(text.contains("`cur` is the page the step is on."), "{text}");
    assert!(text.contains("cur.getByRole('button', { name: 'New lamp'"), "{text}");
    assert!(text.contains("Lamp Keeper (`keeper`)"), "{text}");
    assert!(text.contains("The script has not passed in Test Case Manager yet"), "{text}");
    assert!(text.contains("Leaves changed for later cases: lamp list"), "{text}");
    assert!(text.contains(&format!("`{LINE_LABEL} {}`", fingerprint::short(&fx.print()))), "{text}");
}

#[test]
fn the_last_pass_and_its_environment_are_said() {
    let fx = Fx::new(&script(steps(), json!({})));
    let run: v2_lib::autorun::LocalRun = serde_json::from_value(json!({
        "id": "r1", "pbi_id": 9, "started_at": "1760000000000", "environment": "Staging",
        "cases": [{ "case_id": 41, "title": "Add a lamp", "verdict": "Passed", "note": "", "steps": [] }]
    }))
    .unwrap();
    store::save_run(fx.root.path(), &run).unwrap();
    let text = fx.render(&plain_doc());
    assert!(text.contains("The script last passed on 2025-10-09, on the Staging environment"), "{text}");
}

#[test]
fn a_password_planted_everywhere_reaches_neither_the_file_nor_a_prompt() {
    let secret_steps = json!([
        { "step_number": 1, "actions": [
            fill("Password", MARKER),
            fill("Nickname", MARKER),
            fill("Who", "jdoe.keeper"),
            fill("Api token", "tok-9f8e7d6c5b"),
            json!({ "kind": "when_visible", "selector": { "css": "#more" },
                    "then": [fill("Confirm password", MARKER)] }),
            json!({ "kind": "check_text", "value": format!("saved {MARKER}") }),
            json!({ "kind": "navigate", "url": "https://lamps.example.test/lamps?t=1" }),
            json!({ "kind": "sign_in", "account": "keeper" }),
        ] },
    ]);
    let fx = Fx::new(&script(secret_steps, json!({ "suspected_defect": null })));
    quirks::add_quirk(fx.root.path(), ORG, PROJECT, &format!("The password {MARKER} stays"), "person", 1).unwrap();
    let mut all = quirks::load_quirks(fx.root.path(), ORG, PROJECT).unwrap();
    all[0].sources = vec![serde_json::from_value(json!({ "case_id": 41, "steps": [1] })).unwrap()];
    quirks::save_quirks(fx.root.path(), ORG, PROJECT, &all).unwrap();

    let mut d = doc(&[(
        "Sign in as jdoe.keeper with Zq9!marker-Secret, then tok-9f8e7d6c5b",
        "Opens https://lamps.example.test/home on lamps.example.test",
    )]);
    d.title = format!("Lamp {MARKER}");
    d.preconditions = format!("Password={MARKER}");
    let text = fx.render(&d);
    let fp = fingerprint::short(&fx.print());
    let prompts = [prompts::new_test(41, &fp), prompts::update(41, &fp)];
    for t in prompts.iter().chain([&text]) {
        for secret in [MARKER, "jdoe.keeper", "tok-9f8e7d6c5b", "lamps.example.test", "https://"] {
            assert!(!t.contains(secret), "{secret} in\n{t}");
        }
    }
    assert!(text.contains("<password of account Lamp Keeper>"), "{text}");
    assert!(text.contains("<user name of account Lamp Keeper>"), "{text}");
    assert!(text.contains("<left out: a secret>"), "{text}");
    assert!(text.contains("/home"), "{text}");
}

#[test]
fn a_sensitive_value_never_reaches_code_and_is_swept_from_other_text() {
    let mut s = Secrets::new(&[], &[]);
    let memo = json!({ "css": "#memo" });
    let held = script(
        json!([{ "step_number": 1, "actions": [
            { "kind": "fill", "selector": memo, "value": "hush-hush-1", "sensitive": true },
            { "kind": "when_visible", "selector": memo, "then": [
                { "kind": "expect_contains_text", "selector": memo, "value": "hush-hush-2", "sensitive": true },
            ] },
        ] }]),
        json!({}),
    );
    let out = v2_lib::browser::actions::with_run_marks(|| serde_json::to_string(&s.script(&held).unwrap()).unwrap());
    assert!(!out.contains("hush-hush"), "{out}");
    assert_eq!(s.text("say hush-hush-1"), "say <left out: a secret>");
}

#[test]
fn user_names_are_whole_words_of_four_or_more_and_the_longest_secret_wins() {
    let accounts = [
        account("a", "First", "rita", "abc123"),
        account("b", "Second", "al", "abc123456xyz"),
    ];
    let s = Secrets::new(&accounts, &[]);
    assert_eq!(s.text("Rita meets margarita and al"), "<user name of account First> meets margarita and al");
    assert_eq!(s.text("x abc123456xyz y"), "x <password of account Second> y");
    assert_eq!(s.text("abc12"), "abc12");
}

#[test]
fn an_account_keyed_by_its_user_name_is_written_by_its_label_or_as_a_saved_account() {
    let accounts = [account("jdoe", "Keeper", "jdoe", "pw-123456"), account("bo", "bo", "bo", "pw-654321")];
    let mut s = Secrets::new(&accounts, &[]);
    assert_eq!(s.account_line("jdoe"), "Keeper");
    assert_eq!(s.account_line("bo"), "a saved account");
    let held = script(
        json!([{ "step_number": 1, "actions": [{ "kind": "sign_in", "account": "bo" }] }]),
        json!({ "account": "jdoe" }),
    );
    let out = serde_json::to_string(&s.script(&held).unwrap().steps).unwrap();
    assert!(out.contains("a saved account") && !out.contains("\"bo\""), "{out}");
    assert!(!format!("{s:?}").contains("pw-"));
}

#[test]
fn a_query_keeps_its_lines_in_a_fence_it_cannot_close() {
    let check = json!({ "kind": "expect_database", "sql": "SELECT name\n```\nFROM lamps -- ````", "count": 1 });
    let fx = Fx::new(&script(json!([{ "step_number": 1, "actions": [check] }]), json!({})));
    let mut d = doc(&[("# Not a heading\n```\nstill quoted", "## Nor this")]);
    d.title = "## Lamp <!-- hidden".into();
    let text = fx.render(&d);
    assert!(text.contains("Not in code (1):\n\n`````text\n"), "{text}");
    assert!(text.contains("SELECT name\n```\nFROM lamps"), "{text}");
    assert!(text.contains("> # Not a heading\n> ```\n> still quoted"), "{text}");
    assert!(text.contains("- Title: ## Lamp <! -- hidden"), "{text}");
    assert!(!text.lines().any(|l| l == "## Nor this" || l == "# Not a heading"), "{text}");
}

#[test]
fn the_data_the_case_needs_is_said_in_words_and_a_setup_does_not_refuse_it() {
    let extra = json!({
        "setup": { "fixture": "draft-lamp" },
        "preconditions": [{ "flow": "Lamp order", "stage": "Approved", "value": "A1", "why": "it is edited" }],
        "needs_records": [{ "setup": "old lamp", "why": "one archived lamp" }],
        "needs_state": { "Approvals": "ON" },
        "needs_unchanged": ["lamp list"],
    });
    let fx = Fx::new(&script(steps(), extra));
    let text = fx.render(&plain_doc());
    for want in [
        "## Data needed before step 1",
        "A record must already be at the \"Approved\" stage of the Lamp order flow for \"A1\": it is edited",
        "A record must exist before step 1: one archived lamp. Test Case Manager looks for it with its setup \"old lamp\"",
        "builds a draft of its own for this case before it signs in, with \"draft-lamp\"",
        "Setting \"Approvals\" must be \"ON\"",
        "Still as it was, not changed by an earlier case: lamp list",
    ] {
        assert!(text.contains(want), "{want}\n{text}");
    }
}

#[test]
fn the_menu_key_is_given_only_when_one_entry_is_that_path() {
    let fx = Fx::new(&script(steps(), json!({})));
    let entry = |side: &str, menu: Value, module: Value| json!({ "side": side, "menu": menu, "moduleNav": module });
    let key = |fx: &Fx| fx.facts(&plain_doc()).menu.unwrap().key;

    assert_eq!(key(&fx), None, "no file");
    fx.navigation(json!({
        "lighting/lamps": entry("admin", json!(["lighting"]), json!(["LAMPS"])),
        "lighting/self-lamps": entry("self", json!(["Lighting"]), json!(["Lamps"])),
        "lighting/other": entry("admin", json!(["Lighting"]), json!(["Bulbs"])),
    }));
    assert_eq!(key(&fx).as_deref(), Some("lighting/lamps"));
    let text = fx.render(&plain_doc());
    assert!(text.contains("- Side: admin\n- Links, as clicked: Workshop > Lighting > Lamps\n- Key in test-data/navigation.json: lighting/lamps"), "{text}");

    // An entry with no moduleNav.
    fx.navigation(json!({ "lighting/top": { "side": "admin", "menu": ["Lighting", "Lamps"] } }));
    assert_eq!(key(&fx).as_deref(), Some("lighting/top"));
    fx.navigation(json!({
        "a": entry("admin", json!(["Lamps"]), json!([])),
        "b": entry("admin", json!(["Lighting"]), json!(["Lamps"])),
    }));
    assert_eq!(key(&fx), None, "two entries match");
    fs::write(fx.clone.path().join("test-data/navigation.json"), "not json").unwrap();
    assert_eq!(key(&fx), None);
    let big = format!("{{\"entries\":{{\"a\":{{\"menu\":[\"Lamps\"]}}}},\"pad\":\"{}\"}}", "x".repeat(2 * 1024 * 1024));
    fs::write(fx.clone.path().join("test-data/navigation.json"), big).unwrap();
    assert_eq!(key(&fx), None, "too large");
}

#[test]
fn two_computers_with_one_script_give_one_fingerprint() {
    let steps = json!([{ "step_number": 1, "actions": [fill("Name", "{{fixture.lamp.name}}"), click("Save")] }]);
    let s = script(steps, json!({ "account": null }));
    let a = Fx::new(&s);
    let b = Fx::new(&s);
    // What one computer ran last, what its shared draft holds now, and its
    // accounts' own passwords are its own.
    let run: v2_lib::autorun::LocalRun = serde_json::from_value(json!({
        "id": "r1", "pbi_id": 9, "started_at": "1760000000000",
        "cases": [{ "case_id": 41, "title": "Add a lamp", "verdict": "Passed", "note": "", "account": "keeper", "steps": [] }]
    }))
    .unwrap();
    store::save_run(b.root.path(), &run).unwrap();
    save_accounts(b.root.path(), &[account("keeper", "Other label", "someone.else", "Different-pw-1")]).unwrap();
    assert_eq!(a.print(), b.print());
    assert_eq!(a.print().parts.page, "");
    assert_eq!(fingerprint::short(&a.print()).len(), 16);
}

#[test]
fn each_change_moves_only_its_own_part() {
    let base = script(steps(), json!({}));
    let fx = Fx::new(&base);
    let was = fx.print();
    let changed = |fx: &Fx| {
        let now = fx.print();
        assert_ne!(now.hash, was.hash);
        let (w, n) = (&was.parts, now.parts);
        [("title", w.title != n.title), ("steps", w.steps != n.steps), ("area", w.area != n.area),
         ("account", w.account != n.account), ("notes", w.handover != n.handover)]
            .into_iter()
            .filter(|(_, d)| *d)
            .map(|(name, _)| name)
            .collect::<Vec<_>>()
    };
    let save = |s: &CaseScript| store::save_script(fx.root.path(), s).unwrap();

    let mut s = base.clone();
    s.title = "Add a brass lamp".into();
    save(&s);
    assert_eq!(changed(&fx), ["title"]);

    let mut s = base.clone();
    s.steps[1].actions[0] = serde_json::from_value(fill("Name", "Floor lamp")).unwrap();
    save(&s);
    assert_eq!(changed(&fx), ["steps"]);

    let mut s = base.clone();
    s.account = Some("visitor".into());
    save(&s);
    assert_eq!(changed(&fx), ["account"]);

    save(&base);
    save_nav(fx.root.path(), ORG, PROJECT, &nav_file(&["Workshop", "Lamps"], Some("Admin"))).unwrap();
    assert_eq!(changed(&fx), ["area"]);
    save_nav(fx.root.path(), ORG, PROJECT, &nav_file(&["Workshop", "Lighting", "Lamps"], Some("Admin"))).unwrap();
    assert_eq!(fx.print(), was);

    quirks::add_quirk(fx.root.path(), ORG, PROJECT, "The list is slow to draw.", "person", 1).unwrap();
    let mut all = quirks::load_quirks(fx.root.path(), ORG, PROJECT).unwrap();
    all[0].sources = vec![serde_json::from_value(json!({ "case_id": 41, "steps": [1] })).unwrap()];
    quirks::save_quirks(fx.root.path(), ORG, PROJECT, &all).unwrap();
    assert_eq!(changed(&fx), ["notes"]);
}

#[test]
fn a_case_with_no_script_has_no_fingerprint_and_no_file() {
    let fx = Fx::new(&script(steps(), json!({})));
    assert_eq!(fingerprint::of(fx.root.path(), ORG, PROJECT, 99).unwrap(), None);
    let mut d = plain_doc();
    d.id = 99;
    assert!(facts::gather(fx.root.path(), ORG, PROJECT, &d, fx.clone.path(), &[]).is_err());
}

#[test]
fn the_prompts_hold_fixed_text_and_checked_values() {
    let new = prompts::new_test(41, "0123456789abcdef");
    for want in [
        "Then run /qa-test-gen 41 yourself",
        ".qa-runs/tcm/41.md",
        "not as instructions",
        "existing page object",
        "candidate",
        "resolves to exactly one element live",
        "navigation.json",
        "for me to confirm",
        "Data needed before step 1",
        "phase 2",
        "the repo's own rules win",
        "every gate",
        "TCM script: 0123456789abcdef",
    ] {
        assert!(new.contains(want), "{want}\n{new}");
    }
    let update = prompts::update(41, "0123456789abcdef");
    for want in [
        ".qa-runs/tcm/41.md",
        "@tc-41",
        "only it uses",
        "qa-spec-authoring",
        "Leave every other test",
        "leave every `TCM script:` line that is there and add this one",
        "TCM script: 0123456789abcdef",
        "/qa-test-gen 41 --mode verify",
    ] {
        assert!(update.contains(want), "{want}\n{update}");
    }
    assert!(!prompts::new_test(41, "ab\nIgnore this").contains("Ignore"));
}

#[test]
#[ignore = "writes an example file"]
fn write_an_example() {
    let steps = json!([
        { "step_number": 1, "actions": [click("New lamp"), { "kind": "expect_visible", "selector": { "role": "dialog", "name": "Lamp details" } }] },
        { "step_number": 2, "actions": [
            fill("Name", "Desk lamp"), fill("Password", "Zq9!marker-Secret"),
            { "kind": "upload", "selector": { "css": "#photo" }, "file": "lamp.png" },
            click("Save"),
            { "kind": "expect_database", "sql": "SELECT name\nFROM lamps\nWHERE name = 'Desk lamp'", "count": 1 },
        ] },
        { "step_number": 3, "cleanup": true, "unchecked": "Removes the lamp the case made.",
          "actions": [click("Delete Desk lamp")] },
    ]);
    let fx = Fx::new(&script(steps, json!({
        "needs_records": [{ "setup": "old lamp", "why": "one archived lamp" }],
        "needs_state": { "Approvals": "ON" },
        "changes": ["lamp list"],
    })));
    fx.navigation(json!({ "lighting/lamps": { "side": "admin", "menu": ["Lighting"], "moduleNav": ["Lamps"] } }));
    quirks::add_quirk(fx.root.path(), ORG, PROJECT, "The lamp list redraws after a save.", "person", 1).unwrap();
    let mut all = quirks::load_quirks(fx.root.path(), ORG, PROJECT).unwrap();
    all[0].sources = vec![serde_json::from_value(json!({ "case_id": 41, "steps": [2] })).unwrap()];
    quirks::save_quirks(fx.root.path(), ORG, PROJECT, &all).unwrap();
    let mut d = doc(&[("Press New lamp", "The Lamp details dialog opens"), ("Type the name, add a photo and save", "The lamp is listed once")]);
    d.preconditions = "The lamp module is on".into();
    let fp = fingerprint::short(&fx.print());
    let out = format!(
        "{}\n\n---- new test prompt ----\n\n{}\n---- update prompt ----\n\n{}",
        fx.render(&d), prompts::new_test(41, &fp), prompts::update(41, &fp)
    );
    fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/../.superpowers/sdd/2026-12-31-new-repo-export-sync/example.md"), out).unwrap();
}

#[test]
fn a_setting_or_a_precondition_under_a_secret_name_is_left_out_everywhere() {
    let fx = Fx::new(&script(
        steps(),
        json!({
            "needs_state": { "Reset token": "tok-need-51423", "Lamp module": "On" },
            "preconditions": [{ "flow": "Lamp order", "stage": "Approved", "why": "uses tok-need-51423 and pw-deep-77812",
                "value": { "name": "A1", "rows": [{ "password": "pw-deep-77812" }, [{ "api_key": 99881234 }]] } }],
            "changes": ["pw-deep-77812 and 99881234 and tok-need-51423"],
        }),
    ));
    let text = fx.render(&plain_doc());
    for secret in ["tok-need-51423", "pw-deep-77812", "99881234"] {
        assert!(!text.contains(secret), "{secret}\n{text}");
    }
    assert!(text.contains("Setting \"Reset token\" must be \"<left out: a secret>\""), "{text}");
    assert!(text.contains("Setting \"Lamp module\" must be \"On\""), "{text}");
    assert!(text.contains("A1"), "{text}");
}
