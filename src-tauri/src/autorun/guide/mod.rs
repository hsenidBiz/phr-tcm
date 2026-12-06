//! What an AI assistant reads before writing an action script.
//!
//! The assistant writing these scripts can usually see the test case
//! (through the bridge), the live application (through discovery and the
//! page tools), the database, and often the application's code as well,
//! since it is a coding assistant opened in that repo. The code is the
//! trap this guide exists to close: an assistant that asserts what the
//! code currently does has written a mirror, not a test, and locators
//! read from it are guesses. Scripts are written from what the live app
//! showed, and the save check (`seen_check`) refuses any locator it never
//! saw.
//!
//! So the guide is mostly about which source is allowed to decide what.

/// Every `kind` the runner's executor understands, in the order the guide
/// introduces them. Kept in step with `browser::actions::Action` by hand;
/// `tests/suite/autorun_guide.rs` fails if this drifts from what serde emits.
pub const ACTION_KINDS: &[&str] = &[
    "navigate",
    "click",
    "fill",
    "select_option",
    "hover",
    "scroll",
    "wait_for",
    "check_text",
    "check_url",
    "remember_url",
    "remember_text",
    "expect_visible",
    "expect_hidden",
    "expect_text",
    "expect_text_moved",
    "expect_contains_text",
    "expect_count",
    "expect_attribute",
    "expect_style",
    "expect_enabled",
    "expect_disabled",
    "expect_checked",
    "expect_no_change",
    "sign_in",
    "upload",
    "expect_response",
    "api_request",
    "when_visible",
    "when_hidden",
    "repeat_while_visible",
    "expect_download",
    "expect_tab",
    "open_tab",
    "switch_tab",
    "close_tab",
    "expect_tab_closed",
    "drag",
    "expect_dialog",
    "expect_row",
    "expect_no_row",
    "expect_sorted",
    "expect_row_count",
    "expect_each",
    "expect_order",
    "expect_position",
    "expect_text_seen",
    "expect_no_message",
    "page_until",
    "use_component",
];

/// The guide body. Static: it documents a format, not live org data, so
/// unlike the test-case writing guide it needs no Azure DevOps client and
/// works before anyone has signed in.
///
/// This is the constant an assistant gets from `get_guide` (topic autorun) and
/// `GET /autorun-guide`. The route (`ai_bridge::autorun_guide_with_quirks`)
/// appends a real `## Known quirks of this application` section when the
/// project has any on file - this constant only mentions that it will, so
/// a person editing this Markdown by hand can never also go stale on a
/// live project's quirks.
///
/// It opens with the Quick rules (`quick_rules`), the same text
/// `get_guide` (topic autorun) with `quick: true` answers on its own.
pub fn autorun_guide() -> String {
    let mut out = String::from("# Writing an Auto Test action script\n\n");
    out.push_str(&quick_rules());
    out.push('\n');
    out.push_str(&crate::browser::viewport::size_in_force(GUIDE_BODY));
    out.push_str(&actions_at_a_glance());
    out
}

/// The guide's one-page list of every action kind with a valid example of
/// its fields, built from `action_help::example_for`, the examples a refused
/// action shows, so the list cannot drift from them.
pub fn actions_at_a_glance() -> String {
    let mut out = String::from(
        "
## Every action at a glance

One valid example of each action kind, with its field names; the same examples a refused action shows. Copy one and change the values.

",
    );
    for kind in super::action_help::kinds() {
        if let Some(example) = super::action_help::example_for(kind) {
            out.push_str(&format!("- `{example}`
"));
        }
    }
    out
}

/// The `##` section titles of `guide` (the live guide, its project
/// sections included), in order.
pub fn section_titles(guide: &str) -> Vec<&str> {
    guide.lines().filter_map(|l| l.strip_prefix("## ")).map(str::trim).collect()
}

/// What `get_guide` (topic autorun) with `section` answers: the Quick rules, then
/// the one `##` section of `guide` whose title is `title` (case and the
/// space around it ignored), down to the next `##` heading, its `###`
/// parts included. The Quick rules asked for by name come once. An
/// unknown title is refused with every title there is, one to a line.
pub fn guide_section(guide: &str, title: &str) -> Result<String, String> {
    let want = title.trim().to_lowercase();
    let lines: Vec<&str> = guide.lines().collect();
    let at = lines.iter().position(|l| l.strip_prefix("## ").is_some_and(|t| t.trim().to_lowercase() == want));
    let Some(at) = at else {
        let titles: Vec<String> = section_titles(guide).iter().map(|t| format!("- {t}")).collect();
        return Err(format!("The guide has no section called \"{}\". Its sections are:\n{}", title.trim(), titles.join("\n")));
    };
    let end = lines[at + 1..].iter().position(|l| l.starts_with("## ")).map_or(lines.len(), |e| at + 1 + e);
    let section = lines[at..end].join("\n");
    let quick = quick_rules();
    if lines[at].trim() == "## Quick rules" {
        return Ok(quick);
    }
    Ok(format!("{}\n\n{}\n", quick.trim_end(), section.trim_end()))
}

/// What `get_guide` (topic autorun) answers with no other arguments: `quick` (the Quick
/// rules and the project's live sections, as `quick: true` answers them),
/// then every `##` section title of `full` (the live guide) and how to ask
/// for one. The whole guide is too long for one answer, so it is sent only
/// when asked for with `full: true`.
pub fn guide_overview(quick: &str, full: &str) -> String {
    let titles: Vec<String> = section_titles(full).iter().map(|t| format!("- {t}")).collect();
    format!(
        "{}\n\n## Sections of the full guide\n\nThis answer is the Quick rules and this project's live sections. Ask for one section of the guide with `section` (its title, case ignored), or for the whole guide with `full` true (it is long):\n\n{}\n",
        quick.trim_end(),
        titles.join("\n")
    )
}

/// The Quick rules section alone: what `get_guide` (topic autorun) with
/// `quick: true` answers before the project's live sections. Every rule
/// here is also in the full guide, in the section it belongs to;
/// `tests/suite/autorun_guide.rs` holds the two together.
pub fn quick_rules() -> String {
    quick_rules_with(crate::modules::on(crate::modules::Module::Seeder))
}

/// The Quick rules, with the one line about performance cycles only while
/// the Seeder module is on (`seeder_on`): a machine that is not offered the
/// module is never told it exists.
pub fn quick_rules_with(seeder_on: bool) -> String {
    let mut out = QUICK_RULES.to_string();
    if seeder_on {
        out.push_str(SEEDER_QUICK_RULE);
    }
    out
}

pub const SEEDER_QUICK_RULE: &str = "- Performance cycles you make must carry the tag from get_cycle_cleanup (scripts: cleanup pms_cycles); TCM deletes them when you finish.\n";

/// What `get_guide` (topic seeder) answers: how a script or a discovery that
/// makes PMS performance cycles gets them deleted afterwards.
pub fn seeder_guide() -> String {
    SEEDER_GUIDE.to_string()
}

const SEEDER_GUIDE: &str = r##"# Cleaning up performance cycles

A case or a discovery that creates PMS performance cycles can have them deleted afterwards. TCM deletes only the cycles whose names end in a tag it issued itself; nothing else is ever touched, and this is never for another module's data.

## In a script

- Opt the script in with `cleanup: ["pms_cycles"]` when it makes performance cycles. Without it nothing is cleaned up. A script that opted in must use `{{run.tag}}` at least once.
- Name each cycle `{{seeder.cycle_prefix}}TCM <words> {{run.tag}}`: the site's prefix, `TCM `, anything you like, then the run's tag as the last word. The placeholders work only in a script that opted in.
- A case that opted in is Blocked, before any step, when the seeder is not ready (not a test environment, no key, not switched on for the site, not signed in).
- The clean-up runs after the case, however it ended.

## In a discovery or an explore session

- Call `get_cycle_cleanup` first. It says whether the seeder is up and gives this session's prefix, tag and an example name. Type that example name (or one that matches its `name_pattern`) when you create a cycle. If the status is not up, do not create cycles.
- Clean-up is automatic: when you end the discovery or explore session, close the browser or reset it, TCM deletes the cycles that carry your tag.
- `list_cleanup_cycles` lists the live cycles with a tag from this machine, marked this session's, another TCM case's or session's, or closed.
- To delete one by hand, call `delete_cleanup_cycle` with `dry_run: true` first, read the rows it would remove, then call it again without `dry_run`. It refuses any cycle whose name does not end in a tag TCM issued.

## Never

- Never put another module's data, or a person's own cycles, in a cycle named with a TCM tag.
- Never guess a tag: only the one `get_cycle_cleanup` gave you, or the run's `{{run.tag}}`.
"##;

const QUICK_RULES: &str = r##"## Quick rules

Not covered here: call `get_guide` (topic `autorun`) with a `section`, or `full` true. When `get_current_pbi` names a suite, read its cases with `get_suite_test_cases`.
- Discover the live app; never read the application's code to write scripts.
  A save refuses any locator the app has not seen. During a discovery with
  an area, `get_autorun_page` records what it shows as seen under that area.
- `discover_autorun_actions` with `actions` carries out up to 20 actions in order and answers the
  page once. If any would be refused, none runs. It stops at the first action that fails unless
  `stop_on_failure` is false, and ending the discovery stops it before its next action.
- Probe every final locator with `probe_autorun_locator`, exactly as it is
  written in the script, immediately before saving. Use full names, and
  probe `nth` locators exactly as written. Use `exact: true` when a name is
  part of another, such as "Continue" and "Save & Continue".
- After typing in a search box, wait for the list to settle (the other rows
  gone, the target visible) before clicking.
- Try a component with `use_component` and `draft` before
  `save_autorun_component`, then save it unchanged from the draft that worked.
- A step is either `unchecked` (no checks at all, and the reason) or
  checked, never both. A checked step lists what its checks leave out in an `unchecked` list of { item, why }. Check a ticked box with `expect_checked`, and any
  other state with `expect_attribute`, never by adding a state to its selector. `expect_text` reads an input's current value, so check a typed value at its own step with `expect_text` `equals`, never leave it Not checked. Say where something sits with `expect_position` (placement, and centred or aligned too), and a colour by name with `expect_style` `colour`, not a shade.
- A `{{fixture.*}}` or `{{setup.*}}` placeholder may stand in a name or a
  text, in a quoted attribute value, or next to fixed text in an id or
  class. `{{prefix}}` and `{{now:...}}` are refused.
- A picture: open it directly with the file reader. Never search the disk
  for a picture. Set `"no_save": true` on any script that works on a shared
  draft and must not change it. A repair can turn `no_save` on, never off.
- Your replays, discovery and resets share your browser and its sign-in. Other assistants may be working at the same
  time, each in a browser of its own. `end_autorun_discovery` frees it; `keep_browser: true` keeps it for your next replay or discovery; a replay to a failing step ends your own
  discovery first, keeping what it mapped. When the sign-in fails, the session expires or you reach a cap, stop and
  report to the person; never try again in a loop (a sign-in page that does not fit has its own rule: "When the sign-in page does not fit"). Name the `case_id` on every discovery call for a `no_save` case.
- `reset_autorun_browser` gives a clean page, sign-in kept. Use its
  `release: true` only for a broken browser (frozen, wrong account,
  session gone), never between replays. Never ask the person to restart the app.
- Test headers and cookies stay until removed or reset; do that before proving a fix.
- If a case creates, deletes, publishes or submits shared data, or needs the site in a particular
  state, mark it `changes` or `needs_unchanged`, reusing one name for one change across the PBI; a
  setting it needs at one value goes in `needs_state`. Then call `set_autorun_order` if an order is
  needed and report the order and any reset points. State needed before a run: a precondition.
- A request discovery saw that makes a case's starting state becomes an API
  template when the API template tools are on (template guide first, build it
  from the captured request, prove it); when they are off, list it under
  "API templates to make" in your summary.
- Every check's value (count, text, order, state) is the case's own, as written; never fit one to the
  page. If the app or its data differs, `report_case_divergence` and keep the case's value. `page_said`
  and "the app refused" are the app's own words; judge them against the case (`## Known validation rules`).
"##;

// The guide's Markdown, in reading order. Each file is whole `##` sections, so
// the files joined end to end are the guide text. They must stay LF (see
// `.gitattributes`): `include_str!` does not normalise line endings.
const GUIDE_BODY: &str = concat!(
    include_str!("01_actions_and_roles.md"),
    include_str!("02_dismissing_resetting_api.md"),
    include_str!("03_downloads_database_tables_tabs.md"),
    include_str!("04_environments_sign_in_preconditions.md"),
    include_str!("05_fixtures_state_and_checks.md"),
    include_str!("06_selectors_and_page.md"),
    include_str!("07_discovering_the_app.md"),
    include_str!("08_assistants_explore_components.md"),
    include_str!("09_saving_it.md"),
    include_str!("10_repairing_failed_scripts.md"),
);

/// The live half of "Environments": which environment is active right now
/// and whether it is marked as a test environment. Appended by the
/// routes (`ai_bridge`) after the constant, because it is read from disk
/// at the moment of the call and the constant cannot go stale on it. Only
/// the name, the address, the database as a person reads it (its label and
/// `<database> on <server>`) and the test flag - never an account, and
/// never the database's user, password or connection string. `database`
/// is the environment's, looked up by the caller: None with an id set says
/// it is not set up any more, and None with no id says it has none.
pub fn active_environment_section(
    env: &crate::environments::Environment,
    database: Option<&crate::db::DbDatabase>,
) -> String {
    let address = if env.start_url.trim().is_empty() {
        " It has no site address yet: a project with its own saved sign-in recipe signs in at that \
         recipe's address, and any other project cannot sign in."
            .to_string()
    } else {
        match crate::autorun::recipe::origin_of(&env.start_url) {
            Some(origin) => format!(" It signs in at {origin}."),
            None => String::new(),
        }
    };
    let db = match database {
        Some(d) if !d.database.is_empty() && !d.server.is_empty() => {
            format!(" Its database is \"{}\": {} on {}.", d.label, d.database, d.server)
        }
        Some(d) => format!(" Its database is \"{}\".", d.label),
        // An id the app no longer knows: it had one, and it was removed.
        None if !env.db_id.trim().is_empty() => " Its database is not set up any more.".to_string(),
        None => " It has no database set.".to_string(),
    };
    let passwords = if env.test_environment {
        "It is marked as a test environment."
    } else {
        "It is not marked as a test environment."
    };
    format!(
        "## The active environment\n\nThe active environment is \"{}\".{address}{db} {passwords} Its scripts, areas, components and API templates are its own.\n",
        env.name
    )
}
