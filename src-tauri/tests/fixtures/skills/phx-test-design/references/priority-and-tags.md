# Priority and tags

Read this file before you give a test case its priority or its tags. It adds to `SKILL.md`. Notes and Mind map, which it names, are sections of `SKILL.md`.

A test case has one priority and three groups of tags:

| What | Who writes it | Where |
|---|---|---|
| Priority | you | `priority` of the test case |
| `functional`, `smoke`, `regression`, `To Be Automated` | you | `tags` of the test case |
| One `RTM/` tag for each UAC | the script | made from the UACs on the map |
| Module, Feature slug, Area slug | you, once | the top of `test-cases.json` |

## Priority

Each test case has one priority. It follows the risk of the behaviour under test: what it costs the business when that behaviour is wrong. The kind and the technique do not decide it. A negative test case can be Priority 1.

| Priority | The behaviour under test is | Examples |
|---|---|---|
| 1 | a critical business or technical risk | critical workflows, payroll, critical calculations, security, data integrity, critical integrations |
| 2 | important business functionality with significant risk | major functions, important business rules, frequent workflows, significant negative scenarios, integrations |
| 3 | lower in risk or less often used | minor validations, lower impact behaviour, less frequent functionality |

Take the first row that fits, from the top. Write it in `priority` as the number 1, 2 or 3.

## Tags of a test case

A test case gets a tag in `tags` only when the tag applies. Judge each test case on its own.

| Tag | The test case gets it when |
|---|---|
| `functional` | it checks what the feature does (see functional) |
| `smoke` | it is the one test case of a journey that walks its main path (see smoke) |
| `regression` | it is a candidate for the regression scope: a later change in this feature, or in one connected to it, could break the behaviour, and it has to be checked again in later releases |
| `To Be Automated` | it can be automated. That is every test case, except one that cannot be automated for a reason below (see To Be Automated) |

Write the four tags exactly as they are here, and in this order. `tags` holds no other tag. The script draws them to the right of the test case on the map.

### functional

Functional testing checks what the system does. Non-functional testing checks how well it does it.

| The test case is | When its expected result is | Examples |
|---|---|---|
| functional | something the feature does, which a UAC, a business rule or the solution design states | an input accepted or refused, a calculation, a message, a change of state, data saved or shown, what a role may and may not do |
| not functional | how well the feature does it | how fast a page opens, how many users it carries, how a page looks on a small screen, how it works with a screen reader, how it stands up to an attack |

One question decides it: would the test case fail because the feature did the wrong thing? Then it is functional.

The kind does not decide it. A positive, a negative and an edge test case can each be functional. Most test cases come from a UAC, so most are functional.

### smoke

A smoke test shows that the main functions of a build work, so that the rest of the testing is worth starting. It is run first, on every new build, and it has to stay small.

For each journey in `test-analysis.md`, one test case gets `smoke`: the positive test case that goes furthest along the main path of the journey, with ordinary valid data. When that test case fails, most other test cases of the journey cannot be run.

- A journey gets one smoke test case, not more.
- A negative or an edge test case never gets it. Nor does a test case for a validation, a limit or an error message.
- A smoke test case is always `functional` and `regression` too. The script checks this.
- The priority does not decide it. The main path of a small journey can be Priority 3 and still be the smoke test case.

### To Be Automated

A test case cannot be automated only when one of these holds:

| It cannot be automated when | Examples |
|---|---|
| a person has to judge the result | how a page or a printed document looks, whether a text reads well |
| a step needs something a script cannot work | a device, a paper, a code sent to a phone, a CAPTCHA |
| a script cannot set the state up or put it back | a live service of a third party, a date that cannot be moved, data that can be made only once |
| the expected result is not settled | the test case has a conflict note, or waits for an answer |

These are not reasons: the test case is hard or slow to automate, it has a low priority, it is negative or edge, or it is seldom run.

A test case with no `To Be Automated` tag has a note that says why (see Notes). The script lists these test cases with their reasons in `test-design.md`.

## RTM tags

RTM stands for Requirement Traceability Matrix. Every test case has one `RTM/` tag for each UAC it covers, so a test case can be found from its UAC and a UAC from its test cases.

| UAC label in the requirement | Tag |
|---|---|
| `UAC 1.2` | `RTM/UAC 1.2` |

The script makes these tags from the UAC labels on the branches that lead to the test case (see Mind map). Do not write them in `tags`. To change one, change the UAC on the map. The script writes them in the Tags line of each test case in `test-cases.md`, and lists each UAC with its test cases in `test-design.md`, under "Requirement traceability". They are not drawn on the map, since the UAC labels on the branches show the same.

## Tags of every test case

Every test case also has the tags of its Module, its Feature and its Area. They are the same for all test cases, so they are written once, at the top of `test-cases.json`:

| Tag | Made from | Written in | Example |
|---|---|---|---|
| Module | the Module's name, as given | `module` | `Employee Documents` |
| Feature slug | the Feature, in two or three words, in lower case, joined with hyphens | `feature_slug` | `document-upload` |
| Area slug | the Area, in the same form. Only when an Area was given. | `area_slug` | `my-documents` |

Write the names themselves in `module`, `feature` and `area`. Propose the tags in the input check. The script writes the names at the top of `test-design.md`, and the tags in the Tags line of each test case in `test-cases.md`. They are not drawn on the map.

One more tag is added to every test case when the test cases are uploaded to Azure DevOps: the ID of the PBI. This skill does not write it, so it is not in `test-cases.json` or on the pages.
