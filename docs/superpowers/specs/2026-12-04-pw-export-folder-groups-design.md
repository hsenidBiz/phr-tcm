# Export to Playwright: folder groups for an area

Date: 2026-12-04. The owner approved the design on 2026-12-04 and corrected it the same day: membership is an explicit list, never a prefix. Later that day the owner also settled the matching rule, the automatic pinning and the prefix shortcut. Those are marked **owner decision**. Decisions marked **my call** are mine; the owner can overrule them.

## Intent

Export to Playwright places each case's spec under `suites/<path>` in the team's clone. Today an area maps to exactly one folder (`ExportMap.areas`, `Placement { path }`), and a case can be given its own folder (`ExportMap.cases`, "Own folder"). In the clone, one TCM area often spans many feature folders, one per section. For example, "Definition Wizard" spans `sl/admin/performance/DW-competencies`, `DW-goal-groups`, `DW-preview`, `DW-proficiency-levels`, `strategic-objectives` and others, next to unrelated `PC-*` folders. The title suggestion (`folderSuggest.ts`) rarely fires, because it ignores only the words that every sibling folder shares. So people set Own folder by hand, case after case.

## Goals

1. An area can be placed as a **folder group**: a parent path plus an explicit list of member folders. A case in a grouped area goes to exactly one member folder and never outside the group.
2. Each case gets a suggested member, drawn from its own script (the section it opens) and then its title.
3. A case with no clear suggestion is marked "needs a folder". Its row offers a pick limited to the group's members.
4. **Use N suggested folders** takes every suggestion at once. Every pick is saved per case in `ExportMap.cases`, so the next export goes straight there.
5. Plain single-folder areas keep working exactly as before, and every saved `*.pwexport.json` keeps loading.

## Non-goals

- Defining membership by a prefix. The **Tick matching** shortcut (section 4) only ticks boxes. No prefix is ever stored.
- Changing where Sync, Finish in the repo or the fingerprint read placements from. They read the case's resolved folder as today.
- Picking a folder automatically when a case is written. A suggestion is only applied when a person takes it.
- Suggesting from the section click for plain single-folder areas. They keep the title-only suggestion, with the prefix fix in section 5.

## 1. Data shape and wire format

In `src-tauri/src/pw_export/mapping.rs`:

```rust
pub struct FolderGroup { pub parent: String, pub members: Vec<String> }   // Serialize, Deserialize, specta::Type
#[serde(untagged)]                                                          // Serialize derived, Deserialize by hand
pub enum AreaPlacement { Folder(Placement), Group(FolderGroup) }
pub struct ExportMap { pub areas: BTreeMap<String, AreaPlacement>, pub cases: BTreeMap<i32, Placement>, .. }
```

- **On disk:** a plain area is written `{"path": "..."}`, exactly as today. A group is written `{"parent": "sl/admin/performance", "members": ["DW-competencies", "strategic-objectives"]}`. Members are folder **names**, not paths, and their order is kept as saved (the dialog saves them sorted).
- **Reading:** `AreaPlacement`'s hand-written `Deserialize` goes through a `serde_json::Value`, following the `RecipeStep` precedent in `autorun/recipe.rs`. An object with a `members` key is read as a `FolderGroup`. Anything else goes to `Placement`'s existing deserializer, which still reads the old `{side, module, feature}` shape. So every existing file loads unchanged.
- **Case placements:** `ExportMap.cases` stays `Placement` (one folder). A case never holds a group.
- **TypeScript:** specta generates `AreaPlacement = Placement | FolderGroup`. The webview tells the two apart with `"members" in p`.
- **Validation:** `FolderGroup::validate` checks the following, and the save refuses the whole map on the first failure, as it does today:
  - The parent is not blank.
  - At least one member is listed.
  - Each member is one folder name: not blank, no `/` or `\`.
  - No member appears twice (case-insensitive).
  - `parent/member` passes `Placement::validate`.

  A member the clone no longer has is **allowed**: it is stored by name and shown as missing.

## 2. Where a case goes (`export.rs::evaluate`)

The rules run in this order:

1. The case's own folder (`ExportMap.cases[id]`) always wins, even when it lies outside the group.
2. The area is a plain folder: the case goes there, as today.
3. The area is a group: the case is **refused**, with `needs_folder = true` and this reason:
   `area "<name>" is a group of folders - choose which of its folders this case goes to`.
   A write therefore fails with `case N cannot be exported: area "..." is a group of folders - choose which of its folders this case goes to. Nothing was written.` Sync's Add new skips the case with the same reason. Nothing is ever guessed.

`PreviewCase` gains three fields:

- `area: Option<String>`: the area or Module the case is placed by. It is filled whenever the script's route can be worked out, even when the case fails for another reason, so the webview knows the case's group.
- `needs_folder: bool`
- `section_clicks: Vec<String>`

### Pinning cases already in the repo (owner decision)

When a save changes an area from one folder to a group, every case already filed in the clone under that folder gets that folder as its own folder (`ExportMap.cases`). Such cases are never refused afterwards. This happens **in Rust at save time** (`export::save_map_checked`, called by `pw_export_save_map`), so no client can skip it. **my call:** Rust rather than the dialog.

- **How "already in the repo" is detected.** Use `presence::scan_repo` on the clone, which is what the export preview and Sync use.
  - The case counts when one of its `Found.sections` (its non-Excluded `## <id>` headings in `suites/**/test-cases/*.md`) is in a test-case file whose feature path (`layout::test_case_file`) equals the area's old folder, compared folder by folder, case-insensitively.
  - `index.json` entries and `// ADO` spec markers are not used. Raw specs all live in `suites/_generated`, so they do not say which feature folder a case belongs to.
  - The section is the placement-derived file, because the export writes it at `suites/<placement>/test-cases/<feature>.md`.
- **Who is pinned:**
  - A case that already has an entry in `ExportMap.cases` is left alone. Its own folder already wins.
  - Excluded cases have no `sections`, so they are not pinned.
  - **my call:** a case filed in that folder by another area that shares it is pinned too. Its own folder is then the folder it already goes to, so nothing changes for it.
- **Pinned outside the group.** A case is pinned to the old folder even when that folder is not a member of the new group. The dialog then shows it as an own folder outside the group, with the same note.
- **Clone unreadable.** If the clone cannot be read while some area is turning into a group, the save is refused and nothing is written. The refusal reads: `The Playwright clone could not be read, so the cases already exported for "<area>" could not be kept in their folders. Choose the clone folder and save again.` A save that turns no area into a group does not read the clone.

## 3. Picking a member: the signals

**Section clicks.** Rust extracts them in `pw_export/sections.rs::section_clicks(&CaseScript)` from the expanded script, the one the preview evaluates. Auto Test's area clicks are never in a script's steps, so everything in the steps comes after the area is reached. The rules:

- Walk the steps in order, top-level actions only.
- A `click` whose target is a locator contributes a label: the last link's `name`, else `text`, else `has_text`, trimmed. A legacy CSS string, a component input placeholder or a blank label contributes nothing.
- Labels are deduplicated case-insensitively. At most `MAX_SECTION_CLICKS = 3` are collected (**my call**).
- The scan stops at the first action that does work inside a section: `fill`, `select_option`, `navigate`, `return_to_area`, `open_tab`, `switch_tab` or `use_component`.
- A `when_visible`, `when_hidden` or `repeat_while_visible` is skipped whole, without looking inside. These usually dismiss a pop-up rather than open a section.
- Every other action (checks, waits, hovers, scrolls) is passed over.

**Matching** happens in the webview (`folderSuggest.ts::suggestMember`), so it follows the group being edited before it is saved. One implementation, on the side that already owns the title suggestion.

1. **Common words** are the words found in more than half of the group's members, and in at least two of them. They are dropped from each member's words. One-letter words are dropped too. A member left with no words keeps all of its words.
   - With all-`DW-*` members, `dw` is dropped, as the owner asked.
   - `strategic-objectives` has nothing to drop.
   - **owner decision (2026-12-04):** "more than half, and at least two" replaces "shared by all members". In a group that mixes `DW-*` folders with `strategic-objectives`, the stricter rule would drop nothing, so a "Competencies" click could never match `DW-competencies`. A two-member mixed group still needs "DW" in the text.
2. A member matches a text when every one of its remaining words is a word of the text. Singular and plural count as the same word, as in `suggestFolder`. The member with the most words wins. A tie gives nothing.
3. The signals are tried strongest first:
   1. Each section click, in order. The first click that matches any member decides. If that click is a tie, the clicks give nothing (later clicks are inside the section).
   2. Then the case title.
   3. Otherwise there is no suggestion, and the row says **Needs a folder**.
4. Only members the clone has are suggested or offered. Common words are counted over all members, so the result does not shift when one folder goes missing.

## 4. UI (`PlaywrightExportDialog.tsx`)

**Mappings, then Areas.** Each area gets a **Placement for <area>** select: **One folder** or **Group of folders**.

- **One folder** is today's Combobox, unchanged.
- **Group of folders** shows `AreaGroupEditor`, a new component:
  - A **Parent folder for <area>** Combobox, listing the parents of the clone's feature folders.
  - One checkbox per feature folder directly under that parent.
  - Each saved member the clone lacks, shown ticked with "not in the clone" (warning token). Unticking it removes it.
  - **Tick matching** (owner decision): a small text box, **Tick folders in <area> starting with**, and a **Tick matching** button with `IconConfirm`.
    - The button ticks every folder under the parent whose name starts with the typed text, case-insensitively.
    - It never unticks, and no prefix is stored: membership is exactly what is ticked.
    - The button is disabled while the box is blank.
- Switching from one folder to a group seeds the parent with the folder's parent and ticks the folder itself. Switching back takes the first ticked member's path.
- Changing the parent clears the ticks.
- A group with no parent or no ticked folder is invalid. It reads "needs a parent folder and at least one ticked folder" and blocks **Save mappings**, exactly as a blanked path does today.

**Case rows** for a case whose area (as edited) is a group:

- The row shows a **Folder for #id** select. Its first option is "Choose a folder", followed by the group's members that the clone has, as full paths.
  - Picking a member sets the case's own folder in the draft.
  - Picking "Choose a folder" removes it.
  - A saved own folder outside the group still shows, as an extra option, with "Outside the area's group of folders" (warning token). It is never dropped silently.
- With no pick yet, the row reads **Needs a folder**. If there is a suggestion, it adds **Suggested: <member>** and a **Use** button (`Use the suggested folder for #id`).
- No **Own folder** or **Area's folder** buttons and no free typing for grouped cases.
- A case with `needs_folder` gets a **Needs a folder** status badge (warning tone) instead of **Cannot export**, and its reason line is not repeated.
- The existing **Use N suggested folders** button (shown at two or more) now counts grouped suggestions too.
- Picks go into `ExportMap.cases` through **Save mappings**, as Own folders do today. While anything is unsaved, Export stays disabled.

The rows also read `PreviewCase.area` instead of inferring the area from `seg`.

## 5. Ungrouped areas: in scope (my call)

`suggestFolder` also ignores, in each candidate, the words of the area's own folder name. For an area at `.../DW-competencies`, the sibling `DW-goal-groups` is matched on `goal groups` alone.

It is in scope because:

- It is a one-line rule change in the file this work already extends, with two tests.
- It is the same failure the owner reported.
- Without it, an area someone leaves as a single `DW-*` folder keeps the old problem.

It is a step of the matching task, not a task of its own.

## 6. Folder rename (`pw_repo/rename_folder.rs`)

- **Renaming the parent, or any folder above it:** the group's parent moves, and it counts as one placement updated. The check says `Export to Playwright places the area "<area>" in a group of folders under this folder.`
- **Renaming a member, staying under the same parent:** the member's name is updated. The check says `Export to Playwright's group of folders for the area "<area>" includes this folder.`
- **Moving a member out from under the parent:** this is listed under breaks for the export settings file: `Lists this folder in the group of folders for the area "<area>", which it would no longer be under.` It needs confirmation like any break. Once confirmed, the member name is kept and shows as missing.
- Case placements behave as today.

## Owner decisions (2026-12-04)

- **Common words:** words found in more than half of the group's members, and in at least two of them (section 3).
- **Automatic pinning** of cases already in the repo when an area becomes a group (section 2).
- **Tick matching** shortcut in the group editor, which ticks only and stores no prefix (section 4).

## Decisions (my call)

- **Rust or webview.** Suggestions are computed in the webview from `section_clicks` that Rust provides. Rust only extracts the section clicks, resolves placements, pins and refuses. The write never uses a suggestion.
- **Suggestions need confirming.** A suggestion is not used until the person takes it (**Use** or **Use N suggested folders**) and saves. This follows the existing Own folder and area suggestion flow, and keeps the rule "never guess silently".
- **Pinning runs in Rust at save time**, and a case another area files in the same folder is pinned too (section 2).
- **At most three section clicks.** The first matching click decides, and a tie stops the click signal.
- **Missing members** are kept by name, shown as missing in the editor, and never suggested or offered in a row's pick.
- **Changelog** (added by the release, not by this work): "Export to Playwright: an area can now go to a group of folders. Each case is matched to its folder from the section its script opens or its title, and Use suggested folders sets them all at once."

## Known edge

Pinning happens only on the save that turns the area into a group. A case someone moves in the repo by hand afterwards keeps the folder it was pinned to. A case first exported after the area became a group needs a pick like any other.
