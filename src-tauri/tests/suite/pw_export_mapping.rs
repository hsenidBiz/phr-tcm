//! Playwright export: the clone-path setting and the per-project area and
//! account mappings kept beside the Auto Test files.

use std::collections::BTreeMap;
use v2_lib::app_settings::AppSettings;
use v2_lib::pw_export::mapping::{load, save, AreaPlacement, ExportMap, FolderGroup, Placement};

fn placement(path: &str) -> Placement {
    Placement { path: path.into() }
}

#[test]
fn a_missing_map_is_empty_and_a_saved_one_reads_back() {
    let d = tempfile::tempdir().unwrap();
    assert_eq!(load(d.path(), "org", "proj").unwrap(), ExportMap::default());

    let mut map = ExportMap::default();
    map.areas.insert("Definition Wizard".into(), placement("sl/admin/performance/definition-wizard").into());
    let mut env = BTreeMap::new();
    env.insert("automation".to_string(), "AutomationSL.performance-management.general".to_string());
    map.accounts.insert("env-1".into(), env);

    save(d.path(), "org", "proj", &map).unwrap();
    assert_eq!(load(d.path(), "org", "proj").unwrap(), map);
}

#[test]
fn an_old_placement_reads_as_its_path() {
    for (side, want) in [("self", "sl/self/m/f"), ("admin", "sl/admin/m/f")] {
        let old = format!(r#"{{"side":"{side}","module":"m","feature":"f"}}"#);
        let p: Placement = serde_json::from_str(&old).unwrap();
        assert_eq!(p, placement(want));
        assert_eq!(serde_json::to_string(&p).unwrap(), format!(r#"{{"path":"{want}"}}"#));
    }
    let p: Placement = serde_json::from_str(r#"{"path":"sl/admin/x/y/z"}"#).unwrap();
    assert_eq!(p.path, "sl/admin/x/y/z");
    // An old map file on disk reads too, and is written back as paths.
    let d = tempfile::tempdir().unwrap();
    let file = v2_lib::pw_export::mapping::path(d.path(), "org", "proj");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, r#"{"areas":{"A":{"side":"admin","module":"performance","feature":"a"}}}"#).unwrap();
    let map = load(d.path(), "org", "proj").unwrap();
    assert_eq!(map.areas["A"], AreaPlacement::Folder(placement("sl/admin/performance/a")));
    save(d.path(), "org", "proj", &map).unwrap();
    assert!(std::fs::read_to_string(&file).unwrap().contains("\"path\": \"sl/admin/performance/a\""));
}

#[test]
fn a_typed_path_is_trimmed_or_refused() {
    assert!(placement("sl/admin/performance/definition-wizard/competencies").validate().is_ok());
    assert!(placement("sl/self/x").validate().is_ok());
    assert_eq!(placement("").validate().unwrap_err(), "The path is empty.");
    assert_eq!(
        placement("sl").validate().unwrap_err(),
        "The path \"sl\" needs at least a country and a feature folder, such as sl/admin/performance/rating-methods."
    );
    // Any folder name the repo itself could hold.
    for ok in ["Sl/admin/x", "sl/admin/performance/definition-wizard/DW-competencies", "sl/admin/a--b", "sl/My Module/x_y"] {
        assert!(placement(ok).validate().is_ok(), "{ok}");
    }
    assert_eq!(placement("sl//x").validate().unwrap_err(), "The path \"sl//x\" cannot be used: a folder name is empty.");
    assert_eq!(
        placement("sl/_generated/x").validate().unwrap_err(),
        "The path \"sl/_generated/x\" cannot be used: \"_generated\" starts with _ or . (or is node_modules), so the repo's tree never reads it."
    );
    for bad in ["sl/../x", "sl/a:b", "sl/con", "sl/x.", "sl/a`b"] {
        assert!(placement(bad).validate().is_err(), "{bad}");
    }
    let p = placement("sl/admin/performance/definition-wizard/competencies");
    assert_eq!(p.seg(), "sl/admin/performance/definition-wizard/competencies");
    assert_eq!(p.feature(), "competencies");
    assert_eq!(p.navigation_key(), "definition-wizard/competencies");
}

#[test]
fn suggest_finds_the_feature_named_like_the_area() {
    let features: Vec<Vec<String>> = [
        "sl/admin/performance/definition-wizard/competencies",
        "sl/admin/performance/competencies",
        "sl/admin/performance/rating-methods",
    ]
    .iter()
    .map(|p| p.split('/').map(String::from).collect())
    .collect();
    // The first by path order when several match.
    assert_eq!(
        Placement::suggest("Competencies", &features),
        Some(placement("sl/admin/performance/competencies"))
    );
    assert_eq!(
        Placement::suggest("Rating  Methods!", &features),
        Some(placement("sl/admin/performance/rating-methods"))
    );
    assert_eq!(Placement::suggest("Nothing", &features), None);
}

#[test]
fn the_clone_path_is_a_setting() {
    assert_eq!(AppSettings::default().playwright_clone, "");
    let old = r#"{"close_to_tray":false,"beta_updates":true}"#;
    let s: AppSettings = serde_json::from_str(old).unwrap();
    assert_eq!(s.playwright_clone, "");
}

#[test]
fn the_component_map_round_trips() {
    let d = tempfile::tempdir().unwrap();
    let mut map = ExportMap::default();
    map.components.insert("Employee search".into(), "employee-search".into());
    map.components.insert("Pick a date".into(), "date-picker".into());
    save(d.path(), "org", "proj", &map).unwrap();
    assert_eq!(load(d.path(), "org", "proj").unwrap(), map);

    // A map saved before components existed reads as having none.
    let file = v2_lib::pw_export::mapping::path(d.path(), "org", "proj");
    std::fs::write(&file, r#"{"areas":{"A":{"path":"sl/admin/m/a"}}}"#).unwrap();
    let old = load(d.path(), "org", "proj").unwrap();
    assert!(old.components.is_empty());
    assert_eq!(old.areas["A"], AreaPlacement::Folder(placement("sl/admin/m/a")));
}

fn group(parent: &str, members: &[&str]) -> FolderGroup {
    FolderGroup { parent: parent.into(), members: members.iter().map(|m| m.to_string()).collect() }
}

#[test]
fn a_folder_group_round_trips_and_writes_parent_and_members() {
    let d = tempfile::tempdir().unwrap();
    let mut map = ExportMap::default();
    map.areas.insert(
        "Definition Wizard".into(),
        AreaPlacement::Group(group("sl/admin/performance", &["DW-competencies", "strategic-objectives"])),
    );
    map.areas.insert("Leave".into(), placement("sl/self/leave/apply-leave").into());
    save(d.path(), "org", "proj", &map).unwrap();
    let v: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(v2_lib::pw_export::mapping::path(d.path(), "org", "proj")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        v["areas"]["Definition Wizard"],
        serde_json::json!({"parent": "sl/admin/performance", "members": ["DW-competencies", "strategic-objectives"]})
    );
    assert_eq!(v["areas"]["Leave"], serde_json::json!({"path": "sl/self/leave/apply-leave"}));
    assert_eq!(load(d.path(), "org", "proj").unwrap(), map);
}

#[test]
fn a_saved_map_from_before_groups_still_loads() {
    let d = tempfile::tempdir().unwrap();
    let file = v2_lib::pw_export::mapping::path(d.path(), "org", "proj");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(
        &file,
        r#"{"areas":{"A":{"path":"sl/admin/x"},"B":{"side":"admin","module":"m","feature":"f"}},"cases":{"7":{"path":"sl/admin/y"}}}"#,
    )
    .unwrap();
    let map = load(d.path(), "org", "proj").unwrap();
    assert_eq!(map.areas["A"], AreaPlacement::Folder(placement("sl/admin/x")));
    assert_eq!(map.areas["B"], AreaPlacement::Folder(placement("sl/admin/m/f")));
    assert_eq!(map.cases[&7], placement("sl/admin/y"));
    save(d.path(), "org", "proj", &map).unwrap();
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(v["areas"]["A"], serde_json::json!({"path": "sl/admin/x"}));
}

#[test]
fn a_folder_group_is_validated() {
    let err = |g: FolderGroup| AreaPlacement::Group(g).validate().unwrap_err();
    assert!(err(group("  ", &["a"])).contains("no parent folder"));
    assert!(err(group("sl/admin/performance", &[])).contains("has no folders ticked"));
    assert!(err(group("sl/admin/performance", &["DW-a/x"])).contains("is not a single folder name"));
    assert!(err(group("sl/admin/performance", &["DW-a", "dw-A"])).contains("twice"));
    assert!(AreaPlacement::Group(group("sl/admin/performance", &["_hidden"])).validate().is_err());
    // A member need not exist anywhere: groups are checked by shape only.
    assert!(AreaPlacement::Group(group("sl/admin/performance", &["DW-gone", "strategic-objectives"])).validate().is_ok());
}

const PIN_OLD: &str = "sl/admin/performance/DW-competencies";

fn pin_section(folder: &str) -> String {
    format!("suites/{folder}/test-cases/x.md")
}

fn pin_found(sections: &[String], excluded: &[String]) -> v2_lib::pw_repo::presence::Found {
    v2_lib::pw_repo::presence::Found {
        sections: sections.to_vec(),
        excluded_in: excluded.to_vec(),
        ..Default::default()
    }
}

fn pin_maps(old_area: AreaPlacement, new_area: AreaPlacement) -> (ExportMap, ExportMap) {
    let mut old = ExportMap::default();
    old.areas.insert("Wizard".into(), old_area);
    let mut new = ExportMap::default();
    new.areas.insert("Wizard".into(), new_area);
    (old, new)
}

#[test]
fn pinning_keeps_exported_cases_where_they_are_when_an_area_becomes_a_group() {
    let (old, mut new) = pin_maps(
        placement(PIN_OLD).into(),
        AreaPlacement::Group(group("sl/admin/performance", &["DW-goal-groups"])),
    );
    new.cases.insert(4, placement("sl/admin/elsewhere"));
    let mut presence = v2_lib::pw_repo::presence::Presence::default();
    presence.cases.insert(1, pin_found(&[pin_section(PIN_OLD)], &[]));
    presence.cases.insert(2, pin_found(&[pin_section("sl/admin/other")], &[]));
    presence.cases.insert(3, pin_found(&[], &[pin_section(PIN_OLD)]));
    presence.cases.insert(4, pin_found(&[pin_section(PIN_OLD)], &[]));
    presence.cases.insert(5, pin_found(&[pin_section("sl/admin/performance/dw-competencies")], &[]));
    let pinned = v2_lib::pw_export::mapping::pin_on_grouping(&old, &mut new, &presence);
    assert_eq!(pinned, vec![1, 5]);
    assert_eq!(new.cases[&1], placement(PIN_OLD));
    assert_eq!(new.cases[&5], placement(PIN_OLD));
    assert_eq!(new.cases[&4].path, "sl/admin/elsewhere");
    assert!(!new.cases.contains_key(&2) && !new.cases.contains_key(&3));
}

#[test]
fn pinning_matches_the_area_key_ignoring_case_and_outer_spaces() {
    let (old, mut new) = pin_maps(
        placement(PIN_OLD).into(),
        AreaPlacement::Group(group("sl/admin/performance", &["DW-goal-groups"])),
    );
    let old = {
        let mut o = ExportMap::default();
        o.areas.insert(" wizard ".into(), old.areas["Wizard"].clone());
        o
    };
    let mut presence = v2_lib::pw_repo::presence::Presence::default();
    presence.cases.insert(1, pin_found(&[pin_section(PIN_OLD)], &[]));
    assert_eq!(v2_lib::pw_export::mapping::pin_on_grouping(&old, &mut new, &presence), vec![1]);
}

#[test]
fn pinning_does_nothing_unless_a_folder_becomes_a_group() {
    let mut presence = v2_lib::pw_repo::presence::Presence::default();
    presence.cases.insert(1, pin_found(&[pin_section(PIN_OLD)], &[]));
    let g = || AreaPlacement::Group(group("sl/admin/performance", &["DW-goal-groups"]));
    let cases = [
        pin_maps(placement(PIN_OLD).into(), placement("sl/admin/performance/other").into()),
        pin_maps(g(), g()),
    ];
    for (old, mut new) in cases {
        let before = new.cases.clone();
        assert!(v2_lib::pw_export::mapping::pin_on_grouping(&old, &mut new, &presence).is_empty());
        assert_eq!(new.cases, before);
    }
    let mut new = ExportMap::default();
    new.areas.insert("Wizard".into(), g());
    assert!(v2_lib::pw_export::mapping::pin_on_grouping(&ExportMap::default(), &mut new, &presence).is_empty());
    assert!(new.cases.is_empty());
}

#[test]
fn an_area_is_found_whatever_its_case_and_an_exact_key_wins() {
    use v2_lib::pw_export::mapping::{placed, same_area_name};
    let mut map = ExportMap::default();
    map.areas.insert("Évaluations".into(), placement("a/eval").into());
    assert_eq!(placed(&map, " évaluations "), Some(&AreaPlacement::Folder(placement("a/eval"))));
    assert!(same_area_name(" ÉVALUATIONS", "évaluations "));
    assert!(!same_area_name("Evaluations", "évaluations"));

    map.areas.insert("évaluations".into(), placement("b/other").into());
    assert_eq!(placed(&map, "évaluations"), Some(&AreaPlacement::Folder(placement("b/other"))));
}

#[test]
fn pinning_folds_the_case_of_every_letter_in_a_folder() {
    let (old, mut new) = pin_maps(
        placement("sl/\u{c9}valuations").into(),
        AreaPlacement::Group(group("sl", &["\u{e9}valuations", "other"])),
    );
    let mut presence = v2_lib::pw_repo::presence::Presence::default();
    presence.cases.insert(1, pin_found(&[pin_section("sl/\u{e9}valuations")], &[]));
    assert_eq!(v2_lib::pw_export::mapping::pin_on_grouping(&old, &mut new, &presence), vec![1]);
    assert_eq!(new.cases[&1], placement("sl/\u{c9}valuations"));
}
