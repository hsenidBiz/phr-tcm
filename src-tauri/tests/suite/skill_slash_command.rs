//! `/tcm:generate-test-cases`, the allow rules for the skill tools, and both
//! following the Experimental switch. Temp folders only: the real AI tool
//! settings are never read or written.

use std::collections::BTreeSet;

use v2_lib::ai_tools::{
    entry_tool, plan_allow_with, with_experimental, AllowState, COMMANDS, COMMAND_MARKER, CLAUDE_SKILL_RULES,
    CURSOR_SKILL_ENTRIES, EXPERIMENTAL_TOOLS,
};
use v2_lib::commands::ai_tools::write_commands_with;

fn skill_state(experimental: bool) -> AllowState {
    AllowState { db: false, modules: BTreeSet::new(), disabled: Some(vec![]), experimental }
}

#[test]
fn command_follows_experimental() {
    let off = tempfile::tempdir().unwrap();
    write_commands_with(off.path(), &with_experimental(vec![], false)).unwrap();
    assert!(!off.path().join("generate-test-cases.md").exists());

    let on = tempfile::tempdir().unwrap();
    write_commands_with(on.path(), &with_experimental(vec![], true)).unwrap();
    let text = std::fs::read_to_string(on.path().join("generate-test-cases.md")).unwrap();
    assert!(text.contains("get_skill"), "{text}");
    assert!(text.contains(COMMAND_MARKER), "{text}");
}

#[test]
fn command_body_never_names_a_script_to_run() {
    let c = COMMANDS.iter().find(|c| c.stem == "generate-test-cases").expect("the command exists");
    assert_eq!(c.tool, "get_skill");
    let body = c.body.join("\n");
    assert!(!body.contains("python"), "{body}");
    assert!(!body.contains("workspace.py"), "{body}");
}

#[test]
fn skill_rules_follow_experimental() {
    let off = plan_allow_with(&skill_state(false), &[], &[], &[], CLAUDE_SKILL_RULES);
    assert_eq!(off.take.len(), 8, "{off:?}");
    assert!(off.put.is_empty(), "{off:?}");
    let on = plan_allow_with(&skill_state(true), &[], &[], &[], CLAUDE_SKILL_RULES);
    assert_eq!(on.put.len(), 8, "{on:?}");
    assert!(on.take.is_empty(), "{on:?}");
}

#[test]
fn a_tool_the_person_switched_off_stays_out_even_with_experimental_on() {
    let mut s = skill_state(true);
    s.disabled = Some(vec!["ask_user".to_string()]);
    let plan = plan_allow_with(&s, &[], &[], &[], CLAUDE_SKILL_RULES);
    assert_eq!(plan.take, vec!["mcp__tcm__ask_user"]);
    assert_eq!(plan.put.len(), 7);
}

#[test]
fn publish_and_upload_never_auto_allowed() {
    for e in CLAUDE_SKILL_RULES.iter().chain(CURSOR_SKILL_ENTRIES) {
        assert!(!e.contains("skill_publish") && !e.contains("skill_upload"), "{e}");
    }
}

#[test]
fn entries_name_offered_tools() {
    for e in CLAUDE_SKILL_RULES.iter().chain(CURSOR_SKILL_ENTRIES) {
        assert!(EXPERIMENTAL_TOOLS.contains(&entry_tool(e)), "{e}");
    }
    let claude: Vec<&str> = CLAUDE_SKILL_RULES.iter().map(|e| entry_tool(e)).collect();
    let cursor: Vec<&str> = CURSOR_SKILL_ENTRIES.iter().map(|e| entry_tool(e)).collect();
    assert_eq!(claude, cursor);
    assert_eq!(claude.len(), 8);
}
