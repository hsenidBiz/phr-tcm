# The task comment

A comment is posted only when the step was given `--task <id>`. It is the last write of the step, after every page is uploaded. A failed upload posts no comment.

The dry run shows the exact text, with the task's title and type, so the user can see it goes to the right task.

## Test analysis

```
Test analysis uploaded to the wiki.
Pages: Test analysis: <link>, Questions and answers: <link>
Open questions: 2 of 3.
```

The last line is taken from the `Open questions: N of M` line of `test-analysis.md`. It is left out when the page has no such line.

## Test design

```
Test design uploaded to the wiki.
Pages: Test design: <link>, Test cases: <link>
Test cases: 12 (7 positive, 5 negative).
```

The last line counts the test cases of `test-cases.json` by type.

## Rules

- The comment says only what was uploaded. It gives no opinion and approves nothing.
- The page names are links in the posted comment.
- The upload step posts no comment.
- Nothing else on the task is changed: not its state, not its fields.
