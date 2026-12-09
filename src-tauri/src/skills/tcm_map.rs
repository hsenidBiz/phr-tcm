//! What Test Case Manager does in place of a skill's scripts, kept in the
//! app, keyed by skill name. The skill's own files carry no manifest: when
//! one is installed or updated, `drift::check` reads its scripts' calls
//! against this map and says whether TCM still covers them.

/// Tools a skill's scripts may be replaced by. Add, never rename.
pub const KNOWN_TOOLS: &[&str] = &[
    "get_skill",
    "skill_setup",
    "skill_status",
    "skill_sources",
    "draw_journeys",
    "draw_test_design",
    "pairwise",
    "skill_publish",
    "skill_upload",
    "ask_user",
    "define_skill_page",
    "get_current_pbi",
    "get_wiki_page",
    "search_wiki",
    "search_pbis",
    "get_test_cases",
    "get_suite_test_cases",
];

/// UI blocks that can stand in for a skill's chat questions.
pub const KNOWN_UI_BLOCKS: &[&str] = &[
    "document_viewer",
    "file_picker",
    "diagram_area",
    "case_list",
    "question_list",
    "stage_table",
    "review_panel",
    "confirm_dialog",
    "markdown",
];

/// Coded TCM screens that can host a skill.
pub const KNOWN_SCREENS: &[&str] = &["test-case-generator"];

/// Data formats TCM reads, with the newest version it understands.
pub const KNOWN_FORMATS: &[(&str, u32)] = &[("journeys", 1), ("test_design", 1)];

/// One host skill: the scripts TCM replaces and the screen that shows it.
#[derive(Debug)]
pub struct SkillMap {
    pub skill: &'static str,
    pub screen: Option<&'static str>,
    /// Skills the host runs; their scripts are covered by the same map.
    pub uses: &'static [&'static str],
    /// `("scripts/<file>.py [command]", tool)`
    pub replaces: &'static [(&'static str, &'static str)],
    pub ui: &'static [(&'static str, &'static str)],
    pub formats: &'static [(&'static str, u32)],
}

const TEST_CASE_GENERATION: SkillMap = SkillMap {
    skill: "phx-test-case-generation",
    screen: Some("test-case-generator"),
    uses: &["phx-test-analysis", "phx-test-design"],
    replaces: &[
        ("scripts/ado.py whoami", "get_current_pbi"),
        ("scripts/flowkit.py", "draw_journeys"),
        ("scripts/mindkit.py", "draw_test_design"),
        ("scripts/pairwise.py", "pairwise"),
        ("scripts/workspace.py publish", "skill_publish"),
        ("scripts/workspace.py setup", "skill_setup"),
        ("scripts/workspace.py sources", "skill_sources"),
        ("scripts/workspace.py status", "skill_status"),
        ("scripts/workspace.py upload", "skill_upload"),
    ],
    ui: &[
        ("confirm", "confirm_dialog"),
        ("cases", "case_list"),
        ("diagram", "diagram_area"),
        ("documents", "document_viewer"),
        ("review", "review_panel"),
    ],
    formats: &[("journeys", 1), ("test_design", 1)],
};

static MAPS: &[&SkillMap] = &[&TEST_CASE_GENERATION];

/// The map of a host skill. None for any other skill, including one a host uses.
pub fn map_for(skill: &str) -> Option<&'static SkillMap> {
    MAPS.iter().copied().find(|m| m.skill.eq_ignore_ascii_case(skill))
}

/// The map of the skill itself, or of the host that uses it.
pub fn host_of(skill: &str) -> Option<&'static SkillMap> {
    map_for(skill).or_else(|| MAPS.iter().copied().find(|m| m.uses.iter().any(|u| u.eq_ignore_ascii_case(skill))))
}

/// The tool for a call. `script` is `scripts/<file>.py`; `command` is the
/// word after it, when the map keys that script by command.
pub fn tool_for(map: &SkillMap, script: &str, command: Option<&str>) -> Option<&'static str> {
    let find = |key: &str| map.replaces.iter().find(|(k, _)| *k == key).map(|(_, tool)| *tool);
    match command {
        Some(c) => find(&format!("{script} {c}")),
        None => find(script),
    }
}

/// Whether the map keys `script` by command (`scripts/workspace.py setup`).
pub fn has_commands(map: &SkillMap, script: &str) -> bool {
    let prefix = format!("{script} ");
    map.replaces.iter().any(|(k, _)| k.starts_with(&prefix))
}

/// Whether the map names `script` at all, with or without a command.
pub fn knows_script(map: &SkillMap, script: &str) -> bool {
    map.replaces.iter().any(|(k, _)| *k == script || k.starts_with(&format!("{script} ")))
}
