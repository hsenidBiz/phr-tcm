# The upload step

`workspace.py upload --pbi <id>` reads `test-design/test-cases.json`, finds or creates the test plan and the suite of the PBI, creates each test case, and links it to the PBI. Without `--yes` it only reads and prints what it would do.

## Before anything is created

| Check | When it fails |
|---|---|
| The test design is `published` | the step stops: publish the design first |
| `test-cases.json` holds at least one test case | the step stops |
| The Module is known, from setup | in a workspace that has none, the step stops and asks for `--module "<name>"`, written exactly as Azure DevOps lists it. It is saved in the registry. |
| The PBI is the one of an earlier upload from this workspace | the step stops and names that PBI |

## Test cases that are skipped

A test case is not created again when:

- it has an ADO ID, in the registry or in the `ado` field of `test-cases.json`, or
- a test case already linked to the PBI has the same title, with the Feature and the functional layer in front (see "What is sent for a test case"). That one is taken as its ADO ID.

The dry run lists these under `already_in_ado` and the rest under `create`.

## Finding or creating the plan and the suite

The suite is a requirement-based suite of the PBI. Azure DevOps fills such a suite by itself from the PBI's Tested By links.

| Step | Call | Result |
|---|---|---|
| 1. Suite through the PBI's test cases | for up to three test cases already linked to the PBI: `GET /_apis/testplan/suites?testCaseId={id}` | a requirement suite of this PBI in this project: use it and its plan. Stop here. |
| 2. Plans for the PBI's area | `GET /{project}/_apis/testplan/plans` | keep the plans whose area is the PBI's area or a parent of it. With `--plan`, only that plan. |
| 3. Suite in those plans | `GET /{project}/_apis/testplan/Plans/{planId}/suites` | a requirement suite of this PBI: use it. Stop here. |
| 4. No suite, plans exist | none | pick one plan: the most specific area, then an iteration that covers the PBI's, then an active plan, then the newest. The dry run lists the others under `other_plans_that_fit`. |
| 5. No plan for the area | `POST /{project}/_apis/testplan/plans` | a new plan named `<last part of the area> - Test Plan`, with the PBI's area and iteration |
| 6. Create the suite | `POST /{project}/_apis/testplan/Plans/{planId}/suites` | a requirement suite of the PBI under the plan's root suite |
| 7. Create the test cases | `POST /{project}/_apis/wit/workitems/$Test Case`, one call per test case | each test case, with its Tested By link to the PBI in the same call |
| 8. Check the suite | `GET /{project}/_apis/testplan/suiteentry/{suiteId}`, up to five reads | every new test case is in the suite. One still missing is added with `POST .../Plans/{planId}/Suites/{suiteId}/TestCase`. |

Steps 1 to 4 only read, so the dry run shows the plan and the suite, each as `exists` or `create`, before the yes. Steps 5 to 8 run only with `--yes`, in that order.

A plan and a suite found or created once are saved in the registry and used again.

## What is sent for a test case

| In Azure DevOps | From |
|---|---|
| Title | the `feature` of `test-cases.json`, the functional layer of the test case, and the test case's `title`, joined with a bar: `Document upload \| Upload area \| Verify a PDF file is accepted`. The functional layer is the first node on the way from the root of the mind map to the test case. |
| Area and iteration | the PBI's |
| Module | the Module given at setup |
| Priority | the test case's `priority`: 1, 2 or 3. A test case from an older design that has none is sent without one. |
| Tags | the test case's `tags` (`functional`, `smoke`, `regression`, `To Be Automated`), then one `RTM/` tag for each UAC on the branches that lead to the test case, such as `RTM/UAC 1.2`, then the PBI's ID, then the `module` and the `feature_slug` of `test-cases.json`. A test design that names no Module gets the workspace's. A `;` or `,` in a name becomes a space, since Azure DevOps ends a tag there. |
| Pre-conditions | `common_preconditions` first, then the test case's own. A source at the end, such as `(Code ...)` or `(Knowledge ...)`, is removed. |
| Steps | each step's `do` as the action and `expect` as the expected result |
| Link | Tests, to the PBI |

A test case in Azure DevOps then has tags such as `functional; regression; To Be Automated; RTM/UAC 1.2; 144816; Leave Management; leave-request; approval`. The dry run lists the priority and the tags of each test case under `create`, and the tags every test case gets under `common_tags`.

The Module tag and the Feature slug are made and confirmed in the test design step, so the upload step asks nothing about them. When the Module in the test design differs from the workspace's, the dry run says so under `notes`: the Module field gets the workspace's, the tag the test design's.

No state or automation status is sent. Azure DevOps sets the state of a new test case itself.

The priority and the tags are sent when a test case is created. A test case already in Azure DevOps is never changed, so a later change of its priority or tags in the test design is made there by hand.

The Module and the pre-conditions are custom fields. Their reference names are in `scripts/ado-config.json` (`module_field`, `prerequisites_field`).

Azure DevOps needs three formats, and `workspace.py` builds all of them:

| Format | What it is for |
|---|---|
| JSON Patch | the body of the create call: one "add this field" line per field, and one for the link |
| Pre-conditions HTML | the field holds rich text, so each pre-condition is its own `<div>` line. Plain text would show as one paragraph. |
| Steps XML | the Steps field is one XML text with each step's action and expected result. In this form the steps show as rows in the Steps grid, and a tester can pass or fail each one. |

## When something goes wrong

| What happens | What the step does |
|---|---|
| Azure DevOps refuses the suite (403) | stops before any test case is created and returns `refused`. The account needs the Basic + Test Plans access level and "Manage test suites" on the area. With `--no-suite` the test cases are created and linked to the PBI, with no plan and no suite. |
| A plan was created and the suite was then refused | the plan stays in Azure DevOps. It is saved in the registry and used by the next run. |
| A create fails | stops at that test case and names it. Every test case created before it has its ADO ID saved. The next run creates only the missing ones. |
| A test case is not in the suite after the check | it is added to the suite by a direct call, and the report lists it under `added_to_suite_by_hand` |

## After the creates

The step returns `ado_ids_text`, such as `TC01=41871, TC02=41872`. The command gives it to the test design skill's update run, which writes each ID into `test-cases.json` and draws the map and the pages again. The design pages are then uploaded again, so the wiki shows the IDs.
