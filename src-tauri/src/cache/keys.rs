//! Every key the Rust cache holds, and how long each kind stays fresh -
//! in one file so two features can never collide on a key without it
//! being visible here.
//!
//! Each key starts with its kind (`tags:`, `suite:` ...) so kinds cannot
//! overlap whatever an org or project happens to be called.

use std::time::Duration;

/// Tags change when someone types a new one - slow enough that a stale
/// read is harmless, fast enough that a week would annoy.
pub const TAGS_TTL_MS: u64 = 6 * 60 * 60 * 1000;

/// How long the AI bridge reuses a scanned plan tree. A project can hold
/// hundreds of plans and the scan is one request per plan; an assistant
/// that lists suites and then reads three of them must not pay for the
/// scan three times.
pub const SUITE_TREE_TTL: Duration = Duration::from_secs(10 * 60);

/// How long a search for an area's side and menu setting that found nothing
/// is not made again (`autorun::area_learning`, session tier only): an
/// account with no permission for the area must not pay for it every case.
pub const AREA_SEARCH_TTL: Duration = Duration::from_secs(30 * 60);
/// The same for a search that ended early (a covered item, a page that did
/// not load, the time limit): it may well work a little later.
pub const AREA_SEARCH_SHORT_TTL: Duration = Duration::from_secs(10 * 60);

/// How long a side an account proved for an area is kept for it
/// (`autorun::area_memory`, session tier only).
pub const AREA_SIDE_TTL: Duration = Duration::from_secs(12 * 60 * 60);

/// The side one account found an area on; the parts are `area_search`'s.
pub fn area_side(environment: &str, org: &str, project: &str, area: &str, account: &str, way: u64) -> String {
    format!("area-side:{environment}|{org}|{project}|{area}|{account}|{way:x}")
}

/// Which accounts proved which side for an area.
pub fn area_side_proofs(environment: &str, org: &str, project: &str, area: &str, way: u64) -> String {
    format!("area-side-proofs:{environment}|{org}|{project}|{area}|{way:x}")
}

/// An environment's home page that was slow to fill for a project.
pub fn home_slow(environment: &str, org: &str, project: &str) -> String {
    format!("home-slow:{environment}|{org}|{project}")
}
pub const HOME_SLOW_TTL: Duration = Duration::from_secs(30 * 60);

/// An account whose pages offer no side link, for any area of the project.
pub fn area_no_side(environment: &str, org: &str, project: &str, account: &str) -> String {
    format!("area-no-side:{environment}|{org}|{project}|{account}")
}

/// One area, account and environment (its Auto Test folder); `way` is a hash
/// of the way in and the recipe's menu, so a changed one is searched again.
pub fn area_search(environment: &str, org: &str, project: &str, area: &str, account: &str, way: u64) -> String {
    format!("area-search:{environment}|{org}|{project}|{area}|{account}|{way:x}")
}

/// A project's tag names, shared by the UI and the AI bridge.
pub fn tags(org: &str, project: &str) -> String {
    format!("tags:{org}/{project}")
}

/// The durable kinds that are only ever read through `cache::fresh`, each
/// with its shelf life. An entry past it can serve no read, so it is
/// removed when the cache loads and on each write; before this, expired
/// suites and refusals stayed in cache.json for ever. Every other kind is
/// kept: tags and the assignment baselines are read stale on purpose
/// (`cache::get`), and wiki pages and Playwright listings have their own
/// eviction (Playwright listings also expire here, at `PW_LIST_MAX_AGE_MS`).
pub const EXPIRING_KINDS: &[(&str, u64)] =
    &[
        ("suite:", SUITE_TTL_MS),
        ("suite-refused:", SUITE_REFUSED_TTL_MS),
        (PW_LIST_PREFIX, PW_LIST_MAX_AGE_MS),
        (PW_NEW_LIST_PREFIX, PW_LIST_MAX_AGE_MS),
    ];

/// Session values older than this are removed on each session write. The
/// longest session shelf life is a day (`RUN_OUTCOMES_TTL` and others).
pub const SESSION_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// Work-item ids already announced as newly assigned (assigned_watch.rs).
pub fn assigned_seen(org: &str, project: &str) -> String {
    format!("assigned-seen:{org}/{project}")
}

/// The same for the combined, all-projects watch: one baseline for the
/// whole organization, beside (never replacing) the per-project ones.
pub fn assigned_seen_all(org: &str) -> String {
    format!("assigned-seen-all:{org}")
}

/// How long a remembered suite is trusted (on disk, across restarts). The
/// ids are stable once found and a suite deleted since is caught by the 404
/// on its points, so a month only bounds how long an entry nobody has
/// touched can mislead.
pub const SUITE_TTL_MS: u64 = 30 * 24 * 60 * 60 * 1000;

/// A PBI's resolved requirement suite, shared by the upload, Run Tests and
/// the AI bridge. The client's base_url is in the key so parallel tests on
/// different mock servers cannot poison each other.
pub fn suite(base_url: &str, org: &str, project: &str, pbi_id: i32) -> String {
    format!("suite:{base_url}|{org}|{project}|{pbi_id}")
}

/// How long a completed test run's per-case outcomes are kept (session
/// tier only). A completed run's results do not change, so this is in
/// effect the session; a different account signing in clears it
/// (`claim_for`). Session, not durable: a deep sweep keeps up to 150
/// runs per plan and the durable file is rewritten whole on every change.
pub const RUN_OUTCOMES_TTL: Duration = Duration::from_secs(24 * 60 * 60);

/// One completed run's verdict rows, for Run Tests' history sweep
/// (session tier only). The base_url is in the key for the same reason as `suite`.
pub fn run_outcomes(base_url: &str, org: &str, project: &str, run_id: i32) -> String {
    format!("run-outcomes:{base_url}|{org}|{project}|{run_id}")
}

/// The AI bridge's scanned plans-and-suites tree (session tier only).
pub fn suite_tree(base_url: &str, org: &str, project: &str) -> String {
    format!("suite-tree:{base_url}|{org}|{project}")
}

/// A work item never changes project, so the project a work item was found
/// in is good for the whole session.
pub const WORK_ITEM_PROJECT_TTL: Duration = Duration::from_secs(6 * 60 * 60);

/// The project a work item belongs to (session tier only). The base_url is
/// in the key for the same reason as `suite`'s.
pub fn work_item_project(base_url: &str, org: &str, id: i32) -> String {
    format!("wi-project:{base_url}|{org}|{id}")
}

/// How long an organization's project list is reused by the fan-outs
/// (`ado::fanout`). Projects are added and renamed rarely and a fan-out is
/// one screen visit, so ten minutes spares the list request without hiding
/// a new project for long.
pub const ORG_PROJECTS_TTL: Duration = Duration::from_secs(10 * 60);

/// The names of an organization's projects (session tier only). The
/// base_url is in the key for the same reason as `suite`'s.
pub fn org_projects(base_url: &str, org: &str) -> String {
    format!("org-projects:{base_url}|{org}")
}

/// How long the answer to "does Azure DevOps list pull requests for the
/// whole organization in one call?" is kept (session tier only). It is a
/// property of the organization, not of a screen visit, so a working day is
/// plenty; a refusal is not asked again until it lapses.
pub const PR_SCOPE_TTL: Duration = Duration::from_secs(6 * 60 * 60);

/// The pull request scope an organization answered with, `"org"` (one call
/// for every project) or `"projects"` (one per project that owns a
/// repository). Session tier only; the base_url is in the key for the same
/// reason as `suite`'s.
pub fn pr_scope(base_url: &str, org: &str) -> String {
    format!("pr-scope:{base_url}|{org}")
}

/// How long the projects that own an enabled repository are kept (session
/// tier only): long enough that the fan-out does not list repositories on
/// every visit to Pull Requests, short enough that a new repository shows
/// soon.
pub const PROJECTS_WITH_REPOS_TTL: Duration = Duration::from_secs(10 * 60);

/// The names of the projects that own at least one enabled repository
/// (session tier only) - the only projects a pull request fan-out asks.
pub fn projects_with_repos(base_url: &str, org: &str) -> String {
    format!("projects-with-repos:{base_url}|{org}")
}

/// How long the board across projects reuses a work-item type's states. A
/// type's states change when an administrator edits the process, which is
/// rare, and the board would otherwise read them again for every project
/// and type on every load.
pub const WORK_ITEM_STATES_TTL: Duration = Duration::from_secs(30 * 60);

/// One project's states for one work-item type (session tier only; only the
/// board across projects uses it). The base_url is in the key for the same
/// reason as `suite`'s.
pub fn work_item_states(base_url: &str, org: &str, project: &str, wi_type: &str) -> String {
    format!("wi-states:{base_url}|{org}|{project}|{wi_type}")
}

/// How long the Boards fallback reuses the ids its URL needs. A project's
/// GUID never changes and a team's area scope changes when somebody
/// reorganises the project, not during an upload - and the fallback only
/// runs at all after the documented API has already refused, so paying for
/// these lookups twice in one session is pure delay.
pub const BOARDS_IDS_TTL: Duration = Duration::from_secs(6 * 60 * 60);

/// The project's GUID and default team id, for the Boards route's URL
/// (session tier only). The base_url is in the key for the same reason as
/// `suite`: parallel tests on different mock servers must not collide.
pub fn project_id(base_url: &str, org: &str, project: &str) -> String {
    format!("project-id:{base_url}|{org}|{project}")
}

/// The team whose area covers one area path, for the Boards route's
/// `teamId` (session tier only). Keyed by the area, not the PBI: two PBIs
/// in the same area share the answer.
pub fn area_team(base_url: &str, org: &str, project: &str, area: &str) -> String {
    format!("area-team:{base_url}|{org}|{project}|{area}")
}

/// How long a project's Test Case field rules (which fields are required,
/// which have a fixed list) are reused before a submit's check. The process
/// is edited by an administrator, rarely, and the check runs on every edit
/// of the queue.
pub const TEST_CASE_RULES_TTL: Duration = Duration::from_secs(30 * 60);

/// The Test Case field rules of one project (session tier only). The
/// base_url is in the key for the same reason as `suite`'s; `refs` are the
/// module and prerequisites fields, whose allowed values were read too.
pub fn test_case_rules(base_url: &str, org: &str, project: &str, refs: &str) -> String {
    format!("tc-rules:{base_url}|{org}|{project}|{refs}")
}

/// How long the AI bridge reuses a database lookup's answer. A schema
/// changes when a deploy script runs, not while an assistant explores it,
/// and a lookup costs up to three sqlcmd runs - so asking the same thing
/// twice in ten minutes costs nothing the second time.
pub const DB_LOOKUP_TTL: Duration = Duration::from_secs(10 * 60);

/// One database lookup's rendered answer (session tier only). The server
/// and database are in the key: switching the AI Bridge tab to another
/// connection must never answer from the last one.
pub fn db_lookup(server: &str, database: &str, limit: usize, query: &str) -> String {
    format!("db-lookup:{server}|{database}|{limit}|{query}")
}

/// A fetched wiki page, for the review page's spec pane. Ten minutes: the
/// keep-in-step refresh re-renders the page on every focus, and the wiki
/// does not move that fast.
pub const WIKI_PAGE_TTL_MS: u64 = 10 * 60 * 1000;

/// Every wiki-page key starts with this; `cache::put` evicts by it.
pub const WIKI_PAGE_PREFIX: &str = "wiki-page:";

/// A wiki page not fetched for a week is dropped from the cache file.
pub const WIKI_PAGE_KEEP_MS: u64 = 7 * 24 * 60 * 60 * 1000;

/// At most this many wiki pages are kept; the oldest go first.
pub const WIKI_PAGE_MAX: usize = 50;

/// One wiki page's content, keyed by the URL the file names.
pub fn wiki_page(url: &str) -> String {
    format!("{WIKI_PAGE_PREFIX}{url}")
}

/// How long the signed-in identity is reused: in effect the session. An
/// identity id never changes under one sign-in, and signing in as someone
/// else clears the session tier anyway (`claim_for`).
pub const CONNECTED_USER_TTL: Duration = Duration::from_secs(24 * 60 * 60);

/// The signed-in identity for one organization (session tier only). The
/// base_url is in the key so parallel tests on different mock servers
/// cannot answer for each other.
pub fn connected_user(base_url: &str, org: &str) -> String {
    format!("connected-user:{base_url}|{org}")
}

/// How long what a case's setup gave is kept for its supervised steps: in
/// effect the session. A case started again makes a fresh draft anyway.
pub const SETUP_OUTPUTS_TTL: Duration = Duration::from_secs(24 * 60 * 60);

/// What case `case_id`'s setup gave at its last supervised start or replay
/// to a step (session tier only, `autorun::setup::remember`).
pub fn setup_outputs(case_id: i32) -> String {
    format!("setup-outputs:{case_id}")
}

/// The records found or built for case `case_id` at that same start (session
/// tier only), for as long as `SETUP_OUTPUTS_TTL`.
pub fn setup_records(case_id: i32) -> String {
    format!("setup-records:{case_id}")
}

/// How long the tag and prefix a replay issued for case `case_id` are kept
/// for the steps a person or the assistant runs after it.
pub const SEEDER_RUN_TTL: Duration = Duration::from_secs(24 * 60 * 60);

/// The tag and prefix a replay of case `case_id` in browser slot `slot`
/// issued (session tier only, `seeder::case::remember`).
pub fn seeder_run(slot: u16, case_id: i32) -> String {
    format!("seeder-run:{slot}:{case_id}")
}

/// The case ids slot `slot` has kept a replay tag for, so a slot clean-up can
/// let them all go.
pub fn seeder_run_cases(slot: u16) -> String {
    format!("seeder-run-cases:{slot}")
}

/// How long a refused suite create is remembered for an area. "Manage test
/// suites" and the Test Plans access level change when an administrator
/// grants them, which is rare - but it does happen, so after a week the
/// documented route is asked again.
pub const SUITE_REFUSED_TTL_MS: u64 = 7 * 24 * 60 * 60 * 1000;

/// An area whose documented suite create answered 403, so the upload goes
/// straight to the Boards route (uploads only - Run Tests always asks).
/// The value is just `true`; the entry's own stamp is what the TTL is
/// measured against (`cache::fresh`). Keyed by the plan's
/// area, lower-cased with backslashes - the permission lives on the area,
/// not on the plan or the PBI. The base_url is in the key for the same
/// reason as `suite`.
pub fn suite_refused(base_url: &str, org: &str, project: &str, area: &str) -> String {
    format!("suite-refused:{base_url}|{org}|{project}|{area}")
}

// The Playwright tab reuses a clone's `playwright test --list` output,
// kept with the clone's fingerprint (durable tier, and the session tier so
// the disk copy is read once). Listing compiles every spec, so the tree is
// not listed again for each run or after a restart; a changed fingerprint,
// the Runner's Refresh, or a run's dry count catches a stale listing, and
// `PW_LIST_MAX_AGE_MS` bounds how long an untouched one can mislead.

/// A value whose serialized form is this many bytes or more is kept in a
/// file of its own beside `cache.json` (`cache/<hash of the key>.json`)
/// instead of inside it: the durable file is written whole on every change,
/// so a megabyte-sized listing in it would be rewritten for every tag. The
/// split is automatic in `put` for the keys in `LARGE_VALUE_PREFIXES`;
/// `get`/`fresh`/`forget` do not care which side a value is on.
pub const LARGE_VALUE_MIN: usize = 256 * 1024;

/// The kinds of key that may use that file tier. Any other key stays in
/// `cache.json` whatever its size, so `update` and every other call work on
/// it as they always did (a value in a file is never updated in place).
pub const LARGE_VALUE_PREFIXES: &[&str] = &[PW_LIST_PREFIX, PW_NEW_LIST_PREFIX];

/// A kept Playwright listing older than this is dropped (a month, as for a
/// remembered suite). It is read through `cache::fresh`, and dropped
/// from the cache as it loads and on each write (`EXPIRING_KINDS`).
pub const PW_LIST_MAX_AGE_MS: u64 = 30 * 24 * 60 * 60 * 1000;

/// Every listing key starts with this; the durable tier keeps one
/// (`cache::evict_pw_lists`).
pub const PW_LIST_PREFIX: &str = "pw-list:";

/// Every key of the new repo's listings starts with this; the durable tier
/// keeps one clone's, one per environment (`cache::evict_pw_lists`).
pub const PW_NEW_LIST_PREFIX: &str = "pw-new-list:";

/// How long one Playwright report's stats are kept (session tier only),
/// checked against the report file's modified time on every read.
pub const PW_REPORT_STATS_TTL: Duration = Duration::from_secs(24 * 60 * 60);

/// One Playwright report's stats, by the path of its `<runId>.json` and its
/// size (a rewrite that keeps the modified time rarely keeps the size too).
pub fn pw_report_stats(file: &str, size: u64) -> String {
    format!("pw-report-stats:{file}|{size}")
}

/// The Playwright tab's last listing of the clone at `clone`.
pub fn pw_list(clone: &str) -> String {
    format!("{PW_LIST_PREFIX}{clone}")
}

/// The new repo's last listing of the clone at `clone` in environment `env`.
/// The separator is in no path or environment name.
pub fn pw_new_list(clone: &str, env: &str) -> String {
    format!("{PW_NEW_LIST_PREFIX}{clone}\u{1f}{env}")
}

/// The same environment's listing of every release (`RELEASE=all`). The
/// marker is in the environment's part, so eviction still sees one clone, and
/// `:` is in no environment name.
pub fn pw_new_list_all(clone: &str, env: &str) -> String {
    format!("{}:all", pw_new_list(clone, env))
}

/// How long the cases an export wrote this run are remembered for Finish in
/// the repo (session tier only): in effect the session.
pub const PW_WRITTEN_TTL: Duration = Duration::from_secs(24 * 60 * 60);

/// The case ids exports wrote to the clone at `clone` this run
/// (`commands::pw_export::remember_written`): a case Finish in the repo may
/// build a prompt for even when its Sync record could not be saved.
pub fn pw_written(clone: &str) -> String {
    format!("pw-written:{clone}")
}

/// How long the capture sets imported for the assistant are kept (session
/// tier only): twelve hours, a working day with room to spare, renewed by
/// each import. They also go when the person signs in or out of TCM, and
/// with everything else when a different account signs in (`claim_for`).
pub const IMPORTED_CAPTURES_TTL: Duration = Duration::from_secs(12 * 60 * 60);

/// The capture sets imported from HAR files with `autorun_har`,
/// by name (session tier only, `commands::autorun::imported_captures`): at
/// most `capture_tools::MAX_IMPORTED_SETS`, read-only, readable with no
/// browser open.
pub fn imported_captures() -> String {
    "imported-captures".to_string()
}

/// Whether a database login may create, update and delete, as the server
/// itself answered when the app last asked (`db::permissions`). `tag` is a
/// non-reversible tag of the user, server and database it was asked for -
/// never the password - so a login that is edited is a different key and
/// inherits nothing. Kept until the next check or an account change.
pub fn db_write_verdict(tag: &str) -> String {
    format!("db-write:{tag}")
}

/// How long the phr-foundry skill list is kept (session tier only): ten
/// minutes, the same as the other listings a person refreshes by hand.
pub const SKILLS_LISTING_TTL: Duration = Duration::from_secs(10 * 60);

/// The skills phr-foundry offers, as `skills::source::list_available` read
/// them (session tier only). Not account data, but it goes with the rest
/// when a different account signs in.
pub fn skills_listing() -> String {
    "skills-listing:phr-foundry".to_string()
}

/// How long the Skill Finder's phr-foundry text is served from the session.
pub const SKILL_FINDER_LISTING_TTL: Duration = Duration::from_secs(60 * 60);

/// The Skill Finder's phr-foundry kit and skill text (session tier only).
pub fn skill_finder_listing() -> String {
    "skill-finder-listing:phr-foundry".to_string()
}

/// How long the Skill Finder's copy of Anthropic's plugin list is served from
/// the session.
pub const SKILL_FINDER_OFFICIAL_TTL: Duration = Duration::from_secs(60 * 60);

/// Anthropic's plugin list, cleaned (session tier only).
pub fn skill_finder_official() -> String {
    "skill-finder-listing:claude-plugins-official".to_string()
}

/// What the new Playwright repo's specs say of each case's test
/// (`pw_repo::new_repo::handover::lines`), each file kept while its size and
/// time are unchanged.
pub const PW_SPEC_TESTS_TTL: Duration = Duration::from_secs(12 * 60 * 60);
pub fn pw_spec_tests(clone_key: &str) -> String {
    format!("pw-spec-tests:{clone_key}")
}
