//! How a project says "this is how you sign in here".

use serde_json::json;
use v2_lib::autorun::accounts::Account;
use v2_lib::autorun::recipe::{
    for_account, has_placeholder, load_recipe, origin_of, project_slug, save_recipe, PasswordResetPage, RecipeStep,
    SignInRecipe,
};
use v2_lib::browser::actions::Action;
use v2_lib::browser::expect::Check;

fn recipe(v: serde_json::Value) -> SignInRecipe {
    serde_json::from_value(v).expect("the test wrote an unparseable recipe")
}

fn sample() -> serde_json::Value {
    json!({
        "start_url": "https://HR.Example.internal/login",
        "steps": [
            { "kind": "fill", "selector": { "role": "textbox", "name": "Username" }, "value": "{{username}}" },
            { "kind": "fill", "selector": { "css": "input[type=password]" }, "value": "{{password}}" },
            { "kind": "click", "selector": { "role": "button", "name": "Login" } },
            { "kind": "when_visible", "selector": { "role": "button", "name": "Continue here" }, "within_ms": 5000,
              "then": [ { "kind": "click", "selector": { "role": "button", "name": "Continue here" } } ] }
        ],
        "signed_in": { "css": "#sidebar-toggle-menu" }
    })
}

#[test]
fn a_recipe_parses_with_defaults_and_round_trips() {
    let r = recipe(sample());
    assert_eq!(r.session_minutes, 480);
    assert!(r.allowed_origins.is_empty());
    assert_eq!(r.steps.len(), 4);
    assert!(matches!(r.steps[0], RecipeStep::Do(Action::Fill { .. })));
    assert!(matches!(r.steps[3], RecipeStep::WhenVisible(ref w) if w.within_ms == 5000 && w.then.len() == 1));
    assert!(r.validate().is_ok());
    let again: SignInRecipe = serde_json::from_value(serde_json::to_value(&r).unwrap()).unwrap();
    assert_eq!(again, r);
    assert_eq!(serde_json::to_value(&r).unwrap()["steps"][3]["kind"], "when_visible");

    // Every optional field set, not defaulted: the Site address dialog
    // reads a recipe, changes start_url and allowed_origins, and writes the
    // rest back as it was read - so what is serialized must deserialize to
    // the same recipe, and read the same as the JSON that was saved.
    let mut full = sample();
    full["after_sign_in"] = json!([
        { "kind": "when_visible", "selector": { "css": "#menu:not(.active)" }, "within_ms": 1500,
          "then": [ { "kind": "click", "selector": { "css": "#menu" } } ] }
    ]);
    full["allowed_origins"] = json!(["https://sso.example.internal", "http://intranet.example.internal:8080"]);
    full["session_minutes"] = json!(90);
    let r = recipe(full.clone());
    assert_eq!(r.after_sign_in.len(), 1);
    assert_eq!(r.allowed_origins.len(), 2);
    assert_eq!(r.session_minutes, 90);
    assert!(r.validate().is_ok());
    let written = serde_json::to_value(&r).unwrap();
    let again: SignInRecipe = serde_json::from_value(written.clone()).unwrap();
    assert_eq!(again, r);
    assert_eq!(written, full);
}

#[test]
fn a_step_serializes_with_no_do_or_when_visible_wrapper() {
    let r = recipe(sample());
    // steps[0] is a plain fill action: its JSON is the action's own JSON,
    // not `{ "Do": { "kind": "fill", ... } }`.
    let action_json = serde_json::to_value(&r.steps[0]).unwrap();
    assert_eq!(action_json, json!({
        "kind": "fill",
        "selector": { "role": "textbox", "name": "Username" },
        "value": "{{username}}"
    }));
    // steps[3] is a when_visible step: its JSON carries "kind" itself, not
    // `{ "WhenVisible": { "selector": ..., ... } }`.
    let when_visible_json = serde_json::to_value(&r.steps[3]).unwrap();
    assert_eq!(when_visible_json["kind"], "when_visible");
    assert!(when_visible_json.get("WhenVisible").is_none());
    assert!(when_visible_json.get("Do").is_none());
}

#[test]
fn a_bad_step_says_what_is_wrong_with_it() {
    let mut v = sample();
    v["steps"][2] = json!({ "kind": "clik", "selector": "#go" });
    let err = serde_json::from_value::<SignInRecipe>(v).unwrap_err().to_string();
    assert!(err.contains("clik"), "{err}");

    let mut v = sample();
    v["steps"][3] = json!({ "kind": "when_visible", "selector": "#x", "within_ms": 100,
        "then": [ { "kind": "when_visible", "selector": "#y", "within_ms": 1, "then": [] } ] });
    assert!(serde_json::from_value::<SignInRecipe>(v).is_err(), "when_visible does not nest");
}

#[test]
fn validation_covers_the_address_the_steps_and_the_origins() {
    let bad = |edit: &dyn Fn(&mut serde_json::Value)| {
        let mut v = sample();
        edit(&mut v);
        recipe(v).validate().unwrap_err()
    };
    assert!(bad(&|v| v["start_url"] = json!("/login")).contains("start address"));
    assert!(bad(&|v| v["start_url"] = json!("javascript:alert(1)")).contains("start address"));
    assert!(bad(&|v| v["steps"] = json!([])).contains("no steps"));
    assert!(bad(&|v| v["signed_in"] = json!({})).contains("role, text or css"));
    assert!(bad(&|v| v["steps"][2]["selector"] = json!({})).contains("step 3"));
    assert!(bad(&|v| v["steps"][3]["then"][0]["selector"] = json!({})).contains("step 4"));
    assert!(bad(&|v| v["steps"][3]["within_ms"] = json!(0)).contains("within_ms"));
    assert!(bad(&|v| v["allowed_origins"] = json!(["not an origin"])).contains("not an origin"));
    assert!(bad(&|v| v["allowed_origins"] = json!(["https://x.example/path"])).contains("https://x.example/path"));
    assert!(bad(&|v| v["session_minutes"] = json!(0)).contains("session_minutes"));
    // A backslash or hidden whitespace inside the start address or an
    // allowed origin cannot be read as an origin at all (see
    // `origin_of_ends_the_authority_at_a_backslash_like_a_browser_does`
    // and `origin_of_refuses_an_address_with_hidden_characters_inside`),
    // so both fail validation with a sensible message rather than being
    // silently accepted.
    assert!(bad(&|v| v["start_url"] = json!("https://hr.example.internal/\tlogin")).contains("start address"));
    assert!(bad(&|v| v["allowed_origins"] = json!(["https://hr.example\t.internal"])).contains("not an origin"));
}

#[test]
fn origins_are_normalised_and_the_start_address_is_always_allowed() {
    assert_eq!(origin_of("https://HR.Example.internal/login?x=1#y").as_deref(), Some("https://hr.example.internal"));
    assert_eq!(origin_of("http://user:pw@127.0.0.1:8080/a").as_deref(), Some("http://127.0.0.1:8080"));
    assert_eq!(origin_of("file:///C:/x/page.html").as_deref(), Some("file://"));
    assert_eq!(origin_of("javascript:alert(1)"), None);
    assert_eq!(origin_of("/relative"), None);
    assert_eq!(origin_of("https:///nohost"), None);

    let mut v = sample();
    v["allowed_origins"] = json!(["https://sso.example.internal", "HTTPS://HR.example.internal"]);
    assert_eq!(
        recipe(v).origins(),
        vec!["https://hr.example.internal".to_string(), "https://sso.example.internal".to_string()]
    );
}

#[test]
fn an_allowed_origin_may_be_written_with_its_default_port() {
    let mut v = sample();
    v["allowed_origins"] = json!(["https://sso.example.internal:443", "http://intranet.example.internal:80"]);
    let r = recipe(v);
    r.validate().expect("a default port is the same origin");
    let origins = r.origins();
    assert!(origins.contains(&"https://sso.example.internal".to_string()), "{origins:?}");
    assert!(origins.contains(&"http://intranet.example.internal".to_string()), "{origins:?}");
    // A path is still refused.
    let mut bad = sample();
    bad["allowed_origins"] = json!(["https://sso.example.internal:443/login"]);
    assert!(recipe(bad).validate().is_err());
}

/// A browser treats `\` as `/` in an http(s) authority, so the origin
/// check has to end the authority there too, or an address like
/// `https://evil.example\@hr.example.internal/` - which a browser sends
/// to `evil.example`, path `/@hr.example.internal/` - would be read by
/// this function as the allowed origin `hr.example.internal` and let
/// through what the browser actually sends somewhere else entirely.
#[test]
fn origin_of_ends_the_authority_at_a_backslash_like_a_browser_does() {
    assert_eq!(
        origin_of("https://evil.example\\@hr.example.internal/").as_deref(),
        Some("https://evil.example")
    );
    assert_eq!(
        origin_of("https://hr.example.internal\\@evil.example/").as_deref(),
        Some("https://hr.example.internal"),
        "that is where a browser actually goes"
    );
}

/// An explicit default port is the same origin as none, exactly as a
/// browser treats it - but a non-default port is still its own origin.
#[test]
fn origin_of_drops_only_the_schemes_own_default_port() {
    assert_eq!(origin_of("https://host:443/x"), origin_of("https://host/x"));
    assert_eq!(origin_of("https://host/x").as_deref(), Some("https://host"));
    assert_eq!(origin_of("http://host:80/x"), origin_of("http://host/x"));
    assert_eq!(origin_of("http://host/x").as_deref(), Some("http://host"));
    assert_eq!(origin_of("https://host:8443/x").as_deref(), Some("https://host:8443"));
    // The other scheme's default port is not dropped.
    assert_eq!(origin_of("http://host:443/x").as_deref(), Some("http://host:443"));
    assert_eq!(origin_of("https://host:80/x").as_deref(), Some("https://host:80"));
}

/// Browsers silently strip a tab, CR or LF from inside an address before
/// using it, and other control characters and whitespace inside an
/// address mean the address does not read the way it is written either.
/// Refusing to name an origin for any of these is the fail-closed answer.
#[test]
fn origin_of_refuses_an_address_with_hidden_characters_inside() {
    assert_eq!(origin_of("https://hr.example.internal/\tlogin"), None);
    assert_eq!(origin_of("https://hr.example.internal/\nlogin"), None);
    assert_eq!(origin_of("https://hr.example.internal/ login"), None);
}

#[test]
fn placeholders_are_filled_in_for_one_account_everywhere_they_appear() {
    let account = Account { key: "admin".into(), label: "Admin".into(), username: "kim".into(), password: "p\"w".into(), password_source: None };
    let mut v = sample();
    v["steps"][3]["then"] = json!([{ "kind": "fill", "selector": "#again", "value": "{{password}}" }]);
    let steps = for_account(&recipe(v).steps, &account);
    let text = serde_json::to_string(&steps).unwrap();
    // The password is p"w, which JSON writes as p\"w.
    assert_eq!(text.matches("p\\\"w").count(), 2, "the password belongs in both fills: {text}");
    assert!(text.contains("kim") && !text.contains("{{"), "{text}");
    assert!(has_placeholder("x {{password}}") && has_placeholder("{{username}}") && !has_placeholder("plain"));
}

/// The sign-in fill that gets the password is marked, so the Auto Test
/// browser's label hides it wherever it runs (a trial included); the user
/// name's fill is not.
#[test]
fn the_fill_that_gets_the_password_is_marked_sensitive() {
    let account = Account { key: "admin".into(), label: "Admin".into(), username: "kim".into(), password: "pw-1".into(), password_source: None };
    let steps = for_account(&recipe(sample()).steps, &account);
    let mut marks = vec![];
    for step in &steps {
        if let RecipeStep::Do(v2_lib::browser::actions::Action::Fill { value, sensitive, .. }) = step {
            marks.push((value.clone(), *sensitive));
        }
    }
    assert!(marks.contains(&("pw-1".to_string(), true)), "{marks:?}");
    assert!(marks.contains(&("kim".to_string(), false)), "{marks:?}");
}

#[test]
fn a_recipe_is_saved_per_project() {
    let dir = tempfile::tempdir().unwrap();
    let slug = project_slug("Acme Corp", "Web/Portal");
    // The readable part is unchanged; an 8-hex-digit hash is appended so
    // two projects that read the same never share a file (see
    // `two_look_alike_names_never_share_a_slug`).
    assert!(slug.starts_with("acme-corp__web-portal-"), "{slug}");
    assert_eq!(slug.len(), "acme-corp__web-portal-".len() + 8, "{slug}");
    assert!(load_recipe(dir.path(), "Acme", "Web").unwrap().is_none());
    let r = recipe(sample());
    save_recipe(dir.path(), "Acme", "Web", &r).unwrap();
    assert_eq!(load_recipe(dir.path(), "Acme", "Web").unwrap(), Some(r.clone()));
    assert!(load_recipe(dir.path(), "Acme", "Other").unwrap().is_none());
    assert!(dir.path().join("projects").join(format!("{}.json", project_slug("Acme", "Web"))).is_file());
    // An invalid recipe is refused and the saved one stays.
    let mut broken = r.clone();
    broken.steps.clear();
    assert!(save_recipe(dir.path(), "Acme", "Web", &broken).is_err());
    assert_eq!(load_recipe(dir.path(), "Acme", "Web").unwrap(), Some(r));
}

/// `PHR Cloud`, `PHR-Cloud` and `PHR_Cloud` all read the same
/// (`phr-cloud`) once punctuation is folded to a hyphen - the whole point
/// of the appended hash is that they must not overwrite one another.
#[test]
fn two_look_alike_names_never_share_a_slug() {
    let a = project_slug("PHR Cloud", "X");
    let b = project_slug("PHR-Cloud", "X");
    let c = project_slug("PHR_Cloud", "X");
    assert_ne!(a, b);
    assert_ne!(b, c);
    assert_ne!(a, c);
}

/// Azure DevOps names are case-insensitive, so the same project under a
/// different case must still land in the one file it already has.
#[test]
fn the_same_name_in_different_case_gives_the_same_slug() {
    assert_eq!(project_slug("Acme", "Web"), project_slug("ACME", "WEB"));
    assert_eq!(project_slug("Acme", "Web"), project_slug("acme", "web"));
}

/// A name with no ASCII alphanumerics (here, entirely non-ASCII) must
/// still save and load - it reads as "x" but the hash keeps it distinct.
#[test]
fn a_non_ascii_name_saves_and_loads() {
    let dir = tempfile::tempdir().unwrap();
    let r = recipe(sample());
    save_recipe(dir.path(), "日本語", "組織", &r).unwrap();
    assert_eq!(load_recipe(dir.path(), "日本語", "組織").unwrap(), Some(r));
    let slug = project_slug("日本語", "組織");
    assert!(slug.starts_with("x__x-"), "{slug}");
}

/// A recipe cannot name `sign_in` as one of its own steps - it IS the
/// sign-in, so a step that tries to change account mid-recipe makes no
/// sense.
#[test]
fn a_recipe_may_not_contain_sign_in() {
    let mut v = sample();
    v["steps"][2] = json!({ "kind": "sign_in", "account": "admin" });
    assert!(recipe(v).validate().unwrap_err().contains("sign_in"));
}

/// A placeholder is only ever filled in for a fill's own VALUE - anywhere
/// else it is left literal, which is a recipe that looks right and does
/// nothing. Save must refuse it there instead.
#[test]
fn a_placeholder_is_refused_anywhere_but_a_fills_value() {
    // In a navigate url.
    let mut v = sample();
    v["steps"][2] = json!({ "kind": "navigate", "url": "https://hr.example.internal/{{username}}" });
    let err = recipe(v).validate().unwrap_err();
    assert!(err.contains("step 3") && err.contains("belongs only in a fill's value"), "{err}");

    // In a fill's own selector - its VALUE is the one place this is fine.
    let mut v = sample();
    v["steps"][0]["selector"] = json!({ "css": "#{{username}}" });
    let err = recipe(v).validate().unwrap_err();
    assert!(err.contains("step 1") && err.contains("belongs only in a fill's value"), "{err}");

    // In an expectation.
    let mut v = sample();
    v["steps"][2] = json!({ "kind": "check_text", "value": "welcome {{username}}" });
    let err = recipe(v).validate().unwrap_err();
    assert!(err.contains("step 3") && err.contains("belongs only in a fill's value"), "{err}");

    // Inside a when_visible's own `then` actions too.
    let mut v = sample();
    v["steps"][3]["then"][0] = json!({ "kind": "click", "selector": { "css": "#{{password}}" } });
    let err = recipe(v).validate().unwrap_err();
    assert!(err.contains("step 4") && err.contains("belongs only in a fill's value"), "{err}");

    // A fill's VALUE is exactly where a placeholder belongs.
    assert!(recipe(sample()).validate().is_ok());
}

// ------------------------------------------------------------ after_sign_in

fn with_after(after: serde_json::Value) -> serde_json::Value {
    let mut v = sample();
    v["after_sign_in"] = after;
    v
}

/// PeoplesHR draws its menu list closed in a fresh browser and opens it
/// only from an unlabelled icon that toggles - so what a project needs
/// after signing in is "click it if it is closed", in the recipe's own
/// vocabulary (2026-09-25).
#[test]
fn after_sign_in_takes_the_recipes_steps_and_is_optional() {
    let menu = with_after(json!([
        { "kind": "when_visible", "selector": { "css": "#sidebar-toggle-menu:not(.active)" }, "within_ms": 1500,
          "then": [ { "kind": "click", "selector": { "css": "#sidebar-toggle-menu" } } ] }
    ]));
    let r = recipe(menu);
    assert_eq!(r.after_sign_in.len(), 1);
    assert!(r.validate().is_ok(), "{:?}", r.validate());

    // A recipe written before the field existed still loads, and one that
    // does not use it saves exactly as it did.
    let old = recipe(sample());
    assert!(old.after_sign_in.is_empty());
    assert!(old.validate().is_ok());
    let saved = serde_json::to_value(&old).unwrap();
    assert!(saved.get("after_sign_in").is_none(), "{saved}");
}

#[test]
fn after_sign_in_is_validated_like_the_steps() {
    let bad = |after: serde_json::Value| recipe(with_after(after)).validate().unwrap_err();

    // An empty list is fine: it is optional.
    assert!(recipe(with_after(json!([]))).validate().is_ok());

    let why = bad(json!([{ "kind": "click", "selector": {} }]));
    assert!(why.contains("after_sign_in step 1"), "{why}");

    let why = bad(json!([{ "kind": "when_visible", "selector": "#x", "within_ms": 0, "then": [] }]));
    assert!(why.contains("after_sign_in step 1") && why.contains("within_ms"), "{why}");

    let why = bad(json!([{ "kind": "sign_in", "account": "hr.admin" }]));
    assert!(why.contains("after_sign_in step 1"), "{why}");

    // The login is filled in for the recipe's own steps only; here a
    // placeholder would be typed as the literal text - so it is refused.
    let why = bad(json!([
        { "kind": "click", "selector": { "css": "#ok" } },
        { "kind": "fill", "selector": { "css": "#pin" }, "value": "{{password}}" }
    ]));
    assert!(why.contains("after_sign_in step 2") && why.contains("{{password}}"), "{why}");
}

// ---------------------------------------------------------------- the built-in recipe
//
// Owner ruling (2026-10-02): a project with no saved recipe signs in with
// the one this app ships, at the active environment's site address. The
// address never comes from the recipe.

/// The recipe exactly as the owner approved it, with no address.
fn approved_builtin() -> serde_json::Value {
    json!({
      "steps": [
        { "kind": "when_visible", "selector": { "css": "#btnCookieClose" }, "within_ms": 3000,
          "then": [ { "kind": "click", "selector": { "css": "#btnCookieClose" } } ] },
        { "kind": "fill", "selector": { "role": "textbox", "name": "Username" }, "value": "{{username}}" },
        { "kind": "fill", "selector": { "css": "#txtpassword" }, "value": "{{password}}" },
        { "kind": "click", "selector": { "role": "button", "name": "Login to Continue" } },
        { "kind": "wait_for", "selector": { "css": "#sidebar-toggle-menu" }, "timeout_ms": 30000 },
        { "kind": "when_visible", "selector": { "role": "button", "name": "Continue here" }, "within_ms": 3000,
          "then": [ { "kind": "click", "selector": { "role": "button", "name": "Continue here" } } ] }
      ],
      "after_sign_in": [
        { "kind": "when_visible", "selector": { "css": "#btnCookieClose" }, "within_ms": 4000,
          "then": [ { "kind": "click", "selector": { "css": "#btnCookieClose" } } ] },
        { "kind": "when_visible", "selector": { "css": ".bootbox.modal.show .modal-footer button" }, "within_ms": 4000,
          "then": [ { "kind": "click", "selector": { "css": ".bootbox.modal.show .modal-footer button" } } ] },
        { "kind": "when_visible", "selector": { "css": "#sidebar-toggle-menu:not(.active)" }, "within_ms": 5000,
          "then": [ { "kind": "click", "selector": { "css": "#sidebar-toggle-menu" } } ] }
      ],
      "close_when_shown": [
        { "name": "cookie banner", "shown": { "css": "#cookieBanner.show" }, "close": { "css": "#btnCookieClose" } },
        { "name": "page load error", "error": true,
          "shown": { "css": ".bootbox.bootbox-alert", "has_text": "while loading the page" },
          "close": [ { "css": ".bootbox.bootbox-alert", "has_text": "while loading the page" }, { "css": ".bootbox-accept" } ] }
      ],
      "wait_while_shown": [
        { "name": "page loader", "shown": { "css": "#ehrmLoader" } },
        { "name": "floor plan busy overlay", "shown": { "css": "#fp-page-busy" } }
      ],
      "modes": [
        { "name": "Admin",
          "shown": { "css": "a.phr-switch-mode[href*=\"mode=sshr\"]" },
          "switch": { "css": "a.phr-switch-mode[href*=\"mode=ehrm\"]" } },
        { "name": "Self Service",
          "shown": { "css": "a.phr-switch-mode[href*=\"mode=ehrm\"]" },
          "switch": { "css": "a.phr-switch-mode[href*=\"mode=sshr\"]" } }
      ],
      "home_ready": { "shown": { "css": "#pageHtmlContainer:has(> *), #divPageIFrame" }, "within_ms": 30000 },
      "menu_preferences": {
        "open": [ { "css": ".dropdown:has(#toggleBtn) [data-bs-toggle=\"dropdown\"]" }, { "css": "#toggleBtn" } ],
        "close": { "css": "#preferencesOffcanvas [data-bs-dismiss=\"offcanvas\"]" },
        "settings": [ { "name": "Group Menu Items", "control": { "css": "#SectionWiseMode" }, "on": true } ],
        "read_closed": true
      },
      "signed_in": { "css": "#sidebar-toggle-menu" },
      "password_reset": { "path_contains": "/security/PasswordReset", "field": { "css": "#txtOldPassword" } },
      "allowed_origins": [],
      "session_minutes": 480
    })
}

/// The active environment at `root` given `address` as its site address.
fn set_site_address(root: &std::path::Path, address: &str) {
    let mut env = v2_lib::environments::active(root).unwrap();
    env.start_url = address.into();
    let known = vec![env.db_id.clone()];
    v2_lib::environments::save_env(root, env, &known).unwrap();
}

#[test]
fn the_built_in_recipe_is_the_approved_one_and_carries_no_address() {
    use v2_lib::autorun::recipe::{builtin_recipe, BUILTIN_RECIPE_JSON};
    let r = builtin_recipe();
    assert_eq!(r.start_url, "", "the address comes from the environment, never the recipe");
    assert!(!BUILTIN_RECIPE_JSON.contains("start_url"), "{BUILTIN_RECIPE_JSON}");
    assert!(!BUILTIN_RECIPE_JSON.contains("http"), "{BUILTIN_RECIPE_JSON}");
    assert!(r.allowed_origins.is_empty());

    let mut expected = approved_builtin();
    expected["start_url"] = json!("");
    assert_eq!(r, recipe(expected), "the shipped recipe is the approved one, step for step");
}

/// The cookie bar comes back whenever a case reuses a saved session, which
/// never shows the login page: the built-in recipe closes it after EVERY
/// sign-in, first, with the x - never Accept All, so a run records no
/// consent (docs/autorun/cookie-banner-recipe.md).
#[test]
fn the_built_in_recipe_closes_the_cookie_bar_first_after_every_sign_in() {
    use v2_lib::autorun::recipe::builtin_recipe;
    let r = builtin_recipe();
    let first = serde_json::to_value(&r.after_sign_in[0]).unwrap();
    assert_eq!(
        first,
        json!({ "kind": "when_visible", "selector": { "css": "#btnCookieClose" }, "within_ms": 4000,
                "then": [ { "kind": "click", "selector": { "css": "#btnCookieClose" } } ] })
    );
    assert_eq!(r.after_sign_in.len(), 3, "the two existing entries stay");
    let all = serde_json::to_string(&r).unwrap();
    assert!(!all.contains("AcceptAll"), "{all}");
}

#[test]
fn the_built_in_recipe_validates_once_an_address_is_filled() {
    use v2_lib::autorun::recipe::builtin_recipe;
    let mut r = builtin_recipe();
    assert!(r.validate().is_err(), "no address yet");
    r.start_url = "https://hr.example.internal/".into();
    r.validate().unwrap();
    // The login is filled in only in `steps`; `after_sign_in` holds none.
    let after = serde_json::to_string(&r.after_sign_in).unwrap();
    assert!(!has_placeholder(&after), "{after}");
}

#[test]
fn with_no_saved_recipe_the_built_in_signs_in_at_the_environment_address() {
    use v2_lib::autorun::recipe::{builtin_recipe, load_effective_recipe};
    let dir = tempfile::tempdir().unwrap();
    set_site_address(dir.path(), "https://people.example.org/");
    let r = load_effective_recipe(dir.path(), "Acme", "Web").unwrap();
    let mut expected = builtin_recipe();
    expected.start_url = "https://people.example.org/".into();
    assert_eq!(r, expected);
    assert!(load_recipe(dir.path(), "Acme", "Web").unwrap().is_none(), "nothing is saved");
}

#[test]
fn with_no_saved_recipe_and_no_address_the_sign_in_is_refused() {
    use v2_lib::autorun::recipe::{load_effective_recipe, NO_SITE_ADDRESS};
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        NO_SITE_ADDRESS,
        "set the site address first - Auto Test, Setup, Site address - or copy this environment's Auto Test data from another one in Edit environments on the AI Bridge tab"
    );
    assert_eq!(load_effective_recipe(dir.path(), "Acme", "Web").unwrap_err(), NO_SITE_ADDRESS);
    let refused = v2_lib::autorun::signin::prepare(dir.path(), "Acme", "Web", "hr.sup").unwrap_err();
    assert_eq!(refused, NO_SITE_ADDRESS, "the sign-in says the same, before any account is looked up");
}

#[test]
fn a_saved_recipe_wins_over_the_built_in() {
    use v2_lib::autorun::recipe::load_effective_recipe;
    let dir = tempfile::tempdir().unwrap();
    let saved = recipe(sample());
    save_recipe(dir.path(), "Acme", "Web", &saved).unwrap();
    // No environment address: the saved recipe's own sign-in and address. It
    // is signed in the built-in's way, so it has the built-in's rules too.
    let r = load_effective_recipe(dir.path(), "Acme", "Web").unwrap();
    assert_eq!((&r.start_url, &r.steps, &r.allowed_origins), (&saved.start_url, &saved.steps, &saved.allowed_origins));
    // With one: the saved recipe's steps, at the environment's address.
    set_site_address(dir.path(), "https://people.example.org/");
    let r = load_effective_recipe(dir.path(), "Acme", "Web").unwrap();
    assert_eq!(r.start_url, "https://people.example.org/");
    assert_eq!(r.steps, saved.steps);
    assert_eq!(r.signed_in, saved.signed_in);
}


/// A dialog a step expects is a case's check: a sign-in recipe refuses
/// `expect_dialog`, at the top level and inside a guard.
#[test]
fn a_recipe_cannot_expect_a_dialog() {
    let want = "a sign-in recipe cannot contain expect_dialog - it belongs in a case script";
    let top = recipe(json!({
        "start_url": "https://hr.example.internal/login",
        "steps": [ { "kind": "expect_dialog", "answer": "accept" } ],
        "signed_in": { "css": "#marker" }
    }));
    let why = top.validate().unwrap_err();
    assert!(why.contains(want), "{why}");
    let guarded = recipe(json!({
        "start_url": "https://hr.example.internal/login",
        "steps": [ { "kind": "when_visible", "selector": { "css": "#banner" }, "within_ms": 2000,
                     "then": [ { "kind": "expect_dialog", "answer": "dismiss" } ] } ],
        "signed_in": { "css": "#marker" }
    }));
    let why = guarded.validate().unwrap_err();
    assert!(why.contains(want), "{why}");
}

/// A sign-in recipe is not a case script: `when_hidden` is refused there,
/// as a step and inside a `when_visible`'s `then`, with one sentence.
#[test]
fn a_recipe_holding_a_when_hidden_is_refused() {
    use v2_lib::autorun::recipe::RECIPE_NO_WHEN_HIDDEN;
    let hidden = json!({ "kind": "when_hidden", "selector": { "css": "#late" }, "within_ms": 500,
                         "then": [ { "kind": "click", "selector": { "css": "#apply" } } ] });
    let refusal = |v: serde_json::Value| -> String {
        match serde_json::from_value::<SignInRecipe>(v) {
            Err(e) => e.to_string(),
            Ok(r) => r.validate().expect_err("a recipe with a when_hidden was accepted"),
        }
    };
    let mut as_step = sample();
    as_step["steps"][3] = hidden.clone();
    assert!(refusal(as_step).contains(RECIPE_NO_WHEN_HIDDEN));
    let mut in_then = sample();
    in_then["steps"][3]["then"] = json!([hidden]);
    assert!(refusal(in_then).contains(RECIPE_NO_WHEN_HIDDEN));
}

#[test]
fn a_recipe_without_the_in_menu_flag_loads_and_is_written_without_it() {
    let r = recipe(sample());
    assert!(!r.signed_in_in_menu);
    assert!(serde_json::to_value(&r).unwrap().get("signed_in_in_menu").is_none());
    assert!(matches!(r.signed_in_check(), Check::Visible));
    let mut v = sample();
    v["signed_in_in_menu"] = json!(true);
    let r = recipe(v);
    assert!(r.signed_in_in_menu);
    assert_eq!(serde_json::to_value(&r).unwrap()["signed_in_in_menu"], json!(true));
    assert!(matches!(r.signed_in_check(), Check::Present));
}

#[test]
fn a_reset_page_without_a_current_field_needs_its_new_field() {
    let mut r = recipe(sample());
    r.password_reset = Some(
        serde_json::from_value(json!({ "path_contains": "/account/change", "field": { "css": "#newPwd" }, "no_current_password": true }))
            .unwrap(),
    );
    assert_eq!(
        r.validate().unwrap_err(),
        "password_reset: a page with no current password field names its new password field (new)"
    );
    r.password_reset.as_mut().unwrap().new = Some(serde_json::from_value(json!({ "css": "#newPwd" })).unwrap());
    assert!(r.validate().is_ok());
    // Old files read unchanged and write without the flag.
    let old: PasswordResetPage = serde_json::from_value(json!({ "path_contains": "/x", "field": { "css": "#o" } })).unwrap();
    assert!(!old.no_current_password);
    assert!(!serde_json::to_string(&old).unwrap().contains("no_current_password"));
}

// ------------------------------------ the built-in's rules in a saved recipe

const RULES: [&str; 5] = ["modes", "close_when_shown", "wait_while_shown", "menu_preferences", "home_ready"];

/// The sample sign-in, recorded in the same application as the built-in: it
/// has the built-in's signed-in check and none of its rules.
fn same_application() -> SignInRecipe {
    let mut v = sample();
    v["signed_in"] = json!({ "css": "#sidebar-toggle-menu" });
    for rule in RULES {
        v.as_object_mut().unwrap().remove(rule);
    }
    recipe(v)
}

/// A rule of each kind that is not the built-in's.
fn own_rules() -> serde_json::Value {
    json!({
        "modes": [
            { "name": "Manager", "shown": { "css": "#m" }, "switch": { "css": "#to-m" } },
            { "name": "Staff", "shown": { "css": "#s" }, "switch": { "css": "#to-s" } }
        ],
        "close_when_shown": [ { "name": "tour", "shown": { "css": "#tour" }, "close": { "css": "#tour-x" } } ],
        "wait_while_shown": [ { "name": "spinner", "shown": { "css": "#spin" } } ],
        "menu_preferences": {
            "open": [ { "css": "#me" } ],
            "close": { "css": "#x" },
            "settings": [ { "name": "Compact", "control": { "css": "#c" }, "on": false } ]
        },
        "home_ready": { "shown": { "css": "#home" }, "within_ms": 5000 }
    })
}

#[test]
fn a_saved_recipe_of_the_same_application_gets_the_built_in_rules_it_lacks() {
    use v2_lib::autorun::recipe::{builtin_recipe, load_effective_recipe};
    let built = serde_json::to_value(builtin_recipe()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let saved = same_application();
    save_recipe(dir.path(), "Acme", "Web", &saved).unwrap();
    let file = std::fs::read_to_string(dir.path().join("projects").join(format!("{}.json", project_slug("Acme", "Web")))).unwrap();

    // With and without an address on the environment.
    for address in ["", "https://people.example.org/"] {
        set_site_address(dir.path(), address);
        let got = serde_json::to_value(load_effective_recipe(dir.path(), "Acme", "Web").unwrap()).unwrap();
        for rule in RULES {
            assert!(!got[rule].is_null(), "{rule} is missing");
            assert_eq!(got[rule], built[rule], "{rule}");
        }
        assert_eq!(got["steps"], serde_json::to_value(&saved.steps).unwrap(), "the saved sign-in is its own");
    }

    // Nothing was written, and whoever reads the saved file sees none of it.
    let after = std::fs::read_to_string(dir.path().join("projects").join(format!("{}.json", project_slug("Acme", "Web")))).unwrap();
    assert_eq!(after, file);
    let raw = load_recipe(dir.path(), "Acme", "Web").unwrap().unwrap();
    assert_eq!(raw, saved);
    // A draft laid over it (a proposal) carries none of it either.
    let merged = v2_lib::autorun::signin_proposal::merge(&saved, Some(&raw));
    assert_eq!(merged, saved);
}

#[test]
fn a_saved_rule_wins_over_the_built_in_one() {
    use v2_lib::autorun::recipe::load_effective_recipe;
    let own = own_rules();
    for rule in RULES {
        let dir = tempfile::tempdir().unwrap();
        let mut v = serde_json::to_value(same_application()).unwrap();
        v[rule] = own[rule].clone();
        save_recipe(dir.path(), "Acme", "Web", &recipe(v)).unwrap();
        let got = serde_json::to_value(load_effective_recipe(dir.path(), "Acme", "Web").unwrap()).unwrap();
        assert_eq!(got[rule], own[rule], "{rule} is the saved one");
        for other in RULES.iter().filter(|o| **o != rule) {
            assert!(!got[*other].is_null(), "{other} is still filled in beside {rule}");
        }
    }
}

#[test]
fn another_applications_recipe_gets_no_rules() {
    use v2_lib::autorun::recipe::load_effective_recipe;
    let dir = tempfile::tempdir().unwrap();
    let mut v = serde_json::to_value(same_application()).unwrap();
    v["signed_in"] = json!({ "css": "#user-menu" });
    let saved = recipe(v);
    save_recipe(dir.path(), "Acme", "Web", &saved).unwrap();
    assert_eq!(load_effective_recipe(dir.path(), "Acme", "Web").unwrap(), saved);
}

#[test]
fn home_ready_is_checked() {
    let with = |home: serde_json::Value| {
        let mut v = sample();
        v["home_ready"] = home;
        recipe(v).validate()
    };
    for ms in [1_000, 60_000] {
        with(json!({ "shown": { "css": "#home" }, "within_ms": ms })).unwrap();
    }
    for ms in [0, 999, 60_001] {
        let why = with(json!({ "shown": { "css": "#home" }, "within_ms": ms })).unwrap_err();
        assert!(why.starts_with("home_ready: within_ms must be from 1000 to 60000"), "{why}");
    }
    let why = with(json!({ "shown": { "css": "" }, "within_ms": 5000 })).unwrap_err();
    assert!(why.starts_with("home_ready: \"shown\" - "), "{why}");
    let why = with(json!({ "shown": { "css": "#{{username}}" }, "within_ms": 5000 })).unwrap_err();
    assert!(why.starts_with("home_ready: {{username}}"), "{why}");
}

#[test]
fn the_new_fields_are_absent_when_unused() {
    let mut v = sample();
    v["close_when_shown"] = json!([ { "name": "tour", "shown": { "css": "#tour" }, "close": { "css": "#x" }, "error": false } ]);
    v["menu_preferences"] = own_rules()["menu_preferences"].clone();
    v["menu_preferences"]["read_closed"] = json!(false);
    let out = serde_json::to_string(&recipe(v)).unwrap();
    for field in ["\"error\"", "read_closed", "home_ready"] {
        assert!(!out.contains(field), "{field} in {out}");
    }
}
