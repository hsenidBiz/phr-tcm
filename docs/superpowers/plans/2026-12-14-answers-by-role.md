# Answers by role Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Generator's "Waiting on an answer" panel answers one role at a time, drops the Document updated input, sits at the bottom of Analysis, and the Analysis tab shows how many questions wait.

**Architecture:** Webview only. `AnswersPanel` takes the role from `useAnswerRole()` as its filter; `QuestionCard` loses the doc input and gains a read-only mode; `WorkspaceView` reorders Analysis, adds the tab count and the jump line from the same `useQuestions` query.

**Tech Stack:** React 19 + TS, TanStack Query, vitest + jsdom (`fireEvent`, no user-event).

**Spec:** `docs/superpowers/specs/2026-12-14-answers-by-role-design.md`

## Global Constraints

- Theme tokens only, no hex; icons only from `src/lib/actionIcons.ts`; no button label ends in "…" or "..."; never weaken `tests/ui-consistency.test.ts`.
- Rust and `src/bindings.ts` do not change. `AnswersRequest.answers[].document_updated` is always `null`.
- Exact copy: "Choose your role to answer." · "Q{n} is for the BA. Choose that role to answer it." · "Q{n} is for the Solution Engineer. Choose that role to answer it." · "{n} questions are waiting on an answer" / "1 question is waiting on an answer".
- Role values are `"ba" | "solution_engineer"` (`src/lib/answerRole.ts`); question sections are `"ba" | "se"` (`questions.ts`).
- One job per file: if the count logic is shared by WorkspaceView and AnswersPanel, put it in `questions.ts` (pure) or a small hook file, not on the end of WorkspaceView.

## Review Focus

- Role switched with drafts typed under the other role: Save sends none of them, and they come back when the role is switched back.
- No role chosen and a journeys Q badge pressed: card shown and scrolled to, nothing focusable-but-disabled gets focus, no crash.
- The wiki-page mode in `index.tsx` (AnswersPanel with a `wiki` target, no workspace) still works with the role filter and has no tab count.
- Count with the Answered filter: the tab count counts open questions only, whatever the Open/Answered picker shows.
- Read-only (History) workspace: no count on the tab, no jump line (the panel is not mounted there).

---

### Task 1: Answers panel by role, no Document updated, questions at the bottom, tab count

**Files:**
- Modify: `src/screens/TestCaseGenerator/AnswersPanel.tsx`, `QuestionCard.tsx`, `questions.ts`, `WorkspaceView.tsx`
- Test: `tests/screens/TestCaseGenerator/AnswersPanel.test.tsx`, `QuestionCard.test.tsx`, `questions.test.ts`; Analysis order + tab count in a new `tests/screens/TestCaseGenerator/analysisQuestions.test.tsx` (or the existing WorkspaceView test file if one covers the tabs — grep first)

**Interfaces:**
- `questions.ts`: replace `WhoFilter` with `export function sectionOfRole(role: AnswerRoleChoice | null): "ba" | "se" | null` and `export function visibleCards(items, role: AnswerRoleChoice | null, state: StateFilter)` (null role = all sections); add `export function openCount(items: QuestionItem[], role: AnswerRoleChoice | null): number` (unanswered, in the role's section, all with null).
- `AnswerDraft` becomes `{ answer: string }`.
- `QuestionCard` gains `readOnly: boolean` (textarea `readOnly`, not hidden); the Document updated `Input` and warning are removed; the read-only "Document updated: …" line under the current answer stays.

- [ ] **Step 1: Failing tests**, at least:
  - questions: `visibleCards(items, "ba", "open")` returns only BA open; `(items, null, "open")` returns both; `openCount` counts per role and all.
  - QuestionCard: no element labelled `Document updated for Q{n}`; with `readOnly` the answer box is read-only; an existing documentUpdated still shows `Document updated: FRD 3`.
  - AnswersPanel: no "For" select; role picker sits above the cards (DOM order: role select precedes the first card); with role "ba" only BA cards render; with no role every card renders, every answer box is read-only, Save is disabled and "Choose your role to answer." shows; typing an SE answer, switching to BA and saving sends no SE answer (assert the `skillAnswersPreview` request) and every sent answer has `document_updated: null`; switching back to SE shows the SE draft again; focus on an SE question while role is BA shows "Q{n} is for the Solution Engineer. Choose that role to answer it." and does not change the role.
  - Workspace: on Analysis the "Waiting on an answer" section comes after the analysis content; the Analysis tab's accessible name includes the open count for the chosen role (e.g. tab name matches /Analysis.*2/) and has no count at zero; the line "2 questions are waiting on an answer" is a button that scrolls the section into view (`scrollIntoView` mocked and asserted).
- [ ] **Step 2:** Run `npx vitest run tests/screens/TestCaseGenerator` — new tests fail.
- [ ] **Step 3: Implement.** AnswersPanel top row = name/no-name + role Select + Open/Answered Select; the Save button and errors stay at the bottom. The `focus` effect: if the item's section differs from the chosen role, set a notice instead of switching filters; with no role, scroll to the card and focus the article (it has `tabIndex={-1}`) rather than the textarea. WorkspaceView: AnswersPanel after AnalysisPanel; tab label shows the count as a small muted number after the label (accessible name e.g. "Analysis, 2 questions waiting"); jump line at the top of Analysis when the count > 0 and not readOnly; the count comes from `useQuestions(org, { kind: "workspace", feature })` + `readQuestions` + `openCount` with `useAnswerRole()`.
- [ ] **Step 4:** `npx vitest run tests/screens/TestCaseGenerator tests/ui-consistency.test.ts` passes; `npx tsc --noEmit` clean.
- [ ] **Step 5:** Commit `feat(v2): answer the Generator's questions one role at a time, below the analysis`.
