# The wiki layout

## Pages

```
Feature page                          given to setup. Never written.
  Requirement                         read. One sub-page per requirement document.
    <document>
  Solution                            read. One sub-page per solution document. May be missing.
    <document>
  Test Analysis                       created by the command
    Test analysis                     test-analysis/test-analysis.md
    Questions and answers             test-analysis/questions-and-answers.md
  Test Design                         created by the command
    Test design                       test-design/test-design.md
    Test cases                        test-design/test-cases.md
```

- `Requirement` and `Solution` are found by the start of their name, in any case, so `Requirements` and `Solution Design` also match.
- A missing `Requirement` page stops setup. A missing `Solution` page means requirement-only mode.
- Each document is saved as `requirement/<page name>.md` or `solution/<page name>.md`.
- A `Requirement` or `Solution` page with no sub-page is taken as the one document.
- Pictures inside a document and pages nested deeper are not downloaded. Setup says how many it left out.
- `Test Analysis` and `Test Design` get a short index page when the command creates them.

## Attachments

The SVG and JSON files of a stage are wiki attachments.

| Local file | Attachment name |
|---|---|
| `test-analysis/journeys.svg` | `F<feature page ID>-journeys-v<n>.svg` |
| `test-analysis/journeys.json` | `F<feature page ID>-journeys-v<n>.json` |
| `test-design/test-cases.svg` | `F<feature page ID>-test-cases-v<n>.svg` |
| `test-design/test-cases.json` | `F<feature page ID>-test-cases-v<n>.json` |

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
