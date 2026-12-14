# Answers by role (short design)

Owner requests, 14 December 2026 (Test Case Generator, "Waiting on an answer"):

1. "Can you remove the document updated field? I think the skill should automatically update this."
2. "Keep Answering As on top. If BA is selected only show BA, if Solution Engineer is selected only show their questions. If its in Choose your role, show all questions but they shouldn't be answerable as it requires the user to choose one role before answering."
3. "Place the questions at the bottom below everything."
4. "Can you also indicate somewhere that there are questions to be answered for each tab?"

## Why

The person answering is one role at a time; questions for the other role are noise to them, and an
answer saved under the wrong role is wrong on the wiki. "Document updated" is the skill's record of
which document it changed, not something the person should type.

## Design (agreed in chat)

- **Document updated:** the input and its "Write an answer to save Document updated" warnings go.
  Saving sends `document_updated: null`; the Rust writer (`skills/answers/fill.rs`) already leaves the
  page's line untouched when it gets none, so the skill can fill it. An existing value still shows,
  read-only, under the current answer.
- **Top row:** "Answering as {name}" (or the no-name warning) and the role picker
  (Choose your role / BA / Solution Engineer), then the Open / Answered picker. The separate "For"
  filter goes: the role decides it.
  - BA: only "For the BA" questions, answerable.
  - Solution Engineer: only "For the Solution Engineer" questions, answerable.
  - Choose your role: every question shows, answer boxes read-only, Save disabled, and the line
    "Choose your role to answer."
- **Saving** sends only drafts for questions of the chosen role. Drafts typed under the other role
  stay unsaved, and are never sent under the wrong role.
- **A question badge on the journeys chart** for the other role's question does not switch the role;
  the panel says "Q3 is for the Solution Engineer. Choose that role to answer it." (or "...for the BA.
  Choose that role to answer it."). With no role chosen the card is shown and scrolled to, without
  putting the cursor in a read-only box.
- **Order on Analysis:** "Waiting on an answer" moves below the analysis (after AnalysisPanel).
- **Indicator:** the Analysis tab label carries a count of open questions — the chosen role's, or all
  with no role — visible from every tab, hidden at zero and on read-only (History) copies. At the top of
  Analysis a link-style button "3 questions are waiting on an answer" (singular "1 question is waiting
  on an answer") scrolls to the section. Questions only exist for the analysis, so other tabs get none.

## Approaches

One sensible way: all of it is the webview's (AnswersPanel, QuestionCard, WorkspaceView). Rust and the
bindings do not change — the request type keeps `document_updated` and the webview sends null. Keeping
the field costs nothing and leaves the skill's own writes possible.

## Left to the builder

Exact class names (theme tokens only), the count badge's look (match existing tab/count styling such
as the Board's column counts), test names.
