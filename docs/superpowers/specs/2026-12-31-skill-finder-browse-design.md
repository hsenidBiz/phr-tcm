# Skill Finder: browse, recommended by role, and Claude Desktop

Approved by the owner on 2026-12-31 from a working drawing ("Yes build the
Skill Finder as drawn"), then: "It can include Anthropic's official list as
well, the screenshot was taken on another computer".

## Why

- The screen looks unfinished: pills, long full-width cards, nothing to browse.
- On a computer with only Claude Desktop it says Claude Code isn't installed.
  Desktop carries its own copy of Claude Code, and its Code tab reads the same
  user plugins, so TCM can add skills there.

## Goals

- A role dropdown with that role's recommended kits at the top.
- A searchable, filterable area with everything TCM can add: the four
  phr-foundry kits, the owner's three picks, and Anthropic's official list.
- Adding works with Claude Code or with only Claude Desktop.

Not goals: Chat and Cowork (account plugins, nothing another app can add);
installing Claude Code; other marketplaces; ratings; downloading plugin files.

## Approaches considered

1. **Browse only TCM's seven.** Safest, little to browse. The owner chose more.
2. **Seven plus Anthropic's list, read live from GitHub (picked).** The list is
   one JSON file; Claude Code itself does the adding.
3. **Read the list from Claude Code's local copy.** Rejected: not a stable
   interface, and absent until the marketplace has been added.

## Part 1: finding Claude Code

`claude_cli::find()` keeps its order (install paths, then PATH) and gains a
last step, `at_desktop_app(appdata, localappdata)`:

- Roots: `%APPDATA%\Claude\claude-code`, then for each
  `%LOCALAPPDATA%\Packages\Claude_*`: `LocalCache\Roaming\Claude\claude-code`
  (a packaged app's private copy of the same folder).
- Folders named as a version (`semver`) are taken newest first across every
  root, not root by root; on the same version the `%APPDATA%` one comes first.
  In each, `claude.exe` directly, else in a subfolder one level down (the real
  layout is `2.1.358\30b9c0b19dc4\claude.exe`). A version folder without one
  gives way to the next newest. Folders that are
  not versions are skipped; no depth beyond that; links are not followed.
- This is undocumented by Anthropic, so it is only ever the last choice, and a
  miss is an ordinary "not found".
- Only the Skill Finder uses it. Registering AI tools keeps `at_install_paths`
  and `on_path` as they are.

`ClaudeCli` remembers whether it is Desktop's copy. `ClaudeState::Ready` and
`TooOld` gain `desktop: bool`. When nothing is found, `applog::warn` one line
saying which kinds of place were checked (install folder, PATH, Claude
Desktop), with no user path in it.

Sentences:

- Missing: "Neither Claude Code nor Claude Desktop was found on this computer.
  Install either one, then choose Refresh."
- Too old, Desktop's copy: "Update Claude Desktop to add skills from here."
  (the version detail line stays).
- `claude` in a terminal may not exist with only Desktop. When the copy in use
  is Desktop's and a plugin needs a terminal, the message is "{plugin} runs its
  own install command, so it can only be added from Claude Code in a terminal."
  with no command to copy.

## Part 2: Anthropic's official list

New `skill_finder/official.rs`:

- Reads `.claude-plugin/marketplace.json` of `anthropics/claude-plugins-official`
  at `main` from raw.githubusercontent.com, through the same client rules as
  `skills::source` (timeouts, a byte cap: 2 MiB; today it is about 160 KB).
  GET only, nothing about the user in the request.
- Keeps `name`, `displayName`, `description`, `author.name`, `category`,
  `homepage`. At most 2,000 entries. All of it is untrusted text:
  - `name` must match `^[a-z0-9][a-z0-9._-]{0,63}$`, else the entry is dropped
    (this also means it can never read as a command-line option);
  - text loses control and bidirectional-override characters, is trimmed, and
    is cut at 80 characters (names, author, category) or 2,000 (description);
  - `homepage` is kept only when it is a valid `https://` address.
- Duplicate names: the first wins. An entry that is one of the picks
  (`superpowers`) is left out, so it shows once, as the pick.
- Session cache with its own key and the 1 h TTL; Refresh reads again. A failed
  read gives an empty list and `official_note`: "Anthropic's list couldn't be
  read just now. Choose Refresh to try again." The rest of the screen works.
  The two reads (phr-foundry, Anthropic) run at the same time.

`FinderListing` gains `official: Vec<OfficialRow>` (`plugin`, `title`,
`description`, `author: Option`, `category: Option`, `homepage: Option`,
`marketplace`, `repo`, `installed`, `enabled`, `marketplace_known`) and
`official_note: Option<String>`.

**The rule that changes.** Until now every string given to `claude` came from
the built-in catalogue. Now one part, the plugin name, can come from Anthropic's
list. So:

- the marketplace is always the catalogue's own `OFFICIAL`;
- `skill_finder_install` accepts an official plugin only when the name passes
  the pattern above AND is in the list Rust itself read (session copy, or read
  again when there is none). The webview's word is never enough;
- uninstall accepts it when the name passes the pattern and Claude Code lists
  `<name>@claude-plugins-official` as installed for the user;
- still one argument each, never a shell line, never `-y`/`--accept-command`,
  still behind Experimental, the development-build refusal and the one-at-a-time
  claim. "Add all recommended" never includes anything from this list.

`Target.plugin` becomes an owned or `Cow` string; keep `Marketplace` static.
Update the module comments that state the old rule.

## Part 3: the screen

Top to bottom, theme tokens only, existing components (`Select`, `SearchInput`,
`Button`, `Badge`, `Modal`):

1. **Status line**, right-aligned with a Refresh icon button: "Using Claude Code
   2.1.341" or "Using Claude Desktop's Claude Code 2.1.358", with a check mark.
   When adding is off, the reason shows instead, full width, as a quiet notice
   (missing, too old, unreadable, development build).
2. **Recommended card.** "Recommended for" + role dropdown (`Select`; the choice
   is remembered as today; "Choose your role" when none is saved, with the line
   "Choose your role to see what's recommended."). Right: "Add all recommended
   (N)", or the text "All added". Below, one row per recommended kit: icon, name,
   description on one line, and Add / Added. A kit not published yet reads "Not
   on phr-foundry yet".
3. **Browse skills**, with "24 of 323" (matching of total, spoken politely).
   - Search over name, title, description, publisher and, for kits, the skills
     inside.
   - Filters as toggle buttons: All, phr-foundry, Also worth a look, Anthropic's
     list, Added. A category dropdown shows with All and Anthropic's list
     ("All categories" first, then the list's own categories, sentence case,
     alphabetical, and "Other" for entries without one).
   - Order: phr-foundry kits, picks, then Anthropic's by title. With a search,
     name matches come before matches elsewhere, order otherwise kept.
   - A grid of equal-height cards, as many ~260px columns as fit. A card: icon,
     name, Recommended badge when it is, description cut at three lines, and a
     bottom row with "2 skills" / the publisher ("by Adobe") / the source, and
     Add / Added.
   - 24 cards at first, then "Show more (N left)" adds 24. A new search or filter
     starts again at 24.
   - Nothing found: "No skills match." with "Clear search and filters".
4. **Card details** (a `Modal`): clicking the card's name opens it (the name is
   the button; Add stays its own button, nothing nested). Full description, source
   and repository, publisher, category, "Open website" for a homepage through the
   app's existing external-link opener, the kit's skills with their full text, and
   Add or Remove. Remove lives here, not on the card. The "turned off in Claude
   Code" note and the terminal command also show here; a card whose add needs a
   terminal opens its details.
5. **Footer:** "Skills work in Claude Code, VS Code and Claude Desktop's Code
   tab. Start a new session to use them."

The confirm before adding stays. For Anthropic's list it adds: "Anthropic lists
this plugin; {author or 'someone else'} publishes it." when the author isn't
Anthropic. Its other text says "Claude" where it said "Claude Code".

Icons come from `lib/actionIcons.ts`: one per kit/pick, one shared plugin icon
for Anthropic's. All fetched text renders as text, never markup.

Files, one job each, under `src/screens/SkillFinder/`: `index.tsx` (state and
actions), `StatusLine.tsx`, `RecommendedCard.tsx`, `BrowseSection.tsx`,
`SkillCard.tsx`, `SkillDetails.tsx`, `browse.ts` (pure: rows, search, filter,
order, categories). `ProfilePicker.tsx` and `KitCard.tsx` go away. Sample data for
`src/dev/demo.ts` so the screen can be opened in demo mode, with invented
plugins only.

## Tests that prove it

Rust (`tests/suite/skill_finder_*.rs`): order of places and newest version, both
layouts, a packaged root, junk folders, a missing `claude.exe`; native install
beats Desktop's; `desktop` on both states; official parsing (bad names including
`-y` and `--accept-command`, control and bidi characters, long text, http
homepage, duplicates, the pick left out, not JSON, over the cap); failure leaves
the rest and sets the note; install refuses a name that isn't in Rust's list, a
name for another marketplace, and runs exactly `plugin install
<name>@claude-plugins-official --scope user --json` for one that is; uninstall
rule; profile add never touches the list; needs-terminal wording for each copy.

Webview: `browse.ts` unit tests; role change; add all; search, filters, category,
paging and its reset; empty state; details open, close and return focus; Remove
only in details; each reason line; both status lines; official note; confirm text
per publisher; hostile text stays text.
