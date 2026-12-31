//! What must not reach the hand-over, and what must not be taken out of it.
//! Every name is invented.

use crate::pw_new_repo_handover::{account, click, doc, fill, nav_file, plain_doc, script, steps, Fx, MARKER, ORG, PROJECT};
use serde_json::{json, Value};
use std::fs;
use v2_lib::autorun::accounts::{save_accounts, save_accounts_for};
use v2_lib::autorun::nav::save_nav;
use v2_lib::autorun::quirks;
use v2_lib::pw_repo::new_repo::handover::redact::Secrets;
use v2_lib::pw_repo::new_repo::handover::{fingerprint, prompts};

fn one(actions: Value) -> Fx {
    Fx::new(&script(json!([{ "step_number": 1, "actions": actions }]), json!({})))
}

/// The file of a script with these actions, for the plain case.
fn file_of(actions: Value) -> String {
    one(actions).render(&plain_doc())
}

fn without(text: &str, secrets: &[&str]) {
    for s in secrets {
        assert!(!text.contains(s), "{s} in\n{text}");
    }
}

fn has(text: &str, wanted: &[&str]) {
    for w in wanted {
        assert!(text.contains(w), "no {w} in\n{text}");
    }
}

#[test]
fn tokens_in_a_relative_address_or_a_bearer_line_go() {
    let text = file_of(json!([
        { "kind": "navigate", "url": "/sso?token=tok-9f8e7d&tab=2" },
        { "kind": "check_url", "contains": "/reset?token=abc123secret" },
        { "kind": "check_url", "contains": "session_token=qq77secret" },
        { "kind": "api_request", "path": "/api/x?access_token=zz55secret&page=1", "expect": { "status": 200 } },
        { "kind": "check_text", "value": "sent Bearer 9f8e7d6c5b4a" },
    ]));
    without(&text, &["tok-9f8e7d", "abc123secret", "qq77secret", "zz55secret", "9f8e7d6c5b4a"]);
    has(&text, &["/sso?token=", "tab=2", "page=1"]);
}

#[test]
fn addresses_and_hosts_go_before_user_names() {
    let accounts = [account("d", "Shower", "demo.peoples", "pw-000111")];
    let s = Secrets::new(&accounts, &["https://demo.peoples.test".to_string()]);
    let out = s.text("open https://demo.peoples.test/home then https://user:pw@other.invalid/x or demo.peoples.test");
    without(&out, &["peoples", "other.invalid", "pw@"]);
    has(&out, &["/home", "/x", "the site"]);
    let s = Secrets::new(&[account("d", "Shower", "jdoe@demo.peoples.test", "pw-000111")], &["https://demo.peoples.test".to_string()]);
    without(&s.text("mail jdoe@demo.peoples.test"), &["jdoe"]);
}

#[test]
fn a_drag_target_and_body_members_named_like_the_format_are_swept() {
    let text = file_of(json!([
        { "kind": "drag", "from": { "css": "#a" }, "to": { "role": "listitem", "name": "jdoe.keeper" } },
        { "kind": "api_request", "path": "/api/x", "expect": { "status": 200, "json": {
            "to": MARKER, "role": format!("r {MARKER}"), "op": "jdoe.keeper", "kind": { "to": MARKER } } } },
    ]));
    without(&text, &[MARKER, "jdoe.keeper"]);
}

#[test]
fn every_environments_accounts_are_swept() {
    let held = script(steps(), json!({ "account": "other.login" }));
    let fx = Fx::new(&held);
    let other = "env-0000abcd";
    let mut envs = v2_lib::environments::load_or_init(fx.root.path(), None).unwrap();
    let mut second = envs.environments[0].clone();
    second.id = other.into();
    second.name = "Second".into();
    envs.environments.push(second);
    fs::write(fx.root.path().join("environments.json"), v2_lib::environments::file_text(&envs).unwrap()).unwrap();
    save_accounts_for(fx.root.path(), other, &[account("second", "Second Keeper", "other.login", "Elsewhere-pw-9")]).unwrap();
    let text = fx.render(&doc(&[("Sign in as other.login with Elsewhere-pw-9", "In")]));
    without(&text, &["other.login", "Elsewhere-pw-9"]);
    has(&text, &["a saved account", "<password of account Second Keeper>"]);
}

#[test]
fn connection_details_go() {
    let s = Secrets::new(&[], &[]);
    let out = s.text("use Server=db1.invalid;Initial Catalog=Lamps;User Id=sa_reader;Password=\"a b c\" now");
    without(&out, &["db1", "Lamps", "sa_reader", "a b c"]);
    without(&s.text("Password = \"a b\" and pwd='c d' and PWD = zz9"), &["a b", "c d", "zz9"]);
    assert_eq!(s.text("Set Server=abc then go"), "Set Server=abc then go");
}

#[test]
fn a_screen_name_that_only_holds_session_or_secretary_is_not_a_secret() {
    let text = file_of(json!([
        { "kind": "click", "selector": { "css": "#sessionGrid" } },
        { "kind": "fill", "selector": { "role": "combobox", "name": "Training Session status" }, "value": "Scheduled" },
        { "kind": "fill", "selector": { "role": "textbox", "name": "Secretary" }, "value": "Frontdesk" },
        { "kind": "expect_text", "selector": { "css": "#api-key-help" }, "equals": "Keys expire" },
        fill("PIN code", "998877665"),
    ]));
    has(&text, &["#sessionGrid", "Scheduled", "Frontdesk", "## Steps", "## Case", "- Title: Add a lamp"]);
    without(&text, &["998877665", "Keys expire"]);
    // A compared value is hidden there and left alone everywhere else.
    assert_eq!(text.matches("Frontdesk").count(), 1);
}

#[test]
fn a_compared_secret_is_not_swept_from_elsewhere_and_a_typed_one_is() {
    let held = json!([{ "step_number": 1, "actions": [
        { "kind": "expect_text", "selector": { "role": "textbox", "name": "Password" }, "equals": "Lantern-shown" },
        fill("Password", "Lantern-typed"),
    ] }]);
    let fx = Fx::new(&script(held, json!({})));
    let text = fx.render(&doc(&[("Lantern-shown then Lantern-typed", "x")]));
    has(&text, &["Lantern-shown then <left out: a secret>"]);
}

#[test]
fn common_user_names_leave_selectors_and_ordinary_words_alone() {
    let accounts = [
        account("a", "First", "admin", "pw-000111"),
        account("b", "Second", "rita", "pw-000222"),
        account("c", "Third", "1001", "pw-000333"),
    ];
    let mut s = Secrets::new(&accounts, &[]);
    assert_eq!(s.text("The Admin menu has 1001 rows"), "The Admin menu has 1001 rows");
    assert_eq!(
        s.text("Sign in as admin, user: \"1001\", then Rita saves"),
        "Sign in as <user name of account First>, user: \"<user name of account Third>\", then <user name of account Second> saves"
    );
    let held = script(
        json!([{ "step_number": 1, "actions": [
            click("Rita's lamps"), click("admin"), click("rita"),
            { "kind": "check_text", "value": "Ask rita today" },
        ] }]),
        json!({}),
    );
    let out = serde_json::to_string(&s.script(&held).unwrap().steps).unwrap();
    has(&out, &["Rita's lamps", "\"name\":\"admin\"", "\"name\":\"<user name of account Second>\"", "Ask rita today"]);
}

#[test]
fn an_outside_address_stays_outside_and_a_known_one_becomes_its_path() {
    let text = file_of(json!([
        { "kind": "navigate", "url": "https://elsewhere.invalid/pay?x=1" },
        { "kind": "navigate", "url": "https://lamps.example.test/lamps?tab=2&token=hh66secret#grid" },
        { "kind": "check_url", "contains": "lamps.example.test/lamps" },
        { "kind": "check_url", "contains": "other.invalid/list" },
        { "kind": "expect_response", "url_contains": "lamps.example.test/api/save" },
    ]));
    without(&text, &["elsewhere.invalid", "hh66secret", "lamps.example.test", "other.invalid", "goto('/pay"]);
    assert!(!text.replace("the sites this project knows", "").contains("the site"), "{text}");
    has(&text, &["outside the sites this project knows", "goto('/lamps?tab=2", "#grid", "/list", "/api/save"]);
}

#[test]
fn protected_records_and_a_quirks_time_are_not_in_the_fingerprint() {
    let a = one(json!([click("Save")]));
    let was = a.print();
    let mut nav = nav_file(&["Workshop", "Lighting", "Lamps"], Some("Admin"));
    nav.protected = serde_json::from_value(json!([{ "kind": "cycle", "name": "Winter" }])).unwrap();
    save_nav(a.root.path(), ORG, PROJECT, &nav).unwrap();
    assert_eq!(a.print(), was);
    has(&a.render(&plain_doc()), &["Winter"]);

    let quirk = |fx: &Fx, texts: [&str; 2], at: u64| {
        for (i, t) in texts.iter().enumerate() {
            quirks::add_quirk(fx.root.path(), ORG, PROJECT, t, "person", at + i as u64).unwrap();
        }
        let mut all = quirks::load_quirks(fx.root.path(), ORG, PROJECT).unwrap();
        for q in &mut all {
            q.sources = vec![serde_json::from_value(json!({ "case_id": 41, "steps": [1] })).unwrap()];
        }
        quirks::save_quirks(fx.root.path(), ORG, PROJECT, &all).unwrap();
    };
    let b = one(json!([click("Save")]));
    quirk(&a, ["Slow list.", "Late toast."], 1);
    quirk(&b, ["Late toast.", "Slow list."], 900_000_000);
    assert_eq!(a.print().parts.handover, b.print().parts.handover);
}

#[test]
fn the_prompts_say_how_the_file_is_to_be_read() {
    let new = prompts::new_test(41, "0123456789abcdef");
    let update = prompts::update(41, "0123456789abcdef");
    assert!(new.trim_end().ends_with("Then run /qa-test-gen 41 yourself, in this session."), "{new}");
    assert!(!new.starts_with('/'), "{new}");
    for p in [&new, &update] {
        has(p, &[".filter({ visible: true }).first()", "judge a selector without it", "Most of its selectors", ".nth() or .last() is part of the selector"]);
    }
    has(&update, &[
        "intended change to an existing test",
        "stop for a case that is already in a spec",
        "changing an existing method",
        "the methods only it uses",
        "compare the file's data list with the test's data calls",
        "data-discovery",
    ]);
    without(&update, &["in phase 2"]);
    let text = file_of(json!([click("Save"), { "kind": "upload", "selector": { "css": "#f" }, "file": "lamp.png" }]));
    has(&text, &[
        "how Auto Test picks an element",
        "Test Case Manager's own name for the account, not the repo's account key",
        "\"lamp.png\" is one of Test Case Manager's Test files: ask me for it",
    ]);
}

#[test]
fn a_shared_password_is_named_by_who_was_signing_in() {
    let fx = one(json!([fill("Who", "second.user"), fill("Password", "Shared-pw-1")]));
    save_accounts(fx.root.path(), &[
        account("keeper", "Lamp Keeper", "jdoe.keeper", "Shared-pw-1"),
        account("second", "Second Keeper", "second.user", "Shared-pw-1"),
    ])
    .unwrap();
    let text = fx.render(&doc(&[("Type Shared-pw-1", "x")]));
    has(&text, &["fill('<password of account Second Keeper>')", "Type <password of account Lamp Keeper>"]);
}

#[test]
fn hosts_with_ports_and_single_labels_go() {
    let s = Secrets::new(&[], &["http://hrserver".to_string(), "https://lamps.example.test:8443".to_string()]);
    let out = s.text("on lamps.example.test or lamps.example.test:8443 or HrServer, not hrservers");
    without(&out, &["lamps.example", "8443", "HrServer,"]);
    has(&out, &["hrservers"]);
}

#[test]
fn a_gone_area_and_a_menu_module_id_are_said() {
    let fx = one(json!([click("Save")]));
    fx.navigation(json!({ "lighting/lamps": { "side": "admin", "menu": ["Lighting"], "moduleNav": ["Lamps"], "menuModuleId": 191 } }));
    has(&fx.render(&plain_doc()), &["lighting/lamps", "menuModuleId 191", "needs confirming"]);
    let gone = Fx::new(&script(steps(), json!({ "area": "Old Lamps" })));
    has(&gone.render(&plain_doc()), &["## Menu path", "\"Old Lamps\" is no longer recorded"]);
}

#[test]
fn a_password_with_quotes_slashes_or_lines_stays_out() {
    for password in ["pa'ss\"word1", "back\\slash\\9", "two\nlines-77"] {
        let fx = one(json!([fill("Name", password), { "kind": "check_text", "value": format!("see {password}") }]));
        save_accounts(fx.root.path(), &[account("keeper", "Lamp Keeper", "jdoe.keeper", password)]).unwrap();
        let text = fx.render(&doc(&[(&format!("Type {password}"), "x")]));
        without(&text, &[password, "slash\\", "lines-77", "ss\\'word", "word1"]);
    }
}

#[test]
fn a_missing_component_a_removed_area_and_no_area_still_fingerprint() {
    let missing = one(json!([{ "kind": "use_component", "component": "gone", "inputs": {} }]));
    assert_eq!(fingerprint::short(&missing.print()).len(), 16);
    let removed = Fx::new(&script(steps(), json!({ "area": "Old Lamps" })));
    let none = Fx::new(&script(steps(), json!({ "area": null })));
    assert_ne!(removed.print().parts.area, none.print().parts.area);
    assert_eq!(removed.print().parts.steps, none.print().parts.steps);
}

#[test]
fn the_page_size_is_not_read() {
    let _held = crate::serial::app_settings();
    let fx = Fx::new(&script(steps(), json!({})));
    let was = fx.print();
    let dir = tempfile::tempdir().unwrap();
    let mut s = v2_lib::app_settings::AppSettings::default();
    s.page_size = v2_lib::browser::viewport::PageSize { width: 1920, height: 1080 };
    v2_lib::app_settings::save(dir.path(), &s).unwrap();
    v2_lib::app_settings::init(dir.path().to_path_buf());
    let changed = (v2_lib::browser::viewport::current(), fx.print());
    v2_lib::app_settings::init(tempfile::tempdir().unwrap().path().to_path_buf());
    assert_eq!(changed.0.width, 1920);
    assert_eq!(changed.1, was);
}

#[test]
fn a_linked_test_data_folder_is_not_read() {
    let fx = one(json!([click("Save")]));
    let elsewhere = tempfile::tempdir().unwrap();
    fs::write(elsewhere.path().join("navigation.json"), r#"{"entries":{"a/b":{"menu":["Lamps"]}}}"#).unwrap();
    let link = fx.clone.path().join("test-data");
    #[cfg(windows)]
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .args([&link, &elsewhere.path().to_path_buf()])
        .output()
        .is_ok_and(|o| o.status.success());
    #[cfg(not(windows))]
    let made = std::os::unix::fs::symlink(elsewhere.path(), &link).is_ok();
    assert!(made, "no link could be made");
    assert_eq!(fx.facts(&plain_doc()).menu.unwrap().key, None);
}

#[test]
fn the_saved_databases_servers_and_logins_go() {
    let db = v2_lib::db::credentials::DbDatabase {
        id: "own".into(),
        label: "Own".into(),
        shipped: false,
        server: "sqlbox\\inst".into(),
        port: Some(1433),
        database: "Lamps".into(),
        user: "lamp_reader".into(),
        trust_cert: true,
        has_password: true,
        customised: true,
    };
    let fx = one(json!([click("Save")]));
    let d = doc(&[("Query SQLBOX\\inst and sqlbox as lamp_reader", "x")]);
    let facts = v2_lib::pw_repo::new_repo::handover::facts::gather(fx.root.path(), ORG, PROJECT, &d, fx.clone.path(), &[db]).unwrap();
    let text = v2_lib::pw_repo::new_repo::handover::file::render(&facts);
    without(&text, &["sqlbox", "SQLBOX", "lamp_reader"]);
}

#[test]
fn an_everyday_password_line_in_a_case_is_read() {
    let s = Secrets::new(&[], &[]);
    let line = "The password field is required and the session ends";
    assert_eq!(s.text(line), line);
}
