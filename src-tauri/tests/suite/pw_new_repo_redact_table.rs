//! Every input a review of the hand-over has raised, one row each, through
//! the whole of gathering and rendering. Every name is invented.

use crate::pw_new_repo_handover::{account, doc, script, Fx, MARKER, ORG, PROJECT};
use serde_json::{json, Value};
use std::fs;
use v2_lib::autorun::accounts::{save_accounts, save_accounts_for};
use v2_lib::autorun::quirks;
use v2_lib::autorun::recipe::save_recipe;

const JWT: &str = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJlLXZhbHVl";

/// The sites, accounts and second environment every row runs against.
fn fx(actions: Value) -> Fx {
    let fx = Fx::new(&script(json!([{ "step_number": 1, "actions": actions }]), json!({})));
    let root = fx.root.path();
    let mut recipe = crate::common::recipe();
    recipe.start_url = "https://lamps.example.test/login".into();
    recipe.allowed_origins =
        ["https://reports.example.test", "https://demo.peoples.test", "http://hrserver"].map(String::from).to_vec();
    save_recipe(root, ORG, PROJECT, &recipe).unwrap();
    save_accounts(
        root,
        &[
            account("keeper", "Lamp Keeper", "jdoe.keeper", MARKER),
            account("boss", "Boss Card", "admin", "pw-000111"),
            account("second", "Second Card", "rita", "Shared-pw-1"),
            account("shower", "Shower Card", "demo", "pw-000444"),
            account("number", "Number Card", "1001", "pa'ss\"word1"),
            account("slash", "Slash Card", "slash.user", "back\\slash\\9"),
            account("odd", "Odd Card", "odd.user", "lamps.example.test#Pw1"),
        ],
    )
    .unwrap();
    let mut envs = v2_lib::environments::load_or_init(root, None).unwrap();
    let mut other = envs.environments[0].clone();
    other.id = "env-0000abcd".into();
    other.name = "Second".into();
    envs.environments.push(other);
    fs::write(root.join("environments.json"), v2_lib::environments::file_text(&envs).unwrap()).unwrap();
    save_accounts_for(root, "env-0000abcd", &[account("far", "Far Card", "far.login", "Elsewhere-pw-9")]).unwrap();
    fx
}

enum Input {
    /// A case step's action text.
    Prose(&'static str),
    Actions(Value),
}

#[test]
fn no_input_a_review_raised_leaks_or_loses_its_ordinary_text() {
    use Input::{Actions, Prose};
    let check = |sql: &str| json!([{ "kind": "expect_database", "sql": sql, "count": 1 }]);
    let text_is = |v: &str| json!([{ "kind": "check_text", "value": v }]);
    let go = |u: &str| json!([{ "kind": "navigate", "url": u }]);
    let at = |u: &str| json!([{ "kind": "check_url", "contains": u }]);
    let press = |sel: Value| json!([{ "kind": "click", "selector": sel }]);
    let jwt_line: &'static str = Box::leak(format!("Paste {JWT} here").into_boxed_str());
    let rows: Vec<(&str, Input, &[&str], &[&str])> = vec![
        ("C1 navigate", Actions(go("/sso?token=tok-9f8e7d")), &["tok-9f8e7d"], &["/sso"]),
        ("C1 check_url", Actions(at("/reset?token=abc123secret")), &["abc123secret"], &["reset"]),
        ("C1 api path", Actions(json!([{ "kind": "api_request", "path": "/api/x?access_token=zz55secret", "expect": { "status": 200 } }])), &["zz55secret"], &["/api/x"]),
        ("C1 bearer", Prose("sent Bearer 9f8e7d6c5b4a then press Lantern"), &["9f8e7d6c5b4a"], &["sent", "then press Lantern"]),
        ("C2 user in host", Prose("open https://demo.peoples.test/home now"), &["peoples"], &["/home"]),
        ("C2 userinfo", Prose("open https://user:pw@host.invalid/x now"), &["pw@", "host.invalid"], &["/x"]),
        ("C3 drag", Actions(json!([{ "kind": "drag", "from": { "css": "#a" }, "to": { "role": "listitem", "name": "jdoe.keeper" } }])), &["jdoe.keeper"], &["#a"]),
        ("C3 json", Actions(json!([{ "kind": "api_request", "path": "/api/x", "expect": { "status": 200, "json": { "to": MARKER, "kind": { "to": MARKER } } } }])), &[MARKER], &["/api/x"]),
        ("C4 other environment", Prose("Sign in as far.login with Elsewhere-pw-9 then press Lantern"), &["far.login", "Elsewhere-pw-9"], &["then press Lantern"]),
        ("C5 whole string", Prose("use Server=db1.invalid;Initial Catalog=Stock;User Id=sa_reader;Password=\"a b c\" then press Lantern"), &["db1", "Stock", "sa_reader", "a b c"], &["use", "then press Lantern"]),
        ("C5 spaced", Prose("Password = \"a b\" and pwd='c d' and PWD = zz9 then press Lantern"), &["a b", "c d", "zz9"], &["then press Lantern"]),
        ("I1 css", Actions(press(json!({ "css": "#sessionGrid" }))), &[], &["#sessionGrid"]),
        ("I1 combobox", Actions(json!([{ "kind": "fill", "selector": { "role": "combobox", "name": "Training Session status" }, "value": "Scheduled" }])), &[], &["Training Session status", "Scheduled"]),
        ("I1 pin", Actions(json!([{ "kind": "fill", "selector": { "role": "textbox", "name": "PIN code" }, "value": "998877665" }])), &["998877665"], &["PIN code"]),
        ("I2 ordinary", Prose("The Admin menu has 1001 rows"), &[], &["The Admin menu has 1001 rows"]),
        ("I2 cue", Prose("Sign in as admin then save"), &["as admin"], &["then save"]),
        ("I2 row", Actions(press(json!({ "role": "row", "name": "Rita's lamps" }))), &[], &["s lamps"]),
        ("I3 outside", Actions(go("https://elsewhere.invalid/pay")), &["elsewhere.invalid"], &["/pay", "outside the sites this project knows"]),
        ("I3 check_url", Actions(at("lamps.example.test/lamps")), &["lamps.example"], &["lamps"]),
        ("M2 ports", Prose("on lamps.example.test:8443 and HrServer, not hrservers"), &["lamps.example", "HrServer,"], &["hrservers"]),
        ("quoted password", Prose("Type pa'ss\"word1 then press Lantern"), &["word1"], &["then press Lantern"]),
        ("slashed password", Prose("Type back\\slash\\9 then press Lantern"), &["slash\\"], &["then press Lantern"]),
        ("N1 prose", Prose(jwt_line), &["eyJ"], &["Paste", "here"]),
        ("N1 compared", Actions(text_is(&format!("got {JWT} back"))), &["eyJ"], &["back"]),
        ("N2 distinctive", Actions(check("SELECT * FROM u WHERE login = 'jdoe.keeper'")), &["jdoe.keeper"], &["SELECT * FROM u WHERE login"]),
        ("N2 literal", Actions(check("SELECT * FROM u WHERE boss = 'rita' AND a = N'admin'")), &["'rita'", "'admin'"], &["SELECT * FROM u WHERE boss"]),
        ("N2 bare", Actions(check("EXEC check_login @u = slash.user")), &["slash.user"], &["EXEC check_login"]),
        ("N3 prose", Prose("Session: Morning, then Token: * and Secretary: Ann"), &[], &["Session: Morning, then Token: * and Secretary: Ann"]),
        ("N3 starred", Actions(press(json!({ "role": "textbox", "name": "Password: *" }))), &[], &["Password: *"]),
        ("N3 starred text", Actions(text_is("Password: *")), &[], &["Password: *"]),
        ("N3 state", Actions(press(json!({ "css": "#password:enabled" }))), &[], &["#password:enabled"]),
        ("N3 plain", Actions(press(json!("#password:enabled"))), &[], &["#password:enabled"]),
        ("N3 row", Actions(press(json!({ "css": ".session-row:visible" }))), &[], &[".session-row:visible"]),
        ("N3 attribute", Actions(press(json!({ "css": "[data-session='open']" }))), &[], &["data-session=", "open"]),
        ("N3 still hidden", Prose("Password: Lantern-9 and api key = k-55aa then press Lantern"), &["Lantern-9", "k-55aa"], &["then press Lantern"]),
        ("N4a navigate", Actions(go("https://reports.example.test/daily")), &["reports.example"], &["/daily", "another of the project's sites"]),
        ("N4a equals", Actions(json!([{ "kind": "check_url", "equals": "https://reports.example.test/done" }])), &["reports.example"], &["/done", "another of the project's sites"]),
        ("N4a tab", Actions(json!([{ "kind": "open_tab", "name": "r", "url": "https://demo.peoples.test/list" }])), &["peoples"], &["/list", "another of the project's sites"]),
        ("N4a start", Actions(go("https://lamps.example.test/lamps")), &["lamps.example"], &["goto('/lamps')"]),
        ("N4b select", Actions(json!([{ "kind": "select_option", "selector": { "css": "#role" }, "value": "admin" }])), &["user name of account"], &["selectOption(", "'admin'"]),
        ("N4b fill", Actions(json!([{ "kind": "fill", "selector": { "css": "#who" }, "value": "admin" }])), &["fill('admin')"], &["<user name of account Boss Card>"]),
        ("N5 tab", Actions(json!([{ "kind": "expect_tab", "name": "p", "url_contains": "https://elsewhere.invalid/popup" }])), &["elsewhere.invalid"], &["popup"]),
        ("N6 trusted", Prose("Server=db2.invalid;Trusted_Connection=True then press Lantern"), &["db2"], &["then press Lantern"]),
        ("N6 host", Prose("Host=db3.invalid;User=lampsa;Password=zz then continue"), &["db3", "lampsa", "zz"], &["then continue"]),
        ("N8 check_url", Actions(at("https://lamps.example.test")), &["lamps.example", "RegExp('')"], &["names only the site"]),
        ("N8 response", Actions(json!([{ "kind": "expect_response", "url_contains": "lamps.example.test" }])), &["lamps.example", "includes('')"], &["names only the site"]),
        ("N8 tab", Actions(json!([{ "kind": "expect_tab", "name": "p", "url_contains": "https://lamps.example.test/" }])), &["lamps.example", "RegExp('')"], &["names only the site"]),
        ("N9 userinfo", Prose("open https://jdoe:Shared-pw-1@nowhere.invalid/a now"), &["jdoe", "nowhere.invalid", "Shared-pw-1"], &["/a"]),
        ("N9 userinfo address", Actions(go("https://jdoe:Shared-pw-1@nowhere.invalid/a")), &["jdoe", "nowhere.invalid", "Shared-pw-1"], &["/a"]),
        ("N9 password holds host", Prose("Type lamps.example.test#Pw1 then press Lantern"), &["#Pw1"], &["<password of account Odd Card>", "then press Lantern"]),
        ("distinctive prose", Prose("Welcome jdoe.keeper"), &["jdoe.keeper"], &["Welcome"]),
        ("distinctive text", Actions(text_is("Welcome jdoe.keeper")), &["jdoe.keeper"], &["Welcome"]),
        ("distinctive row", Actions(press(json!({ "role": "row", "name": "jdoe.keeper John" }))), &["jdoe.keeper"], &["John"]),
        ("R3-1 token bearer", Prose("access token: Bearer 9f8e7d6c5b4a then press Lantern"), &["9f8e7d6c5b4a"], &["then press Lantern"]),
        ("R3-1 token equals", Actions(text_is("Token = Bearer 9f8e7d6c5b4a then press Lantern")), &["9f8e7d6c5b4a"], &["then press Lantern"]),
        ("R3-2 authorization", Prose("Authorization: Basic dXNlcjpwYXNz then press Lantern"), &["dXNlcjpwYXNz"], &["then press Lantern"]),
        ("R3-2 authorization bare", Prose("authorization=k9k9k9k9k9 then press Lantern"), &["k9k9k9k9k9"], &["then press Lantern"]),
        ("R3-2 authorization word", Prose("Authorization: Required"), &[], &["Authorization: Required"]),
        ("R3-2 cookie", Prose("Cookie: theme=dark; ASP.NET_SessionId=ab12cd34ef56gh78 then press Lantern"), &["ab12cd34ef56gh78"], &["theme=dark", "then press Lantern"]),
        ("R3-2 set-cookie", Actions(text_is("Set-Cookie: auth=q1w2e3r4t5; Path=/")), &["q1w2e3r4t5"], &["Path=/"]),
        ("R3-2 session id", Prose("Session ID: ab12cd34ef56gh78 then press Lantern"), &["ab12cd34ef56gh78"], &["then press Lantern"]),
        ("R3-2 sessionid", Prose("ASP.NET_SessionId=zz12cd34ef56gh78 and session=yy12cd34ef56gh78"), &["zz12cd34ef56gh78", "yy12cd34ef56gh78"], &["ASP.NET_SessionId="]),
        ("R3-2 kept sessions", Prose("Session: Morning, Session: 10:30-11:30, Session: 2026-2027, Session ID: TRN-2026-014"), &[], &["Session: Morning, Session: 10:30-11:30, Session: 2026-2027, Session ID: TRN-2026-014"]),
        ("R3-2 selector", Actions(press(json!({ "css": "[data-cookie=ab12cd34ef]" }))), &[], &["[data-cookie=ab12cd34ef]"]),
        ("R3-3 next line", Actions(text_is("Username:\nPassword:\nClick Login")), &[], &["Click Login"]),
        ("R3-3 value on the next line", Actions(text_is("Password:\nClick Login")), &[], &["Click Login"]),
        ("R3-4 overlap", Actions(json!([{ "kind": "fill", "selector": { "role": "textbox", "name": "Password" }, "value": "Shared-pw-1x" }, { "kind": "check_text", "value": "saw Shared-pw-1x then press Lantern" }])), &["Shared-pw-1", "Second Card>x"], &["saw <left out: a secret> then press Lantern"]),
        ("R3-5 response", Actions(json!([{ "kind": "expect_response", "method": "POST", "url_contains": "lamps.example.test", "status": 201, "json": { "saved": true } }])), &["lamps.example"], &["names only the site", "POST", "201", "saved"]),
        ("R3-6 css", Actions(press(json!({ "css": "[data-password=on] .x" }))), &[], &["[data-password=on] .x"]),
        ("R3-6 saved in css", Actions(press(json!({ "css": "[data-password=Shared-pw-1]" }))), &["Shared-pw-1"], &["data-password="]),
    ];
    let mut wrong = Vec::new();
    for (row, input, secrets, kept) in rows {
        let (actions, line) = match input {
            Prose(line) => (json!([{ "kind": "click", "selector": { "css": "#go" } }]), line),
            Actions(a) => (a, "Press New lamp"),
        };
        let text = fx(actions).render(&doc(&[(line, "It works")]));
        wrong.extend(secrets.iter().filter(|s| text.contains(*s)).map(|s| format!("{row}: {s} leaked")));
        wrong.extend(kept.iter().filter(|s| !text.contains(*s)).map(|s| format!("{row}: {s} lost")));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_bare_token_in_a_title_or_a_quirk_goes() {
    let fx = fx(json!([{ "kind": "click", "selector": { "css": "#go" } }]));
    let root = fx.root.path();
    quirks::add_quirk(root, ORG, PROJECT, &format!("The token {JWT} is shown."), "person", 1).unwrap();
    let mut all = quirks::load_quirks(root, ORG, PROJECT).unwrap();
    all[0].sources = vec![serde_json::from_value(json!({ "case_id": 41, "steps": [1] })).unwrap()];
    quirks::save_quirks(root, ORG, PROJECT, &all).unwrap();
    let mut d = doc(&[("Press", "Done")]);
    d.title = format!("Lamp {JWT}");
    let text = fx.render(&d);
    assert!(!text.contains("eyJ"), "{text}");
    assert!(text.contains("## Quirks"), "{text}");
}
