# The wiki layout

## Pages

```
Feature page                          given to setup. Never written.
  Requirement                         read, with every page under it
    <document>
      <nested document>
  Solution                            read, with every page under it. May be missing.
    <document>
  <any other page>                    sorted by the skill: requirement, solution or left out
  Test Analysis                       created by the command
    Test analysis                     test-analysis/test-analysis.md
    Questions and answers             test-analysis/questions-and-answers.md
  Test Design                         created by the command
    Test design                       test-design/test-design.md
    Test cases                        test-design/test-cases.md
```

`Test Analysis` and `Test Design` get a short index page when the command creates them. A page with one of these two names is never read as a document, at any depth.

## Sorting the pages

Each sub-page of the feature page gets a place: `requirement/`, `solution/`, or left out.

| Sub-page | Sorted by | Place |
|---|---|---|
| a page the registry has a place for | the script | the saved place |
| its name starts with `Requirement` or `Solution`, in any case, so `Requirements` and `Solution Design` also match | the script | that folder |
| any other page | the skill | by the next table |
| the feature page itself, when it has text and no page was taken as a requirement | the skill | by the next table. It is named `.` |

The skill sorts a page by what it holds:

| The page | Goes to |
|---|---|
| says what the feature must do: user stories, UACs, acceptance criteria, business rules, scope, an FRD, BRD or PRD | `requirement/` |
| says how it is built or how it looks: a solution or technical design, architecture, data model, API, screen design, wireframes | `solution/` |
| is neither: meeting notes, plans, status, release notes, test pages, an index with no content of its own | left out |
| holds both kinds in its sub-pages | left out itself, and each sub-page gets its own place |
| could be either after reading it | the closer fit, marked as unsure in the report |

- A place covers the page and every page under it. A place given to a deeper page wins over the one above it. So a nested page that is no document, such as an effort estimate under the solution page, is left out on its own.
- The feature page as `.` is one document, `requirement/<feature page name>.md`. The pages under it keep their own places.
- A place is given with `setup --requirement`, `--solution` or `--leave-out`, and is saved in the registry (`sorting`). A page is named by its path under the feature page, such as `FRD` or `Docs/Screens`.
- With no requirement document and no page left to sort, setup stops. With no solution document, the workspace is in requirement-only mode.
- While no requirement document is downloaded, the `analysis` step is blocked.

## Documents

Every page under a sorted page is downloaded, at any depth. The folders are flat: the wiki's nesting is kept in the file names only.

| Page | Saved as |
|---|---|
| a page directly under a sorted page | `requirement/<page name>.md` |
| a page nested deeper | the names above it in front, joined with ` - `: `requirement/User Story 3 - UACs.md` |
| the sorted page itself, when it has text | `requirement/<its own name>.md` |
| a page with no text and pages under it | nothing. It is a heading in the wiki. |
| a page with no text and no page under it | nothing. Setup names it in a note. |
| two pages that would get the same file name | the second gets the sorted page's name in front, then a number |

- A picture or file a document links is saved in `requirement/attachments/` or `solution/attachments/`, under its own name. In the local document, its link points at that copy, so the skills read it with the document.
- Two kinds of link are followed: a wiki attachment (`/.attachments/<name>`), and a path to a file in the wiki's repository, such as `../Images/flow.png`. A link to a page, to a `.md` file or to a web address is left as it is.
- A wiki attachment already in that folder is not downloaded again, since it is never replaced under the same name. A file linked by a path is downloaded at every setup.
- A document or file that no page gives any more is removed from the folder, and setup says so.
- Setup names each linked file the wiki does not hold. A picture kept outside the wiki, at a web address, is not downloaded, and setup says how many.

## Attachments

The SVG and JSON files of a stage are wiki attachments.

| Local file | Attachment name |
|---|---|
| `test-analysis/journeys.svg` | `F<key>-journeys-v<n>.svg` |
| `test-analysis/journeys.json` | `F<key>-journeys-v<n>.json` |
| `test-design/test-cases.svg` | `F<key>-test-cases-v<n>.svg` |
| `test-design/test-cases.json` | `F<key>-test-cases-v<n>.json` |

The key keeps the files of one feature apart from those of another. The first setup takes the first of these that exists, and saves it in the registry as `feature_id`:

| Order | Key | Example |
|---|---|---|
| 1 | the feature page's ID in Azure DevOps | `F9425-journeys-v1.svg` |
| 2 | a key made from the page's own path: `p` and eight characters | `Fp3fa9c21b-journeys-v1.svg` |

- Azure DevOps returns no ID for some pages. Setup does not stop for it. When it makes the key from the path, it says so in a note.
- A number in the name of a page above, such as `Feature 135592`, is not used as the key. Every page under that page would share it.
- A workspace with an attachment on the wiki keeps its key. A workspace with none yet takes the key by the table, at setup and when a stage is uploaded. A note says so when the key changes.
- The key only names new uploads. An attachment on the command's pages is recognised under any key. So a second workspace of the feature finds the files, even when its own key differs because the page was renamed or got an ID later.

A wiki attachment cannot be replaced under the same name. So a file gets a new name, with the next number, only when its bytes changed. An unchanged file keeps its name and is not uploaded again. When a name is already taken on the wiki, the next number is tried.

## Links, on the way up

The skills write links between their own files as plain file names. `publish` changes them in the copy it sends. The local files are not changed.

| In the local file | On the wiki |
|---|---|
| `![User journeys](journeys.svg)` | `![User journeys](/.attachments/F1234-journeys-v2.svg)` |
| `[questions-and-answers.md](questions-and-answers.md)` | a link to the `Questions and answers` page |
| a file no page shows, such as `journeys.json` | one line at the end of the stage's first page: `Data files: [journeys.json](/.attachments/F1234-journeys-v1.json)` |

A page link is the page's path with each space written as `-` and each `-` as `%2D`, as the wiki writes it.

Any other link is sent as it is. The dry run lists these under `links_left_as_they_are`.

## Links, on the way down

`setup` does the reverse, so the local files are what the skills wrote:

- An attachment of this feature (`F<feature page ID>-...`) is downloaded under its local name, and its link becomes the file name again.
- A link to one of the stage's pages becomes the file name again.
- The `Data files:` line is removed, after its files are downloaded.

An upload followed by a download into an empty folder gives the same files back. The unit tests check this.

## Versions

Every read of a page keeps the wiki's version of it. An update sends that version with it, and the wiki refuses the update when the page changed in between. The command then stops with `changed on the wiki since it was read`. Run `setup` to bring the change down first.
