# Test case format

Read this file before you write a test case: its title, its steps and its expected results. It adds to `SKILL.md`. Mind map, Sources and Pre-conditions, which it names, are sections of `SKILL.md`.

| Part | Format in short |
|---|---|
| Title | `{Feature} \| {Functional layer} \| Verify {what is under test and its outcome}` |
| Step | one specific action: a verb, the control by its label, the exact data |
| Expected result | what the tester sees, written with "should", "should be" or "should have" |

## Title

```
{Feature} | {Functional layer} | Verify {what is under test and its outcome}
```

| Part | What it is | Who writes it |
|---|---|---|
| Feature | the Feature's name, as given | the script, from `feature` at the top of `test-cases.json` |
| Functional layer | the name of the functional layer the test case is under on the mind map (see Mind map) | the script, from the map |
| Verify ... | the one thing the test case shows | you, in `title` of the test case |

Write only the part from "Verify" in `title`. Never type the Feature or the functional layer there.

The part from "Verify":

- It starts with the word "Verify".
- It names the thing under test, the condition and the outcome, in the present tense: "Verify a file one byte over 10 MB is rejected".
- It says one thing a tester can pass or fail. When it needs "and" to join two behaviours, write two test cases.
- It gives the condition as a property, as the steps do: "a name of 201 characters". It holds no value from one test site.
- It holds no test case number, no UAC label, and none of the words "test", "check" or "successfully".
- It is about 60 characters long, so it fits the test case box on the map.
- No two test cases have the same title.

| Kind | Pattern | Example |
|---|---|---|
| positive | Verify {thing} is {accepted, saved, shown} | Verify a PDF file is accepted |
| negative | Verify {thing} is {rejected, not saved} | Verify a file of another type, such as XLSX, is rejected |
| edge | Verify {behaviour} at {the limit or the unusual situation} | Verify the file is kept after going back a step |

Where the title is shown:

| Place | What is shown | Example |
|---|---|---|
| The mind map | the part from "Verify" | Verify a PDF file is accepted |
| `test-cases.md` and Azure DevOps | the whole title | Document upload \| My Documents \| Verify a PDF file is accepted |

## Steps

A step is one action with the result the tester sees after it. Every step has both: the action in `do`, the expected result in `expect`.

Make each action specific. A tester who has never seen the page can do it without a guess.

- Start with the verb for what the tester does: Open, Click, Enter, Select, Choose, Tick, Look at.
- Name the control by its label in double quotes, exactly as the source gives it. Say where it is when the page has two alike.
- Write the test data in the step, as a property: "a PDF file of exactly 10,485,760 bytes", "a name of 201 characters", "a future working day with no leave". Do not use a name or value that exists on one site only.
- One action in a step. Two clicks that make one move, such as opening the file picker and choosing a file, count as one.
- The action does not say what to check. That goes in the expected result. Do not start an action with "Verify" or "Check".
- For fields the test case is not about, write "fill the mandatory fields".

| Too vague | Specific |
|---|---|
| Go to the page. | In the main menu, open "Documents", then "My Documents". |
| Upload a file. | Click the upload area and choose a PDF file of about 1 MB. |
| Enter an invalid name. | In "Document name", enter a name of 201 characters. |
| Save and check the result. | Click "Save". |
| Try again with another file. | Click "Remove" beside the file name. Then, as the next step: click the upload area and choose a DOCX file of about 1 MB. |

Which steps a test case has:

- Step 1 opens the page from the entry point the code or the knowledge source gives (see Sources). Every test case that starts on that page has the same step 1.
- A step marked Existing in `test-analysis.md` is a step of every test case that passes through it. It gets no test case of its own.
- A negative test case ends at the refusal: the error shown, and that nothing was saved.

## Expected results

Every expected result is written with "should". Take the phrase that fits what the tester looks at:

| Phrase | Use it for | Example |
|---|---|---|
| should {verb} | something that happens | The "Details" step should open. |
| should be | a state, or something shown | The error "The file is too large." should be shown. The "Save" button should be disabled. |
| should have | what something holds | Each row should have the file name and the upload date. |
| should not, should not be, no ... should | something that must not happen | No file name should be shown. The document should not be saved. |

- Write what the tester sees on the screen: a page, a message, a value, a state. Name it before "should".
- Each sentence has its own "should". Two things to check are two sentences.
- Write labels and messages in double quotes, exactly as the source gives them.
- The expected result the test case is about says what the UAC states.
- Do not write a result that cannot be seen or judged: "should work", "should be correct", "should be successful", "should behave as expected".

| Not in the format | In the format |
|---|---|
| The page opens. | The "My Documents" page should open. |
| Error is displayed. | The error "Only PDF and DOCX files are allowed." should be shown. |
| The upload should work. | The file name should be shown in place of the upload area. |
| The list shows the uploads correctly. | Each earlier upload should have its file name and upload date. The newest upload should be at the top. |

## A test case in the format

As `test-cases.md` shows it:

```
#### TC03. Document upload | My Documents | Verify a file of another type, such as XLSX, is rejected

| Step | Action | Expected result |
|---|---|---|
| 1 | In the main menu, open "Documents", then "My Documents". | The "My Documents" page should open. |
| 2 | Click the upload area and choose an XLSX file of about 1 MB. | The error "Only PDF and DOCX files are allowed." should be shown. No file name should be shown. |
```

## What the script checks

The script warns, and still writes the files, when:

- a title does not start with "Verify"
- a title is too long for its box on the map
- the whole title is longer than 255 characters, the most Azure DevOps takes
- an expected result has no "should"

Fix each warning and run the script again.
