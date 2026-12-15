# Skills Update 2 (12 December skills) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Bring TCM's built-in skill runtime up to the 12 December phx-* skills:
- G1: the Area is gone from names, status, history, the mind map check, pages and tags.
- G2: each title takes the functional layer above it.
- G3: there is no area_slug tag.
- G4: a feature page with no ID gets a key made from its path, so setup never fails for want of an ID.
- G5: attachments under any key are recognised.
- G6: an "already exists" answer from the wiki is a taken name, whatever the status.
- G7: the feature page itself waits to be sorted when no page is a requirement.
- G8: a workspace takes its own key while it has no uploaded attachment, at setup and at publish. Publish shows that move as a note.

**Architecture:** The v3 Python is the behaviour spec, and its tests are the acceptance list:
- `phx-test-case-generation/scripts/workspace.py` + `tests/test_workspace.py`;
- `phx-test-design/scripts/mindkit.py`.

The work is one round in three ordered groups:
1. area + layer: Tasks 1–4. They share ONE goldens regeneration, in Task 3.
2. key + attachments: Tasks 5–9. The `FeatureKey` type lands first, in Task 5, before every user of it.
3. sorting: Task 10.

Setup keeps the order read → plan (pure) → fetch → apply under `SETUP_LOCK`. Publish keeps read → `plan_publish` (pure) → ask → re-plan → `execute_in`. The key move runs on a clone during the dry run, and on `reg_now` after the yes.

**Tech Stack:**
- Rust: serde (untagged enum), serde_json, sha2 via `registry::sha`, regex, tokio, wiremock in tests.
- Tauri 2 + tauri-specta bindings.
- React 19 + TypeScript, vitest + Testing Library.
- `python` on PATH, run with `-I -X utf8`, only to regenerate goldens.

**Spec:** docs/superpowers/specs/2026-12-15-skills-update-2-design.md
- Impact review: `.superpowers/skill-update/impact-2026-12-15.md`.
- Skill copies (git-ignored): `.superpowers/skill-update/skill-v3/` (new) and `skill-v2/` (old).
- Diff: `.superpowers/skill-update/diffs/v2-to-v3.diff`.

---

## Global Constraints

- The attachment key is the page id, else `"p" + sha256(lowercased feature path)[..8]`, lower-case hex. Pinned values:
  - `/HRMWiki/Feature 135592 Create Cycle/Geo Fencing` → `p0ec3f5f6`
  - `/HR/Ünïcode Feature` → `pf13da17e`
  - `/Feature 135592` → `pd596641d`
  - `/Plain` → `p9131cfbd`
  - `/HRMWiki/PD AI Journey Pilot/PD Feature Documentation/Feature 169813 Employee Attributes` → `pab1f13a0`
- The registry's `wiki.feature_id` stays a JSON int or a JSON string. Each loads and saves back as the same JSON type, because Python reads the same file.
- The attachment pattern is `/\.attachments/(F(?:\d+|p[0-9a-f]{8})-([^)\s]+?)-v(\d+)(\.[A-Za-z0-9]+))(?=[)\s]|$)`.
- These note texts are verbatim:
  - "The key in the attachment names changed from {old} to {new}. No attachment had the old one"
  - "Azure DevOps gave the feature page no ID. Its attachments are named with the key {key}"
  - "The requirement or solution documents changed since the last setup"
  - the stale reason "the requirement or solution documents changed"
  - the ledger line "attachment key changed from {old} to {new}"
- Title: `" | ".join(str(p).strip() for p in (feature, layer, title) if p)`. Here `layer` is the label of the top topic, or the first truthy label below it.
- The long-title warning is `"{cid}: the whole title, with the Feature and the functional layer, is longer than {TITLE_MAX} characters"`.
- The common tags are `module`, then `feature_slug`. There is no `area_slug`.
- An `area` sent to `skill_names` is ignored. Old registry and history files that hold `area` still load, and it is never written or shown.
- On a wiki attachment write, a body containing `already exists` is `NameTaken` whatever the status. Any other 5xx is still an error. A 400 "…does not exist" is still not `NameTaken`.
- PUT lives only in `ado/wiki_write.rs`. There is no DELETE anywhere new, and errors name no URL.
- Rust tests go only in `src-tauri/tests/suite/`, with a `mod` line in `suite/main.rs` for a new file. There is no `#[cfg(test)]` in `src/`. Run them with `cd src-tauri && cargo test --test suite <module>::`.
- `src/bindings.ts` is regenerated only by `cd src-tauri && cargo test --test bindings` (Task 2 only), and never hand-edited.
- Use theme tokens only, and no button label ends in "…".
- No answer, wiki or step text goes to `applog`.
- Never run `cargo fmt`. Run one build or test command at a time. Never set `CARGO_TARGET_DIR` or `--target-dir`.
- Commits use `git commit -F - <<'EOF' … EOF`, ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Stage files by name and never stage `.superpowers/`.
- No version bump, changelog, backlog or docs-shot step. The controller does those.

## Review Focus

1. **The int-or-string key round-trip.** A registry holding `"feature_id": 135592` must save back as an int. One holding `"feature_id": "p0ec3f5f6"` must save back as that string. A malformed `"feature_id": "q123"` must fail to load. The pin is in Task 5: `feature_id_round_trips_as_the_json_type_it_was_read_as`.
2. **A dry run moves nothing.** The publish dry run shows the moved key in the attachment names and in `notes`, but leaves the registry file byte-identical. Only the yes path saves the move. The pin is in Task 9: `a_dry_run_shows_the_key_move_and_saves_nothing`.
3. **The folder name no longer depends on the key.** A workspace folder named `<slug>-135592` must still publish after its key moved to `5`, because `check_wiki` must not rebuild the folder name from the current key. The pin is in Task 9: `a_folder_named_with_the_old_key_still_publishes`.
4. **The layer is the TOP label, trimmed, and an empty top label falls through to the child.** A case two topics down takes the top label, not its own topic's. The label " File list " joins as `File list`. A top topic with no label passes its child's label down. The pin is in Task 3: `a_case_takes_the_functional_layer_above_it` and `an_unlabelled_top_topic_hands_its_child_label_down`.
5. **An old Area is never used again.** A test design that still has `area`/`area_slug` produces no Area in titles, tags, page names lines or errors. A queued entry stamped under the old title must not be reported as "changed in the design". The pins:
   - Task 3: `an_area_in_a_test_design_from_an_earlier_run_is_not_used`;
   - Task 4: `a_case_queued_under_the_old_title_takes_the_new_one_and_is_not_changed`.

---

### Task 1: Fixture skills to 12 December, and drift flags an older skill

**Files:**
- Modify (replace contents): `src-tauri/tests/fixtures/skills/phx-test-analysis/**`, `src-tauri/tests/fixtures/skills/phx-test-design/**`, `src-tauri/tests/fixtures/skills/phx-test-case-generation/**`
- Modify: `src-tauri/src/skills/drift.rs`
- Test: `src-tauri/tests/suite/skill_drift.rs`

**Interfaces:**
- Consumes: `drift::check_with(skill_dir, name, used) -> TcmState`, plus the existing `fixture`, `copy_of`, `skill_with` and `reason` helpers in `skill_drift.rs`.
- Produces:
  - `pub const OLD_SKILL: &str = "This copy of the skill is from before 12 December 2026: it still names an Area. Update the skill to use it with Test Case Manager.";`
  - `fn older_than_12_dec(skill_dir: &Path) -> bool` (private).

Steps:
- [ ] **Refresh the fixtures.** Only the files the fixtures already have are copied. There are no `.py`, `INSTALL.md`, `README.md`, `flow.svg` or `__pycache__` files.
  ```bash
  R="$(git rev-parse --show-toplevel)"; V="$R/.superpowers/skill-update/skill-v3"; F="$R/src-tauri/tests/fixtures/skills"
  for f in $(cd "$F" && find phx-test-analysis phx-test-design phx-test-case-generation -type f); do cp "$V/$f" "$F/$f"; done
  find "$F" -name __pycache__ -prune -print   # expect no output
  git -C "$R" status --short src-tauri/tests/fixtures/skills
  ```
  If v3 has a new `.md` under `references/` or `templates/` of one of these three skills, copy it too. Drift reads those folders. Then confirm with `git diff --stat` that only `.md`/`.json` changed.
- [ ] **Write the failing tests** in `skill_drift.rs`:
  ```rust
  #[test]
  fn the_12_december_skills_are_ready_for_tcm() {
      for name in ["phx-test-analysis", "phx-test-design", "phx-test-case-generation"] {
          assert_eq!(check_with(&fixture(name), name, &[]), TcmState::Ready, "{name}");
      }
  }
  #[test]
  fn a_skill_whose_example_still_has_an_area_is_older() {
      let t = copy_of("phx-test-design");
      // put "area": "My Documents" back at the top of scripts/example.json
      assert_eq!(reason(check_with(t.path(), "phx-test-design", &[])), OLD_SKILL);
      // the same with only "area_slug": "my-documents"
  }
  #[test]
  fn a_skill_md_that_passes_area_is_older() {
      // phx-test-case-generation copy, append "python scripts/workspace.py names --area X" to SKILL.md
      assert_eq!(reason(..), OLD_SKILL);
  }
  ```
  - Rename the existing `the_v2_skills_are_ready_for_tcm` (:47) into the first test. Keep its body's call shape.
  - Add a host case: phx-test-case-generation using a phx-test-design copy with `area` is `NotReady(OLD_SKILL)`.
- [ ] Run `cd src-tauri && cargo test --test suite skill_drift::`. Expect the two new `older` tests to FAIL, because nothing checks for the Area yet.
  - If `the_12_december_skills_are_ready_for_tcm` fails on an `uncovered` reason, the v3 SKILL.md names a command TCM does not map. Stop and report it; it is a spec gap.
- [ ] **Implement `older_than_12_dec`** in `drift.rs`. It is true when either holds:
  - `read_inside(skill_dir, "SKILL.md")` contains `--area`;
  - `scripts/example.json` parses to an object with a top-level `area` or `area_slug` key.

  A missing file counts as not older. In `check_with`, return `TcmState::NotReady { reason: OLD_SKILL.into() }`:
  - before `example_ok` for the skill itself;
  - for each skill in `map.uses`.
- [ ] Run `cd src-tauri && cargo test --test suite skill_drift::`. Expect PASS.
- [ ] Commit:
  ```bash
  git add src-tauri/tests/fixtures/skills/phx-test-analysis src-tauri/tests/fixtures/skills/phx-test-design src-tauri/tests/fixtures/skills/phx-test-case-generation src-tauri/src/skills/drift.rs src-tauri/tests/suite/skill_drift.rs
  git commit -F - <<'EOF'
  feat(skills): fixture skills are the 12 December copies; drift flags an older skill

  Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
  EOF
  ```

### Task 2: The Area leaves names, status, history and the tools (Bindings: yes)

**Files:**
- Modify (Rust):
  - `src-tauri/src/skills/workspace/names.rs`
  - `src-tauri/src/skills/workspace/registry.rs` (:128 field, :155, :515 `status`)
  - `src-tauri/src/skills/workspace/view.rs` (:53-57, :172)
  - `src-tauri/src/skills/workspace/history.rs` (:35, :89)
  - `src-tauri/src/mcp/skill_tools.rs` (:96-101)
- Modify (frontend):
  - `src/lib/mcpTools.ts` (:433)
  - `src/screens/TestCaseGenerator/model.ts` (:169-172)
  - `src/bindings.ts` (regenerated)
- Test (Rust):
  - `src-tauri/tests/suite/skill_names.rs`
  - `skill_routes.rs` (:152-159)
  - `skill_tools.rs` (:70, :96)
  - `skill_workspace_registry.rs` (:168, :388-393, :419)
  - `skill_history.rs`
- Test (frontend):
  - `tests/screens/TestCaseGenerator/model.test.ts` (:182)
  - `StageTable.test.tsx` (:13, :57-58)
  - `ClearConfirm.test.tsx:19`, `HistoryView.test.tsx:11`, `SendToQueue.test.tsx:22`, `analysisQuestions.test.tsx:27`, `index.test.tsx:21,418` and `uacBack.test.tsx:26`, which drop `area` from the `names` objects they build.

**Interfaces:**
- Produces:
  - `SkillNamesView { module: Option<String>, feature: Option<String> }`.
  - `SkillHistoryEntry` without `area`.
  - `Registry` without `area`. serde ignores the unknown key, so old files load and the next save drops it.
  - `status()["names"] == {"module", "feature"}`.
  - `skill_names_in` returns `{"module","feature"}`.
  - TS: `namesLine(names: { module: string | null; feature: string | null }): string` → `` `Module: ${m} · Feature: ${f}` ``.
- Pinned texts:
  - skill_names description: "Read or set the Module and Feature names the workspace keeps. An empty value clears one. Give none to read them."
  - `BAD_REQUEST`: "Say which workspace: feature, and module and/or feature_name as text."
  - mcpTools summary: "Read or set the Module and Feature names the workspace keeps."

Steps:
- [ ] **Write the failing tests.**
  - `skill_names.rs`: every expected `json!({...,"area":…})` becomes two keys. New test:
    ```rust
    #[test]
    fn an_area_sent_is_ignored_and_never_written() {
        let set = call(root.path(), json!({"feature":"my-feature","module":"Leave","area":"Payroll"})).unwrap();
        assert_eq!(set, json!({"module":"Leave","feature":null}));
        assert!(!std::fs::read_to_string(ws.join(REGISTRY)).unwrap().contains("\"area\""));
    }
    #[test]
    fn an_area_in_a_registry_from_an_earlier_run_is_not_shown() {
        // write a registry JSON with "area": "Payroll", "feature": "Geo Fencing"
        assert_eq!(call(root.path(), json!({"feature":"my-feature"})).unwrap(), json!({"module":null,"feature":"Geo Fencing"}));
        assert_eq!(status(&load(..).unwrap().unwrap())["names"], json!({"module":null,"feature":"Geo Fencing"}));
    }
    ```
  - `skill_workspace_registry.rs`: the key-order arrays at :168/:419 lose `"area"`, and the `names` assertions lose `area`.
  - `skill_history.rs`: add `an_old_record_with_an_area_still_lists`. A `history.json` holding `"area":"X"` deserialises to an entry with the other fields intact.
  - `skill_tools.rs:70`: the new description. `:96`: drop `"area"` from the args.
  - `skill_routes.rs:152-159`: an `area` body gives `{"module":null,"feature":null}`.
  - `model.test.ts:182`: `expect(namesLine({ module: "My Documents", feature: null })).toBe("Module: My Documents · Feature: not set")`.
  - `StageTable.test.tsx:58`: "Module: My Documents · Feature: Document upload".
- [ ] Run `cd src-tauri && cargo test --test suite skill_names::`. Expect FAIL, because `area` is still returned.
- [ ] **Implement.**
  - Remove the `area` field, slot and `given(body,"area")` everywhere listed above.
  - Update the two descriptions and the `BAD_REQUEST` text.
  - Update `namesLine` and its doc comment (`Module: m · Feature: f`).
- [ ] Regenerate the bindings with `cd src-tauri && cargo test --test bindings`, then `git diff src/bindings.ts`. Only the `area` lines should go.
- [ ] Run, one command at a time:
  - `cd src-tauri && cargo test --test suite skill_` (all skill_* modules);
  - `npx tsc --noEmit`;
  - `npx vitest run tests/screens/TestCaseGenerator tests/lib`.

  Expect PASS.
- [ ] Commit, staging the files above by name plus `src/bindings.ts`: `feat(skills): the workspace keeps Module and Feature names only`.

### Task 3: Titles take the functional layer; no Area in tags, checks or pages (one goldens regeneration)

**Files:**
- Modify:
  - `src-tauri/src/skills/draw/mindmap/spec.rs` (`full_title`, `upload_title`, `joined_title`, `common_tags`)
  - `src-tauri/src/skills/draw/mindmap/validate.rs` (`check_node` :149/:541, `check_case` :219, the warning :252-255, the pair rules :584-592, the doc at :47)
  - `src-tauri/src/skills/draw/mindmap/pages.rs` (names line :110, `write_cases` ~:276/:295/:349)
  - `src-tauri/src/skills/workspace/registry.rs` (`collect` :328-355)
  - `src-tauri/src/skills/workspace/upload_map.rs` (`common_tags` :37-47, `case_full_title` :74-81)
  - `src-tauri/src/skills/workspace/upload.rs` (:82 comment, which becomes `Feature | functional layer | Title`)
- Modify (goldens, regenerated):
  - `src-tauri/tests/fixtures/skills/test-cases-example.{json,svg,md,out.txt}`
  - `test-design-example.md`
  - `pages-warnings.{svg,design.md,cases.md,out.txt}`
  - `pages-deviations.{svg,design.md,cases.md,out.txt}`
  - `mindmap-warnings.{svg,out.txt}`
- Test:
  - `src-tauri/tests/suite/skill_draw_mindmap.rs` (:698-746 pair rules, :785-802 titles and names line, :865)
  - `skill_draw_entry.rs` (:110)
  - `skill_upload.rs` (:110-160, :568)
  - `skill_workspace_registry.rs` (new `_title` tests)

**Interfaces:**
- Produces:
  - `pub fn full_title(spec: &Value, layer: Option<&str>, case: &Map<String, Value>) -> String`
  - `pub fn upload_title(spec: &Value, layer: Option<&str>, case: &Map<String, Value>) -> String`

    Both join `[feature, layer, title]`, keep the truthy ones (`py_str`), trim each with `is_py_space`, and join with `" | "`. There is now one body; the `strip` flag goes, because both strip, as mindkit and workspace both do.
  - `pub fn common_tags(spec: &Value) -> Vec<String>`, over `["module","feature_slug"]`.
  - `fn check_node(ctx, spec, node, depth, path, layer: Option<&str>)`. Its body is `let layer = layer.unwrap_or(&name);` and it passes `Some(layer)` to children. Here `name` = label or `"?"`, as mindkit has it.
  - `fn check_case(ctx, spec, c, idx, name, here, layer: &str)`.
  - `fn write_cases(spec, node, depth, uacs, common, page, conflicts, layer: Option<&str>)`.
  - `fn collect(spec, topics, branch, layer: Option<&str>, out, depth)`, where `top = layer.or(the topic label when truthy)`. With no label it stays `None`, so the child's label becomes the layer. This is workspace.py's `walk`.
  - `upload_map::common_tags(spec, pbi, module)` stops pushing `area_slug`.
  - The `case_full_title` fallback (no `_title`) is `upload_title(spec, None, o)`. Ruling: that path is only reached for a case that did not come through `read_cases`.

Steps:
- [ ] **Write the failing tests.**
  - In `skill_workspace_registry.rs`: write `test-design/test-cases.json` to a temp workspace, then call `read_cases(dir)`:
    ```rust
    #[test]
    fn a_case_takes_the_functional_layer_above_it() {
        // spec: {"feature":"Document upload","module":"M","feature_slug":"document-upload","topics":[
        //   {"label":"Upload area","children":[{"label":"PDF","cases":[{"id":"TC01","title":"Verify a PDF is accepted"}]}]},
        //   {"label":" File list ","cases":[{"id":"TC02","title":"Verify Remove deletes the file"}]}]}
        assert_eq!(titles, ["Document upload | Upload area | Verify a PDF is accepted",
                            "Document upload | File list | Verify Remove deletes the file"]);
    }
    #[test]
    fn an_unlabelled_top_topic_hands_its_child_label_down() {
        // top {"label":"","children":[{"label":"Upload","cases":[{"title":"T"}]}]} -> "F | Upload | T"
    }
    #[test]
    fn an_area_in_a_test_design_from_an_earlier_run_is_not_used() {
        // spec with "area":"My Documents","area_slug":"my-documents", top label "Upload"
        assert_eq!(titles, ["Document upload | Upload | Verify a PDF is accepted"]);
    }
    ```
  - In `skill_upload.rs`:
    - `mapping_survives_the_real_importer` (:110): the expected title is `{feature} | {top label} | {title}` and `want` has no `area_slug`;
    - `tags_keep_their_order_and_a_name_cannot_split_one` (:155): `common_tags(&json!({"feature_slug":"slug","area_slug":"area"}), 7, "Mod") == ["7","Mod","slug"]`;
    - :568: drop the area keys from the spec, or keep them and assert they are unused.
  - In `skill_draw_mindmap.rs`:
    - replace the pair-rule tests (:698-746) with `area_keys_are_ignored_by_the_check`: `check(&v2_spec(one(), json!({"area_slug": "Bad Slug"})), true).is_ok()`;
    - title tests (:785-790): `full_title(&json!({"feature":"F"}), Some(" L "), &case(json!({"title":5}))) == "F | L | 5"` and `full_title(&json!({"feature":"F"}), None, ..) == "F | 5"`;
    - names line (:802): `"\nModule: M. Feature: F.\n"`;
    - add a long-title warning test asserting the exact text "TC01: the whole title, with the Feature and the functional layer, is longer than {TITLE_MAX} characters";
    - :865 and `skill_draw_entry.rs:110`: drop `"area","area_slug"` from the key loops.
- [ ] Run `cd src-tauri && cargo test --test suite skill_workspace_registry::`. Expect FAIL, because the titles still use the Area.
- [ ] **Implement** the signatures above. Callers: `validate.rs:541` passes `None`, `pages.rs:349` passes `None`, `registry.rs` `read_cases_with` calls `collect(…, None, …)`. Remove the pair rules at validate.rs:584-592 and the `("Area", …)` entry at pages.rs:110.
- [ ] **Regenerate the goldens once**, with the NEW mindkit.py, in a scratch folder outside the repo:
  ```bash
  R="$(git rev-parse --show-toplevel)"; M="$R/.superpowers/skill-update/skill-v3/phx-test-design/scripts/mindkit.py"; F="$R/src-tauri/tests/fixtures/skills"
  S="$(mktemp -d)"; cd "$S"
  cp "$R/.superpowers/skill-update/skill-v3/phx-test-design/scripts/example.json" "$F/test-cases-example.json"
  python -I -X utf8 "$M" "$F/test-cases-example.json" test-cases.svg test-design.md test-cases.md | tr -d '\r' > "$F/test-cases-example.out.txt"
  cp test-cases.svg "$F/test-cases-example.svg"; cp test-design.md "$F/test-design-example.md"; cp test-cases.md "$F/test-cases-example.md"
  for n in pages-warnings pages-deviations; do
    python -I -X utf8 "$M" "$F/$n.json" test-cases.svg test-design.md test-cases.md | tr -d '\r' > "$F/$n.out.txt"
    cp test-cases.svg "$F/$n.svg"; cp test-design.md "$F/$n.design.md"; cp test-cases.md "$F/$n.cases.md"
  done
  python -I -X utf8 "$M" "$F/mindmap-warnings.json" w.svg w-design.md w-cases.md | tr -d '\r' > "$F/mindmap-warnings.out.txt"
  cp w.svg "$F/mindmap-warnings.svg"
  cd "$R" && rm -rf "$S" && git diff --stat src-tauri/tests/fixtures/skills
  ```
  Expected:
  - `test-design-example.md:5` reads `Module: Employee Documents. Feature: Document upload.`;
  - case headings read `Document upload | Upload a file | …`;
  - the files stay LF, so `git diff` shows no whole-file churn.
- [ ] Run, one at a time:
  - `cd src-tauri && cargo test --test suite skill_draw_mindmap::`
  - `cargo test --test suite skill_draw_entry::`
  - `cargo test --test suite skill_workspace_registry::`
  - `cargo test --test suite skill_upload::`

  Expect PASS. A byte mismatch against a golden is a port bug, not a reason to hand-edit the golden.
- [ ] Commit the files above by name: `feat(skills): titles take the functional layer; the Area leaves tags, checks and pages`.

### Task 4: One-time re-stamp of cases queued under the old title

**Files:**
- Create: `src-tauri/src/skills/workspace/upload_restamp.rs`, with a `pub mod upload_restamp;` line in `workspace/mod.rs`.
- Modify: `src-tauri/src/skills/workspace/upload.rs` (make `queued_stamp` `pub(crate)`; call the re-stamp in `upload_inner`).
- Test: `src-tauri/tests/suite/skill_upload.rs`.

**Interfaces:**
- Consumes:
  - `upload_map::entry_for(spec, case, pbi, module) -> Value`;
  - `upload::queued_stamp(pbi, entry) -> String`;
  - `read_queued(file) -> QueuedFile { doc, entries }`;
  - `Registry.stages.upload.queued: BTreeMap<String, String>`.
- Produces:
  - `pub fn legacy_entry(spec: &Value, case: &Value, pbi: i64, module: &str) -> Value` builds `entry_for` with `title` = the old `Feature | Area | Title` (the old `joined_title` rule over `feature, area, title`, stripped) and `tags` with `area_slug` appended after `feature_slug`, exactly as 2.5.3-beta.23 built it.
  - `pub fn restamp_queued(doc: &mut Value, queued: &mut BTreeMap<String, String>, spec: &Value, pending: &[&Value], pbi: i64, module: &str) -> usize` returns how many entries it rewrote.

Mechanism (ruling): the stamp is computed in `upload_inner` from `entry_for`, and the queue file entry is found by `design_id`. For each pending case, the re-stamp runs only when both hold:
- `queued[id] == queued_stamp(pbi, &legacy_entry(..))`;
- the file's entry with that `design_id` equals `legacy_entry(..)` exactly.

It then replaces that file entry with `entry_for(..)` and sets `queued[id] = queued_stamp(pbi, &new)`. Anything else is left alone, so a case the person or the design really changed still reads as changed.

`upload_inner` calls the re-stamp right after `read_queued`/`pending` and before the changed loop. When n > 0 it:
- writes the queue file with `crate::ai_tools::atomic_write` (pretty + "\n", as today);
- logs `"upload: {n} queued test case(s) took the new title"` via `log(&mut reg, …)`.

The webview's file watcher then swaps the queue row: the title-keyed identity means remove + add. It runs once, because the next call's stamps already match.

Steps:
- [ ] **Write the failing tests** in `skill_upload.rs`, using the existing `workspace`, `queue_file`, `read_queue`, `stamp` and `call` helpers:
  ```rust
  #[tokio::test]
  async fn a_case_queued_under_the_old_title_takes_the_new_one_and_is_not_changed() {
      // spec has area "My Documents"/area_slug "my-documents"; write the queue file with legacy_entry(..)
      // for both cases and record queued[id] = stamp(legacy).
      let out = call(root, false).await;
      assert!(out["changed"].as_array().map_or(true, |a| a.is_empty()), "{out}");
      let q = read_queue(..);
      assert_eq!(q[0]["title"], "Document upload | <top label> | <title>");
      assert!(!q[0]["tags"].as_str().unwrap().contains("my-documents"));
      // second call: no rewrite, file bytes unchanged
  }
  #[tokio::test]
  async fn a_queued_case_edited_after_queueing_is_left_for_the_changed_check() {
      // file entry differs from legacy_entry (steps edited) -> entry untouched, still listed as changed
  }
  ```
- [ ] Run `cd src-tauri && cargo test --test suite skill_upload::`. Expect FAIL: the case is listed in `changed`.
- [ ] Implement `upload_restamp.rs`, following the signatures and mechanism above.
- [ ] Run `cd src-tauri && cargo test --test suite skill_upload::`. Expect PASS.
- [ ] Commit `upload_restamp.rs`, `mod.rs`, `upload.rs` and `skill_upload.rs`: `feat(skills): cases queued under the old title take the new one once`.

### Task 5: `FeatureKey`, an int-or-string attachment key

**Files:**
- Create: `src-tauri/src/skills/workspace/feature_key.rs`, with `pub mod feature_key;` and `pub use feature_key::FeatureKey;` in `workspace/mod.rs`.
- Modify:
  - `registry.rs` (`WikiBlock.feature_id` :30);
  - `links.rs` (`attachment_name` :108; only the type here);
  - `setup.rs` (`folder_candidates` :600, `pick_folder` :609, `stage_view` :246; type only; delete `FEATURE_NUMBER`/`feature_number` :80-88);
  - `setup_read.rs` (`feature_id_of` keeps the old behaviour for now but returns `FeatureKey`; its call sites);
  - `publish_plan.rs` and `publish.rs` (type only).
- Test:
  - Create `src-tauri/tests/suite/skill_feature_key.rs`, with `mod skill_feature_key;` in `suite/main.rs`.
  - Mechanically change `feature_id: <int>` to `feature_id: <int>.into()` in `skill_answers_guard.rs:56`, `skill_answers_local.rs:48`, `skill_answers_read.rs:24`, `skill_answers_save.rs:45`, `skill_names.rs:12`, `skill_publish.rs:26,726`, `skill_routes.rs:28`, `skill_setup.rs:32` (plus `pick_folder` calls :385-407, :494, :696-702), `skill_sources.rs:12`, `skill_upload.rs:60`, `skill_workspace_links.rs:35-148`, `skill_workspace_registry.rs:16,185,403` and `skill_setup_sorting.rs:426`. Equality asserts become `FeatureKey::from(n)`.
  - In `skill_setup_address.rs`, delete `feature_number_reads_the_last_segment_that_names_one` (:86-93) and its import.

**Interfaces:**
- Produces:
  ```rust
  #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
  #[serde(untagged)]
  pub enum FeatureKey { Id(i64), Made(MadeKey) }
  #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
  #[serde(try_from = "String", into = "String")]
  pub struct MadeKey(String);            // always ^p[0-9a-f]{8}$
  impl TryFrom<String> for MadeKey { type Error = String; }
  impl From<i64> for FeatureKey;
  impl std::fmt::Display for FeatureKey;   // 135592 or p0ec3f5f6
  impl FeatureKey { pub fn is_made(&self) -> bool; pub fn parse(s: &str) -> Option<FeatureKey>; }
  pub fn feature_key(path: &str, page_id: Option<i64>) -> FeatureKey;   // id, else "p"+sha(path.to_lowercase())[..8]
  ```
  `parse` accepts a decimal id or a made key. Task 9 uses it.
- `attachment_name(key: &FeatureKey, local: &str, n: u32) -> String` gives `F{key}-{stem}-v{n}{suffix}`.
- `folder_candidates(feature_path: &str, key: &FeatureKey) -> [String; 2]` and `pick_folder(work_root, feature_path, key: &FeatureKey)`.

Steps:
- [ ] **Write the failing tests** in `skill_feature_key.rs`:
  ```rust
  #[test] fn a_page_id_is_the_key() { assert_eq!(feature_key("/X", Some(77)), FeatureKey::from(77)); }
  #[test] fn a_page_with_no_id_gets_a_key_from_its_lowercased_path() {
      assert_eq!(feature_key("/HRMWiki/Feature 135592 Create Cycle/Geo Fencing", None).to_string(), "p0ec3f5f6");
      assert_eq!(feature_key("/HRMWiki/feature 135592 create cycle/GEO FENCING", None).to_string(), "p0ec3f5f6");
      assert_eq!(feature_key("/HR/Ünïcode Feature", None).to_string(), "pf13da17e");
      assert!(feature_key("/Plain", None).is_made());
  }
  #[test] fn feature_id_round_trips_as_the_json_type_it_was_read_as() {
      // a WikiBlock JSON with 135592 -> to_value == 135592 (Number); with "p0ec3f5f6" -> String
      // "q123", "p0EC3F5F6", "p0ec3f5" each fail to deserialize
  }
  #[test] fn an_attachment_name_takes_either_key() {
      assert_eq!(attachment_name(&FeatureKey::from(12), "test-analysis/journeys.svg", 1), "F12-journeys-v1.svg");
      assert_eq!(attachment_name(&feature_key("/Plain", None), "test-analysis/journeys.svg", 2), "Fp9131cfbd-journeys-v2.svg");
  }
  ```
- [ ] Run `cd src-tauri && cargo test --test suite skill_feature_key::`. Expect FAIL (does not compile, because `feature_key` is missing).
- [ ] **Implement** `feature_key.rs` (hash with `registry::sha`) and change the types listed. This task changes no behaviour, except that `feature_number` is gone. `feature_id_of` becomes `feature.id.map(FeatureKey::from)` with the same 400 when it is `None`; Task 6 replaces it.
- [ ] Run `cd src-tauri && cargo test --test suite skill_`. Expect PASS for every skill_* module apart from the deleted test.
- [ ] Commit the files above by name: `refactor(skills): the attachment key is an id or a key made from the path`.

### Task 6: Setup never fails for want of an ID, and takes its own key

**Files:**
- Modify:
  - `src-tauri/src/skills/workspace/setup_read.rs` (`feature_id_of` :65-75 deleted, `read_feature` :79-91, `setup_inner` :257-276, :325-327);
  - `setup.rs` (`STALE_REASON` :27, the note at :369, `apply_setup` :412 notes);
  - `feature_key.rs` (add `take_own_key`, `no_id_note`);
  - `src-tauri/src/mcp/skill_tools.rs` (the skill_setup description and the `wiki_page` property).
- Test:
  - `src-tauri/tests/suite/skill_setup_address.rs` (:124-206);
  - `skill_setup.rs:183`, `skill_publish.rs:1086` (stale text);
  - `skill_setup_sorting.rs:426` (the key becomes `pab1f13a0`);
  - `skill_tools.rs` (the setup description).

**Interfaces:**
- Produces:
  ```rust
  /// workspace.py take_own_key: None when any stage records an attachment with a name, or the key is already `own`.
  /// Otherwise sets reg.wiki.feature_id = own, logs "attachment key changed from {old} to {own}", returns the note.
  pub fn take_own_key(reg: &mut Registry, own: FeatureKey, today: &str) -> Option<String>;
  pub fn no_id_note(key: &FeatureKey) -> String; // "Azure DevOps gave the feature page no ID. Its attachments are named with the key {key}"
  async fn read_feature(c: &AdoClient, w: &WikiRef, feature_path: &str, guess: bool) -> Result<(VersionedPage, TreeNode), Failure>;
  ```
  - "An attachment with a name" means `AttRec.name.is_some()` in any stage's `attachments`.
  - A new workspace's key is `feature_key(&normalize_path(&feature.path), feature.id)`. An existing one keeps its stored key (:325-327 unchanged).
- In `apply_setup`, after the stages are applied and before the out JSON:
  ```rust
  match take_own_key(reg, feature_key(&new_path, snap.feature.id), today) {
      Some(note) => notes.push(note),
      None if first && reg.wiki.feature_id.is_made() => notes.push(no_id_note(&reg.wiki.feature_id)),
      None => {}
  }
  ```
  `first` is the existing `reg.ledger.is_empty()`. The stages must already be named with the key that results, so compute the move before `stage_view` and pass `&reg.wiki.feature_id` into it.
- Texts:
  - `STALE_REASON = "the requirement or solution documents changed"`;
  - the :369 note is "The requirement or solution documents changed since the last setup";
  - the skill_setup description: "Set up a feature's workspace record for a skill run from the feature's wiki page URL, as the browser shows it (a page path with wiki is accepted too), or a feature name; prefer says whether the wiki's copy or the local one wins when both exist. Writes only the workspace folder on this machine.";
  - `wiki_page`: "The feature's wiki page URL as the browser shows it, or a page path."

Steps:
- [ ] **Write the failing tests** in `skill_setup_address.rs`:
  - Rename :124 to `test_a_page_with_no_id_gets_a_key_made_from_its_path`. The feature is `/Feature 135592` with no id, and the wiki attachment is `Fpd596641d-journeys-v1.svg`. An attachment under the old key is Task 7's test. Assert:
    - `feature_id == FeatureKey::parse("pd596641d").unwrap()`;
    - `test-analysis/journeys.svg` was downloaded;
    - `out["notes"]` contains `"Azure DevOps gave the feature page no ID. Its attachments are named with the key pd596641d"`.
  - Rewrite :137 so its `/Plain` part becomes `test_a_page_with_no_id_and_no_feature_number_sets_up`: code 200, key `p9131cfbd`, and the same note. The two 404 cases stay.
  - In :162, both servers link `Fpd596641d-journeys-v1.svg`. The second setup, with id 777, keeps `pd596641d` because the downloaded attachment is recorded with a name. Its notes contain no "key in the attachment names changed". If `stage_view` does not record `AttRec.name` for a downloaded attachment, stop and report it: the Python records it.
  - Add `a_resetup_keeps_the_made_key_and_does_not_repeat_the_note`.
  - Add `an_old_workspace_with_the_number_of_the_page_above_takes_its_own_key`: set up `/Feature 135592/Step1 - Cycle Setup` with id 77 and no attachment, set `reg.wiki.feature_id = 135592.into()` and save, then set up again. The key is 77, the notes contain "The key in the attachment names changed from 135592 to 77. No attachment had the old one", and the ledger has "attachment key changed from 135592 to 77".
  - :179 and :192 expect `pab1f13a0`. `skill_setup_sorting.rs:426` expects `pab1f13a0`.
  - `skill_setup.rs:183` and `skill_publish.rs:1086` use the new stale reason. `skill_tools.rs` pins the new description.
- [ ] Run `cd src-tauri && cargo test --test suite skill_setup_address::`. Expect FAIL: `/Plain` gives 400.
- [ ] Implement as specified.
- [ ] Run, one at a time:
  - `cd src-tauri && cargo test --test suite skill_setup_address::`
  - `cargo test --test suite skill_setup::`
  - `cargo test --test suite skill_setup_sorting::`
  - `cargo test --test suite skill_tools::`

  Expect PASS.
- [ ] Commit the files above by name: `feat(skills): setup names attachments with a key made from the path when the page has no ID`.

### Task 7: Attachments under any key are recognised

**Files:**
- Modify:
  - `src-tauri/src/skills/workspace/links.rs` (`attachment_hits` :176-190, `from_wiki` :233);
  - `setup.rs` (`stage_view` drops its key parameter);
  - any other `from_wiki` and `attachment_hits` caller (grep `from_wiki(` and `attachment_hits(`).
- Test: `src-tauri/tests/suite/skill_workspace_links.rs` (:74-148 call sites), `skill_setup_address.rs`.

**Interfaces:**
- Produces:
  - `pub fn attachment_hits(text: &str) -> Vec<AttachmentHit>`, built on one `LazyLock<Regex>` of the Global Constraints pattern. The stem and the full name are percent-decoded as today.
  - `pub fn from_wiki(text: &str, page_links: …) -> (String, BTreeMap<String, (String, u32)>)`, with the same return shape as today and no key argument.

Steps:
- [ ] **Write the failing tests** in `skill_workspace_links.rs`:
  ```rust
  #[test]
  fn an_attachment_named_with_another_key_is_taken_and_any_other_file_is_left_alone() {
      let text = "![a](/.attachments/F77-journeys-v1.svg) ![b](/.attachments/Fp0a1b2c3d-map-v2.svg)\n";
      let (out, found) = from_wiki(text, &no_links());
      assert_eq!(out, "![a](journeys.svg) ![b](map.svg)\n");
      assert_eq!(found["journeys.svg"], ("F77-journeys-v1.svg".into(), 1));
      assert_eq!(found["map.svg"], ("Fp0a1b2c3d-map-v2.svg".into(), 2));
      let other = "![c](/.attachments/Flow-chart-v2.png) ![d](/.attachments/screen-v1.png)\n";
      assert_eq!(from_wiki(other, &no_links()).0, other);
  }
  ```
  - Also `Fp0A1B2C3D-…` (upper case) and `Fp0a1b2c3-…` (7 hex) are left alone.
  - In `skill_setup_address.rs`, add `a_workspace_with_another_key_finds_the_attachments_on_the_wiki`: a feature with id 77 whose page links `F135592-journeys-v1.svg` downloads `test-analysis/journeys.svg`.
- [ ] Run `cd src-tauri && cargo test --test suite skill_workspace_links::`. Expect FAIL (the signature differs, so it does not compile).
- [ ] Implement as specified, and update the call sites.
- [ ] Run, one at a time: `cargo test --test suite skill_workspace_links::`, then `cargo test --test suite skill_setup_address::`. Expect PASS.
- [ ] Commit the files above by name: `feat(skills): attachments named with any key are read back`.

### Task 8: "already exists" is a taken name on any status

**Files:**
- Modify: `src-tauri/src/ado/wiki_write.rs` (:241-253).
- Test: `src-tauri/tests/suite/wiki_write.rs`.

**Interfaces:** `WikiWriteError::NameTaken` is unchanged. The new match arm goes right after `200 | 201`:
```rust
_ if sent.body.to_ascii_lowercase().contains("already exists") => Err(WikiWriteError::NameTaken),
```
The 409 arm and the 4xx `already exist` arm stay.

Steps:
- [ ] **Write the failing tests:**
  ```rust
  #[tokio::test]
  async fn a_taken_attachment_name_is_seen_whatever_status_the_wiki_gives() {
      // PUT attachments -> 500, body "The wiki attachment creation failed with message : The path '/.attachments/a.svg' specified in the add operation already exists. Please specify a new path."
      assert!(matches!(err, WikiWriteError::NameTaken));
  }
  #[tokio::test]
  async fn a_busy_server_is_still_an_error() {
      // 500 "The server is busy" -> not NameTaken, and the user-facing text names no URL
  }
  ```
  `does_not_exist_is_not_name_taken` (:227) stays as is. It is a deliberate divergence from ado.py's 4xx "exist" rule.
- [ ] Run `cd src-tauri && cargo test --test suite wiki_write::`. Expect FAIL on the 500 case.
- [ ] Implement the arm.
- [ ] Run, one at a time: `cargo test --test suite wiki_write::`, then `cargo test --test suite ado_put::`. Expect PASS.
- [ ] Commit `wiki_write.rs` and `tests/suite/wiki_write.rs`: `fix(wiki): an attachment name the wiki says already exists is taken, whatever the status`.

### Task 9: The key moves at publish; notes in the dry run, the result and the review

**Files:**
- Modify:
  - `src-tauri/src/skills/workspace/publish.rs` (`publish_inner`, the result JSON);
  - `publish_plan.rs` (`check_wiki` :114-128, `dry_run_json` :304);
  - `setup.rs` (add `folder_fits`).
- Modify (frontend):
  - `src/screens/TestCaseGenerator/model.ts` (`PublishView`, `readPublishPlan` ~:343-405);
  - `src/screens/TestCaseGenerator/PublishConfirm.tsx`.
- Test:
  - `src-tauri/tests/suite/skill_publish.rs` (`publish_run` module);
  - `tests/screens/TestCaseGenerator/model.test.ts` (:110);
  - `tests/screens/TestCaseGenerator/PublishConfirm.test.tsx` (create it if missing, beside the others).

**Interfaces:**
- Produces:
  ```rust
  /// The folder is this feature's: the plain slug, or the slug and a key suffix that parses as a FeatureKey.
  pub fn folder_fits(folder: &str, feature_path: &str) -> bool;
  pub fn dry_run_json(p: &PublishPlan, notes: &[String]) -> Value;   // adds "notes": [...]
  ```
  - `folder_fits` is true when `folder == folder_candidates(path, _)[0]`. It is also true when `folder.rsplit_once('-')` gives a suffix with `FeatureKey::parse(suffix) == Some(k)` and `folder_candidates(path, &k)[1] == folder`.
  - `check_wiki` uses `folder_fits` instead of comparing against the current key's candidates.
- In `publish_inner`, the order changes:
  1. Read the feature page by path first. This is the existing `c.wiki_page_versioned(&w, &normalize_path(&reg.wiki.feature_path), false)`; `Ok(None)` → `NOT_THIS_FEATURE` as today.
  2. `let mut planned = reg.clone(); let note = take_own_key(&mut planned, feature_key(&normalize_path(&reg.wiki.feature_path), page.id), &today()); let notes: Vec<String> = note.into_iter().collect();`
  3. `plan_publish(&dir, &planned, …)`, then `dry_run_json(&plan, &notes)`.
  4. Nothing is saved before the yes. The "nothing changed" early return carries `notes` and saves nothing.
  5. After the yes: the `reg_now.wiki != reg.wiki` check against the ORIGINAL `reg`, then `take_own_key(&mut reg_now, <same own key>, &today())`, then `again = plan_publish(&dir, &reg_now, …)`, then `again != plan` → 409, as today.
  6. `execute_in` saves `reg_now`, with the moved key and its ledger line.
  7. The result JSON gains `"notes": notes`.
- TS:
  - `PublishView` gains `notes: string[]`.
  - `readPublishPlan` reads `payload.notes`: absent → `[]`; not an array of strings → fail closed, as the other arrays do.
  - `PublishConfirm` renders, when `notes.length > 0`, a `<ul aria-label="Notes" className="text-sm text-muted">` with one `<li>` per note, above the attachments table. Use theme tokens only.

Steps:
- [ ] **Write the failing tests.** In `skill_publish.rs` `publish_run`, `feature_id(s)` must mount `/Feature` answering with `"id": 1234`, which is `block()`'s key, so the existing runs do not move. Use a `get_page_with_id` variant of `get_page`.
  ```rust
  #[tokio::test]
  async fn a_dry_run_shows_the_key_move_and_saves_nothing() {
      // registry key 135592 (no attachment name recorded); page /Feature has id 1234
      let before = std::fs::read_to_string(dir.join(REGISTRY)).unwrap();
      let (code, out) = run(&s, t.path(), BODY, Duration::from_millis(50)).await;
      assert_eq!(out["notes"], json!(["The key in the attachment names changed from 135592 to 1234. No attachment had the old one"]));
      assert!(out["attachments"].to_string().contains("F1234-journeys-v1.svg"));
      assert_eq!(std::fs::read_to_string(dir.join(REGISTRY)).unwrap(), before);
  }
  #[tokio::test]
  async fn yes_moves_the_key_and_the_result_says_so() {
      // answer_when_asked(true): attachment PUT name F1234-…; load(dir).wiki.feature_id == 1234.into();
      // ledger has "attachment key changed from 135592 to 1234"; out["notes"] has the note
  }
  #[tokio::test]
  async fn the_key_stays_once_an_attachment_has_its_name() {
      // stages.analysis.attachments["journeys.svg"].name = Some("F135592-journeys-v1.svg") -> no notes, names F135592-…
  }
  #[tokio::test]
  async fn a_folder_named_with_the_old_key_still_publishes() {
      // workspace folder "feature-135592" (folder_candidates("/Feature", 135592)[1]), key 135592 -> moves to 1234; code 200, no "does not match"
  }
  #[test]
  fn folder_fits_takes_the_slug_or_any_key_suffix() {
      assert!(folder_fits("geo-fencing", "/X/Geo Fencing"));
      assert!(folder_fits("geo-fencing-135592", "/X/Geo Fencing"));
      assert!(folder_fits("geo-fencing-p0ec3f5f6", "/X/Geo Fencing"));
      assert!(!folder_fits("other-135592", "/X/Geo Fencing"));
      assert!(!folder_fits("geo-fencing-q1", "/X/Geo Fencing"));
  }
  ```
  - `publish_checks_the_feature_page_by_path` (:713) keeps its `expect(0)` on `/pages/135592` and now also asserts `out["notes"]` has the move note.
  - Existing `dry_run_json(&p)` calls become `dry_run_json(&p, &[])`, and add `assert_eq!(j["notes"], json!([]))`.
  - In `model.test.ts`:
    - `readPublishPlan({...DRY, notes: ["n1"]}).notes` equals `["n1"]`;
    - `readPublishPlan(DRY).notes` equals `[]`;
    - `readPublishPlan({...DRY, notes: [1]})` fails closed in the same way as a malformed `pages` array.
  - In `PublishConfirm.test.tsx`:
    - `screen.getByRole("list", { name: "Notes" })` contains the note text;
    - with no notes, `queryByRole("list", { name: "Notes" })` is null.
- [ ] Run `cd src-tauri && cargo test --test suite skill_publish::`. Expect FAIL: there is no `notes`.
- [ ] Implement as specified. `write_all` already reads `reg.wiki.feature_id` (:439), which is now the moved key on `reg_now`.
- [ ] Run, one at a time:
  - `cd src-tauri && cargo test --test suite skill_publish::`
  - `npx tsc --noEmit`
  - `npx vitest run tests/screens/TestCaseGenerator tests/ui-consistency.test.ts`

  Expect PASS.
- [ ] Commit the files above by name: `feat(skills): publish takes the workspace's own key while no attachment has the old one, and says so`.

### Task 10: The feature page waits when no page is a requirement

**Files:**
- Modify: `src-tauri/src/skills/workspace/sorting.rs` (:193-198), `setup_read.rs` (`read_snapshot` :97-106).
- Test: `src-tauri/tests/suite/skill_setup_sorting.rs`.

**Interfaces:**
- In `sort_pages`, change the branch `else if tops.is_empty() { unsorted.push(tree) }` to `else if !roots.iter().any(|r| r.kind == "requirement") { unsorted.push(tree) }`. This is workspace.py's `sort_pages`.
- In `read_snapshot`, before the `NO_REQUIREMENT` check:
  ```rust
  let (roots, mut waiting) = sort_pages(reg, &tree);
  if let Some(i) = waiting.iter().position(|p| p.path == tree.path) {
      if read_content(c, w, &tree.path).await?.content.trim().is_empty() { waiting.remove(i); }
  }
  ```
  Here `read_content` is the existing content-reading helper in `setup_read.rs`. Only the feature page is read here, and only when it waits.

Steps:
- [ ] **Write the failing tests** in `skill_setup_sorting.rs`, using `mount` and `setup`:
  ```rust
  #[tokio::test]
  async fn test_the_feature_page_waits_when_no_page_is_a_requirement() {
      // feature "/HRMWiki/PMS Revamp  - Phase 2/Reverse Submission", id None, text "# User Story 1\n## UAC 1.1\n",
      // pages [("Solution Design","# Solution design\n"),("Solution Design/Effort Estimation","# Effort\n")], sorting {"Solution Design": "solution"}
      assert_eq!(waiting_pages, ["."]);
      // then {"feature": folder, "requirement": ["."], "leave_out": ["Solution Design/Effort Estimation"]}
      assert_eq!(out["documents"], json!(["requirement/Reverse Submission.md", "solution/Solution Design.md"]));
      assert!(notes.contains(&"solution/Effort Estimation.md is no longer needed and was removed".to_string()));
      assert_eq!(out["next"], "analysis");
      // key: p6adc403e
  }
  #[tokio::test]
  async fn test_a_feature_page_with_no_text_and_no_requirement_page_stops() {
      // feature text "", only a Solution page sorted as solution -> 400 "No page under the feature page was taken as a requirement"
  }
  ```
  - Set up the first test's start state with the existing first-setup → sort-choice flow, as `test_a_page_no_name_sorts_waits_and_its_place_is_kept` does.
  - Keep `test_no_requirement_page_stops_…` (:112) and `an_empty_feature_page_with_documents_named_by_number_…` (:402). Both must still pass unchanged, apart from the Task 6 key.
- [ ] Run `cd src-tauri && cargo test --test suite skill_setup_sorting::`. Expect FAIL: the feature page does not wait once a solution page is sorted.
- [ ] Implement as specified.
- [ ] Run, one at a time:
  - `cd src-tauri && cargo test --test suite skill_setup_sorting::`
  - `cargo test --test suite skill_setup::`
  - then the whole gate: `cd src-tauri && cargo test --tests`, `npx tsc --noEmit`, `npm test`

  Expect PASS. Then check that `cargo test --test bindings` leaves `src/bindings.ts` unchanged.
- [ ] Commit `sorting.rs`, `setup_read.rs` and `skill_setup_sorting.rs`: `feat(skills): the feature page waits to be sorted when no page is a requirement`.

The controller does the version bump, changelog, backlog and release.
