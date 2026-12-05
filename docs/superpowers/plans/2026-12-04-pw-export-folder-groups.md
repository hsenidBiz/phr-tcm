# Export to Playwright folder groups: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to carry out this plan task by task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let an area be placed as a group of folders (a parent path plus an explicit member list). Pick each case's member from the section its script opens, then from its title, and refuse to export a grouped case until a member is chosen and saved.

**Architecture:**
- Rust holds the model and its backward-compatible wire format. It resolves placements and refuses grouped cases, extracts each script's opening "section clicks" for the preview, and keeps groups right through folder renames.
- When a save turns an area from one folder into a group, Rust pins that area's cases already in the clone to the folder they are in (`ExportMap.cases`).
- The webview matches clicks and titles to members (`folderSuggest.ts`), edits groups (`AreaGroupEditor`), and saves picks per case in `ExportMap.cases` through the existing **Save mappings**.

**Tech Stack:** Rust (serde, specta, tauri-specta), React 19 + TypeScript, vitest + Testing Library.

**Spec:** `docs/superpowers/specs/2026-12-04-pw-export-folder-groups-design.md`. Read it first: it fixes every rule, sentence and decision this plan uses.

## Global Constraints

- The export must refuse to write a grouped-area case that has no member folder chosen, with this reason: `area "<name>" is a group of folders - choose which of its folders this case goes to`. Never guess silently.
- When a save changes an area from one folder to a group, every case the clone already files under that folder (by `presence::scan_repo` sections) and that has no own folder is pinned there in `ExportMap.cases`, in Rust, at save time. If the clone cannot be read then, the save is refused with: `The Playwright clone could not be read, so the cases already exported for "<area>" could not be kept in their folders. Choose the clone folder and save again.`
- Owner decisions (2026-12-04), not open to change: the common-words rule (more than half of the members, and at least two); automatic pinning; the Tick matching shortcut, which ticks only and stores no prefix.
- Never hardcode colours; use theme tokens (`text-warning`, `text-danger`, `text-muted`, `text-faint`, `text-accent`, `border-border`, ...). Icons come from `src/lib/actionIcons.ts`. No button label or aria-label ends in an ellipsis. `tests/ui-consistency.test.ts` is a gate: never weaken it.
- Rust tests are integration tests in `src-tauri/tests/suite/` only. A new file needs a `mod` line in `suite/main.rs`. Frontend tests go in `tests/`, mirroring `src/`.
- `src/bindings.ts` is generated (`cd src-tauri && cargo test --test bindings`). Never hand-edit it. Only Task 5 regenerates it. Tasks 1-3 run only `cargo test --test suite <module>::`.
- No HTTP DELETE. The string `.delete(` must not appear anywhere, even in comments.
- User-facing text names no URL or path secrets. Say "Auto Test", never "Auto Run". Never mention the Settings unlock or secret mode.
- Run one cargo or npm command at a time, and wait for it. The machine is shared.
- Saved `*.pwexport.json` files from before this change must load unchanged, and a plain area is still written as `{"path": "..."}`.
- Commits use a Bash heredoc: `git commit -F - <<'EOF' ... EOF`. End the message with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, then confirm with `git log -1`. Work on the feature branch the controller created, never `main`.
- Never set `CARGO_TARGET_DIR` or `--target-dir`.

## Review Focus

1. **A saved map from an older build.** `{path}`, the old `{side,module,feature}` shape and `cases` must all read back unchanged. Re-saving one must not add a `members` key. Pinned by Task 1 `a_saved_map_from_before_groups_still_loads`.
2. **A case's own folder outside its area's group.** It must still win, and must be shown in the row and never dropped from the draft. Pinned by Task 1 `a_grouped_case_with_its_own_folder_goes_there` and Task 6 `an own folder outside the group is kept and said`.
3. **A member folder renamed or moved away in the clone.** It must show as missing: never suggested or offered, and never removed silently. Pinned by Task 1's rename tests, Task 4 `a member the clone lacks is never suggested` and Task 5 `a member the clone no longer has shows as missing and stays until unticked`.
4. **Sync's Add new or Update on a grouped case with no pick.** Cases already in the repo are pinned when the area becomes a group (Task 2 `saving_a_group_pins_the_areas_exported_cases_and_they_export_again`), so only cases not yet exported reach this path. It must skip or refuse with the same sentence and write nothing. This runs through `evaluate`, so Task 1's refusal test covers the shared path. The reviewer should confirm no other path resolves `map.areas` directly (grep `map.areas` / `placed(`).
5. **A script that opens with a pop-up dismissal, or a CSS-only first click.** It must not produce a bogus section label. Pinned by Task 3 `conditional_actions_are_skipped_whole` and `a_css_selector_or_a_blank_name_gives_no_label`.

---

### Task 1: Folder groups in the export map (Rust model, save, export refusal, rename)

**Files:**
- Modify: `src-tauri/src/pw_export/mapping.rs` (add `FolderGroup`, `AreaPlacement`, and change `ExportMap.areas`)
- Modify: `src-tauri/src/pw_export/export.rs` (`placed`, `evaluate`, `PreviewCase`, `preview_with`)
- Modify: `src-tauri/src/commands/pw_export.rs` (`pw_export_save_map` validation; its loop already calls `.validate()`, which now resolves to `AreaPlacement::validate`)
- Modify: `src-tauri/src/pw_repo/rename_folder.rs` (`touches`, `check`, `rename`)
- Test: `src-tauri/tests/suite/pw_export_mapping.rs`, `pw_export_write.rs`, `pw_repo_rename_folder.rs`
- Adjust (compile only, assertions unchanged): every existing test that puts a `Placement` into `map.areas` or reads `map.areas[..].path`. The compiler names them; known files are `pw_export_mapping.rs`, `pw_export_write.rs`, `pw_export_env.rs` and `pw_repo_rename_folder.rs`. Use `.into()` and compare with `AreaPlacement::Folder(..)`.

**Interfaces:**
- Produces in `v2_lib::pw_export::mapping`:
  - `pub struct FolderGroup { pub parent: String, pub members: Vec<String> }`, deriving `Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type`.
  - `pub enum AreaPlacement { Folder(Placement), Group(FolderGroup) }`, deriving `Debug, Clone, PartialEq, Serialize, specta::Type` with `#[serde(untagged)]`. `Deserialize` is written by hand through `serde_json::Value`: an object with a `members` key is a `FolderGroup`, anything else goes to `Placement`'s deserializer. Copy the comment rationale from `RecipeStep` in `autorun/recipe.rs`.
  - `impl From<Placement> for AreaPlacement`.
  - `impl AreaPlacement { pub fn validate(&self) -> Result<(), String> }`.
  - `impl FolderGroup { pub fn validate(&self) -> Result<(), String>; pub fn member_path(&self, member: &str) -> String }`. `member_path` returns `parent` without trailing `/`, then `/member`.
  - `ExportMap.areas: BTreeMap<String, AreaPlacement>`. `ExportMap.cases` stays `BTreeMap<i32, Placement>`.
- Produces in `v2_lib::pw_export::export`:
  - `pub fn needs_folder_reason(area: &str) -> String`, which returns exactly `area "{area}" is a group of folders - choose which of its folders this case goes to`.
  - `PreviewCase` gains `pub area: Option<String>` and `pub needs_folder: bool`.

- [ ] **Step 1: Write the failing mapping tests** (append to `pw_export_mapping.rs`)

```rust
fn group(parent: &str, members: &[&str]) -> FolderGroup {
    FolderGroup { parent: parent.into(), members: members.iter().map(|m| m.to_string()).collect() }
}

#[test]
fn a_folder_group_round_trips_and_writes_parent_and_members() {
    let d = tempfile::tempdir().unwrap();
    let mut map = ExportMap::default();
    map.areas.insert("Definition Wizard".into(), AreaPlacement::Group(group("sl/admin/performance", &["DW-competencies", "strategic-objectives"])));
    map.areas.insert("Leave".into(), placement("sl/self/leave/apply-leave").into());
    save(d.path(), "org", "proj", &map).unwrap();
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(v2_lib::pw_export::mapping::path(d.path(), "org", "proj")).unwrap()).unwrap();
    assert_eq!(v["areas"]["Definition Wizard"], serde_json::json!({"parent": "sl/admin/performance", "members": ["DW-competencies", "strategic-objectives"]}));
    assert_eq!(v["areas"]["Leave"], serde_json::json!({"path": "sl/self/leave/apply-leave"}));
    assert_eq!(load(d.path(), "org", "proj").unwrap(), map);
}

#[test]
fn a_saved_map_from_before_groups_still_loads() {
    // Raw file: areas A {path}, B {side:"admin",module:"m",feature:"f"}, cases {"7":{"path":"sl/admin/y"}}
    // assert areas["A"] == AreaPlacement::Folder(placement("sl/admin/x"))
    // assert areas["B"] == AreaPlacement::Folder(placement("sl/admin/m/f"))
    // assert cases[&7] == placement("sl/admin/y")
    // save it again: the file's areas.A is exactly {"path":"sl/admin/x"} (no "members" key)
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
```

The exact sentences are `The group has no parent folder.`, `The group under "{parent}" has no folders ticked.`, `"{m}" is not a single folder name.` and `The group lists "{m}" twice.`. Each `parent/member` then goes through `Placement::validate`.

- [ ] **Step 2: Write the failing export tests** (append to `pw_export_write.rs`; reuse `Fx`, `good`, `click_script`, `run`, `preview_of`, `export`, `docs`, `MD_REL`)

```rust
fn group_area(fx: &Fx) {
    // map.areas["Definition Wizard"] = Group { parent: "sl/admin/performance", members: ["proficiency-levels", "DW-goal-groups"] }, saved
}

#[test]
fn a_case_in_a_grouped_area_needs_a_folder_and_is_never_written() {
    let fx = Fx::new();
    group_area(&fx);
    fx.good(90, "Goal groups - add");
    let pc = preview_of(&fx, 90);
    assert!(!pc.exportable && pc.needs_folder);
    assert_eq!(pc.reason.as_deref(), Some("area \"Definition Wizard\" is a group of folders - choose which of its folders this case goes to"));
    assert_eq!(pc.seg, None);
    assert_eq!(pc.area.as_deref(), Some("Definition Wizard"));
    let e = export(&fx, &[90], &docs(&[(90, "Goal groups - add")])).unwrap_err();
    assert!(e.starts_with("case 90 cannot be exported: area \"Definition Wizard\" is a group of folders"), "{e}");
    assert!(e.ends_with("Nothing was written."), "{e}");
    assert!(!fx.exists("suites/sl/admin/performance/DW-goal-groups"));
}

#[test]
fn a_grouped_case_with_its_own_folder_goes_there() {
    // group_area; map.cases[91] = proficiency-levels path; map.cases[92] = "sl/admin/other-place" (outside the group)
    // preview_of(91): exportable, !needs_folder, seg == Some("sl/admin/performance/proficiency-levels")
    // preview_of(92): exportable, seg == Some("sl/admin/other-place")
    // export [91]: Ok, fx.read_clone(MD_REL) contains "## 91 "
}

#[test]
fn the_area_is_named_even_when_the_case_fails_for_another_reason() {
    // fx.click_script(93, "t", "admin", "Definition Wizard"); fx.run("r93", "5", 93, "Failed");
    // pc = preview_of(93): !exportable, !needs_folder, area == Some("Definition Wizard")
}
```

- [ ] **Step 3: Write the failing rename tests** (append to `pw_repo_rename_folder.rs`; reuse `fake`, `belongs`, `run_check`, `rename`, `mapping`)

```rust
fn save_group_map(f: &Fake) {
    // map.areas["Wizard"] = Group { parent: "sl/admin", members: ["performance", "other"] }; mapping::save; belongs(f, "org", "proj")
}

#[test]
fn renaming_a_groups_parent_moves_the_group() {
    // check "sl/admin" -> "sl/staff": tcm_updates contains
    //   "Export to Playwright places the area \"Wizard\" in a group of folders under this folder."
    // rename(.., confirmed: true): placements_updated == 1;
    //   map.areas["Wizard"] == Group { parent: "sl/staff", members: ["performance", "other"] }
}

#[test]
fn renaming_a_member_in_place_renames_it_in_the_group() {
    // check "sl/admin/other" -> "sl/admin/others": tcm_updates contains
    //   "Export to Playwright's group of folders for the area \"Wizard\" includes this folder."
    // rename(.., true): placements_updated == 1; members == ["performance", "others"]
}

#[test]
fn moving_a_member_out_of_its_parent_is_a_break_and_keeps_the_name() {
    // create suites/sl/self in the fake first
    // check "sl/admin/other" -> "sl/self/other": some break's `what` ==
    //   "Lists this folder in the group of folders for the area \"Wizard\", which it would no longer be under."
    // rename(.., false) is Err; rename(.., true) is Ok and members stay ["performance", "other"]
}
```

- [ ] **Step 4: Run the new tests to see them fail**

Run: `cd src-tauri && cargo test --test suite pw_export_mapping::`
Expected: compile errors (`FolderGroup` and `AreaPlacement` not found).

- [ ] **Step 5: Implement the model in `mapping.rs`**

Follow the interfaces above. Write a doc comment on each new type naming the wire shape and the backward-compat rule.

- [ ] **Step 6: Implement the placement rules in `export.rs`**

- `placed()` returns `Option<&AreaPlacement>`.
- In `evaluate`, set `pc.area = Some(name)` from a non-failing `route(ctx, id, &script)` right after `pc.title` is set. Leave the existing `route` call and failure order where they are.
- Placement order: own folder (unchanged), then `Folder` (validate as today), then `Group`. For a `Group`, run `g.validate()` (on failure: `area "{area_name}" has a placement that is not valid: {e}`), then set `pc.needs_folder = true`, then `return fail(pc, needs_folder_reason(&area_name))`.
- `preview_with`'s `placed(..).is_none()` keeps working unchanged.

- [ ] **Step 7: Implement groups in `rename_folder.rs`**

- `touches` returns true when, for a `Group`, the parent is within `from`, or some `member_path` is within `from`.
- `check()` uses the three sentences in Step 3. A member counts as renamed only when its `member_path` equals `from` exactly (same length, compared case-insensitively as `within` does). "Stays under the same parent" means `to` without its last folder equals the parent, case-insensitively. Otherwise use `push_unique(&mut breaks, &file_name(path), ..)`.
- `rename()`: a moved parent becomes `moved(..)` joined with `/`. A member renamed in place becomes `to`'s last folder. A member moved out is left as is. Count `updated += 1` per group changed.
- Folder areas and cases keep today's code.

- [ ] **Step 8: Fix the existing tests' compile errors**

Use `.into()` and `AreaPlacement::Folder(..)` comparisons. No assertion's meaning changes.

- [ ] **Step 9: Run the module suites**

Run, one at a time:
- `cd src-tauri && cargo test --test suite pw_export_mapping::`
- `cd src-tauri && cargo test --test suite pw_export_write::`
- `cd src-tauri && cargo test --test suite pw_repo_rename_folder::`
- `cd src-tauri && cargo test --test suite pw_export_env::`

Expected: all PASS.

- [ ] **Step 10: Run the whole suite binary**

Run: `cd src-tauri && cargo test --test suite`
Expected: PASS. This also covers `ado::`, the DELETE scan.

- [ ] **Step 11: Commit**

```bash
git add src-tauri/src/pw_export/mapping.rs src-tauri/src/pw_export/export.rs src-tauri/src/commands/pw_export.rs src-tauri/src/pw_repo/rename_folder.rs src-tauri/tests/suite/
git commit -F - <<'EOF'
feat(v2): an export area can be a group of folders

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 2: Pin cases already in the repo when an area becomes a group (Rust, save time)

This is an owner decision (2026-12-04), and the rules are in spec section 2, under "Pinning cases already in the repo". It runs in Rust at save time so that no client can skip it.

**Files:**
- Modify: `src-tauri/src/pw_export/mapping.rs` (add `pin_on_grouping`)
- Modify: `src-tauri/src/pw_export/export.rs` (add `save_map_checked`)
- Modify: `src-tauri/src/commands/pw_export.rs`. `pw_export_save_map` keeps its signature, so the bindings do not change. Under `records_lock`, it calls `export::save_map_checked(&root, &organization, &project, &clone_path(), &map)`. The per-area and per-case validation moves into `save_map_checked`.
- Test: `src-tauri/tests/suite/pw_export_mapping.rs`, `src-tauri/tests/suite/pw_export_write.rs`

**Interfaces:**
- Consumes:
  - `AreaPlacement` and `FolderGroup` from Task 1.
  - `crate::pw_repo::presence::{Presence, Found, scan_repo}`. `Presence.cases: BTreeMap<i32, Found>`; `Found.sections` is the clone-relative test-case files holding a non-Excluded `## <id>` heading.
  - `crate::pw_repo::layout::test_case_file(rel) -> Option<Vec<String>>`, which gives the feature path of `suites/<path>/test-cases/<name>.md`.
  - `crate::pw_export::clone::open(&Path) -> Result<ClonedRepo, String>`.
- Produces:
  - `pub fn pin_on_grouping(old: &ExportMap, new: &mut ExportMap, presence: &Presence) -> Vec<i32>` in `mapping`.
    - It applies to each area that `old` places as `Folder(p)` and `new` places as `Group(_)`. The key is matched exactly, or case- and outer-space-insensitively as `export::placed` does.
    - For each such area, every case id has `p`'s path inserted into `new.cases` when all of these hold: the id is in `presence.cases`; it is not already in `new.cases`; and one of its `sections` has a `test_case_file` feature path equal to `p.path` split on `/`, compared folder by folder, case-insensitively.
    - It returns the pinned ids, sorted and deduplicated.
  - `pub fn save_map_checked(root: &Path, org: &str, project: &str, clone_path: &str, map: &ExportMap) -> Result<(), String>` in `export`, which runs in this order:
    1. Validate every area (`Area "{area}": {e}`) and every case (`Case {id}: {e}`), as the command does today.
    2. `mapping::load` the saved map.
    3. If any area turns from a folder into a group: `clone::open` the clone, failing with `The Playwright clone could not be read, so the cases already exported for "{area}" could not be kept in their folders. Choose the clone folder and save again.` (first such area by key order). Then `scan_repo` it and call `pin_on_grouping`.
    4. `mapping::save`.

    Nothing is written when any step fails.

- [ ] **Step 1: Write the failing pure tests** (append to `pw_export_mapping.rs`; build `Presence` and `Found` directly, since their fields are public)

```rust
const OLD: &str = "sl/admin/performance/DW-competencies";
fn section(folder: &str) -> String { format!("suites/{folder}/test-cases/x.md") }

#[test]
fn pinning_keeps_exported_cases_where_they_are_when_an_area_becomes_a_group() {
    // old.areas["Wizard"] = Folder(OLD)
    // new.areas["Wizard"] = Group { parent: "sl/admin/performance", members: ["DW-goal-groups"] }  (OLD is not a member)
    // new.cases[4] = "sl/admin/elsewhere"
    // presence: 1 -> sections [section(OLD)]; 2 -> sections [section("sl/admin/other")];
    //           3 -> excluded_in [section(OLD)], sections []; 4 -> sections [section(OLD)];
    //           5 -> sections [section("sl/admin/performance/dw-competencies")]   (capitals differ)
    // assert pin_on_grouping(&old, &mut new, &presence) == vec![1, 5]
    // assert new.cases[&1] == Placement { path: OLD } and new.cases[&5] == Placement { path: OLD }
    // assert new.cases[&4].path == "sl/admin/elsewhere"; 2 and 3 are not in new.cases
}

#[test]
fn pinning_does_nothing_unless_a_folder_becomes_a_group() {
    // folder -> folder, group -> group, and an area new in `new` as a group (absent from `old`):
    // each returns vec![] and leaves new.cases unchanged
}
```

- [ ] **Step 2: Write the failing save tests** (append to `pw_export_write.rs`; reuse `Fx`, `good`, `export`, `docs`, `preview_of`, `MD_REL`)

```rust
#[test]
fn saving_a_group_pins_the_areas_exported_cases_and_they_export_again() {
    let fx = Fx::new();
    fx.good(96, "Exported before");
    export(&fx, &[96], &docs(&[(96, "Exported before")])).unwrap();   // now in MD_REL (proficiency-levels)
    fx.good(97, "Never exported");
    let mut map = v2_lib::pw_export::mapping::load(fx.root.path(), ORG, PROJECT).unwrap();
    map.areas.insert("Definition Wizard".into(), AreaPlacement::Group(FolderGroup {
        parent: "sl/admin/performance".into(), members: vec!["proficiency-levels".into(), "DW-goal-groups".into()] }));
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
    // same group map; before = bytes of mapping::path(..)
    // save_map_checked(.., "", &map) == Err("The Playwright clone could not be read, so the cases already exported for \"Definition Wizard\" could not be kept in their folders. Choose the clone folder and save again.")
    // bytes unchanged
    // a save that keeps the area a folder succeeds with clone_path "" (the clone is not read)
}

#[test]
fn a_bad_placement_still_refuses_the_whole_save() {
    // map.cases[5] = Placement { path: "sl/_x" }: save_map_checked is Err starting "Case 5: "; file unchanged
}
```

- [ ] **Step 3: Run the tests to see them fail**

Run: `cd src-tauri && cargo test --test suite pw_export_mapping::`
Expected: compile error (`pin_on_grouping` not found).

- [ ] **Step 4: Implement `pin_on_grouping`, then `save_map_checked`, then switch the command over**

The command's own validation loops go away, because they are now inside `save_map_checked`.

- [ ] **Step 5: Run the tests**

Run, one at a time:
- `cd src-tauri && cargo test --test suite pw_export_mapping::`
- `cd src-tauri && cargo test --test suite pw_export_write::`

Expected: PASS.

- [ ] **Step 6: Commit**

```bash
git add src-tauri/src/pw_export/mapping.rs src-tauri/src/pw_export/export.rs src-tauri/src/commands/pw_export.rs src-tauri/tests/suite/pw_export_mapping.rs src-tauri/tests/suite/pw_export_write.rs
git commit -F - <<'EOF'
feat(v2): cases already in the repo keep their folder when an area becomes a group

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 3: Section clicks in the preview (Rust)

**Files:**
- Create: `src-tauri/src/pw_export/sections.rs`
- Modify: `src-tauri/src/pw_export/mod.rs` (add `pub mod sections;`), `src-tauri/src/pw_export/export.rs` (`PreviewCase.section_clicks`, set in `evaluate`)
- Create: `src-tauri/tests/suite/pw_export_sections.rs`, and add `mod pw_export_sections;` beside the other `pw_export_*` lines in `src-tauri/tests/suite/main.rs`
- Test: `src-tauri/tests/suite/pw_export_write.rs` (one preview test)

**Interfaces:**
- Consumes: `CaseScript` (`autorun/mod.rs`), `Action` (`browser/actions.rs`), `Target::links()` (`browser/locator.rs`, public; a legacy string is one css-only link).
- Produces:
  - `pub const MAX_SECTION_CLICKS: usize = 3;`
  - `pub fn section_clicks(script: &CaseScript) -> Vec<String>` in `v2_lib::pw_export::sections`.
  - `PreviewCase.section_clicks: Vec<String>`.

The rules come verbatim from spec section 3:
- Steps are read in order, top-level `actions` only.
- `Click` gives a label: the last link's `name`, else `text`, else `has_text`, trimmed and non-empty. A link with `input` set gives none.
- Labels are deduplicated case-insensitively, keeping the first spelling, and capped at 3.
- The scan stops at the first `Fill`, `SelectOption`, `Navigate`, `ReturnToArea`, `OpenTab`, `SwitchTab` or `UseComponent`.
- `WhenVisible`, `WhenHidden` and `RepeatWhileVisible` are skipped without looking inside.
- Any other action is passed over.

- [ ] **Step 1: Write the failing tests** in `pw_export_sections.rs`

Build each `CaseScript` with `serde_json::from_value(json!({"case_id": 1, "title": "t", "steps": [...]}))`. Check `Action::WhenVisible`'s fields in `browser/actions.rs` for its JSON shape.

```rust
#[test] fn the_opening_clicks_are_the_section_clicks()
// click {role:"tab",name:"Competencies"}, expect_visible {...}, click {text:"Add competency"},
// fill {...}, click {role:"button",name:"Save"}
//   => ["Competencies", "Add competency"]
#[test] fn the_innermost_link_names_the_click()
// click [{role:"dialog",name:"Wizard"},{role:"link",name:"Goal groups"}] => ["Goal groups"];
// click {css:"li", has_text:"Preview"} => ["Preview"]
#[test] fn a_css_selector_or_a_blank_name_gives_no_label()
// click "#go", click {css:".x"}, click {role:"button",name:"  "} => []
#[test] fn conditional_actions_are_skipped_whole()
// when_visible {.., then:[click {text:"Close"}]}, then click {text:"Preview"} => ["Preview"]
#[test] fn at_most_three_labels_and_each_once()
// clicks "A", "a", "B", "C", "D" (as {text:..}) => ["A", "B", "C"]
#[test] fn the_scan_stops_at_the_first_fill_or_navigation()
// click A, navigate {url}, click B => ["A"]; click A, select_option {...}, click B => ["A"]
#[test] fn clicks_in_later_steps_count_too()
// step 1 {by_auto_run: true, actions: []}, step 2 [click A], step 3 [click B] => ["A", "B"]
```

Append to `pw_export_write.rs`:

```rust
#[test]
fn the_preview_carries_each_cases_section_clicks() {
    let fx = Fx::new();
    fx.script(95, "Edit", "admin", "Definition Wizard", json!([{ "kind": "click", "selector": { "role": "tab", "name": "Goal groups" } }]));
    fx.run("r95", "5", 95, "Passed");
    assert_eq!(preview_of(&fx, 95).section_clicks, vec!["Goal groups".to_string()]);
}
```

- [ ] **Step 2: Run the tests to see them fail**

Run: `cd src-tauri && cargo test --test suite pw_export_sections::`
Expected: compile error (`sections` not found).

- [ ] **Step 3: Implement `section_clicks`**

Match on `Action` explicitly for the stopping kinds and the skipped containers, with `_ => {}` for the rest. Then set `pc.section_clicks = sections::section_clicks(&script)` in `evaluate` right after `pc.has_script = true`, before any later failure can return.

- [ ] **Step 4: Run the tests**

Run, one at a time:
- `cd src-tauri && cargo test --test suite pw_export_sections::`
- `cd src-tauri && cargo test --test suite pw_export_write::`

Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/pw_export/ src-tauri/tests/suite/pw_export_sections.rs src-tauri/tests/suite/main.rs src-tauri/tests/suite/pw_export_write.rs
git commit -F - <<'EOF'
feat(v2): the export preview names the section each script opens

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 4: Member matching and the ungrouped prefix fix (webview)

**Files:**
- Modify: `src/screens/Playwright/folderSuggest.ts`
- Test: `tests/screens/Playwright/folderSuggest.test.ts` (append; every existing test stays unchanged and passing)

**Interfaces:**
- Produces:
  - `export type MemberSuggestion = { member: string; from: "section" | "title" }`
  - `export function suggestMember(sectionClicks: string[], title: string, members: string[], present: string[]): MemberSuggestion | null`
  - `members` is every name the group lists, and common words are counted over them. `present` is the names the clone has, compared case-insensitively; only those can be returned, and `member` is returned spelled as in `members`.
- Changes: `suggestFolder` also drops, from every candidate's words, the words of `lastOf(area)`.

The rules come verbatim from spec section 3:
- Common words are words in more than half of `members` and in at least two.
- A member's words are its words minus the common words and minus one-letter words. A member left with none keeps all its words of two or more letters.
- A member matches a text when all its words are in the text's words, with singular and plural treated alike (reuse `has`).
- Most words wins, and a tie gives nothing.
- Clicks are tried in order: the first click that matches any member decides, and a tie there skips straight to the title. Then the title.
- Factor the shared scoring out of `suggestFolder` into one private helper. Don't write the loop twice.

- [ ] **Step 1: Write the failing tests**

```ts
const DW = ["DW-competencies", "DW-goal-groups", "DW-preview", "DW-proficiency-levels"];

test("suggestMember: a section click picks the member, with the common prefix ignored", () => {
  expect(suggestMember(["Goal groups"], "Edit a thing", DW, DW)).toEqual({ member: "DW-goal-groups", from: "section" });
});
test("suggestMember: the title is used when no click names a member", () => {
  expect(suggestMember(["Save"], "Proficiency Levels - add a level", DW, DW)).toEqual({ member: "DW-proficiency-levels", from: "title" });
  expect(suggestMember([], "Nothing here", DW, DW)).toBeNull();
});
test("suggestMember: a click that names two members equally falls to the title", () => {
  const m = ["DW-goal-groups", "DW-goal-weights", "DW-preview"];
  expect(suggestMember(["Goal"], "Preview shows all", m, m)).toEqual({ member: "DW-preview", from: "title" });
});
test("suggestMember: a member with no prefix in a mixed group still matches", () => {
  const m = ["DW-competencies", "DW-goal-groups", "DW-preview", "strategic-objectives"];
  expect(suggestMember(["Competencies"], "x", m, m)).toEqual({ member: "DW-competencies", from: "section" });
  expect(suggestMember([], "Strategic objectives - edit", m, m)).toEqual({ member: "strategic-objectives", from: "title" });
});
test("suggestMember: a member the clone lacks is never suggested", () => {
  expect(suggestMember(["Preview"], "Preview", DW, DW.filter((n) => n !== "DW-preview"))).toBeNull();
});
test("suggestMember: a word in only half the members still counts", () => {
  const m = ["DW-goal-groups", "DW-goal-weights", "DW-preview", "strategic-objectives"];
  expect(suggestMember([], "Goal weights - edit", m, m)).toEqual({ member: "DW-goal-weights", from: "title" });
  expect(suggestMember([], "Edit groups", m, m)).toBeNull();
});
test("a prefix the area's own folder shares with its siblings is ignored", () => {
  const p = (n: string) => `sl/admin/performance/${n}`;
  const paths = ["DW-competencies", "DW-goal-groups", "DW-preview", "PC-cycles", "PC-goal-plans", "strategic-objectives"].map(p);
  expect(suggestFolder("Goal groups - add a group", p("DW-competencies"), paths)).toBe(p("DW-goal-groups"));
  expect(suggestFolder("Preview shows every section", p("DW-competencies"), paths)).toBe(p("DW-preview"));
});
```

- [ ] **Step 2: Run the tests to see them fail**

Run: `npx vitest run tests/screens/Playwright/folderSuggest.test.ts`
Expected: FAIL (`suggestMember` is not exported, and the last test returns null).

- [ ] **Step 3: Implement the change**

Update the file's top comment so it describes both suggestions.

- [ ] **Step 4: Run the tests**

Run: `npx vitest run tests/screens/Playwright/folderSuggest.test.ts`
Expected: all PASS, the old tests included.

- [ ] **Step 5: Commit**

```bash
git add src/screens/Playwright/folderSuggest.ts tests/screens/Playwright/folderSuggest.test.ts
git commit -F - <<'EOF'
feat(v2): export suggests a group's folder from the section a case opens

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 5: Group editor in the Areas mappings (webview, plus bindings)

**Files:**
- Regenerate: `src/bindings.ts` (`cd src-tauri && cargo test --test bindings`)
- Create: `src/screens/Playwright/folderGroups.ts`, `src/screens/Playwright/AreaGroupEditor.tsx`
- Modify: `src/screens/Playwright/PlaywrightExportDialog.tsx` (area state, draft, validation, Areas section, area lookup), `src/dev/demoPlaywright.ts` (the new `PreviewCase` fields on `base`: `area: null, needs_folder: false, section_clicks: []`)
- Test: create `tests/screens/Playwright/AreaGroupEditor.test.tsx`. Modify `tests/screens/Playwright/PlaywrightExportDialog.test.tsx`: add the `area` field to the fixtures (`row()` gets `area: "Wizard"`, PREVIEW case 10 gets `area: "Definition Wizard"`, the rest `null`), with assertions unchanged, and add the new tests.

**Interfaces:**
- Consumes: the bindings' `AreaPlacement`, `FolderGroup`, `Placement`, and `PreviewCase.area` / `needs_folder` / `section_clicks` (Tasks 1-3).
- Produces in `folderGroups.ts`:
  - `export const isGroup = (p: AreaPlacement | undefined): p is FolderGroup => !!p && "members" in p;`
  - `export function parentsOf(featurePaths: string[]): string[]`: the unique parents, sorted.
  - `export function foldersUnder(parent: string, featurePaths: string[]): string[]`: last-folder names directly under `parent`, sorted.
  - `export function missingMembers(group: FolderGroup, featurePaths: string[]): string[]`: members with no case-insensitive match in `foldersUnder`.
  - `export function presentMembers(group: FolderGroup, featurePaths: string[]): string[]`: members that do have one.
- Produces in `AreaGroupEditor.tsx`: `export default function AreaGroupEditor(props: { area: string; group: FolderGroup; featurePaths: string[]; disabled: boolean; onChange: (g: FolderGroup) => void })`. It renders:
  - A Combobox (`ariaLabel` `Parent folder for ${area}`, `options` = `parentsOf`, plus the saved parent if it is not in that list). Changing it calls `onChange({ parent, members: [] })`.
  - One `Checkbox` per `foldersUnder` name (`ariaLabel` `${name} in ${area}`), then one per missing member, ticked, followed by the text `not in the clone` (`text-warning`).
  - `members` is always kept sorted with `localeCompare`.
  - With no folders under the parent: `Hint` `This folder has no feature folders in the clone.`
  - The list sits in `max-h-48 overflow-y-auto`.
  - **Tick matching** (owner decision): a small text `input` (`aria-label` `Tick folders in ${area} starting with`, placeholder `DW-`) and a `Button` `size="sm" variant="outline"` with `<IconConfirm aria-hidden />` and the label `Tick matching`.
    - The button is disabled while the trimmed text is empty or `disabled` is true.
    - Pressing it calls `onChange` once, with `members` set to the sorted union of the current members and every `foldersUnder` name that starts with the trimmed text, compared case-insensitively.
    - It never unticks anything, and the typed text is never stored.
    - With no match it changes nothing (no `onChange` call).
- Dialog changes:
  - `areas` state becomes `Record<string, AreaPlacement> | null`.
  - Each area gets a `Select` (`aria-label` `Placement for ${name}`) with options `folder` ("One folder") and `group` ("Group of folders"). Folder to group: `{ parent: parentOf(path), members: <last of path, if foldersUnder lists it> }`. Group to folder: `{ path: members[0] ? member path : "" }`.
  - A group draft is invalid without a parent or a member, with the message `needs a parent folder and at least one ticked folder`.
  - `unsaved` compares groups with members sorted.
  - The Areas hint becomes: `Where each area's specs go in the clone: one feature folder under suites/, such as sl/admin/performance/rating-methods, or a group of folders under one parent when each case belongs in one of them.`
  - Replace `areaFolderOf` with a lookup by `c.area` in the `areas` draft. A folder area's title suggestion still needs `c.seg` and a non-empty draft path (today's rule). A grouped area gives no folder suggestion; Task 6 adds its own.

- [ ] **Step 1: Regenerate the bindings and check the types**

Run: `cd src-tauri && cargo test --test bindings`
Expected: PASS, and `src/bindings.ts` now has `AreaPlacement` (`Placement | FolderGroup`), `FolderGroup`, and the three new `PreviewCase` fields.

- [ ] **Step 2: Write the failing tests**

`AreaGroupEditor.test.tsx` (render with a `vi.fn()` `onChange`; features `sl/admin/performance/{DW-competencies,DW-goal-groups,strategic-objectives,PC-cycles}`):
- `"lists the folders under the parent and ticks the members"`: the checkboxes are exactly `DW-competencies in Wizard`, `DW-goal-groups in Wizard`, `PC-cycles in Wizard`, `strategic-objectives in Wizard`. Only the members are `aria-checked="true"`.
- `"ticking a folder adds it, sorted"`: from members `["strategic-objectives"]`, ticking DW-goal-groups calls `onChange({ parent: "sl/admin/performance", members: ["DW-goal-groups", "strategic-objectives"] })`.
- `"a member the clone no longer has shows as missing and stays until unticked"`: members `["DW-old", "DW-preview"]` give checkboxes `DW-old in Wizard` and `DW-preview in Wizard`, both ticked, with `not in the clone` shown twice. Unticking `DW-old` calls `onChange` with `members: ["DW-preview"]`.
- `"changing the parent clears the ticks"`.
- `"tick matching ticks every folder starting with the text and never unticks"`:
  - From members `["strategic-objectives"]`, type `dw-` into `Tick folders in Wizard starting with` and press `Tick matching`. `onChange` is called once with `members: ["DW-competencies", "DW-goal-groups", "strategic-objectives"]`.
  - Typing `zz` and pressing it makes no `onChange` call.
  - With the box blank, `Tick matching` is disabled.

`PlaywrightExportDialog.test.tsx`:
- `"an area can be made a group of folders by ticking folders under a parent"`: change `Placement for Wizard` to `group`, which seeds parent `sl/admin/performance` and ticks the area's folder. Tick one more, then Save mappings. The `pw_export_save_map` args `map.areas.Wizard` equal `{ parent: "sl/admin/performance", members: [<the two, sorted>] }`.
- `"a group with no folders ticked blocks the save"`: untick every member. The text `needs a parent folder and at least one ticked folder` appears and `Save mappings` is disabled.
- `"a saved group loads into the editor"`: a preview with `map.areas.Wizard` as a group shows the `Placement for Wizard` select at `group` and the parent combobox showing `sl/admin/performance`.

- [ ] **Step 3: Run the tests to see them fail**

Run: `npx vitest run tests/screens/Playwright/AreaGroupEditor.test.tsx tests/screens/Playwright/PlaywrightExportDialog.test.tsx`
Expected: FAIL (the module is missing and there is no Placement select).

- [ ] **Step 4: Implement**

Write `folderGroups.ts`, then `AreaGroupEditor.tsx`, then the dialog and demo changes. Update the dialog's top comment to describe groups.

- [ ] **Step 5: Typecheck and run the tests**

Run, one at a time:
- `npx tsc --noEmit`, expected no errors.
- `npx vitest run tests/screens/Playwright tests/ui-consistency.test.ts`, expected PASS.

- [ ] **Step 6: Commit**

```bash
git add src/bindings.ts src/screens/Playwright/folderGroups.ts src/screens/Playwright/AreaGroupEditor.tsx src/screens/Playwright/PlaywrightExportDialog.tsx src/dev/demoPlaywright.ts tests/screens/Playwright/
git commit -F - <<'EOF'
feat(v2): place an export area as a group of folders

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 6: Grouped case rows: needs a folder, member pick, suggestions (webview)

**Files:**
- Modify: `src/screens/Playwright/PlaywrightExportDialog.tsx` (`folderLine`, `caseRow` badge and reason, `suggestionFor` / `suggestions`, the cases hint)
- Test: `tests/screens/Playwright/PlaywrightExportDialog.test.tsx`

**Interfaces:**
- Consumes: `suggestMember` (Task 4); `isGroup`, `presentMembers` and `FolderGroup` paths (Task 5); `PreviewCase.needs_folder`, `section_clicks` (`?? []`) and `area`.
- Behaviour comes from spec section 4. For a case whose `c.area` draft `isGroup(..)` and that is not excluded:
  - `folderLine` renders a `Select` with `aria-label` `Folder for #${id}`. Its options are `""` ("Choose a folder"), then `group.parent + "/" + m` for each `presentMembers`, then, when `own[id]` is set and is not one of those paths, `own[id]` itself.
  - Choosing a path sets `own[id]`. Choosing `""` deletes `own[id]`.
  - When `own[id]` is outside the group, show `Outside the area's group of folders` (`text-warning`).
  - With no `own[id]`, show `Needs a folder` (`text-warning`) and, when `suggestMember(c.section_clicks ?? [], c.title, group.members, presentMembers(..))` gives one, `Suggested: ${member}` (`text-accent`) plus the existing `Use` button (`aria-label` `Use the suggested folder for #${id}`), which sets `own[id]` to the member's path.
  - No Own folder or Area's folder buttons.
- `suggestions`, and with them the existing `Use N suggested folders` button (shown at two or more), include grouped suggestions as `[id, memberPath]`.
- The badge: `c.needs_folder` shows a `StatusBadge tone="warning"` reading `Needs a folder` in place of `Cannot export`. The reason line is hidden when `c.needs_folder`.
- The cases hint gains `A case in an area with a group of folders goes to the one chosen for it.` when any listed case's area draft is a group.

- [ ] **Step 1: Write the failing tests** (fixture `GROUP_PREVIEW`)

Fixture: areas `["Wizard"]`, `map.areas.Wizard = { parent: "sl/admin/performance", members: ["DW-competencies", "DW-goal-groups", "strategic-objectives"] }`. Structure features under `sl/admin/performance`: `DW-competencies`, `DW-goal-groups`, `strategic-objectives`, `PC-cycles`. Cases (all `exportable: false, needs_folder: true, area: "Wizard", seg: null`, reason as in the Global Constraints):
- 30, "Add a thing", `section_clicks: ["Goal groups"]`
- 31, "Strategic objectives - edit", `section_clicks: []`
- 32, "Unclear", `section_clicks: []`

Tests:
- `"a grouped area's case needs a folder and offers only the group's folders"`:
  - #32's row shows `Needs a folder` (text and badge), and not `Cannot export`.
  - The option texts of `Folder for #32` are exactly `["Choose a folder", "sl/admin/performance/DW-competencies", "sl/admin/performance/DW-goal-groups", "sl/admin/performance/strategic-objectives"]`.
  - There is no `Give #32 its own folder` button.
- `"a grouped case's suggestion comes from its section click, then its title"`: the rows show `Suggested: DW-goal-groups` for #30 and `Suggested: strategic-objectives` for #31. #32 has no `Use the suggested folder for #32` button.
- `"use suggested folders saves each grouped pick per case"`: click `Use 2 suggested folders`, then `Save mappings`. `map.cases` matches `{ 30: { path: "sl/admin/performance/DW-goal-groups" }, 31: { path: "sl/admin/performance/strategic-objectives" } }`, and `map.areas.Wizard` is unchanged.
- `"picking a folder by hand, then choosing none, puts the case back"`: change `Folder for #32` to the DW-competencies path, and `Needs a folder` is gone from #32's row. Change it back to `""`, and `Needs a folder` returns.
- `"an own folder outside the group is kept and said"`: with `map.cases[32] = { path: "sl/admin/other" }`, `Folder for #32` has the value `sl/admin/other`, and the row shows `Outside the area's group of folders`.

- [ ] **Step 2: Run the tests to see them fail**

Run: `npx vitest run tests/screens/Playwright/PlaywrightExportDialog.test.tsx`
Expected: the new tests FAIL.

- [ ] **Step 3: Implement**

Keep `folderLine` readable: put the grouped branch in its own local function `groupFolderLine(c, group)`.

- [ ] **Step 4: Typecheck and run the tests**

Run, one at a time:
- `npx tsc --noEmit`, expected no errors.
- `npx vitest run tests/screens/Playwright tests/ui-consistency.test.ts`, expected PASS.
- `npm test`, expected PASS. One `tests/App.test.tsx` failure that passes on a re-run is the known flake.

- [ ] **Step 5: Commit**

```bash
git add src/screens/Playwright/PlaywrightExportDialog.tsx tests/screens/Playwright/PlaywrightExportDialog.test.tsx
git commit -F - <<'EOF'
feat(v2): grouped cases pick their folder in Export to Playwright

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

### Task 7: How To Use guide text

The Playwright screen has no screenshots (`shots: []` in `docs-site/src/content/playwright.ts`), so `npm run docs:shots` is not needed. If the controller later adds a shot of the export window, the controller runs `docs:shots`.

**Files:**
- Modify: `docs-site/src/content/playwright.ts`
  - The Mappings paragraph, near line 85: add that an area can instead be placed as a **Group of folders** (the **Placement** list), with a **Parent folder** and a tick for each folder under it. A ticked folder the clone no longer has is listed as "not in the clone" until it is unticked. **Tick matching** ticks every folder under the parent whose name starts with what you type. It never unticks, and only the ticked folders count.
  - The folder paragraph, near line 87: a case in a grouped area reads **Needs a folder** until a folder is chosen from its **Folder for** list, which offers only the group's folders. **Suggested:** comes from the section the script opens first, then the case's title. **Use** and **Use N suggested folders** take suggestions. Choices are kept with **Save mappings**, and a case in a grouped area without one is not exported. When you save an area as a group for the first time, each of its cases already in the repo keeps the folder it is in.
- Regenerate: `src-tauri/help/` (`npm run docs:build`, committed)

- [ ] **Step 1: Edit the two paragraphs**

Plain user wording. Name no paths beyond the existing examples, say "Auto Test", and keep the bold control names exactly as the UI spells them: **Placement**, **Group of folders**, **One folder**, **Parent folder**, **Tick matching**, **Needs a folder**, **Folder for**, **Use**, **Use N suggested folders**, **Save mappings**.

- [ ] **Step 2: Build the guide**

Run: `npm run docs:build`
Expected: success, and `src-tauri/help/` changes.

- [ ] **Step 3: Run the guide's tests**

Run: `npx vitest run docs-site`
Expected: PASS (guard, built and content tests).

- [ ] **Step 4: Commit**

```bash
git add docs-site/src/content/playwright.ts src-tauri/help/
git commit -F - <<'EOF'
docs(v2): How To Use covers folder groups in Export to Playwright

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
```

---

## Before merging (controller)

- Run `cd src-tauri && cargo test --tests` once. It regenerates the bindings, and `git status` must show `src/bindings.ts` unchanged.
- Run `npm run build`.
- Hand check, owed to the owner with a real clone: group "Definition Wizard" under `sl/admin/performance`, open the export for a PBI with DW cases, and take **Use N suggested folders**, then Save, then Export. Also check that DW cases already in the repo come back from that first save with their current folder pinned. jsdom cannot catch layout problems: check that the checkbox list scrolls inside the 24rem Mappings card.
