# Test design: Document upload

Requirement V.1.0. Solution design V.0.3. Test analysis of 2026-12-02. Drawn 2026-12-04.

Module: Employee Documents. Feature: Document upload. Area: My Documents.

| Source | File | Version |
|---|---|---|
| Requirement | requirement/Requirement.md | V.1.0 |
| Solution design | solution/Solution-design.md | V.0.3 |
| Test analysis | test-analysis/test-analysis.md | Last run 2026-12-02 |
| Code | D:/product/src | main, commit 4f2a9c1 |
| Knowledge | Product knowledge base (connector) | Not versioned |

![Test design mind map](test-cases.svg)

Each test case, with its preconditions and steps, is in [test-cases.md](test-cases.md).

## Test design techniques

| Technique | What it gives | Test scenario | How the test cases were derived | Why this technique | Test cases | Total |
|---|---|---|---|---|---|---|
| Equivalence partitioning | Inputs that the system handles in the same way are put into one group. There are groups of valid inputs and groups of invalid inputs. If one value from a group works, the rest of that group is expected to work too. So one value from each group is tested, and the number of test cases stays small. | File type | There are two groups: the allowed types, PDF and DOCX, and every other type. The allowed group has only two values, so both are tried in one test case. XLSX stands for the other types. | The type is one of a set with no order and no limit, so the values fall into groups and there is no boundary to test. | TC02, TC03 | 2 |
| Boundary value analysis | Mistakes are most common at the edge of a range, because a limit is easily built one step too low or too high. So the values right at each limit are tested: the limit itself, one step below it and one step above it. A step is the smallest change the input allows. | File size | The limit is 10 MB (UAC 1.3), which is 10,485,760 bytes. Files of 10,485,759 and 10,485,760 bytes are accepted in one test case. A file of 10,485,761 bytes is refused in the other. | The rule is a size limit, and a wrong comparison at the limit is the likeliest mistake. A file from the middle of each group would not show it. | TC04, TC05 | 2 |
| State transition | Some things on a screen can be in different states, and the same action can give a different result depending on the state. The states are listed with the actions that move from one state to another, and each move is tested. | Remove and keep | The upload area has two states: no file chosen and file chosen. Choosing a file is the first move, and the file type test cases already show it. Remove is the move back, in one test case. | What Remove does depends on a file being chosen first, so the result depends on the state of the upload area. | TC06 | 1 |
| Requirement check | Some UACs list what a screen must show. Each listed item is looked for on the screen. | Upload area | UAC 1.1 lists the upload text and the hint with the allowed types and the size limit. One test case looks for each item. | The UAC lists what the screen shows and takes no input, so there is nothing to group or combine. | TC01 | 2 |
| | | Upload list | UAC 1.7 lists the file name, the upload date and the newest-first order. One test case looks for them on a list with two uploads. | The UAC says what the list shows. The employee enters nothing on this page. | TC08 |  |
| Edge cases from the test analysis | The test analysis lists the unusual situations of each journey, such as an empty list, a cancelled action or a failed save. Each one is tested. | Remove and keep | The test analysis lists coming back to the upload step from the next step as the stated edge case EC1 (UAC 1.5). It became one test case. | The situation comes from the order of the journey. No input or rule points to it, so no other technique would find it. | TC07 | 2 |
| | | Upload list | The test analysis lists an empty list as the derived edge case EC2 of this journey. It became one test case. | An empty list is the no-data situation of the journey. No UAC states it, so only the test analysis points to it. | TC09 |  |

## Priority and tags

Every test case also has these tags: `Employee Documents`, `document-upload`, `my-documents`. They are not drawn on the map.

| Priority or tag | Test cases | Total |
|---|---|---|
| Priority 1 | TC02 | 1 |
| Priority 2 | TC03 to TC05, TC08 | 4 |
| Priority 3 | TC01, TC06, TC07, TC09 | 4 |
| `functional` | TC01 to TC09 | 9 |
| `smoke` | TC02, TC08 | 2 |
| `regression` | TC02, TC03, TC05, TC07, TC08 | 5 |
| `To Be Automated` | TC01 to TC04, TC06 to TC08 | 7 |

7 of 9 test cases are to be automated.

| Not to be automated | Reason |
|---|---|
| TC05 Verify a file one byte over 10 MB is rejected | The message to check waits for the answer to Q2. |
| TC09 Verify the list is empty with no past upload | The text to check waits for the answer to Q4. |

## Requirement traceability

Each UAC with the test cases that cover it. A test case has one tag for each of its UACs, such as `RTM/UAC 1.1`. RTM stands for Requirement Traceability Matrix.

| UAC | Test cases | Total |
|---|---|---|
| UAC 1.1 | TC01 | 1 |
| UAC 1.2 | TC02, TC03 | 2 |
| UAC 1.3 | TC04, TC05 | 2 |
| UAC 1.4 | TC02, TC04 | 2 |
| UAC 1.5 | TC07 | 1 |
| UAC 1.6 | TC06 | 1 |
| UAC 1.7 | TC08, TC09 | 2 |

## Change history

| Date | What changed |
|---|---|
| 2026-12-08 | ADO ID added to TC02. |
